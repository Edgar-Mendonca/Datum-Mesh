//! Booleans (stage G5 of docs/PLAN-GEOMETRY.md): union, subtraction and intersection of two
//! solids, a solid split by a plane, a face split by a plane. The method is the boundary
//! evaluation of M. Mäntylä, *An Introduction to Solid Modeling* (1988), ch. 14, and of
//! C. M. Hoffmann, *Geometric and Solid Modeling* (1989), ch. 4–5, done face by face:
//!
//! 1. **Where they meet.** Every vertex of both solids goes into one pool of points, merged
//!    within the snapping distance; each edge of one solid is cut where it pierces a face of the
//!    other (the roots of that face's implicit distance along the edge, kept if inside or on the
//!    face); the surfaces of every pair of faces are intersected (`ssi`), and each curve kept
//!    where it lies on both faces, between the points of the pool on it. Edges and curves are
//!    registered once (by their ends and middle), so a piece shared by both solids, or lying
//!    along an edge, is one edge.
//! 2. **Splitting faces.** Each face's boundary (its edges, cut) and the curves inside it form
//!    a graph on its surface; the face's pieces are its cycles, traced with the face on the left
//!    (at each vertex the next edge is the first clockwise from the one arrived by, the
//!    directions taken in the tangent plane about the outward normal), holes put in the
//!    smallest piece round them by their areas in the face's parameter plane.
//! 3. **Classifying.** A point well inside each piece is tested against the other solid: on
//!    one of its faces (then the same or the opposite way out, by the normals), else inside or
//!    outside by the parity of a ray's crossings (a ray that grazes or meets an edge is
//!    replaced by another).
//! 4. **Choosing and joining.** The regularised set operations keep A's pieces outside B and
//!    B's outside A (union), inside (intersection), or A's outside B and B's inside A turned
//!    round (subtraction); pieces on a face of the other solid are kept once, from A, when both
//!    face the same way (union, intersection) or the opposite ways (subtraction). The pieces are
//!    joined into a half-edge solid along their shared edges, faces on one plane either side of
//!    an edge are merged (kef, kemr) and a vertex between two pieces of one line or circle is
//!    taken away (kev), and the result is checked (`Solid::check`): a result that fails is
//!    refused with the reason, never returned.
//!
//! Lasting names: each piece keeps its face's name; when a face leaves more than one piece,
//! they are `role.0`, `role.1`, … in the order of their middles (x, then y, then z). New faces
//! come from the other solid with its names. Edges not cut keep their names; the others are
//! named by the faces either side, as the feature `feature`.

mod geom;
mod ssi;
#[cfg(test)]
mod tests;
pub mod verify;

use crate::basics::{Bbox, Frame, Point3, Vec3};
use crate::brep::{CurveGeom, EId, FId, HId, Name, Solid, SurfGeom};
use crate::curve::{Circle, Line};
use crate::tol::Tolerance;
use geom::{curve_on_surface, implicit, inside_polys, interior_point, on_surface, param_of, piece_uv, poly_area, roots, same_surface, sub_curve, Chart, Loc};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;

/// A Boolean operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Union,
    Subtract,
    Intersect,
}

/// Where a piece of one solid's face lies against the other solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    In,
    Out,
    /// On a face of the other solid, both facing the same way.
    OnSame,
    OnOpp,
}

/// Points merged within the snapping distance.
struct Pool {
    pts: Vec<Point3>,
    snap: f64,
}

impl Pool {
    fn find(&self, p: Point3) -> Option<usize> {
        self.pts.iter().enumerate().filter(|x| x.1.dist(p) <= self.snap).min_by(|x, y| x.1.dist(p).total_cmp(&y.1.dist(p))).map(|x| x.0)
    }
    fn id(&mut self, p: Point3) -> usize {
        self.find(p).unwrap_or_else(|| {
            self.pts.push(p);
            self.pts.len() - 1
        })
    }
}

/// An edge of the result-to-be: its ends in the pool, its curve from the first to the second.
#[derive(Clone, Debug)]
struct GEdge {
    v: [usize; 2],
    curve: CurveGeom,
    name: Option<Name>,
}

fn mid(c: &CurveGeom) -> (Point3, Vec3) {
    let (a, b) = c.range();
    c.d1(0.5 * (a + b))
}

#[derive(Default)]
struct Reg {
    edges: Vec<GEdge>,
    by_ends: HashMap<(usize, usize), Vec<usize>>,
}

impl Reg {
    /// The edge from v0 to v1 along c: an existing one if it has these ends and the same middle
    /// (with whether c runs its way), else a new one.
    fn add(&mut self, v0: usize, v1: usize, c: CurveGeom, name: Option<Name>, snap: f64) -> (usize, bool) {
        let key = (v0.min(v1), v0.max(v1));
        let (m, t) = mid(&c);
        if let Some(list) = self.by_ends.get(&key) {
            for &i in list {
                let (m2, t2) = mid(&self.edges[i].curve);
                if m2.dist(m) <= 16.0 * snap {
                    let fwd = if v0 != v1 { self.edges[i].v[0] == v0 } else { t.dot(t2) > 0.0 };
                    return (i, fwd);
                }
            }
        }
        self.edges.push(GEdge { v: [v0, v1], curve: c, name });
        let i = self.edges.len() - 1;
        self.by_ends.entry(key).or_default().push(i);
        (i, true)
    }
}

/// A use of an edge in a face's boundary, the way it runs there; boundary uses keep the
/// original half-edge and its curve's parameters (start, end) for the face's chart.
#[derive(Clone, Copy, Debug)]
struct Dart {
    e: usize,
    fwd: bool,
    src: Option<(HId, f64, f64)>,
}

/// One of the two solids being combined.
struct Side<'a> {
    s: &'a Solid,
    charts: BTreeMap<FId, Chart>,
    /// Each edge's pieces in its curve's order: (edge of the result, runs its way, t0, t1).
    pieces: HashMap<EId, Vec<(usize, bool, f64, f64)>>,
    /// The result's edges lying in each face (other than its own boundary).
    sections: BTreeMap<FId, Vec<usize>>,
}

/// A piece of a face, ready to be classified.
struct Region {
    side: usize,
    face: FId,
    loops: Vec<Vec<Dart>>,
    point: Point3,
    normal: Vec3,
    middle: Point3,
    /// The faces (of either solid, by their names as shown) across this piece's edges.
    beside: Vec<String>,
}

/// A face of the result.
struct OutFace {
    surf: SurfGeom,
    sense: bool,
    name: Name,
    loops: Vec<Vec<(usize, bool)>>,
    from_a: bool,
    /// The face it is a piece of (side, face), the faces beside it and its middle (for names).
    key: (usize, FId),
    beside: Vec<String>,
    middle: Point3,
}

struct Work<'a> {
    tol: Tolerance,
    snap: f64,
    fit: f64,
    pool: Pool,
    reg: Reg,
    sides: Vec<Side<'a>>,
}

fn vmax(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x.max(b.x), y: a.y.max(b.y), z: a.z.max(b.z) }
}
fn vmin(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x.min(b.x), y: a.y.min(b.y), z: a.z.min(b.z) }
}

/// The plane of a circle or an ellipse: a point and its normal.
fn plane_of(c: &CurveGeom) -> Option<(Point3, Vec3)> {
    match c {
        CurveGeom::Circle(x) => Some((x.frame.o, x.frame.z)),
        CurveGeom::Ellipse(x) => Some((x.frame.o, x.frame.z)),
        _ => None,
    }
}

fn edge_bbox(c: &CurveGeom) -> Bbox {
    let (a, b) = c.range();
    let bb = Bbox::of((0..=24).map(|k| c.point(a + (b - a) * k as f64 / 24.0)));
    bb.expanded(0.01 * bb.diagonal())
}

fn is_closed_curve(c: &CurveGeom, snap: f64) -> bool {
    match c {
        CurveGeom::Circle(x) => (x.t1 - x.t0 - 2.0 * PI).abs() < 1e-9,
        CurveGeom::Ellipse(x) => (x.t1 - x.t0 - 2.0 * PI).abs() < 1e-9,
        CurveGeom::Line(_) => false,
        CurveGeom::Nurbs(_) => c.start().dist(c.end()) <= snap,
    }
}

