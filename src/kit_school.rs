//! School things Sir tells J.A.I. himself (2026-11-16): his points ("I got 13 points in
//! physics", "ich habe 13 Punkte in Physik"), kept in the kit's store, with the average per
//! subject and overall and what the next test needs to lift a subject to the next whole point.
//!
//! Points are the Oberstufe's 0-15; they are his own words, never read from WebUntis.
//!
//! From WebUntis (and itslearning's assignments) it also builds:
//! - tomorrow in one line ("what do I need tomorrow?"): the lessons, what to pack for them (a
//!   list he teaches: "for PE I need my sports kit") and the exams with their lesson number,
//! - the homework block, ticked off by voice ("maths homework done"), ticks kept by id,
//! - a study plan for the exams of the next three weeks: short sessions on the days before
//!   each; into the calendar only after his yes.

use crate::kit::say;
use crate::webuntis_client::{holiday_meant, holiday_name, holiday_on, school_after, Holiday, Lesson, LessonStatus};
use chrono::{Datelike, Duration as Days, NaiveDate, NaiveTime};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// What he packs for a subject: key = subject, value = the items as he said them.
pub const PACK_ITEMS: &str = "pack_items";
/// Homework he ticked off: key = the homework's id.
pub const HOMEWORK_DONE: &str = "homework_done";
/// Homework he told himself: key = when, value = {subject, date, text}.
const HOMEWORK_OWN: &str = "homework_own";

/// His points: key = when he said them, value = {subject, points}.
pub const GRADES: &str = "grades";

const SUBJECT: &str = r"(?P<s>[\p{L}][\p{L} ]{1,30}?)";

static GOT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:i (?:got|scored|have got|had|get)|i've got|ich (?:habe|hab|hatte|bekam|kriegte)|ich hab)\s+(?:a |an |eine |ne )?(?P<n>\d{{1,2}})\s+(?:points?|punkte?)\s+(?:in|on|im|bei)\s+(?:the |my |der |dem |meiner |meinem )?{SUBJECT}(?:\s+(?:test|exam|klausur|arbeit|ex))?(?:\s+(?:geschrieben|bekommen|gekriegt|gehabt|zurück|zurückbekommen))?$"
    ))
});
static GOT_DE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^ich (?:habe|hab|hatte) in (?:der |dem )?{SUBJECT} (?:eine |ne )?(?P<n>\d{{1,2}}) punkte?(?: (?:geschrieben|bekommen|gekriegt|gehabt|zurückbekommen))?$"))
});
static SHOW: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:(?:what|which) (?:grades?|points|marks?) (?:did i get|do i have|have i got)|(?:whats|what is|what are) my (?:grades?|marks?)|welche (?:noten?|punkte) habe ich|what(?:'s|s| s| is) my (?:average|grade average|points average)|how am i doing at school|show (?:me )?my (?:grades|points|marks)|wie ist mein (?:schnitt|durchschnitt|notenschnitt|punkteschnitt)|was ist mein (?:schnitt|durchschnitt)|zeig(?:e)? (?:mir )?meine (?:noten|punkte))(?:\s+(?:in|im|bei)\s+(?:der |dem )?{SUBJECT})?$"
    ))
});
/// "What's my best subject?", "what do I need in the next test to get 12 points in maths?"
static OF_ALL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what(?:'s|s| s| is)|which (?:subject )?is|which one is) my (?P<a>best|worst|strongest|weakest)(?: subject)?|(?:in )?(?:which|what) subject (?:is my (?P<b>best|worst|strongest|weakest)|am i (?:the )?(?P<c>best|worst|strongest|weakest)(?: (?:in|at))?)|(?:was|welches) ist mein (?P<d>beste|schlechteste|stärkste|schwächste)s fach|(?:what(?:'s|s| s| is) )?(?:the |my )?average (?:of|in) (?P<all>(?:all )?my (?:grades|points|marks)))$")
});
static NEED: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:what|how many points|how much|which (?:grade|mark)) do i need (?:(?:in|on|for) (?:my |the )?next (?:test|exam|one) )?(?:in {SUBJECT} )?(?:to (?:get|reach|have|be at|get to|average)|for)(?: an?)?(?: average of)? (?P<n>\d{{1,2}})(?: points?)?(?: average)?(?: in (?P<s2>[\p{{L}}][\p{{L}} ]{{1,30}}?))?$|^(?:wie viele punkte|was) brauche ich (?:in (?:der nächsten |dem nächsten )?(?P<s3>[\p{{L}}][\p{{L}} ]{{1,30}}?) )?für (?:einen schnitt von )?(?P<n2>\d{{1,2}})(?: punkte)?(?: in (?P<s4>[\p{{L}}][\p{{L}} ]{{1,30}}?))?$"
    ))
});
static FORGET_LAST: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:delete|remove|forget) (?:my |the )?last (?:grade|points|mark)|^(?:lösch|vergiss) (?:meine |die )?letzte (?:note|punktzahl)"));
static PACK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what do i (?:need|have to pack|pack|have) (?:for )?tomorrow|what(?:'s|s| s| is) (?:on )?tomorrow at school|(?:what|(?:which|what) (?:things?|books?|stuff)) do i (?:need|have)(?: to (?:pack|bring|take))?(?: with me)?(?: (?:for|to) school)? tomorrow|what (?:should|must) i (?:pack|bring|take)(?: with me)? (?:for|to) (?:school )?tomorrow|was (?:muss|brauche) ich (?:für )?morgen (?:einpacken|mitnehmen)|was habe ich morgen(?: in der schule)?|was brauche ich morgen)$")
});
static PACK_TEACH: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^for {SUBJECT} i (?:need|pack|bring|take) (?P<i>.+)$|^für (?P<s2>[\p{{L}}][\p{{L}} ]{{1,30}}?) (?:brauche|packe|nehme) ich (?P<i2>.+?)(?: mit| ein)?$"))
});
static HOMEWORK: LazyLock<Regex> = LazyLock::new(|| {
    const WHEN: &str = r"(?: (?:left|open|due|to do|(?:for |by )?(?:today|tomorrow|this week|next week|monday|tuesday|wednesday|thursday|friday)))*";
    const WANN: &str = r"(?: (?:noch|auf|offen|zu machen|(?:für |bis )?(?:heute|morgen|diese woche|nächste woche|montag|dienstag|mittwoch|donnerstag|freitag)))*";
    re(&format!(
        r"^(?:what|which) homework (?:is (?:still |yet )?(?:left|due|open|missing|there|to do)|do (?:i|we) (?:still )?have|have (?:i|we) (?:still )?got)|^(?:(?:whats|what is) due|what do (?:i|we) have to (?:do|hand in|turn in) for school|what (?:is|do (?:i|we) have) due){WHEN}(?: (?:at|for|in) school)?$|^was habe? (?:ich|wir){WANN} auf$|^(?:do (?:i|we) have|have (?:i|we) got|did (?:i|we) get|is there|are there|got) (?:any |some |more )?homework{WHEN}$|^(?:any |my )?homework{WHEN}$|^(?:whats|what is|what are) (?:my|the) homework{WHEN}$|^(?:show|list|read|tell|check)(?: me)? (?:my|the) homework{WHEN}$|^did i (?:finish|do) (?:all (?:of )?)?my homework{WHEN}$|^(?:is|have i got) (?:all (?:of )?)?my homework done$|^welche hausaufgaben (?:habe ich|haben wir|hab ich|sind offen|muss ich machen)|^(?:habe|hab|haben) (?:ich|wir) (?:noch |irgendwelche )?hausaufgaben{WANN}$|^(?:gibt es|sind) (?:noch )?hausaufgaben{WANN}$|^was (?:habe|hab|haben) (?:ich|wir) (?:für hausaufgaben )?(?:für morgen |bis morgen )?auf$|^(?:zeig(?:e)? (?:mir )?)?(?:meine )?hausaufgaben{WANN}$"
    ))
});
/// "I finished my homework": all of it, no subject.
static HOMEWORK_ALL: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:i|im|i am|ive|i have) (?:just |finally )?(?:(?:done|finished|through) with|finished|did|done|completed) (?:all )?(?:of )?(?:my |the )?homework|(?:all )?(?:my |the )?homework(?:s| is)? (?:all )?(?:done|finished|complete))(?: now| for today)?$|",
        r"^(?:(?:alle |meine |die )*hausaufgaben (?:sind )?(?:alle )?(?:fertig|erledigt|gemacht)|ich bin mit (?:(?:allen |meinen |den )*hausaufgaben) (?:fertig|durch)|ich habe? (?:(?:alle |meine |die )*hausaufgaben) (?:fertig|gemacht|erledigt))$"
    ))
});
static HOMEWORK_TICK: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:my |the )?{SUBJECT} homework (?:is )?(?:done|finished)$|^i (?:did|finished|have done|'ve done) (?:my |the )?(?P<s2>[\p{{L}}][\p{{L}} ]{{1,30}}?) homework$|^(?P<s3>[\p{{L}}][\p{{L}}]{{1,30}})[- ]?hausaufgaben (?:sind )?(?:erledigt|fertig|gemacht)$|^ich habe (?:die |meine )?(?P<s4>[\p{{L}}][\p{{L}}]{{1,30}})[- ]?hausaufgaben (?:gemacht|erledigt)$"
    ))
});
static STUDY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:make|plan|build|give) (?:me )?a (?:study|revision|learning) plan(?: for (?:my |the )?(?:\p{L}+ )?(?:exams?|tests?|class tests?)(?: (?:today|tomorrow|this week|next week|on \w+day))?)?$|^(?:when|how) should i (?:study|revise|learn) for my (?:exams|tests)$|^mach(?:e)? (?:mir )?einen lernplan$|^(?:mein )?lernplan$")
});
static STUDY_TO_CALENDAR: LazyLock<Regex> = LazyLock::new(|| re(r"^add (?:my |the )?study plan to (?:my |the )?calendar$"));
static WEEK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what(?:'s|s| s| is) my (?:week|next week) (?:like|looking like|ahead)|what does my (?:week|next week) look like|how does my (?:week|next week) look|(?:show (?:me )?)?my week(?: ahead)?|the week ahead|wie sieht meine (?:woche|nächste woche) aus|(?:zeig(?:e)? (?:mir )?)?meine woche)$")
});

/// "Do I have school tomorrow?", "when does school start on Monday?", "what do I have next?",
/// "when is my next exam?": answered from the timetable in one sentence.
static HOURS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    const DAY: &str = r"(?: (?:today|tomorrow|on|this|right|now|for|heute|morgen|gerade|jetzt|am|(?:mon|tues|wednes|thurs|fri)day|(?:mon|diens|donners|frei)tag|mittwoch))*";
    let asks = |said: &str| re(&format!("^(?:{said}){DAY}$"));
    vec![
        (asks(r"(?:do i have|have i got|is there|do we have) (?:any )?school|do i (?:have|need) to go to school|muss ich(?: heute| morgen| am (?:\w+tag|mittwoch))? (?:in die|zur) schule|(?:hab|habe) ich(?: heute| morgen| am (?:\w+tag|mittwoch))? schule|ist(?: heute| morgen)? schule"), "any"),
        (asks(r"(?:when|what time|at what time) (?:does (?:my )?school (?:start|begin)|do i (?:start|have) school|do i (?:have to )?go back to school|is school|do i (?:have|need) to be (?:at|in) school)(?: again)?|(?:whats|what is|when is|whens) my first (?:lesson|class|subject|period)|(?:what|which lesson|which class) do (?:i|we) have first|wann (?:beginnt|fängt|startet|geht)(?: heute| morgen)? (?:die )?schule(?: wieder)?(?: an| los)?|wann (?:habe|muss) ich(?: heute| morgen)?(?: in der)? schule(?: sein)?|(?:was|welche stunde|welches fach) habe? ich(?: heute| morgen| am (?:\w+tag|mittwoch))? (?:als erstes|in der ersten(?: stunde)?)"), "start"),
        (asks(r"(?:when|what time|at what time) (?:does (?:my )?school (?:end|finish)|is (?:my )?school (?:over|out)|do i (?:finish|get out of) school)|(?:whats|what is|when is|whens) my last (?:lesson|class|subject|period)|wann (?:ist|habe ich)(?: heute| morgen)? (?:die )?(?:schule aus|schulschluss|schule zu ende)|wann habe ich(?: heute| morgen| am (?:\w+tag|mittwoch))? schluss"), "end"),
        (asks(r"how (?:long|much longer)(?: is it)? (?:until|till|before) (?:school (?:ends|is over|is out|finishes)|the end of school)|how (?:long|much longer) (?:do i|do we|will i) (?:still )?have (?:to be (?:at|in) )?school|how much longer (?:is|does) school(?: last| take| go on)?|wie lange (?:habe? ich|haben wir)(?: heute)?(?: noch)? (?:schule|unterricht)|wie lange(?: ist es)?(?: noch)? bis (?:zum )?schulschluss"), "until"),
        (asks(r"how (?:long|much longer)(?: is it)? (?:until|till|to) (?:the |my )?(?:next )?(?:break|recess|lunch break)|(?:when is|whens) (?:the |my )?(?:next )?(?:break|recess|lunch break)|wie lange(?: ist es| dauert es)?(?: noch)? bis zur (?:nächsten |großen )?pause|wann (?:ist|haben wir|habe? ich)(?: die)?(?: nächste| große)? pause"), "break"),
        (asks(r"who (?:do i|do we) have next|who (?:teaches|gives|is teaching) my next (?:lesson|class)|(?:wen|bei wem) habe? ich als nächstes"), "who_next"),
        (asks(r"(?:what|which) (?:lesson|class|subject) (?:do i have next|is next|comes next)|(?:whats|what is|when is|whens|where is|wheres) my next (?:lesson|class|subject)|what do i have next|(?:what|which) room (?:do i have|am i in|is it) next|where do i (?:have to |need to )?(?:go|be) next|was habe ich als nächstes|welche stunde (?:kommt|habe ich) als nächstes|(?:wo|in welchen raum|in welchem raum) (?:muss|habe?|bin) ich als nächstes(?: hin| unterricht| sein)?"), "next"),
        (asks(r"(?:what|which) (?:lesson|class|subject) (?:do i have|am i in|is it|is on)|(?:welche stunde|welches fach) habe ich"), "now"),
        (asks(r"how many (?:lessons|classes|periods|hours of (?:school|lessons|class(?:es)?)) (?:do i|do we|will i) have(?: at school)?|wie viele? (?:stunden|schulstunden|unterrichtsstunden) (?:habe? ich|haben wir)(?: heute| morgen| am (?:\w+tag|mittwoch))?(?: schule| unterricht)?"), "count"),
        (asks(r"(?:when is|whens|when do (?:i|we) have) (?:my |our |a |the )?(?:next )?free period|do (?:i|we) have (?:a |any )?free periods?|(?:wann )?habe? ich(?: heute| morgen| am (?:\w+tag|mittwoch))? (?:eine )?freistunden?"), "gap"),
        (asks(r"(?:what|which) (?:exams?|tests?|class tests?) (?:(?:do|will) (?:i|we) (?:have|write)|are (?:coming up|there))(?: coming up| soon| this week| next week)?|habe?n? (?:ich|wir)(?: heute| morgen| diese woche| nächste woche| am (?:\w+tag|mittwoch))? (?:eine?n? |irgendeine?n? )?(?:tests?|klausur|arbeit|klassenarbeit|prüfung)|(?:whens|when is|whats|what is|when do i (?:have|write)) my next (?:exam|test|class test)|(?:(?:do i|do we) have|are there) (?:an? |any )(?:exams?|tests?|class tests?)(?: coming up| soon| this week| next week)?|wann (?:ist|schreibe ich) (?:meine |die )?nächste (?:klausur|arbeit|klassenarbeit|prüfung)|schreib(?:e|en)? (?:ich|wir)(?: heute| morgen| diese woche| nächste woche| am (?:\w+tag|mittwoch))? (?:eine |einen )?(?:arbeit|klausur|klassenarbeit|test)"), "exam"),
    ]
});

const DAY: &str = r"(?:today|tomorrow|on|this|for|heute|morgen|am|übermorgen|the day after tomorrow|(?:mon|tues|wednes|thurs|fri)day|(?:mon|diens|donners|frei)tag|mittwoch)";

