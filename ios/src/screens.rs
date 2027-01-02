//! The app's own pages, drawn with Apple's lists: rows in groups, with Apple's switches, sliders, menus and fields, under a bar with
//! a large title, and a swipe from the edge leads back. What stands on a page and what a touch does says `pages.rs`; what the PC
//! answers is asked here, as long as somebody looks at it.

use crate::alarms::{self, figures, Timer, ALARMS};
use crate::app::{after, bar, follows, kept, keeps, listens, mtm, on_main, PARTS};
use crate::pages::{adapts, enters, keys, lifted, page, sleeps_in, sources, Act, Id, Key, Know, Mark, Page, Part, Row, Sets, WORD};
use crate::{device, lockscreen, scan, talking, tones, touching, window};
use crate::wire::{Heard, Wire};
use base64::Engine;
use block2::RcBlock;
use dispatch2::MainThreadBound;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly, Message};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSAttributedString, NSData, NSDate, NSDateFormatter, NSDictionary, NSIndexPath, NSLocale, NSNumber, NSString, NSURL, NSUUID};
use objc2_ui_kit::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The gate, where nobody is logged in: in place of the bar's keys.
const GATE: &str = "gate";

/// What they wear: his colours, and as they are written (accent, deep, ink, canvas, alert).
#[derive(Clone)]
pub struct Look {
    pub accent: Retained<UIColor>,
    pub ink: Retained<UIColor>,
    pub muted: Retained<UIColor>,
    pub hex: [String; 5],
}

impl Look {
    fn of(colours: &Value) -> Option<Self> {
        let hex = ["accent", "deep", "ink", "void", "alert"].map(|name| colours[name].as_str().unwrap_or("").to_string());
        let ink = colour(&hex[2])?;
        Some(Self { accent: colour(&hex[0])?, muted: ink.colorWithAlphaComponent(0.55), ink, hex })
    }
    fn his() -> Self {
        Self::of(&json!({ "accent": "#ffd400", "deep": "#ff8a00", "ink": "#eef3f7", "void": "#000000", "alert": "#ff3b30" })).expect("five colours")
    }
    pub fn now() -> Self {
        stage(|s| s.look.clone()).unwrap_or_else(Self::his)
    }
}

struct Stage {
    /// The first page of each key of the bar that is the app's own.
    tops: Vec<(&'static str, Retained<UIViewController>)>,
    /// The pages below each of them.
    navs: [(&'static str, Retained<UINavigationController>); 6],
    /// So much of the left and of the bottom is the bar's; a window of his has the whole screen.
    edges: (f64, f64),
    full: bool,
    /// Everything of the app stands on this.
    root: Retained<UIView>,
    /// What is said for a moment, over everything.
    word: Option<Retained<UIView>>,
    /// The line to the TV, as long as its page is looked at.
    wire: Option<Arc<Wire>>,
    know: Know,
    /// When each address was asked last, since the page that wants it came up.
    asked: HashMap<String, Instant>,
    look: Look,
    /// The colours on the PC, and those of the theme picked on this device (`know.theme`).
    his: Value,
    mine: Value,
    shown: Option<&'static str>,
    /// Another app is in front: nobody looks at a page.
    behind: bool,
    /// How much room there was when everything was laid out last.
    laid: [f64; 6],
    /// When the PC was told last where the device is; and which rest it was whose end has been told.
    placed: Option<Instant>,
    rested: i64,
    /// He answered since somebody logged in; and how often in a row the PC knew nobody by the key that is kept here.
    greeted: bool,
    refused: u32,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

fn stage<R>(f: impl FnOnce(&mut Stage) -> R) -> Option<R> {
    STAGE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn text(of: &str) -> Retained<NSString> {
    NSString::from_str(of)
}

pub fn colour(hex: &str) -> Option<Retained<UIColor>> {
    let part = |n: usize| u8::from_str_radix(hex.get(n..n + 2)?, 16).ok().map(|v| f64::from(v) / 255.0);
    Some(UIColor::colorWithRed_green_blue_alpha(part(1)?, part(3)?, part(5)?, 1.0))
}

/// The faces of the app's own pages: what is read, the small wide headings, and the titles.
pub const BODY: &str = "Barlow-Medium";
const LABEL: &str = "Michroma-Regular";
const HEAD: &str = "Oxanium-SemiBold";

/// One of them, as large as Sir has text on this device.
pub fn face(name: &str, size: f64) -> Retained<UIFont> {
    let face = UIFont::fontWithName_size(&text(name), size).unwrap_or_else(|| UIFont::systemFontOfSize(size));
    // SAFETY: one of Apple's own names.
    UIFontMetrics::metricsForTextStyle(unsafe { UIFontTextStyleBody }).scaledFontForFont_maximumPointSize(&face, size * 1.6)
}

/// A pane of Apple's glass that gives way under a finger, as its own do; before iOS 26 a blurred one. `corner`: how round.
pub fn pane(corner: f64) -> Retained<UIVisualEffectView> {
    let glass = objc2::available!(ios = 26.0);
    let of: Retained<UIVisualEffect> = if glass {
        let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm());
        glass.setInteractive(true);
        Retained::into_super(glass)
    } else {
        Retained::into_super(UIBlurEffect::effectWithStyle(UIBlurEffectStyle::SystemThinMaterialDark, mtm()))
    };
    let pane = UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm()), Some(&of));
    if glass {
        pane.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
    } else {
        pane.layer().setCornerRadius(corner);
        pane.setClipsToBounds(true);
    }
    pane
}

/// The seconds of the day, by the device's own clock.
pub fn day_secs() -> f32 {
    // SAFETY: the C library's own clock, read into a place of its own.
    let at = unsafe {
        let (now, mut at) = (libc::time(std::ptr::null_mut()), std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&now, &mut at);
        at
    };
    let part = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.subsec_millis() as f32 / 1000.0);
    (at.tm_hour * 3600 + at.tm_min * 60 + at.tm_sec) as f32 + part
}

/// "Fri 8 Jan, 11:41", by the device's own clock.
fn day(at: i64) -> String {
    let writes = NSDateFormatter::new();
    writes.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&text("en_GB"))));
    writes.setDateFormat(Some(&text("EEE d MMM, HH:mm")));
    writes.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(at as f64)).to_string()
}

// ---- the stage they stand on ----

