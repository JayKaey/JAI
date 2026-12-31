//! J.A.I. as an app on Sir's Samsung TV: a tile of his own among its apps (Sir, 2026-12-30: "only one simple click and in
//! the best case it opens instantly"). One press and he is there; and he opens it himself in a second or two, where the
//! TV's browser takes its time and forgets his page.
//!
//! Samsung lets an app of one's own onto a TV in its developer mode, which Sir switches on there and which names this PC,
//! and since 2022 only with certificates of Samsung's for that very TV. So Sir signs in to Samsung once, on Samsung's own
//! page (his phone's page leads there): what Samsung shows then gets the two certificates (`certificate`) and is forgotten.
//! The keys, the package (`package`), its signatures (`signature`) and the line to the TV's developer port (`Line`) are
//! made here. The app itself is a frame around his page (`assets/tv_app`): all he shows still comes from this PC.

use crate::satellite::cert::{seq, tlv, COMMON_NAME, SUBJECT_ALT_NAME};
use crate::tv::Tv;
use crate::vault::Vault;
use base64::Engine;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey};
use rsa::sha2::{Digest, Sha512};
use rsa::signature::{SignatureEncoding, Signer};
use rsa::{pkcs1v15::SigningKey, RsaPrivateKey};
use serde_json::{json, Value};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tracing::{info, warn};

/// Where a Samsung TV in its developer mode takes apps from the one PC it names.
const DEVELOPER: u16 = 26101;
const NAME: &str = "JAI";
/// Samsung's authorities for these certificates, of 2025: the TV wants them beside the ones they made.
const AUTHOR_CA: &str = include_str!("../assets/samsung_author_ca.pem");
const TV_CA: &str = include_str!("../assets/samsung_tv_ca.pem");

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// A key made here (PKCS#8) and Samsung's certificate for it (DER), both as base64.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Paper {
    key: String,
    certificate: String,
}

/// What shows one TV that the app is Sir's: who made it, and that it is meant for that TV.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Papers {
    tv: String,
    author: Paper,
    distributor: Paper,
}

const VAULT: (&str, &str) = ("tv", "app_papers");
/// The TV turned these papers away: Samsung's sign-in is offered again.
static TURNED_AWAY: AtomicBool = AtomicBool::new(false);

fn papers(vault: &Vault) -> Option<Papers> {
    vault.secret(VAULT.0, VAULT.1).and_then(|kept| serde_json::from_str(&kept).ok())
}

/// The app's number on that TV, if he put it there.
pub fn on(tv: &Tv) -> Option<String> {
    let kept = crate::kit::get("tv", "app")?;
    (kept["tv"] == tv.mac.as_str()).then(|| kept["id"].as_str().map(str::to_string))?
}

// ---- what is asked of Samsung ------------------------------------------------------------------

/// What Samsung's page shows after the sign-in, as Sir pasted it: its pass, and the number of his account.
fn pass_in(pasted: &str) -> Option<(String, String)> {
    let said: String = pasted.chars().filter(|c| !c.is_control()).collect();
    let v: Value = serde_json::from_str(said.get(said.find('{')?..=said.rfind('}')?)?).ok()?;
    let of = |name: &str| v[name].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    Some((of("access_token")?, of("userId")?))
}

/// A request for a certificate (PKCS#10) in the name of `who`, for a key of ours; `about` stands in it as further names.
fn request(key: &RsaPrivateKey, who: &str, about: &[String]) -> Result<String, String> {
    const EXTENSIONS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x0E];
    const RSA_SHA512: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x0D];
    let subject = seq(&[tlv(0x31, &seq(&[tlv(0x06, COMMON_NAME), tlv(0x0C, who.as_bytes())]))]);
    let public = key.to_public_key().to_public_key_der().map_err(|e| e.to_string())?.into_vec();
    let more = if about.is_empty() {
        Vec::new()
    } else {
        let names = seq(&about.iter().map(|name| tlv(0x86, name.as_bytes())).collect::<Vec<_>>());
        seq(&[tlv(0x06, EXTENSIONS), tlv(0x31, &seq(&[seq(&[tlv(0x06, SUBJECT_ALT_NAME), tlv(0x04, &names)])]))])
    };
    let asked = seq(&[tlv(0x02, &[0]), subject, public, tlv(0xA0, &more)]);
    let signed = [&[0], &SigningKey::<Sha512>::new(key.clone()).sign(&asked).to_vec()[..]].concat();
    let whole = seq(&[asked, seq(&[tlv(0x06, RSA_SHA512), tlv(0x05, &[])]), tlv(0x03, &signed)]);
    Ok(format!("-----BEGIN CERTIFICATE REQUEST-----\n{}\n-----END CERTIFICATE REQUEST-----\n", folded(&B64.encode(whole), 64)))
}

fn folded(base64: &str, wide: usize) -> String {
    base64.as_bytes().chunks(wide).map(|line| std::str::from_utf8(line).unwrap_or("")).collect::<Vec<_>>().join("\n")
}

/// The certificate in a PEM text, as the bare base64 of it.
fn bare(pem: &str) -> Option<String> {
    let bare: String = pem.split("-----BEGIN CERTIFICATE-----").nth(1)?.split("-----END").next()?.split_whitespace().collect();
    B64.decode(&bare).ok()?;
    Some(bare)
}

