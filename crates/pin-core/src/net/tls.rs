//! TLS trust of the registry and GitLab clients (F3, D74, design §8.4):
//! the bundled webpki roots, plus `SSL_CERT_FILE`/`SSL_CERT_DIR` of the env
//! map when either is set (they replace the platform store, as in
//! rustls-native-certs), else the platform store; plus the CA files of the
//! global config's `[hosts] kind = "oci"` bindings, each trusted for its
//! host name only (spec §7.3). The inputs are plain data and always
//! compiled; the rustls side exists with a resolver feature.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;

/// The TLS inputs of one run, from the env map and the global config;
/// never from the process environment (PR-M2). Paths and public
/// certificates only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlsEnv {
    /// `SSL_CERT_FILE` (non-empty): a PEM bundle.
    pub cert_file: Option<PathBuf>,
    /// `SSL_CERT_DIR` (non-empty), split like `PATH`, empty entries
    /// dropped: directories of PEM files.
    pub cert_dirs: Vec<PathBuf>,
    /// `[hosts]` key (`name[:port]`) → its `ca-file` certificates, filled
    /// by the front-end. Trusted for that host name on every port.
    pub host_cas: BTreeMap<String, CaCerts>,
}

impl TlsEnv {
    /// `SSL_CERT_FILE` and `SSL_CERT_DIR` from the env map (empty values
    /// count as unset); no host CA.
    pub fn from_vars(vars: &BTreeMap<String, String>) -> Self {
        let get = |name: &str| vars.get(name).filter(|v| !v.is_empty());
        Self {
            cert_file: get("SSL_CERT_FILE").map(PathBuf::from),
            cert_dirs: get("SSL_CERT_DIR")
                .map(|dirs| {
                    std::env::split_paths(dirs)
                        .filter(|d| !d.as_os_str().is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            host_cas: BTreeMap::new(),
        }
    }
}

/// The certificates of one CA file (spec §7.3 `ca-file`), checked when
/// read. `Debug` prints the path and the count.
#[derive(Clone, PartialEq, Eq)]
pub struct CaCerts {
    path: PathBuf,
    certs: Vec<CertificateDer<'static>>,
}

impl CaCerts {
    /// Read `path`: one or more PEM `CERTIFICATE` blocks (other blocks are
    /// skipped). An error is `{path}: {reason}`, the reason being the I/O
    /// error or a fixed text (`invalid PEM`, `no PEM certificate`,
    /// `invalid certificate`); never the file's content.
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(path, &bytes)
    }

    /// [`CaCerts::read`] of `bytes` read from `path`. With a resolver
    /// feature every certificate must also be a usable trust anchor.
    fn parse(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let fail = |why: &str| format!("{}: {why}", path.display());
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(bytes)
            .collect::<Result<_, _>>()
            .map_err(|_| fail("invalid PEM"))?;
        if certs.is_empty() {
            return Err(fail("no PEM certificate"));
        }
        #[cfg(any(feature = "oci", feature = "gitlab"))]
        {
            let mut anchors = rustls::RootCertStore::empty();
            for cert in &certs {
                anchors
                    .add(cert.clone())
                    .map_err(|_| fail("invalid certificate"))?;
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            certs,
        })
    }

    /// Certificates as given, unchecked (tests of the build-error path).
    #[cfg(all(test, feature = "oci", feature = "gitlab"))]
    pub(crate) fn unchecked(path: &str, certs: Vec<CertificateDer<'static>>) -> Self {
        Self {
            path: path.into(),
            certs,
        }
    }

    /// The file the certificates came from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How many certificates the file holds (at least 1).
    pub fn count(&self) -> usize {
        self.certs.len()
    }
}

impl fmt::Debug for CaCerts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CaCerts")
            .field("path", &self.path)
            .field("count", &self.certs.len())
            .finish()
    }
}

#[cfg(any(feature = "oci", feature = "gitlab"))]
pub(crate) use client::Tls;

