//! The boundary representation (stage G3): a solid as its bounding faces, their loops of
//! half-edges, edges and vertices, in the half-edge structure of M. Mäntylä, *An Introduction to
//! Solid Modeling* (1988), ch. 10, built and changed by Euler operators (ch. 9, 11; `euler`),
//! so that V − E + F − R = 2(S − H) holds at every step (a Boolean's result is joined from its
//! faces directly and then checked, `crate::boolean`); checked for validity (closed, oriented,
//! manifold, loops closed, geometry on its topology; `check`); with lasting names on faces and
//! edges (the feature that made them and their role in it); exact geometry (faces on G1
//! surfaces, edges on G1 curves); mass properties by the divergence theorem (`mass`); display
//! meshes (`mesh`); and STEP files, ISO 10303-21 (`step`).
//!
//! - A **half-edge** starts at a vertex, belongs to one loop and (but for the lone half-edge of a
//!   one-vertex loop) to one edge; `next` and `prev` run round its loop.
//! - An **edge** has two half-edges, `he[0]` running the way its curve runs, `he[1]` the other way.
//! - A **loop** is a closed ring of half-edges; a **face** has its loops (the first the outer one,
//!   the rest rings), lies on its surface and faces outwards along the surface's normal
//!   (Sᵤ × Sᵥ) when `sense` is true, against it when false. Each loop runs anticlockwise seen from
//!   outside: the face is on its left.
//! - The solid's **shells** are its connected sets of faces; S, the number of shells, and H, the
//!   number of through holes (the genus), enter the Euler–Poincaré formula.
//!
//! Lengths in metres.

pub mod build;
mod check;
pub mod euler;
pub mod mass;
pub mod mesh;
pub mod step;
pub mod verify;
#[cfg(test)]
mod tests;

pub use build::{Profile, ProfilePiece};
pub use check::Fault;
pub use mass::MassProps;
pub use mesh::DisplayMesh;

use crate::basics::{Bbox, Point3, Transform, Vec3};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::nurbs::{NurbsCurve, NurbsSurface};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::tol::Tolerance;
use std::f64::consts::PI;

pub type VId = usize;
pub type HId = usize;
pub type EId = usize;
pub type LId = usize;
pub type FId = usize;

/// A lasting name: the feature that made a face or edge and its role there, such as
/// ("box1", "+X"), ("extrude1", "side:c3") or ("revolve1", "seam:side:c0"). It does not depend
/// on the dimensions, so a rebuild with other sizes gives the same names to the same faces.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name {
    pub feature: String,
    pub role: String,
}

impl Name {
    pub fn new(feature: &str, role: &str) -> Name {
        Name { feature: feature.into(), role: role.into() }
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.feature, self.role)
    }
}

/// An edge's curve, running from the vertex of `he[0]` to the vertex of `he[1]` over its
/// parameter range (once round for a closed edge).
#[derive(Clone, Debug, PartialEq)]
pub enum CurveGeom {
    Line(Line),
    Circle(Circle),
    Ellipse(Ellipse),
    Nurbs(NurbsCurve),
}

