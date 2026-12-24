//! Which file of a GitHub release is for this PC, and what lies in it once it is unpacked
//! (`github_install` finds the project and carries the installation out). A release names its
//! files freely ("ripgrep-15.1.0-x86_64-unknown-linux-musl.tar.gz", "Obsidian-1.15.1.AppImage",
//! "jq-linux64", "bit-Bitwarden-2026.11.1-x86_64.AppImage" beside the web vault's and the command
//! line's): `choose` reads the system, the processor and the kind out of each name, and takes the
//! one with the fewest words that say it is something else.

use crate::pattern::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One file of a release.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Its SHA-256 as GitHub gives it (files uploaded before mid-2025 have none).
    pub sha256: Option<String>,
}

/// A release: its tag, whether it is an early one (a beta, a nightly build), and its files.
#[derive(Debug, Clone, Default)]
pub struct Release {
    pub tag: String,
    pub early: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Linux,
    Windows,
    Mac,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cpu {
    X64,
    Arm64,
    X86,
    Other,
}

/// This PC.
pub const HERE: (System, Cpu) = (
    if cfg!(windows) { System::Windows } else { System::Linux },
    if cfg!(target_arch = "aarch64") { Cpu::Arm64 } else { Cpu::X64 },
);

/// How a file is put on the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    AppImage,
    Archive,
    /// The program itself, as it is.
    Program,
    /// The program itself, compressed.
    Packed,
    Setup,
    Msi,
    Flatpak,
    /// Another distribution's package (or Arch's own), unpacked without its package manager.
    Package,
}

/// A name's letters and digits alone, in lower case: "Lossless-Cut" and "losslesscut" are one.
pub fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// What kind of file a name stands for (None: nothing that is installed).
pub fn kind(name: &str) -> Option<Kind> {
    let n = name.to_lowercase();
    let ends = |list: &[&str]| list.iter().any(|e| n.ends_with(e));
    if ends(&[".appimage"]) {
        Some(Kind::AppImage)
    } else if ends(&[".deb", ".rpm", ".pkg.tar.zst", ".pkg.tar.xz", ".pacman"]) {
        Some(Kind::Package)
    } else if ends(&[".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz", ".tar.zst", ".tzst", ".tar", ".zip", ".7z"]) {
        Some(Kind::Archive)
    } else if ends(&[".flatpak"]) {
        Some(Kind::Flatpak)
    } else if ends(&[".msi"]) {
        Some(Kind::Msi)
    } else if ends(&[".exe"]) {
        Some(if n.contains("setup") || n.contains("install") { Kind::Setup } else { Kind::Program })
    } else if ends(&[".gz", ".xz", ".zst", ".bz2"]) {
        Some(Kind::Packed)
    } else {
        // (No ending: what follows the last dot is the rest of a version or a processor.)
        let end = n.rsplit_once('.').map_or("", |(_, end)| end);
        (end.is_empty() || end.contains(['-', '_']) || end.bytes().all(|b| b.is_ascii_digit()) || cpu_word(end).is_some()).then_some(Kind::Program)
    }
}

/// The words of a file's name; a processor written with its own separator is one word.
fn words(name: &str) -> Vec<String> {
    let mut n = name.to_lowercase();
    for (written, word) in [("x86_64", "x64"), ("x86-64", "x64"), ("x86_32", "x86"), ("arm-64", "arm64"), ("64-bit", "x64"), ("32-bit", "x86")] {
        n = n.replace(written, &format!("-{word}-"));
    }
    n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn system_word(w: &str) -> Option<System> {
    static LINUX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:manylinux|musllinux|anylinux|linux|glibc|gnueabi|musleabi)|^(?:ubuntu|debian|fedora|centos|rhel|opensuse|el|fc)\d+$").expect("words for Linux"));
    static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:android|ios$|ipados|tvos|freebsd|openbsd|netbsd|dragonfly|solaris|illumos|omnios|sunos|haiku|wasm|emscripten|picoos|horizonos)").expect("other systems"));
    match w {
        "appimage" | "deb" | "rpm" | "pacman" | "flatpak" | "snap" | "x11" | "suse" | "archlinux" => Some(System::Linux),
        "win" | "win7" | "win10" | "win11" | "win32" | "win64" | "winx64" | "w64" | "msvc" | "exe" | "msi" | "nsis" | "uwp" => Some(System::Windows),
        "mac" | "osx" | "apple" | "dmg" => Some(System::Mac),
        "apk" | "ipa" => Some(System::Other),
        _ if w.starts_with("windows") || w.starts_with("mingw") => Some(System::Windows),
        _ if w.starts_with("macos") || w.starts_with("darwin") => Some(System::Mac),
        _ if OTHER.is_match(w) => Some(System::Other),
        _ if LINUX.is_match(w) => Some(System::Linux),
        _ => None,
    }
}

