//! Developer orders by voice (2026-12-10), for the project open in VS Code (`kit_code`):
//! - the standup: his commits of today, yesterday or this week across his repositories,
//! - git on the open project: pull, stash, switch branch, what changed since, push (asks first),
//! - containers (docker or podman) and who holds a port.
//!
//! git and the container engine run as child processes without a shell, with a timeout. What
//! changes something obeys `platform::hands_off()` and `live_self_tester::dry()`; a push and a
//! container restart wait for Sir's yes (`ask_first`), and a push is never forced.

use crate::kit::say;
use chrono::{Datelike, Duration as Days, NaiveDate};
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "dev_helper";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid developer phrase")
}

const WHEN: &str = r"today|yesterday|this week|heute|gestern|diese woche";
static STANDUP: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:(?:show|give) me )?(?:my |mein )?standup(?: (?:for|of|für))?(?: (?:{WHEN}))?$|^what (?:did|have) i (?:commit|committed|code|coded|push|pushed|ship|shipped|work on|worked on)(?: (?:{WHEN}))?$|^was habe ich (?:{WHEN}) (?:committed|programmiert|gepusht|entwickelt)$"
    ))
});
static PULL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:git pull|pull(?: (?:the |my )?(?:project|repo|repository|code|latest(?: changes)?|changes))?|pull from (?:origin|github|remote)|(?:zieh|hol) die neuesten änderungen)$")
});
static STASH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:git stash|stash(?: (?:my|the) (?:changes|work|project))?|put (?:my|the) changes (?:aside|away)|(?:stash|sichere) meine änderungen)$")
});
static UNSTASH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:git stash pop|stash pop|unstash(?: my changes)?|(?:bring|get) (?:my )?(?:stashed )?changes back)$"));
static SWITCH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:git )?(?:switch|change|go|checkout|check out) (?:to )?(?:the )?branch (?P<a>[\w./ -]+)$|^(?:git )?(?:switch|change|go|checkout|check out) (?:to )?(?:the )?(?P<b>[\w./-]+) branch$|^wechsle (?:auf|zu(?:m)?) (?:den )?branch (?P<c>[\w./ -]+)$")
});
static PUSH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:git push|push(?: (?:the |my )?(?:project|repo|repository|code|commits|changes))?|push to (?:origin|github|remote)|schieb(?:e)? (?:das )?projekt hoch)$")
});
static CHANGED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^what(?:s| has| is)? changed(?: in (?:my |the )?(?:project|repo|repository|code))? (?:since|in the last) (?P<w>.+)$|^was hat sich seit (?P<w2>gestern|heute|montag|dieser woche) geändert$")
});
static CONTAINERS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:which|what) (?:docker |podman )?containers (?:are|is) (?:running|up)$|^(?:which|what) (?:docker |podman )?containers do i have(?: running)?$|^(?:list|show) (?:me )?(?:my |the |all )?(?:running )?(?:docker |podman )?containers$|^welche (?:docker[- ]|podman[- ])?container laufen(?: gerade)?$")
});
static RESTART: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^restart (?:the |my )?(?P<a>[\w.-]+) container$|^restart (?:the )?container (?P<b>[\w.-]+)$|^(?:starte|restarte) (?:den )?(?P<c>[\w.-]+)[- ]container neu$")
});
static PORT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^is (?:the )?port (?P<a>\d{1,5}) (?:open|in use|taken|free|used|busy|listening|available)$|^(?:is )?(?:anything|something) (?:running |listening )?on port (?P<b>\d{1,5})$|^ist (?:der )?port (?P<c>\d{1,5}) (?:offen|frei|belegt)$")
});

/// A stretch of time: "today", "yesterday", "this week" (since Monday) or the last N days.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Period {
    Today,
    Yesterday,
    Week,
    Days(u32),
}

