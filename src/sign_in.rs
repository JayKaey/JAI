//! Signing in to a service by its own page ("log into Google"): Sir logs in there as he always
//! does, J.A.I. takes what he needs from it (a password made for him alone, the school login, a
//! session), fills in the settings, tests the connection and closes the window.
//!
//! The page stands in a window of WebKitGTK (`sign_in_window`, Linux), else in one of Edge,
//! Chrome or their kin with a profile of its own that goes with it. Where a site lets neither in,
//! it opens in Sir's own browser and the password he copies there is taken off the clipboard.
//! What runs in the page is `assets/sign_in.js`; what it saw is checked again here (`Taken`).

use crate::itslearning_bw_sso::{APP_REDIRECT, CLIENT_ID};
use crate::pim::Pim;
use crate::pim_config::{self, CalendarSettings, EmailSettings, PimSettings, WebUntisSettings, CALENDAR, EMAIL, LMS, WEBUNTIS};
use crate::web_connector::{host_of, normalize_url, COOKIES};
use crate::webuntis_client::Auth;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tracing::info;

/// What reads the page; the service it is for is put in front.
const SCRIPT: &str = include_str!("../assets/sign_in.js");
/// How long the password Sir copies in his own browser is waited for.
const COPY_WITHIN: Duration = Duration::from_secs(10 * 60);

/// The services with a sign-in, as Sir knows them.
pub const SERVICES: [(&str, &str); 4] = [(EMAIL, "Google Mail"), (CALENDAR, "Apple Calendar"), (WEBUNTIS, "WebUntis"), (LMS, "itslearning")];

/// The sign-in under way.
struct Now {
    what: String,
    state: String,
    task: tokio::task::AbortHandle,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);
/// The sign-ins that have ended: each may have filled in the settings.
static ENDED: AtomicUsize = AtomicUsize::new(0);

/// How many sign-ins have ended.
pub fn ended() -> usize {
    ENDED.load(Ordering::Acquire)
}

fn now() -> MutexGuard<'static, Option<Now>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sign-in under way and how it stands (for the hub).
pub fn under_way() -> Option<(String, String)> {
    now().as_ref().map(|n| (n.what.clone(), n.state.clone()))
}

/// The sign-in under way is over.
fn over() -> Option<Now> {
    now().take().inspect(|_| {
        ENDED.fetch_add(1, Ordering::AcqRel);
    })
}

/// Closes the sign-in under way.
pub fn stop() {
    if let Some(last) = over() {
        last.task.abort();
    }
}

/// What Sir names, as something to sign in to: "my Google account" → the e-mail, "example.com" →
/// that site.
pub fn named(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    if t.contains('.') && !t.contains(' ') {
        let (host, own) = (host_of(&t), [("google", EMAIL), ("gmail", EMAIL), ("icloud", CALENDAR), ("apple", CALENDAR), ("webuntis", WEBUNTIS), ("itslearning", LMS)]);
        return Some(own.iter().find(|(site, _)| host.split('.').any(|part| part == *site)).map_or_else(|| host.clone(), |(_, service)| service.to_string()));
    }
    pim_config::parse_service(&t).filter(|s| SERVICES.iter().any(|(service, _)| service == s)).map(str::to_string)
}

/// Opens the sign-in for a service or a website, in place of one under way. (Called where tokio
/// runs.)
pub fn start(pim: &Pim, what: &str) -> Result<String, String> {
    let plan = Plan::of(what, &pim.config().settings())?;
    let told = format!("Opened the sign-in window for {0}.\nSpoken: Sign in to {0} there, Sir. I'll see to the rest.", plan.name);
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(told);
    }
    stop();
    let (pim, what) = (pim.clone(), plan.what.clone());
    // (Held until the task is noted: it cannot end before that.)
    let mut noted = now();
    let task = tokio::spawn(async move {
        let line = run(&pim, &plan).await.unwrap_or_else(|why| why);
        over();
        pim.alert(line);
    });
    *noted = Some(Now { what, state: "Waiting for you in the sign-in window.".into(), task: task.abort_handle() });
    Ok(told)
}

