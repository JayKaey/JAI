//! The telephone line: SIP over UDP with Sir's router as the registrar (a FRITZ!Box calls it an
//! IP phone), the sound over RTP, in HD (G.722) where the line carries it, else as G.711. Nothing of J.A.I. is
//! known here: `telephone` holds the talk.
//!
//! One task owns the socket. It is connected to the registrar, so a packet from anybody else
//! never arrives; it logs in, keeps the login alive and carries one call at a time. A login the
//! registrar refuses is not tried again: a router locks out who guesses.

use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

/// The line's sound: mono, 16,000 samples a second, in packets of 20 ms. (HD voice carries all of it, the old laws
/// half as many.)
pub const RATE: u32 = 16_000;
pub const FRAME: usize = 320;
/// How far a packet's time goes on, whatever it carries (the clock counts 8,000 a second, for HD voice too).
const CLOCK: u32 = 160;
const PORT: u16 = 5060;
/// How long a login is asked for (s); it is renewed at half of what is granted.
const EXPIRES: u64 = 300;
/// A firewall forgets a silent connection: something small goes out this often.
const PING: Duration = Duration::from_secs(25);
/// The first answer to a request is awaited this long, then it is sent again, each time twice as long.
const AGAIN: Duration = Duration::from_millis(500);
/// Without a single packet of sound for this long the other side is gone.
const DEAF: Duration = Duration::from_secs(45);
const ALLOW: &str = "Allow: INVITE, ACK, CANCEL, BYE, OPTIONS, NOTIFY, INFO, UPDATE\r\n";

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Account {
    /// "192.168.178.1", or with a port of its own "192.168.178.1:5070".
    pub host: String,
    pub user: String,
    pub password: String,
}

/// How the login stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    Trying,
    In,
    Refused,
    /// No answer, and why.
    Silent(String),
}

/// Why there is no call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoCall {
    Busy,
    NoAnswer,
    Declined,
    NoSuchNumber,
    /// The router does not let this phone call there.
    NotAllowed,
    /// Not logged in.
    OffLine,
    /// He is on the phone already.
    Engaged,
    Failed,
}

/// What comes down the line.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Sound(Vec<f32>),
    /// A key pressed over there: 0–9, * or #.
    Key(char),
}

/// What is still to be said into the call.
#[derive(Clone, Default)]
pub struct Voice(Arc<Mutex<VecDeque<f32>>>);

impl Voice {
    pub fn say(&self, pcm: &[f32], rate: u32) {
        lock(&self.0).extend(crate::dsp::resample(pcm, rate, RATE));
    }

    pub fn hush(&self) {
        lock(&self.0).clear();
    }

    /// How long he still speaks.
    pub fn left(&self) -> Duration {
        Duration::from_millis(lock(&self.0).len() as u64 * 1000 / RATE as u64)
    }
}

/// A call that is up. Dropped, it is hung up.
pub struct Call {
    id: u64,
    /// Who is called, or who calls.
    #[cfg(test)]
    pub number: String,
    pub heard: mpsc::UnboundedReceiver<Heard>,
    pub voice: Voice,
    over: watch::Receiver<bool>,
    orders: mpsc::UnboundedSender<Order>,
}

impl Call {
    pub fn is_over(&self) -> bool {
        *self.over.borrow()
    }

    /// Done once either side has hung up.
    pub fn over(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut over = self.over.clone();
        async move { ended(&mut over).await }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::HangUp(self.id));
    }
}

enum Order {
    Call { number: String, ring: Duration, reply: oneshot::Sender<Result<Call, NoCall>> },
    HangUp(u64),
}

type Answers = Arc<dyn Fn(&str) -> Option<Duration> + Send + Sync>;

/// The line, held open while a copy of this lives.
#[derive(Clone)]
pub struct Line {
    orders: mpsc::UnboundedSender<Order>,
    login: watch::Receiver<Login>,
}

impl Line {
    /// `answers`: after how long a call from this number is taken, if nobody of the house has
    /// taken it by then (None: never). The calls taken come out of the receiver.
    pub fn open(account: Account, answers: impl Fn(&str) -> Option<Duration> + Send + Sync + 'static) -> (Self, mpsc::UnboundedReceiver<Call>) {
        let (orders, waiting) = mpsc::unbounded_channel();
        let (told, login) = watch::channel(Login::Trying);
        let (calls, taken) = mpsc::unbounded_channel();
        tokio::spawn(keep(account, Arc::new(answers), orders.downgrade(), waiting, told, calls));
        (Self { orders, login }, taken)
    }

    pub fn login(&self) -> Login {
        self.login.borrow().clone()
    }

    /// The login's state once it is known, `limit` at most.
    #[cfg(test)]
    pub async fn settled(&self, limit: Duration) -> Login {
        let mut login = self.login.clone();
        let _ = tokio::time::timeout(limit, login.wait_for(|now| *now != Login::Trying)).await;
        self.login()
    }

    /// Calls `number` and lets it ring for `ring`. Dropped before somebody answers, it stops ringing.
    pub async fn call(&self, number: &str, ring: Duration) -> Result<Call, NoCall> {
        let (reply, answer) = oneshot::channel();
        let number = dialled(number).ok_or(NoCall::NoSuchNumber)?;
        self.orders.send(Order::Call { number, ring, reply }).map_err(|_| NoCall::OffLine)?;
        answer.await.unwrap_or(Err(NoCall::Failed))
    }
}

/// A number as it is dialled: digits, and the router's own codes ("**620"). None: not one.
pub fn dialled(number: &str) -> Option<String> {
    let number = number.trim();
    let keys: String = number.chars().filter(|c| c.is_ascii_digit() || *c == '*').collect();
    let odd = number.chars().any(|c| !(c.is_ascii_digit() || " */-().+".contains(c)));
    let keys = if number.starts_with('+') { format!("00{keys}") } else { keys };
    (!odd && (2..=20).contains(&keys.len()) && keys.chars().any(|c| c.is_ascii_digit())).then_some(keys)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Until the call is over.
async fn ended(over: &mut watch::Receiver<bool>) {
    let _ = over.wait_for(|over| *over).await;
}

fn fresh() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
}

// ---------------------------------------------------------------------------- messages ----

/// A call that rings here and that nobody has taken yet.
struct Ringing {
    msg: Msg,
    tag: String,
    since: Instant,
    /// When it is taken here.
    take: Option<Instant>,
}

struct Msg {
    first: String,
    heads: Vec<(String, String)>,
    body: String,
}

impl Msg {
    fn read(data: &[u8]) -> Option<Self> {
        let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
        let (head, body) = text.split_once("\n\n").unwrap_or((&text, ""));
        let mut lines = head.lines();
        let first = lines.next()?.trim().to_string();
        let mut heads: Vec<(String, String)> = Vec::new();
        for line in lines {
            if let Some((_, value)) = heads.last_mut().filter(|_| line.starts_with([' ', '\t'])) {
                value.push(' ');
                value.push_str(line.trim());
            } else if let Some((name, value)) = line.split_once(':') {
                let name = match name.trim() {
                    "v" => "Via",
                    "f" => "From",
                    "t" => "To",
                    "i" => "Call-ID",
                    "m" => "Contact",
                    name => name,
                };
                heads.push((name.to_string(), value.trim().to_string()));
            }
        }
        (first.starts_with("SIP/2.0 ") || first.ends_with(" SIP/2.0")).then(|| Self { first, heads, body: body.to_string() })
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.heads.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn get(&self, name: &str) -> &str {
        self.heads.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or("", |(_, v)| v)
    }

    /// The code of an answer; None: a request.
    fn status(&self) -> Option<u16> {
        self.first.strip_prefix("SIP/2.0 ")?.get(..3)?.parse().ok()
    }

    fn method(&self) -> &str {
        self.first.split(' ').next().unwrap_or("")
    }

    fn routes(&self) -> Vec<String> {
        self.all("Record-Route").flat_map(|r| r.split(',')).map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect()
    }
}

/// A parameter of a header: `tag` of "<sip:x@y>;tag=1".
fn param<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let after = value.rsplit_once('>').map_or(value, |(_, rest)| rest);
    after.split([';', ',']).filter_map(|p| p.trim().split_once('=')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().trim_matches('"'))
}