impl Period {
    /// The words of a sentence: "since yesterday", "gestern", "3 days ago", "this week".
    fn of(words: &str) -> Option<Period> {
        static DAYS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,3}) (?:days?|tage?n?)\b"));
        if let Some(n) = DAYS.captures(words).and_then(|c| c[1].parse::<u32>().ok()).filter(|n| (1..=365).contains(n)) {
            return Some(Period::Days(n));
        }
        let has = |any: &[&str]| any.iter().any(|w| words.contains(w));
        if has(&["yesterday", "gestern"]) {
            Some(Period::Yesterday)
        } else if has(&["week", "woche", "monday", "montag"]) {
            Some(Period::Week)
        } else if has(&["today", "midnight", "morning", "heute"]) {
            Some(Period::Today)
        } else {
            None
        }
    }

    fn from_args(args: &Value) -> Period {
        match args["days"].as_u64() {
            Some(n) => Period::Days(n.clamp(1, 365) as u32),
            None => Period::of(args["period"].as_str().unwrap_or("")).unwrap_or(Period::Today),
        }
    }

    fn args(self) -> Value {
        match self {
            Period::Today => json!({"period": "today"}),
            Period::Yesterday => json!({"period": "yesterday"}),
            Period::Week => json!({"period": "week"}),
            Period::Days(n) => json!({"days": n}),
        }
    }

    /// (since, until) for git on `day`; only yesterday has an end.
    fn bounds(self, day: NaiveDate) -> (String, Option<String>) {
        let at = |d: NaiveDate| format!("{d} 00:00:00");
        match self {
            Period::Today => (at(day), None),
            Period::Yesterday => (at(day - Days::days(1)), Some(at(day))),
            Period::Week => (at(day - Days::days(day.weekday().num_days_from_monday() as i64)), None),
            Period::Days(n) => (at(day - Days::days(n as i64)), None),
        }
    }

    /// After a noun: "commits today".
    fn label(self) -> String {
        match self {
            Period::Today => "today".into(),
            Period::Yesterday => "yesterday".into(),
            Period::Week => "this week".into(),
            Period::Days(n) => format!("in the last {n} days"),
        }
    }

    /// "changed since midnight".
    fn since(self) -> String {
        match self {
            Period::Today => "since midnight".into(),
            Period::Yesterday => "since yesterday".into(),
            Period::Week => "since Monday".into(),
            Period::Days(n) => format!("in the last {n} days"),
        }
    }
}

/// An order for the developer helper: the tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    let is = |r: &Regex| r.is_match(s);
    let named = |r: &Regex| r.captures(s).and_then(|c| ["a", "b", "c"].iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string()));
    if is(&STANDUP) {
        let mut a = Period::of(s).unwrap_or(Period::Today).args();
        a["action"] = json!("standup");
        return Some(a);
    }
    if let Some(c) = CHANGED.captures(s) {
        let period = Period::of(c.name("w").or(c.name("w2"))?.as_str())?;
        let mut a = period.args();
        a["action"] = json!("changed");
        return Some(a);
    }
    if is(&PULL) {
        return Some(json!({"action": "pull"}));
    }
    if is(&UNSTASH) {
        return Some(json!({"action": "stash_pop"}));
    }
    if is(&STASH) {
        return Some(json!({"action": "stash"}));
    }
    if is(&PUSH) {
        return Some(json!({"action": "push"}));
    }
    if let Some(branch) = named(&SWITCH).filter(|b| !matches!(b.as_str(), "the" | "a" | "my" | "to")) {
        return Some(json!({"action": "switch", "branch": branch}));
    }
    if is(&CONTAINERS) {
        return Some(json!({"action": "containers"}));
    }
    if let Some(name) = named(&RESTART) {
        return Some(json!({"action": "restart_container", "name": name}));
    }
    let port = named(&PORT)?.parse::<u32>().ok().filter(|p| (1..65536).contains(p))?;
    Some(json!({"action": "port", "port": port}))
}