/// Brings the app's own pages onto `root`, under `under` (the bar). Nothing of them shows yet.
pub fn build(root: &UIViewController, under: &UIView, until: i64) {
    let pad = UIDevice::currentDevice(mtm()).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad;
    let name = if pad { "iPad" } else { "phone" };
    let _ = crate::wire::DEVICE.set(if pad { "iPad" } else { "iPhone" });
    let (his, mine, theme) = colours_kept();
    let look = Look::of(if theme.is_empty() { &his } else { &mine }).unwrap_or_else(Look::his);
    let know = Know { device: name.into(), at: name.into(), version: env!("CARGO_PKG_VERSION").into(), until, aloud: kept("aloud").is_none_or(|aloud| aloud != "no"), theme, day: Some(day), span: 300, here: alarms::rings_here(), timers: alarms::timers(), timer_sound: kept("timer_sound").unwrap_or_default(), ..Default::default() };
    let Some(all) = root.view() else { return };
    let nav = |first: &UIViewController| UINavigationController::initWithRootViewController(UINavigationController::alloc(mtm()), first);
    let navs = [("talk", nav(&talking::build(name))), ("touch", nav(&touching::build())), ("control", nav(&Screen::new(Id::Control))), ("alarm", nav(&Screen::new(Id::Alarms))), ("more", nav(&Screen::new(Id::More))), (GATE, nav(&Screen::new(Id::Gate)))];
    let tops: Vec<(&'static str, Retained<UIViewController>)> = navs.iter().map(|(name, nav)| (*name, Retained::into_super(nav.clone()))).collect();
    STAGE.with(|s| *s.borrow_mut() = Some(Stage { tops: tops.clone(), navs: navs.clone(), root: all.clone(), edges: (0.0, 0.0), full: false, word: None, wire: None, know, asked: HashMap::new(), look, his, mine, shown: None, behind: false, laid: [0.0; 6], placed: None, rested: 0, greeted: false, refused: 0 }));
    for (_, nav) in &navs {
        nav.navigationBar().setPrefersLargeTitles(true);
        dresses(nav);
    }
    for (_, top) in &tops {
        top.setOverrideUserInterfaceStyle(UIUserInterfaceStyle::Dark);
        let Some(view) = top.view() else { continue };
        root.addChildViewController(top);
        view.setFrame(all.bounds());
        view.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        view.setHidden(true);
        all.insertSubview_belowSubview(&view, under);
        top.didMoveToParentViewController(Some(root));
    }
}

/// The app is there: at him, or at the gate where nobody is logged in.
pub fn begins(known: bool) {
    if let Some(parts) = PARTS.get() {
        parts.hub.knows(Some(&at()), None, None);
    }
    talking::aloud(stage(|s| s.know.aloud) != Some(false));
    lies_over(Some(if known { "talk" } else { GATE }));
}

/// The colours the app wore last: the PC's, those picked on this device, and by which theme.
fn colours_kept() -> (Value, Value, String) {
    let of = |name: &str| kept(name).and_then(|is| serde_json::from_str::<Value>(&is).ok()).unwrap_or_default();
    (of("his_colours"), of("my_colours"), kept("theme").unwrap_or_default())
}

/// The bar's titles in his face, and everything that can be touched in his colour.
fn dresses(nav: &UINavigationController) {
    let Look { accent, ink, .. } = Look::now();
    let look = UINavigationBarAppearance::new(mtm());
    look.configureWithDefaultBackground();
    let edge = UINavigationBarAppearance::new(mtm());
    edge.configureWithTransparentBackground();
    for look in [&look, &edge] {
        let titles = |size: f64| {
            let face = UIFont::fontWithName_size(&text(HEAD), size).unwrap_or_else(|| UIFont::boldSystemFontOfSize(size));
            // SAFETY: a font and a colour are what these names stand for.
            unsafe { NSDictionary::from_retained_objects(&[NSFontAttributeName, NSForegroundColorAttributeName], &[Retained::cast_unchecked::<AnyObject>(face), Retained::cast_unchecked(ink.clone())]) }
        };
        // SAFETY: as above.
        unsafe {
            look.setTitleTextAttributes(&titles(18.0));
            look.setLargeTitleTextAttributes(&titles(33.0));
        }
    }
    let bar = nav.navigationBar();
    bar.setStandardAppearance(&look);
    bar.setScrollEdgeAppearance(Some(&edge));
    if let Some(view) = nav.view() {
        // SAFETY: a plain colour.
        unsafe { view.setTintColor(Some(&accent)) };
    }
}

/// Everything wears the colours of now: those of the theme picked on this device, else the PC's.
fn dressed() {
    let worn = stage(|s| {
        let look = Look::of(if s.know.theme.is_empty() { &s.his } else { &s.mine }).filter(|look| look.hex != s.look.hex)?;
        s.look = look;
        Some(s.navs.clone())
    });
    if let Some(Some(navs)) = worn {
        navs.iter().for_each(|(_, nav)| dresses(nav));
        each(Screen::draws);
        talking::dresses();
        touching::dresses();
        bars();
        alarms::recolours();
    }
}

/// The bar as it is to stand now: at the bottom, or on a wide screen at the side; and every page keeps clear of it.
fn bars() {
    let Some((keys, at, side, tint)) = stage(|s| {
        let size = s.root.bounds().size;
        (keys(&s.know), s.shown.filter(|at| *at != GATE), size.width >= 640.0 || size.width >= 560.0 && size.height <= 480.0, s.look.accent.clone())
    }) else { return };
    if let Some(edges) = bar(&keys, at, side, &tint) {
        stage(|s| s.edges = edges);
        clears();
    }
}

/// The screen was laid out: turned, shared with another app, or for the first time.
pub fn laid() {
    let anew = stage(|s| {
        let (size, free) = (s.root.bounds().size, s.root.safeAreaInsets());
        let now = [size.width, size.height, free.top, free.left, free.bottom, free.right];
        std::mem::replace(&mut s.laid, now) != now
    });
    if anew == Some(true) {
        bars();
    }
}

/// What the PC said of itself changes more than the page one looks at: his colours, the keys of the bar, and what he waits for.
fn stood(said: &Value) {
    let known = stage(|s| {
        let were = keys(&s.know);
        s.know.said.insert(STATE.into(), said.clone());
        let colours = &said["core"]["colours"];
        if said["inside"] != true && colours.is_object() && s.his != *colours {
            s.his = colours.clone();
            keeps("his_colours", &colours.to_string());
        }
        (keys(&s.know) != were, std::mem::replace(&mut s.greeted, true))
    });
    dressed();
    if stage(|s| s.know.listens) == Some(true) {
        on_the_lock_screen(&said["music"]);
    }
    if let Some(parts) = PARTS.get() {
        parts.hub.knows(None, None, Some(said["sounds"].as_u64().unwrap_or(0)));
    }
    match known {
        Some((_, false)) => {
            bars();
            follows(true);
        }
        Some((true, _)) => {
            if stage(|s| s.shown.is_some_and(|at| at != GATE && !keys(&s.know).iter().any(|(key, _)| *key == at))) == Some(true) {
                lies_over(Some("talk"));
            }
            bars();
        }
        _ => {}
    }
}

/// The song whose sound plays here, where the phone is locked.
fn on_the_lock_screen(song: &Value) {
    thread_local! {
        /// Its title, and when its cover was asked for.
        static LAST: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
    }
    let of = |name: &str| song[name].as_str().unwrap_or("").to_string();
    let (title, number) = (of("title"), |name: &str| song[name].as_f64().unwrap_or(0.0));
    let plays = PARTS.get().is_some_and(|parts| parts.sound.song((!title.is_empty()).then_some(song["playing"] == true)));
    lockscreen::shows(&lockscreen::Song { title: title.clone(), artist: of("artist"), at: number("position"), long: number("length"), plays });
    // (Its cover, as soon as the PC has one. One that comes when another song stands there is too late.)
    let asked = |title: &str| LAST.with_borrow(|last| last.as_ref().filter(|(of, _)| of == title).map(|(_, at)| *at));
    if title.is_empty() || lockscreen::has_cover(&title) || asked(&title).is_some_and(|at| at.elapsed() < Duration::from_secs(15)) {
        return;
    }
    LAST.set(Some((title.clone(), Instant::now())));
    cover_of(&title.clone(), move |cover| {
        if asked(&title).is_some() {
            lockscreen::covers(&title, cover);
        }
    });
}

/// Somebody logged in: to him.
fn logged_in() {
    stage(|s| {
        (s.know.asked, s.greeted, s.refused) = (false, false, 0);
        s.know.note.clear();
    });
    each(Screen::empties);
    lies_over(Some("talk"));
    crate::app::warn_before_the_end();
}

/// Nobody is logged in any more: nothing that was said, seen or listened to stays behind, and the gate says why.
pub fn logged_out(why: &str) {
    if let Some(parts) = PARTS.get() {
        parts.hub.hush();
        let _ = std::thread::Builder::new().name("ear".into()).spawn(|| PARTS.get().map(|parts| parts.hub.ear(false)));
    }
    listens(false);
    follows(false);
    talking::forgets();
    let navs = stage(|s| {
        s.know.said.clear();
        (s.greeted, s.know.place) = (false, Value::Null);
        s.navs.clone()
    });
    for (_, nav) in navs.iter().flatten() {
        nav.popToRootViewControllerAnimated(false);
    }
    lies_over(Some(GATE));
    notes(why);
}

/// Where the device is goes to the PC, no more often than every so many seconds.
fn sends_place(every: u64) {
    let place = stage(|s| {
        let due = s.greeted && s.know.place.is_object() && s.placed.is_none_or(|at| at.elapsed() >= Duration::from_secs(every));
        due.then(|| {
            s.placed = Some(Instant::now());
            s.know.place.to_string()
        })
    });
    if let Some(Some(place)) = place {
        with_the_pc(move |pc| pc.ask("POST", "/api/location", Some(("application/json", place.as_bytes())), Duration::from_secs(15)).ok().map(|_| Value::Null), |_| {});
    }
}

/// A code was read.
pub fn scanned(value: &str, kind: &str) {
    notes(&format!("Read: {value}"));
    posts("/api/scan", json!({ "kind": "code", "value": value, "format": kind }), "", Id::Scan);
}

/// The scanner opens, as if its key had been touched there.
pub fn scans(what: Act) {
    lies_over(Some("more"));
    if let Some(Some(nav)) = stage(|s| s.nav()) {
        nav.popToRootViewControllerAnimated(false);
        nav.pushViewController_animated(&Screen::new(Id::Scan), true);
    }
    after(600, move || each(|screen| if screen.ivars().id == Id::Scan { screen.does(what.clone()) }));
}

/// Every page keeps clear of the bar, where it shows.
fn clears() {
    let Some((navs, (left, bottom))) = stage(|s| (s.navs.clone(), if s.full { (0.0, 0.0) } else { s.edges })) else { return };
    navs.iter().for_each(|(_, nav)| nav.setAdditionalSafeAreaInsets(UIEdgeInsets { top: 0.0, left, bottom, right: 0.0 }));
}

/// A window of his has the whole screen, or gives it back.
pub fn full(is: bool) {
    stage(|s| s.full = is);
    crate::app::full(is);
    clears();
}

/// The Talk page is the one that is looked at.
pub fn on_talk() -> bool {
    stage(|s| s.shown) == Some(Some("talk"))
}

/// What this device is, as the PC's routes call it.
pub fn at() -> String {
    stage(|s| s.know.at.clone()).unwrap_or_default()
}

/// To the Talk page, with words to go on with.
pub fn writes(words: &str) {
    window::closes();
    lies_over(Some("talk"));
    talking::write(words);
}

/// A key of the bar was touched. The key of the page one is on leads to its top.
pub fn goes(key: &'static str) {
    if let Some(Some(nav)) = stage(|s| (s.shown == Some(key)).then(|| s.nav()).flatten()) {
        nav.popToRootViewControllerAnimated(true);
    }
    lies_over(Some(key));
}

pub fn lies_over(which: Option<&'static str>) {
    if stage(|s| s.shown != which) == Some(true) {
        window::closes();
    }
    let Some((tops, was)) = stage(|s| (s.tops.clone(), std::mem::replace(&mut s.shown, which))) else { return };
    if was == which {
        return;
    }
    for (name, top) in &tops {
        if let Some(view) = top.view() {
            view.setHidden(Some(*name) != which);
        }
    }
    touching::seen(which == Some("touch"));
    // (He is drawn where he stands: large on the Talk page, small on the others, and not at all over the pane for the fingers.)
    talking::seen(false);
    if let Some(Some(top)) = stage(|s| s.nav()?.topViewController()) {
        if let Some(top) = top.downcast_ref::<Screen>() {
            top.hosts();
        } else if which == Some("talk") {
            talking::hosts(None);
        }
    }
    wired();
    bars();
    if which.is_some() {
        stage(|s| s.asked.clear());
        pulse();
    }
}

impl Stage {
    /// The pages one is on, below a key of the bar.
    fn nav(&self) -> Option<Retained<UINavigationController>> {
        self.navs.iter().find(|(name, _)| Some(*name) == self.shown).map(|(_, nav)| nav.clone())
    }
}

/// The line to the TV stands while its page is looked at, and no longer: every key of the remote goes over it, and the TV says over
/// it how it is.
fn wired() {
    let change = stage(|s| {
        let wanted = s.shown == Some("control") && s.know.part == Part::Tv && !s.know.alone() && !s.behind;
        match (wanted, s.wire.is_some()) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    });
    match change {
        Some(Some(true)) => {
            let Some(door) = PARTS.get().map(|parts| parts.door.address()) else { return };
            let wire = Wire::opens(&door, "/api/touch?tv=1", |heard| on_main(move || over_it(heard)));
            stage(|s| s.wire = Some(wire));
        }
        Some(Some(false)) => {
            if let Some(Some(wire)) = stage(|s| s.wire.take()) {
                wire.shuts();
            }
        }
        _ => {}
    }
}

fn over_it(heard: Heard) {
    match heard {
        Heard::Open => _ = stage(|s| s.know.wired = true),
        Heard::Words(words) => {
            if let Some(note) = words["note"].as_str() {
                toast(note);
            }
            stage(|s| {
                if words["state"].is_object() {
                    s.know.tv = words["state"].clone();
                }
                // (It did what it was told, or said why not.)
                if s.know.turns.is_some_and(|on| words["note"].is_string() || s.know.tv["on"] == on) {
                    s.know.turns = None;
                }
            });
        }
        Heard::Bytes(_) => {}
        Heard::Shut => {
            stage(|s| (s.wire, s.know.wired, s.know.tv) = (None, false, Value::Null));
            after(1500, wired);
        }
    }
    each(Screen::sees);
}

/// Says that to the TV (false: no line to the PC).
fn to_the_tv(what: Value) -> bool {
    let went = stage(|s| s.wire.as_ref().is_some_and(|wire| wire.tells(&json!({ "tv": what })))) == Some(true);
    if !went {
        toast("No connection to the PC");
    }
    went
}

/// What he says of an order stands over the page for a moment, on a pane of glass.
pub fn toast(what: &str) {
    if what.trim().is_empty() {
        return;
    }
    let Some((root, old, look, low)) = stage(|s| (s.root.clone(), s.word.take(), s.look.clone(), s.tops.first().map_or(0.0, |(_, top)| top.additionalSafeAreaInsets().bottom))) else { return };
    if let Some(old) = old {
        old.removeFromSuperview();
    }
    let (all, free) = (root.frame().size, root.safeAreaInsets());
    let says = UILabel::new(mtm());
    says.setText(Some(&text(what)));
    says.setNumberOfLines(4);
    says.setTextAlignment(NSTextAlignment::Center);
    // SAFETY: a plain colour, and a face.
    unsafe {
        says.setTextColor(Some(&look.ink));
        says.setFont(Some(&face(BODY, 16.0)));
    }
    let room = says.sizeThatFits(CGSize::new((all.width - 88.0).min(460.0), 120.0));
    let pane = pane(24.0);
    let size = CGSize::new(room.width + 40.0, room.height + 26.0);
    pane.setFrame(CGRect::new(CGPoint::new((all.width - size.width) / 2.0, all.height - free.bottom - low - size.height - 14.0), size));
    says.setFrame(CGRect::new(CGPoint::new(20.0, 13.0), room));
    pane.contentView().addSubview(&says);
    pane.setUserInteractionEnabled(false);
    pane.setAlpha(0.0);
    root.addSubview(&pane);
    let this: Retained<UIView> = Retained::into_super(pane);
    let comes = this.clone();
    UIView::animateWithDuration_animations(0.2, &RcBlock::new(move || comes.setAlpha(1.0)), mtm());
    stage(|s| s.word = Some(this));
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mine = LAST.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    after(4500, move || {
        if LAST.load(std::sync::atomic::Ordering::Acquire) == mine {
            if let Some(Some(old)) = stage(|s| s.word.take()) {
                old.removeFromSuperview();
            }
        }
    });
}

/// An order of his, carried out where it was touched: what he says of it stands there for a moment, and a window of his that goes
/// with it opens.
pub fn orders(what: String) {
    // (Its sound may be paused here, from the lock screen.)
    if what == "Resume the music" {
        crate::app::holds(Some(false));
    }
    let at = stage(|s| s.know.at.clone()).unwrap_or_default();
    with_the_pc(
        move |pc| {
            let (_, body) = pc.ask("POST", "/api/chat", Some(("application/json", json!({ "text": what, "views": true, "at": at }).to_string().as_bytes())), Duration::from_secs(190)).ok()?;
            serde_json::from_slice(&body).ok()
        },
        |said| {
            let said = said.unwrap_or_else(|| json!({ "error": "No connection to the PC" }));
            let of = |name: &str| said[name].as_str().filter(|text| !text.trim().is_empty());
            toast(of("reply").or(of("error")).or(of("did")).unwrap_or("Done."));
            if let Some(id) = said["view"]["id"].as_str() {
                window(id, said["view"]["title"].as_str().unwrap_or(""));
            }
            anew(STATE);
        },
    );
}

const STATE: &str = "/api/state";

/// A window of his opens here, over the page that is looked at.
pub fn window(id: &str, title: &str) {
    if let Some(Some(nav)) = stage(|s| s.nav().filter(|_| s.shown != Some(GATE))) {
        window::opens(&nav, id, title);
    }
}

/// What the app's own parts tell (`Hub`).
pub fn told(what: &Value) {
    talking::told(what);
    let news = stage(|s| {
        let (know, mut news) = (&mut s.know, false);
        // (One message may hold several of them.)
        if let Some([have, all]) = what["along"].as_array().map(|a| [a[0].as_u64().unwrap_or(0), a[1].as_u64().unwrap_or(0)]) {
            (know.along, news) = ((have, all), true);
        }
        if what["place"].is_object() {
            (know.place, news) = (what["place"].clone(), true);
        }
        if let Some(radio) = what["radio"].as_bool() {
            (know.listens, news) = (radio, true);
            lockscreen::keys(radio);
        }
        news
    });
    if let Some(note) = what["note"].as_str() {
        toast(note);
    }
    if news == Some(true) {
        sends_place(3);
        each(Screen::sees);
    }
}

fn each(does: impl Fn(&Screen)) {
    let all: Vec<_> = stage(|s| s.navs.iter().flat_map(|(_, nav)| nav.viewControllers().to_vec()).collect()).unwrap_or_default();
    all.iter().filter_map(|one| one.downcast_ref::<Screen>()).for_each(does);
}

// ---- what the PC says ----

/// Asks what the page on top is made from, as often as it wants it, for as long as it is looked at.
fn pulse() {
    let due = stage(|s| {
        // (The Talk page needs what every page does: how he is.)
        let id = match s.nav() {
            Some(nav) => nav.topViewController()?.downcast_ref::<Screen>().map_or(Id::More, |screen| screen.ivars().id.clone()),
            None => return None,
        };
        // (At the gate only where a key is kept that was good before: it may be again. Behind another app he is asked now and then how he
        // is, for the sounds he waits for, and nothing else.)
        let gate = s.shown == Some(GATE);
        if gate && PARTS.get().is_none_or(|parts| parts.places.key().is_empty()) {
            return None;
        }
        let rests = gate || s.behind;
        // (It is asked of the phone's sound service: only where it is shown.)
        if id == Id::Control {
            s.know.own = crate::sound::others_play();
        }
        (s.know.now, s.know.today) = today();
        let over = s.know.state_of_rest().filter(|until| *until <= s.know.now && std::mem::replace(&mut s.rested, *until) != *until);
        over.inspect(|_| (0..3).for_each(|n| after(n * 260, device::tap)));
        let now = Instant::now();
        let all = sources(&id, &s.know).into_iter().filter(|(path, _)| !rests || path == STATE).map(|(path, every)| (path, if !rests { every } else if s.know.listens { 5 } else { 20 }));
        let due: Vec<String> = all.filter(|(path, every)| s.asked.get(path).is_none_or(|at| *every > 0 && now.duration_since(*at) >= Duration::from_secs(*every))).map(|(path, _)| path).collect();
        due.iter().for_each(|path| _ = s.asked.insert(path.clone(), now));
        Some((due, id == Id::Workout, rests))
    });
    let Some(Some((due, runs, rests))) = due else { return };
    due.into_iter().for_each(asks);
    each(Screen::ticks);
    // (A rest runs down.)
    if runs {
        each(Screen::sees);
    }
    if !rests {
        sends_place(8);
    }
    static RUNS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !RUNS.swap(true, std::sync::atomic::Ordering::AcqRel) {
        after(500, || {
            RUNS.store(false, std::sync::atomic::Ordering::Release);
            pulse();
        });
    }
}

/// The PC, or J.A.I. inside the app where it is gone: through the app's own door.
pub struct Pc(String);

impl Pc {
    pub fn ask(&self, method: &str, path: &str, body: Option<(&str, &[u8])>, within: Duration) -> Result<(u16, Vec<u8>), String> {
        crate::wire::ask(&self.0, method, path, body, within)
    }
}

/// On a thread of its own: to this PC, and back with what it said (None: nothing came).
pub fn with_the_pc(does: impl FnOnce(&Pc) -> Option<Value> + Send + 'static, then: impl FnOnce(Option<Value>) + Send + 'static) {
    let _ = std::thread::Builder::new().name("page".into()).stack_size(512 * 1024).spawn(move || {
        let said = PARTS.get().and_then(|parts| does(&Pc(parts.door.address())));
        on_main(move || then(said));
    });
}

fn asks(path: String) {
    // (What he says of his alarms the phone rings with, whoever looks at them.)
    if path == ALARMS {
        std::thread::spawn(|| alarms::looks(false));
        return;
    }
    let is_state = path == "/api/state";
    let music = stage(|s| s.shown == Some("control") || s.know.listens) == Some(true);
    let real = if is_state { format!("/api/state?since={}&at={}{}", talking::since(), stage(|s| s.know.at.clone()).unwrap_or_default(), if music { "&music=1" } else { "" }) } else { path.clone() };
    with_the_pc(
        move |pc| {
            let (status, body) = pc.ask("GET", &real, None, Duration::from_secs(8)).ok()?;
            match status {
                200 => serde_json::from_slice(&body).ok(),
                403 if is_state => Some(Value::Null),
                _ => None,
            }
        },
        move |mut said| {
            // (Where the song was not asked for it stays as it was known last: the Control page opens with it.)
            if let Some(said) = said.as_mut().filter(|said| is_state && !music && said.is_object()) {
                for what in ["music", "playlists"] {
                    said[what] = stage(|s| s.know.said.get(STATE).map(|was| was[what].clone())).flatten().unwrap_or_default();
                }
            }
            if is_state {
                let gate = stage(|s| s.shown) == Some(Some(GATE));
                // (A key no longer known: logged out on the PC, or the account is gone. Once is no proof: he may just be starting.)
                if said == Some(Value::Null) {
                    let often = stage(|s| {
                        s.refused += 1;
                        s.refused
                    });
                    if !gate && often >= Some(3) {
                        logged_out("Logged out.");
                    }
                    return;
                }
                if gate {
                    // (It holds after all. What was asked before somebody logged out finds no key.)
                    if said.is_some() && PARTS.get().is_some_and(|parts| !parts.places.key().is_empty()) {
                        logged_in();
                    }
                    return;
                }
                if said.is_some() {
                    stage(|s| s.refused = 0);
                }
                talking::state(said.as_ref());
                said.iter().for_each(stood);
            }
            match said {
                Some(said) => {
                    stage(|s| _ = s.know.said.insert(path, said));
                    each(Screen::sees);
                }
                // (What a page asks once is asked again where nothing came.)
                None if !is_state => after(3000, move || _ = stage(|s| s.asked.remove(&path))),
                None => {}
            }
        },
    );
}

/// The app is looked at again, or no longer: the lines of its pages stand only while it is, and then everything is asked at once.
pub fn awake(is: bool) {
    if !is {
        // (Where he was before is not where he is when he opens it again: "remember where I parked".)
        stage(|s| s.know.place = Value::Null);
    }
    let touch = stage(|s| {
        s.behind = !is;
        s.asked.clear();
        s.shown == Some("touch")
    });
    window::awake(is);
    touching::seen(is && touch == Some(true));
    wired();
    if is {
        pulse();
    }
}

/// What is made from `path` is asked again, now.
fn anew(path: &str) {
    if !path.is_empty() {
        stage(|s| s.asked.retain(|asked, _| !asked.starts_with(path)));
        pulse();
    }
}

fn posts(path: &'static str, body: Value, again: &'static str, from: Id) {
    posts_then(path, move || body, again, from, || {});
}

/// … with what is made only there, on a thread of its own; `done`: once the PC has it.
fn posts_then(path: &'static str, makes: impl FnOnce() -> Value + Send + 'static, again: &'static str, from: Id, done: impl FnOnce() + Send + 'static) {
    with_the_pc(
        move |pc| {
            let said = pc.ask("POST", path, Some(("application/json", makes().to_string().as_bytes())), Duration::from_secs(60));
            Some(match said {
                Ok((status, body)) => {
                    let mut said: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
                    if status >= 400 && !said["error"].is_string() {
                        said["error"] = json!("That did not reach the PC.");
                    }
                    said
                }
                Err(why) => json!({ "error": why }),
            })
        },
        move |said| {
            let said = said.unwrap_or_else(|| json!({ "error": "That did not reach the PC." }));
            let wrong = said["error"].as_str().map(str::to_string);
            if wrong.is_none() {
                done();
            }
            match (&from, &wrong) {
                // (What it has to say stands on the page itself.)
                (Id::Password, None) => {
                    if let Some(Some(nav)) = stage(|s| s.nav()) {
                        nav.popViewControllerAnimated(true);
                    }
                    toast("Your password is changed.");
                }
                (Id::Workout, None) => notes(if said["result"]["new_personal_record"] == true { "A new best of yours." } else { "Saved." }),
                (Id::Password | Id::Send | Id::Scan | Id::Workout, _) => notes(wrong.as_deref().or(said["message"].as_str()).unwrap_or("Done.")),
                (_, Some(why)) => {
                    says(why);
                    // (A setting the PC did not take stands as it is there.)
                    if from == Id::Settings {
                        anew("/api/settings");
                    }
                }
                _ => {}
            }
            if path == PHONE_APP {
                after(900, move || anew(again));
            } else {
                anew(again);
            }
        },
    );
}

/// What somebody else asked for shows on the pages too.
pub fn heard(path: &str, said: Value) {
    stage(|s| _ = s.know.said.insert(path.into(), said));
    each(Screen::sees);
}

/// Whether the device lets him ring.
pub fn rings(may: &str) {
    stage(|s| s.know.rings = may.into());
    each(Screen::sees);
}

/// The timers are others than before, or one is over.
pub fn timed() {
    let all: Vec<Timer> = alarms::timers().into_iter().filter(|timer| timer.left(alarms::now()) > 0).collect();
    stage(|s| (s.know.timers, s.know.ringing) = (all, alarms::ring()));
    each(Screen::sees);
}

/// His colour, for what Apple draws: "ffd400". (As it is kept, so that it is right also where the phone wakes the app for a moment and no
/// page stands.)
pub fn accent() -> String {
    let (his, mine, theme) = colours_kept();
    let of = if theme.is_empty() { his } else { mine };
    of["accent"].as_str().and_then(|hex| hex.strip_prefix('#')).filter(|hex| hex.len() == 6).unwrap_or("ffd400").to_lowercase()
}

/// Something becomes of his alarms: he is told, the list shows it, and the phone rings with it. `done`: once he has it.
fn alarmed(what: Value, done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let said: Option<Value> = alarms::ask("POST", Some(&what)).ok().filter(|(status, _)| *status == 200).and_then(|(_, body)| serde_json::from_slice(&body).ok());
        let wrong = match &said {
            None => Some("He doesn't answer just now, so nothing was changed.".to_string()),
            Some(said) => said["error"].as_str().map(str::to_string),
        };
        let shown = said.clone();
        on_main(move || {
            shown.into_iter().for_each(|shown| heard(ALARMS, shown));
            match wrong {
                Some(why) => says(&why),
                None => done(),
            }
        });
        said.iter().for_each(|said| _ = alarms::takes(said));
    });
}

