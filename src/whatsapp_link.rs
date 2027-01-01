//! Sir's WhatsApp as a linked device, the way WhatsApp Web is one: he scans a code once, the
//! session is kept in a database of its own beside the memory, and J.A.I. reads and sends his
//! messages himself, with no browser and without WhatsApp Desktop. The client is an unofficial
//! one (the `whatsapp-rust` crate): WhatsApp's terms do not allow those, which the login window
//! says before he scans.
//!
//! This module only speaks the protocol. What a message means to J.A.I. (who it is from, his
//! rules, what he keeps) is `whatsapp_client`'s.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use whatsapp_rust::prelude::*;
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::PresencePolicy;

/// Where the link stands, for the settings window and for "is WhatsApp linked?".
#[derive(Debug, Clone, PartialEq, Default)]
pub enum State {
    #[default]
    Off,
    Connecting,
    /// The code his phone scans (WhatsApp → Linked devices → Link a device).
    Code(String),
    Linked,
    Failed(String),
}

/// A message as WhatsApp delivered it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    pub id: String,
    /// The chat's address: the person's for a direct chat, the group's for a group.
    pub chat: String,
    pub sender: String,
    /// "+49151…" when WhatsApp gave the sender's number.
    pub phone: String,
    /// The name the sender gave himself.
    pub name: String,
    pub text: String,
    /// Unix seconds.
    pub at: i64,
    pub from_me: bool,
    pub group: bool,
    /// The group's name ("" in a direct chat, or while WhatsApp has not told it).
    pub group_name: String,
}

