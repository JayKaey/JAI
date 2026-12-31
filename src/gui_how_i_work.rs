//! The window of `how_i_work`: the way of a sentence through him as a drawing of his real stages, the way the
//! last one took lit, and below it the time that way took. The stage under the pointer tells what it does.

use crate::holo::{self, lit, Face, Light};
use crate::how_i_work::{self as work, Facts, Mind, Stage, Turn};
use eframe::egui::{self, pos2, vec2, Align2, Pos2, Rect, Ui};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Node {
    Ears,
    Whisper,
    Rules,
    Orders,
    Talk,
    Tools,
    Voice,
}

const NODES: [Node; 7] = [Node::Ears, Node::Whisper, Node::Rules, Node::Orders, Node::Talk, Node::Tools, Node::Voice];
const HIGH: f32 = 66.0;

impl Node {
    /// Its column and row in the drawing.
    fn place(self) -> (f32, f32) {
        match self {
            Self::Ears => (0.0, 1.0),
            Self::Whisper => (1.0, 1.0),
            Self::Rules => (2.0, 0.0),
            Self::Orders => (2.0, 1.0),
            Self::Talk => (2.0, 2.0),
            Self::Tools => (3.0, 0.5),
            Self::Voice => (4.0, 1.0),
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Ears => "EARS",
            Self::Whisper => "WRITTEN",
            Self::Rules => "RULES",
            Self::Orders => "ORDERS",
            Self::Talk => "TALK",
            Self::Tools => "TOOLS",
            Self::Voice => "VOICE",
        }
    }

    /// What it is on this PC.
    fn stands_on(self, facts: &Facts) -> String {
        match self {
            Self::Ears => "voice detection".into(),
            Self::Whisper => format!("Whisper {}", facts.whisper),
            Self::Rules => "no language model".into(),
            // ("unsloth/Qwen3.5-2B-GGUF")
            Self::Orders | Self::Talk => facts.model.rsplit('/').next().unwrap_or_default().trim_end_matches("-GGUF").to_string(),
            Self::Tools => format!("one of {}", facts.tools),
            Self::Voice => facts.voice.clone(),
        }
    }

    fn does(self) -> &'static str {
        match self {
            Self::Ears => "I listen for a voice, and for whether it means me. What does not mean me ends here.",
            Self::Whisper => "Your sentence is written down on this PC, and cleared of what was misheard.",
            Self::Rules => "Most orders are read by fixed rules, in milliseconds and without a language model.",
            Self::Orders => "What no rule reads goes to the language model, which picks the order by examples of yours.",
            Self::Talk => "Questions and talk: the language model answers in its own words, or puts what a tool found into words.",
            Self::Tools => "What is done: on this PC, in my windows, or looked up.",
            Self::Voice => "The answer is spoken clause by clause while the rest of it is still being made.",
        }
    }

    /// Whether the sentence went through it.
    fn took_part(self, turn: &Turn) -> bool {
        let mind = turn.mind.map(|(mind, _)| mind);
        match self {
            Self::Ears | Self::Whisper => turn.written.is_some(),
            Self::Rules => mind == Some(Mind::Rules),
            Self::Orders => mind == Some(Mind::Orders),
            Self::Talk => mind == Some(Mind::Talk) || turn.word.is_some(),
            Self::Tools => !turn.tools.is_empty(),
            Self::Voice => turn.sound.is_some(),
        }
    }

    /// The figure in it.
    fn reads(self, turn: &Turn) -> String {
        let took = |stage: Stage| turn.stages().iter().find(|(s, ..)| *s == stage).map(|(_, from, to)| short(to - from));
        match self {
            Self::Ears => Some(if turn.written.is_some() { "heard".into() } else { "typed".into() }),
            Self::Whisper => took(Stage::Written),
            Self::Rules | Self::Orders if self.took_part(turn) => took(Stage::Understood),
            Self::Talk => took(Stage::Worded),
            Self::Tools => took(Stage::Done),
            Self::Voice => turn.sound.map(short),
            _ => None,
        }
        .unwrap_or_else(|| "\u{2014}".into())
    }
}