pub fn only_looks(args: &Value) -> bool {
    matches!(args["action"].as_str().unwrap_or(""), "standup" | "changed" | "containers" | "port")
}

/// Nothing outside J.A.I. is changed: a test, a dry run, a scripted session.
fn leaves_alone() -> bool {
    crate::platform::hands_off() || crate::live_self_tester::dry()
}

fn noted() -> Result<String, String> {
    Ok(say("Noted, not carried out: this session leaves the project alone.", "Noted, Sir."))
}

// ------------------------------------------------------------------------- processes ----

/// A child process without a shell: (stdout, stderr) trimmed, or the reason it failed.
async fn exec(program: &str, dir: Option<&Path>, args: &[&str], secs: u64) -> Result<(String, String), String> {
    let mut all: Vec<&str> = Vec::new();
    let dir_text = dir.map(|d| d.to_string_lossy().to_string());
    if let Some(d) = dir_text.as_deref() {
        all.extend(["-C", d]);
    }
    all.extend_from_slice(args);
    // (Never a prompt for a password or an editor: a missing login fails.)
    let envs = [("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()), ("GIT_EDITOR".to_string(), "true".to_string()), ("LC_ALL".to_string(), "C".to_string())];
    let out = crate::shell::run_helper(Path::new(program), &all, None, &envs, Duration::from_secs(secs)).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{program} is not installed, Sir."),
        std::io::ErrorKind::TimedOut => format!("{program} took longer than {secs} seconds, Sir, so I stopped it."),
        _ => e.to_string(),
    })?;
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).trim().to_string(), String::from_utf8_lossy(&out.stderr).trim().to_string());
    if out.code == Some(0) {
        Ok((stdout, stderr))
    } else {
        Err(first_error(&stderr))
    }
}

async fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    exec("git", Some(dir), args, 20).await.map(|(out, _)| out)
}

/// The line of a failed command that says why: "fatal: …" or "error: …", else the last line.
fn first_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let line = lines.iter().find_map(|l| l.strip_prefix("fatal: ").or_else(|| l.strip_prefix("error: "))).or(lines.last().copied()).unwrap_or("the command failed");
    format!("{line}, Sir.").replace(".,", ",")
}

/// The one of `names` a spoken word means: same letters and digits, else the only one holding them.
fn pick<'a>(want: &str, names: &'a [String]) -> Option<&'a String> {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let want = key(want);
    if want.is_empty() {
        return None;
    }
    names.iter().find(|n| key(n) == want).or_else(|| {
        let holding: Vec<&String> = names.iter().filter(|n| key(n).contains(&want)).collect();
        (holding.len() == 1).then(|| holding[0])
    })
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// -------------------------------------------------------------------------- standup ----

