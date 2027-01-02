//! The mobile web satellite: `https://<pc-ip>:8443/satellite` on Sir's phone or iPad
//! (open it from the QR code in Quick Connections). A small Stark HUD page that streams the
//! phone's live GPS (`navigator.geolocation.watchPosition`, high accuracy) to JAI, lets Sir
//! type or speak to him, reads his answers aloud on the phone and shows what JAI "teleports"
//! there.
//!
//! The server is a minimal HTTP/1.1 listener on tokio. Browsers only grant geolocation to secure
//! pages, so it speaks HTTPS with a self-signed ECDSA P-256 certificate generated here with `ring`
//! (kept in `satellite_cert.der` / `satellite_key.p8`, renewed when the PC's address changes).
//! Sir logs in there with his own account, once per phone (Sir, 2026-12-30: "only with my account you should be able to
//! controll my PC", "you only need to log in the first time"): the browser keeps the key in a cookie that no script reads
//! (`COOKIE`, `accounts::log_in_page`), and no link opens anything by itself. The iPhone app alone carries the pairing key
//! (`X-JAI-Key`) from its own code in the pairing window.
//!
//! Endpoints: `GET /satellite`, `POST /api/location`, `POST /api/chat`, `GET /api/state`, `GET /api/view` (a view of his, drawn for the phone),
//! `POST /api/whatsapp/incoming` (bridge webhooks), `GET /satellite/cert.der`.

use crate::accounts::Caller;
use crate::app::Jai;
use crate::config::ConfigStore;
use crate::location_engine::PhoneSample;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{debug, info, warn};

const PAGE: &str = include_str!("../assets/satellite.html");

/// One of his pages for a phone or a TV. (`JAI_PAGES=<folder>`: as it lies there, to try a change on the real screen
/// without a new build.)
pub(crate) fn page_of(name: &str, built_in: &'static str) -> std::borrow::Cow<'static, str> {
    let tried = std::env::var("JAI_PAGES").ok().and_then(|at| std::fs::read_to_string(std::path::Path::new(&at).join(name)).ok());
    tried.map_or(built_in.into(), Into::into)
}
const CERT_FILE: &str = "satellite_cert.der";
const KEY_FILE: &str = "satellite_key.p8";
const SAN_FILE: &str = "satellite_cert.json";
const MAX_HEADER: usize = 16 * 1024;
const MAX_BODY: usize = 256 * 1024;
/// A guest's picture: his phone has made it smaller already.
const MAX_PARTY: usize = 8 * 1024 * 1024;
/// Air-Drop files and scanned pages (base64 of a phone photo or a document).
const MAX_UPLOAD: usize = 48 * 1024 * 1024;

/// This PC's own address on the way to `there` ("192.168.1.50:8001"): with a VPN it has several.
pub fn address_towards(there: &str) -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(there).ok()?;
    socket.local_addr().ok().map(|own| own.ip())
}

/// The PC's address on the local network (the route to the internet; no packet is sent).
/// Looked up at most once a minute (the hub shows it every frame).
pub fn lan_ip() -> IpAddr {
    static CACHE: std::sync::Mutex<Option<(IpAddr, std::time::Instant)>> = std::sync::Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((ip, at)) = *cache {
        if at.elapsed() < Duration::from_secs(60) {
            return ip;
        }
    }
    let ip = address_towards("8.8.8.8:80").unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    *cache = Some((ip, std::time::Instant::now()));
    ip
}

/// What the QR code encodes: where the page is, and nothing that would let anybody in.
pub fn pairing_url(config: &ConfigStore) -> String {
    let s = config.read(|c| c.satellite.clone());
    format!("{}://{}:{}/satellite", if s.https { "https" } else { "http" }, lan_ip(), s.port)
}

/// The SHA-256 (hex) of this PC's own certificate, when it serves HTTPS.
fn cert_fp(https: bool) -> Option<String> {
    https.then(|| std::fs::read(CERT_FILE).ok()).flatten().map(|der| ring::digest::digest(&ring::digest::SHA256, &der).as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

/// Where the app on his phone finds this PC: at home by this PC's own certificate and no other, elsewhere by the worldwide
/// address. It lets nobody in: he logs in on the page.
fn places(config: &ConfigStore) -> [(&'static str, String); 3] {
    let s = config.read(|c| c.satellite.clone());
    let print = cert_fp(s.https).unwrap_or_default();
    let home = if print.is_empty() { String::new() } else { format!("https://{}:{}", lan_ip(), s.port) };
    let world = crate::worldwide_tunnel::snapshot().public_url.map(|url| url.trim_end_matches('/').to_string()).unwrap_or_default();
    [("home", home), ("print", print), ("world", world)]
}

/// What the app is told of this PC when it is put on a phone: where it is, and which phone that is.
pub fn for_phone(config: &ConfigStore, id: &str) -> Value {
    let mut all: serde_json::Map<String, Value> = places(config).into_iter().map(|(name, at)| (name.to_string(), json!(at))).collect();
    all.insert("id".into(), json!(id));
    Value::Object(all)
}

/// The app's link to this PC (`ios/src/pair.rs`): `jai://pair?home=…&print=…&world=…`.
pub fn iphone_link(config: &ConfigStore) -> String {
    let parts: Vec<String> = places(config).iter().filter(|(_, at)| !at.is_empty()).map(|(name, at)| format!("{name}={}", urlencoding::encode(at))).collect();
    format!("jai://pair?{}", parts.join("&"))
}

/// A key of the phone app's PC remote as his own tool's call (music, volume, "open"); None for
/// the remote PC tool's (lock, sleep, wake, protocol).
fn pc_key(body: &Value) -> Option<(&'static str, Value)> {
    match body["action"].as_str()? {
        a @ ("play_pause" | "next_track" | "prev_track" | "volume_up" | "volume_down" | "mute" | "unmute") => Some(("media_and_volume_control", json!({ "action": a }))),
        "set_volume" => Some(("media_and_volume_control", json!({ "action": "set_volume", "level": body["level"].as_f64()?.clamp(0.0, 100.0).round() as i64 }))),
        "open" => Some(("open_application", json!({ "app_name": body["app"].as_str().map(str::trim).filter(|a| !a.is_empty())? }))),
        _ => None,
    }
}

/// The QR code of a URL as (side length, dark modules row by row).
pub fn qr_matrix(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let width = code.width();
    let modules = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Some((width, modules))
}

// ------------------------------------------------------------- self-signed TLS cert ----

pub(crate) mod cert {
    use ring::rand::{SecureRandom, SystemRandom};
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
    use std::net::IpAddr;

    fn len(n: usize) -> Vec<u8> {
        if n < 0x80 {
            vec![n as u8]
        } else {
            let bytes: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
            let mut out = vec![0x80 | bytes.len() as u8];
            out.extend(bytes);
            out
        }
    }

    pub(crate) fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        out.extend(len(content.len()));
        out.extend_from_slice(content);
        out
    }

    pub(crate) fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
        tlv(0x30, &parts.concat())
    }

    const ECDSA_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];
    const EC_PUBLIC_KEY: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
    const PRIME256V1: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];
    pub(crate) const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
    const ORGANIZATION: &[u8] = &[0x55, 0x04, 0x0A];
    pub(crate) const SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1D, 0x11];
    const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1D, 0x13];
    const KEY_USAGE: &[u8] = &[0x55, 0x1D, 0x0F];
    const EXT_KEY_USAGE: &[u8] = &[0x55, 0x1D, 0x25];
    const SERVER_AUTH: &[u8] = &[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01];

    fn name() -> Vec<u8> {
        let rdn = |oid: &[u8], value: &str| tlv(0x31, &seq(&[tlv(0x06, oid), tlv(0x0C, value.as_bytes())]));
        seq(&[rdn(ORGANIZATION, "Stark Industries"), rdn(COMMON_NAME, "J.A.I. Satellite")])
    }

    fn utc_time(t: chrono::DateTime<chrono::Utc>) -> Vec<u8> {
        tlv(0x17, t.format("%y%m%d%H%M%SZ").to_string().as_bytes())
    }

    fn extension(oid: &[u8], critical: bool, value: Vec<u8>) -> Vec<u8> {
        let mut parts = vec![tlv(0x06, oid)];
        if critical {
            parts.push(vec![0x01, 0x01, 0xFF]);
        }
        parts.push(tlv(0x04, &value));
        seq(&parts)
    }

    /// (certificate DER, PKCS#8 private key) for these addresses (plus localhost).
    pub fn generate(ips: &[IpAddr], hostnames: &[String]) -> Result<(Vec<u8>, Vec<u8>), String> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).map_err(|_| "key generation failed")?;
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).map_err(|_| "key parsing failed")?;
        let mut serial = [0u8; 16];
        rng.fill(&mut serial).map_err(|_| "no randomness")?;
        serial[0] = (serial[0] & 0x7F) | 0x01;
        let now = chrono::Utc::now();
        let sig_alg = seq(&[tlv(0x06, ECDSA_SHA256)]);
        let mut public = vec![0x00];
        public.extend_from_slice(key.public_key().as_ref());
        let spki = seq(&[seq(&[tlv(0x06, EC_PUBLIC_KEY), tlv(0x06, PRIME256V1)]), tlv(0x03, &public)]);
        let mut alt: Vec<Vec<u8>> = vec![tlv(0x82, b"localhost")];
        for h in hostnames.iter().filter(|h| !h.is_empty()) {
            alt.push(tlv(0x82, h.as_bytes()));
        }
        for ip in ips {
            match ip {
                IpAddr::V4(v4) => alt.push(tlv(0x87, &v4.octets())),
                IpAddr::V6(v6) => alt.push(tlv(0x87, &v6.octets())),
            }
        }
        alt.push(tlv(0x87, &[127, 0, 0, 1]));
        let extensions = tlv(
            0xA3,
            &seq(&[
                extension(SUBJECT_ALT_NAME, false, seq(&alt)),
                extension(BASIC_CONSTRAINTS, true, seq(&[])),
                extension(KEY_USAGE, true, vec![0x03, 0x02, 0x07, 0x80]),
                extension(EXT_KEY_USAGE, false, seq(&[tlv(0x06, SERVER_AUTH)])),
            ]),
        );
        let tbs = seq(&[
            vec![0xA0, 0x03, 0x02, 0x01, 0x02],
            tlv(0x02, &serial),
            sig_alg.clone(),
            name(),
            seq(&[utc_time(now - chrono::Duration::days(1)), utc_time(now + chrono::Duration::days(397))]),
            name(),
            spki,
            extensions,
        ]);
        let signature = key.sign(&rng, &tbs).map_err(|_| "signing failed")?;
        let mut sig_bits = vec![0x00];
        sig_bits.extend_from_slice(signature.as_ref());
        let cert = seq(&[tbs, sig_alg, tlv(0x03, &sig_bits)]);
        Ok((cert, pkcs8.as_ref().to_vec()))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn certificate_is_well_formed_der() {
            let (cert, key) = super::generate(&["192.168.1.20".parse().unwrap()], &[]).unwrap();
            assert_eq!(cert[0], 0x30);
            assert!(cert.len() > 300 && key.len() > 100);
            // rustls accepts the pair.
            let config = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(crate::ws_client::provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![rustls::pki_types::CertificateDer::from(cert)],
                    rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(key)),
                );
            assert!(config.is_ok(), "{:?}", config.err());
        }
    }
}

/// The certificate and key for this PC's current addresses (renewed when they change).
fn tls_material() -> Result<(Vec<u8>, Vec<u8>), String> {
    let ip = lan_ip();
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default().to_lowercase();
    let want = json!({ "ip": ip.to_string(), "host": host });
    let stored = std::fs::read_to_string(SAN_FILE).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    if stored.as_ref() == Some(&want) {
        if let (Ok(c), Ok(k)) = (std::fs::read(CERT_FILE), std::fs::read(KEY_FILE)) {
            return Ok((c, k));
        }
    }
    let hosts = if host.is_empty() { Vec::new() } else { vec![host.clone(), format!("{host}.local")] };
    let (c, k) = cert::generate(&[ip], &hosts)?;
    let _ = std::fs::write(CERT_FILE, &c);
    let _ = std::fs::write(KEY_FILE, &k);
    let _ = std::fs::write(SAN_FILE, want.to_string());
    info!("[SATELLITE] New self-signed certificate for {ip}");
    Ok((c, k))
}

fn acceptor() -> Result<tokio_rustls::TlsAcceptor, String> {
    let (cert, key) = tls_material()?;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(crate::ws_client::provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(cert)],
            rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(key)),
        )
        .map_err(|e| e.to_string())?;
    Ok(tokio_rustls::TlsAcceptor::from(Arc::new(config)))
}

// --------------------------------------------------------------- his page on the TV ----

