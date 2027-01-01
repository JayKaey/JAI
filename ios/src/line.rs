//! The line to J.A.I. on the PC: where he is (at home by his address there, elsewhere by his worldwide one), lines that
//! stand ready before anything is asked, and what goes over one. His PC answers one request a line, so a ready one saves
//! the greeting of two machines each time: two to four journeys of the signal.

use crate::net;
use rustls::pki_types::ServerName;
use rustls::ClientConnection;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How many lines stand ready, and for how long (his PC lets one go after ninety seconds).
const READY: usize = 2;
const FRESH: Duration = Duration::from_secs(50);
/// As much as waits on its way, one way.
const WAITS: usize = 256 * 1024;
const COOKIE: &str = "__Host-jai";
const NO_LINE: &str = "No connection to the PC.";

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the phone keeps what has to outlast the app: "key", "home", "print", "world".
pub trait Keeper: Send + Sync + 'static {
    fn read(&self, what: &str) -> Option<String>;
    fn keep(&self, what: &str, value: &str);
}

/// One way to him: "https://192.168.1.20:8443" with the print of his own certificate, or an address anybody can check.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    address: String,
    print: String,
}

impl Place {
    /// Its name and port, and whether it is spoken to in secret (only a test isn't).
    fn parts(&self) -> Option<(&str, u16, bool)> {
        let (secret, rest) = match self.address.strip_prefix("https://") {
            Some(rest) => (true, rest),
            None => (false, self.address.strip_prefix("http://")?),
        };
        let rest = rest.split('/').next()?;
        let port = || if secret { 443 } else { 80 };
        Some(match rest.rsplit_once(':') {
            Some((name, digits)) => (name, digits.parse().ok()?, secret),
            None => (rest, port(), secret),
        })
    }
}

/// A line that stands.
pub struct Line {
    sock: TcpStream,
    tls: Option<Box<ClientConnection>>,
    pub host: String,
    address: String,
    /// What shows him who asks: one line of the request's head.
    pub pass: String,
    /// Somebody else's door stands before him (the worldwide address): it opens also while he does not answer behind it.
    shared: bool,
}

/// The answer of such a door alone.
fn nobody(head: &[u8]) -> bool {
    let status = String::from_utf8_lossy(&head[..head.len().min(64)]).split(' ').nth(1).and_then(|n| n.parse::<u16>().ok());
    matches!(status, Some(502 | 504 | 520..=530))
}