/// What Sir signs in to: a service, or a website by its host.
#[derive(Debug, Clone, PartialEq)]
struct Plan {
    what: String,
    name: String,
    url: String,
    say: String,
    /// What itslearning's sign-in must bring back with its code.
    state: String,
}

impl Plan {
    fn of(what: &str, s: &PimSettings) -> Result<Plan, String> {
        let state = uuid::Uuid::new_v4().simple().to_string();
        let (name, url, say) = match what {
            EMAIL => ("Google", "https://myaccount.google.com/apppasswords?hl=en".to_string(), "Sign in to Google as you always do, Sir. Then I make a key of my own for your mail and close this window."),
            CALENDAR => ("Apple", "https://account.apple.com/account/manage/section/security".to_string(), "Sign in to Apple as you always do, Sir. Then I make a key of my own for your calendar and close this window."),
            WEBUNTIS => {
                let (server, school) = (host_of(&s.webuntis.server), s.webuntis.school.trim());
                let url = match school {
                    // (The server every install begins with is nobody's yet: Sir looks his school up.)
                    "" if s.webuntis.server == WebUntisSettings::default().server => "https://webuntis.com/".to_string(),
                    "" => format!("https://{server}/WebUntis/"),
                    school => format!("https://{server}/WebUntis/?school={}#/basic/login", urlencoding::encode(school)),
                };
                ("WebUntis", url, "Sign in to WebUntis, Sir. I keep that login sealed on this PC, to read your timetable.")
            }
            LMS if s.lms.base_url.trim().is_empty() => return Err("Give me your school's itslearning address first, Sir: the itslearning tab of the Integrations hub.".into()),
            LMS => {
                let base = normalize_url(&s.lms.base_url);
                let url = format!("{}/oauth2/authorize.aspx?client_id={CLIENT_ID}&state={state}&response_type=code&redirect_uri={}&scope=SCOPE", base.trim_end_matches('/'), urlencoding::encode(APP_REDIRECT));
                ("itslearning", url, "Sign in to itslearning, Sir, and let its app in if it asks. I take it from there.")
            }
            site if site.contains('.') && !site.contains(' ') => {
                let url = normalize_url(site).replacen("http://", "https://", 1);
                let host = host_of(&url);
                return Ok(Plan { what: host.clone(), say: format!("Sign in to {host}, Sir, then close this window. I read it with that login from then on."), name: host, url, state });
            }
            other => return Err(format!("There is no sign-in for {other}.")),
        };
        Ok(Plan { what: what.into(), name: name.into(), url, say: say.into(), state })
    }

    /// Whether the window's cookies are wanted: a website's, and WebUntis's where the school signs
    /// in elsewhere.
    fn cookies(&self) -> bool {
        !matches!(self.what.as_str(), EMAIL | CALENDAR | LMS)
    }

    /// Whether `host` is one of the sites Sir signs in at here.
    fn at(&self, host: &str) -> bool {
        let of = |host: &str, site: &str| host == site || host.strip_suffix(site).is_some_and(|sub| sub.ends_with('.'));
        match self.what.as_str() {
            EMAIL => ["accounts.google.com", "myaccount.google.com"].contains(&host),
            CALENDAR => of(host, "apple.com"),
            WEBUNTIS => of(host, "webuntis.com"),
            LMS => false,
            site => of(host, site) || of(site, host),
        }
    }
}

/// What the page has shown so far.
#[derive(Debug, Default)]
struct Taken {
    user: String,
    /// The password made for J.A.I., the school's, or itslearning's code.
    secret: String,
    server: String,
    school: String,
    /// The address he is at (for its cookies).
    page: String,
    cookies: String,
    /// Google will not have this window.
    refused: bool,
    /// Google makes no such password for this account: it has no second step.
    off: bool,
}

