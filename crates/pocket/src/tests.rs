use super::*;
use ldk_server_client::macaroon::Macaroon;
use prost::Message;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn token() -> String {
    Macaroon::mint(&[42; 32], b"test-device").unwrap().to_hex()
}

fn tls_config(cert: &rcgen::CertifiedKey) -> tokio_rustls::TlsAcceptor {
    use tokio_rustls::{
        TlsAcceptor,
        rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
    };
    #[allow(deprecated)] // Match the pinned client’s ring backend in the loopback fixture.
    let mut config = ServerConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.cert.der().clone()],
        PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into(),
    )
    .unwrap();
    config.alpn_protocols.push(b"h2".to_vec());
    TlsAcceptor::from(Arc::new(config))
}

fn send_grpc_reply<M: Message>(
    mut reply: h2::server::SendResponse<hyper::body::Bytes>,
    msg: &M,
    status: &str,
) {
    let response = http::Response::builder()
        .header("content-type", "application/grpc")
        .body(())
        .unwrap();
    let mut send = reply.send_response(response, false).unwrap();
    if status == "0" {
        send.send_data(
            ldk_server_client::ldk_server_grpc::grpc::encode_grpc_frame(&msg.encode_to_vec()),
            false,
        )
        .unwrap();
    }
    let mut trailers = http::HeaderMap::new();
    trailers.insert("grpc-status", status.parse().unwrap());
    send.send_trailers(trailers).unwrap();
}

#[test]
fn direct_only() {
    for value in [
        "http://host",
        "https://user@host",
        "https://node.onion.:3536",
        "https://NODE.ONION",
        "https://node/foo",
        "https://node?x=y",
        "https://node#token",
        "https://node:0",
    ] {
        assert!(authority(value).is_err(), "{value}");
    }
    assert_eq!(authority("https://[::1]:3536/").unwrap(), "[::1]:3536");
}

#[test]
fn rejects_malformed_pem_certificates() {
    for bad in [
        "",
        "-----BEGIN CERTIFICATE-----",
        "-----BEGIN CERTIFICATE-----\nnot-valid-base64!!!\n-----END CERTIFICATE-----",
        "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----",
    ] {
        assert!(
            Wallet::manual("https://localhost:3536".into(), bad.into(), token()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn sealed_record_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store").to_string_lossy().into_owned();
    assert!(load_sealed(path.clone()).unwrap().is_none());
    assert!(save_sealed(path.clone(), vec![1; 28]).is_err());
    save_sealed(path.clone(), vec![7; 100]).unwrap();
    assert_eq!(load_sealed(path.clone()).unwrap(), Some(vec![7; 100]));
    forget_connection(path.clone()).unwrap();
    // Repeated forget is idempotent.
    forget_connection(path.clone()).unwrap();
    assert!(load_sealed(path).unwrap().is_none());
}

#[test]
fn formatting() {
    assert_eq!(amount(0), "₿0");
    assert_eq!(amount(1_234_567), "₿1,234,567");
    assert_eq!(amount(100), "₿100");
}

#[test]
fn pairing_and_live_tls_balance_rpc() {
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("https://{}", listener.local_addr().unwrap());
    let wallet = Wallet::manual(endpoint, cert.cert.pem(), token()).unwrap();
    let code = wallet.pairing_code().unwrap();
    assert!(!code.contains(&token()));
    assert!(Wallet::scan("ldkpocket:2:{}".into()).is_err());
    let scanned = Wallet::scan(code.clone()).unwrap();
    assert_eq!(scanned.pairing_code().unwrap(), code);
    let restored = Wallet::restore(scanned.export_for_encryption().unwrap()).unwrap();
    let server = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let acceptor = tls_config(&cert);
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            let (stream, _) = listener.accept().await.unwrap();
            let tls = acceptor.accept(stream).await.unwrap();
            let mut conn = h2::server::handshake(tls).await.unwrap();
            let (request, mut reply) = conn.accept().await.unwrap().unwrap();
            assert_eq!(request.uri().path(), "/api.LightningNode/GetBalances");
            let bound =
                Macaroon::from_hex(request.headers()["macaroon"].to_str().unwrap()).unwrap();
            assert_eq!(bound.caveats()[0], LIMITS[0].as_bytes());
            assert_eq!(bound.caveats()[1], LIMITS[1].as_bytes());
            assert!(bound.has_request_proof());
            let response = http::Response::builder()
                .header("content-type", "application/grpc")
                .body(())
                .unwrap();
            let mut send = reply.send_response(response, false).unwrap();
            // Protobuf fields 1 (total), 2 (spendable), 4 (claimable).
            send.send_data(vec![0, 0, 0, 0, 6, 8, 99, 16, 42, 32, 75].into(), false)
                .unwrap();
            let mut trailers = http::HeaderMap::new();
            trailers.insert("grpc-status", "0".parse().unwrap());
            send.send_trailers(trailers).unwrap();
            let _ = tokio::time::timeout(Duration::from_secs(2), conn.accept()).await;
        });
    });
    let balances = restored.balances().unwrap();
    assert_eq!(balances.onchain, "₿42");
    assert_eq!(balances.lightning, "₿75");
    server.join().unwrap();
}

