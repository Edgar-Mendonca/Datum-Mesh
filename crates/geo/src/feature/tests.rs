use super::sweep::{sweep, Path};
use crate::basics::{v2, v3, Frame, Vec2};
use crate::brep::build::Profile;
use crate::brep::Solid;
use crate::sketch::{regions, Region, Sketch};
use std::f64::consts::PI;

pub(crate) fn poly(p: &[Vec2]) -> Region {
    let mut sk = Sketch::new();
    for i in 0..p.len() {
        sk.line(p[i], p[(i + 1) % p.len()]);
    }
    regions(&sk).into_iter().find(|x| x.material).unwrap()
}

fn ok(s: &Solid) -> f64 {
    assert!(s.check().is_empty(), "{:?}", s.check());
    s.mass().unwrap().volume
}

#[test]
fn sweeps_along_a_line_and_about_an_axis() {
    let f = Frame::WORLD;
    let r = poly(&[v2(0.0, 0.0), v2(0.1, 0.0), v2(0.1, 0.05), v2(0.0, 0.05)]);
    let p = Profile::from_region(&f, &r).unwrap();
    for d in [v3(0.0, 0.0, 0.02), v3(0.0, 0.0, -0.02)] {
        let s = sweep(&p, &Path::Line(d), "e", "start", "end").unwrap_or_else(|e| panic!("{d:?}: {e}"));
        assert!((ok(&s) - 1e-4).abs() < 1e-15, "{d:?}");
    }
    // A quarter of a tube.
    let r = poly(&[v2(0.05, 0.0), v2(0.08, 0.0), v2(0.08, 0.1), v2(0.05, 0.1)]);
    let p = Profile::from_region(&f, &r).unwrap();
    let ax = Frame { o: v3(0.0, 0.0, 0.0), x: v3(1.0, 0.0, 0.0), y: v3(0.0, 0.0, -1.0), z: v3(0.0, 1.0, 0.0) };
    for a in [PI / 2.0, 1.0, 1.5 * PI, -PI / 3.0] {
        let axis = if a > 0.0 { ax } else { Frame { z: -ax.z, y: -ax.y, ..ax } };
        let s = sweep(&p, &Path::Turn { axis, angle: a.abs() }, "r", "start", "end").unwrap();
        let want = a.abs() / 2.0 * (0.0064 - 0.0025) * 0.1;
        assert!((ok(&s) - want).abs() < 1e-12 * want.max(1.0) + 1e-14, "{a}: {} against {want}", ok(&s));
    }
    // Half a stepped shaft: the start and end faces meet along the axis.
    let r = poly(&[v2(0.0, 0.0), v2(0.02, 0.0), v2(0.02, 0.06), v2(0.0125, 0.06), v2(0.0125, 0.12), v2(0.0, 0.12)]);
    let p = Profile::from_region(&f, &r).unwrap();
    let s = sweep(&p, &Path::Turn { axis: ax, angle: PI }, "r", "start", "end").unwrap();
    let want = PI / 2.0 * (0.0004 * 0.06 + 0.0125f64.powi(2) * 0.06);
    assert!((ok(&s) - want).abs() < 1e-12, "{} against {want}", ok(&s));
}

pub(crate) fn circle_profile(f: &Frame, c: crate::basics::Point3, r: f64, tag: &str) -> Profile {
    use crate::brep::build::ProfilePiece;
    use crate::brep::CurveGeom;
    let fr = Frame { o: c, ..*f };
    Profile { frame: fr, loops: vec![vec![ProfilePiece { curve: CurveGeom::Circle(crate::curve::Circle { frame: fr, r, t0: 0.0, t1: 2.0 * PI }), tag: tag.into() }]] }
}

