//! J.A.I.'s own app on Sir's iPhone and iPad (`ios/`), put there from this PC and kept there by it (Sir, 2027-01-01: "like an
//! app on my phone but without the refresh every few days").
//!
//! An Apple ID that pays nothing may put apps of its own on its own devices, and Apple signs each for seven days. So Sir
//! plugs the phone in once, lets it trust this PC and signs in at Apple in J.A.I.'s window; from then on this PC renews the
//! signature over the Wi-Fi at home while half of it is left (`renew`: a new profile, nothing is installed anew), and
//! puts each new version there while the app is closed. It reaches the phone as Apple's own programs do: through the door for
//! a trusted PC (`Way::Air`), and where a newer iOS keeps that one shut, through the one for developers (`Way::Second`), for which
//! the phone gives papers on the cable. What the sign-in leaves is kept sealed (`vault`), the password is
//! not: it is forgotten as soon as Apple has answered. Apple wants to hear from a Mac; what a Mac would say of itself
//! comes from a helper on the web (`anisette`), which gets no name and no password.

use crate::config::ConfigStore;
use crate::vault::Vault;
use base64::Engine;
use chrono::{NaiveDateTime, TimeDelta};
use idevice::afc::AfcClient;
use idevice::amfi::AmfiClient;
use idevice::heartbeat::HeartbeatClient;
use idevice::lockdown::LockdownClient;
use idevice::misagent::MisagentClient;
use idevice::pairing_file::PairingFile;
use idevice::provider::{TcpProvider, UsbmuxdProvider};
use idevice::remote_pairing::{connect_tls_psk_tunnel_native, RemotePairingClient, RemotePairingLockdownService, RpPairingFile, RpPairingSocket};
use idevice::rsd::RsdHandshake;
use idevice::tcp::{adapter::Adapter, handle::AdapterHandle};
use idevice::usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection};
use idevice::{Idevice, IdeviceError, IdeviceService, RsdService};
use isideload::anisette::remote_v3::{RemoteV3AnisetteProvider, DEFAULT_ANISETTE_V3_URL};
use isideload::auth::apple_account::{AppToken, AppleAccount, TwoFactorCallbackParams, TwoFactorCallbackResponse};
use isideload::dev::certificates::DevelopmentCertificate;
use isideload::dev::developer_session::{AppIdsApi, DeveloperSession, DevicesApi};
use isideload::dev::teams::TeamsApi;
use isideload::sideload::install::{install_app, install_app_rsd};
use isideload::sideload::builder::{ExtensionsBehavior, ExtensionsBehaviorSelection, MaxCertsBehavior, SideloaderBuilder, TeamSelection};
use isideload::util::callbacks::{ExtensionsBehaviorCallbackFuture, MaxCertsCallbackFuture};
use isideload::util::storage::SideloadingStorage;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Notify};
use tokio::time::{timeout, timeout_at, Instant};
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
    /// Apple lets an Apple ID that pays nothing sign by few programs: which of them gives way to J.A.I. (its name, and its
    /// certificate's number).
    Certificate(Vec<(String, String)>),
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
    /// The certificate of this number gives way.
    GivesWay(String),
}

static WORK: Mutex<Option<Work>> = Mutex::new(None);
static ASKED: Mutex<Option<oneshot::Sender<Reply>>> = Mutex::new(None);
static ENDED: Mutex<String> = Mutex::new(String::new());

/// One phone after the other: they share a folder, and a device ends all lines of this PC with the first of them that ends.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