/// What the link tells J.A.I.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Message(Message),
    /// How someone is saved in his phone's address book.
    Saved { address: String, phone: String, name: String },
    /// He read this chat on another device.
    Read { chat: String },
    /// A picture or a document someone sent, fetched and kept at `path`.
    Media { chat: String, sender: String, phone: String, name: String, kind: &'static str, path: PathBuf, caption: String },
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static CLIENT: LazyLock<Mutex<Option<Arc<Client>>>> = LazyLock::new(Mutex::default);
/// The session is over for good (he logged out, here or on the phone): its database goes.
static FORGET: AtomicBool = AtomicBool::new(false);
/// Where the pictures and documents people send are kept.
static MEDIA: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(Mutex::default);
/// The names of Sir's groups by their address, as WhatsApp gave them.
static GROUPS: LazyLock<Mutex<std::collections::HashMap<String, String>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn state() -> State {
    lock(&STATE).clone()
}

pub fn linked() -> bool {
    state() == State::Linked
}

fn set(state: State) {
    *lock(&STATE) = state;
}

fn fail(why: &str) {
    tracing::warn!("[WHATSAPP] The link failed: {why}");
    set(State::Failed(why.to_string()));
}

fn client() -> Result<Arc<Client>, String> {
    lock(&CLIENT).clone().filter(|_| linked()).ok_or_else(|| "WhatsApp is not linked".to_string())
}

/// "+49 151 1234567" or an address WhatsApp gave ("…@s.whatsapp.net", "…@lid", "…@g.us").
fn address(to: &str) -> Result<Jid, String> {
    if to.contains('@') {
        return to.parse().map_err(|_| format!("'{to}' is no WhatsApp address"));
    }
    let digits: String = to.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 7 {
        return Err(format!("'{to}' is no phone number"));
    }
    Ok(Jid::pn(digits))
}

fn phone_of(sender: &Jid, other: Option<&Jid>) -> String {
    [Some(sender), other].into_iter().flatten().find(|j| j.is_pn()).map(|j| format!("+{}", j.user_base())).unwrap_or_default()
}

/// What a message says: its text, a picture's caption, or what it is.
fn text_of(message: &wa::Message) -> Option<String> {
    if let Some(text) = message.text_content().or(message.get_caption()).filter(|t| !t.trim().is_empty()) {
        return Some(text.to_string());
    }
    let m = message.get_base_message();
    let kind = if m.audio_message.as_option().is_some() {
        "a voice message"
    } else if m.image_message.as_option().is_some() {
        "a picture"
    } else if m.video_message.as_option().is_some() {
        "a video"
    } else if m.sticker_message.as_option().is_some() {
        "a sticker"
    } else if m.document_message.as_option().is_some() {
        "a document"
    } else if m.location_message.as_option().is_some() {
        "a location"
    } else if m.contact_message.as_option().is_some() {
        "a contact"
    } else {
        return None;
    };
    Some(format!("[{kind}]"))
}

/// The events the link acts on (the client builds no others for it).
const HEARD: [EventKind; 12] = [
    EventKind::PairingQrCode,
    EventKind::PairingQrCodesExhausted,
    EventKind::PairSuccess,
    EventKind::Connected,
    EventKind::Disconnected,
    EventKind::LoggedOut,
    EventKind::StreamReplaced,
    EventKind::TemporaryBan,
    EventKind::ClientOutdated,
    EventKind::Messages,
    EventKind::ContactUpdate,
    EventKind::Receipt,
];

/// A file name of what someone sent, safe on every system.
fn safe_name(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_') { c } else { '_' }).collect();
    name.trim_matches(['.', ' ']).chars().take(80).collect()
}

/// A picture or a document in a message: fetched in the background, kept, and told.
fn fetch(message: &wa::Message, chat: String, sender: String, phone: String, name: String, tell: Arc<dyn Fn(News) + Send + Sync>) {
    let m = message.get_base_message();
    let (image, document) = (m.image_message.as_option().cloned(), m.document_message.as_option().cloned());
    if image.is_none() && document.is_none() {
        return;
    }
    let (Some(dir), Ok(client)) = (lock(&MEDIA).clone(), client()) else { return };
    let caption = message.get_caption().unwrap_or("").to_string();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
    tokio::spawn(async move {
        let limits = whatsapp_rust::download::DownloadLimits::default();
        let (kind, file, bytes) = match (image, document) {
            (Some(image), _) => {
                let ext = match image.mimetype.as_deref() {
                    Some("image/png") => "png",
                    Some("image/webp") => "webp",
                    _ => "jpg",
                };
                ("picture", format!("{stamp} {}.{ext}", safe_name(&name)), client.download(&image, limits).await)
            }
            (None, Some(document)) => ("document", format!("{stamp} {}", safe_name(document.file_name.as_deref().unwrap_or("document"))), client.download(&document, limits).await),
            (None, None) => return,
        };
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(e) => return tracing::warn!("[WHATSAPP] A {kind} from {name} could not be fetched: {e}"),
        };
        // (The pictures of an album arrive in the same second: one at a time, each under a name
        // that is still free.)
        static KEEPS: Mutex<()> = Mutex::new(());
        let kept = {
            let _one = lock(&KEEPS);
            let (stem, ext) = file.rsplit_once('.').unwrap_or((&file, "bin"));
            let path = crate::image_viewer::free_name(&dir, stem, ext);
            std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bytes)).map(|_| path)
        };
        let path = match kept {
            Ok(path) => path,
            Err(e) => return tracing::warn!("[WHATSAPP] A {kind} from {name} could not be kept: {e}"),
        };
        tell(News::Media { chat, sender, phone, name, kind, path, caption });
    });
}