/// Who made a certificate, and whose it is: the two names as they stand in it.
fn names(certificate: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    /// The body of the first part of `der`, and what comes after it.
    fn part(der: &[u8]) -> Option<(&[u8], &[u8])> {
        let (long, at) = match *der.get(1)? {
            short @ 0..=127 => (short as usize, 2),
            many => (der.get(2..2 + (many & 127) as usize)?.iter().fold(0, |long, byte| long << 8 | *byte as usize), 2 + (many & 127) as usize),
        };
        Some((der.get(at..at + long)?, &der[at + long..]))
    }
    let der = B64.decode(certificate).ok()?;
    // (The version, its number, how it is signed; then who made it, from when to when, whose it is.)
    let mut rest = part(part(&der)?.0)?.0;
    let mut parts = Vec::new();
    for _ in 0..6 {
        let (body, after) = part(rest)?;
        parts.push(body.to_vec());
        rest = after;
    }
    let whose = parts.pop()?;
    Some((parts.swap_remove(3), whose))
}

/// Asks Samsung for a certificate. (What its own tools for makers of TV apps ask, at the same place.)
async fn asks(at: &str, fields: &[(&str, &str)], request: &str) -> Result<String, String> {
    const LINE: &str = "jai-0f9a2c41d7";
    let mut body: String = fields.iter().map(|(name, value)| format!("--{LINE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")).collect();
    body += &format!("--{LINE}\r\nContent-Disposition: form-data; name=\"csr\"; filename=\"request.csr\"\r\nContent-Type: application/octet-stream\r\n\r\n{request}\r\n--{LINE}--\r\n");
    let asked = crate::tv::HTTP.post(format!("https://svdca.samsungqbe.com/apis/{at}")).header("Content-Type", format!("multipart/form-data; boundary={LINE}")).body(body);
    let answer = asked.timeout(Duration::from_secs(60)).send().await.map_err(|e| {
        warn!("[TV APP] {}", e.without_url());
        "Samsung doesn't answer me, Sir."
    })?;
    let status = answer.status().as_u16();
    info!("[TV APP] Samsung answers {status} at {at}");
    match status {
        200 => answer.text().await.map_err(|e| e.without_url().to_string()),
        401 => Err("Samsung's pass has run out, Sir. Its sign-in is wanted once more.".into()),
        403 => Err("Samsung hands out no more certificates for now, Sir. Tomorrow it does again.".into()),
        _ => Err(format!("Samsung gave me no certificate, Sir (its answer was {status}).")),
    }
}

/// New keys, and Samsung's certificates for them and that TV.
async fn new_papers(tv: &str, (token, account): (String, String)) -> Result<Papers, String> {
    let made = tokio::task::spawn_blocking(|| [(); 2].map(|_| RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048)));
    let [author, distributor] = made.await.map_err(|e| e.to_string())?;
    let (author, distributor) = (author.map_err(|e| e.to_string())?, distributor.map_err(|e| e.to_string())?);
    let kept = |key: &RsaPrivateKey, pem: &str, authority: &str| {
        let certificate = bare(pem).ok_or("Samsung's answer holds no certificate, Sir.")?;
        // (Another authority than the one that goes along with it: the TV would find no way from it to its own.)
        if names(&certificate).zip(bare(authority).as_deref().and_then(names)).is_none_or(|(mine, theirs)| mine.0 != theirs.1) {
            warn!("[TV APP] Samsung's certificate comes from an authority I don't know");
        }
        Ok::<_, String>(Paper { key: B64.encode(key.to_pkcs8_der().map_err(|e| e.to_string())?.as_bytes()), certificate })
    };
    let who = [("access_token", token.as_str()), ("user_id", &account), ("platform", "VD")];
    let author = kept(&author, &asks("v3/authors", &who, &request(&author, "J.A.I.", &[])?).await?, AUTHOR_CA)?;
    let wanted = request(&distributor, "TizenSDK", &["URN:tizen:packageid=".into(), format!("URN:tizen:deviceid={tv}")])?;
    let who = [&who[..], &[("privilege_level", "Public"), ("developer_type", "Individual")]].concat();
    // (The first makes the TV known to them, the second is the certificate.)
    if let Err(e) = asks("v1/distributors", &who, &wanted).await {
        info!("[TV APP] The TV was not made known: {e}");
    }
    let distributor = kept(&distributor, &asks("v3/distributors", &who, &wanted).await?, TV_CA)?;
    Ok(Papers { tv: tv.into(), author, distributor })
}

// ---- the package -------------------------------------------------------------------------------

/// What a signature says of itself, as it is hashed. (No blank anywhere: so it is its own canonical form.)
fn about(id: &str, role: &str) -> String {
    format!(
        "<Object xmlns=\"http://www.w3.org/2000/09/xmldsig#\" Id=\"prop\"><SignatureProperties xmlns:dsp=\"http://www.w3.org/2009/xmldsig-properties\"><SignatureProperty Id=\"profile\" Target=\"#{id}\"><dsp:Profile URI=\"http://www.w3.org/ns/widgets-digsig#profile\"></dsp:Profile></SignatureProperty><SignatureProperty Id=\"role\" Target=\"#{id}\"><dsp:Role URI=\"http://www.w3.org/ns/widgets-digsig#role-{role}\"></dsp:Role></SignatureProperty><SignatureProperty Id=\"identifier\" Target=\"#{id}\"><dsp:Identifier></dsp:Identifier></SignatureProperty></SignatureProperties></Object>"
    )
}

fn hash(bytes: &[u8]) -> String {
    B64.encode(Sha512::digest(bytes))
}