/// "3 ms", "0.61 s".
fn short(ms: u64) -> String {
    if ms < 100 { format!("{ms} ms") } else { format!("{:.2} s", ms as f32 / 1000.0) }
}

/// The ways between the stages, each as points with square knees, and whether the sentence went there.
fn ways(at: impl Fn(Node) -> Rect, turn: Option<&Turn>) -> Vec<(Vec<Pos2>, bool)> {
    let across = |from: Node, to: Node| {
        let (a, b) = (at(from).right_center(), at(to).left_center());
        let knee = (a.x + b.x) * 0.5;
        vec![a, pos2(knee, a.y), pos2(knee, b.y), b]
    };
    let (rules, talk, tools, voice) = (at(Node::Rules), at(Node::Talk), at(Node::Tools), at(Node::Voice));
    let on = |node: Node| turn.is_some_and(|turn| node.took_part(turn));
    let read_by = |node: Node| turn.and_then(|turn| turn.mind).is_some_and(|(mind, _)| matches!((node, mind), (Node::Rules, Mind::Rules) | (Node::Orders, Mind::Orders) | (Node::Talk, Mind::Talk)));
    let direct = pos2(voice.center().x, rules.top() + 12.0);
    let below = talk.center().y + 14.0;
    vec![
        (across(Node::Ears, Node::Whisper), on(Node::Whisper)),
        (across(Node::Whisper, Node::Rules), on(Node::Whisper) && read_by(Node::Rules)),
        (across(Node::Whisper, Node::Orders), on(Node::Whisper) && read_by(Node::Orders)),
        (across(Node::Whisper, Node::Talk), on(Node::Whisper) && read_by(Node::Talk)),
        (across(Node::Rules, Node::Tools), on(Node::Tools) && read_by(Node::Rules)),
        (across(Node::Orders, Node::Tools), on(Node::Tools) && read_by(Node::Orders)),
        // An answer a rule has at once, over the tools; what a tool found, put into words; and the model's words.
        (vec![pos2(rules.right(), direct.y), direct, voice.center_top()], on(Node::Voice) && read_by(Node::Rules) && !on(Node::Tools)),
        (across(Node::Tools, Node::Voice), on(Node::Tools) && on(Node::Voice) && !on(Node::Talk)),
        (vec![tools.center_bottom(), pos2(tools.center().x, talk.center().y - 14.0), pos2(talk.right(), talk.center().y - 14.0)], on(Node::Tools) && on(Node::Talk)),
        (vec![pos2(talk.right(), below), pos2(voice.center().x, below), voice.center_bottom()], on(Node::Talk) && on(Node::Voice)),
    ]
}

/// The point at `share` (0 to 1) of a way.
fn along(points: &[Pos2], share: f32) -> Pos2 {
    let mut left = share * points.windows(2).map(|two| two[0].distance(two[1])).sum::<f32>();
    for two in points.windows(2) {
        let long = two[0].distance(two[1]);
        if left <= long && long > 0.0 {
            return two[0].lerp(two[1], left / long);
        }
        left -= long;
    }
    *points.last().unwrap_or(&Pos2::ZERO)
}

