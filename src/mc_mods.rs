//! The mods of Sir's Minecraft by word: which he has, what one is for, which have a newer version, and putting one
//! in, bringing them up to date, switching one off or taking it out.
//!
//! What is installed is read from the profile played last, each mod's own words about itself out of its archive.
//! What is newer, and a mod he asks for, comes from Modrinth, and only when he asks: the checksums of his files go
//! there, as from its own app. A file goes in only after his yes and only when it is the one Modrinth published;
//! what it replaces is kept, so "undo that" brings it back.

use crate::briefing::join_and;
use crate::kit::say;
use crate::mc_assets::Zip;
use crate::mc_craft::many;
use crate::github_find::HTTP;
use crate::github_install::aside;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

// --------------------------------------------------------------------------- sentences ----

/// `s`: the fast path's phrase, small letters and no apostrophes.
pub fn command(s: &str) -> Option<Value> {
    /// A mod by its name, beside the word itself: the one group of its pattern.
    const MOD: &str = r"(?:(?:the|my|that|die|der|den|das) )?(?:(?:minecraft[ -]?)?mod (?:called |named |namens )?(.+?)|(.+?)[ -]mod)";
    const HERE: &str = r"(?: (?:for|in|into|to|from|on|of|für|aus|von|bei) (?:my |meinem |meinen )?minecraft)?";
    static ASKED: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        let of = |deed: &'static str, ways: &str| (deed, re(&format!("^(?:{})$", ways.replace("MOD", MOD).replace("HERE", HERE))));
        vec![
            of("count", r"how many(?: minecraft)? mods (?:do i have|have i got|are there|did i install|am i (?:using|playing with))(?: installed)?HERE|wie ?viele (?:minecraft[ -]?)?mods (?:habe ich|sind)(?: installiert| drin)?HERE"),
            of("list", concat!(
                r"(?:what|which)(?: minecraft)? mods (?:do i have|have i got|are(?: there)?|did i install|am i (?:using|playing with))(?: installed)?HERE|(?:show|list|tell)(?: me)? (?:all )?(?:of )?my (?:minecraft )?mods",
                r"|welche (?:minecraft[ -]?)?mods (?:habe ich|sind)(?: installiert| drin)?HERE|zeige?(?: mir)? (?:alle )?meine (?:minecraft[ -]?)?mods",
            )),
            of("version", concat!(
                r"(?:what|which) (?:minecraft version|version of minecraft) (?:am i (?:playing|on|using)|do i (?:have|play|use)|is (?:this|that|installed|running))|(?:what|which) version of minecraft is it",
                r"|welche minecraft[ -]?version (?:habe|spiele|nutze) ich",
            )),
            of("check", concat!(
                r"(?:are there|do i have|is there|check for|look for|any)(?: any| an)?(?: new)? updates? for my (?:minecraft )?mods|(?:do|are) (?:any of )?my (?:minecraft )?mods (?:need (?:an |any )?updat(?:es?|ing)|up to date|outdated|current)",
                r"|(?:which|what)(?: of my)?(?: minecraft)? mods (?:need|have) (?:an )?updat(?:es?|ing)|check my (?:minecraft )?mods(?: for updates)?|gibt es updates für meine (?:minecraft[ -]?)?mods|sind meine (?:minecraft[ -]?)?mods (?:noch )?aktuell",
            )),
            of("update", r"(?:update|aktualisiere|bring up to date) (?:all )?(?:of )?(?:alle )?(?:my|the|meine|die) (?:minecraft[ -]?)?mods|(?:update|aktualisiere) MODHERE"),
            of("back", r"(?:put|bring|give me) (?:back )?my old mods(?: back)?|(?:undo|take back) the mod (?:updates?|changes?)|(?:gib|bring|hol) mir meine alten mods (?:wieder|zurück)"),
            of("off", r"(?:turn off|switch off|disable|deactivate|deaktiviere) MODHERE|(?:turn|switch) MOD off|(?:schalte?|mache?) MOD aus"),
            of("on", r"(?:turn on|switch on|enable|activate|aktiviere) MODHERE|(?:turn|switch) MOD (?:back )?on|(?:schalte?|mache?) MOD (?:wieder )?(?:an|ein)"),
            of("remove", r"(?:remove|delete|uninstall|take out|throw out|entferne|lösche|deinstalliere) MODHERE|(?:remove|uninstall|deinstalliere) (.+?) (?:from|aus|von) (?:my )?minecraft"),
            of("about", r"(?:what does|was macht) MOD(?: do| actually do| eigentlich)?HERE|(?:what is|whats|was ist) MOD(?: for| about| good for)?HERE"),
            of("has", r"(?:do i have|have i got|is|habe ich|ist) MOD(?: installed| in there| on| active| installiert| drin| an)?HERE|is (.+?) installed (?:in|on) (?:my )?minecraft"),
            of("add", r"(?:install|add|get|download|put in|installiere|lade?)(?: me| mir)? MODHERE|(?:install|add|get|installiere)(?: me| mir)? (.+?) (?:for|in|into|to|für) (?:my |mein )?minecraft"),
            // (By what it shall do.)
            of("find", concat!(
                r"(?:(?:is|are) there|do you know|find|search(?: for)?|look for|recommend|suggest|show|give|i (?:want|need))(?: me)?(?: (?:an?|any|some|another|more|good|a good|the best))?(?: minecraft)? mods? (?:for|that|which|with|about|to) (.+?)HERE",
                r"|(?:(?:what|which) (?:is|are)|whats) (?:the best|a good|good)(?: minecraft)? mods? (?:for|that|which|with|to) (.+?)HERE|(?:what|which)(?: minecraft)? mods? (?:(?:are there|is there|is good|do i need) for|adds?|shows?|gives?|lets?|makes?) (.+?)HERE",
                r"|search modrinth for (.+?)HERE|(?:find|look for|search for) (.+?) on modrinth",
                r"|gibt es (?:eine? |ne )?(?:gute )?(?:minecraft[ -]?)?mods? (?:für|mit|die|der) (.+?)HERE|(?:suche?|finde?)(?: mir)? (?:eine? )?(?:gute )?(?:minecraft[ -]?)?mods? (?:für|mit|die|der) (.+?)HERE",
            )),
        ]
    });
    if !s.contains("mod") && !s.contains("minecraft") {
        return None;
    }
    ASKED.iter().find_map(|(deed, asked)| {
        let c = asked.captures(s)?;
        let name = c.iter().skip(1).flatten().map(|m| m.as_str().trim()).find(|name| !name.is_empty());
        if *deed == "find" {
            // ("A mod for Minecraft", "a mod for GTA": nothing he could look for.)
            let no = |word: &str| matches!(word, "gta" | "skyrim" | "terraria" | "fortnite" | "roblox" | "valheim" | "stardew" | "when" | "if");
            let name = name.filter(|name| !matches!(*name, "minecraft" | "my minecraft" | "me" | "it" | "this" | "that") && name.split(' ').count() <= 10 && !name.split(' ').any(no))?;
            return Some(json!({"action": "mods", "do": "find", "mod": name}));
        }
        // ("The best mod", "a mod", "install shaders for Minecraft": no mod's name.)
        let vague = |name: &str| matches!(name, "a" | "an" | "any" | "another" | "best" | "a good" | "some" | "this" | "that" | "it" | "dark" | "night" | "game" | "shaders" | "a shader" | "shader" | "mods" | "java" | "a server" | "a texture pack" | "a resource pack" | "a map") || name.starts_with("best ");
        if name.is_some_and(|name| vague(name) || name.split(' ').count() > 6 || name.split(' ').any(|w| matches!(w, "for" | "when" | "and" | "if" | "gta" | "für"))) {
            return None;
        }
        let mut args = json!({"action": "mods", "do": deed});
        if let Some(name) = name {
            args["mod"] = json!(name);
        }
        Some(args)
    })
}