/// The address in a header: "sip:x@y" of "\"Max\" <sip:x@y>;tag=1".
fn uri(value: &str) -> &str {
    match value.split_once('<') {
        Some((_, rest)) => rest.split('>').next().unwrap_or(""),
        None => value.split(';').next().unwrap_or("").trim(),
    }
}

/// Who calls, by number.
fn caller(msg: &Msg) -> String {
    let from = Some(msg.get("P-Asserted-Identity")).filter(|v| !v.is_empty()).unwrap_or_else(|| msg.get("From"));
    let user = uri(from).trim_start_matches("sip:").trim_start_matches("tel:");
    user.split(['@', ';']).next().unwrap_or("").replace("%2B", "+").replace("%2A", "*")
}

/// The answer to a router's "who are you?": the header's line. None: it asks in a way unknown here.
fn credentials(msg: &Msg, account: &Account, method: &str, uri: &str) -> Option<String> {
    let (ask, name) = if msg.status() == Some(407) { ("Proxy-Authenticate", "Proxy-Authorization") } else { ("WWW-Authenticate", "Authorization") };
    let found = msg.all(ask).find_map(|challenge| {
        let mut challenge = digest_auth::parse(challenge).ok()?;
        let who = digest_auth::AuthContext::new_with_method(account.user.as_str(), account.password.as_str(), uri, None::<&[u8]>, digest_auth::HttpMethod::from(method));
        Some(format!("{name}: {}\r\n", challenge.respond(&who).ok()?))
    });
    found
}

// ------------------------------------------------------------------------------- sound ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Law {
    /// HD voice (`g722`).
    Wide,
    A,
    Mu,
}

impl Law {
    fn kind(self) -> u8 {
        match self {
            Law::Wide => 9,
            Law::A => 8,
            Law::Mu => 0,
        }
    }

    fn name(kind: u8) -> &'static str {
        match kind {
            9 => "G722",
            8 => "PCMA",
            _ => "PCMU",
        }
    }

    fn pack(self, sample: f32) -> u8 {
        let sample = (sample.clamp(-1.0, 1.0) * 32_767.0) as i32;
        // (The segment is the number of bits above the lowest ones.)
        let bits = |level: i32| 32 - (level as u32).leading_zeros() as i32;
        match self {
            Law::A => {
                let wide = sample >> 3;
                let (mask, level) = if wide >= 0 { (0xD5, wide) } else { (0x55, -wide - 1) };
                let segment = bits(level >> 5).min(7);
                ((segment << 4 | level >> segment.max(1) & 0xF) as u8) ^ mask
            }
            _ => {
                let (mask, level) = if sample >= 0 { (0xFF, sample >> 2) } else { (0x7F, -(sample >> 2)) };
                let level = level.min(8_159) + 33;
                let segment = bits(level >> 6).min(7);
                ((segment << 4 | level >> (segment + 1) & 0xF) as u8) ^ mask
            }
        }
    }

    fn unpack(self, byte: u8) -> f32 {
        let wide = match self {
            Law::A => {
                let v = (byte ^ 0x55) as i32;
                let (segment, step) = ((v & 0x70) >> 4, (v & 0xF) << 4);
                let level = if segment == 0 { step + 8 } else { (step + 0x108) << (segment - 1) };
                if v & 0x80 != 0 { level } else { -level }
            }
            _ => {
                let v = !byte as i32 & 0xFF;
                let level = ((((v & 0xF) << 3) + 0x84) << ((v & 0x70) >> 4)) - 0x84;
                if v & 0x80 != 0 { -level } else { level }
            }
        };
        wide as f32 / 32_768.0
    }
}

/// His sound into packets.
struct Packer {
    law: Law,
    wide: crate::g722::Encoder,
    down: crate::dsp::StreamResampler,
}

impl Packer {
    fn new(law: Law) -> Self {
        Self { law, wide: crate::g722::Encoder::new(), down: crate::dsp::StreamResampler::new(RATE, RATE / 2) }
    }

    fn pack(&mut self, pcm: &[f32]) -> Vec<u8> {
        if self.law == Law::Wide {
            return self.wide.pack(pcm);
        }
        let mut low = Vec::with_capacity(pcm.len() / 2 + 1);
        self.down.process(pcm, &mut low);
        low.into_iter().map(|s| self.law.pack(s)).collect()
    }
}

/// Packets into the sound he hears.
struct Unpacker {
    law: Law,
    wide: crate::g722::Decoder,
    last: f32,
}

impl Unpacker {
    fn new(law: Law) -> Self {
        Self { law, wide: crate::g722::Decoder::new(), last: 0.0 }
    }

    fn unpack(&mut self, held: &[u8]) -> Vec<f32> {
        if self.law == Law::Wide {
            return self.wide.unpack(held);
        }
        held.iter()
            .flat_map(|b| {
                let (before, now) = (self.last, self.law.unpack(*b));
                self.last = now;
                [(before + now) / 2.0, now]
            })
            .collect()
    }
}

/// Where the other side wants its sound, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Far {
    to: SocketAddr,
    law: Law,
    /// The kind of packet its pressed keys come in.
    keys: Option<u8>,
}

fn far(sdp: &str) -> Option<Far> {
    let (mut address, mut port, mut kinds, mut keys, mut audio, mut media) = (None::<IpAddr>, 0u16, Vec::<u8>::new(), None, false, false);
    for (kind, value) in sdp.lines().filter_map(|line| line.trim().split_once('=')) {
        match kind {
            "m" => {
                (audio, media) = (port == 0 && value.starts_with("audio "), true);
                if audio {
                    let mut words = value.split_whitespace().skip(1);
                    port = words.next()?.split('/').next()?.parse().ok()?;
                    kinds = words.skip(1).filter_map(|k| k.parse().ok()).collect();
                }
            }
            "c" if audio || !media => address = value.split_whitespace().nth(2).and_then(|a| a.split('/').next()?.parse().ok()),
            "a" if audio && value.starts_with("rtpmap:") && value.contains("telephone-event/8000") => keys = value[7..].split_whitespace().next().and_then(|k| k.parse().ok()),
            _ => {}
        }
    }
    // (HD voice wherever it is offered, else what they name first.)
    let law = if kinds.contains(&9) { Law::Wide } else { kinds.iter().find_map(|k| [Law::A, Law::Mu].into_iter().find(|law| law.kind() == *k))? };
    Some(Far { to: SocketAddr::new(address?, port), law, keys }).filter(|_| port != 0)
}

/// What he can take, for the other side: HD voice, else either law, or the one that is settled.
fn sdp(here: SocketAddr, session: u64, settled: Option<Far>) -> String {
    let ip = here.ip();
    let kinds = settled.map_or(vec![9, 8, 0], |far| vec![far.law.kind()]);
    let keys = settled.map_or(Some(101), |far| far.keys);
    let list: String = kinds.iter().chain(keys.iter()).map(|k| format!(" {k}")).collect();
    let maps: String = kinds.iter().map(|k| format!("a=rtpmap:{k} {}/8000\r\n", Law::name(*k))).collect();
    let keys: String = keys.map(|k| format!("a=rtpmap:{k} telephone-event/8000\r\na=fmtp:{k} 0-15\r\n")).unwrap_or_default();
    let kind = if ip.is_ipv6() { "IP6" } else { "IP4" };
    format!("v=0\r\no=jai {session} 1 IN {kind} {ip}\r\ns=J.A.I.\r\nc=IN {kind} {ip}\r\nt=0 0\r\nm=audio {} RTP/AVP{list}\r\n{maps}{keys}a=ptime:20\r\na=sendrecv\r\n", here.port())
}

/// One packet of sound as it came in: its kind, its number, its time and what it holds.
fn packet(data: &[u8]) -> Option<(u8, u16, u32, &[u8])> {
    if data.len() < 12 || data[0] >> 6 != 2 {
        return None;
    }
    let mut from = 12 + 4 * (data[0] & 0xF) as usize;
    if data[0] & 0x10 != 0 {
        from += 4 + 4 * u16::from_be_bytes([*data.get(from + 2)?, *data.get(from + 3)?]) as usize;
    }
    let padding = if data[0] & 0x20 != 0 { *data.last()? as usize } else { 0 };
    let held = data.get(from..data.len().checked_sub(padding)?)?;
    Some((data[1] & 0x7F, u16::from_be_bytes([data[2], data[3]]), u32::from_be_bytes([data[4], data[5], data[6], data[7]]), held))
}

