//! Single-node payment client.
use ldk_server_client::{
    ldk_server_grpc::api::GetBalancesRequest,
    macaroon::{derive_macaroon, parse_reusable_macaroon},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_rustls::rustls::pki_types::CertificateDer;
use url::{Position, Url};
use zeroize::{Zeroize, Zeroizing};

mod watch;
pub use watch::{WatchExport, WatchPoll, poll_watch};
mod chain;
pub use chain::*;
mod events;
mod ledger;
mod payments;
mod storage;
mod transport;
use bitcoin::Network;
pub use events::{PaymentEvents, PaymentUpdate};
use ldk_server_client::ldk_server_grpc::{api, types};
pub use ledger::*;
pub use payments::*;
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::BTreeMap;
pub use storage::*;
pub use transport::configure_tor_directory;
uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum PocketError {
    #[error("Use an HTTPS server address without a path, query or login.")]
    Endpoint,
    #[error("Use tor+https:// for onion addresses. Check Tor connectivity and try again.")]
    Tor,
    #[error("Invalid LDK Pocket pairing code.")]
    Pairing,
    #[error("Check the PEM certificate and hex macaroon.")]
    Credentials,
    #[error("Access denied. Check device permissions, expiry and device time.")]
    Denied,
    #[error("Connection failed. Check the endpoint, TLS certificate and network.")]
    Connection,
    #[error("Could not access the encrypted connection.")]
    Storage,
    #[error("Invalid, expired or unsupported payment request. Check the network and amount.")]
    Request,
    #[error("Enter a positive whole ₿ amount. Leave it blank for a fixed request.")]
    Amount,
    #[error("This request already has a pending, uncertain or completed payment.")]
    Duplicate,
    #[error("The payment outcome is unknown. Check the node before making another payment.")]
    Uncertain,
    #[error("The node identity or Bitcoin network changed. Payment cancelled.")]
    Network,
    #[error("Could not update all activity. Check your connection and permissions.")]
    Sync,
    #[error("Check the blockchain server, TLS configuration and fee estimates.")]
    Backend,
}
use PocketError as Error;
const PREFIX: &str = "ldkpocket:1:";
const LIMITS: [&str; 2] = ["permissions = node:read", "method = GetBalances"];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Connection {
    endpoint: String,
    certificate: String,
    macaroon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payments: Option<Access>,
}

#[derive(Serialize, Deserialize)]
struct Access {
    tokens: BTreeMap<String, String>,
    key: [u8; 32],
    #[serde(default)]
    identity: std::sync::Mutex<Option<(String, Network)>>,
}

impl Drop for Access {
    fn drop(&mut self) {
        self.key.zeroize();
        for t in self.tokens.values_mut() {
            t.zeroize();
        }
    }
}

const METHODS: &[(&str, &str)] = &[
    ("GetNodeInfo", "node:read"),
    ("SubscribePaymentEvents", "events:read"),
    ("ListPayments", "payments:read"),
    ("Bolt11Receive", "invoices:create"),
    ("Bolt12Receive", "invoices:create"),
    ("Bolt11Send", "payments:send"),
    ("Bolt12Send", "payments:send"),
    ("OnchainReceive", "onchain:receive"),
    ("OnchainSend", "onchain:send"),
];

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::Storage)?;
    Ok(bytes)
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.macaroon.zeroize();
    }
}

pub(crate) fn parse_certificate(pem: &str) -> Result<CertificateDer<'static>, Error> {
    if pem.contains("PRIVATE KEY") {
        return Err(Error::Credentials);
    }
    let certs = rustls_pemfile::certs(&mut pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| Error::Credentials)?;
    let [cert] = certs.try_into().map_err(|_: Vec<_>| Error::Credentials)?;
    Ok(cert)
}

fn authority(endpoint: &str) -> Result<String, Error> {
    let tor = endpoint.starts_with("tor+https://");
    if !tor && !endpoint.starts_with("https://") {
        return Err(Error::Endpoint);
    }
    let url = Url::parse(endpoint.strip_prefix("tor+").unwrap_or(endpoint))
        .map_err(|_| Error::Endpoint)?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err(Error::Endpoint);
    }
    if !tor
        && url
            .host_str()
            .unwrap_or_default()
            .trim_end_matches('.')
            .ends_with(".onion")
    {
        return Err(Error::Tor);
    }
    Ok(url[Position::BeforeHost..Position::AfterPort].to_owned())
}

