//! The installer (Sir, 2026-11-19: "the installer should look JAI themed and automaticly download
//! everything that is needed"; 2026-11-20: "when installing JAI everything should get downloaded
//! from the github repo"). It is JAI.exe itself, started by the setup from GitHub (`setup/`), on
//! its own or with `--install`. Its window (`gui::run_installer`) logs in at Sir's PC like the
//! phone page (for the account alone), puts this program into J.A.I.'s folder, unpacks eSpeak NG
//! out of the setup, fetches the engine (llama.cpp's server) and the voice lock's model from
//! GitHub, then the voice, the ears and the brain (`--download-models`), puts J.A.I. in the Start
//! menu and starts him. He answers on the processor: no graphics card is needed. Nothing is
//! downloaded from Sir's PC.

use crate::config::{ConfigStore, JaiConfig};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// The program's own name in its folder.
const PROGRAM: &str = if cfg!(windows) { "JAI.exe" } else { "jai" };

/// Where J.A.I. is installed: %LOCALAPPDATA%\Programs\JAI, on Linux ~/.local/share/jai.
pub fn folder() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs"));
    #[cfg(not(windows))]
    let base = data_home();
    base.map_or_else(|| PathBuf::from("JAI"), |d| d.join(if cfg!(windows) { "JAI" } else { "jai" }))
}

/// Linux's folder for programs' data: $XDG_DATA_HOME, else ~/.local/share.
#[cfg(not(windows))]
pub(crate) fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
}

/// What a new PC fetches from GitHub (address, size, SHA-256): the engine, the llama.cpp server
/// this J.A.I. runs with, from llama.cpp's own release (the processor's build for this system);
/// and the voice lock's model from sherpa-onnx's (its tag is spelt so there).
#[cfg(windows)]
pub(crate) const ENGINE: (&str, u64, &str) = ("https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-cpu-x64.zip", 25_288_075, "44b70b20f3374eec3d16a002beceefef33cc3565678caeb3eea5f6cacba61836");
#[cfg(not(windows))]
pub(crate) const ENGINE: (&str, u64, &str) = if cfg!(target_arch = "aarch64") {
    ("https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-arm64.tar.gz", 19_014_279, "068e15b27cfaf2733855c313baad26fbce84952cbb770500e806073c41aa4214")
} else {
    ("https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-x64.tar.gz", 23_454_685, "ab5837cca2317cfb7ecb5f85b550934e7355cd9df74cdde6e106581457034dbb")
};
const VOICE_LOCK: (&str, u64, &str) = ("https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34_LM.onnx", 26_530_550, "e9848563da86f263117134dfd7ad63c92355b37de492b55e325400c9d9c39012");
/// The Workshop's engine on an x86-64 PC: the same release's Vulkan build, which runs on the
/// graphics card while no game wants it, and on the processor alone (`--device none`) while one
/// does. Fetched when the Workshop first starts (`card_engine`).
#[cfg(windows)]
const CARD_ENGINE: (&str, u64, &str) = ("https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-vulkan-x64.zip", 39_160_850, "d29a16265d26ef7598209caaf1a544cbfa6abe2858c24b0ce4ae6bff87a76f22");
#[cfg(not(windows))]
const CARD_ENGINE: (&str, u64, &str) = ("https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-ubuntu-vulkan-x64.tar.gz", 37_166_104, "75b7044df1232bd5bc78ffc753f14a5a44d9f3b5c67228b6103705c57084d02d");

/// The setup a new Windows PC starts with: the newest on J.A.I.'s releases page (the phone page's
/// `/install` sends there).
pub const SETUP: &str = "https://github.com/JayKaey/JAI/releases/latest/download/JAI-setup.exe";

