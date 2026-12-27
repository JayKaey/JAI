//! His larger mind: while no game and no call runs, a language model twice the size of his own
//! answers from the graphics card. Sir switches it on ("use the larger language model", or the
//! settings); off as he comes, for its file is 2.7 GB.
//!
//! Measured on 2026-12-27 with a GeForce RTX 3060 Ti: an answer in 0.7 s instead of 2, and of a
//! hundred new little stories with numbers 90 right and 2 wrong instead of 82 and 7, for 3 GB of the
//! card's memory.
//!
//! His own model stays loaded on the processor with its prompts read, so nobody ever waits for the
//! larger one: it takes the lead (`LlmRuntime::led_by`) once it has read the prompts too, and gives
//! it back when a game or a call begins, the Workshop works, the card fills up or he stands by. A
//! request it leaves unanswered goes to his own (`LlmRuntime::post`).

use crate::brain::Brain;
use crate::config::{JaiConfig, LARGER_MODEL};
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::runtime::{model_file, LlmRuntime, Phase, Profile};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

pub const TOOL: &str = "larger_mind";

/// The card's free memory (MB) it comes with: 3,030 for itself and room for his hearing (1,500) …
const COMES_MB: u64 = 4_700;
/// … and what must stay free beside it.
const LEAVES_MB: u64 = 700;
const LOOKS: Duration = Duration::from_secs(2);
/// How long it may finish a sentence when it must go.
const FINISHES: Duration = Duration::from_secs(6);
/// An engine that does not come up is left alone for this long.
const RESTS: Duration = Duration::from_secs(600);

/// His own engine and the larger one, while there is one.
static ENGINES: Mutex<Option<(Arc<LlmRuntime>, Arc<LlmRuntime>)>> = Mutex::new(None);

fn engine() -> Option<Arc<LlmRuntime>> {
    ENGINES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, larger)| Arc::clone(larger))
}

/// The model that answers in his own one's place just now.
pub fn answering() -> Option<String> {
    let engines = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    engines.as_ref().filter(|(own, _)| own.leader().is_some()).map(|(own, _)| own.answers_with())
}

/// When it last did not come up.
static FAILED: Mutex<Option<Instant>> = Mutex::new(None);

fn failed(at: Option<Instant>) {
    *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = at;
}

fn rests() -> bool {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < RESTS)
}

/// It leads from now on. False: the Workshop or a restart sent it away while it read its prompts.
fn takes_the_lead(larger: &Arc<LlmRuntime>) -> bool {
    let engines = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    let Some((own, _)) = engines.as_ref().filter(|(_, there)| Arc::ptr_eq(there, larger)) else { return false };
    own.led_by(Some(Arc::clone(larger)));
    true
}

/// Whether this device has a card for it (its engine for the card is built for x86-64 only).
fn has_card() -> bool {
    cfg!(target_arch = "x86_64") && crate::stt::has_card()
}

/// Whether the card's memory has room: to come, or (`there`) to stay.
fn has_room(there: bool, free_mb: Option<u64>) -> bool {
    free_mb.is_some_and(|free| free >= if there { LEAVES_MB } else { COMES_MB })
}

/// What keeps it off the card just now, as he says it.
fn hindrance(there: bool) -> Option<&'static str> {
    match crate::workshop::busy() {
        Some("GAME") => return Some("while a game runs"),
        Some(_) => return Some("during a call"),
        None if crate::workshop::working() => return Some("while my Workshop has the card"),
        None if crate::vram_guard::is_dormant() => return Some("while I stand by"),
        None => {}
    }
    (!has_room(there, crate::stt::card().map(|(_, free)| free))).then_some("while the card's memory is full")
}

fn profile(cfg: &JaiConfig, engine_dir: PathBuf) -> Profile {
    let mut larger = Profile::voice(cfg);
    larger.args.extend(["-ngl", "99", "--poll", "0"].map(String::from));
    Profile { engine_dir, model: LARGER_MODEL.into(), threads: 2, port: cfg.llm_port.saturating_add(48), log: "jai-larger-mind.log", place: "on the graphics card", ..larger }
}