fn cpu_word(w: &str) -> Option<Cpu> {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:arm|riscv|ppc|powerpc|s390|loong|mips|sparc|m68k)|^(?:gnu|musl)eabi").expect("other processors"));
    match w {
        "x64" | "amd64" | "64bit" | "intel64" | "linux64" | "win64" | "winx64" | "linuxx64" => Some(Cpu::X64),
        "arm64" | "aarch64" | "armv8" | "arm64v8" => Some(Cpu::Arm64),
        "x86" | "i386" | "i486" | "i586" | "i686" | "386" | "ia32" | "32bit" | "linux32" => Some(Cpu::X86),
        _ => OTHER.is_match(w).then_some(Cpu::Other),
    }
}

/// Words of a file that is not the program: its source, its debug symbols, its papers.
const NEVER: &[&str] = &["src", "source", "sources", "debug", "dbg", "dbgsym", "dbsym", "debuginfo", "symbols", "pdb", "pdbs", "sbom", "checksum", "checksums", "sha256", "sha512", "template", "templates", "docs", "manual", "headers", "devel", "licenses", "tests"];
/// Words that say nothing about what the file is.
const NEUTRAL: &[&str] = &[
    "unknown", "pc", "gnu", "musl", "bin", "binary", "release", "stable", "static", "standalone", "portable", "app", "desktop", "client", "gui", "setup", "usersetup", "installer", "install", "full", "latest", "universal", "beta", "alpha", "rc", "pre", "preview", "nightly", "canary",
    "tar", "gz", "xz", "zst", "bz2", "tgz", "txz", "tbz", "tzst", "zip", "7z", "pkg", "en", "us",
];

/// What a file's name says.
#[derive(Debug, PartialEq)]
struct Label {
    kind: Kind,
    system: Option<System>,
    cpu: Option<Cpu>,
    /// Its words for something beside the program itself ("cli", "server", "profile", "mono").
    strays: i32,
    /// Built for musl, or (on Windows) with GNU's compiler: runs, but the other build is the usual one.
    second: bool,
}

/// `repo`: "owner/name", whose words are the project's own.
fn label(file: &str, repo: &str) -> Option<Label> {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:v|r|b|rc|beta|alpha|pre|build)?\d+[a-z]?\d*$|^[0-9a-f]{7,}$").expect("version words"));
    let kind = kind(file)?;
    let lower = file.to_lowercase();
    let (owner, name) = repo.split_once('/').unwrap_or(("", repo));
    let (owner, name) = (plain(owner), plain(name));
    let words = words(&lower);
    let mac_app = lower.contains(".app.tar") || lower.contains(".app.zip");
    let mut l = Label { kind, system: mac_app.then_some(System::Mac), cpu: None, strays: 0, second: false };
    for (i, w) in words.iter().enumerate() {
        // ("PowerToysSetup" is the project's name and "setup".)
        let w = w.strip_prefix(name.as_str()).filter(|rest| !rest.is_empty()).unwrap_or(w);
        let (system, cpu) = (system_word(w), cpu_word(w));
        l.second |= w == "musl";
        if let Some(s) = system {
            // (One file for Linux on a phone is the phone's.)
            l.system = Some(if s == System::Other { s } else { l.system.unwrap_or(s) });
        }
        l.cpu = l.cpu.or(cpu);
        // "x86_64_v3" wants a newer processor than the plain one. "musllinux" wants musl itself.
        if (matches!(w, "v2" | "v3" | "v4") && i > 0 && cpu_word(&words[i - 1]).is_some()) || w == "musllinux" {
            l.strays += 2;
        } else if system.is_some() || cpu.is_some() || name.contains(w) || owner.contains(w) || NEUTRAL.contains(&w) || VERSION.is_match(w) {
        } else if NEVER.contains(&w) {
            return None;
        } else {
            l.strays += 1;
        }
    }
    let has = |word: &str| words.iter().any(|w| w == word);
    let number = |w: Option<&String>| w.is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()));
    // ("32" in "draw.io-32.8.0" is the version's.)
    let wide = |bits: &str| words.iter().enumerate().any(|(i, w)| w == bits && i > 0 && !number(words.get(i - 1)) && !number(words.get(i + 1)));
    // What only leans one way counts when nothing plainer was said: "…-pc-windows-gnu" is
    // Windows', "Godot_v3.6-stable_x11.64" 64 bits wide.
    if l.system.is_none() && (has("gnu") || has("musl")) {
        l.system = Some(System::Linux);
    }
    if l.system.is_none() && has("universal") {
        l.system = Some(System::Mac);
    }
    if l.cpu.is_none() {
        l.cpu = if wide("64") { Some(Cpu::X64) } else if wide("32") || has("win32") { Some(Cpu::X86) } else { None };
    }
    l.second |= l.system == Some(System::Windows) && has("gnu");
    Some(l)
}