impl<'a> Work<'a> {
    fn new(a: &'a Solid, b: &'a Solid) -> Result<Work<'a>, String> {
        for (k, s) in [a, b].iter().enumerate() {
            if let Some(f) = s.faces.iter().flatten().find(|f| matches!(f.surface, Some(SurfGeom::Nurbs(_)))) {
                return Err(format!("the {} solid has a face on a free-form (NURBS) surface ({}): Booleans with those are not built yet", if k == 0 { "first" } else { "second" }, f.name));
            }
            let faults = s.check();
            if let Some(f) = faults.first() {
                return Err(format!("the {} solid is not valid ({f})", if k == 0 { "first" } else { "second" }));
            }
        }
        let (ba, bb) = (a.bbox(), b.bbox());
        let tol = Tolerance::for_size(ba.union(&bb).diagonal());
        let snap = 64.0 * tol.linear;
        let fit = 0.25 * Tolerance::for_size(ba.diagonal().min(bb.diagonal())).linear;
        let mut sides = vec![];
        for s in [a, b] {
            let mut charts = BTreeMap::new();
            for f in s.face_ids() {
                charts.insert(f, Chart::new(s, f, &s.tol()).ok_or("a face has no geometry")?);
            }
            sides.push(Side { s, charts, pieces: HashMap::new(), sections: BTreeMap::new() });
        }
        Ok(Work { tol, snap, fit, pool: Pool { pts: vec![], snap }, reg: Reg::default(), sides })
    }

    fn locate(&self, side: usize, f: FId, p: Point3) -> Loc {
        let sd = &self.sides[side];
        sd.charts[&f].locate(sd.s, p, self.snap, &self.tol)
    }

    /// Steps 1: the pool, the edges cut, the curves where faces meet.
    fn meet(&mut self) -> Result<(), String> {
        let snap = self.snap;
        for k in 0..2 {
            let s = self.sides[k].s;
            for v in s.vertex_ids() {
                self.pool.id(s.v(v).p);
            }
        }
        // Edges cut by the other solid's faces.
        let mut cuts: Vec<HashMap<EId, Vec<(f64, usize)>>> = vec![HashMap::new(), HashMap::new()];
        for k in 0..2 {
            let (s, o) = (self.sides[k].s, 1 - k);
            for e in s.edge_ids() {
                let c = s.e(e).curve.clone().ok_or("an edge has no curve")?;
                let bb = edge_bbox(&c);
                let (ta, tb) = c.range();
                let n = if matches!(c, CurveGeom::Nurbs(_)) { c.pieces().len() } else { (c.pieces().len() * 6).max(48) };
                let faces: Vec<FId> = self.sides[o].charts.keys().copied().collect();
                for g in faces {
                    let ch = &self.sides[o].charts[&g];
                    if !ch.bbox.overlaps(&bb, snap * 4.0) || curve_on_surface(&c, &ch.surf, snap) {
                        continue;
                    }
                    let surf = ch.surf.clone();
                    let f = |t: f64| implicit(&surf, c.point(t)).map_or(1.0, |x| x.0);
                    for t in roots(&f, ta, tb, n, snap) {
                        let q = c.point(t);
                        if self.locate(o, g, q) != Loc::Outside {
                            let id = self.pool.id(q);
                            cuts[k].entry(e).or_default().push((t, id));
                        }
                    }
                }
            }
        }
        // The edges' pieces.
        for (k, cut) in cuts.iter().enumerate() {
            let s = self.sides[k].s;
            for e in s.edge_ids() {
                let ed = s.e(e);
                let c = ed.curve.clone().unwrap();
                let (ta, tb) = c.range();
                let (v0, v1) = (self.pool.id(s.v(s.h(ed.he[0]).origin).p), self.pool.id(s.v(s.h(ed.he[1]).origin).p));
                let mut pts = vec![(ta, v0)];
                let mut inner: Vec<(f64, usize)> = cut.get(&e).cloned().unwrap_or_default().into_iter().filter(|&(_, id)| id != v0 && id != v1).collect();
                inner.sort_by(|x, y| x.0.total_cmp(&y.0));
                inner.dedup_by(|x, y| x.1 == y.1);
                pts.extend(inner);
                pts.push((tb, v1));
                let mut list = vec![];
                let whole = pts.len() == 2;
                for w in pts.windows(2) {
                    let ((t0, a), (t1, b)) = (w[0], w[1]);
                    if t1 <= t0 {
                        continue;
                    }
                    let piece = sub_curve(&c, t0, t1).ok_or("an edge could not be cut")?;
                    let name = whole.then(|| ed.name.clone());
                    let (id, fwd) = self.reg.add(a, b, piece, name, snap);
                    list.push((id, fwd, t0, t1));
                }
                self.sides[k].pieces.insert(e, list);
            }
        }
        // Curves where the faces meet.
        let fa_ids: Vec<FId> = self.sides[0].charts.keys().copied().collect();
        let fb_ids: Vec<FId> = self.sides[1].charts.keys().copied().collect();
        for &fa in &fa_ids {
            for &fb in &fb_ids {
                let (ca, cb) = (&self.sides[0].charts[&fa], &self.sides[1].charts[&fb]);
                if !ca.bbox.overlaps(&cb.bbox, snap * 4.0) {
                    continue;
                }
                let (sa, sb) = (ca.surf.clone(), cb.surf.clone());
                if same_surface(&sa, &sb, &self.tol, snap) {
                    continue;
                }
                let region = Bbox { min: vmax(ca.bbox.min, cb.bbox.min), max: vmin(ca.bbox.max, cb.bbox.max) }.expanded(snap * 8.0);
                let on_both: Vec<Point3> = self.pool.pts.iter().copied().filter(|&p| region.contains(p, snap) && on_surface(&sa, p, snap) && on_surface(&sb, p, snap)).collect();
                let mut seeds = on_both.clone();
                if ssi::needs_marching(&sa, &sb, &self.tol, snap) {
                    let polys = &ca.polys;
                    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                    for q in polys.iter().flatten() {
                        u0 = u0.min(q[0]);
                        u1 = u1.max(q[0]);
                        v0 = v0.min(q[1]);
                        v1 = v1.max(q[1]);
                    }
                    seeds.extend(ssi::grid_seeds(&sa, &sb, [(u0, u1), (v0, v1)], region.diagonal()));
                    let cb_polys = &cb.polys;
                    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                    for q in cb_polys.iter().flatten() {
                        x0 = x0.min(q[0]);
                        x1 = x1.max(q[0]);
                        y0 = y0.min(q[1]);
                        y1 = y1.max(q[1]);
                    }
                    seeds.extend(ssi::grid_seeds(&sb, &sa, [(x0, x1), (y0, y1)], region.diagonal()));
                }
                let ask = ssi::Ask { region, tol: self.tol, snap, fit: self.fit, seeds: &seeds };
                let curves = match ssi::intersect(&sa, &sb, &ask)? {
                    ssi::Ssi::Coincident => continue,
                    ssi::Ssi::Curves(c) => c,
                };
                // Where two of the curves cross (the double points of the intersection, such
                // as the Steinmetz solid's two ellipses): points of both.
                let mut on_both = on_both;
                for i in 0..curves.len() {
                    for j in 0..curves.len() {
                        if i == j {
                            continue;
                        }
                        let Some((o, z)) = plane_of(&curves[j]) else { continue };
                        let ci = &curves[i];
                        let (ta, tb) = ci.range();
                        let f = |t: f64| (ci.point(t) - o).dot(z);
                        for t in roots(&f, ta, tb, 96, snap) {
                            let q = ci.point(t);
                            let tj = param_of(&curves[j], q, &self.tol);
                            if curves[j].point(tj).dist(q) <= snap {
                                self.pool.id(q);
                                on_both.push(q);
                            }
                        }
                    }
                }
                for c in curves {
                    self.keep_on_both(fa, fb, &c, &on_both)?;
                }
            }
        }
        // Edges of one solid lying in a face of the other.
        for k in 0..2 {
            let o = 1 - k;
            let ids: Vec<usize> = self.sides[k].pieces.values().flatten().map(|x| x.0).collect();
            for id in ids {
                let c = self.reg.edges[id].curve.clone();
                let bb = edge_bbox(&c);
                let (m, _) = mid(&c);
                let faces: Vec<FId> = self.sides[o].charts.keys().copied().collect();
                for g in faces {
                    let ch = &self.sides[o].charts[&g];
                    if ch.bbox.overlaps(&bb, snap * 4.0) && curve_on_surface(&c, &ch.surf, snap) && self.locate(o, g, m) != Loc::Outside {
                        self.sides[o].sections.entry(g).or_default().push(id);
                    }
                }
            }
        }
        Ok(())
    }

    /// The pieces of curve c (on both faces' surfaces) that lie on both faces, between the
    /// pool's points on it, registered as edges in both faces.
    fn keep_on_both(&mut self, fa: FId, fb: FId, c: &CurveGeom, on_both: &[Point3]) -> Result<(), String> {
        let snap = self.snap;
        let tol = self.tol;
        let mut at: Vec<(f64, usize)> = vec![];
        for &p in on_both {
            let t = param_of(c, p, &tol);
            if c.point(t).dist(p) <= snap {
                at.push((t, self.pool.id(p)));
            }
        }
        at.sort_by(|x, y| x.0.total_cmp(&y.0));
        at.dedup_by(|x, y| x.1 == y.1);
        let closed = is_closed_curve(c, snap);
        let (ta, tb) = c.range();
        let mut spans: Vec<(f64, usize, f64, usize)> = vec![];
        if closed {
            match c {
                CurveGeom::Nurbs(_) => {
                    let s = self.pool.id(c.start());
                    if at.first().is_none_or(|x| x.1 != s) {
                        at.insert(0, (ta, s));
                    }
                    if at.last().is_none_or(|x| x.1 != s) || at.len() == 1 {
                        at.push((tb, s));
                    }
                    for w in at.windows(2) {
                        spans.push((w[0].0, w[0].1, w[1].0, w[1].1));
                    }
                }
                _ => {
                    if at.is_empty() {
                        let p = c.start();
                        if self.locate(0, fa, p) != Loc::Outside && self.locate(1, fb, p) != Loc::Outside {
                            let v = self.pool.id(p);
                            at.push((ta, v));
                        } else {
                            return Ok(());
                        }
                    }
                    for i in 0..at.len() {
                        let (t0, a) = at[i];
                        let (t1, b) = if i + 1 < at.len() { at[i + 1] } else { (at[0].0 + (tb - ta), at[0].1) };
                        spans.push((t0, a, t1, b));
                    }
                }
            }
        } else {
            for w in at.windows(2) {
                spans.push((w[0].0, w[0].1, w[1].0, w[1].1));
            }
        }
        for (t0, a, t1, b) in spans {
            if t1 <= t0 {
                continue;
            }
            let m = c.point(0.5 * (t0 + t1));
            if a == b && m.dist(self.pool.pts[a]) <= 16.0 * snap {
                continue;
            }
            if self.locate(0, fa, m) == Loc::Outside || self.locate(1, fb, m) == Loc::Outside {
                continue;
            }
            let piece = sub_curve(c, t0, t1).ok_or("a curve where the faces meet could not be cut")?;
            // A curve of the pool's points may not quite reach them: its ends are the points.
            let piece = snap_ends(piece, self.pool.pts[a], self.pool.pts[b]);
            let (id, _) = self.reg.add(a, b, piece, None, snap);
            self.sides[0].sections.entry(fa).or_default().push(id);
            self.sides[1].sections.entry(fb).or_default().push(id);
        }
        Ok(())
    }

    /// Step 2: the pieces of each face of a side.
    fn regions(&self, k: usize) -> Result<Vec<Region>, String> {
        let sd = &self.sides[k];
        let s = sd.s;
        let mut out = vec![];
        for (&f, ch) in &sd.charts {
            let mut darts: Vec<Dart> = vec![];
            let mut bset: HashSet<usize> = HashSet::new();
            for &l in &s.f(f).loops {
                for h in s.loop_hes(l) {
                    let e = s.h(h).edge.ok_or("a loop without edges")?;
                    let ps = &sd.pieces[&e];
                    let along = s.along(h);
                    let mut list: Vec<Dart> = ps.iter().map(|&(id, fwd, t0, t1)| Dart { e: id, fwd: if along { fwd } else { !fwd }, src: Some((h, if along { t0 } else { t1 }, if along { t1 } else { t0 })) }).collect();
                    if !along {
                        list.reverse();
                    }
                    for d in &list {
                        bset.insert(d.e);
                    }
                    darts.extend(list);
                }
            }
            let mut secs: Vec<usize> = sd.sections.get(&f).cloned().unwrap_or_default().into_iter().filter(|e| !bset.contains(e)).collect();
            secs.sort();
            secs.dedup();
            for e in secs {
                darts.push(Dart { e, fwd: true, src: None });
                darts.push(Dart { e, fwd: false, src: None });
            }
            out.extend(self.trace(k, f, ch, &darts)?);
        }
        Ok(out)
    }

    fn ends(&self, d: &Dart) -> (usize, usize) {
        let v = self.reg.edges[d.e].v;
        if d.fwd { (v[0], v[1]) } else { (v[1], v[0]) }
    }

    /// The tangent of a dart where it starts, and a point a little way along it.
    fn leaving(&self, d: &Dart) -> (Vec3, Point3) {
        let c = &self.reg.edges[d.e].curve;
        let (a, b) = c.range();
        if d.fwd {
            (c.d1(a).1, c.point(a + 0.02 * (b - a)))
        } else {
            (-c.d1(b).1, c.point(b - 0.02 * (b - a)))
        }
    }

    /// The tangent of a dart's way back from where it ends, and a point a little way back.
    fn arriving(&self, d: &Dart) -> (Vec3, Point3) {
        let c = &self.reg.edges[d.e].curve;
        let (a, b) = c.range();
        if d.fwd {
            (-c.d1(b).1, c.point(b - 0.02 * (b - a)))
        } else {
            (c.d1(a).1, c.point(a + 0.02 * (b - a)))
        }
    }

    fn trace(&self, k: usize, f: FId, ch: &Chart, darts: &[Dart]) -> Result<Vec<Region>, String> {
        let mut out_of: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, d) in darts.iter().enumerate() {
            out_of.entry(self.ends(d).0).or_default().push(i);
        }
        // Angles about the outward normal at each vertex.
        let basis = |v: usize| -> Result<(Vec3, Vec3, Point3), String> {
            let p = self.pool.pts[v];
            let n = ch.normal(p).ok_or("a face has no normal at a vertex")?;
            let e1 = n.any_perpendicular().unit().ok_or("no tangent plane")?;
            Ok((e1, n.cross(e1), p))
        };
        let ang = |b: &(Vec3, Vec3, Point3), t: Vec3| t.dot(b.1).atan2(t.dot(b.0));
        let mut used = vec![false; darts.len()];
        let mut cycles: Vec<Vec<usize>> = vec![];
        for start in 0..darts.len() {
            if used[start] {
                continue;
            }
            let mut cyc = vec![];
            let mut d = start;
            loop {
                if used[d] {
                    if d == start {
                        break;
                    }
                    return Err("the pieces of a face did not close into loops (the solids touch tangentially, or along an edge, there)".into());
                }
                used[d] = true;
                cyc.push(d);
                let (_, w) = self.ends(&darts[d]);
                let cands = out_of.get(&w).ok_or("an edge in a face ends where nothing goes on")?;
                let next = if cands.len() == 1 {
                    cands[0]
                } else {
                    let b = basis(w)?;
                    let (tr, pr) = self.arriving(&darts[d]);
                    let (r1, r2) = (ang(&b, tr), ang(&b, pr - b.2));
                    let mut best: Option<(f64, f64, usize)> = None;
                    let mut tie = false;
                    for &c in cands {
                        let dc = &darts[c];
                        let reverse = dc.e == darts[d].e && dc.fwd != darts[d].fwd && self.ends(dc) == (w, self.ends(&darts[d]).0);
                        let (tc, pc) = self.leaving(dc);
                        let (mut d1, d2) = ((r1 - ang(&b, tc)).rem_euclid(2.0 * PI), (r2 - ang(&b, pc - b.2)).rem_euclid(2.0 * PI));
                        if reverse {
                            d1 = 2.0 * PI + 1.0;
                        }
                        match best {
                            None => best = Some((d1, d2, c)),
                            Some((b1, b2, _)) => {
                                if (d1 - b1).abs() <= 1e-7 {
                                    if (d2 - b2).abs() <= 1e-9 {
                                        tie = true;
                                    } else if d2 < b2 {
                                        best = Some((d1, d2, c));
                                        tie = false;
                                    }
                                } else if d1 < b1 {
                                    best = Some((d1, d2, c));
                                    tie = false;
                                }
                            }
                        }
                    }
                    if tie {
                        return Err("two edges leave a vertex the same way (the solids touch tangentially there)".into());
                    }
                    best.unwrap().2
                };
                d = next;
            }
            cycles.push(cyc);
        }
        // Each cycle in the face's parameter plane.
        let tol = self.sides[k].s.tol();
        let polys: Vec<Vec<[f64; 2]>> = cycles.iter().map(|c| self.cycle_uv(ch, c.iter().map(|&i| &darts[i]), &tol)).collect();
        let sign = if ch.sense { 1.0 } else { -1.0 };
        let areas: Vec<f64> = polys.iter().map(|p| sign * poly_area(p)).collect();
        let scale = ch.polys.iter().map(|p| poly_area(p).abs()).fold(0.0, f64::max).max(1e-300);
        let verts = |c: &Vec<usize>| -> HashSet<usize> { c.iter().map(|&i| self.ends(&darts[i]).0).collect() };
        let mut outers: Vec<usize> = vec![];
        let mut holes: Vec<usize> = vec![];
        for (i, a) in areas.iter().enumerate() {
            if a.abs() <= 1e-10 * scale {
                if cycles[i].iter().all(|&d| darts[d].src.is_none()) {
                    continue;
                }
                return Err("a piece of a face has no area".into());
            }
            if *a > 0.0 { outers.push(i) } else { holes.push(i) }
        }
        let mut owned: Vec<Vec<usize>> = vec![vec![]; outers.len()];
        for &h in &holes {
            let vh = verts(&cycles[h]);
            let q = polys[h][0];
            let q2 = polys[h][polys[h].len() / 2];
            let best = outers.iter().enumerate().filter(|(_, &o)| verts(&cycles[o]).is_disjoint(&vh) && inside_polys(std::slice::from_ref(&polys[o]), q) && inside_polys(std::slice::from_ref(&polys[o]), q2)).min_by(|x, y| areas[*x.1].total_cmp(&areas[*y.1]));
            match best {
                Some((j, _)) => owned[j].push(h),
                None => return Err("a hole in a face lies in none of its pieces".into()),
            }
        }
        let mut out = vec![];
        for (j, &o) in outers.iter().enumerate() {
            let mut ps = vec![polys[o].clone()];
            ps.extend(owned[j].iter().map(|&h| polys[h].clone()));
            let uv = interior_point(&ps).ok_or("no point inside a piece of a face")?;
            let point = ch.uvf.derivs(uv[0], uv[1]).p;
            let normal = ch.normal(point).ok_or("a face has no normal")?;
            let mut loops = vec![cycles[o].iter().map(|&i| darts[i]).collect::<Vec<_>>()];
            for &h in &owned[j] {
                loops.push(cycles[h].iter().map(|&i| darts[i]).collect());
            }
            let pts: Vec<Point3> = loops[0].iter().map(|d| self.pool.pts[self.ends(d).0]).collect();
            let middle = pts.iter().fold(Vec3::ZERO, |a, &p| a + p) / pts.len().max(1) as f64;
            let mut beside: Vec<String> = vec![];
            for d in loops.iter().flatten() {
                match d.src {
                    Some((h, _, _)) => {
                        let s = self.sides[k].s;
                        let g = s.face_of(s.mate(h));
                        if g != f {
                            beside.push(shown(&s.f(g).name));
                        }
                    }
                    None => {
                        for (kk, sd) in self.sides.iter().enumerate() {
                            for (g, list) in &sd.sections {
                                if (kk, *g) != (k, f) && list.contains(&d.e) {
                                    beside.push(shown(&sd.s.f(*g).name));
                                }
                            }
                        }
                    }
                }
            }
            beside.sort();
            beside.dedup();
            out.push(Region { side: k, face: f, loops, point, normal, middle: (middle + point) * 0.5, beside });
        }
        Ok(out)
    }

    /// A cycle's points in the face's chart: boundary pieces where the face's own loops put
    /// them, curves inside the face unwrapped from a middle placed inside the face.
    fn cycle_uv<'d>(&self, ch: &Chart, ds: impl Iterator<Item = &'d Dart>, tol: &Tolerance) -> Vec<[f64; 2]> {
        let mut out = vec![];
        for d in ds {
            match d.src {
                Some((h, t0, t1)) => {
                    if let Some(pc) = ch.uvf.loops.iter().flat_map(|l| l.1.iter()).find(|p| p.h == h) {
                        out.extend(piece_uv(&ch.uvf, pc, t0, t1, 4, tol));
                    }
                }
                None => {
                    let c = &self.reg.edges[d.e].curve;
                    let (a, b) = c.range();
                    let n = if matches!(c, CurveGeom::Nurbs(_)) { c.pieces().len() } else { (c.pieces().len() * 4).max(8) };
                    let ts: Vec<f64> = (0..n).map(|i| if d.fwd { a + (b - a) * i as f64 / n as f64 } else { b - (b - a) * i as f64 / n as f64 }).collect();
                    let raw: Vec<[f64; 2]> = ts.iter().map(|&t| {
                        let (u, v) = ch.surf.uv(c.point(t), tol);
                        [u, v]
                    }).collect();
                    let mut un = raw.clone();
                    for i in 1..un.len() {
                        for kk in 0..2 {
                            if let Some(p) = ch.uvf.periods[kk] {
                                un[i][kk] = raw[i][kk] - ((raw[i][kk] - un[i - 1][kk]) / p).round() * p;
                            }
                        }
                    }
                    // Placed so its middle is inside the face.
                    let m = un[n / 2];
                    let shifts = |p: Option<f64>| -> Vec<f64> { p.map_or(vec![0.0], |p| vec![0.0, p, -p, 2.0 * p, -2.0 * p]) };
                    let mut shift = [0.0, 0.0];
                    'find: for du in shifts(ch.uvf.periods[0]) {
                        for dv in shifts(ch.uvf.periods[1]) {
                            if inside_polys(&ch.polys, [m[0] + du, m[1] + dv]) {
                                shift = [du, dv];
                                break 'find;
                            }
                        }
                    }
                    out.extend(un.iter().map(|q| [q[0] + shift[0], q[1] + shift[1]]));
                }
            }
        }
        out
    }

    /// Step 3: a piece's point against the other solid.
    fn classify(&self, r: &Region) -> Result<Class, String> {
        let o = 1 - r.side;
        let od = &self.sides[o];
        let p = r.point;
        for (&g, ch) in &od.charts {
            if on_surface(&ch.surf, p, self.snap) && self.locate(o, g, p) != Loc::Outside {
                let n = ch.normal(p).ok_or("a face has no normal")?;
                return Ok(if n.dot(r.normal) > 0.0 { Class::OnSame } else { Class::OnOpp });
            }
        }
        let bb = od.s.bbox();
        let reach = bb.centre().dist(p) + bb.diagonal() + 1.0e-9;
        const DIRS: [[f64; 3]; 8] = [[0.5773, 0.6231, 0.5277], [-0.3112, 0.8417, 0.4410], [0.7072, -0.1234, 0.6963], [-0.6029, -0.5310, 0.5956], [0.1931, 0.2918, -0.9367], [0.9123, 0.3301, -0.2425], [-0.2217, -0.9611, -0.1648], [0.4127, -0.6693, -0.6178]];
        'dirs: for dd in DIRS {
            let d = Vec3 { x: dd[0], y: dd[1], z: dd[2] }.unit().unwrap();
            let mut hits = 0;
            for (&g, ch) in &od.charts {
                if !ray_box(p, d, &ch.bbox.expanded(self.snap * 4.0)) {
                    continue;
                }
                let Some(ts) = ray_roots(&ch.surf, p, d, reach, self.snap, &self.tol) else { continue 'dirs };
                for t in ts {
                    if t <= self.snap {
                        continue;
                    }
                    let q = p + d * t;
                    match self.locate(o, g, q) {
                        Loc::Outside => {}
                        Loc::On => continue 'dirs,
                        Loc::Inside => {
                            let (_, gr) = implicit(&ch.surf, q).unwrap();
                            if gr.dot(d).abs() < 1e-3 {
                                continue 'dirs;
                            }
                            hits += 1;
                        }
                    }
                }
            }
            return Ok(if hits % 2 == 1 { Class::In } else { Class::Out });
        }
        Err("could not tell whether a piece of a face is inside the other solid (every ray grazed an edge)".into())
    }
}

