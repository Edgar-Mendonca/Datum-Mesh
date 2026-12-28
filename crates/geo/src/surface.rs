//! Surfaces: a trait for evaluating, measuring and projecting, and the analytic surfaces in
//! their natural parameterisations (plane, cylinder, cone, sphere, torus), each on a finite
//! parameter rectangle and each exactly convertible to a rational NURBS surface (`to_nurbs`;
//! Piegl and Tiller ch. 8). NURBS surfaces are in `nurbs`.
//!
//! Normals are Sᵤ × Sᵥ, and every closed analytic surface's parameterisation is chosen so its
//! normal points outwards. Curvatures follow do Carmo, *Differential Geometry of Curves and
//! Surfaces* (1976), §3.3, from the first fundamental form (E, F, G) and the second (e, f, g)
//! taken against that normal: a sphere with its outward normal has curvature −1/r.

use crate::basics::{v3, Frame, Point3, Transform, Vec3};
use crate::curve::Line;
use crate::nurbs::{NurbsCurve, NurbsSurface};
use crate::quad;
use crate::tol::Tolerance;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};

/// A point of a surface and its derivatives up to the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfDerivs {
    pub p: Point3,
    pub su: Vec3,
    pub sv: Vec3,
    pub suu: Vec3,
    pub suv: Vec3,
    pub svv: Vec3,
}

/// Curvatures at a point: Gaussian K = k1 k2, mean H = (k1 + k2)/2, principal k1 ≥ k2 (1/m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curvatures {
    pub gauss: f64,
    pub mean: f64,
    pub k1: f64,
    pub k2: f64,
}

pub trait Surface {
    /// The parameter rectangle [(u0, u1), (v0, v1)].
    fn domain(&self) -> [(f64, f64); 2];
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs;
    fn point(&self, u: f64, v: f64) -> Point3 {
        self.derivs(u, v).p
    }
    /// The unit normal Sᵤ × Sᵥ / |Sᵤ × Sᵥ|, `None` where the parameterisation is degenerate (a
    /// pole or an apex).
    fn normal(&self, u: f64, v: f64) -> Option<Vec3> {
        let d = self.derivs(u, v);
        d.su.cross(d.sv).unit()
    }
    /// K = (eg − f²)/(EG − F²), H = (eG − 2fF + gE) / 2(EG − F²), k = H ± √(H² − K)
    /// (do Carmo §3.3). `None` where the normal is undefined.
    fn curvatures(&self, u: f64, v: f64) -> Option<Curvatures> {
        curvatures_of(&self.derivs(u, v))
    }
    /// Parameter lines where the surface may be less smooth (the domain's edges and, for NURBS,
    /// the knots): areas and projections work cell by cell between them.
    fn breaks(&self) -> (Vec<f64>, Vec<f64>) {
        let [(a, b), (c, d)] = self.domain();
        (vec![a, b], vec![c, d])
    }
    /// Whether the surface closes on itself across u (and across v): a full turn.
    fn periodic(&self) -> [bool; 2] {
        [false, false]
    }
    /// The nearest point of the surface to `p`: (u, v, the point).
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
        project(self, p, tol)
    }
    fn transformed(&self, t: &Transform) -> Self
    where
        Self: Sized;
    /// The same surface, exactly, as a rational NURBS surface on the same rectangle of space
    /// (its parameters are not the same as the analytic ones).
    fn to_nurbs(&self) -> NurbsSurface;
}

/// The curvatures from the two fundamental forms, as in `Surface::curvatures`.
pub fn curvatures_of(d: &SurfDerivs) -> Option<Curvatures> {
    let n = d.su.cross(d.sv).unit()?;
    let (e1, f1, g1) = (d.su.dot(d.su), d.su.dot(d.sv), d.sv.dot(d.sv));
    let (e2, f2, g2) = (d.suu.dot(n), d.suv.dot(n), d.svv.dot(n));
    let det = e1 * g1 - f1 * f1;
    let k = (e2 * g2 - f2 * f2) / det;
    let h = (e2 * g1 - 2.0 * f2 * f1 + g2 * e1) / (2.0 * det);
    let s = (h * h - k).max(0.0).sqrt();
    Some(Curvatures { gauss: k, mean: h, k1: h + s, k2: h - s })
}

