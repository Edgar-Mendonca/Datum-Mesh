//! Points and vectors in 2D and 3D, frames, rigid transforms and bounding boxes. Lengths in
//! metres. A point and a vector share one type (`Vec3`, with `Point3` as its other name); the
//! transforms say which they are moving (`point`, `vector`, `normal`).

use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A vector or point in 3D.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
pub type Point3 = Vec3;

/// A vector or point in 2D (the sketch plane, a surface's parameters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}
pub type Point2 = Vec2;

pub const fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}
pub const fn v2(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

impl Vec3 {
    pub const ZERO: Vec3 = v3(0.0, 0.0, 0.0);
    pub const X: Vec3 = v3(1.0, 0.0, 0.0);
    pub const Y: Vec3 = v3(0.0, 1.0, 0.0);
    pub const Z: Vec3 = v3(0.0, 0.0, 1.0);
    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn norm2(self) -> f64 {
        self.dot(self)
    }
    pub fn norm(self) -> f64 {
        self.norm2().sqrt()
    }
    pub fn dist(self, o: Vec3) -> f64 {
        (self - o).norm()
    }
    /// The unit vector along this one, or `None` for the zero vector.
    pub fn unit(self) -> Option<Vec3> {
        let l = self.norm();
        (l > 0.0 && l.is_finite()).then(|| self / l)
    }
    pub fn lerp(self, o: Vec3, t: f64) -> Vec3 {
        self + (o - self) * t
    }
    /// A unit vector perpendicular to this one (any of them; stable: built from the smallest
    /// component's axis).
    pub fn any_perpendicular(self) -> Vec3 {
        let a = v3(self.x.abs(), self.y.abs(), self.z.abs());
        let e = if a.x <= a.y && a.x <= a.z { Vec3::X } else if a.y <= a.z { Vec3::Y } else { Vec3::Z };
        self.cross(e).unit().unwrap_or(Vec3::X)
    }
    /// The angle between two vectors in [0, π], accurate near 0 and π (atan2 of |a×b| and a·b).
    pub fn angle(self, o: Vec3) -> f64 {
        self.cross(o).norm().atan2(self.dot(o))
    }
    pub fn max_abs(self) -> f64 {
        self.x.abs().max(self.y.abs()).max(self.z.abs())
    }
}

impl Vec2 {
    pub fn dot(self, o: Vec2) -> f64 {
        self.x * o.x + self.y * o.y
    }
    /// The z of the 3D cross product: positive when `o` is anticlockwise from `self`.
    pub fn cross(self, o: Vec2) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn unit(self) -> Option<Vec2> {
        let l = self.norm();
        (l > 0.0 && l.is_finite()).then(|| v2(self.x / l, self.y / l))
    }
    /// This vector turned a quarter anticlockwise.
    pub fn perp(self) -> Vec2 {
        v2(-self.y, self.x)
    }
}

macro_rules! ops {
    ($t:ident, $($f:ident),+) => {
        impl Add for $t { type Output = $t; fn add(self, o: $t) -> $t { $t { $($f: self.$f + o.$f),+ } } }
        impl Sub for $t { type Output = $t; fn sub(self, o: $t) -> $t { $t { $($f: self.$f - o.$f),+ } } }
        impl Mul<f64> for $t { type Output = $t; fn mul(self, s: f64) -> $t { $t { $($f: self.$f * s),+ } } }
        impl Mul<$t> for f64 { type Output = $t; fn mul(self, v: $t) -> $t { v * self } }
        impl Div<f64> for $t { type Output = $t; fn div(self, s: f64) -> $t { $t { $($f: self.$f / s),+ } } }
        impl Neg for $t { type Output = $t; fn neg(self) -> $t { $t { $($f: -self.$f),+ } } }
        impl AddAssign for $t { fn add_assign(&mut self, o: $t) { $(self.$f += o.$f;)+ } }
        impl SubAssign for $t { fn sub_assign(&mut self, o: $t) { $(self.$f -= o.$f;)+ } }
    };
}
ops!(Vec3, x, y, z);
ops!(Vec2, x, y);

/// A right-handed orthonormal frame: an origin and three unit axes, z = x × y.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub o: Point3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Default for Frame {
    fn default() -> Self {
        Frame::WORLD
    }
}

