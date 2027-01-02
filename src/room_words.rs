//! What Sir says to his eyes: orders and questions, in English and German, heard right or
//! nearly so. `s` is always a sentence as `intents::normalize_phrase` leaves it: small letters,
//! no marks, "whats" for "what's".
use super::{
    gestures::{Deed, Step, Way, MOST},
    hands::Sign,
    objects, vision, ME,
};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// Who or what a name means: "mein Handy" is the phone.
pub(super) fn subject(name: &str) -> &str {
    let name =
        ["the ", "my ", "a ", "an ", "dem ", "der ", "die ", "den ", "das ", "ein ", "eine ", "meinem ", "meiner ", "meinen ", "meine ", "mein "].into_iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    match name {
        "mich" | "mir" | "myself" => ME,
        "person one" | "person eins" => "person 1",
        "person two" | "person zwei" => "person 2",
        "person three" | "person drei" => "person 3",
        "iphone" => "phone",
        _ => vision::thing(name).unwrap_or(name),
    }
}

/// A phrase as it gets here: "can you" is taken off the front of every sentence by then.
fn bare(phrase: &str) -> &str {
    ["can you ", "kannst du "].iter().find_map(|lead| phrase.strip_prefix(lead)).unwrap_or(phrase)
}

/// Whether the sentence holds one of these words, or begins with one of these beginnings.
struct Said<'a> {
    s: &'a str,
    words: Vec<&'a str>,
}

impl<'a> Said<'a> {
    fn of(s: &'a str) -> Self {
        Self { s, words: s.split_whitespace().collect() }
    }

    fn any(&self, list: &[&str]) -> bool {
        self.words.iter().any(|w| list.contains(w))
    }

    fn begins(&self, list: &[&str]) -> bool {
        list.iter().flat_map(|p| [*p, bare(p)]).any(|p| self.s.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with(' ')))
    }

    fn holds(&self, list: &[&str]) -> bool {
        list.iter().any(|p| self.s.contains(p))
    }

    /// One of these, whatever small words stand before or after it.
    fn is(&self, list: &[&str]) -> bool {
        const AFTER: [&str; 18] = [" right now", " now", " just", " at the moment", " currently", " here", " please", " gerade eben", " gerade", " jetzt", " grad", " momentan", " hier", " bitte", " eigentlich", " so", " then", " sir"];
        const BEFORE: [&str; 13] = ["can you tell me ", "could you tell me ", "do you know ", "tell me ", "so ", "and ", "hey ", "okay ", "kannst du mir sagen ", "weißt du ", "sag mir ", "sag mal ", "und "];
        let mut s = self.s;
        while let Some(rest) = BEFORE.iter().find_map(|b| s.strip_prefix(b)) {
            s = rest;
        }
        loop {
            if list.iter().any(|p| *p == s || bare(p) == s) {
                return true;
            }
            let Some(rest) = AFTER.iter().find_map(|a| s.strip_suffix(a)) else { return false };
            s = rest;
        }
    }
}

/// "What's this?": a question about something Sir holds up, if he holds something up.
pub(super) fn points_out(s: &str) -> bool {
    let said = Said::of(s);
    said.is(&[
        "what is this", "whats this", "what is that", "whats that", "what is it", "what this is", "what that is", "what is this thing", "whats this thing", "what do you think this is", "what do you think of this", "do you know what this is", "do you know this", "guess what this is", "what do i have",
        "look", "look here", "check this out", "was ist das", "was ist dies", "was das ist", "was ist das für ein ding", "was hältst du davon", "weißt du was das ist", "kennst du das", "schau", "guck", "rate was das ist",
    ]) || said.words.len() <= 7 && said.begins(&["look what i", "schau was ist das", "guck was ist das"])
        || ["look at this", "look at that", "schau dir das an", "guck dir das an"].iter().find_map(|p| s.strip_prefix(p)).is_some_and(|rest| ["", " what", " here", " do you know", " tell me what", " and tell me what", " guess", " was ist", " und sag mir was"].iter().any(|next| if next.is_empty() { rest.is_empty() } else { rest.starts_with(next) }))
}

/// "What does this say?": the same about what is written on it.
pub(super) fn reads_out(s: &str) -> bool {
    Said::of(s).is(&[
        "what does this say", "what does that say", "what does it say", "what does it say on this", "what is written here", "whats written here", "what is written on this", "whats written on this", "what is written on it", "whats written on it", "read this", "read that", "read this to me", "read it to me", "read this out loud",
        "was steht da", "was steht hier", "was steht da drauf", "was steht hier drauf", "was steht darauf", "lies das", "lies das vor", "lies mir das vor", "kannst du das lesen",
    ])
}

/// "And now?": the question before, once more.
pub(super) fn once_more(s: &str) -> bool {
    Said::of(s).is(&[
        "now", "what about", "how about", "this", "what about this", "how about this", "what about this one", "how about this one", "this one", "how many", "how many are these", "how many is this", "try again", "again", "look again", "guess again", "one more time", "jetzt", "das", "dies", "wie viele",
        "wie viele sind das", "wie viel ist das", "noch einmal", "nochmal", "schau noch einmal", "schau nochmal",
    ])
}