/// The git folders Sir keeps his code in: his projects folder and the usual places, one level
/// down, and the open project and its neighbours. shortcut: one level only, deeper trees are
/// not searched; upgrade by walking two levels.
fn repositories(configured: &str) -> Vec<PathBuf> {
    let home = crate::apps::home_dir();
    let mut roots: Vec<PathBuf> = Vec::new();
    if !configured.trim().is_empty() {
        roots.push(PathBuf::from(crate::apps::expand_env(configured.trim())));
    }
    for name in ["Code", "code", "Projects", "projects", "dev", "src", "git", "repos"] {
        roots.extend(home.iter().map(|h| h.join(name)));
    }
    roots.push(PathBuf::from(r"D:\Code"));
    // (The same Code folder on a second drive under Linux: /run/media/<user>/<drive>/Code, /mnt/<drive>/Code.)
    let user = std::env::var("USER").unwrap_or_default();
    for base in [Path::new("/run/media").join(&user), Path::new("/media").join(&user), PathBuf::from("/mnt")] {
        roots.extend(std::fs::read_dir(base).into_iter().flatten().flatten().map(|drive| drive.path().join("Code")));
    }
    if let Ok(open) = crate::kit_code::open_project() {
        roots.extend(open.parent().map(Path::to_path_buf));
        roots.push(open);
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots.into_iter().filter(|r| r.is_dir()) {
        let candidates = if root.join(".git").exists() {
            vec![root]
        } else {
            std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join(".git").exists()).collect()
        };
        for path in candidates {
            let path = path.canonicalize().unwrap_or(path);
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found.truncate(80);
    found
}

/// The commits of `git log --format=%H<TAB>%s` as (short hash, subject), once each.
fn commits_in(log: &str) -> Vec<(String, String)> {
    let mut seen: Vec<&str> = Vec::new();
    log.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(hash, _)| !hash.is_empty() && !seen.contains(hash) && {
            seen.push(hash);
            true
        })
        .map(|(hash, subject)| (hash.chars().take(7).collect(), subject.trim().to_string()))
        .collect()
}

/// The card and the spoken line of a standup: (repository, its commits), the busiest first.
fn standup_text(label: &str, repos: &[(String, Vec<(String, String)>)]) -> (String, String) {
    let mut repos: Vec<&(String, Vec<(String, String)>)> = repos.iter().filter(|(_, c)| !c.is_empty()).collect();
    if repos.is_empty() {
        let line = format!("There are no commits of yours {label}, Sir.");
        return (line.clone(), line);
    }
    repos.sort_by_key(|(_, c)| std::cmp::Reverse(c.len()));
    let total: usize = repos.iter().map(|(_, c)| c.len()).sum();
    let mut card = String::new();
    for (name, commits) in &repos {
        card.push_str(&format!("{name}  ({})\n", commits.len()));
        for (hash, subject) in commits.iter().take(6) {
            card.push_str(&format!("  {hash}  {subject}\n"));
        }
        if commits.len() > 6 {
            card.push_str(&format!("  … and {} more\n", commits.len() - 6));
        }
    }
    let top: Vec<String> = repos.iter().take(3).map(|(n, c)| format!("{n} {}", c.len())).collect();
    let line = format!("You made {} {label} in {}, Sir: {}.", plural(total, "commit", "commits"), plural(repos.len(), "repository", "repositories"), crate::briefing::join_and(&top));
    (card.trim_end().to_string(), line)
}

async fn standup(ctx: &crate::tools::ToolContext, period: Period) -> Result<String, String> {
    let open = crate::kit_code::open_project().ok();
    let who = match git(Path::new("."), &["config", "--global", "user.email"]).await {
        Ok(e) if !e.is_empty() => e,
        _ => match &open {
            Some(dir) => git(dir, &["config", "user.email"]).await.unwrap_or_default(),
            None => String::new(),
        },
    };
    let configured = ctx.config.read(|c| c.features.projects_dir.clone());
    let repos = tokio::task::spawn_blocking(move || repositories(&configured)).await.map_err(|e| e.to_string())?;
    if repos.is_empty() {
        return Err("I found no git repositories, Sir. Name your projects folder in the Integrations hub and I'll look there.".into());
    }
    let (since, until) = period.bounds(chrono::Local::now().date_naive());
    let (since, until) = (format!("--since={since}"), until.map(|u| format!("--until={u}")));
    let (mut found, mut known) = (Vec::new(), !who.is_empty());
    for repo in &repos {
        // (A repository's own identity first: git reads its local one, then the global.)
        let me = git(repo, &["config", "user.email"]).await.ok().filter(|e| !e.is_empty()).unwrap_or_else(|| who.clone());
        if me.is_empty() {
            continue;
        }
        known = true;
        let author = format!("--author={me}");
        let mut args = vec!["log", "--branches", "--remotes", "--no-merges", "-i", "--fixed-strings", author.as_str(), since.as_str(), "--format=%H\t%s"];
        args.extend(until.as_deref());
        if let Ok(log) = exec("git", Some(repo), &args, 8).await.map(|(out, _)| out) {
            found.push((repo.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), commits_in(&log)));
        }
    }
    if !known {
        return Err("Git does not know your email yet, Sir, so I cannot tell which commits are yours.".into());
    }
    let label = period.label();
    let (card, line) = standup_text(&label, &found);
    crate::kit::show_text("dev_standup", &format!("STANDUP // {}", label.to_uppercase()), &card, [520.0, 70.0 + 17.0 * card.lines().count().min(24) as f32]);
    Ok(say(&line, &line))
}

