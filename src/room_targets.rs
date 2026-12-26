//! What Sir is about to click, foreseen (Sir, 2026-12-26: "he should also use it to preditct what
//! i am going to click next"): the controls of J.A.I.'s own windows, which he knows to the point,
//! and the places Sir clicks again and again in the windows of other programs and on the screens'
//! edges, which he learns. A pointer that slows down beside one is drawn to it
//! (`gestures::Target`), and from farther off where Sir mostly clicks it next. He keeps places
//! and how often, on this PC alone, and forgets what Sir only passes.
use super::{gestures::Target, guess::{name, off, within}, lock, remote::{moves, scale}, that::Found};
use crate::monitors::Monitor;
use eframe::egui::{self, vec2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What draws the pointer now, in the points it is set by.
pub(super) static NEAR: Mutex<Vec<Target>> = Mutex::new(Vec::new());
/// So far about the pointer he looks for it.
const ABOUT: f32 = 150.;

// ------------------------------------------------------------------ the controls of his own ----

/// The controls in each of his windows: the size it was drawn in, and where they stand in it.
/// Among them views in which one may click anywhere (`is_view`).
static CONTROLS: Mutex<BTreeMap<String, (Vec2, Vec<Rect>)>> = Mutex::new(BTreeMap::new());

/// What is larger than a field is a view: a chess board, a map. It draws no pointer.
fn is_view(rect: &Rect) -> bool {
    rect.width() >= 500. || rect.height() >= 90.
}

/// Whether a hand steers the PC, and may point at one.
static POINTS: AtomicBool = AtomicBool::new(false);

pub fn controls_wanted() -> bool {
    POINTS.load(Relaxed)
}

/// From so far off a control draws the pointer. (Farther than the places in other programs: here
/// nothing stands beside it that he does not know.)
const DRAWS: f32 = 60.;

/// One of his windows is drawn.
pub fn drawn(ctx: &egui::Context, title: &str) {
    let mut all = lock(&CONTROLS);
    let (size, controls) = all.entry(title.into()).or_default();
    *size = ctx.screen_rect().size();
    controls.clear();
    ctx.viewport(|view| {
        let at = view.this_pass.widgets.layers().flat_map(|(_, all)| all).filter(|w| w.enabled && w.sense.click && w.sense.focusable).map(|w| w.interact_rect);
        controls.extend(at.filter(|at| at.is_positive()));
    });
}

/// The controls of this window of his, on the desktop.
fn controls(pane: &Found) -> Vec<Rect> {
    let all = lock(&CONTROLS);
    let Some((size, controls)) = all.get(&pane.title).filter(|_| pane.his) else { return Vec::new() };
    let [left, top, right, bottom] = pane.rect.map(|side| side as f32);
    let by = vec2(right - left, bottom - top) / size.max(Vec2::splat(1.));
    let place = |at: egui::Pos2| (vec2(left, top) + at.to_vec2() * by).to_pos2();
    controls.iter().map(|at| Rect::from_min_max(place(at.min), place(at.max))).collect()
}

// ------------------------------------------------------------------ the places he clicks ----

const KEPT: &str = "hand_clicks";
/// Clicks no farther apart are on one control.
const SAME: f32 = 12.;
/// Of each program he keeps so many places.
const MOST: usize = 24;
/// One click may be anywhere. After the second it is a place he uses.
const USED: f32 = 1.5;
/// What he clicks within so long is what came next.
const NEXT: Duration = Duration::from_secs(20);

/// Where something stands on a window, whatever size that takes: so far from its left side (0),
/// its middle (1) or its right side (2), and the same from top to bottom.
type Spot = [(u8, f32); 2];

/// A place he clicked, how often of late, and what he mostly clicks after it: on what, where, and
/// how much oftener than anything else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Place {
    at: Spot,
    times: f32,
    next: Option<(String, Spot, f32)>,
}

fn spot(at: Vec2, [left, top, right, bottom]: [i32; 4]) -> Spot {
    let side = |at: f32, from: f32, long: f32| {
        let part = ((at - from) / long.max(1.) * 3.).clamp(0., 2.) as u8;
        (part, at - from - long * f32::from(part) / 2.)
    };
    [side(at.x, left as f32, (right - left) as f32), side(at.y, top as f32, (bottom - top) as f32)]
}

fn there([x, y]: Spot, [left, top, right, bottom]: [i32; 4]) -> Vec2 {
    let side = |(part, off): (u8, f32), from: i32, to: i32| from as f32 + (to - from) as f32 * f32::from(part) / 2. + off;
    vec2(side(x, left, right), side(y, top, bottom))
}

