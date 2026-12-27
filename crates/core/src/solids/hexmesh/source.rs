//! The source face's quadrilaterals (0.11.4): one mapped patch for a four-sided face (2D
//! transfinite interpolation), or the face split into mapped patches where it can be split
//! cleanly (submapping, after Whiteley, Mitchell et al., "Two-and-a-half dimensional mesh
//! generation by submapping", 5th International Meshing Roundtable, 1996):
//!
//! - **Rectilinear** (a flat face whose straight edges all meet at right angles, with holes of
//!   the same kind, such as an L, a T or a frame): the lines through every corner cut it into
//!   rectangles, one count per column and per row, so neighbours share their sides.
//! - **Disc** (one circle): a square in the middle and four mapped patches round it (an O-grid,
//!   or butterfly).
//! - **Ring** (two concentric circles): one patch round the ring.
//! - **Plate with a round hole** (four corners outside, one circle inside): four patches, each
//!   between one side and the arc of the hole facing it (an O-grid round the hole).
//!
//! Anything else is refused with the reason; no general quadrilateral mesher is used.

use super::geom::{cross, dist, dot, lerp, mul, newell, sub, unit, add, Topo, P};
use super::intervals::Problem;
use super::tfi::tfi2;
use std::collections::HashMap;

/// How a face is cut into patches, before the counts are known.
#[derive(Clone, Debug)]
pub enum Plan {
    Tfi { sides: [Vec<(usize, bool)>; 4] },
    Grid { o: P, e1: P, e2: P, us: Vec<f64>, vs: Vec<f64>, cells: Vec<(usize, usize)>, cols: Vec<usize>, rows: Vec<usize>, along: Vec<(usize, bool, f64, f64, f64)> },
    Disc { lp: Vec<(usize, bool)>, c: P, r: f64, m: usize, rad: usize },
    Ring { outer: Vec<(usize, bool)>, inner: Vec<(usize, bool)>, c: P, rad: usize },
    Holed { sides: [Vec<(usize, bool)>; 4], hole: usize, c: P, splits: Vec<f64>, pieces: Vec<usize>, side_pieces: Vec<Vec<usize>>, ccw: bool, rad: usize },
}

impl Plan {
    pub fn name(&self) -> &'static str {
        match self {
            Plan::Tfi { .. } => "one mapped patch",
            Plan::Grid { .. } => "rectangles (submapped)",
            Plan::Disc { .. } => "a square and four patches round it",
            Plan::Ring { .. } => "one patch round the ring",
            Plan::Holed { .. } => "four patches round the hole",
        }
    }
}

/// The face's quadrilaterals: points, patches as grids of point indices (`n0 + 1` by `n1 + 1`,
/// index a + (n0 + 1) b), and the points along each of its edges in the edge's own direction.
#[derive(Clone, Debug, Default)]
pub struct Quads {
    pub pts: Vec<P>,
    pub patches: Vec<(usize, usize, Vec<usize>)>,
    pub edge_nodes: Vec<(usize, Vec<usize>)>,
}

/// Points merged where they coincide (within a tolerance), so patches share their sides.
pub struct Pool {
    pub pts: Vec<P>,
    cells: HashMap<[i64; 3], Vec<usize>>,
    tol: f64,
}

impl Pool {
    pub fn new(tol: f64) -> Pool {
        Pool { pts: vec![], cells: HashMap::new(), tol }
    }
    fn key(&self, p: P) -> [i64; 3] {
        p.map(|v| (v / (4.0 * self.tol)).floor() as i64)
    }
    pub fn find(&self, p: P) -> Option<usize> {
        let k = self.key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(v) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        if let Some(&i) = v.iter().find(|&&i| dist(self.pts[i], p) <= self.tol) {
                            return Some(i);
                        }
                    }
                }
            }
        }
        None
    }
    pub fn id(&mut self, p: P) -> usize {
        if let Some(i) = self.find(p) {
            return i;
        }
        self.pts.push(p);
        let i = self.pts.len() - 1;
        let k = self.key(p);
        self.cells.entry(k).or_default().push(i);
        i
    }
}

