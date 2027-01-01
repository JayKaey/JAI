//! Small OS-specific helpers.

/// Raises the calling thread's scheduling priority (audio/VAD: highest, STT and the HUD's
/// windows: above normal).
pub fn raise_thread_priority(audio: bool) {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_HIGHEST,
        };
        let priority = if audio { THREAD_PRIORITY_HIGHEST } else { THREAD_PRIORITY_ABOVE_NORMAL };
        // SAFETY: adjusts only the current thread's priority.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
    }
    // Raising a thread needs a privilege on Linux, which RealtimeKit (rtkit, the service PipeWire
    // raises its own threads through) has: it lowers the thread's niceness on request. Left at 0,
    // the HUD's thread had its turns taken by Whisper's and Kokoro's sixteen workers, and his
    // frames stuttered while he listened, thought or spoke (Sir, 2026-12-05: "on linux he doesnt
    // work as smooth as on windows"). Threads the thread starts inherit it, as Whisper's workers
    // do from the STT thread: above everything else, as `urgent` makes them on Windows. Without
    // rtkit (or a bus that does not answer within half a second) it stays where it is. Where the
    // limits of Sir's session allow it (RLIMIT_NICE) nobody has to be asked.
    #[cfg(target_os = "linux")]
    {
        let nice: i32 = if audio { -11 } else { -10 };
        // SAFETY: gettid has no preconditions, and the other two read and set the niceness of
        // threads of this process alone. (Started below normal on purpose, a test run beside
        // Sir's game, he stays where he was put.)
        let (tid, below, put) = unsafe {
            let below = libc::getpriority(libc::PRIO_PROCESS, libc::getpid() as u32) > 0;
            (libc::syscall(libc::SYS_gettid) as u64, below, !below && libc::setpriority(libc::PRIO_PROCESS, 0, nice) == 0)
        };
        if below || put {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = std::thread::Builder::new().name("jai-rtkit".into()).spawn(move || {
            let raised = zbus::blocking::Connection::system()
                .and_then(|bus| bus.call_method(Some("org.freedesktop.RealtimeKit1"), "/org/freedesktop/RealtimeKit1", Some("org.freedesktop.RealtimeKit1"), "MakeThreadHighPriority", &(tid, nice)).map(drop))
                .map_err(|e| e.to_string());
            let _ = tx.send(raised);
        });
        let name = std::thread::current().name().unwrap_or("?").to_string();
        match asked.ok().and_then(|_| rx.recv_timeout(std::time::Duration::from_millis(500)).ok()) {
            Some(Ok(())) => tracing::info!("[PRIORITY] '{name}' runs at nice {nice} (rtkit)"),
            Some(Err(e)) => tracing::warn!("[PRIORITY] rtkit would not raise '{name}': {e}"),
            None => tracing::warn!("[PRIORITY] rtkit did not answer for '{name}'"),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = audio;
}

/// While it lives the whole process runs above normal priority. whisper.cpp starts its own
/// worker threads at normal priority whatever the thread that called it has, so with a compile
/// or a game on every core a half-second decode took one to three seconds (jai.log,
/// 2026-11-09, rustc at 99 %). Above normal, all of them are served first for the half second
/// a decode lasts. A process started below normal on purpose (a test run beside Sir's game)
/// stays where it was put.
pub struct Urgent(#[cfg_attr(not(windows), allow(dead_code))] Option<u32>);

/// The process's priority class.
#[cfg(windows)]
pub fn priority_class() -> u32 {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetPriorityClass};
    // SAFETY: reads this process's own priority class.
    unsafe { GetPriorityClass(GetCurrentProcess()) }
}

pub fn urgent() -> Urgent {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
        let was = priority_class();
        // SAFETY: sets this process's own priority class.
        if was == NORMAL_PRIORITY_CLASS.0 && unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) }.is_ok() {
            return Urgent(Some(was));
        }
    }
    Urgent(None)
}

