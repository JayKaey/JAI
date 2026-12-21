//! Read-only checks in millimetres for the ELEGOO Centauri 2. The plate's physical
//! width is larger than the printable area. The slicer still decides final placement.
use crate::mesh_io::{math, Model};

pub const BED: f32 = 256.0;
const BRIM: f32 = 5.0;
const EPS: f32 = 0.0001;

/// Same orientation in the spoken recommendation and the two bed projections.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub original: [f32; 3],
    pub axes: [f32; 3],
    pub diagonal: bool,
}

impl Placement {
    pub fn as_placed(size: [f32; 3]) -> Self {
        Self { original: size, axes: size, diagonal: false }
    }

    pub fn footprint(self) -> [f32; 2] {
        let [w, d, _] = self.axes;
        if self.diagonal {
            [(w + d) * std::f32::consts::FRAC_1_SQRT_2; 2]
        } else {
            [w, d]
        }
    }
}

#[derive(Debug, Clone)]
pub struct Fit {
    pub placement: Placement,
    pub summary: String,
    pub detail: String,
    pub volume: Option<f64>,
}

// For a box with a given vertical axis, the smallest enclosing square has the
// sides either parallel to the bed or at 45 degrees. This is a sufficient fit
// test. A non-rectangular object may allow better placement in the slicer.
pub fn fit(size: [f32; 3]) -> Result<Fit, String> {
    if !size.iter().all(|n| n.is_finite() && *n > 0.0 && *n <= 1e9) {
        return Err("I need three positive, finite dimensions in millimetres, Sir. A flat surface needs thickness before printing.".into());
    }
    let [x, y, z] = size;
    let mut full = None;
    let mut placement = Placement::as_placed(size);
    let mut best = 0.0f32;
    let mut pose = "";
    for (w, d, h, turn, diagonal) in [
        (x, y, z, "as placed", "turn 45 degrees on the plate"),
        (x, z, y, "lay it on its front or back", "use the front or back as the base and turn 45 degrees"),
        (z, y, x, "lay it on its side", "use the side as the base and turn 45 degrees"),
    ] {
        for (angle, how) in [(false, turn), (true, diagonal)] {
            let candidate = Placement { original: size, axes: [w, d, h], diagonal: angle };
            let [a, b] = candidate.footprint();
            let span = a.max(b);
            if full.is_none() && span <= BED + EPS && h <= BED + EPS {
                full = Some(how);
                placement = candidate;
            }
            let ratio = ((BED - BRIM * 2.0) / span).min(BED / h);
            if best + f32::EPSILON < 1.0 && ratio > best {
                (best, pose) = (ratio, how);
            }
        }
    }
    let summary = match full {
        Some("as placed") => "The dimensions fit at full size.".to_string(),
        Some(how) => format!("It can fit at full size if you {how}."),
        None => "It exceeds the print area as placed.".into(),
    };
    let detail = if best + f32::EPSILON >= 1.0 {
        if pose == "as placed" {
            format!("A {BRIM} mm brim fits as placed.")
        } else {
            format!("For a {BRIM} mm brim, {pose}.")
        }
    } else if best >= 0.001 {
        format!("For a {BRIM} mm brim, use at most {:.1}% uniform scale ({pose}), or split the part.", (best * 1000.0).floor() / 10.0)
    } else {
        "Check the file units or split this model before slicing.".into()
    };
    Ok(Fit { placement, summary, detail, volume: None })
}

// STL repeats vertices for each triangle. Compare the coordinates, including
// across part boundaries. A negative zero is the same point as a positive zero.
fn vertex(p: [f32; 3]) -> [u32; 3] {
    p.map(|x| if x == 0.0 { 0 } else { x.to_bits() })
}

pub fn inspect(model: &Model) -> Result<Fit, String> {
    let count = model.triangles();
    if count == 0 || !model.unit_m.is_finite() || model.unit_m <= 0.0 || model.parts.iter().any(|p| p.positions.iter().flatten().any(|v| !v.is_finite())) {
        return Err("No valid solid to measure, Sir. Check the mesh in the slicer.".into());
    }
    // The studio is Y up. STL exports put that axis back on Z, in millimetres.
    let [w, h, d] = model.size_m().map(|n| n * 1000.0);
    let mut report = fit([w, d, h])?;
    if count > 500_000 {
        report.detail.push_str("\nLarge model. Only size was checked. Inspect the mesh in the slicer.");
        return Ok(report);
    }
    let mut edges = Vec::with_capacity(3 * count);
    let mut flat = 0;
    let mut six_volume = 0.0f64;
    let origin = model.bounds().centre();
    for part in &model.parts {
        for t in part.indices.chunks_exact(3) {
            if t.iter().any(|&i| i as usize >= part.positions.len()) {
                return Err("A triangle references a missing vertex. Repair the mesh before slicing.".into());
            }
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| part.positions[i as usize]);
            let cross = math::cross(math::sub(b, a), math::sub(c, a));
            if math::dot(cross, cross) == 0.0 {
                flat += 1;
                continue;
            }
            six_volume += math::dot(math::sub(a, origin), cross) as f64;
            let [a, b, c] = [a, b, c].map(vertex);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                edges.push((p.min(q), p.max(q), p < q));
            }
        }
    }
    edges.sort_unstable();
    let (mut open, mut crowded, mut flipped) = (0, 0, 0);
    for group in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        match group {
            [_] => open += 1,
            [a, b] if a.2 == b.2 => flipped += 1,
            [_, _] => {}
            _ => crowded += 1,
        }
    }
    let cc = six_volume.abs() / 6.0 * (model.unit_m as f64 * 100.0).powi(3);
    if (flat, open, crowded, flipped) == (0, 0, 0, 0) && cc.is_finite() && cc > 0.0 {
        report.volume = Some(cc);
        report.detail.push_str(&format!("\n{count} triangles. Paired edges. Enclosed volume about {cc:.2} cm³ before slicing."));
    } else {
        report.summary.push_str(" Check the mesh before printing.");
        report.detail.push_str(&format!("\n{open} open edges, {crowded} shared by too many faces, {flipped} winding conflicts, {flat} flat triangles. Check for holes and overlapping faces."));
    }
    Ok(report)
}