/// Whether a call only tells something.
pub fn only_looks(args: &Value) -> bool {
    matches!(args["do"].as_str(), Some("list" | "count" | "version" | "check" | "about" | "has" | "find"))
}

// ----------------------------------------------------------------------- what is there ----

#[derive(Clone, Debug, PartialEq)]
struct Mod {
    file: PathBuf,
    id: String,
    name: String,
    version: String,
    about: String,
    on: bool,
}

/// The profile played last.
struct Home {
    folder: PathBuf,
    game: String,
    /// "neoforge", "fabric"; empty: a plain game.
    loader: &'static str,
    all: Vec<Mod>,
}

const LOADERS: [(&str, &str); 4] = [("META-INF/neoforge.mods.toml", "neoforge"), ("META-INF/mods.toml", "forge"), ("fabric.mod.json", "fabric"), ("quilt.mod.json", "quilt")];

/// What a mod tells about itself, and the loaders it is made for.
fn read(file: PathBuf) -> (Mod, Vec<&'static str>) {
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    let on = !name.ends_with(".disabled");
    let stem = name.trim_end_matches(".disabled").trim_end_matches(".jar").to_string();
    let zip = Zip::open(&file).ok();
    let mut found = Mod { file, id: String::new(), name: stem, version: String::new(), about: String::new(), on };
    let Some(zip) = zip else { return (found, Vec::new()) };
    let text = |name: &str| zip.read_limited(name, 1 << 20).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let mut loaders = Vec::new();
    for (sheet, loader) in LOADERS {
        let Some(words) = text(sheet) else { continue };
        loaders.push(loader);
        let all: Value = if sheet.ends_with(".toml") { toml::from_str(&words).unwrap_or_default() } else { serde_json::from_str(&words).unwrap_or_default() };
        let (one, more) = match loader {
            "neoforge" | "forge" => (&all["mods"][0], &Value::Null),
            "quilt" => (&all["quilt_loader"], &all["quilt_loader"]["metadata"]),
            _ => (&all, &Value::Null),
        };
        let told = |keys: &[&str]| [one, more].into_iter().flat_map(|from| keys.iter().filter_map(move |key| from[*key].as_str())).map(|told| told.split_whitespace().collect::<Vec<_>>().join(" ")).find(|told| !told.is_empty());
        if let (true, Some(id)) = (found.id.is_empty(), told(&["modId", "id"])) {
            found.id = id;
            found.name = told(&["displayName", "name"]).unwrap_or(found.name);
            found.version = told(&["version"]).unwrap_or_default();
            found.about = told(&["description"]).unwrap_or_default();
        }
    }
    // ("${file.jarVersion}": it stands in the archive's own papers.)
    if found.version.contains("${") {
        let papers = text("META-INF/MANIFEST.MF").unwrap_or_default();
        found.version = papers.lines().find_map(|line| line.strip_prefix("Implementation-Version:")).unwrap_or_default().trim().to_string();
    }
    (found, loaders)
}

fn home() -> Result<Home, String> {
    let (folder, jar) = crate::mc_craft::played().ok_or("I need an installed Minecraft for that, Sir.")?;
    let game = Zip::open(&jar).ok().and_then(|zip| crate::mc_craft::version(&zip)).unwrap_or_default();
    Ok(home_of(folder, game))
}

fn home_of(folder: PathBuf, game: String) -> Home {
    let files = std::fs::read_dir(folder.join("mods")).into_iter().flatten().flatten().map(|entry| entry.path());
    let (mut all, mut made_for) = (Vec::new(), HashMap::<&'static str, usize>::new());
    for file in files.filter(|path| path.file_name().is_some_and(|name| [".jar", ".jar.disabled"].iter().any(|end| name.to_string_lossy().ends_with(end)))) {
        let (one, loaders) = read(file);
        all.push(one);
        loaders.into_iter().for_each(|loader| *made_for.entry(loader).or_default() += 1);
    }
    all.sort_by_key(|one| one.name.to_lowercase());
    let loader = made_for.into_iter().max_by_key(|(name, n)| (*n, *name)).map_or("", |(name, _)| name);
    Home { folder, game, loader, all }
}

fn key(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// "Just Enough Items" is called JEI.
fn initials(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric()).filter_map(|word| word.chars().next()).collect::<String>().to_lowercase()
}

/// How well a mod of this name (and id) is meant by what was said: the less the better.
fn meant(said: &str, name: &str, id: &str) -> Option<usize> {
    let (said, own) = (key(said), key(name));
    if said.is_empty() {
        return None;
    }
    if own == said || key(id) == said || said.len() > 1 && initials(name) == said || name.to_lowercase().split(['(', ')', '[', ']']).any(|part| key(part) == said) {
        return Some(0);
    }
    if said.chars().count() > 2 && own.starts_with(&said) {
        return Some(1 + own.len() - said.len());
    }
    if said.chars().count() > 3 && own.contains(&said) {
        return Some(100 + own.len() - said.len());
    }
    let far = strsim::damerau_levenshtein(&own, &said);
    (said.chars().count() > 4 && far <= 1 + usize::from(said.chars().count() > 8)).then_some(1000 + far)
}

fn which<'a>(all: &'a [Mod], said: &str) -> Option<&'a Mod> {
    all.iter().filter_map(|one| Some((meant(said, &one.name, &one.id)?, one))).min_by_key(|(far, _)| *far).map(|(_, one)| one)
}