/// Which lesson of the day, in English and in German.
const PLACES: &str = "first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|erste|zweite|dritte|vierte|fünfte|sechste|siebte|achte|neunte|zehnte";
/// "What do I have in the second period tomorrow?", "was habe ich morgen in der dritten Stunde?".
static NTH: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(concat!(
        r"^(?:(?:what|which)(?: (?:lesson|class|subject))?(?: do (?:i|we) have| is)|whats)(?: {DAY})*(?: in| as)?(?: my| the| our)? (?P<a>{N}) (?:lesson|period|hour|class)(?: {DAY})*$",
        r"|^(?:was|welches fach) (?:habe?n? (?:ich|wir)|ist)(?: {DAY})* (?:in der|meine|die) (?P<b>{N})n? stunde(?: {DAY})*$",
        r"|^(?:do (?:i|we) have|have i got|is there)(?: a| an| the| my)? (?P<c>{N}) (?:lesson|period)(?: {DAY})*$",
        r"|^(?:habe?|muss) ich(?: {DAY})* zur (?P<d>{N})n?(?: stunde)?(?: {DAY})*$",
    ), DAY = DAY, N = PLACES))
});

/// "Wake me up an hour before school", "set an alarm for school tomorrow" (it rang in an hour's time).
static WAKE: LazyLock<Regex> = LazyLock::new(|| {
    const SAID: &str = concat!(
        r"^(?:wake me(?: up)?|get me up|(?:set|make|create|add|give|i want|i need|id like|i would like)(?: me)? (?:an|the|my) alarm|wecke? mich|(?:stelle?|mache?|erstelle?)(?: mir)? (?:einen|den|meinen) wecker)(?: DAY1)?",
        r"(?: (?P<long>.+?) (?:before|vor)| (?:in time |rechtzeitig )?(?:for|für|zur)) (?:my |the |der |die |dem |meiner |meinem )?",
        r"(?:school|schule|schulbeginn|(?:first|ersten) (?P<first>lesson|class|period|stunde|appointment|meeting|event|termin)(?: (?:or|oder) (?:my |the )?(?:first )?(?P<or>lesson|class|appointment|meeting|event|stunde|termin))?)(?: starts| begins| beginnt| anfängt| of the day)*(?: DAY2)?$"
    );
    re(&SAID.replace("DAY1", &day_named("d1")).replace("DAY2", &day_named("d2")))
});
/// "Always", "every school day", "an adaptive alarm that rings …": no alarm for one morning, but one that goes by his day from now on
/// (`smart_alarm_ahead`).
static ALWAYS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r" ?\b(?:always|immer|from now on|ab jetzt|daily|täglich|(?:on |an )?(?P<those>school ?days|schultagen|weekdays|weekends|werktagen)|",
        r"(?:every|each|jeden) (?:single )?(?P<days>(?:school ?day|schultag|time|morning|morgen|tag|weekend|\w*day)(?:(?:,? and|,? und|,)? (?:\w+day|\w+tag))*))\b",
        r"|\b(?P<kind>adaptive|dynamic|flexible|automatic|adaptiven?|dynamischen?) |\b(?P<noun>alarm|wecker) (?:that|which|der)\b"
    ))
});
/// How such an alarm goes off: left out, the rest is an order like one for a single morning.
static GOES_OFF: LazyLock<Regex> = LazyLock::new(|| re(r" (?:rings|goes off|sounds|wakes me(?: up)?|klingelt|mich weckt)\b| or so\b"));
/// "Remind me tomorrow after school to buy bread" (it was nine in the morning).
static ROUND: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^remind me(?: DAY1)? (?P<when>after|before) school(?: DAY2)? (?:to|that|about) (?P<what>.+)$",
        r"^remind me (?:to|about|that) (?P<what>.+?)(?: DAY1)? (?P<when>after|before) school(?: DAY2)?$",
        r"^erinnere? mich(?: DAY1)? (?P<when>nach|vor) der schule(?: DAY2)? (?:daran )?(?:dass ich |an )?(?P<what>.+)$",
    ]
    .iter()
    .map(|said| re(&said.replace("DAY1", &day_named("d1")).replace("DAY2", &day_named("d2"))))
    .collect()
});

fn day_named(name: &str) -> String {
    format!("(?:on |am )?(?P<{name}>tomorrow|today|morgen|heute|monday|tuesday|wednesday|thursday|friday|montag|dienstag|mittwoch|donnerstag|freitag)")
}

/// `school_day` arguments for a reminder by the school bell.
pub fn round_school(s: &str, original: &str) -> Option<Value> {
    let c = ROUND.iter().find_map(|said| said.captures(s))?;
    let day = c.name("d1").or(c.name("d2")).map(|day| day.as_str());
    Some(json!({"action": "remind", "after": matches!(&c["when"], "after" | "nach"), "text": crate::ways::as_said(original, &c["what"]), "day": day}))
}

/// When school begins, or is over, on the day he means or else on the next school day, moved by
/// `shift`: the first such moment still ahead.
fn bell(lessons: &[Lesson], asked: Option<NaiveDate>, after: bool, shift: Days, now: chrono::NaiveDateTime) -> Option<chrono::NaiveDateTime> {
    let held = || lessons.iter().filter(|l| l.status != LessonStatus::Cancelled && asked.is_none_or(|day| day == l.date));
    let days: std::collections::BTreeSet<NaiveDate> = held().map(|l| l.date).collect();
    days.into_iter().find_map(|day| {
        let of_it = held().filter(|l| l.date == day);
        let at = if after { of_it.map(|l| l.end).max()? } else { of_it.map(|l| l.start).min()? };
        Some(day.and_time(at) + shift).filter(|at| *at > now)
    })
}

/// "Do I have sport tomorrow?", "when is my next maths lesson?", "what room is physics in?", "who
/// teaches English?": when, where and with whom one subject is.
static ABOUT_ONE: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    const S: &str = r"(?:(?:my|the|our|meine|das|die|nächste|next) )*(?P<s>\p{L}[\p{L} ]{0,20}?)(?: (?:lessons?|class|classes|periods?)|stunden?|unterricht)?";
    [
        ("exam", r"(?:when (?:is|do (?:i|we) (?:have|write))|whens|do (?:i|we) have) (?:(?:my|the|our|an?|next) )*(?P<s>\p{L}[\p{L} ]{0,20}?) (?:exam|test|class test)(?: today| tomorrow| this week| next week| on \w+day| coming up)?".to_string()),
        ("exam", r"wann (?:ist|schreib(?:e|en)? (?:ich|wir)|habe?n? (?:ich|wir)) (?:(?:die|meine|unsere|nächste|den|eine) )*(?P<s>\p{L}+?)-?(?:arbeit|klausur|klassenarbeit|prüfung|test)".to_string()),
        ("have", format!(r"(?:do|will) (?:i|we) (?:still )?have {S}(?: {DAY})+")),
        ("have", format!(r"habe?n? (?:ich|wir)(?: {DAY})+ {S}")),
        ("when", format!(r"(?:(?:when|what time) (?:do (?:i|we) have|is)|whens) {S}(?: next| again)?(?: {DAY})*")),
        ("when", format!(r"wann (?:habe?n? (?:ich|wir)|ist)(?: wieder| {DAY})* {S}(?: {DAY})*")),
        ("where", format!(r"(?:what|which) room is {S} in(?: {DAY})*")),
        ("where", format!(r"(?:(?:what|which) room|where) do (?:i|we) have {S}(?: in)?(?: {DAY})*")),
        ("where", format!(r"(?:in welchem raum|wo) habe?n? (?:ich|wir)(?: {DAY})* {S}(?: {DAY})*")),
        ("who", format!(r"who (?:teaches|is teaching)(?: me| us)? {S}(?: {DAY})*")),
        ("who", format!(r"who do (?:i|we) have (?:in|for) {S}(?: {DAY})*")),
        ("who", r"(?:whos|who is) my (?P<s>\p{L}[\p{L} ]{0,20}?) teacher".to_string()),
        ("who", format!(r"(?:wer unterrichtet(?: uns| mich)?|bei wem habe?n? (?:ich|wir))(?: {DAY})* {S}")),
        ("who", r"wer ist meine? (?P<s>\p{L}+?)-?lehrer(?:in)?".to_string()),
    ]
    .into_iter()
    .map(|(ask, said)| (ask, re(&format!("^(?:{said})$"))))
    .collect()
});

/// "When are the next holidays?", "how long until the summer holidays?"; "when do they end?";
/// "when is my next day off?".
static HOLIDAYS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    const THEM: &str = r"(?:(?:the|my|our|next|school|die|meine|unsere|nächsten|den|zu) )*(?:(?:christmas|xmas|easter|summer|autumn|fall|winter|spring|whitsun|pentecost|carnival) (?:holidays?|vacation|break)|holidays|vacation|(?:weihnachts|oster|sommer|herbst|winter|frühjahrs|pfingst|faschings)?ferien)";
    [
        ("start", format!(r"(?:when|whens|wann)(?: are| is| do| does| will| sind| ist| beginnen| fangen| starten)? {THEM}(?: (?:start|begin|come|be|an|wieder))*")),
        ("start", format!(r"how (?:long|much longer|many (?:more )?(?:days|weeks))(?: is it| are there| is left| are left| left| do i have to wait)?(?: until| till| to| before) {THEM}(?: (?:start|begin))?")),
        ("start", format!(r"wie (?:lange|viele (?:tage|wochen))(?: ist es| sind es)?(?: noch)?(?: bis)? {THEM}(?: noch)?")),
        ("end", format!(r"when (?:do|does|are|is|will) {THEM} (?:end|finish|over|be over)|how (?:long|much longer) (?:do|does|are|is|will) {THEM}(?: still)?(?: last| go on| left)?|how (?:long|many days|much) (?:is|are) left of {THEM}")),
        ("end", format!(r"how (?:long|much longer|many (?:more )?(?:days|weeks))(?: is it| are there| do i have)?(?: left)? (?:until|till|before) (?:{THEM} (?:end|are over|is over)|school (?:starts|begins|is back)(?: again)?|(?:i|we) (?:have to|must) (?:go )?back to school)")),
        ("end", r"wie (?:lange|viele tage)(?: ist es)?(?: noch)?(?: bis)? (?:zum ferienende|(?:die )?schule wieder (?:anfängt|beginnt|losgeht))".to_string()),
        ("end", format!(r"wann (?:enden {THEM}|(?:sind|hören) {THEM} (?:vorbei|zu ende|auf))|wie lange (?:gehen|dauern|sind|haben wir|habe? ich)(?: noch)? {THEM}(?: noch)?")),

        ("off", r"(?:when is|whens) (?:my|the|our) next (?:day off|free day|day without school)|when (?:do i|do we) next have (?:a day )?off|wann habe?n? (?:ich|wir) (?:wieder |das nächste mal |als nächstes )(?:schul)?frei|wann ist (?:mein|der) nächster? (?:freie|freier|schulfreie|schulfreier) tag".to_string()),
    ]
    .into_iter()
    .map(|(ask, said)| (ask, re(&format!("^(?:{said})$"))))
    .collect()
});

/// "Which lessons are cancelled tomorrow?", "is maths cancelled?", "fällt morgen was aus?"
static CHANGED: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    const OFF: &str = r"(?:cancell?ed|called off|off)";
    let of = |said: &str| re(&format!(r"^(?:{said})(?: {DAY})*$"));
    [
        of(&format!(
            r"(?:(?:what|which)(?: of my)? (?:lessons?|class(?:es)?|periods?|subjects?) (?:is|are|got) {OFF}|(?:whats|what is) (?:cancell?ed|called off)(?: at school)?|(?:is|are) (?:anything|something|any(?: of my)? (?:lessons?|class(?:es)?|periods?)) (?:{OFF}|changed)(?: at school)?|(?:do (?:i|we) have|are there|is there|have (?:i|we) got) (?:any |a )?(?:substitutions?|substitutes?(?: teacher)?|cancellations?|cancell?ed (?:lessons?|class(?:es)?)|free periods?)|any (?:substitutions|cancellations|cancell?ed (?:lessons|classes))|(?:welche (?:stunden?|fächer)|was) (?:fallen|f(?:ä|ae)llt)(?: {DAY})* aus|f(?:ä|ae)llt(?: {DAY})* (?:irgend)?(?:was|etwas|eine stunde|unterricht)(?: {DAY})* aus|fallen(?: {DAY})* stunden(?: {DAY})* aus|(?:habe ich|haben wir|gibt es)(?: {DAY})* (?:eine )?(?:vertretung|freistunden?|ausfall))"
        )),
        of(&format!(
            r"is (?:my |the |our )?(?P<s>\p{{L}}[\p{{L}} ]{{1,30}}?)(?:(?: (?:lesson|class))? (?:cancell?ed|called off)| (?:lesson|class) off| off {DAY})|does (?:my |the |our )?(?P<s2>\p{{L}}[\p{{L}} ]{{1,30}}?)(?: (?:lesson|class))? take place|f(?:ä|ae)llt(?: {DAY})* (?:die |der |das |mein |meine )?(?P<s3>\p{{L}}[\p{{L}} ]{{1,30}}?)(?:stunde|unterricht)?(?: {DAY})* aus"
        )),
    ]
});


/// The timetable's answer to one of `HOURS`: `lessons` are the day's and the next one's.
/// The free periods of a day that are still to come. (A break is none.)
fn free_periods(lessons: &[Lesson], day: NaiveDate, now: chrono::NaiveDateTime) -> Vec<(NaiveTime, NaiveTime)> {
    let mut held: Vec<&Lesson> = lessons.iter().filter(|l| l.date == day && l.status != LessonStatus::Cancelled).collect();
    held.sort_by_key(|l| l.start);
    held.windows(2).map(|w| (w[0].end, w[1].start)).filter(|(from, to)| (*to - *from).num_minutes() >= 30 && day.and_time(*to) > now).collect()
}

/// When the periods are, as far as the lessons tell: a double lesson fills two of about 45 minutes.
fn periods_of(lessons: &[Lesson]) -> Vec<crate::webuntis_client::Period> {
    let mut starts: Vec<(NaiveTime, NaiveTime)> = lessons
        .iter()
        .flat_map(|l| {
            let minutes = (l.end - l.start).num_minutes();
            let n = ((minutes + 10) / 45).max(1);
            let after = move |k: i64| l.start + chrono::Duration::minutes(minutes * k / n);
            (0..n).map(move |k| (after(k), after(k + 1)))
        })
        .collect();
    starts.sort();
    starts.dedup_by(|next, kept| (next.0 - kept.0).num_minutes() < 20);
    starts.into_iter().zip(1..).map(|((from, to), n)| (0, n, from, to)).collect()
}

/// What stands in the `n`th period of that day (None: no lesson at all). `grid`: when the school's periods are.
fn period_line(n: u32, grid: &[crate::webuntis_client::Period], lessons: &[Lesson], day: NaiveDate, today: NaiveDate) -> Option<String> {
    lessons.iter().find(|l| l.date == day)?;
    let on = crate::pim::on_day(day, today);
    let nth = PLACES.split('|').nth(n as usize - 1).unwrap_or("next");
    let weekday = day.weekday().number_from_sunday();
    let Some((_, _, from, to)) = grid.iter().find(|p| p.1 == n && p.0 == weekday).or_else(|| grid.iter().find(|p| p.1 == n)).copied() else {
        return Some(format!("There is no {nth} period {on}, Sir."));
    };
    let middle = from + (to - from) / 2;
    let at = from.format("%-H:%M");
    let there = lessons.iter().filter(|l| l.date == day && l.start <= middle && l.end > middle).min_by_key(|l| l.status == LessonStatus::Cancelled);
    Some(match there {
        Some(l) if l.status == LessonStatus::Cancelled => format!("{} at {at} is cancelled, Sir.", l.display_subject()),
        Some(l) => l.rooms.first().map_or(format!("{} at {at}, Sir.", l.display_subject()), |room| format!("{} in room {room} at {at}, Sir.", l.display_subject())),
        None => format!("The {nth} period is free {on}, Sir."),
    })
}

