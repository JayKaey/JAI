//! `WIDGET STUDIO`: Sir's widgets built and changed by hand ("open the widget studio"). At the left those he has and
//! everything one can show, in the middle the one in work as it stands, at the right its parts and its look. Every change is
//! made on the widget itself at once (`tiles`, `widget_design`), so a word of his and a key here do the same.

use super::{far, strip_ink, strip_muted};
use crate::holo::{self, Face};
use crate::holo_ui::{self, Picker, Slider};
use crate::tiles::{self, Widget};
use crate::widget_data::{self, SOURCES};
use crate::widget_design::{self, Design, Form, Part};
use crate::widget_face;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub(super) const ID: &str = "widget_studio";

/// What he is typing, and which part is open.
#[derive(Clone, Default)]
struct Typed {
    title: String,
    wish: String,
    part: (usize, usize),
}

fn typed<T>(ui: &Ui, with: impl FnOnce(&mut Typed) -> T) -> T {
    ui.data_mut(|d| with(d.get_temp_mut_or_default(egui::Id::new("widget_studio_typed"))))
}

fn words(ui: &mut Ui, text: &str, ink: Color32) {
    ui.label(RichText::new(text).font(holo::font(Face::Body, 13.0)).color(ink));
}

/// Changes how the widget in work is made.
fn make(w: &Widget, design: Design) {
    tiles::designed(&w.name, design);
}

/// Those he has: in a column, or as keys in a row where it is narrow. The last key begins a new one.
fn which(ui: &mut Ui, all: &[Widget], of: &str, narrow: bool) {
    let mut to = None;
    if narrow {
        ui.horizontal_wrapped(|ui| {
            for w in all {
                if holo_ui::key_on(ui, tiles::called(w).to_uppercase(), w.name == of).clicked() {
                    to = Some(w.name.clone());
                }
            }
            if holo_ui::key_on(ui, "NEW ONE", of.is_empty()).clicked() {
                to = Some(String::new());
            }
        });
    } else {
        for w in all {
            if holo_ui::item(ui, tiles::called(w), w.name == of).clicked() {
                to = Some(w.name.clone());
            }
        }
        if holo_ui::item(ui, "A new one", of.is_empty()).clicked() {
            to = Some(String::new());
        }
    }
    if let Some(name) = to {
        tiles::work_on(|s| (s.of, s.said) = (name, String::new()));
        typed(ui, |t| t.part = (0, 0));
    }
}

/// The widget as it stands, as large as the room lets it.
fn preview(ui: &Ui, room: Rect, w: Option<&Widget>) {
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(room));
    let step = 24.0;
    for n in 0..((room.width() / step) as usize * (room.height() / step) as usize) {
        let across = (room.width() / step) as usize;
        p.circle_filled(room.min + vec2((n % across) as f32 + 0.5, (n / across) as f32 + 0.5) * step, 0.8, holo::a(t.ink(), 0.13));
    }
    let says = |line: &str| holo::text(&p, room.center(), Align2::CENTER_CENTER, Face::Body, line, 14.0, strip_muted());
    let Some(w) = w else {
        says("Choose what it shows.");
        return;
    };
    let Some(shown) = tiles::seen(&w.name) else {
        if tiles::waits(w) {
            says("I am looking it up.");
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        } else {
            says("Nothing to show just now.");
        }
        return;
    };
    let (k, whole) = widget_face::fitted(ui.ctx(), &shown, room.size() - Vec2::splat(20.0));
    let at = Rect::from_center_size(room.center(), whole);
    if !shown.bare {
        crate::holo_frame::card(&p, at, 0.0, 1.0);
    }
    widget_face::paint(&p, at.min, &shown, k, None);
    if let Some(step) = shown.beats() {
        ui.ctx().request_repaint_after(Duration::from_millis(step as u64));
    }
}

/// Where it stands, and what is done with the whole of it.
fn stands(ui: &mut Ui, w: &Widget) {
    holo_ui::keys(ui, |ui| {
        let here = tiles::on_pc(w);
        for (there, face, on) in [(here, "ON THE PC", "screen"), (w.tv, "ON THE TV", "tv")] {
            // (The only place it stands: without it, it would be gone, which has a key of its own.)
            if holo_ui::key_on(ui, face, there).clicked() && !(there && w.tv != here) {
                tiles::in_studio(json!({ "action": if there { "remove" } else { "put" }, "what": [w.name], "on": on }));
            }
        }
        if w.screen && holo_ui::key_on(ui, "IN FRONT", w.front).on_hover_text("In front of the other windows").clicked() {
            tiles::in_studio(json!({ "action": "front", "what": w.name, "front": !w.front }));
        }
        if holo_ui::key(ui, "OTHER DESIGN").clicked() {
            tiles::in_studio(json!({ "action": "change", "what": w.name, "do": "next" }));
        }
        if holo_ui::key_alert(ui, "REMOVE").clicked() {
            tiles::in_studio(json!({ "action": "remove", "what": w.name }));
        }
        if !w.before.is_empty() && holo_ui::key(ui, "UNDO").clicked() {
            tiles::in_studio(json!({ "action": "change", "what": w.name, "do": "back" }));
        }
    });
}