impl Taken {
    /// Reads a line of the window's: true when all that is needed is here.
    fn note(&mut self, plan: &Plan, line: &Value) -> bool {
        if let Some(cookies) = line["cookies"].as_str().filter(|c| !c.is_empty()) {
            self.cookies = cookies.into();
        }
        if let Some(address) = line["app"].as_str().filter(|a| plan.what == LMS && a.starts_with(APP_REDIRECT)).and_then(|a| reqwest::Url::parse(a).ok()) {
            let part = |name: &str| address.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default();
            self.secret = part("code");
            return !self.secret.is_empty() && part("state") == plan.state;
        }
        let page = &line["page"];
        let host = page["host"].as_str().unwrap_or_default();
        if !plan.at(host) {
            return false;
        }
        let top = page["top"] == true;
        let text = |name: &str| page[name].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        if plan.cookies() && top {
            self.page = text("origin").unwrap_or_default() + &text("path").unwrap_or_default();
        }
        match plan.what.as_str() {
            EMAIL | CALENDAR => {
                self.user = text("user").unwrap_or(std::mem::take(&mut self.user));
                (self.refused, self.off) = (page["refused"] == true, page["off"] == true);
                let made = top && ["myaccount.google.com", "account.apple.com", "appleid.apple.com"].contains(&host);
                self.secret = text("code").filter(|_| made).and_then(|code| app_password(&plan.what, &code)).unwrap_or_default();
                !self.secret.is_empty()
            }
            WEBUNTIS => {
                if let (Some(user), Some(pass)) = (text("user"), page["pass"].as_str().filter(|p| !p.is_empty())) {
                    (self.user, self.secret, self.server) = (user, pass.into(), host.into());
                    self.school = text("school").unwrap_or(std::mem::take(&mut self.school));
                }
                page["asks"] == false && !self.secret.is_empty()
            }
            _ => false,
        }
    }
}

/// The password a site made for J.A.I., if `text` is one and nothing else: Google's "abcd efgh
/// ijkl mnop", Apple's "abcd-efgh-ijkl-mnop" (never a page's example, all one letter).
fn app_password(what: &str, text: &str) -> Option<String> {
    let text = text.trim();
    let groups: Vec<&str> = match what {
        EMAIL => text.split_whitespace().collect(),
        CALENDAR => text.split('-').collect(),
        _ => return None,
    };
    let one = groups.len() == 4 && groups.iter().all(|g| g.len() == 4 && g.bytes().all(|b| b.is_ascii_lowercase())) && groups[0] != groups[1];
    one.then(|| if what == EMAIL { groups.concat() } else { text.to_string() })
}

/// How a window ended.
enum End {
    Signed,
    /// Sir closed it.
    Closed,
    /// It cannot open here.
    Missing(String),
    /// The site will not have it.
    Refused,
}

/// The whole sign-in; the line he says at its end.
async fn run(pim: &Pim, plan: &Plan) -> Result<String, String> {
    let mut taken = Taken::default();
    let done = || if SERVICES.iter().any(|(s, _)| *s == plan.what) { format!("You're signed in to {}, Sir.", plan.name) } else { format!("From now on I read {} the way you left it, Sir.", plan.name) };
    for own in [true, false] {
        let window = if own { own_window(plan).await } else { tokio::time::timeout(Duration::from_secs(30), browser_window(plan)).await.unwrap_or(Err("it does not answer".into())) };
        let end = match window {
            Ok(window) => attend(pim, plan, window, &mut taken).await,
            Err(why) => End::Missing(why),
        };
        match end {
            End::Signed => return Ok(done()),
            End::Closed => return Err(format!("The sign-in for {} closed before I had what I need, Sir.", plan.name)),
            End::Missing(why) => info!("[SIGN-IN] No {} window: {why}", if own { "own" } else { "browser's" }),
            End::Refused => info!("[SIGN-IN] {} will not have this window", plan.name),
        }
    }
    if !matches!(plan.what.as_str(), EMAIL | CALENDAR) {
        return Err(format!("I can't open a sign-in window here, Sir: it needs {}.", if cfg!(windows) { "Edge or Chrome" } else { "webkit2gtk-4.1" }));
    }
    copied(pim, plan, &taken).await.map(|()| done())
}

