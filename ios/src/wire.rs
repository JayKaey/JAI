//! How the app's own pages reach the PC: through the app's own door (`door.rs`). It knows the way, has the
//! key, and where the PC is gone it goes to J.A.I. inside the app. `ask` is one question; a `Wire` stays open (a web socket), and words go
//! and come on it as they are said.

use crate::door::COOKIE;
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// What this device is ("iPhone"): the PC names it so in Sir's list of devices.
pub static DEVICE: OnceLock<&'static str> = OnceLock::new();

/// The moment it is for what moves (ms since the app began). The PC reads it with seven figures: counted since 1970 it would stand still
/// for two minutes at a time.
pub fn moment() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// How every request to the door begins.
fn begins(what: &str, host: &str, pass: &str) -> String {
    format!("{what} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {COOKIE}={pass}\r\nUser-Agent: J.A.I. ({})\r\n", DEVICE.get().unwrap_or(&"app"))
}

/// The door's place and its pass, out of its address ("http://127.0.0.1:1/?pass=x").
fn parts(address: &str) -> std::io::Result<(&str, &str)> {
    address.strip_prefix("http://").and_then(|a| a.split_once("/?pass=")).ok_or_else(|| std::io::Error::other("no such door"))
}

fn head(line: &mut TcpStream) -> std::io::Result<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut one = [0];
        line.read_exact(&mut one)?;
        head.push(one[0]);
        if head.len() > 16_384 {
            return Err(std::io::Error::other("an endless head"));
        }
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// One question through the door at `address`: the number of the answer, and the answer. `body`: its form, and itself.
pub fn ask(address: &str, method: &str, path: &str, body: Option<(&str, &[u8])>, within: Duration) -> Result<(u16, Vec<u8>), String> {
    let goes = || -> std::io::Result<(u16, Vec<u8>)> {
        let (host, pass) = parts(address)?;
        let mut line = TcpStream::connect(host)?;
        line.set_read_timeout(Some(within))?;
        let (form, what) = body.unwrap_or(("text/plain", b""));
        let mut all = format!("{}Content-Type: {form}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", begins(&format!("{method} {path}"), host, pass), what.len()).into_bytes();
        all.extend(what);
        line.write_all(&all)?;
        let head = head(&mut line)?;
        let status = head.split(' ').nth(1).and_then(|n| n.parse().ok()).ok_or_else(|| std::io::Error::other("no answer"))?;
        let long = head.lines().find_map(|l| l.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))).and_then(|(_, n)| n.trim().parse::<usize>().ok());
        let mut answer = Vec::new();
        match long {
            Some(long) if long <= LONG => {
                answer.resize(long, 0);
                line.read_exact(&mut answer)?;
            }
            _ => _ = line.take(LONG as u64).read_to_end(&mut answer)?,
        }
        Ok((status, answer))
    };
    goes().map_err(|_| "No connection to J.A.I.".to_string())
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Open,
    Words(Value),
    Bytes(Vec<u8>),
    /// It is over by itself, or there was no way. (One that was shut from here says nothing of it.)
    Shut,
}

#[derive(Default)]
pub struct Wire {
    line: Mutex<Option<TcpStream>>,
    ended: AtomicBool,
}

/// How often it says that it is still there: the PC gives up a line of which it hears nothing for half a minute.
const LIFE: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 9000 });

/// The longest one thing may be (a picture of a window of his).
const LONG: usize = 64 << 20;

impl Wire {
    /// `address`: the door's own ("http://127.0.0.1:1/?pass=x"); `path`: what is wanted behind it. `hears` gets what comes, on a thread of
    /// its own, and `Shut` at the end.
    pub fn opens(address: &str, path: &str, mut hears: impl FnMut(Heard) + Send + 'static) -> Arc<Self> {
        let this = Arc::new(Self::default());
        let (wire, address, path) = (Arc::clone(&this), address.to_string(), path.to_string());
        let _ = std::thread::Builder::new().name("wire".into()).stack_size(512 * 1024).spawn(move || {
            let _ = wire.runs(&address, &path, &mut hears);
            wire.cuts();
            if !wire.ended.load(Ordering::Acquire) {
                hears(Heard::Shut);
            }
        });
        this
    }

