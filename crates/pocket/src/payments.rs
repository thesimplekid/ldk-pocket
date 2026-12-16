use super::*;
use bitcoin::{Address, Amount, constants::ChainHash, hex::DisplayHex};
use ledger::{Entry, Request, display};
use lightning::offers::offer::{Amount as OfferAmount, Offer};
use lightning_invoice::Bolt11Invoice;
use std::{
    str::FromStr,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn units(input: &str) -> Result<Option<u64>, Error> {
    let n = input.trim();
    if n.is_empty() {
        return Ok(None);
    }
    if !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Amount);
    }
    let n = n.parse::<u64>().map_err(|_| Error::Amount)?;
    if n == 0 || n > Amount::MAX_MONEY.to_sat() {
        return Err(Error::Amount);
    }
    Ok(Some(n * 1000))
}

pub(crate) fn parse_fee_sats(input: &str) -> Result<u64, Error> {
    let trimmed = input.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Amount);
    }
    let sats = trimmed.parse::<u64>().map_err(|_| Error::Amount)?;
    if sats > Amount::MAX_MONEY.to_sat() {
        return Err(Error::Amount);
    }
    Ok(sats)
}

#[derive(Default)]
struct Target {
    address: Option<String>,
    invoice: Option<String>,
    offer: Option<String>,
    msat: Option<u64>,
}
fn target(input: &str) -> Result<Target, Error> {
    let input = input.trim();
    if input.is_empty() || input.len() > 16384 {
        return Err(Error::Request);
    }
    let mut t = Target::default();
    let plain = match input.split_once(':') {
        Some((scheme, body)) if scheme.eq_ignore_ascii_case("bitcoin") => {
            let (address, params) = body.split_once('?').unwrap_or((body, ""));
            if !address.is_empty() {
                t.address = Some(address.into())
            }
            for (key, value) in url::form_urlencoded::parse(params.as_bytes()) {
                let key = key.to_ascii_lowercase();
                match key.as_str() {
                    "amount" if t.msat.is_none() => {
                        if !value.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                            return Err(Error::Amount);
                        }
                        let sat = Amount::from_str_in(&value, bitcoin::Denomination::Bitcoin)
                            .map_err(|_| Error::Amount)?
                            .to_sat();
                        t.msat = units(&sat.to_string())?;
                    }
                    "lightning" if t.invoice.is_none() => t.invoice = Some(value.into_owned()),
                    "lno" if t.offer.is_none() => t.offer = Some(value.into_owned()),
                    "lno" | "lightning" | "amount" => return Err(Error::Request),
                    k if k.starts_with("req-") => return Err(Error::Request),
                    _ => {}
                }
            }
            return Ok(t);
        }
        Some((scheme, body)) if scheme.eq_ignore_ascii_case("lightning") => body,
        Some(_) => return Err(Error::Request),
        None => input,
    };
    let lower = plain.to_ascii_lowercase();
    if lower.starts_with("lno1") {
        t.offer = Some(plain.into());
    } else if lower.starts_with("ln") {
        t.invoice = Some(plain.into());
    } else {
        t.address = Some(plain.into())
    }
    Ok(t)
}

#[derive(uniffi::Record, Clone)]
pub struct Summary {
    pub method: PaymentMethod,
    pub value: String,
    pub destination: String,
    pub description: String,
    pub fee: String,
    pub network: String,
}
#[derive(uniffi::Object)]
pub struct Review {
    summary: Summary,
    entry: Entry,
    expires: u64,
    fee_msat: u64,
    rate: Option<u64>,
    fixed: bool,
    network: Network,
    session: [u8; 32],
}
#[uniffi::export]
impl Review {
    pub fn attempt_id(&self) -> String {
        self.entry.id.clone()
    }
    pub fn summary(&self) -> Summary {
        self.summary.clone()
    }
}

struct Decoded {
    method: PaymentMethod,
    destination: String,
    reference: String,
    description: String,
    fixed: Option<u64>,
    amount: Option<u64>,
    expires: u64,
}

#[derive(uniffi::Record)]
pub struct PaymentHint {
    pub method: PaymentMethod,
    pub value: Option<String>,
}