/// A question only his eyes answer, or his memory of what they saw.
fn question(s: &str) -> Option<Value> {
    let said = Said::of(s);
    if let Some(again) = super::asked_just_now().filter(|_| once_more(s)) {
        return Some(again);
    }
    let text = reads_out(s);
    if (text || points_out(s)) && super::showing() {
        return Some(if text { json!({ "action": "holding", "target": "text" }) } else { json!({ "action": "holding" }) });
    }
    let look = |question: &str| Some(json!({ "action": "look", "question": question }));
    let recall = |what: &str| Some(json!({ "action": "history", "target": what }));

    // "Take a look at my desk", "what do you think the most expensive thing here is?", and what is asked on.
    static DESK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:take|have) (?:a |another )?(?:quick |good )?look at|look at|check out|what (?:can|do) you see on|whats (?:lying |standing )?on|what is (?:lying |standing )?on|describe|was (?:siehst du|liegt|steht|ist) auf|schau(?: dir)?|sieh dir) (?:my|the|meinem?n?|dem|den) (?:desk|schreibtisch)(?: an| now| right now| for me| gerade)*$")
    });
    static DEAREST: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what do you think (?:is )?|whats |what is |which is )(?:the )?(?P<what>most \w+|biggest|smallest|oldest|strangest|cheapest|coolest) thing (?:here|in here|in my room|on my desk|you (?:can )?see|you see here)(?: is)?$")
    });
    if DESK.is_match(s) {
        return look("What is on the desk? Name the things you see, the most striking one first, in one or two short sentences.");
    }
    // (With no program of that name it is his.)
    if matches!(s, "open the camera" | "open camera" | "open up the camera") && !crate::intents::known_app("camera") {
        return Some(json!({ "action": "preview" }));
    }
    if let Some(c) = DEAREST.captures(s) {
        return look(&format!("Which single thing in this picture is probably the {}? Name it and say why in one short sentence.", &c["what"]));
    }
    // ("Which one would you make a VR headset out of?", right after he looked.)
    let looked = super::asked_just_now().is_some_and(|last| last["action"] == "look");
    if looked && said.begins(&["which one", "which of", "what else", "what colour is", "what color is", "where is the", "is there a", "are there any", "welches davon", "welcher davon", "was noch", "was siehst du noch"]) {
        return look(&format!("{s}? Answer from this picture, in one or two short sentences."));
    }
    // "How many fingers am I holding up?" (not how many fingers people have)
    if said.any(&["finger", "fingers", "fingern", "figures"]) {
        let counts = said.begins(&["how many", "how much", "wie viele", "wieviele", "wie viel", "wieviel", "count my fingers", "zähl meine finger", "zähle meine finger", "tell me how many", "guess how many", "can you see how many", "sag mir wie viele", "rate wie viele"]);
        let shown = said.any(&["holding", "hold", "held", "showing", "show", "see", "up", "count", "this", "these", "that", "halte", "halt", "zeige", "zeig", "siehst", "hoch", "zähl", "zähle", "das"]) && !said.any(&["protocol", "protokoll"]);
        return (counts && (shown || said.words.len() <= 3) && !(said.words.contains(&"figures") && !said.any(&["holding", "up"]))).then(|| json!({ "action": "fingers" }));
    }
    // "What am I holding up?", "what do I have in my hand?"
    let asks = said.any(&["what", "whats", "which", "guess", "was", "welche", "welches", "welchen", "welcher"]);
    let me = said.any(&["i", "im", "ich", "my", "meiner", "meinen", "meine"]);
    let hand = said.any(&["hand", "hands", "händen", "hände"]);
    if said.is(&["what did i show you", "what did i just show you", "what did i hold up", "what have i shown you", "what was i showing you", "what was i holding", "what was i holding up", "what was i holding in my hand", "what was in my hand", "what did i have in my hand", "was habe ich dir gezeigt", "was hab ich dir gezeigt", "was habe ich dir gerade gezeigt", "was habe ich hochgehalten", "was hatte ich in der hand", "was hatte ich in meiner hand"]) {
        return recall("shown");
    }
    if asks
        && me
        && !said.holds(&["was i holding", "was in my", "did i have", "hatte ich"])
        && ((hand && said.any(&["in", "have", "habe", "hab", "holding", "got", "halte", "this", "that", "das"]) && !said.any(&["on", "wash", "should", "left", "poker", "cards"]))
            || said.holds(&["am i holding", "i am holding", "im holding", "i holding", "am i showing you", "im showing you", "i am showing you", "halte ich", "ich halte", "ich hoch halte", "ich hochhalte", "ich dir zeige", "zeige ich dir"]))
        && !said.any(&["shares", "stock", "stocks", "crypto", "aktien", "back"])
    {
        return Some(json!({ "action": "holding" }));
    }
    if said.is(&["what am i doing", "what do you think im doing", "what do you think i am doing", "what do you see me doing", "can you see what im doing", "can you see what i am doing", "do you see what im doing", "what i am doing", "was mache ich", "was mach ich", "was tue ich", "siehst du was ich mache", "was ich mache"]) {
        return look("What is the person doing? Answer in one short sentence that begins with \"You\".");
    }
    if said.is(&["how do i look", "how am i looking", "how do i look today", "do i look good", "do i look okay", "do i look ok", "wie sehe ich aus", "wie seh ich aus", "sehe ich gut aus"]) {
        return look("Describe how the person looks today, kindly and honestly, in one or two short sentences that begin with \"You\".");
    }
    if said.is(&["what am i wearing", "what im wearing", "what clothes am i wearing", "what do i have on", "was habe ich an", "was hab ich an", "was trage ich"]) {
        return look("What is the person wearing? Answer in one short sentence that begins with \"You're wearing\".");
    }
    if said.is(&["am i alone", "am i alone in my room", "am i alone in the room", "is anyone else here", "is anybody else here", "is someone else here", "is anyone here", "is anybody here", "is someone here", "is someone behind me", "is anyone behind me", "is somebody behind me", "is there someone behind me", "is there anyone behind me", "is there somebody behind me", "is there anybody behind me", "whos behind me", "who is behind me", "who is here", "whos here", "who is with me", "who is in my room", "whos in my room", "whos in the room", "who is in the room", "is there anyone in my room", "is there someone in my room", "is there anyone else in my room", "is someone in my room", "is anyone in my room", "who can you see", "how many people are here", "how many people are in my room", "how many people can you see", "how many people do you see", "count the people", "count the people here", "count the people in the room", "count the people in my room", "bin ich allein", "bin ich alleine", "ist jemand hinter mir", "ist noch jemand hier", "ist jemand hier", "ist jemand im zimmer", "ist jemand in meinem zimmer", "wer ist hier", "wer ist im zimmer", "wer ist in meinem zimmer", "wer ist bei mir", "wie viele leute siehst du", "wie viele personen siehst du"]) {
        return Some(json!({ "action": "people" }));
    }
    if said.is(&["can you see me", "can you still see me", "do you see me", "are you able to see me", "siehst du mich", "siehst du mich noch", "kannst du mich sehen"]) {
        return Some(json!({ "action": "people" }));
    }
    // "Do you see my hand?", "why don't my gestures work?": how well he sees it.
    if let Some(mut args) = beside_the_game(s).and_then(|rest| question(&rest)).filter(|args| args["action"] == "hand") {
        args["games"] = true.into();
        return Some(args);
    }
    const HIS: [&str; 8] = [" my hand ", " my hands ", " my finger ", " my fingers ", " meine hand ", " meine hände ", " meinen finger ", " meine finger "];
    let spaced = format!(" {} ", said.s);
    let his = Said::of(&spaced).holds(&HIS);
    // ("Turn off hand control, it's not working" is an order.)
    let switches = said.any(&["turn", "switch", "schalt", "schalte", "mach", "mache", "disable", "enable", "deactivate", "activate", "deaktiviere", "aktiviere"]) || said.begins(&["stop", "stopp"]);
    let reads = said.any(&["see", "seeing", "detect", "detecting", "detected", "recognise", "recognize", "recognising", "recognizing", "find", "finding", "track", "tracking", "tracked", "read", "reading", "siehst", "erkennst", "findest", "liest", "erkannt"]);
    let sees = reads && said.begins(&["do you", "are you", "did you", "erkennst du", "findest du", "liest du"]) || said.begins(&["do you see", "see", "do you still see", "are you able to see", "how well do you see", "how well can you see", "how good do you see", "why dont you see", "why cant you see", "why do you not see", "siehst du", "wie gut siehst du", "warum siehst du", "wieso siehst du"]);
    // ("Why do my hands hurt after work?", "will this paint come off my hands?" are none of his.)
    static THEY_WORK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:my|meinen?) (?:hands?|hände|fingers?) (?:(?:are|is|do|does|did|have|has|being|just|still|now|really|always|even|not|never|dont|doesnt|didnt|arent|isnt|wont|cant|stopped|werden|wird|gerade|immer|noch|nicht|wirklich|überhaupt) )*(?:work|works|working|detected|recogni[sz]ed|tracked|read|seen|steer|active|enabled|funktionier(?:t|en)|geht|gehen|klapp(?:t|en)|erkannt|gelesen|gesehen|steuern|aktiv)\b|\b(?:funktionier(?:t|en)|geht|gehen|klapp(?:t|en)) meinen? (?:hände|hand|finger)\b")
    });
    let they_work = THEY_WORK.is_match(s) || said.is(&["can i use my hand", "can i use my hands", "can i use my fingers", "kann ich meine hand benutzen", "kann ich meine hände benutzen"]);
    let works = said.any(&["work", "works", "working", "funktioniert", "funktionieren", "geht", "gehen", "klappt", "klappen"]);
    let fails = said.any(&["why", "warum", "wieso", "weshalb", "dont", "doesnt", "isnt", "arent", "wont", "not", "nicht", "stopped"]) && works
        || said.any(&["laggy", "lags", "lagging", "slow", "jerky", "stutters", "stuttering", "ruckelt", "ruckeln", "hakt"]);
    let control = (said.any(&["gestures", "gesten", "gestensteuerung", "handsteuerung", "handgesten"]) || said.holds(&["hand control", "gesture control", "control the pc with my hand", "control my pc with my hand"])) && !said.any(&["touchpad", "browser", "firefox", "krita", "trackpad", "touchscreen", "mouse", "maus", "phone", "handy"]);
    // "Is hand control on?", "are my hands detected?"
    let whether = said.begins(&["do", "does", "is", "are", "will", "can i", "ist", "sind", "wird", "werden", "kann ich", "funktioniert", "funktionieren", "geht", "gehen"])
        && !said.begins(&["do not"])
        && (works || said.any(&["detected", "recognised", "recognized", "tracked", "read", "steer", "use", "on", "off", "active", "enabled", "erkannt", "gelesen", "steuern", "benutzen", "an", "aus", "aktiv"]));
    // ("Do you see this in my hand?" is about the thing.)
    let held = said.any(&["what", "whats", "was", "hold", "holding", "up"]) || said.holds(&["in my", "in the hand", "in meiner", "in der hand"]);
    // (A bare "hand control": he tells how it stands.)
    let alone = said.is(&["hand control", "handsteuerung", "gesture control", "gestensteuerung", "gestures", "gesten"]);
    // "Why are you not detecting my hands?", "you don't see my hand". ("Why can't I see my hand in
    // Minecraft?" is about the game.)
    let misses = reads && his && !held && said.any(&["why", "warum", "wieso", "weshalb", "dont", "doesnt", "isnt", "arent", "wont", "cant", "cannot", "not", "never", "fail", "failing", "stopped", "nicht"]) && !said.begins(&["dont", "do not", "stop"]) && !said.holds(&["i cant", "cant i", "i dont", "dont i", "i can not", "i cannot", "i do not", "i never", "ich "]);
    if said.words.len() <= 10 && (misses || sees && said.words.len() <= 8 && (his || control) && !held || !switches && (alone || control && (fails || whether) || they_work && !held && (fails || whether))) {
        return Some(json!({ "action": "hand" }));
    }
    // "Read my hands", "start detecting my hands".
    if his && said.words.len() <= 5 && said.begins(&["detect", "read", "track", "start detecting", "start reading", "start tracking", "erkenne", "lies"]) {
        return Some(json!({ "action": "gestures", "on": true }));
    }
    if said.is(&["am i wearing my headset", "am i wearing a headset", "am i wearing my headphones", "am i wearing headphones", "is my headset on", "are my headphones on", "do i have my headset on", "do i have my headphones on", "am i sitting", "am i standing", "am i sitting or standing", "trage ich mein headset", "habe ich mein headset auf", "hab ich mein headset auf", "habe ich kopfhörer auf", "sitze ich", "stehe ich", "sitze oder stehe ich", "sitze ich oder stehe ich"]) {
        return Some(json!({ "action": "people" }));
    }
    if said.is(&["am i slouching", "do i slouch", "how am i sitting", "check my posture", "am i sitting straight", "am i sitting up straight", "am i sitting upright", "do i sit straight", "do i sit upright", "how is my posture", "hows my posture", "hows my posture right now", "is my posture good", "is my posture okay", "is my back straight", "sitze ich gerade", "sitze ich aufrecht", "sitze ich krumm", "wie ist meine haltung"]) {
        return Some(json!({ "action": "people" }));
    }
    if said.is(&["i am sitting upright", "im sitting upright", "i am sitting up straight", "im sitting up straight", "i am sitting straight", "im sitting straight", "i am not slouching", "im not slouching", "this is my good posture", "thats my good posture", "this is how i sit upright", "ich sitze gerade", "ich sitze aufrecht", "ich sitze nicht krumm"]) {
        return Some(json!({ "action": "upright" }));
    }
    // What he remembers having seen.
    if said.is(&["when did i leave", "when did i leave the room", "when did i leave my room", "when did i come back", "when did i come back to my room", "when was i gone", "when did i go", "wann bin ich gegangen", "wann bin ich rausgegangen", "wann bin ich aus dem zimmer gegangen", "wann habe ich das zimmer verlassen", "wann bin ich zurückgekommen", "wann bin ich wiedergekommen", "wann war ich weg"]) {
        return recall("left");
    }
    if said.is(&["how long was i away", "how long was i gone", "how long have i been away", "how long have i been gone", "how long was i out", "how long did i leave", "how long was i out of the room", "wie lange war ich weg", "wie lang war ich weg", "wie lange war ich nicht da"]) {
        return recall("away");
    }
    if said.is(&["how long have i been sitting", "how long am i sitting", "how long have i been sitting at my desk", "how long have i been sitting at my pc", "how long have i been standing", "how long have i been at my desk", "how long have i been at my pc", "how long have i been in my room", "wie lange sitze ich", "wie lange sitze ich schon", "wie lange sitz ich schon", "wie lange stehe ich schon", "wie lange bin ich schon am pc", "wie lange sitze ich schon am pc"]) {
        return recall("sitting");
    }
    // (Wherever he was: "… come into my room while I was at school".)
    let gone = said.holds(&["while i was away", "while i was gone", "while i was out", "während ich weg war", "als ich weg war"])
        || said.holds(&["while i was ", "while i slept", "während ich ", "als ich "]) && said.any(&["room", "zimmer"]) && said.any(&["come", "came", "enter", "entered", "in", "gekommen", "reingekommen"]);
    let away = gone && said.any(&["anyone", "anybody", "someone", "somebody", "who", "jemand", "wer"]) && !said.any(&["call", "called", "write", "wrote", "message", "messaged", "text", "texted", "email", "angerufen", "geschrieben"]);
    if away || said.is(&["was anyone in my room", "was anybody in my room", "was someone in my room", "was somebody in my room", "was anyone here", "was someone here", "was anybody here", "who was here", "who was in my room", "did anyone come in", "did someone come in", "did anyone come into my room", "was anyone in my room while i was away", "was anyone in my room while i was gone", "was someone in my room while i was away", "was someone in my room while i was gone", "was anyone here while i was away", "was anyone here while i was gone", "who was in my room while i was gone", "who was in my room while i was away", "war jemand in meinem zimmer", "war jemand hier", "war jemand da", "wer war hier", "wer war in meinem zimmer", "war jemand in meinem zimmer während ich weg war", "war jemand hier während ich weg war", "war jemand da während ich weg war"]) {
        return recall("visitors");
    }
    if said.is(&["what did you see today", "what have you seen today", "what did you see", "what happened in my room", "what happened in my room today", "was hast du heute gesehen", "was hast du gesehen", "was ist in meinem zimmer passiert"]) {
        return recall("today");
    }
    if said.is(&["what can you see", "what do you see", "what can you see in the room", "what do you see in the room", "what do you see in my room", "what can you see in my room", "what do you see through the camera", "what do you see on the camera", "what can you see on the camera", "what can you see through my camera", "describe my room", "describe the room", "describe what you see", "tell me what you see", "look around", "was siehst du", "was kannst du sehen", "was siehst du in meinem zimmer", "was siehst du auf der kamera", "beschreib mein zimmer", "beschreibe mein zimmer", "beschreib was du siehst"]) {
        return Some(json!({ "action": "describe" }));
    }
    // A question about him or the room, asked through the camera: the model with eyes answers.
    // (Who invented the camera is no such question: it is to be asked through one.)
    let camera = said.holds(&["camera see", "camera show", "webcam see", "webcam show", "sieht die kamera", "sieht meine kamera", "zeigt die kamera", "zeigt meine kamera"])
        || ["on the", "on my", "through the", "through my", "in front of the", "in front of my", "auf der", "auf meiner", "durch die", "durch meine", "vor der", "vor meiner"].iter().any(|way| ["camera", "webcam", "kamera"].iter().any(|camera| s.contains(&format!("{way} {camera}"))));
    let through = said.begins(&["look at me and", "look at this and", "look at the camera and", "look through the camera and", "look at my camera and", "schau mich an und", "schau dir das an und", "schau durch die kamera und", "schau in die kamera und", "guck mich an und"]);
    let mine = said.begins(&["what colour is my", "what color is my", "what colour are my", "what color are my", "welche farbe hat mein", "welche farbe hat meine", "welche farbe haben meine", "is my room", "ist mein zimmer", "is my hair", "sind meine haare", "sitzen meine haare", "whats on my face", "whats on my head", "whats on my shirt", "whats behind me", "what is behind me", "was ist hinter mir"])
        && said.any(&["shirt", "tshirt", "hoodie", "hair", "haare", "haar", "sweater", "pullover", "jacket", "jacke", "eyes", "augen", "hat", "mütze", "glasses", "brille", "room", "zimmer", "face", "gesicht", "head", "kopf", "behind", "hinter", "chair", "stuhl", "wall", "wand", "bed", "bett", "mug", "cup", "tasse"]);
    // "Am I wearing glasses?", "am I smiling?", "do I look tired?"
    let mine = mine || said.words.len() <= 7 && said.begins(&["am i wearing", "am i smiling", "am i frowning", "am i blushing", "do i look", "do i have something on my face", "do i have something in my hair", "trage ich", "lächle ich", "sehe ich", "habe ich etwas im gesicht", "hab ich was im gesicht"]) && !said.any(&["like", "at", "up", "for", "wie", "es", "das"]);
    let door = said.words.len() <= 7
        && said.begins(&["is my door", "is the door", "is my window", "did i close my door", "did i close the door", "did i leave my door", "did i leave the door", "ist meine tür", "ist die tür", "ist mein fenster", "habe ich die tür", "hab ich die tür"])
        && said.any(&["open", "closed", "shut", "close", "offen", "zu", "geschlossen", "auf", "zugemacht"])
        && !said.holds(&["zu hause"]);
    if through || mine || door || (camera && said.begins(&["what", "whats", "is", "are", "am", "do you see", "can you see", "who", "how many", "how does", "how do", "does", "read", "was", "ist", "sind", "siehst du", "wer", "wie viele", "lies"]) && !said.any(&["turn", "switch", "start", "connect", "install", "app", "settings", "quality", "resolution", "best", "buy", "cost", "price", "kostet", "sony", "canon", "nikon", "phone", "work", "works", "working", "status", "off", "driver", "light", "lens", "button", "mean"])) {
        let mut look = look(&format!("This picture comes from the webcam of the person who asks you: \"{s}\". Answer them in one or two short English sentences and call them \"you\"."))?;
        if said.any(&["room", "zimmer", "door", "tür", "window", "fenster", "behind", "hinter", "wall", "wand", "bed", "bett"]) {
            look["target"] = "room".into();
        }
        return Some(look);
    }
    None
}

