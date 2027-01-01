//! What a change of plans means for things currently happening here. Keep this
//! separate from power, Away Mode, alarms, and calculations about tomorrow.
use crate::{audio_mixer, focus_sounds, kit::say, music, party_lyrics, tools::ToolContext};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "respond_to_situation";

pub fn definition() -> Value {
    json!({"type":"function","function":{
        "name":TOOL,
        "description":"React to going to bed, needing quiet, taking a call, stepping out to the toilet or for food, or coming back from a short break, using the current music and party lyrics. Never changes PC power.",
        "parameters":{"type":"object","properties":{
            "action":{"type":"string","enum":["bedtime","quiet","break","step_out","return","discreet","clear"]},
            "keep_audio":{"type":"boolean"}
        },"required":["action"]}
    }})
}

// A present decision, not a quoted phrase, a plan for later or an order for JAI to sleep.
static BED: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:good ?night|gute nacht) )?(?:(?:i think |i guess |looks like |i reckon |i suppose )?(?:(?:its |it is |tis |its about |its finally )?(?:time (?:for (?:me to )?|to )|bed ?time)|",
        r"i (?:really |probably )?(?:need to |have to |should |must |gotta |better |want to )|",
        r"(?:im|i am|ill be|i will be) (?:gonna |about to |ready to |ready for |off to |heading (?:off )?to |going (?:off )?to |trying to )|",
        r"lets |we should )(?:go to (?:bed|sleep)|fall asleep|hit the (?:hay|sack)|call it a night|turn in|bed|sleep)|",
        r"(?:its |it is )?(?:my )?bed ?time|(?:im|i am) (?:turning in|calling it a night)|",
        r"night night|good ?night|(?:es ist |wird |es wird )?(?:langsam )?zeit (?:ins bett zu gehen|schlafen zu gehen|zum schlafen|fürs bett)|",
        r"ich (?:gehe?|muss|will|sollte|werde) (?:jetzt |langsam |so langsam |dann )?(?:ins bett|schlafen)(?: gehen)?|ab ins bett|schlafenszeit|gute nacht)",
        r"(?: now| tonight| for the night| dann| jetzt)?(?: (?:so |and |und |also )?(?:good ?night|gute nacht))?$"
    ))
});
static BREAK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:my |the )?(?:phones? (?:is )?ringing|doorbell(?:s| is)? (?:ringing|going)|doorbell rang)|",
        r"(?:someones|someone is|somebody is|somebodys|theres someone) (?:at the door|knocking|calling me)|",
        r"(?:i (?:need to|have to|gotta|must)|let me|ill) (?:get (?:the phone|the door)|take (?:this call|a call)|answer (?:this call|the phone|the door)|jump (?:on|into) a call|step (?:away|out)|go afk)|",
        r"(?:im|i am) (?:taking (?:a break|this call|a call)|getting a call|on (?:a|the) call|stepping (?:away|out)|going afk|joining a (?:call|meeting)|popping out|grabbing (?:a drink|some water))|",
        r"(?:ill |i will )?be (?:right )?back|back in a (?:bit|minute|sec)|brb|",
        r"(?:es |jemand )?klingelt(?: an der tür)?|(?:mein|das) (?:telefon|handy) klingelt|ich (?:muss (?:ans telefon|an die tür|telefonieren|weg)|bin (?:gleich wieder da|weg)|bekomme einen anruf)|bin gleich wieder da)",
        r"(?: for (?:a (?:sec|second|minute|bit|moment)|a few minutes)| real quick| in a (?:minute|second|bit)| gleich)?$"
    ))
});
/// Up for a moment: a video waits for him, his music plays on.
static STEP_OUT: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:im|i am) (?:just |quickly )?(?:going|gonna go|heading|off) to (?:the )?(?:toilet|bathroom|restroom|loo|kitchen)|",
        r"i (?:just |really )?(?:need|have|gotta|must)(?: to)? (?:go to )?(?:the (?:toilet|bathroom|restroom|loo)|pee)|",
        r"(?:im|i am) (?:just |quickly )?(?:taking|having) a (?:quick )?(?:shower|bath)|",
        r"(?:im|i am) (?:just |quickly )?(?:going to|gonna)(?: go)? (?:(?:take|have) a (?:quick )?(?:shower|bath)|eat(?: something| lunch| dinner| breakfast)?|(?:get|grab|have|make)(?: me| myself)? (?:something to (?:eat|drink)|some (?:food|water)|a (?:snack|drink)|lunch|dinner|breakfast))|",
        r"ich (?:gehe?|muss)(?: mal| kurz| schnell| jetzt| eben)* (?:aufs klo|auf (?:die )?toilette|ins bad|in die küche|(?:(?:etwas|was) )?essen|(?:duschen|baden|unter die dusche)))",
        r"(?: quickly| real quick| now| for a (?:sec|second|minute|moment))?$"
    ))
});
static QUIET: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:i|we) (?:need|could use|want) (?:a (?:bit|moment) of |some |a little )?(?:peace and )?(?:quiet|silence)|",
        r"i cant (?:hear myself think|hear (?:him|her|them|the call|the other person))|(?:lets |we (?:should|need to) )?(?:keep (?:it|things) (?:down|quiet)|keep the noise down)|",
        r"(?:everyone|everybody|someone|the baby|my (?:parents|family|roommate|brother|sister)|the kids|people) (?:is |are )?(?:already |still |trying to )?(?:asleep|sleeping|sleep)|",
        r"(?:dont|i dont want to|lets not|we shouldnt) wake (?:up )?(?:anyone|everybody|the baby|my parents|the kids|the neighbours|the neighbors)(?: up)?|",
        r"ich brauch(?:e)? (?:etwas |ein bisschen )?ruhe|(?:alle|meine eltern|die kinder) schlafen(?: schon)?|das baby schläft|wir müssen leise sein)$"
    ))
});
static RETURN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:(?:im|i am) back(?: again)?|back now|(?:the |my )?(?:call|meeting|break)(?:s| is) over|(?:we can |lets )?(?:carry on|pick up where we left off)|(?:ich )?bin wieder da|ich bin zurück|weiter gehts|(?:der )?anruf ist vorbei)$",
    )
});