/// Stands by the window until it has what it needs, or closes.
async fn attend(pim: &Pim, plan: &Plan, mut window: Window, taken: &mut Taken) -> End {
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    let mut told_off = false;
    taken.refused = false;
    loop {
        let line = tokio::select! {
            line = window.said.recv() => line,
            _ = tick.tick(), if !taken.page.is_empty() => {
                window.tell(json!({ "cookies": taken.page }));
                continue;
            }
        };
        let Some(line) = line else { break };
        if let Some(why) = line["missing"].as_str() {
            return End::Missing(why.into());
        }
        let ready = taken.note(plan, &line);
        if taken.refused {
            return End::Refused;
        }
        if taken.off && !std::mem::replace(&mut told_off, true) {
            window.tell(json!({ "say": "Google makes such a key only with 2-Step Verification on, Sir. Switch it on here, then ask me again.", "load": "https://myaccount.google.com/signinoptions/twosv?hl=en" }));
        }
        if ready {
            window.tell(json!({ "say": "Thank you, Sir. One moment." }));
            let mut kept = keep(pim, plan, taken).await;
            // (A password just made may need a moment, and its page shows it only once.)
            for _ in 0..3 {
                if kept.is_ok() || !matches!(plan.what.as_str(), EMAIL | CALENDAR) {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
                kept = keep(pim, plan, taken).await;
            }
            match kept {
                Ok(()) => return End::Signed,
                Err(why) => {
                    info!("[SIGN-IN] {} does not answer yet: {why}", plan.name);
                    window.tell(json!({ "say": format!("That did not connect yet, Sir: {why}") }));
                    taken.secret.clear();
                }
            }
        }
    }
    // (It crashed: the next kind of window may not. One that was stopped, as J.A.I. quits, has no code.)
    if matches!(tokio::time::timeout(Duration::from_secs(1), window.program.wait()).await, Ok(Ok(how)) if how.code().is_some_and(|c| c != 0)) {
        return End::Missing("it crashed".into());
    }
    // Sir closed it: what there is to take now is the session (a website's, or WebUntis's where
    // the school signs in elsewhere).
    taken.secret.clear();
    if !taken.cookies.is_empty() && keep(pim, plan, taken).await.is_ok() { End::Signed } else { End::Closed }
}

/// Fills in the settings, seals what opens the service, and sees that it answers.
async fn keep(pim: &Pim, plan: &Plan, taken: &Taken) -> Result<(), String> {
    let config = pim.config();
    let user = |old: &str| if taken.user.is_empty() { old.to_string() } else { taken.user.clone() };
    match plan.what.as_str() {
        service @ (EMAIL | CALENDAR) => {
            let (before, worked) = (config.settings(), config.token(service));
            config.set_token(service, &taken.secret)?;
            config.update(|c| {
                if service == EMAIL {
                    c.email = EmailSettings { enabled: true, address: user(&c.email.address), mailbox: c.email.mailbox.clone(), ..Default::default() };
                } else {
                    c.calendar = CalendarSettings { enabled: true, caldav_url: CalendarSettings::default().caldav_url, username: user(&c.calendar.username), ..c.calendar.clone() };
                }
            })?;
            let kept = pim.test_service(service).await.map(|_| ());
            // (A login that opened is not lost to one that does not.)
            if let (Err(_), Some(token)) = (&kept, worked) {
                config.set_token(service, &token)?;
                config.update(|c| (c.email, c.calendar) = (before.email, before.calendar))?;
            }
            return kept;
        }
        WEBUNTIS => {
            let mut next = config.settings().webuntis;
            let server = if taken.server.is_empty() { host_of(&taken.page) } else { taken.server.clone() };
            if host_of(&next.server) != server || !taken.school.is_empty() {
                (next.server, next.school) = (server, taken.school.clone());
            }
            (next.enabled, next.username) = (true, user(&next.username));
            // (One of the two: a session that has run out must not stand before a password.)
            let password = Some(taken.secret.as_str()).filter(|s| !s.is_empty());
            let session = taken.cookies.split("; ").find_map(|c| c.strip_prefix("JSESSIONID=")).filter(|_| password.is_none());
            // (Tried before anything is kept: he may have closed a page he never signed in at.)
            pim.untis().test(&next, Auth { password, session }).await?;
            if let Some(password) = password {
                config.set_token(WEBUNTIS, password)?;
            }
            config.set_session(WEBUNTIS, session.unwrap_or_default())?;
            config.update(|c| c.webuntis = next)?;
        }
        LMS => {
            pim.lms().keepalive.sign_in(&config.settings().lms, &taken.secret).await?;
            config.update(|c| c.lms.enabled = true)?;
        }
        site => {
            for host in [site, &host_of(&taken.page)] {
                config.vault().set_secret(host, COOKIES, &taken.cookies)?;
            }
            return Ok(());
        }
    }
    pim.test_service(&plan.what).await.map(|_| ())
}

/// The site in Sir's own browser: the password he has it make and copies is taken off the
/// clipboard.
async fn copied(pim: &Pim, plan: &Plan, taken: &Taken) -> Result<(), String> {
    crate::apps::open_default_browser(&plan.url).await?;
    if let Some(now) = now().as_mut() {
        now.state = format!("Waiting for the app password you copy at {}.", plan.name);
    }
    pim.alert(format!("{} only signs you in with your own browser, Sir. Make an app password there and copy it; I take it from the clipboard.", plan.name));
    let mut last = crate::clipboard::read().await.unwrap_or_default();
    let started = std::time::Instant::now();
    while started.elapsed() < COPY_WITHIN {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let text = crate::clipboard::read().await.unwrap_or_default();
        if text == last {
            continue;
        }
        if let Some(secret) = app_password(&plan.what, &text) {
            return keep(pim, plan, &Taken { secret, user: taken.user.clone(), ..Default::default() }).await;
        }
        last = text;
    }
    Err(format!("I saw no app password of {} on the clipboard, Sir.", plan.name))
}

/// The window with the site's page: what it says, and what it is told. Gone once it is dropped.
struct Window {
    said: UnboundedReceiver<Value>,
    orders: UnboundedSender<Value>,
    program: tokio::process::Child,
    _profile: Option<Profile>,
}

impl Window {
    fn tell(&self, order: Value) {
        let _ = self.orders.send(order);
    }
}

/// The script for a plan's pages.
fn script(plan: &Plan) -> String {
    format!("const service = {};\n{SCRIPT}", json!(plan.what))
}

#[cfg(not(target_os = "linux"))]
async fn own_window(_plan: &Plan) -> Result<Window, String> {
    Err("there is none on this system".into())
}

/// J.A.I.'s own sign-in window (`sign_in_window`), brought to the front.
#[cfg(target_os = "linux")]
async fn own_window(plan: &Plan) -> Result<Window, String> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let before = crate::plasma::available().then(crate::plasma::windows);
    let mut program = std::env::current_exe()
        .and_then(|exe| tokio::process::Command::new(exe).arg("--sign-in-window").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn())
        .map_err(|e| e.to_string())?;
    let (Some(mut to), Some(from)) = (program.stdin.take(), program.stdout.take()) else { return Err("there is no way to speak with it".into()) };
    if let Some(before) = before {
        tokio::task::spawn_blocking(move || crate::apps::window_comes(&["jai-sign-in".into()], &before));
    }
    let ((says, said), (orders, mut told)) = (unbounded_channel(), unbounded_channel::<Value>());
    tokio::spawn(async move {
        while let Some(order) = told.recv().await {
            if to.write_all(format!("{order}\n").as_bytes()).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(from).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if serde_json::from_str(&line).is_ok_and(|line| says.send(line).is_err()) {
                break;
            }
        }
    });
    let hex = |c: eframe::egui::Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let theme = crate::holo::theme();
    let window = Window { said, orders, program, _profile: None };
    window.tell(json!({ "url": plan.url, "title": format!("J.A.I. // {}", plan.name), "say": plan.say, "script": script(plan), "accent": hex(theme.accent()), "ink": hex(theme.ink()) }));
    Ok(window)
}