fn spending() -> Wallet {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()])
        .unwrap()
        .cert
        .pem();
    let code = Wallet::spending_code("https://localhost:3536".into(), cert, token()).unwrap();
    assert!(!code.contains(&token()));
    Wallet::scan(code).unwrap()
}

#[test]
fn payment_profile_has_only_method_specific_credentials() {
    let wallet = spending();
    let restored = Wallet::restore(wallet.export_for_encryption().unwrap()).unwrap();
    let access = restored.access().unwrap();
    assert_eq!(access.tokens.len(), METHODS.len());
    for &(name, permission) in METHODS {
        let parsed = parse_reusable_macaroon(&access.tokens[name]).unwrap();
        assert!(parsed.verify_signature(&[42; 32]));
        assert!(
            parsed
                .caveats()
                .contains(&format!("method = {name}").into_bytes())
        );
        assert!(
            parsed
                .caveats()
                .contains(&format!("permissions = {permission}").into_bytes())
        );
    }
    assert!(restored.pairing_code().is_err());
}

fn incoming(id: &str, offer: &str) -> types::Payment {
    types::Payment {
        payment_id: id.into(),
        amount_msat: Some(5010),
        status: types::PaymentStatus::Succeeded as i32,
        direction: types::PaymentDirection::Inbound as i32,
        kind: Some(types::PaymentKind {
            kind: Some(types::payment_kind::Kind::Bolt12Offer(types::Bolt12Offer {
                offer_id: offer.into(),
                ..Default::default()
            })),
        }),
        ..Default::default()
    }
}

#[test]
fn encrypted_activity_tracks_only_own_receipts_and_keeps_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pocket").to_str().unwrap().to_string();
    save_sealed(path.clone(), vec![2; 48]).unwrap();
    let w = spending();
    w.book_write(&path, |book| {
        book.requests.push(ledger::Request {
            method: PaymentMethod::Bolt12,
            id: "my-offer".into(),
            note: "private memo".into(),
        });
        book.reconcile(incoming("other", "different"));
        let mut unrelated = incoming("actually-sent", "my-offer");
        unrelated.direction = types::PaymentDirection::Outbound as i32;
        book.reconcile(unrelated);
        book.reconcile(incoming("one", "my-offer"));
        book.reconcile(incoming("two", "my-offer"));
        Ok(())
    })
    .unwrap();
    w.edit_note(path.clone(), "in-one".into(), "new private memo".into())
        .unwrap();
    w.book_write(&path, |b| {
        b.reconcile(incoming("one", "my-offer"));
        Ok(())
    })
    .unwrap();
    let rows = w.history(path.clone()).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].value, "₿5.010");
    assert!(rows.iter().any(|r| r.note == "new private memo"));
    let bytes = std::fs::read(&path).unwrap();
    for secret in ["private memo", "my-offer", "different"] {
        assert!(
            !bytes
                .windows(secret.len())
                .any(|window| window == secret.as_bytes())
        );
    }
    assert!(matches!(
        spending().history(path.clone()),
        Err(Error::Storage)
    ));
    forget_connection(path.clone()).unwrap();
    assert!(load_sealed(path).unwrap().is_none());
}

