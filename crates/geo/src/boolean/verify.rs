//! The Booleans' rows of the verification report (benchmark 62 in `datum-core`): a corpus of
//! overlapping solids (boxes offset, a box less a cylinder through and blind and across its
//! edge, the Steinmetz solid, a sphere less a box, a cone with a cylinder, an L-bracket with
//! cross holes, a plate with a slot over its edge, a tube with a radial hole, a box split by an
//! inclined plane, a bolt and a lens) against their exact volumes, areas, centroids and moments
//! of inertia; every result valid; a sweep of random overlapping pairs (each valid or refused
//! with a reason, never invalid, and the volumes adding up: V(A ∪ B) + V(A ∩ B) = V(A) + V(B),
//! V(A − B) = V(A) − V(A ∩ B)); names the same through a rebuild; and what is refused.
//! Lengths in metres.

use super::{boolean, split_by_plane, split_face, Op};
use crate::basics::{v3, Frame, Point3, Vec3};
use crate::brep::build::{cone, cuboid, cylinder, prism, sphere, Profile, ProfilePiece};
use crate::brep::{CurveGeom, MassProps, Solid};
use crate::curve::{Circle, Line};
use crate::verify::Row;
use std::f64::consts::PI;

const SUM: &str = "Closed form: solids added and taken away (inclusion–exclusion), the parallel-axis theorem";
const STM: &str = "The Steinmetz solid: V = 16r³/3, A = 16r², Izz = 128r⁵/45, Ixx = Iyy = 112r⁵/45";
const SPH: &str = "Archimedes: the sphere, its caps (πh²(3r − h)/3) and the lens of two spheres";
const CON: &str = "The cone and frustum, πh(R² + Rr + r²)/3, by slices";
const CRS: &str = "A cylinder across a cylinder: ∬ 2√(R² − y²) over its disc, by 64-point Gauss–Legendre";
const VAL: &str = "Mäntylä (1988), §§2.2, 10.3: closed, oriented, manifold, V − E + F − R = 2(S − H)";
const ADD: &str = "Regularised set operations (Requicha 1980): V(A ∪ B) + V(A ∩ B) = V(A) + V(B), V(A − B) = V(A) − V(A ∩ B)";
const NM: &str = "Lasting names: (feature, role), the same after a rebuild with other sizes";
const REF: &str = "Refused with the reason, not built wrong";
const HAND: &str = "Counted by hand";

/// Mass properties by closed form: volume, centroid, inertia about the centroid.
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
fn cylz(o: Vec3, r: f64, h: f64) -> M {
    let v = PI * r * r * h;
    let t = v * (3.0 * r * r + h * h) / 12.0;
    M { v, c: o + v3(0.0, 0.0, h / 2.0), i: [[t, 0.0, 0.0], [0.0, t, 0.0], [0.0, 0.0, v * r * r / 2.0]] }
}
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

fn bx(o: Point3, a: f64, b: f64, c: f64, name: &str) -> Solid {
    cuboid(&Frame { o, ..Frame::WORLD }, a, b, c, name).unwrap()
}
fn along_x(o: Point3) -> Frame {
    Frame { o, x: Vec3::Y, y: Vec3::Z, z: Vec3::X }
}
fn along_y(o: Point3) -> Frame {
    Frame { o, x: Vec3::Z, y: Vec3::X, z: Vec3::Y }
}

/// ∬ over the disc of radius a (in y, z) of the chord 2√(R² − y²) of a cylinder of radius R.
pub(crate) fn cross_volume(a: f64, r: f64) -> f64 {
    let (x, w) = crate::quad::gauss_legendre(64);
    let mut s = 0.0;
    for k in 0..16 {
        let (lo, hi) = (-PI / 2.0 + PI * k as f64 / 16.0, -PI / 2.0 + PI * (k + 1) as f64 / 16.0);
        for (xi, wi) in x.iter().zip(&w) {
            let t = 0.5 * (lo + hi) + 0.5 * (hi - lo) * xi;
            let y = a * t.sin();
            s += wi * 0.5 * (hi - lo) * 4.0 * a * a * t.cos() * t.cos() * (r * r - y * y).sqrt();
        }
    }
    s
}