/// One request of the TV's page (`tv`), in the clear: a TV's browser warns of a certificate like this PC's. The key of
/// this one evening opens it, and all it can do is listen: no order comes in this way. The TV's own player (`tv_player`)
/// has a key of its own.
async fn handle_tv(mut stream: tokio::net::TcpStream, app: Jai, peer: SocketAddr) {
    let Ok(Ok(req)) = tokio::time::timeout(Duration::from_secs(10), read_request(&mut stream, |req| crate::tv::holds(req.key()) || crate::tv_player::holds(req.key()))).await else { return };
    // (The TV's own player asks for the music, and gets nothing else for its key.)
    if crate::tv_player::holds(req.key()) {
        return crate::tv_player::serve(stream, &req.method, req.key(), req.header("Range")).await;
    }
    if !crate::tv::holds(req.key()) {
        if let Some(door) = Some(peer.ip()).filter(|_| req.path == "/tv" && req.method == "GET").and_then(|from| crate::tv::door(from, req.param("pass"))) {
            return respond_with(&mut stream, "200 OK", "text/html; charset=utf-8", door.as_bytes(), IN_HIS_APP).await;
        }
        if let ("POST", "/tv/come") = (req.method.as_str(), req.path.as_str()) {
            if let Some(key) = crate::tv::called(peer.ip(), req.json()["pass"].as_str().unwrap_or("")) {
                return respond_json(&mut stream, "200 OK", &json!({ "k": key })).await;
            }
        }
        respond_json(&mut stream, "403 Forbidden", &json!({ "error": "This page is closed." })).await;
        return;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/tv") => respond_with(&mut stream, "200 OK", "text/html; charset=utf-8", crate::tv::page().as_bytes(), IN_HIS_APP).await,
        // (What Sir writes or dictates there with its remote: from the TV itself alone.)
        ("POST", "/tv/ask") if crate::tv::is_his(peer.ip()) => {
            let said = req.json()["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect::<String>();
            if said.is_empty() {
                return respond_json(&mut stream, "400 Bad Request", &json!({ "error": "text required" })).await;
            }
            info!("[TV] Said there: {said}");
            respond_json(&mut stream, "200 OK", &chat(&app, &said, false).await).await;
        }
        ("GET", "/tv/voice") => match req.param("n").and_then(|n| n.parse().ok()).and_then(crate::tv::clause) {
            Some(wav) => respond(&mut stream, "200 OK", "audio/wav", &wav).await,
            None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "gone" })).await,
        },
        // (What he counts down to New Year with; and what the PC's clock says, for the page to go by.)
        ("GET", "/tv/count") => {
            let clock = || chrono::Utc::now().timestamp_millis();
            let asked = clock();
            let wav = crate::fireworks::piece(req.param("n").and_then(|n| n.parse().ok()).unwrap_or(usize::MAX)).await;
            let status = if wav.is_some() { "200 OK" } else { "404 Not Found" };
            // (The middle of the time it took: the page reckons from the middle of its own.)
            respond_with(&mut stream, status, "audio/wav", &wav.unwrap_or_default(), &format!("X-At: {}\r\n", (asked + clock()) / 2)).await
        }
        ("POST", "/tv/ready") => {
            let orders = crate::tv::page_says(&req.json());
            let tools = app.tools().clone();
            tokio::spawn(async move {
                for order in &orders {
                    tools.execute(crate::tv::TOOL, order).await;
                }
            });
            respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
        }
        ("GET", "/tv/events") => tv_events(stream, app, req.param("wide").and_then(|wide| wide.parse().ok()).unwrap_or(1920.0)).await,
        ("GET", "/tv/film") => crate::tv_show::film(stream, req.param("n").unwrap_or(""), req.param("from").and_then(|from| from.parse().ok()).unwrap_or(0.0), false).await,
        ("GET", "/tv/plain") => crate::tv_show::film(stream, req.param("n").unwrap_or(""), 0.0, true).await,
        ("GET", "/tv/quick") => crate::tv_show::quick(stream, req.param("n").unwrap_or("")).await,
        ("GET", "/tv/picture") => match crate::tv_show::picture(req.param("n").and_then(|n| n.parse().ok()).unwrap_or(0)).await {
            Some(jpeg) => respond(&mut stream, "200 OK", "image/jpeg", &jpeg).await,
            None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no such picture" })).await,
        },
        ("GET", "/tv/cover") => match crate::music::cover_now().await {
            Some(picture) => respond(&mut stream, "200 OK", "image/jpeg", &picture).await,
            None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no cover" })).await,
        },
        ("GET", "/tv/guest") => match req.param("n").and_then(|n| n.parse().ok()).and_then(crate::party_guests::picture_file) {
            Some(jpeg) => respond(&mut stream, "200 OK", "image/jpeg", &jpeg).await,
            None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no such picture" })).await,
        },
        ("GET", "/tv/core.wasm") => respond(&mut stream, "200 OK", "application/wasm", CORE).await,
        ("GET", "/tv/figures") => respond(&mut stream, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Oxanium-Light.ttf")).await,
        ("GET", "/tv/labels") => respond(&mut stream, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Michroma-Regular.ttf")).await,
        ("GET", "/tv/body") => respond(&mut stream, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Barlow-Medium.ttf")).await,
        _ => respond_json(&mut stream, "404 Not Found", &json!({ "error": "unknown" })).await,
    }
}

/// What a guest's phone asks (`party_guests`): the page, what plays, and the three things a guest may do.
async fn handle_party<S: AsyncWrite + Unpin>(stream: &mut S, app: &Jai, req: &Request, peer: SocketAddr) {
    use crate::party_guests as party;
    let open = party::holds(req.key());
    let (body, from) = (req.json(), req.from(peer));
    let of = |name: &str| body[name].as_str().unwrap_or("").to_string();
    let answer = match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/party/labels") => return respond(stream, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Michroma-Regular.ttf")).await,
        ("GET", "/party/body") => return respond(stream, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Barlow-Medium.ttf")).await,
        ("GET", "/party") => {
            let page = page_of("party.html", include_str!("../assets/party.html")).replace("\"__JAI_OPEN__\"", if open { "true" } else { "false" });
            let page = page.replace("\"__JAI_THEME__\"", &script_value(&theme_colours(&crate::holo_theme::current())));
            return respond(stream, "200 OK", "text/html; charset=utf-8", page.as_bytes()).await;
        }
        _ if !open => Err("closed"),
        ("GET", "/party/now") => Ok(party::now().await),
        ("POST", "/party/songs") => party::songs(&of("text")).await,
        ("POST", "/party/song") => party::wish(app.tools(), &from, &of("name"), &of("text"), body["n"].as_u64()).await.map(|song| json!({ "song": song })),
        ("POST", "/party/quiz") => crate::party_quiz::phone(&of("id"), &party::named(&of("name")), &body),
        ("POST", "/party/line") => party::line(&from, &of("name"), &of("text")).map(|()| json!({})),
        ("POST", "/party/picture") => {
            let (name, file) = (req.param("name").unwrap_or("").to_string(), req.body.clone());
            tokio::task::spawn_blocking(move || party::picture(&from, &name, &file)).await.unwrap_or(Err("picture")).map(|()| json!({}))
        }
        _ => Err("unknown"),
    };
    match answer {
        Ok(answer) => respond_json(stream, "200 OK", &answer).await,
        Err(why) => respond_json(stream, if why == "closed" { "403 Forbidden" } else { "400 Bad Request" }, &json!({ "error": why })).await,
    }
}

/// What the TV's page hears of him as it happens: his colours, how he is, each piece of his voice, and the widgets it can
/// not draw by itself as pictures, for a page `wide` pixels wide.
async fn tv_events(mut stream: tokio::net::TcpStream, app: Jai, wide: f32) {
    use tokio::sync::broadcast::error::RecvError;
    let Some(mut news) = crate::tv::join() else { return };
    let mut line = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\ndata: {}\n\ndata: {}\n\ndata: {}\n\n", json!({ "at": chrono::Utc::now().timestamp_millis() }), crate::tv_show::now(), crate::party_guests::code());
    let (mut told, mut quiet) = (serde_json::Map::new(), 0);
    let (mut drawn, mut moves) = (crate::widget_picture::Sent::default(), false);
    loop {
        if !crate::tv::page_lives() || !line.is_empty() && (stream.write_all(line.as_bytes()).await.is_err() || stream.flush().await.is_err()) {
            return;
        }
        line = tokio::select! {
            said = news.0.recv() => match said {
                Ok(said) => format!("data: {said}\n\n"),
                Err(RecvError::Lagged(_)) => String::new(),
                Err(RecvError::Closed) => return,
            },
            _ = tokio::time::sleep(Duration::from_millis(match told.is_empty() { true => 0, _ if moves => 100, _ => 200 })) => {
                quiet += 1;
                // (While something else fills the screen, the page hides him and them: what nobody sees waits.)
                let behind = matches!(crate::tv_show::now()["show"]["kind"].as_str(), Some("film" | "pictures" | "sign" | "count" | "clock" | "fireworks"));
                let mut news = core_now(&app);
                news.insert("quick".to_string(), json!(crate::tv_show::steered()));
                news.insert("tiles".to_string(), crate::tiles::on_tv());
                news.retain(|part, _| !(behind && matches!(part.as_str(), "mind" | "tiles")));
                news.retain(|part, now| told.get(part) != Some(&*now));
                told.extend(news.clone());
                let pictures;
                (pictures, moves) = if behind { (serde_json::Map::new(), false) } else { drawn.news(wide).await };
                if !pictures.is_empty() {
                    news.insert("drawn".to_string(), Value::Object(pictures));
                }
                if !news.is_empty() {
                    format!("data: {}\n\n", Value::Object(news))
                } else if quiet % 15 == 0 {
                    // (A page that is gone is noticed by what can't be sent to it.)
                    ":\n\n".to_string()
                } else {
                    String::new()
                }
            }
        };
    }
}

/// What a page draws his core from, as the HUD does: his colours, which core, how he is, and how hard each layer of his
/// mind works (0-10).
fn core_now(app: &Jai) -> serde_json::Map<String, Value> {
    let parts = [
        ("colours", theme_colours(&crate::holo::theme())),
        ("complex", json!(app.config().read(|c| c.interface.core_style == "complex"))),
        ("state", json!(app.hud_state().state)),
        ("mind", json!(crate::mind_activity::layers(std::time::Instant::now()).map(|l| (l * 10.0).round() as u8))),
    ];
    parts.into_iter().map(|(part, now)| (part.to_string(), now)).collect()
}

/// His core for a browser: the HUD's own drawing (`web/`), and what hands it to the graphics card.
const CORE: &[u8] = include_bytes!("../assets/core.wasm");
/// `page` with that script in it.
pub(crate) fn with_core(page: &str) -> String {
    page.replace("/*core.js*/", &page_of("core.js", include_str!("../assets/core.js")))
}

// --------------------------------------------------------------------- the server ----

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn param(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// The key it carries: an account's, or that of the iPhone app.
    fn key(&self) -> &str {
        self.header("X-JAI-Key").or_else(|| self.param("token")).or_else(|| self.param("k")).unwrap_or_else(|| self.cookie())
    }

    /// The key a browser keeps since somebody logged in on it (`logged_in`), where this page itself asks and no other site's.
    fn cookie(&self) -> &str {
        if self.header("Sec-Fetch-Site").is_some_and(|from| !matches!(from, "same-origin" | "none")) {
            return "";
        }
        let kept = self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")).flat_map(|(_, all)| all.split(';'));
        kept.filter_map(|one| one.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map_or("", |(_, key)| key)
    }

    /// Where it really came from: behind the tunnel (the loopback origin) the address the tunnel
    /// names, else the peer's own.
    fn from(&self, peer: SocketAddr) -> String {
        if !peer.ip().is_loopback() {
            return peer.ip().to_string();
        }
        // (Only Cloudflare writes its header itself; through any other tunnel whoever asks could make one up.)
        let cloudflare = matches!(crate::worldwide_tunnel::snapshot().provider.as_str(), "cloudflare" | "");
        let named = self.header("CF-Connecting-IP").filter(|_| cloudflare);
        named.or_else(|| self.header("X-Forwarded-For").and_then(|v| v.split(',').next())).map(str::trim).filter(|v| !v.is_empty()).unwrap_or("tunnel").to_string()
    }

    /// Whether it came through the tunnel, and not from a device of his own tailnet. (Tailscale alone writes that address
    /// itself: through any other tunnel whoever asks could name one.)
    fn outside(&self, peer: SocketAddr) -> bool {
        let tailscale = || crate::worldwide_tunnel::snapshot().provider == "tailscale";
        peer.ip().is_loopback() && !(self.from(peer).parse().is_ok_and(crate::worldwide_tunnel::tailnet_ip) && tailscale())
    }
}

/// Where a browser keeps the key of whoever logged in on it.
const COOKIE: &str = "__Host-jai";

/// The line that has a browser keep that key for over a year (none: it forgets it): read by no script, sent over HTTPS
/// alone and along with no other site's page.
fn logged_in(key: &str) -> String {
    format!("Set-Cookie: {COOKIE}={key}; Path=/; Max-Age={}; Secure; HttpOnly; SameSite=Strict\r\n", if key.is_empty() { 0 } else { 34_560_000 })
}

/// Who asks: Sir (a phone he logged in on, or his iPhone app by its pairing key), an account (its key), or no one yet
/// (the page logs in).
fn caller(req: &Request, token: &str, db: &str) -> Option<Caller> {
    if crate::accounts::sirs(db, req.cookie()).is_some() || same_token(req.header("X-JAI-Key").unwrap_or(""), token) {
        return Some(Caller::Sir);
    }
    crate::accounts::session(db, req.key()).map(Caller::Guest)
}

/// What anyone may ask without a key: the page (it logs in), its files and themes, logging in
/// and asking for an account (small bodies only). The TV's page too: `handle_tv` says who gets it.
fn public(method: &str, path: &str, length: usize) -> bool {
    match method {
        "GET" => length == 0 && (path == "/" || path.starts_with(STATIC) || matches!(path, "/satellite" | "/satellite/" | "/satellite/manifest.webmanifest" | "/api/themes" | "/install" | "/tv" | "/tv/ear" | "/party" | "/party/labels" | "/party/body")),
        "POST" => length <= 4096 && matches!(path, "/api/login" | "/api/signup" | "/api/signup/finish" | "/api/admin/login" | "/tv/come" | "/tv/ear"),
        _ => false,
    }
}

/// `known`: whether it comes from Sir or an account.
async fn read_request<S: AsyncRead + Unpin>(stream: &mut S, known: impl Fn(&Request) -> bool) -> Result<Request, String> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("connection closed".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if pos > MAX_HEADER { return Err("headers too large".into()); }
            break pos;
        }
        if buf.len() > MAX_HEADER {
            return Err("headers too large".into());
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_uppercase();
    let target = first.next().unwrap_or("/").to_string();
    if !target.starts_with('/') || target.starts_with("//") || !matches!(first.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
        return Err("invalid request target or HTTP version".into());
    }
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect();
    if headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding")) {
        return Err("Transfer-Encoding is not supported".into());
    }
    let lengths: Vec<_> = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("content-length")).collect();
    if lengths.len() > 1 { return Err("duplicate Content-Length".into()); }
    let length = match lengths.first() {
        Some((_, value)) => value.parse::<usize>().map_err(|_| "invalid Content-Length")?,
        None => 0,
    };
    let upload = target.starts_with("/api/airdrop") || target.starts_with("/api/scan") || target.starts_with("/api/voice") || target.starts_with("/api/chat") || target.starts_with("/api/phone/journal");
    if length > if target.starts_with("/party/picture") { MAX_PARTY } else if upload { MAX_UPLOAD } else { MAX_BODY } {
        return Err("body too large".into());
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q),
        None => (target.clone(), ""),
    };
    let query = query
        .split('&')
        .filter_map(|kv| kv.split_once('=').or(Some((kv, ""))).filter(|(k, _)| !k.is_empty()))
        .map(|(k, v)| (k.to_string(), urlencoding::decode(&v.replace('+', " ")).map(|s| s.to_string()).unwrap_or_default()))
        .collect();
    let mut request = Request { method, path, query, headers, body: Vec::new() };
    if !public(&request.method, &request.path, length) && !known(&request) {
        return Err("pairing key required".into());
    }
    // Authenticate before allocating or receiving a potentially large photo/file upload.
    request.body = buf[header_end + 4..].to_vec();
    while request.body.len() < length {
        let n = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if n == 0 { return Err("incomplete request body".into()); }
        request.body.extend_from_slice(&chunk[..n]);
    }
    request.body.truncate(length);
    Ok(request)
}

