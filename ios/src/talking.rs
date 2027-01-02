//! The Talk page: him, drawn by the phone's graphics chip, what was said, and the keys to talk, to write and to have him listen.
//! What is said is kept in `talk.rs`; who hears and speaks is the `hub`.

use crate::app::{mtm, on_main, PARTS};
use crate::him::{Him, Moment};
use crate::screens::{colour, face, pane, says as word_to_sir, text, toast, with_the_pc, Look, BODY};
use crate::talk::{steers, whose, word, Opens, Order, Talk, Who};
use base64::Engine;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSIndexPath, NSRunLoop, NSRunLoopCommonModes, NSURL};
use objc2_quartz_core::{CACurrentMediaTime, CADisplayLink, CAFrameRateRange, CAMetalLayer, CATransaction};
use objc2_ui_kit::*;
use serde_json::{json, Value};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// What goes on between Sir and him.
#[derive(Default)]
struct Now {
    /// Which of his cores the PC says he wears (None: it has said nothing yet).
    complex: Option<bool>,
    talk: Talk,
    state: Value,
    /// No way to him at all.
    lost: bool,
    /// Sir speaks at the talk key, and how loud.
    hears: bool,
    sirs: f32,
    /// Hands-free, and whether he hears anything.
    ear: bool,
    well: bool,
    /// What he says, a piece after the other: its wave, how many samples of it a second, and when it begins to sound.
    says: VecDeque<(Vec<f32>, f32, Instant)>,
    /// Why he hears nothing though he is to, as it was said last.
    why: String,
    loud: f32,
    aloud: bool,
    at: String,
}

thread_local! {
    static NOW: RefCell<Now> = RefCell::default();
    static SCREEN: OnceCell<Retained<TalkScreen>> = const { OnceCell::new() };
}

fn now<R>(f: impl FnOnce(&mut Now) -> R) -> R {
    NOW.with(|n| f(&mut n.borrow_mut()))
}

fn screen<R>(f: impl FnOnce(&TalkScreen) -> R) -> Option<R> {
    SCREEN.with(|s| s.get().cloned()).map(|s| f(&s))
}

/// The page, made once.
pub fn build(at: &str) -> Retained<UIViewController> {
    now(|n| (n.at, n.aloud, n.well) = (at.to_string(), true, true));
    let screen = TalkScreen::new();
    SCREEN.with(|s| _ = s.set(screen.clone()));
    Retained::into_super(screen)
}

// ---- what is said ----

/// Sir wrote it, or touched a key that says it.
pub fn chat(what: &str) {
    asks(what, None);
}

/// … about a photo of his.
pub fn photo(what: &str, photo: String) {
    asks(what, Some(photo));
}

fn asks(what: &str, photo: Option<String>) {
    let what = what.trim().to_string();
    if what.is_empty() || now(|n| n.talk.waits()) {
        return;
    }
    hush();
    // (Who writes while he listens at the talk key has thought better of it.)
    if now(|n| n.hears) {
        ends(true);
    }
    now(|n| n.talk.asks(Some(&what)));
    shows();
    let at = now(|n| n.at.clone());
    with_the_pc(
        move |pc| {
            let mut body = json!({ "text": what, "views": true, "at": at });
            if let Some(photo) = photo {
                body["image"] = json!(photo);
            }
            let body = body.to_string();
            Some(match pc.ask("POST", "/api/chat", Some(("application/json", body.as_bytes())), Duration::from_secs(190)) {
                Ok((_, body)) => serde_json::from_slice(&body).unwrap_or_else(|_| json!({ "error": "The PC said nothing that can be read." })),
                Err(why) => json!({ "error": why }),
            })
        },
        |answer| {
            #[cfg(feature = "demo")]
            let answer = answer.map(|_| json!({ "reply": "It is 9:41, Sir." }));
            let answer = answer.unwrap_or_default();
            // (Asked from a window of his, which goes on standing there: what he says is read over it.)
            if let Some(says) = ["reply", "error", "did"].iter().find_map(|name| answer[*name].as_str().filter(|says| !says.trim().is_empty())).filter(|_| crate::window::stands()) {
                toast(says);
            }
            if answer["tv"] != true && now(|n| n.aloud) {
                let (reply, hub) = (answer["reply"].as_str().unwrap_or("").to_string(), PARTS.get().map(|parts| parts.hub.clone()));
                if let Some(hub) = hub.filter(|_| !reply.is_empty()) {
                    let _ = std::thread::Builder::new().name("says".into()).spawn(move || hub.say(&reply));
                }
            }
            came(now(|n| n.talk.answered(&answer)));
        },
    );
}

/// Opens the page with words to go on with.
pub fn write(words: &str) {
    screen(|s| {
        s.ivars().field.setText(Some(&text(words)));
        s.writes(true);
    });
}

fn hush() {
    if let Some(parts) = PARTS.get() {
        parts.hub.hush();
    }
}

/// An answer came; a window of his that is to open at once does.
fn came(opens: Option<Opens>) {
    shows();
    if let Some(opens) = opens {
        opened(&opens);
    }
}