/// The slot: two half circles of radius r at (x0, y) and (x1, y) joined by lines, on the plane
/// z = z0, swept up by h.
fn slot(x0: f64, x1: f64, y: f64, r: f64, z0: f64, h: f64) -> Solid {
    let fr = Frame { o: v3(0.0, 0.0, z0), ..Frame::WORLD };
    let at = |x: f64, yy: f64| fr.at(x, yy, 0.0);
    let arc = |cx: f64, t0: f64| CurveGeom::Circle(Circle { frame: Frame { o: at(cx, y), ..fr }, r, t0, t1: t0 + PI });
    let line = |a: Point3, b: Point3| CurveGeom::Line(Line { o: a, d: (b - a).unit().unwrap(), t0: 0.0, t1: a.dist(b) });
    let p = Profile {
        frame: fr,
        loops: vec![vec![
            ProfilePiece { curve: line(at(x0, y - r), at(x1, y - r)), tag: "side:0".into() },
            ProfilePiece { curve: arc(x1, -PI / 2.0), tag: "end:1".into() },
            ProfilePiece { curve: line(at(x1, y + r), at(x0, y + r)), tag: "side:1".into() },
            ProfilePiece { curve: arc(x0, PI / 2.0), tag: "end:0".into() },
        ]],
    };
    prism(&p, h, "slot", "bottom", "top").unwrap()
}