type Files = Vec<(&'static str, Vec<u8>)>;

/// The signature over `files` (XML-DSig as the W3C lays it down for widgets). Their names hold nothing a URI must escape.
fn signature(id: &str, role: &str, files: &Files, paper: &Paper, authority: &str) -> Result<String, String> {
    const HASHED: &str = "<DigestMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#sha512\"></DigestMethod>";
    const OPENS: &str = " xmlns=\"http://www.w3.org/2000/09/xmldsig#\"";
    let key = B64.decode(&paper.key).ok().and_then(|der| RsaPrivateKey::from_pkcs8_der(&der).ok()).ok_or("the key for the TV's app is broken")?;
    let (about, held) = (about(id, role), files.iter().map(|(name, bytes)| format!("<Reference URI=\"{name}\">{HASHED}<DigestValue>{}</DigestValue></Reference>", hash(bytes))).collect::<String>());
    let info = format!(
        "<SignedInfo{OPENS}><CanonicalizationMethod Algorithm=\"http://www.w3.org/2001/10/xml-exc-c14n#\"></CanonicalizationMethod><SignatureMethod Algorithm=\"http://www.w3.org/2001/04/xmldsig-more#rsa-sha512\"></SignatureMethod>{held}<Reference URI=\"#prop\"><Transforms><Transform Algorithm=\"http://www.w3.org/2006/12/xml-c14n11\"></Transform></Transforms>{HASHED}<DigestValue>{}</DigestValue></Reference></SignedInfo>",
        hash(about.as_bytes())
    );
    // (In short lines: a certificate in one long line is none to the TV, "Invalid format of certificate in signature".)
    let lines = |base64: &str| format!("\n{}\n", folded(base64, 76));
    let signed = lines(&B64.encode(SigningKey::<Sha512>::new(key).sign(info.as_bytes()).to_bytes()));
    let authority = lines(&bare(authority).ok_or("Samsung's authority is broken")?);
    // (What is hashed names its namespace itself; in the file it stands within the signature's.)
    Ok(format!(
        "<Signature{OPENS} Id=\"{id}\">{}<SignatureValue>{signed}</SignatureValue><KeyInfo><X509Data><X509Certificate>{}</X509Certificate><X509Certificate>{authority}</X509Certificate></X509Data></KeyInfo>{}</Signature>",
        info.replacen(OPENS, "", 1),
        lines(&paper.certificate),
        about.replacen(OPENS, "", 1)
    ))
}

/// `files` as a ZIP archive.
fn zip(files: &Files) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let packed = miniz_oxide::deflate::compress_to_vec(bytes, 8);
        // (Version 2.0, names in ASCII, deflated, 1 January 2026.)
        let mut head = [20u16, 0, 8, 0, (2026 - 1980) << 9 | 1 << 5 | 1].map(u16::to_le_bytes).concat();
        head.extend([crate::app_icon::crc32(bytes), packed.len() as u32, bytes.len() as u32].map(u32::to_le_bytes).concat());
        head.extend([name.len() as u16, 0].map(u16::to_le_bytes).concat());
        directory.extend([&b"PK\x01\x02\x14\0"[..], &head, &[0; 10], &(out.len() as u32).to_le_bytes(), name.as_bytes()].concat());
        out.extend([&b"PK\x03\x04"[..], &head, name.as_bytes(), &packed].concat());
    }
    let (at, count) = (out.len() as u32, files.len() as u16);
    out.extend_from_slice(&directory);
    out.extend([&b"PK\x05\x06\0\0\0\0"[..], &count.to_le_bytes(), &count.to_le_bytes(), &(directory.len() as u32).to_le_bytes(), &at.to_le_bytes(), &[0, 0]].concat());
    out
}

/// His core on black, as the TV's row of apps wants a picture.
fn picture() -> Vec<u8> {
    let (wide, high, size) = (512usize, 423usize, 384usize);
    let icon = crate::app_icon::render_icon_rgba(size as u32, &crate::app_icon::HIS);
    let mut out = [0u8, 0, 0, 255].repeat(wide * high);
    for (y, row) in icon.chunks(size * 4).enumerate() {
        for (x, dot) in row.chunks(4).enumerate() {
            let at = ((y + (high - size) / 2) * wide + x + (wide - size) / 2) * 4;
            for i in 0..3 {
                out[at + i] = (dot[i] as u32 * dot[3] as u32 / 255) as u8;
            }
        }
    }
    crate::app_icon::encode_png(wide as u32, high as u32, &out)
}

/// The app for that TV: a frame that looks for him at `places`, one after another.
fn package(package: &str, places: &[String], pass: &str, papers: &Papers) -> Result<Vec<u8>, String> {
    let [r, g, b] = crate::holo::theme().accent;
    let filled = |name: &str, text: &'static str| {
        crate::satellite::page_of(&format!("tv_app/{name}"), text).replace("__PACKAGE__", package).replace("__NAME__", NAME).replace("\"__PLACES__\"", &json!(places).to_string()).replace("__PASS__", pass).replace("__ACCENT__", &format!("#{r:02x}{g:02x}{b:02x}")).into_bytes()
    };
    let mut files: Files = vec![
        ("config.xml", filled("config.xml", include_str!("../assets/tv_app/config.xml"))),
        ("icon.png", picture()),
        ("index.html", filled("index.html", include_str!("../assets/tv_app/index.html"))),
        ("jai.css", filled("jai.css", include_str!("../assets/tv_app/jai.css"))),
        ("jai.js", filled("jai.js", include_str!("../assets/tv_app/jai.js"))),
    ];
    let author = signature("AuthorSignature", "author", &files, &papers.author, AUTHOR_CA)?;
    files.insert(0, ("author-signature.xml", author.into_bytes()));
    let distributor = signature("DistributorSignature", "distributor", &files, &papers.distributor, TV_CA)?;
    files.push(("signature1.xml", distributor.into_bytes()));
    Ok(zip(&files))
}

