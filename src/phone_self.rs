//! J.A.I. inside Sir's phone (`ios_inside`) and the PC he comes from. What the phone takes along, so that he knows the same
//! there without a line to this PC: a copy of
//! his memory and his settings, for the app alone (`/api/phone/self`, Sir's own key only). What opens something else stays
//! here: the vault, the phones' and accounts' keys, tokens and passwords in the settings. Nor do the lyrics of the songs he
//! has shown go along, which are most of it.
//!
//! What Sir has him write down there (a list, a note, a fact, a date) is kept as the calls it was (`note`), and made here too as
//! soon as the phone is back (`/api/phone/journal`).

use chrono::{DateTime, Duration, Local};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Tables the phone has no use for, or no right to.
const STAYS: [&str; 9] = ["vault_secrets", "sir_phones", "account_keys", "account_log", "remote_nodes", "voice_clips", "research_sources", "research_facts", "whatsapp_messages"];
/// Settings that belong to this PC and not to him.
const MINE: [&str; 11] = ["satellite", "hud_window", "hud_maximized", "preferred_mic", "preferred_speaker", "headset_off_speaker", "headset_off_loudness_pct", "discord_call_output", "discord_listen_source", "memory_db_path", "llm_runtime_dir"];

/// Tools that work the PC itself. Inside the phone there is none, and he says so instead of claiming a thing done.
const WORKS_THE_PC: &[&str] = &[
    "window_management", "move_window_to_monitor", "tile_windows", "close_application", "close_applications", "is_app_running", "top_processes", "get_system_status", "focus_mode", "inspect_screen_or_selection", "screenshot", "desktop_notes", "clipboard_history",
    "show_app_shortcuts", "thermal_advisor", "screen_time_report", "jaios_setup", "os_system", "pc_setting", "device_batteries", "headset", "eject_drive", "processor_share", "larger_mind", "github_installer", "get_remote_pc_status", "control_remote_pc", "manage_remote_node",
    "teleport_content", "beam_to_device", "phone_sound", "look_at_photo", "workshop", "dev_helper", "find_files", "read_text_file", "create_or_overwrite_file", "edit_file_surgical", "undo_last_file_edit", "search_inside_files", "run_shell_command", "spawn_coding_project",
    "patch_own_source", "smart_folder_cleanup", "undo_last_cleanup", "run_sandbox_calculation_or_script", "diagnose_minecraft_or_server", "light_pen", "screen_recorder", "save_instant_replay", "download_or_extract_media", "printer_link", "esp32_project", "tv",
    "party_guests", "party_lyrics", "room_camera", "game_frames", "games", "target_practice", "control_youtube", "discord_bot", "call_mute", "telephone", "away_mode", "whatsapp_link", "check_whatsapp_messages", "reply_to_last_whatsapp", "send_whatsapp_message",
    "set_auto_responder", "check_unread_emails", "summarize_email", "search_emails", "check_all_communications", "start_background_research",
];
/// Windows of his that show the PC.
const SHOWS_THE_PC: &[&str] = &["disk_map", "network_radar", "clips", "audio_mixer", "system_stats", "mobile_qr"];
/// Calls that write something of Sir's down: made on the phone without the PC, they are made on the PC later. (What the phone
/// itself keeps, its timers, alarms and reminders, is none of them.)
const WRITES: &[&str] = &["parked", "money_owed", "create_or_update_widget", "remove_widget", "notebook", "remember_fact", "delete_memory", "create_calendar_event", "modify_or_delete_calendar_event", "manage_contacts", "manage_workout", "manage_finances_and_goals", "manage_flashcards"];
pub const NO_PC: &str = "That needs your PC, and it doesn't answer just now, Sir.";
/// The calls made without the PC, one a line.
const JOURNAL: &str = "without_the_pc.jsonl";

/// Whether this call needs the PC: a tool that works it, or one of his windows that shows it.
pub fn needs_the_pc(tool: &str, args: &Value) -> bool {
    let view = || args["view"].as_str().and_then(crate::jai_views::JaiSubWindow::parse).is_some_and(|view| shows_the_pc(view.id()));
    WORKS_THE_PC.contains(&tool) || tool == "open_jai_view" && view()
}

pub fn shows_the_pc(view: &str) -> bool {
    SHOWS_THE_PC.contains(&view)
}

