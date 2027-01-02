//! Tool registry: JSON schemas for Ollama native tool calling + one dispatcher used by the LLM,
//! the instant-command fast path and the UI.

use crate::config::ConfigStore;
use crate::file_ops::{self, EditOutcome};
use crate::focus::{self, FocusTracker, OwnThing};
use crate::lifecycle::{self, Restart};
use crate::media::{self, MediaAction};
use crate::memory::{DeleteOutcome, MemoryManager};
use crate::modality::{ModalityStore, VoiceResponseMode};
use crate::protocols::{Protocol, ProtocolStore};
use crate::reminders::ReminderStore;
use crate::skills::{JaiSkill, SkillManager, SkillParameter};
use crate::telemetry::SystemMonitor;
use crate::widgets::WidgetEngine;
use crate::winctl::{self, WindowAction, WindowTarget};
use crate::music::MusicEngine;
use crate::pim::{self, Pim};
use crate::{
    apps, calc, clipboard, diagnostics, gui, interface, memory, modality, monitors, music, protocols, reminders, screen, self_improve, shell,
    sites, websearch, widgets,
};
use std::path::PathBuf;
use std::time::Duration;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tracing::{info, warn};

#[derive(Debug, Serialize)]
pub struct CapabilityCategory {
    pub name: &'static str,
    pub summary: &'static str,
    pub tools: &'static [&'static str],
}

/// Human-readable capability taxonomy. The help response joins this with the live tool
/// schemas, saved skills, protocols and voice macros so no installed tool is omitted.
pub const JAI_CAPABILITY_MANIFEST: &[CapabilityCategory] = &[
    CapabilityCategory { name: "Music and welcome", summary: "YouTube playback in the browser, choosing open videos before recommendations. Bedtime, calls, quiet and returning to a paused track. Sonora/Spotify player selection; a stop read off what is going on: his own doings, the players or both (\"that's enough\", \"stop what you're doing\", \"stop everything\"); named playlists, songs and tracks within playlists; a mood or a genre, from Sir's own playlists first ('Play something calm', 'Some jazz'); local-library indexing; playback, skip, volume and now playing. Say 'Play JaysRock', 'Play Back in Black in JaysRock', or 'Wake up, Daddy's home'. Playback depends on available local files, installed players and streaming access. Rain, the sea and white, pink or brown noise he makes himself ('Play rain sounds'), and his own beeps: a metronome ('Give me a metronome at 120'), Morse code both ways ('Say SOS in Morse') and a workout's rounds ('Eight rounds of 20 seconds on and 10 seconds off'). Party lyrics: the song's words over a whole monitor, each as it is sung, in 87 styles (take turns or keep one), with words that act out what they say, in the colours of the song's cover, with your playlist when nothing plays ('Party lyrics', 'Party lyrics in the Torque style', 'Move the party lyrics to my third monitor'), moved by hand where they come early or late ('The lyrics are too late', 'Show the lyrics timing'). Fairy and Back in Black keep their own shows throughout. Save the whole show with music to Downloads ('Export me this song', 'How far is the export?', 'Cancel the export'). He sings himself, in his own voice to a tune he composes ('Sing me a song', 'Sing a birthday song for Max', 'Sing a song about my cat', 'Sing these words: the bus is late again', 'Sing it faster'). A quiz with Sir's own songs: he plays a few seconds of one and Sir says what it is ('Song quiz', 'Guess the song with my playlist Rock'). What Sir listened to, kept on this PC: the last song, yesterday's, the most played ('What was the last song?', 'Play my most played songs'), songs like the one that plays ('Play something like this') and songs never to be heard again ('Never play this song again').", tools: &["control_music", crate::music_memory::TOOL, "media_and_volume_control", crate::stop_activity::TOOL, crate::focus_sounds::TOOL, crate::tones::TOOL, crate::song_quiz::TOOL, crate::sing::TOOL, crate::party_lyrics::TOOL, crate::youtube::TOOL, crate::situations::TOOL] },
    CapabilityCategory { name: "Windows, monitors and desktop", summary: "Launch, restart ('Restart Discord', 'Reopen the last program I closed') and close applications, or all of them at once but the ones named or a few at random (\"close everything except Discord\", \"clear my screen\", \"… including the background tasks\"); focus, resize, snap to a side or into a corner ('Put Discord in the top right corner'), maximize and move real windows between monitors; inspect the screen or selected text; clipboard and system telemetry; \"tell me when\" watches (a download finishing, an app closing or starting, a website coming back); J.A.I.OS beside Windows (\"is my PC ready for J.A.I.OS?\", \"make room for J.A.I.OS\", \"make a J.A.I.OS stick\"); notes in light on the desktop that stay until they are done (\"Put a note on my screen: call mom at 5\", \"Done with the mom note\"); screenshots of a monitor, the window or everything (\"Take a screenshot of this window\").", tools: &[crate::desktop_notes::TOOL, crate::screenshot::TOOL, "jaios_setup", "open_application", "close_application", crate::close_apps::TOOL, "window_management", "move_window_to_monitor", "inspect_screen_or_selection", "clipboard", "get_system_status", "top_processes", "network_status", "get_current_datetime", "focus_mode", "is_app_running", "watch_and_tell"] },
    CapabilityCategory { name: "Calendar, school and study", summary: "Apple/iCloud CalDAV and local calendar reads, creation, edits, conflicts and offline synchronization; WebUntis classes and cancellations, one question at a time ('When does school start tomorrow?', 'What do I have next?', 'When is my next exam?'); itslearning tasks and materials; signing in to all of them, or to any website, at its own page ('Log into Google', 'Log into example.com', 'Fix my connections'); deadline syncing, watchers, briefings and oral exam practice. 'Plan my day' lays today's events, lessons, reminders and due flashcards out with proposed blocks in the free gaps, and 'accept the plan' turns the blocks into reminders. What presses most, with a hand for it ('What should I do next?', 'Anything important?'). 'Quiz me on the 7 times table' and 'Ten mental maths questions' are a drill said aloud: he asks, Sir says the number, and the score comes at the end.", tools: &["get_calendar_schedule", "create_calendar_event", "modify_or_delete_calendar_event", "check_school_schedule", "check_course_updates", "sync_study_materials_and_deadlines", "manage_schedule_watcher", "configure_productivity_service", "run_executive_briefing", "start_oral_exam_session", "answer_oral_exam", "set_smart_morning_alarm", crate::day_plan::TOOL, crate::drill::TOOL] },
    CapabilityCategory { name: "Workout coach", summary: "Count squats, push-ups and the like aloud through the webcam ('Count my squats'). Detect calendar workout entries such as Arme, record sets/reps/weights, estimate one-repetition personal records, display strength progression and share persistent rest timers between desktop and phone.", tools: &["manage_workout"] },
    CapabilityCategory { name: "Worldwide phone and remote PC", summary: "Token-protected mobile satellite with local and public HTTPS pairing URLs and QR codes; live CPU/GPU/process telemetry; remote locking, sleep, protocol execution and configured Wake-on-LAN. Internet access requires an active tunnel; waking a sleeping host requires another reachable device or relay. His own windows on Sir's phone or iPad, drawn for its screen and worked by his fingers ('Show me the Earth on my phone', 'Put the disk map on my iPad'), and the PC's sound there ('Let me listen to the music on my phone'). A photo shown to him in the app with a question about it, or the picture you copied here ('What is this?', 'Translate it', 'What's in the picture I copied?'). The J.A.I. iPhone app (paired by its SCAN CODE key from any code of the pairing window): his voice rendered by the PC, and orders on the phone itself ('Call Max on my phone', 'Turn on my phone's flashlight', 'Set an alarm for seven on my phone', 'How much battery does my phone have', 'Find my phone'); phone settings iOS keeps from apps through Sir's Shortcuts ('Turn off Wi-Fi on my phone', 'Set my phone's volume to 40'); its PC key is a remote for this PC (music, volume, lock, sleep, apps, protocols); spoken into the app, the same orders act on the phone.", tools: &["get_remote_pc_status", "control_remote_pc", "manage_remote_node", "manage_location_settings", "beam_to_device", "scan_with_phone", "teleport_content", crate::phone_windows::TOOL, crate::phone_sound::TOOL, crate::shown_picture::TOOL, crate::phone_link::DO, crate::phone_link::STATUS] },
    CapabilityCategory { name: "Communication and contacts", summary: "An interpreter between two people who speak different languages ('Be my interpreter for Spanish', 'Interpret between German and Italian', 'Stop interpreting'). Configured email and WhatsApp inboxes, summaries, search, contacts, explicit messages/replies, unified inbox and auto-responder controls; his own link to Sir's WhatsApp ('Log into WhatsApp', then: 'Write mom that I'll be late', 'Read mom's message', 'What should I answer Tim?', 'Whenever mom messages me, read it out', 'Tim is saved as Mustermann Mobile'), the pictures and documents people send ('Show me the picture mom sent', 'Read me the document Max sent', 'Send mom the last screenshot', 'Send Max my last clip', 'Clip that and send it to Max'); JAI's own Discord account (Sir's DMs are orders, friends get answers, he joins voice calls as himself, posts, reads and summarises); Away Mode (answering machine, alerts to Sir's phone, welcome-back digest); Sir muted or deafened in one call while J.A.I. still hears him, in Discord by its own buttons ('Mute me in Discord', 'Deafen me in Discord', 'Unmute me'), leaving a Discord call ('Hang up') and who is in it ('Who's in my Discord call?'), one friend in it louder, quieter or silent ('Make Max louder', 'Mute Max in Discord'), a word said into it ('Wish everyone in the call a happy new year'); his own telephone on Sir's router: he rings Sir's phone ('Call me', 'Call me when my alarm goes off', 'Call me when the download is done'), can be called himself, and calls others after a yes ('Call Max and tell him I'm late'); his contact card as a code for Sir's phone ('Save yourself in my phone').", tools: &[crate::interpreter::TOOL, crate::telephone::TOOL, crate::call_mode::TOOL, "check_unread_emails", "summarize_email", "search_emails", "send_whatsapp_message", "check_whatsapp_messages", "reply_to_last_whatsapp", "whatsapp_link", crate::whatsapp_media::TOOL, "manage_contacts", "check_all_communications", "set_auto_responder", "discord_bot", "away_mode"] },
    CapabilityCategory { name: "Stark protocols, macros and reminders", summary: "Create and run saved app/music/window protocols, capture workspaces, teach multi-step voice macros, ask for the one thing an order lacks ('Set a timer', and then 'Ten minutes'), set reminders and timers (also recurring ones: 'Every weekday at 7 remind me to take my vitamins', 'What are my recurring reminders?', 'Cancel the Monday reminder'), keep habit streaks ('Log that I worked out', 'Show my streaks'), select spoken/text response modes and how he listens (his name only, when spoken to, hands-free), control the assistant lifecycle, take back the last change of his own ('Undo that'), tell what he just did and what is new in this build.", tools: &["manage_stark_protocol", "manage_voice_macro", "reminders", "set_response_modality", "set_listening_mode", "control_jai_lifecycle", "shutdown_jai", "undo_last_action", "recent_actions", "whats_new", "whats_open", "timer_left", crate::missing::TOOL, crate::habits::TOOL] },
    CapabilityCategory { name: "Memory and learned skills", summary: "Remember where you parked ('Remember where I parked', 'Where did I park?'), who owes whom money ('Max owes me 20 euros', 'Who owes me money?'), track items lent and borrowed, store and recall facts, search conversation history, keep voice memos with their words ('Record a memo'), a voice journal of three evening questions kept by date ('Let's do my journal', 'What did I do last Tuesday?', 'How was my week?'), manage persistent skills and execute installed skill tools.", tools: &[crate::parked::TOOL, crate::debts::TOOL, "remember_fact", "recall_memories", "delete_memory", "search_conversation", "create_skill", "execute_skill", "create_persistent_skill", "run_custom_skill", "list_skills", "delete_skill", crate::voice_memos::TOOL, crate::journal::TOOL, crate::loans::TOOL] },
    CapabilityCategory { name: "Web, research and locations", summary: "Cooking along, step by step, from a recipe of the web ('Let's cook pancakes', 'Next step', 'How much flour?'), whether the northern lights can be seen ('Are there northern lights tonight?'), a round for the motorcycle ('Plan me a ride of two hours'), the air and the pollen ('How\'s the air quality?'). Web search and page reading, connected websites, background research, location-aware weather, nearby places, routes and commute checks, network diagnosis, price watches and what the markets say ('What's the bitcoin price?', 'How's the DAX doing?'), websites in a private window ('Open youtube.com in a private window'), and a reading list ('Save this page for later', 'What did I save?', 'Open the first one'). What is said in a YouTube video ('What is this video about?', 'What does he say about batteries in this video?'). This day in history ('What happened on this day?', 'Who was born on this day?').", tools: &["web_search", "read_webpage", "open_website", "query_connected_website", "start_background_research", "get_precise_location_weather", "find_nearby_places_or_route", "check_ride_and_commute_status", "diagnose_network_and_ping", "manage_price_sniper", crate::video_words::TOOL, crate::this_day::TOOL, crate::cooking::TOOL, crate::northern_lights::TOOL, crate::ride_planner::TOOL, crate::air::TOOL, crate::prices::TOOL, crate::read_later::TOOL] },
    CapabilityCategory { name: "Files, code and automation", summary: "His workshop, where a coding model works on what no tool does, step by step and asking before every change ('Code me a pomodoro timer in Rust', 'Fix the failing test in my project', 'Plan only: a todo app', 'How far are you?', 'Stop the job'; on the graphics card while no game runs; an order no tool does is offered to it first; 'Give me the file' puts what it coded on your desktop, new apps go in JAI-Projects). Locate/read/write/edit files, undo edits, search source contents, run commands, generate projects, inspect source, apply self-improvements and perform reversible folder cleanup; a private index of the words inside your documents ('Where did I write about the tax return?'), and questions to a document answered with its page ('What does this PDF say about the deadline?'). For developers: a standup of his commits across his repositories ('What did I commit today?'), git on the open project ('Pull', 'Stash my changes', 'Switch to branch fix-login', 'What changed since yesterday?', 'Push', asked first and never forced), containers and ports ('Which containers are running?', 'Restart the postgres container', 'Is port 5432 open?') and release and feed watching ('Tell me when ripgrep ships a new release', 'What are you watching?', 'Stop watching ripgrep').", tools: &[crate::workshop::TOOL, crate::docs::TOOL, crate::kit_dev::TOOL, crate::feeds::TOOL, "find_files", "read_text_file", "create_or_overwrite_file", "edit_file_surgical", "undo_last_file_edit", "search_inside_files", "run_shell_command", "spawn_coding_project", "patch_own_source", "smart_folder_cleanup", "undo_last_cleanup", "run_sandbox_calculation_or_script", "diagnose_minecraft_or_server"] },
    CapabilityCategory { name: "Visual tools, media and analysis", summary: "Drawing with light over whatever the screen shows, by hand or mouse ('Let me draw on my screen', 'Draw in red', 'Keep the drawing'); a QR code read off the screen or held up to the webcam ('Scan this QR code'); a film of a screen or a window with the PC's sound ('Record my screen', 'Record this window with my microphone'); widgets for the desktop and the TV out of whatever Sir describes, changed by word or by hand in the widget studio ('Make a widget with my next lesson, the weather and a graph of my CPU', 'Make it prettier', 'Make the PC widget blue', 'Open the widget studio'); native windows, a self-configuring HUD (themes, two cores, a resizable orb, text and window size) and live real-file project graph, interactive simulations, calculation, code/idea analysis, supported media extraction, instant replay and local finance/goal tracking.", tools: &[crate::light_pen::TOOL, crate::qr_read::TOOL, crate::screen_recorder::TOOL, crate::tiles::TOOL, "create_or_update_widget", "remove_widget", "spawn_native_window", "close_native_window", "customize_hud_and_windows", "configure_interface", "control_jai_interface", "launch_interactive_simulation", "adjust_simulation", "calculate", "stress_test_idea_or_code", "download_or_extract_media", "save_instant_replay", "manage_finances_and_goals", "list_jai_features"] },
    CapabilityCategory { name: "3D printing and electronics", summary: "Check a part, plan a print, track spools and make a tray. How far the printer on the home network is ('How's the print going?'), and holding or stopping it. Wire an ESP32, build a sketch, review uploads and graph readings over USB.", tools: &[crate::printing::TOOL, crate::printer_link::TOOL, crate::esp32::TOOL] },
    CapabilityCategory { name: "Smart home", summary: "Control chosen Shelly, WLED and Home Assistant devices over the local network. Talk from Sir's Samsung TV and work it like its remote ('Talk from the TV', 'Come back to the PC', 'Turn the TV off', 'Set the TV to 15', 'Open YouTube on the TV', 'Switch to ZDF'). Show this PC there: its screen, one window, its music, pictures, a timer or the countdown to New Year, whose last seconds he counts aloud ('Show my screen on the TV', 'Play my music on the TV', 'Count down to New Year on the TV'), play a video there ('Play Thunderstruck on the TV') and say something to whoever is downstairs ('Say on the TV that dinner is ready'). Let guests at a party wish for songs, write on the TV and send pictures from their phones ('Let my guests in', 'Who wished for this song?'). Keep widgets standing on the TV beside him and on the PC's desktop: a clock, the weather, the day, the music, timers, the PC's load, and any other he builds from what answers it ('Put the weather on the TV and my screen', 'Make a widget that shows the bitcoin price', 'What widgets are there?'). Watch through the webcam and a Tapo camera all the time without a window, until told to stop ('Start watching', 'Don't observe me anymore'). Count fingers and name what is held up ('How many fingers am I holding up?', 'What do I have in my hand?'). Tell what Sir is doing, who is there and how long he was away ('What am I doing?', 'Was anyone in my room?'). Steer the PC by hand: pointer, clicks, scrolling, carrying and sizing windows ('Turn on gestures', 'What gestures do you know?'), with gestures Sir can change and add ('Edit my gestures', 'When I make a fist, open Spotify', 'Let me show you a new gesture'). Learn faces ('Remember my face'). Share the camera with Discord ('Share my camera with Discord'). Highlight and track objects, and remember where they were seen ('Show me where my mouse is', 'Where did you last see my phone?').", tools: &[crate::smart_home::TOOL, crate::tv::TOOL, crate::party_guests::TOOL, crate::room_camera::TOOL] },
    CapabilityCategory { name: "Games", summary: "Guess a place from above ('Let's play guess the place'). A guessing game about animals, both ways ('Guess my animal', 'Think of an animal', 'Let's play twenty questions'). The game Sir plays and one against J.A.I.: its frame rate, what slows it down and how it ran ('How are my frames?', 'Why is my game lagging?', 'How did my game run?'), whether a game runs on Linux ('Does Elden Ring run on Linux?'), and chess on a board of its own, against eleven opponents with their Elo or a friend, by voice or by hand, with every move judged afterwards ('Let's play chess', 'Play chess against a 1200', 'Knight to f3', 'Review the game', 'Give me a chess puzzle'), and target practice: targets to shoot with a pinch of the hand or the mouse, which teaches J.A.I. where that finger points ('Start target practice', 'What's my best score at target practice?'). For an evening with friends: truth or dare, never have I ever, would you rather, who is picked, and a quiz on the TV that guests answer on their phones ('Truth or dare', 'Never have I ever', 'Would you rather', 'Pick one of us: Max, Anna or Tom', 'Let's do a quiz').", tools: &[crate::animal_game::TOOL, crate::place_game::TOOL, crate::frames::TOOL, "games", crate::chess::TOOL, crate::target_practice::TOOL] },
    CapabilityCategory { name: "Workbench", summary: "Compare unit prices and plan tasks to finish together. Spaced-repetition flashcards, the maths/physics/chemistry formula sheet, molar masses and mole conversion, keyboard-shortcut sheets for the program in front, screen time with a break coach, break reminders said aloud and daily time limits for apps, routines learned from what Sir asks for, an hour of temperatures with a fan-curve verdict, clipboard history (in memory only), tiling program windows on a monitor and predictive command completion in the console; everyday helpers with no model ('Flip a coin', 'Roll a d20', 'Choose between pizza and pasta', 'What day is 100 days from now?', '255 in hex', '2026 in Roman numerals', 'Subnet for 192.168.1.0/24', 'Base64 encode my clipboard', 'Make me a strong password', 'Split 84 euros between 3 with 10 percent tip', 'When is golden hour?', 'Moon phase tonight', 'When should I go to bed if I have to get up at 6:30?'); jokes, riddles and facts from a hand-picked list ('Tell me a joke', 'Give me a riddle', 'Tell me a fun fact').", tools: &[crate::kit_quick::TOOL, crate::light_talk::TOOL, crate::unit_price::TOOL, crate::foods::TOOL, crate::finish_together::TOOL, "manage_flashcards", "lookup_formula", "chemistry_helper", "show_app_shortcuts", "screen_time_report", "suggest_routine", "thermal_advisor", "clipboard_history", "tile_windows", "suggest_commands"] },
    CapabilityCategory { name: "System", summary: "Words large on the screen, or an alert in red, until it is dismissed ('Show an alert that says dinner is ready', 'Put happy birthday on the screen'). How much battery the mouse, the keyboard, a headset or a controller has left ('Does anything need charging?'). Where he is heard while the wireless headset is switched off or lies on the table: from the monitors' speakers, until you wear it again ('I can't hear you', 'Speak over my monitors when my headset is off'). A USB stick let go before it is pulled out ('Eject my USB stick'). A larger language model that answers from the graphics card while no game runs ('Use the larger language model'). More of the processor for the program that needs it ('Give my browser more processing power', 'Prioritise Minecraft', 'Back to normal'). Desktop settings by their words, changed at once and taken back with 'undo that' ('Move my taskbar to the top', 'Make my terminal font 14', 'Turn on night light', 'Turn on do not disturb', 'Show file extensions', 'Make my mouse faster', 'Turn off mouse acceleration', 'Move the notifications to the top right'), and how a switch stands ('Is night mode on?', 'Are the subtitles on?', 'Is Bluetooth on?'). On J.A.I.OS, through his root core: install and remove packages (pacman; the AUR only after asking), update the system with a snapshot first, tell once a day what updates wait, take the last update back or go back to a snapshot, finish Secure Boot, run a command as root. What cannot be taken back is asked aloud first. Programs from GitHub: he finds the project by its address, its name or on the screen, works out how it is installed and shows every step and the download in a window ('Install that on my screen', 'Install LocalSend', 'Install https://github.com/owner/project', 'How far is the installation?', 'Stop the installation', 'What have you installed?', 'Uninstall LocalSend').", tools: &[crate::pc_settings::TOOL, crate::states::TOOL, crate::batteries::TOOL, crate::headset::TOOL, crate::eject::TOOL, crate::processor_share::TOOL, crate::larger_mind::TOOL, crate::os_orders::TOOL, crate::github_install::TOOL, crate::how_i_work::TOOL, crate::big_words::TOOL] },
];

