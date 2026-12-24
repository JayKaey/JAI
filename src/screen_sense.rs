//! J.A.I. always sees the screen (Sir, 2026-12-06: "give JAI the ability to always see my screen
//! and always immediately know what is on it", after a video of an assistant that reads the page
//! one works on, marks what it talks about and suggests a better line). The window Sir works in
//! is read in the background whenever what it shows changes, so a question about it ("what do
//! you think of this hook?", "what does this error mean?") is answered at once from that read,
//! with no look of its own first; `screen_marks` shows where he looks and marks the lines his
//! answer is about.
//!
//! Light on purpose: the window in front is looked at only after Sir has touched the keyboard or
//! the mouse (else once a minute), as a grey thumbnail compared with the one read last, and the
//! OCR runs only when that window or what it shows has changed, on a thread of its own at the
//! lowest priority (tesseract on one core, busy a tenth of the time at most while Sir types). Only
//! the part that changed is read again. When somebody begins to speak he looks at once. A window
//! whose picture moves while its text stays
//! the same (a video, an animation) is read less and less often. Never while J.A.I. thinks or
//! speaks, over a game, a locked screen, his own windows, a private browser window or a password
//! manager, nor while Sir has been away for two minutes. "Stop watching my screen" switches it
//! off (`interface.screen_sense`).

use eframe::egui::{pos2, vec2, Rect};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How often the window in front may be looked at while Sir works in it.
const TICK: Duration = Duration::from_secs(3);
/// The longest wait between two looks (a window that changes by itself, a video).
const SLOWEST: Duration = Duration::from_secs(60);
/// Sir away this long: nothing is read.
const AWAY_SECS: u64 = 120;
/// What rides into a turn: at most this much of the window's text.
const CONTEXT_CHARS: usize = 1000;
/// A read older than this is no longer "on the screen now".
const FRESH: Duration = Duration::from_secs(120);
/// A look Sir asks for is answered from the read when the window was checked this recently.
const CHECKED: Duration = Duration::from_secs(6);
/// The grey thumbnail a window's picture is compared by, and how far one of its cells may move
/// before what the window shows counts as changed: a blinking caret moves one cell, a word typed
/// or a scroll more.
const THUMB: (u32, u32) = (64, 36);
const MOVED: u8 = 10;

/// A line of text on the screen and its box there (x, y, width, height in screen pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub rect: [i32; 4],
}

