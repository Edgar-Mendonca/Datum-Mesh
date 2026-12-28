//! The one tolerance policy. Every comparison in the engine goes through a `Tolerance`; there
//! are no other epsilons in the geometry code (numerical methods keep their own convergence
//! targets, which are derived from it).
//!
//! - **Linear** (metres): two points closer than this are the same point; a gap narrower than
//!   this is closed. It is relative to the model's size, `REL_LINEAR` × size, with the absolute
//!   floor `MIN_LINEAR`, so a part a few millimetres across and a frame of tens of metres are both
//!   resolved to about nine significant figures, well above the double-precision noise (about
//!   10⁻¹⁶ × size) that sums and products of coordinates carry.
//! - **Angular** (radians): two directions closer than this are parallel; a direction within this
//!   of a right angle to another is perpendicular. It does not depend on size.
//! - A **parameter** tolerance is not stored: it is the linear one over the speed of the curve
//!   or surface there (`param`), so it means the same distance in space everywhere.
//!
//! The values follow the usual practice for modelling in double precision (Hoffmann, *Geometric
//! and Solid Modeling*, 1989, ch. 4: a model is consistent when every incidence holds within one
//! fixed resolution, chosen well above the arithmetic's rounding).

use crate::basics::{Point3, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tolerance {
    /// Points this close are the same (m).
    pub linear: f64,
    /// Directions this close are parallel (rad).
    pub angular: f64,
}

impl Default for Tolerance {
    /// The tolerance for a model about a metre across.
    fn default() -> Self {
        Tolerance::for_size(1.0)
    }
}

impl Tolerance {
    /// Linear tolerance as a fraction of the model's size.
    pub const REL_LINEAR: f64 = 1e-9;
    /// The smallest linear tolerance, for tiny or empty models (m).
    pub const MIN_LINEAR: f64 = 1e-12;
    /// The angular tolerance (rad).
    pub const ANGULAR: f64 = 1e-10;

    /// The tolerance for a model whose bounding box has diagonal `size` (m).
    pub fn for_size(size: f64) -> Tolerance {
        let s = if size.is_finite() { size.abs() } else { 1.0 };
        Tolerance { linear: (Self::REL_LINEAR * s).max(Self::MIN_LINEAR), angular: Self::ANGULAR }
    }
    /// A distance that counts as zero.
    pub fn is_zero(&self, d: f64) -> bool {
        d.abs() <= self.linear
    }
    pub fn same_point(&self, a: Point3, b: Point3) -> bool {
        a.dist(b) <= self.linear
    }
    /// Whether two lengths are equal.
    pub fn same_length(&self, a: f64, b: f64) -> bool {
        (a - b).abs() <= self.linear
    }
    /// Whether two directions are parallel or opposite (the sine of the angle between them is
    /// within the angular tolerance). Zero vectors are parallel to nothing.
    pub fn parallel(&self, a: Vec3, b: Vec3) -> bool {
        let (la, lb) = (a.norm(), b.norm());
        la > 0.0 && lb > 0.0 && a.cross(b).norm() <= self.angular * la * lb
    }
    /// Whether two directions are at a right angle.
    pub fn perpendicular(&self, a: Vec3, b: Vec3) -> bool {
        let (la, lb) = (a.norm(), b.norm());
        la > 0.0 && lb > 0.0 && a.dot(b).abs() <= self.angular * la * lb
    }
    /// Whether a vector is too short to give a direction.
    pub fn is_zero_vector(&self, v: Vec3) -> bool {
        v.norm() <= self.linear
    }
    /// The parameter step that moves a curve going at `speed` (m per unit parameter) by the
    /// linear tolerance; infinite where the curve stops.
    pub fn param(&self, speed: f64) -> f64 {
        if speed > 0.0 { self.linear / speed } else { f64::INFINITY }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basics::v3;

    #[test]
    fn relative_with_a_floor() {
        assert_eq!(Tolerance::for_size(2.0).linear, 2e-9);
        assert_eq!(Tolerance::for_size(0.0).linear, Tolerance::MIN_LINEAR);
        assert_eq!(Tolerance::for_size(f64::NAN).linear, 1e-9);
        let t = Tolerance::default();
        assert!(t.same_point(v3(1.0, 0.0, 0.0), v3(1.0 + 5e-10, 0.0, 0.0)));
        assert!(!t.same_point(v3(1.0, 0.0, 0.0), v3(1.0 + 5e-9, 0.0, 0.0)));
        assert!(t.parallel(v3(1.0, 0.0, 0.0), v3(-3.0, 1e-11, 0.0)) && !t.parallel(v3(1.0, 0.0, 0.0), v3(1.0, 1e-9, 0.0)));
        assert!(!t.parallel(Vec3::ZERO, Vec3::X));
        assert!(t.perpendicular(Vec3::X, v3(1e-11, 1.0, 0.0)));
        assert_eq!(t.param(2.0), 5e-10);
    }
}
