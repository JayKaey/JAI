//! Every switch in one place (Sir, 2026-11-12: "one panel with search"): a block with a search
//! field, the groups as keys under it, and the settings in groups, each with one line that says
//! what it does. What used to be spread over the VIEW, SCREENS and THEME menus, the drawer, the
//! Theme Studio, the Feature Lab and the Integrations hub is found here; the deeper tools open
//! from their row. "Open settings", VIEW → ALL SETTINGS.

use super::{far, lock, strip_font, strip_ink, strip_muted, ts};
use std::sync::Mutex;
use crate::holo::{self, Face};
use crate::config::{ConfigStore, JaiConfig};
use crate::interface::InterfaceSettings;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Rect, RichText, Rounding, Sense, Ui, Vec2};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const ID: &str = "settings";
const TITLE: &str = "Settings // everything in one place";

static OPEN: AtomicBool = AtomicBool::new(false);
/// The search field takes the keyboard when the panel opens.
static FOCUS: AtomicBool = AtomicBool::new(false);

pub(super) fn open(open: bool) {
    if open && !OPEN.swap(true, Ordering::AcqRel) {
        FOCUS.store(true, Ordering::Release);
        crate::hud_dock::cancel_close(ID);
    } else if !open {
        OPEN.store(false, Ordering::Release);
    }
}

pub(super) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// A deeper tool a row opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Devices,
    ThemeStudio,
    Screens,
    Hub,
    FeatureLab,
    Mixer,
    Hotkeys,
    VoiceSetup,
    Missed,
    Protocols,
    Background,
}

/// What the panel asks of the HUD this frame.
pub(super) enum Out {
    Set(Box<InterfaceSettings>),
    Open(Tool),
    /// A setting outside the interface's: its setter and what it is to be.
    Flag(fn(&mut JaiConfig, bool), bool),
}

#[derive(Clone, Copy)]
enum Control {
    /// A setting that is kept.
    Switch(fn(&InterfaceSettings) -> bool, fn(&mut InterfaceSettings, bool)),
    /// A setting that is kept outside the interface's (what he brings up on his own).
    Flag(fn(&JaiConfig) -> bool, fn(&mut JaiConfig, bool)),
    /// A state of the moment (`hud_feel::apply` with this key).
    Moment(fn(&InterfaceSettings) -> bool, &'static str),
    /// A size, changed a step at a time: (get, set, least, most).
    Size(fn(&InterfaceSettings) -> f32, fn(&mut InterfaceSettings, f32), f32, f32),
    /// One of a few, each a key: (its label, whether it is the one chosen, choosing it).
    Keys(&'static [(&'static str, fn(&InterfaceSettings) -> bool, fn(&mut InterfaceSettings))]),
    /// One of many, from a list that drops: what its first entry ("") is called, the entries,
    /// get, set.
    Pick(&'static str, fn() -> Vec<&'static str>, fn(&InterfaceSettings) -> &String, fn(&mut InterfaceSettings, String)),
    /// A word typed in a field: (get, set), kept once the field is left.
    Text(fn(&InterfaceSettings) -> String, fn(&mut InterfaceSettings, String)),
    /// The HUD's colours: a swatch for each ready-made theme.
    Theme,
    /// A deeper tool, behind a key with this label.
    Open(Tool, &'static str),
    /// The background media: a path field under the row for every monitor and one for each.
    Media,
}

struct Row {
    group: &'static str,
    name: &'static str,
    /// One line: what it does.
    explain: &'static str,
    /// More words the search finds it by.
    words: &'static str,
    control: Control,
}

const fn row(group: &'static str, name: &'static str, explain: &'static str, words: &'static str, control: Control) -> Row {
    Row { group, name, explain, words, control }
}

/// The groups, in the order they stand (each is also a key that shows it alone).
const GROUPS: [&str; 6] = ["LOOK", "SCREENS", "VOICE", "PRESENCE", "NOTICES", "TOOLS"];

/// A PC warning's row: on unless Sir switched that one off (`guardian::WARNINGS`).
macro_rules! warning {
    ($name:literal, $explain:literal, $words:literal, $word:literal) => {
        row("NOTICES", $name, $explain, $words, Control::Flag(|c| crate::guardian::warns(c, $word), |c, on| crate::guardian::set_warning(c, $word, on)))
    };
}

