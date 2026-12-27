//! Datum Mesh's own hexahedral mesher (0.11.4): mapped and swept bricks for solids that can be
//! mapped onto a block or swept from one face to another, written from published methods:
//!
//! - transfinite interpolation in 2D and the 3D Boolean sum (`tfi`, Gordon and Hall 1973);
//! - interval assignment with exact integer feasibility (`intervals`, after Mitchell);
//! - source faces cut into mapped patches (`source`, submapping after Whiteley et al. 1996);
//! - sweeping, each layer placed by a weighted least-squares affine fit (`sweep`, Knupp 1998;
//!   Roca and Sarrate 2010), or exactly by the rotation of a revolved solid;
//! - every element's Jacobian checked at its corners and integration points.
//!
//! A solid is taken in this order: (1) a pair of faces, a source and a target, joined all round
//! by four-sided side faces is swept (a block whose source is one patch is filled by the 3D
//! Boolean sum instead of layer fits, and a solid whose side links are arcs about one axis is
//! turned exactly); (2) a solid of revolution with no end faces (a full 360° revolve) is turned
//! round from its section; (3) anything else is refused, saying why. A solid is never filled with
//! other shapes, and there is no fall-back. 20-node bricks take their mid-side nodes from a grid of
//! twice the density built the same way, so those on edges and faces lie on the true curves and
//! surfaces.

pub mod auto;
pub mod corpus;
pub mod geom;
pub mod intervals;
pub mod source;
pub mod sweep;
pub mod tfi;

use super::tet::TetMesh;
use geom::{add, cross, dist, dot, mul, norm, rotate, sub, unit, Curve, Edge, Face, Surf, Topo, P};
use intervals::Problem;
use std::collections::HashMap;

/// A seed on an edge: a count of elements (locked) or an element size (a target).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seed {
    Count(u32),
    Size(f64),
}

/// What to mesh with: the element size (0: a twentieth of the solid's extent), the order
/// (1: 8-node bricks, 2: 20-node) and seeds on edges (by edge index).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub size: f64,
    pub order: u8,
    pub seeds: Vec<(usize, Seed)>,
}

/// The mesh, how it was made, and the count on every edge of the solid.
#[derive(Clone, Debug)]
pub struct Meshed {
    pub mesh: TetMesh,
    pub method: String,
    pub counts: Vec<u32>,
}

/// How the layers of a sweep move.
#[derive(Clone, Debug, PartialEq)]
enum Motion {
    /// Turned about the line through `o` along `a` by `angle` (radians).
    Rotate { o: P, a: P, angle: f64 },
    /// Moved along straight links (placed by the fit, which is exact for a translation).
    Translate,
    General,
}

/// A side face of a sweep: its source edges (in the side's loop order), the target edges paired
/// with them, and the links at the start and end of the source edges (indices into `chains`).
#[derive(Clone, Debug)]
struct Side {
    face: usize,
    s: Vec<(usize, bool)>,
    t: Vec<(usize, bool)>,
    la: usize,
    lb: usize,
}

/// A link from a source vertex to a target vertex, through edges no end face has.
#[derive(Clone, Debug)]
struct Chain {
    uses: Vec<(usize, bool)>,
    sv: usize,
}

struct SweepPlan {
    s: usize,
    tf: usize,
    sides: Vec<Side>,
    chains: Vec<Chain>,
    motion: Motion,
}

/// The size at each edge: its seed's, or the mesh's.
fn edge_size(ask: &Ask, e: usize, size: f64) -> f64 {
    match ask.seeds.iter().rev().find(|s| s.0 == e).map(|s| s.1) {
        Some(Seed::Size(h)) if h > 0.0 => h,
        _ => size,
    }
}

fn mm(p: P) -> String {
    format!("({:.1}, {:.1}, {:.1}) mm", p[0] * 1e3, p[1] * 1e3, p[2] * 1e3)
}

