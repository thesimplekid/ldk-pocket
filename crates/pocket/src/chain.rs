//! Optional TLS backends. The node supplies transaction IDs and confirmation
//! status. Verify the transaction ID locally and credit only matching outputs.
use super::*;
use bitcoin::{Address, Transaction, Txid, consensus::deserialize, hex::FromHex};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::{Request, body::Bytes};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use transport::{AbortOnDrop, Socket};

#[derive(Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Preferences {
    pub backend: String,
    pub max_fee: String,
    pub auth_send: bool,
    pub timeout_seconds: u32,
    pub background: bool,
    #[serde(default)]
    pub hide_amounts: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            backend: String::new(),
            max_fee: "10".into(),
            auth_send: true,
            timeout_seconds: 0,
            background: false,
            hide_amounts: false,
        }
    }
}

#[uniffi::export]
impl Wallet {
    pub fn preferences(&self, path: String) -> Result<Preferences, Error> {
        self.book_read(&path, |b| Ok(b.preferences.clone()))
    }
    pub fn update_preferences(
        &self,
        path: String,
        mut settings: Preferences,
        read_token: String,
    ) -> Result<(), Error> {
        let read_token = Zeroizing::new(read_token);
        settings.backend = settings.backend.trim().trim_end_matches('/').into();
        if !settings.backend.is_empty() {
            backend_url(&settings.backend, self.uses_tor())?;
        }
        if !matches!(settings.timeout_seconds, 0 | 30 | 60 | 300) {
            return Err(Error::Request);
        }
        let max_fee = payments::parse_fee_sats(&settings.max_fee)?;
        settings.max_fee = max_fee.to_string();
        self.book_write(&path, |b| {
            if settings.background && !read_token.trim().is_empty() {
                let parsed =
                    parse_reusable_macaroon(read_token.trim()).map_err(|_| Error::Credentials)?;
                let current =
                    parse_reusable_macaroon(&self.0.macaroon).map_err(|_| Error::Credentials)?;
                if current.identifier() == parsed.identifier() {
                    return Err(Error::Denied);
                }
                b.watch_token = Some(
                    derive_macaroon(
                        read_token.trim(),
                        &[
                            "permissions = payments:read".into(),
                            "method = ListPayments".into(),
                        ],
                    )
                    .map_err(|_| Error::Credentials)?,
                );
            }
            if !settings.background {
                b.watch_token = None
            }
            if settings.background && b.watch_token.is_none() {
                return Err(Error::Credentials);
            }
            b.preferences = settings;
            Ok(())
        })
    }
}

fn backend_url(raw: &str, tor: bool) -> Result<Url, Error> {
    let url = Url::parse(raw).map_err(|_| Error::Backend)?;
    if !matches!(url.scheme(), "https" | "ssl")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
        || (url.scheme() == "ssl" && (url.port().is_none() || !url.path().is_empty()))
    {
        return Err(Error::Backend);
    }
    if !tor
        && url
            .host_str()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .trim_end_matches('.')
            .ends_with(".onion")
    {
        return Err(Error::Tor);
    }
    Ok(url)
}

fn failed<T>(_: T) -> Error {
    Error::Backend
}

struct EsploraConn {
    sender: hyper::client::conn::http1::SendRequest<Empty<Bytes>>,
    _driver: AbortOnDrop,
}

pub(crate) struct ChainClient<'a> {
    wallet: &'a Wallet,
    url: Url,
    esplora: Option<EsploraConn>,
    electrum: Option<BufReader<Socket>>,
    next_id: u64,
}

impl<'a> ChainClient<'a> {
    pub(crate) fn new(wallet: &'a Wallet, backend: &str) -> Result<Self, Error> {
        let url = backend_url(backend, wallet.uses_tor())?;
        Ok(Self {
            wallet,
            url,
            esplora: None,
            electrum: None,
            next_id: 1,
        })
    }