/// `clock`: seconds, for the pulses on the way; `now`: how long the sentence is on its way, in milliseconds.
fn draw(ui: &Ui, r: Rect, turn: Option<&Turn>, facts: &Facts, clock: f32, now: u64, pointer: Option<Pos2>) {
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(r.expand(super::OWN_MARGIN)));
    let r = r.shrink2(vec2(10.0, 4.0));
    let heading = turn.map_or("Nothing was asked since I was started.".to_string(), |turn| format!("\u{201C}{}\u{201D}", turn.words));
    // (On the phone it runs from top to bottom.)
    let phone = super::far::upright();
    let words = holo::galley_within(&p, Face::Body, &heading, 17.0, t.ink(), r.width() - if phone { 80.0 } else { 170.0 });
    p.galley(r.left_top() + vec2(0.0, 2.0), words.clone(), t.ink());
    if let Some(turn) = turn {
        holo::text(&p, r.right_top() + vec2(0.0, 12.0), Align2::RIGHT_CENTER, Face::Figure, &turn.at.format("%H:%M:%S").to_string(), 14.0, t.muted());
    }

    // (On a phone held sideways the account stands beside the time, and the stages are lower.)
    let low = r.height() < 360.0;
    let strip = Rect::from_min_max(pos2(r.left(), r.bottom() - if low { 52.0 } else { 96.0 }), r.max);
    let field = Rect::from_min_max(pos2(r.left(), r.top() + words.size().y.min(48.0) + 22.0), pos2(r.right(), strip.top() - 12.0));
    let (along_x, along_y) = if phone { (2.0, 4.0) } else { (4.0, 2.0) };
    let wide = ((field.width() - along_x * if phone { 8.0 } else { 30.0 }) / (along_x + 1.0)).min(176.0);
    let high = HIGH.min((field.height() - 8.0 * along_y) / (along_y + 1.0));
    let step = vec2((field.width() - wide) / along_x, (field.height() - high) / along_y);
    let at = |node: Node| {
        let (column, row) = node.place();
        let (column, row) = if phone { (row, column) } else { (column, row) };
        Rect::from_min_size(field.min + vec2(column * step.x, row * step.y), vec2(wide, high))
    };
    let answered = turn.and_then(Turn::answered);
    let mut light = Light::glowing(&p, "how-i-work", r.expand(super::OWN_MARGIN), 240);
    let ways = if phone {
        // (The same ways, with across and down in each other's place.)
        let turned = |r: Rect| Rect::from_min_max(pos2(r.min.y, r.min.x), pos2(r.max.y, r.max.x));
        ways(|node| turned(at(node)), turn).into_iter().map(|(points, lit)| (points.into_iter().map(|p| pos2(p.y, p.x)).collect(), lit)).collect()
    } else {
        ways(at, turn)
    };
    for (points, _) in ways.iter().filter(|(_, lit)| !lit) {
        holo::path(&p, points, holo::a(t.ink(), 0.20));
    }
    for (points, _) in ways.iter().filter(|(_, lit)| *lit) {
        for two in points.windows(2) {
            light.seg(two[0], two[1], 1.4, lit(t.accent(), 0.75));
        }
        // What runs along it: one pulse at a time, quick on the way and slow once it is over.
        let share = (clock * if answered.is_some() { 0.35 } else { 1.4 }).fract();
        let (head, tail) = (along(points, share), along(points, (share - 0.06).max(0.0)));
        light.seg(tail, head, 3.0, lit(t.hot(), if answered.is_some() { 0.5 } else { 1.0 }));
    }
    light.spill = 0.45;
    light.paint(&p);

    for node in NODES {
        let (rect, part) = (at(node), turn.is_some_and(|turn| node.took_part(turn)));
        let over = pointer.is_some_and(|at| rect.contains(at));
        let shape = holo::plate(rect, [0.0, 0.0, 10.0, 0.0]);
        p.add(egui::Shape::convex_polygon(shape.clone(), t.void(), egui::Stroke::NONE));
        p.add(egui::Shape::convex_polygon(shape.clone(), holo::a(t.ink(), if over { 0.08 } else { 0.035 }), egui::Stroke::NONE));
        holo::outline(&p, &shape, if part { holo::a(t.accent(), 0.95) } else { holo::a(t.ink(), if over { 0.6 } else { 0.32 }) });
        let inside = rect.shrink2(vec2(10.0, 8.0 - (HIGH - high).clamp(0.0, 12.0) * 0.35));
        holo::text(&p, inside.left_top() + vec2(0.0, 5.0), Align2::LEFT_CENTER, Face::Label, node.title(), 9.0, if part { t.accent() } else { t.muted() });
        let figure = turn.map_or("\u{2014}".to_string(), |turn| node.reads(turn));
        holo::text(&p, inside.left_center() + vec2(0.0, 2.0), Align2::LEFT_CENTER, Face::Figure, &figure, 17.0, if part { t.ink() } else { t.muted() });
        let small = crate::hud_lines::fit(&p, &node.stands_on(facts), &holo::font(Face::Body, 12.0), inside.width());
        holo::text(&p, inside.left_bottom() + vec2(0.0, -4.0), Align2::LEFT_CENTER, Face::Body, &small, 12.0, t.muted());
    }

    // The time it took, to scale.
    // (Under way the picture is newer than the moment it was asked for: nothing runs past the end of the scale.)
    let last = turn.map(Turn::stages).unwrap_or_default().iter().map(|(.., to)| *to).max().unwrap_or(0);
    let total = answered.unwrap_or(now).max(last).max(100);
    let line = Rect::from_min_max(pos2(strip.left(), strip.top() + 20.0), pos2(if low { strip.center().x } else { strip.right() }, strip.top() + 29.0));
    let x = |ms: u64| line.left() + line.width() * ms as f32 / total as f32;
    holo::rule(&p, line.left_bottom() + vec2(0.0, 5.0), line.right_bottom() + vec2(0.0, 5.0), holo::a(t.ink(), 0.30));
    let every = [50, 100, 250, 500, 1000, 2500, 5000, 10_000, 30_000, 60_000].into_iter().find(|every| total / every <= 8).unwrap_or(120_000);
    for ms in (0..=total).step_by(every as usize) {
        let at = pos2(x(ms), line.bottom() + 5.0);
        holo::rule(&p, at, at + vec2(0.0, 4.0), holo::a(t.ink(), 0.45));
        let (anchor, name) = if ms == 0 { (Align2::LEFT_CENTER, "0".to_string()) } else { (Align2::CENTER_CENTER, short(ms).replace(".00", "").replace("0 s", " s").replace(". s", " s")) };
        if x(ms) < line.right() - 24.0 {
            holo::text(&p, at + vec2(0.0, 13.0), anchor, Face::Figure, &name, 12.0, t.muted());
        }
    }
    let mut bars = Light::new(&p);
    for (i, (stage, from, to)) in turn.map(Turn::stages).unwrap_or_default().into_iter().enumerate() {
        let bar = Rect::from_min_max(pos2(x(from) + 1.0, line.top()), pos2((x(to) - 1.0).max(x(from) + 2.0), line.bottom()));
        let colour = match stage {
            Stage::Understood | Stage::Done | Stage::Worded => holo::a(t.accent(), if i % 2 == 0 { 1.0 } else { 0.78 }),
            _ => holo::a(t.ink(), 0.62),
        };
        p.rect_filled(bar, 0.0, colour);
        let name = holo::galley(&p, Face::Label, stage.label(), 8.5, t.ink());
        if name.size().x + 6.0 < bar.width() {
            p.galley(pos2(bar.left(), line.top() - 15.0), name, t.ink());
        }
    }
    if let Some(end) = answered {
        bars.seg(pos2(x(end), line.top() - 5.0), pos2(x(end), line.bottom() + 5.0), 1.6, lit(t.accent(), 0.9));
    }
    bars.paint(&p);

    // What the stage under the pointer does, else where the time went.
    let told = pointer.and_then(|on| NODES.into_iter().find(|node| at(*node).contains(on))).map(|node| node.does().to_string());
    let told = told.or_else(|| turn.and_then(Turn::account).map(|account| format!("{account}."))).unwrap_or_default();
    let at = if low { pos2(line.right() + 24.0, strip.top() + 8.0) } else { pos2(strip.left(), strip.bottom() - 37.0) };
    holo::wrapped(&p, at, strip.right() - at.x, Face::Body, &told, 14.0, holo::a(t.ink(), 0.82), 2);
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    let pointer = ui.allocate_rect(r, egui::Sense::hover()).hover_pos();
    let turn = work::last();
    let now = turn.as_ref().map_or(0, |turn| turn.began.elapsed().as_millis() as u64);
    // (On its way he draws every frame, for a while after it the pulses, then only now and then.)
    let on_its_way = turn.as_ref().is_some_and(|turn| turn.over.is_none()) && now < 60_000;
    let fresh = turn.as_ref().is_some_and(|turn| turn.over.is_some_and(|over| now < over + 12_000));
    let clock = if on_its_way || fresh { ui.input(|i| i.time) as f32 } else { 0.0 };
    draw(ui, r, turn.as_ref(), &work::facts(), clock, now, pointer);
    ui.ctx().request_repaint_after(Duration::from_millis(if on_its_way || fresh { 33 } else { 400 }));
}

