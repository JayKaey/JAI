//! Sir's files by voice (he chose them on 2026-11-22), on what is selected in the file manager in
//! front (Explorer through the shell's own windows list; Dolphin through a copy of the selection):
//! - "rename this to Exam notes" (the extension kept; "undo that" brings the old name back),
//! - "zip these files" / "unzip this" (the system's own tar: libarchive on both systems),
//! - "make this picture smaller", "convert this to JPG" (a copy beside the original),
//! - "print this", "print it twice" (the default printer),
//! - "copy the path of this", "make a new folder called Exams" ("undo that" removes it while it
//!   is empty),
//! - "open what I just downloaded" / "show my last download",
//! - "open the document I had open yesterday", "what did I work on this morning?" (Windows' list
//!   of recent files; KDE's recently-used.xbel),
//! - "free up some space": what the old temp files and the Recycle Bin hold, emptied on his yes
//!   (`hud_lines::offer`). On Linux only the Trash: the system clears /tmp itself.
//! - "find duplicate files in my Downloads" / "finde doppelte Fotos in meinen Bildern": the
//!   copies in a window of his own (`duplicates`), where he picks what goes.

use crate::kit::say;
use crate::tools::ToolContext;
use chrono::{Local, NaiveDateTime};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

/// "this", "these files", "the selected picture": what is selected in the file manager.
const THIS: &str = r"(?:(?:this|that|these|those|the|the selected|my selected)\s+(?:files?|pictures?|images?|photos?|screenshots?|folders?|documents?|pdfs?|archives?|zip\s+files?|zips?)|this|these|that|those|it|them|the\s+selection|my\s+selection)";
const DAS: &str = r"(?:(?:die|diese|das|dieses|den|diesen)\s+(?:datei|dateien|bild|bilder|foto|fotos|ordner|dokument|dokumente|archiv)|das|die|diese|dieses|es|sie)";
/// A picture by its own word ("make this smaller" is as often a window).
const PIC: &str = r"(?:this|that|these|those|the|the selected|my|the last|my last)\s+(?:pictures?|images?|photos?|screenshots?|pics?)";
const BILD: &str = r"(?:das|die|dieses|diese)\s+(?:bild|bilder|foto|fotos|screenshot)";

pub(crate) fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace("{THIS}", THIS).replace("{DAS}", DAS).replace("{PIC}", PIC).replace("{BILD}", BILD)).expect("a valid file phrase")
}

static FREE_ORDER: LazyLock<Regex> = LazyLock::new(|| re(r"^empty (?P<w>the temp files and the recycle bin|the temp files|the recycle bin|the trash) for good$"));
static FREE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:free\s+up|free|clear\s+up|make)\s+(?:some\s+|more\s+)?(?:disk\s+|drive\s+|storage\s+)?(?:space|room)(?:\s+on\s+(?:my|the)\s+(?:pc|computer|laptop|drive|disk|c\s+drive))?$|^(?P<bin>(?:empty|clear)\s+(?:my\s+|the\s+)?(?:recycle\s+bin|trash|bin))$|^(?P<temp>(?:clear|delete|clean\s+up|clean|remove|empty)\s+(?:my\s+|the\s+|all\s+(?:the\s+)?)?(?:temp|temporary)\s+files)$|^(?:mach|mache|schaff|schaffe)\s+(?:etwas\s+|mehr\s+)?(?:speicher)?platz(?:\s+frei)?(?:\s+auf\s+(?:meinem|dem)\s+(?:pc|rechner|laufwerk))?$|^(?:räum|räume|raeum)\s+(?:etwas\s+)?speicher(?:platz)?\s+frei$|^(?P<bin2>(?:leere|leer)\s+(?:den\s+|meinen\s+)?papierkorb)$|^(?P<temp2>(?:lösche|lösch|leere)\s+(?:die\s+)?(?:temp|temporären)[\s-]?dateien)$")
});
static RENAME: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^rename\s+{THIS}\s+(?:to|as|into)\s+(?P<n>.+)$|^change\s+the\s+name\s+of\s+{THIS}\s+to\s+(?P<n2>.+)$|^(?:benenne|benenn)\s+{DAS}\s+(?:um\s+)?in\s+(?P<n3>.+?)(?:\s+um)?$")
});
static COMPRESS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:compress|komprimiere|komprimier)\s+(?P<t>{THIS}|{DAS})$"));
static ZIP: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:zip|pack)\s+(?:up\s+)?{THIS}(?:\s+up)?(?:\s+(?:into|in|as)\s+(?:a\s+)?zip(?:\s+file)?)?$|^(?:make|create)\s+a\s+zip(?:\s+file)?\s+(?:of|from|with)\s+{THIS}$|^(?:zippe|zipp|pack|packe)\s+{DAS}(?:\s+(?:ein|zusammen|in\s+eine\s+zip(?:-datei)?))?$")
});
static UNZIP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:unzip|extract|unpack|decompress)\s+{THIS}(?:\s+here)?$|^(?:entpacke|entpack)\s+{DAS}(?:\s+hier)?$"));
static SHRINK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:make|get)\s+{PIC}\s+(?:smaller|lighter|tiny)$|^(?:shrink|resize|downsize|scale\s+down)\s+{PIC}(?:\s+down)?$|^(?:mach|mache)\s+{BILD}\s+kleiner$|^(?:verkleinere|verkleiner)\s+{BILD}$")
});
static CONVERT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:convert|turn|change|save|make)\s+(?:{THIS}|{PIC})\s+(?:to|into|as)\s+(?:a\s+|an\s+)?(?P<f>jpe?g|png|webp)(?:\s+(?:file|picture|image))?$|^(?:wandle|wandel|konvertiere|speichere)\s+{DAS}\s+(?:in|als|zu)\s+(?:ein\s+|eine\s+)?(?P<f2>jpe?g|png|webp)(?:\s+um)?$")
});
static PRINT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^print\s+(?:out\s+)?(?:{THIS}|{PIC})(?:\s+out)?(?:\s+(?P<n>once|twice|thrice|(?:\d+|two|three|four|five)\s+times|in\s+(?:\d+|two|three|four|five)\s+copies|(?:\d+|two|three|four|five)\s+copies))?$|^print\s+(?P<n2>\d+|two|three|four|five)\s+copies\s+of\s+{THIS}$|^(?:drucke|druck)\s+{DAS}(?:\s+(?P<n3>einmal|zweimal|dreimal|\d+\s*mal))?(?:\s+aus)?$")
});
static COPY_PATH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^copy\s+(?:the\s+|its\s+)?(?:full\s+)?(?:file\s+|folder\s+)?path(?:\s+(?:of|to|for)\s+{THIS})?$|^(?:kopiere|kopier)\s+(?:mir\s+)?(?:den\s+)?(?:datei|ordner)?pfad(?:\s+(?:davon|von\s+{DAS}))?$")
});
static NEW_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:make|create|add)\s+(?:a\s+)?new\s+folder(?:\s+here)?(?:\s+(?:called|named)\s+(?P<n>.+?))?(?:\s+here)?$|^(?:make|create)\s+a\s+folder\s+(?:here\s+)?(?:called|named)\s+(?P<n2>.+?)(?:\s+here)?$|^(?:erstelle|erstell|mach|mache|leg|lege)\s+(?:hier\s+)?(?:einen\s+)?neuen\s+ordner(?:\s+(?:namens|mit\s+dem\s+namen)\s+(?P<n3>.+?))?(?:\s+an)?$")
});
static LAST_DOWNLOAD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<v>open|show|reveal|find|where\s+is|wheres)\s+(?:me\s+)?(?:my\s+|the\s+)?(?:last|latest|newest|most\s+recent)\s+download(?:ed\s+file)?$|^(?P<v2>open|show\s+me|show)\s+what\s+i\s+(?:just\s+|last\s+)?downloaded$|^(?P<v3>öffne|zeig\s+mir|zeige\s+mir|zeig)\s+(?:meinen\s+|meine\s+|den\s+|die\s+)?(?:letzten|neuesten|letzte|neueste)\s+download$|^(?P<v4>öffne|zeig\s+mir)\s+was\s+ich\s+(?:gerade\s+|zuletzt\s+)?(?:heruntergeladen|runtergeladen)\s+habe$|^(?P<v5>open|show\s+me|show)\s+(?:the|that)\s+(?:last\s+)?(?:thing|file|(?P<kind>pdf|document|picture|photo|image|zip))\s+(?:that\s+)?i\s+(?:just\s+|last\s+)?downloaded(?:\s+(?:earlier|just\s+now|last|(?P<day>today|yesterday)))?$")
});
/// "What did I just download?": told, not opened.
static TOLD_DOWNLOAD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^what\s+(?:did|have)\s+i\s+(?:just\s+|last\s+)?download(?:ed)?(?:\s+last)?(?:\s+(?P<day>today|yesterday))?$|^what(?:s|\s+is|\s+was)\s+(?:my\s+|the\s+)(?:last|latest|newest|most\s+recent)\s+download$|^was\s+(?:habe\s+ich\s+(?:zuletzt\s+)?(?:runter|herunter)geladen|(?:war|ist)\s+mein\s+(?:letzter|neuester)\s+download)$")
});
static UNZIP_LAST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:unzip|extract|unpack|decompress)\s+(?:(?:my\s+|the\s+)?(?:last|latest|newest)\s+(?:download(?:ed)?(?:\s+(?:file|archive|zip))?|zip(?:\s+file)?|archive)|what\s+i\s+(?:just\s+|last\s+)?downloaded)$|^entpacke?\s+(?:meinen?\s+|den\s+|das\s+|die\s+)?letzten?s?\s+(?:download|archiv|zip(?:[\s-]*datei)?)$")
});
/// "What's in this folder?", "how big is this folder?", "what's the biggest file here?": the file manager in front.
static HERE: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    const FOLDER: &str = r"(?:this|the\s+open|the\s+current|dieser|diesem|der|dem)\s+(?:folder|directory|ordner)";
    let of = |superlative: &str, german: &str| {
        let at = format!(r"(?:(?:in|of|from|von)\s+{FOLDER}|(?:in\s+)?here|hier(?:\s+drin)?|(?:in|from|of)\s+(?:my\s+|the\s+)?(?P<at>downloads|documents|pictures|videos|desktop)(?:\s+folder)?)");
        re(&format!(
            r"^(?:whats|what\s+is|which\s+is|which\s+file\s+is|show\s+me|show)\s+(?:the\s+)?(?:{superlative})\s+(?:file|thing|one)\s+{at}$|^which\s+(?:file|one)\s+{}\s+is\s+(?:the\s+)?(?:{superlative})$|^(?:was|welche|welches)\s+ist\s+(?:die|das)\s+(?:{german})\s+(?:datei|ding)\s+{}$",
            at.replace("?P<at>", "?P<at2>"),
            at.replace("?P<at>", "?P<at3>")
        ))
    };
    vec![
        (re(&format!(r"^(?:whats|what\s+is|was\s+ist)\s+in\s+{FOLDER}$|^(?:how\s+many|which|what)\s+(?:files|things|items)\s+are\s+(?:there\s+)?(?:in\s+{FOLDER}|here)$|^wie\s+viele\s+dateien\s+sind\s+(?:in\s+{FOLDER}|hier)$")), "inside"),
        (re(&format!(r"^how\s+(?:big|large|full)\s+is\s+{FOLDER}$|^how\s+much\s+space\s+does\s+{FOLDER}\s+(?:take|use|need)(?:\s+up)?$|^wie\s+(?:groß|gross|voll)\s+ist\s+{FOLDER}$")), "size"),
        (of("biggest|largest", "größte"), "biggest"),
        (of("newest|latest|most\\s+recent", "neueste|neuste"), "newest"),
    ]
});
/// "How big is my downloads folder?", "how much space do my videos take?"
static FOLDER_SIZE: LazyLock<Regex> = LazyLock::new(|| {
    const AT: &str = "downloads?|documents|pictures|photos|videos|movies|music|desktop|screenshots|dokumente|bilder|fotos|musik|filme";
    re(&format!(
        r"^how\s+(?:big|large|full)\s+(?:is|are)\s+(?:my\s+|the\s+)?(?P<a>{AT})(?:\s+folder)?$|^how\s+much\s+(?:disk\s+)?(?:space|room|storage)\s+(?:do|does|are|is)\s+(?:my\s+|the\s+)?(?P<b>{AT})(?:\s+folder)?\s+(?:take|taking|use|using|need)(?:\s+up)?$|^wie\s+(?:groß|voll)\s+(?:ist|sind)\s+(?:mein|meine|der|die)\s+(?P<c>{AT})(?:[\s-]*ordner)?$|^wie\s+viel\s+(?:platz|speicher)\s+(?:brauchen|braucht|belegen|belegt)\s+(?:mein|meine|der|die)\s+(?P<d>{AT})(?:[\s-]*ordner)?$"
    ))
});
/// "What are my biggest files?", "which files take up the most space?", "zeig mir die größten Dateien im Downloads-Ordner".
/// "Delete everything in my downloads folder", "leere meinen Downloadordner".
static EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:delete|remove|trash|throw away|get rid of) (?:everything|all(?: the)?(?: files| things| stuff)?|all of it) (?:in|from|inside|out of) (?:my |the )?downloads?(?: folder)?$|^(?:empty|clear|clean|clear out|clean out|wipe) (?:out )?(?:my |the )?downloads?(?: folder)$|^(?:lösche?|entferne?) alles (?:in|aus) (?:meinem |den |dem )?downloads?(?: ?ordner)?$|^(?:leere?|räume?) (?:meinen |den )?downloads?(?: ?ordner)(?: auf| aus)?$")
});
static HEAVIEST: LazyLock<Regex> = LazyLock::new(|| {
    const IN: &str = r"(?: (?:in|on|of|inside|auf|im|in den) (?:my |the |meinen |meinem |den |dem )?(?:(?P<at>downloads?|documents|pictures|photos|videos|movies|music|desktop|dokumenten?|bildern?|fotos|musik|filmen?|schreibtisch)(?: folder|ordner)?|pc|computer|disk|drive|rechner))?";
    re(&format!(concat!(
        r"^(?:(?:what|which) are |whats |what is |show me |list |find |was sind |zeige?(?: mir)? )?(?:the |my |die |meine )?(?:\w+ )?(?:biggest|largest|heaviest|größten?) (?:files?|dateien|datei){IN}$",
        r"|^(?:which|what|welche) (?:files|dateien) (?:are|take(?: up)?|sind|brauchen) (?:the |die |am )?(?:biggest|largest|most (?:space|room)|größten|meisten platz){TWO}$",
    ), IN = IN, TWO = IN.replace("<at>", "<b>")))
});
/// "Zip my school folder", "zip the folder school": the folder's name.
static ZIP_NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:zip|compress|pack)(?: up)? (?:(?:my |the )folder (?P<a>[\w .-]{2,40})|(?:my |the )?(?P<b>[\w .-]{2,40}?) folder)$|^(?:zippe?|packe?|komprimiere?) (?:den |meinen )?(?:ordner (?P<c>[\w .-]{2,40})|(?P<d>[\w .-]{2,40}?)[ -]?ordner)$"));
/// "Rename the last screenshot to map".
static RENAME_SHOT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:rename|call|name) (?:my |the )?(?:last|latest|newest) screenshot (?:(?:to|as|into) )?(?P<a>.+)$|^(?:be)?nenne? (?:den |meinen )(?:letzten|neuesten) screenshot (?:um )?(?:in )?(?P<b>.+?)(?: um)?$"));