/// What stands under an alarm that is swiped aside: the key that takes it away.
fn swipes(key: String) -> Retained<UISwipeActionsConfiguration> {
    let goes = RcBlock::new(move |_: NonNull<UIContextualAction>, _: NonNull<UIView>, done: NonNull<block2::DynBlock<dyn Fn(Bool)>>| {
        alarmed(json!({ "do": "gone", "key": key }), || {});
        // SAFETY: Apple's own block, which stands while this runs.
        unsafe { done.as_ref() }.call((Bool::YES,));
    });
    // SAFETY: the block stays with the key.
    let gone = unsafe { UIContextualAction::contextualActionWithStyle_title_handler(UIContextualActionStyle::Destructive, Some(&text("Delete")), RcBlock::as_ptr(&goes), mtm()) };
    UISwipeActionsConfiguration::configurationWithActions(&NSArray::from_retained_slice(&[gone]), mtm())
}

/// For a picture: the first of the alarms, or a new one's sounds; and the timers.
#[cfg(feature = "demo")]
pub fn alarm_example(what: &str) {
    goes("alarm");
    let what = what.to_string();
    after(1500, move || {
        each(|screen| if screen.ivars().id == Id::Alarms { screen.does(if what == "timers" { Act::Clocks(true) } else { Act::Alarm(if what == "adaptive" { "e" } else { "a" }.into()) }) });
        if what == "tones" {
            after(900, || each(|screen| if screen.ivars().id == Id::Alarm { screen.does(Act::Opens(Id::Tones)) }));
        }
    });
}

/// Back from the page of one alarm to the list.
fn back_from(id: Id) {
    if let Some(Some(nav)) = stage(|s| s.nav()) {
        if nav.topViewController().and_then(|top| top.downcast::<Screen>().ok()).is_some_and(|screen| screen.ivars().id == id) {
            nav.popViewControllerAnimated(true);
        }
    }
}

/// They ring with this from now on: the timers, or the alarm that is looked at.
fn sounds_with(file: String) {
    if stage(|s| s.know.timing) == Some(true) {
        keeps("timer_sound", &file);
        stage(|s| s.know.timer_sound = file);
    } else {
        stage(|s| s.know.alarm["sound"] = json!(file));
    }
    stage(|s| s.know.tones = tones::known());
    each(Screen::sees);
}

const PHONE_APP: &str = "/api/phone/app";

fn notes(text: &str) {
    stage(|s| s.know.note = text.to_string());
    each(Screen::sees);
}

/// A page of somebody else's, in the phone's browser.
pub fn opens_link(link: &str) {
    if let Some(url) = NSURL::URLWithString(&text(link)) {
        // SAFETY: an address, and nothing that is waited for.
        unsafe { UIApplication::sharedApplication(mtm()).openURL_options_completionHandler(&url, &NSDictionary::new(), None) };
    }
}

/// What could not be done is said.
fn complains() -> device::Done {
    Box::new(|ok, why| if !ok { on_main(move || says(&capital(&why))) })
}

/// "no timer runs there." as a sentence of its own.
fn capital(what: &str) -> String {
    what.chars().next().map(|first| first.to_uppercase().to_string() + &what[first.len_utf8()..]).unwrap_or_default()
}

/// A word to Sir over the page.
pub fn says(what: &str) {
    let Some(Some(nav)) = stage(|s| s.nav().map(Retained::into_super).or_else(|| s.tops.first().map(|(_, top)| top.clone()))) else { return };
    let word = UIAlertController::alertControllerWithTitle_message_preferredStyle(None, Some(&text(what)), UIAlertControllerStyle::Alert, mtm());
    word.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&text("OK")), UIAlertActionStyle::Default, None, mtm()));
    nav.presentViewController_animated_completion(&word, true, None);
}

/// Something was set: kept here at once, and told to whom it belongs.
fn set(sets: &Sets, to: Value) {
    match sets {
        Sets::His(name) => {
            stage(|s| s.know.sets(name, &to));
            posts("/api/settings", json!({ "name": name, "value": to }), "", Id::Settings);
        }
        Sets::Aloud => {
            stage(|s| s.know.aloud = to == true);
            talking::aloud(to == true);
            if let Some(parts) = PARTS.get() {
                parts.hub.knows(None, Some(to == true), None);
            }
        }
        Sets::Listens => {
            stage(|s| s.know.listens = to == true);
            listens(to == true);
        }
        Sets::Here(_) => {}
        Sets::Alarm(key) => {
            stage(|s| {
                let list = s.know.said.get_mut(ALARMS).and_then(|all| all["alarms"].as_array_mut());
                list.into_iter().flatten().filter(|a| a["key"] == key.as_str()).for_each(|a| a["on"] = to.clone());
            });
            alarmed(json!({ "do": if to == true { "on" } else { "off" }, "key": key }), || {});
        }
        Sets::Of("snooze") => _ = stage(|s| s.know.alarm["snooze"] = json!(to.as_str().and_then(|n| n.parse::<u64>().ok()).unwrap_or(9))),
        Sets::Of(name) => _ = stage(|s| s.know.alarm[*name] = to),
        Sets::RingsHere => {
            keeps("rings", if to == true { "yes" } else { "no" });
            stage(|s| s.know.here = to == true);
            std::thread::spawn(|| alarms::looks(false));
        }
    }
}

// ---- one page ----

pub struct Of {
    id: Id,
    page: RefCell<Page>,
    /// What stands in the page's own fields.
    typed: RefCell<HashMap<&'static str, String>>,
    /// A field has the keyboard: the list stays as it is meanwhile.
    types: Cell<bool>,
    /// The bar that shows how far the song is, its two figures, and where that song was when.
    song: RefCell<Option<(Retained<UIProgressView>, Retained<UILabel>, Instant)>>,
    /// The figures of the timers that run on this page.
    counts: RefCell<Vec<(Retained<UILabel>, Timer)>>,
    /// Of the photo that is being picked only the text goes to the PC.
    words: Cell<bool>,
    /// A key that is held, and how often it was pressed by itself.
    held: Cell<Option<(isize, u32)>>,
    /// Where he stands on this page: small in its corner, large at the top of the settings. A touch leads to where he is talked to.
    orb: Retained<UIButton>,
}

define_class!(
    // SAFETY: one of Apple's lists, which answers one of its questions in its own way.
    #[unsafe(super(UITableView))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiKeys"]
    #[ivars = ()]
    /// A list full of keys: each lights up as soon as a finger is on it, and lets go where that finger moves the list instead.
    struct Keys;

    impl Keys {
        #[unsafe(method(touchesShouldCancelInContentView:))]
        fn lets_go(&self, _of: &UIView) -> bool {
            true
        }
    }
);