fn decode(t: Target, net: Network) -> Result<Decoded, Error> {
    let (method, destination, reference, description, fixed, expires) = if let Some(raw) = t.offer {
        let offer = Offer::from_str(&raw).map_err(|_| Error::Request)?;
        if !offer.supports_chain(ChainHash::using_genesis_block(net)) || offer.expects_quantity() {
            return Err(Error::Request);
        }
        let fixed = match offer.amount() {
            Some(OfferAmount::Bitcoin { amount_msats }) => Some(amount_msats),
            None => None,
            _ => return Err(Error::Request),
        };
        (
            PaymentMethod::Bolt12,
            offer.to_string(),
            offer.id().0.to_lower_hex_string(),
            offer
                .description()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            fixed,
            offer.absolute_expiry().map_or(u64::MAX, |d| d.as_secs()),
        )
    } else if let Some(raw) = t.invoice {
        let invoice = raw.parse::<Bolt11Invoice>().map_err(|_| Error::Request)?;
        if invoice.network() != net
            && !(net == Network::Testnet4 && invoice.network() == Network::Testnet)
        {
            return Err(Error::Network);
        }
        (
            PaymentMethod::Bolt11,
            invoice.to_string(),
            invoice.payment_hash().to_string(),
            invoice.description().to_string(),
            invoice.amount_milli_satoshis(),
            invoice.expires_at().ok_or(Error::Request)?.as_secs(),
        )
    } else {
        let address = Address::from_str(&t.address.ok_or(Error::Request)?)
            .map_err(|_| Error::Request)?
            .require_network(net)
            .map_err(|_| Error::Network)?;
        (
            PaymentMethod::Onchain,
            address.to_string(),
            address.to_string(),
            String::new(),
            None,
            u64::MAX,
        )
    };
    let amount = fixed.or(t.msat);
    if expires <= now() || fixed.zip(t.msat).is_some_and(|(a, b)| a != b) {
        return Err(Error::Request);
    }
    if amount.is_some_and(|n| n == 0 || n > Amount::MAX_MONEY.to_sat() * 1000) {
        return Err(Error::Amount);
    }
    Ok(Decoded {
        method,
        destination,
        reference,
        description,
        fixed,
        amount,
        expires,
    })
}

fn parse(
    decoded: Decoded,
    net: Network,
    custom: Option<u64>,
    fee_msat: u64,
    note: String,
) -> Result<Review, Error> {
    let Decoded {
        method,
        destination,
        reference,
        description,
        fixed,
        amount,
        expires,
    } = decoded;
    let msat = amount.or(custom).ok_or(Error::Amount)?;
    if msat == 0
        || msat > Amount::MAX_MONEY.to_sat() * 1000
        || [amount, custom].into_iter().flatten().any(|n| n != msat)
    {
        return Err(Error::Amount);
    }

    let summary = Summary {
        method,
        value: display(msat),
        destination,
        description,
        network: net.to_string(),
        fee: if method == PaymentMethod::Onchain {
            "Node fee estimate".into()
        } else {
            format!("Maximum routing fee {}", display(fee_msat))
        },
    };
    let entry = Entry {
        id: random::<16>()?.to_lower_hex_string(),
        reference,
        method,
        msat,
        note,
        remote: None,
        status: PaymentStatus::Unknown,
        outgoing: true,
        timestamp: now(),
    };
    Ok(Review {
        summary,
        entry,
        network: net,
        fee_msat,
        rate: None,
        fixed: fixed.is_some(),
        expires,
        session: [0; 32],
    })
}

