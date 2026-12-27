//! The mesh quality report (0.11.4), for bricks and tetrahedra alike: shape metrics with their
//! extremes, means and histograms, and validity checks. A mesh with elements turned inside out,
//! elements repeated or faces shared by more than two elements is refused before any solve.
//!
//! The metrics, each 1 for the ideal element (a cube, a regular tetrahedron), on the corner nodes
//! (a 20- or 10-node element is measured by its corners; its curved validity is checked apart,
//! at its integration points and corners). At a corner k the corner matrix A_k has as columns
//! the three edges leaving it, in the element's own directions (Knupp, "Algebraic mesh quality
//! metrics", SIAM J. Sci. Comput. 23, 2001; "Algebraic mesh quality metrics for unstructured
//! initial meshes", Finite Elements in Analysis and Design 39, 2003). For tetrahedra A_k is
//! taken against the regular tetrahedron: T_k = A_k W⁻¹, W the corner matrix of a regular
//! tetrahedron of unit edges.
//!
//! - **Scaled Jacobian**: det A_k / (|e₁| |e₂| |e₃|), the smallest over the corners (bricks: 8;
//!   tetrahedra: 4, times √2 so the regular one scores 1). Negative for an inverted corner.
//! - **Aspect ratio**: bricks, the longest of the three mean edge lengths (each the mean of four
//!   parallel edges) over the shortest; tetrahedra, ℓ_max / (2√6 r) with r the inradius 3V / ΣA_f.
//!   1 is ideal, larger is worse.
//! - **Shape** (Knupp's shape metric): the harmonic mean over the corners of
//!   3 det(T_k)^(2/3) / |T_k|²_F (T_k = A_k for bricks); 0 if any corner is flat or inverted.
//! - **Skew** (Knupp's skew): the shape metric of the corner matrices with their columns scaled
//!   to unit length, so only the angles count: the harmonic mean of det(Â_k)^(2/3) for bricks,
//!   and of 3 det(Â_k W⁻¹)^(2/3) / |Â_k W⁻¹|²_F for tetrahedra; 0 if any corner is flat.

use super::hexmesh::geom::{cross, dot, norm, sub};
use super::tet::TetMesh;
use serde::Serialize;
use std::collections::HashMap;

/// One metric over the mesh: its extremes, mean and histogram (counts between `edges`).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Metric {
    pub key: &'static str,
    pub name: &'static str,
    pub definition: &'static str,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub edges: Vec<f64>,
    pub counts: Vec<usize>,
    /// The element with the worst value (its index).
    pub worst: usize,
}

/// The report.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Report {
    pub kind: String,
    pub elements: usize,
    pub nodes: usize,
    pub metrics: Vec<Metric>,
    /// Elements turned inside out or folded (det J not above zero somewhere inside).
    pub inverted: usize,
    /// Elements on the same set of nodes as an earlier one.
    pub duplicate: usize,
    /// Faces shared by more than two elements.
    pub nonmanifold: usize,
    /// Nodes no element uses.
    pub unused: usize,
    /// Edges of the outer surface not shared by exactly two of its faces (0: it is closed).
    pub open_edges: usize,
    /// The mesh's volume (m³), and the geometry's when known, and the difference over it.
    pub volume: f64,
    pub geometry_volume: Option<f64>,
    pub volume_error: Option<f64>,
}

const SJ_EDGES: [f64; 7] = [-1.0, 0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const AR_EDGES: [f64; 7] = [1.0, 1.5, 2.0, 3.0, 5.0, 10.0, f64::INFINITY];

fn metric(key: &'static str, name: &'static str, definition: &'static str, v: &[f64], edges: &[f64], high_good: bool) -> Metric {
    let mut counts = vec![0; edges.len() - 1];
    for &x in v {
        let i = edges.windows(2).position(|w| x < w[1]).unwrap_or(edges.len() - 2);
        counts[i] += 1;
    }
    let worst = if high_good {
        v.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).unwrap_or(0)
    } else {
        v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).unwrap_or(0)
    };
    Metric {
        key,
        name,
        definition,
        min: v.iter().copied().fold(f64::INFINITY, f64::min),
        max: v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        mean: v.iter().sum::<f64>() / v.len().max(1) as f64,
        edges: edges.to_vec(),
        counts,
        worst,
    }
}

fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    dot(a, cross(b, c))
}

/// 3 det(T)^(2/3) / |T|²_F, 0 for a flat or inverted T (columns t1, t2, t3).
fn shape_of(t: [[f64; 3]; 3]) -> f64 {
    let d = det3(t[0], t[1], t[2]);
    if !(d > 0.0) {
        return 0.0;
    }
    let f2: f64 = t.iter().map(|c| dot(*c, *c)).sum();
    3.0 * d.powf(2.0 / 3.0) / f2
}

/// The columns of A W⁻¹ for a regular tetrahedron's corner W (unit edges): W's columns are
/// (1, 0, 0), (1/2, √3/2, 0), (1/2, √3/6, √(2/3)).
fn against_regular(a: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    // W⁻¹ (upper triangular), applied as T = A W⁻¹: columns t_j = Σ_i a_i (W⁻¹)_ij.
    let s3 = 3f64.sqrt();
    let w = [[1.0, 0.5, 0.5], [0.0, s3 / 2.0, s3 / 6.0], [0.0, 0.0, (2.0f64 / 3.0).sqrt()]];
    // Inverse of the upper-triangular w.
    let mut inv = [[0.0; 3]; 3];
    inv[0][0] = 1.0 / w[0][0];
    inv[1][1] = 1.0 / w[1][1];
    inv[2][2] = 1.0 / w[2][2];
    inv[0][1] = -w[0][1] * inv[1][1] / w[0][0];
    inv[1][2] = -w[1][2] * inv[2][2] / w[1][1];
    inv[0][2] = -(w[0][1] * inv[1][2] + w[0][2] * inv[2][2]) / w[0][0];
    [0, 1, 2].map(|j| [0, 1, 2].map(|r| (0..3).map(|i| a[i][r] * inv[i][j]).sum()))
}

/// Per-element values: (scaled Jacobian, aspect ratio, shape, skew).
fn element(ms: &TetMesh, e: usize) -> [f64; 4] {
    let el = &ms.tets[e];
    let p = |i: usize| ms.nodes[el[i] as usize];
    if ms.hex {
        let c = super::hex::CORNER;
        let mut sj = f64::INFINITY;
        let (mut sh, mut sk) = (0.0, 0.0);
        let (mut flat_sh, mut flat_sk) = (false, false);
        for k in 0..8 {
            // The neighbour of corner k along each direction, the edge pointing the + way.
            let cols = [0, 1, 2].map(|d| {
                let mut nb = c[k];
                nb[d] = -nb[d];
                let j = c.iter().position(|x| *x == nb).unwrap_or(0);
                if c[k][d] < 0.0 { sub(p(j), p(k)) } else { sub(p(k), p(j)) }
            });
            let l = cols.map(norm);
            let d = det3(cols[0], cols[1], cols[2]);
            let s = d / (l[0] * l[1] * l[2]).max(1e-300);
            sj = sj.min(s);
            let q = shape_of(cols);
            if q > 0.0 { sh += 1.0 / q } else { flat_sh = true }
            if s > 0.0 { sk += 1.0 / s.powf(2.0 / 3.0) } else { flat_sk = true }
        }
        let mean_len = |d: usize| -> f64 {
            super::hex::EDGES.iter().filter(|&&(a, b)| (0..3).all(|x| x == d || c[a][x] == c[b][x])).map(|&(a, b)| norm(sub(p(a), p(b)))).sum::<f64>() / 4.0
        };
        let ml = [0, 1, 2].map(mean_len);
        let ar = ml.iter().copied().fold(0.0, f64::max) / ml.iter().copied().fold(f64::INFINITY, f64::min).max(1e-300);
        return [sj, ar, if flat_sh { 0.0 } else { 8.0 / sh }, if flat_sk { 0.0 } else { 8.0 / sk }];
    }
    // Tetrahedra: corner k and its three neighbours in positive order.
    const NB: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 2, 0, 3], [2, 0, 1, 3], [3, 0, 2, 1]];
    let mut sj = f64::INFINITY;
    let (mut sh, mut sk) = (0.0, 0.0);
    let (mut flat_sh, mut flat_sk) = (false, false);
    for nb in NB {
        let cols = [sub(p(nb[1]), p(nb[0])), sub(p(nb[2]), p(nb[0])), sub(p(nb[3]), p(nb[0]))];
        let l = cols.map(norm);
        let s = 2f64.sqrt() * det3(cols[0], cols[1], cols[2]) / (l[0] * l[1] * l[2]).max(1e-300);
        sj = sj.min(s);
        let q = shape_of(against_regular(cols));
        if q > 0.0 { sh += 1.0 / q } else { flat_sh = true }
        let unitc = [0, 1, 2].map(|i| cols[i].map(|v| v / l[i].max(1e-300)));
        let qs = shape_of(against_regular(unitc));
        if qs > 0.0 { sk += 1.0 / qs } else { flat_sk = true }
    }
    let v = det3(sub(p(1), p(0)), sub(p(2), p(0)), sub(p(3), p(0))).abs() / 6.0;
    let area: f64 = super::tet::FACES.iter().map(|f| 0.5 * norm(cross(sub(p(f[1]), p(f[0])), sub(p(f[2]), p(f[0]))))).sum();
    let lmax = super::tet::EDGES.iter().map(|&(a, b)| norm(sub(p(a), p(b)))).fold(0.0, f64::max);
    let r = 3.0 * v / area.max(1e-300);
    let ar = lmax / (2.0 * 6f64.sqrt() * r).max(1e-300);
    [sj, ar, if flat_sh { 0.0 } else { 4.0 / sh }, if flat_sk { 0.0 } else { 4.0 / sk }]
}

