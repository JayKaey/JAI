//! Party lyrics (2026-12-15): the playing song's words over a whole monitor, in time with the
//! song, the way a lyric video shows them, in a look of its own for every song: its colours,
//! its type, how its words move and what moves behind them (`style`). The "party lyrics"
//! protocol starts it; its step names the playlist he plays when nothing plays (`run`), in Sir's
//! words, changed in the protocol window like any step. "Move it to my third monitor" moves
//! it there (`to_monitor`). `gui_party` draws it.

use crate::holo::Face;
use crate::holo_theme::Theme;
use crate::protocols::{Step, ORDER};
use crate::tools::ToolContext;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "party_lyrics";
/// The protocol that starts it, one he comes with (`protocols::starter_protocols`).
pub const PROTOCOL: &str = "party lyrics";
/// Its window's title (what "move the party lyrics" finds it by, on KDE too).
pub const TITLE: &str = "Party lyrics \u{2014} J.A.I.";

static ON: AtomicBool = AtomicBool::new(false);
/// The monitor it stands on (1-based; 0: none yet, it opens on the one Sir works on).
static MONITOR: AtomicUsize = AtomicUsize::new(0);

pub fn is_on() -> bool {
    ON.load(Ordering::Acquire)
}

/// The monitor it stands on, once it stands somewhere.
pub fn monitor() -> Option<usize> {
    Some(MONITOR.load(Ordering::Acquire)).filter(|m| *m > 0)
}

/// It stands on monitor `index` (1-based) from now on.
pub fn place(index: usize) {
    MONITOR.store(index, Ordering::Release);
}

/// Ends it (his "stop", Escape, the window closed).
pub fn stop() {
    ON.store(false, Ordering::Release);
    MONITOR.store(0, Ordering::Release);
}

const WORDS: &str = r"party[\s-]*(?:lyrics?|songtexte?|liedtexte?)(?:[\s-]*(?:mode|modus|video))?";
const NAME: &str = r"(?:(?:hey\s+)?(?:jai|jay|j\.a\.i\.?)[\s,]+)?(?:please\s+|bitte\s+)?";

static START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?:start|show|open|begin|enable|engage|activate|(?:turn|switch|put)(?:\s+on)?|starte|zeig(?:e)?(?:\s+mir)?|mach|aktivier(?:e)?|schalt(?:e)?)\s+(?:the\s+|my\s+|some\s+|die\s+|den\s+|das\s+)?)?{WORDS}(?:\s+(?:on|an|ein))?(?:[\s,;:-]+(?:and\s+|or\s+|else\s+|otherwise\s+|und\s+|sonst\s+)?(?:if|when|wenn|falls)\s+(?:no|nothing|keine?|nichts)\s+(?:music\s+|musik\s+)?(?:is\s+)?(?:playing|plays|on|l(?:ä|ae)uft|spielt)[\s,]+(?:then\s+|dann\s+)?(?:play|spiel(?:e)?)\s+(?:my\s+|the\s+|meine?\s+|die\s+)?(?P<list>.+?)(?:\s+play\s*liste?)?)?$"
    ))
    .expect("valid party lyrics regex")
});
static STOP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?:stop|end|close|exit|quit|hide|deactivate|disable|disengage|turn\s+off|switch\s+off|beende|stopp(?:e)?|schlie(?:ß|ss)e?|deaktivier(?:e)?)\s+(?:the\s+|my\s+|die\s+|den\s+|das\s+)?{WORDS}|(?:(?:turn|switch|put|mach|schalt(?:e)?)\s+(?:the\s+|my\s+|die\s+|den\s+|das\s+)?)?{WORDS}\s+(?:off|aus|stop))$"
    ))
    .expect("valid party lyrics regex")
});

/// "Start party lyrics", "party lyrics off", and the protocol's own step: "show party lyrics, if
/// no music is playing play JaysRock" (the playlist as it was said, capitals and all).
pub fn command(said: &str) -> Option<Value> {
    let s = said.trim().trim_end_matches(['.', '!', '?']).trim();
    if STOP.is_match(s) {
        return Some(json!({ "action": "stop" }));
    }
    let found = START.captures(s)?;
    Some(match found.name("list").map(|l| l.as_str().trim()).filter(|l| !l.is_empty()) {
        Some(list) => json!({ "action": "start", "playlist": list }),
        None => json!({ "action": "start" }),
    })
}