fn on_event(event: &Event, tell: &Arc<dyn Fn(News) + Send + Sync>) {
    match event {
        Event::PairingQrCode(code) => set(State::Code(code.code.clone())),
        Event::PairingQrCodesExhausted(_) => fail("the code ran out before it was scanned"),
        Event::PairSuccess(_) => set(State::Connecting),
        Event::Connected(_) => {
            tracing::info!("[WHATSAPP] Linked");
            set(State::Linked);
            // His groups' names, once a link: a message from one of them says where it was written.
            if let Ok(client) = client() {
                tokio::spawn(async move {
                    let _ = client.presence().set_unavailable().await;
                    match client.groups().list_participating().await {
                        Ok(groups) => lock(&GROUPS).extend(groups.into_iter().filter_map(|g| Some((g.id.to_non_ad_string(), g.subject.filter(|s| !s.trim().is_empty())?)))),
                        Err(e) => tracing::warn!("[WHATSAPP] His groups' names could not be read: {e}"),
                    }
                });
            }
        }
        Event::Disconnected(_) if linked() => set(State::Connecting),
        Event::LoggedOut(_) => {
            FORGET.store(true, Ordering::Release);
            fail("the phone has unlinked me");
        }
        Event::StreamReplaced(_) => fail("another session took this link's place"),
        Event::TemporaryBan(_) => fail("WhatsApp has blocked this link for a while"),
        Event::ClientOutdated(_) => fail("WhatsApp wants a newer client than mine"),
        Event::Messages(_) => {
            for m in event.messages() {
                let (info, from) = (&m.info, &m.info.source);
                if info.is_status_stanza || from.chat.is_status_broadcast() || from.chat.is_newsletter() {
                    continue;
                }
                let Some(text) = text_of(&m.message) else { continue };
                let message = Message {
                    id: info.id.to_string(),
                    chat: from.chat.to_non_ad_string(),
                    sender: from.sender.to_non_ad_string(),
                    phone: phone_of(&from.sender, from.sender_alt.as_ref()),
                    name: info.push_name.to_string(),
                    text,
                    at: info.timestamp.as_secs(),
                    from_me: from.is_from_me,
                    group: from.is_group,
                    group_name: if from.is_group { lock(&GROUPS).get(&from.chat.to_non_ad_string()).cloned().unwrap_or_default() } else { String::new() },
                };
                if !message.from_me {
                    fetch(&m.message, message.chat.clone(), message.sender.clone(), message.phone.clone(), message.name.clone(), tell.clone());
                }
                match client() {
                    // A group not met yet in this link: its name is asked for first.
                    Ok(client) if message.group && message.group_name.is_empty() => {
                        let (tell, chat) = (tell.clone(), from.chat.clone());
                        tokio::spawn(async move {
                            let mut message = message;
                            if let Some(name) = client.groups().fetch_metadata(&chat).await.ok().and_then(|g| g.subject).filter(|s| !s.trim().is_empty()) {
                                lock(&GROUPS).insert(message.chat.clone(), name.clone());
                                message.group_name = name;
                            }
                            tell(News::Message(message));
                        });
                    }
                    _ => tell(News::Message(message)),
                }
            }
        }
        Event::ContactUpdate(saved) => {
            let name = saved.action.full_name.as_deref().or(saved.action.first_name.as_deref()).unwrap_or("").trim();
            if !name.is_empty() {
                let number = saved.action.pn_jid.as_deref().and_then(|j| j.parse::<Jid>().ok());
                tell(News::Saved { address: saved.jid.to_non_ad_string(), phone: phone_of(&saved.jid, number.as_ref()), name: name.to_string() });
            }
        }
        Event::Receipt(receipt) if receipt.r#type == ReceiptType::ReadSelf => tell(News::Read { chat: receipt.source.chat.to_non_ad_string() }),
        _ => {}
    }
}

/// Links (the first time: shows the code to scan) and stays linked until `logout`. What comes in
/// is handed to `tell`.
pub fn start(session: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) {
    {
        let mut state = lock(&STATE);
        if !matches!(*state, State::Off | State::Failed(_)) {
            return;
        }
        *state = State::Connecting;
    }
    *lock(&MEDIA) = Some(session.with_file_name("jai_whatsapp_media"));
    let tell: Arc<dyn Fn(News) + Send + Sync> = Arc::new(tell);
    tokio::spawn(async move {
        if let Err(e) = run(&session, tell).await {
            fail(&e);
        }
        *lock(&CLIENT) = None;
        if FORGET.swap(false, Ordering::AcqRel) {
            forget(&session).await;
        }
        let mut state = lock(&STATE);
        if !matches!(*state, State::Failed(_)) {
            *state = State::Off;
        }
    });
}

