//! His lists by word: the shopping list, the to-do list, and any list he names himself ("my
//! packing list"). Each is a checklist on his panel (`widgets`); only the sentences are read here.

use crate::intents::Intent;
use crate::pattern::{re, Regex};
use crate::widgets::{DynamicWidgetSpec, WidgetKind};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// A list in a sentence, by its whole name; `title` says whether it is one of his.
const LIST: &str = r"(?:(?:the|my|our|this|that|die|meine|meiner|der|dieser|den|meinen) )?(?:new |old )?(?P<list>shopping-list|todo-list|resolutions-list|checklist|(?:[\w-]+ ){0,3}list|(?:\w+ )?[\w-]*liste)(?: (?:for|from) (?:today|tomorrow|this week|tonight)| today| right now| so far| at the moment)?";
/// One item of a list by its place: "the last item", "the second one", "item 3", "der letzte Punkt".
const PLACE: &str = r"(?:(?:the|my|den|das|der|die) )?(?:(?P<nth>last|latest|final|first|top|second|third|fourth|fifth|letzten?|letzter|ersten?|erster|zweiten?|dritten?)(?: (?:one|item|entry|thing|point|task|eintrag|punkt|ding))?|(?:item|number|entry|point|task|punkt|nummer|eintrag)(?: number)? (?P<number>\d{1,2}))";

/// The sentence with his everyday lists by one name each: "the list of things I need to buy"
/// and "my grocery list" are the shopping list. (A screen's resolutions are no list.)
fn by_one_name(s: &str) -> String {
    static NAMES: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
        [
            (re(r"^(?:my|one of my) (?:new years? )resolutions? (?:is|are|for (?:the new|next|this) year (?:is|are)) (?:to )?(?P<what>.+)$|^mein (?:neujahrs)?vorsatz (?:fürs neue jahr )?ist (?P<b>.+)$"), "add $what$b to resolutions-list"),
            (re(r"^(?:what (?:are|were)|was sind|wie lauten) (?:(?:my|our|meine|unsere) )?(?:new years? resolutions|resolutions|(?:neujahrs)?vorsätze)(?: for (?:the new|next|this) year| fürs neue jahr)?$"), "whats on resolutions-list"),
            (re(r"\b(?:list (?:of|for|with) (?:(?:my|our|the|meiner?) )?)?(?:new years? resolutions?|(?:my|our) resolutions|(?:neujahrs)?vorsätzen?(?: fürs neue jahr)?)(?: list| liste)?\b"), "resolutions-list"),
            (re(r"\b(?:list (?:of|for|with) (?:the )?(?:things|stuff|what) (?:that )?(?:(?:i|we) (?:still )?(?:need|have|want) )?to (?:buy|get)|list (?:for|of) (?:my |the )?(?:groceries|shopping)|(?:shopping|groc?ery|groceries|food) ?list|einkaufs ?liste|einkaufs ?zettel)\b"), "shopping-list"),
            (re(r"\b(?:list (?:of|for|with) (?:the )?(?:things|stuff|what) (?:that )?(?:(?:i|we) (?:still )?(?:need|have|want) )?to do|(?:to[ -]?do|tasks?) list|to[ -]?dos|to do s|(?:to[ -]?do|aufgaben)[ -]?liste)\b"), "todo-list"),
            (re(r"\b(?:check list|checkliste|(?:current|latest|last|whole|entire|full|following) list)\b"), "list"),
        ]
    });
    NAMES.iter().fold(s.to_string(), |said, (name, one)| name.replace_all(&said, *one).into_owned())
}

/// The title of the list he names. None: it is no list of his ("my friends list", "a list of
/// planets", "my playlist").
fn title(list: &str) -> Option<String> {
    const NO_NAME: &[&str] = &[
        "a", "an", "the", "my", "your", "his", "her", "to", "on", "onto", "of", "from", "in", "into", "for", "and", "it", "this", "that", "these", "which", "what", "whats", "every", "each", "new", "another", "any", "some", "all", "other", "me", "is", "are", "long", "short", "quick", "bullet",
        "numbered", "linked", "set", "drop", "eine", "neue", "die", "der", "auf", "zur", "mit",
        // (Lists of another kind, which other parts of him or his programs keep.)
        "play", "friend", "friends", "contact", "contacts", "black", "white", "block", "blocked", "ban", "banned", "mailing", "mail", "email", "watch", "wait", "waiting", "reading", "wish", "price", "song", "songs", "music", "album", "albums", "game", "games", "channel", "channels",
        "process", "processes", "program", "programs", "app", "apps", "window", "windows", "file", "files", "folder", "folders", "server", "servers", "command", "commands", "feature", "features", "change", "changes", "update", "updates", "download", "downloads", "alarm", "alarms", "timer",
        "timers", "reminder", "reminders", "note", "notes", "voice", "voices", "speaker", "device", "devices", "error", "bookmark", "bookmarks", "favorite", "favorites", "favourite", "favourites", "startup", "autostart", "protocol", "protocols", "gesture", "gestures", "expense", "expenses",
        "birthday", "birthdays", "member", "members", "homework", "video", "videos", "podcast", "podcasts", "theme", "themes", "model", "models", "news", "event", "events",
    ];
    match list {
        "shopping-list" => return Some("Shopping list".into()),
        "todo-list" => return Some("To-do list".into()),
        "resolutions-list" => return Some("New Year's resolutions".into()),
        // ("The list": the latest one, or a first one.)
        "list" | "liste" | "checklist" => return Some(ANY.into()),
        _ => {}
    }
    let name = list.strip_suffix(" list").or_else(|| list.strip_suffix("liste"))?.trim();
    // ("Play that list", "a wunschliste": no name, or Steam's.)
    (!name.is_empty() && !matches!(name, "wunsch" | "freundes" | "spiel" | "titel" | "abspiel" | "warte" | "kontakt" | "preis") && !name.split_whitespace().any(|w| NO_NAME.contains(&w) || w.ends_with("-list"))).then(|| crate::pim::capitalise(list))
}