#[test]
fn holes_and_pockets_by_euler_operators() {
    use super::cut::{cut, face_under, Depth};
    let f = Frame::WORLD;
    let plate = crate::brep::build::cuboid(&f, 0.08, 0.05, 0.01, "box1").unwrap();
    let v0 = 0.08 * 0.05 * 0.01;
    let top = plate.face_named("+Z").unwrap();
    let r = 0.008;
    let p = circle_profile(&f, v3(0.06, 0.025, 0.01), r, "wall");
    assert_eq!(face_under(&plate, &p), Some(top));
    let through = cut(&plate, top, &p, Depth::Through, "hole1", "floor").unwrap();
    assert!((ok(&through) - (v0 - PI * r * r * 0.01)).abs() < 1e-15, "{}", ok(&through));
    assert_eq!(through.counts().genus(), Some(1));
    let blind = cut(&plate, top, &p, Depth::Blind(0.004), "hole1", "floor").unwrap();
    assert!((ok(&blind) - (v0 - PI * r * r * 0.004)).abs() < 1e-15);
    // A counterbore: a pocket, then a through hole from its floor.
    let fl = blind.face_named("floor").unwrap();
    let q = circle_profile(&f, v3(0.06, 0.025, 0.006), 0.004, "wall");
    let cb = cut(&blind, fl, &q, Depth::Through, "hole2", "floor").unwrap();
    assert!((ok(&cb) - (v0 - PI * r * r * 0.004 - PI * 0.004f64.powi(2) * 0.006)).abs() < 1e-15);
    // A square pocket from the bottom.
    let bot = plate.face_named("-Z").unwrap();
    let sq = Profile::polygon(&f, &[v2(0.01, 0.01), v2(0.03, 0.01), v2(0.03, 0.04), v2(0.01, 0.04)], &["a", "b", "c", "d"]);
    let pk = cut(&plate, bot, &sq, Depth::Blind(0.005), "pocket1", "floor").unwrap();
    assert!((ok(&pk) - (v0 - 0.02 * 0.03 * 0.005)).abs() < 1e-15);
    // Refused: across an edge, too deep for a pocket, an island.
    let off = circle_profile(&f, v3(0.078, 0.025, 0.01), r, "wall");
    assert!(cut(&plate, top, &off, Depth::Through, "h", "floor").is_err());
    assert!(cut(&plate, top, &p, Depth::Blind(0.02), "h", "floor").unwrap_err().contains("Booleans"));
    assert!(cut(&through, through.face_named("+Z").unwrap(), &circle_profile(&f, v3(0.06, 0.025, 0.01), 0.004, "w"), Depth::Through, "h", "floor").is_err());
}

#[test]
fn round_loops_sweep_as_one_face_with_a_seam() {
    let f = Frame::WORLD;
    let mut sk = Sketch::new();
    sk.circle(v2(0.0, 0.0), 0.02);
    sk.circle(v2(0.0, 0.0), 0.018);
    let r = regions(&sk).into_iter().find(|x| x.material).unwrap();
    let p = super::profile::region_profile(&f, &r, &|k| format!("c{}", k + 1)).unwrap();
    let s = sweep(&p, &Path::Line(v3(0.0, 0.0, 0.06)), "F2", "start", "top").unwrap();
    let want = PI * (0.0004 - 0.000324) * 0.06;
    assert!((ok(&s) - want).abs() < 1e-14, "{} {want}", ok(&s));
    let c = s.counts();
    assert_eq!((c.v, c.e, c.f), (4, 6, 4));
    // The bracket: a plate with a round hole, 7 faces, 15 edges, 10 vertices.
    let mut sk = Sketch::new();
    let q = [v2(0.0, 0.0), v2(0.08, 0.0), v2(0.08, 0.05), v2(0.0, 0.05)];
    for i in 0..4 {
        sk.line(q[i], q[(i + 1) % 4]);
    }
    sk.circle(v2(0.06, 0.025), 0.008);
    let r = regions(&sk).into_iter().find(|x| x.material && !x.holes.is_empty()).unwrap();
    let s = sweep(&super::profile::region_profile(&f, &r, &|k| format!("l{}", k + 1)).unwrap(), &Path::Line(v3(0.0, 0.0, 0.01)), "F2", "start", "top").unwrap();
    assert!((ok(&s) - (0.08 * 0.05 * 0.01 - PI * 0.008f64.powi(2) * 0.01)).abs() < 1e-15);
    let c = s.counts();
    assert_eq!((c.v, c.e, c.f), (10, 15, 7));
    // A hole cut by one round piece: three edges more, one face.
    let top = s.face_named("top").unwrap();
    let h = super::cut::cut(&s, top, &circle_profile(&f, v3(0.02, 0.025, 0.01), 0.003, "bore:side:0"), super::cut::Depth::Through, "F3", "bore:base").unwrap();
    let c2 = h.counts();
    assert_eq!((c2.e, c2.f), (18, 8));
    let b = super::cut::cut(&h, h.face_named("top").unwrap(), &circle_profile(&f, v3(0.02, 0.01, 0.01), 0.003, "bore:side:0"), super::cut::Depth::Blind(0.004), "F4", "bore:base").unwrap();
    let c3 = b.counts();
    assert_eq!((c3.e, c3.f), (21, 10));
    assert!((ok(&b) - (ok(&s) - PI * 9e-6 * 0.014)).abs() < 1e-15);
}

