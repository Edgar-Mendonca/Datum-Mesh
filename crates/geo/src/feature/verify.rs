//! The first features' rows of the verification report (benchmark 60 in `datum-core`): solids
//! made by the window's commands through the feature timeline (`session::Session`), their
//! volumes, areas, centroids and moments of inertia against closed forms (boxes and cylinders
//! added and taken away, by the parallel-axis theorem; Pappus for a turn); every result valid;
//! the timeline's edit, suppress, rollback and undo coming back to the same solid; the lasting
//! names the same after a rebuild; the cuts the exact path cannot prove made by the general
//! Boolean (stage G5) instead, and what is still refused. Lengths in metres in the rows (the
//! commands are in mm).

use super::session::Session;
use crate::basics::{v3, Vec3};
use crate::brep::MassProps;
use crate::verify::Row;
use serde_json::{json, Value};
use std::f64::consts::PI;

const PA: &str = "Closed form: solids added and taken away, the parallel-axis theorem (Steiner)";
const PAP: &str = "Pappus's centroid theorems; the annular sector's centroid by integration";
const VAL: &str = "Mäntylä (1988), §§2.2, 10.3: closed, oriented, manifold, V − E + F − R = 2(S − H)";
const TL: &str = "The feature timeline: the same history replayed gives the same solid";
const NM: &str = "Lasting names: (feature, role), the same after a rebuild with other sizes";
const REF: &str = "Refused with the reason, not built wrong";
const BOOL: &str = "The general Boolean (stage G5) where the exact cut cannot be proven";
const HAND: &str = "Counted by hand";

/// Mass properties by closed form: volume, centroid, inertia about the centroid (unit density;
/// products with their minus signs, as `MassProps`).
#[derive(Clone, Copy)]
struct M {
    v: f64,
    c: Vec3,
    i: [[f64; 3]; 3],
}

fn boxm(o: Vec3, a: f64, b: f64, c: f64) -> M {
    let v = a * b * c;
    M { v, c: o + v3(a, b, c) * 0.5, i: [[v * (b * b + c * c) / 12.0, 0.0, 0.0], [0.0, v * (a * a + c * c) / 12.0, 0.0], [0.0, 0.0, v * (a * a + b * b) / 12.0]] }
}
/// A cylinder up z from its base centre.
fn cylz(o: Vec3, r: f64, h: f64) -> M {
    let v = PI * r * r * h;
    let t = v * (3.0 * r * r + h * h) / 12.0;
    M { v, c: o + v3(0.0, 0.0, h / 2.0), i: [[t, 0.0, 0.0], [0.0, t, 0.0], [0.0, 0.0, v * r * r / 2.0]] }
}
/// Parts added (+1) and taken away (−1).
fn sum(parts: &[(f64, M)]) -> M {
    let v: f64 = parts.iter().map(|(s, m)| s * m.v).sum();
    let c = parts.iter().fold(Vec3::ZERO, |a, (s, m)| a + m.c * (s * m.v)) / v;
    let mut i = [[0.0; 3]; 3];
    for (s, m) in parts {
        let d = m.c - c;
        let dd = [d.x, d.y, d.z];
        for (r, row) in i.iter_mut().enumerate() {
            for (k, x) in row.iter_mut().enumerate() {
                let steiner = if r == k { d.dot(d) } else { 0.0 } - dd[r] * dd[k];
                *x += s * (m.i[r][k] + m.v * steiner);
            }
        }
    }
    M { v, c, i }
}