/// Its parts, one below the other; the one that is open has its keys below it.
fn parts(ui: &mut Ui, w: &Widget) {
    let (open, many) = (typed(ui, |t| t.part), w.design.parts().count() > 1);
    for (r, row) in w.design.rows.iter().enumerate() {
        for (c, part) in row.iter().enumerate() {
            let at = (r, c);
            let name = if part.label.is_empty() { widget_data::label(&part.of) } else { part.label.clone() };
            if holo_ui::item(ui, name, at == open).clicked() {
                typed(ui, |t| t.part = at);
            }
            if at == open {
                ui.push_id(at, |ui| keys_of(ui, w, part, at, many));
                ui.add_space(6.0);
            }
        }
    }
}

fn keys_of(ui: &mut Ui, w: &Widget, part: &Part, at: (usize, usize), many: bool) {
    let kind = widget_data::kind(&part.of);
    let changed = |with: &dyn Fn(&mut Part)| {
        let mut new = w.design.clone();
        with(&mut new.rows[at.0][at.1]);
        make(w, new);
    };
    holo_ui::keys(ui, |ui| {
        let forms: Vec<(Form, &str)> = widget_design::DRAWN.into_iter().filter(|(form, _)| kind.takes(*form)).collect();
        if forms.len() > 1 {
            let now = forms.iter().find(|(form, _)| *form == part.form).map_or("As it looks best", |(_, name)| name);
            Picker::from_id_salt("form").width(100.0).selected_text(now).show_ui(ui, |ui| {
                for (form, name) in &forms {
                    if holo_ui::item(ui, *name, *form == part.form).clicked() {
                        changed(&|part| part.form = *form);
                    }
                }
            });
        }
        for (face, by) in [("SMALLER", 0.8f32), ("LARGER", 1.25)] {
            if holo_ui::key(ui, face).clicked() {
                changed(&|part| part.large *= by);
            }
        }
    });
    if many {
        holo_ui::keys(ui, |ui| {
            for (face, to) in [("UP", "up"), ("DOWN", "down"), ("BESIDE", "beside")] {
                if w.design.shifted(at, to).is_some() && holo_ui::key(ui, face).clicked() {
                    if let Some((new, there)) = w.design.shifted(at, to) {
                        make(w, new);
                        typed(ui, |t| t.part = there);
                    }
                }
            }
            if holo_ui::key(ui, "TAKE OUT").clicked() {
                let mut new = w.design.clone();
                new.rows[at.0].remove(at.1);
                make(w, new);
                typed(ui, |t| t.part = (0, 0));
            }
        });
    }
    if kind.counts() {
        holo_ui::keys(ui, |ui| {
            let mut warns = part.warn.is_some();
            if holo_ui::toggle(ui, &mut warns, if part.under { "Red below" } else { "Red above" }).changed() {
                changed(&|part| part.warn = warns.then_some(80.0));
            }
            if let Some(mut at) = part.warn {
                if ui.add(holo_ui::Number::new(&mut at).range(-1000.0..=1_000_000.0)).changed() {
                    changed(&|part| part.warn = Some(at));
                }
            }
        });
    }
}