/// A list named in a message ("send Max my shopping list") as its text: what is still open on it.
pub fn as_message(widgets: &[DynamicWidgetSpec], said: &str) -> Option<String> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:the|my|our|die|meine|unsere)\s+((?:[\w-]+\s+){0,2}?[\p{L}-]*list(?:e)?)$"));
    let asked = title(&by_one_name(&NAMED.captures(said.trim())?[1].to_lowercase()))?;
    widgets.iter().rev().find_map(|widget| match &widget.kind {
        crate::widgets::WidgetKind::Checklist { items } if asked == ANY || widget.title.eq_ignore_ascii_case(&asked) => {
            let open: Vec<String> = items.iter().filter(|item| !item.done).map(|item| format!("- {}", item.text)).collect();
            (!open.is_empty()).then(|| format!("{}:\n{}", widget.title, open.join("\n")))
        }
        _ => None,
    })
}

/// "The list", when he does not say which.
const ANY: &str = "Checklist";

/// The title of a list he names himself: "party" is his "Party list".
fn called(name: &str) -> String {
    let name = name.trim_start_matches("the ").trim_start_matches("my ");
    let lower = name.to_lowercase();
    let name = if lower.ends_with("list") || lower.ends_with("liste") { name.to_string() } else { format!("{name} list") };
    title(&by_one_name(&name.to_lowercase())).filter(|title| title == "Shopping list" || title == "To-do list").unwrap_or_else(|| crate::pim::capitalise(&name))
}

/// The list `title` as `create_or_update_widget` finds it. `start`: it begins one where there is none.
fn target(title: &str, start: bool) -> Value {
    match (title, start) {
        (ANY, true) => json!({ "id": "checklist", "default_type": "Checklist" }),
        (ANY, false) => json!({ "id": "checklist" }),
        (title, true) => json!({ "type": "Checklist", "title": title }),
        (title, false) => json!({ "id": title }),
    }
}

/// "Eggs, bread and some butter", as checklist items.
fn items(list: &str) -> Vec<Value> {
    static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s*[,;&]\s*(?:and\s+|und\s+)?|\s+(?:and|und)\s+"));
    static SOME: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:also|some|and|auch|noch|etwas)\s+)+"));
    // ("Mac and cheese", "salt and vinegar crisps": one thing. So is "call mum and dad", "Oma und Opa anrufen", "wash and iron the shirts".)
    static PAIR: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(mac(?:aroni)?|fish|peanut butter|salt|cheese|sour cream|black|rock|half|cookies|gin|rum|sweet|nuts|arts) and ",
            r"(cheese|chips|jelly|vinegar (?:crisps|chips)|onion (?:crisps|chips|dip)|white \S+|roll|half|cream|tonic|coke|sour \S+|bolts|crafts)\b"
        ))
    });
    const PAIRS: &str = "mac and cheese|macaroni and cheese|fish and chips|peanut butter and jelly|salt and vinegar|cheese and onion|sour cream and onion|black and white|rock and roll|half and half|cookies and cream|gin and tonic|rum and coke|sweet and sour|nuts and bolts|arts and crafts";
    static ONE_TASK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:wash|dry|clean|cut|print|sign|scan|sort) and (?:iron|fold|dry|sign|send|print|put away|cook|file|pack) .+|(?:call|text|visit|e?mail|ask|invite|thank|meet|pick up|message) \S+ and (?:dad|mum|mom|grandma|grandpa)",
            r"|\S+ und \S+ (?:anrufen|besuchen|fragen|einladen|schreiben|abholen|treffen|gratulieren))$"
        ))
    });
    if ONE_TASK.is_match(list.trim()) {
        return vec![json!({ "text": list.trim() })];
    }
    let list = PAIR.replace_all(list, |c: &regex::Captures| if PAIRS.split('|').any(|pair| c[0].to_lowercase().starts_with(pair)) { format!("{}\u{1}{}", &c[1], &c[2]) } else { c[0].to_string() });
    SEPARATOR.split(&list).map(|item| SOME.replace(item.trim(), "").trim().replace('\u{1}', " and ")).filter(|item| !item.is_empty()).map(|item| json!({ "text": item })).collect()
}