fn same(a: Spot, b: Spot) -> bool {
    a.iter().zip(b).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() <= SAME)
}

/// Which of the windows he sees there. (None: a panel, which lies over all but a film in full
/// screen, or the desktop.)
fn window(at: Vec2, panes: &[Found], screens: &[Monitor]) -> Option<usize> {
    let panel = screens.iter().any(|screen| within(screen.rect, at) && !within(screen.work, at));
    panes.iter().position(|pane| within(pane.rect, at) && (pane.stays || !panel))
}

/// What a place is on: the window there or, beside all of them, the screen (its panel). The
/// buttons at the right end of a title bar are at one place in all windows.
fn on(at: Vec2, panes: &[Found], screens: &[Monitor]) -> Option<(String, [i32; 4])> {
    let Some(pane) = window(at, panes, screens).map(|n| &panes[n]) else {
        return screens.iter().find(|screen| within(screen.rect, at)).map(|screen| (on_screen(screen), screen.rect));
    };
    let bar = !pane.his && at.x > (pane.rect[2] - 160) as f32 && at.y < (pane.rect[1] + 44) as f32;
    let of = if bar { BAR } else { name(pane) };
    (!pane.stays && !of.is_empty()).then(|| (of.to_string(), pane.rect))
}

const BAR: &str = "title bar";

/// From so far off a place in a title bar draws the pointer: no farther, for beside the button
/// that makes a window larger is the one that closes it.
const BESIDE_CLOSE: f32 = 10.;

fn on_screen(screen: &Monitor) -> String {
    format!("screen {}", screen.name)
}

#[derive(Default)]
pub(super) struct Clicks {
    all: BTreeMap<String, Vec<Place>>,
    /// The last click: on what, where, and when.
    last: Option<(String, Spot, Instant)>,
    /// The place the pointer stands on, not clicked yet.
    over: Option<(String, Spot)>,
}

impl Clicks {
    /// The hand takes hold: what he has learnt.
    pub fn read() -> Self {
        POINTS.store(true, Relaxed);
        let all = crate::kit::list(KEPT).into_iter().filter_map(|(of, places, _)| Some((of, serde_json::from_value(places).ok()?)));
        Self { all: all.collect(), ..Self::default() }
    }

    fn place(&mut self, of: &str, at: Spot) -> Option<&mut Place> {
        self.all.get_mut(of)?.iter_mut().find(|place| same(place.at, at))
    }

    fn keep(&self, of: &str) {
        if let Some(Err(e)) = self.all.get(of).filter(|_| !crate::platform::hands_off()).map(|all| crate::kit::put(KEPT, of, &serde_json::json!(all))) {
            tracing::debug!("[camera] {e}");
        }
    }

    /// Sir clicks at `at`.
    pub fn clicked(&mut self, now: Instant, at: Vec2, panes: &[Found], screens: &[Monitor]) {
        self.over = None;
        let Some((of, rect)) = on(at, panes, screens) else { return self.last = None };
        // (In a window of his own it is one of the controls, wherever on it. A field on a board,
        // a place on a map is no habit.)
        let own = window(at, panes, screens).map(|n| &panes[n]).filter(|pane| pane.his);
        let control = own.and_then(|pane| controls(pane).into_iter().filter(|control| !is_view(control) && control.contains(at.to_pos2())).min_by(|a, b| a.area().total_cmp(&b.area())));
        if own.is_some() && control.is_none() {
            return self.last = None;
        }
        let at = control.map_or(at, |control| control.center().to_vec2());
        let all = self.all.entry(of.clone()).or_default();
        let known = all.iter().position(|place| (there(place.at, rect) - at).abs().max_elem() <= SAME);
        let spot = known.map_or(spot(at, rect), |n| all[n].at);
        let before = self.last.replace((of.clone(), spot, now)).filter(|(.., then)| now.duration_since(*then) < NEXT);
        // (Two clicks at one place are a double click, not a habit.)
        if before.as_ref().is_some_and(|(was, place, then)| *was == of && same(*place, spot) && now.duration_since(*then) < Duration::from_secs(2)) {
            return;
        }
        tracing::info!("[camera] Sir's hand clicked {}, {:.1} times of late", if control.is_some() { "a control of his" } else { "a place" }, known.map_or(0., |n| all[n].times));
        all.iter_mut().for_each(|place| place.times *= 0.99);
        match known {
            Some(n) => {
                let (off, place) = (at - there(spot, rect), &mut all[n]);
                place.times += 1.;
                let off = off / place.times.min(5.);
                (place.at[0].1, place.at[1].1) = (spot[0].1 + off.x, spot[1].1 + off.y);
            }
            None => all.push(Place { at: spot, times: 1., next: None }),
        }
        all.sort_by(|a, b| b.times.total_cmp(&a.times));
        all.truncate(MOST);
        self.keep(&of);
        let Some((was, place, _)) = before else { return };
        if let Some(place) = self.place(&was, place) {
            match &mut place.next {
                Some((on, there, times)) if *on == of && same(*there, spot) => *times = (*times + 1.).min(6.),
                Some((.., times)) if *times >= 1. => *times -= 1.,
                next => *next = Some((of, spot, 1.)),
            }
            self.keep(&was);
        }
    }