/// The rustls side: root stores, the per-host verifier and the client
/// configuration reqwest gets (`use_preconfigured_tls`).
#[cfg(any(feature = "oci", feature = "gitlab"))]
mod client {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use rustls::client::WebPkiServerVerifier;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::crypto::CryptoProvider;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{DigitallySignedStruct, RootCertStore, SignatureScheme};
    use rustls_native_certs::CertificateResult;

    use super::TlsEnv;
    use crate::net::Trace;

    /// The rustls client configuration of a run, shared by every client
    /// (registry, token endpoint, GitLab). Cheap to clone.
    #[derive(Clone)]
    pub(crate) struct Tls(Arc<rustls::ClientConfig>);

    impl Tls {
        /// The bundled roots only: no file, no environment, no platform
        /// store (the raw clients' default: tests and the pin-ci driver).
        #[cfg(any(test, feature = "test-support"))]
        pub(crate) fn bundled() -> Result<Self, String> {
            Self::with(PerHost::new(bundled_roots(), BTreeMap::new())?)
        }

        /// The trust of `env` (module doc). Loads the env-map paths or the
        /// platform store now. Debug lines: one for the roots, one per
        /// load error, one per host CA (fixed words, never file content).
        pub(crate) fn build(env: &TlsEnv, trace: &Trace) -> Result<Self, String> {
            Self::with(PerHost::build(
                env,
                trace,
                rustls_native_certs::load_native_certs,
            )?)
        }

        /// The client configuration around `verifier`: ring, TLS 1.3 and
        /// 1.2, ALPN `http/1.1` only (reqwest is built without HTTP/2).
        fn with(verifier: PerHost) -> Result<Self, String> {
            let mut config = rustls::ClientConfig::builder_with_provider(provider())
                .with_safe_default_protocol_versions()
                .map_err(|e| format!("tls: {e}"))?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(verifier))
                .with_no_client_auth();
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            Ok(Self(Arc::new(config)))
        }

