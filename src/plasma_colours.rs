//! Plasma wears his colours (KDE; Sir, 2026-12-12: "make it so that the whole theme color of
//! KDE plasma adapts to JAIs theme"). The desktop's colour scheme follows the theme J.A.I. is
//! in: the scheme J.A.I.OS wore (`os_look::kde_scheme`: views his canvas, windows glass a
//! breath lighter, the selection one block of the accent with black lettering), written as
//! `JAI.colors` and put on through Plasma's own tool, so every Qt and GTK program takes it at
//! once. What Sir had before is kept beside it (`~/.config/jairc`) and comes back when he
//! switches this off.

use crate::pc_settings::{helper, kread, kwrite};
use serde_json::Value;
use std::sync::Mutex;
use tracing::{info, warn};

/// The scheme's name in System Settings' list, which is its file's.
const SCHEME: &str = "JAI";
/// Plasma's own tool for the scheme in use.
const TOOL: &str = "plasma-apply-colorscheme";
/// His file among KDE's and its group: the scheme and the accent Sir had.
const OWN: (&str, &str) = ("jairc", "Colours");

/// What Plasma has now, as its files say.
#[derive(Debug, Default, Clone)]
struct Has {
    /// The scheme in use and Sir's accent over it (kdeglobals).
    scheme: Option<String>,
    accent: Option<String>,
    /// The text of his scheme's file.
    file: Option<String>,
    /// What Sir had when J.A.I. took the colours over.
    scheme_before: Option<String>,
    accent_before: Option<String>,
}