fn hours_line(ask: &str, lessons: &[Lesson], day: NaiveDate, now: chrono::NaiveDateTime) -> Option<String> {
    let at = |t: NaiveTime| t.format("%-H:%M").to_string();
    let with = |l: &Lesson| l.rooms.first().map_or(l.display_subject(), |room| format!("{} in room {room}", l.display_subject()));
    let mut held: Vec<&Lesson> = lessons.iter().filter(|l| l.date == day && l.status != LessonStatus::Cancelled).collect();
    held.sort_by_key(|l| l.start);
    let (first, last) = (held.first()?, held.iter().max_by_key(|l| l.end)?);
    let on = crate::pim::on_day(day, now.date());

    let to_come = held.iter().find(|l| l.start > now.time());
    Some(match (ask, to_come) {
        ("until" | "break", _) if day != now.date() || now.time() >= last.end => "School is over for today, Sir.".to_string(),
        ("break", _) => {
            // (Ten minutes or more between two lessons: changing rooms is none.)
            let mut end = first.end;
            let gap = held.iter().find_map(|l| {
                let free = (l.start - end >= chrono::Duration::minutes(10) && l.start > now.time()).then_some((end, l.start));
                end = end.max(l.end);
                free
            });
            match gap {
                Some((from, to)) if from <= now.time() => format!("It is break now, Sir, until {}.", at(to)),
                Some((from, to)) => format!("In {}, Sir, from {} to {}.", crate::reminders::spoken_duration((from - now.time()).num_seconds()), at(from), at(to)),
                None => format!("No more breaks today, Sir. School ends at {}.", at(last.end)),
            }
        }
        ("until", _) if now.time() < first.start => format!("Today from {} to {}, Sir.", at(first.start), at(last.end)),
        ("until", _) => {
            let left = crate::reminders::spoken_duration((last.end - now.time()).num_seconds());
            format!("{} more, Sir, until {}.", crate::pim::capitalise(&left), at(last.end))
        }
        ("who_next", l) => l.map(|l| match teacher(l) {
            Some(teacher) => format!("{teacher}, Sir, for {} at {}.", with(l), at(l.start)),
            None => format!("Your timetable names no teacher, Sir. It is {} at {}.", with(l), at(l.start)),
        })?,
        ("count", _) => format!("{} lesson{}, Sir, {on} from {} to {}.", held.len(), if held.len() == 1 { "" } else { "s" }, at(first.start), at(last.end)),
        ("gap", _) => {
            let gaps: Vec<String> = free_periods(lessons, day, now).into_iter().map(|(from, to)| format!("from {} to {}", at(from), at(to))).collect();
            if gaps.is_empty() { format!("No free period {on}, Sir.") } else { format!("{} {}, Sir.", crate::pim::capitalise(&on), gaps.join(" and ")) }
        }
        ("start", _) => format!("{} at {}, Sir, with {}.", crate::pim::capitalise(&on), at(first.start), with(first)),
        ("end", _) => format!("{} at {}, Sir, after {}.", crate::pim::capitalise(&on), at(last.end), last.display_subject()),
        ("now", next) => match (held.iter().find(|l| l.start <= now.time() && now.time() < l.end), next) {
            (Some(l), _) => format!("{} until {}, Sir.", with(l), at(l.end)),
            (None, Some(l)) => format!("Nothing right now, Sir. {} at {}.", with(l), at(l.start)),
            (None, None) => "No more lessons today, Sir.".to_string(),
        },
        ("next", l) => l.map(|l| format!("{} at {}, Sir.", with(l), at(l.start)))?,
        _ => format!("Yes, Sir, {on} from {} to {}.", at(first.start), at(last.end)),
    })
}

/// Exams whose subject is a short code get its name from the timetable.
fn name_subjects(exams: &mut [Task], lessons: &[Lesson]) {
    for t in exams.iter_mut().filter(|t| !t.subject.trim().is_empty()) {
        if let Some(l) = lessons.iter().find(|l| l.subject.trim() == t.subject.trim()) {
            t.subject = l.display_subject();
        }
    }
}

/// Whether an appointment is about that subject: "Music lesson", "Mathe-Nachhilfe".
fn is_about(title: &str, subject: &str) -> bool {
    title.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| !word.is_empty() && exactly(word).as_deref() == Some(subject))
}

/// From when to when an exam is asked about, and how that is said.
fn exam_days(asked: Option<&str>, today: NaiveDate) -> (NaiveDate, NaiveDate, String) {
    match asked {
        Some("this week") => (today, week_of(today, false) + Days::days(6), "this week".into()),
        Some("next week") => (week_of(today, true), week_of(today, true) + Days::days(6), "next week".into()),
        day => match day.and_then(|day| crate::pim::parse_day(day, today)) {
            Some(day) => (day, day, crate::pim::on_day(day, today).trim_start_matches("on ").to_string()),
            None => (today, today + Days::days(21), "the next three weeks".into()),
        },
    }
}

/// Who holds a lesson, as the timetable names them.
fn teacher(l: &Lesson) -> Option<&str> {
    l.teachers.iter().map(|t| t.trim()).find(|t| !t.is_empty())
}

/// When, where or with whom one subject is: its next lesson, or that of the day he names.
fn about_one(ask: &str, wanted: &str, lessons: &[Lesson], asked: Option<NaiveDate>, now: chrono::NaiveDateTime) -> String {
    let (name, on) = (crate::pim::english_subject(wanted).unwrap_or_else(|| wanted.to_string()), |day| crate::pim::on_day(day, now.date()));
    let mut its: Vec<&Lesson> = lessons.iter().filter(|l| subject(&l.display_subject()).as_deref() == Some(wanted) && asked.is_none_or(|day| l.date == day)).collect();
    its.sort_by_key(|l| (l.date, l.start));
    let held = |l: &&&Lesson| l.status != LessonStatus::Cancelled && (asked.is_some() || l.date.and_time(l.end) > now);
    let Some(l) = its.iter().find(held) else {
        return match asked {
            Some(day) if !its.is_empty() => format!("{name} is cancelled {}, Sir.", on(day)),
            Some(day) => format!("No {name} {}, Sir.", on(day)),
            None => format!("I see no {name} in the next two weeks, Sir."),
        };
    };
    let at = format!("{} at {}", on(l.date), l.start.format("%-H:%M"));
    let room = l.rooms.iter().map(|r| r.trim()).find(|r| !r.is_empty());
    let there = room.map(|room| format!(" in room {room}")).unwrap_or_default();
    match (ask, room, teacher(l)) {
        ("have", ..) => format!("Yes, Sir, {at}{there}."),
        ("where", Some(room), _) => format!("In room {room}, Sir, {at}."),
        ("where", None, _) => format!("Your timetable names no room, Sir. {name} is {at}."),
        ("who", _, Some(teacher)) => format!("{teacher}, Sir. {name} is {at}{there}."),
        ("who", _, None) => format!("Your timetable names no teacher, Sir. {name} is {at}{there}."),
        _ => format!("{}{there}, Sir.", crate::pim::capitalise(&at)),
    }
}

/// When the school's holidays begin or end, or when the next day without school is.
fn holidays_line(all: &[Holiday], ask: &str, which: Option<&str>, today: NaiveDate) -> String {
    let day = |d: NaiveDate| d.format("%A %-d %B").to_string();
    let away = |d: NaiveDate| match (d - today).num_days() {
        ..=0 => "today".to_string(),
        1 if crate::pim::is_tomorrow(d, crate::pim::clock_on(today)) => "tomorrow".to_string(),
        1 => "in one day".to_string(),
        n @ 2..=20 => format!("in {n} days"),
        n => format!("in {} weeks", (n + 3) / 7),
    };
    // (A single free day is no holidays.)
    let meant = |h: &&Holiday| {
        h.to >= today && (ask != "next" || h.from > today) && (ask == "off" || (h.to - h.from).num_days() >= 4) && which.is_none_or(|part| h.name.to_lowercase().contains(part))
    };
    let Some(h) = all.iter().filter(meant).min_by_key(|h| h.from) else { return "Your timetable names none yet, Sir.".to_string() };
    let (name, back) = (crate::pim::capitalise(&holiday_name(&h.name)), school_after(h));
    if h.from <= today {
        format!("{name} last until {}, Sir. School starts again on {}, {}.", day(h.to), day(back), away(back))
    } else if ask == "off" {
        format!("{}, Sir, {}: {}.", day(h.from), away(h.from), holiday_name(&h.name))
    } else if ask == "end" {
        format!("{name} end on {}, Sir. They start on {}, {}.", day(h.to), day(h.from), away(h.from))
    } else {
        format!("{name} start on {}, Sir, {}.", day(h.from), away(h.from))
    }
}

/// "Add maths homework for Monday, page 45", "we have physics homework by Friday, exercise 3", "wir
/// haben in Mathe Seite 45 auf": what he notes for himself (`original`: as he said it).
pub fn homework_command(s: &str, original: &str) -> Option<Value> {
    static NOTE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:add|note(?: down)?|write down|put down|jot down|save|schreibe? auf|notiere?|trage? ein) (?:(?:my|the|some|a|new|that|meine|die|eine|neue) )*"));
    static HAS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:i|we) (?:also )?(?:have|got|have got|ve got)|(?:ive|weve) got|ich habe?|wir haben) (?:(?:some|a|also|to do|noch|die|meine) )*"));
    static SET: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [r"^(?:wir haben|ich habe?) in (?P<s>\p{L}+) (?P<t>.+?) auf(?P<d>(?: (?:bis|für|zu|zum|am) .+)?)$", r"^in (?P<s>\p{L}+) (?:haben wir|habe? ich) (?P<t>.+?) auf(?P<d>(?: (?:bis|für|zu|zum|am) .+)?)$"].map(re)
    });
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"homework|hausaufgaben?"));
    static DUE: LazyLock<Regex> = LazyLock::new(|| {
        const MONTH: &str = "(?:january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember)";
        re(&format!(
            r"(?:^| )(?:(?:is |are )?(?:due|fällig) )?(?:(?:for|by|until|till|on|bis|für|zu|zum|am) )*(?P<d>(?:next |this |nächsten |kommenden )?(?:(?:mon|tues|wednes|thurs|fri)day|(?:mon|diens|donners|frei)tag|mittwoch)|today|tomorrow|heute|morgen|übermorgen|(?:the )?day after tomorrow|next week|nächste woche|(?:the )?\d{{1,2}}(?:st|nd|rd|th|\.)?(?: of)? {MONTH}|{MONTH} (?:the )?\d{{1,2}}(?:st|nd|rd|th)?|the \d{{1,2}}(?:st|nd|rd|th))(?: |$)"
        ))
    });
    // (What homework is made of; "I have maths homework but no time" is no entry.)
    static TASK: LazyLock<Regex> = LazyLock::new(|| re(r"\d|\b(?:page|pages|exercises?|numbers?|worksheet|chapter|read|write|learn|essay|text|poem|vocabulary|seiten?|nummer|aufgaben?|blatt|arbeitsblatt|lesen|schreiben|lernen|aufsatz|gedicht|vokabeln)\b"));
    let noted = NOTE.find(s);
    let lead = noted.or_else(|| HAS.find(s)).map_or(0, |m| m.end());
    let (subject, told) = if let Some(c) = SET.iter().find_map(|set| set.captures(s)) {
        (exactly(&c["s"])?, format!("{}{}", &c["t"], &c["d"]))
    } else {
        let rest = &s[lead..];
        let word = WORD.find(rest)?;
        let (before, after) = (rest[..word.start()].trim_matches([' ', '-']), rest[word.end()..].trim());
        if before.is_empty() {
            let words: Vec<&str> = after.split(' ').skip_while(|w| matches!(*w, "in" | "for" | "from" | "für")).collect();
            [2, 1].into_iter().filter(|n| words.len() >= *n).find_map(|n| Some((exactly(&words[..n].join(" "))?, words[n..].join(" "))))?
        } else {
            (exactly(before)?, after.to_string())
        }
    };
    let due = DUE.captures(&told);
    let text = due.as_ref().and_then(|c| c.get(0)).map_or(told.clone(), |m| format!("{} {}", &told[..m.start()], &told[m.end()..]));
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // ("Ich habe Mathehausaufgaben für morgen gemacht": it is done.)
    if lead > 0 && noted.is_none() && matches!(text.split(' ').next_back(), Some("gemacht" | "erledigt" | "fertig" | "done" | "finished")) {
        return Some(json!({"action": "homework_done", "subject": subject}));
    }
    let (day, task) = (due.as_ref().map(|c| c["d"].to_string()), TASK.is_match(&text));
    let tells = if noted.is_some() { day.is_some() || !text.is_empty() } else if lead > 0 { day.is_some() || task } else { day.is_some() && task };
    if !tells || noted.is_none() && matches!(text.split(' ').next(), Some("is" | "are" | "was" | "but" | "and" | "ist" | "sind" | "aber" | "nichts")) {
        return None;
    }
    Some(json!({"action": "homework_add", "subject": subject, "text": crate::ways::as_said(original, &text), "day": day}))
}

/// Whether `clause` says what the homework `told` before it is: "page 45" alone turns a page.
pub fn same_homework(told: &str, clause: &str) -> bool {
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:\d|(?:(?:on|the|auf|die|das|den) )*(?:pages?|exercises?|questions?|numbers?|tasks?|worksheets?|chapters?|seiten?|aufgaben?|nummer|arbeitsblatt|kapitel)\b|(?:read|write|learn) (?:(?:the|an?|about) )*(?:chapters?|pages?|text|book|essay|poem|summary|vocabulary)\b)")
    });
    let whole = format!("{told}, {clause}");
    MORE.is_match(clause) && homework_command(&crate::intents::normalize_phrase(&whole), &whole).is_some_and(|args| args["action"] == "homework_add")
}

/// The homework he noted last (its key in the store), to be taken back.
pub fn noted_last() -> Option<String> {
    crate::kit::list(HOMEWORK_OWN).pop().map(|(key, ..)| key)
}

/// The one he deleted last: it can come back.
static DROPPED: std::sync::Mutex<Option<(String, Value)>> = std::sync::Mutex::new(None);

/// Deletes the homework of that key, else the last one noted.
fn drop_homework(key: Option<&str>) -> String {
    let gone = crate::kit::list(HOMEWORK_OWN).into_iter().rfind(|(is, ..)| key.is_none_or(|key| key == is));
    let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
    *dropped = gone.map(|(key, kept, _)| {
        crate::kit::remove(HOMEWORK_OWN, &key);
        (key, kept)
    });
    match &*dropped {
        Some((_, kept)) => format!("The {} homework is gone, Sir.", kept["subject"].as_str().unwrap_or("last")),
        None => "I have noted no homework of yours, Sir.".into(),
    }
}

/// Keeps it, and says so.
fn note_homework(subject: &str, text: &str, day: NaiveDate, today: NaiveDate) -> Result<String, String> {
    // (What is long over goes.)
    for (key, kept, _) in crate::kit::list(HOMEWORK_OWN) {
        if own_date(&kept).is_none_or(|date| date < today - Days::days(30)) {
            crate::kit::remove(HOMEWORK_OWN, &key);
        }
    }
    let name = crate::pim::english_subject(subject).unwrap_or_else(|| subject.to_string());
    let text: String = text.trim().chars().take(200).collect();
    crate::kit::put(HOMEWORK_OWN, &crate::kit::stamp(), &json!({"subject": name, "date": day.to_string(), "text": text}))?;
    let on = crate::pim::on_day(day, today);
    let line = format!("Noted, Sir: {name} for {}{}.", on.trim_start_matches("on "), if text.is_empty() { String::new() } else { format!(", {text}") });
    Ok(say(&line, &line))
}

fn own_date(kept: &Value) -> Option<NaiveDate> {
    kept["date"].as_str()?.parse().ok()
}

fn own_homework(from: NaiveDate, to: NaiveDate) -> Vec<Task> {
    let task = |(key, kept, _): (String, Value, String)| {
        let date = own_date(&kept).filter(|date| (from..=to).contains(date))?;
        Some(Task { id: format!("own:{key}"), exam: false, date, start: None, subject: kept["subject"].as_str()?.to_string(), text: kept["text"].as_str().unwrap_or("").to_string() })
    };
    crate::kit::list(HOMEWORK_OWN).into_iter().filter_map(task).collect()
}