/// The step in the protocol window's words, which `command` reads back.
pub fn words(args: &Value) -> String {
    match (args["action"].as_str(), args["playlist"].as_str().map(str::trim).filter(|p| !p.is_empty())) {
        (Some("stop"), _) => "Stop the party lyrics".into(),
        (_, Some(list)) => format!("Show party lyrics, if no music is playing play {list}"),
        _ => "Show party lyrics".into(),
    }
}

/// Whether Sir means the party lyrics by a window's name ("the party lyrics", "the lyrics").
pub fn named(name: &str) -> bool {
    let n = name.to_lowercase();
    ["party", "lyric", "songtext", "liedtext"].iter().any(|w| n.contains(w))
}

/// The playlist a protocol's steps name for it (his own words or the built-in step).
fn playlist_in(steps: &[Step]) -> Option<String> {
    steps.iter().find_map(|step| {
        let args = match step.tool.as_str() {
            ORDER => command(step.args["order"].as_str()?)?,
            TOOL => step.args.clone(),
            _ => return None,
        };
        args["playlist"].as_str().map(str::to_string)
    })
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    use crate::kit::say;
    if crate::live_self_tester::dry() {
        return Ok(say("Party lyrics.", "Party lyrics, Sir."));
    }
    if args["action"] == "stop" {
        let was = is_on();
        stop();
        crate::gui::refresh();
        return Ok(if was { say("Party lyrics off.", "Party's over, Sir.") } else { say("The party lyrics were not on.", "They were not on, Sir.") });
    }
    ON.store(true, Ordering::Release);
    crate::gui::refresh();
    // (Said without a playlist, "show party lyrics" takes the one his protocol names.)
    let playlist = args["playlist"].as_str().map(str::to_string).or_else(|| ctx.protocols.get(PROTOCOL).and_then(|p| playlist_in(&p.steps))).filter(|p| !p.trim().is_empty());
    let Some(list) = playlist else { return Ok(say("Party lyrics on.", "Party lyrics, Sir.")) };
    let playing = tokio::time::timeout(Duration::from_secs(2), crate::music::now_playing()).await.ok().flatten().is_some_and(|n| n.playing);
    if playing {
        return Ok(say("Party lyrics on.", "Party lyrics, Sir."));
    }
    let played = Box::pin(ctx.execute("control_music", &json!({ "action": "play", "playlist_name": list }))).await;
    // (The player's window comes up over them as the music starts: they come back in front, at
    // once and again when a slow player has opened, without taking the keyboard.)
    if played.success {
        tokio::spawn(async {
            for wait in [0, 3] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                crate::own_windows::to_front(TITLE);
            }
        });
    }
    Ok(if played.success {
        say(format!("Party lyrics on, with {list}."), format!("Party lyrics, Sir, with {list}."))
    } else {
        say(format!("Party lyrics on, but {list} would not play: {}", played.output), "Party lyrics, Sir, but the playlist would not play.")
    })
}

/// "Move the party lyrics to my third monitor": the whole of that monitor from then on.
pub fn to_monitor(target: &Value) -> Result<String, String> {
    let monitors = crate::monitors::recent();
    let current = monitor().or_else(|| crate::own_windows::find(TITLE).and_then(|w| crate::monitors::monitor_at(&monitors, (w.rect[0] + w.rect[2]) / 2, (w.rect[1] + w.rect[3]) / 2)));
    let index = crate::monitors::resolve(target, current, &monitors).ok_or_else(|| format!("There is no such monitor; Sir has {}.", monitors.len()))?;
    place(index);
    crate::gui::refresh();
    Ok(format!("The party lyrics fill Monitor {index} now.\nSpoken: On monitor {index}, Sir."))
}

// ------------------------------------------------------------------------------ in time ----

/// Where the song stands in its words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    /// Line `index` is being sung: `since` seconds ago it began, and it is sung over `length`.
    Line { index: usize, since: f32, length: f32 },
    /// Between lines: line `next` comes in `wait` seconds.
    Before { next: usize, wait: f32 },
    /// After the last line.
    Done,
}

/// How long before its time a line comes onto the screen (s): its entrance lands as it is sung.
pub const EARLY: f32 = 0.3;

