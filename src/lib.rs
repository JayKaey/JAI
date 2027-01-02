#![recursion_limit = "256"]
// (What only a PC needs, he carries along unused inside an iPhone.)
#![cfg_attr(target_os = "ios", allow(dead_code, unused_imports))]

//! J.A.I. — local, offline, low-latency voice assistant.
//!
//! Pipeline: microphone → 16 kHz → Silero VAD state machine → Whisper → wake word →
//! instant-command fast path or streaming LLM (built-in engine) with tools → clause splitter →
//! Kokoro TTS → speaker, with barge-in at every stage. UI: a native egui HUD window (no browser)
//! that JAI restyles on request, plus a tray icon.

mod accounts;
mod acoustic_radar;
mod addressee;
mod admin;
mod aegis_server_deck;
mod airdrop_bridge;
mod amends;
mod announcements;
mod anti_repeat;
mod app;
mod app_icon;
mod aside;
mod audio_tags;
mod appindex;
mod audio_mixer;
mod away_mode;
mod backups;
mod batteries;
mod eject;
mod headset;
mod northern_lights;
mod processor_share;
mod qr_read;
mod bg_media;
mod block_actions;
mod block_places;
mod board_research;
mod animal_game;
mod apps;
mod brain;
mod briefing;
mod calc;
mod air;
mod card_maker;
mod calendar_client;
mod camera_feed;
mod room_camera;
mod catcher;
mod change_notifier;
mod changes;
mod chess;
mod chess_board;
mod chess_engine;
mod chess_look;
mod chess_ideas;
mod chess_openings;
mod chess_puzzles;
mod chess_review;
mod chem_helper;
mod clipboard;
mod clipboard_history;
mod close_apps;
mod command_palette;
mod command_corrector;
mod commute_advisor;
mod compound_planner;
mod conditions;
mod config;
mod contacts;
mod context;
mod context_graph;
mod corrections;
mod countdowns;
mod countries;
mod cooking;
mod crash_guard;
mod cut_out;
mod picture_edit;
mod dark_screens;
mod deal_sniper;
mod debts;
mod deep_research_engine;
mod deep_researcher;
mod diagnostics;
mod disk_map;
mod earth;
mod earth_gl;
mod earth_locate;
mod earth_sources;
mod earth_tour;
mod earth_buildings;
mod earth_weather;
// live layers (C1): satellites (SGP4/SDP4), trains, departures, traffic, past weather, rain.
mod earth_layers;
mod live_layers;
mod sat_orbit;
mod traffic;
mod transit;
mod weather_history;
mod shadow_memory;
#[cfg(target_os = "linux")]
mod share_guard;
mod streamdeck_bridge;
mod discord_bridge;
#[cfg(target_os = "linux")]
mod pipewire_graph;
mod discord_bot;
mod discord_rpc;
mod discord_voice;
mod dualboot;
mod dualboot_disk;
mod duplicates;
mod own_windows;
mod os_look;
mod wallpaper;
mod wave_link;
mod ways;
mod dsp;
mod dynamic_popups;
mod ear;
mod ear_check;
mod ears;
mod email_client;
mod exam_coach;
mod examples;
mod exhaustive_scenario_verifier;
mod features;
mod feeds;
mod fft;
mod english;
mod german;
mod plain_english;
mod github_build;
mod github_files;
mod github_find;
mod github_install;
mod fish_zero_shot_tts;
mod file_janitor;
mod file_ops;
mod film_share;
mod finance_tracker;
mod flashcards;
mod fleet;
mod flight_track;
mod translate;
mod fact_line;
mod facts;
mod focus;
mod follow_up;
mod focus_sounds;
mod goes_on;
mod frames;
mod game_sounds;
mod party_colours;
#[cfg(any(windows, target_os = "linux"))]
mod party_export;
mod party_games;
mod party_genres;
#[cfg(any(windows, target_os = "linux"))]
mod party_gl;
mod party_guests;
mod party_lyrics;
mod party_quiz;
mod party_scenes;
mod party_shows;
mod party_styles;
// Block World: the party's film in the game's own blocks (`Kind::World`).
mod fairy;
mod mc_assets;
mod mc_render;
mod mc_text;
mod mc_world;
mod tones;
mod drill;
mod formula_sheet;
mod guardian;
mod gui;
mod gui_light_pen;
mod gui_pointer;
mod gui_target_practice;
mod gui_tiles;
mod hivemind_mesh;
mod holo;
mod holo_brain;
mod holo_core;
mod holo_frame;
mod holo_kit;
mod holo_mind;
mod holo_motion;
mod holo_stage;
mod holo_theme;
mod holo_ui;
mod holo_voice;
mod hotkeys;
mod hud;
mod hud_dock;
mod hud_board;
mod hud_feel;
mod hud_lines;
mod hud_notify;
mod idle_screen;
mod live_subtitles;
mod music_lyrics;
mod music_memory;
mod lyric_source;
mod lyric_sound;
mod lyric_clock;
mod lyric_ear;
mod object_sizes;
mod pattern;
mod pc_audio;
mod pc_settings;
mod desktop_backdrop;
mod desktop_notes;
mod docs;
mod startup_sequence;
mod states;
mod this_day;
mod today;
mod toggles;
mod speaker_id;
mod speech_repair;
mod speech_gate;
mod call_friends;
mod call_mode;
mod school_facts;
mod school_sums;
mod song_quiz;
mod song_sound;
mod song_words;
mod sonora;
mod situations;
mod youtube;
mod sound_sense;
mod voice_clips;
mod voice_memos;
mod voice_setup;
mod holo_block;
mod hud_suggestions;
mod hyper_cortex;
mod image_viewer;
mod instant_replay;
mod installer;
#[cfg(any(windows, target_os = "linux"))]
mod iphone_app;
mod os_install;
mod os_install_run;
mod integration_registry;
mod integration_router;
mod intent_engine;
mod intents;
mod itslearning_bw_sso;
mod future_self;
mod interpreter;
mod interface;
mod jai_voice_dsp;
mod kit;
mod larger_mind;
mod finish_together;
mod fireworks;
mod look_back;
mod foods;
mod how_i_work;
mod big_words;
mod loans;
mod loud_room;
mod unit_price;
mod circuits;
mod esp32;
mod esp_cli;
mod esp_desk;
mod esp_monitor;
mod print_check;
mod print_job;
mod printer_link;
mod printing;
mod kit_code;
mod kit_dev;
mod kit_desk;
mod kit_files;
mod pdf_kit;
mod kit_games;
mod mc_craft;
mod parked;
mod place_game;
mod ride_planner;
mod mc_items;
mod mc_mods;
mod mc_sums;
mod kit_insight;
mod kit_notes;
mod kit_pc;
mod kit_quick;
mod keep_awake;
mod os_greeter;
mod os_orders;
mod os_system;
mod kit_school;
mod kit_screen;
mod kit_typing;
mod kit_voice;
mod kit_wit;
mod jai_views;
mod ask_first;
mod did_you_mean;
mod journal;
mod habits;
mod day_plan;
mod read_later;
mod reasons;
mod whatsapp_media;
mod workshop;
mod workshop_tools;
mod just_did;
mod later;
mod lifecycle;
mod light_pen;
mod live_self_tester;
mod listening_lock;
mod links;
mod lists;
mod llm_reboot;
mod lms_client;
mod light_talk;
mod location_engine;
mod macros;
mod media;
mod media_grabber;
mod meaning;
mod memory;
mod microphones;
mod mid_talk;
mod mind_activity;
mod missing;
mod minecraft_doctor;
mod mobile_scanner;
mod modality;
mod models;
// The 3D studio.
mod gpu3d;
mod mesh_io;
mod model3d;
mod procedural_textures;
mod scene3d;
mod monitors;
mod music;
mod name_ear;
mod network_guardian;
mod news;
mod network_radar;
mod omni_inbox;
mod onnx_cut;
mod voice_block;
mod persona;
mod phonemizer;
mod phone_alarms;
mod phone_ear;
mod phone_link;
mod phone_self;
mod phone_sound;
mod phone_windows;
mod prices;
mod g722;
mod phone_sip;
mod photo3d;
#[cfg(test)]
mod phrasings;
mod pim;
mod pim_config;
mod plain_errors;
mod platform;
mod pronunciation_lexicon;
mod proactive_butler;
mod project_architect;
mod prosody;
mod protocols;
mod reminders;
mod remote_guardian;
mod routine_learner;
mod research_graph_view;
mod runtime;
mod sandbox_runner;
mod satellite;
mod screen;
mod screen_context;
mod screen_marks;
mod screen_recorder;
#[cfg(target_os = "linux")]
mod screen_ring;
mod screen_sense;
mod screen_time;
mod screenshot;
mod self_improve;
mod selftest;
mod shell;
mod shortcut_overlay;
mod show_me;
mod shown_picture;
mod sign_in;
#[cfg(target_os = "linux")]
mod sign_in_window;
mod simulation_lab;
mod simulation_physics;
mod sing;
mod sites;
mod spatial_scenes;
mod skills;
mod smart_alarm;
mod smart_alarm_ahead;
mod smart_home;
mod stark;
mod stop_activity;
mod street_view;
mod stt;
mod sums;
mod stress_tester;
mod study_assistant;
mod system_power;
mod target_practice;
mod telephone;
mod teleport;
mod telemetry;
mod theme_song;
mod theme_store;
mod thermal_advisor;
mod tiles;
mod thinking_guard;
mod tool_forge;
mod tools;
mod tray;
mod touch;
mod tts;
mod tv;
mod tv_app;
mod tv_player;
mod tv_show;
mod ui_snapshot;
mod live_shots;
mod typos;
mod audio_mixes;
mod release_notes;
mod undo;
mod vad;
mod vault;
mod video_words;
mod venue_guide;
mod visual_ui_verifier;
mod voice_reference;
mod private_voice;
mod vram_guard;
mod wake;
mod watch_and_tell;
mod web_connector;
mod webcams;
mod websearch;
mod webuntis_client;
mod whatsapp_client;
mod whatsapp_link;
mod where_was_i;
mod wake_pc;
mod widget_data;
mod widget_design;
mod widget_face;
mod widget_picture;
mod widget_scene;
mod widgets;
mod wikipedia;
mod window_commands;
mod voice_duck;
mod highlights;
mod clip_shelf;
mod window_shape;
mod windows_by_word;
mod window_drill;
mod window_physics;
mod window_tiler;
mod workbench;
mod word_lookup;
mod word_sums;
mod workout_coach;
mod workspace_canvas;
mod worldwide_tunnel;
mod ws_client;
// Checks against the real PC (mixer, power, give-way, voices): ignored unless asked for.
#[cfg(test)]
mod live_checks;
#[cfg(windows)]
mod win32;
#[cfg(windows)]
mod win32_desktop;
mod winctl;
// Linux, built for KDE Plasma: its services, its window list and keys, his own windows on X11.
// (The phone builds them too, as everything not Windows does: there each answers "not there".)
#[cfg(unix)]
mod kde;
#[cfg(all(unix, not(target_os = "ios")))]
mod plasma;
#[cfg(target_os = "ios")]
#[path = "plasma_none.rs"]
mod plasma;
#[cfg(target_os = "linux")]
mod plasma_colours;
#[cfg(target_os = "linux")]
mod pulse_mic;
#[cfg(target_os = "linux")]
mod sound_events;
#[cfg(unix)]
mod x11;
// The phone: how Android starts him and what he asks of it (apps, calls, the light).
#[cfg(target_os = "android")]
mod android;
// The iPhone: all of him inside his app (`ios/`).
#[cfg(target_os = "ios")]
mod ios_inside;
#[cfg(target_os = "ios")]
pub use ios_inside::{in_front, inside};
// J.A.I.OS's desktop shell (`--shell`): what it draws is drawn offscreen in the tests anywhere,
// its surfaces and its bus side exist on Linux.
#[cfg(any(target_os = "linux", test))]
mod os_apps;
#[cfg(target_os = "linux")]
mod os_bus;
#[cfg(target_os = "linux")]
mod os_link;
#[cfg(any(target_os = "linux", test))]
mod os_notes;
#[cfg(any(target_os = "linux", test))]
mod os_shell;
#[cfg(target_os = "linux")]
mod os_wayland;