// ---- onto the TV -------------------------------------------------------------------------------

/// The line to its developer port: the frames of Android's debug bridge, a head of 24 bytes and what it carries. One thing
/// at a time, and each frame waits for the TV's nod.
struct Line {
    stream: TcpStream,
    most: usize,
    last: u32,
}

type Frame = ([u8; 4], u32, u32, Vec<u8>);

impl Line {
    async fn open(at: &str) -> io::Result<Self> {
        let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(at)).await??;
        let mut line = Self { stream, most: 4096, last: 0 };
        line.send(b"CNXN", 0x0100_0000, 4096, b"host::\0").await?;
        let (kind, _, most, _) = tokio::time::timeout(Duration::from_secs(5), line.hear()).await??;
        if &kind != b"CNXN" {
            return Err(io::Error::other(format!("it wants {}", String::from_utf8_lossy(&kind))));
        }
        line.most = if most == 0 { 4096 } else { line.most.min(most as usize) };
        Ok(line)
    }

    async fn send(&mut self, kind: &[u8; 4], from: u32, to: u32, body: &[u8]) -> io::Result<()> {
        let word = u32::from_le_bytes(*kind);
        let head = [word, from, to, body.len() as u32, body.iter().map(|b| *b as u32).sum(), !word].map(u32::to_le_bytes).concat();
        self.stream.write_all(&[&head, body].concat()).await
    }

    async fn hear(&mut self) -> io::Result<Frame> {
        let mut head = [0u8; 24];
        self.stream.read_exact(&mut head).await?;
        let word = |n: usize| u32::from_le_bytes([head[n * 4], head[n * 4 + 1], head[n * 4 + 2], head[n * 4 + 3]]);
        if word(3) > 1 << 20 {
            return Err(io::Error::other("a frame without end"));
        }
        let mut body = vec![0; word(3) as usize];
        self.stream.read_exact(&mut body).await?;
        Ok(([head[0], head[1], head[2], head[3]], word(1), word(2), body))
    }

    /// Opens one of its services: our number for it, and the TV's.
    async fn call(&mut self, service: &str) -> io::Result<(u32, u32)> {
        self.last += 1;
        let me = self.last;
        self.send(b"OPEN", me, 0, format!("{service}\0").as_bytes()).await?;
        loop {
            match self.hear().await? {
                (kind, far, to, _) if &kind == b"OKAY" && to == me => return Ok((me, far)),
                (kind, _, to, _) if &kind == b"CLSE" && to == me => return Err(io::Error::other(format!("it refuses {}", service.split(' ').next().unwrap_or("")))),
                _ => {}
            }
        }
    }

    /// The next frame of that service: what it says, or None for its end.
    async fn next(&mut self, (me, far): (u32, u32)) -> io::Result<Option<Frame>> {
        loop {
            let frame = self.hear().await?;
            if frame.2 != me {
                continue;
            }
            match &frame.0 {
                b"WRTE" => self.send(b"OKAY", me, far, &[]).await?,
                b"CLSE" => return Ok(None),
                _ => {}
            }
            return Ok(Some(frame));
        }
    }

    /// All it says to one order, within so many seconds.
    async fn ask(&mut self, service: &str, seconds: u64) -> io::Result<String> {
        let all = async {
            let at = self.call(service).await?;
            let mut said = Vec::new();
            while let Some((kind, _, _, body)) = self.next(at).await? {
                if &kind == b"WRTE" {
                    said.extend(body);
                }
            }
            Ok(String::from_utf8_lossy(&said).into_owned())
        };
        tokio::time::timeout(Duration::from_secs(seconds), all).await?
    }

    /// Puts a file there.
    async fn push(&mut self, path: &str, file: &[u8]) -> io::Result<()> {
        // (Sets with Tizen 9 were seen to choke on larger pieces.)
        const PIECE: usize = 1420;
        let record = |kind: &[u8; 4], n: usize, body: &[u8]| [&kind[..], &(n as u32).to_le_bytes(), body].concat();
        let spec = format!("{path},33188");
        let mut records = vec![record(b"SEND", spec.len(), spec.as_bytes())];
        records.extend(file.chunks(PIECE).map(|piece| record(b"DATA", piece.len(), piece)));
        records.push(record(b"DONE", chrono::Utc::now().timestamp() as usize, &[]));
        let all = async {
            let at = self.call("sync:").await?;
            let mut said = Vec::new();
            for piece in &records {
                for part in piece.chunks(self.most) {
                    self.send(b"WRTE", at.0, at.1, part).await?;
                    loop {
                        match self.next(at).await? {
                            Some((kind, _, _, body)) if &kind == b"WRTE" => said.extend(body),
                            Some(_) => break,
                            None => return Err(io::Error::other("it hung up")),
                        }
                    }
                }
            }
            while said.len() < 8 {
                match self.next(at).await? {
                    Some((_, _, _, body)) => said.extend(body),
                    None => break,
                }
            }
            if !said.starts_with(b"OKAY") {
                return Err(io::Error::other(String::from_utf8_lossy(said.get(8..).unwrap_or(&said)).into_owned()));
            }
            self.send(b"WRTE", at.0, at.1, &record(b"QUIT", 0, &[])).await?;
            self.send(b"CLSE", at.0, at.1, &[]).await
        };
        tokio::time::timeout(Duration::from_secs(60), all).await?
    }
}

