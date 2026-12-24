//! HTTPS to Klue Server, for the Klue app and klue-cli. The server makes its own
//! certificate, so instead of asking a certificate authority the client trusts the one
//! certificate whose fingerprint came with the key, whatever name or address it's reached at.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64URL};
use futures_util::{Stream, StreamExt, stream};
use klue_core::{FetchError, LineType, Usage, store::Lang};
use klue_engine::{
    Op,
    remote::{
        APP_VERSION, AddRequest, Added, CaptchaAnswer, Cleaned, Copied, Copy, DEVICE_ID, DEVICE_NAME, Event, Failure, Health, LogPage, OthersRequest, PORT, ProxySettings, ProxyTest, Reading, RefreshRequest, ReportPeriod,
        SecretUpdate, Sent, ServerSettings, SubKey, SubKeyRequest, Sync, TelegramLink, VerifyRequest, WIDGET_PATH,
    },
};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use rustls::{
    DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::WebPkiSupportedAlgorithms,
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Nothing answered at the address, or the connection broke.
    Unreachable(String),
    /// This computer isn't connected to the internet: nothing could have answered.
    Offline,
    /// Something answered, but with another certificate than the key's.
    WrongServer,
    /// The server didn't take the key.
    WrongKey,
    /// The key is a sub key, and only the server's own key may do this.
    NotAllowed,
    /// Signing in to the carrier failed, on the server.
    Fetch(FetchError),
    /// The server answered, but not as expected.
    Server(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreachable(e) => write!(f, "can't reach the server: {e}"),
            Error::Offline => write!(f, "this computer isn't connected to the internet"),
            Error::WrongServer => write!(f, "the server's certificate isn't the key's"),
            Error::WrongKey => write!(f, "the server didn't take the key"),
            Error::NotAllowed => write!(f, "this key can't do that"),
            Error::Fetch(e) => write!(f, "{e}"),
            Error::Server(e) => write!(f, "the server said: {e}"),
        }
    }
}

/// `203.0.113.7`, `klue.example.com:9443` or a pasted `https://…/` link, as `host:port`.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_prefix("https://").or_else(|| text.strip_prefix("klue://")).unwrap_or(text);
    let host = text.split(['/', '#', '?']).next()?.trim();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    // A bare IPv6 address has colons but no port.
    if host.matches(':').count() > 1 && !host.starts_with('[') {
        return Some(format!("[{host}]:{PORT}"));
    }
    let has_port = host.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok());
    let name = host.rsplit_once(':').map_or(host, |(h, _)| h).trim_start_matches('[').trim_end_matches(']');
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c)) {
        return None;
    }
    Some(if has_port { host.to_string() } else { format!("{host}:{PORT}") })
}

/// Who's asking, sent with every request so the server can count its devices.
#[derive(Debug, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The version of Klue asking.
    pub version: String,
}

const DEVICE_FILE: &str = "device-id";

impl Device {
    /// This computer, as the server lists it: an id kept in `dir` (Klue's data folder, so
    /// the app and klue-cli on one computer are one device) and the computer's name.
    pub fn here(dir: &Path, version: &str) -> Device {
        let path = dir.join(DEVICE_FILE);
        let id = match std::fs::read_to_string(&path) {
            Ok(id) if !id.trim().is_empty() => id.trim().to_string(),
            _ => {
                let id = uuid::Uuid::new_v4().to_string();
                let _ = std::fs::write(&path, &id);
                id
            }
        };
        let name = hostname::get().ok().and_then(|h| h.into_string().ok()).map(|h| h.trim_end_matches(".local").to_string()).filter(|h| !h.is_empty());
        Device { id, name: name.unwrap_or_else(|| "Klue".into()), version: version.to_string() }
    }
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    /// For the event stream, which stays open: no overall timeout.
    stream: reqwest::Client,
    base: String,
    secret: String,
    device: Device,
    pinned: Arc<Pinned>,
}

/// Requests that sign in to a carrier wait for it, captchas and all.
const SIGN_IN: Duration = Duration::from_secs(150);