/// "Activate the room camera", "camera off", "schalte die Kamera aus": on or off, and nothing
/// else said.
fn switched(said: &Said) -> Option<bool> {
    const CAMERA: [&str; 9] = ["camera", "cameras", "webcam", "webcams", "cam", "tapo", "kamera", "kameras", "raumkamera"];
    const ON: [&str; 14] = ["on", "start", "activate", "enable", "an", "ein", "einschalten", "anschalten", "aktivieren", "aktiviere", "aktivier", "starten", "starte", "anmachen"];
    const OFF: [&str; 15] = ["off", "stop", "deactivate", "disable", "aus", "ausschalten", "abschalten", "ausmachen", "deaktivieren", "deaktiviere", "deaktivier", "stoppen", "stoppe", "stopp", "ab"];
    const REST: [&str; 26] = ["turn", "switch", "shut", "put", "the", "my", "your", "our", "room", "both", "all", "back", "again", "now", "up", "mach", "mache", "schalte", "schalt", "die", "meine", "deine", "beide", "alle", "wieder", "jetzt"];
    let camera = said.any(&CAMERA) && said.words.iter().all(|word| [&CAMERA[..], &ON, &OFF, &REST].iter().any(|list| list.contains(word)));
    (camera && said.any(&ON) != said.any(&OFF)).then(|| said.any(&ON))
}

/// "Start watching my room", "keep an eye on it while I'm gone", "behalte mein Zimmer im Auge".
fn watched(s: &str) -> bool {
    static WATCHED: LazyLock<Regex> = LazyLock::new(|| {
        let when = r"(?: (?:again|now|always|from now on|at all times|all the time|the whole time|for me|until i (?:say stop|tell you to stop)|(?:while|when) i(?:m| am) (?:gone|away|out|outside|asleep|sleeping|not here|not there|at school|at work|eating|downstairs)|while i (?:sleep|eat)))*";
        let wann = r"(?: (?:wieder|immer|jetzt|ab jetzt|die ganze zeit|für mich|(?:während|solange|wenn) ich (?:weg|nicht da|in der schule|draußen) bin|(?:während|wenn) ich schlafe))*";
        let mine = "(?:mich|mein zimmer|das zimmer|meinen schreibtisch|den schreibtisch)";
        re(&format!(
            "^(?:(?:you can|you may|you should|i want you to|i would like you to|id like you to|could you|would you|always|start|keep|begin|continue)(?: to)? )*(?:watch|watching|observe|observing|guard|monitor|monitoring|(?:keep(?:ing)? )?an eye on|keep your eyes? on|watch(?:ing)? over) (?:me|us|my room|the room|my desk|the desk|my place){when}$\
             |^(?:(?:beobachte|bewache|überwache) {mine}|(?:behalte|behalt) {mine} im auge|hab ein auge auf {mine}|pass auf {mine} auf|schau mir(?: wieder| immer)? zu){wann}$\
             |^(?:fang (?:wieder )?an|du kannst|du darfst|du sollst|ich will dass du) {mine}{wann}(?: zu)? (?:beobachten|beobachtest|überwachen|überwachst)$"
        ))
    });
    WATCHED.is_match(s)
}

/// "Don't watch me any more", however he puts it: rather once too often than not at all.
fn unwatched(said: &Said) -> bool {
    let english = said.holds(&["watching me", "watch me", "observing me", "observe me", "looking at me", "look at me", "spying on me", "spy on me", "filming me", "film me", "watching my room", "watch my room", "observing my room", "observe my room"])
        && said.begins(&["stop", "quit", "dont", "do not", "not", "please not", "could you not", "could you please not", "would you not", "never", "longer", "you dont need to", "you dont have to", "you do not need to", "you do not have to", "you shouldnt", "you should not", "you should stop", "you should no longer", "you can stop", "you may stop", "you may not", "you must not", "you no longer", "youre not allowed", "you are not allowed", "i dont want", "i do not want", "i no longer want", "i dont like", "i want you to stop", "i would like you to stop", "id like you to stop", "i need you to stop"])
        && !said.holds(&["dont stop", "do not stop", "never stop", "never mind", "dont worry", "dont forget", "dont just"]);
    let german = said.holds(&["beobacht", "zuschau", "zuzuschau", "zusieh", "zuseh", "zuzuseh"])
        && said.any(&["mich", "mir", "zimmer"])
        && (said.begins(&["hör auf", "hoer auf"]) || said.any(&["nicht", "nie", "niemals"]) && said.begins(&["beobachte", "du sollst", "du brauchst", "du musst", "du darfst", "du kannst", "ich will", "ich möchte", "ich mag"]));
    english || german
}

/// "Calibrate my hand", "learn where my screens are", "vergiss die Kalibrierung der Kamera".
fn where_he_points(said: &Said) -> Option<Value> {
    let calibrates = said.words.iter().any(|word| ["calibrat", "recalibrat", "kalibrier"].iter().any(|stem| word.starts_with(stem)));
    // (A printer, colours and batteries are calibrated too. While the rings stand there, it is them.)
    let hand = said.any(&["hand", "hands", "finger", "fingers", "gesture", "gestures", "pointer", "pointing", "camera", "webcam", "screens", "monitors", "hände", "gesten", "gestensteuerung", "handsteuerung", "zeiger", "kamera", "bildschirme", "monitore"]);
    let other = said.any(&["printer", "bed", "drucker", "druckbett", "filament", "flow", "colour", "color", "colours", "colors", "farben", "battery", "akku", "controller", "joystick", "mouse", "maus", "touchscreen", "phone", "handy"]);
    let screens = said.holds(&["where my screens are", "where your screens are", "where my monitors are", "where my screen is", "where my monitor is", "wo meine bildschirme sind", "wo meine monitore sind", "wo mein bildschirm ist", "wo mein monitor ist"])
        && said.any(&["learn", "remember", "show", "teach", "forget", "lern", "lerne", "merk", "merke", "zeig", "zeige", "vergiss"])
        && !said.holds(&["show me", "zeig mir", "zeige mir"])
        || said.holds(&["show you my screens", "show you my monitors", "zeig dir meine bildschirme", "zeige dir meine bildschirme", "zeig dir meine monitore", "zeige dir meine monitore"]);
    if other || !screens && !(calibrates && (hand || super::remote::ring().is_some())) || said.begins(&["how", "what", "why", "who", "wie", "was", "warum", "wer"]) {
        return None;
    }
    Some(if said.any(&["forget", "reset", "delete", "remove", "undo", "vergiss", "lösche", "lösch", "zurücksetzen"]) {
        json!({ "action": "uncalibrate" })
    } else if said.any(&["stop", "cancel", "abort", "quit", "stopp", "stoppe", "abbrechen", "brich"]) {
        json!({ "action": "calibrate", "on": false })
    } else {
        json!({ "action": "calibrate" })
    })
}