/// A file into `to`, its size and SHA-256 checked (one that is here and right
/// already stays, a damaged one goes); `what` names it in the window.
pub(crate) async fn fetch(http: &reqwest::Client, (url, size, sha): (&str, u64, &str), to: &Path, what: &str, said: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    if std::fs::metadata(to).is_ok_and(|m| m.len() == size) && sha256(to).is_ok_and(|s| s == sha) {
        return Ok(());
    }
    crate::models::download_to(http, url, to, Some(size), &|got, _| said(format!("Fetching {what} · {} of {} MB", got / 1_000_000, size / 1_000_000)))
        .await
        .map_err(|e| format!("{what} did not come ({e}). Check the internet connection and start the installer again; it goes on where it stopped."))?;
    if sha256(to)? != sha {
        let _ = std::fs::remove_file(to);
        return Err(format!("{what} came damaged. Start the installer again."));
    }
    Ok(())
}

/// A file's SHA-256, in hex.
pub(crate) fn sha256(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match std::io::Read::read(&mut file, &mut buf).map_err(|e| e.to_string())? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    Ok(hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

/// This program (the setup's) into J.A.I.'s folder as `exe`: a copy, never onto itself.
fn program(exe: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me.canonicalize().ok() != exe.canonicalize().ok() {
        let part = exe.with_extension("part");
        std::fs::copy(&me, &part).and_then(|_| std::fs::rename(&part, exe)).map_err(|e| format!("J.A.I. could not be put into {}: {e}", exe.display()))?;
    }
    Ok(())
}

/// Windows' own tar (Windows 10 and later carry one that reads zip).
#[cfg(windows)]
pub(crate) fn tar() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("tar.exe"), |root| PathBuf::from(root).join("System32").join("tar.exe"))
}

/// Unpacks a zip (Windows) or the engine's .tar.gz (Linux, without its one top folder) into `into`.
async fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let mut command = tokio::process::Command::new(tar());
    #[cfg(not(windows))]
    let mut command = tokio::process::Command::new("tar");
    #[cfg(not(windows))]
    command.arg("--strip-components=1");
    crate::shell::hide_console(&mut command);
    let status = command.arg("-xf").arg(archive).arg("-C").arg(into).status().await.map_err(|e| format!("tar did not start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} could not be unpacked ({status}).", archive.display()))
    }
}

/// Whether this PC is logged in already, so the installer's UPDATE needs no login: one of Sir's
/// Main PCs with his admin account, or another PC holding its key to his Main PC.
pub fn logged_in(config: &ConfigStore) -> bool {
    if crate::fleet::is_client(&config.read(|c| c.main_pc.clone())) {
        crate::fleet::key(config).is_some()
    } else {
        crate::accounts::admin(&config.read(|c| c.memory_db_path.clone())).is_some()
    }
}

/// Installs J.A.I. into the current folder (the install folder) from GitHub, after the login (his
/// admin account on a Main PC, or an account at his Main PC): this program, his engines, the
/// voice lock's model, then his models; puts him in the Start menu and starts him. `said`: each
/// step, for the window.
pub async fn install(config: &ConfigStore, said: impl Fn(String) + Sync) -> Result<(), String> {
    if !logged_in(config) {
        return Err("Log in first.".into());
    }
    let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
    config.snapshot().save().map_err(|e| e.to_string())?;
    let exe = std::env::current_dir().map_err(|e| e.to_string())?.join(PROGRAM);
    program(&exe)?;
    engines(&http, config, &said).await?;
    let speaker = Path::new(&config.read(|c| c.silero_vad_model_path.clone())).parent().unwrap_or(Path::new("models")).join("speaker").join(crate::speaker_id::MODEL);
    fetch(&http, VOICE_LOCK, &speaker, "the voice lock", &said).await?;
    // His voice, his ears and his brain: from where every J.A.I. fetches them.
    said("Fetching his voice, his ears and his brain (this takes a while)…".into());
    let mut child = std::process::Command::new(&exe).arg("--download-models").spawn().map_err(|e| format!("J.A.I. did not start: {e}"))?;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if let Some(line) = std::fs::read_to_string("jai.log").ok().and_then(|log| log.lines().rev().find(|l| l.contains("[MODELS]") || l.contains("[LLM]")).map(str::to_string)) {
            said(line.split_once("] ").map_or(line.as_str(), |(_, rest)| rest).trim().chars().take(90).collect());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    };
    if !status.success() {
        return Err("Some of his models did not come: start the installer again to finish.".into());
    }
    if let Err(e) = start_menu(&exe) {
        tracing::warn!("[INSTALL] No Start menu entry: {e}");
    }
    std::process::Command::new(&exe).spawn().map_err(|e| format!("J.A.I. did not start: {e}"))?;
    said("J.A.I. is installed and starts now.".into());
    Ok(())
}

