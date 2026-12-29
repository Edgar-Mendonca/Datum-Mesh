use super::*;
use crate::basics::v2;
use std::f64::consts::PI;

fn close(a: f64, b: f64, t: f64) -> bool {
    (a - b).abs() <= t * (1.0 + b.abs())
}

#[test]
fn a_line_dimensioned_moves_least() {
    // A level line and an upright one from its end; the first given length 50: the ends move
    // as little as they can (the corner carries the upright line with it).
    let mut sk = Sketch::new();
    let m = sk.polyline(&[v2(10.0, 10.0), v2(40.0, 10.0), v2(40.0, 30.0)], false);
    let (l1, l2) = (m.curves[0], m.curves[1]);
    sk.constrain(Kind::Horizontal(l1));
    sk.constrain(Kind::Vertical(l2));
    let r = sk.solve();
    assert_eq!(r.dof, 4);
    let (a, b) = (m.points[0], m.points[1]);
    sk.constrain(Kind::Distance(a, b, 50.0));
    let r = sk.solve();
    assert!(r.converged && r.dof == 3, "{r:?}");
    assert!(close(sk.pt(a).x, -10.0 / 3.0, 1e-9) && close(sk.pt(b).x, 140.0 / 3.0, 1e-9), "{:?} {:?}", sk.pt(a), sk.pt(b));
}

#[test]
fn triangle_by_three_lengths() {
    let mut sk = Sketch::new();
    let m = sk.polyline(&[v2(0.0, 0.0), v2(4.0, 0.2), v2(1.0, 2.5), v2(0.0, 0.0)], false);
    let p = &m.points;
    // Close it: the last point onto the first.
    sk.constrain(Kind::Coincident(p[0], p[3]));
    sk.constrain(Kind::Fix(Ent::P(p[0]), vec![(sk.points[p[0]], 0.0), (sk.points[p[0]] + 1, 0.0)]));
    sk.constrain(Kind::Horizontal(m.curves[0]));
    sk.constrain(Kind::Distance(p[0], p[1], 4.0));
    sk.constrain(Kind::Distance(p[1], p[2], 3.0));
    sk.constrain(Kind::Distance(p[2], p[3], 2.0));
    let r = sk.solve_plain();
    assert!(r.converged && r.dof == 0 && r.failing.is_empty(), "{r:?}");
    // Law of cosines: the angle at p0 between sides 4 and 2 opposite 3.
    let cosa: f64 = (16.0 + 4.0 - 9.0) / 16.0;
    let q = sk.pt(p[2]);
    assert!(close(q.x, 2.0 * cosa, 1e-10) && close(q.y, 2.0 * (1.0 - cosa * cosa).sqrt(), 1e-10), "{q:?}");
    assert!(r.history.len() >= 3);
}

#[test]
fn over_defined_is_named() {
    let mut sk = Sketch::new();
    let m = sk.rect_two_point(v2(0.0, 0.0), v2(3.0, 2.0), false);
    let p = m.points.clone();
    sk.constrain(Kind::Distance(p[0], p[1], 3.0));
    sk.constrain(Kind::Distance(p[3], p[2], 4.0));
    let r = sk.solve();
    assert_eq!(r.failing.len(), 1, "{r:?}");
    assert!(!r.conflicts[0].1.is_empty());
}

#[test]
fn fillet_and_regions() {
    let mut sk = Sketch::new();
    let m = sk.rect_two_point(v2(10.0, 10.0), v2(50.0, 30.0), false);
    let f = sk.fillet(m.curves[0], m.curves[1], 5.0).unwrap();
    assert!((sk.pt(f.points[0]) - v2(45.0, 10.0)).norm() < 1e-9);
    assert!((sk.pt(f.points[1]) - v2(50.0, 15.0)).norm() < 1e-9);
    assert!((sk.pt(f.points[2]) - v2(45.0, 15.0)).norm() < 1e-9);
    let rs = regions(&sk);
    assert_eq!(rs.len(), 1);
    assert!(close(rs[0].area, 800.0 - 25.0 + 25.0 * PI / 4.0, 1e-12), "{}", rs[0].area);
    sk.circle_at(v2(20.0, 20.0), 3.0, false).unwrap();
    let rs = regions(&sk);
    assert_eq!(rs.len(), 2);
    let outer = rs.iter().find(|r| r.material).unwrap();
    assert!(close(outer.area, 800.0 - 25.0 + 25.0 * PI / 4.0 - 9.0 * PI, 1e-12));
    assert_eq!(rs.iter().filter(|r| !r.material).count(), 1);
}

#[test]
fn every_benchmark_row_passes() {
    let rows = crate::sketch_verification();
    let mut bad = vec![];
    for r in &rows {
        eprintln!("{:<90} {:<70} {:>22.15} {:>22.15} {:.1e}", r.name, r.quantity, r.expected, r.got, r.error());
        if !r.pass() {
            bad.push(format!("{} / {}: {} against {}", r.name, r.quantity, r.got, r.expected));
        }
    }
    eprintln!("{} rows", rows.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}


#[test]
fn the_window_commands_run() {
    use serde_json::json;
    let mut s = adapter::Session::new();
    let steps = [
        ("sketch.create", json!({"plane": "XY"})),
        ("sketch.rectangle.two_point", json!({"p0": [0.0, 0.0], "p1": [40.0, 20.0]})),
        ("sketch.circle.center", json!({"center": [20.0, 10.0], "radius": 5.0})),
        ("sketch.dimension", json!({"entities": ["c1"]})),
        ("sketch.dimension", json!({"entities": ["l1"], "value": 60.0})),
        ("sketch.dimension", json!({"entities": ["l2"], "value": 30.0})),
        ("sketch.fillet", json!({"a": "l2", "b": "l3", "radius": 4.0})),
        ("sketch.constraint.horizontal_vertical", json!({"line": "l1"})),
        ("sketch.drag", json!({"entity": "c1.center", "from": [20.0, 10.0], "to": [25.0, 12.0], "live": true})),
        ("sketch.drag_end", json!({})),
        ("sketch.toggle_driven", json!({"constraint": "k6"})),
        ("sketch.inspect", json!({})),
        ("sketch.finish", json!({})),
    ];
    for (id, p) in &steps {
        s.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let v = s.scene();
    let sk = &v["sketches"][0];
    assert_eq!(sk["profiles"], 2, "{sk}");
    // Refusals: a dimension the others already fix, an unknown id.
    s.run("sketch.edit", &json!({"sketch": 1})).unwrap();
    let e = s.run("sketch.dimension", &json!({"entities": ["l1"], "value": 50.0})).unwrap_err();
    assert!(e.contains("over-constrain") && e.contains("LinearDimension"), "{e}");
    let e = s.run("sketch.dimension", &json!({"entities": ["l1"], "value": 60.0})).unwrap_err();
    assert!(e.contains("already determined"), "{e}");
    assert!(s.run("sketch.trim", &json!({"curve": "l99", "at": [0.0, 0.0]})).is_err());
    s.run("sketch.cancel", &json!({})).unwrap();
    assert!(s.active().is_none());
}
