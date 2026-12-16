//! Events are hints only. Reconcile with the ledger before displaying a payment.
use super::*;
use http_body_util::BodyExt;
use ldk_server_client::ldk_server_grpc::events::EventEnvelope;
use prost::Message;
use std::sync::Arc;
use tokio::sync::{Mutex, watch};

const METHOD: &str = "SubscribePaymentEvents";

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum PaymentUpdate {
    Connected,
    Changed,
    Disconnected,
    Unavailable,
}

#[derive(uniffi::Object)]
pub struct PaymentEvents {
    updates: Mutex<watch::Receiver<PaymentUpdate>>,
    _task: transport::AbortOnDrop,
}

#[uniffi::export]
impl PaymentEvents {
    // A single pending wakeup covers any burst of node-wide events.
    pub async fn next_update(&self) -> PaymentUpdate {
        let mut rx = self.updates.lock().await;
        if rx.changed().await.is_err() {
            return PaymentUpdate::Disconnected;
        }
        *rx.borrow_and_update()
    }
}

#[uniffi::export]
impl Wallet {
    pub fn subscribe_payments(self: Arc<Self>) -> Result<Arc<PaymentEvents>, Error> {
        if !self.access()?.tokens.contains_key(METHOD) {
            return Err(Error::Denied);
        }
        let (tx, rx) = watch::channel(PaymentUpdate::Disconnected);
        let task = transport::runtime()?.spawn(async move {
            let end = match self.payment_stream(&tx).await {
                Err(Error::Denied) => PaymentUpdate::Unavailable,
                _ => PaymentUpdate::Disconnected,
            };
            let _ = tx.send(end);
        });
        Ok(Arc::new(PaymentEvents {
            updates: Mutex::new(rx),
            _task: transport::AbortOnDrop(task.abort_handle()),
        }))
    }
}

fn stream_error(headers: &hyper::HeaderMap) -> Error {
    match headers.get("grpc-status").map(|s| s.as_bytes()) {
        Some(b"7" | b"12" | b"16") => Error::Denied,
        _ => Error::Connection,
    }
}

impl Wallet {
    async fn payment_stream(&self, tx: &watch::Sender<PaymentUpdate>) -> Result<(), Error> {
        let timeout = if self.uses_tor() { 120 } else { 30 };
        // Keep the HTTP/2 driver alive until the stream ends or the handle closes.
        let (_session, response) = tokio::time::timeout(Duration::from_secs(timeout), async {
            let mut session = self.session().await?;
            let response = session
                .request(METHOD, api::SubscribePaymentEventsRequest {})
                .await?;
            Ok::<_, Error>((session, response))
        })
        .await
        .map_err(|_| Error::Connection)??;
        if response.headers().contains_key("grpc-status") {
            return Err(stream_error(response.headers()));
        }
        tx.send(PaymentUpdate::Connected)
            .map_err(|_| Error::Connection)?;
        let mut body = response.into_body();
        let mut pending = Vec::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|_| Error::Connection)?;
            if let Some(headers) = frame.trailers_ref() {
                return Err(stream_error(headers));
            }
            if let Some(data) = frame.data_ref()
                && payment_hint(&mut pending, data)?
            {
                tx.send(PaymentUpdate::Changed)
                    .map_err(|_| Error::Connection)?;
            }
        }
        Err(Error::Connection)
    }
}

// HTTP/2 DATA boundaries need not coincide with gRPC envelopes.
fn payment_hint(pending: &mut Vec<u8>, data: &[u8]) -> Result<bool, Error> {
    pending.extend_from_slice(data);
    let mut bytes = pending.as_slice();
    let mut changed = false;
    while bytes.len() >= 5 {
        let len = u32::from_be_bytes(bytes[1..5].try_into().unwrap()) as usize;
        if bytes[0] != 0 || len > 1024 * 1024 {
            return Err(Error::Connection);
        }
        if bytes.len() < 5 + len {
            break;
        }
        let envelope = EventEnvelope::decode(&bytes[5..5 + len]).map_err(|_| Error::Connection)?;
        changed |= envelope.event.is_some();
        bytes = &bytes[5 + len..];
    }
    pending.drain(..pending.len() - bytes.len());
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_coalesced_envelopes_are_bounded() {
        // PaymentReceived with default fields.
        let frame = [0, 0, 0, 0, 2, 0x12, 0];
        let mut pending = Vec::new();
        assert!(!payment_hint(&mut pending, &frame[..6]).unwrap());
        assert!(payment_hint(&mut pending, &[&frame[6..], &frame, &frame[..2]].concat()).unwrap());
        assert_eq!(pending, frame[..2]);
        assert!(payment_hint(&mut pending, &frame[2..]).unwrap());
        assert!(pending.is_empty());
        assert!(payment_hint(&mut vec![], &[1, 0, 0, 0, 0]).is_err());
        assert!(payment_hint(&mut vec![], &[0, 0, 16, 0, 1]).is_err());
    }
}
