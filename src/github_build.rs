//! Building a GitHub project that has no ready program for this PC (`github_install`): its files
//! say how (`recipe`: Cargo, Go, npm, Python, CMake, Meson, configure, make, or a script that runs
//! as it is), a missing build tool comes from the system's packages, and the result goes into the
//! program's own folder. Every command's lines go to the window, and a percentage in them moves its
//! bar (`run`). A build runs behind everything else and stands still while a game runs.

use crate::github_files::{files, is_program, is_script, plain, runnable};
use crate::github_find::Project;
use crate::github_install::{detail, output, share, step};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a build pattern")
}

// ------------------------------------------------------------------------------ commands ----

/// A command and everything it started (cargo's compilers, npm's scripts): ended together when
/// the installation is stopped, which drops this.
struct Family(Option<u32>);

impl Family {
    #[cfg(unix)]
    fn signal(&self, signal: i32) {
        if let Some(pid) = self.0 {
            // SAFETY: plain kill(2) of the process group this module started.
            unsafe { libc::kill(-(pid as i32), signal) };
        }
    }
}

impl Drop for Family {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGKILL);
        #[cfg(windows)]
        if let Some(pid) = self.0 {
            let mut end = std::process::Command::new("taskkill");
            crate::shell::hide_console_std(&mut end);
            let _ = end.args(["/T", "/F", "/PID", &pid.to_string()]).spawn();
        }
    }
}

/// How far a line says its command is: "Receiving objects:  45% (…)", "[123/456] Building",
/// "Building [====> ] 12/80: serde", pip's "Progress 1024 of 4096".
fn progress(line: &str) -> Option<f32> {
    static PERCENT: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[\s\[(])(\d{1,3})(?:\.\d+)?%"));
    static PART: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^\[|\] )(\d+)/(\d+)(?:\]|:|\s|$)|^Progress (\d+) of (\d+)$"));
    if let Some(c) = PART.captures(line) {
        let number = |a: usize, b: usize| c.get(a).or(c.get(b)).and_then(|m| m.as_str().parse::<f32>().ok());
        let (done, all) = (number(1, 3)?, number(2, 4)?);
        return (all > 0.0 && done <= all).then(|| done / all);
    }
    PERCENT.captures(line).and_then(|c| c[1].parse::<f32>().ok()).filter(|p| *p <= 100.0).map(|p| p / 100.0)
}

const LACKS: (&str, &str) = ("it needs ", ", which this PC does not have");

/// The library a failed build says it lacks.
fn lacks(why: &str) -> Option<&str> {
    why.strip_prefix(LACKS.0)?.strip_suffix(LACKS.1)
}

/// Why a command failed, from its lines: the library it did not find, else the first line that
/// names an error, else the last one.
fn telling(lines: &[String]) -> Option<String> {
    static LIBRARY: LazyLock<Regex> = LazyLock::new(|| {
        re(r#"system library `([^`]+)` required by|[Pp]ackage '?([\w.+-]+)'?,? (?:required by .*)?(?:was )?not found|No package '([^']+)' found|Dependency "([^"]+)" not found|Could NOT find ([\w+-]+)|package configuration file provided by "([^"]+)"|fatal error: ([\w/.+-]+\.h[a-z]*): No such file|cannot find -l([\w+-]+)"#)
    });
    static ERROR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:npm )?(?:error|fatal|e)(?:\[\w+\])?\s*[:!]|\berror(?:\[\w+\])?: |^npm err!|not authorized|dismissed"));
    let library = lines.iter().find_map(|l| LIBRARY.captures(l)).and_then(|c| c.iter().skip(1).flatten().next().map(|m| format!("{}{}{}", LACKS.0, m.as_str(), LACKS.1)));
    // ("CMake Error at CMakeLists.txt:1 (project):" says why on its next line.)
    let cmake = lines.iter().position(|l| l.starts_with("CMake Error")).and_then(|i| lines.get(i + 1));
    library.or_else(|| cmake.or_else(|| lines.iter().find(|l| ERROR.is_match(l))).or(lines.last()).map(|l| crate::crash_guard::clip(l.trim(), 180).to_string()))
}