/// Whether source `s` and target `tf` sweep into each other through every other face.
fn plan_sweep(t: &Topo, s: usize, tf: usize) -> Result<SweepPlan, String> {
    let (sf, tff) = (&t.faces[s], &t.faces[tf]);
    let in_face = |f: &Face| -> Vec<usize> { f.loops.iter().flatten().map(|u| u.0).collect() };
    let (se, te) = (in_face(sf), in_face(tff));
    if se.iter().any(|e| te.contains(e)) {
        return Err(format!("{} and {} touch", sf.name, tff.name));
    }
    let mut sides = vec![];
    let mut chains: Vec<Chain> = vec![];
    let span = t.span();
    for (f, face) in t.faces.iter().enumerate() {
        if f == s || f == tf {
            continue;
        }
        if face.loops.len() != 1 {
            return Err(format!("{} has a hole, so it cannot be a side of a sweep from {} to {}", face.name, sf.name, tff.name));
        }
        let lp = &face.loops[0];
        let kind: Vec<u8> = lp.iter().map(|u| if se.contains(&u.0) { 0 } else if te.contains(&u.0) { 2 } else { 1 }).collect();
        // Rotate to start at the first source use after a non-source one.
        let n = lp.len();
        let Some(st) = (0..n).find(|&i| kind[i] == 0 && kind[(i + n - 1) % n] != 0) else {
            return Err(format!("{} does not run from {} to {}", face.name, sf.name, tff.name));
        };
        let order: Vec<usize> = (0..n).map(|i| (st + i) % n).collect();
        let mut runs: Vec<(u8, Vec<(usize, bool)>)> = vec![];
        for &i in &order {
            match runs.last_mut() {
                Some((k, v)) if *k == kind[i] => v.push(lp[i]),
                _ => runs.push((kind[i], vec![lp[i]])),
            }
        }
        if runs.iter().map(|r| r.0).collect::<Vec<_>>() != vec![0, 1, 2, 1] {
            return Err(format!("{} is not four-sided between {} and {} (a side of a sweep needs one edge chain on each end and a link up each side)", face.name, sf.name, tff.name));
        }
        let sv = runs[0].1.clone();
        let tv = runs[2].1.clone();
        if sv.len() != tv.len() {
            return Err(format!("{} has {} edges at {} and {} at {}: the ends do not match edge for edge", face.name, sv.len(), sf.name, tv.len(), tff.name));
        }
        let tpair: Vec<(usize, bool)> = tv.iter().rev().copied().collect();
        let up_b = runs[1].1.clone();
        let up_a: Vec<(usize, bool)> = runs[3].1.iter().rev().map(|&(e, f)| (e, !f)).collect();
        let mut chain_of = |uses: Vec<(usize, bool)>| -> Result<usize, String> {
            let sv = t.start(uses[0]);
            if let Some(i) = chains.iter().position(|c| c.sv == sv) {
                if chains[i].uses.iter().map(|u| u.0).collect::<Vec<_>>() != uses.iter().map(|u| u.0).collect::<Vec<_>>() {
                    return Err(format!("the links up from a corner of {} differ between its side faces", sf.name));
                }
                return Ok(i);
            }
            chains.push(Chain { uses, sv });
            Ok(chains.len() - 1)
        };
        let la = chain_of(up_a)?;
        let lb = chain_of(up_b)?;
        sides.push(Side { face: f, s: sv, t: tpair, la, lb });
    }
    // Every source edge has one side face; and every target edge.
    let mut s_used: Vec<usize> = sides.iter().flat_map(|sd| sd.s.iter().map(|u| u.0)).collect();
    let mut t_used: Vec<usize> = sides.iter().flat_map(|sd| sd.t.iter().map(|u| u.0)).collect();
    s_used.sort_unstable();
    t_used.sort_unstable();
    let (mut se2, mut te2) = (se.clone(), te.clone());
    se2.sort_unstable();
    te2.sort_unstable();
    if s_used != se2 || t_used != te2 {
        return Err(format!("the side faces do not go once round every edge of {} and {}", sf.name, tff.name));
    }
    // How the layers move.
    let tol = 1e-7 * span;
    let lines: Option<Vec<P>> = chains.iter().map(|c| if c.uses.len() == 1 { match t.edges[c.uses[0].0].curve { Curve::Line { .. } => Some(sub(t.at(c.uses[0], 1.0), t.at(c.uses[0], 0.0))), _ => None } } else { None }).collect();
    let mut motion = Motion::General;
    if let Some(v) = &lines {
        if v.iter().all(|d| dist(*d, v[0]) <= tol) {
            motion = Motion::Translate;
        }
    }
    if motion == Motion::General {
        let arcs: Option<Vec<(P, P, f64, f64, (usize, bool))>> = chains.iter().map(|c| if c.uses.len() == 1 { t.edges[c.uses[0].0].curve.circle().map(|(o, a, r, ang)| (o, a, r, ang, c.uses[0])) } else { None }).collect();
        if let Some(arcs) = arcs {
            let (o0, a0, _, ang0, u0) = arcs[0];
            // The turn that takes a link's start to its end, about the first arc's axis.
            let sign = if dist(rotate(t.at(u0, 0.0), o0, a0, ang0), t.at(u0, 1.0)) <= 10.0 * tol { 1.0 } else { -1.0 };
            let same = arcs.iter().all(|&(o, a, _, ang, u)| {
                let on_axis = norm(cross(sub(o, o0), a0)) <= 10.0 * tol;
                on_axis && norm(cross(a, a0)) <= 1e-7 && (ang - ang0).abs() <= 1e-7 && dist(rotate(t.at(u, 0.0), o0, a0, sign * ang0), t.at(u, 1.0)) <= 10.0 * tol
            });
            if same {
                motion = Motion::Rotate { o: o0, a: mul(a0, sign), angle: ang0 };
            }
        }
    }
    if !matches!(motion, Motion::Rotate { .. }) {
        if let Some(f) = std::iter::once(tf).chain(sides.iter().map(|sd| sd.face)).find(|&f| matches!(t.faces[f].surf, Surf::Other)) {
            return Err(format!("{} is a free-form surface, which this mesher does not place points on", t.faces[f].name));
        }
    }
    Ok(SweepPlan { s, tf, sides, chains, motion })
}