fn route(max: u64) -> types::RouteParametersConfig {
    use ldk_server_client::*;
    types::RouteParametersConfig {
        max_total_routing_fee_msat: Some(max),
        max_total_cltv_expiry_delta: DEFAULT_MAX_TOTAL_CLTV_EXPIRY_DELTA,
        max_path_count: DEFAULT_MAX_PATH_COUNT,
        max_channel_saturation_power_of_half: DEFAULT_MAX_CHANNEL_SATURATION_POWER_OF_HALF,
    }
}
impl Wallet {
    fn submit(&self, r: &Review) -> Result<String, Error> {
        let amount_msat = (!r.fixed).then_some(r.entry.msat);
        let route_parameters = Some(route(r.fee_msat));
        let dest = r.summary.destination.clone();
        Ok(match r.entry.method {
            PaymentMethod::Bolt11 => {
                self.call(api::Bolt11SendRequest {
                    invoice: dest,
                    amount_msat,
                    route_parameters,
                })?
                .payment_id
            }
            PaymentMethod::Bolt12 => {
                self.call(api::Bolt12SendRequest {
                    offer: dest,
                    amount_msat,
                    quantity: None,
                    payer_note: None,
                    route_parameters,
                })?
                .payment_id
            }
            PaymentMethod::Onchain => {
                self.call(api::OnchainSendRequest {
                    address: dest,
                    amount: Some(api::onchain_send_request::Amount::AmountSats(
                        r.entry.msat / 1000,
                    )),
                    fee_rate_sat_per_vb: r.rate,
                })?
                .txid
            }
        })
    }
}

#[uniffi::export]
impl Wallet {
    /// Local-only preview. Review still verifies identity and expiry with the live node.
    pub fn inspect_payment(&self, input: String) -> Result<PaymentHint, Error> {
        let net = self.cached_network()?;
        let decoded = decode(target(&input)?, net)?;
        Ok(PaymentHint {
            method: decoded.method,
            value: decoded.amount.map(display),
        })
    }

    pub fn review(
        &self,
        path: String,
        priority: u32,
        input: String,
        amount: String,
        max_fee: String,
        note: String,
    ) -> Result<Review, Error> {
        let net = self.verify_node()?;
        let decoded = decode(target(&input)?, net)?;
        let fee = if decoded.method == PaymentMethod::Onchain {
            0
        } else {
            parse_fee_sats(&max_fee)? * 1000
        };
        let mut r = parse(decoded, net, units(&amount)?, fee, note)?;
        if r.entry.method == PaymentMethod::Onchain {
            r.rate = self.rate(&self.preferences(path)?.backend, priority)?;
            if let Some(n) = r.rate {
                r.summary.fee = format!("Fee rate ₿{n}/vB · total set by node")
            }
        }
        r.session = ring::digest::digest(&ring::digest::SHA256, &self.access()?.key)
            .as_ref()
            .try_into()
            .map_err(|_| Error::Storage)?;
        Ok(r)
    }

    /// Only submit a previously reviewed, immutable payment for this profile.
    pub fn confirm(&self, path: String, review: Arc<Review>) -> Result<(), Error> {
        if review.session
            != ring::digest::digest(&ring::digest::SHA256, &self.access()?.key).as_ref()
            || review.network != self.verify_node()?
        {
            return Err(Error::Network);
        }
        if now() >= review.expires || now().saturating_sub(review.entry.timestamp) > 300 {
            return Err(Error::Request);
        }
        self.book_write(&path, |b| b.reserve(review.entry.clone()))?;
        // From this point a transport error cannot prove the node didn't pay.
        let result = self.submit(&review);
        let remote = match result {
            Ok(id) if !id.is_empty() => id,
            Err(Error::Denied | Error::Request) => {
                self.book_write(&path, |b| {
                    b.items
                        .iter_mut()
                        .find(|r| r.id == review.entry.id)
                        .ok_or(Error::Storage)?
                        .status = PaymentStatus::Failed;
                    Ok(())
                })?;
                return result.map(|_| ());
            }
            _ => return Err(Error::Uncertain),
        };
        self.book_write(&path, |b| {
            let row = b
                .items
                .iter_mut()
                .find(|r| r.id == review.entry.id)
                .ok_or(Error::Storage)?;
            row.remote = Some(remote);
            row.status = PaymentStatus::Pending;
            Ok(())
        })
        .map_err(|_| Error::Uncertain)
    }
}

#[derive(uniffi::Enum, Clone, Copy, PartialEq)]
pub enum ReceiveMode {
    Unified,
    Invoice,
    Offer,
    Address,
    Personal,
}
#[derive(uniffi::Record, Serialize, Deserialize, Clone, PartialEq)]
pub struct PaymentCode {
    pub label: String,
    pub text: String,
    #[serde(default)]
    pub method: Option<PaymentMethod>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
}