/// Runs a command of the installation: its lines go to the window; what it said, or why it failed.
pub async fn run(program: &str, args: &[&str], dir: Option<&Path>, envs: &[(&str, &str)]) -> Result<String, String> {
    use tokio::io::AsyncReadExt;
    static COLOURS: LazyLock<Regex> = LazyLock::new(|| re(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07"));
    let path = crate::apps::which(program).ok_or_else(|| format!("{program} is not on this PC"))?;
    let mut command = tokio::process::Command::new(path);
    command.args(args).envs(envs.iter().copied()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.env("LC_ALL", "C.UTF-8").as_std_mut().process_group(0);
    }
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    crate::shell::hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| format!("{program} did not start: {e}"))?;
    let mut family = Family(child.id());
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let said = std::sync::Mutex::new(Vec::<String>::new());
    let take = |raw: &mut Vec<u8>| {
        let line = COLOURS.replace_all(&String::from_utf8_lossy(raw), "").trim_end().to_string();
        raw.clear();
        if line.trim().is_empty() {
            return;
        }
        if let Some(part) = progress(line.trim()) {
            share(part);
        }
        output(&line);
        let mut said = crate::crash_guard::lock(&said);
        if said.len() == 2000 {
            said.drain(..1000);
        }
        said.push(line);
    };
    async fn read(stream: Option<impl tokio::io::AsyncRead + Unpin>, take: impl Fn(&mut Vec<u8>)) {
        let Some(mut stream) = stream else { return };
        let (mut buffer, mut line) = ([0u8; 8192], Vec::new());
        while let Ok(n @ 1..) = stream.read(&mut buffer).await {
            for byte in &buffer[..n] {
                // (A bar that redraws itself ends its line with a carriage return alone.)
                if matches!(byte, b'\n' | b'\r') { take(&mut line) } else { line.push(*byte) }
            }
        }
        take(&mut line);
    }
    let mut watch = tokio::time::interval(Duration::from_secs(5));
    let mut stands = false;
    let reading = async { tokio::join!(read(out, take), read(err, take)) };
    tokio::pin!(reading);
    loop {
        tokio::select! {
            _ = &mut reading => break,
            _ = watch.tick() => {
                // (A build only: what asks for the password or downloads goes on.)
                let game = program == "nice" && crate::vram_guard::game_now().is_some();
                if game != stands {
                    stands = game;
                    detail(if game { "Waiting until the game is closed" } else { "" });
                    #[cfg(unix)]
                    family.signal(if game { libc::SIGSTOP } else { libc::SIGCONT });
                }
            }
        }
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    family.0 = None;
    let said = std::mem::take(&mut *crate::crash_guard::lock(&said));
    if status.success() {
        Ok(said.join("\n"))
    } else {
        Err(telling(&said).unwrap_or_else(|| format!("{program} ended with {status}")))
    }
}

/// A command that computes for long: behind everything else on the PC, and never beside a game.
async fn compute(program: &str, args: &[&str], dir: &Path, envs: &[(&str, &str)]) -> Result<String, String> {
    while crate::vram_guard::game_now().is_some() {
        detail("Waiting until the game is closed");
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    detail("");
    if cfg!(windows) {
        return run(program, args, Some(dir), envs).await;
    }
    let line: Vec<&str> = ["-n", "19", program].into_iter().chain(args.iter().copied()).collect();
    run("nice", &line, Some(dir), envs).await
}

/// How many compilers may run side by side: two cores stay free, and each gets two GB of memory
/// (a build that fills the memory takes the whole desktop with it).
fn jobs() -> String {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let room = (system.available_memory() / 2_000_000_000) as usize;
    cores.saturating_sub(2).min(room).max(1).to_string()
}

// --------------------------------------------------------------------------- build tools ----

/// The system package that brings each build tool.
const TOOLS: &[(&str, &str)] = &[("git", "git"), ("cargo", "rust"), ("go", "go"), ("npm", "npm"), ("python3", "python"), ("cmake", "cmake"), ("ninja", "ninja"), ("meson", "meson"), ("make", "make"), ("cc", "gcc"), ("pkg-config", "pkgconf"), ("autoreconf", "autoconf")];

/// Makes sure the build tools are here: what is missing comes from the system's packages.
async fn need(tools: &[&str]) -> Result<(), String> {
    let missing: Vec<&str> = tools.iter().copied().filter(|t| crate::apps::which(t).is_none()).collect();
    if missing.is_empty() {
        // (rustup's cargo is only a door until it has been given a compiler.)
        if tools.contains(&"cargo") && crate::apps::which("rustup").is_some() && run("cargo", &["--version"], None, &[]).await.is_err() {
            step("Fetching the Rust compiler");
            run("rustup", &["default", "stable"], None, &[]).await?;
        }
        return Ok(());
    }
    let list = missing.join(", ");
    if crate::apps::which("pacman").is_none() {
        return Err(format!("it has to be built here with {list}, which this PC does not have"));
    }
    let packages: Vec<&str> = missing.iter().filter_map(|m| TOOLS.iter().find(|(tool, _)| tool == m).map(|(_, package)| *package)).collect();
    step(format!("Installing {list} to build it"));
    system_install(&packages).await
}

/// Sir closed the question for the password: it is not asked again in this installation.
pub static DECLINED: AtomicBool = AtomicBool::new(false);

/// Installs packages of the system's own repositories. KDE asks for the password.
pub async fn system_install(packages: &[&str]) -> Result<(), String> {
    const NOT_GIVEN: &str = "the password for the system's packages was not given";
    if DECLINED.load(Ordering::Acquire) {
        return Err(NOT_GIVEN.into());
    }
    detail("The system asks for your password");
    let args: Vec<&str> = ["/usr/bin/pacman", "-S", "--needed", "--noconfirm", "--"].into_iter().chain(packages.iter().copied()).collect();
    run("pkexec", &args, None, &[]).await.map(drop).map_err(|e| {
        let declined = e.contains("dismissed") || e.to_lowercase().contains("not authorized");
        DECLINED.store(declined, Ordering::Release);
        if declined { NOT_GIVEN.to_string() } else { e }
    })
}

/// The packages that may hold a library a build names in its own way: "gtk+-3.0" is gtk3,
/// "PNG" libpng, "curses.h" ncurses, "dbus-1" dbus.
fn package_names(library: &str) -> Vec<String> {
    const OWN: &[(&str, &str)] = &[("gtk+-3.0", "gtk3"), ("gtk+-2.0", "gtk2"), ("glib-2.0", "glib2"), ("alsa", "alsa-lib"), ("curses", "ncurses"), ("qt6", "qt6-base"), ("qt5", "qt5-base"), ("jpeg", "libjpeg-turbo"), ("vulkan", "vulkan-headers"), ("libudev", "systemd-libs"), ("xkbcommon", "libxkbcommon"), ("luajit", "luajit")];
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"[-_]?\d+(?:\.\d+)*$"));
    let name = library.to_lowercase();
    let name = name.rsplit('/').next().unwrap_or("").trim_end_matches(".hpp").trim_end_matches(".h");
    let bare = NUMBER.replace(name, "").to_string();
    let mut all: Vec<String> = OWN.iter().filter(|(n, _)| *n == name || *n == bare).map(|(_, package)| package.to_string()).collect();
    for n in [name.to_string(), bare.clone(), format!("lib{bare}"), bare.trim_start_matches("lib").to_string()] {
        if n.len() > 1 && !all.contains(&n) {
            all.push(n);
        }
    }
    all
}

/// Installs the system's package of a library that a build lacks; whether there was one.
async fn fetch_library(library: &str) -> Result<bool, String> {
    let Some(pacman) = crate::apps::which("pacman") else { return Ok(false) };
    for name in package_names(library) {
        let has = |flag: &'static str| crate::shell::run_helper(&pacman, [flag, "--", &name].map(str::to_string), None, &[], Duration::from_secs(20));
        // (One that is installed already is not what the build lacks.)
        if has("-Si").await.is_ok_and(|o| o.success()) && !has("-Qi").await.is_ok_and(|o| o.success()) {
            step(format!("Installing the library {name} to build it"));
            return system_install(&[&name]).await.map(|()| true);
        }
    }
    Ok(false)
}

// ------------------------------------------------------------------------------- recipes ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recipe {
    Cargo,
    Go,
    Node,
    Python,
    CMake,
    Meson,
    Configure,
    Make,
    /// A script called like the project, which runs as it is.
    Script,
}

