//! The app's front door: a small server on the phone itself, for the app's own page and nobody else. The page is there at
//! once, also without a line to the PC; whatever else it asks goes to J.A.I. on the PC over the line that stands ready, at
//! home straight to him and elsewhere through his worldwide address. The key of whoever logged in never reaches the page.

use crate::line::{self, Line, Places};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The same one every time: what the page keeps in its browser is kept by address.
const PORT: u16 = 18_743;
const COOKIE: &str = "jai-door";
const MOST_HEAD: usize = 32 * 1024;
/// What is the same for everybody and stays as it is until his next version: kept here.
const KEPT: [&str; 3] = ["/satellite/static/", "/satellite/manifest.webmanifest", "/api/themes"];

pub struct Ask {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    fields: Vec<(String, String)>,
    target: String,
    pub body: Vec<u8>,
    length: usize,
}

impl Ask {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    pub fn text(&self, name: &str) -> &str {
        self.query.get(name).map_or("", String::as_str)
    }
}

pub struct Answer {
    pub status: u16,
    pub form: &'static str,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn json(value: &serde_json::Value) -> Self {
        Self { status: 200, form: "application/json; charset=utf-8", body: value.to_string().into_bytes() }
    }
    fn plain(status: u16, why: &str) -> Self {
        Self { status, form: "application/json; charset=utf-8", body: serde_json::json!({ "error": why }).to_string().into_bytes() }
    }
}

/// What the app itself answers (`/app/…`), and what comes with it.
pub trait House: Send + Sync + 'static {
    fn ask(&self, ask: &Ask) -> Answer;
    /// What happens on the phone, told to the page that listens here until the line is gone.
    fn tell(&self, page: TcpStream);
    /// A page or a file of his that came with the app: its form and itself.
    fn brought(&self, path: &str) -> Option<(&'static str, Vec<u8>)>;
    /// Lines of its own in the head of what goes on to the PC.
    fn adds(&self) -> &'static str {
        ""
    }
    /// An answer in the PC's place.
    fn instead(&self, _path: &str) -> Option<Answer> {
        None
    }
}

pub struct Door {
    pub port: u16,
    pass: String,
    places: Arc<Places>,
    house: Arc<dyn House>,
    /// Where pages are kept (the system may empty it).
    kept: PathBuf,
    fresh: Mutex<Vec<String>>,
}

