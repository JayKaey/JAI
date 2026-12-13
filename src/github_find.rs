//! Which GitHub project Sir means, for the installer (`github_install`): the one of an address he
//! gives, the one of a name alone ("local send": the project of that name which most people use;
//! where that is not plain, he asks), or the one on his screen (the page's title, an address that
//! can be read there, one he copied). It asks GitHub's public API, which answers 60 times an hour
//! without an account; one installation needs about five.

use crate::github_files::{plain, Asset, Release};
use crate::github_install::step;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

/// Below this many stars a project he found by himself is nearly unknown: he asks first.
const KNOWN: u64 = 100;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a GitHub pattern")
}

/// A project as GitHub describes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    /// "owner/name", as GitHub writes it.
    pub repo: String,
    pub about: String,
    pub homepage: String,
    pub language: String,
    pub topics: Vec<String>,
    pub stars: u64,
    pub fork: bool,
    /// What Sir called it, where he asked for it by a name.
    pub said: String,
}

impl Project {
    fn read(v: &Value) -> Option<Self> {
        let text = |key: &str| v[key].as_str().unwrap_or("").trim().to_string();
        Some(Self {
            repo: v["full_name"].as_str()?.to_string(),
            // (Its words without the little pictures many makers put between them.)
            about: text("description").chars().filter(|c| c.is_alphanumeric() || (*c < '\u{2190}' && *c != '\u{200d}')).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "),
            homepage: text("homepage"),
            language: text("language"),
            topics: v["topics"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)).collect(),
            stars: v["stargazers_count"].as_u64().unwrap_or(0),
            fork: v["fork"].as_bool().unwrap_or(false),
            said: String::new(),
        })
    }

    pub fn owner(&self) -> &str {
        self.repo.split('/').next().unwrap_or("")
    }

    pub fn name(&self) -> &str {
        self.repo.rsplit('/').next().unwrap_or("")
    }

    /// The program's own name: "obsidian-releases" is Obsidian's, and "httpie/cli" is httpie.
    pub fn title(&self) -> &str {
        let name = self.name();
        let low = name.to_ascii_lowercase();
        if matches!(low.as_str(), "cli" | "desktop" | "app" | "client" | "clients" | "code" | "core" | "gui") {
            return self.owner();
        }
        ["-releases", "-release", "-desktop", "-app", "-client", "-linux"].iter().find_map(|end| low.strip_suffix(end)).filter(|n| n.len() > 1).map_or(name, |n| &name[..n.len()])
    }

    /// Whether its own words say it belongs into a terminal.
    pub fn of_the_terminal(&self) -> bool {
        static WORDS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:cli|tui|terminal|command[- ]line|console)\b"));
        WORDS.is_match(&self.about) || self.topics.iter().any(|t| WORDS.is_match(t))
    }
}

// ------------------------------------------------------------------------------- GitHub ----

/// For GitHub's answers and the downloads: no end for the whole (a big file takes its time), but
/// for a server that falls silent.
pub static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().user_agent("JAI/3 desktop assistant").connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)).build().unwrap_or_else(|_| reqwest::Client::new())
});

const NOT_THERE: &str = "there is no such public project on GitHub";

async fn ask(path: &str, accept: &str) -> Result<reqwest::Response, String> {
    if crate::live_layers::offline() || crate::diagnostics::is_offline() {
        return Err("I cannot reach the internet right now".into());
    }
    let answer = HTTP.get(format!("https://api.github.com/{path}")).header(reqwest::header::ACCEPT, accept).send().await.map_err(|_| "GitHub does not answer right now".to_string())?;
    let header = |name: &str| answer.headers().get(name).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok());
    match answer.status().as_u16() {
        200..=299 => Ok(answer),
        404 | 451 => Err(NOT_THERE.into()),
        403 | 429 => {
            let again = header("x-ratelimit-reset").and_then(|at| chrono::DateTime::from_timestamp(at, 0)).map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string());
            Err(format!("GitHub answers only so many questions an hour. Ask me again {}", again.map_or_else(|| "in a while".to_string(), |at| format!("after {at}"))))
        }
        code => Err(format!("GitHub answers with an error ({code})")),
    }
}

pub async fn api(path: &str) -> Result<Value, String> {
    ask(path, "application/vnd.github+json").await?.json().await.map_err(|e| format!("GitHub's answer broke off ({e})"))
}

pub async fn project(repo: &str) -> Result<Project, String> {
    Project::read(&api(&format!("repos/{repo}")).await?).ok_or_else(|| NOT_THERE.to_string())
}