/// How a project is built, from the names of the files at its root; else why it is not.
pub fn recipe(root: &[String], name: &str) -> Result<Recipe, String> {
    let has = |file: &str| root.iter().any(|f| f == file);
    let ends = |end: &str| root.iter().any(|f| f.ends_with(end));
    let script = root.iter().any(|f| !f.ends_with(".md") && plain(f.trim_end_matches(".sh")) == plain(name) && (f.ends_with(".sh") || !f.contains('.')));
    if cfg!(windows) && !(has("Cargo.toml") || has("go.mod") || has("package.json")) && (has("CMakeLists.txt") || has("meson.build") || has("configure") || has("Makefile")) && !has("pyproject.toml") && !has("requirements.txt") {
        return Err("it has no ready program for Windows, and building it needs a whole workshop of C++ tools".into());
    }
    Ok(match () {
        _ if has("Cargo.toml") => Recipe::Cargo,
        _ if has("go.mod") => Recipe::Go,
        _ if has("pyproject.toml") || has("setup.py") || has("requirements.txt") || has(&format!("{name}.py")) => Recipe::Python,
        _ if has("package.json") => Recipe::Node,
        _ if has("CMakeLists.txt") => Recipe::CMake,
        _ if has("meson.build") => Recipe::Meson,
        _ if has("configure") || has("configure.ac") || has("autogen.sh") => Recipe::Configure,
        _ if script => Recipe::Script,
        _ if has("Makefile") || has("makefile") || has("GNUmakefile") => Recipe::Make,
        _ if ends(".xcodeproj") || ends(".xcworkspace") || has("Package.swift") => return Err("it is made for Apple's systems".into()),
        _ if ends(".sln") || ends(".slnx") || ends(".csproj") => return Err("it is a .NET program, and its makers offer no ready one for this PC".into()),
        _ if has("build.gradle") || has("build.gradle.kts") || has("pom.xml") => return Err("it is a Java or Android project, and its makers offer no ready program for this PC".into()),
        _ if has("pubspec.yaml") => return Err("it is a Flutter app, and its makers offer no ready one for this PC".into()),
        _ if has("docker-compose.yml") || has("docker-compose.yaml") || has("compose.yaml") || has("compose.yml") || has("Dockerfile") => return Err("it is a server that runs in Docker, not a program for the desktop".into()),
        _ if has("index.html") => return Err("it is a web page: it runs in the browser, there is nothing to install".into()),
        _ => return Err("there is no program in it".into()),
    })
}

