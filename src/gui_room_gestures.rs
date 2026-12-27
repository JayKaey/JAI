//! The page of Room camera's window for Sir's gestures: each one drawn as the hands that make it,
//! beside what it does. A click opens one to change its hands, their movement and its deed. Or he
//! shows it to the camera. What he changes counts at once.
use super::{bones, Screen};
use crate::{
    holo::{self, Face, Light},
    holo_ui as hud,
    room_camera::{self as camera, Deed, Edit, Gesture, Moves, Shape, Sign, Step, Taught, Way, MOST},
};
use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Pos2, Rect, Sense, Ui, Vec2, WidgetInfo, WidgetType};
use serde_json::{json, Value};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// So long after the last change it is kept.
const SETTLED: Duration = Duration::from_millis(400);

pub(super) struct Editor {
    moves: Arc<Moves>,
    /// When something was changed that is not kept yet.
    changed: Option<Instant>,
    /// What there was before each change, the newest last.
    before: Vec<Arc<Moves>>,
    /// The gesture that stands open, and which of its steps.
    open: Option<(usize, usize)>,
    showing: Option<Showing>,
    trouble: String,
    /// Sir wants back to the pictures.
    pub done: bool,
}

/// Sir shows him a gesture: this one of the list, or a new one, and what it is to do.
struct Showing {
    which: Option<usize>,
    does: Deed,
    /// The cameras were asked for.
    asked: bool,
    /// He asked for it aloud, so what it shall do is asked aloud too.
    aloud: bool,
}

/// (However he leaves the page, by a key or with the window: nothing of it is lost.)
impl Drop for Editor {
    fn drop(&mut self) {
        self.keep(true);
        self.show(None);
    }
}

impl Editor {
    pub fn new() -> Self {
        Self { moves: camera::moves(), changed: None, before: Vec::new(), open: None, showing: None, trouble: String::new(), done: false }
    }

    /// What Sir asked for aloud.
    pub fn asked(&mut self, edit: Edit) {
        if let Edit::Teach(does) = edit {
            self.show(Some(Showing { which: None, does, asked: false, aloud: true }));
        }
    }

    pub fn is_shown_one(&self) -> bool {
        self.showing.is_some()
    }

    fn show(&mut self, showing: Option<Showing>) {
        if showing.is_some() || self.showing.is_some() {
            camera::teach(showing.is_some());
        }
        self.showing = showing;
    }

    /// His gestures, to be changed.
    fn change(&mut self) -> &mut Moves {
        if self.changed.is_none() {
            self.before.push(self.moves.clone());
        }
        self.changed = Some(Instant::now());
        Arc::make_mut(&mut self.moves)
    }

    fn keep(&mut self, now: bool) {
        if self.changed.is_some_and(|at| now || at.elapsed() > SETTLED) {
            self.changed = None;
            if !crate::smart_home::guarded() {
                self.trouble = camera::keep_moves(Moves::clone(&self.moves)).err().unwrap_or_default();
            }
        }
    }