#[test]
fn watcher_cannot_export_spending_or_notes_and_skips_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("watch").to_str().unwrap().to_string();
    save_sealed(path.clone(), vec![2; 48]).unwrap();
    let w = spending();
    *w.access().unwrap().identity.lock().unwrap() = Some(("node".into(), Network::Regtest));
    let prefs = Preferences {
        background: true,
        ..Default::default()
    };
    assert!(
        w.update_preferences(path.clone(), prefs.clone(), token())
            .is_err()
    );
    let other = Macaroon::mint(&[19; 32], b"second").unwrap().to_hex();
    w.update_preferences(path.clone(), prefs, other.clone())
        .unwrap();
    w.book_write(&path, |b| {
        b.requests.push(ledger::Request {
            id: "id".into(),
            method: PaymentMethod::Bolt11,
            note: "secret".into(),
        });
        Ok(())
    })
    .unwrap();
    let WatchExport::Updated { payload: snapshot } = w.export_watch(path.clone(), None).unwrap()
    else {
        panic!("expected updated watch payload");
    };
    assert!(matches!(
        w.export_watch(path.clone(), Some(snapshot.clone()))
            .unwrap(),
        WatchExport::Unchanged
    ));
    let json: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
    let restricted = parse_reusable_macaroon(json["token"].as_str().unwrap()).unwrap();
    assert_eq!(
        restricted.caveats(),
        [
            b"permissions = payments:read".to_vec(),
            b"method = ListPayments".to_vec()
        ]
    );
    let data = String::from_utf8(snapshot).unwrap();
    assert!(!data.contains(&other) && !data.contains("secret"));
    for value in w.access().unwrap().tokens.values() {
        assert!(!data.contains(value))
    }
    replace_watch(path.clone(), None, Some(vec![3; 32])).unwrap();
    replace_watch(path.clone(), None, None).unwrap();
    assert!(!replace_watch(path.clone(), Some(vec![3; 32]), Some(vec![4; 32])).unwrap());
    assert!(read_watch(path).unwrap().is_none());
}