/// A sentence about one of his lists. `s`: normalised; `text`: as he said it (an item keeps his
/// own capitals and commas).
pub fn command(s: &str, text: &str) -> Option<Intent> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(r"list|to[ -]?do|groceries|zettel|buy|kaufen|resolution|vorsatz|vorsätze|\b(?:check|tick|cross|mark|hake?|streiche?|uncheck|untick|unmark)\b"));
    if !ABOUT.is_match(s) {
        return None;
    }
    let said = by_one_name(s);
    let s = said.as_str();
    let widget = |mut list: Value, key: &str, what: Value| {
        list[key] = what;
        Some(Intent::Tool { name: "create_or_update_widget", args: list })
    };
    let notebook = |args: Value| Some(Intent::Tool { name: "notebook", args });
    let list_of = |c: &regex::Captures| c.name("list").map_or_else(|| Some(ANY.to_string()), |list| title(list.as_str()));
    let written = |what: &str| crate::intents::as_written(text, s.split_whitespace().next().unwrap_or(""), what);

    // "What lists do I have?", "show me all my lists", "how many lists do I have?"
    static LISTS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:what|which|how many)(?: \w+)? lists (?:do i have|have i got|are there|exist)(?: \w+)?|(?:do i have|are there|have i got) any(?: \w+)? lists|what are (?:all )?(?:my|the)(?: \w+)? lists|(?:(?:show|give|tell|read|list)(?: me)? )(?:all )?(?:of )?(?:my |the )?(?:available |current |existing |saved )?lists(?: to me| i have)?|(?:welche|wie viele) listen (?:habe ich|gibt es)|(?:zeig|zeige)(?: mir)? (?:alle )?(?:meine )?listen)$")
    });
    if LISTS.is_match(s) {
        return notebook(json!({ "action": "lists" }));
    }
    // "What's on my shopping list?", "read me the to-do list", "what do I need to buy?"
    static READ: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:(?:(?:tell|show|read) me )?(?:whats|what is|what else is|what do i (?:still )?have|what have i got|what did i put|what (?:items|things|tasks) (?:are|do i have)|which (?:items|things|tasks) are|is (?:there )?(?:anything|something)|do i have (?:anything|something)|have i got anything|anything)(?: else)?(?: still| left| already| down)* on|(?:read|tell|show|give|repeat|recite|say|check|see|view|display|pull up|bring up|let)(?: me)?(?: (?:see|hear|know|back|out|through))*(?: (?:whats on|the (?:items|contents|things|tasks) (?:on|of|in)))?|was (?:steht|ist)(?: (?:noch|alles|so|denn))* auf|(?:lies|zeig|zeige)(?: mir)?|(?:i )?(?:need|want) to (?:see|check|hear)|whats|what is) {LIST}(?: (?:vor|back|out|aloud|out loud|to me|back to me|an|again))*$"))
    });
    // "Do I have a packing list?": what is on it, or that there is none.
    static THERE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:do i have|have i got|is there|habe ich|gibt es) (?:already |schon )?(?:an? |any |eine )?{LIST}(?: already| yet)?$")));
    if let Some(list) = THERE.captures(s).and_then(|c| list_of(&c)).filter(|list| list != ANY) {
        return notebook(json!({ "action": "list", "list": list }));
    }
    static TO_BUY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what do (?:i|we) (?:still )?(?:need|have) to (?:buy|get from the (?:shop|store|supermarket))|was (?:muss|soll) ich (?:noch )?(?:ein)?kaufen)$"));
    if TO_BUY.is_match(s) {
        return notebook(json!({ "action": "list", "list": "Shopping list" }));
    }
    if let Some(c) = READ.captures(s) {
        let list = list_of(&c)?;
        // ("Show me the list": what he has just been told may be meant.)
        let his = list != ANY || [" on ", " auf ", "my ", "meine", "contents", "items"].iter().any(|said| s.contains(said)) || s.starts_with("read ");
        return if his { notebook(json!({ "action": "list", "list": list })) } else { None };
    }
    // "How many things are on my shopping list?"
    static COUNT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:how many (?:items|things|entries|tasks|points) (?:are|do i have|have i got|are there)|wie viele (?:sachen|dinge|punkte|einträge) (?:stehen|sind))(?: still| left| noch)* (?:on|auf) {LIST}$")));
    if let Some(c) = COUNT.captures(s) {
        return notebook(json!({ "action": "list", "list": list_of(&c)?, "count": true }));
    }
    // "Is milk on my shopping list?", "did I put eggs on the list?"
    static HAS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:is|are|do i have|have i got|did i (?:put|add|write)|have i (?:put|added|written)|ist|sind|steht|stehen|habe ich)(?: there)? (?P<item>.+?)(?: already| still| schon| noch)* (?:on|to|down on|onto|auf) {LIST}(?: already| gesetzt| geschrieben)?$")));
    if let Some(c) = HAS.captures(s).filter(|c| !["it", "that", "them", "this", "this one"].contains(&&c["item"])) {
        return notebook(json!({ "action": "list", "list": list_of(&c)?, "item": bare(&written(&c["item"])) }));
    }
    // "Make a list called party", "new list named weekend".
    static CALLED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:make|create|start|add|begin|set up|open|erstelle|erstell|mach|mache|leg|lege)(?: me| mir)? )?(?:a |an |another |eine |the )?(?:new |empty |neue )?(?:list|liste|checklist|todo-list|shopping-list) (?:called|named|titled|by the name of|namens|mit dem namen) (?P<name>.+)$")
    });
    if let Some(c) = CALLED.captures(s) {
        return Some(Intent::Tool { name: "create_or_update_widget", args: target(&called(&crate::intents::as_written(text, "", &c["name"])), true) });
    }
    // "Make a shopping list with milk and eggs", "start a packing list", "make a list with …".
    static NEW: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:add|make|create|start|put up|give me|set up|write|begin|open|erstelle|erstell|mach|mache|leg|lege|schreib|schreibe|starte|öffne|new|neue)(?: me| mir)?(?: (?:a|an|another|my|the|this weeks|our|eine|meine|die))?(?: new| neue| empty| leere)? (?P<list>shopping-list|todo-list|resolutions-list|checklist|(?:[\w-]+ ){0,3}list|[\w-]+liste)(?: (?P<how>with|of|containing|for|saying|mit|für) (?P<items>.+?))?(?: an)?$")
    });
    // ("Add milk to the list" begins like one: no title, no new list.)
    if let Some((c, list)) = NEW.captures(s).and_then(|c| title(&c["list"]).map(|list| (c, list))) {
        let everyday = matches!(&c["list"], "shopping-list" | "todo-list" | "checklist");
        let (how, what) = (c.name("how").map_or("", |m| m.as_str()), c.name("items").map_or("", |m| m.as_str()));
        // ("A shopping list for the party" is empty, "for milk and eggs" is not.)
        let occasion = how == "for" && ["the ", "a ", "my ", "our ", "next ", "tomorrow", "this "].iter().any(|start| what.starts_with(start)) && !what.contains(" and ");
        // ("A packing list for my trip", "a list of all planets", "a list with the best films" are
        // to be thought of: the model's. A bare "make a list" lacks its name: `missing`.)
        let to_think_of = !matches!(how, "with" | "containing" | "saying" | "mit") || ["the ", "all ", "every ", "top ", "some ", "ten ", "five ", "twenty ", "good ", "best ", "names ", "your ", "ideas "].iter().any(|start| what.starts_with(start)) || what.starts_with(|c: char| c.is_ascii_digit());
        if !everyday && (!what.is_empty() && to_think_of || what.is_empty() && list == ANY) {
            return None;
        }
        let mut args = json!({ "type": "Checklist", "title": list });
        if !occasion && !what.is_empty() {
            args["add_items"] = json!(items(&crate::intents::as_written(text, how, what)));
        }
        return Some(Intent::Tool { name: "create_or_update_widget", args });
    }
    // "Add milk to my shopping list", "update my grocery list with milk".
    static ADD: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            re(&format!(r"^(?:add|put|write|stick|note|jot|setz|setze|schreib|schreibe|füg|füge|pack|nimm)(?: down)? (?P<item>.+) (?:to|on|onto|in|down on|auf|zur|zu|an) {LIST}(?: hinzu| drauf)?$")),
            re(&format!(r"^(?:update|extend) {LIST} with (?P<item>.+)$")),
        ]
    });
    if let Some(c) = ADD.iter().find_map(|add| add.captures(s)) {
        let what = &c["item"];
        // ("Something": he is asked what, `missing`. A song goes to a playlist.)
        let nothing = matches!(what, "it" | "this" | "that" | "them" | "das" | "es" | "sie" | "something" | "an item" | "a new item" | "one more thing" | "etwas" | "was") || ["this song", "this track", "that song", "this video", "this page"].contains(&what);
        return if nothing { None } else { widget(target(&list_of(&c)?, true), "add_items", json!(items(&written(what)))) };
    }
    // "Check off milk", "tick eggs off the list", "mark bread as done", "hak Milch ab".
    static DONE: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        [
            re(&format!(r"^(?:check off|tick off|cross off|mark off) (?P<item>.+?) (?:on|from|in) {LIST}$")),
            re(&format!(r"^(?:check|tick|cross|mark|hak|hake|streich|streiche) (?P<item>.+?) (?:off|ab|durch)(?: (?:on|of|from))? {LIST}$")),
            re(&format!(r"^mark (?P<item>.+?) as (?:done|complete|completed|finished) (?:on|in) {LIST}$")),
            re(r"^(?:check off|tick off|cross off|mark off) (?P<item>.+)$|^(?:check|tick|cross|mark|hak|hake|streich|streiche) (?P<item_b>.+?) (?:off|ab|durch)$|^mark (?P<item_c>.+?) as (?:done|complete|completed|finished)$"),
        ]
    });
    static UNDONE: LazyLock<[Regex; 2]> = LazyLock::new(|| [re(&format!(r"^(?:uncheck|untick|unmark) (?P<item>.+?) (?:on|from|in) {LIST}$")), re(r"^(?:uncheck|untick|unmark) (?P<item>.+)$")]);
    for (key, patterns) in [("check_item", DONE.as_slice()), ("uncheck_item", UNDONE.as_slice())] {
        if let Some(c) = patterns.iter().find_map(|p| p.captures(s)) {
            let what = ["item", "item_b", "item_c"].iter().find_map(|name| c.name(name))?.as_str();
            return widget(target(&list_of(&c)?, false), key, by_place(what).unwrap_or_else(|| json!(bare(what))));
        }
    }
    // "Remove milk from the list", "take the milk off my shopping list", "delete the last item on it".
    static DROP: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            re(&format!(r"^(?:remove|delete|take|drop|scratch|strike|erase|get rid of|cancel|streich|streiche|entferne|entfern|lösche|lösch|nimm)(?: off| out)? (?P<place>{PLACE}) (?:from|off|off of|out of|on|in|of|von|aus|auf) {LIST}$")),
            re(&format!(r"^(?:remove|delete|take|drop|scratch|strike|erase|get rid of|streich|streiche|entferne|entfern|lösche|lösch|nimm)(?: off| out)? (?P<item>.+?) (?:from|off|off of|out of|von|aus) {LIST}(?: weg| raus)?$")),
        ]
    });
    if let Some(c) = DROP.iter().find_map(|p| p.captures(s)) {
        let what = c.name("place").or_else(|| c.name("item"))?.as_str();
        return widget(target(&list_of(&c)?, false), "remove_item", by_place(what).unwrap_or_else(|| json!(bare(what))));
    }
    // "Clear my shopping list", "throw away the packing list", "remove the list called party".
    static GONE: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        const AWAY: &str = r"(?:remove|delete|close|dismiss|clear|clear out|cancel|hide|get rid of|kill|empty|empty out|clean|clean up|clean out|wipe|reset|erase|trash|scrap|throw away|throw out|discard|entferne|entfern|lösche|lösch|leere|schließe|schließ|schliesse|wirf)";
        [
            re(&format!(r"^{AWAY} (?:the |my )?list (?:called|named|titled) (?P<list>.+)$")),
            re(&format!(r"^{AWAY} {LIST}(?: weg| away)?$")),
            re(&format!(r"^(?:take|throw) {LIST} (?:away|out|down)$")),
            re(&format!(r"^{LIST} (?:löschen|entfernen|leeren|schließen|wegmachen|wegwerfen|weg)$")),
        ]
    });
    let (named, c) = GONE.iter().enumerate().find_map(|(i, p)| Some((i == 0, p.captures(s)?)))?;
    let list = if named { called(&c["list"]) } else { title(&c["list"])? };
    Some(Intent::Tool { name: "remove_widget", args: json!({ "id": if list == ANY { "checklist" } else { &list } }) })
}

