//! How a widget of Sir's looks: every part of its design (`widget_design`), whatever its source says (`widget_data`), in the
//! form it was given, by one painter. It draws for the windows on his desktop (`gui_tiles`) and for the pictures his TV shows
//! (`widget_picture`).

use crate::holo::{self, a, lit, mix, Face as Type};
use crate::tiles::{Row, Tile};
use crate::widget_data::{self, Kind};
use crate::widget_design::{Design, Form, Part};
use chrono::{Datelike, Duration as Span, Local, NaiveDate, Timelike, Utc};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// How wide a widget is at the size 1 (points), and what it keeps free at its edges.
pub const WIDE: f32 = 238.0;
const PAD: f32 = 15.0;
/// Between two parts beside each other, and between two rows of them.
const BESIDE: f32 = 16.0;
const BELOW: f32 = 13.0;
const NORTH: f32 = -PI / 2.0;

/// What a widget shows now: every part of its design with what its source says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub title: String,
    pub rows: Vec<Vec<(Part, Tile)>>,
    pub look: String,
    pub bare: bool,
    pub wide: f32,
}

/// Something in it that can be pressed, and what that does (`widget_data::pressed`).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub at: Rect,
    pub does: String,
}

impl Shown {
    /// Parts with nothing to show now are left out (no song plays). None: not one of them has something.
    pub fn of(design: &Design, held: impl Fn(&str) -> Option<Tile>) -> Option<Shown> {
        let now = |part: &Part| {
            let mut tile = held(&part.of).filter(|tile| !tile.empty)?;
            tile.alert = part.warn.zip(tile.value).is_some_and(|(at, value)| if part.under { value <= at } else { value >= at });
            // (Only what is seen of it: what merely moves on unseen is no reason to draw it again.)
            if !matches!(drawn_as(part), Form::Chart | Form::Columns) {
                tile.course.clear();
            }
            tile.value = None;
            tile.share = tile.share.map(|share| (share * 200.0).round() / 200.0);
            Some((part.clone(), tile))
        };
        let title = design.title.clone().unwrap_or_default();
        let mut rows: Vec<Vec<(Part, Tile)>> = design.rows.iter().map(|row| row.iter().filter_map(now).collect::<Vec<_>>()).filter(|row| !row.is_empty()).collect();
        // (Its name is not written twice, "weather" above "weather".)
        if let Some([(part, tile)]) = rows.first_mut().map(Vec::as_mut_slice) {
            if !title.is_empty() && title.eq_ignore_ascii_case(if part.label.is_empty() { &tile.label } else { &part.label }) {
                (part.label, tile.label) = Default::default();
            }
        }
        (!rows.is_empty()).then(|| Shown { title, rows, look: design.look.clone(), bare: design.bare, wide: design.wide })
    }

    pub fn width(&self, k: f32) -> f32 {
        WIDE * self.wide * k
    }

    fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.rows.iter().flatten().map(|(_, tile)| tile)
    }

    /// What moves in it by itself: the milliseconds from one picture of it to the next.
    pub fn beats(&self) -> Option<i64> {
        let game = crate::hud_feel::game_on_screen();
        let now = Utc::now().timestamp_millis();
        self.tiles()
            .filter_map(|tile| {
                let far = |until: i64| if until - now > 2 * 86_400_000 { 60_000 } else { 1000 };
                match () {
                    _ if crate::widget_scene::moves(&tile.scene) || tile.sound => Some(if game { 1000 } else { 33 }),
                    _ if tile.since.is_some() => Some(1000),
                    _ if tile.until.is_some() || tile.rows.iter().any(|r| r.until.is_some()) => tile.until.into_iter().chain(tile.rows.iter().filter_map(|r| r.until)).map(far).min(),
                    // (Beside a game a clock moves only with the minutes.)
                    _ if tile.clock.is_some() => Some(if game { 60_000 } else { 1000 }),
                    _ if tile.sun.is_some() || !tile.scene.is_empty() => Some(60_000),
                    _ => None,
                }
            })
            .min()
    }
}

/// The form a part is really drawn in.
pub fn drawn_as(part: &Part) -> Form {
    let kind = widget_data::kind(&part.of);
    if part.form == Form::Best || !kind.takes(part.form) { kind.best() } else { part.form }
}

struct Brush<'a> {
    p: &'a Painter,
    k: f32,
    /// Where the pointer is: a key under it is lit.
    over: Option<Pos2>,
    hits: Vec<Hit>,
}

/// Draws it from `at` down, `k` times as large as usual. How high it is, and what can be pressed in it.
pub fn paint(p: &Painter, at: Pos2, shown: &Shown, k: f32, over: Option<Pos2>) -> (f32, Vec<Hit>) {
    let _worn = (!shown.look.is_empty()).then(|| crate::holo_theme::wear(Some(crate::theme_store::resolve(&shown.look))));
    let mut brush = Brush { p, k, over, hits: Vec::new() };
    let (left, wide) = (at.x + PAD * k, shown.width(k) - 2.0 * PAD * k);
    let mut y = at.y + 12.0 * k;
    if !shown.title.is_empty() {
        y = brush.heading(pos2(left, y), wide, &shown.title, holo::theme().ink());
    }
    let alone = shown.rows.len() == 1 && shown.rows[0].len() == 1;
    // (Keys alone begin below the two marks that come up under the pointer.)
    if shown.title.is_empty() && shown.rows[0].iter().all(|(part, tile)| part.label.is_empty() && *tile == Tile { keys: tile.keys.clone(), ..Tile::default() }) {
        y += 14.0 * k;
    }
    let mut rows = &shown.rows[..];
    while let Some(first) = rows.first() {
        if rows.len() < shown.rows.len() {
            y += BELOW * k;
        }
        let beside = first.len();
        // (Rows with something high beside something low become columns, each with steps of its own: so no hole is left.)
        let alike = rows.iter().take_while(|row| row.len() == beside).count();
        let uneven = |row: &Vec<(Part, Tile)>| row.iter().map(|(part, _)| stands(part)).fold((f32::MAX, 0.0f32), |(low, high), s| (low.min(s), high.max(s)));
        let loose = beside > 1 && rows[..alike].iter().map(uneven).any(|(low, high)| high - low > 40.0);
        let (now, later) = rows.split_at(if loose { alike } else { 1 });
        let column = (wide - BESIDE * k * (beside - 1) as f32) / beside as f32;
        let (mut ends, mut full) = (vec![y; beside], vec![0.0f32; beside]);
        for (n, row) in now.iter().enumerate() {
            for ((part, tile), c) in row.iter().zip(places(row, &full)) {
                let top = ends[c] + if n > 0 { BELOW * k } else { 0.0 };
                ends[c] = brush.part(pos2(left + (column + BESIDE * k) * c as f32, top), column, part, tile, beside == 1, alone && shown.title.is_empty());
                full[c] += stands(part);
            }
        }
        let bottom = ends.into_iter().fold(y, f32::max);
        // (What stands beside something else has a hairline between.)
        if now.iter().flatten().any(|(part, _)| !matches!(drawn_as(part), Form::Ring | Form::Dial)) {
            for c in 1..beside {
                let x = left + (column + BESIDE * k) * c as f32 - BESIDE * k / 2.0;
                holo::rule(p, pos2(x, y + 2.0 * k), pos2(x, bottom - 2.0 * k), a(holo::theme().ink(), 0.10));
            }
        }
        (y, rows) = (bottom, later);
    }
    (y + 11.0 * k - at.y, brush.hits)
}

/// How high a part stands, roughly: by what it is and not by what it says just now, so that nothing changes sides.
fn stands(part: &Part) -> f32 {
    part.large.max(0.7) * match drawn_as(part) {
        Form::Dial => 160.0,
        Form::Chart | Form::Columns => 115.0,
        Form::Clock | Form::Ring | Form::List => 95.0,
        Form::Text | Form::Bar => 50.0,
        Form::Best => match part.of.split(':').next().unwrap_or_default() {
            "music" | "picture" => 280.0,
            "weather" => 190.0,
            "month" | "calculator" => 160.0,
            of if crate::widget_scene::ALL.contains(&of) => 150.0,
            _ => 100.0,
        },
        _ => 80.0,
    }
}