pub fn command(s: &str, original: &str) -> Option<(&'static str, Value)> {
    let s = s.trim_start_matches("jay ").trim_end_matches(" jay");
    if s.len() > 165 {
        return None;
    }
    if matches!(
        s,
        "i have so much to do where do i start"
            | "what should i tackle first today"
            | "help me get my day in order"
            | "how do i fit everything in today"
            | "was soll ich heute zuerst machen"
            | "wie bekomme ich heute alles unter"
    ) {
        return Some((crate::day_plan::TOOL, json!({"action":"plan"})));
    }
    static KEEP: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r" (?:(?:but |and )?(?:(?:leave|keep) (?:the music|it|this|everything) (?:on|playing|running)|(?:dont|do not) (?:(?:stop|pause|turn off|switch off) (?:the music|it|anything|everything)|(?:turn|switch) (?:the music|it|anything|everything) off))|",
            r"with (?:the )?music on|to (?:this|the music|this music)|(?:aber )?(?:und )?(?:lass (?:die musik|das lied|alles) (?:an|weiterlaufen)|(?:mach|schalt)e? (?:die musik nicht|nichts) aus)|mit musik)$"
        ))
    });
    // ("Good night, leave the lights on": the music is all he pauses then, the rest stays as it is.)
    static STAYS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r" (?:(?:but |and )?(?:(?:leave|keep) the (?:lights?|lamps?|tv|telly|television) on|(?:dont|do not) (?:turn|switch) (?:off the (?:lights?|lamps?|tv|telly|television)|the (?:lights?|lamps?|tv|telly|television) off))|",
            r"(?:aber )?(?:und )?lass (?:das licht|die lichter|den fernseher) an)$"
        ))
    });
    let s = STAYS.find(s).map_or(s, |m| &s[..m.start()]);
    let keep = KEEP.find(s).map(|m| &s[..m.start()]);
    let action = if BED.is_match(keep.unwrap_or(s).trim_end_matches(" now")) {
        "bedtime"
    } else if BREAK.is_match(s) {
        "break"
    } else if STEP_OUT.is_match(s) {
        "step_out"
    } else if QUIET.is_match(s) {
        "quiet"
    } else if matches!(s, "im sharing my screen" | "im about to share my screen" | "i have to share my screen" | "ich teile meinen bildschirm")
        && party_lyrics::here()
    {
        "discreet"
    } else {
        return None;
    };
    if uncertain(original) {
        return None;
    }
    let mut args = json!({"action":action});
    if keep.is_some() {
        args["keep_audio"] = json!(true);
    }
    Some((TOOL, args))
}

/// Whether what is to stay on goes on with the words before it: "good night, don't turn anything off".
pub(crate) fn goes_on(last: &str, clause: &str) -> bool {
    let known = |text: &str| command(&crate::intents::normalize_phrase(text), text).is_some();
    known(last) && known(&format!("{last} {clause}"))
}

/// A time attached to a personal update belongs to the speaker. Leave neither a
/// command for the scheduler nor a missing action for the model to invent.
pub fn future_update(text: &str) -> Option<&'static str> {
    let rest = crate::later::clause(text)?.rest;
    let s = crate::intents::normalize_phrase(&rest);
    if !uncertain(text) && !s.contains("mode") && !s.contains("modus") {
        if let Some(away) = crate::away_mode::intent(&s) {
            return match away["action"].as_str()? {
                "on" => Some("Alright."),
                "off" => Some("See you then, Sir."),
                _ => None,
            };
        }
    }
    let (tool, _) = command(&s, text)?;
    (tool == TOOL).then_some(if s.ends_with(" back") { "See you then, Sir." } else { "Alright." })
}

