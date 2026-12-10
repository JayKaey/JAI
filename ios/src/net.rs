//! The phone's HTTPS client for the PC's satellite server: the key in `X-JAI-Key`, the PC's
//! self-signed certificate accepted only when it is exactly the one paired (`fp`), else normal
//! verification. Blocking: it runs on the app's own background threads, never the main thread.

use crate::actions::{parse_events, Events};
use crate::pair::Pairing;
use crate::wav;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring as ring_provider, verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as TlsError, SignatureScheme};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

// The PC's own certificate is classic ECDSA: the post-quantum groups the new provider adds are not needed.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    ring_provider::default_provider()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn fingerprint(der: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, der).as_ref())
}

/// Accepts one certificate and nothing else: the one whose SHA-256 was in the pairing link. The
/// name and the validity dates do not matter, as it is the certificate itself that is trusted.
#[derive(Debug)]
pub struct Pinned {
    fp: String,
    provider: Arc<CryptoProvider>,
}

impl Pinned {
    pub fn new(fp: &str) -> Self {
        Pinned { fp: fp.to_ascii_lowercase(), provider: Arc::new(provider()) }
    }
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        if fingerprint(end_entity.as_ref()) == self.fp {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::General("this is not the PC that was paired (certificate differs)".into()))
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

#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    pub heard: String,
    pub reply: String,
    pub error: String,
    pub wav: Option<Vec<u8>>,
}

pub fn parse_reply(body: &str) -> Result<Reply, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("bad answer: {e}"))?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    // A WAV that does not parse is dropped (the text is still shown), never handed to the player.
    let wav = v["wav"].as_str().and_then(|b| wav::decode_b64(b).ok()).filter(|w| wav::parse(w).is_ok());
    Ok(Reply { heard: s("heard"), reply: s("reply"), error: s("error"), wav })
}

pub struct Client {
    agent: ureq::Agent,
    base: String,
    key: String,
}

fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401 | 403, _) => REFUSED.into(),
        // (The PC says why in its answer: "No saved protocol named …".)
        ureq::Error::Status(c, r) => r
            .into_string()
            .ok()
            .and_then(|b| serde_json::from_str::<Value>(&b).ok()?["error"].as_str().map(String::from))
            .unwrap_or_else(|| format!("The PC answered {c}.")),
        ureq::Error::Transport(t) => format!("No connection to the PC ({t})."),
    }
}

/// What the PC says to a key it does not know.
pub const REFUSED: &str = "The PC refused the key: pair again.";

/// The PC remote's view of the PC (`GET /api/phone/pc`).
#[derive(Debug, Default, PartialEq)]
pub struct PcStatus {
    pub pc: String,
    /// "CPU 12 %  ·  RAM 40 %  ·  GPU 45 °C"
    pub load: String,
    /// "Spotify: Song — Artist", empty when nothing plays.
    pub playing: String,
    pub protocols: Vec<String>,
}

pub fn parse_pc(body: &str) -> Result<PcStatus, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("bad answer: {e}"))?;
    let mut load = Vec::new();
    for (name, key, unit) in [("CPU", "cpu", " %"), ("RAM", "ram", " %"), ("GPU", "gpu_temp", " °C")] {
        if let Some(n) = v[key].as_f64() {
            load.push(format!("{name} {}{unit}", n.round()));
        }
    }
    let p = &v["playing"];
    let playing = match (p["title"].as_str().unwrap_or(""), p["artist"].as_str().unwrap_or(""), p["app"].as_str().unwrap_or("")) {
        ("", _, _) => String::new(),
        (t, a, app) => {
            let who = if a.is_empty() { String::new() } else { format!(" — {a}") };
            let paused = if p["playing"].as_bool() == Some(false) { " (paused)" } else { "" };
            format!("{}{t}{who}{paused}", if app.is_empty() { String::new() } else { format!("{app}: ") })
        }
    };
    let protocols = v["protocols"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
    Ok(PcStatus { pc: v["pc"].as_str().unwrap_or("").to_string(), load: load.join("  ·  "), playing, protocols })
}