/// J.A.I. in the Start menu.
#[cfg(windows)]
fn start_menu(exe: &Path) -> Result<(), String> {
    shortcut(exe, "JAI", "J.A.I.").map(drop)
}

/// A program in the Start menu, under `name`: the shortcut's own file.
#[cfg(windows)]
pub(crate) fn shortcut(exe: &Path, name: &str, about: &str) -> Result<PathBuf, String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let programs = PathBuf::from(std::env::var_os("APPDATA").ok_or("no APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs");
    let folder = exe.parent().unwrap_or(Path::new("."));
    let file = programs.join(format!("{name}.lnk"));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(&HSTRING::from(exe.as_os_str())).map_err(|e| e.to_string())?;
        link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str())).map_err(|e| e.to_string())?;
        link.SetDescription(&HSTRING::from(about)).map_err(|e| e.to_string())?;
        link.cast::<IPersistFile>().map_err(|e| e.to_string())?.Save(&HSTRING::from(file.as_os_str()), true).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

/// The shortcuts to this program in the Start menu and among the taskbar's pins show the picture
/// file `icon`: whether one of them showed another.
#[cfg(windows)]
pub(crate) fn shortcuts_show(icon: &Path) -> Result<bool, String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READWRITE};
    use windows::Win32::UI::Shell::{IShellLinkW, SHChangeNotify, ShellLink, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    let menus = PathBuf::from(std::env::var_os("APPDATA").ok_or("no APPDATA")?).join("Microsoft");
    let me = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().to_lowercase();
    let text = |wide: &[u16]| String::from_utf16_lossy(&wide[..wide.iter().position(|c| *c == 0).unwrap_or(wide.len())]);
    let wanted = icon.to_string_lossy().into_owned();
    let mut changed = false;
    for menu in [r"Windows\Start Menu\Programs", r"Internet Explorer\Quick Launch\User Pinned\TaskBar"] {
        let files = std::fs::read_dir(menus.join(menu)).into_iter().flatten().flatten().map(|entry| entry.path());
        for file in files.filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))) {
            let file = HSTRING::from(file.as_os_str());
            let show = || -> windows::core::Result<bool> {
                // SAFETY: COM on this thread; both buffers outlive the calls that fill them.
                unsafe {
                    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    let stored = link.cast::<IPersistFile>()?;
                    stored.Load(&file, STGM_READWRITE)?;
                    let (mut target, mut shown, mut index) = ([0u16; 1024], [0u16; 1024], 0i32);
                    link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
                    link.GetIconLocation(&mut shown, &mut index)?;
                    if text(&target).to_lowercase() != me || text(&shown) == wanted {
                        return Ok(false);
                    }
                    link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
                    stored.Save(&file, true).map(|()| true)
                }
            };
            // SAFETY: as above; asked for again on a thread that has it, it only says so.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            // (A shortcut that cannot be read is not his.)
            changed |= show().unwrap_or(false);
        }
    }
    if changed {
        // SAFETY: a notice without items: Explorer reads its icons again.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
    Ok(changed)
}

/// eSpeak NG out of the setup on Windows (beside this program; Linux has its own package), and
/// the engine from llama.cpp's release, each where it is missing.
async fn engines(http: &reqwest::Client, config: &ConfigStore, said: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    #[cfg(windows)]
    {
        let espeak = Path::new("runtime").join("espeak-ng");
        if !espeak.join("libespeak-ng.dll").is_file() {
            let zip = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("espeak-ng.zip");
            if !zip.is_file() {
                return Err(format!("eSpeak NG is missing: install J.A.I. with the setup from GitHub ({SETUP})."));
            }
            unpack(&zip, &espeak).await?;
        }
    }
    let dir = PathBuf::from(config.read(|c| c.llm_runtime_dir.clone()));
    if crate::runtime::engine_binary(&dir).is_some() {
        return Ok(());
    }
    put_engine(http, ENGINE, &dir, said).await
}