/// The moment `position` seconds into a song with these timed lines. A line shows from `EARLY`
/// before its time (`since` below 0 then) until the next begins, ten seconds at most
/// (`music_lyrics::line_at`'s rule); it is sung over most of that time, at least half a second.
pub fn moment(lines: &[(f32, String)], position: f32) -> Moment {
    if let Some(index) = lines.iter().rposition(|(at, _)| *at - EARLY <= position) {
        let start = lines[index].0;
        let holds = lines.get(index + 1).map_or(8.0, |next| next.0 - start).min(10.0);
        let since = position - start;
        if since < holds {
            return Moment::Line { index, since, length: (holds * 0.85).clamp(0.5, 6.0) };
        }
    }
    match lines.iter().position(|(at, _)| *at - EARLY > position) {
        Some(next) => Moment::Before { next, wait: lines[next].0 - position },
        None => Moment::Done,
    }
}

/// The words of a line and when each begins to be sung (0-1 of the line), by their letters.
pub fn words_of(line: &str) -> Vec<(&str, f32)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let total = words.iter().map(|w| w.chars().count()).sum::<usize>().max(1) as f32;
    let mut sung = 0.0;
    words
        .into_iter()
        .map(|w| {
            let at = sung / total;
            sung += w.chars().count() as f32;
            (w, at)
        })
        .collect()
}

// ------------------------------------------------------------------------------ a look ----

/// How a song's words move: one idea a look, made the way Apple makes its own (Sir, 2026-12-15:
/// "it should look exactly like they all were made by apple", with warps between): one type
/// family, white words over the song's colours, the sung word filling, springs for every move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Apple's lyrics: a column of lines gliding up, the sung one filling word by word.
    Sweep,
    /// The iPhone's picker wheel: the words on a turning drum, the sung one in the band.
    Ship,
    /// The words pile up as they are sung, the newest largest at the bottom.
    Visual,
    /// The sung word in the middle; those before drift out into the dark, out of focus.
    Scatter,
    /// A column of small words magnified under the singing, as the Dock swells under a pointer.
    Reel,
    /// A giant crop of the sung word drifting behind, the line set over it.
    Mosaic,
    /// Tall capitals leaning, laid back into the screen, their letters rising one by one.
    Slant,
    /// The word in a black capsule that stretches to each new word, as the island on a phone.
    Elastic,
    /// A poster set word by word, each landing heavy at its own size.
    Stomp,
    /// The line riding a wave that runs through it and grows with the music.
    Warp,
    /// A heavy word whose letters drop in and bounce; the kick sends rings out from it.
    Recoil,
    /// A row a word, every row stretched to one width, light and heavy in turn.
    Flex,
    /// The word swelling under a lens, the words to come bent round its rim.
    Fisheye,
    /// The pile of `Visual` seen through a lens, leaning.
    FisheyeVisual,
    /// A light first word and heavy ones under it; the view glides down to each.
    Glide,
    /// The word inside a ring that fills with the line, as an activity ring fills.
    Iris,
    /// The lines as a page and a camera on it, following the word, the rest out of focus.
    FollowFocus,
    /// The line as a constellation: stars joined by fine lines as the words are sung.
    Constellation,
    /// The word in a fine serif, outlines of itself falling back behind it.
    Echo,
    /// The word over layers of itself in the song's colours, stepping out as it lands.
    Prism,
    /// The words on panels hung one under another, each folding down as it is sung.
    Hinge,
    /// The words round a great drum rolling to the front, onto a band of the song's colour.
    Torque,
    /// A road to the horizon: the words come down it out of the distance and rush past.
    Rush,
    /// One huge word in tall capitals, its depth falling away behind it.
    Broadside,
    /// Type on a page: the song set small behind, the line typed out in front.
    Typeset,
    /// A board of paper cards, a word on each, the sung one lifting off.
    Clippings,
    /// Black and white serif capitals, the ground turning over with each line.
    SilverType,
    /// A page of type and a marker running under the words as they are sung.
    Highlighter,
    /// A ring of light, and each word coming out of it as through a whirlpool.
    Portal,
    /// A chat: each line a message, the sung one just sent in a bubble.
    Storyboard,
    /// The song as code in an editor, the line typed out with a block cursor.
    Script,
    /// Cuts from one composition to the next, a word each.
    Cutscene,
    /// The word as solid letters in space, turning slowly.
    Block,
    /// The line stands; each word turns over like a card as it is sung.
    Flip,
    /// Cover Flow with words: the sung one facing out, the rest turned to the sides.
    Drum,
    /// The words fly at Sir out of the distance, stop to be sung, and pass him.
    Fly,
    /// The lines laid on a floor running away, rolling on a line at a time.
    Floor,
    /// The words ride a tilted ring round the middle, the sung one at its front.
    Orbit,
    /// The line in tubes of light, each word flickering on as it is sung.
    Neon,
}