fn opened(what: &Opens) {
    match what {
        Opens::Window(id, title) => crate::screens::window(id, title),
        Opens::Link(link) => crate::screens::opens_link(link),
        Opens::File(id, name) => {
            let (path, name) = (format!("/api/airdrop/file?id={id}"), name.replace('/', "-"));
            with_the_pc(
                move |pc| {
                    let (_, body) = pc.ask("GET", &path, None, Duration::from_secs(300)).ok().filter(|(status, _)| *status == 200)?;
                    let file = std::env::temp_dir().join(name);
                    std::fs::write(&file, body).ok()?;
                    Some(json!(file.to_string_lossy()))
                },
                |file| {
                    let Some(file) = file.as_ref().and_then(Value::as_str) else { return word_to_sir("The file did not come.") };
                    let what: Retained<NSArray> = NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(NSURL::fileURLWithPath(&text(file))))]);
                    // SAFETY: a file's address is something that can be shared.
                    let sheet = unsafe { UIActivityViewController::initWithActivityItems_applicationActivities(UIActivityViewController::alloc(mtm()), &what, None) };
                    screen(|s| {
                        // (An iPad hangs it on something.)
                        if let Some(over) = sheet.popoverPresentationController() {
                            over.setSourceView(Some(&s.ivars().log));
                        }
                        s.presentViewController_animated_completion(&sheet, true, None);
                    });
                },
            );
        }
    }
}

/// What the PC said of itself (None: no way to it); and what it wants done here is done.
pub fn state(said: Option<&Value>) {
    let orders = now(|n| {
        n.lost = said.is_none();
        let Some(said) = said else { return Vec::new() };
        let me = n.at.clone();
        n.state = said.clone();
        n.talk.takes(said, &me)
    });
    for order in orders {
        match order {
            Order::Shows(id, title) => crate::screens::window(&id, &title),
            Order::Scans(what) => crate::screens::scans(what),
            Order::Listens { ear, sound } => {
                ear.into_iter().for_each(frees);
                sound.into_iter().for_each(crate::app::listens);
            }
        }
    }
    shows();
    // (Which of his cores it is, is all that an answer can change of his look.)
    if now(|n| { let is = n.state["core"]["complex"] == true; n.complex.replace(is) != Some(is) }) {
        screen(TalkScreen::dresses);
    }
}

pub fn since() -> u64 {
    now(|n| n.talk.since())
}

/// Hands-free, or no longer.
pub fn frees(on: bool) {
    let _ = std::thread::Builder::new().name("ear".into()).spawn(move || {
        let Some(Err(why)) = PARTS.get().map(|parts| parts.hub.ear(on)) else { return };
        on_main(move || notes(&format!("The microphone is not available here: {why}")));
    });
}

/// Nothing of what was said stays.
pub fn forgets() {
    now(|n| {
        n.talk = Talk::default();
        (n.state, n.hears, n.lost) = (Value::Null, false, false);
        n.says.clear();
    });
    shows();
}

/// What the app's own parts tell (`Hub`).
pub fn told(what: &Value) {
    // (Why he hears nothing is said once, over whatever page is looked at.)
    if let Some(why) = what["ear"]["why"].as_str().filter(|why| now(|n| std::mem::replace(&mut n.why, why.to_string())) != *why) {
        toast(why);
    }
    let opens = now(|n| {
        if what["ear"].is_object() {
            (n.ear, n.well) = (what["ear"]["on"] == true, what["ear"]["hears"] == true);
        }
        if let Some(loud) = what["sirs"].as_f64() {
            n.sirs = loud as f32;
        }
        if what["talk"] == "over" && n.hears {
            n.hears = false;
            n.talk.asks(None);
        }
        if what["says"].is_null() && what.get("says").is_some() {
            n.says.clear();
        }
        if let Some(wave) = what["says"]["wave"].as_str().and_then(|wave| base64::engine::general_purpose::STANDARD.decode(wave).ok()) {
            let begins = Instant::now() + Duration::from_millis(what["says"]["in"].as_u64().unwrap_or(0));
            n.says.push_back((wave.iter().map(|v| (f32::from(*v) - 128.0) / 128.0).collect(), what["says"]["rate"].as_f64().unwrap_or(8000.0) as f32, begins));
        }
        if what["heard"].is_object() { n.talk.heard(&what["heard"]) } else { None }
    });
    if let Some(opens) = opens {
        opened(&opens);
    }
    if ["ear", "talk", "says", "heard"].iter().any(|name| what.get(name).is_some()) {
        shows();
    }
}

/// A word of the app's own stands in the conversation.
pub fn notes(what: &str) {
    now(|n| n.talk.adds(Who::Pushed, what));
    shows();
}

pub fn aloud(is: bool) {
    let was = now(|n| std::mem::replace(&mut n.aloud, is));
    if was && !is {
        hush();
    }
}

fn shows() {
    screen(TalkScreen::shows);
}

pub fn dresses() {
    screen(TalkScreen::dresses);
}

pub fn seen(is: bool) {
    screen(|s| s.seen(is));
}

/// He stands on another page meanwhile, so large in the middle of that view of it (None: back on this one). There is one of him.
pub fn hosts(view: Option<(Retained<UIView>, f32)>) {
    screen(|s| {
        let parts = s.ivars();
        let (over, room) = view.as_ref().map_or_else(|| (&parts.stage, parts.stage.bounds()), |(over, large)| (over, reach(over, *large)));
        parts.him.layer.removeFromSuperlayer();
        over.layer().addSublayer(&parts.him.layer);
        stands(&parts.him.layer, room, s.sharp());
        *parts.host.borrow_mut() = view;
        s.seen(true);
        // (He stands there at once, not stretched until the next beat.)
        parts.last.set(0.0);
        s.draws(CACurrentMediaTime());
    });
}