/// One continuous surface, from the underside up to the rim and down to
/// the inside floor. No intersecting solids for the slicer to repair.
pub fn tray([x, d, h]: [f32; 3]) -> Result<Model, String> {
    if ![x, d, h].iter().all(|n| (6.0..=BED).contains(n)) {
        return Err("Use outside dimensions from 6 to 256 mm. The walls and floor are 2 mm thick.".into());
    }
    let mut part = crate::mesh_io::Part::default();
    for (inset, y) in [(0., 0.), (0., h), (2., h), (2., 2.)] {
        let (a, b) = (x - inset, d - inset);
        part.positions.extend([[inset, y, inset], [a, y, inset], [a, y, b], [inset, y, b]]);
    }
    let mut quad = |a, b, c, d| part.indices.extend([a, b, c, a, c, d]);
    quad(0, 1, 2, 3);
    for ring in [0, 4, 8] {
        for i in 0..4 {
            let (a, b) = (ring + i, ring + (i + 1) % 4);
            quad(a, a + 4, b + 4, b);
        }
    }
    quad(12, 15, 14, 13);
    Ok(Model { name: "Parts tray".into(), parts: vec![part], unit_m: 0.001, ..Model::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_io::Part;

    fn box_model() -> Model {
        let v = [[0., 0., 0.], [20., 0., 0.], [20., 0., 30.], [0., 0., 30.], [0., 40., 0.], [20., 40., 0.], [20., 40., 30.], [0., 40., 30.]];
        let mut part = Part::default();
        for [a, b, c, d] in [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]] {
            for i in [a, b, c, a, c, d] {
                part.indices.push(part.positions.len() as u32);
                part.positions.push(v[i]);
            }
        }
        Model { parts: vec![part], unit_m: 0.001, ..Model::default() }
    }

    #[test]
    fn actual_stl_export_has_the_same_fit_volume_and_axis_order() {
        let mut model = box_model();
        model.parts[0].positions[0][0] = -0.0;
        let dir = std::env::temp_dir().join(format!("jai_fit_{}.stl", uuid::Uuid::new_v4()));
        crate::mesh_io::export_stl(&model, &dir, 1.0).unwrap();
        let exported = crate::mesh_io::load_stl(&std::fs::read(&dir).unwrap()).unwrap();
        std::fs::remove_file(dir).unwrap();
        for part in [&model, &exported] {
            let fit = inspect(part).unwrap();
            assert!(fit.placement.original.iter().zip([20., 30., 40.]).all(|(a, b)| (a - b).abs() < 0.001));
            assert!((fit.volume.unwrap() - 24.0).abs() < 0.001);
        }
        model.parts[0].indices.swap(0, 1);
        assert!(inspect(&model).unwrap().detail.contains("3 winding conflicts"));
        model.parts[0].indices.drain(..3);
        assert!(inspect(&model).unwrap().detail.contains("3 open edges"));
        model.parts[0].positions[0][0] = f32::NAN;
        assert!(inspect(&model).is_err());
    }

    #[test]
    fn a_parts_tray_is_one_closed_shell_with_an_open_top() {
        let model = tray([100., 60., 30.]).unwrap();
        let report = inspect(&model).unwrap();
        let cc = (100. * 60. * 30. - 96. * 56. * 28.) / 1000.;
        assert!((report.volume.unwrap() - cc).abs() < 0.001);
        assert_eq!(model.triangles(), 28);
        for dims in [[1., 20., 20.], [30., 300., 30.], [30., 20., f32::NAN]] {
            assert!(tray(dims).is_err());
        }
    }

    #[test]
    fn build_volume_includes_height_and_the_brim_is_optional() {
        assert!(fit([246., 246., 256.]).unwrap().detail.contains("as placed"));
        assert!(fit([256.; 3]).unwrap().summary.contains("fit at full size"));
        assert!(fit([256.; 3]).unwrap().detail.contains("96.0%"));
        assert!(fit([260.; 3]).unwrap().summary.contains("exceeds"));
        assert!(fit([300., 20., 20.]).unwrap().summary.contains("45 degrees"));
        assert!(fit([20., 20., 300.]).unwrap().summary.contains("front or back"));
        let p = fit([20., 20., 300.]).unwrap().placement;
        assert!(p.diagonal && p.axes[2] == 20. && p.footprint().iter().all(|n| (*n - 226.274).abs() < 0.001));
        assert!(!fit([256.; 3]).unwrap().placement.diagonal);
        for n in [f32::NAN, 0., -50., f32::INFINITY] {
            assert!(fit([20., n, 50.]).is_err());
        }
    }
}