/// Point inversion on a surface (Piegl and Tiller §6.1, eqs. 6.6–6.8): Newton's method on
/// r · Sᵤ = 0, r · Sᵥ = 0 with r = S − P, the Jacobian [[|Sᵤ|² + r·Sᵤᵤ, Sᵤ·Sᵥ + r·Sᵤᵥ],
/// [Sᵤ·Sᵥ + r·Sᵤᵥ, |Sᵥ|² + r·Sᵥᵥ]], started from the nearest of a grid of samples in every cell,
/// stopped by the same tests as on a curve, kept in the domain (wrapped where periodic).
pub fn project<S: Surface + ?Sized>(s: &S, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
    let [(ua, ub), (va, vb)] = s.domain();
    let per = s.periodic();
    let (bu, bv) = s.breaks();
    let fill = |b: &[f64], k: usize| -> Vec<f64> {
        let mut o = vec![];
        for w in b.windows(2) {
            o.extend((0..k).map(|i| w[0] + (w[1] - w[0]) * i as f64 / k as f64));
        }
        o.extend(b.last());
        o
    };
    let (gu, gv) = (fill(&bu, 12), fill(&bv, 12));
    let mut best = (ua, va, f64::INFINITY);
    for &u in &gu {
        for &v in &gv {
            let d = s.point(u, v).dist(p);
            if d < best.2 {
                best = (u, v, d);
            }
        }
    }
    let (mut u, mut v) = (best.0, best.1);
    for _ in 0..50 {
        let d = s.derivs(u, v);
        let r = d.p - p;
        let rn = r.norm();
        if rn <= tol.linear {
            break;
        }
        let (f, g) = (r.dot(d.su), r.dot(d.sv));
        if f.abs() <= tol.angular * rn * d.su.norm() && g.abs() <= tol.angular * rn * d.sv.norm() {
            break;
        }
        let (j11, j12, j22) = (d.su.norm2() + r.dot(d.suu), d.su.dot(d.sv) + r.dot(d.suv), d.sv.norm2() + r.dot(d.svv));
        let det = j11 * j22 - j12 * j12;
        if det == 0.0 || !det.is_finite() {
            break;
        }
        let (du, dv) = ((-f * j22 + g * j12) / det, (-g * j11 + f * j12) / det);
        let step = |x: f64, dx: f64, a: f64, b: f64, wrap: bool| if wrap { a + (x + dx - a).rem_euclid(b - a) } else { (x + dx).clamp(a, b) };
        let (nu, nv) = (step(u, du, ua, ub, per[0]), step(v, dv, va, vb, per[1]));
        let moved = (d.su * (nu - u) + d.sv * (nv - v)).norm();
        (u, v) = (nu, nv);
        if moved <= tol.linear {
            break;
        }
    }
    let q = s.point(u, v);
    if q.dist(p) <= best.2 { (u, v, q) } else { (best.0, best.1, s.point(best.0, best.1)) }
}

/// The area ∫∫ |Sᵤ × Sᵥ| du dv and the volume term ⅓ ∫∫ S · (Sᵤ × Sᵥ) du dv over the domain:
/// by the divergence theorem the volume terms of the faces of a closed, outward-oriented shell
/// add up to its volume. Gauss–Legendre, n × n points in each of `sub` × `sub` pieces of every
/// cell between break lines.
pub fn area_and_volume<S: Surface + ?Sized>(s: &S, sub: usize, n: usize) -> (f64, f64) {
    let (bu, bv) = s.breaks();
    let area = quad::integrate_2d(&mut |u, v| { let d = s.derivs(u, v); d.su.cross(d.sv).norm() }, &bu, &bv, sub, n);
    let vol = quad::integrate_2d(&mut |u, v| { let d = s.derivs(u, v); d.p.dot(d.su.cross(d.sv)) / 3.0 }, &bu, &bv, sub, n);
    (area, vol)
}

