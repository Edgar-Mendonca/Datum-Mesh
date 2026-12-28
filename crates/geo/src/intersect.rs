//! Intersections in closed form: a line with a plane, a sphere and a cylinder; a plane with a
//! plane, a cylinder and a sphere. The surfaces are taken whole (planes infinite, cylinders
//! infinitely long), not trimmed to their parameter rectangles; the caller keeps what falls on
//! its faces. Tangency and the degenerate cases (parallel, coincident, a line lying in the
//! surface) are decided with the tolerance and reported as such, never as nearly-equal pairs.
//! The constructions are the classical ones (Hoffmann, *Geometric and Solid Modeling*, 1989,
//! §§ 7.2–7.3 on quadric intersections; Patrikalakis and Maekawa, *Shape Interrogation*, 2002,
//! § 5.4 for the plane sections of the natural quadrics).

use crate::basics::{Frame, Point3, Vec3};
use crate::curve::{Circle, Ellipse, Line};
use crate::surface::{Cylinder, Plane, Sphere};
use crate::tol::Tolerance;

/// Where a line o + t d meets a surface: points with their parameters t (in units of the given
/// d, sorted; one point for a tangent line), or the whole line lying in the surface.
#[derive(Clone, Debug, PartialEq)]
pub enum LineHit {
    Points(Vec<(f64, Point3)>),
    Contained,
}

impl LineHit {
    pub fn points(&self) -> &[(f64, Point3)] {
        match self {
            LineHit::Points(p) => p,
            LineHit::Contained => &[],
        }
    }
}

/// The section of a surface by a plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    /// They do not meet.
    None,
    /// They touch at one point (a plane tangent to a sphere).
    Point(Point3),
    /// One line: a plane tangent to a cylinder along it.
    Line(Line),
    /// Two parallel lines: a plane parallel to a cylinder's axis, cutting it.
    Lines(Line, Line),
    Circle(Circle),
    Ellipse(Ellipse),
}

/// A plane meeting a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlanePlane {
    Parallel,
    Same,
    /// The line through `p` along unit `d` (d = n1 × n2, normalised).
    Line { p: Point3, d: Vec3 },
}

fn unit_line(d: Vec3) -> Option<(Vec3, f64)> {
    let l = d.norm();
    (l > 0.0).then(|| (d / l, l))
}

/// A line o + t d and a plane: one point, or none if parallel, or `Contained`.
pub fn line_plane(o: Point3, d: Vec3, pl: &Plane, tol: &Tolerance) -> LineHit {
    let Some((du, len)) = unit_line(d) else { return LineHit::Points(vec![]) };
    let n = pl.frame.z;
    let h = pl.height(o);
    let s = du.dot(n);
    if s.abs() <= tol.angular {
        return if tol.is_zero(h) { LineHit::Contained } else { LineHit::Points(vec![]) };
    }
    let t = -h / s;
    LineHit::Points(vec![(t / len, o + du * t)])
}

/// A line and a sphere: the roots of |o + t d − c|² = r², decided by the distance δ from the
/// centre to the line: two points if δ < r, one (tangent) if |δ − r| is within the tolerance.
pub fn line_sphere(o: Point3, d: Vec3, s: &Sphere, tol: &Tolerance) -> LineHit {
    let Some((du, len)) = unit_line(d) else { return LineHit::Points(vec![]) };
    let w = o - s.centre();
    let b = w.dot(du);
    let foot = o - du * b;
    let delta = (w - du * b).norm();
    LineHit::Points(chord(foot, du, len, -b, delta, s.r, tol))
}

/// Points at distance r from a point (or an axis) on the line, given the foot of the
/// perpendicular (at parameter tf along the unit direction) and the distance δ to it.
fn chord(foot: Point3, du: Vec3, len: f64, tf: f64, delta: f64, r: f64, tol: &Tolerance) -> Vec<(f64, Point3)> {
    if tol.same_length(delta, r) {
        return vec![(tf / len, foot)];
    }
    if delta > r {
        return vec![];
    }
    let half = (r * r - delta * delta).sqrt();
    vec![((tf - half) / len, foot - du * half), ((tf + half) / len, foot + du * half)]
}

