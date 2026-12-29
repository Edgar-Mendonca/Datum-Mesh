//! Datum Mesh's own geometry engine (G1, foundations): points, vectors, frames and rigid
//! transforms; one tolerance policy; curves (line, circle, ellipse, NURBS) and surfaces (plane,
//! cylinder, cone, sphere, torus, NURBS) that evaluate, measure and project; and the first
//! intersections in closed form. Written from the published methods (see README.md); SI units
//! (metres, radians). `verification()` gives its rows of the verification report.

pub mod basics;
pub mod curve;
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
pub use sketch::verify::sketch_verification;
pub use verify::{verification, Row};
pub mod sketch;