// ------------------------------------------------------------------------------ git ----

/// `git diff --numstat` rows: (path, added, removed); binary files count 0.
fn numstat(text: &str) -> Vec<(String, u32, u32)> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (a, d, path) = (p.next()?, p.next()?, p.next()?);
            Some((path.to_string(), a.parse().unwrap_or(0), d.parse().unwrap_or(0)))
        })
        .collect()
}

/// (card, spoken line) for what changed in `name`.
fn changed_text(name: &str, since: &str, rows: &[(String, u32, u32)]) -> (String, String) {
    if rows.is_empty() {
        let line = format!("Nothing has changed in {name} {since}, Sir.");
        return (line.clone(), line);
    }
    let (added, removed) = rows.iter().fold((0, 0), |(a, d), r| (a + r.1, d + r.2));
    let mut sorted: Vec<&(String, u32, u32)> = rows.iter().collect();
    sorted.sort_by_key(|r| std::cmp::Reverse(r.1 + r.2));
    let mut card: Vec<String> = sorted.iter().take(15).map(|(p, a, d)| format!("+{a:<4} -{d:<4} {p}")).collect();
    if rows.len() > 15 {
        card.push(format!("… and {} more files", rows.len() - 15));
    }
    let line = format!("{} changed in {name} {since}, Sir: {added} lines added and {removed} removed.", plural(rows.len(), "file", "files"));
    (card.join("\n"), line)
}

async fn repo_action(action: &str, args: &Value) -> Result<String, String> {
    let dir = crate::kit_code::open_project()?;
    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let branch = git(&dir, &["branch", "--show-current"]).await.map_err(|_| format!("{name} is no git project, Sir."))?;
    match action {
        "changed" => {
            let period = Period::from_args(args);
            let (since, _) = period.bounds(chrono::Local::now().date_naive());
            let before = format!("--before={since}");
            let rev = git(&dir, &["rev-list", "-1", &before, "HEAD"]).await?;
            if rev.is_empty() {
                return Err(format!("{name} has no commit from before that, Sir."));
            }
            let (card, line) = changed_text(&name, &period.since(), &numstat(&git(&dir, &["diff", "--numstat", &rev]).await?));
            crate::kit::show_text("dev_changes", &format!("CHANGED // {}", name.to_uppercase()), &card, [440.0, 70.0 + 17.0 * card.lines().count().min(17) as f32]);
            Ok(say(&line, &line))
        }
        "push" if args["confirmed"] != json!(true) => {
            let question = format!("Push {name}, branch {}, to its remote, Sir?", if branch.is_empty() { "HEAD" } else { &branch });
            crate::ask_first::hold("push", TOOL, &json!({"action": "push", "confirmed": true}), &question);
            Ok(say(&question, &question))
        }
        _ if leaves_alone() => noted(),
        "pull" => {
            // (Fast-forward only: a pull never makes a merge he did not ask for.)
            let (out, err) = exec("git", Some(&dir), &["pull", "--ff-only"], 90).await?;
            let line = if out.contains("Already up to date") { format!("{name} is already up to date, Sir.") } else { format!("Pulled {name}, Sir: {}", out.lines().last().unwrap_or(&err).trim()) };
            Ok(say(&line, &line))
        }
        "stash" => {
            let out = git(&dir, &["stash", "push", "-m", "stashed by JAI"]).await?;
            let line = if out.contains("No local changes") { format!("{name} has no changes to stash, Sir.") } else { format!("Your changes in {name} are stashed, Sir. Say unstash to bring them back.") };
            Ok(say(&line, &line))
        }
        "stash_pop" => {
            git(&dir, &["stash", "pop"]).await?;
            let line = format!("Your stashed changes are back in {name}, Sir.");
            Ok(say(&line, &line))
        }
        "switch" => {
            let want = args["branch"].as_str().unwrap_or("").to_string();
            let refs = git(&dir, &["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes/origin"]).await?;
            let names: Vec<String> = refs.lines().map(|r| r.strip_prefix("origin/").unwrap_or(r).to_string()).filter(|r| r != "origin" && r != "HEAD").collect();
            let mut unique: Vec<String> = Vec::new();
            for n in names {
                if !unique.contains(&n) {
                    unique.push(n);
                }
            }
            let names = unique;
            let target = pick(&want, &names).ok_or_else(|| format!("{name} has no branch like {want}, Sir."))?.clone();
            git(&dir, &["switch", &target]).await?;
            let line = format!("{name} is on {target} now, Sir.");
            Ok(say(&line, &line))
        }
        "push" => {
            // (No force, ever: a rejected push is told as it is.)
            let (out, err) = exec("git", Some(&dir), &["push"], 90).await?;
            let line = if format!("{out}{err}").contains("up-to-date") { format!("{name} is already pushed, Sir.") } else { format!("Pushed {name}, Sir.") };
            Ok(say(&line, &line))
        }
        other => Err(format!("The developer helper has no order '{other}'.")),
    }
}

