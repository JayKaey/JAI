//! The Deal Sniper: "find me an RTX 3080 under 350 euros." Watches Kleinanzeigen and Geizhals in
//! the background, filters out broken goods ("defekt", "Bastler", "für Teile"), and alerts Sir the
//! moment a new offer at or below his price appears.

use crate::features::{num_arg, show_window, spoken, str_arg};
use crate::stark::StarkEvent;
use crate::tools::ToolContext;
use crate::pattern::Regex;
use rusqlite::{params, Connection};
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tracing::{info, warn};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

/// Words that mark broken or parts-only listings.
const BROKEN: &[&str] = &["defekt", "defect", "broken", "bastler", "für teile", "fuer teile", "ersatzteil", "not working", "kaputt", "ohne funktion", "for parts", "gesucht", "suche "];

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub price: f64,
    pub url: String,
    pub platform: &'static str,
    pub place: String,
}

#[derive(Debug, Clone)]
pub struct Sniper {
    pub id: i64,
    pub query: String,
    pub max_price: f64,
    pub platform: String,
}

#[derive(Clone)]
pub struct DealSniper {
    conn: Arc<Mutex<Connection>>,
}

static PRICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3}(?:\.\d{3})+|\d+)(?:,(\d{1,2}))?\s*€|€\s*(\d{1,3}(?:\.\d{3})+|\d+)(?:,(\d{1,2}))?").unwrap());

/// "1.234,50 € VB" → 1234.5.
pub fn parse_price(text: &str) -> Option<f64> {
    let c = PRICE.captures(text)?;
    let whole = c.get(1).or_else(|| c.get(3))?.as_str().replace('.', "");
    let cents = c.get(2).or_else(|| c.get(4)).map(|m| m.as_str()).unwrap_or("0");
    format!("{whole}.{cents}").parse().ok()
}