/// Looks every two seconds whether the larger model may lead, for as long as J.A.I. runs.
pub async fn watch(brain: Brain) {
    let (own, config) = (Arc::clone(brain.llm()), brain.tools().config.clone());
    loop {
        tokio::time::sleep(LOOKS).await;
        if own.stopped() {
            return end();
        }
        let there = engine();
        let on = config.read(|c| c.larger_mind);
        if !on {
            failed(None);
        }
        let wanted = on && brain.has_read_its_prompts() && has_card();
        if !wanted && there.is_none() {
            continue;
        }
        let may = wanted && hindrance(there.is_some()).is_none();
        match there {
            None if may && !rests() => {
                let cfg = config.snapshot();
                match crate::installer::card_engine(Path::new(&cfg.llm_runtime_dir), &|line| debug!("[MIND] {line}")).await {
                    Ok(dir) => *ENGINES.lock().unwrap_or_else(|e| e.into_inner()) = Some((Arc::clone(&own), LlmRuntime::start_with(&cfg, profile(&cfg, dir)))),
                    Err(e) => {
                        warn!("[MIND] No engine for the graphics card: {e}");
                        failed(Some(Instant::now()));
                    }
                }
            }
            None => {}
            Some(_) if !may => step_aside().await,
            Some(larger) => match larger.status().phase {
                Phase::Ready if own.leader().is_none() => {
                    // (The very first time the card's driver builds its programs for it, for most of
                    // a minute: a game that starts meanwhile does not wait for that.)
                    let wanted_no_more = async {
                        while config.read(|c| c.larger_mind) && hindrance(true).is_none() {
                            tokio::time::sleep(LOOKS).await;
                        }
                    };
                    let read = tokio::select! {
                        read = brain.introduce(&larger) => Some(read),
                        () = wanted_no_more => None,
                    };
                    if !(read == Some(true) && takes_the_lead(&larger)) && engine().is_some_and(|there| Arc::ptr_eq(&there, &larger)) {
                        if read.is_some() {
                            failed(Some(Instant::now()));
                        }
                        step_aside().await;
                    }
                }
                Phase::Unavailable => {
                    warn!("[MIND] The larger model did not come up: {}", larger.status().detail);
                    failed(Some(Instant::now()));
                    step_aside().await;
                }
                _ => {}
            },
        }
    }
}

/// His own model leads again at once; the larger one ends when it has said its sentence.
pub async fn step_aside() {
    let Some((own, larger)) = ENGINES.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let led = own.leader().is_some();
    own.led_by(None);
    let since = Instant::now();
    while led && since.elapsed() < FINISHES && larger.is_writing().await {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    larger.shutdown();
    info!("[MIND] The larger model has left the graphics card");
}

/// J.A.I. quits.
pub fn end() {
    if let Some((own, larger)) = ENGINES.lock().unwrap_or_else(|e| e.into_inner()).take() {
        own.led_by(None);
        larger.shutdown();
    }
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Which language model J.A.I. thinks with: the larger, smarter one on the graphics card while no game or call runs, or only his small one on the processor. 'status': which one answers now.",
    "parameters":{"type":"object","properties":{"use":{"type":"string","enum":["larger","small","status"]}},"required":["use"]}}})
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static ASKS: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
        const MODEL: &str = r"(?:(?:language |ai |sprach|ki[- ]?)?(?:model|modell|brain|mind|llm|gehirn))";
        const LARGER: &str = r"(?:larger|bigger|large|big|smarter|größere[ns]?|große[ns]?|klügere[ns]?)";
        const SMALL: &str = r"(?:smaller|small|little|normal|usual|kleinere[ns]?|kleine[ns]?|normale[ns]?)";
        const THE: &str = r"(?:the |your |das |dein(?:e|en|em)? |den |dem )?";
        const USE: &str = r"(?:use|switch (?:over |back )?to|change (?:back )?to|go back to|(?:turn|switch) on|activate|enable|think with|(?:nimm|benutze?|nutze|verwende)(?: wieder| jetzt)?|aktiviere|wechs(?:le|el) (?:wieder )?(?:zu|zum|auf))";
        const CHIP: &str = r"(?:the |my )?(?:graphics card|gpu|processor|cpu)";
        const AGAIN: &str = r"(?: (?:again|now|from now on|instead|wieder|jetzt|ab jetzt))?";
        const YOURS: &str = r"(?:think|run (?:yourself|your (?:brain|mind|(?:language )?model)))";
        [
            ("larger", format!(r"^(?:{USE} {THE}{LARGER} {MODEL}|(?:turn|switch) {THE}{LARGER} {MODEL} on|(?:schalte?|mach) {THE}{LARGER} {MODEL} (?:ein|an)|(?:set|change|switch) {THE}{MODEL} to {THE}{LARGER}(?: one)?|{YOURS} on (?:the |my )?(?:graphics card|gpu)|denk(?:e)? auf (?:der|meiner) grafikkarte){AGAIN}$")),
            ("small", format!(r"^(?:{USE} {THE}{SMALL} {MODEL}|(?:(?:turn|switch) off|deactivate|disable|stop using|deaktiviere) {THE}{LARGER} {MODEL}|(?:turn|switch) {THE}{LARGER} {MODEL} off|(?:schalte?|mach) {THE}{LARGER} {MODEL} (?:aus|ab)|(?:set|change|switch) {THE}{MODEL} (?:back )?to {THE}{SMALL}(?: one)?|{YOURS} on (?:the |my )?(?:processor|cpu)|denk(?:e)? auf (?:dem|meinem) prozessor){AGAIN}$")),
            ("status", format!(r"^(?:(?:which|what) {MODEL} (?:are you|are you (?:using|running|thinking with|on)|do you (?:use|run|think with)|is (?:running|answering|loaded))|(?:are you using|do you use) {THE}{LARGER} {MODEL}|is {THE}{LARGER} {MODEL} (?:on|running|active|loaded)|how (?:big|large|good) is your {MODEL}|(?:are|do) you (?:running |thinking |run |think )?on {CHIP}(?: or (?:on )?{CHIP})?|welches {MODEL} (?:benutzt|verwendest|nutzt) du|(?:läufst|denkst|rechnest) du auf (?:der grafikkarte|dem prozessor)(?: oder (?:auf )?(?:der grafikkarte|dem prozessor))?)(?: (?:right )?now| at the moment| gerade| jetzt)?$")),
        ]
        .map(|(which, pattern)| (which, re(&pattern)))
    });
    // "Why are you so slow?", "be smarter", "warum bist du so dumm?": what he answers with, and what would mend it.
    static COMPLAINT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:why (?:are you|do you (?:answer|think|react)) (?:being )?(?:so |that )?(?:slow|slowly|stupid|dumb)(?: today)?|you(?:re| are) (?:so |too |very |pretty |really )?(?:slow|stupid|dumb)(?: today)?",
            r"|(?:please )?(?:be|get|become) (?:smarter|cleverer|faster|quicker)|(?:can you )?(?:think|try) (?:harder|faster)|can you be (?:smarter|faster|quicker)|use your brain",
            r"|warum (?:bist|antwortest) du so (?:langsam|dumm)|du bist (?:so |zu |echt |ganz schön )?(?:langsam|dumm)|(?:sei|werde) (?:klüger|schlauer|schneller)|denk (?:schneller|besser nach))$"
        ))
    });
    ASKS.iter().find(|(_, asks)| asks.is_match(s)).map(|(which, _)| json!({ "use": which })).or_else(|| COMPLAINT.is_match(s).then(|| json!({ "use": "better" })))
}

