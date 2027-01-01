//! J.A.I. inside Sir's phone (`ios_inside`) and the PC he comes from. What the phone takes along, so that he knows the same
//! there without a line to this PC: a copy of
//! his memory and his settings, for the app alone (`/api/phone/self`, Sir's own key only). What opens something else stays
//! here: the vault, the phones' and accounts' keys, tokens and passwords in the settings. Nor do the lyrics of the songs he
//! has shown go along, which are most of it.
//!
//! What Sir has him write down there (a list, a note, a fact, a date) is kept as the calls it was (`note`), and made here too as
//! soon as the phone is back (`/api/phone/journal`).

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Tables the phone has no use for, or no right to.
const STAYS: [&str; 9] = ["vault_secrets", "sir_phones", "account_keys", "account_log", "remote_nodes", "voice_clips", "research_sources", "research_facts", "whatsapp_messages"];
/// Settings that belong to this PC and not to him.
const MINE: [&str; 9] = ["satellite", "hud_window", "hud_maximized", "preferred_mic", "preferred_speaker", "discord_call_output", "discord_listen_source", "memory_db_path", "llm_runtime_dir"];

/// Tools that work the PC itself. Inside the phone there is none, and he says so instead of claiming a thing done.
const WORKS_THE_PC: &[&str] = &[
    "window_management", "move_window_to_monitor", "tile_windows", "close_application", "close_applications", "is_app_running", "top_processes", "get_system_status", "focus_mode", "inspect_screen_or_selection", "screenshot", "desktop_notes", "clipboard_history",
    "show_app_shortcuts", "thermal_advisor", "screen_time_report", "jaios_setup", "os_system", "pc_setting", "device_batteries", "eject_drive", "processor_share", "larger_mind", "github_installer", "get_remote_pc_status", "control_remote_pc", "manage_remote_node",
    "teleport_content", "beam_to_device", "phone_sound", "workshop", "dev_helper", "find_files", "read_text_file", "create_or_overwrite_file", "edit_file_surgical", "undo_last_file_edit", "search_inside_files", "run_shell_command", "spawn_coding_project",
    "patch_own_source", "smart_folder_cleanup", "undo_last_cleanup", "run_sandbox_calculation_or_script", "diagnose_minecraft_or_server", "light_pen", "screen_recorder", "save_instant_replay", "download_or_extract_media", "printer_link", "esp32_project", "tv",
    "party_guests", "party_lyrics", "room_camera", "game_frames", "games", "target_practice", "control_youtube", "discord_bot", "call_mute", "telephone", "away_mode", "whatsapp_link", "check_whatsapp_messages", "reply_to_last_whatsapp", "send_whatsapp_message",
    "set_auto_responder", "check_unread_emails", "summarize_email", "search_emails", "check_all_communications", "start_background_research",
];
/// Windows of his that show the PC.
const SHOWS_THE_PC: &[&str] = &["disk_map", "network_radar", "clips", "audio_mixer"];
/// Calls that write something of Sir's down: made on the phone without the PC, they are made on the PC later. (What the phone
/// itself keeps, its timers, alarms and reminders, is none of them.)
const WRITES: &[&str] = &["create_or_update_widget", "remove_widget", "notebook", "remember_fact", "delete_memory", "create_calendar_event", "modify_or_delete_calendar_event", "manage_contacts", "manage_workout", "manage_finances_and_goals", "manage_flashcards"];
pub const NO_PC: &str = "That needs your PC, Sir, and it doesn't answer just now.";
/// The calls made without the PC, one a line.
const JOURNAL: &str = "without_the_pc.jsonl";

pub fn works_the_pc(tool: &str) -> bool {
    WORKS_THE_PC.contains(&tool)
}

pub fn shows_the_pc(view: &str) -> bool {
    SHOWS_THE_PC.contains(&view)
}

/// Writes a call down that the PC is to make too.
pub fn note(tool: &str, args: &Value) {
    if WRITES.contains(&tool) {
        let line = json!({ "tool": tool, "args": args, "at": chrono::Local::now().to_rfc3339() });
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(JOURNAL).and_then(|mut file| writeln!(file, "{line}"));
    }
}