impl Connection {
    fn clone_connection(&self) -> Result<Self, Error> {
        let payments = match &self.payments {
            Some(access) => Some(Access {
                tokens: access.tokens.clone(),
                key: access.key,
                identity: std::sync::Mutex::new(
                    access.identity.lock().map_err(|_| Error::Storage)?.clone(),
                ),
            }),
            None => None,
        };
        Ok(Self {
            endpoint: self.endpoint.clone(),
            certificate: self.certificate.clone(),
            macaroon: self.macaroon.clone(),
            payments,
        })
    }

    fn restrict(&mut self) -> Result<(), Error> {
        authority(&self.endpoint)?;
        parse_certificate(&self.certificate)?;
        let token = self.macaroon.trim();
        let parsed = parse_reusable_macaroon(token).map_err(|_| Error::Credentials)?;
        let limits = LIMITS
            .iter()
            .filter(|limit| !parsed.caveats().iter().any(|v| v == limit.as_bytes()))
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        let restricted = derive_macaroon(token, &limits).map_err(|_| Error::Credentials)?;
        self.macaroon.zeroize();
        self.macaroon = restricted;
        Ok(())
    }
}

#[derive(uniffi::Record)]
pub struct Balances {
    pub lightning: String,
    pub onchain: String,
    pub server: String,
    pub network: String,
}

#[derive(uniffi::Record)]
pub struct RefreshResult {
    pub balances: Balances,
    pub settings: Option<Preferences>,
    pub items: Vec<ActivityItem>,
    pub warning: Option<String>,
}

