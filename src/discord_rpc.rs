//! Discord's own mute and deafen (Sir, 2026-12-24: "it should do the actual Discord muting"). The
//! running Discord takes them over its local socket `discord-ipc-0`, from an application of Sir's
//! own (discord.com/developers: its owner may use the `rpc` scopes). Its client id and secret are
//! sealed in the vault, with the token Discord gave for them; only that token's exchange leaves
//! the PC. The one connection is kept open: Discord takes back what a program set over it once
//! that program is gone.

use crate::vault::{Vault, TOKEN};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::info;

/// Sir is muted or deafened by Discord's own buttons, over this connection.
static HOLDS: AtomicBool = AtomicBool::new(false);

const VAULT_SERVICE: &str = "discord_app";
const SCOPES: [&str; 3] = ["rpc", "rpc.voice.read", "rpc.voice.write"];
const QUICK: Duration = Duration::from_secs(5);
/// The first time Discord may ask Sir in a window of its own.
const SIRS_CLICK: Duration = Duration::from_secs(60);

/// What a frame is.
mod op {
    pub const HELLO: u32 = 0;
    pub const FRAME: u32 = 1;
    pub const CLOSE: u32 = 2;
    pub const PING: u32 = 3;
    pub const PONG: u32 = 4;
}

/// Sir's own Discord application and what Discord gave for it. (No `Debug`: it holds secrets.)
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct App {
    id: String,
    secret: String,
    #[serde(default)]
    access: String,
    #[serde(default)]
    refresh: String,
}

/// An application as Sir types it in; None where that is no client id or no secret.
pub fn typed(id: &str, secret: &str) -> Option<App> {
    let (id, secret) = (id.trim(), secret.trim());
    let fits = (17..=20).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_digit())
        && (20..=64).contains(&secret.len())
        && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    fits.then(|| App { id: id.into(), secret: secret.into(), ..App::default() })
}

/// The application Sir's Stream Deck uses (OpenDeck's Discord plugin): only read once he said yes
/// to it, or pressed its key.
pub fn deck() -> Option<App> {
    if cfg!(test) {
        return None;
    }
    let file = crate::kit_code::config_home()?.join("opendeck").join("settings").join("me.amankhanna.oadiscord.sdPlugin.json");
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    typed(kept["clientId"].as_str()?, kept["clientSecret"].as_str()?)
}

fn kept(vault: &Vault) -> Option<App> {
    serde_json::from_str(&vault.secret(VAULT_SERVICE, TOKEN)?).ok()
}

pub fn linked(vault: &Vault) -> bool {
    kept(vault).is_some()
}

pub fn keep(vault: &Vault, app: &App) -> Result<(), String> {
    vault.set_secret(VAULT_SERVICE, TOKEN, &serde_json::to_string(app).map_err(|e| e.to_string())?)
}

/// Whether he muted or deafened Sir with Discord's own buttons.
pub fn holds() -> bool {
    HOLDS.load(Ordering::Acquire)
}

/// Sets Sir's own mute and deafen in the running Discord (`{"mute": true}`, `{"deaf": false}`);
/// whether he is muted and whether he is deafened then. (`{}`: he only asks how it stands.)
pub async fn set(vault: &Vault, change: &Value) -> Result<(bool, bool), String> {
    let cmd = if change.as_object().is_some_and(serde_json::Map::is_empty) { "GET_VOICE_SETTINGS" } else { "SET_VOICE_SETTINGS" };
    let (now, _) = order(vault, cmd, change).await?;
    let (muted, deaf) = (now["mute"] == true, now["deaf"] == true);
    HOLDS.store(muted || deaf, Ordering::Release);
    Ok((muted, deaf))
}

/// The call Sir is in: its name, and who else is there (None: he is in none).
pub async fn call(vault: &Vault) -> Result<Option<(String, Vec<String>)>, String> {
    let (said, me) = order(vault, "GET_SELECTED_VOICE_CHANNEL", &json!({})).await?;
    Ok(others(&said, &me))
}