pub(super) fn show(ctx: &egui::Context) {
    super::OwnView { id: "how_i_work", title: "How I work".into(), size: [1000.0, 560.0], least: [760.0, 480.0], block: [960.0, 520.0], open: work::is_open, close: work::close, body }.show(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage as Room};

    #[test]
    fn how_i_work_draws_the_way_of_a_sentence() {
        let _look = crate::holo_theme::look_for_pictures();
        let facts = Facts { whisper: "large-v3-turbo-q5_0".into(), model: "Qwen3.5-2B-Q4_K_M".into(), voice: "bm_george".into(), tools: 412 };
        let [rule, talk, typed] = work::samples();
        let on_its_way = Turn { sound: None, over: None, ..rule.clone() };
        let shown = [("rule", Some(&rule), None), ("talk", Some(&talk), None), ("typed", Some(&typed), Some(Node::Orders)), ("on_its_way", Some(&on_its_way), None), ("nothing", None, None)];
        for (name, turn, over) in shown {
            for (size, wide) in [(vec2(972.0, 520.0), ""), (vec2(732.0, 440.0), "_narrow")] {
                let mut stage = Room::new(size + vec2(48.0, 48.0));
                let frame = stage.frames(2, &mut |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let r = Rect::from_min_size(pos2(24.0, 24.0), size);
                        draw(ui, r, turn, &facts, 0.8, 900, over.map(|_| r.center()));
                    });
                });
                if wide.is_empty() || name == "talk" {
                    stage.raster(&frame).save(&format!("panel_how_i_work_{name}{wide}"));
                }
                assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}{wide}");
                assert!(!frame.find_text("TALK").is_empty(), "{name}{wide}");
            }
        }
    }

    /// On his phone it runs from top to bottom, and every name in it is whole.
    #[test]
    fn how_i_work_fits_a_phone() {
        let _look = crate::holo_theme::look_for_pictures();
        let facts = Facts { whisper: "large-v3-turbo-q5_0".into(), model: "Qwen3.5-2B-Q4_K_M".into(), voice: "bm_george".into(), tools: 412 };
        let [rule, talk, _] = work::samples();
        for (name, turn) in [("rule", Some(&rule)), ("talk", Some(&talk)), ("nothing", None)] {
            let mut stage = Room::new(vec2(390.0, 700.0));
            let frame = stage.frames(2, &mut |ctx| {
                super::super::far::drawn_for(super::super::far::Seat::Phone, || {
                    egui::CentralPanel::default().show(ctx, |ui| draw(ui, Rect::from_min_size(pos2(14.0, 8.0), vec2(362.0, 684.0)), turn, &facts, 0.8, 900, None));
                });
            });
            stage.raster(&frame).save(&format!("phone_how_i_work_{name}"));
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::cut_sideways(&frame), Vec::<String>::new(), "{name}");
            assert!(["EARS", "WRITTEN", "RULES", "ORDERS", "TALK", "TOOLS", "VOICE"].iter().all(|part| !frame.find_text(part).is_empty()), "{name}");
        }
        assert_eq!(visual::on_an_ipad("how_i_work", &mut |ui| draw(ui, ui.max_rect(), Some(&rule), &facts, 0.8, 900, None)), Vec::<String>::new());
    }

    #[test]
    fn how_i_work_lights_the_way_that_was_taken() {
        let [rule, talk, typed] = work::samples();
        let at = |node: Node| Rect::from_min_size(pos2(200.0 * node.place().0, 120.0 * node.place().1), vec2(140.0, HIGH));
        let taken = |turn: &Turn| ways(at, Some(turn)).iter().map(|(_, lit)| *lit).collect::<Vec<_>>();
        assert_eq!(taken(&rule).iter().filter(|lit| **lit).count(), 4, "ears, whisper, rules, tools, voice");
        assert_eq!(taken(&talk).iter().filter(|lit| **lit).count(), 3, "ears, whisper, conversation, voice");
        assert_eq!(taken(&typed).iter().filter(|lit| **lit).count(), 1, "orders, tools: typed and without a word");
        assert_eq!((short(4), short(610)), ("4 ms".into(), "0.61 s".into()));
        let way = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 30.0)];
        assert_eq!((along(&way, 0.0), along(&way, 0.25), along(&way, 1.0)), (way[0], way[1], way[2]));
    }
}
