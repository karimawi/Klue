//! HTTPS, with two certificates. Klue's apps trust the one whose fingerprint is in their key,
//! so it's made once and never changes. A phone or a browser goes by what's in a certificate,
//! and Apple's refuse one that lasts longer than 825 days or isn't marked for servers, with no
//! way to go on: they get another, for a little over a year, which the server makes again
//! before it runs out.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};

use chrono::{Datelike as _, Days, NaiveDate, Utc};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject as _},
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};

use crate::identity::{self, Identity};

const PHONES: &str = "phones.pem";
/// Under the 398 days certificate authorities were held to, and Apple's 825 for the rest.
const VALID: Days = Days::new(397);
/// Made again this long before it runs out.
const EARLY: Days = Days::new(60);

#[derive(Debug)]
pub struct Certificates {
    /// What the apps' keys pin.
    apps: Arc<CertifiedKey>,
    /// What phones and browsers get; `None` when the server was given a certificate of its
    /// owner's instead of making one, which is then everyone's.
    phones: Option<Phones>,
}

#[derive(Debug)]
struct Phones {
    path: PathBuf,
    key_pem: String,
    /// The names and addresses it's for.
    names: Vec<String>,
    now: RwLock<(NaiveDate, Arc<CertifiedKey>)>,
}

impl Certificates {
    /// `host` is how phones reach the server, when it knows.
    pub fn new(dir: &Path, id: &Identity, host: Option<&str>) -> io::Result<Arc<Self>> {
        let apps = Arc::new(certified(&id.cert_pem, &id.key_pem)?);
        let phones = if apps.cert.first().is_some_and(|c| contains(c, identity::NAME.as_bytes())) {
            let path = dir.join(PHONES);
            let names: Vec<String> = host.into_iter().chain(identity::NAMES).map(String::from).collect();
            let now = kept(&path, &names, &id.key_pem, Utc::now().date_naive()).map_or_else(|| make(&path, &names, &id.key_pem), Ok)?;
            Some(Phones { path, key_pem: id.key_pem.clone(), names, now: RwLock::new(now) })
        } else {
            None
        };
        Ok(Arc::new(Self { apps, phones }))
    }

    pub fn config(self: &Arc<Self>) -> Result<ServerConfig, rustls::Error> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions()?.with_no_client_auth().with_cert_resolver(self.clone());
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(config)
    }

    /// Whether this is one of the two, as a client gets it.
    pub fn ours(&self, der: &[u8]) -> bool {
        let first = |key: &CertifiedKey| key.cert.first().is_some_and(|c| c.as_ref() == der);
        first(&self.apps) || self.phones.as_ref().is_some_and(|p| p.now.read().is_ok_and(|now| first(&now.1)))
    }

    /// Makes the phones' certificate again when it's about to run out.
    fn renew(&self, today: NaiveDate) {
        let Some(phones) = &self.phones else { return };
        if phones.now.read().is_ok_and(|now| fresh(now.0, today)) {
            return;
        }
        match make(&phones.path, &phones.names, &phones.key_pem) {
            Ok(new) => {
                tracing::info!("made a new certificate for phones, good until {}", new.0);
                if let Ok(mut now) = phones.now.write() {
                    *now = new;
                }
            }
            Err(e) => tracing::error!("couldn't make a new certificate for phones: {e}"),
        }
    }
}

impl ResolvesServerCert for Certificates {
    /// Phones, browsers and what they're built with all say which versions of HTTP they speak
    /// as they connect. No Klue app ever has, which tells them apart whatever their version.
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        match &self.phones {
            Some(phones) if hello.alpn().is_some() => phones.now.read().ok().map(|now| now.1.clone()),
            _ => Some(self.apps.clone()),
        }
    }
}

/// Looks twice a day.
pub async fn renew(certificates: Arc<Certificates>) {
    loop {
        tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
        certificates.renew(Utc::now().date_naive());
    }
}

fn fresh(until: NaiveDate, today: NaiveDate) -> bool {
    today + EARLY < until
}

/// What the file says above the certificate, where a PEM file takes any text.
fn heading(until: NaiveDate, names: &[String]) -> String {
    format!("Klue Server for phones, until {until}, at {}", names.join(" "))
}

/// The certificate made earlier, unless it's about to run out or the address has changed.
fn kept(path: &Path, names: &[String], key_pem: &str, today: NaiveDate) -> Option<(NaiveDate, Arc<CertifiedKey>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let first = text.lines().next()?;
    let until: NaiveDate = first.split_once("until ")?.1.split(',').next()?.parse().ok()?;
    (first == heading(until, names) && fresh(until, today)).then(|| certified(&text, key_pem).ok().map(|c| (until, Arc::new(c)))).flatten()
}

fn make(path: &Path, names: &[String], key_pem: &str) -> io::Result<(NaiveDate, Arc<CertifiedKey>)> {
    let from = Utc::now().date_naive() - Days::new(1);
    let until = from + VALID;
    let date = |d: NaiveDate| rcgen::date_time_ymd(d.year(), d.month() as u8, d.day() as u8);
    let mut params = rcgen::CertificateParams::new(names).map_err(io::Error::other)?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, identity::NAME);
    (params.not_before, params.not_after) = (date(from), date(until));
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    // Left out, it would come from the private key, and be the other certificate's too.
    params.serial_number = Some((rand::random::<u64>() >> 1).into());
    let key = rcgen::KeyPair::from_pem(key_pem).map_err(io::Error::other)?;
    let pem = format!("{}\n{}", heading(until, names), params.self_signed(&key).map_err(io::Error::other)?.pem());
    let made = certified(&pem, key_pem)?;
    // One that can't be kept still does until the server stops.
    if let Err(e) = identity::write_private(path, &pem) {
        tracing::warn!("couldn't save {}: {e}", path.display());
    }
    Ok((until, Arc::new(made)))
}