    /// The page. What is to be done for it, if anything.
    pub fn draw(&mut self, ui: &mut Ui, preview: Option<&camera::Preview>, screens: &mut [Screen; 2]) -> Option<Value> {
        self.keep(false);
        if self.changed.is_none() && !crate::smart_home::guarded() {
            let now = camera::moves();
            // (He has said one aloud meanwhile: undoing what was before it would take that too.)
            if !Arc::ptr_eq(&now, &self.moves) && *now != *self.moves {
                self.before.clear();
            }
            self.moves = now;
        }
        self.open = self.open.filter(|(which, _)| *which < self.moves.all.len());
        ui.horizontal_wrapped(|ui| {
            self.done |= hud::key(ui, "Back").clicked();
            if hud::key_on(ui, "New gesture", self.showing.is_none()).clicked() {
                self.show(Some(Showing { which: None, does: Deed::Nothing, asked: false, aloud: false }));
            }
            // (Both may move the gesture he is showing to another place, or away.)
            if !self.before.is_empty() && hud::key(ui, "Undo").clicked() {
                self.show(None);
                (self.moves, self.changed) = (self.before.pop().unwrap_or_default(), Some(Instant::now()));
                self.keep(true);
            }
            if *self.moves != Moves::default() && hud::key(ui, "Put the originals back").clicked() {
                self.show(None);
                *self.change() = Moves::default();
            }
        });
        super::super::muted(ui, format!("{}: your hands take hold of the PC, until you take them down. A sign that no resting hand makes, like a thumb up, works without that. Click a gesture to change it.", self.moves.start.name()));
        if !self.trouble.is_empty() {
            ui.label(&self.trouble);
        }
        let shown = self.showing.is_some().then(camera::taught).flatten().unwrap_or_default();
        let mut order = self.lesson(ui, preview, screens, shown).or(where_he_points(ui));
        ui.add_space(4.);
        let going = preview.and_then(|preview| preview.doing.as_ref()).and_then(|doing| doing.deed.as_ref());
        let mut gone = None;
        for which in 0..self.moves.all.len() {
            ui.push_id(which, |ui| {
                if self.row(ui, which, going == Some(&self.moves.all[which].does)) {
                    gone = Some(which);
                }
                if let Some((_, step)) = self.open.filter(|(open, _)| *open == which) {
                    hud::plate(ui, 12., 1., |ui| self.opened(ui, which, step));
                    ui.add_space(6.);
                }
            });
        }
        if let Some(which) = gone {
            self.change().all.remove(which);
            (self.open, _) = (None, self.show(None));
        }
        hud::rule(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label("Takes hold of the PC");
            let (start, mut speed) = (self.moves.start, self.moves.speed);
            hud::Picker::from_id_salt("start_sign").width(190.).selected_text(start.name()).show_ui(ui, |ui| {
                for sign in signs(&self.moves.shapes) {
                    if hud::item(ui, sign.name(), sign == start).clicked() {
                        self.change().start = sign;
                    }
                }
            });
            ui.add_space(16.);
            if ui.add(hud::Slider::new(&mut speed, 0.3..=3.0).step_by(0.1).text("Pointer speed")).changed() {
                self.change().speed = speed;
            }
            ui.add_space(16.);
            let mut guess = self.moves.guess;
            if hud::toggle(ui, &mut guess, "Guess where a window goes").changed() {
                self.change().guess = guess;
            }
            ui.add_space(16.);
            let mut draws = self.moves.draws;
            if hud::toggle(ui, &mut draws, "Draw the pointer to buttons").changed() {
                self.change().draws = draws;
            }
            ui.add_space(16.);
            let mut nods = self.moves.nods;
            if hud::toggle(ui, &mut nods, "Nod for yes, shake for no").changed() {
                self.change().nods = nods;
            }
            // (A game in front keeps them out otherwise; kept with the camera, not with the moves.)
            if let Some(mut games) = preview.map(|preview| preview.in_games) {
                ui.add_space(16.);
                if hud::toggle(ui, &mut games, "Steer in games, too").changed() {
                    order = Some(json!({"action":"gestures","in_games":games}));
                }
            }
        });
        let soon = if self.showing.is_some() { 33 } else if self.changed.is_some() || preview.is_some() { 120 } else { return order };
        ui.ctx().request_repaint_after(Duration::from_millis(soon));
        order
    }

    /// Sir shows a gesture: himself in the camera, and what of it was read so far.
    fn lesson(&mut self, ui: &mut Ui, preview: Option<&camera::Preview>, screens: &mut [Screen; 2], shown: Taught) -> Option<Value> {
        let full = self.moves.next_own().is_none();
        let showing = self.showing.as_mut()?;
        let game = camera::kept_out().is_some();
        // (Without a picture there is nothing to show it to.)
        let order = (preview.is_none() && !game && !std::mem::replace(&mut showing.asked, true)).then(|| json!({"action":"preview"}));
        let aloud = showing.aloud;
        let Taught { steps, over, learns, shape, anew, like } = shown;
        let shapes: Vec<Shape> = shape.iter().chain(self.moves.shapes.iter().filter(|old| shape.as_ref().is_none_or(|new| new.sign != old.sign))).cloned().collect();
        // (What it does may be chosen anew meanwhile.)
        let which = showing.which.filter(|which| *which < self.moves.all.len());
        let does = which.map_or(&showing.does, |which| &self.moves.all[which].does).clone();
        let (mut by_hand, mut cancelled) = (false, false);
        let title = which.map_or("New gesture".to_string(), |which| format!("Gesture {}", which + 1));
        hud::titled_plate(ui, &title, "SHOW IT", |ui| {
            let words = match (&does, game) {
                (_, true) => "Your hands are not read while a game is in front.".to_string(),
                (Deed::Nothing, _) => "Show it with one hand or both, then hold still. Signs in a row, movements and shapes drawn in the air all count. A sign that is new to me I learn.".into(),
                (does, _) => format!("Show the gesture for \u{201c}{}\u{201d}, then hold still.", named(does)),
            };
            ui.label(words);
            let view = preview.and_then(|preview| preview.views.iter().enumerate().filter_map(|(side, view)| Some((side, view.as_ref()?))).max_by_key(|(_, view)| view.hands.len()));
            let width = ui.available_width();
            let read = |ui: &mut Ui| {
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
                let waits = match (view.is_some(), like, learns > 0.) {
                    (false, ..) => Some("One moment"),
                    (_, Some(_), _) => Some("Show me one that differs more"),
                    (.., true) => Some("New to me. Hold it still"),
                    _ => steps.is_empty().then_some("Waiting for your hand"),
                };
                if let Some(waits) = waits {
                    crate::holo_kit::empty(ui.painter(), area, waits, 1.);
                } else {
                    let mut light = Light::new(ui.painter());
                    hands(&mut light, &steps, &shapes, area, holo::theme().accent());
                    light.paint(ui.painter());
                }
                if let Some(like) = like {
                    ui.label(format!("I can't tell it from this one: {}.", like.name().to_lowercase()));
                } else if learns > 0. {
                    hud::bar(ui, learns, ui.available_width().min(240.));
                } else if !steps.is_empty() {
                    ui.label(Gesture { steps: steps.clone(), does: Deed::Nothing }.words());
                }
            };
            if let (Some((side, view)), Some(preview)) = (view, preview) {
                if width >= 560. {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(width * 0.5);
                            screens[side].picture(ui, side, view, None, preview.reading);
                        });
                        ui.vertical(|ui| read(ui));
                    });
                } else {
                    screens[side].picture(ui, side, view, None, preview.reading);
                    read(ui);
                }
            } else {
                read(ui);
            }
            if full {
                super::super::muted(ui, format!("All {} signs of your own are in use. One is free again once no gesture has it.", Sign::own().len()));
            }
            ui.horizontal_wrapped(|ui| {
                // (Else he takes it for the one it resembles.)
                if !full && shape.is_none() && hud::key_on(ui, "It's a sign of my own", anew).clicked() && !anew {
                    camera::is_new_sign();
                }
                by_hand = which.is_none() && hud::key(ui, "Choose it by hand instead").clicked();
                cancelled = hud::key(ui, "Cancel").clicked();
            });
        });
        if over || by_hand {
            self.show(None);
            if let Some(shape) = shape.filter(|shape| over && steps.iter().any(|step| step.shows(shape.sign))) {
                self.change().add_shape(shape);
            }
            let steps = if over { steps } else { vec![Step::new(Sign::Rock, Way::Still)] };
            let same = self.moves.all.iter().position(|gesture| gesture.steps == steps);
            let all = &mut self.change().all;
            // (One that is there already gets the new deed.)
            let at = which.or(same).unwrap_or(all.len());
            if at == all.len() {
                all.push(Gesture { steps: steps.clone(), does: Deed::Nothing });
            }
            all[at].steps = steps;
            if which.is_some() || does != Deed::Nothing {
                all[at].give(does);
            }
            all[at].settle();
            let asks = aloud && all[at].does == Deed::Nothing;
            // (He asks about the last one that does nothing.)
            let at = if asks {
                all[at..].rotate_left(1);
                all.len() - 1
            } else {
                at
            };
            self.open = Some((at, 0));
            if asks {
                // (His answer is about what is kept.)
                self.keep(true);
                return Some(json!({"action":"ask_gesture"}));
            }
        } else if cancelled {
            self.show(None);
        }
        order
    }

    /// One gesture on a line: its hands, its words, what it does. True: it is to go.
    fn row(&mut self, ui: &mut Ui, which: usize, going: bool) -> bool {
        const DOES: f32 = 236.;
        let t = holo::theme();
        let moves = self.moves.clone();
        let gesture = &moves.all[which];
        let open = self.open.is_some_and(|(open, _)| open == which);
        let wide = ui.available_width() >= 620.;
        let mut gone = false;
        let mut line = |ui: &mut Ui, width: f32| {
            let (r, line) = ui.allocate_exact_size(vec2(width, 50.), Sense::click());
            line.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, open, gesture.words()));
            let p = ui.painter();
            if open || line.hovered() {
                p.rect_filled(r, 0., holo::a(t.ink(), 0.05));
            }
            if open || going {
                p.rect_filled(Rect::from_min_size(r.min, vec2(2.5, r.height())), 0., t.accent());
            }
            let drawn = Rect::from_min_size(r.min + vec2(8., 1.), vec2((r.width() * 0.42).min(230.), 48.));
            let mut light = Light::new(p);
            hands(&mut light, &gesture.steps, &moves.shapes, drawn, if going || open || line.hovered() { t.accent() } else { t.ink() });
            light.paint(p);
            let left = drawn.right() + 12.;
            let words = p.layout(gesture.words(), holo::font(Face::Body, 13.5), if going { t.accent() } else { t.ink() }, r.right() - left - 4.);
            p.with_clip_rect(r.intersect(ui.clip_rect())).galley(pos2(left, r.center().y - words.size().y.min(48.) / 2.), words, t.ink());
            if line.clicked() {
                self.open = (!open).then_some((which, 0));
            }
        };
        let mut does = None;
        let mut deed = |ui: &mut Ui| {
            gone = hud::key(ui, "\u{00d7}").on_hover_text("Remove this gesture").clicked();
            does = deeds(ui, &gesture.does);
        };
        if wide {
            ui.horizontal(|ui| {
                let width = ui.available_width() - DOES;
                line(ui, width);
                ui.with_layout(Layout::right_to_left(Align::Center), deed);
            });
        } else {
            let width = ui.available_width();
            line(ui, width);
            ui.with_layout(Layout::right_to_left(Align::Min).with_main_wrap(false), |ui| {
                ui.set_max_height(26.);
                deed(ui);
            });
        }
        if let Some(does) = does {
            // (His own order is typed below.)
            if matches!(does, Deed::Order(_)) {
                self.open = Some((which, 0));
            }
            self.change().all[which].give(does);
        }
        gone
    }

    /// The gesture that stands open: its steps, and what the hands do in one of them.
    fn opened(&mut self, ui: &mut Ui, which: usize, chosen: usize) {
        let moves = self.moves.clone();
        let old = &moves.all[which];
        let mut new = old.clone();
        let mut at = chosen.min(old.steps.len() - 1);
        let (step, last) = (&old.steps[at], at + 1 == old.steps.len());
        ui.set_width(ui.available_width());
        if let Deed::Order(order) = &mut new.does {
            ui.horizontal_wrapped(|ui| {
                ui.label("Does");
                hud::slot(ui, egui::TextEdit::singleline(order).hint_text("open spotify").desired_width(ui.available_width().min(420.)));
            });
        }
        ui.horizontal_wrapped(|ui| {
            if hud::key_on(ui, "Show it to the camera", true).clicked() {
                self.show(Some(Showing { which: Some(which), does: old.does.clone(), asked: false, aloud: false }));
            }
            for n in (0..old.steps.len()).filter(|_| old.steps.len() > 1) {
                if hud::key_on(ui, format!("Step {}", n + 1), n == at).clicked() {
                    at = n;
                }
            }
            if old.steps.len() < MOST && hud::key(ui, "Add a step").on_hover_text("One sign or movement after the other.").clicked() {
                let next = Step::new(if step.hand == Sign::Palm { Sign::Fist } else { Sign::Palm }, Way::Still);
                // (What the PC goes along with stays the last.)
                at += usize::from(!step.way.follows());
                new.steps.insert(at, next);
            }
            if old.steps.len() > 1 && hud::key(ui, "Remove this step").clicked() {
                new.steps.remove(at);
                at = at.saturating_sub(1);
            }
        });
        let same_step = new.steps.len() == old.steps.len() && std::ptr::eq(step, &old.steps[at]);
        if let Some(changed) = new.steps.get_mut(at).filter(|_| same_step) {
            super::super::muted(ui, format!("Hand: {}", step.hand.name().to_lowercase()));
            if let Some(sign) = gallery(ui, step.hand, &moves.shapes) {
                changed.hand = sign;
            }
            let mut both = step.other.is_some();
            if hud::toggle(ui, &mut both, "With the other hand too").changed() {
                changed.other = both.then_some(step.hand);
            }
            if let Some(other) = step.other {
                super::super::muted(ui, format!("Other hand: {}", other.name().to_lowercase()));
                if let Some(sign) = ui.push_id("other", |ui| gallery(ui, other, &moves.shapes)).inner {
                    changed.other = Some(sign);
                }
            }
            super::super::muted(ui, "Movement");
            ui.horizontal_wrapped(|ui| {
                let still = if matches!(step.hand, Sign::Pinch | Sign::PinchMiddle | Sign::Ok) { "Close and open" } else { "Hold still" };
                let ways = [(Way::Still, still), (Way::Left, "Left"), (Way::Right, "Right"), (Way::Up, "Up"), (Way::Down, "Down"), (Way::Free, "The PC follows it"), (Way::Spread, "Fingers apart or together"), (Way::Apart, "Hands apart or together")];
                for (way, name) in ways {
                    if step.can(&way, last) && hud::key_on(ui, name, step.way == way).clicked() {
                        changed.way = way;
                    }
                }
                if matches!(step.way, Way::Drawn(_)) {
                    hud::key_on(ui, "My shape", true);
                }
            });
        }
        if new != *old {
            new.settle();
        }
        let warning = if new.stuck() {
            Some("Two steps in a row show the same. Nobody can tell them apart.".to_string())
        } else if let Some(same) = moves.same_as(which) {
            Some(format!("Gesture {} above is the same, so only that one counts.", same + 1))
        } else {
            (new.does == Deed::Nothing).then(|| "It does nothing yet. Choose what it does on its line.".into())
        };
        if let Some(warning) = warning {
            ui.colored_label(holo::theme().warn(), warning);
        }
        if new != *old {
            self.change().all[which] = new;
        }
        if self.open == Some((which, chosen)) {
            self.open = Some((which, at));
        }
    }
}