/// "What's the largest folder in my downloads?", "which folder in my documents is the biggest?"
static LARGEST: LazyLock<Regex> = LazyLock::new(|| {
    const IN: &str = r"(?:in|on|of|inside|auf|unter) (?:my |the |meinen |meinem |den |dem )?(?P<at>downloads?|documents|pictures|photos|videos|movies|music|desktop|home|dokumenten?|bildern?|fotos|musik|filmen?|schreibtisch)(?: folder|ordner)?";
    re(&format!(concat!(
        r"^(?:whats|what is|which is|show me|find|was ist|welcher ist|welches ist) (?:the |my |der |mein )?(?:largest|biggest|größte) (?:sub ?)?(?:folder|ordner) {IN}$",
        r"|^(?:which|what|welcher) (?:folder|ordner) {TWO} (?:is|takes(?: up)?|ist) (?:the |der |am )?(?:largest|biggest|most (?:space|room)|größten?)$",
        r"|^(?:which|what) folder (?:is|takes(?: up)?) the (?:largest|biggest|most (?:space|room)) {THREE}$",
    ), IN = IN, TWO = IN.replace("<at>", "<b>"), THREE = IN.replace("<at>", "<c>")))
});
static SCREENSHOTS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:open|show|show\s+me|zeig|zeige|zeig\s+mir|zeige\s+mir|öffne)\s+(?:all\s+(?:of\s+)?)?(?:my\s+|the\s+|meine\s+|die\s+|alle\s+)*screenshots?(?:\s+folder|[\s-]*ordner)?$")
});
static TRASH_SCREENSHOT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:delete|remove|trash|bin|throw\s+away)\s+(?:my\s+|the\s+|that\s+)?(?:last|latest|newest|most\s+recent)\s+screenshot$|^(?:delete|remove|trash)\s+that\s+screenshot$|^lösche?\s+(?:den|meinen)\s+letzten\s+screenshot$")
});
static DUPLICATES: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:find|show|show\s+me|look\s+for|search\s+for|check\s+for|are\s+there|are\s+there\s+any|do\s+i\s+have|do\s+i\s+have\s+any)\s+(?:the\s+|any\s+|all\s+(?:the\s+)?|my\s+)?(?:duplicate|duplicated|double|doubled)\s+(?P<k>files|photos|pictures|images)(?:\s+(?:in|on)\s+(?P<f>.+))?$|^(?:find|look\s+for|search\s+for|check\s+for)\s+(?:the\s+|any\s+)?duplicates(?:\s+(?:in|on)\s+(?P<f2>.+))?$|^(?:finde|find|such|suche|zeig|zeige)\s+(?:mir\s+)?(?:die\s+)?(?:doppelte|doppelten)\s+(?P<k2>dateien|fotos|bilder)(?:\s+(?:in|auf)\s+(?P<f3>.+))?$|^(?:finde|such|suche)\s+(?:nach\s+)?(?:duplikate|duplikaten)(?:\s+(?:in|auf)\s+(?P<f4>.+))?$|^(?:gibt\s+es|hab\s+ich|habe\s+ich)\s+(?:doppelte\s+(?P<k3>dateien|fotos|bilder)|duplikate)(?:\s+(?:in|auf)\s+(?P<f5>.+))?$")
});
static RECENT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<open>open|reopen)\s+(?:the\s+)?(?P<k>document|file|pdf|presentation|spreadsheet|picture|photo)\s+i\s+(?:had\s+open|opened|was\s+working\s+on|worked\s+on|was\s+using|used)(?:\s+(?P<w>.+))?$|^(?P<open2>open|reopen)\s+(?:my\s+|the\s+)?(?:last|latest|most\s+recent)\s+(?P<k2>document|file|pdf|presentation|spreadsheet)$|^what\s+(?:did\s+i\s+work\s+on|(?:files|documents)\s+did\s+i\s+(?:open|have\s+open|use|work\s+on|edit))(?:\s+(?P<w2>.+))?$|^what\s+was\s+i\s+working\s+on\s+(?P<w3>.+)$|^(?:show|list)\s+(?:me\s+)?(?:my\s+)?recent\s+(?:files|documents)(?:\s+(?P<w4>.+))?$|^woran\s+habe?\s+ich\s+(?P<w5>.+?)\s+gearbeitet$|^(?P<open3>öffne)\s+(?:das\s+dokument|die\s+datei)\s+(?:das|die)\s+ich\s+(?P<w6>.+?)\s+offen\s+hatte$|^zeig(?:e)?\s+(?:mir\s+)?(?:meine\s+)?(?:zuletzt\s+geöffneten|letzten)\s+(?:dateien|dokumente)$")
});

/// When he means, in his words: "" is the last seven days.
fn when_of(words: &str) -> Option<&'static str> {
    Some(match words.trim() {
        "" => "",
        "today" | "heute" => "today",
        "this morning" | "in the morning" | "heute morgen" | "heute früh" | "heute vormittag" => "morning",
        "this afternoon" | "heute nachmittag" => "afternoon",
        "this evening" | "tonight" | "heute abend" => "evening",
        "yesterday" | "gestern" => "yesterday",
        "this week" | "last week" | "lately" | "recently" | "diese woche" | "letzte woche" => "week",
        _ => return None,
    })
}

pub(crate) fn copies(word: &str) -> u64 {
    let word = word.trim().trim_start_matches("in ").trim_end_matches(" copies").trim_end_matches(" times").trim_end_matches("mal").trim();
    match word {
        "twice" => 2,
        "thrice" => 3,
        other => crate::reminders::number(other).map_or(1, |n| n as u64),
    }
    .clamp(1, 10)
}

/// An order about his files: the tool's arguments. `original`: what he said, for the names he
/// gives (their capitals).
pub fn command(s: &str, original: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    let pick = |c: &regex::Captures, names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string());
    let named = |c: &regex::Captures, names: &[&str]| pick(c, names).map(|n| crate::ways::as_said(original, &n));
    if let Some(c) = FREE_ORDER.captures(s) {
        let what = match &c["w"] {
            "the temp files" => "temp",
            "the recycle bin" | "the trash" => "bin",
            _ => "both",
        };
        return Some(json!({"action": "free_space", "what": what, "confirmed": true}));
    }
    // (Bare "mach Platz" is "make way": the core steps aside.)
    if let Some(c) = FREE.captures(s).filter(|_| !matches!(s, "mach platz" | "mache platz" | "schaff platz" | "schaffe platz")) {
        let what = if c.name("bin").or(c.name("bin2")).is_some() { "bin" } else if c.name("temp").or(c.name("temp2")).is_some() { "temp" } else { "both" };
        return Some(json!({"action": "free_space", "what": what}));
    }
    // ("Rename it to map and open it": two orders.)
    static THEN: LazyLock<Regex> = LazyLock::new(|| re(r" (?:and|und|then|dann) (?:then |dann )?(?:open|send|show|copy|delete|move|print|zip|play|put|share|close|öffne|schicke?|zeige?|kopiere?|lösche?|drucke?|schließe?) "));
    if let Some(c) = RENAME_SHOT.captures(s).filter(|_| !THEN.is_match(s)) {
        return Some(json!({"action": "rename", "name": named(&c, &["a", "b"])?, "shot": "last"}));
    }
    if EMPTY.is_match(s) {
        return Some(json!({"action": "empty_downloads"}));
    }
    if let Some(c) = HEAVIEST.captures(s) {
        return Some(json!({"action": "largest_files", "folder": pick(&c, &["at", "b"])}));
    }
    if let Some(c) = RENAME.captures(s).filter(|_| !THEN.is_match(s)) {
        return Some(json!({"action": "rename", "name": named(&c, &["n", "n2", "n3"])?}));
    }
    if let Some(args) = s.contains("pdf").then(|| crate::pdf_kit::command(s, original)).flatten() {
        return Some(args);
    }
    if let Some(args) = crate::cut_out::command(s).or_else(|| crate::picture_edit::command(s)) {
        return Some(args);
    }
    // (A screenshot he names is his newest, unless he selected one.)
    let of_a_shot = |mut args: Value| {
        if let Some(shot) = shot_named(s) {
            args["shot"] = json!(shot);
        }
        Some(args)
    };
    if let Some(c) = COMPRESS.captures(s) {
        let pictures = ["pictur", "imag", "photo", "screenshot", "bild", "foto"].iter().any(|w| c["t"].contains(w));
        return if pictures { of_a_shot(json!({"action": "shrink"})) } else { Some(json!({"action": "zip"})) };
    }
    if ZIP.is_match(s) {
        return Some(json!({"action": "zip"}));
    }
    if let Some(folder) = ZIP_NAMED.captures(s).and_then(|c| named(&c, &["a", "b", "c", "d"])).filter(|folder| !matches!(folder.to_lowercase().as_str(), "this" | "that" | "selected" | "whole")) {
        return Some(json!({"action": "zip", "folder": folder}));
    }
    if UNZIP.is_match(s) {
        return Some(json!({"action": "unzip"}));
    }
    if SHRINK.is_match(s) {
        return of_a_shot(json!({"action": "shrink"}));
    }
    if let Some(c) = CONVERT.captures(s) {
        let to = pick(&c, &["f", "f2"])?.replace("jpeg", "jpg");
        return of_a_shot(json!({"action": "convert", "to": to}));
    }
    if let Some(c) = PRINT.captures(s) {
        return of_a_shot(json!({"action": "print", "copies": pick(&c, &["n", "n2", "n3"]).map_or(1, |n| copies(&n))}));
    }
    if COPY_PATH.is_match(s) {
        return Some(json!({"action": "copy_path"}));
    }
    // "… called school on the desktop", "a new folder in my documents called games".
    static PLACE_LAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<rest>.+?)\s+(?:on|in|auf|im)\s+(?:my\s+|the\s+|dem\s+|meinem\s+)?(?P<at>desktop|downloads|documents|pictures|music|videos|schreibtisch|dokumente)(?:\s+folder)?$"));
    static PLACE_FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:make|create|add)\s+(?:a\s+)?(?:new\s+)?|(?:a\s+)?new\s+)folder\s+(?:on|in)\s+(?:my\s+|the\s+)?(?P<at>desktop|downloads|documents|pictures|music|videos)(?:\s+folder)?(?:\s+(?:called|named)\s+(?P<n>.+))?$"));
    if let Some(c) = PLACE_FIRST.captures(s) {
        return Some(json!({"action": "new_folder", "name": named(&c, &["n"]).unwrap_or_default(), "at": &c["at"]}));
    }
    if let Some((c, folder)) = PLACE_LAST.captures(s).and_then(|c| NEW_FOLDER.captures(c.name("rest")?.as_str()).map(|folder| (c, folder))) {
        return Some(json!({"action": "new_folder", "name": named(&folder, &["n", "n2", "n3"]).unwrap_or_default(), "at": &c["at"]}));
    }
    if let Some(c) = NEW_FOLDER.captures(s) {
        return Some(json!({"action": "new_folder", "name": named(&c, &["n", "n2", "n3"]).unwrap_or_default()}));
    }
    // ("Open the newest file in my documents", "show me the latest picture in my downloads".)
    static NEWEST: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?P<v>open|show(?: me)?|öffne|zeige?(?: mir)?) (?:(?:the|my|die|das|den) )?(?:newest|latest|last|most recent|neueste|neuste|letzte)[ns]? (?:file|datei|(?P<kind>pdf|document|picture|photo|image|zip|dokument|bild|foto)) (?:in|from|on|aus|in|auf|von) (?:(?:my|the|meinem|meinen|dem|den) )?(?P<at>downloads?|documents?|desktop|pictures|videos|music|dokumenten?|bildern?|schreibtisch|musik)(?: folder|ordner)?$")
    });
    // ("Show me the newest file in Downloads" is told, `folder_here`.)
    if let Some(c) = NEWEST.captures(s).filter(|c| c.name("kind").is_some() || ["open", "öffne"].iter().any(|open| c["v"].starts_with(open))) {
        let kind = match c.name("kind").map(|kind| kind.as_str()) {
            Some("dokument") => "document",
            Some("bild" | "foto") => "picture",
            kind => kind.unwrap_or(""),
        };
        let open = c["v"].starts_with("open") || c["v"].starts_with("öffne") || matches!(kind, "picture" | "photo" | "image");
        return Some(json!({"action": "last_download", "reveal": !open, "kind": kind, "at": his_folder(&c["at"])}));
    }
    if let Some(c) = LAST_DOWNLOAD.captures(s) {
        let verb = pick(&c, &["v", "v2", "v3", "v4", "v5"])?;
        let mut args = json!({"action": "last_download", "reveal": !matches!(verb.as_str(), "open" | "öffne")});
        if let Some(day) = c.name("day") {
            args["when"] = json!(day.as_str());
        }
        if let Some(kind) = c.name("kind") {
            args["kind"] = json!(kind.as_str());
        }
        return Some(args);
    }
    if let Some(c) = TOLD_DOWNLOAD.captures(s) {
        let mut args = json!({"action": "last_download", "tell": true});
        if let Some(day) = c.name("day") {
            args["when"] = json!(day.as_str());
        }
        return Some(args);
    }
    if UNZIP_LAST.is_match(s) {
        return Some(json!({"action": "unzip", "last": true}));
    }
    if let Some((c, ask)) = HERE.iter().find_map(|(said, ask)| Some((said.captures(s)?, *ask))) {
        return Some(json!({"action": "folder_here", "ask": ask, "folder": pick(&c, &["at", "at2", "at3"])}));
    }
    if let Some(c) = LARGEST.captures(s) {
        return Some(json!({"action": "largest_folder", "folder": pick(&c, &["at", "b", "c"])?}));
    }
    if let Some(c) = FOLDER_SIZE.captures(s) {
        return Some(json!({"action": "folder_size", "folder": pick(&c, &["a", "b", "c", "d"])?}));
    }
    // ("Show me the last screenshot" is a picture, `image_viewer`; the one screenshot is that too.)
    if s.contains("screenshots") && SCREENSHOTS.is_match(s) {
        return Some(json!({"action": "screenshots"}));
    }
    if TRASH_SCREENSHOT.is_match(s) {
        return Some(json!({"action": "trash_screenshot"}));
    }
    if let Some(c) = DUPLICATES.captures(s) {
        let photos = pick(&c, &["k", "k2", "k3"]).is_some_and(|k| !matches!(k.as_str(), "files" | "dateien"));
        return Some(json!({"action": "duplicates", "folder": named(&c, &["f", "f2", "f3", "f4", "f5"]).unwrap_or_default(), "photos": photos}));
    }
    let c = RECENT.captures(s)?;
    let when = when_of(&pick(&c, &["w", "w2", "w3", "w4", "w5", "w6"]).unwrap_or_default())?;
    let open = c.name("open").or(c.name("open2")).or(c.name("open3")).is_some();
    let kind_word = pick(&c, &["k", "k2"]);
    let kind = match kind_word.as_deref() {
        Some("document") | None if c.name("open3").is_some() => "document",
        Some("file") | None => "",
        Some(kind) => kind,
    };
    Some(json!({"action": "recent", "when": when, "open": open, "kind": kind}))
}