/// Fine points along a link from its source vertex, `q` × `layers` steps in all.
fn chain_pts(t: &Topo, c: &Chain, counts: &[u32], q: usize) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for &u in &c.uses {
        let nf = q * counts[u.0] as usize;
        let p: Vec<P> = (0..=nf).map(|i| t.at(u, i as f64 / nf as f64)).collect();
        if out.is_empty() { out.extend(p) } else { out.extend(&p[1..]) }
    }
    out
}

/// Fractions along an edge's length of the points `pts` on it (first 0, last 1).
fn fracs_on(pts: &[P]) -> Vec<f64> {
    tfi::fractions(pts)
}

/// The mesh of the layers: node (k, s) of `ns` source nodes at layer k (of `lf` fine layers;
/// `wrap`: layer `lf` is layer 0), elements from the source patches, facets named.
struct Layers<'a> {
    quads: &'a source::Quads,
    lf: usize,
    wrap: bool,
    pos: Vec<P>,
    q: usize,
}

impl Layers<'_> {
    fn id(&self, k: usize, s: usize) -> usize {
        let k = if self.wrap { k % self.lf } else { k };
        k * self.quads.pts.len() + s
    }
}

/// Elements and named facets of layered nodes: hexahedra in the element order of `hex`.
fn elements(l: &Layers, names: &[(Option<String>, Vec<(usize, Vec<usize>)>)], top: Option<&str>, bottom: Option<&str>) -> (Vec<Vec<u32>>, Vec<(String, Vec<Vec<u32>>)>) {
    let q = l.q;
    let refs = super::hex::node_ref(if q == 2 { 20 } else { 8 });
    let mut els = vec![];
    let mut named: Vec<(String, Vec<Vec<u32>>)> = vec![];
    let layers = l.lf / q;
    for (n0, n1, ids) in &l.quads.patches {
        let at = |a: usize, b: usize| ids[a + (n0 + 1) * b];
        for c in 0..layers {
            for cb in 0..n1 / q {
                for ca in 0..n0 / q {
                    let el: Vec<u32> = refs.iter().map(|r| {
                        let off = r.map(|x| ((x + 1.0) / 2.0 * q as f64).round() as usize);
                        l.id(q * c + off[2], at(q * ca + off[0], q * cb + off[1])) as u32
                    }).collect();
                    els.push(el);
                }
            }
        }
        for (k, nm) in [(0usize, bottom), (l.lf, top)] {
            let Some(nm) = nm else { continue };
            let quads: Vec<Vec<u32>> = (0..n1 / q).flat_map(|cb| (0..n0 / q).map(move |ca| (ca, cb))).map(|(ca, cb)| {
                [(0, 0), (q, 0), (q, q), (0, q)].iter().map(|&(da, db)| l.id(k, at(q * ca + da, q * cb + db)) as u32).collect()
            }).collect();
            match named.iter_mut().find(|x| x.0 == nm) {
                Some(x) => x.1.extend(quads),
                None => named.push((nm.to_string(), quads)),
            }
        }
    }
    for (nm, edges) in names {
        let Some(nm) = nm else { continue };
        let mut quads = vec![];
        for (_, nodes) in edges {
            for a in 0..(nodes.len() - 1) / q {
                let (s0, s1) = (nodes[q * a], nodes[q * (a + 1)]);
                for c in 0..layers {
                    quads.push(vec![l.id(q * c, s0) as u32, l.id(q * c, s1) as u32, l.id(q * (c + 1), s1) as u32, l.id(q * (c + 1), s0) as u32]);
                }
            }
        }
        match named.iter_mut().find(|x| &x.0 == nm) {
            Some(x) => x.1.extend(quads),
            None => named.push((nm.clone(), quads)),
        }
    }
    (els, named)
}

/// The finished mesh: unused nodes dropped, every element's Jacobian checked, faces named.
fn finish(name: &str, pos: &[P], els: Vec<Vec<u32>>, named: Vec<(String, Vec<Vec<u32>>)>, order: u8, volume: Option<f64>) -> Result<TetMesh, String> {
    let mut used = vec![u32::MAX; pos.len()];
    let mut nodes = vec![];
    for el in &els {
        for &n in el {
            if used[n as usize] == u32::MAX {
                used[n as usize] = nodes.len() as u32;
                nodes.push(pos[n as usize]);
            }
        }
    }
    let tets: Vec<Vec<u32>> = els.iter().map(|el| el.iter().map(|&n| used[n as usize]).collect()).collect();
    for el in &tets {
        let xyz: Vec<P> = el.iter().map(|&n| nodes[n as usize]).collect();
        // Either way round is fine (the mesh turns mirrored ones); folded is not.
        let v = super::hex::volume(&xyz);
        let worst = if v >= 0.0 { super::hex::worst_jacobian(&xyz) } else {
            const MIRROR: [usize; 8] = [0, 3, 2, 1, 4, 7, 6, 5];
            let mut m: Vec<P> = MIRROR.iter().map(|&i| xyz[i]).collect();
            if xyz.len() == 20 {
                for (a, b) in super::hex::EDGES {
                    m.push(xyz[8 + super::hex::edge_of(MIRROR[a], MIRROR[b]).unwrap_or(0)]);
                }
            }
            super::hex::worst_jacobian(&m)
        };
        if !(worst > 1e-6) {
            let c = xyz.iter().take(8).fold([0.0; 3], |a, p| add(a, mul(*p, 0.125)));
            return Err(format!("{name}: the mapped mesh folds near {} (an element's Jacobian is not above zero everywhere inside it), so it is refused. Seed the edges there differently, or mesh with tetrahedra (Mesh › Element Type).", mm(c)));
        }
    }
    let named = named.into_iter().map(|(n, qs)| (n, qs.into_iter().map(|q| q.iter().map(|&i| used[i as usize]).collect()).collect())).collect();
    let mut ms = TetMesh { nodes, tets, order, material: 1, source: "Datum Mesh hex mesher".into(), hex: true, ..Default::default() }.finish_named(named)?;
    ms.geom_volume = volume;
    Ok(ms)
}