static ROWS: [Row; 79 + cfg!(target_os = "linux") as usize] = [
    row("LOOK", "Theme", "The colours of everything he shows.", "colour color palette gold cyan red green farbe farben design", Control::Theme),
    row("LOOK", "Your own theme", "Build a theme from your own colours, name it and save it.", "theme studio custom create", Control::Open(Tool::ThemeStudio, "THEME STUDIO")),
    // (Only Plasma takes a whole colour scheme from him: no row where nothing would read it.)
    #[cfg(target_os = "linux")]
    row("LOOK", "Desktop in his colours", "KDE Plasma's colour scheme follows his theme. Off: your own scheme and accent again.", "plasma kde colour color scheme accent desktop system farben farbschema akzent", Control::Switch(|s| s.plasma_colours, |s, v| s.plasma_colours = v)),
    row(
        "LOOK",
        "Core",
        "The instrument of rings, or his mind as a globe cut open.",
        "orb emblem simple complex sphere rings kern kugel",
        Control::Keys(&[("SIMPLE", |s| s.core_style != "complex", |s| s.core_style = "simple".into()), ("COMPLEX", |s| s.core_style == "complex", |s| s.core_style = "complex".into())]),
    ),
    row("LOOK", "Core size", "How large the core stands in the middle of the board.", "orb emblem bigger smaller kugel größe", Control::Size(|s| s.orb_scale, |s, v| s.orb_scale = v, 0.4, 2.5)),
    row(
        "LOOK",
        "Opacity",
        "How solid the black behind his light is. Lower lets your wallpaper through, Wallpaper Engine's too.",
        "transparency transparent see through durchsichtig deckkraft wallpaper engine",
        Control::Size(|s| s.opacity as f32 / 100.0, |s, v| s.opacity = (v * 100.0).round() as u8, 0.15, 1.0),
    ),
    row("LOOK", "Name", "The name his window goes by in the taskbar.", "title titel call yourself", Control::Text(|s| s.title.clone(), |s, v| s.title = v)),
    row("LOOK", "How he addresses you", "Sir, your name or anything else; empty, and he leaves the title out.", "address call me sir anrede name title", Control::Text(|s| s.address.clone().unwrap_or_default(), |s, v| s.address = Some(v.trim().to_string()))),
    row("LOOK", "Display finish", "Scan lines, a fine grain and darker edges: the HUD reads as light on glass.", "rough grain scan lines glass scratches", Control::Switch(|s| s.display_finish, |s, v| s.display_finish = v)),
    row("LOOK", "Animations", "Blocks unfold, glide and fold away. Off: everything appears at once.", "motion movement animation bewegung", Control::Switch(|s| s.animations, |s, v| s.animations = v)),
    row("LOOK", "Calm HUD", "The readouts at the top and bottom step back until the mouse comes near.", "quiet dense readouts header telemetry", Control::Switch(|s| s.calm_hud, |s, v| s.calm_hud = v)),
    row("LOOK", "Status pill", "The word at the top that says what he is doing: LISTENING, THINKING, SPEAKING.", "state", Control::Switch(|s| s.status_pill, |s, v| s.status_pill = v)),
    row("LOOK", "Voice ring", "Your voice as a ring of ticks round the emblem while you speak.", "rim microphone level", Control::Switch(|s| s.voice_rim, |s, v| s.voice_rim = v)),
    row("LOOK", "Conversation block", "What you said and what he answers, in a block above the bottom strip.", "comms captions", Control::Switch(|s| s.comms_block, |s, v| s.comms_block = v)),
    row("LOOK", "Edge light", "The screen's edges glow for a moment when something happens.", "glow notification alert", Control::Switch(|s| s.edge_light, |s, v| s.edge_light = v)),
    row("LOOK", "Music visuals", "The emblem moves with the music that plays on the PC.", "visualiser visualizer spectrum song", Control::Switch(|s| s.music_visuals, |s, v| s.music_visuals = v)),
    row("LOOK", "Text size", "How large the text is.", "font bigger smaller schrift größer kleiner", Control::Size(|s| s.font_scale, |s, v| s.font_scale = v, 0.8, 1.6)),
    row("LOOK", "Zoom", "How large everything is.", "scale bigger smaller", Control::Size(|s| s.scale, |s, v| s.scale = v, 0.7, 1.6)),
    row("LOOK", "Party lyrics style", "Use each song's own effects and changing styles, or keep one style by name.", "lyrics animation party songtext stil effekt", Control::Pick("Changing", || crate::party_lyrics::choices(false), |s| &s.party_style, |s, v| s.party_style = v)),
    row("LOOK", "Party lyrics colours", "The colours of the song's cover, or the same set for every song.", "lyrics party songtext farben cover color", Control::Pick("From the cover", || crate::party_lyrics::choices(true), |s| &s.party_colours, |s, v| s.party_colours = v)),
    row("LOOK", "Party lyrics effects", "Words act out what they say: fire burns, a goblin grins, the sun comes up.", "lyrics party songtext effekte word words special animation", Control::Switch(|s| s.party_effects, |s, v| s.party_effects = v)),
    row("LOOK", "Block World hero", "The Minecraft name whose skin the hero of Block World wears; empty, and he is Steve.", "party lyrics minecraft skin player hero spieler fairy block world", Control::Text(|s| s.party_hero.clone(), |s, v| s.party_hero = v.trim().to_string())),
    row("LOOK", "Block World fairy", "The Minecraft name whose skin the fairy of Block World wears; empty, and she is Alex.", "party lyrics minecraft skin player fairy fee spielerin block world", Control::Text(|s| s.party_fairy.clone(), |s, v| s.party_fairy = v.trim().to_string())),
    // (He is always the desktop's background, Sir's own wish of 2026-11-20: the shapes of a
    // board in a window of its own, fullscreen, spanned, framed, on top, are no setting of his.)
    row("SCREENS", "Floating core", "Only the core, in a small window that floats over your work.", "pure orb mode kugel", Control::Switch(|s| s.orb_mode, |s, v| s.orb_mode = v)),
    row("SCREENS", "Windows may overlap", "Off: the windows in the way of what he shows step aside, and go back when it closes.", "stack cascade aside beside make room move windows", Control::Switch(|s| s.allow_window_overlap, |s, v| s.allow_window_overlap = v)),
    row("SCREENS", "Mini mode", "A slim strip at the top of a screen, in front of everything, for gaming or work.", "strip bar small compact leiste klein", Control::Switch(|s| s.mini_strip, |s, v| s.mini_strip = v)),
    row("SCREENS", "Background on every monitor", "As the background he covers all your monitors; off: your first one only.", "wallpaper desktop span all monitors every screen alle monitore bildschirme hintergrund", Control::Switch(|s| s.background_all_monitors, |s, v| s.background_all_monitors = v)),
    row("SCREENS", "Background media", "A picture, a video or a folder of pictures (a slideshow) on the black, for every monitor or each.", "wallpaper picture video slideshow image photo path folder hintergrund bild diashow ordner", Control::Media),
    row(
        "SCREENS",
        "Media mode",
        "Behind the board (dimmed), or alone: the board comes only when he is spoken to.",
        "background wallpaper picture video whole fill only black hintergrund",
        Control::Keys(&[("BEHIND THE BOARD", |s| s.bg_mode != "whole", |s| s.bg_mode = "behind".into()), ("WHOLE BACKGROUND", |s| s.bg_mode == "whole", |s| s.bg_mode = "whole".into())]),
    ),
    row(
        "SCREENS",
        "Slideshow time",
        "How long each picture of a slideshow stays before it fades into the next.",
        "background interval seconds minutes diashow wechsel sekunden hintergrund",
        Control::Keys(&[("10 S", |s| s.bg_interval == 10, |s| s.bg_interval = 10), ("30 S", |s| s.bg_interval == 30, |s| s.bg_interval = 30), ("1 MIN", |s| s.bg_interval == 60, |s| s.bg_interval = 60), ("5 MIN", |s| s.bg_interval == 300, |s| s.bg_interval = 300)]),
    ),
    row("SCREENS", "Video sound", "A background video plays its sound. Off: it is silent.", "audio mute ton stumm hintergrund", Control::Switch(|s| s.bg_sound, |s, v| s.bg_sound = v)),
    row("SCREENS", "Media dimming", "How much black lies over the media behind the board, so the board reads.", "background dark darker brightness dunkler hell hintergrund", Control::Size(|s| s.bg_dim, |s, v| s.bg_dim = v, 0.0, 0.9)),
    row("SCREENS", "Words beside the corner orb", "What is said stands beside the orb in its corner. Off: the orb alone.", "info information window plate text orb corner kugel", Control::Switch(|s| s.orb_words, |s, v| s.orb_words = v)),
    row("SCREENS", "Corner orb", "The orb comes out to a corner while your windows cover the core.", "orb corner kugel ecke fly out", Control::Switch(|s| s.corner_orb, |s, v| s.corner_orb = v)),
    row("SCREENS", "Corner orb only while he speaks", "Not for his name heard or a short order like play or stop: only while he talks.", "orb corner kugel ecke talking speaking spricht", Control::Switch(|s| s.corner_orb_speaking_only, |s, v| s.corner_orb_speaking_only = v)),
    row("SCREENS", "Corner orb size", "How large the orb is in its corner (the wheel over it does the same).", "orb size bigger smaller kugel größe", Control::Size(|s| s.corner_orb_scale, |s, v| s.corner_orb_scale = v, 0.6, 1.8)),
    row("SCREENS", "Desktop clock", "As the desktop's backdrop: the time under the emblem. Drag it anywhere.", "clock time uhr uhrzeit", Control::Switch(|s| s.desk_clock, |s, v| s.desk_clock = v)),
    row("SCREENS", "Clock: seconds", "The desktop clock shows its seconds.", "clock uhr sekunden", Control::Switch(|s| s.desk_clock_seconds, |s, v| s.desk_clock_seconds = v)),
    row("SCREENS", "Clock: twelve hours", "The desktop clock counts twelve hours with AM and PM, not twenty-four.", "clock uhr 12 24 am pm", Control::Switch(|s| s.desk_clock_12h, |s, v| s.desk_clock_12h = v)),
    row("SCREENS", "Clock: date", "The date stands under the desktop clock.", "clock uhr datum", Control::Switch(|s| s.desk_clock_date, |s, v| s.desk_clock_date = v)),
    row("SCREENS", "Now playing", "As the desktop's backdrop: the song that plays stands beside the core.", "now playing song music track widget lied musik", Control::Switch(|s| s.now_playing, |s, v| s.now_playing = v)),
    row("SCREENS", "Background", "Your pictures, videos or a slideshow behind the board, for every monitor or for each.", "background wallpaper picture video slideshow hintergrund bild diashow", Control::Open(Tool::Background, "BACKGROUND")),
    row("SCREENS", "Monitors", "Which monitor the board is on.", "screens display bildschirm monitor", Control::Open(Tool::Screens, "SCREENS")),
    row("VOICE", "Live words", "Your words appear under the emblem while you speak (paused while a game runs).", "captions transcript mitschrift worte", Control::Switch(|s| s.live_words, |s, v| s.live_words = v)),
    row("VOICE", "Lyrics", "The words of the song that plays, line by line as it goes.", "song text sing along songtext liedtext musik", Control::Switch(|s| s.lyrics, |s, v| s.lyrics = v)),
    row("VOICE", "Live subtitles", "What the PC plays (a video, a call) as subtitles at the bottom of the screen.", "captions untertitel stream call", Control::Switch(|s| s.subtitles, |s, v| s.subtitles = v)),
    row("VOICE", "Subtitles in English", "The live subtitles translated into English.", "translate translation übersetzen englisch untertitel", Control::Switch(|s| s.subtitles_translate, |s, v| s.subtitles_translate = v)),
    row("VOICE", "Learn my voice", "One minute of reading aloud: he tunes his hearing to your voice and microphone.", "set-up setup calibrate wake name jay stimme lernen einrichten", Control::Open(Tool::VoiceSetup, "START")),
    row("VOICE", "Only obey me", "He answers to your voice alone, and learns it as you speak.", "lock speaker stranger everyone guest stimme sperre gast gäste", Control::Switch(|s| s.voice_lock, |s, v| s.voice_lock = v)),
    row("VOICE", "Short confirmations", "After an order he says it is done, without repeating what you just said.", "brief acknowledge talk less echo kurz bestätigung", Control::Switch(|s| s.brief_confirmations, |s, v| s.brief_confirmations = v)),
    row("VOICE", "Sound cues", "The short sounds when a block opens or closes, a report is ready, something fails.", "sounds earcons beep töne klänge", Control::Switch(|s| s.sound_cues, |s, v| s.sound_cues = v)),
    row("VOICE", "Microphone, devices and memory", "Pick the microphone and speaker, the wake word's strictness, what he remembers.", "audio input output drawer mikrofon lautsprecher geräte", Control::Open(Tool::Devices, "OPEN")),
    row("VOICE", "Mixer", "A fader for the master volume and for every program that plays sound.", "volume loud quiet lautstärke laut leise", Control::Open(Tool::Mixer, "MIXER")),
    row("VOICE", "Hotkeys", "His keys in every program and game: microphone, windows, console, wake.", "keyboard shortcut mute key microphone hotkey tastenkürzel taste stumm mikrofon", Control::Open(Tool::Hotkeys, "HOTKEYS")),
    row(
        "PRESENCE",
        if cfg!(windows) { "Start with Windows" } else { "Start at login" },
        "He starts by himself when you log in. Off: only when you start him.",
        "autostart startup boot login sign in automatically system hochfahren anmelden systemstart",
        Control::Moment(|_| crate::kit_pc::starts_with_system(), "start_with_system"),
    ),
    row("PRESENCE", "Start muted", "He starts with the microphone off; your mute key or a click on the meter turns it on.", "mute microphone mic stumm mikrofon boot", Control::Switch(|s| s.start_muted, |s, v| s.start_muted = v)),
    row("PRESENCE", "Watch my screen", "He reads the window you work in as it changes. Never a password manager or a private window.", "see screen read ocr window bildschirm sehen lesen fenster", Control::Switch(|s| s.screen_sense, |s, v| s.screen_sense = v)),
    row("PRESENCE", "Start-up sequence", "He powers up with a short sequence, a longer one after a long time away.", "boot greeting start begrüßung", Control::Switch(|s| s.startup_sequence, |s, v| s.startup_sequence = v)),
    row("PRESENCE", "Idle screen", "Unused for five minutes, the HUD dims to the clock, your next appointment and the weather.", "screensaver away dim clock ruhebildschirm uhr", Control::Switch(|s| s.idle_screen, |s, v| s.idle_screen = v)),
    row("PRESENCE", "Night mode by the clock", "From 22:00 to 6:00 he is dimmer, makes no sounds and speaks quietly and briefly.", "evening late dark nacht nachtmodus abend", Control::Switch(|s| s.night_mode, |s, v| s.night_mode = v)),
    row("PRESENCE", "Night mode tonight", "On or off for this night only; the clock decides again in the morning.", "now", Control::Moment(|s| crate::hud_feel::night(s.night_mode), "night_now")),
    row(
        "PRESENCE",
        "Quiet hours",
        "When night mode starts and ends: he speaks lower and shorter, and holds what is not urgent.",
        "quiet night hours schedule leise nacht ruhezeit",
        Control::Keys(&[
            ("22-07", |s| (s.quiet_from, s.quiet_until) == (22, 7), |s| (s.quiet_from, s.quiet_until) = (22, 7)),
            ("23-07", |s| (s.quiet_from, s.quiet_until) == (23, 7), |s| (s.quiet_from, s.quiet_until) = (23, 7)),
            ("21-06", |s| (s.quiet_from, s.quiet_until) == (21, 6), |s| (s.quiet_from, s.quiet_until) = (21, 6)),
            ("00-08", |s| (s.quiet_from, s.quiet_until) == (0, 8), |s| (s.quiet_from, s.quiet_until) = (0, 8)),
        ]),
    ),
    row(
        "PRESENCE",
        "Late-night remark",
        "After this hour, the first order of the night earns one dry remark about the time. Off: never.",
        "late night hour remark spät nacht uhr",
        Control::Keys(&[
            ("OFF", |s| s.late_night_hour == 0, |s| s.late_night_hour = 0),
            ("1 AM", |s| s.late_night_hour == 1, |s| s.late_night_hour = 1),
            ("2 AM", |s| s.late_night_hour == 2, |s| s.late_night_hour = 2),
            ("3 AM", |s| s.late_night_hour == 3, |s| s.late_night_hour = 3),
        ]),
    ),
    row("PRESENCE", "What did I miss?", "The notifications of the last hours.", "notifications history missed benachrichtigungen verpasst", Control::Open(Tool::Missed, "SHOW")),
    row("NOTICES", "Call mode", "While you are in a call he says nothing unprompted. Other programs keep their volume.", "call meeting discord zoom teams microphone anruf besprechung", Control::Flag(|c| c.call_mode, |c, on| c.call_mode = on)),
    row("NOTICES", "Notifications", "Everything he brings up on his own. Off: he waits until you ask.", "notify alert warning proactive pc benachrichtigung meldung warnung", Control::Flag(|c| c.proactive_alerts, |c, on| c.proactive_alerts = on)),
    warning!("Memory warnings", "He says so when the PC's memory is nearly full, and what fills it.", "ram arbeitsspeicher notification alert warnung", "memory"),
    warning!("Graphics memory warnings", "He says so when the graphics card's memory is nearly full.", "vram gpu grafikspeicher notification alert warnung", "graphics memory"),
    warning!("Heat warnings", "He says so when the processor or the graphics card runs too hot.", "temperature hot overheating hitze temperatur notification alert warnung", "heat"),
    warning!("Processor warnings", "He says so when the processor is at its limit for over a minute.", "cpu busy load prozessor notification alert warnung", "processor"),
    warning!("Failed builds", "He shows a card when a Gradle build on this PC fails.", "gradle compile minecraft mod kompilieren fehler notification alert warnung", "failed builds"),
    warning!("Drive space warnings", "He says so, once a day, when a drive is nearly full.", "disk storage full speicherplatz festplatte notification alert warnung", "drive"),
    row("NOTICES", "Rain heads-up", "A note shortly before it rains where you are.", "rain regen weather wetter notification alert", Control::Flag(|c| c.live_layers.rain_heads_up, |c, on| c.live_layers.rain_heads_up = on)),
    row("NOTICES", "Weather warnings", "Official warnings of severe weather where you are.", "storm unwetter wetter warnung notification alert", Control::Flag(|c| c.live_layers.weather_warnings, |c, on| c.live_layers.weather_warnings = on)),
    row("NOTICES", "Knock alert", "When someone knocks, he tells you, a little louder over the music.", "door knocking klopfen notification", Control::Flag(|c| c.acoustic.knock_alert, |c, on| c.acoustic.knock_alert = on)),
    row("TOOLS", "Remember my music", "The songs you listen to, kept on this PC alone: the last one, the most played, yesterday's.", "music history songs heard listened spotify sonora musik lieder gehört verlauf", Control::Flag(|c| c.music_memory, |c, on| c.music_memory = on)),
    row("TOOLS", "Larger language model", "Smarter answers from the graphics card while no game or call runs. Fetched once, 2.7 GB.", "brain mind smarter bigger model llm gpu vram ai klüger größeres sprachmodell grafikkarte ki", Control::Flag(|c| c.larger_mind, |c, on| c.larger_mind = on)),
    row("TOOLS", "Accounts and services", "E-mail, calendar, school, Discord, the phone link: the Integrations hub.", "integrations hub webuntis itslearning whatsapp", Control::Open(Tool::Hub, "HUB")),
    row("TOOLS", "Protocols", "What you say, or what happens by itself, and what he does then: set up and changed by hand.", "protocol routine automation trigger when whenever rule protokoll routine", Control::Open(Tool::Protocols, "PROTOCOLS")),
    row("TOOLS", "Everything he can do", "The Feature Lab: every ability, each with a button to try it.", "features lab abilities help funktionen hilfe", Control::Open(Tool::FeatureLab, "FEATURE LAB")),
];

