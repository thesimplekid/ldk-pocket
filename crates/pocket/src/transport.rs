//! Only the socket dial differs between direct and Tor connections. Never
//! resolve a Tor target locally, follow redirects, or replay a POST.
use super::*;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Request, body::Bytes};
use hyper_util::rt::{TokioExecutor, TokioIo};
use ldk_server_client::{
    ldk_server_grpc::{endpoints::GRPC_SERVICE_PREFIX, grpc},
    macaroon::bind_macaroon_to_request,
};
use prost::Message;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::{
    TlsConnector,
    rustls::{self, RootCertStore, pki_types::ServerName},
};

pub(crate) trait Call: Message {
    const METHOD: &'static str;
    type Reply: Message + Default;
}
macro_rules! calls {
    ($($name:literal => $request:ident,$response:ident;)*)=>{$(
        impl Call for api::$request { const METHOD:&'static str=$name; type Reply=api::$response; }
    )*}
}
calls! {
    "GetBalances"=>GetBalancesRequest,GetBalancesResponse;
    "GetNodeInfo"=>GetNodeInfoRequest,GetNodeInfoResponse;
    "Bolt11Send"=>Bolt11SendRequest,Bolt11SendResponse;
    "Bolt11Receive"=>Bolt11ReceiveRequest,Bolt11ReceiveResponse;
    "Bolt12Send"=>Bolt12SendRequest,Bolt12SendResponse;
    "Bolt12Receive"=>Bolt12ReceiveRequest,Bolt12ReceiveResponse;
    "OnchainSend"=>OnchainSendRequest,OnchainSendResponse;
    "OnchainReceive"=>OnchainReceiveRequest,OnchainReceiveResponse;
    "ListPayments"=>ListPaymentsRequest,ListPaymentsResponse;
}

static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, ()>> = OnceLock::new();
static ROOT: OnceLock<std::path::PathBuf> = OnceLock::new();

#[uniffi::export]
pub fn configure_tor_directory(private_dir: String) {
    let _ = ROOT.set(private_dir.into());
}

pub(crate) trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}
pub(crate) type Socket = Box<dyn Stream>;

pub(crate) struct AbortOnDrop(pub(crate) tokio::task::AbortHandle);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn connection<T>(_: T) -> Error {
    Error::Connection
}

#[cfg(feature = "tor")]
async fn onion(host: &str, port: u16) -> Result<Socket, Error> {
    use arti_client::{TorClient, config::TorClientConfigBuilder};
    use tokio_util::compat::FuturesAsyncReadCompatExt;
    static CLIENT: tokio::sync::OnceCell<Arc<TorClient<tor_rtcompat::PreferredRuntime>>> =
        tokio::sync::OnceCell::const_new();
    let client = CLIENT
        .get_or_try_init(|| async {
            let root = ROOT.get().ok_or(Error::Tor)?;
            let cfg =
                TorClientConfigBuilder::from_directories(root.join("state"), root.join("cache"))
                    .build()
                    .map_err(|_| Error::Tor)?;
            TorClient::create_bootstrapped(cfg)
                .await
                .map_err(|_| Error::Tor)
        })
        .await?;
    #[cfg(test)]
    eprintln!("Arti bootstrap succeeded");
    let stream = client.connect((host, port)).await.map_err(|_| Error::Tor)?;
    Ok(Box::new(stream.compat()))
}

pub(crate) struct Session<'a> {
    wallet: &'a Wallet,
    authority: String,
    sender: hyper::client::conn::http2::SendRequest<Full<Bytes>>,
    _driver: AbortOnDrop,
}

impl Session<'_> {
    pub(crate) async fn request(
        &mut self,
        method: &str,
        request: impl Message,
    ) -> Result<hyper::Response<hyper::body::Incoming>, Error> {
        let token = if method == "GetBalances" {
            &self.wallet.0.macaroon
        } else {
            self.wallet
                .access()?
                .tokens
                .get(method)
                .ok_or(Error::Denied)?
        };
        let url = Url::parse(&format!(
            "https://{}{GRPC_SERVICE_PREFIX}{}",
            self.authority, method
        ))
        .map_err(connection)?;
        let bytes = grpc::encode_grpc_frame(&request.encode_to_vec());
        let proof = Zeroizing::new(
            bind_macaroon_to_request(token, method, &bytes).map_err(|_| Error::Credentials)?,
        );
        let request = Request::post(url.as_str())
            .version(hyper::Version::HTTP_2)
            .header("content-type", "application/grpc+proto")
            .header("te", "trailers")
            .header("macaroon", proof.as_str())
            .body(Full::new(bytes))
            .map_err(connection)?;
        let response = self
            .sender
            .send_request(request)
            .await
            .map_err(connection)?;
        if !response.status().is_success()
            || !response
                .headers()
                .get("content-type")
                .is_some_and(|v| v.as_bytes().starts_with(b"application/grpc"))
        {
            return Err(Error::Connection);
        }
        Ok(response)
    }

    pub(crate) async fn call<T: Call>(&mut self, request: T) -> Result<T::Reply, Error> {
        let response = self.request(T::METHOD, request).await?;
        let (head, body) = response.into_parts();
        let body = Limited::new(body, 16 * 1024 * 1024)
            .collect()
            .await
            .map_err(connection)?;
        let status = body
            .trailers()
            .and_then(|t| t.get("grpc-status"))
            .or_else(|| head.headers.get("grpc-status"));
        match status.map(|v| v.as_bytes()) {
            Some(b"0") => {}
            Some(b"7" | b"16") => return Err(Error::Denied),
            Some(b"3") => return Err(Error::Request),
            _ => return Err(Error::Connection),
        }
        let data: Bytes = body.to_bytes();
        T::Reply::decode(grpc::decode_grpc_body(&data).map_err(connection)?).map_err(connection)
    }
}