/// What a build left: its programs, the main one first, or the line that starts it in its folder.
#[derive(Debug, Default)]
pub struct Built {
    pub programs: Vec<PathBuf>,
    pub start: Option<(Vec<String>, PathBuf)>,
}

/// Builds the source in `source` into the program's folder `into`. A library the build lacks
/// comes from the system's packages, three at most, and the build is tried again.
pub async fn build(recipe: Recipe, source: &Path, into: &Path, project: &Project) -> Result<Built, String> {
    for _ in 0..3 {
        match attempt(recipe, source, into, project).await {
            Err(why) => match lacks(&why) {
                Some(library) if fetch_library(library).await.map_err(|e| format!("{why}: {e}"))? => {}
                _ => return Err(why),
            },
            built => return built,
        }
    }
    attempt(recipe, source, into, project).await
}

async fn attempt(recipe: Recipe, source: &Path, into: &Path, project: &Project) -> Result<Built, String> {
    let name = project.name();
    let prefix = into.display().to_string();
    let jobs = jobs();
    match recipe {
        Recipe::Cargo => {
            holds_a_program(source, |path, text| path.ends_with("src/main.rs") || path.contains("/src/bin/") || (path.ends_with("Cargo.toml") && text().contains("[[bin]]")))?;
            need(&["cargo", "cc"]).await?;
            step("Building it with Cargo");
            let target = source.join("target");
            let envs = [("CARGO_TERM_PROGRESS_WHEN", "always"), ("CARGO_TERM_PROGRESS_WIDTH", "80"), ("CARGO_TARGET_DIR", &*target.display().to_string())];
            compute("cargo", &["build", "--release", "-j", &jobs], source, &envs).await?;
            let built: Vec<PathBuf> = std::fs::read_dir(target.join("release")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_program(p)).collect();
            gather(&built, into)
        }
        Recipe::Go => {
            static MAIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^package main\b"));
            holds_a_program(source, |path, text| path.ends_with(".go") && MAIN.is_match(&text()))?;
            need(&["go"]).await?;
            step("Building it with Go");
            let all = compute("go", &["list", "-f", "{{if eq .Name \"main\"}}{{.ImportPath}}{{end}}", "./..."], source, &[]).await?;
            let programs: Vec<&str> = all.lines().map(str::trim).filter(|l| l.contains('/') && !l.contains(' ') && !BESIDE.is_match(l)).collect();
            let bin = into.join("bin");
            std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
            let to = format!("{}{}", bin.display(), std::path::MAIN_SEPARATOR);
            let args: Vec<&str> = ["build", "-p", &jobs, "-o", &to].into_iter().chain(if programs.is_empty() { vec!["."] } else { programs }).collect();
            compute("go", &args, source, &[]).await?;
            Ok(Built::default())
        }
        Recipe::Node => node(source, into, project).await,
        Recipe::Python => python(source, into, project).await,
        Recipe::CMake => {
            need(&["cmake", "ninja", "cc", "pkg-config"]).await?;
            step("Building it with CMake");
            let rpath = format!("-DCMAKE_INSTALL_RPATH={prefix}/lib");
            let goal = format!("-DCMAKE_INSTALL_PREFIX={prefix}");
            compute("cmake", &["-S", ".", "-B", "jai-build", "-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release", &goal, &rpath, "-DBUILD_TESTING=OFF", "-DCMAKE_POLICY_VERSION_MINIMUM=3.5"], source, &[]).await?;
            compute("cmake", &["--build", "jai-build", "-j", &jobs], source, &[]).await?;
            compute("cmake", &["--install", "jai-build"], source, &[]).await?;
            Ok(Built::default())
        }
        Recipe::Meson => {
            need(&["meson", "ninja", "cc", "pkg-config"]).await?;
            step("Building it with Meson");
            compute("meson", &["setup", "jai-build", "--prefix", &prefix, "--buildtype", "release"], source, &[]).await?;
            compute("ninja", &["-C", "jai-build", "-j", &jobs, "install"], source, &[]).await?;
            Ok(Built::default())
        }
        Recipe::Configure => {
            need(&["make", "cc", "pkg-config"]).await?;
            step("Building it with configure and make");
            if !source.join("configure").is_file() {
                if source.join("autogen.sh").is_file() {
                    compute("sh", &["autogen.sh"], source, &[("NOCONFIGURE", "1")]).await?;
                } else {
                    need(&["autoreconf"]).await?;
                    compute("autoreconf", &["-fi"], source, &[]).await?;
                }
            }
            compute("sh", &["configure", &format!("--prefix={prefix}")], source, &[]).await?;
            compute("make", &["-j", &jobs], source, &[]).await?;
            compute("make", &["install"], source, &[]).await?;
            Ok(Built::default())
        }
        Recipe::Make => {
            need(&["make", "cc", "pkg-config"]).await?;
            step("Building it with make");
            let before = programs_in(source);
            compute("make", &["-j", &jobs], source, &[]).await?;
            let goal = [format!("PREFIX={prefix}"), format!("prefix={prefix}")];
            // (One that installs into the system's folders alone is refused there; what it built
            // is taken from where it lies.)
            let installed = compute("make", &["install", &goal[0], &goal[1]], source, &[]).await;
            if installed.is_ok() && !programs_in(into).is_empty() {
                return Ok(Built::default());
            }
            let built: Vec<PathBuf> = programs_in(source).into_iter().filter(|p| !before.contains(p)).collect();
            gather(&built, into)
        }
        Recipe::Script => {
            let home = into.join("project");
            std::fs::rename(source, &home).or_else(|_| copy_all(source, &home)).map_err(|e| e.to_string())?;
            let script = std::fs::read_dir(&home).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.is_file() && p.extension().is_none_or(|e| e == "sh") && p.file_stem().is_some_and(|s| plain(&s.to_string_lossy()) == plain(name)));
            let script = script.ok_or("there is no program in it")?;
            if !is_script(&script) {
                return Err("there is no program in it".into());
            }
            runnable(&script)?;
            Ok(Built { programs: vec![script], start: None })
        }
    }
}