/// What the signer keeps between two times (its key, the certificate, the identity a helper made up): sealed. Each helper has a
/// shelf of its own.
struct Shelf(Vault, &'static str);

impl Shelf {
    fn name(&self, key: &str) -> String {
        format!("shelf:{}{key}", self.1)
    }
}

impl SideloadingStorage for Shelf {
    fn store(&self, key: &str, value: &str) -> Result<(), Report> {
        self.0.set_secret(KEPT, &self.name(key), value).map_err(|e| rootcause::report!(e).into())
    }
    fn retrieve(&self, key: &str) -> Result<Option<String>, Report> {
        Ok(self.0.secret(KEPT, &self.name(key)))
    }
    fn delete(&self, key: &str) -> Result<bool, Report> {
        let name = self.name(key);
        let was = self.0.has_secret(KEPT, &name);
        self.0.clear_secret(KEPT, &name);
        Ok(was)
    }
}

const SIGN_IN: &str = "Apple wants you to sign in once more: “Renew it now” in my window for the phone, on the PC.";
const TURNED_AWAY: &str = "Apple changed its sign-in and turns my program away for now. Your name and password are not the reason.";

const BROKE: &str = "The line to the device broke off. It has to stay unlocked and in this Wi-Fi meanwhile.";
/// A line on which nothing moved for so long is dead, though it says nothing of it: whoever falls asleep doesn't hang up.
const QUIET: Duration = Duration::from_secs(120);

/// What went wrong at Apple or on the phone, in a sentence.
fn plain(what: impl std::fmt::Display) -> String {
    let all = what.to_string();
    warn!("[IPHONE APP] {all}");
    let low = all.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if has(&["429", "too many requests"]) {
        return "Apple asks for a pause. I try again tomorrow.".into();
    }
    // (Apple says "entered incorrectly" of any name and password to a program it doesn't take for its own any more.)
    if has(&["-20970", "-29004"]) {
        return TURNED_AWAY.into();
    }
    if has(&["-22411", "session has expired", "please log in"]) {
        return SIGN_IN.into();
    }
    if has(&["-20101", "-22406", "-22421", "incorrect"]) {
        return "Apple doesn't know that name with that password.".into();
    }
    // (The phone's own words, also for one that is only locked. They come before Apple's, who says "locked" of an account.)
    if has(&["socket io failed", "device is locked", "device locked", "device went to sleep", "no established connection", "operation timeout"]) {
        return BROKE.into();
    }
    if has(&["-20209", "locked"]) {
        return "Apple has locked that Apple ID: it has to be unlocked at iforgot.apple.com first.".into();
    }
    // (An Apple ID that never made an app has no team yet: Apple makes it one at the first visit there.)
    if has(&["agreement", "no developer teams", "no teams"]) {
        return "Apple wants to know this Apple ID as a developer's first, free of charge: sign in once at developer.apple.com/account and accept the agreement.".into();
    }
    if has(&["certificate"]) && has(&["maximum", "limit", "already have"]) {
        return "That Apple ID has no certificate left: another program (AltStore, Xcode) holds them.".into();
    }
    if has(&["maximum number of installed", "maximum number of apps for free"]) {
        return "An iPhone takes three apps signed for free, and it has them: one of the others has to go first.".into();
    }
    if has(&["maximum number of app", "app id limit", "10 app ids"]) {
        return "That Apple ID made ten apps within a week, which is all Apple allows. It goes on in a few days.".into();
    }
    if has(&["applicationverificationfailed", "0xe8008"]) {
        return "The phone did not take the signature.".into();
    }
    // (A report of many lines: what was being done, and at its end why it did not work.)
    let marks = ['\u{25CF}', '\u{25CB}', ' '];
    let said: Vec<&str> = all.lines().filter(|line| all.trim_start().lines().count() == 1 || line.trim_start().starts_with(['\u{25CF}', '\u{25CB}'])).map(|line| line.trim_matches(marks)).filter(|line| !line.is_empty()).collect();
    match said[..] {
        [] => all.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("It did not work.").to_string(),
        [one] => one.to_string(),
        [first, .., last] => format!("{first}: {last}"),
    }
}

type Loader = isideload::sideload::sideloader::Sideloader<fn(Vec<DevelopmentCertificate>) -> MaxCertsCallbackFuture, fn(&[isideload::sideload::bundle::Bundle]) -> ExtensionsBehaviorCallbackFuture>;

/// Sir decides, in the window, whose certificate gives way: the apps that other program put somewhere open no more then.
fn gives_way(all: Vec<DevelopmentCertificate>) -> MaxCertsCallbackFuture {
    Box::pin(async move {
        let all = all.into_iter().filter_map(|c| Some((c.machine_name.or(c.name).filter(|name| !name.trim().is_empty()).unwrap_or("another program".into()), c.serial_number?))).collect();
        Ok(match ask(Wants::Certificate(all)).await {
            Ok(Reply::GivesWay(number)) => Some(vec![number]),
            _ => None,
        })
    })
}

/// `asks`: Sir sits before the window.
fn loader(vault: &Vault, session: DeveloperSession, email: String, asks: bool) -> Loader {
    SideloaderBuilder::new(session, email)
        .team_selection(TeamSelection::First)
        .max_certs_behavior(if asks { MaxCertsBehavior::Prompt(gives_way as fn(Vec<DevelopmentCertificate>) -> MaxCertsCallbackFuture) } else { MaxCertsBehavior::Error })
        .extensions_behavior(ExtensionsBehaviorSelection::Fixed(ExtensionsBehavior::ReuseMain))
        .storage(Box::new(Shelf(vault.clone(), "")))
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

/// Who says for him what a Mac would say of itself, and the shelf that one's identity lies on. The second is a real Mac: Apple has
/// turned the others away before.
const HELPERS: [(&str, &str); 2] = [(DEFAULT_ANISETTE_V3_URL, ""), ("https://mac-ani.jkcoxson.com", "mac:")];

fn helper(vault: &Vault, which: usize) -> Result<RemoteV3AnisetteProvider, String> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // (The signer's own web client takes the program's, and ends the program where there is none.)
        let _ = crate::ws_client::provider().install_default();
        let _ = isideload::init();
    });
    let (at, shelf) = HELPERS.get(which).copied().unwrap_or(HELPERS[0]);
    RemoteV3AnisetteProvider::new(at, Box::new(Shelf(vault.clone(), shelf)), "0".into()).map_err(plain)
}

async fn signs_in(vault: &Vault, which: usize, email: &str, password: &str) -> Result<AppleAccount, String> {
    let mut account = AppleAccount::builder(email).anisette_provider(helper(vault, which)?).err_429_retries(None).build().await.map_err(plain)?;
    account.login(password, second).await.map_err(plain)?;
    Ok(account)
}