/// "Take a photo of me in five seconds": how long he has to get ready.
fn photo(s: &str) -> Option<Value> {
    // ("Another one", right after a photo.)
    if super::photo::just_taken() && matches!(s, "another one" | "another" | "one more" | "take another one" | "take another" | "take one more" | "noch eins" | "mach noch eins" | "noch ein foto") {
        return Some(json!({ "action": "photo" }));
    }
    static PHOTO: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:can|could|would) you |please |quickly |just |and |lets |let us |now )*(?:(?:take|snap|shoot|make|get|grab) (?:me |us )?(?P<my>a|an|another|one more|one|my|our)(?: quick| nice| new| good)* (?:(?P<sure>(?:group |family )?(?:selfie|photo|photograph)|group (?:picture|pic|shot)|webcam photo|webcam picture)|(?P<maybe>picture|pic|snapshot))|(?P<verb>photograph))",
            r"(?P<me> (?:of )?(?:me|us(?: all)?|all of us|every(?:one|body)|the group|(?:me and )?my friends(?: and me)?|myself|ourselves|my face|my outfit))?(?P<by> (?:with|by|through|using|from|on) (?:my |the |your )?(?:webcam|web cam|camera))?(?: in (?P<in>\S+(?: \S+)? seconds?))?(?: please| now)*$",
        ))
    });
    static FOTO: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:kannst|könntest) du |bitte |mal |jetzt |und )*(?:(?:mach|mache|schieß|schieße|knips|knipse|nimm)(?: mir| uns| mal| bitte| schnell| jetzt)* (?P<my>ein|noch ein|noch eins|eins)(?: neues| schnelles| kurzes)* (?:(?P<sure>selfie|(?:gruppen)?foto|gruppenbild|photo)|(?P<maybe>bild))|(?P<verb>fotografier|fotografiere|knips|knipse))",
            r"(?P<me> (?:von )?(?:mir|uns|mich|meinem gesicht))?(?P<by> (?:mit|über) (?:der |meiner |deiner )?(?:webcam|kamera))?(?: in (?P<in>\S+(?: \S+)? sekunden?))?(?: auf| machen| bitte| mal| jetzt)*$",
        ))
    });
    let c = PHOTO.captures(s).or_else(|| FOTO.captures(s))?;
    // (A picture may be one he is to paint, or one of the screen.)
    let his = c.name("me").is_some() || c.name("by").is_some() || c.name("my").is_some_and(|m| matches!(m.as_str(), "my" | "our"));
    if c.name("sure").is_none() && !his {
        return None;
    }
    let mut args = json!({ "action": "photo" });
    if let Some(seconds) = c.name("in").and_then(|m| crate::later::span_secs(m.as_str())) {
        args["seconds"] = json!(seconds);
    }
    Some(args)
}

/// "Let's play rock, paper, scissors"; "another round" and "what's the score?" right after one.
fn game(s: &str) -> Option<Value> {
    static PLAY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:hey|ok|okay|come on|so|and|now|please|jai|jay|komm|los|und|jetzt|bitte) )*(?:(?:lets|let s|let us|(?:can|could|shall|will) (?:we|you)|(?:do you |would you |i )?(?:want to|like to|d like to)|id like to|wanna|lass uns|(?:wollen|können|spielen) wir|ich (?:will|möchte)|willst du) )?",
            r"(?:(?:play|have|start|try|spiel|spiele|a|an|another|one|one more|some|eine|noch eine|mal|round|game|match|runde|of|mit dir|gegen dich|mit mir|gegen mich) )*",
            r"(?:(?:rock|stone) paper (?:and )?scissors?|paper scissors (?:and )?(?:rock|stone)|scissors paper (?:and )?(?:rock|stone)|schere stein (?:und )?papier|stein schere (?:und )?papier|schnick schnack schnuck|roshambo)",
            r"(?: (?:with|against) (?:me|you)| (?:mit|gegen) (?:mir|mich|dir|dich)| again| now| please| spielen| jai| jay| bitte)*$"
        ))
    });
    if PLAY.is_match(s) {
        return Some(json!({ "action": "game" }));
    }
    if !super::game::just_played() {
        return None;
    }
    let s = s.trim_end_matches(" please").trim_end_matches(" jai");
    match s {
        "another round" | "one more round" | "next round" | "play again" | "lets play again" | "rematch" | "i want a rematch" | "best of three" | "noch eine runde" | "revanche" | "nächste runde" => Some(json!({ "action": "game" })),
        "whats the score" | "what is the score" | "the score" | "who is winning" | "whos winning" | "whos ahead" | "who is ahead" | "wie stehts" | "wie steht es" => Some(json!({ "action": "game", "score": true })),
        _ => None,
    }
}

/// A sentence without its "in the game" or "while I play" (None: it holds none).
fn beside_the_game(s: &str) -> Option<String> {
    const WHILE_HE_PLAYS: [&str; 37] = [
        " when a game is running ", " while a game is running ", " when a game runs ", " while a game runs ", " when i play ", " when im playing ", " when i am playing ", " when im gaming ", " when gaming ",
        " out of games ", " out of my games ", " for games ", " for gaming ", " for the game ", " für spiele ", " wenn ich spiele ",
        " in games ", " in game ", " in a game ", " in the game ", " in my games ", " in my game ", " while i play ", " while im playing ", " while i am playing ", " while playing ", " while gaming ",
        " while im gaming ", " while i am gaming ", " beside a game ", " im spiel ", " in spielen ", " beim spielen ", " beim zocken ", " während ich spiele ",
        " in minecraft ", " in roblox ",
    ];
    let spaced = format!(" {s} ");
    WHILE_HE_PLAYS.iter().find(|p| spaced.contains(**p)).map(|p| spaced.replacen(p, " ", 1).trim().to_string())
}

/// "Disable gestures while I play" is a setting of the hands: no order until he has played, and no rule for
/// the moment a game starts.
pub(crate) fn hands_in_games(text: &str) -> bool {
    while_playing(&Said::of(&crate::intents::normalize_phrase(text))).is_some()
}

/// "Turn on hand control in games", "deactivate game mode": whether his hands steer while he
/// plays, too (a game in front keeps them out otherwise).
fn while_playing(said: &Said) -> Option<Value> {
    // ("Do my hands work in games, too?", a bare "hand control in games": `question` answers.)
    let asks = said.begins(&["do", "does", "did", "is", "are", "was", "were", "will", "has", "have", "can i", "dont you", "dont my", "ist", "sind", "war", "hast", "wird", "werden", "kann ich", "funktioniert", "funktionieren", "geht", "gehen"]) && !said.begins(&["do not"]);
    let told = said.any(&["turn", "switch", "enable", "disable", "activate", "deactivate", "let", "allow", "forbid", "schalt", "schalte", "aktiviere", "deaktiviere", "lass", "erlaube", "erlaub", "verbiete", "on", "off", "an", "ein", "aus", "too", "auch"])
        || said.begins(&["use", "read", "track", "keep", "control", "i want", "i dont want", "i wanna", "i would like", "id like", "dont", "do not", "stop", "never", "ich will", "ich möchte", "nutze", "benutze", "lies", "erkenne"]);
    const OFF: [&str; 21] = ["off", "out", "forbid", "verbiete", "aus", "disable", "deactivate", "dont", "not", "no", "never", "stop", "leave", "end", "quit", "exit", "nicht", "keine", "deaktiviere", "beende", "stopp"];

    let hands = said.any(&["hand", "hands", "gestures", "gesten", "hände", "handsteuerung", "gestensteuerung", "handgesten"])
        && said.any(&["turn", "switch", "control", "use", "let", "read", "reading", "track", "tracking", "steer", "work", "keep", "enable", "disable", "activate", "deactivate", "gestures", "gesten", "nutze", "benutze", "benutzen", "nutzen", "steuern", "lass", "lies", "erkenne", "handsteuerung", "gestensteuerung"])
        && !said.any(&["how", "what", "why", "wie", "was", "warum"]) && !said.begins(&["when do", "when does", "when will", "when can", "when is", "when are"]);
    let there = || beside_the_game(said.s).is_some() || said.holds(&["control games", "control my games", "control the game", "control this game", "control minecraft", "control roblox"]);
    if said.words.len() <= 10 && hands && (told || asks) && there() {
        return Some(if asks { json!({ "action": "hand", "games": true }) } else { json!({ "action": "gestures", "in_games": !said.any(&OFF) }) });
    }
    let mode = said.holds(&["game mode", "gamemode", "spielmodus", "spielemodus"]) && said.words.len() <= 6 && !said.any(&["is", "are", "in", "what", "whats", "my", "ist", "windows", "minecraft"]);
    if mode && (said.any(&OFF) || said.any(&["on", "an", "ein", "activate", "enable", "start", "enter", "aktiviere", "starte"])) {
        return Some(json!({ "action": "gestures", "in_games": said.any(&OFF) }));
    }
    None
}