use crate::config::{ConfigStore, JaiConfig};
use crate::tray::TrayAction;
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

struct Cli {
    headless: bool,
    hidden: bool,
    console: bool,
    check_models: bool,
    download_models: bool,
    install: bool,
    /// Write J.A.I.OS's look (boot animation, boot menu, KDE colours) into this folder.
    os_look: Option<std::path::PathBuf>,
    os_install: bool,
    shell: bool,
    /// A step of J.A.I.OS's that runs with rights (`dualboot_disk::helper`), with its arguments.
    jaios_step: Option<Vec<String>>,
    selftest: bool,
    speak: bool,
    bench: bool,
    /// With --selftest: stop before the language-model stage (no GPU load, no second engine).
    no_llm: bool,
    /// Started by JAI himself (restart): wait for the old instance to let go.
    restarted: bool,
    /// A maintenance restart skips just this greeting, leaving normal speech enabled.
    quiet_restart: bool,
    /// The last version that ran well, started because the new JAI.exe failed twice to get going.
    fallback: bool,
    /// Typed requests to run once JAI is up (diagnostics, scripted demos).
    chat: Vec<String>,
    /// Pause after each scripted request's answer.
    chat_delay: Duration,
    /// Start with the microphone muted (scripted runs must not answer the room).
    no_mic: bool,
    /// `--silent`: a scripted `--chat` session nobody sees, hears or finds in the history. The
    /// voice is at 0, the HUD is drawn offscreen, the microphone is deaf, the settings file and
    /// the conversation log stay as they are; every answer is written to jai.log (`[CLI]`),
    /// and JAI quits after the last request.
    silent: bool,
    /// `--show` with `--silent`: the session runs in the real HUD window (what a monitor
    /// change or a span really does can only be seen there).
    show: bool,
    /// `--window-drill` with `--silent --show`: the real window's SCREENS buttons driven
    /// through its own input and checked against the monitors (`window_drill`).
    window_drill: bool,
    /// Test every integration and print the report, then exit.
    diagnose: bool,
    /// Pick the Kokoro blend closest to the reference clip (silent), then exit.
    voice_import: Vec<std::path::PathBuf>,
    voice_calibrate: bool,
    /// Synthesise the clip's sentence and measure it against the clip (silent), then exit.
    voice_verify: bool,
    /// Check that JAI's voice reaches Sir's Discord microphone (plays one sentence), then exit.
    call_check: bool,
    /// Hear Sir's kept voice clips again as the app hears them today, print the count, exit.
    ear_check: bool,
    /// The same three stages of hearing on stand-in voices with a German speaker's sounds.
    ear_bench: bool,
    /// Start JAI, run the live self-test in the running app (silent), write the report, exit.
    live_test: bool,
    /// `--exhaustive [runs]`: the live self-test and the exhaustive matrices, that many runs in
    /// a row, with the HUD drawn offscreen.
    exhaustive: Option<usize>,
    /// `--monitor <n>`: a test session's window opens on monitor n (Sir plays on the primary).
    monitor: Option<usize>,
}

/// What he was started with. (An app on the phone has no command line: there it is what a test
/// wrote into the intent that started him.)
fn started_with() -> Vec<String> {
    #[cfg(target_os = "android")]
    return android::args();
    #[cfg(target_os = "ios")]
    return ios_inside::args();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    std::env::args().skip(1).collect()
}

impl Cli {
    fn parse(args: Vec<String>) -> Result<Self, String> {
        let mut cli = Cli {
            headless: false,
            hidden: false,
            console: false,
            check_models: false,
            download_models: false,
            install: false,
            os_install: false,
            shell: false,
            jaios_step: None,
            selftest: false,
            voice_import: Vec::new(),
            voice_calibrate: false,
            voice_verify: false,
            call_check: false,
            ear_check: false,
            ear_bench: false,
            speak: false,
            bench: false,
            no_llm: false,
            restarted: false,
            quiet_restart: false,
            fallback: false,
            chat: Vec::new(),
            chat_delay: Duration::from_secs(2),
            no_mic: false,
            silent: false,
            show: false,
            window_drill: false,
            diagnose: false,
            live_test: false,
            exhaustive: None,
            monitor: None,
            os_look: None,
        };
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--headless" => cli.headless = true,
                // `--no-browser` is what older shortcuts pass.
                "--hidden" | "--tray" | "--minimized" | "--no-browser" => cli.hidden = true,
                "--console" => cli.console = true,
                "--check-models" => cli.check_models = true,
                "--download-models" => cli.download_models = true,
                "--install" => cli.install = true,
                "--os-look" => cli.os_look = Some(args.next().ok_or("--os-look needs a folder")?.into()),
                "--os-install" => cli.os_install = true,
                "--shell" => cli.shell = true,
                "--make-room" | "--write-stick" | "--fast-startup-off" => cli.jaios_step = Some(std::iter::once(arg.clone()).chain(args.by_ref()).collect()),
                "--selftest" => cli.selftest = true,
                "--voice-import" => cli.voice_import.push(args.next().ok_or("--voice-import needs a clean speech recording")?.into()),
                "--voice-calibrate" => cli.voice_calibrate = true,
                "--voice-verify" => cli.voice_verify = true,
                "--call-check" => cli.call_check = true,
                "--ear-check" => cli.ear_check = true,
                "--ear-bench" => cli.ear_bench = true,
                "--speak" => cli.speak = true,
                "--bench" => cli.bench = true,
                "--no-llm" => cli.no_llm = true,
                "--restarted" | "--quiet-restart" => {
                    cli.restarted = true;
                    cli.quiet_restart = arg == "--quiet-restart";
                }
                "--fallback" => cli.fallback = true,
                "--no-mic" => cli.no_mic = true,
                "--silent" => cli.silent = true,
                "--show" => cli.show = true,
                "--window-drill" => cli.window_drill = true,
                "--diagnose" => cli.diagnose = true,
                "--live-test" => cli.live_test = true,
                "--exhaustive" => {
                    // An optional number of runs follows.
                    let runs = args.next_if(|next| next.parse::<usize>().is_ok()).and_then(|n| n.parse().ok());
                    cli.exhaustive = Some(runs.unwrap_or(exhaustive_scenario_verifier::DEFAULT_RUNS).clamp(1, 50));
                }
                "--monitor" => {
                    let n = args.next().and_then(|s| s.parse::<usize>().ok()).filter(|n| *n >= 1);
                    cli.monitor = Some(n.ok_or("--monitor needs a monitor number (1 = the primary)")?);
                }
                "--chat" => cli.chat.push(args.next().ok_or("--chat needs a message")?),
                "--chat-delay" => {
                    let secs: f64 = args.next().and_then(|s| s.parse().ok()).ok_or("--chat-delay needs seconds")?;
                    cli.chat_delay = Duration::from_secs_f64(secs.clamp(0.0, 600.0));
                }
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown argument '{other}'")),
            }
        }
        // The exhaustive verifier is the live self-test with the HUD drawn offscreen.
        if cli.exhaustive.is_some() {
            cli.live_test = true;
            cli.headless = true;
        }
        // The self-test must not answer the room while it runs.
        cli.no_mic |= cli.live_test;
        // A silent session has no window and no ears either.
        if cli.silent {
            if cli.chat.is_empty() {
                return Err("--silent needs at least one --chat request".into());
            }
            // (`--show`: with the real window, for what only a window shows.)
            cli.headless = !cli.show;
            cli.no_mic = true;
        }
        // The drill drives a real window, and only a silent session's (its settings stay in memory).
        if cli.window_drill && !(cli.silent && cli.show) {
            return Err("--window-drill needs --silent --show and one --chat request".into());
        }
        // Where a test window opens is that session's alone: its settings are never saved.
        if cli.monitor.is_some() && !(cli.silent || cli.live_test) {
            return Err("--monitor is for test sessions (--silent --show or --live-test), whose settings are never saved".into());
        }
        Ok(cli)
    }

    /// One-shot diagnostics that print and exit (no tray icon, no single-instance lock).
    fn is_diagnostic(&self) -> bool {
        self.check_models || self.download_models || self.selftest || self.diagnose || !self.voice_import.is_empty() || self.voice_calibrate || self.voice_verify || self.call_check || self.ear_check || self.ear_bench
    }
}