impl Line {
    fn open(place: &Place, within: Duration) -> Result<Self, String> {
        let (name, port, secret) = place.parts().ok_or("That is no address.")?;
        let until = Instant::now() + within;
        let mut why = NO_LINE.to_string();
        for at in (name, port).to_socket_addrs().map_err(|e| e.to_string())? {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            let mut sock = match TcpStream::connect_timeout(&at, left) {
                Ok(sock) => sock,
                Err(e) => {
                    why = e.to_string();
                    continue;
                }
            };
            let _ = sock.set_nodelay(true);
            lasting(&sock, 9);
            let mut tls = None;
            if secret {
                let server = ServerName::try_from(name.to_string()).map_err(|e| e.to_string())?;
                let mut hello = ClientConnection::new(net::trust(&place.print)?, server).map_err(|e| e.to_string())?;
                let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(200));
                sock.set_read_timeout(Some(left)).and_then(|()| sock.set_write_timeout(Some(left))).map_err(|e| e.to_string())?;
                while hello.is_handshaking() {
                    hello.complete_io(&mut sock).map_err(|e| e.to_string())?;
                }
                tls = Some(Box::new(hello));
            }
            sock.set_nonblocking(true).map_err(|e| e.to_string())?;
            return Ok(Self { sock, tls, host: if matches!(port, 80 | 443) { name.to_string() } else { format!("{name}:{port}") }, address: place.address.clone(), pass: String::new(), shared: place.print.is_empty() });
        }
        Err(why)
    }

    pub fn inside(&self) -> bool {
        self.pass.starts_with("X-JAI-Key")
    }

    /// Whether an answer with this head, over this line, is none of his.
    pub fn tells(&self) -> impl Fn(&[u8]) -> bool {
        let shared = self.shared && !self.inside();
        move |head| shared && nobody(head)
    }

    /// Whether he himself answers there.
    fn is_him(self) -> bool {
        let (none, mut him) = (self.tells(), false);
        let ask = format!("GET /satellite/static/none HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", self.host);
        let _ = self.carry(None, ask.into_bytes(), Duration::from_secs(4), |head| {
            him = !none(head);
            None
        }, |_| false);
        him
    }

    pub fn origin(&self) -> &str {
        &self.address
    }

    /// Whether he still holds the other end.
    fn stands(&mut self) -> bool {
        let mut none = Vec::new();
        matches!(self.hear(&mut none), Ok(true)) && none.is_empty()
    }

    /// Takes in what has come: whether the line goes on.
    fn hear(&mut self, into: &mut Vec<u8>) -> std::io::Result<bool> {
        let mut piece = [0; 32 * 1024];
        let waits = |e: &std::io::Error| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted);
        let Some(tls) = self.tls.as_mut() else {
            return match self.sock.read(&mut piece) {
                Ok(n) => {
                    into.extend_from_slice(&piece[..n]);
                    Ok(n > 0)
                }
                Err(e) if waits(&e) => Ok(true),
                Err(e) => Err(e),
            };
        };
        let ended = match tls.read_tls(&mut self.sock) {
            Ok(n) => n == 0,
            Err(e) if waits(&e) => false,
            Err(e) => return Err(e),
        };
        tls.process_new_packets().map_err(std::io::Error::other)?;
        loop {
            match tls.reader().read(&mut piece) {
                Ok(0) => return Ok(false),
                Ok(n) => into.extend_from_slice(&piece[..n]),
                Err(e) if waits(&e) => return Ok(!ended),
                // (It ended without a word of farewell: what came is whole by its own length.)
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(e),
            }
        }
    }

    /// Sends as much as goes now.
    fn say(&mut self, from: &mut Vec<u8>) -> std::io::Result<()> {
        let waits = |e: &std::io::Error| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted);
        let Some(tls) = self.tls.as_mut() else {
            return match self.sock.write(from) {
                Ok(n) => {
                    from.drain(..n);
                    Ok(())
                }
                Err(e) if waits(&e) => Ok(()),
                Err(e) => Err(e),
            };
        };
        loop {
            if !from.is_empty() {
                let n = tls.writer().write(from)?;
                from.drain(..n);
            }
            if !tls.wants_write() {
                return Ok(());
            }
            match tls.write_tls(&mut self.sock) {
                Ok(_) => {}
                Err(e) if waits(&e) => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }

    /// Sends `up`, then hands on what either side says until one of them ends it. `first`: how long his first word may take.
    /// `head` sees the head of his answer and gives what is to be handed on instead. The answer goes to `guest`, or piece by
    /// piece to `each` (false: enough).
    pub fn carry(mut self, guest: Option<&TcpStream>, mut up: Vec<u8>, first: Duration, mut head: impl FnMut(&[u8]) -> Option<Vec<u8>>, mut each: impl FnMut(&[u8]) -> bool) -> Result<(), String> {
        let (mut down, mut seen, mut goes, began) = (Vec::new(), false, true, Instant::now());
        if let Some(guest) = guest {
            guest.set_nonblocking(true).map_err(|e| e.to_string())?;
        }
        self.say(&mut up).map_err(|e| e.to_string())?;
        loop {
            if !seen {
                if let Some(end) = down.windows(4).position(|w| w == b"\r\n\r\n") {
                    let rest = down.split_off(end + 4);
                    let Some(new) = head(&down) else { return Err(NO_LINE.into()) };
                    down = [new, rest].concat();
                    seen = true;
                } else if !goes || down.len() > WAITS {
                    return Err("The line broke.".into());
                } else if began.elapsed() > first {
                    return Err("The PC does not answer.".into());
                }
            }
            if seen && guest.is_none() && !down.is_empty() {
                if !each(&down) {
                    return Ok(());
                }
                down.clear();
            }
            if !goes && down.is_empty() {
                return Ok(());
            }
            let unsent = !up.is_empty() || self.tls.as_ref().is_some_and(|tls| tls.wants_write());
            let mut ends = [look(self.sock.as_raw_fd(), goes && down.len() < WAITS, goes && unsent), look(guest.map_or(-1, |g| g.as_raw_fd()), up.len() < WAITS, seen && !down.is_empty())];
            // (It wakes by itself only to give up.)
            let wakes = if seen { 10_000 } else { first.saturating_sub(began.elapsed()).as_millis().clamp(20, 10_000) as i32 };
            // SAFETY: two descriptors that live as long as this call, in an array of two.
            let woken = unsafe { libc::poll(ends.as_mut_ptr(), 2, wakes) };
            if woken < 0 && std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
                return Err("The line broke.".into());
            }
            // (Nothing comes: whether it is still wanted?)
            if woken == 0 && seen && guest.is_none() && !each(&[]) {
                return Ok(());
            }
            if ends[0].revents != 0 {
                let was = down.len();
                match self.hear(&mut down) {
                    Ok(on) => goes = goes && on,
                    Err(_) if seen => goes = false,
                    Err(e) => {
                        goes = false;
                        if down.len() == was && !seen {
                            return Err(e.to_string());
                        }
                    }
                }
                self.say(&mut up).map_err(|e| e.to_string())?;
            }
            let Some(mut guest) = guest.filter(|_| ends[1].revents != 0) else { continue };
            if ends[1].revents & libc::POLLOUT != 0 && seen {
                match guest.write(&down) {
                    Ok(n) => _ = down.drain(..n),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(_) => return Ok(()),
                }
            }
            if ends[1].revents & !libc::POLLOUT != 0 && up.len() < WAITS {
                let mut piece = [0; 32 * 1024];
                match guest.read(&mut piece) {
                    // (The page doesn't want it any more.)
                    Ok(0) => return Ok(()),
                    Ok(n) => {
                        up.extend_from_slice(&piece[..n]);
                        self.say(&mut up).map_err(|e| e.to_string())?;
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(_) => return Ok(()),
                }
            }
        }
    }
}