// ------------------------------------------------------------------ containers, ports ----

struct Container {
    name: String,
    image: String,
    status: String,
    ports: String,
}

/// `ps -a --format "{{.Names}}<TAB>{{.Image}}<TAB>{{.Status}}<TAB>{{.Ports}}"`.
fn parse_ps(text: &str) -> Vec<Container> {
    text.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() >= 3 && !c[0].is_empty()).then(|| Container { name: c[0].into(), image: c[1].into(), status: c[2].into(), ports: c.get(3).unwrap_or(&"").to_string() })
        })
        .collect()
}

/// The first of docker and podman that answers: (its name, every container).
async fn containers_of_engine() -> Result<(&'static str, Vec<Container>), String> {
    let mut last = "Neither docker nor podman is installed, Sir.".to_string();
    for engine in ["docker", "podman"] {
        match exec(engine, None, &["ps", "-a", "--format", "{{.Names}}\t{{.Image}}\t{{.Status}}\t{{.Ports}}"], 15).await {
            Ok((out, _)) => return Ok((engine, parse_ps(&out))),
            Err(e) if !e.ends_with("is not installed, Sir.") => last = format!("{engine} did not answer: {e}"),
            Err(_) => {}
        }
    }
    Err(last)
}

async fn containers() -> Result<String, String> {
    let (engine, all) = containers_of_engine().await?;
    let up: Vec<&Container> = all.iter().filter(|c| c.status.starts_with("Up")).collect();
    if up.is_empty() {
        let line = format!("No container is running under {engine}, Sir.");
        return Ok(say(&line, &line));
    }
    let card: Vec<String> = up.iter().map(|c| format!("{:<22} {:<28} {}  {}", c.name, c.image, c.status, c.ports)).collect();
    crate::kit::show_text("dev_containers", &format!("CONTAINERS // {}", engine.to_uppercase()), &card.join("\n"), [760.0, 70.0 + 17.0 * card.len().min(16) as f32]);
    let names: Vec<String> = up.iter().map(|c| c.name.clone()).collect();
    let line = format!("{} running, Sir: {}.", plural(up.len(), "container is", "containers are"), crate::briefing::join_and(&names));
    Ok(say(&line, &line))
}