fn rows() -> impl Iterator<Item = &'static Row> {
    ROWS.iter()
}

/// What every `Flag` row shows, read from the settings (one for each of `ROWS`, in its order).
pub(super) fn flags(c: &JaiConfig) -> Vec<bool> {
    rows().map(|r| matches!(r.control, Control::Flag(get, _) if get(c))).collect()
}

// ---- the same rows on Sir's phone, as its own switches (`satellite`, `/api/settings`) ----

/// Every theme there is: what it is kept as, and its name.
fn themes() -> impl Iterator<Item = (String, String)> {
    let own = crate::theme_store::custom_themes().into_iter().map(|t| (t.key(), t.name));
    let of_the_song = (crate::theme_song::NAME.to_string(), crate::holo_theme::label(crate::theme_song::NAME));
    crate::holo_theme::PRESETS.iter().map(|(name, label, _)| (name.to_string(), label.to_string())).chain([of_the_song]).chain(own)
}

/// What the phone's page shows of them, in their order: all but what a window of the PC is needed for.
pub(crate) fn for_page(c: &JaiConfig) -> Vec<Value> {
    let i = &c.interface;
    // (A slider's steps reach its end only where the end is a round number.)
    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    rows()
        .filter_map(|row| {
            let (kind, value) = match row.control {
                Control::Switch(get, _) | Control::Moment(get, _) => ("switch", json!(get(i))),
                Control::Flag(get, _) => ("switch", json!(get(c))),
                Control::Size(get, _, least, most) => ("size", json!([round(get(i)), round(least), round(most)])),
                Control::Keys(keys) => ("keys", keys.iter().map(|(label, chosen, _)| json!([label, chosen(i)])).collect()),
                Control::Pick(first, all, get, _) => ("pick", json!({ "at": get(i), "all": all().into_iter().map(|name| [name, if name.is_empty() { first } else { name }]).collect::<Vec<_>>() })),
                Control::Text(get, _) => ("text", json!(get(i))),
                Control::Theme => ("pick", json!({ "at": crate::holo_theme::preset_name(&i.hud_palette).unwrap_or(&i.hud_palette), "all": themes().collect::<Vec<_>>() })),
                Control::Open(..) | Control::Media => return None,
            };
            Some(json!({ "group": row.group, "name": row.name, "explain": row.explain, "kind": kind, "value": value }))
        })
        .collect()
}