/// Its title, its colour, how wide and how large it is.
fn look(ui: &mut Ui, w: &Widget) {
    // (While he types it, it is his; else what a word of his made of it.)
    let id = egui::Id::new("widget studio title");
    let mut title = if ui.memory(|m| m.has_focus(id)) { typed(ui, |t| t.title.clone()) } else { w.design.title.clone().unwrap_or_default() };
    let wide = ui.available_width();
    if holo_ui::slot(ui, egui::TextEdit::singleline(&mut title).id(id).hint_text("Its title").char_limit(40).desired_width(wide - 14.0)).changed() {
        make(w, Design { title: Some(title.trim().to_string()).filter(|title| !title.is_empty()), ..w.design.clone() });
    }
    typed(ui, |t| t.title = title);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        if holo_ui::key_on(ui, "AS I AM", w.design.look.is_empty()).on_hover_text("In the colours he wears himself").clicked() {
            make(w, Design { look: String::new(), ..w.design.clone() });
        }
        for (name, called, theme) in crate::holo_theme::PRESETS {
            let side = holo_ui::key_h();
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
            let on = w.design.look == name;
            let inner = r.shrink(3.0);
            ui.painter().rect_filled(inner, 0.0, theme.accent());
            ui.painter().rect_filled(Rect::from_min_max(pos2(inner.center().x, inner.top()), inner.max), 0.0, theme.deep());
            holo::outline(ui.painter(), &holo::plate(r, [0.0; 4]), holo::a(holo::theme().ink(), if on { 1.0 } else if resp.hovered() { 0.6 } else { 0.18 }));
            if resp.on_hover_text(called).clicked() {
                make(w, Design { look: name.into(), ..w.design.clone() });
            }
        }
        let mut rgb = w.design.look.strip_prefix("custom:").and_then(crate::interface::parse_color).unwrap_or([0xFF, 0xD4, 0x00]);
        if holo_ui::colour(ui, &mut rgb).on_hover_text("A colour of its own").changed() {
            make(w, Design { look: format!("custom:{}", crate::interface::hex(rgb)), ..w.design.clone() });
        }
    });
    ui.add_space(6.0);
    ui.spacing_mut().slider_width = (wide - 160.0).clamp(80.0, 190.0);
    let mut width = w.design.wide;
    let moved = ui.add(Slider::new(&mut width, widget_design::NARROWEST..=widget_design::WIDEST).step_by(0.05).text("Width"));
    // (While the button is held down it is one change.)
    let touched = |moved: &eframe::egui::Response| (moved.changed() || moved.drag_stopped() || moved.clicked()).then(|| !moved.is_pointer_button_down_on());
    if let Some(done) = touched(&moved) {
        tiles::widened(&w.name, width, done);
    }
    if w.screen {
        let mut size = w.size;
        let moved = ui.add(Slider::new(&mut size, tiles::LEAST..=tiles::LARGEST).step_by(0.05).text(if w.tv { "Size on the PC" } else { "Size" }));
        if let Some(done) = touched(&moved) {
            tiles::sized(&w.name, size, done);
        }
    }
    if w.tv {
        let mut size = w.size_there();
        let moved = ui.add(Slider::new(&mut size, tiles::LEAST..=tiles::MOST_THERE).step_by(0.05).text(if w.screen { "Size on the TV" } else { "Size" }));
        if let Some(done) = touched(&moved) {
            tiles::sized_there(&w.name, size, done);
        }
    }
    let mut framed = !w.design.bare;
    if holo_ui::toggle(ui, &mut framed, "Frame").changed() {
        make(w, Design { bare: !framed, ..w.design.clone() });
    }
}

/// Everything a widget can show, by what it is about. What he types narrows it, and Enter puts that in as he said it: a
/// price, a countdown, a city's time, a picture or a question have no name in the list.
fn catalogue(ui: &mut Ui, w: Option<&Widget>, open: bool) {
    let put = |what: &str| {
        tiles::in_studio(match w {
            Some(w) => json!({ "action": "change", "what": w.name, "do": { "add": what } }),
            None => json!({ "action": "put", "what": [what], "on": "screen" }),
        });
    };
    let mut wish = typed(ui, |t| t.wish.clone());
    let wide = ui.available_width();
    let field = holo_ui::slot(ui, egui::TextEdit::singleline(&mut wish).hint_text("Bitcoin price, time in Tokyo \u{2026}").char_limit(120).desired_width(wide - 14.0));
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let said = wish.trim().to_lowercase();
    if entered && !said.is_empty() {
        put(wish.trim());
        wish.clear();
    }
    if field.changed() || entered {
        typed(ui, |t| t.wish = wish.clone());
    }
    let mut groups: Vec<&str> = Vec::new();
    SOURCES.iter().for_each(|s| if !groups.contains(&s.group) { groups.push(s.group) });
    let mut any = false;
    for group in groups {
        let those: Vec<&widget_data::Source> = SOURCES.iter().filter(|s| s.group == group && (said.is_empty() || s.name().to_lowercase().contains(&said) || group.to_lowercase().contains(&said))).collect();
        if those.is_empty() {
            continue;
        }
        any = true;
        let list = |ui: &mut Ui| {
            for source in &those {
                let there = w.is_some_and(|w| w.holds(source.id));
                if holo_ui::item(ui, source.name(), there).clicked() && !there {
                    put(source.name());
                }
            }
        };
        if said.is_empty() {
            holo_ui::fold(ui, group, &group.to_uppercase(), open && group == SOURCES[0].group, list);
        } else {
            list(ui);
        }
    }
    if !any && holo_ui::key(ui, "PUT IT IN").clicked() {
        put(&said);
        typed(ui, |t| t.wish.clear());
    }
}

