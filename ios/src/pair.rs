//! Links the app understands: the pairing link of the PC's second QR, a pasted phone-page link,
//! and the Siri Shortcut's `jai://listen`.

#[derive(Debug, PartialEq, Clone, Default)]
pub struct Pairing {
    /// `https://host[:port]`, no trailing slash.
    pub base: String,
    pub key: String,
    /// Lowercase hex SHA-256 of the PC's certificate; empty = verify normally.
    pub fp: String,
}

#[derive(Debug, PartialEq)]
pub enum Link {
    Pair(Pairing),
    Listen,
    Done,
    /// A Shortcut's x-error, with what Shortcuts said ("not found" for one not made yet).
    Failed(String),
}

/// A fingerprint as the link carries it: empty, or 64 hex digits (lowercased); None otherwise.
fn fingerprint(q: &str) -> Option<String> {
    let fp = query(q, "fp").unwrap_or_default().to_ascii_lowercase();
    (fp.is_empty() || (fp.len() == 64 && fp.bytes().all(|c| c.is_ascii_hexdigit()))).then_some(fp)
}

/// A base on Sir's own network (a private address or a `.local` name): its certificate is the
/// PC's own, so the app can only trust it by the fingerprint the code carries.
pub fn is_home(base: &str) -> bool {
    let host = base.trim_start_matches("https://").split(':').next().unwrap_or("");
    let ip: Option<std::net::Ipv4Addr> = host.parse().ok();
    host.ends_with(".local") || ip.is_some_and(|ip| ip.is_private() || ip.is_link_local())
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && (b[i + 1] as char).is_ascii_hexdigit() && (b[i + 2] as char).is_ascii_hexdigit() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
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
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then(|| percent_decode(v))
    })
}

/// Only an https base, with a host and nothing after it, is accepted: the key is sent there.
fn clean_base(u: &str) -> Option<String> {
    let u = u.trim().trim_end_matches('/');
    let rest = u.strip_prefix("https://")?;
    (!rest.is_empty() && !rest.contains(['/', '?', '#', ' ', '@']) && rest.chars().next() != Some(':')).then(|| u.to_string())
}

pub fn parse(link: &str) -> Option<Link> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("jai://") {
        let head = rest.split(['?', '/']).next().unwrap_or("");
        return match head {
            "listen" => Some(Link::Listen),
            "done" => Some(Link::Done),
            "failed" => Some(Link::Failed(link.split_once('?').and_then(|(_, q)| query(q, "errorMessage")).unwrap_or_default())),
            "pair" => {
                let q = link.split_once('?')?.1;
                let base = clean_base(&query(q, "u")?)?;
                let key = query(q, "k").filter(|k| !k.is_empty() && !k.contains(char::is_whitespace))?;
                Some(Link::Pair(Pairing { base, key, fp: fingerprint(q)? }))
            }
            _ => None,
        };
    }
    // The phone page's own link: https://host/satellite?k=token[&fp=…] (the PC adds the
    // fingerprint to its home address, so the app's scanner reads every code of the window).
    if lower.starts_with("https://") {
        let (head, q) = link.split_once('?')?;
        let key = query(q, "k").or_else(|| query(q, "token")).filter(|k| !k.is_empty())?;
        let host = head.strip_prefix("https://").or_else(|| head.get(8..))?;
        let host = host.split('/').next()?;
        let base = clean_base(&format!("https://{host}"))?;
        return Some(Link::Pair(Pairing { base, key, fp: fingerprint(q)? }));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn the_pairing_link_of_the_second_qr() {
        let l = format!("jai://pair?u=https%3A%2F%2F192.168.1.20%3A8443&k=abc123&fp={FP}");
        assert_eq!(
            parse(&l),
            Some(Link::Pair(Pairing { base: "https://192.168.1.20:8443".into(), key: "abc123".into(), fp: FP.into() }))
        );
    }

    #[test]
    fn a_tunnel_link_has_no_fingerprint_and_fp_is_lowercased() {
        let l = parse("jai://pair?u=https%3A%2F%2Fjai.example.org%2F&k=K%2B1").unwrap();
        assert_eq!(l, Link::Pair(Pairing { base: "https://jai.example.org".into(), key: "K+1".into(), fp: String::new() }));
        let up = format!("jai://pair?u=https://h:1&k=x&fp={}", FP.to_uppercase());
        assert!(matches!(parse(&up), Some(Link::Pair(p)) if p.fp == FP));
    }

    #[test]
    fn refuses_what_would_leak_the_key() {
        // Not https, a path or credentials in the base, a missing key, a short fingerprint.
        assert_eq!(parse("jai://pair?u=http%3A%2F%2Fh&k=x"), None);
        assert_eq!(parse("jai://pair?u=https%3A%2F%2Fh%2Fevil&k=x"), None);
        assert_eq!(parse("jai://pair?u=https%3A%2F%2Fa%40evil.com&k=x"), None);
        assert_eq!(parse("jai://pair?u=https%3A%2F%2Fh"), None);
        assert_eq!(parse("jai://pair?u=https%3A%2F%2Fh&k=x&fp=abc"), None);
        assert_eq!(parse("jai://pair"), None);
    }

    #[test]
    fn the_phone_page_link_is_accepted() {
        assert_eq!(
            parse("  https://pc.local:8443/satellite?k=tok123 "),
            Some(Link::Pair(Pairing { base: "https://pc.local:8443".into(), key: "tok123".into(), fp: String::new() }))
        );
        assert_eq!(parse("https://pc.local/satellite"), None);
        assert_eq!(parse("http://pc.local/satellite?k=x"), None);
        // The home address's code carries the certificate's fingerprint: scanned in the app, it pins it.
        let l = format!("https://192.168.0.10:8443/satellite?token=t0k&fp={}", FP.to_uppercase());
        assert_eq!(parse(&l), Some(Link::Pair(Pairing { base: "https://192.168.0.10:8443".into(), key: "t0k".into(), fp: FP.into() })));
        assert_eq!(parse("https://192.168.0.10:8443/satellite?token=t0k&fp=00ff"), None, "a cut fingerprint pairs with nothing");
    }

    #[test]
    fn home_addresses_need_their_fingerprint() {
        for home in ["https://192.168.0.10:8443", "https://10.0.0.2", "https://172.20.1.1:8443", "https://jai-pc.local:8443", "https://169.254.3.4"] {
            assert!(is_home(home), "{home}");
        }
        for away in ["https://example.trycloudflare.com", "https://pc.tail1234.ts.net", "https://100.64.1.2:8443", "https://8.8.8.8"] {
            assert!(!is_home(away), "{away}");
        }
    }

    #[test]
    fn a_shortcut_that_failed_says_why() {
        assert_eq!(parse("jai://failed?errorMessage=Shortcut%20not%20found"), Some(Link::Failed("Shortcut not found".into())));
        assert_eq!(parse("jai://failed"), Some(Link::Failed(String::new())));
    }

    #[test]
    fn listen_and_done_and_nonsense() {
        assert_eq!(parse("jai://listen"), Some(Link::Listen));
        assert_eq!(parse("JAI://Listen/"), Some(Link::Listen));
        assert_eq!(parse("jai://done?result=ok"), Some(Link::Done));
        assert_eq!(parse("jai://what"), None);
        assert_eq!(parse("hello"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn percent_round_trip_with_umlauts() {
        let s = "Käse & Brot/100%";
        assert_eq!(percent_decode(&percent_encode(s)), s);
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
    }
}
