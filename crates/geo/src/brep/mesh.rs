//! Display meshes of a solid: triangles within a chord tolerance (the largest distance from a
//! triangle's edge to the surface it stands for) and an angle tolerance (the largest turn of the
//! normal across one), watertight along the solid's edges.
//!
//! Each edge is sampled once, to the tolerances, and both its faces use those points, so the
//! triangles of neighbouring faces meet point for point. Each face's loops are taken into its
//! parameter plane (`mass::uv_face`), the holes joined to the outer loop by bridges, and the
//! polygon cut into triangles by ear clipping (G. H. Meisters, "Polygons have ears", *American
//! Mathematical Monthly* 82, 1975; D. Eberly, "Triangulation by ear clipping", 2008, for the
//! bridges). On a curved surface the triangles are then refined by splitting, at their middle in
//! (u, v), every edge inside the face whose middle is further than the chord tolerance from the
//! surface or whose ends' normals differ by more than the angle tolerance; both triangles beside
//! a split edge are split, so the mesh stays conforming (M.-C. Rivara, "Algorithms for refining
//! triangular grids suitable for adaptive and multigrid techniques", *International Journal for
//! Numerical Methods in Engineering* 20, 1984). Edges on the face's boundary are never split.

use super::mass::{uv_face, UvFace};
use super::{CurveGeom, EId, FId, Solid, SurfGeom};
use crate::basics::{Point3, Vec2, Vec3};
use std::collections::HashMap;

/// A triangle mesh: shared points, triangles (anticlockwise seen from outside), the face each
/// triangle lies on, the outward normal at each triangle's corners, and each edge as a polyline.
#[derive(Clone, Debug, Default)]
pub struct DisplayMesh {
    pub pos: Vec<Point3>,
    pub tris: Vec<[u32; 3]>,
    pub face: Vec<FId>,
    pub normals: Vec<[Vec3; 3]>,
    pub edges: Vec<(EId, Vec<u32>)>,
}

impl DisplayMesh {
    /// The volume enclosed: Σ a·(b × c)/6 over the triangles.
    pub fn volume(&self) -> f64 {
        self.tris.iter().map(|t| {
            let [a, b, c] = t.map(|i| self.pos[i as usize]);
            a.dot(b.cross(c)) / 6.0
        }).sum()
    }
    pub fn area(&self) -> f64 {
        self.tris.iter().map(|t| {
            let [a, b, c] = t.map(|i| self.pos[i as usize]);
            (b - a).cross(c - a).norm() / 2.0
        }).sum()
    }
    /// Whether every edge of the mesh is shared by exactly two triangles that run it opposite
    /// ways, and no triangle repeats a point.
    pub fn watertight(&self) -> bool {
        let mut m: HashMap<(u32, u32), usize> = HashMap::new();
        for t in &self.tris {
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                return false;
            }
            for k in 0..3 {
                *m.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        m.iter().all(|(&(a, b), &n)| n == 1 && m.get(&(b, a)) == Some(&1))
    }
}

/// Parameters along an edge's curve so that each chord is within `chord` of the curve and the
/// tangent turns by at most `angle` across it.
fn sample_edge(c: &CurveGeom, chord: f64, angle: f64) -> Vec<f64> {
    let (a, b) = c.range();
    match c {
        CurveGeom::Line(_) => vec![a, b],
        CurveGeom::Circle(ci) => {
            let sweep = b - a;
            let step = if chord < ci.r { 2.0 * (1.0 - chord / ci.r).acos() } else { sweep };
            let closed = (sweep - 2.0 * std::f64::consts::PI).abs() < 1e-9;
            let n = ((sweep / step.min(angle)).ceil() as usize).max(if closed { 3 } else { 1 });
            (0..=n).map(|i| a + sweep * i as f64 / n as f64).collect()
        }
        _ => {
            let cuts = c.pieces();
            let mut out = vec![a];
            fn go(c: &CurveGeom, t0: f64, t1: f64, chord: f64, angle: f64, depth: u32, out: &mut Vec<f64>) {
                let (p0, d0) = c.d1(t0);
                let (p1, d1) = c.d1(t1);
                let m = c.point(0.5 * (t0 + t1));
                let dev = (m - (p0 + p1) * 0.5).norm();
                if depth > 0 && (dev > chord || d0.angle(d1) > angle) {
                    go(c, t0, 0.5 * (t0 + t1), chord, angle, depth - 1, out);
                    go(c, 0.5 * (t0 + t1), t1, chord, angle, depth - 1, out);
                } else {
                    out.push(t1);
                }
            }
            for w in cuts.windows(2) {
                go(c, w[0], w[1], chord, angle, 16, &mut out);
            }
            if out.len() < 4 && (c.start() - c.end()).norm() < chord {
                let (a, b) = (out[0], *out.last().unwrap());
                out = (0..=3).map(|i| a + (b - a) * i as f64 / 3.0).collect();
            }
            out
        }
    }
}

fn cross(o: Vec2, a: Vec2, b: Vec2) -> f64 {
    (a - o).cross(b - o)
}

/// Whether p lies strictly inside triangle abc (anticlockwise).
fn inside(p: Vec2, a: Vec2, b: Vec2, c: Vec2, eps: f64) -> bool {
    cross(a, b, p) > eps && cross(b, c, p) > eps && cross(c, a, p) > eps
}

fn segs_cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

fn area2(pts: &[Vec2], poly: &[usize]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| pts[poly[i]].cross(pts[poly[(i + 1) % n]])).sum()
}