async fn restart(args: &Value) -> Result<String, String> {
    let want = args["name"].as_str().unwrap_or("");
    let (engine, all) = containers_of_engine().await?;
    let names: Vec<String> = all.into_iter().map(|c| c.name).collect();
    let name = pick(want, &names).ok_or_else(|| format!("There is no container like {want}, Sir."))?.clone();
    if args["confirmed"] != json!(true) {
        let question = format!("Restart the {name} container, Sir?");
        crate::ask_first::hold("restart", TOOL, &json!({"action": "restart_container", "name": name, "confirmed": true}), &question);
        return Ok(say(&question, &question));
    }
    if leaves_alone() {
        return noted();
    }
    exec(engine, None, &["restart", &name], 60).await?;
    let line = format!("The {name} container is restarted, Sir.");
    Ok(say(&line, &line))
}

async fn port(args: &Value) -> Result<String, String> {
    let port = args["port"].as_u64().filter(|p| (1..65536).contains(p)).ok_or("Which port, Sir?")? as u16;
    let owners = tokio::task::spawn_blocking(move || crate::kit_pc::port_programs(port)).await.map_err(|e| e.to_string())?;
    let line = match owners.first() {
        None => format!("Nothing is listening on port {port}, Sir: it is free."),
        Some(program) => format!("Port {port} is in use, Sir: {program} is listening on it."),
    };
    Ok(say(&line, &line))
}