/// Writes a call down that the PC is to make too.
pub fn note(tool: &str, args: &Value) {
    // (Looked at only: nothing for the PC.)
    let reads = matches!(args["action"].as_str(), Some("list" | "show" | "read" | "search" | "find" | "due" | "summary" | "status" | "one" | "where" | "way"))
        // (Where he parked is told with the spot itself: `parked`.)
        || tool == crate::parked::TOOL && args["action"] == "keep" && args["at"].is_null();
    if WRITES.contains(&tool) && !reads {
        let line = json!({ "tool": tool, "args": args, "at": Local::now().to_rfc3339() });
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(JOURNAL).and_then(|mut file| writeln!(file, "{line}"));
    }
}

/// What became of Sir's alarms on the phone without the PC, for the PC: each as it stands now.
pub fn note_alarms(alarms: &[Value]) {
    let lines: String = alarms.iter().map(|alarm| format!("{}\n", json!({ "alarm": alarm }))).collect();
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(JOURNAL).and_then(|mut file| file.write_all(lines.as_bytes()));
}

/// How long something took on the phone, for its log and for the PC's, which gets it with the rest: no word of what it was about. (A phone
/// shows nobody the log of an app, and he was slow there for a day before anybody knew why.)
pub fn took(what: &str, began: std::time::Instant) {
    static NOTED: AtomicUsize = AtomicUsize::new(0);
    if !crate::platform::inside() {
        return;
    }
    let ms = began.elapsed().as_millis() as u64;
    tracing::info!("[INSIDE] {what} in {ms} ms");
    // (Enough of them to see how he fares, and never so many that they crowd anything out.)
    if NOTED.fetch_add(1, Ordering::AcqRel) < 60 {
        let line = json!({ "took": what, "ms": ms, "at": Local::now().to_rfc3339() });
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(JOURNAL).and_then(|mut file| writeln!(file, "{line}"));
    }
}

/// What the phone noted without this PC, made here too: how much of it went well.
pub async fn caught_up(tools: &crate::tools::ToolContext, journal: &str) -> (usize, usize) {
    let (mut fine, mut all) = (0, 0);
    let noted = || journal.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    for time in noted().filter(|line| line["took"].is_string()).take(300) {
        tracing::info!("[INSIDE] On the phone, {}: {} in {} ms", time["at"].as_str().unwrap_or(""), time["took"].as_str().unwrap_or(""), time["ms"]);
    }
    let alarms: Vec<Value> = noted().filter(|line| line["alarm"].is_object()).map(|line| line["alarm"].clone()).collect();
    if !alarms.is_empty() {
        tools.stark.features.alarm.merge(&alarms);
    }
    for call in noted().filter(|line| line["tool"].is_string()).take(2000) {
        let Some(tool) = call["tool"].as_str().filter(|tool| WRITES.contains(tool)) else { continue };
        all += 1;
        fine += usize::from(tools.execute(tool, &call["args"]).await.success);
    }
    (fine, all)
}

/// What the phone took along came anew while he runs there: his memory is that one from now on. (What was written down there has
/// gone to the PC before, and came back with it.)
pub fn takes_over(tools: &crate::tools::ToolContext, db: &Path) -> Result<(), String> {
    let (along, new) = (Path::new("taken_along.bin"), db.with_extension("along"));
    unpack(&std::fs::read(along).map_err(|e| e.to_string())?, &new)?;
    let said = |e: rusqlite::Error| e.to_string();
    // (An alarm set here a moment ago is not in what came: of each the newer state stays. Those nobody has touched since 3.134 came from
    // there.)
    let alarms: Vec<Value> = tools.stark.features.alarm.rows().into_iter().filter(|row| row["changed"].as_i64().unwrap_or(0) > 1_000_000).collect();
    {
        let from = rusqlite::Connection::open(&new).map_err(said)?;
        let mut to = rusqlite::Connection::open(db).map_err(said)?;
        to.busy_timeout(std::time::Duration::from_secs(5)).map_err(said)?;
        rusqlite::backup::Backup::new(&from, &mut to).and_then(|copy| copy.run_to_completion(1000, std::time::Duration::from_millis(2), None)).map_err(said)?;
    }
    for done in [along, &new] {
        let _ = std::fs::remove_file(done);
    }
    tools.stark.features.alarm.merge(&alarms);
    crate::music::takes_over(db);
    tools.reminders.reload();
    tools.widgets.reload(db).map_err(said)
}

