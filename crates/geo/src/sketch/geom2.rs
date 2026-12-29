//! The sketch's curves as plane curves: evaluation, projection, intersections (in closed form
//! for lines and circles; by subdivision and Newton's method for ellipses and splines), the
//! signed area each piece adds to a loop (½∮ x dy − y dx, exact for lines, arcs and elliptic arcs),
//! and fit-point splines (Piegl and Tiller, *The NURBS Book*, §9.2.1: cubic global interpolation
//! with chord-length parameters and averaged knots).

use super::linalg::solve_dense;
use super::{Geom, Sketch};
use crate::basics::{v2, v3, Vec2};
use crate::curve::Curve;
use crate::nurbs::{basis_funs, find_span, NurbsCurve};
use std::f64::consts::PI;

/// A plane curve over a parameter range: a line from a to b (t in [0, 1]); an arc of centre c
/// and radius r, angle a0 to a0 + sw (sw > 0, anticlockwise); an elliptic arc c + a cos t u +
/// b sin t u⊥; a spline (its NURBS, parameter t0 to t1).
#[derive(Clone, Debug)]
pub enum Seg {
    Line { a: Vec2, b: Vec2 },
    Arc { c: Vec2, r: f64, a0: f64, sw: f64 },
    Ell { c: Vec2, u: Vec2, a: f64, b: f64, t0: f64, t1: f64 },
    Spline { n: NurbsCurve, t0: f64, t1: f64 },
}

pub fn ang(v: Vec2) -> f64 {
    v.y.atan2(v.x)
}
/// The angle of `t` measured anticlockwise from `a0`, in [0, 2π).
pub fn ccw_from(a0: f64, t: f64) -> f64 {
    let x = (t - a0).rem_euclid(2.0 * PI);
    if x >= 2.0 * PI { 0.0 } else { x }
}