/// A random pair for the sweep (as the unit tests' sweep: two of box, cylinder, sphere and
/// cone, turned and moved at random so that they overlap).
pub(crate) fn random_pair(i: u64) -> (Solid, Solid) {
    let mut st = i.wrapping_mul(7919).wrapping_add(17);
    let mut next = move || {
        st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (st >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..3 {
        next();
    }
    let mut shape = |name: &str| -> Solid {
        let k = (next() * 4.0) as usize;
        let s = match k {
            0 => cuboid(&Frame::WORLD, 0.5 + next() * 1.5, 0.5 + next() * 1.5, 0.5 + next() * 1.5, name),
            1 => cylinder(&Frame::WORLD, 0.3 + next() * 0.7, 0.5 + next() * 1.5, name),
            2 => sphere(&Frame::WORLD, 0.3 + next() * 0.9, name),
            _ => cone(&Frame::WORLD, 0.4 + next() * 0.6, next() * 0.3, 0.5 + next() * 1.0, name),
        }
        .unwrap();
        let ax = v3(next() - 0.5, next() - 0.5, next() - 0.5);
        let t = crate::basics::Transform::rotation(Vec3::ZERO, ax, next() * 6.0).unwrap().then(&crate::basics::Transform::translation(v3(next() - 0.5, next() - 0.5, next() - 0.5) * 0.6));
        s.transformed(&t)
    };
    let a = shape("a");
    let b = shape("b");
    (a, b)
}

/// The i-th pair of the second sweep: boxes and cylinders square to the axes, on a grid of half
/// units, so that faces lie on one plane, edges along each other and corners on faces.
pub(crate) fn grid_pair(i: u64) -> (Solid, Solid) {
    let mut st = i.wrapping_mul(104729).wrapping_add(3);
    let mut next = move |n: u64| {
        st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (st >> 33) % n
    };
    let mut shape = |name: &str| -> Solid {
        let at = v3(next(5) as f64 * 0.5, next(5) as f64 * 0.5, next(5) as f64 * 0.5);
        if next(3) == 0 {
            let axis = next(3);
            let f = match axis {
                0 => along_x(at),
                1 => along_y(at),
                _ => Frame { o: at, ..Frame::WORLD },
            };
            cylinder(&f, 0.5 * (1 + next(2)) as f64, 0.5 * (1 + next(4)) as f64, name).unwrap()
        } else {
            cuboid(&Frame { o: at, ..Frame::WORLD }, 0.5 * (1 + next(4)) as f64, 0.5 * (1 + next(4)) as f64, 0.5 * (1 + next(4)) as f64, name).unwrap()
        }
    };
    let a = shape("a");
    let b = shape("b");
    (a, b)
}

/// The pairs of each sweep.
pub const SWEEP: u64 = 60;

/// The sweep: (operations answered, of them valid, refused with a reason, results returned
/// invalid, Σ(V(A∪B) + V(A∩B)), Σ(V(A) + V(B)), Σ V(A − B), Σ(V(A) − V(A∩B))) over the pairs
/// where all three were built (an empty intersection counted as 0).
pub fn sweep(n: u64, grid: bool) -> (usize, usize, usize, usize, f64, f64, f64, f64) {
    let mut out = (0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let (a, b) = if grid { grid_pair(i) } else { random_pair(i) };
        let vol = |s: &Solid| s.mass().map_or(f64::NAN, |m| m.volume);
        let (va, vb) = (vol(&a), vol(&b));
        let mut vs = [f64::NAN; 3];
        for (k, op) in [Op::Union, Op::Intersect, Op::Subtract].into_iter().enumerate() {
            out.0 += 1;
            match boolean(&a, &b, op, "op") {
                Ok(s) => {
                    if s.check().is_empty() {
                        out.1 += 1;
                        vs[k] = vol(&s);
                    } else {
                        out.3 += 1;
                    }
                }
                Err(e) => {
                    out.2 += 1;
                    if op == Op::Intersect && e.contains("do not overlap") {
                        vs[k] = 0.0;
                    }
                }
            }
        }
        if vs.iter().all(|v| v.is_finite()) {
            out.4 += vs[0] + vs[1];
            out.5 += va + vb;
            out.6 += vs[2];
            out.7 += va - vs[1];
        }
    }
    out
}

fn yes(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

/// The rows of benchmark 62.
pub fn boolean_verification() -> Vec<Row> {
    let mut v: Vec<Row> = vec![];
    let nan = f64::NAN;
    let mut valid = (0usize, 0usize);
    let mut row = |name: &'static str, quantity: &'static str, kind: &'static str, expected: f64, got: f64, tolerance: f64, source: &'static str| v.push(Row { name, quantity, kind, expected, got, tolerance, source });
    let mut check = |s: &Result<Solid, String>| -> Option<MassProps> {
        valid.1 += 1;
        let s = s.as_ref().ok()?;
        if !s.check().is_empty() {
            return None;
        }
        valid.0 += 1;
        s.mass()
    };
    type Rf<'a> = &'a mut dyn FnMut(&'static str, &'static str, &'static str, f64, f64, f64, &'static str);
    let props = |row: Rf, name: &'static str, m: &Option<MassProps>, want: M, area: Option<f64>, src: &'static str, inertia: bool| {
        let g = |f: &dyn Fn(&MassProps) -> f64| m.as_ref().map_or(f64::NAN, f);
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
        if inertia {
            for (k, q) in [(0, "Ixx about the centroid (m⁵)"), (1, "Iyy about the centroid (m⁵)"), (2, "Izz about the centroid (m⁵)")] {
                row(name, q, "ratio", want.i[k][k], g(&|m| m.inertia[k][k]), 1e-9, src);
            }
        }
    };

    // 1. Two cubes of side 2, the second moved (1, 1, 1): union, intersection, difference.
    let (a, b) = (bx(Vec3::ZERO, 2.0, 2.0, 2.0, "a"), bx(v3(1.0, 1.0, 1.0), 2.0, 2.0, 2.0, "b"));
    let (ma, mb, mc) = (boxm(Vec3::ZERO, 2.0, 2.0, 2.0), boxm(v3(1.0, 1.0, 1.0), 2.0, 2.0, 2.0), boxm(v3(1.0, 1.0, 1.0), 1.0, 1.0, 1.0));
    let m = check(&boolean(&a, &b, Op::Union, "op"));
    props(&mut row, "Cubes 2 m, one moved (1, 1, 1): A ∪ B", &m, sum(&[(1.0, ma), (1.0, mb), (-1.0, mc)]), Some(42.0), SUM, true);
    let m = check(&boolean(&a, &b, Op::Intersect, "op"));
    props(&mut row, "Cubes 2 m, one moved (1, 1, 1): A ∩ B", &m, mc, Some(6.0), SUM, true);
    let m = check(&boolean(&a, &b, Op::Subtract, "op"));
    props(&mut row, "Cubes 2 m, one moved (1, 1, 1): A − B", &m, sum(&[(1.0, ma), (-1.0, mc)]), Some(24.0), SUM, true);

    // 2. Moved along x only: faces on common planes, merged.
    let c = bx(v3(1.0, 0.0, 0.0), 2.0, 2.0, 2.0, "c");
    let r = boolean(&a, &c, Op::Union, "op");
    let f = r.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&r);
    props(&mut row, "Cubes 2 m, one moved 1 m along x: A ∪ B (faces on one plane merged)", &m, boxm(Vec3::ZERO, 3.0, 2.0, 2.0), Some(32.0), SUM, true);
    row("Cubes 2 m, one moved 1 m along x: A ∪ B (faces on one plane merged)", "Faces of the 3 × 2 × 2 box", "ratio", 6.0, f, 0.0, HAND);

    // 3. A plate less a cylinder: through, blind, across its edge.
    let plate = bx(Vec3::ZERO, 4.0, 4.0, 1.0, "p");
    let pm = boxm(Vec3::ZERO, 4.0, 4.0, 1.0);
    let m = check(&boolean(&plate, &cylinder(&Frame { o: v3(2.0, 2.0, -1.0), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap(), Op::Subtract, "op"));
    props(&mut row, "Plate 4 × 4 × 1 m less a cylinder r 1 m right through", &m, sum(&[(1.0, pm), (-1.0, cylz(v3(2.0, 2.0, 0.0), 1.0, 1.0))]), Some(48.0), SUM, true);
    let m = check(&boolean(&plate, &cylinder(&Frame { o: v3(2.0, 2.0, 0.5), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap(), Op::Subtract, "op"));
    props(&mut row, "Plate 4 × 4 × 1 m less a cylinder r 1 m, 0.5 m deep (blind)", &m, sum(&[(1.0, pm), (-1.0, cylz(v3(2.0, 2.0, 0.5), 1.0, 0.5))]), Some(48.0 - PI + PI + PI), SUM, true);
    let m = check(&boolean(&plate, &cylinder(&Frame { o: v3(4.0, 2.0, -1.0), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap(), Op::Subtract, "op"));
    props(&mut row, "Plate 4 × 4 × 1 m less a cylinder r 1 m on its edge (half of it in)", &m, M { v: 16.0 - PI / 2.0, c: Vec3::ZERO, i: [[0.0; 3]; 3] }, Some(48.0 - 2.0 - PI + PI), SUM, false);

    // 4. The Steinmetz solid.
    let (cx, cy) = (cylinder(&along_x(v3(-2.0, 0.0, 0.0)), 1.0, 4.0, "x").unwrap(), cylinder(&along_y(v3(0.0, -2.0, 0.0)), 1.0, 4.0, "y").unwrap());
    let m = check(&boolean(&cx, &cy, Op::Intersect, "op"));
    props(&mut row, "Two cylinders r 1 m, axes x and y: A ∩ B, the Steinmetz solid", &m, M { v: 16.0 / 3.0, c: Vec3::ZERO, i: [[112.0 / 45.0, 0.0, 0.0], [0.0, 112.0 / 45.0, 0.0], [0.0, 0.0, 128.0 / 45.0]] }, Some(16.0), STM, true);

    // 5. A sphere less a box: a hemisphere, a sphere less a cap.
    let sp = sphere(&Frame::WORLD, 1.0, "s").unwrap();
    let m = check(&boolean(&sp, &bx(v3(0.0, -2.0, -2.0), 3.0, 4.0, 4.0, "b"), Op::Subtract, "op"));
    let vh = 2.0 * PI / 3.0;
    props(&mut row, "Sphere r 1 m less the box on x > 0: a hemisphere", &m, M { v: vh, c: v3(-3.0 / 8.0, 0.0, 0.0), i: [[0.4 * vh, 0.0, 0.0], [0.0, vh * (0.4 - 9.0 / 64.0), 0.0], [0.0, 0.0, vh * (0.4 - 9.0 / 64.0)]] }, Some(3.0 * PI), SPH, true);
    let m = check(&boolean(&sp, &bx(v3(-2.0, -2.0, 0.5), 4.0, 4.0, 4.0, "b"), Op::Subtract, "op"));
    let cap = PI * 0.25 * (3.0 - 0.5) / 3.0;
    props(&mut row, "Sphere r 1 m less the box above z = 0.5 m (a cap h 0.5 m)", &m, M { v: 4.0 * PI / 3.0 - cap, c: Vec3::ZERO, i: [[0.0; 3]; 3] }, Some(4.0 * PI - 2.0 * PI * 0.5 + PI * 0.75), SPH, false);
    let s2 = sphere(&Frame { o: v3(1.0, 0.0, 0.0), ..Frame::WORLD }, 1.0, "t").unwrap();
    let m = check(&boolean(&sp, &s2, Op::Intersect, "op"));
    props(&mut row, "Two spheres r 1 m, centres 1 m apart: the lens A ∩ B", &m, M { v: 5.0 * PI / 12.0, c: v3(0.5, 0.0, 0.0), i: [[0.0; 3]; 3] }, Some(2.0 * 2.0 * PI * 0.5), SPH, false);

    // 6. A cylinder r 1, h 2 with a cone r 1.5 → 0 over 2 m standing on z = 1.
    let cyl = cylinder(&Frame::WORLD, 1.0, 2.0, "c").unwrap();
    let k = cone(&Frame { o: v3(0.0, 0.0, 1.0), ..Frame::WORLD }, 1.5, 0.0, 2.0, "k").unwrap();
    let overlap = PI * 2.0 / 3.0 + PI * (1.0 - 0.421875) / 2.25;
    let m = check(&boolean(&cyl, &k, Op::Union, "op"));
    props(&mut row, "Cylinder r 1 × 2 m with a cone r 1.5 × 2 m on z = 1: A ∪ B", &m, M { v: 2.0 * PI + 1.5 * PI - overlap, c: Vec3::ZERO, i: [[0.0; 3]; 3] }, None, CON, false);
    let m = check(&boolean(&cyl, &k, Op::Intersect, "op"));
    props(&mut row, "Cylinder r 1 × 2 m with a cone r 1.5 × 2 m on z = 1: A ∩ B", &m, M { v: overlap, c: Vec3::ZERO, i: [[0.0; 3]; 3] }, None, CON, false);

    // 7. An L-bracket from two boxes, a hole through each leg, square to each other.
    let base = bx(Vec3::ZERO, 4.0, 2.0, 0.5, "base");
    let up = bx(Vec3::ZERO, 0.5, 2.0, 3.0, "up");
    let l = boolean(&base, &up, Op::Union, "op");
    let lm = sum(&[(1.0, boxm(Vec3::ZERO, 4.0, 2.0, 0.5)), (1.0, boxm(v3(0.0, 0.0, 0.5), 0.5, 2.0, 2.5))]);
    let fl = l.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&l);
    props(&mut row, "L-bracket: base 4 × 2 × 0.5 m ∪ upright 0.5 × 2 × 3 m", &m, lm, Some(2.0 * (4.0 * 0.5 + 0.5 * 2.5) + 2.0 * (4.0 + 3.0 + 0.5 + 2.5 + 3.5 + 0.5)), SUM, true);
    row("L-bracket: base 4 × 2 × 0.5 m ∪ upright 0.5 × 2 × 3 m", "Faces: 2 ends and 6 sides of the L", "ratio", 8.0, fl, 0.0, HAND);
    let h1 = cylinder(&Frame { o: v3(2.5, 1.0, -1.0), ..Frame::WORLD }, 0.3, 3.0, "h1").unwrap();
    let h2 = cylinder(&along_x(v3(-1.0, 1.0, 2.0)), 0.3, 3.0, "h2").unwrap();
    let r = l.clone().and_then(|s| boolean(&s, &h1, Op::Subtract, "op")).and_then(|s| boolean(&s, &h2, Op::Subtract, "op"));
    let fr = r.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&r);
    let cx2 = M { v: PI * 0.09 * 0.5, c: v3(0.25, 1.0, 2.0), i: [[PI * 0.09 * 0.5 * 0.09 / 2.0, 0.0, 0.0], [0.0, PI * 0.09 * 0.5 * (3.0 * 0.09 + 0.25) / 12.0, 0.0], [0.0, 0.0, PI * 0.09 * 0.5 * (3.0 * 0.09 + 0.25) / 12.0]] };
    props(&mut row, "L-bracket with a hole r 0.3 m through the base (z) and one through the upright (x)", &m, sum(&[(1.0, lm), (-1.0, cylz(v3(2.5, 1.0, 0.0), 0.3, 0.5)), (-1.0, cx2)]), None, SUM, true);
    row("L-bracket with a hole r 0.3 m through the base (z) and one through the upright (x)", "Faces: the L's 8 and two hole walls", "ratio", 10.0, fr, 0.0, HAND);

    // 8. A plate with a slot over its edge.
    let p2 = bx(Vec3::ZERO, 4.0, 2.0, 0.5, "p");
    let m = check(&boolean(&p2, &slot(3.0, 5.0, 1.0, 0.3, -1.0, 3.0), Op::Subtract, "op"));
    props(&mut row, "Plate 4 × 2 × 0.5 m, a slot 0.6 m wide over its edge (a half circle and 1 m inside)", &m, M { v: 4.0 - (0.045 * PI + 0.6) * 0.5, c: Vec3::ZERO, i: [[0.0; 3]; 3] }, Some(2.0 * (8.0 + 2.0 + 1.0) - 2.0 * (0.045 * PI + 0.6) - 0.6 * 0.5 + (PI * 0.3 + 2.0) * 0.5), SUM, false);

    // 9. A tube with a radial hole (cylinders across each other: traced, not closed form).
    let tube = boolean(&cylinder(&Frame::WORLD, 1.0, 4.0, "t").unwrap(), &cylinder(&Frame { o: v3(0.0, 0.0, -1.0), ..Frame::WORLD }, 0.6, 6.0, "i").unwrap(), Op::Subtract, "op");
    let vt = PI * (1.0 - 0.36) * 4.0;
    let m = check(&tube);
    props(&mut row, "Tube r 0.6–1 m, 4 m long", &m, M { v: vt, c: v3(0.0, 0.0, 2.0), i: [[0.0; 3]; 3] }, Some(2.0 * PI * 1.6 * 4.0 + 2.0 * PI * 0.64), SUM, false);
    let r = tube.and_then(|t| boolean(&t, &cylinder(&along_x(v3(-2.0, 0.0, 2.0)), 0.3, 4.0, "h").unwrap(), Op::Subtract, "op"));
    let m = check(&r);
    props(&mut row, "Tube r 0.6–1 m with a radial hole r 0.3 m through both walls", &m, M { v: vt - (cross_volume(0.3, 1.0) - cross_volume(0.3, 0.6)), c: v3(0.0, 0.0, 2.0), i: [[0.0; 3]; 3] }, None, CRS, false);

    // 10. A box split by an inclined plane; a face split by a plane.
    let a2 = bx(Vec3::ZERO, 2.0, 1.0, 1.0, "a");
    let (lo, hi) = match split_by_plane(&a2, v3(1.0, 0.0, 0.0), v3(1.0, 0.0, 1.0), "split") {
        Ok((x, y)) => (Ok(x), Ok(y)),
        Err(e) => (Err(e.clone()), Err(e)),
    };
    let ml = check(&lo);
    let mh = check(&hi);
    let w = M { v: 0.5, c: v3(1.0 / 3.0, 0.5, 1.0 / 3.0), i: [[0.0; 3]; 3] };
    props(&mut row, "Box 2 × 1 × 1 m split by the plane x + z = 1: the wedge below", &ml, w, Some(0.5 + 0.5 + 1.0 + 1.0 + 2f64.sqrt()), HAND, false);
    props(&mut row, "Box 2 × 1 × 1 m split by the plane x + z = 1: the piece above", &mh, M { v: 1.5, c: (v3(1.0, 0.5, 0.5) * 2.0 - w.c * 0.5) / 1.5, i: [[0.0; 3]; 3] }, None, HAND, false);
    let sf = split_face(&a2, a2.face_named("+Z").unwrap(), v3(1.0, 0.0, 0.0), Vec3::X, "sf");
    let names = sf.as_ref().map(|s| s.names().0.iter().map(|n| n.role.clone()).collect::<Vec<_>>()).unwrap_or_default();
    let fs = sf.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&sf);
    row("Box 2 × 1 × 1 m, its top split by the plane x = 1", "Volume unchanged (m³)", "vol", 2.0, m.as_ref().map_or(nan, |m| m.volume), 1e-12, HAND);
    row("Box 2 × 1 × 1 m, its top split by the plane x = 1", "Faces: 6 and the top in two", "ratio", 7.0, fs, 0.0, HAND);
    row("Box 2 × 1 × 1 m, its top split by the plane x = 1", "The pieces named by the faces beside them, +Z#[a:-X] and +Z#[a:+X] (1 = yes)", "ratio", 1.0, yes(names.contains(&"+Z#[a:-X]".to_string()) && names.contains(&"+Z#[a:+X]".to_string())), 0.0, NM);

    // 11. Touching solids: a bolt (head on shank, meeting in a disc), cubes face to face.
    let shank = cylinder(&Frame::WORLD, 0.4, 2.0, "shank").unwrap();
    let head = cylinder(&Frame { o: v3(0.0, 0.0, 2.0), ..Frame::WORLD }, 0.65, 0.5, "head").unwrap();
    let r = boolean(&head, &shank, Op::Union, "op");
    let fb = r.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&r);
    props(&mut row, "Bolt: a head r 0.65 × 0.5 m on a shank r 0.4 × 2 m, meeting in a disc", &m, sum(&[(1.0, cylz(Vec3::ZERO, 0.4, 2.0)), (1.0, cylz(v3(0.0, 0.0, 2.0), 0.65, 0.5))]), Some(PI * 0.16 + 2.0 * PI * 0.4 * 2.0 + PI * (0.4225 - 0.16) + PI * 0.4225 + 2.0 * PI * 0.65 * 0.5), SUM, true);
    row("Bolt: a head r 0.65 × 0.5 m on a shank r 0.4 × 2 m, meeting in a disc", "Faces: the shank's end and side, the head's annulus, side and top", "ratio", 5.0, fb, 0.0, HAND);
    let (u1, u2) = (bx(Vec3::ZERO, 1.0, 1.0, 1.0, "u"), bx(v3(1.0, 0.0, 0.0), 1.0, 1.0, 1.0, "w"));
    let r = boolean(&u1, &u2, Op::Union, "op");
    let fu = r.as_ref().map_or(nan, |s| s.counts().f as f64);
    let m = check(&r);
    row("Unit cubes face to face: A ∪ B", "Volume (m³)", "vol", 2.0, m.as_ref().map_or(nan, |m| m.volume), 1e-12, SUM);
    row("Unit cubes face to face: A ∪ B", "Faces of the 2 × 1 × 1 box", "ratio", 6.0, fu, 0.0, HAND);

    // 12. The random sweep.
    let (n, ok, refused, invalid, uv, ab, dv, aminus) = sweep(SWEEP, false);
    row("Random sweep: 60 pairs of box, cylinder, sphere and cone, turned and moved, each ∪, ∩, −", "Results returned invalid (each valid or refused)", "ratio", 0.0, invalid as f64, 0.0, VAL);
    row("Random sweep: 60 pairs of box, cylinder, sphere and cone, turned and moved, each ∪, ∩, −", "Operations answered (of 180)", "ratio", n as f64, (ok + refused + invalid) as f64, 0.0, HAND);
    row("Random sweep: 60 pairs of box, cylinder, sphere and cone, turned and moved, each ∪, ∩, −", "At least 90 % built, the rest refused with a reason (1 = yes)", "ratio", 1.0, yes(ok as f64 >= 0.9 * n as f64), 0.0, REF);
    row("Random sweep: 60 pairs of box, cylinder, sphere and cone, turned and moved, each ∪, ∩, −", "Σ V(A ∪ B) + V(A ∩ B) against Σ V(A) + V(B) (m³)", "vol", ab, uv, 1e-8, ADD);
    row("Random sweep: 60 pairs of box, cylinder, sphere and cone, turned and moved, each ∪, ∩, −", "Σ V(A − B) against Σ V(A) − V(A ∩ B) (m³)", "vol", aminus, dv, 1e-8, ADD);

    let (n, ok, refused, invalid, uv, ab, dv, aminus) = sweep(SWEEP, true);
    let _ = (ok, refused);
    row("Grid sweep: 60 pairs of boxes and cylinders square to the axes on a half-unit grid (faces on one plane, edges along each other, tangent touches)", "Results returned invalid (each valid or refused)", "ratio", 0.0, invalid as f64, 0.0, VAL);
    row("Grid sweep: 60 pairs of boxes and cylinders square to the axes on a half-unit grid (faces on one plane, edges along each other, tangent touches)", "Σ V(A ∪ B) + V(A ∩ B) against Σ V(A) + V(B) (m³)", "vol", ab, uv, 1e-9, ADD);
    row("Grid sweep: 60 pairs of boxes and cylinders square to the axes on a half-unit grid (faces on one plane, edges along each other, tangent touches)", "Σ V(A − B) against Σ V(A) − V(A ∩ B) (m³)", "vol", aminus, dv, 1e-9, ADD);
    let _ = n;

    // 13. Names through a rebuild, by the window's commands: a cut across a plate's edge, the
    // plate made thinner.
    {
        use crate::feature::session::Session;
        use serde_json::json;
        let mut s = Session::new();
        let script = [
            ("sketch.create", json!({"plane": "XY"})),
            ("sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]})),
            ("sketch.finish", json!({})),
            ("solid.extrude", json!({"distance": 10.0, "direction": "positive"})),
            ("sketch.create", json!({"plane": "XY"})),
            ("sketch.circle.center", json!({"center": [40, 10], "radius": 5})),
            ("sketch.finish", json!({})),
            ("solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "cut"})),
        ];
        let built = script.iter().all(|(id, p)| s.run(id, p).is_ok());
        let names = |s: &Session| {
            let mut v: Vec<String> = s.bodies().iter().flat_map(|b| b.solid.names().0.into_iter().map(|n| n.to_string())).collect();
            v.sort();
            v
        };
        let n0 = names(&s);
        let vol = |s: &Session| s.bodies().first().and_then(|b| b.solid.mass()).map_or(nan, |m| m.volume);
        row("Plate 40 × 20 × 10 mm, a Ø10 cut over its edge by the window's commands", "Volume (m³)", "vol", (8000.0 - PI * 25.0 * 10.0 / 2.0) * 1e-9, if built { vol(&s) } else { nan }, 1e-9, SUM);
        let _ = s.run("timeline.edit", &json!({"feature": 2, "set": {"extent.distance": "8"}}));
        row("…the plate made 8 mm thick (the cut follows)", "Volume (m³)", "vol", (6400.0 - PI * 25.0 * 8.0 / 2.0) * 1e-9, vol(&s), 1e-9, SUM);
        row("…the plate made 8 mm thick (the cut follows)", "Every face keeps its name (1 = yes)", "ratio", 1.0, yes(!n0.is_empty() && names(&s) == n0), 0.0, NM);
        let side_pieces = n0.iter().filter(|n| n.contains("side:l2#[F2:side:l1]") || n.contains("side:l2#[F2:side:l3]")).count();
        row("…the plate made 8 mm thick (the cut follows)", "The side cut in two, named by the sides beside each piece", "ratio", 2.0, side_pieces as f64, 0.0, NM);
    }

    // 14. Refused, with the reason.
    let e = bx(v3(1.0, 1.0, 0.0), 1.0, 1.0, 1.0, "e");
    let edge = boolean(&u1, &e, Op::Union, "op");
    row("Refused: unit cubes touching along an edge only, A ∪ B", "Refused, not returned invalid (1 = yes)", "ratio", 1.0, yes(edge.is_err()), 0.0, REF);
    let k2 = bx(v3(1.0, 1.0, 1.0), 1.0, 1.0, 1.0, "k");
    let corner = boolean(&u1, &k2, Op::Union, "op");
    row("Refused: unit cubes touching at a corner only, A ∪ B", "Refused, not returned invalid (1 = yes)", "ratio", 1.0, yes(corner.is_err()), 0.0, REF);
    let ell = {
        let fr = Frame::WORLD;
        let p = Profile { frame: fr, loops: vec![vec![ProfilePiece { curve: CurveGeom::Ellipse(crate::curve::Ellipse { frame: fr, a: 1.0, b: 0.5, t0: 0.0, t1: 2.0 * PI }), tag: "e".into() }]] };
        prism(&p, 1.0, "ell", "bottom", "top").unwrap()
    };
    let nurbs = boolean(&ell, &u1, Op::Subtract, "op");
    row("Refused: an elliptic cylinder (a free-form NURBS side) less a cube", "Refused, saying why (1 = yes)", "ratio", 1.0, yes(nurbs.as_ref().err().is_some_and(|e| e.contains("NURBS"))), 0.0, REF);
    let apart = boolean(&u1, &bx(v3(5.0, 0.0, 0.0), 1.0, 1.0, 1.0, "f"), Op::Intersect, "op");
    row("Refused: the intersection of cubes 4 m apart", "Refused: nothing would be left (1 = yes)", "ratio", 1.0, yes(apart.as_ref().err().is_some_and(|e| e.contains("nothing"))), 0.0, REF);

    let (n_ok, n_all) = valid;
    row("Every result of the corpus above", "Valid by the checker", "ratio", n_all as f64, n_ok as f64, 0.0, VAL);
    v
}