/// What Sir changed there: the row's name and its new value. Whether that row takes it.
pub(crate) fn from_page(config: &ConfigStore, name: &str, value: &Value) -> bool {
    let Some(row) = rows().find(|row| row.name == name) else { return false };
    let mut next = config.read(|c| c.interface.clone());
    match (&row.control, value) {
        (Control::Flag(_, set), Value::Bool(on)) => {
            config.update(|c| set(c, *on));
            return true;
        }
        (Control::Moment(_, key), Value::Bool(on)) => {
            crate::hud_feel::apply(&json!({ *key: on }));
            return true;
        }
        (Control::Switch(_, set), Value::Bool(on)) => set(&mut next, *on),
        (Control::Size(_, set, least, most), Value::Number(to)) => set(&mut next, (to.as_f64().unwrap_or_default() as f32).clamp(*least, *most)),
        (Control::Keys(keys), Value::String(to)) => match keys.iter().find(|(label, ..)| label == to) {
            Some((_, _, choose)) => choose(&mut next),
            None => return false,
        },
        (Control::Pick(_, all, _, set), Value::String(to)) if all().contains(&to.as_str()) => set(&mut next, to.clone()),
        (Control::Theme, Value::String(to)) if themes().any(|(name, _)| name == *to) => next.hud_palette = to.clone(),
        (Control::Text(_, set), Value::String(to)) => set(&mut next, to.chars().filter(|c| !c.is_control()).take(60).collect()),
        _ => return false,
    }
    next.sanitize();
    super::keep_interface(config, next);
    true
}