/// Where his finger points: shown to him with a few rings, and learnt from his clicks since. What
/// is to be done for it, if anything.
fn where_he_points(ui: &mut Ui) -> Option<Value> {
    let (known, ring) = (camera::screens_known(), camera::ring());
    let mut order = None;
    let state = if ring.is_some() { "POINT AT THE RING" } else if known.is_some() { "KNOWN" } else { "NOT SHOWN YET" };
    ui.add_space(4.);
    hud::titled_plate(ui, "Where you point", state, |ui| {
        ui.label(match (&ring, &known) {
            (Some((_, _, (done, of))), _) => format!("A ring stands on one of your screens. Hold your fingertip over it, as you see it, until it closes. {done} of {of} are done."),
            (None, Some((rings, clicks, day))) => {
                let day = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or(String::new(), |day| format!(" on {}", day.format("%-d %B")));
                let learnt = match clicks {
                    0 => "Your clicks will teach me more.".to_string(),
                    1 => "One of your clicks has taught me more since.".into(),
                    n => format!("{n} of your clicks have taught me more since."),
                };
                format!("The pointer goes where your fingertip is, on every screen. You showed me {rings} places{day}. {learnt} If the camera is moved, I see it by the room and allow for it.")
            }
            (None, None) => "The pointer goes as far as your hand goes. Show me your screens once, and it goes where your fingertip is, on every one of them.".into(),
        });
        if let Some((looks, [now, first, without])) = camera::foresees() {
            ui.label(format!("I look ahead to where your finger is about to be, and every miss teaches me. After {looks} looks at your moving finger I am {now:.1} cm off. I began at {first:.1} cm, and without looking ahead it would be {without:.1} cm."));
        }
        ui.horizontal_wrapped(|ui| {
            if ring.is_some() {
                if hud::key(ui, "Stop").clicked() {
                    order = Some(json!({"action": "calibrate", "on": false}));
                }
                return;
            }
            if hud::key_on(ui, if known.is_some() { "Show them again" } else { "Show my screens" }, known.is_none()).clicked() {
                order = Some(json!({"action": "calibrate"}));
            }
            if known.is_some() && hud::key(ui, "Forget them").clicked() {
                order = Some(json!({"action": "uncalibrate"}));
            }
        });
    });
    order
}