impl Client {
    pub fn new(address: &str, secret: &str, fingerprint: &str, device: Device) -> Client {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let pinned = Arc::new(Pinned { fingerprint: fingerprint.to_string(), seen: Mutex::new(None), algorithms: provider.signature_verification_algorithms });
        // It never says which HTTP it speaks (ALPN): that's how the server knows to answer with
        // the certificate the key pins, and not the one it has for phones.
        let tls = || {
            rustls::ClientConfig::builder_with_provider(provider.clone())
                .with_safe_default_protocol_versions()
                .expect("ring supports TLS 1.2 and 1.3")
                .dangerous()
                .with_custom_certificate_verifier(pinned.clone())
                .with_no_client_auth()
        };
        let build = |overall: Option<Duration>| {
            let b = reqwest::Client::builder().tls_backend_preconfigured(tls()).gzip(true).connect_timeout(Duration::from_secs(10)).user_agent(format!("Klue/{}", device.version));
            let b = match overall {
                Some(t) => b.timeout(t),
                // Keep-alives come every 15 seconds; a quiet minute means the line is dead.
                None => b.read_timeout(Duration::from_secs(50)),
            };
            b.build().expect("the HTTP client builds")
        };
        Client { http: build(Some(Duration::from_secs(30))), stream: build(None), base: format!("https://{address}"), secret: secret.to_string(), device, pinned }
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    fn request(&self, client: &reqwest::Client, method: Method, path: &str) -> RequestBuilder {
        client
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.secret)
            .header(DEVICE_ID, &self.device.id)
            .header(DEVICE_NAME, header_safe(&self.device.name))
            .header(APP_VERSION, &self.device.version)
    }

    async fn send(&self, request: RequestBuilder) -> Result<Response, Error> {
        let response = match request.send().await {
            Ok(response) => response,
            Err(e) => return Err(self.unreachable(e).await),
        };
        match response.status() {
            s if s.is_success() => Ok(response),
            StatusCode::UNAUTHORIZED => Err(Error::WrongKey),
            StatusCode::FORBIDDEN => Err(Error::NotAllowed),
            StatusCode::UNPROCESSABLE_ENTITY => match response.json::<Failure>().await {
                Ok(Failure::Fetch { detail }) => Err(Error::Fetch(detail)),
                Ok(other) => Err(Error::Server(format!("{other:?}"))),
                Err(e) => Err(Error::Server(e.to_string())),
            },
            status => {
                let detail = match response.json::<Failure>().await {
                    Ok(Failure::BadRequest { detail } | Failure::Internal { detail }) => detail,
                    _ => status.to_string(),
                };
                Err(Error::Server(detail))
            }
        }
    }

