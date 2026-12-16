//! Minimal background capability. No profile key, spending tokens, notes, or balances.
use super::*;
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, PartialEq)]
struct Watch {
    endpoint: String,
    certificate: String,
    token: String,
    net: Network,
    backend: String,
    requests: Vec<(PaymentMethod, String)>,
    seen: BTreeSet<String>,
    #[serde(default)]
    scanned_txids: BTreeSet<String>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.token.zeroize();
    }
}

#[derive(uniffi::Enum)]
pub enum WatchExport {
    Disabled,
    Unchanged,
    Updated { payload: Vec<u8> },
}

#[derive(uniffi::Record)]
pub struct WatchPoll {
    pub updated: Option<Vec<u8>>,
    pub notify: bool,
}

#[uniffi::export]
impl Wallet {
    pub fn export_watch(
        &self,
        path: String,
        existing: Option<Vec<u8>>,
    ) -> Result<WatchExport, Error> {
        let existing_watch = existing.and_then(|mut raw| {
            let parsed = serde_json::from_slice::<Watch>(&raw).ok();
            raw.zeroize();
            parsed
        });
        self.book_read(&path, |b| {
            let Some(token) = &b.watch_token else {
                return Ok(WatchExport::Disabled);
            };
            let net = self.cached_network()?;
            let mut seen: BTreeSet<String> = b
                .items
                .iter()
                .filter(|e| !e.outgoing && e.status == PaymentStatus::Succeeded)
                .map(|e| e.id.clone())
                .collect();
            let mut scanned_txids = b.scanned_txids.clone();
            if let Some(prev) = &existing_watch
                && prev.endpoint == self.0.endpoint
                && prev.net == net
            {
                seen.extend(prev.seen.iter().cloned());
                scanned_txids.extend(prev.scanned_txids.iter().cloned());
            }
            let config = Watch {
                endpoint: self.0.endpoint.clone(),
                certificate: self.0.certificate.clone(),
                token: token.clone(),
                net,
                backend: b.preferences.backend.clone(),
                requests: b
                    .requests
                    .iter()
                    .map(|r| (r.method, r.id.clone()))
                    .collect(),
                seen,
                scanned_txids,
            };
            if existing_watch.as_ref() == Some(&config) {
                return Ok(WatchExport::Unchanged);
            }
            Ok(WatchExport::Updated {
                payload: serde_json::to_vec(&config).map_err(|_| Error::Storage)?,
            })
        })
    }
}

#[uniffi::export]
pub fn poll_watch(mut payload: Vec<u8>) -> Result<WatchPoll, Error> {
    let parsed = serde_json::from_slice::<Watch>(&payload);
    payload.zeroize();
    let mut w = parsed.map_err(|_| Error::Storage)?;
    if w.requests.is_empty() {
        return Ok(WatchPoll {
            updated: None,
            notify: false,
        });
    }
    let wallet = Wallet(Connection {
        endpoint: w.endpoint.clone(),
        certificate: w.certificate.clone(),
        macaroon: String::new(),
        payments: Some(Access {
            tokens: BTreeMap::from([("ListPayments".into(), w.token.clone())]),
            key: [0; 32],
            identity: Default::default(),
        }),
    });
    let mut owned = ledger::Book::default();
    owned.preferences.backend = w.backend.clone();
    owned.scanned_txids = w.scanned_txids.clone();
    owned.requests = w
        .requests
        .iter()
        .map(|(method, id)| ledger::Request {
            method: *method,
            id: id.clone(),
            note: String::new(),
        })
        .collect();
    let failed = wallet.run(async {
        let mut session = wallet.session().await?;
        wallet.scan_owned_in(&mut session, &mut owned, w.net).await
    })?;
    let old_seen = w.seen.len();
    let old_scanned = w.scanned_txids.len();
    for row in std::mem::take(&mut owned.items) {
        if row.status == PaymentStatus::Succeeded {
            w.seen.insert(row.id);
        }
    }
    w.scanned_txids
        .extend(std::mem::take(&mut owned.scanned_txids));
    let notify = w.seen.len() > old_seen;
    let changed = notify || w.scanned_txids.len() > old_scanned;
    if notify {
        return Ok(WatchPoll {
            updated: Some(serde_json::to_vec(&w).map_err(|_| Error::Storage)?),
            notify: true,
        });
    }
    if failed {
        return Err(Error::Backend);
    }
    Ok(WatchPoll {
        updated: if changed {
            Some(serde_json::to_vec(&w).map_err(|_| Error::Storage)?)
        } else {
            None
        },
        notify: false,
    })
}
