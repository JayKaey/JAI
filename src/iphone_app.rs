//! J.A.I.'s own app on Sir's iPhone and iPad (`ios/`), put there from this PC and kept there by it (Sir, 2027-01-01: "like an
//! app on my phone but without the refresh every few days").
//!
//! An Apple ID that pays nothing may put apps of its own on its own devices, and Apple signs each for seven days. So Sir
//! plugs the phone in once, lets it trust this PC and signs in at Apple in J.A.I.'s window; from then on this PC renews the
//! signature over the Wi-Fi at home while half of it is left (`renew`: a new profile, nothing is installed anew), and
//! puts each new version there while the app is closed. What the sign-in leaves is kept sealed (`vault`), the password is
//! not: it is forgotten as soon as Apple has answered. Apple wants to hear from a Mac; what a Mac would say of itself
//! comes from a helper on the web (`anisette`), which gets no name and no password.

use crate::config::ConfigStore;
use crate::vault::Vault;
use base64::Engine;
use idevice::amfi::AmfiClient;
use idevice::lockdown::LockdownClient;
use idevice::misagent::MisagentClient;
use idevice::pairing_file::PairingFile;
use idevice::provider::{IdeviceProvider, TcpProvider};
use idevice::usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection};
use idevice::{IdeviceError, IdeviceService};
use isideload::anisette::remote_v3::{RemoteV3AnisetteProvider, DEFAULT_ANISETTE_V3_URL};
use isideload::auth::apple_account::{AppleAccount, TwoFactorCallbackParams, TwoFactorCallbackResponse};
use isideload::dev::developer_session::{AppIdsApi, DeveloperSession, DevicesApi};
use isideload::sideload::builder::{ExtensionsBehavior, ExtensionsBehaviorSelection, MaxCertsBehavior, SideloaderBuilder, TeamSelection};
use isideload::util::callbacks::{ExtensionsBehaviorCallbackFuture, MaxCertsCallbackFuture};
use isideload::util::storage::SideloadingStorage;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;
use tracing::{info, warn};

const KEPT: &str = "iphone_app";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
/// His app's name among Apple's; the signer puts the team's behind it.
const BUNDLE: &str = "io.github.jaykaey.jai";
/// Half a signature's life: from then on it is renewed at the first chance.
const SOON: i64 = 4 * 86_400;
/// Apple's port for the PC a phone trusts, on the cable and in the Wi-Fi.
const LOCKDOWN: u16 = 62078;

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One of Sir's phones with the app on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phone {
    pub udid: String,
    /// What Sir calls it, and "iPhone" or "iPad".
    pub name: String,
    pub kind: String,
    /// The version of the app there.
    pub app: String,
    /// Until when its signature holds (s since 1970).
    pub until: i64,
    /// Where it was last in this network.
    pub at: String,
}

impl Phone {
    fn keep(&self) {
        let _ = crate::kit::put(KEPT, &self.udid, &json!(self));
    }
}

pub fn phones() -> Vec<Phone> {
    crate::kit::list(KEPT).into_iter().filter_map(|(_, kept, _)| serde_json::from_value(kept).ok()).collect()
}

// ---- what the window shows, and what Sir answers in it ----

/// What he waits for.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Wants {
    #[default]
    Nothing,
    /// The phone asks whether it may trust this PC.
    Trust,
    /// Sir's Apple ID. (Why it is asked again.)
    Account(String),
    /// The six figures Apple sent: to his devices, or to one of these numbers (its id, its last figures).
    Code { numbers: Vec<(u32, String)>, wrong: bool },
    /// Something only he can do on the phone, one line each.
    Hand(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub doing: String,
    /// How much of it is done (0 to 1).
    pub part: f32,
    pub wants: Wants,
}

pub enum Reply {
    Account(String, String),
    Code(String),
    /// Apple is to send the figures to this number.
    Sms(u32),
}

static WORK: Mutex<Option<Work>> = Mutex::new(None);
static ASKED: Mutex<Option<oneshot::Sender<Reply>>> = Mutex::new(None);
static ENDED: Mutex<String> = Mutex::new(String::new());

/// What goes on now; None: nothing.
pub fn work() -> Option<Work> {
    lock(&WORK).clone()
}

/// Why the last one ended, where it did not go well.
pub fn fault() -> String {
    lock(&ENDED).clone()
}