/// The counts, from the problem, with seeds as locks.
fn assign(pb: &mut Problem, t: &Topo, ask: &Ask) -> Result<Vec<u32>, String> {
    for &(e, sd) in &ask.seeds {
        if let (Seed::Size(_), true) = (sd, e < t.edges.len()) {
            pb.weight[e] = 100.0;
        }
        if let (Seed::Count(n), true) = (sd, e < t.edges.len()) {
            if n == 0 {
                return Err(format!("The seed on {} asks for no elements: give it a count of 1 or more.", t.edges[e].name));
            }
            pb.lock[e] = Some(n);
        }
    }
    intervals::solve(pb).map_err(|e| format!("{}: {e}", t.name))
}

/// Mesh one solid in bricks, or say why it cannot be.
pub fn mesh(t: &Topo, ask: &Ask) -> Result<Meshed, String> {
    if t.faces.is_empty() {
        return Err(format!("{} has no faces to mesh.", t.name));
    }
    let size = if ask.size > 0.0 { ask.size } else { t.span() / 20.0 };
    let q = if ask.order == 2 { 2 } else { 1 };
    // Pointed solids first: a face ending in a point cannot be swept or mapped.
    for f in &t.faces {
        for lp in &f.loops {
            let mut es: Vec<usize> = lp.iter().map(|u| u.0).collect();
            es.sort_unstable();
            let twice = es.windows(2).filter(|w| w[0] == w[1]).count();
            if lp.len() == 3 && twice == 1 {
                return Err(format!("{} comes to a point ({} closes to its tip, as a cone does): bricks there would be flat, so it is refused. Mesh it with tetrahedra (Mesh › Element Type), or cut the tip off.", t.name, f.name));
            }
        }
    }
    // (1) Sweeps, best first: straight links, then arcs about one axis, then others; flat sources first.
    let mut cands: Vec<(u8, usize, usize, SweepPlan)> = vec![];
    let mut why: Vec<String> = vec![];
    for a in 0..t.faces.len() {
        for b in a + 1..t.faces.len() {
            for (s, tf) in [(a, b), (b, a)] {
                match plan_sweep(t, s, tf) {
                    Ok(p) => {
                        let rank = match p.motion { Motion::Translate => 0, Motion::Rotate { .. } => 1, Motion::General => 2 } * 2 + u8::from(!t.faces[s].surf.is_plane());
                        cands.push((rank, s, tf, p));
                    }
                    Err(e) => why.push(e),
                }
            }
        }
    }
    cands.sort_by_key(|c| (c.0, c.1, c.2));
    let mut tried: Vec<String> = vec![];
    for (_, _, _, p) in &cands {
        let mut pb = Problem::default();
        for (e, ed) in t.edges.iter().enumerate() {
            pb.var(ed.name.clone(), ed.curve.length() / edge_size(ask, e, size));
        }
        let evar: Vec<usize> = (0..t.edges.len()).collect();
        let src = match source::plan(t, p.s, &mut pb, &evar, size) {
            Ok(s) => s,
            Err(e) => {
                tried.push(e);
                continue;
            }
        };
        // A sweep that folds is refused; the next pair of faces may sweep cleanly.
        match sweep_mesh(t, ask, p, src, pb, size, q) {
            Ok(m) => return Ok(m),
            Err(e) if e.contains("folds") => tried.push(e),
            Err(e) => return Err(e),
        }
    }
    if let Some(e) = tried.iter().find(|e| e.contains("folds")) {
        return Err(e.clone());
    }
    // (2) A full turn with no end faces.
    if cands.is_empty() {
        if let Some(r) = revolve_full(t, ask, size, q) {
            return r;
        }
    }
    let reason = tried.first().cloned().unwrap_or_else(|| "no two faces of it are joined all round by four-sided faces, so it cannot be swept from one to the other (a box on a box narrower both ways, say, needs more than one source face)".into());
    Err(format!("{} cannot be meshed in bricks by mapping or sweeping: {reason}. Mesh it with tetrahedra (Mesh › Element Type), or split it into blocks.", t.name))
}

