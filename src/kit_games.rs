//! Games (2026-11-15), phrase-only behind the kit's door (`kit::command`, tool `games`): "start
//! Batman" (his Steam and Epic libraries), "what games do I have", play time, "remind me after
//! the game to …", per-game routines ("when GTA starts, set the volume to 40"), a game's Steam
//! news (and a notice at its start when there is something new), Epic's free games, a Steam
//! download he waits for, "what's using my VRAM" and the school-night nudge.
//!
//! The VRAM guard says when a game starts and ends (`on_change`) and calls `poll` every few
//! seconds; what is due then waits in two queues the app empties (`due_alerts`, `due_orders`).

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

static ALERTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ORDERS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// What the games kit put on screen itself (its news, nudge, finished downloads): never "came in".
static OWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Lines Sir must hear now (an after-game reminder, the school-night nudge, a finished download).
pub fn due_alerts() -> Vec<String> {
    std::mem::take(&mut *lock(&ALERTS))
}

/// Orders to carry out now as if he had said them (a game's routine).
pub fn due_orders() -> Vec<String> {
    std::mem::take(&mut *lock(&ORDERS))
}

pub(crate) fn alert(line: String) {
    // (A reminder for after the game was asked for.)
    if line.contains("You asked me") {
        crate::announcements::asked_for();
    } else if !crate::announcements::wanted(&line) {
        return;
    }
    lock(&OWN).push(line.clone());
    lock(&ALERTS).push(line);
}

// --------------------------------------------------------------------------- the library ----

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Game {
    pub name: String,
    /// What starts it (a `steam://` or `com.epicgames.launcher://` link).
    pub launch: String,
    /// Steam's app id and the manifest that says how far its download is.
    pub appid: Option<String>,
    pub manifest: Option<PathBuf>,
    /// The install folder's name (the VRAM guard's title for the running game).
    pub folder: String,
}

/// The values of `key` in a Valve KeyValues file (manifests, the library list).
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| re(r#""([^"]+)"\s+"((?:[^"\\]|\\.)*)""#));
    PAIR.captures_iter(text).filter(|c| c[1].eq_ignore_ascii_case(key)).map(|c| c[2].replace("\\\\", "\\")).collect()
}

fn vdf_value(text: &str, key: &str) -> Option<String> {
    vdf_values(text, key).into_iter().next()
}

/// Runtimes, tools and wallpapers Steam lists among its apps (by name or install folder).
pub fn not_a_game(name: &str) -> bool {
    let n = name.to_lowercase();
    ["redistributable", "proton", "steam linux runtime", "steamlinuxruntime", "steamvr", "wallpaper engine", "steamworks", "dedicated server", " sdk", "soundtrack"].iter().any(|w| n.contains(w))
}

#[cfg(windows)]
fn steam_path_from_registry() -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let mut buf = [0u16; 520];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: reads one string value into a buffer of the size passed.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("SteamPath"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// Steam's folder on Linux: its own link in the home folder, else the XDG data folder.
#[cfg(not(windows))]
fn steam_path_from_registry() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [home.join(".steam").join("steam"), home.join(".local").join("share").join("Steam")].into_iter().find(|p| p.join("steamapps").is_dir())
}

/// Every Steam library's `steamapps` folder.
fn steam_libraries() -> Vec<PathBuf> {
    let default = cfg!(windows).then(|| PathBuf::from(r"C:\Program Files (x86)\Steam"));
    let Some(root) = steam_path_from_registry().or(default).filter(|p| p.join("steamapps").is_dir()) else {
        return Vec::new();
    };
    let mut libs = vec![root.join("steamapps")];
    if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for path in vdf_values(&text, "path") {
            let lib = PathBuf::from(path).join("steamapps");
            let key = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
            if lib.is_dir() && !libs.iter().any(|l| key(l) == key(&lib)) {
                libs.push(lib);
            }
        }
    }
    libs
}

fn steam_game(manifest: &Path) -> Option<Game> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let (appid, name) = (vdf_value(&text, "appid")?, vdf_value(&text, "name")?);
    (!not_a_game(&name)).then(|| Game {
        launch: format!("steam://rungameid/{appid}"),
        folder: vdf_value(&text, "installdir").unwrap_or_else(|| name.clone()),
        name,
        appid: Some(appid),
        manifest: Some(manifest.to_path_buf()),
    })
}

fn epic_game(item: &Value) -> Option<Game> {
    let name = item["DisplayName"].as_str()?.to_string();
    let (ns, id, app) = (item["CatalogNamespace"].as_str()?, item["CatalogItemId"].as_str()?, item["AppName"].as_str()?);
    let folder = Path::new(item["InstallLocation"].as_str().unwrap_or("")).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| name.clone());
    Some(Game { launch: format!("com.epicgames.launcher://apps/{ns}%3A{id}%3A{app}?action=launch&silent=true"), name, appid: None, manifest: None, folder })
}

/// His installed games, by name.
pub fn library() -> Vec<Game> {
    if cfg!(test) {
        return test_library();
    }
    // The games kit looks at every sentence first: the disk is read once a minute at most.
    static LIBRARY: Mutex<Option<(std::time::Instant, Vec<Game>)>> = Mutex::new(None);
    if let Some((at, games)) = &*lock(&LIBRARY) {
        if at.elapsed() < std::time::Duration::from_secs(60) {
            return games.clone();
        }
    }
    let files = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut games: Vec<Game> = steam_libraries()
        .iter()
        .flat_map(|lib| files(lib))
        .filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("appmanifest_")))
        .filter_map(|p| steam_game(&p))
        .collect();
    let epic = files(Path::new(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests"));
    games.extend(epic.iter().filter(|p| p.extension().is_some_and(|x| x == "item")).filter_map(|p| epic_game(&serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?)));
    games.sort_by_key(|g| g.name.to_lowercase());
    *lock(&LIBRARY) = Some((std::time::Instant::now(), games.clone()));
    games
}

#[cfg(test)]
fn test_library() -> Vec<Game> {
    let steam = |appid: &str, name: &str| Game { name: name.into(), launch: format!("steam://rungameid/{appid}"), appid: Some(appid.into()), manifest: None, folder: name.into() };
    vec![steam("208650", "Batman™: Arkham Knight"), steam("271590", "Grand Theft Auto V"), steam("12210", "Grand Theft Auto IV: The Complete Edition"), steam("900001", "It Takes Example"), steam("900002", "The Example Game"), steam("900003", "One Example")]
}

#[cfg(not(test))]
fn test_library() -> Vec<Game> {
    Vec::new()
}

fn words(s: &str) -> Vec<String> {
    let numerals = |w: &str| match w {
        "1" => "i".to_string(),
        "2" => "ii".to_string(),
        "3" => "iii".to_string(),
        "4" => "iv".to_string(),
        "5" | "five" => "v".to_string(),
        _ => w.to_string(),
    };
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().map(numerals).collect()
}

/// Filler alone names no game ("start it", "start the game", "start one").
const FILLER: [&str; 10] = ["it", "this", "that", "the", "a", "an", "my", "game", "games", "one"];

/// Whether he names this game and can mean nothing else: by two words of it, by all it has or by
/// its initials. ("Play Thunder" is a song, whatever War Thunder is.)
pub fn clearly(query: &str, game: &str) -> bool {
    let telling = |s: &str| words(s).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect::<Vec<_>>();
    let (q, g) = (telling(query), telling(game));
    names(query, game) && (q.len() > 1 || g.iter().all(|w| q.contains(w)) || !q.iter().all(|w| g.contains(w)))
}

/// Whether Sir's words name this game: each of his words in its name ("batman", "arkham
/// knight") or its initials ("gta", "gta 5" for Grand Theft Auto V).
pub fn names(query: &str, game: &str) -> bool {
    let (q, g) = (words(query), words(game));
    if q.iter().all(|w| FILLER.contains(&w.as_str())) {
        return false;
    }
    if q.iter().all(|w| g.contains(w)) {
        return true;
    }
    let initials: String = g.iter().filter_map(|w| w.chars().next()).collect();
    let said = q.concat();
    said.len() >= 3 && initials.starts_with(&said)
}

/// The game he means: the shortest name that fits ("gta" is V, not IV: The Complete Edition).
pub fn find(query: &str) -> Option<Game> {
    library().into_iter().filter(|g| names(query, &g.name) || names(query, &g.folder)).min_by_key(|g| g.name.len())
}

/// The game he played last, or the one before it while that one runs.
fn last_game() -> Option<String> {
    if cfg!(test) {
        return Some("Test Quest".into());
    }
    let running = lock(&SESSION).as_ref().map(|(title, _)| title.clone());
    let played = crate::kit::list("playtime").into_iter().filter_map(|(key, _, at)| key.split_once('|').map(|(day, title)| ((day.to_string(), at), title.to_string())));
    played.filter(|(_, title)| Some(title) != running.as_ref()).max().map(|(_, title)| title)
}

// ---------------------------------------------------------------------------- his words ----

/// "Tell me when I've played for an hour" (this game), "limit me to two hours of gaming today", "… a day".
static PLAY_LIMIT: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:(?:remind|warn|notify)\s+me|tell\s+me|let\s+me\s+know)\s+(?:when|once|after|if)\s+(?:ive|i\s+have|i)\s+(?:been\s+)?(?:played|playing|gamed|gaming)(?:\s+games)?\s+(?:for\s+)?(?:more\s+than\s+|over\s+)?(?P<a>.+?)(?P<d1>\s+today)?",
        r"|(?:limit|restrict)\s+(?:me|my\s+(?:gaming|games|play\s?time|gaming\s+time|time\s+in\s+games))\s+to\s+(?P<b>.+?)(?:\s+(?:of|for)\s+(?:gaming|games|playing|play\s?time))?(?P<d2>\s+(?:a|per|every)\s+day|\s+today)?",
        r"|(?:erinnere?|warne?)\s+mich,?\s+wenn\s+ich\s+(?P<d3>heute\s+)?(?P<c>.+?)\s+gespielt\s+habe|sag\s+(?:mir\s+)?(?:bescheid,?\s+)?wenn\s+ich\s+(?P<d4>heute\s+)?(?P<e>.+?)\s+gespielt\s+habe)$"
    ))
});
static PLAY_LIMIT_OFF: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:remove|forget|delete|cancel|lift|drop|turn\s+off)\s+(?:my\s+|the\s+)?(?:gaming|game|playing|play\s?time|play)\s+(?:time\s+)?limit$|^(?:lösche?|vergiss|entferne?)\s+(?:das\s+|mein\s+)?spiel(?:zeit)?limit$"));
static START: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:please\s+)?(?:start|launch|boot up|fire up)\s+(?:the\s+game\s+|my\s+)?(.+?)(?:\s+for me)?(?:\s+please)?$"));
static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|which)\s+games\s+(?:do i have|have i got|are installed|did i install)|^(?:list|show)\s+(?:me\s+)?(?:all\s+)?my\s+games$"));
static PLAYTIME: LazyLock<Regex> = LazyLock::new(|| re(r"^how (?:long|much|many hours) (?:have|did) i (?:been )?(?:play(?:ed|ing)?|gam(?:ed|ing))(?: (?P<week>this week)| today)?$|^(?:what(?: games?)?|which games?) (?:have|did) i (?:been )?play(?:ed|ing)?(?: (?:the )?most)?(?: (?P<week3>this week)| today)$|^(?P<most>(?:what(?: game)?|which game) (?:have|did) i play(?:ed)? (?:the )?most)$|^(?:my )?play ?time(?: today| (?P<week2>this week))?$"));
static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:remind me|tell me)\s+(?:after|when)\s+(?:the|my|this)\s+game(?:\s+is\s+over|\s+ends|\s+is\s+done)?\s+(?:to\s+|that\s+|about\s+)?(?P<a>.+)$|^after\s+(?:the|my|this)\s+game\s+remind me\s+(?:to\s+|that\s+|about\s+)?(?P<b>.+)$")
});
static ROUTINE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|whenever|every time)\s+(?:i\s+(?:start|launch|play|open)\s+(?P<g1>.+?)|(?P<g2>.+?)\s+(?:starts|launches|opens|begins))\s*,?\s+(?:then\s+)?(?P<order>(?:set|open|play|turn|start|mute|put|close|switch|change|launch|lower|raise|make|pause)\b.*)$")
});
static ROUTINE_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what are|list|show me)\s+(?:my\s+)?game routines$"));
static ROUTINE_FORGET: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:forget|delete|remove|drop)\s+(?:the\s+)?(?:routine\s+for\s+(?P<a>.+)|(?P<b>.+?)\s+routine)$"));
static NEWS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:any|is there any|are there any|what's (?:in )?the|whats (?:in )?the|what (?:are|were) the|read me the|show me the|tell me the)\s+)?(?:(?:newest|latest|last|recent|new|current)\s+)?(?:news|updates?|patch notes|update notes)\s+(?:for|about|on|of|from)\s+(?P<a>.+)$|^(?:is there|was there)\s+(?:an?\s+)?(?:new\s+)?(?:update|patch)\s+(?:for|to)\s+(?P<b>.+)$|^(?P<c>.+?)\s+patch notes$")
});
static FREE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:any|are there any|what are the|show me the|which)?\s*free games(?:\s+(?:this week|on epic|today|right now|are there))?$|^what(?:'?s| is) free on epic(?: this week)?$"));
/// "Anything on my wishlist on sale?", "ist was auf meiner Wunschliste im Angebot?"
static WISHLIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:is\s+)?(?:anything|something|what(?:'?s| is)?|which games?)\s+(?:on|from)\s+my\s+(?:steam\s+)?wishlist\s+(?:is\s+)?(?:on sale|discounted|cheaper|reduced)(?:\s+(?:right now|today|now))?$|^(?:steam\s+)?wishlist\s+(?:sales?|deals)$|^(?:ist\s+)?(?:was|etwas|irgendwas)\s+(?:auf|von)\s+meiner\s+(?:steam\s+)?wunschliste\s+(?:im angebot|reduziert|günstiger)$"));
static VRAM: LazyLock<Regex> =LazyLock::new(|| re(r"^(?:what|who)(?:'s|s| is)\s+(?:using|eating|taking|filling|hogging)\s+(?:up\s+)?(?:all\s+)?(?:of\s+)?(?:my\s+|the\s+)?(?:vram|video memory|gpu memory|graphics memory)$|^vram report$"));
static DOWNLOAD_WATCH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:tell me|let me know|notify me|say)\s+when\s+(?:the\s+|my\s+)?(?P<g>.+?)\s+download\s+(?:is\s+)?(?:done|finished|finishes|complete|completes|is complete)$"));
static DOWNLOAD_ASK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how far is|how'?s|how is)\s+(?:the|my)\s+(?:(?P<g>.+?)\s+)?download$|^is\s+(?:the|my)\s+(?:(?P<h>.+?)\s+)?download\s+(?:done|finished)$"));
static BEDTIME: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:remind me to |tell me to )?stop (?:gaming|playing) at (?P<t>.+?) on school nights$"));
static UNPLAYED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:which|what)\s+games\s+(?:(?:havent|haven\s+t|haven't|have\s+not|didnt|didn\s+t|didn't|did\s+not)\s+i|(?:have|did)\s+i\s+not)\s+(?:played|play|touched|opened)(?:\s+yet)?(?:\s+(?:in|for)\s+(?:months|a\s+while|ages|a\s+long\s+time|a\s+year))?$|^(?:show|list)\s+(?:me\s+)?(?:my\s+)?(?:unplayed|forgotten|untouched)\s+games$|^welche\s+spiele\s+(?:habe|hab)\s+ich\s+(?:lange|seit\s+monaten|ewig|nie)\s+nicht\s+(?:mehr\s+)?gespielt$")
});
static BEDTIME_OFF: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:turn off|stop|cancel|no more|switch off)\s+the school night (?:reminder|nudge)$"));