        /// The configuration for `ClientBuilder::use_preconfigured_tls`.
        pub(crate) fn rustls(&self) -> rustls::ClientConfig {
            (*self.0).clone()
        }
    }

    /// The crypto provider of every client (reqwest's default, ring).
    fn provider() -> Arc<CryptoProvider> {
        Arc::new(rustls::crypto::ring::default_provider())
    }

    /// A store with the bundled webpki roots.
    fn bundled_roots() -> RootCertStore {
        RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        }
    }

    /// The roots beyond the bundled ones, picked as rustls-native-certs
    /// does but from the env map: `SSL_CERT_FILE` and every `SSL_CERT_DIR`
    /// directory when either is set (the platform store is then not
    /// read), else `platform()`. Returns the source's label for the debug
    /// lines and the load result (deduplicated).
    pub(super) fn extra_roots(
        env: &TlsEnv,
        platform: impl FnOnce() -> CertificateResult,
    ) -> (String, CertificateResult) {
        if env.cert_file.is_none() && env.cert_dirs.is_empty() {
            // The loader also reads the process SSL_CERT_FILE/SSL_CERT_DIR,
            // which the env map lacks only when empty or non-UTF-8 (§14.1).
            return (
                "the platform store (or the process SSL_CERT_FILE/SSL_CERT_DIR)".to_string(),
                platform(),
            );
        }
        let mut out = CertificateResult::default();
        let mut add = |r: CertificateResult| {
            out.certs.extend(r.certs);
            out.errors.extend(r.errors);
        };
        let mut source = Vec::new();
        if let Some(file) = &env.cert_file {
            source.push(format!("SSL_CERT_FILE {}", file.display()));
            add(rustls_native_certs::load_certs_from_paths(Some(file), None));
        }
        if !env.cert_dirs.is_empty() {
            let dirs: Vec<String> = env
                .cert_dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect();
            source.push(format!("SSL_CERT_DIR {}", dirs.join(":")));
            for dir in &env.cert_dirs {
                add(rustls_native_certs::load_certs_from_paths(None, Some(dir)));
            }
        }
        out.certs
            .sort_unstable_by(|a, b| a.as_ref().cmp(b.as_ref()));
        out.certs.dedup();
        (source.join(", "), out)
    }

    /// A load error as a debug line after `tls roots: `: the file and a
    /// fixed word (`missing`, `unreadable`), or the source and `invalid
    /// PEM` / `unreadable`; never an error text.
    fn error_line(source: &str, e: &rustls_native_certs::Error) -> String {
        use rustls_native_certs::ErrorKind;
        match &e.kind {
            ErrorKind::Io { inner, path } if inner.kind() == std::io::ErrorKind::NotFound => {
                format!("{}: missing", path.display())
            }
            ErrorKind::Io { path, .. } => format!("{}: unreadable", path.display()),
            ErrorKind::Pem(_) => format!("{source}: invalid PEM"),
            _ => format!("{source}: unreadable"),
        }
    }

    /// A `[hosts]` key as the verifier sees the host: the name without
    /// `:port`, ASCII-lowercased.
    pub(super) fn host_name(key: &str) -> String {
        key.split_once(':')
            .map_or(key, |(name, _)| name)
            .to_ascii_lowercase()
    }

    /// The verifier key of the server a connection is for: a DNS name
    /// lowercased, or an IP address in its usual text form.
    fn server_key(name: &ServerName<'_>) -> Option<String> {
        match name {
            ServerName::DnsName(d) => Some(d.as_ref().to_ascii_lowercase()),
            ServerName::IpAddress(ip) => Some(std::net::IpAddr::from(*ip).to_string()),
            _ => None,
        }
    }

    /// Certificate verification by server name: the host's own verifier
    /// (default roots plus its CA files) when it has one, else the
    /// default (bundled roots plus env/platform roots). Every hop of a
    /// redirect and every token realm is a new connection, so a CA never
    /// carries over to another host. Signatures are checked by the
    /// default verifier (same provider, same algorithms).
    #[derive(Debug)]
    pub(super) struct PerHost {
        default: Arc<WebPkiServerVerifier>,
        hosts: BTreeMap<String, Arc<WebPkiServerVerifier>>,
    }

    impl PerHost {
        /// See [`Tls::build`]; `platform` loads the platform store.
        pub(super) fn build(
            env: &TlsEnv,
            trace: &Trace,
            platform: impl FnOnce() -> CertificateResult,
        ) -> Result<Self, String> {
            let (source, loaded) = extra_roots(env, platform);
            for e in &loaded.errors {
                trace.emit(|| format!("tls roots: {}", error_line(&source, e)));
            }
            let mut roots = bundled_roots();
            let bundled = roots.len();
            let (added, unusable) = roots.add_parsable_certificates(loaded.certs);
            trace.emit(|| {
                let unusable = match unusable {
                    0 => String::new(),
                    n => format!(" ({n} unusable)"),
                };
                format!("tls roots: {bundled} bundled + {added} from {source}{unusable}")
            });
            let mut hosts: BTreeMap<String, RootCertStore> = BTreeMap::new();
            for (key, ca) in &env.host_cas {
                let store = hosts.entry(host_name(key)).or_insert_with(|| roots.clone());
                for cert in &ca.certs {
                    store
                        .add(cert.clone())
                        .map_err(|_| format!("tls: {}: invalid certificate", ca.path.display()))?;
                }
                trace.emit(|| {
                    let count = match ca.count() {
                        1 => "1 certificate".to_string(),
                        n => format!("{n} certificates"),
                    };
                    format!("tls {key}: ca-file {} ({count})", ca.path.display())
                });
            }
            Self::new(roots, hosts)
        }

        /// Verifiers over `default` and over each host's store.
        fn new(
            default: RootCertStore,
            hosts: BTreeMap<String, RootCertStore>,
        ) -> Result<Self, String> {
            let verifier = |roots: RootCertStore| {
                WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider())
                    .build()
                    .map_err(|e| format!("tls: {e}"))
            };
            Ok(Self {
                default: verifier(default)?,
                hosts: hosts
                    .into_iter()
                    .map(|(h, roots)| Ok((h, verifier(roots)?)))
                    .collect::<Result<_, String>>()?,
            })
        }

        fn for_server(&self, name: &ServerName<'_>) -> &WebPkiServerVerifier {
            server_key(name)
                .and_then(|k| self.hosts.get(&k))
                .unwrap_or(&self.default)
        }
    }

    impl ServerCertVerifier for PerHost {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            intermediates: &[CertificateDer<'_>],
            server_name: &ServerName<'_>,
            ocsp_response: &[u8],
            now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            self.for_server(server_name).verify_server_cert(
                end_entity,
                intermediates,
                server_name,
                ocsp_response,
                now,
            )
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            self.default.verify_tls12_signature(message, cert, dss)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            self.default.verify_tls13_signature(message, cert, dss)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.default.supported_verify_schemes()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// A self-signed test CA (rcgen, generated per test).
    struct TestCa {
        cert: rcgen::Certificate,
        issuer: rcgen::Issuer<'static, rcgen::KeyPair>,
    }

    impl TestCa {
        fn new(name: &str) -> Self {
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

        fn pem(&self) -> String {
            self.cert.pem()
        }

        /// A server certificate for `name` (DNS name or IP) it signed.
        #[cfg_attr(not(any(feature = "oci", feature = "gitlab")), allow(dead_code))]
        fn leaf(&self, name: &str) -> CertificateDer<'static> {
            let key = rcgen::KeyPair::generate().unwrap();
            let params = rcgen::CertificateParams::new(vec![name.to_string()]).unwrap();
            params.signed_by(&key, &self.issuer).unwrap().der().clone()
        }
    }

    fn ca_pem(name: &str) -> String {
        TestCa::new(name).pem()
    }

    #[test]
    fn tls_env_from_vars() {
        assert_eq!(TlsEnv::from_vars(&vars(&[])), TlsEnv::default());
        assert_eq!(
            TlsEnv::from_vars(&vars(&[("SSL_CERT_FILE", ""), ("SSL_CERT_DIR", "")])),
            TlsEnv::default()
        );
        let env = TlsEnv::from_vars(&vars(&[
            ("SSL_CERT_FILE", "/etc/ssl/certs/ca-bundle.crt"),
            ("SSL_CERT_DIR", "/a::/b"),
            ("NIX_SSL_CERT_FILE", "/nix.crt"),
            ("REQUESTS_CA_BUNDLE", "/req.crt"),
        ]));
        assert_eq!(
            env,
            TlsEnv {
                cert_file: Some("/etc/ssl/certs/ca-bundle.crt".into()),
                cert_dirs: vec!["/a".into(), "/b".into()],
                host_cas: BTreeMap::new(),
            }
        );
    }

    #[test]
    fn ca_certs_parse_bundle() {
        let pem = format!("{}\n{}", ca_pem("one"), ca_pem("two"));
        let ca = CaCerts::parse(Path::new("/ca.pem"), pem.as_bytes()).unwrap();
        assert_eq!(ca.count(), 2);
        assert_eq!(ca.path(), Path::new("/ca.pem"));
        assert_eq!(
            format!("{ca:?}"),
            r#"CaCerts { path: "/ca.pem", count: 2 }"#
        );
        // Other blocks (a key next to the certificate) are skipped.
        let key = rcgen::KeyPair::generate().unwrap().serialize_pem();
        let mixed = format!("{key}{}", ca_pem("three"));
        assert_eq!(
            CaCerts::parse(Path::new("/ca.pem"), mixed.as_bytes())
                .unwrap()
                .count(),
            1
        );
    }

    /// Spec §7.3 / F3 (4): fixed reasons, never the content (here a
    /// marker standing in for a secret pasted by mistake).
    #[test]
    fn ca_certs_parse_errors_name_the_file_only() {
        const MARK: &str = "SECRET-VALUE-0123";
        let key = rcgen::KeyPair::generate().unwrap().serialize_pem();
        let rows = [
            (String::new(), "/ca.pem: no PEM certificate"),
            (format!("{MARK}\n"), "/ca.pem: no PEM certificate"),
            (key, "/ca.pem: no PEM certificate"),
            (
                format!("-----BEGIN CERTIFICATE-----\n{MARK}!\n-----END CERTIFICATE-----\n"),
                "/ca.pem: invalid PEM",
            ),
            (
                format!("-----BEGIN CERTIFICATE-----\n{MARK}\n"),
                "/ca.pem: invalid PEM",
            ),
        ];
        // Base64 of a non-certificate: a trust-anchor check needs webpki.
        #[cfg(any(feature = "oci", feature = "gitlab"))]
        let rows = [
            rows.as_slice(),
            &[(
                "-----BEGIN CERTIFICATE-----\nU0VDUkVULVZBTFVF\n-----END CERTIFICATE-----\n"
                    .to_string(),
                "/ca.pem: invalid certificate",
            )],
        ]
        .concat();
        for (text, want) in rows {
            let got = CaCerts::parse(Path::new("/ca.pem"), text.as_bytes()).unwrap_err();
            assert_eq!(got, want, "{text}");
            assert!(!got.contains(MARK));
        }
    }

    #[cfg(any(feature = "oci", feature = "gitlab"))]
    mod client {
        use std::sync::{Arc, Mutex};

        use rustls::client::danger::ServerCertVerifier;
        use rustls::pki_types::{ServerName, UnixTime};
        use rustls_native_certs::CertificateResult;

        use super::super::client::{PerHost, Tls, extra_roots, host_name};
        use super::*;
        use crate::net::Trace;

        const MISSING: &str = "/nonexistent/pin-f3/ca.pem";

        fn ca_certs(ca: &TestCa, path: &str) -> CaCerts {
            CaCerts::parse(Path::new(path), ca.pem().as_bytes()).unwrap()
        }

        /// A platform store holding `certs`.
        fn platform(certs: Vec<CertificateDer<'static>>) -> impl FnOnce() -> CertificateResult {
            move || {
                let mut r = CertificateResult::default();
                r.certs = certs;
                r
            }
        }

        fn no_platform() -> CertificateResult {
            panic!("the platform store must not be read")
        }

        fn collect() -> (Trace, Arc<Mutex<Vec<String>>>) {
            let lines = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&lines);
            let trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
            (trace, lines)
        }

        fn ok(v: &PerHost, leaf: &CertificateDer<'_>, server: &str) -> bool {
            let name = ServerName::try_from(server.to_string()).unwrap();
            v.verify_server_cert(leaf, &[], &name, &[], UnixTime::now())
                .is_ok()
        }

        #[test]
        fn platform_store_without_env_paths() {
            let ca = TestCa::new("platform");
            let der = CaCerts::parse(Path::new("/p"), ca.pem().as_bytes())
                .unwrap()
                .certs;
            let (source, got) = extra_roots(&TlsEnv::default(), platform(der.clone()));
            // Review L5: the loader also honours a process SSL_CERT_FILE /
            // SSL_CERT_DIR the env map lacks (empty, non-UTF-8; §14.1).
            assert_eq!(
                source,
                "the platform store (or the process SSL_CERT_FILE/SSL_CERT_DIR)"
            );
            assert_eq!(got.certs, der);
        }

        /// As rustls-native-certs: either variable replaces the platform
        /// store; a missing file is an error, not fatal.
        #[test]
        fn env_paths_replace_platform_store() {
            let rows = [
                (
                    TlsEnv {
                        cert_file: Some(MISSING.into()),
                        ..TlsEnv::default()
                    },
                    format!("SSL_CERT_FILE {MISSING}"),
                    1,
                ),
                (
                    TlsEnv {
                        cert_dirs: vec!["/nonexistent/a".into(), "/nonexistent/b".into()],
                        ..TlsEnv::default()
                    },
                    "SSL_CERT_DIR /nonexistent/a:/nonexistent/b".to_string(),
                    2,
                ),
                (
                    TlsEnv {
                        cert_file: Some(MISSING.into()),
                        cert_dirs: vec!["/nonexistent/a".into()],
                        ..TlsEnv::default()
                    },
                    format!("SSL_CERT_FILE {MISSING}, SSL_CERT_DIR /nonexistent/a"),
                    2,
                ),
            ];
            for (env, want, errors) in rows {
                let (source, got) = extra_roots(&env, no_platform);
                assert_eq!(source, want);
                assert!(got.certs.is_empty(), "{want}");
                assert_eq!(got.errors.len(), errors, "{want}");
            }
        }

        #[test]
        fn roots_line_counts_bundled_and_extra() {
            let ca = TestCa::new("platform");
            let good = ca_certs(&ca, "/p").certs;
            let junk = CertificateDer::from(b"not a certificate".to_vec());
            let (trace, lines) = collect();
            PerHost::build(
                &TlsEnv::default(),
                &trace,
                platform([good, vec![junk]].concat()),
            )
            .unwrap();
            let n = webpki_roots::TLS_SERVER_ROOTS.len();
            assert_eq!(
                *lines.lock().unwrap(),
                [format!(
                    "tls roots: {n} bundled + 1 from the platform store \
                     (or the process SSL_CERT_FILE/SSL_CERT_DIR) (1 unusable)"
                )]
            );
        }

        #[test]
        fn load_errors_are_fixed_words() {
            let (trace, lines) = collect();
            let env = TlsEnv {
                cert_file: Some(MISSING.into()),
                ..TlsEnv::default()
            };
            PerHost::build(&env, &trace, no_platform).unwrap();
            let n = webpki_roots::TLS_SERVER_ROOTS.len();
            assert_eq!(
                *lines.lock().unwrap(),
                [
                    format!("tls roots: {MISSING}: missing"),
                    format!("tls roots: {n} bundled + 0 from SSL_CERT_FILE {MISSING}"),
                ]
            );
        }

        #[test]
        fn host_name_strips_port_and_case() {
            assert_eq!(
                host_name("Registry.Example.com:5000"),
                "registry.example.com"
            );
            assert_eq!(host_name("127.0.0.1:8443"), "127.0.0.1");
            assert_eq!(host_name("h"), "h");
        }

        /// F3 (2): a host's CA is trusted for that host name only (any
        /// port, any case of the key); env/platform roots for every host.
        #[test]
        fn host_ca_trusted_for_its_host_only() {
            let corp = TestCa::new("corp");
            let platform_ca = TestCa::new("platform");
            let env = TlsEnv {
                host_cas: [(
                    "Registry.Example.com:5000".to_string(),
                    ca_certs(&corp, "/corp.pem"),
                )]
                .into(),
                ..TlsEnv::default()
            };
            let (trace, lines) = collect();
            let v =
                PerHost::build(&env, &trace, platform(ca_certs(&platform_ca, "/p").certs)).unwrap();
            assert!(ok(
                &v,
                &corp.leaf("registry.example.com"),
                "registry.example.com"
            ));
            assert!(!ok(
                &v,
                &corp.leaf("other.example.com"),
                "other.example.com"
            ));
            assert!(!ok(&v, &corp.leaf("127.0.0.1"), "127.0.0.1"));
            for host in ["registry.example.com", "other.example.com"] {
                assert!(ok(&v, &platform_ca.leaf(host), host), "{host}");
            }
            // The name is still checked.
            assert!(!ok(
                &v,
                &corp.leaf("other.example.com"),
                "registry.example.com"
            ));
            assert_eq!(
                lines.lock().unwrap()[1],
                "tls Registry.Example.com:5000: ca-file /corp.pem (1 certificate)"
            );
        }

        #[test]
        fn ip_host_ca() {
            let corp = TestCa::new("corp");
            let env = TlsEnv {
                host_cas: [("127.0.0.1:8443".to_string(), ca_certs(&corp, "/c"))].into(),
                ..TlsEnv::default()
            };
            let v = PerHost::build(&env, &Trace::default(), platform(vec![])).unwrap();
            assert!(ok(&v, &corp.leaf("127.0.0.1"), "127.0.0.1"));
            assert!(!ok(&v, &corp.leaf("localhost"), "localhost"));
        }

        #[test]
        fn bundled_has_webpki_roots_only() {
            let corp = TestCa::new("corp");
            let tls = Tls::bundled().unwrap();
            assert_eq!(tls.rustls().alpn_protocols, [b"http/1.1".to_vec()]);
            let v =
                PerHost::build(&TlsEnv::default(), &Trace::default(), platform(vec![])).unwrap();
            assert!(!ok(&v, &corp.leaf("h.example"), "h.example"));
        }
    }
}