/// His place, at once: nothing of Apple's glides there.
fn stands(layer: &CAMetalLayer, room: CGRect, sharp: f64) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    layer.setFrame(room);
    layer.setContentsScale(sharp);
    CATransaction::commit();
}

/// Whether any of it is on the screen.
fn in_sight(what: &UIView) -> bool {
    what.window().is_some_and(|all| {
        let (at, all) = (what.convertRect_toView(what.bounds(), None), all.frame().size);
        at.origin.y + at.size.height > 0.0 && at.origin.y < all.height && at.origin.x + at.size.width > 0.0 && at.origin.x < all.width
    })
}

/// The room his light takes about the middle of a place he stands on.
fn reach(over: &UIView, large: f32) -> CGRect {
    let (all, far) = (over.bounds().size, f64::from(large) * 2.04);
    CGRect::new(CGPoint::new(all.width / 2.0 - far, all.height / 2.0 - far), CGSize::new(2.0 * far, 2.0 * far))
}

// ---- the page ----

pub struct Parts {
    him: Him,
    /// Another page he stands on meanwhile, and how large there.
    host: RefCell<Option<(Retained<UIView>, f32)>>,
    stage: Retained<UIView>,
    /// At the top: that the PC is not there, or where he is.
    whose: Retained<UILabel>,
    /// Leads to the fingers' page while a view of his stands on the PC.
    steer: Retained<UIButton>,
    word: Retained<UILabel>,
    log: Retained<UITableView>,
    /// His core is a key too: a touch talks, or silences him.
    core: Retained<UIButton>,
    ring: Retained<UIView>,
    mic: Retained<UIButton>,
    write: Retained<UIButton>,
    free: Retained<UIButton>,
    line: Retained<UIVisualEffectView>,
    field: Retained<UITextField>,
    send: Retained<UIButton>,
    /// Stands on the keyboard, or at the bottom where there is none.
    foot: Retained<UIView>,
    beat: OnceCell<Retained<CADisplayLink>>,
    last: Cell<f64>,
    /// How many pictures a second he wants just now.
    rate: Cell<f32>,
    /// Where he stands, and where he is going (x, y, how large).
    spot: Cell<(f32, f32, f32)>,
    goal: Cell<(f32, f32, f32)>,
    /// The rows of the conversation: whose, its words, and what it opens where it is a key.
    rows: RefCell<Vec<(Who, String, Option<Opens>)>>,
    down: Cell<Option<Instant>>,
    writing: Cell<bool>,
}

