//! How many of the ways Sir might say an order are understood without the language model.
//!
//! The corpus (`tests/fixtures/phrasings_*.json`) was written by writers who had not seen the
//! parsers: for every order, the same thing said fourteen ways (English and German, polite,
//! terse, as a wish, as a question, with other verbs and nouns). Nine of each are for working
//! on ("dev"), five are held back ("heldout") and only counted. `not_commands` are sentences
//! that mention the same things and are no orders.
//!
//! An order counts as understood when the sentence takes the road of the wording it was written
//! for (`CANON`, or one of the other wordings of the same order in `ALSO`): the same tool with
//! the same arguments, by the fast path as the brain asks it (`route`). The same pass is made
//! with the ways silenced (`ways::silence`), which is the fast path as it was before them.

use crate::brain::Fast;
use crate::intents::Intent;
use serde_json::{json, Value};

const CORPORA: [&str; 4] = [
    include_str!("../tests/fixtures/phrasings_a.json"),
    include_str!("../tests/fixtures/phrasings_b.json"),
    include_str!("../tests/fixtures/phrasings_c.json"),
    include_str!("../tests/fixtures/phrasings_d.json"),
];

/// Each order by its id, said the one way it was written for.
const CANON: &[(&str, &str)] = &[
    ("print.guide", "Open my 3D print desk"),
    ("print.fit", "Will 100 by 60 by 30 mm fit on my printer?"),
    ("esp.wire", "Show the ESP32 wiring for a DHT22 and an OLED"),
    ("loan.out", "I lent Max my charger"),
    ("loan.in", "What do I need to return?"),
    ("prices.compare", "Compare prices 500 g for 2 or 1 kg for 3"),
    ("finish.together", "Finish together at 19:00, rice 20 minutes and soup 35 minutes"),
    // --- the kit, part one
    ("dictation.start", "start dictating"),
    ("dictation.stop", "stop dictating"),
    ("snippet.save_clipboard", "save my clipboard as snippet address"),
    ("snippet.type", "type my address"),
    ("snippet.list", "list my snippets"),
    ("snippet.delete", "delete the snippet address"),
    ("keys.next_tab", "next tab"),
    ("keys.previous_tab", "previous tab"),
    ("keys.new_tab", "new tab"),
    ("keys.reopen_tab", "reopen the closed tab"),
    ("keys.scroll_down", "scroll down"),
    ("keys.scroll_up", "scroll up"),
    ("keys.top", "go to the top"),
    ("keys.bottom", "go to the bottom"),
    ("keys.page_back", "page back"),
    ("keys.page_forward", "page forward"),
    ("keys.reload", "reload the page"),
    ("keys.select_all", "select all"),
    ("keys.paste", "paste it"),
    ("keys.enter", "press enter"),
    ("keys.find", "search the page for photosynthesis"),
    ("note.add", "note: buy milk on Friday"),
    ("note.show", "show my notes"),
    ("note.search", "what did I note about the test"),
    ("note.delete_last", "delete the last note"),
    ("sleep.set", "sleep timer 20 minutes"),
    ("sleep.cancel", "cancel the sleep timer"),
    ("sleep.status", "how long is left on the sleep timer"),
    ("rule.add_start", "whenever discord starts, mute the music"),
    ("rule.list", "list my rules"),
    ("rule.delete", "delete rule 2"),
    ("bright.set", "brightness 40 percent"),
    ("bright.up", "make the screens brighter"),
    ("bright.down", "make the screens darker"),
    ("bright.status", "how bright are my monitors"),
    ("layout.restore", "restore the study layout"),
    ("layout.list", "list my layouts"),
    ("layout.delete", "delete the study layout"),
    ("dashboard.on", "portrait dashboard"),
    ("dashboard.off", "portrait dashboard off"),
    ("read.selection", "read this to me"),
    ("read.clipboard", "read my clipboard"),
    // --- the kit, part two
    ("read.on", "read on"),
    ("read.stop", "stop reading"),
    ("coach.start", "practise my pronunciation"),
    ("coach.stop", "stop the coach"),
    ("hearing.show", "show the hearing log"),
    ("hearing.last", "what did you just hear"),
    ("guest.learn", "this is my friend Tom, remember his voice"),
    ("guest.music_only", "Tom may only control the music"),
    ("guest.everything", "Tom may do everything"),
    ("guest.forget", "forget Tom's voice"),
    ("guest.list", "who do you know"),
    ("guest.who", "who is speaking"),
    ("recap", "what did I do today"),
    ("doctor", "why is my internet so slow"),
    ("privacy.show", "privacy board"),
    ("privacy.clips_off", "stop keeping my voice clips"),
    ("privacy.clips_on", "keep my voice clips again"),
    ("changes.show", "show the changes"),
    ("changes.explain", "explain the sleep timer"),
    ("backup.now", "back up your memory"),
    ("backup.status", "when was the last backup"),
    ("subs.top", "subtitles to the top"),
    ("subs.monitor", "put the subtitles on monitor 2"),
    ("subs.follow", "subtitles follow my window"),
    ("subs.where", "where are the subtitles"),
    ("places.forget", "forget where the windows were"),
    ("notifications.clear", "clear my notifications"),
    ("selection.explain", "explain this"),
    ("selection.translate", "translate this into german"),
    ("selection.summarise", "summarise this"),
    ("guestmode.on", "guest mode"),
    ("guestmode.off", "guest mode off"),
    ("lock.on", "only obey me"),
    ("lock.off", "listen to everyone"),
    ("voice.learn", "learn my voice"),
    ("night.on", "night mode"),
    ("night.off", "night mode off"),
    ("background.on", "live desktop on"),
    ("background.off", "live desktop off"),
    ("missed", "what did I miss"),
    ("bright.side", "dim the side monitors"),
    // --- the older everyday orders
    ("app.open", "open Spotify"),
    ("app.close", "close Spotify"),
    ("app.switch", "switch to Spotify"),
    ("vol.up", "volume up"),
    ("vol.down", "volume down"),
    ("vol.set", "set the volume to 30 percent"),
    ("vol.mute", "mute"),
    ("music.pause", "pause the music"),
    ("music.resume", "resume the music"),
    ("music.next", "next song"),
    ("music.previous", "previous song"),
    ("music.what", "what's playing"),
    ("time", "what time is it"),
    ("win.minimize_all", "minimize everything"),
    ("win.snap_left", "snap Chrome to the left"),
    ("view.stats", "open my system stats"),
    ("view.settings", "open settings"),
    ("view.mixer", "open the mixer"),
    ("view.console", "open the text console"),
    ("theme", "change the theme to Arc Cyan"),
    ("protocol.run", "engage the study protocol"),
    ("system.status", "system status"),
    ("features", "list your features"),
    ("windows.close", "close the windows you opened"),
    ("hud.calm", "calm mode"),
    ("hud.mini", "mini mode"),
    ("subs.on", "subtitles on"),
    ("lyrics.on", "show the lyrics"),
    ("image", "show me a picture of the Eiffel Tower"),
    ("undo", "undo that"),
    ("timer.set", "set a timer for 10 minutes"),
    ("calendar", "show me my calendar"),
    ("earth.show", "show me the earth"),
    ("zoom.out", "zoom out"),
    ("mic.stop", "stop listening"),
    ("habit.log_workout", "log that i worked out"),
    ("habit.log_water", "i drank water"),
    ("habit.check_workout", "did i work out today"),
    ("habit.streaks", "show my streaks"),
    ("habit.streak_reading", "how long is my reading streak"),
    ("dayplan.plan", "plan my day"),
    ("dayplan.accept", "accept the plan"),
    ("readlater.save", "save this page for later"),
    ("readlater.list", "what did i save"),
    ("readlater.clear", "clear my reading list"),
    ("reminder.recurring_list", "what are my recurring reminders"),
    ("reminder.repeat_weekday", "every weekday at 7 remind me to take my vitamins"),
    ("pc.shutdown", "shut down my PC"),
    ("news.country", "give me the most important news from germany"),
    ("news.country_de", "die wichtigsten nachrichten aus deutschland"),
    // --- J.A.I.OS: the system's own orders (`os_orders`)
    ("system.install", "install firefox"),
    ("system.remove", "uninstall vlc"),
    ("system.update", "update the system"),
    ("system.check", "are there system updates"),
    ("system.undo_update", "undo the last update"),
    ("system.snapshots", "show the snapshots"),
    ("system.secure_boot", "finish secure boot"),
    ("jaios.room", "make room for J.A.I.OS"),
    ("jaios.stick", "make a J.A.I.OS stick"),
    ("jaios.ready", "is my PC ready for J.A.I.OS"),
    // --- the quick helpers (`kit_quick`)
    ("quick.coin", "flip a coin"),
    ("quick.dice", "roll a d20"),
    ("quick.pick", "pick a number between 1 and 50"),
    ("quick.choose", "choose between pizza and pasta"),
    ("quick.date", "what day is 100 days from now"),
    ("quick.base", "255 in hex"),
    ("quick.subnet", "subnet for 192.168.1.0/24"),
    ("quick.b64", "base64 encode my clipboard"),
    ("quick.sha", "sha256 of my clipboard"),
    ("quick.upper", "make my clipboard uppercase"),
    ("quick.count", "count the words in my clipboard"),
    ("quick.uuid", "make a uuid"),
    ("quick.password", "make me a strong password"),
    ("quick.split", "split 84 euros between 3 with 10 percent tip"),
    ("quick.golden", "when is golden hour"),
    ("quick.moon", "moon phase tonight"),
    // --- developer orders (`kit_dev`, `feeds`)
    ("dev.standup", "my standup"),
    ("dev.pull", "git pull"),
    ("dev.push", "git push"),
    ("dev.stash", "stash my changes"),
    ("dev.containers", "which containers are running"),
    ("dev.port", "is port 5432 open"),
    ("feed.release", "tell me when ripgrep ships a new release"),
    ("feed.list", "what are you watching"),
    // --- the iPhone app (`phone_link`)
    ("phone.torch", "turn on my phone's flashlight"),
    ("phone.call", "call Max on my phone"),
    ("phone.alarm", "set an alarm for 7 on my phone"),
    ("phone.battery", "how much battery does my phone have"),
    ("phone.ring", "find my phone"),
    ("phone.wifi_off", "turn off wi-fi on my phone"),
    ("phone.volume", "set the volume on my phone to 40"),
    // --- programs from GitHub (`github_install`)
    ("github.screen", "install that on my screen"),
    ("github.name", "install local send from github"),
    ("github.link", "install github.com/localsend/localsend"),
    ("github.copied", "install the link I copied"),
    ("github.status", "how far is the installation"),
    ("github.stop", "stop the installation"),
    ("github.list", "what have you installed from github"),
];