    fn runs(&self, address: &str, path: &str, hears: &mut impl FnMut(Heard)) -> std::io::Result<()> {
        let none = || std::io::Error::other("no such door");
        let (host, pass) = parts(address)?;
        let mut line = TcpStream::connect(host)?;
        line.set_nodelay(true)?;
        // (The PC opens such a line to its own page alone: the door puts that page's place for this one.)
        line.write_all(format!("{}Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: amFpLWluLWhpcy1hcHAhIQ==\r\n\r\n", begins(&format!("GET {path}"), host, pass)).as_bytes())?;
        if !head(&mut line)?.starts_with("HTTP/1.1 101") {
            return Err(none());
        }
        *self.line() = Some(line.try_clone()?);
        // (Shut before it stood.)
        if self.ended.load(Ordering::Acquire) {
            return Ok(());
        }
        hears(Heard::Open);
        let (mut all, mut told) = (Vec::new(), Instant::now());
        loop {
            line.set_read_timeout(Some(LIFE))?;
            loop {
                if told.elapsed() >= LIFE {
                    self.sends(1, b"{}");
                    told = Instant::now();
                }
                if !matches!(line.peek(&mut [0]), Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)) {
                    break;
                }
            }
            line.set_read_timeout(None)?;
            let mut two = [0; 2];
            line.read_exact(&mut two)?;
            let (last, kind) = (two[0] & 0x80 != 0, two[0] & 0x0f);
            let long = match two[1] & 0x7f {
                126 => {
                    let mut n = [0; 2];
                    line.read_exact(&mut n)?;
                    usize::from(u16::from_be_bytes(n))
                }
                127 => {
                    let mut n = [0; 8];
                    line.read_exact(&mut n)?;
                    u64::from_be_bytes(n) as usize
                }
                n => usize::from(n),
            };
            if all.len() + long > LONG {
                return Err(none());
            }
            let mut part = vec![0; long];
            line.read_exact(&mut part)?;
            match kind {
                8 => return Ok(()),
                9 => self.sends(10, &part),
                10 => {}
                kind => {
                    if kind != 0 {
                        all = vec![kind];
                    }
                    all.extend(part);
                    if last && !all.is_empty() {
                        let whole = std::mem::take(&mut all);
                        match whole[0] {
                            1 => hears(Heard::Words(serde_json::from_slice(&whole[1..]).unwrap_or_default())),
                            _ => hears(Heard::Bytes(whole[1..].to_vec())),
                        }
                    }
                }
            }
        }
    }

    fn line(&self) -> std::sync::MutexGuard<'_, Option<TcpStream>> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says that (false: the line does not stand).
    pub fn tells(&self, what: &Value) -> bool {
        let stands = self.line().is_some();
        self.sends(1, what.to_string().as_bytes());
        stands && self.line().is_some()
    }

    fn sends(&self, kind: u8, what: &[u8]) {
        let mut line = self.line();
        let Some(out) = line.as_mut() else { return };
        // (Whoever asks masks its words: by nothing, as they go no further than this app's own door.)
        let mut all = vec![0x80 | kind];
        match what.len() {
            n if n < 126 => all.push(0x80 | n as u8),
            n if n < 65_536 => {
                all.push(0x80 | 126);
                all.extend((n as u16).to_be_bytes());
            }
            n => {
                all.push(0x80 | 127);
                all.extend((n as u64).to_be_bytes());
            }
        }
        all.extend([0; 4]);
        all.extend(what);
        if out.write_all(&all).is_err() {
            *line = None;
        }
    }

    /// The end of it, from here: nothing of it is heard any more.
    pub fn shuts(&self) {
        self.ended.store(true, Ordering::Release);
        self.cuts();
    }

    fn cuts(&self) {
        if let Some(line) = self.line().take() {
            let _ = line.shutdown(Shutdown::Both);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;
    use std::sync::mpsc::channel;

    /// A question goes whole, and its answer comes whole, with its number; no door there is an answer too.
    #[test]
    fn a_question_is_answered() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/?pass=p4ss", door.local_addr().unwrap());
        let other = std::thread::spawn(move || {
            let mut all = Vec::new();
            for answer in ["HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nDone", "HTTP/1.1 404 Not Found\r\n\r\nnone"] {
                let (mut line, _) = door.accept().unwrap();
                let mut some = [0; 4096];
                let n = line.read(&mut some).unwrap();
                all.push(String::from_utf8_lossy(&some[..n]).to_string());
                line.write_all(answer.as_bytes()).unwrap();
            }
            all
        });
        let long = Duration::from_secs(5);
        assert_eq!(ask(&at, "POST", "/api/chat", Some(("application/json", b"{}")), long), Ok((200, b"Done".to_vec())));
        assert_eq!(ask(&at, "GET", "/api/x?y=1", None, long), Ok((404, b"none".to_vec())));
        let asked = other.join().unwrap();
        assert!(asked[0].starts_with("POST /api/chat HTTP/1.1\r\n") && asked[0].contains("Content-Length: 2\r\n") && asked[0].ends_with("\r\n\r\n{}"), "{}", asked[0]);
        assert!(asked[1].starts_with("GET /api/x?y=1 HTTP/1.1\r\n"));
        assert!(ask("http://127.0.0.1:1/?pass=x", "GET", "/", None, long).is_err());
    }

    /// Words go and come, also long ones and such that come in pieces; and both ends learn that it is over.
    /// A line over which nothing goes shows now and then that it is there; and one that was shut from here is not missed.
    #[test]
    fn a_quiet_line_says_that_it_is_there() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap();
        let other = std::thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            let _ = line.read(&mut [0; 4096]).unwrap();
            line.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
            let mut twice = [0; 16];
            line.read_exact(&mut twice).unwrap();
            (twice, line)
        });
        let (to, from) = channel();
        let wire = Wire::opens(&format!("http://{at}/?pass=x"), "/api/view", move |heard| _ = to.send(heard));
        assert_eq!(from.recv_timeout(Duration::from_secs(5)).unwrap(), Heard::Open);
        let (twice, _line) = other.join().unwrap();
        assert_eq!(&twice, b"\x81\x82\0\0\0\0{}\x81\x82\0\0\0\0{}");
        wire.shuts();
        assert!(from.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn words_go_and_come() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap();
        let other = std::thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            let mut head = vec![0; 4096];
            let n = line.read(&mut head).unwrap();
            let head = String::from_utf8_lossy(&head[..n]).to_string();
            line.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
            // {"state":1} in two pieces with a ping between them, then a long picture.
            line.write_all(b"\x01\x05{\"sta\x89\x02hi\x80\x06te\":1}").unwrap();
            line.write_all(&[0x82, 126, 1, 0]).unwrap();
            line.write_all(&[7; 256]).unwrap();
            let mut got = Vec::new();
            let mut some = [0; 4096];
            while !got.windows(3).any(|w| w == b"end") {
                let n = line.read(&mut some).unwrap();
                assert!(n > 0);
                got.extend(&some[..n]);
            }
            (head, got)
        });
        let (to, from) = channel();
        let wire = Wire::opens(&format!("http://{at}/?pass=p4ss"), "/api/touch?tv=1", move |heard| _ = to.send(heard));
        let next = || from.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), Heard::Open);
        assert_eq!(next(), Heard::Words(json!({ "state": 1 })));
        assert_eq!(next(), Heard::Bytes(vec![7; 256]));
        let long = "x".repeat(300);
        assert!(wire.tells(&json!({ "tv": long })) && wire.tells(&json!("end")));
        let (head, got) = other.join().unwrap();
        assert!(head.starts_with("GET /api/touch?tv=1 HTTP/1.1\r\n") && head.contains(&format!("\r\nOrigin: http://{at}\r\n")) && head.contains("=p4ss\r\n"), "{head}");
        // The answer to the ping, then the long words, masked by nothing.
        assert!(got.starts_with(b"\x8a\x82\0\0\0\0hi\x81\xfe\x01\x35\0\0\0\0{\"tv\":\"xxx"), "{:x?}", &got[..24]);
        assert_eq!(next(), Heard::Shut);
        assert!(!wire.tells(&json!(1)));
        // No door there: it says so.
        let (to, from) = channel();
        Wire::opens("http://127.0.0.1:1/?pass=x", "/api/touch", move |heard| _ = to.send(heard));
        assert_eq!(from.recv_timeout(Duration::from_secs(5)).unwrap(), Heard::Shut);
    }
}