define_class!(
    // SAFETY: one of Apple's pages, asked and answered on the main thread alone.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiTalkScreen"]
    #[ivars = Parts]
    pub struct TalkScreen;

    unsafe impl NSObjectProtocol for TalkScreen {}
    unsafe impl UIScrollViewDelegate for TalkScreen {}

    impl TalkScreen {
        #[unsafe(method(viewDidLoad))]
        fn is_there(&self) {
            // SAFETY: Apple's own beginning of it.
            let _: () = unsafe { msg_send![super(self), viewDidLoad] };
            self.stands();
        }

        #[unsafe(method(viewDidLayoutSubviews))]
        fn is_laid(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            self.lays();
        }

        #[unsafe(method(beat:))]
        fn beat(&self, link: &CADisplayLink) {
            self.draws(link.timestamp());
        }

        #[unsafe(method(micDown:))]
        fn mic_down(&self, _key: &UIButton) {
            let spoke = now(|n| !n.says.is_empty());
            if now(|n| n.hears) {
                return ends(false);
            }
            self.ivars().down.set((!spoke).then(Instant::now));
            if spoke {
                return hush();
            }
            begins();
        }

        #[unsafe(method(viewWillAppear:))]
        fn comes(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewWillAppear: animated] };
            if let Some(nav) = self.navigationController() {
                nav.setNavigationBarHidden_animated(true, animated);
            }
            if crate::screens::on_talk() {
                hosts(None);
            }
        }

        /// A tap, and he hears when the sentence is over; or the key is held as long as it lasts.
        #[unsafe(method(micUp:))]
        fn mic_up(&self, _key: &UIButton) {
            let Some(down) = self.ivars().down.take() else { return };
            if down.elapsed() < Duration::from_millis(350) {
                if let Some(parts) = PARTS.get() {
                    parts.hub.opens();
                }
            } else {
                ends(false);
            }
        }

        #[unsafe(method(writes:))]
        fn wants_to_write(&self, _key: &UIButton) {
            self.writes(true);
        }

        /// The line itself was touched, which stands there all the time on a wide screen.
        #[unsafe(method(begins:))]
        fn begins(&self, _field: &UITextField) {
            if !self.ivars().writing.get() {
                self.writes(true);
            }
        }

        #[unsafe(method(frees:))]
        fn frees(&self, _key: &UIButton) {
            frees(!now(|n| n.ear));
        }

        #[unsafe(method(steers:))]
        fn steers(&self, _key: &UIButton) {
            crate::screens::goes("touch");
        }

        #[unsafe(method(sends:))]
        fn sends(&self, _key: &UIButton) {
            self.says();
        }

        #[unsafe(method(typed:))]
        fn typed(&self, _field: &UITextField) {
            self.send_is();
        }

        #[unsafe(method(left:))]
        fn left(&self, field: &UITextField) {
            if field.text().is_none_or(|t| t.to_string().trim().is_empty()) {
                self.writes(false);
            }
        }

        #[unsafe(method(tableView:numberOfRowsInSection:))]
        fn rows(&self, _table: &UITableView, _group: isize) -> isize {
            self.ivars().rows.borrow().len() as isize
        }

        #[unsafe(method_id(tableView:cellForRowAtIndexPath:))]
        fn cell(&self, _table: &UITableView, at: &NSIndexPath) -> Retained<UITableViewCell> {
            let cell = UITableViewCell::initWithStyle_reuseIdentifier(UITableViewCell::alloc(mtm()), UITableViewCellStyle::Default, None);
            cell.setBackgroundColor(Some(&UIColor::clearColor()));
            let row = self.ivars().rows.borrow().get(at.row() as usize).cloned();
            if let Some((who, said, opens)) = row {
                fills(&cell, who, &said, opens.is_some());
            }
            cell
        }

        #[unsafe(method(tableView:shouldHighlightRowAtIndexPath:))]
        fn can(&self, _table: &UITableView, at: &NSIndexPath) -> bool {
            self.ivars().rows.borrow().get(at.row() as usize).is_some_and(|(_, _, opens)| opens.is_some())
        }

        #[unsafe(method(tableView:didSelectRowAtIndexPath:))]
        fn touched(&self, table: &UITableView, at: &NSIndexPath) {
            table.deselectRowAtIndexPath_animated(at, true);
            let opens = self.ivars().rows.borrow().get(at.row() as usize).and_then(|(_, _, opens)| opens.clone());
            if let Some(opens) = opens {
                opened(&opens);
            }
        }

        // (A long touch on a line: its words into the clipboard.)
        #[unsafe(method(tableView:shouldShowMenuForRowAtIndexPath:))]
        fn holds(&self, _table: &UITableView, _at: &NSIndexPath) -> bool {
            true
        }
        #[unsafe(method(tableView:canPerformAction:forRowAtIndexPath:withSender:))]
        fn may(&self, _table: &UITableView, does: objc2::runtime::Sel, _at: &NSIndexPath, _who: Option<&objc2::runtime::AnyObject>) -> bool {
            does == sel!(copy:)
        }
        #[unsafe(method(tableView:performAction:forRowAtIndexPath:withSender:))]
        fn copies(&self, _table: &UITableView, _does: objc2::runtime::Sel, at: &NSIndexPath, _who: Option<&objc2::runtime::AnyObject>) {
            if let Some((_, said, _)) = self.ivars().rows.borrow().get(at.row() as usize) {
                // SAFETY: plain words.
                unsafe { UIPasteboard::generalPasteboard().setString(Some(&text(said))) };
            }
        }
    }

    unsafe impl UITextFieldDelegate for TalkScreen {
        #[unsafe(method(textFieldShouldReturn:))]
        fn returns(&self, _field: &UITextField) -> bool {
            self.says();
            true
        }
    }
);

/// One line of the conversation, or a key under it.
fn fills(cell: &UITableViewCell, who: Who, said: &str, key: bool) {
    let (look, is) = (Look::now(), UIListContentConfiguration::cellConfiguration(mtm()));
    is.setText(Some(&text(if said.is_empty() { "\u{2026}" } else { said })));
    is.textProperties().setFont(&face(BODY, if who == Who::Jai || key { 20.0 } else { 16.0 }));
    is.textProperties().setColor(if key { &look.accent } else if who == Who::Jai && !said.is_empty() { &look.ink } else { &look.muted });
    is.setDirectionalLayoutMargins(NSDirectionalEdgeInsets { top: if who == Who::Sir { 12.0 } else { 3.0 }, leading: 22.0, bottom: 3.0, trailing: 22.0 });
    cell.setContentConfiguration(Some(ProtocolObject::from_ref(&*is)));
    cell.setAccessoryType(if key { UITableViewCellAccessoryType::DisclosureIndicator } else { UITableViewCellAccessoryType::None });
}

/// The talk key goes down: he hears until the sentence is over, or the key goes up.
fn begins() {
    if now(|n| n.talk.waits()) {
        return;
    }
    now(|n| (n.hears, n.sirs) = (true, 0.0));
    shows();
    with_the_pc(
        |_| PARTS.get().map(|parts| parts.hub.talk(false)),
        |answer| {
            let answer = answer.unwrap_or_default();
            let opens = now(|n| {
                let waited = !std::mem::take(&mut n.hears);
                if answer["nothing"] == true {
                    return None;
                }
                // (Where the microphone did not open nothing was said that could be over.)
                if !waited {
                    n.talk.asks(None);
                }
                n.talk.answered(&answer)
            });
            came(opens);
        },
    );
}

fn ends(nothing: bool) {
    if let Some(parts) = PARTS.get() {
        parts.hub.talked(nothing);
    }
}

fn key(icon: &str, name: &str, size: f64) -> Retained<UIButton> {
    let look = UIButtonConfiguration::plainButtonConfiguration(mtm());
    look.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
    look.setPreferredSymbolConfigurationForImage(Some(&UIImageSymbolConfiguration::configurationWithPointSize_weight(size, UIImageSymbolWeight::Regular)));
    let key = UIButton::buttonWithConfiguration_primaryAction(&look, None);
    key.setAccessibilityLabel(Some(&text(name)), mtm());
    key.setPointerInteractionEnabled(true);
    key
}