/// Whether the ray from p along d meets the box.
fn ray_box(p: Point3, d: Vec3, b: &Bbox) -> bool {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for (o, dir, lo, hi) in [(p.x, d.x, b.min.x, b.max.x), (p.y, d.y, b.min.y, b.max.y), (p.z, d.z, b.min.z, b.max.z)] {
        if dir.abs() < 1e-300 {
            if o < lo || o > hi {
                return false;
            }
            continue;
        }
        let (a, c) = ((lo - o) / dir, (hi - o) / dir);
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
    }
    t0 <= t1
}

/// Where the ray p + t d (t > 0, d a unit vector) meets a surface; `None` if it grazes it.
fn ray_roots(s: &SurfGeom, p: Point3, d: Vec3, reach: f64, snap: f64, tol: &Tolerance) -> Option<Vec<f64>> {
    use crate::intersect::{line_cylinder, line_sphere, LineHit};
    let t = Tolerance { linear: snap, angular: tol.angular };
    let pts = |h: LineHit| -> Option<Vec<f64>> {
        match h {
            LineHit::Contained => None,
            LineHit::Points(v) if v.len() == 1 => None,
            LineHit::Points(v) => Some(v.iter().map(|x| x.0).collect()),
        }
    };
    match s {
        SurfGeom::Plane(pl) => {
            let s = d.dot(pl.frame.z);
            if s.abs() < 1e-9 {
                return Some(vec![]);
            }
            Some(vec![-pl.height(p) / s])
        }
        SurfGeom::Cylinder(c) => pts(line_cylinder(p, d, c, &t)),
        SurfGeom::Sphere(sp) => pts(line_sphere(p, d, sp, &t)),
        _ => {
            let f = |x: f64| implicit(s, p + d * x).map_or(1.0, |v| v.0);
            let r = roots(&f, 0.0, reach, 400, snap);
            if r.iter().any(|&x| implicit(s, p + d * x).is_some_and(|v| v.1.dot(d).abs() < 1e-3)) {
                return None;
            }
            Some(r)
        }
    }
}