impl CurveGeom {
    pub fn curve(&self) -> &dyn Curve {
        match self {
            CurveGeom::Line(c) => c,
            CurveGeom::Circle(c) => c,
            CurveGeom::Ellipse(c) => c,
            CurveGeom::Nurbs(c) => c,
        }
    }
    pub fn range(&self) -> (f64, f64) {
        self.curve().range()
    }
    pub fn point(&self, t: f64) -> Point3 {
        self.curve().point(t)
    }
    pub fn start(&self) -> Point3 {
        self.point(self.range().0)
    }
    pub fn end(&self) -> Point3 {
        self.point(self.range().1)
    }
    /// C(t) and C′(t).
    pub fn d1(&self, t: f64) -> (Point3, Vec3) {
        let d = self.curve().derivs(t, 1);
        (d[0], d[1])
    }
    pub fn reversed(&self) -> CurveGeom {
        match self {
            CurveGeom::Line(c) => CurveGeom::Line(c.reversed()),
            CurveGeom::Circle(c) => CurveGeom::Circle(c.reversed()),
            CurveGeom::Ellipse(c) => CurveGeom::Ellipse(c.reversed()),
            CurveGeom::Nurbs(c) => CurveGeom::Nurbs(c.reversed()),
        }
    }
    pub fn transformed(&self, t: &Transform) -> CurveGeom {
        match self {
            CurveGeom::Line(c) => CurveGeom::Line(c.transformed(t)),
            CurveGeom::Circle(c) => CurveGeom::Circle(c.transformed(t)),
            CurveGeom::Ellipse(c) => CurveGeom::Ellipse(c.transformed(t)),
            CurveGeom::Nurbs(c) => CurveGeom::Nurbs(c.transformed(t)),
        }
    }
    /// The parameter pieces to integrate or sample over: the range cut at the NURBS knots and
    /// into turns of at most π/8 for the conics, so a fixed Gauss rule is exact to rounding on
    /// each.
    pub fn pieces(&self) -> Vec<f64> {
        let (a, b) = self.range();
        let mut cuts = match self {
            CurveGeom::Line(_) => vec![a, b],
            CurveGeom::Circle(_) | CurveGeom::Ellipse(_) => {
                let n = ((b - a) / (PI / 8.0)).ceil().max(1.0) as usize;
                (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect()
            }
            CurveGeom::Nurbs(c) => {
                // Four pieces a span on a curve of few spans; one on a curve of many short ones
                // (a traced intersection), whose spans are each nearly straight.
                let knots = c.distinct_knots();
                let per = match knots.len().saturating_sub(1) {
                    n if n >= 32 => 1,
                    n if n >= 8 => 2,
                    _ => 4,
                };
                let mut k = vec![];
                for w in knots.windows(2) {
                    for i in 0..per {
                        k.push(w[0] + (w[1] - w[0]) * i as f64 / per as f64);
                    }
                }
                k.push(b);
                k
            }
        };
        cuts.dedup();
        cuts
    }
    pub fn kind(&self) -> &'static str {
        match self {
            CurveGeom::Line(_) => "line",
            CurveGeom::Circle(_) => "circle",
            CurveGeom::Ellipse(_) => "ellipse",
            CurveGeom::Nurbs(_) => "nurbs",
        }
    }
}

/// A face's surface.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfGeom {
    Plane(Plane),
    Cylinder(Cylinder),
    Cone(Cone),
    Sphere(Sphere),
    Torus(Torus),
    Nurbs(NurbsSurface),
}