/// The turn at the start of each use of a loop (radians, positive where the region turns
/// left about `n`, as at a convex corner of a counter-clockwise outer loop).
pub fn turns(t: &Topo, lp: &[(usize, bool)], n: P) -> Vec<f64> {
    let d = 1e-5;
    (0..lp.len())
        .map(|i| {
            let prev = lp[(i + lp.len() - 1) % lp.len()];
            let tin = unit(sub(t.at(prev, 1.0), t.at(prev, 1.0 - d)));
            let tout = unit(sub(t.at(lp[i], d), t.at(lp[i], 0.0)));
            dot(cross(tin, tout), n).atan2(dot(tin, tout))
        })
        .collect()
}

/// The unit normal a face's outer loop runs counter-clockwise about.
pub fn face_normal(t: &Topo, f: usize) -> P {
    unit(newell(&t.loop_points(&t.faces[f].loops[0], 16)))
}

const CORNER: f64 = std::f64::consts::FRAC_PI_6; // 30°: smoother joins are not corners

/// The sides of a loop between its corners (uses from one corner to the next), or None.
fn sides_of(lp: &[(usize, bool)], corners: &[usize]) -> Vec<Vec<(usize, bool)>> {
    let k = corners.len();
    (0..k)
        .map(|j| {
            let (a, b) = (corners[j], corners[(j + 1) % k]);
            let mut v = vec![];
            let mut i = a;
            loop {
                v.push(lp[i]);
                i = (i + 1) % lp.len();
                if i == b {
                    break;
                }
            }
            v
        })
        .collect()
}

/// The circle every edge of a loop lies on, if they all lie on one: centre and radius.
fn one_circle(t: &Topo, lp: &[(usize, bool)]) -> Option<(P, f64)> {
    let mut first: Option<(P, f64)> = None;
    let tol = 1e-7 * t.span();
    for &(e, _) in lp {
        let (c, _, r, _) = t.edges[e].curve.circle()?;
        match first {
            None => first = Some((c, r)),
            Some((c0, r0)) => {
                if dist(c, c0) > tol || (r - r0).abs() > tol {
                    return None;
                }
            }
        }
    }
    first
}

fn terms(uses: &[(usize, bool)], evar: &[usize]) -> Vec<(usize, i64)> {
    uses.iter().map(|&(e, _)| (evar[e], 1)).collect()
}

