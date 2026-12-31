//! J.A.I. on the telephone (tool `telephone`, 2026-12-29): he rings Sir ("call me", an alarm, "call
//! me when the download is done"), takes Sir's own calls behind a code, and passes something on to
//! somebody else after a yes ("call Max and tell him I'm late").
//!
//! `phone_sip` is the line: an IP phone on Sir's router, with no service in between. In a call
//! with Sir his words go the way typed ones do, and the voice's tap (`tts::set_voice_tap`) carries
//! every clause into the call while the speaker stays silent. To anybody else he says first that he
//! is a machine and whose; he passes on the words Sir has seen and brings the answer back: no tool
//! and no memory of Sir's stands behind that talk, and nothing of it is kept but that answer.
//! The password and the code are sealed in the vault. A scripted session reaches no router but
//! one on this PC.

use crate::app::Jai;
use crate::config::TelephoneSettings;
use crate::contacts::normalize_phone;
use crate::discord_bridge::CallVad;
use crate::hud::HudEvent;
use crate::intents::raw_words;
use crate::kit::say;
use crate::modality::Trigger;
use crate::pattern::{re, Regex};
use crate::phone_sip::{self, Account, Call, Heard, Line, Login, NoCall, FRAME, RATE};
use crate::smart_alarm;
use crate::stark::StarkEvent;
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

pub const TOOL: &str = "telephone";
/// The line's password and the code for calling him, in the vault.
pub const VAULT_SERVICE: &str = "jai-telephone";
pub const PASSWORD: &str = "password";
pub const CODE: &str = "code";
/// How long Sir's phone rings: a mailbox picks up later than that.
const RINGS_SIR: Duration = Duration::from_secs(22);
const RINGS_OTHERS: Duration = Duration::from_secs(40);
/// A wake-up call nobody takes is made again, so often and so long after the one before.
const WAKES: usize = 5;
const WAKE_AGAIN: Duration = Duration::from_secs(60);
/// Wrong codes in one call, and how long no call is taken after them.
const WRONG: u32 = 3;
const SHUT: Duration = Duration::from_secs(900);
/// The window that follows a call to somebody else.
const WINDOW: &str = "phone_call";

struct Phone {
    app: Jai,
    stt: crate::stt::SttEngine,
    tts: crate::tts::TtsController,
    rt: tokio::runtime::Handle,
    line: Mutex<Option<Line>>,
    shut: Mutex<Option<Instant>>,
}

static PHONE: OnceLock<Phone> = OnceLock::new();
static WITH_SIR: AtomicBool = AtomicBool::new(false);
static WITH_OTHERS: AtomicBool = AtomicBool::new(false);
/// Sir hangs up from here.
static DOWN: AtomicBool = AtomicBool::new(false);
/// The very words he has asked about: only these are said to anybody.
static ASKED: Mutex<Option<String>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sir is on the phone with him: he answers aloud whatever mode he is in, and into the call only.
pub fn with_sir() -> bool {
    WITH_SIR.load(Ordering::Acquire)
}

fn on_the_phone() -> bool {
    with_sir() || WITH_OTHERS.load(Ordering::Acquire)
}

async fn until(now: impl Fn() -> bool) {
    while !now() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Starts the telephone (it logs in once a user name and a password are there).
pub fn start(app: Jai, stt: crate::stt::SttEngine, tts: crate::tts::TtsController) {
    if !cfg!(test) && PHONE.set(Phone { app, stt, tts, rt: tokio::runtime::Handle::current(), line: Mutex::new(None), shut: Mutex::new(None) }).is_ok() {
        kick();
    }
}

/// The settings or the password changed: the line is opened anew, or closed.
pub fn kick() {
    let Some(phone) = PHONE.get() else { return };
    // (From the settings window's thread too.)
    let _rt = phone.rt.enter();
    *lock(&phone.line) = None;
    let (settings, cc) = phone.settings();
    let Some(account) = phone.account(&settings) else { return };
    if (crate::platform::in_test_session() || crate::tools::silent_session()) && !account.host.starts_with("127.") {
        return;
    }
    let (line, mut calls) = Line::open(account, move |number| {
        let his = same(number, &settings.number, &cc) && phone.secret(CODE).is_some() && !on_the_phone() && lock(&phone.shut).is_none_or(|until| Instant::now() >= until);
        his.then(|| Duration::from_secs(settings.after_secs.min(60).into()))
    });
    *lock(&phone.line) = Some(line);
    tokio::spawn(async move {
        while let Some(call) = calls.recv().await {
            tokio::spawn(phone.with_sir(call, Begins::Calls));
        }
    });
}

/// How the line stands, for the settings and "is your phone connected?". None: none is set up.
pub fn state() -> Option<String> {
    let phone = PHONE.get()?;
    let line = lock(&phone.line).clone()?;
    Some(match line.login() {
        Login::In => "Connected: he can call and be called".to_string(),
        Login::Trying => "Logging in".to_string(),
        Login::Refused => "The router refuses this user name or password".to_string(),
        Login::Silent(why) => format!("No answer from the router: {why}"),
    })
}

/// An alarm rings: so does Sir's phone, until he is up or has put it off.
pub fn alarm(label: &str, wakes: bool) {
    let Some(phone) = PHONE.get() else { return };
    let (settings, _) = phone.settings();
    if settings.alarms && !settings.number.trim().is_empty() && phone.up().is_ok() && !on_the_phone() {
        phone.rt.spawn(phone.wake(label.to_string(), wakes));
    }
}

/// Something he would tell Sir now, while Sir is away: said on the phone, if he wants that.
pub fn alert(line: &str) {
    let Some(phone) = PHONE.get() else { return };
    let (settings, _) = phone.settings();
    if settings.alerts && !settings.number.trim().is_empty() && phone.up().is_ok() && !on_the_phone() {
        phone.rt.spawn(phone.call_sir(Begins::Says(line.to_string()), true, || false));
    }
}

/// "Wake me with a call at seven": alarms ring his phone from now on, and what he says to it.
pub fn alarms_too(ctx: &ToolContext) -> &'static str {
    ctx.config.update(|c| c.telephone.alarms = true);
    if PHONE.get().is_some_and(|phone| phone.up().is_ok()) { " I'll call your phone as well." } else { " I have no phone line yet, so it rings here only." }
}

/// "Call", "a phone call": what an alarm shall play is no playlist.
pub fn means_a_call(playlist: &str) -> bool {
    matches!(raw_words(playlist).as_str(), "call" | "a call" | "phone call" | "a phone call" | "phone" | "telephone" | "anruf" | "einem anruf" | "einen anruf" | "telefon")
}

/// "Where is my phone?" without the app on it: it is rung over the line. None: he can't.
pub fn find() -> Option<String> {
    let phone = PHONE.get().filter(|phone| phone.up().is_ok() && !phone.settings().0.number.trim().is_empty() && !on_the_phone())?;
    phone.rt.spawn(phone.call_sir(Begins::Says("Here is your phone, Sir.".into()), false, || false));
    Some("I'm ringing it, Sir.".into())
}

/// "Call Max" and "tell him I'm late" are one order, "call me" and "read me the news" as well.
pub fn goes_on(last: &str, next: &str) -> bool {
    let bare = match command(last).as_ref().and_then(|args| args["action"].as_str()) {
        Some("call") => "call Max",
        Some("call_me") => "call me",
        _ => return false,
    };
    command(&format!("{bare}, {next}")).is_some_and(|args| ["what", "say", "then"].iter().any(|more| !args[*more].is_null()))
}

/// "Call Max in ten minutes and tell him …": the moment first, as orders put off are read.
pub fn time_first(text: &str) -> Option<String> {
    static MOMENT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |can you |could you )?(?P<call>(?:call|phone) .+?) (?P<time>in (?:\S+ ){1,3}(?:seconds?|minutes?|hours?)|at (?:\d\S*(?: ?[ap]m)?|midnight|noon|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve))(?P<rest>,? and .+)$"));
    static MOMENT_DE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:bitte )?(?P<call>rufe? .+?) (?P<time>in \S+ (?:sekunden|minuten?|stunden?)|um \S+(?: uhr)?) an(?P<rest>,? und .+)$"));
    let (c, an) = MOMENT.captures(text).map(|c| (c, "")).or_else(|| Some((MOMENT_DE.captures(text)?, " an")))?;
    let order = format!("{}{an}{}", c.name("call")?.as_str(), c.name("rest")?.as_str());
    command(&order).filter(|args| args["action"] == "call")?;
    Some(format!("{} {order}", c.name("time")?.as_str()))
}

/// "Call me when the download is done": what he then says is that it is.
pub fn with_reason(order: &str, told: &str) -> Option<String> {
    let bare = command(order).is_some_and(|args| args["action"] == "call_me" && args.as_object().is_some_and(|all| all.len() == 1));
    let what = told.strip_prefix("when ").filter(|_| bare)?;
    Some(format!("{} and say that {what}", order.trim().trim_end_matches(['.', '!'])))
}

// ------------------------------------------------------------------------------ orders ----

/// An order said whole, a polite word in front of it or none. PHONE: its many names.
fn order(body: &str) -> Regex {
    const PHONES: &str = "(?:mobile phone|cell ?phone|i?phone|smartphone|mobile|cell|handy|telefon)";
    const POLITE: &str = "(?:please|bitte|just|(?:can|could|would|will) you|kannst du|könntest du|würdest du|i want you to|i'd like you to)(?: please| bitte| mal)?";
    re(&format!("(?i)^(?:{POLITE},? )*{}[.!? ]*$", body.replace("PHONE", PHONES)))
}