/// Orders to watch, to stop, to share the camera, to follow hands and to learn faces.
fn order(s: &str) -> Option<Value> {
    // "Activate my room camera and show it to me": he watches, and his window opens.
    static SHOWN: LazyLock<Regex> = LazyLock::new(|| {
        re("^(?P<first>.+?) (?:and|then|und|dann)(?: then| dann)? \
            (?:show (?:it|me|that|them)(?: to me| it| that| what you see| the (?:camera|picture|video|view|window|feed))?|open (?:it|the (?:window|view))|let me see(?: it| that| what you see)?|\
            zeige? (?:(?:sie|es|das|die kamera|das bild)(?: mir)?|mir(?: sie| es| das| was du siehst| die kamera| das bild)?)(?: an)?|öffne (?:sie|das fenster))\
            (?: on (?:my|the|this) screen| auf (?:dem|meinem) bildschirm)?$")
    });
    if let Some(mut args) = SHOWN.captures(s).and_then(|found| order(&found["first"])).filter(|args| args["action"] == "watch") {
        args["show"] = true.into();
        return Some(args);
    }
    if let Some(args) = game(s) {
        return Some(args);
    }
    if let Some(args) = photo(s) {
        return Some(args);
    }
    let said = Said::of(s);
    let does = |action: &str| Some(json!({ "action": action }));
    if unwatched(&said) {
        return does("stop");
    }
    if let Some(asked) = about_one(s) {
        return Some(asked);
    }
    if let Some(gesture) = taught(s) {
        return Some(gesture);
    }
    if let Some(args) = while_playing(&said) {
        return Some(args);
    }
    if new_gesture(&said) {
        return does("teach_gesture");
    }
    if let Some(args) = where_he_points(&said) {
        return Some(args);
    }
    let by_hand = said.holds(&["with my hand", "with hand", "with gestures", "mit der hand", "mit meiner hand", "mit meinen händen", "mit den händen", "mit gesten", "mit handgesten"]) && said.any(&["control", "steuern", "steuer", "steuere", "steuerung", "bedienen"]) && !said.any(&["game", "spiel", "robot", "drone", "drohne"]);
    // (His own gestures. A nice gesture of someone's is none of them, nor are the mouse's. "Is hand
    // control on?" is for `question`, "is there a list of gestures?" is not.)
    if (said.any(&["there"]) || !said.begins(&["is", "are", "ist", "sind"])) && (by_hand || (said.any(&["gestures", "gesten", "gestensteuerung", "handsteuerung", "handgesten"]) || said.holds(&["hand control", "hand gesture", "gesture control"])) && !said.any(&["touchpad", "browser", "firefox", "krita", "trackpad", "touchscreen", "mouse", "maus", "phone", "handy"])) {
        let set = |on: bool| Some(json!({ "action": "gestures", "on": on }));
        let short = |ends: &[&str], begins: &[&str]| said.words.len() <= 6 && (said.words.last().is_some_and(|w| ends.contains(w)) || said.begins(begins));
        let asks = said.any(&["what", "which", "whats", "show", "list", "explain", "how", "there", "know", "kennst", "welche", "was", "zeig", "zeige", "erklär", "erkläre", "wie", "gibt"])
            || said.any(&["edit", "change", "customise", "customize", "configure", "adjust", "open", "manage", "bearbeite", "bearbeiten", "ändere", "ändern", "anpassen", "einstellen", "öffne", "verwalte"]);
        let ours = said.any(&["you", "i", "me", "my", "there", "your", "work", "available", "du", "ich", "mir", "meine", "gibt", "deine", "funktioniert", "funktionieren"]);
        return if by_hand && said.any(&["dont", "not", "stop", "nicht"]) || short(&["off", "aus", "ausschalten", "abschalten", "deaktivieren"], &["turn off", "switch off", "disable", "deactivate", "stop", "no more", "more", "deaktiviere", "deaktivier", "stoppe", "stopp"]) {
            set(false)
        } else if by_hand || short(&["on", "an", "ein", "einschalten", "anschalten", "aktivieren"], &["turn on", "switch on", "enable", "activate", "start", "use", "aktiviere", "aktivier", "starte"]) {
            set(true)
        } else if said.words.len() <= 2 || asks && (said.words.len() <= 4 || said.words.len() <= 9 && ours) {
            does("gesture_list")
        } else {
            None
        };
    }
    // "Don't pause my videos when I leave": what he does unasked ends on a word.
    if let Some((super::Event::Leave(None), what)) = super::Event::at_the_end(s) {
        let what = Said::of(what);
        if what.any(&["video", "videos", "movie", "movies", "film", "filme"]) && what.any(&["pause", "pausing", "stop", "stopping", "pausiere", "pausier", "stopp", "stoppe"]) {
            let off = what.any(&["dont", "not", "never", "nicht", "nie"]) || what.begins(&["stop pausing"]);
            return Some(json!({ "action": "videos", "on": !off }));
        }
    }
    if let Some(on) = switched(&said) {
        return does(if on { "watch" } else { "stop" });
    }
    if watched(s) {
        return does("watch");
    }
    let camera = said.any(&["camera", "webcam", "cam", "kamera"]);
    if camera && !said.any(&["screen", "bildschirm", "photo", "picture"]) {
        let others = said.any(&["discord", "zoom", "teams", "obs", "browser", "programs", "apps", "programme", "programmen", "programs", "others"]);
        let share = said.any(&["share", "teile", "teil", "teilen", "freigeben"]);
        let too = others && (said.any(&["use", "work", "works", "open", "nutzen", "benutzen", "verwenden", "funktioniert", "lass", "let", "make"]));
        if (share && (others || said.words.len() <= 4)) || too {
            return does("share");
        }
    }
    for (before, after) in [
        ("remember this person as ", ""), ("remember this face as ", ""), ("learn this face as ", ""), ("learn this person as ", ""), ("remember him as ", ""), ("remember her as ", ""), ("remember them as ", ""),
        ("learn ", "s face"), ("remember ", "s face"), ("this is ", " remember his face"), ("this is ", " remember her face"), ("this is ", " remember their face"), ("this is ", " remember this face"), ("this is ", " remember him"), ("this is ", " remember her"), ("this is ", " remember them"),
        ("merk dir diese person als ", ""), ("merke dir diese person als ", ""), ("merk dir dieses gesicht als ", ""), ("merk dir das gesicht von ", ""), ("lern das gesicht von ", ""),
        ("das ist ", " merk dir sein gesicht"), ("das ist ", " merk dir ihr gesicht"), ("das ist ", " merk dir das gesicht"),
    ] {
        if let Some(name) = s.strip_prefix(before).and_then(|rest| rest.strip_suffix(after)).map(str::trim) {
            let name = ["my friend ", "mein freund ", "meine freundin "].iter().find_map(|friend| name.strip_prefix(friend)).unwrap_or(name);
            if !name.is_empty() && name.split_whitespace().count() <= 2 && !matches!(name, "my" | "your" | "this" | "his" | "her") {
                return Some(json!({ "action": "learn", "target": name }));
            }
        }
    }
    if said.is(&["remember my face", "learn my face", "learn your face", "memorize my face", "memorise my face", "save my face", "remember what i look like", "learn what i look like", "remember how i look", "merk dir mein gesicht", "merke dir mein gesicht", "lern mein gesicht", "lerne mein gesicht", "speicher mein gesicht", "merk dir wie ich aussehe"]) {
        return Some(json!({ "action": "learn", "target": ME }));
    }
    // "Person one is me": as his window names whom it does not know.
    let me = s.strip_prefix("person ").and_then(|rest| rest.strip_suffix(" is me").or_else(|| rest.strip_suffix(" bin ich"))).or_else(|| s.strip_prefix("im person ")).or_else(|| s.strip_prefix("ich bin person "));
    if me.is_some_and(|number| number.split(' ').count() == 1) || super::is_open() && said.is(&["thats me", "that is me", "this is me", "das bin ich"]) {
        return Some(json!({ "action": "learn", "target": ME }));
    }
    if said.is(&["forget my face", "delete my face", "vergiss mein gesicht", "lösch mein gesicht", "lösche mein gesicht"]) {
        return Some(json!({ "action": "unlearn", "target": ME }));
    }
    if let Some(name) = s.strip_prefix("forget ").and_then(|rest| rest.strip_suffix("s face")).or_else(|| s.strip_prefix("vergiss das gesicht von ")) {
        return Some(json!({ "action": "unlearn", "target": name.trim() }));
    }
    let action = match s {
        "open room camera" | "open the room camera" | "open camera setup" | "open room camera settings" | "open the camera settings" | "open camera settings" | "set up the camera" | "set up my camera" | "open tapo settings"
        | "öffne die raumkamera" | "öffne die kameraeinstellungen" | "kamera einrichten" => "setup",
        "start watching" | "i want you to watch" | "start watching again" | "keep watching" | "keep watching while im gone" | "keep watching while im away" | "always watch" | "you can watch" | "you can watch again" | "you can start watching" | "you can look again" | "start observing" | "open your eyes"
        | "schau wieder" | "augen auf" | "öffne deine augen" | "mach die augen auf" | "fang an zu beobachten" => "watch",
        "stop watching" | "stop watching the room" | "stop watching my desk" | "stop looking at my desk" | "stop looking at me" | "stop looking at my room" | "stop looking at the desk" | "dont watch" | "dont look" | "you can stop watching" | "stop observing" | "stop observing the room" | "stop spying" | "look away" | "close your eyes" | "shut your eyes" | "give me some privacy" | "give me privacy" | "i want privacy" | "i need privacy" | "i need some privacy"
        | "hör auf zu beobachten" | "hoer auf zu beobachten" | "schau mir nicht zu" | "schau mir nicht mehr zu" | "schau mich nicht an" | "schau mich nicht mehr an" | "schau weg" | "guck weg" | "augen zu" | "mach die augen zu" | "schließ die augen" | "schließe deine augen" => "stop",
        "show the desk view" | "show me the desk view" | "show my desk" | "show me my desk" | "open the desk view" | "zeig mir meinen schreibtisch" | "show the camera preview" | "show my camera feed" | "show me my camera feed" | "show the camera feed" | "show the room camera" | "show me the room camera" | "show my room camera" | "show me my room camera" | "show me your room camera" | "open your camera" | "show your camera" | "show me your camera" | "öffne deine kamera" | "zeig mir deine kamera" | "show the tapo camera" | "show tapo" | "show me what you see" | "show me what you can see" | "show what you see"
        | "zeig mir die kamera" | "zeig die raumkamera" | "zeig mir was du siehst" => "preview",
        "hide the camera preview" | "hide camera preview" | "close your camera" | "hide your camera" | "schließ deine kamera" | "hide the room camera" | "minimize the camera" | "close the room camera" | "close room camera" | "kamera ausblenden" | "schließ die raumkamera" => "hide",
        "forget object locations" | "clear object locations" | "forget where you saw things" | "vergiss die objektpositionen" => "clear_locations",
        "forget what you saw" | "forget what you have seen" | "forget everything you saw" | "delete what you saw" | "clear your camera memory" | "vergiss was du gesehen hast" => "forget",
        "stop following" | "stop following me" | "stop tracking" | "stop highlighting" | "remove the box" | "clear the highlight" | "remove the highlight" | "hide the highlight" | "turn off the highlight" | "stop the highlight" | "clear that highlight" | "take the highlight away" | "clear the box" | "stop moving the camera" | "stop looking" | "stop the search" | "folge mir nicht mehr" | "kamera anhalten" => "manual",
        "are you watching" | "are you watching me" | "are you still watching" | "are you still watching me" | "are you observing me" | "is the camera watching me" | "is the webcam watching me" | "room camera status" | "camera status" | "is the room camera on" | "beobachtest du mich" | "beobachtest du mich noch" | "schaust du mir zu" => "status",
        "show both cameras" | "show me my cameras" | "show me my camera feeds" | "show my cameras" | "zeig mir meine kameras" | "zeig mir beide kameras" => {
            return Some(json!({ "action": "preview", "overview": true }));
        }
        _ => return None,
    };
    does(action)
}

// ---------------------------------------------------------------------------- his gestures ----

/// A word about what his hands do.
#[derive(Clone, Copy)]
enum Word {
    /// He moves them. `true`: it is his hand by that word alone ("i swipe left").
    Moves(bool),
    Shows,
    Sign(Sign),
    /// Both hands show it.
    Twice(Sign),
    /// The verb and the sign in one: "i pinch".
    Does(Sign),
    /// To the left, right, up or down.
    To(usize),
    Hand,
    Both,
    Between,
}

const WAYS: [Way; 4] = [Way::Left, Way::Right, Way::Up, Way::Down];