fn decoded(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|two| u8::from_str_radix(two, 16).ok())).flatten();
        out.push(hex.unwrap_or(if bytes[i] == b'+' { b' ' } else { bytes[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The head of a request and how much came after it. None: nobody asks anything that can be read.
fn read_head(from: &mut impl Read) -> Option<(Ask, Vec<u8>)> {
    let (mut all, mut piece) = (Vec::new(), [0; 4096]);
    let end = loop {
        if let Some(at) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let n = from.read(&mut piece).ok().filter(|n| *n > 0 && all.len() < MOST_HEAD)?;
        all.extend_from_slice(&piece[..n]);
    };
    let head = String::from_utf8_lossy(&all[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?.to_string());
    let fields: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query.split('&').filter_map(|pair| pair.split_once('=')).map(|(k, v)| (k.to_string(), decoded(v))).collect();
    let mut ask = Ask { method, path: path.to_string(), query, fields, target: target.clone(), body: Vec::new(), length: 0 };
    ask.length = ask.field("Content-Length").map_or(Some(0), |n| n.parse().ok())?;
    (target.starts_with('/') && ask.field("Transfer-Encoding").is_none()).then(|| (ask, all.split_off(end + 4)))
}

fn respond(mut to: &TcpStream, answer: &Answer, more: &str) {
    let why = match answer.status {
        200 => "OK",
        302 => "Found",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Service Unavailable",
    };
    let head = format!("HTTP/1.1 {} {why}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{more}Connection: close\r\n\r\n", answer.status, answer.form, answer.body.len());
    let _ = to.write_all(&[head.as_bytes(), &answer.body].concat());
}

impl Door {
    /// Opens it. `pass` is the app's alone: without it nothing is answered, whoever else on this phone asks.
    pub fn open(pass: String, places: Arc<Places>, house: Arc<dyn House>, kept: PathBuf) -> std::io::Result<Arc<Self>> {
        let door = TcpListener::bind(("127.0.0.1", PORT)).or_else(|_| TcpListener::bind("127.0.0.1:0"))?;
        let port = door.local_addr()?.port();
        let _ = std::fs::create_dir_all(&kept);
        let this = Arc::new(Self { port, pass, places, house, kept, fresh: Mutex::default() });
        this.answers(door)?;
        Ok(this)
    }

    fn answers(self: &Arc<Self>, door: TcpListener) -> std::io::Result<()> {
        let of = Arc::clone(self);
        std::thread::Builder::new().name("door".into()).spawn(move || {
            let mut faults = 0;
            for guest in door.incoming() {
                let Ok(guest) = guest else {
                    // (The system took the door away while the app slept: `again` opens another.)
                    faults += 1;
                    if faults > 20 {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                faults = 0;
                let of = Arc::clone(&of);
                let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || of.serve(guest));
            }
        })?;
        Ok(())
    }

    /// Whether it still answers.
    pub fn stands(&self) -> bool {
        let asks = || -> std::io::Result<bool> {
            let mut line = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(400))?;
            line.set_read_timeout(Some(Duration::from_millis(800)))?;
            line.write_all(b"GET / HTTP/1.1\r\n\r\n")?;
            Ok(line.read(&mut [0; 16])? > 0)
        };
        asks().unwrap_or(false)
    }

    /// Opens it once more where it stood.
    pub fn again(self: &Arc<Self>) {
        for _ in 0..10 {
            if let Ok(door) = TcpListener::bind(("127.0.0.1", self.port)) {
                let _ = self.answers(door);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Where the page opens.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/?pass={}", self.port, self.pass)
    }

    fn serve(&self, mut guest: TcpStream) {
        let _ = guest.set_read_timeout(Some(Duration::from_secs(30)));
        let _ = guest.set_nodelay(true);
        let Some((mut ask, mut rest)) = read_head(&mut guest) else { return };
        let here = format!("127.0.0.1:{}", self.port);
        // (Another site's page, or one that gave itself this address.)
        let strange = ask.field("Host") != Some(&here) || ask.field("Origin").is_some_and(|from| from != "null" && from != format!("http://{here}"));
        let knows = ask.text("pass") == self.pass || ask.field("Cookie").is_some_and(|all| all.split(';').any(|one| one.trim().strip_prefix(COOKIE).and_then(|v| v.strip_prefix('=')) == Some(&self.pass)));
        if strange || !knows {
            return respond(&guest, &Answer::plain(403, "This is the app's own."), "");
        }
        if ask.path == "/" {
            let on = format!("Set-Cookie: {COOKIE}={}; Path=/; HttpOnly; SameSite=Strict\r\nLocation: /satellite\r\n", self.pass);
            return respond(&guest, &Answer { status: 302, form: "text/plain", body: Vec::new() }, &on);
        }
        if ask.path == "/app/events" {
            return self.house.tell(guest);
        }
        if ask.path.starts_with("/app/") {
            if !takes_in(&mut guest, &mut rest, ask.length.min(40_000_000)) {
                return;
            }
            ask.body = rest;
            return respond(&guest, &self.house.ask(&ask), "");
        }
        if let Some(answer) = self.house.instead(&ask.path) {
            return respond(&guest, &answer, "");
        }
        let keeps = ask.method == "GET" && (ask.path == "/satellite" || KEPT.iter().any(|kept| ask.path.starts_with(kept)));
        if keeps {
            // (His core is kept under its whole address, with the version it is of.)
            let what = if ask.path.ends_with(".wasm") { &ask.target } else { &ask.path };
            if let Some(answer) = self.kept(what) {
                respond(&guest, &answer, line::RULES);
                drop(guest);
                // (What stands under its version never changes.)
                if !what.contains("?v=") {
                    self.refresh(what);
                }
                return;
            }
        }
        self.on_to_him(guest, &ask, rest);
    }

    fn file(&self, path: &str) -> PathBuf {
        self.kept.join(path.trim_start_matches('/').replace('/', "~"))
    }

    /// A page as it was last seen: the one his PC gave, else the one that came with the app.
    fn kept(&self, path: &str) -> Option<Answer> {
        let of = self.house.brought(path);
        let form = of.as_ref().map_or(if path == "/api/themes" { "application/json; charset=utf-8" } else { "application/octet-stream" }, |(form, _)| *form);
        let body = std::fs::read(self.file(path)).ok().filter(|b| !b.is_empty()).or(of.map(|(_, body)| body))?;
        if path != "/satellite" {
            return Some(Answer { status: 200, form, body });
        }
        // (His page does some things otherwise here: the phone itself hears, speaks and plays.)
        let page = String::from_utf8_lossy(&body).replacen("<script>", "<script>window.JAI_APP = 1;</script>\n<script>", 1);
        Some(Answer { status: 200, form: "text/html; charset=utf-8", body: page.into_bytes() })
    }

    /// Asks the PC for it anew, once a minute at most, for the next time.
    fn refresh(&self, path: &str) {
        {
            let mut fresh = self.fresh.lock().unwrap_or_else(|e| e.into_inner());
            if fresh.iter().any(|one| one == path) {
                return;
            }
            fresh.push(path.to_string());
        }
        if let Ok((200, body)) = self.places.ask("GET", path, None, Duration::from_secs(20)) {
            let file = self.file(path);
            // (The page of a J.A.I. from before this app knows nothing of it: the one that came with the app is the better one.)
            let fits = path != "/satellite" || { let page = String::from_utf8_lossy(&body); page.contains("window.JAI_APP") && self.has_core(&page) };
            if fits && !body.is_empty() && std::fs::read(&file).ok().as_deref() != Some(&body) {
                let new = file.with_extension("new");
                let _ = std::fs::write(&new, &body).and_then(|()| std::fs::rename(&new, &file));
            }
        }
        std::thread::sleep(Duration::from_secs(60));
        self.fresh.lock().unwrap_or_else(|e| e.into_inner()).retain(|one| one != path);
    }

    /// Whether his core is here as this page wants it, or comes now: the two fit together alone, and the PC may be gone later.
    fn has_core(&self, page: &str) -> bool {
        let Some(core) = page.find("/satellite/static/core.wasm?v=").map(|at| &page[at..]).and_then(|rest| rest.split('"').next()) else { return true };
        if self.house.brought(core).is_some() || self.file(core).exists() {
            return true;
        }
        matches!(self.places.ask("GET", core, None, Duration::from_secs(20)), Ok((200, body)) if std::fs::write(self.file(core), &body).is_ok())
    }

    /// What was kept is another version's.
    pub fn forget(&self) {
        let _ = std::fs::remove_dir_all(&self.kept);
        let _ = std::fs::create_dir_all(&self.kept);
    }

    /// Hands a request on to the PC and its answer back, both ways for as long as either speaks.
    fn on_to_him(&self, mut guest: TcpStream, ask: &Ask, mut rest: Vec<u8>) {
        // (An order is held here whole: where the PC is gone without a word, he inside the app gets it.)
        let order = ask.path == "/api/chat" && takes_in(&mut guest, &mut rest, ask.length.min(1_000_000));
        for last in [false, true] {
            let line: Line = match self.places.line() {
                Ok(line) => line,
                Err(why) => return respond(&guest, &Answer::plain(503, &why), ""),
            };
            let asks = self.places.asks(&line);
            let mut head = format!("{} {} HTTP/1.1\r\nHost: {}\r\n{}\r\n", ask.method, ask.target, line.host, line.pass);
            for (name, value) in &ask.fields {
                match name.to_ascii_lowercase().as_str() {
                    "host" | "cookie" | "referer" => {}
                    // (His page's own place, as it stands on the PC.)
                    "origin" => head += &format!("Origin: {}\r\n", line.origin()),
                    "connection" if !value.eq_ignore_ascii_case("upgrade") => {}
                    _ => head += &format!("{name}: {value}\r\n"),
                }
            }
            if matches!(ask.path.as_str(), "/api/chat" | "/api/voice") {
                head += self.house.adds();
            }
            head += if ask.field("Upgrade").is_some() { "\r\n" } else { "Connection: close\r\n\r\n" };
            let first = if ask.path == "/api/state" { Duration::from_secs(6) } else { Duration::from_secs(190) };
            let (places, inside, none) = (&self.places, line.inside(), line.tells());
            let hears = |head: &[u8]| {
                if none(head) {
                    places.nobody();
                    return None;
                }
                asks.begins();
                Some(places.keeps_key(head, inside))
            };
            match line.carry(Some(&guest), [head.as_bytes(), &rest].concat(), first, hears, |_| true) {
                Err(_) if order && !last && asks.hung() => continue,
                Err(why) => respond(&guest, &Answer::plain(503, &why), ""),
                Ok(()) => {}
            }
            break;
        }
        let _ = guest.shutdown(Shutdown::Both);
    }
}

/// Takes in what a page sends until so much is there: whether it came.
fn takes_in(guest: &mut TcpStream, rest: &mut Vec<u8>, long: usize) -> bool {
    while rest.len() < long {
        let mut piece = [0; 16 * 1024];
        match guest.read(&mut piece) {
            Ok(n) if n > 0 => rest.extend_from_slice(&piece[..n]),
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Keeper;
    use std::io::BufRead;

    #[derive(Default)]
    struct Drawer(Mutex<HashMap<String, String>>);
    impl Keeper for Arc<Drawer> {
        fn read(&self, what: &str) -> Option<String> {
            self.0.lock().unwrap().get(what).cloned()
        }
        fn keep(&self, what: &str, value: &str) {
            self.0.lock().unwrap().insert(what.into(), value.into());
        }
    }

    struct Empty;
    impl House for Empty {
        fn ask(&self, ask: &Ask) -> Answer {
            Answer::json(&serde_json::json!({ "path": ask.path, "long": ask.body.len() }))
        }
        fn tell(&self, _: TcpStream) {}
        fn brought(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
            crate::brought::file(path)
        }
    }

    /// A PC that answers one request a line, as his does, and writes down what it was asked.
    fn pc() -> (String, Arc<Mutex<Vec<String>>>) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, asked) = (format!("http://{}", door.local_addr().unwrap()), Arc::new(Mutex::new(Vec::new())));
        let noted = Arc::clone(&asked);
        std::thread::spawn(move || {
            for line in door.incoming() {
                let (mut line, noted) = (line.unwrap(), Arc::clone(&noted));
                std::thread::spawn(move || {
                    let mut from = std::io::BufReader::new(line.try_clone().unwrap());
                    let (mut head, mut length) = (String::new(), 0);
                    while !head.ends_with("\r\n\r\n") {
                        if from.read_line(&mut head).unwrap_or(0) == 0 {
                            return;
                        }
                    }
                    for row in head.lines() {
                        if let Some(n) = row.strip_prefix("Content-Length: ") {
                            length = n.parse().unwrap();
                        }
                    }
                    let mut body = vec![0; length];
                    from.read_exact(&mut body).unwrap();
                    noted.lock().unwrap().push(head.clone());
                    if head.contains("Upgrade: websocket") {
                        line.write_all(b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n").unwrap();
                        let mut said = [0; 5];
                        from.read_exact(&mut said).unwrap();
                        line.write_all(&[b"heard ", &said[..]].concat()).unwrap();
                        return;
                    }
                    let (more, answer) = if head.starts_with("POST /api/login") { ("Set-Cookie: __Host-jai=s3cret; Path=/; Secure\r\n", b"{\"ok\":true}".to_vec()) } else { ("", [&length.to_string().into_bytes()[..], &vec![b'x'; 900_000]].concat()) };
                    let _ = line.write_all(&[format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{more}Connection: close\r\n\r\n", answer.len()).as_bytes(), &answer].concat());
                });
            }
        });
        (at, asked)
    }

    fn asks(door: &Door, head: &str, body: &[u8]) -> (String, Vec<u8>) {
        let mut line = TcpStream::connect(("127.0.0.1", door.port)).unwrap();
        line.write_all(&[head.replace("HERE", &format!("127.0.0.1:{}", door.port)).as_bytes(), body].concat()).unwrap();
        let mut all = Vec::new();
        let _ = line.read_to_end(&mut all);
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").map_or(all.len(), |at| at + 4);
        let body = all.split_off(end);
        (String::from_utf8_lossy(&all).into_owned(), body)
    }

    fn opened(drawer: &Arc<Drawer>, name: &str) -> Arc<Door> {
        let kept = std::env::temp_dir().join(format!("jai-door-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&kept);
        Door::open("p4ss".into(), Places::new(Box::new(Arc::clone(drawer))), Arc::new(Empty), kept).unwrap()
    }

    const IN: &str = "Host: HERE\r\nCookie: jai-door=p4ss\r\n";

    #[test]
    fn nobody_else_on_the_phone_gets_in_and_the_page_is_there_without_a_pc() {
        let door = opened(&Arc::default(), "alone");
        assert!(asks(&door, "GET /satellite HTTP/1.1\r\nHost: HERE\r\n\r\n", b"").0.starts_with("HTTP/1.1 403"));
        assert!(asks(&door, "GET /satellite HTTP/1.1\r\nHost: evil.example\r\nCookie: jai-door=p4ss\r\n\r\n", b"").0.starts_with("HTTP/1.1 403"));
        assert!(asks(&door, &format!("POST /app/say HTTP/1.1\r\n{IN}Origin: https://evil.example\r\nContent-Length: 0\r\n\r\n"), b"").0.starts_with("HTTP/1.1 403"));
        assert!(asks(&door, "GET /?pass=wrong HTTP/1.1\r\nHost: HERE\r\n\r\n", b"").0.starts_with("HTTP/1.1 403"));
        let (head, _) = asks(&door, "GET /?pass=p4ss HTTP/1.1\r\nHost: HERE\r\n\r\n", b"");
        assert!(head.starts_with("HTTP/1.1 302") && head.contains("Set-Cookie: jai-door=p4ss; Path=/; HttpOnly; SameSite=Strict") && head.contains("Location: /satellite"), "{head}");
        let (head, page) = asks(&door, &format!("GET /satellite HTTP/1.1\r\n{IN}\r\n"), b"");
        let page = String::from_utf8(page).unwrap();
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Security-Policy"), "{head}");
        assert!(page.contains("window.JAI_APP = 1;") && !page.contains("__JAI_THEME__") && page.len() > 100_000);
        assert!(asks(&door, &format!("GET /satellite/static/core.wasm?v={} HTTP/1.1\r\n{IN}\r\n", env!("CARGO_PKG_VERSION")), b"").1.starts_with(b"\0asm"));
        let (head, why) = asks(&door, &format!("GET /api/state HTTP/1.1\r\n{IN}\r\n"), b"");
        assert!(head.starts_with("HTTP/1.1 503") && why.starts_with(b"{\"error\":"), "{head}");
        assert_eq!(asks(&door, &format!("POST /app/say HTTP/1.1\r\n{IN}Content-Length: 5\r\n\r\n"), b"hello").1, br#"{"long":5,"path":"/app/say"}"#);
    }

    /// The PC's page of a later version is shown the next time, with the core of that version and no other, also once the PC is gone.
    #[test]
    fn a_later_page_is_kept_with_its_own_core() {
        let his = TcpListener::bind("127.0.0.1:0").unwrap();
        let drawer = Arc::new(Drawer::default());
        drawer.0.lock().unwrap().extend([("home".to_string(), format!("http://{}", his.local_addr().unwrap())), ("key".to_string(), "s3cret".to_string())]);
        let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let is = Arc::clone(&gone);
        std::thread::spawn(move || {
            for line in his.incoming().flatten() {
                let is = Arc::clone(&is);
                std::thread::spawn(move || {
                    let (mut line, mut piece) = (line, [0; 4096]);
                    let n = line.read(&mut piece).unwrap_or(0);
                    let asked = String::from_utf8_lossy(&piece[..n]).into_owned();
                    let body = if asked.starts_with("GET /satellite/static/core.wasm?v=99.1 ") { "its own core" } else if asked.starts_with("GET /satellite ") { "<script>window.JAI_APP; JaiCore(\"/satellite/static/core.wasm?v=99.1\")</script>" } else { "another" };
                    if !is.load(std::sync::atomic::Ordering::Acquire) {
                        let _ = line.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
                    }
                });
            }
        });
        let door = opened(&drawer, "later");
        let get = |what: &str| asks(&door, &format!("GET {what} HTTP/1.1\r\n{IN}\r\n"), b"").1;
        assert!(get("/satellite").len() > 100_000, "the one that came with the app, at once");
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while get("/satellite").len() > 100_000 && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        gone.store(true, std::sync::atomic::Ordering::Release);
        assert!(get("/satellite").ends_with(b"core.wasm?v=99.1\")</script>"), "the PC's own, from now on");
        assert_eq!(get("/satellite/static/core.wasm?v=99.1"), b"its own core");
        assert!(get(concat!("/satellite/static/core.wasm?v=", env!("CARGO_PKG_VERSION"))).starts_with(b"\0asm"), "the app's page has the app's");
    }

    #[test]
    fn what_the_page_asks_goes_to_the_pc_with_the_key_it_never_sees() {
        let (drawer, (at, asked)) = (Arc::new(Drawer::default()), pc());
        drawer.0.lock().unwrap().insert("home".into(), at.clone());
        let door = opened(&drawer, "pc");
        let (head, body) = asks(&door, &format!("POST /api/login HTTP/1.1\r\n{IN}Origin: http://HERE\r\nContent-Length: 2\r\n\r\n"), b"{}");
        assert!(head.starts_with("HTTP/1.1 200") && !head.contains("s3cret") && body == b"{\"ok\":true}", "{head}");
        assert_eq!(drawer.0.lock().unwrap()["key"], "s3cret");
        // (Much at once, both ways.)
        let much = vec![7; 700_000];
        let (_, body) = asks(&door, &format!("POST /api/voice?afar=1 HTTP/1.1\r\n{IN}Referer: http://HERE/satellite\r\nContent-Length: 700000\r\n\r\n"), &much);
        assert!(body.starts_with(b"700000x") && body.len() == 900_006, "{}", body.len());
        let last = asked.lock().unwrap().last().cloned().unwrap();
        let host = at.trim_start_matches("http://");
        assert!(last.starts_with("POST /api/voice?afar=1 HTTP/1.1") && last.contains(&format!("Host: {host}\r\n")) && last.contains("Cookie: __Host-jai=s3cret\r\n") && !last.contains("p4ss") && !last.contains("Referer"), "{last}");
        assert!(asked.lock().unwrap()[0].contains(&format!("Origin: {at}\r\n")));
    }

    /// The PC answers nowhere: he answers from inside the app, and the PC again once it is there.
    #[test]
    fn without_the_pc_he_answers_from_inside_the_app() {
        let (drawer, (inner, asked), (pc_at, _)) = (Arc::new(Drawer::default()), pc(), pc());
        // (A port nobody listens at; one that was free a moment ago might be another test's by now.)
        drawer.0.lock().unwrap().extend([("home".to_string(), "http://127.0.0.1:1".to_string()), ("key".to_string(), "s3cret".to_string())]);
        let kept = std::env::temp_dir().join(format!("jai-door-inside-{}", std::process::id()));
        let places = Places::new(Box::new(Arc::clone(&drawer)));
        let starts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&starts);
        places.has_inside(crate::line::Inside { port: inner.rsplit(':').next().unwrap().parse().unwrap(), key: "inner".into(), start: Box::new(move || _ = counted.fetch_add(1, std::sync::atomic::Ordering::AcqRel)) });
        let door = Door::open("p4ss".into(), Arc::clone(&places), Arc::new(Empty), kept).unwrap();
        for _ in 0..2 {
            let (head, body) = asks(&door, &format!("POST /api/login HTTP/1.1\r\n{IN}Content-Length: 2\r\n\r\n"), b"{}");
            assert!(head.starts_with("HTTP/1.1 200") && body == b"{\"ok\":true}", "{head}");
        }
        assert!(places.is_inside() && starts.load(std::sync::atomic::Ordering::Acquire) == 1);
        let last = asked.lock().unwrap().last().cloned().unwrap();
        assert!(last.contains("X-JAI-Key: inner\r\n") && !last.contains("s3cret"), "{last}");
        assert_eq!(drawer.0.lock().unwrap()["key"], "s3cret", "his own keys inside are none of the PC's");
        // The PC is there again, somewhere else.
        places.told(Some((&pc_at, "")), None);
        places.moved();
        assert!(asks(&door, &format!("GET /api/state HTTP/1.1\r\n{IN}\r\n"), b"").1.starts_with(b"0x") && !places.is_inside());
    }

    /// The PC is gone without a word (asleep, without power) and the lines to it still stand: an order over one of them reaches him
    /// inside the app within seconds.
    #[test]
    fn an_order_to_a_pc_that_fell_silent_goes_to_him_inside_the_app() {
        let (drawer, (inner, asked)) = (Arc::new(Drawer::default()), pc());
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", silent.local_addr().unwrap());
        drawer.0.lock().unwrap().extend([("home".to_string(), address), ("key".to_string(), "s3cret".to_string())]);
        let places = Places::new(Box::new(Arc::clone(&drawer)));
        places.has_inside(crate::line::Inside { port: inner.rsplit(':').next().unwrap().parse().unwrap(), key: "inner".into(), start: Box::new(|| ()) });
        let kept = std::env::temp_dir().join(format!("jai-door-silent-{}", std::process::id()));
        let door = Door::open("p4ss".into(), Arc::clone(&places), Arc::new(Empty), kept).unwrap();
        // (Two lines stand ready, and another for the one the order takes; then nobody gets in any more, and the three say nothing.)
        places.awake(Duration::from_secs(40));
        let mut held: Vec<_> = (0..2).map(|_| silent.accept().unwrap()).collect();
        let from = std::time::Instant::now();
        let (head, body) = std::thread::scope(|all| {
            let order = all.spawn(|| asks(&door, &format!("POST /api/chat HTTP/1.1\r\n{IN}Content-Length: 4\r\n\r\n"), b"time"));
            held.push(silent.accept().unwrap());
            drop(silent);
            order.join().unwrap()
        });
        assert!(head.starts_with("HTTP/1.1 200") && body.starts_with(b"4x") && places.is_inside(), "{head}");
        assert!(from.elapsed() < Duration::from_secs(9), "{:?}", from.elapsed());
        assert!(asked.lock().unwrap().last().unwrap().contains("X-JAI-Key: inner\r\n"));
    }

    /// Before the worldwide address stands somebody else's door, which opens also while J.A.I. is closed: that is not him.
    #[test]
    fn a_door_in_the_world_behind_which_nobody_answers_is_not_him() {
        let (drawer, (inner, _), (pc_at, _)) = (Arc::new(Drawer::default()), pc(), pc());
        let empty = TcpListener::bind("127.0.0.1:0").unwrap();
        drawer.0.lock().unwrap().extend([("world".to_string(), format!("http://{}", empty.local_addr().unwrap())), ("key".to_string(), "s3cret".to_string())]);
        std::thread::spawn(move || {
            for line in empty.incoming().flatten() {
                std::thread::spawn(move || {
                    let (mut line, mut piece) = (line, [0; 4096]);
                    let _ = line.read(&mut piece);
                    let _ = line.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                });
            }
        });
        let places = Places::new(Box::new(Arc::clone(&drawer)));
        places.has_inside(crate::line::Inside { port: inner.rsplit(':').next().unwrap().parse().unwrap(), key: "inner".into(), start: Box::new(|| ()) });
        let kept = std::env::temp_dir().join(format!("jai-door-empty-{}", std::process::id()));
        let door = Door::open("p4ss".into(), Arc::clone(&places), Arc::new(Empty), kept).unwrap();
        for _ in 0..3 {
            let (head, body) = asks(&door, &format!("POST /api/chat HTTP/1.1\r\n{IN}Content-Length: 4\r\n\r\n"), b"time");
            assert!(head.starts_with("HTTP/1.1 200") && body.starts_with(b"4x") && places.is_inside(), "{head}");
            std::thread::sleep(Duration::from_millis(300));
        }
        // (He is there again, behind the same kind of door.)
        drawer.0.lock().unwrap().insert("world".into(), pc_at);
        places.told(None, None);
        places.moved();
        assert!(asks(&door, &format!("GET /api/state HTTP/1.1\r\n{IN}\r\n"), b"").1.starts_with(b"0x") && !places.is_inside());
    }

    #[test]
    fn a_line_that_stays_open_goes_both_ways() {
        let (drawer, (at, _)) = (Arc::new(Drawer::default()), pc());
        drawer.0.lock().unwrap().insert("home".into(), at);
        let door = opened(&drawer, "both");
        let mut line = TcpStream::connect(("127.0.0.1", door.port)).unwrap();
        line.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        line.write_all(format!("GET /api/view HTTP/1.1\r\n{}Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: x\r\n\r\n", IN.replace("HERE", &format!("127.0.0.1:{}", door.port))).as_bytes()).unwrap();
        let mut head = [0; 12];
        line.read_exact(&mut head).unwrap();
        assert_eq!(&head, b"HTTP/1.1 101");
        line.write_all(b"hello").unwrap();
        let mut all = Vec::new();
        let _ = line.read_to_end(&mut all);
        assert!(all.ends_with(b"heard hello"), "{}", String::from_utf8_lossy(&all));
    }
}