static ME: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?:call|phone) (?:me|my PHONE)(?: up| back)?(?: on my PHONE)?|ring me(?: up)?|give me a (?:phone )?(?:call|ring)|gib mir (?:bitte |mal |kurz )*einen anruf",
        r"|rufe? (?:bitte |mal |kurz )*(?:mich|mein PHONE)(?: mal| bitte| jetzt| kurz)*(?: auf (?:meinem|dem) PHONE)? an)",
        r"(?:,? (?:now|right now|please|jetzt|bitte))*(?:(?:,? (?:and|und)|,)(?: then| dann)? (?P<rest>(?:read|let me know|tell|say|remind|give|brief|sing|explain|talk|wake|sag|sage|lies|erzähl|erzähle|erinner|erinnere|gib|weck|wecke) .+))?",
    ))
});
static ALARMS: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?P<no>don'?t |do not |never |stop )?(?:call(?:ing)?|ring(?:ing)?|phon(?:e|ing)) (?:me|my PHONE),? (?:when|whenever|if|every time|each time|once) (?:my |the |an )?alarm(?: clock)? (?:goes off|rings|is ringing|sounds)",
        r"|(?:when|whenever|if|every time|each time) (?:my |the |an )?alarm(?: clock)? (?:goes off|rings|is ringing|sounds),? (?:then )?(?P<nor>don'?t |do not )?(?:call|ring|phone) (?:me|my PHONE)",
        r"|(?:my |the )?alarms? (?:should|shall|may) (?P<not>not )?(?:also )?(?:call|ring) (?:me|my PHONE)",
        r"|(?:always )?wake me(?: up)? (?:by|with a|over the|by the) (?:phone call|call|phone|telephone)",
        r"|weck(?:e)? mich (?:immer )?(?:per|mit einem|mit|übers) (?:anruf|telefon)",
        r"|rufe? mich (?P<nicht>nicht (?:mehr )?)?an,? (?:wenn|sobald) (?:mein|der) wecker (?:klingelt|läutet|losgeht)",
        r"|(?:wenn|sobald) (?:mein|der) wecker (?:klingelt|läutet|losgeht),? (?:dann )?rufe? mich (?P<nie>nicht (?:mehr )?)?an)",
        r"(?: anymore| any more| from now on| too| as well| again| mehr| ab jetzt| auch)*",
    ))
});
/// Somebody else is called: by name or number, and what for.
static OTHERS: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?:call|phone|ring up|dial)(?: up)? (?P<who>.+?)|give (?P<whom>.+?) a (?:quick |phone )?(?:call|ring)|rufe? (?:bitte |mal |kurz )*(?P<wen>.+?) (?:bitte |mal |kurz )*an)",
        r"(?: (?:at|on|under|unter) (?P<number>\+?[\d(][\d /().-]{3,}\d))?",
        r"(?:(?:,? (?:and|to|und|um)|,)(?: then| dann)? (?P<what>(?:tell|ask|say|let|remind|inform|wish|order|book|reserve|cancel|make|invite|thank|congratulate|sag|sage|frag|frage|bitte|bestell|bestelle|reservier|reserviere|richte|erinner|erinnere|gratulier|gratuliere|wünsch|wünsche|lad|lade|mach|mache|vereinbar|vereinbare) .+))?",
    ))
});
static HANG_UP: LazyLock<Regex> = LazyLock::new(|| order(r"(?:hang up|put (?:the |your )?phone down|(?:end|stop) (?:the|this|your) (?:phone )?call|leg auf|beende (?:den anruf|das telefonat|das gespräch))(?: now| please| jetzt| bitte)*"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:is your (?:tele)?phone(?: line)? (?:connected|working|online|set up|ready)|do you have (?:a |your own )(?:tele)?phone(?: line| number)?|are you connected to my (?:router|fritz ?box)",
        r"|(?:what'?s|what is) your (?:(?:tele)?phone )?number|(?:give|tell) me your (?:(?:tele)?phone )?number|wie (?:ist|lautet) deine (?:telefon|handy)?nummer|(?:gib|sag) mir deine (?:telefon|handy)?nummer|(?:what|which) number (?:do|are) you (?:call(?:ing)?|ring(?:ing)?)(?: me)? (?:from|with)|(?:(?:can you|are you able to|do you know how to) )?(?:make (?:phone )?calls|call people|use the (?:tele)?phone)|bist du mit (?:meiner fritz ?box|meinem router) verbunden|(?:kannst du )?telefonieren|ist dein telefon verbunden)",
    ))
});
static SETUP: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?:(?:i(?:'d| would) like to|i want to|(?:can|could) (?:we|i)|let'?s|let us|help me(?: to)?|how (?:do|can) (?:i|we)) )?(?:(?:set up|configure|connect) (?:your (?:tele)?phone(?: line)?|the (?:tele)?phone line|the telephone)|give you a (?:tele)?phone(?: line| number)?)",
        r"|(?:(?:open|show(?: me)?|bring up|pull up) )?(?:(?:your|the) )?(?:tele)?phone(?: line)?(?:'s)? settings|how (?:can|do|would) you (?:call|phone|ring) me",
        r"|(?:richte|wie richte ich) (?:dein telefon|deine telefonleitung|das telefon) ein|(?:dein |das )?telefon einrichten|(?:(?:öffne|zeige?(?: mir)?) (?:die|deine) )?telefoneinstellungen)",
    ))
});

static QUIET: LazyLock<Regex> = LazyLock::new(|| order(r"(?:(?:stop|quit) (?:calling|ringing|phoning) (?:me|my PHONE)|(?:don'?t|do not|never) (?:call|ring|phone) (?:me|my PHONE)|rufe? mich nicht (?:mehr )?an)(?: anymore| any more| again| ever again| please| bitte)*"));

/// "Save yourself in my phone": his contact card, and the number that stands on it.
static CARD: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?:save|store|add|put) (?:yourself|your (?:contact card|contact|number))(?: as a contact)? (?:in|into|to|on) my (?:PHONE|contacts|address book|phone book)(?: as a contact)?",
        r"|(?:show|give|send|make)(?: me)? (?:your (?:contact card|business card|contact|vcard)|a (?:contact card|vcard) of yourself)(?: (?:for|to) my PHONE)?",
        r"|(?:(?:how (?:do|can)|can|could|may) i|i(?: want to|'d like to| would like to)) (?:save|store|add) you(?: as a contact| in my PHONE| to my contacts| in my contacts){1,2}",
        r"|(?:your|our home|my home|the home) (?:phone |telephone )?number is (?P<number>\+?[\d(][\d /().-]{3,}\d)",
        r"|(?:speicher|speichere|trag|trage) dich (?:bitte )?(?:als kontakt )?(?:in|auf) mein(?:e|em|en)? (?:PHONE|kontakten?|telefonbuch|adressbuch)(?: als kontakt)?(?: ein)?",
        r"|(?:zeige?|gib|schicke?)(?: mir)? deine (?:kontaktkarte|visitenkarte|kontaktdaten)",
        r"|wie (?:speichere|kann|trage) ich dich(?: als kontakt| in meinem PHONE| in meinen kontakten| in meine kontakte){1,2}(?: speichern| ein)?",
        r"|(?:deine|unsere) ?(?:telefon|festnetz)?nummer (?:ist|lautet) (?P<nummer>\+?[\d(][\d /().-]{3,}\d))",
    ))
});
/// "Call Max on WhatsApp": no line of his.
static OTHER_LINE: LazyLock<Regex> = LazyLock::new(|| {
    order(concat!(
        r"(?:(?:call|phone|ring)(?: up)? (?P<who>[^,]+?) (?:on|via|over|through|in)|rufe? (?P<wen>[^,]+?) (?:über|auf|per|in))",
        r" (?P<place>whatsapp|discord|facetime|teams|skype|signal|telegram|snapchat|instagram)(?: an)?",
    ))
});
/// "Did Max call?": he hears his own line only.
static RANG: LazyLock<Regex> = LazyLock::new(|| {
    order(r"(?:did|has|hat) (?P<who>(?:my |mein |meine )?[\w-]+) (?:just |mich |schon )?(?:call|called|phone|phoned|rung|angerufen)(?: me| us| back| today| again| yet| heute)*")
});

/// What a phone's camera reads as a contact to save.
fn card(number: &str) -> String {
    format!("BEGIN:VCARD\r\nVERSION:3.0\r\nN:;J.A.I.;;;\r\nFN:J.A.I.\r\nTEL;TYPE=VOICE:{number}\r\nEND:VCARD")
}

/// An order for the telephone, in the words as they were said.
pub fn command(original: &str) -> Option<Value> {
    // ("Call Max on my phone" is dialled there, "… on WhatsApp" is not his line.)
    static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:mobile phone|cell ?phone|i?phone|smartphone|mobile|cell|handy|telefon|(?:on|via|over|auf|über|in) (?:whatsapp|discord|facetime|teams|skype|zoom|signal|telegram|teamspeak))\b"));
    let said = original.trim().replace('\u{2019}', "'");
    let said = said.as_str();
    if let Some(c) = ALARMS.captures(said) {
        let on = ["no", "nor", "not", "nicht", "nie"].iter().all(|n| c.name(n).is_none());
        return Some(json!({"action": "alarms", "on": on}));
    }
    if QUIET.is_match(said) {
        return Some(json!({"action": "alarms", "on": false, "alerts": false}));
    }
    if let Some(c) = ME.captures(said) {
        // ("Call me and tell me when the game is over": what is left without its "when".)
        static ONLY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell me|let me know|sage?(?: es)? mir)$"));
        let rest = c.name("rest").map(|m| m.as_str().trim().trim_end_matches(['.', '!'])).filter(|rest| !ONLY.is_match(rest));
        let Some(rest) = rest else { return Some(json!({"action": "call_me"})) };
        // ("Call me and tell me that the pizza is done" is said; "… and read me the news" is done, in the call.)
        static SAYS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:remind me|erinnere? mich)(?: to| that| of| about| an| daran,?| dass)?|(?:say|sag(?:e)?(?: mir)?|tell me)(?: that|,? dass))\s+(?P<say>.+)$"));
        return Some(match SAYS.captures(rest) {
            Some(c) => json!({"action": "call_me", "say": c.name("say")?.as_str()}),
            None => json!({"action": "call_me", "then": rest}),
        });
    }
    if on_the_phone() && HANG_UP.is_match(said) {
        return Some(json!({"action": "hang_up"}));
    }
    if let Some(c) = CARD.captures(said) {
        let number = c.name("number").or(c.name("nummer"));
        return Some(number.map_or_else(|| json!({"action": "card"}), |n| json!({"action": "card", "number": n.as_str().trim()})));
    }
    if let Some(c) = OTHER_LINE.captures(said) {
        const NAMES: [&str; 9] = ["WhatsApp", "Discord", "FaceTime", "Teams", "Skype", "Signal", "Telegram", "Snapchat", "Instagram"];
        let place = NAMES.iter().find(|name| name.eq_ignore_ascii_case(&c["place"]))?;
        return Some(json!({"action": "elsewhere", "who": c.name("who").or(c.name("wen"))?.as_str().trim(), "place": place}));
    }
    static ANYBODY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:any\w*|some\w*|every\w*|no|nobody|jemand|irgendwer|niemand|you|i|we|the|du|er|sie|wer)$"));
    static MISSED: LazyLock<Regex> = LazyLock::new(|| order(r"who (?:called|rang|phoned)(?: me)?(?: today| yesterday| earlier| just now)?|who (?:has |just )?tried to (?:call|reach|ring|phone)(?: me)?(?: today)?|(?:do i have |are there |did i (?:get|miss|have) )?any (?:missed )?(?:phone )?calls(?: today)?|did i miss (?:a|any) (?:phone )?calls?|wer hat (?:mich )?(?:heute )?angerufen"));
    if MISSED.is_match(said) || RANG.captures(said).is_some_and(|c| !ANYBODY.is_match(&c["who"])) {
        return Some(json!({"action": "calls"}));
    }
    if STATUS.is_match(said) {
        return Some(json!({"action": "status"}));
    }
    if SETUP.is_match(said) {
        return Some(json!({"action": "setup"}));
    }
    let c = OTHERS.captures(said)?;
    let who = c.name("who").or_else(|| c.name("wen")).or_else(|| c.name("whom"))?.as_str().trim();
    let who = who.strip_suffix(" back").or_else(|| who.strip_suffix(" zurück")).unwrap_or(who);
    // ("Phone settings", "phone or tablet": a thing. "Phone Max", "phone my mom": a call.)
    static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:my|the|mom|mum|dad|grandma|grandpa|granny)\b"));
    let the_thing = c.name("who").is_some_and(|m| said[..m.start()].trim_end().to_lowercase().ends_with("phone"));
    if the_thing && who.starts_with(char::is_lowercase) && !HIS.is_match(who) {
        return None;
    }
    let what = c.name("what").map(|m| m.as_str().trim().trim_end_matches(['.', '!', '?']));
    let number = c.name("number").map(|m| m.as_str().trim()).or(Some(who).filter(|who| phone_sip::dialled(who).is_some()));
    // ("Call me Max" is a name for Sir, "call it a day" a saying; "call the wifi doctor" nobody he could know.)
    static NOBODY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:me|myself|mich|it|this|that|these|them|him|her|us|you|yourself|dich|uns|ihn|sie|es|das|a|an|ein|eine|einen|off|out|for|on|in|back|every|all|everyone|everybody|someone|somebody|anyone|jai|jay|discord)\b"));
    // (A person's to make, and he says so.)
    static HELP: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:the |an? |die |den |einen )?(?:police|ambulance|fire (?:brigade|department|service)|paramedics?|emergency(?: services?)?|polizei|feuerwehr|notarzt|krankenwagen|rettungsdienst|notruf)$"));
    if HELP.is_match(who) {
        return Some(json!({"action": "call", "who": who, "number": "112"}));
    }
    // ("Call Max and open Discord" is two orders, "call Max in ten minutes" one for later.)
    static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:and|und|then|dann|when|if|wenn|sobald|\b(?:tonight|(?:tomorrow|this|on \w{3,6}day) (?:morning|afternoon|evening|night|noon)|tomorrow|on (?:mon|tues|wednes|thurs|fri|satur|sun)day|later(?: (?:today|on|tonight))?|heute (?:abend|nacht|nachmittag|mittag)|morgen(?: (?:früh|abend|nachmittag|mittag|vormittag))?|am (?:montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)|später|nachher)$|^(?:heute|morgen|übermorgen|später|nachher|tomorrow|tonight) |(?:in|for|after|before|at|um|nach|vor) (?:\d|(?:midnight|noon|mitternacht|mittag|an?|half|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|einer?|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|zwanzig|dreißig)\b))"));
    if ELSEWHERE.is_match(who) || NOBODY.is_match(who) || MORE.is_match(who) || who.split_whitespace().count() > 5 {
        return None;
    }
    let mut args = json!({"action": "call", "who": who});
    if let Some(number) = number {
        args["number"] = json!(number);
    }
    if let Some(what) = what {
        args["what"] = json!(what);
    }
    Some(args)
}