/// "Play the video holiday on my second screen", "play the newest video in my downloads", "play holiday.mp4": a video of
/// his own. (What a video is to be about is YouTube's, a clip of a game the replay's.)
pub fn video_command(s: &str) -> Option<Value> {
    static VIDEO: LazyLock<Regex> = LazyLock::new(|| {
        const SCREEN: &str = r"(?: (?P<m>(?:on|auf) (?:(?:my|the|meinem|dem) )?(?:\w+ )?(?:screen|monitor|display|tv|bildschirm|fernseher)(?: \w+)?))?";
        const PLAY: &str = "(?:play|watch|start|open|spiele?|öffne)(?: me| us| mir)?";
        re(&format!(
            concat!(
                r"^{PLAY} (?:(?:the|my|das|mein) )?(?:last|latest|newest|most recent|letzte|neueste|neuste)[ns]? (?:video|movie|film)(?: file)?(?: (?:in|from|on|aus|im) (?:(?:my|the|meinem|meinen|den) )?(?P<at>downloads?|videos|movies|pictures|desktop|documents)(?: folder)?)?{M}(?: ab)?$",
                r"|^{PLAY} (?:(?:the|my|das|den|mein|meinen) )?(?:video|movie|film)(?: file)? (?:(?:called|named|namens) )?(?P<name>.+?){SCREEN}(?: ab)?$",
                r"|^{PLAY} (?:(?:the|my) )?(?:file )?(?P<file>[\w .-]+\.(?:mp4|mkv|webm|mov|avi|m4v)){F}(?: ab)?$",
            ),
            PLAY = PLAY,
            SCREEN = SCREEN,
            M = SCREEN.replace("<m>", "<m2>"),
            F = SCREEN.replace("<m>", "<m3>"),
        ))
    });
    // ("Play the video again", "… at double speed", "… about trains", "open the video player", "play the movie theme".)
    static NOT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:ab|an|aus|weiter|nochmal|noch einmal|wieder|bitte|clips?|downloader|converter|trimmer|cutter|maker|studio|mode|player|editor|editing|settings|folder|library|call|chat|games?|recording|recorder|memo|wall|card|app|tabs?|again|back|at|from|in|on|of|about|by|with|for|to|until|till|now|faster|slower|louder|please|and|then|it|that|this|i|we|you|number|\d+|von|über|mit|im|in|auf|nochmal|noch|weiter)\b",
            r"|\b(?:youtube|netflix|twitch|disney|prime|soundtrack|theme|music|song|and|und|then|tab)\b",
        ))
    });
    // ("Let's watch a movie": which one he asks.)
    static A_FILM: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:lets|let us|i want to|i wanna|id like to|can we) )?(?:play|watch|put on|start|see)(?: me| us)? (?:a|some|another) (?:movies?|films?)(?: (?:now|tonight|together))?(?P<on> on (?:my|the) .*(?:screen|monitor|tv)(?: \d)?)?$|^(?:spiele?|starte?|schauen? wir|ich (?:möchte|will)) (?:einen|irgendeinen) film(?: (?:schauen|sehen|gucken|an|ab))?$|^(?:(?:its|it is|start|turn on|begin|activate) )?(?:the )?(?:movie|film) (?:night|mode|time)$|^(?:film|kino)abend$")
    });
    let s = s.trim_end_matches(['?', '.', '!']);
    if let Some(c) = A_FILM.captures(s) {
        return Some(json!({"action": "play_video", "ask": c.name("on").map_or("", |on| on.as_str())}));
    }
    let c = VIDEO.captures(s)?;
    let mut args = json!({"action": "play_video"});
    match c.name("name").or(c.name("file")) {
        Some(name) if NOT.is_match(name.as_str()) => return None,
        Some(name) => args["name"] = json!(name.as_str()),
        None => args["folder"] = json!(his_folder(c.name("at").map_or("videos", |at| at.as_str()))),
    }
    if let Some(screen) = c.name("m").or(c.name("m2")).or(c.name("m3")) {
        let screen = screen.as_str();
        args["monitor"] = crate::intents::monitor_value(screen).or_else(|| crate::intents::monitor_value(screen.split_once(' ')?.1)).unwrap_or(json!("other"));
    }
    Some(args)
}

/// Whether the call only reads (a question may ask for it).
pub fn only_looks(args: &Value) -> bool {
    match args["action"].as_str().unwrap_or("") {
        "recent" => !args["open"].as_bool().unwrap_or(false),
        "last_download" => args["tell"] == true,
        "free_space" => !args["confirmed"].as_bool().unwrap_or(false),
        // (Nothing goes without his click in the window.)
        "duplicates" | "folder_size" | "largest_folder" | "largest_files" | "folder_here" => true,
        "pdf" => args["do"] == "count",
        "describe_picture" => true,
        "read_picture" => args["copy"] != true,
        // (Without `confirmed` he only asks.)
        "trash_screenshot" | "empty_downloads" => args["confirmed"] != true,
        _ => false,
    }
}

/// A test, a scripted session or a dry run touches none of his files.
pub(crate) fn tied() -> bool {
    crate::platform::hands_off() || crate::live_self_tester::dry()
}

pub(crate) fn not_in_a_test(what: &str) -> String {
    say(format!("{what} (not from a test)."), "Done, Sir.")
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "free_space" => free_space(args).await,
        "recent" => recent(args).await,
        "last_download" if args["tell"] == true => {
            let (at, path) = newest_download(args["when"].as_str(), "")?;
            let ago = crate::earth::spoken_ago((Local::now() - chrono::DateTime::<Local>::from(at)).num_seconds());
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: "file_helper".into(), args: json!({"action": "last_download", "reveal": false, "when": args["when"]}), terminate: None });
            let name = name_of(&path);
            Ok(say(format!("{name}, {ago}\nShall I open it, Sir?"), format!("{name}, {ago}, Sir. Shall I open it?")))
        }
        "last_download" => last_download(args).await,
        "play_video" => play_video(ctx, args).await,
        "move_back" => move_back(args),
        "remove_folder" => remove_folder(args),
        "new_folder" => new_folder(ctx, args["name"].as_str().unwrap_or(""), args["at"].as_str()).await,
        "copy_path" => copy_path(ctx).await,
        "rename" => rename(ctx, args["name"].as_str().unwrap_or(""), args["shot"] == "last").await,
        "zip" => zip(ctx, args["folder"].as_str()).await,
        "unzip" => unzip(ctx, args["last"] == true).await,
        "folder_size" => folder_size(args["folder"].as_str().unwrap_or("")).await,
        "largest_folder" => largest_folder(args["folder"].as_str().unwrap_or("")).await,
        "largest_files" => largest_files(args["folder"].as_str()).await,
        // ("Zip my school folder and open it", `compound_planner`.)
        "open_named" => {
            // (Without a file the order before it failed, and has said so.)
            let Some(file) = ctx.focus.file_just_made() else { return Ok(say("Nothing to open.", "")) };
            if tied() {
                return Ok(not_in_a_test(&format!("Would open {}", name_of(&file))));
            }
            crate::file_ops::open_path(&file).await?;
            Ok(say(format!("Opened {}.", name_of(&file)), format!("Opening {}, Sir.", name_of(&file))))
        }
        "folder_here" => folder_here(ctx, args).await,
        "screenshots" => {
            let last = tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot of yours, Sir.")?;
            let folder = last.parent().map(Path::to_path_buf).ok_or("I found no screenshot of yours, Sir.")?;
            if !tied() {
                crate::file_ops::open_with(&folder, None).await?;
            }
            Ok(say(format!("Your screenshots: {}", folder.display()), "Your screenshots, Sir."))
        }
        "trash_screenshot" => trash_screenshot(ctx, args).await,
        "empty_downloads" => {
            let folder = crate::disk_map::resolve(Some("downloads"))?;
            empty_downloads(ctx, args, &folder)
        }
        "shrink" => pictures(ctx, None, args["shot"].as_str()).await,
        "convert" => pictures(ctx, args["to"].as_str(), args["shot"].as_str()).await,
        "cut_out" => crate::cut_out::run(ctx, args).await,
        "edit_picture" => crate::picture_edit::run(ctx, args).await,
        "read_picture" | "describe_picture" => crate::picture_edit::look(ctx, args).await,
        "print" => print(ctx, args["copies"].as_u64().unwrap_or(1).clamp(1, 10), args["shot"].as_str()).await,
        "duplicates" => duplicates(args).await,
        "pdf" => crate::pdf_kit::run(ctx, args).await,
        other => Err(format!("The file helper has no action '{other}'.")),
    }
}

/// "Find duplicate files in my Downloads" (photos: in his Pictures): the window opens at once and
/// fills once the files are compared; what was found is said then.
async fn duplicates(args: &Value) -> Result<String, String> {
    let photos = args["photos"].as_bool().unwrap_or(false);
    let folder = args["folder"].as_str().filter(|f| !f.trim().is_empty()).unwrap_or(if photos { "pictures" } else { "downloads" });
    let root = crate::disk_map::resolve(Some(folder))?;
    if tied() {
        return Ok(not_in_a_test(&format!("Duplicates in {} would be looked for", root.display())));
    }
    crate::duplicates::open(root.clone());
    crate::gui::show();
    let mut scan = tokio::task::spawn_blocking({
        let root = root.clone();
        move || crate::duplicates::scan(&root, photos)
    });
    if let Ok(groups) = tokio::time::timeout(Duration::from_secs(4), &mut scan).await {
        let (shown, spoken) = crate::duplicates::found(&root, groups.map_err(|e| e.to_string())?);
        return Ok(say(shown, spoken));
    }
    let shown = format!("Comparing the files in {}: the window fills once that is done.", root.display());
    tokio::spawn(async move {
        if let Ok(groups) = scan.await {
            crate::announcements::say(crate::duplicates::found(&root, groups).1);
        }
    });
    Ok(say(shown, "I'm comparing them, Sir. The window fills as soon as I'm through."))
}

pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------- the selection ----

const NOTHING_IN_FRONT: &str = if cfg!(windows) { "I see no Explorer window, Sir: open the folder first." } else { "I can't tell which folder you mean, Sir: select something in it first." };

/// The folder of the file manager in front and what is selected there.
pub(crate) async fn selection(ctx: &ToolContext) -> Result<(PathBuf, Vec<PathBuf>), String> {
    #[cfg(windows)]
    let found = {
        let _ = ctx;
        tokio::task::spawn_blocking(explorer_selection).await.map_err(|e| e.to_string())?
    };
    #[cfg(not(windows))]
    let found = match manager_selection(ctx).await? {
        // (With nothing selected it is the folder itself: "what's in this folder?", "make a new folder here".)
        None => {
            let title = ctx.focus.foreground().map(|window| window.title).unwrap_or_default();
            tokio::task::spawn_blocking(move || dolphins_folder(&title)).await.ok().flatten().map(|folder| (folder, Vec::new()))
        }
        found => found,
    };
    found.ok_or_else(|| NOTHING_IN_FRONT.to_string())
}

pub(crate) async fn selected(ctx: &ToolContext, what: &str) -> Result<(PathBuf, Vec<PathBuf>), String> {
    // (With no window of his in front there is none to ask.)
    let (folder, items) = selection(ctx).await.map_err(|e| if e.contains("to press that in") { "Nothing is selected, Sir.".to_string() } else { e })?;
    if items.is_empty() {
        return Err(format!("Select {what} first, Sir."));
    }
    Ok((folder, items))
}

/// The Explorer window highest in the z-order: its folder (the tab in front) and its selection.
#[cfg(windows)]
fn explorer_selection() -> Option<(PathBuf, Vec<PathBuf>)> {
    use windows::core::{Interface, VARIANT};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IFolderView, IShellBrowser, IShellItemArray, IShellWindows, IWebBrowser2, ShellWindows, SID_STopLevelBrowser, SIGDN_FILESYSPATH, SVGIO_SELECTION};
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let order: Vec<isize> = crate::win32::app_windows().into_iter().filter(|w| w.class == "CabinetWClass").map(|w| w.hwnd).collect();
    if order.is_empty() {
        return None;
    }
    // SAFETY: COM is set up on this blocking thread for the calls below and taken down after;
    // every interface is owned, and each name the shell allocates is copied, then freed with
    // CoTaskMemFree as the API requires.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let found = (|| {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let mut best: Option<(usize, PathBuf, Vec<PathBuf>)> = None;
            for i in 0..windows.Count().ok()? {
                let Ok(browser) = windows.Item(&VARIANT::from(i)).and_then(|d| d.cast::<IWebBrowser2>()) else { continue };
                let Some(rank) = browser.HWND().ok().and_then(|h| order.iter().position(|w| *w == h.0)) else { continue };
                if best.as_ref().is_some_and(|(r, ..)| *r <= rank) {
                    continue;
                }
                let Ok(view) = browser.cast::<IServiceProvider>().and_then(|s| s.QueryService::<IShellBrowser>(&SID_STopLevelBrowser)).and_then(|b| b.QueryActiveShellView()) else { continue };
                // (A window of several tabs lists each: the tab in front is the one whose view shows.)
                if !view.GetWindow().is_ok_and(|h| IsWindowVisible(h).as_bool()) {
                    continue;
                }
                let Some(folder) = browser.LocationURL().ok().and_then(|u| path_of_url(&u.to_string())) else { continue };
                let items = view
                    .cast::<IFolderView>()
                    .and_then(|v| v.Items::<IShellItemArray>(SVGIO_SELECTION))
                    .map(|array| {
                        (0..array.GetCount().unwrap_or(0))
                            .filter_map(|n| {
                                let name = array.GetItemAt(n).and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).ok()?;
                                let path = name.to_string().ok();
                                CoTaskMemFree(Some(name.0 as *const _));
                                path.map(PathBuf::from)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                best = Some((rank, folder, items));
            }
            best.map(|(_, folder, items)| (folder, items))
        })();
        if init {
            CoUninitialize();
        }
        found
    }
}