define_class!(
    // SAFETY: one of Apple's lists, asked and answered on the main thread alone.
    #[unsafe(super(UITableViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiScreen"]
    #[ivars = Of]
    pub struct Screen;

    unsafe impl NSObjectProtocol for Screen {}
    unsafe impl UINavigationControllerDelegate for Screen {}

    impl Screen {
        #[unsafe(method(loadView))]
        fn is_made(&self) {
            if self.ivars().id != Id::Control {
                // SAFETY: Apple's own list.
                return unsafe { msg_send![super(self), loadView] };
            }
            let keys = Keys::alloc(mtm()).set_ivars(());
            let none = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
            // SAFETY: Apple's own beginning of a list, whose rows this page answers for as long as it lives.
            unsafe {
                let keys: Retained<Keys> = msg_send![super(keys), initWithFrame: none, style: UITableViewStyle::InsetGrouped];
                keys.setDelaysContentTouches(false);
                keys.setDataSource(Some(ProtocolObject::from_ref(&**self)));
                keys.setDelegate(Some(ProtocolObject::from_ref(&**self)));
                self.setTableView(Some(&keys));
            }
        }

        #[unsafe(method(viewDidLoad))]
        fn is_there(&self) {
            // SAFETY: Apple's own beginning of it.
            let _: () = unsafe { msg_send![super(self), viewDidLoad] };
            if let Some(table) = self.tableView() {
                table.setBackgroundColor(Some(&UIColor::blackColor()));
                table.setSeparatorColor(Some(&UIColor::colorWithWhite_alpha(1.0, 0.12)));
                table.setCellLayoutMarginsFollowReadableWidth(true);
                table.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::Interactive);
                self.welcomes(&table);
            }
            self.sees();
        }

        #[unsafe(method(viewWillAppear:))]
        fn comes(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewWillAppear: animated] };
            stage(|s| {
                s.know.note.clear();
                s.asked.clear();
            });
            if let Some(nav) = self.navigationController() {
                nav.setNavigationBarHidden_animated(self.ivars().id == Id::Gate, animated);
            }
            self.sees();
            // (Where a sheet over the whole screen closes, every page is told that it comes, also those that are hidden.)
            if self.navigationController().is_some_and(|nav| stage(|s| s.nav()).flatten() == Some(nav)) {
                self.hosts();
            }
            on_main(pulse);
        }

        #[unsafe(method(turned:))]
        fn turned(&self, parts: &UISegmentedControl) {
            if let Some(Row::Parts { all, .. }) = self.at(parts.tag()) {
                if let Some((_, act)) = all.get(parts.selectedSegmentIndex() as usize) {
                    self.does(act.clone());
                }
            }
        }

        // (A key beside others: the last figure of its number says which.)
        #[unsafe(method(pressed:))]
        fn pressed(&self, key: &UIButton) {
            if self.ivars().held.take().is_none_or(|(_, went)| went == 0) {
                if let Some(key) = self.key(key.tag()) {
                    self.does(key.act);
                }
            }
        }

        /// One that is held goes on by itself.
        #[unsafe(method(holds:))]
        fn holds(&self, key: &UIButton) {
            let tag = key.tag();
            self.ivars().held.set(self.key(tag).filter(|key| key.again).map(|_| (tag, 0)));
            if self.ivars().held.get().is_some() {
                let id = self.ivars().id.clone();
                after(380, move || again(id, tag));
            }
        }

        #[unsafe(method(lets:))]
        fn lets(&self, _key: &UIButton) {
            self.ivars().held.set(None);
        }

        #[unsafe(method(also:))]
        fn also(&self, key: &UIButton) {
            match self.at(key.tag() / 10) {
                Some(Row::Key { on: Mark::Closes(file), .. }) if self.ivars().id == Id::Tones => {
                    tones::forgets(&file);
                    stage(|s| s.know.tones = tones::known());
                    self.sees();
                }
                Some(Row::Key { on: Mark::Closes(id), .. }) => {
                    key.setEnabled(false);
                    posts("/api/board", json!({ "id": id }), STATE, self.ivars().id.clone());
                }
                Some(Row::Tile { act, tv, pc, .. }) => match key.tag() % 10 {
                    0 => self.does(tv.1),
                    1 => self.does(pc.1),
                    _ => act.into_iter().for_each(|act| self.does(act)),
                },
                _ => {}
            }
        }

        #[unsafe(method(talks:))]
        fn talks(&self, _orb: &UIButton) {
            if !matches!(self.ivars().id, Id::Gate | Id::Join) {
                lies_over(Some("talk"));
            }
        }

        #[unsafe(method(numberOfSectionsInTableView:))]
        fn groups(&self, _table: &UITableView) -> isize {
            self.ivars().page.borrow().groups.len() as isize
        }

        #[unsafe(method(tableView:numberOfRowsInSection:))]
        fn rows(&self, _table: &UITableView, group: isize) -> isize {
            self.ivars().page.borrow().groups.get(group as usize).map_or(0, |g| g.rows.len() as isize)
        }

        #[unsafe(method_id(tableView:viewForHeaderInSection:))]
        fn title(&self, _table: &UITableView, group: isize) -> Option<Retained<UIView>> {
            self.ivars().page.borrow().groups.get(group as usize).filter(|g| !g.title.is_empty()).map(|g| beside(&g.title, true))
        }

        #[unsafe(method_id(tableView:viewForFooterInSection:))]
        fn note(&self, _table: &UITableView, group: isize) -> Option<Retained<UIView>> {
            self.ivars().page.borrow().groups.get(group as usize).filter(|g| !g.note.is_empty()).map(|g| beside(&g.note, false))
        }

        #[unsafe(method(tableView:heightForHeaderInSection:))]
        fn over(&self, _table: &UITableView, group: isize) -> f64 {
            // SAFETY: a number of Apple's.
            if self.ivars().page.borrow().groups.get(group as usize).is_some_and(|g| !g.title.is_empty()) { unsafe { UITableViewAutomaticDimension } } else { 10.0 }
        }

        #[unsafe(method(tableView:heightForFooterInSection:))]
        fn under(&self, _table: &UITableView, group: isize) -> f64 {
            // SAFETY: as above.
            if self.ivars().page.borrow().groups.get(group as usize).is_some_and(|g| !g.note.is_empty()) { unsafe { UITableViewAutomaticDimension } } else { 10.0 }
        }

        #[unsafe(method(tableView:heightForRowAtIndexPath:))]
        fn tall(&self, _table: &UITableView, at: &NSIndexPath) -> f64 {
            // (A text may be a long one; everything else is as tall as what stands in it.)
            match self.row(at) {
                Some(Row::Field { name, hidden: false, sets: Sets::Here(_), .. }) => if name == "Text or a link" { 132.0 } else { 54.0 },
                Some(Row::Parts { .. }) => 50.0,
                Some(Row::Song { .. }) => 366.0,
                Some(Row::Keys(keys)) => if keys.iter().any(|key| key.large) { 92.0 } else { 62.0 },
                Some(Row::Pad) => 236.0,
                Some(Row::Figures(_)) => 84.0,
                Some(Row::Went { all, .. }) => if all.len() > 1 { 138.0 } else { 54.0 },
                Some(row @ (Row::Alarm { .. } | Row::Timer(_))) => self.tall_of(&row),
                Some(Row::Hour(_) | Row::Span(_) | Row::Before(_)) => 190.0,
                Some(Row::Days(_)) => 62.0,
                // SAFETY: a number of Apple's.
                _ => unsafe { UITableViewAutomaticDimension },
            }
        }

        #[unsafe(method_id(tableView:cellForRowAtIndexPath:))]
        fn cell(&self, _table: &UITableView, at: &NSIndexPath) -> Retained<UITableViewCell> {
            let cell = UITableViewCell::initWithStyle_reuseIdentifier(UITableViewCell::alloc(mtm()), UITableViewCellStyle::Default, None);
            if let Some(row) = self.row(at) {
                self.fills(&cell, &row, at.section() * 1000 + at.row());
            }
            cell
        }

        #[unsafe(method(tableView:shouldHighlightRowAtIndexPath:))]
        fn can(&self, _table: &UITableView, at: &NSIndexPath) -> bool {
            match self.row(at) {
                Some(Row::Key { act, .. }) => act != WORD,
                Some(Row::Tile { act, .. }) => act.is_some(),
                row => matches!(row, Some(Row::Main { .. } | Row::Alarm { .. })),
            }
        }

        /// An alarm is swiped away.
        #[unsafe(method_id(tableView:trailingSwipeActionsConfigurationForRowAtIndexPath:))]
        fn swiped(&self, _table: &UITableView, at: &NSIndexPath) -> Option<Retained<UISwipeActionsConfiguration>> {
            let key = if let Some(Row::Alarm { key, .. }) = self.row(at) { Some(key) } else { None };
            key.map(swipes)
        }

        #[unsafe(method(tableView:didSelectRowAtIndexPath:))]
        fn touched(&self, table: &UITableView, at: &NSIndexPath) {
            table.deselectRowAtIndexPath_animated(at, true);
            if let Some(Row::Alarm { key, .. }) = self.row(at) {
                return self.does(Act::Alarm(key));
            }
            if let Some(Row::Key { act, .. } | Row::Main { act, .. } | Row::Tile { act: Some(act), .. }) = self.row(at) {
                if act != WORD {
                    self.does(act);
                }
            }
        }

        #[unsafe(method(switched:))]
        fn switched(&self, switch: &UISwitch) {
            let sets = match self.at(switch.tag()) {
                Some(Row::Switch { sets, .. }) => sets,
                Some(Row::Alarm { key, .. }) => Sets::Alarm(key),
                _ => return,
            };
            set(&sets, json!(switch.isOn()));
            self.keeps();
        }

        /// The wheels stand at another hour.
        #[unsafe(method(hour:))]
        fn hour(&self, wheels: &UIDatePicker) {
            set(&Sets::Of("time"), json!(alarms::hour_of(wheels.date().timeIntervalSince1970())));
            self.keeps();
        }

        /// A day of the week was touched.
        #[unsafe(method(day:))]
        fn day(&self, key: &UIButton) {
            // (While the label has the keyboard the list stands still.)
            if self.ivars().types.get() {
                self.leaves();
            }
            if let Some(Row::Days(mut days)) = self.at(key.tag() / 10) {
                let day = key.tag() as usize % 10;
                days[day] = !days[day];
                set(&Sets::Of("days"), json!((0..7).filter(|day| days[*day]).collect::<Vec<_>>()));
                self.sees();
            }
        }

        /// A timer's own keys: it rests, or goes on; it is over.
        #[unsafe(method(timing:))]
        fn timing(&self, key: &UIButton) {
            if let Some(Row::Timer(timer)) = self.at(key.tag() / 10) {
                let cmd = if key.tag() % 10 == 1 { "cancel" } else if timer.rests.is_some() { "go on" } else { "pause" };
                self.does(Act::Timer(cmd, timer.id));
            }
        }

        /// The slider moves: its figure goes along. It is set once the finger leaves it.
        #[unsafe(method(slides:))]
        fn slides(&self, slider: &UISlider) {
            if let Some(figure) = slider.superview().and_then(|over| over.viewWithTag(-1)).and_then(|v| v.downcast::<UILabel>().ok()) {
                figure.setText(Some(&text(&format!("{:.0} %", stepped(slider.value()) * 100.0))));
            }
        }

        #[unsafe(method(slid:))]
        fn slid(&self, slider: &UISlider) {
            if let Some(Row::Size { sets, .. }) = self.at(slider.tag()) {
                set(&sets, json!(stepped(slider.value())));
                self.keeps();
            }
        }

        #[unsafe(method(typing:))]
        fn typing(&self, _field: &UITextField) {
            self.ivars().types.set(true);
        }

        #[unsafe(method(typed:))]
        fn typed(&self, field: &UITextField) {
            let is = field.text().map(|t| t.to_string()).unwrap_or_default();
            if let Some(Row::Field { sets: Sets::Here(name), .. }) = self.at(field.tag()) {
                self.ivars().typed.borrow_mut().insert(name, is);
            }
        }

        #[unsafe(method(left:))]
        fn left(&self, field: &UITextField) {
            self.ivars().types.set(false);
            let is = field.text().map(|t| t.to_string()).unwrap_or_default();
            match self.at(field.tag()) {
                Some(Row::Field { sets: sets @ (Sets::His(_) | Sets::Of(_)), text: was, .. }) if is.trim() != was => {
                    set(&sets, json!(is.trim()));
                    self.keeps();
                }
                // (The phone's password manager may have filled it without a word.)
                Some(Row::Field { sets: Sets::Here(name), .. }) => _ = self.ivars().typed.borrow_mut().insert(name, is),
                _ => {}
            }
        }
    }

    unsafe impl UIPickerViewDataSource for Screen {
        #[unsafe(method(numberOfComponentsInPickerView:))]
        fn wheels(&self, _of: &UIPickerView) -> isize {
            if self.ivars().id == Id::Alarm { 2 } else { 3 }
        }

        #[unsafe(method(pickerView:numberOfRowsInComponent:))]
        fn steps(&self, _of: &UIPickerView, wheel: isize) -> isize {
            match wheel {
                0 if self.ivars().id == Id::Alarm => 13,
                0 => 24,
                _ => 60,
            }
        }
    }

    unsafe impl UIPickerViewDelegate for Screen {
        #[unsafe(method_id(pickerView:attributedTitleForRow:forComponent:))]
        fn step(&self, _of: &UIPickerView, row: isize, wheel: isize) -> Option<Retained<NSAttributedString>> {
            Some(written(&format!("{row} {}", ["h", "min", "s"][wheel.clamp(0, 2) as usize]), &face(BODY, 20.0), &Look::now().ink, 0.0))
        }

        #[unsafe(method(pickerView:didSelectRow:inComponent:))]
        fn stands_at(&self, of: &UIPickerView, _row: isize, _wheel: isize) {
            let at = |wheel| of.selectedRowInComponent(wheel).max(0) as u32;
            if self.ivars().id == Id::Alarm {
                // (When it would ring stands below the wheels.)
                set(&Sets::Of("before"), json!((at(0) * 60 + at(1)).clamp(1, 720)));
                return self.sees();
            }
            stage(|s| s.know.span = at(0) * 3600 + at(1) * 60 + at(2));
            self.keeps();
        }
    }

    unsafe impl UITextFieldDelegate for Screen {
        #[unsafe(method(textFieldShouldReturn:))]
        fn returns(&self, field: &UITextField) -> bool {
            field.resignFirstResponder();
            // (The last field of those that open the gate is its key as well.)
            if self.ivars().id == Id::Gate && matches!(self.at(field.tag()), Some(Row::Field { hidden: true, .. })) {
                self.does(Act::Enters);
            }
            true
        }
    }

    unsafe impl UIScrollViewDelegate for Screen {}

    unsafe impl UITextViewDelegate for Screen {
        #[unsafe(method(textViewDidChange:))]
        fn writes(&self, field: &UITextView) {
            if let Some(Row::Field { sets: Sets::Here(name), .. }) = self.at(field.tag()) {
                self.ivars().typed.borrow_mut().insert(name, field.text().to_string());
            }
        }
        #[unsafe(method(textViewDidBeginEditing:))]
        fn begins(&self, _field: &UITextView) {
            self.ivars().types.set(true);
        }
        #[unsafe(method(textViewDidEndEditing:))]
        fn ends(&self, _field: &UITextView) {
            self.ivars().types.set(false);
        }
    }

    unsafe impl UIDocumentPickerDelegate for Screen {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _from: &UIDocumentPickerViewController, all: &NSArray<NSURL>) {
            if self.ivars().id != Id::Tones {
                return all.to_vec().iter().for_each(|file| sends(file, "file"));
            }
            // (A sound of Sir's: made into one the phone takes, and rung with.)
            let Some(file) = all.firstObject().and_then(|file| file.path()).map(|path| std::path::PathBuf::from(path.to_string())) else { return };
            std::thread::spawn(move || {
                let taken = tones::takes(&file);
                on_main(move || match taken {
                    Ok(file) => {
                        tones::plays(&file);
                        sounds_with(file);
                    }
                    Err(why) => says(&why),
                });
            });
        }
    }

    unsafe impl UIImagePickerControllerDelegate for Screen {
        #[unsafe(method(imagePickerController:didFinishPickingMediaWithInfo:))]
        fn photo(&self, from: &UIImagePickerController, info: &NSDictionary<UIImagePickerControllerInfoKey, AnyObject>) {
            if matches!(self.ivars().id, Id::Scan | Id::Show) || self.ivars().words.take() {
                // SAFETY: under this name stands the picture itself.
                let page = info.objectForKey(unsafe { UIImagePickerControllerOriginalImage }).and_then(|page| page.downcast::<UIImage>().ok());
                from.dismissViewControllerAnimated_completion(true, None);
                return page.iter().for_each(|page| self.reads(page));
            }
            // SAFETY: under this name stands the picture's own file.
            let file = info.objectForKey(unsafe { UIImagePickerControllerImageURL }).and_then(|file| file.downcast::<NSURL>().ok());
            from.dismissViewControllerAnimated_completion(true, None);
            file.iter().for_each(|file| sends(file, "photo.jpg"));
        }
    }
);

define_class!(
    // SAFETY: a plain view that draws a line, on the main thread alone.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiLine"]
    #[ivars = (Vec<f64>, Retained<UIColor>)]
    struct Line;

    impl Line {
        /// From the least to the most, as wide and as tall as there is room.
        #[unsafe(method(drawRect:))]
        fn draws(&self, _what: CGRect) {
            let ((all, colour), size) = (self.ivars(), self.bounds().size);
            let (least, most) = all.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let way = UIBezierPath::bezierPath();
            way.setLineWidth(2.5);
            way.setLineJoinStyle(objc2_core_graphics::CGLineJoin::Round);
            way.setLineCapStyle(objc2_core_graphics::CGLineCap::Round);
            for (n, v) in all.iter().enumerate() {
                let up = if most > least { (v - least) / (most - least) } else { 0.5 };
                let at = CGPoint::new(4.0 + (size.width - 8.0) * n as f64 / (all.len() - 1) as f64, 4.0 + (size.height - 8.0) * (1.0 - up));
                if n == 0 { way.moveToPoint(at) } else { way.addLineToPoint(at) }
            }
            colour.setStroke();
            way.stroke();
        }
    }
);

impl Line {
    fn new(all: Vec<f64>, colour: Retained<UIColor>) -> Retained<Self> {
        let this: Allocated<Self> = Self::alloc(mtm());
        // SAFETY: Apple's own beginning of a view.
        let this: Retained<Self> = unsafe { msg_send![super(this.set_ivars((all, colour))), init] };
        this.setOpaque(false);
        // (Drawn anew where it gets another width.)
        this.setContentMode(UIViewContentMode::Redraw);
        this
    }
}

/// A key that is held: pressed again and again, until the finger leaves it.
fn again(id: Id, tag: isize) {
    each(move |screen| {
        let of = screen.ivars();
        if let (true, Some((held, went))) = (of.id == id, of.held.get()) {
            if held == tag && went < 200 {
                of.held.set(Some((tag, went + 1)));
                if let Some(key) = screen.key(tag) {
                    screen.does(key.act);
                }
                let id = id.clone();
                after(170, move || again(id, tag));
            }
        }
    });
}