// -------------------------------------------------------------------------------- the talk ----

/// How a call with Sir begins.
enum Begins {
    /// Sir calls: he is asked for his code first.
    Calls,
    Says(String),
    /// This line, and then an order, carried out in the call.
    Then(String, String),
    /// He is to wake up: this line, and it goes on until he is.
    Wakes(String),
}

/// What Sir's words in a call are.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    End,
    Awake,
    /// Later again: so many minutes, or as many as usual.
    Later(Option<i64>),
    Order,
}

fn ends(words: &str) -> bool {
    static END: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:okay|ok|alright|thanks|thank you|danke|no|nein|well|good|gut|super|great|fine|alles klar) )*",
            r"(?:(?:good ?)?bye(?: bye)?|hang up|that s all|that is all|that was all|that s it|see you(?: later| soon)?|talk to you later|tschüss|tschüs|ciao|auf wiedersehen|auf wiederhören|leg auf|das war s|das wars|das war alles|bis (?:später|dann|bald|gleich|morgen))",
            r"(?: (?:jay|jai|j a i|sir|then|now|for now|for today|bye|dann|erstmal|tschüss|ciao|thanks|thank you|danke))*$",
        ))
    });
    END.is_match(words)
}

fn step(text: &str, wakes: bool) -> Step {
    static LATER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:snooze|schlummern|(?:(?P<a>\w+) )?more minutes?|noch (?P<b>\w+) (?:minuten?|minütchen)|(?:give me|in|let me sleep|gib mir) (?:another |noch )?(?P<c>\w+) (?:more )?min(?:ute[ns]?)?|call (?:me )?(?:again )?later|ruf (?:mich )?später)\b|^(?P<d>\w+) min(?:utes?|uten)(?: please| bitte)?$"));
    static AWAKE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:yes|yeah|yep|okay|ok|alright|ja|jo|good morning|guten morgen|morning|morgen|thanks|thank you|danke|sir|jay|jai|stop|stopp|i heard you|fine|gut|i m|i am|ich bin|bin|already|schon|now|jetzt|up|awake|wach|auf|getting up|steh auf|stehe auf|aufgestanden|ich|don t worry) ?)+$"));
    let words = raw_words(text);
    if words.is_empty() {
        return Step::Nothing;
    }
    if wakes {
        if let Some(c) = LATER.captures(&words) {
            return Step::Later(["a", "b", "c", "d"].iter().find_map(|n| crate::reminders::number(c.name(n)?.as_str())).map(|n| n.round() as i64).filter(|n| (1..=60).contains(n)));
        }
        if AWAKE.is_match(&words) {
            return Step::Awake;
        }
    }
    if ends(&words) { Step::End } else { Step::Order }
}

/// A mailbox speaks, no person.
fn mailbox(text: &str) -> bool {
    static BOX: LazyLock<Regex> = LazyLock::new(|| re(concat!(
        r"\b(?:(?:after|at) the (?:tone|beep)|leave (?:a|your|me a) message|voice ?mail|mailbox|(?:is )?not available|cannot be reached|not reachable|temporarily unavailable",
        r"|signalton|piepton|nach dem ton|hinterlass\w*|anrufbeantworter|(?:zur ?zeit|vorübergehend|momentan) nicht|nicht erreichbar|nicht zu erreichen|kein anschluss)\b",
    )));
    BOX.is_match(&raw_words(text))
}

/// The digits of a code as they were said: "1-2-3-4", "one two three four".
fn digits(text: &str) -> String {
    raw_words(text).split(' ').filter_map(|word| if word.chars().all(|c| c.is_ascii_digit()) { Some(word.to_string()) } else { crate::reminders::number(word).filter(|n| (0.0..10.0).contains(n)).map(|n| n.to_string()) }).collect()
}

/// Whether two numbers are one phone, however they are written.
fn same(a: &str, b: &str, cc: &str) -> bool {
    let short = |n: &str| n.trim().trim_start_matches('*').to_string();
    let (a, b) = (a.trim(), b.trim());
    if short(a).len() <= 5 || short(b).len() <= 5 {
        return !short(a).is_empty() && short(a) == short(b);
    }
    normalize_phone(a, cc) == normalize_phone(b, cc)
}

/// Why he does not dial it: an emergency call is a person's to make, and what costs by the minute is Sir's.
fn barred(number: &str, cc: &str) -> Option<&'static str> {
    if number.trim().starts_with('*') {
        return None;
    }
    let whole = normalize_phone(number, cc);
    let home = whole.strip_prefix(cc).map_or(whole.clone(), |rest| format!("0{rest}"));
    let short = home.trim_start_matches('+').to_string();
    if short.len() <= 4 || short.starts_with("116") && short.len() == 6 || short == "19222" {
        return Some("Emergency and short numbers are yours to dial, Sir.");
    }
    ["0900", "0137", "0138", "0180", "0190", "0118", "118"].iter().any(|dear| home.starts_with(dear)).then_some("That number costs by the minute, Sir. I don't call those.")
}

/// What the phone's sound holds.
struct Ear {
    vad: CallVad,
    rest: Vec<f32>,
    loud_ms: u32,
}

impl Ear {
    fn new() -> Self {
        Self { vad: CallVad::new(RATE as usize).also_short(), rest: Vec::new(), loud_ms: 0 }
    }

    /// Whether they begin to talk over him (`speaking`), and what they have said once it is whole.
    /// (His own voice comes back faintly from a phone: only what is loud counts as talk then.)
    fn hear(&mut self, pcm: &[f32], speaking: bool) -> (bool, Option<(Vec<f32>, u32)>) {
        let (mut over, mut said) = (false, None);
        self.rest.extend_from_slice(pcm);
        while self.rest.len() >= FRAME {
            let frame: Vec<f32> = self.rest.drain(..FRAME).collect();
            let loud = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt() > 0.015;
            said = self.vad.push_frame(&frame).or(said);
            self.loud_ms = if speaking && loud && self.vad.voiced() { self.loud_ms + CallVad::FRAME_MS as u32 } else if speaking { self.loud_ms.saturating_sub(5) } else { 0 };
            if self.loud_ms >= 300 {
                self.loud_ms = 0;
                over = true;
            }
        }
        (over, said)
    }

    fn hears_talk(&self) -> bool {
        self.vad.voiced()
    }
}

/// While it lives his voice goes into the call with Sir, and the speaker here stays silent.
struct Here;

impl Here {
    fn with(voice: phone_sip::Voice) -> Self {
        WITH_SIR.store(true, Ordering::Release);
        crate::tts::set_voice_tap(Some(Box::new(move |clause: Option<&[f32]>| match clause {
            Some(pcm) => voice.say(pcm, crate::jai_voice_dsp::MASTER_RATE),
            None => voice.hush(),
        })));
        crate::tts::set_voice_exclusive(true);
        Self
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        crate::tts::set_voice_tap(None);
        WITH_SIR.store(false, Ordering::Release);
        crate::discord_bot::voice_back();
        crate::tv::voice_back();
    }
}

struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        WITH_OTHERS.store(false, Ordering::Release);
    }
}

/// A call to somebody else, as Sir has said yes to it.
struct Errand {
    who: String,
    number: String,
    words: String,
    /// The assistant of …
    name: String,
    german: bool,
}

impl Errand {
    fn hello(&self) -> String {
        let known = phone_sip::dialled(&self.who).is_none();
        match (self.german, known) {
            (true, true) => format!("Hallo {}, hier ist Jay, der KI-Assistent von {}.", self.who, self.name),
            (true, false) => format!("Guten Tag, hier ist Jay, der KI-Assistent von {}.", self.name),
            (false, true) => format!("Hello {}, this is Jay, the AI assistant of {}.", self.who, self.name),
            (false, false) => format!("Hello, this is Jay, the AI assistant of {}.", self.name),
        }
    }

    /// An answer to what they ask that needs no thought: who calls, and once more what it is about.
    fn told_again(&self, text: &str) -> Option<String> {
        static WHO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:who (?:is|are|s) (?:this|that|you|there|calling|speaking)|who(?: is|s)? calling|wer (?:ist|sind|spricht|bist)(?: (?:da|denn|dort|sie|du|das))*|mit wem|(?:are|is) (?:you|this) (?:a |an )?(?:robot|bot|ai|real|human|machine|computer|person|recording)|(?:bist|sind) (?:du|sie) (?:ein |eine |echt|kein )?\w*)$"));
        static AGAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:sorry|äh|uh|oh|hm+|entschuldigung) )*(?:what|pardon|sorry|excuse me|huh|come again|say (?:that )?again|(?:can|could) you (?:please )?(?:repeat|say) (?:that|it)(?: again)?(?: please)?|what (?:was that|did you say)|i did(?:n t|nt| not) (?:get|understand|hear) (?:that|you)|wie bitte|was|bitte|wie|(?:noch ?mal|noch einmal)(?: bitte)?|(?:können|könnten|kannst|könntest) (?:sie|du) das (?:bitte )?(?:noch ?mal |noch einmal )?(?:wiederholen|sagen)|was haben sie gesagt|ich habe? (?:sie|dich|das) nicht verstanden)$"));
        let said = raw_words(text);
        if WHO.is_match(&said) {
            return Some(match self.german {
                true => format!("Ich bin Jay, ein KI-Assistent, kein Mensch. Ich rufe für {} an.", self.name),
                false => format!("I'm Jay, an AI assistant, not a person. I'm calling for {}.", self.name),
            });
        }
        AGAIN.is_match(&said).then(|| self.words.clone())
    }

    fn passes_on(&self) -> &'static str {
        if self.german { "Danke, das richte ich aus. Auf Wiederhören!" } else { "Thank you, I'll pass that on. Goodbye!" }
    }

    fn goodbye(&self) -> &'static str {
        if self.german { "Auf Wiederhören!" } else { "Goodbye!" }
    }
}