/// From here up a file is plainly this PC's; below it is a guess, or a package of another
/// distribution, tried after the system's own ways.
pub const SURE: i32 = 50;

/// How well a file suits a PC (None: not at all).
fn suits(file: &str, repo: &str, (system, cpu): (System, Cpu)) -> Option<i32> {
    let l = label(file, repo)?;
    let kind = match (system, l.kind) {
        (System::Linux, Kind::AppImage) | (System::Windows, Kind::Setup) => 100,
        (_, Kind::Archive) => 90,
        (_, Kind::Program) => 80,
        (System::Linux, Kind::Packed) | (System::Windows, Kind::Msi) => 75,
        (System::Linux, Kind::Flatpak) => 65,
        (System::Linux, Kind::Package) => 40,
        _ => return None,
    };
    if l.system.is_some_and(|s| s != system) {
        return None;
    }
    let processor = match l.cpu {
        Some(c) if c == cpu => 0,
        // (Windows runs the 32-bit programs, and on ARM the x64 ones.)
        Some(Cpu::X86) if system == System::Windows => 35,
        Some(Cpu::X64) if system == System::Windows => 25,
        Some(_) => return None,
        None if cpu == Cpu::X64 => 3,
        None => 55,
    };
    let unsaid = match (l.system, l.cpu) {
        (Some(_), _) => 0,
        (None, Some(_)) => 5,
        // Neither a system nor a processor: one for all of them, or its source.
        (None, None) if l.kind == Kind::Archive => 35,
        (None, None) => return None,
    };
    Some(kind - 15 * l.strays - processor - unsaid - if l.second { 3 } else { 0 })
}

/// The files of a project's releases that suit `here`, the best first, each with its release's tag
/// and its score. Finished releases go before early ones. A repository of several programs tags
/// each on its own ("desktop-v2026.11.1", "cli-v2026.11.0"): the newest of each is looked at.
pub fn choose(releases: &[Release], repo: &str, here: (System, Cpu)) -> Vec<(i32, String, Asset)> {
    let numbered = |tag: &str| {
        let at = tag.find(|c: char| c.is_ascii_digit()).unwrap_or(tag.len());
        let numbers: Vec<u64> = tag[at..].split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        (tag[..at].to_lowercase().trim_end_matches('v').trim_end_matches(['-', '_', '.', '/', '@']).to_string(), numbers)
    };
    // A file that names no system is this one's only where the project names this one elsewhere
    // (its processor alone then says which), or names none at all ("tool.zip").
    let systems = made_for(releases, repo);
    let ours = systems.is_empty() || systems.contains(&called(here.0));
    let fits = |file: &str| {
        let l = label(file, repo)?;
        (l.system.is_some() || (ours && l.cpu.is_some()) || systems.is_empty()).then(|| suits(file, repo, here))?
    };
    for early in [false, true] {
        let mut newest: Vec<(String, Vec<u64>, Vec<(i32, String, Asset)>)> = Vec::new();
        for release in releases.iter().filter(|r| r.early == early) {
            let (program, version) = numbered(&release.tag);
            let files: Vec<_> = release.assets.iter().filter_map(|a| Some((fits(&a.name)?, release.tag.clone(), a.clone()))).collect();
            match newest.iter_mut().find(|(p, ..)| *p == program) {
                _ if files.is_empty() => {}
                Some(known) if version > known.1 => *known = (program, version, files),
                Some(_) => {}
                None => newest.push((program, version, files)),
            }
        }
        let mut found: Vec<_> = newest.into_iter().flat_map(|(_, _, files)| files).collect();
        // (A dozen archives that name no system are fonts or data, not the program.)
        if systems.is_empty() && found.len() > 4 {
            return Vec::new();
        }
        found.sort_by_key(|(score, ..)| std::cmp::Reverse(*score));
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// The systems a project's releases are made for, when this one is not among them.
pub fn made_for(releases: &[Release], repo: &str) -> Vec<&'static str> {
    let named: Vec<System> = releases.iter().flat_map(|r| &r.assets).filter_map(|a| {
        let name = a.name.to_lowercase();
        label(&a.name, repo).and_then(|l| l.system).or_else(|| name.rsplit_once('.').and_then(|(_, end)| system_word(end)))
    }).collect();
    [System::Windows, System::Mac, System::Linux, System::Other].into_iter().filter(|s| named.contains(s)).map(called).collect()
}

fn called(system: System) -> &'static str {
    match system {
        System::Windows => "Windows",
        System::Mac => "macOS",
        System::Linux => "Linux",
        System::Other => "other systems",
    }
}