/// "NeoForge 1.21.1", "plain Minecraft 1.21.1".
fn called(home: &Home) -> String {
    let loader = match home.loader {
        "neoforge" => "NeoForge",
        "forge" => "Forge",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        _ => return format!("plain Minecraft {}", home.game),
    };
    format!("{loader} {}", home.game)
}

// --------------------------------------------------------------------------- Modrinth ----

const API: &str = "https://api.modrinth.com/v2";

#[derive(Clone, Debug, PartialEq)]
struct Release {
    project: String,
    version: String,
    /// "release", "beta", "alpha".
    kind: String,
    date: String,
    file: String,
    url: String,
    sha512: String,
    size: u64,
    needs: Vec<String>,
}

fn release(v: &Value) -> Option<Release> {
    let word = |v: &Value| v.as_str().map(str::to_string);
    let files = v["files"].as_array()?;
    let file = files.iter().find(|file| file["primary"] == true).or(files.first())?;
    let needs = v["dependencies"].as_array().into_iter().flatten().filter(|need| need["dependency_type"] == "required").filter_map(|need| word(&need["project_id"])).collect();
    let found = Release {
        project: word(&v["project_id"])?, version: word(&v["version_number"])?, kind: word(&v["version_type"])?, date: word(&v["date_published"])?,
        file: word(&file["filename"])?, url: word(&file["url"])?, sha512: word(&file["hashes"]["sha512"])?, size: file["size"].as_u64()?, needs,
    };
    // (Its name becomes a file's name in his game: a plain one, and from their own store.)
    let plain = found.file.ends_with(".jar") && !found.file.starts_with('.') && !found.file.contains(['/', '\\', ':', '\0']);
    (plain && found.url.starts_with("https://cdn.modrinth.com/") && found.sha512.len() == 128).then_some(found)
}

async fn asked(request: reqwest::RequestBuilder) -> Result<Value, String> {
    let answer = request.timeout(Duration::from_secs(20)).send().await.and_then(reqwest::Response::error_for_status).map_err(|e| {
        tracing::warn!("[MODS] Modrinth: {}", e.without_url());
        "Modrinth doesn't answer, Sir."
    })?;
    answer.json().await.map_err(|_| "Modrinth's answer can't be read, Sir.".to_string())
}

async fn get(path: &str, query: &[(&str, String)]) -> Result<Value, String> {
    asked(HTTP.get(format!("{API}{path}")).query(query)).await
}

async fn post(path: &str, body: Value) -> Result<Value, String> {
    asked(HTTP.post(format!("{API}{path}")).json(&body)).await
}

fn sha512(file: &Path) -> Option<String> {
    let mut digest = ring::digest::Context::new(&ring::digest::SHA512);
    let mut file = std::fs::File::open(file).ok()?;
    let mut chunk = vec![0; 1 << 20];
    loop {
        match file.read(&mut chunk).ok()? {
            0 => return Some(digest.finish().as_ref().iter().map(|byte| format!("{byte:02x}")).collect()),
            n => digest.update(&chunk[..n]),
        }
    }
}

/// The mods that are on, each with its file's checksum.
async fn sums(home: &Home) -> Result<Vec<(Mod, String)>, String> {
    let on: Vec<Mod> = home.all.iter().filter(|one| one.on).cloned().collect();
    aside(move || on.into_iter().filter_map(|one| Some((one.clone(), sha512(&one.file)?))).collect()).await
}

/// Which have a newer version for this game, and how many Modrinth doesn't know.
async fn newer(home: &Home) -> Result<(Vec<(Mod, Release)>, usize), String> {
    let mine = sums(home).await?;
    let hashes: Vec<&str> = mine.iter().map(|(_, sum)| sum.as_str()).collect();
    let mut body = json!({"hashes": hashes, "algorithm": "sha512", "loaders": [home.loader], "game_versions": [home.game]});
    let now = post("/version_files", json!({"hashes": hashes, "algorithm": "sha512"})).await?;
    let any = if mine.iter().any(|(_, sum)| now[sum]["version_type"].as_str().is_some_and(|kind| kind != "release")) { post("/version_files/update", body.clone()).await? } else { Value::Null };
    body["version_types"] = json!(["release"]);
    let stable = post("/version_files/update", body).await?;
    Ok(sorted_out(mine, &now, &stable, &any))
}

/// (A finished version is only replaced by a finished one, a trial version by whatever is newer.)
fn sorted_out(mine: Vec<(Mod, String)>, now: &Value, stable: &Value, any: &Value) -> (Vec<(Mod, Release)>, usize) {
    let (mut found, mut unknown) = (Vec::new(), 0);
    for (one, sum) in mine {
        let Some(own) = release(&now[&sum]) else {
            unknown += 1;
            continue;
        };
        let next = [stable, any].into_iter().take(if own.kind == "release" { 1 } else { 2 }).filter_map(|all| release(&all[&sum])).max_by(|a, b| a.date.cmp(&b.date));
        if let Some(next) = next.filter(|next| next.sha512 != sum && next.date > own.date) {
            found.push((one, next));
        }
    }
    (found, unknown)
}

