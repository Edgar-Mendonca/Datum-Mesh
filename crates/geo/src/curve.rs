//! Curves: a trait for evaluating, measuring and projecting, and the analytic curves (line
//! segment, circle and circular arc, ellipse and elliptic arc). NURBS curves are in `nurbs`.
//! Every curve is parameterised on a finite range [t0, t1] and can be turned into an exact NURBS
//! curve (`to_nurbs`).

use crate::basics::{Frame, Point3, Transform, Vec3};
use crate::nurbs::NurbsCurve;
use crate::quad;
use crate::tol::Tolerance;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub trait Curve {
    /// The parameter range [t0, t1].
    fn range(&self) -> (f64, f64);
    /// The point and its derivatives with respect to the parameter: [C, C′, …, C⁽ⁿ⁾].
    fn derivs(&self, t: f64, n: usize) -> Vec<Vec3>;
    fn point(&self, t: f64) -> Point3 {
        self.derivs(t, 0)[0]
    }
    /// The unit tangent, `None` where the curve stops (C′ = 0).
    fn tangent(&self, t: f64) -> Option<Vec3> {
        self.derivs(t, 1)[1].unit()
    }
    /// κ = |C′ × C″| / |C′|³ (do Carmo, *Differential Geometry of Curves and Surfaces*, §1.5),
    /// 0 where the curve stops.
    fn curvature(&self, t: f64) -> f64 {
        let d = self.derivs(t, 2);
        let s = d[1].norm();
        if s > 0.0 { d[1].cross(d[2]).norm() / (s * s * s) } else { 0.0 }
    }
    /// Parameters where the curve may be less smooth (the range's ends and, for NURBS, the
    /// knots): lengths and projections work piece by piece between them.
    fn breaks(&self) -> Vec<f64> {
        let (a, b) = self.range();
        vec![a, b]
    }
    /// Whether the curve ends where it starts.
    fn is_closed(&self, tol: &Tolerance) -> bool {
        let (a, b) = self.range();
        tol.same_point(self.point(a), self.point(b))
    }
    /// The length, to within the linear tolerance.
    fn length(&self, tol: &Tolerance) -> f64 {
        arc_length(self, self.range().0, self.range().1, tol)
    }
    /// The nearest point of the curve to `p`: (its parameter, the point).
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, Point3) {
        project(self, p, tol)
    }
    /// The two pieces either side of t, or `None` if t is not inside the range.
    fn split(&self, t: f64) -> Option<(Self, Self)>
    where
        Self: Sized;
    /// The same points run the other way.
    fn reversed(&self) -> Self
    where
        Self: Sized;
    fn transformed(&self, t: &Transform) -> Self
    where
        Self: Sized;
}

/// The length of a curve between parameters a < b: ∫ |C′(t)| dt by adaptive Gauss–Kronrod,
/// piece by piece between its break points.
pub fn arc_length<C: Curve + ?Sized>(c: &C, a: f64, b: f64, tol: &Tolerance) -> f64 {
    let mut pts: Vec<f64> = c.breaks().into_iter().filter(|&t| t > a && t < b).collect();
    pts.insert(0, a);
    pts.push(b);
    let n = (pts.len() - 1) as f64;
    pts.windows(2).map(|w| quad::integrate(&mut |t| c.derivs(t, 1)[1].norm(), w[0], w[1], tol.linear / n)).sum()
}

/// Point inversion (Piegl and Tiller §6.1): the parameter where C′(t) · (C(t) − P) = 0, by
/// Newton's method, t ← t − f/f′ with f′ = C″ · (C − P) + |C′|², started from the nearest of a
/// few samples in each piece. It stops when the step moves the point less than the linear
/// tolerance, the point is on the curve, or C − P is perpendicular to C′ within the angular
/// tolerance; steps are kept inside the range (wrapped round on a closed curve).
pub fn project<C: Curve + ?Sized>(c: &C, p: Point3, tol: &Tolerance) -> (f64, Point3) {
    let (a, b) = c.range();
    let closed = c.is_closed(tol);
    let br = c.breaks();
    let mut best = (a, c.point(a).dist(p));
    for w in br.windows(2) {
        for k in 0..=16 {
            let t = w[0] + (w[1] - w[0]) * k as f64 / 16.0;
            let d = c.point(t).dist(p);
            if d < best.1 {
                best = (t, d);
            }
        }
    }
    let mut t = best.0;
    for _ in 0..50 {
        let d = c.derivs(t, 2);
        let r = d[0] - p;
        if r.norm() <= tol.linear {
            break;
        }
        let f = d[1].dot(r);
        if f.abs() <= tol.angular * d[1].norm() * r.norm() {
            break;
        }
        let fp = d[2].dot(r) + d[1].norm2();
        if fp <= 0.0 {
            break;
        }
        let mut next = t - f / fp;
        if closed {
            next = a + (next - a).rem_euclid(b - a);
        } else {
            next = next.clamp(a, b);
        }
        let moved = (next - t).abs() * d[1].norm();
        t = next;
        if moved <= tol.linear {
            break;
        }
    }
    let q = c.point(t);
    // The ends, in case Newton was held at one or the nearest point is an end.
    [(t, q), (a, c.point(a)), (b, c.point(b))].into_iter().min_by(|x, y| x.1.dist(p).total_cmp(&y.1.dist(p))).unwrap()
}