/// The sound of one call, both ways, until it is over.
async fn sound(socket: UdpSocket, far: Arc<Mutex<Far>>, voice: Voice, heard: mpsc::UnboundedSender<Heard>, mut over: watch::Receiver<bool>, hang_up: impl Fn()) {
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    let source = uuid::Uuid::new_v4().as_u128();
    let (mut number, mut time, source) = (source as u16, (source >> 16) as u32, (source >> 48) as u32);
    let (mut expected, mut key, mut last) = (None::<u16>, None::<u32>, Instant::now());
    let mut buf = [0u8; 2048];
    let settled = lock(&far).law;
    let (mut out, mut into) = (Packer::new(settled), Unpacker::new(settled));
    loop {
        tokio::select! {
            _ = ended(&mut over) => return,
            _ = tick.tick() => {
                let Far { to, law, .. } = *lock(&far);
                if out.law != law {
                    out = Packer::new(law);
                }
                let mut data = vec![0x80, law.kind()];
                data.extend(number.to_be_bytes());
                data.extend(time.to_be_bytes());
                data.extend(source.to_be_bytes());
                let said: Vec<f32> = {
                    let mut said = lock(&voice.0);
                    (0..FRAME).map(|_| said.pop_front().unwrap_or(0.0)).collect()
                };
                data.extend(out.pack(&said));
                (number, time) = (number.wrapping_add(1), time.wrapping_add(CLOCK));
                let _ = socket.send_to(&data, to).await;
                if last.elapsed() > DEAF {
                    return hang_up();
                }
            }
            got = socket.recv_from(&mut buf) => {
                let Far { to, law, keys } = *lock(&far);
                let Some((size, _)) = got.ok().filter(|(_, from)| from.ip() == to.ip()) else { continue };
                let Some((kind, at, stamp, held)) = packet(&buf[..size]) else { continue };
                last = Instant::now();
                if Some(kind) == keys {
                    // (One press comes in many packets of the same time.)
                    if let Some(pressed) = held.first().and_then(|k| b"0123456789*#".get(*k as usize)).filter(|_| key.replace(stamp) != Some(stamp)) {
                        let _ = heard.send(Heard::Key(*pressed as char));
                    }
                } else if kind == law.kind() {
                    // (Late: its place is gone. Lost: silence stands in, so no word is drawn together.)
                    let missing = expected.map_or(0, |expected| at.wrapping_sub(expected) as i16);
                    if missing < 0 && missing > -500 {
                        continue;
                    }
                    if missing > 0 && missing < 25 {
                        let _ = heard.send(Heard::Sound(vec![0.0; missing as usize * FRAME]));
                    }
                    expected = Some(at.wrapping_add(1));
                    if into.law != law {
                        into = Unpacker::new(law);
                    }
                    if heard.send(Heard::Sound(into.unpack(held))).is_err() {
                        return;
                    }
                }
                // (A key's packets count along with the others.)
                if Some(kind) == keys {
                    expected = Some(at.wrapping_add(1));
                }
            }
        }
    }
}

// -------------------------------------------------------------------------------- line ----

/// A request on its way: sent again until something comes back.
struct Asked {
    method: &'static str,
    uri: String,
    branch: String,
    cseq: u32,
    text: String,
    /// It carries his name and password already.
    known: bool,
    next: Instant,
    gap: Duration,
    until: Instant,
}

enum Stage {
    /// It rings over there, until then at most.
    Rings(Instant),
    /// Called off: their last word is awaited, until then at most.
    CalledOff(Instant),
    /// Somebody's call is taken; the "yes" goes out again until it is confirmed.
    Taking { yes: String, next: Instant, gap: Duration, until: Instant },
    Up,
}

/// The one call of the moment.
struct Talk {
    id: u64,
    call_id: String,
    ours: String,
    theirs: String,
    /// Where its requests go once it is up, and over whom.
    target: String,
    routes: Vec<String>,
    cseq: u32,
    /// Of the call's own request: its answer to "who are you?" and its branch.
    credentials: String,
    branch: String,
    #[cfg(test)]
    number: String,
    stage: Stage,
    rang: bool,
    socket: Option<UdpSocket>,
    sound: SocketAddr,
    far: Option<Arc<Mutex<Far>>>,
    reply: Option<oneshot::Sender<Result<Call, NoCall>>>,
    over: watch::Sender<bool>,
}

struct Phone {
    account: Account,
    socket: UdpSocket,
    here: SocketAddr,
    answers: Answers,
    login: watch::Sender<Login>,
    calls: mpsc::UnboundedSender<Call>,
    orders: mpsc::WeakUnboundedSender<Order>,
    asked: Vec<Asked>,
    login_id: String,
    tag: String,
    cseq: u32,
    renew: Instant,
    ping: Instant,
    talk: Option<Talk>,
    /// Calls for somebody else of the house, ringing: the request, his tag, and since when.
    others: Vec<Ringing>,
}

/// Keeps the line until nobody holds it any more.
async fn keep(account: Account, answers: Answers, orders: mpsc::WeakUnboundedSender<Order>, mut waiting: mpsc::UnboundedReceiver<Order>, login: watch::Sender<Login>, calls: mpsc::UnboundedSender<Call>) {
    loop {
        match Phone::plugged(&account, &answers, &orders, &login, &calls).await {
            Ok(mut phone) => {
                if phone.serve(&mut waiting).await {
                    return;
                }
            }
            Err(why) => {
                login.send_replace(Login::Silent(why));
            }
        }
        // (The router restarts, the cable is out: tried again before long.)
        let again = Instant::now() + Duration::from_secs(20);
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(again) => break,
                order = waiting.recv() => match order {
                    None => return,
                    Some(Order::Call { reply, .. }) => { let _ = reply.send(Err(NoCall::OffLine)); }
                    Some(Order::HangUp(_)) => {}
                },
            }
        }
    }
}

impl Phone {
    async fn plugged(account: &Account, answers: &Answers, orders: &mpsc::WeakUnboundedSender<Order>, login: &watch::Sender<Login>, calls: &mpsc::UnboundedSender<Call>) -> Result<Self, String> {
        let host = account.host.trim();
        let place = if host.contains(':') { host.to_string() } else { format!("{host}:{PORT}") };
        let there = tokio::net::lookup_host(&place).await.ok().and_then(|found| {
            let found: Vec<SocketAddr> = found.collect();
            found.iter().find(|a| a.is_ipv4()).or(found.first()).copied()
        });
        let there = there.ok_or_else(|| format!("{host} isn't found"))?;
        let any: IpAddr = if there.is_ipv4() { std::net::Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv6Addr::UNSPECIFIED.into() };
        let open = async {
            let socket = UdpSocket::bind((any, 0)).await?;
            socket.connect(there).await?;
            let here = socket.local_addr()?;
            Ok::<_, std::io::Error>((socket, here))
        };
        let (socket, here) = open.await.map_err(|e| e.to_string())?;
        Ok(Self {
            account: account.clone(),
            socket,
            here,
            answers: answers.clone(),
            login: login.clone(),
            calls: calls.clone(),
            orders: orders.clone(),
            asked: Vec::new(),
            login_id: fresh(),
            tag: fresh(),
            cseq: 0,
            renew: Instant::now(),
            ping: Instant::now() + PING,
            talk: None,
            others: Vec::new(),
        })
    }