/// Other wordings of an order whose road counts as its own (the same thing by another of the
/// fast path's tools, or by a step where the first wording names none).
const ALSO: &[(&str, &[&str])] = &[
    ("keys.scroll_down", &["scroll down a bit"]),
    ("keys.scroll_up", &["scroll up a bit"]),
    ("bright.side", &["make the side monitors darker"]),
    ("doctor", &["warum ist mein Internet so langsam", "diagnose my internet"]),
    ("missed", &["did I miss anything"]),
    ("calendar", &["open my calendar"]),
    ("music.pause", &["pause the track"]),
    ("vol.up", &["volume up a bit", "Lautstärke hoch", "turn it up", "turn it up a little"]),
    ("vol.down", &["volume down a bit", "Lautstärke runter", "turn it down", "turn it down a little"]),
    ("view.settings", &["open the interface settings"]),
    ("vol.set", &["put the volume at 30 percent"]),
];

/// Orders whose words are free (what a picture is of, what a note is searched for: "zum Test"
/// is "about the test"): the tool and what it is asked to do are what counts.
const FREE: &[&str] = &["image", "note.search", "quick.dice", "quick.pick", "quick.choose", "quick.date", "quick.base", "quick.subnet", "quick.password", "quick.split"];

fn of(intent: &Intent) -> (String, Value) {
    match intent {
        Intent::Tool { name, args } => (name.to_string(), args.clone()),
        Intent::Silent(action) => (action.tool.to_string(), action.args.clone()),
        Intent::Answer(_) => ("(answer)".to_string(), json!({})),
        Intent::Stop => ("(stop)".to_string(), json!({})),
        Intent::Time => ("(time)".to_string(), json!({})),
        Intent::Date => ("(date)".to_string(), json!({})),
    }
}