/// Whether `row` answers the search: every word typed is found in its group, name, line or
/// extra words.
fn answers(row: &Row, needle: &str) -> bool {
    let hay = format!("{} {} {} {}", row.group, row.name, row.explain, row.words).to_lowercase();
    needle.to_lowercase().split_whitespace().all(|word| hay.contains(word))
}

/// Whether the panel has something about `what` ("voice", "music").
pub fn has(what: &str) -> bool {
    what.len() > 2 && rows().any(|row| answers(row, what))
}

/// Whether a row is of any use on the screen it is drawn for: what comes up beside the keyboard alone is no row of the
/// phone's, and the TV opens nothing.
fn useful(row: &Row) -> bool {
    match row.control {
        Control::Open(tool, _) => !far::far() || far::phone() && matches!(tool, Tool::FeatureLab | Tool::Mixer | Tool::Missed | Tool::Protocols),
        _ => true,
    }
}

/// A size one step on (`up`) or back, kept between `least` and `most`: steps of five percent.
fn stepped(value: f32, up: bool, least: f32, most: f32) -> f32 {
    let step = ((value * 20.0).round() + if up { 1.0 } else { -1.0 }) / 20.0;
    step.clamp(least, most)
}

/// A switch (the kit's): the whole of it is the target. Returns whether it was pressed.
fn switch(ui: &mut Ui, on: bool) -> bool {
    let mut shown = on;
    crate::holo_ui::toggle(ui, &mut shown, "").clicked()
}

/// A key (`lit`: it stands for what is chosen now).
fn key(ui: &mut Ui, label: &str, lit: bool) -> bool {
    if far::tv() && lit {
        crate::holo_ui::says(ui, label);
    }
    crate::holo_ui::key_on(ui, label, lit).clicked()
}

/// The search field: the word SEARCH and a slot that lights while it has the keyboard.
fn search(ui: &mut Ui, needle: &mut String) {
    ui.horizontal(|ui| {
        let (tag, _) = ui.allocate_exact_size(vec2(56.0, 22.0), Sense::hover());
        let edit = egui::TextEdit::singleline(needle).hint_text("a word: night, voice, colour …").desired_width(ui.available_width()).font(FontId::proportional(ts(13.5))).text_color(strip_ink());
        let response = crate::holo_ui::slot(ui, edit);
        // (Level with the field: a phone's is higher than the word.)
        holo::text(ui.painter(), egui::pos2(tag.left(), response.rect.center().y), Align2::LEFT_CENTER, Face::Label, "SEARCH", 8.0, strip_muted());
        if FOCUS.swap(false, Ordering::AcqRel) {
            response.request_focus();
        }
    });
}