/// "3:34".
fn clocked(secs: f64) -> String {
    format!("{}:{:02}", secs as u64 / 60, secs as u64 % 60)
}

/// Words in a face, a colour, and so far apart.
pub fn written(what: &str, face: &UIFont, colour: &UIColor, apart: f64) -> Retained<NSAttributedString> {
    // SAFETY: a face, a colour and a number are what these names stand for.
    unsafe {
        let all = NSDictionary::from_retained_objects(&[NSFontAttributeName, NSForegroundColorAttributeName, NSKernAttributeName], &[Retained::cast_unchecked::<AnyObject>(face.retain()), Retained::cast_unchecked(colour.retain()), Retained::cast_unchecked(NSNumber::new_f64(apart))]);
        NSAttributedString::new_with_attributes(&text(what), &all)
    }
}

/// What stands over a group (`heads`: small and wide, as his own labels are) or under it.
fn beside(what: &str, heads: bool) -> Retained<UIView> {
    let muted = Look::now().muted;
    let over = UITableViewHeaderFooterView::initWithReuseIdentifier(UITableViewHeaderFooterView::alloc(mtm()), None);
    let is = if heads { UIListContentConfiguration::groupedHeaderConfiguration(mtm()) } else { UIListContentConfiguration::groupedFooterConfiguration(mtm()) };
    let words = if heads { written(&what.to_uppercase(), &face(LABEL, 10.5), &muted, 1.6) } else { written(what, &face(BODY, 13.5), &muted, 0.0) };
    is.setAttributedText(Some(&words));
    over.setContentConfiguration(Some(ProtocolObject::from_ref(&*is)));
    Retained::into_super(over)
}

/// A slider's place, a twentieth at a time.
fn stepped(at: f32) -> f64 {
    (f64::from(at) * 20.0).round() / 20.0
}

/// The PC takes 48 MB at once, and a file grows by a third on its way.
const MOST: u64 = 36_000_000;

/// A file of this device's goes to the PC (`else_`: what it is called where it has no name).
fn sends(file: &NSURL, else_: &str) {
    let name = file.lastPathComponent().map_or_else(|| else_.to_string(), |name| name.to_string());
    let Some(at) = file.path().map(|at| at.to_string()) else { return };
    match std::fs::metadata(&at) {
        Ok(is) if is.len() <= MOST => {}
        Ok(_) => return notes(&format!("{name} is too large. 36 MB is the most.")),
        Err(_) => return notes(&format!("{name} can't be read.")),
    }
    notes(&format!("Sending {name} …"));
    let makes = move || json!({ "name": name, "data": format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(at).unwrap_or_default())), "ocr": false });
    posts_then("/api/airdrop", makes, "", Id::Send, || {});
}

/// What was sent from a field of that page has arrived: it is empty again, where nothing else stands in it by now.
fn arrived(page: Id, field: &'static str, what: &str) {
    each(|screen| {
        if screen.ivars().id == page && screen.stands_in(field) == what {
            screen.ivars().typed.borrow_mut().remove(field);
            if !screen.ivars().types.get() {
                screen.draws();
            }
        }
    });
}

/// The moment it is (ms since 1970), and the day by the device's own clock ("2027-01-01").
fn today() -> (i64, String) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() as i64);
    // SAFETY: the C library's own clock, read into a place of its own.
    let at = unsafe {
        let (secs, mut at) = ((now / 1000) as libc::time_t, std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&secs, &mut at);
        at
    };
    (now, format!("{:04}-{:02}-{:02}", at.tm_year + 1900, at.tm_mon + 1, at.tm_mday))
}