/// A deed as the page names it.
fn named(does: &Deed) -> &str {
    match does {
        Deed::Order(order) if !order.trim().is_empty() => order,
        does => does.name(),
    }
}

/// The list of what a gesture can do. Some: he chose this.
fn deeds(ui: &mut Ui, does: &Deed) -> Option<Deed> {
    let mut chosen = None;
    hud::Picker::from_id_salt("deed").width(176.).selected_text(named(does)).show_ui(ui, |ui| {
        let mut list = |ui: &mut Ui, deeds: &[Deed]| {
            for deed in deeds.iter().filter(|deed| **deed != Deed::Nothing) {
                if hud::item(ui, deed.name(), deed == does).clicked() {
                    chosen = Some(deed.clone());
                }
            }
        };
        list(ui, &Deed::AT_ONCE);
        super::super::muted(ui, "While the hand moves");
        list(ui, &Deed::ALONG);
        hud::rule(ui);
        if hud::item(ui, "My own order\u{2026}", matches!(does, Deed::Order(_))).clicked() && !matches!(does, Deed::Order(_)) {
            chosen = Some(Deed::Order(String::new()));
        }
        if hud::item(ui, Deed::Nothing.name(), *does == Deed::Nothing).clicked() {
            chosen = Some(Deed::Nothing);
        }
    });
    chosen
}