/// Its README as it is written (empty when it has none).
pub async fn readme(repo: &str) -> String {
    match ask(&format!("repos/{repo}/readme"), "application/vnd.github.raw+json").await {
        Ok(answer) => answer.text().await.unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// Its releases, the newest first.
pub async fn releases(repo: &str) -> Result<Vec<Release>, String> {
    Ok(read_releases(&api(&format!("repos/{repo}/releases?per_page=30")).await?))
}

fn read_releases(list: &Value) -> Vec<Release> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true)
        .map(|r| Release {
            tag: text(&r["tag_name"]),
            early: r["prerelease"] == true,
            assets: r["assets"].as_array().into_iter().flatten().map(|a| Asset { name: text(&a["name"]), url: text(&a["browser_download_url"]), size: a["size"].as_u64().unwrap_or(0), sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_string) }).collect(),
        })
        .collect()
}

// ---------------------------------------------------------------------------- addresses ----

/// The first words of github.com's own pages, which are no one's projects.
const PAGES: &[&str] = &["about", "apps", "codespaces", "collections", "contact", "customer-stories", "enterprise", "events", "explore", "features", "issues", "login", "marketplace", "new", "notifications", "orgs", "organizations", "pricing", "pulls", "readme", "resources", "search", "security", "settings", "signup", "site", "solutions", "sponsors", "stars", "team", "topics", "trending", "user-attachments", "users"];

/// The projects whose GitHub addresses stand in a text, in its order ("owner/name").
pub fn links(text: &str) -> Vec<String> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)([\w-]+\.)?\bgithub\.com[/:]([a-z0-9][a-z0-9-]{0,38})/([a-z0-9._-]{1,100})"));
    let mut found: Vec<String> = Vec::new();
    for c in ADDRESS.captures_iter(text) {
        // ("gist.github.com" and "api.github.com" are other places.)
        if c.get(1).is_some_and(|host| !host.as_str().eq_ignore_ascii_case("www.")) || PAGES.contains(&c[2].to_lowercase().as_str()) {
            continue;
        }
        let name = c[3].trim_end_matches('.');
        let repo = format!("{}/{}", &c[2], name.strip_suffix(".git").unwrap_or(name));
        if !repo.ends_with('/') && !found.iter().any(|f| f.eq_ignore_ascii_case(&repo)) {
            found.push(repo);
        }
    }
    found
}

/// The project a GitHub page's title names: "GitHub - owner/name: about it", "Releases ·
/// owner/name · GitHub", and to one who is signed in "owner/name: about it", "Issues · owner/name".
fn in_title(title: &str) -> Option<String> {
    static INNER: LazyLock<Regex> = LazyLock::new(|| re(r"· ([A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100})(?: ·|$)"));
    static FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:GitHub - )?([A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100})(?:: |:?$)"));
    let title = title.trim();
    INNER.captures(title).or_else(|| FIRST.captures(title)).map(|c| c[1].trim_end_matches(':').to_string())
}

// -------------------------------------------------------------------------------- names ----

/// The project of a spoken name, and whether it is plainly the one. GitHub's search finds "rip
/// grep" only by "ripgrep", so the name is looked up as it was said and as one word.
pub async fn by_name(said: &str) -> Result<(Project, bool), String> {
    let clean: String = said.chars().map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { ' ' }).collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let (apart, one) = (words.join("+"), words.concat());
    let mut found: Vec<Project> = Vec::new();
    let mut add = |answer: Value| {
        for p in answer["items"].as_array().into_iter().flatten().filter_map(Project::read) {
            if !found.contains(&p) {
                found.push(p);
            }
        }
        best(&found, said)
    };
    let mut choice = add(api(&format!("search/repositories?q={apart}&per_page=10")).await?);
    if one != apart {
        choice = add(api(&format!("search/repositories?q={one}&per_page=10")).await?);
    }
    // ("zen browser" is zen-browser/desktop: its maker has the name, the project has not.)
    if !choice.as_ref().is_some_and(|(_, sure)| *sure) {
        if let Ok(answer) = api(&format!("search/repositories?q=user:{}+user:{one}&sort=stars&per_page=10", words.join("-"))).await {
            choice = add(answer);
        }
    }
    choice.ok_or_else(|| format!("GitHub has no project called {said} that I can make out. Give me its link"))
}