fn body(ui: &mut Ui, iface: &InterfaceSettings, flags: &[bool]) -> Option<Out> {
    let mut out = None;
    let text_id = egui::Id::new("jai_settings_search");
    let mut needle = ui.data(|d| d.get_temp::<String>(text_id)).unwrap_or_default();
    // (On the TV everything stands, for nobody types or presses there.)
    if far::tv() {
        needle.clear();
    } else {
        search(ui, &mut needle);
        ui.add_space(6.0);
    }
    // The groups as keys: one click shows a group alone, ALL shows everything. (Wrapped: a phone's
    // screen takes them in two lines.)
    let mut groups = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if key(ui, "ALL", needle.trim().is_empty()) {
            needle.clear();
        }
        for group in GROUPS {
            if key(ui, &format!("{group}"), needle.trim().eq_ignore_ascii_case(group)) {
                needle = group.to_lowercase();
            }
        }
    };
    if !far::tv() {
        ui.horizontal_wrapped(&mut groups);
    }
    ui.data_mut(|d| d.insert_temp(text_id, needle.clone()));
    ui.add_space(4.0);
    let shown: Vec<&Row> = rows().filter(|r| useful(r) && answers(r, &needle)).collect();
    if shown.is_empty() {
        let room = ui.available_rect_before_wrap();
        crate::holo_block::empty(ui, room, "No setting answers to that. Try another word.");
        return None;
    }
    let accent = crate::hud_board::active_colour();
    let kept = crate::holo_block::faded(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
        let mut group = "";
        // Where each group's name stands (for the one kept at the top).
        let mut headers: Vec<(&str, f32)> = Vec::new();
        for (k, row) in shown.iter().enumerate() {
            if row.group != group {
                group = row.group;
                ui.add_space(if k == 0 { 4.0 } else { 14.0 });
                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                group_title(ui.painter(), line, group);
                headers.push((group, line.top()));
                ui.add_space(4.0);
            }
            // The row under the pointer stands out a little: painted under it once its height is known.
            let band_at = ui.painter().add(egui::Shape::Noop);
            let (start, width) = (ui.cursor().min, ui.available_width());
            // (Room for the keys as wide as they are: a long pair never lies over the line.)
            let control = match row.control {
                Control::Theme => 250.0,
                Control::Keys(keys) => keys.iter().map(|(label, ..)| crate::holo_kit::key_width(ui.painter(), label) + 4.0).sum::<f32>() + 12.0,
                _ => 150.0,
            };
            // Where that leaves its words too little room (a phone's screen), it stands under them.
            let under = width - control < 180.0;
            let lay = |ui: &mut Ui| {
                ui.set_min_height(44.0);
                ui.allocate_ui_with_layout(vec2(if under { width } else { width - control }, 44.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(lit(row.name, &needle, FontId::new(ts(14.5), super::label_family()), strip_ink(), accent));
                    ui.add(egui::Label::new(lit(row.explain, &needle, FontId::proportional(ts(11.5)), strip_muted(), accent)).wrap());
                });
                let controls = |ui: &mut Ui| match row.control {
                    Control::Switch(get, set) => {
                        let on = get(iface);
                        if switch(ui, on) {
                            let mut next = iface.clone();
                            set(&mut next, !on);
                            out = Some(Out::Set(Box::new(next)));
                        }
                    }
                    Control::Flag(_, set) => {
                        let on = rows().position(|r| std::ptr::eq(r, *row)).and_then(|at| flags.get(at)).copied().unwrap_or(false);
                        if switch(ui, on) {
                            out = Some(Out::Flag(set, !on));
                        }
                    }
                    Control::Moment(get, key) => {
                        let on = get(iface);
                        if switch(ui, on) {
                            crate::hud_feel::apply(&json!({ key: !on }));
                        }
                    }
                    Control::Size(get, set, least, most) => {
                        // A step at a time: the panel never jumps under a dragged handle.
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let value = get(iface);
                        let up = key(ui, "+", false);
                        ui.label(RichText::new(format!("{:>3.0}%", value * 100.0)).font(strip_font()).color(strip_ink()));
                        let down = key(ui, "-", false);
                        if up != down {
                            let stepped = stepped(value, up, least, most);
                            if (stepped - value).abs() > 0.001 {
                                let mut next = iface.clone();
                                set(&mut next, stepped);
                                next.sanitize();
                                out = Some(Out::Set(Box::new(next)));
                            }
                        }
                    }
                    Control::Keys(keys) => {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // (Laid from the right: the last key first.)
                        for (label, chosen, choose) in keys.iter().rev() {
                            if key(ui, label, chosen(iface)) && !chosen(iface) {
                                let mut next = iface.clone();
                                choose(&mut next);
                                out = Some(Out::Set(Box::new(next)));
                            }
                        }
                    }
                    Control::Pick(first, all, get, set) => {
                        let label = |name: &str| if name.is_empty() { first.to_string() } else { name.to_string() };
                        crate::holo_ui::Picker::from_id_salt(row.name).width(140.0).selected_text(label(get(iface))).show_ui(ui, |ui| {
                            for name in all() {
                                if crate::holo_ui::item(ui, label(name), get(iface) == name).clicked() && get(iface) != name {
                                    let mut next = iface.clone();
                                    set(&mut next, name.to_string());
                                    out = Some(Out::Set(Box::new(next)));
                                }
                            }
                        });
                    }
                    Control::Text(get, set) => {
                        // What is typed is kept until the field is left, then it is the setting.
                        let id = egui::Id::new(("jai_settings_text", row.name));
                        let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| get(iface));
                        if far::tv() {
                            crate::holo_ui::says(ui, &text);
                        }
                        let field = crate::holo_ui::slot(ui, egui::TextEdit::singleline(&mut text).desired_width(130.0).font(FontId::proportional(ts(13.5))).text_color(strip_ink()));
                        if field.has_focus() {
                            ui.data_mut(|d| d.insert_temp(id, text));
                        } else if ui.data_mut(|d| d.remove_temp::<String>(id)).is_some() && text.trim() != get(iface) {
                            let mut next = iface.clone();
                            set(&mut next, text);
                            next.sanitize();
                            out = Some(Out::Set(Box::new(next)));
                        }
                    }
                    Control::Theme => {
                        // A leaning swatch for each ready-made theme and his six newest own ones,
                        // in as many lines as they need: its accent over its deep tone; the one in
                        // use stands full size on a rule of its own light.
                        let own = crate::theme_store::custom_themes();
                        let all: Vec<_> = (crate::holo_theme::PRESETS.iter().map(|(name, _, look)| (name.to_string(), crate::holo_theme::label(name), *look)))
                            .chain([(crate::theme_song::NAME.to_string(), "THE SONG'S ALBUM COVER".to_string(), crate::theme_song::theme())])
                            .chain(own.iter().skip(own.len().saturating_sub(6)).map(|t| (t.key(), t.name.clone(), t.theme())))
                            .collect();
                        // (For a finger larger.)
                        let side = if far::far() { 34.0 } else { 22.0 };
                        let across = (((ui.available_width().min(if under { width } else { control }) + 3.0) / (side + 3.0)) as usize).clamp(1, all.len());
                        let (grid, _) = ui.allocate_exact_size(vec2(across as f32, all.len().div_ceil(across) as f32) * (side + 3.0) - Vec2::splat(3.0), Sense::hover());
                        for (k, (name, label, palette)) in all.into_iter().enumerate() {
                            let rect = Rect::from_min_size(grid.min + vec2((k % across) as f32, (k / across) as f32) * (side + 3.0), Vec2::splat(side));
                            let response = ui.interact(rect, ui.id().with(("theme", &name)), Sense::click());
                            let chosen = iface.hud_palette == name;
                            let p = ui.painter();
                            let swatch = rect.shrink2(vec2(1.0, if response.hovered() || chosen { 2.0 } else { 5.0 }));
                            let (top, foot) = swatch.split_top_bottom_at_fraction(0.7);
                            holo::fill(p, &crate::holo_kit::leaning(top), palette.accent());
                            holo::fill(p, &crate::holo_kit::leaning(foot), palette.deep());
                            if chosen {
                                holo::rule(p, rect.left_bottom(), rect.right_bottom(), palette.hot());
                            }
                            if response.on_hover_text(label).clicked() && !chosen {
                                let mut next = iface.clone();
                                next.hud_palette = name;
                                out = Some(Out::Set(Box::new(next)));
                            }
                        }
                    }
                    Control::Open(tool, label) => {
                        if key(ui, label, false) {
                            out = Some(Out::Open(tool));
                        }
                    }
                    Control::Media => {}
                };
                if under {
                    ui.allocate_ui_with_layout(vec2(width, 30.0), Layout::right_to_left(Align::Center).with_main_wrap(true), controls);
                } else {
                    ui.with_layout(Layout::right_to_left(Align::Center), controls);
                }
            };
            if under {
                ui.horizontal_wrapped(lay);
            } else {
                ui.horizontal(lay);
            }
            if matches!(row.control, Control::Media) {
                if let Some(set) = media_fields(ui, iface) {
                    out = Some(set);
                }
            }
            let band = Rect::from_min_max(start - vec2(4.0, 2.0), pos2(start.x + width + 4.0, ui.cursor().min.y + 2.0));
            if ui.rect_contains_pointer(band) {
                ui.painter().set(band_at, egui::Shape::rect_filled(band, Rounding::ZERO, holo::a(strip_ink(), 0.045)));
            }
            // A hairline between two rows of a group (a group's title has its own).
            ui.add_space(ROW_GAP / 2.0);
            if shown.get(k + 1).is_some_and(|next| next.group == row.group) {
                let y = ui.cursor().min.y;
                holo::rule(ui.painter(), pos2(start.x, y), pos2(start.x + width, y), holo::a(strip_ink(), 0.10));
            }
            ui.add_space(ROW_GAP / 2.0);
        }
        ui.add_space(8.0);
        // The group of the rows at the top stays named there while they scroll by.
        let top = ui.clip_rect().top();
        headers.iter().rev().find(|(_, y)| *y < top - 1.0).map(|&(group, _)| (group, top))
    });
    // (Painted after the scroll area: over its fade, which would dim it.)
    if let Some((group, top)) = kept.inner {
        let band = Rect::from_min_size(pos2(kept.inner_rect.left(), top), vec2(kept.inner_rect.width(), 22.0));
        // (It takes the clicks too: the half-hidden row under it is not there to be pressed.)
        ui.interact(band, ui.id().with("kept_group_title"), Sense::click());
        ui.painter().rect_filled(band, Rounding::ZERO, super::block_slate());
        group_title(ui.painter(), band, group);
    }
    out
}

/// Space between two rows (a hairline halfway).
const ROW_GAP: f32 = 12.0;

/// A group's name and a hairline after it, in `line`.
fn group_title(p: &egui::Painter, line: Rect, group: &str) {
    // (Numbered as the groups stand in the row of keys.)
    let index = GROUPS.iter().position(|g| *g == group).map_or(String::new(), |k| format!("{:02}", k + 1));
    crate::holo_kit::section(p, pos2(line.left(), line.center().y - 6.0), line.width(), &index, group, 1.0);
}