const HANDS: &[(Word, &[&str])] = &[
    (Word::Moves(true), &["swipe", "wipe", "wave", "wische", "wisch", "streiche", "winke"]),
    (Word::Moves(false), &["move", "bewege", "beweg", "schiebe", "ziehe"]),
    (Word::Shows, &["make", "show", "give", "do", "form", "hold up", "hold", "raise", "lift", "put up", "put", "use", "mache", "mach", "zeige", "zeig", "gebe", "forme", "hebe", "halte", "hochhalte", "hochhebe", "balle"]),
    (Word::Does(Sign::Pinch), &["pinch", "pinch my fingers", "pinch my thumb and first finger", "pinch my thumb and index finger", "kneife"]),
    (Word::Does(Sign::PinchMiddle), &["pinch with my middle finger", "pinch my thumb and middle finger"]),
    (Word::Does(Sign::Point), &["point", "point up", "point upwards", "point with my finger", "nach oben zeige"]),
    (Word::Does(Sign::Fist), &["clench my fist", "clench a fist", "close my hand", "close my fist", "die hand schließe", "meine hand schließe"]),
    (Word::Does(Sign::Palm), &["open my hand", "open my fist", "die hand öffne", "meine hand öffne"]),
    (Word::Does(Sign::ThumbUp), &["put my thumb up", "den daumen hebe", "den daumen hochhalte", "den daumen hochhebe"]),
    (Word::Does(Sign::ThumbDown), &["put my thumb down", "den daumen senke"]),
    (Word::Sign(Sign::Palm), &["five fingers", "fünf finger", "fünf fingern", "open hand", "open palm", "flat hand", "palm", "offene hand", "offenen hand", "flache hand", "flachen hand", "handfläche"]),
    (Word::Sign(Sign::Fist), &["fist", "closed hand", "faust", "geschlossene hand", "geschlossenen hand"]),
    (Word::Sign(Sign::Point), &["one finger", "first finger", "index finger", "pointing finger", "finger", "zeigefinger", "ein finger", "einen finger", "einem finger"]),
    (Word::Sign(Sign::Two), &["two fingers", "peace sign", "victory sign", "zwei finger", "zwei fingern", "peace zeichen", "victory zeichen"]),
    (Word::Sign(Sign::Three), &["three fingers", "drei finger", "drei fingern"]),
    (Word::Sign(Sign::Four), &["four fingers", "vier finger", "vier fingern"]),
    (Word::Sign(Sign::Little), &["little finger", "pinky", "pinky finger", "kleiner finger", "kleinen finger", "kleinem finger"]),
    (Word::Sign(Sign::Grip), &["thumb and two fingers", "daumen und zwei finger", "daumen und zwei fingern"]),
    (Word::Sign(Sign::Corner), &["l sign", "l shape", "l with my hand", "l zeichen"]),
    (Word::Sign(Sign::Pinch), &["pinch", "pinch gesture"]),
    (Word::Sign(Sign::Ok), &["ok sign", "okay sign", "ok hand sign", "okay hand sign", "ok gesture", "okay gesture", "ok zeichen", "okay zeichen"]),
    (Word::Sign(Sign::ThumbUp), &["thumbs up", "thumb up", "daumen hoch", "daumen nach oben"]),
    (Word::Sign(Sign::ThumbDown), &["thumbs down", "thumb down", "daumen runter", "daumen nach unten"]),
    (Word::Sign(Sign::Rock), &["rock sign", "metal sign", "horns", "devil horns", "rock zeichen", "metal zeichen", "pommesgabel"]),
    (Word::Sign(Sign::Call), &["phone sign", "call sign", "call me sign", "shaka sign", "telefon zeichen", "telefonzeichen", "anruf zeichen"]),
    (Word::Sign(Sign::Own1), &["sign 1", "sign one", "zeichen 1", "zeichen eins"]),
    (Word::Sign(Sign::Own2), &["sign 2", "sign two", "zeichen 2", "zeichen zwei"]),
    (Word::Sign(Sign::Own3), &["sign 3", "sign three", "zeichen 3", "zeichen drei"]),
    (Word::Sign(Sign::Own4), &["sign 4", "sign four", "zeichen 4", "zeichen vier"]),
    (Word::Sign(Sign::Own5), &["sign 5", "sign five", "zeichen 5", "zeichen fünf"]),
    (Word::Sign(Sign::Own6), &["sign 6", "sign six", "zeichen 6", "zeichen sechs"]),
    (Word::Sign(Sign::Own7), &["sign 7", "sign seven", "zeichen 7", "zeichen sieben"]),
    (Word::Sign(Sign::Own8), &["sign 8", "sign eight", "zeichen 8", "zeichen acht"]),
    (Word::Twice(Sign::Fist), &["two fists", "both fists", "zwei fäuste", "beide fäuste"]),
    (Word::Twice(Sign::ThumbUp), &["two thumbs up", "both thumbs up", "beide daumen hoch"]),
    (Word::Twice(Sign::Palm), &["both hands", "both my hands", "beide hände"]),
    (Word::To(0), &["left", "to the left", "links", "nach links"]),
    (Word::To(1), &["right", "to the right", "rechts", "nach rechts"]),
    (Word::To(2), &["up", "upwards", "upward", "nach oben", "hoch"]),
    (Word::To(3), &["down", "downwards", "downward", "nach unten", "runter"]),
    (Word::Both, &["with both hands", "with two hands", "mit beiden händen", "mit zwei händen"]),
    (Word::Hand, &["hand", "my hand", "the hand", "with my hand", "with one hand", "die hand", "meine hand", "mit der hand", "mit meiner hand", "to the camera", "at the camera", "into the camera", "in the air", "in die kamera", "in der luft"]),
    (Word::Between, &["a", "an", "the", "my", "you", "with", "to", "ein", "eine", "einen", "einer", "das", "die", "den", "der", "dir", "mit", "meine", "meinen", "meiner", "nach"]),
];

/// `s` after `phrase`, if it begins with it and that ends where a word does.
fn after<'a>(s: &'a str, phrase: &str) -> Option<&'a str> {
    s.strip_prefix(phrase).filter(|rest| rest.is_empty() || rest.starts_with(' ')).map(str::trim_start)
}

/// One thing his hands do, in his words ("swipe left with two fingers", "eine faust mache"), and
/// what he says after it. `before`: the step it comes after ("… and then right", "… then a fist").
fn step<'a>(s: &'a str, before: Option<&Step>) -> Option<(Step, &'a str)> {
    let mut rest = ["i ", "ich "].iter().find_map(|me| s.strip_prefix(me)).unwrap_or(s);
    let (mut verb, mut sign, mut to) = (None, None, None);
    let (mut hand, mut both, mut end) = (false, false, s);
    loop {
        let found = HANDS.iter().flat_map(|(word, phrases)| phrases.iter().filter_map(|p| Some((p.len(), *word, after(rest, p)?))));
        // (The longest fits best. "Pinch" alone is the verb where there is none yet, else the sign.)
        let Some((_, word, next)) = found.max_by_key(|(long, word, _)| (*long, verb.is_none() == matches!(word, Word::Does(_)))) else { break };
        match word {
            Word::Between => {
                rest = next;
                continue;
            }
            // (A second verb, sign or side begins the order: "… a fist, show me the weather".)
            Word::Moves(_) | Word::Shows if verb.is_some() => break,
            Word::Does(_) if verb.is_some() || sign.is_some() => break,
            Word::Sign(_) | Word::Twice(_) if sign.is_some() => break,
            Word::To(_) if to.is_some() || matches!(verb, Some(Word::Shows)) => break,
            Word::Moves(_) | Word::Shows => verb = Some(word),
            Word::Does(shown) => (verb, sign) = (Some(Word::Shows), Some(shown)),
            Word::Sign(shown) => sign = Some(shown),
            Word::Twice(shown) => (sign, both) = (Some(shown), true),
            Word::To(side) => to = Some(side),
            Word::Both => both = true,
            Word::Hand => hand = true,
        }
        (rest, end) = (next, next);
    }
    let same = before.filter(|_| verb.is_none());
    let verb = verb.or(same.and(to).map(|_| Word::Moves(true))).or(same.and(sign).map(|_| Word::Shows))?;
    let way = match (verb, to) {
        (Word::Moves(swipes), Some(side)) if swipes || hand || sign.is_some() => WAYS[side].clone(),
        (Word::Moves(_), None) if sign.is_some() => Way::Free,
        (Word::Shows, None) => Way::Still,
        _ => return None,
    };
    let palm = (hand || way != Way::Still).then_some(Sign::Palm);
    let other = if both { None } else { same.filter(|_| sign.is_none()).and_then(|step| step.other) };
    let hand = sign.or(same.map(|step| step.hand)).or(palm)?;
    Some((Step { other: both.then_some(hand).or(other), ..Step::new(hand, way) }, end))
}

/// What his hands do one after the other, in his words, and what he says after it.
#[cfg(test)]
#[test]
fn a_new_gestures_order_may_end_in_ing() {
    for (said, order) in [
        ("make a new gesture for pausing the music", "pause the music"),
        ("create a gesture for opening discord", "open discord"),

        ("make a gesture that opens discord", "open discord"),
        ("add a gesture for muting discord", "mute discord"),
    ] {
        assert_eq!(taught(said).map(|a| a["order"].clone()), Some(json!(order)), "{said}");
    }
}

/// "What does the fist do?", "delete the gesture for mute", "hand control is too fast".
fn about_one(s: &str) -> Option<Value> {
    static DOES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what does|what do|was macht|was machen) (?:the |my |a |an |die |der |das |meine |mein )?(.+?)(?: gesture| sign| geste)?(?: do| mean)?$"));
    static GONE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:delete|remove|forget|erase|get rid of|lösche?|entferne?|vergiss) (?:the |my |die |meine )?(?:(?:hand )?(?:gesture|geste) (?:for|that|which|to|with|für|mit) (?:the |my |die |das |den )?(?P<a>.+)|(?P<b>.+?) gesture|geste (?P<c>.+))$")
    });
    static PACE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:the |my |die |der )?(?:hand (?:control|pointer|mouse|cursor)|handsteuerung|gesture control|gestures|handzeiger)(?: is| are| ist| moves)? (?:(?:way|much|a bit|a little|viel|etwas) )?(?:too |zu )(?P<too>fast|slow|sensitive|quick|schnell|langsam|empfindlich)",
            r"|(?:make|turn|set|mach|mache) (?:the |my |die |den )?(?:hand (?:control|pointer|mouse|cursor)|handsteuerung|gesture control|handzeiger) (?:(?:a bit|a little|much|etwas|viel) )?(?P<way>faster|slower|more sensitive|less sensitive|schneller|langsamer|empfindlicher))$"
        ))
    });
    if let Some(c) = PACE.captures(s) {
        let faster = match (c.name("too"), c.name("way")) {
            (Some(too), _) => matches!(too.as_str(), "slow" | "langsam"),
            (_, Some(way)) => !matches!(way.as_str(), "slower" | "less sensitive" | "langsamer"),
            _ => return None,
        };
        return Some(json!({ "action": "gestures", "pace": if faster { "faster" } else { "slower" } }));
    }
    if let Some(c) = GONE.captures(s) {
        let of = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str();
        if matches!(of, "this" | "that" | "it") {
            return None;
        }
        return Some(json!({ "action": "forget_gesture", "gesture": of }));
    }
    let of = DOES.captures(s)?.get(1)?.as_str().to_string();
    shown_by(&of).map(|_| json!({ "action": "gesture_list", "gesture": of }))
}

/// The sign or the movement these words name ("fist", "swipe left with two fingers").
pub(super) fn shown_by(of: &str) -> Option<Vec<Step>> {
    [format!("i show {of}"), format!("i {of}"), format!("i make a {of}"), format!("ich mache eine {of}")].iter().find_map(|said| {
        let (first, rest) = step(said, None)?;
        if rest.is_empty() {
            return Some(vec![first]);
        }
        gesture(said).filter(|(_, rest)| rest.is_empty()).map(|(steps, _)| steps)
    })
}

pub(super) fn gesture(s: &str) -> Option<(Vec<Step>, &str)> {
    let (first, mut rest) = Some(s).filter(|s| s.starts_with("i ") || s.starts_with("ich ")).and_then(|s| step(s, None))?;
    let mut steps = vec![first];
    while steps.len() < MOST {
        let next = ["and then ", "then ", "and ", "und dann ", "dann ", "und "].iter().find_map(|and| rest.strip_prefix(and)).and_then(|s| step(s, steps.last()));
        let Some((next, after)) = next else { break };
        steps.push(next);
        rest = after;
    }
    // (The open hand alone takes hold of the PC.)
    (steps != [PALM]).then_some((steps, rest))
}

const PALM: Step = Step::new(Sign::Palm, Way::Still);

/// "I hold up my hand": how he takes hold of the PC, and what he says after it.
pub(super) fn takes_hold(s: &str) -> Option<&str> {
    Some(s).filter(|s| s.starts_with("i ") || s.starts_with("ich ")).and_then(|s| step(s, None)).filter(|(step, _)| *step == PALM).map(|(_, rest)| rest)
}