/// A browser's profile for one sign-in: deleted once its window has gone.
struct Profile(PathBuf);

impl Drop for Profile {
    fn drop(&mut self) {
        let folder = std::mem::take(&mut self.0);
        // (Windows holds its files until the last of the browser's programs has gone.)
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_secs(1));
                if std::fs::remove_dir_all(&folder).is_ok() {
                    break;
                }
            }
        });
    }
}

/// Edge, Chrome or one of their kin, where it is installed.
fn browser() -> Option<PathBuf> {
    if cfg!(windows) {
        ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .flat_map(|root| ["Microsoft\\Edge\\Application\\msedge.exe", "Google\\Chrome\\Application\\chrome.exe", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"].map(|exe| PathBuf::from(&root).join(exe)))
            .find(|exe| exe.is_file())
    } else {
        ["google-chrome-stable", "google-chrome", "chromium", "brave", "microsoft-edge-stable"].iter().find_map(|bin| crate::apps::which(bin))
    }
}

/// The sign-in in a window of such a browser, spoken with over its DevTools protocol. Sir sees
/// it, and it ends with the sign-in: nothing of it stays in the background.
async fn browser_window(plan: &Plan) -> Result<Window, String> {
    use crate::ws_client::{connect, Message};
    let exe = browser().ok_or("there is no Edge or Chrome")?;
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let profile = Profile(std::env::temp_dir().join(format!("jai-sign-in-{}", uuid::Uuid::new_v4().simple())));
    let program = tokio::process::Command::new(exe)
        .args([format!("--app={}", plan.url), format!("--user-data-dir={}", profile.0.display()), format!("--remote-debugging-port={port}")])
        .args(["--no-first-run", "--no-default-browser-check", "--window-size=640,900"])
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut page = None;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let Ok(answer) = reqwest::get(format!("http://127.0.0.1:{port}/json/list")).await else { continue };
        let pages: Vec<Value> = answer.json().await.unwrap_or_default();
        page = pages.iter().find(|p| p["type"] == "page").and_then(|p| p["webSocketDebuggerUrl"].as_str()).map(str::to_string);
        if page.is_some() {
            break;
        }
    }
    let (mut from, to) = connect(&page.ok_or("the browser did not open its window")?).await?;
    let call = |method: &str, params: Value| json!({ "id": 1, "method": method, "params": params }).to_string();
    for (method, params) in [
        ("Page.enable", json!({})),
        ("Runtime.enable", json!({})),
        ("Runtime.addBinding", json!({ "name": "jai", "executionContextName": "jai" })),
        ("Page.addScriptToEvaluateOnNewDocument", json!({ "source": script(plan), "worldName": "jai" })),
        // (What is sent and answered is listened to at itslearning alone: that is how the page
        // goes to the app. Elsewhere it would hold the passwords Sir types.)
        (if plan.what == LMS { "Network.enable" } else { "Network.disable" }, json!({})),
        // (Anew: the page was there before its script.)
        ("Page.navigate", json!({ "url": plan.url })),
    ] {
        to.send_text(&call(method, params)).await?;
    }
    let ((says, said), (orders, mut told)) = (unbounded_channel(), unbounded_channel::<Value>());
    tokio::spawn(async move {
        while let Some(order) = told.recv().await {
            let line = match (order["load"].as_str(), order["cookies"].as_str()) {
                (Some(url), _) => call("Page.navigate", json!({ "url": url })),
                (_, Some(url)) => call("Network.getCookies", json!({ "urls": [url] })),
                _ => continue,
            };
            if to.send_text(&line).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        while let Ok(Message::Text(message)) = from.recv().await {
            if heard(&message).is_some_and(|line| says.send(line).is_err()) {
                break;
            }
        }
    });
    Ok(Window { said, orders, program, _profile: Some(profile) })
}

/// A message of the browser's, as J.A.I.'s own window would say it.
fn heard(message: &str) -> Option<Value> {
    // (The page on its way to the app's address: in a header, a request or a script's own words.)
    if let Some(address) = message.replace("\\u0026", "&").split('"').find(|part| part.starts_with(APP_REDIRECT) && part.contains("code=")) {
        return Some(json!({ "app": address }));
    }
    let v: Value = serde_json::from_str(message).ok()?;
    if v["method"] == "Runtime.bindingCalled" {
        return Some(json!({ "page": serde_json::from_str::<Value>(v["params"]["payload"].as_str()?).ok()? }));
    }
    let cookies: Vec<String> = v["result"]["cookies"].as_array()?.iter().filter_map(|c| Some(format!("{}={}", c["name"].as_str()?, c["value"].as_str()?))).collect();
    Some(json!({ "cookies": cookies.join("; ") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(what: &str) -> Plan {
        let mut s = PimSettings::default();
        (s.webuntis.school, s.lms.base_url) = ("musterschule".into(), "https://myschool.itslearning.com".into());
        Plan::of(what, &s).unwrap()
    }

    fn page(host: &str, more: Value) -> Value {
        let mut page = json!({ "host": host, "origin": format!("https://{host}"), "top": true });
        page.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        json!({ "page": page })
    }

    /// Sir, 2026-12-11: "basically i simply want to be able to log into a site and JAI automaticly
    /// gets everything he needs and fills in the rest him self".
    #[test]
    fn google_and_apple_hand_over_the_password_made_for_him() {
        let (google, mut taken) = (plan(EMAIL), Taken::default());
        assert!(!taken.note(&google, &page("accounts.google.com", json!({ "user": "max@example.com" }))));
        // Only Google's own page, and only as the window's own page, is believed.
        let code = json!({ "code": "abcd efgh ijkl mnop" });
        for other in [page("evil.example.com", code.clone()), page("accounts.google.com", code.clone()), page("myaccount.google.com.example.com", code.clone()), page("myaccount.google.com", json!({ "code": "abcd efgh ijkl mnop", "top": false }))] {
            assert!(!taken.note(&google, &other) && taken.secret.is_empty(), "{other}");
        }
        assert!(taken.note(&google, &page("myaccount.google.com", code)));
        assert_eq!((taken.user.as_str(), taken.secret.as_str()), ("max@example.com", "abcdefghijklmnop"));
        // "This browser or app may not be secure", and an account without its second step.
        taken.note(&google, &page("accounts.google.com", json!({ "refused": true })));
        assert!(taken.refused);
        taken.note(&google, &page("myaccount.google.com", json!({ "off": true })));
        assert!(taken.off && !taken.refused);

        let (apple, mut taken) = (plan(CALENDAR), Taken::default());
        assert!(!taken.note(&apple, &page("idmsa.apple.com", json!({ "user": "max@example.com", "top": false }))));
        assert!(!taken.note(&apple, &page("account.apple.com", json!({ "code": "xxxx-xxxx-xxxx-xxxx" }))), "the example on the page");
        assert!(taken.note(&apple, &page("account.apple.com", json!({ "code": "abcd-efgh-ijkl-mnop" }))));
        assert_eq!((taken.user.as_str(), taken.secret.as_str()), ("max@example.com", "abcd-efgh-ijkl-mnop"));

        // Off the clipboard, the same: nothing but a password.
        for (what, text, secret) in [(EMAIL, " abcd efgh ijkl mnop\n", Some("abcdefghijklmnop")), (EMAIL, "this text just says abcd", None), (EMAIL, "Abcd efgh ijkl mnop", None), (CALENDAR, "abcd efgh ijkl mnop", None)] {
            assert_eq!(app_password(what, text).as_deref(), secret, "{text}");
        }
    }

    #[test]
    fn webuntis_hands_over_the_login_once_the_form_is_gone() {
        let (plan, mut taken) = (plan(WEBUNTIS), Taken::default());
        assert_eq!(plan.url, "https://hebe.webuntis.com/WebUntis/?school=musterschule#/basic/login");
        let at = |pass: &str, asks: bool| page("myschool.webuntis.com", json!({ "user": "max", "pass": pass, "asks": asks, "school": "myschool" }));
        assert!(!taken.note(&plan, &page("webuntis.com", json!({ "asks": false }))), "the page that finds the school");
        assert!(!taken.note(&plan, &at("gehei", true)), "he is still typing");
        assert!(!taken.note(&plan, &at("geheim!", true)));
        assert!(!taken.note(&plan, &page("login.example.com", json!({ "pass": "other", "user": "x", "asks": false }))), "another site's form is not read");
        assert!(taken.note(&plan, &page("myschool.webuntis.com", json!({ "asks": false }))), "the page after it knows nothing of the form any more");
        assert_eq!((taken.user.as_str(), taken.secret.as_str(), taken.server.as_str(), taken.school.as_str()), ("max", "geheim!", "myschool.webuntis.com", "myschool"));
    }

    #[test]
    fn itslearnings_code_must_come_back_from_this_sign_in() {
        let (plan, mut taken) = (plan(LMS), Taken::default());
        assert!(plan.url.contains(&format!("state={}&", plan.state)) && plan.url.contains("itsl-itslearning%3A%2F%2Flogin"), "{}", plan.url);
        assert!(!taken.note(&plan, &json!({ "app": "itsl-itslearning://login/?state=another&code=c" })));
        assert!(!taken.note(&plan, &json!({ "app": format!("itsl-itslearning://login/?state={}&Error=invalid_request", plan.state) })));
        let app = format!("itsl-itslearning://login/?state={}&code=a%2Bb", plan.state);
        assert!(taken.note(&plan, &json!({ "app": app })));
        assert_eq!(taken.secret, "a+b");
        // A browser's window says the same in its own words, wherever it meets the address.
        let heard_it = heard(&json!({ "method": "Network.responseReceivedExtraInfo", "params": { "headers": { "Location": app } } }).to_string().replace('&', "\\u0026"));
        assert_eq!(heard_it, Some(json!({ "app": app })));
        assert_eq!(heard(&json!({ "method": "Runtime.bindingCalled", "params": { "name": "jai", "payload": "{\"host\":\"a.example\"}" } }).to_string()), Some(json!({ "page": { "host": "a.example" } })));
        assert_eq!(heard(&json!({ "id": 1, "result": { "cookies": [{ "name": "a", "value": "1" }, { "name": "b", "value": "2" }] } }).to_string()), Some(json!({ "cookies": "a=1; b=2" })));
        assert_eq!((heard("{\"id\":1,\"result\":{}}"), heard("no json")), (None, None));
    }

    /// The window of a browser, for real (Edge or Chrome on this PC): what it says about a site for
    /// a quarter of a minute. `JAI_REAL_BROWSER=example.com`, or `http://…` as itslearning.
    #[tokio::test]
    #[ignore = "opens a browser's window"]
    async fn a_browsers_window_speaks() {
        let Ok(site) = std::env::var("JAI_REAL_BROWSER") else { return };
        let mut s = PimSettings::default();
        s.lms.base_url = site.clone();
        let plan = Plan::of(if site.starts_with("http:") { LMS } else { &site }, &s).unwrap();
        let mut window = browser_window(&plan).await.unwrap();
        let until = tokio::time::Instant::now() + Duration::from_secs(15);
        while let Ok(Some(line)) = tokio::time::timeout_at(until, window.said.recv()).await {
            println!("{line}");
            if let Some(origin) = line["page"]["origin"].as_str() {
                window.tell(json!({ "cookies": origin }));
            }
        }
    }

    #[test]
    fn a_website_keeps_the_login_he_left_it_with() {
        assert_eq!((named("example.com").as_deref(), named("https://www.example.com/a?b").as_deref(), named("my Google account").as_deref(), named("mail.google.com").as_deref()), (Some("example.com"), Some("example.com"), Some(EMAIL), Some(EMAIL)));
        assert_eq!((named("discord"), named("my website"), named("")), (None, None, None));
        assert_eq!(named("pineapple.com").as_deref(), Some("pineapple.com"), "not Apple's");
        let (plan, mut taken) = (Plan::of("example.com", &PimSettings::default()).unwrap(), Taken::default());
        assert_eq!((plan.what.as_str(), plan.url.as_str(), plan.cookies()), ("example.com", "https://example.com", true));
        taken.note(&plan, &page("accounts.google.com", json!({})));
        assert!(taken.page.is_empty(), "another site's session is not taken along");
        taken.note(&plan, &page("www.example.com", json!({})));
        taken.note(&plan, &json!({ "cookies": "session=1" }));
        assert_eq!((taken.page.as_str(), taken.cookies.as_str()), ("https://www.example.com", "session=1"));
        assert!(Plan::of(LMS, &PimSettings::default()).is_err() && Plan::of("all", &PimSettings::default()).is_err());
        assert_eq!(Plan::of(WEBUNTIS, &PimSettings::default()).unwrap().url, "https://webuntis.com/");
    }
}