impl Screen {
    /// A picture with text goes to the PC, which reads it: upright, and no larger than that takes.
    fn reads(&self, page: &UIImage) {
        // SAFETY: a plain reading.
        let size = unsafe { page.size() };
        let less = (2400.0 / size.width.max(size.height)).min(1.0);
        let small = CGSize::new((size.width * less).round(), (size.height * less).round());
        UIGraphicsBeginImageContextWithOptions(small, true, 1.0);
        page.drawInRect(CGRect::new(CGPoint::new(0.0, 0.0), small));
        let upright = UIGraphicsGetImageFromCurrentImageContext();
        UIGraphicsEndImageContext();
        let Some(data) = upright.and_then(|page| page.jpeg_representation(0.88)) else { return notes("The picture can't be read.") };
        let data = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(data.to_vec()));
        if self.ivars().id == Id::Show {
            let ask = self.stands_in("ask");
            self.ivars().typed.borrow_mut().remove("ask");
            lies_over(Some("talk"));
            return talking::photo(if ask.trim().is_empty() { "What is this?" } else { &ask }, data);
        }
        notes("Reading it …");
        match self.ivars().id {
            Id::Scan => posts("/api/scan", json!({ "kind": "document", "image": data }), "", Id::Scan),
            _ => posts("/api/airdrop", json!({ "name": "photo.jpg", "data": data, "ocr": true }), "", Id::Send),
        }
    }

    /// What was typed on the page is gone.
    fn empties(&self) {
        self.ivars().typed.borrow_mut().clear();
        self.draws();
    }

    /// What stands in one of the page's own fields.
    fn stands_in(&self, name: &str) -> String {
        let typed = self.ivars().typed.borrow().get(name).cloned();
        typed.unwrap_or_else(|| {
            let page = self.ivars().page.borrow();
            let field = page.groups.iter().flat_map(|g| &g.rows).find_map(|row| match row {
                Row::Field { text, sets: Sets::Here(here), .. } if *here == name => Some(text.clone()),
                _ => None,
            });
            field.unwrap_or_default()
        })
    }

    /// Logs in, asks for an account, or brings its key.
    fn enters(&self) {
        let id = self.ivars().id.clone();
        let Some(goes) = stage(|s| enters(&id, &s.know, |name| self.stands_in(name))) else { return };
        let (path, body) = match goes {
            Ok(goes) => goes,
            Err(why) => return notes(&why),
        };
        self.leaves();
        notes("One moment");
        with_the_pc(
            move |pc| {
                let (status, said) = pc.ask("POST", path, Some(("application/json", body.to_string().as_bytes())), Duration::from_secs(40)).unwrap_or_else(|why| (0, json!({ "error": why }).to_string().into_bytes()));
                Some(json!({ "fine": status == 200, "said": serde_json::from_slice::<Value>(&said).unwrap_or_default() }))
            },
            move |went| {
                let went = went.unwrap_or_default();
                let of = |name: &str| went["said"][name].as_str().unwrap_or("").to_string();
                match (went["fine"] == true, path) {
                    (false, _) => notes(&Some(of("error")).filter(|why| !why.is_empty()).unwrap_or_else(|| "That did not work.".into())),
                    // (Sir says yes on the PC; then the key he sees there is typed here.)
                    (true, "/api/signup") => {
                        stage(|s| s.know.asked = true);
                        notes(&of("message"));
                    }
                    (true, _) => logged_in(),
                }
            },
        );
    }

    fn new(id: Id) -> Retained<Self> {
        let of = Of { id, page: RefCell::default(), typed: RefCell::default(), types: Cell::new(false), song: RefCell::new(None), counts: RefCell::default(), words: Cell::new(false), held: Cell::new(None), orb: UIButton::buttonWithType(UIButtonType::Custom, mtm()) };
        let this: Allocated<Self> = Self::alloc(mtm());
        let this = this.set_ivars(of);
        // SAFETY: Apple's own beginning of a list.
        unsafe { msg_send![super(this), initWithStyle: UITableViewStyle::InsetGrouped] }
    }

    /// He has his place on this page.
    fn welcomes(&self, table: &UITableView) {
        let orb = &self.ivars().orb;
        orb.setAccessibilityLabel(Some(&text("J.A.I.")), mtm());
        // SAFETY: this page outlives its key, and has this method.
        unsafe { orb.addTarget_action_forControlEvents(Some(self), sel!(talks:), UIControlEvents::TouchUpInside) };
        let none = CGPoint::new(0.0, 0.0);
        if matches!(self.ivars().id, Id::Settings | Id::Gate) {
            let (wide, gate) = (table.frame().size.width, self.ivars().id == Id::Gate);
            let top = UIView::initWithFrame(UIView::alloc(mtm()), CGRect::new(none, CGSize::new(wide, if gate { 330.0 } else { 186.0 })));
            orb.setTranslatesAutoresizingMaskIntoConstraints(false);
            top.addSubview(orb);
            table.setTableHeaderView(Some(&top));
            // (In the middle of what the rail leaves free, as the list below it.)
            for one in [
                orb.centerXAnchor().constraintEqualToAnchor(&table.safeAreaLayoutGuide().centerXAnchor()),
                orb.centerYAnchor().constraintEqualToAnchor_constant(&top.topAnchor(), if gate { 170.0 } else { 86.0 }),
                orb.widthAnchor().constraintEqualToConstant(220.0),
                orb.heightAnchor().constraintEqualToConstant(200.0),
            ] {
                one.setActive(true);
            }
        } else {
            orb.setFrame(CGRect::new(none, CGSize::new(44.0, 44.0)));
            let key = UIBarButtonItem::initWithCustomView(UIBarButtonItem::alloc(mtm()), orb);
            if objc2::available!(ios = 26.0) {
                key.setHidesSharedBackground(true);
            }
            self.navigationItem().setRightBarButtonItem(Some(&key));
        }
    }

    fn hosts(&self) {
        let large = match self.ivars().id {
            Id::Gate => 112.0,
            Id::Settings => 62.0,
            _ => 15.0,
        };
        talking::hosts(Some((Retained::into_super(Retained::into_super(self.ivars().orb.clone())), large)));
    }

    fn row(&self, at: &NSIndexPath) -> Option<Row> {
        self.at(at.section() * 1000 + at.row())
    }

    /// The key of a row that has several: ten times the row's number, and which it is.
    fn key(&self, tag: isize) -> Option<Key> {
        match self.at(tag / 10)? {
            Row::Keys(keys) => keys.into_iter().nth(tag as usize % 10),
            Row::Pad => PAD.get(tag as usize % 10).map(|(_, icon, name, what)| Key { icon, name: name.to_string(), act: Act::Tv(json!({ "key": what })), large: false, again: *what != "ok" }),
            _ => None,
        }
    }

    fn at(&self, tag: isize) -> Option<Row> {
        self.ivars().page.borrow().groups.get(tag as usize / 1000)?.rows.get(tag as usize % 1000).cloned()
    }

    /// What stands here now, where it is something else than before.
    fn sees(&self) {
        let Some(now) = stage(|s| page(&self.ivars().id, &s.know)) else { return };
        if self.ivars().types.get() || *self.ivars().page.borrow() == now {
            return;
        }
        let was = std::mem::replace(&mut *self.ivars().page.borrow_mut(), now.clone());
        // (Where the page is the same but for a row or two only those are drawn anew: nothing flickers, and no menu closes.)
        let same = was.title == now.title && was.groups.len() == now.groups.len() && was.groups.iter().zip(&now.groups).all(|(a, b)| a.title == b.title && a.note == b.note && a.rows.len() == b.rows.len());
        let Some(table) = self.tableView().filter(|_| same) else { return self.draws() };
        let mut anew = Vec::new();
        for (group, (a, b)) in was.groups.iter().zip(&now.groups).enumerate() {
            for (row, (a, b)) in a.rows.iter().zip(&b.rows).enumerate() {
                match (a, b) {
                    (a, b) if a == b => {}
                    // (The same song, a little further on.)
                    // (The wheels he turns just now.)
                    (Row::Before(_), Row::Before(_)) => {}
                    (Row::Song { title: a, plays: was, .. }, Row::Song { title: b, plays: is, .. }) if a == b && was == is => {
                        if let Some((_, _, since)) = self.ivars().song.borrow_mut().as_mut() {
                            *since = Instant::now();
                        }
                    }
                    _ => anew.push(NSIndexPath::indexPathForRow_inSection(row as isize, group as isize)),
                }
            }
        }
        if !anew.is_empty() {
            table.reloadRowsAtIndexPaths_withRowAnimation(&NSArray::from_retained_slice(&anew), UITableViewRowAnimation::None);
        }
    }

    /// The song goes on between two looks at the PC.
    fn ticks(&self) {
        let of = self.ivars();
        let song = of.page.borrow().groups.iter().flat_map(|g| &g.rows).find_map(|row| if let Row::Song { at, long, plays, .. } = row { Some((*at, *long, *plays)) } else { None });
        if let (Some((at, long, plays)), Some((way, gone, since))) = (song, of.song.borrow().as_ref()) {
            let now = if long > 0.0 { (at + if plays { since.elapsed().as_secs_f64() } else { 0.0 }).min(long) } else { 0.0 };
            way.setProgress(if long > 0.0 { (now / long) as f32 } else { 0.0 });
            gone.setText(Some(&text(&if long > 0.0 { clocked(now) } else { String::new() })));
        }
        let now = alarms::now();
        of.counts.borrow().iter().for_each(|(figure, timer)| figure.setText(Some(&text(&figures(timer.left(now))))));
        if of.id == Id::Alarms && stage(|s| s.know.timers.iter().any(|timer| timer.left(now) == 0)) == Some(true) {
            timed();
        }
    }

    /// What Sir changed by a control stands there already: only what is known of it changes.
    fn keeps(&self) {
        if let Some(now) = stage(|s| page(&self.ivars().id, &s.know)) {
            *self.ivars().page.borrow_mut() = now;
        }
    }

    fn draws(&self) {
        self.navigationItem().setTitle(Some(&text(&self.ivars().page.borrow().title)));
        // (The top of a tab has its title large, a page below it a small one, as on the whole phone.)
        self.navigationItem().setLargeTitleDisplayMode(if matches!(self.ivars().id, Id::More | Id::Control | Id::Alarms) { UINavigationItemLargeTitleDisplayMode::Always } else { UINavigationItemLargeTitleDisplayMode::Never });
        if let Some(table) = self.tableView() {
            table.reloadData();
        }
    }

    fn does(&self, act: Act) {
        let Some(nav) = self.navigationController() else { return };
        // (Whoever touches a key writes no more: while a field has the keyboard the list stands still, and a word about what is wrong with
        // it would not show.)
        if self.ivars().types.get() {
            self.leaves();
        }
        match act {
            Act::Orders(what) => orders(what),
            Act::Music { cmd, name, uri } => crate::player::does(cmd.into(), name, uri, String::new(), false, Box::new(|_, says| {
                on_main(move || {
                    toast(says.trim_end_matches(crate::player::WITHOUT_INTERNET).trim());
                    anew(STATE);
                });
            })),
            Act::OrdersWith { before, field, behind } => {
                let wish = self.ivars().typed.borrow().get(field).cloned().unwrap_or_default();
                if !wish.trim().is_empty() {
                    self.ivars().typed.borrow_mut().remove(field);
                    self.leaves();
                    orders(format!("{before}{}{behind}", wish.trim()));
                }
            }
            Act::Pc(what, protocol) => with_the_pc(
                move |pc| serde_json::from_slice(&pc.ask("POST", "/api/pc/control", Some(("application/json", json!({ "action": what, "protocol": protocol }).to_string().as_bytes())), Duration::from_secs(60)).ok()?.1).ok(),
                |said: Option<Value>| toast(said.as_ref().map_or("No connection to the PC", |said| said["message"].as_str().or(said["error"].as_str()).unwrap_or("Done."))),
            ),
            Act::Window(id, title) => window(&id, &title),
            Act::Tv(what) => {
                let (app, turns) = (what["app"].as_str().map(str::to_string), what["power"].as_bool());
                if to_the_tv(what) {
                    app.into_iter().for_each(|app| toast(&format!("{app} opens")));
                    // (A TV takes its time to wake, and some say nothing of it at all.)
                    if turns.is_some() {
                        static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                        let mine = LAST.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
                        stage(|s| s.know.turns = turns);
                        each(Screen::sees);
                        after(26_000, move || {
                            if LAST.load(std::sync::atomic::Ordering::Acquire) == mine {
                                stage(|s| s.know.turns = None);
                                each(Screen::sees);
                            }
                        });
                    }
                }
            }
            Act::TvWrites => {
                let what = self.ivars().typed.borrow().get("tv").cloned().unwrap_or_default();
                if !what.is_empty() && to_the_tv(json!({ "write": what })) {
                    self.ivars().typed.borrow_mut().remove("tv");
                    self.leaves();
                }
            }
            Act::TvNames => {
                let of = |name: &str| self.ivars().typed.borrow().get(name).map(|t| t.trim().to_string()).unwrap_or_default();
                let (name, number) = (of("name"), of("number").parse::<u32>().unwrap_or(0));
                let there = stage(|s| s.know.tv["channels"].as_array().is_some_and(|all| all.iter().any(|c| c["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&name))))) == Some(true);
                if name.is_empty() || number == 0 && !there {
                    toast(if name.is_empty() { "Which channel?" } else { "Which number has it on your TV?" });
                } else if to_the_tv(json!({ "name": name, "number": number })) {
                    toast(&if number > 0 { format!("{name} is number {number}") } else { format!("{name} is taken away") });
                    nav.popViewControllerAnimated(true);
                }
            }
            Act::Shows(part) => {
                stage(|s| s.know.part = part);
                wired();
                each(Screen::sees);
                pulse();
            }
            Act::Turns(side) => {
                stage(|s| s.know.side = side);
                each(Screen::sees);
                pulse();
            }
            Act::Figures => {
                stage(|s| s.know.figures ^= true);
                each(Screen::sees);
            }
            Act::Listens(on) => set(&Sets::Listens, json!(on)),
            Act::Quiet(on) => _ = std::thread::spawn(move || alarms::stops(on)),
            Act::Clocks(timing) => {
                stage(|s| (s.know.timing, s.know.tones) = (timing, tones::known()));
                timed();
            }
            Act::Alarm(key) => {
                stage(|s| {
                    let all = s.know.said.get(ALARMS).cloned().unwrap_or_default();
                    let this = all["alarms"].as_array().into_iter().flatten().find(|a| a["key"] == key.as_str() && !key.is_empty()).cloned();
                    // (A new one has its name from the start: saved twice, it is still one.)
                    s.know.alarm = this.unwrap_or_else(|| json!({ "key": NSUUID::UUID().UUIDString().to_string(), "new": true, "time": "07:00", "days": [], "label": "", "sound": "", "snooze": 9 }));
                    s.know.tones = tones::known();
                    s.know.note.clear();
                });
                nav.pushViewController_animated(&Screen::new(Id::Alarm), true);
            }
            Act::Adapts(on) => {
                stage(|s| adapts(&mut s.know.alarm, on));
                self.sees();
            }
            Act::KeepsAlarm => {
                let mut what = stage(|s| s.know.alarm.clone()).unwrap_or_default();
                (what["do"], what["adjust"]) = (json!("save"), json!(stage(|s| sleeps_in(&s.know)) == Some(true)));
                alarmed(what, || back_from(Id::Alarm));
            }
            Act::NoAlarm => {
                let key = stage(|s| s.know.alarm["key"].clone()).unwrap_or_default();
                alarmed(json!({ "do": "gone", "key": key }), || back_from(Id::Alarm));
            }
            Act::Timer(cmd, name) => alarms::timer(cmd.into(), name, 0.0, None, complains()),
            Act::Tries => {
                let sound = stage(|s| if s.know.timing { s.know.timer_sound.clone() } else { s.know.alarm["sound"].as_str().unwrap_or("").to_string() });
                alarms::timer("set".into(), "This is how it rings".into(), 10.0, sound, complains());
            }
            Act::Starts(secs) => {
                let secs = if secs == 0 { stage(|s| s.know.span).unwrap_or(0) } else { secs };
                let name = self.ivars().typed.borrow_mut().remove("timer").unwrap_or_default();
                if secs > 0 {
                    alarms::timer("set".into(), name, f64::from(secs), None, complains());
                    self.leaves();
                }
            }
            Act::Tone(file) => {
                sounds_with(file.clone());
                std::thread::spawn(move || {
                    let ready = tones::ready(&file);
                    on_main(move || match ready {
                        Ok(()) => tones::plays(&file),
                        Err(why) => says(&why),
                    });
                });
            }
            Act::OwnTone => {
                let sounds: Retained<NSArray<NSString>> = NSArray::from_retained_slice(&[text("public.audio")]);
                let from = UIDocumentPickerViewController::initWithDocumentTypes_inMode(UIDocumentPickerViewController::alloc(mtm()), &sounds, UIDocumentPickerMode::Import);
                from.setDelegate(Some(ProtocolObject::from_ref(self)));
                self.presentViewController_animated_completion(&from, true, None);
            }
            Act::TvApp => {
                let shown = self.stands_in("shown");
                let body = json!({ "shown": shown });
                posts_then("/api/tv/app", move || body, "/api/tv/app", Id::Control, move || arrived(Id::Control, "shown", &shown));
            }
            Act::Link(link) => opens_link(&link),
            // (An account is asked for anew each time: Sir may have said no.)
            Act::Opens(id) if id != self.ivars().id => {
                stage(|s| s.know.asked &= id != Id::Join);
                nav.pushViewController_animated(&Screen::new(id), true);
            }
            Act::Opens(_) => {}
            Act::Enters => self.enters(),
            Act::Code => scan::opens(),
            Act::Lifts(uid) => match lifted(|name| self.stands_in(name), uid.as_deref()) {
                Ok(body) => {
                    self.leaves();
                    posts("/api/workout", body, STATE, Id::Workout);
                }
                Err(why) => notes(&why),
            },
            Act::Rests => match self.stands_in("secs").trim().parse::<u32>() {
                Ok(secs) if secs > 0 => {
                    self.leaves();
                    posts("/api/workout", json!({ "action": "rest", "seconds": secs.min(86_400) }), STATE, Id::More);
                }
                _ => notes("How many seconds?"),
            },
            Act::Asks(what) => {
                lies_over(Some("talk"));
                talking::chat(what);
            }
            Act::Interprets("", _) => {
                talking::frees(false);
                lies_over(Some("talk"));
                talking::chat("Stop interpreting");
            }
            Act::Interprets(mine, theirs) => {
                lies_over(Some("talk"));
                talking::chat(&format!("Interpret between {mine} and {theirs}"));
                talking::frees(true);
            }
            Act::Fills(what) => {
                writes(what);
            }
            Act::Posts { path, mut body, anew } => {
                let (typed, id) = (self.ivars().typed.borrow().clone(), self.ivars().id.clone());
                if body.is_null() {
                    body = json!(typed);
                    if typed.values().all(|t| t.trim().is_empty()) {
                        return;
                    }
                }
                // (A word at once, and no second one while it is on its way: the PC would open the link twice.)
                if id == Id::Send {
                    const GOES: &str = "Sending …";
                    if stage(|s| s.know.note == GOES) == Some(true) {
                        return;
                    }
                    notes(GOES);
                }
                if path == "/api/list" {
                    stage(|s| s.know.ticks(&body));
                    each(Screen::sees);
                }
                let from = id.clone();
                posts_then(path, move || body, anew, id, move || if let Some(text) = typed.get("text") { arrived(from, "text", text) });
            }
            Act::Theme(id) => {
                let mine = stage(|s| {
                    let all = s.know.said.get("/api/themes").map(|all| all["themes"].clone()).unwrap_or_default();
                    s.mine = all.as_array().into_iter().flatten().find(|one| one["id"] == id.as_str()).map(|one| one["colours"].clone()).unwrap_or_default();
                    s.know.theme = id.clone();
                    s.mine.to_string()
                });
                keeps("theme", &id);
                keeps("my_colours", &mine.unwrap_or_default());
                dressed();
                self.sees();
            }
            Act::Sure { of, key, then } => {
                let asks = UIAlertController::alertControllerWithTitle_message_preferredStyle(Some(&text(&of)), None, UIAlertControllerStyle::Alert, mtm());
                let id = self.ivars().id.clone();
                let does = RcBlock::new(move |_: NonNull<UIAlertAction>| {
                    let then = (*then).clone();
                    let id = id.clone();
                    each(move |screen| if screen.ivars().id == id { screen.does(then.clone()) });
                });
                asks.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&text("Cancel")), UIAlertActionStyle::Cancel, None, mtm()));
                asks.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&text(key)), UIAlertActionStyle::Destructive, Some(&does), mtm()));
                self.presentViewController_animated_completion(&asks, true, None);
            }
            Act::LogsOut => {
                with_the_pc(|pc| pc.ask("POST", "/api/logout", Some(("application/json", b"{}")), Duration::from_secs(20)).ok().filter(|(status, _)| *status < 400).map(|_| Value::Null), |went| match went {
                    Some(_) => logged_out("Logged out."),
                    None => says("That did not reach the PC."),
                });
            }
            Act::File => {
                let every: Retained<NSArray<NSString>> = NSArray::from_retained_slice(&[text("public.item")]);
                let from = UIDocumentPickerViewController::initWithDocumentTypes_inMode(UIDocumentPickerViewController::alloc(mtm()), &every, UIDocumentPickerMode::Import);
                from.setDelegate(Some(ProtocolObject::from_ref(self)));
                self.presentViewController_animated_completion(&from, true, None);
            }
            Act::Photo | Act::Words | Act::Paper | Act::Looks(_) => {
                // (He gets his picture model ready while the photo is taken.)
                if matches!(act, Act::Looks("" | "What is this?")) {
                    with_the_pc(|pc| { let _ = pc.ask("GET", "/api/look", None, Duration::from_secs(10)); None }, |_| {});
                }
                if let Act::Looks(what) = act {
                    if !what.is_empty() {
                        self.ivars().typed.borrow_mut().insert("ask".into(), what.into());
                    }
                }
                self.ivars().words.set(act == Act::Words);
                let from = UIImagePickerController::new(mtm());
                if matches!(act, Act::Paper | Act::Looks(_)) && UIImagePickerController::isSourceTypeAvailable(UIImagePickerControllerSourceType::Camera, mtm()) {
                    from.setSourceType(UIImagePickerControllerSourceType::Camera);
                }
                // SAFETY: it knows both of these by their names.
                unsafe {
                    let _: () = msg_send![&from, setDelegate: self];
                }
                self.presentViewController_animated_completion(&from, true, None);
            }
        }
    }

    /// The keyboard goes, and what stood in the page's fields is drawn as it is now.
    fn leaves(&self) {
        if let Some(view) = self.view() {
            view.endEditing(true);
        }
        self.ivars().types.set(false);
        self.draws();
    }

    /// One row as Apple draws it. `tag`: where it stands, for what is touched in it.
    fn fills(&self, cell: &UITableViewCell, row: &Row, tag: isize) {
        let Look { accent, ink, muted, .. } = Look::now();
        // (His colour is for what is chosen, switched on or to be touched now; drawings are structure.)
        let quiet = ink.colorWithAlphaComponent(0.8);
        let body = face(BODY, 17.5);
        let back = UIBackgroundConfiguration::listGroupedCellConfiguration(mtm());
        back.setBackgroundColor(Some(&UIColor::colorWithWhite_alpha(1.0, 0.075)));
        let says = |icon: &str, tint: &UIColor, name: &str, more: &str, aside: bool| {
            let is = if aside { UIListContentConfiguration::valueCellConfiguration(mtm()) } else { UIListContentConfiguration::subtitleCellConfiguration(mtm()) };
            if !icon.is_empty() {
                is.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
                is.imageProperties().setTintColor(Some(tint));
                is.imageProperties().setReservedLayoutSize(CGSize::new(28.0, 0.0));
            }
            is.setText(Some(&text(name)));
            is.textProperties().setColor(&ink);
            is.textProperties().setFont(&body);
            if !more.is_empty() {
                is.setSecondaryText(Some(&text(more)));
                is.secondaryTextProperties().setColor(&muted);
                is.secondaryTextProperties().setFont(&face(BODY, if aside { 17.5 } else { 14.0 }));
                is.secondaryTextProperties().setNumberOfLines(0);
            }
            is
        };
        let content = match row {
            Row::Key { icon, colour: own, name, more, on, .. } => {
                let (icon, tint) = match on {
                    Mark::Tick(true) => ("checkmark.circle.fill", accent.clone()),
                    Mark::Tick(false) => ("circle", muted.clone()),
                    _ => (*icon, own.as_deref().and_then(colour).unwrap_or_else(|| if own.is_some() || *icon == "circle.fill" { muted.clone() } else { quiet.clone() })),
                };
                if matches!(on, Mark::Closes(_)) {
                    cell.setAccessoryView(Some(&*self.aside("xmark.circle.fill", "Close", tag * 10, &muted)));
                }
                cell.setAccessoryType(match on {
                    Mark::Leads => UITableViewCellAccessoryType::DisclosureIndicator,
                    Mark::Chosen => UITableViewCellAccessoryType::Checkmark,
                    _ => UITableViewCellAccessoryType::None,
                });
                let is = says(icon, &tint, name, more, !matches!(icon, "iphone" | "ipad" | "desktopcomputer"));
                if let Some((light, deep)) = own.as_deref().and_then(|own| own.split_once(' ')).and_then(|(light, deep)| Some((colour(light)?, colour(deep)?))) {
                    is.imageProperties().setPreferredSymbolConfiguration(Some(&UIImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_retained_slice(&[light, deep]))));
                }
                if *on == Mark::Tick(true) {
                    is.textProperties().setColor(&muted);
                }
                is
            }
            Row::Main { name, .. } => {
                let is = says("", &accent, name, "", false);
                is.textProperties().setAlignment(UIListContentTextAlignment::Center);
                is.textProperties().setFont(&face(HEAD, 17.5));
                is.textProperties().setColor(&UIColor::blackColor());
                back.setBackgroundColor(Some(&accent));
                is
            }
            Row::Fact { name, is } => says("", &accent, name, is, true),
            Row::Tile { name, act, tv, pc } => {
                let over = UIView::initWithFrame(UIView::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(124.0, 36.0)));
                for (k, (called, (on, _))) in [("TV", tv), ("PC", pc)].into_iter().enumerate() {
                    let face_of = if *on { UIButtonConfiguration::filledButtonConfiguration(mtm()) } else { UIButtonConfiguration::grayButtonConfiguration(mtm()) };
                    if *on {
                        face_of.setBaseBackgroundColor(Some(&accent));
                    }
                    face_of.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
                    let letters = if *on { UIColor::blackColor() } else { quiet.clone() };
                    face_of.setAttributedTitle(Some(&written(called, &face(BODY, 14.0), &letters, 0.0)));
                    let key = UIButton::buttonWithConfiguration_primaryAction(&face_of, None);
                    key.setFrame(CGRect::new(CGPoint::new(k as f64 * 64.0, 1.0), CGSize::new(60.0, 34.0)));
                    key.setTag(tag * 10 + k as isize);
                    // SAFETY: this page outlives its rows, and has this method.
                    unsafe { key.addTarget_action_forControlEvents(Some(self), sel!(also:), UIControlEvents::TouchUpInside) };
                    over.addSubview(&key);
                }
                cell.setAccessoryView(Some(&over));
                says(if act.is_some() { "square.grid.2x2" } else { "square.grid.2x2.fill" }, &quiet, name, "", false)
            }
            Row::Parts { .. } | Row::Song { .. } | Row::Keys(_) | Row::Pad | Row::Figures(_) | Row::Went { .. } | Row::Alarm { .. } | Row::Hour(_) | Row::Span(_) | Row::Before(_) | Row::Days(_) | Row::Timer(_) => {
                self.builds(cell, row, tag);
                if !matches!(row, Row::Parts { .. } | Row::Pad | Row::Song { .. }) {
                    cell.setBackgroundConfiguration(Some(&back));
                }
                return;
            }
            Row::Reads { line, large } => {
                let is = says("", &accent, line, "", false);
                if *large {
                    is.textProperties().setFont(&face(BODY, 24.0));
                }
                is
            }
            Row::Says(line) => {
                let is = says("", &accent, line, "", false);
                is.textProperties().setColor(&muted);
                is
            }
            Row::Switch { icon, name, more, on, .. } => {
                let switch = UISwitch::new(mtm());
                switch.setOn(*on);
                switch.setOnTintColor(Some(&accent));
                switch.setTag(tag);
                // SAFETY: this page outlives its rows, and has this method.
                unsafe { switch.addTarget_action_forControlEvents(Some(self), sel!(switched:), UIControlEvents::ValueChanged) };
                cell.setAccessoryView(Some(&switch));
                says(icon, &quiet, name, more, false)
            }
            Row::Size { name, more, at, least, most, .. } => {
                let over = UIView::initWithFrame(UIView::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(132.0, 54.0)));
                let figure = UILabel::initWithFrame(UILabel::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(132.0, 20.0)));
                figure.setText(Some(&text(&format!("{:.0} %", at * 100.0))));
                figure.setTextAlignment(NSTextAlignment::Right);
                // SAFETY: a plain colour, and one of Apple's own faces.
                unsafe {
                    figure.setTextColor(Some(&muted));
                    figure.setFont(Some(&face(BODY, 14.0)));
                }
                figure.setTag(-1);
                let slider = UISlider::initWithFrame(UISlider::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 20.0), CGSize::new(132.0, 34.0)));
                slider.setMinimumValue(*least as f32);
                slider.setMaximumValue(*most as f32);
                slider.setValue(*at as f32);
                slider.setTag(tag);
                // SAFETY: as above.
                unsafe {
                    slider.addTarget_action_forControlEvents(Some(self), sel!(slides:), UIControlEvents::ValueChanged);
                    slider.addTarget_action_forControlEvents(Some(self), sel!(slid:), UIControlEvents::TouchUpInside | UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel);
                }
                over.addSubview(&figure);
                over.addSubview(&slider);
                cell.setAccessoryView(Some(&over));
                says("", &accent, name, more, false)
            }
            Row::Choice { name, more, at, all, sets } => {
                let keys: Vec<Retained<UIMenuElement>> = (all.iter())
                    .map(|(id, called)| {
                        let (to, of, page) = (id.clone(), sets.clone(), self.ivars().id.clone());
                        let chosen = RcBlock::new(move |_: NonNull<UIAction>| {
                            set(&of, json!(to));
                            // (What counts for an alarm changes when it rings, which stands on that page too.)
                            each(|screen| if screen.ivars().id == page { if of == Sets::Of("counts") { screen.sees() } else { screen.keeps() } });
                        });
                        // SAFETY: the block stays with the key.
                        let key = unsafe { UIAction::actionWithTitle_image_identifier_handler(&text(called), None, None, RcBlock::as_ptr(&chosen), mtm()) };
                        key.setState(if id == at { UIMenuElementState::On } else { UIMenuElementState::Off });
                        Retained::into_super(key)
                    })
                    .collect();
                let face = UIButtonConfiguration::plainButtonConfiguration(mtm());
                face.setTitleLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                face.setBaseForegroundColor(Some(&accent));
                face.setContentInsets(NSDirectionalEdgeInsets { top: 6.0, leading: 0.0, bottom: 6.0, trailing: 0.0 });
                face.setIndicator(UIButtonConfigurationIndicator::Popup);
                let key = UIButton::buttonWithConfiguration_primaryAction(&face, None);
                key.setMenu(Some(&UIMenu::menuWithChildren(&NSArray::from_retained_slice(&keys), mtm())));
                key.setShowsMenuAsPrimaryAction(true);
                key.setChangesSelectionAsPrimaryAction(true);
                key.sizeToFit();
                let size = key.frame().size;
                key.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(size.width.clamp(44.0, 168.0), size.height.max(34.0))));
                cell.setAccessoryView(Some(&key));
                says("", &accent, name, more, false)
            }
            Row::Field { name, text: is, hidden, sets: Sets::Here(here), .. } if !matches!(*here, "sets" | "reps" | "weight" | "secs") => {
                let stands = self.ivars().typed.borrow().get(here).cloned().unwrap_or_else(|| is.clone());
                let inside = cell.contentView();
                let all = inside.bounds();
                let (fills, near) = (UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight, edge());
                let place = CGRect::new(CGPoint::new(near, 0.0), CGSize::new(all.size.width - 2.0 * near, all.size.height));
                // (Only what is sent to the PC may be many lines.)
                if *here != "text" {
                    let field = UITextField::initWithFrame(UITextField::alloc(mtm()), place);
                    field.setAutoresizingMask(fills);
                    field.setPlaceholder(Some(&text(name)));
                    // SAFETY: known messages of a field; the phone's password manager fills it by what it is for.
                    unsafe {
                        if *hidden {
                            let _: () = msg_send![&field, setSecureTextEntry: true];
                            // (What Samsung shows is no password of Sir's.)
                            if *here != "shown" {
                                let _: () = msg_send![&field, setTextContentType: if *here == "new" { UITextContentTypeNewPassword } else { UITextContentTypePassword }];
                            }
                        }
                        if matches!(*here, "number" | "key") {
                            let _: () = msg_send![&field, setKeyboardType: UIKeyboardType::NumberPad];
                        }
                        // (Whoever logs in is known by their name as it is, and the phone may know both.)
                        if matches!(self.ivars().id, Id::Gate | Id::Join) {
                            let _: () = msg_send![&field, setAutocapitalizationType: UITextAutocapitalizationType::None];
                            let _: () = msg_send![&field, setAutocorrectionType: UITextAutocorrectionType::No];
                            if *here == "name" {
                                let _: () = msg_send![&field, setTextContentType: UITextContentTypeUsername];
                            }
                        }
                    }
                    self.hears(&field, tag, &ink, &body);
                    field.setText(Some(&text(&stands)));
                    inside.addSubview(&field);
                } else {
                    let field = UITextView::initWithFrame(UITextView::alloc(mtm()), CGRect::new(CGPoint::new(near - 5.0, 4.0), CGSize::new(all.size.width - 2.0 * near + 10.0, all.size.height - 8.0)));
                    field.setAutoresizingMask(fills);
                    field.setBackgroundColor(Some(&UIColor::clearColor()));
                    field.setFont(Some(&body));
                    field.setTextColor(Some(&ink));
                    field.setText(Some(&text(&stands)));
                    field.setTag(tag);
                    // SAFETY: this page outlives its rows.
                    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
                    field.setAccessibilityLabel(Some(&text(name)), mtm());
                    inside.addSubview(&field);
                }
                cell.setBackgroundConfiguration(Some(&back));
                return;
            }
            Row::Field { name, more, text: is, sets, .. } => {
                let field = UITextField::initWithFrame(UITextField::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(140.0, 34.0)));
                field.setTextAlignment(NSTextAlignment::Right);
                self.hears(&field, tag, &accent, &body);
                let figure = if let Sets::Here(here) = sets { Some(*here) } else { None };
                if figure.is_some() {
                    // SAFETY: a known message of a field.
                    let _: () = unsafe { msg_send![&field, setKeyboardType: if figure == Some("weight") { UIKeyboardType::DecimalPad } else { UIKeyboardType::NumberPad }] };
                }
                field.setText(Some(&text(&figure.map_or_else(|| is.clone(), |here| self.stands_in(here)))));
                field.setPlaceholder(Some(&text("Empty")));
                field.setAccessibilityLabel(Some(&text(name)), mtm());
                cell.setAccessoryView(Some(&field));
                says("", &accent, name, more, false)
            }
        };
        cell.setContentConfiguration(Some(ProtocolObject::from_ref(&*content)));
        cell.setBackgroundConfiguration(Some(&back));
    }

    /// A small key at the end of a row.
    fn aside(&self, icon: &str, name: &str, tag: isize, tint: &UIColor) -> Retained<UIButton> {
        let key = UIButton::buttonWithType(UIButtonType::System, mtm());
        key.setImage_forState(UIImage::systemImageNamed(&text(icon)).as_deref(), UIControlState::Normal);
        // SAFETY: a plain colour; this page outlives its rows, and has this method.
        unsafe {
            key.setTintColor(Some(tint));
            key.addTarget_action_forControlEvents(Some(self), sel!(also:), UIControlEvents::TouchUpInside);
        }
        key.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(44.0, 44.0)));
        key.setTag(tag);
        key.setAccessibilityLabel(Some(&text(name)), mtm());
        key
    }

    /// The rows that are more than a line of words: parts to choose from, what plays, keys beside one another, the TV's arrows, figures.
    fn builds(&self, cell: &UITableViewCell, row: &Row, tag: isize) {
        let Look { accent, ink, muted, .. } = Look::now();
        let over = cell.contentView();
        cell.setBackgroundColor(Some(&UIColor::clearColor()));
        // (Laid out as wide as a new cell is; what is flexible goes along as soon as it has the width of the list.)
        let wide = over.bounds().size.width;
        let (left, grows, right) = (UIViewAutoresizing::FlexibleLeftMargin, UIViewAutoresizing::FlexibleWidth, UIViewAutoresizing::FlexibleRightMargin);
        let (middle, column) = (left | right, left | grows | right);
        let edge = edge();
        let label = |what: &str, letters: &UIFont, colour: &UIColor, (x, y, w, h): (f64, f64, f64, f64), side: NSTextAlignment, goes: UIViewAutoresizing| {
            let is = UILabel::initWithFrame(UILabel::alloc(mtm()), CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)));
            is.setText(Some(&text(what)));
            is.setTextAlignment(side);
            is.setAdjustsFontSizeToFitWidth(true);
            is.setAutoresizingMask(goes);
            // SAFETY: a plain colour, and a face.
            unsafe {
                is.setTextColor(Some(colour));
                is.setFont(Some(letters));
            }
            over.addSubview(&is);
            is
        };
        match row {
            Row::Parts { all, at } => {
                let names: Vec<Retained<AnyObject>> = all.iter().map(|(name, _)| Retained::into_super(Retained::into_super(text(name)))).collect();
                // SAFETY: names are what it takes.
                let parts = unsafe { UISegmentedControl::initWithItems(UISegmentedControl::alloc(mtm()), Some(&NSArray::from_retained_slice(&names))) };
                parts.setFrame(CGRect::new(CGPoint::new(0.0, 6.0), CGSize::new(wide, 38.0)));
                parts.setAutoresizingMask(grows);
                parts.setSelectedSegmentIndex(*at as isize);
                wears(&parts, &Look::now());
                parts.setTag(tag);
                // SAFETY: this page outlives its rows, and has this method.
                unsafe { parts.addTarget_action_forControlEvents(Some(self), sel!(turned:), UIControlEvents::ValueChanged) };
                over.addSubview(&parts);
            }
            Row::Song { title, artist, at, long, plays } => {
                let size = 210.0;
                let cover = UIImageView::initWithFrame(UIImageView::alloc(mtm()), CGRect::new(CGPoint::new((wide - size) / 2.0, 10.0), CGSize::new(size, size)));
                cover.setAutoresizingMask(middle);
                cover.setBackgroundColor(Some(&UIColor::colorWithWhite_alpha(1.0, 0.07)));
                cover.layer().setCornerRadius(18.0);
                cover.setClipsToBounds(true);
                cover.setContentMode(UIViewContentMode::Center);
                cover.setImage(UIImage::systemImageNamed_withConfiguration(&text("music.note"), Some(&UIImageSymbolConfiguration::configurationWithPointSize_weight(54.0, UIImageSymbolWeight::Light))).as_deref());
                // SAFETY: a plain colour.
                unsafe { cover.setTintColor(Some(&muted)) };
                over.addSubview(&cover);
                covers(title, cover);
                label(title, &face(HEAD, 22.0), &ink, (8.0, 230.0, wide - 16.0, 30.0), NSTextAlignment::Center, grows);
                label(artist, &face(BODY, 16.0), &muted, (8.0, 260.0, wide - 16.0, 22.0), NSTextAlignment::Center, grows);
                let way = UIProgressView::initWithProgressViewStyle(UIProgressView::alloc(mtm()), UIProgressViewStyle::Default);
                way.setFrame(CGRect::new(CGPoint::new(8.0, 302.0), CGSize::new(wide - 16.0, 4.0)));
                way.setAutoresizingMask(grows);
                way.setProgressTintColor(Some(&accent));
                way.setHidden(*long <= 0.0);
                over.addSubview(&way);
                let small = face(BODY, 13.0);
                let gone = label(&if *long > 0.0 { clocked(*at) } else { String::new() }, &small, &muted, (8.0, 314.0, 80.0, 18.0), NSTextAlignment::Left, right);
                label(&if *long > 0.0 { clocked(*long) } else { String::new() }, &small, &muted, (wide - 88.0, 314.0, 80.0, 18.0), NSTextAlignment::Right, left);
                let _ = plays;
                *self.ivars().song.borrow_mut() = Some((way, gone, Instant::now()));
                self.ticks();
            }
            Row::Keys(keys) => {
                let (each, high) = (wide / keys.len() as f64, if keys.iter().any(|key| key.large) { 92.0 } else { 62.0 });
                for (k, one) in keys.iter().enumerate() {
                    let x = each * k as f64;
                    if one.act == WORD {
                        label(&one.name, &face(BODY, 17.0), &ink, (x, 0.0, each, high), NSTextAlignment::Center, column);
                        continue;
                    }
                    let key = self.button(one, tag * 10 + k as isize);
                    if one.large {
                        key.setFrame(CGRect::new(CGPoint::new(x + each / 2.0 - 36.0, 10.0), CGSize::new(72.0, 72.0)));
                        key.setAutoresizingMask(middle);
                    } else {
                        key.setFrame(CGRect::new(CGPoint::new(x, 0.0), CGSize::new(each, high)));
                        key.setAutoresizingMask(column);
                    }
                    over.addSubview(&key);
                }
            }
            Row::Pad => {
                let (size, half) = (212.0, 118.0);
                let holds = UIView::initWithFrame(UIView::alloc(mtm()), CGRect::new(CGPoint::new(wide / 2.0 - half, 0.0), CGSize::new(2.0 * half, 2.0 * half)));
                holds.setAutoresizingMask(middle);
                over.addSubview(&holds);
                let round = pane(size / 2.0);
                round.setFrame(CGRect::new(CGPoint::new(half - size / 2.0, half - size / 2.0), CGSize::new(size, size)));
                round.setUserInteractionEnabled(false);
                holds.addSubview(&round);
                for (k, ((x, y), icon, name, what)) in PAD.iter().enumerate() {
                    let one = Key { icon, name: name.to_string(), act: Act::Tv(json!({ "key": what })), large: *what == "ok", again: *what != "ok" };
                    let key = self.button(&one, tag * 10 + k as isize);
                    let large = if *what == "ok" { 74.0 } else { 66.0 };
                    key.setFrame(CGRect::new(CGPoint::new(half + x * 70.0 - large / 2.0, half + y * 70.0 - large / 2.0), CGSize::new(large, large)));
                    holds.addSubview(&key);
                }
            }
            Row::Figures(all) => {
                let each = wide / all.len().max(1) as f64;
                for (k, (name, is)) in all.iter().enumerate() {
                    label(is, &face(HEAD, 24.0), &ink, (each * k as f64, 14.0, each, 32.0), NSTextAlignment::Center, column);
                    label(name, &face(BODY, 13.0), &muted, (each * k as f64, 48.0, each, 20.0), NSTextAlignment::Center, column);
                }
            }
            Row::Went { name, is, all, from, to } => {
                label(name, &face(BODY, 17.5), &ink, (edge, 12.0, wide - 116.0 - edge, 28.0), NSTextAlignment::Left, grows);
                label(is, &face(HEAD, 17.5), &accent, (wide - 100.0 - edge, 12.0, 100.0, 28.0), NSTextAlignment::Right, left);
                if all.len() > 1 {
                    let small = face(BODY, 13.0);
                    label(from, &small, &muted, (edge, 112.0, 120.0, 18.0), NSTextAlignment::Left, right);
                    label(to, &small, &muted, (wide - 120.0 - edge, 112.0, 120.0, 18.0), NSTextAlignment::Right, left);
                    let line = Line::new(all.clone(), accent.clone());
                    line.setFrame(CGRect::new(CGPoint::new(edge, 46.0), CGSize::new(wide - 2.0 * edge, 62.0)));
                    line.setAutoresizingMask(grows);
                    over.addSubview(&line);
                }
            }
            Row::Alarm { time, more, on, .. } => {
                let tall = self.tall_of(row);
                label(time, &face(HEAD, 42.0), if *on { &ink } else { &muted }, (edge, 8.0, wide - 94.0 - edge, 46.0), NSTextAlignment::Left, grows);
                label(more, &face(BODY, 15.0), &muted, (edge, 54.0, wide - 94.0 - edge, tall - 62.0), NSTextAlignment::Left, grows).setNumberOfLines(2);
                let switch = UISwitch::new(mtm());
                let size = switch.frame().size;
                switch.setFrame(CGRect::new(CGPoint::new(wide - edge - size.width, (tall - size.height) / 2.0), size));
                switch.setAutoresizingMask(left);
                switch.setOn(*on);
                switch.setOnTintColor(Some(&accent));
                switch.setTag(tag);
                switch.setAccessibilityLabel(Some(&text(&format!("{time} {more}"))), mtm());
                // SAFETY: this page outlives its rows, and has this method.
                unsafe { switch.addTarget_action_forControlEvents(Some(self), sel!(switched:), UIControlEvents::ValueChanged) };
                over.addSubview(&switch);
            }
            Row::Hour(at) => {
                let wheels = UIDatePicker::initWithFrame(UIDatePicker::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(wide, 190.0)));
                wheels.setDatePickerMode(UIDatePickerMode::Time);
                wheels.setPreferredDatePickerStyle(UIDatePickerStyle::Wheels);
                wheels.setAutoresizingMask(grows);
                if let Some(at) = alarms::moment_of(at) {
                    wheels.setDate(&NSDate::dateWithTimeIntervalSince1970(at));
                }
                // SAFETY: this page outlives its rows, and has this method.
                unsafe { wheels.addTarget_action_forControlEvents(Some(self), sel!(hour:), UIControlEvents::ValueChanged) };
                over.addSubview(&wheels);
            }
            Row::Span(_) | Row::Before(_) => {
                let stand = match row {
                    Row::Before(minutes) => vec![minutes / 60, minutes % 60],
                    Row::Span(secs) => vec![secs / 3600, secs / 60 % 60, secs % 60],
                    _ => Vec::new(),
                };
                let wheels = UIPickerView::initWithFrame(UIPickerView::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(wide, 190.0)));
                wheels.setAutoresizingMask(grows);
                wheels.setDataSource(Some(ProtocolObject::from_ref(self)));
                wheels.setDelegate(Some(ProtocolObject::from_ref(self)));
                for (wheel, at) in stand.into_iter().enumerate() {
                    wheels.selectRow_inComponent_animated(at as isize, wheel as isize, false);
                }
                over.addSubview(&wheels);
            }
            Row::Days(days) => {
                let (each, black) = ((wide - 20.0) / 7.0, UIColor::blackColor());
                for (k, (letter, name)) in [("M", "Monday"), ("T", "Tuesday"), ("W", "Wednesday"), ("T", "Thursday"), ("F", "Friday"), ("S", "Saturday"), ("S", "Sunday")].into_iter().enumerate() {
                    let look = if days[k] { UIButtonConfiguration::filledButtonConfiguration(mtm()) } else { UIButtonConfiguration::grayButtonConfiguration(mtm()) };
                    if days[k] {
                        look.setBaseBackgroundColor(Some(&accent));
                    }
                    look.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
                    look.setContentInsets(NSDirectionalEdgeInsets { top: 0.0, leading: 0.0, bottom: 0.0, trailing: 0.0 });
                    look.setAttributedTitle(Some(&written(letter, &face(HEAD, 16.0), if days[k] { &black } else { &ink }, 0.0)));
                    let key = UIButton::buttonWithConfiguration_primaryAction(&look, None);
                    key.setFrame(CGRect::new(CGPoint::new(10.0 + each * k as f64 + each / 2.0 - 20.0, 11.0), CGSize::new(40.0, 40.0)));
                    key.setAutoresizingMask(middle);
                    key.setTag(tag * 10 + k as isize);
                    key.setAccessibilityLabel(Some(&text(name)), mtm());
                    // SAFETY: this page outlives its rows, and has this method.
                    unsafe { key.addTarget_action_forControlEvents(Some(self), sel!(day:), UIControlEvents::TouchUpInside) };
                    over.addSubview(&key);
                }
            }
            Row::Timer(timer) => {
                let (left_ms, rests) = (timer.left(alarms::now()), timer.rests.is_some());
                let figure = label(&figures(left_ms), &face(HEAD, 42.0), if rests { &muted } else { &ink }, (edge, 8.0, wide - 124.0 - edge, 46.0), NSTextAlignment::Left, grows);
                let long = alarms::spoken(timer.long * 1000);
                label(&if timer.name.is_empty() { long } else { format!("{} · {long}", timer.name) }, &face(BODY, 15.0), &muted, (edge, 54.0, wide - 124.0 - edge, 22.0), NSTextAlignment::Left, grows);
                let mut counts = self.ivars().counts.borrow_mut();
                counts.retain(|(_, one)| one.id != timer.id);
                counts.push((figure, timer.clone()));
                for (k, (icon, name)) in [(if rests { "play.fill" } else { "pause.fill" }, if rests { "Go on" } else { "Pause" }), ("xmark", "Cancel")].into_iter().enumerate() {
                    let look = UIButtonConfiguration::grayButtonConfiguration(mtm());
                    look.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
                    look.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
                    look.setBaseForegroundColor(Some(if k == 0 { &accent } else { &ink }));
                    let key = UIButton::buttonWithConfiguration_primaryAction(&look, None);
                    key.setFrame(CGRect::new(CGPoint::new(wide - 100.0 - edge + 54.0 * k as f64, 20.0), CGSize::new(46.0, 46.0)));
                    key.setAutoresizingMask(left);
                    key.setTag(tag * 10 + k as isize);
                    key.setAccessibilityLabel(Some(&text(name)), mtm());
                    // SAFETY: this page outlives its rows, and has this method.
                    unsafe { key.addTarget_action_forControlEvents(Some(self), sel!(timing:), UIControlEvents::TouchUpInside) };
                    over.addSubview(&key);
                }
            }
            _ => {}
        }
    }

    /// How tall an alarm's row is: a reason that is longer than the row is wide has two lines.
    fn tall_of(&self, row: &Row) -> f64 {
        let wide = self.tableView().map_or(402.0, |table| table.frame().size.width);
        if matches!(row, Row::Alarm { more, .. } if more.chars().count() as f64 * 6.8 > wide - 150.0) { 106.0 } else { 86.0 }
    }

    /// One key beside others.
    fn button(&self, one: &Key, tag: isize) -> Retained<UIButton> {
        let Look { accent, ink, .. } = Look::now();
        let look = if one.large { UIButtonConfiguration::filledButtonConfiguration(mtm()) } else { UIButtonConfiguration::plainButtonConfiguration(mtm()) };
        if one.large {
            // (A round one.)
            look.setBaseBackgroundColor(Some(&accent));
            look.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        }
        let colour = if one.large { UIColor::blackColor() } else { ink };
        if one.icon.is_empty() {
            // (On one line, as narrow as its place may be.)
            look.setTitleLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            look.setContentInsets(NSDirectionalEdgeInsets { top: 6.0, leading: 2.0, bottom: 6.0, trailing: 2.0 });
            look.setAttributedTitle(Some(&written(&one.name, &face(BODY, 17.5), &colour, 0.0)));
        } else {
            look.setImage(UIImage::systemImageNamed(&text(one.icon)).as_deref());
            look.setPreferredSymbolConfigurationForImage(Some(&UIImageSymbolConfiguration::configurationWithPointSize_weight(if one.large { 28.0 } else { 20.0 }, UIImageSymbolWeight::Medium)));
        }
        look.setBaseForegroundColor(Some(&colour));
        let key = UIButton::buttonWithConfiguration_primaryAction(&look, None);
        key.setTag(tag);
        key.setAccessibilityLabel(Some(&text(&one.name)), mtm());
        // SAFETY: this page outlives its rows, and has these methods.
        unsafe {
            key.addTarget_action_forControlEvents(Some(self), sel!(holds:), UIControlEvents::TouchDown);
            key.addTarget_action_forControlEvents(Some(self), sel!(pressed:), UIControlEvents::TouchUpInside);
            key.addTarget_action_forControlEvents(Some(self), sel!(lets:), UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel);
        }
        key
    }

    /// A field tells this page of its keyboard and its words.
    fn hears(&self, field: &UITextField, tag: isize, ink: &UIColor, body: &UIFont) {
        field.setTag(tag);
        field.setFont(Some(body));
        // SAFETY: known messages of a field; this page outlives its rows, and has these methods.
        unsafe {
            let _: () = msg_send![field, setTextColor: ink];
            let _: () = msg_send![field, setReturnKeyType: UIReturnKeyType::Done];
            field.addTarget_action_forControlEvents(Some(self), sel!(typing:), UIControlEvents::EditingDidBegin);
            field.addTarget_action_forControlEvents(Some(self), sel!(typed:), UIControlEvents::EditingChanged);
            field.addTarget_action_forControlEvents(Some(self), sel!(left:), UIControlEvents::EditingDidEnd);
        }
        field.setDelegate(Some(ProtocolObject::from_ref(self)));
    }
}