/// A line and the infinite cylinder: in the plane across the axis the line's shadow meets the
/// circle of radius r (as with the sphere, with the distance to the axis); a line along the axis
/// either lies in the surface or misses it.
pub fn line_cylinder(o: Point3, d: Vec3, c: &Cylinder, tol: &Tolerance) -> LineHit {
    let Some((du, len)) = unit_line(d) else { return LineHit::Points(vec![]) };
    let f = &c.frame;
    let lo = f.local(o);
    let ld = f.local_vec(du);
    let across = ld.x.hypot(ld.y);
    if across <= tol.angular {
        return if tol.same_length(lo.x.hypot(lo.y), c.r) { LineHit::Contained } else { LineHit::Points(vec![]) };
    }
    // In the cross-section the shadow moves at speed `across` per unit t.
    let tf = -(lo.x * ld.x + lo.y * ld.y) / (across * across);
    let (fx, fy) = (lo.x + ld.x * tf, lo.y + ld.y * tf);
    let delta = fx.hypot(fy);
    if tol.same_length(delta, c.r) {
        return LineHit::Points(vec![(tf / len, o + du * tf)]);
    }
    if delta > c.r {
        return LineHit::Points(vec![]);
    }
    let half = (c.r * c.r - delta * delta).sqrt() / across;
    LineHit::Points(vec![((tf - half) / len, o + du * (tf - half)), ((tf + half) / len, o + du * (tf + half))])
}

/// Two planes: with unit normals n1, n2 and heights h1 = n1·o1, h2 = n2·o2, the line along
/// n1 × n2 through p = ((h1 − h2 c) n1 + (h2 − h1 c) n2) / (1 − c²), c = n1·n2, the point of the
/// line nearest the world origin.
pub fn plane_plane(a: &Plane, b: &Plane, tol: &Tolerance) -> PlanePlane {
    let (n1, n2) = (a.frame.z, b.frame.z);
    let l = n1.cross(n2);
    if l.norm() <= tol.angular {
        return if tol.is_zero(b.height(a.frame.o)) { PlanePlane::Same } else { PlanePlane::Parallel };
    }
    let (h1, h2, c) = (n1.dot(a.frame.o), n2.dot(b.frame.o), n1.dot(n2));
    let den = 1.0 - c * c;
    PlanePlane::Line { p: (n1 * (h1 - h2 * c) + n2 * (h2 - h1 * c)) / den, d: l.unit().unwrap() }
}

/// A plane and a sphere: the distance δ of the centre from the plane gives a circle of radius
/// √(r² − δ²) about the centre's foot, one point if |δ| = r, or nothing.
pub fn plane_sphere(pl: &Plane, s: &Sphere, tol: &Tolerance) -> Section {
    let n = pl.frame.z;
    let delta = pl.height(s.centre());
    let foot = s.centre() - n * delta;
    if tol.same_length(delta.abs(), s.r) {
        return Section::Point(foot);
    }
    if delta.abs() > s.r {
        return Section::None;
    }
    Section::Circle(Circle::full(Frame::new(foot, n, pl.frame.x).unwrap(), (s.r * s.r - delta * delta).sqrt()))
}