/// The outer polygon with each hole joined to it by a bridge (both anticlockwise outer, holes
/// clockwise), as one polygon of point indices.
fn bridge(pts: &[Vec2], outer: Vec<usize>, mut holes: Vec<Vec<usize>>) -> Vec<usize> {
    let mut poly = outer;
    holes.sort_by(|a, b| {
        let ma = a.iter().map(|&i| pts[i].x).fold(f64::NEG_INFINITY, f64::max);
        let mb = b.iter().map(|&i| pts[i].x).fold(f64::NEG_INFINITY, f64::max);
        mb.total_cmp(&ma)
    });
    for (hi, hole) in holes.iter().enumerate() {
        let (mk, _) = hole.iter().enumerate().max_by(|a, b| pts[*a.1].x.total_cmp(&pts[*b.1].x)).unwrap();
        let m = pts[hole[mk]];
        // The nearest point of the polygon so far that the segment to it crosses nothing.
        let mut best: Option<(usize, f64)> = None;
        for (pk, &pi) in poly.iter().enumerate() {
            let p = pts[pi];
            let d = (p - m).norm();
            if best.is_some_and(|b| d >= b.1) {
                continue;
            }
            let blocked = |ring: &[usize]| (0..ring.len()).any(|i| {
                let (a, b) = (pts[ring[i]], pts[ring[(i + 1) % ring.len()]]);
                segs_cross(m, p, a, b)
            });
            if blocked(&poly) || holes[hi..].iter().any(|h| blocked(h)) {
                continue;
            }
            best = Some((pk, d));
        }
        let Some((pk, _)) = best else { continue };
        let mut joined = poly[..=pk].to_vec();
        for i in 0..=hole.len() {
            joined.push(hole[(mk + i) % hole.len()]);
        }
        joined.extend_from_slice(&poly[pk..]);
        poly = joined;
    }
    poly
}

/// The shape of a triangle in space: 4√3 area / Σ edge², 1 for an equilateral one, 0 when flat.
fn quality(a: Point3, b: Point3, c: Point3) -> f64 {
    let s = (b - a).norm2() + (c - b).norm2() + (a - c).norm2();
    if s > 0.0 { 2.0 * 3f64.sqrt() * (b - a).cross(c - a).norm() / s } else { 0.0 }
}

/// Ear clipping of an anticlockwise polygon (point indices, possibly repeating at bridges),
/// taking at each step the ear whose triangle in space is best shaped.
fn ears(pts: &[Vec2], xyz: &[Point3], mut poly: Vec<usize>, eps: f64) -> Vec<[usize; 3]> {
    let mut out = vec![];
    while poly.len() > 3 {
        let n = poly.len();
        let mut best: Option<(usize, f64)> = None;
        for i in 0..n {
            let (ia, ib, ic) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if cross(a, b, c) <= eps {
                continue;
            }
            let q = quality(xyz[ia], xyz[ib], xyz[ic]);
            if best.is_some_and(|x| q <= x.1) {
                continue;
            }
            let blocked = poly.iter().any(|&j| {
                let p = pts[j];
                j != ia && j != ib && j != ic && (p - a).norm() > 0.0 && (p - b).norm() > 0.0 && (p - c).norm() > 0.0 && inside(p, a, b, c, -eps)
            });
            if !blocked {
                best = Some((i, q));
            }
        }
        let Some((i, _)) = best else { break };
        out.push([poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]]);
        poly.remove(i);
    }
    if poly.len() == 3 && cross(pts[poly[0]], pts[poly[1]], pts[poly[2]]) > eps {
        out.push([poly[0], poly[1], poly[2]]);
    }
    out
}

type Eval<'a> = dyn Fn(Vec2) -> (Point3, Option<Vec3>) + 'a;