    async fn esplora(&mut self, path: &str) -> Result<Bytes, Error> {
        let ready = match &mut self.esplora {
            Some(conn) => conn.sender.ready().await.is_ok(),
            None => false,
        };
        if !ready {
            self.esplora = None;
            let socket = self.wallet.tls(&self.url, false).await?;
            let (sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(socket))
                .await
                .map_err(failed)?;
            let driver = AbortOnDrop(
                tokio::spawn(async move {
                    let _ = conn.await;
                })
                .abort_handle(),
            );
            self.esplora = Some(EsploraConn {
                sender,
                _driver: driver,
            });
        }
        let req = Request::get(format!("{}{path}", self.url.path().trim_end_matches('/')))
            .header("host", &self.url[Position::BeforeHost..Position::AfterPort])
            .body(Empty::<Bytes>::new())
            .map_err(failed)?;
        let res = self
            .esplora
            .as_mut()
            .ok_or(Error::Backend)?
            .sender
            .send_request(req)
            .await
            .map_err(|_| {
                self.esplora = None;
                Error::Backend
            })?;
        if !res.status().is_success() {
            return Err(Error::Backend);
        }
        Limited::new(res.into_body(), 4_100_000)
            .collect()
            .await
            .map_err(|_| {
                self.esplora = None;
                Error::Backend
            })
            .map(|body| body.to_bytes())
    }

    async fn electrum(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        for attempt in 0..2 {
            let reused = self.electrum.is_some();
            if !reused {
                let socket = self.wallet.tls(&self.url, false).await?;
                self.electrum = Some(BufReader::new(socket));
            }
            let id = self.next_id;
            self.next_id += 1;
            let request = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
            let answer = {
                let reader = self.electrum.as_mut().ok_or(Error::Backend)?;
                let write_ok = reader
                    .get_mut()
                    .write_all(format!("{request}\n").as_bytes())
                    .await
                    .is_ok()
                    && reader.get_mut().flush().await.is_ok();
                if !write_ok {
                    None
                } else {
                    let mut line = String::new();
                    match reader.take(8_100_000).read_line(&mut line).await {
                        Ok(n) if n > 0 => Some(line),
                        _ => None,
                    }
                }
            };
            let Some(answer) = answer else {
                self.electrum = None;
                if reused && attempt == 0 {
                    continue;
                }
                return Err(Error::Backend);
            };
            let mut parsed: Value = serde_json::from_str(&answer).map_err(|_| {
                self.electrum = None;
                Error::Backend
            })?;
            if parsed["id"] != id || !parsed["error"].is_null() {
                return Err(Error::Backend);
            }
            return Ok(parsed["result"].take());
        }
        Err(Error::Backend)
    }

    pub(crate) async fn transaction(&mut self, id: &str) -> Result<Transaction, Error> {
        let txid = id.parse::<Txid>().map_err(failed)?;
        let raw = if self.url.scheme() == "https" {
            self.esplora(&format!("/tx/{txid}/raw")).await?.to_vec()
        } else {
            let value = self
                .electrum("blockchain.transaction.get", json!([id, false]))
                .await?;
            Vec::from_hex(value.as_str().ok_or(Error::Backend)?).map_err(failed)?
        };
        let tx: Transaction = deserialize(&raw).map_err(failed)?;
        if tx.compute_txid() != txid {
            return Err(Error::Backend);
        }
        Ok(tx)
    }

    async fn rate(&mut self, priority: u32) -> Result<u64, Error> {
        let rate = if self.url.scheme() == "https" {
            let rates: BTreeMap<String, f64> =
                serde_json::from_slice(&self.esplora("/fee-estimates").await?).map_err(failed)?;
            rates
                .into_iter()
                .filter_map(|(k, v)| Some((k.parse::<u32>().ok()?.abs_diff(priority), v)))
                .min_by_key(|v| v.0)
                .ok_or(Error::Backend)?
                .1
        } else {
            self.electrum("blockchain.estimatefee", json!([priority]))
                .await?
                .as_f64()
                .ok_or(Error::Backend)?
                * 100_000.
        };
        if !rate.is_finite() || rate <= 0. || rate > 100_000. {
            return Err(Error::Backend);
        }
        Ok(rate.ceil() as u64)
    }
}