    /// A failed connection: another certificate than the key's, no internet here, or no
    /// answer at all.
    async fn unreachable(&self, e: reqwest::Error) -> Error {
        let seen = self.pinned.seen.lock().ok().and_then(|s| s.clone());
        if seen.is_some_and(|seen| seen != self.pinned.fingerprint) {
            return Error::WrongServer;
        }
        let mut detail = e.to_string();
        let mut source = std::error::Error::source(&e);
        while let Some(inner) = source {
            detail = inner.to_string();
            source = inner.source();
        }
        here_or_there(Error::Unreachable(detail)).await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let response = self.send(self.request(&self.http, Method::GET, path)).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    async fn post<B: Serialize + ?Sized, T: DeserializeOwned>(&self, path: &str, body: &B, timeout: Option<Duration>) -> Result<T, Error> {
        let mut request = self.request(&self.http, Method::POST, path).json(body);
        if let Some(t) = timeout {
            request = request.timeout(t);
        }
        let response = self.send(request).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    /// For answers with no body.
    async fn call<B: Serialize + ?Sized>(&self, method: Method, path: &str, body: &B) -> Result<(), Error> {
        self.send(self.request(&self.http, method, path).json(body)).await.map(|_| ())
    }

    /// Whether the address answers with the key's certificate, before the key is tried.
    pub async fn ping(&self) -> Result<(), Error> {
        let response = match self.http.get(format!("{}/v1/ping", self.base)).send().await {
            Ok(response) => response,
            Err(e) => return Err(self.unreachable(e).await),
        };
        if response.status().is_success() { Ok(()) } else { Err(Error::Server(response.status().to_string())) }
    }

    pub async fn health(&self) -> Result<Health, Error> {
        self.get("/v1/health").await
    }

    pub async fn sync(&self, epoch: Option<&str>, rev: u64) -> Result<Sync, Error> {
        let mut request = self.request(&self.http, Method::GET, "/v1/sync").timeout(Duration::from_secs(120));
        request = match epoch {
            Some(epoch) => request.query(&[("epoch", epoch), ("rev", &rev.to_string())]),
            None => request,
        };
        let response = self.send(request).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    pub async fn ops(&self, ops: &[Op]) -> Result<(), Error> {
        self.call(Method::POST, "/v1/ops", ops).await
    }

    pub async fn refresh(&self, ids: Option<Vec<String>>) -> Result<(), Error> {
        self.call(Method::POST, "/v1/refresh", &RefreshRequest { ids }).await
    }

    pub async fn verify(&self, request: &VerifyRequest) -> Result<Usage, Error> {
        self.post("/v1/lines/verify", request, Some(SIGN_IN)).await
    }

    pub async fn others(&self, request: &OthersRequest) -> Result<Vec<(LineType, Usage)>, Error> {
        self.post("/v1/lines/others", request, Some(SIGN_IN)).await
    }

    /// Adds a line [`verify`](Self::verify) read, with what it read.
    pub async fn add_line(&self, request: &AddRequest) -> Result<Added, Error> {
        self.post("/v1/lines", request, None).await
    }

    pub async fn copy_out(&self) -> Result<Copy, Error> {
        let response = self.send(self.request(&self.http, Method::GET, "/v1/copy").timeout(Duration::from_secs(120))).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    pub async fn copy_in(&self, copy: &Copy) -> Result<Copied, Error> {
        self.post("/v1/copy", copy, Some(Duration::from_secs(120))).await
    }

    pub async fn passwords(&self, ids: &[String]) -> Result<BTreeMap<String, String>, Error> {
        self.post("/v1/passwords", ids, None).await
    }

    pub async fn readings(&self, readings: &[Reading]) -> Result<(), Error> {
        self.call(Method::POST, "/v1/readings", readings).await
    }

    pub async fn erase(&self) -> Result<(), Error> {
        self.call(Method::POST, "/v1/erase", &()).await
    }

    pub async fn settings(&self) -> Result<ServerSettings, Error> {
        self.get("/v1/settings").await
    }

    pub async fn put_settings(&self, settings: &ServerSettings) -> Result<ServerSettings, Error> {
        let response = self.send(self.request(&self.http, Method::PUT, "/v1/settings").json(settings)).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    /// Sets a secret (`None` removes it); the answer is the settings with it.
    pub async fn secret(&self, name: &str, value: Option<String>) -> Result<ServerSettings, Error> {
        let response = self.send(self.request(&self.http, Method::PUT, "/v1/secrets").json(&SecretUpdate { name: name.into(), value }).timeout(Duration::from_secs(40))).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    pub async fn test_proxy(&self, proxy: &ProxySettings) -> Result<Vec<ProxyTest>, Error> {
        self.post("/v1/proxy/test", proxy, Some(Duration::from_secs(60))).await
    }

    pub async fn captcha(&self, id: &str, code: Option<String>) -> Result<(), Error> {
        self.call(Method::POST, &format!("/v1/captcha/{id}"), &CaptchaAnswer { code }).await
    }

    pub async fn report(&self, lang: Lang, period: ReportPeriod) -> Result<Vec<u8>, Error> {
        let lang = serde_json::to_value(lang).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        let period = serde_json::to_value(period).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        let request = self.request(&self.http, Method::GET, "/v1/report").query(&[("lang", lang), ("period", period)]).timeout(Duration::from_secs(120));
        let response = self.send(request).await?;
        response.bytes().await.map(|b| b.to_vec()).map_err(|e| Error::Server(e.to_string()))
    }

    /// `telegram`, `email`, `report` or `webhook-<id>`.
    pub async fn test(&self, channel: &str) -> Result<Sent, Error> {
        self.post(&format!("/v1/test/{channel}"), &(), Some(Duration::from_secs(120))).await
    }

    /// Removes what was left behind in the server's data folder.
    pub async fn clean_storage(&self) -> Result<Cleaned, Error> {
        self.post("/v1/storage/clean", &(), None).await
    }

    /// The server's own log after line `after` (0 for the latest). `None` from a server too
    /// old to share it.
    pub async fn logs(&self, after: u64) -> Result<Option<LogPage>, Error> {
        let response = match self.send(self.request(&self.http, Method::GET, "/v1/logs").query(&[("after", after)])).await {
            Ok(response) => response,
            Err(Error::Server(detail)) if detail.starts_with("404") => return Ok(None),
            Err(e) => return Err(e),
        };
        response.json().await.map(Some).map_err(|e| Error::Server(e.to_string()))
    }

    /// The sub keys, with their secrets.
    pub async fn keys(&self) -> Result<Vec<SubKey>, Error> {
        self.get("/v1/keys").await
    }

    pub async fn add_key(&self, request: &SubKeyRequest) -> Result<SubKey, Error> {
        self.post("/v1/keys", request, None).await
    }

    pub async fn change_key(&self, id: &str, request: &SubKeyRequest) -> Result<SubKey, Error> {
        let response = self.send(self.request(&self.http, Method::PUT, &format!("/v1/keys/{id}")).json(request)).await?;
        response.json().await.map_err(|e| Error::Server(e.to_string()))
    }

    /// Revokes a sub key: its devices are refused from now on.
    pub async fn remove_key(&self, id: &str) -> Result<(), Error> {
        self.send(self.request(&self.http, Method::DELETE, &format!("/v1/keys/{id}"))).await.map(|_| ())
    }

    pub async fn telegram_link(&self) -> Result<TelegramLink, Error> {
        self.post("/v1/telegram/link", &(), None).await
    }

    /// The server's events, as they come.
    pub async fn events(&self) -> Result<impl Stream<Item = Result<Event, Error>> + use<>, Error> {
        let response = self.send(self.request(&self.stream, Method::GET, "/v1/events").header("accept", "text/event-stream")).await?;
        let chunks = response.bytes_stream();
        Ok(stream::unfold((chunks, Vec::<u8>::new(), false), |(mut chunks, mut buffer, done)| async move {
            if done {
                return None;
            }
            loop {
                if let Some(end) = find(&buffer, b"\n\n") {
                    let block: Vec<u8> = buffer.drain(..end + 2).collect();
                    let text = String::from_utf8_lossy(&block);
                    let data: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("data:")).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
                    // Keep-alives are comments, with no data.
                    if data.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Event>(&data.join("\n")) {
                        Ok(event) => return Some((Ok(event), (chunks, buffer, false))),
                        Err(e) => {
                            tracing::debug!("skipping an event this version doesn't know: {e}");
                            continue;
                        }
                    }
                }
                match chunks.next().await {
                    Some(Ok(chunk)) => buffer.extend(chunk.iter().filter(|b| **b != b'\r')),
                    Some(Err(e)) => {
                        return Some((Err(Error::Unreachable(e.to_string())), (chunks, buffer, true)));
                    }
                    None => return None,
                }
            }
        }))
    }
}

/// How a server answers a phone's widget at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// With the certificate it made itself, which the script has to be told to accept.
    ItsOwn,
    /// With one any phone trusts: there's a domain and a reverse proxy in front.
    Trusted,
}

/// Asks for a widget at `base` (`https://…`), as a phone would but without a key: a server
/// that draws them refuses, which says enough.
pub async fn widget_answers(base: &str, fingerprint: &str) -> Result<Answers, Error> {
    use rustls_platform_verifier::BuilderVerifierExt as _;

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = || rustls::ClientConfig::builder_with_provider(provider.clone()).with_safe_default_protocol_versions();
    let ask = async |tls: rustls::ClientConfig| {
        let http = reqwest::Client::builder().tls_backend_preconfigured(tls).connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(12)).build()?;
        http.get(format!("{base}{WIDGET_PATH}")).send().await.map(|r| r.status())
    };
    let refused = |status: StatusCode, answers| match status {
        StatusCode::UNAUTHORIZED => Ok(answers),
        other => Err(Error::Server(format!("{other}"))),
    };
    if let Ok(tls) = config().and_then(|c| c.with_platform_verifier())
        && let Ok(status) = ask(tls.with_no_client_auth()).await
    {
        return refused(status, Answers::Trusted);
    }
    let pinned = Arc::new(Pinned { fingerprint: fingerprint.to_string(), seen: Mutex::new(None), algorithms: provider.signature_verification_algorithms });
    let tls = config().map_err(|e| Error::Server(e.to_string()))?.dangerous().with_custom_certificate_verifier(pinned.clone()).with_no_client_auth();
    match ask(tls).await {
        Ok(status) => refused(status, Answers::ItsOwn),
        Err(_) if pinned.seen.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| s != fingerprint)) => Err(Error::WrongServer),
        Err(e) => Err(here_or_there(Error::Unreachable(e.to_string())).await),
    }
}

/// A server that can't be reached, as [`Error::Offline`] when it's this computer that reaches
/// nothing: the server isn't to blame then.
pub async fn here_or_there(error: Error) -> Error {
    match error {
        Error::Unreachable(_) if !klue_core::net::internet().await => Error::Offline,
        error => error,
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Header values are ASCII; a computer named in Arabic is sent percent-encoded.
fn header_safe(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                vec![c.to_string()]
            } else {
                let mut buf = [0u8; 4];
                c.encode_utf8(&mut buf).bytes().map(|b| format!("%{b:02X}")).collect()
            }
        })
        .collect()
}