/// Whether an element is turned inside out or folded anywhere inside (bricks: at their
/// integration points and corners; tetrahedra: at their corners and integration points).
fn inverted(ms: &TetMesh, e: usize) -> bool {
    let xyz: Vec<[f64; 3]> = ms.tets[e].iter().map(|&n| ms.nodes[n as usize]).collect();
    if ms.hex {
        return !(super::hex::worst_jacobian(&xyz) > 0.0);
    }
    let corners = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    super::tet::rule(ms.order).into_iter().map(|r| r.0).chain(corners).any(|x| !(super::tet::grads(&xyz, ms.order, x).2 > 0.0))
}

/// The mesh's volume (m³): each element's, by its integration rule.
pub fn volume(ms: &TetMesh) -> f64 {
    ms.tets
        .iter()
        .map(|el| {
            let xyz: Vec<[f64; 3]> = el.iter().map(|&n| ms.nodes[n as usize]).collect();
            if ms.hex {
                super::hex::volume(&xyz)
            } else {
                super::tet::rule(ms.order).into_iter().map(|(x, w)| w * super::tet::grads(&xyz, ms.order, x).2).sum()
            }
        })
        .sum()
}

/// The facets of every element by their sorted corners, and how many elements have each.
fn facet_uses(ms: &TetMesh) -> HashMap<[u32; 4], usize> {
    let nc = ms.facet_corners();
    let mut seen: HashMap<[u32; 4], usize> = HashMap::new();
    for e in 0..ms.tets.len() {
        for k in 0..ms.faces_per() {
            let f = ms.facet(e, k);
            let mut c = [u32::MAX; 4];
            c[..nc].copy_from_slice(&f[..nc]);
            c.sort_unstable();
            *seen.entry(c).or_default() += 1;
        }
    }
    seen
}

fn duplicates(ms: &TetMesh) -> usize {
    let corners = if ms.hex { 8 } else { 4 };
    let mut seen: HashMap<Vec<u32>, usize> = HashMap::new();
    let mut d = 0;
    for el in &ms.tets {
        let mut k: Vec<u32> = el[..corners.min(el.len())].to_vec();
        k.sort_unstable();
        let n = seen.entry(k).or_default();
        if *n > 0 {
            d += 1;
        }
        *n += 1;
    }
    d
}