/// `text` with each word of the search lit in the accent (the panel's search highlight).
fn lit(text: &str, needle: &str, font: FontId, colour: Color32, accent: Color32) -> egui::text::LayoutJob {
    let lower = text.to_lowercase();
    let mut marks = vec![false; text.len()];
    // (A letter whose small form is longer, rare outside Turkish, leaves the line unlit.)
    if lower.len() == text.len() {
        for word in needle.to_lowercase().split_whitespace() {
            for (at, _) in lower.match_indices(word) {
                marks[at..at + word.len()].fill(true);
            }
        }
    }
    let mut job = egui::text::LayoutJob::default();
    let mut i = 0;
    while i < text.len() {
        let on = marks[i];
        let mut j = i + 1;
        while j < text.len() && (marks[j] == on || !text.is_char_boundary(j)) {
            j += 1;
        }
        let format = egui::TextFormat { font_id: font.clone(), color: if on { accent } else { colour }, background: if on { accent.gamma_multiply(0.16) } else { Color32::TRANSPARENT }, ..Default::default() };
        job.append(&text[i..j], 0.0, format);
        i = j;
    }
    job
}

/// Under "Background media": a path field for every monitor and, with more than one, for each.
/// What is typed is kept until the field is left, then it is the source (or why not is said).
fn media_fields(ui: &mut Ui, iface: &InterfaceSettings) -> Option<Out> {
    let mut out = None;
    let monitors = crate::monitors::recent();
    let mut keys = vec![(crate::bg_media::ALL.to_string(), "EVERY MONITOR".to_string())];
    if monitors.len() > 1 {
        keys.extend(monitors.iter().map(|m| (m.index.to_string(), format!("MONITOR {}", m.index))));
    }
    for (key, label) in keys {
        ui.horizontal(|ui| {
            let (tag, _) = ui.allocate_exact_size(vec2(104.0, 22.0), Sense::hover());
            holo::text(ui.painter(), tag.left_center(), Align2::LEFT_CENTER, Face::Label, &label, 8.0, strip_muted());
            let id = egui::Id::new(("jai_settings_media", &key));
            let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| iface.bg_media.get(&key).cloned().unwrap_or_default());
            let edit = egui::TextEdit::singleline(&mut text).hint_text("path of a picture, video (H.264 MP4) or folder").desired_width(ui.available_width()).font(FontId::proportional(ts(12.5))).text_color(strip_ink());
            if crate::holo_ui::slot(ui, edit).has_focus() {
                ui.data_mut(|d| d.insert_temp(id, text));
            } else if ui.data_mut(|d| d.remove_temp::<String>(id)).is_some() && iface.bg_media.get(&key).map_or("", String::as_str) != text.trim() {
                let mut next = iface.clone();
                match crate::bg_media::set_media(&mut next, &key, &text) {
                    Ok(_) => out = Some(Out::Set(Box::new(next))),
                    Err(why) if !crate::platform::hands_off() => crate::hud_notify::record(&why, true),
                    Err(_) => {}
                }
            }
        });
    }
    ui.add_space(4.0);
    out
}