pub fn is_broken(text: &str) -> bool {
    let t = text.to_lowercase();
    BROKEN.iter().any(|w| t.contains(w))
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn text_of(el: scraper::ElementRef) -> String {
    el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Kleinanzeigen search results (`article.aditem`).
pub fn parse_kleinanzeigen(html: &str) -> Vec<Offer> {
    let doc = Html::parse_document(html);
    let (item, title, price, desc, place) = (sel("article.aditem"), sel("a.ellipsis, h2 a"), sel("[class*='price']"), sel("[class*='description']"), sel("[class*='top--left']"));
    doc.select(&item)
        .filter_map(|a| {
            let link = a.select(&title).next()?;
            let name = text_of(link);
            let price = a.select(&price).next().map(text_of).and_then(|p| parse_price(&p))?;
            let description = a.select(&desc).next().map(text_of).unwrap_or_default();
            if is_broken(&format!("{name} {description}")) {
                return None;
            }
            let href = link.value().attr("href").unwrap_or("");
            Some(Offer {
                id: a.value().attr("data-adid").map(String::from).unwrap_or_else(|| href.to_string()),
                title: name,
                price,
                url: if href.starts_with("http") { href.to_string() } else { format!("https://www.kleinanzeigen.de{href}") },
                platform: "Kleinanzeigen",
                place: a.select(&place).next().map(text_of).unwrap_or_default(),
            })
        })
        .collect()
}

/// Geizhals product list (cheapest new price per product).
pub fn parse_geizhals(html: &str) -> Vec<Offer> {
    let doc = Html::parse_document(html);
    let item = sel("[class*='productlist__item'], [class*='galleryview__item'], article[class*='product'], div[class*='listview__item']");
    let link = sel("a[href*='-a'], a[class*='name'], a[href]");
    let price = sel("[class*='price']");
    doc.select(&item)
        .filter_map(|el| {
            let a = el.select(&link).find(|a| !text_of(*a).is_empty())?;
            let title = text_of(a);
            let p = el.select(&price).map(text_of).find_map(|t| parse_price(&t))?;
            let href = a.value().attr("href").unwrap_or("");
            Some(Offer {
                id: href.to_string(),
                title,
                price: p,
                url: if href.starts_with("http") { href.to_string() } else { format!("https://geizhals.de/{}", href.trim_start_matches('/')) },
                platform: "Geizhals",
                place: String::new(),
            })
        })
        .filter(|o| !is_broken(&o.title))
        .collect()
}

async fn search(client: &reqwest::Client, query: &str, platform: &str) -> Result<Vec<Offer>, String> {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    if platform != "geizhals" {
        let slug: String = query.split_whitespace().collect::<Vec<_>>().join("-");
        let url = format!("https://www.kleinanzeigen.de/s-{}/k0", urlencoding::encode(&slug));
        match client.get(&url).send().await {
            Ok(r) if r.status().is_success() => out.extend(parse_kleinanzeigen(&r.text().await.unwrap_or_default())),
            Ok(r) => errors.push(format!("Kleinanzeigen HTTP {}", r.status().as_u16())),
            Err(e) => errors.push(format!("Kleinanzeigen: {e}")),
        }
    }
    if platform != "kleinanzeigen" {
        let url = format!("https://geizhals.de/?fs={}&hloc=at&hloc=de", urlencoding::encode(query));
        match client.get(&url).send().await {
            Ok(r) if r.status().is_success() => out.extend(parse_geizhals(&r.text().await.unwrap_or_default())),
            Ok(r) => errors.push(format!("Geizhals HTTP {}", r.status().as_u16())),
            Err(e) => errors.push(format!("Geizhals: {e}")),
        }
    }
    // Only listings that are really about the query (every word in the title).
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    out.retain(|o| {
        let t = o.title.to_lowercase();
        words.iter().all(|w| t.contains(w.as_str()))
    });
    if out.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(out)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(20)).build().unwrap_or_default()
}

impl DealSniper {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
        Self::init(conn)
    }

    pub fn in_memory() -> Self {
        Self::init(Connection::open_in_memory().expect("in-memory SQLite")).expect("deal schema")
    }

    fn init(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS price_snipers (id INTEGER PRIMARY KEY, query TEXT NOT NULL, max_price REAL NOT NULL, platform TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1, created TEXT NOT NULL, last_check TEXT);
             CREATE TABLE IF NOT EXISTS price_seen (sniper INTEGER NOT NULL, offer TEXT NOT NULL, title TEXT, price REAL, url TEXT, seen TEXT NOT NULL, PRIMARY KEY (sniper, offer));",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<Sniper> {
        let db = self.db();
        let Ok(mut st) = db.prepare("SELECT id, query, max_price, platform FROM price_snipers WHERE active = 1 ORDER BY id") else { return Vec::new() };
        st.query_map([], |r| Ok(Sniper { id: r.get(0)?, query: r.get(1)?, max_price: r.get(2)?, platform: r.get(3)? })).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    pub fn active_count(&self) -> usize {
        self.list().len()
    }

    fn add(&self, query: &str, max: f64, platform: &str) -> Result<i64, String> {
        let db = self.db();
        db.execute("INSERT INTO price_snipers (query, max_price, platform, created) VALUES (?1, ?2, ?3, ?4)", params![query, max, platform, chrono::Local::now().to_rfc3339()]).map_err(|e| e.to_string())?;
        Ok(db.last_insert_rowid())
    }

    fn remove(&self, target: &str) -> usize {
        let db = self.db();
        // (By its number, else by its words: "1" is not every search with a 1 in it.)
        let by_number = target.parse::<i64>().map_or(0, |id| db.execute("UPDATE price_snipers SET active = 0 WHERE active = 1 AND id = ?1", params![id]).unwrap_or(0));
        if by_number > 0 {
            return by_number;
        }
        db.execute("UPDATE price_snipers SET active = 0 WHERE active = 1 AND lower(query) LIKE ?1", params![format!("%{}%", target.to_lowercase())]).unwrap_or(0)
    }

    /// Offers not seen before (and remembers them).
    fn fresh(&self, sniper: i64, offers: &[Offer]) -> Vec<Offer> {
        let db = self.db();
        let now = chrono::Local::now().to_rfc3339();
        let _ = db.execute("UPDATE price_snipers SET last_check = ?1 WHERE id = ?2", params![now, sniper]);
        offers
            .iter()
            .filter(|o| db.execute("INSERT OR IGNORE INTO price_seen (sniper, offer, title, price, url, seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![sniper, o.id, o.title, o.price, o.url, now]).unwrap_or(0) > 0)
            .cloned()
            .collect()
    }

    /// Checks one sniper; new hits under the limit.
    async fn check(&self, client: &reqwest::Client, s: &Sniper) -> Result<(Vec<Offer>, Vec<Offer>), String> {
        let mut offers = search(client, &s.query, &s.platform).await?;
        offers.sort_by(|a, b| a.price.total_cmp(&b.price));
        let under: Vec<Offer> = offers.iter().filter(|o| o.price <= s.max_price && o.price >= s.max_price * 0.15).cloned().collect();
        let new = self.fresh(s.id, &under);
        Ok((under, new))
    }

    /// The background watch: every `deal_interval_min` minutes.
    pub fn start(&self, tools: ToolContext) {
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(90)).await;
            let client = client();
            loop {
                for s in me.list() {
                    match me.check(&client, &s).await {
                        Ok((_, new)) if !new.is_empty() => {
                            let best = &new[0];
                            let msg = format!(
                                "Deal alert, Sir: {} for {:.0} euros on {}{}.",
                                best.title.chars().take(70).collect::<String>(),
                                best.price,
                                best.platform,
                                if new.len() > 1 { format!(", and {} more under your limit", new.len() - 1) } else { String::new() }
                            );
                            info!("[DEALS] {msg} {}", best.url);
                            tools.stark.push_to_satellite(&format!("{msg}\n{}", best.url));
                            tools.stark.pulse(&["deals", "brain", "voice"], false);
                            let _ = tools.stark.events.send(StarkEvent::Alert(msg));
                        }
                        Ok(_) => {}
                        Err(e) => warn!("[DEALS] '{}' check failed: {e}", s.query),
                    }
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                let minutes = tools.config.read(|c| c.features.deal_interval_min).clamp(5, 24 * 60);
                tokio::time::sleep(Duration::from_secs(minutes as u64 * 60)).await;
            }
        });
    }

    /// `manage_price_sniper`.
    pub async fn tool(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        let action = str_arg(args, &["action"]).unwrap_or(if str_arg(args, &["search_query", "query"]).is_some() { "add" } else { "list" }).to_lowercase();
        let platform = match str_arg(args, &["platform"]).unwrap_or("both").to_lowercase().as_str() {
            p if p.contains("klein") || p.contains("ebay") => "kleinanzeigen",
            p if p.contains("geiz") => "geizhals",
            _ => "both",
        };
        match action.as_str() {
            "add" | "watch" | "create" | "snipe" => {
                let query = str_arg(args, &["search_query", "query"]).ok_or("What shall I watch for, Sir?")?.to_string();
                let max = num_arg(args, &["max_price_eur", "max_price", "price"]).ok_or("Up to what price, Sir?")?;
                let id = self.add(&query, max, platform)?;
                // A first look right away (these are not alerted later).
                let s = Sniper { id, query: query.clone(), max_price: max, platform: platform.to_string() };
                let now = self.check(&client(), &s).await;
                let current = match &now {
                    Ok((under, _)) if !under.is_empty() => {
                        let md = offers_md(under);
                        show_window(tools, "deal_sniper", "Deal Sniper", &format!("## {query} ≤ {max:.0} €\n{md}"), 640.0, 480.0);
                        format!("{} offers are already under {max:.0} €; the cheapest: {} for {:.0} €.", under.len(), under[0].title.chars().take(60).collect::<String>(), under[0].price)
                    }
                    Ok(_) => format!("Nothing under {max:.0} € right now."),
                    Err(e) => format!("The first check failed ({e}); I'll keep trying."),
                };
                let every = tools.config.read(|c| c.features.deal_interval_min);
                Ok(spoken(
                    format!("Price sniper #{id}: \"{query}\" ≤ {max:.0} € on {platform}, checked every {every} min, broken/parts listings ignored.\n{current}"),
                    format!("I'm watching {query}, Sir, up to {max:.0} euros. {current}"),
                ))
            }
            "remove" | "delete" | "stop" | "cancel" => {
                let target = str_arg(args, &["search_query", "query", "id"]).ok_or("Which sniper shall I stop?")?;
                match self.remove(target) {
                    0 => Err(format!("No active sniper matches '{target}'.")),
                    n => Ok(spoken(format!("Stopped {n} sniper(s) for '{target}'."), format!("Stopped watching {target}, Sir."))),
                }
            }
            "check" | "check_now" | "search" => {
                let list = self.list();
                if list.is_empty() {
                    return Err("No price snipers are active.".into());
                }
                let c = client();
                let mut md = String::new();
                let mut best: Option<(String, Offer)> = None;
                for s in &list {
                    match self.check(&c, s).await {
                        Ok((under, _)) => {
                            md.push_str(&format!("## {} ≤ {:.0} €\n{}\n", s.query, s.max_price, if under.is_empty() { "Nothing under the limit.\n".into() } else { offers_md(&under) }));
                            if let Some(o) = under.first() {
                                if best.as_ref().is_none_or(|(_, b)| o.price < b.price) {
                                    best = Some((s.query.clone(), o.clone()));
                                }
                            }
                        }
                        Err(e) => md.push_str(&format!("## {}\nCheck failed: {e}\n", s.query)),
                    }
                }
                show_window(tools, "deal_sniper", "Deal Sniper", &md, 640.0, 520.0);
                let said = match best {
                    Some((q, o)) => format!("Best find for {q}: {} at {:.0} euros on {}.", o.title.chars().take(60).collect::<String>(), o.price, o.platform),
                    None => "Nothing under your limits at the moment, Sir.".into(),
                };
                Ok(spoken(md, said))
            }
            _ => {
                let list = self.list();
                if list.is_empty() {
                    return Ok(spoken("No price snipers are active.", "You have no price snipers running, Sir."));
                }
                let lines: Vec<String> = list.iter().map(|s| format!("#{} {} ≤ {:.0} € ({})", s.id, s.query, s.max_price, s.platform)).collect();
                Ok(spoken(lines.join("\n"), format!("{} snipers are watching: {}.", list.len(), list.iter().map(|s| s.query.as_str()).collect::<Vec<_>>().join(", "))))
            }
        }
    }
}

fn offers_md(offers: &[Offer]) -> String {
    let mut md = String::from("| Price | Offer | Where |\n|---|---|---|\n");
    for o in offers.iter().take(12) {
        md.push_str(&format!("| {:.0} € | [{}]({}) | {} {} |\n", o.price, o.title.replace('|', "/").chars().take(70).collect::<String>(), o.url, o.platform, o.place));
    }
    md
}

pub const TOOL: &str = "manage_price_sniper";

/// "Track the price of the RTX 5070 and tell me when it drops below 500 euros", "tell me when the
/// Steam Deck costs less than 300 euros", "what prices are you watching?": the call, or the
/// question for the price he left out.
pub fn order(text: &str) -> Option<(&'static str, Value)> {
    static STOP: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [r"(?:stop|quit)\s+(?:tracking|watching|monitoring)\s+{OF}(?P<what>.+)", r"(?:beobachte?|überwache?|verfolge?)\s+{OF}(?P<what>.+?)\s+nicht\s+(?:mehr|länger)"].map(form)
    });
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        form(r"(?:(?:what|which)\s+prices\s+(?:are|do)\s+you\s+(?:watch|track|monitor)(?:ing)?(?:\s+for\s+me)?|(?:show|list|read)\s+(?:me\s+)?(?:my|the|your|all)\s+price\s+(?:watches|alerts|trackers|snipers)|welche\s+preise\s+(?:beobachtest|überwachst|verfolgst)\s+du)")
    });
    static CHECK: LazyLock<Regex> = LazyLock::new(|| {
        form(r"(?:check\s+(?:my|the|your|all)\s+price\s+(?:watches|alerts|trackers|snipers)|(?:are\s+there\s+)?any\s+price\s+drops)(?:\s+(?:yet|now|lately|today))?")
    });
    static WATCH: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            r"(?:track|watch|monitor|keep\s+(?:an\s+eye|track)\s+(?:on|of)|beobachte?|überwache?|verfolge?)\s+(?P<price>{OF})(?P<what>.+?)(?P<rest>(?:[\s,]+(?:(?:and|then|und|dann)\s+)?(?:(?:please|bitte)\s+)?(?:tell|let|notify|alert|warn|sag|gib|melde?)\s+.+|\s+(?:below|under|unter)\s+.+)?)",
            r"(?:tell|let|notify|alert|warn)\s+me(?:\s+know)?\s+(?:when|if|once|as\s+soon\s+as|whenever)\s+(?P<price>{OF})?(?P<what>.+?)\s+(?P<rest>(?:is|are|gets?|goes|falls?|drops?|costs?|becomes?|comes?|sells?)\b.*)",
            r"(?:sag|gib|melde?|benachrichtige?)\s+(?:mir|dich|mich)(?:\s+bitte)?(?:\s+bescheid)?[\s,]+(?:wenn|sobald|falls)\s+(?P<price>{OF})?(?P<what>.+?)\s+(?P<rest>(?:unter|weniger\s+als|billiger|günstiger|fällt|sinkt)\b.*)",
        ]
        .map(form)
    });
    static UNDER: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)\b(?:below|under|less\s+than|cheaper\s+than|down\s+to|unter|weniger\s+als|billiger\s+als|günstiger\s+als|costs?|kostet)\s+(?:(?:only|just|nur)\s+)?(?:€\s*)?(?P<sum>\d[\d.,]*)\s*(?P<euros>€|euros?\b|eur\b|bucks\b)?")
    });
    // (Only a falling price is watched: "when it goes up" asked "Below what price, Sir?".)
    static FALLS: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:drops?|falls?|down|cheaper|lower|less|below|under|fällt|sinkt|billiger|günstiger|weniger|unter)\b"));
    static RISES: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:up|rises?|more|higher|over|above|increases?|steigt|mehr|höher|teurer|über)\b"));
    static CHEAPER: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:costs?|kostet|cheaper|billiger|günstiger)\b"));
    // (Another currency, and what no shop there sells or what is his own money: not for this.)
    static ELSE: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)[$£]|\b(?:dollars?|pounds?|pfund|franken|bitcoins?|btc|ethereum|eth|crypto\w*|krypto\w*|stocks?|shares?|aktien?|gold|silver|silber|petrol|gas|diesel|benzin|sprit|heizöl|electricity|strom|flights?|flüge?|hotels?|account|balance|budget|bills?|konto\w*|guthaben)\b")
    });
    fn form(pattern: &str) -> Regex {
        const OF: &str = r"(?:(?:the|den|der)\s+)?(?:prices?|preis)\s+(?:of|for|on|von|vom|der|des|für)\s+";
        crate::pattern::re(&format!(r"(?i)^(?:(?:hey\s+)?ja[iy][\s,]+)?(?:(?:please|bitte|can\s+you|could\s+you|kannst\s+du)\s+)*{}$", pattern.replace("{OF}", OF)))
    }
    /// "the RTX 5070" → "RTX 5070".
    fn item(said: &str) -> Option<String> {
        static ARTICLE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:the|an?|my|some|this|that|der|die|das|des|dem|den|eine?[mnrs]?|meine?[mnrs]?)\s+"));
        let item = ARTICLE.replace(said.trim(), "").trim_end_matches(',').to_string();
        let named = !matches!(item.to_lowercase().as_str(), "" | "it" | "that" | "this" | "one" | "something" | "es" | "er" | "sie" | "das" | "etwas");
        (named && item.split_whitespace().count() <= 8 && !ELSE.is_match(&item)).then_some(item)
    }
    /// Whether an order of its own follows ("…, and pause the music"): then this is not one order.
    fn leads_on(said: &str) -> bool {
        static JOIN: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)(?:[,;]|\s(?:and|then|und|dann))\s+(?:(?:and|then|und|dann|please|bitte)\s+)*"));
        static MORE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:tell|let|notify|alert|warn|sag|gib|melde?|benachrichtige?|when|if|once|as\s+soon|wenn|sobald|falls)\b"));
        JOIN.find_iter(said).map(|join| &said[join.end()..]).any(|next| !MORE.is_match(next) && crate::ear::is_order(next))
    }
    let said = text.trim().trim_end_matches(['.', '!', '?']);
    // (A thank-you at its end is no part of it, nor an order of its own.)
    let said = said.rsplit_once(',').filter(|(_, last)| crate::compound_planner::is_courtesy(last)).map_or(said, |(order, _)| order);
    if let Some(c) = STOP.iter().find_map(|stop| stop.captures(said)).filter(|c| !leads_on(&c["what"])) {
        return Some((TOOL, json!({"action": "remove", "search_query": item(&c["what"])?})));
    }
    if LIST.is_match(said) || CHECK.is_match(said) {
        return Some((TOOL, json!({"action": if LIST.is_match(said) { "list" } else { "check" }})));
    }
    let (way, c) = WATCH.iter().enumerate().find_map(|(way, watch)| Some((way, watch.captures(said)?))).filter(|(_, c)| !leads_on(&c["what"]) && !leads_on(&c["rest"]))?;
    // ("Below five hundred euros", as the recogniser may write it.)
    let (what, rest) = (item(&c["what"])?, &crate::calc::as_digits(&c["rest"]));
    let under = UNDER.captures(rest);
    // ("Tell me when the temperature drops below 20 degrees": no price.)
    let priced = c.name("price").is_some() || CHEAPER.is_match(rest) || under.as_ref().is_some_and(|u| u.name("euros").is_some() || u[0].contains('€'));
    let falls = FALLS.is_match(rest) || under.is_some() || way == 0 && !RISES.is_match(rest);
    if !priced || !falls || ELSE.is_match(rest) {
        return None;
    }
    match under {
        Some(under) => Some((TOOL, json!({"action": "add", "search_query": what, "max_price_eur": crate::features::euros(under.name("sum")?.as_str())?}))),
        None => Some((crate::missing::TOOL, json!({"question": "Below what price, Sir?", "orders": [format!("track the price of {what} and tell me when it drops below {{}}")], "tool": TOOL}))),
    }
}