fn says(doing: &str, part: f32) {
    info!("[IPHONE APP] {doing}");
    if let Some(work) = lock(&WORK).as_mut() {
        (work.doing, work.part, work.wants) = (doing.to_string(), part, Wants::Nothing);
    }
    crate::gui::refresh();
}

fn wants(what: Wants) {
    if let Some(work) = lock(&WORK).as_mut() {
        work.wants = what;
    }
    crate::gui::refresh();
}

/// What Sir typed, to whoever waits for it.
pub fn answer(reply: Reply) {
    if let Some(to) = lock(&ASKED).take() {
        wants(Wants::Nothing);
        let _ = to.send(reply);
    }
}

async fn ask(what: Wants) -> Result<Reply, String> {
    let (to, from) = oneshot::channel();
    *lock(&ASKED) = Some(to);
    wants(what);
    tokio::time::timeout(Duration::from_secs(900), from).await.map_err(|_| "Nobody answered, so I stopped.".to_string())?.map_err(|_| "I stopped.".to_string())
}

/// Ends what goes on: what is asked for is not wanted any more.
pub fn stop() {
    lock(&ASKED).take();
}

// ---- Apple ----

/// What the signer keeps between two times (its key, the certificate, the helper's made-up number): sealed.
struct Shelf(Vault);

impl SideloadingStorage for Shelf {
    fn store(&self, key: &str, value: &str) -> Result<(), Report> {
        self.0.set_secret(KEPT, &format!("shelf:{key}"), value).map_err(|e| rootcause::report!(e).into())
    }
    fn retrieve(&self, key: &str) -> Result<Option<String>, Report> {
        Ok(self.0.secret(KEPT, &format!("shelf:{key}")))
    }
    fn delete(&self, key: &str) -> Result<bool, Report> {
        let name = format!("shelf:{key}");
        let was = self.0.has_secret(KEPT, &name);
        self.0.clear_secret(KEPT, &name);
        Ok(was)
    }
}

/// What went wrong at Apple or on the phone, in a sentence.
fn plain(what: impl std::fmt::Display) -> String {
    let all = what.to_string();
    warn!("[IPHONE APP] {all}");
    let has = |words: &[&str]| words.iter().any(|w| all.contains(w));
    if has(&["429", "Too Many Requests"]) {
        return "Apple asks for a pause. I try again tomorrow.".into();
    }
    if has(&["-20101", "-22406", "-22421", "incorrect"]) {
        return "Apple doesn't know that name with that password.".into();
    }
    if has(&["-20209", "locked"]) {
        return "Apple has locked that Apple ID: it has to be unlocked at iforgot.apple.com first.".into();
    }
    // (An Apple ID that never made an app has no team yet: Apple makes it one at the first visit there.)
    if has(&["agreement", "Agreement", "No developer teams", "no teams", "No teams"]) {
        return "Apple wants to know this Apple ID as a developer's first, free of charge: sign in once at developer.apple.com/account and accept the agreement.".into();
    }
    if has(&["certificate"]) && has(&["maximum", "limit", "already have"]) {
        return "That Apple ID has no certificate left: another program (AltStore, Xcode) holds them.".into();
    }
    if has(&["maximum number of app", "App ID limit", "10 App IDs"]) {
        return "That Apple ID made ten apps within a week, which is all Apple allows. It goes on in a few days.".into();
    }
    if has(&["ApplicationVerificationFailed", "0xe8008"]) {
        return "The phone did not take the signature.".into();
    }
    all.lines().next().unwrap_or("It did not work.").trim_start_matches(['\u{25CF}', '\u{25CB}', ' ']).to_string()
}

type Loader = isideload::sideload::sideloader::Sideloader<fn(Vec<isideload::dev::certificates::DevelopmentCertificate>) -> MaxCertsCallbackFuture, fn(&[isideload::sideload::bundle::Bundle]) -> ExtensionsBehaviorCallbackFuture>;

fn loader(vault: &Vault, session: DeveloperSession, email: String) -> Loader {
    SideloaderBuilder::new(session, email)
        .team_selection(TeamSelection::First)
        .max_certs_behavior(MaxCertsBehavior::Error)
        .extensions_behavior(ExtensionsBehaviorSelection::Fixed(ExtensionsBehavior::ReuseMain))
        .storage(Box::new(Shelf(vault.clone())))
        .machine_name("J.A.I.".into())
        .build()
}

