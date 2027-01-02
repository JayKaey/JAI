//! The system clipboard: "what's in my clipboard?", "summarise what I copied", "copy that".
//! Windows uses the native clipboard API on the Win32 worker thread; Linux uses wl-clipboard
//! (Wayland) or xclip (X11).

const MAX_CHARS: usize = 20_000;

#[cfg(windows)]
mod native {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    /// Another program may hold the clipboard for a moment.
    fn open() -> Result<(), String> {
        for _ in 0..10 {
            // SAFETY: opening the clipboard without an owner window.
            if unsafe { OpenClipboard(HWND(0)) }.is_ok() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        Err("the clipboard is in use by another program".into())
    }

    pub fn read() -> Result<String, String> {
        open()?;
        // SAFETY: the clipboard is open; the handle is only used while locked and before closing.
        let result = unsafe {
            match GetClipboardData(CF_UNICODETEXT.0 as u32) {
                Ok(handle) if handle.0 != 0 => {
                    let mem = HGLOBAL(handle.0 as *mut core::ffi::c_void);
                    let ptr = GlobalLock(mem) as *const u16;
                    if ptr.is_null() {
                        Err("the clipboard text could not be read".to_string())
                    } else {
                        let mut len = 0usize;
                        while *ptr.add(len) != 0 && len < 4_000_000 {
                            len += 1;
                        }
                        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                        let _ = GlobalUnlock(mem);
                        Ok(text)
                    }
                }
                _ => Ok(String::new()),
            }
        };
        // SAFETY: balanced with the successful OpenClipboard above.
        unsafe {
            let _ = CloseClipboard();
        }
        result
    }

    pub fn write(text: &str) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        open()?;
        // SAFETY: the allocation is filled while locked and handed to the clipboard, which owns it.
        let result = unsafe {
            (|| -> Result<(), String> {
                EmptyClipboard().map_err(|e| e.message().to_string())?;
                let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.message().to_string())?;
                let dst = GlobalLock(mem) as *mut u16;
                if dst.is_null() {
                    return Err("could not lock clipboard memory".into());
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                let _ = GlobalUnlock(mem);
                SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(mem.0 as isize)).map_err(|e| e.message().to_string())?;
                Ok(())
            })()
        };
        // SAFETY: balanced with the successful OpenClipboard above.
        unsafe {
            let _ = CloseClipboard();
        }
        result
    }
}

#[cfg(windows)]
pub async fn read() -> Result<String, String> {
    crate::win32::call(native::read).await?
}

#[cfg(windows)]
pub async fn write(text: &str) -> Result<(), String> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    crate::win32::call(move || native::write(&text)).await?
}

#[cfg(not(windows))]
pub async fn read() -> Result<String, String> {
    crate::kde::blocking(read_now).await?
}

