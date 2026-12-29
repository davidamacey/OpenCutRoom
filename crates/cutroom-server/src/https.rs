//! HTTPS on the port that also answers plain HTTP, off unless asked for. Browsers give a page the microphone only over
//! HTTPS or on the computer itself, so dictation from another computer on the home network needs it.
//!
//! The first byte tells the two apart: a TLS connection starts with a handshake record, type 22 (RFC 8446, 5.1), and no
//! HTTP request does. So there is one port, and what calls `http://127.0.0.1` (the health check, the assistant's tools)
//! goes on doing so. The TLS is tokio-rustls behind axum's `Listener`:
//! <https://docs.rs/axum/0.8.9/axum/serve/trait.Listener.html>

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::serve::Listener;
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use rcgen::{CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair};
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::{ServerConfig, crypto};
use tokio_rustls::server::TlsStream;
use tokio_util::either::Either;

use cutroom_core::{Error, Result};

const NAMES_VAR: &str = "CUTROOM_HTTPS_NAMES";
const CERT_VAR: &str = "CUTROOM_HTTPS_CERT_FILE";
const KEY_VAR: &str = "CUTROOM_HTTPS_KEY_FILE";

/// The most days Apple's systems accept: <https://support.apple.com/en-us/103769>
const LIFE_DAYS: i64 = 825;
/// A start this close to the end makes a new certificate.
const RENEW_DAYS: i64 = 30;
const HANDSHAKE_RECORD: u8 = 22;
/// How long a connection may take to say what it is and to shake hands.
const OPENING: Duration = Duration::from_secs(30);
/// Most connections that are doing so at once; more wait to be accepted.
const MAX_OPENING: usize = 512;

/// The certificate and key HTTPS is served with.
pub struct Https(TlsAcceptor);

/// A certificate made here, as `secrets/https.json` in the data folder keeps it: one file, so that the certificate and
/// its key cannot part.
#[derive(Serialize, Deserialize)]
struct Made {
    names: Vec<String>,
    until: Timestamp,
    certificate: String,
    key: String,
}

fn config_error(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Config(format!("{what}: {e}"))
}

/// The names in `list`: host names and addresses, as people type them between `https://` and the port.
fn names(list: &str) -> Result<Vec<String>> {
    let names: Vec<String> = list.split(',').map(|n| n.trim().to_ascii_lowercase()).filter(|n| !n.is_empty()).collect();
    let is_name = |n: &str| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    match names.iter().find(|n| !is_name(n) && n.parse::<IpAddr>().is_err()) {
        Some(bad) => Err(Error::Config(format!(
            "{NAMES_VAR} takes names and addresses alone, such as cutroom.local, without https:// or a port: {bad}"
        ))),
        None => Ok(names),
    }
}

impl Made {
    fn new(names: Vec<String>, now: Timestamp) -> Result<Self> {
        let failed = |e: rcgen::Error| config_error("the HTTPS certificate could not be made", e);
        let day = |days: i64| {
            let date = now.to_zoned_datetime(TimeZone::UTC).date().saturating_add(days.days());
            let part = |n: i8| u8::try_from(n).unwrap_or(1);
            (date, rcgen::date_time_ymd(date.year().into(), part(date.month()), part(date.day())))
        };
        let mut params = CertificateParams::new(names.clone()).map_err(failed)?;
        params.distinguished_name.push(DnType::CommonName, "OpenCutRoom");
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        // From yesterday, for a device whose clock is behind.
        params.not_before = day(-1).1;
        let (end, not_after) = day(LIFE_DAYS - 2);
        params.not_after = not_after;
        let key = KeyPair::generate().map_err(failed)?;
        let certificate = params.self_signed(&key).map_err(failed)?;
        let until = end
            .to_zoned_datetime(TimeZone::UTC)
            .map_err(|e| config_error("the HTTPS certificate's end", e))?
            .timestamp();
        Ok(Self { names, until, certificate: certificate.pem(), key: key.serialize_pem() })
    }

    /// The kept certificate when it is for `names` and has time left, else a new one, kept.
    fn load(file: &Path, names: Vec<String>, now: Timestamp) -> Result<Self> {
        let kept = std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok());
        let limit = now.saturating_add((RENEW_DAYS * 24).hours()).unwrap_or(now);
        if let Some(kept) = kept.filter(|k| k.names == names && k.until > limit) {
            return Ok(kept);
        }
        let made = Self::new(names, now)?;
        let bytes = serde_json::to_vec(&made).map_err(|e| config_error("the HTTPS certificate", e))?;
        crate::private_file::write(file, &bytes)
            .map_err(|e| config_error("the HTTPS certificate could not be kept in the data folder", e))?;
        tracing::info!(names = ?made.names, until = %made.until, "made an HTTPS certificate");
        Ok(made)
    }
}

