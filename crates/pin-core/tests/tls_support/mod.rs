//! Offline TLS test fixtures (F3): a private CA (rcgen) and a TLS
//! endpoint on 127.0.0.1 that forwards each connection to a plain
//! wiremock server. Shared with the pin-toolkit tests by `#[path]`.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

/// A self-signed CA, generated per test.
pub struct TestCa {
    cert: rcgen::Certificate,
    issuer: rcgen::Issuer<'static, rcgen::KeyPair>,
}

impl TestCa {
    pub fn new(name: &str) -> Self {
        let key = rcgen::KeyPair::generate().unwrap();
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, name);
        let cert = params.self_signed(&key).unwrap();
        Self {
            cert,
            issuer: rcgen::Issuer::new(params, key),
        }
    }

    pub fn pem(&self) -> String {
        self.cert.pem()
    }

    /// Write the CA certificate (PEM) to `dir/name`; returns the path.
    pub fn write(&self, dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, self.pem()).unwrap();
        path
    }

    /// A server certificate for `names` (DNS names or IPs) and its key.
    fn leaf(&self, names: &[&str]) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
        let key = rcgen::KeyPair::generate().unwrap();
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let params = rcgen::CertificateParams::new(names).unwrap();
        let cert = params.signed_by(&key, &self.issuer).unwrap();
        let key = PrivatePkcs8KeyDer::from(key.serialize_der());
        (cert.der().clone(), key.into())
    }
}

/// A fresh scratch directory under cargo's per-target tmp dir.
pub fn scratch(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("pin-f3-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A TLS endpoint on `127.0.0.1:{port}` presenting a certificate for
/// `names` signed by `ca`; each accepted connection is forwarded to
/// `upstream`. A failed handshake just drops the connection. Stops when
/// dropped.
pub struct TlsProxy {
    pub port: u16,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for TlsProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The TLS side of a proxy: a certificate for `names` signed by `ca`.
fn acceptor(ca: &TestCa, names: &[&str]) -> TlsAcceptor {
    let (cert, key) = ca.leaf(names);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

pub async fn tls_proxy(upstream: SocketAddr, ca: &TestCa, names: &[&str]) -> TlsProxy {
    proxy(None, upstream, ca, names).await
}

/// [`tls_proxy`] that also speaks plain http on the same port, forwarded
/// to `plain`: a host whose http answers can redirect to its own https.
pub async fn upgrade_proxy(
    plain: SocketAddr,
    upstream: SocketAddr,
    ca: &TestCa,
    names: &[&str],
) -> TlsProxy {
    proxy(Some(plain), upstream, ca, names).await
}

async fn proxy(
    plain: Option<SocketAddr>,
    upstream: SocketAddr,
    ca: &TestCa,
    names: &[&str],
) -> TlsProxy {
    let acceptor = acceptor(ca, names);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                // 0x16: a TLS handshake record.
                let mut first = [0u8; 1];
                if let Some(plain) = plain
                    && matches!(tcp.peek(&mut first).await, Ok(1))
                    && first[0] != 0x16
                {
                    if let Ok(mut to) = TcpStream::connect(plain).await {
                        let _ = tokio::io::copy_bidirectional(&mut tcp, &mut to).await;
                    }
                    return;
                }
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let Ok(mut to) = TcpStream::connect(upstream).await else {
                    return;
                };
                let _ = tokio::io::copy_bidirectional(&mut tls, &mut to).await;
            });
        }
    });
    TlsProxy { port, task }
}