#[test]
fn quiet_restart_skips_only_the_startup_greeting() {
    let quiet = Cli::parse(vec!["--quiet-restart".into()]).unwrap();
    assert!(quiet.restarted && quiet.quiet_restart);
    assert!(!quiet.silent && !quiet.no_mic && !quiet.is_diagnostic());
    let ordinary = Cli::parse(vec!["--restarted".into()]).unwrap();
    assert!(ordinary.restarted && !ordinary.quiet_restart);
    assert!(!Cli::parse(vec![]).unwrap().restarted);
}

const HELP: &str = "J.A.I. — local voice assistant

USAGE: JAI.exe [OPTIONS]

  (no options)        start JAI with his HUD window (closing it keeps him in the tray)
  --hidden            start in the tray only (click the tray icon for the HUD)
  --headless          voice only, no window (e.g. a Raspberry Pi without a display)
  --console           show the live log in a console window
  --check-models      check the speech models and the built-in language engine, then exit
  --download-models   install anything missing (speech models and language model), then exit
  --install           install J.A.I. on this PC as one of Sir's (also when JAI.exe is started on
                      its own, with nothing of his beside it)
  --system            J.A.I.OS: the root core (org.jaios.System1 on the system bus; started by
                      jai-system.service as root)
  --greeter           J.A.I.OS: the login screen (started by greetd)
  --sign-in-window    Linux: the window a site's sign-in page stands in (started by J.A.I.)
  --as-root <cmd…>    J.A.I.OS: run one command through the root core (group jai)
  --os-look <dir>     write J.A.I.OS's look into <dir>: the boot animation (Plymouth), the boot
                      menu's wallpaper and colours (Limine), KDE's and Konsole's colours, the logo
  --os-install        J.A.I.OS's installer: as root on its stick it installs J.A.I.OS, anywhere
                      else it is a preview on a sample PC that changes nothing
  --shell             J.A.I.OS: be the desktop shell on KWin (taskbar, [J] menu, desktop icons,
                      notifications); a light process beside the assistant, Linux only
  --make-room <MB> --result <file>
                      (with rights) shrink C: by that much for J.A.I.OS; the outcome goes into the file
  --write-stick --disk <n> --size <bytes> --serial <s> --iso <file> --sha <hex> --result <file>
                      (with rights) write the J.A.I.OS image to that USB stick and read it back
  --fast-startup-off --result <file>
                      (with rights) switch Windows' Fast Startup off
  --selftest          offline pipeline test (TTS → VAD → Whisper → wake word → intents → LLM)
  --speak             with --selftest: also play a test sentence on the speakers
  --bench             with --selftest: time Whisper across settings (threads, encoder window, ...)
  --no-llm            with --selftest: skip the language-model stage (while gaming / JAI runs)
  --voice-import WAV  use a private 4–10 second reference for spoken replies (silent)
  --voice-calibrate   pick the Kokoro blend closest to the reference clip (silent)
  --voice-verify      measure the voice chain against the reference clip (silent)
  --call-check        check that JAI's voice reaches your Discord mic (Wave Link Chat Mix; plays one sentence)
  --ear-check         hear your kept voice clips again as he hears today and count what comes out right (silent)
  --ear-bench         the same count on stand-in voices with a German speaker's sounds (silent)
  --chat \"<text>\"     type a request into JAI once he is up (repeatable)
  --chat-delay <secs> pause after each --chat answer (default 2), e.g. to look at a new window
  --no-mic            start with the microphone muted (unmute in the HUD)
  --silent            with --chat: a session nobody sees or hears (voice at 0, the HUD drawn
                      offscreen, settings file and conversation log untouched); every answer
                      goes to jai.log as [CLI] lines, then JAI quits; with --show the
                      session runs in the real HUD window instead of offscreen
  --window-drill      with --silent --show (no --monitor: the board as a window): click the
                      SCREENS buttons in the real window (your mouse untouched), check where
                      Windows put it on every monitor ([DRILL] lines in jai.log), then quit
  --monitor <n>       with --silent --show or --live-test: the test window opens on monitor n
                      (1 = the primary), this session only; e.g. --monitor 2 while you play
  --diagnose         test every integration (WebUntis, calendar, e-mail, WhatsApp …) and exit
  --live-test         start JAI, run every probe in the running app (routing, tools, HUD; silent,
                      nothing is sent or changed), write live_selftest_report.json and exit;
                      with --headless the HUD is drawn offscreen (no window at all)
  --exhaustive [n]    the live self-test plus the exhaustive matrices (every command family in five
                      passes, the interface inspected as geometry on four screen sizes, both voices,
                      the privacy lock, every Feature Lab button), n runs in a row (default 5), no
                      window, no sound, the settings file untouched; writes exhaustive_report.json

ENV: JAI_LOG (e.g. jai=debug), JAI_PROFILE, JAI_PRIMARY_MODEL (owner/repository/file.gguf on Hugging Face)";

/// Finds the project folder (models/, runtime/) even when started from target\release. Whether
/// there is one (JAI.exe on its own, downloaded, has none: it is the installer).
fn ensure_working_directory() -> bool {
    // The phone: his home is the app's own folder, and `android_main` went there already.
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return true;
    }
    let is_home =|p: &Path| p.join("models").is_dir() || p.join("runtime").is_dir() || p.join(config::CONFIG_FILE).is_file();
    let exe = std::env::current_exe();
    // J.A.I.OS: the program is the system's (/usr/lib/jai, read-only, though its runtime/ makes it
    // look like a home, and the menu entry starts him there); each user's J.A.I. is his own folder,
    // made at his first start as the installer makes the first user's.
    #[cfg(unix)]
    if exe.as_ref().is_ok_and(|e| e.starts_with("/usr/lib/jai")) {
        let home = installer::folder();
        if !is_home(&home) && std::fs::create_dir_all(&home).is_ok() {
            let _ = std::os::unix::fs::symlink("/usr/lib/jai/runtime", home.join("runtime"));
            let _ = std::os::unix::fs::symlink("/var/lib/jai/models", home.join("models"));
        }
        return std::env::set_current_dir(home).is_ok();
    }
    if std::env::current_dir().map(|d| is_home(&d)).unwrap_or(false) {
        return true;
    }
    if let Ok(exe) = exe {
        let mut dir = exe.parent();
        while let Some(d) = dir {
            if is_home(d) {
                let _ = std::env::set_current_dir(d);
                return true;
            }
            dir = d.parent();
        }
    }
    false
}

struct LocalTimer;

impl tracing_subscriber::fmt::time::FormatTime for LocalTimer {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        // The day stands on every line: a log that runs past midnight, or is read a week
        // later, says when a thing happened without counting back from the file's date.
        write!(w, "{}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"))
    }
}

fn enable_ansi() -> bool {
    std::io::stdout().is_terminal() && enable_vt_mode()
}