impl Https {
    /// What the environment asks for; `None` for plain HTTP alone. Reads and may write files: call it off the async
    /// threads.
    ///
    /// # Errors
    /// Half a setting, a name that is none, and files that cannot be read or do not belong together.
    pub fn from_env(data_dir: &Path) -> Result<Option<Self>> {
        Self::from_lookup(|key| std::env::var(key).ok(), data_dir, Timestamp::now())
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<String>, data_dir: &Path, now: Timestamp) -> Result<Option<Self>> {
        let get = |key: &str| lookup(key).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let read = |var: &str, file: &str| {
            std::fs::read(PathBuf::from(file)).map_err(|e| config_error(&format!("{var} could not be read"), e))
        };
        match (get(NAMES_VAR), get(CERT_VAR), get(KEY_VAR)) {
            (None, None, None) => Ok(None),
            (None, Some(cert), Some(key)) => Self::new(&read(CERT_VAR, &cert)?, &read(KEY_VAR, &key)?).map(Some),
            (Some(list), None, None) => {
                let made = Made::load(&data_dir.join("secrets/https.json"), names(&list)?, now)?;
                Self::new(made.certificate.as_bytes(), made.key.as_bytes()).map(Some)
            }
            _ => Err(Error::Config(format!("set {CERT_VAR} and {KEY_VAR} together, or {NAMES_VAR} alone"))),
        }
    }

    /// `certificate` is PEM, its chain after it.
    fn new(certificate: &[u8], key: &[u8]) -> Result<Self> {
        let chain = CertificateDer::pem_slice_iter(certificate)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| config_error("the HTTPS certificate is not PEM", e))?;
        let key = PrivateKeyDer::from_pem_slice(key).map_err(|e| config_error("the HTTPS key is not PEM", e))?;
        // Named, because the build holds two and rustls picks neither by itself.
        let mut config = ServerConfig::builder_with_provider(Arc::new(crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|e| config_error("HTTPS", e))?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|e| config_error("the HTTPS certificate and key cannot be used", e))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Self(TlsAcceptor::from(Arc::new(config))))
    }

    /// Answers HTTPS and plain HTTP on `tcp`.
    #[must_use]
    pub fn listen(self, tcp: TcpListener) -> HttpsListener {
        HttpsListener { tcp, tls: self.0, opening: JoinSet::new() }
    }
}

type Connection = Either<TcpStream, Box<TlsStream<TcpStream>>>;

/// See [`Https::listen`].
pub struct HttpsListener {
    tcp: TcpListener,
    tls: TlsAcceptor,
    /// Connections that have not said yet what they are, or are shaking hands: a slow one holds up no other.
    opening: JoinSet<Option<(Connection, SocketAddr)>>,
}

async fn open(tls: TlsAcceptor, tcp: TcpStream, peer: SocketAddr) -> Option<(Connection, SocketAddr)> {
    let opened = tokio::time::timeout(OPENING, async {
        let mut first = [0];
        // Looked at, not taken: the byte stays for whoever reads the connection.
        tcp.peek(&mut first).await?;
        io::Result::Ok(if first == [HANDSHAKE_RECORD] {
            Either::Right(Box::new(tls.accept(tcp).await?))
        } else {
            Either::Left(tcp)
        })
    });
    match opened.await {
        Ok(Ok(connection)) => Some((connection, peer)),
        // A browser that does not trust the certificate yet ends the handshake, so this is no warning.
        Ok(Err(e)) => {
            tracing::debug!(%peer, error = %e, "a connection did not open");
            None
        }
        Err(_) => None,
    }
}

impl Listener for HttpsListener {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            tokio::select! {
                Some(opened) = self.opening.join_next() => {
                    if let Ok(Some(connection)) = opened {
                        return connection;
                    }
                }
                (tcp, peer) = Listener::accept(&mut self.tcp), if self.opening.len() < MAX_OPENING => {
                    self.opening.spawn(open(self.tls.clone(), tcp, peer));
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use axum::extract::ConnectInfo;
    use axum::routing::get;
    use axum::serve::ListenerExt;
    use tokio::io::AsyncReadExt;

    use super::*;

    fn asked(dir: &Path, settings: &[(&str, &str)], now: Timestamp) -> Result<Option<Https>> {
        let get = |key: &str| settings.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned());
        Https::from_lookup(get, dir, now)
    }

    fn kept(dir: &Path) -> Made {
        serde_json::from_slice(&std::fs::read(dir.join("secrets/https.json")).unwrap()).unwrap()
    }