fn programs_in(dir: &Path) -> Vec<PathBuf> {
    files(dir).into_iter().filter(|p| is_program(p) || (is_script(p) && p.parent().is_some_and(|d| d.ends_with("bin")))).collect()
}

/// What lies beside a project's program: how it is tried, shown and looked after.
static BESIDE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:^|[/\\])(?:_?examples?|testdata|tests?(?:[_-][\w-]+)?|bench(?:es|marks?)?|fuzz|xtask|hack|internal|vendor|third_party|node_modules)(?:[/\\]|$)"));

const LIBRARY: &str = "it is a library for programmers, with no program in it";

/// Whether the source has a program in it, by what each file is called and holds: building a
/// library would take its time and leave nothing to start.
fn holds_a_program(source: &Path, tells: impl Fn(&str, &dyn Fn() -> String) -> bool) -> Result<(), String> {
    files(source)
        .iter()
        .map(|f| (f, f.strip_prefix(source).unwrap_or(f).display().to_string().replace('\\', "/")))
        .any(|(file, inside)| !BESIDE.is_match(&inside) && tells(&format!("/{inside}"), &|| std::fs::read_to_string(file).unwrap_or_default()))
        .then_some(())
        .ok_or_else(|| LIBRARY.to_string())
}

/// Copies what was built into the program's `bin`.
fn gather(built: &[PathBuf], into: &Path) -> Result<Built, String> {
    let bin = into.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    for from in built {
        if let Some(file) = from.file_name() {
            std::fs::copy(from, bin.join(file)).map_err(|e| e.to_string())?;
        }
    }
    if built.is_empty() { Err(LIBRARY.into()) } else { Ok(Built::default()) }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    for file in files(from) {
        let to = to.join(file.strip_prefix(from).unwrap_or(&file));
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::copy(&file, to)?;
    }
    Ok(())
}