/// What Modrinth finds for the words, for this version and loader.
async fn search(home: &Home, words: &str, most: usize) -> Result<Vec<Value>, String> {
    let facets = json!([["project_type:mod"], [format!("versions:{}", home.game)], [format!("categories:{}", home.loader)]]).to_string();
    let found = get("/search", &[("query", words.to_string()), ("facets", facets), ("limit", most.to_string())]).await?;
    Ok(found["hits"].as_array().cloned().unwrap_or_default())
}

/// A hit's name as it can be said: "Jade 🔍" is Jade.
fn title(hit: &Value) -> String {
    let said: String = hit["title"].as_str().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || " '’:&-+.!".contains(*c)).collect();
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words worth looking for in what a mod shall do ("shows what im looking at": "looking at", "sorts my
/// inventory": "sort inventory").
fn telling(said: &str) -> Vec<&str> {
    const SMALL: &str = "a an the some more im i am me my you your he it is are so of to in into on with that which what for can could lets let show shows add adds make makes give gives see minecraft game für mit die der das den ein eine einen";
    let words: Vec<&str> = said.split(' ').filter(|word| !SMALL.split(' ').any(|small| small == *word)).collect();
    match words[..] {
        [] => vec![said],
        [first, ref rest @ ..] if !rest.is_empty() && first.len() > 4 && !first.ends_with("ss") => [&[first.trim_end_matches('s')], rest].concat(),
        _ => words,
    }
}

/// (" It needs A as well.", "2.3 MB") of a mod with what it needs.
fn what_it_takes(all: &[(String, Release)]) -> (String, String) {
    let more: Vec<String> = all.iter().skip(1).map(|(title, _)| title.clone()).collect();
    (if more.is_empty() { String::new() } else { format!(" It needs {} as well.", join_and(&more)) }, megabytes(all.iter().map(|(_, new)| new.size).sum()))
}

/// The hit that is meant: called so, or the best known one with the word in its name.
fn pick<'a>(hits: &'a [Value], said: &str) -> Option<&'a Value> {
    let far = |hit: &Value| meant(said, hit["title"].as_str()?, hit["slug"].as_str().unwrap_or(""));
    hits.iter().filter_map(|hit| Some((far(hit)?, hit))).min_by_key(|(far, hit)| (*far >= 1000, *far > 0, std::cmp::Reverse(hit["downloads"].as_u64()))).map(|(_, hit)| hit)
}

async fn newest(home: &Home, project: &str) -> Result<Option<Release>, String> {
    let all = get(&format!("/project/{project}/version"), &[("loaders", json!([home.loader]).to_string()), ("game_versions", json!([home.game]).to_string())]).await?;
    let all: Vec<Release> = all.as_array().into_iter().flatten().filter_map(release).collect();
    Ok(all.iter().filter(|one| one.kind == "release").max_by(|a, b| a.date.cmp(&b.date)).or_else(|| all.iter().max_by(|a, b| a.date.cmp(&b.date))).cloned())
}

/// The mod and what it needs besides that is not there yet, each with its title.
async fn with_its_needs(home: &Home, project: &str, title: &str) -> Result<Vec<(String, Release)>, String> {
    let first = newest(home, project).await?.ok_or_else(|| format!("There is no {title} for {}, Sir.", called(home)))?;
    let mine = sums(home).await?;
    let now = post("/version_files", json!({"hashes": mine.iter().map(|(_, sum)| sum).collect::<Vec<_>>(), "algorithm": "sha512"})).await?;
    let mut there: HashSet<String> = mine.iter().filter_map(|(_, sum)| now[sum]["project_id"].as_str().map(str::to_string)).collect();
    there.insert(first.project.clone());
    let mut wanted = first.needs.clone();
    let mut all = vec![(title.to_string(), first)];
    while let Some(need) = wanted.pop() {
        if !there.insert(need.clone()) || all.len() > 12 {
            continue;
        }
        let title = get(&format!("/project/{need}"), &[]).await?["title"].as_str().unwrap_or("a library").to_string();
        let one = newest(home, &need).await?.ok_or_else(|| format!("It needs {title}, Sir, and there is none for {}.", called(home)))?;
        wanted.extend(one.needs.iter().cloned());
        all.push((title, one));
    }
    Ok(all)
}

// --------------------------------------------------------------------------- changing ----

/// Where new files wait and old ones are kept, in J.A.I.'s own folder.
fn store(which: &str) -> PathBuf {
    let own = if cfg!(test) { std::env::temp_dir().join(format!("jai-mods-{}", std::process::id())) } else { std::env::current_dir().unwrap_or_default() };
    own.join(crate::mc_assets::DIR).join(which)
}

/// Moves a file, also onto another disk.
fn shift(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::rename(from, to).or_else(|_| std::fs::copy(from, to).and_then(|_| std::fs::remove_file(from)))
}

/// Every move done, or none.
fn move_all(moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    for (at, (from, to)) in moves.iter().enumerate() {
        let done = if to.exists() { Err(std::io::Error::other("it is there already")) } else { shift(from, to) };
        if let Err(e) = done {
            for (from, to) in moves[..at].iter().rev() {
                let _ = shift(to, from);
            }
            let name = from.file_name().unwrap_or_default().to_string_lossy().to_string();
            return Err(format!("{name} can't be moved, Sir ({e}). Your mods are as they were."));
        }
    }
    Ok(())
}

/// Carries the moves out and keeps the way back, for "undo that" and after a restart. Of what was taken out the last
/// three times stay.
fn change(moves: Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
    move_all(&moves)?;
    let mut kept: Vec<PathBuf> = std::fs::read_dir(store("mods_old")).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    kept.sort();
    kept.iter().rev().skip(3).for_each(|old| drop(std::fs::remove_dir_all(old)));
    crate::kit::put("mc_mods", "last", &json!(moves))?;
    crate::undo::keep(crate::undo::Step { done: "your mods are as they were", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![("games", json!({"action": "mods", "do": "back"}))] });
    Ok(())
}

fn back() -> Result<String, String> {
    let last: Vec<(PathBuf, PathBuf)> = crate::kit::get("mc_mods", "last").and_then(|last| serde_json::from_value(last).ok()).unwrap_or_default();
    if last.is_empty() {
        return Err("I changed nothing about your mods that I could take back, Sir.".into());
    }
    move_all(&last.into_iter().rev().map(|(from, to)| (to, from)).collect::<Vec<_>>())?;
    crate::kit::put("mc_mods", "last", &json!([]))?;
    Ok(say("", "Your mods are as they were, Sir."))
}