fn body(ui: &mut Ui) {
    let all = tiles::all();
    let state = tiles::studio();
    let work = all.iter().find(|w| w.name == state.of);
    let of = work.map_or("", |w| w.name.as_str());
    let room = ui.available_rect_before_wrap();
    crate::holo_block::set_lamp(ID, if state.busy { crate::holo_block::Lamp::Busy } else { crate::holo_block::Lamp::Good });
    if far::tv() {
        return preview(ui, room, work.or(all.first()));
    }
    if room.width() < 900.0 {
        let bar = 8.0;
        egui::ScrollArea::vertical().id_salt("widget studio").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(room.width() - bar);
            which(ui, &all, of, true);
            ui.add_space(8.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), (room.height() * 0.42).clamp(150.0, 300.0)), Sense::hover());
            preview(ui, r, work);
            if !state.said.is_empty() {
                words(ui, &state.said, strip_ink());
            }
            ui.add_space(8.0);
            if let Some(w) = work {
                stands(ui, w);
                holo_ui::fold(ui, "parts", "WHAT IS IN IT", true, |ui| parts(ui, w));
                holo_ui::fold(ui, "look", "HOW IT LOOKS", false, |ui| look(ui, w));
            }
            holo_ui::fold(ui, "more", if work.is_some() { "PUT SOMETHING IN" } else { "WHAT IT SHOWS" }, work.is_none(), |ui| catalogue(ui, work, false));
        });
        return;
    }
    let (left, right, gap) = (216.0, 292.0, 16.0);
    let column = |ui: &mut Ui, r: Rect, name: &str, add: &mut dyn FnMut(&mut Ui)| {
        ui.allocate_new_ui(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)), |ui| {
            let area = egui::ScrollArea::vertical().id_salt(name).max_height(r.height()).auto_shrink([false, false]);
            crate::holo_block::faded(ui, area, |ui| {
                ui.set_width(r.width() - 10.0);
                add(ui);
            });
        });
    };
    column(ui, Rect::from_min_size(room.min, vec2(left, room.height())), "studio list", &mut |ui| {
        holo_ui::head(ui, "YOURS");
        which(ui, &all, of, false);
        ui.add_space(8.0);
        holo_ui::head(ui, if work.is_some() { "PUT SOMETHING IN" } else { "WHAT IT SHOWS" });
        catalogue(ui, work, true);
    });
    let middle = Rect::from_min_max(pos2(room.left() + left + gap, room.top()), pos2(room.right() - if work.is_some() { right + gap } else { 0.0 }, room.bottom()));
    let foot = 2.0 * (holo_ui::key_h() + 8.0) + 22.0;
    preview(ui, Rect::from_min_max(middle.min, pos2(middle.right(), middle.bottom() - foot)), work);
    ui.allocate_new_ui(UiBuilder::new().max_rect(Rect::from_min_max(pos2(middle.left(), middle.bottom() - foot + 8.0), middle.max)), |ui| {
        if let Some(w) = work {
            stands(ui, w);
        }
        words(ui, &state.said, strip_ink());
    });
    if let Some(w) = work {
        column(ui, Rect::from_min_max(pos2(room.right() - right, room.top()), room.max), "studio parts", &mut |ui| {
            holo_ui::head(ui, "WHAT IS IN IT");
            parts(ui, w);
            ui.add_space(8.0);
            holo_ui::head(ui, "HOW IT LOOKS");
            look(ui, w);
        });
    }
}