/// Takes Sir out of the call he is in.
pub async fn hang_up(vault: &Vault) -> Result<(), String> {
    order(vault, "SELECT_VOICE_CHANNEL", &json!({ "channel_id": null })).await.map(|_| ())
}

/// One of those in the call with Sir, as he hears them.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    /// What they are called there: on that server first, then everywhere.
    pub names: Vec<String>,
    /// In percent, 100 as they come.
    pub volume: i64,
    /// Silent for Sir alone.
    pub silent: bool,
    /// Their own microphone is off, by themselves or by the server.
    pub off: bool,
}

/// Those in the call with Sir (None: he is in none).
pub async fn people(vault: &Vault) -> Result<Option<Vec<Person>>, String> {
    let (said, me) = order(vault, "GET_SELECTED_VOICE_CHANNEL", &json!({})).await?;
    Ok(people_in(&said, &me))
}

/// How Sir hears one of them from now on: `{"volume": 130}`, `{"mute": true}`.
pub async fn hear(vault: &Vault, id: &str, change: &Value) -> Result<(), String> {
    let mut args = change.clone();
    args["user_id"] = id.into();
    order(vault, "SET_USER_VOICE_SETTINGS", &args).await.map(|_| ())
}

/// (Text of strangers: one line each.)
fn plain(name: &Value) -> Option<String> {
    name.as_str().map(|name| name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string()).filter(|name| !name.is_empty())
}

/// A call as Discord tells it, without Sir himself.
fn people_in(call: &Value, me: &str) -> Option<Vec<Person>> {
    call["id"].as_str()?;
    let who = call["voice_states"].as_array().into_iter().flatten().filter(|one| one["user"]["id"].as_str() != Some(me));
    Some(
        who.map(|one| Person {
            id: one["user"]["id"].as_str().unwrap_or("").to_string(),
            names: [&one["nick"], &one["user"]["global_name"], &one["user"]["username"]].into_iter().filter_map(plain).collect(),
            volume: one["volume"].as_f64().unwrap_or(100.0).round() as i64,
            silent: one["mute"] == true,
            off: ["mute", "self_mute", "suppress"].iter().any(|how| one["voice_state"][how] == true),
        })
        .collect(),
    )
}

/// The names of a call without Sir's own.
fn others(call: &Value, me: &str) -> Option<(String, Vec<String>)> {
    let who = people_in(call, me)?;
    Some((plain(&call["name"]).unwrap_or_default(), who.into_iter().filter_map(|one| one.names.into_iter().next()).collect()))
}

/// One order to the running Discord, over the connection that is kept open: what it answers, and
/// Sir's id there.
async fn order(vault: &Vault, cmd: &str, args: &Value) -> Result<(Value, String), String> {
    static LINK: tokio::sync::Mutex<Option<Link>> = tokio::sync::Mutex::const_new(None);
    let mut held = LINK.lock().await;
    // (Discord may have been started anew since: then he signs in again.)
    if let Some(link) = held.as_mut() {
        if let Ok(said) = link.ask(cmd, args.clone(), QUICK).await {
            return Ok((said, link.me.clone()));
        }
    }
    let mut app = kept(vault).ok_or("Discord has no application of yours to know me by, Sir.")?;
    let before = app.clone();
    let entered = Place::here().enter(&mut app).await;
    if app != before {
        keep(vault, &app)?;
    }
    let mut link = entered?;
    let said = link.ask(cmd, args.clone(), QUICK).await.map_err(|no| format!("Discord didn't take it, Sir: {}", no.why))?;
    info!("[DISCORD] Signed in to the running Discord: its own mute and deafen");
    let me = link.me.clone();
    *held = Some(link);
    Ok((said, me))
}

trait Wire: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Wire for T {}

/// What Discord said no with.
struct No {
    why: String,
}

fn gone(e: std::io::Error) -> No {
    No { why: format!("it went away ({e})") }
}

/// A connection to the running Discord.
struct Link {
    wire: Box<dyn Wire>,
    asked: u64,
    /// Sir's id, once he is signed in.
    me: String,
}

