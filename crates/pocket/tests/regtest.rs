//! Disposable loopback nodes only. No existing configuration or wallets are used.
use ldk_server_client::{client::LdkServerClient, ldk_server_grpc::api::*};
use pocket::{
    PaymentEvents, PaymentMethod, PaymentStatus, PaymentUpdate, PocketError, ReceiveMode, Wallet,
};
use std::{
    fs,
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    sync::Arc,
    thread::sleep,
    time::Duration,
};
use tokio::runtime::Runtime;

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn wait(label: &str, mut check: impl FnMut() -> bool) {
    eprintln!("Waiting for {label}");
    for _ in 0..90 {
        if check() {
            return;
        }
        sleep(Duration::from_secs(1))
    }
    panic!("Timed out waiting for {label}")
}

struct Node {
    _server: Process,
    admin: LdkServerClient,
    pocket: Arc<Wallet>,
    path: String,
    peer: String,
}
fn node(rt: &Runtime, base: &Path, rpc: u16, password: &str) -> Node {
    fs::create_dir(base).unwrap();
    let config = base.join("test.toml");
    let grpc = format!("127.0.0.1:{}", port());
    let peer = format!("127.0.0.1:{}", port());
    fs::write(
        &config,
        format!(
            r#"
[node]
network = "regtest"
listening_addresses = ["{peer}"]
grpc_service_address = "{grpc}"
pathfinding_scores_source_url = ""
[storage.disk]
dir_path = "{}"
[bitcoind]
rpc_address = "127.0.0.1:{rpc}"
rpc_user = "pocket"
rpc_password = "{password}"
[log]
level = "Warn"
log_to_file = false
"#,
            base.display()
        ),
    )
    .unwrap();
    let mut server = Process(
        Command::new("ldk-server")
            .arg(config)
            .current_dir(base)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let file = base.join("regtest/macaroons/admin.macaroon");
    wait("node startup", || {
        assert!(server.0.try_wait().unwrap().is_none(), "ldk-server exited");
        file.exists()
            && base.join("tls.crt").exists()
            && std::net::TcpStream::connect(&grpc).is_ok()
    });
    let pem = fs::read_to_string(base.join("tls.crt")).unwrap();
    let admin = LdkServerClient::new(
        grpc.clone(),
        fs::read_to_string(file).unwrap().trim().into(),
        pem.as_bytes(),
    )
    .unwrap();
    let device = rt
        .block_on(
            admin.create_macaroon(CreateMacaroonRequest {
                name: "pocket-test".into(),
                permissions: [
                    "node:read",
                    "invoices:create",
                    "payments:send",
                    "payments:read",
                    "events:read",
                    "onchain:send",
                    "onchain:receive",
                ]
                .map(String::from)
                .to_vec(),
            }),
        )
        .unwrap();
    let wallet =
        Wallet::scan(Wallet::spending_code(format!("https://{grpc}"), pem, device.token).unwrap())
            .unwrap();
    assert_eq!(wallet.balances().unwrap().network, "regtest");
    let path = base.join("activity.redb").to_str().unwrap().to_string();
    // Placeholder Keystore envelope. The activity key stays in memory.
    pocket::save_sealed(path.clone(), vec![42; 48]).unwrap();
    let pocket = Wallet::restore(wallet.export_for_encryption().unwrap()).unwrap();
    Node {
        _server: server,
        admin,
        pocket: Arc::new(pocket),
        path,
        peer,
    }
}

#[test]
#[ignore = "requires pinned ldk-server and Bitcoin Core binaries in PATH"]
fn payments_on_regtest() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    let rpc = port();
    let password = base.file_name().unwrap().to_str().unwrap();
    let args = [
        "-regtest".to_owned(),
        format!("-datadir={}", base.display()),
        format!("-rpcport={rpc}"),
        "-rpcuser=pocket".into(),
        format!("-rpcpassword={password}"),
    ];
    let _bitcoin = Process(
        Command::new("bitcoind")
            .args(&args)
            .args([
                "-listen=0",
                "-dnsseed=0",
                "-connect=0",
                "-printtoconsole=0",
                "-txindex=1",
                "-fallbackfee=0.0002",
            ])
            .spawn()
            .unwrap(),
    );
    let core = |cmd: &[&str]| {
        let output = Command::new("bitcoin-cli")
            .args(&args)
            .args(["-rpcwait", "-rpcwaittimeout=30"])
            .args(cmd)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    core(&["getblockcount"]);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let a = node(&rt, &base.join("a"), rpc, password);
    let b = node(&rt, &base.join("b"), rpc, password);
    let receive = |n: &Node, mode, amount: &str| {
        n.pocket
            .receive(
                n.path.clone(),
                mode,
                amount.into(),
                "Test".into(),
                "private".into(),
            )
            .unwrap()
    };
    let fund = rt
        .block_on(a.admin.onchain_receive(OnchainReceiveRequest {}))
        .unwrap()
        .address;
    let mine = |blocks: &str| core(&["generatetoaddress", blocks, &fund]);
    let reserve = rt
        .block_on(b.admin.onchain_receive(OnchainReceiveRequest {}))
        .unwrap()
        .address;
    core(&["generatetoaddress", "1", &reserve]);
    mine("105");
    wait("wallet sync", || {
        [&a, &b].iter().all(|n| {
            rt.block_on(n.admin.get_balances(GetBalancesRequest {}))
                .unwrap()
                .spendable_onchain_balance_sats
                > 1_000_000
        })
    });
    a.pocket.sync(a.path.clone()).unwrap();
    assert!(a.pocket.history(a.path.clone()).unwrap().is_empty());
    let peer = rt
        .block_on(b.admin.get_node_info(GetNodeInfoRequest {}))
        .unwrap()
        .node_id;
    rt.block_on(a.admin.open_channel(OpenChannelRequest {
        node_pubkey: peer,
        address: b.peer.clone(),
        amount: Some(open_channel_request::Amount::ChannelAmountSats(1_000_000)),
        ..Default::default()
    }))
    .unwrap();
    wait("usable private channel", || {
        mine("2");
        [&a, &b].iter().all(|n| {
            rt.block_on(n.admin.list_channels(ListChannelsRequest {}))
                .unwrap()
                .channels
                .iter()
                .any(|c| c.is_usable)
        })
    });
    let next = |stream: &PaymentEvents| {
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(30), stream.next_update())
                .await
                .unwrap()
        })
    };
    let outgoing = a.pocket.clone().subscribe_payments().unwrap();
    let incoming = b.pocket.clone().subscribe_payments().unwrap();
    assert_eq!(next(&outgoing), PaymentUpdate::Connected);
    assert_eq!(next(&incoming), PaymentUpdate::Connected);
    let send = |codes: Vec<pocket::PaymentCode>, n: &str, method: PaymentMethod| {
        let text = codes[0].text.clone();
        let hint = a.pocket.inspect_payment(text.clone()).unwrap();
        assert_eq!(hint.method, method);
        assert_eq!(hint.value, codes[0].value);
        let seen = b
            .pocket
            .history(b.path.clone())
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>();
        eprintln!("Sending {method:?}");
        let payment = Arc::new(
            a.pocket
                .review(
                    a.path.clone(),
                    6,
                    text,
                    n.into(),
                    "20".into(),
                    "lunch".into(),
                )
                .unwrap(),
        );
        assert_eq!(payment.summary().method, method);
        let attempt = payment.attempt_id();
        a.pocket.confirm(a.path.clone(), payment.clone()).unwrap();
        assert!(matches!(
            a.pocket.confirm(a.path.clone(), payment),
            Err(PocketError::Duplicate)
        ));
        if method == PaymentMethod::Onchain {
            return;
        }
        assert_eq!(next(&incoming), PaymentUpdate::Changed);
        assert_eq!(next(&outgoing), PaymentUpdate::Changed);
        let count = seen.len() + 1;
        wait("Lightning settlement", || {
            [&a, &b].iter().all(|node| {
                node.pocket.sync(node.path.clone()).unwrap();
                node.pocket
                    .history(node.path.clone())
                    .unwrap()
                    .iter()
                    .filter(|e| e.status == PaymentStatus::Succeeded)
                    .count()
                    == count
            })
        });
        let id = a
            .pocket
            .settlement(a.path.clone(), Some(attempt.clone()), vec![], vec![])
            .unwrap();
        assert_eq!(id, Some(attempt));
        assert!(
            b.pocket
                .settlement(b.path.clone(), None, codes, seen)
                .unwrap()
                .is_some()
        );
    };
    send(
        receive(&b, ReceiveMode::Invoice, "1200"),
        "",
        PaymentMethod::Bolt11,
    );
    let offer = receive(&b, ReceiveMode::Personal, "");
    assert_eq!(
        offer[0].text,
        receive(&b, ReceiveMode::Personal, "")[0].text
    );
    send(offer.clone(), "500", PaymentMethod::Bolt12);
    send(offer, "750", PaymentMethod::Bolt12);
    let unified = receive(&b, ReceiveMode::Unified, "1000");
    assert_eq!(unified.len(), 3);
    assert_eq!(unified[1].method, Some(PaymentMethod::Bolt11));
    assert_eq!(unified[2].method, Some(PaymentMethod::Bolt12));
    assert_eq!(
        unified[0].text,
        format!(
            "bitcoin:?amount=0.00001&lno={}&lightning={}",
            unified[2].text, unified[1].text
        )
    );
    send(unified, "", PaymentMethod::Bolt12);
    send(
        receive(&b, ReceiveMode::Address, "5000"),
        "",
        PaymentMethod::Onchain,
    );
    wait("on-chain confirmation", || {
        mine("1");
        a.pocket.sync(a.path.clone()).unwrap();
        a.pocket
            .history(a.path.clone())
            .unwrap()
            .iter()
            .any(|e| e.method == PaymentMethod::Onchain && e.status == PaymentStatus::Succeeded)
    });
}