/// What of the day (or of one subject in it) is cancelled or held by someone else.
fn changed_line(lessons: &[Lesson], wanted: Option<&str>, day: NaiveDate, today: NaiveDate) -> Option<String> {
    let mut held: Vec<Lesson> = lessons.iter().filter(|l| l.date == day).cloned().collect();
    held.sort_by_key(|l| l.start);
    if held.is_empty() {
        return None;
    }
    let on = crate::pim::on_day(day, today);
    if let Some(wanted) = wanted {
        held.retain(|l| subject(&l.display_subject()).as_deref() == Some(wanted));
        let Some(first) = held.first() else { return Some(format!("You have no {} {on}, Sir.", crate::pim::english_subject(wanted).unwrap_or_else(|| wanted.to_string()))) };
        if held.iter().all(|l| l.status == LessonStatus::Regular) {
            return Some(format!("No, Sir. {} is on {on} at {}.", first.display_subject(), first.start.format("%-H:%M")));
        }
    }
    Some(crate::briefing::school_lines(&held, &on, false).0)
}

/// Whether that is a wake-up before the first lesson or appointment, whatever hour or entry its words sound like.
pub fn wakes(text: &str) -> bool {
    let lower = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    has(&[" before ", " vor "]) && has(&["wake me", "alarm", "weck"]) && school_command(&crate::intents::normalize_phrase(text)).is_some_and(|args| args["action"] == "wake")
}

/// An order about school days (packing, homework, the study plan): the tool's arguments.
pub fn school_command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    let pick = |c: &regex::Captures, names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string());
    if PACK.is_match(s) {
        return Some(json!({"action": "tomorrow"}));
    }
    let always = ALWAYS.is_match(s);
    let one = if always { GOES_OFF.replace_all(&ALWAYS.replace_all(s, "$noun"), "").trim().to_string() } else { s.to_string() };
    if let Some(c) = WAKE.captures(&one) {
        let day = c.name("d1").or(c.name("d2")).map(|day| day.as_str());
        // ("Set an alarm that rings two hours before school tomorrow": that morning's alone. "Always … on Monday": every Monday's.)
        let always = always && (day.is_none() || ALWAYS.captures_iter(s).any(|c| c.name("noun").or(c.name("kind")).is_none()));
        let named = |name: &str| c.name(name).map(|what| matches!(what.as_str(), "appointment" | "meeting" | "event" | "termin"));
        let counts = match (named("first"), named("or")) {
            (Some(true), Some(false)) | (Some(false), Some(true)) => "any",
            (Some(true), _) => "appointments",
            _ => "lessons",
        };
        // (For a single morning he goes by the timetable alone.)
        if !always && counts != "lessons" {
            return None;
        }
        let before = match c.name("long") {
            Some(long) => {
                let words: Vec<&str> = long.as_str().split(' ').collect();
                let (span, _) = crate::listening_lock::span_in(&words).filter(|(_, at)| *at == (0..words.len()))?;
                Some(span.as_secs() / 60)
            }
            None => None,
        };
        if always {
            let days = ALWAYS.captures_iter(s).find_map(|c| crate::reminders::days_mask(c.name("days").or(c.name("those"))?.as_str())).or(day.and_then(crate::reminders::days_mask)).map(crate::reminders::repeat_label);
            return Some(json!({"action": "wake", "always": true, "before": before, "counts": counts, "days": days}));
        }
        return Some(json!({"action": "wake", "before": before, "day": day}));
    }
    if let Some(c) = PACK_TEACH.captures(s) {
        let subject = subject(&pick(&c, &["s", "s2"])?)?;
        let items = pick(&c, &["i", "i2"])?;
        return Some(json!({"action": "teach_pack", "subject": subject, "items": items}));
    }
    if HOMEWORK.is_match(s) {
        return Some(json!({"action": "homework"}));
    }
    if HOMEWORK_ALL.is_match(s) {
        return Some(json!({"action": "homework_done", "subject": "all"}));
    }
    if let Some(c) = HOMEWORK_TICK.captures(s) {
        return Some(json!({"action": "homework_done", "subject": subject(&pick(&c, &["s", "s2", "s3", "s4"])?)?}));
    }
    if STUDY_TO_CALENDAR.is_match(s) {
        return Some(json!({"action": "plan_to_calendar"}));
    }
    if WEEK.is_match(s) {
        return Some(json!({"action": "week", "next": s.contains("next week") || s.contains("nächste woche")}));
    }
    if let Some((_, ask)) = HOURS.iter().find(|(asked, _)| asked.is_match(s)) {
        let day = crate::integration_router::day_phrase(s);
        // ("What lesson do I have tomorrow?" asks for that day's timetable.)
        if matches!(*ask, "now" | "next" | "who_next" | "until" | "break") && day.as_deref().is_some_and(|day| day != "today") {
            return None;
        }
        return Some(json!({"action": "hours", "ask": ask, "day": day}));
    }
    let day = || crate::integration_router::day_phrase(s);
    if let Some(n) = NTH.captures(s).and_then(|c| pick(&c, &["a", "b", "c", "d"])).and_then(|word| PLACES.split('|').position(|place| place == word)) {
        return Some(json!({"action": "hours", "ask": format!("lesson {}", n % 10 + 1), "day": day()}));
    }
    if CHANGED[0].is_match(s) {
        return Some(json!({"action": "hours", "ask": "changed", "day": day()}));
    }
    if let Some(subject) = CHANGED[1].captures(s).and_then(|c| subject(&pick(&c, &["s", "s2", "s3"])?)) {
        return Some(json!({"action": "hours", "ask": "changed", "day": day(), "subject": subject}));
    }
    if let Some((ask, subject)) = ABOUT_ONE.iter().find_map(|(ask, asked)| Some((ask, exactly(&asked.captures(s)?["s"])?))) {
        return Some(json!({"action": "hours", "ask": ask, "day": day(), "subject": subject}));
    }
    if let Some((ask, _)) = HOLIDAYS.iter().find(|(_, asked)| asked.is_match(s)) {
        // ("How many days until my holidays?": a countdown of his own comes first.)
        let until = [" until ", " till ", " to ", " before "].iter().find_map(|word| s.split_once(word));
        if until.is_some_and(|(_, what)| crate::countdowns::kept(what).is_some()) {
            return None;
        }
        // ("How long until the holidays?", asked in the middle of some, is about those after them.)
        let ask = if *ask == "start" && ["next ", "nächst", " until", " till", " bis"].iter().any(|w| s.contains(w)) { "next" } else { ask };
        return Some(json!({"action": "holidays", "ask": ask, "which": holiday_meant(s)}));
    }
    if matches!(s, "delete the last homework" | "delete my last homework" | "remove the last homework" | "forget that homework" | "delete that homework" | "lösche die letzte hausaufgabe") {
        return Some(json!({"action": "homework_drop"}));
    }
    STUDY.is_match(s).then(|| json!({"action": "study_plan"}))
}

pub fn school_only_looks(args: &Value) -> bool {
    matches!(args["action"].as_str().unwrap_or(""), "tomorrow" | "homework" | "study_plan" | "week" | "hours" | "holidays")
}

/// An order about his points: the tool's arguments.
pub fn grades_command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    if let Some(c) = GOT.captures(s).or_else(|| GOT_DE.captures(s)) {
        let points: u8 = c.name("n")?.as_str().parse().ok()?;
        let subject = subject(c.name("s")?.as_str())?;
        return (points <= 15).then(|| json!({"action": "add", "subject": subject, "points": points}));
    }
    if let Some(c) = OF_ALL.captures(s) {
        let which = ["a", "b", "c", "d"].iter().find_map(|name| c.name(name)).map(|which| if ["be", "strong", "stärk"].iter().any(|good| which.as_str().starts_with(good)) { "best" } else { "worst" });
        return Some(which.map_or(json!({"action": "show"}), |which| json!({"action": "show", "which": which})));
    }
    if let Some(c) = NEED.captures(s) {
        let subject = subject(["s", "s2", "s3", "s4"].iter().find_map(|name| c.name(name))?.as_str())?;
        let points: u8 = c.name("n").or(c.name("n2"))?.as_str().parse().ok()?;
        return (1..=15).contains(&points).then(|| json!({"action": "need", "subject": subject, "points": points}));
    }
    if let Some(c) = SHOW.captures(s) {
        return Some(match c.name("s").and_then(|m| subject(m.as_str())) {
            Some(subject) => json!({"action": "show", "subject": subject}),
            None => json!({"action": "show"}),
        });
    }
    FORGET_LAST.is_match(s).then(|| json!({"action": "delete_last"}))
}

/// The subject's one name (English, as the timetable's aliases give it), or None for a word
/// that is no subject ("I got 3 points in a row").
pub(crate) fn subject(said: &str) -> Option<String> {
    crate::pim::subject_aliases(said.trim()).into_iter().next()
}

/// The same for a subject called by a name of its own, never found inside other words ("my music
/// folder").
fn exactly(said: &str) -> Option<String> {
    let bare = |w: &str| w.replace([' ', '-'], "");
    let said = bare(said);
    crate::pim::SUBJECTS.iter().find(|group| group.iter().any(|w| bare(w) == said)).map(|group| group[0].to_string())
}

/// (points, times written) per subject, in the order first written.
fn by_subject(all: &[(String, u8)]) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for (subject, points) in all {
        match out.iter_mut().find(|(s, _)| s == subject) {
            Some((_, list)) => list.push(*points),
            None => out.push((subject.clone(), vec![*points])),
        }
    }
    out
}

fn average(points: &[u8]) -> f32 {
    points.iter().map(|&p| p as f32).sum::<f32>() / points.len().max(1) as f32
}

/// The points the next test needs to lift the average to the next whole point (None: none
/// can, more than 15 would be needed, or it is at 15 already).
pub fn needed_for_next(points: &[u8]) -> Option<u8> {
    let avg = average(points);
    let target = avg.floor() + 1.0;
    if points.is_empty() || target > 15.0 {
        return None;
    }
    let sum: f32 = points.iter().map(|&p| p as f32).sum();
    let need = (target * (points.len() as f32 + 1.0) - sum).max(0.0).ceil();
    (need <= 15.0).then_some(need as u8)
}

fn all_grades() -> Vec<(String, u8)> {
    let mut rows = crate::kit::list(GRADES);
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().filter_map(|(_, v, _)| Some((v["subject"].as_str()?.to_string(), v["points"].as_u64()? as u8))).collect()
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The block: one row per subject (average, how often, what the next test needs), then the
/// overall average.
pub fn grades_text(all: &[(String, u8)]) -> String {
    let subjects = by_subject(all);
    let mut out = String::new();
    for (subject, points) in &subjects {
        let next = needed_for_next(points).map(|n| format!("  ·  next: {n} for {}", average(points).floor() as u8 + 1)).unwrap_or_default();
        out.push_str(&format!("{}  {:.1}  ({}×){next}\n", title_case(subject), average(points), points.len()));
    }
    if subjects.len() > 1 {
        let overall = subjects.iter().map(|(_, p)| average(p)).sum::<f32>() / subjects.len() as f32;
        out.push_str(&format!("\nOverall  {overall:.1}"));
    }
    out.trim_end().to_string()
}

pub fn grades(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("show") {
        "add" => {
            let subject = args["subject"].as_str().ok_or("Which subject, Sir?")?;
            let points = args["points"].as_u64().filter(|&p| p <= 15).ok_or("Points go from 0 to 15, Sir.")? as u8;
            crate::kit::put(GRADES, &crate::kit::stamp(), &json!({"subject": subject, "points": points}))?;
            let all = all_grades();
            let mine: Vec<u8> = all.iter().filter(|(s, _)| s == subject).map(|(_, p)| *p).collect();
            crate::kit::show_text(GRADES, "GRADES", &grades_text(&all), [340.0, 220.0]);
            let next = match needed_for_next(&mine) {
                Some(n) => format!(" {n} next time makes it {}.", average(&mine).floor() as u8 + 1),
                None => String::new(),
            };
            let line = format!("Noted, Sir: {points} points in {subject}. {} now averages {:.1}.{next}", title_case(subject), average(&mine));
            Ok(say(&line, &line))
        }
        "need" => {
            let (subject, target) = (args["subject"].as_str().unwrap_or(""), args["points"].as_u64().unwrap_or(0) as f32);
            let mine: Vec<u8> = all_grades().iter().filter(|(s, _)| s == subject).map(|(_, p)| *p).collect();
            let need = (target * (mine.len() as f32 + 1.0) - mine.iter().map(|&p| p as f32).sum::<f32>()).ceil();
            let line = match need {
                _ if mine.is_empty() => format!("{target} points, Sir: it would be the first test in {subject} I know of."),
                need if need > 15.0 => {
                    let with: Vec<u8> = mine.iter().copied().chain([15]).collect();
                    format!("One test can't do that, Sir: 15 points would make it {:.1}.", average(&with))
                }
                need if need <= 0.0 => format!("Any result will do, Sir: you stay above {target} in {subject}."),
                need => format!("{need} point{} in the next test, Sir, if it counts like the others. You're at {:.1} now.", if need == 1.0 { "" } else { "s" }, average(&mine)),
            };
            Ok(say(&line, &line))
        }
        "delete_last" => {
            let mut rows = crate::kit::list(GRADES);
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            let (key, value, _) = rows.pop().ok_or("There are no points to take back, Sir.")?;
            crate::kit::remove(GRADES, &key);
            let line = format!("Taken back, Sir: {} points in {}.", value["points"], value["subject"].as_str().unwrap_or("?"));
            Ok(say(&line, &line))
        }
        _ => {
            let all = all_grades();
            if all.is_empty() {
                return Ok(say("No points yet, Sir.", "No points yet, Sir."));
            }
            crate::kit::show_text(GRADES, "GRADES", &grades_text(&all), [340.0, 220.0]);
            let spoken = match args["subject"].as_str() {
                Some(subject) => {
                    let mine: Vec<u8> = all.iter().filter(|(s, _)| s == subject).map(|(_, p)| *p).collect();
                    if mine.is_empty() {
                        format!("No points in {subject} yet, Sir.")
                    } else {
                        format!("{} averages {:.1}, Sir, over {} {}.", title_case(subject), average(&mine), mine.len(), if mine.len() == 1 { "test" } else { "tests" })
                    }
                }
                None if args["which"].is_string() => {
                    let mut subjects: Vec<(f32, String)> = by_subject(&all).into_iter().map(|(subject, points)| (average(&points), subject)).collect();
                    subjects.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let best = args["which"] == "best";
                    let (points, subject) = if best { &subjects[0] } else { &subjects[subjects.len() - 1] };
                    format!("{}, Sir, with {points:.1} points on average.", title_case(subject))
                }
                None => {
                    let subjects = by_subject(&all);
                    let overall = subjects.iter().map(|(_, p)| average(p)).sum::<f32>() / subjects.len() as f32;
                    format!("Your average is {overall:.1} points, Sir, over {} {}.", subjects.len(), if subjects.len() == 1 { "subject" } else { "subjects" })
                }
            };
            Ok(say(&spoken, &spoken))
        }
    }
}

// ------------------------------------------------------------------------- school days ----

/// A lesson as this module needs it: its day, start, subject (the long name) and whether it
/// takes place.
#[derive(Debug, Clone, PartialEq)]
pub struct Period {
    pub date: NaiveDate,
    pub start: NaiveTime,
    pub subject: String,
    pub cancelled: bool,
}

/// An exam or a piece of homework (WebUntis or itslearning).
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: String,
    pub exam: bool,
    pub date: NaiveDate,
    pub start: Option<NaiveTime>,
    pub subject: String,
    pub text: String,
}

/// What he packs for a subject: his own list, else his PE kit for PE.
fn items_for(subject: &str, taught: &[(String, String)]) -> Option<String> {
    let key = crate::kit_school::subject(subject).unwrap_or_else(|| subject.to_lowercase());
    taught.iter().find(|(s, _)| *s == key).map(|(_, i)| i.clone()).or_else(|| (key == "sports").then(|| "your sports kit".to_string()))
}

/// The number of the lesson that starts at `start` on its day (1 = the day's first start).
fn lesson_number(day: &[Period], start: NaiveTime) -> Option<usize> {
    let mut starts: Vec<NaiveTime> = day.iter().map(|p| p.start).collect();
    starts.sort();
    starts.dedup();
    starts.iter().position(|s| *s == start).map(|i| i + 1)
}