/// What a gesture is to do, in his words: something it does by itself, or an order of his that he
/// can carry out. `way`: how the gesture ends (None: not known yet).
pub(super) fn deed(order: &str, way: Option<&Way>) -> Option<Deed> {
    let order = order.trim();
    let bare = ["do a ", "make a ", "do ", "mach einen ", "mache einen ", "mach ", "a "].iter().find_map(|p| order.strip_prefix(p)).unwrap_or(order);
    let own = match bare {
        "nothing" | "nothing at all" | "nichts" | "gar nichts" => return Some(Deed::Nothing),
        "click" | "left click" | "klick" | "klicke" | "linksklick" => Some(Deed::Click),
        "double click" | "doppelklick" | "doppelklicke" => Some(Deed::DoubleClick),
        "right click" | "rechtsklick" | "rechtsklicke" => Some(Deed::RightClick),
        "pause or play" | "play or pause" => Some(Deed::PlayPause),
        "next song" | "next track" | "nächstes lied" | "nächster song" => Some(Deed::Next),
        "previous song" | "previous track" | "voriges lied" => Some(Deed::Previous),
        "say yes" | "sag ja" => Some(Deed::Yes),
        "say no" | "sag nein" => Some(Deed::No),
        "scroll" | "scrolling" | "scrolle" | "scrollen" => Some(if way.is_some_and(|way| Deed::Page.suits(way)) { Deed::Page } else { Deed::Scroll }),
        "scroll a page" | "scroll one page" | "turn the page" | "scrolle eine seite" | "blättere" | "blättere um" => Some(Deed::Page),
        "move the window aside" | "move windows aside" | "push the window away" | "move the window out of the way" | "schieb das fenster weg" | "schiebe das fenster weg" | "schieb das fenster zur seite"
        | "schiebe das fenster zur seite" => Some(Deed::Aside),
        "drag" | "drag and drop" => Some(Deed::Drag),
        "volume" | "the volume" | "change the volume" | "control the volume" | "ändere die lautstärke" | "die lautstärke" => Some(Deed::Volume),
        "move the mouse" | "move my mouse" | "move the pointer" | "move the cursor" | "control the mouse" | "bewege die maus" => Some(Deed::Pointer),
        "move the window" | "move windows" | "carry the window" | "bewege das fenster" => Some(Deed::Window),
        "zoom" | "zoom the window" | "resize the window" | "resize windows" | "make the window bigger or smaller" => Some(Deed::Size),
        _ => None,
    };
    // (Some go along with the hand, the others happen at once: a fist cannot scroll.)
    if let Some(own) = own.filter(|deed| way.is_none_or(|way| deed.suits(way))) {
        return Some(own);
    }
    // (Where he does it, and that is not before the camera: "when I swipe left on my phone …".)
    const WHERE: [&str; 17] = ["on", "in", "at", "to", "over", "across", "left", "right", "up", "down", "auf", "im", "am", "über", "nach", "links", "rechts"];
    let elsewhere = order.split(' ').next().is_some_and(|word| WHERE.contains(&word));
    let carried = || !crate::kit_notes::is_tell_me(order) && (crate::ear::is_order(order) || crate::system_power::power_request(order).is_some());
    (!way.is_some_and(Way::follows) && !elsewhere && carried()).then(|| Deed::Order(order.into()))
}

/// What he says after a gesture he is only about to show: "i do this …", "i draw a heart …".
fn shown(s: &str) -> Option<&str> {
    const THIS: [&str; 16] = [
        "i do this", "i do that", "i do this gesture", "i do this sign", "i make this gesture", "i make this sign", "i show you this", "i show this", "i show you this gesture", "i show this gesture", "i move my hand like this", "i move my hands like this",
        "ich das mache", "ich das hier mache", "ich diese geste mache", "ich dieses zeichen mache",
    ];
    if let Some((_, rest)) = THIS.iter().filter_map(|p| Some((p.len(), after(s, p)?))).max_by_key(|(long, _)| *long) {
        return Some(rest);
    }
    // (The shape is one word: "a big heart", "the letter z".)
    let (german, s) = after(s, "i draw").map(|rest| (false, rest)).or_else(|| after(s, "ich").map(|rest| (true, rest)))?;
    let past = |s: &'_ str, words: &[&str]| words.iter().find_map(|word| after(s, word)).map_or(0, |rest| s.len() - rest.len());
    let s = &s[past(s, &["a", "an", "the", "ein", "eine", "einen", "das", "den"])..];
    let s = &s[past(s, &["letter", "big", "small", "buchstaben", "großen", "großes", "kleinen", "kleines"])..];
    let (shape, rest) = s.split_once(' ').unwrap_or((s, ""));
    if shape.is_empty() || ["picture", "card", "map", "blank", "bild", "karte"].contains(&shape) {
        return None;
    }
    let rest = after(rest, "in the air").or_else(|| after(rest, "in die luft")).unwrap_or(rest);
    if german { after(rest, "zeichne").or_else(|| after(rest, "male")) } else { Some(rest) }
}

/// "When I make a fist, open Spotify", "öffne Spotify, wenn ich nach links wische", "when I do
/// this, lock the PC": a gesture of his, by its words or to be shown, and what it does.
fn taught(s: &str) -> Option<Value> {
    const WHEN: [&str; 12] = ["every time that ", "every time ", "each time ", "as soon as ", "whenever ", "when ", "if ", "jedes mal wenn ", "immer wenn ", "wenn ", "sobald ", "falls "];
    /// The gesture in his words (None: he is about to show it) and what he says after it.
    fn read(said: &str) -> Option<(Option<&str>, &str)> {
        // (The open hand too, though it can mean nothing else: he is told so. And the one he has
        // just shown, by no word of its own.)
        match gesture(said).map(|(_, rest)| rest).or_else(|| takes_hold(said)).or_else(|| after(said, super::NEW)) {
            Some(rest) => Some((Some(said[..said.len() - rest.len()].trim_end()), rest)),
            None => shown(said).map(|rest| (None, rest)),
        }
    }
    // "Make a gesture that opens Discord": he is about to show it.
    static MADE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:i want to|i would like to|id like to|lets|let me|can i|help me) )?(?:make|create|add|teach you|learn|show you|record|set up) (?:me )?(?:a|an|my|another) (?:(?:new|own|custom) )*(?:hand gesture|hand sign|gesture) (?:that|which|to|for) (?:will |should |can )?(.+)$"));
    if let Some(c) = MADE.captures(s) {
        // ("… that opens Discord", "… for opening Discord".)
        let (first, rest) = c[1].split_once(' ').unwrap_or((&c[1], ""));
        let plain = |end: &str| first.strip_suffix(end).map(|stem| format!("{stem} {rest}").trim_end().to_string());
        // ("Pausing" is pause, "skipping" is skip, "opening" is open: the first of them that is an order.)
        let ing = plain("ing");
        let e = ing.as_ref().map(|order| order.replacen(' ', "e ", 1));
        let once = ing.as_ref().and_then(|order| {
            let (stem, rest) = order.split_once(' ')?;
            let mut end = stem.chars().rev();
            (end.next() == end.next() && !stem.ends_with('l')).then(|| format!("{} {rest}", &stem[..stem.len() - 1]))
        });
        let order = [Some(c[1].to_string()), plain("s"), plain("es"), e, once, ing].into_iter().flatten().find(|order| deed(order, None).is_some())?;
        return Some(json!({ "action": "teach_gesture", "order": order }));
    }
    // "Let me show you my right click": his own hand for something his gestures do.
    static MINE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:let me|i want to|i will|ill|can i|ich will|ich möchte|lass mich) )?(?:show you|teach you|learn|ich zeig dir|ich zeige dir|zeig ich dir|dir|lern|lerne) (?:my|how i|how to|how i do a|how i do the|mein|meine|meinen|wie ich|wie ich einen) (.+?)(?: gesture| mache| zeigen| beibringen)*$"));
    if let Some(does) = MINE.captures(s).and_then(|c| deed(&c[1], None).map(|does| (c[1].to_string(), does))).filter(|(_, does)| !matches!(does, Deed::Order(_) | Deed::Nothing)).map(|(order, _)| order) {
        return Some(json!({ "action": "teach_gesture", "order": does }));
    }
    // "Change the fist gesture to pause the music."
    static CHANGED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:change|set|switch|make|let) (?:the |my )?(.+?) (?:gesture|sign) (?:to |do )?(.+)$"));
    if let Some(c) = CHANGED.captures(s) {
        let shows = if step(&c[1], None).is_some() { "" } else { "show " };
        return taught(&format!("when i {shows}{} {}", &c[1], &c[2]));
    }
    let (said, mut order) = match WHEN.iter().find_map(|when| s.strip_prefix(when)) {
        Some(said) => read(said)?,
        None => WHEN.iter().find_map(|when| {
            let (order, said) = s.rsplit_once(&format!(" {when}"))?;
            read(said).filter(|(_, rest)| rest.is_empty()).map(|(said, _)| (said, order))
        })?,
    };
    while let Some(rest) = ["and ", "then ", "you should ", "it should ", "it shall ", "please ", "just ", "und ", "dann ", "sie soll ", "bitte "].iter().find_map(|lead| order.strip_prefix(lead)) {
        order = rest;
    }
    // (Only what he can carry out: "when I swipe left nothing happens" is talk.)
    let way = said.and_then(gesture).and_then(|(steps, _)| steps.last().map(|last| last.way.clone()));
    deed(order, way.as_ref())?;
    let mut args = json!({ "action": "teach_gesture", "order": order });
    if let Some(said) = said {
        args["gesture"] = said.into();
    }
    Some(args)
}

/// "Let me show you a new gesture", "learn a new gesture", "neue Geste".
fn new_gesture(said: &Said) -> bool {
    said.words.len() <= 11
        && said.any(&["gesture", "geste", "handgeste"])
        && !said.any(&["touchpad", "trackpad", "mouse", "maus", "nice", "schöne", "what", "which", "was", "welche", "when", "if", "wenn"])
        && !said.holds(&["show me", "zeig mir", "zeige mir"])
        && (said.any(&["learn", "add", "create", "record", "teach", "lern", "lerne", "erstelle", "erstellen", "beibringen", "beibringe", "hinzu"]) || said.any(&["new", "another", "own", "custom", "neue", "weitere", "eigene"]) && (said.words.len() <= 3 || said.any(&["make", "show", "mach", "machen", "zeig", "zeige", "zeigen"])) || said.holds(&["make a gesture", "show you a gesture", "mache eine geste", "zeig dir eine geste", "zeige dir eine geste"]))
}

/// What lies about in a room without a name among the detector's things.
const UNNAMED: [(&str, &str); 22] = [
    ("blanket", "blanket"), ("pillow", "pillow"), ("jacket", "jacket"), ("hoodie", "hoodie"), ("sweater", "sweater"), ("towel", "towel"), ("sock", "sock"), ("socks", "pair of socks"),
    ("charger", "phone charger"), ("lighter", "lighter"), ("notebook", "paper notebook"), ("flashlight", "flashlight"), ("screwdriver", "screwdriver"),
    ("decke", "blanket"), ("kissen", "pillow"), ("jacke", "jacket"), ("pullover", "sweater"), ("handtuch", "towel"), ("socken", "pair of socks"), ("ladegerät", "phone charger"), ("feuerzeug", "lighter"), ("taschenlampe", "flashlight"),
];

/// "The mug on my desk" is the mug.
fn off_its_place(name: &str) -> &str {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(.+?) (?:(?:that is|thats|which is) )?(?:(?:lying|standing|sitting) )?(?:on|in|under|near|by|auf|in|unter|neben) (?:my|the|this|dem|der|meinem|meiner) (?:desk|table|room|shelf|bed|couch|sofa|chair|floor|schreibtisch|tisch|zimmer|regal|bett|boden|stuhl)$")
    });
    PLACE.captures(name).and_then(|c| c.get(1)).map_or(name, |thing| thing.as_str())
}