impl Drop for Urgent {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(was) = self.0 {
            use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, PROCESS_CREATION_FLAGS};
            // SAFETY: puts this process's own priority class back.
            let _ = unsafe { SetPriorityClass(GetCurrentProcess(), PROCESS_CREATION_FLAGS(was)) };
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};

    /// A decode runs above normal and leaves the process as it found it; a run started below
    /// normal (beside Sir's game) is never raised.
    #[test]
    fn a_decode_is_urgent_only_for_as_long_as_it_lasts() {
        let before = priority_class();
        {
            let _urgent = urgent();
            let during = priority_class();
            if before == NORMAL_PRIORITY_CLASS.0 {
                assert_eq!(during, ABOVE_NORMAL_PRIORITY_CLASS.0);
            } else {
                assert_eq!(during, before, "a lowered process stays lowered");
            }
        }
        assert_eq!(priority_class(), before);
    }
}

/// Puts the calling thread back at normal priority (what `raise_thread_priority` raised; its
/// workers started from now on inherit it on Linux).
pub fn normal_thread_priority() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END, THREAD_PRIORITY_NORMAL};
        // SAFETY: adjusts only the current thread's priority. (`lower_thread_priority` is a mode
        // of its own there, and has to end first.)
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
        }
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: plain system calls on the calling thread (its id), changing only its own niceness.
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, libc::syscall(libc::SYS_gettid) as libc::id_t, 0);
        }
    }
}

/// Background scans (the application, file and track indexes, the disk map) must never compete
/// with audio, speech recognition or an order: the thread goes to background mode, the disk's
/// lowest priority as well as the processor's (2026-12-01: the first order after a start waited
/// 8.6 s for a model read from the hard disk while the file index walked it).
pub fn lower_thread_priority() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // SAFETY: adjusts only the current thread's scheduling.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: plain system calls on the calling thread (its id), changing only its own
        // niceness and its disk class (idle: it reads only when no one else does).
        unsafe {
            let tid = libc::syscall(libc::SYS_gettid);
            libc::setpriority(libc::PRIO_PROCESS, tid as libc::id_t, 19);
            // (IOPRIO_WHO_PROCESS takes a thread's id; class 3, idle, sits above bit 13.)
            libc::syscall(libc::SYS_ioprio_set, 1 as libc::c_long, tid, (3 << 13) as libc::c_long);
        }
    }
    #[cfg(target_os = "ios")]
    // SAFETY: the calling thread's own class. (Such work goes to the small cores.)
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

/// Whether a thread that was lowered can be put back again (`normal_thread_priority`). A stock
/// Linux lets no program do that.
pub fn lowering_can_be_undone() -> bool {
    #[cfg(target_os = "linux")]
    {
        let mut most = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: fills the struct it is given. (The limit is 20 less the niceness allowed.)
        unsafe { libc::getrlimit(libc::RLIMIT_NICE, &mut most) == 0 && most.rlim_cur >= 20 }
    }
    #[cfg(not(target_os = "linux"))]
    true
}

/// `--console`: the live log in the terminal JAI was started from, or else in a new console
/// window (JAI itself never opens one).
pub fn open_console() {
    attach_parent_console();
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{AllocConsole, GetConsoleWindow};
        // SAFETY: console allocation for this process only.
        unsafe {
            if GetConsoleWindow().0 == 0 && !stdout_redirected() {
                let _ = AllocConsole();
            }
        }
    }
}

/// JAI is a windowless (GUI-subsystem) program. Diagnostics (`--selftest`, `--check-models`,
/// …) started from a terminal print into that terminal instead.
pub fn attach_parent_console() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{AttachConsole, GetConsoleWindow, ATTACH_PARENT_PROCESS};
        // SAFETY: console queries/attachment for this process only.
        unsafe {
            if GetConsoleWindow().0 == 0 && !stdout_redirected() {
                let _ = AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
    }
}