/// The TV's number for its makers. (Some put a complaint of their own in front of it.)
fn number_in(said: &str) -> Option<&str> {
    said.split_whitespace().map(|word| word.trim_matches('\0')).rfind(|word| (10..=64).contains(&word.len()) && word.chars().all(|c| c.is_ascii_alphanumeric()) && word.chars().any(|c| c.is_ascii_digit() || c.is_ascii_uppercase()))
}

const REFUSED: &str = "The TV doesn't take Samsung's certificate any more, Sir. Its sign-in is wanted once more.";
const SHUT: &str = "The TV doesn't let me near, Sir. It does so in its developer mode alone, with this PC's address in it.";

/// Sends the package there and has it installed.
async fn install(line: &mut Line, package: &str, file: &[u8]) -> Result<(), String> {
    let hung_up = |e: io::Error| {
        warn!("[TV APP] {e}");
        "The TV hung up on me, Sir.".to_string()
    };
    let able = line.ask("capability:", 8).await.map_err(hung_up)?;
    let folder = able.split('\n').find_map(|entry| entry.split_once("sdk_toolpath:")).map_or("/home/owner/share/tmp/sdk_tools", |(_, folder)| folder.trim());
    let path = format!("{folder}/{package}.wgt");
    line.push(&path, file).await.map_err(hung_up)?;
    for last in [false, true] {
        let said = line.ask(&format!("shell:0 vd_appinstall {package} {path}"), 120).await.map_err(hung_up)?;
        if said.contains("install completed") {
            return Ok(());
        }
        let why = said.split(['\r', '\n']).rfind(|told| told.contains("fail")).unwrap_or(said.trim()).trim().to_string();
        warn!("[TV APP] The TV: {why}");
        // (Made with keys of before: that one goes first. It holds nothing of Sir's.)
        if !last && why.contains("-11]") {
            let gone = line.ask(&format!("shell:0 vd_appuninstall {package}"), 60).await.map_err(hung_up)?;
            info!("[TV APP] {}", gone.trim());
            continue;
        }
        return Err(if why.contains("-12]") || why.contains("118012") { REFUSED.into() } else { format!("The TV refused my app, Sir: {}", crate::crash_guard::clip(&why, 120)) });
    }
    Err(REFUSED.into())
}

/// Makes the app and puts it on Sir's TV, with what Samsung gave for his sign-in where the papers are still wanted.
async fn put_on(vault: &Vault, port: u16, pass: Option<(String, String)>) -> Result<(), String> {
    let tv = crate::tv::known().ok_or("No TV is connected yet, Sir.")?;
    if !crate::tv::is_on().await {
        return Err("Your TV is off, Sir.".into());
    }
    // (Where it answered just now.)
    let tv = crate::tv::known().unwrap_or(tv);
    let mut line = Line::open(&tv.at(DEVELOPER)).await.map_err(|e| {
        info!("[TV APP] {e}");
        SHUT
    })?;
    let said = line.ask("shell:0 getduid", 10).await.unwrap_or_default();
    let number = number_in(&said).ok_or("The TV doesn't tell me its number, Sir.")?;
    let papers = match (pass, papers(vault).filter(|papers| papers.tv == number)) {
        (Some(pass), _) => {
            now("Samsung is making the certificates");
            let new = new_papers(number, pass).await?;
            vault.set_secret(VAULT.0, VAULT.1, &serde_json::to_string(&new).map_err(|e| e.to_string())?)?;
            new
        }
        (None, Some(kept)) => kept,
        (None, None) => return Err("Samsung's sign-in is wanted first, Sir.".into()),
    };
    now("The app goes onto the TV");
    // (Its number stays the same: so a newer one takes the place of the one before.)
    let id = crate::kit::get("tv", "app_number").and_then(|kept| kept.as_str().map(str::to_string)).unwrap_or_else(|| {
        let new = format!("jai{}", &crate::streamdeck_bridge::new_token()[..7]);
        let _ = crate::kit::put("tv", "app_number", &json!(new));
        new
    });
    let places = [crate::tv::my_address(&tv).to_string(), crate::fleet::pc_name().to_lowercase()].map(|at| format!("http://{at}:{port}"));
    let file = package(&id, &places, &crate::tv::pass(), &papers)?;
    let there = install(&mut line, &id, &file).await;
    // (The papers are kept all the same: should the fault be another one, no new sign-in is wanted for the next try.)
    TURNED_AWAY.store(there.as_ref().is_err_and(|e| e == REFUSED), Ordering::Relaxed);
    there?;
    crate::kit::put("tv", "app", &json!({ "tv": tv.mac, "id": format!("{id}.{NAME}") }))?;
    info!("[TV APP] It is on {}", tv.name);
    opens(&tv, &format!("{id}.{NAME}"), true).await;
    Ok(())
}