    /// Whether the line was given up; false: it is lost and has to be plugged in anew.
    async fn serve(&mut self, orders: &mut mpsc::UnboundedReceiver<Order>) -> bool {
        let mut buf = vec![0u8; 16_384];
        loop {
            let next = self.next();
            tokio::select! {
                got = self.socket.recv(&mut buf) => match got {
                    Ok(size) => if let Some(msg) = Msg::read(&buf[..size]) {
                        match msg.status() {
                            Some(code) => self.answered(msg, code).await,
                            None => self.requested(msg).await,
                        }
                    },
                    // (Nobody listens there: what is under way is sent again and gives up by itself.)
                    Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                },
                order = orders.recv() => match order {
                    None => {
                        self.hang_up(NoCall::Failed).await;
                        return true;
                    }
                    Some(Order::Call { number, ring, reply }) => self.dial(number, ring, reply).await,
                    Some(Order::HangUp(id)) => if self.talk.as_ref().is_some_and(|talk| talk.id == id) {
                        self.hang_up(NoCall::Failed).await;
                    },
                },
                _ = tokio::time::sleep_until(next) => if !self.on_time().await {
                    return false;
                },
            }
        }
    }

    /// When there is something to do again.
    fn next(&self) -> Instant {
        let stage = self.talk.as_ref().map(|talk| match &talk.stage {
            // (Somebody who no longer waits for it is noticed within half a second.)
            Stage::Rings(until) => (*until).min(Instant::now() + Duration::from_millis(500)),
            Stage::CalledOff(until) => *until,
            Stage::Taking { next, until, .. } => (*next).min(*until),
            Stage::Up => self.ping,
        });
        let taken = self.others.iter().filter_map(|call| call.take);
        self.asked.iter().map(|a| a.next.min(a.until)).chain(stage).chain(taken).chain([self.renew, self.ping]).min().unwrap_or(self.ping)
    }

    /// What is due. False: the router does not answer any more.
    async fn on_time(&mut self) -> bool {
        let now = Instant::now();
        if now >= self.ping {
            self.ping = now + PING;
            let _ = self.socket.send(b"\r\n\r\n").await;
            self.others.retain(|call| call.since.elapsed() < Duration::from_secs(180));
        }
        if let Some(at) = self.others.iter().position(|call| call.take.is_some_and(|take| now >= take)) {
            let call = self.others.remove(at);
            self.take(call.msg, call.tag).await;
        }
        if now >= self.renew {
            self.renew = now + Duration::from_secs(EXPIRES);
            self.log_in().await;
        }
        let mut lost = Vec::new();
        for asked in &mut self.asked {
            if now >= asked.until {
                lost.push(asked.method);
            } else if now >= asked.next {
                asked.gap = (asked.gap * 2).min(Duration::from_secs(4));
                asked.next = now + asked.gap;
                let _ = self.socket.send(asked.text.as_bytes()).await;
            }
        }
        self.asked.retain(|asked| now < asked.until);
        if lost.contains(&"INVITE") {
            self.finish(NoCall::Failed);
        }
        if lost.contains(&"REGISTER") {
            self.login.send_replace(Login::Silent("it doesn't answer".into()));
            if self.talk.is_none() {
                return false;
            }
            self.renew = now + Duration::from_secs(20);
        }
        let mut given_up = None;
        if let Some(talk) = &mut self.talk {
            match &mut talk.stage {
                Stage::Rings(until) if now >= *until => given_up = Some(NoCall::NoAnswer),
                Stage::Rings(_) if talk.reply.as_ref().is_some_and(|reply| reply.is_closed()) => given_up = Some(NoCall::Failed),
                Stage::CalledOff(until) if now >= *until => self.finish(NoCall::NoAnswer),
                Stage::Taking { until, .. } if now >= *until => given_up = Some(NoCall::Failed),
                Stage::Taking { yes, next, gap, .. } if now >= *next => {
                    *gap = (*gap * 2).min(Duration::from_secs(4));
                    *next = now + *gap;
                    let _ = self.socket.send(yes.as_bytes()).await;
                }
                _ => {}
            }
        }
        if let Some(why) = given_up {
            self.hang_up(why).await;
        }
        true
    }

    /// The registrar as its own addresses name it.
    fn domain(&self) -> String {
        self.account.host.trim().split(':').next().unwrap_or("").to_string()
    }