/// stdout goes to a pipe or file (e.g. a launcher capturing the log).
#[cfg(windows)]
fn stdout_redirected() -> bool {
    use windows::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
    // SAFETY: reads this process' own standard handle.
    unsafe { GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| h.0 != 0 && h.0 != -1) }
}

/// True when log output is visible somewhere (a console or a redirected stdout).
#[cfg(windows)]
pub fn has_console() -> bool {
    use windows::Win32::System::Console::GetConsoleWindow;
    // SAFETY: plain query.
    unsafe { GetConsoleWindow().0 != 0 || stdout_redirected() }
}

/// Reports a fatal start-up problem: logged, and shown in a dialog when there is no console.
pub fn alert(text: &str) {
    tracing::error!("{text}");
    #[cfg(windows)]
    if !has_console() {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the text buffer outlives the (blocking) call.
        unsafe {
            MessageBoxW(HWND(0), PCWSTR(wide.as_ptr()), w!("J.A.I."), MB_ICONERROR | MB_OK | MB_SETFOREGROUND);
        }
    }
    // (Started from the menu he has no terminal to show it in: KDE's notification shows it.)
    #[cfg(not(windows))]
    let _ = crate::kde::notify("J.A.I. could not start", text);
}

/// Held for the lifetime of the app; a second `JAI.exe` sees it and only brings up the HUD.
pub struct SingleInstance {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

impl SingleInstance {
    /// None when another JAI is already running.
    pub fn acquire() -> Option<Self> {
        #[cfg(windows)]
        {
            use windows::core::w;
            use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
            use windows::Win32::System::Threading::CreateMutexW;
            // SAFETY: named mutex creation; the handle is owned by the returned guard.
            unsafe {
                match CreateMutexW(None, false, w!("Local\\JAI-V3-single-instance")) {
                    Ok(handle) if GetLastError() == ERROR_ALREADY_EXISTS => {
                        let _ = CloseHandle(handle);
                        None
                    }
                    Ok(handle) => Some(Self { handle }),
                    // Cannot tell: rather start than refuse to.
                    Err(_) => Some(Self { handle: HANDLE(0) }),
                }
            }
        }
        // His name on the session bus (none there: rather start than refuse to).
        #[cfg(not(windows))]
        (crate::tray::own_bus_name(crate::tray::INSTANCE) != Some(false)).then_some(Self {})
    }
}

#[cfg(not(windows))]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        crate::tray::release_bus_name(crate::tray::INSTANCE);
    }
}

#[cfg(windows)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        if self.handle.0 != 0 {
            // SAFETY: the handle is owned by this guard.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

/// A scripted session (a self-test, a silent conversation) holds this as well. It runs where
/// Sir cannot see it, so the JAI he starts himself asks it to give way (`tray`) rather than
/// asking it for a HUD that is on no screen.
#[cfg(windows)]
const TEST_SESSION: windows::core::PCWSTR = windows::core::w!("Local\\JAI-V3-test-session");

static IN_TEST_SESSION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This process is a scripted session, until it ends.
pub fn mark_test_session() {
    IN_TEST_SESSION.store(true, std::sync::atomic::Ordering::Release);
    // SAFETY: named mutex creation; the handle stays open until the process ends, on purpose.
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::System::Threading::CreateMutexW(None, false, TEST_SESSION);
    }
    #[cfg(not(windows))]
    let _ = crate::tray::own_bus_name(crate::tray::TEST_SESSION);
}

/// Whether he runs inside his own app on an iPhone or iPad (`ios_inside`), with no screen, no other programs and no PC around
/// him. (`JAI_INSIDE`: a trial of that on a PC.)
pub fn inside() -> bool {
    static TRIED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("JAI_INSIDE").is_some());
    cfg!(target_os = "ios") || *TRIED
}