/// Tomorrow in one line: the lessons in order (what to pack after each), then the exams with
/// their lesson number.
pub fn tomorrow_line(periods: &[Period], exams: &[Task], taught: &[(String, String)]) -> String {
    let mut subjects: Vec<String> = Vec::new();
    let mut sorted: Vec<&Period> = periods.iter().filter(|p| !p.cancelled).collect();
    sorted.sort_by_key(|p| p.start);
    for p in sorted {
        let said = match items_for(&p.subject, taught) {
            Some(items) => format!("{} (pack {items})", p.subject),
            None => p.subject.clone(),
        };
        if !subjects.iter().any(|s| s.starts_with(&p.subject)) {
            subjects.push(said);
        }
    }
    if subjects.is_empty() {
        return "No lessons tomorrow, Sir.".to_string();
    }
    let mut line = format!("Tomorrow, Sir: {}.", subjects.join(", "));
    for e in exams {
        let number = e.start.and_then(|s| lesson_number(periods, s)).map(|n| format!(" in lesson {n}")).unwrap_or_default();
        line.push_str(&format!(" {} exam{number}.", e.subject));
    }
    line
}

/// The open homework, soonest due first.
pub(crate) fn open_homework<'a>(tasks: &'a [Task], done: &[String]) -> Vec<&'a Task> {
    let mut open: Vec<&Task> = tasks.iter().filter(|t| !t.exam && !done.contains(&t.id)).collect();
    open.sort_by_key(|t| t.date);
    open
}

fn homework_text(open: &[&Task]) -> String {
    open.iter().map(|t| format!("{}  {}  {}", t.date.format("%a %d.%m."), t.subject, t.text.chars().take(70).collect::<String>())).collect::<Vec<_>>().join("\n")
}

/// The soonest open homework of `subject`.
fn homework_of<'a>(open: &[&'a Task], subject: &str) -> Option<&'a Task> {
    open.iter().copied().find(|t| crate::kit_school::subject(&t.subject).as_deref() == Some(subject) || t.subject.eq_ignore_ascii_case(subject))
}