async fn respond<S: AsyncWrite + Unpin>(stream: &mut S, status: &str, content_type: &str, body: &[u8]) {
    respond_with(stream, status, content_type, body, "").await;
}

/// Of a page that may stand in a frame: that of his app on the TV (`tv_app`). It opens to nobody without its key.
const IN_HIS_APP: &str = "X-Framed: tv_app\r\n";

/// … with `more` lines in its head.
async fn respond_with<S: AsyncWrite + Unpin>(stream: &mut S, status: &str, content_type: &str, body: &[u8], more: &str) {
    // (His core and his letters are the same every time, and a megabyte: a phone keeps them.)
    let kept = if matches!(content_type, "application/wasm" | "font/ttf") { "private, max-age=604800" } else { "no-store" };
    let (alone, in_none) = if more == IN_HIS_APP { ("", "") } else { ("X-Frame-Options: DENY\r\n", "; frame-ancestors 'none'") };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: {kept}\r\nX-Content-Type-Options: nosniff\r\n{alone}Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; worker-src 'self' blob:; object-src 'none'; base-uri 'none'{in_none}\r\nReferrer-Policy: no-referrer\r\n{more}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.flush().await;
}

/// A file sent as it is read (a program, a model: up to a gigabyte and more), `from` a byte of it on.
async fn respond_file<S: AsyncWrite + Unpin>(stream: &mut S, path: &std::path::Path, from: u64) {
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return respond_json(stream, "404 Not Found", &json!({ "error": "no such file" })).await;
    };
    let size = file.metadata().await.map_or(0, |m| m.len()).saturating_sub(from);
    if from > 0 && tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::Start(from)).await.is_err() {
        return;
    }
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = tokio::io::copy(&mut file, stream).await;
    let _ = stream.flush().await;
}

async fn respond_json<S: AsyncWrite + Unpin>(stream: &mut S, status: &str, v: &Value) {
    respond(stream, status, "application/json; charset=utf-8", v.to_string().as_bytes()).await;
}

fn same_token(a: &str, b: &str) -> bool {
    !a.is_empty() && a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Sir typed (or spoke) on the phone: one turn, the reply comes back as text.
/// Where the page's own files are served from (fonts, icon): no pairing key needed.
const STATIC: &str = "/satellite/static/";
/// The report board's id in the phone's list of what is open.
use crate::gui::far::BOARD as REPORT_BOARD;

/// One of the page's own files: (content type, bytes).
fn static_asset(path: &str) -> Option<(&'static str, Vec<u8>)> {
    // (In his theme's colours, as his windows wear it.)
    let icon = |size: u32| Some(("image/png", crate::app_icon::encode_png(size, size, &crate::app_icon::drawn(size))));
    match path.strip_prefix(STATIC)? {
        // The HUD's own faces, by name: label, figure, head, body, mono.
        font if font.ends_with(".ttf") => crate::holo::face_file(font.trim_end_matches(".ttf")).map(|b| ("font/ttf", b.to_vec())),
        "core.wasm" => Some(("application/wasm", CORE.to_vec())),
        "icon.png" => icon(512),
        "icon-192.png" => icon(192),
        _ => None,
    }
}

/// What of his is open right now, for the phone: each view's id, title and first words, the screen it stands on (`on`),
/// and whether the phone can show it (`goes`).
fn board() -> Vec<Value> {
    let first_words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>();
    let mut items: Vec<Value> = Vec::new();
    if crate::hud_board::is_active() {
        items.push(json!({ "id": REPORT_BOARD, "title": crate::gui::far::name(REPORT_BOARD), "text": first_words(&crate::hud_board::live_context()), "on": crate::gui::far::screen_of(REPORT_BOARD), "goes": true }));
    }
    for (id, title) in crate::gui::far::views().into_iter().filter(|(id, _)| id != REPORT_BOARD) {
        let text = crate::hud_dock::block_content(&id).map(|t| first_words(&t)).unwrap_or_default();
        items.push(json!({ "id": id, "title": crate::gui::far::plain(&title), "text": text, "on": crate::gui::far::screen_of(&id), "goes": crate::gui::far::goes(&id) }));
    }
    items
}

/// His checklists (shopping, to-do), for the phone: each list's id, title and items.
fn lists(widgets: Vec<crate::widgets::DynamicWidgetSpec>) -> Vec<Value> {
    widgets
        .into_iter()
        .filter_map(|w| match w.kind {
            crate::widgets::WidgetKind::Checklist { items } => Some(json!({ "id": w.id, "title": w.title, "items": items })),
            _ => None,
        })
        .collect()
}

/// One turn. `audio`: asked for by the phone app, which plays the reply as a WAV (`wav`, base64,
/// his own voice) and whose orders act on the phone: the PC says nothing aloud then.
async fn chat(app: &Jai, text: &str, audio: bool) -> Value {
    // (Inside his app every order is one for the phone: there is nothing else.)
    let turn = (audio || crate::platform::inside()).then(crate::phone_link::There::app);
    crate::phone_self::as_of();
    let mut reply = chat_turn(app, text).await;
    drop(turn);
    // (Without a line he answers from what he read last, and says so.)
    if let Some(when) = crate::phone_self::as_of() {
        reply["reply"] = json!(format!("{} {when}", reply["reply"].as_str().unwrap_or("")).trim());
    }
    // (He is on the TV: Sir sits before it with the phone in his hand, and hears him from there.)
    if let Some(spoken) = reply["reply"].as_str().filter(|r| !r.is_empty() && crate::tv::on_stage()).map(str::to_string) {
        // (Where every answer is spoken, the turn itself has said this one.)
        if audio || app.tools().modality.get() != crate::modality::VoiceResponseMode::AlwaysSpeak {
            app.speak_standalone(&spoken, false, crate::modality::Trigger::Forced);
        }
        reply["tv"] = json!(true);
        return reply;
    }
    if let Some(spoken) = audio.then(|| reply["reply"].as_str().unwrap_or("").to_string()).filter(|r| !r.is_empty()) {
        if let Some(wav) = app.render_wav(spoken).await {
            reply["wav"] = json!(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, wav));
        }
    }
    reply
}

async fn on_the_tv(app: &Jai, id: &str) {
    let did = app.tools().execute(crate::tv::TOOL, &json!({ "action": "show", "what": "window", "view": id })).await;
    info!("[SATELLITE] {id} on the TV: {}", if did.success { "done" } else { "not possible" });
}

/// … for a page that shows his views itself (`"views": true`): what the order opens comes up there and on none of the PC's
/// screens, or, while he talks from the TV, on that. ("Show me …" fetches one that was open before, too.)
async fn chat_there(app: &Jai, text: &str, req: &Request) -> Value {
    use crate::gui::far::{self, Seat};
    // (The app says that the phone itself plays: where this PC does not, the music is the phone's.)
    let plays_there = (req.header("X-Phone-Plays").is_some() || req.param("plays").is_some()) && !crate::music::now_playing().await.is_some_and(|now| now.playing);
    let _music = plays_there.then(crate::phone_link::There::music);
    static AT_THE_PC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:on|at|to|onto) (?:my|the|this) (?:(?:first|second|third|other|left|right|main|upper|lower|top|middle|upright) )?(?:pc|computer|monitor|screen|desktop|laptop)\b|\b(?:monitor|screen) \d\b|\boff (?:my|the|this) (?:phone|iphone|mobile|ipad|tablet)\b|\b(?:am|auf dem|auf meinem|auf den|auf meinen|aufn|an den) (?:\w+en )?(?:pc|computer|rechner|monitor|bildschirm)\b"));
    static HERE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)[ ,]*\b(?:(?:on|to|onto) (?:my|the|this) (?:phone|iphone|handy|smartphone|ipad(?: pro| mini| air)?|tablet)|(?:aufs|ans|(?:auf|an) (?:mein|meinem|dem|das|diesem|dieses)) (?:handy|telefon|iphone|smartphone|ipad(?: pro| mini| air)?|tablet))\b"));
    static SHOWS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show|open|display|bring|put|pull up|let me see|zeige?|öffne)(?: (?:me|up|mir))? (?:(?:the|my|your|die|den|das|meine?|deine?) )?(?P<what>.+)$"));
    let audio = wants_audio(req);
    let (at, at_the_pc) = (req.json()["at"].as_str().map(str::to_string).or_else(|| req.param("at").map(str::to_string)).unwrap_or_default(), AT_THE_PC.is_match(&text.to_lowercase()));
    // (The app has a clock of its own: a timer set there is the phone's, unless he says "on the PC".)
    let _clock = (!at_the_pc && (req.header("X-Phone-Clock").is_some() || req.param("clock").is_some())).then(|| crate::phone_link::There::clock(&at));
    if !(req.json()["views"] == true || req.param("views").is_some()) || at_the_pc {
        let since = std::time::Instant::now();
        let reply = chat(app, text, audio).await;
        far::ordered(since);
        return reply;
    }
    // (He may name the other one of his pages: "on my iPad", said to the phone. What opens comes up there, if it is open.)
    let mine = |on: &str| at != "computer" && crate::phone_sound::is_pad(on) == crate::phone_sound::is_pad(&at);
    let other = HERE.find(text).map(|m| crate::phone_sound::meant(m.as_str())).filter(|on| !mine(on) && crate::phone_sound::page_open(on));
    // (What the phone's own orders read keeps its "on my phone".)
    let (here, said) = (HERE.is_match(text), crate::intents::normalize_phrase(text));
    let own = || crate::phone_windows::command(text).is_some() || crate::phone_sound::command(text).is_some() || crate::phone_link::command(text, false).is_some();
    let order = if here && SHOWS.is_match(&said) && !own() { HERE.replace(text, "") } else { text.into() };
    let (errand, since) = (far::Errand::order(), std::time::Instant::now());
    let mut reply = chat(app, &order, audio).await;
    far::ordered(since);
    let shows = SHOWS.captures(&crate::intents::normalize_phrase(&order)).map(|c| c["what"].to_string());
    let again = shows.as_deref().and_then(crate::phone_windows::stands);
    let seat = if crate::tv::on_stage() && !here { Seat::Tv } else { Seat::Phone };
    // (His board notices what opened only as it draws: hidden, or with the PC's screens off, that is seconds later. So the answer
    // waits for it only where he asked to see something (his notes and lists are words, and open none); what opened by any other
    // order is offered to the page behind it.)
    if shows.is_none() || far::call_of(&order).is_some_and(|(tool, _)| tool == "notebook") {
        let (app, at) = (app.clone(), if at.is_empty() { "phone".to_string() } else { at });
        tokio::spawn(async move {
            let Some(id) = errand.opened(seat, None).await else { return };
            if seat == Seat::Tv {
                on_the_tv(&app, &id).await;
            } else {
                app.tools().stark.push_to_satellite(&format!("OFFER|{id}|{}|{}", far::name(&id), other.unwrap_or(&at)));
            }
        });
        return reply;
    }
    if let Some(id) = errand.opened(seat, again.as_deref()).await {
        if seat == Seat::Tv {
            on_the_tv(app, &id).await;
        } else if let Some(on) = other {
            app.tools().stark.push_to_satellite(&format!("VIEW|{id}|{}|{on}", far::name(&id)));
        } else {
            // (`now`: he asked to see it. Else it waits for a tap.)
            reply["view"] = json!({ "id": id, "title": far::name(&id), "now": shows.is_some() });
        }
    } else if far::at_the_pc(since) {
        // (One of those that stay there: his cameras, what asks for a password.)
        reply["note"] = json!("It is on the PC's screen.");
    }
    reply
}

/// Whether a request asks for the reply as audio (`?audio=1` or `"audio": true`).
fn wants_audio(req: &Request) -> bool {
    req.param("audio").is_some_and(|a| matches!(a, "1" | "true")) || req.json()["audio"].as_bool() == Some(true)
}

async fn chat_turn(app: &Jai, text: &str) -> Value {
    // (While he interprets, what is said into the phone is for the other one.)
    if crate::interpreter::running() {
        return json!({ "reply": crate::interpreter::says(app.tools(), text, None).await });
    }
    // (Only his name: the order comes next.)
    if text == "JAI" {
        return json!({ "reply": "Yes, Sir?" });
    }
    match app.ask(text, Duration::from_secs(90)).await {
        Some((reply, did)) => json!({ "reply": reply, "did": did }),
        None => json!({ "reply": "", "error": "JAI is still working on it." }),
    }
}

/// A value for the page's script (a `</script>` inside it cannot end the script).
fn script_value(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c")
}

/// A theme as the page's colours.
fn theme_colours(t: &crate::holo_theme::Theme) -> Value {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    json!({ "accent": hex(t.accent), "deep": hex(t.deep), "ink": hex(t.ink), "void": hex(t.void), "alert": hex(t.alert) })
}

/// The themes a phone can wear: the presets and Sir's saved ones, and the one his HUD wears.
fn themes() -> Value {
    let mut all: Vec<Value> = crate::holo_theme::PRESETS.iter().map(|(id, label, t)| json!({ "id": id, "label": label, "colours": theme_colours(t) })).collect();
    all.extend(crate::theme_store::custom_themes().iter().map(|t| json!({ "id": t.key(), "label": t.name.to_uppercase(), "colours": theme_colours(&t.theme()) })));
    json!({ "current": crate::holo_theme::active_name(), "themes": all })
}