fn look(fd: i32, reads: bool, writes: bool) -> libc::pollfd {
    let events = if reads { libc::POLLIN } else { 0 } | if writes { libc::POLLOUT } else { 0 };
    // (A side nothing is wanted of is not looked at: its end would be told again and again.)
    libc::pollfd { fd: if events == 0 { -1 } else { fd }, events, revents: 0 }
}

/// A line whose other side is gone without a word, as on the way from the Wi-Fi into the street, is noticed some ten seconds
/// after `idle`. (Each look wakes the phone's radio.)
fn lasting(sock: &TcpStream, idle: i32) {
    #[cfg(target_vendor = "apple")]
    const IDLE: i32 = libc::TCP_KEEPALIVE;
    #[cfg(not(target_vendor = "apple"))]
    const IDLE: i32 = libc::TCP_KEEPIDLE;
    for (level, name, value) in [(libc::SOL_SOCKET, libc::SO_KEEPALIVE, 1), (libc::IPPROTO_TCP, IDLE, idle), (libc::IPPROTO_TCP, libc::TCP_KEEPINTVL, 3), (libc::IPPROTO_TCP, libc::TCP_KEEPCNT, 4)] {
        let value: i32 = value;
        // SAFETY: an open socket, and a whole number with its size.
        unsafe { libc::setsockopt(sock.as_raw_fd(), level, name, std::ptr::from_ref(&value).cast(), 4) };
    }
}

/// J.A.I. inside the app itself, for where there is no line to the PC.
pub struct Inside {
    pub port: u16,
    pub key: String,
    /// Starts him; asked for once.
    pub start: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Now {
    /// Since when the PC answers nowhere.
    away: Option<Instant>,
    /// How often the phone has been somewhere else: what a search from before finds says nothing any more.
    moves: u64,
    places: Vec<Place>,
    key: String,
    /// The one that answered last, and when.
    best: Option<(usize, Instant)>,
    /// Lines are kept ready until then.
    until: Option<Instant>,
}

pub struct Places {
    keeper: Box<dyn Keeper>,
    now: Mutex<Now>,
    ready: Mutex<Vec<(Instant, Line)>>,
    wanted: Condvar,
    inside: OnceLock<Inside>,
    started: AtomicBool,
    /// The line that waits for what the PC asks of the phone.
    waiting: Mutex<Option<TcpStream>>,
    /// The lines something is being asked over, each with its number and, until its answer begins, since when it waits; and the
    /// last number given.
    asked: Mutex<(u64, Vec<(u64, TcpStream, Option<Instant>)>)>,
}

/// A question on its way to the PC.
pub struct Asked<'a>(&'a Places, Option<u64>);