/// A key with its name under its drawing.
fn named(key: &UIButton, icon: &str, name: &str, colour: &UIColor) {
    let Some(look) = key.configuration() else { return };
    look.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
    look.setImagePlacement(NSDirectionalRectEdge::Top);
    look.setImagePadding(6.0);
    look.setContentInsets(NSDirectionalEdgeInsets { top: 0.0, leading: 0.0, bottom: 0.0, trailing: 0.0 });
    look.setTitleLineBreakMode(NSLineBreakMode::ByClipping);
    look.setAttributedTitle(Some(&crate::screens::written(name, &face(BODY, 13.0), colour, 0.0)));
    look.setBaseForegroundColor(Some(colour));
    key.setConfiguration(Some(&look));
}

impl TalkScreen {
    fn new() -> Retained<Self> {
        let none = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
        let parts = Parts {
            him: Him::new(),
            host: RefCell::new(None),
            stage: UIView::new(mtm()),
            whose: UILabel::new(mtm()),
            steer: UIButton::buttonWithConfiguration_primaryAction(&UIButtonConfiguration::plainButtonConfiguration(mtm()), None),
            word: UILabel::new(mtm()),
            log: UITableView::initWithFrame_style(UITableView::alloc(mtm()), none, UITableViewStyle::Plain),
            core: UIButton::buttonWithType(UIButtonType::Custom, mtm()),
            ring: UIView::new(mtm()),
            mic: key("mic.fill", "Talk", 32.0),
            write: key("keyboard", "Write", 22.0),
            free: key("ear", "Hands-free", 22.0),
            line: pane(26.0),
            field: UITextField::new(mtm()),
            send: key("arrow.up", "Send", 20.0),
            foot: UIView::new(mtm()),
            beat: OnceCell::new(),
            last: Cell::new(0.0),
            rate: Cell::new(0.0),
            spot: Cell::new((0.0, 0.0, 0.0)),
            goal: Cell::new((0.0, 0.0, 0.0)),
            rows: RefCell::default(),
            down: Cell::new(None),
            writing: Cell::new(false),
        };
        let this: Allocated<Self> = Self::alloc(mtm());
        let this = this.set_ivars(parts);
        // SAFETY: Apple's own beginning of a page.
        unsafe { msg_send![super(this), init] }
    }

    /// Everything takes its place once; where it stands says `lays`.
    fn stands(&self) {
        let (Some(view), parts) = (self.view(), self.ivars()) else { return };
        view.setBackgroundColor(Some(&UIColor::blackColor()));
        parts.stage.setUserInteractionEnabled(false);
        parts.stage.layer().addSublayer(&parts.him.layer);
        parts.word.setTextAlignment(NSTextAlignment::Center);
        parts.log.setBackgroundColor(Some(&UIColor::clearColor()));
        parts.log.setSeparatorStyle(UITableViewCellSeparatorStyle::None);
        parts.log.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::Interactive);
        parts.log.setShowsVerticalScrollIndicator(false);
        // SAFETY: this page outlives its list and its keys, and has all of these methods.
        unsafe {
            let _: () = msg_send![&parts.log, setDataSource: self];
            let _: () = msg_send![&parts.log, setDelegate: self];
            for talk in [&parts.mic, &parts.core] {
                talk.addTarget_action_forControlEvents(Some(self), sel!(micDown:), UIControlEvents::TouchDown);
                talk.addTarget_action_forControlEvents(Some(self), sel!(micUp:), UIControlEvents::TouchUpInside | UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel);
            }
            parts.write.addTarget_action_forControlEvents(Some(self), sel!(writes:), UIControlEvents::TouchUpInside);
            parts.free.addTarget_action_forControlEvents(Some(self), sel!(frees:), UIControlEvents::TouchUpInside);
            parts.steer.addTarget_action_forControlEvents(Some(self), sel!(steers:), UIControlEvents::TouchUpInside);
            parts.send.addTarget_action_forControlEvents(Some(self), sel!(sends:), UIControlEvents::TouchUpInside);
            parts.field.addTarget_action_forControlEvents(Some(self), sel!(left:), UIControlEvents::EditingDidEnd);
            let _: () = msg_send![&parts.field, setReturnKeyType: UIReturnKeyType::Send];
            parts.field.addTarget_action_forControlEvents(Some(self), sel!(begins:), UIControlEvents::EditingDidBegin);
            parts.field.addTarget_action_forControlEvents(Some(self), sel!(typed:), UIControlEvents::EditingChanged);
        }
        parts.field.setDelegate(Some(ProtocolObject::from_ref(self)));
        parts.field.setPlaceholder(Some(&text("Write to J.A.I.")));
        parts.field.setFont(Some(&face(BODY, 17.5)));
        parts.core.setAccessibilityLabel(Some(&text("J.A.I.")), mtm());
        parts.ring.setUserInteractionEnabled(false);
        parts.line.contentView().addSubview(&parts.field);
        for part in [&*parts.stage, &parts.whose, &parts.steer, &parts.word, &parts.log, &parts.core, &parts.ring, &parts.mic, &parts.write, &parts.free, &parts.line, &parts.send, &parts.foot] {
            view.addSubview(part);
        }
        parts.foot.setHidden(true);
        parts.foot.setTranslatesAutoresizingMaskIntoConstraints(false);
        let guide = view.keyboardLayoutGuide();
        for one in [
            parts.foot.topAnchor().constraintEqualToAnchor(&guide.topAnchor()),
            parts.foot.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            parts.foot.heightAnchor().constraintEqualToConstant(1.0),
            parts.foot.widthAnchor().constraintEqualToConstant(1.0),
        ] {
            one.setActive(true);
        }
        // SAFETY: this page lives as long as the app, and has this method.
        let beat = unsafe { CADisplayLink::displayLinkWithTarget_selector(self, sel!(beat:)) };
        beat.setPaused(true);
        // SAFETY: the main thread's own loop.
        unsafe { beat.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        let _ = parts.beat.set(beat);
        self.dresses();
        self.shows();
    }