    #[allow(clippy::too_many_arguments)]
    fn request(&self, method: &str, uri: &str, branch: &str, from: &str, to: &str, call_id: &str, cseq: u32, extra: &str, body: &str) -> String {
        let (here, user) = (self.here, &self.account.user);
        let kind = if body.is_empty() { "" } else { "Content-Type: application/sdp\r\n" };
        format!(
            "{method} {uri} SIP/2.0\r\nVia: SIP/2.0/UDP {here};branch={branch};rport\r\nMax-Forwards: 70\r\nFrom: {from}\r\nTo: {to}\r\nCall-ID: {call_id}\r\nCSeq: {cseq} {method}\r\n\
             Contact: <sip:{user}@{here}>\r\nUser-Agent: J.A.I.\r\n{extra}{kind}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    /// Sends a request and keeps it until it is answered.
    async fn ask(&mut self, method: &'static str, uri: String, branch: String, cseq: u32, text: String, known: bool) {
        let _ = self.socket.send(text.as_bytes()).await;
        let now = Instant::now();
        let patience = Duration::from_secs(if method == "REGISTER" { 12 } else { 8 });
        self.asked.push(Asked { method, uri, branch, cseq, text, known, next: now + AGAIN, gap: AGAIN, until: now + patience });
    }

    async fn log_in(&mut self) {
        self.cseq += 1;
        let (uri, branch) = (format!("sip:{}", self.domain()), format!("z9hG4bK{}", fresh()));
        let me = format!("<sip:{}@{}>", self.account.user, self.domain());
        let text = self.request("REGISTER", &uri, &branch, &format!("{me};tag={}", self.tag), &me, &self.login_id, self.cseq, &format!("Expires: {EXPIRES}\r\n"), "");
        self.asked.retain(|asked| asked.method != "REGISTER");
        self.ask("REGISTER", uri, branch, self.cseq, text, false).await;
    }

    async fn dial(&mut self, number: String, ring: Duration, reply: oneshot::Sender<Result<Call, NoCall>>) {
        let no = if self.talk.is_some() { Some(NoCall::Engaged) } else if *self.login.borrow() != Login::In { Some(NoCall::OffLine) } else { None };
        let socket = UdpSocket::bind((self.here.ip(), 0)).await.ok().and_then(|socket| Some((socket.local_addr().ok()?, socket)));
        let (Some((sound, socket)), None) = (socket, no) else {
            let _ = reply.send(Err(no.unwrap_or(NoCall::Failed)));
            return;
        };
        let id = uuid::Uuid::new_v4().as_u128() as u64;
        let (target, branch) = (format!("sip:{number}@{}", self.domain()), format!("z9hG4bK{}", fresh()));
        let talk = Talk {
            #[cfg(test)]
            number: number.clone(),
            id,
            call_id: fresh(),
            ours: format!("<sip:{}@{}>;tag={}", self.account.user, self.domain(), fresh()),
            theirs: format!("<{target}>"),
            target: target.clone(),
            routes: Vec::new(),
            cseq: 1,
            credentials: String::new(),
            branch: branch.clone(),
            stage: Stage::Rings(Instant::now() + ring),
            rang: false,
            socket: Some(socket),
            sound,
            far: None,
            reply: Some(reply),
            over: watch::channel(false).0,
        };
        let text = self.request("INVITE", &target, &branch, &talk.ours, &talk.theirs, &talk.call_id, 1, ALLOW, &sdp(sound, id >> 1, None));
        self.talk = Some(talk);
        self.ask("INVITE", target, branch, 1, text, false).await;
    }

    /// The call is not to be any more, whoever wanted it.
    fn finish(&mut self, why: NoCall) {
        self.asked.retain(|asked| asked.method == "REGISTER" || asked.method == "BYE");
        if let Some(mut talk) = self.talk.take() {
            talk.over.send_replace(true);
            if let Some(reply) = talk.reply.take() {
                let _ = reply.send(Err(why));
            }
        }
    }

    /// Puts down the receiver: one that rings is called off, one that is up is ended.
    async fn hang_up(&mut self, why: NoCall) {
        let Some(talk) = &mut self.talk else { return };
        let (method, branch, to, cseq, uri) = match talk.stage {
            Stage::CalledOff(_) => return,
            Stage::Rings(_) => {
                if let Some(reply) = talk.reply.take() {
                    let _ = reply.send(Err(why));
                }
                // (Nothing came back yet: there is nothing to call off.)
                if !talk.rang {
                    return self.finish(why);
                }
                talk.stage = Stage::CalledOff(Instant::now() + Duration::from_secs(5));
                ("CANCEL", talk.branch.clone(), format!("<{}>", talk.target), talk.cseq, talk.target.clone())
            }
            Stage::Taking { .. } | Stage::Up => {
                talk.cseq += 1;
                ("BYE", format!("z9hG4bK{}", fresh()), talk.theirs.clone(), talk.cseq, talk.target.clone())
            }
        };
        let (ours, call_id) = (talk.ours.clone(), talk.call_id.clone());
        let extra = if method == "BYE" { over(&talk.routes) } else { String::new() };
        let text = self.request(method, &uri, &branch, &ours, &to, &call_id, cseq, &extra, "");
        self.ask(method, uri, branch, cseq, text, false).await;
        if method == "BYE" {
            self.finish(why);
        }
    }

    /// An answer to something he asked.
    async fn answered(&mut self, msg: Msg, code: u16) {
        let branch = param(msg.get("Via"), "branch").unwrap_or("").to_string();
        let method = msg.get("CSeq").split_whitespace().nth(1).unwrap_or("").to_string();
        let at = self.asked.iter().position(|asked| asked.branch == branch && asked.method == method);
        if method == "INVITE" {
            // (The final word is confirmed each time it comes, also when it comes again.)
            let Some(talk) = self.talk.as_mut().filter(|talk| talk.call_id == msg.get("Call-ID")) else { return };
            if code < 200 {
                talk.rang = true;
                self.asked.retain(|asked| asked.method != "INVITE");
                return;
            }
            if code < 300 {
                return self.picked_up(&msg).await;
            }
            let (ours, call_id, target, cseq, own) = (talk.ours.clone(), talk.call_id.clone(), talk.target.clone(), talk.cseq, talk.branch.clone());
            let ack = self.request("ACK", &target, &branch, &ours, msg.get("To"), &call_id, msg.get("CSeq").split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(cseq), "", "");
            let _ = self.socket.send(ack.as_bytes()).await;
            // (The word on the request before this one, once more.)
            if branch != own {
                return;
            }
        }
        if code < 200 {
            return;
        }
        let asked = at.map(|at| self.asked.remove(at));
        if matches!(code, 401 | 407) && !asked.as_ref().is_some_and(|asked| asked.known) {
            // (An INVITE that rang is no longer kept with the others: built again from the call.)
            if let Some(asked) = asked.or_else(|| self.invite_again()) {
                if let Some(line) = credentials(&msg, &self.account, &asked.method.to_string(), &asked.uri) {
                    return self.ask_known(asked, line).await;
                }
            }
        }
        match method.as_str() {
            "REGISTER" => match code {
                200..=299 => {
                    let mine = msg.all("Contact").flat_map(|c| c.split(',')).find(|c| c.contains(&self.here.to_string()));
                    let granted = mine.and_then(|c| param(c, "expires")).or(Some(msg.get("Expires"))).and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(EXPIRES);
                    self.renew = Instant::now() + Duration::from_secs((granted / 2).clamp(20, 1_800));
                    self.login.send_if_modified(|now| std::mem::replace(now, Login::In) != Login::In);
                }
                401 | 403 | 404 | 407 => {
                    // (Not tried again: a year is never.)
                    self.renew = Instant::now() + Duration::from_secs(31_536_000);
                    self.login.send_replace(Login::Refused);
                }
                _ => {
                    self.renew = Instant::now() + Duration::from_secs(30);
                    self.login.send_replace(Login::Silent(format!("it answers {}", msg.first.trim_start_matches("SIP/2.0 "))));
                }
            },
            "INVITE" => self.finish(match code {
                _ if self.talk.as_ref().is_some_and(|talk| matches!(talk.stage, Stage::CalledOff(_))) => NoCall::NoAnswer,
                486 | 600 => NoCall::Busy,
                408 | 480 | 487 => NoCall::NoAnswer,
                603 => NoCall::Declined,
                404 | 410 | 484 | 604 => NoCall::NoSuchNumber,
                401 | 403 | 407 => NoCall::NotAllowed,
                _ => NoCall::Failed,
            }),
            _ => {}
        }
    }

    /// The call's own request as it went out, for the answer to "who are you?" that came late.
    fn invite_again(&self) -> Option<Asked> {
        let talk = self.talk.as_ref().filter(|talk| talk.credentials.is_empty() && matches!(talk.stage, Stage::Rings(_)))?;
        let text = self.request("INVITE", &talk.target, &talk.branch, &talk.ours, &format!("<{}>", talk.target), &talk.call_id, talk.cseq, ALLOW, &sdp(talk.sound, talk.id >> 1, None));
        let now = Instant::now();
        Some(Asked { method: "INVITE", uri: talk.target.clone(), branch: talk.branch.clone(), cseq: talk.cseq, text, known: false, next: now, gap: AGAIN, until: now })
    }

    /// The same request once more, with his name and password.
    async fn ask_known(&mut self, asked: Asked, line: String) {
        let (branch, cseq) = (format!("z9hG4bK{}", fresh()), asked.cseq + 1);
        let text = asked.text.replacen(&asked.branch, &branch, 1)
            .replacen(&format!("CSeq: {} ", asked.cseq), &format!("CSeq: {cseq} "), 1)
            .replacen("Content-Length: ", &format!("{line}Content-Length: "), 1);
        match asked.method {
            "REGISTER" => self.cseq = cseq,
            "INVITE" => if let Some(talk) = &mut self.talk {
                (talk.branch, talk.cseq, talk.credentials, talk.rang) = (branch.clone(), cseq, line, false);
            },
            _ => {}
        }
        self.ask(asked.method, asked.uri, branch, cseq, text, true).await;
    }

    /// Somebody answered: confirmed, and the sound begins.
    async fn picked_up(&mut self, msg: &Msg) {
        self.asked.retain(|asked| asked.method != "INVITE" && asked.method != "CANCEL");
        let Some(talk) = &mut self.talk else { return };
        talk.theirs = msg.get("To").to_string();
        if let Some(contact) = Some(uri(msg.get("Contact"))).filter(|c| !c.is_empty()) {
            talk.target = contact.to_string();
        }
        talk.routes = msg.routes().into_iter().rev().collect();
        let extra = format!("{}{}", over(&talk.routes), talk.credentials);
        let (target, ours, theirs, call_id, cseq) = (talk.target.clone(), talk.ours.clone(), talk.theirs.clone(), talk.call_id.clone(), talk.cseq);
        let ack = self.request("ACK", &target, &format!("z9hG4bK{}", fresh()), &ours, &theirs, &call_id, cseq, &extra, "");
        let _ = self.socket.send(ack.as_bytes()).await;
        let Some(talk) = &mut self.talk else { return };
        match talk.stage {
            Stage::Up | Stage::Taking { .. } => {}
            // (They crossed: he had called it off as they picked up.)
            Stage::CalledOff(_) => {
                talk.stage = Stage::Up;
                self.hang_up(NoCall::NoAnswer).await;
            }
            Stage::Rings(_) => {
                talk.stage = Stage::Up;
                let call = far(&msg.body).and_then(|far| self.begin(far));
                let reply = self.talk.as_mut().and_then(|talk| talk.reply.take());
                match (call, reply) {
                    // (Nobody waits for it any more: dropped, it is hung up.)
                    (Some(call), Some(reply)) => drop(reply.send(Ok(call))),
                    (_, reply) => {
                        self.hang_up(NoCall::Failed).await;
                        if let Some(reply) = reply {
                            let _ = reply.send(Err(NoCall::Failed));
                        }
                    }
                }
            }
        }
    }

    /// The sound of the call at hand, and the call for whoever talks.
    fn begin(&mut self, there: Far) -> Option<Call> {
        let orders = self.orders.upgrade()?;
        let talk = self.talk.as_mut()?;
        let far = Arc::new(Mutex::new(there));
        talk.far = Some(far.clone());
        let (tell, heard) = mpsc::unbounded_channel();
        let (voice, over, id) = (Voice::default(), talk.over.subscribe(), talk.id);
        let gone = orders.clone();
        tokio::spawn(sound(talk.socket.take()?, far, voice.clone(), tell, over.clone(), move || {
            let _ = gone.send(Order::HangUp(id));
        }));
        Some(Call {
            id,
            #[cfg(test)]
            number: talk.number.clone(),
            heard,
            voice,
            over,
            orders,
        })
    }

    /// The text of an answer to a request.
    fn answer(&self, msg: &Msg, status: &str, tag: &str, extra: &str, body: &str) -> String {
        let mut text = format!("SIP/2.0 {status}\r\n");
        for name in ["Via", "Record-Route", "From", "To", "Call-ID", "CSeq"] {
            for value in msg.all(name) {
                let tag = if name == "To" && param(value, "tag").is_none() { format!(";tag={tag}") } else { String::new() };
                text.push_str(&format!("{name}: {value}{tag}\r\n"));
            }
        }
        let kind = if body.is_empty() { "" } else { "Content-Type: application/sdp\r\n" };
        text.push_str(&format!("Contact: <sip:{}@{}>\r\nUser-Agent: J.A.I.\r\n{extra}{kind}Content-Length: {}\r\n\r\n{body}", self.account.user, self.here, body.len()));
        text
    }

    /// Something the router asks of him.
    async fn requested(&mut self, msg: Msg) {
        let same = self.talk.as_ref().is_some_and(|talk| talk.call_id == msg.get("Call-ID"));
        let status = match msg.method() {
            "INVITE" => return self.called(msg, same).await,
            "ACK" => {
                if let Some(talk) = self.talk.as_mut().filter(|talk| same && matches!(talk.stage, Stage::Taking { .. })) {
                    talk.stage = Stage::Up;
                }
                return;
            }
            "BYE" | "CANCEL" => "200 OK",
            "OPTIONS" | "NOTIFY" | "INFO" | "UPDATE" | "MESSAGE" => "200 OK",
            _ => "405 Method Not Allowed",
        };
        let text = self.answer(&msg, status, &self.tag, ALLOW, "");
        let _ = self.socket.send(text.as_bytes()).await;
        match msg.method() {
            "BYE" if same => self.finish(NoCall::Failed),
            "CANCEL" => {
                if let Some(at) = self.others.iter().position(|call| call.msg.get("Call-ID") == msg.get("Call-ID")) {
                    let call = self.others.remove(at);
                    let text = self.answer(&call.msg, "487 Request Terminated", &call.tag, "", "");
                    let _ = self.socket.send(text.as_bytes()).await;
                }
            }
            _ => {}
        }
    }

    /// Somebody calls, or the call at hand is settled anew.
    async fn called(&mut self, msg: Msg, same: bool) {
        if same {
            // (The router asks again how the sound shall go: a new place for it, or only a sign of life.)
            let new = far(&msg.body).filter(|far| !far.to.ip().is_unspecified());
            let Some(talk) = &mut self.talk else { return };
            if let Stage::Taking { yes, .. } = &talk.stage {
                let _ = self.socket.send(yes.as_bytes()).await;
                return;
            }
            let settled = talk.far.as_ref().map(|far| {
                let mut far = lock(far);
                *far = new.unwrap_or(*far);
                *far
            });
            let body = sdp(talk.sound, talk.id >> 1, settled);
            let text = self.answer(&msg, "200 OK", &self.tag, ALLOW, &body);
            let _ = self.socket.send(text.as_bytes()).await;
            return;
        }
        if let Some(call) = self.others.iter().find(|call| call.msg.get("Call-ID") == msg.get("Call-ID")) {
            let text = self.answer(&call.msg, "180 Ringing", &call.tag, "", "");
            let _ = self.socket.send(text.as_bytes()).await;
            return;
        }
        let (tag, since) = (fresh(), Instant::now());
        let take = (self.answers)(&caller(&msg)).map(|after| since + after);
        let text = self.answer(&msg, "180 Ringing", &tag, "", "");
        let _ = self.socket.send(text.as_bytes()).await;
        self.others.push(Ringing { msg, tag, since, take });
    }

    /// Takes a call that rings.
    async fn take(&mut self, msg: Msg, tag: String) {
        let there = far(&msg.body);
        let socket = UdpSocket::bind((self.here.ip(), 0)).await.ok().and_then(|socket| Some((socket.local_addr().ok()?, socket)));
        let (Some(there), Some((sound, socket)), None) = (there, socket, &self.talk) else {
            let text = self.answer(&msg, if self.talk.is_some() { "486 Busy Here" } else { "488 Not Acceptable Here" }, &tag, "", "");
            let _ = self.socket.send(text.as_bytes()).await;
            return;
        };
        let id = uuid::Uuid::new_v4().as_u128() as u64;
        let yes = self.answer(&msg, "200 OK", &tag, ALLOW, &sdp(sound, id >> 1, Some(there)));
        let to = msg.get("To");
        let now = Instant::now();
        self.talk = Some(Talk {
            #[cfg(test)]
            number: caller(&msg),
            id,
            call_id: msg.get("Call-ID").to_string(),
            ours: if param(to, "tag").is_some() { to.to_string() } else { format!("{to};tag={tag}") },
            theirs: msg.get("From").to_string(),
            target: uri(msg.get("Contact")).to_string(),
            routes: msg.routes(),
            cseq: 1,
            credentials: String::new(),
            branch: String::new(),
            stage: Stage::Taking { yes: yes.clone(), next: now + AGAIN, gap: AGAIN, until: now + Duration::from_secs(32) },
            rang: true,
            socket: Some(socket),
            sound,
            far: None,
            reply: None,
            over: watch::channel(false).0,
        });
        let _ = self.socket.send(yes.as_bytes()).await;
        if let Some(call) = self.begin(there) {
            let _ = self.calls.send(call);
        }
    }
}

/// The way a request takes, as its header lines.
fn over(routes: &[String]) -> String {
    routes.iter().map(|route| format!("Route: {route}\r\n")).collect()
}

/// A router that is none, for the tests here and in `telephone`: one phone, one account, and what
/// it does with a call is said before.
#[cfg(test)]
pub(crate) mod pretend {
    use super::*;

    pub struct Router {
        pub at: SocketAddr,
        /// Every request that came in, by its method.
        pub seen: Arc<Mutex<Vec<String>>>,
        tell: mpsc::UnboundedSender<Do>,
        /// What arrives as sound, and where to send some.
        pub sound: Arc<UdpSocket>,
        pub phone: Arc<Mutex<Option<SocketAddr>>>,
        ways: Mutex<(Packer, Unpacker)>,
    }

    pub enum Do {
        /// Rings the phone from this number.
        Ring(String),
        HangUp,
    }

    /// What it does with a call: "take", "busy", "ring" (for ever) or "decline".
    pub async fn router(account: Account, does: &'static str) -> Router {
        router_at(account, does, 0, false).await
    }

    pub async fn router_at(account: Account, does: &'static str, port: u16, hd: bool) -> Router {
        let law = if hd { Law::Wide } else { Law::A };
        let socket = UdpSocket::bind(("127.0.0.1", port)).await.unwrap();
        let sound = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (at, port) = (socket.local_addr().unwrap(), sound.local_addr().unwrap().port());
        let (tell, mut told) = mpsc::unbounded_channel();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let phone = Arc::new(Mutex::new(None));
        let (log, place) = (seen.clone(), phone.clone());
        tokio::spawn(async move {
            let mut buf = vec![0u8; 16_384];
            let (mut from, mut dialog, kind) = (None::<SocketAddr>, None::<Msg>, law.kind());
            let body = format!("v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=-\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\nm=audio {port} RTP/AVP {kind} 101\r\na=rtpmap:{kind} {}/8000\r\na=rtpmap:101 telephone-event/8000\r\n", Law::name(kind));
            loop {
                tokio::select! {
                    got = socket.recv_from(&mut buf) => {
                        let (size, who) = got.unwrap();
                        from = Some(who);
                        let Some(msg) = Msg::read(&buf[..size]) else { continue };
                        if let Some(code) = msg.status() {
                            lock(&log).push(format!("{code} {}", msg.get("CSeq").split(' ').nth(1).unwrap_or("")));
                            if code == 200 && msg.get("CSeq").contains("INVITE") {
                                *lock(&place) = far(&msg.body).map(|far| far.to);
                                let ack = format!("ACK {} SIP/2.0\r\nVia: SIP/2.0/UDP {at};branch=z9hG4bKack\r\nFrom: {}\r\nTo: {}\r\nCall-ID: {}\r\nCSeq: 7 ACK\r\n\r\n", uri(msg.get("Contact")), msg.get("From"), msg.get("To"), msg.get("Call-ID"));
                                socket.send_to(ack.as_bytes(), who).await.unwrap();
                                dialog = Some(msg);
                            }
                            continue;
                        }
                        let method = msg.method().to_string();
                        lock(&log).push(method.clone());
                        let reply = |status: &str, extra: &str, body: &str| {
                            let heads: String = ["Via", "From", "To", "Call-ID", "CSeq"].iter().map(|n| format!("{n}: {}{}\r\n", msg.get(n), if *n == "To" && param(msg.get("To"), "tag").is_none() { ";tag=box" } else { "" })).collect();
                            format!("SIP/2.0 {status}\r\n{heads}Contact: <sip:box@{at}>\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len())
                        };
                        let challenge = "Digest realm=\"box\", nonce=\"ABC123\"";
                        let request_uri = msg.first.split(' ').nth(1).unwrap_or("").to_string();
                        let right = {
                            let mut prompt = digest_auth::parse(challenge).unwrap();
                            let who = digest_auth::AuthContext::new_with_method(account.user.as_str(), account.password.as_str(), request_uri.as_str(), None::<&[u8]>, digest_auth::HttpMethod::from(method.as_str()));
                            prompt.respond(&who).unwrap().response
                        };
                        let known = msg.get("Authorization").contains(&right);
                        let ask = format!("WWW-Authenticate: {challenge}\r\n");
                        let answers: Vec<String> = match method.as_str() {
                            "REGISTER" if known => vec![reply("200 OK", "Expires: 120\r\n", "")],
                            "REGISTER" | "INVITE" if !known => vec![reply("401 Unauthorized", &ask, "")],
                            "INVITE" => {
                                *lock(&place) = far(&msg.body).map(|far| far.to);
                                let rest = match does {
                                    "take" => Some(reply("200 OK", "Content-Type: application/sdp\r\n", &body)),
                                    "busy" => Some(reply("486 Busy Here", "", "")),
                                    "decline" => Some(reply("603 Decline", "", "")),
                                    _ => None,
                                };
                                let first = vec![reply("100 Trying", "", ""), reply("180 Ringing", "", "")];
                                dialog = Some(Msg::read(&buf[..size]).unwrap());
                                first.into_iter().chain(rest).collect()
                            }
                            "CANCEL" => {
                                let ended = dialog.as_ref().map(|call| format!("SIP/2.0 487 Request Terminated\r\nVia: {}\r\nFrom: {}\r\nTo: {};tag=box\r\nCall-ID: {}\r\nCSeq: {}\r\n\r\n", call.get("Via"), call.get("From"), call.get("To"), call.get("Call-ID"), call.get("CSeq")));
                                [Some(reply("200 OK", "", "")), ended].into_iter().flatten().collect()
                            }
                            "BYE" => vec![reply("200 OK", "", "")],
                            _ => vec![],
                        };
                        for text in answers {
                            socket.send_to(text.as_bytes(), who).await.unwrap();
                        }
                    }
                    order = told.recv() => {
                        let (Some(order), Some(who)) = (order, from) else { return };
                        let text = match order {
                            Do::Ring(number) => format!("INVITE sip:jai@{who} SIP/2.0\r\nv: SIP/2.0/UDP {at};branch=z9hG4bK{number}\r\nf: \"Max\" <sip:{number}@box>;tag=far\r\nt: <sip:jai@box>\r\ni: call{number}\r\nCSeq: 7 INVITE\r\nm: <sip:{number}@{at}>\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
                            Do::HangUp => {
                                let call = dialog.take().unwrap();
                                // (Of an own call the phone's side stands in From, of a taken one in To.)
                                let (ours, theirs) = if call.status().is_some() { (call.get("From").to_string(), call.get("To").to_string()) } else { (format!("{};tag=box", call.get("To")), call.get("From").to_string()) };
                                format!("BYE {} SIP/2.0\r\nVia: SIP/2.0/UDP {at};branch=z9hG4bKbye\r\nFrom: {ours}\r\nTo: {theirs}\r\nCall-ID: {}\r\nCSeq: 8 BYE\r\n\r\n", uri(call.get("Contact")), call.get("Call-ID"))
                            }
                        };
                        socket.send_to(text.as_bytes(), who).await.unwrap();
                    }
                }
            }
        });
        Router { at, seen, tell, sound, phone, ways: Mutex::new((Packer::new(law), Unpacker::new(law))) }
    }

    impl Router {
        pub fn does(&self, what: Do) {
            self.tell.send(what).ok().unwrap();
        }

        pub fn count(&self, what: &str) -> usize {
            lock(&self.seen).iter().filter(|m| *m == what).count()
        }

        /// Speaks into the call: packets of sound from `number` on.
        pub async fn say(&self, pcm: &[f32], number: u16) {
            for (i, frame) in pcm.chunks(FRAME).enumerate() {
                self.packet(frame, number + i as u16).await;
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }

        /// One packet of it, once a call is up.
        pub async fn packet(&self, frame: &[f32], number: u16) {
            let Some(to) = *lock(&self.phone) else { return };
            let (kind, held) = {
                let out = &mut lock(&self.ways).0;
                (out.law.kind(), out.pack(frame))
            };
            let mut data = vec![0x80, kind];
            data.extend(number.to_be_bytes());
            data.extend((number as u32 * CLOCK).to_be_bytes());
            data.extend([1, 2, 3, 4]);
            data.extend(held);
            self.sound.send_to(&data, to).await.unwrap();
        }

        /// The next packet of what the phone's owner hears.
        pub async fn hears(&self) -> Vec<f32> {
            let mut data = [0u8; 2_048];
            let size = self.sound.recv_from(&mut data).await.unwrap().0;
            let into = &mut lock(&self.ways).1;
            if size <= 12 || data[1] & 0x7f != into.law.kind() { Vec::new() } else { into.unpack(&data[12..size]) }
        }

        /// Presses a key, as a phone does it: the same press in three packets.
        pub async fn press(&self, key: u8, stamp: u32) {
            let to = lock(&self.phone).unwrap();
            for _ in 0..3 {
                let mut data = vec![0x80, 101, 0, 1];
                data.extend(stamp.to_be_bytes());
                data.extend([1, 2, 3, 4, key, 10, 0, 160]);
                self.sound.send_to(&data, to).await.unwrap();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pretend::*;
    use super::*;

    fn account() -> Account {
        Account { host: String::new(), user: "jai".into(), password: "test-pass".into() }
    }

    async fn line(does: &'static str, password: &str) -> (Router, Line, mpsc::UnboundedReceiver<Call>) {
        let router = router(account(), does).await;
        let own = Account { host: router.at.to_string(), password: password.into(), ..account() };
        let (line, calls) = Line::open(own, |number| (number == "0151555").then_some(Duration::from_millis(300)));
        line.settled(Duration::from_secs(5)).await;
        (router, line, calls)
    }

    async fn until(what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[tokio::test]
    async fn he_logs_in_calls_and_both_are_heard() {
        let (router, line, _calls) = line("take", "test-pass").await;
        assert_eq!(line.login(), Login::In);
        let mut call = line.call("+49 151 555", Duration::from_secs(5)).await.unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(call.number, "0049151555");
        // Said into the call: it arrives as sound.
        let tone: Vec<f32> = (0..RATE).map(|i| (i as f32 * 0.4).sin() * 0.5).collect();
        call.voice.say(&tone, RATE);
        assert!(call.voice.left() > Duration::from_millis(900));
        let (mut buf, mut loud) = ([0u8; 2048], 0);
        for _ in 0..30 {
            let (size, _) = tokio::time::timeout(Duration::from_secs(2), router.sound.recv_from(&mut buf)).await.unwrap().unwrap();
            let (kind, _, _, held) = packet(&buf[..size]).unwrap();
            assert_eq!((kind, held.len()), (8, FRAME / 2));
            loud += held.iter().filter(|b| Law::A.unpack(**b).abs() > 0.3).count();
        }
        assert!(loud > 1_000, "{loud}");
        call.voice.hush();
        assert_eq!(call.voice.left(), Duration::ZERO);
        // Said over there: heard here, a lost packet as silence, a late one not at all.
        router.say(&vec![0.25; FRAME], 10).await;
        router.say(&vec![0.25; FRAME], 13).await;
        router.say(&vec![0.25; FRAME], 11).await;
        router.press(5, 77).await;
        router.press(11, 99).await;
        let mut heard = Vec::new();
        while let Ok(Some(piece)) = tokio::time::timeout(Duration::from_millis(400), call.heard.recv()).await {
            heard.push(piece);
        }
        let sizes: Vec<(usize, bool)> = heard.iter().filter_map(|h| match h { Heard::Sound(s) => Some((s.len(), s[99] > 0.2)), _ => None }).collect();
        assert_eq!(sizes, [(FRAME, true), (2 * FRAME, false), (FRAME, true)]);
        assert_eq!(heard.iter().filter_map(|h| match h { Heard::Key(k) => Some(*k), _ => None }).collect::<String>(), "5#");
        // Hung up by letting go of it, and the line is free again.
        assert_eq!(line.call("0151 666", Duration::from_secs(5)).await.err(), Some(NoCall::Engaged));
        drop(call);
        assert!(until(|| router.count("BYE") == 1).await);
        let second = line.call("0151 666", Duration::from_secs(5)).await.unwrap_or_else(|why| panic!("{why:?}"));
        router.does(Do::HangUp);
        tokio::time::timeout(Duration::from_secs(3), second.over()).await.expect("they hung up");
        assert_eq!(line.login(), Login::In);
    }

    #[tokio::test]
    async fn why_there_is_no_call() {
        for (does, why) in [("busy", NoCall::Busy), ("decline", NoCall::Declined)] {
            let (router, line, _calls) = line(does, "test-pass").await;
            assert_eq!(line.call("0151 555", Duration::from_secs(5)).await.err(), Some(why));
            assert!(until(|| router.count("ACK") == 2).await, "{does}");
        }
        let (router, line, _calls) = line("ring", "test-pass").await;
        assert_eq!(line.call("0151 555", Duration::from_millis(700)).await.err(), Some(NoCall::NoAnswer));
        assert!(until(|| router.count("CANCEL") == 1 && router.count("ACK") == 2).await, "{:?}", lock(&router.seen));
        // Nobody waits for it any more: it stops ringing over there too.
        assert!(tokio::time::timeout(Duration::from_millis(300), line.call("0151 555", Duration::from_secs(60))).await.is_err());
        assert!(until(|| router.count("CANCEL") == 2).await, "{:?}", lock(&router.seen));
        assert_eq!(line.call("Max", Duration::from_secs(1)).await.err(), Some(NoCall::NoSuchNumber));
    }

    #[tokio::test]
    async fn a_wrong_password_is_tried_once() {
        let (router, line, _calls) = line("take", "wrong").await;
        assert_eq!(line.login(), Login::Refused);
        assert_eq!(line.call("0151 555", Duration::from_secs(1)).await.err(), Some(NoCall::OffLine));
        tokio::time::sleep(Duration::from_millis(1_200)).await;
        assert_eq!(router.count("REGISTER"), 2);
    }

    #[tokio::test]
    async fn only_his_call_is_taken() {
        let (router, _line, mut calls) = line("take", "test-pass").await;
        router.does(Do::Ring("0151777".into()));
        assert!(until(|| router.count("180 INVITE") == 1).await);
        assert!(calls.try_recv().is_err());
        router.does(Do::Ring("0151555".into()));
        let call = tokio::time::timeout(Duration::from_secs(3), calls.recv()).await.unwrap().unwrap();
        assert_eq!(call.number, "0151555");
        assert!(until(|| router.count("200 INVITE") >= 1).await);
        // While he is on the phone, another one of Sir's is told so.
        router.does(Do::Ring("0151555".into()));
        router.does(Do::HangUp);
        tokio::time::timeout(Duration::from_secs(3), call.over()).await.expect("they hung up");
    }

    /// HD voice, both ways: a tone no old line carries arrives.
    #[tokio::test]
    async fn a_line_that_can_speaks_in_hd() {
        let router = router_at(account(), "take", 0, true).await;
        let (line, _calls) = Line::open(Account { host: router.at.to_string(), ..account() }, |_| None);
        line.settled(Duration::from_secs(5)).await;
        let mut call = line.call("0151 555", Duration::from_secs(5)).await.unwrap_or_else(|why| panic!("{why:?}"));
        // (6 kHz: how much of it a stretch holds.)
        let tone: Vec<f32> = (0..RATE).map(|i| (i as f32 * 0.375 * std::f32::consts::TAU).sin() * 0.3).collect();
        let holds = |pcm: &[f32]| {
            let sum = |f: fn(f32) -> f32| pcm.iter().enumerate().map(|(i, s)| s * f(i as f32 * 0.375 * std::f32::consts::TAU)).sum::<f32>();
            sum(f32::sin).hypot(sum(f32::cos)) * 2.0 / pcm.len().max(1) as f32
        };
        call.voice.say(&tone, RATE);
        let mut there = Vec::new();
        for _ in 0..30 {
            there.extend(tokio::time::timeout(Duration::from_secs(2), router.hears()).await.unwrap());
        }
        assert!(there.len() == 30 * FRAME && holds(&there[3_200..]) > 0.2, "{} {}", there.len(), holds(&there[3_200..]));
        router.say(&tone[..10 * FRAME], 10).await;
        let mut here = Vec::new();
        while let Ok(Some(Heard::Sound(piece))) = tokio::time::timeout(Duration::from_millis(400), call.heard.recv()).await {
            here.extend(piece);
        }
        assert!(here.len() == 10 * FRAME && holds(&here[640..]) > 0.2, "{} {}", here.len(), holds(&here[640..]));
    }

    #[test]
    fn the_sound_survives_the_line() {
        for law in [Law::A, Law::Mu] {
            for i in -100..=100 {
                let sample = i as f32 / 101.0;
                let back = law.unpack(law.pack(sample));
                assert!((back - sample).abs() < 0.001 + sample.abs() * 0.04, "{law:?} {sample} {back}");
            }
        }
        assert_eq!((Law::A.pack(0.0), Law::Mu.pack(0.0)), (0xD5, 0xFF));
    }

    #[test]
    fn numbers_and_messages_are_read() {
        for (said, want) in [("+49 (151) 23-45", Some("00491512345")), ("0151/2345", Some("01512345")), ("**620", Some("**620")), ("Max", None), ("", None), ("1", None), ("*", None)] {
            assert_eq!(dialled(said).as_deref(), want, "{said}");
        }
        let msg = Msg::read(b"INVITE sip:jai@box SIP/2.0\r\nf: \"Max; M\" <sip:%2B49151@box;user=phone>\r\n ;tag=9\r\nRecord-Route: <sip:a>, <sip:b>\r\n\r\nc=IN IP4 10.0.0.1\r\nm=audio 4000/1 RTP/AVP 9 0 96\r\na=rtpmap:96 telephone-event/8000\r\nm=video 5000 RTP/AVP 8\r\nc=IN IP4 10.0.0.9\r\n").unwrap();
        assert_eq!((caller(&msg).as_str(), param(msg.get("From"), "tag"), msg.routes()), ("+49151", Some("9"), vec!["<sip:a>".to_string(), "<sip:b>".into()]));
        assert_eq!(far(&msg.body), Some(Far { to: "10.0.0.1:4000".parse().unwrap(), law: Law::Wide, keys: Some(96) }));
        let law = |kinds: &str| far(&format!("c=IN IP4 10.0.0.1\r\nm=audio 4000 RTP/AVP {kinds}\r\n")).map(|far| far.law);
        assert_eq!([law("9"), law("8 0 9 101"), law("0 8"), law("18 101")], [Some(Law::Wide), Some(Law::Wide), Some(Law::Mu), None]);
        assert!(Msg::read(b"\r\n\r\n").is_none());
    }
}