/// How face `f` is cut into patches, with its variables and equations added to `pb`
/// (`evar[e]` is edge e's variable; `size` the element size for targets).
pub fn plan(t: &Topo, f: usize, pb: &mut Problem, evar: &[usize], size: f64) -> Result<Plan, String> {
    let face = &t.faces[f];
    let fname = &face.name;
    let n = face_normal(t, f);
    let span = t.span();
    let corners: Vec<Vec<usize>> = face.loops.iter().map(|lp| turns(t, lp, n).iter().enumerate().filter(|(_, a)| a.abs() > CORNER).map(|(i, _)| i).collect()).collect();
    let planar = face.surf.is_plane();
    // Rectilinear: flat, straight edges along two directions at right angles, corners square.
    let rect = planar && {
        let e1 = unit(sub(t.at(face.loops[0][0], 1.0), t.at(face.loops[0][0], 0.0)));
        let e2 = cross(n, e1);
        face.loops.iter().all(|lp| {
            lp.iter().all(|&(e, _)| matches!(t.edges[e].curve, super::geom::Curve::Line { .. }) && {
                let d = unit(sub(t.edges[e].curve.at(1.0), t.edges[e].curve.at(0.0)));
                dot(d, e1).abs() > 1.0 - 1e-9 || dot(d, e2).abs() > 1.0 - 1e-9
            }) && turns(t, lp, n).iter().all(|a| a.abs() < 1e-6 || (a.abs() - std::f64::consts::FRAC_PI_2).abs() < 1e-6)
        })
    };
    let nl = face.loops.len();
    if nl == 1 && corners[0].len() == 4 {
        let s = sides_of(&face.loops[0], &corners[0]);
        let sides: [Vec<(usize, bool)>; 4] = [s[0].clone(), s[1].clone(), s[2].clone(), s[3].clone()];
        pb.equal(&terms(&sides[0], evar), &terms(&sides[2], evar), format!("opposite sides of {fname}"));
        pb.equal(&terms(&sides[1], evar), &terms(&sides[3], evar), format!("opposite sides of {fname}"));
        return Ok(Plan::Tfi { sides });
    }
    if rect {
        let lp0 = &face.loops[0];
        let o = t.verts[t.start(lp0[0])];
        let e1 = unit(sub(t.at(lp0[0], 1.0), t.at(lp0[0], 0.0)));
        let e2 = cross(n, e1);
        let tol = 1e-9 * span;
        let uv = |p: P| [dot(sub(p, o), e1), dot(sub(p, o), e2)];
        let mut us: Vec<f64> = vec![];
        let mut vs: Vec<f64> = vec![];
        for lp in &face.loops {
            for &u in lp {
                let q = uv(t.verts[t.start(u)]);
                us.push(q[0]);
                vs.push(q[1]);
            }
        }
        let uniq = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v.dedup_by(|a, b| (*a - *b).abs() <= tol);
        };
        uniq(&mut us);
        uniq(&mut vs);
        let polys: Vec<Vec<[f64; 2]>> = face.loops.iter().map(|lp| lp.iter().map(|&u| uv(t.verts[t.start(u)])).collect()).collect();
        let inside = |p: [f64; 2]| {
            let mut c = false;
            for poly in &polys {
                for i in 0..poly.len() {
                    let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                    if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                        c = !c;
                    }
                }
            }
            c
        };
        let mut cells = vec![];
        for j in 0..vs.len() - 1 {
            for i in 0..us.len() - 1 {
                if inside([(us[i] + us[i + 1]) / 2.0, (vs[j] + vs[j + 1]) / 2.0]) {
                    cells.push((i, j));
                }
            }
        }
        let cols: Vec<usize> = (0..us.len() - 1).map(|i| pb.var(format!("a column of {fname}"), (us[i + 1] - us[i]) / size)).collect();
        let rows: Vec<usize> = (0..vs.len() - 1).map(|j| pb.var(format!("a row of {fname}"), (vs[j + 1] - vs[j]) / size)).collect();
        let at = |v: &[f64], x: f64| v.iter().position(|&y| (y - x).abs() <= tol).unwrap_or(0);
        let mut along = vec![];
        for lp in &face.loops {
            for &(e, _) in lp {
                let (a, b) = (uv(t.verts[t.edges[e].v[0]]), uv(t.verts[t.edges[e].v[1]]));
                if (a[1] - b[1]).abs() <= tol {
                    // Along e1: its columns.
                    let (i0, i1) = (at(&us, a[0].min(b[0])), at(&us, a[0].max(b[0])));
                    let cs: Vec<(usize, i64)> = (i0..i1).map(|i| (cols[i], 1)).collect();
                    pb.equal(&[(evar[e], 1)], &cs, format!("{} cut into rectangles", fname));
                    along.push((e, true, a[0], b[0], a[1]));
                } else {
                    let (j0, j1) = (at(&vs, a[1].min(b[1])), at(&vs, a[1].max(b[1])));
                    let rs: Vec<(usize, i64)> = (j0..j1).map(|j| (rows[j], 1)).collect();
                    pb.equal(&[(evar[e], 1)], &rs, format!("{} cut into rectangles", fname));
                    along.push((e, false, a[1], b[1], a[0]));
                }
            }
        }
        return Ok(Plan::Grid { o, e1, e2, us, vs, cells, cols, rows, along });
    }
    if planar && nl == 1 && corners[0].is_empty() {
        if let Some((c, r)) = one_circle(t, &face.loops[0]) {
            let lp = face.loops[0].clone();
            let m = pb.var(format!("a quarter of {fname}"), std::f64::consts::FRAC_PI_2 * r / size);
            let rad = pb.var(format!("across the rim of {fname}"), 0.5 * r / size);
            pb.equal(&terms(&lp, evar), &[(m, 4)], format!("the circle of {fname} in four equal quarters (round a square in the middle)"));
            return Ok(Plan::Disc { lp, c, r, m, rad });
        }
    }
    if planar && nl == 2 && corners[0].is_empty() && corners[1].is_empty() {
        if let (Some((c1, r1)), Some((c2, r2))) = (one_circle(t, &face.loops[0]), one_circle(t, &face.loops[1])) {
            if dist(c1, c2) <= 1e-7 * span {
                let rad = pb.var(format!("across {fname}"), (r1 - r2).abs() / size);
                pb.equal(&terms(&face.loops[0], evar), &terms(&face.loops[1], evar), format!("the two circles of {fname}, mapped round the ring"));
                let (outer, inner) = if r1 >= r2 { (face.loops[0].clone(), face.loops[1].clone()) } else { (face.loops[1].clone(), face.loops[0].clone()) };
                return Ok(Plan::Ring { outer, inner, c: c1, rad });
            }
            return Err(format!("{fname} is a ring whose circles are not concentric: it cannot be mapped round."));
        }
    }
    if planar && nl == 2 && corners[0].len() == 4 && face.loops[1].len() == 1 {
        let (he, _) = face.loops[1][0];
        let hc = &t.edges[he];
        if let (Some((c, ax, r, ang)), true) = (hc.curve.circle(), hc.v[0] == hc.v[1]) {
            if (ang - std::f64::consts::TAU).abs() < 1e-6 {
                let s = sides_of(&face.loops[0], &corners[0]);
                let sides: [Vec<(usize, bool)>; 4] = [s[0].clone(), s[1].clone(), s[2].clone(), s[3].clone()];
                let ccw = dot(ax, n) > 0.0;
                // Split the hole at its vertex and towards each corner.
                let cf: Vec<f64> = (0..4).map(|k| hc.curve.arc_frac(t.verts[t.start(sides[k][0])]).unwrap_or(0.0)).collect();
                let mut splits: Vec<f64> = cf.iter().map(|&x| if (1.0 - x) < 1e-6 { 0.0 } else { x }).collect();
                splits.push(0.0);
                splits.sort_by(|a, b| a.total_cmp(b));
                splits.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                let np = splits.len();
                let pieces: Vec<usize> = (0..np).map(|i| {
                    let (a, b) = (splits[i], if i + 1 < np { splits[i + 1] } else { 1.0 });
                    pb.var(format!("a piece of the hole in {fname}"), (b - a) * std::f64::consts::TAU * r / size)
                }).collect();
                pb.equal(&[(evar[he], 1)], &pieces.iter().map(|&p| (p, 1)).collect::<Vec<_>>(), format!("the hole of {fname} in pieces"));
                let idx = |x: f64| splits.iter().position(|&s| (s - x).abs() < 1e-6 || (s == 0.0 && (1.0 - x) < 1e-6)).unwrap_or(0);
                let mut side_pieces = vec![];
                for k in 0..4 {
                    let (a, b) = (idx(cf[k]), idx(cf[(k + 1) % 4]));
                    // Counter-clockwise from corner k to k + 1: forward in the hole's parameter if it runs that way.
                    let (from, to) = if ccw { (a, b) } else { (b, a) };
                    let mut ps = vec![];
                    let mut i = from;
                    loop {
                        ps.push(pieces[i]);
                        i = (i + 1) % np;
                        if i == to {
                            break;
                        }
                    }
                    pb.equal(&terms(&sides[k], evar), &ps.iter().map(|&p| (p, 1)).collect::<Vec<_>>(), format!("a side of {fname} and the arc of the hole facing it"));
                    side_pieces.push(ps);
                }
                let reach = (0..4).map(|k| dist(t.verts[t.start(sides[k][0])], c)).sum::<f64>() / 4.0 - r;
                let rad = pb.var(format!("from the hole of {fname} out"), 0.6 * reach / size);
                return Ok(Plan::Holed { sides, hole: he, c, splits, pieces, side_pieces, ccw, rad });
            }
        }
    }
    let k = corners[0].len();
    Err(if nl == 1 {
        format!("{fname} has {k} corner{} and is not a rectangle-cornered outline, a disc, a ring or a plate with one round hole, so it cannot be cut into mapped patches", if k == 1 { "" } else { "s" })
    } else {
        format!("{fname} has {} holes of a kind that cannot be cut into mapped patches (a rectangle-cornered outline with rectangle-cornered holes, a ring, or four sides round one round hole can)", nl - 1)
    })
}

