//! His brain ("show me your brain"): the files he is made of, set into a human brain where a
//! person has what they do. He thinks and speaks at the front, hears and remembers at the
//! temples, sees at the back of the head, knows where things are at the crown, keeps time in
//! the cerebellum, and what keeps him running at all sits in the brain stem. The cortex is drawn
//! as glass with light in its folds; a part that works lights its lobe up.

use crate::holo::{self, a, Face, Light, Tones};
use crate::holo_mind::{apply, Rng, View, M3, V3};
use eframe::egui::{pos2, Align2, Painter, Pos2};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// A part of the brain: what a person does there and so what he does there, the files that do it
/// (a word stands for `word.rs` and for every `word_….rs`), where its surface is and where its
/// tag stands. In the brain's own space: x to the side, y up, z to the front.
pub(crate) struct Lobe {
    pub name: &'static str,
    pub does: &'static str,
    files: &'static [&'static str],
    from: V3,
    tag: V3,
}

pub(crate) const LOBES: [Lobe; 7] = [
    Lobe {
        name: "FRONTAL LOBE",
        does: "THINKS, DECIDES, SPEAKS",
        files: &[
            "brain", "intents", "intent_engine", "hyper_cortex", "compound_planner", "day_plan", "ways", "later", "ask_first", "conditions", "macros", "protocols", "workshop", "workbench", "examples", "did_you_mean",
            "command", "phrasings", "just_did", "undo", "thinking_guard", "features", "tools", "tool_forge", "skills", "integration", "project_architect", "self_improve", "deep", "research_graph_view", "board_research",
            "websearch", "web_connector", "tts", "prosody", "phonemizer", "pronunciation_lexicon", "fish_zero_shot_tts", "speech_repair", "jai_voice_dsp", "holo_voice", "voice_setup", "voice_reference", "plain_errors", "calc", "chem_helper",
            "simulation", "formula_sheet", "block_actions",
        ],
        from: [0.30, 0.40, 0.66],
        tag: [0.42, 0.86, 0.95],
    },
    Lobe {
        name: "PARIETAL LOBE",
        does: "KNOWS WHERE THINGS ARE",
        files: &[],
        from: [0.10, 0.60, -0.24],
        tag: [0.10, 1.02, -0.36],
    },
    Lobe {
        name: "TEMPORAL LOBE",
        does: "HEARS, UNDERSTANDS, REMEMBERS",
        files: &[
            "ears", "ear", "stt", "wake", "vad", "acoustic_radar", "sound_sense", "addressee", "speaker_id", "speech_gate", "listening_lock", "translate", "english", "typos", "memory", "shadow_memory", "context", "journal", "habits",
            "music", "sonora", "voice_memos", "voice_clips", "read_later", "audio", "pc_audio", "pulse_mic", "tones", "focus_sounds", "live_subtitles", "dsp", "clipboard", "docs", "where_was_i", "kit_voice", "kit_notes", "desktop_notes",
            "media", "bg_media", "wave_link", "catcher", "study_assistant", "flashcards", "exam_coach", "news", "feeds",
        ],
        from: [0.78, -0.20, 0.22],
        tag: [0.95, -0.34, 1.22],
    },
    Lobe {
        name: "OCCIPITAL LOBE",
        does: "SEES AND SHOWS",
        files: &[
            "gui", "hud", "holo", "screen", "camera_feed", "webcams", "image_viewer", "photo3d", "scene3d", "gpu3d", "model3d", "models", "mesh_io", "visual_ui_verifier", "ui_snapshot", "live_layers", "live_shots", "show_me", "jai_views", "stark",
            "theme_store", "wallpaper", "desktop_backdrop", "procedural_textures", "spatial_scenes", "app_icon", "workspace_canvas", "dynamic_popups", "widgets", "interface", "idle_screen", "plasma_colours", "shortcut_overlay", "watch_and_tell",
            "street_view", "instant_replay", "object_sizes",
        ],
        from: [0.16, 0.14, -0.94],
        tag: [0.20, 0.46, -1.42],
    },
    Lobe {
        name: "CEREBELLUM",
        does: "KEEPS TIME, PRACTISES",
        files: &[
            "smart_alarm", "reminders", "countdowns", "calendar_client", "routine_learner", "workout_coach", "drill", "window_drill", "window_physics", "selftest", "live_self_tester", "stress_tester", "exhaustive_scenario_verifier", "live_checks",
            "focus", "startup_sequence", "streamdeck_bridge", "hotkeys", "proactive_butler", "keep_awake", "change_notifier", "screen_time", "holo_motion",
        ],
        from: [0.10, -0.50, -0.92],
        tag: [0.30, -0.56, -1.36],
    },
    Lobe {
        name: "BRAIN STEM",
        does: "KEEPS HIM RUNNING",
        files: &[
            "main", "lib", "app", "config", "runtime", "lifecycle", "crash_guard", "guardian", "installer", "fleet", "backups", "telemetry", "system_power", "vram_guard", "llm_reboot", "diagnostics", "os", "dualboot", "android", "changes",
            "release_notes", "thermal_advisor", "tray", "wake_pc", "onnx_cut", "modality", "mind_activity", "phone_link",
        ],
        from: [0.0, -0.92, -0.44],
        tag: [0.0, -1.02, -1.02],
    },
    Lobe {
        name: "LIMBIC SYSTEM",
        does: "PEOPLE, TRUST, MOOD",
        files: &[
            "persona", "anti_repeat", "vault", "accounts", "sign_in", "email_client", "whatsapp", "discord", "contacts", "omni_inbox", "briefing", "aegis_server_deck", "admin", "announcements", "call_mode", "away_mode", "itslearning_bw_sso", "lms_client",
            "webuntis_client", "pim", "kit_wit", "ws_client",
        ],
        from: [0.06, 0.02, 0.10],
        tag: [0.16, -0.10, 1.48],
    },
];