    /// What Sir may be about to click, the pointer being at `at`.
    fn near(&mut self, now: Instant, at: Vec2, panes: &[Found], screens: &[Monitor]) -> Vec<Target> {
        let last = self.last.clone().filter(|(.., then)| now.duration_since(*then) < NEXT);
        let next = last.and_then(|(of, place, _)| self.place(&of, place)?.next.clone()).filter(|(.., times)| *times >= 2.);
        let of_panes = |(n, pane)| [(name(pane).to_string(), pane.rect, Some(n)), (BAR.into(), pane.rect, Some(n))].into_iter().take(if pane.his { 1 } else { 2 });
        let about = panes.iter().enumerate().filter(|(_, pane)| !pane.stays).flat_map(of_panes);
        let about = about.chain(screens.iter().map(|screen| (on_screen(screen), screen.rect, None))).filter(|(_, rect, _)| off(*rect, at) < ABOUT);
        let (mut near, mut over, top) = (Vec::new(), None, window(at, panes, screens));
        for (of, rect, pane) in about {
            // (In a window that lies over it he may mean something that he does not know there.)
            if top.is_some_and(|top| pane.is_none_or(|n| n > top)) {
                continue;
            }
            let own = pane.map(|n| controls(&panes[n])).unwrap_or_default();
            let (views, own): (Vec<Rect>, Vec<Rect>) = own.into_iter().partition(is_view);
            // (Nothing draws him out of a view he points into.)
            let view = views.into_iter().filter(|view| view.contains(at.to_pos2())).min_by(|a, b| a.area().total_cmp(&b.area()));
            let own = own.into_iter().filter(|rect| view.is_none_or(|view| view.contains(rect.center())));
            let mut here: Vec<Target> = own.map(|rect| Target { rect, reach: DRAWS, sure: pane == top }).collect();
            for place in self.all.get(&of).into_iter().flatten().filter(|place| place.times >= USED) {
                let there = there(place.at, rect).to_pos2();
                // (The oftener, the farther off: something he does not know may stand beside it.
                // And twice as far where he mostly goes on to it.)
                let comes = next.as_ref().is_some_and(|(on, at, _)| *on == of && same(*at, place.at));
                let reach = if of == BAR { BESIDE_CLOSE } else { (place.times * 12.).clamp(24., 48.) * if comes { 2. } else { 1. } };
                match here.iter_mut().find(|target| target.rect.contains(there)) {
                    Some(control) => control.reach += reach / 2.,
                    None if pane.is_some_and(|n| panes[n].his) => {}
                    None => {
                        here.push(Target { rect: Rect::from_center_size(there, Vec2::splat(10.)), reach, sure: false });
                        over = over.or_else(|| (there.distance(at.to_pos2()) < 8.).then(|| (of.clone(), place.at)));
                    }
                }
            }
            // (Not what another window covers.)
            let seen = |there: Vec2| window(there, panes, screens) == pane;
            near.extend(here.into_iter().filter(|target| target.rect.distance_to_pos(at.to_pos2()) < ABOUT && seen(target.rect.center().to_vec2())));
        }
        // What the pointer stood on and has left again was not what he meant.
        if let Some((of, place)) = std::mem::replace(&mut self.over, over).filter(|before| self.over.as_ref() != Some(before)) {
            if let Some(place) = self.place(&of, place) {
                place.times -= 0.1;
            }
        }
        near
    }

    /// The hand has let go.
    pub fn ends(&mut self) {
        POINTS.store(false, Relaxed);
        lock(&CONTROLS).clear();
        lock(&NEAR).clear();
    }