/// The account requests waiting, in a window on Sir's PC: each name and its key (shown nowhere
/// else; the phone that asked gets it from Sir).
fn show_requests() {
    let waiting = crate::accounts::waiting();
    if waiting.is_empty() {
        crate::kit::close_text("account_keys");
        return;
    }
    let lines: Vec<String> = waiting.iter().map(|(name, code, left)| format!("{name} asks for an account.\nKEY   {} {}   (holds {} more min)", &code[..3], &code[3..], left.div_ceil(60).max(1))).collect();
    crate::kit::show_text("account_keys", "Account requests", &format!("{}\n\nGive a key only to someone who may use J.A.I.; a new account may ask questions and nothing more until you allow it in the accounts list.", lines.join("\n\n")), [440.0, 300.0]);
    crate::hud_notify::record(&format!("{} asks for an account: the key is on your screen.", waiting[0].0), false);
}

/// The phone or PC a request came from, for the account's list of devices.
fn device(req: &Request, key: &str) -> crate::accounts::Device {
    let body = req.json();
    let agent = req.header("User-Agent").unwrap_or("");
    // (An iPad's browser calls itself a Mac's: the page knows better.)
    let label = body["device"].as_str().or(req.param("at").filter(|at| *at == "iPad")).map(str::to_string).unwrap_or_else(|| {
        ["iPhone", "iPad", "Android", "Windows", "Mac", "Linux"].iter().find(|k| agent.contains(*k)).map_or("Browser", |k| *k).to_string()
    });
    crate::accounts::Device {
        id: key.chars().take(8).collect(),
        kind: body["kind"].as_str().unwrap_or("phone").chars().take(8).collect(),
        label: label.chars().take(60).collect(),
        version: body["version"].as_str().unwrap_or("").chars().take(40).collect(),
        stats: body["stats"].as_str().unwrap_or("").chars().take(200).collect(),
        seen: crate::accounts::now(),
    }
}

/// The page, its themes, logging in and asking for an account: for anyone. Whether the request
/// was one of them. `safe`: it came encrypted.
async fn open_to_anyone<S: AsyncWrite + Unpin>(stream: &mut S, req: &Request, db: &str, peer: SocketAddr, safe: bool) -> bool {
    let from = req.from(peer);
    let body = req.json();
    let field = |k: &str| body[k].as_str().unwrap_or("").to_string();
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/satellite") | ("GET", "/satellite/") => {
            let page = with_core(&page_of("satellite.html", PAGE)).replace("__JAI_VERSION__", env!("CARGO_PKG_VERSION")).replace("\"__JAI_THEME__\"", &script_value(&theme_colours(&crate::holo_theme::current())));
            // (Whoever is logged in stays so for another year.)
            let key = req.cookie();
            let stays = crate::accounts::sirs(db, key).is_some() || crate::accounts::session(db, key).is_some();
            respond_with(stream, "200 OK", "text/html; charset=utf-8", page.as_bytes(), &if stays { logged_in(key) } else { String::new() }).await;
            info!("[SATELLITE] {from} opened the satellite");
        }
        // "Add to Home screen": the page as an app (its own icon, no browser bar).
        ("GET", "/satellite/manifest.webmanifest") => {

            let void = theme_colours(&crate::holo_theme::current())["void"].clone();
            let manifest = json!({
                "name": "J.A.I.",
                "short_name": "J.A.I.",
                "description": "J.A.I. on the phone",
                "start_url": "/satellite",
                "scope": "/satellite",
                "display": "standalone",
                "orientation": "any",
                "background_color": void,
                "theme_color": void,
                "icons": [
                    {"src": format!("{STATIC}icon-192.png"), "sizes": "192x192", "type": "image/png", "purpose": "any"},
                    {"src": format!("{STATIC}icon.png"), "sizes": "512x512", "type": "image/png", "purpose": "any"},
                ],
            });
            respond(stream, "200 OK", "application/manifest+json", manifest.to_string().as_bytes()).await;
        }
        ("GET", "/api/themes") => respond_json(stream, "200 OK", &themes()).await,
        // J.A.I. for another PC: the newest setup on GitHub (Sir, 2026-11-20: "when installing JAI
        // everything should get downloaded from the github repo").
        ("GET", "/install") => {
            info!("[SATELLITE] {from} is sent to the setup on GitHub");
            let head = format!("HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", crate::installer::SETUP);
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.flush().await;
        }
        // On the phone page: Sir with his own account, or another with theirs. The page never sees the key.
        ("POST", "/api/login") if body["page"] == true => {
            let label = device(req, "").label;
            let (name, password) = (field("name"), field("password"));
            let done = if !safe {
                Err("Your password would go unencrypted. Switch HTTPS on under Quick Connections first.".into())
            } else {
                crate::vault::Vault::open(db).and_then(|vault| crate::accounts::log_in_page(db, &vault, &name, &password, &from, req.outside(peer), &label))
            };
            match done {
                Ok((key, account)) => {
                    if account.admin {
                        // (He sees it at once should it be somebody else.)
                        warn!("[ACCOUNTS] A phone logged in to Sir's account: {label}, from {from}");
                        crate::hud_notify::record(&format!("New login to your account: {label}."), false);
                    } else {
                        info!("[ACCOUNTS] {} logged in from {from}", account.name);
                        crate::accounts::seen(db, &account.name, device(req, &key));
                    }
                    respond_with(stream, "200 OK", "application/json; charset=utf-8", json!({ "name": account.name }).to_string().as_bytes(), &logged_in(&key)).await;
                }
                Err(e) => {
                    warn!("[ACCOUNTS] A login from {from} failed: {e}");
                    respond_json(stream, "403 Forbidden", &json!({ "error": e })).await;
                }
            }
        }
        ("POST", "/api/login") => match crate::vault::Vault::open(db).and_then(|vault| crate::accounts::login(db, &vault, &field("name"), &field("password"), &from, req.outside(peer))) {
            Ok(key) => {
                let name = crate::accounts::session(db, &key).unwrap_or_default();
                crate::accounts::seen(db, &name, device(req, &key));
                info!("[ACCOUNTS] {name} logged in from {from}");
                respond_json(stream, "200 OK", &json!({ "key": key, "name": name })).await;
            }
            Err(e) => {
                warn!("[ACCOUNTS] A login from {from} failed: {e}");
                respond_json(stream, "403 Forbidden", &json!({ "error": e })).await;
            }
        },
        // Sir signs in on another PC of his (`admin`): a key that holds while that PC calls.
        ("POST", "/api/admin/login") => match crate::vault::Vault::open(db).and_then(|vault| crate::admin::grant_key(db, &vault, &field("name"), &field("password"), &from, req.outside(peer))) {
            Ok(key) => respond_json(stream, "200 OK", &json!({ "key": key })).await,
            Err(e) => {
                warn!("[ADMIN] An admin sign-in from {from} failed: {e}");
                respond_json(stream, "403 Forbidden", &json!({ "error": e })).await;
            }
        },
        ("POST", "/api/signup") => match crate::accounts::request(db, &field("name"), &field("password"), &from) {
            Ok(_) => {
                info!("[ACCOUNTS] {from} asks for an account: {}", field("name"));
                show_requests();
                respond_json(stream, "200 OK", &json!({ "ok": true, "message": "A key is on Sir's screen now. Ask him for it and type it in (it holds five minutes)." })).await;
            }
            Err(e) => respond_json(stream, "400 Bad Request", &json!({ "error": e })).await,
        },
        ("POST", "/api/signup/finish") => {
            let made = crate::vault::Vault::open(db).and_then(|vault| crate::accounts::finish(db, &vault, &field("name"), &field("key"), &from));
            show_requests();
            match made {
                Ok(key) => {
                    let name = crate::accounts::session(db, &key).unwrap_or_default();
                    crate::accounts::seen(db, &name, device(req, &key));
                    info!("[ACCOUNTS] {name}'s account is made ({from})");
                    let answer = if body["page"] == true { json!({ "name": name }) } else { json!({ "key": key, "name": name }) };
                    respond_with(stream, "200 OK", "application/json; charset=utf-8", answer.to_string().as_bytes(), &logged_in(&key)).await;
                }
                Err(e) => respond_json(stream, "403 Forbidden", &json!({ "error": e })).await,
            }
        }
        _ => return false,
    }
    true
}

/// What an account may ask from its phone: J.A.I. (a conversation of its own, what Sir allowed
/// it), where it is, and its own state. Nothing of Sir's.
async fn for_account<S: AsyncWrite + Unpin>(stream: &mut S, app: &Jai, req: &Request, name: &str, db: &str) {
    let location = &app.tools().stark.location;
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/api/chat") => {
            let text: String = req.json()["text"].as_str().unwrap_or("").trim().chars().take(2000).collect();
            if text.is_empty() {
                respond_json(stream, "400 Bad Request", &json!({ "error": "text required" })).await;
                return;
            }
            let reply = app.guest_turn(name, &text, "phone").await;
            respond_json(stream, "200 OK", &json!({ "reply": reply })).await;
        }
        ("POST", "/api/voice") => {
            let pcm: Vec<f32> = req.body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            if pcm.len() < 16_000 * 3 / 10 {
                respond_json(stream, "400 Bad Request", &json!({ "error": "That was too short to be a sentence." })).await;
                return;
            }
            // (Listening all the time is for Sir's own rooms.)
            if req.param("afar").is_some() {
                respond_json(stream, "200 OK", &json!({ "heard": "" })).await;
                return;
            }
            let reply = match app.hear_clip(pcm, false).await {
                Ok(heard) if !heard.trim().is_empty() => json!({ "heard": heard, "reply": app.guest_turn(name, &heard, "phone").await }),
                Ok(_) => json!({ "heard": "", "reply": "", "error": "I did not catch that." }),
                Err(e) => json!({ "heard": "", "reply": "", "error": e }),
            };
            respond_json(stream, "200 OK", &reply).await;
        }
        ("POST", "/api/location") => match serde_json::from_slice::<PhoneSample>(&req.body) {
            Ok(sample) => {
                location.update_guest(name, sample);
                respond_json(stream, "200 OK", &json!({ "ok": true })).await;
            }
            Err(e) => respond_json(stream, "400 Bad Request", &json!({ "error": e.to_string() })).await,
        },
        ("GET", "/api/state") => {
            crate::accounts::seen(db, name, device(req, req.key()));
            let fix = location.guest_fix(name);
            let paused = crate::accounts::get(db, name).and_then(|a| a.paused());
            respond_json(stream, "200 OK", &json!({ "role": "guest", "version": env!("CARGO_PKG_VERSION"), "name": name, "state": "idle", "paused": paused, "gps": fix.map(|f| json!({ "lat": f.lat, "lon": f.lon, "accuracy": f.accuracy_m, "address": f.address })) })).await;
        }
        ("POST", "/api/logout") => {
            crate::accounts::logout(db, req.key());
            respond_with(stream, "200 OK", "application/json; charset=utf-8", b"{\"ok\":true}", &logged_in("")).await;
        }
        // A JAI on the account's PC (`fleet`): how it is, Sir's orders for it, the voices.
        ("POST", "/api/pc") => {
            let pc = device(req, req.key());
            let id = pc.id.clone();
            crate::accounts::seen(db, name, pc);
            respond_json(stream, "200 OK", &crate::fleet::hello(db, name, &id, &req.json())).await;
        }
        // … and the version Sir's PC runs, which it takes at once.
        ("GET", "/api/pc/update") => {
            info!("[FLEET] {name}'s PC fetches this version");
            respond_file(stream, &std::env::current_exe().unwrap_or_default(), 0).await;
        }
        _ => respond_json(stream, "403 Forbidden", &json!({ "error": "Sir has not given you that permission." })).await,
    }
}