/// The command a program's file is called by: its name up to the version, system or processor
/// that stands behind it ("yt-dlp_linux" → "yt-dlp", "Godot_v4.8-stable_linux.x86_64" → "godot").
pub fn command_name(file: &str) -> String {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^v?\d+(?:\.\d+)*[a-z]?\d*$").expect("version part"));
    let stem = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".txz", ".tar", ".zip", ".7z", ".gz", ".xz", ".zst", ".bz2", ".exe", ".appimage", ".sh", ".py"]
        .iter()
        .find_map(|end| file.len().checked_sub(end.len()).filter(|at| *at > 0 && file.is_char_boundary(*at) && file[*at..].eq_ignore_ascii_case(end)).map(|at| &file[..at]))
        .unwrap_or(file);
    let mut end = stem.len();
    let mut at = 0;
    for part in stem.split_inclusive(['-', '_', '.']) {
        let word = part.trim_end_matches(['-', '_', '.']).to_lowercase();
        let rest = stem[at..].to_lowercase();
        if at > 0 && (VERSION.is_match(&word) || system_word(&word).is_some() || cpu_word(&word).is_some() || rest.starts_with("x86") || matches!(word.as_str(), "unknown" | "stable" | "musl" | "gnu")) {
            end = at;
            break;
        }
        at += part.len();
    }
    let name = stem[..end].trim_end_matches(['-', '_', '.']);
    if end < stem.len() { name.to_lowercase() } else { name.to_string() }
}

// ------------------------------------------------------------- what an unpacked folder holds ----

/// Every file below `dir`, eight folders deep (a link to a folder is not followed).
pub fn files(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, deep: usize, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(is) = entry.file_type() else { continue };
            if out.len() > 40_000 {
                return;
            } else if is.is_dir() {
                if deep > 0 {
                    walk(&entry.path(), deep - 1, out);
                }
            } else if entry.path().is_file() {
                // (Neither a pipe, which would be waited for without end, nor a link to nothing.)
                out.push(entry.path());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 8, &mut out);
    out.sort();
    out
}

/// Makes a file one that can be started. Never through a link: one in a stranger's archive may
/// lead to a file of Sir's, whose rights are nobody else's business.
pub fn runnable(file: &Path) -> Result<(), String> {
    #[cfg(unix)]
    if !file.is_symlink() {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("{} cannot be made runnable ({e})", file.display()))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

fn head(path: &Path, bytes: usize) -> Vec<u8> {
    let mut head = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, bytes as u64), &mut head);
    }
    head
}

/// Whether the file is an AppImage (its own mark in the ELF header).
pub fn is_appimage(path: &Path) -> bool {
    let head = head(path, 11);
    head.starts_with(b"\x7fELF") && head.get(8..11) == Some(b"AI\x02")
}

/// Whether the file is a program of this PC's processor (a library is none).
pub fn is_program(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if cfg!(windows) {
        name.ends_with(".exe") && pe(path).is_some_and(|(machine, _)| machine == 0x8664 || machine == 0x14c || (machine == 0xaa64 && cfg!(target_arch = "aarch64")))
    } else {
        let head = head(path, 20);
        let machine = if cfg!(target_arch = "aarch64") { 183 } else { 62 };
        head.len() == 20 && head.starts_with(b"\x7fELF") && matches!(head[16], 2 | 3) && u16::from_le_bytes([head[18], head[19]]) == machine && !name.contains(".so") && !name.ends_with(".node")
    }
}

/// A Windows program's processor and subsystem (2: it opens a window, 3: it is the console's).
pub fn pe(path: &Path) -> Option<(u16, u16)> {
    let head = head(path, 4096);
    let u16_at = |at: usize| Some(u16::from_le_bytes(head.get(at..at + 2)?.try_into().ok()?));
    let at = u32::from_le_bytes(head.get(0x3c..0x40)?.try_into().ok()?) as usize;
    (head.get(at..at + 4)? == b"PE\0\0").then_some(())?;
    Some((u16_at(at + 4)?, u16_at(at + 24 + 68)?))
}

/// Whether the file is a script that can be started.
pub fn is_script(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) && head(path, 2) == b"#!"
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Programs that only serve the main one.
fn is_helper(name: &str) -> bool {
    static HELPER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:chrome[-_]sandbox|chrome_crashpad_handler|crashpad_handler.*|createdump|unins.*|.*uninstall.*|install(?:er)?|setup|update(?:r)?|apprun.*|elevate|notification_helper|qtwebengineprocess|.*[-_]helper|xtask|examples?|bench(?:es|marks?)?|fuzz|tests?)$").expect("helper names"));
    HELPER.is_match(&command_name(name))
}