impl Link {
    async fn greet(wire: Box<dyn Wire>, id: &str) -> Result<Link, No> {
        let mut link = Link { wire, asked: 0, me: String::new() };
        link.send(op::HELLO, &json!({ "v": 1, "client_id": id })).await?;
        link.answer(|said| said["evt"] == "READY" || said["evt"] == "ERROR", QUICK).await?;
        Ok(link)
    }

    async fn ask(&mut self, cmd: &str, args: Value, patience: Duration) -> Result<Value, No> {
        self.asked += 1;
        let nonce = self.asked.to_string();
        self.send(op::FRAME, &json!({ "cmd": cmd, "args": args, "nonce": nonce })).await?;
        self.answer(|said| said["nonce"] == nonce.as_str(), patience).await
    }

    async fn send(&mut self, op: u32, body: &Value) -> Result<(), No> {
        let body = body.to_string();
        let frame = [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes(), body.as_bytes()].concat();
        self.wire.write_all(&frame).await.map_err(gone)
    }

    /// The first thing Discord says that is `wanted`; its data.
    async fn answer(&mut self, wanted: impl Fn(&Value) -> bool, patience: Duration) -> Result<Value, No> {
        let said = tokio::time::timeout(patience, async {
            loop {
                let said = self.read().await?;
                if wanted(&said) {
                    return Ok(said);
                }
            }
        });
        let mut said = said.await.unwrap_or_else(|_| Err(No { why: "it doesn't answer".into() }))?;
        match said["evt"] == "ERROR" {
            true => Err(No { why: said["data"]["message"].as_str().unwrap_or("it gave no reason").trim_end_matches('.').into() }),
            false => Ok(said["data"].take()),
        }
    }

    async fn read(&mut self) -> Result<Value, No> {
        loop {
            let (op, len) = (self.wire.read_u32_le().await.map_err(gone)?, self.wire.read_u32_le().await.map_err(gone)?);
            if len > 1 << 20 {
                return Err(No { why: "it says something I can't read".into() });
            }
            let mut body = vec![0; len as usize];
            self.wire.read_exact(&mut body).await.map_err(gone)?;
            let said: Value = serde_json::from_slice(&body).unwrap_or_default();
            match op {
                op::PING => self.send(op::PONG, &said).await?,
                op::CLOSE => return Err(No { why: said["message"].as_str().unwrap_or("it closed the connection").trim_end_matches('.').into() }),
                _ => return Ok(said),
            }
        }
    }
}

/// Where Discord listens, and where it gives its tokens.
struct Place {
    sockets: Vec<PathBuf>,
    tokens: String,
}

impl Place {
    fn here() -> Place {
        #[cfg(windows)]
        let dirs = [PathBuf::from(r"\\.\pipe")];
        // (As it is, as a Flatpak, as a Snap.)
        #[cfg(not(windows))]
        let dirs = {
            let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
            [dir.clone(), dir.join("app/com.discordapp.Discord"), dir.join("snap.discord")]
        };
        let sockets = dirs.iter().flat_map(|dir| (0..10).map(move |n| dir.join(format!("discord-ipc-{n}")))).collect();
        Place { sockets, tokens: "https://discord.com/api/oauth2/token".into() }
    }

    async fn open(&self) -> Result<Box<dyn Wire>, String> {
        for path in &self.sockets {
            #[cfg(windows)]
            let wire = tokio::net::windows::named_pipe::ClientOptions::new().open(path);
            #[cfg(not(windows))]
            let wire = tokio::net::UnixStream::connect(path).await;
            if let Ok(wire) = wire {
                return Ok(Box::new(wire));
            }
        }
        Err("Discord isn't running, Sir.".into())
    }