/// Games he may have though neither Steam nor Epic nor the menu knows them as such.
const ALSO: [&str; 2] = ["Minecraft", "Roblox"];

/// "Play Minecraft", "open GTA 5", "lass uns Roblox spielen", "quit GTA 5": the call, where the
/// words clearly name one of his games ("play Thunder" is a song).
pub fn by_name(s: &str) -> Option<(&'static str, Value)> {
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:close|quit|exit|leave|end|stop|beende|schließe?|schliesse?|verlasse?) (.+?)(?: for me| now| please| jetzt)?$"));
    static PLAY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:(?:lets|let's|let us|can we|shall we|i want to|i wanna|id like to|i'd like to|i would like to|i feel like|its time to) )?play(?:ing)?|open(?: up)?|run|öffne) (?P<a>.+?)(?: now| together| for a (?:bit|while)| with (?:me|us|my friends))*$",
            r"|^(?:lass(?:t)? uns|ich will|ich möchte|ich moechte|wir wollen|wollen wir|können wir) (?:jetzt |eine runde |etwas |ein bisschen )*(?P<b>.+?) (?:spielen|zocken)$",
            r"|^(?:spiele?|zocke?|starte?) (?:eine runde |das spiel )?(?P<c>.+)$"
        ))
    });
    if let Some(c) = ENDS.captures(s) {
        let (title, _) = crate::vram_guard::game_now()?;
        return clearly(&c[1], &title).then(|| ("close_application", json!({ "app_name": plain(&title), "force": true })));
    }
    let c = PLAY.captures(s)?;
    let said = ["a", "b", "c"].iter().find_map(|n| c.name(n))?.as_str();
    // (Chess is his own, and a playlist of that name is played.)
    let list = || s.starts_with("play ") && matches!(crate::music::quick_lookup(said), Some(crate::music::ItemKind::Playlist | crate::music::ItemKind::LocalPlaylist));
    if ["chess", "schach"].contains(&said) || list() {
        return None;
    }
    if let Some(game) = library().into_iter().filter(|g| clearly(said, &g.name) || clearly(said, &g.folder)).min_by_key(|g| g.name.len()) {
        return Some(("games", json!({ "action": "start", "game": game.name })));
    }
    let app = crate::appindex::game(said).or_else(|| ALSO.iter().find(|game| clearly(said, game)).map(|game| game.to_string()))?;
    Some(("open_application", json!({ "app_name": app })))
}

/// "How long did I play Minecraft this week?", "wann habe ich zuletzt GTA gespielt?": the game he
/// has or has played, and since when he asks.
fn played_of(s: &str) -> Option<Value> {
    static OF: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^how (?:long|much|many hours)(?: time)? (?:have|did) i (?:been )?(?:play(?:ed|ing)?|spen[dt](?: on| in| playing)?) (?P<a>.+)$|^wie (?:lange|viele? stunden|viel) habe ich (?P<b>.+) gespielt$",
            r"|^(?P<last>when did i last play|when was the last time i played|wann habe ich zuletzt|wann habe ich das letzte mal) (?P<c>.+?)(?: gespielt)?$"
        ))
    });
    const SPANS: [(&str, &str); 11] = [
        ("today", "today"), ("heute", "today"), ("this week", "week"), ("diese woche", "week"), ("in total", ""), ("overall", ""), ("altogether", ""), ("in all", ""), ("so far", ""), ("insgesamt", ""), ("ever", ""),
    ];
    let c = OF.captures(s)?;
    let (mut said, mut span) = (["a", "b", "c"].iter().find_map(|n| c.name(n))?.as_str().trim(), "");
    for (words, means) in SPANS {
        if let Some(rest) = said.strip_suffix(words).or_else(|| said.strip_prefix(words)) {
            (said, span) = (rest.trim(), means);
        }
    }
    // (A day that is over: "… yesterday", "gestern …", "letzte Woche …".)
    let over = crate::music_memory::with_time(said);
    if let Some((rest, when)) = over.as_ref().filter(|_| span.is_empty()) {
        (said, span) = (rest, when);
    } else if let Some(at) = said.match_indices(' ').map(|(at, _)| at).chain([said.len()]).take(2).find(|at| span.is_empty() && crate::music_memory::days(&said[..*at], chrono::Local::now()).is_some()) {
        (said, span) = (said[at..].trim(), &said[..at]);
    }
    if said.is_empty() && !span.is_empty() && c.name("last").is_none() {
        return Some(json!({ "action": "playtime", "span": span }));
    }
    let running = lock(&SESSION).as_ref().map(|(title, _)| title.clone());
    let played = crate::kit::list("playtime").into_iter().filter_map(|(key, ..)| key.split_once('|').map(|(_, title)| title.to_string()));
    let game = running.into_iter().chain(played).chain(library().into_iter().map(|g| g.name)).chain(ALSO.map(str::to_string)).find(|title| names(said, title))?;
    Some(if c.name("last").is_some() { json!({ "action": "last_played", "game": game }) } else { json!({ "action": "playtime", "span": span, "game": game }) })
}

/// "22:00", "10", "10 pm", "half past ten" is not understood: a school-night hour (an hour
/// under 12 without "am" is the evening). Only 17:00-23:59 is one: noon, midnight and the
/// small hours are none.
fn evening_time(t: &str) -> Option<String> {
    let c = re(r"^(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm|uhr)?$").captures(t.trim())?;
    let (mut h, m): (u32, u32) = (c[1].parse().ok()?, c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?);
    if h < 12 && c.get(3).map(|x| x.as_str()) != Some("am") {
        h += 12;
    }
    ((17..24).contains(&h) && m < 60).then(|| format!("{h:02}:{m:02}"))
}

// The game must be named as such. "What am I playing?" can be about music,
// and "How long have I been playing?" already asks for today's total.
static THIS_GAME: LazyLock<Regex> = LazyLock::new(|| re(concat!(
    r"^(?:(?:what|which) game (?:am i (?:currently )?playing|is (?:currently )?(?:running|open))(?: (?:right )?now)?(?:,? and (?:for )?how long)?",
    r"|how long (?:has (?:this|the|my) game been (?:running|open)|have i been (?:playing this game|playing this session|in this game))",
    r"|is (?:the|my|a|any) game (?:still )?(?:running|open)|läuft (?:gerade |noch )?(?:das|ein|mein) spiel(?: noch| gerade)?",
    r"|welches spiel (?:spiele ich|läuft)(?: gerade)?|wie lange (?:läuft (?:das|dieses|mein) spiel|spiele ich (?:das|dieses) spiel)(?: schon)?)$"
)));

/// "Open that game I played yesterday", "start my last game", "starte mein letztes Spiel".
static AGAIN: LazyLock<Regex> = LazyLock::new(|| re(concat!(
    r"^(?:open|start|launch|play|run) (?:(?:that|the) game (?:again )?(?:that |which )?(?:i|we) (?:last )?(?:played|was playing|were playing)(?: (?:last|last time|before|earlier|(?P<day>yesterday|last night|today)))?",
    r"|(?:my|the) last (?:played )?game(?: (?:that )?i played)?)(?: again)?$",
    r"|^(?:starte?|öffne|spiele?) (?:mein|das) (?:letztes? spiel|spiel(?: von (?P<tag>gestern)|,? das ich (?:(?P<tag2>gestern|zuletzt) )?gespielt habe?))(?: nochmal| wieder)?$"
)));

/// The game he played on a day, or last: the one that ended last.
fn latest(span: &str, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    // (Without a day: of all he ever played. The music's history begins with its first song.)
    let days = if span.is_empty() { None } else { days_of(span, now) };
    let played = crate::kit::list("playtime").into_iter().filter_map(|(key, _, at)| key.split_once('|').map(|(day, title)| (day.to_string(), at, title.to_string())));
    played.filter(|(day, ..)| days.as_ref().is_none_or(|(first, last, _)| day.parse().is_ok_and(|day| (*first..=*last).contains(&day)))).max().map(|(.., title)| title)
}

/// "Does Elden Ring run on Linux?", "can I play Valorant on Linux", "läuft Fortnite unter Linux?"
static LINUX: LazyLock<Regex> = LazyLock::new(|| {
    const ON: &str = r"(?:(?:on|under|auf|unter)\s+(?:the\s+|dem\s+)?(?:linux|proton|steam ?deck)|(?:with|through|mit)\s+proton)";
    re(&[
        format!(r"^(?:does|do|will|would|can)\s+(?P<a>.+?)\s+(?:run|work|be played)(?:\s+(?:well|good|fine|properly))?\s+{ON}$"),
        format!(r"^can\s+(?:i|you|we|one)\s+(?:play|run)\s+(?P<b>.+?)\s+{ON}$"),
        format!(r"^is\s+(?P<c>.+?)\s+(?:playable|supported|available)\s+{ON}$"),
        format!(r"^how\s+(?:well\s+|good\s+)?does\s+(?P<d>.+?)\s+(?:run|work|play)\s+{ON}$"),
        format!(r"^(?:wie\s+(?:gut\s+)?)?(?:läuft|funktioniert|geht)\s+(?P<e>.+?)\s+{ON}$"),
        format!(r"^kann\s+(?:ich|man)\s+(?P<f>.+?)\s+{ON}\s+(?:spielen|zocken)$"),
    ]
    .join("|"))
});
/// What is no game's name in it: "it", "you", "this game", "most games", "my printer".
static NAMELESS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:it|this|that|they|you|we|i|one|everything|anything|jai|es|das|sie|du|ich|man|alles|(?:this|that|the|dieses|das)\s(?:game|spiel)|(?:\w+\s)*(?:games|spiele)|(?:my|your|our|mein\w*|dein\w*|unser\w*)\s.+)$")
});

/// An order of the games kit in Sir's words.
pub fn play_limit(s: &str) -> Option<Value> {
    if PLAY_LIMIT_OFF.is_match(s) {
        return Some(json!({"action": "play_limit", "minutes": 0}));
    }
    let c = PLAY_LIMIT.captures(s)?;
    let minutes = crate::later::span_secs(["a", "b", "c", "e"].iter().find_map(|name| c.name(name))?.as_str())? / 60;
    let day = ["d1", "d2", "d3", "d4"].iter().find_map(|name| c.name(name)).map_or("", |day| day.as_str().trim());
    (5..=1440).contains(&minutes).then(|| json!({"action": "play_limit", "minutes": minutes, "today": c.name("b").is_some() || !day.is_empty(), "daily": day.ends_with("day") && day != "today"}))
}

pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().to_lowercase();
    let s = s.trim_end_matches(['?', '.', '!']);
    let cap = |c: &regex::Captures, names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string());
    if LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    if THIS_GAME.is_match(s) {
        return Some(json!({"action": "playtime", "span": "session"}));
    }
    if let Some(c) = AGAIN.captures(s) {
        let day = cap(&c, &["day", "tag", "tag2"]).map_or("", |day| if day == "zuletzt" { "" } else if day == "today" { "today" } else { "yesterday" });
        return Some(json!({"action": "start", "game": "", "span": day}));
    }
    if let Some(asked) = crate::mc_craft::command(s, crate::vram_guard::game_now().is_some_and(|(name, _)| name.eq_ignore_ascii_case("Minecraft"))) {
        return Some(asked);
    }
    if let Some(asked) = crate::mc_mods::command(s) {
        return Some(asked);
    }
    if let Some(c) = PLAYTIME.captures(s) {
        let week = c.name("week").or(c.name("week2")).or(c.name("week3")).is_some();
        return Some(json!({"action": "playtime", "span": if week { "week" } else if c.name("most").is_some() { "this year" } else { "today" }}));
    }
    // ("How long did I play yesterday?", "what games did I play last week?")
    if let Some((_, when)) = crate::music_memory::with_time(s).filter(|(rest, _)| PLAYTIME.is_match(&format!("{rest} today"))) {
        return Some(json!({"action": "playtime", "span": when}));
    }
    if let Some(asks) = played_of(s) {
        return Some(asks);
    }
    if let Some(limit) = play_limit(s) {
        return Some(limit);
    }
    if let Some(c) = AFTER.captures(s) {
        // ("Tell me when the game has loaded" is about the game itself.)
        let text = cap(&c, &["a", "b"])?;
        return (!["has", "is", "was", "starts", "started", "loads", "loaded", "begins", "runs", "updates", "updated", "installs", "crashes"].contains(&text.split(' ').next()?)).then(|| json!({"action": "after", "text": text}));
    }
    if ROUTINE_LIST.is_match(s) {
        return Some(json!({"action": "routines"}));
    }
    if let Some(c) = ROUTINE.captures(s) {
        let game = find(&cap(&c, &["g1", "g2"])?)?;
        return Some(json!({"action": "routine", "game": game.folder, "order": cap(&c, &["order"])?}));
    }
    if let Some(c) = ROUTINE_FORGET.captures(s) {
        let game = find(&cap(&c, &["a", "b"])?)?;
        return Some(json!({"action": "forget_routine", "game": game.folder}));
    }
    if let Some(c) = NEWS.captures(s) {
        let game = find(&cap(&c, &["a", "b", "c"])?)?;
        return Some(json!({"action": "news", "game": game.name}));
    }
    if let Some(asked) = LINUX.captures(s).and_then(|c| cap(&c, &["a", "b", "c", "d", "e", "f"])) {
        let game = ["the game ", "das spiel "].iter().find_map(|lead| asked.strip_prefix(lead)).unwrap_or(&asked);
        // ("How does Docker work on Linux?" is asked of anything; of a game that it runs, or of one he has.)
        let of_anything = s.split(' ').any(|w| ["work", "supported", "available", "funktioniert", "geht"].contains(&w)) && game == asked && !s.contains("deck") && !s.contains("proton");
        return (!NAMELESS.is_match(game) && (!of_anything || find(game).is_some())).then(|| json!({"action": "linux", "game": game}));
    }
    if FREE.is_match(s) {
        return Some(json!({"action": "free"}));
    }
    if WISHLIST.is_match(s) {
        return Some(json!({"action": "wishlist"}));
    }
    if VRAM.is_match(s) {
        return Some(json!({"action": "vram"}));
    }
    if let Some(c) = DOWNLOAD_WATCH.captures(s) {
        return Some(json!({"action": "watch_download", "game": cap(&c, &["g"])?}));
    }
    if let Some(c) = DOWNLOAD_ASK.captures(s) {
        return Some(json!({"action": "download", "game": cap(&c, &["g", "h"]).unwrap_or_default()}));
    }
    if let Some(c) = BEDTIME.captures(s) {
        return Some(json!({"action": "bedtime", "at": evening_time(&cap(&c, &["t"])?)?}));
    }
    if BEDTIME_OFF.is_match(s) {
        return Some(json!({"action": "bedtime", "at": ""}));
    }
    if UNPLAYED.is_match(s) {
        return Some(json!({"action": "unplayed"}));
    }
    if s == "start the last game" {
        return Some(json!({"action": "start", "game": last_game()?}));
    }
    // Last: "start X" only where X is one of his games ("start the timer" is not).
    let game = find(START.captures(s)?.get(1)?.as_str())?;
    Some(json!({"action": "start", "game": game.name}))
}

// --------------------------------------------------------------------- carrying it out ----

fn http() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().timeout(std::time::Duration::from_secs(8)).build().unwrap_or_default()).clone()
}

pub async fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("");
    let last = if action == "start" && args["game"] == "" {
        let last = latest(args["span"].as_str().unwrap_or(""), chrono::Local::now());
        Some(last.ok_or("I haven't seen you play anything then, Sir.")?)
    } else {
        None
    };
    let game = last.as_deref().or(args["game"].as_str()).unwrap_or("");
    match action {
        "start" => {
            let Some(g) = find(game) else {
                // (One that neither Steam nor Epic starts: Minecraft, Roblox.)
                return crate::apps::open(game, &[]).await.map_err(|_| format!("I can't find {game} among your games, Sir."));
            };
            if !crate::platform::hands_off() {
                crate::platform::open(&g.launch)?;
            }
            Ok(say(format!("Starting {}.", g.name), format!("Starting {}, Sir.", plain(&g.name))))
        }
        "list" => {
            let games = library();
            if games.is_empty() {
                return Ok(say("No games found in Steam or Epic.", "I can't find any installed games, Sir."));
            }
            let names: Vec<String> = games.iter().map(|g| plain(&g.name)).collect();
            crate::kit::show_text("games_library", "GAMES // INSTALLED", &names.join("\n"), [360.0, 420.0]);
            Ok(say(format!("{} games: {}", names.len(), names.join(", ")), format!("You have {} games installed, Sir; they're on the board.", names.len())))
        }
        "craft" => crate::mc_craft::run(args.clone()).await,
        "mods" => crate::mc_mods::run(args).await,
        "playtime" if args["span"] == "session" => Ok(session_answer(crate::vram_guard::game_now())),
        "playtime" | "last_played" if !game.is_empty() => {
            let since = lock(&SESSION).clone().filter(|(title, _)| title == game).map(|(_, since)| since);
            Ok(game_answer(game, args["span"].as_str().filter(|_| args["action"] == "playtime"), since, chrono::Local::now()))
        }
        "playtime" => Ok(playtime_answer(args["span"].as_str().unwrap_or("today"), chrono::Local::now())),
        "unplayed" => {
            let rows: Vec<(String, u64, u64)> = steam_libraries()
                .iter()
                .flat_map(|lib| std::fs::read_dir(lib).into_iter().flatten().flatten().map(|e| e.path()))
                .filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("appmanifest_")))
                .filter_map(|p| std::fs::read_to_string(p).ok())
                .filter_map(|text| {
                    let num = |k: &str| vdf_value(&text, k).and_then(|v| v.parse().ok()).unwrap_or(0u64);
                    let name = vdf_value(&text, "name")?;
                    (!not_a_game(&name)).then(|| (name, num("LastPlayed"), num("SizeOnDisk")))
                })
                .collect();
            let (text, spoken) = unplayed_answer(&rows, chrono::Local::now().timestamp().max(0) as u64);
            if !text.is_empty() {
                crate::kit::show_text("games_unplayed", "GAMES // NOT PLAYED IN 3 MONTHS", &text, [420.0, 380.0]);
            }
            Ok(say(if text.is_empty() { spoken.clone() } else { text }, spoken))
        }
        "after" => {
            let text = args["text"].as_str().unwrap_or("").trim().to_string();
            let mut list: Vec<Value> = crate::kit::get("games", "after").and_then(|v| v.as_array().cloned()).unwrap_or_default();
            list.push(json!(text));
            crate::kit::put("games", "after", &json!(list))?;
            let when = if lock(&SESSION).is_some() { "when this game is over" } else { "after your next game" };
            Ok(say(format!("After the game: {text}"), format!("Very good, Sir; I'll remind you {when}.")))
        }
        "play_limit" => {
            let minutes = args["minutes"].as_u64().unwrap_or(0) as f64;
            if minutes == 0.0 {
                let line = if crate::kit::remove("games", "play_limit") { "The limit is gone, Sir." } else { "There is no limit, Sir." };
                return Ok(say(line, line));
            }
            let (today, now) = (args["today"] == true, chrono::Local::now());
            let so_far = played(today, now);
            let past = so_far >= minutes;
            let mut limit = json!({ "minutes": minutes, "today": today, "daily": args["daily"] });
            if past {
                limit["told"] = json!(crate::music_memory::his_day(now).to_string());
            }
            if !past || args["daily"] == true {
                crate::kit::put("games", "play_limit", &limit)?;
            }
            let (span, now) = (spoken_minutes(minutes), spoken_minutes(so_far));
            let line = match (past, today) {
                (true, true) => format!("You're past that already, Sir: {now} today."),
                (true, false) => format!("You're past that already, Sir: {now} in this game."),
                (false, true) if so_far >= 1.0 => format!("I'll tell you at {span}, Sir. It's {now} so far."),
                _ => format!("I'll tell you at {span}, Sir."),
            };
            Ok(say(&line, &line))
        }
        "routine" => {
            let order = args["order"].as_str().unwrap_or("").trim();
            crate::kit::put("game_routine", game, &json!(order))?;
            Ok(say(format!("When {game} starts: {order}"), format!("Done, Sir: whenever {} starts, I'll {}.", plain(game), order)))
        }
        "forget_routine" => Ok(if crate::kit::remove("game_routine", game) {
            say(format!("Routine for {game} removed."), format!("The {} routine is gone, Sir.", plain(game)))
        } else {
            say(format!("No routine for {game}."), format!("There was no routine for {}, Sir.", plain(game)))
        }),
        "routines" => {
            let all = crate::kit::list("game_routine");
            if all.is_empty() {
                return Ok(say("No game routines.", "You have no game routines yet, Sir."));
            }
            let lines: Vec<String> = all.iter().map(|(g, order, _)| format!("{}: {}", plain(g), order.as_str().unwrap_or(""))).collect();
            Ok(say(lines.join("\n"), format!("{}, Sir.", lines.join("; "))))
        }
        "news" => news(game).await,
        "linux" => on_linux(game).await,
        "free" => free_games().await,
        "wishlist" => wishlist_answer().await,
        "vram" => Ok(vram_report()),
        "watch_download" => {
            Box::pin(crate::watch_and_tell::run(&json!({"action": "download", "target": game}))).await
        }
        "download" => Ok(download_answer(game)),
        "bedtime" => {
            let at = args["at"].as_str().unwrap_or("");
            crate::kit::put("games", "bedtime", &json!(at))?;
            Ok(if at.is_empty() {
                say("School-night reminder off.", "The school-night reminder is off, Sir.")
            } else {
                say(format!("School nights: stop gaming at {at}."), format!("Very good, Sir: on school nights I'll tell you at {at}."))
            })
        }
        other => Err(format!("The games kit has no action '{other}'.")),
    }
}

/// A name as it is said: without ™ and ®.
pub fn plain(name: &str) -> String {
    name.replace(['™', '®', '©'], "")
}

// -------------------------------------------------------------- when games start and end ----

/// The game running now and when it started (for play time and "welcome back").
static SESSION: Mutex<Option<(String, chrono::DateTime<chrono::Local>)>> = Mutex::new(None);
/// The game that closed and when: its session ends in `poll` 30 s later, unless it starts again
/// (a launcher handing over to its game).
static LEFT: Mutex<Option<(String, chrono::DateTime<chrono::Local>)>> = Mutex::new(None);
/// The last game: from when to when he played, and what the kit itself put on screen meanwhile.
static PLAYED: Mutex<Option<(chrono::DateTime<chrono::Local>, chrono::DateTime<chrono::Local>, Vec<String>)>> = Mutex::new(None);
/// The day the school-night nudge was last given.
static NUDGED: Mutex<Option<chrono::NaiveDate>> = Mutex::new(None);

/// For his next start (`goes_on`): the game he is in.
pub fn stands() -> Option<Value> {
    crate::goes_on::of(&SESSION)
}

/// (As if it had closed just now. Found again within the grace it is the same session, and its routine does not run
/// anew; else it ended while he was off.)
pub fn take_up(was: Value) {
    crate::goes_on::into(&SESSION, was);
    let game = playing();
    // (Seen already as he started, it has not closed.)
    let runs = crate::vram_guard::game_now().map(|(game, _)| game) == game;
    *lock(&LEFT) = game.filter(|_| !runs).map(|game| (game, chrono::Local::now()));
}