/// Dolphin keeps its selection to itself: it is copied (his clipboard put back after) and read
/// as the list of files it is. Its folder is the first item's.
#[cfg(not(windows))]
async fn manager_selection(ctx: &ToolContext) -> Result<Option<(PathBuf, Vec<PathBuf>)>, String> {
    let files = || crate::shell::run_helper(Path::new("wl-paste"), ["--no-newline", "--type", "text/uri-list"], None, &[], Duration::from_secs(3));
    let (text, copied) = (crate::clipboard::read().await.unwrap_or_default(), files().await.map(|o| o.stdout).unwrap_or_default());
    // (Where nothing is selected Dolphin copies nothing, and the files he had copied earlier were
    // taken for the selection: "rename this" renamed one of them. A picture stays where it is.)
    if !copied.is_empty() {
        let _ = crate::clipboard::write(" ").await;
    }
    let asked = crate::kit_typing::copy_in_his_app(ctx).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let out = files().await.map_err(|e| format!("wl-paste (wl-clipboard) did not answer: {e}"));
    if !copied.is_empty() {
        let quiet = std::process::Stdio::null;
        let list = String::from_utf8_lossy(&copied).into_owned();
        let _ = tokio::process::Command::new("wl-copy").args(["--type", "text/uri-list", &list]).stdin(quiet()).stdout(quiet()).stderr(quiet()).status().await;
    } else if !text.is_empty() {
        let _ = crate::clipboard::write(&text).await;
    }
    asked?;
    let out = out?;
    let items: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.starts_with('#')).filter_map(path_of_url).collect();
    Ok(items.first().and_then(|p| p.parent()).map(|folder| (folder.to_path_buf(), items.clone())))
}

/// The folder a Dolphin window's title names: a whole path, or the name alone.
#[cfg(not(windows))]
fn folder_in_title(title: &str) -> Option<&str> {
    Some(title.trim().strip_suffix("Dolphin")?.trim_end().trim_end_matches(['—', '–', '-']).trim()).filter(|name| !name.is_empty())
}

/// The folder Dolphin shows in front. Its title names it; which of the folders of that name it is, Dolphin says.
#[cfg(not(windows))]
fn dolphins_folder(title: &str) -> Option<PathBuf> {
    let name = folder_in_title(title)?;
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|path| path.is_dir());
    }
    const BUS: &str = "org.freedesktop.DBus";
    let names: Vec<String> = crate::kde::call(BUS, "/org/freedesktop/DBus", BUS, "ListNames", &()).ok()?;
    let dolphins: Vec<String> = names.into_iter().filter(|name| name.starts_with("org.kde.dolphin-")).collect();
    let open = |path: &PathBuf| {
        let Ok(url) = reqwest::Url::from_directory_path(path) else { return false };
        let url = url.as_str().trim_end_matches('/');
        // (Each window of a Dolphin has its number.)
        dolphins.iter().any(|dolphin| (1..=8).any(|n| crate::kde::call::<_, bool>(dolphin, &format!("/dolphin/Dolphin_{n}"), "org.kde.dolphin.MainWindow", "isUrlOpen", &(url,)) == Ok(true)))
    };
    let home = crate::apps::home_dir()?;
    let until = std::time::Instant::now() + Duration::from_secs(3);
    let hidden = |entry: &walkdir::DirEntry| entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.');
    let folders = [(home.clone(), 6), (PathBuf::from("/run/media"), 7)].into_iter().flat_map(|(root, deep)| {
        walkdir::WalkDir::new(root).min_depth(1).max_depth(deep).into_iter().filter_entry(move |entry| entry.file_type().is_dir() && !hidden(entry)).flatten()
    });
    let named = folders.take_while(|_| std::time::Instant::now() < until).filter(|entry| entry.file_name() == name).map(walkdir::DirEntry::into_path);
    // (His own folder is called "Home" there.)
    named.chain([home.clone()]).find(open)
}

/// A `file://` address as the path it names (Explorer's folders, Dolphin's selection, KDE's
/// recent files).
fn path_of_url(url: &str) -> Option<PathBuf> {
    let rest = url.trim().strip_prefix("file://")?;
    let decoded = urlencoding::decode(rest).ok()?.into_owned();
    #[cfg(windows)]
    let decoded = match decoded.strip_prefix('/') {
        Some(local) => local.replace('/', "\\"),
        None => format!("\\\\{}", decoded.replace('/', "\\")),
    };
    (!decoded.is_empty()).then(|| PathBuf::from(decoded))
}

/// `path`, or "name (2).ext", "name (3).ext" … where it is taken.
pub(crate) fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..1000).map(|n| path.with_file_name(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(path)
}

/// The name he gave, fit for a file: its own extension kept ("Exam notes" → "Exam notes.pdf").
fn new_name(old: &Path, said: &str) -> Result<String, String> {
    let said = said.trim().trim_matches(['"', '\'', '“', '”']).trim_end_matches('.').trim();
    if said.is_empty() || matches!(said, "." | "..") || said.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)) {
        return Err("That name won't do for a file, Sir.".to_string());
    }
    Ok(match old.extension().filter(|_| !old.is_dir()).map(|e| e.to_string_lossy().into_owned()) {
        Some(ext) if !said.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) => format!("{said}.{ext}"),
        _ => said.to_string(),
    })
}

fn keep_undo(done: &'static str, args: Value) {
    crate::undo::keep(crate::undo::Step { done, interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![("file_helper", args)] });
}

// -------------------------------------------------------------------------- the orders ----

async fn rename(ctx: &ToolContext, said: &str, last_shot: bool) -> Result<String, String> {
    let items = if last_shot {
        vec![tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot of yours, Sir.")?]
    } else {
        selected(ctx, "the file to rename").await?.1
    };
    let [item] = items.as_slice() else { return Err("Select just the one file to rename, Sir.".to_string()) };
    let name = new_name(item, said)?;
    let to = item.with_file_name(&name);
    if to.exists() {
        return Err(format!("There's a {name} there already, Sir."));
    }
    if tied() {
        return Ok(not_in_a_test(&format!("Would rename {} to {name}", name_of(item))));
    }
    std::fs::rename(item, &to).map_err(|e| format!("I couldn't rename {}, Sir: {e}", name_of(item)))?;
    keep_undo("The old name is back.", json!({"action": "move_back", "from": to, "to": item}));
    ctx.focus.note_file(&to);
    Ok(say(format!("Renamed {} to {name}.", name_of(item)), format!("Renamed it to {name}, Sir.")))
}

/// "Undo that" after a rename.
fn move_back(args: &Value) -> Result<String, String> {
    let (from, to) = (PathBuf::from(args["from"].as_str().unwrap_or("")), PathBuf::from(args["to"].as_str().unwrap_or("")));
    if !from.exists() || to.exists() || to.as_os_str().is_empty() {
        return Err("The file has moved on since, Sir: I left it as it is.".to_string());
    }
    std::fs::rename(&from, &to).map_err(|e| format!("I couldn't give it its old name back, Sir: {e}"))?;
    Ok(say(format!("{} is called {} again.", name_of(&from), name_of(&to)), "The old name is back, Sir."))
}

async fn new_folder(ctx: &ToolContext, said: &str, at: Option<&str>) -> Result<String, String> {
    let folder = match at.and_then(|at| crate::apps::known_folder(&format!("{at} folder"))) {
        Some(folder) => folder,
        None => selection(ctx).await?.0,
    };
    let name = if said.trim().is_empty() { "New folder".to_string() } else { new_name(Path::new(""), said)? };
    let path = folder.join(&name);
    if path.exists() {
        return Err(format!("There's a {name} in {} already, Sir.", name_of(&folder)));
    }
    if tied() {
        return Ok(not_in_a_test(&format!("Would make {}", path.display())));
    }
    std::fs::create_dir(&path).map_err(|e| format!("I couldn't make the folder, Sir: {e}"))?;
    keep_undo("The new folder is gone again.", json!({"action": "remove_folder", "path": path}));
    Ok(say(format!("Made the folder {name} in {}.", folder.display()), format!("Made the folder {name} in {}, Sir.", name_of(&folder))))
}

/// "Undo that" after a new folder: only while it is still empty.
fn remove_folder(args: &Value) -> Result<String, String> {
    let path = PathBuf::from(args["path"].as_str().unwrap_or(""));
    if path.read_dir().map_or(true, |mut d| d.next().is_some()) {
        return Err("The folder isn't empty any more, Sir: I left it.".to_string());
    }
    std::fs::remove_dir(&path).map_err(|e| format!("I couldn't remove the folder, Sir: {e}"))?;
    Ok(say(format!("Removed the empty folder {}.", path.display()), "The new folder is gone again, Sir."))
}

async fn copy_path(ctx: &ToolContext) -> Result<String, String> {
    let (folder, items) = selection(ctx).await?;
    let paths = if items.is_empty() { vec![folder] } else { items };
    let text = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    if tied() {
        return Ok(not_in_a_test(&format!("Would copy {text}")));
    }
    crate::clipboard::write(&text).await?;
    let spoken = match paths.as_slice() {
        [one] => format!("Copied the path of {}, Sir.", name_of(one)),
        many => format!("Copied the paths of {} items, Sir.", many.len()),
    };
    Ok(say(format!("Copied:\n{text}"), spoken))
}

/// The system's own tar (libarchive): Windows' in System32 (Git's GNU tar can't write zips),
/// KDE's bsdtar.
async fn tar(args: Vec<OsString>) -> Result<(), String> {
    #[cfg(windows)]
    let program = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string())).join("System32").join("tar.exe");
    #[cfg(not(windows))]
    let program = PathBuf::from("bsdtar");
    let out = crate::shell::run_helper(&program, args, None, &[], Duration::from_secs(600)).await.map_err(|e| format!("tar didn't run, Sir: {e}"))?;
    if out.code == Some(0) {
        Ok(())
    } else {
        Err(format!("tar failed, Sir: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// tar's arguments for a zip of `items`, each from its own folder.
fn zip_args(out: &Path, items: &[PathBuf]) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-a", "-c", "-f"].map(OsString::from).into();
    args.push(out.into());
    for item in items {
        if let (Some(dir), Some(name)) = (item.parent(), item.file_name()) {
            args.extend([OsString::from("-C"), dir.into(), name.to_os_string()]);
        }
    }
    args
}

async fn zip(ctx: &ToolContext, named: Option<&str>) -> Result<String, String> {
    let (folder, items) = match named {
        Some(name) => {
            let path = crate::airdrop_bridge::by_name(name).await?;
            (path.parent().map(Path::to_path_buf).unwrap_or_default(), vec![path])
        }
        None => selected(ctx, "what to zip").await?,
    };
    let stem = match items.as_slice() {
        [one] => one.file_stem().map(|s| s.to_string_lossy().into_owned()),
        _ => folder.file_name().map(|s| s.to_string_lossy().into_owned()),
    }
    .unwrap_or_else(|| "Archive".to_string());
    let out = unique(folder.join(format!("{stem}.zip")));
    if tied() {
        return Ok(not_in_a_test(&format!("Would zip {} items into {}", items.len(), out.display())));
    }
    tar(zip_args(&out, &items)).await?;
    ctx.focus.note_file(&out);
    let size = std::fs::metadata(&out).map(|m| crate::disk_map::spoken_size(m.len())).unwrap_or_default();
    Ok(say(format!("Zipped {} item{} into {} ({size}).", items.len(), if items.len() == 1 { "" } else { "s" }, name_of(&out)), format!("Zipped into {}, Sir.", name_of(&out))))
}

const ARCHIVES: [&str; 9] = ["zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "zst"];

/// The newest screenshot to the trash, on his yes.
async fn trash_screenshot(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let last = tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot of yours, Sir.")?;
    trash_newest(ctx, args, last, "screenshot", "file_helper")
}

/// All that lies in his downloads to the trash, on his yes: as much as he was asked about.
fn empty_downloads(ctx: &ToolContext, args: &Value, folder: &Path) -> Result<String, String> {
    use crate::duplicates::{to_trash, BIN};
    // (What a browser is still fetching stays.)
    let half = |name: &str| name.starts_with('.') || [".part", ".crdownload", ".tmp", ".download"].iter().any(|end| name.ends_with(end));
    let there: Vec<PathBuf> = std::fs::read_dir(folder).map_err(|e| e.to_string())?.flatten().map(|entry| entry.path()).filter(|path| !half(&name_of(path))).collect();
    if there.is_empty() {
        return Ok(say("Nothing lies in your downloads folder.", "Your downloads folder is empty, Sir."));
    }
    let what = if there.len() == 1 { "the one thing".to_string() } else { format!("all {} things", there.len()) };
    if args["confirmed"] != true {
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: "file_helper".into(), args: json!({"action": "empty_downloads", "count": there.len(), "confirmed": true}), terminate: None });
        let asks = format!("Shall I put {what} in your downloads folder into the {BIN}, Sir?");
        return Ok(say(&asks, &asks));
    }
    if args["count"].as_u64() != Some(there.len() as u64) {
        return Err("Your downloads folder has changed since I asked, Sir, so I left it alone.".into());
    }
    let moved = to_trash(&there)?;
    let line = if moved == there.len() { format!("Your downloads folder is empty, Sir. It all lies in the {BIN}.") } else { format!("{moved} of {} went into the {BIN}, Sir.", there.len()) };
    Ok(say(&line, &line))
}

/// The newest file of a kind to the trash, on his yes: the very one he was asked about.
pub(crate) fn trash_newest(ctx: &ToolContext, args: &Value, last: PathBuf, kind: &str, tool: &str) -> Result<String, String> {
    use crate::duplicates::{to_trash, BIN};
    if args["confirmed"] == true {
        if args["path"].as_str().is_none_or(|path| Path::new(path) != last) {
            return Err(format!("There is a newer {kind} by now, Sir, so I left them alone."));
        }
        to_trash(std::slice::from_ref(&last))?;
        return Ok(say(format!("{} is in the {BIN}.", name_of(&last)), format!("It is in the {BIN}, Sir.")));
    }
    let taken = last.metadata().and_then(|m| m.modified()).map_err(|e| e.to_string())?;
    let ago = crate::earth::spoken_ago((Local::now() - chrono::DateTime::<Local>::from(taken)).num_seconds());
    ctx.focus.note_offer(crate::focus::PendingOffer { tool: tool.into(), args: json!({"action": args["action"], "path": last, "confirmed": true}), terminate: None });
    let asks = format!("Shall I put the {kind} from {ago} into the {BIN}, Sir?");
    Ok(say(format!("{}\n{asks}", name_of(&last)), asks))
}

/// What a folder holds: its bytes, how many files, and the largest. (He counts no longer than
/// `until`: false, he was not through with it.)
fn weigh(root: &Path, until: std::time::Instant) -> (u64, u64, Option<(u64, PathBuf)>, bool) {
    let (mut bytes, mut files, mut largest, mut open) = (0, 0, None::<(u64, PathBuf)>, vec![root.to_path_buf()]);
    while let Some(folder) = open.pop() {
        if std::time::Instant::now() > until {
            return (bytes, files, largest, false);
        }
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            // (A link is as large as itself: what it leads to lies elsewhere.)
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                open.push(entry.path());
            } else {
                (bytes, files) = (bytes + meta.len(), files + 1);
                if largest.as_ref().is_none_or(|(most, _)| meta.len() > *most) {
                    largest = Some((meta.len(), entry.path()));
                }
            }
        }
    }
    (bytes, files, largest, true)
}