impl Seg {
    pub fn range(&self) -> (f64, f64) {
        match self {
            Seg::Line { .. } => (0.0, 1.0),
            Seg::Arc { a0, sw, .. } => (*a0, a0 + sw),
            Seg::Ell { t0, t1, .. } | Seg::Spline { t0, t1, .. } => (*t0, *t1),
        }
    }
    pub fn point(&self, t: f64) -> Vec2 {
        match self {
            Seg::Line { a, b } => *a + (*b - *a) * t,
            Seg::Arc { c, r, .. } => *c + v2(t.cos(), t.sin()) * *r,
            Seg::Ell { c, u, a, b, .. } => *c + *u * (a * t.cos()) + u.perp() * (b * t.sin()),
            Seg::Spline { n, .. } => {
                let p = n.point(t);
                v2(p.x, p.y)
            }
        }
    }
    /// The derivative with respect to the parameter.
    pub fn deriv(&self, t: f64) -> Vec2 {
        match self {
            Seg::Line { a, b } => *b - *a,
            Seg::Arc { r, .. } => v2(-t.sin(), t.cos()) * *r,
            Seg::Ell { u, a, b, .. } => *u * (-a * t.sin()) + u.perp() * (b * t.cos()),
            Seg::Spline { n, .. } => {
                let d = n.derivs(t, 1)[1];
                v2(d.x, d.y)
            }
        }
    }
    pub fn start(&self) -> Vec2 {
        self.point(self.range().0)
    }
    pub fn end(&self) -> Vec2 {
        self.point(self.range().1)
    }
    /// Whether it is a whole closed curve (a full circle or ellipse).
    pub fn full(&self) -> bool {
        match self {
            Seg::Arc { sw, .. } => *sw >= 2.0 * PI - 1e-12,
            Seg::Ell { t0, t1, .. } => t1 - t0 >= 2.0 * PI - 1e-12,
            _ => false,
        }
    }
    /// The piece from t0 to t1 (t0 < t1, inside the range).
    pub fn piece(&self, t0: f64, t1: f64) -> Seg {
        match self {
            Seg::Line { .. } => Seg::Line { a: self.point(t0), b: self.point(t1) },
            Seg::Arc { c, r, .. } => Seg::Arc { c: *c, r: *r, a0: t0, sw: t1 - t0 },
            Seg::Ell { c, u, a, b, .. } => Seg::Ell { c: *c, u: *u, a: *a, b: *b, t0, t1 },
            Seg::Spline { n, .. } => Seg::Spline { n: n.clone(), t0, t1 },
        }
    }
    /// ½∫ (x dy − y dx) from t0 to t1: what this piece adds to the area of a loop it is part of.
    pub fn area_term(&self, t0: f64, t1: f64) -> f64 {
        match self {
            Seg::Line { .. } => 0.5 * self.point(t0).cross(self.point(t1)),
            Seg::Arc { c, r, .. } => 0.5 * (r * r * (t1 - t0) + r * (c.x * (t1.sin() - t0.sin()) - c.y * (t1.cos() - t0.cos()))),
            Seg::Ell { c, u, a, b, .. } => {
                let v = u.perp();
                0.5 * (a * b * (t1 - t0) + a * c.cross(*u) * (t1.cos() - t0.cos()) + b * c.cross(v) * (t1.sin() - t0.sin()))
            }
            Seg::Spline { n, .. } => {
                let mut f = |t: f64| {
                    let d = n.derivs(t, 1);
                    0.5 * (d[0].x * d[1].y - d[0].y * d[1].x)
                };
                let mut ks: Vec<f64> = n.distinct_knots().into_iter().filter(|&k| k > t0 && k < t1).collect();
                ks.insert(0, t0);
                ks.push(t1);
                ks.windows(2).map(|w| crate::quad::integrate(&mut f, w[0], w[1], 1e-15)).sum()
            }
        }
    }
    /// Points along it from t0 to t1 (both ends included): lines by their ends, arcs every
    /// `step` radians at most, the rest in 48 pieces.
    pub fn sample(&self, t0: f64, t1: f64, step: f64) -> Vec<Vec2> {
        let n = match self {
            Seg::Line { .. } => 1,
            Seg::Arc { .. } | Seg::Ell { .. } => (((t1 - t0).abs() / step).ceil() as usize).clamp(4, 400),
            Seg::Spline { .. } => 48,
        };
        (0..=n).map(|i| self.point(t0 + (t1 - t0) * i as f64 / n as f64)).collect()
    }
    /// The parameter of the nearest point (within the range).
    pub fn project(&self, p: Vec2) -> f64 {
        let (t0, t1) = self.range();
        match self {
            Seg::Line { a, b } => {
                let d = *b - *a;
                ((p - *a).dot(d) / d.dot(d).max(1e-300)).clamp(0.0, 1.0)
            }
            Seg::Arc { c, a0, sw, .. } => {
                let x = ccw_from(*a0, ang(p - *c));
                if x <= *sw {
                    a0 + x
                } else if (x - sw) < (2.0 * PI - x) {
                    a0 + sw
                } else {
                    *a0
                }
            }
            _ => {
                // Coarse search then Newton on (C(t) − p)·C′(t) = 0.
                let n = 200;
                let mut best = (f64::INFINITY, t0);
                for i in 0..=n {
                    let t = t0 + (t1 - t0) * i as f64 / n as f64;
                    let d = (self.point(t) - p).norm();
                    if d < best.0 {
                        best = (d, t);
                    }
                }
                let mut t = best.1;
                let h = (t1 - t0) * 1e-6;
                for _ in 0..30 {
                    let g = |t: f64| (self.point(t) - p).dot(self.deriv(t));
                    let dg = (g(t + h) - g(t - h)) / (2.0 * h);
                    if dg.abs() < 1e-300 {
                        break;
                    }
                    let nt = (t - g(t) / dg).clamp(t0, t1);
                    if (nt - t).abs() < 1e-15 * (1.0 + t.abs()) {
                        t = nt;
                        break;
                    }
                    t = nt;
                }
                t
            }
        }
    }
    /// The parameter of a point known to lie on the curve's carrier (an arc's circle: the angle,
    /// measured from the start; a line: along it, not clamped).
    pub fn param_of(&self, p: Vec2) -> f64 {
        match self {
            Seg::Line { a, b } => {
                let d = *b - *a;
                (p - *a).dot(d) / d.dot(d).max(1e-300)
            }
            Seg::Arc { c, a0, .. } => a0 + ccw_from(*a0, ang(p - *c)),
            _ => self.project(p),
        }
    }
}