/// Windows consoles need virtual-terminal processing switched on for ANSI colours.
#[cfg(windows)]
fn enable_vt_mode() -> bool {
    use windows::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, CONSOLE_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
    };
    // SAFETY: querying/setting the mode of this process' own stdout console handle.
    unsafe {
        let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) else { return false };
        let mut mode = CONSOLE_MODE(0);
        GetConsoleMode(handle, &mut mode).is_ok() && SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING).is_ok()
    }
}

#[cfg(not(windows))]
fn enable_vt_mode() -> bool {
    true
}

fn init_logging(log_file: &str) {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};
    let filter = EnvFilter::try_from_env("JAI_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .unwrap_or_else(|_| EnvFilter::new("jai=info,whisper_rs=warn,ort=warn"));

    // Simple size-based rotation: keep one previous log.
    if std::fs::metadata(log_file).map(|m| m.len() > 10 * 1024 * 1024).unwrap_or(false) {
        // The three logs before this one stay (.1 the newest): weeks to look back on, not days.
        let _ = std::fs::rename(format!("{log_file}.2"), format!("{log_file}.3"));
        let _ = std::fs::rename(format!("{log_file}.1"), format!("{log_file}.2"));
        let _ = std::fs::rename(log_file, format!("{log_file}.1"));
    }
    let file_layer = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file)
        .ok()
        .map(|f| {
            fmt::layer()
                .with_ansi(false)
                .with_timer(LocalTimer)
                .with_target(false)
                .with_writer(std::sync::Mutex::new(f))
        });
    let console_layer = fmt::layer().with_ansi(enable_ansi()).with_timer(LocalTimer).with_target(false);
    // (A decode that was called off makes Whisper log "failed to decode" as an error: it is none.)
    let quiet_call_offs =
        tracing_subscriber::filter::dynamic_filter_fn(|meta, _| !(meta.target().starts_with("whisper_rs") && *meta.level() == tracing::Level::ERROR && stt::just_called_off()));
    // (What the others in Sir's Discord call say is never written down, nor what he makes of it.)
    let not_the_calls = tracing_subscriber::filter::dynamic_filter_fn(|_, _| !discord_bridge::unwritten());
    tracing_subscriber::registry()
        .with(filter)
        .with(quiet_call_offs)
        .with(not_the_calls)
        .with(console_layer)
        .with(file_layer)
        .init();

    std::panic::set_hook(Box::new(|info| {
        if lost_display(&info.to_string()) {
            // The session or monitor went away under winit (an X/Wayland connection error): nothing
            // to run for any more, so leave with one line instead of a backtrace.
            error!("[DISPLAY] The display connection was lost; J.A.I. ends. ({info})");
            std::process::exit(0);
        }
        error!("[PANIC] {info}\n{}", std::backtrace::Backtrace::force_capture());
    }));
}

/// A panic message of winit that says its connection to the display server broke.
fn lost_display(panic: &str) -> bool {
    panic.contains("winit") && (panic.contains("Connection(IoError") || panic.contains("ConnectionError") || panic.contains("Broken pipe"))
}

#[cfg(test)]
mod lost_display_tests {
    #[test]
    fn only_a_winit_connection_loss_counts() {
        assert!(super::lost_display("panicked at winit-0.30.13/src/platform_impl/linux/x11/window.rs:1248:1:\ncalled `Result::unwrap()` on an `Err` value: Connection(IoError(Os { code: 32, kind: BrokenPipe }))"));
        assert!(!super::lost_display("panicked at src/brain.rs:1:1: called `Result::unwrap()` on an `Err` value: Connection(IoError)"));
    }
}

/// When the process began, for the start-up timeline.
pub(crate) static PROCESS_START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

/// A mark on the start-up timeline: how long after the process began a stage was reached. The
/// `[START]` lines of one start, read together, say where its time went.
pub(crate) fn start_mark(stage: &str) {
    info!("[START] +{} ms: {stage}", PROCESS_START.elapsed().as_millis());
}