fn run(s: &mut Session, script: &[(&str, Value)]) -> Result<(), String> {
    for (id, p) in script {
        s.run(id, p).map_err(|e| format!("{id}: {e}"))?;
    }
    Ok(())
}
fn plate_script() -> Vec<(&'static str, Value)> {
    vec![
        ("sketch.create", json!({"plane": "XY"})),
        ("sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]})),
        ("sketch.circle.center", json!({"center": [60, 25], "radius": 8})),
        ("sketch.finish", json!({})),
        ("solid.extrude", json!({"distance": 10.0, "direction": "positive"})),
        ("solid.hole", json!({"position": [20, 25, 10], "diameter": 6})),
        ("solid.hole", json!({"position": [20, 10, 10], "diameter": 6, "depth": 4})),
    ]
}
fn mass(s: &Session, k: usize) -> Option<MassProps> {
    s.bodies().get(k).and_then(|b| b.solid.mass())
}
fn names(s: &Session) -> Vec<String> {
    let mut v: Vec<String> = s.bodies().iter().flat_map(|b| {
        let (f, e) = b.solid.names();
        f.into_iter().chain(e).map(|n| format!("{}/{n}", b.name)).collect::<Vec<_>>()
    }).collect();
    v.sort();
    v
}
fn yes(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

pub fn feature_verification() -> Vec<Row> {
    let mut v: Vec<Row> = vec![];
    let mut valid = (0usize, 0usize);
    let mut row = |name: &'static str, quantity: &'static str, kind: &'static str, expected: f64, got: f64, tolerance: f64, source: &'static str| v.push(Row { name, quantity, kind, expected, got, tolerance, source });
    let nan = f64::NAN;
    let mut props = |row: &mut dyn FnMut(&'static str, &'static str, &'static str, f64, f64, f64, &'static str), name: &'static str, s: &Session, want: M, area: Option<f64>, src: &'static str| {
        for b in s.bodies() {
            valid.1 += 1;
            if b.solid.check().is_empty() {
                valid.0 += 1;
            }
        }
        let m = mass(s, 0);
        let g = |f: &dyn Fn(&MassProps) -> f64| m.as_ref().map_or(nan, f);
        row(name, "Volume (m³)", "vol", want.v, g(&|m| m.volume), 1e-9, src);
        if let Some(a) = area {
            row(name, "Area (m²)", "area", a, g(&|m| m.area), 1e-9, src);
        }
        for (k, q) in [(0, "Centroid x (m)"), (1, "Centroid y (m)"), (2, "Centroid z (m)")] {
            let w = [want.c.x, want.c.y, want.c.z][k];
            if w.abs() > 1e-6 {
                row(name, q, "len", w, g(&|m| [m.centroid.x, m.centroid.y, m.centroid.z][k]), 1e-9, src);
            }
        }
        for (k, q) in [(0, "Ixx about the centroid (m⁵)"), (1, "Iyy about the centroid (m⁵)"), (2, "Izz about the centroid (m⁵)")] {
            row(name, q, "ratio", want.i[k][k], g(&|m| m.inertia[k][k]), 1e-9, src);
        }
    };

    // 1. The bracket's plate with three holes: Ø16 through (in the sketch), Ø6 drilled through,
    // Ø6 × 4 blind.
    let mut s = Session::new();
    let ok = run(&mut s, &plate_script()).is_ok();
    let h = 0.01;
    let plate = sum(&[(1.0, boxm(Vec3::ZERO, 0.08, 0.05, h)), (-1.0, cylz(v3(0.06, 0.025, 0.0), 0.008, h)), (-1.0, cylz(v3(0.02, 0.025, 0.0), 0.003, h)), (-1.0, cylz(v3(0.02, 0.01, 0.006), 0.003, 0.004))]);
    let area = 2.0 * (0.08 * 0.05 + 0.08 * h + 0.05 * h) - 2.0 * PI * (0.008f64.powi(2) + 0.003f64.powi(2)) + 2.0 * PI * (0.008 + 0.003) * h + 2.0 * PI * 0.003 * 0.004;
    row("Plate 80 × 50 × 10 mm, a Ø16 hole in the sketch, Ø6 drilled through and Ø6 × 4 blind", "Built by the window's commands (1 = yes)", "ratio", 1.0, yes(ok), 0.0, TL);
    props(&mut row, "Plate 80 × 50 × 10 mm, a Ø16 hole in the sketch, Ø6 drilled through and Ø6 × 4 blind", &s, plate, Some(area), PA);
    let c = s.bodies().first().map(|b| b.solid.counts());
    row("Plate 80 × 50 × 10 mm, a Ø16 hole in the sketch, Ø6 drilled through and Ø6 × 4 blind", "Faces: 6 of the plate, 1 hole, 1 drilled wall, 1 wall and 1 floor", "ratio", 10.0, c.map_or(nan, |c| c.f as f64), 0.0, HAND);
    row("Plate 80 × 50 × 10 mm, a Ø16 hole in the sketch, Ø6 drilled through and Ø6 × 4 blind", "Genus H (two holes through)", "ratio", 2.0, c.and_then(|c| c.genus()).map_or(nan, |g| g as f64), 0.0, HAND);

    // 2. The timeline on that plate.
    let names0 = names(&s);
    let thick = |t: f64| sum(&[(1.0, boxm(Vec3::ZERO, 0.08, 0.05, t)), (-1.0, cylz(v3(0.06, 0.025, 0.0), 0.008, t)), (-1.0, cylz(v3(0.02, 0.025, 0.0), 0.003, t)), (-1.0, cylz(v3(0.02, 0.01, t - 0.004), 0.003, 0.004))]);
    let vol = |s: &Session| mass(s, 0).map_or(nan, |m| m.volume);
    let _ = s.run("timeline.edit", &json!({"feature": 2, "set": {"extent.distance": "12"}}));
    row("Timeline: the plate made 12 mm thick (the holes follow)", "Volume (m³)", "vol", thick(0.012).v, vol(&s), 1e-9, PA);
    row("Timeline: the plate made 12 mm thick (the holes follow)", "Every face and edge keeps its name (1 = yes)", "ratio", 1.0, yes(names(&s) == names0), 0.0, NM);
    let _ = s.run("timeline.edit", &json!({"feature": 2, "set": {"extent.distance": "10"}}));
    row("Timeline: and back to 10 mm", "Volume (m³)", "vol", plate.v, vol(&s), 1e-12, TL);
    let _ = s.run("timeline.suppress", &json!({"feature": 3}));
    row("Timeline: the drilled hole suppressed", "Volume (m³)", "vol", plate.v + cylz(Vec3::ZERO, 0.003, h).v, vol(&s), 1e-9, PA);
    let _ = s.run("timeline.suppress", &json!({"feature": 3}));
    row("Timeline: and unsuppressed", "Volume (m³)", "vol", plate.v, vol(&s), 1e-12, TL);
    let _ = s.run("timeline.rollback", &json!({"position": 2}));
    row("Timeline: rolled back to the extrusion", "Volume (m³)", "vol", sum(&[(1.0, boxm(Vec3::ZERO, 0.08, 0.05, h)), (-1.0, cylz(v3(0.06, 0.025, 0.0), 0.008, h))]).v, vol(&s), 1e-9, PA);
    let _ = s.run("timeline.rollback", &json!({"position": "end"}));
    row("Timeline: rolled forward to the end", "Every face and edge as before (1 = yes)", "ratio", 1.0, yes(names(&s) == names0), 0.0, NM);
    let _ = s.run("edit.undo", &json!({}));
    let undone = vol(&s);
    let _ = s.run("edit.redo", &json!({}));
    row("Timeline: undo the roll forward, then redo it", "Volume after undo, rolled back (m³)", "vol", sum(&[(1.0, boxm(Vec3::ZERO, 0.08, 0.05, h)), (-1.0, cylz(v3(0.06, 0.025, 0.0), 0.008, h))]).v, undone, 1e-9, TL);
    row("Timeline: undo the roll forward, then redo it", "Volume after redo (m³)", "vol", plate.v, vol(&s), 1e-12, TL);
    let _ = s.run("timeline.rename", &json!({"feature": 2, "name": "Plate"}));
    row("Timeline: the extrusion renamed", "Names of faces and edges unchanged (1 = yes)", "ratio", 1.0, yes(names(&s) == names0), 0.0, NM);
    // Since G5 by the Boolean: a hole across the plate's edge, a blind hole deeper than the
    // plate; still refused: Combine with nothing to combine.
    let valid_all = |s: &Session| s.bodies().iter().all(|b| b.solid.check().is_empty());
    let across = s.run("solid.hole", &json!({"position": [79, 25, 10], "diameter": 6})).is_ok() && valid_all(&s);
    let deep = s.run("solid.hole", &json!({"position": [40, 40, 10], "diameter": 6, "depth": 20})).is_ok() && valid_all(&s);
    let (n0, v0) = (s.tl.features.len(), vol(&s));
    let combine = s.run("solid.combine", &json!({"target": "Body1", "tools": [], "operation": "cut"})).is_err() && s.tl.features.len() == n0 && vol(&s) == v0;
    row("Since G5: a hole across the plate's edge", "Made by the Boolean, valid (1 = yes)", "ratio", 1.0, yes(across), 0.0, BOOL);
    row("Since G5: a blind hole 20 mm deep in the 10 mm plate", "Made by the Boolean (out through the far face), valid (1 = yes)", "ratio", 1.0, yes(deep), 0.0, BOOL);
    row("Refused: Combine with no other solid", "Refused with the reason, the design unchanged (1 = yes)", "ratio", 1.0, yes(combine), 0.0, REF);

    // 3. A revolved shaft with a step, the full turn and half a turn.
    let shaft = vec![("sketch.create", json!({"plane": "XZ"})), ("sketch.line", json!({"points": [[0, 0], [20, 0], [20, -60], [12.5, -60], [12.5, -120], [0, -120], [0, 0]]})), ("sketch.finish", json!({}))];
    let mut s = Session::new();
    let ok = run(&mut s, &shaft).and_then(|_| s.run("solid.revolve", &json!({"axis": "y", "angle": 360})).map(|_| ())).is_ok();
    let full = sum(&[(1.0, cylz(Vec3::ZERO, 0.02, 0.06)), (1.0, cylz(v3(0.0, 0.0, 0.06), 0.0125, 0.06))]);
    let area = PI * 0.02f64.powi(2) * 2.0 + 2.0 * PI * 0.02 * 0.06 + 2.0 * PI * 0.0125 * 0.06;
    row("Shaft Ø40 × 60 then Ø25 × 60 mm, revolved a full turn", "Built by the window's commands (1 = yes)", "ratio", 1.0, yes(ok), 0.0, TL);
    props(&mut row, "Shaft Ø40 × 60 then Ø25 × 60 mm, revolved a full turn", &s, full, Some(area), PA);
    let mut s = Session::new();
    let _ = run(&mut s, &shaft).and_then(|_| s.run("solid.revolve", &json!({"axis": "y", "angle": 180})).map(|_| ()));
    let (r1, r2, l) = (0.02, 0.0125, 0.06);
    let vh = PI / 2.0 * (r1 * r1 + r2 * r2) * l;
    let yc = (PI / 2.0 * r1 * r1 * l * 4.0 * r1 / (3.0 * PI) + PI / 2.0 * r2 * r2 * l * 4.0 * r2 / (3.0 * PI)) / vh;
    let zc = (PI / 2.0 * r1 * r1 * l * 0.03 + PI / 2.0 * r2 * r2 * l * 0.09) / vh;
    let izz = PI * (r1.powi(4) + r2.powi(4)) * l / 4.0 - vh * yc * yc;
    let m = mass(&s, 0);
    let g = |f: &dyn Fn(&MassProps) -> f64| m.as_ref().map_or(nan, f);
    row("Half the shaft (turned 180°): the end faces meet along the axis", "Volume (m³)", "vol", vh, g(&|m| m.volume), 1e-9, PAP);
    row("Half the shaft (turned 180°): the end faces meet along the axis", "Centroid off the axis, Σ V 4r/3π / V (m)", "len", yc, g(&|m| m.centroid.y), 1e-9, PAP);
    row("Half the shaft (turned 180°): the end faces meet along the axis", "Centroid along the axis (m)", "len", zc, g(&|m| m.centroid.z), 1e-9, PAP);
    row("Half the shaft (turned 180°): the end faces meet along the axis", "Izz about the centroid, Σ π r⁴ l / 4 − V ȳ² (m⁵)", "ratio", izz, g(&|m| m.inertia[2][2]), 1e-9, PAP);
    let c = s.bodies().first().map(|b| b.solid.counts());
    row("Half the shaft (turned 180°): the end faces meet along the axis", "Faces: 2 ends, 2 discs, 2 half cylinders, 1 shoulder", "ratio", 7.0, c.map_or(nan, |c| c.f as f64), 0.0, HAND);

    // 4. A quarter of a tube: the annular sector's centroid.
    let mut s = Session::new();
    let _ = run(&mut s, &[("sketch.create", json!({"plane": "XY"})), ("sketch.rectangle.two_point", json!({"p0": [50, 0], "p1": [80, 100]})), ("sketch.finish", json!({})), ("solid.revolve", json!({"axis": "y", "angle": 90}))]);
    let (ri, ro, th) = (0.05, 0.08, PI / 2.0);
    let vq = th / 2.0 * (ro * ro - ri * ri) * 0.1;
    let rbar = 2.0 / 3.0 * (ro.powi(3) - ri.powi(3)) / (ro * ro - ri * ri) * (th / 2.0).sin() / (th / 2.0);
    let m = mass(&s, 0);
    let g = |f: &dyn Fn(&MassProps) -> f64| m.as_ref().map_or(nan, f);
    row("A quarter of a tube r 50–80 mm, 100 mm long (a 90° turn)", "Volume, θ/2 (R² − r²) h (m³)", "vol", vq, g(&|m| m.volume), 1e-9, PAP);
    row("A quarter of a tube r 50–80 mm, 100 mm long (a 90° turn)", "Centroid x, r̄ cos 45° (m)", "len", rbar * (th / 2.0).cos(), g(&|m| m.centroid.x), 1e-9, PAP);
    row("A quarter of a tube r 50–80 mm, 100 mm long (a 90° turn)", "Centroid z, r̄ sin 45° (m)", "len", rbar * (th / 2.0).sin(), g(&|m| m.centroid.z), 1e-9, PAP);

    // 5. Patterned holes: a row of four drilled holes, six round a circle.
    let mut s = Session::new();
    let ok = run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 100, "width": 60, "height": 10})), ("solid.hole", json!({"position": [15, 30, 10], "diameter": 10})), ("solid.pattern.rectangular", json!({"features": [2], "dir1": [1, 0, 0], "count1": 4, "spacing1": 20}))]).is_ok();
    let mut parts = vec![(1.0, boxm(Vec3::ZERO, 0.1, 0.06, 0.01))];
    for k in 0..4 {
        parts.push((-1.0, cylz(v3(0.015 + 0.02 * k as f64, 0.03, 0.0), 0.005, 0.01)));
    }
    let area = 2.0 * (0.1 * 0.06 + 0.1 * 0.01 + 0.06 * 0.01) + 4.0 * (2.0 * PI * 0.005 * 0.01 - 2.0 * PI * 0.005f64.powi(2));
    row("Plate 100 × 60 × 10 mm, a Ø10 hole patterned 4 × 20 mm", "Built by the window's commands (1 = yes)", "ratio", 1.0, yes(ok), 0.0, TL);
    props(&mut row, "Plate 100 × 60 × 10 mm, a Ø10 hole patterned 4 × 20 mm", &s, sum(&parts), Some(area), PA);
    let n = s.bodies().first().map_or(0, |b| b.solid.face_ids().filter(|&f| b.solid.f(f).name.role.starts_with("bore:side:0")).count());
    row("Plate 100 × 60 × 10 mm, a Ø10 hole patterned 4 × 20 mm", "Hole walls, each named (the copies \"@F3.k\")", "ratio", 4.0, n as f64, 0.0, HAND);
    let mut s = Session::new();
    let _ = run(&mut s, &[("solid.cylinder", json!({"base": [0, 0, 0], "radius": 50, "height": 10})), ("solid.hole", json!({"position": [30, 0, 10], "diameter": 10})), ("solid.pattern.circular", json!({"features": [2], "axis": "Z", "count": 6, "angle": 360}))]);
    let mut parts = vec![(1.0, cylz(Vec3::ZERO, 0.05, 0.01))];
    for k in 0..6 {
        let a = PI / 3.0 * k as f64;
        parts.push((-1.0, cylz(v3(0.03 * a.cos(), 0.03 * a.sin(), 0.0), 0.005, 0.01)));
    }
    props(&mut row, "Disc Ø100 × 10 mm, a Ø10 hole patterned 6 round its axis at r 30 mm", &s, sum(&parts), None, PA);

    // 6. A mirrored bracket: an L joined to its mirror image makes a ⊥.
    let mut s = Session::new();
    let ok = run(&mut s, &[("sketch.create", json!({"plane": "XY"})), ("sketch.line", json!({"points": [[0, 0], [40, 0], [40, 10], [10, 10], [10, 30], [0, 30], [0, 0]]})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 20.0, "direction": "positive"})), ("solid.mirror", json!({"bodies": ["Body1"], "plane": "YZ", "combine": true}))]).is_ok();
    let t = sum(&[(1.0, boxm(v3(-0.04, 0.0, 0.0), 0.08, 0.01, 0.02)), (1.0, boxm(v3(-0.01, 0.01, 0.0), 0.02, 0.02, 0.02))]);
    let area = 2.0 * (0.08 * 0.01 + 0.02 * 0.02) + 0.02 * (0.08 + 0.01 * 2.0 + 0.06 + 0.02 * 2.0 + 0.02);
    row("An L 40 × 30 mm, 20 deep, mirrored in YZ and joined: a ⊥", "Built by the window's commands (1 = yes)", "ratio", 1.0, yes(ok), 0.0, TL);
    props(&mut row, "An L 40 × 30 mm, 20 deep, mirrored in YZ and joined: a ⊥", &s, t, Some(area), PA);
    let c = s.bodies().first().map(|b| b.solid.counts());
    row("An L 40 × 30 mm, 20 deep, mirrored in YZ and joined: a ⊥", "Faces once the faces on one plane are merged", "ratio", 10.0, c.map_or(nan, |c| c.f as f64), 0.0, HAND);
    row("An L 40 × 30 mm, 20 deep, mirrored in YZ and joined: a ⊥", "Edges once the corners in one line are taken away", "ratio", 24.0, c.map_or(nan, |c| c.e as f64), 0.0, HAND);
    row("An L 40 × 30 mm, 20 deep, mirrored in YZ and joined: a ⊥", "Vertices", "ratio", 16.0, c.map_or(nan, |c| c.v as f64), 0.0, HAND);

    // 7. A pocket cut from a sketch on the top face, and a counterbored hole.
    let mut s = Session::new();
    let ok = run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 100, "width": 80, "height": 30})), ("sketch.create", json!({"plane": {"face": [50, 40, 30], "body": "Body1"}})), ("sketch.rectangle.two_point", json!({"p0": [30, 30], "p1": [70, 50]})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "negative", "operation": "cut"})), ("solid.hole", json!({"position": [15, 15, 30], "diameter": 6, "counterbore_diameter": 12, "counterbore_depth": 5}))]).is_ok();
    let p = sum(&[(1.0, boxm(Vec3::ZERO, 0.1, 0.08, 0.03)), (-1.0, boxm(v3(0.03, 0.03, 0.02), 0.04, 0.02, 0.01)), (-1.0, cylz(v3(0.015, 0.015, 0.025), 0.006, 0.005)), (-1.0, cylz(v3(0.015, 0.015, 0.0), 0.003, 0.025))]);
    let area = 2.0 * (0.1 * 0.08 + 0.1 * 0.03 + 0.08 * 0.03) + 2.0 * (0.04 + 0.02) * 0.01 + 2.0 * PI * 0.006 * 0.005 + 2.0 * PI * 0.003 * 0.025 - 2.0 * PI * 0.003f64.powi(2);
    row("Block 100 × 80 × 30 mm, a pocket 40 × 20 × 10 cut from its top, a Ø6 hole counterbored Ø12 × 5", "Built by the window's commands (1 = yes)", "ratio", 1.0, yes(ok), 0.0, TL);
    props(&mut row, "Block 100 × 80 × 30 mm, a pocket 40 × 20 × 10 cut from its top, a Ø6 hole counterbored Ø12 × 5", &s, p, Some(area), PA);

    // 8. Extrusions both ways, on a plane set off the floor.
    for (name, dir, want_z) in [("A Ø20 circle on a plane 50 mm up, extruded 40 mm both ways evenly", json!({"distance": 40.0, "direction": "symmetric"}), 0.05), ("…and 30 mm up, 10 mm down from that plane", json!({"distance": 30.0, "distance2": 10.0}), 0.06)] {
        let mut s = Session::new();
        let mut cmd = dir.clone();
        cmd["sketch"] = json!(2);
        let _ = run(&mut s, &[("construct.plane.offset", json!({"base": "XY", "offset": 50, "name": "Level"})), ("sketch.create", json!({"plane": "Level"})), ("sketch.circle.center", json!({"center": [0, 0], "radius": 10})), ("sketch.finish", json!({})), ("solid.extrude", cmd)]);
        let m = mass(&s, 0);
        row(name, "Volume (m³)", "vol", PI * 1e-4 * 0.04, m.as_ref().map_or(nan, |m| m.volume), 1e-9, PA);
        row(name, "Centroid z (m)", "len", want_z, m.as_ref().map_or(nan, |m| m.centroid.z), 1e-9, PA);
    }

    // 9. Moved and turned, mirrored as a copy.
    let mut s = Session::new();
    let _ = run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.move", json!({"bodies": ["Body1"], "translate": [5, 0, 0], "axis": [0, 0, 1], "angle": 90}))]);
    let b = boxm(Vec3::ZERO, 0.04, 0.03, 0.02);
    let m = mass(&s, 0);
    let g = |f: &dyn Fn(&MassProps) -> f64| m.as_ref().map_or(nan, f);
    row("Box 40 × 30 × 20 mm turned 90° about Z, then moved 5 mm along X", "Centroid x: −15 + 5 mm (m)", "len", -0.01, g(&|m| m.centroid.x), 1e-9, PA);
    row("Box 40 × 30 × 20 mm turned 90° about Z, then moved 5 mm along X", "Ixx after the turn = Iyy before (m⁵)", "ratio", b.i[1][1], g(&|m| m.inertia[0][0]), 1e-9, PA);
    let _ = s.run("solid.mirror", &json!({"bodies": ["Body1"], "plane": "YZ"}));
    let m2 = mass(&s, 1);
    row("…and mirrored in YZ as a copy", "Copy's centroid x (m)", "len", 0.01, m2.as_ref().map_or(nan, |m| m.centroid.x), 1e-9, PA);
    row("…and mirrored in YZ as a copy", "Copy's volume (m³)", "vol", b.v, m2.as_ref().map_or(nan, |m| m.volume), 1e-9, PA);

    // 10. Construction planes: through three points, at an angle.
    let mut s = Session::new();
    let _ = run(&mut s, &[("construct.plane.three_points", json!({"points": [[0, 0, 10], [10, 0, 10], [0, 10, 20]], "name": "Slope"})), ("construct.plane.angle", json!({"base": "XY", "axis": "x", "angle": 30, "name": "Tilt"}))]);
    let pl = |n: &str| s.tl.built.planes.iter().find(|p| p.0 == n).map(|p| p.1);
    row("A plane through (0, 0, 10), (10, 0, 10) and (0, 10, 20) mm", "Angle of its normal from Z (rad)", "rad", PI / 4.0, pl("Slope").map_or(nan, |f| f.z.angle(Vec3::Z)), 1e-12, HAND);
    row("A plane at 30° to XY about its x axis", "Angle of its normal from Z (rad)", "rad", PI / 6.0, pl("Tilt").map_or(nan, |f| f.z.angle(Vec3::Z)), 1e-12, HAND);

    let (n_ok, n_all) = valid;
    row("Every solid of this benchmark", "Valid by the checker (each solid measured in full above)", "ratio", n_all as f64, n_ok as f64, 0.0, VAL);
    v
}