/// Whether an order names the limit for the price just named: "track the price of the RTX 5070",
/// "tell me when it drops below 500 euros" are one.
pub fn goes_on(last: &str, next: &str) -> bool {
    order(last).is_some_and(|(tool, _)| tool == crate::missing::TOOL) && order(&format!("{last}, {next}")).is_some_and(|(tool, _)| tool == TOOL)
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Deal Sniper: watch Kleinanzeigen and Geizhals in the background for an item at or below a price (broken / 'Bastler' listings ignored) and alert Sir when one appears. action add (search_query + max_price_eur), list, remove, check_now.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["add", "list", "remove", "check_now"]},
            "search_query": {"type": "string"},
            "max_price_eur": {"type": "number"},
            "platform": {"type": "string", "enum": ["kleinanzeigen", "geizhals", "both"]}
        }, "required": ["action"]}
    }})
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_thank_you_after_a_price_is_no_second_order() {
        for said in ["Tell me when the PS5 is under 300 euros, thank you.", "Track the price of the PS5 and tell me when it drops below 300 euros, thanks", "Sag mir Bescheid, wenn die PS5 unter 300 Euro fällt, danke"] {
            assert!(super::order(said).is_some_and(|(tool, args)| tool == super::TOOL && args["max_price_eur"] == 300.0), "{said}");
        }
        assert_eq!(super::order("Stop tracking the price of the PS5, thanks").map(|(_, args)| args), Some(serde_json::json!({"action": "remove", "search_query": "PS5"})));
    }

    use super::*;

    #[test]
    fn a_price_is_watched_by_word_and_asked_for_when_left_out() {
        let add = |what: &str, max: f64| Some((TOOL.to_string(), json!({"action": "add", "search_query": what, "max_price_eur": max})));
        // (As in a real turn, among all his other orders.)
        let route = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool.to_string(), args));
        for (said, what, max) in [
            ("Track the price of the RTX 5070 and tell me when it drops below 500 euros.", "RTX 5070", 500.0),
            ("Jay, watch the price of the Steam Deck, and let me know if it falls under €299.", "Steam Deck", 299.0),
            ("Jay, tell me when the PlayStation 5 costs less than 400 euros.", "PlayStation 5", 400.0),
            ("tell me once the Steam Deck is under €299", "Steam Deck", 299.0),
            ("let me know when the price of the gaming mouse goes below 49,99", "gaming mouse", 49.99),
            ("notify me if the RTX 5070 is cheaper than 1.200 euros", "RTX 5070", 1200.0),
            ("Beobachte den Preis der RTX 5070 und sag mir Bescheid, wenn sie unter 500 Euro fällt.", "RTX 5070", 500.0),
            ("Sag mir Bescheid, wenn die Switch unter 250 Euro kostet.", "Switch", 250.0),
            ("tell me when the Switch costs only 200 euros", "Switch", 200.0),
            ("track the price of the PS5 and tell me when it drops below five hundred euros", "PS5", 500.0),
        ] {
            assert_eq!(route(said), add(what, max), "{said}");
            assert_eq!(crate::compound_planner::clauses(said.trim_start_matches("Jay, ")).len(), 1, "one order: {said}");
        }
        // (Another order after it stays one of its own.)
        for said in [
            "tell me when the PS5 is under 300 euros and pause the music", "track the price of the PS5 and tell me when it drops below 300 euros, then open Firefox", "track the price of the PS5 and pause the music",
            "stop watching the price of the PS5 and pause the music", "Sag mir Bescheid, wenn die Switch unter 250 Euro kostet, und öffne Firefox",
        ] {
            let clauses = crate::compound_planner::clauses(said);
            assert!(order(said).is_none() && clauses.len() == 2 && order(&clauses[0].0).is_some(), "{said}: {clauses:?}");
        }
        assert_eq!(order("stop watching the price of the Black and Decker drill"), Some((TOOL, json!({"action": "remove", "search_query": "Black and Decker drill"}))));
        for (said, args) in [
            ("Jay, stop watching the price of the RTX 5070.", json!({"action": "remove", "search_query": "RTX 5070"})),
            ("Beobachte den Preis der RTX 5070 nicht mehr", json!({"action": "remove", "search_query": "RTX 5070"})),
            ("Jay, what prices are you watching?", json!({"action": "list"})),
            ("Welche Preise beobachtest du?", json!({"action": "list"})),

            ("any price drops?", json!({"action": "check"})),
        ] {
            assert_eq!(route(said), Some((TOOL.to_string(), args)), "{said}");
        }
        let _missing = crate::missing::run(&order("Track the price of the RTX 5070").expect("asked back").1).unwrap();
        assert_eq!(crate::missing::answer("500 euros").as_deref(), Some("track the price of RTX 5070 and tell me when it drops below 500 euros"));
        assert!(["let me know when the price of the mouse drops", "notify me if the RTX 5070 gets cheaper", "Sag mir, wenn der Preis der Maus sinkt"].iter().all(|said| order(said).is_some_and(|(tool, _)| tool == crate::missing::TOOL)));
        for said in [
            "tell me when it drops below 500 euros", "tell me when the temperature drops below 20 degrees", "tell me when the battery is under 20 percent", "tell me when the download is done", "alert me when bitcoin is under 50000 euros",
            "tell me when my account is under 100 euros", "tell me when the price of gas is under 1.50 euros", "track the price of the PS5 and tell me when it drops below 300 dollars", "sag mir wenn die Temperatur unter 20 Grad fällt",
            "what is the price of the RTX 5070", "watch the door",
            "tell me when the price of the RTX 5070 goes up", "tell me when the RTX 5070 costs more than 600 euros", "track the price of the PS5 and tell me when it rises", "let me know if Netflix costs anything", "did the price of bitcoin drop today",
        ] {
            assert_eq!(order(said), None, "{said}");
        }
    }

    #[test]
    fn listings_prices_and_filters() {
        assert_eq!(parse_price("1.234,50 € VB"), Some(1234.5));
        assert_eq!(parse_price("€ 299,00"), Some(299.0));
        assert_eq!([parse_price("€ 1299,00"), parse_price("€1.299"), parse_price("1299 €")], [Some(1299.0); 3]);
        assert_eq!(parse_price("350 €"), Some(350.0));
        assert!(is_broken("RTX 3080 DEFEKT für Bastler"));
        let html = r#"<article class="aditem" data-adid="42"><div class="aditem-main--top--left">10115 Berlin</div><h2><a class="ellipsis" href="/s-anzeige/rtx-3080/42">Gigabyte RTX 3080 Gaming OC</a></h2><p class="aditem-main--middle--description">Top Zustand</p><p class="aditem-main--middle--price-shipping--price">320 € VB</p></article>
        <article class="aditem" data-adid="43"><h2><a class="ellipsis" href="/x/43">RTX 3080 defekt</a></h2><p class="aditem-main--middle--price-shipping--price">90 €</p></article>"#;
        let offers = parse_kleinanzeigen(html);
        assert_eq!(offers.len(), 1);
        assert_eq!((offers[0].id.as_str(), offers[0].price), ("42", 320.0));
        assert_eq!(offers[0].url, "https://www.kleinanzeigen.de/s-anzeige/rtx-3080/42");
        let s = DealSniper::in_memory();
        let id = s.add("rtx 3080", 350.0, "both").unwrap();
        assert_eq!(s.fresh(id, &offers).len(), 1);
        assert!(s.fresh(id, &offers).is_empty(), "seen offers are not alerted twice");
        assert_eq!(s.remove("3080"), 1);
        assert_eq!(s.active_count(), 0);
        // By its number: that one alone, whatever digits the others hold.
        let lamp = s.add("lamp", 20.0, "both").unwrap();
        s.add(&format!("rtx {lamp}060 12gb"), 200.0, "both").unwrap();
        assert_eq!((s.remove(&lamp.to_string()), s.active_count()), (1, 1));
    }
}
