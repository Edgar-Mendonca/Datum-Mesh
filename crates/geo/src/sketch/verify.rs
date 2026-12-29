//! The sketcher's rows of the verification report (benchmark 56 in `datum-core`): sketches with
//! answers worked out by hand or in closed form: triangles by the law of cosines, a square and an
//! incircle reached by constraints alone, tangencies, degrees of freedom of standard sketches, an
//! over-defined sketch named, the edit tools' points, regions and their exact areas, the solver's
//! convergence, and a drag that keeps the constraints. Lengths in metres.

use super::cons::{Ent, Kind};
use super::regions;
use super::Sketch;
use crate::basics::v2;
use crate::verify::Row;
use std::f64::consts::PI;

const LG: &str = "Light and Gossard, Computer-Aided Design 14 (1982): dimensions as equations";
const NW: &str = "Nocedal and Wright, Numerical Optimization (2006), §11.1: Newton converges quadratically";
const HAND: &str = "Derived by hand (analytic geometry)";
const DOF: &str = "Counted by hand: unknowns less independent equations (Light and Gossard 1982)";
const AREA: &str = "Shoelace formula with exact circular and elliptic segments";

fn fix(sk: &mut Sketch, p: usize) -> usize {
    let v = sk.points[p];
    let (x, y) = (sk.vars[v], sk.vars[v + 1]);
    sk.constrain(Kind::Fix(Ent::P(p), vec![(v, x), (v + 1, y)]))
}
fn fix_curve(sk: &mut Sketch, c: usize) -> usize {
    let g = sk.curves[c].geom.clone();
    let mut vals = vec![];
    for p in g.points() {
        let v = sk.points[p];
        vals.push((v, sk.vars[v]));
        vals.push((v + 1, sk.vars[v + 1]));
    }
    for s in g.scalars() {
        vals.push((sk.scalars[s], sk.vars[sk.scalars[s]]));
    }
    sk.constrain(Kind::Fix(Ent::C(c), vals))
}
fn yes(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

/// A closed triangle of three lines (shared corners) roughly where it is drawn, first corner fixed,
/// first side level, sides a (p0–p1), b (p1–p2), c (p2–p0).
fn triangle(a: f64, b: f64, c: f64) -> (Sketch, Vec<usize>) {
    let mut sk = Sketch::new();
    let p: Vec<usize> = [v2(0.0, 0.0), v2(a * 1.1, 0.3), v2(a * 0.3, b * 0.8)].iter().map(|&q| sk.add_point(q)).collect();
    let l = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| {
        sk.curves.push(super::Curve { geom: super::Geom::Line { a: p[i], b: p[j] }, construction: false, alive: true });
        sk.curves.len() - 1
    });
    fix(&mut sk, p[0]);
    sk.constrain(Kind::Horizontal(l[0]));
    sk.constrain(Kind::Distance(p[0], p[1], a));
    sk.constrain(Kind::Distance(p[1], p[2], b));
    sk.constrain(Kind::Distance(p[2], p[0], c));
    (sk, p)
}