/// One thing to do.
#[derive(Debug, PartialEq)]
enum Step {
    /// His scheme's file: written, or removed.
    File(Option<String>),
    /// A key of a KDE config file (file, group, key): written, or deleted.
    Key(&'static str, &'static str, &'static str, Option<String>),
    /// Plasma's tool with these arguments, and after it KDE's notices of the change (`told`).
    Tool(Vec<String>),
}

/// What makes Plasma wear `scheme` (the text of his scheme's file), or with None gives it back
/// what it wore, in order. Nothing when it is so already.
fn plan(scheme: Option<&str>, has: &Has) -> Vec<Step> {
    let own = |key, value: Option<String>| Step::Key(OWN.0, OWN.1, key, value);
    let accent = |value| Step::Key("kdeglobals", "General", "AccentColor", value);
    let tool = |args: &[&str]| Step::Tool(args.iter().map(|a| a.to_string()).collect());
    let worn = has.scheme.as_deref() == Some(SCHEME);
    let Some(scheme) = scheme else {
        // (Never taken: nothing of Sir's is touched. A scheme he chose by hand meanwhile stays.)
        let Some(before) = &has.scheme_before else { return Vec::new() };
        let mut steps = match &has.accent_before {
            kept if worn => vec![accent(kept.clone()), tool(&[before.as_str()])],
            // (Not worn, after a take-over that failed or a scheme of Sir's own since: the accent
            // J.A.I. took off comes back, and the tool lays it on at once where it reads the colour.)
            Some(kept) if has.accent.is_none() => [Some(accent(Some(kept.clone()))), hex(kept).map(|colour| tool(&["--accent-color", colour.as_str()]))].into_iter().flatten().collect(),
            _ => Vec::new(),
        };
        steps.extend([own("SchemeBefore", None), own("AccentBefore", None), Step::File(None)]);
        return steps;
    };
    let fresh = has.file.as_deref() != Some(scheme);
    let mut steps: Vec<Step> = fresh.then(|| Step::File(Some(scheme.to_string()))).into_iter().collect();
    if !worn {
        // What Sir had, for the day he switches this off. (Plasma's own scheme has no name written.)
        steps.push(own("SchemeBefore", Some(has.scheme.clone().unwrap_or_else(|| "BreezeLight".into()))));
        // (An accent taken off by a take-over that then failed is still the one kept.)
        if has.scheme_before.is_none() || has.accent.is_some() {
            steps.push(own("AccentBefore", has.accent.clone()));
        }
    }
    // No accent of Sir's over it: Plasma lays the accent it keeps over a scheme's selection at
    // seven tenths (his yellow came out an olive).
    if has.accent.is_some() {
        steps.push(accent(None));
    }
    if !worn {
        steps.push(tool(&[SCHEME]));
    } else if fresh || has.accent.is_some() {
        // (Named again, the scheme in use is not read again; asked for the scheme's own accent,
        // it is.)
        steps.push(tool(&["--accent-color", "transparent"]));
    }
    steps
}

/// His scheme's file among the user's colour schemes.
fn file() -> Option<std::path::PathBuf> {
    Some(crate::installer::data_home()?.join("color-schemes").join(format!("{SCHEME}.colors")))
}

/// A colour as Plasma's tool takes it ("#ffdd00"), from how its files keep one ("255,221,0").
fn hex(rgb: &str) -> Option<String> {
    let parts = rgb.split(',').map(|part| part.trim().parse::<u8>().ok()).collect::<Option<Vec<u8>>>()?;
    let [r, g, b] = parts[..] else { return None };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// (A key that cannot be read is an error, not a key that is not there: what Sir had is never
/// written over on a guess.)
async fn has() -> Result<Has, String> {
    Ok(Has {
        scheme: kread("kdeglobals", "General", "ColorScheme").await?,
        accent: kread("kdeglobals", "General", "AccentColor").await?,
        file: file().and_then(|f| std::fs::read_to_string(f).ok()),
        scheme_before: kread(OWN.0, OWN.1, "SchemeBefore").await?,
        accent_before: kread(OWN.0, OWN.1, "AccentBefore").await?,
    })
}

async fn carry_out(steps: Vec<Step>) -> Result<(), String> {
    for step in steps {
        match step {
            Step::File(text) => {
                let file = file().ok_or("no folder for programs' data")?;
                match text {
                    Some(text) => std::fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|_| std::fs::write(&file, text)).map_err(|e| format!("{}: {e}", file.display()))?,
                    None => drop(std::fs::remove_file(file)),
                }
            }
            Step::Key(file, group, key, value) => kwrite(file, group, key, &value.map_or(Value::Null, Value::String)).await?,
            Step::Tool(args) => {
                // (The tool has KWin hold the old picture for 300 ms before it blends to the new
                // colours. A blend begun here with no hold is the one it then finds running. Sir,
                // 2026-12-12: "It should be immediately applied after selecting a theme".)
                drop(crate::kde::blocking(|| crate::kde::call::<_, ()>("org.kde.KWin", "/org/kde/KWin/BlendChanges", "org.kde.KWin.BlendChanges", "start", &(0i32,))).await);
                drop(helper(TOOL, &args.iter().map(String::as_str).collect::<Vec<_>>()).await?);
                drop(crate::kde::blocking(told).await)
            }
        }
    }
    Ok(())
}

/// KDE's two notices that the colours changed, sent once the tool has written them.
/// The palette's: Qt's programs and the desktop portal read the colours again. The tool sends
/// it too, but before its colours are in the file (measured: 4 to 7 ms), and a program that
/// read at once kept the theme chosen before: Sir chose red and his programs turned blue
/// (2026-12-12: "my KDE plasma theme changes wrong").
/// A changed setting's: Plasma's GTK bridge writes GTK's colours (seen live: 0.2 s later);
/// asked for the accent alone, the tool sends none, and GTK's kept the theme of his start.
fn told() -> Result<(), String> {
    let bus = crate::kde::bus()?;
    // (KGlobalSettings' change of kind 0 is the palette's.)
    bus.emit_signal(None::<&str>, "/KGlobalSettings", "org.kde.KGlobalSettings", "notifyChange", &(0i32, 0i32)).map_err(|e| e.to_string())?;
    let changed = std::collections::HashMap::from([("General", vec![&b"ColorScheme"[..]])]);
    bus.emit_signal(None::<&str>, "/kdeglobals", "org.kde.kconfig.notify", "ConfigChanged", &(changed,)).map_err(|e| e.to_string())
}

/// What Plasma is to follow: whether it does, the theme's stored name, and how often themes had
/// been saved by then (`theme_store::saves`).
static ASKED: Mutex<Option<(bool, String, u64)>> = Mutex::new(None);

/// From the HUD's frame: Plasma wears theme `name` (`on`), or gets back what it wore. It acts
/// when one of the two changed, off the HUD's thread (Plasma's tool takes a moment), one change
/// after the other. Never from a test, a dry run or a scripted session: the desktop is Sir's.
pub fn follow(rt: &tokio::runtime::Handle, on: bool, name: &str) {
    if crate::platform::hands_off() || crate::live_self_tester::dry() || !crate::plasma::available() {
        return;
    }
    {
        let (mut asked, saves) = (ASKED.lock().unwrap_or_else(|e| e.into_inner()), crate::theme_store::saves());
        if asked.as_ref().is_some_and(|(was, of, then)| *was == on && of == name && *then == saves) {
            return;
        }
        *asked = Some((on, name.to_string(), saves));
    }
    rt.spawn(async {
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _one = ONE.lock().await;
        // (The newest wish, whichever change started this.)
        let Some((on, name, _)) = ASKED.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
        let scheme = on.then(|| crate::os_look::kde_scheme(&crate::theme_store::resolve(&name)));
        let done = async {
            let steps = plan(scheme.as_deref(), &has().await?);
            let any = !steps.is_empty();
            carry_out(steps).await.map(|()| any)
        };
        match done.await {
            Ok(false) => {}
            Ok(true) if on => info!("[THEME] Plasma wears {name}"),
            Ok(true) => info!("[THEME] Plasma has its own colours back"),
            Err(e) => warn!("[THEME] Plasma's colours stay as they are: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plasma takes his scheme once and keeps what Sir had, follows a new theme by the file
    /// and the tool reading it anew, does nothing while all is as asked, and gives back only
    /// what it took.
    #[test]
    fn plasma_wears_his_scheme_and_gives_sirs_back() {
        let own = |key, value: Option<&str>| Step::Key("jairc", "Colours", key, value.map(String::from));
        let accent = |value: Option<&str>| Step::Key("kdeglobals", "General", "AccentColor", value.map(String::from));
        let tool = |args: &[&str]| Step::Tool(args.iter().map(|a| a.to_string()).collect());
        let file = |text: &str| Step::File(Some(text.to_string()));
        // The first time: his file, what Sir had, no accent over it, the scheme by its name.
        let sirs = Has { scheme: Some("BreezeDark".into()), accent: Some("255,221,0".into()), ..Has::default() };
        assert_eq!(plan(Some("gold"), &sirs), [file("gold"), own("SchemeBefore", Some("BreezeDark")), own("AccentBefore", Some("255,221,0")), accent(None), tool(&["JAI"])]);
        // Worn: nothing to do. Another theme: the file, and the tool reads it anew.
        let worn = Has { scheme: Some("JAI".into()), accent: None, file: Some("gold".into()), scheme_before: Some("BreezeDark".into()), accent_before: Some("255,221,0".into()) };
        assert!(plan(Some("gold"), &worn).is_empty());
        assert_eq!(plan(Some("red"), &worn), [file("red"), tool(&["--accent-color", "transparent"])]);
        // An accent Sir set over it by hand goes, and the scheme is read again without it.
        assert_eq!(plan(Some("gold"), &Has { accent: Some("0,0,255".into()), ..worn.clone() }), [accent(None), tool(&["--accent-color", "transparent"])]);
        // Switched off: Sir's accent and scheme again, and nothing of his own left behind.
        let gone = [own("SchemeBefore", None), own("AccentBefore", None), Step::File(None)];
        assert_eq!(plan(None, &worn)[..2], [accent(Some("255,221,0")), tool(&["BreezeDark"])]);
        assert_eq!(plan(None, &worn)[2..], gone);
        // A scheme Sir chose by hand meanwhile stays as it is: the accent taken off comes back,
        // unless he set one since.
        let back = [accent(Some("255,221,0")), tool(&["--accent-color", "#ffdd00"])];
        let chosen = plan(None, &Has { scheme: Some("Emerald".into()), ..worn.clone() });
        assert_eq!((&chosen[..2], &chosen[2..]), (&back[..], &gone[..]));
        assert_eq!(plan(None, &Has { scheme: Some("Emerald".into()), accent: Some("0,0,255".into()), ..worn.clone() }), gone);
        assert_eq!((hex("61, 174, 233").as_deref(), hex("#ffdd00"), hex("1,2")), (Some("#3daee9"), None, None));
        // Never taken: switching it off touches nothing. A desktop with no scheme written goes
        // back to Plasma's own.
        assert!(plan(None, &sirs).is_empty());
        assert_eq!(plan(Some("gold"), &Has::default())[1], own("SchemeBefore", Some("BreezeLight")));
        // A take-over that failed after Sir's accent was taken off: tried again, his accent is
        // still the one kept.
        let failed = Has { scheme: Some("BreezeDark".into()), accent: None, ..worn.clone() };
        assert_eq!(plan(Some("gold"), &failed), [own("SchemeBefore", Some("BreezeDark")), tool(&["JAI"])]);
        // Switched off instead, it comes back all the same.
        assert_eq!(plan(None, &failed)[..2], back);
    }

    /// On Sir's real desktop: Plasma takes his scheme, a second theme by its file read anew,
    /// and has exactly what it had again afterwards.
    #[test]
    #[ignore = "changes Plasma's colour scheme and puts it back: JAI_REAL_COLOURS=1"]
    fn the_real_plasma_takes_his_colours_and_gets_its_own_back() {
        if std::env::var("JAI_REAL_COLOURS").is_err() {
            return eprintln!("skipped: set JAI_REAL_COLOURS=1 inside KDE Plasma");
        }
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let before = has().await.unwrap();
            assert!(before.scheme_before.is_none(), "J.A.I. has the colours now: switch \"Desktop in his colours\" off first");
            let scheme = |name: &str| crate::os_look::kde_scheme(&crate::theme_store::resolve(name));
            let (gold, mono) = (scheme("stark_gold"), scheme("mono"));
            assert_ne!(gold, mono);
            carry_out(plan(Some(&gold), &before)).await.unwrap();
            let worn = has().await.unwrap();
            assert_eq!((worn.scheme.as_deref(), &worn.accent, worn.file.as_deref()), (Some(SCHEME), &None, Some(gold.as_str())));
            assert_eq!((worn.scheme_before.as_deref(), &worn.accent_before), (Some(before.scheme.as_deref().unwrap_or("BreezeLight")), &before.accent));
            assert!(plan(Some(&gold), &worn).is_empty(), "worn: nothing left to do");
            carry_out(plan(Some(&mono), &worn)).await.unwrap();
            let other = has().await.unwrap();
            assert_eq!((other.scheme.as_deref(), other.file.as_deref(), &other.accent_before), (Some(SCHEME), Some(mono.as_str()), &before.accent));
            carry_out(plan(None, &other)).await.unwrap();
            let after = has().await.unwrap();
            assert_eq!(after.scheme.as_deref(), Some(before.scheme.as_deref().unwrap_or("BreezeLight")));
            assert_eq!((after.accent, after.file, after.scheme_before, after.accent_before), (before.accent, None, None, None));
        });
    }

    /// The accent the desktop portal tells: the highlight of its own palette, so what one of
    /// Qt's programs holds of the scheme.
    fn portal_accent() -> Option<[u8; 3]> {
        use zbus::zvariant::{OwnedValue, Value};
        let (portal, path) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop");
        let said: OwnedValue = crate::kde::call(portal, path, "org.freedesktop.portal.Settings", "ReadOne", &("org.freedesktop.appearance", "accent-color")).ok()?;
        let Value::Structure(colour) = &*said else { return None };
        let part = |i: usize| match colour.fields().get(i) {
            Some(Value::F64(of_one)) => Some((of_one * 255.0).round() as u8),
            _ => None,
        };
        Some([part(0)?, part(1)?, part(2)?])
    }

    /// On Sir's real desktop, while it wears his scheme: another theme is at once the one the
    /// portal tells, not the theme before it (3.20.2 and earlier: always one behind). Tried with
    /// his own scheme and its accent one step of green apart, which no eye can tell, and his
    /// own is put back before anything is judged.
    #[test]
    #[ignore = "changes Plasma's accent by one step of green and puts it back: JAI_REAL_COLOURS=1"]
    fn the_portal_tells_the_theme_just_put_on() {
        if std::env::var("JAI_REAL_COLOURS").is_err() {
            return eprintln!("skipped: set JAI_REAL_COLOURS=1 inside KDE Plasma");
        }
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            // (Told with nothing changed, every program reads the colours it has once more.)
            crate::kde::blocking(told).await.unwrap().unwrap();
            let worn = has().await.unwrap();
            let his = worn.file.clone().filter(|_| worn.scheme.as_deref() == Some(SCHEME)).expect("Plasma does not wear his scheme: switch \"Desktop in his colours\" on first");
            if worn.accent.is_some() {
                return eprintln!("skipped: an accent is set over his scheme, and following a theme would take it off");
            }
            // (The selection's ground is the accent the portal tells.)
            let accent = his.split("[Colors:Selection]").nth(1).and_then(|rest| rest.lines().find_map(|line| line.strip_prefix("BackgroundNormal="))).expect("his scheme has a selection");
            let rgb: Vec<u8> = accent.split(',').map(|part| part.trim().parse().unwrap()).collect();
            let (own, apart) = ([rgb[0], rgb[1], rgb[2]], [rgb[0], rgb[1] ^ 1, rgb[2]]);
            let other = his.replace(accent, &format!("{},{},{}", apart[0], apart[1], apart[2]));
            assert_ne!(other, his);
            // (The portal answers within milliseconds of the notice; a busy desktop gets seconds.)
            let tells = |colour: [u8; 3]| async move {
                for _ in 0..40 {
                    if crate::kde::blocking(portal_accent).await.ok().flatten() == Some(colour) {
                        return true;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                false
            };
            carry_out(plan(Some(&other), &worn)).await.unwrap();
            let followed = tells(apart).await;
            carry_out(plan(Some(&his), &has().await.unwrap())).await.unwrap();
            let back = tells(own).await;
            assert_eq!(has().await.unwrap().file.as_deref(), Some(his.as_str()), "his scheme is back as it was");
            assert!(followed, "the portal still told the colours before");
            assert!(back, "the portal did not take his own colours back");
        });
    }
}
