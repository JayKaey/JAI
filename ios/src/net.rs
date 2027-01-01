//! Whom the app trusts: his PC at home by the print of its own certificate, and by nothing else; the worldwide address as
//! every browser does.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring as ring_provider, verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, RootCertStore, SignatureScheme};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// The PC's own certificate is classic ECDSA: the post-quantum groups the new provider adds are not needed.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    ring_provider::default_provider()
}

pub fn fingerprint(der: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, der).as_ref().iter().map(|x| format!("{x:02x}")).collect()
}

/// How a line is secured: by this one certificate (its SHA-256 in hex), or with none named by the roots of the web.
pub fn trust(print: &str) -> Result<Arc<ClientConfig>, String> {
    // (Kept: a second line to the same place greets faster by what the first one left.)
    static KNOWN: Mutex<Option<HashMap<String, Arc<ClientConfig>>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_default();
    if let Some(had) = known.get(print) {
        return Ok(Arc::clone(had));
    }
    let of = ClientConfig::builder_with_provider(Arc::new(provider())).with_safe_default_protocol_versions().map_err(|e| e.to_string())?;
    let config = Arc::new(if print.is_empty() {
        of.with_root_certificates(RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }).with_no_client_auth()
    } else {
        of.dangerous().with_custom_certificate_verifier(Arc::new(Pinned::new(print))).with_no_client_auth()
    });
    known.insert(print.to_string(), Arc::clone(&config));
    Ok(config)
}

/// Accepts one certificate and nothing else. The name and the validity dates do not matter, as it is the certificate itself
/// that is trusted.
#[derive(Debug)]
struct Pinned {
    print: String,
    provider: Arc<CryptoProvider>,
}

impl Pinned {
    fn new(print: &str) -> Self {
        Pinned { print: print.to_ascii_lowercase(), provider: Arc::new(provider()) }
    }
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, _intermediates: &[CertificateDer<'_>], _name: &ServerName<'_>, _ocsp: &[u8], _now: UnixTime) -> Result<ServerCertVerified, TlsError> {
        if fingerprint(end_entity.as_ref()) == self.print {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::General("this is not your PC (its certificate is another)".into()))
        }
    }

    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_of_abc_is_the_known_digest() {
        assert_eq!(fingerprint(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn the_pin_accepts_only_its_certificate() {
        let der = b"pretend certificate bytes";
        let ok = Pinned::new(&fingerprint(der).to_uppercase());
        let name = ServerName::try_from("192.168.1.20").unwrap();
        let verify = |v: &Pinned, d: &[u8]| v.verify_server_cert(&CertificateDer::from(d.to_vec()), &[], &name, &[], UnixTime::now());
        assert!(verify(&ok, der).is_ok());
        assert!(verify(&ok, b"another certificate").is_err());
        assert!(verify(&Pinned::new(""), der).is_err());
    }
}