/// Whose Apple ID signs, where one is known.
pub fn account(vault: &Vault) -> Option<String> {
    serde_json::from_str::<Value>(&vault.secret(KEPT, "account")?).ok()?["email"].as_str().map(str::to_string)
}

/// Forgets the sign-in. (The app on the phones runs on until its signature ends.)
pub fn forget_account(vault: &Vault) {
    vault.clear_secret(KEPT, "account");
}

/// What says for him what a Mac would say of itself.
fn helper(vault: &Vault) -> Result<RemoteV3AnisetteProvider, String> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // (The signer's own web client takes the program's, and ends the program where there is none.)
        let _ = crate::ws_client::provider().install_default();
        let _ = isideload::init();
    });
    RemoteV3AnisetteProvider::new(DEFAULT_ANISETTE_V3_URL, Box::new(Shelf(vault.clone())), "0".into()).map_err(plain)
}

/// Signed in at Apple: by what the last sign-in left, else (`asks`) by asking Sir.
async fn session(vault: &Vault, asks: bool) -> Result<(DeveloperSession, String), String> {
    let mut why = String::new();
    if let Some(kept) = vault.secret(KEPT, "account").and_then(|kept| serde_json::from_str::<Value>(&kept).ok()) {
        let email = kept["email"].as_str().unwrap_or_default().to_string();
        let papers = kept["papers"].as_str().and_then(|xml| plist::from_bytes(xml.as_bytes()).ok());
        let mut account = AppleAccount::builder(&email).anisette_provider(helper(vault)?).err_429_retries(None).build().await.map_err(plain)?;
        account.spd = papers;
        match DeveloperSession::from_account(&mut account).await {
            Ok(session) => return Ok((session, email)),
            Err(e) if !asks => return Err(plain(e)),
            Err(e) => why = plain(e),
        }
    }
    if !asks {
        return Err("I am not signed in at Apple any more.".into());
    }
    loop {
        let Reply::Account(email, password) = ask(Wants::Account(why)).await? else { return Err("I stopped.".into()) };
        says("Signing in at Apple", 0.1);
        let mut account = AppleAccount::builder(email.trim()).anisette_provider(helper(vault)?).err_429_retries(None).build().await.map_err(plain)?;
        let signed = account.login(&password, second).await;
        drop(password);
        match signed {
            Ok(()) => {}
            Err(e) => {
                why = plain(e);
                // (Asked again and again, Apple locks the account.)
                if why.contains("pause") || why.contains("locked") {
                    return Err(why);
                }
                continue;
            }
        }
        let session = DeveloperSession::from_account(&mut account).await.map_err(plain)?;
        let mut xml = Vec::new();
        if let Some(papers) = &account.spd {
            let _ = plist::to_writer_xml(&mut xml, papers);
        }
        vault.set_secret(KEPT, "account", &json!({ "email": email.trim(), "papers": String::from_utf8_lossy(&xml) }).to_string())?;
        return Ok((session, email.trim().to_string()));
    }
}

/// Apple wants to know by a second way that it is Sir.
async fn second(asked: TwoFactorCallbackParams) -> Result<TwoFactorCallbackResponse, Report> {
    let numbers = asked.numbers.iter().map(|n| (n.id, n.last_two_digits.clone())).collect();
    Ok(match ask(Wants::Code { numbers, wrong: asked.last_error.is_some() }).await {
        Ok(Reply::Code(code)) => TwoFactorCallbackResponse::SubmitCode(code.chars().filter(char::is_ascii_digit).collect()),
        Ok(Reply::Sms(id)) => TwoFactorCallbackResponse::SendSms(id),
        _ => TwoFactorCallbackResponse::Abort,
    })
}

// ---- the phone ----

async fn mux() -> Result<UsbmuxdConnection, String> {
    UsbmuxdConnection::default().await.map_err(|_| {
        if cfg!(windows) { "This PC can't talk to an iPhone yet: Apple's own app Apple Devices, from the Microsoft Store, brings what is missing.".to_string() } else { "No iPhone is connected by cable. (The package usbmuxd speaks with it.)".to_string() }
    })
}