/// Every sign there is to choose: those he brings along, and Sir's own.
fn signs(shapes: &[Shape]) -> Vec<Sign> {
    Sign::taught().iter().copied().chain(shapes.iter().map(|shape| shape.sign)).collect()
}

/// Every sign as the hand that shows it. Some: he chose this one.
fn gallery(ui: &mut Ui, chosen: Sign, shapes: &[Shape]) -> Option<Sign> {
    let t = holo::theme();
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 5.);
        for sign in signs(shapes) {
            let (r, cell) = ui.allocate_exact_size(vec2(52., 60.), Sense::click());
            let on = sign == chosen;
            cell.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, sign.name()));
            let lit = on || cell.hovered();
            ui.painter().rect_filled(r, 0., holo::a(t.ink(), if lit { 0.07 } else { 0.03 }));
            if on {
                ui.painter().rect_stroke(r.shrink(0.5), 0., (1., t.accent()));
            }
            let mut light = Light::new(ui.painter());
            hands(&mut light, &[Step::new(sign, Way::Still)], shapes, r.shrink(4.), if lit { t.accent() } else { t.ink() });
            light.paint(ui.painter());
            if cell.on_hover_text(sign.name()).clicked() {
                picked = Some(sign);
            }
        }
    });
    picked
}

// ------------------------------------------------------------------------- hands as a drawing ----

/// Which fingers of a sign are lit.
fn lit(sign: Sign) -> [bool; 5] {
    match sign {
        Sign::Palm | Sign::Ok => [true; 5],
        Sign::Four => [false, true, true, true, true],
        Sign::Point => [false, true, false, false, false],
        Sign::Two => [false, true, true, false, false],
        Sign::Three => [false, true, true, true, false],
        Sign::Grip | Sign::PinchMiddle => [true, true, true, false, false],
        Sign::Corner | Sign::Pinch => [true, true, false, false, false],
        Sign::ThumbUp | Sign::ThumbDown => [true, false, false, false, false],
        Sign::Rock => [false, true, false, false, true],
        Sign::Call => [true, false, false, false, true],
        Sign::Little => [false, false, false, false, true],
        // (A fist, and one of his own whose shape is gone.)
        _ => [false; 5],
    }
}