#[test]
fn tor_policy_fails_closed_before_dial() {
    assert!(authority("tor+HTTPS://host").is_err());
    assert!(authority("tor+ https://host").is_err());
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()])
        .unwrap()
        .cert
        .pem();
    let w = Wallet::manual(
        format!("tor+https://{}", socket.local_addr().unwrap()),
        cert,
        token(),
    )
    .unwrap();
    assert!(w.uses_tor());
    assert!(matches!(w.balances(), Err(Error::Tor)));
    assert_eq!(
        socket.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
#[ignore = "requires scripts/chain-test.py"]
fn indexed_regtest() {
    let wallet = spending();
    let txid = std::env::var("POCKET_TEST_TX").unwrap();
    for (scheme, var) in [("https", "POCKET_TEST_HTTP"), ("ssl", "POCKET_TEST_TCP")] {
        let url = format!("{scheme}://127.0.0.1:{}", std::env::var(var).unwrap());
        let tx = wallet.transaction(&url, &txid).unwrap();
        assert_eq!(tx.compute_txid().to_string(), txid);
        let mut book = ledger::Book::default();
        let payment = types::Payment {
            status: types::PaymentStatus::Succeeded as i32,
            ..Default::default()
        };
        book.credit(&payment, &tx, Network::Regtest);
        assert!(book.items.is_empty());
        book.requests.push(ledger::Request {
            id: "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn".into(),
            method: PaymentMethod::Onchain,
            note: String::new(),
        });
        book.credit(&payment, &tx, Network::Regtest);
        assert_eq!(book.items.len(), 1);
        assert_eq!(book.items[0].msat, 5_000_000_000_000);
        assert!(wallet.transaction(&url, &"00".repeat(32)).is_err());
    }
}

// Deliver the full request to an HTTP/2 peer, then drop its response.
// On restart the same destination must still be blocked, even with a fresh review.
#[test]
fn lost_reply_survives_restart_without_replay() {
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let wallet = Wallet::spending(
        format!("https://{}", listener.local_addr().unwrap()),
        cert.cert.pem(),
        token(),
    )
    .unwrap();
    let server = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let accept = tls_config(&cert);
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                for method in [
                    "GetNodeInfo",
                    "GetNodeInfo",
                    "OnchainSend",
                    "GetNodeInfo",
                    "GetNodeInfo",
                ] {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                        .await
                        .unwrap();
                    let (req, reply) = conn.accept().await.unwrap().unwrap();
                    assert_eq!(req.uri().path(), format!("/api.LightningNode/{method}"));
                    if method == "OnchainSend" {
                        let driver = tokio::spawn(async move {
                            let _ = conn.accept().await;
                        });
                        let mut body = req.into_body();
                        let mut bytes = Vec::new();
                        while let Some(data) = body.data().await {
                            bytes.extend(data.unwrap());
                        }
                        let send = api::OnchainSendRequest::decode(&bytes[5..]).unwrap();
                        assert_eq!(send.address, "1BoatSLRHtKNngkdXEeobR76b53LETtpyT");
                        driver.abort();
                        continue;
                    }
                    let info = api::GetNodeInfoResponse {
                        node_id: "fixture".into(),
                        network: types::Network::Bitcoin as i32,
                        ..Default::default()
                    };
                    send_grpc_reply(reply, &info, "0");
                    let _ = tokio::time::timeout(Duration::from_secs(2), conn.accept()).await;
                }
            });
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book").display().to_string();
    save_sealed(path.clone(), vec![1; 48]).unwrap();
    let review = |w: &Wallet| {
        Arc::new(
            w.review(
                path.clone(),
                6,
                "1BoatSLRHtKNngkdXEeobR76b53LETtpyT".into(),
                "5000".into(),
                "10".into(),
                "local".into(),
            )
            .unwrap(),
        )
    };
    let first = review(&wallet);
    let profile = wallet.export_for_encryption().unwrap();
    assert!(matches!(
        wallet.confirm(path.clone(), first),
        Err(Error::Uncertain)
    ));
    drop(wallet);
    let restored = Wallet::restore(profile).unwrap();
    let history = restored.history(path.clone()).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].status, PaymentStatus::Unknown);
    assert!(matches!(
        restored.confirm(path.clone(), review(&restored)),
        Err(Error::Duplicate)
    ));
    server.join().unwrap();
}

#[test]
fn preview_respects_network_uri_amount_and_no_downgrade() {
    let wallet = spending();
    let address = "1BoatSLRHtKNngkdXEeobR76b53LETtpyT";
    assert!(matches!(
        wallet.inspect_payment(address.into()),
        Err(Error::Network)
    ));
    *wallet.access().unwrap().identity.lock().unwrap() = Some(("fixture".into(), Network::Bitcoin));
    let hint = wallet.inspect_payment(address.into()).unwrap();
    assert_eq!(hint.method, PaymentMethod::Onchain);
    assert!(hint.value.is_none());
    let hint = wallet
        .inspect_payment(format!("bitcoin:{address}?amount=0.000021"))
        .unwrap();
    assert_eq!(hint.value.as_deref(), Some("₿2,100"));
    assert!(
        wallet
            .inspect_payment(format!("bitcoin:{address}?lno=broken"))
            .is_err()
    );
    *wallet.access().unwrap().identity.lock().unwrap() = Some(("fixture".into(), Network::Regtest));
    assert!(matches!(
        wallet.inspect_payment(address.into()),
        Err(Error::Network)
    ));
}