/// Where the letters of a row begin: so much Apple's own rows leave at each side.
fn edge() -> f64 {
    if UIDevice::currentDevice(mtm()).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad { 20.0 } else { 16.0 }
}

/// A choice of a few in his colours: black letters on the one that is chosen.
pub fn wears(parts: &UISegmentedControl, look: &Look) {
    parts.setSelectedSegmentTintColor(Some(&look.accent));
    for (state, colour) in [(UIControlState::Normal, look.ink.clone()), (UIControlState::Selected, UIColor::blackColor())] {
        // SAFETY: a face and a colour are what these names stand for.
        unsafe {
            let worn = NSDictionary::from_retained_objects(&[NSFontAttributeName, NSForegroundColorAttributeName], &[Retained::cast_unchecked::<AnyObject>(face(BODY, 15.0)), Retained::cast_unchecked(colour)]);
            parts.setTitleTextAttributes_forState(Some(&worn), state);
        }
    }
}

/// The TV's arrows about its OK: where each stands, what it shows, what it is called, and what the TV calls it.
const PAD: [((f64, f64), &str, &str, &str); 5] = [((0.0, -1.0), "chevron.up", "Up", "up"), ((-1.0, 0.0), "chevron.left", "Left", "left"), ((0.0, 0.0), "", "OK", "ok"), ((1.0, 0.0), "chevron.right", "Right", "right"), ((0.0, 1.0), "chevron.down", "Down", "down")];