fn uncertain(original: &str) -> bool {
    static UNCERTAIN: LazyLock<Regex> =
        LazyLock::new(|| re(r#"[?"“”„]|\b(?:maybe|perhaps|vielleicht|if|later|tomorrow|yesterday|morgen|gestern|said|says|example|suppose that)\b"#));
    UNCERTAIN.is_match(&original.to_lowercase())
}

/// The ordinary router works from the words of orders it knows. An indirect
/// remark needs the opposite direction too: given the things going on here,
/// which of them could the speaker be asking us to change?
pub fn indirect(text: &str) -> bool {
    static HINT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:i|im|ive|ill|my|we|were|our|your|its|this|that|these|those|here|now|someone|somebody|everybody|",
            r"ich|mir|mich|mein|meine|deine|wir|hier|jetzt|das|diese|jemand|alle|youtube|you tube)\b"
        ))
    });
    static REPORT: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"\b(?:used to|last night|last week|imagine|would happen|what if|said|told|asked|quoted|supposed|früher|letzte nacht|gesagt|angenommen|damals|do not|dont|never|not yet|auf keinen fall|noch nicht|lass das|keep playing|leave it|love|enjoying|beautiful|great job|wunderschön)\b",
        )
    });
    let s = crate::intents::normalize_phrase(text);
    s.len() <= 300
        && s.split_whitespace().count() >= 3
        && HINT.is_match(&s)
        && !uncertain(text)
        && !REPORT.is_match(&s)
        && !crate::intents::only_asks(text)
        && crate::later::clause(text).is_none()
        && (!s.starts_with("wenn ") || s.starts_with("wenn ich doch"))
        && (["i need ", "i want ", "ich brauche ", "ich möchte "].iter().any(|lead| s.starts_with(lead)) || !crate::examples::asks_a_deed(text))
}

#[derive(Default)]
struct Scene {
    party: bool,
    playing: bool,
    back: bool,
    video: bool,
    panels: bool,
    call: bool,
}

pub struct Offer {
    pub tool: &'static str,
    pub args: Value,
    pub question: String,
}

const INFER: &str = r#"Classify the implied practical need in English or German. Return JSON {"choice":"none"} or ONE available choice. Background activity is not a request.
Examples of meaning:
"Love this music", "not now", "don't stop", opinions, purchases, feelings, food or stories -> none
"Our neighbours will complain", "Die Kinder werden davon wach", "Das hört die ganze Straße" -> quiet
"Parcel at the door", "muss kurz weg", "Telefon!", stepping away -> break
"I'm off to dreamland", "my duvet beckons", "Schluss für heute", "Augen zu", "Augen fallen zu" -> bedtime
"Can't understand their speech", "kaum zu verstehen" -> captions
"Missed the last bit", "das ging zu schnell" -> repeat
"Bored of watching this one" -> different
"The words cover my game" -> lyrics
"Your panels are blocking my view", "Die Fenster sind im Weg" -> clear
"Too much on my plate today", "wie schaffe ich das alles" -> plan
"Which subject do I have next", "Unterricht vergessen" -> class
Earlier context only resolves references. If the problem is unrelated or unclear choose none."#;