/// What he names, without its article: "the milk" is "milk".
fn bare(what: &str) -> String {
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:the|some|a|an|my|any|den|die|das|einen|eine|ein)\s+)+"));
    let bare = ARTICLE.replace(what, "");
    if bare.is_empty() { what.to_string() } else { bare.into_owned() }
}

/// The place in the list that "the last item" or "item 3" names: counted from 0, from the end below it.
fn by_place(what: &str) -> Option<Value> {
    static WHERE: LazyLock<Regex> = LazyLock::new(|| re(&format!("^{PLACE}$")));
    let c = WHERE.captures(what)?;
    if let Some(number) = c.name("number") {
        return Some(json!(number.as_str().parse::<i64>().ok()?.max(1) - 1));
    }
    Some(json!(match &c["nth"] {
        "first" | "top" | "erste" | "ersten" | "erster" => 0,
        "second" | "zweite" | "zweiten" => 1,
        "third" | "dritte" | "dritten" => 2,
        "fourth" => 3,
        "fifth" => 4,
        _ => -1,
    }))
}

/// The list his last order was about, and since when.
static SPOKEN_OF: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// For how long "and eggs" still means it.
const STILL: Duration = Duration::from_secs(120);

/// Keeps which list the order just carried out was about. An order about anything else ends it.
pub fn note(tool: &str, args: &Value) {
    let of_items = ["add_items", "check_item", "uncheck_item", "remove_item"].iter().any(|key| args.get(key).is_some());
    let list = match tool {
        "create_or_update_widget" if args["type"] == "Checklist" || of_items => args["title"].as_str().or_else(|| args["id"].as_str()),
        "notebook" if args["action"] == "list" => args["list"].as_str(),
        _ => None,
    };
    *SPOKEN_OF.lock().unwrap_or_else(|e| e.into_inner()) = list.map(|list| (list.to_string(), Instant::now()));
}

