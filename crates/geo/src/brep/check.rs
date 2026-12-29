//! The validity of a solid: topology first (every reference to a live element, loops closed,
//! every edge with two half-edges running opposite ways, every vertex's half-edges one fan, the
//! Euler–Poincaré formula), then geometry (each vertex at its edges' ends, each edge on both
//! faces' surfaces, each face's loops anticlockwise about its outward side, the volume positive),
//! all within the solid's linear tolerance. Each fault is named with the element it is on; the
//! checker reads through `get`, so a broken structure gives faults, never a panic. The tests are
//! the conditions of Mäntylä (1988), §10.3 (the half-edge structure's integrity) and §2.2 (a
//! solid's boundary is a closed, oriented 2-manifold).

use super::{EId, FId, HId, LId, Solid, VId};
use std::fmt;

/// What is wrong with a solid, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// A reference to an element that is not there.
    Dangling { what: &'static str, id: usize },
    /// A half-edge's links (next, prev, loop) do not agree.
    BadLinks { he: HId },
    /// A loop does not come back to where it started, or is not its face's.
    LoopNotClosed { lp: LId },
    /// A loop that is a vertex alone (no edge): a closed solid has none.
    VertexLoop { lp: LId },
    /// An edge without its two half-edges in loops: the shell is open there.
    OpenEdge { edge: EId },
    /// An edge's two half-edges run the same way: the faces either side disagree on which side
    /// is out.
    SameDirection { edge: EId },
    /// A vertex whose half-edges make more than one fan: two pieces of surface meet at a point.
    NonManifoldVertex { vertex: VId },
    /// V − E + F − R is odd: no number of shells and holes fits it.
    EulerOdd { chi: i64 },
    /// A face without a surface or an edge without a curve.
    NoGeometry { what: &'static str, id: usize },
    /// An edge's curve does not start or end at its vertex.
    VertexOffCurve { edge: EId, dist: f64 },
    /// An edge's curve leaves one of its faces' surfaces.
    CurveOffSurface { edge: EId, face: FId, dist: f64 },
    /// A face's loops run clockwise about its outward side (its sense or its loops are wrong).
    FaceInsideOut { face: FId, area: f64 },
    /// The faces enclose a negative volume: the solid is inside out.
    NegativeVolume { volume: f64 },
}

impl Fault {
    /// A short name for the kind of fault.
    pub fn kind(&self) -> &'static str {
        match self {
            Fault::Dangling { .. } => "dangling reference",
            Fault::BadLinks { .. } => "broken links",
            Fault::LoopNotClosed { .. } => "loop not closed",
            Fault::VertexLoop { .. } => "vertex loop",
            Fault::OpenEdge { .. } => "open edge",
            Fault::SameDirection { .. } => "edge sides the same way",
            Fault::NonManifoldVertex { .. } => "non-manifold vertex",
            Fault::EulerOdd { .. } => "Euler characteristic odd",
            Fault::NoGeometry { .. } => "no geometry",
            Fault::VertexOffCurve { .. } => "vertex off its edge",
            Fault::CurveOffSurface { .. } => "edge off its face",
            Fault::FaceInsideOut { .. } => "face inside out",
            Fault::NegativeVolume { .. } => "solid inside out",
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Dangling { what, id } => write!(f, "a reference to {what} {id}, which is not there"),
            Fault::BadLinks { he } => write!(f, "half-edge {he}: its next, previous and loop do not agree"),
            Fault::LoopNotClosed { lp } => write!(f, "loop {lp} does not close on itself"),
            Fault::VertexLoop { lp } => write!(f, "loop {lp} is a vertex with no edge"),
            Fault::OpenEdge { edge } => write!(f, "edge {edge} has a face on one side only: the solid is open there"),
            Fault::SameDirection { edge } => write!(f, "edge {edge}: both faces run it the same way, so they disagree on which side is out"),
            Fault::NonManifoldVertex { vertex } => write!(f, "vertex {vertex}: two pieces of surface meet only at this point"),
            Fault::EulerOdd { chi } => write!(f, "V − E + F − R = {chi} is odd: no number of shells and holes fits it"),
            Fault::NoGeometry { what, id } => write!(f, "{what} {id} has no geometry"),
            Fault::VertexOffCurve { edge, dist } => write!(f, "edge {edge}: its curve ends {dist:.3e} m from its vertex"),
            Fault::CurveOffSurface { edge, face, dist } => write!(f, "edge {edge} leaves face {face}'s surface by {dist:.3e} m"),
            Fault::FaceInsideOut { face, area } => write!(f, "face {face} is inside out (its loops give an area of {area:.3e} m²)"),
            Fault::NegativeVolume { volume } => write!(f, "the solid is inside out (volume {volume:.3e} m³)"),
        }
    }
}