/// All of J.A.I., from his start to his end: what the program (`main.rs`) and the phone's
/// activity (`android.rs`) call.
pub fn run() -> ExitCode {
    std::sync::LazyLock::force(&PROCESS_START);
    // Whisper's and the Workshop's Vulkan engines keep their buffers in the card's own memory,
    // never in the window the processor maps it through (256 MB without Resizable BAR): filled,
    // NVIDIA's Linux driver failed the desktop's own mappings and froze the screen while Discord
    // shared one (Sir, 2026-12-10). Every engine he starts inherits it.
    if std::env::var_os("GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM").is_none() {
        std::env::set_var("GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM", "1");
    }
    // J.A.I.OS: his root core, his login screen and a command through the root core, and the
    // window Sir signs in to a service at, are programs of their own (no settings, no single
    // instance, none of the rest).
    match std::env::args().nth(1).as_deref() {
        Some("--system") => return os_system::serve(),
        Some("--greeter") => return os_greeter::run(),
        #[cfg(target_os = "linux")]
        Some("--sign-in-window") => return sign_in_window::run(),
        #[cfg(target_os = "linux")]
        Some(share_guard::FLAG) => return share_guard::run(),
        Some("--as-root") => return os_system::run_as_root(&std::env::args().skip(2).collect::<Vec<_>>()),
        _ => {}
    }
    let parsed = Cli::parse(started_with());
    match &parsed {
        Ok(cli) if cli.console => platform::open_console(),
        Ok(cli) if cli.is_diagnostic() => platform::attach_parent_console(),
        Ok(_) => {}
        Err(_) => platform::attach_parent_console(),
    }
    let cli = match parsed {
        Ok(c) => c,
        Err(msg) => {
            if !msg.is_empty() {
                eprintln!("error: {msg}\n");
            }
            println!("{HELP}");
            return if msg.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) };
        }
    };
    // (Before he looks for his home: the folder is the caller's, and a package build has no home.)
    if let Some(dir) = &cli.os_look {
        return os_look::run(dir);
    }
    if cli.os_install {
        return os_install_run::run();
    }
    if cli.shell {
        #[cfg(target_os = "linux")]
        return os_wayland::run();
        #[cfg(not(target_os = "linux"))]
        {
            eprintln!("--shell is J.A.I.OS's desktop shell: it runs on Linux, on KWin.");
            return ExitCode::from(2);
        }
    }
    if let Some(step) = &cli.jaios_step {
        return dualboot_disk::helper(step);
    }
    if !ensure_working_directory() && !cli.is_diagnostic() || cli.install {
        return installer::run();
    }

    // Starting JAI again only brings the running instance's HUD to the front. After a restart
    // the previous instance may still be finishing its shutdown, so wait for it. A test session
    // runs where nobody sees it: it gives way to the JAI Sir starts himself.
    let instance = if cli.is_diagnostic() || cfg!(target_os = "ios") {
        None
    } else {
        let mut deadline = std::time::Instant::now() + Duration::from_secs(if cli.restarted { 30 } else { 0 });
        let mut asked = cli.live_test || cli.silent;
        loop {
            match platform::SingleInstance::acquire() {
                Some(guard) => break Some(guard),
                None if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(250)),
                None if !asked && platform::test_session_running() && tray::ask_test_session_to_give_way() => {
                    asked = true;
                    deadline = std::time::Instant::now() + Duration::from_secs(30);
                }
                None => {
                    tray::show_running_instance();
                    return ExitCode::SUCCESS;
                }
            }
        }
    };

    init_logging("jai.log");
    whisper_rs::install_logging_hooks();

    // A packaged JAI.exe that twice did not get going hands over to the last version that ran
    // well (JAI.prev.exe); a start that runs 30 s keeps itself as that version.
    let counted = !cfg!(target_os = "ios") && !cli.is_diagnostic() && !cli.live_test && !cli.silent && !cli.fallback;
    if counted {
        if let Some(prev) = lifecycle::count_start() {
            drop(instance);
            return match lifecycle::launch_fallback(&prev) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    error!("[LIFE] The last good version did not start: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        let _ = std::thread::Builder::new().name("jai-start-check".into()).spawn(|| {
            std::thread::sleep(lifecycle::HEALTHY_AFTER);
            lifecycle::start_went_well();
        });
    }
    if cli.fallback {
        announcements::say("Sir, the new build of me failed to start twice, so this is the previous version. Rebuild me when you have a moment.");
    }

    // A self-test (or a silent scripted session) leaves the settings file as it is from the
    // first read on (loading writes the file back otherwise): whatever is switched, is switched
    // in memory.
    if cli.live_test || cli.silent || !cli.voice_import.is_empty() {
        config::set_read_only(true);
    }
    let mut cfg = JaiConfig::load();
    if cli.live_test || cli.silent {
        // ... and it makes no sound.
        cfg.loudness_pct = 0;
        cfg.startup_greeting = false;
        platform::mark_test_session();
        // `--monitor`: its window opens on that monitor only (not across all of them), so it
        // stays off the one Sir is playing on.
        if let Some(n) = cli.monitor {
            cfg.interface.span_all_monitors = false;
            cfg.interface.orb_monitor = u8::try_from(n).unwrap_or(u8::MAX);
            gui::start_on_monitor(n);
        }
    }
    if cli.silent {
        // What a script asks is not part of Sir's conversations, and what it sets off stays
        // inside JAI (`tools::stays_inside`).
        memory::set_off_the_record(true);
        tools::set_silent_session(true);
    }
    if cli.window_drill {
        window_drill::enable();
    }
    // KDE gives Plasma's window list, keys and screenshots to the program its menu entry names:
    // the entry is put right before anything of his asks KDE for them.
    #[cfg(not(windows))]
    if cfg!(target_os = "linux") && !platform::in_test_session() && installer::keep_menu_entry() {
        info!("[KDE] My menu entry now names this program, so KDE lets me see and move windows");
    }
    // The window's icon is drawn, not loaded: it is drawn now, beside the start, so that the
    // window does not wait for it later on the main thread. His theme is on before that, and before
    // anybody asks him for it: the phone's page is given its colours as it is served (Sir, 2027-01-01,
    // of the app: "sometimes when i open the app it has the wrong theme"), and where he has no window
    // nobody else would put it on.
    theme_store::attach_database(&cfg.memory_db_path);
    theme_store::follow(&cfg.interface.hud_palette);
    holo_theme::finish_fade();
    let theme = holo_theme::current();
    let _ = std::thread::Builder::new().name("jai-icon".into()).spawn(move || app_icon::wear(theme));
    let runtime = match crash_guard::runtime_builder().build() {
        Ok(rt) => rt,
        Err(e) => {
            platform::alert(&format!("Could not start the async runtime: {e}"));
            return ExitCode::FAILURE;
        }
    };
    // Boxed: the start-up future is large, and on the main thread's stack (with the calls it makes)
    // it overflowed it.
    let session = match runtime.block_on(Box::pin(start(&cli, cfg))) {
        Started::Running(session) => session,
        // (A test mode ends as he does: `leave`.)
        Started::Done(code) => leave(i32::from(format!("{code:?}") != format!("{:?}", ExitCode::SUCCESS))),
    };
    start_mark("the engines are started");
    // Whose voice it is: where the speaker model lives, and whether Sir's print is known.
    {
        let (models, db) = session.app.config().read(|c| (c.silero_vad_model_path.clone(), c.memory_db_path.clone()));
        let models = std::path::Path::new(&models).parent().unwrap_or(std::path::Path::new("models"));
        speaker_id::set_models_dir(models);
        sound_sense::set_models_dir(models);
        loud_room::set_models_dir(models);
        meaning::set_models_dir(models);
        hud_feel::set_voice_known(speaker_id::known(&db).is_some());
        // What he has learnt about how Sir's words reach him: kept beside it. (A scripted
        // session learns for its own run only and reads nothing of Sir's.)
        if !platform::in_test_session() {

            // The orders Sir put off before he was last closed: what is still ahead waits on,
            // what fell due meanwhile is dropped and told once.
            later::load();
            // … and what ran for a while when a new version restarted him goes on.
            runtime.spawn(goes_on::run(session.app.tools().clone()));
            runtime.spawn(voice_duck::start());
            highlights::start();
            ear::set_db(&db);
            speaker_id::preload();
            // The last clips of his own orders, when Sir has them kept (`voice_clips`).
            let keeps = session.app.config().read(|c| c.keep_voice_clips);
            if keeps {
                voice_clips::set_home(&db);
            }
            voice_memos::set_home(&db);
            music_memory::set_home(&db);
            docs::set_db(&db);
            // What is kept and learnt, said in the log: counted beside the start (a folder
            // and two tables are read), not before the window.
            let db = db.clone();
            let _ = std::thread::Builder::new().name("jai-ear-summary".into()).spawn(move || {
                if keeps {
                    let (clips, mb) = voice_clips::kept();
                    info!("[EAR] {clips} clips of Sir's own orders are kept on this PC ({mb:.1} MB; the newest {} stay, \"delete my voice clips\" removes them)", voice_clips::KEPT);
                }
                let learnt = ear::learnt();
                let held = |kind: ear::Kind| learnt.iter().filter(|e| e.kind == kind && e.trusted()).count();
                info!(
                    "[EAR] {}; of Sir's words he has learnt {} by himself and {} from Sir's teaching, {} of his orders by the way he puts them, {} of the ways his name arrives",
                    speaker_id::known_in_words(&db),
                    held(ear::Kind::Words) + held(ear::Kind::Order),
                    held(ear::Kind::Taught),
                    held(ear::Kind::Said),
                    held(ear::Kind::Name)
                );
            });
        }
    }
    // How he powers up this time: by how long Sir has not spoken with him, and the hour. (A
    // scripted session, the self-test and a restart of his own come up without ceremony.)
    let boot = (cli.chat.is_empty() && !cli.live_test && !cli.restarted && !cli.silent).then(|| startup_sequence::plan(session.app.tools().memory.last_turn_at()));
    let hud = if cli.headless || !platform::has_display() {
        if cli.live_test || cli.silent || platform::inside() {
            // The self-test still has a HUD to test (and a silent session one to work in): the
            // real one, drawn offscreen at the main monitor's size. (Inside his app on a phone too: what
            // opens there is asked of the HUD, and his windows are drawn for the app's page, `gui::far`.)
            let size = monitors::list().iter().find(|m| m.primary).map_or([2560.0, 1440.0], |m| [m.width() as f32, m.height() as f32]);
            gui::offscreen::start(session.app.clone(), runtime.handle().clone(), size.into());
        } else {
            info!("[HUD] Headless: no window, voice and tray only.");
        }
        None
    } else {
        Some(gui::Hud::attach(session.app.clone(), runtime.handle().clone()))
    };
    // Scripted --chat runs stay silent (Sir may be listening to music or in a call).
    if session.greet && !cli.quiet_restart && cli.chat.is_empty() && !cli.live_test {
        let (app, restarted) = (session.app.clone(), cli.restarted);
        runtime.spawn(async move {
            // The greeting comes with the emblem's ignition (when the sequence plays).
            if let Some(plan) = boot.filter(|_| app.config().read(|c| c.interface.startup_sequence)) {
                tokio::time::sleep(plan.kind.ignition()).await;
            }
            let mut line = app.startup_greeting(restarted);
            let catch_up = boot.is_some_and(|plan| plan.catch_up);
            if let Some(away) = boot.as_ref().and_then(startup_sequence::away_line) {
                line.push(' ');
                line.push_str(&away);
            }
            if catch_up {
                line.push_str(" Let me bring you up to date.");
            }
            // (A question in it opens the window: the answer needs no name.)
            app.speak_standalone(&line, line.ends_with(persona::ADDRESS_QUESTION), modality::Trigger::System);
            if catch_up {
                // After a long time away, once the greeting is said: his day, his mail, the news,
                // told aloud. (Sent as a typed order it was answered in writing only: seen live
                // 2026-11-12. It follows a greeting, so it does not greet again.)
                tokio::time::sleep(Duration::from_secs(3)).await;
                for _ in 0..60 {
                    if app.hud_state().state == "idle" {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                briefing::after_a_greeting();
                app.run_spoken("Brief me");
            }
        });
    }
    // The Stream Deck / macro-key bridge on 127.0.0.1:19840 (token-guarded, localhost only).
    {
        let _rt = runtime.enter();
        streamdeck_bridge::start(session.app.clone());
    }
    if !cli.chat.is_empty() {
        let (app, messages, delay, silent) = (session.app.clone(), cli.chat.clone(), cli.chat_delay, cli.silent);
        runtime.spawn(async move {
            // Give Whisper, the TTS voice and the language engine a moment to load.
            tokio::time::sleep(Duration::from_secs(4)).await;
            if silent {
                // Nothing of a silent session reaches the PC around JAI: its volume
                // requests work on a copy of the mixer, its other outward tools are noted.
                audio_mixer::work_on_a_copy().await;
            }
            let mut events = app.subscribe();
            for text in messages {
                info!("[CLI] --chat \"{text}\"");
                let asked = std::time::Instant::now();
                app.handle_command(hud::HudCommand::Chat { text }).await;
                // One request at a time: wait for the answer (spoken or written) to finish.
                let deadline = std::time::Instant::now() + Duration::from_secs(if silent { 240 } else { 90 });
                tokio::time::sleep(Duration::from_millis(500)).await;
                while app.busy() && std::time::Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                tokio::time::sleep(delay).await;
                // A silent session leaves its transcript in the log: what he did and said.
                while let Ok(event) = events.try_recv() {
                    match event {
                        hud::HudEvent::AssistantDone { text, model, latency_ms, interrupted, .. } if silent => {
                            info!("[CLI] reply ({model}, first token {latency_ms} ms{}): \"{}\"", if interrupted { ", interrupted" } else { "" }, text.replace('\n', " "));
                        }
                        hud::HudEvent::ToolLog { tool, result, success, duration_ms, .. } if silent => {
                            info!("[CLI] tool {tool} {} in {duration_ms} ms: {}", if success { "ok" } else { "FAILED" }, crash_guard::clip(&result.replace('\n', " "), 700));
                        }
                        hud::HudEvent::QuickAction { label, ok } if silent => info!("[CLI] quick action '{label}' {}", if ok { "ok" } else { "FAILED" }),
                        hud::HudEvent::Notice { message } if silent => info!("[CLI] notice: {message}"),
                        hud::HudEvent::Error { message } if silent => info!("[CLI] error shown: {message}"),
                        _ => {}
                    }
                }
                if silent {
                    info!("[CLI] turn took {} ms{}", asked.elapsed().saturating_sub(delay).as_millis(), if app.busy() { " and is STILL BUSY" } else { "" });
                }
            }
            if silent {
                // `--window-drill`: the session lasts until the drill is through.
                let until = std::time::Instant::now() + Duration::from_secs(300);
                while window_drill::running() && std::time::Instant::now() < until {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                app.handle_command(hud::HudCommand::Shutdown).await;
            }
        });
    }
    // His own code comes off the disk in one go, in the background, instead of page by page
    // the first time each view is opened (he runs from a hard disk).
    #[cfg(windows)]
    win32::warm_own_code("at the start");
    // Every command path is run once as a dry run, so the first real command of each kind does
    // not pay for compiling its patterns.
    {
        let app = session.app.clone();
        runtime.spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            platform::until_he_may_work_hard().await;
            live_self_tester::warm_up(&app).await;
        });
    }
    if cli.live_test {
        // A run cut short (the tray's Quit, Sir starting JAI) proves nothing: until it has
        // finished, the exit code says it failed.
        LIVE_TEST_FAILED.store(true, Ordering::Release);
        let (app, runs) = (session.app.clone(), cli.exhaustive);
        runtime.spawn(async move {
            // Whisper, the voice and the HUD's first frames.
            tokio::time::sleep(Duration::from_secs(5)).await;
            let failed = match runs {
                Some(runs) => {
                    let report = exhaustive_scenario_verifier::run(&app, runs).await;
                    let json = serde_json::to_string_pretty(&serde_json::json!({ "exhaustive": report, "last_run": serde_json::from_str::<serde_json::Value>(&live_self_tester::report_json()).unwrap_or_default() })).unwrap_or_default();
                    if let Err(e) = std::fs::write(EXHAUSTIVE_REPORT, json) {
                        warn!("[PROBE] Could not write {EXHAUSTIVE_REPORT}: {e}");
                    }
                    if report.clean() {
                        info!("[PROBE] Exhaustive verifier: {} of {} runs clean", report.clean_in_a_row, report.runs.len());
                    } else {
                        error!("[PROBE] Exhaustive verifier: {} failing or slow probe(s) over {} runs; {} clean in a row at the end", report.failures.len(), report.runs.len(), report.clean_in_a_row);
                    }
                    !report.clean()
                }
                None => {
                    let summary = live_self_tester::run(&app).await;
                    if let Err(e) = std::fs::write(LIVE_TEST_REPORT, live_self_tester::report_json()) {
                        warn!("[PROBE] Could not write {LIVE_TEST_REPORT}: {e}");
                    }
                    !summary.clean()
                }
            };
            LIVE_TEST_FAILED.store(failed, Ordering::Release);
            app.handle_command(hud::HudCommand::Shutdown).await;
        });
    }
    if let Some(hud) = hud {
        start_mark("the window is asked for");
        // The window system wants the main thread; the HUD keeps it until JAI quits.
        hud.run(session.show_hud && !cli.hidden);
    }
    // The shutdown sequence (voice, HUD, tray or Ctrl+C) also ends the HUD.
    if let Err(e) = runtime.block_on(session.finished) {
        error!("Shutdown sequence failed: {e}");
    }
    // Audio/STT/TTS threads end with the process; don't wait on blocking tasks.
    runtime.shutdown_timeout(Duration::from_secs(2));
    drop(instance);
    // "Restart yourself" / a finished self-rebuild: the next instance waits for this one.
    lifecycle::spawn_pending_restart();
    info!("J.A.I. offline.");
    // `--live-test`: the exit code says whether every probe passed.
    let code = i32::from(LIVE_TEST_FAILED.load(Ordering::Acquire));
    leave(code)
}