async fn handle<S: crate::ws_client::Io + 'static>(mut stream: S, app: Jai, peer: SocketAddr) {
    let (token, db, https) = app.config().read(|c| (c.satellite.token.clone(), c.memory_db_path.clone(), c.satellite.https));
    let known = |req: &Request| caller(req, &token, &db).is_some() || crate::admin::holds(req.key()) || crate::party_guests::holds(req.key());
    // Long enough for a phone photo over Wi-Fi.
    let req = match tokio::time::timeout(Duration::from_secs(90), read_request(&mut stream, known)).await {
        Ok(Ok(r)) => r,
        Ok(Err(error)) => {
            let status = if error == "pairing key required" { "403 Forbidden" } else { "400 Bad Request" };
            respond_json(&mut stream, status, &json!({"error":error})).await;
            return;
        }
        Err(_) => return,
    };
    // (A guest's key opens this and nothing else: further down it is nobody's.)
    if req.path == "/party" || req.path.starts_with("/party/") {
        return handle_party(&mut stream, &app, &req, peer).await;
    }
    if req.path == "/tv/ear" && crate::tv::is_his(peer.ip()) {
        if req.method == "GET" {
            return respond(&mut stream, "200 OK", "text/html; charset=utf-8", page_of("tv_ear.html", include_str!("../assets/tv_ear.html")).as_bytes()).await;
        }
        crate::tv::ears_found(&req.json());
        return respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
    }
    if req.path == "/" || req.path.is_empty() {
        respond(&mut stream, "200 OK", "text/html; charset=utf-8", b"<!doctype html><meta name=viewport content='width=device-width'><meta http-equiv=refresh content='0;url=/satellite'><body style='background:#000;color:#eef3f7;font-family:sans-serif;padding:2em'><h2>J.A.I.</h2><p><a style='color:#ffd400' href='/satellite'>Log in</a></p>").await;
        return;
    }
    // The page's own fonts and icon: the same for everybody, no key needed.
    if req.method == "GET" {
        if let Some((kind, bytes)) = static_asset(&req.path) {
            respond(&mut stream, "200 OK", kind, &bytes).await;
            return;
        }
    }
    // Sir, signed in on another PC of his: what he asks of this, his main PC, from there.
    if (req.method.as_str(), req.path.as_str()) == ("POST", "/api/admin") && crate::admin::holds(req.key()) {
        match crate::admin::answer(&db, req.key(), &req.json()) {
            Ok(answer) => respond_json(&mut stream, "200 OK", &answer).await,
            Err(e) => respond_json(&mut stream, "400 Bad Request", &json!({ "error": e })).await,
        }
        return;
    }
    if open_to_anyone(&mut stream, &req, &db, peer, https || peer.ip().is_loopback()).await {
        return;
    }
    match caller(&req, &token, &db) {
        None => {
            warn!("[SATELLITE] Rejected {} {} from {peer} (bad or missing key)", req.method, req.path);
            respond_json(&mut stream, "403 Forbidden", &json!({ "error": "pairing key required" })).await;
            return;
        }
        Some(Caller::Guest(name)) => {
            for_account(&mut stream, &app, &req, &name, &db).await;
            return;
        }
        Some(Caller::Sir | Caller::Remote) => {}
    }
    let tools = app.tools().clone();
    match (req.method.as_str(), req.path.as_str()) {
        // The phones he is logged in on, and out with one of them, or with all but the one he holds.
        ("GET" | "POST", "/api/phones") => {
            let here = crate::accounts::sirs(&db, req.cookie()).unwrap_or_default();
            if req.method == "POST" {
                let gone = req.json()["id"].as_str().unwrap_or("").to_string();
                match crate::accounts::phones_out(&db, |phone| if gone == "others" { phone.id != here } else { phone.id == gone }) {
                    Ok(n) => info!("[ACCOUNTS] {n} of Sir's phones logged out, from {peer}"),
                    Err(e) => return respond_json(&mut stream, "500 Internal Server Error", &json!({ "error": e })).await,
                }
            }
            let phones: Vec<Value> = crate::accounts::phones(&db).iter().map(|p| json!({ "id": p.id, "label": p.label, "seen": p.seen, "here": p.id == here })).collect();
            let short = crate::vault::Vault::open(&db).is_ok_and(|vault| crate::accounts::short_password(&db, &vault));
            respond_json(&mut stream, "200 OK", &json!({ "phones": phones, "short": short })).await;
        }
        // His app on the TV: how far it is, and what Samsung showed for Sir's sign-in. (Never written down.)
        ("GET" | "POST", "/api/tv/app") if !matches!(caller(&req, &token, &db), Some(Caller::Sir)) => {
            respond_json(&mut stream, "403 Forbidden", &json!({ "error": "That is Sir's alone." })).await
        }
        ("GET", "/api/tv/app") => match crate::vault::Vault::open(&db) {
            Ok(vault) => respond_json(&mut stream, "200 OK", &crate::tv_app::state(&vault).await).await,
            Err(e) => respond_json(&mut stream, "500 Internal Server Error", &json!({ "error": e })).await,
        },
        ("POST", "/api/tv/app") => {
            let port = tools.config.read(|c| c.satellite.port);
            let shown = req.json()["shown"].as_str().unwrap_or("").to_string();
            match crate::vault::Vault::open(&db).and_then(|vault| crate::tv_app::begin(vault, port, &shown, false)) {
                Ok(()) => respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await,
                Err(e) => respond_json(&mut stream, "400 Bad Request", &json!({ "error": e })).await,
            }
        }
        ("POST", "/api/password") => {
            let (said, here) = (req.json(), crate::accounts::sirs(&db, req.cookie()).unwrap_or_default());
            let word = |name: &str| said[name].as_str().unwrap_or("").to_string();
            let changed = crate::vault::Vault::open(&db).and_then(|vault| crate::accounts::change_password(&db, &vault, &word("old"), &word("new"), &req.from(peer), req.outside(peer), &here));
            match changed {
                Ok(()) => {
                    info!("[ACCOUNTS] Sir changed his password, from {peer}");
                    respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
                }
                Err(e) => respond_json(&mut stream, "400 Bad Request", &json!({ "error": e })).await,
            }
        }
        ("POST", "/api/logout") => {
            let here = crate::accounts::sirs(&db, req.cookie());
            let _ = crate::accounts::phones_out(&db, |phone| Some(&phone.id) == here.as_ref());
            respond_with(&mut stream, "200 OK", "application/json; charset=utf-8", b"{\"ok\":true}", &logged_in("")).await;
        }
        // Its touch screen, and a view of his on it: a line that stays open while that shows (`touch`, `gui_far`).
        ("GET", "/api/touch" | "/api/view") => {
            // (From the page itself: another site's page could ask for such a line as well.)
            let own = req.header("Origin").and_then(|from| from.split_once("://")).is_some_and(|(_, host)| Some(host) == req.header("Host"));
            let Some(key) = req.header("Sec-WebSocket-Key").filter(|_| own) else {
                return respond_json(&mut stream, "403 Forbidden", &json!({ "error": "That line is for the page itself." })).await;
            };
            match crate::ws_client::answered(stream, key).await {
                Ok((from, to)) => {
                    // (A phone that is logged out steers no more, whatever its line is doing.)
                    let (jai, db, kept, paired) = (app.clone(), db.clone(), req.cookie().to_string(), req.header("X-JAI-Key").unwrap_or("").to_string());
                    let still = move || crate::accounts::sirs(&db, &kept).is_some() || same_token(&paired, &jai.config().read(|c| c.satellite.token.clone()));
                    if req.path == "/api/view" {
                        crate::gui::far::serve(from, to, app.clone(), still).await;
                    } else {
                        crate::touch::serve(from, to, app.clone(), still, req.param("tv").is_some()).await;
                    }
                }
                Err(e) => debug!("[TOUCH] {e}"),
            }
        }
        // Hold to talk: the phone's microphone (16 kHz, 16 bit), heard by his own recogniser.
        ("POST", "/api/voice") => {
            let pcm: Vec<f32> = req.body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            if pcm.len() < 16_000 * 3 / 10 {
                respond_json(&mut stream, "400 Bad Request", &json!({ "error": "That was too short to be a sentence." })).await;
                return;
            }
            // (A phone that listens all the time: what isn't for him is thrown away.)
            let afar = req.param("afar").is_some();
            let ear = req.param("at").unwrap_or("phone");
            let (mut first, began) = (crate::phone_self::Wanted::begin(), std::time::Instant::now());
            // (`maybe`: he has paused, and may go on. A whole order is carried out now, anything else waits for the sentence's end.)
            if req.param("maybe").is_some() {
                let Some(heard) = app.hear_so_far(pcm, afar).await else {
                    first.0 = !afar;
                    respond_json(&mut stream, "200 OK", &json!({ "heard": "", "more": true })).await;
                    return;
                };
                info!("[SATELLITE] Spoken on the phone at {peer}, heard in the pause: {heard}");
                let mut reply = if crate::phone_ear::first(&heard, ear) { chat_there(&app, &heard, &req).await } else { json!({ "reply": "" }) };
                reply["heard"] = json!(heard);
                respond_json(&mut stream, "200 OK", &reply).await;
                return;
            }
            let long = pcm.len() as f32 / 16_000.0;
            let heard = if afar { app.hear_from_afar(pcm, req.param("sound").is_some(), ear).await } else { app.hear_clip(pcm, true).await };
            if afar && !heard.as_ref().is_ok_and(|heard| !heard.trim().is_empty()) {
                first.0 = false;
                respond_json(&mut stream, "200 OK", &json!({ "heard": "" })).await;
                return;
            }
            crate::phone_self::took(&format!("{long:.1} s heard"), began);
            tools.stark.pulse(&["hivemind", "brain"], false);
            match heard {
                Ok(heard) if !heard.trim().is_empty() => {
                    info!("[SATELLITE] Spoken on the phone at {peer}: {heard}");
                    // (Said beside the PC, its microphones have heard it too, and it is done.)
                    let again = !afar && !crate::phone_ear::first(&heard, ear);
                    let mut reply = if again { json!({ "reply": "" }) } else { chat_there(&app, &heard, &req).await };
                    reply["heard"] = json!(heard);
                    respond_json(&mut stream, "200 OK", &reply).await;
                }
                Ok(_) => respond_json(&mut stream, "200 OK", &json!({ "heard": "", "reply": "", "error": "I did not catch that, Sir." })).await,
                Err(e) => respond_json(&mut stream, "200 OK", &json!({ "heard": "", "reply": "", "error": e })).await,
            }
        }
        // How his page's ear fared behind other apps: that is for the log alone.
        ("POST", "/api/ear") => {
            info!("[EAR] {}", crate::phone_ear::report(&req.json()));
            respond_json(&mut stream, "200 OK", &json!({})).await;
        }
        // The live board: a block is closed from the phone as by its own [ CLOSE ].
        ("POST", "/api/board") => {
            let id = req.json()["id"].as_str().unwrap_or("").to_string();
            let closed = if id == REPORT_BOARD {
                crate::hud_board::close_board()
            } else if crate::jai_views::is_panel(&id) {
                crate::jai_views::close_panel(&id).is_some()
            } else if let Some((docked, _)) = crate::hud_dock::open_views().into_iter().find(|(docked, _)| crate::gui::far::view_of(docked.clone()) == id) {
                crate::hud_dock::begin_close(&docked);
                true
            } else {
                false
            };
            info!("[SATELLITE] {peer} closed '{id}' on the board: {}", if closed { "done" } else { "not open" });
            respond_json(&mut stream, "200 OK", &json!({ "ok": closed })).await;
        }
        ("GET", "/satellite/cert.der") => {
            let cert = std::fs::read(CERT_FILE).unwrap_or_default();
            respond(&mut stream, "200 OK", "application/x-x509-ca-cert", &cert).await;
        }
        ("POST", "/api/location") => match serde_json::from_slice::<PhoneSample>(&req.body) {
            Ok(sample) => {
                let cfg = tools.config.read(|c| c.location.clone());
                tools.stark.location.update_from_phone(sample, &cfg, &tools.stark.graph, &tools.stark.events);
                tools.stark.pulse(&["hivemind", "gps"], false);
                respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
            }
            Err(e) => respond_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })).await,
        },
        ("POST", "/api/chat") => {
            let text = req.json()["text"].as_str().unwrap_or("").trim().to_string();
            if text.is_empty() {
                respond_json(&mut stream, "400 Bad Request", &json!({ "error": "text required" })).await;
                return;
            }
            // (A photo comes with it: what he asks is about that.)
            let text = match req.json()["image"].as_str() {
                Some(photo) => match crate::shown_picture::shows(photo) {
                    Ok(()) => format!("Look at my photo: {text}"),
                    Err(why) => return respond_json(&mut stream, "400 Bad Request", &json!({ "error": why })).await,
                },
                None => text,
            };
            info!("[SATELLITE] Chat from {peer}: {text}");
            let _first = crate::phone_self::Wanted::begin();
            tools.stark.pulse(&["hivemind", "brain"], false);
            let reply = chat_there(&app, &text, &req).await;
            respond_json(&mut stream, "200 OK", &reply).await;
        }
        // The phone app (`phone_link`): its status and heartbeat, the actions the PC has for it
        // (a long poll), its answers to them, and speech rendered by his own voice.
        ("POST", "/api/phone/hello") => {
            let about = req.json();
            if let Some(why) = about["ended"].as_str().filter(|why| !why.is_empty()) {
                warn!("[IPHONE] The app stopped by itself, or nearly: {}", why.chars().filter(|c| !c.is_control()).take(400).collect::<String>());
            }
            static MAY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
            let may: String = about["may"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(600).collect();
            if !may.is_empty() && std::mem::replace(&mut *crate::crash_guard::lock(&MAY), may.clone()) != may {
                info!("[IPHONE] The app there: {may}");
            }
            let mut answer = tools.stark.phone.hello(&about);
            // (His PC may be somewhere else tomorrow: another address at home, another one in the world.)
            for (name, at) in places(&tools.config) {
                answer[name] = json!(at);
            }
            #[cfg(any(windows, target_os = "linux"))]
            if let Some(until) = crate::iphone_app::seen(&about, peer.ip()) {
                answer["until"] = json!(until);
            }
            respond_json(&mut stream, "200 OK", &answer).await;
        }
        // The app took him along anew, and he runs inside it already.
        ("POST", "/api/phone/along") if crate::platform::inside() => {
            let (at, all) = (std::path::PathBuf::from(tools.config.read(|c| c.memory_db_path.clone())), tools.clone());
            let over = tokio::task::spawn_blocking(move || crate::phone_self::takes_over(&all, &at)).await.unwrap_or_else(|e| Err(e.to_string()));
            info!("[INSIDE] What he knows is as on the PC now: {}", over.as_ref().err().map_or("yes", |why| why));
            respond_json(&mut stream, if over.is_ok() { "200 OK" } else { "503 Service Unavailable" }, &json!({ "ok": over.is_ok() })).await;
        }
        // What Sir had him write down on the phone without this PC.
        ("POST", "/api/phone/journal") => {
            let (fine, all) = crate::phone_self::caught_up(&tools, &String::from_utf8_lossy(&req.body)).await;
            info!("[PHONE] {fine} of {all} things written down on the phone without this PC are here too now");
            respond_json(&mut stream, "200 OK", &json!({ "fine": fine, "all": all })).await;
        }
        // What he hears, speaks and thinks with: the list, or one file of it from a byte on.
        ("GET", "/api/phone/models") => {
            let all = tools.config.read(crate::phone_self::carries);
            match req.param("file") {
                None => respond_json(&mut stream, "200 OK", &json!({ "files": all.iter().map(|(path, size)| json!({ "path": path, "size": size })).collect::<Vec<_>>() })).await,
                Some(file) if all.iter().any(|(path, _)| path == file) => respond_file(&mut stream, std::path::Path::new(file), req.param("from").and_then(|n| n.parse().ok()).unwrap_or(0)).await,
                Some(_) => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no such file" })).await,
            }
        }
        // The camera opens for a question that the picture model answers: it is loaded while the photo is taken.
        ("GET", "/api/look") => {
            let eyes = tools.clone();
            tokio::spawn(async move { crate::room_camera::opens_eyes(&eyes).await });
            respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
        }
        // His day on one page, and homework ticked off there.
        ("GET", "/api/today") => respond_json(&mut stream, "200 OK", &crate::today::page(&tools).await).await,
        ("POST", "/api/today") => {
            let body = req.json();
            match crate::today::ticks(body["id"].as_str().unwrap_or(""), body["done"] == true) {
                Ok(()) => respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await,
                Err(why) => respond_json(&mut stream, "400 Bad Request", &json!({ "error": why })).await,
            }
        }
        // What is being cooked, and on to the next step of it.
        ("GET", "/api/cooking") => respond_json(&mut stream, "200 OK", &crate::cooking::page()).await,
        ("POST", "/api/cooking") => {
            let action = req.json()["action"].as_str().filter(|action| ["next", "back", "stop"].contains(action)).map(str::to_string);
            if let Some(action) = action {
                let _ = crate::cooking::run(&json!({ "action": action })).await;
            }
            respond_json(&mut stream, "200 OK", &crate::cooking::page()).await;
        }
        // The settings page: his own settings, as the rows of his window have them …
        ("GET", "/api/settings") => respond_json(&mut stream, "200 OK", &json!({ "rows": crate::gui::settings_panel::for_page(&tools.config.snapshot()) })).await,
        ("POST", "/api/settings") => {
            let body = req.json();
            let done = crate::gui::settings_panel::from_page(&tools.config, body["name"].as_str().unwrap_or(""), &body["value"]);
            respond_json(&mut stream, if done { "200 OK" } else { "400 Bad Request" }, &json!({ "ok": done })).await;
        }
        // … and the app on that phone, which this PC renews and updates.
        #[cfg(any(windows, target_os = "linux"))]
        ("GET", "/api/phone/app") => respond_json(&mut stream, "200 OK", &crate::iphone_app::told(peer.ip(), req.param("at").unwrap_or("")).await).await,
        #[cfg(any(windows, target_os = "linux"))]
        ("POST", "/api/phone/app") => {
            let done = crate::iphone_app::renews(tools.pim.config().vault().clone(), tools.config.clone(), peer.ip(), req.json()["at"].as_str().unwrap_or(""));
            respond_json(&mut stream, if done { "200 OK" } else { "404 Not Found" }, &json!({ "ok": done })).await;
        }
        // What the app takes along of him, for where there is no line to this PC.
        ("GET", "/api/phone/self") => {
            // (The weather and the timetable as they are now: on its way the phone has no others.)
            let today = chrono::Local::now().date_naive();
            let fresh = async { tokio::join!(tools.pim.lessons(today, today + chrono::Duration::days(7)), crate::location_engine::home_weather(&tools)) };
            static READ: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
            let due = READ.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|at| at.elapsed() > Duration::from_secs(3600));
            if due && tokio::time::timeout(Duration::from_secs(8), fresh).await.is_ok() {
                *READ.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
            }
            let settings = tools.config.read(|c| serde_json::to_value(c).unwrap_or_default());
            match tokio::task::spawn_blocking(move || crate::phone_self::pack(&db, settings)).await.unwrap_or_else(|e| Err(e.to_string())) {
                Ok(package) => respond(&mut stream, "200 OK", "application/octet-stream", &package).await,
                Err(why) => respond_json(&mut stream, "503 Service Unavailable", &json!({ "error": why })).await,
            }
        }
        ("GET", "/api/phone/events") => {
            let since = req.param("since").and_then(|s| s.parse().ok()).unwrap_or(0);
            let wait = req.param("wait").and_then(|s| s.parse().ok()).unwrap_or(0);
            let reply = crate::phone_link::poll(&tools.stark, since, wait, &app.hud_state().state).await;
            respond_json(&mut stream, "200 OK", &reply).await;
        }
        ("POST", "/api/phone/ack") => {
            if tools.stark.phone.ack(&req.json()) {
                respond_json(&mut stream, "200 OK", &json!({ "ok": true })).await;
            } else {
                respond_json(&mut stream, "400 Bad Request", &json!({ "error": "id required" })).await;
            }
        }
        ("POST", "/api/tts") => {
            let text: String = req.json()["text"].as_str().unwrap_or("").trim().chars().take(2000).collect();
            let (_first, began) = (crate::phone_self::Wanted::begin(), std::time::Instant::now());
            if text.is_empty() {
                respond_json(&mut stream, "400 Bad Request", &json!({ "error": "text required" })).await;
            } else if let Some(wav) = app.render_wav(text).await {
                crate::phone_self::took(&format!("{:.1} s said", wav.len() as f32 / 48_000.0), began);
                respond(&mut stream, "200 OK", "audio/wav", &wav).await;
            } else {
                respond_json(&mut stream, "503 Service Unavailable", &json!({ "error": "His voice is not ready." })).await;
            }
        }
        // What the PC plays, as long as the phone takes it and is logged in.
        ("GET", "/api/sound.mp3") => crate::phone_sound::serve(&mut stream, || matches!(caller(&req, &token, &db), Some(Caller::Sir))).await,
        // The cover of what plays.
        ("GET", "/api/cover") => {
            match crate::music::cover_now().await {
                Some(picture) => respond(&mut stream, "200 OK", "image/jpeg", &picture).await,
                None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no cover" })).await,
            }
        }
        ("GET", "/api/state") => {
            let since: u64 = req.param("since").and_then(|s| s.parse().ok()).unwrap_or(0);
            crate::phone_sound::page_seen(req.param("at").unwrap_or("phone"));
            // (Asking the players takes a moment: only for the page with their keys.)
            let music = if req.param("music").is_some() { crate::music::now_playing().await } else { None };
            let music = music.map(|m| {
                let since = m.position_at.filter(|_| m.playing).map_or(0.0, |at| at.elapsed().as_secs_f32());
                json!({ "app": m.app, "title": m.title, "artist": m.artist, "playing": m.playing, "position": m.position.map(|at| at + since), "length": m.length })
            });
            // (Inside the phone: his playlists on Spotify, for its page with the music.)
            let playlists = if crate::platform::inside() && req.param("music").is_some() {
                let music = tools.music.clone();
                tokio::task::spawn_blocking(move || music.lists_there()).await.unwrap_or_default().into_iter().map(|(name, uri)| json!({ "name": name, "uri": uri })).collect()
            } else {
                Vec::new()
            };
            let hud = app.hud_state();
            let fix = tools.stark.location.phone_fix();
            let outbox: Vec<Value> = tools.stark.satellite_since(since).into_iter().map(|(id, text)| json!({ "id": id, "text": text })).collect();
            respond_json(
                &mut stream,
                "200 OK",
                &json!({
                    "role": "sir",
                    "inside": crate::platform::inside(),
                    "version": env!("CARGO_PKG_VERSION"),
                    "name": crate::accounts::admin(&db).map(|a| a.name),
                    "touch": crate::touch::views(),
                    "sounds": app.sounds_awaited(),
                    "state": hud.state,
                    "detail": hud.detail,
                    "gps": fix.as_ref().map(|f| json!({ "lat": f.lat, "lon": f.lon, "accuracy": f.accuracy_m, "speed_kmh": f.speed_kmh, "address": f.address })),
                    "whatsapp_unread": tools.stark.whatsapp.unread_count(),
                    "auto_responder": tools.stark.inbox.active().map(|(m, a)| format!("{a} · {m} min")),
                    "outbox": outbox,
                    "telemetry": app.telemetry(),
                    "guardian": crate::remote_guardian::snapshot(),
                    "tunnel": crate::worldwide_tunnel::snapshot(),
                    "widgets": crate::tiles::told(&tools),
                    "workout": tools.workout.snapshot(tools.pim.calendar()).ok(),
                    "protocols": tools.protocols.list().iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                    "wake_relay_url": tools.config.read(|c| c.satellite.wake_relay_url.clone()),
                    "board": board(),
                    "views": crate::gui::far::closed(),
                    "lists": lists(tools.widgets.widgets()),
                    "core": core_now(&app),
                    "tv": { "known": crate::tv::known().is_some(), "there": crate::tv::on_stage(), "shows": crate::tv_show::kind() },
                    "music": music,
                    "playlists": playlists,
                }),
            )
            .await;
        }
        // A tick on the phone: the item at `index` of the list `id` flips, as a click on the PC does.
        ("POST", "/api/list") => {
            let body = req.json();
            let (id, index) = (body["id"].as_str().unwrap_or("").to_string(), body["index"].as_u64());
            let known = lists(tools.widgets.widgets()).iter().any(|l| l["id"] == id.as_str() && index.is_some_and(|i| (i as usize) < l["items"].as_array().map_or(0, Vec::len)));
            if let (true, Some(i)) = (known, index) {
                tools.widgets.toggle_item(&id, i as usize);
                crate::gui::refresh();
                info!("[SATELLITE] {peer} ticked item {i} of '{id}'");
            }
            respond_json(&mut stream, "200 OK", &json!({ "ok": known })).await;
        }
        // His alarms, for the app on his phone: the page that shows them, and what the phone is to ring with (`phone_alarms`).
        ("GET" | "POST", "/api/alarms") => {
            let what = if req.method == "POST" { req.json() } else { Value::Null };
            respond_json(&mut stream, "200 OK", &crate::phone_alarms::answers(&tools, &what)).await;
        }
        ("GET", "/api/alarms/wait") => crate::phone_alarms::waits(&mut stream, &tools, req.param("stamp").unwrap_or(""), || matches!(caller(&req, &token, &db), Some(Caller::Sir))).await,
        ("GET", "/api/tunnel-health") => {
            respond_json(&mut stream, "200 OK", &json!({"service":"jai-satellite"})).await;
        }
        // The phone app's PC remote: what the PC is doing (load, heat, what plays) and its protocols.
        ("GET", "/api/phone/pc") => {
            let t = app.telemetry();
            let playing = crate::music::now_playing().await;
            let status = json!({
                "pc": crate::fleet::pc_name(),
                "cpu": t.cpu_usage_pct.round(),
                "ram": t.ram_usage_pct.round(),
                "gpu_temp": t.gpu.as_ref().and_then(|g| g.temperature_c).map(f32::round),
                "playing": playing.map(|n| json!({ "title": n.title, "artist": n.artist, "app": n.app, "playing": n.playing })),
                "protocols": tools.protocols.list().iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            });
            respond_json(&mut stream, "200 OK", &status).await;
        }
        ("POST", "/api/pc/control") => {
            let body = req.json();
            // The remote's keys for music, volume and apps go to his own tools; lock, sleep, wake
            // and protocols to the remote PC tool.
            let outcome = match pc_key(&body) {
                Some((tool, args)) => {
                    let o = Box::pin(tools.execute(tool, &args)).await;
                    if o.success { Ok(o.output) } else { Err(o.output) }
                }
                None => crate::remote_guardian::run_tool(&tools, "control_remote_pc", &body).await,
            };
            match outcome {
                Ok(message) => respond_json(&mut stream, "200 OK", &json!({"ok":true,"message":message})).await,
                Err(error) => respond_json(&mut stream, "400 Bad Request", &json!({"error":error})).await,
            }
        }
        ("POST", "/api/workout") => {
            let args = req.json();
            let result = match args["action"].as_str().unwrap_or("log") {
                "log" => {
                    let counts = args["sets"].as_u64().unwrap_or(1).try_into().ok().zip(args["reps"].as_u64().and_then(|v| u32::try_from(v).ok()));
                    match counts {
                        Some((sets,reps)) => tools.workout.log_set(args["exercise"].as_str().unwrap_or(""), sets, reps, args["weight_kg"].as_f64().unwrap_or(f64::NAN), args["calendar_uid"].as_str()).and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                        None => Err("Valid sets and repetitions are required".into()),
                    }
                }
                "rest" => tools.workout.start_rest(args["seconds"].as_u64().unwrap_or(90)).and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                "cancel_rest" => tools.workout.cancel_rest().map(|_| json!({"cancelled":true})),
                _ => Err("Unknown workout action".into()),
            };
            match result {
                Ok(result) => respond_json(&mut stream, "200 OK", &json!({"ok":true,"result":result})).await,
                Err(error) => respond_json(&mut stream, "400 Bad Request", &json!({"error":error})).await,
            }
        }
        ("GET", "/api/weather") => {
            let body = match crate::location_engine::weather_report(&tools, 6, None).await {
                Ok(r) => json!({ "short": r.short, "temperature": r.current.temperature, "code": r.current.code, "source": r.fix.source }),
                Err(e) => json!({ "error": e }),
            };
            respond_json(&mut stream, "200 OK", &body).await;
        }
        ("POST", "/api/airdrop") => {
            info!("[SATELLITE] Air-Drop from {peer} ({} bytes)", req.body.len());
            let reply = crate::airdrop_bridge::receive(&tools, &req.json()).await;
            respond_json(&mut stream, "200 OK", &reply).await;
        }
        ("GET", "/api/airdrop/file") => {
            let shared = req.param("id").and_then(|i| i.parse().ok()).and_then(|id| tools.stark.features.airdrop.shared(id));
            match shared.and_then(|s| std::fs::read(&s.path).ok().map(|bytes| (s, bytes))) {
                Some((s, bytes)) => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
                        crate::airdrop_bridge::mime_of(&s.name),
                        bytes.len(),
                        s.name.replace(['"', '\r', '\n'], "_")
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(&bytes).await;
                    let _ = stream.flush().await;
                    info!("[SATELLITE] {peer} downloaded {}", s.name);
                }
                None => respond_json(&mut stream, "404 Not Found", &json!({ "error": "no such file" })).await,
            }
        }
        ("POST", "/api/scan") => {
            let reply = crate::mobile_scanner::receive(&tools, &req.json()).await;
            respond_json(&mut stream, "200 OK", &reply).await;
        }
        ("POST", "/api/whatsapp/incoming") => {
            let got = tools.stark.whatsapp.ingest(&req.json(), "webhook");
            if !got.is_empty() {
                tools.stark.whatsapp.announce(got.clone());
            }
            respond_json(&mut stream, "200 OK", &json!({ "stored": got.len() })).await;
        }
        _ => respond_json(&mut stream, "404 Not Found", &json!({ "error": "not found" })).await,
    }
}