/// The curve with its ends moved onto the given points (for a line, the line between them).
fn snap_ends(c: CurveGeom, a: Point3, b: Point3) -> CurveGeom {
    match c {
        CurveGeom::Line(l) if a.dist(b) > 0.0 => CurveGeom::Line(Line { o: a, d: (b - a).unit().unwrap_or(l.d), t0: 0.0, t1: a.dist(b) }),
        CurveGeom::Nurbs(mut n) => {
            let k = n.pw.len() - 1;
            let w0 = n.pw[0][3];
            let wk = n.pw[k][3];
            n.pw[0] = crate::nurbs::hom(a, w0);
            n.pw[k] = crate::nurbs::hom(b, wk);
            CurveGeom::Nurbs(n)
        }
        c => c,
    }
}

/// Which pieces an operation keeps from a side, and whether they turn round.
fn keeps(op: Op, side: usize, c: Class) -> Option<bool> {
    match (op, side, c) {
        (Op::Union, 0, Class::Out | Class::OnSame) | (Op::Union, 1, Class::Out) => Some(false),
        (Op::Intersect, 0, Class::In | Class::OnSame) | (Op::Intersect, 1, Class::In) => Some(false),
        (Op::Subtract, 0, Class::Out | Class::OnOpp) => Some(false),
        (Op::Subtract, 1, Class::In) => Some(true),
        _ => None,
    }
}