/// Ends the process with `code`. (On Linux `exit` takes ONNX Runtime down under the voice's
/// threads, still at work: every quit ended in "GetElementType is not implemented"; and with
/// Whisper on the graphics card the Vulkan driver's own threads freed memory twice as `exit` ran
/// its handlers, 2026-12-06. Nothing is left to keep: the log is written line by line.)
fn leave(code: i32) -> ! {
    #[cfg(target_os = "linux")]
    {
        let _ = std::io::Write::flush(&mut std::io::stdout());
        // SAFETY: ends the process at once; no other thread's work is waited for or needed.
        unsafe { libc::_exit(code) }
    }
    #[cfg(target_os = "ios")]
    // (He is a part of the app there, which goes on without him.)
    loop {
        std::thread::park();
        let _ = code;
    }
    #[cfg(not(any(target_os = "linux", target_os = "ios")))]
    std::process::exit(code)
}

/// Where `--live-test` writes its report.
const LIVE_TEST_REPORT: &str = "live_selftest_report.json";
/// Where `--exhaustive` writes its report (every run's tally, every failure, the last run's probes).
const EXHAUSTIVE_REPORT: &str = "exhaustive_report.json";
/// `--live-test` found a failing or slow probe.
static LIVE_TEST_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Session {
    app: app::Jai,
    /// Completes once the shutdown sequence has run.
    finished: tokio::task::JoinHandle<()>,
    show_hud: bool,
    greet: bool,
}

enum Started {
    Running(Session),
    /// A diagnostic ran, or start-up failed.
    Done(ExitCode),
}