/// The loopback listener the tunnel forwards to: on `fixed` when that port is free (0: any).
async fn bind_origin(fixed: u16) -> std::io::Result<tokio::net::TcpListener> {
    if fixed != 0 {
        match tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, fixed)).await {
            Ok(listener) => return Ok(listener),
            Err(e) => warn!("[TUNNEL] The fixed local port {fixed} is taken ({e}); a permanent address needs it free, a quick tunnel does not."),
        }
    }
    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await
}

/// Starts the listener (HTTPS unless switched off). Errors are logged, never fatal.
pub fn start(app: Jai, shutdown: tokio_util::sync::CancellationToken) {
    let settings = app.config().read(|c| c.satellite.clone());
    if !settings.enabled {
        info!("[SATELLITE] Disabled in the settings.");
        return;
    }
    crate::party_guests::take_up();
    // A separate loopback-only origin avoids exposing a plain HTTP listener on the LAN.
    // It uses the same authenticated handler as the local HTTPS service. With worldwide access
    // switched off it waits until Sir asks for phone access (`worldwide_tunnel::kick`).
    // (Never from a test session: it would take Sir's own phone link over, and end it on quitting.)
    if !crate::platform::in_test_session() {
        let (remote_app, remote_stop) = (app.clone(), shutdown.clone());
        tokio::spawn(async move {
            while !remote_app.config().read(|c| c.satellite.worldwide_enabled) {
                tokio::select! {
                    _ = remote_stop.cancelled() => return,
                    _ = crate::worldwide_tunnel::kicked() => {}
                }
            }
            // The origin listens on the fixed port a permanent address is set up with (the
            // tunnel's settings at Cloudflare name it); when that port is taken, on any free
            // one, which is all a quick tunnel needs.
            let fixed = remote_app.config().read(|c| c.satellite.tunnel_origin_port);
            let listener = match bind_origin(fixed).await {
                Ok(l) => l,
                Err(e) => { warn!("[TUNNEL] Could not bind loopback origin: {e}"); return; }
            };
            let port = match listener.local_addr() { Ok(a) => a.port(), Err(_) => return };
            let secrets = remote_app.tools().pim.config().vault().clone();
            tokio::spawn(crate::worldwide_tunnel::run(remote_app.config().clone(), secrets, port, remote_stop.clone()));
            let slots = Arc::new(tokio::sync::Semaphore::new(16));
            loop {
                let connection = tokio::select! { _ = remote_stop.cancelled() => break, result = listener.accept() => result };
                if let Ok((socket, peer)) = connection {
                    let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
                    let app = remote_app.clone();
                    tokio::spawn(async move { let _permit = permit; handle(socket, app, peer).await; });
                }
            }
        });
    }
    tokio::spawn(async move {
        // (Inside his app on a phone nobody but the app itself reaches him.)
        let addr = SocketAddr::from((if crate::platform::inside() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, settings.port));
        let listener = match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                warn!("[SATELLITE] Cannot listen on port {}: {e}", settings.port);
                return;
            }
        };
        let tls = if settings.https {
            match acceptor() {
                Ok(a) => Some(a),
                Err(e) => {
                    warn!("[SATELLITE] TLS unavailable ({e}); local listener stopped to protect the pairing key.");
                    return;
                }
            }
        } else {
            None
        };
        info!("[SATELLITE] Mobile satellite at {}", pairing_url(app.config()));
        let slots = Arc::new(tokio::sync::Semaphore::new(16));
        loop {
            let connection = tokio::select! { _ = shutdown.cancelled() => break, result = listener.accept() => result };
            let (socket, peer) = match connection {
                Ok(s) => s,
                Err(e) => {
                    debug!("[SATELLITE] accept: {e}");
                    continue;
                }
            };
            let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
            let _ = socket.set_nodelay(true);
            let (app, tls) = (app.clone(), tls.clone());
            tokio::spawn(async move {
                let _permit = permit;
                // (The TV's page comes in the clear, through the same door: one hole in a firewall serves both.)
                let mut head = [0u8; 12];
                let n = tokio::time::timeout(Duration::from_secs(10), socket.peek(&mut head)).await.map_or(0, |read| read.unwrap_or(0));
                if [&b"GET /tv"[..], b"POST /tv", b"HEAD /tv"].iter().any(|start| head[..n].starts_with(start)) {
                    return handle_tv(socket, app, peer).await;
                }
                // (So does a guest's: his phone would warn of this PC's own certificate.)
                if head[..n].starts_with(b"GET /party") || head[..n].starts_with(b"POST /party") {
                    return handle(socket, app, peer).await;
                }
                match tls {
                    Some(acceptor) => match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(socket)).await {
                        Ok(Ok(stream)) => handle(stream, app, peer).await,
                        Ok(Err(e)) => debug!("[SATELLITE] TLS handshake with {peer} failed: {e}"),
                        Err(_) => debug!("[SATELLITE] TLS handshake with {peer} timed out"),
                    },
                    None => handle(socket, app, peer).await,
                }
            });
        }
    });
}

