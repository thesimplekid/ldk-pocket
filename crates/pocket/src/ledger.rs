use super::*;
use std::collections::BTreeSet;
use types::{Payment, PaymentDirection, PaymentStatus as ProtoStatus, payment_kind::Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum PaymentMethod {
    #[serde(rename = "BOLT11")]
    Bolt11,
    #[serde(rename = "BOLT12")]
    Bolt12,
    #[serde(rename = "On-chain")]
    Onchain,
}

impl PaymentMethod {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Bolt11 => "BOLT11",
            Self::Bolt12 => "BOLT12",
            Self::Onchain => "On-chain",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum PaymentStatus {
    Pending,
    Succeeded,
    Failed,
    Unknown,
}

impl PaymentStatus {
    pub(crate) fn from_proto(value: i32) -> Option<Self> {
        match ProtoStatus::from_i32(value) {
            Some(ProtoStatus::Pending) => Some(Self::Pending),
            Some(ProtoStatus::Succeeded) => Some(Self::Succeeded),
            Some(ProtoStatus::Failed) => Some(Self::Failed),
            None => None,
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Book {
    pub requests: Vec<Request>,
    pub items: Vec<Entry>,
    #[serde(default)]
    pub preferences: Preferences,
    #[serde(default)]
    pub watch_token: Option<String>,
    #[serde(default)]
    pub last_codes: Vec<PaymentCode>,
    pub personal: Option<String>,
    #[serde(default)]
    pub scanned_txids: BTreeSet<String>,
}

impl Drop for Book {
    fn drop(&mut self) {
        if let Some(token) = &mut self.watch_token {
            token.zeroize();
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Request {
    pub id: String,
    pub method: PaymentMethod,
    pub note: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    pub method: PaymentMethod,
    pub outgoing: bool,
    pub reference: String,
    pub remote: Option<String>,
    pub msat: u64,
    pub note: String,
    pub status: PaymentStatus,
    pub timestamp: u64,
}

#[derive(uniffi::Record)]
pub struct ActivityItem {
    pub id: String,
    pub outgoing: bool,
    pub method: PaymentMethod,
    pub value: String,
    pub note: String,
    pub status: PaymentStatus,
    pub timestamp: u64,
    pub reference: String,
}

impl Book {
    pub(crate) fn activity_items(&self) -> Vec<ActivityItem> {
        let mut rows = self
            .items
            .iter()
            .map(|e| ActivityItem {
                id: e.id.clone(),
                outgoing: e.outgoing,
                method: e.method,
                value: display(e.msat),
                note: e.note.clone(),
                status: e.status,
                timestamp: e.timestamp,
                reference: e.remote.clone().unwrap_or_else(|| e.reference.clone()),
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|e| std::cmp::Reverse(e.timestamp));
        rows
    }

    pub fn reserve(&mut self, attempt: Entry) -> Result<(), Error> {
        if self.items.iter().any(|row| {
            row.id == attempt.id
                || (row.outgoing
                    && row.reference == attempt.reference
                    && row.method == attempt.method
                    && (row.status == PaymentStatus::Unknown
                        || row.status == PaymentStatus::Pending
                        || (row.method == PaymentMethod::Bolt11
                            && row.status == PaymentStatus::Succeeded)))
        }) {
            return Err(Error::Duplicate);
        }
        self.items.push(attempt);
        Ok(())
    }

    pub fn reconcile(&mut self, p: Payment) {
        let Some(kind) = p.kind.and_then(|k| k.kind) else {
            return;
        };
        let (method, reference) = match kind {
            Kind::Bolt11(b) => (PaymentMethod::Bolt11, b.hash),
            Kind::Bolt12Offer(b) => (PaymentMethod::Bolt12, b.offer_id),
            Kind::Onchain(b) => (PaymentMethod::Onchain, b.txid),
            _ => return,
        };
        if p.payment_id.is_empty() || reference.is_empty() {
            return;
        }
        let Some(status) = PaymentStatus::from_proto(p.status) else {
            return;
        };
        if p.direction == PaymentDirection::Outbound as i32 {
            // Only a response to our own send establishes outbound ownership.
            if let Some(row) = self.items.iter_mut().find(|e| {
                e.outgoing
                    && e.method == method
                    && (e.remote.as_ref() == Some(&p.payment_id)
                        || (method == PaymentMethod::Onchain
                            && e.remote.as_ref() == Some(&reference)))
            }) {
                row.status = status;
                row.remote = Some(p.payment_id);
            }
            return;
        }
        if p.direction != PaymentDirection::Inbound as i32 || method == PaymentMethod::Onchain {
            return;
        }
        let Some(request) = self
            .requests
            .iter()
            .find(|r| r.method == method && r.id == reference)
        else {
            return;
        };
        let Some(value) = p.amount_msat else { return };
        let id = format!("in-{}", p.payment_id);
        if let Some(old) = self.items.iter_mut().find(|e| e.id == id) {
            old.status = status;
            old.msat = value;
        } else {
            self.items.push(Entry {
                id,
                reference,
                method,
                remote: Some(p.payment_id),
                outgoing: false,
                msat: value,
                status,
                note: request.note.clone(),
                timestamp: p.latest_update_timestamp,
            });
        }
    }
}

pub(crate) fn display(msat: u64) -> String {
    let base = amount(msat / 1000);
    if msat.is_multiple_of(1000) {
        base
    } else {
        format!("{base}.{:03}", msat % 1000)
    }
}

#[uniffi::export]
impl Wallet {
    /// Only celebrate actual settlement of this attempt or a new receipt for the open request.
    pub fn settlement(
        &self,
        path: String,
        attempt: Option<String>,
        codes: Vec<PaymentCode>,
        seen: Vec<String>,
    ) -> Result<Option<String>, Error> {
        self.book_read(&path, |book| {
            Ok(book
                .items
                .iter()
                .find(|row| {
                    if row.status != PaymentStatus::Succeeded || seen.contains(&row.id) {
                        return false;
                    }
                    match &attempt {
                        Some(id) => row.outgoing && &row.id == id,
                        None => {
                            !row.outgoing
                                && codes.iter().any(|code| {
                                    let method = code.method.or(match code.label.as_str() {
                                        "BOLT11" => Some(PaymentMethod::Bolt11),
                                        "BOLT12" | "Personal offer" => Some(PaymentMethod::Bolt12),
                                        "On-chain" => Some(PaymentMethod::Onchain),
                                        _ => None,
                                    });
                                    method == Some(row.method)
                                        && code.request_id.as_ref() == Some(&row.reference)
                                })
                        }
                    }
                })
                .map(|r| r.id.clone()))
        })
    }

    pub fn history(&self, path: String) -> Result<Vec<ActivityItem>, Error> {
        self.book_read(&path, |b| Ok(b.activity_items()))
    }

    pub fn edit_note(&self, path: String, id: String, note: String) -> Result<(), Error> {
        self.book_write(&path, |b| {
            b.items
                .iter_mut()
                .find(|e| e.id == id)
                .ok_or(Error::Request)?
                .note = note;
            Ok(())
        })
    }

    pub fn sync(&self, path: String) -> Result<(), Error> {
        self.run(async {
            let mut session = self.session().await?;
            let net = self.verify_node_in(&mut session).await?;
            self.sync_in(&mut session, &path, net).await
        })
    }
}

impl Wallet {
    pub(crate) async fn sync_in(
        &self,
        session: &mut transport::Session<'_>,
        path: &str,
        net: Network,
    ) -> Result<(), Error> {
        let mut owned = self.book_read(path, |b| Ok(b.clone()))?;
        if owned.items.is_empty() && owned.requests.is_empty() {
            return Ok(());
        }

        let backend_error = self.scan_owned_in(session, &mut owned, net).await?;
        let items = std::mem::take(&mut owned.items);
        let scanned_txids = std::mem::take(&mut owned.scanned_txids);
        self.book_write(path, |b| {
            for e in items {
                if let Some(row) = b.items.iter_mut().find(|r| r.id == e.id) {
                    if row.remote.is_some() && e.remote.is_some() {
                        row.status = e.status;
                        row.remote = e.remote;
                        row.msat = e.msat;
                        if e.timestamp > row.timestamp {
                            row.timestamp = e.timestamp;
                        }
                    }
                } else if !e.outgoing {
                    b.items.push(e);
                }
            }
            b.scanned_txids.extend(scanned_txids);
            Ok(())
        })?;
        if backend_error {
            Err(Error::Backend)
        } else {
            Ok(())
        }
    }

    pub(crate) async fn scan_owned_in(
        &self,
        session: &mut transport::Session<'_>,
        owned: &mut Book,
        net: Network,
    ) -> Result<bool, Error> {
        let mut backend_error = false;
        let mut page_token = None;
        let mut seen = std::collections::HashSet::new();
        let has_onchain_req = owned
            .requests
            .iter()
            .any(|r| r.method == PaymentMethod::Onchain);
        let mut chain_client: Option<chain::ChainClient<'_>> = None;
        loop {
            let page = session
                .call(api::ListPaymentsRequest { page_token })
                .await
                .map_err(|e| match e {
                    Error::Denied | Error::Tor => e,
                    _ => Error::Sync,
                })?;
            for p in page.payments {
                if !owned.preferences.backend.is_empty()
                    && p.direction == PaymentDirection::Inbound as i32
                    && has_onchain_req
                    && let Some(Kind::Onchain(chain)) =
                        p.kind.as_ref().and_then(|k| k.kind.as_ref())
                {
                    if owned.scanned_txids.contains(&chain.txid) {
                        owned.credit_status(&p, &chain.txid);
                    } else {
                        let client = match &mut chain_client {
                            Some(c) => Ok(c),
                            None => chain::ChainClient::new(self, &owned.preferences.backend)
                                .map(|c| chain_client.insert(c)),
                        };
                        match client {
                            Ok(client) => match client.transaction(&chain.txid).await {
                                Ok(tx) => {
                                    owned.credit(&p, &tx, net);
                                    owned.scanned_txids.insert(chain.txid.clone());
                                }
                                Err(_) => backend_error = true,
                            },
                            Err(_) => backend_error = true,
                        }
                    }
                }
                owned.reconcile(p);
            }
            page_token = page.next_page_token;
            match &page_token {
                None => break,
                Some(t) if t.is_empty() => break,
                Some(t) if !seen.insert(t.clone()) => return Err(Error::Sync),
                _ => {}
            }
        }
        Ok(backend_error)
    }
}