/// llama.cpp's release `engine` unpacked into `dir`, with only the server and what it loads.
async fn put_engine(http: &reqwest::Client, engine: (&str, u64, &str), dir: &Path, said: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    let archive = dir.with_extension(if cfg!(windows) { "zip" } else { "tar.gz" });
    fetch(http, engine, &archive, "his engine (llama.cpp)", said).await?;
    said("Unpacking his engine…".into());
    let unpacked = unpack(&archive, dir).await;
    let _ = std::fs::remove_file(&archive);
    unpacked?;
    // The release's other tools are not his: only the server and what it loads stay (files alone
    // go, so a folder of his own there is never touched).
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) && !engine_keeps(&entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    crate::runtime::engine_binary(dir).map(|_| ()).ok_or("His engine came without its program. Start the installer again.".into())
}

/// The Workshop's engine folder, fetched first if need be: on an x86-64 PC the Vulkan build beside
/// his own engine (`runtime/llama-vulkan` beside `runtime/llama`), elsewhere (ARM, the Pi) his own.
pub async fn card_engine(dir: &Path, said: &(dyn Fn(String) + Sync)) -> Result<PathBuf, String> {
    if !cfg!(target_arch = "x86_64") {
        return Ok(dir.to_path_buf());
    }
    let card = dir.with_file_name(format!("{}-vulkan", dir.file_name().map_or("llama".into(), |n| n.to_string_lossy())));
    if crate::runtime::engine_binary(&card).is_none() {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
        put_engine(&http, CARD_ENGINE, &card, said).await?;
    }
    Ok(card)
}

/// Whether a file of llama.cpp's release is one his engine needs: the server, the libraries it
/// loads (`….dll` on Windows, `lib….so…` on Linux, with the links by their shorter names) and
/// the licences.
fn engine_keeps(name: &str) -> bool {
    if name.starts_with("LICENSE") || name == "llama-server" || name == "llama-server.exe" {
        return true;
    }
    let library = name.strip_suffix(".dll").or_else(|| name.strip_prefix("lib").and_then(|rest| rest.split_once(".so")).map(|(library, _)| library));
    library.map(|l| l.strip_prefix("lib").unwrap_or(l)).is_some_and(|l| l.starts_with("ggml-cpu") || ["llama-server-impl", "llama-common", "llama", "mtmd", "ggml", "ggml-base", "ggml-vulkan", "omp"].contains(&l))
}

/// J.A.I. in the applications menu.
#[cfg(not(windows))]
fn start_menu(exe: &Path) -> Result<(), String> {
    let apps = data_home().ok_or("no HOME")?.join("applications");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    std::fs::write(apps.join("jai.desktop"), menu_entry(exe)).map_err(|e| e.to_string())
}

/// The menu entry for the program at `exe`. KDE gives Plasma's window list, pressed keys and
/// screenshots only to a program whose entry asks for them (KWin finds it by the path in Exec).
#[cfg(not(windows))]
pub(crate) fn menu_entry(exe: &Path) -> String {
    let folder = exe.parent().unwrap_or(Path::new("."));
    format!(
        "[Desktop Entry]\nType=Application\nName=J.A.I.\nComment=Local voice assistant\nExec=\"{}\"\nPath={}\nIcon=jaios\nTerminal=false\nCategories=Utility;\nX-KDE-Wayland-Interfaces=org_kde_plasma_window_management,org_kde_kwin_fake_input,zkde_screencast_unstable_v1\nX-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\n",
        exe.display(),
        folder.display()
    )
}