/// The programs in an unpacked folder, the main one first: the one called like the project or
/// like its release file, then what lies in `bin`, then the one highest up, then the largest.
pub fn programs(dir: &Path, repo: &str, asset: &str) -> Vec<PathBuf> {
    let project = plain(repo.rsplit('/').next().unwrap_or(repo));
    let asked = plain(&command_name(asset));
    let mut found: Vec<(u8, bool, usize, bool, std::cmp::Reverse<u64>, PathBuf)> = files(dir)
        .into_iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_string_lossy().to_string();
            let script = !is_program(&path) && is_script(&path);
            if is_helper(&file) || !(script || is_program(&path)) {
                return None;
            }
            let inside = path.strip_prefix(dir).ok()?;
            // (A module's own tools, a browser's parts.)
            if inside.components().any(|c| matches!(c.as_os_str().to_string_lossy().as_ref(), "node_modules" | "site-packages" | "test" | "tests" | "examples")) {
                return None;
            }
            let called = plain(&command_name(&file));
            let alike = match () {
                _ if called == project || called == asked => 0,
                _ if called.len() > 2 && (project.contains(&called) || called.contains(&project)) => 1,
                _ => 2,
            };
            let in_bin = path.parent().and_then(Path::file_name).is_some_and(|d| d == "bin");
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            Some((alike, !in_bin, inside.components().count(), script, std::cmp::Reverse(size), path))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(.., path)| path).collect()
}

/// Whether a program opens windows: the libraries that draw them are named in it.
pub fn draws(program: &Path) -> bool {
    static TOOLKIT: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r"libgtk-[34]\.so|libQt[56](?:Widgets|Gui|Quick)|libwayland-client\.so|libX11\.so|libwebkit2?gtk|libSDL[23]").expect("toolkits"));
    if cfg!(windows) {
        return pe(program).is_some_and(|(_, subsystem)| subsystem == 2);
    }
    std::fs::read(program).is_ok_and(|bytes| TOOLKIT.is_match(&bytes))
}

// --------------------------------------------------------------------- the menu entry (Linux) ----

/// The project's own menu entry among the unpacked files (the one named like it, else the first).
#[cfg(not(windows))]
pub fn menu_file(files: &[PathBuf], repo: &str) -> Option<PathBuf> {
    let project = plain(repo.rsplit('/').next().unwrap_or(repo));
    let named = |p: &&PathBuf| p.file_stem().is_some_and(|s| plain(&s.to_string_lossy()).contains(&project));
    let entries: Vec<&PathBuf> = files.iter().filter(|p| p.extension().is_some_and(|e| e == "desktop") && std::fs::read_to_string(p).is_ok_and(|t| t.contains("Type=Application"))).collect();
    entries.iter().copied().find(named).or(entries.first().copied()).cloned()
}

/// A key of the entry's main group ("Name", "Exec", "Icon").
#[cfg(not(windows))]
pub fn entry_value<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    main_group(entry).find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())).filter(|v| !v.is_empty())
}

#[cfg(not(windows))]
fn main_group(entry: &str) -> impl Iterator<Item = &str> {
    entry.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['))
}

/// The picture for the entry: the one it names (a drawing before a picture, the larger picture
/// before the smaller), else the AppImage's own, else one called like the project.
#[cfg(not(windows))]
pub fn icon(dir: &Path, files: &[PathBuf], named: Option<&str>, repo: &str) -> Option<PathBuf> {
    let project = plain(repo.rsplit('/').next().unwrap_or(repo));
    let best = |wanted: &dyn Fn(&str) -> bool| {
        files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "svg" || e == "png") && p.file_stem().is_some_and(|s| wanted(&s.to_string_lossy())) && p.is_file())
            .max_by_key(|p| (p.extension().is_some_and(|e| e == "svg"), std::fs::metadata(p).map_or(0, |m| m.len())))
            .cloned()
    };
    let named = named.map(|n| n.rsplit('/').next().unwrap_or(n)).map(|n| n.trim_end_matches(".png").trim_end_matches(".svg").to_string());
    named
        .and_then(|n| best(&|stem| stem == n))
        .or_else(|| Some(dir.join(".DirIcon")).filter(|p| p.is_file()))
        .or_else(|| best(&|stem| plain(stem) == project))
        .or_else(|| best(&|stem| matches!(stem, "icon" | "logo" | "app-icon" | "app")))
}