#[test]
fn settlement_requires_a_new_matching_receipt_or_the_reviewed_send() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book").display().to_string();
    save_sealed(path.clone(), vec![1; 48]).unwrap();
    let wallet = spending();
    wallet
        .book_write(&path, |book| {
            for id in ["open", "other"] {
                book.requests.push(ledger::Request {
                    id: id.into(),
                    method: PaymentMethod::Bolt12,
                    note: String::new(),
                });
            }
            book.reconcile(incoming("unrelated", "other"));
            book.reconcile(incoming("earlier", "open"));
            let mut p = incoming("current", "open");
            p.status = types::PaymentStatus::Pending as i32;
            book.reconcile(p);
            Ok(())
        })
        .unwrap();
    let code = PaymentCode {
        label: "Personal offer".into(),
        method: Some(PaymentMethod::Bolt12),
        request_id: Some("open".into()),
        text: "".into(),
        value: None,
    };
    let check = |id| {
        wallet
            .settlement(
                path.clone(),
                id,
                vec![code.clone()],
                vec!["in-earlier".into()],
            )
            .unwrap()
    };
    assert_eq!(check(None), None);
    wallet
        .book_write(&path, |book| {
            book.reconcile(incoming("current", "open"));
            Ok(())
        })
        .unwrap();
    assert_eq!(check(None).as_deref(), Some("in-current"));
    assert_eq!(check(Some("in-current".into())), None);
    wallet
        .book_write(&path, |book| {
            let mut send = book.items[0].clone();
            send.outgoing = true;
            send.id = "attempt".into();
            book.items.push(send);
            Ok(())
        })
        .unwrap();
    assert_eq!(check(Some("elsewhere".into())), None);
    assert_eq!(check(Some("attempt".into())).as_deref(), Some("attempt"));
}

#[test]
fn masking_migrates_and_persists_with_encrypted_preferences() {
    let legacy: Preferences = serde_json::from_str(
        r#"{"backend":"","max_fee":"10","auth_send":true,"timeout_seconds":0,"background":false}"#,
    )
    .unwrap();
    assert!(!legacy.hide_amounts);
    let code: PaymentCode = serde_json::from_str(r#"{"label":"BOLT11","text":"legacy"}"#).unwrap();
    assert_eq!(code.request_id, None);
    assert_eq!(code.method, None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book").display().to_string();
    save_sealed(path.clone(), vec![1; 48]).unwrap();
    let w = spending();
    // Invalid max_fee values rejected at save time, valid ones normalized.
    for bad in ["+10", "-1", "", "2100000000000001"] {
        assert!(
            w.update_preferences(
                path.clone(),
                Preferences {
                    max_fee: bad.into(),
                    ..legacy.clone()
                },
                String::new(),
            )
            .is_err(),
            "{bad}"
        );
    }
    w.update_preferences(
        path.clone(),
        Preferences {
            hide_amounts: true,
            max_fee: " 00 ".into(),
            ..legacy
        },
        String::new(),
    )
    .unwrap();
    let reopened = Wallet::restore(w.export_for_encryption().unwrap()).unwrap();
    let loaded = reopened.preferences(path).unwrap();
    assert!(loaded.hide_amounts);
    assert_eq!(loaded.max_fee, "0");
}

#[test]
fn certificate_rotation_verifies_node_identity_and_keeps_activity() {
    let cert_a = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let cert_b = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("https://{}", listener.local_addr().unwrap());
    let wallet = Wallet::spending(endpoint, cert_a.cert.pem(), token()).unwrap();
    *wallet.access().unwrap().identity.lock().unwrap() = Some(("node-1".into(), Network::Bitcoin));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store").display().to_string();
    save_sealed(path.clone(), vec![5; 48]).unwrap();
    wallet
        .book_write(&path, |book| {
            book.requests.push(ledger::Request {
                id: "offer-1".into(),
                method: PaymentMethod::Bolt12,
                note: "kept note".into(),
            });
            book.reconcile(incoming("p1", "offer-1"));
            Ok(())
        })
        .unwrap();

    let cert_b_pem = cert_b.cert.pem();
    let server = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let accept = tls_config(&cert_b);
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                // 1) Wrong node_id rejected.
                {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                        .await
                        .unwrap();
                    let (req, reply) = conn.accept().await.unwrap().unwrap();
                    assert_eq!(req.uri().path(), "/api.LightningNode/GetNodeInfo");
                    send_grpc_reply(
                        reply,
                        &api::GetNodeInfoResponse {
                            node_id: "impostor".into(),
                            network: types::Network::Bitcoin as i32,
                            ..Default::default()
                        },
                        "0",
                    );
                    let _ = tokio::time::timeout(Duration::from_secs(1), conn.accept()).await;
                }
                // 2) Same node_id accepted on a single HTTP/2 session (GetNodeInfo + GetBalances).
                {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                        .await
                        .unwrap();
                    let (req1, reply1) = conn.accept().await.unwrap().unwrap();
                    assert_eq!(req1.uri().path(), "/api.LightningNode/GetNodeInfo");
                    send_grpc_reply(
                        reply1,
                        &api::GetNodeInfoResponse {
                            node_id: "node-1".into(),
                            network: types::Network::Bitcoin as i32,
                            ..Default::default()
                        },
                        "0",
                    );
                    let (req2, reply2) = conn.accept().await.unwrap().unwrap();
                    assert_eq!(req2.uri().path(), "/api.LightningNode/GetBalances");
                    send_grpc_reply(
                        reply2,
                        &api::GetBalancesResponse {
                            total_lightning_balance_sats: 120,
                            spendable_onchain_balance_sats: 30,
                            ..Default::default()
                        },
                        "0",
                    );
                    let _ = tokio::time::timeout(Duration::from_secs(1), conn.accept()).await;
                }
            });
    });

    assert!(matches!(
        wallet.rotate_certificate(cert_b_pem.clone()),
        Err(Error::Network)
    ));
    let rotated = wallet.rotate_certificate(cert_b_pem).unwrap();
    let history = rotated.history(path).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].note, "kept note");
    server.join().unwrap();
}