/// Keeps the menu entry naming this program where it runs now (written when it did not):
/// whether it was written.
#[cfg(not(windows))]
pub fn keep_menu_entry() -> bool {
    let (Ok(exe), Some(home)) = (std::env::current_exe(), data_home()) else { return false };
    if std::fs::read_to_string(home.join("applications").join("jai.desktop")).is_ok_and(|now| now == menu_entry(&exe)) {
        return false;
    }
    start_menu(&exe).is_ok()
}

/// The installer: its window, in the install folder.
pub fn run() -> ExitCode {
    let into = folder();
    if let Err(e) = std::fs::create_dir_all(&into).and_then(|_| std::env::set_current_dir(&into)) {
        eprintln!("J.A.I. cannot be installed into {}: {e}", into.display());
        return ExitCode::FAILURE;
    }
    let Ok(rt) = tokio::runtime::Runtime::new() else { return ExitCode::FAILURE };
    match crate::gui::run_installer(rt.handle().clone(), ConfigStore::new(JaiConfig::load()), into) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("The installer's window did not open: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of llama.cpp's release his engine keeps the server, what it loads and the licences, on
    /// either system; the release's other tools go.
    #[test]
    fn the_engine_keeps_only_the_server() {
        let windows = ["llama-server.exe", "llama-server-impl.dll", "llama-common.dll", "llama.dll", "mtmd.dll", "ggml.dll", "ggml-base.dll", "ggml-cpu-haswell.dll", "ggml-vulkan.dll", "libomp.dll", "LICENSE", "LICENSE-curl"];
        // (The names in release b12774's archives for x86-64 and ARM64, and the Workshop's Vulkan one.)
        let linux = ["llama-server", "libllama-server-impl.so", "libllama-common.so", "libllama-common.so.1", "libllama-common.so.1.1.0", "libllama.so.1", "libllama.so.1.1.0", "libmtmd.so.1", "libggml.so.1.1.1", "libggml-base.so.1", "libggml-cpu-skylakex.so", "libggml-cpu-armv8.2_3.so", "libggml-vulkan.so"];
        for kept in windows.into_iter().chain(linux) {
            assert!(engine_keeps(kept), "{kept}");
        }
        for gone in ["llama.exe", "llama", "llama-cli.exe", "llama-cli-impl.dll", "llama-bench.exe", "llama-connect.exe", "ggml-rpc.dll", "rpc-server.exe", "llama-cli", "libggml-rpc.so", "llama-quantize", "libllama-cli-impl.so", "libllama-perplexity-impl.so"] {
            assert!(!engine_keeps(gone), "{gone}");
        }
    }

    /// One of Sir's Main PCs (Sir, 2026-11-25) is logged in once his admin account is made there:
    /// its UPDATE and the install itself need no other PC.
    #[test]
    fn a_main_pc_is_logged_in_with_his_admin_account() {
        let dir = std::env::temp_dir().join(format!("jai_install_main_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("jai_memory.db").to_string_lossy().to_string();
        let config = ConfigStore::new(JaiConfig { memory_db_path: db.clone(), ..Default::default() });
        assert!(!logged_in(&config), "no admin account yet");
        crate::accounts::make_admin(&db, &crate::vault::Vault::in_memory(), "Mustermann", "geheim123").unwrap();
        assert!(logged_in(&config));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A new PC takes nothing from Sir's PC (Sir, 2026-11-20): what it fetches is a file of a
    /// release on GitHub, held to its size and SHA-256.
    #[test]
    fn everything_a_new_pc_fetches_comes_from_github() {
        for (url, size, sha) in [ENGINE, VOICE_LOCK, CARD_ENGINE] {
            assert!(url.starts_with("https://github.com/") && url.contains("/releases/download/"), "{url}");
            assert!(size > 1_000_000, "{url}");
            assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{url}");
        }
        assert!(SETUP.starts_with("https://github.com/JayKaey/JAI/releases/"));
        assert!(folder().ends_with(if cfg!(windows) { "JAI" } else { "jai" }));
    }

    /// A file is kept only whole and as published: a damaged one is thrown away (from a server
    /// on this PC that answers "abc").
    #[tokio::test]
    async fn a_download_is_kept_only_when_its_digest_is_right() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0u8; 2048];
                let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await;
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc").await;
            }
        });
        let dir = std::env::temp_dir().join(format!("jai-fetch-{}", std::process::id()));
        let to = dir.join("abc.bin");
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        fetch(&http, (&url, 3, abc), &to, "a test file", &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"abc");
        // Here and right already: it stays.
        fetch(&http, ("http://127.0.0.1:1/nothing", 3, abc), &to, "a test file", &|_| {}).await.unwrap();
        // Not what was published: it goes, and the window says so.
        std::fs::remove_file(&to).unwrap();
        let damaged = fetch(&http, (&url, 3, &"0".repeat(64)), &to, "a test file", &|_| {}).await.unwrap_err();
        assert!(damaged.contains("damaged"), "{damaged}");
        assert!(!to.exists() && !dir.join("abc.bin.part").exists());
        // Another size than published: not fetched again and again, not kept.
        let other = fetch(&http, (&url, 4, abc), &to, "a test file", &|_| {}).await.unwrap_err();
        assert!(other.contains("it has 3 bytes, not 4"), "{other}");
        assert!(!to.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stream that breaks off (reqwest: "error decoding response body") goes on by a Range.
    #[tokio::test]
    async fn a_broken_download_goes_on_where_it_stopped() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let ranges = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = ranges.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0u8; 2048];
                let n = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..n]).to_lowercase();
                let answer: &[u8] = if request.contains("range: bytes=2-") {
                    seen.lock().unwrap().push(2);
                    b"HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nConnection: close\r\n\r\nc"
                } else {
                    b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nab" // the line drops after two bytes
                };
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, answer).await;
            }
        });
        let dir = std::env::temp_dir().join(format!("jai-resume-{}", std::process::id()));
        let to = dir.join("abc.bin");
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        // What 3.4.0 did, one GET: the cut stream is the error a friend's installer showed.
        let mut answer = http.get(&url).send().await.unwrap();
        let cut = loop {
            match answer.chunk().await {
                Ok(Some(_)) => continue,
                Ok(None) => panic!("the stream should break off"),
                Err(e) => break e.to_string(),
            }
        };
        assert!(cut.starts_with("error decoding response body"), "{cut}");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        fetch(&http, (&url, 3, abc), &to, "a test file", &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"abc");
        assert_eq!(*ranges.lock().unwrap(), vec![2], "it went on from byte 2, once");
        assert!(!dir.join("abc.bin.part").exists());
        // A model, its size unknown: the server's own length decides when it is whole.
        let model = dir.join("model.onnx");
        assert_eq!(crate::models::download_to(&http, &url, &model, None, &|_, _| {}).await, Ok(3));
        assert_eq!(std::fs::read(&model).unwrap(), b"abc");
        assert_eq!(*ranges.lock().unwrap(), vec![2, 2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Windows' own tar unpacks a zip with its folders (eSpeak NG's data, the engine's libraries).
    #[cfg(windows)]
    #[tokio::test]
    async fn a_zip_is_unpacked_with_its_folders() {
        let dir = std::env::temp_dir().join(format!("jai-unpack-{}", std::process::id()));
        let (from, into, zip) = (dir.join("from"), dir.join("into"), dir.join("espeak-ng.zip"));
        std::fs::create_dir_all(from.join("espeak-ng-data")).unwrap();
        std::fs::write(from.join("libespeak-ng.dll"), b"dll").unwrap();
        std::fs::write(from.join("espeak-ng-data").join("en_dict"), b"dict").unwrap();
        assert!(std::process::Command::new(tar()).arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&from).arg(".").status().unwrap().success());
        unpack(&zip, &into).await.unwrap();
        assert_eq!(std::fs::read(into.join("libespeak-ng.dll")).unwrap(), b"dll");
        assert_eq!(std::fs::read(into.join("espeak-ng-data").join("en_dict")).unwrap(), b"dict");
        assert!(unpack(&dir.join("no such.zip"), &into).await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