/// The cover of a song, as soon as the PC has it.
fn covers(title: &str, into: Retained<UIImageView>) {
    cover_of(title, move |cover| {
        into.setContentMode(UIViewContentMode::ScaleAspectFill);
        into.setImage(Some(cover));
    });
}

/// … for whatever wants it. (The last few are kept.)
fn cover_of(title: &str, then: impl FnOnce(&UIImage) + 'static) {
    thread_local! {
        static KEPT: RefCell<Vec<(String, Retained<UIImage>)>> = const { RefCell::new(Vec::new()) };
    }
    if let Some(cover) = KEPT.with(|k| k.borrow().iter().find(|(of, _)| of == title).map(|(_, cover)| cover.clone())) {
        return then(&cover);
    }
    let (of, asked): (String, String) = (title.to_string(), title.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect());
    let then = MainThreadBound::new(then, mtm());
    let _ = std::thread::Builder::new().name("cover".into()).stack_size(512 * 1024).spawn(move || {
        let got = PARTS.get().and_then(|parts| Pc(parts.door.address()).ask("GET", &format!("/api/cover?of={asked}"), None, Duration::from_secs(15)).ok()).filter(|(status, _)| *status == 200);
        let Some((_, file)) = got else { return };
        on_main(move || {
            if let Some(cover) = UIImage::imageWithData(&NSData::with_bytes(&file)) {
                then.into_inner(mtm())(&cover);
                KEPT.with(|k| {
                    let mut all = k.borrow_mut();
                    all.truncate(7);
                    all.insert(0, (of, cover));
                });
            }
        });
    });
}

/// For a picture: a part of the Control page, with a TV that says how it is.
#[cfg(feature = "demo")]
pub fn control(part: Part) {
    stage(|s| {
        (s.know.part, s.know.wired) = (part, true);
        s.know.tv = json!({ "known": true, "on": true, "volume": 12, "channels": [{ "name": "ZDF", "number": 2 }, { "name": "ARD", "number": 1 }], "apps": [{ "name": "Netflix", "front": true }] });
    });
    lies_over(Some("control"));
    each(Screen::sees);
    toast("Volume is at 40 percent, Sir.");
}

/// For a picture: that page, opened as by a touch.
#[cfg(feature = "demo")]
pub fn opens(id: Id) {
    lies_over(Some("more"));
    if let Some(Some(nav)) = stage(|s| s.nav()) {
        nav.pushViewController_animated(&Screen::new(id), false);
    }
}