/// The phones on the cable: each by its number, with the name where it trusts this PC or says it anyway.
pub async fn on_cable() -> Vec<(String, String, String)> {
    let Ok(mut mux) = mux().await else { return Vec::new() };
    let mut all = Vec::new();
    for device in mux.get_devices().await.unwrap_or_default().into_iter().filter(|d| d.connection_type == Connection::Usb) {
        let provider = device.to_provider(UsbmuxdAddr::default(), "J.A.I.");
        let (mut name, mut kind) = (String::new(), String::new());
        if let Ok(mut door) = LockdownClient::connect(&provider).await {
            let mut value = async |of: &str| door.get_value(Some(of), None).await.ok().and_then(|v| v.as_string().map(str::to_string)).unwrap_or_default();
            (name, kind) = (value("DeviceName").await, value("DeviceClass").await);
        }
        all.push((device.udid, name, kind));
    }
    all
}

/// … for the window: as it was a moment ago, and looked at again every two seconds while it is asked for.
pub fn cable(rt: &tokio::runtime::Handle) -> Vec<(String, String, String)> {
    type Looked = (Option<std::time::Instant>, Vec<(String, String, String)>);
    static LOOKED: Mutex<Looked> = Mutex::new((None, Vec::new()));
    let mut looked = lock(&LOOKED);
    if !crate::platform::hands_off() && looked.0.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
        looked.0 = Some(std::time::Instant::now() + Duration::from_secs(20));
        rt.spawn(async {
            let all = on_cable().await;
            *lock(&LOOKED) = (Some(std::time::Instant::now()), all);
        });
    }
    looked.1.clone()
}

/// The way to a phone: over the cable, else through the Wi-Fi to where it was last.
enum Way {
    Cable(idevice::provider::UsbmuxdProvider),
    Air(TcpProvider),
}

async fn way(vault: &Vault, phone: &Phone) -> Option<Way> {
    if let Ok(mut mux) = mux().await {
        if let Ok(device) = mux.get_device(&phone.udid).await {
            return Some(Way::Cable(device.to_provider(UsbmuxdAddr::default(), "J.A.I.")));
        }
    }
    let at: IpAddr = phone.at.parse().ok()?;
    let there = tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect((at, LOCKDOWN))).await;
    there.ok()?.ok()?;
    let papers = B64.decode(vault.secret(KEPT, &format!("pair:{}", phone.udid))?).ok()?;
    Some(Way::Air(TcpProvider { addr: at, scope_id: None, pairing_file: PairingFile::from_bytes(&papers).ok()?, label: "J.A.I.".into() }))
}

/// The phone lets this PC in: by the papers of an earlier time, else it asks Sir, on its screen.
async fn trusted(vault: &Vault, udid: &str) -> Result<idevice::provider::UsbmuxdProvider, String> {
    let mut mux = mux().await?;
    let device = mux.get_device(udid).await.map_err(|_| "The iPhone is no longer on the cable.")?;
    let provider = device.to_provider(UsbmuxdAddr::default(), "J.A.I.");
    let goes = |papers: PairingFile| {
        let provider = &provider;
        async move {
            let mut door = LockdownClient::connect(provider).await.ok()?;
            door.start_session(&papers).await.ok()?;
            // (So it listens to this PC in the Wi-Fi too.)
            let _ = door.set_value("EnableWifiConnections", plist::Value::Boolean(true), Some("com.apple.mobile.wireless_lockdown")).await;
            Some(papers)
        }
    };
    let mut papers = match mux.get_pair_record(udid).await {
        Ok(had) => goes(had).await,
        Err(_) => None,
    };
    if papers.is_none() {
        let pc = mux.get_buid().await.map_err(plain)?;
        let host = uuid::Uuid::new_v4().to_string().to_uppercase();
        wants(Wants::Trust);
        for _ in 0..120 {
            let mut door = LockdownClient::connect(&provider).await.map_err(plain)?;
            match door.pair_once(host.as_str(), pc.as_str(), Some("J.A.I.")).await {
                Ok(new) => {
                    mux.save_pair_record(udid, new.clone().serialize().map_err(plain)?).await.map_err(plain)?;
                    papers = goes(new).await;
                    break;
                }
                Err(IdeviceError::UserDeniedPairing) => return Err("The iPhone was told not to trust this PC.".into()),
                // (Locked, or nobody has touched its question yet.)
                Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
            }
        }
        wants(Wants::Nothing);
    }
    let papers = papers.ok_or("The iPhone did not say that it trusts this PC.")?;
    vault.set_secret(KEPT, &format!("pair:{udid}"), &B64.encode(papers.serialize().map_err(plain)?))?;
    Ok(provider)
}