/// A folder itself: how many files and folders lie in it, its biggest and its newest file.
fn seen_in(folder: &Path) -> (usize, usize, Option<(u64, PathBuf)>, Option<(SystemTime, PathBuf)>) {
    let (mut files, mut folders, mut biggest, mut newest) = (0, 0, None, None);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| !entry.file_name().to_string_lossy().starts_with('.')) {
        let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
        if meta.is_dir() {
            folders += 1;
            continue;
        }
        files += 1;
        biggest = biggest.max(Some((meta.len(), entry.path())));
        newest = newest.max(meta.modified().ok().map(|at| (at, entry.path())));
    }
    (files, folders, biggest, newest)
}

/// "What's in this folder?", "how big is this folder?", "what's the newest file in my downloads?"
async fn folder_here(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    use crate::disk_map::{group, spoken_size};
    if tied() {
        return Ok(not_in_a_test("Would look into the folder in front"));
    }
    let ask = args["ask"].as_str().unwrap_or("inside").to_string();
    let folder = match args["folder"].as_str() {
        Some(named) => crate::disk_map::resolve(Some(named))?,
        // (One folder selected in it is the one he means by its size and by what is in it.)
        None => match selection(ctx).await? {
            (_, items) if items.len() == 1 && items[0].is_dir() && matches!(ask.as_str(), "inside" | "size") => items.into_iter().next().unwrap_or_default(),
            (folder, _) => folder,
        },
    };
    let name = name_of(&folder);
    let (files, folders, biggest, newest, (bytes, inside, _, all)) = tokio::task::spawn_blocking(move || {
        let (files, folders, biggest, newest) = seen_in(&folder);
        let weight = if matches!(ask.as_str(), "inside" | "size") { weigh(&folder, std::time::Instant::now() + Duration::from_secs(8)) } else { (0, 0, None, true) };
        (files, folders, biggest, newest, weight)
    })
    .await
    .map_err(|e| e.to_string())?;
    let many = |n: usize, what: &str| format!("{} {what}{}", group(n as u64), if n == 1 { "" } else { "s" });
    let newest = newest.map(|(_, path)| path);
    let line = match args["ask"].as_str().unwrap_or("inside") {
        _ if files + folders == 0 => format!("{name} is empty, Sir."),
        "biggest" => match &biggest {
            Some((size, path)) => format!("The biggest is {}, {}, Sir.", name_of(path), spoken_size(*size)),
            None => format!("{name} holds folders only, Sir."),
        },
        "newest" => match &newest {
            Some(path) => format!("The newest is {}, Sir.", name_of(path)),
            None => format!("{name} holds folders only, Sir."),
        },
        ask => {
            let size = format!("{}{}", if all { "" } else { "more than " }, spoken_size(bytes));
            if ask == "size" {
                format!("{name} takes {size}, Sir, with {}.", many(inside as usize, "file"))
            } else {
                let held = [(files, "file"), (folders, "folder")].into_iter().filter(|(n, _)| *n > 0).map(|(n, what)| many(n, what)).collect::<Vec<_>>().join(" and ");
                format!("{name} holds {held}, {size}, Sir.{}", newest.as_ref().filter(|_| files > 1).map(|path| format!(" The newest is {}.", name_of(path))).unwrap_or_default())
            }
        }
    };
    // ("Open it" is the file just named.)
    match args["ask"].as_str() {
        Some("biggest") => biggest.iter().for_each(|(_, path)| ctx.focus.note_file(path)),
        Some("newest") => newest.iter().for_each(|path| ctx.focus.note_file(path)),
        _ => {}
    }
    Ok(say(&line, &line))
}

/// Sir's own folders by the name he gives them.
fn his_folder(named: &str) -> &str {
    match named {
        "download" => "downloads",
        "photos" | "bilder" | "bildern" | "fotos" | "screenshots" => "pictures",
        "movies" | "filme" | "filmen" => "videos",
        "dokumente" | "dokumenten" => "documents",
        "musik" => "music",
        "schreibtisch" => "desktop",
        other => other,
    }
}

