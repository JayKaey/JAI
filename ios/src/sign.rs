//! How long this install keeps opening: the ExpirationDate of the profile it was signed with
//! (`embedded.mobileprovision` in the app's bundle, a signed plist). A free Apple ID's lasts seven
//! days; SideStore and AltStore sign it again before that.

/// The installed app's: seconds since 1970, None where there is no profile (the simulator, a host).
pub fn installed() -> Option<i64> {
    let path = std::env::current_exe().ok()?.with_file_name("embedded.mobileprovision");
    expires(&std::fs::read(path).ok()?)
}

/// The ExpirationDate of a profile, read from the plist inside its signature.
pub fn expires(profile: &[u8]) -> Option<i64> {
    let text = String::from_utf8_lossy(profile);
    let start = text.find("<?xml")?;
    let plist = &text[start..start + text[start..].find("</plist>")?];
    let after = &plist[plist.find("<key>ExpirationDate</key>")?..];
    iso_seconds(after.split("<date>").nth(1)?.split("</date>").next()?.trim())
}

/// "2026-12-17T10:20:30Z" as seconds since 1970 (plists keep dates in UTC).
pub fn iso_seconds(s: &str) -> Option<i64> {
    let (date, time) = s.trim_end_matches('Z').split_once('T')?;
    let num = |p: Option<&str>| p?.parse::<i64>().ok();
    let mut d = date.split('-');
    let (y, m, day) = (num(d.next())?, num(d.next())?, num(d.next())?);
    let mut t = time.split(':');
    let (h, min, sec) = (num(t.next())?, num(t.next())?, num(t.next()).unwrap_or(0));
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(0..24).contains(&h) || !(0..60).contains(&min) || !(0..=60).contains(&sec) {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + sec)
}

/// What is left, for the setup sheet: "6 days", "5 hours", "ran out".
pub fn left(expires: i64, now: i64) -> String {
    match expires - now {
        s if s <= 0 => "ran out".into(),
        s if s < 2 * 3600 => "1 hour".into(),
        s if s < 86_400 => format!("{} hours", s / 3600),
        s if s < 2 * 86_400 => "1 day".into(),
        s => format!("{} days", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_as_seconds() {
        assert_eq!(iso_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_seconds("2001-09-09T01:46:40Z"), Some(1_000_000_000));
        assert_eq!(iso_seconds("2038-01-19T03:14:07Z"), Some(i32::MAX as i64));
        assert_eq!(iso_seconds("2024-02-29T12:00:00Z"), Some(1_709_208_000), "a leap day");
        for bad in ["", "2026-13-01T00:00:00Z", "2026-12-10", "2026-12-10T25:00:00Z", "soon"] {
            assert_eq!(iso_seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_profiles_expiration_date_inside_its_signature() {
        let mut p = b"0\x82\x0b\xc1\x06\t*\x86H\x86\xf7\r\x01\x07\x02".to_vec();
        p.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>CreationDate</key><date>2026-12-10T10:00:00Z</date>");
        p.extend_from_slice(b"<key>ExpirationDate</key>\n\t<date>2001-09-09T01:46:40Z</date><key>Name</key><string>x</string></dict></plist>\xa0\x82\x0c");
        assert_eq!(expires(&p), Some(1_000_000_000));
        assert_eq!(expires(b"no plist here"), None);
        assert_eq!(expires(b"<?xml?><plist><key>Name</key></plist>"), None);
        assert_eq!(installed(), None, "a test binary has no profile beside it");
    }

    #[test]
    fn what_is_left_in_words() {
        let now = 1_000_000;
        assert_eq!(left(now + 6 * 86_400 + 5, now), "6 days");
        assert_eq!(left(now + 86_400 + 3600, now), "1 day");
        assert_eq!(left(now + 5 * 3600 + 59, now), "5 hours");
        assert_eq!(left(now + 600, now), "1 hour");
        assert_eq!(left(now - 1, now), "ran out");
    }
}
