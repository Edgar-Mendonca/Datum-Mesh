//! Constraints and dimensions as residual equations (Light and Gossard 1982): each is zero when
//! it holds. Written once over `Real`, so the same code gives the value (f64) and the exact row of
//! the Jacobian (`Dual`). Residuals that are naturally without units (the sine between two lines)
//! are multiplied by the sketch's size, so every equation is a length and one tolerance serves.

use super::dual::Real;
use super::{Geom, Sketch};

/// What a constraint ties: a point or a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ent {
    P(usize),
    C(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Two points at one place.
    Coincident(usize, usize),
    /// A point on a curve (a line taken as infinite, an arc as its circle).
    OnCurve(usize, usize),
    /// A line level, or upright.
    Horizontal(usize),
    Vertical(usize),
    /// Two points level with each other, or upright.
    HPoints(usize, usize),
    VPoints(usize, usize),
    Parallel(usize, usize),
    Perpendicular(usize, usize),
    /// Two lines on one line.
    Collinear(usize, usize),
    /// Two lines of one length, or two round curves of one radius.
    Equal(usize, usize),
    /// Two round curves (or ellipses) about one centre.
    Concentric(usize, usize),
    /// A point at the middle of a line.
    Midpoint(usize, usize),
    /// Two points mirrored in a line.
    Symmetric(usize, usize, usize),
    /// A line and a round curve, or two round curves, touching: the centre's signed distance from
    /// the line is s₀ r; two centres are s₀r₁ + s₁r₂ apart (1, 1 outside; ±1, ∓1 inside).
    Tangent(usize, usize, [f64; 2]),
    /// Variables held at their values (a point, or every variable of a curve).
    Fix(Ent, Vec<(usize, f64)>),
    /// Dimensions.
    Distance(usize, usize, f64),
    /// q.x − p.x = s d (s = ±1, the side it was placed on).
    HDistance(usize, usize, f64, f64),
    VDistance(usize, usize, f64, f64),
    /// A point's signed distance from a line, s d.
    PointLine(usize, usize, f64, f64),
    Radius(usize, f64),
    Diameter(usize, f64),
    /// The angle θ (signed, anticlockwise) from line a's direction (× fa) to line b's (× fb).
    Angle { a: usize, b: usize, fa: f64, fb: f64, theta: f64 },
    /// The signed angle from the x axis to a line's direction.
    LineAngle(usize, f64),
    /// Pattern and offset ties (not shown on the sheet): q = p + d.
    Translated(usize, usize, [f64; 2]),
    /// q = c + R(θ)(p − c).
    Rotated { src: usize, dst: usize, centre: usize, angle: f64 },
    /// Two curves' sizes (a circle's radius, an ellipse's minor radius) equal.
    SameScalar(usize, usize),
    /// Radius of b = radius of a + δ.
    RadiusOffset(usize, usize, f64),
    /// q square across curve c from p: (q − p)·(line direction) = 0, or q on the ray from a round
    /// curve's centre through p.
    Across(usize, usize, usize),
}