/// Study sessions before each exam of the next three weeks: (day, subject, minutes). Up to four
/// days before an exam, never on the exam's day or in the past; the day before is the longest.
pub fn study_sessions(exams: &[Task], today: NaiveDate) -> Vec<(NaiveDate, String, u32)> {
    let mut out: Vec<(NaiveDate, String, u32)> = Vec::new();
    for e in exams.iter().filter(|e| e.exam && e.date > today && e.date <= today + Days::days(21)) {
        let days = (e.date - today).num_days().min(4);
        for back in 1..=days {
            let day = e.date - Days::days(back);
            if day >= today {
                out.push((day, e.subject.clone(), if back == 1 { 45 } else { 30 }));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

fn plan_text(sessions: &[(NaiveDate, String, u32)]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (day, subject, minutes) in sessions {
        let head = day.format("%a %d.%m.").to_string();
        match lines.last_mut().filter(|l| l.starts_with(&head)) {
            Some(line) => line.push_str(&format!(" · {subject} {minutes} min")),
            None => lines.push(format!("{head}  {subject} {minutes} min")),
        }
    }
    lines.join("\n")
}

/// The study sessions go into the calendar at this time of day (after school).
const STUDY_AT: (u32, u32) = (16, 30);

/// The week he asks about: this one from Monday to Sunday, or the next once it is the weekend.
pub fn week_of(today: NaiveDate, next: bool) -> NaiveDate {
    let monday = today - Days::days(today.weekday().num_days_from_monday() as i64);
    if next || matches!(today.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) { monday + Days::days(7) } else { monday }
}

/// Monday to Sunday in one block: each day's exams, homework due, appointments, and the school
/// days without lessons. (the block, one line to say). `events`: (start, title, all day).
/// `school`: whether WebUntis answered (what it did not say is not said to be nothing).
pub fn week_text(monday: NaiveDate, upcoming: bool, periods: &[Period], tasks: &[Task], done: &[String], events: &[(chrono::NaiveDateTime, String, bool)], school: bool) -> (String, String) {
    let (mut exams, mut due, mut dates, mut free_days) = (0, 0, 0, Vec::new());
    let mut lines = Vec::new();
    for offset in 0..7 {
        let day = monday + Days::days(offset);
        let mut rows: Vec<String> = Vec::new();
        let school_day = offset < 5;
        let lessons: Vec<Period> = periods.iter().filter(|p| p.date == day).cloned().collect();
        if school_day && !lessons.is_empty() && lessons.iter().all(|p| p.cancelled) {
            rows.push("no lessons".to_string());
            free_days.push(day.format("%A").to_string());
        }
        for t in tasks.iter().filter(|t| t.date == day && !done.contains(&t.id)) {
            if t.exam {
                exams += 1;
                let number = t.start.and_then(|s| lesson_number(&lessons, s)).map(|n| format!(" (lesson {n})")).unwrap_or_default();
                rows.push(format!("EXAM  {}{number}", t.subject));
            } else {
                due += 1;
                rows.push(format!("DUE   {}: {}", t.subject, t.text.chars().take(50).collect::<String>()));
            }
        }
        let mut todays: Vec<&(chrono::NaiveDateTime, String, bool)> = events.iter().filter(|(at, _, _)| at.date() == day).collect();
        todays.sort_by_key(|(at, _, _)| *at);
        for (at, title, all_day) in todays {
            dates += 1;
            rows.push(if *all_day { format!("all day  {title}") } else { format!("{}  {title}", at.format("%H:%M")) });
        }
        lines.push(format!("{}{}", day.format("%a %d.%m."), if rows.is_empty() { String::new() } else { format!("\n    {}", rows.join("\n    ")) }));
    }
    let count = |n: usize, one: &str, many: &str| (n > 0).then(|| format!("{} {}", crate::earth::count_word(n).to_lowercase(), if n == 1 { one } else { many }));
    let parts: Vec<String> = [count(exams, "exam", "exams"), count(due, "piece of homework due", "pieces of homework due"), count(dates, "appointment", "appointments")].into_iter().flatten().collect();
    let mut spoken = match parts.as_slice() {
        [] if !school => "No appointments, Sir.".to_string(),
        [] => "A quiet week, Sir: no exams, no homework due and no appointments.".to_string(),
        _ => format!("{}, Sir: {}.", if upcoming { "Next week" } else { "This week" }, crate::briefing::join_and(&parts)),
    };
    if !free_days.is_empty() {
        spoken.push_str(&format!(" No lessons on {}.", crate::briefing::join_and(&free_days)));
    }
    if !school {
        spoken.push_str(" WebUntis does not answer, so its exams and homework are not in it.");
    }
    (lines.join("\n"), spoken)
}

async fn periods(pim: &crate::pim::Pim, from: NaiveDate, to: NaiveDate) -> Result<Vec<Period>, String> {
    Ok(pim
        .lessons(from, to)
        .await?
        .into_iter()
        .map(|l| Period { date: l.date, start: l.start, subject: if l.subject_long.is_empty() { l.subject } else { l.subject_long }, cancelled: l.status == LessonStatus::Cancelled })
        .collect())
}

/// WebUntis's exams and homework, and itslearning's assignments, in a range.
async fn tasks(pim: &crate::pim::Pim, from: NaiveDate, to: NaiveDate) -> Result<Vec<Task>, String> {
    match tasks_there(pim, from, to).await {
        (tasks, None) => Ok(tasks),
        (_, Some(why)) => Err(why),
    }
}

/// What there is of `tasks`, and why WebUntis's part is missing, if it is.
pub(crate) async fn tasks_there(pim: &crate::pim::Pim, from: NaiveDate, to: NaiveDate) -> (Vec<Task>, Option<String>) {
    let (untis, why) = match pim.school_tasks(from, to).await {
        Ok(tasks) => (tasks, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let mut out: Vec<Task> =
        untis.into_iter().map(|t| Task { id: format!("untis:{}", t.id), exam: t.kind == "exam", date: t.date, start: t.start, subject: t.subject, text: t.text }).collect();
    if let Ok(updates) = pim.course_updates(None).await {
        out.extend(updates.into_iter().filter(|u| u.kind == "assignment").filter_map(|u| {
            let due = u.due?.date();
            (due >= from && due <= to).then(|| Task { id: format!("lms:{}", u.id), exam: false, date: due, start: None, subject: u.course, text: u.title })
        }));
    }
    out.extend(own_homework(from, to));
    (out, why)
}

pub async fn school(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let today = chrono::Local::now().date_naive();
    match args["action"].as_str().unwrap_or("") {
        "teach_pack" => {
            let (subject, items) = (args["subject"].as_str().ok_or("Which subject, Sir?")?, args["items"].as_str().ok_or("What do you pack, Sir?")?);
            crate::kit::put(PACK_ITEMS, subject, &json!(items))?;
            let line = format!("Noted, Sir: for {subject} you pack {items}.");
            Ok(say(&line, &line))
        }
        "tomorrow" => {
            let mut day = crate::pim::parse_day("tomorrow", today).unwrap_or(today);
            // (Friday evening: "tomorrow" at school is Monday.)
            while matches!(day.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                day += Days::days(1);
            }
            let periods = periods(&ctx.pim, day, day).await?;
            let exams: Vec<Task> = tasks(&ctx.pim, day, day).await.unwrap_or_default().into_iter().filter(|t| t.exam).collect();
            let taught: Vec<(String, String)> = crate::kit::list(PACK_ITEMS).into_iter().filter_map(|(k, v, _)| Some((k, v.as_str()?.to_string()))).collect();
            let line = tomorrow_line(&periods, &exams, &taught);
            Ok(say(&line, &line))
        }
        "hours" if args["ask"] == "exam" => {
            let (from, to, when) = exam_days(args["day"].as_str(), today);
            let mut exams = tasks(&ctx.pim, from, to).await?;
            // (Its subject is a short code, "M", whose name stands in the timetable.)
            let lessons = ctx.pim.lessons(today, today + Days::days(14)).await.unwrap_or_default();
            name_subjects(&mut exams, &lessons);
            // (One he sat this morning is behind him.)
            let past = |t: &Task| t.date == today && t.start.is_some_and(|at| at < chrono::Local::now().time());
            let asked = |t: &Task| args["subject"].as_str().is_none_or(|wanted| subject(&t.subject).as_deref() == Some(wanted));
            let next = exams.iter().filter(|t| t.exam && !past(t) && asked(t)).min_by_key(|t| (t.date, t.start));
            let line = match next {
                Some(t) => format!("{} {}{}, Sir.", if t.subject.is_empty() { "An exam" } else { &t.subject }, crate::pim::on_day(t.date, today), t.start.map(|at| format!(" at {}", at.format("%-H:%M"))).unwrap_or_default()),
                None => format!("No {}exam is announced for {when}, Sir.", args["subject"].as_str().and_then(crate::pim::english_subject).map(|name| name + " ").unwrap_or_default()),
            };
            Ok(say(&line, &line))
        }
        "homework_add" => {
            let subject = args["subject"].as_str().ok_or("Which subject, Sir?")?;
            let said = args["day"].as_str().unwrap_or("");
            let next_week = matches!(said, "next week" | "nächste woche");
            let day = match crate::pim::parse_day(said, today).filter(|_| !next_week) {
                Some(day) if matches!(said, "today" | "heute" | "tomorrow" | "morgen") => day,
                // ("For Monday", on a Monday.)
                Some(day) if day <= today => today + Days::days(7),
                Some(day) => day,
                // (By its next lesson, where the timetable knows one, else by the next school day.)
                None => {
                    let mut from = if next_week { week_of(today, true) } else { today + Days::days(1) };
                    from = holiday_on(&ctx.pim.holidays().await, from).map_or(from, school_after);
                    let lessons = ctx.pim.lessons(from, from + Days::days(13)).await.unwrap_or_default();
                    let its = lessons.iter().filter(|l| l.status != LessonStatus::Cancelled && self::subject(&l.display_subject()).as_deref() == Some(subject));
                    while matches!(from.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                        from += Days::days(1);
                    }
                    its.map(|l| l.date).min().unwrap_or(from)
                }
            };
            note_homework(subject, args["text"].as_str().unwrap_or(""), day, today)
        }
        "homework_drop" => {
            let line = drop_homework(args["key"].as_str());
            Ok(say(&line, &line))
        }
        "homework_back" => {
            let (key, kept) = DROPPED.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or("There is no homework to bring back, Sir.")?;
            crate::kit::put(HOMEWORK_OWN, &key, &kept)?;
            Ok(say("It is back.", "That homework is back, Sir."))
        }
        "homework_open" => {
            let (key, ..) = crate::kit::list(HOMEWORK_DONE).pop().ok_or("There is no homework ticked off, Sir.")?;
            crate::kit::remove(HOMEWORK_DONE, &key);
            Ok(say("It is open again.", "That homework is open again, Sir."))
        }
        "wake" if args["before"].is_null() => {
            let day = args["day"].as_str().or(args["days"].as_str()).map(|day| format!(" {}", day.replace(", ", " and "))).unwrap_or_default();
            let (what, its) = match args["counts"].as_str() {
                Some("appointments") => ("my first appointment", "appointment"),
                Some("any") => ("my first lesson or appointment", "lesson or appointment"),
                _ => ("school", "lesson"),
            };
            // (Without a timetable there is no first lesson to ask about. One the school doesn't show yet will come.)
            if its == "lesson" {
                ctx.pim.lessons(today, today + Days::days(14)).await.map(|_| ()).or_else(|why| if why == crate::webuntis_client::TOO_FAR { Ok(()) } else { Err(why) })?;
            }
            let always = if args["always"] == true { "always " } else { "" };
            crate::missing::run(&json!({ "question": format!("How long before your first {its}, Sir?"), "orders": [format!("{always}wake me {{}} before {what}{day}")], "tool": "school_day" }))
        }
        "wake" if args["always"] == true => {
            // (As new as it can be had: he says right away when it rings next.)
            if args["counts"] != "appointments" {
                let _ = ctx.pim.lessons(today, today + Days::days(14)).await;
            }
            let call = json!({ "action": "set", "minutes_before_first_lesson": args["before"], "counts": args["counts"], "repeat": args["days"] });
            let done = Box::pin(ctx.execute("set_smart_morning_alarm", &call)).await;
            if done.success { Ok(done.output) } else { Err(done.output) }
        }
        "wake" | "remind" => {
            let now = chrono::Local::now().naive_local();
            let asked = args["day"].as_str().and_then(|day| crate::pim::parse_day(day, today));
            let wake = args["action"] == "wake";
            let after = !wake && args["after"] == true;
            let shift = if wake { Days::minutes(-args["before"].as_i64().unwrap_or(60)) } else { Days::minutes(if after { 10 } else { -45 }) };
            let text = args["text"].as_str().unwrap_or("").trim();
            let lessons = ctx.pim.lessons(asked.unwrap_or(today), asked.unwrap_or(today + Days::days(14))).await;
            let Some(at) = lessons.as_ref().ok().and_then(|lessons| bell(lessons, asked, after, shift, now)) else {
                if !wake {
                    // (No timetable, or no school that day: at the time he says.)
                    let day = args["day"].as_str().map(|day| format!(" {day}")).unwrap_or_default();
                    return crate::missing::run(&json!({ "question": "At what time, Sir?", "orders": [format!("remind me{day} at {{}} to {text}"), format!("remind me{day} {{}} to {text}")], "tool": "reminders" }));
                }
                lessons?;
                if asked.is_none() {
                    let why = crate::smart_alarm_ahead::none_ahead("lesson");
                    return Ok(say(&format!("No alarm set. {why}"), &format!("I set no alarm, Sir. {why}")));
                }
                return Ok(say("No alarm set: no school then.", "There is no school then, Sir, so I set no alarm."));
            };
            let (tool, call) = if wake {
                ("set_smart_morning_alarm", json!({ "wake_time": at.format("%H:%M").to_string(), "day": at.date().to_string() }))
            } else {
                let due = at.and_local_timezone(chrono::Local).earliest().ok_or("That hour does not exist, Sir.")?;
                ("reminders", json!({ "action": "set", "text": text, "due_ms": due.timestamp_millis() }))
            };
            let done = Box::pin(ctx.execute(tool, &call)).await;
            if !done.success {
                return Err(done.output);
            }
            let (on, clock) = (crate::pim::on_day(at.date(), today), at.format("%-H:%M"));
            let line = if wake {
                format!("I'll wake you {on} at {clock}, Sir, {} before your first lesson.", crate::reminders::spoken_duration(-shift.num_seconds()))
            } else {
                format!("I'll remind you {on} at {clock}, Sir, {} school: {text}.", if after { "after" } else { "before" })
            };
            Ok(say(&line, &line))
        }
        "holidays" => {
            let all = ctx.pim.holidays().await;
            if let Some(why) = ctx.pim.config().missing(crate::pim_config::WEBUNTIS).filter(|_| all.is_empty()) {
                return Err(why);
            }
            let line = holidays_line(&all, args["ask"].as_str().unwrap_or("start"), args["which"].as_str(), today);
            Ok(say(&line, &line))
        }
        "hours" if matches!(args["ask"].as_str(), Some("have" | "when" | "where" | "who")) => {
            let (ask, subject) = (args["ask"].as_str().unwrap_or("when"), args["subject"].as_str().ok_or("Which subject, Sir?")?);
            let asked = args["day"].as_str().and_then(|day| crate::pim::parse_day(day, today));
            // (In the holidays: the first lesson after them.)
            let first = holiday_on(&ctx.pim.holidays().await, today).map_or(today, school_after);
            let (from, to) = asked.map_or((first, first + Days::days(14)), |day| (day, day));
            let lessons = ctx.pim.lessons(from, to).await;
            // (A music lesson of his own stands in his calendar.)
            if !lessons.iter().flatten().any(|l| self::subject(&l.display_subject()).as_deref() == Some(subject)) {
                let _ = ctx.pim.schedule(today, today + Days::days(14)).await;
                let (now, last) = (chrono::Local::now().naive_local(), today + Days::days(if asked.is_some() { 14 } else { 30 }));
                let its = |e: &crate::calendar_client::CalEvent| asked.is_none_or(|day| e.start.date() == day) && is_about(&e.title, subject);
                if let Some(e) = ctx.pim.calendar().events_between(now, last.and_time(now.time())).into_iter().filter(|e| !e.all_day && e.start > now).find(its) {
                    let place = if e.location.trim().is_empty() { String::new() } else { format!(", {}", e.location.trim()) };
                    let line = format!("In your calendar, Sir: {} {} at {}{place}.", e.title, crate::pim::on_day(e.start.date(), today), e.start.format("%-H:%M"));
                    return Ok(say(&line, &line));
                }
            }
            let lessons = lessons?;
            let free = match asked {
                Some(day) => ctx.pim.no_school(day).await,
                None => None,
            };
            let line = free.map_or_else(|| about_one(ask, subject, &lessons, asked, chrono::Local::now().naive_local()), |why| format!("No, Sir. {}", crate::pim::capitalise(&why)));
            Ok(say(&line, &line))
        }
        "hours" => {
            let (ask, now) = (args["ask"].as_str().unwrap_or("any"), chrono::Local::now().naive_local());
            let asked = args["day"].as_str().and_then(|day| crate::pim::parse_day(day, today));
            let mut day = asked.unwrap_or(today);
            let mut lessons = match ctx.pim.lessons(day, day + Days::days(1)).await {
                // (Without a timetable his calendar still knows what is next.)
                Err(_) if ask == "next" => Vec::new(),
                lessons => lessons?,
            };
            // ("When does school start?" in the evening is about the next school day.)
            let nth = ask.strip_prefix("lesson ").and_then(|n| n.parse::<u32>().ok());
            if asked.is_none() && (nth.is_some() || matches!(ask, "start" | "changed")) && !lessons.iter().any(|l| l.date == day && l.start > now.time()) {
                day += Days::days(1);
                while matches!(day.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                    day += Days::days(1);
                }
                lessons = ctx.pim.lessons(day, day).await?;
            }
            // ("When is my next free period?" may be about tomorrow, or Monday.)
            if asked.is_none() && ask == "gap" {
                lessons = ctx.pim.lessons(today, today + Days::days(7)).await?;
                day = (0..=7).map(|n| today + Days::days(n)).find(|day| !free_periods(&lessons, *day, now).is_empty()).unwrap_or(today);
            }
            let told = match nth {
                Some(n) => {
                    let mut grid = ctx.pim.periods().await;
                    if grid.is_empty() {
                        grid = periods_of(&ctx.pim.lessons(day, day + Days::days(7)).await.unwrap_or_default());
                    }
                    period_line(n, &grid, &lessons, day, today)
                }
                None if ask == "changed" => changed_line(&lessons, args["subject"].as_str(), day, today),
                None => hours_line(ask, &lessons, day, now),
            };
            let line = match told {
                Some(line) => line,
                None if matches!(ask, "next" | "who_next") => {
                    let _ = ctx.pim.schedule(today, today + Days::days(7)).await;
                    let next = ctx.pim.calendar().events_between(now, now + Days::days(7)).into_iter().find(|e| !e.all_day && e.start > now);
                    match next {
                        Some(e) => format!("No more lessons today, Sir. In your calendar: {}, {} at {}.", e.title, crate::pim::on_day(e.start.date(), today), e.start.format("%-H:%M")),
                        None => "Nothing more today, Sir.".to_string(),
                    }
                }
                None => match ctx.pim.no_school(day).await {
                    Some(why) if ask == "any" => format!("No, Sir. {why}"),
                    Some(why) => crate::pim::capitalise(&why),
                    None => format!("No school {}, Sir.", crate::pim::on_day(day, today)),
                },
            };
            Ok(say(&line, &line))
        }
        "homework" | "homework_done" => {
            // (WebUntis switched off or out of reach: what itslearning holds is still homework.)
            let (all, why) = tasks_there(&ctx.pim, today, today + Days::days(14)).await;
            let every = args["subject"] == "all";
            if let (true, Some(why)) = (all.is_empty() && !every, why) {
                return Err(why);
            }
            let done: Vec<String> = crate::kit::list(HOMEWORK_DONE).into_iter().map(|(k, _, _)| k).collect();
            let mut open = open_homework(&all, &done);
            let mut spoken = String::new();
            if every && args["sure"] != true {
                let mut subjects: Vec<String> = Vec::new();
                for task in &open {
                    if !subjects.contains(&task.subject) {
                        subjects.push(task.subject.clone());
                    }
                }
                if subjects.is_empty() {
                    return Ok(say("Well done, Sir.", "Well done, Sir."));
                }
                let question = format!("Well done, Sir. Shall I tick off {}?", crate::briefing::join_and(&subjects));
                return crate::missing::run(&json!({ "question": question, "offer": { "tool": "school_day", "args": { "action": "homework_done", "subject": "all", "sure": true } } }));
            }
            if every {
                for task in open.drain(..) {
                    crate::kit::put(HOMEWORK_DONE, &task.id, &json!(true))?;
                }
                spoken = "All ticked off, Sir. ".to_string();
            } else if args["action"] == "homework_done" {
                let subject = args["subject"].as_str().ok_or("Which subject, Sir?")?;
                let task = homework_of(&open, subject).ok_or_else(|| format!("I see no open {subject} homework, Sir."))?;
                crate::kit::put(HOMEWORK_DONE, &task.id, &json!(true))?;
                spoken = format!("Ticked off, Sir: {} homework. ", task.subject);
                let id = task.id.clone();
                open.retain(|t| t.id != id);
            }
            // (What is to be done, where that is short: "page 45".)
            let what = open.first().map(|task| task.text.trim()).filter(|what| !what.is_empty() && what.split_whitespace().count() <= 8);
            let what = what.map_or(String::new(), |what| format!(", {}", what.trim_end_matches('.')));
            spoken.push_str(&match open.len() {
                0 => format!("No homework left{}.", if every { "" } else { ", Sir" }),
                1 => format!("One left: {} by {}{what}.", open[0].subject, open[0].date.format("%A")),
                n => format!("{n} left; the next is {} by {}{what}.", open[0].subject, open[0].date.format("%A")),
            });
            let text = if open.is_empty() { "All done.".to_string() } else { homework_text(&open) };
            crate::kit::show_text("homework", "HOMEWORK", &text, [420.0, 220.0]);
            Ok(say(&spoken, &spoken))
        }
        "week" => {
            let monday = week_of(today, args["next"].as_bool().unwrap_or(false));
            let sunday = monday + Days::days(6);
            let periods = periods(&ctx.pim, monday, sunday).await;
            let (tasks, why) = tasks_there(&ctx.pim, monday, sunday).await;
            // (Not set up at all is no failure to tell him about every week.)
            let school = (periods.is_ok() && why.is_none()) || ctx.pim.config().missing(crate::pim_config::WEBUNTIS).is_some();
            let periods = periods.unwrap_or_default();
            let done: Vec<String> = crate::kit::list(HOMEWORK_DONE).into_iter().map(|(k, _, _)| k).collect();
            let _ = ctx.pim.schedule(monday, sunday).await;
            let (from, to) = (monday.and_hms_opt(0, 0, 0).ok_or("bad day")?, (sunday + Days::days(1)).and_hms_opt(0, 0, 0).ok_or("bad day")?);
            let events: Vec<(chrono::NaiveDateTime, String, bool)> = ctx.pim.calendar().events_between(from, to).into_iter().map(|e| (e.start, e.title, e.all_day)).collect();
            let (text, spoken) = week_text(monday, monday > today, &periods, &tasks, &done, &events, school);
            crate::kit::show_text("week_ahead", &format!("WEEK // {} – {}", monday.format("%d.%m."), sunday.format("%d.%m.")), &text, [440.0, 520.0]);
            Ok(say(&spoken, &spoken))
        }
        "study_plan" | "plan_to_calendar" => {
            let exams: Vec<Task> = tasks(&ctx.pim, today, today + Days::days(21)).await?.into_iter().filter(|t| t.exam).collect();
            let sessions = study_sessions(&exams, today);
            if sessions.is_empty() {
                return Ok(say("No exams in the next three weeks, Sir: nothing to plan.", "No exams in the next three weeks, Sir."));
            }
            if args["action"] == "plan_to_calendar" {
                let (mut added, mut there, mut left, now) = (0, 0, 0, chrono::Local::now().naive_local());
                for (day, subject, minutes) in &sessions {
                    let start = day.and_hms_opt(STUDY_AT.0, STUDY_AT.1, 0).ok_or("bad time")?;
                    let end = start + Days::minutes(*minutes as i64);
                    let title = format!("Study: {subject}");
                    // (Not one whose hour is past, nor one that stands there from the last time.)
                    if start <= now {
                        continue;
                    }
                    left += 1;
                    if ctx.pim.calendar().events_between(start, end).iter().any(|e| e.title == title) {
                        there += 1;
                        continue;
                    }
                    let call = json!({"title": title, "start_time": start.format("%Y-%m-%d %H:%M").to_string(), "end_time": end.format("%Y-%m-%d %H:%M").to_string()});
                    if crate::pim::run_tool(ctx, "create_calendar_event", &call).await.is_ok() {
                        added += 1;
                    }
                }
                let line = match added {
                    0 if left == 0 => "The hour for studying is over today, Sir, and no other day is left before the exam.".to_string(),
                    0 if there == 0 => return Err("Your calendar took none of the study sessions, Sir.".to_string()),
                    0 => "Your study plan stands in your calendar already, Sir.".to_string(),
                    1 => format!("One study session more is in your calendar, Sir, at {}:{:02}.", STUDY_AT.0, STUDY_AT.1),
                    _ => format!("{added} study sessions are in your calendar, Sir, at {}:{:02}.", STUDY_AT.0, STUDY_AT.1),
                };
                return Ok(say(&line, &line));
            }
            crate::kit::show_text("study_plan", "STUDY PLAN", &plan_text(&sessions), [420.0, 240.0]);
            crate::hud_lines::offer("add my study plan to the calendar");
            let line = format!("{} sessions before {} exams, Sir. Shall I put them in your calendar?", sessions.len(), exams.iter().filter(|e| e.date > today).count());
            Ok(say(&line, &line))
        }
        other => Err(format!("The school kit has no action '{other}'.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, day).unwrap()
    }
    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }
    fn period(start: NaiveTime, subject: &str) -> Period {
        Period { date: d(17), start, subject: subject.into(), cancelled: false }
    }
    fn task(id: &str, exam: bool, day: u32, subject: &str) -> Task {
        Task { id: id.into(), exam, date: d(day), start: None, subject: subject.into(), text: "p. 42".into() }
    }

    #[test]
    fn school_days_are_heard_in_english_and_german() {
        for (said, want) in [
            ("what do i need tomorrow", json!({"action": "tomorrow"})),
            ("was muss ich morgen einpacken", json!({"action": "tomorrow"})),
            ("what do i need to pack for school tomorrow", json!({"action": "tomorrow"})),
            ("which books do i need for school tomorrow", json!({"action": "tomorrow"})),
            ("what books do i need tomorrow", json!({"action": "tomorrow"})),
            ("for pe i need my sports kit", json!({"action": "teach_pack", "subject": "sports", "items": "my sports kit"})),
            ("für chemie brauche ich meinen kittel", json!({"action": "teach_pack", "subject": "chemistry", "items": "meinen kittel"})),
            ("what homework is left", json!({"action": "homework"})),
            ("What homework do I have for tomorrow?", json!({"action": "homework"})),
            ("do I have any homework left?", json!({"action": "homework"})),
            ("did we get homework", json!({"action": "homework"})),
            ("What's my homework?", json!({"action": "homework"})),
            ("habe ich noch Hausaufgaben auf?", json!({"action": "homework"})),
            ("was hab ich für morgen auf", json!({"action": "homework"})),
            ("Hausaufgaben", json!({"action": "homework"})),
            ("I finished my homework", json!({"action": "homework_done", "subject": "all"})),
            ("I'm done with my homework", json!({"action": "homework_done", "subject": "all"})),
            ("Homework's done", json!({"action": "homework_done", "subject": "all"})),
            ("Ich bin mit den Hausaufgaben fertig", json!({"action": "homework_done", "subject": "all"})),
            ("maths homework done", json!({"action": "homework_done", "subject": "mathematics"})),
            ("mathe hausaufgaben erledigt", json!({"action": "homework_done", "subject": "mathematics"})),
            ("ich habe die physik hausaufgaben gemacht", json!({"action": "homework_done", "subject": "physics"})),
            ("make me a study plan", json!({"action": "study_plan"})),
            ("mach mir einen lernplan", json!({"action": "study_plan"})),
            ("add my study plan to the calendar", json!({"action": "plan_to_calendar"})),
            ("what's my week like", json!({"action": "week", "next": false})),
            ("what does my next week look like", json!({"action": "week", "next": true})),
            ("show me my week ahead", json!({"action": "week", "next": false})),
            ("wie sieht meine nächste Woche aus", json!({"action": "week", "next": true})),
            ("zeig mir meine Woche", json!({"action": "week", "next": false})),
            ("what homework is due tomorrow", json!({"action": "homework"})),
            ("Do I have school tomorrow?", json!({"action": "hours", "ask": "any", "day": "tomorrow"})),
            ("Habe ich morgen Schule?", json!({"action": "hours", "ask": "any", "day": "tomorrow"})),
            ("Habe ich am Mittwoch Schule?", json!({"action": "hours", "ask": "any", "day": "mittwoch"})),
            ("Welche Stunde habe ich gerade?", json!({"action": "hours", "ask": "now", "day": null})),
            ("When does school start on Monday?", json!({"action": "hours", "ask": "start", "day": "monday"})),
            ("Wann muss ich morgen in der Schule sein?", json!({"action": "hours", "ask": "start", "day": "tomorrow"})),
            ("What time is school over?", json!({"action": "hours", "ask": "end", "day": null})),
            ("What do I have next?", json!({"action": "hours", "ask": "next", "day": null})),
            ("What lesson do I have right now?", json!({"action": "hours", "ask": "now", "day": null})),
            ("When is my next exam?", json!({"action": "hours", "ask": "exam", "day": null})),
            ("Wann ist meine nächste Klausur?", json!({"action": "hours", "ask": "exam", "day": null})),
            ("Which lessons are cancelled?", json!({"action": "hours", "ask": "changed", "day": null})),
            ("Is anything cancelled tomorrow?", json!({"action": "hours", "ask": "changed", "day": "tomorrow"})),
            ("Do I have a substitute teacher tomorrow?", json!({"action": "hours", "ask": "changed", "day": "tomorrow"})),
            ("What's cancelled today?", json!({"action": "hours", "ask": "changed", "day": "today"})),
            ("Welche Stunden fallen morgen aus?", json!({"action": "hours", "ask": "changed", "day": "tomorrow"})),
            ("Fällt morgen was aus?", json!({"action": "hours", "ask": "changed", "day": "tomorrow"})),
            ("Is my math lesson cancelled?", json!({"action": "hours", "ask": "changed", "day": null, "subject": "mathematics"})),
            ("Is maths off tomorrow?", json!({"action": "hours", "ask": "changed", "day": "tomorrow", "subject": "mathematics"})),
            ("Is physics cancelled on Monday?", json!({"action": "hours", "ask": "changed", "day": "monday", "subject": "physics"})),
            ("Fällt Mathe morgen aus?", json!({"action": "hours", "ask": "changed", "day": "tomorrow", "subject": "mathematics"})),
            ("What do I have first tomorrow?", json!({"action": "hours", "ask": "start", "day": "tomorrow"})),
            ("Was habe ich morgen in der ersten Stunde?", json!({"action": "hours", "ask": "start", "day": "tomorrow"})),
            ("When does school start again?", json!({"action": "hours", "ask": "start", "day": null})),
            ("What's my last lesson today?", json!({"action": "hours", "ask": "end", "day": "today"})),
            ("How long do I still have school?", json!({"action": "hours", "ask": "until", "day": null})),
            ("Wie lange habe ich noch Schule?", json!({"action": "hours", "ask": "until", "day": null})),
            ("How long until the break?", json!({"action": "hours", "ask": "break", "day": null})),
            ("When's the next break?", json!({"action": "hours", "ask": "break", "day": null})),
            ("Wie lange noch bis zur Pause?", json!({"action": "hours", "ask": "break", "day": null})),
            ("Where is my next lesson?", json!({"action": "hours", "ask": "next", "day": null})),
            ("Which room do I have next?", json!({"action": "hours", "ask": "next", "day": null})),
            ("Who do I have next?", json!({"action": "hours", "ask": "who_next", "day": null})),
            ("Do I have PE tomorrow?", json!({"action": "hours", "ask": "have", "day": "tomorrow", "subject": "sports"})),
            ("Hab ich morgen Sport?", json!({"action": "hours", "ask": "have", "day": "tomorrow", "subject": "sports"})),
            ("When is my next maths lesson?", json!({"action": "hours", "ask": "when", "day": null, "subject": "mathematics"})),
            ("When do I have computer science?", json!({"action": "hours", "ask": "when", "day": null, "subject": "computer science"})),
            ("Wann habe ich wieder Mathe?", json!({"action": "hours", "ask": "when", "day": null, "subject": "mathematics"})),
            ("What room is physics in on Monday?", json!({"action": "hours", "ask": "where", "day": "monday", "subject": "physics"})),
            ("In welchem Raum habe ich Mathe?", json!({"action": "hours", "ask": "where", "day": null, "subject": "mathematics"})),
            ("Who teaches maths?", json!({"action": "hours", "ask": "who", "day": null, "subject": "mathematics"})),
            ("Who is my English teacher?", json!({"action": "hours", "ask": "who", "day": null, "subject": "english"})),
            ("Wer ist mein Mathelehrer?", json!({"action": "hours", "ask": "who", "day": null, "subject": "mathematics"})),
            ("When are the next holidays?", json!({"action": "holidays", "ask": "next", "which": null})),
            ("When do the holidays start?", json!({"action": "holidays", "ask": "start", "which": null})),
            ("How many days until the summer holidays?", json!({"action": "holidays", "ask": "next", "which": "sommer"})),
            ("How long until Christmas break?", json!({"action": "holidays", "ask": "next", "which": "weihnacht"})),
            ("Wann fangen die Sommerferien an?", json!({"action": "holidays", "ask": "start", "which": "sommer"})),
            ("Wie lange noch bis zu den Ferien?", json!({"action": "holidays", "ask": "next", "which": null})),
            ("When do the Christmas holidays end?", json!({"action": "holidays", "ask": "end", "which": "weihnacht"})),
            ("Wake me up an hour before school", json!({"action": "wake", "before": 60, "day": null})),
            ("Wake me tomorrow 90 minutes before my first lesson", json!({"action": "wake", "before": 90, "day": "tomorrow"})),
            ("Set an alarm for school tomorrow", json!({"action": "wake", "before": null, "day": "tomorrow"})),
            ("Always wake me an hour before my first lesson", json!({"action": "wake", "always": true, "before": 60, "counts": "lessons", "days": null})),
            ("Wake me up every school day 75 minutes before school", json!({"action": "wake", "always": true, "before": 75, "counts": "lessons", "days": null})),
            ("Wake me an hour and 15 minutes before school every Monday and Thursday", json!({"action": "wake", "always": true, "before": 75, "counts": "lessons", "days": "every Monday and Thursday"})),
            ("Create an adaptive alarm that always rings 90 minutes before my first lesson or so starts", json!({"action": "wake", "always": true, "before": 90, "counts": "lessons", "days": null})),
            ("Make me an alarm that rings an hour before my first appointment", json!({"action": "wake", "always": true, "before": 60, "counts": "appointments", "days": null})),
            ("Wake me every day an hour before my first lesson or appointment", json!({"action": "wake", "always": true, "before": 60, "counts": "any", "days": "every day"})),
            ("Weck mich immer eine Stunde vor der ersten Stunde", json!({"action": "wake", "always": true, "before": 60, "counts": "lessons", "days": null})),
            ("Weck mich jeden Schultag 75 Minuten vor der Schule", json!({"action": "wake", "always": true, "before": 75, "counts": "lessons", "days": null})),
            ("Always wake me in time for school", json!({"action": "wake", "always": true, "before": null, "counts": "lessons", "days": null})),
            ("Always wake me an hour before my first appointment every Monday, Wednesday and Saturday", json!({"action": "wake", "always": true, "before": 60, "counts": "appointments", "days": "every Monday, Wednesday, Saturday"})),
            ("Always wake me an hour before my first appointment on weekends", json!({"action": "wake", "always": true, "before": 60, "counts": "appointments", "days": "on weekends"})),
            ("Set an alarm that rings two hours before school tomorrow", json!({"action": "wake", "before": 120, "day": "tomorrow"})),
            ("Always wake me an hour before school on Monday", json!({"action": "wake", "always": true, "before": 60, "counts": "lessons", "days": "every Monday"})),
            ("Stell mir einen Wecker eine Stunde vor der Schule", json!({"action": "wake", "before": 60, "day": null})),
            ("Weck mich morgen eine Stunde vor der ersten Stunde", json!({"action": "wake", "before": 60, "day": "morgen"})),
            ("Weck mich eine Stunde vor der Schule", json!({"action": "wake", "before": 60, "day": null})),
            ("How long is it until school starts again?", json!({"action": "holidays", "ask": "end", "which": null})),
            ("How long until the holidays end?", json!({"action": "holidays", "ask": "end", "which": null})),
            ("Wie lange noch, bis die Schule wieder anfängt?", json!({"action": "holidays", "ask": "end", "which": null})),
            ("Wie lange gehen die Ferien noch?", json!({"action": "holidays", "ask": "end", "which": null})),
            ("When is my next day off?", json!({"action": "holidays", "ask": "off", "which": null})),
            ("How many lessons do I have tomorrow?", json!({"action": "hours", "ask": "count", "day": "tomorrow"})),
            ("Wie viele Stunden habe ich morgen Schule?", json!({"action": "hours", "ask": "count", "day": "tomorrow"})),
            ("Do I have a free period today?", json!({"action": "hours", "ask": "gap", "day": "today"})),
            ("Habe ich morgen eine Freistunde?", json!({"action": "hours", "ask": "gap", "day": "tomorrow"})),
            ("Do I have a test this week?", json!({"action": "hours", "ask": "exam", "day": "this week"})),
            ("Schreibe ich morgen eine Arbeit?", json!({"action": "hours", "ask": "exam", "day": "tomorrow"})),
            ("When is the maths exam?", json!({"action": "hours", "ask": "exam", "day": null, "subject": "mathematics"})),
            ("Do we have an English test tomorrow?", json!({"action": "hours", "ask": "exam", "day": "tomorrow", "subject": "english"})),
            ("Wann schreiben wir die Mathearbeit?", json!({"action": "hours", "ask": "exam", "day": null, "subject": "mathematics"})),
            ("Did I do all my homework?", json!({"action": "homework"})),
        ] {
            assert_eq!(school_command(&crate::intents::normalize_phrase(said)), Some(want.clone()), "{said}");
        }
        for not in ["is the music off", "is the computer off", "is my music off now", "what do i need", "the homework of the dog", "for you i need nothing", "my week was long", "what a week", "i have to do my homework", "help me with my homework", "remind me to do my homework", "start homework mode"] {
            assert_eq!(school_command(&crate::intents::normalize_phrase(not)), None, "{not}");
        }
    }

    #[test]
    fn homework_told_by_word_is_kept_with_its_day() {
        let add = |subject: &str, text: &str, day: Option<&str>| Some(json!({"action": "homework_add", "subject": subject, "text": text, "day": day}));
        for (said, want) in [
            ("I have maths homework for Monday: page 45, exercise 3.", add("mathematics", "page 45, exercise 3", Some("monday"))),
            ("add math homework page 45 for monday", add("mathematics", "page 45", Some("monday"))),
            ("Add homework for physics by Friday, read chapter 4", add("physics", "read chapter 4", Some("friday"))),
            ("Note my homework: maths page 45", add("mathematics", "page 45", None)),
            ("We've got English homework for tomorrow, write a text about Berlin", add("english", "write a text about Berlin", Some("tomorrow"))),
            ("I have maths homework for Monday", add("mathematics", "", Some("monday"))),
            ("Wir haben in Mathe Seite 45 auf", add("mathematics", "Seite 45", None)),
            ("Ich habe in Physik Aufgabe 3 bis Montag auf", add("physics", "Aufgabe 3", Some("montag"))),
            ("Mathehausaufgaben für Montag, Seite 45", add("mathematics", "Seite 45", Some("montag"))),
            ("I have maths homework for next week, page 45", add("mathematics", "page 45", Some("next week"))),
            ("Add maths homework for today, page 45", add("mathematics", "page 45", Some("today"))),
            ("I have physics homework due January 15th, exercise 3", add("physics", "exercise 3", Some("january 15th"))),
            ("Add physics homework for the 15th of January", add("physics", "", Some("the 15th of january"))),
            ("Mathehausaufgaben bis 15. Januar, Seite 45", add("mathematics", "Seite 45", Some("15. januar"))),
            // (Those are done.)
            ("Ich habe Mathehausaufgaben für morgen gemacht", Some(json!({"action": "homework_done", "subject": "mathematics"}))),
            ("Ich habe die Mathehausaufgaben bis Montag schon erledigt", Some(json!({"action": "homework_done", "subject": "mathematics"}))),
        ] {
            assert_eq!(homework_command(&crate::intents::normalize_phrase(said), said), want, "{said}");
        }
        for not in ["I have to do my homework", "I have maths homework but no time", "write down my homework", "what's my maths homework for monday", "remind me to do my maths homework tomorrow", "In Mathe haben wir nichts auf", "I got homework in maths", "the homework is on page 45", "add milk to my shopping list", "I have a maths exam on Monday"] {
            assert_eq!(homework_command(&crate::intents::normalize_phrase(not), not), None, "{not}");
        }
        assert_eq!(crate::phrasings::route("Write down my homework").map(|(tool, _)| tool).as_deref(), Some(crate::missing::TOOL), "no note of those words");
        let _guard = crate::kit::test_lock();
        // (A countdown of his own is not the school's.)
        let until = "how many days until my holidays";
        assert_eq!(school_command(until).map(|args| args["action"].clone()), Some(json!("holidays")));
        crate::countdowns::run(&json!({"action": "set", "name": "holidays", "date": "2999-07-01", "mine": true})).unwrap();
        assert_eq!(school_command(until), None);
        crate::countdowns::run(&json!({"action": "delete", "name": "holidays"})).unwrap();
        crate::kit::clear(HOMEWORK_OWN);
        let line = note_homework("mathematics", "page 45", d(23), d(17)).unwrap();
        assert!(line.starts_with("Noted, Sir: Mathematics for Monday"), "{line}");
        assert!(line.contains(", page 45."), "{line}");
        let own = own_homework(d(17), d(30));
        assert_eq!((own.len(), own[0].subject.as_str(), own[0].date, own[0].exam), (1, "Mathematics", d(23), false));
        assert_eq!(homework_of(&open_homework(&own, &[]), "mathematics").map(|t| t.id.clone()), Some(own[0].id.clone()), "ticked off as the school's own");
        assert!(own_homework(d(24), d(30)).is_empty());
        // Taken back by its key, and the one he deleted comes back.
        let first = noted_last();
        note_homework("physics", "exercise 3", d(24), d(17)).unwrap();
        assert_eq!(drop_homework(first.as_deref()), "The Mathematics homework is gone, Sir.");
        assert_eq!(own_homework(d(17), d(30)).iter().map(|t| t.subject.as_str()).collect::<Vec<_>>(), ["Physics"]);
        let (key, kept) = DROPPED.lock().unwrap().take().unwrap();
        crate::kit::put(HOMEWORK_OWN, &key, &kept).unwrap();
        assert_eq!(own_homework(d(17), d(30)).len(), 2);
        assert_eq!(drop_homework(Some("no such")), "I have noted no homework of yours, Sir.");
        // (Long over: gone with the next one that is noted.)
        note_homework("physics", "", d(17) + Days::days(60), d(17) + Days::days(59)).unwrap();
        assert_eq!(crate::kit::list(HOMEWORK_OWN).len(), 1);
        crate::kit::clear(HOMEWORK_OWN);
    }

    #[test]
    fn a_subject_is_told_by_its_room_its_teacher_and_its_next_lesson() {
        let lesson = |day: u32, start: NaiveTime, subject: &str, teacher: &str, status: LessonStatus| Lesson {
            date: d(day), start, end: start + chrono::Duration::minutes(90), subject: subject.into(), subject_long: subject.into(), teachers: vec![teacher.into()], rooms: vec!["204".into()], original_rooms: Vec::new(), original_teachers: Vec::new(), status, note: String::new(),
        };
        use LessonStatus::{Cancelled, Regular};
        let all = [lesson(17, t(8, 0), "Mathematik", "MUS", Regular), lesson(18, t(9, 50), "Mathematik", "MUS", Cancelled), lesson(19, t(9, 50), "Mathematik", "", Regular), lesson(17, t(9, 50), "Physik", "BSP", Regular)];
        let told = |ask: &str, wanted: &str, day: Option<u32>, h: u32| about_one(ask, wanted, &all, day.map(d), d(17).and_time(t(h, 0)));
        assert_eq!(told("have", "physics", Some(17), 7), "Yes, Sir, today at 9:50 in room 204.");
        assert_eq!(told("have", "mathematics", Some(18), 7), "Mathematics is cancelled tomorrow, Sir.");
        assert_eq!(told("have", "physics", Some(18), 7), "No Physics tomorrow, Sir.");
        assert_eq!(told("where", "mathematics", None, 7), "In room 204, Sir, today at 8:00.");
        assert_eq!(told("who", "mathematics", None, 7), "MUS, Sir. Mathematics is today at 8:00 in room 204.");
        let next = told("when", "mathematics", None, 12);
        assert!(next.starts_with("On Thursday") && next.ends_with("at 9:50 in room 204, Sir."), "today's is over and tomorrow's cancelled: {next}");
        assert!(told("who", "mathematics", None, 12).starts_with("Your timetable names no teacher, Sir."));
        assert_eq!(told("when", "latin", None, 7), "I see no Latin in the next two weeks, Sir.");
    }

    #[test]
    fn the_holidays_are_told_with_their_days() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let holiday = |name: &str, from, to| Holiday { name: name.into(), from, to };
        let all = [
            holiday("Weihnachtsferien", day(2026, 12, 21), day(2027, 1, 8)),
            holiday("Beweglicher Ferientag", day(2027, 2, 5), day(2027, 2, 5)),
            holiday("Osterferien", day(2027, 3, 30), day(2027, 4, 9)),
        ];
        let told = |ask: &str, which: Option<&str>, today| holidays_line(&all, ask, which, today);
        assert_eq!(told("start", None, day(2026, 12, 14)), "The Christmas holidays start on Monday 21 December, Sir, in 7 days.");
        assert_eq!(told("start", None, day(2026, 12, 26)), "The Christmas holidays last until Friday 8 January, Sir. School starts again on Monday 11 January, in 16 days.");
        assert_eq!(told("next", None, day(2026, 12, 26)), "The Easter holidays start on Tuesday 30 March, Sir, in 13 weeks.");
        assert_eq!(told("end", Some("oster"), day(2026, 12, 26)), "The Easter holidays end on Friday 9 April, Sir. They start on Tuesday 30 March, in 13 weeks.");
        assert_eq!(told("off", None, day(2027, 2, 1)), "Friday 5 February, Sir, in 4 days: Beweglicher Ferientag.");
        assert_eq!(told("start", Some("sommer"), day(2026, 12, 26)), "Your timetable names none yet, Sir.");
    }

    #[test]
    fn the_timetable_answers_in_one_sentence() {
        assert_eq!(school_command("what lesson do i have tomorrow"), None, "that day's timetable");
        for said in ["what do i have in the second period tomorrow", "what is my second lesson tomorrow", "was habe ich morgen in der zweiten stunde", "was ist morgen meine zweite stunde"] {
            assert_eq!(school_command(said), Some(json!({"action": "hours", "ask": "lesson 2", "day": "tomorrow"})), "{said}");
        }
        let lesson = |day: u32, start: NaiveTime, end: NaiveTime, subject: &str, status: LessonStatus| Lesson {
            date: d(day), start, end, subject: subject.into(), subject_long: subject.into(), teachers: Vec::new(), rooms: vec!["204".into()], original_rooms: Vec::new(), original_teachers: Vec::new(), status, note: String::new(),
        };
        use LessonStatus::{Cancelled, Regular};
        let all = [lesson(17, t(8, 0), t(9, 30), "Physik", Cancelled), lesson(17, t(9, 50), t(11, 20), "Mathematik", Regular), lesson(17, t(11, 30), t(13, 0), "Deutsch", Regular), lesson(18, t(8, 0), t(9, 30), "Physik", Regular)];
        let told = |ask: &str, day: u32, h: u32, m: u32| hours_line(ask, &all, d(day), d(17).and_time(t(h, m)));
        assert_eq!(told("any", 17, 7, 0).as_deref(), Some("Yes, Sir, today from 9:50 to 13:00."), "the first lesson is cancelled");
        assert_eq!(told("any", 19, 7, 0), None);
        // (Three double lessons are six periods; the day after begins and ends with the first two.)
        let nth = |n: u32, day: u32| period_line(n, &periods_of(&all), &all, d(day), d(17));
        assert_eq!([1, 2, 3, 6, 7].map(|n| nth(n, 17).unwrap()), ["Physics at 8:00 is cancelled, Sir.", "Physics at 8:45 is cancelled, Sir.", "Mathematics in room 204 at 9:50, Sir.", "German in room 204 at 12:15, Sir.", "There is no seventh period today, Sir."]);
        assert_eq!(nth(5, 18).as_deref(), Some("The fifth period is free tomorrow, Sir."));
        assert_eq!(nth(1, 19), None, "no school at all");
        let grid = [(0, 1, t(7, 15), t(8, 0)), (3, 1, t(8, 0), t(8, 45))];
        assert_eq!(period_line(1, &grid, &all, d(18), d(17)).as_deref(), Some("The first period is free tomorrow, Sir."), "the school's own grid leads");
        assert_eq!(told("start", 18, 20, 0).as_deref(), Some("Tomorrow at 8:00, Sir, with Physics in room 204."));
        assert_eq!(told("end", 17, 10, 0).as_deref(), Some("Today at 13:00, Sir, after German."));
        assert_eq!(told("now", 17, 10, 0).as_deref(), Some("Mathematics in room 204 until 11:20, Sir."));
        assert_eq!(told("now", 17, 11, 25).as_deref(), Some("Nothing right now, Sir. German in room 204 at 11:30."));
        assert_eq!(told("next", 17, 10, 0).as_deref(), Some("German in room 204 at 11:30, Sir."));
        assert_eq!(told("next", 17, 12, 0), None, "the calendar's turn");
        assert_eq!(told("now", 17, 14, 0).as_deref(), Some("No more lessons today, Sir."));
        assert_eq!(told("until", 17, 10, 0).as_deref(), Some("3 hours more, Sir, until 13:00."));
        assert_eq!(told("until", 17, 10, 45).as_deref(), Some("2 hours and 15 minutes more, Sir, until 13:00."));
        assert_eq!(told("until", 17, 7, 0).as_deref(), Some("Today from 9:50 to 13:00, Sir."));
        assert_eq!(told("until", 17, 13, 5).as_deref(), Some("School is over for today, Sir."));
        assert_eq!(told("break", 17, 10, 0).as_deref(), Some("In 1 hour and 20 minutes, Sir, from 11:20 to 11:30."));
        assert_eq!(told("break", 17, 11, 25).as_deref(), Some("It is break now, Sir, until 11:30."));
        assert_eq!(told("break", 17, 12, 0).as_deref(), Some("No more breaks today, Sir. School ends at 13:00."));
        assert_eq!(told("count", 17, 7, 0).as_deref(), Some("2 lessons, Sir, today from 9:50 to 13:00."));
        assert_eq!(told("gap", 17, 7, 0).as_deref(), Some("No free period today, Sir."), "ten minutes are a break");
        let holes = [lesson(18, t(8, 0), t(9, 30), "Physik", Regular), lesson(18, t(9, 50), t(11, 20), "Mathematik", Cancelled), lesson(18, t(11, 30), t(13, 0), "Deutsch", Regular), lesson(18, t(14, 0), t(15, 30), "Sport", Regular)];
        assert_eq!(hours_line("gap", &holes, d(18), d(17).and_time(t(20, 0))).as_deref(), Some("Tomorrow from 9:30 to 11:30 and from 13:00 to 14:00, Sir."));
        assert_eq!(hours_line("gap", &holes, d(18), d(18).and_time(t(12, 0))).as_deref(), Some("Today from 13:00 to 14:00, Sir."), "the first one is over");
        // (Asked for the next one, he looks through the days to come.)
        let free = |day: u32, now: (u32, u32)| free_periods(&holes, d(day), d(now.0).and_time(t(now.1, 0))).len();
        assert_eq!([free(17, (17, 8)), free(18, (17, 8)), free(18, (18, 12)), free(18, (18, 20))], [0, 2, 1, 0]);
        // WebUntis gives the subject of an exam as a code. The timetable knows its name.
        let mut exams = [Task { id: "1".into(), exam: true, date: d(20), start: None, subject: "XM1".into(), text: String::new() }];
        name_subjects(&mut exams, &[Lesson { subject: "XM1".into(), ..lesson(18, t(8, 0), t(9, 30), "Mathematik", Regular) }]);
        assert_eq!(subject(&exams[0].subject).as_deref(), Some("mathematics"));
        // A music lesson of his own stands in his calendar, not in the timetable.
        assert!(is_about("Music lesson with Max", "music") && is_about("Mathe-Nachhilfe", "mathematics") && !is_about("Dentist", "music"));
        assert_eq!(exam_days(Some("this week"), d(18)), (d(18), d(22), "this week".into()));
        assert_eq!(exam_days(Some("next week"), d(18)), (d(23), d(29), "next week".into()));
        assert_eq!(exam_days(Some("tomorrow"), d(18)), (d(19), d(19), "tomorrow".into()));
        assert_eq!(exam_days(None, d(18)), (d(18), d(18) + Days::days(21), "the next three weeks".into()));
        assert_eq!(told("who_next", 17, 10, 0).as_deref(), Some("Your timetable names no teacher, Sir. It is German in room 204 at 11:30."));
        assert_eq!(told("who_next", 17, 12, 0), None);
    }

    #[test]
    fn the_week_ahead_lists_each_day_and_says_what_matters() {
        assert_eq!(week_of(d(18), false), d(16), "a Wednesday is this week");
        assert_eq!(week_of(d(16), false), d(16), "Monday itself");
        assert_eq!(week_of(d(21), false), d(23), "Saturday looks at the next week");
        assert_eq!(week_of(d(22), true), d(23), "so does Sunday, next week or not");
        assert_eq!(week_of(d(18), true), d(23), "next week from a Wednesday");
        let at = |day: u32, p: Period| Period { date: d(day), ..p };
        let periods = [
            at(17, period(t(8, 0), "Mathematics")),
            at(17, period(t(9, 40), "Physics")),
            at(18, Period { cancelled: true, ..period(t(8, 0), "Art") }),
            at(18, Period { cancelled: true, ..period(t(8, 45), "Music") }),
            at(19, Period { cancelled: true, ..period(t(8, 0), "Art") }),
            at(19, period(t(8, 45), "English")),
        ];
        let tasks = [Task { start: Some(t(9, 40)), ..task("e", true, 17, "Physics") }, task("h", false, 19, "Mathematics"), task("done", false, 20, "English"), task("later", false, 24, "English")];
        let events = [
            (d(20).and_hms_opt(15, 30, 0).unwrap(), "Dentist".to_string(), false),
            (d(20).and_hms_opt(9, 0, 0).unwrap(), "Call".to_string(), false),
            (d(21).and_hms_opt(0, 0, 0).unwrap(), "Trip".to_string(), true),
        ];
        let (text, spoken) = week_text(d(16), false, &periods, &tasks, &["done".to_string()], &events, true);
        assert_eq!(
            text,
            "Mon 16.11.\nTue 17.11.\n    EXAM  Physics (lesson 2)\nWed 18.11.\n    no lessons\nThu 19.11.\n    DUE   Mathematics: p. 42\nFri 20.11.\n    09:00  Call\n    15:30  Dentist\nSat 21.11.\n    all day  Trip\nSun 22.11."
        );
        assert_eq!(spoken, "This week, Sir: one exam, one piece of homework due and three appointments. No lessons on Wednesday.");
        assert_eq!(text.lines().count(), 13, "seven days, one row each item; it fits the 520 px block");
        let (quiet, said) = week_text(d(23), true, &periods, &tasks, &[], &[], true);
        assert!(quiet.lines().all(|l| !l.starts_with(' ') || l.contains("DUE")), "{quiet}");
        assert_eq!(said, "Next week, Sir: one piece of homework due.");
        assert_eq!(week_text(d(30), false, &[], &[], &[], &[], true).1, "A quiet week, Sir: no exams, no homework due and no appointments.");
        // WebUntis silent: nothing is claimed of it.
        let unread = week_text(d(30), false, &[], &[], &[], &[], false).1;
        assert!(unread.starts_with("No appointments, Sir.") && unread.contains("WebUntis does not answer"), "{unread}");
    }

    #[test]
    fn tomorrow_is_one_line_with_the_pack_and_the_exam_lesson() {
        let periods = [period(t(9, 40), "Physics"), period(t(8, 0), "Mathematics"), period(t(8, 45), "Sports"), period(t(9, 40), "Physics"), Period { cancelled: true, ..period(t(11, 30), "Art") }];
        let exam = Task { start: Some(t(9, 40)), ..task("e", true, 17, "Physics") };
        let taught = [("mathematics".to_string(), "your compass".to_string())];
        assert_eq!(
            tomorrow_line(&periods, &[exam], &taught),
            "Tomorrow, Sir: Mathematics (pack your compass), Sports (pack your sports kit), Physics. Physics exam in lesson 3."
        );
        assert_eq!(tomorrow_line(&[], &[], &[]), "No lessons tomorrow, Sir.");
    }

    #[test]
    fn homework_is_ticked_off_by_subject_soonest_first() {
        let all = [task("a", false, 20, "Mathematics"), task("b", false, 18, "Mathematics"), task("c", false, 19, "Physics"), task("x", true, 18, "Physics")];
        let open = open_homework(&all, &["c".to_string()]);
        assert_eq!(open.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["b", "a"], "exams and ticked homework are out");
        assert_eq!(homework_of(&open, "mathematics").map(|t| t.id.as_str()), Some("b"), "the soonest");
        assert_eq!(homework_of(&open, "physics"), None);
    }

    #[test]
    fn study_sessions_come_before_each_exam_and_never_in_the_past() {
        let exams = [task("p", true, 20, "Physics"), task("m", true, 17, "Maths"), task("old", true, 15, "Art"), task("far", true, 30, "German")];
        let s = study_sessions(&exams, d(16));
        assert_eq!(s.iter().filter(|x| x.1 == "Maths").map(|x| (x.0, x.2)).collect::<Vec<_>>(), [(d(16), 45)], "only today is left before tomorrow's exam");
        assert_eq!(s.iter().filter(|x| x.1 == "Physics").map(|x| (x.0, x.2)).collect::<Vec<_>>(), [(d(16), 30), (d(17), 30), (d(18), 30), (d(19), 45)]);
        assert!(!s.iter().any(|x| x.1 == "Art"), "an exam in the past");
        assert!(s.iter().any(|x| x.1 == "German"), "within three weeks");
        assert!(plan_text(&s).starts_with("Mon 16.11.  Maths 45 min · Physics 30 min"), "{}", plan_text(&s));
    }

    #[test]
    fn his_points_are_heard_in_english_and_german() {
        for (said, subject, points) in [
            ("i got 13 points in physics", "physics", 13),
            ("I got 9 points in the maths test.", "mathematics", 9),
            ("ich habe 13 punkte in physik", "physics", 13),
            ("ich hab 7 punkte in der deutsch klausur", "german", 7),
            ("ich habe in mathe 11 punkte geschrieben", "mathematics", 11),
            ("i've got 15 points in english", "english", 15),
        ] {
            assert_eq!(grades_command(&said.to_lowercase()), Some(json!({"action": "add", "subject": subject, "points": points})), "{said}");
        }
        for not in ["i got 3 points in a row", "i got 20 points in physics", "i got points in physics", "ich habe 13 punkte"] {
            assert_eq!(grades_command(not), None, "{not}");
        }
        assert_eq!(grades_command("what's my average in physics"), Some(json!({"action": "show", "subject": "physics"})));
        assert_eq!(grades_command("wie ist mein schnitt"), Some(json!({"action": "show"})));
        assert_eq!(grades_command("delete my last grade"), Some(json!({"action": "delete_last"})));
    }

    #[test]
    fn the_next_test_lifts_the_average_to_the_next_whole_point() {
        assert_eq!(needed_for_next(&[12, 13]), Some(14), "12.5 → 13 needs 14");
        assert_eq!(needed_for_next(&[10]), Some(12), "10 → 11 needs 12");
        assert_eq!(needed_for_next(&[3, 3, 3]), Some(7), "3 → 4 needs 7");
        assert_eq!(needed_for_next(&[15]), None, "15 is the top");
        assert_eq!(needed_for_next(&[2]), Some(4));
        assert_eq!(needed_for_next(&[14]), None, "14 → 15 needs 16: no test can");
        assert_eq!(needed_for_next(&[]), None);
    }

    #[test]
    fn points_are_kept_averaged_and_taken_back() {
        let _one = crate::kit::test_lock();
        grades(&json!({"action": "add", "subject": "physics", "points": 12})).unwrap();
        let said = grades(&json!({"action": "add", "subject": "physics", "points": 13})).unwrap();
        assert!(said.contains("averages 12.5") && said.contains("14 next time makes it 13"), "{said}");
        grades(&json!({"action": "add", "subject": "german", "points": 9})).unwrap();
        let text = grades_text(&all_grades());
        assert!(text.contains("Physics  12.5  (2×)") && text.contains("German  9.0") && text.contains("Overall  10.8"), "{text}");
        assert!(grades(&json!({"action": "delete_last"})).unwrap().contains("9 points in german"));
        assert!(grades(&json!({"action": "show", "subject": "german"})).unwrap().contains("No points in german"));
        crate::kit::close_text(GRADES);
    }
}