fn full_turn(u: (f64, f64)) -> bool {
    ((u.1 - u.0) - 2.0 * PI).abs() <= crate::tol::Tolerance::ANGULAR
}
/// The angle of local (x, y) moved into [u0, u0 + 2π).
fn angle_in(x: f64, y: f64, u0: f64) -> f64 {
    u0 + (y.atan2(x) - u0).rem_euclid(2.0 * PI)
}
/// An analytic closest point if it falls in the domain (or within the linear tolerance of
/// it: then held on the edge), else the general search.
fn inside_or_search<S: Surface + ?Sized>(s: &S, u: f64, v: f64, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
    let [(ua, ub), (va, vb)] = s.domain();
    let (cu, cv) = (u.clamp(ua, ub), v.clamp(va, vb));
    let q = s.point(cu, cv);
    if (cu == u && cv == v) || tol.same_point(q, s.point(u, v)) {
        (cu, cv, q)
    } else {
        project(s, p, tol)
    }
}
/// A NURBS profile in the (distance from the axis, height) plane, as x and z.
fn profile_frame(c: Point3) -> Frame {
    Frame { o: c, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y }
}

/// The plane o + u x + v y over [u0, u1] × [v0, v1]; normal z.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub frame: Frame,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

impl Plane {
    pub fn new(frame: Frame, u: (f64, f64), v: (f64, f64)) -> Plane {
        Plane { frame, u, v }
    }
    pub fn normal_vec(&self) -> Vec3 {
        self.frame.z
    }
    /// The signed distance of p above the plane (along its normal).
    pub fn height(&self, p: Point3) -> f64 {
        (p - self.frame.o).dot(self.frame.z)
    }
}

impl Surface for Plane {
    fn domain(&self) -> [(f64, f64); 2] {
        [self.u, self.v]
    }
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let f = &self.frame;
        SurfDerivs { p: f.at(u, v, 0.0), su: f.x, sv: f.y, suu: Vec3::ZERO, suv: Vec3::ZERO, svv: Vec3::ZERO }
    }
    fn normal(&self, _: f64, _: f64) -> Option<Vec3> {
        Some(self.frame.z)
    }
    fn closest(&self, p: Point3, _: &Tolerance) -> (f64, f64, Point3) {
        let l = self.frame.local(p);
        let (u, v) = (l.x.clamp(self.u.0, self.u.1), l.y.clamp(self.v.0, self.v.1));
        (u, v, self.point(u, v))
    }
    fn transformed(&self, t: &Transform) -> Plane {
        Plane { frame: self.frame.transformed(t), ..*self }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        let (u, v) = (self.u, self.v);
        NurbsSurface::bilinear(self.point(u.0, v.0), self.point(u.1, v.0), self.point(u.0, v.1), self.point(u.1, v.1), u, v)
    }
}

/// The cylinder o + r (cos u x + sin u y) + v z: radius r about the frame's z axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cylinder {
    pub frame: Frame,
    pub r: f64,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

impl Cylinder {
    /// The whole turn, from height v0 to v1 along the axis.
    pub fn new(frame: Frame, r: f64, v0: f64, v1: f64) -> Cylinder {
        Cylinder { frame, r, u: (0.0, 2.0 * PI), v: (v0, v1) }
    }
    /// The straight line of the surface at angle u, over the domain's v.
    pub fn ruling(&self, u: f64) -> Line {
        Line { o: self.frame.at(self.r * u.cos(), self.r * u.sin(), 0.0), d: self.frame.z, t0: self.v.0, t1: self.v.1 }
    }
}

impl Surface for Cylinder {
    fn domain(&self) -> [(f64, f64); 2] {
        [self.u, self.v]
    }
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let f = &self.frame;
        let (s, c) = u.sin_cos();
        let radial = f.x * c + f.y * s;
        let round = f.y * c - f.x * s;
        SurfDerivs { p: f.o + radial * self.r + f.z * v, su: round * self.r, sv: f.z, suu: -radial * self.r, suv: Vec3::ZERO, svv: Vec3::ZERO }
    }
    fn curvatures(&self, _: f64, _: f64) -> Option<Curvatures> {
        Some(Curvatures { gauss: 0.0, mean: -0.5 / self.r, k1: 0.0, k2: -1.0 / self.r })
    }
    fn periodic(&self) -> [bool; 2] {
        [full_turn(self.u), false]
    }
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
        let l = self.frame.local(p);
        let u = if tol.is_zero(l.x.hypot(l.y)) { self.u.0 } else { angle_in(l.x, l.y, self.u.0) };
        inside_or_search(self, u, l.z, p, tol)
    }
    fn transformed(&self, t: &Transform) -> Cylinder {
        Cylinder { frame: self.frame.transformed(t), ..*self }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        let prof = NurbsCurve::segment(v3(self.r, 0.0, self.v.0), v3(self.r, 0.0, self.v.1));
        NurbsSurface::revolve(&self.frame, &prof, self.u.0, self.u.1)
    }
}