#[uniffi::export]
impl Wallet {
    pub fn receive(
        &self,
        path: String,
        mode: ReceiveMode,
        amount: String,
        description: String,
        note: String,
    ) -> Result<Vec<PaymentCode>, Error> {
        let personal = mode == ReceiveMode::Personal;
        if personal && let Some(text) = self.book_read(&path, |b| Ok(b.personal.clone()))? {
            self.verify_node()?;
            return Ok(vec![PaymentCode {
                method: Some(PaymentMethod::Bolt12),
                request_id: Some(
                    Offer::from_str(&text)
                        .map_err(|_| Error::Request)?
                        .id()
                        .0
                        .to_lower_hex_string(),
                ),
                value: None,
                label: "Personal offer".into(),
                text,
            }]);
        }
        let amount_msat = if personal { None } else { units(&amount)? };
        let (description, note) = if personal {
            ("LDK Pocket".into(), String::new())
        } else {
            (description, note)
        };
        let all = mode == ReceiveMode::Unified;
        let (codes, new_requests, new_personal) = self.run(async {
            let mut session = self.session().await?;
            let net = self.verify_node_in(&mut session).await?;
            let mut codes = Vec::new();
            let mut new_requests = Vec::new();
            let mut new_personal = None;
            let mut add = |method: PaymentMethod, id: String, text: String| -> Result<(), Error> {
                if id.is_empty() || text.is_empty() {
                    return Err(Error::Request);
                }
                new_requests.push(Request {
                    id: id.clone(),
                    method,
                    note: note.clone(),
                });
                if personal {
                    new_personal = Some(text.clone());
                }
                codes.push(PaymentCode {
                    method: Some(method),
                    request_id: Some(id),
                    value: amount_msat.map(display),
                    label: if personal {
                        "Personal offer".into()
                    } else {
                        method.label().into()
                    },
                    text,
                });
                Ok(())
            };

            if all || mode == ReceiveMode::Invoice {
                let result = session
                    .call(api::Bolt11ReceiveRequest {
                        amount_msat,
                        description: Some(types::Bolt11InvoiceDescription {
                            kind: Some(types::bolt11_invoice_description::Kind::Direct(
                                description.clone(),
                            )),
                        }),
                        expiry_secs: 3600,
                    })
                    .await?;
                let invoice = result
                    .invoice
                    .parse::<Bolt11Invoice>()
                    .map_err(|_| Error::Request)?;
                if invoice.payment_hash().to_string() != result.payment_hash
                    || invoice.amount_milli_satoshis() != amount_msat
                    || (invoice.network() != net
                        && !(net == Network::Testnet4 && invoice.network() == Network::Testnet))
                {
                    return Err(Error::Request);
                }
                add(PaymentMethod::Bolt11, result.payment_hash, result.invoice)?;
            }
            if all || personal || mode == ReceiveMode::Offer {
                let result = session
                    .call(api::Bolt12ReceiveRequest {
                        amount_msat,
                        description,
                        quantity: None,
                        expiry_secs: (!personal).then_some(86400),
                    })
                    .await?;
                let offer = Offer::from_str(&result.offer).map_err(|_| Error::Request)?;
                if offer.id().0.to_lower_hex_string() != result.offer_id
                    || !offer.supports_chain(ChainHash::using_genesis_block(net))
                    || offer.amount()
                        != amount_msat.map(|amount_msats| OfferAmount::Bitcoin { amount_msats })
                {
                    return Err(Error::Request);
                }
                add(PaymentMethod::Bolt12, result.offer_id, result.offer)?;
            }
            if all || mode == ReceiveMode::Address {
                let result = session.call(api::OnchainReceiveRequest {}).await?;
                let address = Address::from_str(&result.address)
                    .map_err(|_| Error::Request)?
                    .require_network(net)
                    .map_err(|_| Error::Network)?
                    .to_string();
                let suffix = amount_msat
                    .map(|n| {
                        format!(
                            "amount={}",
                            Amount::from_sat(n / 1000).to_string_in(bitcoin::Denomination::Bitcoin)
                        )
                    })
                    .unwrap_or_default();
                let text = if suffix.is_empty() {
                    address.clone()
                } else {
                    format!("bitcoin:{address}?{suffix}")
                };
                add(PaymentMethod::Onchain, address.clone(), text)?;
                if all {
                    let prefix = if suffix.is_empty() {
                        suffix
                    } else {
                        format!("{suffix}&")
                    };
                    let text = format!(
                        "bitcoin:{address}?{prefix}lno={}&lightning={}",
                        codes[1].text, codes[0].text
                    );
                    codes.insert(
                        0,
                        PaymentCode {
                            method: None,
                            request_id: None,
                            value: amount_msat.map(display),
                            label: "Unified".into(),
                            text,
                        },
                    );
                }
            }
            Ok((codes, new_requests, new_personal))
        })?;
        self.book_write(&path, |b| {
            b.requests.extend(new_requests);
            if let Some(offer) = new_personal {
                b.personal = Some(offer);
            }
            b.last_codes = codes.clone();
            Ok(())
        })?;
        Ok(codes)
    }