/// Whether he may fetch his models from the web. Inside the phone they come from the PC, over the Wi-Fi at home: mobile data
/// costs. (`JAI_FETCHES`: the trial in a simulator, which has no PC.)
pub fn may_fetch() -> bool {
    !inside() || std::env::var_os("JAI_FETCHES").is_some()
}

/// Whether he may compute hard for many seconds now: iOS ends an app that does so behind another one (48 seconds of the
/// processor within a minute). What a start reads in waits for that; a sentence and its answer are far less. And on the phone's few
/// cores it waits for Sir too: first come his ears and his voice, and while he is spoken to, that alone (`phone_self::at_rest`).
pub fn may_work_hard() -> bool {
    #[cfg(target_os = "ios")]
    if !crate::ios_inside::is_front() {
        return false;
    }
    !inside() || crate::phone_self::at_rest()
}

/// … and waits until he may.
pub async fn until_he_may_work_hard() {
    while !may_work_hard() {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

pub fn in_test_session() -> bool {
    IN_TEST_SESSION.load(std::sync::atomic::Ordering::Acquire)
}

/// Whether a scripted session was asked to show `what` (`JAI_DEMO=boot-long,idle,night,music`),
/// so that it can be looked at there. Never outside a scripted session.
pub fn demo(what: &str) -> bool {
    in_test_session() && std::env::var("JAI_DEMO").is_ok_and(|v| v.split(',').any(|d| d.trim() == what))
}

/// A scripted session that never moves the focus, its own windows' or anyone else's: Sir may
/// be playing on another monitor. Every test session but the window drill's, which drives the
/// HUD's own keys.
pub fn quiet_session() -> bool {
    in_test_session() && !crate::window_drill::enabled()
}

/// Tests keep their hands off Sir's players: neither `cargo test` nor any scripted session (the
/// window drill too) pauses, resumes or skips his music and videos, presses a media key, starts
/// a player or opens a music link. (2026-11-08: the exhaustive verifier's "Pause." went through
/// the dispatcher's instant stop and paused his players three times while he used the PC.)
pub fn hands_off() -> bool {
    cfg!(test) || in_test_session()
}

/// Whether a scripted session is running on this desktop.
pub fn test_session_running() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        // SAFETY: named mutex creation; the handle is closed again right here.
        unsafe {
            match windows::Win32::System::Threading::CreateMutexW(None, false, TEST_SESSION) {
                Ok(handle) => {
                    let running = GetLastError() == ERROR_ALREADY_EXISTS;
                    let _ = CloseHandle(handle);
                    running
                }
                Err(_) => false,
            }
        }
    }
    #[cfg(not(windows))]
    crate::tray::test_session_running()
}

/// Whether a desktop session is available for the HUD window.
pub fn has_display() -> bool {
    cfg!(windows)
        || cfg!(target_os = "macos")
        || cfg!(target_os = "android")
        || std::env::var_os("DISPLAY").is_some()
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Opens a file, a folder or a link with its default app (ShellExecute; `xdg-open` on Linux).
pub fn open(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    let opened = crate::win32::shell_execute(target, None, None);
    #[cfg(not(windows))]
    let opened = crate::apps::spawn_detached("xdg-open", &[target.to_string()]);
    opened
}

/// The names of the programs that run, and of the game that does (Minecraft's program is "java"). (On
/// Linux out of `/proc` itself: sysinfo looks at every thread of every one of them, and takes each
/// thread for a program.)
pub fn programs() -> Vec<String> {
    let game = crate::vram_guard::game_now().map(|(game, _)| game);
    #[cfg(target_os = "linux")]
    let names = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(|c: char| c.is_ascii_digit()));
    #[cfg(target_os = "linux")]
    return names.filter_map(|entry| Some(std::fs::read_to_string(entry.path().join("comm")).ok()?.trim_end().to_string())).chain(game).collect();
    #[cfg(not(target_os = "linux"))]
    {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut system = System::new();
        system.refresh_processes_specifics(ProcessesToUpdate::All, ProcessRefreshKind::new());
        system.processes().values().map(|p| p.name().to_string_lossy().into_owned()).chain(game).collect()
    }
}