/// The cone o + ρ(v) (cos u x + sin u y) + v cos α z with ρ(v) = r0 + v sin α: v is the distance
/// along a straight line of the cone (its generator) from the circle of radius r0, and α the
/// half-angle at the apex (0 < α < π/2), which is at v = −r0 / sin α.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cone {
    pub frame: Frame,
    pub r0: f64,
    pub alpha: f64,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

impl Cone {
    pub fn new(frame: Frame, r0: f64, alpha: f64, v0: f64, v1: f64) -> Cone {
        Cone { frame, r0, alpha, u: (0.0, 2.0 * PI), v: (v0, v1) }
    }
    pub fn radius_at(&self, v: f64) -> f64 {
        self.r0 + v * self.alpha.sin()
    }
}

impl Surface for Cone {
    fn domain(&self) -> [(f64, f64); 2] {
        [self.u, self.v]
    }
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let f = &self.frame;
        let (s, c) = u.sin_cos();
        let (sa, ca) = self.alpha.sin_cos();
        let rho = self.radius_at(v);
        let radial = f.x * c + f.y * s;
        let round = f.y * c - f.x * s;
        SurfDerivs { p: f.o + radial * rho + f.z * (v * ca), su: round * rho, sv: radial * sa + f.z * ca, suu: -radial * rho, suv: round * sa, svv: Vec3::ZERO }
    }
    fn periodic(&self) -> [bool; 2] {
        [full_turn(self.u), false]
    }
    /// In the half-plane through p and the axis, the nearest point of the generator: v =
    /// (ρ − r0) sin α + z cos α.
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
        let l = self.frame.local(p);
        let rho = l.x.hypot(l.y);
        let u = if tol.is_zero(rho) { self.u.0 } else { angle_in(l.x, l.y, self.u.0) };
        let (sa, ca) = self.alpha.sin_cos();
        let v = (rho - self.r0) * sa + l.z * ca;
        if self.radius_at(v) < 0.0 {
            return project(self, p, tol);
        }
        inside_or_search(self, u, v, p, tol)
    }
    fn transformed(&self, t: &Transform) -> Cone {
        Cone { frame: self.frame.transformed(t), ..*self }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        let ca = self.alpha.cos();
        let prof = NurbsCurve::segment(v3(self.radius_at(self.v.0), 0.0, self.v.0 * ca), v3(self.radius_at(self.v.1), 0.0, self.v.1 * ca));
        NurbsSurface::revolve(&self.frame, &prof, self.u.0, self.u.1)
    }
}

/// The sphere o + r (cos v cos u x + cos v sin u y + sin v z): u the longitude, v the latitude
/// in [−π/2, π/2]. Its poles are degenerate (Sᵤ = 0); the normal there is still outwards.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sphere {
    pub frame: Frame,
    pub r: f64,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

impl Sphere {
    pub fn new(frame: Frame, r: f64) -> Sphere {
        Sphere { frame, r, u: (0.0, 2.0 * PI), v: (-FRAC_PI_2, FRAC_PI_2) }
    }
    pub fn centre(&self) -> Point3 {
        self.frame.o
    }
}