/// The VRAM guard saw a game start or end.
pub fn on_change(was: Option<String>, now: Option<String>) {
    let at = chrono::Local::now();
    if let Some(game) = was {
        *lock(&LEFT) = Some((game, at));
    }
    if let Some(game) = now {
        // (He was started anew in the middle of it: its routine has run, and `goes_on` takes its session up in a moment.)
        if crate::goes_on::stood("game").is_some_and(|was| was[0] == game.as_str()) {
            return;
        }
        let left = lock(&LEFT).take();
        match left {
            // Back within the grace: the same session goes on, its routine has run.
            Some((g, _)) if g == game => return,
            Some((g, t)) => finish(&g, t),
            None => {}
        }
        *lock(&SESSION) = Some((game.clone(), at));
        // His routine for this game, as if he had just said it.
        for (key, order, _) in crate::kit::list("game_routine") {
            if (key == game || names(&key, &game)) && order.as_str().is_some_and(|o| !o.is_empty()) {
                lock(&ORDERS).push(order.as_str().unwrap_or_default().to_string());
            }
        }
        if !crate::platform::hands_off() {
            tokio::spawn(news_at_start(game));
            // (Windows could cut the game short with a restart of its own: told once, as it starts.)
            if let Some(line) = crate::kit_pc::restart_note_for_game() {
                crate::announcements::say(line);
            }
        }
    }
}

fn finish(game: &str, at: chrono::DateTime<chrono::Local>) {
    let Some((title, since)) = lock(&SESSION).take() else { return };
    let minutes = (at - since).num_seconds().max(0) as f64 / 60.0;
    // shortcut: a session past five in the morning counts on the day it began; split it if he asks for exact days.
    let key = format!("{}|{title}", crate::music_memory::his_day(since));
    let before = crate::kit::get("playtime", &key).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let _ = crate::kit::put("playtime", &key, &json!(before + minutes));
    tracing::info!("[GAME] {game}: {minutes:.0} min played");
    crate::frames::over(&title);
    let after: Vec<String> = crate::kit::get("games", "after").and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    if !after.is_empty() {
        let _ = crate::kit::remove("games", "after");
        alert(format!("The game is over, Sir. You asked me to remind you: {}.", after.join("; and ")));
    }
    // Welcome back: what came in while he played. (Not on top of what he has just told, nor when
    // he was told to be quiet: then it stands on the board alone.)
    let own = std::mem::take(&mut *lock(&OWN));
    let came = came_in(&crate::hud_notify::recent(at), since..=at, &own).len();
    *lock(&PLAYED) = Some((since, at, own));
    if came > 0 && crate::speech_gate::fit_to_speak() && !crate::speech_gate::just_told() {
        alert(welcome(came));
    }
}

/// When the last game ended, and what has come in since it began (the newest first).
pub fn came_since_the_game(now: chrono::DateTime<chrono::Local>) -> Option<(chrono::DateTime<chrono::Local>, Vec<String>)> {
    let (since, over, own) = lock(&PLAYED).clone()?;
    Some((over, came_in(&crate::hud_notify::recent(now), since..=now, &own)))
}

fn welcome(came: usize) -> String {
    let (things, them) = if came == 1 { ("One thing".to_string(), "it") } else { (format!("{came} things"), "them") };
    format!("Welcome back, Sir. {things} came in while you played. Shall I read {them}?")
}

/// Notes that came in while he played: not the kit's own lines, not a routine's "As planned: …"
/// (app.rs `run_put_off`).
fn came_in(notes: &[crate::hud_notify::Note], played: std::ops::RangeInclusive<chrono::DateTime<chrono::Local>>, own: &[String]) -> Vec<String> {
    // shortcut: J.A.I.'s other notices (a Discord call, a backup) still count; carry their origin into hud_notify::record if he minds.
    notes.iter().filter(|n| played.contains(&n.at) && !own.contains(&n.text) && !n.text.starts_with("As planned: ")).map(|n| n.text.clone()).collect()
}

/// A game gone 30 s is over: its session ends at the moment it closed.
fn finish_left(now: chrono::DateTime<chrono::Local>) {
    // shortcut: a session open when J.A.I. quits for longer than `goes_on::SHORT` is not counted; finish it on quit if he minds.
    let over = lock(&LEFT).take_if(|(_, t)| now - *t >= chrono::Duration::seconds(30));
    if let Some((game, t)) = over {
        finish(&game, t);
    }
}

/// Every few seconds from the guard: the end of a closed game's session and the school-night
/// nudge.
pub fn poll() {
    let now = chrono::Local::now();
    finish_left(now);
    if let Some(line) = crate::kit::get("games", "play_limit").and_then(|limit| over_the_limit(limit, now)) {
        alert(line);
    }
    let free_tomorrow = crate::pim::parse_day("tomorrow", now.date_naive()).and_then(crate::webuntis_client::known_holiday).is_some();
    if let Some(line) = nudge_due(now, crate::vram_guard::game_now().is_some() && !free_tomorrow, crate::kit::get("games", "bedtime").and_then(|v| v.as_str().map(str::to_string)), &mut lock(&NUDGED)) {
        alert(line);
    }
}

/// The minutes he has played: in the game running now, or `today` in all.
fn played(today: bool, now: chrono::DateTime<chrono::Local>) -> f64 {
    let running = lock(&SESSION).as_ref().map_or(0.0, |(_, since)| (now - *since).num_seconds().max(0) as f64 / 60.0);
    if !today {
        return running;
    }
    let day = format!("{}|", crate::music_memory::his_day(now));
    running + crate::kit::list("playtime").iter().filter(|(key, ..)| key.starts_with(&day)).filter_map(|(_, minutes, _)| minutes.as_f64()).sum::<f64>()
}

/// His own limit reached: said once, or once a day where it holds for every day.
fn over_the_limit(mut limit: Value, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    let (minutes, today, day) = (limit["minutes"].as_f64()?, limit["today"] == true, crate::music_memory::his_day(now).to_string());
    if lock(&SESSION).is_none() || limit["told"] == day.as_str() || played(today, now) < minutes {
        return None;
    }
    if limit["daily"] == true {
        limit["told"] = json!(day);
        let _ = crate::kit::put("games", "play_limit", &limit);
    } else {
        crate::kit::remove("games", "play_limit");
    }
    let span = spoken_minutes(minutes);
    Some(if today { format!("That's {span} of games today, Sir.") } else { format!("You've played for {span}, Sir.") })
}

/// The game he is in, until 30 s after it closed (`finish_left`).
pub fn playing() -> Option<String> {
    lock(&SESSION).as_ref().map(|(game, _)| game.clone())
}

/// The school-night nudge: once, at or after his time on a Sunday-to-Thursday evening, while a
/// game runs.
fn nudge_due(now: chrono::DateTime<chrono::Local>, playing: bool, at: Option<String>, last: &mut Option<chrono::NaiveDate>) -> Option<String> {
    use chrono::{Datelike, Weekday};
    // Evening times only: an older build kept "12:00" or "01:00" too.
    let at = at.filter(|a| a.as_str() >= "17:00")?;
    let school_night = matches!(now.weekday(), Weekday::Sun | Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu);
    let due = now.format("%H:%M").to_string() >= at;
    if !playing || !school_night || !due || *last == Some(now.date_naive()) {
        return None;
    }
    *last = Some(now.date_naive());
    Some(format!("It's {}, Sir: school tomorrow. Time to wrap up the game.", now.format("%H:%M")))
}

/// Steam games not started for 90 days (or never), biggest first: (the board list, one line
/// to say). `rows`: (name, LastPlayed in Unix seconds, 0 = never; SizeOnDisk in bytes).
fn unplayed_answer(rows: &[(String, u64, u64)], now: u64) -> (String, String) {
    const STALE: u64 = 90 * 86_400;
    let mut stale: Vec<&(String, u64, u64)> = rows.iter().filter(|(_, last, _)| now.saturating_sub(*last) >= STALE).collect();
    stale.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    if stale.is_empty() {
        return (String::new(), "You've played every Steam game of yours in the last three months, Sir.".to_string());
    }
    let gb = |bytes: u64| bytes as f64 / 1e9;
    let when = |last: u64| match last {
        0 => "never".to_string(),
        _ => chrono::DateTime::from_timestamp(last as i64, 0).map(|t| t.with_timezone(&chrono::Local).format("%b %Y").to_string()).unwrap_or_default(),
    };
    let lines: Vec<String> = stale.iter().map(|(name, last, size)| format!("{:>6.1} GB   {:<9} {}", gb(*size), when(*last), plain(name))).collect();
    let total: u64 = stale.iter().map(|r| r.2).sum();
    let spoken = format!(
        "{} game{} you haven't played in three months, Sir, {:.0} gigabytes together. The biggest is {}.",
        stale.len(),
        if stale.len() == 1 { "" } else { "s" },
        gb(total),
        plain(&stale[0].0)
    );
    (lines.join("\n"), spoken)
}

fn session_answer(game: Option<(String, std::time::Duration)>) -> String {
    let Some((name, elapsed)) = game else {
        return say("No game detected.", "I don't see a game running, Sir.");
    };
    let name = plain(&name);
    let span = spoken_minutes((elapsed.as_secs() / 60) as f64);
    say(format!("{name} · {span}"), format!("I've seen {name} running for {span}, Sir."))
}

/// How long he played one game (`span`: "today", "week" or all he has seen; None: when he last
/// did), with what is running now since `since`.
fn game_answer(game: &str, span: Option<&str>, since: Option<chrono::DateTime<chrono::Local>>, now: chrono::DateTime<chrono::Local>) -> String {
    let mut days: std::collections::BTreeMap<chrono::NaiveDate, f64> = Default::default();
    for (key, minutes, _) in crate::kit::list("playtime") {
        if let Some(day) = key.split_once('|').filter(|(_, title)| *title == game).and_then(|(day, _)| day.parse().ok()) {
            *days.entry(day).or_default() += minutes.as_f64().unwrap_or(0.0);
        }
    }
    let today = crate::music_memory::his_day(now);
    if let Some(since) = since {
        *days.entry(today).or_default() += (now - since).num_seconds().max(0) as f64 / 60.0;
    }
    let name = plain(game);
    let from = |first: chrono::NaiveDate| days.range(first..).map(|(_, m)| m).sum::<f64>();
    let asked = span.filter(|span| !span.is_empty()).map(|span| days_of(span, now));
    let line = match (span, days.iter().next_back(), days.keys().next()) {
        (_, None, _) | (_, _, None) => format!("I haven't seen you play {name} yet, Sir."),
        (None, _, _) if since.is_some() => format!("You're playing {name} right now, Sir."),
        (None, Some((day, minutes)), _) => {
            let when = match crate::pim::spoken_day(*day, today) {
                near if near == "today" || near == "yesterday" => near,
                day => format!("on {day}"),
            };
            format!("You last played {name} {when}, Sir, for {}.", spoken_minutes(*minutes))
        }
        _ if asked.is_some() => match asked.flatten() {
            None => BY_THE_DAY.to_string(),
            Some((first, last, said)) => match days.range(first..=last).map(|(_, m)| m).sum::<f64>() {
                0.0 => format!("You {} {name} {said}, Sir.", if last < today { "didn't play" } else { "haven't played" }),
                minutes => format!("{} of {name} {said}, Sir.", spoken_minutes(minutes)),
            },
        },
        (Some(_), _, Some(first)) => {
            let of_today = from(today);
            let and = if of_today > 0.0 && *first != today { format!(", {} of it today", spoken_minutes(of_today)) } else { String::new() };
            format!("{} of {name} since {}, Sir{and}.", spoken_minutes(from(*first)), first.format("%-d %B"))
        }
    };
    say(&line, &line)
}

/// The days of a span ("today", "week": the last seven, else as he said it: "yesterday", "last
/// month"), and how they are told.
fn days_of(span: &str, now: chrono::DateTime<chrono::Local>) -> Option<(chrono::NaiveDate, chrono::NaiveDate, String)> {
    let today = crate::music_memory::his_day(now);
    match span {
        "today" => Some((today, today, "today".to_string())),
        "week" => Some((today - chrono::Duration::days(6), today, "this week".to_string())),
        said => crate::music_memory::days(said, now),
    }
}

const BY_THE_DAY: &str = "I keep your play time by the day, Sir, not by the hour.";