async fn start(cli: &Cli, cfg: JaiConfig) -> Started {
    let engine = match runtime::engine_binary(Path::new(&cfg.llm_runtime_dir)) {
        Some(_) => format!("built-in engine ({}), on the processor", cfg.llm_runtime_dir),
        None => format!("built-in engine, which is missing from {}", cfg.llm_runtime_dir),
    };
    info!("═══════════════════════════════════════════════════════════════");
    info!(" J.A.I. v{} — {} ({})", env!("CARGO_PKG_VERSION"), cfg.hardware_profile.display_name(), std::env::consts::OS);
    info!(" LLM {} via the {engine}", runtime::model_file(&cfg.primary_model));
    info!(
        " VAD start {:.2} / release {:.2}, noise ×{:.1}, silence {} ms (+{} ms for unfinished thoughts, stitching {}), max {} s",
        cfg.vad_start_threshold,
        cfg.vad_release_threshold,
        cfg.vad_noise_multiplier,
        cfg.silence_hangover_ms,
        cfg.incomplete_thought_wait_ms,
        if cfg.utterance_stitching { "on" } else { "off" },
        cfg.max_utterance_secs
    );
    info!("═══════════════════════════════════════════════════════════════");

    if !cli.voice_import.is_empty() {
        return Started::Done(match private_voice::import(&cfg, &cli.voice_import).await {
            Ok(()) => {
                info!("[VOICE] Private speech profile ready. Restart J.A.I. to use it.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                error!("[VOICE] Could not import the voice: {e}");
                ExitCode::FAILURE
            }
        });
    }
    if cli.check_models {
        return Started::Done(if models::report(&cfg) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if cli.diagnose {
        return Started::Done(integration_registry::cli(&cfg).await);
    }
    // A phone has no setup that fetched the models first, and a start that waits for them there
    // is a black screen for minutes: its window comes up at once, the models are fetched beside
    // it (at the end of this start), and whoever loads one waits for it (`models::wait`).
    let fetch_beside = (cfg!(target_os = "android") || platform::inside()) && !cli.download_models && cfg.auto_download_models && !models::missing(&cfg).is_empty();
    if fetch_beside {
        models::fetching(true);
    } else if cli.download_models || cfg.auto_download_models {
        let still_missing = models::ensure(&cfg, &|_| {}).await;
        if cli.download_models {
            // The language model is installed by the engine itself (local import or download).
            let llm = runtime::LlmRuntime::start(&cfg);
            let llm_ready = llm.settled().await;
            llm.shutdown();
            return Started::Done(if still_missing.is_empty() && llm_ready && models::report(&cfg) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
    }
    if !models::report(&cfg) {
        warn!("[MODELS] Some models are missing; JAI installs what it can (or run `JAI.exe --download-models`).");
    }
    if cli.selftest {
        return Started::Done(selftest::run(&cfg, cli.speak, cli.bench, !cli.no_llm).await);
    }
    if cli.call_check {
        return Started::Done(discord_bridge::call_check(&cfg).await);
    }
    if cli.ear_check {
        return Started::Done(ear_check::check(&cfg).await);
    }
    if cli.ear_bench {
        return Started::Done(ear_check::bench(&cfg).await);
    }
    if cli.voice_calibrate || cli.voice_verify {
        fish_zero_shot_tts::set_f0_flatten(cfg.voice_f0_flatten);
        if cli.voice_calibrate {
            match fish_zero_shot_tts::calibrate(&cfg) {
                Ok((blend, m)) => info!("[VOICE] Calibrated: {blend} — {} (distance {:.3})", m.describe(), m.distance()),
                Err(e) => {
                    error!("[VOICE] Calibration failed: {e}");
                    return Started::Done(ExitCode::FAILURE);
                }
            }
        }
        if cli.voice_verify {
            let reached = match fish_zero_shot_tts::verify(&cfg) {
                Ok(v) => {
                    info!("[VOICE] Verification\n{}", v.describe());
                    v.passed()
                }
                Err(e) => {
                    error!("[VOICE] Verification failed: {e}");
                    false
                }
            };
            return Started::Done(if reached { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        return Started::Done(ExitCode::SUCCESS);
    }

    // The language engine starts first so it loads in parallel with Whisper and Kokoro.
    let llm = runtime::LlmRuntime::start(&cfg);
    let shutdown = CancellationToken::new();

    let store = ConfigStore::new(cfg.clone());
    store.spawn_autosave();

    let memory = match memory::MemoryManager::open(&cfg.memory_db_path) {
        Ok(m) => m,
        Err(e) => {
            platform::alert(&format!("J.A.I. cannot open its memory database {}: {e}", cfg.memory_db_path));
            return Started::Done(ExitCode::FAILURE);
        }
    };
    if memory.heal_address(cfg.interface.address.as_deref()) {
        info!("[MEM] A form of address the settings never took (a misheard \"call me …\") is back to Sir.");
    }
    let skills = match skills::SkillManager::open(&cfg.memory_db_path, &cfg.skills_dir) {
        Ok(s) => s,
        Err(e) => {
            platform::alert(&format!("J.A.I. cannot open its skill library: {e}"));
            return Started::Done(ExitCode::FAILURE);
        }
    };
    // Self-forged native tools live next to the skills (`skills/forged_tools`).
    tool_forge::init(std::path::Path::new(&cfg.memory_db_path), std::path::Path::new(&cfg.skills_dir));
    let modality = match modality::ModalityStore::open(&cfg.memory_db_path) {
        Ok(m) => m,
        Err(e) => {
            warn!("[MODE] Reply mode cannot be persisted ({e}); using Mirror Input for this session.");
            modality::ModalityStore::in_memory()
        }
    };
    // A session of Sir's starts clean and remembers what he opens ("bring back my windows").
    // A self-test or a scripted one-off (`--chat`) is no session of his: it shows what he kept
    // for the start and leaves his recent windows as they are.
    let widgets = match if cli.live_test || !cli.chat.is_empty() { widgets::WidgetEngine::open_untouched(&cfg.memory_db_path) } else { widgets::WidgetEngine::open(&cfg.memory_db_path) } {
        Ok(w) => w,
        Err(e) => {
            warn!("[WIDGET] Widgets cannot be persisted ({e}); they last for this session only.");
            widgets::WidgetEngine::in_memory()
        }
    };
    let reminders = match reminders::ReminderStore::open(&cfg.memory_db_path, widgets.clone()) {
        Ok(r) => r,
        Err(e) => {
            warn!("[REMIND] Reminders cannot be persisted ({e}); they last for this session only.");
            reminders::ReminderStore::in_memory()
        }
    };
    reminders.start_runtime();
    let protocols = match protocols::ProtocolStore::open(&cfg.memory_db_path) {
        Ok(p) => p,
        Err(e) => {
            warn!("[PROTOCOL] Protocols cannot be persisted ({e}); using the built-in ones.");
            protocols::ProtocolStore::in_memory()
        }
    };
    let monitor = telemetry::SystemMonitor::start(cfg.hardware_profile);
    widgets.start_runtime(monitor.clone());
    // "Open <anything installed>" resolves against this index; "find my …" against the file index.
    appindex::start();
    file_ops::start();
    let controls = Arc::new(ears::AudioControls::new(&cfg));
    if cli.no_mic || cfg.interface.start_muted {
        controls.mic_enabled.store(false, std::sync::atomic::Ordering::Release);
        info!("[MIC] Started with the microphone muted ({}).", if cli.no_mic { "--no-mic" } else { "Start muted" });
    }
    if cli.live_test || cli.silent {
        // The self-test clicks the microphone's switch; what is said in the room meanwhile
        // must never become a command.
        controls.make_deaf();
    }

    // The film-voice reference clip (if present) is analysed while the voice loads.
    fish_zero_shot_tts::set_f0_flatten(cfg.voice_f0_flatten);
    fish_zero_shot_tts::preload();
    let (tts_tx, tts_rx) = tokio::sync::mpsc::unbounded_channel();
    let tts = tts::TtsController::start(&cfg, Arc::clone(&controls), tts_tx);
    headset::watch(store.clone(), tts.clone(), Arc::clone(&controls));
    let stt = stt::SttEngine::start(&cfg);
    let pim = pim::Pim::open(&cfg.memory_db_path, Some(Arc::clone(&llm)));
    let tools = tools::ToolContext {
        memory,
        skills,
        monitor,
        voice_volume: tts.volume_handle(),
        config: store.clone(),
        modality,
        widgets,
        reminders,
        protocols,
        voice_speed: tts.speed_handle(),
        focus: focus::FocusTracker::new(),
        music: music::MusicEngine::open(&cfg.memory_db_path).unwrap_or_else(|e| {
            warn!("[MUSIC] Music aliases cannot be persisted ({e}); using the library only.");
            music::MusicEngine::in_memory()
        }),
        workout: match workout_coach::WorkoutCoach::open(&cfg.memory_db_path) {
            Ok(coach) => coach,
            Err(e) => {
                platform::alert(&format!("Cannot persist workout records: {e}"));
                return Started::Done(ExitCode::FAILURE);
            }
        },
        pim: pim.clone(),
        stark: stark::StarkSystems::open(&cfg.memory_db_path),
        caller: accounts::Caller::Sir,
    };
    // (He counts the year's last seconds aloud, unless his voice is off.)
    let (counts, modality) = (tts.clone(), tools.modality.clone());
    fireworks::counts_with(move |word| counts.render(word, std::time::Duration::from_secs(12)), move || !modality.would(modality::Trigger::System, "").speaks());
    let stark_tools = tools.clone();
    let brain = brain::Brain::new(store.clone(), tools, Arc::clone(&llm));
    // Zero-VRAM standby: idle takes his ears and voice off the GPU; a hotkey or a word
    // wakes JAI. (The language model is never on it.)
    vram_guard::start(&cfg, Arc::clone(&controls));
    // Multi-hour research missions (interrupted ones resume) and the spatial mission profiles.
    deep_research_engine::start(&cfg.memory_db_path, stark_tools.clone());
    spatial_scenes::init(&cfg.memory_db_path);

    let (audio_tx, audio_rx) = tokio::sync::mpsc::unbounded_channel();
    let app = app::Jai::start(
        store.clone(),
        Arc::clone(&controls),
        brain.clone(),
        stt,
        tts,
        app::Channels { audio: audio_rx, tts: tts_rx },
        shutdown.clone(),
    );
    ears::spawn(&cfg, Arc::clone(&controls), audio_tx);
    // itslearning keep-alive heartbeat and the saved change watchers.
    pim.start_background();
    // WhatsApp listener + auto-responder, and the mobile satellite (phone GPS, chat).
    stark_tools.stark.start_background(&stark_tools, store.clone());
    // (The kit's notes, snippets, rules and layouts are in his database: open before the pages, since the guests' page
    // that stood open goes on.)
    if !platform::in_test_session() {
        kit::set_db(&store.read(|c| c.memory_db_path.clone()));
    }
    satellite::start(app.clone(), shutdown.clone());
    #[cfg(any(windows, target_os = "linux"))]
    iphone_app::watch(app.tools().clone());
    // On another PC than Sir's: his PC's orders, version and voice (`fleet`).
    tokio::spawn(fleet::client(app.clone()));
    remote_guardian::start(app.clone(), shutdown.clone());
    // Away Mode's eye on the PC (lock, drives, Sir's return) and the "tell me when …" watches.
    away_mode::start(app.tools().clone(), shutdown.clone());
    // His eyes: he watches on where Sir had him watch.
    room_camera::begin(app.tools());
    room_camera::speaks({
        let speaker = app.clone();
        Box::new(move |word| speaker.says_a_word(word))
    });
    // (A monitor that was dark when he ended without a word.)
    tokio::task::spawn_blocking(dark_screens::give_back);
    printer_link::start(app.tools().pim.config().vault().clone());
    watch_and_tell::start(shutdown.clone());
    kit_notes::start(app.tools().clone(), shutdown.clone());
    habits::start(app.tools().clone(), shutdown.clone());
    feeds::start(app.tools().clone(), shutdown.clone());
    tiles::start(app.tools().clone(), shutdown.clone());
    // His index of Sir's documents ("where did I write about …?").
    docs::start(shutdown.clone());
    // The window Sir works in, read whenever it changes ("what do you think of this hook?").
    screen_sense::start(store.clone());
    // The app volumes Sir keeps, set as each app starts to play; the core's mute mark.
    #[cfg(target_os = "linux")]
    sound_events::start();
    audio_mixer::start_keeper(shutdown.clone());

    where_was_i::start(app.tools().clone(), shutdown.clone());
    // A dry line now and then (a long stretch at the PC, a hot GPU).
    kit_wit::start(app.tools().monitor.subscribe());
    // How the game in front runs, a look a minute.
    frames::start(app.tools().monitor.clone());
    // Another program using the microphone in a call: nothing unprompted, his load steps back.
    call_mode::start(app.tools().config.clone(), shutdown.clone());
    // Once a day: a whole copy of the memory database and the settings, the last seven kept.
    backups::start(&cfg.memory_db_path, config::CONFIG_FILE, &cfg.features.minecraft_dir, shutdown.clone());
    // J.A.I.OS: once a day what updates wait (never during a game), and how Secure Boot stands.
    os_orders::start(shutdown.clone());
    // The internet's drop and return, told once each; online reads answer from their last copy.
    diagnostics::start_link_watch(shutdown.clone());
    // live layers (C1): the rain note and the ISS heads-up.
    live_layers::start(app.clone(), shutdown.clone());
    // What his own jobs have to say once done (the radar's sweep, the disk map's scan), spoken
    // as soon as he is free.
    {
        let (speaker, stop) = (app.clone(), shutdown.clone());
        tokio::spawn(async move {
            while !stop.is_cancelled() {
                tokio::time::sleep(Duration::from_millis(400)).await;
                for line in announcements::take() {
                    speaker.raise_alert(line);
                }
                // What was held while Sir was busy, said as one line once he is idle.
                speech_gate::set_state(speaker.tools().protocols.focus_remaining_ms().is_some(), speaker.busy());
                if let Some(line) = speech_gate::due(platform::idle_seconds()) {
                    speaker.raise_alert(line);
                }
            }
        });
    }

    // `[ ⟳ REBOOT LLM ]` and "reboot your language model" reach the engine, the brain and the turn.
    {
        let (interrupting, noticing, saying) = (app.clone(), app.clone(), app.clone());
        llm_reboot::install(llm_reboot::RebootContext {
            llm: Arc::clone(&llm),
            brain: brain.clone(),
            interrupt: Box::new(move || interrupting.interrupt("LLM reboot")),
            notice: Box::new(move |m| noticing.notice(m)),
            say: Box::new(move |line| saying.speak_standalone(line, false, modality::Trigger::Alert)),
        });
    }
    // Load the model and cache the prompt prefix as soon as the engine is up (the live self-test
    // asks the model nothing, so it leaves the GPU alone).
    if !cli.live_test {
        tokio::spawn(music_memory::watch(store.clone()));
        let (warm, engine) = (brain.clone(), Arc::clone(&llm));
        tokio::spawn(async move {
            if engine.settled().await {
                startup_sequence::up(0);
                warm.recall().await;
                platform::until_he_may_work_hard().await;
                warm.prime().await;
            }
            // (An engine that comes up later is one, too.)
            larger_mind::watch(warm).await;
        });
    }
    // Regex compilation for the fast path / speech filters, off the critical path.
    tokio::task::spawn_blocking(|| {
        // (Any order needs these patterns.)
        intents::warm_up();
        while !platform::may_work_hard() {
            std::thread::sleep(Duration::from_secs(1));
        }
        examples::warm_up();
        meaning::warm_up();
        let _ = tts::normalize_for_speech("Warm-up: 5 GB at 40°C, e.g. J.A.I.");
        let _ = shell::blocked_reason("echo warm-up");
    });

    let (tray_tx, tray_rx) = tokio::sync::mpsc::unbounded_channel();
    // His keys in every program (the microphone's goes the tray's way to the app).
    hotkeys::start(app.config().clone(), tray_tx.clone());
    let (mic, of_tray) = (Arc::clone(&controls), app.clone());
    tray::spawn(tray_tx, move || tray::TrayState {
        mic_on: mic.mic_enabled.load(Ordering::Relaxed),
        voice_lock: of_tray.config().read(|c| c.interface.voice_lock),
        guests: speaker_id::guests_welcome(),
        night: hud_feel::night_active(),
        dormant: vram_guard::is_dormant(),
        thinking: thinking_guard::is_thinking(),
        autostart: kit_pc::starts_with_system(),
    });
    spawn_tray_handler(tray_rx, app.clone(), shutdown.clone());
    #[cfg(target_os = "linux")]
    os_link::serve(app.clone());

    if fetch_beside {
        let (cfg, telling) = (cfg.clone(), app.clone());
        tokio::spawn(async move {
            while !platform::may_fetch() && !models::missing(&cfg).is_empty() {
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            let missing = models::ensure(&cfg, &|line| telling.badge(line.to_uppercase())).await;
            models::fetching(false);
            match missing.len() {
                0 => telling.notice("Models: all here, Sir. My ears and my voice are coming up.".to_string()),
                n => telling.fault(format!("Models: {n} could not be fetched. I try again at my next start, Sir.")),
            }
        });
    }
    info!("[READY] Say \"JAI …\". Quit by voice (\"JAI, shut down\"), from the tray icon or the HUD.");
    let finished = tokio::spawn(shutdown_sequence(app.clone(), store, llm, shutdown));
    Started::Running(Session { app, finished, show_hud: cfg.open_ui_on_start, greet: cfg.startup_greeting })
}

/// Waits for the quit signal (voice, HUD power button, tray, Ctrl+C, the session's end), then
/// shuts down in order.
async fn shutdown_sequence(app: app::Jai, store: ConfigStore, llm: Arc<runtime::LlmRuntime>, shutdown: CancellationToken) {
    tokio::select! {
        _ = shutdown.cancelled() => {}
        _ = session_end() => info!("The session ends: I quit."),
        result = tokio::signal::ctrl_c() => {
            if let Err(e) = result {
                warn!("Could not listen for Ctrl+C ({e}); quit from the tray icon or the HUD.");
                shutdown.cancelled().await;
            }
        }
    }
    shutdown.cancel();
    // (Quitting is not failing to start.)
    lifecycle::clear_start_count();
    info!("Shutting down — goodbye, Sir.");
    discord_rpc::holds_on();
    goes_on::end(app.tools());
    tv_show::keep();
    // The engine first: systemd ends it with him, and one that had gone while he still gave
    // Plasma its wallpapers back counted as stopped unexpectedly and was started again.
    llm.shutdown();
    larger_mind::end();
    screen_recorder::end();
    music_memory::end();
    app.announce_shutdown();
    room_camera::end();
    gui::remember_placement(&store);
    store.save_now();
    tray::remove();
    // (Windows that stepped aside for what he showed stand where they stood again.)
    let _ = tokio::task::spawn_blocking(aside::give_back).await;
    let _ = tokio::task::spawn_blocking(dark_screens::give_back).await;
    // KDE: Plasma's desktop gets Sir's wallpaper back while the board still lies beneath it.
    #[cfg(unix)]
    let _ = kde::blocking(wallpaper::give_back_desktop).await;
    // Lets the HUD show that JAI is going offline.
    tokio::time::sleep(Duration::from_millis(250)).await;
    gui::quit();
    // Safety net: a window that cannot be closed must not keep the process alive.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(6));
        warn!("The HUD did not close in time; exiting.");
        std::process::exit(0);
    });
}

/// The session's end (Linux: SIGTERM, as at logout): he quits as if told to, so his settings are
/// kept and Plasma's desktop gets Sir's wallpaper back. Elsewhere it never comes.
async fn session_end() {
    #[cfg(target_os = "linux")]
    if let Ok(mut ended) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        ended.recv().await;
        return;
    }
    std::future::pending::<()>().await
}

/// Tray menu actions → app.
/// A switch of the tray menu: the interface setting changes, silently.
async fn tray_switch(app: &app::Jai, args: serde_json::Value) {
    let outcome = app.tools().execute("configure_interface", &args).await;
    info!("[TRAY] {args} -> {}", outcome.output.lines().next().unwrap_or(""));
}

fn spawn_tray_handler(mut actions: UnboundedReceiver<TrayAction>, app: app::Jai, shutdown: CancellationToken) {
    tokio::spawn(async move {
        while let Some(action) = actions.recv().await {
            match action {
                TrayAction::OpenHud => gui::show(),
                TrayAction::WakeJai => vram_guard::wake("tray"),
                TrayAction::Standby => vram_guard::flush_with_reason("tray"),
                // The switches of the tray menu: the same settings his words change, without
                // a word from him.
                TrayAction::VoiceLock(on) => tray_switch(&app, serde_json::json!({ "voice_lock": on })).await,
                TrayAction::Guests(on) => tray_switch(&app, serde_json::json!({ "voice_guest": on, "voice_guest_minutes": 30 })).await,
                TrayAction::Night(on) => tray_switch(&app, serde_json::json!({ "night_now": on })).await,
                // (As the settings' switch does: the HUD stays where it is.)
                TrayAction::Autostart(on) => {
                    hud_feel::apply(&serde_json::json!({ "start_with_system": on }));
                    info!("[TRAY] start with the system: {on} -> {}", kit_pc::starts_with_system());
                }
                TrayAction::ToggleMic => {
                    let enabled = !app.config_state().mic_enabled;
                    app.handle_command(hud::HudCommand::SetMic { enabled }).await;
                    // (Heard in a game too, where nothing of his is seen: rising on, falling off.)
                    tts::play_cue(if enabled { jai_voice_dsp::Earcon::Materialize } else { jai_voice_dsp::Earcon::Dismiss });
                }
                TrayAction::Quit => {
                    info!("[TRAY] Quit requested");
                    shutdown.cancel();
                }
            }
        }
    });
}