/// The one of `found` that `said` names. It is plainly that one when it is well known, and its
/// maker carries the name too ("obsidianmd") or no other project comes near it: "spotify" and
/// "steam" are not on GitHub, only things around them are, and "docker" is the name of many.
fn best(found: &[Project], said: &str) -> Option<(Project, bool)> {
    let words: Vec<String> = said.split_whitespace().map(str::to_lowercase).collect();
    let said = plain(said);
    if said.is_empty() {
        return None;
    }
    let own = |p: &Project| plain(p.name()) == said;
    let holds = |p: &Project| plain(p.name()).contains(&said);
    let most = |wanted: &dyn Fn(&Project) -> bool| found.iter().filter(|p| !p.fork && wanted(p)).max_by_key(|p| p.stars);
    // ("obs-studio" and "HeroicGamesLauncher" begin with the word that was said, "heroicons" does not.)
    let begins = |p: &Project| {
        let mut left = said.chars().count();
        let next = p.name().chars().find(|c| {
            let past = left == 0;
            left -= usize::from(!past && c.is_alphanumeric());
            past
        });
        plain(p.name()).starts_with(&said) && !next.is_some_and(char::is_lowercase)
    };
    // ("Telegram Desktop" is telegramdesktop/tdesktop: the words stand in its address and its own words.)
    let of_it = |p: &Project| {
        let text = format!("{} {} {}", p.repo, p.homepage, p.about).to_lowercase();
        words.len() > 1 && words.iter().all(|w| text.contains(w.as_str()))
    };
    let begun = most(&begins);
    let near = most(&|p| holds(p) || of_it(p) || plain(p.owner()) == said);
    // (A namesake is not meant where one that begins with its name is ten times better known, nor
    // one that another is fifty times better known than: a theme is called "telegramdesktop" too.)
    let exact = most(&|p| own(p) || plain(p.title()) == said || plain(&p.about) == said || plain(p.owner()) == format!("{said}desktop")).filter(|p| begun.is_none_or(|b| b.stars < p.stars * 10) && near.is_none_or(|n| n.stars < p.stars * 50));
    if let Some(p) = exact {
        let stars = |wanted: &dyn Fn(&Project) -> bool| most(&|o| o.repo != p.repo && wanted(o)).map_or(0, |o| o.stars);
        let known = own(p) && p.stars * 2 >= stars(&holds) && p.stars >= stars(&own) * 2;
        return Some((p.clone(), p.stars >= 500 && (known || ((holds(p) || plain(p.title()) == said) && plain(p.owner()).contains(&said)))));
    }
    begun.filter(|b| words.len() == 1 && near.is_none_or(|n| n.stars < b.stars * 10)).or(near).map(|p| (p.clone(), false))
}

// --------------------------------------------------------------------------- the screen ----

/// The windows on the screen, the topmost first, his own left out: the page or window title, and
/// whether a browser shows it.
async fn windows() -> Vec<(String, bool)> {
    #[cfg(windows)]
    let open = crate::win32::call(crate::win32::app_windows).await.unwrap_or_default().into_iter().filter(|w| w.pid != std::process::id()).map(|w| (w.title, w.process));
    #[cfg(not(windows))]
    let open = crate::plasma::windows().into_iter().filter(|w| w.pid != std::process::id() && !w.is(crate::plasma::state::MINIMIZED)).map(|w| (w.title, format!("{} {}", w.app_id, w.resource_name)));
    open.map(|(title, program)| (crate::read_later::page_title(&title), crate::read_later::is_browser(&program))).collect()
}

/// The project on Sir's screen, and whether it is plainly the one.
pub async fn on_screen() -> Result<(Project, bool), String> {
    let windows = windows().await;
    let mut tried: Vec<String> = Vec::new();
    for title in windows.iter().filter(|(_, browser)| *browser).filter_map(|(title, _)| in_title(title)) {
        if let Some(found) = there(&title, &mut tried).await? {
            return Ok(found);
        }
    }
    step("Reading your screen");
    let seen = crate::screen::read(crate::screen::Scope::ActiveWindow).await.unwrap_or_default();
    let copied = crate::clipboard::read().await.unwrap_or_default();
    for repo in links(&seen).into_iter().take(3).chain(links(&copied).into_iter().take(1)) {
        if let Some(found) = there(&repo, &mut tried).await? {
            return Ok(found);
        }
    }
    // No GitHub page: what the page in front is called ("LocalSend: Share files to …").
    if let Some((title, true)) = windows.first() {
        let name = title.split([':', '|', '·', '—', '–']).next().unwrap_or("").split(" - ").next().unwrap_or("").trim();
        if !name.is_empty() && name.split_whitespace().count() <= 3 {
            step(format!("Looking for {name} on GitHub"));
            if let Ok((found, _)) = by_name(name).await {
                return Ok((found, false));
            }
        }
    }
    Err("I see no GitHub project on your screen. Give me its link or its name".into())
}