/// The folders in `root` by what lies in them, the heaviest first, and whether there was time for all.
fn by_weight(root: &Path, until: std::time::Instant) -> (Vec<(u64, String)>, bool) {
    let mut all = true;
    let mut found: Vec<(u64, String)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.metadata().is_ok_and(|meta| meta.is_dir()))
        .map(|entry| {
            let (bytes, _, _, whole) = weigh(&entry.path(), until);
            all &= whole;
            (bytes, name_of(&entry.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    (found, all)
}

/// The heaviest files under `root`, and whether there was time for all. (What lies in a hidden folder is a program's.)
fn heaviest(root: &Path, until: std::time::Instant) -> (Vec<(u64, PathBuf)>, bool) {
    const MOST: usize = 8;
    let (mut found, mut open) = (Vec::<(u64, PathBuf)>::new(), vec![root.to_path_buf()]);
    while let Some(folder) = open.pop() {
        if std::time::Instant::now() > until {
            return (found, false);
        }
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Ok(meta) = entry.metadata() else { continue };
            if name.to_string_lossy().starts_with('.') || name == "AppData" {
                continue;
            }
            if meta.is_dir() {
                open.push(entry.path());
            } else if meta.is_file() {
                let at = found.partition_point(|(size, _)| *size >= meta.len());
                if at < MOST {
                    found.insert(at, (meta.len(), entry.path()));
                    found.truncate(MOST);
                }
            }
        }
    }
    (found, true)
}

async fn largest_files(named: Option<&str>) -> Result<String, String> {
    use crate::disk_map::spoken_size;
    let known = named.map(his_folder);
    if tied() {
        return Ok(not_in_a_test(&format!("Would weigh the files in {}", known.unwrap_or("home"))));
    }
    let root = match known {
        Some(folder) => crate::disk_map::resolve(Some(folder))?,
        None => crate::apps::home_dir().ok_or("I can't find your home folder, Sir.")?,
    };
    let (found, all) = tokio::task::spawn_blocking(move || heaviest(&root, std::time::Instant::now() + Duration::from_secs(12))).await.map_err(|e| e.to_string())?;
    let at = |path: &Path| path.parent().map(name_of).unwrap_or_default();
    let place = known.map_or("home folder".to_string(), |folder| format!("{folder} folder"));
    let Some((most, first)) = found.first() else {
        let line = format!("There is no file in your {place}, Sir.");
        return Ok(say(&line, &line));
    };
    let then: Vec<String> = found.iter().skip(1).take(2).map(|(size, path)| format!("{} with {}", name_of(path), spoken_size(*size))).collect();
    let line = format!("The largest file in your {place}{} is {}, Sir, with {}.", if all { "" } else { ", as far as I got in twelve seconds," }, name_of(first), spoken_size(*most));
    let list: Vec<String> = found.iter().map(|(size, path)| format!("{:>10}  {}  ({})", spoken_size(*size), name_of(path), at(path))).collect();
    let more = if then.is_empty() { String::new() } else { format!(" Then {}.", crate::briefing::join_and(&then)) };
    Ok(say(format!("{line}\n{}", list.join("\n")), format!("{line}{more}")))
}

async fn largest_folder(named: &str) -> Result<String, String> {
    use crate::disk_map::spoken_size;
    let known = his_folder(named);
    if tied() {
        return Ok(not_in_a_test(&format!("Would weigh the folders in {known}")));
    }
    let root = if known == "home" { crate::apps::home_dir().ok_or("I can't find your home folder, Sir.")? } else { crate::disk_map::resolve(Some(known))? };
    let (found, all) = tokio::task::spawn_blocking(move || by_weight(&root, std::time::Instant::now() + Duration::from_secs(12))).await.map_err(|e| e.to_string())?;
    let Some((most, first)) = found.first() else {
        let line = format!("There is no folder in your {known}, Sir.");
        return Ok(say(&line, &line));
    };
    let then: Vec<String> = found.iter().skip(1).take(2).filter(|(bytes, _)| *bytes > 0).map(|(bytes, name)| format!("{name} with {}", spoken_size(*bytes))).collect();
    let then = if then.is_empty() { String::new() } else { format!(" Then {} {}.", if then.len() == 1 { "comes" } else { "come" }, crate::briefing::join_and(&then)) };
    let line = format!("The largest folder in your {known} is {first}, Sir, with {}{}.{then}", if all { "" } else { "at least " }, spoken_size(*most));
    let list: Vec<String> = found.iter().take(8).map(|(bytes, name)| format!("{:>10}  {name}", spoken_size(*bytes))).collect();
    Ok(say(format!("{line}\n{}", list.join("\n")), line))
}

/// Files or a folder in one zip that lies aside until it is fetched (the phone takes single files).
pub(crate) async fn packed(items: Vec<PathBuf>) -> Result<PathBuf, String> {
    const MOST: u64 = 2 << 30;
    let heavy = items.clone();
    let bytes = tokio::task::spawn_blocking(move || heavy.iter().map(|item| if item.is_dir() { weigh(item, std::time::Instant::now() + Duration::from_secs(8)).0 } else { std::fs::metadata(item).map_or(0, |meta| meta.len()) }).sum::<u64>()).await.map_err(|e| e.to_string())?;
    if bytes > MOST {
        return Err(format!("That is {}, Sir, too much for one transfer.", crate::disk_map::spoken_size(bytes)));
    }
    let name = match items.as_slice() {
        [one] => name_of(one),
        _ => "Files".to_string(),
    };
    let folder = std::env::temp_dir().join(format!("jai_send_{}", crate::features::stamp()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let out = folder.join(format!("{name}.zip"));
    tar(zip_args(&out, &items)).await?;
    Ok(out)
}

async fn folder_size(named: &str) -> Result<String, String> {
    use crate::disk_map::{group, spoken_size};
    let known = his_folder(named);
    if tied() {
        return Ok(not_in_a_test(&format!("Would measure {known}")));
    }
    let root = if named == "screenshots" {
        let last = tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot of yours, Sir.")?;
        last.parent().map(Path::to_path_buf).ok_or("I found no screenshot of yours, Sir.")?
    } else {
        crate::disk_map::resolve(Some(known))?
    };
    let (bytes, files, largest, all) = tokio::task::spawn_blocking(move || weigh(&root, std::time::Instant::now() + Duration::from_secs(8))).await.map_err(|e| e.to_string())?;
    if files == 0 {
        let line = format!("Your {known} folder is empty, Sir.");
        return Ok(say(&line, &line));
    }
    let (size, more) = (spoken_size(bytes), if all { "" } else { "more than " });
    let what = if named == "screenshots" { "screenshots" } else { known };
    let line = format!("Your {what} folder takes {more}{size}, Sir, with {} file{}.", group(files), if files == 1 { "" } else { "s" });
    // (One file that is most of it is what he wants to know.)
    let most = largest.filter(|(most, _)| files > 1 && *most * 4 > bytes).map(|(most, path)| format!(" {} alone is {}.", name_of(&path), spoken_size(most)));
    Ok(say(format!("{line}{}", most.as_deref().unwrap_or("")), format!("{line}{}", if most.is_some() { " One file alone is a good part of it." } else { "" })))
}

/// `last`: his newest download, unpacked beside itself, else what is selected.
async fn unzip(ctx: &ToolContext, last: bool) -> Result<String, String> {
    let (folder, items) = if last {
        let (_, archive) = newest_download(None, "zip")?;
        (archive.parent().map(Path::to_path_buf).unwrap_or_default(), vec![archive])
    } else {
        selected(ctx, "the archive to unpack").await?
    };
    let [archive] = items.as_slice() else { return Err("Select just the one archive to unpack, Sir.".to_string()) };
    if !archive.extension().is_some_and(|e| ARCHIVES.contains(&e.to_string_lossy().to_lowercase().as_str())) {
        return Err(format!("{} is no archive I can unpack, Sir.", name_of(archive)));
    }
    let stem = name_of(archive).split('.').next().filter(|s| !s.is_empty()).unwrap_or("Unpacked").to_string();
    let dest = unique(folder.join(stem));
    if tied() {
        return Ok(not_in_a_test(&format!("Would unpack {} into {}", name_of(archive), dest.display())));
    }
    std::fs::create_dir_all(&dest).map_err(|e| format!("I couldn't make the folder to unpack into, Sir: {e}"))?;
    if let Err(e) = tar(vec!["-x".into(), "-f".into(), archive.into(), "-C".into(), dest.clone().into()]).await {
        let _ = std::fs::remove_dir(&dest);
        return Err(e);
    }
    ctx.focus.note_file(&dest);
    Ok(say(format!("Unpacked {} into {}.", name_of(archive), dest.display()), format!("Unpacked into the folder {}, Sir.", name_of(&dest))))
}

const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

/// A smaller copy (half the size, at most 1920 pixels across) or one in another format, beside
/// the original: its path.
fn picture_copy(src: &Path, to: Option<&str>) -> Result<PathBuf, String> {
    let img = open_picture(src)?;
    match to {
        Some(ext) => save_picture(src, img, "", Some(ext)),
        None => {
            if img.width().max(img.height()) < 32 {
                return Err(format!("{} is tiny already, Sir.", name_of(src)));
            }
            let ext = if img.color().has_alpha() { "png" } else { "jpg" };
            save_picture(src, smaller(&img), " (small)", Some(ext))
        }
    }
}

/// "Make this picture smaller": half as wide, at most 1920 across.
pub(crate) fn smaller(img: &image::DynamicImage) -> image::DynamicImage {
    let side = (img.width().max(img.height()) / 2).clamp(1, 1920);
    img.resize(side, side, image::imageops::FilterType::Lanczos3)
}

pub(crate) fn asks_smaller(s: &str) -> bool {
    SHRINK.is_match(s)
}

/// A picture the way up its camera meant. (A phone's photo made smaller lay on its side.)
pub(crate) fn open_picture(src: &Path) -> Result<image::DynamicImage, String> {
    let bytes = std::fs::read(src).map_err(|e| format!("I can't read {}, Sir: {e}", name_of(src)))?;
    crate::image_viewer::load_upright(&bytes).ok_or_else(|| format!("I can't read {} as a picture, Sir.", name_of(src)))
}

/// Saves a picture made from `src` beside it, `tail` behind its name: its path. (`ext`: else a PNG stays one,
/// and so does what has see-through parts, which a JPEG would fill with black.)
pub(crate) fn save_picture(src: &Path, img: image::DynamicImage, tail: &str, ext: Option<&str>) -> Result<PathBuf, String> {
    use image::{DynamicImage, ImageFormat};
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let photo = src.extension().is_some_and(|ext| ["jpg", "jpeg"].iter().any(|jpg| ext.eq_ignore_ascii_case(jpg)));
    let ext = ext.unwrap_or(if photo { "jpg" } else { "png" });
    let out = unique(src.with_file_name(format!("{stem}{tail}.{ext}")));
    let written = match ext {
        "jpg" => std::fs::File::create(&out).map_err(image::ImageError::IoError).and_then(|file| {
            DynamicImage::ImageRgb8(img.to_rgb8()).write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 85))
        }),
        "png" => img.save_with_format(&out, ImageFormat::Png),
        // (The image crate writes WebP losslessly only.)
        _ => DynamicImage::ImageRgba8(img.to_rgba8()).save_with_format(&out, ImageFormat::WebP),
    };
    written.map_err(|e| format!("I couldn't save {}, Sir: {e}", name_of(&out)))?;
    Ok(out)
}

/// A screenshot named in an order: his "last" one, or "this" one.
pub(crate) fn shot_named(s: &str) -> Option<&'static str> {
    s.contains("screenshot").then(|| if ["last", "letzte"].iter().any(|word| s.contains(word)) { "last" } else { "this" })
}

/// The file open in front, by its window's title: one he opened lately that `fits`.
pub(crate) async fn open_in_front(ctx: &ToolContext, fits: fn(&Path) -> bool) -> Option<PathBuf> {
    let title = ctx.focus.foreground().map(|window| window.title.to_lowercase())?;
    tokio::task::spawn_blocking(move || opened_lately().into_iter().filter(|path| fits(path)).find(|path| title.contains(&name_of(path).to_lowercase()))).await.ok().flatten()
}

/// The pictures an order is about: the one open in front, else those selected; the newest
/// screenshot where he names his last one, or "this" one and has selected none (`shot_named`).
pub(crate) async fn these_pictures(ctx: &ToolContext, shot: Option<&str>) -> Result<Vec<PathBuf>, String> {
    let is_picture: fn(&Path) -> bool = |p| p.extension().is_some_and(|e| PICTURES.contains(&e.to_string_lossy().to_lowercase().as_str()));
    let found = match open_in_front(ctx, is_picture).await.filter(|_| shot != Some("last")) {
        Some(open) => return Ok(vec![open]),
        None if shot == Some("last") => Ok(Vec::new()),
        None => selected(ctx, "the picture").await.map(|(_, items)| items.into_iter().filter(|p| is_picture(p)).collect::<Vec<_>>()),
    };
    match (found, shot) {
        (Ok(pictures), _) if !pictures.is_empty() => Ok(pictures),
        (_, Some(_)) => tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.ok().flatten().map(|last| vec![last]).ok_or_else(|| "I found no screenshot of yours, Sir.".to_string()),
        // ("Take a screenshot" … "make this picture my wallpaper": the one just made.)
        (found, _) => ctx.focus.last_file().filter(|last| last.is_file() && is_picture(last)).map(|last| vec![last]).ok_or_else(|| found.err().unwrap_or_else(|| "Nothing selected is a picture I can read, Sir.".to_string())),
    }
}

async fn pictures(ctx: &ToolContext, to: Option<&str>, shot: Option<&str>) -> Result<String, String> {
    let pictures = these_pictures(ctx, shot).await?;
    if tied() {
        return Ok(not_in_a_test(&format!("Would save {} picture{} {}", pictures.len(), if pictures.len() == 1 { "" } else { "s" }, to.map_or("smaller".to_string(), |t| format!("as {}", t.to_uppercase())))));
    }
    let to = to.map(str::to_string);
    let (made, failed) = tokio::task::spawn_blocking(move || {
        let (mut made, mut failed) = (Vec::new(), Vec::new());
        for src in &pictures {
            match picture_copy(src, to.as_deref()) {
                Ok(out) => made.push((std::fs::metadata(src).map_or(0, |m| m.len()), out)),
                Err(e) => failed.push(e),
            }
        }
        (made, failed)
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some((before, first)) = made.first() else { return Err(failed.into_iter().next().unwrap_or_default()) };
    ctx.focus.note_file(first);
    let after = std::fs::metadata(first).map_or(0, |m| m.len());
    let display = made.iter().map(|(_, p)| p.display().to_string()).chain(failed).collect::<Vec<_>>().join("\n");
    let spoken = match made.len() {
        1 if after < *before => format!("Saved {}, Sir: {} instead of {}.", name_of(first), crate::disk_map::spoken_size(after), crate::disk_map::spoken_size(*before)),
        1 => format!("Saved {}, Sir.", name_of(first)),
        n => format!("Saved {n} pictures beside the originals, Sir."),
    };
    Ok(say(display, spoken))
}

async fn print(ctx: &ToolContext, copies: u64, shot: Option<&str>) -> Result<String, String> {
    let items = if shot.is_some() { these_pictures(ctx, shot).await? } else { selected(ctx, "what to print").await?.1 };
    let files: Vec<PathBuf> = items.into_iter().filter(|p| p.is_file()).collect();
    if files.is_empty() {
        return Err("A folder can't be printed, Sir: select the file.".to_string());
    }
    let what = match files.as_slice() {
        [one] => name_of(one),
        many => format!("{} files", many.len()),
    };
    let times = if copies > 1 { format!("{copies} copies of ") } else { String::new() };
    if tied() {
        return Ok(not_in_a_test(&format!("Would print {times}{what}")));
    }
    #[cfg(windows)]
    for file in &files {
        for _ in 0..copies {
            let file = file.display().to_string();
            crate::win32::call(move || crate::win32::shell_verb("print", &file, None, None)).await?.map_err(|e| format!("Windows wouldn't print it, Sir: {e}"))?;
        }
    }
    #[cfg(not(windows))]
    {
        let mut args: Vec<OsString> = vec!["-n".into(), copies.to_string().into()];
        args.extend(files.iter().map(|f| f.as_os_str().to_os_string()));
        let out = crate::shell::run_helper(Path::new("lp"), args, None, &[], Duration::from_secs(30)).await.map_err(|_| "Printing needs CUPS (its lp command), Sir.".to_string())?;
        if out.code != Some(0) {
            return Err(format!("The printer refused it, Sir: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    Ok(say(format!("Printing {times}{what}."), format!("Printing {times}{what}, Sir.")))
}

// ------------------------------------------------------------------- downloads, recent ----

/// What a browser still writes, or a folder's own settings: never "the last download".
fn finished_download(name: &str) -> bool {
    let lower = name.to_lowercase();
    !lower.starts_with('.') && lower != "desktop.ini" && ![".crdownload", ".part", ".partial", ".tmp", ".download", ".opdownload"].iter().any(|e| lower.ends_with(e))
}

/// The newest finished file of his Downloads folder (from that day, of that kind), and when it came.
pub(crate) fn newest_download(when: Option<&str>, kind: &str) -> Result<(std::time::SystemTime, PathBuf), String> {
    newest_in("Downloads", when, kind)
}

fn newest_in(at: &str, when: Option<&str>, kind: &str) -> Result<(std::time::SystemTime, PathBuf), String> {
    let today = Local::now().date_naive();
    let day = when.and_then(|when| match when {
        "today" => Some(today),
        "yesterday" => today.pred_opt(),
        _ => None,
    });
    let folder = crate::disk_map::known_folder(at).ok_or_else(|| format!("I can't find your {at} folder, Sir."))?;
    std::fs::read_dir(&folder)
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("There is no {at} folder on this PC, Sir.") } else { format!("I can't read your {at} folder, Sir: {e}") })?
        .flatten()
        .filter(|e| finished_download(&e.file_name().to_string_lossy()) && of_kind(&e.file_name().to_string_lossy(), kind))
        .filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_file())?.modified().ok()?, e.path())))
        .filter(|(at, _)| day.is_none_or(|day| chrono::DateTime::<Local>::from(*at).date_naive() == day))
        .max_by_key(|(at, _)| *at)
        .ok_or_else(|| match (when, kind) {
            (None, "") => format!("Your {at} folder is empty, Sir."),
            (None, kind) => format!("There is no {kind} in your {at} folder, Sir."),
            (Some(when), "") => format!("Your {at} folder has nothing from {when}, Sir."),
            (Some(when), kind) => format!("Your {at} folder has no {kind} from {when}, Sir."),
        })
}

/// "downloads" is the folder Downloads.
fn folder_name(folder: &str) -> String {
    folder.chars().take(1).flat_map(char::to_uppercase).chain(folder.chars().skip(1)).collect()
}

/// One of his own videos, by its name or the newest of a folder, in the player his desktop has for it.
/// The video of his own that "play the video holiday" or "play the newest video in my downloads" means, and its name as
/// he said it.
pub(crate) fn his_video(said: &str) -> Option<(Option<PathBuf>, Option<String>)> {
    let args = video_command(said).filter(|args| args["ask"].is_null())?;
    let name = args["name"].as_str().map(str::to_string);
    let path = match &name {
        Some(name) => crate::file_ops::surely(name, "mp4,mkv,webm,mov,avi,m4v"),
        None => newest_in(&folder_name(args["folder"].as_str().unwrap_or("videos")), None, "video").ok().map(|(_, path)| path),
    };
    Some((path, name))
}

async fn play_video(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if let Some(on) = args["ask"].as_str() {
        return crate::missing::run(&json!({"question": "Which one, Sir?", "orders": [format!("play the movie {{}}{on}")], "tool": "file_helper"}));
    }
    let name = args["name"].as_str().unwrap_or("").to_string();
    let path = if name.is_empty() {
        newest_in(&folder_name(args["folder"].as_str().unwrap_or("videos")), None, "video")?.1
    } else {
        let wanted = name.clone();
        let found = tokio::task::spawn_blocking(move || crate::file_ops::surely(&wanted, "mp4,mkv,webm,mov,avi,m4v")).await.map_err(|e| e.to_string())?;
        let Some(path) = found else {
            let line = format!("I found no video called {name} on this PC, Sir. Shall I play a video about {name} on YouTube?");
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: crate::youtube::TOOL.into(), args: json!({"action": "play", "topic": name}), terminate: None });
            return Ok(say(&line, &line));
        };
        path
    };
    let title = path.file_stem().map(|stem| stem.to_string_lossy().replace(['_', '.'], " ")).unwrap_or_default();
    if tied() {
        return Ok(not_in_a_test(&format!("Would play {title}")));
    }
    #[cfg(not(windows))]
    let before = crate::plasma::available().then(crate::plasma::windows);
    crate::file_ops::open_with(&path, None).await?;
    if !args["monitor"].is_null() {
        #[cfg(not(windows))]
        if let Some(before) = before {
            let _ = tokio::task::spawn_blocking(move || crate::apps::window_comes(&[], &before)).await;
        }
        #[cfg(windows)]
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        crate::monitors::move_app(crate::winctl::WindowTarget::Active, args["monitor"].clone()).await?;
    }
    Ok(say(format!("Playing {}", path.display()), format!("Playing {title}, Sir.")))
}

async fn last_download(args: &Value) -> Result<String, String> {
    let reveal = args["reveal"] == true;
    let (_, newest) = newest_in(&folder_name(args["at"].as_str().unwrap_or("downloads")), args["when"].as_str(), args["kind"].as_str().unwrap_or(""))?;
    let name = name_of(&newest);
    if tied() {
        return Ok(not_in_a_test(&format!("Would {} {name}", if reveal { "show" } else { "open" })));
    }
    crate::file_ops::open_with(&newest, reveal.then_some("reveal")).await?;
    Ok(if reveal { say(format!("There it is: {}", newest.display()), format!("There it is, Sir: {name}.")) } else { say(format!("Opened {}", newest.display()), format!("Opening {name}, Sir.")) })
}

/// A file he opened: its name, what opens it (Windows' shortcut, or the file), and when.
#[derive(Debug, Clone, PartialEq)]
struct Recent {
    name: String,
    open: PathBuf,
    at: NaiveDateTime,
}

/// What he opened lately, newest first.
fn recent_files() -> Vec<Recent> {
    #[cfg(windows)]
    let found: Vec<Recent> = {
        let folder = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft").join("Windows").join("Recent");
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = recent_name(&e.file_name().to_string_lossy())?;
                let at = chrono::DateTime::<Local>::from(e.metadata().ok()?.modified().ok()?).naive_local();
                Some(Recent { name, open: e.path(), at })
            })
            .collect()
    };
    #[cfg(not(windows))]
    let found: Vec<Recent> = crate::apps::home_dir()
        .and_then(|h| std::fs::read_to_string(h.join(".local/share/recently-used.xbel")).ok())
        .map(|xbel| xbel_files(&xbel).into_iter().filter(|r| r.open.is_file()).collect())
        .unwrap_or_default();
    let mut found = found;
    found.sort_by(|a, b| b.at.cmp(&a.at));
    found
}

/// The files he opened lately, newest first, and what lies in his Downloads.
pub(crate) fn opened_lately() -> Vec<PathBuf> {
    let downloads = std::fs::read_dir(crate::features::user_folder("Downloads")).into_iter().flatten().flatten().map(|e| e.path());
    recent_files().into_iter().map(|r| r.open).chain(downloads).collect()
}

/// The file a shortcut in Windows' recent list stands for ("Report.docx.lnk"); None for a
/// folder's ("Downloads.lnk", and "J.A.I.lnk": seen live, its "I" no extension).
#[cfg_attr(not(windows), allow(dead_code))]
fn recent_name(link: &str) -> Option<String> {
    let name = link.strip_suffix(".lnk")?;
    let ext = Path::new(name).extension()?.to_string_lossy().into_owned();
    (ext.len() >= 2 && ext.chars().all(|c| c.is_ascii_alphanumeric())).then(|| name.to_string())
}