/// "Qwen3.5-4B-Q4_K_M.gguf" as he says it: "Qwen3.5 4B".
fn called(model: &str) -> String {
    let file = model_file(model).trim_end_matches(".gguf");
    file.split("-Q").next().unwrap_or(file).replace('-', " ")
}

/// Sets the switch, and keeps the way back for "undo that".
fn switch(ctx: &ToolContext, on: bool) {
    if ctx.config.read(|c| c.larger_mind) != on {
        ctx.config.update(|c| c.larger_mind = on);
        let (done, back) = if on { ("the small model answers again", "small") } else { ("the larger model comes back", "larger") };
        crate::undo::keep(crate::undo::Step { done, interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({ "use": back }))] });
    }
}

/// What he says of it, wherever it stands.
fn told(small: &str, larger: &str, leads: bool, there: Option<(Phase, String)>, hindered: Option<&str>, fetched: bool) -> String {
    let comes = || format!("{small} on the processor, Sir. The larger one is getting ready on the graphics card.");
    match there {
        _ if leads => format!("{larger}, Sir, on the graphics card."),
        Some((Phase::Installing, how_far)) => format!("{small} on the processor, Sir. The larger one is on its way: {how_far}."),
        Some(_) => comes(),
        None => match hindered {
            Some(why) => format!("{larger} on the graphics card, Sir, and {small} on the processor {why}."),
            None if rests() => format!("{small} on the processor, Sir. The larger one did not come up, and I try it again within ten minutes."),
            None if !fetched => format!("I'm fetching {larger}, Sir: 2.7 GB. Until it is here, {small} answers."),
            None => comes(),
        },
    }
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let status = args["use"] != "larger" && args["use"] != "small";
    if !status && (crate::platform::hands_off() || crate::live_self_tester::dry()) {
        return Ok(say("Would change the language model he thinks with (not from a test).", "Done, Sir."));
    }
    let (small, models_dir) = ctx.config.read(|c| (called(&c.primary_model), PathBuf::from(&c.llm_models_dir)));
    let larger = called(LARGER_MODEL);
    if args["use"] == "small" {
        switch(ctx, false);
        let line = format!("{small} on the processor answers from now on, Sir.");
        return Ok(say(&line, &line));
    }
    let asked = args["use"] == "larger";
    if !asked && !ctx.config.read(|c| c.larger_mind) {
        if args["use"] == "better" && has_card() {
            // (His yes switches it on.)
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "use": "larger" }), terminate: None });
            let line = format!("{small} on the processor answers you, Sir. Shall I use the larger model on your graphics card?");
            return Ok(say(&line, &line));
        }
        let line = format!("{small}, Sir, on the processor.");
        return Ok(say(&line, &line));
    }
    if !has_card() {
        let line = format!("The larger model needs a graphics card, Sir, and I find none here. {small} answers.");
        return Ok(say(&line, &line));
    }
    if asked {
        failed(None);
        switch(ctx, true);
    }
    let there = engine().map(|e| e.status()).map(|status| (status.phase, status.detail));
    let leads = ctx.pim.llm().is_some_and(|llm| llm.leader().is_some());
    let line = told(&small, &larger, leads, there, hindrance(false), models_dir.join(model_file(LARGER_MODEL)).is_file());
    Ok(say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_where_there_is_room_and_goes_before_the_card_is_full() {
        assert!(has_room(false, Some(5_600)) && !has_room(false, Some(4_000)) && !has_room(false, None));
        assert!(has_room(true, Some(2_500)) && !has_room(true, Some(600)));
        let line = profile(&JaiConfig::default(), PathBuf::from("runtime/llama-vulkan"));
        assert!(line.args.windows(2).any(|a| a == ["-ngl", "99"]) && line.model.contains("4B") && line.port != JaiConfig::default().llm_port);
        assert_eq!(called(LARGER_MODEL), "Qwen3.5 4B");
    }

    /// Nothing is promised that is not on its way.
    #[test]
    fn he_says_where_it_stands() {
        let says = |leads, there: Option<(Phase, &str)>, hindered, fetched| told("small", "large", leads, there.map(|(phase, detail)| (phase, detail.to_string())), hindered, fetched);
        assert_eq!(says(true, Some((Phase::Ready, "")), Some("while the card's memory is full"), true), "large, Sir, on the graphics card.");
        assert_eq!(says(false, Some((Phase::Installing, "34 %")), None, false), "small on the processor, Sir. The larger one is on its way: 34 %.");
        // (It loads: that its own weight fills the card is no hindrance.)
        assert_eq!(says(false, Some((Phase::Starting, "")), Some("while the card's memory is full"), true), "small on the processor, Sir. The larger one is getting ready on the graphics card.");
        // (Nothing is fetched beside a game.)
        assert_eq!(says(false, None, Some("while a game runs"), false), "large on the graphics card, Sir, and small on the processor while a game runs.");
        assert!(says(false, None, None, false).starts_with("I'm fetching large"));
        assert_eq!(says(false, None, None, true), says(false, Some((Phase::Starting, "")), None, true));
        failed(Some(Instant::now()));
        assert!(says(false, None, None, false).contains("did not come up"));
        failed(None);
    }

    /// A complaint is told where it stands: a question may ask for that, the switch itself not.
    #[test]
    fn why_he_is_slow_is_told_in_a_real_turn() {
        for said in ["Why are you so slow?", "You're so slow.", "Warum bist du so langsam?"] {
            assert_eq!(crate::phrasings::route(said), Some((TOOL.to_string(), json!({ "use": "better" }))), "{said}");
        }
        assert!(!crate::tools::only_looks(TOOL, &json!({ "use": "larger" })));
    }

    #[test]
    fn he_is_told_which_model_to_think_with() {
        for (said, which) in [
            ("use the larger language model", "larger"),
            ("switch to the bigger model", "larger"),
            ("use your bigger brain", "larger"),
            ("think on the graphics card", "larger"),
            ("run your brain on the gpu", "larger"),
            ("benutze das größere sprachmodell", "larger"),
            ("switch the larger language model on", "larger"),
            ("set the language model to the larger one", "larger"),
            ("nimm wieder das kleine modell", "small"),
            ("which ai model are you", "status"),
            ("how big is your language model", "status"),
            ("are you running on the cpu or the gpu", "status"),
            ("schalte das größere modell ein", "larger"),
            ("switch off the larger language model", "small"),
            ("turn the larger model off again", "small"),
            ("use the small model again", "small"),
            ("switch back to the smaller model", "small"),
            ("turn off the larger language model", "small"),
            ("think on the processor again", "small"),
            ("which language model are you using", "status"),
            ("what model do you use", "status"),
            ("is the larger model on", "status"),
            ("welches sprachmodell benutzt du gerade", "status"),
        ] {
            assert_eq!(command(said), Some(json!({ "use": which })), "{said}");
        }
        for other in ["make the model larger", "show me the big model", "use the larger font", "run the game on the gpu", "which model is this", "what model is my graphics card", "use my big monitor", "think again"] {
            assert_eq!(command(other), None, "{other}");
        }
    }
}