/// How an errand becomes the words for the person. (By example, as orders are read: asked for it in
/// a sentence, the small model told of calls nobody had made, 2026-12-29.)
fn by_example(german: bool, polite: bool) -> String {
    const ENGLISH: [[&str; 2]; 14] = [
        ["tell him I'm late", "I'm late."], ["tell her that her bike is fixed", "Your bike is fixed."], ["tell him he should bring his guitar", "Please bring your guitar."],
        ["tell them happy new year", "Happy New Year!"], ["tell her I have to cancel the lesson", "I have to cancel the lesson."], ["ask her when she's coming", "When are you coming?"],
        ["ask him what he wants to drink", "What do you want to drink?"], ["ask her how her day was", "How was your day?"], ["ask him why he left", "Why did you leave?"],
        ["ask him if he has time tomorrow", "Do you have time tomorrow?"], ["ask them to call me back", "Can you call me back?"], ["ask when they open", "When do you open?"],
        ["order two pizzas with cheese", "I'd like to order two pizzas with cheese."], ["make an appointment for Friday at three", "I'd like to make an appointment for Friday at three."],
    ];
    const FRIEND: [&str; 14] = ["Ich komme zu spät.", "Dein Fahrrad ist fertig.", "Bring bitte deine Gitarre mit.", "Frohes neues Jahr!", "Ich muss die Stunde absagen.", "Wann kommst du?", "Was möchtest du trinken?",
        "Wie war dein Tag?", "Warum bist du gegangen?", "Hast du morgen Zeit?", "Kannst du mich zurückrufen?", "Wann macht ihr auf?", "Ich möchte zwei Pizzen mit Käse bestellen.", "Ich möchte einen Termin für Freitag um drei Uhr vereinbaren."];
    const STRANGER: [&str; 14] = ["Ich komme zu spät.", "Ihr Fahrrad ist fertig.", "Bringen Sie bitte Ihre Gitarre mit.", "Frohes neues Jahr!", "Ich muss die Stunde absagen.", "Wann kommen Sie?", "Was möchten Sie trinken?",
        "Wie war Ihr Tag?", "Warum sind Sie gegangen?", "Haben Sie morgen Zeit?", "Können Sie mich bitte zurückrufen?", "Wann öffnen Sie?", "Ich möchte zwei Pizzen mit Käse bestellen.", "Ich möchte einen Termin für Freitag um drei Uhr vereinbaren."];
    // (Sir may give the errand in German as well.)
    const IN_GERMAN: [(usize, &str); 3] = [(1, "sag ihr, dass ihr Fahrrad fertig ist"), (9, "frag ihn, ob er morgen Zeit hat"), (5, "frag sie, wann sie kommt")];
    let (kind, sender, person) = match (german, polite) {
        (false, _) => ("exact words", "\"I, me, my\"", "\"you, your\""),
        (true, false) => ("exact German words", "\"ich, mir, mein\"", "\"du, dir, dein\""),
        (true, true) => ("exact polite German words", "\"ich, mir, mein\"", "\"Sie, Ihnen, Ihr\""),
    };
    let said = |i: usize| match (german, polite) { (false, _) => ENGLISH[i][1], (true, false) => FRIEND[i], (true, true) => STRANGER[i] };
    let lines = (0..ENGLISH.len()).map(|i| (ENGLISH[i][0], said(i))).chain(IN_GERMAN.iter().map(|(i, errand)| (*errand, said(*i))));
    let lines: String = lines.map(|(errand, said)| format!("\n{errand} => {said}")).collect();
    format!("Turn each errand into the {kind} to say to the person, as if its sender spoke: the sender is {sender}, the person is {person}. Add nothing and leave nothing out.{lines}")
}

/// Whether a model's words can be what the errand asks for: a question for a question, and neither
/// the errand itself nor an excuse.
fn fits(what: &str, words: &str) -> bool {
    static NOT_SAID: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell|ask|sage?|frage?) (?:him|her|them|ihm|ihr|ihn|sie|ihnen)\b|=>|\b(?:as an ai|ai assistant|ki-assistent|i cannot|rephrase|this request)\b"));
    static A_QUESTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:ask|frage?)(?: (?:him|her|them|ihn|sie))?,? (?:if|whether|ob|when|wann|what|was|how|wie|why|warum|where|wo|who|wer|which|welche\w*)\b"));
    static A_MESSAGE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell|sage?|let|say)\b"));
    let asks = words.ends_with('?');
    (2..=320).contains(&words.len()) && !NOT_SAID.is_match(words) && (asks || !A_QUESTION.is_match(what)) && !(asks && A_MESSAGE.is_match(what))
}

/// The words as he says them: whose they are first, unless he orders something himself.
fn introduced(what: &str, words: &str, name: &str, german: bool) -> String {
    static A_MESSAGE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell|sage?|let|say|inform|richte)\b"));
    static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:ask|frage?)\b"));
    match (A_MESSAGE.is_match(what), ASKS.is_match(what), german) {
        (true, _, true) => format!("{name} lässt ausrichten: {words}"),
        (true, _, false) => format!("{name} says: {words}"),
        (_, true, true) => format!("{name} fragt: {words}"),
        (_, true, false) => format!("{name} asks: {words}"),
        _ => words.to_string(),
    }
}

/// Whether every word of `reply` stands in what Sir has said yes to: nothing else is told to anybody.
fn only_from(reply: &str, words: &str) -> bool {
    const SMALL: [&str; 26] = ["at", "in", "on", "around", "about", "because", "it", "it's", "its", "is", "the", "a", "um", "gegen", "weil", "es", "ist", "der", "die", "das", "am", "for", "für", "to", "of", "and"];
    let (reply, words) = (raw_words(reply), raw_words(words));
    let known: Vec<&str> = words.split(' ').collect();
    let mut said = reply.split(' ').filter(|w| !SMALL.contains(w)).peekable();
    said.peek().is_some() && said.all(|w| known.contains(&w))
}

/// What he says to somebody when no model puts it into words.
fn plain_words(what: &str, name: &str, german: bool) -> String {
    static MESSAGE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell|say(?: to)?|let|inform|sage?|richte)(?: (?:him|her|them|it|ihm|ihr|ihnen))?(?: know)?(?: aus)?(?:,? (?:that|dass))? (?P<what>.+)$"));
    static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:ask|frage?)(?: (?:him|her|them|ihn|sie))?,? (?P<what>.+)$"));
    let of = |r: &Regex| r.captures(what).and_then(|c| Some(c.name("what")?.as_str().to_string()));
    match (of(&MESSAGE), of(&ASKS), german) {
        (Some(message), _, true) => format!("{name} lässt ausrichten: {message}."),
        (Some(message), _, false) => format!("{name} says: {message}."),
        (_, Some(asked), true) => format!("{name} fragt: {asked}?"),
        (_, Some(asked), false) => format!("{name} asks: {asked}?"),
        (_, _, true) => format!("{name} bittet darum: {what}."),
        (_, _, false) => format!("{name} asks for this: {what}."),
    }
}

impl Phone {
    /// The telephone's settings and the country his numbers are written for.
    fn settings(&self) -> (TelephoneSettings, String) {
        self.app.config().read(|c| (c.telephone.clone(), c.whatsapp.default_country_code.clone()))
    }

    fn secret(&self, name: &str) -> Option<String> {
        self.app.tools().pim.config().vault().secret(VAULT_SERVICE, name).filter(|s| !s.trim().is_empty())
    }

    fn account(&self, settings: &TelephoneSettings) -> Option<Account> {
        let user = Some(settings.user.trim().to_string()).filter(|user| settings.enabled && !user.is_empty())?;
        let host = Some(settings.router.trim().to_string()).filter(|host| !host.is_empty()).or_else(|| Some(crate::network_radar::default_gateway()?.to_string()))?;
        Some(Account { host, user, password: self.secret(PASSWORD)? })
    }

    /// The line, when it can be used now; else what is in the way.
    fn up(&self) -> Result<Line, String> {
        let Some(line) = lock(&self.line).clone() else { return Err("I have no phone line yet, Sir.".into()) };
        match line.login() {
            Login::In => Ok(line),
            Login::Refused => Err("The router refuses my user name or password, Sir.".into()),
            Login::Trying => Err("I'm still logging in at the router, Sir.".into()),
            Login::Silent(_) => Err("The router doesn't answer me, Sir.".into()),
        }
    }

    /// A line of his own, into the call.
    fn says(&self, line: &str) {
        self.app.speak_standalone(line, false, Trigger::Forced);
    }

    fn report(&self, line: String) {
        let _ = self.app.tools().stark.events.send(StarkEvent::Alert(line));
    }

    /// What the phone sends in the call with Sir: his words go to `tell` as they are read, and talk
    /// over what he says stops him. Whether Sir speaks now.
    fn hear(&'static self, call: &Call, ear: &mut Ear, pcm: &[f32], tell: &mpsc::UnboundedSender<String>) -> bool {
        let (talks_over, said) = ear.hear(pcm, call.voice.left() > Duration::from_millis(60));
        if talks_over {
            if with_sir() {
                self.app.interrupt("Sir speaks on the phone");
            }
            call.voice.hush();
        }
        if let Some((clip, voiced)) = said {
            let tell = tell.clone();
            tokio::spawn(async move {
                let _ = tell.send(self.words(clip, voiced).await);
            });
        }
        ear.hears_talk()
    }

    async fn words(&self, clip: Vec<f32>, voiced: u32) -> String {
        let pcm = crate::dsp::resample(&clip, RATE, 16_000);
        self.stt.transcribe_unwritten(pcm, voiced).await.map(|said| said.text.trim().to_string()).unwrap_or_default()
    }

    /// Rings Sir and talks with him. Whether he was there, or `gone`: what he was called for is
    /// over. `silent`: a call he did not ask for says nothing here when nobody answers.
    // (Boxed: an order in the call may be one for the telephone again.)
    fn call_sir(&'static self, begins: Begins, silent: bool, gone: fn() -> bool) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>> {
        Box::pin(self.ring_sir(begins, silent, gone))
    }

    async fn ring_sir(&'static self, begins: Begins, silent: bool, gone: fn() -> bool) -> bool {
        let (settings, _) = self.settings();
        let line = match self.up() {
            Ok(line) => line,
            Err(why) => {
                self.report(why);
                return false;
            }
        };
        self.app.notice("Calling your phone".to_string());
        DOWN.store(false, Ordering::Release);
        let called = tokio::select! {
            called = line.call(&settings.number, RINGS_SIR) => called,
            _ = until(|| gone() || DOWN.load(Ordering::Acquire)) => return true,
        };
        match called {
            Ok(call) => self.with_sir(call, begins).await,
            Err(why) => {
                tracing::info!("[PHONE] Sir's phone: {why:?}");
                if !silent {
                    let _ = self.app.tools().stark.events.send(StarkEvent::Say(match why {
                        NoCall::Busy | NoCall::Declined => "Your phone is busy, Sir.".into(),
                        NoCall::NoAnswer => "Nobody answers your phone, Sir.".into(),
                        NoCall::NoSuchNumber => "The router doesn't know that number of yours, Sir.".into(),
                        NoCall::NotAllowed => "The router doesn't let me call your phone, Sir.".into(),
                        NoCall::Engaged => "I'm on the phone already, Sir.".into(),
                        NoCall::OffLine | NoCall::Failed => "I couldn't reach your phone, Sir.".into(),
                    }));
                }
                false
            }
        }
    }

