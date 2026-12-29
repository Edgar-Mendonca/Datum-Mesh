//! The sketcher (stage G2): 2D curves on a plane, held by constraints and dimensions that are
//! residual equations in the curves' coordinates, solved by Newton's method with a minimum-norm
//! (least-change) step; degrees of freedom from the Jacobian's rank; conflicts named; the edit
//! tools and the shape helpers; the closed regions a sketch makes; and an adapter that answers
//! the window's sketch commands.
//!
//! Sources: R. Light and D. Gossard, "Modification of geometric models through variational
//! geometry", *Computer-Aided Design* 14 (1982) 209–214 (dimensions as equations solved
//! simultaneously by Newton–Raphson; the rank of the Jacobian for under- and over-defined
//! sketches); J. C. Owen, "Algebraic solution for geometry from dimensional constraints", ACM
//! Symposium on Solid Modeling (1991); W. Bouma, I. Fudos, C. Hoffmann, J. Cai and R. Paige, "A
//! geometric constraint solver", *Computer-Aided Design* 27 (1995) 487–501; C. Hoffmann, A. Lomonosov
//! and M. Sitharam, "Decomposition plans for geometric constraint systems" (2001); J. Nocedal and
//! S. Wright, *Numerical Optimization* (2006), ch. 10–11 (Gauss–Newton and the minimum-norm step);
//! L. Piegl and W. Tiller, *The NURBS Book* (1997), §9.2 (fit-point splines).
//!
//! Lengths are in whatever unit the sketch is drawn in (the engine's own sketches: metres; the
//! adapter works in the window's millimetres); angles in radians.

pub mod adapter;
pub mod cons;
pub mod dual;
pub mod geom2;
pub mod linalg;
pub mod regions;
pub mod solve;
pub mod tools;
pub mod verify;

pub use cons::{Ent, Kind};
pub use regions::{regions, LoopPiece, Region};
pub use solve::Report;

use crate::basics::{v2, Vec2};
use crate::tol::Tolerance;

/// Whether a size is a positive number (false for NaN).
pub(crate) fn positive(x: f64) -> bool {
    x > 0.0
}

/// What a curve is, by its points (indices into `Sketch::points`) and its sizes (indices into
/// `Sketch::scalars`). An arc runs anticlockwise from `s` to `e` about `c`; its radius is |s − c|,
/// and |e − c| is held equal to it. An ellipse has its centre, the end of its major axis and its
/// minor radius. A spline passes through its points (cubic, Piegl and Tiller §9.2.1).
#[derive(Clone, Debug, PartialEq)]
pub enum Geom {
    Line { a: usize, b: usize },
    Circle { c: usize, r: usize },
    Arc { c: usize, s: usize, e: usize },
    Ellipse { c: usize, m: usize, b: usize },
    Spline { pts: Vec<usize> },
    Point { p: usize },
}

impl Geom {
    pub fn points(&self) -> Vec<usize> {
        match self {
            Geom::Line { a, b } => vec![*a, *b],
            Geom::Circle { c, .. } => vec![*c],
            Geom::Arc { c, s, e } => vec![*c, *s, *e],
            Geom::Ellipse { c, m, .. } => vec![*c, *m],
            Geom::Spline { pts } => pts.clone(),
            Geom::Point { p } => vec![*p],
        }
    }
    pub fn scalars(&self) -> Vec<usize> {
        match self {
            Geom::Circle { r, .. } => vec![*r],
            Geom::Ellipse { b, .. } => vec![*b],
            _ => vec![],
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Geom::Line { .. } => "line",
            Geom::Circle { .. } => "circle",
            Geom::Arc { .. } => "arc",
            Geom::Ellipse { .. } => "ellipse",
            Geom::Spline { .. } => "spline",
            Geom::Point { .. } => "point",
        }
    }
    pub fn is_round(&self) -> bool {
        matches!(self, Geom::Circle { .. } | Geom::Arc { .. })
    }
    pub fn is_line(&self) -> bool {
        matches!(self, Geom::Line { .. })
    }
}