impl SurfGeom {
    pub fn surface(&self) -> &dyn Surface {
        match self {
            SurfGeom::Plane(s) => s,
            SurfGeom::Cylinder(s) => s,
            SurfGeom::Cone(s) => s,
            SurfGeom::Sphere(s) => s,
            SurfGeom::Torus(s) => s,
            SurfGeom::Nurbs(s) => s,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            SurfGeom::Plane(_) => "plane",
            SurfGeom::Cylinder(_) => "cylinder",
            SurfGeom::Cone(_) => "cone",
            SurfGeom::Sphere(_) => "sphere",
            SurfGeom::Torus(_) => "torus",
            SurfGeom::Nurbs(_) => "nurbs",
        }
    }
    /// The parameters (u, v) of a point on the surface, in closed form for the analytic surfaces
    /// (angles by atan2, in (−π, π]) and by point inversion for NURBS. Not moved into the domain:
    /// a face's loops are unwrapped from these (`mass::uv_loops`).
    pub fn uv(&self, p: Point3, tol: &Tolerance) -> (f64, f64) {
        match self {
            SurfGeom::Plane(s) => {
                let l = s.frame.local(p);
                (l.x, l.y)
            }
            SurfGeom::Cylinder(s) => {
                let l = s.frame.local(p);
                (l.y.atan2(l.x), l.z)
            }
            SurfGeom::Cone(s) => {
                let l = s.frame.local(p);
                let (sa, ca) = s.alpha.sin_cos();
                (l.y.atan2(l.x), (l.x.hypot(l.y) - s.r0) * sa + l.z * ca)
            }
            SurfGeom::Sphere(s) => {
                let l = s.frame.local(p);
                (l.y.atan2(l.x), l.z.atan2(l.x.hypot(l.y)))
            }
            SurfGeom::Torus(s) => {
                let l = s.frame.local(p);
                (l.y.atan2(l.x), l.z.atan2(l.x.hypot(l.y) - s.big_r))
            }
            SurfGeom::Nurbs(s) => {
                let (u, v, _) = s.closest(p, tol);
                (u, v)
            }
        }
    }
    /// The period of each parameter where the surface closes on itself across it.
    pub fn periods(&self) -> [Option<f64>; 2] {
        match self {
            SurfGeom::Plane(_) => [None, None],
            SurfGeom::Cylinder(_) | SurfGeom::Cone(_) | SurfGeom::Sphere(_) => [Some(2.0 * PI), None],
            SurfGeom::Torus(_) => [Some(2.0 * PI), Some(2.0 * PI)],
            SurfGeom::Nurbs(s) => {
                let [(ua, ub), (va, vb)] = s.domain();
                let tol = Tolerance::for_size(Bbox::of(s.pw.iter().flatten().map(|h| crate::basics::v3(h[0] / h[3], h[1] / h[3], h[2] / h[3]))).diagonal());
                let closed_u = (0..=4).all(|i| tol.same_point(s.point(ua, va + (vb - va) * i as f64 / 4.0), s.point(ub, va + (vb - va) * i as f64 / 4.0)));
                let closed_v = (0..=4).all(|i| tol.same_point(s.point(ua + (ub - ua) * i as f64 / 4.0, va), s.point(ua + (ub - ua) * i as f64 / 4.0, vb)));
                [closed_u.then_some(ub - ua), closed_v.then_some(vb - va)]
            }
        }
    }
    /// Whether the u (k = 0) or v (k = 1) parameter is an angle: integrals over it are cut into
    /// turns of at most π/8.
    pub fn angular(&self, k: usize) -> bool {
        match self {
            SurfGeom::Plane(_) | SurfGeom::Nurbs(_) => false,
            SurfGeom::Cylinder(_) | SurfGeom::Cone(_) | SurfGeom::Sphere(_) => k == 0 || matches!(self, SurfGeom::Sphere(_)),
            SurfGeom::Torus(_) => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vertex {
    pub p: Point3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HalfEdge {
    /// The vertex it starts at.
    pub origin: VId,
    /// Its edge (none for the lone half-edge of a one-vertex loop).
    pub edge: Option<EId>,
    pub next: HId,
    pub prev: HId,
    pub lp: LId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    /// `he[0]` runs along the curve, `he[1]` against it.
    pub he: [HId; 2],
    pub curve: Option<CurveGeom>,
    pub name: Name,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    /// Any of its half-edges.
    pub he: HId,
    pub face: FId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// The outer loop first, then the rings.
    pub loops: Vec<LId>,
    pub surface: Option<SurfGeom>,
    /// Outwards is along the surface's normal Sᵤ × Sᵥ.
    pub sense: bool,
    pub name: Name,
}

/// A solid: arenas of vertices, half-edges, edges, loops and faces; a removed element leaves
/// `None` behind, so the indices of the others do not change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub verts: Vec<Option<Vertex>>,
    pub hes: Vec<Option<HalfEdge>>,
    pub edges: Vec<Option<Edge>>,
    pub loops: Vec<Option<Loop>>,
    pub faces: Vec<Option<Face>>,
}

fn alive<T>(v: &[Option<T>]) -> impl Iterator<Item = (usize, &T)> {
    v.iter().enumerate().filter_map(|(i, x)| x.as_ref().map(|x| (i, x)))
}

/// The counts of the Euler–Poincaré formula V − E + F − R = 2(S − H).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub v: usize,
    pub e: usize,
    pub f: usize,
    /// Rings: loops besides each face's outer one.
    pub r: usize,
    /// Shells.
    pub s: usize,
}

impl Counts {
    pub fn chi(&self) -> i64 {
        self.v as i64 - self.e as i64 + self.f as i64 - self.r as i64
    }
    /// H = S − (V − E + F − R)/2: the genus (through holes), `None` when the left side is odd.
    pub fn genus(&self) -> Option<i64> {
        let c = self.chi();
        (c % 2 == 0).then(|| self.s as i64 - c / 2)
    }
}

impl Solid {
    pub fn v(&self, i: VId) -> &Vertex {
        self.verts[i].as_ref().expect("a live vertex")
    }
    pub fn h(&self, i: HId) -> &HalfEdge {
        self.hes[i].as_ref().expect("a live half-edge")
    }
    pub(crate) fn hm(&mut self, i: HId) -> &mut HalfEdge {
        self.hes[i].as_mut().expect("a live half-edge")
    }
    pub fn e(&self, i: EId) -> &Edge {
        self.edges[i].as_ref().expect("a live edge")
    }
    pub(crate) fn em(&mut self, i: EId) -> &mut Edge {
        self.edges[i].as_mut().expect("a live edge")
    }
    pub fn l(&self, i: LId) -> &Loop {
        self.loops[i].as_ref().expect("a live loop")
    }
    pub fn f(&self, i: FId) -> &Face {
        self.faces[i].as_ref().expect("a live face")
    }
    pub(crate) fn fm(&mut self, i: FId) -> &mut Face {
        self.faces[i].as_mut().expect("a live face")
    }
    pub fn vertex_ids(&self) -> impl Iterator<Item = VId> + '_ {
        alive(&self.verts).map(|x| x.0)
    }
    pub fn edge_ids(&self) -> impl Iterator<Item = EId> + '_ {
        alive(&self.edges).map(|x| x.0)
    }
    pub fn face_ids(&self) -> impl Iterator<Item = FId> + '_ {
        alive(&self.faces).map(|x| x.0)
    }
    pub fn he_ids(&self) -> impl Iterator<Item = HId> + '_ {
        alive(&self.hes).map(|x| x.0)
    }
    /// The other half-edge of h's edge.
    pub fn mate(&self, h: HId) -> HId {
        let e = self.e(self.h(h).edge.expect("a half-edge with an edge"));
        if e.he[0] == h { e.he[1] } else { e.he[0] }
    }
    /// The face of a half-edge.
    pub fn face_of(&self, h: HId) -> FId {
        self.l(self.h(h).lp).face
    }
    /// The half-edges of a loop in order, from its first.
    pub fn loop_hes(&self, l: LId) -> Vec<HId> {
        let s = self.l(l).he;
        let mut out = vec![s];
        let mut h = self.h(s).next;
        while h != s && out.len() <= self.hes.len() {
            out.push(h);
            h = self.h(h).next;
        }
        out
    }
    /// Where a half-edge ends (the start of the next one).
    pub fn end_of(&self, h: HId) -> VId {
        self.h(self.h(h).next).origin
    }
    /// Whether h runs along its edge's curve.
    pub fn along(&self, h: HId) -> bool {
        self.h(h).edge.is_some_and(|e| self.e(e).he[0] == h)
    }
    pub fn counts(&self) -> Counts {
        let f = alive(&self.faces).count();
        let r = alive(&self.faces).map(|(_, x)| x.loops.len().saturating_sub(1)).sum();
        Counts { v: alive(&self.verts).count(), e: alive(&self.edges).count(), f, r, s: self.shells().len() }
    }
    /// The shells: faces joined through shared edges (and vertices, for a face of one vertex).
    pub fn shells(&self) -> Vec<Vec<FId>> {
        let n = self.faces.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let mut by_vertex: Vec<Option<usize>> = vec![None; self.verts.len()];
        for (_, h) in alive(&self.hes) {
            let Some(lp) = self.loops.get(h.lp).and_then(|l| l.as_ref()) else { continue };
            if self.faces.get(lp.face).and_then(|f| f.as_ref()).is_none() {
                continue;
            }
            if let Some(Some(w)) = by_vertex.get(h.origin) {
                let (a, b) = (root(&mut parent, *w), root(&mut parent, lp.face));
                parent[a] = b;
            } else if h.origin < by_vertex.len() {
                by_vertex[h.origin] = Some(lp.face);
            }
        }
        let mut groups: std::collections::BTreeMap<usize, Vec<FId>> = Default::default();
        for (i, _) in alive(&self.faces) {
            let r = root(&mut parent, i);
            groups.entry(r).or_default().push(i);
        }
        groups.into_values().collect()
    }
    pub fn bbox(&self) -> Bbox {
        let mut b = Bbox::of(alive(&self.verts).map(|(_, v)| v.p));
        for (_, e) in alive(&self.edges) {
            if let Some(c) = &e.curve {
                let (a, z) = c.range();
                for i in 0..=16 {
                    b.add(c.point(a + (z - a) * i as f64 / 16.0));
                }
            }
        }
        b
    }
    /// The tolerance for this solid's size.
    pub fn tol(&self) -> Tolerance {
        Tolerance::for_size(self.bbox().diagonal())
    }
    /// The face with this name.
    pub fn face_named(&self, role: &str) -> Option<FId> {
        self.face_ids().find(|&f| self.f(f).name.role == role)
    }
    /// The names of the faces and of the edges, sorted.
    pub fn names(&self) -> (Vec<Name>, Vec<Name>) {
        let mut f: Vec<Name> = self.face_ids().map(|i| self.f(i).name.clone()).collect();
        let mut e: Vec<Name> = self.edge_ids().map(|i| self.e(i).name.clone()).collect();
        f.sort();
        e.sort();
        (f, e)
    }
    /// Names every edge after the faces either side of it ("a|b" in order, "seam:a" when both
    /// sides are the same face), with "#k" after repeats, k in the order the edges were made.
    pub fn name_edges(&mut self, feature: &str) {
        let mut seen: std::collections::HashMap<String, usize> = Default::default();
        let ids: Vec<EId> = self.edge_ids().collect();
        let mut base = vec![];
        for &e in &ids {
            let [a, b] = self.e(e).he;
            let (fa, fb) = (self.f(self.face_of(a)).name.role.clone(), self.f(self.face_of(b)).name.role.clone());
            let n = if self.face_of(a) == self.face_of(b) { format!("seam:{fa}") } else if fa <= fb { format!("{fa}|{fb}") } else { format!("{fb}|{fa}") };
            *seen.entry(n.clone()).or_default() += 1;
            base.push(n);
        }
        let mut k: std::collections::HashMap<String, usize> = Default::default();
        for (&e, n) in ids.iter().zip(base) {
            let role = if seen[&n] > 1 {
                let c = k.entry(n.clone()).or_default();
                *c += 1;
                format!("{n}#{}", *c - 1)
            } else {
                n
            };
            self.em(e).name = Name::new(feature, &role);
        }
    }
    /// Another solid's elements added to this one (as further shells).
    pub fn absorb(&mut self, o: &Solid) {
        let (dv, dh, de, dl, df) = (self.verts.len(), self.hes.len(), self.edges.len(), self.loops.len(), self.faces.len());
        self.verts.extend(o.verts.iter().cloned());
        self.hes.extend(o.hes.iter().map(|h| h.as_ref().map(|h| HalfEdge { origin: h.origin + dv, edge: h.edge.map(|e| e + de), next: h.next + dh, prev: h.prev + dh, lp: h.lp + dl })));
        self.edges.extend(o.edges.iter().map(|e| e.as_ref().map(|e| Edge { he: [e.he[0] + dh, e.he[1] + dh], ..e.clone() })));
        self.loops.extend(o.loops.iter().map(|l| l.as_ref().map(|l| Loop { he: l.he + dh, face: l.face + df })));
        self.faces.extend(o.faces.iter().map(|f| f.as_ref().map(|f| Face { loops: f.loops.iter().map(|l| l + dl).collect(), ..f.clone() })));
    }
    /// The solid moved rigidly.
    pub fn transformed(&self, t: &Transform) -> Solid {
        let mut s = self.clone();
        for v in s.verts.iter_mut().flatten() {
            v.p = t.point(v.p);
        }
        for e in s.edges.iter_mut().flatten() {
            e.curve = e.curve.as_ref().map(|c| c.transformed(t));
        }
        for f in s.faces.iter_mut().flatten() {
            f.surface = f.surface.as_ref().map(|g| match g {
                SurfGeom::Plane(x) => SurfGeom::Plane(x.transformed(t)),
                SurfGeom::Cylinder(x) => SurfGeom::Cylinder(x.transformed(t)),
                SurfGeom::Cone(x) => SurfGeom::Cone(x.transformed(t)),
                SurfGeom::Sphere(x) => SurfGeom::Sphere(x.transformed(t)),
                SurfGeom::Torus(x) => SurfGeom::Torus(x.transformed(t)),
                SurfGeom::Nurbs(x) => SurfGeom::Nurbs(x.transformed(t)),
            });
        }
        s
    }
    /// The outward unit normal of a face at the parameters (u, v).
    pub fn outward(&self, f: FId, u: f64, v: f64) -> Option<Vec3> {
        let fc = self.f(f);
        let n = fc.surface.as_ref()?.surface().normal(u, v)?;
        Some(if fc.sense { n } else { -n })
    }
}