/// KDE's Klipper holds the clipboard on the session bus.
#[cfg(not(windows))]
pub fn read_now() -> Result<String, String> {
    crate::kde::call::<_, String>("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "getClipboardContents", &()).map_err(|e| format!("Klipper (KDE's clipboard) did not answer: {e}"))
}

#[cfg(not(windows))]
pub fn write_now(text: &str) -> Result<(), String> {
    crate::kde::call::<_, ()>("org.kde.klipper", "/klipper", "org.kde.klipper.klipper", "setClipboardContents", &(text,)).map_err(|e| format!("Klipper (KDE's clipboard) did not answer: {e}"))
}

#[cfg(not(windows))]
pub async fn write(text: &str) -> Result<(), String> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    crate::kde::blocking(move || write_now(&text)).await?
}

/// Copies a file itself, as the file manager does: it is pasted into a chat or a folder.
pub async fn write_file(file: &std::path::Path) -> Result<(), String> {
    if crate::platform::hands_off() {
        return Ok(());
    }
    let path = file.to_string_lossy();
    #[cfg(windows)]
    let (program, args) = ("powershell", vec!["-NoProfile".to_string(), "-Command".into(), format!("Set-Clipboard -LiteralPath '{}'", path.replace('\'', "''"))]);
    #[cfg(not(windows))]
    let (program, args) = ("wl-copy", vec!["--type".to_string(), "text/uri-list".into(), format!("file://{}", path.split('/').map(urlencoding::encode).collect::<Vec<_>>().join("/"))]);
    let mut copy = tokio::process::Command::new(program);
    copy.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::shell::hide_console(&mut copy);
    match tokio::time::timeout(std::time::Duration::from_secs(10), copy.status()).await {
        Ok(Ok(done)) if done.success() => Ok(()),
        _ => Err("The file could not be copied.".into()),
    }
}

/// The picture in the clipboard, if there is one.
pub async fn picture() -> Option<image::RgbaImage> {
    if crate::platform::hands_off() {
        return None;
    }
    #[cfg(windows)]
    let (program, args) = ("powershell", vec!["-NoProfile", "-STA", "-Command", "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $i=[Windows.Forms.Clipboard]::GetImage(); if($i){$m=New-Object IO.MemoryStream; $i.Save($m,[Drawing.Imaging.ImageFormat]::Png); [Convert]::ToBase64String($m.ToArray())}"]);
    #[cfg(not(windows))]
    let (program, args) = ("wl-paste", vec!["--type", "image/png"]);
    let mut paste = tokio::process::Command::new(program);
    paste.args(args).stdin(std::process::Stdio::null()).kill_on_drop(true);
    crate::shell::hide_console(&mut paste);
    let out = tokio::time::timeout(std::time::Duration::from_secs(10), paste.output()).await.ok()?.ok().filter(|out| out.status.success())?.stdout;
    #[cfg(windows)]
    let out = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, String::from_utf8_lossy(&out).trim()).ok()?;
    tokio::task::spawn_blocking(move || image::load_from_memory(&out).ok().map(|picture| picture.into_rgba8())).await.ok()?
}

/// The `clipboard` tool: read (for summarising, translating …) or write.
pub async fn tool(args: &serde_json::Value) -> Result<String, String> {
    let action = crate::tools::str_arg(args, &["action"]).unwrap_or("read").to_lowercase();
    match action.as_str() {
        "write" | "copy" | "set" => {
            let text = crate::tools::str_arg(args, &["text", "content"]).ok_or("clipboard(write) needs 'text'.")?;
            write(text).await?;
            Ok(format!("Copied {} characters to the clipboard.", text.chars().count()))
        }
        "copy_screenshot" => {
            write_file(&crate::image_viewer::latest_screenshot().ok_or("There is no screenshot yet, Sir.")?).await?;
            Ok("The screenshot is in your clipboard, Sir.".into())
        }
        _ => {
            let text = read().await?;
            if text.trim().is_empty() {
                return Ok("The clipboard is empty (or holds no text).".into());
            }
            let count = text.chars().count();
            let shown: String = text.chars().take(6000).collect();
            Ok(format!("Clipboard ({count} characters):\n{shown}{}", if count > 6000 { "\n…" } else { "" }))
        }
    }
}

pub fn tool_definition() -> serde_json::Value {
    serde_json::json!({"type": "function", "function": {
        "name": "clipboard",
        "description": "Sir's clipboard: action read (returns the copied text, e.g. to summarise, translate or explain it) or write (text) to copy something for him, or copy_screenshot for his newest screenshot.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["read", "write", "copy_screenshot"]},
            "text": {"type": "string"}
        }, "required": ["action"]}
    }})
}

#[cfg(all(test, windows))]
mod tests {
    #[tokio::test]
    #[ignore = "uses the real clipboard"]
    async fn round_trip() {
        let before = super::read().await.unwrap_or_default();
        if before.is_empty() {
            return; // may hold an image: nothing we could restore losslessly
        }
        super::write("J.A.I. clipboard test \u{2713} äöü").await.unwrap();
        assert_eq!(super::read().await.unwrap(), "J.A.I. clipboard test \u{2713} äöü");
        super::write(&before).await.unwrap();
    }
}