fn amount(value: u64) -> String {
    let digits = value.to_string();
    let mut result = String::from("₿");
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

/// A single paired connection.
#[derive(uniffi::Object)]
pub struct Wallet(Connection);

#[uniffi::export]
impl Wallet {
    #[uniffi::constructor]
    pub fn manual(endpoint: String, certificate: String, macaroon: String) -> Result<Self, Error> {
        let mut connection = Connection {
            endpoint,
            certificate,
            macaroon,
            payments: None,
        };
        connection.restrict()?;
        Ok(Self(connection))
    }

    #[uniffi::constructor]
    pub fn scan(code: String) -> Result<Self, Error> {
        if let Some(data) = code.strip_prefix("ldkpocket:pay:1:") {
            let [endpoint, cert, token]: [String; 3] =
                serde_json::from_str(data).map_err(|_| Error::Pairing)?;
            return Self::spending(endpoint, cert, token);
        }
        let json = code.strip_prefix(PREFIX).ok_or(Error::Pairing)?;
        let wallet = Self::restore(json.as_bytes().to_vec())?;
        if wallet.can_pay() {
            return Err(Error::Pairing);
        }
        Ok(wallet)
    }

    #[uniffi::constructor]
    pub fn restore(mut data: Vec<u8>) -> Result<Self, Error> {
        let parsed = serde_json::from_slice::<Connection>(&data);
        data.zeroize();
        let mut connection = parsed.map_err(|_| Error::Pairing)?;
        connection.restrict()?;
        Ok(Self(connection))
    }

    /// Only for the platform Keystore encryption operation.
    pub fn export_for_encryption(&self) -> Result<Vec<u8>, Error> {
        serde_json::to_vec(&self.0).map_err(|_| Error::Storage)
    }

    /// Rotation preserves the encrypted activity key and requires the same node.
    pub fn rotate_certificate(&self, certificate: String) -> Result<Wallet, Error> {
        let mut replacement = Self(self.0.clone_connection()?);
        replacement.0.certificate = certificate;
        replacement.0.restrict()?;
        replacement.balances()?;
        Ok(replacement)
    }

    pub fn uses_tor(&self) -> bool {
        self.0.endpoint.starts_with("tor+https://")
    }
    pub fn server(&self) -> Result<String, Error> {
        authority(&self.0.endpoint)
    }

    /// Synchronous FFI boundary. Invoke off the UI thread.
    pub fn balances(&self) -> Result<Balances, Error> {
        let server = self.server()?;
        self.run(async {
            let mut session = self.session().await?;
            let (balances, _) = self.fetch_balances_in(&mut session, server).await?;
            Ok(balances)
        })
    }

    /// Single-session balance + activity refresh for the UI.
    pub fn refresh(&self, path: String) -> Result<RefreshResult, Error> {
        let server = self.server()?;
        let (balances, warning) = self.run(async {
            let mut session = self.session().await?;
            let (balances, net) = self.fetch_balances_in(&mut session, server).await?;
            let warning = match net {
                Some(net) => match self.sync_in(&mut session, &path, net).await {
                    Ok(()) => None,
                    Err(err) => Some(err.to_string()),
                },
                None => None,
            };
            Ok((balances, warning))
        })?;
        if !self.can_pay() {
            return Ok(RefreshResult {
                balances,
                settings: None,
                items: Vec::new(),
                warning: None,
            });
        }
        let (settings, items) = self.book_read(&path, |book| {
            Ok((book.preferences.clone(), book.activity_items()))
        })?;
        Ok(RefreshResult {
            balances,
            settings: Some(settings),
            items,
            warning,
        })
    }

    pub fn can_pay(&self) -> bool {
        self.0.payments.is_some()
    }

    #[uniffi::constructor]
    pub fn spending(
        endpoint: String,
        certificate: String,
        macaroon: String,
    ) -> Result<Self, Error> {
        let token_guard = Zeroizing::new(macaroon);
        let mut tokens = BTreeMap::new();
        for &(method, perm) in METHODS {
            let token = derive_macaroon(
                token_guard.trim(),
                &[
                    format!("permissions = {perm}"),
                    format!("method = {method}"),
                ],
            )
            .map_err(|_| Error::Credentials)?;
            tokens.insert(method.to_owned(), token);
        }
        let mut wallet = Self::manual(endpoint, certificate, token_guard.to_string())?;
        wallet.0.payments = Some(Access {
            tokens,
            key: random()?,
            identity: Default::default(),
        });
        Ok(wallet)
    }
}

impl Wallet {
    fn access(&self) -> Result<&Access, Error> {
        self.0.payments.as_ref().ok_or(Error::Denied)
    }

    pub(crate) fn cached_network(&self) -> Result<Network, Error> {
        Ok(self
            .access()?
            .identity
            .lock()
            .map_err(|_| Error::Network)?
            .as_ref()
            .ok_or(Error::Network)?
            .1)
    }

    async fn fetch_balances_in(
        &self,
        session: &mut transport::Session<'_>,
        server: String,
    ) -> Result<(Balances, Option<Network>), Error> {
        let net = if self.can_pay() {
            Some(self.verify_node_in(session).await?)
        } else {
            None
        };
        let network = net
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Balance only".to_string());
        let response = session.call(GetBalancesRequest {}).await?;
        Ok((
            Balances {
                server,
                network,
                lightning: amount(response.total_lightning_balance_sats),
                onchain: amount(response.spendable_onchain_balance_sats),
            },
            net,
        ))
    }

    pub(crate) async fn verify_node_in(
        &self,
        session: &mut transport::Session<'_>,
    ) -> Result<Network, Error> {
        let profile = self.access()?;
        let info = session.call(api::GetNodeInfoRequest {}).await?;
        use types::Network as N;
        let net = match N::from_i32(info.network).ok_or(Error::Network)? {
            N::Bitcoin => Network::Bitcoin,
            N::Testnet => Network::Testnet,
            N::Testnet4 => Network::Testnet4,
            N::Signet => Network::Signet,
            N::Regtest => Network::Regtest,
        };
        let identity = (info.node_id, net);
        if identity.0.is_empty()
            || profile
                .identity
                .lock()
                .map_err(|_| Error::Network)?
                .get_or_insert_with(|| identity.clone())
                != &identity
        {
            return Err(Error::Network);
        }
        Ok(net)
    }

    fn verify_node(&self) -> Result<Network, Error> {
        self.run(async {
            let mut session = self.session().await?;
            self.verify_node_in(&mut session).await
        })
    }

    pub fn spending_code(
        endpoint: String,
        certificate: String,
        token: String,
    ) -> Result<String, Error> {
        let token = Zeroizing::new(token);
        let narrowed = Zeroizing::new(
            derive_macaroon(
                token.trim(),
                &["permissions = node:read,events:read,payments:read,payments:send,invoices:create,onchain:receive,onchain:send".to_owned()],
            )
            .map_err(|_| Error::Credentials)?,
        );
        Self::spending(endpoint.clone(), certificate.clone(), narrowed.to_string())?;
        Ok(format!(
            "ldkpocket:pay:1:{}",
            serde_json::to_string(&[endpoint, certificate, narrowed.to_string()])
                .map_err(|_| Error::Pairing)?
        ))
    }

    pub fn pairing_code(&self) -> Result<String, Error> {
        if self.can_pay() {
            return Err(Error::Denied);
        }
        Ok(format!(
            "{PREFIX}{}",
            serde_json::to_string(&self.0).map_err(|_| Error::Pairing)?
        ))
    }
}

#[cfg(test)]
mod tests;