/// A curve of the sketch as a plane curve, `None` for a lone point.
pub fn seg_of(sk: &Sketch, c: usize) -> Option<Seg> {
    Some(match &sk.curves[c].geom {
        Geom::Line { a, b } => Seg::Line { a: sk.pt(*a), b: sk.pt(*b) },
        Geom::Circle { c, r } => Seg::Arc { c: sk.pt(*c), r: sk.sc(*r), a0: 0.0, sw: 2.0 * PI },
        Geom::Arc { c, s, e } => {
            let (cc, ss, ee) = (sk.pt(*c), sk.pt(*s), sk.pt(*e));
            let a0 = ang(ss - cc);
            let mut sw = ccw_from(a0, ang(ee - cc));
            if sw <= 1e-14 {
                sw = 2.0 * PI;
            }
            Seg::Arc { c: cc, r: (ss - cc).norm(), a0, sw }
        }
        Geom::Ellipse { c, m, b } => {
            let (cc, mm) = (sk.pt(*c), sk.pt(*m));
            let u = (mm - cc).unit().unwrap_or(v2(1.0, 0.0));
            Seg::Ell { c: cc, u, a: (mm - cc).norm(), b: sk.sc(*b), t0: 0.0, t1: 2.0 * PI }
        }
        Geom::Spline { pts } => {
            let q: Vec<Vec2> = pts.iter().map(|&p| sk.pt(p)).collect();
            let n = interpolate(&q)?;
            let (t0, t1) = n.range();
            Seg::Spline { n, t0, t1 }
        }
        Geom::Point { .. } => return None,
    })
}

/// A curve through the points (two: a line; three: a quadratic; more: a cubic), by global
/// interpolation with chord-length parameters and knots averaged from them (Piegl and Tiller,
/// eq. 9.5 and 9.8, A9.1). `None` if two consecutive points coincide.
pub fn interpolate(q: &[Vec2]) -> Option<NurbsCurve> {
    let n = q.len();
    if n < 2 {
        return None;
    }
    let p = (n - 1).min(3);
    let d: Vec<f64> = q.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
    let total: f64 = d.iter().sum();
    if d.iter().any(|&x| x <= 1e-12 * total) || total <= 0.0 {
        return None;
    }
    let mut u = vec![0.0; n];
    for k in 1..n {
        u[k] = u[k - 1] + d[k - 1] / total;
    }
    u[n - 1] = 1.0;
    let mut knots = vec![0.0; p + 1];
    for j in 1..n - p {
        knots.push(u[j..j + p].iter().sum::<f64>() / p as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, p + 1));
    let mut a = vec![vec![0.0; n]; n];
    for k in 0..n {
        let span = find_span(n - 1, p, u[k], &knots);
        let nb = basis_funs(span, u[k], p, &knots);
        for (j, b) in nb.iter().enumerate() {
            a[k][span - p + j] = *b;
        }
    }
    let xs = solve_dense(a.clone(), q.iter().map(|v| v.x).collect())?;
    let ys = solve_dense(a, q.iter().map(|v| v.y).collect())?;
    let pts: Vec<_> = xs.iter().zip(&ys).map(|(&x, &y)| v3(x, y, 0.0)).collect();
    NurbsCurve::new(p, knots, &pts, &vec![1.0; n]).ok()
}

/// Where two curves meet: (parameter on a, parameter on b), each inside its range to within
/// `eps` (a length).
pub fn intersect(a: &Seg, b: &Seg, eps: f64) -> Vec<(f64, f64)> {
    let on = |s: &Seg, p: Vec2| -> Option<f64> {
        let t = s.param_of(p);
        let (t0, t1) = s.range();
        match s {
            Seg::Line { a, b } => {
                let l = (*b - *a).norm();
                (t >= -eps / l && t <= 1.0 + eps / l).then_some(t.clamp(0.0, 1.0))
            }
            Seg::Arc { r, a0, sw, c } => {
                if s.full() {
                    return Some(*a0 + ccw_from(*a0, ang(p - *c)));
                }
                let x = t - a0;
                let e = eps / r;
                if x <= sw + e {
                    Some(t.min(a0 + sw))
                } else if x >= 2.0 * PI - e {
                    Some(*a0)
                } else {
                    None
                }
            }
            _ => ((s.point(t) - p).norm() <= eps.max(1e-9 * (t1 - t0))).then_some(t),
        }
    };
    let pts: Vec<Vec2> = match (a, b) {
        (Seg::Line { a: p, b: q }, Seg::Line { a: r, b: s }) => {
            let (d, e) = (*q - *p, *s - *r);
            let den = d.cross(e);
            if den.abs() <= 1e-14 * d.norm() * e.norm() {
                vec![]
            } else {
                let t = (*r - *p).cross(e) / den;
                vec![*p + d * t]
            }
        }
        (Seg::Line { a: p, b: q }, Seg::Arc { c, r, .. }) | (Seg::Arc { c, r, .. }, Seg::Line { a: p, b: q }) => line_circle(*p, *q, *c, *r, eps),
        (Seg::Arc { c: c1, r: r1, .. }, Seg::Arc { c: c2, r: r2, .. }) => circle_circle(*c1, *r1, *c2, *r2, eps),
        _ => return numeric(a, b, eps),
    };
    let mut out = vec![];
    for p in pts {
        if let (Some(ta), Some(tb)) = (on(a, p), on(b, p)) {
            out.push((ta, tb));
        }
    }
    out
}