/// He goes on to something else.
pub fn forget() {
    *SPOKEN_OF.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// "And eggs", "take off the last one", "cross off the milk" right after an order about a list of
/// his: that list is meant. (The router took "take off the last one" for "undo that", and the
/// whole list was gone, 2026-12-25.)
pub fn goes_on(widgets: &[DynamicWidgetSpec], text: &str) -> Option<Intent> {
    // (Anything else he says ends it. The order itself names its list again: `note`.)
    let (list, _) = SPOKEN_OF.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(_, at)| at.elapsed() < STILL)?;
    let list = if list.eq_ignore_ascii_case(ANY) { ANY } else { &list };
    let there = widgets.iter().rev().filter(|w| list == ANY || w.title.eq_ignore_ascii_case(list)).find_map(|w| match &w.kind {
        WidgetKind::Checklist { items } => Some(items.iter().map(|item| item.text.to_lowercase()).collect::<Vec<_>>()),
        _ => None,
    })?;
    more_of(list, &there, text)
}

fn more_of(list: &str, there: &[String], text: &str) -> Option<Intent> {
    static AWAY: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:and|also|then|und|auch|dann) )*(?:(?P<off>remove|delete|take|drop|scratch|strike|erase|entferne?|lösche?|nimm|streiche?)|cross|tick|check|mark|hake?)(?: off| out)? (?P<item>.+?)(?: off| out| away| as done| weg| raus| runter| ab| durch)?(?: too| as well| again| auch| wieder)?$")
    });
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?P<lead>(?:(?:and|also|plus|add|put|write|get|buy|(?:we|i) (?:also|still) need|und|auch|noch) )*)(?P<item>.+?)(?P<tail>(?: (?:too|as well|also|(?:to|on) (?:it|that|there)|there|auch|dazu|drauf|hinzu))*)$")
    });
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:and|so|okay|ok|now|und|also) )*(?:what(?:'s| is| all is)(?: still| left| already| now| all)? on (?:it|there|that)(?: now| so far| already| again)?|what do (?:i|we) (?:still )?have on (?:it|there|that)(?: now| so far| already)?|read (?:it|that|them)(?: out| back| again| aloud| to me| for me| loud)*|was steht (?:jetzt |schon |alles |noch )*(?:drauf|darauf|drin)|lies (?:sie|es|das)(?: mir)? vor)$")
    });
    // (A question, a remark, a word of thanks or another order is nothing to buy.)
    static NO_ITEM: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:turn|switch|open|close|play|pause|call|text|send|set|show|start|skip|(?:un)?mute|wake|make|read|check|look|search|find|go|come|keep|give|mach|schalte|öffne|spiel|zeig|me|him|her|us|them|another|again|please|more|same|to|merry|happy|cheers|sir|sorry|sure|right|well|maybe|actually|just|(?:an? |the )?(?:new )?(?:timer|alarm|reminder|meeting|appointment|event|note|countdown|task)|\d+$|one$|two$|three$|.* (?:on|off|up|down)$|.* (?:to|from|in|into) (?:my|the) |what\w*|who\w*|when\w*|where\w*|why|which|how\w*|is|are|was|were|do|does|did|can|could|will|would|should|shall|may|have|has|it|its|that|thats|this|these|those|he|she|they|we|you|your|i|im|ill|ive|there|theres|if|then|so|but|because|now|not|no|yes|ok|okay|thank\w*|good\w*|bye|done|enough|stop|nothing|never|let|lets|tell|remind|wer|wann|wo|warum|wie|ist|sind|kannst|er|sie|es|ich|du|wir|das|danke|nein|ja|fertig|nichts)\b")
    });
    // (Not `normalize_phrase`: that drops the "and". An apostrophe stays: "Ben's cake".)
    let s: String = text.to_lowercase().chars().map(|c| if c == '’' { '\'' } else if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let with = |start: bool, key: &str, what: Value| {
        let mut args = target(list, start);
        args[key] = what;
        Some(Intent::Tool { name: "create_or_update_widget", args })
    };
    if ASKS.is_match(&s) {
        return Some(Intent::Tool { name: "notebook", args: json!({ "action": "list", "list": list }) });
    }
    if let Some(c) = AWAY.captures(&s) {
        let (what, place) = (bare(&c["item"]), by_place(&c["item"]));
        // (Only what stands on it: "remove the timer" is another matter, and "delete it" no "kitchen
        // roll". A longer word may lack its end: "the tomato".)
        let named = |item: &&String| format!(" {item} ").contains(&if what.chars().count() < 4 { format!(" {what} ") } else { format!(" {what}") });
        let which = place.filter(|_| !there.is_empty()).or_else(|| there.iter().find(named).map(|item| json!(item)))?;
        return with(false, if c.name("off").is_some() { "remove_item" } else { "check_item" }, which);
    }
    let c = MORE.captures(&s).filter(|c| !(c["lead"].is_empty() && c["tail"].is_empty()) && !NO_ITEM.is_match(&c["item"]))?;
    let more = items(&crate::intents::as_written(text, c["lead"].split_whitespace().last().unwrap_or(""), &c["item"]));
    let short = more.iter().all(|item| item["text"].as_str().is_some_and(|text| text.split_whitespace().count() < 5));
    (short && !more.is_empty() && crate::light_talk::small(text).is_none() && crate::brain::fast_as_said(text).is_none()).then(|| with(true, "add_items", json!(more))).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_right_after_a_list_is_about_that_list() {
        let there = ["socks".to_string(), "a toothbrush".to_string()];
        let of = |said: &str| match more_of("Packing list", &there, said) {
            Some(Intent::Tool { args, .. }) => Some(args),
            _ => None,
        };
        let items = |all: &[&str]| all.iter().map(|text| json!({ "text": text })).collect::<Vec<_>>();
        for (said, added) in [
            ("And a towel", &["a towel"][..]), ("add cheese", &["cheese"]), ("and eggs, bread and some butter", &["eggs", "bread", "butter"]), ("Add Greek yoghurt too", &["Greek yoghurt"]),
            ("we also need milk", &["milk"]), ("sun cream as well", &["sun cream"]), ("und noch Milch", &["Milch"]), ("Sonnencreme auch", &["Sonnencreme"]),
            ("add Ben's cake too", &["Ben's cake"]), ("and get two eggs", &["two eggs"]), ("and 2 bottles of water", &["2 bottles of water"]),
        ] {
            assert_eq!(of(said), Some(json!({ "type": "Checklist", "title": "Packing list", "add_items": items(added) })), "{said}");
        }
        for said in ["What's on it?", "and what's on it now", "read it to me", "Read it back", "what do I have on it?", "was steht drauf"] {
            assert!(matches!(more_of("Packing list", &there, said), Some(Intent::Tool { name: "notebook", args }) if args == json!({ "action": "list", "list": "Packing list" })), "{said}");
        }
        for (said, key, what) in [
            ("Take off the last one", "remove_item", json!(-1)), ("remove the toothbrush", "remove_item", json!("a toothbrush")), ("drop the sock", "remove_item", json!("socks")), ("take the socks off again", "remove_item", json!("socks")),
            ("cross off the socks", "check_item", json!("socks")), ("and tick off the first one", "check_item", json!(0)), ("mark the socks as done", "check_item", json!("socks")), ("streich die Socks", "remove_item", json!("socks")),
        ] {
            let mut wanted = json!({ "id": "Packing list" });
            wanted[key] = what;
            assert_eq!(of(said), Some(wanted), "{said}");
        }
        for said in [
            "and thanks", "and that's it", "also play some music", "and what's the weather", "remove the timer", "delete my appointment", "and open Discord", "and you", "add a meeting with Max tomorrow at three", "good night",
            "how are you", "and I think that is all we will ever need", "mark my words", "take a screenshot", "and then", "and turn off the light", "add a timer", "add Max to my contacts", "put the kettle on",
            "me too", "and another one", "and merry Christmas", "we also need to talk", "plus two", "delete it", "take one", "take a brush", "check the sock drawer",
        ] {
            assert_eq!(of(said), None, "{said}");
        }
    }

    fn of(text: &str) -> Option<(&'static str, Value)> {
        match crate::intents::parse(text)? {
            Intent::Tool { name, args } => Some((name, args)),
            _ => None,
        }
    }

    #[test]
    fn one_thing_stays_one_thing() {
        for (said, count) in [("milk and eggs", 2), ("mac and cheese", 1), ("milk, fish and chips and bread", 3), ("salt and vinegar crisps", 1), ("fish and cheese", 2), ("call mum and dad", 1), ("Oma und Opa anrufen", 1), ("Brot und Eier kaufen", 2), ("wash and iron the shirts", 1)] {
            assert_eq!(items(said).len(), count, "{said}: {:?}", items(said));
        }
    }

    #[test]
    fn a_list_of_any_name_is_kept() {
        let items = |all: &[&str]| all.iter().map(|text| json!({ "text": text })).collect::<Vec<_>>();
        for (said, title, added) in [
            ("Add milk to my grocery list", "Shopping list", &["milk"][..]),
            ("Put eggs, bread and some butter on the shopping list, please", "Shopping list", &["eggs", "bread", "butter"]),
            ("Add detergent to the list of things I need to buy", "Shopping list", &["detergent"]),
            ("Please update my grocery list with Greek yoghurt", "Shopping list", &["Greek yoghurt"]),
            ("Add a reason to go to my to do list", "To-do list", &["a reason to go"]),
            ("Add mop the kitchen to my to-dos", "To-do list", &["mop the kitchen"]),
            ("Add socks and my charger to my packing list", "Packing list", &["socks", "my charger"]),
            ("Schreib Milch auf den Einkaufszettel", "Shopping list", &["Milch"]),
            ("Setz Sonnencreme auf die Packliste", "Packliste", &["Sonnencreme"]),
            ("Add learn guitar to my New Year's resolutions", "New Year's resolutions", &["learn guitar"]),
            ("My New Year's resolution is to read more", "New Year's resolutions", &["read more"]),
            ("Schreib mehr Sport auf meine Vorsätze", "New Year's resolutions", &["mehr Sport"]),
            ("Make a list called party with friends", "Party with friends list", &[]),
            ("Create a new list named weekend", "Weekend list", &[]),
            ("Make a list called shopping", "Shopping list", &[]),
            ("Make a packing list", "Packing list", &[]),
            ("Start a grocery list", "Shopping list", &[]),
            ("Make a shopping list with milk and eggs", "Shopping list", &["milk", "eggs"]),
            ("Make a list of my New Year's resolutions", "New Year's resolutions", &[]),
        ] {
            let mut wanted = json!({ "type": "Checklist", "title": title });
            if !added.is_empty() {
                wanted["add_items"] = json!(items(added));
            }
            assert_eq!(of(said), Some(("create_or_update_widget", wanted)), "{said}");
        }
        assert_eq!(of("Make a list with tent, stove and matches"), Some(("create_or_update_widget", json!({ "type": "Checklist", "title": "Checklist", "add_items": items(&["tent", "stove", "matches"]) }))));
        assert_eq!(of("Add milk to the list"), Some(("create_or_update_widget", json!({ "id": "checklist", "default_type": "Checklist", "add_items": items(&["milk"]) }))));
    }

    #[test]
    fn a_list_is_read_asked_about_and_thrown_away() {
        for (said, wanted) in [
            ("What's on my packing list?", json!({ "action": "list", "list": "Packing list" })),
            ("Read back my grocery list", json!({ "action": "list", "list": "Shopping list" })),
            ("Let me hear my to do list", json!({ "action": "list", "list": "To-do list" })),
            ("What items are on my shopping list?", json!({ "action": "list", "list": "Shopping list" })),
            ("What's on my to do list today?", json!({ "action": "list", "list": "To-do list" })),
            ("Is there anything left on the list?", json!({ "action": "list", "list": "Checklist" })),
            ("How many things are on my shopping list?", json!({ "action": "list", "list": "Shopping list", "count": true })),
            ("Is the milk on my shopping list?", json!({ "action": "list", "list": "Shopping list", "item": "milk" })),
            ("Did I put eggs on the list?", json!({ "action": "list", "list": "Checklist", "item": "eggs" })),
            ("What lists do I have?", json!({ "action": "lists" })),
            ("Show me all my lists", json!({ "action": "lists" })),
        ] {
            assert_eq!(of(said), Some(("notebook", wanted)), "{said}");
        }
        for (said, wanted) in [
            ("Delete the last item on my shopping list", json!({ "id": "Shopping list", "remove_item": -1 })),
            ("Remove item 3 from the to do list", json!({ "id": "To-do list", "remove_item": 2 })),
            ("Delete the first item on the list", json!({ "id": "checklist", "remove_item": 0 })),
            ("Take out the milk from the shopping list", json!({ "id": "Shopping list", "remove_item": "milk" })),
            ("Scratch eggs off my grocery list", json!({ "id": "Shopping list", "remove_item": "eggs" })),
            ("Tick socks off my packing list", json!({ "id": "Packing list", "check_item": "socks" })),
            ("Check off milk", json!({ "id": "checklist", "check_item": "milk" })),
            ("Mark bread as done", json!({ "id": "checklist", "check_item": "bread" })),
            ("Untick milk on the shopping list", json!({ "id": "Shopping list", "uncheck_item": "milk" })),
        ] {
            assert_eq!(of(said), Some(("create_or_update_widget", wanted)), "{said}");
        }
        for (said, id) in [("Empty my shopping list", "Shopping list"), ("Throw away my to do list", "To-do list"), ("Delete the packing list", "Packing list"), ("Remove the list called party time", "Party time list"), ("Clear the list", "checklist"), ("Einkaufsliste löschen", "Shopping list"), ("Take the shopping list away", "Shopping list")] {
            assert_eq!(of(said), Some(("remove_widget", json!({ "id": id }))), "{said}");
        }
    }

    #[test]
    fn what_is_no_list_of_his_stays_what_it_is() {
        for said in [
            "Add Max to my friends list", "Make a list of all planets", "Make a list of the best films of 2014", "Write a list with the ten longest rivers", "Make a packing list for my trip to Italy", "Add this song to my list", "Put me on the waiting list", "What's on my reading list?",
            "Add him to my contact list", "Show me my friends list", "Make a list", "Read the news list", "What is a list?", "Add something to my shopping list", "The list is long",
        ] {
            let list = of(said).filter(|(name, args)| matches!(*name, "create_or_update_widget" | "remove_widget") || *name == "notebook" && args["action"].as_str().is_some_and(|a| a.starts_with("list")));
            assert_eq!(list, None, "{said}");
        }
    }
}