/// The report of a mesh.
pub fn report(ms: &TetMesh) -> Report {
    let n = ms.tets.len();
    let vals: Vec<[f64; 4]> = (0..n).map(|e| element(ms, e)).collect();
    let col = |i: usize| vals.iter().map(|v| v[i]).collect::<Vec<f64>>();
    let metrics = vec![
        metric("sj", "Scaled Jacobian", if ms.hex { "det of the three edges at a corner over the product of their lengths, the smallest of the 8 corners (corner nodes)" } else { "√2 × det of the three edges at a corner over the product of their lengths, the smallest of the 4 corners (corner nodes)" }, &col(0), &SJ_EDGES, true),
        metric("aspect", "Aspect ratio", if ms.hex { "the longest of the three mean edge lengths over the shortest" } else { "the longest edge over 2√6 × the inradius" }, &col(1), &AR_EDGES, false),
        metric("shape", "Shape (Knupp)", "the harmonic mean over the corners of 3 det(T)^(2/3) / |T|², T the corner matrix against the ideal element", &col(2), &SJ_EDGES, true),
        metric("skew", "Skew (Knupp)", "the shape metric of the corner matrices with unit edges: only the angles count", &col(3), &SJ_EDGES, true),
    ];
    let inv = (0..n).filter(|&e| inverted(ms, e)).count();
    let uses = facet_uses(ms);
    let nonmanifold = uses.values().filter(|&&c| c > 2).count();
    let mut used = vec![false; ms.nodes.len()];
    for el in &ms.tets {
        for &q in el {
            if let Some(u) = used.get_mut(q as usize) {
                *u = true;
            }
        }
    }
    let unused = used.iter().filter(|u| !**u).count();
    // The outer surface: facets used once; each of their edges should be on exactly two.
    let nc = ms.facet_corners();
    let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
    let mut boundary: HashMap<[u32; 4], (usize, usize)> = HashMap::new();
    for e in 0..n {
        for k in 0..ms.faces_per() {
            let f = ms.facet(e, k);
            let mut c = [u32::MAX; 4];
            c[..nc].copy_from_slice(&f[..nc]);
            c.sort_unstable();
            if uses.get(&c) == Some(&1) {
                boundary.insert(c, (e, k));
            }
        }
    }
    for &(e, k) in boundary.values() {
        let f = ms.facet(e, k);
        for r in 0..nc {
            let (a, b) = (f[r], f[(r + 1) % nc]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let open_edges = edges.values().filter(|&&c| c != 2).count();
    let vol = volume(ms);
    let gv = ms.geom_volume.filter(|v| *v > 0.0);
    Report {
        kind: ms.kind(),
        elements: n,
        nodes: ms.nodes.len(),
        metrics,
        inverted: inv,
        duplicate: duplicates(ms),
        nonmanifold,
        unused,
        open_edges,
        volume: vol,
        geometry_volume: gv,
        volume_error: gv.map(|g| (vol - g) / g),
    }
}

/// Refuse a mesh that cannot be solved: elements inside out, repeated, or faces shared by more
/// than two elements.
pub fn refuse(ms: &TetMesh) -> Result<(), String> {
    let n = ms.tets.len();
    if let Some(e) = (0..n).find(|&e| inverted(ms, e)) {
        return Err(format!("The mesh has an element turned inside out or folded (element {}, and {} in all); it is refused before solving. Remesh it.", e + 1, (0..n).filter(|&e| inverted(ms, e)).count()));
    }
    let d = duplicates(ms);
    if d > 0 {
        return Err(format!("The mesh has {d} element{} on the same nodes as another; it is refused before solving. Remesh it, or import a mesh without repeated elements.", if d == 1 { "" } else { "s" }));
    }
    let nm = facet_uses(ms).values().filter(|&&c| c > 2).count();
    if nm > 0 {
        return Err(format!("The mesh has {nm} face{} shared by more than two elements (elements overlap there); it is refused before solving. Remesh it.", if nm == 1 { "" } else { "s" }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ideal_elements_score_one_and_broken_meshes_are_caught() {
        // A unit cube in 2 × 2 × 2 bricks: every metric 1, closed, the volume 1.
        let ms = crate::solids::tet::hex_grid([2, 2, 2], 1, |p| p).unwrap();
        let r = report(&ms);
        for m in &r.metrics {
            assert!((m.min - 1.0).abs() < 1e-12 && (m.max - 1.0).abs() < 1e-12, "{} {} {}", m.key, m.min, m.max);
        }
        assert_eq!((r.inverted, r.duplicate, r.nonmanifold, r.unused, r.open_edges), (0, 0, 0, 0, 0));
        assert!((r.volume - 1.0).abs() < 1e-12);
        // A brick stretched 4:1 along x: aspect 4, still square corners (scaled Jacobian 1).
        let long = crate::solids::tet::hex_grid([1, 1, 1], 1, |p| [4.0 * p[0], p[1], p[2]]).unwrap();
        let r = report(&long);
        assert!((r.metrics[1].max - 4.0).abs() < 1e-12 && (r.metrics[0].min - 1.0).abs() < 1e-12 && (r.metrics[3].min - 1.0).abs() < 1e-12);
        assert!(r.metrics[2].min < 1.0, "the shape metric sees the stretch");
        // A sheared brick: skew below 1, the scaled Jacobian cos of the angle.
        let sh = crate::solids::tet::hex_grid([1, 1, 1], 1, |p| [p[0] + 0.5 * p[1], p[1], p[2]]).unwrap();
        let r = report(&sh);
        assert!((r.metrics[0].min - 1.0 / 1.25f64.sqrt()).abs() < 1e-12 && r.metrics[3].min < 1.0);
        // A regular tetrahedron: every metric 1.
        let s = 1.0 / 2f64.sqrt();
        let mut t = TetMesh { nodes: vec![[1.0, 0.0, -s], [-1.0, 0.0, -s], [0.0, 1.0, s], [0.0, -1.0, s]], tets: vec![vec![0, 1, 2, 3]], order: 1, material: 1, ..Default::default() };
        t = t.finish(vec![]).unwrap();
        let r = report(&t);
        for m in &r.metrics {
            assert!((m.min - 1.0).abs() < 1e-12, "tetrahedron {} {}", m.key, m.min);
        }
        // The cube in six tetrahedra about its diagonal: volume 1, closed.
        let six = crate::solids::tet::grid([1, 1, 1], 1, |p| p).unwrap();
        let r = report(&six);
        assert_eq!((six.tets.len(), r.open_edges, r.nonmanifold), (6, 0, 0));
        assert!((r.volume - 1.0).abs() < 1e-12);
        // A repeated element is refused; so is a face shared by three elements; an unused node
        // and an open surface are reported.
        let mut dup = ms.clone();
        dup.tets.push(dup.tets[0].clone());
        assert!(refuse(&dup).unwrap_err().contains("same nodes"));
        // Its three faces inside the cube are now on three elements each.
        assert_eq!(report(&dup).nonmanifold, 3);
        let mut more = six.clone();
        more.nodes.push([9.0, 9.0, 9.0]);
        assert_eq!(report(&more).unused, 1);
        // Two tetrahedra meeting only along an edge: that edge is on four faces of the outer
        // surface, which is not a closed surface of one solid.
        let bow = TetMesh { nodes: vec![[0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], tets: vec![vec![0, 2, 3, 1], vec![0, 4, 5, 1]], order: 1, material: 1, ..Default::default() };
        assert_eq!(report(&bow).open_edges, 1);
        // A solve on a mesh with a repeated element is refused before anything is solved.
        let mut m = crate::model::Model::new(crate::model::Analysis::Solid);
        m.volume = Some(Box::new(dup.clone()));
        let e = crate::solids::tet::solve(&m).unwrap_err();
        assert!(e.contains("refused before solving"), "{e}");
        m.analysis = crate::model::Analysis::SolidHeat;
        assert!(crate::solids::tet::heat(&m).unwrap_err().contains("refused before solving"));
        // An element turned inside out (two corners swapped by hand) is refused.
        let mut bad = ms.clone();
        bad.tets[0].swap(0, 1);
        assert!(refuse(&bad).unwrap_err().contains("inside out"));
    }
}