    fn refusal(dir: &Path, settings: &[(&str, &str)]) -> String {
        asked(dir, settings, Timestamp::now()).err().expect("it was taken").to_string()
    }

    /// Serves the caller's address on a free port.
    async fn served(https: Https) -> SocketAddr {
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = tcp.local_addr().unwrap();
        let app = axum::Router::new()
            .route("/", get(|ConnectInfo(peer): ConnectInfo<SocketAddr>| async move { peer.ip().to_string() }));
        let app = app.into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(https.listen(tcp).tap_io(|_| {}), app).await });
        address
    }

    /// A client that trusts the certificate in `dir` and nothing else, and finds `cutroom.home` at `address`.
    fn client(dir: &Path, address: SocketAddr) -> reqwest::Client {
        let certificate = reqwest::Certificate::from_pem(kept(dir).certificate.as_bytes()).unwrap();
        reqwest::Client::builder()
            .tls_certs_only([certificate])
            .resolve("cutroom.home", address)
            .resolve("other.home", address)
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
    }

    #[tokio::test]
    async fn one_port_answers_https_and_http_and_knows_the_peer() {
        let dir = tempfile::tempdir().unwrap();
        let https = asked(dir.path(), &[(NAMES_VAR, "Cutroom.home, 127.0.0.1")], Timestamp::now()).unwrap().unwrap();
        let address = served(https).await;
        // One that says nothing, open all the while.
        let mut silent = TcpStream::connect(address).await.unwrap();
        let client = client(dir.path(), address);
        let port = address.port();
        for url in [
            format!("https://cutroom.home:{port}/"),
            format!("https://127.0.0.1:{port}/"),
            format!("http://127.0.0.1:{port}/"),
        ] {
            let answer = client.get(&url).send().await.unwrap();
            assert_eq!(answer.text().await.unwrap(), "127.0.0.1", "{url}");
        }
        assert!(client.get(format!("https://other.home:{port}/")).send().await.is_err(), "a name it is not for");
        let waiting = tokio::time::timeout(Duration::from_millis(50), silent.read_u8()).await;
        assert!(waiting.is_err(), "the silent connection was closed at once");
    }

    #[test]
    fn a_certificate_is_kept_until_its_names_change_or_it_nears_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let start = |list: &str, now: Timestamp| {
            asked(dir.path(), &[(NAMES_VAR, list)], now).unwrap().unwrap();
            kept(dir.path()).certificate
        };
        let now = Timestamp::now();
        let days = |n: i64| now + (n * 24).hours();
        let first = start("cutroom.home", now);
        assert_eq!(start("cutroom.home", days(700)), first);
        let other = start("cutroom.home,192.0.2.7", now);
        assert_ne!(other, first);
        assert_ne!(start("cutroom.home,192.0.2.7", days(LIFE_DAYS - 20)), other);
        std::fs::write(dir.path().join("secrets/https.json"), "half a fi").unwrap();
        start("cutroom.home", now);
    }

    #[test]
    fn your_own_certificate_needs_its_own_key() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            let file = dir.path().join(name);
            std::fs::write(&file, text).unwrap();
            file.display().to_string()
        };
        let made = |name: &str| Made::new(vec![name.to_owned()], Timestamp::now()).unwrap();
        let (one, two) = (made("one.home"), made("two.home"));
        let (cert, key) = (write("cert.pem", &one.certificate), write("key.pem", &one.key));
        let other = write("other.pem", &two.key);
        assert!(asked(dir.path(), &[(CERT_VAR, &cert), (KEY_VAR, &key)], Timestamp::now()).unwrap().is_some());
        assert!(refusal(dir.path(), &[(CERT_VAR, &cert), (KEY_VAR, &other)]).contains("cannot be used"));
        assert!(refusal(dir.path(), &[(CERT_VAR, &cert), (KEY_VAR, "/nowhere")]).contains(KEY_VAR));
        assert!(refusal(dir.path(), &[(CERT_VAR, &cert)]).contains("together"));
        assert!(refusal(dir.path(), &[(CERT_VAR, &cert), (KEY_VAR, &key), (NAMES_VAR, "a")]).contains("alone"));
        assert!(!dir.path().join("secrets").exists(), "none was made");
    }

    #[test]
    fn it_is_off_unless_asked_for_and_takes_names_only() {
        let dir = tempfile::tempdir().unwrap();
        assert!(asked(dir.path(), &[(NAMES_VAR, " ")], Timestamp::now()).unwrap().is_none());
        for bad in ["https://cutroom.home", "cutroom.home:5673", "my server"] {
            assert!(refusal(dir.path(), &[(NAMES_VAR, bad)]).contains(bad), "{bad}");
        }
        assert_eq!(names("::1, A.local").unwrap(), ["::1", "a.local"]);
    }
}