const PARIETAL: usize = 1;
const CEREBELLUM: usize = 4;
const STEM: usize = 5;
const LIMBIC: usize = 6;

/// The part of his brain a source file sits in: the lobe with the longest word that names it.
/// The world round him and the PC he lives on are the crown's: so is what no lobe names.
pub(crate) fn lobe_of(file: &str) -> usize {
    let stem = file.trim_end_matches(".rs");
    let names = |word: &&&str| stem.strip_prefix(**word).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'));
    let best = |lobe: &Lobe| lobe.files.iter().filter(names).map(|w| w.len()).max().unwrap_or(0);
    (0..LOBES.len()).max_by_key(|i| (best(&LOBES[*i]), *i == PARIETAL)).unwrap_or(PARIETAL)
}

// ------------------------------------------------------------------------- its shape ----

fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much narrower the cerebrum is towards its ends, and how much lower its crown is in front.
fn taper(z: f32) -> (f32, f32) {
    (1.0 - 0.24 * smooth(0.0, 1.0, z) - 0.12 * smooth(0.3, 1.0, -z), 1.0 - 0.14 * smooth(0.1, 1.0, z) - 0.10 * smooth(0.4, 1.0, -z))
}

/// One half of the cerebrum where the direction `d` from its middle meets it: a long egg,
/// flat underneath and flat where it lies against the other half.
fn cerebrum(side: f32, d: V3) -> V3 {
    let (narrow, low) = taper(d[2]);
    let across = ((0.30 + 0.50 * d[0]) * narrow).max(0.022);
    [side * across, (if d[1] > 0.0 { 0.62 } else { 0.34 }) * low * d[1], d[2]]
}

/// A lobe at the temple, hanging a little lower in front.
fn temporal(side: f32, d: V3) -> V3 {
    [side * (0.54 - 0.06 * d[2] + 0.22 * d[0]), -0.215 - 0.05 * d[2] + 0.17 * d[1], 0.10 + 0.56 * d[2]]
}

fn cerebellum(d: V3) -> V3 {
    let notch = 1.0 - 0.16 * (-(d[0] / 0.16).powi(2)).exp();
    [0.50 * d[0], -0.42 + 0.25 * d[1] * notch, -0.66 + 0.32 * d[2] * notch]
}