/// A straight segment o + t d, t in [t0, t1], d a unit vector (t is the distance along it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub o: Point3,
    pub d: Vec3,
    pub t0: f64,
    pub t1: f64,
}

impl Line {
    /// The segment from a to b (t from 0 to |b − a|), `None` if they are the same point.
    pub fn through(a: Point3, b: Point3, tol: &Tolerance) -> Option<Line> {
        if tol.same_point(a, b) {
            return None;
        }
        Some(Line { o: a, d: (b - a).unit()?, t0: 0.0, t1: a.dist(b) })
    }
    pub fn to_nurbs(&self) -> NurbsCurve {
        let mut c = NurbsCurve::segment(self.point(self.t0), self.point(self.t1));
        c.knots = vec![self.t0, self.t0, self.t1, self.t1];
        c
    }
}

impl Curve for Line {
    fn range(&self) -> (f64, f64) {
        (self.t0, self.t1)
    }
    fn derivs(&self, t: f64, n: usize) -> Vec<Vec3> {
        let mut v = vec![self.o + self.d * t];
        v.extend((1..=n).map(|k| if k == 1 { self.d } else { Vec3::ZERO }));
        v
    }
    fn length(&self, _: &Tolerance) -> f64 {
        self.t1 - self.t0
    }
    fn closest(&self, p: Point3, _: &Tolerance) -> (f64, Point3) {
        let t = (p - self.o).dot(self.d).clamp(self.t0, self.t1);
        (t, self.point(t))
    }
    fn split(&self, t: f64) -> Option<(Line, Line)> {
        (t > self.t0 && t < self.t1).then_some((Line { t1: t, ..*self }, Line { t0: t, ..*self }))
    }
    fn reversed(&self) -> Line {
        Line { o: self.o, d: -self.d, t0: -self.t1, t1: -self.t0 }
    }
    fn transformed(&self, t: &Transform) -> Line {
        Line { o: t.point(self.o), d: t.vector(self.d), ..*self }
    }
}

/// The arc c + a cos t x + b sin t y, t in [t0, t1], in the frame's xy plane: an ellipse with
/// semi-axes a along x and b along y, a circle when a = b. A full turn when t1 − t0 = 2π.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ellipse {
    pub frame: Frame,
    pub a: f64,
    pub b: f64,
    pub t0: f64,
    pub t1: f64,
}

/// A circle or circular arc of radius r: an ellipse with a = b = r.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Circle {
    pub frame: Frame,
    pub r: f64,
    pub t0: f64,
    pub t1: f64,
}

impl Circle {
    pub fn full(frame: Frame, r: f64) -> Circle {
        Circle { frame, r, t0: 0.0, t1: 2.0 * PI }
    }
    fn as_ellipse(&self) -> Ellipse {
        Ellipse { frame: self.frame, a: self.r, b: self.r, t0: self.t0, t1: self.t1 }
    }
    pub fn centre(&self) -> Point3 {
        self.frame.o
    }
    pub fn to_nurbs(&self) -> NurbsCurve {
        NurbsCurve::circular_arc(&self.frame, self.r, self.t0, self.t1)
    }
}

impl Ellipse {
    pub fn full(frame: Frame, a: f64, b: f64) -> Ellipse {
        Ellipse { frame, a, b, t0: 0.0, t1: 2.0 * PI }
    }
    pub fn to_nurbs(&self) -> NurbsCurve {
        NurbsCurve::elliptic_arc(&self.frame, self.a, self.b, self.t0, self.t1)
    }
}

/// The k-th derivative of (a cos t, b sin t) is (a cos(t + kπ/2), b sin(t + kπ/2)).
fn conic_derivs(f: &Frame, a: f64, b: f64, t: f64, n: usize) -> Vec<Vec3> {
    (0..=n).map(|k| {
        let s = t + k as f64 * PI / 2.0;
        let p = f.x * (a * s.cos()) + f.y * (b * s.sin());
        if k == 0 { f.o + p } else { p }
    }).collect()
}

