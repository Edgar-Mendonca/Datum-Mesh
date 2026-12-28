//! The geometry engine's rows of the verification report (benchmark 54 in `datum-core`): every
//! curve and surface measured, projected and intersected against closed forms or hand-derived
//! answers. Each row is (name, quantity, expected, got, relative tolerance, source).

use crate::basics::{v3, Frame, Transform, Vec3};
use crate::curve::{arc_length, Circle, Curve, Ellipse, Line};
use crate::intersect::{self, LineHit, PlanePlane, Section};
use crate::nurbs::{NurbsCurve, NurbsSurface};
use crate::surface::{area_and_volume, curvatures_of, Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// One row: `kind` is how the window shows the values ("len", "area", "vol", "rad", or "ratio"
/// for a plain number).
#[derive(Clone, Debug)]
pub struct Row {
    pub name: &'static str,
    pub quantity: &'static str,
    pub kind: &'static str,
    pub expected: f64,
    pub got: f64,
    pub tolerance: f64,
    pub source: &'static str,
}

impl Row {
    /// |got − expected| / |expected|.
    pub fn error(&self) -> f64 {
        (self.got - self.expected).abs() / self.expected.abs().max(1e-300)
    }
    pub fn pass(&self) -> bool {
        self.got.is_finite() && self.error() <= self.tolerance
    }
}

const PT: &str = "Piegl and Tiller, The NURBS Book (1997)";
const DC: &str = "do Carmo, Differential Geometry of Curves and Surfaces (1976), §3.3";
const HAND: &str = "Derived by hand (analytic geometry)";

/// The perimeter of an ellipse by the Gauss–Kummer series π(a + b) Σ C(½, n)² hⁿ,
/// h = ((a − b)/(a + b))², summed until the terms are below 10⁻¹⁸.
pub fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let h = ((a - b) / (a + b)).powi(2);
    let (mut sum, mut c, mut hn) = (1.0, 1.0, 1.0);
    for n in 1..100_000 {
        c *= (0.5 - (n - 1) as f64) / n as f64;
        hn *= h;
        let t = c * c * hn;
        sum += t;
        if t < 1e-18 {
            break;
        }
    }
    PI * (a + b) * sum
}

fn tilted() -> Frame {
    Frame::new(v3(0.3, -0.2, 1.0), v3(1.0, 2.0, 2.0), v3(0.0, 1.0, 0.0)).unwrap()
}

/// A rational cubic with uneven knots, for knot insertion and projection.
fn wavy() -> NurbsCurve {
    let pts = [v3(0.0, 0.0, 0.0), v3(0.1, 0.2, 0.0), v3(0.2, -0.1, 0.05), v3(0.3, 0.1, 0.1), v3(0.4, 0.0, 0.0), v3(0.5, 0.2, -0.1)];
    NurbsCurve::new(3, vec![0.0, 0.0, 0.0, 0.0, 0.3, 0.6, 1.0, 1.0, 1.0, 1.0], &pts, &[1.0, 0.7, 2.0, 1.0, 0.5, 1.0]).unwrap()
}

/// A flat disc of radius r at height h in frame f, as a revolved NURBS surface, its normal along
/// +z of the frame when `up` (the profile run inwards), −z otherwise.
fn disc(f: &Frame, r: f64, h: f64, up: bool) -> NurbsSurface {
    let (a, b) = (v3(0.0, 0.0, h), v3(r, 0.0, h));
    NurbsSurface::revolve(f, &if up { NurbsCurve::segment(b, a) } else { NurbsCurve::segment(a, b) }, 0.0, 2.0 * PI)
}

fn shell(parts: &[&dyn Surface]) -> (f64, f64) {
    parts.iter().map(|s| area_and_volume(*s, 4, 12)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1))
}

/// 1 + the largest distance between two curves at the same parameters, over the size.
fn same_curve(a: &NurbsCurve, b: &NurbsCurve, size: f64) -> f64 {
    let (t0, t1) = a.range();
    1.0 + (0..=1000).map(|k| { let t = t0 + (t1 - t0) * k as f64 / 1000.0; a.point(t).dist(b.point(t)) }).fold(0.0, f64::max) / size
}