/// Which column each of a row's parts goes to: as they stand, or the highest one to where there is the most room.
fn places(row: &[(Part, Tile)], full: &[f32]) -> Vec<usize> {
    let ends = |to: &[usize]| to.iter().zip(row).map(|(c, (part, _))| full[*c] + stands(part)).fold(0.0f32, f32::max);
    let plain: Vec<usize> = (0..row.len()).collect();
    let (mut parts, mut free, mut even) = (plain.clone(), plain.clone(), plain.clone());
    parts.sort_by(|a, b| stands(&row[*b].0).total_cmp(&stands(&row[*a].0)));
    free.sort_by(|a, b| full[*a].total_cmp(&full[*b]));
    parts.iter().zip(&free).for_each(|(part, column)| even[*part] = *column);
    if ends(&even) + 8.0 < ends(&plain) { even } else { plain }
}

/// How high it would be.
pub fn height(ctx: &egui::Context, shown: &Shown, k: f32) -> f32 {
    let mut ghost = ctx.layer_painter(egui::LayerId::background());
    ghost.set_opacity(0.0);
    paint(&ghost, Pos2::ZERO, shown, k, None).0
}

/// The scale at which it fits into `room`, and how large it is then. (Small type does not shrink with the rest: at a small
/// scale it is higher than its height at 1 says.)
pub fn fitted(ctx: &egui::Context, shown: &Shown, room: Vec2) -> (f32, Vec2) {
    let size = |k: f32| vec2(shown.width(k), height(ctx, shown, k));
    let mut k = (room / size(1.0)).min_elem().min(1.5);
    for _ in 0..4 {
        let over = (size(k).y / room.y).max(size(k).x / room.x);
        if over <= 1.0 {
            break;
        }
        k *= 0.98 / over;
    }
    (k, size(k))
}

/// A name that fits under a small ring.
fn short(label: &str) -> String {
    const SHORT: [(&str, &str); 7] = [("Processor", "CPU"), ("Graphics card", "GPU"), ("Memory", "RAM"), ("Video memory", "VRAM"), ("Processor temperature", "CPU"), ("Graphics temperature", "GPU"), ("Day so far", "Day")];
    SHORT.iter().find(|(long, _)| *long == label).map_or(label, |(_, short)| short).to_string()
}