/// The Boolean `op` of two valid solids: A ∪ B, A − B or A ∩ B, as the feature `feature` (the
/// name of its new edges). Refused, with the reason, rather than returned invalid.
pub fn boolean(a: &Solid, b: &Solid, op: Op, feature: &str) -> Result<Solid, String> {
    let (ba, bb) = (a.bbox(), b.bbox());
    let gap = Tolerance::for_size(ba.union(&bb).diagonal()).linear * 64.0;
    if !ba.overlaps(&bb, gap) {
        return match op {
            Op::Union => {
                let mut s = a.clone();
                s.absorb(b);
                Ok(s)
            }
            Op::Subtract => Ok(a.clone()),
            Op::Intersect => Err("the solids do not overlap: nothing would be left".into()),
        };
    }
    let mut w = Work::new(a, b)?;
    w.meet()?;
    let mut regions = vec![];
    for k in 0..2 {
        for r in w.regions(k)? {
            let c = w.classify(&r)?;
            regions.push((r, c));
        }
    }
    let mut faces: Vec<OutFace> = vec![];
    for (r, c) in regions {
        let Some(rev) = keeps(op, r.side, c) else { continue };
        let sd = &w.sides[r.side];
        let fc = sd.s.f(r.face);
        let mut loops: Vec<Vec<(usize, bool)>> = r.loops.iter().map(|l| l.iter().map(|d| (d.e, d.fwd)).collect()).collect();
        if rev {
            for l in loops.iter_mut() {
                l.reverse();
                for d in l.iter_mut() {
                    d.1 = !d.1;
                }
            }
        }
        faces.push(OutFace { surf: fc.surface.clone().unwrap(), sense: fc.sense != rev, name: fc.name.clone(), loops, from_a: r.side == 0, key: (r.side, r.face), beside: r.beside.clone(), middle: r.middle });
    }
    if faces.is_empty() {
        return Err(match op {
            Op::Intersect => "the solids do not overlap: nothing would be left".into(),
            _ => "nothing would be left of the solid".into(),
        });
    }
    finish(&w, faces, feature, true)
}

/// How a face's name is shown: "F2:top".
fn shown(n: &Name) -> String {
    format!("{}:{}", n.feature, n.role)
}

/// The pieces of one face named: one piece keeps the face's name; several are each named by
/// the faces beside them that are not beside every piece, `role#[F1:+x,F2:+x]`, or, where
/// that does not tell them apart, `role#1`, `role#2`, … in the order of their middles (x, then
/// y, then z).
fn name_pieces(list: Vec<(Point3, Vec<String>, Name)>, snap: f64) -> Vec<Name> {
    let mut list: Vec<(usize, Point3, Vec<String>, Name)> = list.into_iter().enumerate().map(|(i, x)| (i, x.0, x.1, x.2)).collect();
    if list.len() > 1 {
        let common: Vec<String> = list[0].2.iter().filter(|n| list.iter().all(|x| x.2.contains(n))).cloned().collect();
        let own: Vec<Vec<String>> = list.iter().map(|x| x.2.iter().filter(|n| !common.contains(n)).cloned().collect()).collect();
        let distinct = own.iter().all(|o| !o.is_empty()) && (0..own.len()).all(|i| (0..i).all(|j| own[i] != own[j]));
        if distinct {
            for (x, o) in list.iter_mut().zip(&own) {
                x.3.role = format!("{}#[{}]", x.3.role, o.join(","));
            }
        } else {
            let key = |p: &Point3| {
                let q = |x: f64| (x / (snap * 1e3)).round() as i64;
                (q(p.x), q(p.y), q(p.z))
            };
            list.sort_by_key(|x| key(&x.1));
            for (k, x) in list.iter_mut().enumerate() {
                x.3.role = format!("{}#{}", x.3.role, k + 1);
            }
            list.sort_by_key(|x| x.0);
        }
    }
    list.into_iter().map(|x| x.3).collect()
}

/// Joins the faces into a solid, merges faces on one plane and pieces of one line or circle,
/// names the new edges, and checks the result.
fn finish(w: &Work, faces: Vec<OutFace>, feature: &str, merging: bool) -> Result<Solid, String> {
    let s = assemble(w, &faces)?;
    let faults = s.check();
    if let Some(f) = faults.first() {
        return Err(format!("the result would not be a valid solid ({f}); it is refused"));
    }
    // Each face of the result made of these pieces (by index into `faces`).
    let mut origins: HashMap<FId, Vec<usize>> = s.face_ids().map(|f| (f, vec![f])).collect();
    let mut m = s.clone();
    let mut o2 = origins.clone();
    let mut out = if merging && merge(&mut m, &|f: FId| faces[f].from_a, &w.tol, w.snap, &mut o2).is_ok_and(|x| x) && m.check().is_empty() {
        origins = o2;
        m
    } else {
        s
    };
    name_faces(&mut out, &faces, &origins, w.snap);
    name_edges(&mut out, feature);
    Ok(out)
}

/// Each face of the result named after the face it is a piece of: the name itself when it is
/// the only piece of that face left, else by the faces beside it (`name_pieces`).
fn name_faces(s: &mut Solid, faces: &[OutFace], origins: &HashMap<FId, Vec<usize>>, snap: f64) {
    let mut groups: BTreeMap<(usize, FId), Vec<FId>> = BTreeMap::new();
    for f in s.face_ids() {
        groups.entry(faces[f].key).or_default().push(f);
    }
    for (_, ids) in groups {
        if ids.len() == 1 {
            s.fm(ids[0]).name = faces[ids[0]].name.clone();
            continue;
        }
        let list: Vec<(Point3, Vec<String>, Name)> = ids
            .iter()
            .map(|&f| {
                let parts = &origins[&f];
                let inside: Vec<String> = parts.iter().map(|&i| shown(&faces[i].name)).collect();
                let mut beside: Vec<String> = parts.iter().flat_map(|&i| faces[i].beside.iter().cloned()).filter(|n| !inside.contains(n)).collect();
                beside.sort();
                beside.dedup();
                (faces[f].middle, beside, faces[f].name.clone())
            })
            .collect();
        for (f, n) in ids.iter().zip(name_pieces(list, snap)) {
            s.fm(*f).name = n;
        }
    }
}