/// Where a thing is, was, and who or what the camera should turn to.
fn target(s: &str) -> Option<Value> {
    // (What the detector has no name for he looks for himself.)
    let unnamed = |target: &str| UNNAMED.iter().find(|(word, _)| *word == target)
        .map(|(_, thing)| json!({"action":"look","target":"room","question":format!("Is there a {thing} in this picture? If so, say in one short sentence where it is. If not, answer: I can't see it.")}));
    for (before, after, action) in [
        ("stop tracking ", "", "manual"), ("stop following ", "", "manual"), ("stop highlighting ", "", "manual"),
        ("show me where ", " is", "locate"), ("show me where is ", "", "locate"), ("show where ", " is", "locate"),
        ("show me ", " on camera", "locate"), ("show me ", " on the camera", "locate"), ("show me ", " in the room", "locate"),
        ("highlight ", "", "locate"), ("mark ", "", "locate"), ("point at ", "", "locate"), ("circle ", "", "locate"), ("put a red box around ", "", "locate"), ("put a box around ", "", "locate"),
        ("zeig mir wo ", " ist", "locate"), ("zeige mir wo ", " ist", "locate"), ("markiere ", "", "locate"),
        ("where did you last see ", "", "recall"), ("where did you see ", " last", "recall"), ("where was ", " last seen", "recall"),
        ("where is ", "", "recall"), ("where's ", "", "recall"), ("wheres ", "", "recall"), ("where are ", "", "recall"), ("where did i put ", "", "recall"), ("where did i leave ", "", "recall"),
        ("have you seen ", "", "recall"), ("do you see ", "", "recall"), ("see ", "", "recall"),
        ("tell me where ", " is", "recall"), ("tell me where ", " are", "recall"), ("do you know where ", " is", "recall"), ("do you know where ", " are", "recall"),
        ("sag mir wo ", " ist", "recall"), ("sag mir wo ", " sind", "recall"), ("weißt du wo ", " ist", "recall"), ("weißt du wo ", " sind", "recall"),
        // ("Kannst du mein Handy sehen?")
        ("mein ", " sehen", "recall"), ("meine ", " sehen", "recall"), ("meinen ", " sehen", "recall"),
        ("wo ist ", "", "recall"), ("wo sind ", "", "recall"), ("wo hast du ", " zuletzt gesehen", "recall"), ("hast du ", " gesehen", "recall"), ("siehst du ", "", "recall"), ("wo habe ich ", " hingelegt", "recall"), ("wo hab ich ", " hingelegt", "recall"),
    ] {
        if let Some(name) = s.strip_prefix(before).and_then(|n| n.strip_suffix(after)) {
            let target = subject(if matches!(action, "locate" | "recall") { off_its_place(name) } else { name });
            // ("Where is my mouse?": the pointer, `kit_desk`.)
            if target == "mouse" && matches!(before, "where is " | "where's " | "wheres " | "wo ist ") {
                return None;
            }
            // (His screen is seen in another way than the room is: "do you see my screen?")
            if objects::known(target) && !(target == "screen" && matches!(before, "do you see " | "see " | "siehst du " | "mein " | "meinen ")) {
                return Some(json!({"action":action,"target":target}));
            }
            if let Some(look) = matches!(action, "locate" | "recall").then(|| unnamed(target)).flatten() {
                return Some(look);
            }
        }
    }
    // "Show me my keyboard": what lies about in his room and is nothing on his screens.
    const LYING: [&str; 16] = ["keyboard", "headphones", "remote", "key", "wallet", "glasses", "backpack", "handbag", "cup", "bottle", "scissors", "hat", "shoes", "gloves", "umbrella", "pen"];
    if let Some(target) = ["show me my ", "zeig mir meine ", "zeig mir meinen ", "zeig mir mein "].iter().find_map(|p| s.strip_prefix(p)).map(subject) {
        let known = LYING.contains(&target).then(|| json!({"action":"locate","target":target}));
        if let Some(order) = known.or_else(|| unnamed(target)) {
            return Some(order);
        }
    }
    // "Is my cup still on the desk?"
    static STANDS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:is|are|liegt|liegen|ist|sind|steht) (?:my|meine?) (.+?) (?:(?:still|noch) )?(?:on|in|under|behind|beside|next to|near|auf|unter|hinter|neben) ",
            r"(?:the|my|dem|der|meinem|meiner) (?:desk|table|bed|shelf|sofa|couch|chair|floor|window|door|room|corner|schreibtisch|tisch|bett|regal|stuhl|boden|fenster|tür|zimmer|ecke)$"
        ))
    });
    if let Some(target) = STANDS.captures(s).map(|c| subject(c.get(1).map_or("", |thing| thing.as_str())).to_string()).filter(|target| LYING.contains(&target.as_str()) || ["phone", "mouse", "laptop", "book"].contains(&target.as_str())) {
        return Some(json!({"action":"recall","target":target}));
    }
    let turned = ["look ", "pan ", "tilt ", "move the camera ", "turn the camera ", "point the camera ", "camera "].iter().find_map(|p| s.strip_prefix(p));
    let turned = turned.map(|way| ["a little bit ", "a little ", "a bit ", "more ", "to the "].iter().fold(way, |way, small| way.strip_prefix(small).unwrap_or(way)));
    for (direction, german) in [("left", "links"), ("right", "rechts"), ("up", "oben"), ("down", "unten")] {
        if turned == Some(direction)
            || ["schau nach ", "schaue nach ", "kamera nach ", "schwenke die kamera nach "].iter().any(|p| s.strip_prefix(p) == Some(german))
        {
            return Some(json!({"action":"aim","target":direction}));
        }
    }
    // ("Use your camera to find my bottle", "help me look for my keys".)
    let eyes = ["use your camera to ", "use the camera to ", "use your camera and ", "nutze deine kamera und ", "nutze die kamera und ", "with your camera "].iter().find_map(|lead| s.strip_prefix(lead));
    let sought = eyes.unwrap_or(s);
    let sought = ["help me ", "try to ", "hilf mir "].iter().find_map(|lead| sought.strip_prefix(lead)).unwrap_or(sought);
    let turned = [" zu finden", " zu suchen"].iter().find_map(|tail| sought.strip_suffix(tail)).map(|name| format!("such {name}"));
    let sought = turned.as_deref().unwrap_or(sought);
    for (prefix, action) in [
        ("follow ", "follow"), ("track ", "follow"), ("folge ", "follow"), ("verfolge ", "follow"), ("look for ", "find"), ("search for ", "find"), ("find ", "find"),
        ("suche nach ", "find"), ("such nach ", "find"), ("suche ", "find"), ("such ", "find"), ("finde ", "find"),
    ] {
        let Some(name) = sought.strip_prefix(prefix) else { continue };
        let name = [" live", " around the room", " around"].iter().find_map(|tail| name.strip_suffix(tail)).unwrap_or(name);
        let explicit = [" with the camera", " with your camera", " using the camera", " using your camera", " in the room", " in my room", " mit der kamera", " mit deiner kamera"]
            .iter().find_map(|eyes| name.strip_suffix(eyes)).or(eyes.map(|_| name));
        let target = subject(explicit.unwrap_or(name));
        // ("Find my keys": what lies about in his room. Unless he is watching he tells where it was last,
        // and opens no camera for it.)
        let his = ["my ", "mein ", "meine ", "meinen ", "meiner ", "meinem "].iter().any(|my| name.starts_with(my)) && LYING.contains(&target);
        if action == "find" && explicit.is_none() && his {
            return Some(json!({"action": if super::watching() { "find" } else { "recall" }, "target":target}));
        }
        let person = target.strip_prefix("person ").is_some_and(|n| n.parse::<u32>().is_ok());
        // (He always watches now: "find my phone" may mean the one that rings. Only words about
        // the camera, or the camera's own window open, make it a search in the room.)
        let active = super::is_open() && super::watching();
        if action == "find" && !active && explicit.is_none() {
            return None;
        }
        if target == ME || person || objects::known(target) || explicit.is_some() || (prefix == "follow " && active && target.split_whitespace().count() <= 2) {
            return Some(json!({"action":action,"target":target}));
        }
    }
    None
}

/// "Remove the Tapo camera", "remove the other camera from my room camera", "I don't have the Tapo any more".
fn one_less(s: &str) -> Option<Value> {
    static GONE: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        const IT: &str = r"(?:(?:the|my|your|that|this|die|das|den|meine|deine|diese) )?(?P<it>(?:(?:other|second|2nd|old|andere|zweite|alte) )?(?:tapo(?: camera| cam| kamera)?|webcam|usb camera|usb kamera|camera|cam|kamera))";
        [
            re(&format!(
                r"^(?:remove|delete|forget|take out|get rid of|throw out|entferne?|lösche?|vergiss|nimm|wirf) {IT}(?: (?:from|in|out of|aus|von) (?:(?:the|my|your|der|deiner|meiner|den|deinen|meinen) )?(?:room camera|camera settings|camera setup|cameras|raumkamera|kameras|kameraeinstellungen))?(?: (?:raus|heraus|weg))?$"
            )),
            re(&format!(r"^i (?:dont|do not|no longer) (?:have|own|use) {IT}(?: any ?more| any longer| now)?$|^ich (?:habe|hab|nutze|benutze) (?:die|meine) (?P<it2>(?:andere |zweite |alte )?(?:tapo(?: kamera)?|webcam|kamera)) nicht mehr$")),
            re(r"^(?:die|meine) (?P<it>(?:andere |zweite |alte )?(?:tapo(?: kamera)?|webcam|kamera)) (?:habe|hab|nutze|benutze) ich nicht mehr$"),
        ]
    });
    let c = GONE.iter().find_map(|gone| gone.captures(s))?;
    let it = c.name("it").or_else(|| c.name("it2"))?.as_str();
    let which = if it.contains("tapo") {
        "tapo"
    } else if it.contains("webcam") || it.contains("usb") {
        "webcam"
    } else if it.contains(' ') {
        "other"
    } else {
        // (Which one "the camera" is he cannot know.)
        return None;
    };
    Some(json!({ "action": "remove_camera", "target": which }))
}

pub fn command(s: &str) -> Option<Value> {
    let s = s.strip_prefix("jay ").unwrap_or(s);
    let s = s.strip_prefix("please ").or_else(|| s.strip_prefix("bitte ")).unwrap_or(s);
    let s = s.strip_suffix(" please").or_else(|| s.strip_suffix(" bitte")).unwrap_or(s);
    super::reps::command(s).or_else(|| one_less(s)).or_else(|| order(s)).or_else(|| question(s)).or_else(|| target(s))
}

/// Whether it tells him to stop watching in words that need no name before them. ("Look away!"
/// is what players shout at each other, and "don't watch me, watch the door".)
pub fn is_stop(text: &str) -> bool {
    let s = crate::intents::normalize_phrase(text);
    ["watch", "observ", "spy", "beobacht", "zuschau", "camera", "kamera"].iter().any(|word| s.contains(word)) && s.split(' ').count() <= 5 && command(&s).is_some_and(|args| args["action"] == "stop")
}