// ---- the app ----

/// The app of this very version, unpacked: from the release on GitHub, checked by the sum GitHub names. (`JAI_IPA`: another
/// one, for a trial.)
async fn the_app(http: &reqwest::Client, pc: &Value) -> Result<PathBuf, String> {
    let folder = PathBuf::from("phone_app");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let packed = match std::env::var_os("JAI_IPA") {
        Some(other) => PathBuf::from(other),
        None => {
            let version = crate::fleet::VERSION;
            let release: Value = http.get(format!("https://api.github.com/repos/JayKaey/JAI/releases/tags/v{version}")).header("User-Agent", "J.A.I.").send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            let file = release["assets"].as_array().and_then(|all| all.iter().find(|a| a["name"] == "JAI-iOS.ipa")).ok_or(format!("The app of version {version} is not on GitHub yet."))?;
            let (url, size, sum) = (file["browser_download_url"].as_str().unwrap_or(""), file["size"].as_u64().unwrap_or(0), file["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_string());
            let to = folder.join(format!("JAI-iOS-{version}.ipa"));
            crate::installer::fetch(http, (url, size, &sum), &to, "the app", &|line| says(&line, 0.2)).await?;
            to
        }
    };
    let into = folder.join("unpacked");
    let pc = pc.to_string();
    tokio::task::spawn_blocking(move || unpack(&packed, &into, &pc)).await.map_err(|e| e.to_string())?
}

/// The app out of its package, with the file that tells it where this PC is.
fn unpack(packed: &Path, into: &Path, pc: &str) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(into);
    let files = crate::mesh_io::unzip(&std::fs::read(packed).map_err(|e| e.to_string())?)?;
    for (name, content) in files {
        let inside = Path::new(&name);
        if !inside.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            continue;
        }
        let to = into.join(inside);
        to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&to, content)).map_err(|e| e.to_string())?;
    }
    let app = into.join("Payload").join("JAI.app");
    std::fs::write(app.join("pc.json"), pc).map_err(|_| "That package holds no J.A.I.".to_string())?;
    Ok(app)
}