/// Points along a use of an edge, `nf` steps evenly by length, in the use's direction.
pub fn use_pts(t: &Topo, u: (usize, bool), nf: usize) -> Vec<P> {
    (0..=nf).map(|i| t.at(u, i as f64 / nf as f64)).collect()
}

/// Points along uses one after another (each `q` × its count steps), the joins once.
fn chain(t: &Topo, uses: &[(usize, bool)], counts: &[u32], q: usize) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for &u in uses {
        let p = use_pts(t, u, q * counts[u.0] as usize);
        if out.is_empty() {
            out.extend(p);
        } else {
            out.extend(&p[1..]);
        }
    }
    out
}

/// The quadrilaterals of face `f` by its plan, with the counts (`counts[var]`) and `q` points
/// per element side (1: corners only; 2: mid-side points too).
pub fn build(t: &Topo, f: usize, plan: &Plan, counts: &[u32], q: usize) -> Result<Quads, String> {
    let face = &t.faces[f];
    let surf = &face.surf;
    let mut pool = Pool::new(1e-9 * t.span());
    let mut patches = vec![];
    let mut edge_pts: Vec<(usize, Vec<P>)> = vec![];
    let mut add_patch = |pool: &mut Pool, g: super::tfi::Grid, project: bool| {
        let ids: Vec<usize> = (0..g.p.len())
            .map(|i| {
                let (a, b) = (i % (g.n0 + 1), i / (g.n0 + 1));
                let on_side = a == 0 || b == 0 || a == g.n0 || b == g.n1;
                pool.id(if project && !on_side { surf.project(g.p[i]) } else { g.p[i] })
            })
            .collect();
        patches.push((g.n0, g.n1, ids));
    };
    let edge_of_use = |t: &Topo, u: (usize, bool), nf: usize| -> (usize, Vec<P>) {
        let mut p = use_pts(t, u, nf);
        if !u.1 {
            p.reverse();
        }
        (u.0, p)
    };
    match plan {
        Plan::Tfi { sides } => {
            let s: Vec<Vec<P>> = sides.iter().map(|sd| chain(t, sd, counts, q)).collect();
            let rev = |v: &Vec<P>| v.iter().rev().copied().collect::<Vec<P>>();
            add_patch(&mut pool, tfi2(&s[0], &s[1], &rev(&s[2]), &rev(&s[3])), true);
            for sd in sides {
                for &u in sd {
                    edge_pts.push(edge_of_use(t, u, q * counts[u.0] as usize));
                }
            }
        }
        Plan::Grid { o, e1, e2, us, vs, cells, cols, rows, along } => {
            // The fine lattice: each column and row cut evenly into q × its count.
            let fine = |lines: &[f64], vars: &[usize]| -> (Vec<f64>, Vec<usize>) {
                let mut v = vec![lines[0]];
                let mut start = vec![0];
                for i in 0..lines.len() - 1 {
                    let nf = q * counts[vars[i]] as usize;
                    for k in 1..=nf {
                        v.push(lines[i] + (lines[i + 1] - lines[i]) * k as f64 / nf as f64);
                    }
                    start.push(v.len() - 1);
                }
                (v, start)
            };
            let (fu, su) = fine(us, cols);
            let (fv, sv) = fine(vs, rows);
            let pt = |a: usize, b: usize| add(*o, add(mul(*e1, fu[a]), mul(*e2, fv[b])));
            for &(i, j) in cells {
                let (n0, n1) = (su[i + 1] - su[i], sv[j + 1] - sv[j]);
                let mut p = vec![];
                for b in 0..=n1 {
                    for a in 0..=n0 {
                        p.push(pt(su[i] + a, sv[j] + b));
                    }
                }
                add_patch(&mut pool, super::tfi::Grid { n0, n1, p }, false);
            }
            let tol = 1e-9 * t.span();
            let at = |v: &[f64], x: f64| v.iter().position(|&y| (y - x).abs() <= tol).unwrap_or(0);
            for &(e, on_u, a, b, other) in along {
                let pts: Vec<P> = if on_u {
                    let (ia, ib, jb) = (su[at(us, a)], su[at(us, b)], sv[at(vs, other)]);
                    if ia <= ib { (ia..=ib).map(|x| pt(x, jb)).collect() } else { (ib..=ia).rev().map(|x| pt(x, jb)).collect() }
                } else {
                    let (ja, jb, ia) = (sv[at(vs, a)], sv[at(vs, b)], su[at(us, other)]);
                    if ja <= jb { (ja..=jb).map(|y| pt(ia, y)).collect() } else { (jb..=ja).rev().map(|y| pt(ia, y)).collect() }
                };
                edge_pts.push((e, pts));
            }
        }
        Plan::Disc { lp, c, r, m, rad } => {
            let mut b = chain(t, lp, counts, q);
            b.pop(); // closed: the last is the first
            let qm = q * counts[*m] as usize;
            let nr = q * counts[*rad] as usize;
            let rho = 0.5 * r;
            let corner = |k: usize| b[(k * qm) % b.len()];
            let inner = |k: usize| add(*c, mul(sub(corner(k), *c), rho / r));
            let line = |a: P, z: P, n: usize| (0..=n).map(|i| lerp(a, z, i as f64 / n as f64)).collect::<Vec<P>>();
            for k in 0..4 {
                let bottom: Vec<P> = (0..=qm).map(|i| b[(k * qm + i) % b.len()]).collect();
                let g = tfi2(&bottom, &line(corner(k + 1), inner(k + 1), nr), &line(inner(k), inner(k + 1), qm), &line(corner(k), inner(k), nr));
                add_patch(&mut pool, g, true);
            }
            let g = tfi2(&line(inner(0), inner(1), qm), &line(inner(1), inner(2), qm), &line(inner(3), inner(2), qm), &line(inner(0), inner(3), qm));
            add_patch(&mut pool, g, true);
            for &u in lp {
                edge_pts.push(edge_of_use(t, u, q * counts[u.0] as usize));
            }
        }
        Plan::Ring { outer, inner, c, rad } => {
            let n = super::source::face_normal(t, f);
            let mut o = chain(t, outer, counts, q);
            o.pop();
            let mut i = chain(t, inner, counts, q);
            i.pop();
            if o.len() != i.len() {
                return Err(format!("The two circles of {} have different counts.", face.name));
            }
            let turn = |v: &[P]| dot(cross(sub(v[0], *c), sub(v[1], *c)), n).signum();
            if turn(&o) != turn(&i) {
                let first = i[0];
                i.reverse();
                i.pop();
                i.insert(0, first);
            }
            // Start the inner circle at the point facing the outer one's first.
            let d0 = unit(sub(o[0], *c));
            let s = (0..i.len()).max_by(|&a, &b| dot(unit(sub(i[a], *c)), d0).total_cmp(&dot(unit(sub(i[b], *c)), d0))).unwrap_or(0);
            i.rotate_left(s);
            let nr = q * counts[*rad] as usize;
            let no = o.len();
            let mut p = vec![];
            for b in 0..=nr {
                for a in 0..=no {
                    p.push(surf.project(lerp(o[a % no], i[a % no], b as f64 / nr as f64)));
                }
            }
            add_patch(&mut pool, super::tfi::Grid { n0: no, n1: nr, p }, false);
            for &u in outer.iter().chain(inner.iter()) {
                edge_pts.push(edge_of_use(t, u, q * counts[u.0] as usize));
            }
        }
        Plan::Holed { sides, hole, c, splits, pieces, side_pieces, ccw, rad } => {
            let curve = &t.edges[*hole].curve;
            let np = splits.len();
            let piece_range = |i: usize| (splits[i], if i + 1 < np { splits[i + 1] } else { 1.0 });
            let nr = q * counts[*rad] as usize;
            let line = |a: P, z: P, n: usize| (0..=n).map(|i| lerp(a, z, i as f64 / n as f64)).collect::<Vec<P>>();
            for k in 0..4 {
                let bottom = chain(t, &sides[k], counts, q);
                // The hole's points from corner k's direction to corner k + 1's, counter-clockwise.
                let mut top: Vec<P> = vec![];
                let order: Vec<usize> = if *ccw { side_pieces[k].clone() } else { side_pieces[k].iter().rev().copied().collect() };
                for &pv in &order {
                    let i = pieces.iter().position(|&x| x == pv).unwrap_or(0);
                    let (a, b) = piece_range(i);
                    let nf = q * counts[pv] as usize;
                    let mut pts: Vec<P> = (0..=nf).map(|s| curve.at(a + (b - a) * s as f64 / nf as f64)).collect();
                    if !*ccw {
                        pts.reverse();
                    }
                    if top.is_empty() { top.extend(pts) } else { top.extend(&pts[1..]) }
                }
                if top.len() != bottom.len() {
                    return Err(format!("A side of {} and the arc of the hole facing it have different counts.", face.name));
                }
                let (c0, c1) = (bottom[0], bottom[bottom.len() - 1]);
                let (h0, h1) = (top[0], top[top.len() - 1]);
                let _ = c;
                add_patch(&mut pool, tfi2(&bottom, &line(c1, h1, nr), &top, &line(c0, h0, nr)), true);
                for &u in &sides[k] {
                    edge_pts.push(edge_of_use(t, u, q * counts[u.0] as usize));
                }
            }
            // The hole's points in its own direction, piece after piece.
            let mut hp: Vec<P> = vec![];
            for (i, &pv) in pieces.iter().enumerate() {
                let (a, b) = piece_range(i);
                let nf = q * counts[pv] as usize;
                let pts: Vec<P> = (0..=nf).map(|s| curve.at(a + (b - a) * s as f64 / nf as f64)).collect();
                if hp.is_empty() { hp.extend(pts) } else { hp.extend(&pts[1..]) }
            }
            edge_pts.push((*hole, hp));
        }
    }
    let mut edge_nodes = vec![];
    for (e, pts) in edge_pts {
        let ids: Option<Vec<usize>> = pts.iter().map(|p| pool.find(*p)).collect();
        let ids = ids.ok_or_else(|| format!("The quadrilaterals of {} do not meet its edges (an internal error of the mesher).", face.name))?;
        edge_nodes.push((e, ids));
    }
    Ok(Quads { pts: pool.pts, patches, edge_nodes })
}
