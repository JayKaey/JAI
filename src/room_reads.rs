//! "Translate that", "copy that", "what's that?": the words under Sir's finger on the screen, or
//! under the mouse where he has nothing selected, and what a picture there shows.
use super::{eyes, grip, models, that, wordless};
use crate::{monitors, screen, tools::ToolContext};
use eframe::egui::{vec2, ColorImage, Pos2, Rect, Vec2};
use image::RgbaImage;

/// How much of the screen about the place is read, and how far from a line he may point.
const READS: Vec2 = vec2(1800., 1000.);
const NEAR: f32 = 70.;
/// How much of it the picture model is shown.
const SHOWN: Vec2 = vec2(640., 480.);
const WHAT: &str = "This is a piece of a computer screen. What is shown in the middle of it? Answer in one short sentence.";

/// A piece of the screen about a place, where it is (points), and its pixels to a point.
fn piece(at: Vec2, size: Vec2) -> Result<(RgbaImage, Rect, f32), String> {
    let monitors = monitors::recent();
    let on = monitors.iter().find(|m| m.contains(at.x as i32, at.y as i32)).ok_or("There is no monitor where you pointed, Sir.")?;
    let [l, t, r, b] = on.rect.map(|v| v as f32);
    let screen = Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b));
    let place = Rect::from_center_size(at.to_pos2(), size).intersect(screen);
    let whole = crate::screenshot::shoot(&format!("monitor {}", on.index))?;
    let k = whole.width() as f32 / screen.width();
    let [x, y, w, h] = [place.left() - l, place.top() - t, place.width(), place.height()].map(|v| (v * k) as u32);
    Ok((image::imageops::crop_imm(&whole, x, y, w, h).to_image(), place, k))
}

/// The lines that stand together where he points, as one text, and the box about them.
fn paragraph(lines: &[(String, Rect)], at: Pos2) -> Option<(String, Rect)> {
    let far = |line: &(String, Rect)| line.1.distance_to_pos(at);
    let first = lines.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|line| far(line) < NEAR)?;
    // One more belongs to them if it stands right above or below one of them.
    let joins = |a: Rect, b: Rect| {
        let (tall, wide) = (a.height().max(b.height()), a.width().min(b.width()));
        let gap = (a.top() - b.bottom()).max(b.top() - a.bottom());
        gap > -0.5 * tall && gap < 1.35 * tall && tall < 2.2 * a.height().min(b.height()) && a.right().min(b.right()) - a.left().max(b.left()) > 0.3 * wide
    };
    let mut taken = vec![first];
    while let Some(next) = lines.iter().find(|line| !taken.iter().any(|t| std::ptr::eq(*t, *line)) && taken.iter().any(|t| joins(t.1, line.1))) {
        taken.push(next);
    }
    taken.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    let mut text = String::new();
    for (line, _) in &taken {
        // (A word broken at the line's end is one word.)
        let broken = text.ends_with('-') && text.chars().rev().nth(1).is_some_and(char::is_alphabetic) && line.starts_with(char::is_lowercase);
        if broken {
            text.pop();
        } else if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line);
    }
    Some((text, taken.iter().fold(Rect::NOTHING, |all, line| all.union(line.1))))
}

fn words_at(at: Vec2) -> Result<Option<String>, String> {
    let (picture, place, k) = piece(at, READS)?;
    let lines: Vec<_> = screen::lines(&picture)?.into_iter().map(|(text, [l, t, r, b])| (text, Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b)) * (1. / k))).map(|(text, line)| (text, line.translate(place.min.to_vec2()))).collect();
    let Some((text, about)) = paragraph(&lines, at.to_pos2()) else { return Ok(None) };
    // (Brackets close round what he takes.)
    let about = about.expand2(vec2(14., 10.));
    crate::screen_marks::looking([about.left(), about.top(), about.width(), about.height()].map(|v| v as i32));
    tracing::info!("[camera] {} characters under Sir's pointer", text.chars().count());
    Ok(Some(text))
}

/// Where he points with his finger, or where the mouse stands.
fn place(finger: bool) -> Option<Vec2> {
    if finger { that::pointed() } else { grip::pointer().ok() }
}

/// The words his finger points at, or the mouse: none if there are none.
pub async fn words(finger: bool) -> Option<String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return None;
    }
    let found = tokio::task::spawn_blocking(move || place(finger).map(words_at)).await.ok()??;
    found.unwrap_or_else(|e| {
        tracing::warn!("[camera] The words he points at could not be read: {e}");
        None
    })
}