pub fn is_tool(name: &str) -> bool {
    name == "show_mobile_satellite_instructions"
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "show_mobile_satellite_instructions",
        "description": "How Sir uses JAI on his phone or iPad (\"how can I use you on my phone\", \"connect my phone\", \"show me the mobile link\"): explains the steps and opens the pairing window with the QR code and the link on the PC. topic \"permanent_address\": what Sir has to do so your web page has one address that never changes (\"use you as a website with a static domain\", \"a permanent link\"): the setup steps for his own domain, on screen and in short aloud.",
        "parameters": {"type": "object", "properties": {"topic": {"type": "string", "enum": ["phone", "permanent_address"]}}, "required": []}
    }})
}

/// What Sir has to do so the phone page has one address that never changes, from where his
/// settings stand: (the guide as Markdown for a block on the HUD, what JAI says). `address`:
/// the permanent address when one is configured; `online`: the tunnel serves it right now.
pub fn permanent_address_guide(settings: &crate::config::SatelliteSettings, token_stored: bool, address: Option<&str>, online: bool) -> (String, String) {
    let port = if settings.tunnel_origin_port == 0 { 8444 } else { settings.tunnel_origin_port };
    let provider = settings.tunnel_provider.to_ascii_lowercase();
    let hub = "the Integrations hub, tab **Quick Connections**, section **Worldwide address**";
    // Already there: say so, and how it is used.
    if let Some(address) = address {
        let state = if online { "It is online right now." } else { "The tunnel is not online at this moment; it starts with me and I restart it when you ask for the phone link." };
        return (
            format!(
                "## Your permanent address\n\n**{address}**\n\nIt is set up and stays the same after every restart. {state}\n\n- Open it in any browser, on the phone or on another PC: it is my web page.\n- The first visit needs the pairing key: say **\"how can I use you on my phone\"** and scan the QR code once; the browser remembers it.\n- On the phone: Share, then **Add to Home Screen**. The icon keeps working, because the address never changes.\n- This PC and I must be running; the page is served from here.\n\nTo change it: {hub}."
            ),
            format!("It is already set up, Sir. My page lives at {} and that address never changes. The details are on your screen.", address.trim_start_matches("https://")),
        );
    }
    let missing = if token_stored && matches!(provider.as_str(), "auto" | "cloudflare" | "cloudflared") {
        "\n> A tunnel token is already stored, but the **Permanent address** field is empty: step 5 is all that is missing.\n"
    } else {
        ""
    };
    let guide = format!(
        "## One address that never changes\n\nRight now my page uses a quick tunnel: its address is new after every restart. For a static one you need a domain of your own. Three ways; the first is the usual one.\n{missing}\n### A. Your own domain through Cloudflare (free apart from the domain)\n\n1. Have a domain and add it to a free Cloudflare account (Cloudflare then runs its DNS). No domain yet: buy one at any registrar, or at Cloudflare itself.\n2. In the Cloudflare dashboard open **Zero Trust**, then **Networks**, then **Tunnels**, and create a tunnel of the type **Cloudflared**. Name it `jai`.\n3. Cloudflare shows an install command with a long token that starts with `eyJ`. Copy it (the whole command is fine). You do not need to install anything: I bring my own cloudflared.\n4. In that tunnel, tab **Public Hostname**, add a hostname: subdomain `jai`, your domain, service type **HTTP**, URL `127.0.0.1:{port}`.\n5. Here: {hub}. Set **Tunnel** to Cloudflare, type `https://jai.your-domain` into **Permanent address**, paste the token into **Tunnel token**, and save.\n6. Say **\"how can I use you on my phone\"**: the QR code now carries the permanent address. Scan it once and add the page to the home screen; it stays valid for good.\n\n### B. No domain of your own: Tailscale Funnel (free)\n\nInstall Tailscale on this PC, switch **Funnel** on for it in the Tailscale admin console, and set **Tunnel** to Tailscale Funnel in the same section. The address is `https://<this-pc>.<your-tailnet>.ts.net` and never changes.\n\n### C. Your own server\n\nSet **Tunnel** to Own server (SSH), give the SSH target, and put an HTTPS reverse proxy on the server in front of the forwarded port. The permanent address is the proxy's.\n\nWhatever you choose: the page is served from this PC, so it and I must be running. The token is sealed in my vault, never written to the settings file."
    );
    let spoken = if missing.is_empty() {
        format!("You need a domain of your own, Sir. Add it to a free Cloudflare account, create a tunnel there, point a hostname such as jai dot your domain at port {port} on this machine, then paste the tunnel's token and that address into my integrations hub. All six steps are on your screen, with two alternatives that need no domain.")
    } else {
        "A tunnel token is already stored, Sir. Only the permanent address is missing: enter it in my integrations hub and save. The steps are on your screen.".to_string()
    };
    (guide, spoken)
}

/// `show_mobile_satellite_instructions` with topic `permanent_address`: the guide as a block on
/// the HUD and its short form aloud ("Spoken:").
pub fn permanent_address_tool(tools: &crate::tools::ToolContext) -> Result<String, String> {
    let settings = tools.config.read(|c| c.satellite.clone());
    let token_stored = tools.pim.config().vault().has_secret(crate::worldwide_tunnel::TOKEN_SERVICE, crate::vault::TOKEN);
    let tunnel = crate::worldwide_tunnel::snapshot();
    let address = crate::worldwide_tunnel::configured_address(&settings, token_stored).or_else(|| tunnel.public_url.clone().filter(|_| tunnel.permanent));
    let (guide, spoken) = permanent_address_guide(&settings, token_stored, address.as_deref(), tunnel.permanent && tunnel.state == "online");
    if crate::gui::windows_supported() {
        let _ = tools.widgets.spawn_window(&json!({ "id": "permanent_address", "title": "Permanent address // setup", "markdown": guide, "replace_content": true, "width": 720.0, "height": 640.0 }));
        crate::gui::refresh();
    }
    Ok(format!("{guide}\nSpoken: {spoken}"))
}

/// How long the phone tool waits for a (re)starting tunnel to come online before answering.
const TUNNEL_WAIT: Duration = Duration::from_secs(8);

/// "How can I use you on my phone (without being on the same Wi-Fi)?": switches worldwide
/// access on if needed, starts or verifies the HTTPS tunnel, opens the pairing window with the
/// worldwide QR code and link, and explains the three steps (with a "Spoken:" line).
pub async fn run_tool(tools: &crate::tools::ToolContext) -> Result<String, String> {
    let s = tools.config.read(|c| c.satellite.clone());
    if !s.enabled {
        return Err("The mobile satellite is switched off; turn it on in Integrations → Quick Connections and restart me.".into());
    }
    if !s.worldwide_enabled {
        tools.config.update(|c| c.satellite.worldwide_enabled = true);
        info!("[SATELLITE] Worldwide access switched on for the phone");
    }
    // Start (or retry at once) and wait a moment for the verified public address.
    crate::worldwide_tunnel::kick();
    // (Linux: Funnel for his user and the port through ufw are root's to give: KDE asks once.)
    #[cfg(target_os = "linux")]
    let asks = crate::worldwide_tunnel::grant_rights(s.port);
    #[cfg(not(target_os = "linux"))]
    let asks = false;
    let password = if asks { " Linux asks for your password once: it lets Tailscale keep one address for your phone for good and opens its port to your home Wi-Fi." } else { "" };
    if crate::gui::windows_supported() {
        crate::gui::show_pairing();
    }
    tools.stark.pulse(&["brain", "hivemind", "gps"], false);
    let started = std::time::Instant::now();
    let mut worldwide = crate::worldwide_tunnel::page_url();
    while worldwide.is_none() && started.elapsed() < TUNNEL_WAIT {
        tokio::time::sleep(Duration::from_millis(250)).await;
        worldwide = crate::worldwide_tunnel::page_url();
    }
    let tunnel = crate::worldwide_tunnel::snapshot();
    let ip = lan_ip();
    let local = pairing_url(&tools.config);
    let steps = "1. Scan the Worldwide HTTPS QR code on the PC screen with your phone's camera (or open the link on your phone).\n\
         2. It runs through a secure HTTPS tunnel, so it works from anywhere in the world over 4G/5G mobile data or any Wi-Fi — no same Wi-Fi needed.\n\
         3. In Safari or Chrome tap Share → \"Add to Home Screen\", open it from there and allow Microphone and Location (GPS).\n\
         As an app of its own on an iPhone or iPad, which listens behind other apps too: the same window leads the way, once by cable.";
    // Whether the address stays: a permanent one keeps the home-screen icon working for good.
    let stays = if tunnel.permanent {
        "This address is permanent: it is the same after every restart, so the home-screen icon keeps working."
    } else {
        "This is a quick-tunnel address: it changes whenever the tunnel restarts (ask me again for the new QR code). For one address that never changes, set a permanent address under Integrations → Quick Connections → Mobile satellite."
    };
    match worldwide {
        Some(link) => Ok(format!(
            "J.A.I. on your phone, anywhere in the world:\nWorldwide HTTPS link (online and verified): {link}\n{steps}\n\
             It asks for your account once; the phone stays logged in. {stays}\n\
             At home you can also use the local link ({ip}): {local}\n\
             This PC and JAI must stay on.\n\
             Spoken: The worldwide QR code is on your screen, Sir.{password}"
        )),
        None => Ok(format!(
            "J.A.I. on your phone, anywhere in the world:\nThe worldwide HTTPS tunnel is {} — {}. The pairing window shows its QR code the moment it is online.\n{steps}\n\
             Meanwhile, on this Wi-Fi ({ip}): {local}\n\
             Spoken: I'm bringing the secure worldwide tunnel online, Sir; its QR code appears on your screen in a moment.{password}",
            tunnel.state, tunnel.detail
        )),
    }
}