/// The link itself. It never says that Sir is online: WhatsApp takes a device that says so for the one he reads on, and tells
/// his phone of no message any more (Sir, 2026-12-30: "I still get the notification on my phone").
async fn quiet_bot(session: &Path, tell: Arc<dyn Fn(News) + Send + Sync>) -> Result<Bot, String> {
    let store = SqliteStore::open(&session.to_string_lossy()).await.map_err(|e| format!("its session would not open ({e})"))?;
    Bot::builder()
        .with_backend(store)
        .with_presence_policy(PresencePolicy::Manual)
        .on_event_for(&HEARD, move |event, _| {
            on_event(&event, &tell);
            std::future::ready(())
        })
        .build()
        .await
        .map_err(|e| e.to_string())
}

async fn run(session: &Path, tell: Arc<dyn Fn(News) + Send + Sync>) -> Result<(), String> {
    let bot = quiet_bot(session, tell).await?;
    *lock(&CLIENT) = Some(bot.client());
    let ended = bot.run().await;
    tracing::info!("[WHATSAPP] The link ended: {ended:?}");
    Ok(())
}

/// Removes the session's files (the store lets go of them a moment after the link ends).
async fn forget(session: &Path) {
    let files = ["", "-wal", "-shm"].map(|tail| PathBuf::from(format!("{}{tail}", session.to_string_lossy())));
    for _ in 0..40 {
        if files.iter().all(|f| std::fs::remove_file(f).is_ok() || !f.exists()) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    tracing::warn!("[WHATSAPP] The session's files are still in use and stay");
}

/// Sends `text` to a number or an address; the message's id.
pub async fn send(to: &str, text: &str) -> Result<String, String> {
    let sent = client()?.send_text(address(to)?, text).await.map_err(|e| e.to_string())?;
    Ok(sent.message_id.to_string())
}

/// Sends a picture (JPEG, PNG or WebP) or a `film` (MP4) from this PC to a number or an address; the message's id.
pub async fn send_file(to: &str, path: &Path, film: bool) -> Result<String, String> {
    use whatsapp_rust::{media, wacore::download::MediaType};
    let client = client()?;
    let bytes = tokio::fs::read(path).await.map_err(|e| format!("{} could not be read ({e})", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mimetype = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    let upload = client.upload(bytes, if film { MediaType::Video } else { MediaType::Image }, Default::default()).await.map_err(|e| e.to_string())?;
    let message = if film { media::video_message(upload, media::VideoOptions::default()) } else { media::image_message(upload, media::ImageOptions::default().with_mimetype(mimetype)) };
    let sent = client.send_message(address(to)?, message).await.map_err(|e| e.to_string())?;
    Ok(sent.message_id.to_string())
}

/// Puts an emoji on a message of a direct chat ("" takes it off again).
pub async fn react(chat: &str, message: &str, emoji: &str) -> Result<(), String> {
    let chat = address(chat)?;
    let id = message.parse().map_err(|_| "that message has no id".to_string())?;
    let target = MessageRef::new(&chat, id, None, false).map_err(|e| e.to_string())?;
    client()?.send_reaction(&target, emoji).await.map(|_| ()).map_err(|e| e.to_string())
}

/// Unlinks this device on his account and forgets the session.
pub async fn logout() {
    FORGET.store(true, Ordering::Release);
    let client = lock(&CLIENT).clone();
    if let Some(client) = client {
        let report = client.logout().await;
        tracing::info!("[WHATSAPP] Logged out: {report:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_or_an_address_names_a_chat() {
        assert_eq!(address("+49 151 1234567").unwrap().to_string(), "491511234567@s.whatsapp.net");
        assert_eq!(address("1203630250@g.us").unwrap().to_string(), "1203630250@g.us");
        assert_eq!(address("12345@lid").unwrap().to_string(), "12345@lid");
        assert!(address("Max").is_err() && address("12").is_err());
    }

    /// WhatsApp must not take this link for the device Sir reads on.
    #[tokio::test]
    async fn his_phone_is_still_told_of_every_message() {
        let dir = std::env::temp_dir().join(format!("jai_whatsapp_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let bot = quiet_bot(&dir.join("session.db"), Arc::new(|_| {})).await.unwrap();
        assert_eq!(bot.client().presence_policy(), PresencePolicy::Manual);
        drop(bot);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_sent_while_he_is_not_linked() {
        assert_eq!(state(), State::Off);
        assert!(client().is_err());
    }
}