/// A plane and the infinite cylinder, by the angle between the plane's normal n and the axis z:
/// - n ⟂ z (the plane holds the axis direction): the distance δ of the axis from the plane gives
///   two lines along z at ±√(r² − δ²) from the axis's foot, one tangent line, or nothing;
/// - n ∥ z: a circle of radius r where the axis meets the plane;
/// - otherwise an ellipse centred where the axis meets the plane, its minor semi-axis r along
///   m = n × z / |n × z| (level across the axis) and its major semi-axis r / |n · z| along
///   n × m, in the plane.
///
/// The lines run over the cylinder's v range.
pub fn plane_cylinder(pl: &Plane, cy: &Cylinder, tol: &Tolerance) -> Section {
    let n = pl.frame.z;
    let z = cy.frame.z;
    let c = n.dot(z);
    let o = cy.frame.o;
    if c.abs() <= tol.angular {
        let delta = pl.height(o);
        let foot = o - n * delta;
        let line = |p: Point3| Line { o: p, d: z, t0: cy.v.0, t1: cy.v.1 };
        if tol.same_length(delta.abs(), cy.r) {
            return Section::Line(line(foot));
        }
        if delta.abs() > cy.r {
            return Section::None;
        }
        let side = n.cross(z).unit().unwrap();
        let half = (cy.r * cy.r - delta * delta).sqrt();
        return Section::Lines(line(foot - side * half), line(foot + side * half));
    }
    let centre = o + z * (-pl.height(o) / c);
    let m = n.cross(z);
    if m.norm() <= tol.angular {
        return Section::Circle(Circle::full(Frame::new(centre, z, cy.frame.x).unwrap(), cy.r));
    }
    let m = m.unit().unwrap();
    let major = n.cross(m);
    Section::Ellipse(Ellipse::full(Frame::new(centre, n, major).unwrap(), cy.r / c.abs(), cy.r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basics::v3;
    use crate::curve::Curve;
    use std::f64::consts::PI;

    #[test]
    fn lines_meet_planes_spheres_and_cylinders() {
        let tol = Tolerance::default();
        let pl = Plane::new(Frame::new(v3(0.0, 0.0, 1.0), Vec3::Z, Vec3::X).unwrap(), (-1.0, 1.0), (-1.0, 1.0));
        assert_eq!(line_plane(Vec3::ZERO, v3(1.0, 0.0, 2.0), &pl, &tol), LineHit::Points(vec![(0.5, v3(0.5, 0.0, 1.0))]));
        assert_eq!(line_plane(Vec3::ZERO, Vec3::X, &pl, &tol), LineHit::Points(vec![]));
        assert_eq!(line_plane(Vec3::Z, Vec3::X, &pl, &tol), LineHit::Contained);
        let s = Sphere::new(Frame::WORLD, 2.0);
        let h = line_sphere(v3(-5.0, 1.0, 0.0), v3(2.0, 0.0, 0.0), &s, &tol);
        let p = h.points();
        assert!(p.len() == 2 && (p[0].0 - (5.0 - 3f64.sqrt()) / 2.0).abs() < 1e-15 && (p[1].1.norm() - 2.0).abs() < 1e-15);
        assert_eq!(line_sphere(v3(-5.0, 2.0, 0.0), Vec3::X, &s, &tol).points().len(), 1);
        assert!(line_sphere(v3(-5.0, 2.1, 0.0), Vec3::X, &s, &tol).points().is_empty());
        let cy = Cylinder::new(Frame::WORLD, 1.0, 0.0, 1.0);
        let h = line_cylinder(v3(-3.0, 0.0, 0.0), v3(1.0, 0.0, 1.0), &cy, &tol);
        assert!(h.points().len() == 2 && h.points()[0].1.dist(v3(-1.0, 0.0, 2.0)) < 1e-15);
        assert_eq!(line_cylinder(v3(1.0, 0.0, 0.0), Vec3::Z, &cy, &tol), LineHit::Contained);
        assert!(line_cylinder(v3(0.5, 0.0, 0.0), Vec3::Z, &cy, &tol).points().is_empty());
        assert_eq!(line_cylinder(v3(-3.0, 1.0, 0.0), Vec3::X, &cy, &tol).points().len(), 1);
        // Within the tolerance of tangent is tangent; beyond it, two points or none.
        assert_eq!(line_sphere(v3(-5.0, 2.0 + 5e-10, 0.0), Vec3::X, &s, &tol).points().len(), 1);
        assert_eq!(line_sphere(v3(-5.0, 2.0 - 1e-6, 0.0), Vec3::X, &s, &tol).points().len(), 2);
        assert_eq!(line_cylinder(v3(-3.0, 1.0 - 5e-10, 0.0), Vec3::X, &cy, &tol).points().len(), 1);
        // Nearly parallel within the angular tolerance counts as parallel.
        assert_eq!(line_plane(Vec3::ZERO, v3(1.0, 0.0, 1e-11), &pl, &tol), LineHit::Points(vec![]));
        assert_eq!(line_plane(Vec3::ZERO, Vec3::ZERO, &pl, &tol), LineHit::Points(vec![]));
        // The same answers after moving everything rigidly.
        let m = crate::basics::Transform::rotation(v3(1.0, 2.0, 3.0), v3(1.0, -1.0, 2.0), 0.8).unwrap();
        let hm = line_sphere(m.point(v3(-5.0, 1.0, 0.0)), m.vector(Vec3::X), &crate::surface::Surface::transformed(&s, &m), &tol);
        assert!((hm.points()[0].0 - (5.0 - 3f64.sqrt())).abs() < 1e-14);
    }

    #[test]
    fn plane_sections() {
        let tol = Tolerance::default();
        let flat = |o: Point3, n: Vec3| Plane::new(Frame::with_z(o, n).unwrap(), (-1.0, 1.0), (-1.0, 1.0));
        let (a, b) = (flat(Vec3::ZERO, Vec3::Z), flat(v3(0.0, 0.0, 3.0), v3(0.0, 1.0, 1.0)));
        let PlanePlane::Line { p, d } = plane_plane(&a, &b, &tol) else { panic!() };
        assert!(a.height(p).abs() < 1e-15 && b.height(p).abs() < 1e-15 && d.dot(Vec3::X).abs() > 1.0 - 1e-15);
        assert_eq!(plane_plane(&a, &flat(Vec3::Z, -Vec3::Z), &tol), PlanePlane::Parallel);
        assert_eq!(plane_plane(&a, &flat(Vec3::X, -Vec3::Z), &tol), PlanePlane::Same);
        let s = Sphere::new(Frame::WORLD, 2.0);
        let Section::Circle(c) = plane_sphere(&flat(Vec3::Z, Vec3::Z), &s, &tol) else { panic!() };
        assert!((c.r - 3f64.sqrt()).abs() < 1e-15);
        assert_eq!(plane_sphere(&flat(v3(0.0, 0.0, 2.0), Vec3::Z), &s, &tol), Section::Point(v3(0.0, 0.0, 2.0)));
        let cy = Cylinder::new(Frame::WORLD, 1.0, 0.0, 1.0);
        let th = PI / 3.0;
        let Section::Ellipse(e) = plane_cylinder(&flat(Vec3::ZERO, v3(-th.sin(), 0.0, th.cos())), &cy, &tol) else { panic!() };
        assert!((e.a - 2.0).abs() < 1e-14 && e.b == 1.0);
        for k in 0..12 {
            let q = e.point(k as f64);
            assert!((q.x.hypot(q.y) - 1.0).abs() < 1e-14);
        }
        let Section::Lines(l1, l2) = plane_cylinder(&flat(v3(0.5, 0.0, 0.0), Vec3::X), &cy, &tol) else { panic!() };
        assert!((l1.o.dist(l2.o) - 3f64.sqrt()).abs() < 1e-15);
        assert!(matches!(plane_cylinder(&flat(v3(1.0, 0.0, 0.0), Vec3::X), &cy, &tol), Section::Line(_)));
        assert!(matches!(plane_cylinder(&flat(v3(1.5, 0.0, 0.0), Vec3::X), &cy, &tol), Section::None));
        assert!(matches!(plane_cylinder(&flat(v3(0.0, 0.0, 0.3), Vec3::Z), &cy, &tol), Section::Circle(c) if (c.centre().z - 0.3).abs() < 1e-15));
    }
}