/// SHA-256 of a certificate, as the key writes it.
pub fn fingerprint(der: &[u8]) -> String {
    B64URL.encode(Sha256::digest(der))
}

/// Trusts the certificate the key names, and no other.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    /// The last certificate offered, to tell a wrong server from no server.
    seen: Mutex<Option<String>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let got = fingerprint(end_entity.as_ref());
        let ok = got.len() == self.fingerprint.len() && got.bytes().zip(self.fingerprint.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Some(got);
        }
        if ok { Ok(ServerCertVerified::assertion()) } else { Err(rustls::Error::InvalidCertificate(rustls::CertificateError::ApplicationVerificationFailure)) }
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_a_server_that_doesnt_answer_is_looked_into() {
        // What the server said is its own; nothing is looked for.
        for error in [Error::WrongKey, Error::WrongServer, Error::NotAllowed, Error::Offline, Error::Server("busy".into())] {
            assert_eq!(here_or_there(error.clone()).await, error);
        }
    }

    #[test]
    fn addresses_get_the_port_and_lose_the_rest() {
        assert_eq!(address("203.0.113.7").as_deref(), Some("203.0.113.7:8443"));
        assert_eq!(address(" klue.example.com:9443 ").as_deref(), Some("klue.example.com:9443"));
        assert_eq!(address("https://klue.example.com/").as_deref(), Some("klue.example.com:8443"));
        assert_eq!(address("klue://203.0.113.7:8443#abc.def").as_deref(), Some("203.0.113.7:8443"));
        assert_eq!(address("2001:db8::7").as_deref(), Some("[2001:db8::7]:8443"));
        assert_eq!(address("[2001:db8::7]:9000").as_deref(), Some("[2001:db8::7]:9000"));
        assert_eq!(address(""), None);
        assert_eq!(address("not an address"), None);
    }

    #[test]
    fn computer_names_are_sent_as_ascii() {
        assert_eq!(header_safe("Office PC"), "Office PC");
        assert_eq!(header_safe("جهاز"), "%D8%AC%D9%87%D8%A7%D8%B2");
    }
}