/// Signed in at Apple: by the token the last sign-in left, else (`asks`) by asking Sir. (That token signs for a year, as Apple says.
/// What the sign-in itself leaves gets another one only within the first hour or so: "-22411" after that.)
async fn session(vault: &Vault, asks: bool) -> Result<(DeveloperSession, String), String> {
    let mut why = String::new();
    if let Some(kept) = vault.secret(KEPT, "account").and_then(|kept| serde_json::from_str::<Value>(&kept).ok()) {
        let email = kept["email"].as_str().unwrap_or_default().to_string();
        let which = kept["helper"].as_u64().unwrap_or(0) as usize;
        if let (Ok(token), Some(own)) = (serde_json::from_value::<AppToken>(kept["token"].clone()), kept["adsid"].as_str()) {
            let account = AppleAccount::builder(&email).anisette_provider(helper(vault, which)?).err_429_retries(None).build().await.map_err(plain)?;
            let mut session = DeveloperSession::new(token, own.to_string(), account.grandslam_client.clone(), account.anisette_generator.clone());
            match session.list_teams().await {
                Ok(_) => return Ok((session, email)),
                Err(e) if !asks => return Err(plain(e)),
                Err(e) => why = plain(e),
            }
        }
    }
    if !asks {
        return Err(SIGN_IN.into());
    }
    loop {
        let Reply::Account(email, password) = ask(Wants::Account(std::mem::take(&mut why))).await? else { return Err("I stopped.".into()) };
        says("Signing in at Apple", 0.1);
        let mut signed = None;
        for which in 0..HELPERS.len() {
            match signs_in(vault, which, email.trim(), &password).await {
                Ok(account) => {
                    signed = Some((which, account));
                    break;
                }
                Err(e) => why = e,
            }
            // (Sir pressed "Stop". And what is wrong with the name, the password or the account no other helper puts right.)
            if why.contains("aborting") {
                return Err("I stopped.".into());
            }
            if ["that password", "locked", "pause"].iter().any(|word| why.contains(word)) {
                break;
            }
        }
        drop(password);
        let Some((which, mut account)) = signed else {
            // (Asked again and again, Apple locks the account.)
            if why.contains("pause") || why.contains("locked") || why == TURNED_AWAY {
                return Err(why);
            }
            continue;
        };
        let session = DeveloperSession::from_account(&mut account).await.map_err(plain)?;
        vault.set_secret(KEPT, "account", &json!({ "email": email.trim(), "token": session.token, "adsid": session.adsid, "helper": which }).to_string())?;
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
    Cable(UsbmuxdProvider),
    Air(TcpProvider, Alive),
    Second(Box<Second>),
}

/// The sign of life a phone wants through the Wi-Fi: it hangs up on whoever gives it none, an iPad as soon as the first file comes.
/// It calls every few seconds and says when it will again; this answers for as long as it is kept.
struct Alive(tokio::task::JoinHandle<()>);

impl Alive {
    async fn to(air: &TcpProvider) -> Result<Self, IdeviceError> {
        let mut line = HeartbeatClient::connect(air).await?;
        let mut again = line.get_marco(8).await?;
        line.send_polo().await?;
        let air = TcpProvider { addr: air.addr, scope_id: air.scope_id, pairing_file: air.pairing_file.clone(), label: air.label.clone() };
        Ok(Self(tokio::spawn(async move {
            let answers = async {
                loop {
                    again = line.get_marco(again + 10).await?;
                    line.send_polo().await?;
                }
            };
            let end: Result<(), IdeviceError> = tokio::select! {
                end = answers => end,
                () = stays_awake(&air) => Ok(()),
            };
            if let Err(why) = end {
                info!("[IPHONE APP] The device hung up: {why}");
            }
        })))
    }
}

/// Holds a device awake while the PC works on it, as Apple's own sync through the Wi-Fi does: one that is locked and left alone dozes off
/// again some seconds after it woke, and hangs up on everybody as it does. It stays awake for as long as this line stands.
struct Awake(#[allow(dead_code)] Idevice);

impl IdeviceService for Awake {
    fn service_name() -> std::borrow::Cow<'static, str> {
        "com.apple.mobile.assertion_agent".into()
    }

    async fn from_stream(mut line: Idevice) -> Result<Self, IdeviceError> {
        let asks = [("CommandKey", "CommandCreateAssertion".into()), ("AssertionTypeKey", "AMDPowerAssertionTypeWirelessSync".into()), ("AssertionNameKey", "J.A.I.".into()), ("AssertionTimeoutKey", plist::Value::from(300))];
        let mut words = Vec::new();
        plist::Value::from(asks.into_iter().collect::<plist::Dictionary>()).to_writer_xml(&mut words)?;
        line.send_raw(&[&(words.len() as u32).to_be_bytes()[..], &words].concat()).await?;
        let long = line.read_raw(4).await?.into_iter().fold(0, |long, byte| long << 8 | byte as usize);
        line.read_raw(long.min(1 << 16)).await?;
        Ok(Self(line))
    }

    fn get_socket(&mut self) -> Option<&mut Box<dyn idevice::ReadWrite>> {
        None
    }
}

/// Never ends by itself. (One that is asked for just after the device woke may end with that short waking: so a second one comes soon
/// after the first, and then a new one each minute.)
async fn stays_awake(air: &TcpProvider) {
    let (mut held, mut next) = (Vec::new(), 7);
    loop {
        match timeout(Duration::from_secs(10), Awake::connect(air)).await {
            Ok(Ok(line)) => held.push(line),
            Ok(Err(e)) => info!("[IPHONE APP] The device doesn't say that it stays awake: {e}"),
            Err(_) => info!("[IPHONE APP] The device doesn't say that it stays awake: no answer"),
        }
        if held.len() > 2 {
            held.remove(0);
        }
        tokio::time::sleep(Duration::from_secs(next)).await;
        next = 60;
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The second way through the Wi-Fi: the phone's services, in a tunnel that stands as long as its first line does.
struct Second {
    _line: RemotePairingClient<RpPairingSocket<TcpStream>>,
    inside: AdapterHandle,
    services: RsdHandshake,
}

impl Way {
    /// Puts a signed app on the phone. Else why not, and whether all of it was there by then: what goes wrong before that is the line.
    async fn brings(&mut self, app: &Path) -> Result<(), (String, bool)> {
        let (moved, there) = (Mutex::new(Instant::now()), AtomicBool::new(false));
        let part = |percent: u64| {
            *lock(&moved) = Instant::now();
            there.store(percent >= 70, Ordering::Relaxed);
            if let Some(work) = lock(&WORK).as_mut() {
                work.part = 0.6 + percent as f32 / 260.0;
            }
            crate::gui::refresh();
        };
        let goes = async {
            match self {
                Way::Cable(to) => install_app(to, app, part).await,
                Way::Air(to, _) => install_app(to, app, part).await,
                Way::Second(to) => install_app_rsd(&mut to.inside, &mut to.services, app, part).await,
            }
            .map_err(plain)
        };
        while_it_moves(QUIET, &moved, goes).await.map_err(|why| (why, there.load(Ordering::Relaxed)))
    }

    /// Brings a new signature for the app that is there.
    async fn signs(&mut self, profile: Vec<u8>) -> Result<(), String> {
        let keeper = match self {
            Way::Cable(to) => MisagentClient::connect(to).await,
            Way::Air(to, _) => MisagentClient::connect(to).await,
            Way::Second(to) => MisagentClient::connect_rsd(&mut to.inside, &mut to.services).await,
        };
        keeper.map_err(plain)?.install(profile).await.map_err(plain)
    }
}

/// Goes on for as long as something moves there.
async fn while_it_moves(quiet: Duration, moved: &Mutex<Instant>, goes: impl std::future::Future<Output = Result<(), String>>) -> Result<(), String> {
    let dead = async {
        while lock(moved).elapsed() < quiet {
            tokio::time::sleep(quiet / 20).await;
        }
    };
    tokio::select! {
        end = goes => end,
        () = dead => Err(BROKE.into()),
    }
}

/// How this PC is called at a phone.
fn me() -> String {
    format!("J.A.I. on {}", crate::fleet::pc_name())
}

async fn dial(at: IpAddr, port: u16) -> Option<TcpStream> {
    timeout(Duration::from_secs(3), TcpStream::connect((at, port))).await.ok()?.ok()
}

/// A phone that is not there is no fault: then nothing is said of why.
async fn way(vault: &Vault, phone: &Phone) -> Result<Way, String> {
    if let Ok(mut mux) = mux().await {
        if let Ok(device) = mux.get_device(&phone.udid).await {
            return Ok(Way::Cable(device.to_provider(UsbmuxdAddr::default(), "J.A.I.")));
        }
    }
    let papers = B64.decode(vault.secret(KEPT, &format!("pair:{}", phone.udid)).unwrap_or_default()).unwrap_or_default();
    let papers = PairingFile::from_bytes(&papers).map_err(plain)?;
    let mut at: IpAddr = phone.at.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
    let mut door = dial(at, LOCKDOWN).await.is_some();
    // (Somewhere else than last time, which an app whose signature is over can't say. Every phone here names itself, though not
    // which one it is: only this one takes these papers.)
    if !door {
        for (there, _) in named("_apple-mobdev2").await {
            if takes(there, &papers).await.is_ok() {
                (at, door) = (there, true);
                Phone { at: at.to_string(), ..phone.clone() }.keep();
                break;
            }
        }
    }
    let mut why = Vec::new();
    if door {
        match open(at, &papers).await {
            Ok(way) => return Ok(way),
            Err(e) => why.push(format!("the door for a trusted PC: {e}")),
        }
    }
    match timeout(Duration::from_secs(25), the_second(vault, phone, at)).await {
        Ok(Ok(way)) => return Ok(Way::Second(Box::new(way))),
        Ok(Err(e)) => why.extend((!e.is_empty()).then(|| format!("the door for developers: {e}"))),
        Err(_) => why.push("the door for developers: no answer".into()),
    }
    let why = why.join("; ");
    if !why.is_empty() && std::mem::replace(&mut *lock(&SHUT), why.clone()) != why {
        warn!("[IPHONE APP] {} is there, but lets nobody in ({why})", phone.name);
    }
    Err(String::new())
}

/// The way once more, after a line broke. (A device judges a PC as a whole: where one sign of life of it ends, all its lines are cut ten
/// seconds later, also those that came meanwhile. So the old one goes first, and the new one waits until that is over.)
async fn anew(to: &mut Way, vault: &Vault, phone: &Phone) -> Result<(), String> {
    if let Way::Air(_, alive) = to {
        alive.0.abort();
        tokio::time::sleep(Duration::from_secs(12)).await;
    }
    *to = way(vault, phone).await.map_err(|_| BROKE)?;
    Ok(())
}

/// The way to the phone at this address, where it takes the papers of a trusted PC.
async fn takes(at: IpAddr, papers: &PairingFile) -> Result<TcpProvider, String> {
    let air = TcpProvider { addr: at, scope_id: None, pairing_file: papers.clone(), label: "J.A.I.".into() };
    let goes = async { LockdownClient::connect(&air).await?.start_session(papers).await.map(|_| ()) };
    match timeout(Duration::from_secs(8), goes).await {
        Ok(Ok(())) => Ok(air),
        // (Every phone here is asked while one is looked for: that it is another one is nothing to write down.)
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("no answer".into()),
    }
}

/// … and where it lets this PC at its files too, which is tried before anything is fetched or signed.
async fn open(at: IpAddr, papers: &PairingFile) -> Result<Way, String> {
    let air = takes(at, papers).await?;
    let goes = async {
        let alive = Alive::to(&air).await?;
        AfcClient::connect(&air).await?.list_dir("/").await?;
        Ok::<_, IdeviceError>(alive)
    };
    match timeout(Duration::from_secs(20), goes).await {
        Ok(Ok(alive)) => Ok(Way::Air(air, alive)),
        // (Its own words leave out what went wrong on the line.)
        Ok(Err(e)) => Err(format!("its files: {e:?}")),
        Err(_) => Err("its files: no answer".into()),
    }
}

/// Why a phone that was there let nobody in, the last time.
static SHUT: Mutex<String> = Mutex::new(String::new());

/// The papers for the second way, where there are none yet: made on the cable, where the phone does not ask for figures.
async fn papers(vault: &Vault, cable: &UsbmuxdProvider, udid: &str) {
    if vault.has_secret(KEPT, &format!("second:{udid}")) {
        return;
    }
    let made = async {
        let mut papers = RpPairingFile::generate(&me());
        RemotePairingLockdownService::connect(cable).await?.into_client(&me())?.connect(&mut papers, async || "000000".to_string()).await?;
        Ok::<_, IdeviceError>(papers.to_bytes())
    };
    match timeout(Duration::from_secs(40), made).await {
        Ok(Ok(papers)) => _ = vault.set_secret(KEPT, &format!("second:{udid}"), &B64.encode(papers)),
        Ok(Err(e)) => info!("[IPHONE APP] No papers for the second way: {e}"),
        Err(_) => info!("[IPHONE APP] No papers for the second way: no answer"),
    }
}

async fn the_second(vault: &Vault, phone: &Phone, at: IpAddr) -> Result<Second, String> {
    let papers = B64.decode(vault.secret(KEPT, &format!("second:{}", phone.udid)).ok_or("")?).unwrap_or_default();
    let mut papers = RpPairingFile::from_bytes(&papers).map_err(plain)?;
    let door = named("_remotepairing").await.into_iter().find(|(there, _)| *there == at).ok_or("")?.1;
    let mut line = RemotePairingClient::new(RpPairingSocket::new(dial(at, door).await.ok_or("")?), &me());
    line.attempt_pair_verify().await.map_err(plain)?;
    // (Never a new pairing from here: the phone would ask for it on its screen.)
    line.validate_pairing(&mut papers).await.map_err(plain)?;
    let door = line.create_tcp_listener().await.map_err(plain)?;
    let tunnel = connect_tls_psk_tunnel_native(dial(at, door).await.ok_or("its tunnel takes nobody")?, line.encryption_key()).await.map_err(plain)?;
    let ends = (tunnel.info.client_address.parse().map_err(plain)?, tunnel.info.server_address.parse().map_err(plain)?);
    let services = tunnel.info.server_rsd_port;
    let mut inside = Adapter::new(Box::new(tunnel.into_inner()), ends.0, ends.1).to_async_handle();
    let services = RsdHandshake::new(inside.connect(services).await.map_err(plain)?).await.map_err(plain)?;
    Ok(Second { _line: line, inside, services })
}

/// Every phone that offers this in the home network, by its own word: where, and at which door.
async fn named(what: &str) -> Vec<(IpAddr, u16)> {
    let Ok(names) = mdns_sd::ServiceDaemon::new() else { return Vec::new() };
    let (mut all, until) = (Vec::new(), Instant::now() + Duration::from_secs(3));
    if let Ok(events) = names.browse(&format!("{what}._tcp.local.")) {
        while let Ok(Ok(event)) = timeout_at(until, events.recv_async()).await {
            if let mdns_sd::ServiceEvent::ServiceResolved(it) = event {
                all.extend(it.get_addresses_v4().into_iter().filter(|at| at.is_private()).map(|at| (IpAddr::from(at), it.get_port())));
            }
        }
    }
    let _ = names.shutdown();
    all
}

/// The phone lets this PC in: by the papers of an earlier time, else it asks Sir, on its screen.
async fn trusted(vault: &Vault, udid: &str) -> Result<UsbmuxdProvider, String> {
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

/// The newest app there is, unpacked, and its version: from the releases on GitHub, checked by the sum GitHub names. (It is
/// attached an hour after the rest of a release. `JAI_IPA`: another one, for a trial.)
async fn the_app(http: &reqwest::Client, pc: &Value) -> Result<(PathBuf, String), String> {
    let folder = PathBuf::from("phone_app");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let (packed, version) = match std::env::var_os("JAI_IPA") {
        Some(other) => (PathBuf::from(other), crate::fleet::VERSION.to_string()),
        None => {
            let (version, file) = newest_app(http, 30).await?;
            let (url, size, sum) = (file["browser_download_url"].as_str().unwrap_or(""), file["size"].as_u64().unwrap_or(0), file["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_string());
            let name = format!("JAI-iOS-{version}.ipa");
            for old in std::fs::read_dir(&folder).into_iter().flatten().flatten().filter(|old| *old.file_name() != *name) {
                let _ = std::fs::remove_file(old.path());
            }
            let to = folder.join(name);
            crate::installer::fetch(http, (url, size, &sum), &to, "the app", &|line| says(&line, 0.2)).await?;
            (to, version)
        }
    };
    let into = folder.join("unpacked");
    let pc = pc.to_string();
    let app = tokio::task::spawn_blocking(move || unpack(&packed, &into, &pc)).await.map_err(|e| e.to_string())??;
    Ok((app, version))
}

/// The newest app there is, by what GitHub said at most so many minutes ago.
async fn newest_app(http: &reqwest::Client, minutes: u64) -> Result<(String, Value), String> {
    static LAST: Mutex<Option<(Instant, (String, Value))>> = Mutex::new(None);
    if let Some((_, app)) = lock(&LAST).as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(60 * minutes)) {
        return Ok(app.clone());
    }
    let releases: Value = http.get("https://api.github.com/repos/JayKaey/JAI/releases?per_page=20").header("User-Agent", "J.A.I.").send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let app = newest(&releases).ok_or("GitHub has no app for the phone just now.")?;
    *lock(&LAST) = Some((Instant::now(), app.clone()));
    Ok(app)
}

/// The newest of these releases that holds the app: its version, and the file.
fn newest(releases: &Value) -> Option<(String, Value)> {
    releases.as_array()?.iter().find_map(|release| {
        let file = release["assets"].as_array()?.iter().find(|a| a["name"] == "JAI-iOS.ipa")?;
        Some((release["tag_name"].as_str()?.trim_start_matches('v').to_string(), file.clone()))
    })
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

/// Signs the app for this phone and puts it there: until when it holds, the profile's own number, and the app's version.
async fn install(vault: &Vault, to: &mut Way, phone: &Phone, pc: &Value, asks: bool) -> Result<(i64, String, String), String> {
    let http = reqwest::Client::new();
    let (session, email) = session(vault, asks).await?;
    says("Fetching the app", 0.2);
    let mut loader = loader(vault, session, email, asks);
    let team = loader.get_team().await.map_err(plain)?;
    loader.get_dev_session().ensure_device_registered(&team, &phone.name, &phone.udid, None).await.map_err(plain)?;
    let mut parts = true;
    let (profile, version) = loop {
        let (app, version) = the_app(&http, pc).await?;
        // (What shows its timers on the lock screen, and the widget, is a program of its own in it. A phone that turns that away gets the
        // app without it.)
        let second = app.join("PlugIns");
        parts &= second.is_dir();
        if !parts {
            let _ = std::fs::remove_dir_all(second);
        }
        says("Signing the app at Apple", 0.35);
        let none: Option<fn(f32) -> std::future::Ready<()>> = None;
        let (signed, _) = loader.sign_app(app, Some(team.clone()), none, None, Some(&phone.udid)).await.map_err(plain)?;
        let profile = std::fs::read(signed.join("embedded.mobileprovision")).map_err(|e| e.to_string())?;
        says("Putting the app on the phone", 0.6);
        let mut brought = to.brings(&signed).await;
        // (The line broke: once more, over a new one.)
        if brought.as_ref().is_err_and(|(why, there)| !there || why == BROKE) {
            anew(to, vault, phone).await?;
            brought = to.brings(&signed).await;
        }
        match brought {
            Ok(()) => break (profile, version),
            // (Only what the phone itself turns away, once it has all of it, is a reason to leave anything out.)
            Err((why, true)) if parts && why != BROKE => {
                warn!("[IPHONE APP] {}: not with its second part ({why})", phone.name);
                parts = false;
            }
            Err((why, _)) => return Err(why),
        }
    };
    let _ = std::fs::remove_dir_all("phone_app/unpacked");
    let all = ends(&profile).ok_or("The signature says no day.")?;
    Ok((all, number(&profile).unwrap_or_default(), version))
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
    let (until, profile, version) = {
        let _one = ONE.lock().await;
        install(vault, &mut Way::Cable(provider.clone()), &phone, &crate::satellite::for_phone(config, udid), true).await?
    };
    (phone.until, phone.app) = (until, version);
    phone.keep();
    info!("[IPHONE APP] On {} ({}), signed for {} days", phone.name, phone.kind, (until - chrono::Utc::now().timestamp()) / 86_400);
    papers(vault, &provider, udid).await;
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
        // (Some phones give these papers only as developers' phones.)
        papers(vault, &provider, udid).await;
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

/// One of the phones said hello in this network.
static HERE: Notify = Notify::const_new();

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
        // (Most often it is open in Sir's hand now, and the phone not locked: the best moment for a signature that is due.)
        HERE.notify_one();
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
async fn renew(vault: &Vault, to: &mut Way) -> Result<i64, String> {
    let (session, email) = session(vault, false).await?;
    let mut loader = loader(vault, session, email, false);
    let team = loader.get_team().await.map_err(plain)?;
    let name = format!("{BUNDLE}.{}", team.team_id);
    let apple = loader.get_dev_session();
    let app = apple.list_app_ids(&team, None).await.map_err(plain)?.app_ids.into_iter().find(|a| a.identifier == name).ok_or("Apple doesn't know the app any more.")?;
    let profile = apple.download_team_provisioning_profile(&team, &app, None).await.map_err(plain)?;
    let bytes: Vec<u8> = profile.encoded_profile.into();
    let until = ends(&bytes).ok_or("The signature says no day.")?;
    to.signs(bytes).await?;
    Ok(until)
}

/// Whether a newer app may go there now. `runs`: it is open there, and a new version would end it, and with it his ear; or an alarm is
/// near (`rests`). (Each goes on with seven days: one that is there for less than eight hours stays, however many versions come out.)
fn takes_new(phone: &Phone, now: i64, runs: bool) -> bool {
    !runs && phone.until - now < 7 * 86_400 - 8 * 3600
}

/// What a phone needs now: a new signature, the `newest` version, or nothing.
fn needs(phone: &Phone, now: i64, newest: Option<&str>, runs: bool) -> Option<bool> {
    if takes_new(phone, now, runs) && newest.is_some_and(|newest| newest != phone.app) { Some(true) } else { (phone.until - now < SOON).then_some(false) }
}

async fn keep(vault: &Vault, config: &ConfigStore, phone: &Phone, whole: bool) -> Result<(), String> {
    let mut to = way(vault, phone).await?;
    if let Way::Cable(cable) = &to {
        papers(vault, cable, &phone.udid).await;
    }
    let mut new = None;
    if whole {
        match install(vault, &mut to, phone, &crate::satellite::for_phone(config, &phone.udid), false).await {
            Ok((until, _, version)) => new = Some((until, version)),
            // (A version that can't be put there must not cost the app its signature.)
            Err(why) if phone.until - chrono::Utc::now().timestamp() < SOON => {
                warn!("[IPHONE APP] {}: no new version ({why})", phone.name);
                if why == BROKE {
                    anew(&mut to, vault, phone).await?;
                }
            }
            Err(why) => return Err(why),
        }
    }
    let whole = new.is_some();
    let (until, version) = match new {
        Some(new) => new,
        None => (renew(vault, &mut to).await?, phone.app.clone()),
    };
    let mut phone = phones().into_iter().find(|p| p.udid == phone.udid).unwrap_or_else(|| phone.clone());
    (phone.app, phone.until) = (version, until);
    phone.keep();
    info!("[IPHONE APP] {}: {} until {}", phone.name, if whole { "version and signature are new" } else { "signature renewed" }, chrono::DateTime::from_timestamp(until, 0).unwrap_or_default().with_timezone(&chrono::Local).format("%d %b, %H:%M"));
    Ok(())
}

/// Sir wants it now, from the window or from the phone: why it did not work stands there then. `asks`: he sits before the window.
pub async fn renew_now(vault: &Vault, config: &ConfigStore, udid: &str, asks: bool) {
    let Some(phone) = phones().into_iter().find(|p| p.udid == udid) else { return };
    {
        let mut work = lock(&WORK);
        if work.is_some() || crate::platform::hands_off() {
            return;
        }
        *work = Some(Work { doing: format!("Renewing the app on {}", phone.name), part: 0.3, ..Default::default() });
    }
    let _one = ONE.lock().await;
    let phone = phones().into_iter().find(|p| p.udid == udid).unwrap_or(phone);
    // (Where the newest one is there already, it runs on, and only its signature is a new one.)
    let whole = newest_app(&reqwest::Client::new(), 3).await.is_ok_and(|(newest, _)| newest != phone.app);
    // (First the sign-in, where one is due: the phone would sleep again meanwhile.)
    let end = match if asks { session(vault, true).await.map(drop) } else { Ok(()) } {
        Ok(()) => keep(vault, config, &phone, whole).await,
        Err(why) => Err(why),
    };
    *lock(&WORK) = None;
    *lock(&ENDED) = end.err().map(|why| if why.is_empty() { format!("{} doesn't answer: it has to be unlocked and in this Wi-Fi, or on the cable.", phone.name) } else { why }).unwrap_or_default();
    crate::gui::refresh();
}

/// Which of them asks: by where it is in this network, else by what it is (`at`: as its page says it).
fn asks(all: &[Phone], from: IpAddr, at: &str) -> Option<Phone> {
    let kind = if crate::phone_sound::is_pad(at) { "iPad" } else { "iPhone" };
    all.iter().find(|p| p.at == from.to_string()).or_else(|| all.iter().find(|p| p.kind == kind)).cloned()
}

/// What its settings page shows: the app there, until when its signature holds, the newest there is, and what goes on.
pub async fn told(from: IpAddr, at: &str) -> Value {
    let Some(phone) = asks(&phones(), from, at) else { return json!({}) };
    // (GitHub may take its time: the page does not wait for it, and the next look has the answer.)
    let asked = tokio::spawn(async { newest_app(&reqwest::Client::new(), 3).await.ok().map(|(newest, _)| newest) });
    let newest = timeout(Duration::from_millis(1200), asked).await.ok().and_then(Result::ok).flatten();
    json!({ "app": phone.app, "until": phone.until, "newest": newest, "doing": work().map(|work| work.doing), "why": fault() })
}

/// Sir wants it renewed now, from the phone itself: whether this PC knows that phone.
pub fn renews(vault: Vault, config: ConfigStore, from: IpAddr, at: &str) -> bool {
    let Some(phone) = asks(&phones(), from, at) else { return false };
    tokio::spawn(async move { renew_now(&vault, &config, &phone.udid, false).await });
    true
}

/// Whether his phones are to be left alone: from the evening before an alarm until an hour after it rang. Its app sleeps then with one ear
/// on the PC (`phone_alarms::waits`), which a new version would end. (`ring`: the one that is meant, kept for that hour.)
fn rests(ring: &mut Option<NaiveDateTime>, next: Option<NaiveDateTime>, now: NaiveDateTime) -> bool {
    if ring.is_none_or(|at| now < at || now > at + TimeDelta::hours(1)) {
        *ring = next;
    }
    ring.is_some_and(|at| now > at - TimeDelta::hours(10))
}

/// Looks every five minutes, and when a phone says hello, whether one of them needs something, and sees to it when it is there.
pub fn watch(tools: crate::tools::ToolContext) {
    if crate::platform::hands_off() {
        return;
    }
    tokio::spawn(async move {
        let (mut later, mut waiting, mut ring) = (std::collections::HashMap::<String, Instant>::new(), false, None);
        loop {
            // (A phone that is asleep or locked lets nobody in: while something waits for it, it is tried each minute.)
            let _ = timeout(Duration::from_secs(if std::mem::take(&mut waiting) { 60 } else { 300 }), HERE.notified()).await;
            let clock = &tools.stark.features.alarm;
            let next = crate::phone_alarms::next_ring(clock).into_iter().chain(crate::smart_alarm_ahead::may_ring(clock, &tools)).min();
            let rests = rests(&mut ring, next, chrono::Local::now().naive_local())
                || crate::phone_alarms::awaited()
                || crate::phone_link::timer_on("").is_some();
            for phone in phones() {
                let waits = later.get(&phone.udid).is_some_and(|until| *until > Instant::now());
                let (now, runs) = (chrono::Utc::now().timestamp(), rests || tools.stark.phone.connected());
                let newest = if !waits && takes_new(&phone, now, runs) { newest_app(&reqwest::Client::new(), 30).await.ok().map(|(newest, _)| newest) } else { None };
                let Some(whole) = needs(&phone, now, newest.as_deref(), runs).filter(|_| !waits && work().is_none()) else { continue };
                let Ok(_one) = ONE.try_lock() else { continue };
                let (vault, limit) = (tools.pim.config().vault(), Duration::from_secs(1200));
                match timeout(limit, keep(&vault, &tools.config, &phone, whole)).await.unwrap_or_else(|_| Err("it went on and on".into())) {
                    Ok(()) => lock(&ENDED).clear(),
                    // (Not there just now.)
                    Err(why) if why.is_empty() => waiting = true,
                    // (A line that broke waits a quarter of an hour, for each time Apple is asked to sign; anything else an hour, and Apple's
                    // pause a day.)
                    Err(why) => {
                        warn!("[IPHONE APP] {}: {why}", phone.name);
                        let pause = if why.contains("pause") { 86_400 } else if why == BROKE { 900 } else { 3600 };
                        later.insert(phone.udid, Instant::now() + Duration::from_secs(pause));
                        // (A new sign-in is what only Sir can do, and without one the app would end within days.)
                        if why == SIGN_IN && fault() != why {
                            crate::hud_notify::record(&format!("{}: {why}", phone.name), true);
                        }
                        // (A device that fell asleep meanwhile: that is tried again, and nothing for Sir to do.)
                        if why != BROKE {
                            *lock(&ENDED) = why;
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings page on a phone is told of that phone, at home and from where no address says which one it is.
    #[test]
    fn the_phone_that_asks_is_told_of_itself() {
        let of = |kind: &str, at: &str| Phone { udid: format!("{kind} {at}"), kind: kind.into(), at: at.into(), ..Default::default() };
        let all = [of("iPhone", "192.168.0.11"), of("iPad", "192.168.0.12"), of("iPhone", "192.168.0.13")];
        let who = |from: &str, at: &str| asks(&all, from.parse().unwrap(), at).map(|p| p.udid).unwrap_or_default();
        assert_eq!(who("192.168.0.13", "phone"), "iPhone 192.168.0.13");
        assert_eq!(who("192.168.0.12", "iPad"), "iPad 192.168.0.12");
        assert_eq!((who("127.0.0.1", "iPad"), who("127.0.0.1", "phone")), ("iPad 192.168.0.12".into(), "iPhone 192.168.0.11".into()));
        assert!(asks(&all[..1], "127.0.0.1".parse().unwrap(), "iPad").is_none());
    }

    #[test]
    fn the_newest_release_with_an_app_is_taken() {
        let release = |tag: &str, files: &[&str]| json!({ "tag_name": tag, "assets": files.iter().map(|name| json!({ "name": name })).collect::<Vec<_>>() });
        let all = json!([release("v3.125.0", &["JAI.exe"]), release("v3.124.0", &["JAI.exe", "JAI-iOS.ipa"]), release("v3.123.0", &["JAI-iOS.ipa"])]);
        assert_eq!(newest(&all).map(|(version, file)| (version, file["name"].clone())), Some(("3.124.0".into(), json!("JAI-iOS.ipa"))));
        assert!(newest(&json!({ "message": "rate limited" })).is_none());
    }

    #[test]
    fn a_phone_is_seen_to_in_time() {
        let phone = |until: i64, app: &str| Phone { until, app: app.into(), ..Default::default() };
        let day = 86_400;
        assert_eq!(needs(&phone(6 * day, "3.123.0"), 0, Some("3.123.0"), false), None);
        assert_eq!(needs(&phone(3 * day, "3.123.0"), 0, Some("3.123.0"), false), Some(false), "half of it is over");
        assert_eq!(needs(&phone(3 * day, "3.123.0"), 0, None, false), Some(false), "GitHub does not answer: its signature at least");
        assert_eq!(needs(&phone(6 * day, "3.123.0"), 0, Some("3.124.0"), false), Some(true));
        assert_eq!(needs(&phone(7 * day - 3600, "3.123.0"), 0, Some("3.124.0"), false), None, "it was put there an hour ago");
        assert_eq!(needs(&phone(5 * day, "3.123.0"), 0, Some("3.124.0"), true), None, "he listens there: the new version waits");
        assert_eq!(needs(&phone(3 * day, "3.123.0"), 0, Some("3.124.0"), true), Some(false));
    }

    #[test]
    fn nothing_new_is_put_there_on_the_night_before_an_alarm() {
        let at = |day: u32, hour: u32, minute: u32| chrono::NaiveDate::from_ymd_opt(2027, 1, day).unwrap().and_hms_opt(hour, minute, 0).unwrap();
        let (first, second) = (Some(at(12, 6, 45)), Some(at(13, 6, 45)));
        let mut ring = None;
        assert!(!rests(&mut ring, first, at(11, 20, 0)) && rests(&mut ring, first, at(11, 21, 0)) && rests(&mut ring, first, at(12, 6, 44)));
        // (It rang, and the list has moved on to the next one: he may have it snooze.)
        assert!(rests(&mut ring, second, at(12, 7, 30)) && !rests(&mut ring, second, at(12, 7, 50)));
        // (Called off in the evening.)
        assert!(rests(&mut ring, second, at(12, 22, 0)) && !rests(&mut ring, None, at(12, 22, 5)));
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
        assert!(plain("Auth error -20970: Your account information was entered incorrectly.").contains("not the reason"));
        assert!(plain(" \u{25CF} GrandSlam error during app token request\n \u{25CF} Auth error -22411: This action cannot be completed at this time").contains("once more"));
        assert!(plain("Developer error 1100: Your session has expired. Please log in.").contains("once more"));
        assert!(plain("HTTP 429 Too Many Requests").contains("pause"));
        assert_eq!(plain("\n \u{25CF} device socket io failed\n \u{2570} somewhere.rs:154"), BROKE);
        assert_eq!(plain("\n \u{25CF} device is locked\n"), BROKE, "the phone, not the account at Apple");
        assert!(plain("Auth error -20209: This Apple Account has been locked for security reasons").contains("iforgot"));
        assert!(plain("This device has reached the maximum number of installed apps using a free developer profile").contains("three apps"));
        assert!(plain("No developer teams available").contains("developer.apple.com"));
        assert_eq!(plain("\u{25CF} Something else\n  at somewhere"), "Something else");
        assert!(plain("\n \u{25CF} Failed to retrieve certificate identity\n \u{25CF} Developer error 7460: Maximum number of certificates reached").contains("no certificate left"));
        assert_eq!(plain("\n \u{25CF} Failed to sign\n \u{251C} somewhere.rs:12\n \u{25CF} No room\n"), "Failed to sign: No room");
    }

    /// A device that falls asleep does not hang up: where nothing moves any more it is over, and a slow one is left alone.
    #[tokio::test]
    async fn a_dead_line_is_given_up() {
        let (quiet, moved) = (Duration::from_secs(1), Mutex::new(Instant::now()));
        let slow = async {
            for _ in 0..15 {
                tokio::time::sleep(quiet / 10).await;
                *lock(&moved) = Instant::now();
            }
            Ok(())
        };
        assert_eq!(while_it_moves(quiet, &moved, slow).await, Ok(()));
        assert_eq!(while_it_moves(quiet, &Mutex::new(Instant::now()), std::future::pending()).await, Err(BROKE.to_string()));
    }

    /// A device is asked to stay awake in the words of Apple's own sync, and its answer is waited for.
    #[tokio::test]
    async fn a_device_is_asked_to_stay_awake() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (here, mut there) = tokio::io::duplex(4096);
        let device = async {
            let mut long = [0; 4];
            there.read_exact(&mut long).await.unwrap();
            let mut asked = vec![0; u32::from_be_bytes(long) as usize];
            there.read_exact(&mut asked).await.unwrap();
            let says = b"<?xml version=\"1.0\"?><plist version=\"1.0\"><dict/></plist>";
            there.write_all(&[&(says.len() as u32).to_be_bytes()[..], says].concat()).await.unwrap();
            plist::from_bytes::<plist::Dictionary>(&asked).unwrap()
        };
        let (asked, held) = tokio::join!(device, Awake::from_stream(Idevice::new(Box::new(here), "J.A.I.")));
        assert!(held.is_ok() && asked["CommandKey"] == "CommandCreateAssertion".into() && asked["AssertionTypeKey"] == "AMDPowerAssertionTypeWirelessSync".into());
    }

    /// The phones of this network, by their own word. `JAI_REAL_PHONES=1 cargo test --release the_phones_here -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks the home network"]
    async fn the_phones_here_name_themselves() {
        if std::env::var_os("JAI_REAL_PHONES").is_some() {
            println!("trusted PCs: {:?}, developers: {:?}", named("_apple-mobdev2").await, named("_remotepairing").await);
        }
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
        for (which, (at, shelf)) in HELPERS.iter().enumerate() {
            let mut account = AppleAccount::builder("nobody@example.com").anisette_provider(helper(&vault, which).unwrap()).err_429_retries(None).build().await.unwrap();
            let apple = account.grandslam_client.clone();
            let said = account.anisette_generator.get_anisette_data(apple).await.unwrap();
            assert!(said.get_headers().len() >= 3 && vault.has_secret(KEPT, &format!("shelf:{shelf}ani_state_3")), "{at}: {:?}", said.get_headers().keys());
        }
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