/// The entry for the applications menu: the project's own words about itself, his launcher and
/// its picture by their full paths. What would start something else (its other actions, a
/// TryExec, a folder) is left out.
#[cfg(not(windows))]
pub fn menu_entry(theirs: Option<&str>, name: &str, about: &str, terminal: bool, launcher: &Path, icon: Option<&Path>) -> String {
    let one_line = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let quoted = format!("\"{}\"", launcher.display().to_string().replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$").replace('%', "%%"));
    // What their line hands the program beside its name: "--no-sandbox %U".
    let handed = theirs.and_then(|t| entry_value(t, "Exec")).map(|exec| {
        let program = if let Some(rest) = exec.strip_prefix('"') { rest.find('"').map_or(exec.len(), |i| i + 2) } else { exec.find(' ').unwrap_or(exec.len()) };
        exec[program..].trim().to_string()
    });
    let mut out = String::from("[Desktop Entry]\nType=Application\n");
    match theirs {
        Some(theirs) => {
            for line in main_group(theirs) {
                let key = line.split(['=', '[']).next().unwrap_or("").trim();
                if matches!(key, "Name" | "GenericName" | "Comment" | "Categories" | "MimeType" | "Keywords" | "StartupWMClass" | "StartupNotify" | "Terminal") {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        None => out.push_str(&format!("Name={}\nComment={}\nTerminal={terminal}\nCategories=Utility;\n", one_line(name), one_line(about))),
    }
    out.push_str(&format!("Exec={quoted}{}\n", handed.filter(|h| !h.is_empty()).map(|h| format!(" {}", one_line(&h))).unwrap_or_default()));
    out.push_str(&format!("Icon={}\n", icon.map_or_else(|| "application-x-executable".to_string(), |i| i.display().to_string())));
    out
}

/// Stands in every launcher he writes, before the project's name: tells his from a file of Sir's.
pub const MARK: &str = "J.A.I. installed this from GitHub: ";

/// The program's launcher in ~/.local/bin. A script, not a link: a program that looks for its
/// files beside itself finds them.
#[cfg(not(windows))]
pub fn launcher(repo: &str, start: &[String], libraries: &[PathBuf], folder: Option<&Path>) -> String {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let mut out = format!("#!/bin/sh\n# {MARK}{repo}\n");
    if !libraries.is_empty() {
        let list = libraries.iter().map(|l| l.display().to_string()).collect::<Vec<_>>().join(":");
        out.push_str(&format!("export LD_LIBRARY_PATH={}${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}\n", quote(&list)));
    }
    if let Some(folder) = folder {
        // (Started bare it stands in its own folder; a file Sir names is looked for where he is.)
        out.push_str(&format!("[ $# -gt 0 ] || cd {} || exit 1\n", quote(&folder.display().to_string())));
    }
    out.push_str(&format!("exec {} \"$@\"\n", start.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, early: bool, files: &[&str]) -> Release {
        Release { tag: tag.into(), early, assets: files.iter().map(|f| Asset { name: (*f).into(), ..Asset::default() }).collect() }
    }

    fn first(releases: &[Release], repo: &str, here: (System, Cpu)) -> Option<String> {
        choose(releases, repo, here).first().filter(|f| f.0 >= SURE).map(|f| f.2.name.clone())
    }

    const LINUX: (System, Cpu) = (System::Linux, Cpu::X64);
    const PI: (System, Cpu) = (System::Linux, Cpu::Arm64);
    const WINDOWS: (System, Cpu) = (System::Windows, Cpu::X64);

    /// Files as real projects name them: the one for each PC, and never another one's.
    #[test]
    fn each_pc_gets_its_own_file_of_a_release() {
        for (repo, files, linux, pi, windows) in [
            ("BurntSushi/ripgrep", &["ripgrep-16.0.0-aarch64-apple-darwin.tar.gz", "ripgrep-16.0.0-aarch64-unknown-linux-gnu.tar.gz", "ripgrep-16.0.0-i686-pc-windows-msvc.zip", "ripgrep-16.0.0-x86_64-pc-windows-gnu.zip", "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip", "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip.sha256", "ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz", "ripgrep_16.0.0-1_amd64.deb"][..], "ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz", "ripgrep-16.0.0-aarch64-unknown-linux-gnu.tar.gz", "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip"),
            ("localsend/localsend", &["LocalSend-1.19.1-android-x64.apk", "LocalSend-1.19.1-linux-arm-64.tar.gz", "LocalSend-1.19.1-linux-x86-64.AppImage", "LocalSend-1.19.1-linux-x86-64.AppImage.zsync", "LocalSend-1.19.1-linux-x86-64.deb", "LocalSend-1.19.1-windows-x86-64.zip", "LocalSend-1.19.1.dmg", "LocalSend-CLI-1.19.1-linux-arm-64.tar.gz", "LocalSend-CLI-1.19.1-linux-x86-64.tar.gz", "LocalSend-CLI-1.19.1-windows-x86-64.exe"][..], "LocalSend-1.19.1-linux-x86-64.AppImage", "LocalSend-1.19.1-linux-arm-64.tar.gz", "LocalSend-1.19.1-windows-x86-64.zip"),
            ("jqlang/jq", &["jq-1.8.2.tar.gz", "jq-attestation.json", "jq-linux-amd64", "jq-linux-arm64", "jq-linux-armhf", "jq-linux-i386", "jq-linux-mips64", "jq-macos-amd64", "jq-windows-amd64.exe", "jq-windows-i386.exe", "sha256sum.txt"][..], "jq-linux-amd64", "jq-linux-arm64", "jq-windows-amd64.exe"),
            ("obsidianmd/obsidian-releases", &["Obsidian-1.15.1-arm64.AppImage", "Obsidian-1.15.1.apk", "Obsidian-1.15.1.AppImage", "Obsidian-1.15.1.dmg", "Obsidian-1.15.1.exe", "obsidian_1.15.1_amd64.deb"][..], "Obsidian-1.15.1.AppImage", "Obsidian-1.15.1-arm64.AppImage", "Obsidian-1.15.1.exe"),
            ("godotengine/godot", &["godot-4.8-stable.tar.xz", "Godot_v4.8-stable_android_editor_picoos.apk", "Godot_v4.8-stable_linux.arm64.zip", "Godot_v4.8-stable_linux.x86_32.zip", "Godot_v4.8-stable_linux.x86_64.zip", "Godot_v4.8-stable_macos.x86_64.zip", "Godot_v4.8-stable_mono_linux_x86_64.zip", "Godot_v4.8-stable_win64.exe.zip"][..], "Godot_v4.8-stable_linux.x86_64.zip", "Godot_v4.8-stable_linux.arm64.zip", "Godot_v4.8-stable_win64.exe.zip"),
            ("max/tool", &["tool.zip"][..], "tool.zip", "", "tool.zip"),
            ("max/mactool", &["MacTool-1.2.dmg", "MacTool-1.2.app.zip", "MacTool-1.2.zip"][..], "", "", ""),
        ] {
            let releases = [release("v1", false, files)];
            for (here, wanted) in [(LINUX, linux), (PI, pi), (WINDOWS, windows)] {
                assert_eq!(first(&releases, repo, here).unwrap_or_default(), wanted, "{repo} on {here:?}");
            }
        }
    }

    #[test]
    fn the_newest_finished_release_of_the_program_itself_is_taken() {
        let newest = |releases: &[Release], repo: &str| choose(releases, repo, LINUX).first().map(|f| f.1.clone());
        let file = ["tool-linux-x64.tar.gz"];
        assert_eq!(newest(&[release("v2.0-rc1", true, &file), release("v1.9", false, &file), release("v1.10", false, &file)], "max/tool").as_deref(), Some("v1.10"), "1.10 is newer than 1.9, and the early one waits");
        assert_eq!(newest(&[release("nightly", true, &file)], "max/tool").as_deref(), Some("nightly"), "better early than none");
        // Several programs in one repository, each with a tag of its own.
        let clients = [release("web-v2026.11.3", false, &["web-2026.11.3-selfhosted-open-source.zip"]), release("cli-v2026.11.0", false, &["bw-linux-2026.11.0.zip", "bw-windows-2026.11.0.zip"]), release("desktop-v2026.11.1", false, &["Bitwarden-2026.11.1-x86_64.AppImage", "Bitwarden-Installer-2026.11.1.exe"])];
        assert_eq!(newest(&clients, "bitwarden/clients").as_deref(), Some("desktop-v2026.11.1"));
        assert_eq!(made_for(&[release("v1", false, &["App-1.0.dmg"])], "max/app"), ["macOS"]);
        assert!(newest(&[release("v3", false, &["Hack.zip", "Arimo.zip", "Agave.zip", "Cousine.zip", "Iosevka.zip"])], "max/fonts").is_none(), "a pile of archives is no program");
    }

    #[test]
    fn a_programs_command_is_its_name_without_the_version() {
        for (file, name) in [("yt-dlp_linux", "yt-dlp"), ("Godot_v4.8-stable_linux.x86_64", "godot"), ("ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz", "ripgrep"), ("LocalSend-1.19.1-linux-x86-64.AppImage", "localsend"), ("jq-linux-amd64", "jq"), ("nvim", "nvim"), ("7z", "7z"), ("tool.exe", "tool"), ("größe-1.0.zip", "größe")] {
            assert_eq!(command_name(file), name, "{file}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_program_is_found_among_the_files_that_came_with_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("jai-programs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |name: &str, bytes: &[u8]| {
            let file = dir.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let mut elf = b"\x7fELF\x02\x01\x01".to_vec();
        elf.resize(16, 0);
        elf.extend([3, 0, if cfg!(target_arch = "aarch64") { 183 } else { 62 }, 0]);
        put("tool-1.0/chrome-sandbox", &elf);
        put("tool-1.0/lib/libtool.so.1", &elf);
        put("tool-1.0/extra", &[elf.clone(), vec![0; 500]].concat());
        put("tool-1.0/tool", &elf);
        put("tool-1.0/install.sh", b"#!/bin/sh\n");
        put("tool-1.0/README.md", b"read me");
        put("tool-1.0/tests/tool", &elf);
        let found: Vec<String> = programs(&dir, "max/tool", "tool-1.0-linux.tar.gz").iter().map(|p| p.strip_prefix(&dir).unwrap().display().to_string()).collect();
        assert_eq!(found, ["tool-1.0/tool", "tool-1.0/extra"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// "tool -> ../../../../.ssh/id_ed25519" in a stranger's archive.
    #[cfg(unix)]
    #[test]
    fn a_link_in_an_archive_changes_nobodys_rights() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("jai-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let rights = |file: &str| std::fs::metadata(dir.join(file)).unwrap().permissions().mode() & 0o777;
        for file in ["secret", "project/own"] {
            std::fs::write(dir.join(file), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(dir.join(file), std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::os::unix::fs::symlink("../secret", dir.join("project/tool")).unwrap();
        std::os::unix::fs::symlink("../nowhere", dir.join("project/broken")).unwrap();
        assert_eq!(files(&dir.join("project")), [dir.join("project/own"), dir.join("project/tool")]);
        for file in files(&dir.join("project")) {
            runnable(&file).unwrap();
        }
        assert_eq!((rights("secret"), rights("project/own")), (0o600, 0o755));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn the_launcher_starts_it_whatever_its_folder_is_called() {
        let dir = std::env::temp_dir().join(format!("jai it's $HOME {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (program, file) = (dir.join("tool"), dir.join("launch"));
        std::fs::write(&program, "echo \"$PWD|$LD_LIBRARY_PATH|$*\"\n").unwrap();
        std::fs::write(&file, launcher("max/tool", &["/bin/sh".into(), program.display().to_string()], &[dir.join("lib")], Some(&dir))).unwrap();
        let run = |args: &[&str]| {
            let out = std::process::Command::new("sh").arg(&file).args(args).env_remove("LD_LIBRARY_PATH").current_dir("/").output().unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        let (own, lib) = (dir.display(), dir.join("lib"));
        assert_eq!(run(&[]), format!("{own}|{}|", lib.display()), "bare, it stands in its own folder");
        assert_eq!(run(&["my file", "-x"]), format!("/|{}|my file -x", lib.display()), "a file is looked for where Sir is");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn the_menu_entry_starts_his_launcher_and_nothing_else() {
        let theirs = "[Desktop Entry]\nType=Application\nName=Tool\nName[de]=Werkzeug\nExec=\"/opt/My Tool/tool\" --no-sandbox %U\nTryExec=tool\nPath=/opt\nIcon=tool\nActions=new;\n\n[Desktop Action new]\nName=New\nExec=tool --new\n";
        let entry = menu_entry(Some(theirs), "x", "y", false, Path::new("/home/max/.local/bin/tool"), Some(Path::new("/home/max/.local/opt/tool/tool.png")));
        let keys: Vec<&str> = entry.lines().skip(1).filter_map(|l| l.split_once('=').map(|(k, _)| k)).collect();
        assert_eq!(keys, ["Type", "Name", "Name[de]", "Exec", "Icon"]);
        assert!(entry.contains("Exec=\"/home/max/.local/bin/tool\" --no-sandbox %U\n"), "{entry}");
        assert_eq!((entry_value(theirs, "Name"), entry_value(theirs, "Icon"), entry_value(theirs, "Missing")), (Some("Tool"), Some("tool"), None));
        let plain = menu_entry(None, "Tool\nExec=other", "about", false, Path::new("/home/max/.local/bin/tool"), None);
        assert_eq!(plain.lines().filter(|l| l.starts_with("Exec=")).collect::<Vec<_>>(), ["Exec=\"/home/max/.local/bin/tool\""], "a name cannot bring a line of its own");
    }
}