    async fn wake(&'static self, label: String, wakes: bool) {
        for round in 0..WAKES {
            if round > 0 {
                tokio::time::sleep(WAKE_AGAIN).await;
            }
            // (Stopped or put off at the PC, or he sits there again: nobody has to be called any more.)
            let up = round > 0 && crate::platform::idle_seconds().is_some_and(|idle| idle < 30);
            if up || smart_alarm::was_stopped() || on_the_phone() || !self.settings().0.alarms {
                return;
            }
            let time = chrono::Local::now().format("%H:%M");
            let begins = match label.as_str() {
                "" if wakes => Begins::Wakes(format!("Sir, it's {time}. Time to get up.")),
                "" => Begins::Says(format!("It's {time}, Sir. That was your alarm.")),
                label => Begins::Says(format!("It's {time}, Sir: {label}.")),
            };
            if self.call_sir(begins, true, smart_alarm::was_stopped).await {
                return;
            }
        }
    }

    /// A call with Sir, from the first word to the last. Whether he was there: a mailbox is
    /// nobody, and neither is who does not wake up.
    async fn with_sir(&'static self, mut call: Call, begins: Begins) -> bool {
        tracing::info!("[PHONE] On the phone with Sir");
        self.app.notice("On the phone with you".to_string());
        DOWN.store(false, Ordering::Release);
        // (Until the code is right it may be anybody: he hears the question for it and nothing else.)
        let (mut here, mut guest) = match &begins {
            Begins::Calls => {
                WITH_OTHERS.store(true, Ordering::Release);
                (None, Some(Busy))
            }
            _ => (Some(Here::with(call.voice.clone())), None),
        };
        let over = call.over();
        tokio::pin!(over);
        let (tell, mut heard_words) = mpsc::unbounded_channel::<String>();
        let mut events = self.app.subscribe();
        let mut look = tokio::time::interval(Duration::from_millis(250));
        let (mut ear, began, mut quiet, mut asked, mut last) = (Ear::new(), Instant::now(), Instant::now(), 0, String::new());
        let mut packet = Instant::now();
        let (mut code, mut wrong, mut ending, mut there, mut nobody) = (None::<String>, 0, false, false, false);
        // (A moment for the phone to reach his ear.)
        tokio::time::sleep(Duration::from_millis(600)).await;
        let mut wakes = false;
        match &begins {
            Begins::Calls => {
                code = Some(String::new());
                self.renders(&call, "Your code, please.").await;
            }
            Begins::Says(line) => {
                // (An alarm that still rings here says its own line, into the call.)
                if !smart_alarm::hush() {
                    self.says(line);
                }
            }
            Begins::Then(line, order) => {
                self.says(line);
                let (app, order) = (self.app.clone(), order.clone());
                tokio::spawn(async move {
                    while app.busy() {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    app.ask(&order, Duration::from_secs(120)).await;
                });
            }
            Begins::Wakes(line) => {
                wakes = true;
                self.says(line);
            }
        }
        loop {
            tokio::select! {
                _ = &mut over => break,
                _ = until(|| DOWN.load(Ordering::Acquire)) => break,
                Ok(HudEvent::AssistantDone { text, .. }) = events.recv() => last = text,
                heard = call.heard.recv() => match heard {
                    None => break,
                    Some(Heard::Key(key)) => if let Some(code) = &mut code {
                        code.push(key);
                        quiet = Instant::now();
                        let _ = tell.send(String::new());
                    },
                    Some(Heard::Sound(pcm)) => {
                        packet = Instant::now();
                        if !ending && self.hear(&call, &mut ear, &pcm, &tell) {
                            quiet = Instant::now();
                        }
                    }
                },
                Some(text) = heard_words.recv() => {
                    quiet = Instant::now();
                    if ending {
                        continue;
                    }
                    if let Some(keys) = &mut code {
                        let right = self.secret(CODE).unwrap_or_default();
                        let spoken = digits(&text);
                        let typed = keys.trim_end_matches('#').to_string();
                        if !right.is_empty() && (typed == right || spoken == right) {
                            code = None;
                            there = true;
                            here = Some(Here::with(call.voice.clone()));
                            guest = None;
                            self.says(crate::briefing::greeting(chrono::Timelike::hour(&chrono::Local::now())));
                        } else if keys.ends_with('#') || typed.len() >= right.len().max(4) || spoken.len() >= 4 {
                            keys.clear();
                            wrong += 1;
                            if wrong >= WRONG {
                                *lock(&self.shut) = Some(Instant::now() + SHUT);
                                tracing::warn!("[PHONE] {WRONG} wrong codes: no call is taken for a while");
                                break;
                            }
                            self.renders(&call, "That's not it. Your code, please.").await;
                        }
                        continue;
                    }
                    if began.elapsed() < Duration::from_secs(25) && mailbox(&text) {
                        tracing::info!("[PHONE] A mailbox answered");
                        nobody = true;
                        break;
                    }
                    // (His own voice, back from the phone.)
                    if text.is_empty() || crate::anti_repeat::reply_similarity(&text, &last) > 0.75 {
                        continue;
                    }
                    there = true;
                    let app = self.app.clone();
                    match step(&text, wakes) {
                        Step::Nothing => {}
                        Step::End => {
                            ending = true;
                            // (Whoever says goodbye to a wake-up call is up.)
                            let _ = wakes && smart_alarm::hush();
                            self.says("Goodbye, Sir.");
                        }
                        Step::Later(minutes) => {
                            ending = true;
                            let mut args = json!({"action": "snooze"});
                            if let Some(minutes) = minutes {
                                args["minutes"] = json!(minutes);
                            }
                            let done = app.tools().execute("set_smart_morning_alarm", &args).await;
                            self.says(done.output.rsplit("Spoken: ").next().unwrap_or("Later, Sir."));
                        }
                        // (The alarm goes on by itself then, with its greeting and the briefing: into the call.)
                        Step::Awake => {
                            wakes = false;
                            if !smart_alarm::hush() {
                                tokio::spawn(async move { app.ask("good morning", Duration::from_secs(120)).await });
                            }
                        }
                        Step::Order => {
                            let _ = std::mem::take(&mut wakes) && smart_alarm::hush();
                            tokio::spawn(async move { app.ask(&text, Duration::from_secs(120)).await });
                        }
                    }
                }
                _ = look.tick() => {
                    // (A line that sends no silence: it is filled in, so his sentence has an end.)
                    if packet.elapsed() > Duration::from_millis(200) && !ending {
                        self.hear(&call, &mut ear, &[0.0; RATE as usize / 4], &tell);
                    }
                    if call.voice.left() > Duration::ZERO || self.app.busy() || self.tts.is_speaking() {
                        quiet = Instant::now();
                        continue;
                    }
                    let still = quiet.elapsed();
                    if code.is_some() {
                        if still > Duration::from_secs(20) {
                            break;
                        }
                        continue;
                    }
                    if ending && still > Duration::from_millis(400) {
                        break;
                    }
                    if ending {
                        continue;
                    }
                    if wakes && still > Duration::from_secs(8) {
                        asked += 1;
                        if asked > 3 {
                            break;
                        }
                        self.says(&format!("Sir? It's {}.", chrono::Local::now().format("%H:%M")));
                    } else if !wakes && still > Duration::from_secs(if asked == 0 { 25 } else { 12 }) {
                        asked += 1;
                        if asked == 1 {
                            self.says("Anything else, Sir?");
                        } else {
                            ending = true;
                            self.says("Goodbye, Sir.");
                        }
                    }
                }
            }
        }
        tracing::info!("[PHONE] Hung up after {} s", began.elapsed().as_secs());
        // (What he was still saying is not said on into the room.)
        if here.is_some() && self.app.busy() {
            self.app.interrupt("The call is over");
        }
        drop((here, guest));
        !nobody && (there || !matches!(begins, Begins::Wakes(_)) && began.elapsed() > Duration::from_secs(4))
    }

    /// Says a line into a call with somebody else, in his built-in voice: the one Sir has made for
    /// himself is for Sir alone.
    async fn says_there(&'static self, call: &Call, line: &str, shown: &mut String) {
        show(shown, "J.A.I.", line);
        self.renders(call, line).await;
    }

    async fn renders(&'static self, call: &Call, line: &str) {
        let text = line.to_string();
        let pcm = tokio::task::spawn_blocking(move || self.tts.render_for_others(&text, Duration::from_secs(40))).await.ok().flatten();
        if let Some(pcm) = pcm {
            call.voice.say(&pcm, crate::tts::KOKORO_RATE);
        }
    }

    /// The next thing they say, `limit` after he has finished at most. None: nothing, or they hung up.
    async fn answer_there(&'static self, call: &mut Call, ear: &mut Ear, limit: Duration) -> Option<String> {
        let mut quiet = Instant::now();
        let over = call.over();
        tokio::pin!(over);
        loop {
            let pcm = tokio::select! {
                _ = &mut over => return None,
                _ = until(|| DOWN.load(Ordering::Acquire)) => return None,
                // (A line that sends no silence.)
                _ = tokio::time::sleep(Duration::from_millis(200)) => vec![0.0; RATE as usize / 5],
                heard = call.heard.recv() => match heard? {
                    Heard::Sound(pcm) => pcm,
                    Heard::Key(_) => continue,
                },
            };
            let speaking = call.voice.left() > Duration::ZERO;
            let (_, said) = ear.hear(&pcm, speaking);
            if speaking || ear.hears_talk() {
                quiet = Instant::now();
            }
            if let Some((clip, voiced)) = said {
                let text = self.words(clip, voiced).await;
                if !raw_words(&text).is_empty() {
                    return Some(text);
                }
            }
            if quiet.elapsed() > limit {
                return None;
            }
        }
    }

    /// The whole errand, and what Sir is told of it.
    async fn errand(&'static self, errand: Errand) -> String {
        let who = errand.who.clone();
        WITH_OTHERS.store(true, Ordering::Release);
        DOWN.store(false, Ordering::Release);
        let _busy = Busy;
        let line = match self.up() {
            Ok(line) => line,
            Err(why) => return why,
        };
        let mut shown = format!("Calling {who}, {}", errand.number);
        crate::kit::show_text(WINDOW, "On the phone", &shown, [430.0, 300.0]);
        let number = errand.number.clone();
        let called = tokio::select! {
            called = line.call(&number, RINGS_OTHERS) => called,
            _ = until(|| DOWN.load(Ordering::Acquire)) => return format!("I hung up before {who} answered, Sir."),
        };
        let mut call = match called {
            Ok(call) => call,
            Err(why) => {
                return match why {
                    NoCall::Busy => format!("{who}'s line is busy, Sir."),
                    NoCall::NoAnswer => format!("{who} doesn't answer, Sir."),
                    NoCall::Declined => format!("{who} declined the call, Sir."),
                    NoCall::NoSuchNumber => format!("The number I have for {who} doesn't exist, Sir."),
                    NoCall::NotAllowed => "The router doesn't let me call that number, Sir.".into(),
                    NoCall::Engaged => "I'm on the phone already, Sir.".into(),
                    NoCall::OffLine | NoCall::Failed => format!("I couldn't get through to {who}, Sir."),
                }
            }
        };
        let mut ear = Ear::new();
        // (Who picks up says something first; a mailbox goes on and on.)
        let first = self.answer_there(&mut call, &mut ear, Duration::from_millis(2_500)).await;
        if let Some(first) = &first {
            show(&mut shown, &who, first);
        }
        let words = format!("{} {}", errand.hello(), errand.words);
        if first.as_deref().is_some_and(mailbox) {
            tokio::time::sleep(Duration::from_millis(1_800)).await;
            self.says_there(&call, &format!("{words} {}", errand.goodbye()), &mut shown).await;
            finished(&call).await;
            return format!("{who}'s mailbox answered, Sir. I left your message there.");
        }
        self.says_there(&call, &words, &mut shown).await;
        let (mut answers, mut talk, mut again) = (Vec::<String>::new(), format!("You: {words}"), false);
        for _ in 0..6 {
            let Some(text) = self.answer_there(&mut call, &mut ear, Duration::from_secs(8)).await else {
                if DOWN.load(Ordering::Acquire) {
                    return format!("I hung up on {who}, Sir, as you said.");
                }
                // (Said once more to who did not follow, and only once.)
                if answers.is_empty() && !std::mem::replace(&mut again, true) && !call.is_over() {
                    self.says_there(&call, &errand.words, &mut shown).await;
                    continue;
                }
                break;
            };
            show(&mut shown, &who, &text);
            talk.push_str(&format!("\n{who}: {text}"));
            if mailbox(&text) && answers.is_empty() {
                tokio::time::sleep(Duration::from_millis(1_800)).await;
                self.says_there(&call, &format!("{words} {}", errand.goodbye()), &mut shown).await;
                finished(&call).await;
                return format!("{who}'s mailbox answered, Sir. I left your message there.");
            }
            if let Some(line) = errand.told_again(&text) {
                self.says_there(&call, &line, &mut shown).await;
                continue;
            }
            answers.push(text.clone());
            // (A question is answered as far as he knows; anything else is the answer he brings back.)
            if !text.trim_end().ends_with('?') {
                self.says_there(&call, if ends(&raw_words(&text)) { errand.goodbye() } else { errand.passes_on() }, &mut shown).await;
                // (They may go on: that belongs to it.)
                if let Some(more) = self.answer_there(&mut call, &mut ear, Duration::from_millis(1_800)).await {
                    show(&mut shown, &who, &more);
                    talk.push_str(&format!("\n{who}: {more}"));
                    answers.push(more);
                }
                break;
            }
            const FROM_THE_MESSAGE: &str = "You are on the phone for your boss and know only the message. Answer the question with the message alone, in one short sentence in its language; if the message does not answer it, write PASS.\n\
                Message: I'm late, I'll be there around eight.\nWhen is she coming? => Around eight.\nCan she bring some bread? => PASS\nMessage: Can you pick me up at five?\nAt five today? => PASS\nWhat time? => At five.\n\
                Message: Ich komme zehn Minuten später.\nWie viel später? => Zehn Minuten.\nSoll ich etwas mitbringen? => PASS";
            let asked = format!("Message: {}\n{text} =>", errand.words);
            let reply = tokio::time::timeout(Duration::from_secs(6), self.app.tools().pim.complete(FROM_THE_MESSAGE, &asked, 40)).await.ok().flatten();
            let reply = reply.map(|r| one_line(&r)).filter(|r| only_from(r, &errand.words)).unwrap_or_else(|| {
                if errand.german { format!("Das weiß ich nicht, aber ich gebe es an {} weiter.", errand.name) } else { format!("I don't know that, but I'll pass it on to {}.", errand.name) }
            });
            talk.push_str(&format!("\nYou: {reply}"));
            self.says_there(&call, &reply, &mut shown).await;
        }
        finished(&call).await;
        let gone = call.is_over();
        drop(call);
        if answers.is_empty() {
            return if gone { format!("{who} hung up without an answer, Sir.") } else { format!("I told {who}, Sir. There was no answer.") };
        }
        // (In their own words, unless there were many.)
        let all = answers.join(" ");
        if all.split_whitespace().count() <= 45 {
            return format!("I reached {who}, Sir. The answer: \u{201C}{all}\u{201D}");
        }
        let instruction = format!("Below is a phone call that you, an assistant, made for your boss. In one short English sentence, tell your boss what {who} answered. Only the sentence, nothing invented.");
        let short = tokio::time::timeout(Duration::from_secs(15), self.app.tools().pim.complete(&instruction, &talk, 80)).await.ok().flatten().map(|r| one_line(&r)).filter(|r| (4..=300).contains(&r.len()));
        format!("I reached {who}, Sir. {}", short.unwrap_or_else(|| format!("The answer: \u{201C}{all}\u{201D}")))
    }
}

/// A model's line without the marks around it.
fn one_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = line.strip_prefix("You:").or_else(|| line.strip_prefix("J.A.I.:")).unwrap_or(line);
    line.trim().trim_matches(['"', '\u{201C}', '\u{201D}', '\u{201E}', '*']).trim().to_string()
}