/// What he read last: the window (its title and place) and its lines, top to bottom.
#[derive(Clone, Debug)]
pub struct Seen {
    /// When the window last showed what was read (confirmed on every look).
    pub at: Instant,
    pub window: String,
    pub rect: [i32; 4],
    pub lines: Vec<Line>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
/// J.A.I. thinks or speaks: the processor is his answer's.
static BUSY: AtomicBool = AtomicBool::new(false);
/// The request of a turn that was given what is on the screen: its answer may mark lines there.
static ASKED: Mutex<Option<String>> = Mutex::new(None);
/// The background look's thread, and whether it is to look right now.
static WATCHER: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
static NOW: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// J.A.I.'s state as the HUD names it ("idle", "listening", "thinking", "speaking").
pub fn state(state: &str) {
    BUSY.store(matches!(state, "thinking" | "speaking"), Ordering::Relaxed);
}

/// Somebody begins to speak, perhaps about the screen: what it shows is looked at now.
pub fn look_now() {
    if let Some(watcher) = WATCHER.get() {
        NOW.store(true, Ordering::Relaxed);
        watcher.unpark();
    }
}

/// What he read last, while it is fresh.
pub fn latest() -> Option<Seen> {
    lock(&SEEN).clone().filter(|s| s.at.elapsed() < FRESH)
}

/// Words that point at what is on the screen ("this hook", "what does this error mean", "was
/// steht hier"). "That" and "it" point back into the conversation far more often: not these.
const POINTING: &[&str] = &[
    "screen", "bildschirm", "page", "seite", "document", "dokument", "doc", "text", "error", "errors", "fehler", "fehlermeldung", "code", "script", "skript", "hook", "email", "mail",
    "message", "nachricht", "article", "artikel", "paragraph", "absatz", "sentence", "satz", "line", "zeile", "headline", "überschrift", "essay", "post", "tweet", "comment", "kommentar", "this",
    "these", "here", "dies", "diese", "dieser", "dieses", "diesen", "hier",
];

/// Whether Sir's words point at the screen.
pub fn points_at_screen(words: &BTreeSet<String>) -> bool {
    POINTING.iter().any(|w| words.contains(*w))
}

/// The screen's text for a turn whose words point at it (`context::build`); "" when he has read
/// nothing fresh there. The model reads every token anew: a thousand characters at most.
pub fn context(request: &str, words: &BTreeSet<String>) -> String {
    if !points_at_screen(words) {
        return String::new();
    }
    let Some(seen) = latest() else { return String::new() };
    let text = text_of(&seen.lines, CONTEXT_CHARS);
    if text.is_empty() {
        return String::new();
    }
    *lock(&ASKED) = Some(request.to_string());
    // (Unlike the other notes, this one is his to quote: Sir asks about it.)
    format!(
        "On Sir's screen now, what his words are about (the window \"{}\", read {} s ago by OCR, a word may be misread; you may quote it):\n{text}\n",
        seen.window.chars().take(80).collect::<String>(),
        seen.at.elapsed().as_secs()
    )
}

/// A look Sir asked for ("what's on my screen?", the window in front) answered from the read
/// when the window still showed it a moment ago: at once, with the brackets round it.
pub fn now_seen(window_in_front: bool) -> Option<String> {
    let seen = lock(&SEEN).clone().filter(|s| window_in_front && s.at.elapsed() < CHECKED)?;
    let text = text_of(&seen.lines, 6000);
    if text.is_empty() {
        return None;
    }
    crate::screen_marks::looking(seen.rect);
    lock(&ASKED).get_or_insert_with(String::new);
    let label = format!("the window \"{}\"", seen.window.chars().take(70).collect::<String>());
    crate::screen_context::seen(&label, &text);
    Some(format!("Text visible on {label} (OCR):\n{text}"))
}

/// His answer to a turn that was given the screen: the lines it is about are marked there.
pub fn answered(answer: &str) {
    let Some(request) = lock(&ASKED).take() else { return };
    let Some(seen) = latest() else { return };
    let lines = about(&seen.lines, &request, answer);
    if !lines.is_empty() {
        crate::screen_marks::mark(seen.rect, lines.into_iter().map(|l| l.rect).collect());
    }
}

/// The lines' text, top to bottom, cut at a line's end before `max` characters; lines of
/// fewer than two letters (an icon read as a letter) are left out.
fn text_of(lines: &[Line], max: usize) -> String {
    let mut out = String::new();
    for line in lines.iter().filter(|l| l.text.chars().filter(|c| c.is_alphanumeric()).count() >= 2) {
        if out.len() + line.text.len() + 1 > max {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line.text);
    }
    out
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The lines (three at most) an answer is about: those it quotes (three words of a line in a
/// row, or all of a shorter one), else those holding the request's own words ("this hook" → the
/// line with "Hook").
fn about(lines: &[Line], request: &str, answer: &str) -> Vec<Line> {
    let said = words_of(answer);
    let quoted = |line: &[String]| {
        let run = line.len().min(3);
        run >= 2 && line.windows(run).any(|part| said.windows(run).any(|w| w == part))
    };
    let mut out: Vec<Line> = lines.iter().filter(|l| quoted(&words_of(&l.text))).take(3).cloned().collect();
    if out.is_empty() {
        const PLAIN: &[&str] = &[
            "what", "think", "about", "does", "mean", "with", "help", "make", "better", "improve", "your", "there", "would", "could", "should", "explain", "this", "these", "here", "screen",
            "dies", "diese", "dieser", "dieses", "diesen", "hier", "bildschirm", "sagt", "meinst", "hältst", "davon", "mach", "besser",
        ];
        let wanted: Vec<String> = words_of(request).into_iter().filter(|w| w.chars().count() >= 4 && !PLAIN.contains(&w.as_str())).collect();
        out = lines.iter().filter(|l| words_of(&l.text).iter().any(|w| wanted.contains(w))).take(2).cloned().collect();
    }
    out
}

/// Starts the background look (not in a test or a scripted session: Sir's screen is his).
pub fn start(config: crate::config::ConfigStore) {
    if crate::platform::hands_off() || crate::platform::in_test_session() {
        return;
    }
    let spawned = std::thread::Builder::new().name("jai-screen-sense".into()).spawn(move || {
        crate::platform::lower_thread_priority();
        let mut watch = Watch::default();
        let _ = WATCHER.set(std::thread::current());
        loop {
            std::thread::park_timeout(TICK);
            let now = NOW.swap(false, Ordering::Relaxed);
            if !config.read(|c| c.interface.screen_sense) {
                *lock(&SEEN) = None;
                continue;
            }
            if let Err(why) = watch.look(now) {
                tracing::debug!("[SCREEN] The background look failed: {why}");
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("[SCREEN] The background look did not start: {e}");
    }
}

/// The window in front, as the background look needs it.
struct Front {
    /// What tells it from another window (its handle or KWin's id).
    id: String,
    title: String,
    /// The program's id or name, for the private ones.
    app: String,
    /// x, y, width, height on the screen.
    rect: [i32; 4],
}

/// A password manager or a private browser window: never read.
fn private(front: &Front) -> bool {
    let (title, app) = (front.title.to_lowercase(), front.app.to_lowercase());
    ["keepass", "bitwarden", "1password", "lastpass", "proton pass", "seahorse", "kwalletmanager"].iter().any(|p| app.contains(p) || title.contains(p))
        || crate::read_later::private_window(&title)
}

#[derive(Default)]
struct Watch {
    /// The window read last, its thumbnail and its text.
    window: String,
    thumb: Vec<u8>,
    text: String,
    /// When it was last looked at, and the wait before the next look while Sir does nothing
    /// (it grows while the window stays the same).
    looked: Option<Instant>,
    idle_wait: Duration,
    /// When it was last read, and the wait before the next read of a picture that moves while
    /// its text stays the same (a video).
    read: Option<Instant>,
    read_wait: Duration,
    /// Some text was read this session (said once in the log).
    saw_text: bool,
}

impl Watch {
    /// (`now`: no wait but the one between two looks.)
    fn look(&mut self, now: bool) -> Result<(), String> {
        let idle = crate::platform::idle_seconds();
        if BUSY.load(Ordering::Relaxed) || idle.is_some_and(|s| s >= AWAY_SECS) || crate::vram_guard::game_now().is_some() || locked() {
            return Ok(());
        }
        let Some(front) = front() else { return Ok(()) };
        if private(&front) {
            *lock(&SEEN) = None;
            self.window.clear();
            return Ok(());
        }
        let same = front.id == self.window && !self.window.is_empty();
        let since = |at: Option<Instant>| at.map_or(Duration::MAX, |at| at.elapsed());
        // (Touched since the last look: what it shows may have changed.)
        let touched = idle.is_none_or(|s| Duration::from_secs(s) < since(self.looked).saturating_add(Duration::from_secs(1)));
        if same && since(self.looked) < if now { TICK / 4 } else if touched { TICK } else { self.idle_wait.max(TICK) } {
            return Ok(());
        }
        self.looked = Some(Instant::now());
        let picture = capture(&front)?;
        let thumb = picture.thumbnail();
        if same && !changed(&self.thumb, &thumb) {
            // Still what was read: on the screen now (where the window stands now, if it moved).
            if let Some(seen) = lock(&SEEN).as_mut() {
                let (dx, dy) = (front.rect[0] - seen.rect[0], front.rect[1] - seen.rect[1]);
                seen.lines.iter_mut().for_each(|l| (l.rect[0], l.rect[1]) = (l.rect[0] + dx, l.rect[1] + dy));
                (seen.at, seen.rect) = (Instant::now(), front.rect);
            }
            self.idle_wait = (self.idle_wait * 2).clamp(TICK, SLOWEST);
            return Ok(());
        }
        self.idle_wait = TICK;
        if same && !now && since(self.read) < self.read_wait {
            return Ok(());
        }
        let reading = Instant::now();
        let before = lock(&SEEN).clone().filter(|seen| same && seen.rect == front.rect);
        let parts = before.as_ref().and_then(|seen| parts(&self.thumb, &thumb, seen));
        let lines = match before.zip(parts) {
            Some((mut seen, parts)) => {
                for part in parts {
                    again(&mut seen.lines, part, picture.lines(&front, Some(part))?);
                }
                seen.lines
            }
            None => picture.lines(&front, None)?,
        };
        let text: String = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        // (A full window takes tesseract five seconds: while Sir types, the next read waits nine
        // times as long as this one took, so the OCR has at most a tenth of one core.)
        self.read_wait = if same && text == self.text { (self.read_wait * 2).clamp(TICK, SLOWEST) } else { (reading.elapsed() * 9).min(SLOWEST) };
        self.read = Some(Instant::now());
        // (The first text of a session in the log: proof the background look works.)
        if !lines.is_empty() && !std::mem::replace(&mut self.saw_text, true) {
            tracing::info!("[SCREEN] I see the window in front: {} lines read", lines.len());
        }
        tracing::debug!("[SCREEN] Read \"{}\": {} lines", front.title, lines.len());
        (self.window, self.thumb, self.text) = (front.id, thumb, text);
        *lock(&SEEN) = Some(Seen { at: Instant::now(), window: front.title, rect: front.rect, lines });
        Ok(())
    }
}

/// The parts of the window whose picture changed (x, y, width, height on the screen), each with
/// the lines it touches whole. None: so much of it that all is read again.
fn parts(before: &[u8], now: &[u8], seen: &Seen) -> Option<Vec<[i32; 4]>> {
    // (Windows reads a whole window in a moment.)
    if cfg!(windows) || before.len() != now.len() {
        return None;
    }
    let [x, y, w, h] = seen.rect.map(|v| v as f32);
    let (cols, rows) = THUMB;
    let cell = vec2(w / cols as f32, h / rows as f32);
    let window = Rect::from_min_size(pos2(x, y), vec2(w, h));
    let whole = |[x, y, w, h]: [i32; 4]| Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32));
    let mut parts: Vec<Rect> = Vec::new();
    for row in 0..rows {
        let moved = |col: &u32| before[(row * cols + col) as usize] != now[(row * cols + col) as usize];
        let (Some(from), Some(to)) = ((0..cols).find(moved), (0..cols).rev().find(moved)) else { continue };
        let of = Rect::from_min_max(window.min + vec2(from as f32, row as f32) * cell, window.min + vec2((to + 1) as f32, (row + 1) as f32) * cell).expand(16.);
        match parts.last_mut().filter(|part| part.intersects(of)) {
            Some(part) => *part = part.union(of),
            None => parts.push(of),
        }
    }
    // (A line cut in half is misread: each part takes those it touches whole, and so grows.)
    loop {
        let grown = parts.iter().map(|part| seen.lines.iter().map(|line| whole(line.rect).expand(8.)).filter(|line| line.intersects(*part)).fold(*part, |all, line| all.union(line)));
        let mut joined: Vec<Rect> = Vec::new();
        for part in grown {
            match joined.iter_mut().find(|other| other.intersects(part)) {
                Some(other) => *other = other.union(part),
                None => joined.push(part.intersect(window)),
            }
        }
        if joined == parts {
            break;
        }
        parts = joined;
    }
    let area: f32 = parts.iter().map(|part| part.area()).sum();
    (parts.len() <= 4 && area < 0.5 * window.area()).then(|| parts.iter().map(|part| [part.left(), part.top(), part.width(), part.height()].map(|v| v as i32)).collect())
}

/// Puts what stands in a part now in the place of the lines that stood there.
fn again(lines: &mut Vec<Line>, part: [i32; 4], read: Vec<Line>) {
    let [x, y, w, h] = part;
    let inside = |line: &Line| {
        let [lx, ly, lw, lh] = line.rect;
        (x..x + w).contains(&(lx + lw / 2)) && (y..y + h).contains(&(ly + lh / 2))
    };
    let at = lines.iter().position(inside).or_else(|| lines.iter().position(|line| line.rect[1] > y)).unwrap_or(lines.len());
    lines.retain(|line| !inside(line));
    let at = at.min(lines.len());
    lines.splice(at..at, read);
}

/// Whether two thumbnails differ in at least two cells by more than `MOVED`.
fn changed(before: &[u8], now: &[u8]) -> bool {
    before.len() != now.len() || before.iter().zip(now).filter(|(a, b)| a.abs_diff(**b) > MOVED).count() >= 2
}

/// A grey thumbnail of `THUMB` cells, each the mean of the pixels under it (`luma(x, y)`).
fn thumbnail(width: u32, height: u32, luma: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let (cols, rows) = THUMB;
    let mut out = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            let (x0, x1) = (c * width / cols, ((c + 1) * width / cols).max(c * width / cols + 1).min(width));
            let (y0, y1) = (r * height / rows, ((r + 1) * height / rows).max(r * height / rows + 1).min(height));
            // (Every other pixel each way: a quarter of the reads, the same mean for text.)
            let (mut sum, mut n) = (0u64, 0u64);
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    sum += u64::from(luma(x, y));
                    n += 1;
                }
            }
            out.push((sum / n.max(1)) as u8);
        }
    }
    out
}