#[derive(Clone, Debug)]
pub struct Curve {
    pub geom: Geom,
    pub construction: bool,
    pub alive: bool,
}

/// A constraint or dimension. A driven (reference) dimension measures and holds nothing.
#[derive(Clone, Debug)]
pub struct Con {
    pub kind: Kind,
    pub driven: bool,
    pub alive: bool,
    /// Where its value was placed, relative to its frame (the window's encoding).
    pub text: Option<[f64; 2]>,
    /// A tie the sheet does not show (patterns, offsets).
    pub hidden: bool,
}

/// A sketch: its variables (every point's x and y, every radius), its curves and constraints.
#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pub vars: Vec<f64>,
    /// Each point's first variable (x; y follows).
    pub points: Vec<usize>,
    /// Each size's variable.
    pub scalars: Vec<usize>,
    pub curves: Vec<Curve>,
    pub cons: Vec<Con>,
    /// Points held where they are, not unknowns (the sketch's origin).
    pub ground: Vec<usize>,
    /// The last solve.
    pub report: Report,
}

impl Sketch {
    pub fn new() -> Sketch {
        Sketch::default()
    }
    pub fn add_point(&mut self, p: Vec2) -> usize {
        self.points.push(self.vars.len());
        self.vars.push(p.x);
        self.vars.push(p.y);
        self.points.len() - 1
    }
    pub fn add_scalar(&mut self, v: f64) -> usize {
        self.scalars.push(self.vars.len());
        self.vars.push(v);
        self.scalars.len() - 1
    }
    pub fn pt(&self, p: usize) -> Vec2 {
        let i = self.points[p];
        v2(self.vars[i], self.vars[i + 1])
    }
    pub fn set_pt(&mut self, p: usize, q: Vec2) {
        let i = self.points[p];
        self.vars[i] = q.x;
        self.vars[i + 1] = q.y;
    }
    pub fn sc(&self, s: usize) -> f64 {
        self.vars[self.scalars[s]]
    }
    pub fn set_sc(&mut self, s: usize, v: f64) {
        let i = self.scalars[s];
        self.vars[i] = v;
    }
    fn push(&mut self, geom: Geom, construction: bool) -> usize {
        self.curves.push(Curve { geom, construction, alive: true });
        self.curves.len() - 1
    }
    pub fn line(&mut self, a: Vec2, b: Vec2) -> usize {
        let (a, b) = (self.add_point(a), self.add_point(b));
        self.push(Geom::Line { a, b }, false)
    }
    pub fn circle(&mut self, c: Vec2, r: f64) -> usize {
        let (c, r) = (self.add_point(c), self.add_scalar(r));
        self.push(Geom::Circle { c, r }, false)
    }
    /// An arc anticlockwise from `s` to `e` about `c` (`e` is put on the circle through `s`).
    pub fn arc(&mut self, c: Vec2, s: Vec2, e: Vec2) -> usize {
        let r = (s - c).norm();
        let e = c + (e - c).unit().unwrap_or(v2(1.0, 0.0)) * r;
        let (c, s, e) = (self.add_point(c), self.add_point(s), self.add_point(e));
        self.push(Geom::Arc { c, s, e }, false)
    }
    pub fn ellipse(&mut self, c: Vec2, m: Vec2, b: f64) -> usize {
        let (c, m, b) = (self.add_point(c), self.add_point(m), self.add_scalar(b));
        self.push(Geom::Ellipse { c, m, b }, false)
    }
    pub fn spline(&mut self, pts: &[Vec2]) -> usize {
        let pts = pts.iter().map(|p| self.add_point(*p)).collect();
        self.push(Geom::Spline { pts }, false)
    }
    pub fn lone_point(&mut self, p: Vec2) -> usize {
        let p = self.add_point(p);
        self.push(Geom::Point { p }, false)
    }
    pub fn constrain(&mut self, kind: Kind) -> usize {
        self.cons.push(Con { kind, driven: false, alive: true, text: None, hidden: false });
        self.cons.len() - 1
    }
    pub fn hidden(&mut self, kind: Kind) -> usize {
        let i = self.constrain(kind);
        self.cons[i].hidden = true;
        i
    }
    pub fn reference(&mut self, kind: Kind) -> usize {
        let i = self.constrain(kind);
        self.cons[i].driven = true;
        i
    }
    /// The curves that are there.
    pub fn alive(&self) -> impl Iterator<Item = (usize, &Curve)> {
        self.curves.iter().enumerate().filter(|(_, c)| c.alive)
    }
    /// The curve a point belongs to (each point belongs to one).
    pub fn owner(&self, p: usize) -> Option<usize> {
        self.alive().find(|(_, c)| c.geom.points().contains(&p)).map(|(i, _)| i)
    }
    /// A line's ends.
    pub fn ends(&self, c: usize) -> Option<(Vec2, Vec2)> {
        match self.curves[c].geom {
            Geom::Line { a, b } => Some((self.pt(a), self.pt(b))),
            Geom::Arc { s, e, .. } => Some((self.pt(s), self.pt(e))),
            _ => None,
        }
    }
    /// A circle's or arc's centre and radius.
    pub fn round(&self, c: usize) -> Option<(Vec2, f64)> {
        match self.curves[c].geom {
            Geom::Circle { c, r } => Some((self.pt(c), self.sc(r))),
            Geom::Arc { c, s, .. } => Some((self.pt(c), (self.pt(s) - self.pt(c)).norm())),
            _ => None,
        }
    }
    /// The diagonal of the box round every point (at least 1e-3 of the unit, so an empty sketch
    /// still has a scale), with the radii counted.
    pub fn size(&self) -> f64 {
        let (mut lo, mut hi) = (v2(f64::INFINITY, f64::INFINITY), v2(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for (_, c) in self.alive() {
            let r = c.geom.scalars().iter().map(|&s| self.sc(s).abs()).fold(0.0, f64::max);
            for p in c.geom.points() {
                let q = self.pt(p);
                lo = v2(lo.x.min(q.x - r), lo.y.min(q.y - r));
                hi = v2(hi.x.max(q.x + r), hi.y.max(q.y + r));
            }
        }
        let d = (hi - lo).norm();
        if d.is_finite() && d > 0.0 { d } else { 1.0 }
    }
    pub fn tolerance(&self) -> Tolerance {
        Tolerance::for_size(self.size())
    }
    /// Whether a point is used by a curve that is there.
    pub fn point_alive(&self, p: usize) -> bool {
        self.alive().any(|(_, c)| c.geom.points().contains(&p))
    }
    /// Removes a curve, and every constraint on it or on points no curve uses now.
    pub fn delete_curve(&mut self, c: usize) {
        self.curves[c].alive = false;
        self.prune();
    }
    /// Drops constraints on curves that are gone and on points no curve uses.
    pub fn prune(&mut self) {
        let dead: Vec<bool> = (0..self.cons.len())
            .map(|i| {
                let k = &self.cons[i];
                k.alive
                    && k.kind.ents().iter().any(|e| match *e {
                        Ent::C(c) => !self.curves[c].alive,
                        Ent::P(p) => !self.point_alive(p),
                    })
            })
            .collect();
        for (k, d) in self.cons.iter_mut().zip(dead) {
            if d {
                k.alive = false;
            }
        }
    }
    /// Puts a new point in place of point `old` in curve `c` (other curves keep `old`); the new
    /// point's index.
    pub fn split_point(&mut self, c: usize, old: usize, at: Vec2) -> usize {
        let np = self.add_point(at);
        let swap = |x: &mut usize| {
            if *x == old {
                *x = np;
            }
        };
        match &mut self.curves[c].geom {
            Geom::Line { a, b } => {
                swap(a);
                swap(b);
            }
            Geom::Arc { c, s, e } => {
                swap(c);
                swap(s);
                swap(e);
            }
            Geom::Circle { c, .. } | Geom::Ellipse { c, .. } => swap(c),
            Geom::Spline { pts } => pts.iter_mut().for_each(swap),
            Geom::Point { p } => swap(p),
        }
        np
    }
}

#[cfg(test)]
mod tests;