/// A program for Node: the package its makers published, when npm names this very repository as
/// its home; else it is packed from the source.
async fn node(source: &Path, into: &Path, project: &Project) -> Result<Built, String> {
    let package: serde_json::Value = std::fs::read_to_string(source.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if package["bin"].is_null() && package["directories"]["bin"].is_null() {
        let electron = package["dependencies"]["electron"].is_string() || package["devDependencies"]["electron"].is_string() || source.join("src-tauri").is_dir();
        return Err(if electron { "it is a desktop app whose makers offer no ready one for this PC" } else if package["scripts"]["start"].is_string() || package["scripts"]["dev"].is_string() { "it is a web app for a server, not a program for the desktop" } else { LIBRARY }.into());
    }
    need(&["npm"]).await?;
    step("Installing it with npm");
    let name = package["name"].as_str().unwrap_or("").to_string();
    let home = if name.is_empty() || name.starts_with('-') { String::new() } else { run("npm", &["view", &name, "repository.url"], Some(source), &[]).await.unwrap_or_default().to_lowercase() };
    let wanted = format!("github.com/{}", project.repo.to_lowercase());
    let what = if home.trim().trim_end_matches(".git").ends_with(&wanted) {
        name
    } else {
        compute("npm", &["install", "--no-fund", "--no-audit"], source, &[]).await?;
        compute("npm", &["run", "build", "--if-present"], source, &[]).await?;
        let packed = compute("npm", &["pack", "--silent"], source, &[]).await?;
        source.join(packed.lines().last().unwrap_or("").trim()).display().to_string()
    };
    let prefix = into.display().to_string();
    compute("npm", &["install", "--global", "--prefix", &prefix, "--no-fund", "--no-audit", &what], source, &[]).await?;
    let bin = if cfg!(windows) { into.to_path_buf() } else { into.join("bin") };
    let mut programs: Vec<PathBuf> = std::fs::read_dir(bin).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| if cfg!(windows) { p.extension().is_some_and(|e| e == "cmd") } else { p.is_file() }).collect();
    programs.sort_by_key(|p| p.file_stem().is_none_or(|s| plain(&s.to_string_lossy()) != plain(project.title())));
    Ok(Built { programs, start: None })
}

