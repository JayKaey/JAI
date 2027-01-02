//! Links the app understands: where Sir's PC is (`jai://pair`, the code in the window "Phone app"), the Siri Shortcut's
//! `jai://listen`, and what a Shortcut says at its end.

/// Where the PC is. It lets nobody in: who he is, Sir says on the page.
#[derive(Debug, PartialEq, Clone, Default)]
pub struct Pairing {
    /// `https://host:port` at home, several with a blank between them, and the lowercase SHA-256 of the PC's certificate.
    pub home: String,
    pub print: String,
    /// The worldwide address, or nothing.
    pub world: String,
}

#[derive(Debug, PartialEq)]
pub enum Link {
    Pair(Pairing),
    Listen,
    Done,
    /// The page of his alarms, from what stands on the lock screen.
    Alarm,
    /// A Shortcut's x-error, with what Shortcuts said ("not found" for one not made yet).
    Failed(String),
}

pub fn percent_decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|two| u8::from_str_radix(two, 16).ok())).flatten();
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

fn query(q: &str, name: &str) -> Option<String> {
    q.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| percent_decode(v)))
}

/// Only an https address, with a host and nothing after it: what Sir types on the page is sent there.
fn clean(address: &str) -> Option<String> {
    let address = address.trim().trim_end_matches('/');
    let rest = address.strip_prefix("https://")?;
    (!rest.is_empty() && !rest.starts_with(':') && !rest.contains(['/', '?', '#', ' ', '@'])).then(|| address.to_string())
}

impl Pairing {
    /// From what a link or the file in the app says; None where it names no PC.
    pub fn of(home: &str, print: &str, world: &str) -> Option<Self> {
        let print = print.to_ascii_lowercase();
        let whole = print.len() == 64 && print.bytes().all(|c| c.is_ascii_hexdigit());
        // (At home it is known by its print alone.)
        let home: Vec<String> = home.split(' ').filter(|a| whole && !a.is_empty()).map(clean).collect::<Option<_>>()?;
        let world = if world.is_empty() { String::new() } else { clean(world)? };
        (!home.is_empty() || !world.is_empty()).then(|| Self { print: if home.is_empty() { String::new() } else { print }, home: home.join(" "), world })
    }
}

pub fn parse(link: &str) -> Option<Link> {
    let link = link.trim();
    let (head, q) = link.split_once('?').unwrap_or((link, ""));
    match head.to_ascii_lowercase().strip_prefix("jai://")?.trim_end_matches('/') {
        "listen" => Some(Link::Listen),
        "done" => Some(Link::Done),
        "alarm" => Some(Link::Alarm),
        "failed" => Some(Link::Failed(query(q, "errorMessage").unwrap_or_default())),
        "pair" => {
            let of = |name| query(q, name).unwrap_or_default();
            Pairing::of(&of("home"), &of("print"), &of("world")).map(Link::Pair)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn the_pcs_link_says_where_it_is() {
        let link = format!("jai://pair?home={}&print={}&world={}", percent_encode("https://192.168.1.20:8443 https://10.0.0.4:8443"), PRINT.to_uppercase(), percent_encode("https://jai.example.com/"));
        let all = Pairing { home: "https://192.168.1.20:8443 https://10.0.0.4:8443".into(), print: PRINT.into(), world: "https://jai.example.com".into() };
        assert_eq!(parse(&link), Some(Link::Pair(all)));
        let away = Pairing { world: "https://jai.example.com".into(), ..Default::default() };
        assert_eq!(parse("jai://pair?world=https%3A%2F%2Fjai.example.com"), Some(Link::Pair(away)));
        // Without its print a PC at home is not to be told from another one, and nothing else than an address is taken.
        for bad in ["jai://pair?home=https%3A%2F%2F192.168.1.20%3A8443", "jai://pair?world=http%3A%2F%2Fjai.example.com", "jai://pair?world=https%3A%2F%2Fa%40b.example", "jai://pair", "https://jai.example.com/?world=x"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_shortcuts_links() {
        assert_eq!(parse("JAI://listen"), Some(Link::Listen));
        assert_eq!(parse("jai://listen/"), Some(Link::Listen));
        assert_eq!(parse("jai://done"), Some(Link::Done));
        assert_eq!(parse("jai://alarm"), Some(Link::Alarm));
        assert_eq!(parse("jai://failed?errorCode=1&errorMessage=not%20found"), Some(Link::Failed("not found".into())));
        assert_eq!(parse("jai://else"), None);
    }

    #[test]
    fn percent_both_ways() {
        let s = "Grüße & mehr + 100 %";
        assert_eq!(percent_decode(&percent_encode(s)), s);
        assert_eq!(percent_decode("a%2"), "a%2");
    }
}