/// "4:05", "1:02:30".
pub fn left_until(ms: i64) -> String {
    let s = (ms.max(0) + 500) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// What is left as a figure and its small word: ("12", "days 4 h"), ("27:14:05", "").
fn counted(ms: i64) -> (String, String) {
    let (days, hours) = (ms.max(0) / 86_400_000, ms.max(0) / 3_600_000 % 24);
    if days >= 2 { (days.to_string(), if hours > 0 { format!("days {hours} h") } else { "days".into() }) } else { (left_until(ms), String::new()) }
}

/// The keys that wear a sign.
const SIGNS: [&str; 6] = ["play", "pause", "next", "previous", "more", "less"];

struct Tones {
    ink: Color32,
    muted: Color32,
    /// What is measured: the accent, or the colour of a warning.
    tone: Color32,
    seen: f32,
}

impl Brush<'_> {
    fn heading(&self, at: Pos2, wide: f32, label: &str, colour: Color32) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let label = holo::galley_within(self.p, Type::Label, label, 8.0 * k.max(1.0), colour, (wide - 24.0 * k).max(wide * 0.7));
        let (w, h) = (label.size().x, label.size().y);
        self.p.galley(at, label, colour);
        if wide - w > 20.0 * k {
            holo::rule(self.p, pos2(at.x + w + 9.0 * k, at.y + h / 2.0), pos2(at.x + wide, at.y + h / 2.0), a(t.ink(), 0.13));
        }
        at.y + h + 9.0 * k
    }

    /// `row`: it has its row for itself; `alone`: it is all there is.
    fn part(&mut self, at: Pos2, wide: f32, part: &Part, tile: &Tile, row: bool, alone: bool) -> f32 {
        // (A watch that runs shows what it has run.)
        let runs = tile.since.map(|since| Tile { big: left_until(Utc::now().timestamp_millis() - since), ..tile.clone() });
        let tile = runs.as_ref().unwrap_or(tile);
        let (t, k, form) = (holo::theme(), self.k, drawn_as(part));
        let seen = if tile.old { 0.5 } else { 1.0 };
        let alert = tile.alert.then(|| a(t.alert(), seen));
        let c = Tones { ink: alert.unwrap_or(a(t.ink(), seen)), muted: a(t.muted(), seen), tone: alert.unwrap_or(a(t.accent(), seen)), seen };
        let label = if part.label.is_empty() { &tile.label } else { &part.label };
        let shares = widget_data::kind(&part.of) == Kind::Shares;
        let mut at = at;
        // (A ring in company wears its name under it, a bar has it beside its figure.)
        let within = matches!(form, Form::Ring | Form::Dial) && !(row && (alone || shares)) || form == Form::Bar && !shares;
        if !label.is_empty() && !within {
            at.y = self.heading(at, wide, label, c.muted);
        }
        let large = part.large;
        match form {
            Form::Ring if shares => {
                let each: Vec<&Row> = tile.rows.iter().filter(|r| r.share.is_some()).take(4).collect();
                let column = (wide - 10.0 * k * (each.len().max(1) - 1) as f32) / each.len().max(1) as f32;
                let mut bottom = at.y;
                for (n, r) in each.iter().enumerate() {
                    let share = r.share.unwrap_or(0.0);
                    bottom = bottom.max(self.ring(pos2(at.x + (column + 10.0 * k) * n as f32, at.y), column, share, &format!("{:.0} %", share * 100.0), &short(&r.left), large, &c));
                }
                bottom
            }
            Form::Ring => {
                let share = tile.share.unwrap_or(0.0);
                if alone && (!tile.line.is_empty() || !tile.after.is_empty()) {
                    // The ring, and what else is known beside it.
                    let r = 40.0 * k * large.min(1.6);
                    let bottom = self.ring(at, r * 2.24, share, &tile.big, "", large, &c);
                    let (x, room) = (at.x + r * 2.24 + 14.0 * k, wide - r * 2.24 - 14.0 * k);
                    let mut y = at.y + r * 1.11 - if tile.after.is_empty() || tile.line.is_empty() { 9.0 } else { 20.0 } * k;
                    if !tile.after.is_empty() {
                        y = holo::text(self.p, pos2(x, y), Align2::LEFT_TOP, Type::Figure, &tile.after, 22.0 * k, c.ink).bottom() + 2.0 * k;
                    }
                    if !tile.line.is_empty() {
                        holo::wrapped(self.p, pos2(x, y), room, Type::Body, &tile.line, 13.0 * k, c.muted, 3);
                    }
                    return bottom;
                }
                self.ring(at, wide, share, &tile.big, &if alone { String::new() } else { short(label) }, large, &c)
            }
            Form::Dial => self.dial(at, wide, tile.clock.unwrap_or(0), if part.of == "clock" { "" } else { label }, row, large, &c),
            Form::Clock => self.digits(at, wide, tile, large, &c),
            Form::Countdown | Form::Figure if tile.until.is_some() => {
                let (big, after) = counted(tile.until.unwrap_or(0) - Utc::now().timestamp_millis());
                let mut y = at.y;
                if !tile.big.is_empty() {
                    let what = if tile.after.is_empty() { tile.big.clone() } else { format!("{} · {}", tile.big, tile.after) };
                    y += holo::wrapped(self.p, pos2(at.x, y), wide, Type::Strong, &what, 15.0 * k, c.ink, 2) + 7.0 * k;
                }
                y = self.figure(pos2(at.x, y), wide, &big, &after, if row { 38.0 } else { 27.0 } * k * large, &c);
                self.small(pos2(at.x, y), wide, &tile.line, &c)
            }
            Form::Countdown | Form::Figure => {
                let y = self.figure(at, wide, if tile.big.is_empty() { "—" } else { &tile.big }, &tile.after, if row { 40.0 } else { 28.0 } * k * large, &c);
                self.small(pos2(at.x, y), wide, &tile.line, &c)
            }
            Form::Text => {
                let line = match tile.until {
                    Some(until) => { let (big, after) = counted(until - Utc::now().timestamp_millis()); [format!("{big} {after}").trim().to_string(), tile.line.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ") }
                    None => [&tile.big, &tile.after, &tile.line].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
                };
                let size = if tile.large { 19.0 } else { 14.5 } * large;
                at.y + holo::wrapped(self.p, at, wide, if tile.large { Type::Head } else { Type::Strong }, &line, size * k, c.ink, if tile.large { 6 } else { 10 }) + 2.0 * k
            }
            Form::Bar if !shares => self.rows(at, wide, &[Row { left: label.clone(), right: tile.big.clone(), share: tile.share, ..Row::default() }], large, &c),
            Form::Bar | Form::List => {
                let mut y = at.y;
                if !tile.big.is_empty() {
                    y = self.figure(at, wide, &tile.big, &tile.after, 26.0 * k * large, &c) + 4.0 * k;
                }
                if !tile.line.is_empty() {
                    y = self.small(pos2(at.x, y), wide, &tile.line, &c) + 3.0 * k;
                }
                self.rows(pos2(at.x, y), wide, &tile.rows, large, &c)
            }
            Form::Chart | Form::Columns => {
                let mut y = at.y;
                if !tile.big.is_empty() {
                    y = self.figure(at, wide, &tile.big, &tile.after, 25.0 * k * large.min(1.6), &c) + 5.0 * k;
                }
                // (Fewer words than columns: each at the first of its own.)
                let step = (tile.course.len() / tile.under.len().max(1)).max(1);
                let bars: Vec<(f32, String)> = if shares { tile.rows.iter().filter_map(|r| Some((r.share? * 100.0, short(&r.left)))).collect() } else { tile.course.iter().enumerate().map(|(n, v)| (*v, tile.under.get(n / step).filter(|_| n % step == 0).cloned().unwrap_or_default())).collect() };
                let plot = Rect::from_min_size(pos2(at.x, y + 3.0 * k), vec2(wide, 46.0 * k * large));
                y = if form == Form::Chart { self.chart(plot, tile, &c) } else { self.columns(plot, &bars, if shares { Some([0.0, 100.0]) } else { tile.within }, &c) };
                self.small(pos2(at.x, y + if tile.line.is_empty() { 0.0 } else { 3.0 * k }), wide, &tile.line, &c)
            }
            Form::Best => self.own(at, wide, tile, large, row, &c),
        }
    }

    /// A figure, made to fit, and what stands small beside it (under it where there is no room).
    fn figure(&self, at: Pos2, wide: f32, big: &str, after: &str, size: f32, c: &Tones) -> f32 {
        let (k, high) = (self.k, size * 1.05);
        let full = holo::galley(self.p, Type::Figure, big, size, c.ink).size().x;
        let size = size * (wide / full.max(1.0)).clamp(0.3, 1.0);
        let r = holo::text(self.p, pos2(at.x, at.y + high / 2.0), Align2::LEFT_CENTER, Type::Figure, big, size, c.ink);
        if after.is_empty() {
            return at.y + high;
        }
        let room = at.x + wide - r.right() - 8.0 * k;
        let small = 12.5 * k;
        let needs = holo::galley(self.p, Type::Body, after, small, c.muted).size().x;
        if room >= needs.min(60.0 * k) {
            let after = holo::galley_within(self.p, Type::Body, after, small, c.muted, room);
            self.p.galley(pos2(r.right() + 8.0 * k, at.y + high / 2.0 + size * 0.30 - after.size().y), after, c.muted);
            return at.y + high;
        }
        let after = holo::galley_within(self.p, Type::Body, after, small, c.muted, wide);
        let below = at.y + high + after.size().y;
        self.p.galley(pos2(at.x, at.y + high), after, c.muted);
        below
    }

    /// The sentence under a figure.
    fn small(&self, at: Pos2, wide: f32, line: &str, c: &Tones) -> f32 {
        if line.is_empty() { at.y } else { at.y + 2.0 * self.k + holo::wrapped(self.p, at + vec2(0.0, 2.0 * self.k), wide, Type::Body, line, 13.0 * self.k, c.muted, 4) }
    }

    fn ring(&self, at: Pos2, wide: f32, share: f32, figure: &str, caption: &str, large: f32, c: &Tones) -> f32 {
        let k = self.k;
        let r = (40.0 * k * large.min(1.6)).min(wide / 2.24);
        let middle = pos2(at.x + wide / 2.0, at.y + r * 1.12);
        let figure = figure.replace(" %", "%");
        crate::holo_kit::gauge(self.p, middle, r, share, "", "", c.tone, 1.0);
        let full = holo::galley(self.p, Type::Figure, &figure, r * 0.58, c.ink).size().x;
        holo::text(self.p, middle, Align2::CENTER_CENTER, Type::Figure, &figure, r * 0.58 * (r * 1.42 / full.max(1.0)).min(1.0), c.ink);
        let mut y = middle.y + r * 1.12;
        if !caption.is_empty() {
            let caption = holo::galley_within(self.p, Type::Label, caption, 7.5 * k.max(1.0), c.muted, wide);
            y += 5.0 * k;
            let low = caption.size().y;
            self.p.galley(pos2(middle.x - caption.size().x / 2.0, y), caption, c.muted);
            y += low;
        }
        y
    }

    /// A clock with hands.
    fn dial(&self, at: Pos2, wide: f32, ahead: i32, caption: &str, row: bool, large: f32, c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let now = Utc::now().naive_utc() + Span::seconds(ahead.into());
        let r = (62.0 * k * large.min(1.8)).min(wide / 2.0);
        let middle = pos2(at.x + wide / 2.0, at.y + r);
        let hair = holo::px(self.p);
        let mut light = holo::Light::new(self.p);
        light.band(middle, r * 0.90, r, 0.0, TAU, a(t.ink(), 0.06 * c.seen));
        light.ticks(middle, r * 0.95, r, 0.0, TAU, 60, hair, a(t.ink(), 0.30 * c.seen));
        light.ticks(middle, r * 0.88, r, 0.0, TAU, 12, (1.6 * k).max(hair), a(t.ink(), 0.85 * c.seen));
        let turn = |share: f32| NORTH + share * TAU;
        let (h, m, s) = (now.hour() as f32, now.minute() as f32, now.second() as f32);
        let hand = |light: &mut holo::Light, angle: f32, long: f32, width: f32, colour: Color32| light.seg(holo::polar(middle, -0.12 * r, angle), holo::polar(middle, long * r, angle), width, colour);
        hand(&mut light, turn((h % 12.0 + m / 60.0) / 12.0), 0.52, 3.4 * k, c.ink);
        hand(&mut light, turn((m + s / 60.0) / 60.0), 0.80, 2.2 * k, c.ink);
        if !crate::hud_feel::game_in_front() {
            let angle = turn(s / 60.0);
            light.neon(&[holo::polar(middle, -0.18 * r, angle), holo::polar(middle, 0.90 * r, angle)], false, (1.1 * k).max(hair), c.tone, 0.6);
        }
        light.spark(middle, 4.0 * k, lit(t.hot(), 0.8 * c.seen));
        light.paint(self.p);
        self.p.circle_filled(middle, 2.4 * k, c.ink);
        let date = now.format(if row { "%A, %-d %B" } else { "%a %-d %b" }).to_string();
        let mut y = at.y + 2.0 * r + 7.0 * k;
        for (line, face, size) in [(caption, Type::Label, 7.5 * k.max(1.0)), (if caption.is_empty() { date.as_str() } else { "" }, Type::Body, 13.0 * k)] {
            if !line.is_empty() {
                let line = holo::galley_within(self.p, face, line, size, c.muted, wide);
                let low = line.size().y;
                self.p.galley(pos2(middle.x - line.size().x / 2.0, y), line, c.muted);
                y += low;
            }
        }
        y
    }

    /// The time in figures, the seconds small beside it, the day below.
    fn digits(&self, at: Pos2, wide: f32, tile: &Tile, large: f32, c: &Tones) -> f32 {
        let k = self.k;
        let now = Utc::now().naive_utc() + Span::seconds(tile.clock.unwrap_or(0).into());
        let (time, small) = if tile.twelve { (now.format("%-I:%M"), now.format("%p")) } else { (now.format("%H:%M"), now.format("%S")) };
        let (time, small) = (time.to_string(), small.to_string());
        let size = 50.0 * k * large;
        let little = 17.0 * k * large.min(1.5);
        let full = holo::galley(self.p, Type::Figure, "00:00", size, c.ink).size().x + 8.0 * k + holo::galley(self.p, Type::Figure, if tile.twelve { "PM" } else { "00" }, little, c.ink).size().x;
        let fit = (wide / full).min(1.0);
        let big = holo::text(self.p, pos2(at.x - 1.0, at.y), Align2::LEFT_TOP, Type::Figure, &time, size * fit, c.ink);
        if tile.twelve || !crate::hud_feel::game_in_front() {
            holo::text(self.p, pos2(big.right() + 7.0 * k * fit, big.bottom() - 10.0 * k * fit * large), Align2::LEFT_BOTTOM, Type::Figure, &small, little * fit, c.tone);
        }
        let day = holo::galley_within(self.p, Type::Body, &now.format(if wide > 130.0 * k { "%A, %-d %B" } else { "%a %-d %b" }).to_string(), 13.5 * k, c.muted, wide);
        let low = day.size().y;
        self.p.galley(pos2(at.x, big.bottom() + k), day, c.muted);
        big.bottom() + k + low
    }

    fn rows(&mut self, at: Pos2, wide: f32, rows: &[Row], large: f32, c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let (size, step) = (13.0 * k * large.min(1.6), 19.0 * k * large.min(1.6));
        let (mut y, right) = (at.y, at.x + wide);
        for row in rows {
            let mut left = at.x;
            let place = Rect::from_min_max(pos2(at.x - 4.0 * k, y - 1.0 * k), pos2(right + 4.0 * k, y + step - 2.0 * k));
            let hot = !row.does.is_empty() && self.over.is_some_and(|over| place.contains(over));
            if hot {
                self.p.rect_filled(place, 0.0, a(t.ink(), 0.06));
            }
            if let Some(done) = row.done {
                // A box to tick.
                let side = 10.0 * k * large.min(1.6);
                let tick = Rect::from_min_size(pos2(left + 0.5, y + (step - 3.0 * k - side) / 2.0), Vec2::splat(side));
                holo::outline(self.p, &holo::plate(tick, [0.0; 4]), a(if hot { t.hot() } else { t.ink() }, if done { 0.35 } else { 0.7 } * c.seen));
                if done {
                    let mut light = holo::Light::new(self.p);
                    light.neon(&[tick.lerp_inside(vec2(0.2, 0.5)), tick.lerp_inside(vec2(0.42, 0.75)), tick.lerp_inside(vec2(0.85, 0.2))], false, (1.5 * k).max(holo::px(self.p)), c.tone, 0.5);
                    light.paint(self.p);
                }
                left += side + 8.0 * k;
            }
            if row.lit {
                self.p.rect_filled(Rect::from_min_size(pos2(at.x - 7.0 * k, y + 1.0 * k), vec2(2.0 * k, step - 6.0 * k)), 0.0, c.tone);
            }
            let faded = row.done == Some(true);
            let value = row.until.map_or_else(|| row.right.clone(), |at| left_until(at - Utc::now().timestamp_millis()));
            let ink = if faded { c.muted } else { c.ink };
            let value = holo::galley_within(self.p, Type::Strong, &value, size, ink, wide * 0.62);
            let alone = value.size().x < 1.0;
            let room = right - left - value.size().x - if alone { 0.0 } else { 10.0 * k };
            if alone && row.share.is_none() {
                // (A row with nothing at its right may run over two lines.)
                let used = holo::wrapped(self.p, pos2(left, y), room, Type::Body, &row.left, size, ink, 2);
                y += used.max(step - 3.0 * k) + 3.0 * k;
            } else {
                let name = holo::galley_within(self.p, Type::Body, &row.left, size, if alone || row.lit { ink } else { c.muted }, room);
                self.p.galley(pos2(left, y), name, c.muted);
                self.p.galley(pos2(right - value.size().x, y), value, c.ink);
                y += step;
            }
            if let Some(share) = row.share {
                self.bar(pos2(at.x, y), wide, share, c);
                y += 9.0 * k;
            }
            if !row.does.is_empty() {
                self.hits.push(Hit { at: Rect::from_min_max(place.min, pos2(place.right(), y - 2.0 * k)), does: row.does.clone() });
            }
        }
        y - if rows.is_empty() { 0.0 } else { 3.0 * k }
    }

    fn bar(&self, at: Pos2, wide: f32, share: f32, c: &Tones) {
        let (t, k) = (holo::theme(), self.k);
        let (y, end) = (at.y + 0.5, at.x + wide * share.clamp(0.0, 1.0));
        holo::rule(self.p, pos2(at.x, y), pos2(at.x + wide, y), a(t.ink(), 0.16));
        self.p.rect_filled(Rect::from_min_max(pos2(at.x, y - 1.0 * k), pos2(end, y + 1.0 * k)), 0.0, a(c.tone, 0.85));
        self.p.rect_filled(Rect::from_min_max(pos2((end - 2.0 * k).max(at.x), y - 2.0 * k), pos2(end, y + 2.0 * k)), 0.0, a(mix(c.tone, t.hot(), 0.6), c.seen));
    }

    fn chart(&self, plot: Rect, tile: &Tile, c: &Tones) -> f32 {
        // (One value alone is a level line until the next one comes.)
        let level = [tile.course.first().copied().unwrap_or(0.0); 2];
        let values = if tile.course.len() == 1 { &level[..] } else { &tile.course[..] };
        let (low, high) = values.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let [low, high] = match tile.within {
            // (A load that stays low is still seen to move.)
            Some([from, to]) if values.len() > 1 => [from, to.min(high.max(from + (to - from) * 0.25) * 1.15)],
            Some(all) => all,
            None if values.is_empty() => [0.0, 1.0],
            None => { let air = ((high - low) * 0.12).max(high.abs() * 0.002).max(1e-3); [low - air, high + air] }
        };
        crate::holo_kit::area(self.p, plot, values, low, high, c.tone, c.seen);
        self.under(plot, &tile.under, true)
    }

    fn columns(&self, plot: Rect, bars: &[(f32, String)], within: Option<[f32; 2]>, c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let (least, most) = bars.iter().fold((f32::MAX, 0.0f32), |(l, h), (v, _)| (l.min(*v), h.max(*v)));
        // (What never comes near nothing, a price, is measured from below its lowest: else all would stand equally high.)
        let [base, top] = match within {
            Some(all) => all,
            None if least < 0.0 || least > most * 0.6 => [least - (most - least).max(1e-3) * 0.3, most],
            None => [0.0, most],
        };
        holo::rule(self.p, plot.left_bottom(), plot.right_bottom(), a(t.ink(), 0.26));
        holo::rule(self.p, plot.left_top(), plot.right_top(), a(t.ink(), 0.07));
        let slot = plot.width() / bars.len().max(1) as f32;
        let width = (slot * 0.66).min(30.0 * k);
        let (mut mesh, mut light) = (egui::Mesh::default(), holo::Light::new(self.p));
        for (n, (value, _)) in bars.iter().enumerate() {
            let x = plot.left() + slot * (n as f32 + 0.5);
            let y = plot.bottom() - plot.height() * ((value - base) / (top - base).max(1e-3)).clamp(0.0, 1.0);
            let r = Rect::from_min_max(pos2(x - width / 2.0, y), pos2(x + width / 2.0, plot.bottom()));
            if r.height() < 0.5 {
                continue;
            }
            // (Thick and faint beside thin and bright, as everywhere.)
            let from = mesh.vertices.len() as u32;
            for (at, strength) in [(r.left_top(), 0.20), (r.right_top(), 0.20), (r.left_bottom(), 0.03), (r.right_bottom(), 0.03)] {
                mesh.colored_vertex(at, lit(c.tone, strength));
            }
            mesh.add_triangle(from, from + 1, from + 2);
            mesh.add_triangle(from + 1, from + 3, from + 2);
            light.neon(&[r.left_top(), r.right_top()], false, (1.4 * k).max(holo::px(self.p)), mix(c.tone, t.hot(), 0.4), 0.7);
        }
        self.p.add(egui::Shape::mesh(mesh));
        light.paint(self.p);
        self.under(plot, &bars.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>(), false)
    }

    /// The words along a plot's foot: under the middle of each column, or along a line from its start. As many as have room,
    /// none beyond the plot.
    fn under(&self, plot: Rect, words: &[String], line: bool) -> f32 {
        if words.iter().all(String::is_empty) {
            return plot.bottom() + 2.0 * self.k;
        }
        let (k, t) = (self.k, holo::theme());
        let size = 9.5 * k.max(0.9);
        let slot = plot.width() / words.len() as f32;
        let mut free = plot.left();
        for (n, word) in words.iter().enumerate().filter(|(_, word)| !word.is_empty()) {
            let word = holo::galley(self.p, Type::Mono, word, size, t.muted());
            let wide = word.size().x;
            let x = (if line { plot.left() + slot * n as f32 } else { plot.left() + slot * (n as f32 + 0.5) - wide / 2.0 }).min(plot.right() - wide).max(plot.left());
            if x >= free {
                self.p.galley(pos2(x, plot.bottom() + 4.0 * k), word, t.muted());
                free = x + wide + 5.0 * k;
            }
        }
        plot.bottom() + 4.0 * k + size * 1.2
    }

    /// What has a drawing of its own: its picture, its sign, its figure, its line, its rows, its keys.
    fn own(&mut self, at: Pos2, wide: f32, tile: &Tile, large: f32, row: bool, c: &Tones) -> f32 {
        let k = self.k;
        let (mut at, mut wide, mut foot) = (at, wide, at.y);
        let mut y = at.y;
        // (In a wide one its rows stand beside the rest.)
        let apart = (wide > 290.0 * k && tile.picture.is_empty() && !tile.big.is_empty() && tile.rows.len() > 1).then(|| (pos2(at.x + wide * 0.52, at.y + 3.0 * k), wide * 0.48));
        if apart.is_some() {
            wide *= 0.46;
        }
        if !tile.scene.is_empty() {
            let r = Rect::from_min_size(pos2(at.x, y), vec2(wide, wide * 0.62 * large.min(1.5)));
            crate::widget_scene::paint(&self.p.with_clip_rect(r.intersect(self.p.clip_rect())), r, &tile.scene, c.tone);
            y = r.bottom() + 2.0 * k;
        }
        if let Some((texture, size)) = picture(self.p.ctx(), &tile.picture) {
            // (A film's wide picture keeps its shape, as far as it is no strip.)
            // (Where there is room for both, the words stand beside it.)
            let beside = wide > 290.0 * k && !(tile.line.is_empty() && tile.rows.is_empty());
            let across = if beside { (140.0 * k * large.min(1.6)).min(wide * 0.5) } else { wide };
            let r = Rect::from_min_size(pos2(at.x, y), vec2(across, across / (size.x / size.y.max(1.0)).clamp(1.0, 1.8)));
            let (uv, corners) = (crate::hud_board::cover_uv([size.x as usize, size.y as usize], r), holo::plate(r, [0.0, 0.0, 14.0 * k, 0.0]));
            let mut mesh = egui::Mesh::with_texture(texture);
            mesh.vertices = corners.iter().map(|at| egui::epaint::Vertex { pos: *at, uv: uv.lerp_inside((*at - r.min) / r.size()), color: a(Color32::WHITE, c.seen) }).collect();
            (2..corners.len() as u32).for_each(|n| mesh.add_triangle(0, n - 1, n));
            self.p.add(mesh);
            holo::outline(self.p, &corners, a(holo::theme().ink(), 0.22 * c.seen));
            y = r.bottom() + if tile.line.is_empty() && tile.credit.is_empty() { 0.0 } else { 9.0 * k };
            if !tile.credit.is_empty() {
                let credit = holo::galley_within(self.p, Type::Body, &tile.credit, 10.5 * k, c.muted, across);
                let low = credit.size().y;
                self.p.galley(pos2(at.x, y - 4.0 * k), credit, c.muted);
                y += low - 4.0 * k;
            }
            if beside {
                (foot, y) = (y - 9.0 * k, at.y);
                at.x += across + 15.0 * k;
                wide -= across + 15.0 * k;
            }
        }
        if let Some((today, marked)) = &tile.month {
            y = self.month(pos2(at.x, y), wide, *today, marked, c);
        }
        if let Some([up, down]) = tile.sun {
            y = self.sun(pos2(at.x, y), wide, up, down, c);
        }
        if tile.sound {
            y = self.sound(pos2(at.x, y), wide, large, c);
        }
        let mut x = at.x;
        let high = 42.0 * k * large;
        if let Some(age) = tile.moon {
            let r = 19.0 * k * large;
            self.moon(pos2(x + r + k, y + high / 2.0), r, age, c);
            x += 2.0 * r + 13.0 * k;
        }
        if !tile.icon.is_empty() {
            let side = 40.0 * k * large;
            let mut light = holo::Light::new(self.p);
            for line in &tile.icon {
                let points: Vec<Pos2> = line.iter().map(|[px, py]| pos2(x + px / 24.0 * side, y + (high - side) / 2.0 + py / 24.0 * side)).collect();
                light.neon(&points, false, (1.35 * k).max(holo::px(self.p)), c.tone, 0.45);
            }
            light.paint(self.p);
            x += side + 11.0 * k;
        }
        // (A counter's keys stand beside its figure.)
        let beside = !tile.big.is_empty() && !tile.keys.is_empty() && tile.keys.iter().all(|key| SIGNS.contains(&key.face.as_str()));
        let keys_wide = if beside { 38.0 * k * tile.keys.len() as f32 } else { 0.0 };
        if !tile.big.is_empty() {
            let word = tile.moon.is_some() || tile.big.chars().filter(|c| c.is_alphabetic()).count() > 6;
            let size = if word { 21.0 } else if row { 40.0 } else { 30.0 } * k * large;
            let down = (high - size * 1.05) / 2.0;
            let bottom = self.figure(pos2(x, y + down), at.x + wide - x - keys_wide, &tile.big, &tile.after, size, c);
            if beside {
                self.keys(pos2(at.x + wide - keys_wide, y + (high - 28.0 * k) / 2.0), keys_wide, tile, c);
            }
            y = bottom.max(y + high) + 2.0 * k;
        } else if x > at.x {
            y += high + 2.0 * k;
        }
        if !tile.line.is_empty() {
            let (face, size, colour) = if tile.large { (Type::Head, 18.0, c.ink) } else if tile.big.is_empty() && tile.sun.is_none() { (Type::Strong, 15.0, c.ink) } else { (Type::Body, 13.0, c.muted) };
            y += holo::wrapped(self.p, pos2(at.x, y), wide, face, &tile.line, size * k * large, colour, 5) + 2.0 * k;
        }
        if let Some(share) = tile.share {
            self.bar(pos2(at.x, y + 2.0 * k), wide, share, c);
            y += 8.0 * k;
        }
        if let Some((at, wide)) = apart {
            foot = self.rows(at, wide, &tile.rows, 1.0, c);
        } else if !tile.rows.is_empty() {
            if !(tile.big.is_empty() && tile.line.is_empty()) {
                y += 5.0 * k;
            }
            y = self.rows(pos2(at.x, y), wide, &tile.rows, 1.0, c);
        }
        if !tile.keys.is_empty() && !beside {
            y = self.keys(pos2(at.x, y + if y > at.y { 6.0 * k } else { 0.0 }), wide, tile, c);
        }
        y.max(foot)
    }

    /// Keys, as many beside each other as fit: signs for the music and a counter, else words.
    fn keys(&mut self, at: Pos2, wide: f32, tile: &Tile, c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let signs = tile.keys.iter().all(|key| SIGNS.contains(&key.face.as_str()));
        // (Many short ones are a pad, in rows of four.)
        let pad = tile.keys.len() > 6 && tile.keys.iter().all(|key| key.face.chars().count() < 4);
        let high = 28.0 * k;
        let gap = if pad { 5.0 } else { 7.0 } * k;
        let beside = if pad { 4 } else { tile.keys.len() };
        let even = (wide - gap * (beside - 1) as f32) / beside as f32;
        let (mut x, mut y) = (at.x, at.y);
        for key in &tile.keys {
            let word = if pad { holo::galley(self.p, Type::Figure, &key.face, 15.0 * k, c.ink) } else { holo::galley_within(self.p, Type::Label, &key.face, 8.0 * k.max(1.0), c.ink, wide - 20.0 * k) };
            let w = if signs || pad { even } else { (word.size().x + 22.0 * k).min(wide) };
            if x > at.x && x + w > at.x + wide + 0.5 {
                (x, y) = (at.x, y + high + gap);
            }
            let r = Rect::from_min_size(pos2(x, y), vec2(w, high));
            let hot = self.over.is_some_and(|over| r.contains(over));
            let shape = holo::plate(r, [0.0, 0.0, 7.0 * k, 0.0]);
            holo::fill(self.p, &shape, a(if hot { c.tone } else { t.ink() }, if hot { 0.16 } else { 0.04 }));
            holo::outline(self.p, &shape, a(if hot { t.hot() } else { t.ink() }, if hot { 0.9 } else { 0.30 } * c.seen));
            let ink = if hot { t.hot() } else { c.ink };
            if signs {
                self.sign(r.center(), &key.face, ink);
            } else {
                self.p.galley(r.center() - word.size() / 2.0, word, ink);
            }
            self.hits.push(Hit { at: r, does: key.does.clone() });
            x += w + gap;
        }
        y + high
    }

    fn sign(&self, m: Pos2, face: &str, ink: Color32) {
        let s = 5.5 * self.k;
        let at = |points: &[[f32; 2]]| points.iter().map(|[x, y]| m + vec2(*x, *y) * s).collect::<Vec<_>>();
        let block = |x: f32| holo::fill(self.p, &at(&[[x - 0.22, -1.0], [x + 0.22, -1.0], [x + 0.22, 1.0], [x - 0.22, 1.0]]), ink);
        let arrow = |way: f32, by: f32| holo::fill(self.p, &at(&[[by - 0.75 * way, -1.0], [by + 0.85 * way, 0.0], [by - 0.75 * way, 1.0]]), ink);
        let line = |points: &[[f32; 2]]| holo::path(self.p, &at(points), ink);
        match face {
            "play" => arrow(1.0, 0.0),
            "pause" => { block(-0.5); block(0.5); }
            "next" => { arrow(1.0, -0.25); block(0.95); }
            "previous" => { arrow(-1.0, 0.25); block(-0.95); }
            "more" => { line(&[[-0.9, 0.0], [0.9, 0.0]]); line(&[[0.0, -0.9], [0.0, 0.9]]); }
            _ => line(&[[-0.9, 0.0], [0.9, 0.0]]),
        }
    }

    /// The month as a calendar has it, today lit, a mark under every day with something on it.
    fn month(&self, at: Pos2, wide: f32, today: NaiveDate, marked: &[u32], c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let first = today.with_day(1).unwrap_or(today);
        let days = (first + chrono::Months::new(1) - first).num_days() as u32;
        let before = first.weekday().num_days_from_monday();
        let (slot, high) = (wide / 7.0, 18.5 * k);
        let place = |n: u32| pos2(at.x + slot * ((n % 7) as f32 + 0.5), at.y + 15.0 * k + high * ((n / 7) as f32 + 0.5));
        for (n, name) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            holo::text(self.p, pos2(at.x + slot * (n as f32 + 0.5), at.y + 5.0 * k), Align2::CENTER_CENTER, Type::Label, name, 7.0 * k.max(1.0), a(c.muted, if n > 4 { 0.6 } else { 1.0 }));
        }
        for day in 1..=days {
            let m = place(before + day - 1);
            let now = day == today.day();
            if now {
                self.p.rect_filled(Rect::from_center_size(m, vec2((slot - 4.0 * k).min(26.0 * k), high - 2.0 * k)), 0.0, c.tone);
            }
            let ink = if now { Color32::BLACK } else if day < today.day() { a(t.muted(), 0.75 * c.seen) } else { c.ink };
            holo::text(self.p, m, Align2::CENTER_CENTER, if now { Type::Strong } else { Type::Body }, &day.to_string(), 12.0 * k, ink);
            if marked.contains(&day) && !now {
                self.p.circle_filled(m + vec2(0.0, 8.0 * k), 1.2 * k, c.tone);
            }
        }
        at.y + 15.0 * k + high * ((before + days - 1) / 7 + 1) as f32
    }

    /// The way of the sun over today, and where on it it stands. `up`, `down`: as shares of the day.
    fn sun(&self, at: Pos2, wide: f32, up: f32, down: f32, c: &Tones) -> f32 {
        let (t, k) = (holo::theme(), self.k);
        let now = Local::now().num_seconds_from_midnight() as f32 / 86_400.0;
        let (inner, high) = (wide - 16.0 * k, 44.0 * k);
        let base = at.y + high + 8.0 * k;
        let place = |share: f32| pos2(at.x + 8.0 * k + inner * share, base - high * (share * PI).sin());
        let gone = ((now - up) / (down - up).max(0.01)).clamp(0.0, 1.0);
        let way = |from: f32, to: f32| (0..=40).map(|n| place(from + (to - from) * n as f32 / 40.0)).collect::<Vec<_>>();
        holo::rule(self.p, pos2(at.x, base), pos2(at.x + wide, base), a(t.ink(), 0.26));
        holo::path(self.p, &way(0.0, 1.0), a(t.ink(), 0.22 * c.seen));
        let mut light = holo::Light::new(self.p);
        if gone > 0.0 && gone < 1.0 {
            light.neon(&way(0.0, gone), false, (1.5 * k).max(holo::px(self.p)), c.tone, 0.8);
            light.spark(place(gone), 10.0 * k, lit(t.hot(), c.seen));
        }
        light.paint(self.p);
        if gone > 0.0 && gone < 1.0 {
            self.p.circle_filled(place(gone), 3.4 * k, a(t.hot(), c.seen));
        }
        let time = |share: f32| { let minutes = (share * 1440.0).round() as u32; format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60) };
        for (x, anchor, share) in [(at.x, Align2::LEFT_TOP, up), (at.x + wide, Align2::RIGHT_TOP, down)] {
            holo::text(self.p, pos2(x, base + 5.0 * k), anchor, Type::Figure, &time(share), 15.0 * k, c.ink);
        }
        base + 26.0 * k
    }

    /// The moon as it stands in the sky, `age` days after the new one.
    fn moon(&self, m: Pos2, r: f32, age: f64, c: &Tones) {
        let t = holo::theme();
        let turn = (age / 29.530_588).rem_euclid(1.0) as f32;
        // (Growing it is lit from the right, waning from the left.)
        let (side, share) = if turn < 0.5 { (1.0, turn) } else { (-1.0, 1.0 - turn) };
        let edge = (share * TAU).cos();
        let steps = 28;
        let limb = |out: f32| (0..=steps).map(|n| { let up = PI * (n as f32 / steps as f32 - 0.5); m + vec2(side * out * r * up.cos(), r * up.sin()) }).collect::<Vec<_>>();
        let mut light = holo::Light::new(self.p);
        light.band(m, 0.0, r, 0.0, TAU, a(t.ink(), 0.07 * c.seen));
        light.sheet(&limb(edge), &limb(1.0), &[lit(t.hot(), 0.62 * c.seen)], &[lit(t.hot(), 0.95 * c.seen)]);
        light.ring(m, r, holo::px(self.p), a(t.ink(), 0.35 * c.seen));
        light.paint(self.p);
    }

    /// The sound that plays, as columns of light.
    fn sound(&self, at: Pos2, wide: f32, large: f32, c: &Tones) -> f32 {
        let k = self.k;
        let plot = Rect::from_min_size(at, vec2(wide, 54.0 * k * large));
        let levels = crate::widget_scene::spectrum(28);
        let bars: Vec<(f32, String)> = levels.into_iter().map(|v| (v * 100.0, String::new())).collect();
        self.columns(plot, &bars, Some([0.0, 100.0]), c)
    }
}