impl Kind {
    pub fn ents(&self) -> Vec<Ent> {
        use Ent::*;
        use Kind::*;
        match self {
            Coincident(p, q) | HPoints(p, q) | VPoints(p, q) | Distance(p, q, _) | HDistance(p, q, ..) | VDistance(p, q, ..) => vec![P(*p), P(*q)],
            OnCurve(p, c) | Midpoint(p, c) | PointLine(p, c, ..) => vec![P(*p), C(*c)],
            Horizontal(c) | Vertical(c) | Radius(c, _) | Diameter(c, _) | LineAngle(c, _) => vec![C(*c)],
            Parallel(a, b) | Perpendicular(a, b) | Collinear(a, b) | Equal(a, b) | Concentric(a, b) | Tangent(a, b, _) | Angle { a, b, .. } => vec![C(*a), C(*b)],
            Symmetric(p, q, l) | Across(p, q, l) => vec![P(*p), P(*q), C(*l)],
            Fix(e, _) => vec![*e],
            Translated(p, q, _) => vec![P(*p), P(*q)],
            Rotated { src, dst, centre, .. } => vec![P(*src), P(*dst), P(*centre)],
            SameScalar(a, b) | RadiusOffset(a, b, _) => vec![C(*a), C(*b)],
        }
    }
    pub fn is_dimension(&self) -> bool {
        matches!(self, Kind::Distance(..) | Kind::HDistance(..) | Kind::VDistance(..) | Kind::PointLine(..) | Kind::Radius(..) | Kind::Diameter(..) | Kind::Angle { .. } | Kind::LineAngle(..))
    }
    pub fn is_angle(&self) -> bool {
        matches!(self, Kind::Angle { .. } | Kind::LineAngle(..))
    }
    /// A dimension's value (lengths; angles in radians, positive).
    pub fn value(&self) -> Option<f64> {
        match self {
            Kind::Distance(_, _, d) | Kind::HDistance(_, _, d, _) | Kind::VDistance(_, _, d, _) | Kind::PointLine(_, _, d, _) | Kind::Radius(_, d) | Kind::Diameter(_, d) => Some(*d),
            Kind::Angle { theta, .. } | Kind::LineAngle(_, theta) => Some(theta.abs()),
            _ => None,
        }
    }
    /// A dimension given a new value (an angle keeps its sense).
    pub fn set_value(&mut self, v: f64) {
        match self {
            Kind::Distance(_, _, d) | Kind::HDistance(_, _, d, _) | Kind::VDistance(_, _, d, _) | Kind::PointLine(_, _, d, _) | Kind::Radius(_, d) | Kind::Diameter(_, d) => *d = v,
            Kind::Angle { theta, .. } | Kind::LineAngle(_, theta) => *theta = if *theta < 0.0 { -v } else { v },
            _ => {}
        }
    }
    /// The name the window shows.
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Coincident(..) => "Coincident",
            Kind::OnCurve(..) => "PointOnCurve",
            Kind::Horizontal(..) => "Horizontal",
            Kind::Vertical(..) => "Vertical",
            Kind::HPoints(..) => "HorizontalPoints",
            Kind::VPoints(..) => "VerticalPoints",
            Kind::Parallel(..) => "Parallel",
            Kind::Perpendicular(..) => "Perpendicular",
            Kind::Collinear(..) => "Collinear",
            Kind::Equal(..) => "Equal",
            Kind::Concentric(..) => "Concentric",
            Kind::Midpoint(..) => "MidPoint",
            Kind::Symmetric(..) => "Symmetry",
            Kind::Tangent(..) => "Tangent",
            Kind::Fix(..) => "Fix",
            Kind::Distance(..) | Kind::PointLine(..) => "Distance",
            Kind::HDistance(..) => "HorizontalDistance",
            Kind::VDistance(..) => "VerticalDistance",
            Kind::Radius(..) => "Radius",
            Kind::Diameter(..) => "Diameter",
            Kind::Angle { .. } | Kind::LineAngle(..) => "Angle",
            Kind::Translated(..) | Kind::Rotated { .. } => "Pattern",
            Kind::SameScalar(..) => "Equal",
            Kind::RadiusOffset(..) | Kind::Across(..) => "Offset",
        }
    }
    /// Whether it involves curve `c` or one of the points `pts`.
    pub fn touches(&self, c: usize, pts: &[usize]) -> bool {
        self.ents().iter().any(|e| match e {
            Ent::C(k) => *k == c,
            Ent::P(p) => pts.contains(p),
        })
    }
    /// The same constraint on curve `to` where it was on `from`.
    pub fn map_curve(&mut self, from: usize, to: usize) {
        let m = |c: &mut usize| {
            if *c == from {
                *c = to;
            }
        };
        match self {
            Kind::OnCurve(_, c) | Kind::Horizontal(c) | Kind::Vertical(c) | Kind::Midpoint(_, c) | Kind::PointLine(_, c, ..) | Kind::Radius(c, _) | Kind::Diameter(c, _) | Kind::LineAngle(c, _) | Kind::Symmetric(_, _, c) | Kind::Across(_, _, c) => m(c),
            Kind::Parallel(a, b) | Kind::Perpendicular(a, b) | Kind::Collinear(a, b) | Kind::Equal(a, b) | Kind::Concentric(a, b) | Kind::Tangent(a, b, _) | Kind::SameScalar(a, b) | Kind::RadiusOffset(a, b, _) | Kind::Angle { a, b, .. } => {
                m(a);
                m(b);
            }
            Kind::Fix(Ent::C(c), _) => m(c),
            _ => {}
        }
    }
    /// Checks that the curves are of the kinds it needs; the message for the user if not.
    pub fn check(&self, sk: &Sketch) -> Result<(), String> {
        let g = |c: usize| &sk.curves[c].geom;
        let line = |c: usize| g(c).is_line();
        let round = |c: usize| g(c).is_round();
        let ok = match self {
            Kind::OnCurve(_, c) => matches!(g(*c), Geom::Line { .. } | Geom::Circle { .. } | Geom::Arc { .. } | Geom::Ellipse { .. }),
            Kind::Horizontal(c) | Kind::Vertical(c) | Kind::LineAngle(c, _) => line(*c),
            Kind::Parallel(a, b) | Kind::Perpendicular(a, b) | Kind::Collinear(a, b) | Kind::Angle { a, b, .. } => line(*a) && line(*b),
            Kind::Midpoint(_, l) | Kind::Symmetric(_, _, l) | Kind::PointLine(_, l, ..) => line(*l),
            Kind::Equal(a, b) => (line(*a) && line(*b)) || (round(*a) && round(*b)),
            Kind::Concentric(a, b) => [*a, *b].iter().all(|&c| round(c) || matches!(g(c), Geom::Ellipse { .. })),
            Kind::Tangent(a, b, _) => (line(*a) && round(*b)) || (round(*a) && line(*b)) || (round(*a) && round(*b)),
            Kind::Radius(c, _) | Kind::Diameter(c, _) => round(*c),
            Kind::RadiusOffset(a, b, _) => round(*a) && round(*b),
            Kind::SameScalar(a, b) => !g(*a).scalars().is_empty() && g(*a).scalars().len() == g(*b).scalars().len(),
            Kind::Across(_, _, c) => line(*c) || round(*c),
            _ => true,
        };
        if ok { Ok(()) } else { Err(format!("{} cannot be put on these curves.", self.name())) }
    }
    /// The variables its residuals depend on.
    pub fn vars(&self, sk: &Sketch) -> Vec<usize> {
        let mut v = vec![];
        if let Kind::Fix(_, vals) = self {
            return vals.iter().map(|x| x.0).collect();
        }
        for e in self.ents() {
            match e {
                Ent::P(p) => v.extend([sk.points[p], sk.points[p] + 1]),
                Ent::C(c) => {
                    for p in sk.curves[c].geom.points() {
                        v.extend([sk.points[p], sk.points[p] + 1]);
                    }
                    v.extend(sk.curves[c].geom.scalars().iter().map(|&s| sk.scalars[s]));
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }
    /// Its residuals, with `g` giving each variable's value, appended to `out`.
    pub fn residual<T: Real>(&self, sk: &Sketch, g: &dyn Fn(usize) -> T, scale: f64, out: &mut Vec<T>) {
        let p = |i: usize| (g(sk.points[i]), g(sk.points[i] + 1));
        let line = |c: usize| match sk.curves[c].geom {
            Geom::Line { a, b } => (p(a), p(b)),
            _ => ((T::k(0.0), T::k(0.0)), (T::k(1.0), T::k(0.0))),
        };
        let round = |c: usize| match sk.curves[c].geom {
            Geom::Circle { c, r } => (p(c), g(sk.scalars[r])),
            Geom::Arc { c, s, .. } => {
                let (cc, ss) = (p(c), p(s));
                (cc, len(sub(ss, cc)))
            }
            Geom::Ellipse { c, .. } => (p(c), T::k(0.0)),
            _ => ((T::k(0.0), T::k(0.0)), T::k(0.0)),
        };
        let l = T::k(scale);
        match self {
            Kind::Coincident(a, b) => {
                let (a, b) = (p(*a), p(*b));
                out.push(b.0 - a.0);
                out.push(b.1 - a.1);
            }
            Kind::OnCurve(q, c) => {
                let q = p(*q);
                match sk.curves[*c].geom {
                    Geom::Line { .. } => out.push(off_line(q, line(*c))),
                    Geom::Ellipse { c, m, b } => {
                        // In the ellipse's frame: X²/a² + Y²/b² = 1, times a so it is a length.
                        let (cc, mm, bb) = (p(c), p(m), g(sk.scalars[b]));
                        let u = sub(mm, cc);
                        let a = len(u);
                        let d = sub(q, cc);
                        let x = dot(d, u) / a;
                        let y = cross(u, d) / a;
                        out.push((x * x / (a * a) + y * y / (bb * bb) - T::k(1.0)) * a * T::k(0.5));
                    }
                    _ => {
                        let (cc, r) = round(*c);
                        out.push(len(sub(q, cc)) - r);
                    }
                }
            }
            Kind::Horizontal(c) => {
                let (a, b) = line(*c);
                out.push(b.1 - a.1);
            }
            Kind::Vertical(c) => {
                let (a, b) = line(*c);
                out.push(b.0 - a.0);
            }
            Kind::HPoints(a, b) => out.push(p(*b).1 - p(*a).1),
            Kind::VPoints(a, b) => out.push(p(*b).0 - p(*a).0),
            Kind::Parallel(a, b) | Kind::Perpendicular(a, b) => {
                let (u, v) = (dir(line(*a)), dir(line(*b)));
                let w = if matches!(self, Kind::Parallel(..)) { cross(u, v) } else { dot(u, v) };
                out.push(w / (len(u) * len(v)) * l);
            }
            Kind::Collinear(a, b) => {
                let la = line(*a);
                let (q0, q1) = line(*b);
                out.push(off_line(q0, la));
                out.push(off_line(q1, la));
            }
            Kind::Equal(a, b) => {
                if sk.curves[*a].geom.is_line() {
                    out.push(len(dir(line(*a))) - len(dir(line(*b))));
                } else {
                    out.push(round(*a).1 - round(*b).1);
                }
            }
            Kind::Concentric(a, b) => {
                let (ca, cb) = (round(*a).0, round(*b).0);
                out.push(cb.0 - ca.0);
                out.push(cb.1 - ca.1);
            }
            Kind::Midpoint(q, c) => {
                let (q, (a, b)) = (p(*q), line(*c));
                let h = T::k(0.5);
                out.push(q.0 - (a.0 + b.0) * h);
                out.push(q.1 - (a.1 + b.1) * h);
            }
            Kind::Symmetric(q0, q1, c) => {
                let (q0, q1, ln) = (p(*q0), p(*q1), line(*c));
                let h = T::k(0.5);
                let m = ((q0.0 + q1.0) * h, (q0.1 + q1.1) * h);
                let d = dir(ln);
                out.push(off_line(m, ln));
                out.push(dot(sub(q1, q0), d) / len(d));
            }
            Kind::Tangent(a, b, s) => {
                let (ga, gb) = (&sk.curves[*a].geom, &sk.curves[*b].geom);
                // Joined end to end, tangency is a direction at the joint (the distance form
                // has no gradient there: the centre's distance from the line is greatest at the
                // foot of the perpendicular).
                if let Some(q) = shared_end(ga, gb).or_else(|| end_on(sk, *a, *b)) {
                    let pq = p(q);
                    if ga.is_line() || gb.is_line() {
                        let (ln, rc) = if ga.is_line() { (*a, *b) } else { (*b, *a) };
                        let d = dir(line(ln));
                        out.push(dot(sub(pq, round(rc).0), d) / len(d));
                    } else {
                        let (c1, c2) = (round(*a).0, round(*b).0);
                        let u = sub(c2, c1);
                        out.push(cross(u, sub(pq, c1)) / len(u));
                    }
                    return;
                }
                if ga.is_line() || gb.is_line() {
                    let (ln, rc) = if ga.is_line() { (*a, *b) } else { (*b, *a) };
                    let (c, r) = round(rc);
                    out.push(off_line(c, line(ln)) - r * T::k(s[0]));
                } else {
                    let ((c1, r1), (c2, r2)) = (round(*a), round(*b));
                    out.push(len(sub(c2, c1)) - (r1 * T::k(s[0]) + r2 * T::k(s[1])));
                }
            }
            Kind::Fix(_, vals) => {
                for &(v, x) in vals {
                    out.push(g(v) - T::k(x));
                }
            }
            Kind::Distance(a, b, d) => out.push(len(sub(p(*b), p(*a))) - T::k(*d)),
            Kind::HDistance(a, b, d, s) => out.push(p(*b).0 - p(*a).0 - T::k(d * s)),
            Kind::VDistance(a, b, d, s) => out.push(p(*b).1 - p(*a).1 - T::k(d * s)),
            Kind::PointLine(q, c, d, s) => out.push(off_line(p(*q), line(*c)) - T::k(d * s)),
            Kind::Radius(c, r) => out.push(round(*c).1 - T::k(*r)),
            Kind::Diameter(c, d) => out.push(round(*c).1 * T::k(2.0) - T::k(*d)),
            Kind::Angle { a, b, fa, fb, theta } => {
                let u = scale2(dir(line(*a)), *fa);
                let v = scale2(dir(line(*b)), *fb);
                out.push(sin_off(u, v, *theta) * l);
            }
            Kind::LineAngle(c, theta) => {
                let v = dir(line(*c));
                out.push(sin_off((T::k(1.0), T::k(0.0)), v, *theta) * l);
            }
            Kind::Translated(a, b, d) => {
                let (a, b) = (p(*a), p(*b));
                out.push(b.0 - a.0 - T::k(d[0]));
                out.push(b.1 - a.1 - T::k(d[1]));
            }
            Kind::Rotated { src, dst, centre, angle } => {
                let (s, d, c) = (p(*src), p(*dst), p(*centre));
                let (co, si) = (T::k(angle.cos()), T::k(angle.sin()));
                let r = sub(s, c);
                out.push(d.0 - (c.0 + co * r.0 - si * r.1));
                out.push(d.1 - (c.1 + si * r.0 + co * r.1));
            }
            Kind::SameScalar(a, b) => {
                let s = |c: usize| g(sk.scalars[sk.curves[c].geom.scalars()[0]]);
                out.push(s(*b) - s(*a));
            }
            Kind::RadiusOffset(a, b, d) => out.push(round(*b).1 - round(*a).1 - T::k(*d)),
            Kind::Across(q0, q1, c) => {
                let (q0, q1) = (p(*q0), p(*q1));
                if sk.curves[*c].geom.is_line() {
                    let d = dir(line(*c));
                    out.push(dot(sub(q1, q0), d) / len(d));
                } else {
                    let cc = round(*c).0;
                    let u = sub(q0, cc);
                    out.push(cross(u, sub(q1, cc)) / len(u));
                }
            }
        }
    }
    /// What a dimension measures now (lengths; an angle in radians, signed as it is held).
    pub fn measure(&self, sk: &Sketch) -> Option<f64> {
        let mut k = self.clone();
        k.set_value(0.0);
        let mut out: Vec<f64> = vec![];
        let g = |v: usize| sk.vars[v];
        match &k {
            Kind::Angle { a, b, fa, fb, .. } => {
                let (ua, ub) = (sk.ends(*a)?, sk.ends(*b)?);
                let u = (ua.1 - ua.0) * *fa;
                let v = (ub.1 - ub.0) * *fb;
                Some(u.cross(v).atan2(u.dot(v)).abs())
            }
            Kind::LineAngle(c, _) => {
                let (a, b) = sk.ends(*c)?;
                let v = b - a;
                Some(v.y.atan2(v.x).abs())
            }
            Kind::HDistance(.., s) | Kind::VDistance(.., s) | Kind::PointLine(.., s) => {
                let s = *s;
                k.residual(sk, &g, 1.0, &mut out);
                Some(out[0] * s)
            }
            _ if k.is_dimension() => {
                k.residual(sk, &g, 1.0, &mut out);
                Some(out[0])
            }
            _ => None,
        }
    }
}

/// A point two curves both end at (a line's or an arc's end), if any.
pub fn shared_end(a: &Geom, b: &Geom) -> Option<usize> {
    let ends = |g: &Geom| match *g {
        Geom::Line { a, b } => vec![a, b],
        Geom::Arc { s, e, .. } => vec![s, e],
        _ => vec![],
    };
    let eb = ends(b);
    ends(a).into_iter().find(|p| eb.contains(p))
}

/// An end of one curve held on the other (a point-on-curve constraint), if any: tangency there is
/// a direction too.
pub fn end_on(sk: &Sketch, a: usize, b: usize) -> Option<usize> {
    let ends = |g: &Geom| match *g {
        Geom::Line { a, b } => vec![a, b],
        Geom::Arc { s, e, .. } => vec![s, e],
        _ => vec![],
    };
    for (x, y) in [(a, b), (b, a)] {
        for p in ends(&sk.curves[x].geom) {
            if sk.cons.iter().any(|k| k.alive && !k.driven && k.kind == Kind::OnCurve(p, y)) {
                return Some(p);
            }
        }
    }
    None
}

type V<T> = (T, T);
fn sub<T: Real>(a: V<T>, b: V<T>) -> V<T> {
    (a.0 - b.0, a.1 - b.1)
}
fn dot<T: Real>(a: V<T>, b: V<T>) -> T {
    a.0 * b.0 + a.1 * b.1
}
fn cross<T: Real>(a: V<T>, b: V<T>) -> T {
    a.0 * b.1 - a.1 * b.0
}
fn len<T: Real>(a: V<T>) -> T {
    dot(a, a).sqrt()
}
fn dir<T: Real>(l: (V<T>, V<T>)) -> V<T> {
    sub(l.1, l.0)
}
fn scale2<T: Real>(a: V<T>, s: f64) -> V<T> {
    (a.0 * T::k(s), a.1 * T::k(s))
}
/// The signed distance of q from the line through a and b (positive on its left).
fn off_line<T: Real>(q: V<T>, l: (V<T>, V<T>)) -> T {
    let d = dir(l);
    cross(d, sub(q, l.0)) / len(d)
}
/// sin(φ − θ), φ the angle from u to v.
fn sin_off<T: Real>(u: V<T>, v: V<T>, theta: f64) -> T {
    (cross(u, v) * T::k(theta.cos()) - dot(u, v) * T::k(theta.sin())) / (len(u) * len(v))
}