/// Whether the certificate files exist (for the hub's "install certificate" hint).
pub fn has_certificate() -> bool {
    Path::new(CERT_FILE).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;


    /// The links say where he is, and hold nothing that lets anybody in.
    #[test]
    fn the_links_to_him_hold_no_key() {
        let mut cfg = crate::config::JaiConfig::default();
        cfg.satellite.token = "t0k3n".into();
        let store = crate::config::ConfigStore::new(cfg);
        let link = iphone_link(&store);
        assert!(link.starts_with("jai://pair?") && !link.contains("t0k3n") && !link.contains("http%3A"), "{link}");
        let page = pairing_url(&store);
        assert!(page.ends_with("/satellite") && !page.contains("t0k3n"), "a link to the page lets nobody in: {page}");
    }

    /// The phone app's PC remote: music, volume and apps through his own tools, the rest the remote PC tool's.
    #[test]
    fn the_phone_remotes_keys_reach_his_own_tools() {
        assert_eq!(pc_key(&json!({"action": "play_pause"})), Some(("media_and_volume_control", json!({"action": "play_pause"}))));
        assert_eq!(pc_key(&json!({"action": "set_volume", "level": 140})), Some(("media_and_volume_control", json!({"action": "set_volume", "level": 100}))));
        assert_eq!(pc_key(&json!({"action": "set_volume", "level": 37.6})).map(|k| k.1["level"].clone()), Some(json!(38)));
        assert_eq!(pc_key(&json!({"action": "open", "app": " Spotify "})), Some(("open_application", json!({"app_name": "Spotify"}))));
        assert_eq!(pc_key(&json!({"action": "open", "app": " "})), None);
        assert_eq!(pc_key(&json!({"action": "set_volume"})), None);
        for other in ["lock", "sleep", "wake", "protocol"] {
            assert_eq!(pc_key(&json!({"action": other})), None, "{other} stays the remote PC tool's");
        }
    }

    /// His checklists reach the phone with their items; other widgets stay on the PC.
    #[test]
    fn his_lists_go_to_the_phone_and_nothing_else() {
        let path = std::env::temp_dir().join(format!("jai_phone_lists_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let e = crate::widgets::WidgetEngine::open(&path).unwrap();
            e.create_or_update(&json!({"type": "Checklist", "title": "Shopping list", "items": ["Milk", "Eggs"]})).unwrap();
            e.create_or_update(&json!({"type": "gauge", "title": "CPU load", "source": "CPU", "unit": "%"})).unwrap();
            e.toggle_item("shopping_list", 1);
            assert_eq!(lists(e.widgets()), vec![json!({"id": "shopping_list", "title": "Shopping list", "items": [{"text": "Milk", "done": false}, {"text": "Eggs", "done": true}]})]);
            assert!(PAGE.contains("renderLists(j.lists") && PAGE.contains("\"/api/list\""), "the page shows them and sends its ticks");
        }
        let _ = std::fs::remove_file(&path);
    }

    /// The phone page's control buttons send orders he carries out on the fast path, without
    /// the language model: each one is an order the parser knows.
    #[test]
    fn the_phone_pages_control_buttons_are_orders_he_knows() {
        let keys = PAGE.split("id=\"s-control\"").nth(1).and_then(|rest| rest.split("</section>").next()).expect("the keys' screen");
        let orders: Vec<&str> = keys.split("data-q=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
        assert!(orders.len() >= 16, "{orders:?}");
        for order in orders {
            assert!(crate::intents::parse(order).is_some() || crate::tv::command(order).is_some() || crate::party_guests::command(order).is_some(), "'{order}' is no order of the fast path");
        }
        assert!(PAGE.contains("data-fill=\"Note: \"") && PAGE.contains("\"/api/touch\""));
        assert!(crate::intents::parse("Note: buy milk").is_some());
    }

    /// "What do I have to do so that I can use you as a website with a static domain?": the
    /// steps with his own port and the hub's own labels; what is missing when he is half way;
    /// the address itself once it is set up.
    #[test]
    fn the_permanent_address_guide_starts_from_where_the_settings_stand() {
        let mut settings = crate::config::SatelliteSettings::default();
        let (guide, spoken) = permanent_address_guide(&settings, false, None, false);
        for needle in ["Zero Trust", "Cloudflared", "eyJ", "Public Hostname", "127.0.0.1:8444", "Quick Connections", "Worldwide address", "**Permanent address**", "**Tunnel token**", "Tailscale Funnel", "Own server (SSH)", "how can I use you on my phone"] {
            assert!(guide.contains(needle), "the guide lacks '{needle}'");
        }
        assert!(spoken.starts_with("You need a domain of your own, Sir.") && spoken.contains("port 8444"), "{spoken}");
        assert!(!spoken.contains('*') && !spoken.contains('`') && !spoken.contains("https://"), "nothing a voice cannot say: {spoken}");
        settings.tunnel_origin_port = 9000;
        assert!(permanent_address_guide(&settings, false, None, false).0.contains("127.0.0.1:9000"));
        // Half way: the token is there, the address is not.
        let (guide, spoken) = permanent_address_guide(&settings, true, None, false);
        assert!(guide.contains("step 5 is all that is missing") && spoken.contains("Only the permanent address is missing"));
        // Done: the address, and how it is used.
        let (guide, spoken) = permanent_address_guide(&settings, true, Some("https://jai.example.com"), true);
        assert!(guide.contains("**https://jai.example.com**") && guide.contains("It is online right now.") && guide.contains("Add to Home Screen"));
        assert_eq!(spoken, "It is already set up, Sir. My page lives at jai.example.com and that address never changes. The details are on your screen.");
        assert!(permanent_address_guide(&settings, true, Some("https://jai.example.com"), false).0.contains("not online at this moment"));
    }

    #[tokio::test]
    async fn requests_parse_with_query_and_body() {
        let raw = b"POST /api/chat?k=abc%20d HTTP/1.1\r\nHost: x\r\nContent-Length: 14\r\nX-JAI-Key: k1\r\n\r\n{\"text\":\"hi!\"}x";
        let mut stream: &[u8] = raw;
        let req = read_request(&mut stream, |req| req.key() == "k1").await.unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/api/chat");
        assert_eq!(req.param("k"), Some("abc d"));
        assert_eq!(req.header("x-jai-key"), Some("k1"));
        assert_eq!(req.json()["text"], "hi!");
        assert!(same_token("abc", "abc") && !same_token("abc", "abd") && !same_token("ab", "abc"));
        let (side, modules) = qr_matrix("https://192.168.1.20:8443/satellite").unwrap();
        assert_eq!(modules.len(), side * side);
        assert!(PAGE.contains("watchPosition") && !PAGE.contains("setItem(\"jai_satellite_key\""), "no script of the page holds a key");
    }

    /// The core of the pages is the HUD's own drawing, built apart: `tools/web.sh` after a change to it.
    #[test]
    fn the_pages_draw_the_core_the_hud_draws() {
        let sources = [
            include_str!("fft.rs"),
            include_str!("holo.rs"),
            include_str!("holo_brain.rs"),
            include_str!("holo_core.rs"),
            include_str!("holo_kit.rs"),
            include_str!("holo_mind.rs"),
            include_str!("holo_motion.rs"),
            include_str!("holo_theme.rs"),
            include_str!("holo_voice.rs"),
            include_str!("../web/src/lib.rs"),
        ];
        let now: String = ring::digest::digest(&ring::digest::SHA256, sources.concat().replace('\r', "").as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(include_str!("../assets/core.of").split_whitespace().next(), Some(now.as_str()), "the core changed: run tools/web.sh");
        assert!(CORE.starts_with(b"\0asm") && with_core(PAGE).contains("function JaiCore") && !with_core(PAGE).contains("/*core.js*/"));
    }

    #[tokio::test]
    async fn unauthenticated_upload_is_rejected_before_body_read() {
        let raw = b"POST /api/airdrop HTTP/1.1\r\nHost: x\r\nContent-Length: 1000000\r\n\r\n";
        let mut stream: &[u8] = raw;
        let error = read_request(&mut stream, |req| req.key() == "secret").await.err().unwrap();
        assert_eq!(error, "pairing key required");
        let mut conflicting: &[u8] = b"POST /api/chat HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nx";
        assert!(read_request(&mut conflicting, |_| true).await.is_err());
    }

    /// Without a key: the page, its themes, logging in and asking for an account (small bodies
    /// only); everything else needs Sir's key or an account's.
    #[tokio::test]
    async fn without_a_key_only_the_page_and_logging_in_are_open() {
        let nobody = |_: &Request| false;
        for raw in [&b"GET /satellite HTTP/1.1\r\n\r\n"[..], b"GET /api/themes HTTP/1.1\r\n\r\n", b"GET /tv HTTP/1.1\r\n\r\n", b"POST /api/login HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}", b"POST /api/signup HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}"] {
            let mut stream: &[u8] = raw;
            assert!(read_request(&mut stream, nobody).await.is_ok(), "{}", String::from_utf8_lossy(raw));
        }
        for raw in [&b"GET /api/state HTTP/1.1\r\n\r\n"[..], b"GET /tv/film?n=1 HTTP/1.1\r\n\r\n", b"GET /tv/plain?n=1 HTTP/1.1\r\n\r\n", b"GET /tv/events HTTP/1.1\r\n\r\n", b"POST /api/chat HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}", b"POST /api/login HTTP/1.1\r\nContent-Length: 5000\r\n\r\n", b"GET /satellite HTTP/1.1\r\nContent-Length: 9\r\n\r\n123456789"] {
            let mut stream: &[u8] = raw;
            assert_eq!(read_request(&mut stream, nobody).await.err().as_deref(), Some("pairing key required"), "{}", String::from_utf8_lossy(raw));
        }
        // Behind the tunnel the address the tunnel names counts (each knock is that address's).
        let mut stream: &[u8] = b"POST /api/login HTTP/1.1\r\nCF-Connecting-IP: 203.0.113.9\r\nContent-Length: 2\r\n\r\n{}";
        let req = read_request(&mut stream, nobody).await.unwrap();
        assert_eq!(req.from("127.0.0.1:5000".parse().unwrap()), "203.0.113.9");
        assert_eq!(req.from("192.168.1.7:5000".parse().unwrap()), "192.168.1.7");
        assert!(PAGE.contains("\"__JAI_THEME__\"") && PAGE.contains("/api/login") && PAGE.contains("/api/signup/finish"));
        // "J.A.I. for your Windows PC" is the newest setup on GitHub: nothing goes out of Sir's PC
        // (Sir, 2026-11-20).
        let mut stream: &[u8] = b"GET /install HTTP/1.1\r\n\r\n";
        let req = read_request(&mut stream, nobody).await.unwrap();
        let mut answer = Vec::new();
        assert!(open_to_anyone(&mut answer, &req, "", "192.168.1.7:5000".parse().unwrap(), true).await);
        let answer = String::from_utf8(answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 302 Found\r\n") && answer.contains(&format!("\r\nLocation: {}\r\n", crate::installer::SETUP)), "{answer}");
    }

    /// Sir's phone: his account logs it in, the browser keeps the key where no script reads it, and that alone lets it in:
    /// no key in a link, none sent along by another site's page, and none that was logged out.
    #[tokio::test]
    async fn his_phone_logs_in_once_and_no_link_opens_anything() {
        // (A name of its own: wrong passwords are counted by name, and other tests try some for theirs.)
        let dir = std::env::temp_dir().join(format!("jai_phone_login_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("jai_memory.db").to_string_lossy().to_string();
        crate::accounts::make_admin(&db, &crate::vault::Vault::open(&db).unwrap(), "Musterperson", "geheim123").unwrap();
        let ask = |head: String| async move {
            let mut stream: &[u8] = head.as_bytes();
            read_request(&mut stream, |_| true).await.unwrap()
        };
        let peer = "192.168.1.7:5000".parse().unwrap();
        let login = |password: &str| {
            let body = json!({ "name": "Musterperson", "password": password, "page": true }).to_string();
            ask(format!("POST /api/login HTTP/1.1\r\nUser-Agent: Mozilla/5.0 (iPhone)\r\nContent-Length: {}\r\n\r\n{body}", body.len()))
        };
        let mut answer = Vec::new();
        assert!(open_to_anyone(&mut answer, &login("falsch99").await, &db, peer, true).await);
        assert!(answer.starts_with(b"HTTP/1.1 403") && !String::from_utf8_lossy(&answer).contains("Set-Cookie"));
        let mut answer = Vec::new();
        assert!(open_to_anyone(&mut answer, &login("geheim123").await, &db, peer, false).await);
        assert!(answer.starts_with(b"HTTP/1.1 403"), "never in the clear");
        let mut answer = Vec::new();
        assert!(open_to_anyone(&mut answer, &login("geheim123").await, &db, peer, true).await);
        let answer = String::from_utf8(answer).unwrap();
        let kept = answer.split("Set-Cookie: ").nth(1).and_then(|line| line.split(';').next()).unwrap().to_string();
        assert!(answer.contains("; Secure; HttpOnly; SameSite=Strict\r\n") && kept.starts_with("__Host-jai="), "{answer}");
        let key = kept.trim_start_matches("__Host-jai=").to_string();
        assert!(key.len() == 64 && !answer.split("\r\n\r\n").nth(1).unwrap().contains(&key), "the page itself is not told");
        assert_eq!(crate::accounts::phones(&db)[0].label, "iPhone");
        let state = |more: String| ask(format!("GET /api/state HTTP/1.1\r\n{more}\r\n"));
        let token = "0123456789abcdef01234567";
        assert_eq!(caller(&state(format!("Cookie: other=1; {kept}\r\n")).await, token, &db), Some(Caller::Sir));
        assert_eq!(caller(&state(format!("X-JAI-Key: {token}\r\n")).await, token, &db), Some(Caller::Sir), "his iPhone app");
        for stranger in [String::new(), format!("Cookie: {kept}\r\nSec-Fetch-Site: cross-site\r\n"), format!("Cookie: __Host-jai={}\r\n", "0".repeat(64)), format!("X-JAI-Key: {key}\r\n")] {
            assert_eq!(caller(&state(stranger.clone()).await, token, &db), None, "{stranger}");
        }
        for link in [format!("/api/state?token={token}"), format!("/api/state?k={key}")] {
            assert_eq!(caller(&ask(format!("GET {link} HTTP/1.1\r\n\r\n")).await, token, &db), None, "{link}");
        }
        crate::accounts::phones_out(&db, |_| true).unwrap();
        assert_eq!(caller(&state(format!("Cookie: {kept}\r\n")).await, token, &db), None, "logged out");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