/// What the phone noted without this PC, made here too: how much of it went well.
pub async fn caught_up(tools: &crate::tools::ToolContext, journal: &str) -> (usize, usize) {
    let (mut fine, mut all) = (0, 0);
    for call in journal.lines().take(2000).filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let Some(tool) = call["tool"].as_str().filter(|tool| WRITES.contains(tool)) else { continue };
        all += 1;
        fine += usize::from(tools.execute(tool, &call["args"]).await.success);
    }
    (fine, all)
}

/// What he hears, speaks and thinks with, as it lies here, two gigabytes in all: the phone takes it along over the Wi-Fi at
/// home, and looks for it in the same places.
pub fn carries(c: &crate::config::JaiConfig) -> Vec<(String, u64)> {
    let models = Path::new(&c.silero_vad_model_path).parent().unwrap_or(Path::new("models"));
    let inside = |folder: PathBuf| -> Vec<PathBuf> { std::fs::read_dir(folder).map(|all| all.flatten().map(|file| file.path()).collect()).unwrap_or_default() };
    let voices = c.kokoro_voice.split(['+', ',']).map(|part| crate::models::voice_cache_path(models, Path::new(&c.kokoro_voices_archive_path), part.split(':').next().unwrap_or("").trim()));
    let mut all: Vec<PathBuf> = [&c.whisper_model_path, &c.silero_vad_model_path, &c.kokoro_model_path].map(PathBuf::from).into_iter().chain(voices).collect();
    // (His voice of Sir's own making has its parts in two folders.)
    for folder in ["sound", "speaker", "private_voice/fp16"] {
        all.extend(inside(models.join(folder)));
    }
    all.push(models.join("private_voice/profile.json"));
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
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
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

    /// Every name on the lists is a tool's, or nobody is ever told that the PC is missing.
    #[test]
    fn the_lists_name_real_tools() {
        for tool in WORKS_THE_PC.iter().chain(WRITES) {
            assert!(crate::tools::built_in(tool) || crate::kit::is_tool(tool), "{tool} is no tool");
        }
        assert!(WRITES.iter().all(|tool| !works_the_pc(tool)) && works_the_pc("window_management") && !works_the_pc("phone_do"));
    }

    #[test]
    fn the_phone_gets_what_he_knows_and_no_key() {
        let folder = std::env::temp_dir().join(format!("jai-self-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (here, there) = (folder.join("here.db"), folder.join("there.db"));
        let _ = std::fs::remove_file(&here);
        let db = rusqlite::Connection::open(&here).unwrap();
        db.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE reminders (text TEXT); INSERT INTO reminders VALUES ('the dentist'); CREATE TABLE vault_secrets (service TEXT, sealed BLOB); INSERT INTO vault_secrets VALUES ('mail', x'010203'); CREATE TABLE kit_store (kind TEXT, key TEXT, value TEXT, at TEXT); INSERT INTO kit_store VALUES ('note', 'a', '1', ''), ('lyrics', 'b', '2', '');").unwrap();
        let settings = json!({ "interface": { "hud_palette": "mono", "address": "Sir" }, "satellite": { "token": "t0k3n" }, "streamdeck_token": "x", "whatsapp": { "bridge_session": "y", "groups": true }, "preferred_mic": "Yeti" });
        let package = pack(here.to_str().unwrap(), settings).unwrap();
        std::fs::write(format!("{}-wal", there.display()), b"old").unwrap();
        let settings = unpack(&package, &there).unwrap();
        assert_eq!(settings, json!({ "interface": { "hud_palette": "mono", "address": "Sir" }, "whatsapp": { "groups": true } }));
        let got = rusqlite::Connection::open(&there).unwrap();
        let one = |sql: &str| got.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((one("SELECT count(*) FROM reminders"), one("SELECT count(*) FROM vault_secrets"), one("SELECT count(*) FROM kit_store")), (1, 0, 1));
        assert_eq!(db.query_row("SELECT count(*) FROM vault_secrets", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "here nothing is gone");
        assert!(unpack(b"", &there).is_err() && unpack(&package[..40], &there).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }
}