/// A tool as one line for the language model, which never reads the schemas themselves
/// (`examples`): its name, its arguments (one with a fixed set of values lists them, `?` marks
/// one that may be left out) and the first sentence of what it does.
pub fn signature(def: &Value) -> String {
    let f = &def["function"];
    let required: Vec<&str> = f["parameters"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let args: Vec<String> = f["parameters"]["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, p)| {
            let optional = if required.contains(&name.as_str()) { "" } else { "?" };
            match p["enum"].as_array() {
                Some(values) => format!("{name}{optional}: {}", values.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("|")),
                None => format!("{name}{optional}"),
            }
        })
        .collect();
    let does = f["description"].as_str().unwrap_or("");
    let does = does.split_once(". ").map_or(does, |(first, _)| first);
    format!("{}({}) -- {}", f["name"].as_str().unwrap_or(""), args.join(", "), does.chars().take(160).collect::<String>())
}

fn capability_tool_definition() -> Value {
    json!({"type":"function","function":{
        "name":"list_jai_features",
        "description":"Report actual JAI capabilities, registered tools, saved protocols, voice macros and installed skills. Use this for 'What can you do?', feature lists and capability questions such as 'Can you play a specific playlist?' without executing those actions.",
        "parameters":{"type":"object","properties":{"topic":{"type":"string","description":"Optional capability topic, for example music, calendar, phone or workout"}},"required":[]}
    }})
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolOutcome {
    pub tool: String,
    pub args: Value,
    pub output: String,
    pub success: bool,
    pub duration_ms: u64,
    #[serde(skip)]
    pub memories_changed: bool,
    #[serde(skip)]
    pub skills_changed: bool,
    /// Sir told JAI to quit; the app exits once the reply has been spoken.
    #[serde(skip)]
    pub shutdown_requested: bool,
    /// The voice response mode changed (the rest of the turn follows the new one).
    #[serde(skip)]
    pub modality_changed: bool,
    /// Sleep mode or the voice mute changed.
    #[serde(skip)]
    pub state_changed: bool,
}

tokio::task_local! {
    /// Inside a call an account was allowed: what it does in turn is allowed with it.
    static VOUCHED: ();
}

#[derive(Clone)]
pub struct ToolContext {
    pub memory: MemoryManager,
    pub skills: SkillManager,
    pub monitor: SystemMonitor,
    /// JAI's own voice loudness (0-200 %), separate from the system volume.
    pub voice_volume: Arc<AtomicU8>,
    /// Live settings; `configure_interface` restyles the HUD through them.
    pub config: ConfigStore,
    /// When JAI answers out loud.
    pub modality: ModalityStore,
    /// Dynamic widgets and extra native windows.
    pub widgets: WidgetEngine,
    pub reminders: ReminderStore,
    pub protocols: ProtocolStore,
    /// JAI's speaking rate (f32 bits, 0.5-2.0), applied live by the TTS.
    pub voice_speed: Arc<AtomicU32>,
    /// What "it", "that", "full screen" and "close it" refer to.
    pub focus: FocusTracker,
    /// Playlists, songs and the media session.
    pub music: MusicEngine,
    /// The personal manager: e-mail, calendar, WebUntis, itslearning, web connectors, watchers.
    pub pim: Pim,
    pub workout: crate::workout_coach::WorkoutCoach,
    /// Context graph, contacts, WhatsApp, inbox, macros, hivemind, location and the Simulation Lab.
    pub stark: crate::stark::StarkSystems,
    /// Whose turn these tools serve: Sir (everything on his main PC), his order from there, or an
    /// account (what Sir allowed it).
    pub caller: crate::accounts::Caller,
}

/// Only built-in names are fixed. Learned skills can change between calls.
pub(crate) fn built_in(name: &str) -> bool {
    static NAMES: std::sync::LazyLock<std::collections::HashSet<String>> = std::sync::LazyLock::new(|| {
        definitions_with(Vec::new()).iter().filter_map(|d| d["function"]["name"].as_str().map(String::from)).collect()
    });
    NAMES.contains(name)
}

/// Whether a tool of his takes an action, and so means it: any other one ignores it.
fn takes_action(name: &str) -> bool {
    static NAMES: std::sync::LazyLock<std::collections::HashSet<String>> = std::sync::LazyLock::new(|| {
        let acts = |d: &&Value| d["function"]["parameters"]["properties"].get("action").is_some();
        definitions_with(Vec::new()).iter().filter(acts).filter_map(|d| d["function"]["name"].as_str().map(String::from)).collect()
    });
    NAMES.contains(name) || crate::kit::is_tool(name)
}

/// The tool of his that a name a model wrote means ("shell": `run_shell_command`).
pub(crate) fn meant(name: &str) -> String {
    static NAMES: std::sync::LazyLock<Vec<String>> =
        std::sync::LazyLock::new(|| definitions_with(Vec::new()).iter().filter_map(|d| d["function"]["name"].as_str().map(String::from)).collect());
    canonical_tool_name(name, &NAMES).unwrap_or_else(|| name.to_string())
}

/// Names small models invent for real tools ("open_app", "search_web", "set_timer" …).
pub(crate) fn canonical_tool_name(name: &str, known: &[String]) -> Option<String> {
    let n = name.trim().to_lowercase().replace(['-', ' ', '.'], "_");
    if known.contains(&n) {
        return Some(n);
    }
    let alias = match n.as_str() {
        "open_app" | "launch_app" | "launch_application" | "start_application" | "open" | "launch" | "start_app" | "run_app" => "open_application",
        "close_app" | "kill_app" | "kill_application" | "quit_application" | "close" | "terminate_application" => "close_application",
        "close_apps" | "close_all_apps" | "close_all_applications" | "close_programs" | "close_all_programs" => crate::close_apps::TOOL,
        "stop_jai_activity" | "stop_everything" | "stop_all" | "stop_activities" => crate::stop_activity::TOOL,
        "search" | "search_web" | "websearch" | "google" | "internet_search" | "web" => "web_search",
        "read_url" | "fetch_url" | "fetch_webpage" | "read_page" | "get_webpage" => "read_webpage",
        "open_url" | "open_site" | "open_web" | "browse" | "browse_to" | "navigate" | "go_to_website" | "open_channel" | "open_profile"
        | "youtube_search" | "search_youtube" | "site_search" | "website" => "open_website",
        "read_file" | "open_text_file" | "view_file" | "cat" | "show_file" => "read_text_file",
        "write_file" | "create_file" | "save_file" | "overwrite_file" | "new_file" => "create_or_overwrite_file",
        "edit_file" | "modify_file" | "patch_file" | "replace_in_file" | "change_file" | "edit_code" => "edit_file_surgical",
        "undo_edit" | "revert_file" | "undo_file_edit" | "undo" | "restore_file" => "undo_last_file_edit",
        "grep" | "search_in_files" | "find_in_files" | "search_file_contents" | "search_code" | "grep_files" => "search_inside_files",
        "fullscreen" | "maximize_window" | "minimize_window" | "window" | "snap_window" => "window_management",
        "customize_hud" | "customize_window" | "style_window" | "restyle_window" | "theme_window" => "customize_hud_and_windows",
        "control_interface" | "interface_layout"
        | "control_ui" | "ui_layout" | "orb_size" | "set_orb_size" | "control_jai_ui" => "control_jai_interface",
        "orb_mode" | "pure_orb_mode" | "orb_only" | "set_orb_mode" | "toggle_orb_mode" => "control_orb_mode",
        "mixer" | "audio_mixer" | "volume_mixer" | "app_volume" | "set_app_volume" | "mute_app" => "control_audio_mixer",
        "listening_mode" | "hands_free" | "wake_word_mode" | "set_wake_word" | "handsfree_mode" => "set_listening_mode",
        "shutdown" | "quit" | "exit" | "exit_jai" | "quit_jai" | "shutdown_self" | "close_jai" | "stop_jai" => "shutdown_jai",
        "remember" | "save_memory" | "store_memory" | "save_fact" | "add_memory" | "memorize" => "remember_fact",
        "recall" | "search_memory" | "get_memories" | "memory_search" => "recall_memories",
        "create_widget" | "add_widget" | "update_widget" | "widget" | "make_widget" => "create_or_update_widget",
        "delete_widget" | "remove_widgets" => "remove_widget",
        "open_window" | "new_window" | "create_window" | "spawn_window" | "show_window" => "spawn_native_window",
        "close_window" | "close_jai_window" => "close_native_window",
        "set_reminder" | "remind" | "remind_me" | "create_reminder" | "add_reminder" | "list_reminders" | "cancel_reminder" => "reminders",
        "set_timer" | "timer" | "start_timer" => "create_or_update_widget",
        "calculator" | "calc" | "math" | "compute" | "convert" | "convert_units" | "unit_conversion" => "calculate",
        "briefing" | "morning_briefing" | "daily_brief" | "status_report" | "daily_briefing" | "executive_briefing" | "stark_briefing" | "day_briefing" => {
            "run_executive_briefing"
        }
        "check_email" | "check_emails" | "read_email" | "read_emails" | "emails" | "inbox" | "check_inbox" | "unread_emails" | "get_emails" => "check_unread_emails",
        "email_summary" | "summarise_email" | "read_mail" => "summarize_email",
        "find_email" | "find_emails" | "search_mail" | "search_inbox" => "search_emails",
        "calendar" | "get_calendar" | "schedule" | "get_schedule" | "calendar_events" | "my_calendar" | "agenda" => "get_calendar_schedule",
        "add_event" | "create_event" | "add_calendar_event" | "schedule_event" | "new_event" | "add_appointment" => "create_calendar_event",
        "delete_event" | "move_event" | "reschedule_event" | "update_event" | "cancel_event" | "edit_event" | "delete_calendar_event" => {
            "modify_or_delete_calendar_event"
        }
        "timetable" | "school_schedule" | "webuntis" | "stundenplan" | "check_timetable" | "school_timetable" | "get_timetable" => "check_school_schedule",
        "itslearning" | "course_updates" | "check_courses" | "lms" | "get_course_updates" => "check_course_updates",
        "query_website" | "connected_website" | "web_connector" | "check_website" | "read_connected_site" => "query_connected_website",
        "study_sync" | "sync_deadlines" | "organize_study_files" | "summarize_worksheet" | "study_assistant" | "sync_study_materials" => {
            "sync_study_materials_and_deadlines"
        }
        "watch_schedule" | "schedule_watcher" | "change_notifier" | "watcher" | "watch_service" => "manage_schedule_watcher",
        "productivity_settings" | "integrations" | "configure_service" | "integration_settings" | "productivity_hub" => "configure_productivity_service",
        "run_protocol" | "engage_protocol" | "create_protocol" | "protocol" | "protocols" | "stark_protocol" | "execute_protocol" | "save_workspace"
        | "capture_workspace" => "manage_stark_protocol",
        "focus" | "start_focus" | "focus_session" => "focus_mode",
        "get_clipboard" | "read_clipboard" | "copy" | "copy_to_clipboard" | "set_clipboard" => "clipboard",
        "screen" | "ocr" | "read_window" | "screenshot_text" | "look_at_screen" | "read_screen" | "inspect_screen" | "read_selection" | "vision"
        | "screen_vision" => "inspect_screen_or_selection",
        "play_music" | "music" | "play_song" | "play_playlist" | "spotify" | "play" | "music_control" | "pause_music" | "now_playing" => "control_music",
        "move_window" | "move_to_monitor" | "move_app_to_monitor" | "monitor_move" | "move_to_screen" => "move_window_to_monitor",
        "find_file" | "search_files" | "locate_file" | "file_search" | "open_file" => "find_files",
        "conversation_history" | "search_history" | "recall_conversation" => "search_conversation",
        "network" | "ping" | "internet_status" | "check_internet" | "ip_address" => "network_status",
        "processes" | "list_processes" | "task_manager" | "system_processes" => "top_processes",
        "volume" | "set_volume" | "media" | "media_control" => "media_and_volume_control",
        "system_status" | "status" | "system_info" | "telemetry" => "get_system_status",
        "shell" | "run_command" | "powershell" | "bash" | "terminal" | "execute_command" => "run_shell_command",
        "lifecycle" | "restart" | "sleep" | "mute" => "control_jai_lifecycle",
        "set_mode" | "response_mode" | "modality" | "set_modality" => "set_response_modality",
        "whatsapp" | "send_whatsapp" | "whatsapp_message" | "send_message" | "message" | "text_message" | "send_text" => "send_whatsapp_message",
        "read_whatsapp" | "whatsapp_messages" | "check_whatsapp" | "get_whatsapp" | "whatsapp_inbox" => "check_whatsapp_messages",
        "reply_whatsapp" | "reply" | "reply_to_message" | "whatsapp_reply" => "reply_to_last_whatsapp",
        "contacts" | "add_contact" | "save_contact" | "contact" | "find_contact" => "manage_contacts",
        "check_messages" | "all_messages" | "omni_inbox" | "check_communications" | "messages" => "check_all_communications",
        "auto_reply" | "autoresponder" | "auto_responder" | "away_message" | "do_not_disturb" => "set_auto_responder",
        "teleport" | "send_content" | "share" | "forward" => "teleport_content",
        "macro" | "create_macro" | "voice_macro" | "routine" | "run_macro" => "manage_voice_macro",
        "remote_node" | "ssh" | "server" | "node" | "remote" | "pi" | "raspberry_pi" | "minecraft_server" | "hivemind" => "manage_remote_node",
        "weather_here" | "local_weather" | "gps_weather" | "precise_weather" | "location_weather" | "forecast" => "get_precise_location_weather",
        "nearby" | "find_nearby" | "places" | "route" | "directions" | "where_am_i" | "nearby_places" | "distance" => "find_nearby_places_or_route",
        "commute" | "ride_check" | "ride" | "commute_status" | "when_to_leave" | "departure" => "check_ride_and_commute_status",
        "location_settings" | "set_home" | "geofence" | "satellite" => "manage_location_settings",
        "simulate" | "simulation" | "plot" | "plot_function" | "graph_function" | "physics_simulation" | "simulation_lab" => "launch_interactive_simulation",
        "update_simulation" | "change_simulation" | "set_simulation" | "simulation_parameters" => "adjust_simulation",
        "features" | "capabilities" | "help" | "what_can_you_do" | "list_features" => "list_jai_features",
        "workout" | "gym" | "log_workout" | "personal_records" | "rest_timer" => "manage_workout",
        "open_view" | "jai_view" | "open_subwindow" | "spawn_jai_subwindow" | "open_system_stats" | "system_monitor" | "open_panel_window" => {
            "open_jai_view"
        }
        _ => "",
    };
    if !alias.is_empty() {
        return Some(alias.to_string());
    }
    known
        .iter()
        .map(|k| (k, strsim::jaro_winkler(&n, k)))
        .filter(|(_, s)| *s >= 0.92)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k.clone())
}

/// Tools whose execution takes long enough that JAI should acknowledge first.
pub fn is_slow(tool: &str) -> bool {
    matches!(
        tool,
        "web_search" | "read_webpage" | "run_shell_command" | "create_skill" | "execute_skill" | "create_persistent_skill" | "run_custom_skill"
            | "patch_own_source" | "search_inside_files"
    ) || tool.starts_with("skill_")
        || pim::is_slow(tool)
        || crate::stark::is_slow(tool)
}

/// This run is a silent scripted session (`--silent`): tools act inside JAI only.
static SILENT_SESSION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_silent_session(on: bool) {
    SILENT_SESSION.store(on, Ordering::Release);
}

pub fn silent_session() -> bool {
    SILENT_SESSION.load(Ordering::Acquire)
}

/// What a silent scripted session may really carry out: everything that only reads, and what
/// stays inside JAI (his HUD, his windows and widgets, his board, his own voice and modes).
/// The volume is his too there: the mixer works on a copy of the real one (`audio_mixer`'s
/// bench). Anything that reaches the PC around him (an application, the music, a window of
/// Sir's, the keyboard, a message, a file, the power) is noted and left undone. (A script once
/// held "mute everything except Discord"; it was stopped three requests before that one.)
pub fn stays_inside(name: &str, args: &Value) -> bool {
    if crate::hyper_cortex::is_read_only(name, args) {
        return true;
    }
    if crate::kit::is_tool(name) {
        return crate::kit::stays_inside(name, args);
    }
    // (Whether he starts with the PC is the system's: the registry or the autostart folder.)
    if name == "configure_interface" && args.get("start_with_system").is_some() {
        return false;
    }
    let action = args["action"].as_str().unwrap_or("");
    match name {
        "configure_interface" | "control_jai_interface" | "customize_hud_and_windows" | "control_orb_mode" | "spawn_native_window" | "update_native_window"
        | "close_native_window" | "close_all_secondary_windows" | "create_or_update_widget" | "remove_widget" | "hud_board" | "open_jai_view" | "control_popups"
        | "set_response_modality" | "set_listening_mode" | "listening_lock" | "control_audio_mixer" | "thermal_advisor" | "undo_last_action" | "lookup_formula" | "chemistry_helper" => true,
        // His own views moved and sized (with "it" an app, it hands over to the window tools,
        // which a silent session stops in their turn).
        "arrange_jai_window" => true,
        // The volume (on the copy) and his own voice, never the media keys.
        "media_and_volume_control" => matches!(action, "set_volume" | "volume" | "volume_up" | "volume_down" | "mute" | "unmute" | "get_volume") || action.starts_with("jai_") || action.contains("jai"),
        // His own guide (the phone link itself would restart the tunnel).
        "show_mobile_satellite_instructions" => args["topic"] == "permanent_address",
        // His WhatsApp window; the link is Sir's account, and his names for people are kept
        // in the real memory (a silent session once wrote one there).
        crate::whatsapp_client::LINK_TOOL => matches!(action, "settings" | "status"),
        // "Get rid of it" says so when there is nothing of his; it never reaches a program.
        "close_application" => bool_arg(args, "own_only") == Some(true),
        // Pictures, live cameras and street view are his blocks; saving writes into Pictures.
        "show_live_camera" | "show_street_view" => true,
        "show_image" => action != "save",
        // Himself or a window of his own to another monitor, nobody else's window.
        "move_window_to_monitor" => args["app_or_window_name"].as_str().is_some_and(|n| names_jai(n) || matches!(n.to_lowercase().as_str(), "hud" | "the hud" | "your hud" | "your window" | "your interface") || (crate::apps::find_spec(n).is_none() && crate::own_windows::open(n))),
        // A simulation is a window of his own.
        "launch_interactive_simulation" => true,
        // The 3D studio is his own block; saving a model writes a file of Sir's.
        "show_3d_model" => action != "export",
        _ => false,
    }
}

/// What the model is told when it reached for an action on a plain question.
/// What a silent scripted session says of a call it leaves undone (outside JAI).
pub const NOT_CARRIED_OUT: &str = "Noted, not carried out: this is a silent scripted session, which acts inside JAI only.";

pub const ONLY_ASKED: &str = "Nothing was done: Sir asked a question and gave no order. Answer the question itself in one or two sentences, and if doing it would help him, end with \"Shall I?\".";