impl Surface for Sphere {
    fn domain(&self) -> [(f64, f64); 2] {
        [self.u, self.v]
    }
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let f = &self.frame;
        let (su, cu) = u.sin_cos();
        let (sv, cv) = v.sin_cos();
        let radial = f.x * cu + f.y * su;
        let round = f.y * cu - f.x * su;
        let out = radial * cv + f.z * sv;
        let r = self.r;
        SurfDerivs { p: f.o + out * r, su: round * (r * cv), sv: (f.z * cv - radial * sv) * r, suu: -radial * (r * cv), suv: -round * (r * sv), svv: -out * r }
    }
    fn normal(&self, u: f64, v: f64) -> Option<Vec3> {
        (self.point(u, v) - self.frame.o).unit()
    }
    fn curvatures(&self, _: f64, _: f64) -> Option<Curvatures> {
        let k = -1.0 / self.r;
        Some(Curvatures { gauss: k * k, mean: k, k1: k, k2: k })
    }
    fn periodic(&self) -> [bool; 2] {
        [full_turn(self.u), false]
    }
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
        let l = self.frame.local(p);
        let rho = l.x.hypot(l.y);
        let u = if tol.is_zero(rho) { self.u.0 } else { angle_in(l.x, l.y, self.u.0) };
        let v = if tol.is_zero(rho) && tol.is_zero(l.z) { 0.0 } else { l.z.atan2(rho) };
        inside_or_search(self, u, v, p, tol)
    }
    fn transformed(&self, t: &Transform) -> Sphere {
        Sphere { frame: self.frame.transformed(t), ..*self }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        let prof = NurbsCurve::circular_arc(&profile_frame(Vec3::ZERO), self.r, self.v.0, self.v.1);
        NurbsSurface::revolve(&self.frame, &prof, self.u.0, self.u.1)
    }
}

/// The torus o + (R + r cos v)(cos u x + sin u y) + r sin v z: a tube of radius r round a circle
/// of radius R (R > r for a ring torus).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Torus {
    pub frame: Frame,
    pub big_r: f64,
    pub r: f64,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

impl Torus {
    pub fn new(frame: Frame, big_r: f64, r: f64) -> Torus {
        Torus { frame, big_r, r, u: (0.0, 2.0 * PI), v: (0.0, 2.0 * PI) }
    }
}

