//! Duplicate files (Sir, 2026-12-03): "find duplicate files in my Downloads", "find duplicate
//! photos in my Pictures", "finde doppelte Dateien in Downloads". Files are grouped by size, and
//! only those that share a size are read: their SHA-256 (ring) decides. The groups stand in a
//! window of his own (`gui_duplicates`), the most space wasted first. Sir ticks the copies that
//! are to go, nothing is ticked for him and one of each always stays; one key sends what he
//! ticked to the Recycle Bin (KDE: the freedesktop Trash). Nothing is removed without his click.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Files with the same content.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub size: u64,
    pub files: Vec<PathBuf>,
}

impl Group {
    /// What the copies beyond the first take.
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

/// What the window shows.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub folder: PathBuf,
    pub groups: Vec<Group>,
    /// The copies Sir ticked to go.
    pub ticked: BTreeSet<PathBuf>,
    pub scanning: bool,
    /// What the last click did.
    pub said: String,
}

/// What the window shows (kept after it closes, for its exit).
static VIEW: Mutex<Option<View>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);

pub fn view<R>(f: impl FnOnce(&mut Option<View>) -> R) -> R {
    f(&mut VIEW.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
}

/// The window comes up for `folder`, reading.
pub fn open(folder: PathBuf) {
    view(|v| *v = Some(View { folder, scanning: true, ..View::default() }));
    OPEN.store(true, Ordering::Release);
    crate::gui::sync_windows();
}

/// The scan of `folder` is through: the window shows its groups (if it is still open for it),
/// and what he says of them (shown, spoken).
pub fn found(folder: &Path, groups: Vec<Group>) -> (String, String) {
    let (copies, wasted): (usize, u64) = (groups.iter().map(|g| g.files.len() - 1).sum(), groups.iter().map(Group::wasted).sum());
    let place = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
    let said = match groups.len() {
        0 => (format!("No duplicates in {place}."), format!("No duplicates in {place}, Sir.")),
        n => (
            format!("{n} groups of duplicates in {place}: {copies} copies, {} wasted. Tick the copies that are to go.", crate::file_ops::human_size(wasted)),
            format!("{copies} {} in {place}, Sir, {} in all. They are in the window; tick the ones to go.", if copies == 1 { "copy" } else { "copies" }, crate::file_ops::human_size(wasted)),
        ),
    };
    view(|v| {
        if let Some(v) = v.as_mut().filter(|v| v.folder == folder) {
            (v.groups, v.scanning) = (groups, false);
        }
    });
    crate::gui::refresh();
    said
}

/// A copy ticked or unticked.
pub fn flip(file: &Path) {
    view(|v| {
        if let Some(v) = v.as_mut() {
            v.said.clear();
            if !v.ticked.remove(file) {
                v.ticked.insert(file.to_path_buf());
            }
        }
    });
}

/// A file as the window names it: its name, and the folder below the scanned one it lies in.
pub fn shown(root: &Path, file: &Path) -> String {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match file.parent().and_then(|p| p.strip_prefix(root).ok()).filter(|p| !p.as_os_str().is_empty()) {
        Some(below) => format!("{name}  \u{00B7}  {}", below.display()),
        None => name,
    }
}

const PHOTOS: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "bmp", "tif", "tiff", "dng", "cr2", "nef", "arw", "raw"];
/// How many files are looked at, at most (a whole drive is the disk map's to read).
const MOST: usize = 200_000;

/// The groups of files with the same content under `root` (`photos`: pictures only), the most
/// space wasted first. Empty files are all alike and waste nothing: they are left out.
pub fn scan(root: &Path, photos: bool) -> Vec<Group> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let files = walkdir::WalkDir::new(root).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).take(MOST);
    for entry in files {
        if photos && !entry.path().extension().and_then(|e| e.to_str()).is_some_and(|e| PHOTOS.contains(&e.to_lowercase().as_str())) {
            continue;
        }
        match entry.metadata() {
            Ok(meta) if meta.len() > 0 => by_size.entry(meta.len()).or_default().push(entry.into_path()),
            _ => {}
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    for (size, files) in by_size.into_iter().filter(|(_, files)| files.len() > 1) {
        let mut by_hash: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
        for file in files {
            if let Some(hash) = sha256(&file) {
                by_hash.entry(hash).or_default().push(file);
            }
        }
        groups.extend(by_hash.into_values().filter(|files| files.len() > 1).map(|mut files| {
            files.sort();
            Group { size, files }
        }));
    }
    groups.sort_by(|a, b| b.wasted().cmp(&a.wasted()).then_with(|| a.files.cmp(&b.files)));
    groups
}

pub(crate) fn sha256(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        match file.read(&mut buffer).ok()? {
            0 => return Some(digest.finish().as_ref().to_vec()),
            n => digest.update(&buffer[..n]),
        }
    }
}

/// Where what he ticks goes, as it is named.
pub const BIN: &str = if cfg!(windows) { "Recycle Bin" } else { "Trash" };

/// What Sir ticked, to the Recycle Bin (KDE: the Trash); the groups lose those files.
pub fn trash_ticked() {
    let Some(files) = view(|v| v.as_ref().map(|v| v.ticked.iter().cloned().collect::<Vec<_>>())) else { return };
    let said = match to_trash(&files) {
        Ok(1) => format!("One copy is in the {BIN}."),
        Ok(n) => format!("{n} copies are in the {BIN}."),
        Err(e) => format!("Nothing was moved: {e}"),
    };
    view(|v| {
        if let Some(v) = v.as_mut() {
            v.ticked.retain(|f| f.exists());
            for group in &mut v.groups {
                group.files.retain(|f| f.exists());
            }
            v.groups.retain(|g| g.files.len() > 1);
            v.said = said;
        }
    });
    crate::gui::refresh();
}