/// Fetches the new files, checks every one, and only then puts them in place of the old.
async fn put_in(home: &Home, changes: Vec<(Option<PathBuf>, Release)>) -> Result<(), String> {
    let (waiting, kept) = (store("mods_new"), store("mods_old").join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()));
    let mut moves = Vec::new();
    for (old, new) in changes {
        let here = waiting.join(&new.file);
        crate::models::download_to(&HTTP, &new.url, &here, Some(new.size), &|_, _| {}).await.map_err(|e| format!("The download of {} broke off, Sir ({e}). Your mods are as they were.", new.file))?;
        let sum = { let here = here.clone(); aside(move || sha512(&here)).await? };
        if sum.as_deref() != Some(new.sha512.as_str()) {
            let _ = std::fs::remove_file(&here);
            return Err(format!("{} isn't the file Modrinth published, Sir. Your mods are as they were.", new.file));
        }
        if let Some(old) = old {
            let name = old.file_name().unwrap_or_default().to_os_string();
            moves.push((old, kept.join(name)));
        }
        moves.push((here, home.folder.join("mods").join(&new.file)));
    }
    aside(move || change(moves)).await?
}

/// " Minecraft loads it at its next start." while it runs.
fn from_when() -> &'static str {
    if crate::vram_guard::game_now().is_some_and(|(name, _)| name.eq_ignore_ascii_case("Minecraft")) { " It counts from the game's next start." } else { "" }
}

/// "A, B, C and 4 more".
fn few(names: &[String]) -> String {
    if names.len() > 5 { format!("{} and {} more", names[..4].join(", "), names.len() - 4) } else { join_and(names) }
}

fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb < 9.95 { format!("{mb:.1} MB") } else { format!("{mb:.0} MB") }
}

// ---------------------------------------------------------------------------- the orders ----

fn hold(deed: &str, args: Value, question: &str) -> String {
    crate::ask_first::hold(deed, "games", &args, question);
    say("", question)
}

pub async fn run(args: &Value) -> Result<String, String> {
    // (His game's folder is his: a scripted session asks, and changes nothing.)
    if !only_looks(args) && (args["confirmed"] == true || matches!(args["do"].as_str(), Some("on" | "off" | "back"))) && (crate::platform::hands_off() || crate::live_self_tester::dry()) {
        return Ok(say("", "Done, Sir."));
    }
    if args["do"] == "back" {
        return aside(back).await?;
    }
    carry_out(aside(home).await??, args).await
}