impl Asked<'_> {
    /// Its line was hung up: the PC was gone without a word (asleep, without power), and may not even have heard it.
    pub fn hung(&self) -> bool {
        self.1.is_some_and(|number| !lock(&self.0.asked).1.iter().any(|(n, ..)| *n == number))
    }

    /// Its answer comes now.
    pub fn begins(&self) {
        for (_, _, since) in lock(&self.0.asked).1.iter_mut().filter(|(n, ..)| Some(*n) == self.1) {
            *since = None;
        }
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        lock(&self.0.asked).1.retain(|(n, ..)| Some(*n) != self.1);
    }
}

impl Places {
    pub fn new(keeper: Box<dyn Keeper>) -> Arc<Self> {
        let this = Arc::new(Self { keeper, now: Mutex::default(), ready: Mutex::default(), wanted: Condvar::new(), inside: OnceLock::new(), started: AtomicBool::new(false), waiting: Mutex::default(), asked: Mutex::default() });
        this.read();
        let of = Arc::clone(&this);
        let _ = std::thread::Builder::new().name("lines".into()).stack_size(256 * 1024).spawn(move || of.keep_ready());
        this
    }

    fn read(&self) {
        let of = |what: &str| self.keeper.read(what).unwrap_or_default();
        let (print, home, world) = (of("print"), of("home"), of("world"));
        let mut places: Vec<Place> = home.split(' ').filter(|a| !a.is_empty()).map(|a| Place { address: a.to_string(), print: print.clone() }).collect();
        if !world.is_empty() {
            places.push(Place { address: world, print: String::new() });
        }
        let mut now = lock(&self.now);
        if now.places != places {
            (now.places, now.best) = (places, None);
        }
        now.key = of("key");
    }

    /// He is in the app too, from now on.
    pub fn has_inside(&self, inside: Inside) {
        let _ = self.inside.set(inside);
    }

    /// Whether he answers from inside the app now.
    pub fn is_inside(&self) -> bool {
        self.inside.get().is_some() && lock(&self.now).away.is_some()
    }