fn sweep_mesh(t: &Topo, ask: &Ask, p: &SweepPlan, src: source::Plan, mut pb: Problem, size: f64, q: usize) -> Result<Meshed, String> {
    // The layers: every link has the same count.
    let mean_len = p.chains.iter().map(|c| c.uses.iter().map(|u| t.edges[u.0].curve.length() / edge_size(ask, u.0, size)).sum::<f64>()).sum::<f64>() / p.chains.len().max(1) as f64;
    let lv = pb.var(format!("the layers from {} to {}", t.faces[p.s].name, t.faces[p.tf].name), mean_len);
    for sd in &p.sides {
        for (a, b) in sd.s.iter().zip(&sd.t) {
            pb.equal(&[(a.0, 1)], &[(b.0, 1)], format!("the two ends of {}", t.faces[sd.face].name));
        }
    }
    for c in &p.chains {
        pb.equal(&c.uses.iter().map(|u| (u.0, 1)).collect::<Vec<_>>(), &[(lv, 1)], format!("the layers from {} to {}", t.faces[p.s].name, t.faces[p.tf].name));
    }
    let counts = assign(&mut pb, t, ask)?;
    let quads = source::build(t, p.s, &src, &counts, q)?;
    let ns = quads.pts.len();
    let layers = counts[lv] as usize;
    let lf = q * layers;
    let edge_nodes: HashMap<usize, Vec<usize>> = quads.edge_nodes.iter().cloned().collect();
    // Each side's grid: source nodes along the bottom, target points along the top, links up.
    let chain_p: Vec<Vec<P>> = p.chains.iter().map(|c| chain_pts(t, c, &counts, q)).collect();
    let mut at_side: HashMap<usize, (usize, usize)> = HashMap::new(); // source node → (side, column)
    let mut grids: Vec<tfi::Grid> = vec![];
    for (si, sd) in p.sides.iter().enumerate() {
        let mut bottom_ids: Vec<usize> = vec![];
        let mut top: Vec<P> = vec![];
        for (k, (&su, &tu)) in sd.s.iter().zip(&sd.t).enumerate() {
            let mut ids = edge_nodes.get(&su.0).cloned().ok_or("A side's edge has no source points (an internal error of the mesher).")?;
            let fr = fracs_on(&ids.iter().map(|&i| quads.pts[i]).collect::<Vec<_>>());
            // In the side's loop direction.
            let mut sig: Vec<f64> = fr.iter().map(|&x| if su.1 { x } else { 1.0 - x }).collect();
            if !su.1 {
                ids.reverse();
                sig.reverse();
            }
            let tp: Vec<P> = sig.iter().map(|&s| t.at(tu, 1.0 - s)).collect();
            let skip = usize::from(k > 0);
            bottom_ids.extend(&ids[skip..]);
            top.extend(&tp[skip..]);
        }
        let bottom: Vec<P> = bottom_ids.iter().map(|&i| quads.pts[i]).collect();
        let (left, right) = (&chain_p[sd.la], &chain_p[sd.lb]);
        let mut g = tfi::tfi2(&bottom, right, &top, left);
        let surf = &t.faces[sd.face].surf;
        for b in 1..g.n1 {
            for a in 1..g.n0 {
                let i = a + (g.n0 + 1) * b;
                g.p[i] = surf.project(g.p[i]);
            }
        }
        for (col, &id) in bottom_ids.iter().enumerate() {
            at_side.entry(id).or_insert((si, col));
        }
        grids.push(g);
    }
    let boundary: Vec<usize> = {
        let mut v: Vec<usize> = at_side.keys().copied().collect();
        v.sort_unstable();
        v
    };
    let side_at = |s: usize, k: usize| -> P {
        let (si, col) = at_side[&s];
        grids[si].at(col, k)
    };
    let mut pos = vec![[0.0; 3]; (lf + 1) * ns];
    let block = matches!(src, source::Plan::Tfi { .. }) && !matches!(p.motion, Motion::Rotate { .. });
    let tsurf = &t.faces[p.tf].surf;
    let method = match &p.motion {
        Motion::Rotate { o, a, angle } => {
            for k in 0..=lf {
                for s in 0..ns {
                    pos[k * ns + s] = rotate(quads.pts[s], *o, *a, angle * k as f64 / lf as f64);
                }
            }
            format!("swept from {} to {} in {layers} layers, turned {:.1}° about its axis", t.faces[p.s].name, t.faces[p.tf].name, angle.to_degrees())
        }
        _ if block => {
            // The 3D Boolean sum from the six faces.
            let (n0, n1, ids) = &quads.patches[0];
            let at = |a: usize, b: usize| ids[a + (n0 + 1) * b];
            let face = |fix: Box<dyn Fn(usize) -> usize>, n: usize| -> tfi::Grid {
                let mut pp = vec![];
                for k in 0..=lf {
                    for i in 0..=n {
                        pp.push(side_at(fix(i), k));
                    }
                }
                tfi::Grid { n0: n, n1: lf, p: pp }
            };
            let x0 = face(Box::new(|j| at(0, j)), *n1);
            let x1 = face(Box::new(|j| at(*n0, j)), *n1);
            let y0 = face(Box::new(|i| at(i, 0)), *n0);
            let y1 = face(Box::new(|i| at(i, *n1)), *n0);
            let z0 = tfi::Grid { n0: *n0, n1: *n1, p: (0..=*n1).flat_map(|b| (0..=*n0).map(move |a| (a, b))).map(|(a, b)| quads.pts[at(a, b)]).collect() };
            let tb: Vec<P> = (0..=*n0).map(|i| side_at(at(i, 0), lf)).collect();
            let tt: Vec<P> = (0..=*n0).map(|i| side_at(at(i, *n1), lf)).collect();
            let tl: Vec<P> = (0..=*n1).map(|j| side_at(at(0, j), lf)).collect();
            let tr: Vec<P> = (0..=*n1).map(|j| side_at(at(*n0, j), lf)).collect();
            let mut z1 = tfi::tfi2(&tb, &tr, &tt, &tl);
            for b in 1..*n1 {
                for a in 1..*n0 {
                    let i = a + (n0 + 1) * b;
                    z1.p[i] = tsurf.project(z1.p[i]);
                }
            }
            let pts = tfi::tfi3(&tfi::Faces { x0, x1, y0, y1, z0, z1 });
            for k in 0..=lf {
                for b in 0..=*n1 {
                    for a in 0..=*n0 {
                        pos[k * ns + at(a, b)] = pts[a + (n0 + 1) * (b + (n1 + 1) * k)];
                    }
                }
            }
            format!("mapped as a block from {} to {} by 3D transfinite interpolation, {layers} layers", t.faces[p.s].name, t.faces[p.tf].name)
        }
        _ => {
            // Layer by layer: the boundary from the side faces, the inside by fits.
            let b0: Vec<P> = boundary.iter().map(|&s| quads.pts[s]).collect();
            let interior: Vec<usize> = (0..ns).filter(|s| !at_side.contains_key(s)).collect();
            // Each boundary point's weight: half the length of the source edge pieces at it.
            let mut wmap: HashMap<usize, f64> = HashMap::new();
            for ids in edge_nodes.values() {
                for w in ids.windows(2) {
                    let l = dist(quads.pts[w[0]], quads.pts[w[1]]) / 2.0;
                    *wmap.entry(w[0]).or_default() += l;
                    *wmap.entry(w[1]).or_default() += l;
                }
            }
            let w: Vec<f64> = boundary.iter().map(|s| wmap.get(s).copied().unwrap_or(1.0).max(1e-300)).collect();
            let sn = source::face_normal(t, p.s);
            let bl = |k: usize| -> Vec<P> { boundary.iter().map(|&s| side_at(s, k)).collect() };
            let blast = bl(lf);
            let fail = || format!("{}: the sweep from {} to {} could not be fitted (its boundary lies on a line).", t.name, t.faces[p.s].name, t.faces[p.tf].name);
            let f_l = sweep::fit(&b0, &blast, &w, Some(sn)).ok_or_else(fail)?;
            let res_l: Vec<P> = b0.iter().zip(&blast).map(|(a, b)| sub(*b, f_l.apply(*a))).collect();
            let x_l: Vec<P> = interior.iter().map(|&s| tsurf.project(add(f_l.apply(quads.pts[s]), sweep::spread(quads.pts[s], &b0, &res_l)))).collect();
            let side_t = Some(unit(sub(f_l.apply(add(quads.pts[0], sn)), f_l.apply(quads.pts[0]))));
            for k in 0..=lf {
                let bk = bl(k);
                for (j, &s) in boundary.iter().enumerate() {
                    pos[k * ns + s] = bk[j];
                }
                if k == 0 {
                    for &s in &interior {
                        pos[s] = quads.pts[s];
                    }
                    continue;
                }
                if k == lf {
                    for (i, &s) in interior.iter().enumerate() {
                        pos[k * ns + s] = x_l[i];
                    }
                    continue;
                }
                let fr = k as f64 / lf as f64;
                let fk = sweep::fit(&b0, &bk, &w, Some(sn)).ok_or_else(fail)?;
                let gk = sweep::fit(&blast, &bk, &w, side_t).ok_or_else(fail)?;
                let res: Vec<P> = (0..boundary.len()).map(|j| sub(bk[j], add(mul(fk.apply(b0[j]), 1.0 - fr), mul(gk.apply(blast[j]), fr)))).collect();
                for (i, &s) in interior.iter().enumerate() {
                    let x0 = quads.pts[s];
                    let guess = add(mul(fk.apply(x0), 1.0 - fr), mul(gk.apply(x_l[i]), fr));
                    pos[k * ns + s] = add(guess, sweep::spread(x0, &b0, &res));
                }
            }
            format!("swept from {} to {} in {layers} layers, each placed by a least-squares fit", t.faces[p.s].name, t.faces[p.tf].name)
        }
    };
    let l = Layers { quads: &quads, lf, wrap: false, pos, q };
    let names: Vec<(Option<String>, Vec<(usize, Vec<usize>)>)> = p
        .sides
        .iter()
        .map(|sd| (Some(t.faces[sd.face].name.clone()), sd.s.iter().map(|u| (u.0, edge_nodes.get(&u.0).cloned().unwrap_or_default())).collect()))
        .collect();
    let (els, named) = elements(&l, &names, Some(&t.faces[p.tf].name), Some(&t.faces[p.s].name));
    let mesh = finish(&t.name, &l.pos, els, named, q as u8, t.volume)?;
    Ok(Meshed { mesh, method: if block { method } else { format!("{method}; the source face in {}", src.name()) }, counts: counts[..t.edges.len()].to_vec() })
}