// ---- what of Sir's music lies on the phone itself ----

/// The playlists that have played there without internet, by their links, one a line and the newest first. (Beside his memory and not in
/// it: that comes anew from the PC.)
const PLAYLISTS_HERE: &str = "playlists_here.txt";

pub fn playlists_here() -> Vec<String> {
    std::fs::read_to_string(PLAYLISTS_HERE).unwrap_or_default().lines().map(String::from).collect()
}

/// This one has just played without internet.
pub fn lies_here(list: &str) {
    let all: Vec<String> = std::iter::once(list.to_string()).chain(playlists_here().into_iter().filter(|one| one != list)).take(200).collect();
    let _ = std::fs::write(PLAYLISTS_HERE, all.join("\n"));
}

// ---- what comes first on the phone ----

/// How many sentences of Sir's he hears, answers or speaks just now, and when the last of them was through (`ears::now_ms`).
static ASKED: (AtomicUsize, AtomicU64) = (AtomicUsize::new(0), AtomicU64::new(0));
/// So long he stays ready for the next one before he goes on reading himself in (ms).
const STAYS_READY: u64 = 6_000;

/// The app asks him for something: until it has it, nothing else of his takes the phone's few cores. (All at once, each was up to sixty
/// times slower: Whisper, which hears a sentence in half a second alone, took a minute, 2027-01-01.)
/// (`0`: whether he stays ready after it. What he overheard and wasn't for him asks for nothing more.)
pub struct Wanted(pub bool);

impl Wanted {
    pub fn begin() -> Self {
        ASKED.0.fetch_add(1, Ordering::AcqRel);
        Self(true)
    }
}