/// Until when a profile holds (s since 1970).
fn ends(profile: &[u8]) -> Option<i64> {
    let (from, to) = (profile.windows(5).position(|w| w == b"<?xml")?, profile.windows(8).rposition(|w| w == b"</plist>")? + 8);
    let all: plist::Dictionary = plist::from_bytes(profile.get(from..to)?).ok()?;
    let at: std::time::SystemTime = all.get("ExpirationDate")?.as_date()?.into();
    Some(at.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// Signs the app for this phone and puts it there: until when it holds, and the profile's own number.
async fn install(vault: &Vault, to: &impl IdeviceProvider, phone: &Phone, pc: &Value, asks: bool) -> Result<(i64, String), String> {
    let http = reqwest::Client::new();
    let (session, email) = session(vault, asks).await?;
    says("Fetching the app", 0.2);
    let app = the_app(&http, pc).await?;
    says("Signing the app at Apple", 0.35);
    let mut loader = loader(vault, session, email);
    let team = loader.get_team().await.map_err(plain)?;
    loader.get_dev_session().ensure_device_registered(&team, &phone.name, &phone.udid, None).await.map_err(plain)?;
    let none: Option<fn(f32) -> std::future::Ready<()>> = None;
    let (signed, _) = loader.sign_app(app, Some(team), none, None, Some(&phone.udid)).await.map_err(plain)?;
    let profile = std::fs::read(signed.join("embedded.mobileprovision")).map_err(|e| e.to_string())?;
    let name = "Putting the app on the phone";
    says(name, 0.6);
    isideload::sideload::install::install_app(to, &signed, |percent| {
        if let Some(work) = lock(&WORK).as_mut() {
            work.part = 0.6 + percent as f32 / 260.0;
        }
        crate::gui::refresh();
    })
    .await
    .map_err(plain)?;
    let _ = std::fs::remove_dir_all("phone_app/unpacked");
    let all = ends(&profile).ok_or("The signature says no day.")?;
    Ok((all, number(&profile).unwrap_or_default()))
}

/// A profile's own number.
fn number(profile: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(profile);
    Some(text.split_once("<key>UUID</key>")?.1.split_once("<string>")?.1.split_once("</string>")?.0.to_string())
}

/// Everything from the cable to the app on the phone.
async fn set_up(vault: &Vault, config: &ConfigStore, udid: &str) -> Result<(), String> {
    says("Asking the phone to let this PC in", 0.02);
    let provider = trusted(vault, udid).await?;
    let (_, name, kind) = on_cable().await.into_iter().find(|(id, ..)| id == udid).ok_or("The iPhone is no longer on the cable.")?;
    let mut phone = phones().into_iter().find(|p| p.udid == udid).unwrap_or_default();
    (phone.udid, phone.name, phone.kind) = (udid.to_string(), name, if kind.is_empty() { "iPhone".into() } else { kind });
    let (until, profile) = install(vault, &provider, &phone, &crate::satellite::for_phone(config, udid), true).await?;
    (phone.until, phone.app) = (until, crate::fleet::VERSION.to_string());
    phone.keep();
    info!("[IPHONE APP] On {} ({}), signed for {} days", phone.name, phone.kind, (until - chrono::Utc::now().timestamp()) / 86_400);
    // What is left is Sir's alone: an app of one's own opens only where the phone was told so.
    let mut left = Vec::new();
    let amfi = || AmfiClient::connect(&provider);
    let trusts = match amfi().await {
        Ok(mut it) => it.trust_app_signer(profile).await.unwrap_or(false),
        Err(_) => false,
    };
    if !trusts {
        left.push(format!("Settings › General › VPN & Device Management: tap {} and Trust.", account(vault).unwrap_or("your Apple ID".into())));
    }
    if let Ok(mut it) = amfi().await {
        if !it.get_developer_mode_status().await.unwrap_or(true) {
            if let Ok(mut it) = amfi().await {
                let _ = it.reveal_developer_mode_option_in_ui().await;
            }
            left.push("Settings › Privacy & Security › Developer Mode, at the very bottom: switch it on. The phone starts anew and asks once more.".into());
        }
    }
    if !left.is_empty() {
        left.push("Then open J.A.I. on it and log in with your own name.".into());
        says("The app is on the phone", 1.0);
        wants(Wants::Hand(left));
        // (It stands there until he has read it: `done` takes it away.)
        while matches!(work(), Some(Work { wants: Wants::Hand(_), .. })) {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    Ok(())
}

/// Sir has done what was left on the phone.
pub fn done() {
    wants(Wants::Nothing);
}

/// Begins to put the app on the phone on the cable. (One at a time.)
pub fn begin(vault: Vault, config: ConfigStore, udid: String) {
    {
        let mut work = lock(&WORK);
        if work.is_some() || crate::platform::hands_off() {
            return;
        }
        *work = Some(Work::default());
    }
    lock(&ENDED).clear();
    tokio::spawn(async move {
        let end = set_up(&vault, &config, &udid).await;
        *lock(&WORK) = None;
        lock(&ASKED).take();
        if let Err(why) = end {
            warn!("[IPHONE APP] It is not on the phone: {why}");
            *lock(&ENDED) = why;
        }
        crate::gui::refresh();
    });
}

// ---- kept there ----

/// The app said hello from `from`, and which phone it is on: until when its signature holds.
pub fn seen(hello: &Value, from: IpAddr) -> Option<i64> {
    let mut phone = phones().into_iter().find(|p| !p.udid.is_empty() && hello["id"] == p.udid.as_str())?;
    let here = match from {
        IpAddr::V4(at) => at.is_private(),
        IpAddr::V6(at) => (at.segments()[0] & 0xfe00) == 0xfc00 || (at.segments()[0] & 0xffc0) == 0xfe80,
    };
    let was = phone.clone();
    if here {
        phone.at = from.to_string();
    }
    if let Some(app) = hello["app"].as_str() {
        phone.app = app.to_string();
    }
    if phone != was {
        phone.keep();
    }
    Some(phone.until)
}

/// A new signature for the app that is there, and nothing else: a profile of Apple's for the same app, by the same
/// certificate. The app runs on meanwhile.
async fn renew(vault: &Vault, to: &impl IdeviceProvider) -> Result<i64, String> {
    let (session, email) = session(vault, false).await?;
    let mut loader = loader(vault, session, email);
    let team = loader.get_team().await.map_err(plain)?;
    let name = format!("{BUNDLE}.{}", team.team_id);
    let apple = loader.get_dev_session();
    let app = apple.list_app_ids(&team, None).await.map_err(plain)?.app_ids.into_iter().find(|a| a.identifier == name).ok_or("Apple doesn't know the app any more.")?;
    let profile = apple.download_team_provisioning_profile(&team, &app, None).await.map_err(plain)?;
    let bytes: Vec<u8> = profile.encoded_profile.into();
    let until = ends(&bytes).ok_or("The signature says no day.")?;
    let mut keeper = MisagentClient::connect(to).await.map_err(plain)?;
    keeper.install(bytes).await.map_err(plain)?;
    Ok(until)
}

/// What a phone needs now: a new signature, the new version, or nothing. `runs`: the app is open there (a new version would
/// end it, and with it his ear).
fn needs(phone: &Phone, now: i64, version: &str, runs: bool) -> Option<bool> {
    // (Each goes on with seven days: one that is there for less than a day stays, however many versions come out meanwhile.)
    let newer = phone.app != version && !runs && phone.until - now < 6 * 86_400;
    if newer { Some(true) } else { (phone.until - now < SOON).then_some(false) }
}

async fn keep(vault: &Vault, config: &ConfigStore, phone: &Phone, whole: bool) -> Result<(), String> {
    let Some(way) = way(vault, phone).await else { return Err(String::new()) };
    let pc = crate::satellite::for_phone(config, &phone.udid);
    let until = match (&way, whole) {
        (Way::Cable(to), true) => install(vault, to, phone, &pc, false).await?.0,
        (Way::Air(to), true) => install(vault, to, phone, &pc, false).await?.0,
        (Way::Cable(to), false) => renew(vault, to).await?,
        (Way::Air(to), false) => renew(vault, to).await?,
    };
    let mut phone = phones().into_iter().find(|p| p.udid == phone.udid).unwrap_or_else(|| phone.clone());
    if whole {
        phone.app = crate::fleet::VERSION.to_string();
    }
    phone.until = until;
    phone.keep();
    info!("[IPHONE APP] {}: {} until {}", phone.name, if whole { "version and signature are new" } else { "signature renewed" }, chrono::DateTime::from_timestamp(until, 0).unwrap_or_default().with_timezone(&chrono::Local).format("%d %b, %H:%M"));
    Ok(())
}

/// Sir wants it now, from the window: why it did not work stands there then.
pub async fn renew_now(vault: &Vault, config: &ConfigStore, udid: &str) {
    let Some(phone) = phones().into_iter().find(|p| p.udid == udid) else { return };
    {
        let mut work = lock(&WORK);
        if work.is_some() || crate::platform::hands_off() {
            return;
        }
        *work = Some(Work { doing: format!("Renewing the app on {}", phone.name), part: 0.3, ..Default::default() });
    }
    let end = keep(vault, config, &phone, phone.app != crate::fleet::VERSION).await;
    *lock(&WORK) = None;
    *lock(&ENDED) = end.err().map(|why| if why.is_empty() { format!("{} doesn't answer: it has to be unlocked and in this Wi-Fi, or on the cable.", phone.name) } else { why }).unwrap_or_default();
    crate::gui::refresh();
}

/// Looks every five minutes whether one of the phones needs something, and sees to it when it is there.
pub fn watch(tools: crate::tools::ToolContext) {
    if crate::platform::hands_off() {
        return;
    }
    tokio::spawn(async move {
        let mut later = std::collections::HashMap::<String, tokio::time::Instant>::new();
        loop {
            tokio::time::sleep(Duration::from_secs(300)).await;
            for phone in phones() {
                let waits = later.get(&phone.udid).is_some_and(|until| *until > tokio::time::Instant::now());
                let Some(whole) = needs(&phone, chrono::Utc::now().timestamp(), crate::fleet::VERSION, tools.stark.phone.connected()).filter(|_| !waits && work().is_none()) else { continue };
                if let Err(why) = keep(&tools.pim.config().vault(), &tools.config, &phone, whole).await {
                    // (Not there just now: it is asked again in five minutes. Anything else waits, and Apple's pause a day.)
                    if !why.is_empty() {
                        warn!("[IPHONE APP] {}: {why}", phone.name);
                        later.insert(phone.udid, tokio::time::Instant::now() + Duration::from_secs(if why.contains("pause") { 86_400 } else { 3600 }));
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_seen_to_in_time() {
        let phone = |until: i64, app: &str| Phone { until, app: app.into(), ..Default::default() };
        let day = 86_400;
        assert_eq!(needs(&phone(6 * day, "3.123.0"), 0, "3.123.0", false), None);
        assert_eq!(needs(&phone(3 * day, "3.123.0"), 0, "3.123.0", false), Some(false), "half of it is over");
        assert_eq!(needs(&phone(5 * day, "3.123.0"), 0, "3.124.0", false), Some(true));
        assert_eq!(needs(&phone(6 * day, "3.123.0"), 0, "3.124.0", false), None, "it was put there today");
        assert_eq!(needs(&phone(5 * day, "3.123.0"), 0, "3.124.0", true), None, "he listens there: the new version waits");
        assert_eq!(needs(&phone(3 * day, "3.123.0"), 0, "3.124.0", true), Some(false));
    }

    #[test]
    fn a_profile_says_its_day_and_its_number() {
        let profile = b"\x30\x82junk<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>ExpirationDate</key><date>2027-01-08T10:20:30Z</date><key>UUID</key><string>ab-12</string></dict></plist>\x00more";
        assert_eq!(ends(profile), Some(1_799_403_630));
        assert_eq!(number(profile).as_deref(), Some("ab-12"));
        assert_eq!(ends(b"nothing"), None);
    }

    #[test]
    fn what_apple_says_is_said_plainly() {
        assert!(plain("Auth error -20101: Your Apple ID or password is incorrect").contains("doesn't know that name"));
        assert!(plain("HTTP 429 Too Many Requests").contains("pause"));
        assert!(plain("No developer teams available").contains("developer.apple.com"));
        assert_eq!(plain("\u{25CF} Something else\n  at somewhere"), "Something else");
    }

    /// The way to Apple, without anybody's account: the helper on the web, Apple's own addresses, and what a Mac would say.
    /// `JAI_REAL_APPLE=1 cargo test --release the_way_to_apple_is_open -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks the helper and Apple"]
    async fn the_way_to_apple_is_open() {
        if std::env::var_os("JAI_REAL_APPLE").is_none() {
            return;
        }
        let vault = Vault::in_memory();
        let mut account = AppleAccount::builder("nobody@example.com").anisette_provider(helper(&vault).unwrap()).err_429_retries(None).build().await.unwrap();
        let apple = account.grandslam_client.clone();
        let said = account.anisette_generator.get_anisette_data(apple).await.unwrap();
        assert!(said.get_headers().len() >= 3 && vault.has_secret(KEPT, "shelf:ani_state_3"), "{:?}", said.get_headers().keys());
    }

    #[test]
    fn the_package_gets_the_pcs_address() {
        let folder = std::env::temp_dir().join(format!("jai-ipa-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // (A stored file, as `zip -0` writes one.)
        let (name, body) = ("Payload/JAI.app/jai", b"program");
        let head = |sign: u32, central: bool| {
            let mut h = sign.to_le_bytes().to_vec();
            h.extend(if central { vec![20, 0, 20, 0] } else { vec![20, 0] });
            h.extend([0; 8]);
            h.extend(0u32.to_le_bytes());
            h.extend((body.len() as u32).to_le_bytes());
            h.extend((body.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend([0, 0]);
            h
        };
        let mut zip = [head(0x0403_4b50, false), name.as_bytes().to_vec(), body.to_vec()].concat();
        let at = zip.len() as u32;
        zip.extend(head(0x0201_4b50, true));
        zip.extend([0; 14]);
        zip.extend(name.as_bytes());
        let long = zip.len() as u32 - at;
        zip.extend(0x0605_4b50u32.to_le_bytes());
        zip.extend([0, 0, 0, 0, 1, 0, 1, 0]);
        zip.extend(long.to_le_bytes());
        zip.extend(at.to_le_bytes());
        zip.extend([0, 0]);
        let packed = folder.join("app.ipa");
        std::fs::write(&packed, zip).unwrap();
        let app = unpack(&packed, &folder.join("out"), "{\"home\":\"x\"}").unwrap();
        assert_eq!(std::fs::read(app.join("jai")).unwrap(), body);
        assert_eq!(std::fs::read_to_string(app.join("pc.json")).unwrap(), "{\"home\":\"x\"}");
        let _ = std::fs::remove_dir_all(folder);
    }
}