impl Surface for Torus {
    fn domain(&self) -> [(f64, f64); 2] {
        [self.u, self.v]
    }
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let f = &self.frame;
        let (su, cu) = u.sin_cos();
        let (sv, cv) = v.sin_cos();
        let radial = f.x * cu + f.y * su;
        let round = f.y * cu - f.x * su;
        let rho = self.big_r + self.r * cv;
        let r = self.r;
        SurfDerivs {
            p: f.o + radial * rho + f.z * (r * sv),
            su: round * rho,
            sv: (f.z * cv - radial * sv) * r,
            suu: -radial * rho,
            suv: -round * (r * sv),
            svv: -(radial * cv + f.z * sv) * r,
        }
    }
    fn periodic(&self) -> [bool; 2] {
        [full_turn(self.u), full_turn(self.v)]
    }
    /// The angle of p about the axis gives u; the nearest point of the circle of centres there,
    /// then the angle of p round it, gives v.
    fn closest(&self, p: Point3, tol: &Tolerance) -> (f64, f64, Point3) {
        let l = self.frame.local(p);
        let rho = l.x.hypot(l.y);
        let u = if tol.is_zero(rho) { self.u.0 } else { angle_in(l.x, l.y, self.u.0) };
        let (x, z) = (rho - self.big_r, l.z);
        let v = if tol.is_zero(x.hypot(z)) { self.v.0 } else { angle_in(x, z, self.v.0) };
        inside_or_search(self, u, v, p, tol)
    }
    fn transformed(&self, t: &Transform) -> Torus {
        Torus { frame: self.frame.transformed(t), ..*self }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        let prof = NurbsCurve::circular_arc(&profile_frame(v3(self.big_r, 0.0, 0.0)), self.r, self.v.0, self.v.1);
        NurbsSurface::revolve(&self.frame, &prof, self.u.0, self.u.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilted() -> Frame {
        Frame::new(v3(0.3, -0.2, 1.0), v3(1.0, 2.0, 2.0), v3(0.0, 1.0, 0.0)).unwrap()
    }

    #[test]
    fn analytic_derivatives_match_differences_and_normals_point_out() {
        let f = tilted();
        let surfs: Vec<Box<dyn Surface>> = vec![
            Box::new(Plane::new(f, (-1.0, 1.0), (-1.0, 1.0))),
            Box::new(Cylinder::new(f, 0.5, 0.0, 2.0)),
            Box::new(Cone::new(f, 0.2, 0.4, 0.0, 1.0)),
            Box::new(Sphere::new(f, 0.7)),
            Box::new(Torus::new(f, 1.0, 0.25)),
        ];
        let h = 1e-6;
        for s in &surfs {
            let (u, v) = (0.7, 0.4);
            let d = s.derivs(u, v);
            let (a, b, c, e) = (s.derivs(u - h, v), s.derivs(u + h, v), s.derivs(u, v - h), s.derivs(u, v + h));
            assert!(((b.p - a.p) / (2.0 * h) - d.su).norm() < 1e-8);
            assert!(((e.p - c.p) / (2.0 * h) - d.sv).norm() < 1e-8);
            assert!(((b.su - a.su) / (2.0 * h) - d.suu).norm() < 1e-8);
            assert!(((e.su - c.su) / (2.0 * h) - d.suv).norm() < 1e-8);
            assert!(((e.sv - c.sv) / (2.0 * h) - d.svv).norm() < 1e-8);
            // The general curvature formula agrees with any closed form given.
            let n = d.su.cross(d.sv).unit().unwrap();
            assert!((s.normal(u, v).unwrap() - n).norm() < 1e-12);
            let tol = Tolerance::default();
            let p = d.p + n * 0.01;
            let (pu, pv, q) = s.closest(p, &tol);
            assert!((pu - u).abs() < 1e-9 && (pv - v).abs() < 1e-9 && (q.dist(p) - 0.01).abs() < 1e-12, "{pu} {pv}");
        }
        // Outward on the closed ones: the normal points away from the axis or centre.
        let s = Sphere::new(f, 0.7);
        assert!(s.normal(1.0, 0.3).unwrap().dot(s.point(1.0, 0.3) - f.o) > 0.0);
        let general = |s: &dyn Surface, u: f64, v: f64| {
            let c = curvatures_of(&s.derivs(u, v)).unwrap();
            (c.gauss, c.mean)
        };
        let (k, h) = general(&s, 0.3, 0.2);
        assert!((k - 1.0 / 0.49).abs() < 1e-12 && (h + 1.0 / 0.7).abs() < 1e-12);
        let c = Cylinder::new(f, 0.5, 0.0, 2.0);
        let (k, h) = general(&c, 0.3, 0.2);
        assert!(k.abs() < 1e-12 && (h + 1.0).abs() < 1e-12);
    }

    #[test]
    fn nurbs_forms_lie_on_their_surfaces() {
        let f = tilted();
        let tol = Tolerance::default();
        let surfs: Vec<Box<dyn Surface>> = vec![
            Box::new(Plane::new(f, (-1.0, 2.0), (0.5, 1.0))),
            Box::new(Cylinder { u: (0.5, 2.0), ..Cylinder::new(f, 0.5, -1.0, 2.0) }),
            Box::new(Cone::new(f, 0.2, 0.4, -0.3, 1.0)),
            Box::new(Sphere { v: (-0.5, 1.2), ..Sphere::new(f, 0.7) }),
            Box::new(Torus::new(f, 1.0, 0.25)),
        ];
        for s in &surfs {
            let n = s.to_nurbs();
            let [(ua, ub), (va, vb)] = n.domain();
            for i in 0..=10 {
                for j in 0..=10 {
                    let p = n.point(ua + (ub - ua) * i as f64 / 10.0, va + (vb - va) * j as f64 / 10.0);
                    let (_, _, q) = s.closest(p, &tol);
                    assert!(p.dist(q) < 1e-12, "{}", p.dist(q));
                }
            }
            // The corners are the same points.
            let [(a, b), (c, d)] = s.domain();
            let ns = n.domain();
            assert!(s.point(a, c).dist(n.point(ns[0].0, ns[1].0)) < 1e-12 && s.point(b, d).dist(n.point(ns[0].1, ns[1].1)) < 1e-12);
        }
    }
}