    /// The pointer has come to `at`: that is what draws it now. (None: a window is in his hand.)
    pub fn look(&mut self, now: Instant, at: Option<Vec2>, panes: &[Found], screens: &[Monitor]) {
        let near = at.filter(|_| moves().draws).map_or_else(Vec::new, |at| self.near(now, at, panes, screens));
        let by = scale();
        *lock(&NEAR) = near.into_iter().map(|target| Target { rect: Rect::from_min_max(target.rect.min * by, target.rect.max * by), reach: target.reach * by, ..target }).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn screens() -> Vec<Monitor> {
        vec![Monitor { index: 1, name: "DP-1".into(), rect: [0, 0, 2560, 1440], work: [0, 0, 2560, 1396], primary: true }]
    }

    fn pane(handle: isize, program: &str, rect: [i32; 4]) -> Found {
        Found { handle, program: program.into(), rect, ..Found::default() }
    }

    /// He clicks there, one after another, a few seconds apart.
    fn clicks(all: &mut Clicks, from: Instant, panes: &[Found], at: &[[f32; 2]]) -> Instant {
        at.iter().fold(from, |now, at| {
            all.clicked(now, Vec2::from(*at), panes, &screens());
            now + Duration::from_secs(3)
        })
    }

    /// What draws a pointer that is there, in whole points, and from how far off.
    fn reach(all: &mut Clicks, now: Instant, panes: &[Found], at: [f32; 2]) -> Option<(Vec2, i32)> {
        Target::nearest(&all.near(now, Vec2::from(at), panes, &screens()), Vec2::from(at), None).map(|target| (target.rect.center().to_vec2().round(), target.reach as i32))
    }

    /// Where he clicks again and again the pointer is drawn to, wherever the window stands by
    /// then and however large it is. One click may be anywhere.
    #[test]
    fn a_place_he_clicks_again_draws_the_pointer() {
        let (mut all, now) = (Clicks::default(), Instant::now());
        let music = [pane(1, "sonora", [200, 200, 1200, 900])];
        // (Its button to go on, in the middle of the lower edge, and somewhere in a list.)
        let now = clicks(&mut all, now, &music, &[[699., 860.], [420., 400.]]);
        assert_eq!(reach(&mut all, now, &music, [710., 850.]), None);
        let now = clicks(&mut all, now, &music, &[[703., 856.]]);
        assert_eq!(reach(&mut all, now, &music, [715., 845.]), Some((vec2(701., 858.), 24)));
        assert_eq!(reach(&mut all, now, &music, [430., 405.]), None);
        // The window stands elsewhere and is larger: it is in the middle of that one's edge.
        let moved = [pane(1, "sonora", [1000, 100, 2300, 1300])];
        assert_eq!(reach(&mut all, now, &moved, [1660., 1250.]).map(|(at, _)| at), Some(vec2(1651., 1258.)));
        // Another window lies over it, and another program has its own.
        let covered = [pane(2, "firefox", [900, 1200, 2400, 1400]), moved[0].clone()];
        assert_eq!(reach(&mut all, now, &covered, [1660., 1250.]), None);
        // It stands right beside it: who points at something there is not drawn out of it.
        let beside = [pane(2, "firefox", [1665, 0, 2400, 1390]), moved[0].clone()];
        assert_eq!(reach(&mut all, now, &beside, [1668., 1258.]), None);
        assert_eq!(reach(&mut all, now, &beside, [1662., 1258.]).map(|(at, _)| at), Some(vec2(1651., 1258.)));
        // The oftener, the farther off, and twice as far if he mostly clicks it next: here again
        // and again. A double click is one.
        clicks(&mut all, now, &music, &[[702., 858.]; 3]);
        assert_eq!(reach(&mut all, now, &music, [715., 845.]).map(|(_, far)| far), Some(96));
        let mut twice = Clicks::default();
        [0, 300].into_iter().for_each(|ms| twice.clicked(now + Duration::from_millis(ms), vec2(700., 860.), &music, &screens()));
        assert_eq!(reach(&mut twice, now, &music, [700., 850.]), None);
    }

    /// The buttons of a title bar are at one place in all windows, and a panel stands on its
    /// screen's edge.
    #[test]
    fn what_he_closes_one_window_with_closes_the_others() {
        let (mut all, now) = (Clicks::default(), Instant::now());
        let two = [pane(1, "dolphin", [100, 100, 900, 700]), pane(2, "kate", [1000, 300, 2000, 1200])];
        let now = clicks(&mut all, now, &two, &[[884., 114.], [884., 114.], [1200., 1420.], [1201., 1421.]]);
        assert_eq!(reach(&mut all, now, &two, [1972., 320.]).map(|(at, _)| at), Some(vec2(1984., 314.)));
        // (But who goes for the button beside it closes nothing.)
        assert_eq!(reach(&mut all, now, &two, [1962., 314.]), None);
        assert_eq!(reach(&mut all, now, &two, [1210., 1405.]).map(|(at, _)| at), Some(vec2(1201., 1421.)));
        // (The panel lies over a window that reaches down there, too.)
        let low = [pane(4, "kate", [900, 700, 1900, 1500])];
        assert_eq!(reach(&mut all, now, &low, [1210., 1405.]).map(|(at, _)| at), Some(vec2(1201., 1421.)));
        assert_eq!(on(vec2(1201., 1421.), &low, &screens()).map(|(of, _)| of), Some("screen DP-1".into()));
        // Nobody clicks a film in full screen by habit.
        let film = [Found { stays: true, ..pane(3, "mpv", [0, 0, 2560, 1440]) }];
        clicks(&mut all, now, &film, &[[600., 600.]; 3]);
        assert_eq!(reach(&mut all, now, &film, [600., 600.]), None);
    }

    /// What he mostly clicks next draws the pointer from twice as far. What he only passes draws
    /// it less and less.
    #[test]
    fn he_knows_what_comes_next_and_forgets_what_does_not() {
        let (mut all, now) = (Clicks::default(), Instant::now());
        let app = [pane(1, "discord", [0, 0, 1600, 1000])];
        let (mute, call) = ([100., 950.], [500., 60.]);
        let now = clicks(&mut all, now, &app, &[call, mute, call, mute, call]);
        let far = |all: &mut Clicks, now| reach(all, now, &app, [130., 930.]).map(|(_, far)| far);
        assert_eq!(far(&mut all, now), Some(48));
        // (A while later it is one place among others again, and too far off.)
        assert_eq!(far(&mut all, now + NEXT), None);
        let later = now + NEXT;
        assert_eq!(reach(&mut all, later, &app, mute).map(|(_, far)| far), Some(24));
        for _ in 0..12 {
            reach(&mut all, later, &app, mute);
            reach(&mut all, later, &app, [800., 500.]);
        }
        assert_eq!(reach(&mut all, later, &app, mute), None);
    }

    /// The controls of his own windows, as they are drawn: a button, but no view and nothing that
    /// is switched off.
    #[test]
    fn his_own_buttons_are_known_to_the_point() {
        let ctx = egui::Context::default();
        let (mut button, mut view) = (Rect::NOTHING, Rect::NOTHING);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(400., 300.))), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // (The whole window can be dragged about by its ground.)
                ui.interact(ui.max_rect(), ui.id().with("ground"), egui::Sense::click_and_drag());
                button = ui.button("Start").rect;
                ui.add_enabled(false, egui::Button::new("Not now"));
                ui.label("Words");
                view = ui.allocate_response(vec2(300., 200.), egui::Sense::click_and_drag()).rect;
            });
            drawn(ctx, "Test // targets");
        });
        // (It stands on the desktop twice as large.)
        let his = [Found { his: true, title: "Test // targets".into(), ..pane(1, "jai", [1000, 200, 1800, 800]) }];
        let there = |at: egui::Pos2| pos2(1000., 200.) + at.to_vec2() * 2.;
        let on = Rect::from_min_max(there(button.min), there(button.max));
        let at = vec2(on.right() + 20., on.center().y);
        let mut all = Clicks::default();
        assert_eq!(all.near(Instant::now(), at, &his, &screens()), [Target { rect: on, reach: DRAWS, sure: true }]);
        // (Nothing draws him out of a view, where he may click anywhere.)
        let inside = there(view.min).to_vec2() + vec2(8., 4.);
        assert!(on.distance_to_pos(inside.to_pos2()) < ABOUT);
        assert_eq!(all.near(Instant::now(), inside, &his, &screens()), []);
        // From the window beside it the pointer is drawn there too, but no click that is made
        // there is meant for it.
        let left = vec2(990., on.center().y);
        assert!(all.near(Instant::now(), left, &his, &screens()).iter().all(|target| !target.sure));
        // The one he uses draws the pointer from farther off.
        clicks(&mut all, Instant::now(), &his, &[[on.left() + 3., on.top() + 3.], [on.right() - 3., on.bottom() - 3.]]);
        assert!(all.near(Instant::now(), at, &his, &screens())[0].reach > DRAWS);
        // Where he clicks in a view is not kept.
        clicks(&mut all, Instant::now(), &his, &[inside.into(), inside.into()]);
        assert_eq!(all.all.values().map(Vec::len).sum::<usize>(), 1);
    }
}