/// Sir's right hand as he sees it when it shows `sign`: its 21 points about the middle of the
/// palm, a palm one long.
fn pose(sign: Sign) -> [Pos2; 21] {
    const ROOTS: [(f32, f32); 4] = [(-0.24, -0.42), (-0.04, -0.46), (0.14, -0.42), (0.30, -0.34)];
    const LONG: [f32; 4] = [0.80, 0.88, 0.80, 0.62];
    const LEANS: [f32; 4] = [-0.10, -0.02, 0.07, 0.16];
    let up = lit(sign);
    let mut at = [pos2(0., 0.5); 21];
    (at[1], at[2]) = (pos2(-0.22, 0.36), pos2(-0.42, 0.14));
    (at[3], at[4]) = match sign {
        Sign::Corner | Sign::Call => (pos2(-0.66, 0.06), pos2(-0.90, -0.02)),
        Sign::ThumbUp | Sign::ThumbDown => (pos2(-0.70, 0.10), pos2(-0.96, 0.06)),
        Sign::Pinch | Sign::Ok => (pos2(-0.60, -0.10), pos2(-0.68, -0.36)),
        Sign::PinchMiddle => (pos2(-0.54, -0.12), pos2(-0.58, -0.44)),
        _ if up[0] => (pos2(-0.60, -0.04), pos2(-0.76, -0.20)),
        _ => (pos2(-0.30, -0.02), pos2(-0.06, 0.06)),
    };
    for finger in 0..4 {
        let (x, y) = ROOTS[finger];
        for joint in 0..4 {
            at[5 + finger * 4 + joint] = if up[finger + 1] {
                let along = [0., 0.45, 0.75, 1.][joint] * LONG[finger];
                pos2(x + LEANS[finger] * along, y - along)
            } else {
                pos2(x, y + [0., -0.16, 0.08, 0.20][joint])
            };
        }
    }
    match sign {
        // (The finger comes down to the thumb.)
        Sign::Pinch | Sign::Ok => (at[6], at[7], at[8]) = (pos2(-0.46, -0.72), pos2(-0.62, -0.62), pos2(-0.66, -0.42)),
        Sign::PinchMiddle => (at[10], at[11], at[12]) = (pos2(-0.26, -0.82), pos2(-0.46, -0.76), pos2(-0.55, -0.52)),
        Sign::ThumbUp => at = at.map(|p| pos2(-p.y, p.x)),
        Sign::ThumbDown => at = at.map(|p| pos2(-p.y, -p.x)),
        _ => {}
    }
    at
}

fn hand(light: &mut Light, area: Rect, sign: Sign, shapes: &[Shape], left: bool, colour: Color32) {
    let own = shapes.iter().find(|shape| shape.sign == sign);
    let (points, up) = own.map_or_else(|| (pose(sign), lit(sign)), |shape| (shape.points.map(|[x, y]| pos2(x, y)), shape.up));
    let bounds = Rect::from_points(&points);
    // (All of one size, whatever the fingers do. One of his own may stand askew.)
    let size = (area.size() / bounds.size().max(vec2(0.1, 0.1))).min_elem().min(area.height() / 1.95);
    let side = if left { -1. } else { 1. };
    let points = points.map(|p| area.center() + vec2((p.x - bounds.center().x) * side, p.y - bounds.center().y) * size);
    let wide = (size / 22.).clamp(0.9, 1.6);
    bones(light, &points, up, colour, wide);
    // (A fist has no finger up that could be lit: the hand itself is.)
    if sign == Sign::Fist {
        light.neon(&[0, 5, 9, 13, 17].map(|i| points[i]), true, wide * 1.2, holo::lit(colour, 0.9), 0.6);
    }
}

/// How wide a step is drawn, in heights of a hand.
fn width(step: &Step) -> f32 {
    let hands = if step.other.is_some() { 1.7 } else { 0.85 };
    hands + if step.way == Way::Still { 0. } else { 0.62 }
}

/// The steps of a gesture from the left to the right: the hands, and which way they go.
fn hands(light: &mut Light, steps: &[Step], shapes: &[Shape], area: Rect, colour: Color32) {
    const NEXT: f32 = 0.3;
    let whole = steps.iter().map(width).sum::<f32>() + NEXT * steps.len().saturating_sub(1) as f32;
    let tall = area.height().min(area.width() / whole.max(0.1));
    let ink = holo::lit(holo::theme().ink(), 0.7);
    // (One sign alone stands in the middle of its cell.)
    let mut x = if area.width() < area.height() * 1.2 { area.center().x - whole * tall / 2. } else { area.left() };
    let mut next = |wide: f32| {
        let r = Rect::from_min_size(pos2(x, area.center().y - tall / 2.), vec2(wide * tall, tall));
        x += wide * tall;
        r
    };
    for (n, step) in steps.iter().enumerate() {
        if n > 0 {
            let c = next(NEXT).center();
            light.strip(&[c + vec2(-0.05, -0.1) * tall, c + vec2(0.05, 0.) * tall, c + vec2(-0.05, 0.1) * tall], false, 1.2, ink);
        }
        // (The other hand stands on the left, as he sees it.)
        if let Some(other) = step.other {
            hand(light, next(0.85), other, shapes, true, colour);
        }
        if step.way == Way::Apart {
            goes(light, next(0.62), &step.way, colour);
        }
        hand(light, next(0.85), step.hand, shapes, false, colour);
        if !matches!(step.way, Way::Still | Way::Apart) {
            goes(light, next(0.62), &step.way, colour);
        }
    }
}