/// A game, video or presentation covers the foreground window's whole monitor (on Linux: the
/// window in front is fullscreen, as KDE Plasma tells).
pub fn foreground_is_fullscreen() -> bool {
    #[cfg(windows)]
    return crate::win32::foreground_is_fullscreen();
    #[cfg(not(windows))]
    crate::plasma::active().is_some_and(|w| w.is(crate::plasma::state::FULLSCREEN))
}

/// The program in front, by its process name (None where the desktop won't say: GNOME's
/// Wayland tells no outside program which window has the focus).
pub fn foreground_process() -> Option<String> {
    #[cfg(windows)]
    return crate::win32::foreground_info().map(|(process, _)| process);
    #[cfg(not(windows))]
    {
        let out = |program: &str, args: &[&str]| {
            let out = std::process::Command::new(program).args(args).output().ok().filter(|o| o.status.success())?;
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        let pid = if let Some(window) = crate::plasma::active() {
            window.pid.to_string()
        } else if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            serde_json::from_str::<serde_json::Value>(&out("hyprctl", &["activewindow", "-j"])?).ok()?["pid"].as_i64()?.to_string()
        } else {
            out("xdotool", &["getactivewindow", "getwindowpid"])?
        };
        std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|name| name.trim().to_string())
    }
}

/// The title of the window Sir is working in ("… - YouTube - Google Chrome"), where the desktop
/// tells it (on Linux: KDE Plasma).
pub fn foreground_title() -> Option<String> {
    #[cfg(windows)]
    return crate::win32::user_window().map(|w| w.title);
    #[cfg(not(windows))]
    crate::plasma::active().map(|w| w.title)
}

/// Seconds since Sir last touched the keyboard or the mouse (None where the system won't say).
#[cfg(windows)]
pub fn idle_seconds() -> Option<u64> {
    crate::win32::idle_seconds()
}

/// Seconds since Sir last touched the keyboard or the mouse: KWin's (KDE Plasma), else GNOME's
/// idle monitor (X11 and Wayland), else `xprintidle` (X11); None where none answers. The last
/// two are read by a thread of its own every two seconds: the HUD asks every second and must
/// not wait for a process.
#[cfg(not(windows))]
pub fn idle_seconds() -> Option<u64> {
    use std::sync::atomic::{AtomicU64, Ordering};
    if let Some(seconds) = crate::plasma::idle_seconds() {
        return Some(seconds);
    }
    static IDLE_MS: AtomicU64 = AtomicU64::new(u64::MAX);
    static READER: std::sync::Once = std::sync::Once::new();
    READER.call_once(|| {
        let read = || -> Option<u64> {
            let run = |program: &str, args: &[&str]| {
                let out = std::process::Command::new(program).args(args).stderr(std::process::Stdio::null()).output().ok()?;
                out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
            };
            // "(uint64 1234,)"
            let gnome = run("gdbus", &["call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor", "--object-path", "/org/gnome/Mutter/IdleMonitor/Core", "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"]);
            gnome
                .and_then(|s| s.split_whitespace().nth(1).and_then(|n| n.trim_end_matches([',', ')']).parse().ok()))
                .or_else(|| std::env::var_os("DISPLAY").and_then(|_| run("xprintidle", &[])).and_then(|s| s.parse().ok()))
        };
        // (Nothing answers the first time: no thread asking every two seconds for nothing.)
        if let Some(first) = read() {
            IDLE_MS.store(first, Ordering::Relaxed);
            let _ = std::thread::Builder::new().name("jai-idle".into()).spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                IDLE_MS.store(read().unwrap_or(u64::MAX), Ordering::Relaxed);
            });
        }
    });
    let ms = IDLE_MS.load(Ordering::Relaxed);
    (ms != u64::MAX).then_some(ms / 1000)
}