impl Motion {
    /// Looks drawn on a ground of their own (paper, or black and white): the song's colours
    /// don't move behind them.
    pub fn paper(self) -> bool {
        matches!(self, Motion::Clippings | Motion::Highlighter | Motion::SilverType)
    }
}

/// What moves behind the words (over a haze of the song's colours, always).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Big soft clouds of colour, drifting.
    Haze,
    /// Light running round the edge of the screen.
    Edge,
    /// The music's spectrum, mirrored at the bottom and the top.
    Bars,
    /// Rings flying out of the middle.
    Tunnel,
    /// Stars rushing past.
    Stars,
    /// A grid floor running to a sun on the horizon.
    Horizon,
}

pub const MOTIONS: [Motion; 39] = [
    Motion::Sweep, Motion::Ship, Motion::Visual, Motion::Scatter, Motion::Reel, Motion::Mosaic, Motion::Slant, Motion::Elastic, Motion::Stomp, Motion::Warp,
    Motion::Recoil, Motion::Flex, Motion::Fisheye, Motion::FisheyeVisual, Motion::Glide, Motion::Iris, Motion::FollowFocus, Motion::Constellation, Motion::Echo,
    Motion::Prism, Motion::Hinge, Motion::Torque, Motion::Rush, Motion::Broadside, Motion::Typeset, Motion::Clippings, Motion::SilverType, Motion::Highlighter,
    Motion::Portal, Motion::Storyboard, Motion::Script, Motion::Cutscene, Motion::Block, Motion::Flip, Motion::Drum, Motion::Fly, Motion::Floor, Motion::Orbit, Motion::Neon,
];
impl Motion {
    /// The faces a look speaks in (a song takes one of them): the family's weights for most, a
    /// serif for the printed looks, tall condensed capitals for the posters, the console's face
    /// for code. (A face drawn by chance for every song, from comic to horror, made each look
    /// cheap: Sir, 2026-12-15, "it looks really AI generated".)
    pub fn faces(self) -> &'static [Face] {
        use crate::holo::party_face::*;
        match self {
            Motion::SilverType | Motion::Clippings | Motion::Echo => &[SERIF, SERIF_ITALIC, FAT_SERIF],
            Motion::Typeset => &[TYPEWRITER, SERIF],
            Motion::Highlighter => &[SERIF, SEMIBOLD],
            Motion::Script => &[Face::Mono],
            Motion::Slant | Motion::Broadside | Motion::Rush | Motion::Stomp | Motion::Torque => &[CONDENSED, CAPITALS, BLACK],
            Motion::Neon | Motion::Constellation | Motion::Storyboard => &[MEDIUM, SEMIBOLD],
            _ => &[BOLD, BLACK, SEMIBOLD],
        }
    }
}

const SCENES: [Scene; 6] = [Scene::Haze, Scene::Edge, Scene::Bars, Scene::Tunnel, Scene::Stars, Scene::Horizon];
/// A song's colours (the light of the sung words and the air, the light further back): Apple's
/// own colours for a dark screen, in the pairs it sets them in. (Sir chose colours of their own
/// for every song over his theme's, 2026-12-15; the stock neon of before read as cheap.)
const PALETTES: [([u8; 3], [u8; 3]); 12] = [
    ([0x0A, 0x84, 0xFF], [0x5E, 0x5C, 0xE6]), // blue, indigo
    ([0xBF, 0x5A, 0xF2], [0x5E, 0x5C, 0xE6]), // purple, indigo
    ([0xFF, 0x37, 0x5F], [0xBF, 0x5A, 0xF2]), // pink, purple
    ([0xFF, 0x9F, 0x0A], [0xFF, 0x37, 0x5F]), // orange, pink
    ([0xFF, 0xD6, 0x0A], [0xFF, 0x9F, 0x0A]), // yellow, orange
    ([0x30, 0xD1, 0x58], [0x40, 0xC8, 0xE0]), // green, teal
    ([0x64, 0xD2, 0xFF], [0x0A, 0x84, 0xFF]), // cyan, blue
    ([0x63, 0xE6, 0xE2], [0x30, 0xD1, 0x58]), // mint, green
    ([0xFF, 0x45, 0x3A], [0xFF, 0x9F, 0x0A]), // red, orange
    ([0xDA, 0x8F, 0xFF], [0xFF, 0x37, 0x5F]), // lavender, pink
    ([0x40, 0xC8, 0xE0], [0x5E, 0x5C, 0xE6]), // teal, indigo
    ([0xFF, 0x7A, 0x59], [0xBF, 0x5A, 0xF2]), // coral, purple
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub theme: Theme,
    pub face: Face,
    pub motion: Motion,
    pub scene: Scene,
}