/// The settings panel while it is open: a block on the board. Returns what it asks of the HUD.
pub(super) fn show(ctx: &egui::Context, iface: &InterfaceSettings, flags: Vec<bool>) -> Option<Out> {
    if crate::hud_feel::take_settings_panel() {
        let about = crate::hud_feel::settings_about();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("jai_settings_search"), about));
        open(true);
    }
    if !is_open() {
        crate::hud_dock::forget(ID);
        return None;
    }
    // (A window that draws apart from the board, `own_block`: it is drawn from the settings as
    // the board last saw them, and what it asks waits for the board's next frame.)
    static SEEN: Mutex<(Option<(InterfaceSettings, Vec<bool>)>, u64)> = Mutex::new((None, 0));
    static ASKED: Mutex<Option<Out>> = Mutex::new(None);
    let version = {
        let mut seen = lock(&SEEN);
        if !seen.0.as_ref().is_some_and(|(i, f)| i == iface && *f == flags) {
            *seen = (Some((iface.clone(), flags)), seen.1 + 1);
        }
        seen.1
    };
    let drawn = |ui: &mut Ui| {
        let Some((iface, flags)) = lock(&SEEN).0.clone() else { return };
        if let Some(out) = body(ui, &iface, &flags) {
            *lock(&ASKED) = Some(out);
            super::request_repaint();
        }
    };
    if super::own_block(ctx, ID, TITLE, [620.0, 680.0], version, true, drawn) {
        open(false);
        crate::hud_dock::forget(ID);
    }
    lock(&ASKED).take()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone gives the panel 387 pt: the groups' keys and every row's control stand inside them.
    #[test]
    fn the_settings_fit_a_phone() {
        let (iface, flags) = (InterfaceSettings::default(), flags(&crate::config::JaiConfig::default()));
        assert_eq!(crate::visual_ui_verifier::on_a_phone("settings", &mut |ui| drop(body(ui, &iface, &flags))), Vec::<String>::new());
        assert_eq!(crate::visual_ui_verifier::on_an_ipad("settings", &mut |ui| drop(body(ui, &iface, &flags))), Vec::<String>::new());
        // (Every row passes under the screen once: scrolled a screen at a time.)
        for group in GROUPS {
            let cut = crate::visual_ui_verifier::on_a_phone(&format!("settings_{}", group.to_lowercase()), &mut |ui| {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("jai_settings_search"), group.to_lowercase()));
                drop(body(ui, &iface, &flags));
            });
            assert_eq!(cut, Vec::<String>::new(), "{group}");
        }
    }

    #[test]
    fn the_search_finds_a_setting_by_any_of_its_words() {
        let found = |needle: &str| -> Vec<&'static str> { rows().filter(|r| answers(r, needle)).map(|r| r.name).collect() };
        assert_eq!(found("night"), vec!["Night mode by the clock", "Night mode tonight", "Quiet hours", "Late-night remark"]);
        assert!(found("wallpaper").contains(&"Background on every monitor"));
        assert!(found("GRAIN").contains(&"Display finish"));
        assert_eq!(found("only obey"), vec!["Only obey me"]);
        assert!(found("voice").len() >= 4, "the whole group answers to its name");
        assert!(found("quantum flux").is_empty());
        // The search understands German words for the same things.
        assert_eq!(found("nachtmodus"), vec!["Night mode by the clock"]);
        assert!(found("hintergrund").contains(&"Background on every monitor") && found("hintergrund").contains(&"Background media"));
        assert_eq!(found("slideshow"), vec!["Background media", "Slideshow time", "Background"]);
        let media = ["Background on every monitor", "Background media", "Media mode", "Slideshow time", "Video sound", "Media dimming", "Background"];
        assert_eq!(found("background"), media, "every row of the background answers its name");
        assert!(media.iter().all(|row| found("hintergrund").contains(row)));
        assert!(found("video").contains(&"Video sound") && found("wallpaper").contains(&"Media mode"));
        assert!(found("stimme").contains(&"Only obey me") && found("stimme").contains(&"Learn my voice"));
        assert_eq!(found("lautstärke"), vec!["Mixer"]);
        assert_eq!(found("").len(), rows().count(), "an empty search shows everything");
        // A group's key shows that group (a setting of another group that mentions the word
        // may come with it, never fewer than the group itself).
        for group in GROUPS {
            let own = rows().filter(|r| r.group == group).count();
            assert!(own > 0 && found(&group.to_lowercase()).len() >= own, "{group}");
        }
        assert!(rows().all(|r| GROUPS.contains(&r.group)), "every row stands in a group that has a key");
    }

    /// The phone's settings page shows the same rows, and what Sir changes there is kept here.
    #[test]
    fn the_phone_shows_and_changes_the_same_rows() {
        let config = ConfigStore::new(JaiConfig::default());
        let of = |name: &str| for_page(&config.snapshot()).into_iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("{name}"));
        // (Nothing on it opens a window of the PC, and every row has a control the page draws.)
        let all = for_page(&config.snapshot());
        assert_eq!(all.len(), rows().filter(|r| !matches!(r.control, Control::Open(..) | Control::Media)).count());
        assert!(all.iter().all(|r| ["switch", "size", "keys", "pick", "text"].contains(&r["kind"].as_str().unwrap())), "{all:?}");
        for (name, to) in [("Animations", json!(!InterfaceSettings::default().animations)), ("Rain heads-up", json!(!JaiConfig::default().live_layers.rain_heads_up)), ("Name", json!("Hall"))] {
            assert!(from_page(&config, name, &to), "{name}");
            assert_eq!(of(name)["value"], to, "{name}");
        }
        assert!(from_page(&config, "Core", &json!("COMPLEX")) && of("Core")["value"] == json!([["SIMPLE", false], ["COMPLEX", true]]), "{}", of("Core"));
        assert!(from_page(&config, "Theme", &json!("mono")) && of("Theme")["value"]["at"] == "mono", "{}", of("Theme"));
        // A size stays inside its bounds; what a row does not take changes nothing.
        assert!(from_page(&config, "Core size", &json!(99)) && of("Core size")["value"][0] == of("Core size")["value"][2], "{}", of("Core size"));
        assert_eq!(of("Opacity")["value"], json!([1.0, 0.15, 1.0]));
        let before = config.snapshot().interface;
        for (name, to) in [("Core", json!("ROUND")), ("Animations", json!("yes")), ("Name", json!(1)), ("Theme", json!("no such")), ("Nothing of the kind", json!(true))] {
            assert!(!from_page(&config, name, &to), "{name}");
        }
        assert_eq!(config.snapshot().interface, before);
    }

    /// Every switch is found under one name, says in a line what it does, and really sets what
    /// it shows.
    #[test]
    fn every_row_has_its_line_and_every_switch_sets_what_it_shows() {
        let mut names: Vec<&str> = rows().map(|r| r.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), rows().count(), "a name twice");
        let defaults = InterfaceSettings::default();
        for row in rows() {
            assert!(row.explain.ends_with('.') && row.explain.len() < 100, "{}: one line", row.name);
            match row.control {
                Control::Switch(get, set) => {
                    crate::hud_feel::set_voice_known(true);
                    let mut s = defaults.clone();
                    let was = get(&s);
                    set(&mut s, !was);
                    assert_eq!(get(&s), !was, "{}", row.name);
                    set(&mut s, was);
                    assert_eq!(s, defaults, "{} changes nothing else", row.name);
                }
                Control::Size(get, set, least, most) => {
                    let mut s = defaults.clone();
                    assert!((least..=most).contains(&get(&s)), "{}", row.name);
                    set(&mut s, most);
                    assert_eq!(get(&s), most);
                }
                Control::Keys(keys) => {
                    // Choosing a key shows that key as the one chosen, and no other.
                    for (k, (label, _, choose)) in keys.iter().enumerate() {
                        let mut s = defaults.clone();
                        choose(&mut s);
                        let chosen: Vec<usize> = keys.iter().enumerate().filter(|(_, (_, chosen, _))| chosen(&s)).map(|(i, _)| i).collect();
                        assert_eq!(chosen, [k], "{}: {label}", row.name);
                    }
                }
                Control::Pick(_, all, get, set) => {
                    for name in all() {
                        let mut s = defaults.clone();
                        set(&mut s, name.to_string());
                        s.sanitize();
                        assert_eq!(get(&s), name, "{}", row.name);
                    }
                }
                Control::Flag(get, set) => {
                    let mut c = JaiConfig::default();
                    let was = get(&c);
                    set(&mut c, !was);
                    assert_eq!(get(&c), !was, "{}", row.name);
                    let stock = flags(&JaiConfig::default());
                    assert_eq!(flags(&c).iter().zip(&stock).filter(|(now, was)| now != was).count(), 1, "{} changes no other switch", row.name);
                    set(&mut c, was);
                    assert_eq!(flags(&c), stock, "{}", row.name);
                }
                Control::Moment(..) | Control::Open(..) | Control::Theme | Control::Text(..) | Control::Media => {}
            }
        }
        // (Sir, 2026-12-04: "I also want to be able to disable the notifications JAI gives me".)
        for (warning, _) in crate::guardian::WARNINGS {
            let mut c = JaiConfig::default();
            let on = crate::guardian::warns(&c, warning);
            crate::guardian::set_warning(&mut c, warning, !on);
            assert_ne!(flags(&c), flags(&JaiConfig::default()), "{warning}: no switch");
        }
        // The features of 2026-11-12 are all here.
        for name in ["Calm HUD", "Live words", "Start-up sequence", "Idle screen", "Night mode by the clock", "Edge light", "Music visuals", "Mini mode", "Background on every monitor", "Only obey me"] {
            assert!(names.contains(&name), "{name}");
        }
    }

    #[test]
    fn the_search_lights_the_words_it_found() {
        let job = lit("Night mode by the clock", "night clock", FontId::monospace(11.0), Color32::WHITE, Color32::RED);
        let lit: Vec<&str> = job.sections.iter().filter(|s| s.format.color == Color32::RED).map(|s| &job.text[s.byte_range.clone()]).collect();
        assert_eq!(lit, vec!["Night", "clock"]);
        assert_eq!(job.text, "Night mode by the clock", "the words stay as they were");
        let german = lit_text("Größer: die Schrift", "schrift");
        assert_eq!(german, vec!["Schrift"]);
    }

    fn lit_text(text: &str, needle: &str) -> Vec<String> {
        let job = lit(text, needle, FontId::monospace(11.0), Color32::WHITE, Color32::RED);
        job.sections.iter().filter(|s| s.format.color == Color32::RED).map(|s| job.text[s.byte_range.clone()].to_string()).collect()
    }

    #[test]
    fn a_size_goes_a_step_at_a_time_and_stays_in_its_range() {
        assert!((stepped(1.0, true, 0.8, 1.6) - 1.05).abs() < 1e-5);
        assert!((stepped(1.0, false, 0.8, 1.6) - 0.95).abs() < 1e-5);
        assert_eq!(stepped(1.6, true, 0.8, 1.6), 1.6);
        assert_eq!(stepped(0.8, false, 0.8, 1.6), 0.8);
        // From an odd value (Ctrl + Plus zooms by tenths of itself) it lands on a whole step.
        assert!((stepped(1.1 * 1.1, true, 0.7, 1.6) - 1.25).abs() < 1e-5);
    }
}