fn names(s: &super::session::Session, body: usize) -> Vec<String> {
    let mut v: Vec<String> = s.scene()["bodies"][body]["names"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    v.sort();
    v
}
fn vol(s: &super::session::Session, body: usize) -> f64 {
    s.measure()["bodies"][body]["volume_mm3"].as_f64().unwrap()
}

#[test]
fn the_window_commands_build_the_examples() {
    use serde_json::json;
    let run = |s: &mut super::session::Session, id: &str, p: serde_json::Value| s.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    // The bracket.
    let mut s = super::session::Session::new();
    run(&mut s, "sketch.create", json!({"plane": "XY"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]}));
    run(&mut s, "sketch.circle.center", json!({"center": [60, 25], "radius": 8}));
    run(&mut s, "sketch.finish", json!({}));
    let r = run(&mut s, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
    assert_eq!(r["feature"], 2);
    assert!((vol(&s, 0) - 37989.380701472866).abs() < 1e-6, "{}", vol(&s, 0));
    assert_eq!(names(&s, 0), ["F2:side:c1", "F2:side:l1", "F2:side:l2", "F2:side:l3", "F2:side:l4", "F2:start", "F2:top"]);
    run(&mut s, "solid.hole", json!({"position": [20, 25, 10], "diameter": 6}));
    run(&mut s, "solid.hole", json!({"position": [20, 10, 10], "diameter": 6, "depth": 4}));
    assert!(names(&s, 0).contains(&"F3:bore:side:0".to_string()) && names(&s, 0).contains(&"F4:bore:base".to_string()));
    assert!((vol(&s, 0) - (37989.380701472866 - 9.0 * PI * 14.0)).abs() < 1e-6);
    // Edit the plate's thickness: the holes follow, the names stay.
    let before = names(&s, 0);
    run(&mut s, "timeline.edit", json!({"feature": 2, "set": {"extent.distance": "12"}}));
    assert_eq!(names(&s, 0), before);
    assert!((vol(&s, 0) - (40000.0 * 1.2 - 64.0 * PI * 12.0 - 9.0 * PI * 16.0)).abs() < 1e-6, "{}", vol(&s, 0));
    run(&mut s, "timeline.suppress", json!({"feature": 3}));
    assert!((vol(&s, 0) - (40000.0 * 1.2 - 64.0 * PI * 12.0 - 9.0 * PI * 4.0)).abs() < 1e-6);
    run(&mut s, "timeline.suppress", json!({"feature": 3}));
    run(&mut s, "timeline.rollback", json!({"position": 2}));
    assert_eq!(names(&s, 0).len(), 7);
    run(&mut s, "timeline.rollback", json!({"position": "end"}));
    assert_eq!(names(&s, 0), before);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(names(&s, 0).len(), 7);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(names(&s, 0), before);
    // The shaft.
    let mut s = super::session::Session::new();
    run(&mut s, "sketch.create", json!({"plane": "XZ"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [20, 0], [20, -60], [12.5, -60], [12.5, -120], [0, -120], [0, 0]]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.revolve", json!({"axis": "y", "angle": 360}));
    assert!((vol(&s, 0) - 104850.65481413505).abs() < 1e-6, "{}", vol(&s, 0));
    assert_eq!(names(&s, 0), ["F2:side:l1", "F2:side:l2", "F2:side:l3", "F2:side:l4", "F2:side:l5"]);
    let bb = &s.measure()["bodies"][0]["bbox"];
    assert!((bb["max"][2].as_f64().unwrap() - 120.0).abs() < 1e-9, "{bb}");
}

#[test]
fn every_row_of_the_report_passes() {
    let rows = super::verify::feature_verification();
    let mut bad = vec![];
    for r in &rows {
        eprintln!("{:<70} | {:<55} | {:>14.6e} {:>14.6e} err {:.1e} {}", r.name, r.quantity, r.expected, r.got, r.error(), if r.pass() { "" } else { "FAIL" });
        if !r.pass() {
            bad.push(format!("{}: {} gave {} against {}", r.name, r.quantity, r.got, r.expected));
        }
    }
    eprintln!("{} rows", rows.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