/// A picture as a texture of this context, and how large it is.
fn picture(ctx: &egui::Context, of: &str) -> Option<(egui::TextureId, Vec2)> {
    type Kept = HashMap<String, (egui::TextureHandle, usize, f64)>;
    if of.is_empty() {
        return None;
    }
    let image = crate::tiles::cover(of).or_else(|| widget_data::picture(of))?;
    let (id, now, which) = (egui::Id::new("widget_pictures"), ctx.input(|i| i.time), Arc::as_ptr(&image) as usize);
    let mut kept: Kept = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let handle = match kept.get(of).filter(|(_, was, _)| *was == which) {
        Some((handle, ..)) => handle.clone(),
        None => ctx.load_texture("widget_picture", egui::ImageData::Color(image), egui::TextureOptions::LINEAR),
    };
    kept.insert(of.to_string(), (handle.clone(), which, now));
    // (One that stood nowhere for a minute is let go.)
    kept.retain(|_, (.., seen)| now - *seen < 60.0);
    ctx.data_mut(|d| d.insert_temp(id, kept));
    Some((handle.id(), handle.size_vec2()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tiles::{self, Key};
    use crate::visual_ui_verifier as visual;
    use crate::widget_design::{part, Op};

    fn row(left: &str, right: &str, share: Option<f32>) -> Row {
        Row { left: left.into(), right: right.into(), share, ..Row::default() }
    }

    /// What a source might say, made up.
    pub(crate) fn made_up(of: &str) -> Option<Tile> {
        let wave = |low: f32, high: f32| (0..40).map(|n| low + (high - low) * (0.5 + 0.35 * (n as f32 * 0.31).sin() + 0.15 * (n as f32 * 1.7).cos())).collect::<Vec<f32>>();
        let share = |label: &str, share: f32, line: &str| Tile { label: label.into(), big: format!("{:.0} %", share * 100.0), line: line.into(), share: Some(share), value: Some(share * 100.0), within: Some([0.0, 100.0]), course: wave(20.0, 80.0), under: vec!["5 min ago".into(), "now".into()], ..Tile::default() };
        let key = |face: &str| Key { face: face.into(), does: format!("x:{face}") };
        let now = Utc::now().timestamp_millis();
        Some(match of.split(':').next()? {
            "cpu" => share("Processor", 0.42, ""),
            "gpu" => share("Graphics card", 0.91, ""),
            "ram" => share("Memory", 0.45, "14.1 of 31 GB"),
            "print" => share("3D print", 0.63, "Phone holder · 1 h 12 left"),
            "year" => share("Year", 0.997, "day 364 of 365"),
            "cputemp" => Tile { label: "Processor temperature".into(), big: "61°".into(), value: Some(61.0), within: Some([25.0, 95.0]), course: wave(50.0, 66.0), ..Tile::default() },
            "temperature" => Tile { label: "Temperature".into(), big: "5°".into(), after: "2° to 8°".into(), value: Some(5.0), course: wave(2.0, 8.0), under: vec!["00".into(), "06".into(), "12".into(), "18".into(), "24".into()], ..Tile::default() },
            "rain" => Tile { label: "Rain".into(), big: "60 %".into(), after: "at 15:00".into(), value: Some(60.0), within: Some([0.0, 100.0]), course: (0..12).map(|n| [0.0, 5.0, 10.0, 40.0, 60.0, 55.0, 35.0, 20.0, 10.0, 0.0, 0.0, 5.0][n]).collect(), under: vec!["12".into(), "18".into(), "00".into()], ..Tile::default() },
            "cores" => Tile { label: "Processor cores".into(), big: "38 %".into(), course: (0..16).map(|n| 20.0 + (n * 37 % 70) as f32).collect(), within: Some([0.0, 100.0]), ..Tile::default() },
            "price" => Tile { label: "Bitcoin".into(), big: "82,300.50 €".into(), after: "+1.2 %".into(), value: Some(82_300.5), course: wave(80_100.0, 82_900.0), ..Tile::default() },
            "humidity" => share("Humidity", 0.81, ""),
            "wind" => Tile { label: "Wind".into(), big: "23".into(), after: "km/h".into(), line: "gusts of 41".into(), value: Some(23.0), within: Some([0.0, 100.0]), ..Tile::default() },
            "net" => Tile { label: "Network".into(), big: "12.4".into(), after: "MB/s".into(), line: "up 0.8 MB/s".into(), value: Some(12.4), course: wave(0.2, 14.0), ..Tile::default() },
            "weather" => tiles::tests::rain(),
            "clock" => Tile { clock: Some(3600), ..Tile::default() },
            "world" => Tile { label: "Tokyo".into(), clock: Some(9 * 3600), ..Tile::default() },
            "date" => Tile { big: "31".into(), after: "December".into(), line: "Thursday · week 53".into(), ..Tile::default() },
            "month" => Tile { label: "December 2026".into(), month: Some((NaiveDate::from_ymd_opt(2026, 12, 1)?, vec![4, 12, 24, 31])), ..Tile::default() },
            "sun" => Tile { label: "Sun".into(), sun: Some([0.05, 0.95]), line: "8 h 6 min of daylight".into(), ..Tile::default() },
            "moon" => Tile { label: "Moon".into(), moon: Some(10.4), big: "Waxing gibbous".into(), line: "84 % lit · full in 3 days".into(), ..Tile::default() },
            "day" => Tile { label: "Next".into(), rows: vec![row("11:00", "Call with Max", None), row("14:30", "Dentist", None), row("Thu 08:00", "Physics · 204", None)], ..Tile::default() },
            "lesson" => Tile { label: "Next lesson".into(), big: "Physics".into(), after: "room 204".into(), until: Some(now + 3 * 3_600_000), ..Tile::default() },
            "until" => Tile { label: "Until new year".into(), until: Some(now + 5 * 3_600_000 + 61_000), line: "1 January 2027".into(), ..Tile::default() },
            "pc" => Tile { label: "This PC".into(), rows: vec![row("Processor", "12 %", Some(0.12)), row("Graphics card", "64 % · 58°", Some(0.64)), row("Memory", "14 of 31 GB", Some(0.45))], ..Tile::default() },
            "disk" => Tile { label: "Disks".into(), rows: vec![row("System", "210 GB free", Some(0.55)), row("Data", "1204 GB free", Some(0.31))], ..Tile::default() },
            "todo" => Tile { label: "To do".into(), rows: [("Buy milk", true), ("Learn for the physics exam on Friday and pack the bag", false), ("Call grandma", false)].map(|(left, done)| Row { done: Some(done), does: format!("tick:x:{left}"), ..row(left, "", None) }).to_vec(), ..Tile::default() },
            "call" => Tile { label: "In the call".into(), rows: [("Max", true), ("Erika", false), ("Somebody with a very long name indeed", false)].map(|(left, lit)| Row { lit, ..row(left, "", None) }).to_vec(), ..Tile::default() },
            "news" => Tile { label: "News".into(), rows: vec![row("The first headline of the day, which is rather long and needs two lines", "", None), row("A second one", "", None)], ..Tile::default() },
            "notes" => Tile { label: "Notes".into(), line: "Bring the blue folder on Monday, and ask about the trip.".into(), ..Tile::default() },
            "text" => Tile { line: "Do not disturb".into(), large: true, ..Tile::default() },
            "music" => Tile { label: "Now playing".into(), picture: tiles::tests::a_cover([300, 300]), line: "A song with a rather long name that needs two lines".into(), rows: vec![row("The band", "", None)], ..Tile::default() },
            "player" => Tile { line: "A song".into(), keys: ["previous", "pause", "next"].map(key).to_vec(), ..Tile::default() },
            "lyrics" => Tile { label: "Lyrics".into(), line: "The line that is sung just now".into(), rows: vec![row("and the one that comes after it", "", None)], ..Tile::default() },
            "sound" => Tile { sound: true, ..Tile::default() },
            "stopwatch" => Tile { label: "Stopwatch".into(), since: Some(now - 83_000), keys: ["stop", "reset"].map(key).to_vec(), ..Tile::default() },
            "dice" => Tile { icon: widget_data::die(5), big: "5".into(), keys: vec![key("roll")], ..Tile::default() },
            "calculator" => Tile { big: "12×(3+4)".into(), keys: ["C", "(", ")", "÷", "7", "8", "9", "×", "4", "5", "6", "-", "1", "2", "3", "+", "0", ".", "DEL", "="].map(key).to_vec(), ..Tile::default() },
            "counter" => Tile { label: "Water".into(), big: "3".into(), after: "of 8".into(), share: Some(0.375), value: Some(3.0), keys: ["less", "more"].map(key).to_vec(), ..Tile::default() },
            "keys" => Tile { keys: ["mute my microphone", "lights off", "next song"].map(key).to_vec(), ..Tile::default() },
            of => Tile { scene: of.into(), ..Tile::default() },
        })
    }

    fn shown(design: &Design) -> Shown {
        Shown::of(design, made_up).unwrap()
    }

    /// All of them on one sheet: each whole in its frame, no word cut or over another, and every key can be pressed.
    fn sheet(name: &str, size: Vec2, designs: &[(Design, f32)]) {
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = visual::Stage::new(size);
        let mut faults = Vec::new();
        let frame = stage.frames(3, &mut |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(ctx.screen_rect(), 0.0, Color32::BLACK);
            faults.clear();
            let (mut x, mut y, mut widest) = (20.0, 20.0, 0.0f32);
            for (design, k) in designs {
                let shown = shown(design);
                let of = vec2(shown.width(*k), height(ctx, &shown, *k));
                if y + of.y > size.y - 14.0 {
                    (x, y, widest) = (x + widest + 22.0, 20.0, 0.0);
                }
                let at = Rect::from_min_size(pos2(x, y), of);
                crate::holo_frame::card(&p, at, 0.0, 1.0);
                let (high, hits) = paint(&p.with_clip_rect(at), at.min, &shown, *k, None);
                let what = || design.parts().map(|part| part.of.as_str()).collect::<Vec<_>>().join(", ");
                if (high - of.y).abs() > 1.5 || !hits.iter().all(|hit| at.contains_rect(hit.at)) {
                    faults.push(format!("{}: {high} of {} high, or a key beside it", what(), of.y));
                }
                let keys: usize = design.parts().filter_map(|part| made_up(&part.of)).map(|tile| tile.keys.len() + tile.rows.iter().filter(|r| !r.does.is_empty()).count()).sum();
                if hits.len() != keys {
                    faults.push(format!("{}: {} of {keys} keys", what(), hits.len()));
                }
                if at.right() > size.x {
                    faults.push(format!("{} stands beyond the sheet", what()));
                }
                (y, widest) = (y + of.y + 20.0, widest.max(of.x));
            }
        });
        stage.raster(&frame).save(name);
        faults.extend(visual::clipped_text(&frame));
        faults.extend(visual::text_over_text(&frame));
        assert!(faults.is_empty(), "{name}:\n{}", faults.join("\n"));
    }

    fn one(of: &str, form: Form) -> (Design, f32) {
        (Design::of(vec![part(of, form)]), 1.0)
    }

    #[test]
    fn every_source_stands_whole_in_its_frame() {
        let all = ["clock", "world:Tokyo", "date", "month", "weather", "sun", "moon", "until:new year", "lesson", "day", "todo", "call", "news", "notes", "text:x", "music", "player", "lyrics", "sound", "pc", "disk", "cpu", "ram", "print", "year", "cputemp", "temperature", "rain", "cores", "price:bitcoin", "wind", "net", "stopwatch", "dice", "counter:water", "keys:x"];
        let mut designs: Vec<_> = all.map(|of| one(of, Form::Best)).to_vec();
        designs.push(one("calculator", Form::Best));
        sheet("widgets", vec2(1640.0, 1060.0), &designs);
    }

    /// Small type does not shrink with the rest: in the studio's preview a high widget still stands whole in its card.
    #[test]
    fn it_fits_the_room_it_is_given() {
        let _look = crate::holo_theme::look_for_pictures();
        let of = |parts: &[(&str, Form)]| Design::of(parts.iter().map(|(of, form)| part(of, *form)).collect()).laid();
        let designs = [of(&[("cpu", Form::Ring), ("gpu", Form::Ring), ("ram", Form::Ring), ("cputemp", Form::Chart), ("weather", Form::Best)]), one("music", Form::Best).0, one("clock", Form::Best).0, one("calculator", Form::Best).0];
        let mut faults = Vec::new();
        visual::Stage::new(vec2(900.0, 600.0)).frames(2, &mut |ctx| {
            faults.clear();
            for shown in designs.iter().map(shown) {
                for room in [vec2(340.0, 250.0), vec2(300.0, 190.0), vec2(860.0, 560.0)] {
                    let (k, size) = fitted(ctx, &shown, room);
                    if size.x > room.x || size.y > room.y || !(0.1..=1.5).contains(&k) {
                        faults.push(format!("{size:?} at {k} in {room:?}"));
                    }
                }
            }
        });
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn every_form_stands_whole_in_its_frame() {
        let mut designs = Vec::new();
        for of in ["cpu", "cputemp", "temperature", "rain", "price:bitcoin", "pc", "clock", "until:new year", "day", "weather"] {
            for form in [Form::Figure, Form::Text, Form::List, Form::Bar, Form::Ring, Form::Columns, Form::Chart, Form::Clock, Form::Dial, Form::Countdown] {
                if widget_data::kind(of).takes(form) {
                    designs.push(one(of, form));
                }
            }
        }
        designs.extend([one("clock", Form::Dial).0, one("cpu", Form::Ring).0].map(|design| (design, 1.9)));
        designs.push((one("weather", Form::Best).0, 0.7));
        sheet("widgets_forms", vec2(1900.0, 1060.0), &designs);
    }

    #[test]
    fn a_widget_of_many_things_stands_whole_in_its_frame() {
        let of = |parts: &[(&str, Form)]| Design::of(parts.iter().map(|(of, form)| part(of, *form)).collect()).laid();
        let machine = of(&[("cpu", Form::Ring), ("gpu", Form::Ring), ("ram", Form::Ring), ("cputemp", Form::Chart), ("disk", Form::Best)]);
        let mut named = machine.clone();
        named.title = Some("Machine room".into());
        named.look = "hot_rod".into();
        let label = |title: &str| Shown::of(&Design { title: Some(title.into()), ..of(&[("weather", Form::Best)]) }, made_up).unwrap().rows[0][0].1.label.clone();
        assert_eq!((label("weather"), label("Outside")), (String::new(), "Weather".to_string()), "no name stands there twice");
        let morning = of(&[("clock", Form::Best), ("weather", Form::Best), ("lesson", Form::Best), ("day", Form::Best)]);
        let much = of(&[("clock", Form::Dial), ("weather", Form::Best), ("pc", Form::Ring), ("music", Form::Best), ("news", Form::Best), ("temperature", Form::Chart), ("price:bitcoin", Form::Best), ("humidity", Form::Best), ("wind", Form::Best)]);
        let warned = of(&[("cpu", Form::Best), ("gpu", Form::Best), ("ram", Form::Bar)]).with(&Op::Warn { of: "gpu".into(), at: 80.0, under: false }).unwrap();
        let bare = Design { bare: true, ..of(&[("until:new year", Form::Best), ("fireworks", Form::Best)]) };
        let mut all = vec![(machine, 1.0), (named, 1.0), (morning.clone(), 1.0), (much, 1.0), (warned, 1.0), (bare, 1.0)];
        all.extend(["music", "weather", "pc", "calculator"].map(|one| (Design { wide: 1.6, ..of(&[(one, Form::Best)]) }, 0.9)));
        all.extend(morning.variants().into_iter().skip(1).map(|design| (design, 0.8)));
        sheet("widgets_sets", vec2(2020.0, 1060.0), &all);
    }

    /// What is high goes where there is the most room, and two that stand beside each other still do.
    #[test]
    fn high_parts_share_the_columns_out() {
        let row = |parts: [&str; 2]| parts.map(|of| (part(of, Form::Best), made_up(of).unwrap())).to_vec();
        assert_eq!(places(&row(["cputemp", "music"]), &[95.0, 190.0]), [1, 0]);
        assert_eq!(places(&row(["pc", "music"]), &[160.0, 190.0]), [1, 0]);
        assert_eq!(places(&row(["cpu", "gpu"]), &[95.0, 100.0]), [0, 1]);
        assert_eq!(places(&row(["news", "music"]), &[0.0, 0.0]), [0, 1]);
    }

    #[test]
    fn what_moves_by_itself_is_drawn() {
        let designs: Vec<_> = crate::widget_scene::ALL.map(|of| one(of, Form::Best)).to_vec();
        sheet("widgets_scenes", vec2(1080.0, 760.0), &designs);
    }

    #[test]
    fn time_left_is_said_short() {
        assert_eq!([245_000, 3_750_400, -5].map(left_until), ["4:05", "1:02:30", "0:00"]);
        assert_eq!(counted(3 * 86_400_000 + 4 * 3_600_000), ("3".into(), "days 4 h".into()));
        assert_eq!(counted(86_400_000 + 1000), ("24:00:01".into(), String::new()));
    }

    /// A clock is drawn each second, a figure only when it is another one, a drawing thirty times a second.
    #[test]
    fn it_moves_only_where_something_moves() {
        let beats = |of: &str| shown(&Design::of(vec![part(of, Form::Best)])).beats();
        assert_eq!((beats("clock"), beats("ram"), beats("stars"), beats("solar"), beats("stopwatch"), beats("until:x")), (Some(1000), None, Some(33), Some(60_000), Some(1000), Some(1000)));
        assert!(Shown::of(&Design::of(vec![part("cpu", Form::Best)]), |_| None).is_none());
        // (What only its graph would show is no reason to draw a ring again.)
        let ring = |course: Vec<f32>| Shown::of(&Design::of(vec![part("cpu", Form::Ring)]), |_| Some(Tile { course: course.clone(), ..made_up("cpu").unwrap() }));
        assert_eq!(ring(vec![1.0, 2.0]), ring(vec![1.0, 9.0]));
    }
}