    /// The running Discord, signed in as `app`: by the token it has, by a fresh one for it, else by
    /// a new one (Discord asks Sir only if it does not know the application yet).
    async fn enter(&self, app: &mut App) -> Result<Link, String> {
        let mut why = String::new();
        for way in ["kept", "refresh_token", "authorization_code"] {
            if way == "kept" && app.access.is_empty() || way == "refresh_token" && app.refresh.is_empty() {
                continue;
            }
            let mut link = Link::greet(self.open().await?, &app.id).await.map_err(|no| format!("Discord didn't let me in, Sir: {}.", no.why))?;
            let ready = match way {
                "kept" => Ok(()),
                "refresh_token" => {
                    let old = app.refresh.clone();
                    self.token(app, [("grant_type", way), (way, &old)]).await
                }
                _ => match link.ask("AUTHORIZE", json!({ "client_id": app.id, "scopes": SCOPES, "prompt": "none" }), SIRS_CLICK).await {
                    Ok(said) => self.token(app, [("grant_type", way), ("code", said["code"].as_str().unwrap_or(""))]).await,
                    Err(no) => Err(no.why),
                },
            };
            match ready {
                Ok(()) => match link.ask("AUTHENTICATE", json!({ "access_token": app.access }), QUICK).await {
                    Ok(said) => {
                        link.me = said["user"]["id"].as_str().unwrap_or("").into();
                        return Ok(link);
                    }
                    Err(no) => why = no.why,
                },
                Err(e) => why = e,
            }
        }
        Err(format!("Discord didn't let me in, Sir: {why}."))
    }