/// Which way the hand goes, as arrows, or as the shape it draws.
fn goes(light: &mut Light, area: Rect, way: &Way, colour: Color32) {
    let (c, r) = (area.center(), area.width() * 0.4);
    let colour = holo::lit(colour, 0.9);
    let mut arrow = |from: Vec2, to: Vec2| {
        let (from, to, ahead) = (c + from * r, c + to * r, (to - from).normalized() * r * 0.42);
        light.neon(&[from, to], false, 1.2, colour, 0.4);
        light.strip(&[to - ahead + ahead.rot90() * 0.8, to, to - ahead - ahead.rot90() * 0.8], false, 1.2, colour);
    };
    match way {
        Way::Still => {}
        Way::Left => arrow(vec2(1., 0.), vec2(-1., 0.)),
        Way::Right => arrow(vec2(-1., 0.), vec2(1., 0.)),
        Way::Up => arrow(vec2(0., 1.), vec2(0., -1.)),
        Way::Down => arrow(vec2(0., -1.), vec2(0., 1.)),
        Way::Free => [vec2(1., 0.), vec2(-1., 0.), vec2(0., 1.), vec2(0., -1.)].into_iter().for_each(|to| arrow(to * 0.2, to)),
        Way::Spread => [vec2(0.7, -0.7), vec2(-0.7, 0.7)].into_iter().for_each(|to| arrow(to * 0.2, to)),
        Way::Apart => [vec2(1., 0.), vec2(-1., 0.)].into_iter().for_each(|to| arrow(to * 0.2, to)),
        Way::Drawn(shape) => {
            let points: Vec<Pos2> = shape.iter().map(|[x, y]| pos2(*x, *y)).collect();
            let bounds = Rect::from_points(&points);
            let size = 2.3 * r / bounds.size().max_elem().max(1e-3);
            let points: Vec<Pos2> = points.iter().map(|p| c + (*p - bounds.center()) * size).collect();
            light.neon(&points, false, 1.3, colour, 0.4);
            if let Some(begins) = points.first() {
                light.ring(*begins, 2.6, 1.1, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    #[test]
    fn every_drawn_hand_shows_its_sign_and_no_two_are_alike() {
        for (i, sign) in Sign::taught().iter().copied().enumerate() {
            let points = pose(sign);
            let closes = match sign {
                Sign::Pinch | Sign::Ok => Some(1),
                Sign::PinchMiddle => Some(2),
                _ => None,
            };
            for finger in 1..5 {
                let [root, tip] = [1, 4].map(|joint| points[finger * 4 + joint]);
                if closes == Some(finger) {
                    assert!(tip.distance(points[4]) < 0.2, "{sign:?}");
                } else {
                    assert_eq!(root.distance(tip) > 0.5, lit(sign)[finger], "{sign:?} {finger}");
                }
            }
            for other in &Sign::taught()[i + 1..] {
                assert!(pose(*other).iter().zip(&points).any(|(a, b)| a.distance(*b) > 0.3), "{sign:?} {other:?}");
            }
        }
    }

    /// A sign nobody taught him: the fingers two by two.
    fn salute() -> Shape {
        let mut points = pose(Sign::Palm);
        for (finger, by) in [(0, -0.12), (1, -0.08), (2, 0.08), (3, 0.12)] {
            for joint in 1..4 {
                points[5 + finger * 4 + joint].x += by * joint as f32;
            }
        }
        let (place, points, up) = ([0f32; 24], points.map(|p| [p.x, p.y]), [true; 5]);
        serde_json::from_value(json!({"sign": "own1", "place": place, "points": points, "up": up})).unwrap()
    }

    /// He shows a sign that J.A.I. does not know: what stands on the plate meanwhile, and what
    /// comes of it.
    #[test]
    fn snapshot_a_sign_of_his_own_is_learnt_as_he_shows_it() {
        use super::super::tests::{hand, preview};
        let _look = crate::holo_theme::look_for_pictures();
        let image = Arc::new(egui::ColorImage::new([1280, 720], holo::theme().glass()));
        let look = Arc::new(camera::Look { size: vec2(1280., 720.), ..Default::default() });
        let steps = vec![Step::new(Sign::Own1, Way::Still)];
        let editor = || Editor { moves: Arc::default(), changed: Some(Instant::now() + Duration::from_secs(60)), before: Vec::new(), open: None, showing: Some(Showing { which: None, does: Deed::Nothing, asked: true, aloud: true }), trouble: String::new(), done: false };
        for (name, words, taught) in [
            ("waits", "Waiting for your hand", (|| Taught::default()) as fn() -> Taught),
            ("new", "New to me", || Taught { learns: 0.6, ..Taught::default() }),
            ("like", "I can't tell it from this one: first finger.", || Taught { anew: true, like: Some(Sign::Point), ..Taught::default() }),
            ("learnt", "My sign 1", || Taught { steps: vec![Step::new(Sign::Own1, Way::Still)], shape: Some(salute()), ..Taught::default() }),
        ] {
            for width in [940., 420.] {
                let mut editor = editor();
                let mut screens = Default::default();
                let mut stage = Stage::new(vec2(width + 54., 640.));
                let frame = stage.frames(4, &mut |ctx| {
                    egui::Window::new("lesson").title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(width, 580.)).show(ctx, |ui| {
                        let view = camera::View { image: Some(image.clone()), status: "Live".into(), marks: Vec::new(), hands: vec![hand(pos2(700., 420.), 90., [true; 5])], look: look.clone(), sir: None };
                        assert!(editor.lesson(ui, Some(&preview([None, Some(view)])), &mut screens, taught()).is_none());
                    });
                });
                let name = format!("room_gestures_{name}_{width}");
                stage.raster(&frame).save(&name);
                assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
                assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
                assert!(!frame.find_text(words).is_empty(), "{words} in {name}");
                assert_eq!(frame.find_text("sign of my own").is_empty(), name.contains("learnt"), "{name}");
            }
        }
        // That was all of it: the gesture stands in his list, its hand is kept, and what it shall
        // do is asked.
        // (It was in there before, and another one after it that does nothing yet: his answer is
        // about this one.)
        let (mut editor, mut screens) = (editor(), Default::default());
        let nothing = |steps: &[Step]| Gesture { steps: steps.to_vec(), does: Deed::Nothing };
        let mut moves = Moves::default();
        moves.all.insert(0, nothing(&steps));
        moves.all.push(nothing(&[Step::new(Sign::Rock, Way::Still)]));
        let many = moves.all.len();
        editor.moves = Arc::new(moves);
        let mut asks = Vec::new();
        Stage::new(vec2(700., 640.)).frames(2, &mut |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                asks.extend(editor.lesson(ui, None, &mut screens, Taught { steps: steps.clone(), over: true, shape: Some(salute()), ..Taught::default() }));
            });
        });
        assert_eq!(asks, [json!({"action": "ask_gesture"})]);
        assert_eq!((editor.moves.shapes.len(), editor.moves.all.len(), editor.moves.all.last()), (1, many, Some(&nothing(&steps))));
        assert_eq!(editor.open, Some((many - 1, 0)));
        editor.changed = None;
    }

    fn heart() -> Way {
        let points = (0..32).map(|n| std::f32::consts::TAU * n as f32 / 31.).map(|a| [0.011 * 16. * a.sin().powi(3), -0.011 * (13. * a.cos() - 5. * (2. * a).cos() - 2. * (3. * a).cos() - (4. * a).cos())]);
        Way::Drawn(points.collect())
    }

    #[test]
    fn snapshot_every_gesture_can_be_edited() {
        let _look = crate::holo_theme::look_for_pictures();
        *camera::FORESAW.lock().unwrap() = Some((5317, [0.117, 0.127, 0.151]));
        let mut moves = Moves::default();
        let both = Step { hand: Sign::Fist, other: Some(Sign::Palm), way: Way::Still };
        moves.all.insert(0, Gesture { steps: vec![Step::new(Sign::Fist, Way::Still), Step::new(Sign::Two, Way::Right), Step::new(Sign::Point, heart()), both], does: Deed::Order("open spotify and play my playlist".into()) });
        moves.add_shape(salute());
        moves.all.insert(1, Gesture { steps: vec![Step::new(Sign::Own1, Way::Still)], does: Deed::RightClick });
        for (name, width, height, open) in [("list", 940., 1480., None), ("open", 940., 1720., Some((0, 2))), ("narrow", 420., 3000., Some((4, 0)))] {
            let mut editor = Editor { moves: Arc::new(moves.clone()), changed: Some(Instant::now() + Duration::from_secs(60)), before: Vec::new(), open, showing: None, trouble: String::new(), done: false };
            let mut screens = Default::default();
            let mut stage = Stage::new(vec2(width + 54., height));
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("gestures").title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(width, height - 60.)).show(ctx, |ui| {
                    assert!(editor.draw(ui, None, &mut screens).is_none());
                });
            });
            stage.raster(&frame).save(&format!("room_gestures_{name}"));
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            for words in ["New gesture", "Carry a window", "Pointer speed", "After 5317 looks", if open.is_some() { "Add a step" } else { "Click a gesture" }] {
                assert!(!frame.find_text(words).is_empty(), "{words} in {name}");
            }
            // Only looked at: nothing of it was changed.
            assert_eq!(*editor.moves, moves);
            editor.changed = None;
        }
    }
}
