//! The closed regions a sketch makes (what Extrude, Revolve and 2D part outlines use): the curves
//! (construction left out) are cut where they cross, ends closer than the tolerance are one
//! vertex, dangling pieces are pruned, and the faces of the planar graph are traced by turning
//! as far right as possible at each vertex (each half-edge keeps its face on the left). A face
//! traced anticlockwise is a region; a clockwise one is the outside of a connected group of
//! curves, which is a hole of the smallest region of another group that contains it. A region
//! inside an odd number of other regions is itself a hole (not material). Areas are exact:
//! ½∮ x dy − y dx over lines, arcs and elliptic arcs in closed form.
//!
//! M. de Berg et al., *Computational Geometry* (3rd ed., 2008), §2.2: the doubly connected edge
//! list and tracing its faces.

use super::geom2::{intersect, seg_of, Seg};
use super::Sketch;
use crate::basics::Vec2;

/// A region: its outer loop and holes as points, the curves (by index) its outer loop runs
/// along, its area and whether it is material.
#[derive(Clone, Debug)]
pub struct Region {
    pub outer: Vec<Vec2>,
    pub holes: Vec<Vec<Vec2>>,
    pub area: f64,
    pub material: bool,
    pub curves: Vec<usize>,
    /// The loops exactly, outer first (anticlockwise) then the holes (clockwise), each as its
    /// pieces in order: what a prism or a solid of revolution is built from.
    pub loops: Vec<Vec<LoopPiece>>,
}

/// A piece of a region's loop: the part of curve `curve` (`seg`) from parameter `t0` to `t1`
/// (t0 < t1), run forwards (t0 to t1) or backwards.
#[derive(Clone, Debug)]
pub struct LoopPiece {
    pub seg: Seg,
    pub t0: f64,
    pub t1: f64,
    pub forward: bool,
    pub curve: usize,
}

impl LoopPiece {
    /// Where the piece starts and ends as it is run.
    pub fn ends(&self) -> (Vec2, Vec2) {
        let (a, b) = (self.seg.point(self.t0), self.seg.point(self.t1));
        if self.forward { (a, b) } else { (b, a) }
    }
}

struct Piece {
    seg: Seg,
    t0: f64,
    t1: f64,
    curve: usize,
    v0: usize,
    v1: usize,
}

struct Cycle {
    /// (piece, forward).
    edges: Vec<(usize, bool)>,
    area: f64,
    group: usize,
    poly: Vec<Vec2>,
}

fn angle(v: Vec2) -> f64 {
    v.y.atan2(v.x)
}