/// A song's look: the same song always gets the same one, on every PC and every start.
pub fn style(title: &str, artist: &str) -> Style {
    let mut h = format!("{}\u{1f}{}", title.trim().to_lowercase(), artist.trim().to_lowercase()).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    // (Mixed, so a title one letter apart is another look altogether.)
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    let pick = |shift: u32, n: usize| ((h >> shift) % n as u64) as usize;
    let (accent, deep) = PALETTES[pick(0, PALETTES.len())];
    let motion = MOTIONS[pick(24, MOTIONS.len())];
    Style {
        theme: Theme { accent, deep, ink: [0xF5, 0xF5, 0xF7], void: [0, 0, 0], alert: [0xFF, 0x45, 0x3A] },
        face: motion.faces()[pick(12, motion.faces().len())],
        motion,
        scene: SCENES[pick(36, SCENES.len())],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_lyrics_are_asked_for_in_his_words() {
        for said in [
            "Party lyrics.", "start party lyrics", "Jay, show the party lyrics", "party lyrics mode on", "turn on party lyrics", "starte den Party Songtext", "zeig mir die Party-Lyrics",
            // (Sir's own words, 2026-12-15, and their kin.)
            "activate party lyrics mode", "Jay activate party lyrics mode.", "Activate party lyrics", "enable the party lyrics", "turn the party lyrics on", "switch party lyrics mode on", "aktiviere den Party-Songtext-Modus", "schalte die Party-Songtexte ein",
        ] {
            assert_eq!(command(said), Some(json!({ "action": "start" })), "{said}");
        }
        for said in [
            "stop the party lyrics", "Party lyrics off.", "close party lyrics", "end party lyrics mode", "beende den party songtext", "party songtext aus",
            "deactivate party lyrics mode", "Jay, disable the party lyrics", "turn the party lyrics off", "turn off party lyrics mode", "deaktiviere die Party-Songtexte", "mach die Party-Lyrics aus", "schalte die Party-Songtexte aus",
        ] {
            assert_eq!(command(said), Some(json!({ "action": "stop" })), "{said}");
        }
        for (said, list) in [
            ("Show party lyrics, if no music is playing play JaysRock", "JaysRock"),
            ("party lyrics and if nothing is playing play my Party Hits playlist", "Party Hits"),
            ("start party lyrics, when no music plays, then play Summer 2026.", "Summer 2026"),
            ("Party Lyrics, wenn keine Musik läuft spiel meine Partyhits", "Partyhits"),
        ] {
            assert_eq!(command(said), Some(json!({ "action": "start", "playlist": list })), "{said}");
        }
        for said in ["show the lyrics", "party mode", "party time", "play party music", "what are the lyrics of this party song", "lyrics on"] {
            assert_eq!(command(said), None, "{said}");
        }
    }

    /// What he says reaches them on the fast path, before the music takes "play …" for a song.
    #[test]
    fn his_orders_reach_the_party_lyrics() {
        for (said, action) in [
            ("show party lyrics", "start"), ("Stop the party lyrics.", "stop"), ("Show party lyrics, if no music is playing play JaysRock", "start"), ("turn on party lyrics", "start"), ("party lyrics off", "stop"),
            // (On 3.23.1 "activate party lyrics" took the protocol "party mode", by its likeness.)
            ("Jay activate party lyrics mode.", "start"), ("activate party lyrics", "start"), ("Jay, deactivate party lyrics mode", "stop"), ("turn the party lyrics off", "stop"),
        ] {
            let (tool, args) = crate::phrasings::route(&crate::wake::canon(said)).unwrap_or_default();
            assert_eq!((tool.as_str(), args["action"].as_str()), (TOOL, Some(action)), "{said}: {args}");
        }
        for said in ["Move the party lyrics to my 3rd monitor", "move it to my third monitor", "move the lyrics to monitor 3"] {
            let (tool, args) = crate::phrasings::route(said).unwrap_or_default();
            assert_eq!(tool, "move_window_to_monitor", "{said}: {args}");
            assert!(args.to_string().contains('3'), "{said}: {args}");
        }
    }

    /// The protocol window shows the step in words; changed there, it is read back as the same call.
    #[test]
    fn the_step_reads_back_as_it_is_shown() {
        for args in [json!({ "action": "start", "playlist": "JaysRock" }), json!({ "action": "start" }), json!({ "action": "stop" })] {
            assert_eq!(command(&words(&args)), Some(args.clone()), "{}", words(&args));
        }
        let steps = [Step { tool: "open_application".into(), args: json!({"app_name": "spotify"}) }, Step { tool: ORDER.into(), args: json!({"order": "show party lyrics, if no music is playing play Party Hits"}) }];
        assert_eq!(playlist_in(&steps).as_deref(), Some("Party Hits"));
        assert_eq!(playlist_in(&[Step { tool: TOOL.into(), args: json!({"action": "start", "playlist": "JaysRock"}) }]).as_deref(), Some("JaysRock"));
        assert_eq!(playlist_in(&steps[..1]), None);
        assert!(named("the party lyrics") && named("Lyrics") && !named("the console"));
    }

    #[test]
    fn the_words_follow_the_song_to_the_moment() {
        let lines: Vec<(f32, String)> = [(10.0, "One two three"), (14.0, "Four"), (30.0, "Five six")].iter().map(|(t, l)| (*t, l.to_string())).collect();
        assert_eq!(moment(&lines, 2.0), Moment::Before { next: 0, wait: 8.0 }, "before the singing");
        assert!(matches!(moment(&lines, 9.8), Moment::Line { index: 0, since, length } if (since + 0.2).abs() < 1e-4 && (length - 3.4).abs() < 1e-4), "a moment early");
        assert!(matches!(moment(&lines, 9.6), Moment::Before { next: 0, .. }), "but not long before");
        assert!(matches!(moment(&lines, 12.0), Moment::Line { index: 0, since, .. } if (since - 2.0).abs() < 1e-4));
        assert!(matches!(moment(&lines, 14.5), Moment::Line { index: 1, length, .. } if (length - 6.0).abs() < 1e-4), "a long line is sung over six seconds at most");
        assert!(matches!(moment(&lines, 25.0), Moment::Before { next: 2, wait } if (wait - 5.0).abs() < 1e-4), "a break: the next line counts down");
        assert!(matches!(moment(&lines, 31.0), Moment::Line { index: 2, .. }));
        assert_eq!(moment(&lines, 45.0), Moment::Done);
        assert_eq!(moment(&[], 3.0), Moment::Done);
        let words = words_of("Hey  you there");
        assert_eq!(words.iter().map(|(w, _)| *w).collect::<Vec<_>>(), ["Hey", "you", "there"]);
        assert!(words[0].1 == 0.0 && (words[1].1 - 3.0 / 11.0).abs() < 1e-5 && words[2].1 > words[1].1);
    }

    /// Every song its own look; one song always the same.
    #[test]
    fn every_song_looks_different() {
        let songs: Vec<Style> = (0..400).map(|i| style(&format!("Song {i}"), "Max Mustermann")).collect();
        assert_eq!(style("Song 1", "Max Mustermann"), songs[1]);
        assert_eq!(style("  song 1 ", "MAX MUSTERMANN"), songs[1], "as players spell it");
        let distinct = |f: &dyn Fn(&Style) -> String| songs.iter().map(f).collect::<std::collections::HashSet<_>>().len();
        assert!(distinct(&|s| format!("{:?}", s.theme.accent)) >= 10 && distinct(&|s| format!("{:?}", s.motion)) == MOTIONS.len() && distinct(&|s| format!("{:?}", s.scene)) == 6);
        // (A look speaks only in its own faces, and each of them comes up; every party face is a look's.)
        assert!(songs.iter().all(|s| s.motion.faces().contains(&s.face)));
        let faces: std::collections::HashSet<String> = MOTIONS.iter().flat_map(|m| m.faces()).map(|f| format!("{f:?}")).collect();
        assert!(distinct(&|s| format!("{:?}", s.face)) == faces.len() && faces.len() == crate::holo::PARTY.len() + 1, "{faces:?}");
        assert!(songs.windows(2).all(|w| w[0] != w[1]), "neighbouring titles look different");
        // (The sung words in each song's colour read on black.)
        for (accent, _) in PALETTES {
            let c = eframe::egui::Color32::from_rgb(accent[0], accent[1], accent[2]);
            assert!(crate::holo::contrast(c, eframe::egui::Color32::BLACK) >= 4.5, "{accent:?}");
        }
    }
}