/// Sends `files` to the Recycle Bin (KDE: the Trash): how many went. Never from a test.
pub(crate) fn to_trash(files: &[PathBuf]) -> Result<usize, String> {
    if crate::platform::hands_off() || crate::platform::in_test_session() || crate::live_self_tester::dry() {
        return Err("not from a test session".into());
    }
    #[cfg(windows)]
    return recycle(files);
    #[cfg(not(windows))]
    return freedesktop_trash(files, &crate::apps::home_dir().ok_or("no home folder")?.join(".local/share/Trash"));
}

/// The shell's own delete with undo: what Explorer does, without its questions.
#[cfg(windows)]
fn recycle(files: &[PathBuf]) -> Result<usize, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // The paths, each ended by a NUL, the list by another.
    let mut from: Vec<u16> = Vec::new();
    for file in files {
        from.extend(std::path::absolute(file).unwrap_or_else(|_| file.clone()).as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0) as u16, ..Default::default() };
    // SAFETY: `from` is a list ended by two NULs and outlives the call.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(format!("Windows refused (code {code})"));
    }
    Ok(files.iter().filter(|f| !f.exists()).count())
}

/// The freedesktop Trash (KDE's): each file moved into `trash`/files, with `trash`/info/NAME
/// .trashinfo saying where it came from and when (so Dolphin can put it back).
#[cfg(any(not(windows), test))]
fn freedesktop_trash(files: &[PathBuf], trash: &Path) -> Result<usize, String> {
    let (store, info) = (trash.join("files"), trash.join("info"));
    std::fs::create_dir_all(&store).and_then(|_| std::fs::create_dir_all(&info)).map_err(|e| e.to_string())?;
    let mut moved = 0;
    for file in files {
        let Some(name) = file.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        // (A name the Trash holds already gets a number.)
        let taken = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name}.{n}"))).find(|t| !store.join(t).exists() && !info.join(format!("{t}.trashinfo")).exists()).unwrap_or(name);
        let note = info.join(format!("{taken}.trashinfo"));
        let path = std::path::absolute(file).unwrap_or_else(|_| file.clone());
        let entry = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encoded(&path), chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
        if std::fs::write(&note, entry).is_err() {
            continue;
        }
        // shortcut: a file on another drive than the home Trash stays where it is (no copy into
        // the drive's own .Trash-UID); upgrade when Sir keeps duplicates on a second drive.
        if std::fs::rename(file, store.join(&taken)).is_ok() {
            moved += 1;
        } else {
            let _ = std::fs::remove_file(&note);
        }
    }
    Ok(moved)
}

/// A path as the Trash writes it: every byte outside the plain ones as %XX.
#[cfg(any(not(windows), test))]
fn encoded(path: &Path) -> String {
    path.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jai_duplicates_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("old")).unwrap();
        dir
    }

    #[test]
    fn the_same_content_is_found_however_it_is_named() {
        let dir = folder("scan");
        let photo = vec![7u8; 5000];
        for (name, bytes) in [("holiday.jpg", &photo[..]), ("old/holiday (1).jpg", &photo[..]), ("copy.JPG", &photo[..]), ("notes.txt", b"same size!"), ("other.txt", b"same SIZE!"), ("a.txt", b"twice"), ("old/b.txt", b"twice"), ("empty1", b""), ("empty2", b"")] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let groups = scan(&dir, false);
        // The photo three times, the text twice; the same size with another content is no
        // duplicate, nor are empty files; the most space wasted first.
        assert_eq!(groups.len(), 2, "{groups:?}");
        assert_eq!((groups[0].size, groups[0].files.len(), groups[0].wasted()), (5000, 3, 10_000));
        assert_eq!((groups[1].size, groups[1].files.len()), (5, 2));
        assert_eq!(scan(&dir, true).len(), 1, "photos only");
        assert_eq!(shown(&dir, &dir.join("old").join("b.txt")), format!("b.txt  \u{00B7}  old"));
        assert_eq!(shown(&dir, &dir.join("a.txt")), "a.txt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_trash_keeps_where_each_came_from_and_no_test_empties_his() {
        let dir = folder("trash");
        let trash = dir.join("Trash");
        let (a, b) = (dir.join("a b.txt"), dir.join("old").join("a b.txt"));
        std::fs::write(&a, b"one").unwrap();
        std::fs::write(&b, b"one").unwrap();
        assert_eq!(freedesktop_trash(&[a.clone(), b.clone()], &trash), Ok(2));
        assert!(!a.exists() && !b.exists());
        assert!(trash.join("files").join("a b.txt").exists() && trash.join("files").join("a b.txt.2").exists(), "a second of the name gets a number");
        let info = std::fs::read_to_string(trash.join("info").join("a b.txt.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("a%20b.txt") && info.contains("DeletionDate="), "{info}");
        // From a test nothing reaches his real Recycle Bin.
        std::fs::write(&a, b"one").unwrap();
        assert!(to_trash(std::slice::from_ref(&a)).is_err() && a.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