/// The closed regions of a sketch.
pub fn regions(sk: &Sketch) -> Vec<Region> {
    let size = sk.size();
    let eps = 1e-7 * size;
    let segs: Vec<(usize, Seg)> = sk.alive().filter(|(_, c)| !c.construction).filter_map(|(i, _)| seg_of(sk, i).map(|s| (i, s))).collect();
    // Cut each curve where any other meets it.
    let mut cuts: Vec<Vec<f64>> = segs.iter().map(|(_, s)| vec![s.range().0, s.range().1]).collect();
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            for (ta, tb) in intersect(&segs[i].1, &segs[j].1, eps) {
                cuts[i].push(ta);
                cuts[j].push(tb);
            }
            // Lines along one another: each is cut where the other ends.
            if let (Seg::Line { a: p, b: q }, Seg::Line { a: r, b: t }) = (&segs[i].1, &segs[j].1) {
                let on = |a: Vec2, b: Vec2, x: Vec2| {
                    let d = b - a;
                    let l = d.norm();
                    (l > 0.0 && (d.cross(x - a) / l).abs() <= eps).then(|| (x - a).dot(d) / (l * l)).filter(|t| *t > 0.0 && *t < 1.0)
                };
                if on(*p, *q, *r).is_some() || on(*p, *q, *t).is_some() || on(*r, *t, *p).is_some() || on(*r, *t, *q).is_some() {
                    let collinear = ((*q - *p).cross(*r - *p)).abs() <= eps * (*q - *p).norm() && ((*q - *p).cross(*t - *p)).abs() <= eps * (*q - *p).norm();
                    if collinear {
                        cuts[i].extend([on(*p, *q, *r), on(*p, *q, *t)].into_iter().flatten());
                        cuts[j].extend([on(*r, *t, *p), on(*r, *t, *q)].into_iter().flatten());
                    }
                }
            }
        }
    }
    let mut verts: Vec<Vec2> = vec![];
    let mut vert = |p: Vec2| -> usize {
        if let Some(k) = verts.iter().position(|q| (*q - p).norm() <= eps * 10.0) {
            return k;
        }
        verts.push(p);
        verts.len() - 1
    };
    let mut pieces: Vec<Piece> = vec![];
    for (k, (ci, s)) in segs.iter().enumerate() {
        let (r0, r1) = s.range();
        let mut ts = cuts[k].clone();
        ts.sort_by(f64::total_cmp);
        let speed = |t: f64| s.deriv(t).norm().max(1e-300);
        ts.dedup_by(|a, b| (*a - *b).abs() * speed(*a) <= eps);
        if s.full() {
            // A closed curve: its cuts go round; with none it is cut once at its start.
            ts.retain(|&t| t < r1 - eps / speed(t));
            if ts.is_empty() {
                ts.push(r0);
            }
            let first = ts[0];
            ts.push(first + (r1 - r0));
            let one = ts.len() == 2;
            for w in ts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let pa = s.point(a);
                let v0 = vert(pa);
                let v1 = if one { v0 } else { vert(s.point(b)) };
                pieces.push(Piece { seg: s.clone(), t0: a, t1: b, curve: *ci, v0, v1 });
            }
        } else {
            for w in ts.windows(2) {
                if (w[1] - w[0]) * speed(w[0]) <= eps {
                    continue;
                }
                let (v0, v1) = (vert(s.point(w[0])), vert(s.point(w[1])));
                pieces.push(Piece { seg: s.clone(), t0: w[0], t1: w[1], curve: *ci, v0, v1 });
            }
        }
    }
    // A full closed curve alone is one piece from a vertex to itself: give it a second vertex
    // half way round, so it traces like any loop.
    let mut more = vec![];
    for p in pieces.iter_mut() {
        if p.v0 == p.v1 {
            let m = 0.5 * (p.t0 + p.t1);
            let vm = vert(p.seg.point(m));
            more.push(Piece { seg: p.seg.clone(), t0: m, t1: p.t1, curve: p.curve, v0: vm, v1: p.v1 });
            p.t1 = m;
            p.v1 = vm;
        }
    }
    pieces.extend(more);
    // Pieces drawn twice (overlapping curves) count once.
    let mut keep = vec![true; pieces.len()];
    for i in 0..pieces.len() {
        for j in 0..i {
            if !keep[j] {
                continue;
            }
            let (a, b) = (&pieces[i], &pieces[j]);
            let same_ends = (a.v0 == b.v0 && a.v1 == b.v1) || (a.v0 == b.v1 && a.v1 == b.v0);
            if same_ends && (a.seg.point(0.5 * (a.t0 + a.t1)) - b.seg.point(0.5 * (b.t0 + b.t1))).norm() <= eps * 10.0 {
                keep[i] = false;
                break;
            }
        }
    }
    let mut k = 0;
    pieces.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    // Prune dangling pieces (a vertex with one piece) until none are left.
    let mut alive = vec![true; pieces.len()];
    loop {
        let mut deg = vec![0usize; verts.len()];
        for (k, p) in pieces.iter().enumerate() {
            if alive[k] {
                deg[p.v0] += 1;
                deg[p.v1] += 1;
            }
        }
        let mut changed = false;
        for (k, p) in pieces.iter().enumerate() {
            if alive[k] && (deg[p.v0] < 2 || deg[p.v1] < 2) {
                alive[k] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Half-edges h = 2k (forward) and 2k + 1 (backward); at each vertex sorted anticlockwise by
    // the direction they leave in (ties, as at a tangent join, by their curvature).
    let leave = |h: usize| -> (usize, f64, f64) {
        let p = &pieces[h / 2];
        let fwd = h.is_multiple_of(2);
        let t = if fwd { p.t0 } else { p.t1 };
        let mut d = p.seg.deriv(t);
        if !fwd {
            d = -d;
        }
        let (dt, sp) = ((p.t1 - p.t0) * 1e-5, d.norm().max(1e-300));
        let d2 = (p.seg.deriv(t + dt) - p.seg.deriv(t - dt)) / (2.0 * dt);
        let k = d.cross(d2) / (sp * sp * sp);
        (if fwd { p.v0 } else { p.v1 }, angle(d), k)
    };
    let mut out_of: Vec<Vec<usize>> = vec![vec![]; verts.len()];
    for (k, _) in pieces.iter().enumerate().filter(|(k, _)| alive[*k]) {
        for h in [2 * k, 2 * k + 1] {
            out_of[leave(h).0].push(h);
        }
    }
    for list in out_of.iter_mut() {
        list.sort_by(|&a, &b| {
            let ((_, aa, ka), (_, ab, kb)) = (leave(a), leave(b));
            if (aa - ab).abs() > 1e-9 { aa.total_cmp(&ab) } else { ka.total_cmp(&kb) }
        });
    }
    let head = |h: usize| if h.is_multiple_of(2) { pieces[h / 2].v1 } else { pieces[h / 2].v0 };
    let mut used = vec![false; pieces.len() * 2];
    let mut cycles: Vec<Cycle> = vec![];
    for (k, _) in pieces.iter().enumerate().filter(|(k, _)| alive[*k]) {
        for start in [2 * k, 2 * k + 1] {
            if used[start] {
                continue;
            }
            let mut edges = vec![];
            let mut h = start;
            let ok;
            loop {
                if used[h] {
                    ok = h == start;
                    break;
                }
                used[h] = true;
                edges.push((h / 2, h % 2 == 0));
                let v = head(h);
                let twin = h ^ 1;
                let list = &out_of[v];
                let Some(pos) = list.iter().position(|&x| x == twin) else {
                    ok = false;
                    break;
                };
                h = list[(pos + list.len() - 1) % list.len()];
                if edges.len() > 4 * pieces.len() + 4 {
                    ok = false;
                    break;
                }
            }
            if !ok || edges.is_empty() {
                continue;
            }
            let mut area = 0.0;
            let mut poly = vec![];
            for &(pi, fwd) in &edges {
                let p = &pieces[pi];
                let (a, b) = if fwd { (p.t0, p.t1) } else { (p.t1, p.t0) };
                area += p.seg.area_term(a, b);
                let mut s = p.seg.sample(a, b, 0.12);
                s.pop();
                poly.extend(s);
            }
            cycles.push(Cycle { edges, area, group: usize::MAX, poly });
        }
    }
    // Connected groups (by shared vertices).
    let mut group_of_vertex = vec![usize::MAX; verts.len()];
    let mut ng = 0;
    for s in 0..verts.len() {
        if group_of_vertex[s] != usize::MAX || out_of[s].is_empty() {
            continue;
        }
        let mut stack = vec![s];
        group_of_vertex[s] = ng;
        while let Some(v) = stack.pop() {
            for &h in &out_of[v] {
                let w = head(h);
                if group_of_vertex[w] == usize::MAX {
                    group_of_vertex[w] = ng;
                    stack.push(w);
                }
            }
        }
        ng += 1;
    }
    for c in cycles.iter_mut() {
        let p = &pieces[c.edges[0].0];
        c.group = group_of_vertex[p.v0];
    }
    let faces: Vec<usize> = (0..cycles.len()).filter(|&i| cycles[i].area > eps * eps).collect();
    let outsides: Vec<usize> = (0..cycles.len()).filter(|&i| cycles[i].area < -eps * eps).collect();
    let inside = |f: usize, p: Vec2| point_in(&cycles[f].poly, p);
    // Each group's outside goes to the smallest face of another group around it.
    let mut holes: Vec<Vec<usize>> = vec![vec![]; cycles.len()];
    for &o in &outsides {
        let p = cycles[o].poly[0];
        let host = faces.iter().copied().filter(|&f| cycles[f].group != cycles[o].group && inside(f, p)).min_by(|&a, &b| cycles[a].area.total_cmp(&cycles[b].area));
        if let Some(f) = host {
            holes[f].push(o);
        }
    }
    faces
        .iter()
        .map(|&f| {
            let c = &cycles[f];
            let p = c.poly[0];
            let depth = faces.iter().filter(|&&g| cycles[g].group != c.group && inside(g, p)).count();
            let mut curves: Vec<usize> = c.edges.iter().map(|e| pieces[e.0].curve).collect();
            curves.dedup();
            let exact = |cy: &Cycle| -> Vec<LoopPiece> { cy.edges.iter().map(|&(pi, forward)| { let p = &pieces[pi]; LoopPiece { seg: p.seg.clone(), t0: p.t0, t1: p.t1, forward, curve: p.curve } }).collect() };
            let mut loops = vec![exact(c)];
            loops.extend(holes[f].iter().map(|&h| exact(&cycles[h])));
            Region {
                outer: c.poly.clone(),
                holes: holes[f].iter().map(|&h| cycles[h].poly.clone()).collect(),
                area: c.area + holes[f].iter().map(|&h| cycles[h].area).sum::<f64>(),
                material: depth % 2 == 0,
                curves,
                loops,
            }
        })
        .collect()
}

/// Whether p is inside a polygon (crossing number).
pub fn point_in(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x > p.x {
                inside = !inside;
            }
        }
    }
    inside
}