/// The stem: down from the middle and a little back, thick at the pons.
fn brain_stem(d: V3) -> V3 {
    let down = 0.5 - 0.5 * d[2];
    let thick = 0.105 + 0.055 * (-((down - 0.30) / 0.16).powi(2)).exp() - 0.035 * down;
    let round = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-4);
    let out = thick * (1.0 - d[2].abs().powi(8)).sqrt();
    [d[0] / round * out, -0.26 - 0.78 * down, -0.30 - 0.14 * down + d[1] / round * out]
}

/// The folds of the cortex: waves all of about one length but from every side, added up. Where
/// their sum passes zero runs a furrow, winding as a brain's do. 0 in a furrow … 1 on a crest.
fn fold(p: V3) -> f32 {
    static WAVES: LazyLock<Vec<(V3, f32)>> = LazyLock::new(|| {
        let mut rng = Rng(0x0B7A_1235);
        (0..26)
            .map(|_| {
                let (up, round, k) = (rng.next() * 2.0 - 1.0, rng.next() * TAU, 25.0 + 6.0 * rng.next());
                let flat = (1.0 - up * up).sqrt();
                ([flat * round.cos() * k, up * k, flat * round.sin() * k], rng.next() * TAU)
            })
            .collect()
    });
    let sum: f32 = WAVES.iter().map(|(k, phase)| (k[0] * p[0] + k[1] * p[1] + k[2] * p[2] + phase).cos()).sum();
    smooth(0.0, 0.62, (sum / (WAVES.len() as f32 / 2.0).sqrt()).abs())
}

/// The lobe a point of the cerebrum belongs to: the furrow behind the forehead's lobe runs down
/// and forward, as a person's central sulcus does.
fn lobe_at(p: V3) -> usize {
    if p[2] > central(p[1]) {
        0
    } else if p[2] > back(p[1]) {
        PARIETAL
    } else {
        3
    }
}

/// The lobe of a point, and how much its light takes from the lobe across the nearest furrow.
fn borders(p: V3) -> (usize, usize, f32) {
    let (front, rear) = (p[2] - central(p[1]), p[2] - back(p[1]));
    let (off, across) = if front.abs() < rear.abs() { (front, if front > 0.0 { PARIETAL } else { 0 }) } else { (rear, if rear > 0.0 { 3 } else { PARIETAL }) };
    (lobe_at(p), across, 0.5 - 0.5 * smooth(0.0, 0.16, off.abs()))
}

fn central(y: f32) -> f32 {
    0.14 - 0.32 * y
}

fn back(y: f32) -> f32 {
    -0.60 + 0.10 * y
}

/// A piece of his brain's surface: a net of points with the way each faces, how high it stands
/// in its fold, the lobe it is part of and the one it borders on (with its share, 0-0.5).
struct Skin {
    across: usize,
    at: Vec<V3>,
    out: Vec<V3>,
    crest: Vec<f32>,
    lobe: Vec<(usize, usize, f32)>,
}