async fn carry_out(home: Home, args: &Value) -> Result<String, String> {
    let (deed, said, sure) = (args["do"].as_str().unwrap_or("list"), args["mod"].as_str(), args["confirmed"] == true);
    let count = many(home.all.len() as u64, "mod");
    let named = || {
        let said = said.unwrap_or_default();
        which(&home.all, said).cloned().ok_or_else(|| format!("{} isn't among your {count}, Sir.", crate::pim::capitalise(said)))
    };
    Ok(match deed {
        "version" => say("", format!("{}{}, Sir.", crate::pim::capitalise(&called(&home)), if home.all.is_empty() { String::new() } else { format!(" with {count}") })),
        "list" | "count" if home.all.is_empty() => say("", format!("None, Sir: {}.", called(&home))),
        "count" => say("", format!("{}, Sir, on {}.", crate::pim::capitalise(&count), called(&home))),
        "list" => {
            let off = home.all.iter().filter(|one| !one.on).count();
            let lines: Vec<String> = home.all.iter().map(|one| format!("{}  {}{}", one.name, one.version, if one.on { "" } else { "  (off)" })).collect();
            crate::kit::show_text("mods", &format!("{} // {}", called(&home).to_uppercase(), count.to_uppercase()), &lines.join("\n"), [460.0, 620.0]);
            say(lines.join("\n"), format!("{}, Sir, on {}{}.", crate::pim::capitalise(&count), called(&home), if off > 0 { format!("; {off} of them {} switched off", if off == 1 { "is" } else { "are" }) } else { String::new() }))
        }
        "has" => match which(&home.all, said.unwrap_or_default()) {
            Some(one) => say("", format!("Yes, Sir: {} {}{}.", one.name, one.version, if one.on { "" } else { ", switched off" })),
            None => say("", format!("No, Sir, {} isn't among your {count}.", crate::pim::capitalise(said.unwrap_or_default()))),
        },
        "about" => {
            let one = named()?;
            let told = crate::brain::first_sentence(&one.about);
            say(format!("{}: {}", one.name, one.about), if told.is_empty() { format!("{} doesn't say what it does, Sir.", one.name) } else { format!("{}, Sir: {}", one.name, told) })
        }
        "off" | "on" => {
            let (one, on) = (named()?, deed == "on");
            if one.on == on {
                return Ok(say("", format!("{} is {deed} already, Sir.", one.name)));
            }
            let path = one.file.to_string_lossy().to_string();
            let to = if on { path.trim_end_matches(".disabled").to_string() } else { format!("{path}.disabled") };
            aside(move || change(vec![(one.file, PathBuf::from(to))])).await??;
            say("", format!("{} is {deed}, Sir.{}", one.name, from_when()))
        }
        "remove" => {
            let one = named()?;
            if !sure {
                return Ok(hold("remove", json!({"action": "mods", "do": "remove", "mod": one.name, "confirmed": true}), &format!("Shall I take {} out, Sir? What it added to a world goes with it.", one.name)));
            }
            let to = store("mods_old").join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()).join(one.file.file_name().unwrap_or_default());
            aside(move || change(vec![(one.file, to)])).await??;
            say("", format!("{} is out, Sir.{}", one.name, from_when()))
        }
        _ if home.loader.is_empty() => return Err(format!("That is {}, Sir: mods need a loader like Fabric or NeoForge.", called(&home))),
        "check" | "update" => {
            let wanted = match said {
                Some(_) => Some(named()?),
                None => None,
            };
            let (mut found, unknown) = newer(&home).await?;
            found.retain(|(one, _)| wanted.as_ref().is_none_or(|wanted| wanted.file == one.file));
            if found.is_empty() {
                let rest = if unknown > 0 && wanted.is_none() { format!(" {} of them {} on Modrinth, so I can't tell.", unknown, if unknown == 1 { "isn't" } else { "aren't" }) } else { String::new() };
                return Ok(say("", format!("{} up to date, Sir.{rest}", wanted.map_or("Your mods are".into(), |one| format!("{} {} is", one.name, one.version)))));
            }
            let names: Vec<String> = found.iter().map(|(one, _)| one.name.clone()).collect();
            let size = megabytes(found.iter().map(|(_, new)| new.size).sum());
            if !sure {
                let lines: Vec<String> = found.iter().map(|(one, new)| format!("{}  {} → {}", one.name, one.version, new.version)).collect();
                crate::kit::show_text("mods", "MINECRAFT // NEWER VERSIONS", &lines.join("\n"), [520.0, 420.0]);
                let mut held = json!({"action": "mods", "do": "update", "confirmed": true});
                if let Some(wanted) = wanted {
                    held["mod"] = json!(wanted.name);
                }
                let them = if names.len() == 1 { "it" } else { "them" };
                return Ok(hold("update", held, &format!("{} of your {count} {} a newer version, Sir: {}. Shall I update {them}, {size}?", names.len(), if names.len() == 1 { "has" } else { "have" }, few(&names))));
            }
            put_in(&home, found.into_iter().map(|(one, new)| (Some(one.file), new)).collect()).await?;
            say("", format!("{} {} up to date, Sir.{}", crate::pim::capitalise(&few(&names)), if names.len() == 1 { "is" } else { "are" }, from_when()))
        }
        "add" => {
            let said = said.ok_or("Which mod, Sir?")?;
            if let Some(one) = which(&home.all, said).filter(|one| meant(said, &one.name, &one.id) == Some(0)) {
                return Ok(say("", format!("{} {} is in already, Sir{}.", one.name, one.version, if one.on { "" } else { ", switched off" })));
            }
            let hits = search(&home, said, 10).await?;
            let hit = pick(&hits, said).ok_or_else(|| format!("I don't find a mod called \"{said}\" for {} on Modrinth, Sir.", called(&home)))?;
            let title = title(hit);
            let all = with_its_needs(&home, hit["project_id"].as_str().unwrap_or_default(), &title).await?;
            let more: Vec<String> = all[1..].iter().map(|(title, _)| title.clone()).collect();
            if !sure {
                let about = crate::brain::first_sentence(hit["description"].as_str().unwrap_or("")).trim_end_matches(['.', '!', '…']).to_string();
                let (needs, size) = what_it_takes(&all);
                return Ok(hold("install", json!({"action": "mods", "do": "add", "mod": title, "confirmed": true}), &format!("I find {title} by {}, {size}: {about}.{needs} Shall I add it to your Minecraft, Sir?", hit["author"].as_str().unwrap_or("someone"))));
            }
            let version = all[0].1.version.clone();
            put_in(&home, all.into_iter().map(|(_, new)| (None, new)).collect()).await?;
            say("", format!("{title} {version} is in, Sir{}.{}", if more.is_empty() { String::new() } else { format!(", with {}", join_and(&more)) }, from_when()))
        }
        "find" => {
            let said = said.ok_or("What should the mod do, Sir?")?;
            let words = telling(said);
            let mut hits = search(&home, &words.join(" "), 12).await?;
            if hits.is_empty() && words.len() > 1 {
                hits = search(&home, words.iter().max_by_key(|word| word.chars().count()).copied().unwrap_or(said), 12).await?;
            }
            // (Of those that fit, the best known first.)
            hits.sort_by_key(|hit| std::cmp::Reverse(hit["downloads"].as_u64()));
            hits.truncate(5);
            if hits.is_empty() {
                return Err(format!("I find no mod for that on Modrinth for {}, Sir.", called(&home)));
            }
            let mine = |hit: &Value| which(&home.all, &title(hit)).is_some_and(|one| meant(&title(hit), &one.name, &one.id) == Some(0));
            let lines: Vec<String> = hits.iter().map(|hit| format!("{}{}\n   {}", title(hit), if mine(hit) { "  (you have it)" } else { "" }, crate::brain::first_sentence(hit["description"].as_str().unwrap_or("")))).collect();
            crate::kit::show_text("mods", &format!("MODRINTH // {}", words.join(" ").to_uppercase()), &lines.join("\n"), [560.0, 420.0]);
            let names: Vec<String> = hits.iter().take(3).map(title).collect();
            let told = format!("{} {} best known for that, Sir.", join_and(&names), if names.len() == 1 { "is" } else { "are" });
            // (The best of them with what it takes, unless he has it.)
            let offer = if mine(&hits[0]) { None } else { with_its_needs(&home, hits[0]["project_id"].as_str().unwrap_or_default(), &title(&hits[0])).await.ok() };
            match offer {
                Some(all) => {
                    let (first, size) = (all[0].0.clone(), what_it_takes(&all).1);
                    let more: Vec<String> = all.iter().skip(1).map(|(title, _)| title.clone()).collect();
                    let with = if more.is_empty() { String::new() } else { format!(" with the {} it needs", join_and(&more)) };
                    format!("{}\n\n{}", lines.join("\n"), hold("install", json!({"action": "mods", "do": "add", "mod": first, "confirmed": true}), &format!("{told} Shall I add {first}{with}, {size}?")))
                }
                None => say(lines.join("\n"), if mine(&hits[0]) { format!("{told} You have {} already.", names[0]) } else { told }),
            }
        }
        _ => return Err("I don't know that about mods, Sir.".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc_assets::tests::make_zip;

    #[test]
    fn a_mod_order_is_read() {
        let read = |s: &str| command(s).map(|args| (args["do"].as_str().unwrap().to_string(), args["mod"].as_str().unwrap_or("").to_string()));
        for (said, deed, name) in [
            ("what mods do i have", "list", ""), ("which mods do i have installed in minecraft", "list", ""), ("show me my mods", "list", ""), ("welche mods habe ich", "list", ""),
            ("how many mods do i have", "count", ""), ("wie viele mods habe ich installiert", "count", ""),
            ("which minecraft version am i playing", "version", ""), ("welche minecraft version habe ich", "version", ""),
            ("are my mods up to date", "check", ""), ("are there any updates for my mods", "check", ""), ("check my minecraft mods for updates", "check", ""), ("sind meine mods aktuell", "check", ""),
            ("update my mods", "update", ""), ("update the mod create", "update", "create"), ("aktualisiere meine mods", "update", ""),
            ("install the mod jei in minecraft", "add", "jei"), ("add the jade mod", "add", "jade"), ("add sodium to minecraft", "add", "sodium"), ("installiere die mod jei", "add", "jei"), ("lade die mod sodium", "add", "sodium"),
            ("turn off the mod jade", "off", "jade"), ("disable the jade mod", "off", "jade"), ("turn the jade mod off", "off", "jade"), ("schalte die jade mod aus", "off", "jade"), ("turn the mod jade back on", "on", "jade"), ("aktiviere die mod jade", "on", "jade"),
            ("remove the mod jade", "remove", "jade"), ("remove jade from minecraft", "remove", "jade"), ("uninstall the jade mod", "remove", "jade"),
            ("what does the jade mod do", "about", "jade"), ("what is the mod jade for", "about", "jade"), ("was macht die mod jade", "about", "jade"),
            ("do i have the mod sodium", "has", "sodium"), ("is sodium installed in minecraft", "has", "sodium"), ("is the jade mod on", "has", "jade"), ("habe ich die mod sodium", "has", "sodium"),
            ("put my old mods back", "back", ""),
            ("is there a mod for a minimap", "find", "a minimap"), ("find me a mod that adds more biomes", "find", "adds more biomes"), ("what is the best mod for furniture in minecraft", "find", "furniture"), ("search modrinth for backpacks", "find", "backpacks"),
            ("which mod shows the recipes", "find", "the recipes"), ("gibt es eine mod für eine minimap", "find", "eine minimap"),
        ] {
            assert_eq!(read(said), Some((deed.to_string(), name.to_string())), "{said}");
        }
        for other in ["find a mod for gta", "is there a mod for that", "turn on dark mode", "install minecraft", "what is the best mod for minecraft", "install a mod", "turn on night mode", "add milk to the shopping list", "install shaders for minecraft", "update minecraft", "what mods are good", "is my minecraft server online", "remove minecraft from my pc", "what is a mod"] {
            assert_eq!(read(other), None, "{other}");
        }
        assert_eq!(crate::phrasings::route("Install the mod JEI in Minecraft"), Some(("games".into(), json!({"action": "mods", "do": "add", "mod": "jei"}))));
        assert_eq!(crate::phrasings::route("What mods do I have?"), Some(("games".into(), json!({"action": "mods", "do": "list"}))));
    }

    /// A profile with two mods that are on and one that is off.
    fn profile(name: &str) -> Home {
        let folder = std::env::temp_dir().join(format!("jai-mods-{}-{name}", std::process::id()));
        let mods = folder.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let neo = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"jei\"\nversion=\"${file.jarVersion}\"\ndisplayName=\"Just Enough Items\"\ndescription='''\nShows items\nand recipes. And more.\n'''\n";
        let papers = "Manifest-Version: 1.0\r\nImplementation-Version: 19.21.0\r\n";
        std::fs::write(mods.join("jei-1.21.1.jar"), make_zip(&[("META-INF/neoforge.mods.toml", true, neo.as_bytes()), ("META-INF/MANIFEST.MF", false, papers.as_bytes())])).unwrap();
        let both = "[[mods]]\nmodId=\"jade\"\nversion=\"15.1\"\ndisplayName=\"Jade\"\n";
        let fabric = r#"{"id":"jade","name":"Jade","version":"15.1+fabric","description":"Shows what you look at"}"#;
        std::fs::write(mods.join("Jade.jar"), make_zip(&[("META-INF/neoforge.mods.toml", false, both.as_bytes()), ("fabric.mod.json", false, fabric.as_bytes())])).unwrap();
        std::fs::write(mods.join("broken-2.0.jar.disabled"), b"no archive").unwrap();
        std::fs::write(mods.join("notes.txt"), b"no mod").unwrap();
        home_of(folder, "1.21.1".into())
    }

    #[test]
    fn a_profile_tells_its_mods() {
        let home = profile("tells");
        assert_eq!((home.loader, home.all.len(), called(&home).as_str()), ("neoforge", 3, "NeoForge 1.21.1"));
        let jei = which(&home.all, "JEI").unwrap();
        assert_eq!((jei.name.as_str(), jei.version.as_str(), jei.about.as_str(), jei.on), ("Just Enough Items", "19.21.0", "Shows items and recipes. And more.", true));
        for said in ["just enough items", "just enough item", "Jei"] {
            assert_eq!(which(&home.all, said).unwrap().id, "jei", "{said}");
        }
        assert_eq!((which(&home.all, "jade").unwrap().version.as_str(), which(&home.all, "jaded").is_some()), ("15.1", true));
        assert!(!which(&home.all, "broken").unwrap().on && which(&home.all, "sodium").is_none() && which(&home.all, "").is_none());
        std::fs::remove_dir_all(&home.folder).unwrap();
    }

    fn told(sum: char, version: &str, kind: &str, date: &str, needs: &[&str]) -> Value {
        json!({"project_id": "p", "version_number": version, "version_type": kind, "date_published": date,
            "dependencies": needs.iter().map(|need| json!({"project_id": need, "dependency_type": "required"})).chain([json!({"project_id": "extra", "dependency_type": "optional"})]).collect::<Vec<_>>(),
            "files": [{"filename": "sources.jar", "url": "https://cdn.modrinth.com/s.jar", "size": 1, "primary": false, "hashes": {"sha512": "0".repeat(128)}},
                      {"filename": format!("a-{version}.jar"), "url": "https://cdn.modrinth.com/a.jar", "size": 5, "primary": true, "hashes": {"sha512": sum.to_string().repeat(128)}}]})
    }

    #[test]
    fn only_modrinths_own_newer_files_count() {
        let one = release(&told('a', "2.0", "release", "2026-05-01T00:00:00Z", &["lib"])).unwrap();
        assert_eq!((one.file.as_str(), one.size, one.needs), ("a-2.0.jar", 5, vec!["lib".to_string()]));
        for (key, bad) in [("filename", "../a.jar"), ("filename", "a.exe"), ("filename", "C:\\a.jar"), ("url", "https://example.org/a.jar"), ("url", "http://cdn.modrinth.com/a.jar")] {
            let mut file = told('a', "2.0", "release", "2026-05-01T00:00:00Z", &[]);
            file["files"][1][key] = json!(bad);
            assert_eq!(release(&file), None, "{bad}");
        }
        let mine = |n: usize| Mod { file: format!("{n}.jar").into(), id: String::new(), name: format!("Mod {n}"), version: "1.0".into(), about: String::new(), on: true };
        let sum = |c: char| c.to_string().repeat(128);
        let (old, new) = ("2026-01-01T00:00:00Z", "2026-03-01T00:00:00Z");
        // 1: finished, a newer trial version alone; 2: a trial version, a newer one; 3: up to date; 4: unknown to them.
        let now = json!({sum('1'): told('1', "1.0", "release", old, &[]), sum('2'): told('2', "1.0-beta", "beta", old, &[]), sum('3'): told('3', "1.0", "release", new, &[])});
        let stable = json!({sum('1'): told('1', "1.0", "release", old, &[]), sum('2'): told('5', "0.9", "release", "2025-01-01T00:00:00Z", &[]), sum('3'): told('3', "1.0", "release", new, &[])});
        let any = json!({sum('1'): told('6', "1.1-beta", "beta", new, &[]), sum('2'): told('7', "1.1-beta", "beta", new, &[]), sum('3'): told('3', "1.0", "release", new, &[])});
        let (found, unknown) = sorted_out((1..=4).map(|n| (mine(n), sum(char::from_digit(n as u32, 10).unwrap()))).collect(), &now, &stable, &any);
        assert_eq!((found.iter().map(|(one, next)| (one.name.as_str(), next.version.as_str())).collect::<Vec<_>>(), unknown), (vec![("Mod 2", "1.1-beta")], 1));
    }

    #[test]
    fn the_hit_he_means_is_picked() {
        let hits = [json!({"title": "Sodium Extra", "slug": "sodium-extra", "downloads": 900}), json!({"title": "Sodium", "slug": "sodium", "downloads": 800}), json!({"title": "Just Enough Items (JEI)", "slug": "jei", "downloads": 10}), json!({"title": "Reese's Sodium Options", "slug": "reeses-sodium-options", "downloads": 2000})];
        let picked = |said: &str| pick(&hits, said).map(|hit| hit["slug"].as_str().unwrap());
        assert_eq!((picked("sodium"), picked("jei"), picked("just enough items"), picked("sodium options"), picked("chocolate")), (Some("sodium"), Some("jei"), Some("jei"), Some("reeses-sodium-options"), None));
    }

    #[test]
    fn mods_move_all_or_not_at_all_and_come_back() {
        let home = profile("moves");
        let (mods, away) = (home.folder.join("mods"), home.folder.join("away"));
        let there = |name: &str| mods.join(name).is_file();
        let wrong = move_all(&[(mods.join("Jade.jar"), away.join("Jade.jar")), (mods.join("missing.jar"), away.join("missing.jar"))]);
        assert!(wrong.is_err() && there("Jade.jar"));
        let wrong = move_all(&[(mods.join("Jade.jar"), mods.join("jei-1.21.1.jar"))]);
        assert!(wrong.is_err() && there("Jade.jar") && there("jei-1.21.1.jar"));
        change(vec![(mods.join("Jade.jar"), away.join("Jade.jar"))]).unwrap();
        assert!(!there("Jade.jar"));
        back().unwrap();
        assert!(there("Jade.jar") && back().is_err());
        std::fs::remove_dir_all(&home.folder).unwrap();
    }

    /// With the real Modrinth and a made-up profile: `JAI_MODRINTH=1`.
    #[tokio::test]
    #[ignore]
    async fn a_real_mod_comes_goes_and_is_brought_up_to_date() {
        if std::env::var("JAI_MODRINTH").is_err() {
            return;
        }
        let home = || {
            let mut home = profile("real");
            home.loader = "neoforge";
            home
        };
        for (deed, name) in [("add", "jade"), ("add", "create"), ("add", "just enough items"), ("add", "something nobody made up")] {
            println!("{deed} {name}: {:?}", carry_out(home(), &json!({"do": deed, "mod": name})).await);
        }
        for wish in ["a minimap", "shows what im looking at", "sorts my inventory"] {
            println!("find {wish}: {:?}", carry_out(home(), &json!({"do": "find", "mod": wish})).await);
        }
        println!("{:?}", carry_out(home(), &json!({"do": "add", "mod": "create", "confirmed": true})).await);
        // (An old version in its place: he finds the newer.)
        let all = get("/project/jade/version", &[("loaders", json!(["neoforge"]).to_string()), ("game_versions", json!(["1.21.1"]).to_string())]).await.unwrap();
        let old = all.as_array().unwrap().iter().filter_map(release).filter(|one| one.kind == "release").min_by(|a, b| a.date.cmp(&b.date)).unwrap();
        println!("old: {} {}", old.version, old.date);
        std::fs::remove_file(home().folder.join("mods/Jade.jar")).unwrap();
        crate::models::download_to(&HTTP, &old.url, &std::env::temp_dir().join(format!("jai-mods-{}-real/mods", std::process::id())).join(&old.file), Some(old.size), &|_, _| {}).await.unwrap();
        let now = || home_of(std::env::temp_dir().join(format!("jai-mods-{}-real", std::process::id())), "1.21.1".into());
        for args in [json!({"do": "check"}), json!({"do": "update"}), json!({"do": "update", "confirmed": true}), json!({"do": "check"}), json!({"do": "off", "mod": "create"}), json!({"do": "list"})] {
            println!("{args}: {:?}", carry_out(now(), &args).await);
        }
        println!("back: {:?} {:?}", back(), now().all.iter().map(|one| (one.name.clone(), one.on)).collect::<Vec<_>>());
        std::fs::remove_dir_all(now().folder).unwrap();
    }
}