    /// He is drawn only while somebody can see him.
    fn seen(&self, is: bool) {
        if let Some(beat) = self.ivars().beat.get() {
            beat.setPaused(!is);
        }
        if !is {
            self.writes(false);
        }
    }

    fn writes(&self, does: bool) {
        let parts = self.ivars();
        if does == parts.writing.replace(does) && !does {
            return;
        }
        if does {
            parts.field.becomeFirstResponder();
        } else {
            parts.field.resignFirstResponder();
        }
        self.send_is();
        if let Some(view) = self.view() {
            view.setNeedsLayout();
        }
    }

    /// The key beside the line: it sends what stands there, or puts the keyboard away.
    fn send_is(&self) {
        let parts = self.ivars();
        let away = parts.writing.get() && parts.field.text().is_none_or(|t| t.to_string().trim().is_empty());
        let (icon, name) = if away { ("keyboard.chevron.compact.down", "Close the keyboard") } else { ("arrow.up", "Send") };
        if let Some(key) = parts.send.configuration() {
            key.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
            parts.send.setConfiguration(Some(&key));
        }
        parts.send.setAccessibilityLabel(Some(&text(name)), mtm());
    }

    fn says(&self) {
        let field = &self.ivars().field;
        let what = field.text().map(|t| t.to_string()).unwrap_or_default();
        // (Nothing stands there: the key, and the keyboard's own, put the keyboard away.)
        if what.trim().is_empty() {
            return self.writes(false);
        }
        // (He is still at the answer before: what is written waits with Sir.)
        if now(|n| n.talk.waits()) {
            return;
        }
        field.setText(None);
        self.writes(false);
        chat(&what);
    }

    /// What was said, as rows; the last one in sight.
    fn shows(&self) {
        let parts = self.ivars();
        let rows: Vec<(Who, String, Option<Opens>)> = now(|n| {
            let mut rows: Vec<_> = (n.talk.lines.iter()).flat_map(|line| std::iter::once((line.who, line.text.clone(), None)).chain(line.key.iter().map(|(name, opens)| (line.who, name.clone(), Some(opens.clone()))))).collect();
            // (He hears: where his words will stand.)
            if n.hears {
                rows.push((Who::Sir, String::new(), None));
            }
            rows
        });
        self.words();
        if *parts.rows.borrow() == rows {
            return;
        }
        let (first, last) = (parts.rows.borrow().is_empty() != rows.is_empty(), rows.len() as isize - 1);
        *parts.rows.borrow_mut() = rows;
        parts.log.reloadData();
        if first {
            if let Some(view) = self.view() {
                view.setNeedsLayout();
                view.layoutIfNeeded();
            }
        }
        if last >= 0 {
            parts.log.scrollToRowAtIndexPath_atScrollPosition_animated(&NSIndexPath::indexPathForRow_inSection(last, 0), UITableViewScrollPosition::Bottom, !first);
        }
    }

    /// The word under him, and how the keys look.
    fn words(&self) {
        let (parts, look) = (self.ivars(), Look::now());
        let (says, hears, ear, well) = now(|n| (!n.says.is_empty(), n.hears, n.ear, n.well));
        let is = now(|n| word(&n.state, n.lost, says, n.talk.waits(), hears, ear, n.talk.lines.is_empty()));
        parts.word.setText(Some(&text(&is)));
        let (top, lost) = now(|n| (whose(&n.state, n.lost), n.lost));
        parts.whose.setText(Some(&text(&top)));
        let wrong = colour(&look.hex[4]).filter(|_| lost).unwrap_or_else(|| look.muted.clone());
        // SAFETY: a plain colour.
        unsafe { parts.whose.setTextColor(Some(&wrong)) };
        let steer = now(|n| steers(&n.state)).filter(|_| !lost);
        parts.steer.setHidden(steer.is_none());
        if let (Some(name), Some(key)) = (steer, parts.steer.configuration()) {
            key.setAttributedTitle(Some(&crate::screens::written(&name, &face(BODY, 15.5), &look.accent, 0.0)));
            parts.steer.setConfiguration(Some(&key));
            parts.steer.setContentHorizontalAlignment(UIControlContentHorizontalAlignment::Trailing);
        }
        let (free, icon) = if !ear { ("Hands-free", "ear") } else if well { ("He listens", "ear") } else { ("He hears nothing", "ear.trianglebadge.exclamationmark") };
        named(&parts.free, icon, free, if ear { &look.accent } else { &look.muted });
        // (A guest talks to him with the key alone.)
        parts.free.setAlpha(if now(|n| n.state["role"] == "guest") { 0.0 } else { 1.0 });
        named(&parts.write, "keyboard", "Write", &look.muted);
        if let Some(mic) = parts.mic.configuration() {
            mic.setImage(UIImage::systemImageNamed(&text(if says { "stop.fill" } else { "mic.fill" })).as_deref());
            parts.mic.setConfiguration(Some(&mic));
        }
    }