pub fn sketch_verification() -> Vec<Row> {
    let mut v = vec![];
    let mut row = |name: &'static str, quantity: &'static str, kind: &'static str, expected: f64, got: f64, tolerance: f64, source: &'static str| v.push(Row { name, quantity, kind, expected, got, tolerance, source });

    // A triangle by its three sides, 4, 3 and 2 m: the far corner by the law of cosines.
    let (mut sk, p) = triangle(4.0, 3.0, 2.0);
    let r = sk.solve_plain();
    let cos0: f64 = (16.0 + 4.0 - 9.0) / 16.0;
    let name = "Triangle by three lengths 4, 3, 2 m (one corner fixed, the base level)";
    row(name, "Far corner x = c cos A, cos A = (a² + c² − b²)/2ac", "len", 2.0 * cos0, sk.pt(p[2]).x, 1e-10, LG);
    row(name, "Far corner y = c sin A", "len", 2.0 * (1.0 - cos0 * cos0).sqrt(), sk.pt(p[2]).y, 1e-10, LG);
    row(name, "Degrees of freedom left", "ratio", 0.0, r.dof as f64, 0.0, DOF);
    // Convergence: the order from the last three residuals above the rounding floor.
    let h: Vec<f64> = r.history.iter().copied().filter(|&e| e > 1e-13).collect();
    let order = if h.len() >= 3 {
        let n = h.len();
        (h[n - 1] / h[n - 2]).ln() / (h[n - 2] / h[n - 3]).ln()
    } else {
        f64::NAN
    };
    row(name, "Order of convergence of Newton's method near the solution, ln(e₃/e₂)/ln(e₂/e₁)", "ratio", 2.0, order, 0.15, NW);
    let (mut sk2, p2) = triangle(4.0, 3.0, 2.0);
    sk2.solve();
    row(name, "The least-change solve reaches the same corner, x", "len", 2.0 * cos0, sk2.pt(p2[2]).x, 1e-10, LG);
    // A second triangle, 5-12-13: a right angle at the second corner.
    let (mut sk, p) = triangle(12.0, 5.0, 13.0);
    sk.solve();
    let (a, b, c) = (sk.pt(p[0]), sk.pt(p[1]), sk.pt(p[2]));
    row("Triangle by three lengths 12, 5, 13 m", "Cosine of the angle at the second corner (right angle: 0), + 1", "ratio", 1.0, 1.0 + (a - b).dot(c - b) / ((a - b).norm() * (c - b).norm()), 1e-12, LG);

    // Degrees of freedom of standard sketches.
    let mut dof = |name: &'static str, n: f64, sk: &mut Sketch| {
        let r = sk.solve();
        row(name, "Degrees of freedom left", "ratio", n, r.dof as f64, 0.0, DOF);
    };
    let mut s = Sketch::new();
    s.line(v2(0.0, 0.0), v2(1.0, 0.3));
    dof("A free line", 4.0, &mut s);
    let mut s = Sketch::new();
    s.circle(v2(0.0, 0.0), 1.0);
    dof("A free circle", 3.0, &mut s);
    let mut s = Sketch::new();
    s.arc(v2(0.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0));
    dof("A free arc (centre, two ends on one radius)", 5.0, &mut s);
    let mut s = Sketch::new();
    s.ellipse_with_axes(v2(0.0, 0.0), v2(2.0, 0.0), 1.0, false).unwrap();
    dof("A free ellipse with its axes", 5.0, &mut s);
    let mut s = Sketch::new();
    s.rect_two_point(v2(0.0, 0.0), v2(3.0, 2.0), false);
    dof("A rectangle (level and upright sides)", 4.0, &mut s);
    let mut s = Sketch::new();
    s.slot(v2(0.0, 0.0), v2(3.0, 0.0), 1.0, false).unwrap();
    dof("A slot (two sides, two ends tangent and equal)", 5.0, &mut s);
    let mut s = Sketch::new();
    s.polygon(v2(0.0, 0.0), 1.0, 6, 0.0, false).unwrap();
    dof("A regular hexagon on its construction circle", 4.0, &mut s);
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.1, 0.2), v2(2.0, 2.3), false);
    fix(&mut s, m.points[0]);
    s.constrain(Kind::Equal(m.curves[0], m.curves[3]));
    s.constrain(Kind::Distance(m.points[0], m.points[1], 2.0));
    dof("A square: rectangle, one corner fixed, sides equal, one length", 0.0, &mut s);
    let far = s.pt(m.points[2]);
    row("A square by constraints: rectangle (0.1, 0.2)–(2, 2.3), equal sides, side 2 m", "Far corner x", "len", 2.1, far.x, 1e-10, LG);
    row("A square by constraints: rectangle (0.1, 0.2)–(2, 2.3), equal sides, side 2 m", "Far corner y", "len", 2.2, far.y, 1e-10, LG);
    row("A square by constraints: rectangle (0.1, 0.2)–(2, 2.3), equal sides, side 2 m", "Area of its region", "area", 4.0, regions(&s)[0].area, 1e-12, AREA);
    // The same from a skewed four-sided outline: perpendicular and parallel sides, equal sides, a
    // level base: a square.
    let mut s = Sketch::new();
    let m = s.rect_three_point(v2(0.0, 0.0), v2(1.7, 0.4), v2(1.2, 1.9), false).unwrap();
    fix(&mut s, m.points[0]);
    s.constrain(Kind::Horizontal(m.curves[0]));
    s.constrain(Kind::Equal(m.curves[0], m.curves[1]));
    s.constrain(Kind::Distance(m.points[0], m.points[1], 1.5));
    let r = s.solve();
    row("A square from three points: perpendicular, parallel, equal, a level side 1.5 m", "Third corner y", "len", 1.5, s.pt(m.points[2]).y, 1e-10, LG);
    row("A square from three points: perpendicular, parallel, equal, a level side 1.5 m", "Degrees of freedom left", "ratio", 0.0, r.dof as f64, 0.0, DOF);

    // A circle tangent to the three sides of a fixed 3-4-5 triangle: its incircle.
    let mut s = Sketch::new();
    let m = s.polyline(&[v2(0.0, 0.0), v2(4.0, 0.0), v2(0.0, 3.0), v2(0.0, 0.0)], false);
    for &c in &m.curves {
        fix_curve(&mut s, c);
    }
    let circ = s.circle(v2(1.3, 0.8), 0.6);
    for &l in &m.curves {
        let k = s.tangent_kind(l, circ).unwrap();
        s.constrain(k);
    }
    let r = s.solve();
    let (cc, rr) = s.round(circ).unwrap();
    let name = "A circle tangent to the three sides of a 3-4-5 triangle (the incircle)";
    row(name, "Radius (a + b − c)/2 = 1", "len", 1.0, rr, 1e-10, HAND);
    row(name, "Centre x", "len", 1.0, cc.x, 1e-10, HAND);
    row(name, "Centre y", "len", 1.0, cc.y, 1e-10, HAND);
    row(name, "Degrees of freedom left", "ratio", 0.0, r.dof as f64, 0.0, DOF);

    // A line from a fixed point (2, 0) tangent to the unit circle: touches at 60°.
    let mut s = Sketch::new();
    let circ = s.circle(v2(0.0, 0.0), 1.0);
    fix_curve(&mut s, circ);
    let l = s.line(v2(2.0, 0.0), v2(0.7, 0.9));
    let super::Geom::Line { a: la, b: lb } = s.curves[l].geom else { unreachable!() };
    fix(&mut s, la);
    s.constrain(Kind::OnCurve(lb, circ));
    let k = s.tangent_kind(l, circ).unwrap();
    s.constrain(k);
    s.solve();
    row("A line from (2, 0) tangent to the unit circle, its end on the circle", "Touching point x = 1/2", "len", 0.5, s.pt(lb).x, 1e-10, HAND);
    row("A line from (2, 0) tangent to the unit circle, its end on the circle", "Touching point y = √3/2", "len", 3f64.sqrt() / 2.0, s.pt(lb).y, 1e-10, HAND);
    // An arc going on tangent from the end of a line (0,0)–(10,0) to (15, 5): centre (10, 5), r 5.
    let mut s = Sketch::new();
    let l = s.line(v2(0.0, 0.0), v2(10.0, 0.0));
    let super::Geom::Line { b: lb, .. } = s.curves[l].geom else { unreachable!() };
    let m = s.arc_tangent(l, lb, v2(15.0, 5.0), false).unwrap();
    let (cc, rr) = s.round(m.curves[0]).unwrap();
    row("A tangent arc from the end of (0, 0)–(10, 0) m to (15, 5) m", "Radius |E − P|²/2(E − P)·n = 5", "len", 5.0, rr, 1e-12, HAND);
    row("A tangent arc from the end of (0, 0)–(10, 0) m to (15, 5) m", "Centre y", "len", 5.0, cc.y, 1e-12, HAND);

    // Over- and redundantly defined.
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.0, 0.0), v2(3.0, 2.0), false);
    fix(&mut s, m.points[0]);
    s.constrain(Kind::Distance(m.points[0], m.points[1], 3.0));
    s.constrain(Kind::Distance(m.points[1], m.points[2], 2.0));
    let diag = s.constrain(Kind::Distance(m.points[0], m.points[2], 13f64.sqrt()));
    let r = s.solve();
    row("A fixed 3 × 2 m rectangle with its diagonal √13 m also dimensioned", "The diagonal found redundant, nothing failing (1 = yes)", "ratio", 1.0, yes(r.redundant == vec![diag] && r.failing.is_empty()), 0.0, LG);
    s.cons[diag].kind.set_value(4.0);
    let r = s.solve();
    row("The same with the diagonal 4 m (no such rectangle)", "The diagonal named as the one in conflict (1 = yes)", "ratio", 1.0, yes(r.failing == vec![diag]), 0.0, LG);
    let named = r.conflicts.first().map(|c| c.1.len()).unwrap_or(0);
    row("The same with the diagonal 4 m (no such rectangle)", "Constraints named with it (the two lengths and the level and upright sides that make the shape; not the fix, which only places it)", "ratio", 4.0, named as f64, 0.0, LG);
    row("The same with the diagonal 4 m (no such rectangle)", "Far corner kept where the others put it, x", "len", 3.0, s.pt(m.points[2]).x, 1e-10, LG);

    // Trim and extend.
    let mut s = Sketch::new();
    let h = s.line(v2(0.0, 1.0), v2(5.0, 1.0));
    s.line(v2(2.0, 0.0), v2(2.0, 3.0));
    s.line(v2(3.0, 0.0), v2(3.0, 3.0));
    let made = s.trim(h, v2(2.5, 1.0)).unwrap();
    row("A line (0, 1)–(5, 1) m crossed at x = 2 and 3, the middle trimmed", "End of the first piece x", "len", 2.0, s.ends(h).unwrap().1.x, 1e-12, HAND);
    row("A line (0, 1)–(5, 1) m crossed at x = 2 and 3, the middle trimmed", "Start of the second piece x", "len", 3.0, s.ends(made.curves[0]).unwrap().0.x, 1e-12, HAND);
    let mut s = Sketch::new();
    let c = s.circle(v2(0.0, 0.0), 2.0);
    s.line(v2(-3.0, 0.0), v2(3.0, 0.0));
    let made = s.trim(c, v2(0.0, -2.0)).unwrap();
    let arc = made.curves[0];
    let seg = super::geom2::seg_of(&s, arc).unwrap();
    let (t0, t1) = seg.range();
    row("A circle r = 2 m cut by a line through its centre, the lower half trimmed", "Sweep of the arc left π", "rad", PI, t1 - t0, 1e-12, HAND);
    let mut s = Sketch::new();
    let l = s.line(v2(0.0, 0.0), v2(1.0, 0.5));
    s.line(v2(4.0, -1.0), v2(4.0, 5.0));
    s.extend(l, v2(0.9, 0.45)).unwrap();
    row("A line (0, 0)–(1, 0.5) m extended to the upright x = 4 m", "New end y = 2", "len", 2.0, s.ends(l).unwrap().1.y, 1e-12, HAND);
    let mut s = Sketch::new();
    let a = s.arc(v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0 * (PI / 6.0).cos(), 10.0 * (PI / 6.0).sin()));
    s.line(v2(5.0, -20.0), v2(5.0, 20.0));
    s.extend(a, v2(8.6, 5.0)).unwrap();
    let e = s.ends(a).unwrap().1;
    row("An arc r = 10 m from 0° to 30° extended to the upright x = 5 m", "New end angle 60°", "rad", PI / 3.0, e.y.atan2(e.x), 1e-12, HAND);

    // Fillets and chamfers.
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(10.0, 10.0), v2(50.0, 30.0), false);
    let f = s.fillet(m.curves[0], m.curves[1], 5.0).unwrap();
    let cen = s.pt(f.points[2]);
    row("A 40 × 20 m rectangle, one corner filleted r = 5 m", "Centre x", "len", 45.0, cen.x, 1e-12, HAND);
    row("A 40 × 20 m rectangle, one corner filleted r = 5 m", "Centre y", "len", 15.0, cen.y, 1e-12, HAND);
    row("A 40 × 20 m rectangle, one corner filleted r = 5 m", "Area of its region 800 − (1 − π/4) 25", "area", 800.0 - 25.0 * (1.0 - PI / 4.0), regions(&s)[0].area, 1e-12, AREA);
    row("A 40 × 20 m rectangle, one corner filleted r = 5 m", "Degrees of freedom left (the radius holds the arc)", "ratio", 4.0, s.report.dof as f64, 0.0, DOF);
    let mut s = Sketch::new();
    let a = s.line(v2(0.0, 0.0), v2(5.0, 0.0));
    let b = s.line(v2(0.0, 0.0), v2(5.0 * (PI / 3.0).cos(), 5.0 * (PI / 3.0).sin()));
    let f = s.fillet(a, b, 1.0).unwrap();
    row("Two lines meeting at 60°, filleted r = 1 m", "Tangent point from the corner r / tan 30° = √3", "len", 3f64.sqrt(), s.pt(f.points[0]).x, 1e-12, HAND);
    row("Two lines meeting at 60°, filleted r = 1 m", "Centre from the corner r / sin 30° = 2", "len", 2.0, s.pt(f.points[2]).norm(), 1e-12, HAND);
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.0, 0.0), v2(10.0, 6.0), false);
    let c = s.chamfer(m.curves[2], m.curves[3], 2.0).unwrap();
    let (p, q) = s.ends(c.curves[0]).unwrap();
    row("A 10 × 6 m rectangle, one corner chamfered 2 m", "Chamfer length 2√2", "len", 2.0 * 2f64.sqrt(), (q - p).norm(), 1e-12, HAND);
    row("A 10 × 6 m rectangle, one corner chamfered 2 m", "Area of its region 60 − 2", "area", 58.0, regions(&s)[0].area, 1e-12, AREA);

    // Offsets.
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.0, 0.0), v2(10.0, 10.0), false);
    let o = s.offset(m.curves[0], 1.0, v2(5.0, -3.0)).unwrap();
    let rs = regions(&s);
    let ring = rs.iter().find(|r| r.material).map_or(f64::NAN, |r| r.area);
    row("A 10 m square offset 1 m outward (a closed chain, corners met again)", "Area between them 12² − 10²", "area", 44.0, ring, 1e-12, AREA);
    row("A 10 m square offset 1 m outward (a closed chain, corners met again)", "Curves made", "ratio", 4.0, o.curves.len() as f64, 0.0, HAND);
    let mut s = Sketch::new();
    let m = s.rect_rounded(v2(0.0, 0.0), v2(10.0, 6.0), 2.0, false).unwrap();
    s.offset(m.curves[0], 1.0, v2(5.0, 3.0)).unwrap();
    let inner = regions(&s).iter().find(|r| !r.material).map_or(f64::NAN, |r| r.area);
    row("A 10 × 6 m rectangle rounded r = 2 m offset 1 m inward (arcs r − 1)", "Area inside the offset 8 × 4 − (4 − π) × 1²", "area", 32.0 - (4.0 - PI), inner, 1e-12, AREA);
    let mut s = Sketch::new();
    let c = s.circle(v2(1.0, 1.0), 5.0);
    let o = s.offset(c, 2.0, v2(1.0, 2.0)).unwrap();
    row("A circle r = 5 m offset 2 m inward", "Radius 3", "len", 3.0, s.round(o.curves[0]).unwrap().1, 1e-12, HAND);

    // Mirror and patterns.
    let mut s = Sketch::new();
    let l = s.line(v2(0.0, 0.0), v2(2.0, 2.0));
    let c = s.circle(v2(3.0, 1.0), 0.5);
    let m = s.mirror(&[c], l).unwrap();
    let (cc, rr) = s.round(m.curves[0]).unwrap();
    row("A circle at (3, 1) m mirrored in the line y = x", "Image centre x = 1", "len", 1.0, cc.x, 1e-12, HAND);
    row("A circle at (3, 1) m mirrored in the line y = x", "Image centre y = 3", "len", 3.0, cc.y, 1e-12, HAND);
    row("A circle at (3, 1) m mirrored in the line y = x", "Image radius", "len", 0.5, rr, 1e-12, HAND);
    let mut s = Sketch::new();
    let c = s.circle(v2(10.0, 0.0), 1.0);
    let m = s.pattern_circ(&[c], v2(0.0, 0.0), 6, 2.0 * PI).unwrap();
    let r = s.solve();
    let (c2, _) = s.round(m.curves[1]).unwrap();
    row("A circle at (10, 0) m patterned 6 times round the origin", "Third copy centre x = 10 cos 120°", "len", -5.0, c2.x, 1e-12, HAND);
    row("A circle at (10, 0) m patterned 6 times round the origin", "Degrees of freedom left (the circle and the pattern centre)", "ratio", 5.0, r.dof as f64, 0.0, DOF);
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.0, 0.0), v2(1.0, 1.0), false);
    s.pattern_rect(&m.curves, 3, 2.0, 2, 3.0).unwrap();
    let rs = regions(&s);
    row("A 1 m square patterned 3 × 2 (spacing 2 m and 3 m)", "Regions", "ratio", 6.0, rs.len() as f64, 0.0, HAND);
    row("A 1 m square patterned 3 × 2 (spacing 2 m and 3 m)", "Degrees of freedom left (the original's)", "ratio", 4.0, s.report.dof as f64, 0.0, DOF);

    // Regions: nested outlines and overlaps.
    let mut s = Sketch::new();
    s.rect_two_point(v2(0.0, 0.0), v2(10.0, 10.0), false);
    s.rect_two_point(v2(2.0, 2.0), v2(8.0, 8.0), false);
    s.circle(v2(5.0, 5.0), 2.0);
    s.circle(v2(5.0, 5.0), 1.0);
    let mut rs = regions(&s);
    rs.sort_by(|a, b| b.area.total_cmp(&a.area));
    let name = "Nested outlines: squares 10 m and 6 m, circles r = 2 m and 1 m inside";
    row(name, "Regions", "ratio", 4.0, rs.len() as f64, 0.0, HAND);
    row(name, "Area of the outer ring 100 − 36", "area", 64.0, rs[0].area, 1e-12, AREA);
    row(name, "Area of the square ring 36 − 4π", "area", 36.0 - 4.0 * PI, rs[1].area, 1e-12, AREA);
    row(name, "Area of the circular ring 4π − π", "area", 3.0 * PI, rs[2].area, 1e-12, AREA);
    row(name, "Material regions (every other level of nesting)", "ratio", 2.0, rs.iter().filter(|r| r.material).count() as f64, 0.0, HAND);
    row(name, "The outer ring and the circular ring are the material ones (1 = yes)", "ratio", 1.0, yes(rs[0].material && !rs[1].material && rs[2].material && !rs[3].material), 0.0, HAND);
    let mut s = Sketch::new();
    s.rect_two_point(v2(0.0, 0.0), v2(2.0, 1.0), false);
    s.rect_two_point(v2(1.0, 0.0), v2(3.0, 1.0), false);
    let rs = regions(&s);
    row("Two 2 × 1 m rectangles overlapping by half (sides along one another)", "Regions", "ratio", 3.0, rs.len() as f64, 0.0, HAND);
    row("Two 2 × 1 m rectangles overlapping by half (sides along one another)", "Total area", "area", 3.0, rs.iter().map(|r| r.area).sum(), 1e-12, AREA);
    let mut s = Sketch::new();
    s.rect_two_point(v2(0.0, 0.0), v2(2.0, 2.0), false);
    s.circle(v2(2.0, 2.0), 1.0);
    let rs = regions(&s);
    let mut areas: Vec<f64> = rs.iter().map(|r| r.area).collect();
    areas.sort_by(f64::total_cmp);
    row("A 2 m square and a circle r = 1 m about its corner", "Regions", "ratio", 3.0, rs.len() as f64, 0.0, HAND);
    row("A 2 m square and a circle r = 1 m about its corner", "Area of the quarter disc inside π/4", "area", PI / 4.0, areas[0], 1e-12, AREA);
    row("A 2 m square and a circle r = 1 m about its corner", "Area of the square less it 4 − π/4", "area", 4.0 - PI / 4.0, areas[2], 1e-12, AREA);
    let mut s = Sketch::new();
    s.slot(v2(0.0, 0.0), v2(3.0, 0.0), 1.0, false).unwrap();
    row("A slot, centres 3 m apart, 1 m wide", "Area 3 × 1 + π/4", "area", 3.0 + PI / 4.0, regions(&s)[0].area, 1e-12, AREA);
    let mut s = Sketch::new();
    s.ellipse_with_axes(v2(1.0, 2.0), v2(4.0, 6.0), 2.0, false).unwrap();
    row("An ellipse, semi-axes 5 m and 2 m, turned", "Area πab", "area", 10.0 * PI, regions(&s)[0].area, 1e-12, AREA);

    // Splines through their points.
    let mut s = Sketch::new();
    let q = [v2(0.0, 0.0), v2(1.0, 2.0), v2(3.0, 2.5), v2(4.0, 0.5), v2(6.0, 1.0)];
    let sp = s.spline(&q);
    let seg = super::geom2::seg_of(&s, sp).unwrap();
    let worst = q.iter().map(|&x| (seg.point(seg.project(x)) - x).norm()).fold(0.0, f64::max);
    row("A cubic spline through five points (Piegl and Tiller A9.1)", "1 + farthest fit point from the curve / 6 m", "ratio", 1.0, 1.0 + worst / 6.0, 1e-12, "Piegl and Tiller, The NURBS Book (1997), §9.2.1");

    // Dragging with the constraints kept.
    let mut s = Sketch::new();
    let circ = s.circle(v2(0.0, 0.0), 1.0);
    fix_curve(&mut s, circ);
    let p = s.add_point(v2(1.0, 0.0));
    s.curves.push(super::Curve { geom: super::Geom::Point { p }, construction: false, alive: true });
    s.constrain(Kind::OnCurve(p, circ));
    s.solve_toward(&[(p, v2(3.0, 4.0))]);
    row("A point held on the fixed unit circle, dragged to (3, 4) m", "Where it stops x = 3/5", "len", 0.6, s.pt(p).x, 1e-10, HAND);
    row("A point held on the fixed unit circle, dragged to (3, 4) m", "Where it stops y = 4/5", "len", 0.8, s.pt(p).y, 1e-10, HAND);
    let mut s = Sketch::new();
    let m = s.rect_two_point(v2(0.0, 0.0), v2(3.0, 2.0), false);
    fix(&mut s, m.points[0]);
    s.solve_toward(&[(m.points[2], v2(5.0, 4.0))]);
    let (a, b) = (s.pt(m.points[1]), s.pt(m.points[3]));
    row("A rectangle, one corner fixed, the far corner dragged to (5, 4) m", "Far corner x (reached)", "len", 5.0, s.pt(m.points[2]).x, 1e-10, HAND);
    row("A rectangle, one corner fixed, the far corner dragged to (5, 4) m", "Neighbouring corners still level and upright: 1 + |y₁| + |x₃|", "ratio", 1.0, 1.0 + a.y.abs() + b.x.abs(), 1e-12, HAND);
    v
}