fn grey(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

/// Lines read off a picture (boxes x0, y0, x1, y1 in its pixels, `scale` of them a screen pixel)
/// placed on the screen, where the picture's corner is.
fn placed([x, y, ..]: [i32; 4], read: Vec<(String, [f32; 4])>, scale: f32) -> Vec<Line> {
    let k = scale.max(0.01);
    read.into_iter()
        .map(|(text, b)| Line { text, rect: [x + (b[0] / k) as i32, y + (b[1] / k) as i32, ((b[2] - b[0]) / k).ceil() as i32, ((b[3] - b[1]) / k).ceil() as i32] })
        .collect()
}

// ------------------------------------------------------------------ Linux: KWin and tesseract ----

#[cfg(not(windows))]
pub(crate) fn locked() -> bool {
    crate::kde::screen_locked().unwrap_or(false)
}

#[cfg(not(windows))]
fn front() -> Option<Front> {
    let w = crate::plasma::active()?;
    if w.pid == std::process::id() || w.geometry[2] <= 40 || w.geometry[3] <= 40 {
        return None;
    }
    let app = if w.app_id.is_empty() { w.program() } else { w.app_id.clone() };
    Some(Front { id: w.uuid, title: w.title, app, rect: w.geometry })
}

#[cfg(not(windows))]
struct Picture(image::RgbaImage);

#[cfg(not(windows))]
fn capture(_front: &Front) -> Result<Picture, String> {
    crate::kde::screenshot(&crate::kde::Shot::ActiveWindow).map(Picture)
}

#[cfg(not(windows))]
impl Picture {
    fn thumbnail(&self) -> Vec<u8> {
        thumbnail(self.0.width(), self.0.height(), |x, y| {
            let p = self.0.get_pixel(x, y).0;
            grey(p[0], p[1], p[2])
        })
    }

    /// The lines of a part of the window (on the screen), or of all of it.
    fn lines(&self, front: &Front, part: Option<[i32; 4]>) -> Result<Vec<Line>, String> {
        // (KWin hands the frame with its decoration: the window's place on the screen.)
        let scale = self.0.width() as f32 / front.rect[2].max(1) as f32;
        let grey = image::imageops::grayscale(&self.0);
        let Some([x, y, w, h]) = part else { return Ok(placed(front.rect, crate::screen::tesseract_lines(&crate::screen::pgm(&grey))?, scale)) };
        let [left, top, w, h] = [x - front.rect[0], y - front.rect[1], w, h].map(|v| (v as f32 * scale) as u32);
        let grey = image::imageops::crop_imm(&grey, left, top, w, h).to_image();
        Ok(placed([x, y, 0, 0], crate::screen::tesseract_lines(&crate::screen::pgm(&grey))?, scale))
    }
}

// --------------------------------------------------------------------- Windows: GDI and its OCR ----

#[cfg(windows)]
pub(crate) fn locked() -> bool {
    false
}

#[cfg(windows)]
fn front() -> Option<Front> {
    // (The top window of the others: JAI's own are never it. Its title tells it apart.)
    let (title, rect) = crate::win32::top_app_window()?;
    let app = crate::win32::user_window().filter(|w| w.title == title).map(|w| w.process).unwrap_or_default();
    Some(Front { id: title.clone(), title, app, rect })
}

#[cfg(windows)]
struct Picture {
    bgra: Vec<u8>,
    width: u32,
    height: u32,
}

#[cfg(windows)]
fn capture(front: &Front) -> Result<Picture, String> {
    let [x, y, w, h] = front.rect;
    let side = crate::screen::native::side() as i64;
    let width = (w as i64).min(side).min(side * w as i64 / (h as i64).max(1)).max(2) as u32;
    let (bgra, width, height) = crate::instant_replay::screen_bgra([x, y, x + w, y + h], width).ok_or("the window could not be captured")?;
    Ok(Picture { bgra, width, height })
}

#[cfg(windows)]
impl Picture {
    fn thumbnail(&self) -> Vec<u8> {
        thumbnail(self.width, self.height, |x, y| {
            let i = ((y * self.width + x) * 4) as usize;
            grey(self.bgra[i + 2], self.bgra[i + 1], self.bgra[i])
        })
    }

    fn lines(&self, front: &Front, _part: Option<[i32; 4]>) -> Result<Vec<Line>, String> {
        let scale = self.width as f32 / front.rect[2].max(1) as f32;
        Ok(placed(front.rect, crate::screen::native::lines(&self.bgra, self.width, self.height)?, scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: i32) -> Line {
        Line { text: text.into(), rect: [100, y, 400, 20] }
    }

    fn words(text: &str) -> BTreeSet<String> {
        crate::ear::words(text).into_iter().collect()
    }

    /// The video's own case: the line his answer quotes is marked; else the line holding the
    /// request's word; nothing for an answer about something else.
    #[test]
    fn the_lines_an_answer_is_about_are_found() {
        let page = [line("File Edit View Insert", 10), line("Hook: nova is cool", 90), line("If u think nova is cool cta is guide", 130)];
        let quoted = about(&page, "what do you think of this hook", "The hook \"nova is cool\" is weak, Sir. Try: I built an AI assistant that can do more than answer questions.");
        assert_eq!(quoted.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Hook: nova is cool", "If u think nova is cool cta is guide"]);
        let by_word = about(&page, "how can I make this hook better", "Open with a surprising result, Sir, and keep the payoff for the end.");
        assert_eq!(by_word.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Hook: nova is cool"]);
        assert!(about(&page, "what is the weather", "Twelve degrees and cloudy, Sir.").is_empty());
    }

    /// Questions about the screen bring it along; others do not (every token costs the processor).
    #[test]
    fn only_words_about_the_screen_bring_it_along() {
        for said in ["what do you think of this hook", "what does this error mean", "was steht hier", "explain the code on my screen", "fix this sentence", "lies mir den Absatz vor"] {
            assert!(points_at_screen(&words(said)), "{said}");
        }
        for said in ["play some music", "what time is it", "tell me a joke", "what did you mean by that", "turn it up"] {
            assert!(!points_at_screen(&words(said)), "{said}");
        }
    }

    /// A caret blinking is no change; a word typed or a page scrolled is.
    #[test]
    fn the_thumbnail_tells_a_change_from_a_caret() {
        let page = |marks: &[(u32, u32, u32, u32)]| {
            thumbnail(640, 360, |x, y| if marks.iter().any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1) { 0 } else { 255 })
        };
        let blank = page(&[]);
        assert_eq!(blank.len(), (THUMB.0 * THUMB.1) as usize);
        assert!(!changed(&blank, &page(&[])));
        assert!(!changed(&blank, &page(&[(100, 50, 102, 60)])), "a caret");
        assert!(changed(&blank, &page(&[(100, 50, 140, 60)])), "a word");
        assert!(changed(&blank, &page(&[(0, 0, 640, 30), (0, 200, 640, 230)])), "a scroll");
        assert!(changed(&blank, &[]), "another size");
    }

    /// What rides into a turn: lines with letters, whole lines, under the cap; boxes on the screen.
    #[test]
    fn the_text_and_the_boxes_are_placed() {
        let lines = [line("\u{25C6}", 0), line("First line of the page", 20), line("Second line", 40)];
        assert_eq!(text_of(&lines, 100), "First line of the page\nSecond line");
        assert_eq!(text_of(&lines, 30), "First line of the page");
        let front = Front { id: "w".into(), title: "Doc".into(), app: "writer".into(), rect: [1000, 200, 800, 600] };
        let placed = placed(front.rect, vec![("Hook".into(), [80.0, 40.0, 280.0, 80.0])], 2.0);
        assert_eq!(placed[0].rect, [1040, 220, 100, 20], "a picture at twice the screen's pixels");
        for (title, app) in [("Vault — KeePassXC", "org.keepassxc.KeePassXC"), ("New Tab — Mozilla Firefox Private Browsing", "firefox"), ("Neuer Tab - Google Chrome (Inkognito)", "chrome")] {
            assert!(private(&Front { title: title.into(), app: app.into(), ..front_with("x") }), "{title}");
        }
        assert!(!private(&front_with("Hook script - Google Docs")));
    }

    /// A page in which one sentence changed: only its part is read again, and what is known of
    /// the page is what a look at all of it would say.
    #[cfg(not(windows))]
    #[test]
    fn a_part_that_changed_is_read_alone() {
        use eframe::egui::{Align2, Color32, FontId};
        const PAGE: [&str; 9] = [
            "The first bridge over the river was built of wood",
            "and burned down twice. After the second fire",
            "the town asked for a bridge of stone and paid",
            "for it with a toll on every cart that crossed.",
            "Ten years later the toll was still being paid",
            "although the bridge had long been finished.",
            "Nobody knew where the money went, and nobody",
            "dared to ask the man who kept the gate until",
            "the baker walked over it with an empty cart.",
        ];
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = crate::visual_ui_verifier::Stage::new(vec2(960., 540.));
        let mut picture = |page: &[&str]| {
            let frame = stage.frames(2, &mut |ctx: &eframe::egui::Context| {
                let p = ctx.layer_painter(eframe::egui::LayerId::background());
                p.rect_filled(ctx.screen_rect(), 0., Color32::WHITE);
                for (i, says) in page.iter().enumerate() {
                    p.text(pos2(60., 60. + 48. * i as f32), Align2::LEFT_CENTER, says, FontId::proportional(20.), Color32::from_gray(30));
                }
            });
            let raster = stage.raster(&frame);
            Picture(image::RgbaImage::from_fn(raster.width as u32, raster.height as u32, |x, y| {
                let [r, g, b] = raster.pixel(x as usize, y as usize);
                image::Rgba([r, g, b, 255])
            }))
        };
        let front = Front { rect: [200, 100, 960, 540], ..front_with("page") };
        let mut page = PAGE;
        let before = picture(&page);
        page[4] = "Then the toll was raised for no reason at all";
        let after = picture(&page);
        let Ok(lines) = before.lines(&front, None) else { return eprintln!("skipped: no tesseract") };
        assert_eq!(text_of(&lines, 1000), PAGE.join("\n"));
        let seen = Seen { at: Instant::now(), window: String::new(), rect: front.rect, lines };
        assert!(changed(&before.thumbnail(), &after.thumbnail()));
        assert_eq!(parts(&before.thumbnail(), &before.thumbnail(), &seen), Some(vec![]));
        let part = parts(&before.thumbnail(), &after.thumbnail(), &seen).expect("a part of it");
        let [[x, y, w, h]] = part[..] else { panic!("{part:?}") };
        // (The line at 252 of the window, 352 on the screen, whole; at most a neighbour on each side.)
        assert!(x <= 258 && x + w > 600 && (280..340).contains(&y) && (364..430).contains(&(y + h)), "{part:?}");
        let (mut known, clock) = (seen.lines.clone(), Instant::now());
        again(&mut known, part[0], after.lines(&front, Some(part[0])).unwrap());
        let (alone, clock) = (clock.elapsed(), Instant::now());
        let whole = after.lines(&front, None).unwrap();
        eprintln!("the part {} ms, the page {} ms", alone.as_millis(), clock.elapsed().as_millis());
        assert_eq!(text_of(&known, 1000), page.join("\n"));
        assert_eq!(known.len(), whole.len());
        for (a, b) in known.iter().zip(&whole) {
            assert!(a.rect.iter().zip(b.rect).all(|(a, b)| (a - b).abs() <= 3), "{a:?} {b:?}");
        }
        // Every line changed: every line is read again, at once or as one part.
        let all = parts(&before.thumbnail(), &picture(&["Another page"; 9]).thumbnail(), &seen);
        assert!(all.as_ref().is_none_or(|all| all.len() == 1 && all[0][1] <= 150 && all[0][1] + all[0][3] >= 554), "{all:?}");
    }

    fn front_with(title: &str) -> Front {
        Front { id: "w".into(), title: title.into(), app: "firefox".into(), rect: [0, 0, 800, 600] }
    }
}