impl Frame {
    pub const WORLD: Frame = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Y, z: Vec3::Z };
    /// The frame at `o` with z along `z` and x along the part of `x_hint` perpendicular to z (any
    /// perpendicular if the hint is along z). `None` if `z` is the zero vector.
    pub fn new(o: Point3, z: Vec3, x_hint: Vec3) -> Option<Frame> {
        let z = z.unit()?;
        let x = (x_hint - z * x_hint.dot(z)).unit().filter(|_| x_hint.cross(z).norm() > crate::tol::Tolerance::ANGULAR * x_hint.norm()).unwrap_or_else(|| z.any_perpendicular());
        let y = z.cross(x);
        Some(Frame { o, x, y, z })
    }
    /// The frame at `o` with z along `z` and its x chosen for you.
    pub fn with_z(o: Point3, z: Vec3) -> Option<Frame> {
        let z = z.unit()?;
        Frame::new(o, z, z.any_perpendicular())
    }
    /// World coordinates of local (a, b, c).
    pub fn at(&self, a: f64, b: f64, c: f64) -> Point3 {
        self.o + self.x * a + self.y * b + self.z * c
    }
    /// Local coordinates of a world point.
    pub fn local(&self, p: Point3) -> Vec3 {
        let d = p - self.o;
        v3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }
    /// Local components of a world vector.
    pub fn local_vec(&self, d: Vec3) -> Vec3 {
        v3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }
    pub fn transformed(&self, t: &Transform) -> Frame {
        Frame { o: t.point(self.o), x: t.vector(self.x), y: t.vector(self.y), z: t.vector(self.z) }
    }
}

/// A rigid transform: a proper rotation R (orthonormal, det +1) then a translation t:
/// p ↦ R p + t. The constructors only make rigid ones, so normals turn like vectors.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// The rotation, row by row.
    pub r: [[f64; 3]; 3],
    pub t: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Transform::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: Vec3::ZERO };
    pub fn translation(t: Vec3) -> Transform {
        Transform { t, ..Transform::IDENTITY }
    }
    /// A turn of `angle` radians about the line through `about` along `axis` (right-hand rule),
    /// by Rodrigues' formula R = I + sin θ K + (1 − cos θ) K². `None` for a zero axis.
    pub fn rotation(about: Point3, axis: Vec3, angle: f64) -> Option<Transform> {
        let k = axis.unit()?;
        let (s, c) = angle.sin_cos();
        let kk = [[0.0, -k.z, k.y], [k.z, 0.0, -k.x], [-k.y, k.x, 0.0]];
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                let k2: f64 = (0..3).map(|m| kk[i][m] * kk[m][j]).sum();
                *x = if i == j { 1.0 } else { 0.0 } + s * kk[i][j] + (1.0 - c) * k2;
            }
        }
        let rot = Transform { r, t: Vec3::ZERO };
        // Fixed point `about`: t = about − R about.
        Some(Transform { r, t: about - rot.vector(about) })
    }
    /// The transform taking local coordinates of `f` to world coordinates.
    pub fn from_frame(f: &Frame) -> Transform {
        Transform { r: [[f.x.x, f.y.x, f.z.x], [f.x.y, f.y.y, f.z.y], [f.x.z, f.y.z, f.z.z]], t: f.o }
    }
    /// The transform moving frame `a` onto frame `b` (a's local coordinates become b's).
    pub fn frame_to_frame(a: &Frame, b: &Frame) -> Transform {
        Transform::from_frame(a).inverse().then(&Transform::from_frame(b))
    }
    pub fn vector(&self, v: Vec3) -> Vec3 {
        let r = &self.r;
        v3(r[0][0] * v.x + r[0][1] * v.y + r[0][2] * v.z, r[1][0] * v.x + r[1][1] * v.y + r[1][2] * v.z, r[2][0] * v.x + r[2][1] * v.y + r[2][2] * v.z)
    }
    pub fn point(&self, p: Point3) -> Point3 {
        self.vector(p) + self.t
    }
    /// A surface normal: for a rigid transform the inverse transpose of R is R itself.
    pub fn normal(&self, n: Vec3) -> Vec3 {
        self.vector(n)
    }
    /// This transform, then `next`: p ↦ next(self(p)).
    pub fn then(&self, next: &Transform) -> Transform {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x = (0..3).map(|m| next.r[i][m] * self.r[m][j]).sum();
            }
        }
        Transform { r, t: next.point(self.t) }
    }
    /// The inverse: Rᵀ and −Rᵀ t.
    pub fn inverse(&self) -> Transform {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x = self.r[j][i];
            }
        }
        let inv = Transform { r, t: Vec3::ZERO };
        Transform { r, t: -inv.vector(self.t) }
    }
}

/// An axis-aligned bounding box; empty until a point is added.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bbox {
    pub min: Point3,
    pub max: Point3,
}

impl Default for Bbox {
    fn default() -> Self {
        Bbox::EMPTY
    }
}