/// The half-edge solid of the faces: every edge used once each way.
fn assemble(w: &Work, faces: &[OutFace]) -> Result<Solid, String> {
    use crate::brep::{Edge, Face, HalfEdge, Loop, Vertex};
    let mut s = Solid::default();
    let mut vmap: HashMap<usize, usize> = HashMap::new();
    let mut uses: HashMap<usize, [Option<HId>; 2]> = HashMap::new();
    for of in faces {
        let fid = s.faces.len();
        s.faces.push(Some(Face { loops: vec![], surface: Some(of.surf.clone()), sense: of.sense, name: of.name.clone() }));
        for lp in &of.loops {
            let lid = s.loops.len();
            let first = s.hes.len();
            s.loops.push(Some(Loop { he: first, face: fid }));
            s.faces[fid].as_mut().unwrap().loops.push(lid);
            let n = lp.len();
            for (i, &(e, fwd)) in lp.iter().enumerate() {
                let ge = &w.reg.edges[e];
                let pv = if fwd { ge.v[0] } else { ge.v[1] };
                let vid = *vmap.entry(pv).or_insert_with(|| {
                    s.verts.push(Some(Vertex { p: w.pool.pts[pv] }));
                    s.verts.len() - 1
                });
                let h = first + i;
                s.hes.push(Some(HalfEdge { origin: vid, edge: None, next: first + (i + 1) % n, prev: first + (i + n - 1) % n, lp: lid }));
                let u = uses.entry(e).or_insert([None, None]);
                let slot = if fwd { 0 } else { 1 };
                if u[slot].is_some() {
                    return Err("an edge would be used twice the same way (the solids touch along an edge or at a point only); this is refused".into());
                }
                u[slot] = Some(h);
            }
        }
    }
    let mut ids: Vec<usize> = uses.keys().copied().collect();
    ids.sort();
    for e in ids {
        let [Some(a), Some(b)] = uses[&e] else {
            return Err("the result would be open along an edge (the solids touch along it only); this is refused".into());
        };
        let eid = s.edges.len();
        s.edges.push(Some(Edge { he: [a, b], curve: Some(w.reg.edges[e].curve.clone()), name: w.reg.edges[e].name.clone().unwrap_or_default() }));
        s.hes[a].as_mut().unwrap().edge = Some(eid);
        s.hes[b].as_mut().unwrap().edge = Some(eid);
    }
    Ok(s)
}

fn plane_out(s: &Solid, f: FId) -> Option<(Point3, Vec3)> {
    let Some(SurfGeom::Plane(p)) = &s.f(f).surface else { return None };
    Some((p.frame.o, if s.f(f).sense { p.frame.z } else { -p.frame.z }))
}

/// The area of a run of half-edges seen along n (sampled).
fn run_area(s: &Solid, hs: &[HId], n: Vec3) -> f64 {
    let fr = Frame::with_z(Vec3::ZERO, n).unwrap_or(Frame::WORLD);
    let pts: Vec<(f64, f64)> = hs
        .iter()
        .filter_map(|&h| s.h(h).edge.and_then(|e| s.e(e).curve.clone()).map(|c| (h, c)))
        .flat_map(|(h, c)| {
            let (a, b) = c.range();
            let fwd = s.along(h);
            (0..8).map(move |i| c.point(if fwd { a + (b - a) * i as f64 / 8.0 } else { b - (b - a) * i as f64 / 8.0 })).collect::<Vec<_>>()
        })
        .map(|p| {
            let l = fr.local(p);
            (l.x, l.y)
        })
        .collect();
    let n = pts.len();
    (0..n).map(|i| pts[i].0 * pts[(i + 1) % n].1 - pts[(i + 1) % n].0 * pts[i].1).sum::<f64>() / 2.0
}

/// The outward normal of face f at a point of it.
fn out_normal(s: &Solid, f: FId, p: Point3) -> Option<Vec3> {
    let fc = s.f(f);
    let (_, g) = implicit(fc.surface.as_ref()?, p)?;
    Some(if fc.sense { g } else { -g })
}

/// Removes an edge that is the whole of a loop on each side (a closed curve between a face and
/// the disc inside it), the disc going into `keep`.
fn ring_merge(c: &mut Solid, e: EId, keep: FId) -> Result<(), String> {
    let [a, b] = c.e(e).he;
    let (hk, hx) = if c.face_of(a) == keep { (a, b) } else { (b, a) };
    let (lk, lx) = (c.h(hk).lp, c.h(hx).lp);
    let kill = c.l(lx).face;
    let (kl, xl) = (c.f(keep).loops.clone(), c.f(kill).loops.clone());
    let outer = if kl[0] != lk { kl[0] } else if xl[0] != lx { xl[0] } else { return Err("two discs".into()) };
    let mut ls = vec![outer];
    for &l in kl.iter().chain(&xl) {
        if l != lk && l != lx && l != outer {
            ls.push(l);
        }
    }
    for &l in &ls {
        c.loops[l].as_mut().unwrap().face = keep;
    }
    c.fm(keep).loops = ls;
    let v = c.h(hk).origin;
    c.hes[hk] = None;
    c.hes[hx] = None;
    c.loops[lk] = None;
    c.loops[lx] = None;
    c.edges[e] = None;
    c.faces[kill] = None;
    if !c.he_ids().any(|h| c.h(h).origin == v) {
        c.verts[v] = None;
    }
    Ok(())
}

/// Faces on one surface facing one way either side of an edge made one (the first solid's face
/// kept, with its name): kef, or for a closed curve round a disc the ring taken away; on a plane
/// an edge with the same face both sides is taken away by kemr (a ring left). A merge that does
/// not keep the faces' area (a curved face that would close round on itself without a seam) is
/// undone. Then a vertex between two pieces of one line or one circle is taken away (kev).
fn merge(c: &mut Solid, prefer: &dyn Fn(FId) -> bool, tol: &Tolerance, snap: f64, origins: &mut HashMap<FId, Vec<usize>>) -> Result<bool, String> {
    let gap = tol.linear * 64.0;
    let mut any = false;
    let mut tried: HashSet<EId> = HashSet::new();
    loop {
        let mut changed = false;
        for e in c.edge_ids().collect::<Vec<_>>() {
            if tried.contains(&e) {
                continue;
            }
            let [x, y] = c.e(e).he;
            let (f1, f2) = (c.face_of(x), c.face_of(y));
            let (Some(s1), Some(s2)) = (c.f(f1).surface.clone(), c.f(f2).surface.clone()) else { continue };
            if !same_surface(&s1, &s2, tol, snap) {
                continue;
            }
            let (m, _) = mid(c.e(e).curve.as_ref().unwrap());
            if !out_normal(c, f1, m).zip(out_normal(c, f2, m)).is_some_and(|(a, b)| a.dot(b) > 0.0) {
                continue;
            }
            if f1 != f2 {
                let keep = if prefer(f1) || !prefer(f2) { f1 } else { f2 };
                let kill = if keep == f1 { f2 } else { f1 };
                let before = c.face_area(f1).unwrap_or(f64::NAN) + c.face_area(f2).unwrap_or(f64::NAN);
                let backup = c.clone();
                let lone = c.h(x).next == x && c.h(y).next == y;
                let r = if lone { ring_merge(c, e, keep) } else { c.kef(e, keep) };
                let after = c.face_area(keep).unwrap_or(f64::NAN);
                if r.is_err() || (after - before).abs().partial_cmp(&(1e-7 * before.abs())) != Some(std::cmp::Ordering::Less) {
                    *c = backup;
                    tried.insert(e);
                    continue;
                }
                let k = origins.remove(&kill).unwrap_or_default();
                origins.entry(keep).or_default().extend(k);
            } else {
                let Some((_, n1)) = plane_out(c, f1) else { continue };
                if c.h(x).lp != c.h(y).lp {
                    continue;
                }
                let lp = c.loop_hes(c.h(x).lp);
                let i = lp.iter().position(|&q| q == x).unwrap();
                let after_x: Vec<HId> = (1..lp.len()).map(|k| lp[(i + k) % lp.len()]).take_while(|&q| q != y).collect();
                if after_x.is_empty() || after_x.len() + 2 >= lp.len() {
                    tried.insert(e);
                    continue;
                }
                let ring_side = if run_area(c, &after_x, n1) < 0.0 { y } else { x };
                c.kemr(e, ring_side)?;
                let ls = c.f(f1).loops.clone();
                let outer = ls.iter().copied().max_by(|&p, &q| run_area(c, &c.loop_hes(p), n1).total_cmp(&run_area(c, &c.loop_hes(q), n1))).unwrap();
                let mut ls2 = vec![outer];
                ls2.extend(ls.into_iter().filter(|&l| l != outer));
                c.fm(f1).loops = ls2;
            }
            changed = true;
            any = true;
            break;
        }
        if !changed {
            break;
        }
    }
    loop {
        let mut done = true;
        for v in c.vertex_ids().collect::<Vec<_>>() {
            let out: Vec<HId> = c.he_ids().filter(|&h| c.h(h).origin == v && c.h(h).edge.is_some()).collect();
            if out.len() != 2 {
                continue;
            }
            let (e1, e2) = (c.h(out[0]).edge.unwrap(), c.h(out[1]).edge.unwrap());
            if e1 == e2 {
                continue;
            }
            let (c1, c2) = (c.e(e1).curve.clone().unwrap(), c.e(e2).curve.clone().unwrap());
            let new2 = match (&c1, &c2) {
                (CurveGeom::Line(l1), CurveGeom::Line(l2)) if tol.parallel(l1.d, l2.d) => None,
                (CurveGeom::Circle(a), CurveGeom::Circle(b)) if a.frame.o.dist(b.frame.o) <= gap && (a.r - b.r).abs() <= gap && tol.parallel(a.frame.z, b.frame.z) => {
                    let span1 = a.t1 - a.t0;
                    let starts_at_v = c.h(c.e(e2).he[0]).origin == v;
                    Some(CurveGeom::Circle(if starts_at_v { Circle { t0: b.t0 - span1, ..*b } } else { Circle { t1: b.t1 + span1, ..*b } }))
                }
                _ => continue,
            };
            if let Some(CurveGeom::Circle(k)) = &new2 {
                if k.t1 - k.t0 > 2.0 * PI + 1e-9 {
                    continue;
                }
            }
            c.kev(e1, v)?;
            let h0 = c.e(e2).he[0];
            let (p, q) = (c.v(c.h(h0).origin).p, c.v(c.end_of(h0)).p);
            c.em(e2).curve = Some(match new2 {
                Some(k) => k,
                None => CurveGeom::Line(Line { o: p, d: (q - p).unit().ok_or("an edge of no length")?, t0: 0.0, t1: p.dist(q) }),
            });
            c.em(e2).name = Name::default();
            done = false;
            any = true;
            break;
        }
        if done {
            break;
        }
    }
    Ok(any)
}