/// A project read off the screen, when it is there (None: it was misread, or tried before).
async fn there(repo: &str, tried: &mut Vec<String>) -> Result<Option<(Project, bool)>, String> {
    if tried.iter().any(|t| t == repo) {
        return Ok(None);
    }
    tried.push(repo.to_string());
    match project(repo).await {
        Ok(p) => Ok(Some((p.clone(), p.stars >= KNOWN))),
        Err(e) if e == NOT_THERE => Ok(None),
        Err(e) => Err(e),
    }
}

/// The project whose address Sir copied.
pub async fn copied() -> Result<(Project, bool), String> {
    let text = crate::clipboard::read().await?;
    let repo = links(&text).into_iter().next().ok_or("there is no GitHub address in your clipboard")?;
    Ok((project(&repo).await?, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_names_its_project_wherever_it_points() {
        for (text, repo) in [
            ("install https://github.com/BurntSushi/ripgrep", "BurntSushi/ripgrep"),
            ("github.com/localsend/localsend.", "localsend/localsend"),
            ("https://www.github.com/obsidianmd/obsidian-releases/releases/latest?x=1", "obsidianmd/obsidian-releases"),
            ("git@github.com:yt-dlp/yt-dlp.git", "yt-dlp/yt-dlp"),
            ("see https://github.com/ggml-org/llama.cpp/blob/master/README.md#build", "ggml-org/llama.cpp"),
        ] {
            assert_eq!(links(text), [repo], "{text}");
        }
        for text in ["https://github.com/topics/rust", "https://gist.github.com/max/0123456789", "https://github.com/BurntSushi", "https://example.com/a/b", "https://mygithub.com/a/b"] {
            assert!(links(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_pages_title_names_its_project() {
        for (title, repo) in [
            ("GitHub - BurntSushi/ripgrep: ripgrep recursively searches directories", Some("BurntSushi/ripgrep")),
            ("BurntSushi/ripgrep: ripgrep recursively searches directories", Some("BurntSushi/ripgrep")),
            ("Releases · localsend/localsend · GitHub", Some("localsend/localsend")),
            ("Release 15.1.0 · BurntSushi/ripgrep", Some("BurntSushi/ripgrep")),
            ("fix/typo: a word by max · Pull Request #12 · yt-dlp/yt-dlp · GitHub", Some("yt-dlp/yt-dlp")),
            ("yt-dlp/README.md at master · yt-dlp/yt-dlp · GitHub", Some("yt-dlp/yt-dlp")),
            ("GitHub - max/tool", Some("max/tool")),
            ("LocalSend: Share files to nearby devices", None),
            ("Inbox (2) · Mail", None),
        ] {
            assert_eq!(in_title(title).as_deref(), repo, "{title}");
        }
    }

    #[test]
    fn a_name_is_the_project_that_most_people_mean_by_it() {
        let p = |repo: &str, stars: u64, about: &str| Project { repo: repo.into(), stars, about: about.into(), ..Project::default() };
        let pick = |found: &[Project], said: &str| best(found, said).map(|(p, sure)| (p.repo, sure));
        let sure = |repo: &str| Some((repo.to_string(), true));
        let asked = |repo: &str| Some((repo.to_string(), false));
        assert_eq!(pick(&[p("max/local-send", 210, ""), p("localsend/localsend", 71_000, ""), p("localsend/protocol", 900, "")], "local send"), sure("localsend/localsend"));
        assert_eq!(pick(&[p("obsidianmd/obsidian-releases", 13_000, ""), p("max/obsidian", 40, "")], "obsidian"), sure("obsidianmd/obsidian-releases"));
        assert_eq!(pick(&[p("microsoft/vscode", 180_000, "Visual Studio Code"), p("max/visual-studio-code-tips", 3_000, "")], "visual studio code"), asked("microsoft/vscode"), "its description alone names it");
        assert_eq!(pick(&[p("spotify/luigi", 18_000, ""), p("max/spotify", 600, ""), p("librespot-org/spotify-player", 6_000, "")], "spotify"), asked("librespot-org/spotify-player"), "there are better known things around it");
        assert_eq!(pick(&[p("max/OBS", 3_400, "The old one"), p("obsproject/obs-studio", 80_000, ""), p("obsidianmd/obsidian-releases", 13_000, "")], "obs"), asked("obsproject/obs-studio"));
        assert_eq!(pick(&[p("max/heroic", 845, ""), p("erika/heroicons", 24_000, ""), p("Heroic-Games-Launcher/HeroicGamesLauncher", 12_900, "")], "heroic"), asked("Heroic-Games-Launcher/HeroicGamesLauncher"), "icons are another word");
        assert_eq!(pick(&[p("max/tool", 12, "")], "tool"), asked("max/tool"));
        assert_eq!(pick(&[p("max/docker", 7_700, ""), p("erika/docker", 7_400, "")], "docker"), asked("max/docker"), "two of the same name");
        assert_eq!(pick(&[p("max/telegramdesktop", 6, "A theme"), p("max/telegram-desktop-tools", 218, ""), p("telegramdesktop/tdesktop", 33_000, "Telegram Desktop messaging app")], "telegram desktop"), asked("telegramdesktop/tdesktop"), "not the namesake nobody knows");
        assert_eq!(pick(&[p("max/GithubDesktopTool", 3_900, ""), Project { homepage: "https://desktop.github.com".into(), ..p("desktop/desktop", 22_000, "Focus on what matters") }], "github desktop"), asked("desktop/desktop"));
        assert_eq!(pick(&[p("max/Telegram", 3_400, "For iOS"), p("erika/Telegram-Android", 30_000, ""), p("telegramdesktop/tdesktop", 33_000, "Telegram Desktop messaging app")], "telegram"), asked("telegramdesktop/tdesktop"), "the one for a PC");
        assert_eq!(pick(&[p("max/youtubemusic", 180, "A theme"), p("erika/simp", 14_000, "An app for YouTube Music")], "youtube music"), asked("erika/simp"));
        assert_eq!(pick(&[p("max/mission-center", 94, ""), p("erika/mission-control", 980, "The center of it all")], "mission center"), asked("max/mission-center"));
        assert_eq!(pick(&[p("modrinth/code", 2_600, ""), p("max/modrinth-downloader", 85, "")], "modrinth"), sure("modrinth/code"), "its maker has the name");
        assert_eq!(pick(&[Project { fork: true, ..p("max/ripgrep", 9_000, "") }, p("BurntSushi/ripgrep", 58_000, "")], "rip grep"), sure("BurntSushi/ripgrep"));
        assert_eq!(pick(&[p("max/other", 5_000, "")], "ripgrep"), None);
        assert_eq!(pick(&[p("max/other", 5_000, "")], "…"), None);
        // A name that says nothing ("cli", "desktop") is its maker's program.
        let httpie = Project::read(&serde_json::json!({"full_name": "httpie/cli", "stargazers_count": 38_000, "description": "\u{1F967} HTTPie CLI  — modern, für alle \u{1F469}\u{200D}\u{1F4BB}"})).unwrap();
        assert_eq!((httpie.title(), httpie.about.as_str()), ("httpie", "HTTPie CLI — modern, für alle"));
        assert_eq!(pick(&[p("max/httpie", 30, ""), httpie], "httpie"), sure("httpie/cli"));
        assert_eq!(pick(&[p("max/zen-browser", 395, "A theme"), p("zen-browser/desktop", 46_000, "Calm")], "zen browser"), sure("zen-browser/desktop"));
        assert_eq!(pick(&[p("zen-browser/desktop", 80, "")], "zen browser"), asked("zen-browser/desktop"), "a little known one");
        assert_eq!(pick(&[p("signalapp/Signal-Android", 28_000, ""), p("signalapp/Signal-Desktop", 16_000, "")], "signal"), sure("signalapp/Signal-Desktop"));
    }

    #[test]
    fn a_releases_files_come_with_their_size_and_checksum() {
        let list = serde_json::json!([
            {"tag_name": "v2", "draft": true, "prerelease": false, "assets": []},
            {"tag_name": "v1", "draft": false, "prerelease": true, "assets": [{"name": "a.zip", "browser_download_url": "https://github.com/max/tool/releases/download/v1/a.zip", "size": 12, "digest": "sha256:ab"}, {"name": "b", "size": 3, "digest": null}]},
        ]);
        let read = read_releases(&list);
        assert_eq!((read.len(), read[0].tag.as_str(), read[0].early), (1, "v1", true));
        assert_eq!((read[0].assets[0].sha256.as_deref(), read[0].assets[1].sha256.as_deref(), read[0].assets[0].size), (Some("ab"), None, 12));
    }
}