/// Where the lines through p, q and through r, s cross (`None`: parallel).
pub fn line_line(p: Vec2, q: Vec2, r: Vec2, s: Vec2) -> Option<Vec2> {
    let (d, e) = (q - p, s - r);
    let den = d.cross(e);
    if den.abs() <= 1e-14 * d.norm() * e.norm() {
        return None;
    }
    Some(p + d * ((r - p).cross(e) / den))
}

/// The points where the line through p and q meets a circle (a tangent touch counts once).
pub fn line_circle(p: Vec2, q: Vec2, c: Vec2, r: f64, eps: f64) -> Vec<Vec2> {
    let Some(d) = (q - p).unit() else { return vec![] };
    let t0 = (c - p).dot(d);
    let foot = p + d * t0;
    let h = (c - foot).norm();
    if h > r + eps {
        vec![]
    } else if h >= r - eps {
        vec![foot]
    } else {
        let w = (r * r - h * h).sqrt();
        vec![foot - d * w, foot + d * w]
    }
}

/// Where two circles meet.
pub fn circle_circle(c1: Vec2, r1: f64, c2: Vec2, r2: f64, eps: f64) -> Vec<Vec2> {
    let dv = c2 - c1;
    let d = dv.norm();
    if d <= eps || d > r1 + r2 + eps || d < (r1 - r2).abs() - eps {
        return vec![];
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    let u = dv / d;
    let m = c1 + u * a;
    if h2 <= (eps * r1.max(r2)).max(0.0) * 2.0 {
        vec![m]
    } else {
        let h = h2.sqrt();
        vec![m + u.perp() * h, m - u.perp() * h]
    }
}

/// Intersections by subdividing both curves into 96 chords, crossing chords, and Newton's method
/// on C_a(s) − C_b(t) = 0 from each crossing.
fn numeric(a: &Seg, b: &Seg, eps: f64) -> Vec<(f64, f64)> {
    let n = 96;
    let (a0, a1) = a.range();
    let (b0, b1) = b.range();
    let ta = |i: usize| a0 + (a1 - a0) * i as f64 / n as f64;
    let tb = |i: usize| b0 + (b1 - b0) * i as f64 / n as f64;
    let mut out: Vec<(f64, f64)> = vec![];
    for i in 0..n {
        let (p, q) = (a.point(ta(i)), a.point(ta(i + 1)));
        for j in 0..n {
            let (r, s) = (b.point(tb(j)), b.point(tb(j + 1)));
            let (d, e) = (q - p, s - r);
            let den = d.cross(e);
            if den.abs() < 1e-300 {
                continue;
            }
            let u = (r - p).cross(e) / den;
            let v = (r - p).cross(d) / den;
            if !(-0.05..=1.05).contains(&u) || !(-0.05..=1.05).contains(&v) {
                continue;
            }
            let (mut s1, mut t1) = (ta(i) + u * (ta(i + 1) - ta(i)), tb(j) + v * (tb(j + 1) - tb(j)));
            for _ in 0..40 {
                let f = a.point(s1) - b.point(t1);
                let (da, db) = (a.deriv(s1), b.deriv(t1));
                let det = -da.cross(db);
                if det.abs() < 1e-300 {
                    break;
                }
                // [da, −db] [Δs, Δt]ᵀ = −f
                let ds = (-f).cross(-db) / da.cross(-db);
                let dt = da.cross(-f) / da.cross(-db);
                s1 = (s1 + ds).clamp(a0, a1);
                t1 = (t1 + dt).clamp(b0, b1);
                if ds.abs() + dt.abs() < 1e-15 {
                    break;
                }
            }
            if (a.point(s1) - b.point(t1)).norm() <= eps && !out.iter().any(|o| (a.point(o.0) - a.point(s1)).norm() <= eps * 10.0) {
                out.push((s1, t1));
            }
        }
    }
    out
}