/// A program for Python, in an environment of its own: a package with commands is installed into
/// it; a project that is started by its script stays a folder, beside the packages it asks for.
async fn python(source: &Path, into: &Path, project: &Project) -> Result<Built, String> {
    let python = if cfg!(windows) { "python" } else { "python3" };
    need(&[python]).await?;
    let text = |file: &str| std::fs::read_to_string(source.join(file)).unwrap_or_default();
    let (modern, setup) = (text("pyproject.toml"), text("setup.py") + &text("setup.cfg"));
    let commands = ["[project.scripts]", "[project.gui-scripts]", "[tool.poetry.scripts]"].iter().any(|s| modern.contains(s)) || ["console_scripts", "gui_scripts", "scripts="].iter().any(|s| setup.contains(s));
    let script = [format!("{}.py", project.name()), format!("{}.py", project.title()), "main.py".into(), "app.py".into(), "__main__.py".into(), "run.py".into(), "launch.py".into(), "start.py".into(), "gui.py".into(), "cli.py".into(), "webui.py".into()].into_iter().find(|s| source.join(s).is_file());
    if !commands && script.is_none() {
        return Err(LIBRARY.into());
    }
    step("Making a Python environment for it");
    let environment = into.join("python");
    run(python, &["-m", "venv", &environment.display().to_string()], Some(source), &[]).await?;
    let bin = environment.join(if cfg!(windows) { "Scripts" } else { "bin" });
    let own_python = bin.join(if cfg!(windows) { "python.exe" } else { "python" }).display().to_string();
    let pip = |what: Vec<String>, bar: bool| {
        let own_python = own_python.clone();
        async move {
            let mut args = vec!["-m".to_string(), "pip".into(), "install".into(), "--no-input".into(), "--disable-pip-version-check".into()];
            if bar {
                args.extend(["--progress-bar".into(), "raw".into()]);
            }
            args.extend(what);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            compute(&own_python, &args, source, &[]).await
        }
    };
    // (pip tells its downloads in numbers since 24.1.)
    let version = run(&own_python, &["-m", "pip", "--version"], Some(source), &[]).await.unwrap_or_default();
    let version: Vec<u32> = version.split_whitespace().nth(1).unwrap_or("").split('.').filter_map(|n| n.parse().ok()).collect();
    let bar = version >= vec![24, 1];
    step("Installing it with the packages it needs");
    if commands {
        pip(vec![source.display().to_string()], bar).await?;
        let mut programs = commands_of(&environment);
        programs.sort_by_key(|p| p.file_stem().is_none_or(|s| plain(&s.to_string_lossy()) != plain(project.title())));
        return if programs.is_empty() { Err(LIBRARY.into()) } else { Ok(Built { programs, start: None }) };
    }
    if source.join("requirements.txt").is_file() {
        pip(vec!["-r".into(), "requirements.txt".into()], bar).await?;
    }
    let home = into.join("project");
    std::fs::rename(source, &home).or_else(|_| copy_all(source, &home)).map_err(|e| e.to_string())?;
    let script = home.join(script.unwrap_or_default()).display().to_string();
    Ok(Built { programs: Vec::new(), start: Some((vec![own_python, script], home)) })
}