fn normals(at: &[V3], rows: usize, across: usize) -> Vec<V3> {
    let p = |r: usize, c: usize| at[r * across + c % across];
    let mut out = Vec::with_capacity(at.len());
    for r in 0..rows {
        for c in 0..across {
            let (up, down) = (p(r.saturating_sub(1), c), p((r + 1).min(rows - 1), c));
            let (left, right) = (p(r, c + across - 1), p(r, c + 1));
            let (u, v) = ([down[0] - up[0], down[1] - up[1], down[2] - up[2]], [right[0] - left[0], right[1] - left[1], right[2] - left[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            out.push(n.map(|x| x / l));
        }
    }
    out
}

/// `mirrored`: the shape is turned inside out (the left half is the right one's mirror image).
fn skin(rows: usize, across: usize, relief: f32, mirrored: bool, shape: impl Fn(V3) -> V3, crest: impl Fn(V3) -> f32, lobe: impl Fn(V3) -> (usize, usize, f32)) -> Skin {
    let mut at = Vec::with_capacity(rows * across);
    for r in 0..rows {
        let polar = PI * (r as f32 + 0.35) / (rows as f32 - 0.3);
        for c in 0..across {
            let round = TAU * c as f32 / across as f32;
            at.push(shape([polar.sin() * round.cos(), polar.sin() * round.sin(), polar.cos()]));
        }
    }
    let flip = if mirrored { -1.0 } else { 1.0 };
    let heights: Vec<f32> = at.iter().map(|p| crest(*p)).collect();
    let smoothly = normals(&at, rows, across);
    for ((p, n), h) in at.iter_mut().zip(&smoothly).zip(&heights) {
        for i in 0..3 {
            p[i] -= flip * n[i] * relief * (1.0 - h);
        }
    }
    let out = normals(&at, rows, across).into_iter().map(|n| n.map(|x| x * flip)).collect();
    let lobes = at.iter().map(|p| lobe(*p)).collect();
    Skin { across, at, out, crest: heights, lobe: lobes }
}

/// The whole brain, modelled once: it is his, the same every time.
static CORTEX: LazyLock<Vec<Skin>> = LazyLock::new(|| {
    let folds = |p: V3| {
        // (The two great furrows of the side run deeper than the rest.)
        let great = smooth(0.0, 0.045, (p[2] - central(p[1])).abs()).min(0.4 + 0.6 * smooth(0.0, 0.04, (p[2] - back(p[1])).abs()));
        fold(p) * great
    };
    let mut parts = Vec::new();
    for side in [1.0f32, -1.0] {
        parts.push(skin(96, 112, 0.046, side < 0.0, |d| cerebrum(side, d), folds, borders));
        parts.push(skin(44, 52, 0.036, side < 0.0, |d| temporal(side, d), fold, |_| (2, 2, 0.0)));
    }
    // (The cerebellum's folds are fine and lie level, leaf on leaf.)
    parts.push(skin(40, 72, 0.018, false, cerebellum, |p| 0.5 + 0.5 * (p[1] * 120.0 + 4.0 * p[0] * p[0]).cos(), |_| (CEREBELLUM, CEREBELLUM, 0.0)));
    parts.push(skin(22, 26, 0.0, false, brain_stem, |_| 0.8, |_| (STEM, STEM, 0.0)));
    parts
});

/// Whether `p` lies well inside the cerebrum (under its cortex), off the gap between its halves.
fn inside(p: V3) -> bool {
    let (narrow, low) = taper(p[2]);
    let d = [(p[0].abs() / narrow - 0.30) / 0.50, p[1] / (if p[1] > 0.0 { 0.62 } else { 0.34 } * low), p[2]];
    p[0].abs() > 0.06 && d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 0.80
}

fn within(p: V3, middle: V3, axes: V3) -> bool {
    (0..3).map(|i| ((p[i] - middle[i]) / axes[i]).powi(2)).sum::<f32>() < 1.0
}

/// Where each of `files` sits in the brain: spread evenly through its lobe, the same every time.
pub(crate) fn seats(files: &[(&str, u32)]) -> Vec<V3> {
    let limbic = |p: V3| within(p, [0.0, 0.0, -0.02], [0.30, 0.20, 0.44]);
    let in_lobe = |lobe: usize, p: V3| match lobe {
        2 => within([p[0].abs(), p[1], p[2]], [0.54, -0.215 - 0.09 * (p[2] - 0.10), 0.10], [0.17, 0.12, 0.47]),
        CEREBELLUM => within(p, [0.0, -0.42, -0.66], [0.42, 0.19, 0.25]),
        STEM => p[1] > -1.0 && p[1] < -0.28 && (p[0].powi(2) + (p[2] + 0.30 - 0.18 * (p[1] + 0.26)).powi(2)).sqrt() < 0.085,
        LIMBIC => p[0].abs() > 0.05 && limbic(p),
        _ => inside(p) && !limbic(p) && lobe_at(p) == lobe,
    };
    let mut at = vec![[0.0; 3]; files.len()];
    // (A walk through space that never clusters: the golden ratio's, in three dimensions. One walk
    // for all the lobes: where two of them overlap, each would have seated a file on the same spot.)
    let mut walk = (1u32..).map(|n| [0.819_172_5f32, 0.671_043_6, 0.549_700_5].map(|step| (0.5 + step * n as f32).fract())).map(|q| [q[0] * 1.7 - 0.85, q[1] * 1.7 - 1.05, q[2] * 2.0 - 1.0]);
    for lobe in 0..LOBES.len() {
        for (i, _) in files.iter().enumerate().filter(|(_, (name, _))| lobe_of(name) == lobe) {
            at[i] = walk.find(|p| in_lobe(lobe, *p)).unwrap_or_default();
        }
    }
    at
}

// --------------------------------------------------------------------------- drawing ----

/// Draws the cortex turned by `turn`. `works`: how hard each lobe works (0-1), which lights it.
pub(crate) fn paint_cortex(light: &mut Light, view: &View, turn: &M3, works: &[f32; LOBES.len()], alpha: f32) {
    let tones = Tones::new(&holo::theme());
    let (mut above, mut above_light) = (Vec::new(), Vec::new());
    for part in CORTEX.iter() {
        let (mut row, mut row_light): (Vec<Pos2>, Vec<_>) = (Vec::with_capacity(part.across + 1), Vec::with_capacity(part.across + 1));
        for i in 0..part.at.len() {
            let (at, z) = view.project(apply(turn, part.at[i]));
            let n = apply(turn, part.out[i]);
            let crest = part.crest[i];
            // Glass: bright where it turns away at its edge, lit from above on its crests, dark in
            // its furrows; the far side only glimmers through.
            let edge = 1.0 - n[2].abs();
            let (here, across, share) = part.lobe[i];
            let lit = works[here] * (1.0 - share) + works[across] * share;
            let strength = if n[2] >= 0.0 {
                let lamp = (0.62 * n[1] - 0.38 * n[0] + 0.68 * n[2]).max(0.0);
                (0.015 + 0.24 * lamp.powi(3) * crest + 0.55 * edge.powi(4)) * (0.16 + 0.84 * crest) + lit * (0.04 * crest + 0.36 * (1.0 - crest).powi(2))
            } else {
                (0.010 + 0.11 * edge.powi(3)) * crest + 0.05 * lit * (1.0 - crest)
            };
            let strength = strength * (0.66 + 0.34 * z.clamp(-1.0, 1.0));
            row.push(at);
            row_light.push(tones.at(strength * alpha));
            if row.len() == part.across {
                row.push(row[0]);
                row_light.push(row_light[0]);
                if i >= part.across {
                    light.sheet(&above, &row, &above_light, &row_light);
                }
                std::mem::swap(&mut above, &mut row);
                std::mem::swap(&mut above_light, &mut row_light);
                row.clear();
                row_light.clear();
            }
        }
    }
}

/// How many of his files sit in each lobe.
static FILES_IN: LazyLock<Vec<usize>> = LazyLock::new(|| (0..LOBES.len()).map(|lobe| crate::holo_mind::files().iter().filter(|(name, _)| lobe_of(name) == lobe).count()).collect());

/// The lobes' tags round the brain, each on a line from its lobe: its name, what it does, how
/// many of his files sit there and which of them work now (`active`: name, how fresh). A tag
/// behind the brain steps back.
pub(crate) fn paint_tags(p: &Painter, view: &View, turn: &M3, active: &[(&str, usize, f32)], alpha: f32) {
    let t = holo::theme();
    for (i, lobe) in LOBES.iter().enumerate() {
        // (There is a lobe at either temple: the nearer one is named.)
        let side = if apply(turn, [1.0, 0.0, 0.0])[2] >= 0.0 { 1.0 } else { -1.0 };
        let on = |v: V3| view.project(apply(turn, [v[0] * side, v[1], v[2]]));
        let ((from, _), (to, z)) = (on(lobe.from), on(lobe.tag));
        let near = alpha * (0.30 + 0.70 * smooth(-0.9, 0.5, z)) * if i == 2 { smooth(0.02, 0.25, apply(turn, [1.0, 0.0, 0.0])[2].abs()) } else { 1.0 };
        holo::rule(p, from, to, a(t.ink(), 0.45 * near));
        p.circle_filled(from, 1.6, a(t.ink(), 0.7 * near));
        let right = to.x >= view.centre.x;
        let (anchor, x) = if right { (Align2::LEFT_BOTTOM, to.x + 5.0) } else { (Align2::RIGHT_BOTTOM, to.x - 5.0) };
        let works = active.iter().filter(|(name, ..)| lobe_of(name) == i).collect::<Vec<_>>();
        let fresh = works.iter().map(|(.., fresh)| *fresh).fold(0.0f32, f32::max);
        holo::text(p, pos2(x, to.y), anchor, Face::Label, lobe.name, 9.0, a(holo::mix(t.ink(), t.accent(), fresh), near));
        let anchor = if right { Align2::LEFT_TOP } else { Align2::RIGHT_TOP };
        holo::text(p, pos2(x, to.y + 3.0), anchor, Face::Mono, lobe.does, 10.0, a(t.muted(), near));
        let now: Vec<String> = works.iter().take(3).map(|(name, ..)| name.trim_end_matches(".rs").replace('_', " ").to_uppercase()).collect();
        let (line, colour) = if now.is_empty() { (format!("{} FILES", FILES_IN[i]), a(t.faint(), near)) } else { (now.join(" // "), a(t.accent(), near * (0.4 + 0.6 * fresh))) };
        holo::text(p, pos2(x, to.y + 15.0), anchor, Face::Mono, &line, 10.0, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_his_sits_in_the_lobe_that_does_its_work() {
        for (file, lobe) in [("brain.rs", 0), ("tts.rs", 0), ("earth_gl.rs", 1), ("winctl.rs", 1), ("ears.rs", 2), ("ear_check.rs", 2), ("memory.rs", 2), ("gui_mixer.rs", 3), ("hud.rs", 3), ("smart_alarm.rs", 4), ("window_drill.rs", 4), ("main.rs", 5), ("wake_pc.rs", 5), ("wake.rs", 2), ("vault.rs", 6), ("kit_wit.rs", 6), ("kit_pc.rs", 1)] {
            assert_eq!(LOBES[lobe_of(file)].name, LOBES[lobe].name, "{file}");
        }
        // A word of the table that names no file any more would be a lobe with a hole in it.
        let files = crate::holo_mind::files();
        for word in LOBES.iter().flat_map(|l| l.files) {
            assert!(files.iter().any(|(name, _)| name.trim_end_matches(".rs").strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))), "no file is called {word}");
        }
        for lobe in 0..LOBES.len() {
            let here = files.iter().filter(|(name, _)| lobe_of(name) == lobe).count();
            assert!(here >= 8, "{} holds {here} files", LOBES[lobe].name);
        }
    }

    #[test]
    fn his_files_sit_inside_the_brain_each_on_a_seat_of_its_own() {
        let files = crate::holo_mind::files();
        let at = seats(files);
        for (i, p) in at.iter().enumerate() {
            assert!(p.iter().any(|x| *x != 0.0), "{} has no seat", files[i].0);
            assert!(p[0].abs() < 0.80 && p[1] > -1.05 && p[1] < 0.60 && p[2].abs() < 1.0, "{} sits outside at {p:?}", files[i].0);
            assert!(at[..i].iter().all(|q| q != p), "{} shares its seat", files[i].0);
        }
        // Hearing sits lower than where things are, and seeing behind both.
        let middle = |lobe: usize, axis: usize| {
            let of: Vec<f32> = at.iter().zip(files).filter(|(_, (name, _))| lobe_of(name) == lobe).map(|(p, _)| p[axis]).collect();
            of.iter().sum::<f32>() / of.len() as f32
        };
        assert!(middle(2, 1) < middle(1, 1) - 0.2 && middle(3, 2) < middle(1, 2) - 0.2 && middle(0, 2) > 0.3);
    }
}