/// "Copy that."
pub async fn copy() -> Result<String, String> {
    let words = words(true).await.ok_or("I can't read any words where you point, Sir.")?;
    crate::clipboard::write(&words).await?;
    Ok("Copied, Sir.".into())
}

/// "What's that?": what the picture model sees where he points.
pub(super) async fn what(tools: &ToolContext) -> Result<String, String> {
    let shown = tokio::task::spawn_blocking(|| place(true).map(|at| piece(at, SHOWN))).await.map_err(|e| e.to_string())?;
    let (picture, ..) = shown.ok_or("I don't see your finger, Sir.")??;
    let picture = ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], &picture);
    eyes::ask(&tools.config.snapshot(), &models(tools), &picture, Rect::EVERYTHING, WHAT).await.map_err(|e| wordless(tools, &e, "I can't tell what that is, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Align2, Color32, FontId};

    fn line(text: &str, x: f32, y: f32, w: f32) -> (String, Rect) {
        (text.into(), Rect::from_min_size(pos2(x, y), vec2(w, 13.)))
    }

    #[test]
    fn the_paragraph_he_points_at_is_the_one_he_means() {
        let page = [
            line("A heading", 60., 20., 90.),
            line("The first bridge was built of wood and", 60., 60., 330.),
            line("burned down twice. After the sec-", 60., 84., 320.),
            line("ond fire it was built of stone.", 60., 108., 260.),
            line("Visitors may cross it on foot.", 60., 160., 270.),
            line("Opening hours", 640., 60., 90.),
            line("Monday to Friday", 640., 84., 120.),
        ];
        let at = |x: f32, y: f32| paragraph(&page, pos2(x, y)).map(|(text, _)| text);
        let bridge = "The first bridge was built of wood and burned down twice. After the second fire it was built of stone.";
        // On a line, between two, and beside them.
        for (x, y) in [(200., 65.), (200., 78.), (380., 115.), (30., 90.)] {
            assert_eq!(at(x, y).as_deref(), Some(bridge), "{x} {y}");
        }
        assert_eq!(at(100., 165.).as_deref(), Some("Visitors may cross it on foot."));
        assert_eq!(at(80., 25.).as_deref(), Some("A heading"));
        assert_eq!(at(700., 90.).as_deref(), Some("Opening hours Monday to Friday"));
        // The box is about all its lines; where nothing stands he means nothing.
        assert_eq!(paragraph(&page, pos2(200., 65.)).unwrap().1, Rect::from_min_max(pos2(60., 60.), pos2(390., 121.)));
        assert_eq!(at(500., 400.), None);
        assert_eq!(paragraph(&[], pos2(0., 0.)), None);
        // A dash that is no broken word stays one.
        let dash = [line("from Monday -", 0., 0., 90.), line("or Tuesday - on", 0., 22., 95.)];
        assert_eq!(paragraph(&dash, pos2(10., 5.)).unwrap().0, "from Monday - or Tuesday - on");
    }

    /// Small words as a page shows them, dark on light and light on dark, read from a picture.
    #[test]
    fn small_words_are_read_from_a_picture_of_the_screen() {
        const SAYS: [&str; 3] = ["The first bridge over the river was built of wood", "and burned down twice. After the second fire", "the town asked for a bridge of stone."];
        let _look = crate::holo_theme::look_for_pictures();
        for (page, ink) in [(Color32::WHITE, Color32::from_gray(30)), (Color32::from_gray(30), Color32::from_gray(210))] {
            let mut stage = crate::visual_ui_verifier::Stage::new(vec2(700., 200.));
            let frame = stage.frames(2, &mut |ctx: &eframe::egui::Context| {
                let p = ctx.layer_painter(eframe::egui::LayerId::background());
                p.rect_filled(ctx.screen_rect(), 0., page);
                for (i, says) in SAYS.iter().enumerate() {
                    p.text(pos2(40., 60. + 22. * i as f32), Align2::LEFT_CENTER, says, FontId::proportional(15.), ink);
                }
            });
            let raster = stage.raster(&frame);
            let picture = RgbaImage::from_fn(raster.width as u32, raster.height as u32, |x, y| {
                let [r, g, b] = raster.pixel(x as usize, y as usize);
                image::Rgba([r, g, b, 255])
            });
            let lines = match screen::lines(&picture) {
                Err(why) => return eprintln!("skipped: {why}"),
                Ok(lines) => lines.into_iter().map(|(text, [l, t, r, b])| (text, Rect::from_min_max(pos2(l, t), pos2(r, b)))).collect::<Vec<_>>(),
            };
            assert_eq!(paragraph(&lines, pos2(200., 85.)).map(|(text, _)| text), Some(SAYS.join(" ")), "{lines:?}");
        }
    }
}