/// The commands a Python project brought itself, as pip noted them: those of the packages it
/// needs are not its own.
fn commands_of(environment: &Path) -> Vec<PathBuf> {
    let below = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let (bin, from, libraries) = if cfg!(windows) { ("Scripts", "../../Scripts/", vec![environment.join("Lib")]) } else { ("bin", "../../../bin/", below(environment.join("lib"))) };
    libraries
        .iter()
        .flat_map(|l| below(l.join("site-packages")))
        .filter(|package| package.join("direct_url.json").is_file())
        .filter_map(|package| std::fs::read_to_string(package.join("RECORD")).ok())
        .flat_map(|record| record.lines().filter_map(|l| l.split(',').next()?.strip_prefix(from).map(|name| environment.join(bin).join(name))).collect::<Vec<_>>())
        .filter(|command| command.is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commands_lines_tell_how_far_it_is() {
        for (line, part) in [
            ("Receiving objects:  45% (450/1000), 12.30 MiB | 3.10 MiB/s", Some(0.45)),
            ("[ 12%] Building CXX object src/CMakeFiles/app.dir/main.cpp.o", Some(0.12)),
            ("[30/120] Compiling C object app.p/main.c.o", Some(0.25)),
            ("    Building [=======>            ] 45/300: serde, tokio", Some(0.15)),
            ("Progress 1024 of 4096", Some(0.25)),
            ("   Compiling serde v1.0.210", None),
            ("warning: 12/24 is a date in this file", None),
            ("Downloaded 900% of nothing", None),
        ] {
            let got = progress(line.trim());
            assert!(match (got, part) { (Some(a), Some(b)) => (a - b).abs() < 0.001, (None, None) => true, _ => false }, "{line}: {got:?}");
        }
    }

    #[test]
    fn a_failed_build_is_told_by_the_line_that_says_why() {
        let why = |lines: &[&str]| telling(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(why(&["   Compiling alsa-sys v0.3.1", "error: failed to run custom build command for `alsa-sys v0.3.1`", "  The system library `alsa` required by crate `alsa-sys` was not found."]), "it needs alsa, which this PC does not have");
        assert_eq!(why(&["Run-time dependency gtk4 found: NO", "meson.build:12:0: ERROR: Dependency \"gtk4\" not found, tried pkgconfig"]), "it needs gtk4, which this PC does not have");
        assert_eq!(why(&["main.c:3:10: fatal error: curses.h: No such file or directory", "make: *** [Makefile:4: main.o] Error 1"]), "it needs curses.h, which this PC does not have");
        assert_eq!(why(&["Checking", "error[E0433]: failed to resolve: use of undeclared crate", "more"]), "error[E0433]: failed to resolve: use of undeclared crate");
        assert_eq!(why(&["CMake Error at CMakeLists.txt:1 (cmake_minimum_required):", "  Compatibility with CMake < 3.5 has been removed.", "-- Configuring incomplete, errors occurred!"]), "Compatibility with CMake < 3.5 has been removed.");
        assert_eq!(why(&["one", "the last word"]), "the last word");
        assert_eq!(telling(&[]), None);
        assert_eq!(lacks("it needs gtk4, which this PC does not have"), Some("gtk4"));
        for (library, package) in [("gtk+-3.0", "gtk3"), ("wayland-protocols", "wayland-protocols"), ("PNG", "libpng"), ("curses.h", "ncurses"), ("dbus-1", "dbus"), ("libadwaita-1", "libadwaita"), ("SQLite3", "sqlite"), ("webkit2gtk-4.1", "webkit2gtk-4.1")] {
            assert!(package_names(library).iter().any(|p| p == package), "{library}: {:?}", package_names(library));
        }
    }

    /// httpie's commands are called "http" and "https", and its packages bring some of their own.
    #[test]
    fn a_python_projects_own_commands_are_told_from_those_of_its_packages() {
        let dir = std::env::temp_dir().join(format!("jai-commands-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (bin, up, packages) = if cfg!(windows) { ("Scripts", "../../Scripts", "Lib/site-packages") } else { ("bin", "../../../bin", "lib/python3.14/site-packages") };
        let put = |file: String, text: String| {
            let file = dir.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        for command in ["http", "https", "pygmentize", "pip", "python"] {
            put(format!("{bin}/{command}"), String::new());
        }
        put(format!("{packages}/httpie-3.2.dist-info/direct_url.json"), "{}".into());
        put(format!("{packages}/httpie-3.2.dist-info/RECORD"), format!("{up}/http,sha256=x,221\n{up}/https,sha256=y,221\n{up}/gone,,\nbin/no_command.py,,\nhttpie/core.py,sha256=z,9\n"));
        put(format!("{packages}/pygments-2.dist-info/RECORD"), format!("{up}/pygmentize,sha256=x,221\n"));
        assert_eq!(commands_of(&dir), [dir.join(bin).join("http"), dir.join(bin).join("https")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_files_at_the_root_say_how_it_is_built() {
        let how = |files: &[&str], name: &str| recipe(&files.iter().map(|f| f.to_string()).collect::<Vec<_>>(), name);
        assert_eq!(how(&["Cargo.toml", "Makefile", "README.md"], "tool"), Ok(Recipe::Cargo));
        assert_eq!(how(&["go.mod", "main.go"], "tool"), Ok(Recipe::Go));
        assert_eq!(how(&["main.py", "requirements.txt", "package.json"], "tool"), Ok(Recipe::Python));
        assert_eq!(how(&["package.json", "index.js"], "tool"), Ok(Recipe::Node));
        if !cfg!(windows) {
            assert_eq!(how(&["CMakeLists.txt", "Makefile"], "tool"), Ok(Recipe::CMake));
            assert_eq!(how(&["Makefile", "main.c"], "tool"), Ok(Recipe::Make));
            assert_eq!(how(&["Makefile", "neofetch", "neofetch.1"], "neofetch"), Ok(Recipe::Script));
        }
        for (files, said) in [(&["App.xcodeproj", "README.md"][..], "Apple"), (&["App.sln"][..], ".NET"), (&["Dockerfile", "README.md"][..], "Docker"), (&["index.html", "style.css"][..], "browser"), (&["README.md", "LICENSE"][..], "no program")] {
            assert!(how(files, "tool").is_err_and(|why| why.contains(said)), "{files:?}");
        }
    }
}