/// Edges without a name named by the faces either side ("a|b", "seam:a", "#k" after
/// repeats), as `feature`.
fn name_edges(s: &mut Solid, feature: &str) {
    let ids: Vec<EId> = s.edge_ids().filter(|&e| s.e(e).name == Name::default()).collect();
    let mut base = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for &e in &ids {
        let [a, b] = s.e(e).he;
        let (fa, fb) = (s.face_of(a), s.face_of(b));
        let (na, nb) = (s.f(fa).name.to_string(), s.f(fb).name.to_string());
        let n = if fa == fb { format!("seam:{na}") } else if na <= nb { format!("{na}|{nb}") } else { format!("{nb}|{na}") };
        *seen.entry(n.clone()).or_default() += 1;
        base.push(n);
    }
    let mut k: HashMap<String, usize> = HashMap::new();
    for (&e, n) in ids.iter().zip(base) {
        let role = if seen[&n] > 1 {
            let c = k.entry(n.clone()).or_default();
            *c += 1;
            format!("{n}#{}", *c - 1)
        } else {
            n
        };
        s.em(e).name = Name::new(feature, &role);
    }
}

/// The solid's shells, each a solid of its own.
pub fn shells_apart(s: &Solid) -> Vec<Solid> {
    let shells = s.shells();
    if shells.len() <= 1 {
        return vec![s.clone()];
    }
    shells
        .iter()
        .map(|fs| {
            let keep: HashSet<FId> = fs.iter().copied().collect();
            let mut t = s.clone();
            for f in t.face_ids().collect::<Vec<_>>() {
                if !keep.contains(&f) {
                    for l in t.f(f).loops.clone() {
                        for h in t.loop_hes(l) {
                            if let Some(e) = t.h(h).edge {
                                t.edges[e] = None;
                            }
                            t.hes[h] = None;
                        }
                        t.loops[l] = None;
                    }
                    t.faces[f] = None;
                }
            }
            let used: HashSet<usize> = t.he_ids().map(|h| t.h(h).origin).collect();
            for v in 0..t.verts.len() {
                if !used.contains(&v) {
                    t.verts[v] = None;
                }
            }
            compact(&t)
        })
        .collect()
}

/// The shells of a result as solids of their own, in the order the window names them: first
/// the one with a face of `before` (uncut, by its name) facing most along +x (then +y, +z),
/// those with none last.
pub fn lumps(s: &Solid, before: &Solid) -> Vec<Solid> {
    let names: HashSet<Name> = before.face_ids().map(|f| before.f(f).name.clone()).collect();
    let mut ls: Vec<(f64, Solid)> = shells_apart(s)
        .into_iter()
        .map(|l| {
            let k = l.face_ids().filter(|&f| names.contains(&l.f(f).name)).filter_map(|f| plane_out(&l, f)).map(|(_, n)| n.x + 1e-3 * n.y + 1e-6 * n.z).fold(f64::NEG_INFINITY, f64::max);
            (k, l)
        })
        .collect();
    ls.sort_by(|a, b| b.0.total_cmp(&a.0));
    ls.into_iter().map(|x| x.1).collect()
}

/// The same solid with its arenas renumbered without gaps.
pub fn compact(s: &Solid) -> Solid {
    use crate::brep::{Edge, Face, HalfEdge, Loop, Vertex};
    let map = |n: usize, live: &dyn Fn(usize) -> bool| -> Vec<usize> {
        let mut m = vec![usize::MAX; n];
        let mut k = 0;
        for (i, x) in m.iter_mut().enumerate() {
            if live(i) {
                *x = k;
                k += 1;
            }
        }
        m
    };
    let vm = map(s.verts.len(), &|i| s.verts[i].is_some());
    let hm = map(s.hes.len(), &|i| s.hes[i].is_some());
    let em = map(s.edges.len(), &|i| s.edges[i].is_some());
    let lm = map(s.loops.len(), &|i| s.loops[i].is_some());
    let fm = map(s.faces.len(), &|i| s.faces[i].is_some());
    Solid {
        verts: s.verts.iter().flatten().map(|v| Some(Vertex { p: v.p })).collect(),
        hes: s.hes.iter().flatten().map(|h| Some(HalfEdge { origin: vm[h.origin], edge: h.edge.map(|e| em[e]), next: hm[h.next], prev: hm[h.prev], lp: lm[h.lp] })).collect(),
        edges: s.edges.iter().flatten().map(|e| Some(Edge { he: [hm[e.he[0]], hm[e.he[1]]], ..e.clone() })).collect(),
        loops: s.loops.iter().flatten().map(|l| Some(Loop { he: hm[l.he], face: fm[l.face] })).collect(),
        faces: s.faces.iter().flatten().map(|f| Some(Face { loops: f.loops.iter().map(|&l| lm[l]).collect(), ..f.clone() })).collect(),
    }
}

/// A box (as a solid) holding everything of `s` on the side of the plane (through `o`, normal
/// `n`) that n points to, its face on the plane named `role` of `feature`.
fn half_space(s: &Solid, o: Point3, n: Vec3, feature: &str, role: &str) -> Result<Solid, String> {
    let bb = s.bbox();
    let size = bb.diagonal().max(1e-9);
    let fr = Frame::with_z(o, n).ok_or("the plane has no normal")?;
    // The box's sides reach well past the solid all round.
    let c = fr.local(bb.centre());
    let half = size * 1.5 + c.x.hypot(c.y);
    let base = Frame { o: fr.at(-half, -half, 0.0), ..fr };
    let mut b = crate::brep::build::cuboid(&base, 2.0 * half, 2.0 * half, size * 2.0 + c.z.abs() + 1e-9, feature)?;
    for f in b.face_ids().collect::<Vec<_>>() {
        let r = b.f(f).name.role.clone();
        b.fm(f).name.role = if r == "-Z" { role.to_string() } else { format!("bound{r}") };
    }
    Ok(b)
}

/// The two pieces of a solid either side of the plane through `o` with normal `n`: (the side
/// n points away from, the side it points to). Each piece's new face on the plane is named
/// `feature`/"section". Refused if the plane misses the solid.
pub fn split_by_plane(s: &Solid, o: Point3, n: Vec3, feature: &str) -> Result<(Solid, Solid), String> {
    let n = n.unit().ok_or("the plane has no normal")?;
    let tol = s.tol();
    let hs: Vec<f64> = s.vertex_ids().map(|v| (s.v(v).p - o).dot(n)).collect();
    let bbh: Vec<f64> = {
        let b = s.bbox();
        (0..8).map(|i| (Vec3 { x: if i & 1 == 0 { b.min.x } else { b.max.x }, y: if i & 2 == 0 { b.min.y } else { b.max.y }, z: if i & 4 == 0 { b.min.z } else { b.max.z } } - o).dot(n)).collect()
    };
    let lo = hs.iter().chain(&bbh).copied().fold(f64::INFINITY, f64::min);
    let hi = hs.iter().chain(&bbh).copied().fold(f64::NEG_INFINITY, f64::max);
    if lo >= -tol.linear * 64.0 || hi <= tol.linear * 64.0 {
        return Err("the plane does not cut the solid: it lies wholly on one side".into());
    }
    let h = half_space(s, o, n, feature, "section")?;
    let above = boolean(s, &h, Op::Intersect, feature)?;
    let below = boolean(s, &h, Op::Subtract, feature)?;
    Ok((below, above))
}