/// A solid of revolution with no end faces (turned a full circle): its section in the plane
/// through the axis, meshed as a source face and turned round, the last layer the first.
fn revolve_full(t: &Topo, ask: &Ask, size: f64, q: usize) -> Option<Result<Meshed, String>> {
    let span = t.span();
    let tol = 1e-7 * span;
    let tau = std::f64::consts::TAU;
    // Every edge a whole circle about one axis, or a seam (twice in one face's loop).
    let mut circles: Vec<(usize, P, P, f64)> = vec![];
    for (e, ed) in t.edges.iter().enumerate() {
        match ed.curve.circle() {
            Some((c, a, r, ang)) if ed.v[0] == ed.v[1] && (ang - tau).abs() < 1e-6 => circles.push((e, c, unit(a), r)),
            _ => {
                let seam = t.faces.iter().any(|f| f.loops.iter().any(|lp| lp.iter().filter(|u| u.0 == e).count() == 2));
                if !seam {
                    return None;
                }
            }
        }
    }
    if circles.len() < 2 {
        return None;
    }
    let (_, c0, a0, _) = circles[0];
    if !circles.iter().all(|&(_, c, a, _)| norm(cross(a, a0)) < 1e-7 && norm(cross(sub(c, c0), a0)) <= 10.0 * tol) {
        return None;
    }
    // Each face between two circles.
    let ci = |e: usize| circles.iter().position(|c| c.0 == e);
    let mut links: Vec<(usize, usize, usize)> = vec![]; // (face, circle, circle)
    for (f, face) in t.faces.iter().enumerate() {
        let mut cs: Vec<usize> = face.loops.iter().flatten().filter_map(|u| ci(u.0)).collect();
        cs.sort_unstable();
        cs.dedup();
        if cs.len() != 2 {
            return Some(Err(format!("{} is turned about an axis but {} meets the axis (or has more than two rims): bricks there would be flat. Mesh it with tetrahedra (Mesh › Element Type), or leave a hole along the axis.", t.name, face.name)));
        }
        links.push((f, cs[0], cs[1]));
    }
    // The section's loop: circles joined by faces.
    let mut order = vec![links[0]];
    let mut at = links[0].2;
    let mut used = vec![false; links.len()];
    used[0] = true;
    while order.len() < links.len() {
        let i = (0..links.len()).find(|&i| !used[i] && (links[i].1 == at || links[i].2 == at))?;
        used[i] = true;
        let (f, a, b) = links[i];
        let next = if a == at { b } else { a };
        order.push((f, at, next));
        at = next;
    }
    if at != order[0].1 {
        return None;
    }
    let first_v = t.verts[t.edges[circles[0].0].v[0]];
    let foot = |p: P| add(c0, mul(a0, dot(sub(p, c0), a0)));
    let d0 = unit(sub(first_v, foot(first_v)));
    let prof = |k: usize| { let (_, c, _, r) = circles[k]; add(c, mul(d0, r)) };
    // The section as a face of its own, appended to a copy of the solid.
    let mut vt = t.clone();
    let base_v = vt.verts.len();
    for k in 0..circles.len() {
        vt.verts.push(prof(k));
    }
    let n_plane = unit(cross(a0, d0));
    let mut lp = vec![];
    let mut owner: Vec<(usize, usize)> = vec![]; // virtual edge, face
    for &(f, a, b) in &order {
        let (pa, pb) = (prof(a), prof(b));
        let curve = match &t.faces[f].surf {
            Surf::Plane { .. } | Surf::Cylinder { .. } | Surf::Cone { .. } => Curve::Line { a: pa, b: pb },
            Surf::Torus { c, big, small, .. } => match arc_through(t, f, add(*c, mul(d0, *big)), *small, pa, pb, n_plane, c0, a0, d0) {
                Some(cv) => cv,
                None => return Some(Err(format!("{}: the section of {} could not be found.", t.name, t.faces[f].name))),
            },
            Surf::Sphere { c, r } => match arc_through(t, f, *c, *r, pa, pb, n_plane, c0, a0, d0) {
                Some(cv) => cv,
                None => return Some(Err(format!("{}: the section of {} could not be found.", t.name, t.faces[f].name))),
            },
            Surf::Other => return Some(Err(format!("{} is a free-form surface, which this mesher does not place points on.", t.faces[f].name))),
        };
        vt.edges.push(Edge { v: [base_v + a, base_v + b], curve, name: format!("the section of {}", t.faces[f].name) });
        lp.push((vt.edges.len() - 1, true));
        owner.push((vt.edges.len() - 1, f));
    }
    let o = prof(0);
    vt.faces.push(Face { loops: vec![lp], surf: Surf::Plane { o, n: n_plane }, name: format!("the section of {}", t.name) });
    let sec = vt.faces.len() - 1;
    let mut pb = Problem::default();
    for (e, ed) in vt.edges.iter().enumerate() {
        pb.var(ed.name.clone(), ed.curve.length() / if e < t.edges.len() { edge_size(ask, e, size) } else { size });
    }
    let evar: Vec<usize> = (0..vt.edges.len()).collect();
    let src = match source::plan(&vt, sec, &mut pb, &evar, size) {
        Ok(s) => s,
        Err(e) => return Some(Err(format!("{} is turned a full circle about its axis, but its section cannot be mapped: {e}. Mesh it with tetrahedra (Mesh › Element Type).", t.name))),
    };
    let mean_c = circles.iter().map(|c| tau * c.3 / edge_size(ask, c.0, size)).sum::<f64>() / circles.len() as f64;
    let nt = pb.var("the turns round the axis", mean_c);
    for c in &circles {
        pb.equal(&[(c.0, 1)], &[(nt, 1)], "the turns round the axis");
    }
    // A seam along the section is the section's edge for that face.
    for &(ve, f) in &owner {
        for lp in &t.faces[f].loops {
            for &(e, _) in lp {
                if e < t.edges.len() && t.edges[e].curve.circle().is_none() {
                    let ends = [t.verts[t.edges[e].v[0]], t.verts[t.edges[e].v[1]]];
                    let vends = [vt.verts[vt.edges[ve].v[0]], vt.verts[vt.edges[ve].v[1]]];
                    if (dist(ends[0], vends[0]) <= 10.0 * tol && dist(ends[1], vends[1]) <= 10.0 * tol) || (dist(ends[0], vends[1]) <= 10.0 * tol && dist(ends[1], vends[0]) <= 10.0 * tol) {
                        pb.equal(&[(e, 1)], &[(ve, 1)], format!("the seam of {} along the section", t.faces[f].name));
                    }
                }
            }
        }
    }
    let counts = match assign(&mut pb, &vt, ask) {
        Ok(c) => c,
        Err(e) => return Some(Err(e)),
    };
    let quads = match source::build(&vt, sec, &src, &counts, q) {
        Ok(qd) => qd,
        Err(e) => return Some(Err(e)),
    };
    let ns = quads.pts.len();
    let turns = counts[nt] as usize;
    let lf = q * turns;
    let mut pos = vec![[0.0; 3]; lf * ns];
    for k in 0..lf {
        for s in 0..ns {
            pos[k * ns + s] = rotate(quads.pts[s], c0, a0, tau * k as f64 / lf as f64);
        }
    }
    let edge_nodes: HashMap<usize, Vec<usize>> = quads.edge_nodes.iter().cloned().collect();
    let names: Vec<(Option<String>, Vec<(usize, Vec<usize>)>)> = owner.iter().map(|&(ve, f)| (Some(t.faces[f].name.clone()), vec![(ve, edge_nodes.get(&ve).cloned().unwrap_or_default())])).collect();
    let l = Layers { quads: &quads, lf, wrap: true, pos, q };
    let (els, named) = elements(&l, &names, None, None);
    Some(finish(&t.name, &l.pos, els, named, q as u8, t.volume).map(|mesh| Meshed { mesh, method: format!("turned a full circle about its axis in {turns} steps; the section in {}", src.name()), counts: counts[..t.edges.len()].to_vec() }))
}