impl Scene {
    fn choices(&self, text: &str) -> Vec<(&'static str, &'static str, &'static str, Value)> {
        let mut choices = Vec::new();
        let s = text.to_lowercase();
        static PURCHASE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:buying|to buy|shopping for|just bought|got (?:some |a )?new|kaufen|gekauft)\b"));
        if PURCHASE.is_match(&s) {
            return choices;
        }
        static PANELS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:panels?|windows?|boxes|pop[ -]?ups?|fenstern?|tafeln)\b"));
        static WORDS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:lyrics|words|letters|text|songtext\w*|buchstaben|wörter)\b"));
        static BLOCKING: LazyLock<Regex> = LazyLock::new(|| {
            re(r"\b(?:in (?:my|the) way|hid(?:es?|ing)|cover(?:ing|s|ed)?|block\w*|obscur\w*|clutter\w*|too many|can['’]?t see|behind|im weg|verdeckt?|verdecken|versperr\w*|zu viele|vor lauter)\b")
        });
        // An explicitly named obstruction takes precedence over unrelated playback.
        // Apply the same restriction when validating the model's answer.
        let lyrics = ("lyrics", "close just Party Lyrics", TOOL, json!({"action":"discreet"}));
        if BLOCKING.is_match(&s) && (PANELS.is_match(&s) || WORDS.is_match(&s)) {
            if self.party && WORDS.is_match(&s) {
                choices.push(lyrics);
            } else if self.panels && PANELS.is_match(&s) {
                choices.push(("clear", "minimise my unpinned panels", TOOL, json!({"action":"clear"})));
            }
            return choices;
        }
        if self.playing || self.party {
            choices.push(("bedtime", "wind down the music and close any Party Lyrics for sleep", TOOL, json!({"action":"bedtime"})));
        }
        if self.playing {
            choices.push(("break", "pause playback for an interruption", TOOL, json!({"action":"break"})));
            choices.push(("quiet", "quiet the music for less noise or to concentrate", TOOL, json!({"action":"quiet"})));
        }
        if self.back && !self.playing {
            choices.push(("resume", "resume what I paused for your break", TOOL, json!({"action":"return"})));
        }
        if self.party {
            choices.push(lyrics);
        }
        if self.video {
            choices.push(("captions", "turn on YouTube captions", crate::youtube::TOOL, json!({"action":"captions","on":true})));
            choices.push(("repeat", "rewind YouTube ten seconds", crate::youtube::TOOL, json!({"action":"seek","amount":-10})));
            choices.push(("different", "choose a different YouTube video", crate::youtube::TOOL, json!({"action":"another"})));
        } else if crate::youtube::mentioned(text) {
            choices.push(("watch", "choose a YouTube video to watch", crate::youtube::TOOL, json!({"action":"play"})));
        }
        // These are possible needs only when the speaker supplies a subject.
        // "I had a hard day" on its own is conversation, not a calendar request.
        static WORK: LazyLock<Regex> = LazyLock::new(|| {
            re(
                r"\b(?:tasks?|chores|to do|todo|schedule|deadlines?|overwhelmed|workload|prioriti\w+|fit \w+ in|busy|appointments?|organize|organise|where to start|mountain of work|to get done|aufgaben|termine|erledigen|zu tun|wie schaffe|überfordert)\b",
            )
        });
        static SCHOOL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:school|class|subject|lesson|timetable|schule|unterricht|fach|stunde|klassenzimmer)\b"));
        static COMPUTER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:pc|computer|machine|system|laptop|cpu|gpu|lag\w*|rechner|kiste|ruckelt|langsam)\b"));
        static AUDIO: LazyLock<Regex> = LazyLock::new(|| {
            re(r"\b(?:audio|headphones|microphone|mic|speaker\w*|sound|levels|mixer|headset|volume|lautstärke|mikro\w*|kopfhörer|lautsprecher)\b")
        });
        let background = choices.len();
        if WORK.is_match(&s) {
            choices.push(("plan", "put together a plan for today's work", crate::day_plan::TOOL, json!({"action":"plan"})));
        }
        if SCHOOL.is_match(&s) {
            choices.push(("class", "check your next lesson", "next_lesson", json!({})));
        }
        if COMPUTER.is_match(&s) {
            choices.push(("performance", "check the PC's load and performance", "get_system_status", json!({})));
        }
        if AUDIO.is_match(&s) {
            choices.push(("sound", "open the mixer to sort out sound levels", "configure_interface", json!({"mixer_view":true})));
        }
        if choices.len() > background {
            // A specific problem narrows the possible solutions. Keep media options
            // when the user has connected the problem to sound or playback.
            static MEDIA: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:music|video|youtube|play\w*|listen\w*|hear|loud|quiet|musik|hören|laut|leise)\b"));
            if !MEDIA.is_match(&s) {
                let sound = AUDIO.is_match(&s);
                choices.retain(|(key, ..)| matches!(*key, "plan" | "class" | "performance" | "sound") || (sound && *key == "quiet"));
            }
        }
        choices
    }

    fn messages(&self, text: &str, previous: Option<&str>) -> Value {
        let choices = self.choices(text);
        let mut state = Vec::new();
        if self.playing {
            state.push("media playing");
        }
        if self.party {
            state.push("Party Lyrics covering a screen");
        }
        if self.call {
            state.push("on a call");
        }
        if self.video {
            state.push("YouTube in front");
        }
        if choices.iter().any(|(key, ..)| *key == "clear") {
            state.push("assistant panels open");
        }
        if self.back {
            state.push("paused for a break");
        }
        let mut prompt = format!("Background: {}.\nAvailable choices:\nnone: no relevant action\n", state.join(", "));
        for (key, need, _, _) in choices {
            prompt.push_str(&format!("{key}: {need}\n"));
        }
        if let Some(previous) = previous {
            prompt.push_str(&format!("Earlier request: {:?}\n", crate::crash_guard::clip(previous, 100)));
        }
        prompt.push_str(&format!("User: {text:?}\nClosest available meaning:"));
        json!([{"role":"system","content":INFER},{"role":"user","content":prompt}])
    }

    fn offer(&self, text: &str, output: &str) -> Option<Offer> {
        let result: Value = serde_json::from_str(output).ok()?;
        if result.as_object()?.len() != 1 {
            return None;
        }
        let choice = result["choice"].as_str()?;
        let (_, need, tool, args) = self.choices(text).into_iter().find(|(key, ..)| *key == choice)?;
        // Keep the model's distinctions out of the spoken question.
        let need = match choice {
            "quiet" => "quiet things down",
            "break" => "pause that for a moment",
            "bedtime" if self.party && self.playing => "close Party Lyrics and quiet the music",
            "bedtime" if self.party => "close Party Lyrics",
            "bedtime" => "pause the music for the night",
            "resume" => "pick up where we left off",
            _ => need,
        };
        Some(Offer { tool, args, question: format!("Shall I {need}, Sir?") })
    }
}

/// Suggestions only. No desktop text, URL, shell command or model-generated
/// argument goes into a call. A yes runs the normal tool, with its normal guards.
pub async fn suggest(llm: &crate::runtime::LlmRuntime, text: &str, previous: Option<&str>) -> Option<Offer> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return None;
    }
    let playing = crate::music_lyrics::playing()
        || focus_sounds::playing().is_some()
        || tokio::time::timeout(Duration::from_millis(450), music::is_playing()).await.unwrap_or(false);
    let scene = Scene {
        party: party_lyrics::is_on(),
        playing,
        back: has_break() && !crate::away_mode::is_away(),
        video: crate::youtube::in_front(),
        panels: crate::gui::unpinned_panels(false) > 0,
        call: crate::call_mode::active(),
    };
    if scene.choices(text).is_empty() {
        return None;
    }
    let output = llm.ask(scene.messages(text, previous), true, 24, 0.0, Duration::from_secs(5)).await.ok()?;
    scene.offer(text, &output)
}