/// Where a sentence goes without the language model: said another way first, as the brain asks
/// (`Brain::run_turn`), then as it stands. None: it is the language model's.
pub(crate) fn route(text: &str) -> Option<(String, Value)> {
    let road = |found: &Fast| match found {
        Fast::Intent(intent) => of(intent),
        Fast::Route(route) => (route.tool.to_string(), route.args.clone()),
        Fast::Selection(ask) => ("(selection)".to_string(), json!(ask)),
        Fast::Other => match crate::system_power::request(text) {
            // (The PC's power is the brain's double-checked dialogue, with no tool of its own.)
            Some((action, None)) => ("(power)".to_string(), json!({ "action": action.id() })),
            Some((action, Some(later))) => ("(power)".to_string(), json!({ "action": action.id(), "later": later })),
            None => ("(other)".to_string(), json!({})),
        },
    };
    let alone = crate::reasons::order_alone(text);
    let text = alone.as_deref().unwrap_or(text);
    let there = crate::brain::on_a_monitor(text);
    let text = there.as_ref().map_or(text, |(order, _)| order.as_str());
    // (A question only reads, whatever took it for an order: `beyond_the_question`.)
    let asked = |(tool, args): (String, Value)| (tool.starts_with('(') || !crate::intents::beyond_the_question(text, &tool, &args)).then_some((tool, args));
    let instead = || crate::intents::parse(text).and_then(|intent| asked(of(&intent)));
    if let Some((_, found)) = crate::brain::another_way(text) {
        return asked(road(&found)).or_else(instead);
    }
    // (His own pick for unclear words is the brain's last rule: "show me the moon".)
    crate::brain::fast_as_said(text).or_else(|| crate::show_me::pick(text).map(Fast::Intent)).or_else(|| crate::intents::lone_song(text).map(Fast::Intent)).as_ref().map(road).and_then(|found| asked(found).or_else(instead))
}

/// Arguments as they are compared: words in small letters, without punctuation.
fn plain(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(crate::ear::words(s).join(" ")),
        Value::Array(items) => Value::Array(items.iter().map(plain).collect()),
        // (When a timer was started is no part of the order.)
        Value::Object(map) => Value::Object(map.iter().filter(|(k, _)| !matches!(k.as_str(), "started_at_ms" | "elapsed_ms")).map(|(k, v)| (k.clone(), plain(v))).collect()),
        other => other.clone(),
    }
}

fn same(a: &Option<(String, Value)>, b: &Option<(String, Value)>) -> bool {
    match (a, b) {
        (Some((tool_a, args_a)), Some((tool_b, args_b))) => tool_a == tool_b && plain(args_a) == plain(args_b),
        _ => false,
    }
}

/// How many phrasings there are and how many take the road of their order.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Count {
    pub said: usize,
    pub understood: usize,
}

impl Count {
    pub fn share(&self) -> f32 {
        self.understood as f32 / self.said.max(1) as f32
    }
}

/// What one pass over the collections finds.
#[derive(Debug, Default)]
pub(crate) struct Measured {
    /// Per collection (the kit's first half, its second half, the older everyday orders): the
    /// phrasings worked on, and the ones held back.
    pub parts: Vec<(Count, Count)>,
    /// Every sentence that is no order, and the road it takes all the same (None: the model's).
    pub talk: Vec<(String, Option<(String, Value)>)>,
}