/// The arc of a face's section (a torus's tube, or a sphere) in the plane of the section, from
/// `pa` to `pb` about `centre`: the one through the face's seam turned onto the section.
#[allow(clippy::too_many_arguments)]
fn arc_through(t: &Topo, f: usize, centre: P, r: f64, pa: P, pb: P, n: P, c0: P, a0: P, d0: P) -> Option<Curve> {
    // A point of the face's seam (an edge twice in its loop), turned into the section's plane.
    let lp = &t.faces[f].loops[0];
    let seam = lp.iter().find(|u| lp.iter().filter(|x| x.0 == u.0).count() == 2)?;
    let mid = t.edges[seam.0].curve.at(0.5);
    let foot = add(c0, mul(a0, dot(sub(mid, c0), a0)));
    let radial = norm(sub(mid, foot));
    let mid_sec = add(foot, mul(d0, radial));
    let x = unit(sub(pa, centre));
    let y = cross(n, x);
    let ang = |p: P| dot(sub(p, centre), y).atan2(dot(sub(p, centre), x));
    let tb = ang(pb).rem_euclid(std::f64::consts::TAU);
    let tm = ang(mid_sec).rem_euclid(std::f64::consts::TAU);
    let t1 = if tm < tb { tb } else { tb - std::f64::consts::TAU };
    Some(Curve::Arc { c: centre, x, y, r, t0: 0.0, t1 })
}

/// The volume of a mesh of bricks (or tetrahedra): the sum of its elements'.
pub fn mesh_volume(ms: &TetMesh) -> f64 {
    super::quality::volume(ms)
}

#[cfg(test)]
mod tests;