/// Until everything he said is through the line.
async fn finished(call: &Call) {
    while call.voice.left() > Duration::ZERO && !call.is_over() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
}

/// The call's window: what is said, as it is said. It is kept nowhere.
fn show(shown: &mut String, who: &str, line: &str) {
    shown.push_str(&format!("\n\n{who}: {line}"));
    crate::kit::show_text(WINDOW, "On the phone", shown, [430.0, 300.0]);
}

// -------------------------------------------------------------------------------- tool ----

pub fn only_looks(args: &Value) -> bool {
    matches!(args["action"].as_str(), Some("status" | "setup" | "calls")) || args["action"] == "card" && args["number"].is_null()
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "J.A.I.'s own telephone: call Sir's phone (\"call me\", \"call me and remind me to …\"), call somebody else and tell them or ask them something (\"call Max and tell him I'm late\"), hang up, or let alarms ring Sir's phone too.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["call_me", "call", "hang_up", "alarms", "status", "card", "setup"]},
            "who": {"type": "string", "description": "a contact's name"},
            "number": {"type": "string"},
            "what": {"type": "string", "description": "what to tell or ask them: \"tell him I'm late\""},
            "say": {"type": "string", "description": "what Sir is told or reminded of when he answers"},
            "on": {"type": "boolean"}
        }, "required": ["action"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let text = |key: &str| args[key].as_str().map(str::trim).filter(|v| !v.is_empty());
    let action = args["action"].as_str().unwrap_or("");
    let phone = PHONE.get().ok_or("I have no phone line here, Sir.");
    match action {
        "setup" => {
            crate::gui::open_integrations(Some(crate::stark::QUICK_CONNECTIONS));
            return Ok(say("The phone line's settings are under Telephone.", "Here are the connections, Sir."));
        }
        "alarms" => {
            let on = args["on"].as_bool().unwrap_or(true);
            ctx.config.update(|c| {
                c.telephone.alarms = on;
                c.telephone.alerts &= args["alerts"] != false;
            });
            let line = match (on, phone.is_ok_and(|phone| phone.up().is_ok())) {
                (true, true) => "Your alarms ring your phone as well, Sir.",
                (true, false) => "Your alarms will ring your phone, Sir, once I have a phone line.",
                (false, _) if args["alerts"] == false => "I won't call you any more, Sir, unless you ask me to.",
                (false, _) => "Your alarms ring here only, Sir.",
            };
            return Ok(say(line, line));
        }
        // (It holds the home number: for Sir's own screen.)
        "card" if ctx.caller.guest().is_some() => return Err("That is for Sir to show.".into()),
        "card" => {
            if let Some(number) = text("number") {
                ctx.config.update(|c| c.telephone.own = number.to_string());
            }
            let (own, cc) = ctx.config.read(|c| (c.telephone.own.trim().to_string(), c.whatsapp.default_country_code.clone()));
            if own.is_empty() {
                return crate::missing::run(&json!({"question": "Which number do I ring from, Sir?", "orders": ["your number is {}"], "tool": TOOL}));
            }
            let number = if own.starts_with('*') { own } else { normalize_phone(&own, &cc) };
            crate::kit_desk::show_code(ctx, &card(&number)).await?;
            return Ok(say(format!("J.A.I.'s contact card with {number}, as a code."), "My card, Sir: your phone's camera saves me from there."));
        }
        "calls" => return Ok(say("Only calls to J.A.I.'s own line are known here.", "I only hear my own line, Sir; your phone's calls I can't see.")),
        "elsewhere" => {
            let (who, place) = (text("who").unwrap_or("them"), text("place").unwrap_or("there"));
            let instead = if matches!(who.to_lowercase().as_str(), "me" | "mich") {
                Some((json!({"action": "call_me"}), "ring your phone".to_string()))
            } else {
                let known = ctx.stark.contacts.resolve(who).ok().filter(|c| !c.phone_number.trim().is_empty());
                known.map(|c| (json!({"action": "call", "who": c.name}), format!("call {} from my own line", c.name)))
            };
            let line = match instead.filter(|_| phone.is_ok_and(|phone| phone.up().is_ok())) {
                Some((args, what)) => {
                    let line = format!("I can't call on {place}, Sir. Shall I {what}?");
                    crate::ask_first::hold("call", TOOL, &args, &line);
                    line
                }
                None => format!("I can't call on {place}, Sir."),
            };
            return Ok(say(&line, &line));
        }
        _ => {}
    }
    let phone = phone?;
    if action == "hang_up" {
        if !on_the_phone() {
            return Err("I'm not on the phone, Sir.".into());
        }
        DOWN.store(true, Ordering::Release);
        return Ok(say("Hung up.", "Done, Sir."));
    }
    // (No line: what is missing, and with a yes the place where it is typed in.)
    let up = phone.up();
    if lock(&phone.line).is_none() {
        let line = "I have no phone line yet, Sir. Shall I open the connections?";
        crate::ask_first::hold("set up", TOOL, &json!({"action": "setup"}), line);
        return Ok(say(line, line));
    }
    let (settings, cc) = phone.settings();
    match action {
        "status" => {
            let number = if settings.number.trim().is_empty() { " Your own number is missing." } else { "" };
            let own = Some(settings.own.trim()).filter(|own| !own.is_empty()).map_or_else(String::new, |own| format!(", {own}"));
            let line = up.map_or_else(|why| why, |_| format!("My phone is connected, Sir. I call from your home number{own}.{number}"));
            Ok(say(&line, &line))
        }
        _ if WITH_OTHERS.load(Ordering::Acquire) => Err("I'm on the phone already, Sir.".into()),
        "call_me" if with_sir() => Err("We are on the phone, Sir.".into()),
        "call_me" => {
            up?;
            if settings.number.trim().is_empty() {
                let line = "Your own number is missing, Sir. Shall I open the connections?";
                crate::ask_first::hold("set up", TOOL, &json!({"action": "setup"}), line);
                return Ok(say(line, line));
            }
            let hello = crate::briefing::greeting(chrono::Timelike::hour(&chrono::Local::now()));
            let begins = match (text("say"), text("then")) {
                (Some(what), _) => Begins::Says(format!("{hello} You wanted a call: {}.", what.trim_end_matches('.'))),
                (_, Some(order)) => Begins::Then(hello.to_string(), order.to_string()),
                _ => Begins::Says(format!("{hello} You wanted me to call.")),
            };
            tokio::spawn(phone.call_sir(begins, false, || false));
            Ok(say("Calling your phone.", "I'm calling you, Sir."))
        }
        "call" => {
            let who = text("who").or(text("number")).ok_or("Whom shall I call, Sir?")?;
            let contact = ctx.stark.contacts.resolve(who).ok().filter(|c| !c.phone_number.trim().is_empty());
            let known = contact.as_ref().map(|c| c.phone_number.clone());
            let number = text("number").map(str::to_string).or(known).or_else(|| phone_sip::dialled(who).map(|_| who.to_string())).ok_or_else(|| format!("I have no number for {who}, Sir."))?;
            // (To a friend he says "du", to a business or a doctor "Sie".)
            static FORMAL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:dr|doctor|doktor|herrn?|frau|mr|mrs|ms|prof\w*|praxis|zahn\w*|arzt|ärztin|dentist|firma|gmbh|restaurant|pizzeria|\w*salon|friseur\w*|werkstatt|\w*amt|\w*schule|school|office|büro|shop|store|hotel|bank|apotheke|pharmacy|the)\b"));
            let polite = contact.as_ref().is_none_or(|c| FORMAL.is_match(&c.name));
            let who = contact.map_or_else(|| who.to_string(), |c| c.name);
            if let Some(why) = barred(&number, &cc) {
                return Err(why.into());
            }
            up?;
            let Some(what) = text("what").or(text("say")) else {
                return crate::missing::run(&json!({"question": "What shall I say, Sir?", "orders": [format!("call {who} and tell them {{}}")], "tool": TOOL}));
            };
            if settings.name.trim().is_empty() {
                let line = "I tell people whose assistant I am, Sir, and your name is missing there. Shall I open the connections?";
                crate::ask_first::hold("set up", TOOL, &json!({"action": "setup"}), line);
                return Ok(say(line, line));
            }
            let german = ["+49", "+43"].contains(&cc.as_str()) && ["+49", "+43"].iter().any(|home| normalize_phone(&number, &cc).starts_with(home)) || number.trim().starts_with('*') && crate::brain::looks_german(what);
            // (Said is only what Sir has been asked about.)
            if let Some(words) = text("words").filter(|words| args["confirmed"] == true && lock(&ASKED).take().as_deref() == Some(*words)) {
                let errand = Errand { who: who.clone(), number, words: words.to_string(), name: settings.name.trim().to_string(), german };
                // (Ordered on the phone: once Sir has hung up, and he is rung with the answer.)
                let from_there = with_sir();
                tokio::spawn(async move {
                    if from_there {
                        until(|| !with_sir()).await;
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                    let told = phone.errand(errand).await;
                    if from_there {
                        phone.call_sir(Begins::Says(told), false, || false).await;
                    } else {
                        phone.report(told);
                    }
                    tokio::time::sleep(Duration::from_secs(12)).await;
                    if !on_the_phone() {
                        crate::kit::close_text(WINDOW);
                    }
                });
                let line = if from_there { format!("I'll call {who} once we have hung up, Sir.") } else { format!("I'm calling {who}, Sir.") };
                return Ok(say(&line, &line));
            }
            let name = settings.name.trim();
            let said = tokio::time::timeout(Duration::from_secs(20), ctx.pim.complete(&by_example(german, polite), &format!("{what} =>"), 90)).await.ok().flatten().map(|w| one_line(&w));
            let words = said.filter(|w| fits(what, w)).map_or_else(|| plain_words(what, name, german), |w| introduced(what, &w, name, german));
            let abroad = if normalize_phone(&number, &cc).starts_with(&cc) || number.trim().starts_with('*') { "" } else { " It's a number abroad." };
            let mut args = args.clone();
            (args["who"], args["number"], args["words"], args["confirmed"]) = (json!(who), json!(number), json!(words), json!(true));
            let question = format!("Shall I call {who} and say that, Sir?{abroad}");
            crate::ask_first::hold("call", TOOL, &args, &question);
            *lock(&ASKED) = Some(words.clone());
            Ok(say(format!("{who}, {number}\n\n\u{201C}{words}\u{201D}\n\n{question}"), format!("I would say: {words} {question}")))
        }
        _ => Err("I can call you, or somebody else for you, Sir.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend house for a whole J.A.I. in a hidden session, whose router setting is
    /// `127.0.0.1:<JAI_HOUSE>`: the router, and a phone that does what the lines of the file
    /// `JAI_PHONE` say: "taken" (a call is up), "say <raw 8 kHz s16, or 16 kHz as .hd>" (once he has been quiet),
    /// "over him <raw>" (at once), "keys <digits>", "wait <s>", "ring <number>", "hang up", "ended".
    /// What it hears goes to `JAI_PHONE_HEARS` (16 kHz). `JAI_HOUSE_HD=1`: a line with HD voice. No real line is touched.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn a_pretend_house() {
        use crate::phone_sip::pretend::{router_at, Do};
        use std::sync::Arc;
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let Ok(port) = var("JAI_HOUSE").parse::<u16>() else { return };
        let vault = crate::vault::Vault::open(var("JAI_VAULT_DB")).unwrap();
        vault.set_secret(VAULT_SERVICE, PASSWORD, "test-pass").unwrap();
        vault.set_secret(VAULT_SERVICE, CODE, "2468").unwrap();
        let router = Arc::new(router_at(Account { host: String::new(), user: "jai".into(), password: "test-pass".into() }, "take", port, var("JAI_HOUSE_HD") == "1").await);
        let began = Instant::now();
        let log = move |what: &str| println!("{:7.2} {what}", began.elapsed().as_secs_f32());
        let (queue, heard, spoke) = (Arc::new(Mutex::new(std::collections::VecDeque::<f32>::new())), Arc::new(Mutex::new(Vec::<i16>::new())), Arc::new(Mutex::new(Instant::now())));
        let (phone, talk) = (router.clone(), queue.clone());
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(20));
            for number in 0u16.. {
                tick.tick().await;
                let frame: Vec<f32> = { let mut talk = lock(&talk); (0..FRAME).map(|_| talk.pop_front().unwrap_or(0.0)).collect() };
                phone.packet(&frame, number).await;
            }
        });
        let (phone, all, last) = (router.clone(), heard.clone(), spoke.clone());
        tokio::spawn(async move {
            loop {
                let pcm = phone.hears().await;
                if pcm.iter().any(|s| s.abs() > 0.01) {
                    *lock(&last) = Instant::now();
                }
                lock(&all).extend(pcm.iter().map(|s| (s * 32_767.0) as i16));
            }
        });
        let raw = |path: &str| -> Vec<f32> { std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}")).chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0).collect::<Vec<f32>>() };
        let raw = |path: &str| crate::dsp::resample(&raw(path), if path.ends_with(".hd") { RATE } else { RATE / 2 }, RATE);
        let until = |what: &'static str, done: Box<dyn Fn() -> bool + Send>| async move {
            let since = Instant::now();
            while !done() && since.elapsed() < Duration::from_secs(150) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            log(&format!("{}{what}", if done() { "" } else { "NOT: " }));
        };
        let (mut byes, mut stamp) = (0, 800u32);
        for step in std::fs::read_to_string(var("JAI_PHONE")).unwrap().lines() {
            let (what, rest) = step.split_once(' ').unwrap_or((step, ""));
            let house = router.clone();
            match what {
                "taken" => {
                    until("a call is up", Box::new(move || lock(&house.phone).is_some())).await;
                    *lock(&spoke) = Instant::now();
                }
                "say" => {
                    let spoke = spoke.clone();
                    until("he is quiet", Box::new(move || lock(&spoke).elapsed() > Duration::from_millis(1_600))).await;
                    lock(&queue).extend(raw(rest));
                    log(&format!("the phone says {rest}"));
                    let queue = queue.clone();
                    until("said", Box::new(move || lock(&queue).is_empty())).await;
                }
                "over" => {
                    lock(&queue).extend(raw(rest.trim_start_matches("him ")));
                    log(&format!("the phone says, over him, {rest}"));
                }
                "keys" => {
                    for key in rest.bytes() {
                        stamp += 1_600;
                        router.press(if key == b'#' { 11 } else { key - b'0' }, stamp).await;
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    log("keys pressed");
                }
                "wait" => tokio::time::sleep(Duration::from_secs_f32(rest.parse().unwrap())).await,
                "ring" => router.does(Do::Ring(rest.to_string())),
                "hang" => {
                    router.does(Do::HangUp);
                    *lock(&router.phone) = None;
                }
                "ended" => {
                    let from = byes;
                    until("the call is over", Box::new(move || house.count("BYE") > from)).await;
                    byes = router.count("BYE");
                    *lock(&router.phone) = None;
                }
                _ => panic!("{step}"),
            }
        }
        println!("requests: {:?}", lock(&router.seen));
        std::fs::write(var("JAI_PHONE_HEARS"), lock(&heard).iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }

    /// The owner, 2026-12-29: "I should be able to safe JAI as a contact in my phone".
    #[test]
    fn his_card_is_read_by_a_phone() {
        for said in [
            "Save yourself in my phone", "save yourself as a contact in my phone", "Add yourself to my contacts", "give me your contact card", "Show me your contact card.", "How do I save you as a contact?",
            "Can I save you in my phone as a contact?", "Speicher dich in meinem Handy", "Trag dich in meine Kontakte ein", "Zeig mir deine Visitenkarte", "Wie speichere ich dich als Kontakt?",
        ] {
            assert_eq!(command(said), Some(json!({"action": "card"})), "{said}");
            assert!(only_looks(&json!({"action": "card"})));
        }
        for (said, number) in [("Your number is 0123 456789", "0123 456789"), ("your phone number is +49 123 456789.", "+49 123 456789"), ("Deine Nummer ist 0123/456789", "0123/456789")] {
            assert_eq!(command(said), Some(json!({"action": "card", "number": number})), "{said}");
        }
        for said in ["save my number", "add Max to my contacts", "show me the contacts", "my number is 0123 456789", "save this in my phone"] {
            assert_ne!(command(said).map(|args| args["action"].clone()), Some(json!("card")), "{said}");
        }
        let card = card(&normalize_phone("0123 456789", "+49"));
        assert!(card.contains("\r\nTEL;TYPE=VOICE:+49123456789\r\n") && card.contains("FN:J.A.I.") && crate::satellite::qr_matrix(&card).is_some(), "{card}");
        assert_eq!(command("Call Max on WhatsApp"), Some(json!({"action": "elsewhere", "who": "Max", "place": "WhatsApp"})));
        assert_eq!(command("Ruf Max über Discord an"), Some(json!({"action": "elsewhere", "who": "Max", "place": "Discord"})));
        assert_eq!(command("Did Max call?"), Some(json!({"action": "calls"})));
        for said in ["Who tried to call me?", "Who called me today?", "Any missed calls?", "Wer hat mich angerufen?"] {
            assert_eq!(command(said), Some(json!({"action": "calls"})), "{said}");
        }
        assert_eq!(command("Hat Max angerufen?"), Some(json!({"action": "calls"})));
        for said in ["did anyone call me?", "did you call me?", "Hat jemand angerufen?", "Has the game called?"] {
            assert_ne!(command(said), Some(json!({"action": "calls"})), "{said}");
        }
        for said in ["What's your number?", "Wie ist deine Nummer?", "Give me your phone number"] {
            assert_eq!(command(said), Some(json!({"action": "status"})), "{said}");
        }
        assert_eq!(command("Gib mir einen Anruf"), Some(json!({"action": "call_me"})));
    }

    /// Nothing is said in anybody's ear that Sir has not said yes to.
    #[test]
    fn a_models_words_are_taken_only_where_they_fit() {
        for (what, words) in [("ask him when he's coming", "Wann kommst du?"), ("tell her I'm late", "Ich komme zu spät."), ("ask her to bring the blue jacket", "Bring bitte die blaue Jacke mit."), ("order two pizzas", "I'd like to order two pizzas.")] {
            assert!(fits(what, words), "{what}: {words}");
        }
        for (what, words) in [
            ("ask him when he's coming", "Er sagt, er kommt morgen."), ("tell her I'm late", "Are you late?"), ("sag ihr, sie soll ihre Jacke mitbringen", "Sag ihr, sie soll ihre Jacke mitbringen."),
            ("ask her how she is", "I'm sorry, but I cannot fulfill this request."), ("tell him hello", ""),
        ] {
            assert!(!fits(what, words), "{what}: {words}");
        }
        assert_eq!(introduced("ask him when he's coming", "Wann kommst du?", "Erika", true), "Erika fragt: Wann kommst du?");
        assert_eq!(introduced("tell her I'm late", "I'm late.", "Erika", false), "Erika says: I'm late.");
        assert_eq!(introduced("order two pizzas", "I'd like to order two pizzas.", "Erika", false), "I'd like to order two pizzas.");
        for (reply, words, may) in [
            ("Around eight.", "Erika says: I'm late, I'll be there around eight.", true), ("Because I'm sick.", "Erika says: I can't come tonight because I'm sick.", true), ("Zwei.", "Ich möchte zwei Pizzen bestellen.", true),
            ("PASS", "Erika says: I'm late.", false), ("Large.", "I'd like to order two pizzas.", false), ("Yes, at eight.", "The party starts at eight.", false), ("It is.", "It is late.", false),
        ] {
            assert_eq!(only_from(reply, words), may, "{reply}");
        }
        let errand = Errand { who: "Max".into(), number: "0151555".into(), words: "Erika fragt: Wann kommst du?".into(), name: "Erika".into(), german: true };
        for (text, who, again) in [
            ("Wer ist da?", true, false), ("Hallo, wer spricht denn da?", true, false), ("Bist du ein Roboter?", true, false), ("Who is this?", true, false), ("Wie bitte?", false, true), ("Können Sie das bitte noch einmal wiederholen?", false, true),
            ("Sorry, what?", false, true), ("Um sieben.", false, false), ("Was soll ich mitbringen?", false, false), ("What does she want?", false, false),
        ] {
            let told = errand.told_again(text);
            assert_eq!((told.as_deref().is_some_and(|t| t.starts_with("Ich bin Jay, ein KI-Assistent")), told.as_deref() == Some("Erika fragt: Wann kommst du?")), (who, again), "{text}");
        }
        for polite in [false, true] {
            let shown = by_example(true, polite);
            assert!(shown.contains("\nask her when she's coming => Wann kommst du?") != polite && shown.contains("frag ihn, ob er morgen Zeit hat => Ha") && shown.lines().count() == 18, "{shown}");
        }
    }

    #[test]
    fn orders_for_the_telephone() {
        let me = |more: Value| {
            let mut args = json!({"action": "call_me"});
            args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            Some(args)
        };
        for said in ["Call me", "call my phone.", "Please call me now", "Can you call me?", "give me a call", "ring me", "Ruf mich an", "Ruf bitte mein Handy an"] {
            assert_eq!(command(said), me(json!({})), "{said}");
        }
        assert_eq!(command("Call the police"), Some(json!({"action": "call", "who": "the police", "number": "112"})));
        assert_eq!(command("Call me and remind me to take the pizza out."), me(json!({"say": "take the pizza out"})));
        assert_eq!(command("call me and say that your download is done"), me(json!({"say": "your download is done"})));
        assert_eq!(command("Call me and read me the news"), me(json!({"then": "read me the news"})));
        for (said, on) in [("Call me when my alarm goes off", true), ("don't call me when my alarm rings anymore", false), ("wake me up by phone", true), ("Ruf mich an, wenn mein Wecker klingelt", true), ("ruf mich nicht mehr an, wenn mein Wecker klingelt", false), ("my alarms should also call me", true)] {
            assert_eq!(command(said), Some(json!({"action": "alarms", "on": on})), "{said}");
        }
        assert_eq!(command("Call Max and tell him I'm late."), Some(json!({"action": "call", "who": "Max", "what": "tell him I'm late"})));
        assert_eq!(command("Ruf Max an und frag ihn, ob er heute Zeit hat"), Some(json!({"action": "call", "who": "Max", "what": "frag ihn, ob er heute Zeit hat"})));
        assert_eq!(command("call the pizzeria at 0711 12345 and order two pizzas"), Some(json!({"action": "call", "who": "the pizzeria", "number": "0711 12345", "what": "order two pizzas"})));
        assert_eq!(command("call 0711 12345 and ask when they open"), Some(json!({"action": "call", "who": "0711 12345", "number": "0711 12345", "what": "ask when they open"})));
        assert_eq!(command("is your phone connected?"), Some(json!({"action": "status"})));
        for setup in ["set up your phone", "Phone settings", "I'd like to set up your phone line", "How do I set up your phone line?", "Help me set up your phone", "Telefoneinstellungen", "Wie richte ich dein Telefon ein?", "How can you call me?"] {
            assert_eq!(command(setup), Some(json!({"action": "setup"})), "{setup}");
        }
        assert_eq!(command("When my alarm goes off, call me"), Some(json!({"action": "alarms", "on": true})));
        assert_eq!(command("Stop calling me!"), Some(json!({"action": "alarms", "on": false, "alerts": false})));
        assert_eq!(command("Ruf mich nicht mehr an"), command("don't call me any more"));
        assert_eq!((command("Call me and tell me"), command("Give Max a call"), command("call Max back")), (command("call me"), command("call Max"), command("call Max")));
        assert_eq!((command("What's your phone number?"), command("Are you able to call people?")), (Some(json!({"action": "status"})), Some(json!({"action": "status"}))));
        assert_eq!((command("Phone Max"), command("phone or tablet")), (command("call Max"), None));
        assert!(command("Phone my mom").is_some() && command("phone the dentist").is_some());
        assert_eq!(command("call Max, tell him I'm late").map(|args| args["what"].clone()), Some(json!("tell him I'm late")));
        assert!(goes_on("Call Max", "tell him I'm late") && goes_on("call me", "read me the news") && !goes_on("Call Max", "open Discord") && !goes_on("open Discord", "tell him I'm late"));
        assert_eq!(time_first("Call Max in ten minutes and tell him I'm on my way").as_deref(), Some("in ten minutes Call Max and tell him I'm on my way"));
        assert_eq!(time_first("Call Max at midnight and wish him a happy new year").as_deref(), Some("at midnight Call Max and wish him a happy new year"));
        for later in ["Call Max tomorrow morning", "Call Max this evening", "Call Max later today", "Call Max on Monday", "Ruf Max morgen früh an", "Ruf morgen Max an", "Ruf heute Abend Mama an"] {
            assert_eq!(command(later), None, "{later}");
        }
        for later in ["Call Max at midnight", "Call Max tonight", "Call my mom tomorrow", "Ruf Max um Mitternacht an", "Call Max later"] {
            assert_eq!(command(later), None, "{later}");
        }
        assert_eq!(time_first("Ruf Max in zehn Minuten an und sag ihm, dass ich komme").as_deref(), Some("in zehn Minuten Ruf Max an und sag ihm, dass ich komme"));
        for said in ["Call Max and open Discord", "call Max in ten minutes", "Call me Max", "call it a day", "call me when the download is done", "call him", "Hang up", "call a friend", "who did call me", "call me in ten minutes", "phone", "ring my phone", "call Max on my phone", "connect my phone"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(with_reason("call me", "when your download is done").as_deref(), Some("call me and say that your download is done"));
        assert_eq!((with_reason("open Discord", "when your download is done"), with_reason("call me", "in ten minutes")), (None, None));
    }

    #[test]
    fn what_he_says_in_a_call() {
        for (said, wakes, want) in [
            ("I'm up.", true, Step::Awake),
            ("Yes, okay, I'm awake", true, Step::Awake),
            ("Ja, ich bin wach.", true, Step::Awake),
            ("Five more minutes", true, Step::Later(Some(5))),
            ("Noch zehn Minuten.", true, Step::Later(Some(10))),
            ("snooze", true, Step::Later(None)),
            ("What's the weather?", true, Step::Order),
            ("Okay, thanks, bye Jay", false, Step::End),
            ("That's all, thank you", false, Step::End),
            ("That's all.", false, Step::End),
            ("Yes", false, Step::Order),
            ("Set a timer for five more minutes", false, Step::Order),
            ("...", false, Step::Nothing),
        ] {
            assert_eq!(step(said, wakes), want, "{said}");
        }
        assert!(mailbox("Der gewünschte Gesprächspartner ist zurzeit nicht erreichbar.") && mailbox("Please leave a message after the tone") && !mailbox("Hallo, wer ist da?"));
        assert_eq!((digits("1, 2, 3, 4."), digits("one two three four"), digits("my code is 1234")), ("1234".into(), "1234".into(), "1234".into()));
    }

    #[test]
    fn whose_number_it_is_and_which_he_never_dials() {
        assert!(same("0151 2345678", "+49 151 2345678", "+49") && same("00491512345678", "01512345678", "+49") && same("620", "**620", "+49"));
        assert!(!same("01512345679", "01512345678", "+49") && !same("", "", "+49") && !same("0151", "01512345678", "+49"));
        for number in ["112", "110", "911", "0900 123456", "+49 900 123456", "116117", "0180 5 1234", "11833"] {
            assert!(barred(number, "+49").is_some(), "{number}");
        }
        for number in ["0151 2345678", "+43 660 1234567", "**620", "0711 12345"] {
            assert!(barred(number, "+49").is_none(), "{number}");
        }
    }

    #[test]
    fn he_says_who_he_is_and_what_was_asked() {
        let errand = Errand { who: "Max".into(), number: "0151 2345678".into(), words: String::new(), name: "Erika".into(), german: true };
        assert_eq!(errand.hello(), "Hallo Max, hier ist Jay, der KI-Assistent von Erika.");
        assert_eq!(Errand { who: "0711 12345".into(), german: false, ..errand }.hello(), "Hello, this is Jay, the AI assistant of Erika.");
        assert_eq!(plain_words("tell him that I'm late", "Erika", false), "Erika says: I'm late.");
        assert_eq!(plain_words("frag ihn, ob er Zeit hat", "Erika", true), "Erika fragt: ob er Zeit hat?");
        assert_eq!(one_line("\n\"Max, Erika is late.\"\nMore"), "Max, Erika is late.");
    }

    #[test]
    fn talk_over_him_is_noticed_and_his_echo_is_not() {
        let tone = |level: f32, ms: usize| -> Vec<f32> { (0..ms * 16).map(|i| (i as f32 * 0.35).sin() * level).collect() };
        let mut ear = Ear::new();
        assert_eq!(ear.hear(&tone(0.0005, 600), true), (false, None));
        assert!(!ear.hear(&tone(0.01, 900), true).0, "an echo");
        let mut ear = Ear::new();
        ear.hear(&tone(0.0005, 600), true);
        assert!(ear.hear(&tone(0.2, 700), true).0, "talk");
        let (_, said) = ear.hear(&tone(0.0005, 900), false);
        assert!(said.is_some_and(|(clip, voiced)| voiced > 500 && clip.len() > 10_000));
        // A bare "yes" is short.
        let mut ear = Ear::new();
        ear.hear(&tone(0.0005, 600), false);
        ear.hear(&tone(0.2, 200), false);
        assert!(ear.hear(&tone(0.0005, 900), false).1.is_some());
    }
}