    /// A line to him inside the app, where Sir has logged in before: the first one waits until he has started.
    fn inner(&self) -> Option<Line> {
        let inside = self.inside.get().filter(|_| !self.key().is_empty())?;
        let place = Place { address: format!("http://127.0.0.1:{}", inside.port), print: String::new() };
        if !self.started.swap(true, Ordering::AcqRel) {
            (inside.start)();
        }
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            match Line::open(&place, Duration::from_millis(500)) {
                Ok(line) => return Some(Line { pass: format!("X-JAI-Key: {}", inside.key), ..line }),
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(80)),
                Err(_) => return None,
            }
        }
    }

    /// Tells him inside the app something while the PC answers, where he runs already.
    pub fn tells_inside(&self, path: &str) {
        if self.started.load(Ordering::Acquire) {
            if let Some(line) = self.inner() {
                let _ = self.whole(line, "POST", path, None, Duration::from_secs(40));
            }
        }
    }

    /// Whether he knows where his PC is.
    pub fn known(&self) -> bool {
        !lock(&self.now).places.is_empty()
    }

    pub fn key(&self) -> String {
        lock(&self.now).key.clone()
    }

    /// Where he is from now on: at home (addresses with a blank between them, and the print of his certificate), and in the
    /// world. What is not named stays.
    pub fn told(&self, home: Option<(&str, &str)>, world: Option<&str>) {
        if let Some((home, print)) = home {
            self.keeper.keep("home", home);
            self.keeper.keep("print", print);
        }
        if let Some(world) = world.filter(|w| w.is_empty() || w.starts_with("https://")) {
            self.keeper.keep("world", world.trim_end_matches('/'));
        }
        self.read();
    }

    /// The head of an answer without the key of whoever logged in: that is kept here. (`inside`: his answer from inside the
    /// app, whose keys are none of the PC's.)
    pub fn keeps_key(&self, head: &[u8], inside: bool) -> Vec<u8> {
        let text = String::from_utf8_lossy(head);
        let mut out = String::with_capacity(text.len());
        for row in text.split_inclusive("\r\n") {
            let key = row.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie")).and_then(|(_, v)| v.trim().strip_prefix(COOKIE)?.strip_prefix('=')?.split(';').next());
            match key {
                Some(_) if inside => {}
                Some(key) => {
                    self.keeper.keep("key", key);
                    lock(&self.now).key = key.to_string();
                }
                None => out += row,
            }
        }
        out.into_bytes()
    }

    /// Whoever was logged in is so no longer.
    pub fn logged_out(&self) {
        self.keeper.keep("key", "");
        lock(&self.now).key.clear();
    }

    /// The phone is somewhere else now: in another Wi-Fi, or in none.
    pub fn moved(&self) {
        {
            let mut now = lock(&self.now);
            (now.best, now.away) = (None, None);
            now.moves += 1;
        }
        lock(&self.ready).clear();
        self.orders_anew();
        self.wanted.notify_all();
    }

    /// For so long from now lines stand ready.
    pub fn awake(&self, long: Duration) {
        let mut now = lock(&self.now);
        let slept = now.until.is_none_or(|until| until < Instant::now());
        now.until = now.until.max(Some(Instant::now() + long));
        drop(now);
        if slept {
            self.wanted.notify_all();
        }
    }

    fn keep_ready(&self) {
        loop {
            let waits = |long: u64| lock(&self.asked).1.iter().any(|(_, _, since)| since.is_some_and(|since| since.elapsed() >= Duration::from_secs(long)));
            // (An answer that is long in coming: is he still there? What stood ready before says nothing of that.)
            let stuck = waits(2);
            let awake = stuck || lock(&self.now).until.is_some_and(|until| until > Instant::now());
            let missing = {
                let mut ready = lock(&self.ready);
                ready.retain(|(at, _)| at.elapsed() < if stuck { Duration::from_secs(2) } else { FRESH });
                awake && ready.len() < if stuck { 1 } else { READY }
            };
            if missing && self.known() {
                // (Where the PC answered nowhere, this finds it again.)
                let (moves, from) = (lock(&self.now).moves, Instant::now());
                let mut found = self.dial(Duration::from_secs(if waits(0) { 3 } else { 4 }));
                // (Nobody hung up, and yet he can't be reached: once more, where that was not two tries already, and what waits
                // for him there waits in vain.)
                if found.is_err() && waits(0) && from.elapsed() < Duration::from_secs(4) {
                    found = self.dial(Duration::from_secs(3));
                }
                self.is_away(found.is_err(), moves);
                let holds = lock(&self.now).moves == moves;
                if found.is_err() && holds {
                    self.hangs_up();
                }
                if let Ok(line) = found {
                    if holds {
                        lock(&self.ready).push((Instant::now(), line));
                    }
                    continue;
                }
            }
            let rests = if waits(0) { 2 } else if awake { 5 } else { 60 };
            let _ = self.wanted.wait_timeout(lock(&self.ready), Duration::from_secs(rests));
        }
    }

    /// A line to him: one that stands ready, else a new one; and where the PC answers nowhere, to him inside the app.
    pub fn line(&self) -> Result<Line, String> {
        self.awake(Duration::from_secs(40));
        self.any_line()
    }

    fn any_line(&self) -> Result<Line, String> {
        if self.is_inside() {
            if let Some(line) = self.inner() {
                return Ok(line);
            }
        }
        while let Some((at, mut line)) = { let one = lock(&self.ready).pop(); one } {
            if at.elapsed() < FRESH && line.stands() {
                self.wanted.notify_all();
                return Ok(Line { pass: self.pass(), ..line });
            }
        }
        // (He inside the app is the quicker one after a moment: the search for the PC goes on beside him.)
        let inside = self.inside.get().is_some() && !self.key().is_empty();
        let moves = lock(&self.now).moves;
        match self.dial(if inside { Duration::from_millis(1800) } else { Duration::from_secs(6) }) {
            Ok(line) => Ok(Line { pass: self.pass(), ..line }),
            Err(why) => {
                if inside {
                    self.is_away(true, moves);
                }
                self.inner().ok_or(why)
            }
        }
    }

    /// Something is asked over this line: for as long as what comes back is held, it is hung up where the PC is gone.
    pub fn asks(&self, line: &Line) -> Asked<'_> {
        let sock = (!line.inside()).then(|| line.sock.try_clone().ok()).flatten();
        let mut asked = lock(&self.asked);
        asked.0 += 1;
        let number = asked.0;
        let asks = Asked(self, sock.map(|sock| asked.1.push((number, sock, Some(Instant::now())))).map(|()| number));
        drop(asked);
        self.wanted.notify_all();
        asks
    }

    /// Whatever still waits for the PC waits in vain.
    fn hangs_up(&self) {
        for (_, sock, _) in lock(&self.asked).1.drain(..) {
            let _ = sock.shutdown(std::net::Shutdown::Both);
        }
    }

    /// The door in the world opened, and behind it nobody answered.
    pub fn nobody(&self) {
        {
            // (In one go: a search begun before this may still take that door for him, and is void now.)
            let mut now = lock(&self.now);
            (now.best, now.moves) = (None, now.moves + 1);
            now.away.get_or_insert_with(Instant::now);
        }
        lock(&self.ready).clear();
        self.orders_anew();
        self.hangs_up();
    }

    /// Whoever waits for orders asks anew, and maybe the other one.
    fn orders_anew(&self) {
        if let Some(waiting) = lock(&self.waiting).take() {
            let _ = waiting.shutdown(std::net::Shutdown::Both);
        }
    }

    /// What a search for the PC found, begun after so many `moves`.
    fn is_away(&self, away: bool, moves: u64) {
        {
            let mut now = lock(&self.now);
            if now.moves != moves || now.away.is_some() == away {
                return;
            }
            now.away = away.then(Instant::now);
        }
        self.orders_anew();
    }

    fn pass(&self) -> String {
        format!("Cookie: {COOKIE}={}", self.key())
    }

    /// To the PC, `within` so long.
    fn dial(&self, within: Duration) -> Result<Line, String> {
        let (places, best, doubt, moves) = {
            let now = lock(&self.now);
            (now.places.clone(), now.best, now.away.is_some(), now.moves)
        };
        if places.is_empty() {
            return Err("This app does not know your PC yet.".into());
        }
        // (He was reached there a moment ago. One who is home again is found there within the half minute.)
        if let Some((at, when)) = best.filter(|(_, when)| when.elapsed() < Duration::from_secs(30)) {
            if let Ok(line) = Line::open(&places[at], within.min(Duration::from_millis(2500))) {
                let _ = when;
                return Ok(line);
            }
            lock(&self.now).best = None;
        }
        // (All at once, and the first who answers; the one in the world a moment later, since home is nearer.)
        let (to, from) = std::sync::mpsc::channel();
        let count = places.len();
        for (at, place) in places.into_iter().enumerate() {
            let to = to.clone();
            let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
                std::thread::sleep(Duration::from_millis(if place.print.is_empty() && count > 1 { 220 } else { 0 }));
                let open = || Line::open(&place, Duration::from_secs(6));
                // (Was he gone, a door that opens is not enough.)
                let there = doubt && place.print.is_empty();
                let _ = to.send((at, open().and_then(|line| if !there { Ok(line) } else if line.is_him() { open() } else { Err(NO_LINE.into()) })));
            });
        }
        drop(to);
        let mut why = NO_LINE.to_string();
        let until = Instant::now() + within;
        while let Ok((at, line)) = from.recv_timeout(until.saturating_duration_since(Instant::now())) {
            match line {
                Ok(line) => {
                    let mut now = lock(&self.now);
                    if now.moves == moves {
                        now.best = Some((at, Instant::now()));
                    }
                    return Ok(line);
                }
                Err(e) => why = e,
            }
        }
        Err(if count > 1 { NO_LINE.into() } else { format!("{NO_LINE} ({why})") })
    }

    /// Asks him for something for the app itself: the number of his answer and what it holds.
    pub fn ask(&self, method: &str, path: &str, body: Option<(&str, &[u8])>, within: Duration) -> Result<(u16, Vec<u8>), String> {
        let line = self.line()?;
        let asks = self.asks(&line);
        match self.whole(line, method, path, body, within) {
            // (He inside the app gets it instead.)
            Err(_) if asks.hung() => self.whole(self.line()?, method, path, body, within),
            end => end,
        }
    }

    /// Where he is found in the world, and what shows him who asks: for what the phone itself carries on while the app sleeps.
    pub fn world(&self) -> Option<(String, String)> {
        let world = lock(&self.now).places.iter().find(|place| place.print.is_empty()).map(|place| place.address.trim_end_matches('/').to_string())?;
        (!self.key().is_empty()).then(|| (world, self.pass().trim_start_matches("Cookie: ").to_string()))
    }

    /// Asks the PC alone, and nobody in its place: the phone has woken the app for a moment only.
    pub fn ask_the_pc(&self, method: &str, path: &str, body: Option<(&str, &[u8])>, within: Duration) -> Result<(u16, Vec<u8>), String> {
        let line = self.dial(Duration::from_secs(8))?;
        self.whole(Line { pass: self.pass(), ..line }, method, path, body, within)
    }

    /// Asks for something that may be long in coming, and lets the phone rest meanwhile.
    pub fn waits(&self, path: &str, within: Duration) -> Result<(u16, Vec<u8>), String> {
        let line = self.any_line()?;
        lasting(&line.sock, 45);
        *lock(&self.waiting) = line.sock.try_clone().ok();
        let came = self.whole(line, "GET", path, None, within);
        lock(&self.waiting).take();
        came
    }

    fn whole(&self, line: Line, method: &str, path: &str, body: Option<(&str, &[u8])>, within: Duration) -> Result<(u16, Vec<u8>), String> {
        let (mut all, length) = (Vec::new(), std::cell::Cell::new(None::<usize>));
        let status = self.over(line, method, path, body, within, |piece| {
            all.extend_from_slice(piece);
            length.get().is_none_or(|length| all.len() < length)
        }, |head| length.set(head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))?.1.trim().parse().ok())))?;
        if length.get().is_some_and(|length| all.len() < length) { Err("The line broke.".into()) } else { Ok((status, all)) }
    }

    /// Whether the line that is taken now leads to him at home: what is large goes over no other.
    pub fn at_home(&self) -> bool {
        let now = lock(&self.now);
        now.away.is_none() && now.best.is_some_and(|(at, when)| when.elapsed() < Duration::from_secs(60) && !now.places[at].print.is_empty())
    }

    /// … and hears it piece by piece, for as long as `each` wants more. (An empty piece: nothing came for ten seconds.)
    pub fn stream(&self, method: &str, path: &str, body: Option<(&str, &[u8])>, first: Duration, each: impl FnMut(&[u8]) -> bool, heads: impl FnMut(&str)) -> Result<u16, String> {
        self.over(self.line()?, method, path, body, first, each, heads)
    }

    #[allow(clippy::too_many_arguments)]
    fn over(&self, line: Line, method: &str, path: &str, body: Option<(&str, &[u8])>, first: Duration, mut each: impl FnMut(&[u8]) -> bool, mut heads: impl FnMut(&str)) -> Result<u16, String> {
        let (form, body) = body.unwrap_or_default();
        let form = if form.is_empty() { String::new() } else { format!("Content-Type: {form}\r\n") };
        let head = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n{}\r\n{form}Content-Length: {}\r\nConnection: close\r\n\r\n", line.host, line.pass, body.len());
        let status = std::cell::Cell::new(0);
        let (inside, none) = (line.inside(), line.tells());
        line.carry(None, [head.as_bytes(), body].concat(), first, |head| {
            if none(head) {
                self.nobody();
                return None;
            }
            let head = String::from_utf8_lossy(&self.keeps_key(head, inside)).into_owned();
            status.set(head.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0));
            heads(&head);
            Some(Vec::new())
        }, |piece| each(piece))?;
        Ok(status.get())
    }
}