impl Curve for Ellipse {
    fn range(&self) -> (f64, f64) {
        (self.t0, self.t1)
    }
    fn derivs(&self, t: f64, n: usize) -> Vec<Vec3> {
        conic_derivs(&self.frame, self.a, self.b, t, n)
    }
    fn split(&self, t: f64) -> Option<(Ellipse, Ellipse)> {
        (t > self.t0 && t < self.t1).then_some((Ellipse { t1: t, ..*self }, Ellipse { t0: t, ..*self }))
    }
    /// The frame's y and z turned over, so t ↦ −t runs the same points backwards.
    fn reversed(&self) -> Ellipse {
        let f = Frame { y: -self.frame.y, z: -self.frame.z, ..self.frame };
        Ellipse { frame: f, t0: -self.t1, t1: -self.t0, ..*self }
    }
    fn transformed(&self, t: &Transform) -> Ellipse {
        Ellipse { frame: self.frame.transformed(t), ..*self }
    }
}

impl Curve for Circle {
    fn range(&self) -> (f64, f64) {
        (self.t0, self.t1)
    }
    fn derivs(&self, t: f64, n: usize) -> Vec<Vec3> {
        conic_derivs(&self.frame, self.r, self.r, t, n)
    }
    fn curvature(&self, _: f64) -> f64 {
        1.0 / self.r
    }
    fn length(&self, _: &Tolerance) -> f64 {
        self.r * (self.t1 - self.t0)
    }
    /// In closed form: the angle of p in the circle's plane, moved into the range (the nearer
    /// end if it falls outside an arc). Any point of the axis is as near as any other: t0.
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, Point3) {
        let l = self.frame.local(p);
        if tol.is_zero(l.x.hypot(l.y)) {
            return (self.t0, self.point(self.t0));
        }
        let t = self.t0 + (l.y.atan2(l.x) - self.t0).rem_euclid(2.0 * PI);
        if t <= self.t1 {
            return (t, self.point(t));
        }
        let (a, b) = (self.point(self.t0), self.point(self.t1));
        if a.dist(p) <= b.dist(p) { (self.t0, a) } else { (self.t1, b) }
    }
    fn split(&self, t: f64) -> Option<(Circle, Circle)> {
        (t > self.t0 && t < self.t1).then_some((Circle { t1: t, ..*self }, Circle { t0: t, ..*self }))
    }
    fn reversed(&self) -> Circle {
        let e = self.as_ellipse().reversed();
        Circle { frame: e.frame, r: self.r, t0: e.t0, t1: e.t1 }
    }
    fn transformed(&self, t: &Transform) -> Circle {
        Circle { frame: self.frame.transformed(t), ..*self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basics::v3;

    #[test]
    fn lines_and_arcs_measure_and_project() {
        let tol = Tolerance::default();
        let l = Line::through(v3(0.0, 0.0, 0.0), v3(3.0, 4.0, 0.0), &tol).unwrap();
        assert_eq!(l.length(&tol), 5.0);
        let (t, q) = l.closest(v3(3.0, 0.0, 1.0), &tol);
        assert!((t - 1.8).abs() < 1e-15 && q.dist(v3(1.08, 1.44, 0.0)) < 1e-15);
        assert!(l.reversed().point(-5.0).dist(v3(3.0, 4.0, 0.0)) < 1e-15);
        assert!(Line::through(Vec3::X, Vec3::X, &tol).is_none());
        let c = Circle { frame: Frame::WORLD, r: 2.0, t0: 0.5, t1: 2.0 };
        assert!((arc_length(&c, 0.5, 2.0, &tol) - 3.0).abs() < 1e-12);
        let (t, _) = c.closest(v3(-1.0, 10.0, 3.0), &tol);
        assert!((t - (10.0f64).atan2(-1.0)).abs() < 1e-15);
        let (t, _) = c.closest(v3(1.0, -1.0, 0.0), &tol);
        assert_eq!(t, 0.5);
        let r = c.reversed();
        assert!(r.point(-0.7).dist(c.point(0.7)) < 1e-15 && r.range() == (-2.0, -0.5));
        let e = Ellipse::full(Frame::WORLD, 3.0, 1.0);
        assert!((e.curvature(0.0) - 3.0).abs() < 1e-12 && (e.curvature(PI / 2.0) - 1.0 / 9.0).abs() < 1e-12);
        let (t, _) = e.closest(v3(0.1, -5.0, 0.0), &tol);
        assert!((t - 1.5 * PI).abs() < 0.05 && e.derivs(t, 1)[1].dot(e.point(t) - v3(0.1, -5.0, 0.0)).abs() < 1e-12);
        let (a, b) = e.split(1.0).unwrap();
        assert!((a.length(&tol) + b.length(&tol) - e.length(&tol)).abs() < 1e-9);
        assert!(e.is_closed(&tol) && !a.is_closed(&tol));
    }
}