    /// His colours.
    fn dresses(&self) {
        let (parts, look) = (self.ivars(), Look::now());
        let complex = now(|n| n.state["core"]["complex"] == true);
        parts.him.look([&look.hex[0], &look.hex[1], &look.hex[2], &look.hex[3], &look.hex[4]], complex);
        // SAFETY: plain colours, and a face.
        unsafe {
            parts.word.setTextColor(Some(&look.muted));
            parts.word.setFont(Some(&face(BODY, 15.5)));
            parts.whose.setFont(Some(&face(BODY, 13.5)));
            let _: () = msg_send![&parts.field, setTextColor: &*look.ink];
            parts.field.setTintColor(Some(&look.accent));
        }
        for (key, size) in [(&parts.mic, 88.0), (&parts.send, 48.0)] {
            if let Some(face) = key.configuration() {
                face.setBaseForegroundColor(Some(&UIColor::blackColor()));
                key.setConfiguration(Some(&face));
            }
            key.setBackgroundColor(Some(&look.accent));
            key.layer().setCornerRadius(size / 2.0);
        }
        parts.ring.setBackgroundColor(Some(&look.accent.colorWithAlphaComponent(0.28)));
        parts.ring.layer().setCornerRadius(44.0);
        self.words();
    }

    /// Where everything stands: one column, or two where there is room for what was said beside him.
    fn lays(&self) {
        let (Some(view), parts) = (self.view(), self.ivars()) else { return };
        let (all, free) = (view.bounds().size, view.safeAreaInsets());
        let (left, right, top) = (free.left, all.width - free.right, free.top + 6.0);
        let bottom = parts.foot.frame().origin.y.min(all.height - free.bottom);
        if bottom <= top {
            return;
        }
        let (said, writing) = (!parts.rows.borrow().is_empty(), parts.writing.get());
        let two = all.width >= 1000.0 || all.width >= 560.0 && all.height <= 480.0;
        let put = |what: &UIView, x: f64, y: f64, w: f64, h: f64| what.setFrame(CGRect::new(CGPoint::new(x, y), CGSize::new(w.max(0.0), h.max(0.0))));
        put(&parts.stage, 0.0, 0.0, all.width, all.height);
        if parts.host.borrow().is_none() {
            stands(&parts.him.layer, parts.stage.bounds(), self.sharp());
        }
        let (half, line) = (if two { (left + right) / 2.0 } else { right }, 52.0);
        // (Above him: what was said stands beside him on a wide screen, and begins as high.)
        put(&parts.whose, left + 20.0, free.top + 4.0, (half - left) / 2.0 - 20.0, 20.0);
        put(&parts.steer, (left + half) / 2.0, free.top - 8.0, (half - left) / 2.0 - 8.0, 44.0);
        let shows_line = two || writing;
        // The keys: under him, and away while Sir writes in one column.
        let dock = if writing && !two { 0.0 } else { 104.0 };
        let (middle, keys) = ((left + half) / 2.0, bottom - dock / 2.0);
        let aside = ((half - left) * 0.28).clamp(86.0, 130.0);
        put(&parts.mic, middle - 44.0, keys - 44.0, 88.0, 88.0);
        parts.ring.setCenter(CGPoint::new(middle, keys));
        parts.ring.setBounds(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(88.0, 88.0)));
        put(&parts.write, middle - aside - 54.0, keys - 32.0, 108.0, 64.0);
        put(&parts.free, middle + aside - 54.0, keys - 32.0, 108.0, 64.0);
        for key in [&parts.mic, &parts.free] {
            key.setHidden(dock == 0.0);
        }
        parts.ring.setHidden(dock == 0.0);
        parts.write.setHidden(dock == 0.0 || two);
        // The line to write on: under what was said.
        let column = if two { (half, right) } else { ((middle - 372.0).max(left), (middle + 372.0).min(right)) };
        put(&parts.line, column.0 + 16.0, bottom - line, column.1 - column.0 - 32.0 - 58.0, line);
        put(&parts.field, 18.0, 0.0, column.1 - column.0 - 32.0 - 58.0 - 36.0, line);
        put(&parts.send, column.1 - 16.0 - 48.0, bottom - line + 2.0, 48.0, 48.0);
        parts.line.setHidden(!shows_line);
        parts.send.setHidden(!shows_line);
        // He himself, and what was said.
        let end = if dock > 0.0 { bottom - dock - 8.0 } else { bottom - line - 10.0 };
        let room = end - top;
        let high = if said && !two { (room * 0.44).max(120.0).min(room) } else { room };
        let large = ((half - left) * 0.33).min((high - 30.0) * if said && !two { 0.40 } else { 0.42 }).max(20.0);
        let center = top + (high - 26.0) / 2.0;
        parts.goal.set((middle as f32, center as f32, large as f32));
        if parts.spot.get().2 == 0.0 {
            parts.spot.set(parts.goal.get());
        }
        put(&parts.core, middle - large, center - large, 2.0 * large, 2.0 * large);
        put(&parts.word, left + 20.0, top + high - 26.0, half - left - 40.0, 24.0);
        let (log_top, log_end) = if two { (top, bottom - line - 8.0) } else { (top + high + 4.0, end) };
        put(&parts.log, column.0, log_top, column.1 - column.0, log_end - log_top);
        parts.log.setHidden(!said);
    }

    fn sharp(&self) -> f64 {
        self.view().and_then(|v| v.window()).map_or(2.0, |w| w.screen().scale()).min(3.0)
    }

    /// One picture of him.
    fn draws(&self, at: f64) {
        let parts = self.ivars();
        let (spot, goal) = (parts.spot.get(), parts.goal.get());
        let moves = (goal.0 - spot.0).abs() + (goal.1 - spot.1).abs() + (goal.2 - spot.2).abs() > 0.4;
        let (lively, mood) = now(|n| {
            // (The next piece of it sounds by now, or the last one's wave is over.)
            while n.says.get(1).is_some_and(|(_, _, begins)| *begins <= Instant::now()) || n.says.len() == 1 && n.says.front().is_some_and(|(wave, rate, begins)| begins.elapsed().as_secs_f32() > wave.len() as f32 / rate.max(1.0) + 0.6) {
                n.says.pop_front();
            }
            let waits = n.talk.waits();
            let mood = match n.state["state"].as_str().unwrap_or("").to_lowercase().as_str() {
                _ if !n.says.is_empty() => 3,
                _ if waits => 2,
                _ if n.hears => 1,
                "thinking" => 2,
                "listening" => 1,
                _ => 0,
            };
            (!n.says.is_empty() || waits || n.hears || mood > 0, mood)
        });
        let dt = (at - parts.last.get()) as f32;
        // (Nothing goes on: half as many pictures do, and the phone's screen may rest between them.)
        let rate = if lively || moves { 60.0 } else { 30.0 };
        if let Some(beat) = parts.beat.get().filter(|_| parts.rate.replace(rate) != rate) {
            beat.setPreferredFrameRateRange(CAFrameRateRange::new(rate / 2.0, rate, rate));
        }
        if !(lively || moves) && dt < 0.03 {
            return;
        }
        // (Scrolled away, or on a page that is gone: nobody sees him.)
        if parts.host.borrow().as_ref().is_some_and(|(over, _)| !in_sight(over)) {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        parts.last.set(at);
        let k = 1.0 - (-dt * 10.0).exp();
        let spot = (spot.0 + (goal.0 - spot.0) * k, spot.1 + (goal.1 - spot.1) * k, spot.2 + (goal.2 - spot.2) * k);
        parts.spot.set(spot);
        let (moment, rate, says, sirs, mind, lost) = now(|n| {
            let mut moment = [0f32; 1024];
            let mut rate = 8000.0;
            if let Some((wave, of, begins)) = n.says.front() {
                rate = *of;
                // (Before it begins he is still.)
                let from = Instant::now().checked_duration_since(*begins).map_or(f32::NEG_INFINITY, |gone| gone.as_secs_f32() * of);
                // (As fine as the sound itself was: his drawing looks for its bands in it.)
                for (i, v) in moment.iter_mut().enumerate() {
                    let at = from + i as f32 * of / 48_000.0;
                    if at >= 0.0 && (at as usize) + 1 < wave.len() {
                        let (k, part) = (at as usize, at.fract());
                        *v = wave[k] + (wave[k + 1] - wave[k]) * part;
                    }
                }
                rate = 48_000.0_f32.max(rate);
            }
            let to = ((moment.iter().map(|v| v * v).sum::<f32>() / moment.len() as f32).sqrt() * 6.0).min(1.0);
            n.loud += (to - n.loud) * (1.0 - (if to > n.loud { 0.5f32 } else { 0.88 }).powf(dt * 60.0));
            let mind = std::array::from_fn(|k| n.state["core"]["mind"][k].as_f64().unwrap_or(0.0) as f32 / 10.0);
            ((moment, n.loud), rate, !n.says.is_empty(), if n.hears { n.sirs } else { 0.0 }, mind, n.lost)
        });
        let grows = 1.0 + 0.55 * f64::from(sirs);
        parts.ring.setTransform(objc2_core_foundation::CGAffineTransform { a: grows, b: 0.0, c: 0.0, d: grows, tx: 0.0, ty: 0.0 });
        // (A page he came to before it was laid out has its size only now.)
        let away = parts.host.borrow().as_ref().map(|(over, large)| {
            let room = reach(over, *large);
            if parts.him.layer.frame() != room {
                stands(&parts.him.layer, room, self.sharp());
            }
            (room.size, *large)
        });
        let Some(size) = away.map(|(size, _)| size).or_else(|| self.view().map(|v| v.bounds().size)) else { return };
        let spot = away.map_or(spot, |(size, large)| (size.width as f32 / 2.0, size.height as f32 / 2.0, large));
        parts.him.shows(Moment { dt, size: (size.width, size.height), sharp: self.sharp(), at: (spot.0, spot.1), radius: spot.2, day_secs: crate::screens::day_secs(), mood, lost, mind, sir: sirs, sound: moment.0.to_vec(), rate, loud: moment.1, says });
    }
}

/// For a picture: something has been said.
#[cfg(feature = "demo")]
pub fn example() {
    now(|n| {
        n.talk.asks(Some("Show me the Earth"));
        n.talk.answered(&json!({ "reply": "There it is, Sir.", "view": { "id": "earth", "title": "Earth" } }));
    });
    // (This one goes the way a real one does.)
    chat("What time is it?");
    crate::app::after(200, shows);
}