// A break has one possible continuation. It expires in memory, even across a
// long conversation. The player, item and paused position are checked again.
static PAUSED: Mutex<Option<(Instant, music::NowPlaying)>> = Mutex::new(None);
const RECENT: Duration = Duration::from_secs(60 * 60);

fn has_break() -> bool {
    [&PAUSED, &WALKED_OUT].iter().any(|waits| waits.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(at, _)| at.elapsed() < RECENT))
}

pub fn returning(s: &str) -> bool {
    RETURN.is_match(s) && has_break() && !crate::away_mode::is_away() && !crate::call_mode::active()
}

pub fn same_pause(before: &music::NowPlaying, now: &[music::NowPlaying]) -> bool {
    if !before.playing || before.title.trim().is_empty() || before.app.is_empty() || now.iter().any(|s| s.playing) {
        return false;
    }
    let app = before.app.to_lowercase();
    let mut matching = now.iter().filter(|s| s.app.to_lowercase().contains(&app));
    let Some(after) = matching.next() else { return false };
    matching.next().is_none()
        && before.app == after.app
        && before.title == after.title
        && before.artist == after.artist
        && before.album == after.album
        && before.position.zip(after.position).is_none_or(|(a, b)| (a - b).abs() <= 4.0)
}

/// The video that waits for him since he walked out of the room.
static WALKED_OUT: Mutex<Option<(Instant, music::NowPlaying)>> = Mutex::new(None);

/// For his next start (`goes_on`): what waits for him to come back.
pub fn stands() -> Option<Value> {
    let waits = [&PAUSED, &WALKED_OUT].map(|waits| waits.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(at, _)| at.elapsed() < RECENT).map(|(at, film)| (crate::goes_on::clock::of(*at), film.clone())));
    waits.iter().any(Option::is_some).then(|| json!(waits))
}

pub fn take_up(was: Value) {
    let kept: [Option<(i64, music::NowPlaying)>; 2] = serde_json::from_value(was).unwrap_or_default();
    for (waits, kept) in [&PAUSED, &WALKED_OUT].into_iter().zip(kept) {
        *waits.lock().unwrap_or_else(|e| e.into_inner()) = kept.map(|(at, film)| (crate::goes_on::clock::at(at), film));
    }
}

/// Something to be watched, not only heard: in a browser or a video player, and no song (a song
/// there names its album).
pub(crate) fn is_video(playing: &music::NowPlaying) -> bool {
    let app = playing.app.to_lowercase();
    playing.playing
        && playing.album.trim().is_empty()
        && ["firefox", "chrom", "edge", "opera", "brave", "vivaldi", "zen", "vlc", "mpv", "haruna", "totem", "celluloid", "dragon", "plasma-browser", "mpc", "potplayer", "video", "netflix", "twitch"].iter().any(|p| app.contains(p))
}

/// He left the room (`room_camera` saw it): a video that plays waits for him. Its title.
pub async fn walked_out() -> Option<String> {
    if crate::platform::hands_off() {
        return None;
    }
    let video = music::now_playing().await.filter(is_video)?;
    music::pause_one(&video).await.then(|| {
        let title = video.title.clone();
        *WALKED_OUT.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), video));
        title
    })
}

/// He is back: the video that waited plays on, unless anything else was done with it since.
pub async fn came_back() -> bool {
    let waited = WALKED_OUT.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(at, _)| at.elapsed() < RECENT);
    match waited {
        Some((_, video)) if !crate::call_mode::active() => music::resume_unchanged(&video).await,
        _ => false,
    }
}

fn music_output(devices: &[audio_mixer::OutputDevice]) -> Option<&audio_mixer::OutputDevice> {
    let mut music = devices.iter().filter(|d| {
        let named = [&d.id, &d.name].iter().any(|text| {
            let name: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            matches!(name.as_str(), "openxlrchmusic" | "openxlrmusic" | "musicopenxlr")
        });
        named && !d.default && !d.muted && d.level > 0.22 && (d.peak > 0.001 || !d.apps.is_empty())
    });
    let device = music.next()?;
    music.next().is_none().then_some(device)
}

async fn soften_music() -> bool {
    let Ok(devices) = audio_mixer::output_devices().await else { return false };
    let Some(device) = music_output(&devices) else { return false };
    audio_mixer::music_level(device.id.clone(), device.level, (device.level * 0.45).min(0.25)).await.is_ok()
}