#[test]
fn refresh_merges_activity_preserves_notes_and_caches_watch_poll() {
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("https://{}", listener.local_addr().unwrap());
    let wallet = Wallet::spending(endpoint, cert.cert.pem(), token()).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store").display().to_string();
    save_sealed(path.clone(), vec![9; 48]).unwrap();
    let watch_macaroon = Macaroon::mint(&[77; 32], b"watch-device").unwrap().to_hex();
    wallet
        .update_preferences(
            path.clone(),
            Preferences {
                background: true,
                ..Default::default()
            },
            watch_macaroon,
        )
        .unwrap();
    wallet
        .book_write(&path, |book| {
            book.requests.push(ledger::Request {
                id: "my-offer".into(),
                method: PaymentMethod::Bolt12,
                note: "coffee".into(),
            });
            book.items.push(ledger::Entry {
                id: "out-1".into(),
                method: PaymentMethod::Bolt11,
                outgoing: true,
                reference: "hash1".into(),
                remote: Some("pay-out".into()),
                msat: 2000,
                note: "edited note".into(),
                status: PaymentStatus::Pending,
                timestamp: 10,
            });
            book.items.push(ledger::Entry {
                id: "unk-1".into(),
                method: PaymentMethod::Onchain,
                outgoing: true,
                reference: "addr".into(),
                remote: None,
                msat: 3000,
                note: "ambiguous".into(),
                status: PaymentStatus::Unknown,
                timestamp: 11,
            });
            Ok(())
        })
        .unwrap();

    let h2_connections = Arc::new(AtomicUsize::new(0));
    let conn_counter = h2_connections.clone();
    let server = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let accept = tls_config(&cert);
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                // Conn 1: wallet.refresh() -> GetNodeInfo + GetBalances + ListPayments on ONE H2 conn!
                {
                    let (stream, _) = listener.accept().await.unwrap();
                    conn_counter.fetch_add(1, Ordering::SeqCst);
                    let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                        .await
                        .unwrap();
                    for expected in ["GetNodeInfo", "GetBalances", "ListPayments"] {
                        let (req, reply) = conn.accept().await.unwrap().unwrap();
                        assert_eq!(req.uri().path(), format!("/api.LightningNode/{expected}"));
                        match expected {
                            "GetNodeInfo" => send_grpc_reply(
                                reply,
                                &api::GetNodeInfoResponse {
                                    node_id: "node-1".into(),
                                    network: types::Network::Regtest as i32,
                                    ..Default::default()
                                },
                                "0",
                            ),
                            "GetBalances" => send_grpc_reply(
                                reply,
                                &api::GetBalancesResponse {
                                    total_lightning_balance_sats: 900,
                                    spendable_onchain_balance_sats: 100,
                                    ..Default::default()
                                },
                                "0",
                            ),
                            "ListPayments" => {
                                let out_paid = types::Payment {
                                    payment_id: "pay-out".into(),
                                    amount_msat: Some(2000),
                                    status: types::PaymentStatus::Succeeded as i32,
                                    direction: types::PaymentDirection::Outbound as i32,
                                    kind: Some(types::PaymentKind {
                                        kind: Some(types::payment_kind::Kind::Bolt11(
                                            types::Bolt11 {
                                                hash: "hash1".into(),
                                                ..Default::default()
                                            },
                                        )),
                                    }),
                                    ..Default::default()
                                };
                                send_grpc_reply(
                                    reply,
                                    &api::ListPaymentsResponse {
                                        payments: vec![out_paid],
                                        next_page_token: None,
                                    },
                                    "0",
                                );
                            }
                            _ => unreachable!(),
                        }
                    }
                    let _ = tokio::time::timeout(Duration::from_secs(1), conn.accept()).await;
                }
                // Conn 2: poll_watch() receives a new inbound payment.
                // Conn 3: second poll_watch() sees the same payment -> notify=false.
                // Conn 4: third poll_watch() gets Denied (gRPC status 16) -> Error::Denied.
                for (step, status) in [(0, "0"), (1, "0"), (2, "16")] {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                        .await
                        .unwrap();
                    let (req, reply) = conn.accept().await.unwrap().unwrap();
                    assert_eq!(req.uri().path(), "/api.LightningNode/ListPayments");
                    let payments = if step < 2 {
                        vec![incoming("watch-rx-1", "my-offer")]
                    } else {
                        vec![]
                    };
                    send_grpc_reply(
                        reply,
                        &api::ListPaymentsResponse {
                            payments,
                            next_page_token: None,
                        },
                        status,
                    );
                    let _ = tokio::time::timeout(Duration::from_secs(1), conn.accept()).await;
                }
            });
    });

    let refreshed = wallet.refresh(path.clone()).unwrap();
    assert_eq!(h2_connections.load(Ordering::SeqCst), 1);
    assert_eq!(refreshed.balances.lightning, "₿900");
    assert!(refreshed.warning.is_none());
    let out = refreshed.items.iter().find(|r| r.id == "out-1").unwrap();
    assert_eq!(out.status, PaymentStatus::Succeeded);
    assert_eq!(out.note, "edited note");
    let unk = refreshed.items.iter().find(|r| r.id == "unk-1").unwrap();
    assert_eq!(unk.status, PaymentStatus::Unknown);

    // Export watch and poll twice + denied.
    let WatchExport::Updated { payload: watch_v1 } =
        wallet.export_watch(path.clone(), None).unwrap()
    else {
        panic!("expected watch payload");
    };
    let poll1 = poll_watch(watch_v1).unwrap();
    assert!(poll1.notify);
    let watch_v2 = poll1.updated.unwrap();
    // Re-exporting watch before foreground sync must preserve watch_v2's seen set!
    assert!(matches!(
        wallet
            .export_watch(path.clone(), Some(watch_v2.clone()))
            .unwrap(),
        WatchExport::Unchanged
    ));
    let poll2 = poll_watch(watch_v2.clone()).unwrap();
    assert!(!poll2.notify);
    assert!(poll2.updated.is_none());
    assert!(matches!(poll_watch(watch_v2), Err(Error::Denied)));
    server.join().unwrap();
}