/// Face `face` of the solid split along where the plane (through `o`, normal `n`) crosses it:
/// the same solid with that face in pieces (`role.0`, `role.1`, …) and the edges round it cut
/// where the plane crosses them. Refused if the plane misses the face.
pub fn split_face(s: &Solid, face: FId, o: Point3, n: Vec3, feature: &str) -> Result<Solid, String> {
    let n = n.unit().ok_or("the plane has no normal")?;
    if s.faces.get(face).and_then(|f| f.as_ref()).is_none() {
        return Err("there is no such face".into());
    }
    // A thin slab on the plane, wider than the solid: its faces meet the solid only in the
    // plane's section, and every piece of the solid is kept (the slab's own pieces are not).
    let a = s;
    let bb = s.bbox();
    let size = bb.diagonal().max(1e-9);
    let fr = Frame::with_z(o, n).ok_or("the plane has no normal")?;
    let c = fr.local(bb.centre());
    let half = size * 1.5 + c.x.hypot(c.y);
    let pl = crate::surface::Plane::new(Frame { o, ..fr }, (0.0, 0.0), (0.0, 0.0));
    let plane = SurfGeom::Plane(pl);
    let slab = crate::brep::build::cuboid(&Frame { o: fr.at(-half, -half, -size * 1e-3), ..fr }, 2.0 * half, 2.0 * half, size * 2e-3, feature)?;
    let mut w = Work::new(a, &slab)?;
    let snap = w.snap;
    for v in a.vertex_ids() {
        w.pool.id(a.v(v).p);
    }
    // The face's edges cut by the plane.
    let mut cut: HashMap<EId, Vec<(f64, usize)>> = HashMap::new();
    for l in a.f(face).loops.clone() {
        for hh in a.loop_hes(l) {
            let e = a.h(hh).edge.unwrap();
            let cv = a.e(e).curve.clone().unwrap();
            if curve_on_surface(&cv, &plane, snap) {
                continue;
            }
            let (ta, tb) = cv.range();
            let f = |t: f64| implicit(&plane, cv.point(t)).unwrap().0;
            for t in roots(&f, ta, tb, (cv.pieces().len() * 6).max(48), snap) {
                let id = w.pool.id(cv.point(t));
                cut.entry(e).or_default().push((t, id));
            }
        }
    }
    for e in a.edge_ids() {
        let ed = a.e(e);
        let cv = ed.curve.clone().unwrap();
        let (ta, tb) = cv.range();
        let (v0, v1) = (w.pool.id(a.v(a.h(ed.he[0]).origin).p), w.pool.id(a.v(a.h(ed.he[1]).origin).p));
        let mut pts = vec![(ta, v0)];
        let mut inner: Vec<(f64, usize)> = cut.get(&e).cloned().unwrap_or_default().into_iter().filter(|&(_, id)| id != v0 && id != v1).collect();
        inner.sort_by(|x, y| x.0.total_cmp(&y.0));
        inner.dedup_by(|x, y| x.1 == y.1);
        pts.extend(inner);
        pts.push((tb, v1));
        let whole = pts.len() == 2;
        let mut list = vec![];
        for wd in pts.windows(2) {
            let ((t0, x), (t1, y)) = (wd[0], wd[1]);
            if t1 <= t0 {
                continue;
            }
            let (id, fwd) = w.reg.add(x, y, sub_curve(&cv, t0, t1).ok_or("an edge could not be cut")?, whole.then(|| ed.name.clone()), snap);
            list.push((id, fwd, t0, t1));
        }
        w.sides[0].pieces.insert(e, list);
    }
    let sf = w.sides[0].charts[&face].surf.clone();
    if same_surface(&sf, &plane, &w.tol, snap) {
        return Err("the face lies in the plane: there is nothing to split".into());
    }
    let region = w.sides[0].charts[&face].bbox.expanded(snap * 8.0);
    let on_both: Vec<Point3> = w.pool.pts.iter().copied().filter(|&p| on_surface(&sf, p, snap) && on_surface(&plane, p, snap)).collect();
    let mut seeds = on_both.clone();
    if ssi::needs_marching(&sf, &plane, &w.tol, snap) {
        seeds.extend(ssi::grid_seeds(&plane, &sf, [(-size, size), (-size, size)], size));
    }
    let ask = ssi::Ask { region, tol: w.tol, snap, fit: w.fit, seeds: &seeds };
    let curves = match ssi::intersect(&sf, &plane, &ask)? {
        ssi::Ssi::Coincident => vec![],
        ssi::Ssi::Curves(c) => c,
    };
    let before = w.reg.edges.len();
    for cv in &curves {
        // Kept where on the face (the slab's face stands in for the plane).
        let mut at: Vec<(f64, usize)> = on_both.iter().filter_map(|&p| {
            let t = param_of(cv, p, &w.tol);
            (cv.point(t).dist(p) <= snap).then(|| (t, w.pool.find(p).unwrap()))
        }).collect();
        at.sort_by(|x, y| x.0.total_cmp(&y.0));
        at.dedup_by(|x, y| x.1 == y.1);
        let closed = is_closed_curve(cv, snap);
        let (ta, tb) = cv.range();
        if closed && at.is_empty() {
            let p = cv.start();
            if w.locate(0, face, p) == Loc::Outside {
                continue;
            }
            at.push((ta, w.pool.id(p)));
        }
        let mut spans = vec![];
        for i in 0..at.len() {
            if i + 1 < at.len() {
                spans.push((at[i], at[i + 1]));
            } else if closed && !matches!(cv, CurveGeom::Nurbs(_)) {
                spans.push((at[i], (at[0].0 + (tb - ta), at[0].1)));
            }
        }
        for ((t0, x), (t1, y)) in spans {
            let m = cv.point(0.5 * (t0 + t1));
            if w.locate(0, face, m) == Loc::Outside {
                continue;
            }
            let piece = snap_ends(sub_curve(cv, t0, t1).ok_or("a curve could not be cut")?, w.pool.pts[x], w.pool.pts[y]);
            let (id, _) = w.reg.add(x, y, piece, None, snap);
            w.sides[0].sections.entry(face).or_default().push(id);
        }
    }
    if w.reg.edges.len() == before && w.sides[0].sections.get(&face).is_none_or(|v| v.is_empty()) {
        return Err("the plane does not cross the face".into());
    }
    let regions = w.regions(0)?;
    let mut faces = vec![];
    for r in regions {
        let fc = a.f(r.face);
        let loops = r.loops.iter().map(|l| l.iter().map(|d| (d.e, d.fwd)).collect()).collect();
        faces.push(OutFace { surf: fc.surface.clone().unwrap(), sense: fc.sense, name: fc.name.clone(), loops, from_a: true, key: (0, r.face), beside: r.beside.clone(), middle: r.middle });
    }
    let s2 = finish(&w, faces, feature, false).map_err(|e| e.replace("the result", "the split"))?;
    Ok(s2)
}

/// The face of the solid at a point (within a millionth of its size of the face's surface, and
/// on the face), with its outward normal there.
pub fn face_at(s: &Solid, p: Point3) -> Option<(FId, Vec3)> {
    let tol = s.tol();
    let snap = tol.linear * 1e3;
    let mut best: Option<(f64, FId, Vec3)> = None;
    for f in s.face_ids() {
        let Some(ch) = Chart::new(s, f, &tol) else { continue };
        let Some((d, _)) = implicit(&ch.surf, p) else { continue };
        if d.abs() > snap || best.is_some_and(|b| b.0 <= d.abs()) {
            continue;
        }
        let (u, v) = ch.surf.uv(p, &tol);
        let q = ch.surf.surface().point(u, v);
        if ch.locate(s, q, snap, &tol) == Loc::Outside {
            continue;
        }
        best = Some((d.abs(), f, ch.normal(q)?));
    }
    best.map(|b| (b.1, b.2))
}

/// The point of face f's surface nearest p, and the face's outward normal there.
pub fn face_point(s: &Solid, f: FId, p: Point3) -> Option<(Point3, Vec3)> {
    let tol = s.tol();
    let ch = Chart::new(s, f, &tol)?;
    let (u, v) = ch.surf.uv(p, &tol);
    let q = ch.surf.surface().point(u, v);
    Some((q, ch.normal(q)?))
}