/// Opens the app with that number. A TV that was only just switched on, or has only just got it (`new`), takes a while: it is
/// asked again, unless it says twice that it has no such app.
async fn opens(tv: &Tv, id: &str, new: bool) -> bool {
    let (began, mut gone) = (std::time::Instant::now(), 0);
    while began.elapsed() < Duration::from_secs(20) {
        if crate::tv::start(tv, id).await {
            return true;
        }
        let about = crate::tv::HTTP.get(format!("http://{}/api/v2/applications/{id}", tv.at(crate::tv::ABOUT))).timeout(Duration::from_secs(3)).send().await;
        gone += u8::from(about.is_ok_and(|about| about.status() == 404));
        if gone > 1 && !new {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    false
}

/// Opens it there. Should the TV have thrown it out meanwhile (some do when they are switched off), he puts it there anew.
pub async fn open(vault: &Vault, tv: &Tv, id: &str, port: u16) -> bool {
    if opens(tv, id, false).await {
        return true;
    }
    info!("[TV APP] It doesn't open: he puts it there once more");
    let there = put_on(vault, port, None).await.map_err(|e| info!("[TV APP] {e}")).is_ok();
    crate::crash_guard::lock(&WORK).0 = None;
    there
}

// ---- for the phone's page ----------------------------------------------------------------------

/// What he is doing about it, and how it ended last.
static WORK: Mutex<(Option<String>, Option<String>)> = Mutex::new((None, None));

fn now(what: &str) {
    crate::crash_guard::lock(&WORK).0 = Some(what.into());
}

/// How far it is: which TV, whether it lets this PC in, whether Samsung's papers are there and the app.
pub async fn state(vault: &Vault) -> Value {
    let Some(tv) = crate::tv::known() else { return json!({}) };
    let there = |path: String| async move { crate::tv::HTTP.get(path).timeout(Duration::from_secs(3)).send().await.ok()?.json::<Value>().await.ok() };
    let (me, at) = (crate::tv::my_address(&tv).to_string(), tv.at(crate::tv::ABOUT));
    let said = there(format!("http://{at}/api/v2/")).await.unwrap_or_default();
    let app = match on(&tv) {
        Some(id) => there(format!("http://{at}/api/v2/applications/{id}")).await.is_some_and(|app| app["id"] == id.as_str()),
        None => false,
    };
    let (doing, ended) = crate::crash_guard::lock(&WORK).clone();
    json!({
        "tv": tv.name, "me": me, "on": said["device"].is_object(), "app": app, "papers": papers(vault).is_some() && !TURNED_AWAY.load(Ordering::Relaxed), "doing": doing, "ended": ended,
        "open": said["device"]["developerMode"] == "1" && said["device"]["developerIP"] == me.as_str(), "other": said["device"]["developerMode"] == "1" && said["device"]["developerIP"] != me.as_str(),
    })
}

/// Goes to work; `pasted` is what Samsung's page showed after the sign-in. The page asks how it went (`state`), and an
/// order by word is told.
pub fn begin(vault: Vault, port: u16, pasted: &str, by_word: bool) -> Result<(), String> {
    let pass = pass_in(pasted);
    if pass.is_none() && !pasted.trim().is_empty() {
        return Err("That isn't all of what Samsung shows, Sir: it begins with { and ends with }.".into());
    }
    let mut work = crate::crash_guard::lock(&WORK);
    if work.0.is_some() {
        return Ok(());
    }
    *work = (Some("He looks at the TV".into()), None);
    drop(work);
    tokio::spawn(async move {
        let ended = put_on(&vault, port, pass).await;
        if let Err(e) = &ended {
            warn!("[TV APP] {e}");
            if by_word {
                crate::kit_games::alert(e.clone());
            }
        }
        *crate::crash_guard::lock(&WORK) = (None, Some(ended.err().unwrap_or_else(|| "He is an app on your TV now.".into())));
    });
    Ok(())
}

/// "Put yourself on my TV as an app": at once where all is there, else what is still missing.
pub async fn order(vault: &Vault, port: u16) -> Result<String, String> {
    let at = state(vault).await;
    let me = at["me"].as_str().unwrap_or("");
    if at["tv"].is_null() {
        return Err("No TV is connected yet, Sir.".into());
    }
    if at["on"] != true {
        return Err("Your TV is off, Sir.".into());
    }
    if at["open"] != true {
        return Ok(crate::kit::say(
            format!("Your TV takes an app of mine in its developer mode alone:\n1. On the TV: Apps, then App Settings at the very bottom.\n2. 12345 opens a small window there.\n3. Developer mode: On. The address: {me}.\n4. The TV off and on again."),
            "Your TV takes an app of mine in its developer mode alone, Sir. How it is switched on stands on the board.",
        ));
    }
    if at["papers"] != true {
        return Ok(crate::kit::say(
            "Samsung lets an app onto your TV once you have signed in there. My page for your phone leads you to it: Control, TV.",
            "Samsung wants to know you first, Sir. My page for your phone leads you to its sign-in, beside the TV.",
        ));
    }
    begin(vault.clone(), port, "", true)?;
    Ok("I'm on my way onto the TV, Sir.".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn made_up() -> Papers {
        let key = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
        let paper = Paper { key: B64.encode(key.to_pkcs8_der().unwrap().as_bytes()), certificate: bare(TV_CA).unwrap() };
        Papers { tv: "MUSTERTV12345".into(), author: paper.clone(), distributor: paper }
    }

    #[test]
    fn a_signature_speaks_samsungs_words() {
        // (What the signers of others hash to as well.)
        assert_eq!(hash(about("AuthorSignature", "author").as_bytes()), "aXbSAVgmAz0GsBUeZ1UmNDRrxkWhDUVGb45dZcNRq429wX3X+x6kaXT3NdNDTSNVTU+ypkysPMGvQY10fG1EWQ==");
        assert_eq!(hash(about("DistributorSignature", "distributor").as_bytes()), "/r5npk2VVA46QFJnejgONBEh4BWtjrtu9x/IFeLksjWyGmB/cMWKSJWQl7aU3YRQRZ3AesG8gF7qGyvKX9Snig==");
        for (authority, maker, whose) in [(AUTHOR_CA, "Tizen Developers Root Class", "Samsung VD Author CA"), (TV_CA, "VD DEVELOPER Public Root Class", "VD DEVELOPER Public CA Class")] {
            let names = names(&bare(authority).unwrap()).unwrap();
            for (name, wanted) in [(names.0, maker), (names.1, whose)] {
                assert!(String::from_utf8_lossy(&name).contains(wanted), "{wanted}");
            }
        }
        // (A TV reads a certificate in short lines alone.)
        let files: Files = vec![("index.html", b"<p>hello</p>".to_vec())];
        let signed = signature("AuthorSignature", "author", &files, &made_up().author, AUTHOR_CA).unwrap();
        for long in signed.split("<X509Certificate>").skip(1).map(|rest| rest.split("</").next().unwrap()) {
            assert!(long.starts_with('\n') && long.ends_with('\n') && long.lines().count() > 15 && long.lines().all(|line| line.len() <= 76), "{long}");
        }
    }

    #[test]
    fn the_package_holds_each_file_and_both_signatures() {
        let papers = made_up();
        let file = package("jai1234567", &["http://192.0.2.1:8443".into()], "abc", &papers).unwrap();
        let held = crate::mesh_io::unzip(&file).unwrap();
        let of = |name: &str| held.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("{name}")).1.clone();
        let (author, whole) = (String::from_utf8(of("author-signature.xml")).unwrap(), String::from_utf8(of("signature1.xml")).unwrap());
        for name in ["config.xml", "icon.png", "index.html", "jai.css", "jai.js"] {
            let line = format!("<Reference URI=\"{name}\"><DigestMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#sha512\"></DigestMethod><DigestValue>{}</DigestValue></Reference>", hash(&of(name)));
            assert!(author.contains(&line) && whole.contains(&line), "{name}");
        }
        assert!(whole.contains(&hash(author.as_bytes())) && !author.contains("signature1.xml"));
        assert!(roxmltree::Document::parse(&whole).is_ok() && roxmltree::Document::parse(&author).is_ok());
        let config = String::from_utf8(of("config.xml")).unwrap();
        assert!(config.contains("id=\"jai1234567.JAI\"") && config.contains("package=\"jai1234567\"") && roxmltree::Document::parse(&config).is_ok());
        let script = String::from_utf8(of("jai.js")).unwrap();
        assert!(script.contains("[\"http://192.0.2.1:8443\"]") && script.contains("\"abc\"") && !script.contains("__"));
        // The signature is that of the signed part, with its namespace written into it.
        use rsa::signature::Verifier;
        let key = RsaPrivateKey::from_pkcs8_der(&B64.decode(&papers.author.key).unwrap()).unwrap();
        let info = &author[author.find("<SignedInfo>").unwrap()..author.find("<SignatureValue>").unwrap()].replacen("<SignedInfo>", "<SignedInfo xmlns=\"http://www.w3.org/2000/09/xmldsig#\">", 1);
        let signed = B64.decode(author.split("<SignatureValue>").nth(1).unwrap().split('<').next().unwrap().replace('\n', "")).unwrap();
        rsa::pkcs1v15::VerifyingKey::<Sha512>::new(key.to_public_key()).verify(info.as_bytes(), &rsa::pkcs1v15::Signature::try_from(&signed[..]).unwrap()).unwrap();
    }

    #[test]
    fn a_request_names_the_tv_and_is_signed() {
        use rsa::signature::Verifier;
        let key = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
        let pem = request(&key, "TizenSDK", &["URN:tizen:packageid=".into(), "URN:tizen:deviceid=MUSTERTV12345".into()]).unwrap();
        let whole = B64.decode(pem.lines().filter(|line| !line.starts_with('-')).collect::<String>()).unwrap();
        let holds = |what: &[u8]| whole.windows(what.len()).any(|w| w == what);
        assert!(holds(b"URN:tizen:deviceid=MUSTERTV12345") && holds(b"TizenSDK"));
        // (Outside a head of four bytes; the signed part has one too; the signature is the last 256 bytes.)
        let signed = &whole[4..8 + u16::from_be_bytes([whole[6], whole[7]]) as usize];
        rsa::pkcs1v15::VerifyingKey::<Sha512>::new(key.to_public_key()).verify(signed, &rsa::pkcs1v15::Signature::try_from(&whole[whole.len() - 256..]).unwrap()).unwrap();
        println!("{pem}{}", request(&key, "J.A.I.", &[]).unwrap());
    }

    #[test]
    fn what_samsung_shows_is_read_as_it_was_pasted() {
        let shown = "{\"access_token\":\"abc\",\"token_type\":\"bearer\",\"userId\":\"mustermann1\",\"inputEmailID\":\"max@example.com\"}";
        let wanted = Some(("abc".to_string(), "mustermann1".to_string()));
        assert_eq!(pass_in(shown), wanted);
        assert_eq!(pass_in(&format!("  code: {}\n", shown.replace(",\"user", ",\r\n\"user"))), wanted);
        for none in ["", "hello", "{}", "{\"access_token\":\"\",\"userId\":\"x\"}", "}{"] {
            assert_eq!(pass_in(none), None, "{none}");
        }
        assert_eq!(number_in("Failed open device: Operation not permitted\r\n2ABCDEFGHIJKL\r\r\n"), Some("2ABCDEFGHIJKL"));
        assert_eq!(number_in("closed\n"), None);
    }

    /// A TV that takes an app as a real one does: frame by frame, each waited for.
    pub(crate) async fn a_tv(stream: TcpStream) -> (Vec<String>, Vec<u8>) {
        let mut far = Line { stream, most: 4096, last: 0 };
        let (mut asked, mut file, mut held, mut refusals) = (Vec::new(), Vec::new(), Vec::new(), 1);
        while let Ok((kind, from, to, body)) = far.hear().await {
            match &kind {
                b"CNXN" => far.send(b"CNXN", 0x0200_0000, 262_044, b"device::MUSTER::0\0").await.unwrap(),
                b"OPEN" => {
                    let service = String::from_utf8_lossy(&body).trim_end_matches('\0').to_string();
                    far.send(b"OKAY", 900 + from, from, &[]).await.unwrap();
                    let answer = match service.as_str() {
                        "capability:" => "\x20\0profile_name:tv\nsdk_toolpath:/tmp/tools\n",
                        "shell:0 getduid" => "MUSTERTV12345\r\n",
                        s if s.contains("vd_appinstall") && std::mem::take(&mut refusals) > 0 => "app_id[jai1234567] install failed[118, -11], reason: Author certificate not match\n",
                        s if s.contains("vd_appinstall") => "app_id[jai1234567] installing[90]\napp_id[jai1234567] install completed\n",
                        s if s.contains("vd_appuninstall") => "app_id[jai1234567] uninstall completed\n",
                        _ => "",
                    };
                    if !answer.is_empty() {
                        far.send(b"WRTE", 900 + from, from, answer.as_bytes()).await.unwrap();
                        assert_eq!(&far.hear().await.unwrap().0, b"OKAY");
                        far.send(b"CLSE", 900 + from, from, &[]).await.unwrap();
                    }
                    asked.push(service);
                }
                b"WRTE" => {
                    assert!(body.len() <= 4096);
                    far.send(b"OKAY", to, from, &[]).await.unwrap();
                    held.extend(body);
                    while held.len() >= 8 {
                        let n = u32::from_le_bytes([held[4], held[5], held[6], held[7]]) as usize;
                        match &held[..4] {
                            b"DONE" => {
                                far.send(b"WRTE", to, from, b"OKAY\0\0\0\0").await.unwrap();
                                held.drain(..8);
                            }
                            b"QUIT" => drop(held.drain(..8)),
                            kind if held.len() >= 8 + n => {
                                if kind == b"DATA" {
                                    file.extend_from_slice(&held[8..8 + n]);
                                }
                                held.drain(..8 + n);
                            }
                            _ => break,
                        }
                    }
                }
                _ => {}
            }
        }
        (asked, file)
    }

    /// Switched on a moment ago it refuses at first, and has the app all the same; one that threw it out says so.
    #[tokio::test]
    async fn a_tv_that_is_still_starting_is_asked_again() {
        for has in [true, false] {
            let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tv = Tv { ip: door.local_addr().unwrap().to_string(), ..Tv::default() };
            let far = tokio::spawn(async move {
                for asked in 0.. {
                    let (mut tcp, _) = door.accept().await.unwrap();
                    let mut head = [0u8; 1024];
                    let n = tokio::io::AsyncReadExt::read(&mut tcp, &mut head).await.unwrap();
                    let word = match (head[..n].starts_with(b"POST"), has) {
                        (true, true) if asked > 2 => "200 OK",
                        (true, _) => "500 Not yet",
                        (_, true) => "200 OK",
                        _ => "404 Not Found",
                    };
                    tokio::io::AsyncWriteExt::write_all(&mut tcp, format!("HTTP/1.1 {word}\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}").as_bytes()).await.unwrap();
                }
            });
            assert_eq!(opens(&tv, "jai1234567.JAI", false).await, has);
            far.abort();
        }
    }

    #[tokio::test]
    async fn the_app_goes_onto_a_tv() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap().to_string();
        let tv = tokio::spawn(async move { a_tv(listener.accept().await.unwrap().0).await });
        let file = package("jai1234567", &["http://192.0.2.1:8443".into()], "abc", &made_up()).unwrap();
        let mut line = Line::open(&at).await.unwrap();
        assert_eq!(number_in(&line.ask("shell:0 getduid", 5).await.unwrap()), Some("MUSTERTV12345"));
        install(&mut line, "jai1234567", &file).await.unwrap();
        drop(line);
        let (asked, arrived) = tv.await.unwrap();
        assert!(arrived == file, "{} of {} bytes", arrived.len(), file.len());
        // Refused for keys of before: the old one goes, and it is taken.
        let install = "shell:0 vd_appinstall jai1234567 /tmp/tools/jai1234567.wgt";
        assert_eq!(asked, ["shell:0 getduid", "capability:", "sync:", install, "shell:0 vd_appuninstall jai1234567", install]);
    }

    /// `JAI_TRIAL_DB=<the memory of a hidden trial>`: made-up papers for the pretended TV, where Samsung's would lie.
    #[test]
    #[ignore = "writes into the memory of a trial"]
    fn a_trial_gets_papers() {
        let db = std::env::var("JAI_TRIAL_DB").unwrap_or_default();
        assert!(db.contains("/f/") && !db.contains(".local/share"), "a trial's memory alone");
        Vault::open(&db).unwrap().set_secret(VAULT.0, VAULT.1, &serde_json::to_string(&made_up()).unwrap()).unwrap();
    }

    /// On a real TV in its developer mode: it must refuse the made-up papers for what they are, and for nothing else.
    /// JAI_TV_APP=<its address> cargo test --release a_real_tv_refuses -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn a_real_tv_refuses_made_up_papers() {
        let Ok(at) = std::env::var("JAI_TV_APP") else { return };
        let mut line = Line::open(&format!("{at}:{DEVELOPER}")).await.unwrap();
        assert!(number_in(&line.ask("shell:0 getduid", 5).await.unwrap()).is_some());
        let file = package("jai0trial0", &["http://192.0.2.1:8443".into()], "abc", &made_up()).unwrap();
        println!("a package of {} bytes: {:?}", file.len(), install(&mut line, "jai0trial0", &file).await);
    }
}