fn playtime_answer(span: &str, now: chrono::DateTime<chrono::Local>) -> String {
    let Some((first, last, span)) = days_of(span, now) else { return say(BY_THE_DAY, BY_THE_DAY) };
    let today = crate::music_memory::his_day(now);
    let mut per: Vec<(String, f64)> = Vec::new();
    for (key, minutes, _) in crate::kit::list("playtime") {
        let Some((day, title)) = key.split_once('|') else { continue };
        if day.parse().is_ok_and(|day| (first..=last).contains(&day)) {
            match per.iter_mut().find(|(t, _)| t == title) {
                Some((_, m)) => *m += minutes.as_f64().unwrap_or(0.0),
                None => per.push((title.to_string(), minutes.as_f64().unwrap_or(0.0))),
            }
        }
    }
    // The game running now counts as far as it has got.
    if let Some((title, start)) = lock(&SESSION).clone().filter(|_| last >= today) {
        let m = (now - start).num_seconds().max(0) as f64 / 60.0;
        match per.iter_mut().find(|(t, _)| *t == title) {
            Some((_, have)) => *have += m,
            None => per.push((title, m)),
        }
    }
    let total: f64 = per.iter().map(|(_, m)| m).sum();
    if per.is_empty() {
        return say(format!("No play time {span}."), format!("You {} {span}, Sir.", if last < today { "didn't play" } else { "haven't played" }));
    }
    per.sort_by(|a, b| b.1.total_cmp(&a.1));
    let parts: Vec<String> = per.iter().map(|(t, m)| format!("{} {}", plain(t), spoken_minutes(*m))).collect();
    let first = parts[..parts.len().min(5)].join(", ");
    let more = if parts.len() > 5 { format!(" and {} more", parts.len() - 5) } else { String::new() };
    say(format!("{span}: {}", parts.join(", ")), format!("{} {span}, Sir: {first}{more}.", spoken_minutes(total)))
}

fn spoken_minutes(m: f64) -> String {
    if m < 1.0 {
        return "less than a minute".to_string();
    }
    let m = m.round() as i64;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} minute{}", if m == 1 { "" } else { "s" }),
        (h, 0) => format!("{h} hour{}", if h == 1 { "" } else { "s" }),
        (h, m) => format!("{h} hour{} {m} minute{}", if h == 1 { "" } else { "s" }, if m == 1 { "" } else { "s" }),
    }
}

// ------------------------------------------------------------------------- downloads ----

/// A web question about the game being played, one with a game word (a boss, a mission, a
/// trophy …): (the query with the game's name, the game).
pub fn with_game(query: &str) -> Option<(String, String)> {
    let (game, _) = crate::vram_guard::game_now()?;
    game_query(query, &game).map(|q| (q, plain(&game)))
}

fn game_query(query: &str, game: &str) -> Option<String> {
    static GAME_QUESTION: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:walkthrough|boss(?:es)?|quests?|achievements?|troph(?:y|ies)|puzzles?|riddles?|collectibles?|endings?|cheats?|best (?:weapon|build|car|gear|armou?r|skill)s?)\b")
    });
    let said = words(query);
    let named = words(game).iter().filter(|w| w.len() > 2).any(|w| said.contains(w));
    (GAME_QUESTION.is_match(query) && !named).then(|| format!("{query} {}", plain(game)))
}

/// (bytes downloaded, bytes to download, fully installed) from a Steam manifest.
fn download_state(manifest: &Path) -> Option<(u64, u64, bool)> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let flags: u64 = vdf_value(&text, "StateFlags")?.parse().ok()?;
    let num = |k: &str| vdf_value(&text, k).and_then(|v| v.parse().ok()).unwrap_or(0u64);
    // StateFlags bit 4: fully installed (no update pending).
    Some((num("BytesDownloaded"), num("BytesToDownload"), flags & 4 != 0 && flags & 2 == 0))
}

/// The Steam games that are not there yet, with the bytes they have and need.
fn unfinished() -> Vec<(Game, u64, u64)> {
    let state = |g: Game| {
        let (have, all, installed) = download_state(g.manifest.as_deref()?)?;
        (!installed && all > 0).then_some((g, have, all))
    };
    library().into_iter().filter_map(state).collect()
}

/// What Steam is fetching.
pub fn downloading() -> Vec<Game> {
    unfinished().into_iter().map(|(g, _, _)| g).collect()
}

/// Whether a Steam game is there in full; None: Steam no longer knows it (removed, cancelled).
pub fn downloaded(game: &Game) -> Option<bool> {
    download_state(game.manifest.as_deref()?).map(|(have, all, installed)| installed && have >= all)
}

fn download_answer(game: &str) -> String {
    let busy: Vec<(Game, u64, u64)> = unfinished().into_iter().filter(|(g, _, _)| game.is_empty() || names(game, &g.name)).collect();
    let Some((g, have, all)) = busy.first() else {
        return say("No Steam download running.", "Nothing is downloading in Steam, Sir.");
    };
    let pct = *have as f64 * 100.0 / *all as f64;
    say(format!("{}: {pct:.0} % of {:.1} GB", g.name, *all as f64 / 1e9), format!("{} is at {pct:.0} percent, Sir.", plain(&g.name)))
}

// ------------------------------------------------------------------------------- news ----

async fn steam_news(appid: &str) -> Result<Vec<Value>, String> {
    let url = format!("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid={appid}&count=3&maxlength=200&format=json");
    let v: Value = http().get(url).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(v["appnews"]["newsitems"].as_array().cloned().unwrap_or_default())
}

async fn news(game: &str) -> Result<String, String> {
    let g = find(game).ok_or_else(|| format!("I can't find {game} among your games, Sir."))?;
    let appid = g.appid.clone().ok_or_else(|| format!("{} is not a Steam game, so I have no news feed for it, Sir.", plain(&g.name)))?;
    let items = steam_news(&appid).await.map_err(|e| format!("Steam's news didn't answer: {e}"))?;
    let Some(first) = items.first() else {
        return Ok(say(format!("No news for {}.", g.name), format!("There's no news for {}, Sir.", plain(&g.name))));
    };
    let title = first["title"].as_str().unwrap_or("");
    let date = chrono::DateTime::from_timestamp(first["date"].as_i64().unwrap_or(0), 0).map(|d| d.with_timezone(&chrono::Local).format("%-d %B").to_string()).unwrap_or_default();
    let lines: Vec<String> = items.iter().map(|n| format!("{} — {}", n["title"].as_str().unwrap_or(""), n["url"].as_str().unwrap_or(""))).collect();
    crate::kit::show_text("games_news", &format!("NEWS // {}", plain(&g.name).to_uppercase()), &lines.join("\n\n"), [460.0, 300.0]);
    Ok(say(lines.join("\n"), format!("The latest for {}, from {date}: {title}.", plain(&g.name))))
}

/// Whether a game runs on Linux: Steam knows a native version, ProtonDB's players how it fares
/// under Proton, and Are We Anti-Cheat Yet whether its anti-cheat lets Linux in.
async fn on_linux(asked: &str) -> Result<String, String> {
    let get = |url: String| async move { http().get(url).send().await.map_err(|e| e.to_string())?.json::<Value>().await.map_err(|e| e.to_string()) };
    let search = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", urlencoding::encode(asked));
    let (steam, guards) = tokio::join!(get(search), get("https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json".into()));
    let unknown = match &steam {
        Ok(_) => format!("I find no game called {asked}, Sir."),
        Err(_) => "Steam doesn't answer, Sir, so I can't look that up now.".into(),
    };
    let (steam, guards) = (steam.unwrap_or_default(), guards.unwrap_or_default());
    let (game, guard) = listed(asked, &steam, &guards);
    let tier = match game.and_then(|g| g["id"].as_u64()) {
        Some(id) => get(format!("https://www.protondb.com/api/v1/reports/summaries/{id}.json")).await.unwrap_or_default(),
        None => Value::Null,
    };
    linux_answer(game, guard, &tier).ok_or(unknown)
}

/// `asked` in Steam's search and in the anti-cheat list: the shortest name that fits (a league's
/// own "Overwatch 2 (FACEIT)" is not the game), else Steam's own first find where it shares a
/// word with it ("gta san andreas", or misheard: "hollow night").
fn listed<'a>(asked: &str, steam: &'a Value, guards: &'a Value) -> (Option<&'a Value>, Option<&'a Value>) {
    let fits = |list: &'a Value| {
        let name = |g: &Value| g["name"].as_str().unwrap_or("").to_string();
        list.as_array().into_iter().flatten().filter(|g| !name(g).contains('(') && names(asked, &name(g))).min_by_key(|g| name(g).len())
    };
    let (game, guard) = (fits(&steam["items"]), fits(guards));
    let shares = |g: &&Value| { let name = words(g["name"].as_str().unwrap_or("")); words(asked).iter().any(|w| w.len() > 3 && name.contains(w)) };
    let game = game.or_else(|| steam["items"].get(0).filter(|_| guard.is_none()).filter(shares));
    // (The same game by its number, where the list has it.)
    let id = game.and_then(|g| g["id"].as_u64()).map(|id| id.to_string());
    let same = guards.as_array().into_iter().flatten().find(|g| id.is_some() && g["storeIds"]["steam"].as_str() == id.as_deref());
    (game, same.or(guard))
}

fn linux_answer(game: Option<&Value>, guard: Option<&Value>, tier: &Value) -> Option<String> {
    let name = plain(game.or(guard)?["name"].as_str()?);
    let status = guard.and_then(|g| g["status"].as_str()).unwrap_or("");
    let anti_cheat = guard.and_then(|g| g["anticheats"][0].as_str()).unwrap_or("its anti-cheat");
    let native = game.is_some_and(|g| g["platforms"]["linux"] == true);
    let (tier, reports) = (tier["tier"].as_str().unwrap_or(""), tier["total"].as_u64().unwrap_or(0));
    let spoken = match (status, tier) {
        ("Denied", _) => format!("No, Sir. {name}'s maker keeps Linux out, through {anti_cheat}."),
        ("Broken", _) => format!("No, Sir. {name}'s anti-cheat, {anti_cheat}, doesn't work on Linux."),
        _ if native => format!("Yes, Sir. {name} has a Linux version of its own."),
        (_, "platinum") => format!("Yes, Sir. {name} runs perfectly through Proton."),
        (_, "gold") => format!("Yes, Sir. {name} runs well through Proton, some with a tweak."),
        (_, "silver") => format!("Yes, Sir, though {name} has small problems under Proton."),
        (_, "bronze") => format!("Barely, Sir. {name} often crashes or stutters under Proton."),
        (_, "borked") => format!("No, Sir. {name} doesn't run under Proton."),
        ("Supported", _) => format!("Yes, Sir. {name} runs on Linux, and its anti-cheat allows it."),
        ("Running", _) => format!("Yes, Sir. {name} runs on Linux, though its maker doesn't promise it."),
        _ => format!("Nobody has reported on {name} under Linux yet, Sir."),
    };
    let mut lines = vec![name];
    if native {
        lines.push("Steam: a native Linux version".into());
    }
    if !tier.is_empty() {
        lines.push(format!("ProtonDB: {tier}, {reports} reports"));
    }
    if !status.is_empty() {
        lines.push(format!("Anti-cheat ({anti_cheat}): {}", status.to_lowercase()));
    }
    for note in guard.and_then(|g| g["notes"].as_array()).into_iter().flatten() {
        lines.push(note.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" "));
    }
    Some(say(lines.join("\n"), spoken))
}

/// At a game's start: news newer than what he has seen, said once.
async fn news_at_start(title: String) {
    let Some(appid) = library().into_iter().find(|g| g.folder == title || names(&title, &g.name)).and_then(|g| g.appid) else { return };
    let Ok(items) = steam_news(&appid).await else { return };
    let Some(first) = items.first() else { return };
    let gid = first["gid"].as_str().unwrap_or("").to_string();
    let fresh = chrono::Local::now().timestamp() - first["date"].as_i64().unwrap_or(0) < 3 * 24 * 3600;
    let seen = crate::kit::get("game_news_seen", &appid).and_then(|v| v.as_str().map(str::to_string));
    if fresh && seen.as_deref() != Some(gid.as_str()) {
        let _ = crate::kit::put("game_news_seen", &appid, &json!(gid));
        alert(format!("News for {}, Sir: {}.", plain(&title), first["title"].as_str().unwrap_or("an update")));
    }
}

/// The games Epic gives away right now.
pub async fn epic_free_now() -> Result<Vec<String>, String> {
    let url = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=DE&allowCountries=DE";
    let v: Value = http().get(url).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(free_titles(&v))
}

/// For the briefing: Epic's free games (listed every time) and a line on those, and on his
/// wishlist's sales, not told of yet.
pub async fn briefing_free_games() -> (Vec<String>, Option<String>) {
    let quick = std::time::Duration::from_secs(6);
    let (titles, sales) = tokio::join!(tokio::time::timeout(quick, epic_free_now()), tokio::time::timeout(quick, wishlist_sales()));
    let titles = titles.ok().and_then(Result::ok).unwrap_or_default();
    let new: Vec<&String> = titles.iter().filter(|t| crate::kit::get("free_games_told", t).is_none()).collect();
    if !crate::platform::in_test_session() {
        for t in &new {
            let _ = crate::kit::put("free_games_told", t, &json!(true));
        }
    }
    let free = (!new.is_empty()).then(|| format!("Free on Epic this week: {}.", new.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(" and ")));
    let on_sale = sales.ok().and_then(Result::ok).and_then(|sales| sale_line(&untold(&sales)));
    let line = [free, on_sale].into_iter().flatten().collect::<Vec<_>>().join(" ");
    (titles, (!line.is_empty()).then_some(line))
}

// ---------------------------------------------------------------------- the wishlist ----