fn leave_playing(keep: bool, party: bool, track: Option<&music::NowPlaying>) -> bool {
    keep || !party
        && track.is_some_and(|t| {
            let title = t.title.to_lowercase();
            ["rain sounds", "sleep sounds", "deep sleep music", "sleep meditation", "white noise", "brown noise", "einschlafmusik", "regengeräusche"]
                .iter()
                .any(|s| title.contains(s))
        })
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(crate::tools::NOT_CARRIED_OUT.into());
    }
    if ctx.caller.guest().is_some() {
        return Err("I'll leave the player's settings alone.".into());
    }
    let action = args["action"].as_str().unwrap_or_default();
    if action == "clear" {
        let count = crate::gui::unpinned_panels(true);
        if count == 0 {
            return Err("None of my unpinned panels are still in the way, Sir.".into());
        }
        let display = if count == 1 { "Minimised my panel.".to_string() } else { format!("Minimised {count} of my panels.") };
        return Ok(say(display, ""));
    }
    if action == "return" {
        let paused = PAUSED.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(at, _)| at.elapsed() < RECENT);
        if let Some((_, before)) = paused.filter(|_| !crate::call_mode::active() && !crate::away_mode::is_away()) {
            if music::resume_unchanged(&before).await {
                return Ok(say("Resumed the item paused for the break.", ""));
            }
        }
        if came_back().await {
            return Ok(say("Your video plays on.", ""));
        }
        return Ok(say("No unchanged player to resume.", "Welcome back, Sir."));
    }
    if action == "step_out" {
        let video = walked_out().await;
        return Ok(say(video.map_or_else(|| "Alright, Sir.".to_string(), |title| format!("Paused “{title}”.")), "Alright, Sir."));
    }
    if !matches!(action, "bedtime" | "break" | "quiet" | "discreet") {
        return Err("I didn't recognise that situation, Sir.".into());
    }
    let party = party_lyrics::is_on();
    let mut done = Vec::new();
    if party && matches!(action, "bedtime" | "discreet") {
        party_lyrics::stop();
        crate::gui::refresh();
        done.push("Party Lyrics closed.");
    }
    if action == "discreet" {
        return Ok(say(done.join(" "), ""));
    }
    if action != "break" {
        *PAUSED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    let current = music::now_playing().await.filter(|s| s.playing);
    let mut keep = action == "bedtime" && leave_playing(args["keep_audio"] == true, party, current.as_ref());
    if action == "break" && focus_sounds::stop() {
        done.push("Focus sounds off.");
    }
    if action == "quiet" {
        if focus_sounds::playing().is_some() && focus_sounds::run(&json!({"action":"quieter"})).is_ok() {
            done.push("Focus sounds softer.");
        }
        if soften_music().await {
            done.push("OpenXLR Music lowered.");
            keep = true;
        }
    }
    if !keep {
        let report = music::stop_everything().await;
        if !report.sessions.is_empty() || !report.windows.is_empty() {
            done.push("Media paused.");
            if action == "break" {
                *PAUSED.lock().unwrap_or_else(|e| e.into_inner()) = current.map(|s| (Instant::now(), s));
            }
        } else if current.is_some() || party || crate::music_lyrics::playing() {
            if action == "bedtime" && soften_music().await {
                done.push("OpenXLR Music lowered.");
            } else if current.is_some() {
                done.push("I couldn't pause the player.");
                return Err(done.join(" "));
            }
        }
    }
    let line = if action == "bedtime" { "Sleep well, Sir." } else { "" };
    Ok(say(if !done.is_empty() { done.join(" ") } else if line.is_empty() { "No changes needed.".to_string() } else { line.to_string() }, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(text), text).map(|(_, args)| args)
    }

    #[test]
    fn bedtime_means_the_person_going_to_sleep_now() {
        for said in [
            "It's time to go to bed",
            "JAI, it's time to go to sleep.",
            "I am going to bed now",
            "Time for me to hit the hay",
            "I think I'll be going to sleep",
            "I'm going to sleep now, good night",
            "Good night, I'm going to bed",
            "I should turn in",
            "It's bedtime",
            "Let's call it a night",
            "ich gehe jetzt schlafen",
            "Es ist Zeit ins Bett zu gehen",
        ] {
            assert_eq!(parse(said), Some(json!({"action":"bedtime"})), "{said}");
        }
        for said in [
            "Go to sleep",
            "Put my PC to sleep",
            "Don't go to sleep",
            "I'm not going to bed",
            "It's not bedtime yet",
            "I'm going to bed in an hour",
            "She said it's time for bed",
            "Maybe it's time for bed",
            "Is it time for bed?",
            "When should I go to bed if I have to get up at 6:30?",
            "Wenn ich schlafen gehe, wie lange kann ich schlafen?",
            "I went to bed late",
        ] {
            assert_eq!(parse(said), None, "{said}");
        }
        assert_eq!(parse("I'm going to bed but leave the music on"), Some(json!({"action":"bedtime","keep_audio":true})));
        let rain = music::NowPlaying { title: "Rain sounds for sleep".into(), ..Default::default() };
        assert!(leave_playing(false, false, Some(&rain)));
        assert!(!leave_playing(false, true, Some(&rain)));
        assert!(leave_playing(true, true, None));
        assert!(!leave_playing(false, false, Some(&music::NowPlaying::default())));
    }

    #[test]
    fn real_routes_distinguish_sleep_math_interruptions_and_a_change_of_plans() {
        for (utterance, tool, action) in [
            ("Jay, it's time to go to bed.", TOOL, "bedtime"),
            ("Jai, it is time to go to sleep.", TOOL, "bedtime"),
            ("Ich geh jetzt ins Bett.", TOOL, "bedtime"),
            ("My phone is ringing", TOOL, "break"),
            ("Someone's at the door", TOOL, "break"),
            ("Ich muss kurz ans Telefon", TOOL, "break"),
            ("I'm going to the toilet", TOOL, "step_out"),
            ("I'm gonna go eat something", TOOL, "step_out"),
            ("I need to go to the bathroom real quick", TOOL, "step_out"),
            ("Ich geh kurz aufs Klo", TOOL, "step_out"),
            ("Ich geh jetzt mal duschen", TOOL, "step_out"),
            ("I'm going to take a shower", TOOL, "step_out"),
            ("I need some quiet", TOOL, "quiet"),
            ("Meine Eltern schlafen schon", TOOL, "quiet"),
            ("What should I tackle first today?", crate::day_plan::TOOL, "plan"),
            ("If I go to bed now, when should I get up?", crate::kit_quick::TOOL, "sleep"),
        ] {
            let result = crate::phrasings::route(&crate::wake::canon(utterance));
            let (name, args) = result.as_ref().unwrap_or_else(|| panic!("no route for {utterance}"));
            assert_eq!((name.as_str(), args["action"].as_str()), (tool, Some(action)), "{utterance} -> {result:?}");
        }
        assert!(!returning("im back"));
        let plan = crate::compound_planner::plan("I'm going to bed and set a timer for ten minutes", &Default::default()).unwrap();
        assert_eq!(plan.calls[0].tool, TOOL);
        assert_eq!(plan.calls.len(), 2);
    }

    #[test]
    fn only_a_dedicated_audible_music_output_can_be_lowered() {
        let music = audio_mixer::OutputDevice {
            id: "OpenXLR_ch_music".into(),
            name: "OpenXLR Music".into(),
            default: false,
            level: 0.82,
            muted: false,
            peak: 0.3,
            apps: Vec::new(),
        };
        assert_eq!(music_output(std::slice::from_ref(&music)), Some(&music));
        for ignored in [
            audio_mixer::OutputDevice { default: true, ..music.clone() },
            audio_mixer::OutputDevice { muted: true, ..music.clone() },
            audio_mixer::OutputDevice { peak: 0.0, ..music.clone() },
            audio_mixer::OutputDevice { level: 0.08, ..music.clone() },
            audio_mixer::OutputDevice { id: "OpenXLR_ch_chat".into(), name: "Chat".into(), ..music.clone() },
        ] {
            assert!(music_output(&[ignored]).is_none());
        }
        assert!(music_output(&[music.clone(), music]).is_none());
    }

    #[test]
    fn a_break_never_resumes_a_different_player_track_or_position() {
        let start = music::NowPlaying { playing: true, app: "browser".into(), title: "Space".into(), position: Some(10.0), ..Default::default() };
        let paused = music::NowPlaying { playing: false, ..start.clone() };
        let same = |now: &[music::NowPlaying]| same_pause(&start, now);
        assert!(same(std::slice::from_ref(&paused)));
        assert!(!same(&[]));
        assert!(!same(&[paused.clone(), paused.clone()]));
        assert!(!same(&[paused.clone(), music::NowPlaying { app: "player".into(), ..start.clone() }]));
        for changed in [
            music::NowPlaying { title: "Other".into(), ..paused.clone() },
            music::NowPlaying { app: "music".into(), ..paused.clone() },
            music::NowPlaying { position: Some(62.0), ..paused.clone() },
            music::NowPlaying { playing: true, ..paused },
        ] {
            assert!(!same(&[changed]));
        }
    }

    #[test]
    fn only_what_is_watched_waits_while_he_is_out() {
        let playing = |app: &str, album: &str| music::NowPlaying { app: app.into(), title: "A title".into(), album: album.into(), playing: true, ..music::NowPlaying::default() };
        for app in ["firefox", "Chromium", "vlc", "mpv", "plasma-browser-integration", "Google Chrome"] {
            assert!(is_video(&playing(app, "")), "{app}");
        }
        // His music plays on: from its own player, and from a tab that plays an album.
        for (app, album) in [("Sonora", ""), ("spotify", ""), ("firefox", "Back in Black")] {
            assert!(!is_video(&playing(app, album)), "{app}");
        }
        assert!(!is_video(&music::NowPlaying { playing: false, ..playing("vlc", "") }));
    }

    #[test]
    fn a_request_to_keep_listening_survives_the_bedtime_cue() {
        for text in [
            "I'm going to bed, don't stop the music",
            "I'm off to bed but keep it playing",
            "Good night, don't turn anything off",
            "I'm going to sleep, leave everything on",
            "I want to fall asleep to this",
            "Ich gehe jetzt schlafen, aber lass die Musik weiterlaufen",
        ] {
            assert_eq!(parse(text), Some(json!({"action":"bedtime","keep_audio":true})), "{text}");
        }
        assert_eq!(parse("Good night, leave the lights on"), Some(json!({"action":"bedtime"})), "the music pauses, and nothing else is touched");
        let ctx = crate::intent_engine::ReflexContext::default();
        assert!(crate::compound_planner::plan("Good night, don't turn off the music", &ctx).is_none(), "one wish");
        assert!(goes_on("Good night", "keep the music on") && !goes_on("Good night", "lock the PC") && !goes_on("Play some music", "leave the lights on"));
        assert_eq!(parse("Don't stop the music"), None);
        assert_eq!(parse("I'm not going to bed but keep it playing"), None);
    }

    #[test]
    fn a_suggestion_names_only_what_the_listener_can_change() {
        let scene = Scene { playing: true, ..Default::default() };
        let probe = |choice| scene.offer("I need to hear what's going on outside", &json!({"choice":choice}).to_string()).unwrap().question;
        assert_eq!(probe("quiet"), "Shall I quiet things down, Sir?");
        assert_eq!(probe("break"), "Shall I pause that for a moment, Sir?");
        assert!(!probe("bedtime").contains("Lyrics"));
    }

    #[test]
    fn a_future_plan_is_not_an_invitation_to_act_now() {
        for remark in [
            "I'm heading to bed in 20 minutes",
            "I will be back in half an hour",
            "I'm leaving in ten minutes",
            "Ich gehe schlafen um 22 Uhr",
            "Ich bin in einer halben Stunde wieder da",
            "In ten minutes I'm going to bed",
        ] {
            assert!(!indirect(remark), "{remark}");
            assert!(parse(remark).is_none(), "{remark}");
            assert_eq!(crate::phrasings::route(remark).unwrap().0, "(answer)", "{remark}");
        }
        for order in ["Play me some YouTube in ten minutes", "What if I'm going to bed in 20 minutes?", "Mute the sound for half an hour", "Turn on away mode in ten minutes"] {
            assert_eq!(future_update(order), None, "{order}");
        }
        assert_eq!(crate::phrasings::route("I'll be right back in a minute"), Some((TOOL.into(), json!({"action":"break"}))));
        assert!(indirect("There's a delivery person at my door"));
    }

    #[test]
    fn a_named_problem_takes_priority_over_background_media() {
        let scene = Scene { playing: true, party: true, video: true, panels: true, ..Default::default() };
        for remark in ["All these panels are hiding the thing I'm working on", "Your window is in my way", "Deine Fenster verdecken meine Arbeit"] {
            assert!(indirect(remark), "{remark}");
            assert_eq!(scene.offer(remark, r#"{"choice":"clear"}"#).unwrap().args, json!({"action":"clear"}));
            assert!(scene.offer(remark, r#"{"choice":"break"}"#).is_none());
            assert!(Scene { playing: true, ..Default::default() }.choices(remark).is_empty());
        }
        for (remark, need) in [
            ("I've got too many tasks to fit into today", "plan"),
            ("Mein Rechner ruckelt schon wieder", "performance"),
            ("I've forgotten my next class", "class"),
            ("My headphones sound strange", "sound"),
        ] {
            assert!(scene.offer(remark, &json!({"choice":need}).to_string()).is_some(), "{remark}");
            assert!(scene.offer(remark, r#"{"choice":"break"}"#).is_none());
            assert!(scene.offer(remark, r#"{"choice":"clear"}"#).is_none());
        }
        assert!(scene.offer("The music is too loud for my headphones", r#"{"choice":"quiet"}"#).is_some());
        assert!(scene.offer("The words are covering my game", r#"{"choice":"lyrics"}"#).is_some());
        assert!(scene.offer("The words are covering my game", r#"{"choice":"clear"}"#).is_none());
        assert!(scene.choices("I'm thinking about buying new speakers").is_empty());
        assert!(scene.offer("I can't understand this video", r#"{"choice":"clear"}"#).is_none());
    }

    #[test]
    fn a_local_guess_can_only_offer_actions_the_scene_supports() {
        let remark = "My pillow is calling and this party is done for tonight";
        assert!(indirect(remark));
        for s in ["I love this channel", "Yesterday I was too tired to sleep", "What if I leave?", "I do not want you to stop this music"] {
            assert!(!indirect(s), "{s}");
        }
        let scene = Scene { party: true, playing: true, ..Default::default() };
        let bed = r#"{"choice":"bedtime"}"#;
        let offer = scene.offer(remark, bed).unwrap();
        assert_eq!((offer.tool, offer.args), (TOOL, json!({"action":"bedtime"})));
        assert!(offer.question.ends_with('?'));
        assert!(Scene::default().offer(remark, bed).is_none());
        for answer in ["none", r#"{"choice":"none"}"#, r#"{"choice":"captions"}"#, r#"{"choice":"shutdown"}"#, r#"{"choice":"break","extra":true}"#] {
            assert!(scene.offer(remark, answer).is_none());
        }
        let video = Scene { video: true, ..Default::default() };
        assert_eq!(video.offer("The dialogue is hard to follow", r#"{"choice":"captions"}"#).unwrap().args, json!({"action":"captions","on":true}));
        assert!(video.offer("I had a hard day at work", r#"{"choice":"plan"}"#).is_none());
        assert_eq!(video.offer("I've got so many tasks", r#"{"choice":"plan"}"#).unwrap().tool, crate::day_plan::TOOL);
    }
}