#[test]
fn scanned_onchain_txids_update_status_without_refetching_backend() {
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("https://{}", listener.local_addr().unwrap());
    let wallet = Wallet::spending(endpoint, cert.cert.pem(), token()).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store").display().to_string();
    save_sealed(path.clone(), vec![4; 48]).unwrap();
    let txid = "01".repeat(32);
    wallet
        .book_write(&path, |book| {
            book.preferences.backend = "https://127.0.0.1:1/api".into();
            book.requests.push(ledger::Request {
                id: "bc1qtest".into(),
                method: PaymentMethod::Onchain,
                note: String::new(),
            });
            book.scanned_txids.insert(txid.clone());
            book.items.push(ledger::Entry {
                id: format!("{txid}:0"),
                method: PaymentMethod::Onchain,
                outgoing: false,
                reference: "bc1qtest".into(),
                remote: Some(txid.clone()),
                msat: 50_000,
                note: String::new(),
                status: PaymentStatus::Pending,
                timestamp: 100,
            });
            Ok(())
        })
        .unwrap();

    let server = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let accept = tls_config(&cert);
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                let (stream, _) = listener.accept().await.unwrap();
                let mut conn = h2::server::handshake(accept.accept(stream).await.unwrap())
                    .await
                    .unwrap();
                let (_, reply1) = conn.accept().await.unwrap().unwrap();
                send_grpc_reply(
                    reply1,
                    &api::GetNodeInfoResponse {
                        node_id: "node-1".into(),
                        network: types::Network::Bitcoin as i32,
                        ..Default::default()
                    },
                    "0",
                );
                let (_, reply2) = conn.accept().await.unwrap().unwrap();
                send_grpc_reply(
                    reply2,
                    &api::ListPaymentsResponse {
                        payments: vec![types::Payment {
                            payment_id: "p-chain".into(),
                            status: types::PaymentStatus::Succeeded as i32,
                            direction: types::PaymentDirection::Inbound as i32,
                            latest_update_timestamp: 200,
                            kind: Some(types::PaymentKind {
                                kind: Some(types::payment_kind::Kind::Onchain(types::Onchain {
                                    txid: txid.clone(),
                                    ..Default::default()
                                })),
                            }),
                            ..Default::default()
                        }],
                        next_page_token: None,
                    },
                    "0",
                );
                let _ = tokio::time::timeout(Duration::from_secs(1), conn.accept()).await;
            });
    });

    // Backend port 1 is unreachable, so sync only succeeds because scanned_txids skips re-fetching!
    wallet.sync(path.clone()).unwrap();
    let rows = wallet.history(path).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, PaymentStatus::Succeeded);
    assert_eq!(rows[0].timestamp, 200);
    server.join().unwrap();
}