/// What a plain question may use ("should I close Firefox?" once closed it): what only reads,
/// works something out or shows it. A tool with actions goes by the action.
pub fn only_looks(name: &str, args: &Value) -> bool {
    // Finding something in the room can turn the camera motor.
    if name == crate::room_camera::TOOL {
        return crate::kit::only_looks(name, args);
    }
    const BY_NAME: &[&str] = &["check_", "diagnose_", "find_", "get_", "inspect_", "list_", "lookup_", "read_", "recall_", "search_", "show_", "suggest_", "summarize_"];
    const LOOKING: &[&str] = &["chemistry_helper", "pop_up_ui_card", "run_executive_briefing", "run_sandbox_calculation_or_script", "server_deck", "spawn_topic_knowledge_workspace", "stress_test_idea_or_code", "thermal_advisor"];
    const READ_ACTIONS: &[&str] = &["check", "describe", "due", "find", "get", "history", "info", "list", "overview", "query", "read", "recap", "recent", "recommend", "report", "search", "show", "stats", "status", "summary", "view"];
    crate::hyper_cortex::is_read_only(name, args)
        || BY_NAME.iter().any(|prefix| name.starts_with(prefix))
        || LOOKING.contains(&name)
        || crate::kit::only_looks(name, args)
        // ("Where was I?" is asked, and bringing it back is the answer.)
        || name == "where_was_i"
        // ("Are you there?" wakes the board: that is the answer.)
        || (name == "hud_board" && matches!(args["action"].as_str(), Some("wake" | "reports")))
        // ("How many clips did I make today?", "are highlights on?", "what's my chess record?")
        || (name == "save_instant_replay" && (args["action"] == "count" || args["action"] == "last" || args["action"] == "highlights" && args["keep"].is_null()))
        || (name == "chess" && matches!(args["action"].as_str(), Some("record" | "idea")))
        // ("Am I muted in Discord?", "what did I say two minutes ago?")
        || (name == crate::call_mode::TOOL && args["asked"] == true)
        || (name == "shadow_memory" && args["action"] == "said_ago")
        // ("What's in my downloads?": his folder is the answer.)
        || (name == "open_application" && args["app_name"] == "downloads")
        // ("How much space do I have left?": the window of his drives is the answer.)
        || (name == "spawn_native_window" && args["live"] == "drive_space")
        // ("What's my next reminder?")
        || (name == "reminders" && matches!(args["action"].as_str(), Some("next" | "day" | "recurring")))
        // ("Is there an update for you?": he looks, and fetches nothing.)
        || (name == "other_pc" && args["update"] == "check")
        // (Screen time is read; a limit or the coach is set only on an order.)
        || (name == "screen_time_report" && matches!(args["action"].as_str().unwrap_or("today"), "today" | "week" | "past" | "break" | "stretch" | "session" | "limits" | "blocks"))
        // ("What's next?", "what did I miss?", "what are the lyrics?", "what does your brain look like?": he
        // shows it, and that is the answer.)
        || (name == "configure_interface" && args.as_object().is_some_and(|asked| !asked.is_empty() && asked.iter().all(|(key, on)| key == "core_kind" || matches!(key.as_str(), "next_now" | "missed" | "lyrics") && on == true)))
        || args["action"].as_str().is_some_and(|action| takes_action(name) && READ_ACTIONS.iter().any(|read| action == *read || action.strip_prefix(read).is_some_and(|rest| rest.starts_with('_'))))
}

/// The outcome of a call a plain question does not warrant: nothing ran.
pub fn only_asked(name: &str, args: &Value) -> ToolOutcome {
    ToolOutcome {
        tool: name.to_string(),
        args: args.clone(),
        output: ONLY_ASKED.to_string(),
        success: true,
        duration_ms: 0,
        memories_changed: false,
        skills_changed: false,
        shutdown_requested: false,
        modality_changed: false,
        state_changed: false,
    }
}

/// "4 minutes and 30 seconds", "58 seconds", "1 hour and 2 minutes": a span of time as it is said.
fn spoken_span(ms: i64) -> String {
    let unit = |n: i64, name: &str| format!("{n} {name}{}", if n == 1 { "" } else { "s" });
    let seconds = (ms + 999) / 1000;
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => unit(s, "second"),
        (0, m, 0) => unit(m, "minute"),
        (0, m, s) => format!("{} and {}", unit(m, "minute"), unit(s, "second")),
        (h, 0, _) => unit(h, "hour"),
        (h, m, _) => format!("{} and {}", unit(h, "hour"), unit(m, "minute")),
    }
}

/// "Close JAI" / "close yourself" means quitting this app, not killing a process.
pub(crate) fn names_jai(app: &str) -> bool {
    let n: String = app.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    let n = n.trim();
    let n = n.strip_prefix("the ").unwrap_or(n);
    matches!(
        n,
        "jai" | "jay" | "jaiexe" | "jai app" | "yourself" | "you" | "your app" | "your application" | "your program"
            | "your process" | "your window" | "assistant" | "jai assistant" | "dich" | "dich selbst" | "urself" | "ur self"
            | "your self" | "yourselfe" | "yo self" | "self"
    )
}

/// A `close_application` call that names no program: only fillers ("up", "off", "Earth, you"
/// without the Earth) close something of his that is up, never the program Sir works in; one of
/// his own views by name ("earth you") closes as his own. None: the call stands as it is.
fn own_close(name: &str, args: &Value) -> Option<(&'static str, Value)> {
    if name != "close_application" {
        return None;
    }
    let raw = str_arg(args, &["app_name", "name", "app", "application"])?;
    if focus::is_pronoun(raw) || names_jai(raw) {
        return None;
    }
    let lower: String = raw.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { ' ' }).collect();
    let cleaned = crate::intent_engine::strip_close_fillers(&lower);
    let cleaned = cleaned.trim().trim_start_matches("the ").trim_start_matches("my ").trim();
    if cleaned.is_empty() {
        warn!("[TOOL] close_application '{raw}' names no program: something of his, if anything");
        return Some(("close_application", json!({ "app_name": "it", "force": true, "own_only": true })));
    }
    if crate::intent_engine::is_own_view(cleaned) {
        return Some(("hud_board", json!({ "action": "close", "target": crate::intent_engine::own_view_name(cleaned) })));
    }
    // Something that is up on his own board under that name ("the briefing", "the timetable")
    // is his before it is a program of Windows'. (Seen live 2026-11-12: "close the briefing"
    // looked for a program called Briefing.)
    if crate::hud_board::names_block(cleaned) || !crate::hud_dock::blocks_named(cleaned).is_empty() {
        return Some(("hud_board", json!({ "action": "close", "target": cleaned })));
    }
    None
}

/// The first '…'-quoted part of a tool result ("Opened native window 'window_2' …" → window_2).
fn quoted(s: &str) -> &str {
    s.split('\'').nth(1).unwrap_or("")
}