/// The files KDE and GTK keep in recently-used.xbel.
#[cfg_attr(windows, allow(dead_code))]
fn xbel_files(xbel: &str) -> Vec<Recent> {
    static BOOKMARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<bookmark\s[^>]*?href="(?P<h>[^"]+)"[^>]*?\smodified="(?P<m>[^"]+)""#).expect("an xbel bookmark"));
    BOOKMARK
        .captures_iter(xbel)
        .filter_map(|c| {
            let open = path_of_url(&c["h"].replace("&amp;", "&"))?;
            let at = chrono::DateTime::parse_from_rfc3339(&c["m"]).ok()?.with_timezone(&Local).naive_local();
            Some(Recent { name: name_of(&open), open, at })
        })
        .collect()
}

/// The span `when` means at `now`: from, until.
fn span(when: &str, now: NaiveDateTime) -> (NaiveDateTime, NaiveDateTime) {
    let midnight = now.date().and_time(chrono::NaiveTime::MIN);
    let at = |hours: i64| midnight + chrono::Duration::hours(hours);
    match when {
        "today" => (midnight, at(24)),
        "morning" => (midnight, at(12)),
        "afternoon" => (at(12), at(18)),
        "evening" => (at(18), at(24)),
        "yesterday" => (at(-24), midnight),
        _ => (now - chrono::Duration::days(7), at(24)),
    }
}

fn of_kind(name: &str, kind: &str) -> bool {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let list: &[&str] = match kind {
        "document" => &["doc", "docx", "odt", "rtf", "txt", "md", "pdf", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp"],
        "pdf" => &["pdf"],
        "presentation" => &["ppt", "pptx", "odp", "key"],
        "spreadsheet" => &["xls", "xlsx", "ods", "csv"],
        "picture" | "photo" | "image" => &PICTURES,
        "video" => &["mp4", "mkv", "webm", "mov", "avi", "m4v"],
        "zip" => &["zip", "7z", "rar", "tar", "gz", "xz", "zst"],
        _ => return true,
    };
    list.contains(&ext.as_str())
}

fn opened_in(files: Vec<Recent>, when: &str, kind: &str, now: NaiveDateTime) -> Vec<Recent> {
    let (from, until) = span(when, now);
    files.into_iter().filter(|r| r.at >= from && r.at < until && of_kind(&r.name, kind)).collect()
}

fn when_said(when: &str) -> &'static str {
    match when {
        "today" => "today",
        "morning" => "this morning",
        "afternoon" => "this afternoon",
        "evening" => "this evening",
        "yesterday" => "yesterday",
        _ => "this week",
    }
}

async fn recent(args: &Value) -> Result<String, String> {
    let (when, kind) = (args["when"].as_str().unwrap_or(""), args["kind"].as_str().unwrap_or(""));
    let now = Local::now().naive_local();
    let files = tokio::task::spawn_blocking(recent_files).await.map_err(|e| e.to_string())?;
    let found = opened_in(files, when, kind, now);
    let thing = if kind.is_empty() { "file".to_string() } else { kind.to_string() };
    let Some(newest) = found.first() else { return Err(format!("I see no {thing} you opened {}, Sir.", when_said(when))) };
    if args["open"].as_bool().unwrap_or(false) {
        if tied() {
            return Ok(not_in_a_test(&format!("Would open {}", newest.name)));
        }
        #[cfg(windows)]
        {
            let link = newest.open.display().to_string();
            crate::win32::call(move || crate::win32::shell_execute(&link, None, None)).await??;
        }
        #[cfg(not(windows))]
        crate::file_ops::open_with(&newest.open, None).await?;
        return Ok(say(format!("Opened {} (last opened {}).", newest.name, newest.at.format("%a %H:%M")), format!("Opening {}, Sir.", newest.name)));
    }
    let rows: Vec<String> = found.iter().take(16).map(|r| format!("{}  {}", r.at.format(if r.at.date() == now.date() { "%H:%M" } else { "%a %H:%M" }), r.name)).collect();
    crate::kit::show_text("recent_files", "RECENT FILES", &rows.join("\n"), [420.0, 60.0 + 22.0 * rows.len() as f32]);
    let mut names: Vec<String> = found.iter().take(3).map(|r| r.name.clone()).collect();
    if found.len() > 3 {
        names.push(format!("{} more", found.len() - 3));
    }
    let when = crate::kit_voice::capitalised(when_said(when));
    Ok(say(rows.join("\n"), format!("{when} you had {} open, Sir.", crate::briefing::join_and(&names))))
}

// ------------------------------------------------------------------------- free space ----

/// Entries of the temp folder nothing has touched for a week (by their newest file), with their
/// size. Only from a folder plainly named Temp, and never his own.
fn old_temp() -> Vec<(PathBuf, u64)> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let temp = crate::disk_map::temp_folder();
    if !temp.file_name().is_some_and(|n| n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("tmp")) {
        return Vec::new();
    }
    let Some(week_ago) = SystemTime::now().checked_sub(Duration::from_secs(7 * 86_400)) else { return Vec::new() };
    let entries: Vec<PathBuf> = std::fs::read_dir(&temp).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().to_lowercase().contains("jai")).map(|e| e.path()).collect();
    // (Walked side by side: one after the other, his 1.9 GB took 37 s, seen live.)
    let chunk = entries.len().div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).min(8)).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = entries.chunks(chunk).map(|part| s.spawn(move || part.iter().filter_map(|p| old_entry(p, week_ago)).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_default()).collect()
    })
}

/// A temp entry's size, when nothing in it is younger than `week_ago` (given up at its first
/// young file, or at anything it can't read: what can't be seen is never cleared).
fn old_entry(path: &Path, week_ago: SystemTime) -> Option<(PathBuf, u64)> {
    let mut size = 0;
    for entry in walkdir::WalkDir::new(path) {
        let meta = entry.ok()?.metadata().ok()?;
        if meta.modified().ok()? >= week_ago {
            return None;
        }
        if meta.is_file() {
            size += meta.len();
        }
    }
    Some((path.to_path_buf(), size))
}

/// What "free up some space" measured, for his yes (measuring again kept him waiting twice).
static MEASURED: std::sync::Mutex<Option<(std::time::Instant, Vec<(PathBuf, u64)>)>> = std::sync::Mutex::new(None);

/// What the Recycle Bin (KDE's Trash) holds.
fn bin_size() -> u64 {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
        let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
        // SAFETY: no root (every drive's bin) and a struct carrying its own size, as the API requires.
        unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.map_or(0, |_| u64::try_from(info.i64Size).unwrap_or(0))
    }
    #[cfg(not(windows))]
    crate::disk_map::recycle_bin('/').unwrap_or(0)
}

fn empty_bin() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND};
        // SAFETY: no window, no root (every drive's bin), plain flags.
        unsafe { SHEmptyRecycleBinW(HWND(0), PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }.map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let trash = crate::apps::home_dir().ok_or("no home folder")?.join(".local/share/Trash");
        for part in ["files", "info"] {
            for entry in std::fs::read_dir(trash.join(part)).into_iter().flatten().flatten() {
                let path = entry.path();
                let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            }
        }
        let _ = std::fs::remove_file(trash.join("directorysizes"));
        Ok(())
    }
}

const BIN: &str = if cfg!(windows) { "the Recycle Bin" } else { "the Trash" };