pub fn verification() -> Vec<Row> {
    let mut v = vec![];
    let mut row = |name, quantity, kind, expected, got, tolerance, source| v.push(Row { name, quantity, kind, expected, got, tolerance, source });
    let tol = Tolerance::default();
    // Lengths to far below the report's tolerances.
    let fine = Tolerance { linear: 1e-14, ..tol };
    let f = tilted();

    // Curves: lengths.
    let r = 0.25;
    row("Circle r = 0.25 m, full turn, adaptive Gauss–Kronrod", "Length 2πr", "len", 2.0 * PI * r, arc_length(&Circle::full(f, r), 0.0, 2.0 * PI, &fine), 1e-12, "Circle; G7–K15 (Piessens et al., QUADPACK, 1983)");
    row("Circular arc r = 0.25 m from 0.3 to 2.3 rad", "Length r Δθ", "len", r * 2.0, arc_length(&Circle { frame: f, r, t0: 0.3, t1: 2.3 }, 0.3, 2.3, &fine), 1e-12, "Circle");
    let gk = "Gauss–Kummer series π(a + b) Σ C(½, n)² hⁿ, h = ((a − b)/(a + b))²; for a = 2b it gives 8E(√3/2) = 9.688 448 220 547 676 m";
    row("Ellipse a = 2 m, b = 1 m", "Perimeter (adaptive Gauss–Kronrod)", "len", ellipse_perimeter(2.0, 1.0), Ellipse::full(f, 2.0, 1.0).length(&fine), 1e-12, gk);
    row("Ellipse a = 0.3 m, b = 0.05 m (eccentric)", "Perimeter (adaptive Gauss–Kronrod)", "len", ellipse_perimeter(0.3, 0.05), Ellipse::full(f, 0.3, 0.05).length(&fine), 1e-12, gk);
    let nc = Circle::full(f, r).to_nurbs();
    let radius = (0..=1000).map(|k| nc.point(k as f64 / 1000.0).dist(f.o)).fold(0.0, f64::max);
    let low = (0..=1000).map(|k| nc.point(k as f64 / 1000.0).dist(f.o)).fold(f64::INFINITY, f64::min);
    row("Full circle as a rational quadratic NURBS (A7.1, four 90° pieces)", "Farthest point from the centre over 1001 parameters", "len", r, radius, 1e-12, PT);
    row("Full circle as a rational quadratic NURBS (A7.1, four 90° pieces)", "Nearest point to the centre over 1001 parameters", "len", r, low, 1e-12, PT);
    row("Full circle as a rational quadratic NURBS (A7.1, four 90° pieces)", "Length 2πr, knot span by knot span", "len", 2.0 * PI * r, nc.length(&fine), 1e-12, PT);
    let arc = NurbsCurve::circular_arc(&f, r, -0.4, 2.1);
    row("Arc of 2.5 rad as a NURBS (A7.1, three pieces)", "Farthest point from the centre over 1001 parameters", "len", r, (0..=1000).map(|k| arc.point(k as f64 / 1000.0).dist(f.o)).fold(0.0, f64::max), 1e-12, PT);
    let ne = Ellipse::full(f, 2.0, 1.0).to_nurbs();
    let on_e = (0..=1000).map(|k| { let l = f.local(ne.point(k as f64 / 1000.0)); ((l.x / 2.0).powi(2) + l.y * l.y - 1.0).abs() }).fold(0.0, f64::max);
    row("Ellipse a = 2 m, b = 1 m as a NURBS (the circle's affine image)", "1 + largest |x²/a² + y²/b² − 1| over 1001 parameters", "ratio", 1.0, 1.0 + on_e, 1e-14, PT);
    row("Ellipse a = 2 m, b = 1 m as a NURBS (the circle's affine image)", "Perimeter, knot span by knot span", "len", ellipse_perimeter(2.0, 1.0), ne.length(&fine), 1e-12, gk);

    // Curves: curvature.
    row("Circle r = 0.25 m as a NURBS", "Curvature 1/r at parameter 0.37 (rational second derivative, A4.2)", "ratio", 1.0 / r, nc.curvature(0.37), 1e-12, "Curvature |C′ × C″|/|C′|³ (do Carmo §1.5)");
    row("Circle r = 0.25 m as a NURBS", "Curvature 1/r at parameter 0.9", "ratio", 1.0 / r, nc.curvature(0.9), 1e-12, "Curvature |C′ × C″|/|C′|³ (do Carmo §1.5)");
    let el = Ellipse::full(f, 2.0, 1.0);
    row("Ellipse a = 2 m, b = 1 m", "Curvature at the end of the major axis a/b²", "ratio", 2.0, el.curvature(0.0), 1e-14, "Curvature of an ellipse (do Carmo §1.5)");
    row("Ellipse a = 2 m, b = 1 m", "Curvature at the end of the minor axis b/a²", "ratio", 0.25, el.curvature(PI / 2.0), 1e-14, "Curvature of an ellipse (do Carmo §1.5)");

    // Curves: knot insertion, splitting, reversing.
    let w = wavy();
    let ins = w.insert_knot(0.25, 2).unwrap().insert_knot(0.5, 1).unwrap().insert_knot(0.6, 2).unwrap().insert_knot(0.8, 3).unwrap();
    row("Rational cubic NURBS, knots inserted (0.25 twice, 0.5, 0.6 twice, 0.8 three times; A5.1)", "1 + farthest point from the original curve / its size, 1001 parameters", "ratio", 1.0, same_curve(&w, &ins, 0.5), 1e-14, PT);
    let nci = nc.insert_knot(0.1, 2).unwrap().insert_knot(0.6, 1).unwrap();
    row("NURBS circle, knots inserted (0.1 twice, 0.6 once)", "1 + farthest point from the original curve / r", "ratio", 1.0, same_curve(&nc, &nci, r), 1e-14, PT);
    let (a, b) = w.split(0.45).unwrap();
    row("Rational cubic NURBS split at 0.45 (knot inserted to the degree)", "Lengths of the two pieces added: the whole length", "len", w.length(&fine), a.length(&fine) + b.length(&fine), 1e-12, PT);
    row("Rational cubic NURBS reversed", "Point at 1 − t equals the point at t (t = 0.3): x", "len", w.point(0.3).x, w.reversed().point(0.7).x, 1e-14, PT);

    // Curves: projection round trips.
    let c = Circle::full(f, r);
    let q = c.point(1.1) + (c.point(1.1) - f.o) * (0.1 / r) + f.z * 0.05;
    let (t, p) = c.closest(q, &tol);
    row("Circle r = 0.25 m: a point 0.1 m outside and 0.05 m above it at θ = 1.1", "Parameter of the nearest point (closed form)", "rad", 1.1, t, 1e-14, HAND);
    row("Circle r = 0.25 m: a point 0.1 m outside and 0.05 m above it at θ = 1.1", "Distance to it √(0.1² + 0.05²)", "len", (0.01f64 + 0.0025).sqrt(), p.dist(q), 1e-14, HAND);
    let d = el.derivs(0.8, 1);
    let outward = d[1].cross(f.z).unit().unwrap();
    let (t, p) = el.closest(d[0] + outward * 0.1, &tol);
    row("Ellipse a = 2 m, b = 1 m: a point 0.1 m off it along the normal at t = 0.8", "Parameter of the nearest point (point inversion, §6.1)", "ratio", 0.8, t, 1e-10, PT);
    row("Ellipse a = 2 m, b = 1 m: a point 0.1 m off it along the normal at t = 0.8", "Distance to it", "len", 0.1, p.dist(d[0] + outward * 0.1), 1e-10, PT);
    let d = w.derivs(0.37, 1);
    let off = d[1].cross(Vec3::Z).unit().unwrap();
    let (t, _) = w.closest(d[0] + off * 0.005, &tol);
    row("Rational cubic NURBS: a point 5 mm off it along a normal at t = 0.37", "Parameter of the nearest point (point inversion, §6.1)", "ratio", 0.37, t, 1e-9, PT);
    let l = Line::through(v3(0.0, 0.0, 0.0), v3(3.0, 4.0, 0.0), &tol).unwrap();
    let (t, _) = l.closest(v3(3.0, 0.0, 1.0), &tol);
    row("Segment (0,0,0)–(3,4,0) m and the point (3,0,1) m", "Distance along it of the nearest point (3·3 + 4·0)/5", "len", 1.8, t, 1e-15, HAND);

    // Surfaces: areas and volumes by integrating the surfaces (divergence theorem for volumes).
    let src_iv = "Closed forms; ∫∫|Sᵤ × Sᵥ| and ⅓∫∫ S·(Sᵤ × Sᵥ) over each face by Gauss–Legendre (divergence theorem)";
    let rs = 0.7;
    let (ar, vo) = area_and_volume(&Sphere::new(f, rs), 4, 12);
    row("Sphere r = 0.7 m (off the origin)", "Area 4πr²", "area", 4.0 * PI * rs * rs, ar, 1e-12, src_iv);
    row("Sphere r = 0.7 m (off the origin)", "Volume 4πr³/3", "vol", 4.0 / 3.0 * PI * rs.powi(3), vo, 1e-12, src_iv);
    let (ar, vo) = area_and_volume(&Sphere::new(f, rs).to_nurbs(), 4, 16);
    row("Sphere r = 0.7 m as a rational NURBS (a semicircle revolved, §8.5)", "Area 4πr²", "area", 4.0 * PI * rs * rs, ar, 1e-11, src_iv);
    row("Sphere r = 0.7 m as a rational NURBS (a semicircle revolved, §8.5)", "Volume 4πr³/3", "vol", 4.0 / 3.0 * PI * rs.powi(3), vo, 1e-11, src_iv);
    let (rc, h) = (0.3, 1.2);
    let (ar, vo) = shell(&[&Cylinder::new(f, rc, 0.0, h), &disc(&f, rc, 0.0, false), &disc(&f, rc, h, true)]);
    row("Closed cylinder r = 0.3 m, h = 1.2 m (two NURBS discs for its ends)", "Area 2πrh + 2πr²", "area", 2.0 * PI * rc * h + 2.0 * PI * rc * rc, ar, 1e-12, src_iv);
    row("Closed cylinder r = 0.3 m, h = 1.2 m (two NURBS discs for its ends)", "Volume πr²h", "vol", PI * rc * rc * h, vo, 1e-12, src_iv);
    let (r0, al, s) = (0.2, 0.4, 0.9);
    let cone = Cone::new(f, r0, al, 0.0, s);
    let (r1, hc) = (cone.radius_at(s), s * al.cos());
    let (ar, vo) = shell(&[&cone, &disc(&f, r0, 0.0, false), &disc(&f, r1, hc, true)]);
    row("Closed frustum of a cone, r = 0.2 m, half-angle 0.4 rad, 0.9 m along its side", "Area π(r1 + r2)s + πr1² + πr2²", "area", PI * (r0 + r1) * s + PI * (r0 * r0 + r1 * r1), ar, 1e-12, src_iv);
    row("Closed frustum of a cone, r = 0.2 m, half-angle 0.4 rad, 0.9 m along its side", "Volume πh(r1² + r1 r2 + r2²)/3", "vol", PI * hc * (r0 * r0 + r0 * r1 + r1 * r1) / 3.0, vo, 1e-12, src_iv);
    let full = Cone::new(f, 0.0, al, 0.0, s);
    let (ar, vo) = shell(&[&full, &disc(&f, full.radius_at(s), hc, true)]);
    let rb = full.radius_at(s);
    row("Closed cone to its apex, half-angle 0.4 rad, side 0.9 m", "Volume πr²h/3", "vol", PI * rb * rb * hc / 3.0, vo, 1e-12, src_iv);
    row("Closed cone to its apex, half-angle 0.4 rad, side 0.9 m", "Area πrs + πr²", "area", PI * rb * s + PI * rb * rb, ar, 1e-12, src_iv);
    let (big, small) = (1.0, 0.25);
    let tor = Torus::new(f, big, small);
    let (ar, vo) = area_and_volume(&tor, 4, 12);
    row("Torus R = 1 m, r = 0.25 m", "Area 4π²Rr", "area", 4.0 * PI * PI * big * small, ar, 1e-12, src_iv);
    row("Torus R = 1 m, r = 0.25 m", "Volume 2π²Rr²", "vol", 2.0 * PI * PI * big * small * small, vo, 1e-12, src_iv);
    let (ar, vo) = area_and_volume(&tor.to_nurbs(), 4, 16);
    row("Torus R = 1 m, r = 0.25 m as a rational NURBS (a circle revolved, §8.5)", "Area 4π²Rr", "area", 4.0 * PI * PI * big * small, ar, 1e-11, src_iv);
    row("Torus R = 1 m, r = 0.25 m as a rational NURBS (a circle revolved, §8.5)", "Volume 2π²Rr²", "vol", 2.0 * PI * PI * big * small * small, vo, 1e-11, src_iv);

    // Surfaces: curvatures from the fundamental forms.
    let sph = Sphere::new(f, rs);
    let k = curvatures_of(&sph.derivs(1.3, 0.4)).unwrap();
    row("Sphere r = 0.7 m", "Gaussian curvature 1/r² (fundamental forms)", "ratio", 1.0 / (rs * rs), k.gauss, 1e-12, DC);
    row("Sphere r = 0.7 m", "Mean curvature −1/r (outward normal)", "ratio", -1.0 / rs, k.mean, 1e-12, DC);
    let k = curvatures_of(&Cylinder::new(f, rc, 0.0, h).derivs(2.0, 0.5)).unwrap();
    row("Cylinder r = 0.3 m", "Mean curvature −1/2r", "ratio", -0.5 / rc, k.mean, 1e-12, DC);
    row("Cylinder r = 0.3 m", "Principal curvature across −1/r", "ratio", -1.0 / rc, k.k2, 1e-12, DC);
    let k = curvatures_of(&cone.derivs(0.5, 0.5)).unwrap();
    row("Cone, half-angle 0.4 rad, 0.5 m along its side", "Principal curvature round it −cos α/ρ", "ratio", -al.cos() / cone.radius_at(0.5), k.k2, 1e-12, DC);
    for (vv, name) in [(0.0, "Torus R = 1 m, r = 0.25 m, outer equator"), (PI, "Torus R = 1 m, r = 0.25 m, inner equator"), (PI / 3.0, "Torus R = 1 m, r = 0.25 m, at v = π/3")] {
        let k = curvatures_of(&tor.derivs(0.8, vv)).unwrap();
        let rho = big + small * vv.cos();
        row(name, "Gaussian curvature cos v / r(R + r cos v)", "ratio", vv.cos() / (small * rho), k.gauss, 1e-12, DC);
        row(name, "Mean curvature −(R + 2r cos v)/2r(R + r cos v)", "ratio", -(big + 2.0 * small * vv.cos()) / (2.0 * small * rho), k.mean, 1e-12, DC);
    }
    let ns = sph.to_nurbs();
    let k = curvatures_of(&ns.derivs(0.37, 0.61)).unwrap();
    row("Sphere r = 0.7 m as a NURBS (rational surface derivatives, A4.4)", "Gaussian curvature 1/r²", "ratio", 1.0 / (rs * rs), k.gauss, 1e-11, DC);
    let nt = tor.to_nurbs();
    let pt = nt.point(0.3, 0.2);
    let (_, vt, _) = tor.closest(pt, &tol);
    let k = curvatures_of(&nt.derivs(0.3, 0.2)).unwrap();
    row("Torus R = 1 m, r = 0.25 m as a NURBS (rational surface derivatives, A4.4)", "Gaussian curvature cos v / r(R + r cos v) at the same point", "ratio", vt.cos() / (small * (big + small * vt.cos())), k.gauss, 1e-10, DC);

    // Surfaces: projection round trips (a point off the surface along its normal).
    let cyl = Cylinder::new(f, rc, 0.0, h);
    type Trip<'a> = (&'static str, &'a dyn Surface, f64, f64, [&'static str; 2]);
    let trips: [Trip; 5] = [
        ("Sphere r = 0.7 m: a point 0.05 m off it along the normal at (1.3, 0.4)", &sph, 1.3, 0.4, ["rad", "rad"]),
        ("Cylinder r = 0.3 m: a point 0.05 m off it along the normal at (2.0, 0.5)", &cyl, 2.0, 0.5, ["rad", "len"]),
        ("Cone, half-angle 0.4 rad: a point 0.05 m off it along the normal at (4.0, 0.5)", &cone, 4.0, 0.5, ["rad", "len"]),
        ("Torus R = 1 m, r = 0.25 m: a point 0.05 m off it along the normal at (5.0, 2.5)", &tor, 5.0, 2.5, ["rad", "rad"]),
        ("Torus as a NURBS: a point 0.05 m off it along the normal at (0.3, 0.6) (point inversion, §6.1)", &nt, 0.3, 0.6, ["ratio", "ratio"]),
    ];
    for (name, s, u, vv, [ku, kv]) in trips {
        let q = s.point(u, vv) + s.normal(u, vv).unwrap() * 0.05;
        let (pu, pv, p) = s.closest(q, &tol);
        row(name, "Parameter u of the nearest point", ku, u, pu, 1e-10, HAND);
        row(name, "Parameter v of the nearest point", kv, vv, pv, 1e-10, HAND);
        row(name, "Distance to it", "len", 0.05, p.dist(q), 1e-10, HAND);
    }

    // Surfaces: the NURBS forms lie on the analytic surfaces.
    let forms: [(&'static str, &dyn Surface, f64); 5] = [
        ("Plane patch as a bilinear NURBS", &Plane::new(f, (-0.5, 0.5), (0.0, 1.0)), 1.0),
        ("Cylinder r = 0.3 m as a NURBS (a line revolved)", &cyl, rc),
        ("Cone frustum as a NURBS (a line revolved)", &cone, r1),
        ("Sphere r = 0.7 m as a NURBS (a semicircle revolved)", &sph, rs),
        ("Torus R = 1 m, r = 0.25 m as a NURBS (a circle revolved)", &tor, big),
    ];
    for (name, s, size) in forms {
        let n = s.to_nurbs();
        let [(ua, ub), (va, vb)] = n.domain();
        let mut worst: f64 = 0.0;
        for i in 0..=30 {
            for j in 0..=30 {
                let p = n.point(ua + (ub - ua) * i as f64 / 30.0, va + (vb - va) * j as f64 / 30.0);
                worst = worst.max(s.closest(p, &tol).2.dist(p));
            }
        }
        row(name, "1 + farthest of 961 NURBS points from the analytic surface / its size", "ratio", 1.0, 1.0 + worst / size, 1e-14, PT);
    }

    // Intersections against hand-derived answers.
    let flat = |o, n| Plane::new(Frame::with_z(o, n).unwrap(), (-1.0, 1.0), (-1.0, 1.0));
    let hit = |h: LineHit, i: usize| h.points().get(i).map_or(f64::NAN, |p| p.0);
    row("Line from the origin along (1, 2, 2) and the plane z = 1 m", "Parameter of the point: 1/2", "ratio", 0.5, hit(intersect::line_plane(Vec3::ZERO, v3(1.0, 2.0, 2.0), &flat(Vec3::Z, Vec3::Z), &tol), 0), 1e-15, HAND);
    let line_in = matches!(intersect::line_plane(Vec3::Z, v3(1.0, 1.0, 0.0), &flat(Vec3::Z, Vec3::Z), &tol), LineHit::Contained);
    row("Line in the plane z = 1 m", "Found to lie in it (1 = yes)", "ratio", 1.0, if line_in { 1.0 } else { 0.0 }, 0.0, HAND);
    let s2 = Sphere::new(Frame::WORLD, 2.0);
    let h2 = intersect::line_sphere(v3(-5.0, 1.0, 0.0), Vec3::X, &s2, &tol);
    row("Line y = 1 m along x and the sphere r = 2 m", "Entry parameter 5 − √3", "len", 5.0 - 3f64.sqrt(), hit(h2.clone(), 0), 1e-15, HAND);
    row("Line y = 1 m along x and the sphere r = 2 m", "Exit parameter 5 + √3", "len", 5.0 + 3f64.sqrt(), hit(h2, 1), 1e-15, HAND);
    row("Line y = 2 m along x, tangent to the sphere r = 2 m", "Number of points (one, the tangent point)", "ratio", 1.0, intersect::line_sphere(v3(-5.0, 2.0, 0.0), Vec3::X, &s2, &tol).points().len() as f64, 0.0, HAND);
    let c1 = Cylinder::new(Frame::WORLD, 1.0, 0.0, 1.0);
    let hc1 = intersect::line_cylinder(v3(-3.0, 0.0, 0.0), v3(1.0, 0.0, 1.0), &c1, &tol);
    row("Line from (−3, 0, 0) m along (1, 0, 1) and the cylinder r = 1 m about z", "Height of the entry point: 2 m", "len", 2.0, hc1.points().first().map_or(f64::NAN, |p| p.1.z), 1e-15, HAND);
    row("Line from (−3, 0, 0) m along (1, 0, 1) and the cylinder r = 1 m about z", "Chord 2√2 m", "len", 2.0 * 2f64.sqrt(), hc1.points().first().zip(hc1.points().get(1)).map_or(f64::NAN, |(a, b)| a.1.dist(b.1)), 1e-15, HAND);
    let on = matches!(intersect::line_cylinder(v3(0.0, 1.0, 0.0), Vec3::Z, &c1, &tol), LineHit::Contained);
    row("Line along the axis at the radius of the cylinder r = 1 m", "Found to lie in it (1 = yes)", "ratio", 1.0, if on { 1.0 } else { 0.0 }, 0.0, HAND);
    row("Line y = 1 m along x, tangent to the cylinder r = 1 m", "Number of points (one)", "ratio", 1.0, intersect::line_cylinder(v3(-3.0, 1.0, 0.0), Vec3::X, &c1, &tol).points().len() as f64, 0.0, HAND);
    // A section of the wrong kind leaves NaN in its rows, which fail.
    let nan = f64::NAN;
    let (py, dx) = match intersect::plane_plane(&flat(Vec3::ZERO, Vec3::Z), &flat(v3(0.0, 0.0, 3.0), v3(0.0, 1.0, 1.0)), &tol) {
        PlanePlane::Line { p, d } => (p.y, d.x.abs()),
        _ => (nan, nan),
    };
    row("Planes z = 0 and y + z = 3 m", "The line's nearest point to the origin: y = 3 m", "len", 3.0, py, 1e-15, HAND);
    row("Planes z = 0 and y + z = 3 m", "The line's direction along x: |d · x| = 1", "ratio", 1.0, dx, 1e-15, HAND);
    let par = intersect::plane_plane(&flat(Vec3::ZERO, Vec3::Z), &flat(Vec3::Z, -Vec3::Z), &tol) == PlanePlane::Parallel;
    row("Planes z = 0 and z = 1 m", "Found parallel (1 = yes)", "ratio", 1.0, if par { 1.0 } else { 0.0 }, 0.0, HAND);
    let th = PI / 3.0;
    let (ea, eb, worst) = match intersect::plane_cylinder(&flat(Vec3::ZERO, v3(-th.sin(), 0.0, th.cos())), &c1, &tol) {
        Section::Ellipse(e) => (e.a, e.b, (0..100).map(|k| { let q = e.point(k as f64 * 0.063); (q.x.hypot(q.y) - 1.0).abs() }).fold(0.0, f64::max)),
        _ => (nan, nan, nan),
    };
    row("Cylinder r = 1 m cut by a plane at 60° to its axis's normal plane", "Major semi-axis r / cos 60° = 2 m", "len", 2.0, ea, 1e-14, HAND);
    row("Cylinder r = 1 m cut by a plane at 60° to its axis's normal plane", "Minor semi-axis r = 1 m", "len", 1.0, eb, 1e-15, HAND);
    row("Cylinder r = 1 m cut by a plane at 60° to its axis's normal plane", "1 + farthest of 100 points of the ellipse from the cylinder", "ratio", 1.0, 1.0 + worst, 1e-14, HAND);
    let gap = match intersect::plane_cylinder(&flat(v3(0.5, 0.0, 0.0), Vec3::X), &c1, &tol) {
        Section::Lines(a, b) => a.o.dist(b.o),
        _ => nan,
    };
    row("Cylinder r = 1 m cut by the plane x = 0.5 m", "Distance between the two lines 2√(r² − 0.5²) = √3 m", "len", 3f64.sqrt(), gap, 1e-15, HAND);
    let tangent = matches!(intersect::plane_cylinder(&flat(v3(1.0, 0.0, 0.0), Vec3::X), &c1, &tol), Section::Line(_));
    row("Cylinder r = 1 m and the tangent plane x = 1 m", "One line (1 = yes)", "ratio", 1.0, if tangent { 1.0 } else { 0.0 }, 0.0, HAND);
    let rr = match intersect::plane_cylinder(&flat(v3(0.0, 0.0, 0.3), Vec3::Z), &c1, &tol) {
        Section::Circle(c) => c.r,
        _ => nan,
    };
    row("Cylinder r = 1 m cut across its axis at z = 0.3 m", "A circle of radius r = 1 m", "len", 1.0, rr, 1e-15, HAND);
    let (cr, cx) = match intersect::plane_sphere(&flat(v3(1.0, 1.0, 1.0), v3(1.0, 1.0, 1.0)), &s2, &tol) {
        Section::Circle(c) => (c.r, c.centre().x),
        _ => (nan, nan),
    };
    row("Sphere r = 2 m cut by the plane through (1, 1, 1) m normal to it (δ = √3 m)", "Circle radius √(r² − δ²) = 1 m", "len", 1.0, cr, 1e-15, HAND);
    row("Sphere r = 2 m cut by the plane through (1, 1, 1) m normal to it (δ = √3 m)", "Circle centre at x = 1 m", "len", 1.0, cx, 1e-15, HAND);
    let touch = matches!(intersect::plane_sphere(&flat(v3(0.0, 0.0, 2.0), Vec3::Z), &s2, &tol), Section::Point(_));
    row("Sphere r = 2 m and the tangent plane z = 2 m", "One point (1 = yes)", "ratio", 1.0, if touch { 1.0 } else { 0.0 }, 0.0, HAND);

    // Transforms.
    let a = Transform::rotation(v3(1.0, 0.0, 0.0), Vec3::Z, PI / 2.0).unwrap();
    let b = Transform::translation(v3(0.0, 0.0, 3.0));
    let p = a.then(&b).point(v3(2.0, 0.0, 0.0));
    let src_t = "Rodrigues' rotation formula; composition and inverse of rigid motions";
    row("A quarter turn about z through (1, 0, 0) m, then 3 m up, applied to (2, 0, 0) m", "x = 1 m", "len", 1.0, p.x, 1e-15, src_t);
    row("A quarter turn about z through (1, 0, 0) m, then 3 m up, applied to (2, 0, 0) m", "y = 1 m", "len", 1.0, p.y, 1e-15, src_t);
    row("A quarter turn about z through (1, 0, 0) m, then 3 m up, applied to (2, 0, 0) m", "z = 3 m", "len", 3.0, p.z, 1e-15, src_t);
    let m = Transform::rotation(v3(1.0, 2.0, 3.0), v3(1.0, 1.0, 0.0), 0.7).unwrap().then(&Transform::translation(v3(0.5, -1.0, 2.0))).then(&Transform::rotation(Vec3::ZERO, Vec3::Z, 1.9).unwrap());
    let (p1, p2) = (v3(0.3, -0.4, 1.2), v3(-2.0, 0.7, 0.1));
    row("Two turns and a move composed, applied to two points", "Distance between them kept", "len", p1.dist(p2), m.point(p1).dist(m.point(p2)), 1e-14, src_t);
    row("Two turns and a move composed, then its inverse", "The point (0.3, −0.4, 1.2) m back: z", "len", 1.2, m.inverse().point(m.point(p1)).z, 1e-14, src_t);
    let n = Transform::rotation(v3(5.0, 5.0, 5.0), Vec3::X, 0.6).unwrap().normal(Vec3::Z);
    row("The normal z turned 0.6 rad about x", "Its z: cos 0.6", "ratio", 0.6f64.cos(), n.z, 1e-15, src_t);
    row("The normal z turned 0.6 rad about x", "Its y: −sin 0.6", "ratio", -(0.6f64.sin()), n.y, 1e-15, src_t);
    row("A NURBS circle r = 0.25 m moved by the composed transform", "Length 2πr kept", "len", 2.0 * PI * r, nc.transformed(&m).length(&fine), 1e-12, src_t);
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_row_passes() {
        let rows = super::verification();
        eprintln!("{} rows", rows.len());
        for r in &rows {
            eprintln!("{:.2e}  {} — {}", r.error(), r.name, r.quantity);
        }
        for r in &rows {
            assert!(r.pass(), "{} — {}: got {} against {} (error {:.2e}, tolerance {:.0e})", r.name, r.quantity, r.got, r.expected, r.error(), r.tolerance);
        }
        assert_eq!(rows.len(), 100, "the rows of benchmark 54 (ROWS_AT_LEAST in datum-core counts them)");
        assert!((super::ellipse_perimeter(2.0, 1.0) - 9.688_448_220_547_676).abs() < 1e-14);
        assert!((super::ellipse_perimeter(1.0, 1.0) - 2.0 * std::f64::consts::PI).abs() < 1e-15);
    }
}