pub(crate) fn runtime() -> Result<&'static tokio::runtime::Runtime, Error> {
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|_| ())
        })
        .as_ref()
        .map_err(connection)
}

impl Wallet {
    pub(crate) fn run<T>(
        &self,
        task: impl std::future::Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        let rt = runtime()?;
        let timeout = if self.uses_tor() { 120 } else { 30 };
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(timeout), task)
                .await
                .map_err(connection)?
        })
    }

    pub(crate) async fn tls(&self, url: &Url, node: bool) -> Result<Socket, Error> {
        let host = url
            .host_str()
            .ok_or(Error::Endpoint)?
            .trim_matches(['[', ']']);
        let port = url.port_or_known_default().ok_or(Error::Endpoint)?;
        let mut roots = RootCertStore::empty();
        if node {
            roots
                .add(parse_certificate(&self.0.certificate)?)
                .map_err(|_| Error::Credentials)?;
        } else {
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            #[cfg(test)]
            if host == "127.0.0.1"
                && let Ok(file) = std::env::var("POCKET_TEST_CERT")
            {
                let pem = std::fs::read(file).unwrap();
                let cert = rustls_pemfile::certs(&mut pem.as_slice())
                    .next()
                    .unwrap()
                    .unwrap();
                roots.add(cert).unwrap();
            }
        }
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let mut cfg = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .map_err(connection)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        if node {
            cfg.alpn_protocols = vec![b"h2".to_vec()]
        }
        let socket: Socket = if self.uses_tor() {
            #[cfg(feature = "tor")]
            {
                onion(host, port).await?
            }
            #[cfg(not(feature = "tor"))]
            {
                return Err(Error::Tor);
            }
        } else {
            if host.trim_end_matches('.').ends_with(".onion") {
                return Err(Error::Tor);
            }
            Box::new(
                tokio::net::TcpStream::connect((host, port))
                    .await
                    .map_err(connection)?,
            )
        };
        let name = ServerName::try_from(host.to_owned()).map_err(connection)?;
        let tls = TlsConnector::from(Arc::new(cfg))
            .connect(name, socket)
            .await
            .map_err(connection)?;
        if node && tls.get_ref().1.alpn_protocol() != Some(b"h2") {
            return Err(Error::Connection);
        }
        Ok(Box::new(tls))
    }

    pub(crate) async fn session(&self) -> Result<Session<'_>, Error> {
        let authority = self.server()?;
        let url = Url::parse(&format!("https://{authority}/")).map_err(connection)?;
        let stream = self.tls(&url, true).await?;
        let (sender, conn) = hyper::client::conn::http2::Builder::new(TokioExecutor::new())
            .timer(hyper_util::rt::TokioTimer::new())
            .keep_alive_interval(Duration::from_secs(60))
            .keep_alive_timeout(Duration::from_secs(30))
            .handshake(TokioIo::new(stream))
            .await
            .map_err(connection)?;
        let driver = AbortOnDrop(
            tokio::spawn(async move {
                let _ = conn.await;
            })
            .abort_handle(),
        );
        Ok(Session {
            wallet: self,
            authority,
            sender,
            _driver: driver,
        })
    }

    pub(crate) fn call<T: Call>(&self, request: T) -> Result<T::Reply, Error> {
        self.run(async { self.session().await?.call(request).await })
    }
}

#[cfg(all(test, feature = "tor"))]
#[test]
#[ignore = "contacts the Tor Project over the public Tor network"]
fn live_tor() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(
        dir.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    configure_tor_directory(dir.path().display().to_string());
    let cert = rcgen::generate_simple_self_signed(vec!["example.org".into()])
        .unwrap()
        .cert
        .pem();
    let wallet = Wallet::manual(
        "tor+https://example.org".into(),
        cert,
        ldk_server_client::macaroon::Macaroon::mint(&[0; 32], b"fixture")
            .unwrap()
            .to_hex(),
    )
    .unwrap();
    wallet
        .run(async {
            // Onion-Location advertised by www.torproject.org. No wallet credentials.
            let host = "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion";
            let mut stream = onion(host, 80).await?;
            stream
                .write_all(format!("GET / HTTP/1.0\r\nHost: {host}\r\n\r\n").as_bytes())
                .await
                .unwrap();
            stream.flush().await.unwrap();
            let mut prefix = [0; 5];
            stream.read_exact(&mut prefix).await.unwrap();
            assert_eq!(&prefix, b"HTTP/");
            Ok(())
        })
        .unwrap();
}