impl Bbox {
    pub const EMPTY: Bbox = Bbox { min: v3(f64::INFINITY, f64::INFINITY, f64::INFINITY), max: v3(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY) };
    pub fn of(points: impl IntoIterator<Item = Point3>) -> Bbox {
        let mut b = Bbox::EMPTY;
        for p in points {
            b.add(p);
        }
        b
    }
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }
    pub fn add(&mut self, p: Point3) {
        self.min = v3(self.min.x.min(p.x), self.min.y.min(p.y), self.min.z.min(p.z));
        self.max = v3(self.max.x.max(p.x), self.max.y.max(p.y), self.max.z.max(p.z));
    }
    pub fn union(&self, o: &Bbox) -> Bbox {
        let mut b = *self;
        if !o.is_empty() {
            b.add(o.min);
            b.add(o.max);
        }
        b
    }
    /// The box grown by `d` on every side.
    pub fn expanded(&self, d: f64) -> Bbox {
        if self.is_empty() { *self } else { Bbox { min: self.min - v3(d, d, d), max: self.max + v3(d, d, d) } }
    }
    /// Whether `p` is inside or within `tol` of the box.
    pub fn contains(&self, p: Point3, tol: f64) -> bool {
        !self.is_empty() && p.x >= self.min.x - tol && p.y >= self.min.y - tol && p.z >= self.min.z - tol && p.x <= self.max.x + tol && p.y <= self.max.y + tol && p.z <= self.max.z + tol
    }
    pub fn overlaps(&self, o: &Bbox, tol: f64) -> bool {
        !self.is_empty() && !o.is_empty() && self.min.x <= o.max.x + tol && o.min.x <= self.max.x + tol && self.min.y <= o.max.y + tol && o.min.y <= self.max.y + tol && self.min.z <= o.max.z + tol && o.min.z <= self.max.z + tol
    }
    /// The length of the diagonal (0 for an empty box): the model size for `Tolerance::for_size`.
    pub fn diagonal(&self) -> f64 {
        if self.is_empty() { 0.0 } else { (self.max - self.min).norm() }
    }
    pub fn centre(&self) -> Point3 {
        (self.min + self.max) * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.dist(b) < 1e-12
    }

    #[test]
    fn rotations_compose_and_invert() {
        let a = Transform::rotation(v3(1.0, 0.0, 0.0), Vec3::Z, PI / 2.0).unwrap();
        // (2,0,0) about (1,0,0) a quarter turn: (1,1,0).
        assert!(close(a.point(v3(2.0, 0.0, 0.0)), v3(1.0, 1.0, 0.0)));
        let b = Transform::translation(v3(0.0, 0.0, 3.0));
        let ab = a.then(&b);
        let p = v3(0.3, -0.7, 1.1);
        assert!(close(ab.point(p), b.point(a.point(p))));
        assert!(close(ab.inverse().point(ab.point(p)), p));
        assert!(close(Transform::IDENTITY.point(p), p));
    }

    #[test]
    fn frames_are_orthonormal_and_map_both_ways() {
        let f = Frame::new(v3(1.0, 2.0, 3.0), v3(1.0, 1.0, 1.0), v3(1.0, 0.0, 0.0)).unwrap();
        assert!((f.x.dot(f.y)).abs() < 1e-15 && (f.x.cross(f.y) - f.z).norm() < 1e-15);
        let p = v3(-0.4, 0.9, 2.2);
        let l = f.local(p);
        assert!(close(f.at(l.x, l.y, l.z), p));
        let t = Transform::from_frame(&f);
        assert!(close(t.point(l), p));
        // A hint along z still gives a frame.
        let g = Frame::new(Vec3::ZERO, Vec3::Z, Vec3::Z * 2.0).unwrap();
        assert!(g.x.dot(Vec3::Z).abs() < 1e-15);
        assert!(Frame::new(Vec3::ZERO, Vec3::ZERO, Vec3::X).is_none());
        let h = Frame::new(v3(5.0, 0.0, 0.0), Vec3::Y, Vec3::Z).unwrap();
        let m = Transform::frame_to_frame(&f, &h);
        assert!(close(m.point(f.at(0.1, 0.2, 0.3)), h.at(0.1, 0.2, 0.3)));
    }

    #[test]
    fn boxes_grow_and_test() {
        let mut b = Bbox::EMPTY;
        assert!(b.is_empty() && b.diagonal() == 0.0);
        b.add(v3(0.0, 0.0, 0.0));
        b.add(v3(1.0, 2.0, 2.0));
        assert_eq!(b.diagonal(), 3.0);
        assert!(b.contains(v3(1.0 + 1e-10, 1.0, 1.0), 1e-9) && !b.contains(v3(1.1, 1.0, 1.0), 1e-9));
        assert!(b.overlaps(&Bbox::of([v3(0.5, 0.5, 0.5), v3(4.0, 4.0, 4.0)]), 0.0));
        assert!(Vec3::X.angle(Vec3::Y) - PI / 2.0 < 1e-15);
    }
}