/// The Steam account last signed in on this PC (`config/loginusers.vdf`: "MostRecent" "1").
fn steam_id_from(loginusers: &str) -> Option<String> {
    static USER: LazyLock<Regex> = LazyLock::new(|| re(r#""(\d{17})"\s*\{([^}]*)\}"#));
    let users: Vec<(String, bool)> = USER.captures_iter(loginusers).map(|c| (c[1].to_string(), vdf_value(&c[2], "MostRecent").as_deref() == Some("1"))).collect();
    users.iter().find(|(_, recent)| *recent).or(users.first()).map(|(id, _)| id.clone())
}

/// A discounted game on his wishlist.
#[derive(Clone, Debug, PartialEq)]
struct Sale {
    appid: u64,
    name: String,
    pct: u64,
    price: String,
    was: String,
    /// When the discount ends (Unix seconds; 0 when Steam does not say).
    ends: i64,
}

/// The discounted ones among `IStoreBrowseService/GetItems`' store items.
fn sales_from(items: &Value) -> Vec<Sale> {
    items["response"]["store_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let offer = &item["best_purchase_option"];
            Some(Sale {
                appid: item["appid"].as_u64()?,
                name: item["name"].as_str()?.to_string(),
                pct: offer["discount_pct"].as_u64().filter(|p| *p > 0)?,
                price: offer["formatted_final_price"].as_str().unwrap_or("").to_string(),
                was: offer["formatted_original_price"].as_str().unwrap_or("").to_string(),
                ends: offer["active_discounts"][0]["discount_end_date"].as_i64().unwrap_or(0),
            })
        })
        .collect()
}

/// What on his public wishlist is discounted now, the biggest discount first.
async fn wishlist_sales() -> Result<Vec<Sale>, String> {
    let id = tokio::task::spawn_blocking(|| steam_path_from_registry().and_then(|root| std::fs::read_to_string(root.join("config").join("loginusers.vdf")).ok()).and_then(|text| steam_id_from(&text)))
        .await
        .ok()
        .flatten()
        .ok_or("I can't find your Steam account on this PC, Sir.")?;
    let get = |url: String| async move { http().get(url).send().await.map_err(|e| e.to_string())?.json::<Value>().await.map_err(|e| e.to_string()) };
    let list = get(format!("https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid={id}")).await.map_err(|e| format!("Steam didn't answer: {e}"))?;
    let ids: Vec<Value> = list["response"]["items"].as_array().into_iter().flatten().filter_map(|i| i["appid"].as_u64()).map(|appid| json!({ "appid": appid })).collect();
    if ids.is_empty() {
        return Err("Your Steam wishlist is empty or private, Sir. Steam only shows a public one.".into());
    }
    let mut sales = Vec::new();
    for chunk in ids.chunks(100) {
        let input = json!({ "ids": chunk, "context": { "language": "english", "country_code": "DE" }, "data_request": { "include_basic_info": false } });
        let items = get(format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}", urlencoding::encode(&input.to_string()))).await?;
        sales.extend(sales_from(&items));
    }
    sales.sort_by(|a, b| b.pct.cmp(&a.pct));
    Ok(sales)
}

/// The sales not told of yet, marked told (a discount that comes back later is news again).
fn untold(sales: &[Sale]) -> Vec<&Sale> {
    let key = |s: &Sale| format!("{}:{}", s.appid, s.ends);
    let new: Vec<&Sale> = sales.iter().filter(|s| crate::kit::get("wishlist_told", &key(s)).is_none()).collect();
    if !crate::platform::in_test_session() {
        for s in &new {
            let _ = crate::kit::put("wishlist_told", &key(s), &json!(true));
        }
    }
    new
}

fn sale_line(sales: &[&Sale]) -> Option<String> {
    let named: Vec<String> = sales.iter().take(3).map(|s| format!("{} at {} percent off", plain(&s.name), s.pct)).collect();
    let more = sales.len().saturating_sub(3);
    (!named.is_empty()).then(|| format!("On sale from your Steam wishlist: {}{}.", named.join(", "), if more > 0 { format!(", and {more} more") } else { String::new() }))
}

/// "…, and 9 more, Sir.": the line said to him.
fn to_sir(line: &str) -> String {
    format!("{}, Sir.", line.trim_end_matches('.'))
}

/// The watcher's look (every few hours): new sales as an alert.
pub async fn check_wishlist() {
    if let Ok(sales) = wishlist_sales().await {
        if let Some(line) = sale_line(&untold(&sales)) {
            alert(to_sir(&line));
        }
    }
}

/// "Anything on my wishlist on sale?"
async fn wishlist_answer() -> Result<String, String> {
    let sales = wishlist_sales().await?;
    if sales.is_empty() {
        return Ok(say("Nothing on the wishlist is discounted.", "Nothing on your wishlist is on sale right now, Sir."));
    }
    let _ = untold(&sales);
    let rows: Vec<String> = sales.iter().map(|s| format!("{} — {} % off: {} (was {})", s.name, s.pct, s.price, s.was)).collect();
    crate::kit::show_text("games_wishlist", "STEAM // WISHLIST ON SALE", &rows.join("\n"), [460.0, 360.0]);
    let all: Vec<&Sale> = sales.iter().collect();
    Ok(say(rows.join("\n"), sale_line(&all).map(|l| to_sir(&l)).unwrap_or_default()))
}

fn free_titles(v: &Value) -> Vec<String> {
    v["data"]["Catalog"]["searchStore"]["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["price"]["totalPrice"]["discountPrice"].as_u64() == Some(0) && e["promotions"]["promotionalOffers"].as_array().is_some_and(|o| !o.is_empty()))
        .filter_map(|e| e["title"].as_str().map(str::to_string))
        .collect()
}

async fn free_games() -> Result<String, String> {
    let titles = epic_free_now().await.map_err(|e| format!("Epic's store didn't answer: {e}"))?;
    Ok(if titles.is_empty() {
        say("Nothing free on Epic right now.", "Nothing is free on Epic right now, Sir.")
    } else {
        say(format!("Free on Epic: {}", titles.join(", ")), format!("Free on Epic this week, Sir: {}.", titles.join(" and ")))
    })
}

// --------------------------------------------------------------------------------- VRAM ----

/// Video memory per program (Windows' "GPU Process Memory" counters), the largest first, in MB;
/// without the processes `skip` knows by their id.
#[cfg(windows)]
pub fn vram_by_program(skip: impl Fn(u32) -> bool) -> Vec<(String, u64)> {
    use windows::core::w;
    use windows::Win32::System::Performance::{PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_MORE_DATA};
    let mut per_pid: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
    // SAFETY: one query and one counter, the item buffer sized as PDH asked, closed at the end.
    unsafe {
        let (mut query, mut counter) = (0isize, 0isize);
        if PdhOpenQueryW(None, 0, &mut query) != 0 {
            return Vec::new();
        }
        if PdhAddEnglishCounterW(query, w!("\\GPU Process Memory(*)\\Dedicated Usage"), 0, &mut counter) == 0 && PdhCollectQueryData(query) == 0 {
            let (mut size, mut count) = (0u32, 0u32);
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, None) == PDH_MORE_DATA {
                let mut buf = vec![0u8; size as usize];
                let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                if PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, Some(items)) == 0 {
                    for i in 0..count as usize {
                        let item = &*items.add(i);
                        let name = item.szName.to_string().unwrap_or_default();
                        // "pid_1234_luid_0x…_phys_0"
                        let pid = name.strip_prefix("pid_").and_then(|r| r.split('_').next()).and_then(|p| p.parse::<u32>().ok());
                        if let Some(pid) = pid {
                            *per_pid.entry(pid).or_default() += item.FmtValue.Anonymous.largeValue.max(0) as u64;
                        }
                    }
                }
            }
        }
        PdhCloseQuery(query);
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, sysinfo::ProcessRefreshKind::new());
    let mut per_name: Vec<(String, u64)> = Vec::new();
    for (pid, bytes) in per_pid {
        let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)).filter(|_| !skip(pid)) else { continue };
        let name = p.name().to_string_lossy().trim_end_matches(".exe").to_string();
        match per_name.iter_mut().find(|(n, _)| *n == name) {
            Some((_, b)) => *b += bytes,
            None => per_name.push((name, bytes)),
        }
    }
    let mut out: Vec<(String, u64)> = per_name.into_iter().map(|(n, b)| (n, b / 1_048_576)).filter(|(_, mb)| *mb >= 50).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// One DRM client's video memory in KiB from a `/proc/<pid>/fdinfo/<fd>` file: (client id, KiB).
/// The kernel's AMD and Intel drivers write "drm-memory-vram:" or "drm-total-vram0:" lines.
#[cfg(any(not(windows), test))]
fn drm_vram_kib(fdinfo: &str) -> Option<(u64, u64)> {
    let value = |key: &str| fdinfo.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')).map(str::trim);
    let id = value("drm-client-id")?.parse().ok()?;
    let kib = fdinfo.lines().filter(|l| l.starts_with("drm-memory-vram") || l.starts_with("drm-total-vram")).filter_map(|l| l.split_once(':')?.1.split_whitespace().next()?.parse::<u64>().ok()).max()?;
    Some((id, kib))
}

/// `nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits`: (pid, MiB).
#[cfg(any(not(windows), test))]
fn nvidia_apps(csv: &str) -> Vec<(u32, u64)> {
    csv.lines().filter_map(|l| l.split_once(',').and_then(|(pid, mb)| Some((pid.trim().parse().ok()?, mb.trim().parse().ok()?)))).collect()
}

/// Video memory per program on Linux: the DRM clients' fdinfo (AMD, Intel) and, for NVIDIA's
/// driver, which writes none, `nvidia-smi`.
#[cfg(not(windows))]
pub fn vram_by_program(skip: impl Fn(u32) -> bool) -> Vec<(String, u64)> {
    let mut per_pid: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let mut seen = std::collections::HashSet::new();
        for fd in std::fs::read_dir(entry.path().join("fdinfo")).into_iter().flatten().flatten() {
            if let Some((client, kib)) = std::fs::read_to_string(fd.path()).ok().as_deref().and_then(drm_vram_kib) {
                if seen.insert(client) {
                    *per_pid.entry(pid).or_default() += kib / 1024;
                }
            }
        }
    }
    if let Ok(out) = std::process::Command::new("nvidia-smi").args(["--query-compute-apps=pid,used_memory", "--format=csv,noheader,nounits"]).stderr(std::process::Stdio::null()).output() {
        for (pid, mb) in nvidia_apps(&String::from_utf8_lossy(&out.stdout)) {
            *per_pid.entry(pid).or_default() += mb;
        }
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, sysinfo::ProcessRefreshKind::new());
    let mut per_name: Vec<(String, u64)> = Vec::new();
    for (pid, mb) in per_pid {
        let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)).filter(|_| !skip(pid)) else { continue };
        let name = p.name().to_string_lossy().to_string();
        match per_name.iter_mut().find(|(n, _)| *n == name) {
            Some((_, m)) => *m += mb,
            None => per_name.push((name, mb)),
        }
    }
    per_name.retain(|(_, mb)| *mb >= 50);
    per_name.sort_by(|a, b| b.1.cmp(&a.1));
    per_name
}