impl Measured {
    pub fn dev(&self) -> Count {
        Count { said: self.parts.iter().map(|(d, _)| d.said).sum(), understood: self.parts.iter().map(|(d, _)| d.understood).sum() }
    }

    pub fn held(&self) -> Count {
        Count { said: self.parts.iter().map(|(_, h)| h.said).sum(), understood: self.parts.iter().map(|(_, h)| h.understood).sum() }
    }
}

/// One pass over the collections. `report`: the phrasings worked on that are not understood
/// are listed there with where they went (the ones held back are only ever counted).
pub(crate) fn measure(mut report: Option<&mut Vec<String>>) -> Measured {
    let canon = |id: &str| CANON.iter().find(|(known, _)| *known == id).map(|(_, say)| *say);
    let mut found = Measured::default();
    for corpus in CORPORA {
        let corpus: Value = serde_json::from_str(corpus).expect("a corpus is valid JSON");
        let (mut dev, mut held) = (Count::default(), Count::default());
        for (split, count) in [("dev", &mut dev), ("heldout", &mut held)] {
            let Some(orders) = corpus[split].as_object() else { continue };
            for (id, ways) in orders {
                let Some(known) = canon(id) else { panic!("the corpus names an order this list does not: {id}") };
                let mut wanted = vec![route(known)];
                wanted.extend(ALSO.iter().filter(|(of, _)| of == id).flat_map(|(_, more)| more.iter()).map(|say| route(say)));
                if wanted[0].is_none() && split == "dev" {
                    if let Some(report) = report.as_mut() {
                        report.push(format!("!! {id}: the wording it was written for, '{known}', is not understood itself"));
                    }
                }
                let free = FREE.contains(&id.as_str());
                let mut missed: Vec<String> = Vec::new();
                for way in ways.as_array().into_iter().flatten().filter_map(Value::as_str) {
                    count.said += 1;
                    let got = route(way);
                    let understood = wanted.iter().any(|w| same(&got, w) || (free && matches!((&got, w), (Some((a, did)), Some((b, asked))) if a == b && did.get("action") == asked.get("action"))));
                    if understood {
                        count.understood += 1;
                    } else {
                        // (With the wordings it was taken for, where none of them was read.)
                        let tried = crate::ways::wordings(&crate::intents::normalize_phrase(way), way);
                        missed.push(format!("{way}  ->  {}{}", got.map_or_else(|| "the model".to_string(), |(tool, args)| format!("{tool} {args}")), if tried.is_empty() { String::new() } else { format!("   [as: {}]", tried.join(" | ")) }));
                    }
                }
                if split == "dev" && !missed.is_empty() {
                    if let Some(report) = report.as_mut() {
                        report.push(format!("-- {id} ({} of {} missed; wanted {})", missed.len(), ways.as_array().map_or(0, Vec::len), wanted[0].as_ref().map_or_else(|| "nothing".to_string(), |(tool, args)| format!("{tool} {args}"))));
                        report.extend(missed.iter().map(|line| format!("     {line}")));
                    }
                }
            }
        }
        found.parts.push((dev, held));
        for sentence in corpus["not_commands"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            found.talk.push((sentence.to_string(), route(sentence)));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The share of the phrasings that must be understood without the language model: the ones
    /// worked on, and the ones held back. (Raise them when they rise; never lower them to make
    /// a change pass.)
    const DEV_AT_LEAST: f32 = 0.95;
    const HELD_AT_LEAST: f32 = 0.60;
    /// How many of the sentences that are no orders the ways may newly take for one.
    const TALK_AT_MOST: usize = 4;

    #[test]
    fn the_ways_sir_might_say_an_order_are_understood() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        crate::hud_dock::begin_frame();
        crate::hud_dock::begin_frame();
        // (What the fast path knows by name: a desk layout of his and a snippet.)
        let _ = crate::kit::put("layout", "study", &json!({ "name": "study" }));
        let _ = crate::kit::put("snippet", "address", &json!({ "text": "12 Example Road" }));
        crate::ways::assume_running(true);
        // The fast path as it was (nothing said another way), then as it is.
        crate::ways::silence(true);
        let before = measure(None);
        crate::ways::silence(false);
        let mut report: Vec<String> = Vec::new();
        let started = std::time::Instant::now();
        let now = measure(Some(&mut report));
        let took = started.elapsed();
        crate::ways::assume_running(false);
        crate::kit::remove("layout", "study");
        crate::kit::remove("snippet", "address");
        let mut summary: Vec<String> = Vec::new();
        for (name, ((dev_before, held_before), (dev, held))) in ["the kit, first half", "the kit, second half", "older everyday orders"].iter().zip(before.parts.iter().zip(&now.parts)) {
            summary.push(format!(
                "{name}: worked on {} -> {} of {} ({:.1} % -> {:.1} %), held back {} -> {} of {} ({:.1} % -> {:.1} %)",
                dev_before.understood, dev.understood, dev.said, dev_before.share() * 100.0, dev.share() * 100.0, held_before.understood, held.understood, held.said, held_before.share() * 100.0, held.share() * 100.0
            ));
        }
        let (dev, held) = (now.dev(), now.held());
        // Sentences that are no orders: what the ways newly take for one. (Every second one is
        // worked on and listed; the others are only counted.)
        let newly: Vec<usize> = (0..now.talk.len()).filter(|&at| !same_road(&before.talk[at].1, &now.talk[at].1)).collect();
        for &at in newly.iter().filter(|at| *at % 2 == 0) {
            let (sentence, road) = &now.talk[at];
            report.push(format!("?? no order, and newly taken for one: '{sentence}' -> {}", road.as_ref().map_or_else(|| "the model".to_string(), |(tool, args)| format!("{tool} {args}"))));
        }
        let taken_before = before.talk.iter().filter(|(_, road)| road.is_some()).count();
        summary.push(format!(
            "phrasings understood without the model: worked on {} -> {} of {} ({:.1} % -> {:.1} %), held back {} -> {} of {} ({:.1} % -> {:.1} %)",
            before.dev().understood, dev.understood, dev.said, before.dev().share() * 100.0, dev.share() * 100.0, before.held().understood, held.understood, held.said, before.held().share() * 100.0, held.share() * 100.0
        ));
        summary.push(format!(
            "of {} sentences that are no orders, {taken_before} were taken for one before; the ways newly take {} ({} of them among the ones only counted)",
            now.talk.len(),
            newly.len(),
            newly.iter().filter(|at| *at % 2 == 1).count()
        ));
        summary.push(format!("one pass over {} sentences took {} ms", dev.said + held.said + now.talk.len(), took.as_millis()));
        for line in &summary {
            eprintln!("{line}");
        }
        if let Ok(path) = std::env::var("JAI_PHRASINGS") {
            report.extend(summary);
            let _ = std::fs::write(path, report.join("\n"));
        }
        assert!(dev.share() >= DEV_AT_LEAST, "worked on: {:.3}", dev.share());
        assert!(held.share() >= HELD_AT_LEAST, "held back: {:.3}", held.share());
        assert!(newly.len() <= TALK_AT_MOST, "sentences that are no orders, newly taken for one: {}", newly.len());
    }

    /// Sir's words of 2026-11-16: "please shut off my PC" was reworded to "close off my pc" and
    /// closed an app of that name; "power down by PC" ("by" heard for "my") reached the model.
    #[test]
    fn pc_power_orders_reach_the_power_dialogue() {
        let power = Some(("(power)".to_string(), json!({ "action": "shutdown" })));
        for said in [
            "please shut off my PC",
            "JAI, please shut off my PC",
            "please power down by PC",
            "shut down my PC",
            "shut off my computer",
            "power off my PC",
            "power down my PC",
            "turn off my PC",
            "fahr den PC runter",
            "schalte den PC aus",
        ] {
            assert_eq!(route(said), power, "{said}");
        }
        // Apps are still closed, "shut off" one too.
        for (said, app) in [("close Spotify", "spotify"), ("shut Discord", "discord"), ("shut off Spotify", "spotify")] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), plain(&args["app_name"])), ("close_application", json!(app)), "{said}");
        }
    }

    /// Sir's orders of the night of 2026-12-02, each on the road it takes without the model:
    /// "Mute" is all the sound, his house is his home, his console moves to another monitor.
    #[test]
    fn mute_his_house_and_his_console_take_their_roads() {
        let _dock = crate::hud_dock::test_lock();
        for said in ["Mute", "mute all audio", "Mute everything", "stumm", "Alles stumm"] {
            assert_eq!(route(said), Some(("control_audio_mixer".to_string(), json!({ "action": "mute_master" }))), "{said}");
        }
        assert_eq!(route("Unmute everything"), Some(("control_audio_mixer".to_string(), json!({ "action": "unmute_master" }))));
        for said in ["Show me my house", "JAI, show me my house", "Zeig mir mein Zuhause"] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), args["view"].as_str(), args["place"].as_str()), ("open_jai_view", Some("earth"), Some("home")), "{said}");
        }
        let (tool, args) = route("Show me my school").expect("the Earth's");
        assert_eq!((tool.as_str(), args["place"].as_str()), ("open_jai_view", Some("my school")));
        for (said, from, to) in [("How far is Paris?", None, "Paris"), ("JAI, how far is it from Berlin to Tokyo?", Some("Berlin"), "Tokyo"), ("Wie weit ist Rom entfernt?", None, "Rom")] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), args["action"].as_str(), args["from"].as_str(), args["to"].as_str()), ("open_jai_view", Some("show_distance"), from, Some(to)), "{said}");
        }
        // (By road, from where he is: the location engine's, not the globe's.)
        assert!(route("How far is it to Freiburg?").is_none_or(|(_, args)| args["action"] != "show_distance"));
        let (tool, args) = route("What time is it in Tokyo?").expect("the Earth's");
        assert_eq!((tool.as_str(), args["action"].as_str(), args["place"].as_str()), ("open_jai_view", Some("show_time"), Some("Tokyo")));
        assert!(route("What time is it in ten minutes?").is_none_or(|(_, args)| args["action"] != "show_time"));
        for said in ["When does the sun set?", "JAI, wann geht morgen die Sonne auf?"] {
            assert_eq!(route(said).map(|(tool, _)| tool).as_deref(), Some("(answer)"), "{said}: worked out, not the model's guess");
        }
        // His saved places and routes flown (2026-12-03): "remember this place" with the Earth up.
        for said in ["Show me my places", "Zeig mir meine Orte"] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), args["action"].as_str()), ("open_jai_view", Some("show_places")), "{said}");
        }
        for (said, action, from, to) in [
            ("Fly me from Berlin to Tokyo", "fly_route", Some("Berlin"), "Tokyo"),
            ("JAI, flieg von Berlin nach Rom", "fly_route", Some("Berlin"), "Rom"),
            ("How long is the flight to Tokyo?", "show_distance", None, "Tokyo"),
        ] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), args["action"].as_str(), args["from"].as_str(), args["to"].as_str()), ("open_jai_view", Some(action), from, Some(to)), "{said}");
        }
        {
            let _earth = crate::earth::test_lock();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
            rt.block_on(crate::earth::run(&json!({ "view": "earth", "action": "show" }))).expect("the Earth opens");
            for (said, action) in [("Remember this place as the cabin", "save_place"), ("Merk dir diesen Ort als Hütte", "save_place"), ("Forget the place cabin", "forget_place")] {
                let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
                assert_eq!((tool.as_str(), args["action"].as_str()), ("open_jai_view", Some(action)), "{said}: {args}");
            }
            crate::earth::close();
        }
        crate::own_windows::pretend(&["Text console \u{2014} J.A.I."]);
        for said in ["Can you move the console to another monitor?", "JAI, can you move the console to my second monitor?"] {
            let (tool, args) = route(said).unwrap_or_else(|| panic!("{said}: the model"));
            assert_eq!((tool.as_str(), args["action"].as_str()), ("arrange_jai_window", Some("to_monitor")), "{said}: {args}");
        }
        crate::own_windows::pretend(&[]);
    }

    /// Desktop settings by word and the workshop (2026-12-08) through the whole fast path, and
    /// the orders beside them on their own roads.
    #[test]
    fn desktop_settings_and_the_workshop_take_their_roads() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| route(said).unwrap_or_else(|| panic!("{said}: the model"));
        let mut settings = vec![("make my taskbar hide itself", "taskbar.hiding", "set"), ("JAI, make my terminal font 14", "terminal.font_size", "set"), ("is my taskbar hiding itself?", "taskbar.hiding", "get")];
        if cfg!(target_os = "linux") {
            settings.extend([("move my taskbar to the top", "taskbar.position", "set"), ("turn on night light", "night_light", "set"), ("Nachtlicht an", "night_light", "set"), ("is night light on?", "night_light", "get")]);
        }
        for (said, id, action) in settings {
            let (tool, args) = road(said);
            assert_eq!((tool.as_str(), args["id"].as_str(), args["action"].as_str()), ("pc_setting", Some(id), Some(action)), "{said}: {args}");
        }
        for (said, action) in [("code me a pomodoro timer app in Rust", "start"), ("fix the failing test in my project", "start"), ("programmier mir ein Spiel", "start"), ("plan only: a todo app in Rust", "start"), ("open the workshop", "open")] {
            let (tool, args) = road(said);
            assert_eq!((tool.as_str(), args["action"].as_str()), ("workshop", Some(action)), "{said}: {args}");
        }
        for said in ["open the terminal", "change the theme to mono", "dark mode on", "create a new rust project called Forge", "make the text bigger", "what time is it"] {
            assert!(route(said).is_none_or(|(tool, _)| tool != "pc_setting" && tool != "workshop"), "{said}");
        }
    }

    #[test]
    fn serial_monitor_orders_reach_the_workbench() {
        let _dock = crate::hud_dock::test_lock();
        for (text, action) in [
            ("Open the ESP32 serial monitor", "monitor"),
            ("Show the serial output from my E S P 32", "monitor"),
            ("Show my ESP32 sensor readings", "monitor"),
            ("Öffne den seriellen Monitor für den ESP32", "monitor"),
            ("Close the ESP32 serial monitor", "disconnect"),
        ] {
            let (name, args) = route(text).unwrap_or_else(|| panic!("{text} went to the model"));
            assert_eq!((name.as_str(), args["action"].as_str()), (crate::esp32::TOOL, Some(action)), "{text}: {args}");
        }
    }

    #[test]
    fn maker_and_everyday_orders_reach_their_tools() {
        let _dock=crate::hud_dock::test_lock();
        let mut errors=Vec::new();
        for (text,tool,action) in [
            ("Open my 3D print desk",crate::printing::TOOL,"guide"),
            ("Check my latest STL",crate::printing::TOOL,"stl"),
            ("Check my latest G-code",crate::printing::TOOL,"gcode"),
            ("Will 200 by 40 by 60 mm fit on my printer?",crate::printing::TOOL,"fit"),
            ("Check this model for printing",crate::printing::TOOL,"model"),
            ("Make a 100 by 60 by 30 mm parts tray",crate::printing::TOOL,"tray"),
            ("Will a hundred by sixty by thirty millimeters fit on my printer?",crate::printing::TOOL,"fit"),
            ("My PLA spool has 350 grams left at 20 euros per kilo",crate::printing::TOOL,"set_spool"),
            ("My PLACF spool has 50 grams left",crate::printing::TOOL,"set_spool"),
            ("I used 4 grams of P L A C F",crate::printing::TOOL,"used"),
            ("How much will 45 grams of PLA cost?",crate::printing::TOOL,"quote"),
            ("My first layer is not sticking",crate::printing::TOOL,"adhesion"),
            ("Open my ESP32 workbench",crate::esp32::TOOL,"open"),
            ("Select ESP32 board c3",crate::esp32::TOOL,"select"),
            ("Detect my ESP32",crate::esp32::TOOL,"scan"),
            ("How do I wire a DHT22 and an OLED to my ESP32?",crate::esp32::TOOL,"wire"),
            ("Write an ESP 32 program for a button and an LED",crate::esp32::TOOL,"save"),
            ("Add ESP32 module Button",crate::esp32::TOOL,"add"),
            ("Compile my ESP32 sketch",crate::esp32::TOOL,"build"),
            ("Prepare the upload to my ESP32",crate::esp32::TOOL,"upload"),
            ("Call me",crate::telephone::TOOL,"call_me"),
            ("Call me back and tell me that the pizza is done",crate::telephone::TOOL,"call_me"),
            ("Call me when my alarm goes off",crate::telephone::TOOL,"alarms"),
            ("Call Max and tell him I'm late",crate::telephone::TOOL,"call"),
            ("Ruf Max an und sag ihm, dass ich später komme",crate::telephone::TOOL,"call"),
            ("Is your phone connected?",crate::telephone::TOOL,"status"),
            ("Talk from the TV",crate::tv::TOOL,"talk"),
            ("Rede über den Fernseher",crate::tv::TOOL,"talk"),
            ("Turn the TV off",crate::tv::TOOL,"off"),
            ("Turn the TV down a bit",crate::tv::TOOL,"volume"),
            ("Open YouTube on the TV",crate::tv::TOOL,"open"),
            ("Show my screen on the TV",crate::tv::TOOL,"show"),
            ("Play my music on the TV",crate::tv::TOOL,"show"),
            ("Zeig meine Urlaubsfotos auf dem Fernseher",crate::tv::TOOL,"show"),
            ("Count down to New Year on the TV",crate::tv::TOOL,"show"),
            ("Put happy birthday on the TV",crate::tv::TOOL,"show"),
            ("Play Thunderstruck on the TV",crate::tv::TOOL,"watch"),
            ("Spiel Thunderstruck auf dem Fernseher",crate::tv::TOOL,"watch"),
            ("Say on the TV that dinner is ready",crate::tv::TOOL,"say"),
            ("Is my TV on?",crate::tv::TOOL,"status"),
            ("Let my guests in",crate::party_guests::TOOL,"open"),
            ("Put a clock on the TV",crate::tiles::TOOL,"put"),
            ("Put the weather on my screen",crate::tiles::TOOL,"put"),
            ("Make a widget that shows my next lesson",crate::tiles::TOOL,"put"),
            ("Mach mir ein Widget mit dem Bitcoin Preis",crate::tiles::TOOL,"put"),
            ("Make a widget with my next lesson, the weather and a countdown to the weekend",crate::tiles::TOOL,"put"),
            ("Make me a gaming widget",crate::tiles::TOOL,"put"),
            ("Make the weather widget prettier",crate::tiles::TOOL,"change"),
            ("Add the humidity to the weather widget",crate::tiles::TOOL,"change"),
            ("Mach das Wetter-Widget blau",crate::tiles::TOOL,"change"),
            ("Open the widget studio",crate::tiles::TOOL,"studio"),
            ("Edit the weather widget",crate::tiles::TOOL,"studio"),
            ("What widgets are there?",crate::tiles::TOOL,"list"),
            ("Remove the weather widget from the TV",crate::tiles::TOOL,"remove"),
            ("Let me listen to the music on my phone",crate::phone_sound::TOOL,""),
            ("Send the PC's sound to my phone",crate::phone_sound::TOOL,""),
            ("Stop the sound on my phone",crate::phone_sound::TOOL,""),
            ("Show me the Earth on my phone",crate::phone_windows::TOOL,""),
            ("Put the disk map on my phone",crate::phone_windows::TOOL,""),
            ("Zeig mir die Erde auf meinem Handy",crate::phone_windows::TOOL,""),
            ("What's the bitcoin price?",crate::prices::TOOL,""),
            ("How's the DAX doing?",crate::prices::TOOL,""),
            ("Wie steht die VW Aktie?",crate::prices::TOOL,""),
            ("Show the party code on the TV",crate::party_guests::TOOL,"open"),
            ("Lass meine Gäste rein",crate::party_guests::TOOL,"open"),
            ("Close the party page",crate::party_guests::TOOL,"close"),
            ("Who wished for this song?",crate::party_guests::TOOL,"whose"),
            ("What did my guests write?",crate::party_guests::TOOL,"list"),
            ("Show the pictures my guests sent",crate::party_guests::TOOL,"pictures"),
            ("Let's do a quiz",crate::party_guests::TOOL,"quiz"),
            ("Lass uns ein Quiz machen",crate::party_guests::TOOL,"quiz"),
            ("Save yourself in my phone",crate::telephone::TOOL,"card"),
            ("Show me the picture of the day","show_image",""),
            ("Bild des Tages","show_image",""),
            ("Red alert",crate::big_words::TOOL,"show"),
            ("Lust auf Schach?",crate::chess::TOOL,"start"),
            ("Set the wallpaper to black","configure_interface",""),
            ("Movie night","file_helper","play_video"),
            ("In ten minutes tell me about black holes",crate::later::TOOL,"set"),
            ("Give me a riddle in ten minutes",crate::later::TOOL,"set"),
            ("Your number is 0123 456789",crate::telephone::TOOL,"card"),
            ("Call Max on WhatsApp",crate::telephone::TOOL,"elsewhere"),
            ("What's your number?",crate::telephone::TOOL,"status"),
            ("Show an alert that says dinner is ready",crate::big_words::TOOL,"show"),
            ("Put happy birthday on the screen",crate::big_words::TOOL,"show"),
            ("Set my wallpaper to a galaxy","configure_interface",""),
            ("Show me a video of a rocket launch",crate::youtube::TOOL,"play"),
            ("Play the newest video in my downloads","file_helper","play_video"),
            ("What reports do I have?","hud_board","reports"),
            ("Rotate the earth to Japan","open_jai_view","show_place"),
            ("Where is Iceland?","open_jai_view","show_place"),
            ("Show me the print",crate::printer_link::TOOL,"status"),
            ("Clear the highlight",crate::room_camera::TOOL,"manual"),
            ("Highlight the mug on my desk",crate::room_camera::TOOL,"locate"),
            ("Bring up your flow diagram of how you work",crate::how_i_work::TOOL,"show"),
            ("Why was that so slow?",crate::how_i_work::TOOL,"time"),
            ("How many calories does a banana have?",crate::foods::TOOL,""),
            ("How much protein is in 200 grams of rice?",crate::foods::TOOL,""),
            ("What are the nutrients in this?",crate::foods::TOOL,""),
            ("Install Blender, then shut down the PC when it's done",crate::github_install::TOOL,"install"),
            ("Install Blender and call me when it's done",crate::github_install::TOOL,"install"),
            ("Send the folder Projects from my desktop to my phone","beam_to_device",""),
            ("Send my last screenshot to my phone","beam_to_device",""),
            ("Do a report about VR headsets","hud_board","research"),
            ("Open up a map of London","hud_board","show_map"),
            ("Throw up a 10 second timer","create_or_update_widget",""),
            ("What's going on in Berlin?",crate::news::TOOL,""),
            ("What's the latest news about VR headsets?",crate::news::TOOL,""),
            ("Open live cameras for Helsinki and Tokyo","show_live_camera","wall"),
            ("How many kilometers is it from Berlin to Tokyo?","open_jai_view","show_distance"),
            ("News from Berlin",crate::news::TOOL,""),
            ("What's in the news about Tesla?",crate::news::TOOL,""),
            ("Take a look at my desk",crate::room_camera::TOOL,"look"),
            ("What do you think is the most expensive thing here?",crate::room_camera::TOOL,"look"),
            ("Stop looking at my desk",crate::room_camera::TOOL,"stop"),
            ("What's the largest folder in my downloads folder?","file_helper","largest_folder"),
            ("Can you tell me how big my downloads folder is?","file_helper","folder_size"),
            ("Show me the 3D printer",crate::printer_link::TOOL,"status"),
            ("Is there any problem with the security?","open_jai_view","check_security"),
            ("Is my PC secure?","open_jai_view","check_security"),
            ("Wake me up with a call at seven","set_smart_morning_alarm",""),
            ("I lent Max my charger",crate::loans::TOOL,"lend"),
            ("Max lent me a camera",crate::loans::TOOL,"borrow"),
            ("Max Mustermann gave it back",crate::loans::TOOL,"return"),
            ("Who has my charger?",crate::loans::TOOL,"list"),
            ("What do I need to return?",crate::loans::TOOL,"list"),
            ("Ich habe mir ein Buch von Max geliehen",crate::loans::TOOL,"borrow"),
            ("Which is cheaper, 750 g for 2.49 or 1 kg for 3.10?",crate::unit_price::TOOL,""),
            ("Which one is cheaper, two for five euros or three for seven euros?",crate::unit_price::TOOL,""),
            ("Does Elden Ring run on Linux?","games","linux"),
            ("Let's play chess",crate::chess::TOOL,"start"),
            ("Mute me in Discord",crate::call_mode::TOOL,""),
            ("Make Max louder in the call", crate::call_mode::TOOL, ""),
            ("I can't hear Max in Discord", crate::call_mode::TOOL, ""),
            ("Wish everyone in the call a happy new year", "discord_call", "say"),
            ("Put Discord in the top right corner", "window_management", "snap_top_right"),
            ("Show me my photos from last summer", "show_image", ""),
            ("Paste the one before", "clipboard_history", "restore"),
            ("Take a screenshot of this window",crate::screenshot::TOOL,""),
            ("Why is my game lagging?",crate::frames::TOOL,""),
            ("Finish together at 19:00, rice 20 minutes and soup 35 minutes",crate::finish_together::TOOL,"plan"),
            ("Set those start reminders",crate::finish_together::TOOL,"accept"),
        ] {
            let got=route(text);
            if !got.as_ref().is_some_and(|(t,a)| t==tool && a["action"].as_str().unwrap_or("")==action) {
                errors.push(format!("{text} => {got:?}"));
            }
        }
        assert!(errors.is_empty(),"{}",errors.join("\n"));
    }

    fn same_road(a: &Option<(String, Value)>, b: &Option<(String, Value)>) -> bool {
        match (a, b) {
            (None, None) => true,
            _ => same(a, b),
        }
    }

}