    pub fn last_request(&self, path: String) -> Result<Vec<PaymentCode>, Error> {
        self.book_read(&path, |b| Ok(b.last_codes.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ADDR: &str = "1BoatSLRHtKNngkdXEeobR76b53LETtpyT";
    #[test]
    fn parse_btc_exactly_and_reject_unsafe_requests() {
        let uri = format!("bitcoin:{ADDR}?amount=0.00000001");
        let result = parse(
            decode(target(&uri).unwrap(), Network::Bitcoin).unwrap(),
            Network::Bitcoin,
            None,
            0,
            String::new(),
        )
        .unwrap();
        assert_eq!(result.entry.msat, 1000);
        assert_eq!(result.summary.value, "₿1");
        assert!(
            parse(
                decode(target(&uri).unwrap(), Network::Bitcoin).unwrap(),
                Network::Bitcoin,
                Some(2000),
                0,
                String::new()
            )
            .is_err()
        );
        assert!(decode(target(&uri).unwrap(), Network::Regtest).is_err());
        for suffix in [
            "amount=0",
            "amount=1e-8",
            "amount=0.000000001",
            "amount=1&amount=2",
            "req-bad=1",
            "amount=21000001",
        ] {
            assert!(
                target(&format!("bitcoin:{ADDR}?{suffix}")).is_err(),
                "{suffix}"
            );
        }
        for bad in ["0", "-1", "1.5", "1,000", "18446744073709551615"] {
            assert!(units(bad).is_err())
        }
        for bad in ["", "+10", "-1", "1.5", "2100000000000001"] {
            assert!(parse_fee_sats(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_fee_sats(" 0 ").unwrap(), 0);
        assert_eq!(parse_fee_sats("00").unwrap(), 0);
        assert_eq!(parse_fee_sats(" 10 ").unwrap(), 10);
        assert_eq!(route(123).max_total_routing_fee_msat, Some(123));
    }
    #[test]
    fn never_downgrade_invalid_preferred_rail() {
        for bad in ["lightning=broken", "lno=broken&lightning=invalid"] {
            let uri = format!("bitcoin:{ADDR}?amount=1&{bad}");
            assert!(decode(target(&uri).unwrap(), Network::Bitcoin).is_err());
        }
    }
    #[test]
    fn reservation_is_durable_and_unknown_cannot_retry() {
        let mut b = ledger::Book::default();
        let make = || {
            parse(
                decode(target(ADDR).unwrap(), Network::Bitcoin).unwrap(),
                Network::Bitcoin,
                Some(5000),
                0,
                "".into(),
            )
            .unwrap()
            .entry
        };
        let entry = make();
        b.reserve(entry.clone()).unwrap();
        let mut saved: ledger::Book =
            serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert!(matches!(saved.reserve(make()), Err(Error::Duplicate)));
        saved.items[0].status = PaymentStatus::Succeeded;
        assert!(matches!(saved.reserve(entry), Err(Error::Duplicate)));
        saved.reserve(make()).unwrap();
    }
}