fn vram_report() -> String {
    let top = vram_by_program(|_| false);
    if top.is_empty() {
        return say("No program holds more than 50 MB of video memory.", "Nothing is holding much video memory, Sir.");
    }
    let size = |mb: u64| if mb >= 1024 { format!("{:.1} GB", mb as f64 / 1024.0) } else { format!("{mb} MB") };
    let lines: Vec<String> = top.iter().take(6).map(|(n, mb)| format!("{n} {}", size(*mb))).collect();
    let (big, mb) = &top[0];
    say(lines.join("\n"), format!("{big} holds the most, Sir: {}.", size(*mb)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whether_a_game_runs_on_linux_is_read_from_the_three_lists() {
        for (said, game) in [
            ("does elden ring run on linux", "elden ring"),
            ("Can I play Valorant on Linux?", "valorant"),
            ("is the game fortnite playable on linux", "fortnite"),
            ("how well does gta 5 run on proton", "gta 5"),
            ("läuft fortnite unter linux", "fortnite"),
            ("kann ich roblox auf linux spielen", "roblox"),
            ("will hollow knight silksong work on the steam deck", "hollow knight silksong"),
        ] {
            assert_eq!(command(said), Some(json!({"action": "linux", "game": game})), "{said}");
            let (tool, args) = crate::phrasings::route(said).unwrap_or_default();
            assert_eq!((tool.as_str(), &args["action"]), ("games", &json!("linux")), "{said}: {args}");
        }
        for said in [
            "does it run on linux", "what runs on linux", "is my pc on linux", "can you play music on my phone", "who made linux", "does this game run on linux", "do most games run on linux", "do you run on linux",
            "how does docker work on linux", "wie funktioniert wayland unter linux", "does bluetooth work on linux", "does my printer work with linux", "läuft mein drucker unter linux",
        ] {
            assert_eq!(command(said), None, "{said}");
        }
        let game = |id: u64, name: &str, linux: bool| json!({"id": id, "name": name, "platforms": {"linux": linux}});
        let steam = json!({"items": [game(2622380, "ELDEN RING NIGHTREIGN", false), game(1245620, "ELDEN RING", false)]});
        let guards = json!([
            {"name": "Elden Ring", "status": "Supported", "anticheats": ["Easy Anti-Cheat"], "notes": [["Needs the DLC.", null]], "storeIds": {"steam": "1245620"}},
            {"name": "Overwatch 2 (FACEIT)", "status": "Broken", "anticheats": ["FACEIT"], "notes": [], "storeIds": {}},
            {"name": "Overwatch 2", "status": "Supported", "anticheats": ["Warden"], "notes": [], "storeIds": {"steam": "2357570"}},
            {"name": "Valorant", "status": "Denied", "anticheats": ["Vanguard"], "notes": [], "storeIds": {}},
        ]);
        let answer = |asked: &str, steam: &Value, tier: &str| {
            let (game, guard) = listed(asked, steam, &guards);
            linux_answer(game, guard, &json!({"tier": tier, "total": 2115}))
        };
        let elden = answer("elden ring", &steam, "gold").unwrap();
        assert!(elden.contains("ELDEN RING runs well through Proton") && elden.contains("gold, 2115 reports") && elden.contains("Needs the DLC.") && !elden.contains("NIGHTREIGN"), "{elden}");
        // (Not on Steam: another game its search finds is not taken for it.)
        let valorant = answer("valorant", &json!({"items": [game(5, "Valor Tactics", true)]}), "").unwrap();
        assert!(valorant.contains("No, Sir. Valorant's maker keeps Linux out, through Vanguard"), "{valorant}");
        assert!(answer("overwatch", &json!({}), "").unwrap().contains("Overwatch 2 runs on Linux"));
        assert!(answer("silksong", &json!({"items": [game(1030300, "Hollow Knight: Silksong", true)]}), "").unwrap().contains("a Linux version of its own"));
        assert!(answer("hollow night", &json!({"items": [game(367520, "Hollow Knight", true)]}), "").unwrap().contains("Hollow Knight has a Linux version"));
        assert_eq!((answer("photoshop", &json!({"items": []}), ""), answer("photoshop", &json!({"items": [game(7, "Truck Driver", true)]}), "")), (None, None));
    }

    #[test]
    fn video_memory_is_read_from_the_drm_and_nvidia_outputs() {
        let info = "pos:	0
drm-driver:	amdgpu
drm-client-id:	42
drm-memory-gtt:	1000 KiB
drm-memory-vram:	524288 KiB
";
        assert_eq!(drm_vram_kib(info), Some((42, 524288)));
        assert_eq!(drm_vram_kib("drm-client-id:	7
drm-total-vram0:	2048 KiB
"), Some((7, 2048)));
        assert_eq!(drm_vram_kib("pos:	0
flags:	02
"), None);
        assert_eq!(nvidia_apps("1234, 2048
99, 12
not a row
"), [(1234, 2048), (99, 12)]);
    }

    #[test]
    fn games_are_named_the_way_he_says_them() {
        assert!(names("gta", "Grand Theft Auto V") && names("gta 5", "Grand Theft Auto V") && names("batman", "Batman™: Arkham Knight"));
        assert!(names("arkham knight", "Batman™: Arkham Knight") && !names("minecraft", "Grand Theft Auto V") && !names("ga", "Grand Theft Auto V"));
        assert_eq!(find("gta").map(|g| g.name).as_deref(), Some("Grand Theft Auto V"), "the shortest that fits");
        assert_eq!(find("timer"), None);
    }

    #[test]
    fn the_current_game_comes_from_the_tracker_without_guessing() {
        for order in ["What game am I playing right now?", "Which game is running and for how long?",
            "How long has this game been running?", "How long have I been playing this game?",
            "Welches Spiel spiele ich gerade?", "Wie lange läuft mein Spiel schon?", "Is the game still running?", "Läuft gerade ein Spiel?"] {
            let road = crate::phrasings::route(order);
            assert_eq!(road, Some(("games".into(), json!({"action":"playtime","span":"session"}))), "{order}");
        }
        for other in ["what am i playing", "what game should i play", "how long has this song been playing", "what game am i playing tomorrow"] {
            assert!(command(other).is_none(), "{other}");
        }
        assert!(session_answer(None).contains("No game detected"));
        for (seconds, span) in [(12, "less than a minute"), (119, "1 minute"), (5820, "1 hour 37 minutes")] {
            let answer = session_answer(Some(("Example Game™".into(), std::time::Duration::from_secs(seconds))));
            assert!(answer.contains("Example Game") && !answer.contains('™') && answer.contains(span), "{answer}");
        }
    }

    #[test]
    fn his_words_for_the_games_kit() {
        let action = |s: &str| command(s).map(|v| v["action"].as_str().unwrap_or("").to_string());
        assert_eq!(command("start batman"), Some(json!({"action": "start", "game": "Batman™: Arkham Knight"})));
        assert_eq!(command("Launch GTA 5 please"), Some(json!({"action": "start", "game": "Grand Theft Auto V"})));
        assert_eq!(command("start the timer"), None, "only his games are started");
        assert_eq!(action("what games do I have?").as_deref(), Some("list"));
        assert_eq!(command("how long have I played this week"), Some(json!({"action": "playtime", "span": "week"})));
        assert_eq!(command("how long did i play in the last ten days"), Some(json!({"action": "playtime", "span": "in the last ten days"})));
        assert_eq!(command("how long did i play minecraft last summer"), Some(json!({"action": "playtime", "span": "last summer", "game": "Minecraft"})));
        assert_eq!(command("how long have i been playing"), Some(json!({"action": "playtime", "span": "today"})));
        assert_eq!(command("remind me after the game to do my homework"), Some(json!({"action": "after", "text": "do my homework"})));
        for (said, minutes, today, daily) in [
            ("Remind me when I have played for an hour", 60, false, false),
            ("Tell me when I've been playing for two hours today", 120, true, false),
            ("Limit me to one hour of gaming today", 60, true, false),
            ("Limit my gaming to 2 hours a day", 120, true, true),
            ("Sag mir Bescheid, wenn ich eine Stunde gespielt habe", 60, false, false),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({"action": "play_limit", "minutes": minutes, "today": today, "daily": daily})), "{said}");
        }
        assert_eq!(command("remove the gaming limit"), Some(json!({"action": "play_limit", "minutes": 0})));
        assert_eq!(command("tell me when i have played my last card"), None);
        assert_eq!(command("when GTA starts, set the volume to 40 and open discord"), Some(json!({"action": "routine", "game": "Grand Theft Auto V", "order": "set the volume to 40 and open discord"})));
        assert_eq!(command("whenever i start batman open discord"), Some(json!({"action": "routine", "game": "Batman™: Arkham Knight", "order": "open discord"})));
        assert_eq!(command("whenever it rains open the weather"), None, "not a game: the rules' own words");
        assert_eq!(command("any news for gta"), Some(json!({"action": "news", "game": "Grand Theft Auto V"})));
        assert_eq!(action("are there any free games this week").as_deref(), Some("free"));
        assert_eq!(action("what's using my vram").as_deref(), Some("vram"));
        assert_eq!(command("tell me when the gta download is done"), Some(json!({"action": "watch_download", "game": "gta"})));
        assert_eq!(command("stop gaming at 10 on school nights"), Some(json!({"action": "bedtime", "at": "22:00"})));
        assert_eq!(command("remind me to stop playing at 21:30 on school nights"), Some(json!({"action": "bedtime", "at": "21:30"})));
    }

    #[test]
    fn a_filler_word_starts_no_game() {
        for s in ["start it", "launch it", "start the game", "start one"] {
            assert_eq!(command(s), None, "{s}");
        }
        assert_eq!(command("start it takes example"), Some(json!({"action": "start", "game": "It Takes Example"})));
        assert_eq!(command("start the example game"), Some(json!({"action": "start", "game": "The Example Game"})), "a filler word still tells his games apart");
    }

    #[test]
    fn a_game_question_searches_with_the_game() {
        let game = "Batman™: Arkham Knight";
        assert_eq!(game_query("how do I beat the first boss", game).as_deref(), Some("how do I beat the first boss Batman: Arkham Knight"));
        assert_eq!(game_query("where is the riddler trophy in arkham knight", game), None, "named already");
        assert_eq!(game_query("who won the match yesterday", game), None, "no game question");
        for q in [
            "how do I reset my router", "where is the nearest pharmacy", "how to get the bus to school", "a guide to my tax return",
            "what's my battery level", "how do I unlock my phone", "pause the research mission", "which chapter is the test about",
        ] {
            assert_eq!(game_query(q, game), None, "not about the game: {q}");
        }
    }

    #[test]
    fn a_school_night_time_is_an_evening_time() {
        use chrono::TimeZone;
        for (said, at) in [("10", "22:00"), ("22:30", "22:30"), ("9 pm", "21:00")] {
            assert_eq!(evening_time(said).as_deref(), Some(at), "{said}");
        }
        for said in ["12", "0:30", "1 am"] {
            assert_eq!(evening_time(said), None, "{said}");
        }
        assert_eq!(command("stop gaming at 1 am on school nights"), None);
        // A time kept before (noon, one at night) never nudges on a Sunday afternoon.
        let sunday = chrono::Local.with_ymd_and_hms(2026, 11, 15, 14, 0, 0).single().unwrap();
        for at in ["12:00", "01:00"] {
            assert!(nudge_due(sunday, true, Some(at.into()), &mut None).is_none(), "{at}");
        }
    }

    #[test]
    fn a_launcher_handing_over_to_its_game_is_one_session() {
        let _one = crate::kit::test_lock();
        let game = "Example Game";
        crate::kit::put("game_routine", game, &json!("set the volume to 40")).unwrap();
        crate::kit::put("games", "after", &json!(["do my homework"])).unwrap();
        on_change(None, Some(game.into()));
        // The launcher closes; the game itself starts a few seconds later.
        on_change(Some(game.into()), None);
        on_change(None, Some(game.into()));
        let (orders, alerts, kept) = (due_orders(), due_alerts(), crate::kit::get("games", "after"));
        // Another game: this one is over at once.
        on_change(Some(game.into()), Some("Another Game".into()));
        let (ended, _) = (due_alerts(), due_orders());
        *lock(&SESSION) = None;
        assert_eq!(orders, ["set the volume to 40"], "its routine runs once");
        assert!(alerts.is_empty() && kept.is_some(), "the game is not over yet: {alerts:?}");
        assert!(ended.iter().any(|a| a.contains("do my homework")), "{ended:?}");
    }

    #[test]
    fn a_game_gone_30_s_is_over() {
        use chrono::TimeZone;
        let _one = crate::kit::test_lock();
        let at = |m: u32, s: u32| chrono::Local.with_ymd_and_hms(2026, 11, 15, 20, m, s).single().unwrap();
        *lock(&SESSION) = Some(("Example Game".into(), at(0, 0)));
        // It closed at 20:10.
        *lock(&LEFT) = Some(("Example Game".into(), at(10, 0)));
        finish_left(at(10, 29));
        let kept = lock(&SESSION).is_some() && lock(&LEFT).is_some();
        finish_left(at(10, 30));
        let over = lock(&SESSION).is_none() && lock(&LEFT).is_none();
        let played = crate::kit::get("playtime", "2026-11-15|Example Game").and_then(|v| v.as_f64());
        let _ = due_alerts();
        *lock(&SESSION) = None;
        *lock(&LEFT) = None;
        assert!(kept, "gone 29 s: the game may yet come back");
        assert!(over, "gone 30 s: the session is over");
        assert_eq!(played, Some(10.0), "played until the game closed, not until its session ended");
    }

    #[test]
    fn a_restart_in_the_middle_of_a_game_is_no_new_game() {
        let _kit = crate::kit::test_lock();
        let (game, began) = ("Example Game".to_string(), chrono::Local::now() - chrono::Duration::minutes(40));
        crate::kit::put("game_routine", &game, &json!("open Discord")).unwrap();
        crate::kit::put("goes_on", "now", &json!({ "there": chrono::Utc::now().timestamp_millis(), "parts": { "game": [game, began] } })).unwrap();
        let seen = || {
            on_change(None, Some(game.clone()));
            (lock(&SESSION).clone().map(|(_, since)| since), due_orders())
        };
        // The guard sees the game before its session is taken up, or after it …
        let before = seen();
        crate::kit::remove("goes_on", "now");
        take_up(json!([game, began]));
        let after = seen();
        // … and one that begins as he runs is a new one.
        *lock(&SESSION) = None;
        let new = seen();
        crate::kit::remove("game_routine", &game);
        *lock(&SESSION) = None;
        *lock(&LEFT) = None;
        assert_eq!(before, (None, Vec::new()));
        assert_eq!(after, (Some(began), Vec::new()));
        assert!(new.0.is_some_and(|since| since > began) && new.1 == ["open Discord"]);
    }

    #[test]
    fn welcome_back_counts_only_what_came_in() {
        use chrono::TimeZone;
        let at = |m: u32| chrono::Local.with_ymd_and_hms(2026, 11, 15, 20, m, 0).single().unwrap();
        let note = |text: &str, m: u32| crate::hud_notify::Note { text: text.into(), alert: false, at: at(m) };
        let news = "News for Example Game, Sir: Patch 1.2.".to_string();
        let notes = [
            note("Discord: Max Mustermann wrote to JAI: later", 50),
            note("Discord: Max Mustermann wrote to JAI: hi", 30),
            note(&news, 1),
            note("As planned: set the volume to 40", 1),
            note("Discord: Max Mustermann wrote to JAI: earlier", 0),
        ];
        // Played from 20:01 to 20:40: one message came in; the news and the routine are the kit's own.
        assert_eq!(came_in(&notes, at(1)..=at(40), &[news]), ["Discord: Max Mustermann wrote to JAI: hi"]);
        assert_eq!(welcome(1), "Welcome back, Sir. One thing came in while you played. Shall I read it?");
        assert_eq!(welcome(3), "Welcome back, Sir. 3 things came in while you played. Shall I read them?");
    }

    #[test]
    fn the_school_night_nudge_comes_once_on_school_nights() {
        use chrono::TimeZone;
        let at = |d: u32, h: u32, m: u32| chrono::Local.with_ymd_and_hms(2026, 11, d, h, m, 0).single().unwrap();
        let mut last = None;
        // 2026-11-15 is a Sunday (school tomorrow), the 13th a Friday.
        assert!(nudge_due(at(15, 21, 59), true, Some("22:00".into()), &mut last).is_none(), "not yet");
        assert!(nudge_due(at(15, 22, 0), true, Some("22:00".into()), &mut last).is_some());
        assert!(nudge_due(at(15, 22, 5), true, Some("22:00".into()), &mut last).is_none(), "once a night");
        assert!(nudge_due(at(13, 23, 0), true, Some("22:00".into()), &mut None).is_none(), "Friday is no school night");
        assert!(nudge_due(at(16, 22, 30), false, Some("22:00".into()), &mut None).is_none(), "only while he plays");
    }

    /// His account from Steam's sign-in list, the sales from the store's answer (its real shape,
    /// 2026-11-16), and the line said about them.
    #[test]
    fn the_wishlist_s_sales_are_told_biggest_first() {
        let users = r#""users" { "76561190000000001" { "AccountName" "max" "MostRecent" "0" } "76561190000000002" { "AccountName" "maxi" "MostRecent" "1" } }"#;
        assert_eq!(steam_id_from(users).as_deref(), Some("76561190000000002"));
        assert_eq!(steam_id_from(r#""users" { }"#), None);
        let items = json!({"response": {"store_items": [
            {"appid": 620, "name": "Portal 2", "best_purchase_option": {"formatted_final_price": "9,69€"}},
            {"appid": 489830, "name": "The Elder Scrolls V: Skyrim Special Edition", "best_purchase_option": {"formatted_final_price": "7,99€", "formatted_original_price": "39,99€", "discount_pct": 80, "active_discounts": [{"discount_end_date": 1795024800}]}},
            {"appid": 570, "name": "Dota 2", "is_free": true}
        ]}});
        let sales = sales_from(&items);
        assert_eq!(sales, vec![Sale { appid: 489830, name: "The Elder Scrolls V: Skyrim Special Edition".into(), pct: 80, price: "7,99€".into(), was: "39,99€".into(), ends: 1795024800 }]);
        let many: Vec<&Sale> = std::iter::repeat_n(&sales[0], 5).collect();
        assert_eq!(sale_line(&many).unwrap(), format!("On sale from your Steam wishlist: {0}, {0}, {0}, and 2 more.", format!("{} at 80 percent off", plain(&sales[0].name))));
        assert_eq!(sale_line(&[]), None);
        assert_eq!(to_sir("On sale from your Steam wishlist: Portal 2 at 80 percent off, and 9 more."), "On sale from your Steam wishlist: Portal 2 at 80 percent off, and 9 more, Sir.");
        for said in ["Anything on my wishlist on sale?", "is something on my steam wishlist discounted", "Ist was auf meiner Wunschliste im Angebot?"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({"action": "wishlist"})), "{said}");
        }
        let road = crate::phrasings::route("Anything on my wishlist on sale?");
        assert_eq!(road.as_ref().map(|(tool, args)| (tool.as_str(), args["action"].as_str())), Some(("games", Some("wishlist"))), "{road:?}");
    }

    #[test]
    fn games_he_has_not_played_for_months_come_biggest_first() {
        for said in ["Which games haven't I played in months?", "what games have i not played in a while", "show my unplayed games", "Welche Spiele habe ich lange nicht mehr gespielt?"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({"action": "unplayed"})), "{said}");
        }
        assert_eq!(command("which games have i played"), None);
        let now = 1_800_000_000;
        let day = 86_400;
        let rows = vec![
            ("Small Old".to_string(), now - 200 * day, 2_000_000_000),
            ("Fresh".to_string(), now - 10 * day, 90_000_000_000),
            ("Never Started".to_string(), 0, 5_500_000_000),
            ("Big Old".to_string(), now - 95 * day, 120_000_000_000),
        ];
        let (text, spoken) = unplayed_answer(&rows, now);
        let names: Vec<&str> = text.lines().map(|l| l.rsplit("   ").next().unwrap_or("").trim()).collect();
        assert!(text.lines().count() == 3 && !text.contains("Fresh"), "{text}");
        assert!(text.lines().next().unwrap().contains("Big Old") && text.lines().last().unwrap().contains("Small Old"), "biggest first: {names:?}");
        assert!(text.contains("never") && text.contains("120.0 GB"), "{text}");
        assert_eq!(spoken, "3 games you haven't played in three months, Sir, 128 gigabytes together. The biggest is Big Old.");
        assert!(unplayed_answer(&rows[1..2], now).0.is_empty());
    }

    #[test]
    fn steam_manifests_and_epic_offers_are_read() {
        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"271590\"\n\t\"name\"\t\t\"Grand Theft Auto V\"\n\t\"StateFlags\"\t\t\"1026\"\n\t\"installdir\"\t\t\"Grand Theft Auto V\"\n\t\"BytesToDownload\"\t\t\"1000\"\n\t\"BytesDownloaded\"\t\t\"250\"\n}";
        assert_eq!(vdf_value(manifest, "appid").as_deref(), Some("271590"));
        assert_eq!(vdf_values("\"path\"\t\t\"D:\\\\SteamLibrary\"", "path"), vec![r"D:\SteamLibrary".to_string()]);
        let dir = std::env::temp_dir().join(format!("jai_manifest_{}", std::process::id()));
        std::fs::write(&dir, manifest).unwrap();
        assert_eq!(download_state(&dir), Some((250, 1000, false)), "1026: an update downloading");
        let _ = std::fs::remove_file(&dir);
        let epic = json!({"data": {"Catalog": {"searchStore": {"elements": [
            {"title": "Free One", "price": {"totalPrice": {"discountPrice": 0}}, "promotions": {"promotionalOffers": [{"promotionalOffers": [{}]}]}},
            {"title": "Next Week", "price": {"totalPrice": {"discountPrice": 1999}}, "promotions": {"promotionalOffers": [], "upcomingPromotionalOffers": [{}]}}
        ]}}}});
        assert_eq!(free_titles(&epic), vec!["Free One".to_string()]);
        assert!(not_a_game("Steamworks Common Redistributables") && not_a_game("Wallpaper Engine") && !not_a_game("Grand Theft Auto V"));
    }

    #[test]
    fn play_time_adds_up_the_days() {
        let _one = crate::kit::test_lock();
        // (At noon: his day ends at five in the morning.)
        let now = chrono::Local::now().date_naive().and_hms_opt(12, 0, 0).unwrap().and_local_timezone(chrono::Local).unwrap();
        let today = now.format("%Y-%m-%d").to_string();
        crate::kit::put("playtime", &format!("{today}|Grand Theft Auto V"), &json!(0.25)).unwrap();
        assert!(playtime_answer("today", now + chrono::Duration::hours(14)).contains("less than a minute today"), "at two in the morning it is still that day");
        assert!(playtime_answer("today", now).contains("less than a minute"));
        crate::kit::put("playtime", &format!("{today}|Grand Theft Auto V"), &json!(95.0)).unwrap();
        crate::kit::put("playtime", "2001-01-01|Old Game", &json!(500.0)).unwrap();
        let said = playtime_answer("today", now);
        assert!(said.contains("1 hour 35 minutes today, Sir: Grand Theft Auto V 1 hour 35 minutes."), "{said}");
        // One game by its name, and when it was.
        let yesterday = now.date_naive().pred_opt().unwrap();
        crate::kit::put("playtime", &format!("{yesterday}|Test Quest"), &json!(120.0)).unwrap();
        assert_eq!((latest("yesterday", now).as_deref(), latest("", now).as_deref()), (Some("Test Quest"), Some("Grand Theft Auto V")));
        assert!(playtime_answer("yesterday", now).contains("2 hours yesterday, Sir: Test Quest 2 hours."), "{}", playtime_answer("yesterday", now));
        assert!(game_answer("Test Quest", Some("yesterday"), None, now).contains("2 hours of Test Quest yesterday, Sir."));
        assert!(playtime_answer("yesterday evening", now).contains("by the day"));
        crate::kit::put("playtime", "2026-11-16|Test Quest", &json!(60.0)).unwrap();
        let told = |span, since| game_answer("Test Quest", span, since, now);
        assert!(told(Some("today"), None).contains("You haven't played Test Quest today, Sir."));
        assert!(told(Some(""), None).contains("3 hours of Test Quest since 16 November, Sir."), "{}", told(Some(""), None));
        assert!(told(None, None).contains("You last played Test Quest yesterday, Sir, for 2 hours."));
        assert!(told(None, Some(now)).contains("You're playing Test Quest right now, Sir."));
        assert!(told(Some(""), Some(now - chrono::Duration::minutes(30))).contains("3 hours 30 minutes of Test Quest since 16 November, Sir, 30 minutes of it today."));
        for (said, want) in [
            ("How long did I play Test Quest this week?", json!({"action": "playtime", "span": "week", "game": "Test Quest"})),
            ("How much time have I spent playing Test Quest?", json!({"action": "playtime", "span": "", "game": "Test Quest"})),
            ("Wie lange habe ich heute Minecraft gespielt?", json!({"action": "playtime", "span": "today", "game": "Minecraft"})),
            ("When did I last play Test Quest?", json!({"action": "last_played", "game": "Test Quest"})),
            ("Open that game I played yesterday", json!({"action": "start", "game": "", "span": "yesterday"})),
            ("Start my last game", json!({"action": "start", "game": "", "span": ""})),
            ("Starte das Spiel, das ich zuletzt gespielt habe", json!({"action": "start", "game": "", "span": ""})),
            ("What games did I play today?", json!({"action": "playtime", "span": "today"})),
            ("How much did I play this week?", json!({"action": "playtime", "span": "week"})),
            ("How long did I play yesterday?", json!({"action": "playtime", "span": "yesterday"})),
            ("How many hours did I play this year?", json!({"action": "playtime", "span": "this year"})),
            ("What did I play most this year?", json!({"action": "playtime", "span": "this year"})),
            ("Which game have I played the most?", json!({"action": "playtime", "span": "this year"})),
            ("What games did I play last week?", json!({"action": "playtime", "span": "last week"})),
            ("How long did I play Test Quest last month?", json!({"action": "playtime", "span": "last month", "game": "Test Quest"})),
            ("Wie lange habe ich gestern Test Quest gespielt?", json!({"action": "playtime", "span": "gestern", "game": "Test Quest"})),
            ("Wie lange habe ich letzte Woche gespielt?", json!({"action": "playtime", "span": "letzte woche"})),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(want), "{said}");
        }
        for other in ["how long did i play guitar", "how long did i play the piano today", "when did i last play tennis"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_game_is_opened_by_any_word_that_clearly_names_it() {
        let gta = ("games", json!({"action": "start", "game": "Grand Theft Auto V"}));
        let app = |name: &str| ("open_application", json!({ "app_name": name }));
        for (said, want) in [
            ("Play GTA 5", gta.clone()),
            ("Let's play GTA 5 together", gta.clone()),
            ("open gta 5", gta.clone()),
            ("Ich will GTA 5 spielen", gta.clone()),
            ("play batman arkham knight", ("games", json!({"action": "start", "game": "Batman™: Arkham Knight"}))),
            ("I want to play Minecraft", app("Minecraft")),
            ("Lass uns eine Runde Roblox spielen", app("Roblox")),
        ] {
            assert_eq!(by_name(&crate::intents::normalize_phrase(said)), Some(want.clone()), "{said}");
            assert_eq!(crate::phrasings::route(said), Some((want.0.to_string(), want.1)), "{said}");
        }
        // (A song may be called so, and what is no game is none.)
        for other in ["play batman", "play some music", "play chess", "open the door", "play minecraft music", "quit gta 5", "open minecraft.net"] {
            assert_eq!(by_name(other), None, "{other}");
        }
        assert!(clearly("gta", "Grand Theft Auto V") && clearly("the forest", "The Forest") && !clearly("thunder", "War Thunder") && !clearly("code", "Code Vein"));
    }
}