// --------------------------------------------------------------------------- the order ----

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "standup" => standup(ctx, Period::from_args(args)).await,
        "containers" => containers().await,
        "restart_container" => restart(args).await,
        "port" => port(args).await,
        action => repo_action(action, args).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(s: &str) -> Option<String> {
        command(&crate::intents::normalize_phrase(s)).map(|a| a["action"].as_str().unwrap_or("").to_string())
    }

    #[test]
    fn the_orders_find_their_actions() {
        for (said, action) in [
            ("my standup", "standup"),
            ("standup for yesterday", "standup"),
            ("what did I commit today?", "standup"),
            ("what have I worked on this week", "standup"),
            ("was habe ich gestern committed", "standup"),
            ("pull", "pull"),
            ("git pull", "pull"),
            ("pull my project", "pull"),
            ("stash my changes", "stash"),
            ("unstash my changes", "stash_pop"),
            ("switch to branch fix-login", "switch"),
            ("go to the main branch", "switch"),
            ("wechsle auf branch feature-x", "switch"),
            ("what changed since yesterday", "changed"),
            ("what changed in my project in the last 3 days", "changed"),
            ("push", "push"),
            ("git push", "push"),
            ("which containers are running", "containers"),
            ("restart the postgres container", "restart_container"),
            ("is port 5432 open", "port"),
            ("is anything on port 8080", "port"),
        ] {
            assert_eq!(act(said).as_deref(), Some(action), "{said}");
        }
        assert_eq!(command("switch to branch fix-login").unwrap()["branch"], "fix-login");
        assert_eq!(command("restart the my_db container").unwrap()["name"], "my_db");
        assert_eq!(command("what changed since 3 days ago").unwrap()["days"], 3);
        assert_eq!(command("my standup yesterday").unwrap()["period"], "yesterday");
        for not in ["push the button", "pull up the map", "restart the computer", "switch to branch", "is port 99999 open", "what changed since the beginning of time", "what is using port 8080"] {
            assert!(command(not).is_none(), "{not}");
        }
    }

    #[test]
    fn periods_run_from_midnight_and_a_week_from_monday() {
        let wednesday = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        assert_eq!(Period::Today.bounds(wednesday), ("2026-12-09 00:00:00".into(), None));
        assert_eq!(Period::Yesterday.bounds(wednesday), ("2026-12-08 00:00:00".into(), Some("2026-12-09 00:00:00".into())));
        assert_eq!(Period::Week.bounds(wednesday).0, "2026-12-07 00:00:00");
        assert_eq!(Period::Days(10).bounds(wednesday).0, "2026-11-29 00:00:00");
        assert_eq!(Period::of("since 3 days ago"), Some(Period::Days(3)));
        assert_eq!(Period::of("seit gestern"), Some(Period::Yesterday));
        assert_eq!(Period::of("the beginning"), None);
        assert_eq!(Period::from_args(&json!({"days": 4000})), Period::Days(365));
    }

    #[test]
    fn a_standup_is_counted_by_repository_and_commits_are_deduplicated() {
        let log = "aaaaaaaaaa\tFix login\nbbbbbbbbbb\tAdd tests\naaaaaaaaaa\tFix login\n";
        let commits = commits_in(log);
        assert_eq!(commits, [("aaaaaaa".to_string(), "Fix login".to_string()), ("bbbbbbb".to_string(), "Add tests".to_string())]);
        let (card, line) = standup_text("today", &[("shop".into(), commits), ("docs".into(), vec![("ccccccc".into(), "Typo".into())]), ("empty".into(), vec![])]);
        assert_eq!(line, "You made 3 commits today in 2 repositories, Sir: shop 2 and docs 1.");
        assert!(card.starts_with("shop  (2)\n  aaaaaaa  Fix login") && !card.contains("empty"));
        assert_eq!(standup_text("yesterday", &[]).1, "There are no commits of yours yesterday, Sir.");
    }

    #[test]
    fn what_changed_is_read_from_numstat() {
        let rows = numstat("12\t3\tsrc/a.rs\n-\t-\timg/logo.png\n1\t0\tREADME.md\n");
        assert_eq!(rows.len(), 3);
        let (card, line) = changed_text("shop", "since yesterday", &rows);
        assert_eq!(line, "3 files changed in shop since yesterday, Sir: 13 lines added and 3 removed.");
        assert!(card.starts_with("+12   -3    src/a.rs"));
        assert_eq!(changed_text("shop", "since midnight", &[]).1, "Nothing has changed in shop since midnight, Sir.");
    }

    #[test]
    fn containers_branches_and_errors_are_read() {
        let ps = parse_ps("my_postgres_1\tpostgres:16\tUp 3 hours\t0.0.0.0:5432->5432/tcp\nweb\tnginx\tExited (0) 2 days ago\t\n");
        assert_eq!((ps.len(), ps[0].status.starts_with("Up"), ps[0].ports.as_str(), ps[1].image.as_str()), (2, true, "0.0.0.0:5432->5432/tcp", "nginx"));
        let names: Vec<String> = ps.iter().map(|c| c.name.clone()).collect();
        assert_eq!(pick("postgres", &names).map(String::as_str), Some("my_postgres_1"));
        assert_eq!(pick("Web", &names).map(String::as_str), Some("web"));
        assert_eq!(pick("p", &["pg1".to_string(), "pg2".to_string()]), None, "two candidates are no answer");
        let branches: Vec<String> = ["main", "fix-login", "feature/Login-page"].map(String::from).to_vec();
        assert_eq!(pick("fix login", &branches).map(String::as_str), Some("fix-login"));
        assert_eq!(pick("feature login page", &branches).map(String::as_str), Some("feature/Login-page"));
        assert_eq!(first_error("hint: x\nfatal: not a git repository\n"), "not a git repository, Sir.");
        assert_eq!(first_error("error: Your local changes would be overwritten.\nAborting"), "Your local changes would be overwritten, Sir.");
    }

    #[test]
    fn talk_about_the_same_things_takes_no_road() {
        let _kit = crate::kit::test_lock();
        for talk in ["I have to pull the door because it sticks", "the container ship is stuck in the harbour again", "my standup meeting is at nine tomorrow", "the push notification arrived way too late", "port wine goes well with cheese"] {
            assert_eq!(crate::phrasings::route(talk), None, "{talk}");
        }
    }

    #[test]
    fn only_reading_orders_look_and_pushing_asks_first() {
        assert!(only_looks(&json!({"action": "standup"})) && only_looks(&json!({"action": "port"})) && !only_looks(&json!({"action": "push"})) && !only_looks(&json!({"action": "restart_container"})));
    }
}