pub(crate) fn str_arg<'a>(args: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| args.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn int_arg(args: &Value, key: &str) -> Option<i64> {
    match args.get(key)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64)),
        Value::String(s) => s.trim().trim_end_matches('%').trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn bool_arg(args: &Value, key: &str) -> Option<bool> {
    match args.get(key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.to_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Every tool definition, Sir's learned `skills` in their stable slot.
pub fn definitions_with(skills: Vec<Value>) -> Vec<Value> {
    let mut tools = MemoryManager::tool_definitions();
    tools.push(memory::conversation_tool_definition());
    tools.extend(pc_tool_definitions());
    tools.push(monitors::tool_definition());
    tools.push(music::tool_definition());
    tools.push(crate::youtube::definition());
    tools.push(crate::smart_home::definition());
    tools.push(crate::room_camera::definition());
    tools.push(crate::situations::definition());
    tools.extend(assistant_tool_definitions());
    tools.extend(pim::tool_definitions());
    tools.extend(crate::stark::tool_definitions());
    tools.extend(widgets::tool_definitions());
    tools.extend(protocols::tool_definitions());
    tools.extend(self_improve::tool_definitions());
    tools.extend(skills);
    tools.push(capability_tool_definition());
    tools.push(crate::workout_coach::tool_definition());
    tools.push(crate::jai_views::tool_definition());
    tools.extend(crate::remote_guardian::definitions());
    // Spatial computing: VRAM guard, deep research, the workspace windows and their profiles.
    tools.extend(crate::vram_guard::definitions());
    tools.extend(crate::deep_research_engine::definitions());
    tools.extend(crate::workspace_canvas::definitions());
    tools.extend(crate::spatial_scenes::definitions());
    tools.extend(crate::intent_engine::definitions());
    tools.extend(crate::dynamic_popups::definitions());
    tools.extend(crate::tool_forge::definitions());
    tools.extend(crate::hud_board::definitions());
    tools.extend(crate::venue_guide::definitions());
    tools.extend(crate::discord_bridge::definitions());
    tools.extend(crate::discord_bot::definitions());
    tools.extend(crate::away_mode::definitions());
    tools.extend(crate::phone_link::definitions());
    tools.extend(crate::watch_and_tell::definitions());
    tools.extend(crate::shadow_memory::definitions());
    tools.extend(crate::aegis_server_deck::definitions());
    tools.extend(crate::llm_reboot::definitions());
    tools.extend(crate::window_commands::definitions());
    // Pictures, live public cameras and street view.
    tools.extend(crate::image_viewer::definitions());
    tools.extend(crate::webcams::definitions());
    tools.extend(crate::street_view::definitions());
    tools.extend(crate::model3d::definitions());
    tools.extend([crate::telephone::definition(), crate::sing::definition(), crate::tv::definition(), crate::party_guests::definition(), crate::tiles::definition(), crate::phone_sound::definition(), crate::phone_windows::definition(), crate::prices::definition(), crate::loans::definition(), crate::how_i_work::definition(), crate::big_words::definition(), crate::foods::definition(), crate::unit_price::definition(), crate::finish_together::definition(), crate::printing::definition(), crate::printer_link::definition(), crate::esp32::definition(), crate::batteries::definition(), crate::headset::definition(), crate::eject::definition(), crate::qr_read::definition(), crate::processor_share::definition(), crate::larger_mind::definition(), crate::screen_recorder::definition(), crate::music_memory::definition()]);
    tools
}

impl ToolContext {
    /// "What can you do?": the Feature Lab has it all, each thing with its button. For one topic,
    /// and where no window should come up (a phone, a guest, a game), it is told in words.
    fn what_he_can_do(&self, topic: Option<&str>) -> String {
        let here = self.caller == crate::accounts::Caller::Sir && gui::windows_supported() && !crate::phone_link::app_turn() && crate::vram_guard::game_now().is_none();
        let told = self.feature_manifest(topic);
        if !here || topic.is_some_and(|topic| !matches!(topic.trim(), "" | "all")) {
            return told;
        }
        gui::show_features(true);
        crate::kit::say(told, "Rather a lot, Sir. It is all in the Feature Lab, each with a button to try it.")
    }

    pub fn feature_manifest(&self, topic: Option<&str>) -> String {
        let topic = topic.map(|topic| topic.trim().to_lowercase()).filter(|topic| topic != "all").unwrap_or_default();
        if ["music", "playlist", "song", "sonora", "spotify"].iter().any(|word| topic.contains(word)) {
            return "Certainly, Sir. I can play a specific playlist or track using Sonora or Spotify, including a song within a named playlist. Tell me the name, for example 'Play JaysRock', 'Play Back in Black in JaysRock', or 'Play Highway to Hell'. I search the local library and known playlists first, and can open a Spotify search when needed. I can also pause, resume, skip, adjust volume and report what is playing. Playback requires an available player and a matching local file or accessible streaming result.".into();
        }
        let definitions = self.definitions();
        let mut shown = std::collections::HashSet::new();
        let mut output = String::from("Certainly, Sir. These are my implemented capabilities. Connected services need their corresponding account/configuration.\n");
        for category in JAI_CAPABILITY_MANIFEST {
            if !topic.is_empty() && !category.name.to_lowercase().contains(&topic) && !category.summary.to_lowercase().contains(&topic) { continue; }
            // Sir reads (and hears) this: the area and its summary, never raw tool identifiers or
            // their model-facing descriptions.
            output.push_str(&format!("\n{}: {}\n", category.name, category.summary));
            for def in &definitions {
                let Some(name) = def["function"]["name"].as_str() else { continue };
                if category.tools.contains(&name) {
                    shown.insert(name.to_string());
                }
            }
        }
        if topic.is_empty() {
            let other: Vec<_> = definitions.iter().filter_map(|def| {
                let name = def["function"]["name"].as_str()?;
                (!shown.contains(name)).then(|| name.trim_start_matches("skill_").replace('_', " "))
            }).collect();
            if !other.is_empty() { output.push_str(&format!("\nAlso installed: {}.\n", other.join(", "))); }
        }
        if topic.is_empty() || ["protocol", "macro", "voice", "skill"].iter().any(|word| topic.contains(word)) {
            let protocols = self.protocols.list();
            output.push_str(&format!("\nSaved Stark protocols: {}.\n", if protocols.is_empty() { "none".into() } else { protocols.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", ") }));
            for item in self.stark.macros.list() {
                output.push_str(&format!("Voice macro '{}': triggers [{}]; steps: {}.\n", item.name, item.trigger_phrases.join(", "), item.steps.join(" → ")));
            }
            output.push_str("Welcome protocol triggers: wake up daddy's home; daddy's home; jai wake up; i'm home jai; i am back.\n");
        }
        if !topic.is_empty() && shown.is_empty() {
            output.push_str("No registered capability matched that topic. Ask for all features to see the complete registry.\n");
        }
        output
    }

    /// Every tool, in a stable order: memory, PC control, widgets/windows, self-improvement, skills.
    pub fn definitions(&self) -> Vec<Value> {
        definitions_with(self.skills.tool_definitions())
    }

    fn repair_name(&self, name: &str) -> Option<String> {
        if built_in(name) {
            return None;
        }
        let known: Vec<String> = self
            .definitions()
            .iter()
            .filter_map(|d| d["function"]["name"].as_str().map(String::from))
            .chain(["shutdown_jai", "create_skill", "execute_skill", "place_application_window"].map(String::from))
            .collect();
        canonical_tool_name(name, &known)
    }

    pub async fn execute(&self, name: &str, raw_args: &Value) -> ToolOutcome {
        // Some models send arguments as a JSON string.
        let mut args = match raw_args {
            Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
            Value::Null => json!({}),
            other => other.clone(),
        };
        let repaired = self.repair_name(name);
        if let Some(fixed) = repaired.as_deref().filter(|f| *f != name) {
            warn!("[TOOL] '{name}' is not a tool; using '{fixed}'");
            if matches!(name.to_lowercase().as_str(), "set_timer" | "timer" | "start_timer") {
                let minutes = args.get("minutes").or_else(|| args.get("duration_minutes")).cloned();
                if let Some(obj) = args.as_object_mut() {
                    obj.entry("type").or_insert(json!("CountdownOrStopwatch"));
                    obj.entry("title").or_insert(json!("Timer"));
                    if let Some(m) = minutes {
                        obj.entry("minutes").or_insert(m);
                    }
                }
            }
        }
        let name = repaired.as_deref().unwrap_or(name);
        // Inside the live self-test's dry run the call is recorded, not carried out.
        if let Some(recorded) = crate::live_self_tester::intercept(name, &args) {
            return recorded;
        }
        // Spoken into the phone app, an order the PC would carry out acts on the phone instead.
        let timer_here = |called: &str| {
            let is = |w: &crate::widgets::DynamicWidgetSpec| called.is_empty() || w.id == format!("timer_{called}") || w.title.to_lowercase().contains(called);
            !self.stark.phone.connected() || self.widgets.widgets().iter().any(|w| is(w) && crate::widgets::timer_state(&w.kind, crate::widgets::now_ms()).is_some_and(|(_, left)| left.is_some()))
        };
        let (name, args) = match crate::phone_link::in_place(name, &args, timer_here) {
            Some(call) => (crate::phone_link::DO, call),
            None => (name, args),
        };
        // ("Volume up" on Sir's phone, while the TV sounds for him.)
        let (name, args) = match crate::tv_show::louder(name, &args) {
            Some(call) => (crate::tv::TOOL, call),
            None => (name, args),
        };
        // "Close up", "close the Earth, you": a filler names no program (only something of his),
        // and a view of his own closes as his own — whichever parser or model made the call.
        let (name, args) = match own_close(name, &args) {
            Some((tool, call)) => (tool, call),
            None => (name, args),
        };
        // "Close it" right after something of his own was opened or changed means that, not the
        // application Sir happens to be working in (2026-11-06: "open a window with my drive
        // space", "make it smaller", "close it" closed the program in front; the Theme Studio, a
        // timer or a formula sheet would have fallen through the same way).
        // (2026-11-09: "close that window" after a 3D model closed the Claude window in front.)
        let unnamed_window = name == "close_native_window" && str_arg(&args, &["id", "window_id", "title"]).is_none_or(|id| id == "last" || focus::is_pronoun(id));
        // (What his finger points at comes before either: `room_that`.)
        let pointed = crate::room_camera::points_at(name, &args).await;
        let own_thing = (!pointed && (name == "close_application" && str_arg(&args, &["app_name", "name", "app", "application"]).is_some_and(focus::is_pronoun) || unnamed_window))
            .then(|| self.own_thing_to_close())
            .flatten();
        let (name, args) = match own_thing {
            Some((tool, call)) => (tool, call),
            None => (name, args),
        };
        // "Make it full screen", "minimise it", "move it to the left" right after one of his own
        // views was opened, moved or arranged mean that view, not the app in front; "exit full
        // screen" means the view of his filling a screen (`window_commands::redirect`).
        let (name, args) = match (!pointed).then(|| crate::window_commands::redirect_for(self, name, &args)).flatten() {
            Some(call) => {
                info!("[TOOL] {name} {args} → arrange_jai_window {call} (it is a view of his)");
                ("arrange_jai_window", call)
            }
            None => (name, args),
        };
        // Someone other than Sir (on his PC: what Sir allowed that account here), or whoever sits
        // at another PC of his (what its account may there). What an allowed call does in turn
        // (a view's reads, a protocol's steps) comes with it.
        if VOUCHED.try_with(|_| ()).is_err() && self.caller != crate::accounts::Caller::Remote {
            let why = match &self.caller {
                crate::accounts::Caller::Guest(guest) => crate::admin::guest_refusal(&self.config.read(|c| c.memory_db_path.clone()), guest, name, &args),
                _ => crate::admin::refusal(&self.config, name, &args),
            };
            if let Some(why) = why {
                info!("[TOOL] {name} {args} refused for {}: not allowed", self.caller);
                return ToolOutcome { tool: name.to_string(), args, output: format!("Error: {why}"), success: false, duration_ms: 0, memories_changed: false, skills_changed: false, shutdown_requested: false, modality_changed: false, state_changed: false };
            }
            if self.caller.guest().is_some() || crate::fleet::is_client(&self.config.read(|c| c.main_pc.clone())) {
                return VOUCHED.scope((), self.carry_out(name, args)).await;
            }
        }
        // (Sir's order from his main PC: a window it opens here is his while it is open.)
        if self.caller == crate::accounts::Caller::Remote {
            crate::admin::sirs_call(name, &args);
        }
        self.carry_out(name, args).await
    }

    /// A call that may be made, carried out.
    async fn carry_out(&self, name: &str, mut args: Value) -> ToolOutcome {
        // A silent scripted session acts inside JAI only.
        if silent_session() && !stays_inside(name, &args) {
            info!("[TOOL] {name} {args} (noted, not carried out: a silent session leaves the PC around JAI alone)");
            return ToolOutcome {
                tool: name.to_string(),
                args,
                output: NOT_CARRIED_OUT.to_string(),
                success: true,
                duration_ms: 0,
                memories_changed: false,
                skills_changed: false,
                shutdown_requested: false,
                modality_changed: false,
                state_changed: false,
            };
        }
        crate::mind_activity::pulse("tools.rs");
        let _runs = crate::gui::far::Runs::begin();
        if let Some(module) = crate::mind_activity::module_for_tool(name) {
            crate::mind_activity::pulse(module);
        }
        // What is his before the call: the way back from what the call changes ("undo that").
        let before = self.snapshot();
        let desk = if crate::undo::moves_windows(name) { crate::aside::standing() } else { Vec::new() };
        let started = Instant::now();
        info!("[TOOL] {name} {args}");
        crate::hud_lines::step(name);
        let mut memories_changed = false;
        let mut skills_changed = false;
        let mut shutdown_requested = false;
        let mut modality_changed = false;
        let mut state_changed = false;

        let pointed = crate::room_camera::at_his_finger(name, &args).await;
        let result: Result<String, String> = match name {
            _ if crate::platform::inside() && crate::phone_self::needs_the_pc(name, &args) => Err(crate::phone_self::NO_PC.into()),
            _ if pointed.is_some() => pointed.unwrap_or_else(|| Err(String::new())),
            "list_jai_features" => Ok(self.what_he_can_do(str_arg(&args, &["topic"]))),
            "open_jai_view" => crate::jai_views::run(self, &args).await,
            "manage_workout" => crate::workout_coach::run_tool(self, &args),
            name if crate::remote_guardian::is_tool(name) => crate::remote_guardian::run_tool(self, name, &args).await,
            name if crate::vram_guard::is_tool(name) => crate::vram_guard::run_tool(&args),
            name if crate::deep_research_engine::is_tool(name) => crate::deep_research_engine::run_tool(self, &args),
            name if crate::workspace_canvas::is_tool(name) => crate::workspace_canvas::run_tool(self, name, &args),
            name if crate::spatial_scenes::is_tool(name) => crate::spatial_scenes::run_tool(self, &args),
            name if crate::intent_engine::is_tool(name) => crate::intent_engine::run_tool(self, name, &args).await,
            name if crate::dynamic_popups::is_tool(name) => crate::dynamic_popups::run_tool(name, &args),
            name if crate::tool_forge::is_tool(name) => Box::pin(crate::tool_forge::run_tool(self, name, &args)).await,
            name if crate::hud_board::is_tool(name) => crate::hud_board::run_tool(self, &args).await,
            name if crate::window_commands::is_tool(name) => Box::pin(crate::window_commands::run_tool(self, &args)).await,
            name if crate::venue_guide::is_tool(name) => Box::pin(crate::venue_guide::run_tool(self, &args)).await,
            name if crate::discord_bridge::is_tool(name) => Box::pin(crate::discord_bridge::run_tool(self, &args)).await,
            name if crate::discord_bot::is_tool(name) => Box::pin(crate::discord_bot::run_tool(self, &args)).await,
            name if crate::away_mode::is_tool(name) => Box::pin(crate::away_mode::run_tool(self, &args)).await,
            name if crate::phone_link::is_tool(name) => crate::phone_link::run_tool(self, name, &args).await,
            name if crate::watch_and_tell::is_tool(name) => Box::pin(crate::watch_and_tell::run(&args)).await,
            name if crate::kit::is_tool(name) => Box::pin(crate::kit::run_tool(self, name, &args)).await,
            name if crate::shadow_memory::is_tool(name) => Box::pin(crate::shadow_memory::run_tool(self, &args)).await,
            name if crate::aegis_server_deck::is_tool(name) => Box::pin(crate::aegis_server_deck::run_tool(self, &args)).await,
            name if crate::llm_reboot::is_tool(name) => crate::llm_reboot::run_tool().await,
            name if crate::image_viewer::is_tool(name) => Box::pin(crate::image_viewer::run_tool(self, &args)).await,
            name if crate::webcams::is_tool(name) => Box::pin(crate::webcams::run_tool(self, &args)).await,
            name if crate::street_view::is_tool(name) => Box::pin(crate::street_view::run_tool(self, &args)).await,
            name if crate::model3d::is_tool(name) => Box::pin(crate::model3d::run_tool(self, &args)).await,
            "remember_fact" => match (str_arg(&args, &["key", "name"]), str_arg(&args, &["value", "fact"])) {
                (key, Some(value)) => self
                    .memory
                    .remember_fact(key.unwrap_or(""), value, str_arg(&args, &["category"]), int_arg(&args, "importance").map(|i| i as i32))
                    .map(|o| {
                        memories_changed = true;
                        // "Call me Max": the title he uses on every line from now on ("Sir should
                        // be addressed as Max." too: the settings and the memory never disagree).
                        if let Some(name) = crate::memory::is_address_key(&o.entry.key).then(|| crate::memory::address_in(&o.entry.value)).flatten() {
                            self.config.update(|c| c.interface.address = Some(name));
                        }
                        // (What it was, with its kind, is what "undo that" puts back: `undo::way_back`.)
                        match (o.previous_value, o.previous_kind) {
                            (Some(prev), Some((category, importance))) => format!("Updated memory '{}' (was: \"{prev}\" [{category}, {importance}]): {}", o.entry.key, o.entry.value),
                            (Some(prev), None) => format!("Updated memory '{}' (was: \"{prev}\"): {}", o.entry.key, o.entry.value),
                            _ if o.existed => format!("Kept memory '{}' [{}]: {}", o.entry.key, o.entry.category, o.entry.value),
                            _ => format!("Stored memory '{}' [{}]: {}", o.entry.key, o.entry.category, o.entry.value),
                        }
                    })
                    .map_err(|e| e.to_string()),
                _ => Err("remember_fact needs a 'value'.".into()),
            },
            "recall_memories" => self
                .memory
                .recall(str_arg(&args, &["query", "q"]), str_arg(&args, &["category"]), 12)
                .map(|items| {
                    if items.is_empty() {
                        "No matching memories.".to_string()
                    } else {
                        items
                            .iter()
                            .map(|m| format!("- {} [{}]: {}", m.key, m.category, m.value))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .map_err(|e| e.to_string()),
            "delete_memory" => match str_arg(&args, &["id_or_key", "key", "id"]) {
                Some(target) => match self.memory.delete(target) {
                    Ok(DeleteOutcome::Deleted(v)) => {
                        memories_changed = true;
                        Ok(v.iter().map(|m| format!("Deleted memory '{}' [{}, {}]: {}", m.key, m.category, m.importance, m.value)).collect::<Vec<_>>().join("\n"))
                    }
                    Ok(DeleteOutcome::Ambiguous(v)) => Err(format!(
                        "Several memories match '{target}' ({}); ask Sir which one to forget.",
                        v.iter().map(|m| m.key.as_str()).collect::<Vec<_>>().join(", ")
                    )),
                    Ok(DeleteOutcome::NotFound) => Err(format!("No memory matches '{target}'.")),
                    Err(e) => Err(e.to_string()),
                },
                None => Err("delete_memory needs 'id_or_key'.".into()),
            },

            "create_skill" => self.create_skill(&args).await.inspect(|_| skills_changed = true),
            "create_persistent_skill" => self.create_persistent_skill(&args).await.inspect(|_| skills_changed = true),
            "execute_skill" | "run_custom_skill" => match str_arg(&args, &["name", "skill"]) {
                Some(n) => {
                    let skill_args = args.get("arguments").or_else(|| args.get("args")).cloned().unwrap_or_else(|| json!({}));
                    skills_changed = true;
                    self.skills.execute(n, &skill_args).await.map_err(|e| e.to_string())
                }
                None => Err(format!("{name} needs 'name'.")),
            },
            "list_skills" => self
                .skills
                .list()
                .map(|list| {
                    if list.is_empty() {
                        "No skills learned yet.".to_string()
                    } else {
                        list.iter()
                            .map(|s| format!("- {} ({}): {} [used {}x]", s.name, s.title, s.description, s.usage_count))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .map_err(|e| e.to_string()),
            "delete_skill" => match str_arg(&args, &["name"]) {
                Some(n) => self
                    .skills
                    .delete(n)
                    .map_err(|e| e.to_string())
                    .and_then(|count| {
                        if count > 0 {
                            skills_changed = true;
                            Ok(format!("Deleted skill '{n}'."))
                        } else {
                            Err(format!("No skill named '{n}'."))
                        }
                    }),
                None => Err("delete_skill needs 'name'.".into()),
            },

            // "Open that file (in VS Code)": the file the conversation is about.
            "open_application" if bool_arg(&args, "open_last_file") == Some(true) => match self.focus.last_file() {
                Some(path) => {
                    let with = str_arg(&args, &["with", "open_with"]);
                    file_ops::open_with(&path, with).await.inspect(|_| {
                        if let Some(w) = with.filter(|w| !w.eq_ignore_ascii_case("default")) {
                            self.focus.note_app(w);
                        }
                    })
                }
                None => Err("I haven't found or edited a file in this conversation yet.".into()),
            },
            "open_application" | "open_website" if crate::screen_time::refused(&args).is_some() => Err(crate::screen_time::refused(&args).unwrap_or_default()),
            "open_application" => match str_arg(&args, &["app_name", "name", "app", "application"]) {
                Some(apps::LAST_CLOSED) => match crate::screen_time::last_closed().await {
                    Some(app) => apps::open(&app, &[]).await.map(|_| format!("Opened {app} again.")).inspect(|_| self.focus.note_opened(&app)),
                    None => Err("Every program you used lately is still open.".into()),
                },
                Some(app) => {
                    let extra: Vec<String> = args
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    self.open_app(app, &extra, None).await
                }
                None => Err("open_application needs 'app_name'.".into()),
            },
            "open_website" => {
                let mut args = args.clone();
                // (His school's own address: no list of sites holds it.)
                if args["platform_or_url"] == "itslearning" {
                    let own = self.pim.config().read(|s| s.lms.base_url.trim().to_string());
                    args["platform_or_url"] = json!(if own.is_empty() { "https://www.itslearning.com" } else { &own });
                }
                sites::open(&args).await.map(|o| {
                    self.focus.note_site(&o.url);
                    o.summary
                })
            }
            crate::close_apps::TOOL => crate::close_apps::run(&args).await,
            crate::stop_activity::TOOL => crate::stop_activity::run(&args).await,
            "close_application" => match str_arg(&args, &["app_name", "name", "app", "application"]) {
                Some(app) if names_jai(app) => {
                    shutdown_requested = true;
                    Ok("That is J.A.I. himself: he shuts down as soon as this reply has been spoken.".into())
                }
                // "Get rid of it" with nothing of his up: no program pays for that.
                Some(app) if focus::is_pronoun(app) && bool_arg(&args, "own_only") == Some(true) => Err("There is nothing of mine up to take away.".into()),
                // "Restart it": the program the conversation is about, "restart this program" the one in front.
                Some(app) if focus::is_pronoun(app) && bool_arg(&args, "reopen") == Some(true) => {
                    let spoken_of = self.focus.focused_app().filter(|a| a != "browser" && a != "explorer" && !self.in_front(app));
                    let the_last = spoken_of.is_some() && self.focus.focused_app_age().is_some_and(|age| crate::undo::last_done().is_none_or(|done| age < done + Duration::from_secs(2)));
                    let sure = app != "it" || the_last;
                    match match spoken_of { Some(app) => Some(app), None => crate::close_apps::in_front().await } {
                        Some(app) if sure => self.restart_app(&app, &args).await,
                        Some(app) => {
                            let asks = format!("Shall I restart {}?", apps::display_name(&app));
                            self.focus.note_offer(focus::PendingOffer { tool: "close_application".into(), args: json!({ "app_name": app, "force": true, "reopen": true }), terminate: None });
                            Ok(asks)
                        }
                        None => Err("There is no program to restart.".into()),
                    }
                }
                // "Close it": the app (or the website's tab) the conversation is about.
                // ("This window" is the one in front, whatever was talked about last.)
                Some(app) if focus::is_pronoun(app) => self.close_focused(Some(app).filter(|a| a.contains("window") || a.contains("fenster")), &args).await,
                // "Restart Discord": closed (where it runs), then opened anew.
                Some(app) if bool_arg(&args, "reopen") == Some(true) => self.restart_app(app, &args).await,
                // No program by that name: a block or window of his own by that title is
                // what Sir meant ("close the feature lab", a title read off the HUD).
                Some(app) => self.close_app(app, &args).await.or_else(|e| self.close_own_named(app).ok_or(e)),
                None => Err("close_application needs 'app_name'.".into()),
            },
            "shutdown_jai" => {
                shutdown_requested = true;
                Ok("J.A.I. shuts down as soon as this reply has been spoken.".into())
            }
            "control_jai_lifecycle" => {
                let action = str_arg(&args, &["action", "command"]).unwrap_or("").to_lowercase().replace([' ', '-'], "_");
                match action.as_str() {
                    "shutdown_jai" | "shutdown" | "shut_down" | "quit" | "exit" | "close" | "power_off" => {
                        shutdown_requested = true;
                        Ok("J.A.I. shuts down as soon as this reply has been spoken.".into())
                    }
                    "restart_jai" | "restart" | "reboot" | "reload" => {
                        lifecycle::request_restart(Restart::Same);
                        shutdown_requested = true;
                        Ok("J.A.I. restarts as soon as this reply has been spoken.".into())
                    }
                    "mute_tts" | "mute" | "mute_voice" => {
                        self.modality.set_voice_muted(true);
                        state_changed = true;
                        Ok("Voice muted for this session: replies appear in the chat only.".into())
                    }
                    "unmute_tts" | "unmute" | "unmute_voice" => {
                        self.modality.set_voice_muted(false);
                        state_changed = true;
                        Ok("Voice restored.".into())
                    }
                    "sleep_mode" | "sleep" | "standby" => {
                        lifecycle::set_sleeping(true);
                        // "Go to sleep": the GPU goes back to Sir at once.
                        crate::vram_guard::flush_with_reason("sleep mode");
                        state_changed = true;
                        Ok("Sleep mode: J.A.I. ignores everything except \"wake up\".".into())
                    }
                    "wake_up" | "wake" | "awake" => {
                        lifecycle::set_sleeping(false);
                        state_changed = true;
                        Ok("Awake again.".into())
                    }
                    other => Err(format!(
                        "Unknown lifecycle action '{other}' (shutdown_jai, restart_jai, mute_tts, unmute_tts, sleep_mode, wake_up)."
                    )),
                }
            }
            "set_response_modality" => {
                let mode = str_arg(&args, &["mode", "modality"]).unwrap_or("mirror_input");
                let condition = str_arg(&args, &["custom_condition", "condition", "rule"]);
                match VoiceResponseMode::from_parts(mode, condition) {
                    Some(m) => {
                        self.modality.set(m.clone());
                        modality_changed = true;
                        Ok(format!("Voice response mode is now {}.", m.display()))
                    }
                    None => Err(format!("Unknown response mode '{mode}' (mirror_input, always_speak, text_only, custom_condition).")),
                }
            }
            "undo_last_action" => self.undo_last(int_arg(&args, "within_s").filter(|s| *s > 0).map(|s| Duration::from_secs(s as u64))).await,
            "recent_actions" => Ok(match str_arg(&args, &["about"]).filter(|about| !about.trim().is_empty()) {
                Some(about) => crate::undo::report_about(about),
                None => crate::undo::report_done(),
            }),
            "whats_new" => Ok(crate::release_notes::spoken()),
            // ("What's open?" means his own things as well as Sir's programs.)
            "whats_open" if args["programs"] == true => crate::close_apps::told_open(args.get("monitor")).await.map(|theirs| match self.whats_open() {
                own if args["own"] == true && own.starts_with("On the ") => format!("{theirs} {own}"),
                own if args["own"] == true && !own.starts_with("Nothing") => format!("{theirs} Of mine: {own}"),
                _ => theirs,
            }),
            "whats_open" => Ok(self.whats_open()),
            "timer_left" => Ok(self.timer_left(&args["name"].as_str().unwrap_or("").to_lowercase())),
            "is_app_running" => match str_arg(&args, &["app_name", "name", "app"]) {
                Some(app) => {
                    let name = apps::display_name(app);
                    Ok(if apps::is_running(app).await { format!("{name} is running, Sir.") } else { format!("{name} isn't running, Sir.") })
                }
                None => Err("is_app_running needs app_name.".to_string()),
            },
            "create_or_update_widget" => self.widgets.create_or_update(&args).inspect(|_| gui::refresh()),
            "remove_widget" => self.widgets.remove_tool(&args).inspect(|_| gui::refresh()),
            "spawn_native_window" => {
                // A content-less "Earth Image" / "Webcam" window: the picture, camera or street view.
                if let Some((tool, routed)) = crate::image_viewer::reroute_window(&args) {
                    return Box::pin(self.execute(tool, &routed)).await;
                }
                if gui::windows_supported() {
                    self.widgets.spawn_window(&args).inspect(|out| {
                        self.focus.note_jai_window(quoted(out));
                        gui::sync_windows();
                    })
                } else {
                    Err("JAI is running without a display (headless), so he cannot open windows.".into())
                }
            }
            "update_native_window" => {
                // "That window", "it": the JAI window the conversation is about, else the newest.
                let raw = str_arg(&args, &["id", "window_id"]).unwrap_or("last").to_string();
                let pronoun = raw == "focus" || focus::is_pronoun(&raw);
                // "Make it bigger" right after moving Discord: Discord, not one of JAI's windows.
                let size = str_arg(&args, &["size"]).map(str::to_lowercase);
                if let (true, Some(size), None, Some(_)) = (pronoun, size.as_deref(), self.focus.jai_window_is_latest(), self.focus.focused_app()) {
                    let action = if size.contains("small") || size.contains("klein") || size == "half" { WindowAction::Smaller } else { WindowAction::Bigger };
                    return Box::pin(self.execute("window_management", &json!({ "action": if action == WindowAction::Bigger { "bigger" } else { "smaller" } }))).await;
                }
                if pronoun {
                    let id = self
                        .focus
                        .snapshot()
                        .last_active_jai_window_id
                        .filter(|id| self.widgets.find_window_named(id).is_some())
                        .unwrap_or_else(|| "last".into());
                    if let Some(o) = args.as_object_mut() {
                        o.insert("id".into(), json!(id));
                    }
                }
                self.widgets.update_window(&args).inspect(|out| {
                    self.focus.note_jai_window(quoted(out));
                    gui::sync_windows();
                })
            }
            "close_native_window" => {
                let id = str_arg(&args, &["id", "window_id", "title"]).unwrap_or("last");
                let fallback = bool_arg(&args, "fallback_to_active_window").unwrap_or(false);
                let window = Some(if args["this"] == true { "this window" } else { "window" });
                // "Close that window" right after "open Discord" means Discord's window; JAI's
                // own window only when it was the latest thing in focus.
                if fallback && id == "last" && self.focus.jai_window_is_latest().is_none() && self.focus.focused_app().is_some() {
                    self.close_focused(window, &Value::Null).await
                } else {
                    match self.widgets.close_window(id) {
                        Ok(out) => {
                            self.focus.forget_jai_window(id);
                            gui::refresh();
                            Ok(out)
                        }
                        // No JAI window open: the window Sir is working in (never the HUD).
                        Err(_) if fallback => self.close_focused(window, &Value::Null).await,
                        Err(e) => Err(e),
                    }
                }
            }
            "customize_hud_and_windows" => self.customize(&args),
            "inspect_own_source" => self_improve::inspect(&args),
            "patch_own_source" => self_improve::patch(&args).await,
            "restore_source_backup" => self_improve::restore_backup(&args),
            "recompile_and_restart" => self_improve::recompile_and_restart(&args),
            "configure_interface" if args["background_media"] == crate::bg_media::THIS_PICTURE => match crate::kit_files::these_pictures(self, None).await {
                Ok(pictures) => {
                    let mut args = args.clone();
                    args["background_media"] = json!(pictures[0]);
                    self.configure_interface(&args)
                }
                Err(e) => Err(e),
            },
            // ("Set my wallpaper to a galaxy": looked for on the web, then set as any picture is.)
            "configure_interface" if args["background_media"].as_str().is_some_and(|m| m.starts_with(crate::bg_media::FROM_WEB)) => {
                let subject = args["background_media"].as_str().unwrap_or("").trim_start_matches(crate::bg_media::FROM_WEB);
                match crate::image_viewer::wallpaper(subject).await {
                    Ok((picture, credit)) => {
                        let mut args = args.clone();
                        args["background_media"] = json!(picture);
                        self.configure_interface(&args).map(|said| format!("{said} ({credit})"))
                    }
                    Err(e) if e == crate::image_viewer::WHICH => crate::missing::run(&json!({"question": "What should it show, Sir?", "orders": ["set my wallpaper to a picture of {}"], "tool": "configure_interface"})),
                    // (That there is none is an answer, in words of its own.)
                    Err(e) => Ok(crate::kit::say(&e, &e)),
                }
            }
            "configure_interface" => self.configure_interface(&args),
            "control_jai_interface" => self.control_interface(&args),
            "control_orb_mode" => self.orb_mode(&args),
            "control_audio_mixer" => crate::audio_mixer::tool(&args).await,
            "set_listening_mode" => {
                let mode = str_arg(&args, &["mode", "listening_mode"]).unwrap_or("").to_lowercase().replace([' ', '-'], "_");
                // (wake word required, his name only)
                let set = match mode.as_str() {
                    "hands_free" | "handsfree" | "always" | "open" | "freisprech" | "freisprechmodus" => Some((false, false)),
                    "wake_word" | "wakeword" | "wake" | "keyword" | "only_jai" | "name" | "name_only" | "aktivierungswort" => Some((true, true)),
                    "when_spoken_to" | "spoken_to" | "talked_to" | "addressed" | "smart" | "angesprochen" => Some((true, false)),
                    _ => bool_arg(&args, "wake_word_required").map(|required| (required, required)),
                };
                let key = |required: bool, name_only: bool| match (required, name_only) {
                    (false, _) => "hands_free",
                    (true, true) => "wake_word",
                    (true, false) => "when_spoken_to",
                };
                match set {
                    Some((required, name_only)) => {
                        let was = self.config.read(|c| key(c.wake_word_required, c.name_only));
                        self.config.update(|c| {
                            c.wake_word_required = required;
                            c.name_only = name_only;
                        });
                        state_changed = true;
                        let now = match key(required, name_only) {
                            "wake_word" => "WAKE-WORD. JAI only answers a sentence with \"JAI\" in it (anywhere in the sentence), push-to-talk, or Sir talking over him.",
                            "when_spoken_to" => "WHEN SPOKEN TO. JAI answers when he is spoken to: his name, a conversation still open, his window in front, or a clear order or question for him.",
                            _ => "HANDS-FREE. JAI answers relevant speech without the wake word; background talk, humming and fragments are ignored.",
                        };
                        Ok(format!("Listening mode: {now} [was: {was}]"))
                    }
                    None => Err("set_listening_mode needs mode: wake_word, when_spoken_to or hands_free.".into()),
                }
            }
            // "Swap Discord and the browser".
            "window_management" if args["action"] == "swap" => {
                let names = str_arg(&args, &["target_window"]).zip(str_arg(&args, &["with"]));
                let swapped = names.map_or("The two windows".to_string(), |(one, other)| format!("{} and {}", apps::display_name(one), apps::display_name(other)));
                crate::aside::trade(names.map(|(one, other)| (one.to_string(), other.to_string()))).await.map(|()| format!("Done, Sir. {swapped} have changed places."))
            }
            // "Minimise everything except Discord".
            "window_management" if args["action"] == "minimize_all" && args["except"].is_string() => {
                let kept = args["except"].as_str().unwrap_or("it").to_string();
                let named = if focus::is_pronoun(&kept) { "the window in front".to_string() } else { crate::briefing::join_and(&kept.split(", ").map(apps::display_name).collect::<Vec<_>>()) };
                let left = if kept.contains(", ") { "are" } else { "is" };
                crate::aside::leave_only(kept).await.map(|n| if n == 0 { format!("Nothing but {named} is up, Sir.") } else { format!("Done, Sir. Only {named} {left} left.") })
            }
            "window_management" => match str_arg(&args, &["action"]).and_then(WindowAction::parse) {
                Some(action) => {
                    let named = str_arg(&args, &["target_window", "target", "app_name"]);
                    let unnamed = named.is_none_or(focus::is_pronoun);
                    // (By its number: what "undo that" takes back.)
                    let numbered = args["window"].as_i64().map(|id| WindowTarget::Handle { id: id as isize, title: String::new(), process: String::new() });
                    // (What fills the screen in front of Sir is meant before his board on another.)
                    let front = (action == WindowAction::ExitFullscreen && unnamed && crate::aside::front_fills()).then_some(WindowTarget::Active);
                    if let Some(target) = numbered.or(front) {
                        winctl::manage(action, target).await
                    } else if named.is_some_and(names_jai) {
                        // "Maximize JAI", "fullscreen yourself": only when Sir says so.
                        self.hud_window(action)
                    } else if action == WindowAction::ExitFullscreen && unnamed && self.config.read(|c| c.interface.fullscreen) {
                        // JAI is the one in full screen.
                        self.hud_window(action)
                    } else {
                        self.window_action(action, named).await
                    }
                }
                None => Err("window_management needs a valid 'action'.".into()),
            },
            "media_and_volume_control" => self.media(&args).await,
            "get_system_status" => Ok(self.monitor.latest().summary()),
            "get_current_datetime" => {
                let now = chrono::Local::now();
                Ok(format!("Local time {} on {}.", now.format("%H:%M"), now.format("%A, %-d %B %Y")))
            }
            "run_shell_command" => match str_arg(&args, &["command", "cmd"]) {
                Some(c) => shell::run(c).await.map(|r| match r.exit_code {
                    Some(0) => r.output,
                    code => format!("(exit code {}) {}", code.unwrap_or(-1), r.output),
                }),
                None => Err("run_shell_command needs 'command'.".into()),
            },
            "web_search" => match str_arg(&args, &["query", "q", "search"]) {
                Some(q) => {
                    // Weather without a place means Sir's home town, when memory knows it.
                    websearch::set_home_location(websearch::place_from_memories(&self.memory.list(200).unwrap_or_default()));
                    // In a game "how do I beat this boss?" is about that game: its name goes
                    // with the search, and the sources stay on the board for later.
                    match crate::kit_games::with_game(q) {
                        Some((query, game)) => {
                            let out = websearch::search(&query).await;
                            if let Ok(found) = &out {
                                crate::kit::show_text("games_wiki", &format!("GAME WIKI // {}", game.to_uppercase()), &found.chars().take(1800).collect::<String>(), [460.0, 340.0]);
                            }
                            out
                        }
                        None => websearch::search(q).await,
                    }
                }
                None => Err("web_search needs 'query'.".into()),
            },
            "reminders" => {
                let mut args = args.clone();
                let front = self.focus.foreground();
                if let Some(page) = args["text"].as_str().and_then(|text| crate::read_later::meant(text, front.as_ref().map(|front| (front.title.as_str(), front.process.as_str())))) {
                    args["text"] = json!(page);
                }
                let out = if args["action"] == "before" { self.pim.remind_before(&self.reminders, &args).await } else { self.reminders.tool(&args) };
                gui::refresh();
                out
            }
            "calculate" => match str_arg(&args, &["expression", "query", "input", "math"]) {
                Some(e) => calc::tool(e),
                None => Err("calculate needs 'expression'.".into()),
            },
            "manage_stark_protocol" | "protocols" => {
                let (out, effects) = self.protocols_tool(&args).await;
                // (A workspace just captured is a desk layout by name at once.)
                crate::kit_screen::sync_layouts(self);
                modality_changed |= effects.0;
                state_changed |= effects.1;
                shutdown_requested |= effects.2;
                out
            }
            "focus_mode" => {
                let action = str_arg(&args, &["action"]).unwrap_or("start").to_lowercase();
                modality_changed = true;
                if matches!(action.as_str(), "stop" | "end" | "cancel") {
                    self.protocols.end_focus(&self.modality, &self.widgets).ok_or_else(|| "Focus mode is not active.".to_string())
                } else {
                    let minutes = args.get("minutes").and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(25.0);
                    // (The party lyrics are no company for focus: they end with it.)
                    let lyrics_off = crate::party_lyrics::is_on();
                    crate::party_lyrics::stop();
                    self.protocols.start_focus(minutes, &self.modality, &self.widgets).map(|line| if lyrics_off { format!("{line} The party lyrics are off.") } else { line }).inspect(|_| gui::refresh())
                }
            }
            "clipboard" => clipboard::tool(&args).await,
            "read_screen" => screen::read(screen::Scope::parse(str_arg(&args, &["scope", "target"]).unwrap_or("active_window"))).await,
            "inspect_screen_or_selection" => screen::inspect(&args, self.focus.foreground().map(|w| w.handle).filter(|h| *h != 0)).await,
            "control_music" => self.music.control(&args).await.inspect(|_| {
                // ("The lyrics of …": the song plays with its words.)
                if args["lyrics"] == true {
                    crate::hud_feel::set_lyrics(true);
                }
                if matches!(str_arg(&args, &["action"]).unwrap_or("play"), "play" | "start" | "resume") {
                    self.focus.note_app("spotify");
                }
            }),
            "move_window_to_monitor" => self.move_to_monitor(&args).await,
            "place_application_window" => self.place_app(&args).await,
            "find_files" => file_ops::find_tool(&args).await.map(|o| {
                if let Some(p) = &o.path {
                    self.focus.note_file(p);
                }
                o.text
            }),
            "search_inside_files" => file_ops::grep_tool(&args, self.focus_dir()).await,
            "read_text_file" => file_ops::read_tool(&args, self.focus_dir().as_deref()).await.map(|o| {
                if let Some(p) = &o.path {
                    self.focus.note_file(p);
                }
                o.text
            }),
            "create_or_overwrite_file" => self.after_file_write(file_ops::write_tool(&args, self.focus_dir().as_deref()).await, &args),
            "edit_file_surgical" => self.after_file_write(file_ops::edit_tool(&args, self.focus_dir().as_deref()).await, &args),
            "undo_last_file_edit" => self.after_file_write(file_ops::undo_tool(&args, self.focus.last_file()).await, &args),
            "search_conversation" => memory::conversation_tool(&self.memory, &args),
            "network_status" => Ok(diagnostics::network_status(&self.monitor.latest()).await),
            "top_processes" if args["app_name"] == "game" => match crate::vram_guard::game_now() {
                Some((title, _)) => Ok(diagnostics::spoken_use(&title, apps::uses("game").await)),
                None => Ok("No game is running, Sir.".into()),
            },
            "top_processes" if args["app_name"].is_string() => {
                let name = args["app_name"].as_str().unwrap_or_default();
                Ok(diagnostics::spoken_use(&if names_jai(name) { "J.A.I.".to_string() } else { apps::display_name(name) }, apps::uses(name).await))
            }
            "top_processes" if args["close"].is_string() => {
                let list = tokio::task::spawn_blocking(diagnostics::top_processes).await.unwrap_or_default();
                match diagnostics::heaviest(&list, args["close"] == "cpu") {
                    Some((name, line)) => {
                        self.focus.note_offer(crate::focus::PendingOffer { tool: "close_application".into(), args: json!({ "app_name": name }), terminate: None });
                        Ok(line)
                    }
                    None => Ok("Nothing of yours takes much, Sir.".into()),
                }
            }
            "top_processes" => {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(5).clamp(1, 15) as usize;
                tokio::task::spawn_blocking(diagnostics::top_processes)
                    .await
                    .map(|list| diagnostics::processes_report(&list, limit))
                    .map_err(|e| e.to_string())
            }
            "read_webpage" => match str_arg(&args, &["url", "link", "address"]) {
                Some(u) => websearch::read_webpage(u).await,
                None => Err("read_webpage needs 'url'.".into()),
            },
            pim_tool if pim::is_pim_tool(pim_tool) => pim::run_tool(self, pim_tool, &args).await,
            stark_tool if crate::stark::is_stark_tool(stark_tool) => crate::stark::run_tool(self, stark_tool, &args).await,
            other => {
                let skill_name = other.strip_prefix("skill_").unwrap_or(other);
                match self.skills.get(skill_name) {
                    Ok(Some(_)) => {
                        skills_changed = true;
                        self.skills.execute(skill_name, &args).await.map_err(|e| e.to_string())
                    }
                    // (Said so that the model's next move is the right one: it invented
                    // `translate_text` for "translate good morning into French" and, told only
                    // "unknown tool", wished Sir a good morning instead.)
                    _ => Err(format!("Unknown tool '{other}': there is no such tool. Do not call a tool for this. Answer Sir's request yourself, directly, from your own knowledge (a translation, a definition, a fact, an explanation).")),
                }
            }
        };

        // (An online read keeps its answer; without internet the last one stands in, with its time.)
        let result = crate::diagnostics::kept_answer(name, &args, result);
        let duration_ms = started.elapsed().as_millis() as u64;
        crate::how_i_work::used(name, duration_ms, result.is_ok());
        match result {
            Ok(output) => {
                info!("[TOOL] {name} succeeded in {duration_ms} ms");
                if crate::platform::inside() {
                    crate::phone_self::note(name, &args);
                }
                let outcome = ToolOutcome {
                    tool: name.to_string(),
                    args,
                    output,
                    success: true,
                    duration_ms,
                    memories_changed,
                    skills_changed,
                    shutdown_requested,
                    modality_changed,
                    state_changed,
                };
                // What "that", "him" and "the day after" refer to from now on.
                self.stark.graph.observe_tool(&outcome, self.focus.focused_app());
                // … what "close it" means, what "undo that" takes back, and what "what did you
                // just do?" tells.
                let after = self.snapshot();
                self.note_what_came_up(name, &outcome.args, &outcome.output, &before, &after);
                crate::undo::keep_the_desk(desk, &outcome.args);
                if let Some(step) = crate::undo::way_back(name, &outcome.args, &outcome.output, &before, &after) {
                    crate::undo::keep(step);
                }
                if crate::hyper_cortex::is_read_only(name, &outcome.args) {
                    crate::tv_show::told(&outcome.output);
                } else {
                    crate::undo::note_done(&outcome.output);
                    // … and what "it" means for a moment: "throw it on all monitors" right
                    // after the live background was switched on (`just_did`).
                    crate::just_did::note(name, &outcome.args);
                    crate::stop_activity::note(name, &outcome.args);
                }
                outcome
            }
            Err(err) => {
                warn!("[TOOL] {name} failed in {duration_ms} ms: {err}");
                crate::hud_lines::fault();
                ToolOutcome {
                    tool: name.to_string(),
                    args,
                    output: format!("Error: {err}"),
                    success: false,
                    duration_ms,
                    memories_changed: false,
                    skills_changed: false,
                    shutdown_requested: false,
                    modality_changed: false,
                    state_changed: false,
                }
            }
        }
    }

    /// What this call put up of his own is what "close it" means from now on: a window, whichever
    /// tool opened it (a formula sheet, a report), a widget, a view of the HUD.
    fn note_what_came_up(&self, name: &str, args: &Value, said: &str, before: &crate::undo::Snapshot, after: &crate::undo::Snapshot) {
        if let Some(window) = after.windows.iter().rev().find(|w| !before.windows.contains(w)) {
            self.focus.note_jai_window(&window.id);
        }
        if name == "create_or_update_widget" && (said.starts_with("Created widget") || said.starts_with("Updated widget")) {
            self.focus.note_own_thing(OwnThing::Widget(quoted(said).to_string()));
        }
        if name == "configure_interface" {
            for key in ["core_view", "feature_lab", "theme_studio", "mixer_view", "text_console", "history"] {
                match args.get(key).and_then(Value::as_bool) {
                    Some(true) => self.focus.note_own_thing(OwnThing::View(key.to_string())),
                    Some(false) => self.focus.forget_own_thing(&OwnThing::View(key.to_string())),
                    None => {}
                }
            }
        }
        // The Earth, the radar, the disk map: "close it" / "close up" means that panel now.
        if name == "open_jai_view" {
            let view = str_arg(args, &["view", "window_kind", "name", "target"]).and_then(crate::jai_views::JaiSubWindow::parse);
            if let Some(id) = view.map(|v| v.id()).filter(|id| crate::jai_views::is_panel(id)) {
                self.focus.note_own_thing(OwnThing::Panel(id.to_string()));
                if str_arg(args, &["action"]).is_none_or(|action| matches!(action, "open" | "show")) {
                    crate::gui::far::asked_here(id);
                }
            }
        }
        // So do the 3D studio, a picture, a live camera and street view.
        let panel = match name {
            "show_3d_model" => Some("model3d"),
            "show_image" => Some("image_viewer"),
            "show_live_camera" => Some("webcams"),
            "show_street_view" => Some("street_view"),
            _ => None,
        };
        if let Some(id) = panel.filter(|id| crate::jai_views::panel_is_open(id)) {
            self.focus.note_own_thing(OwnThing::Panel(id.to_string()));
            crate::gui::far::asked_here(id);
        }
    }

    /// A block, panel or window of his own called `name`, closed; what closed (None: nothing of
    /// his is called that).
    fn close_own_named(&self, name: &str) -> Option<String> {
        let name = crate::intent_engine::own_view_name(&crate::intent_engine::strip_close_fillers(&name.to_lowercase()));
        if name.trim().len() < 3 {
            return None;
        }
        let mut closed = crate::hud_dock::close_named(&name);
        if closed.is_empty() {
            closed.extend(crate::jai_views::close_panel(&name).map(str::to_string));
        }
        if closed.is_empty() {
            if let Ok(out) = self.widgets.close_window(&name) {
                self.focus.forget_jai_window(&name);
                closed.push(out);
            }
        }
        (!closed.is_empty()).then(|| format!("Closed: {}", closed.join(", ")))
    }

    /// The call that closes what "it" means, when that is something of his still up.
    fn own_thing_to_close(&self) -> Option<(&'static str, Value)> {
        let close = |id: String| ("hud_board", json!({ "action": "close", "target": id }));
        let page = gui::far::on_the_page();
        if page {
            if let Some(id) = gui::far::there_last() {
                return Some(close(id));
            }
        }
        // A window of his that opened after all of that ("what did I miss?", 2026-12-23: "close
        // the window" went to Spotify). (One that came up with what is noted below is that thing.)
        if let Some((id, since)) = crate::hud_dock::newest_window().filter(|_| !page) {
            if self.focus.nothing_since(since.checked_sub(Duration::from_secs(2)).unwrap_or(since)) {
                return Some(close(id));
            }
        }
        let thing = self.focus.own_thing_is_latest().filter(|thing| !page || matches!(thing, OwnThing::Widget(_))).and_then(|thing| match thing {
            OwnThing::View(key) => gui::view_is_up(&key).then(|| ("configure_interface", json!({ key: false }))),
            OwnThing::Widget(id) => self.widgets.widgets().iter().any(|w| w.id == id).then(|| ("remove_widget", json!({ "id": id }))),
            // A panel opened within the last ten minutes and still up.
            OwnThing::Panel(id) => (crate::jai_views::panel_is_open(&id) && self.focus.own_thing_age().is_some_and(|age| age < Duration::from_secs(10 * 60)))
                .then(|| close(id.replace('_', " "))),
        });
        thing.or_else(|| {
            let id = self.focus.jai_window_is_latest().filter(|id| !page && self.widgets.find_window_named(id).is_some())?;
            Some(("close_native_window", json!({ "id": id })))
        })
    }

    /// "What's open?": what of his is up right now, by name, each thing once.
    fn whats_open(&self) -> String {
        let mut seen: Vec<String> = Vec::new();
        let mut named = |names: Vec<String>| -> Vec<String> {
            let fresh: Vec<String> = names.into_iter().filter(|n| !n.trim().is_empty() && !seen.contains(n)).collect();
            seen.extend(fresh.iter().cloned());
            fresh
        };
        let mut lines: Vec<String> = Vec::new();
        if let crate::hud_board::ScreenState::BoardActive { topic, block_count, .. } = crate::hud_board::screen_state() {
            lines.push(format!("The board is up on {topic}, with {block_count} block{}.", if block_count == 1 { "" } else { "s" }));
        }
        let views = named(crate::hud_dock::open_titles().into_iter().chain(self.widgets.windows().into_iter().map(|w| w.title)).collect());
        if !views.is_empty() {
            lines.push(format!("{}.", crate::briefing::join_and(&views)));
        }
        let widgets = named(self.widgets.widgets().into_iter().filter(|w| w.dock != crate::widgets::Dock::Away).map(|w| w.title).collect());
        if !widgets.is_empty() {
            lines.push(format!("On the widgets panel: {}.", crate::briefing::join_and(&widgets)));
        }
        if lines.is_empty() {
            return "Nothing of mine is open, Sir: no board, no blocks, no windows and no widgets.".to_string();
        }
        lines.join(" ")
    }

    /// "How long is left on the timer?": the latest timer, or else the latest stopwatch, off the
    /// widgets panel.
    /// `name`: which one ("the pizza timer"); without one of that name he says so, and what runs.
    fn timer_left(&self, name: &str) -> String {
        let now = crate::widgets::now_ms();
        let widgets = self.widgets.widgets();
        let named = |w: &&crate::widgets::DynamicWidgetSpec| w.id == name || w.title.to_lowercase().contains(name);
        let clocks_of = |all: bool| -> Vec<(i64, Option<i64>)> { widgets.iter().filter(|w| all || named(w)).filter_map(|w| crate::widgets::timer_state(&w.kind, now)).collect() };
        let clocks = clocks_of(name.is_empty());
        let running: Vec<String> = widgets
            .iter()
            .filter_map(|w| crate::widgets::timer_state(&w.kind, now)?.1.filter(|left| *left > 0).map(|left| format!("{} on the {}", spoken_span(left), w.title.to_lowercase())))
            .collect();
        if !name.is_empty() && clocks_of(false).is_empty() {
            let others = if running.is_empty() { String::new() } else { format!(" I have {}.", crate::briefing::join_and(&running)) };
            return match name {
                "focus" => "No focus session is running, Sir.".to_string(),
                "stopwatch" => "No stopwatch is running, Sir.".to_string(),
                _ => format!("There's no {name} timer, Sir.{others}"),
            };
        }
        if let (true, [first @ .., last]) = (name.is_empty() && running.len() > 1, running.as_slice()) {
            return format!("{} timers, Sir: {} and {last}.", running.len(), first.join(", "));
        }
        match clocks.iter().rev().find(|(_, left)| left.is_some()).or(clocks.last()) {
            None => "There's no timer on the panel, Sir.".to_string(),
            Some((_, Some(left))) if *left <= 0 => "The timer has finished, Sir.".to_string(),
            Some((_, Some(left))) => format!("{} left on the timer, Sir.", spoken_span(*left)),
            Some((elapsed, None)) => format!("The stopwatch is at {}, Sir.", spoken_span(*elapsed)),
        }
    }

    /// What is his right now: the interface, his windows, widgets and panels, the mixer's change count.
    pub(crate) fn snapshot(&self) -> crate::undo::Snapshot {
        crate::undo::Snapshot {
            interface: self.config.read(|c| c.interface.clone()),
            windows: self.widgets.windows(),
            widgets: self.widgets.widgets(),
            volume_changes: crate::audio_mixer::changes(),
            volume_undoable: crate::audio_mixer::can_undo(),
            panels: crate::jai_views::open_panels(),
            file: self.focus.last_file(),
        }
    }

    /// A change taken back, on his word or when the while it was to last is over
    /// (`later::backs_due`): of the interface only what is still as the change `made` it (what Sir
    /// changed since stays his).
    pub(crate) async fn take_back(&self, mut step: crate::undo::Step, made: &crate::interface::InterfaceSettings) -> Result<String, String> {
        step.interface = step.interface.and_then(|was| crate::undo::interface_back(&was, made, &self.config.read(|c| c.interface.clone())));
        if !step.takes_something_back() {
            return Err("it was changed since, and stays as it is".to_string());
        }
        self.carry_back(step).await
    }

    /// "Undo that": the last change of his own, taken back (`undo`). With nothing noted, an
    /// edit of the file the conversation is about is still undone the old way.
    /// `within`: only a change that recent ("that's not what I said" means the request just
    /// misheard, never an older one; nor a file edit).
    async fn undo_last(&self, within: Option<Duration>) -> Result<String, String> {
        crate::undo::arrived().await;
        let step = match within {
            Some(max) => crate::undo::take_within(max),
            None => crate::undo::take(),
        };
        let Some(mut step) = step else {
            if within.is_some() {
                return Err("Nothing of mine to take back: nothing changed on that request.".to_string());
            }
            if self.focus.last_file().is_some() {
                let quietly = json!({ "preview": "none" });
                return self.after_file_write(file_ops::undo_tool(&quietly, self.focus.last_file()).await, &quietly).map(|out| format!("Undone: that edit is undone. {out}"));
            }
            return Err("Nothing of mine to take back: the last change is too long ago, or there was none.".to_string());
        };
        match step.made.take() {
            Some(made) => self.take_back(step, &made).await,
            None => self.carry_back(step).await,
        }
    }

    /// Carries out a way back (`undo`): the interface, his windows and widgets, then its calls.
    async fn carry_back(&self, step: crate::undo::Step) -> Result<String, String> {
        crate::undo::set_undoing(true);
        let mut said: Vec<String> = Vec::new();
        if let Some(settings) = step.interface {
            self.config.update(|c| c.interface = settings);
            gui::show();
            gui::refresh();
        }
        let back = self.widgets.put_back(step.windows, step.widgets);
        if !back.is_empty() {
            gui::sync_windows();
            gui::refresh();
            said.push(format!("Back: {}.", back.join(", ")));
        }
        let mut failed = None;
        for (tool, args) in step.calls {
            let outcome = Box::pin(self.execute(tool, &args)).await;
            if !outcome.success {
                failed = Some(outcome.output.trim_start_matches("Error: ").to_string());
                break;
            }
            said.push(outcome.output);
        }
        crate::undo::set_undoing(false);
        match failed {
            Some(why) => Err(format!("I could not take all of it back: {why}")),
            // (A step that only calls another way back says what that one took back.)
            None if step.done.is_empty() => Ok(said.join(" ")),
            None => Ok(format!("Undone: {}. {}", step.done, said.join(" ")).trim().to_string()),
        }
    }

    fn configure_interface(&self, args: &Value) -> Result<String, String> {
        let current = self.config.read(|c| c.interface.clone());
        interface::configure(&current, args).and_then(|done| {
            if done.settings != current {
                self.config.update(|c| c.interface = done.settings.clone());
            }
            if bool_arg(args, "open_settings") == Some(true) {
                gui::open_interface_settings();
            }
            crate::hud_feel::apply(args);
            // "Subtitles on", "show my words" while the privacy lock is on: Sir's explicit word
            // that he wants to see what is heard (it stays hidden under the lock otherwise).
            if bool_arg(args, "subtitles") == Some(true) || bool_arg(args, "live_words") == Some(true) {
                crate::listening_lock::show_asked();
            }
            if let Some(open) = bool_arg(args, "text_console") {
                gui::set_text_console(open);
            }
            if let Some(open) = bool_arg(args, "history") {
                gui::show_history(open);
            }
            if let Some(open) = bool_arg(args, "core_view") {
                gui::core_command(crate::holo_mind::CoreCommand::Open(open));
            }
            if let Some(open) = bool_arg(args, "feature_lab") {
                gui::show_features(open);
            }
            if let Some(open) = bool_arg(args, "theme_studio") {
                gui::show_theme_studio(open);
            }
            if let Some(open) = bool_arg(args, "mixer_view") {
                gui::show_mixer(open);
            }
            if let Some(cmd) = interface::core_command(args) {
                gui::core_command(cmd);
            }
            if let Some(mode) = str_arg(args, &["hud_view"]).and_then(crate::hud_dock::HudViewMode::parse) {
                crate::hud_dock::request_view(mode);
            }
            match done.window {
                Some(command) => gui::window_command(command)?,
                // Restyling brings the HUD up so Sir sees the result.
                None => gui::show(),
            }
            Ok(done.summary)
        })
    }

    /// `control_jai_interface`: the orb, the text and the window, each resized live.
    /// The window picks the new settings up on its next frame.
    fn control_interface(&self, args: &Value) -> Result<String, String> {
        let current = self.config.read(|c| c.interface.clone());
        let done = interface::control(&current, args)?;
        if done.settings != current {
            self.config.update(|c| c.interface = done.settings.clone());
        }
        if let Some((width, height)) = done.window_size {
            gui::set_window_size(width, height)?;
        }
        // Sir sees the result: the HUD comes up (a no-op when it is already in front).
        gui::show();
        gui::refresh();
        Ok(done.summary)
    }

    /// `control_orb_mode`: pure orb mode (only the 3D orb, floating), its size, corner, monitor
    /// and opacity. The HUD window re-shapes itself on its next frame.
    fn orb_mode(&self, args: &Value) -> Result<String, String> {
        let current = self.config.read(|c| c.interface.clone());
        let done = interface::control_orb_mode(&current, args)?;
        if done.settings != current {
            self.config.update(|c| c.interface = done.settings.clone());
        }
        gui::show();
        gui::refresh();
        Ok(done.summary)
    }

    /// A window action on the HUD itself: only when Sir named JAI ("maximize JAI",
    /// "fullscreen yourself"), or to leave a full screen JAI himself is in.
    fn hud_window(&self, action: WindowAction) -> Result<String, String> {
        let args = match action {
            WindowAction::Fullscreen => json!({ "fullscreen": true }),
            WindowAction::ExitFullscreen => json!({ "fullscreen": false }),
            WindowAction::Minimize => json!({ "window": "minimize" }),
            WindowAction::Maximize => json!({ "window": "maximize" }),
            WindowAction::Restore => json!({ "window": "restore" }),
            WindowAction::Focus => json!({ "window": "show" }),
            WindowAction::Close | WindowAction::CloseTab => json!({ "window": "hide" }),
            WindowAction::SnapLeft => json!({ "window": "left" }),
            WindowAction::SnapRight => json!({ "window": "right" }),
            WindowAction::SnapTop | WindowAction::SnapBottom => json!({ "window": "center" }),
            WindowAction::SnapTopLeft => json!({ "window": "top_left" }),
            WindowAction::SnapTopRight => json!({ "window": "top_right" }),
            WindowAction::SnapBottomLeft => json!({ "window": "bottom_left" }),
            WindowAction::SnapBottomRight => json!({ "window": "bottom_right" }),
            WindowAction::Bigger => json!({ "window": "bigger" }),
            WindowAction::Smaller => json!({ "window": "smaller" }),
            WindowAction::MinimizeAll | WindowAction::ShowDesktop => return Err("That acts on the whole desktop, not on me.".into()),
            _ => return Err("That I do with the windows of your programs, Sir, not with my own.".into()),
        };
        self.configure_interface(&args)
    }

    /// A window action on an app. A name Sir said wins; otherwise the conversation focus decides:
    /// the app it is about, then the window Sir was working in before this request, then the one
    /// he is in now. Never JAI himself.
    async fn window_action(&self, action: WindowAction, named: Option<&str>) -> Result<String, String> {
        if action.is_global() {
            return winctl::manage(action, WindowTarget::Active).await;
        }
        if let Some(name) = named.filter(|n| !focus::is_pronoun(n)) {
            let out = winctl::manage(action, WindowTarget::Named(name.to_string())).await;
            if out.is_ok() {
                if action == WindowAction::Close {
                    self.focus.forget_app(name);
                } else {
                    self.focus.note_app(name);
                }
            }
            return out;
        }
        let this = named.is_some_and(|n| self.in_front(n));
        let mut last_err = "There is no window to act on.".to_string();
        for target in self.focus.window_targets().into_iter().filter(|t| !this || !matches!(t, WindowTarget::Focus(_))) {
            info!("[FOCUS] {action:?} → {}", target.describe());
            match self.manage_waiting(action, &target).await {
                Ok(out) => {
                    if let (WindowAction::Close, WindowTarget::Focus(app)) = (action, &target) {
                        self.focus.forget_app(app);
                    }
                    return Ok(out);
                }
                // The conversation is about this app: never act on some other window instead.
                Err(e) if matches!(target, WindowTarget::Focus(_)) => return Err(e),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Whether `named` is "this window": the one in front, whatever was spoken of before. (Not
    /// what he opened a moment ago, whose window is still on its way.)
    fn in_front(&self, named: &str) -> bool {
        (named.starts_with("this ") || named.starts_with("dies")) && self.focus.focused_app_age().is_none_or(|age| age > Duration::from_secs(20))
    }

    /// Right after "open Discord" its window may still be on its way: wait a few seconds for it.
    async fn manage_waiting(&self, action: WindowAction, target: &WindowTarget) -> Result<String, String> {
        let just_opened = matches!(target, WindowTarget::Focus(_)) && self.focus.focused_app_age().is_some_and(|a| a < Duration::from_secs(20));
        let deadline = Instant::now() + Duration::from_secs(if just_opened { 8 } else { 0 });
        loop {
            match winctl::manage(action, target.clone()).await {
                Err(e) if e.starts_with("No open window") && Instant::now() < deadline => tokio::time::sleep(Duration::from_millis(500)).await,
                other => return other,
            }
        }
    }

    /// Opens a program (`monitor`: to stand there). Where none has that name, his "yes" opens the
    /// one he is asked about.
    async fn open_app(&self, app: &str, args: &[String], monitor: Option<u64>) -> Result<String, String> {
        let opened = apps::open(app, args).await;
        match &opened {
            // ("Open my mail": "close it" means Thunderbird then.)
            Ok(said) => self.focus.note_opened(apps::taken_as(said).unwrap_or(app)),
            Err(e) => {
                if let Some(name) = apps::suggested(e) {
                    let there = monitor.map(|n| format!(" on monitor {n}")).unwrap_or_default();
                    crate::did_you_mean::offer_order(&format!("open {app}{there}"), &format!("open {name}{there}"));
                }
            }
        }
        opened
    }

    /// Closes a program (`force`, `kill`: as `apps::close`). Where a window of it stays open, his
    /// yes ends it.
    async fn close_app(&self, app: &str, args: &Value) -> Result<String, String> {
        let out = apps::close(app, bool_arg(args, "force").unwrap_or(true), bool_arg(args, "kill").unwrap_or(false)).await?;
        if out.ends_with(apps::BY_FORCE) {
            self.focus.note_offer(focus::PendingOffer { tool: "close_application".into(), args: json!({ "app_name": app, "kill": true, "reopen": args["reopen"] }), terminate: None });
        } else {
            self.focus.forget_app(app);
            // ("Open it again", however short it was in front.)
            crate::screen_time::note_recent(&apps::display_name(app));
        }
        Ok(out)
    }

    /// Closed (where it runs), then opened anew.
    async fn restart_app(&self, app: &str, args: &Value) -> Result<String, String> {
        match self.close_app(app, args).await {
            Err(e) if !e.contains("doesn't appear to be running") => Err(e),
            Ok(asks) if asks.ends_with(apps::BY_FORCE) => Ok(asks),
            _ => apps::open(app, &[]).await.map(|_| format!("Restarted {}.", apps::display_name(app))).inspect(|_| self.focus.note_opened(app)),
        }
    }

    /// "Close it": the tab of a website just opened, the app the conversation is about (quit, or
    /// only its window where he said `window`: "this window"), otherwise the window Sir was
    /// working in. `args`: as `close_app` ("force quit it").
    async fn close_focused(&self, window: Option<&str>, args: &Value) -> Result<String, String> {
        // (Said on his page, where Sir does not see what stands in front at the PC: the view he has just put away is meant,
        // or one he calls "this window".)
        let app = || self.focus.focused_app().is_some_and(|a| a != "browser" && a != "explorer");
        if gui::far::on_the_page() && (window.is_some() || self.focus.own_thing_is_latest().is_some() || !app() && !self.focus.website_is_latest()) {
            return Err("It is closed already, Sir.".into());
        }
        if self.focus.website_is_latest() && !window.is_some_and(|w| self.in_front(w)) {
            if let Ok(out) = winctl::manage(WindowAction::CloseTab, WindowTarget::Focus("browser".into())).await {
                self.focus.forget_app("browser");
                return Ok(format!("{out} (the tab that was just opened)"));
            }
        }
        if window.is_none() {
            if let Some(app) = self.focus.focused_app().filter(|a| a != "browser" && a != "explorer") {
                return self.close_app(&app, args).await;
            }
        }
        self.window_action(WindowAction::Close, window).await
    }

    /// The folder of the file the conversation is about.
    fn focus_dir(&self) -> Option<PathBuf> {
        self.focus.last_file().map(|p| if p.is_dir() { p.clone() } else { p.parent().map(|d| d.to_path_buf()).unwrap_or(p) })
    }

    /// After a file write the file is the conversation focus and its diff appears in the HUD
    /// (`preview`: panel = a widget card (default), window = a separate window, none).
    fn after_file_write(&self, result: Result<EditOutcome, String>, args: &Value) -> Result<String, String> {
        let outcome = result?;
        self.focus.note_file(&outcome.path);
        let name = outcome.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let shown = outcome.path.display().to_string();
        let preview = match str_arg(args, &["preview"]).unwrap_or("panel").to_lowercase().as_str() {
            "none" | "off" | "false" | "no" => Ok(String::new()),
            "window" | "separate" | "new_window" if gui::windows_supported() => self
                .widgets
                .spawn_window(&json!({
                    "id": "file_edit", "title": format!("Edit: {name}"), "content_title": shown, "code": outcome.diff,
                    "language": "diff", "replace_content": true, "width": 680, "height": 480,
                }))
                .inspect(|_| gui::sync_windows()),
            _ => self
                .widgets
                .create_or_update(&json!({
                    "id": "file_edit_preview", "type": "MarkdownNoteCard", "title": format!("EDIT // {name}"),
                    "markdown": format!("`{shown}`\n```diff\n{}\n```", outcome.diff),
                }))
                .inspect(|_| gui::refresh()),
        };
        if let Err(e) = preview {
            warn!("[FILES] Diff preview failed: {e}");
        }
        Ok(outcome.summary)
    }

    /// `customize_hud_and_windows`: the main HUD (`target` hud) or JAI's extra windows (an id,
    /// a title, "last" or "all").
    fn customize(&self, args: &Value) -> Result<String, String> {
        let mut target = str_arg(args, &["target", "window", "window_id", "id"]).unwrap_or("hud").to_string();
        // "That window": the JAI window the conversation was last about.
        if matches!(target.as_str(), "focus" | "that" | "it") {
            target = self.focus.snapshot().last_active_jai_window_id.unwrap_or_else(|| "last".into());
        }
        let target = target.as_str();
        let hud = matches!(
            target.to_lowercase().as_str(),
            "hud" | "main" | "main hud" | "jai" | "yourself" | "interface" | "main window" | "the hud" | "gui"
        );
        if !hud {
            return self.widgets.style_window(target, args).inspect(|_| gui::sync_windows());
        }
        let mut hud_args = args.as_object().cloned().unwrap_or_default();
        hud_args.remove("target");
        self.configure_interface(&Value::Object(hud_args))
    }

    /// "Move Discord to monitor 2", "put the PC stats window on my left screen", "move yourself
    /// to the next monitor": JAI's own windows by id / title / live view, the HUD itself, or any
    /// application (named, or the one the conversation is about).
    async fn move_to_monitor(&self, args: &Value) -> Result<String, String> {
        let name = str_arg(args, &["app_or_window_name", "app_name", "window", "target_window", "name", "window_id"]).unwrap_or("it");
        // "Undo that": the windows where they stood (`undo::way_back`).
        if let Some(was) = args.get("back") {
            let stands = |all: &Value| serde_json::from_value(all.clone()).map_err(|e| e.to_string());
            let back = crate::aside::put_back(stands(was)?, stands(&args["left"])?).await?;
            return Ok(format!("{back} window{}.", if back == 1 { "" } else { "s" }));
        }
        let monitor = args.get("target_monitor").or_else(|| args.get("monitor")).cloned().unwrap_or_else(|| json!("next"));
        // "Move everything to the left monitor", "swap the left and the right monitor".
        if args.get("swap_with").is_some() || crate::windows_by_word::means_everything(name) {
            return crate::monitors::move_everything(monitor, args.get("swap_with").cloned()).await;
        }
        // The party lyrics ("move it to my third monitor" while they are up): the whole of that one.
        // (On the TV they are not what lies before him: there "them" means them, "it" a window.)
        let them = matches!(name.to_lowercase().as_str(), "them" | "these" | "those");
        if crate::party_lyrics::is_on() && (them || crate::party_lyrics::named(name) || crate::party_lyrics::here() && focus::is_pronoun(name)) {
            return crate::party_lyrics::to_monitor(&monitor);
        }
        if names_jai(name) || matches!(name.to_lowercase().as_str(), "hud" | "the hud" | "your hud" | "your window" | "your interface") {
            return self.move_hud(&monitor).await;
        }
        // One of JAI's windows: named ("the drive space window", "pc_stats"), or "it" right
        // after it was opened.
        let jai_window = if focus::is_pronoun(name) {
            self.focus.jai_window_is_latest().and_then(|id| self.widgets.find_window_named(&id))
        } else {
            self.widgets.find_window_named(name).filter(|w| {
                let n = name.to_lowercase();
                // "Discord" is never a JAI window, even one titled after it by accident.
                n.contains("window") || n.contains("fenster") || w.id == n.replace(' ', "_") || widgets::BlockKind::live_from_name(n.trim_end_matches(" window")).is_some()
            })
        };
        if let Some(w) = jai_window {
            let out = self.widgets.update_window(&json!({ "id": w.id, "monitor": monitor }))?;
            self.focus.note_jai_window(&w.id);
            gui::sync_windows();
            let index = self.widgets.find_window_named(&w.id).and_then(|w| w.monitor).unwrap_or(1);
            return Ok(format!("Moved your window '{}' to Monitor {index}. {out}", w.title));
        }
        // One of his windows by its title (the text console, a report, the system column):
        // "No open window matches 'Text Console'" was the answer on 2026-11-14. A program of
        // that name comes first.
        if !focus::is_pronoun(name) && apps::find_spec(name).is_none() {
            if let Some(done) = crate::own_windows::to_monitor(name, &monitor) {
                return done;
            }
        }
        if !focus::is_pronoun(name) {
            let out = monitors::move_app(WindowTarget::Named(name.to_string()), monitor).await?;
            self.focus.note_app(name);
            return Ok(out);
        }
        let mut last_err = "There is no window to move.".to_string();
        for target in self.focus.window_targets() {
            match monitors::move_app(target.clone(), monitor.clone()).await {
                Ok(out) => return Ok(out),
                Err(e) if matches!(target, WindowTarget::Focus(_)) => return Err(e),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// The HUD itself to another monitor ("move yourself to monitor 2").
    async fn move_hud(&self, monitor: &Value) -> Result<String, String> {
        #[cfg(windows)]
        use crate::win32 as wm;
        #[cfg(not(windows))]
        use crate::x11 as wm;
        let hwnd = gui::hud_hwnd();
        if hwnd == 0 {
            return Err("My HUD window is not open.".into());
        }
        let monitors = monitors::list();
        // As the desktop's background he is on every monitor: his emblem goes ("the other
        // monitor": the other than the one it stands on).
        if crate::wallpaper::in_use() {
            let on = gui::emblem_monitor(&self.config, &monitors);
            let index = monitors::resolve(monitor, on, &monitors).ok_or_else(|| format!("There is no monitor {monitor}."))?;
            return gui::send_emblem_to_monitor(&self.config, &monitors, index);
        }
        let current = wm::window_display_rect(hwnd).and_then(|r| monitors::monitor_at(&monitors, (r[0] + r[2]) / 2, (r[1] + r[3]) / 2));
        let index = monitors::resolve(monitor, current, &monitors).ok_or_else(|| format!("There is no monitor {monitor}."))?;
        // The fullscreen board (also one that spans every monitor) goes there as the
        // fullscreen board; only a plain window is moved like any other window.
        if gui::send_board_to_monitor(&self.config, index) {
            return Ok(format!("Moved the HUD to Monitor {index}."));
        }
        let m = monitors[index - 1].clone();
        #[cfg(windows)]
        {
            let display = crate::win32::DisplayInfo { rect: m.rect, work: m.work, primary: m.primary, device: m.name };
            crate::win32::call(move || {
                crate::win32::show_hud(hwnd);
                crate::win32::move_to_display(hwnd, &display)
            })
            .await??;
        }
        // (A plain window keeps its size, in the middle of that monitor.)
        #[cfg(not(windows))]
        {
            let (now, ..) = wm::window_state(hwnd).ok_or("My HUD window is not open.")?;
            wm::set_window_rect(hwnd, wm::spot_in(wm::Spot::Center, m.work, now))?;
        }
        gui::remember_placement(&self.config);
        Ok(format!("Moved the HUD to Monitor {index}."))
    }

    /// A protocol step: makes sure an application runs (launching it from its executable or
    /// name), then puts its window on a monitor — at a saved place and size, or keeping its
    /// size — and maximises it when asked.
    async fn place_app(&self, args: &Value) -> Result<String, String> {
        let app = str_arg(args, &["app_name", "app", "name"]).ok_or("place_application_window needs 'app_name'.")?.to_string();
        let monitor = args.get("monitor").cloned().unwrap_or(json!(1));
        #[cfg(windows)]
        {
            let target = WindowTarget::Named(app.clone());
            let find = |t: WindowTarget| crate::win32::call(move || crate::winctl::find_windows(&t).ok().and_then(|l| l.into_iter().next()));
            let mut window = find(target.clone()).await?;
            let mut launched = false;
            if window.is_none() {
                launched = true;
                match str_arg(args, &["exe_path"]).filter(|p| std::path::Path::new(p).exists()) {
                    Some(exe) => {
                        let exe = exe.to_string();
                        crate::win32::call(move || crate::win32::shell_execute(&exe, None, None)).await??;
                    }
                    None => {
                        self.open_app(&app, &[], monitor.as_u64()).await?;
                    }
                }
                let deadline = Instant::now() + Duration::from_secs(20);
                while window.is_none() && Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    window = find(target.clone()).await?;
                }
            }
            let w = window.ok_or_else(|| format!("{} did not open a window in time.", apps::display_name(&app)))?;
            // Windows that just opened settle (splash screens, restored sizes) before moving.
            if launched {
                tokio::time::sleep(Duration::from_millis(1200)).await;
            }
            let monitors = monitors::list();
            let wanted = monitors::resolve(&monitor, None, &monitors);
            // A saved monitor that is not connected now: the closest one there is.
            let index = wanted.unwrap_or_else(|| monitor.as_u64().map(|n| (n as usize).clamp(1, monitors.len().max(1))).unwrap_or(1));
            let m = monitors.get(index.saturating_sub(1)).cloned().ok_or("Windows reported no monitors.")?;
            let maximise = bool_arg(args, "maximized").or_else(|| bool_arg(args, "maximised")).unwrap_or(false);
            let num = |k: &str| args.get(k).and_then(Value::as_i64).map(|v| v as i32);
            let hwnd = w.hwnd;
            match (num("x"), num("y"), num("width"), num("height")) {
                (Some(x), Some(y), Some(width), Some(height)) => {
                    let [l, t, r, b] = m.work;
                    let width = width.min(r - l);
                    let height = height.min(b - t);
                    let rect = [(l + x).clamp(l, r - width), (t + y).clamp(t, b - height), width, height];
                    crate::win32::call(move || crate::win32::place_window(hwnd, rect, maximise)).await??;
                }
                _ => {
                    let display = crate::win32::DisplayInfo { rect: m.rect, work: m.work, primary: m.primary, device: m.name.clone() };
                    crate::win32::call(move || {
                        crate::win32::move_to_display(hwnd, &display)?;
                        if maximise {
                            crate::win32::show_window(hwnd, crate::win32::WindowCmd::Maximize);
                        }
                        Ok::<(), String>(())
                    })
                    .await??;
                }
            }
            self.focus.note_app(&app);
            let note = match wanted {
                None => format!(" (Monitor {} is not connected, so it went to Monitor {index})", monitor),
                Some(_) => String::new(),
            };
            Ok(format!("{} {} on Monitor {index}{}{note}.", if launched { "Opened" } else { "Placed" }, apps::display_name(&app), if maximise { ", maximised" } else { "" }))
        }
        // shortcut: KDE lets no program set another's place and size (only a KWin script could),
        // so a saved place keeps the window's own size there; upgrade if KWin offers a call for it.
        #[cfg(not(windows))]
        {
            let mut target = WindowTarget::Named(app.clone());
            // (Under KDE until its window is there, at most 20 s; elsewhere 2 s.)
            let shown = |target: &WindowTarget| crate::plasma::available() && crate::winctl::kde_windows(target).is_ok();
            if !shown(&target) {
                let said = self.open_app(&app, &[], monitor.as_u64()).await?;
                // ("Put my mail on the left": Thunderbird's window.)
                if let Some(name) = apps::taken_as(&said) {
                    target = WindowTarget::Named(name.to_string());
                }
                let deadline = Instant::now() + Duration::from_secs(if crate::plasma::available() { 20 } else { 2 });
                while !shown(&target) && Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
            let out = monitors::move_app(target.clone(), monitor).await?;
            if bool_arg(args, "maximized").or_else(|| bool_arg(args, "maximised")).unwrap_or(false) {
                winctl::manage(WindowAction::Maximize, target.clone()).await?;
            }
            self.focus.note_app(if let WindowTarget::Named(name) = &target { name } else { &app });
            Ok(out)
        }
    }

    /// run / capture / list / create / delete. Returns the result and (modality, state,
    /// shutdown) effects of the steps that ran.
    async fn protocols_tool(&self, args: &Value) -> (Result<String, String>, (bool, bool, bool)) {
        let action = str_arg(args, &["action"]).unwrap_or("run").to_lowercase().replace([' ', '-'], "_");
        let name = str_arg(args, &["protocol_name", "name", "protocol"]).unwrap_or("");
        let mut effects = (false, false, false);
        let result = match action.as_str() {
            "capture_current_workspace" | "capture" | "save_workspace" | "snapshot" | "capture_workspace" | "save_current_setup" => {
                if name.is_empty() {
                    Err("Which name should the protocol get?".to_string())
                } else {
                    let apps = tokio::task::spawn_blocking(protocols::scan_workspace).await.unwrap_or_default();
                    let jai = self.widgets.windows();
                    let music = self.music.last_played();
                    let steps = protocols::workspace_steps(&apps, &jai, music.as_ref());
                    let summary: Vec<String> = apps.iter().map(|a| format!("{} on Monitor {}{}", apps::display_name(&a.process), a.monitor, if a.maximized { " (maximised)" } else { "" })).collect();
                    // (One he has keeps its phrases, its starts and its conditions.)
                    self.protocols
                        .save(Protocol {
                            name: name.to_string(),
                            description: str_arg(args, &["description"]).map(String::from).unwrap_or_else(|| format!("Captured workspace: {}.", summary.join(", "))),
                            steps,
                            ..self.protocols.get(name).unwrap_or_default()
                        })
                        .map(|p| {
                            // (A desk layout just kept is his by its name at once: "the
                            // standard layout" a moment later is this one, not the HUD's.)
                            crate::kit_screen::sync_layouts(self);
                            format!(
                                "Saved the current workspace as the {} ({} steps): {}{}{}.",
                                protocols::display_name(&p.name),
                                p.steps.len(),
                                if summary.is_empty() { "no application windows".to_string() } else { summary.join(", ") },
                                if jai.iter().any(|w| !w.live_kinds().is_empty()) { ", plus my live windows" } else { "" },
                                music.map(|m| format!(", and {} playing", m.name)).unwrap_or_default()
                            )
                        })
                }
            }
            run if protocols::RUNS.contains(&run) => match self.protocols.get(name) {
                None => Err(self.no_protocol(name)),
                Some(p) => {
                    // Every step starts at once (Sir, 2026-12-03), his own words too when the fast
                    // path knows them; "wait 10 seconds" holds back what follows it. A question, or
                    // words only the language model understands, follow as if he had said them.
                    let due = self.protocols.due(&p, !p.next.is_empty() && crate::music::is_playing().await);
                    let (mut phases, told) = protocols::phases(&due, args["message"] == true);
                    let because = str_arg(args, &["because"]);
                    if let Some(news) = because.filter(|_| told) {
                        let _ = self.stark.events.send(crate::stark::StarkEvent::Alert(news.to_string()));
                    }
                    // Its one line, when no turn of his says it: set off by a time or a rule, or by
                    // RUN NOW in its window. (Set off by a sound, `quiet`: not a word of his own;
                    // none at all when he switched its line off.)
                    if !p.quiet && ((because.is_some() && args["quiet"] != true) || args["announce"] == true) {
                        let _ = self.stark.events.send(crate::stark::StarkEvent::Say(protocols::activating(&p.name)));
                    }
                    let (_, steps, orders) = phases.remove(0);
                    let later: String = phases.iter().map(|(wait, steps, orders)| format!("\nAfter {} s more: {}.", wait.as_secs(), steps.iter().map(protocols::Step::words).chain(orders.iter().cloned()).collect::<Vec<_>>().join(", "))).collect();
                    if !phases.is_empty() {
                        protocols::after_its_pauses(self, p.name.clone(), phases, None);
                    }
                    let p = Protocol { steps, ..p };
                    // Steps on different things (each app, the music, JAI's own windows)
                    // run side by side; steps on the same thing keep their order.
                    let stages = protocols::plan(&p.steps);
                    let abreast = stages.iter().map(Vec::len).max().unwrap_or(1);
                    info!("[PROTOCOL] Engaging '{}' ({} steps, up to {abreast} side by side)", p.name, p.steps.len());
                    let started = std::time::Instant::now();
                    let mut outcomes: Vec<Option<ToolOutcome>> = p.steps.iter().map(|_| None).collect();
                    for stage in stages {
                        match stage.as_slice() {
                            [lane] if lane.len() == 1 => {
                                let step = &p.steps[lane[0]];
                                outcomes[lane[0]] = Some(Box::pin(self.execute(&step.tool, &step.args)).await);
                            }
                            lanes => {
                                let lanes = lanes.iter().map(|lane| lane.iter().map(|i| (*i, p.steps[*i].tool.clone(), p.steps[*i].args.clone())).collect()).collect();
                                for (index, outcome) in crate::hyper_cortex::run_lanes(self.clone(), lanes).await {
                                    outcomes[index] = Some(outcome);
                                }
                            }
                        }
                    }
                    info!("[PROTOCOL] '{}' ran in {} ms", p.name, started.elapsed().as_millis());
                    let mut lines = Vec::new();
                    let mut failed = 0;
                    for (step, outcome) in p.steps.iter().zip(outcomes) {
                        let Some(outcome) = outcome else {
                            failed += 1;
                            lines.push(format!("FAIL {}: the step stopped unexpectedly", step.tool));
                            continue;
                        };
                        effects.0 |= outcome.modality_changed;
                        effects.1 |= outcome.state_changed;
                        effects.2 |= outcome.shutdown_requested;
                        if !outcome.success {
                            failed += 1;
                        }
                        let first = outcome.output.lines().next().unwrap_or("").chars().take(120).collect::<String>();
                        lines.push(format!("{} {}: {first}", if outcome.success { "OK" } else { "FAIL" }, step.tool));
                    }
                    let then = (if orders.is_empty() { String::new() } else { format!("\nThen: {}.", orders.join(", then ")) }) + &later;
                    if !orders.is_empty() {
                        let _ = self.stark.events.send(crate::stark::StarkEvent::RunMacro { name: format!("{} protocol", p.name), steps: orders.clone(), quiet: true });
                    }
                    let summary = if p.steps.is_empty() {
                        format!("{} engaged.{then}", protocols::display_name(&p.name))
                    } else {
                        format!(
                            "{} engaged ({} of {} steps succeeded). {}\n{}{then}",
                            protocols::display_name(&p.name),
                            p.steps.len() - failed,
                            p.steps.len(),
                            protocols::choreography(&p),
                            lines.join("\n")
                        )
                    };
                    if failed == p.steps.len() && orders.is_empty() && later.is_empty() { Err(summary) } else { Ok(summary) }
                }
            },
            "list" | "show" => Ok(self
                .protocols
                .list()
                .iter()
                .map(|p| {
                    format!(
                        "- {} protocol: {} ({} steps{})",
                        p.name,
                        if p.description.is_empty() { "custom routine" } else { &p.description },
                        p.steps.len(),
                        if p.trigger_phrases.is_empty() { String::new() } else { format!("; also \"{}\"", p.trigger_phrases.join("\", \"")) }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")),
            "describe" | "explain" | "steps" => self.protocols.get(name).map(|p| protocols::described(&p)).ok_or_else(|| self.no_protocol(name)),
            // "Edit the gaming protocol": its window, with it on the form (a new one by that name
            // when there is none yet: "create a protocol called movie night").
            "edit" | "open" | "open_editor" => {
                crate::gui::show_protocols(Some(name));
                Ok(match self.protocols.get(name) {
                    Some(p) => format!("Here is the {}, Sir: change what you like.", protocols::display_name(&p.name)),
                    None => format!("A new protocol called {name}, Sir. Tell me its steps, or add them in the window."),
                })
            }
            "add_step" | "add_steps" | "remove_step" | "rename" | "update" | "change" => match self.protocols.get(name) {
                None => Err(self.no_protocol(name)),
                Some(was) => protocols::edit(&was, &action, args).and_then(|(p, line)| {
                    if self.protocols.get(&p.name).is_some_and(|other| other.name != was.name) {
                        return Err(format!("There is a {} already, Sir.", protocols::display_name(&p.name)));
                    }
                    let saved = self.protocols.save(p)?;
                    if saved.name != was.name {
                        self.protocols.delete(&was.name);
                    }
                    Ok(line)
                }),
            },
            "create" | "save" | "add" => {
                let list = |key: &str| -> Vec<String> {
                    args.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
                };
                // (In one sentence of his, it names itself.)
                let p = match str_arg(args, &["sentence"]).and_then(crate::conditions::protocol_of) {
                    Some(p) => Protocol { name: crate::conditions::name_for(&p, &self.protocols), ..p },
                    None => Protocol {
                        name: name.to_string(),
                        description: str_arg(args, &["description"]).unwrap_or("").to_string(),
                        trigger_phrases: list("trigger_phrases"),
                        steps: protocols::parse_steps(args),
                        ..Protocol::default()
                    },
                };
                self.protocols.save(p).map(|p| format!("Done, Sir. The {} is saved.", protocols::display_name(&p.name)))
            }
            "delete" | "remove" => {
                if self.protocols.delete(name) {
                    Ok(format!("Deleted the {name} protocol."))
                } else {
                    Err(self.no_protocol(name))
                }
            }
            other => Err(format!("Unknown protocols action '{other}' (run, list, describe, edit, create, add_step, remove_step, rename, update, delete).")),
        };
        (result, effects)
    }

    /// "No protocol called 'x'. Known protocols: …"
    fn no_protocol(&self, name: &str) -> String {
        format!("No protocol called '{name}'. Known protocols: {}.", self.protocols.list().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "))
    }

    async fn media(&self, args: &Value) -> Result<String, String> {
        let action = str_arg(args, &["action"]).unwrap_or("").to_lowercase();
        let level = int_arg(args, "level");
        match action.as_str() {
            "jai_faster" | "jai_slower" | "set_jai_speed" | "speak_faster" | "speak_slower" => {
                let current = f32::from_bits(self.voice_speed.load(Ordering::Relaxed));
                let next = match action.as_str() {
                    "set_jai_speed" => level.map(|l| l as f32 / 100.0).unwrap_or(current),
                    a if a.ends_with("faster") => current + 0.15,
                    _ => current - 0.15,
                }
                .clamp(0.6, 1.8);
                self.voice_speed.store(next.to_bits(), Ordering::Relaxed);
                self.config.update(|c| c.kokoro_speed = (next * 100.0).round() / 100.0);
                Ok(format!("JAI now speaks at {:.0}% speed.", next * 100.0))
            }
            "set_jai_accent" => {
                let accent = crate::phonemizer::set_accent(str_arg(args, &["accent"]).unwrap_or("")).ok_or("JAI has a British, an American and a Scottish accent.")?;
                self.config.update(|c| c.voice_accent = accent.into());
                Ok(format!("JAI now speaks English with his {}{} accent.", accent[..1].to_uppercase(), &accent[1..]))
            }
            "jai_louder" | "jai_quieter" | "set_jai_volume" | "voice_louder" | "voice_quieter" => {
                let current = self.voice_volume.load(Ordering::Relaxed);
                let next = match action.as_str() {
                    "set_jai_volume" => level.unwrap_or(current as i64).clamp(0, 200) as u8,
                    a if a.ends_with("louder") => current.saturating_add(20).min(200),
                    _ => current.saturating_sub(20).max(10),
                };
                self.voice_volume.store(next, Ordering::Relaxed);
                crate::headset::keep_loudness(&self.config, next);
                Ok(format!("JAI voice loudness set to {next}%."))
            }
            // A volume for one app, or a level with a sign ("-50" is a step down, never the
            // level 0): the mixer's, which knows both. So is "mute": all the sound, every output
            // (the mute key only toggled the default one).
            "set_volume" | "volume" | "set" | "volume_up" | "volume_down" | "mute" | "unmute"
                if matches!(action.as_str(), "mute" | "unmute") || str_arg(args, &["app", "app_name", "application", "target"]).is_some() || args.get("level").is_some_and(|l| crate::audio_mixer::signed_step(l).is_some()) =>
            {
                let mut mixer = args.clone();
                mixer["action"] = json!(match action.as_str() {
                    "volume_up" | "volume_down" | "mute" | "unmute" => action.as_str(),
                    _ => "set",
                });
                if matches!(action.as_str(), "volume_up" | "volume_down") {
                    mixer["delta"] = json!(level.unwrap_or(10));
                    if let Some(m) = mixer.as_object_mut() {
                        m.remove("level");
                    }
                }
                crate::audio_mixer::tool(&mixer).await
            }
            _ => match MediaAction::parse(&action, level) {
                Some(a) => media::execute(a).await,
                None => Err(format!("Unknown media action '{action}' (set_volume needs a 'level').")),
            },
        }
    }

    /// Write → test → save: the script must run cleanly once before it becomes a skill.
    async fn create_persistent_skill(&self, args: &Value) -> Result<String, String> {
        let name = str_arg(args, &["name"]).ok_or("create_persistent_skill needs 'name'.")?;
        let script = str_arg(args, &["script", "code"]).ok_or("create_persistent_skill needs 'script'.")?;
        let list = |key: &str| -> Vec<String> {
            args.get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        let skill = JaiSkill {
            name: name.to_string(),
            title: str_arg(args, &["title"]).unwrap_or("").to_string(),
            description: str_arg(args, &["description"]).unwrap_or("Custom skill").to_string(),
            trigger_phrases: list("trigger_phrases"),
            parameters: args.get("parameters").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
            runtime: crate::skills::normalize_runtime(str_arg(args, &["language", "runtime"]).unwrap_or("")),
            script: script.to_string(),
            usage_count: 0,
            last_output: String::new(),
            updated_at: String::new(),
        };
        let test_args = args.get("test_args").cloned().unwrap_or_else(|| json!({}));
        let needs_input = skill.parameters.iter().any(|p| p.required && test_args.get(&p.name).is_none())
            || (script.contains("{{") && test_args.as_object().is_none_or(|o| o.is_empty()));
        let test = if needs_input {
            "not test-run (it needs parameters)".to_string()
        } else {
            match self.skills.test_run(&skill, &test_args).await {
                Ok(out) => format!("test run OK:\n{}", out.chars().take(800).collect::<String>()),
                Err(e) => return Err(format!("The test run failed, so the skill was NOT saved. Fix the script and try again. {e}")),
            }
        };
        let saved = self.skills.save(&skill).map_err(|e| e.to_string())?;
        Ok(format!("Learned skill '{}' ({}, {}); it is now the tool skill_{}. {test}", saved.name, saved.title, saved.runtime, saved.name))
    }

    async fn create_skill(&self, args: &Value) -> Result<String, String> {
        let name = str_arg(args, &["name"]).ok_or("create_skill needs 'name'.")?;
        let script = str_arg(args, &["script", "code"]).ok_or("create_skill needs 'script'.")?;
        let list = |key: &str| -> Vec<String> {
            args.get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        let parameters: Vec<SkillParameter> = args
            .get("parameters")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let saved = self
            .skills
            .save(&JaiSkill {
                name: name.to_string(),
                title: str_arg(args, &["title"]).unwrap_or("").to_string(),
                description: str_arg(args, &["description"]).unwrap_or("Custom skill").to_string(),
                trigger_phrases: list("trigger_phrases"),
                parameters,
                runtime: String::new(),
                script: script.to_string(),
                usage_count: 0,
                last_output: String::new(),
                updated_at: String::new(),
            })
            .map_err(|e| e.to_string())?;
        if bool_arg(args, "run_immediately").unwrap_or(true) && saved.parameters.iter().all(|p| !p.required) {
            match self.skills.execute(&saved.name, &json!({})).await {
                Ok(out) => Ok(format!("Learned skill '{}' and ran it. Output:\n{out}", saved.name)),
                Err(e) => Ok(format!("Learned skill '{}', but the first run reported: {e}", saved.name)),
            }
        } else {
            Ok(format!("Learned skill '{}' ({}).", saved.name, saved.title))
        }
    }
}

fn pc_tool_definitions() -> Vec<Value> {
    vec![
        json!({"type": "function", "function": {
            "name": "open_application",
            "description": "Open any installed application, folder or file (e.g. browser = Sir's default web browser, spotify, discord, chrome, vs code, steam, explorer, terminal, calculator, downloads folder). Call it whenever Sir asks to open, start or launch something. Websites, channels and site searches: open_website.",
            "parameters": {"type": "object", "properties": {
                "app_name": {"type": "string", "description": "Application name, URL, folder or path"},
                "args": {"type": "array", "items": {"type": "string"}, "description": "Optional command-line arguments"}
            }, "required": ["app_name"]}
        }}),
        json!({"type": "function", "function": {
            "name": "close_application",
            "description": "Close a running application by name. app_name \"it\" = the app or website just discussed (a website's tab only).",
            "parameters": {"type": "object", "properties": {
                "app_name": {"type": "string"},
                "force": {"type": "boolean", "description": "End what stays without a window too (default true)"},
                "kill": {"type": "boolean", "description": "By force, unsaved work is lost: only when Sir says so"},
                "reopen": {"type": "boolean", "description": "Restart it: opened again once it is closed"}
            }, "required": ["app_name"]}
        }}),
        json!({"type": "function", "function": {
            "name": crate::close_apps::TOOL,
            "description": "Close all of Sir's open apps at once, except the ones he names or a few kept at random. Never the system, his sound, lights or J.A.I.",
            "parameters": {"type": "object", "properties": {
                "scope": {"type": "string", "enum": ["open_apps_only", "include_background_tasks"], "description": "Background tasks only when Sir asks for them"},
                "exclude_names": {"type": "array", "items": {"type": "string"}, "description": "Apps to keep open: names, kinds (browser, music, editor, terminal) or \"this one\" (the app in front)"},
                "exclude_random_count": {"type": "integer", "description": "Keep this many open apps at random; \"a few\" for two or three"},
                "force": {"type": "boolean", "description": "End what refuses to close (default false)"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": crate::stop_activity::TOOL,
            "description": "Stop: what J.A.I. himself is doing (his voice, party lyrics, focus sounds, an alarm, a Workshop job), every player too, or whichever is going on.",
            "parameters": {"type": "object", "properties": {
                "scope": {"type": "string", "enum": ["auto", "jai", "everything", "speech"], "description": "auto: read off what is going on; jai: his own doings, the music plays on; everything: his and every player; speech: his voice"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "window_management",
            "description": "Focus, minimise, maximise, true full screen (F11), exit full screen, restore, close, snap, make bigger / smaller an app's window, swap two windows (target_window and with), or minimise everything. target_window \"game\": the game that runs. Omit target_window for \"it\"/\"that\": the app or website just discussed, else the window Sir was working in — never yourself.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["focus", "minimize", "maximize", "fullscreen", "exit_fullscreen", "restore", "close", "close_tab", "snap_left", "snap_right", "snap_top", "snap_bottom", "snap_top_left", "snap_top_right", "snap_bottom_left", "snap_bottom_right", "bigger", "smaller", "nudge_left", "nudge_right", "nudge_up", "nudge_down", "half", "double", "wider", "narrower", "taller", "shorter", "on_top", "not_on_top", "swap", "minimize_all", "show_desktop"]},
                "target_window": {"type": "string", "description": "App or window title; omit for the app in focus"},
                "with": {"type": "string", "description": "for swap: the other window"},
                "except": {"type": "string", "description": "for minimize_all: the program that stays"}
            }, "required": ["action"]}
        }}),
        sites::tool_definition(),
        json!({"type": "function", "function": {
            "name": "media_and_volume_control",
            "description": "System volume (exact %), mute, media playback keys, or JAI's own voice: its loudness, speed and accent.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["set_volume", "volume_up", "volume_down", "mute", "unmute", "get_volume", "play_pause", "next_track", "prev_track", "stop", "jai_louder", "jai_quieter", "set_jai_volume", "jai_faster", "jai_slower", "set_jai_speed", "set_jai_accent"]},
                "level": {"type": "integer", "description": "0-100 for set_volume, 0-200 for set_jai_volume, 60-180 (percent) for set_jai_speed, step size for volume_up/down"},
                "accent": {"type": "string", "enum": ["british", "american", "scottish"], "description": "The accent JAI speaks English with, for set_jai_accent"}
            }, "required": ["action"]}
        }}),
        json!({"type": "function", "function": {
            "name": "get_system_status",
            "description": "Live CPU load, RAM, disk space and GPU temperature/VRAM.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "get_current_datetime",
            "description": "Current local date and time.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "run_shell_command",
            "description": "Run a PowerShell (Windows) or Bash (Linux) command and return its output (10 s timeout).",
            "parameters": {"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]}
        }}),
        json!({"type": "function", "function": {
            "name": "web_search",
            "description": "Search the live web (DuckDuckGo + Wikipedia + live weather) for news, weather, prices, people, facts or anything time-sensitive or uncertain. The best page is read automatically; answer with its concrete facts, numbers and dates.",
            "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}
        }}),
        json!({"type": "function", "function": {
            "name": "read_webpage",
            "description": "Fetch a web page and return its readable article text (up to 4,500 characters), e.g. a result URL from web_search.",
            "parameters": {"type": "object", "properties": {"url": {"type": "string"}}, "required": ["url"]}
        }}),
        interface::tool_definition(),
        interface::control_tool_definition(),
        interface::orb_mode_tool_definition(),
        crate::audio_mixer::tool_definition(),
        json!({"type": "function", "function": {
            "name": "undo_last_action",
            "description": "\"Undo that\", \"put it back\", \"revert that\": takes back the last thing YOU changed of your own (the HUD's look, layout or screens, a volume, a window or widget of yours that was closed or opened, the music you stopped, a file edit). One step, the latest. Never for another program's window or a message.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "recent_actions",
            "description": "\"What did you just do?\", \"what did you change?\", \"did you mute Discord?\": your own last actions as they really went. Never answer that from memory.",
            "parameters": {"type": "object", "properties": {"about": {"type": "string", "description": "Only what you did to this program or view (\"discord\", \"mixer\"); leave it out for everything."}}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "whats_new",
            "description": "\"What's new?\", \"any new features?\": what this build of you does that the last one did not.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "whats_open",
            "description": "\"What's open?\", \"what's on the board?\", \"which widgets are open?\": the board, blocks, windows and widgets of yours that are up right now, by name. programs true: Sir's own open programs (\"which programs are running?\", \"what's on the right monitor?\"). Never answer that from memory.",
            "parameters": {"type": "object", "properties": {"programs": {"type": "boolean"}, "monitor": {"type": "string"}}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "is_app_running",
            "description": "\"Is Firefox open?\", \"is Discord running?\", \"läuft Spotify?\": whether a program runs right now. Never answer that from memory.",
            "parameters": {"type": "object", "properties": {
                "app_name": {"type": "string", "description": "The program"}
            }, "required": ["app_name"]}
        }}),
        json!({"type": "function", "function": {
            "name": "timer_left",
            "description": "\"How long is left on the timer?\", \"what timers are running?\", \"what's the stopwatch at?\": read off the widgets panel. Never work that out yourself.",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "set_listening_mode",
            "description": "How YOU listen: wake_word (only a sentence with your name; \"only answer when I say your name\"), when_spoken_to (when you are addressed; \"listen if you are talked to\") or hands_free (\"switch to hands-free mode\").",
            "parameters": {"type": "object", "properties": {
                "mode": {"type": "string", "enum": ["wake_word", "when_spoken_to", "hands_free"]}
            }, "required": ["mode"]}
        }}),
        json!({"type": "function", "function": {
            "name": "customize_hud_and_windows",
            "description": "Restyle your main HUD (target \"hud\") or one of your extra windows (target = its id or title, \"last\" or \"all\"): theme (stark_gold, mono, arc_reactor, hot_rod, gamma, vibranium, neon_rose, ember, dusk, aurora, nebula, viper, graphite, gunmetal, black_gold, white_gold, war_machine) or an accent_color (a colour name or #RRGGBB), opacity 0.2-1.0, borderless, always_on_top, font_scale 0.8-1.6; for the HUD also compact (Mini-HUD) and layout.",
            "parameters": {"type": "object", "properties": {
                "target": {"type": "string"},
                "theme": {"type": "string"},
                "accent_color": {"type": "string"},
                "opacity": {"type": "number"},
                "borderless": {"type": "boolean"},
                "always_on_top": {"type": "boolean"},
                "font_scale": {"type": "number"},
                "compact": {"type": "boolean"},
                "layout": {"type": "string", "enum": ["full", "compact", "orb"]}
            }, "required": ["target"]}
        }}),
        modality::tool_definition(),
        json!({"type": "function", "function": {
            "name": "control_jai_lifecycle",
            "description": "Control YOURSELF (the J.A.I. app, never the computer): shutdown_jai when Sir says shut down, quit, exit, close yourself, go away or similar; restart_jai; mute_tts / unmute_tts (your voice); sleep_mode (ignore everything until 'wake up'); wake_up.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["shutdown_jai", "restart_jai", "mute_tts", "unmute_tts", "sleep_mode", "wake_up"]}
            }, "required": ["action"]}
        }}),
    ]
}

/// Everyday assistant abilities (reminders, briefing, maths, clipboard, screen, files, diagnostics).
fn assistant_tool_definitions() -> Vec<Value> {
    let mut tools = vec![
        reminders::tool_definition(),
        json!({"type": "function", "function": {
            "name": "calculate",
            "description": "Exact arithmetic and unit conversion. ALWAYS use it instead of doing maths yourself: '15% of 240', '(3+4)*2^5', 'sqrt(2)', '5 miles to km', '100 F in C'.",
            "parameters": {"type": "object", "properties": {"expression": {"type": "string"}}, "required": ["expression"]}
        }}),
        clipboard::tool_definition(),
        screen::inspect_tool_definition(),
    ];
    tools.extend(file_ops::tool_definitions());
    tools.extend(diagnostics::tool_definitions());
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A silent scripted session (`--silent`) carries out what stays inside JAI and what
    /// only reads; everything that would reach the PC around him is noted and left undone.
    #[test]
    fn a_silent_session_acts_inside_jai_only() {
        for (name, args) in [
            ("configure_interface", json!({"span_all_monitors": true})),
            ("spawn_native_window", json!({"live": "pc_stats"})),
            ("create_or_update_widget", json!({"type": "MetricGauge", "title": "CPU load"})),
            ("hud_board", json!({"action": "close"})),
            // The volume is his there: the mixer works on a copy of the real one.
            ("control_audio_mixer", json!({"action": "mute_others", "app": "discord"})),
            ("media_and_volume_control", json!({"action": "set_volume", "level": 40})),
            ("get_system_status", json!({})),
            ("web_search", json!({"query": "the height of Mount Everest"})),
            ("control_music", json!({"action": "what_is_playing"})),
            ("move_window_to_monitor", json!({"app_or_window_name": "yourself", "target_monitor": 2})),
            ("show_mobile_satellite_instructions", json!({"topic": "permanent_address"})),
            // A simulation is a window of his own.
            ("launch_interactive_simulation", json!({"sim_type": "pendulum"})),
        ] {
            assert!(stays_inside(name, &args), "{name} {args}");
        }
        // One of his own windows goes to another monitor; a program of Sir's never does.
        let console = json!({"app_or_window_name": "text console", "target_monitor": 2});
        assert!(!stays_inside("move_window_to_monitor", &console), "no such window of his is open");
        crate::own_windows::pretend(&["Text Console \u{2014} J.A.I."]);
        assert!(stays_inside("move_window_to_monitor", &console));
        // A program's name stays the program's, as its move does, even where a window of his
        // has it in its title.
        crate::own_windows::pretend(&["Discord Audio \u{2014} J.A.I.", "Spotify \u{2014} J.A.I."]);
        for app in ["discord", "spotify"] {
            assert!(!stays_inside("move_window_to_monitor", &json!({"app_or_window_name": app, "target_monitor": 2})), "{app}");
        }
        crate::own_windows::pretend(&[]);
        for (name, args) in [
            ("open_application", json!({"app_name": "spotify"})),
            ("close_application", json!({"app_name": "spotify", "force": true})),
            ("open_website", json!({"platform_or_url": "youtube"})),
            ("control_music", json!({"action": "play", "playlist_name": "JaysRock"})),
            ("control_music", json!({"action": "set_volume", "level": "-50"})),
            ("media_and_volume_control", json!({"action": "next_track"})),
            ("window_management", json!({"action": "minimize_all"})),
            ("move_window_to_monitor", json!({"app_or_window_name": "sonora", "target_monitor": 2})),
            ("manage_stark_protocol", json!({"action": "execute_protocol", "protocol_name": "gaming"})),
            ("show_mobile_satellite_instructions", json!({})),
            ("reminders", json!({"action": "create", "text": "x"})),
            ("discord_call", json!({"action": "listen"})),
            ("shutdown_jai", json!({})),
            ("configure_interface", json!({"start_with_system": true})),
            // (His WhatsApp account, and the names kept in his real memory.)
            ("send_whatsapp_message", json!({"recipient_name_or_phone": "mom", "message_text": "x"})),
            (crate::whatsapp_client::LINK_TOOL, json!({"action": "login"})),
            (crate::whatsapp_client::LINK_TOOL, json!({"action": "name", "says": "tim", "saved": "x"})),
            (crate::whatsapp_client::LINK_TOOL, json!({"action": "react", "emoji": "heart"})),
            ("pc_warnings", json!({"action": "off", "what": "memory"})),
        ] {
            assert!(!stays_inside(name, &args), "{name} {args}");
        }
        assert!(stays_inside(crate::whatsapp_client::LINK_TOOL, &json!({"action": "status"})) && stays_inside("pc_warnings", &json!({"action": "status"})));
        assert!(!silent_session(), "only `--silent` switches it on");
    }

    /// "Should I close Firefox?" had the model call close_application (silent session,
    /// 2026-11-07): on a plain question it gets what reads, and nothing else.
    #[test]
    fn a_plain_question_only_reads() {
        for (name, args) in [
            ("get_system_status", json!({})),
            ("web_search", json!({"query": "x"})),
            ("calculate", json!({"expression": "2+2"})),
            ("check_unread_emails", json!({})),
            ("find_files", json!({"query": "x"})),
            ("inspect_screen_or_selection", json!({})),
            ("lookup_formula", json!({"name": "x"})),
            ("thermal_advisor", json!({})),
            ("control_audio_mixer", json!({"action": "get_app", "app": "discord"})),
            ("control_orb_mode", json!({"action": "status"})),
            ("control_music", json!({"action": "what_is_playing"})),
            ("manage_stark_protocol", json!({"action": "list"})),
            ("manage_flashcards", json!({"action": "stats"})),
            (crate::venue_guide::TOOL, json!({"action": "recommend", "request": "x"})),
            ("clipboard", json!({"action": "read"})),
            ("reminders", json!({"action": "recurring"})),
            // "What's next?", "what did I miss?": he shows it, and that is the answer.
            ("configure_interface", json!({"next_now": true})),
            ("configure_interface", json!({"missed": true})),
        ] {
            assert!(only_looks(name, &args), "{name} {args}");
        }
        for (name, args) in [
            ("close_application", json!({"app_name": "firefox"})),
            ("open_application", json!({"app_name": "firefox"})),
            ("control_orb_mode", json!({"enabled": false})),
            ("control_audio_mixer", json!({"action": "set_master", "level": 20})),
            ("control_audio_mixer", json!({"action": "no_sound"})),
            ("control_music", json!({"action": "stop_all"})),
            ("configure_interface", json!({"mixer_view": true})),
            ("configure_interface", json!({"next_now": true, "desk_clock": false})),
            ("configure_interface", json!({})),
            ("window_management", json!({"action": "minimize_all"})),
            ("manage_stark_protocol", json!({"action": "execute_protocol", "protocol_name": "gaming"})),
            ("run_shell_command", json!({"command": "x"})),
            ("send_whatsapp_message", json!({"to": "x", "text": "y"})),
            ("shutdown_jai", json!({})),
            ("clipboard", json!({"action": "write", "text": "x"})),
            ("reminders", json!({"action": "create", "text": "x"})),
        ] {
            assert!(!only_looks(name, &args), "{name} {args}");
        }
        assert_eq!(only_asked("close_application", &json!({})).output, ONLY_ASKED);
    }

    /// The model reads a tool as one line: its arguments by name, a fixed set of values spelt
    /// out, what may be left out marked, and one sentence of what it does.
    #[test]
    fn a_tool_is_one_line_for_the_model() {
        let def = json!({"type":"function","function":{"name":"reminders","description":"Reminders for Sir: set, list or cancel. JAI announces them aloud.",
            "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["set","list","cancel"]},"text":{"type":"string"},"in_minutes":{"type":"integer"}},"required":["action"]}}});
        assert_eq!(signature(&def), "reminders(action: set|list|cancel, in_minutes?, text?) -- Reminders for Sir: set, list or cancel");
        // Every real tool makes one line that begins with its name.
        for def in definitions_with(Vec::new()) {
            let line = signature(&def);
            assert!(line.starts_with(def["function"]["name"].as_str().unwrap()) && line.contains(") -- ") && !line.contains('\n'), "{line}");
        }
    }

    #[test]
    fn invented_tool_names_are_repaired() {
        assert!(built_in("open_application"));
        assert!(!built_in("open_app"));
        assert!(!built_in("skill_greet"));
        let known: Vec<String> = ["open_application", "web_search", "reminders", "create_or_update_widget", "calculate"].map(String::from).to_vec();
        assert_eq!(canonical_tool_name("open_app", &known).as_deref(), Some("open_application"));
        assert_eq!(canonical_tool_name("search-web", &known).as_deref(), Some("web_search"));
        assert_eq!(canonical_tool_name("set_reminder", &known).as_deref(), Some("reminders"));
        assert_eq!(canonical_tool_name("open_aplication", &known).as_deref(), Some("open_application"), "typo");
        assert_eq!(canonical_tool_name("web_search", &known).as_deref(), Some("web_search"));
        assert_eq!(canonical_tool_name("fly_to_the_moon", &known), None);
    }

    #[test]
    fn argument_helpers_are_lenient() {
        let args = json!({"level": "55%", "force": "yes", "name": "  x  "});
        assert_eq!(int_arg(&args, "level"), Some(55));
        assert_eq!(bool_arg(&args, "force"), Some(true));
        assert_eq!(str_arg(&args, &["missing", "name"]), Some("x"));
        assert_eq!(int_arg(&json!({"level": 42.6}), "level"), Some(43));
    }

    #[test]
    fn closing_jai_means_quitting() {
        for name in ["JAI", "J.A.I.", "JAI.exe", "yourself", "your app", "dich"] {
            assert!(names_jai(name), "{name}");
        }
        for name in ["spotify", "discord", "jai-notes", "your browser"] {
            assert!(!names_jai(name), "{name}");
        }
    }

    /// Repro (jai.log, 2026-11-08): close_application "earth you", "up" and "off" reached
    /// Windows ("Earth You isn't running, Sir."). Whoever made the call (the parser or the
    /// model), a filler is no program and his own view closes as his.
    #[test]
    fn a_close_call_naming_fillers_or_his_view_stays_inside_jai() {
        let call = |app: &str| own_close("close_application", &json!({ "app_name": app, "force": true }));
        assert_eq!(call("earth you"), Some(("hud_board", json!({"action": "close", "target": "earth"}))));
        assert_eq!(call("Earth, you."), Some(("hud_board", json!({"action": "close", "target": "earth"}))));
        assert_eq!(call("the world"), Some(("hud_board", json!({"action": "close", "target": "earth"}))));
        assert_eq!(call("the radar please"), Some(("hud_board", json!({"action": "close", "target": "radar"}))));
        let own = Some(("close_application", json!({"app_name": "it", "force": true, "own_only": true})));
        for filler in ["up", "off", "Off.", "for me now"] {
            assert_eq!(call(filler), own, "{filler}");
        }
        // Programs, pronouns and JAI himself stay as they were asked for.
        for app in ["Spotify", "notepad++", "it", "that", "yourself", "you", "JAI"] {
            assert_eq!(call(app), None, "{app}");
        }
        assert_eq!(own_close("open_application", &json!({"app_name": "up"})), None);
    }
}