impl Client {
    pub fn new(p: &Pairing) -> Result<Client, String> {
        if p.base.is_empty() || p.key.is_empty() {
            return Err("Not paired.".into());
        }
        let mut b = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).user_agent("JAI-iPhone/1");
        if !p.fp.is_empty() {
            let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Pinned::new(&p.fp)))
                .with_no_client_auth();
            b = b.tls_config(Arc::new(cfg));
        }
        Ok(Client { agent: b.build(), base: p.base.clone(), key: p.key.clone() })
    }

    fn req(&self, method: &str, path: &str, secs: u64) -> ureq::Request {
        self.agent.request(method, &format!("{}{path}", self.base)).set("X-JAI-Key", &self.key).timeout(Duration::from_secs(secs))
    }

    fn text(r: ureq::Response) -> Result<String, String> {
        let mut s = String::new();
        r.into_reader().take(40_000_000).read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s)
    }

    fn post_json(&self, path: &str, v: &Value, secs: u64) -> Result<String, String> {
        let r = self.req("POST", path, secs).set("Content-Type", "application/json").send_string(&v.to_string()).map_err(explain)?;
        Self::text(r)
    }

    /// The PC's J.A.I. version and its name.
    pub fn hello(&self, info: &Value) -> Result<(String, String), String> {
        let t = self.post_json("/api/phone/hello", info, 15)?;
        let v: Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
        let version = v["version"].as_str().map(str::to_string).ok_or("That is not a J.A.I. PC.")?;
        Ok((version, v["pc"].as_str().unwrap_or("").to_string()))
    }

    pub fn pc_status(&self) -> Result<PcStatus, String> {
        let r = self.req("GET", "/api/phone/pc", 15).call().map_err(explain)?;
        parse_pc(&Self::text(r)?)
    }

    /// A key of the PC remote (`{"action": "play_pause"}`, `{"action": "open", "app": "Spotify"}`):
    /// what the PC says it did.
    pub fn pc_control(&self, order: &Value) -> Result<String, String> {
        let v: Value = serde_json::from_str(&self.post_json("/api/pc/control", order, 30)?).map_err(|e| e.to_string())?;
        Ok(v["message"].as_str().unwrap_or("Done.").to_string())
    }

    pub fn events(&self, since: i64, wait: u32) -> Result<Events, String> {
        let r = self.req("GET", &format!("/api/phone/events?since={since}&wait={}", wait.min(25)), wait as u64 + 15).call().map_err(explain)?;
        parse_events(&Self::text(r)?)
    }

    pub fn ack(&self, id: i64, ok: bool, detail: &str) -> Result<(), String> {
        self.post_json("/api/phone/ack", &json!({"id": id, "ok": ok, "detail": detail}), 15).map(|_| ())
    }

    /// One utterance: raw 16 kHz mono i16 little-endian.
    pub fn voice(&self, pcm: &[u8]) -> Result<Reply, String> {
        let r = self.req("POST", "/api/voice?audio=1", 180).set("Content-Type", "application/octet-stream").send_bytes(pcm).map_err(explain)?;
        parse_reply(&Self::text(r)?)
    }

    pub fn chat(&self, text: &str) -> Result<Reply, String> {
        parse_reply(&self.post_json("/api/chat", &json!({"text": text, "audio": true}), 180)?)
    }

    pub fn tts(&self, text: &str) -> Result<Vec<u8>, String> {
        let r = self.req("POST", "/api/tts", 60).set("Content-Type", "application/json").send_string(&json!({"text": text}).to_string()).map_err(explain)?;
        let mut v = Vec::new();
        r.into_reader().take(40_000_000).read_to_end(&mut v).map_err(|e| e.to_string())?;
        wav::parse(&v)?;
        Ok(v)
    }

    pub fn location(&self, sample: &Value) -> Result<(), String> {
        self.post_json("/api/location", sample, 15).map(|_| ())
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

    #[test]
    fn replies_with_and_without_audio() {
        let w = wav::make(24_000, &[0, 1, 2, 3]);
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &w);
        let r = parse_reply(&format!(r#"{{"heard":"Licht an","reply":"Erledigt.","wav":"{b64}"}}"#)).unwrap();
        assert_eq!((r.heard.as_str(), r.reply.as_str()), ("Licht an", "Erledigt."));
        assert_eq!(r.wav.as_deref(), Some(w.as_slice()));
        // Garbage audio is dropped, the words stay.
        let r = parse_reply(r#"{"reply":"Ja.","wav":"AAAA"}"#).unwrap();
        assert!(r.wav.is_none() && r.reply == "Ja.");
        assert_eq!(parse_reply(r#"{"error":"too short"}"#).unwrap().error, "too short");
        assert!(parse_reply("<html>").is_err());
    }

    #[test]
    fn the_pcs_state_for_the_remote() {
        let s = parse_pc(r#"{"pc":"DESKTOP-1","cpu":12.4,"ram":40,"gpu_temp":45.0,"playing":{"title":"Song","artist":"Band","app":"Spotify","playing":true},"protocols":["Night","Focus"]}"#).unwrap();
        assert_eq!(s, PcStatus { pc: "DESKTOP-1".into(), load: "CPU 12 %  ·  RAM 40 %  ·  GPU 45 °C".into(), playing: "Spotify: Song — Band".into(), protocols: vec!["Night".into(), "Focus".into()] });
        let s = parse_pc(r#"{"pc":"pc","cpu":3,"ram":20,"gpu_temp":null,"playing":{"title":"Talk","artist":"","app":"","playing":false},"protocols":[]}"#).unwrap();
        assert_eq!((s.load.as_str(), s.playing.as_str()), ("CPU 3 %  ·  RAM 20 %", "Talk (paused)"));
        assert_eq!(parse_pc(r#"{"playing":null}"#).unwrap(), PcStatus::default());
        assert!(parse_pc("<html>").is_err());
    }

    #[test]
    fn a_client_needs_a_pairing() {
        assert!(Client::new(&Pairing::default()).is_err());
        let p = Pairing { base: "https://192.168.1.20:8443".into(), key: "k".into(), fp: "ab".repeat(32) };
        assert!(Client::new(&p).is_ok());
        assert!(Client::new(&Pairing { fp: String::new(), ..p }).is_ok());
    }
}