async fn free_space(args: &Value) -> Result<String, String> {
    let what = args["what"].as_str().unwrap_or("both").to_string();
    let (temp_on, bin_on) = (what != "bin" && cfg!(windows), what != "temp");
    if !temp_on && !bin_on {
        return Ok(say("Linux clears its temp files itself.", "Linux clears its temp files at each restart, Sir: there's nothing for me to do."));
    }
    let confirmed = args["confirmed"].as_bool().unwrap_or(false);
    let measured = confirmed.then(|| MEASURED.lock().unwrap_or_else(|e| e.into_inner()).take()).flatten().filter(|(at, _)| at.elapsed() < Duration::from_secs(60)).map(|(_, old)| old);
    let (old, bin) = tokio::task::spawn_blocking(move || (if temp_on { measured.unwrap_or_else(old_temp) } else { Vec::new() }, if bin_on { bin_size() } else { 0 })).await.map_err(|e| e.to_string())?;
    let temp: u64 = old.iter().map(|(_, size)| size).sum();
    if temp + bin == 0 {
        return Ok(say("Nothing to clear.", format!("There's nothing to clear, Sir: {} empty already.", if temp_on && bin_on { format!("the old temp files are gone and {BIN} is") } else if bin_on { format!("{BIN} is") } else { "the old temp files are".to_string() })));
    }
    let size = crate::disk_map::spoken_size;
    if !confirmed {
        if temp_on {
            *MEASURED.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), old));
        }
        let mut parts = Vec::new();
        if temp > 0 {
            parts.push(format!("your old temp files hold {}", size(temp)));
        }
        if bin > 0 {
            parts.push(if temp > 0 { format!("{BIN} {}", size(bin)) } else { format!("{BIN} holds {}", size(bin)) });
        }
        let order = match (temp > 0, bin > 0) {
            (true, true) => "the temp files and the recycle bin",
            (true, false) => "the temp files",
            _ if cfg!(windows) => "the recycle bin",
            _ => "the trash",
        };
        crate::hud_lines::offer(&format!("empty {order} for good"));
        let line = format!("{}, Sir. Shall I empty {} for good?", crate::kit_voice::capitalised(&crate::briefing::join_and(&parts)), if temp > 0 && bin > 0 { "them" } else { "it" });
        return Ok(say(&line, &line));
    }
    if tied() {
        return Ok(not_in_a_test(&format!("Would free {}", size(temp + bin))));
    }
    let freed = tokio::task::spawn_blocking(move || {
        let mut freed = 0;
        for (path, bytes) in old {
            if if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) }.is_ok() {
                freed += bytes;
            }
        }
        if bin > 0 && empty_bin().is_ok() {
            freed += bin;
        }
        freed
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(say(format!("Freed {}.", size(freed)), format!("Done, Sir: {} freed.", size(freed))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(said: &str) -> Value {
        let s = crate::intents::normalize_phrase(said);
        command(&s, said).unwrap_or_else(|| panic!("{said} → {s}"))
    }

    /// Sir chose them on 2026-11-22: each order in his words (English and German), and what is
    /// not one of them stays elsewhere.
    #[test]
    fn his_file_orders_are_known_by_their_words() {
        assert_eq!(order("Rename this to Exam notes."), json!({"action": "rename", "name": "Exam notes"}));
        assert_eq!(order("JAI, rename the selected file to Max's Report"), json!({"action": "rename", "name": "Max's Report"}));
        assert_eq!(order("Benenne das in Prüfungsnotizen um"), json!({"action": "rename", "name": "Prüfungsnotizen"}));
        for said in ["Zip these files", "zip it up", "compress these files", "make a zip of these", "Pack die Dateien zusammen"] {
            assert_eq!(order(said)["action"], "zip", "{said}");
        }
        for said in ["Unzip this", "extract it here", "Entpacke das"] {
            assert_eq!(order(said)["action"], "unzip", "{said}");
        }
        for said in ["Make this picture smaller", "shrink these photos", "compress this image", "Mach das Bild kleiner"] {
            assert_eq!(order(said)["action"], "shrink", "{said}");
        }
        assert_eq!(order("Convert this to JPG"), json!({"action": "convert", "to": "jpg"}));
        assert_eq!(order("Make my last screenshot smaller"), json!({"action": "shrink", "shot": "last"}));
        assert_eq!(order("Rename the last screenshot to Map"), json!({"action": "rename", "name": "Map", "shot": "last"}));
        assert_eq!(order("Rename this to salt and pepper"), json!({"action": "rename", "name": "salt and pepper"}));
        assert!(command("rename this to map and open it", "Rename this to map and open it").is_none(), "two orders");
        assert!(command("zip folder out of range", "zip directory out of range").is_none(), "what an error says");
        for (said, folder) in [("What are my biggest files?", Value::Null), ("Show me my biggest files", Value::Null), ("Which files take up the most space?", Value::Null), ("the largest files in my downloads", json!("downloads")), ("Zeig mir die größten Dateien", Value::Null)] {
            assert_eq!(order(said), json!({"action": "largest_files", "folder": folder}), "{said}");
        }
        for (said, folder) in [("Zip my school folder", "school"), ("zip the folder Holiday Pictures", "Holiday Pictures")] {
            assert_eq!(order(said), json!({"action": "zip", "folder": folder}), "{said}");
        }
        assert_eq!(order("Convert this screenshot to JPG"), json!({"action": "convert", "to": "jpg", "shot": "this"}));
        assert_eq!(order("save these pictures as webp"), json!({"action": "convert", "to": "webp"}));
        for said in ["Unzip my last download", "extract the latest zip", "unpack what I just downloaded", "Entpacke den letzten Download"] {
            assert_eq!(order(said), json!({"action": "unzip", "last": true}), "{said}");
        }
        for (said, folder) in [("How big is my downloads folder?", "downloads"), ("How much space do my videos take up?", "videos"), ("How large are my pictures", "pictures"), ("Wie groß ist mein Download-Ordner?", "download")] {
            assert_eq!(order(said), json!({"action": "folder_size", "folder": folder}), "{said}");
        }
        for (said, folder) in [
            ("What's the largest folder in my downloads folder?", "downloads"),
            ("Which folder in my documents is the biggest?", "documents"),
            ("Which folder takes the most space in my videos?", "videos"),
            ("Welcher Ordner in meinen Downloads ist der größte?", "downloads"),
        ] {
            assert_eq!(order(said), json!({"action": "largest_folder", "folder": folder}), "{said}");
        }
        let root = std::env::temp_dir().join(format!("jai_weigh_{}", std::process::id()));
        for (name, bytes) in [("Small", 10), ("Large", 5000), ("Middle", 700)] {
            std::fs::create_dir_all(root.join(name).join("deep")).unwrap();
            std::fs::write(root.join(name).join("deep/file"), vec![0u8; bytes]).unwrap();
        }
        let (found, all) = by_weight(&root, std::time::Instant::now() + Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((found.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), all), (vec!["Large", "Middle", "Small"], true));
        for (said, ask, folder) in [
            ("What's in this folder?", "inside", Value::Null), ("How many files are here?", "inside", Value::Null), ("How big is this folder?", "size", Value::Null),
            ("What's the biggest file in this folder?", "biggest", Value::Null), ("Which file here is the biggest?", "biggest", Value::Null), ("Show me the newest file in Downloads", "newest", json!("downloads")),
            ("What's the newest file here?", "newest", Value::Null), ("Was ist in diesem Ordner?", "inside", Value::Null), ("Was ist die größte Datei hier?", "biggest", Value::Null),
        ] {
            assert_eq!(order(said), json!({"action": "folder_here", "ask": ask, "folder": folder}), "{said}");
        }
        let dir = std::env::temp_dir().join(format!("jai-seen-in-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("big.bin"), [0u8; 900]).unwrap();
        std::fs::write(dir.join("small.txt"), "a").unwrap();
        std::fs::write(dir.join(".hidden"), [0u8; 5000]).unwrap();
        std::fs::File::options().write(true).open(dir.join("big.bin")).unwrap().set_modified(SystemTime::now() - Duration::from_secs(900)).unwrap();
        #[cfg(not(windows))]
        for (title, name) in [("Example Folder — Dolphin", Some("Example Folder")), ("/srv/data — Dolphin", Some("/srv/data")), ("Example - Dolphin", Some("Example")), ("Example Page — Firefox", None), ("Dolphin", None)] {
            assert_eq!(folder_in_title(title), name, "{title}");
        }
        let (files, folders, biggest, newest) = seen_in(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((files, folders, name_of(&biggest.unwrap().1), name_of(&newest.unwrap().1)), (2, 1, "big.bin".into(), "small.txt".into()));
        assert_eq!(order("Show me my screenshots"), json!({"action": "screenshots"}));
        assert_eq!(order("Open my screenshots folder"), json!({"action": "screenshots"}));
        assert_eq!(order("Delete the last screenshot"), json!({"action": "trash_screenshot"}));
        for said in ["Delete everything in my downloads folder", "empty my downloads folder", "Lösche alles in meinem Downloadordner"] {
            assert_eq!(order(said), json!({"action": "empty_downloads"}), "{said}");
            assert!(only_looks(&order(said)), "he asks first");
        }
        assert_eq!(command("show me the last screenshot", "show me the last screenshot"), None, "a picture");
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("inner")).unwrap();
        std::fs::write(folder.path().join("a.txt"), [0; 10]).unwrap();
        std::fs::write(folder.path().join("inner/b.txt"), [0; 30]).unwrap();
        let later = std::time::Instant::now() + Duration::from_secs(60);
        assert_eq!(weigh(folder.path(), later), (40, 2, Some((30, folder.path().join("inner/b.txt"))), true));
        assert_eq!(order("Wandle das in ein PNG um"), json!({"action": "convert", "to": "png"}));
        assert_eq!(order("Print this"), json!({"action": "print", "copies": 1}));
        assert_eq!(order("print it twice"), json!({"action": "print", "copies": 2}));
        assert_eq!(order("print 3 copies of this"), json!({"action": "print", "copies": 3}));
        assert_eq!(order("Drucke das zweimal aus"), json!({"action": "print", "copies": 2}));
        for said in ["Copy the path of this", "copy the path", "copy the full path of these files", "Kopiere den Pfad"] {
            assert_eq!(order(said), json!({"action": "copy_path"}), "{said}");
        }
        assert_eq!(order("Make a new folder called Exams"), json!({"action": "new_folder", "name": "Exams"}));
        assert_eq!(order("create a new folder here"), json!({"action": "new_folder", "name": ""}));
        assert_eq!(order("make a new folder called school on the desktop"), json!({"action": "new_folder", "name": "school", "at": "desktop"}));
        assert_eq!(order("new folder on the desktop called games"), json!({"action": "new_folder", "name": "games", "at": "desktop"}));
        assert_eq!(order("create a new folder on my desktop"), json!({"action": "new_folder", "name": "", "at": "desktop"}));
        assert_eq!(order("open the pdf I just downloaded"), json!({"action": "last_download", "reveal": false, "kind": "pdf"}));
        assert_eq!(order("open the newest file in my documents"), json!({"action": "last_download", "reveal": false, "kind": "", "at": "documents"}));
        assert_eq!(order("show me the latest picture in my downloads"), json!({"action": "last_download", "reveal": false, "kind": "picture", "at": "downloads"}));
        assert_eq!(video_command("lets watch a movie"), Some(json!({"action": "play_video", "ask": ""})));
        for not in ["spiel das video ab", "open video clip", "open the video editor", "play the video again"] {
            assert_eq!(video_command(not), None, "{not}");
        }
        assert_eq!(video_command("play a movie on my second screen"), Some(json!({"action": "play_video", "ask": " on my second screen"})));
        let video = |said: &str| video_command(&crate::intents::normalize_phrase(said));
        assert_eq!(video("Play the video holiday on my second screen"), Some(json!({"action": "play_video", "name": "holiday", "monitor": 2})));
        assert_eq!(video("Play the movie Interstellar"), Some(json!({"action": "play_video", "name": "interstellar"})));
        assert_eq!(video("Play holiday.mp4"), Some(json!({"action": "play_video", "name": "holiday.mp4"})));
        assert_eq!(video("Play the newest video in my downloads"), Some(json!({"action": "play_video", "folder": "downloads"})));
        assert_eq!(video("Spiel das Video Urlaub ab"), Some(json!({"action": "play_video", "name": "urlaub"})));
        assert_eq!(video("Watch my latest video"), Some(json!({"action": "play_video", "folder": "videos"})));
        for not in ["play the video again", "play the video at double speed", "play the video about trains", "open the video player", "play the movie soundtrack of Dune", "play the video on YouTube", "play a video", "play the video", "play my last clip", "start the video call with Max", "play the video from the start", "play the video in full screen"] {
            assert_eq!(video(not), None, "{not}");
        }

        assert_eq!([of_kind("Report.PDF", "pdf"), of_kind("setup.zip", "pdf"), of_kind("setup.zip", "zip"), of_kind("notes", ""), of_kind("notes", "image")], [true, false, true, true, false]);
        assert_eq!(order("open the file I downloaded yesterday"), json!({"action": "last_download", "reveal": false, "when": "yesterday"}));
        assert_eq!(order("Erstelle einen neuen Ordner namens Ferien"), json!({"action": "new_folder", "name": "Ferien"}));
        assert_eq!(order("Open what I just downloaded"), json!({"action": "last_download", "reveal": false}));
        assert_eq!(order("Show my last download"), json!({"action": "last_download", "reveal": true}));
        for said in ["What did I just download?", "What was my last download?", "Was habe ich gerade heruntergeladen?"] {
            assert_eq!(order(said), json!({"action": "last_download", "tell": true}), "{said}");
            assert!(only_looks(&order(said)), "{said}");
        }
        assert_eq!(order("What did I download yesterday?"), json!({"action": "last_download", "tell": true, "when": "yesterday"}));
        assert_eq!(order("öffne meinen letzten Download"), json!({"action": "last_download", "reveal": false}));
        assert_eq!(order("Open the document I had open yesterday"), json!({"action": "recent", "when": "yesterday", "open": true, "kind": "document"}));
        assert_eq!(order("What did I work on this morning?"), json!({"action": "recent", "when": "morning", "open": false, "kind": ""}));
        assert_eq!(order("show my recent files"), json!({"action": "recent", "when": "", "open": false, "kind": ""}));
        assert_eq!(order("Woran habe ich gestern gearbeitet?"), json!({"action": "recent", "when": "yesterday", "open": false, "kind": ""}));
        assert_eq!(order("Free up some space"), json!({"action": "free_space", "what": "both"}));
        assert_eq!(order("empty the recycle bin"), json!({"action": "free_space", "what": "bin"}));
        assert_eq!(order("clear my temp files"), json!({"action": "free_space", "what": "temp"}));
        assert_eq!(order("Leere den Papierkorb"), json!({"action": "free_space", "what": "bin"}));
        assert_eq!(order("Mach etwas Platz frei"), json!({"action": "free_space", "what": "both"}));
        // His yes to the offer: the order it holds, confirmed.
        assert_eq!(order("empty the temp files and the recycle bin for good"), json!({"action": "free_space", "what": "both", "confirmed": true}));
        assert!(only_looks(&order("what did I work on yesterday")) && only_looks(&order("free up some space")));
        assert!(!only_looks(&order("open the file I had open today")) && !only_looks(&order("empty the recycle bin for good")));
        for other in ["make it smaller", "make this window smaller", "print screen", "show the QR code", "what was I working on", "where was I", "rename the protocol to morning", "open the file I had open with Max", "how can I free up some space", "copy that", "Mach Platz"] {
            let s = crate::intents::normalize_phrase(other);
            assert_eq!(command(&s, other), None, "{other}");
        }
    }

    /// "Find duplicate files in my Downloads" in both tongues, the folder as he said it; it only
    /// reads (a question may ask for it), and it lands on the file helper on the whole fast path.
    #[test]
    fn duplicates_are_looked_for_where_he_says() {
        let dup = |folder: &str, photos: bool| json!({"action": "duplicates", "folder": folder, "photos": photos});
        assert_eq!(order("Find duplicate files in my Downloads"), dup("my Downloads", false));
        assert_eq!(order("find duplicate photos in my Pictures folder."), dup("my Pictures folder", true));
        assert_eq!(order("Look for duplicates in Documents"), dup("Documents", false));
        assert_eq!(order("Are there any duplicate files in my downloads?"), dup("my downloads", false));
        assert_eq!(order("find double files"), dup("", false));
        assert_eq!(order("Finde doppelte Dateien in Downloads"), dup("Downloads", false));
        assert_eq!(order("Such doppelte Fotos in meinen Bildern"), dup("meinen Bildern", true));
        assert_eq!(order("Finde Duplikate auf dem Schreibtisch"), dup("dem Schreibtisch", false));
        assert!(only_looks(&order("find duplicate files")));
        for said in ["find the file I had open", "duplicate this window", "find my files"] {
            assert_ne!(command(&crate::intents::normalize_phrase(said), said).map(|a| a["action"].clone()), Some(json!("duplicates")), "{said}");
        }
        for said in ["Find duplicate files in my Downloads", "Jay, find duplicate photos in my Pictures", "Finde doppelte Dateien in Downloads", "are there duplicate files in my documents?"] {
            let routed = crate::phrasings::route(&crate::wake::canon(said));
            assert_eq!(routed.as_ref().map(|(name, args)| (name.as_str(), args["action"].as_str())), Some(("file_helper", Some("duplicates"))), "{said}");
        }
    }

    /// The pieces that need no file manager: addresses, names, spans and the recent files' list.
    #[test]
    fn names_places_and_times_are_worked_out() {
        #[cfg(windows)]
        {
            assert_eq!(path_of_url("file:///C:/Users/Max%20Mustermann/Downloads"), Some(PathBuf::from("C:\\Users\\Max Mustermann\\Downloads")));
            assert_eq!(path_of_url("file://server/share/Exams"), Some(PathBuf::from("\\\\server\\share\\Exams")));
        }
        assert_eq!(path_of_url("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), None);
        assert_eq!(new_name(Path::new("Report.pdf"), "Exam notes"), Ok("Exam notes.pdf".to_string()));
        assert_eq!(new_name(Path::new("Report.pdf"), "exam.PDF"), Ok("exam.PDF".to_string()));
        assert_eq!(new_name(Path::new("Makefile"), "Rules"), Ok("Rules".to_string()));
        assert!(new_name(Path::new("a.txt"), "a/b").is_err() && new_name(Path::new("a.txt"), "..").is_err() && new_name(Path::new("a.txt"), " ").is_err());
        assert_eq!(copies("twice"), 2);
        assert_eq!(copies("in 4 copies"), 4);
        assert_eq!(copies("99 times"), 10);
        assert_eq!(recent_name("Report.docx.lnk").as_deref(), Some("Report.docx"));
        assert_eq!(recent_name("JAI Plans.txt.lnk").as_deref(), Some("JAI Plans.txt"));
        for folder in ["Downloads.lnk", "J.A.I.lnk", "Notes.txt"] {
            assert_eq!(recent_name(folder), None, "{folder}");
        }
        assert!(finished_download("Setup.exe") && !finished_download("Setup.exe.crdownload") && !finished_download("desktop.ini"));
        let zip = zip_args(Path::new("out.zip"), &[PathBuf::from("dir/a.txt"), PathBuf::from("other/b")]);
        assert_eq!(zip, ["-a", "-c", "-f", "out.zip", "-C", "dir", "a.txt", "-C", "other", "b"].map(OsString::from));

        let xbel = r#"<xbel><bookmark href="file:///home/max/Exam%20notes.odt" added="2026-11-21T08:00:00Z" modified="2026-11-22T08:30:00Z" visited="2026-11-22T08:30:00Z"></bookmark><bookmark href="file:///home/max/photo.png" added="2026-11-20T08:00:00Z" modified="2026-11-21T15:00:00Z" visited="x"></bookmark></xbel>"#;
        let files = xbel_files(xbel);
        assert_eq!(files.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Exam notes.odt", "photo.png"]);
        let at = |d: u32, h: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, 0, 0).unwrap();
        let mine = |name: &str, at: NaiveDateTime| Recent { name: name.to_string(), open: PathBuf::from(name), at };
        let list = vec![mine("Exam.docx", at(22, 9)), mine("Holiday.png", at(22, 14)), mine("Old.pdf", at(21, 20)), mine("Ancient.txt", at(10, 9))];
        let now = at(22, 16);
        let names = |when: &str, kind: &str| opened_in(list.clone(), when, kind, now).into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names("morning", ""), ["Exam.docx"]);
        assert_eq!(names("today", ""), ["Exam.docx", "Holiday.png"]);
        assert_eq!(names("yesterday", "document"), ["Old.pdf"]);
        assert_eq!(names("", "picture"), ["Holiday.png"]);
        assert_eq!(names("", ""), ["Exam.docx", "Holiday.png", "Old.pdf"]);
    }

    /// A smaller copy and a converted one land beside the original; a picture with see-through
    /// parts stays a PNG.
    #[test]
    fn a_picture_is_shrunk_and_converted_beside_itself() {
        let dir = std::env::temp_dir().join(format!("kit_files_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("Photo.png");
        image::RgbImage::from_fn(400, 200, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])).save(&photo).unwrap();
        let small = picture_copy(&photo, None).unwrap();
        assert_eq!(name_of(&small), "Photo (small).jpg");
        assert_eq!(image::image_dimensions(&small).unwrap(), (200, 100));
        assert_eq!(name_of(&picture_copy(&photo, None).unwrap()), "Photo (small) (2).jpg", "never over an earlier copy");
        let webp = picture_copy(&photo, Some("webp")).unwrap();
        assert_eq!((name_of(&webp), image::image_dimensions(&webp).unwrap()), ("Photo.webp".to_string(), (400, 200)));
        let clear = dir.join("Logo.png");
        image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 212, 0, 0])).save(&clear).unwrap();
        assert_eq!(name_of(&picture_copy(&clear, None).unwrap()), "Logo (small).png");
        assert!(picture_copy(&dir.join("missing.png"), None).is_err());
        // A temp entry counts as old only when nothing in it is younger than the line.
        let later = SystemTime::now() + Duration::from_secs(3600);
        let total: u64 = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.metadata().unwrap().len()).sum();
        assert_eq!(old_entry(&dir, later), Some((dir.clone(), total)));
        assert_eq!(old_entry(&dir, SystemTime::UNIX_EPOCH + Duration::from_secs(1)), None, "a young file keeps the whole folder");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