fn certified(cert_pem: &str, key_pem: &str) -> io::Result<CertifiedKey> {
    let chain = CertificateDer::pem_slice_iter(cert_pem.as_bytes()).collect::<Result<Vec<_>, _>>().map_err(io::Error::other)?;
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).map_err(io::Error::other)?;
    let key = rustls::crypto::ring::sign::any_supported_type(&key).map_err(io::Error::other)?;
    if chain.is_empty() {
        return Err(io::Error::other("there's no certificate in the file"));
    }
    Ok(CertifiedKey::new(chain, key))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use rustls::{
        ClientConfig, ClientConnection, DigitallySignedStruct, ServerConnection, SignatureScheme,
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        pki_types::{ServerName, UnixTime},
    };

    use super::*;

    #[derive(Debug)]
    struct Anyone;

    impl ServerCertVerifier for Anyone {
        fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
            Ok(HandshakeSignatureValid::assertion())
        }

        fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
            Ok(HandshakeSignatureValid::assertion())
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            rustls::crypto::ring::default_provider().signature_verification_algorithms.supported_schemes()
        }
    }

    /// The certificate a client that says it speaks `http` is shown.
    fn shown(server: &Arc<Certificates>, http: &[&[u8]]) -> Vec<u8> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Anyone))
            .with_no_client_auth();
        config.alpn_protocols = http.iter().map(|p| p.to_vec()).collect();
        let mut client = ClientConnection::new(Arc::new(config), "203.0.113.7".try_into().unwrap()).unwrap();
        let mut server = ServerConnection::new(Arc::new(server.config().unwrap())).unwrap();
        while client.is_handshaking() {
            let mut wire = Vec::new();
            client.write_tls(&mut wire).unwrap();
            server.read_tls(&mut wire.as_slice()).unwrap();
            server.process_new_packets().unwrap();
            wire.clear();
            server.write_tls(&mut wire).unwrap();
            client.read_tls(&mut wire.as_slice()).unwrap();
            client.process_new_packets().unwrap();
        }
        client.peer_certificates().unwrap()[0].to_vec()
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("klue-tls-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn apps_get_the_certificate_their_key_pins_and_phones_another() {
        let dir = folder("both");
        let id = identity::certificate(&dir).unwrap();
        let server = Certificates::new(&dir, &id, Some("203.0.113.7")).unwrap();
        assert_eq!(identity::fingerprint(&shown(&server, &[])), id.fingerprint);
        let phone = shown(&server, &[b"h2", b"http/1.1"]);
        assert_ne!(identity::fingerprint(&phone), id.fingerprint);
        assert_eq!(shown(&server, &[b"http/1.1"]), phone);
        // Marked for servers (1.3.6.1.5.5.7.3.1), and for the address itself.
        assert!(contains(&phone, &[0x2b, 6, 1, 5, 5, 7, 3, 1]) && contains(&phone, &[0x87, 4, 203, 0, 113, 7]));
        // It's kept, until the address changes.
        assert_eq!(shown(&Certificates::new(&dir, &id, Some("203.0.113.7")).unwrap(), &[b"h2"]), phone);
        assert_ne!(shown(&Certificates::new(&dir, &id, Some("klue.example.com")).unwrap(), &[b"h2"]), phone);
        assert_eq!(identity::certificate(&dir).unwrap().fingerprint, id.fingerprint);
    }

    #[test]
    fn the_phones_certificate_is_renewed_before_it_runs_out() {
        let dir = folder("renew");
        let id = identity::certificate(&dir).unwrap();
        let server = Certificates::new(&dir, &id, None).unwrap();
        let (first, today) = (shown(&server, &[b"h2"]), Utc::now().date_naive());
        let until = server.phones.as_ref().unwrap().now.read().unwrap().0;
        assert!((until - today).num_days() < 398);
        server.renew(today + Days::new(300));
        assert_eq!(shown(&server, &[b"h2"]), first);
        server.renew(today + Days::new(340));
        assert_ne!(shown(&server, &[b"h2"]), first);
        assert_eq!(identity::fingerprint(&shown(&server, &[])), id.fingerprint);
    }

    #[test]
    fn a_certificate_of_the_owners_is_everyones() {
        let dir = folder("own");
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["klue.example.com".to_string()]).unwrap().self_signed(&key).unwrap();
        std::fs::write(dir.join("cert.pem"), cert.pem()).unwrap();
        std::fs::write(dir.join("cert.key"), key.serialize_pem()).unwrap();
        let server = Certificates::new(&dir, &identity::certificate(&dir).unwrap(), None).unwrap();
        assert_eq!(shown(&server, &[b"h2"]), cert.der().to_vec());
        assert_eq!(shown(&server, &[]), cert.der().to_vec());
    }
}