/// An edge's length: through the surface at its middle in (u, v), unless an end is singular.
fn edge_len(pts: &[Vec2], xyz: &[(Point3, Option<Vec3>)], eval: &Eval, singular: &dyn Fn(Vec2) -> bool, a: usize, b: usize) -> f64 {
    if singular(pts[a]) || singular(pts[b]) {
        (xyz[a].0 - xyz[b].0).norm()
    } else {
        let m = eval((pts[a] + pts[b]) * 0.5).0;
        (xyz[a].0 - m).norm() + (m - xyz[b].0).norm()
    }
}

/// The longest edge of a triangle that has a triangle on its other side.
fn longest_inner(t: [usize; 3], beside: &HashMap<(usize, usize), Vec<usize>>, len: &dyn Fn(usize, usize) -> f64) -> Option<(usize, usize)> {
    let key = |a: usize, b: usize| (a.min(b), a.max(b));
    [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
        .into_iter()
        .filter(|&(p, q)| beside.get(&key(p, q)).is_some_and(|v| v.len() == 2))
        .max_by(|x, y| len(x.0, x.1).total_cmp(&len(y.0, y.1)))
        .map(|(p, q)| key(p, q))
}

/// Splits an inner edge at its middle in (u, v), and both triangles beside it.
#[allow(clippy::too_many_arguments)]
fn split(e: (usize, usize), tris: &mut Vec<[usize; 3]>, beside: &mut HashMap<(usize, usize), Vec<usize>>, pts: &mut Vec<Vec2>, xyz: &mut Vec<(Point3, Option<Vec3>)>, gid: &mut Vec<u32>, fresh: &mut Vec<bool>, eval: &Eval) {
    let key = |a: usize, b: usize| (a.min(b), a.max(b));
    let Some(hit) = beside.remove(&e) else { return };
    let (a, b) = e;
    let mid = (pts[a] + pts[b]) * 0.5;
    let mi = pts.len();
    pts.push(mid);
    xyz.push(eval(mid));
    gid.push(u32::MAX);
    for i in hit {
        let t = tris[i];
        let k = (0..3).find(|&k| key(t[k], t[(k + 1) % 3]) == e).unwrap();
        let (p, q, r) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let j = tris.len();
        tris[i] = [p, mi, r];
        tris.push([mi, q, r]);
        fresh[i] = true;
        fresh.push(true);
        // (p, mi), (mi, r) and (r, p) are i's; (mi, q) and (q, r) are j's.
        beside.entry(key(p, mi)).or_default().push(i);
        beside.entry(key(mi, r)).or_default().extend([i, j]);
        beside.entry(key(mi, q)).or_default().push(j);
        if let Some(v) = beside.get_mut(&key(q, r)) {
            for x in v.iter_mut() {
                if *x == i {
                    *x = j;
                }
            }
        }
    }
}

impl Solid {
    /// A display mesh to within `chord` (m) and `angle` (rad). `None` if geometry is missing.
    pub fn mesh(&self, chord: f64, angle: f64) -> Option<DisplayMesh> {
        let tol = self.tol();
        let mut m = DisplayMesh::default();
        let mut gid_of_vertex: HashMap<usize, u32> = HashMap::new();
        for v in self.vertex_ids() {
            gid_of_vertex.insert(v, m.pos.len() as u32);
            m.pos.push(self.v(v).p);
        }
        // Each edge's samples: parameters and their points' indices.
        let mut samples: HashMap<EId, (Vec<f64>, Vec<u32>)> = HashMap::new();
        for e in self.edge_ids() {
            let ed = self.e(e);
            let c = ed.curve.as_ref()?;
            let ts = sample_edge(c, chord, angle);
            let (va, vb) = (self.h(ed.he[0]).origin, self.h(ed.he[1]).origin);
            let mut ids = vec![gid_of_vertex[&va]];
            for &t in &ts[1..ts.len() - 1] {
                ids.push(m.pos.len() as u32);
                m.pos.push(c.point(t));
            }
            ids.push(gid_of_vertex[&vb]);
            m.edges.push((e, ids.clone()));
            samples.insert(e, (ts, ids));
        }
        for f in self.face_ids() {
            let uf = uv_face(self, f, &tol)?;
            self.mesh_face(f, &uf, &samples, chord, angle, &mut m, &tol);
        }
        Some(m)
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_face(&self, f: FId, uf: &UvFace, samples: &HashMap<EId, (Vec<f64>, Vec<u32>)>, chord: f64, angle: f64, m: &mut DisplayMesh, tol: &crate::tol::Tolerance) {
        let mut pts: Vec<Vec2> = vec![];
        let mut gid: Vec<u32> = vec![];
        let mut rings: Vec<Vec<usize>> = vec![];
        for (_, pcs) in &uf.loops {
            let mut ring = vec![];
            let mut ends = vec![];
            for pc in pcs {
                let e = self.h(pc.h).edge.unwrap();
                let (ts, ids) = &samples[&e];
                let along = self.along(pc.h);
                let n = ts.len();
                for k in 0..n {
                    let j = if along { k } else { n - 1 - k };
                    let [u, v] = uf.uv_at(pc, ts[j], tol);
                    if k == n - 1 {
                        ends.push((crate::basics::v2(u, v), ids[j]));
                        continue;
                    }
                    ring.push(pts.len());
                    pts.push(crate::basics::v2(u, v));
                    gid.push(ids[j]);
                }
            }
            // Where a piece ends at a pole (or apex), the next starts elsewhere in (u, v) at the
            // same point: keep both ends, joined along the pole.
            let starts: Vec<usize> = {
                let mut v = vec![];
                let mut at = 0;
                for pc in pcs {
                    v.push(at);
                    let e = self.h(pc.h).edge.unwrap();
                    at += samples[&e].0.len() - 1;
                }
                v
            };
            let mut with_ends = vec![];
            for (i, pc_start) in starts.iter().enumerate() {
                let stop = if i + 1 < starts.len() { starts[i + 1] } else { ring.len() };
                with_ends.extend_from_slice(&ring[*pc_start..stop]);
                let next = ring[if i + 1 < starts.len() { starts[i + 1] } else { 0 }];
                let (q, g) = ends[i];
                if (pts[next] - q).norm() > 1e-12 * (1.0 + q.norm()) {
                    with_ends.push(pts.len());
                    pts.push(q);
                    gid.push(g);
                }
            }
            rings.push(with_ends);
        }
        // Loops anticlockwise in (u, v) when the sense is true; work in a plane where the outer
        // loop is anticlockwise.
        let flip = !uf.sense;
        if flip {
            for p in pts.iter_mut() {
                p.x = -p.x;
            }
        }
        let size = crate::basics::Bbox::of(pts.iter().map(|p| crate::basics::v3(p.x, p.y, 0.0))).diagonal().max(1e-300);
        let eps = 1e-14 * size * size;
        let oi = (0..rings.len()).max_by(|&a, &b| area2(&pts, &rings[a]).abs().total_cmp(&area2(&pts, &rings[b]).abs())).unwrap_or(0);
        let outer = rings[oi].clone();
        let holes: Vec<Vec<usize>> = rings.iter().enumerate().filter(|(i, _)| *i != oi).map(|(_, r)| r.clone()).collect();
        let poly = bridge(&pts, outer, holes);
        let curved = !matches!(uf.surf, SurfGeom::Plane(_));
        let eval = |p: Vec2| {
            let u = if flip { -p.x } else { p.x };
            let d = uf.derivs(u, p.y);
            let n = d.su.cross(d.sv).unit().map(|n| if uf.sense { n } else { -n });
            (d.p, n)
        };
        let mut xyz: Vec<(Point3, Option<Vec3>)> = pts.iter().map(|&p| eval(p)).collect();
        for (i, &g) in gid.iter().enumerate() {
            xyz[i].0 = m.pos[g as usize];
        }
        let mut tris = ears(&pts, &xyz.iter().map(|x| x.0).collect::<Vec<_>>(), poly, eps);

        if curved {
            // Each undirected edge and the triangles beside it.
            let key = |a: usize, b: usize| (a.min(b), a.max(b));
            let mut beside: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (i, t) in tris.iter().enumerate() {
                for k in 0..3 {
                    beside.entry(key(t[k], t[(k + 1) % 3])).or_default().push(i);
                }
            }
            // Only triangles made or changed since they were last looked at are looked at again.
            let mut fresh: Vec<bool> = vec![true; tris.len()];
            // The boundary's edges as pairs of points in space.
            let rim: std::collections::HashSet<(u32, u32)> = rings.iter().flat_map(|r| (0..r.len()).map(|k| (gid[r[k]], gid[r[(k + 1) % r.len()]]))).map(|(a, b)| (a.min(b), a.max(b))).collect();
            let sing = |p: Vec2| {
                let p = if flip { crate::basics::v2(-p.x, p.y) } else { p };
                let d = uf.derivs(p.x, p.y);
                d.su.cross(d.sv).norm() <= 1e-8 * d.su.norm2().max(d.sv.norm2())
            };
            for _pass in 0..60 {
                // Each triangle too far from the surface, or turning too much, has its longest
                // edge inside the face split.
                // How far a point of a triangle is from the surface (its nearest point on it).
                let nurbs = matches!(uf.surf, SurfGeom::Nurbs(_));
                let off = |p: Point3| {
                    let (u, v) = uf.surf.uv(p, tol);
                    (uf.surf.surface().point(u, v) - p).norm()
                };
                // Off the surface at its middle.
                let singular = |a: usize| sing(pts[a]);
                let dev = |a: usize, b: usize| {
                    let m = (xyz[a].0 + xyz[b].0) * 0.5;
                    if nurbs {
                        // No closed-form nearest point: the middle in (u, v) instead.
                        return (eval((pts[a] + pts[b]) * 0.5).0 - m).norm();
                    }
                    let d3 = off(m);
                    // An edge joining a seam's two sides (the same points in space as an edge of
                    // the boundary, or one point twice) is split whatever its length.
                    let (ga, gb) = (gid[a], gid[b]);
                    let inner = beside.get(&key(a, b)).is_some_and(|v| v.len() == 2);
                    if inner && ga != u32::MAX && gb != u32::MAX && !(singular(a) && singular(b)) && (ga == gb || rim.contains(&(ga.min(gb), ga.max(gb)))) {
                        return f64::INFINITY;
                    }
                    d3
                };
                let turn = |a: usize, b: usize| match (xyz[a].1, xyz[b].1) {
                    (Some(x), Some(y)) => x.angle(y),
                    _ => 0.0,
                };
                let mut bad: Vec<usize> = vec![];
                fresh.resize(tris.len(), true);
                for (ti, t) in tris.iter().enumerate() {
                    if !fresh[ti] {
                        continue;
                    }
                    fresh[ti] = false;
                    let [a, b, c] = *t;
                    let cen = (xyz[a].0 + xyz[b].0 + xyz[c].0) / 3.0;
                    let cdev = if nurbs { (eval((pts[a] + pts[b] + pts[c]) / 3.0).0 - cen).norm() } else { off(cen) };
                    if cdev > chord || [(a, b), (b, c), (c, a)].iter().any(|&(p, q)| dev(p, q) > chord || turn(p, q) > angle) {
                        bad.push(ti);
                    }
                }
                if bad.is_empty() || tris.len() > 400_000 {
                    break;
                }
                // Each bad triangle's longest inner edge is split (with the triangle beyond it).
                let mut marked: std::collections::BTreeSet<(usize, usize)> = Default::default();
                for t in bad {
                    if let Some(e) = longest_inner(tris[t], &beside, &|a, b| edge_len(&pts, &xyz, &eval, &sing, a, b)) {
                        marked.insert(e);
                    }
                }
                for e in marked {
                    if beside.get(&e).is_some_and(|v| v.len() == 2) {
                        split(e, &mut tris, &mut beside, &mut pts, &mut xyz, &mut gid, &mut fresh, &eval);
                    }
                }
            }
        }
        for g in gid.iter_mut().enumerate() {
            if *g.1 == u32::MAX {
                *g.1 = m.pos.len() as u32;
                m.pos.push(xyz[g.0].0);
            }
        }
        for t in tris {
            let g = t.map(|i| gid[i]);
            let c = t;
            if g[0] == g[1] || g[1] == g[2] || g[2] == g[0] {
                continue;
            }
            let face_n = {
                let [a, b, cc] = g.map(|i| m.pos[i as usize]);
                (b - a).cross(cc - a).unit().unwrap_or(Vec3::Z)
            };
            m.tris.push(g);
            m.face.push(f);
            m.normals.push(c.map(|i| xyz[i].1.unwrap_or(face_n)));
        }
    }
}

#[cfg(test)]
mod ear_tests {
    use super::*;
    #[test]
    fn a_convex_polygon_is_cut_into_n_minus_2_triangles_covering_it() {
        let n = 222;
        let pts: Vec<Vec2> = (0..n).map(|i| { let t = 2.0 * std::f64::consts::PI * i as f64 / n as f64; crate::basics::v2(t.cos(), t.sin()) }).collect();
        let xyz: Vec<Point3> = pts.iter().map(|p| crate::basics::v3(p.x, p.y, 0.0)).collect();
        let tris = ears(&pts, &xyz, (0..n).collect(), 1e-14);
        let ta: f64 = tris.iter().map(|t| cross(pts[t[0]], pts[t[1]], pts[t[2]]) / 2.0).sum();
        assert_eq!(tris.len(), n - 2);
        assert!((ta - area2(&pts, &(0..n).collect::<Vec<_>>()) / 2.0).abs() < 1e-12);
    }
}