impl Drop for Wanted {
    fn drop(&mut self) {
        if self.0 {
            ASKED.1.store(crate::ears::now_ms(), Ordering::Release);
        }
        ASKED.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether his ears and his voice are there. (After a minute the rest waits for them no longer: one of them may be missing.)
pub fn hears_and_speaks() -> bool {
    crate::startup_sequence::is_up(1) && crate::startup_sequence::is_up(2) || crate::ears::now_ms() > 60_000
}

/// Whether they are, and nobody has wanted anything of him for a moment.
pub fn at_rest() -> bool {
    hears_and_speaks() && ASKED.0.load(Ordering::Acquire) == 0 && crate::ears::now_ms().saturating_sub(ASKED.1.load(Ordering::Acquire)) >= STAYS_READY
}

/// Does something long that the engine has to read. Inside the phone it waits until he is at rest, gives way as soon as Sir wants something,
/// and goes on after that where it was: what the engine has read stays read. (On a PC there is room for both.)
pub async fn unless_wanted<T, F: std::future::Future<Output = T>>(does: impl Fn() -> F) -> T {
    if !crate::platform::inside() {
        return does().await;
    }
    let wanted = || async {
        while ASKED.0.load(Ordering::Acquire) == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    };
    loop {
        crate::platform::until_he_may_work_hard().await;
        tokio::select! {
            done = does() => return done,
            () = wanted() => {}
        }
    }
}

// ---- what was last read of the world: the weather, Sir's timetable ----

/// When what he answers from was read, where that was not just now.
static READ_AT: Mutex<Option<DateTime<Local>>> = Mutex::new(None);

/// Keeps what was just read, each under its key and the newest `most` of them, for when there is no line (here or on the phone,
/// which takes it along).
pub fn keep(kind: &str, new: impl Iterator<Item = (String, Value)>, most: usize) {
    let mut all = crate::kit::get("last_read", kind).and_then(|kept| kept.as_object().cloned()).unwrap_or_default();
    let now = Local::now().to_rfc3339();
    all.extend(new.map(|(key, value)| (key, json!({ "at": now, "value": value }))));
    while all.len() > most {
        let Some(oldest) = all.iter().min_by_key(|(key, kept)| (kept["at"].as_str().unwrap_or("").to_string(), key.to_string())).map(|(key, _)| key.clone()) else { break };
        all.remove(&oldest);
    }
    let _ = crate::kit::put("last_read", kind, &Value::Object(all));
}

/// What was kept so, if it is no older than `hours`: inside the phone alone, and he says when it was read (`as_of`).
pub fn kept(kind: &str, hours: i64, picks: impl Fn(&str) -> bool) -> Option<Value> {
    let (at, value) = crate::platform::inside().then(|| last(kind, hours, picks)).flatten()?;
    let mut read = READ_AT.lock().unwrap_or_else(|e| e.into_inner());
    *read = Some(read.map_or(at, |was| was.min(at)));
    Some(value)
}

fn last(kind: &str, hours: i64, picks: impl Fn(&str) -> bool) -> Option<(DateTime<Local>, Value)> {
    let all = crate::kit::get("last_read", kind)?;
    let (_, kept) = all.as_object()?.iter().filter(|(key, _)| picks(key)).max_by_key(|(_, kept)| kept["at"].as_str().unwrap_or("").to_string())?;
    let at = DateTime::parse_from_rfc3339(kept["at"].as_str()?).ok()?.with_timezone(&Local);
    (Local::now() - at < Duration::hours(hours)).then(|| (at, kept["value"].clone()))
}

/// All of that kind as it was read last, each with when that was: here too, for whoever goes by it (`smart_alarm_ahead`).
pub fn all_kept(kind: &str) -> Vec<(String, DateTime<Local>, Value)> {
    let all = crate::kit::get("last_read", kind).and_then(|kept| kept.as_object().cloned()).unwrap_or_default();
    all.into_iter().filter_map(|(key, kept)| Some((key, DateTime::parse_from_rfc3339(kept["at"].as_str()?).ok()?.with_timezone(&Local), kept["value"].clone()))).collect()
}

/// "That is as of yesterday, 18:04.": said behind an answer out of what was kept.
pub fn as_of() -> Option<String> {
    let at = READ_AT.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let day = match (Local::now().date_naive() - at.date_naive()).num_days() {
        0 => String::new(),
        1 => "yesterday, ".to_string(),
        _ => at.format("%A, ").to_string(),
    };
    Some(format!("That is as of {day}{}.", at.format("%H:%M")))
}

/// What he hears, speaks and thinks with, as it lies here, two gigabytes in all: the phone takes it along over the Wi-Fi at
/// home, and looks for it in the same places.
pub fn carries(c: &crate::config::JaiConfig) -> Vec<(String, u64)> {
    let models = Path::new(&c.silero_vad_model_path).parent().unwrap_or(Path::new("models"));
    let inside = |folder: PathBuf| -> Vec<PathBuf> { std::fs::read_dir(folder).map(|all| all.flatten().map(|file| file.path()).collect()).unwrap_or_default() };
    // (All that he asks for at a start there, where nothing is on a graphics card: one file short, and he has neither ears nor voice.)
    let there = crate::config::JaiConfig { whisper_gpu: false, ..c.clone() };
    let mut all: Vec<PathBuf> = crate::models::required_files(&there).into_iter().map(|file| file.path).chain([PathBuf::from(&c.whisper_model_path)]).collect();
    // (Of his voice of Sir's own making its colour: the engine that speaks it is too large for a phone.)
    for folder in ["speaker", "private_voice/fp16"] {
        all.extend(inside(models.join(folder)));
    }
    // (With what the sentences he knows mean and which call each of them is, so that the phone need not work it out for minutes.)
    all.extend(["private_voice/profile.json", "jai_meaning.cache", crate::examples::KEPT].map(|file| models.join(file)));
    all.push(Path::new(&c.llm_models_dir).join(crate::runtime::model_file(&c.primary_model)));
    let plain = |path: &Path| path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    all.into_iter().filter(|path| plain(path)).filter_map(|path| Some((path.to_string_lossy().replace('\\', "/"), std::fs::metadata(&path).ok().filter(std::fs::Metadata::is_file)?.len()))).collect()
}

/// Settings without what opens anything: whatever is called a token, a password, a secret or a key.
fn harmless(settings: &mut Value) {
    match settings {
        Value::Object(all) => {
            all.retain(|name, _| !["token", "password", "secret", "api_key", "session"].iter().any(|word| name.contains(word)) && !MINE.contains(&name.as_str()));
            all.values_mut().for_each(harmless);
        }
        Value::Array(all) => all.iter_mut().for_each(harmless),
        _ => {}
    }
}

/// The package: how long the settings are (four bytes), they, and his memory, packed.
pub fn pack(db: &str, mut settings: Value) -> Result<Vec<u8>, String> {
    let copy = std::env::temp_dir().join(format!("jai-phone-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&copy);
    let bytes = (|| -> Result<Vec<u8>, String> {
        let said = |e: rusqlite::Error| e.to_string();
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|from| from.execute("VACUUM INTO ?1", [copy.to_string_lossy()])).map_err(said)?;
        let copied = rusqlite::Connection::open(&copy).map_err(said)?;
        for table in STAYS {
            // (Not every J.A.I. has each of them.)
            let _ = copied.execute(&format!("DELETE FROM {table}"), []);
        }
        let _ = copied.execute("DELETE FROM kit_store WHERE kind IN ('lyrics', 'lyrics_late', 'whatsapp_media', 'iphone_app')", []);
        // (Of his music what Spotify on the phone can play, and where his playlists are there.)
        let _ = copied.execute("DELETE FROM sonora_tracks WHERE path NOT LIKE 'spotify:track:%'", []);
        let _ = copied.execute("INSERT OR REPLACE INTO kit_store (kind, key, value, at) VALUES ('library', 'spotify', ?1, datetime('now'))", [crate::music::along().to_string()]);
        copied.execute_batch("PRAGMA journal_mode = DELETE; VACUUM;").map_err(said)?;
        drop(copied);
        std::fs::read(&copy).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&copy);
    harmless(&mut settings);
    let settings = settings.to_string().into_bytes();
    Ok([&(settings.len() as u32).to_le_bytes()[..], &settings, &miniz_oxide::deflate::compress_to_vec(&bytes?, 6)].concat())
}

/// Puts a package where he starts from: his memory as `db`, and the settings, which he gives back.
pub fn unpack(package: &[u8], db: &Path) -> Result<Value, String> {
    let (long, rest) = package.split_first_chunk::<4>().ok_or("no package")?;
    let (settings, packed) = rest.split_at_checked(u32::from_le_bytes(*long) as usize).ok_or("half a package")?;
    let settings = serde_json::from_slice(settings).map_err(|e| e.to_string())?;
    let memory = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, 400_000_000).map_err(|e| e.to_string())?;
    if !memory.starts_with(b"SQLite format 3\0") {
        return Err("that is no memory of his".into());
    }
    let new = db.with_extension("new");
    std::fs::write(&new, memory).map_err(|e| e.to_string())?;
    // (What was not yet written into the old one belongs to the old one.)
    for beside in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{beside}", db.display()));
    }
    std::fs::rename(&new, db).map_err(|e| e.to_string())?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// While he is asked something, and a moment after it, nothing else of his is to work on the phone; what he only overheard keeps
    /// nobody waiting.
    #[test]
    fn whoever_asks_him_comes_first() {
        let since = || ASKED.1.load(Ordering::Acquire);
        let was = since();
        drop(Wanted(false));
        assert_eq!(since(), was, "overheard");
        ASKED.0.fetch_add(1, Ordering::AcqRel); // (the one above was not begun)
        let (one, two) = (Wanted::begin(), Wanted::begin());
        assert!(ASKED.0.load(Ordering::Acquire) >= 2);
        drop(one);
        assert!(ASKED.0.load(Ordering::Acquire) >= 1 && !at_rest());
        drop(two);
        assert!(since() >= was && !at_rest());
    }

    /// Every name on the lists is a tool's, or nobody is ever told that the PC is missing.
    #[test]
    fn the_lists_name_real_tools() {
        for tool in WORKS_THE_PC.iter().chain(WRITES) {
            assert!(crate::tools::built_in(tool) || crate::kit::is_tool(tool), "{tool} is no tool");
        }
        let needs = |tool: &str, args: Value| needs_the_pc(tool, &args);
        assert!(WRITES.iter().all(|tool| !needs(tool, json!({}))) && needs("window_management", json!({})) && !needs("phone_do", json!({})));
        assert!(needs("open_jai_view", json!({ "view": "disk map" })) && !needs("open_jai_view", json!({ "view": "contacts" })));
    }

    #[test]
    fn the_phone_takes_along_all_that_he_asks_for_at_a_start() {
        let at = |name: &str| format!("target/phone-carries-{}/{name}", std::process::id());
        let c = crate::config::JaiConfig { whisper_model_path: at("ggml-small.bin"), whisper_fallback_model_path: at("ggml-base.bin"), silero_vad_model_path: at("silero_vad.onnx"), kokoro_model_path: at("kokoro-v1.0.onnx"), kokoro_voices_archive_path: at("voices-v1.0.bin"), whisper_gpu: true, ..Default::default() };
        let needs: Vec<String> = crate::models::required_files(&crate::config::JaiConfig { whisper_gpu: false, ..c.clone() }).into_iter().map(|file| file.path.to_string_lossy().replace('\\', "/")).collect();
        for file in &needs {
            std::fs::create_dir_all(Path::new(file).parent().unwrap()).unwrap();
            std::fs::write(file, b"a model").unwrap();
        }
        let along: Vec<String> = carries(&c).into_iter().map(|(path, _)| path).collect();
        let _ = std::fs::remove_dir_all(at(""));
        assert!(needs.len() > 5 && needs.iter().all(|file| along.contains(file)), "{needs:?} of {along:?}");
        assert!(!along.iter().any(|file| file.contains("large")), "what a graphics card hears with stays here");
    }

    #[test]
    fn what_was_last_read_is_kept_and_the_oldest_goes() {
        let day = |d: u32| (format!("2027-01-0{d}"), json!([d]));
        keep("a test", [day(1), day(2)].into_iter(), 3);
        keep("a test", [day(3), day(4)].into_iter(), 3);
        let of = |day: &str| last("a test", 1, |key| key == day).map(|(_, value)| value);
        assert_eq!((of("2027-01-01"), of("2027-01-02"), of("2027-01-04")), (None, Some(json!([2])), Some(json!([4]))));
        assert!(last("a test", 0, |_| true).is_none(), "too old");
        assert!(kept("a test", 1, |_| true).is_none() && as_of().is_none(), "on the PC he reads it anew, or says that he can't");
    }

    #[test]
    fn the_phone_gets_what_he_knows_and_no_key() {
        let folder = std::env::temp_dir().join(format!("jai-self-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (here, there) = (folder.join("here.db"), folder.join("there.db"));
        let _ = std::fs::remove_file(&here);
        let db = rusqlite::Connection::open(&here).unwrap();
        db.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE reminders (text TEXT); INSERT INTO reminders VALUES ('the dentist'); CREATE TABLE vault_secrets (service TEXT, sealed BLOB); INSERT INTO vault_secrets VALUES ('mail', x'010203'); CREATE TABLE kit_store (kind TEXT, key TEXT, value TEXT, at TEXT); INSERT INTO kit_store VALUES ('note', 'a', '1', ''), ('lyrics', 'b', '2', ''); CREATE TABLE sonora_tracks (path TEXT, playlist TEXT); INSERT INTO sonora_tracks VALUES ('spotify:track:ExampleTrackId00000000', 'Gym'), ('/home/max/Music/a.mp3', '');").unwrap();
        let settings = json!({ "interface": { "hud_palette": "mono", "address": "Sir" }, "satellite": { "token": "t0k3n" }, "streamdeck_token": "x", "whatsapp": { "bridge_session": "y", "groups": true }, "preferred_mic": "Yeti" });
        let package = pack(here.to_str().unwrap(), settings).unwrap();
        std::fs::write(format!("{}-wal", there.display()), b"old").unwrap();
        let settings = unpack(&package, &there).unwrap();
        assert_eq!(settings, json!({ "interface": { "hud_palette": "mono", "address": "Sir" }, "whatsapp": { "groups": true } }));
        let got = rusqlite::Connection::open(&there).unwrap();
        let one = |sql: &str| got.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((one("SELECT count(*) FROM reminders"), one("SELECT count(*) FROM vault_secrets"), one("SELECT count(*) FROM kit_store WHERE kind != 'library'")), (1, 0, 1));
        // Of his music what Spotify on the phone can play, and his playlists there; no file of this PC's.
        assert_eq!((one("SELECT count(*) FROM sonora_tracks"), one("SELECT count(*) FROM sonora_tracks WHERE path LIKE 'spotify:%'"), one("SELECT count(*) FROM kit_store WHERE kind = 'library' AND key = 'spotify'")), (1, 1, 1));
        assert_eq!(db.query_row("SELECT count(*) FROM vault_secrets", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "here nothing is gone");
        assert!(unpack(b"", &there).is_err() && unpack(&package[..40], &there).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }
}
