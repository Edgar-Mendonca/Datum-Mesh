//! Datum Mesh's own geometry engine (G1, foundations): points, vectors, frames and rigid
//! transforms; one tolerance policy; curves (line, circle, ellipse, NURBS) and surfaces (plane,
//! cylinder, cone, sphere, torus, NURBS) that evaluate, measure and project; and the first
//! intersections in closed form; and (G2) the sketcher, `sketch`: constraints and dimensions
//! solved by least-change Newton steps, degrees of freedom and conflicts from the Jacobian's rank,
//! the edit tools, closed regions, and the window's sketch commands; and (G3) the boundary
//! representation, `brep`: half-edge solids made by Euler operators, checked, named, measured,
//! meshed and written as STEP; and (G4) the first features, `feature`: sweeps, cuts and holes
//! made exactly without a general Boolean, patterns, mirror, moves, construction planes and the
//! feature timeline with lasting names; and (G5) the Booleans, `boolean`: union, subtraction and
//! intersection of solids, a solid or a face split by a plane, with lasting names through them.
//! Written from the published
//! methods (see README.md); SI units (metres, radians). `verification()`,
//! `sketch_verification()`, `brep_verification()`, `feature_verification()` and
//! `boolean_verification()` give its rows of the verification report.

pub mod basics;
pub mod boolean;
pub mod brep;
pub mod curve;
pub mod feature;
pub mod intersect;
pub mod nurbs;
pub mod quad;
pub mod surface;
pub mod tol;
mod verify;

pub use basics::{v2, v3, Bbox, Frame, Point2, Point3, Transform, Vec2, Vec3};
pub use curve::{Circle, Curve, Ellipse, Line};
pub use nurbs::{NurbsCurve, NurbsSurface};
pub use surface::{Cone, Curvatures, Cylinder, Plane, Sphere, SurfDerivs, Surface, Torus};
pub use tol::Tolerance;
pub use brep::verify::brep_verification;
pub use boolean::verify::boolean_verification;
pub use feature::verify::feature_verification;
pub use sketch::verify::sketch_verification;
pub use verify::{verification, Row};
pub mod sketch;