impl Solid {
    /// Everything wrong with the solid; empty when it is valid.
    pub fn check(&self) -> Vec<Fault> {
        let mut out = vec![];
        let live_h = |h: HId| self.hes.get(h).is_some_and(|x| x.is_some());
        let live_l = |l: LId| self.loops.get(l).is_some_and(|x| x.is_some());
        let live_e = |e: EId| self.edges.get(e).is_some_and(|x| x.is_some());
        let live_v = |v: VId| self.verts.get(v).is_some_and(|x| x.is_some());
        let live_f = |f: FId| self.faces.get(f).is_some_and(|x| x.is_some());
        // Links of each half-edge.
        for (i, h) in self.hes.iter().enumerate() {
            let Some(h) = h else { continue };
            for (what, id, ok) in [("half-edge", h.next, live_h(h.next)), ("half-edge", h.prev, live_h(h.prev)), ("loop", h.lp, live_l(h.lp)), ("vertex", h.origin, live_v(h.origin))] {
                if !ok {
                    out.push(Fault::Dangling { what, id });
                }
            }
            if let Some(e) = h.edge {
                if !live_e(e) {
                    out.push(Fault::Dangling { what: "edge", id: e });
                } else if !self.edges[e].as_ref().unwrap().he.contains(&i) {
                    out.push(Fault::OpenEdge { edge: e });
                }
            }
            if live_h(h.next) && live_h(h.prev) {
                let (n, p) = (self.hes[h.next].as_ref().unwrap(), self.hes[h.prev].as_ref().unwrap());
                if n.prev != i || p.next != i || n.lp != h.lp {
                    out.push(Fault::BadLinks { he: i });
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
        // Loops close and belong to their faces.
        for (l, lp) in self.loops.iter().enumerate() {
            let Some(lp) = lp else { continue };
            if !live_h(lp.he) {
                out.push(Fault::Dangling { what: "half-edge", id: lp.he });
                continue;
            }
            let mut h = lp.he;
            let mut n = 0;
            loop {
                h = self.hes[h].as_ref().unwrap().next;
                n += 1;
                if h == lp.he || n > self.hes.len() {
                    break;
                }
            }
            if h != lp.he || !live_f(lp.face) || !self.faces[lp.face].as_ref().unwrap().loops.contains(&l) {
                out.push(Fault::LoopNotClosed { lp: l });
            }
            let first = self.hes[lp.he].as_ref().unwrap();
            if first.edge.is_none() {
                out.push(Fault::VertexLoop { lp: l });
            }
        }
        for (f, fc) in self.faces.iter().enumerate() {
            let Some(fc) = fc else { continue };
            for &l in &fc.loops {
                if !live_l(l) || self.loops[l].as_ref().unwrap().face != f {
                    out.push(Fault::Dangling { what: "loop", id: l });
                }
            }
        }
        // Edges: two half-edges, opposite ways.
        for (e, ed) in self.edges.iter().enumerate() {
            let Some(ed) = ed else { continue };
            let [a, b] = ed.he;
            let ok = a != b && live_h(a) && live_h(b) && self.hes[a].as_ref().unwrap().edge == Some(e) && self.hes[b].as_ref().unwrap().edge == Some(e);
            if !ok {
                out.push(Fault::OpenEdge { edge: e });
                continue;
            }
            let end = |h: HId| self.hes[self.hes[h].as_ref().unwrap().next].as_ref().unwrap().origin;
            let (oa, ob) = (self.hes[a].as_ref().unwrap().origin, self.hes[b].as_ref().unwrap().origin);
            if oa != end(b) || ob != end(a) {
                out.push(Fault::SameDirection { edge: e });
            }
        }
        if !out.is_empty() {
            return out;
        }
        // Each vertex: its half-edges one fan (next of mate round it).
        let mut outgoing: Vec<Vec<HId>> = vec![vec![]; self.verts.len()];
        for (i, h) in self.hes.iter().enumerate() {
            if let Some(h) = h {
                if h.edge.is_some() {
                    outgoing[h.origin].push(i);
                }
            }
        }
        for (v, hs) in outgoing.iter().enumerate() {
            let Some(&s) = hs.first() else { continue };
            let mut seen = 1;
            let mut h = self.h(self.mate(s)).next;
            while h != s && seen <= hs.len() {
                seen += 1;
                h = self.h(self.mate(h)).next;
            }
            if seen != hs.len() || h != s {
                out.push(Fault::NonManifoldVertex { vertex: v });
            }
        }
        let c = self.counts();
        if c.genus().is_none() {
            out.push(Fault::EulerOdd { chi: c.chi() });
        }
        if !out.is_empty() {
            return out;
        }
        // Geometry.
        for f in self.face_ids() {
            if self.f(f).surface.is_none() {
                out.push(Fault::NoGeometry { what: "face", id: f });
            }
        }
        for e in self.edge_ids() {
            if self.e(e).curve.is_none() {
                out.push(Fault::NoGeometry { what: "edge", id: e });
            }
        }
        if !out.is_empty() {
            return out;
        }
        let tol = self.tol();
        for e in self.edge_ids() {
            let ed = self.e(e);
            let c = ed.curve.as_ref().unwrap();
            let (p0, p1) = (self.v(self.h(ed.he[0]).origin).p, self.v(self.h(ed.he[1]).origin).p);
            let d = c.start().dist(p0).max(c.end().dist(p1));
            if d > tol.linear {
                out.push(Fault::VertexOffCurve { edge: e, dist: d });
            }
            let (a, b) = c.range();
            for h in ed.he {
                let f = self.face_of(h);
                let sf = self.f(f).surface.as_ref().unwrap();
                let mut worst: f64 = 0.0;
                for k in 0..=6 {
                    let p = c.point(a + (b - a) * k as f64 / 6.0);
                    let (u, v) = sf.uv(p, &tol);
                    worst = worst.max(sf.surface().point(u, v).dist(p));
                }
                if worst > tol.linear {
                    out.push(Fault::CurveOffSurface { edge: e, face: f, dist: worst });
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
        for f in self.face_ids() {
            match self.face_area(f) {
                Some(a) if a > 0.0 => {}
                Some(a) => out.push(Fault::FaceInsideOut { face: f, area: a }),
                None => out.push(Fault::NoGeometry { what: "face", id: f }),
            }
        }
        if out.is_empty() {
            if let Some(m) = self.mass() {
                if m.volume.is_nan() || m.volume <= 0.0 {
                    out.push(Fault::NegativeVolume { volume: m.volume });
                }
            }
        }
        out
    }
}