impl Wallet {
    pub(crate) fn rate(&self, backend: &str, priority: u32) -> Result<Option<u64>, Error> {
        if backend.is_empty() {
            return if priority == 6 {
                Ok(None)
            } else {
                Err(Error::Backend)
            };
        }
        if !matches!(priority, 1 | 6 | 24) {
            return Err(Error::Backend);
        }
        let mut client = ChainClient::new(self, backend)?;
        self.run(async { Ok(Some(client.rate(priority).await?)) })
    }

    #[cfg(test)]
    pub(crate) fn transaction(&self, backend: &str, id: &str) -> Result<Transaction, Error> {
        let mut client = ChainClient::new(self, backend)?;
        self.run(async { client.transaction(id).await })
    }
}

impl ledger::Book {
    pub(crate) fn credit_status(&mut self, p: &types::Payment, txid: &str) {
        let Some(status) = PaymentStatus::from_proto(p.status) else {
            return;
        };
        for row in self.items.iter_mut() {
            if !row.outgoing
                && row.method == PaymentMethod::Onchain
                && row.remote.as_deref() == Some(txid)
            {
                row.status = status;
                if p.latest_update_timestamp > row.timestamp {
                    row.timestamp = p.latest_update_timestamp;
                }
            }
        }
    }

    pub(crate) fn credit(&mut self, p: &types::Payment, tx: &Transaction, net: Network) {
        let txid = tx.compute_txid().to_string();
        let Some(status) = PaymentStatus::from_proto(p.status) else {
            return;
        };
        for (vout, output) in tx.output.iter().enumerate() {
            let Ok(address) = Address::from_script(&output.script_pubkey, net) else {
                continue;
            };
            let Some(req) = self
                .requests
                .iter()
                .find(|r| r.method == PaymentMethod::Onchain && r.id == address.to_string())
            else {
                continue;
            };
            let id = format!("{txid}:{vout}");
            if let Some(row) = self.items.iter_mut().find(|r| r.id == id) {
                row.status = status;
                continue;
            }
            if let Some(msat) = output.value.to_sat().checked_mul(1000) {
                self.items.push(ledger::Entry {
                    id,
                    method: req.method,
                    outgoing: false,
                    reference: req.id.clone(),
                    remote: Some(txid.clone()),
                    msat,
                    note: req.note.clone(),
                    status,
                    timestamp: p.latest_update_timestamp,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_secure_backends() {
        assert!(backend_url("https://localhost:3000/api", false).is_ok());
        assert!(backend_url("ssl://host:50002", false).is_ok());
        for bad in [
            "http://host",
            "tcp://host:50001",
            "ssl://host",
            "ssl://host:0",
            "https://host:0/api",
            "https://user@host",
            "https://x.onion",
            "ssl://x.onion:50002",
        ] {
            assert!(backend_url(bad, false).is_err(), "{bad}");
        }
    }
    #[test]
    fn outputs_are_credited_by_outpoint() {
        let mut tx = bitcoin::blockdata::constants::genesis_block(Network::Bitcoin)
            .txdata
            .remove(0);
        let address = "1BoatSLRHtKNngkdXEeobR76b53LETtpyT"
            .parse::<Address<_>>()
            .unwrap()
            .require_network(Network::Bitcoin)
            .unwrap();
        let mut book = ledger::Book::default();
        book.requests.push(ledger::Request {
            method: PaymentMethod::Onchain,
            note: String::new(),
            id: address.to_string(),
        });
        tx.output.push(bitcoin::TxOut {
            value: bitcoin::Amount::from_sat(3000),
            script_pubkey: address.script_pubkey(),
        });
        let mut p = types::Payment::default();
        book.credit(&p, &tx, Network::Bitcoin);
        p.status = types::PaymentStatus::Succeeded as i32;
        book.credit(&p, &tx, Network::Bitcoin);
        assert_eq!(book.items.len(), 1);
        assert_eq!(book.items[0].msat, 3000000);
        assert_eq!(book.items[0].status, PaymentStatus::Succeeded);
    }
}