#[test]
fn old_profiles_keep_payments_without_subscribing() {
    let mut wallet = spending();
    wallet
        .0
        .payments
        .as_mut()
        .unwrap()
        .tokens
        .remove("SubscribePaymentEvents");
    let restored = Arc::new(Wallet::restore(wallet.export_for_encryption().unwrap()).unwrap());
    assert!(restored.can_pay());
    assert!(matches!(restored.subscribe_payments(), Err(Error::Denied)));
}

#[test]
fn subscription_handles_denial_disconnect_and_cancellation() {
    use PaymentUpdate::*;
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("https://{}", listener.local_addr().unwrap());
        let wallet = Arc::new(Wallet::spending(endpoint, cert.cert.pem(), token()).unwrap());
        let acceptor = tls_config(&cert);
        let server = tokio::spawn(async move {
            for status in [Some("7"), Some("14"), None] {
                let (socket, _) = listener.accept().await.unwrap();
                let mut conn = h2::server::handshake(acceptor.accept(socket).await.unwrap())
                    .await
                    .unwrap();
                let (request, mut reply) = conn.accept().await.unwrap().unwrap();
                assert_eq!(
                    request.uri().path(),
                    "/api.LightningNode/SubscribePaymentEvents"
                );
                let mut response =
                    http::Response::builder().header("content-type", "application/grpc");
                if let Some(code) = status {
                    response = response.header("grpc-status", code);
                }
                let _body = reply
                    .send_response(response.body(()).unwrap(), status.is_some())
                    .unwrap();
                // Dropping the handle should close even an idle stream.
                let _ = tokio::time::timeout(Duration::from_secs(5), conn.accept())
                    .await
                    .unwrap();
            }
        });
        for expected in [Unavailable, Disconnected, Connected] {
            let stream = wallet.clone().subscribe_payments().unwrap();
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(5), stream.next_update())
                    .await
                    .unwrap(),
                expected
            );
        }
        server.await.unwrap();
    })
}