pub(super) fn show(ctx: &egui::Context) {
    // (What changes on a widget, by word too, is seen here at once.)
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let now = tiles::changes();
    if !far::far() && tiles::studio().open && SEEN.swap(now, Ordering::Relaxed) != now {
        ctx.request_repaint_of(egui::ViewportId::from_hash_of(("jai view", ID)));
    }
    super::OwnView { id: ID, title: "Widget studio".into(), size: [1060.0, 660.0], least: [780.0, 460.0], block: [1000.0, 600.0], open: || tiles::studio().open, close: || tiles::work_on(|s| s.open = false), body }.show(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::tests::{pretended, that};
    use crate::visual_ui_verifier::{self as visual, Frame, Stage};
    use crate::widget_design::part;

    fn his() -> Vec<(&'static str, Design)> {
        let of = |parts: &[(&str, Form)]| Design::of(parts.iter().map(|(of, form)| part(of, *form)).collect()).laid();
        let machine = Design { title: Some("Machine room".into()), look: "arc_reactor".into(), ..of(&[("cpu", Form::Ring), ("gpu", Form::Ring), ("ram", Form::Ring), ("cputemp", Form::Chart), ("weather", Form::Best)]) };
        vec![("machine room", machine), ("clock", of(&[("clock", Form::Best)])), ("music", of(&[("music", Form::Best)])), ("bitcoin price", of(&[("price:bitcoin", Form::Best)]))]
    }

    /// The studio with that one in it, in a room of `size`, and part `open` of it chosen.
    fn drawn(stage: &mut Stage, seat: far::Seat, size: Vec2, open: (usize, usize)) -> Frame {
        stage.frames(4, &mut |ctx| {
            ctx.data_mut(|d| d.get_temp_mut_or_default::<Typed>(egui::Id::new("widget_studio_typed")).part = open);
            far::drawn_at(seat, size, || {
                egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(14.0)).show(ctx, body);
            });
        })
    }

    #[test]
    fn the_studio_fits_every_screen() {
        let _look = crate::holo_theme::look_for_pictures();
        let _his = pretended(&his());
        let mut faults = Vec::new();
        for (name, seat, size, of) in [
            ("panel_widget_studio", far::Seat::Pc, vec2(1060.0, 660.0), "machine room"),
            ("panel_widget_studio_new", far::Seat::Pc, vec2(1060.0, 660.0), ""),
            ("panel_widget_studio_small", far::Seat::Pc, vec2(780.0, 460.0), "music"),
            ("phone_widget_studio", far::Seat::Phone, vec2(393.0, 591.0), "machine room"),
            ("phone_widget_studio_new", far::Seat::Phone, vec2(375.0, 480.0), ""),
            ("phone_widget_studio_sideways", far::Seat::Phone, vec2(667.0, 327.0), "clock"),
            ("ipad_widget_studio", far::Seat::Phone, vec2(983.0, 625.0), "machine room"),
            ("ipad_widget_studio_upright", far::Seat::Phone, vec2(683.0, 925.0), "machine room"),
        ] {
            tiles::work_on(|s| *s = tiles::Studio { open: true, of: of.into(), said: String::new(), busy: false });
            let mut stage = Stage::new(size);
            let frame = drawn(&mut stage, seat, size, (0, 0));
            stage.raster(&frame).save(name);
            faults.extend([visual::text_over_text(&frame), visual::cut_sideways(&frame)].concat().into_iter().map(|fault| format!("{name}: {fault}")));
            assert!(!frame.find_text(if of.is_empty() { "NEW ONE" } else { "REMOVE" }).is_empty() || !frame.find_text("A new one").is_empty(), "{name}");
        }
        tiles::work_on(|s| s.open = false);
        assert_eq!(faults, Vec::<String>::new());
    }

    /// What its keys do is done to the widget itself, and one step back undoes it.
    #[test]
    fn its_keys_change_the_widget() {
        let _look = crate::holo_theme::look_for_pictures();
        let _his = pretended(&his());
        tiles::work_on(|s| (s.open, s.of) = (true, "machine room".into()));
        let size = vec2(1060.0, 660.0);
        let mut stage = Stage::new(size);
        let mut press = |key: &str| {
            let frame = drawn(&mut stage, far::Seat::Pc, size, (0, 0));
            let at = frame.find_exact(key).first().unwrap_or_else(|| panic!("no key {key} in\n{}", frame.all_text())).center();
            stage.click(at, egui::PointerButton::Primary, &mut |ctx| {
                far::drawn_at(far::Seat::Pc, size, || {
                    egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(14.0)).show(ctx, body);
                })
            });
            that("machine room")
        };
        assert_eq!(press("LARGER").design.rows[0][0].large, 1.25);
        let less = press("TAKE OUT");
        assert_eq!((less.design.parts().count(), less.holds("cpu")), (4, false));
        // (Both within the same second: one step.)
        assert_eq!(less.before.len(), 1);
        assert!(press("AS I AM").design.look.is_empty());
        tiles::work_on(|s| s.open = false);
    }
}