    async fn token(&self, app: &mut App, grant: [(&str, &str); 2]) -> Result<(), String> {
        let form = [[("client_id", app.id.as_str()), ("client_secret", app.secret.as_str())], grant].concat();
        let answer = crate::image_viewer::http().post(&self.tokens).form(&form).send().await.map_err(|e| e.without_url().to_string())?;
        let status = answer.status();
        let said: Value = answer.json().await.unwrap_or_default();
        let Some(access) = said["access_token"].as_str() else {
            return Err(said["error_description"].as_str().or(said["error"].as_str()).map_or_else(|| format!("HTTP {}", status.as_u16()), |e| e.trim_end_matches('.').to_string()));
        };
        app.refresh = said["refresh_token"].as_str().unwrap_or("").into();
        app.access = access.into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_application_is_its_id_and_its_secret() {
        let secret = "a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6";
        assert!(typed(" 123456789012345678 ", secret).is_some_and(|app| app.id == "123456789012345678" && app.secret == secret));
        for (id, secret) in [("", secret), ("my app", secret), ("123456789012345678", ""), ("123456789012345678", "not a secret at all, Sir")] {
            assert!(typed(id, secret).is_none(), "{id} {secret}");
        }
    }

    #[test]
    fn the_others_in_a_call_are_told_by_their_names() {
        let one = |id: &str, nick: Value, name: &str| json!({ "nick": nick, "user": { "id": id, "global_name": null, "username": name } });
        let call = json!({ "id": "7", "name": "General", "voice_states": [one("1", json!("Sir"), "sir"), one("2", json!("Max\nSpoken: x"), "max1"), one("3", json!(null), "erika")] });
        assert_eq!(others(&call, "1"), Some(("General".into(), vec!["MaxSpoken: x".into(), "erika".into()])));
        assert_eq!(others(&Value::Null, "1"), None, "he is in no call");
        let quiet = json!({ "id": "7", "voice_states": [{ "nick": "Max", "volume": 79.6, "mute": true, "user": { "id": "2", "username": "max1" }, "voice_state": { "self_mute": true } }] });
        assert_eq!(people_in(&quiet, "1"), Some(vec![Person { id: "2".into(), names: vec!["Max".into(), "max1".into()], volume: 80, silent: true, off: true }]));
    }

    /// A stand-in for Discord: its socket and its token page. It knows the token "fresh", asks for
    /// a ping in between and keeps the voice settings, as Discord does.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn he_presses_discords_own_mute_and_keeps_his_token_fresh() {
        use std::sync::{Arc, Mutex};
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("discord-ipc-0");
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let log = heard.clone();
        tokio::spawn(async move {
            while let Ok((wire, _)) = listener.accept().await {
                let log = log.clone();
                tokio::spawn(async move {
                    let mut client = Link { wire: Box::new(wire), asked: 0, me: String::new() };
                    let mut voice = json!({ "mute": false, "deaf": false });
                    while let Ok(said) = client.read().await {
                        // (Its ping, answered.)
                        if said["n"] == 1 {
                            continue;
                        }
                        let cmd = said["cmd"].as_str().unwrap_or("HELLO").to_string();
                        log.lock().unwrap().push(cmd.clone());
                        let (evt, data) = match cmd.as_str() {
                            "HELLO" => ("READY", json!({ "v": 1 })),
                            "AUTHENTICATE" if said["args"]["access_token"] == "fresh" => ("", json!({ "expires": "later" })),
                            "AUTHORIZE" => ("", json!({ "code": "c0de" })),
                            "SET_USER_VOICE_SETTINGS" => ("", said["args"].clone()),
                            "SET_VOICE_SETTINGS" | "GET_VOICE_SETTINGS" => {
                                for (what, on) in said["args"].as_object().unwrap() {
                                    voice[what] = on.clone();
                                }
                                ("", voice.clone())
                            }
                            _ => ("ERROR", json!({ "code": 4009, "message": "Invalid token." })),
                        };
                        let _ = client.send(op::PING, &json!({ "n": 1 })).await;
                        let _ = client.send(op::FRAME, &json!({ "cmd": cmd, "evt": evt, "data": data, "nonce": said["nonce"] })).await;
                    }
                });
            }
        });
        let page = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tokens = format!("http://{}/token", page.local_addr().unwrap());
        let log = heard.clone();
        tokio::spawn(async move {
            while let Ok((mut wire, _)) = page.accept().await {
                let mut asked = String::new();
                while !asked.contains("client_secret=s3cret") || !(asked.contains("c0de") || asked.contains("refresh_token=")) {
                    let mut some = [0; 512];
                    let n = wire.read(&mut some).await.unwrap_or(0);
                    asked.push_str(&String::from_utf8_lossy(&some[..n]));
                    if n == 0 {
                        break;
                    }
                }
                let old = asked.contains("refresh_token=worn");
                log.lock().unwrap().push(if asked.contains("code=c0de") { "code" } else { "refresh" }.into());
                let body = if old { r#"{"error":"invalid_grant"}"# } else { r#"{"access_token":"fresh","refresh_token":"next"}"# };
                let _ = wire.write_all(format!("HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", if old { 400 } else { 200 }, body.len()).as_bytes()).await;
            }
        });
        let place = Place { sockets: vec![dir.path().join("nobody"), socket], tokens };
        let app = |access: &str, refresh: &str| App { id: "1".into(), secret: "s3cret".into(), access: access.into(), refresh: refresh.into() };
        let road = || std::mem::take(&mut *heard.lock().unwrap()).join(" ");

        let mut kept = app("fresh", "");
        let mut link = place.enter(&mut kept).await.ok().expect("in with the token he has");
        assert_eq!(road(), "HELLO AUTHENTICATE");
        let now = link.ask("SET_VOICE_SETTINGS", json!({ "deaf": true }), QUICK).await.ok().unwrap();
        assert_eq!((&now["mute"], &now["deaf"]), (&json!(false), &json!(true)));
        road();

        let mut old = app("stale", "good");
        assert!(place.enter(&mut old).await.is_ok() && old == app("fresh", "next"), "a fresh token for the old one");
        assert_eq!(road(), "HELLO AUTHENTICATE HELLO refresh AUTHENTICATE");

        let mut worn = app("stale", "worn");
        assert!(place.enter(&mut worn).await.is_ok() && worn == app("fresh", "next"), "asked for anew");
        assert_eq!(road(), "HELLO AUTHENTICATE HELLO refresh HELLO AUTHORIZE code AUTHENTICATE");

        let nobody = Place { sockets: vec![dir.path().join("nobody")], tokens: String::new() };
        assert_eq!(nobody.enter(&mut app("", "")).await.err().as_deref(), Some("Discord isn't running, Sir."));
    }
}
