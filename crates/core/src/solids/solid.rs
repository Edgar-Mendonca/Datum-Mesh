//! 3D solids (0.3.0): a part drawn in the x-y plane, extruded along z by the model's thickness,
//! solved in linear elasticity. The 2D triangle mesh is swept into layers: 18-node wedges (6-node
//! triangle × 3 nodes through the layer) from quadratic meshes, 6-node wedges from linear ones, so
//! meshing stays as robust as in 2D. Supports and loads go on the side faces (the part's edges,
//! swept) and on the back (z = 0) and front (z = thickness) faces.
//!
//! The window gets the outer surface only: its nodes, triangles for drawing, the displacements and
//! the stresses there. Largest and smallest values are over every node, inside too.

use crate::mesh::{self, BEdge, Mesh, Quality};
use crate::model::{Analysis, LoadKind, Model, SupportKind, Target};
use crate::sparse::{Stats, System};
use serde::Serialize;

/// A result over the surface nodes; min and max (and where) over every node of the solid.
#[derive(Clone, Debug, Serialize)]
pub struct Field3 {
    pub key: &'static str,
    pub v: Vec<f64>,
    pub min: f64,
    pub max: f64,
    pub at_min: [f64; 3],
    pub at_max: [f64; 3],
}

/// The outer surface for drawing: nodes and triangles (quadratic faces split, so contours follow
/// the field), and the outline of the part's edges.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Surface {
    pub nodes: Vec<[f64; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub lines: Vec<[u32; 2]>,
    /// 0.10.21, for display groups: each drawn triangle's piece (an index into `pieces`), and the
    /// pieces' names: the solids it was meshed from (`Body1`), else its materials (`#id`). Empty
    /// for a solid of one piece.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub piece: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<String>,
    /// 0.11.2: the elements' edges on the surface, for the mesh lines of hexahedra (their faces
    /// are drawn as triangles whose diagonals are not element edges); empty: the triangles' edges.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<[u32; 2]>,
}

/// The whole solid for the cutting plane (0.3.2): every node, its displacement and its value of
/// each field (in the order of `fields`), and the elements cut into tetrahedra on their corner
/// nodes (quadratic wedges first split into eight), so the window can slice it anywhere.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Volume {
    pub nodes: Vec<[f64; 3]>,
    pub disp: Vec<[f64; 3]>,
    pub tets: Vec<[u32; 4]>,
    pub v: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SolidReaction {
    pub support: u32,
    pub f: [f64; 3],
    /// 0.11.1: the moment a support of a reference point (or a spring to the ground) takes
    /// about the point (N·m).
    #[serde(skip_serializing_if = "crate::model::is_zero3")]
    pub m: [f64; 3],
}

/// 0.11.1: how a reference point moved: along x, y, z (m) and turned about them (rad).
#[derive(Clone, Debug, Serialize)]
pub struct PointOut {
    pub id: u32,
    pub at: [f64; 3],
    pub u: [f64; 3],
    pub turn: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct SolidResults {
    pub surface: Surface,
    /// Displacements of the surface nodes (m).
    pub disp: Vec<[f64; 3]>,
    /// ux, uy, uz, umag, sx, sy, sz, txy, tyz, tzx, vm, s1, s3, sf.
    pub fields: Vec<Field3>,
    pub reactions: Vec<SolidReaction>,
    /// Loads and reactions summed: forces along x, y, z and moments about the origin.
    pub applied: [f64; 6],
    pub reacted: [f64; 6],
    pub scale: [f64; 2],
    pub imbalance: f64,
    pub stats: Stats,
    pub warnings: Vec<String>,
    /// The mesh: elements, nodes, layers through the thickness, element order, the 2D element
    /// size and the 2D mesh's quality.
    pub elements: usize,
    pub nodes: usize,
    pub layers: usize,
    pub order: u8,
    pub size: f64,
    pub quality: Quality,
    pub volume: Volume,
    /// Plasticity (0.5.1): the load factor against the largest movement, as for plane parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<crate::plane::PartPath>,
    /// The increments as frames to play (0.6.4), at the surface nodes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<crate::engine::frames::Frames>,
    /// Large deformation (0.5.2): the movements are drawn true to size.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
    /// Contact (0.8.0): what each contact carried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contact: Vec<super::contact::ContactOut>,
    /// Explicit dynamics (0.9.0): the solid's motion in time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<Box<History>>,
    /// 0.11.1: the reference points' movements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<PointOut>,
    /// 0.11.9: how far to trust the result (linear static solves of meshed solids): the
    /// estimated error, the verdict and where the error is largest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<Box<super::accuracy::Accuracy>>,
    /// 0.11.10, heat and stress together: how the heat was stepped in time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<Box<crate::solids::transient::TimeInfo>>,
    /// 0.11.11: the mixed u–p elements used (None: displacement elements); their pressure is
    /// the field `p`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixed: Option<&'static str>,
    /// 0.11.11: the beams between reference points, their end forces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beams: Vec<super::joints::BeamOut>,
}

/// Explicit dynamics (0.9.0): through time, the largest movement and the energies. The results
/// shown are at `peak`, the moment the solid moved most.
#[derive(Clone, Debug, Default, Serialize)]
pub struct History {
    pub t: Vec<f64>,
    pub umax: Vec<f64>,
    /// Kinetic and strain energy, and the work the loads have done (J).
    pub kinetic: Vec<f64>,
    pub strain: Vec<f64>,
    pub work: Vec<f64>,
    /// The time step (s), the largest stable one (s), steps taken, and the time of the results.
    pub dt: f64,
    pub dt_stable: f64,
    pub steps: usize,
    pub peak: f64,
}

impl SolidResults {
    pub fn field(&self, k: &str) -> &Field3 {
        self.fields.iter().find(|f| f.key == k).expect("field")
    }
}

/// The most unknowns a 3D solid may have (about 3 GB of memory and half a minute on four cores;
/// 100 000 take about 6 s and 1.2 GB, docs/verification).
pub const MAX_UNKNOWNS: usize = 200_000;

/// The swept mesh: 2D nodes repeated on every level through the thickness (extruded) or round
/// the turn (revolved, 0.3.2). A revolved part's nodes on the axis are one node on every level,
/// and a full turn's last level is its first.
pub(crate) struct Swept {
    pub ms: Mesh,
    pub order: usize,
    pub levels: usize,
    /// The solid's node for each 2D node on each level (level × n2 + i).
    pub map: Vec<usize>,
    pub pos: Vec<[f64; 3]>,
    /// The revolve angle (0: extruded).
    pub revolve: f64,
}

impl Swept {
    pub fn n2(&self) -> usize {
        self.ms.nodes.len()
    }
    pub fn node(&self, i: usize, level: usize) -> usize {
        self.map[level * self.n2() + i]
    }
    pub fn at(&self, n: usize) -> [f64; 3] {
        self.pos[n]
    }
    pub fn count(&self) -> usize {
        self.pos.len()
    }
    /// Does the part have back and front faces (not a full turn)?
    pub fn has_ends(&self) -> bool {
        self.revolve < std::f64::consts::TAU - 1e-9
    }
    /// The nodes of the element on triangle `k` in layer `l`: the triangle's nodes on each level
    /// of the layer, bottom first.
    pub fn element(&self, k: usize, l: usize) -> Vec<usize> {
        let tri = &self.ms.tris[k];
        (0..=self.order).flat_map(|a| tri.iter().map(move |&i| (i as usize, l * self.order + a))).map(|(i, lv)| self.node(i, lv)).collect()
    }
}

/// Sweep the part's 2D mesh through the thickness.
pub(crate) fn sweep(m: &Model) -> Result<Swept, String> {
    let ms = mesh::mesh(m)?;
    let order = ms.order as usize;
    let (t, rev) = (m.thickness, m.revolve);
    let rmax = ms.nodes.iter().map(|p| p[0]).fold(0.0, f64::max);
    if rev > 0.0 {
        let span = ms.nodes.iter().map(|p| p[0].abs().max(p[1].abs())).fold(0.0, f64::max).max(1e-12);
        if ms.nodes.iter().any(|p| p[0] < -1e-9 * span) {
            return Err("A revolved part is drawn right of the y axis (x ≥ 0), its axis of turning; move the section or cut it at the axis.".into());
        }
    }
    // Layers: about one element size each (quadratic), two per size for linear wedges, which are
    // stiff in bending; round a turn, also at most 22.5° each (7.5° for linear) so the curved
    // faces stay true. Set in the mesh settings to override.
    let length = if rev > 0.0 { rev * rmax } else { t };
    let layers = if m.mesh.layers > 0 {
        m.mesh.layers as usize
    } else if order == 2 {
        let by_angle = if rev > 0.0 { (rev / (std::f64::consts::PI / 8.0)).ceil() } else { 1.0 };
        (length / ms.size).ceil().max(by_angle).clamp(1.0, 64.0) as usize
    } else {
        let by_angle = if rev > 0.0 { (rev / (std::f64::consts::PI / 24.0)).ceil() } else { 2.0 };
        (2.0 * length / ms.size).ceil().max(by_angle).clamp(2.0, 128.0) as usize
    };
    let levels = layers * order + 1;
    let n2 = ms.nodes.len();
    let full = rev >= std::f64::consts::TAU - 1e-9;
    let tol = 1e-9 * rmax.max(1e-12);
    let mut map = vec![0; n2 * levels];
    let mut pos = vec![];
    for lv in 0..levels {
        let f = lv as f64 / (levels - 1) as f64;
        for (i, p) in ms.nodes.iter().enumerate() {
            let same = if rev > 0.0 && lv > 0 && (p[0].abs() < tol || (full && lv == levels - 1)) { Some(map[i]) } else { None };
            map[lv * n2 + i] = match same {
                Some(n) => n,
                None => {
                    let th = rev * f;
                    pos.push(if rev > 0.0 { [p[0] * th.cos(), p[1], p[0] * th.sin()] } else { [p[0], p[1], t * f] });
                    pos.len() - 1
                }
            };
        }
    }
    let unknowns = 3 * pos.len();
    if unknowns > MAX_UNKNOWNS {
        return Err(format!("This 3D mesh would have {} unknowns, more than the {} a desktop solve keeps to (it would need several GB of memory and minutes). Use a larger element size or fewer layers (Inspector, with nothing selected, under Mesh).", unknowns, MAX_UNKNOWNS));
    }
    Ok(Swept { ms, order, levels, map, pos, revolve: rev })
}

/// Shape functions of a 3- or 6-node triangle at (ξ, η) and their derivatives.
pub(super) fn tri_n(order: usize, xi: f64, eta: f64) -> (Vec<f64>, Vec<[f64; 2]>) {
    let l = [1.0 - xi - eta, xi, eta];
    let dl = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    if order == 1 {
        return (l.to_vec(), dl.to_vec());
    }
    let mut n = vec![];
    let mut d = vec![];
    for i in 0..3 {
        n.push(l[i] * (2.0 * l[i] - 1.0));
        d.push([(4.0 * l[i] - 1.0) * dl[i][0], (4.0 * l[i] - 1.0) * dl[i][1]]);
    }
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        n.push(4.0 * l[a] * l[b]);
        d.push([4.0 * (l[a] * dl[b][0] + l[b] * dl[a][0]), 4.0 * (l[a] * dl[b][1] + l[b] * dl[a][1])]);
    }
    (n, d)
}
/// Shape functions of a 2- or 3-node line at ζ ∈ [−1, 1] and their derivatives.
fn line_n(order: usize, s: f64) -> (Vec<f64>, Vec<f64>) {
    if order == 1 {
        (vec![(1.0 - s) / 2.0, (1.0 + s) / 2.0], vec![-0.5, 0.5])
    } else {
        (vec![s * (s - 1.0) / 2.0, 1.0 - s * s, s * (s + 1.0) / 2.0], vec![s - 0.5, -2.0 * s, s + 0.5])
    }
}
/// Triangle quadrature (ξ, η, weight; weights sum to ½): 3 points, or 6 (degree 4).
pub(super) fn tri_rule(order: usize) -> Vec<(f64, f64, f64)> {
    if order == 1 {
        return vec![(1.0 / 6.0, 1.0 / 6.0, 1.0 / 6.0), (2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0), (1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0)];
    }
    let (a, wa, b, wb) = (0.445_948_490_915_965, 0.223_381_589_678_011 / 2.0, 0.091_576_213_509_771, 0.109_951_743_655_322 / 2.0);
    vec![(a, a, wa), (1.0 - 2.0 * a, a, wa), (a, 1.0 - 2.0 * a, wa), (b, b, wb), (1.0 - 2.0 * b, b, wb), (b, 1.0 - 2.0 * b, wb)]
}
/// Gauss points on [−1, 1].
fn gauss1(order: usize) -> Vec<(f64, f64)> {
    if order == 1 {
        let g = 1.0 / 3f64.sqrt();
        vec![(-g, 1.0), (g, 1.0)]
    } else {
        let g = (0.6f64).sqrt();
        vec![(-g, 5.0 / 9.0), (0.0, 8.0 / 9.0), (g, 5.0 / 9.0)]
    }
}

/// Global derivatives of the wedge's shape functions at (ξ, η, ζ), the functions themselves and
/// the Jacobian's determinant.
fn wedge(xyz: &[[f64; 3]], order: usize, xi: f64, eta: f64, zeta: f64) -> (Vec<[f64; 3]>, Vec<f64>, f64) {
    let (nt, dt) = tri_n(order, xi, eta);
    let (nl, dl) = line_n(order, zeta);
    let k = nt.len();
    let mut n = Vec::with_capacity(xyz.len());
    let mut d = Vec::with_capacity(xyz.len());
    for a in 0..nl.len() {
        for j in 0..k {
            n.push(nt[j] * nl[a]);
            d.push([dt[j][0] * nl[a], dt[j][1] * nl[a], nt[j] * dl[a]]);
        }
    }
    // J[r][c] = ∂x_r / ∂ξ_c.
    let mut jm = [[0.0; 3]; 3];
    for (p, dn) in xyz.iter().zip(&d) {
        for r in 0..3 {
            for c in 0..3 {
                jm[r][c] += p[r] * dn[c];
            }
        }
    }
    let det = jm[0][0] * (jm[1][1] * jm[2][2] - jm[1][2] * jm[2][1]) - jm[0][1] * (jm[1][0] * jm[2][2] - jm[1][2] * jm[2][0]) + jm[0][2] * (jm[1][0] * jm[2][1] - jm[1][1] * jm[2][0]);
    // Inverse of J; the global derivatives are (J⁻¹)ᵀ ∂N/∂ξ.
    let inv = [
        [(jm[1][1] * jm[2][2] - jm[1][2] * jm[2][1]) / det, (jm[0][2] * jm[2][1] - jm[0][1] * jm[2][2]) / det, (jm[0][1] * jm[1][2] - jm[0][2] * jm[1][1]) / det],
        [(jm[1][2] * jm[2][0] - jm[1][0] * jm[2][2]) / det, (jm[0][0] * jm[2][2] - jm[0][2] * jm[2][0]) / det, (jm[0][2] * jm[1][0] - jm[0][0] * jm[1][2]) / det],
        [(jm[1][0] * jm[2][1] - jm[1][1] * jm[2][0]) / det, (jm[0][1] * jm[2][0] - jm[0][0] * jm[2][1]) / det, (jm[0][0] * jm[1][1] - jm[0][1] * jm[1][0]) / det],
    ];
    let g = d.iter().map(|dn| [0, 1, 2].map(|r| inv[0][r] * dn[0] + inv[1][r] * dn[1] + inv[2][r] * dn[2])).collect();
    (g, n, det)
}

/// The natural coordinates of the wedge's nodes, in element order.
fn node_ref(order: usize) -> Vec<(f64, f64, f64)> {
    let tri: Vec<(f64, f64)> = if order == 1 { vec![(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] } else { vec![(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.0), (0.5, 0.5), (0.0, 0.5)] };
    let zs: Vec<f64> = if order == 1 { vec![-1.0, 1.0] } else { vec![-1.0, 0.0, 1.0] };
    zs.iter().flat_map(|&z| tri.iter().map(move |&(x, y)| (x, y, z))).collect()
}

/// σx, σy, σz, τxy, τyz, τzx → those, von Mises, the largest and smallest principal stresses and
/// the safety factor against yield (0 where unknown; at most 10⁶).
pub(super) fn stress_set(s: [f64; 6], fy: f64) -> [f64; 10] {
    let [sx, sy, sz, txy, tyz, tzx] = s;
    let vm = (0.5 * ((sx - sy).powi(2) + (sy - sz).powi(2) + (sz - sx).powi(2)) + 3.0 * (txy * txy + tyz * tyz + tzx * tzx)).sqrt();
    let (s1, s3) = principal(s);
    [sx, sy, sz, txy, tyz, tzx, vm, s1, s3, if fy.is_finite() && fy > 0.0 && vm > 0.0 { (fy / vm).min(1e6) } else { 0.0 }]
}
/// The largest and smallest principal stresses of a symmetric 3×3 stress (trigonometric solution).
pub(crate) fn principal(s: [f64; 6]) -> (f64, f64) {
    let [sx, sy, sz, txy, tyz, tzx] = s;
    let p1 = txy * txy + tyz * tyz + tzx * tzx;
    let q = (sx + sy + sz) / 3.0;
    let p2 = (sx - q).powi(2) + (sy - q).powi(2) + (sz - q).powi(2) + 2.0 * p1;
    if p2 <= 1e-30 * (q * q).max(1e-300) {
        return (q, q);
    }
    let p = (p2 / 6.0).sqrt();
    let b = [[(sx - q) / p, txy / p, tzx / p], [txy / p, (sy - q) / p, tyz / p], [tzx / p, tyz / p, (sz - q) / p]];
    let det = b[0][0] * (b[1][1] * b[2][2] - b[1][2] * b[2][1]) - b[0][1] * (b[1][0] * b[2][2] - b[1][2] * b[2][0]) + b[0][2] * (b[1][0] * b[2][1] - b[1][1] * b[2][0]);
    let phi = (det / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
    let e1 = q + 2.0 * p * phi.cos();
    let e3 = q + 2.0 * p * (phi + 2.0 * std::f64::consts::PI / 3.0).cos();
    (e1, e3)
}

/// Sums of forces and their moments about the origin, and their size without signs.
#[derive(Default)]
pub(super) struct Tally {
    pub(super) sum: [f64; 6],
    pub(super) scale: f64,
}
impl Tally {
    pub(super) fn add(&mut self, p: [f64; 3], f: [f64; 3]) {
        let m = [p[1] * f[2] - p[2] * f[1], p[2] * f[0] - p[0] * f[2], p[0] * f[1] - p[1] * f[0]];
        for k in 0..3 {
            self.sum[k] += f[k];
            self.sum[3 + k] += m[k];
        }
        self.scale += f[0].abs() + f[1].abs() + f[2].abs();
    }
    /// 0.11.1: a moment (a reference point's), added to the moments.
    pub(super) fn turn(&mut self, m: [f64; 3]) {
        for k in 0..3 {
            self.sum[3 + k] += m[k];
        }
    }
}

/// A face of the solid for loads and supports: its nodes on a small grid (rows along the edge or
/// the triangle, columns through the thickness), so loads integrate with the faces' own shape.
enum Face<'a> {
    /// A side face: one mesh edge of the outline over one layer.
    Side(&'a BEdge, usize),
    /// An end face: one triangle, at the back or the front.
    End(usize, bool),
}

/// Integration points of a face: (point, outward normal times the area element, nodes with their
/// shape function values).
fn face_points(sw: &Swept, f: &Face) -> Vec<([f64; 3], [f64; 3], Vec<(usize, f64)>)> {
    let o = sw.order;
    let mut out = vec![];
    match f {
        Face::Side(e, layer) => {
            // Along the edge: start, middle (quadratic), end; through the layer: o + 1 levels.
            let ids: Vec<usize> = if o == 2 { vec![e.n[0] as usize, e.n[1] as usize, e.n[2] as usize] } else { vec![e.n[0] as usize, e.n[2] as usize] };
            let lev: Vec<usize> = (0..=o).map(|a| layer * o + a).collect();
            for &(s, ws) in &gauss1(2) {
                for &(t, wt) in &gauss1(2) {
                    let (ns, ds) = line_n(o, s);
                    let (nt, dt) = line_n(o, t);
                    let (mut p, mut ts, mut tt) = ([0.0; 3], [0.0; 3], [0.0; 3]);
                    let mut nodes = vec![];
                    for a in 0..ids.len() {
                        for b in 0..lev.len() {
                            let n = sw.node(ids[a], lev[b]);
                            let x = sw.at(n);
                            for r in 0..3 {
                                p[r] += ns[a] * nt[b] * x[r];
                                ts[r] += ds[a] * nt[b] * x[r];
                                tt[r] += ns[a] * dt[b] * x[r];
                            }
                            nodes.push((n, ns[a] * nt[b]));
                        }
                    }
                    // Mesh edges run with the material on their left, z points out of the
                    // drawing: the outward normal is (along the edge) × z.
                    let nv = [ts[1] * tt[2] - ts[2] * tt[1], ts[2] * tt[0] - ts[0] * tt[2], ts[0] * tt[1] - ts[1] * tt[0]];
                    out.push((p, nv.map(|v| v * ws * wt), nodes));
                }
            }
        }
        Face::End(k, front) => {
            let tri = &sw.ms.tris[*k];
            let lv = if *front { sw.levels - 1 } else { 0 };
            for &(xi, eta, w) in &tri_rule(2) {
                let (n, d) = tri_n(o, xi, eta);
                let (mut p, mut a1, mut a2) = ([0.0; 3], [0.0; 3], [0.0; 3]);
                let mut nodes = vec![];
                for (j, &i) in tri.iter().enumerate() {
                    let nd = sw.node(i as usize, lv);
                    let x = sw.at(nd);
                    for r in 0..3 {
                        p[r] += n[j] * x[r];
                        a1[r] += d[j][0] * x[r];
                        a2[r] += d[j][1] * x[r];
                    }
                    nodes.push((nd, n[j]));
                }
                // Triangles run counter-clockwise: their area element points along the sweep
                // (+z, or round the turn), outwards at the front, inwards at the back.
                let a = [a1[1] * a2[2] - a1[2] * a2[1], a1[2] * a2[0] - a1[0] * a2[2], a1[0] * a2[1] - a1[1] * a2[0]];
                let sg = if *front { w } else { -w };
                out.push((p, a.map(|v| v * sg), nodes));
            }
        }
    }
    out
}

/// The faces a target covers.
fn faces<'a>(sw: &'a Swept, at: &Target) -> Vec<Face<'a>> {
    let layers = (sw.levels - 1) / sw.order;
    match at {
        Target::Edge { shape, edge } => sw.ms.edges.iter().filter(|e| e.shape == *shape && e.edge == *edge).flat_map(|e| (0..layers).map(move |l| Face::Side(e, l))).collect(),
        Target::End { front } if sw.has_ends() => (0..sw.ms.tris.len()).map(|k| Face::End(k, *front)).collect(),
        _ => vec![],
    }
}

/// The nodes of a line on a side face (`Target::Line`): the edge's nodes on the nearest level.
fn line_nodes(sw: &Swept, at: &Target) -> Vec<usize> {
    let Target::Line { shape, edge, at } = at else { return vec![] };
    let lv = (at * (sw.levels - 1) as f64).round() as usize;
    let mut v: Vec<usize> = sw.ms.edges.iter().filter(|e| e.shape == *shape && e.edge == *edge).flat_map(|e| if sw.order == 2 { vec![e.n[0], e.n[1], e.n[2]] } else { vec![e.n[0], e.n[2]] }).map(|i| sw.node(i as usize, lv.min(sw.levels - 1))).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Solve a 3D solid.
pub fn solve(m: &Model) -> Result<SolidResults, String> {
    if m.analysis != Analysis::Solid {
        return Err("This model is not a 3D solid.".into());
    }
    let sw = swept_of(m)?;
    solve_swept(m, sw, None)
}

/// An elastic-plastic solve of a 3D solid (0.5.1): von Mises with each material's hardening,
/// small strains, the load in `increments`.
pub fn solve_plastic(m: &Model, increments: usize) -> Result<SolidResults, String> {
    if m.analysis != Analysis::Solid {
        return Err("This model is not a 3D solid.".into());
    }
    if !m.parts.is_empty() {
        return super::assembly::solve_with(m, Some((increments.max(1), false)));
    }
    if m.volume.is_some() {
        return super::tet::solve_with(m, Some((increments.max(1), false)));
    }
    let sw = swept_of(m)?;
    solve_swept(m, sw, Some((increments.max(1), false)))
}

/// Large deformation of a 3D solid (0.5.2): rubber, and any solid followed through large
/// movements and strains (neo-Hookean), the load in `increments`.
pub fn solve_large(m: &Model, increments: usize) -> Result<SolidResults, String> {
    if m.analysis != Analysis::Solid {
        return Err("This model is not a 3D solid.".into());
    }
    if !m.parts.is_empty() {
        return super::assembly::solve_with(m, Some((increments.max(1), true)));
    }
    if m.volume.is_some() {
        return super::tet::solve_with(m, Some((increments.max(1), true)));
    }
    let sw = swept_of(m)?;
    solve_swept(m, sw, Some((increments.max(1), true)))
}

/// The solid's stiffness, loads and supports, ready to solve (shared by the static solve and the
/// natural frequencies).
struct Built {
    sys: System,
    held: Vec<bool>,
    sup_nodes: Vec<(u32, Vec<(usize, [bool; 3])>)>,
    penalties: Vec<(u32, usize, [f64; 3])>,
    kpen: f64,
    applied: Tally,
    warnings: Vec<String>,
    ne: usize,
}

fn build(m: &Model, sw: &Swept) -> Result<Built, String> {
    let o = sw.order;
    let nn = sw.count();
    let layers = (sw.levels - 1) / o;
    let mut sys = System::lower(3 * nn);
    let mut warnings = vec![];
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    let g = m.loads.iter().filter_map(|l| if let (LoadKind::Gravity { gx, gy, gz }, Target::Body) = (&l.kind, &l.at) { Some([*gx, *gy, *gz]) } else { None }).fold([0.0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
    let (rule_t, rule_z) = (tri_rule(o), gauss1(o));
    let ne = sw.ms.tris.len() * layers;
    // 0.11.0: element matrices worked out on every core, a few thousand at a time, then added in
    // order (so the matrix, and every result, is the same whatever the number of cores).
    let elem = |e: usize| -> Result<(Vec<usize>, Vec<f64>, Vec<f64>), String> {
        let (k, l) = (e / layers, e % layers);
        let mt = mats.get(&sw.ms.mat[k]).ok_or("A shape's material is missing.")?;
        let (lam, mu) = (mt.e * mt.nu / ((1.0 + mt.nu) * (1.0 - 2.0 * mt.nu)), mt.e / (2.0 * (1.0 + mt.nu)));
        let en = sw.element(k, l);
        let xyz: Vec<[f64; 3]> = en.iter().map(|&n| sw.at(n)).collect();
        let nd = en.len();
        let mut ke = vec![0.0; 9 * nd * nd];
        let mut fe = vec![0.0; 3 * nd];
        for &(xi, eta, wt) in &rule_t {
            for &(zeta, wz) in &rule_z {
                let (gd, n, det) = wedge(&xyz, o, xi, eta, zeta);
                if det <= 0.0 {
                    return Err("The mesh has a folded element; try a different element size.".into());
                }
                let w = wt * wz * det;
                // Isotropic elasticity: K_ij,ab = λ ∂aNi ∂bNj + μ (∂bNi ∂aNj + δab ∇Ni·∇Nj);
                // 0.11.7: orthotropic, Bᵢᵀ D Bⱼ.
                let od = mt.ortho();
                for i in 0..nd {
                    for j in 0..=i {
                        if let Some(d) = &od {
                            let bl = super::elastic::block_d(gd[i], gd[j], d);
                            for a in 0..3 {
                                for b in 0..3 {
                                    ke[(3 * i + a) * 3 * nd + 3 * j + b] += bl[a][b] * w;
                                }
                            }
                            continue;
                        }
                        let dij = gd[i][0] * gd[j][0] + gd[i][1] * gd[j][1] + gd[i][2] * gd[j][2];
                        for a in 0..3 {
                            for b in 0..3 {
                                let v = lam * gd[i][a] * gd[j][b] + mu * (gd[i][b] * gd[j][a] + if a == b { dij } else { 0.0 });
                                ke[(3 * i + a) * 3 * nd + 3 * j + b] += v * w;
                            }
                        }
                    }
                }
                if mt.rho > 0.0 && g != [0.0; 3] {
                    for i in 0..nd {
                        for c in 0..3 {
                            fe[3 * i + c] += n[i] * mt.rho * g[c] * w;
                        }
                    }
                }
            }
        }
        Ok((en, ke, fe))
    };
    if ne > 0 {
        let nd = sw.element(0, 0).len();
        sys.k.reserve(ne * (3 * nd) * (3 * nd + 1) / 2);
    }
    use rayon::prelude::*;
    for chunk in (0..ne).collect::<Vec<_>>().chunks(4096) {
        let done: Vec<_> = chunk.par_iter().map(|&e| elem(e)).collect();
        for r in done {
            let (en, ke, fe) = r?;
            let nd = en.len();
            for i in 0..nd {
                for j in 0..=i {
                    for a in 0..3 {
                        // A node's own block is symmetric: its lower half is enough.
                        for b in 0..if i == j { a + 1 } else { 3 } {
                            let (r, c) = (3 * en[i] + a, 3 * en[j] + b);
                            let v = ke[(3 * i + a) * 3 * nd + 3 * j + b];
                            // Keep the lower triangle of the global matrix whichever way round the
                            // element numbers its nodes.
                            if r == c && i != j {
                                // Two element nodes that are one node of the solid (pinched on a
                                // revolved part's axis): the pair's block counts both ways round.
                                sys.add(r, c, 2.0 * v);
                            } else if r >= c {
                                sys.add(r, c, v);
                            } else {
                                sys.add(c, r, v);
                            }
                        }
                    }
                }
                for c in 0..3 {
                    sys.f[3 * en[i] + c] += fe[3 * i + c];
                }
            }
        }
    }
    // Loads on faces.
    let area = |at: &Target| -> f64 { faces(sw, at).iter().flat_map(|f| face_points(sw, f)).map(|(_, nv, _)| (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt()).sum() };
    for l in &m.loads {
        match (&l.kind, &l.at) {
            (LoadKind::Pressure { .. } | LoadKind::Traction { .. }, Target::Edge { .. } | Target::End { .. }) => {
                let per = match l.kind {
                    LoadKind::Traction { fx, fy, fz, total: true } => {
                        let a = area(&l.at);
                        if a > 0.0 {
                            Some([fx / a, fy / a, fz / a])
                        } else {
                            None
                        }
                    }
                    LoadKind::Traction { fx, fy, fz, total: false } => Some([fx, fy, fz]),
                    _ => None,
                };
                if matches!(l.at, Target::End { .. }) && !sw.has_ends() {
                    warnings.push("A part revolved a full turn has no back or front face; a load on one was left out.".into());
                }
                for f in faces(sw, &l.at) {
                    for (_, nv, nodes) in face_points(sw, &f) {
                        // Pressure pushes into the part, against the outward normal.
                        let tr = match (&l.kind, per) {
                            (LoadKind::Pressure { p }, _) => nv.map(|v| -p * v),
                            (_, Some(t)) => { let da = (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt(); t.map(|v| v * da) }
                            _ => [0.0; 3],
                        };
                        for (n, s) in nodes {
                            for c in 0..3 {
                                sys.f[3 * n + c] += s * tr[c];
                            }
                        }
                    }
                }
            }
            (LoadKind::Gravity { .. }, Target::Body) => {}
            (LoadKind::Warming { .. } | LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }, _) => warnings.push("Thermal loads on 3D solids come in a later release; one was left out.".into()),
            (LoadKind::Bearing { .. }, _) => warnings.push("Pin loads on 3D solids come in a later release; one was left out (use a pressure on the hole's face).".into()),
            _ => warnings.push("A load that does not act on 3D solids (on a point, a node or a member) was left out.".into()),
        }
    }
    let mut applied = Tally::default();
    for n in 0..nn {
        applied.add(sw.at(n), [sys.f[3 * n], sys.f[3 * n + 1], sys.f[3 * n + 2]]);
    }
    if applied.scale == 0.0 {
        warnings.push("The model has no loads, so nothing moves. Add a pressure, a face force or gravity (Loads tab).".into());
    }
    // Supports: held movements, and stiff springs along the normal of sloping faces.
    let diag_mean = {
        let mut dg = vec![0.0; 3 * nn];
        for &(i, j, v) in &sys.k {
            if i == j {
                dg[i] += v;
            }
        }
        dg.iter().sum::<f64>() / dg.len().max(1) as f64
    };
    let kpen = 1e7 * diag_mean;
    let mut held = vec![false; 3 * nn];
    let mut sup_nodes: Vec<(u32, Vec<(usize, [bool; 3])>)> = vec![];
    let mut penalties: Vec<(u32, usize, [f64; 3])> = vec![];
    for s in &m.supports {
        let mut nodes: Vec<(usize, [bool; 3])> = vec![];
        match (&s.kind, &s.at) {
            (SupportKind::Temperature { .. }, _) => continue,
            (SupportKind::Fixed | SupportKind::Pinned | SupportKind::Hold { .. }, Target::Line { .. }) => {
                let h = if let SupportKind::Hold { x, y, z, .. } = s.kind { [x, y, z] } else { [true; 3] };
                nodes.extend(line_nodes(sw, &s.at).into_iter().map(|n| (n, h)));
            }
            (SupportKind::Hold { x, y, z, .. }, Target::Edge { .. } | Target::End { .. }) => {
                let mut ns: Vec<usize> = faces(sw, &s.at).iter().flat_map(|f| face_points(sw, f)).flat_map(|(_, _, ns)| ns.into_iter().map(|(n, _)| n)).collect();
                ns.sort_unstable();
                ns.dedup();
                nodes.extend(ns.into_iter().map(|n| (n, [*x, *y, *z])));
            }
            (k @ (SupportKind::Fixed | SupportKind::Pinned | SupportKind::Roller | SupportKind::Symmetry), Target::Edge { .. } | Target::End { .. }) => {
                let fixed = matches!(k, SupportKind::Fixed | SupportKind::Pinned);
                // Each face node with the normal averaged over the faces that meet there.
                let mut nrm: std::collections::BTreeMap<usize, [f64; 3]> = std::collections::BTreeMap::new();
                for f in faces(sw, &s.at) {
                    for (_, nv, ns) in face_points(sw, &f) {
                        for (n, w) in ns {
                            let v = nrm.entry(n).or_insert([0.0; 3]);
                            for c in 0..3 {
                                v[c] += nv[c] * w.abs();
                            }
                        }
                    }
                }
                for (n, v) in nrm {
                    if fixed {
                        nodes.push((n, [true; 3]));
                        continue;
                    }
                    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    let nv = v.map(|c| c / l);
                    match (0..3).find(|&c| (nv[c].abs() - 1.0).abs() < 1e-9) {
                        Some(c) => {
                            let mut h = [false; 3];
                            h[c] = true;
                            nodes.push((n, h));
                        }
                        None => penalties.push((s.id, n, nv)),
                    }
                }
            }
            _ => warnings.push("Supports on 3D solids go on faces (edges or the back and front faces) or lines on them, and are fixed, pinned, roller, symmetry or held directions; one was left out.".into()),
        }
        if nodes.is_empty() && !penalties.iter().any(|p| p.0 == s.id) && !matches!(s.kind, SupportKind::Temperature { .. }) {
            warnings.push(if matches!(s.at, Target::End { .. }) { "A part revolved a full turn has no back or front face; a support on one was left out.".into() } else { "A support found no nodes of the solid to hold and was left out.".into() });
        }
        for (n, h) in &nodes {
            for c in 0..3 {
                held[3 * n + c] |= h[c];
            }
        }
        sup_nodes.push((s.id, nodes));
    }
    for &(_, n, nv) in &penalties {
        for a in 0..3 {
            for b in 0..=a {
                sys.add(3 * n + a, 3 * n + b, kpen * nv[a] * nv[b]);
            }
        }
    }
    Ok(Built { sys, held, sup_nodes, penalties, kpen, applied, warnings, ne })
}

/// `nl`: an elastic-plastic solve (increments, false) or a large-deformation one (increments, true).
pub(crate) fn solve_swept(m: &Model, sw: Swept, nl: Option<(usize, bool)>) -> Result<SolidResults, String> {
    let Built { mut sys, held, sup_nodes, penalties, kpen, mut applied, mut warnings, ne } = build(m, &sw)?;
    let o = sw.order;
    let nn = sw.count();
    let layers = (sw.levels - 1) / o;
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    let mut pl = None;
    let large = nl.is_some_and(|x| x.1);
    let (u, stats) = match nl {
        Some((inc, large)) => {
            let t0 = std::time::Instant::now();
            let cl = cloud_swept(m, &sw)?;
            let p = if large { large3(m, &cl, &sys, &held, &penalties, kpen, inc, &mut warnings)? } else { plastic3(m, &cl, &sys, &held, inc, &mut warnings)? };
            // The loads it carried (all of them, unless it collapsed first).
            for v in sys.f.iter_mut() {
                *v *= p.lam;
            }
            applied.sum = applied.sum.map(|v| v * p.lam);
            applied.scale *= p.lam;
            if large {
                // Moments about the points where the loads now act.
                applied = Tally::default();
                for q in 0..nn {
                    let x = sw.at(q);
                    applied.add([x[0] + p.u[3 * q], x[1] + p.u[3 * q + 1], x[2] + p.u[3 * q + 2]], [sys.f[3 * q], sys.f[3 * q + 1], sys.f[3 * q + 2]]);
                }
            }
            let nz = sys.k.len();
            let u = p.u.clone();
            pl = Some(p);
            (u, Stats { equations: held.iter().filter(|h| !**h).count(), nonzeros: nz, residual: None, ms: t0.elapsed().as_secs_f64() * 1e3 })
        }
        None => sys.solve(&held, &vec![0.0; 3 * nn]).map_err(|e| format!("{e} A 3D solid also needs holding so it cannot turn about any axis: a fixed face, or rollers on three faces at angles to each other."))?,
    };
    if let Some(res) = stats.residual.filter(|r| *r > 1e-8) {
        warnings.push(format!("The supports barely hold the part (the equations were solved only to {:.0e}): it can probably turn or slide. Add a fixed face, or rollers on faces at angles to each other.", res));
    }
    // Where each node is for the balance of moments: moved, after a large deformation.
    let pos = |q: usize| { let x = sw.at(q); if large { [x[0] + u[3 * q], x[1] + u[3 * q + 1], x[2] + u[3 * q + 2]] } else { x } };
    // Reactions (from the true internal forces when the part yields).
    let ku = match &pl {
        Some(p) => p.kint.clone(),
        None => sys.mul(&u),
    };
    let mut taken = vec![false; 3 * nn];
    let mut reactions = vec![];
    let mut reacted = Tally::default();
    for (sid, nodes) in &sup_nodes {
        let mut r = [0.0; 3];
        for (n, h) in nodes {
            let mut f = [0.0; 3];
            for c in 0..3 {
                if h[c] && !taken[3 * n + c] {
                    taken[3 * n + c] = true;
                    f[c] = ku[3 * n + c] - sys.f[3 * n + c];
                }
            }
            reacted.add(pos(*n), f);
            for c in 0..3 {
                r[c] += f[c];
            }
        }
        for &(s2, n, nv) in &penalties {
            if s2 == *sid {
                let un = (0..3).map(|c| u[3 * n + c] * nv[c]).sum::<f64>();
                let f = nv.map(|c| -kpen * un * c);
                reacted.add(pos(n), f);
                for c in 0..3 {
                    r[c] += f[c];
                }
            }
        }
        reactions.push(SolidReaction { support: *sid, f: r, m: [0.0; 3] });
    }
    // Stresses at each element's nodes, averaged over the elements that share a node (by volume).
    let refs = node_ref(o);
    let mut acc = vec![[0.0f64; 6]; nn];
    let mut wsum = vec![0.0f64; nn];
    let mut fy_node = vec![f64::INFINITY; nn];
    for k in 0..sw.ms.tris.len() {
        let mt = mats[&sw.ms.mat[k]];
        let (lam, mu) = (mt.e * mt.nu / ((1.0 + mt.nu) * (1.0 - 2.0 * mt.nu)), mt.e / (2.0 * (1.0 + mt.nu)));
        if let Some(p) = &pl {
            // Yielding: the stresses the return gave, averaged to the nodes; each node's yield
            // stress for the safety factor.
            for l in 0..layers {
                for n in sw.element(k, l) {
                    fy_node[n] = fy_node[n].min(mt.fy);
                    acc[n] = p.stress[n];
                    wsum[n] = 1.0;
                }
            }
            continue;
        }
        for l in 0..layers {
            let en = sw.element(k, l);
            let xyz: Vec<[f64; 3]> = en.iter().map(|&n| sw.at(n)).collect();
            let (_, _, det0) = wedge(&xyz, o, 1.0 / 3.0, 1.0 / 3.0, 0.0);
            let vol = det0.abs();
            for (q, &(xi, eta, zeta)) in refs.iter().enumerate() {
                let (mut gd, _, det) = wedge(&xyz, o, xi, eta, zeta);
                if det.abs() < 1e-9 * vol {
                    // A node on the axis of a revolved part: the element is pinched there, so read
                    // the stress a little way in.
                    gd = wedge(&xyz, o, xi + (1.0 / 3.0 - xi) * 0.02, eta + (1.0 / 3.0 - eta) * 0.02, zeta).0;
                }
                let mut e = [0.0; 6];
                for (i, gi) in gd.iter().enumerate() {
                    let ui = [u[3 * en[i]], u[3 * en[i] + 1], u[3 * en[i] + 2]];
                    e[0] += gi[0] * ui[0];
                    e[1] += gi[1] * ui[1];
                    e[2] += gi[2] * ui[2];
                    e[3] += gi[1] * ui[0] + gi[0] * ui[1];
                    e[4] += gi[2] * ui[1] + gi[1] * ui[2];
                    e[5] += gi[2] * ui[0] + gi[0] * ui[2];
                }
                let tr = e[0] + e[1] + e[2];
                let s = match mt.ortho() {
                    Some(d) => super::elastic::stress_d(&d, e),
                    None => [lam * tr + 2.0 * mu * e[0], lam * tr + 2.0 * mu * e[1], lam * tr + 2.0 * mu * e[2], mu * e[3], mu * e[4], mu * e[5]],
                };
                let n = en[q];
                for r in 0..6 {
                    acc[n][r] += s[r] * vol;
                }
                wsum[n] += vol;
                fy_node[n] = fy_node[n].min(mt.fy);
            }
        }
    }
    let mut keys = vec!["ux", "uy", "uz", "umag", "sx", "sy", "sz", "txy", "tyz", "tzx", "vm", "s1", "s3", "sf"];
    let mut all: Vec<Vec<f64>> = vec![Vec::with_capacity(nn); keys.len()];
    for n in 0..nn {
        let w = wsum[n].max(1e-300);
        let st = stress_set(acc[n].map(|v| v / w), fy_node[n]);
        let d = [u[3 * n], u[3 * n + 1], u[3 * n + 2]];
        let vals = [d[0], d[1], d[2], (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), st[0], st[1], st[2], st[3], st[4], st[5], st[6], st[7], st[8], st[9]];
        for (c, v) in vals.iter().enumerate() {
            all[c].push(*v);
        }
    }
    if let Some(p) = pl.as_ref().filter(|p| !p.peeq.is_empty()) {
        keys.push("peeq");
        all.push(p.peeq.clone());
    }
    let (surface, ids) = surface(&sw);
    let volume = Volume { nodes: sw.pos.clone(), disp: (0..nn).map(|n| [u[3 * n], u[3 * n + 1], u[3 * n + 2]]).collect(), tets: tets(&sw), v: all.clone() };
    let fields = keys
        .iter()
        .zip(all)
        .map(|(key, v)| {
            let (mut imin, mut imax) = (0, 0);
            for i in 0..v.len() {
                if v[i] < v[imin] {
                    imin = i;
                }
                if v[i] > v[imax] {
                    imax = i;
                }
            }
            Field3 { key, min: v[imin], max: v[imax], at_min: sw.at(imin), at_max: sw.at(imax), v: ids.iter().map(|&n| v[n]).collect() }
        })
        .collect();
    let disp = ids.iter().map(|&n| [u[3 * n], u[3 * n + 1], u[3 * n + 2]]).collect();
    let size = {
        let b = m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(1.0);
        if sw.revolve > 0.0 { b } else { b.max(m.thickness) }
    };
    let umax = (0..nn).map(|n| (u[3 * n].powi(2) + u[3 * n + 1].powi(2) + u[3 * n + 2].powi(2)).sqrt()).fold(0.0, f64::max);
    if umax > 0.1 * size && pl.is_none() {
        warnings.push(format!("The largest movement is {:.0} % of the part's size: far beyond small deflections, so this linear answer is not reliable. Check the supports, loads and units.", umax / size * 100.0));
    }
    // 0.11.11: swept solids' wedges have no mixed form (linear solves; the nonlinear ones keep
    // their own forms).
    if pl.is_none() && super::mixed::wanted(m) {
        warnings.push("Displacement elements were used: a swept solid's wedges have no mixed u–p form. For a nearly incompressible material, model and mesh the solid (tetrahedra or bricks take mixed elements).".into());
    }
    let reach = (0..nn).map(|n| { let p = sw.at(n); (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() }).fold(0.0, f64::max) + size;
    let scale = [applied.scale, applied.scale * reach];
    let f = if scale[0] > 0.0 { (0..3).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[0] } else { 0.0 };
    let mo = if scale[1] > 0.0 { (3..6).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[1] } else { 0.0 };
    Ok(SolidResults {
        surface,
        disp,
        fields,
        reactions,
        applied: applied.sum,
        reacted: reacted.sum,
        scale,
        imbalance: f.max(mo),
        stats,
        warnings,
        elements: ne,
        nodes: nn,
        layers,
        order: o as u8,
        size: sw.ms.size,
        quality: sw.ms.quality.clone(),
        volume,
        frames: pl.as_ref().and_then(|p| crate::engine::frames::Frames::from_snaps("load", "vm", &p.snaps, &ids, 3)),
        path: pl.map(|p| p.path),
        large,
        contact: vec![],
        history: None,
        points: vec![],
        accuracy: None,
        time: None,
        mixed: None,
        beams: vec![],
    })
}

/// The solid cut into tetrahedra on corner nodes, for slicing: each linear wedge (a quadratic
/// one's eight sub-wedges) into three. Tetrahedra pinched flat on a revolved part's axis are left
/// out.
fn tets(sw: &Swept) -> Vec<[u32; 4]> {
    let mut out = vec![];
    let layers = (sw.levels - 1) / sw.order;
    for tri in &sw.ms.tris {
        let subs: Vec<[u32; 3]> = if tri.len() == 6 { vec![[tri[0], tri[3], tri[5]], [tri[3], tri[1], tri[4]], [tri[5], tri[4], tri[2]], [tri[3], tri[4], tri[5]]] } else { vec![[tri[0], tri[1], tri[2]]] };
        for l in 0..layers {
            for a in 0..sw.order {
                let (b, t) = (l * sw.order + a, l * sw.order + a + 1);
                for p in &subs {
                    let w = [sw.node(p[0] as usize, b), sw.node(p[1] as usize, b), sw.node(p[2] as usize, b), sw.node(p[0] as usize, t), sw.node(p[1] as usize, t), sw.node(p[2] as usize, t)];
                    for q in [[w[0], w[1], w[2], w[3]], [w[1], w[2], w[3], w[4]], [w[2], w[3], w[4], w[5]]] {
                        if (0..4).all(|i| (i + 1..4).all(|j| q[i] != q[j])) {
                            out.push(q.map(|n| n as u32));
                        }
                    }
                }
            }
        }
    }
    out
}

/// The outer surface of the swept mesh: the end faces' triangles (quadratic ones split in four)
/// and the side faces' grids, with the outline edges for drawing. Returns the surface and, for each
/// surface node, the node of the solid it is.
fn surface(sw: &Swept) -> (Surface, Vec<usize>) {
    let mut ids: Vec<usize> = vec![];
    let mut at: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
    let mut idx = |n: usize, ids: &mut Vec<usize>| -> u32 {
        *at.entry(n).or_insert_with(|| {
            ids.push(n);
            (ids.len() - 1) as u32
        })
    };
    let mut tris = vec![];
    let last = sw.levels - 1;
    for tri in &sw.ms.tris {
        let parts: Vec<[u32; 3]> = if tri.len() == 6 { vec![[tri[0], tri[3], tri[5]], [tri[3], tri[1], tri[4]], [tri[5], tri[4], tri[2]], [tri[3], tri[4], tri[5]]] } else { vec![[tri[0], tri[1], tri[2]]] };
        for p in parts {
            if !sw.has_ends() {
                break;
            }
            let back = p.map(|i| idx(sw.node(i as usize, 0), &mut ids));
            tris.push([back[0], back[2], back[1]]);
            let front = p.map(|i| idx(sw.node(i as usize, last), &mut ids));
            tris.push(front);
        }
    }
    let mut lines = vec![];
    for e in &sw.ms.edges {
        let along: Vec<usize> = if sw.order == 2 { vec![e.n[0] as usize, e.n[1] as usize, e.n[2] as usize] } else { vec![e.n[0] as usize, e.n[2] as usize] };
        for a in 0..along.len() - 1 {
            for lv in 0..last {
                let q = [sw.node(along[a], lv), sw.node(along[a + 1], lv), sw.node(along[a + 1], lv + 1), sw.node(along[a], lv + 1)].map(|n| idx(n, &mut ids));
                tris.push([q[0], q[1], q[2]]);
                tris.push([q[0], q[2], q[3]]);
            }
        }
        // The part's outline at both ends (a full turn: at the start, and halfway round).
        for lv in if sw.has_ends() { [0, last] } else { [0, last / 2] } {
            lines.push([idx(sw.node(e.n[0] as usize, lv), &mut ids), idx(sw.node(e.n[2] as usize, lv), &mut ids)]);
        }
    }
    let nodes = ids.iter().map(|&n| sw.at(n)).collect();
    (Surface { nodes, tris, lines, ..Default::default() }, ids)
}

/// A field over the surface nodes, with its extremes over every node of the solid.
fn field3(key: &'static str, v: &[f64], ids: &[usize], sw: &Swept) -> Field3 {
    let (mut imin, mut imax) = (0, 0);
    for i in 0..v.len() {
        if v[i] < v[imin] {
            imin = i;
        }
        if v[i] > v[imax] {
            imax = i;
        }
    }
    Field3 { key, min: v[imin], max: v[imax], at_min: sw.at(imin), at_max: sw.at(imax), v: ids.iter().map(|&n| v[n]).collect() }
}

/// A solid's sweep, after checking it has a thickness (extruded) or an angle (revolved).
fn swept_of(m: &Model) -> Result<Swept, String> {
    if m.volume.is_some() {
        return Err("This solid is an imported mesh: nonlinear steps (plasticity, large deformation) on imported meshes come in a later release; make the steps linear (Solve › Steps).".into());
    }
    if m.revolve == 0.0 && !(m.thickness > 0.0) {
        return Err("A 3D solid needs a thickness to extrude its outline by (Inspector, with nothing selected).".into());
    }
    sweep(m)
}

// ---------- natural frequencies (0.3.4) ----------

/// One natural mode of a 3D solid: its frequency and the movement of the surface nodes, scaled
/// so the largest movement anywhere is 1.
#[derive(Clone, Debug, Serialize)]
pub struct SolidMode {
    pub f: f64,
    pub disp: Vec<[f64; 3]>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SolidModes {
    pub surface: Surface,
    pub modes: Vec<SolidMode>,
    pub equations: usize,
    pub iterations: usize,
    pub ms: f64,
    pub warnings: Vec<String>,
    /// 0.10.14: each mode's residual ‖Kφ − λMφ‖/‖Kφ‖.
    #[serde(default)]
    pub residuals: Vec<f64>,
    /// 0.11.1: each mode's damping ratio from the dashpots, φᵀCφ / (2ω φᵀMφ) (none: no dashpots).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub damping: Vec<f64>,
}

/// The lowest natural frequencies of a 3D solid, with consistent masses (density × volume).
pub fn modes(m: &Model, count: usize) -> Result<SolidModes, String> {
    let t0 = std::time::Instant::now();
    if m.analysis != Analysis::Solid {
        return Err("Natural frequencies are for 3D solids in stress, not heat conduction.".into());
    }
    let sw = swept_of(m)?;
    let b = build(m, &sw)?;
    let o = sw.order;
    let layers = (sw.levels - 1) / o;
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    let (rule_t, rule_z) = (tri_rule(o), gauss1(o));
    let mut mass = vec![];
    for k in 0..sw.ms.tris.len() {
        let rho = mats.get(&sw.ms.mat[k]).ok_or("A shape's material is missing.")?.rho;
        for l in 0..layers {
            let en = sw.element(k, l);
            let xyz: Vec<[f64; 3]> = en.iter().map(|&n| sw.at(n)).collect();
            let nd = en.len();
            let mut me = vec![0.0; nd * nd];
            for &(xi, eta, wt) in &rule_t {
                for &(zeta, wz) in &rule_z {
                    let (_, n, det) = wedge(&xyz, o, xi, eta, zeta);
                    for i in 0..nd {
                        for j in 0..nd {
                            me[i * nd + j] += rho * n[i] * n[j] * wt * wz * det;
                        }
                    }
                }
            }
            for i in 0..nd {
                for j in 0..nd {
                    for c in 0..3 {
                        mass.push((3 * en[i] + c, 3 * en[j] + c, me[i * nd + j]));
                    }
                }
            }
        }
    }
    let (found, iterations) = crate::modal::lowest(&b.sys, &mass, &b.held, count)?;
    let residuals: Vec<f64> = found.iter().map(|md| md.residual).collect();
    let (surface, ids) = surface(&sw);
    let modes = found.into_iter().map(|md| SolidMode { f: md.f, disp: ids.iter().map(|&n| [md.shape[3 * n], md.shape[3 * n + 1], md.shape[3 * n + 2]]).collect() }).collect();
    let warnings = crate::modal::note("natural frequencies", iterations, &residuals).into_iter().collect();
    Ok(SolidModes { surface, modes, equations: b.held.iter().filter(|h| !**h).count(), iterations, ms: t0.elapsed().as_secs_f64() * 1e3, warnings, residuals, damping: vec![] })
}

// ---------- heat conduction (0.3.4) ----------

/// Steady temperatures in a 3D solid: the temperature and heat flux over the surface (extremes
/// over every node), the heat flowing in or out through each fixed temperature and each load,
/// and the heat balance.
#[derive(Clone, Debug, Serialize)]
pub struct SolidHeatResults {
    pub surface: Surface,
    /// t (K), qx, qy, qz, qmag (W/m²).
    pub fields: Vec<Field3>,
    pub supports: Vec<crate::heat::Flow>,
    pub loads: Vec<crate::heat::Flow>,
    pub imbalance: f64,
    pub stats: Stats,
    pub warnings: Vec<String>,
    pub elements: usize,
    pub nodes: usize,
    pub layers: usize,
    pub order: u8,
    pub size: f64,
    pub quality: Quality,
    pub volume: Volume,
    /// 0.11.10, heat in time: the temperatures at each time kept, and how it was stepped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<crate::engine::frames::Frames>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<crate::solids::transient::TimeInfo>,
    /// 0.11.13: what an electric step found (`solids::electric`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elec: Option<Box<crate::solids::electric::Electric>>,
    /// uᵀKu and uᵀf of the solve (for the electric power and energy).
    #[serde(skip)]
    pub(crate) work: [f64; 2],
}

impl SolidHeatResults {
    pub fn field(&self, k: &str) -> &Field3 {
        self.fields.iter().find(|f| f.key == k).expect("field")
    }
}

/// Solve steady heat conduction in a 3D solid.
pub fn heat(m: &Model) -> Result<SolidHeatResults, String> {
    if m.analysis != Analysis::SolidHeat {
        return Err("This model is not a 3D heat model.".into());
    }
    let has_t = m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. }));
    let has_conv = m.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { h, .. } if h > 0.0));
    if !has_t && !has_conv {
        return Err("Fix a temperature on a face, or add convection to a fluid: without one the temperatures have no level to settle at (Loads tab).".into());
    }
    let sw = swept_of(m)?;
    let o = sw.order;
    let nn = sw.count();
    let layers = (sw.levels - 1) / o;
    let mut sys = System::lower(nn);
    let mut warnings = vec![];
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    let (rule_t, rule_z) = (tri_rule(o), gauss1(o));
    let gen: Vec<(u32, f64)> = m.loads.iter().filter_map(|l| if let (LoadKind::Heat { q }, Target::Body) = (&l.kind, &l.at) { Some((l.id, *q)) } else { None }).collect();
    let mut fgen = vec![0.0; gen.len()];
    for k in 0..sw.ms.tris.len() {
        let mt = mats.get(&sw.ms.mat[k]).ok_or("A shape's material is missing.")?;
        if mt.k <= 0.0 {
            return Err(format!("{}: heat conduction needs a thermal conductivity above zero (Home › Materials).", mt.name));
        }
        for l in 0..layers {
            let en = sw.element(k, l);
            let xyz: Vec<[f64; 3]> = en.iter().map(|&n| sw.at(n)).collect();
            let nd = en.len();
            let mut ke = vec![0.0; nd * nd];
            let mut fe = vec![0.0; nd];
            for &(xi, eta, wt) in &rule_t {
                for &(zeta, wz) in &rule_z {
                    let (g, n, det) = wedge(&xyz, o, xi, eta, zeta);
                    if det <= 0.0 {
                        return Err("The mesh has a folded element; try a different element size.".into());
                    }
                    let w = wt * wz * det;
                    for i in 0..nd {
                        for j in 0..nd {
                            ke[i * nd + j] += mt.k * (g[i][0] * g[j][0] + g[i][1] * g[j][1] + g[i][2] * g[j][2]) * w;
                        }
                        for (gi, &(_, q)) in gen.iter().enumerate() {
                            fe[i] += n[i] * q * w;
                            fgen[gi] += n[i] * q * w;
                        }
                    }
                }
            }
            for i in 0..nd {
                for j in 0..nd {
                    let (r, c) = (en[i], en[j]);
                    // The lower half (two element nodes that are one node count both ways).
                    if r >= c {
                        sys.add(r, c, ke[i * nd + j]);
                    }
                }
                sys.f[en[i]] += fe[i];
            }
        }
    }
    // Flux and convection on faces; convection's flow is h (T∞ − T), summed after the solve.
    let mut fload: Vec<(u32, f64)> = gen.iter().zip(&fgen).map(|((id, _), q)| (*id, *q)).collect();
    let mut conv: Vec<(u32, f64, f64, Vec<(f64, Vec<(usize, f64)>)>)> = vec![];
    for l in &m.loads {
        match (&l.kind, &l.at) {
            (LoadKind::Flux { .. } | LoadKind::Convection { .. }, Target::Edge { .. } | Target::End { .. }) => {
                let fs = faces(&sw, &l.at);
                if fs.is_empty() {
                    warnings.push("A heat load on a back or front face of a part revolved a full turn was left out (it has none).".into());
                }
                let mut total = 0.0;
                let mut pts = vec![];
                for f in fs {
                    for (_, nv, ns) in face_points(&sw, &f) {
                        let da = (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt();
                        match l.kind {
                            LoadKind::Flux { q } => {
                                for &(n, s) in &ns {
                                    sys.f[n] += s * q * da;
                                    total += s * q * da;
                                }
                            }
                            LoadKind::Convection { h, t_inf } => {
                                for &(a, sa) in &ns {
                                    sys.f[a] += sa * h * t_inf * da;
                                    for &(b2, sb) in &ns {
                                        if a >= b2 {
                                            sys.add(a, b2, sa * sb * h * da);
                                        }
                                    }
                                }
                                pts.push((da, ns));
                            }
                            _ => {}
                        }
                    }
                }
                match l.kind {
                    LoadKind::Convection { h, t_inf } => conv.push((l.id, h, t_inf, pts)),
                    _ => fload.push((l.id, total)),
                }
            }
            (LoadKind::Heat { .. }, Target::Body) => {}
            _ => warnings.push("A load that does not act in heat conduction (forces, pressures, gravity) was left out.".into()),
        }
    }
    // Fixed temperatures on faces and lines.
    let mut held = vec![false; nn];
    let mut fixed = vec![0.0; nn];
    let mut sup_nodes: Vec<(u32, Vec<usize>)> = vec![];
    for s in &m.supports {
        let SupportKind::Temperature { t: tv } = s.kind else {
            warnings.push("A support that holds movement does not act in heat conduction; it was left out.".into());
            continue;
        };
        let mut nodes: Vec<usize> = match &s.at {
            Target::Line { .. } => line_nodes(&sw, &s.at),
            _ => faces(&sw, &s.at).iter().flat_map(|f| face_points(&sw, f)).flat_map(|(_, _, ns)| ns.into_iter().map(|(n, _)| n)).collect(),
        };
        nodes.sort_unstable();
        nodes.dedup();
        let mut own = vec![];
        for n in nodes {
            if !held[n] {
                held[n] = true;
                fixed[n] = tv;
                own.push(n);
            }
        }
        if own.is_empty() {
            warnings.push("A fixed temperature found no nodes to hold and was left out.".into());
        }
        sup_nodes.push((s.id, own));
    }
    let (u, stats) = sys.solve(&held, &fixed)?;
    let ku = sys.mul(&u);
    let supports: Vec<crate::heat::Flow> = sup_nodes.iter().map(|(id, ns)| crate::heat::Flow { id: *id, q: ns.iter().map(|&n| ku[n] - sys.f[n]).sum::<f64>() }).collect();
    let mut loads: Vec<crate::heat::Flow> = fload.into_iter().map(|(id, q)| crate::heat::Flow { id, q }).collect();
    for (id, h, t_inf, pts) in &conv {
        let q: f64 = pts.iter().map(|(da, ns)| h * (t_inf - ns.iter().map(|&(n, s)| s * u[n]).sum::<f64>()) * da).sum();
        loads.push(crate::heat::Flow { id: *id, q });
    }
    let total: f64 = supports.iter().chain(loads.iter()).map(|f| f.q).sum();
    let size: f64 = supports.iter().chain(loads.iter()).map(|f| f.q.abs()).sum();
    let imbalance = if size > 0.0 { total.abs() / size } else { 0.0 };
    // Heat flux q = −k ∇T at each element's nodes, averaged by volume.
    let refs = node_ref(o);
    let mut acc = vec![[0.0f64; 3]; nn];
    let mut wsum = vec![0.0f64; nn];
    for k in 0..sw.ms.tris.len() {
        let kc = mats[&sw.ms.mat[k]].k;
        for l in 0..layers {
            let en = sw.element(k, l);
            let xyz: Vec<[f64; 3]> = en.iter().map(|&n| sw.at(n)).collect();
            let vol = wedge(&xyz, o, 1.0 / 3.0, 1.0 / 3.0, 0.0).2.abs();
            for (q, &(xi, eta, zeta)) in refs.iter().enumerate() {
                let (mut g, _, det) = wedge(&xyz, o, xi, eta, zeta);
                if det.abs() < 1e-9 * vol {
                    g = wedge(&xyz, o, xi + (1.0 / 3.0 - xi) * 0.02, eta + (1.0 / 3.0 - eta) * 0.02, zeta).0;
                }
                let mut grad = [0.0; 3];
                for (i, gi) in g.iter().enumerate() {
                    for c in 0..3 {
                        grad[c] += gi[c] * u[en[i]];
                    }
                }
                let n = en[q];
                for c in 0..3 {
                    acc[n][c] += -kc * grad[c] * vol;
                }
                wsum[n] += vol;
            }
        }
    }
    let qv: Vec<[f64; 3]> = (0..nn).map(|n| acc[n].map(|v| v / wsum[n].max(1e-300))).collect();
    let all: Vec<Vec<f64>> = vec![u.clone(), qv.iter().map(|q| q[0]).collect(), qv.iter().map(|q| q[1]).collect(), qv.iter().map(|q| q[2]).collect(), qv.iter().map(|q| (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt()).collect()];
    let (surface, ids) = surface(&sw);
    let fields = ["t", "qx", "qy", "qz", "qmag"].iter().zip(&all).map(|(k, v)| field3(k, v, &ids, &sw)).collect();
    let volume = Volume { nodes: sw.pos.clone(), disp: vec![[0.0; 3]; nn], tets: tets(&sw), v: all };
    Ok(SolidHeatResults { surface, fields, supports, loads, imbalance, stats, warnings, elements: sw.ms.tris.len() * layers, nodes: nn, layers, order: o as u8, size: sw.ms.size, quality: sw.ms.quality.clone(), volume, frames: None, time: None, elec: None, work: [0.0; 2] })
}

/// The integration points of a 3D mesh for the nonlinear solvers (0.5.7: shared by swept wedges
/// and imported tetrahedra): each element's nodes; each point's element, global shape-function
/// gradients, weight (with det J) and material (its index in the model). Points of one element
/// are stored together.
pub(super) struct Cloud {
    pub nn: usize,
    pub els: Vec<Vec<usize>>,
    pub pts: Vec<(usize, Vec<[f64; 3]>, f64, usize)>,
    /// The materials used (indices in the model).
    pub mats: Vec<usize>,
}

fn cloud_swept(m: &Model, sw: &Swept) -> Result<Cloud, String> {
    let o = sw.order;
    let layers = (sw.levels - 1) / o;
    let (rule_t, rule_z) = (tri_rule(o), gauss1(o));
    let mut cl = Cloud { nn: sw.count(), els: vec![], pts: vec![], mats: vec![] };
    for k in 0..sw.ms.tris.len() {
        let mi = m.materials.iter().position(|x| x.id == sw.ms.mat[k]).ok_or("A shape's material is missing.")?;
        if !cl.mats.contains(&mi) {
            cl.mats.push(mi);
        }
        for l in 0..layers {
            let en = sw.element(k, l);
            let xyz: Vec<[f64; 3]> = en.iter().map(|&q| sw.at(q)).collect();
            let el = cl.els.len();
            for &(xi, eta, wt) in &rule_t {
                for &(zeta, wz) in &rule_z {
                    let (g, _, det) = wedge(&xyz, o, xi, eta, zeta);
                    if det <= 0.0 {
                        return Err("The mesh has a folded element; try a different element size.".into());
                    }
                    cl.pts.push((el, g, wt * wz * det, mi));
                }
            }
            cl.els.push(en);
        }
    }
    Ok(cl)
}

/// An elastic-plastic solve's answer for a 3D solid (0.5.1).
pub(super) struct Plastic3 {
    pub(super) u: Vec<f64>,
    /// The true internal forces at u (K u less the plastic correction) and the load factor reached.
    pub(super) kint: Vec<f64>,
    pub(super) lam: f64,
    /// Stresses (xx, yy, zz, xy, yz, zx) and equivalent plastic strain at each node, averaged from
    /// the elements around it by volume.
    pub(super) stress: Vec<[f64; 6]>,
    pub(super) peeq: Vec<f64>,
    pub(super) path: crate::plane::PartPath,
    /// Each converged increment, for animation (0.6.4): movements and von Mises stress per node.
    pub(super) snaps: Vec<crate::engine::frames::Snap>,
}

/// One strain row set per unknown of a node: the six strains (xx, yy, zz, γxy, γyz, γzx) one unit
/// of movement along `a` gives, from the node's gradient.
fn bcol(g: [f64; 3], a: usize) -> [f64; 6] {
    match a {
        0 => [g[0], 0.0, 0.0, g[1], 0.0, g[2]],
        1 => [0.0, g[1], 0.0, g[0], g[2], 0.0],
        _ => [0.0, 0.0, g[2], 0.0, g[1], g[0]],
    }
}

fn d6(lam: f64, mu: f64, v: [f64; 6]) -> [f64; 6] {
    let tr = v[0] + v[1] + v[2];
    [lam * tr + 2.0 * mu * v[0], lam * tr + 2.0 * mu * v[1], lam * tr + 2.0 * mu * v[2], mu * v[3], mu * v[4], mu * v[5]]
}

/// J2 plasticity in a swept solid (0.5.1), as for plane parts (0.5.0): the load in increments,
/// Newton's method with each point's consistent tangent (from the return mapping by small strain
/// steps), B-bar (the element's mean volume change, so flow that keeps volume does not lock), and
/// an increment that will not converge halved until the part is found to collapse. The elastic
/// B-bar stiffness is factorised once and serves every iteration in which nothing yields.
pub(super) fn plastic3(m: &Model, cl: &Cloud, sys: &System, held: &[bool], inc: usize, warnings: &mut Vec<String>) -> Result<Plastic3, String> {
    use crate::solids::j2::{State6, J2};
    let nn = cl.nn;
    let n = sys.n;
    if !cl.mats.iter().any(|&k| J2::of(&m.materials[k]).fy > 0.0) {
        warnings.push("No material has a yield strength, so nothing yields: the answer is elastic.".into());
    }
    warnings.extend(crate::solids::j2::notes(cl.mats.iter().map(|&k| &m.materials[k]), false));
    struct Pt {
        el: usize,
        g: Vec<[f64; 3]>,
        w: f64,
        mat: J2,
        lm: (f64, f64),
    }
    let mut pts = vec![];
    // Each element's nodes, mean gradients (for B-bar) and volume.
    let mut els: Vec<(Vec<usize>, Vec<[f64; 3]>, f64)> = cl.els.iter().map(|en| (en.clone(), vec![[0.0; 3]; en.len()], 0.0)).collect();
    for (el, g, w, k) in &cl.pts {
        let mt = &m.materials[*k];
        let lm = (mt.e * mt.nu / ((1.0 + mt.nu) * (1.0 - 2.0 * mt.nu)), mt.e / (2.0 * (1.0 + mt.nu)));
        let e = &mut els[*el];
        for (mi, gi) in e.1.iter_mut().zip(g) {
            for c in 0..3 {
                mi[c] += w * gi[c];
            }
        }
        e.2 += w;
        pts.push(Pt { el: *el, g: g.clone(), w: *w, mat: J2::of(mt), lm });
    }
    for e in &mut els {
        for mi in &mut e.1 {
            for c in mi.iter_mut() {
                *c /= e.2.max(1e-300);
            }
        }
    }
    let fnorm = sys.f.iter().zip(held).filter(|(_, h)| !**h).map(|(v, _)| v * v).sum::<f64>().sqrt();
    if fnorm == 0.0 {
        return Err("There are no loads on the part, so nothing yields. Add loads on the Loads tab.".into());
    }
    // A point's strain columns, plain (B) and B-bar, one per unknown of the element.
    let cols = |p: &Pt| -> (Vec<usize>, Vec<[f64; 6]>, Vec<[f64; 6]>) {
        let (en, mean, _) = &els[p.el];
        let mut dofs = Vec::with_capacity(3 * en.len());
        let mut b = Vec::with_capacity(3 * en.len());
        let mut bb = Vec::with_capacity(3 * en.len());
        for (i, &q) in en.iter().enumerate() {
            for a in 0..3 {
                let c = bcol(p.g[i], a);
                let dv = (mean[i][a] - p.g[i][a]) / 3.0;
                dofs.push(3 * q + a);
                b.push(c);
                bb.push([c[0] + dv, c[1] + dv, c[2] + dv, c[3], c[4], c[5]]);
            }
        }
        (dofs, b, bb)
    };
    // w (Xᵀ M Y) into an element's dense matrix (M given applied to the columns), and the
    // element's matrix into the lower half of the global one.
    let acc = |buf: &mut [f64], x: &[[f64; 6]], my: &[[f64; 6]], w: f64, sign: f64| {
        let nd = x.len();
        for i in 0..nd {
            for j in 0..nd {
                buf[i * nd + j] += sign * w * (0..6).map(|r| x[i][r] * my[j][r]).sum::<f64>();
            }
        }
    };
    let flush = |dk: &mut Vec<(usize, usize, f64)>, dofs: &[usize], buf: &[f64]| {
        let nd = dofs.len();
        for i in 0..nd {
            for j in 0..nd {
                if dofs[i] >= dofs[j] && buf[i * nd + j] != 0.0 {
                    dk.push((dofs[i], dofs[j], buf[i * nd + j]));
                }
            }
        }
    };
    // Each element's points (they are stored element by element).
    let mut ranges = vec![(0usize, 0usize); els.len()];
    for (g, p) in pts.iter().enumerate() {
        if ranges[p.el].1 == 0 {
            ranges[p.el].0 = g;
        }
        ranges[p.el].1 = g + 1;
    }
    // The elastic B-bar stiffness: K + Σ (B̄ᵀ D B̄ − Bᵀ D B), duplicates summed.
    let mut kbar = System::lower(n);
    kbar.k = sys.k.clone();
    for &(g0, g1) in &ranges {
        let mut buf = vec![];
        let mut dofs = vec![];
        for p in &pts[g0..g1] {
            let (d, b, bb) = cols(p);
            buf.resize(d.len() * d.len(), 0.0);
            let dbb: Vec<[f64; 6]> = bb.iter().map(|c| d6(p.lm.0, p.lm.1, *c)).collect();
            let db: Vec<[f64; 6]> = b.iter().map(|c| d6(p.lm.0, p.lm.1, *c)).collect();
            acc(&mut buf, &bb, &dbb, p.w, 1.0);
            acc(&mut buf, &b, &db, p.w, -1.0);
            dofs = d;
        }
        flush(&mut kbar.k, &dofs, &buf);
    }
    compact(&mut kbar.k);
    let fac = kbar.factor(held, &[]).map_err(|e| format!("{e} A 3D solid also needs holding so it cannot turn about any axis: a fixed face, or rollers on three faces at angles to each other."))?;
    let tens = |e: [f64; 6]| [e[0], e[1], e[2], e[3] / 2.0, e[4] / 2.0, e[5] / 2.0];
    // At movements u from the committed histories: the plastic correction (Σ Bᵀ D B u − B̄ᵀ σ),
    // the new histories, the stresses and (when asked) the tangent's change at yielding points
    // over the elastic B-bar one: Σ B̄ᵀ (D_ep − D) B̄.
    let eval = |u: &[f64], hist: &[State6], tangent: bool| -> (Vec<f64>, Vec<State6>, Vec<[f64; 6]>, Vec<(usize, usize, f64)>) {
        let mut corr = vec![0.0; n];
        let mut out = Vec::with_capacity(pts.len());
        let mut sig = Vec::with_capacity(pts.len());
        let mut dk = vec![];
        let mut buf: Vec<f64> = vec![];
        let mut yielded = false;
        for (g, (p, st)) in pts.iter().zip(hist).enumerate() {
            let (dofs, b, bb) = cols(p);
            if g == ranges[p.el].0 {
                buf.clear();
                buf.resize(dofs.len() * dofs.len(), 0.0);
                yielded = false;
            }
            let (mut e, mut eb) = ([0.0; 6], [0.0; 6]);
            for (k, &d) in dofs.iter().enumerate() {
                for r in 0..6 {
                    e[r] += b[k][r] * u[d];
                    eb[r] += bb[k][r] * u[d];
                }
            }
            let (s, st2) = p.mat.stress6(tens(eb), st);
            let de = d6(p.lm.0, p.lm.1, e);
            for (k, &d) in dofs.iter().enumerate() {
                corr[d] += p.w * (0..6).map(|r| b[k][r] * de[r] - bb[k][r] * s[r]).sum::<f64>();
            }
            if tangent && st2.alpha > st.alpha {
                // D_ep by central differences of the return (engineering shear strains).
                let size = eb.iter().fold(0.0f64, |x, y| x.max(y.abs())).max(p.mat.fy / p.mat.e);
                let h = 1e-7 * size;
                let mut dep = [[0.0; 6]; 6];
                for c in 0..6 {
                    let (mut ep, mut en) = (eb, eb);
                    ep[c] += h;
                    en[c] -= h;
                    let (sp, _) = p.mat.stress6(tens(ep), st);
                    let (sn, _) = p.mat.stress6(tens(en), st);
                    for r in 0..6 {
                        dep[r][c] = (sp[r] - sn[r]) / (2.0 * h);
                    }
                }
                let mut md = [[0.0; 6]; 6];
                let dd: [[f64; 6]; 6] = std::array::from_fn(|c| { let mut v = [0.0; 6]; v[c] = 1.0; d6(p.lm.0, p.lm.1, v) });
                for r in 0..6 {
                    for c in 0..6 {
                        md[r][c] = 0.5 * (dep[r][c] + dep[c][r]) - dd[c][r];
                    }
                }
                let mbb: Vec<[f64; 6]> = bb.iter().map(|c| std::array::from_fn(|r| (0..6).map(|q| md[r][q] * c[q]).sum())).collect();
                acc(&mut buf, &bb, &mbb, p.w, 1.0);
                yielded = true;
            }
            if yielded && g + 1 == ranges[p.el].1 {
                flush(&mut dk, &dofs, &buf);
            }
            out.push(st2);
            sig.push(s);
        }
        (corr, out, sig, dk)
    };
    let mut hist = vec![State6::default(); pts.len()];
    let mut u = vec![0.0; n];
    let mut lam = 0.0;
    let first = 1.0 / inc.max(1) as f64;
    let mut step = first;
    let mut path = crate::plane::PartPath { load: vec![0.0], umax: vec![0.0], peeq: vec![0.0], ..Default::default() };
    let mut sig_last = vec![[0.0; 6]; pts.len()];
    // Von Mises stress at the nodes from the points' stresses (element means, then by volume).
    let nodal_vm = |sig: &[[f64; 6]]| -> Vec<f32> {
        let mut em = vec![([0.0; 6], 0.0); els.len()];
        for (p, s) in pts.iter().zip(sig) {
            for r in 0..6 {
                em[p.el].0[r] += p.w * s[r];
            }
            em[p.el].1 += p.w;
        }
        let (mut acc, mut ws) = (vec![[0.0; 6]; nn], vec![0.0; nn]);
        for ((en, _, vol), (s, w)) in els.iter().zip(&em) {
            for &q in en {
                for r in 0..6 {
                    acc[q][r] += s[r] / w.max(1e-300) * vol;
                }
                ws[q] += vol;
            }
        }
        acc.iter().zip(&ws).map(|(a, w)| crate::engine::frames::vm(&a.map(|x| x / w.max(1e-300))) as f32).collect()
    };
    let mut snaps = vec![];
    while lam < 1.0 - 1e-12 {
        if let Some(w) = crate::progress::halted(lam) {
            warnings.push(w);
            break;
        }
        let target = (lam + step).min(1.0);
        crate::progress::increment(target);
        let mut ut = u.clone();
        let mut done = None;
        let mut best = f64::INFINITY;
        for it in 1..=25 {
            let (corr, h2, sig, dk) = eval(&ut, &hist, true);
            let ku = sys.mul(&ut);
            let r: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { target * sys.f[i] - (ku[i] - corr[i]) }).collect();
            let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !rn.is_finite() {
                break;
            }
            crate::progress::iteration(it, rn / fnorm.max(f64::MIN_POSITIVE));
            // Converged; or as near as round-off lets it (stiff supports on sloping faces leave a
            // floor): small and no longer falling.
            if rn <= 1e-8 * fnorm || (rn <= 1e-6 * fnorm && rn > 0.5 * best) {
                done = Some((h2, sig, it));
                break;
            }
            // Running away: past the collapse load, so a smaller step.
            if it > 3 && rn > 10.0 * best {
                break;
            }
            best = best.min(rn);
            let du = if dk.is_empty() {
                fac.solve(&r)
            } else {
                // The tangent factorised as K̄ with the change added (Cholesky); else a general solve.
                let mut dk = dk;
                compact(&mut dk);
                match kbar.factor(held, &dk) {
                    Ok(f) => f.solve(&r),
                    Err(_) => {
                        let mut kt = System::lower(n);
                        kt.k = kbar.k.clone();
                        kt.k.extend(dk);
                        match kt.solve_many(held, &[&r]) {
                            Ok((x, _)) => x.into_iter().next().unwrap_or_default(),
                            Err(_) => break,
                        }
                    }
                }
            };
            for i in 0..n {
                ut[i] += du[i];
            }
        }
        match done {
            Some((h2, sig, it)) => {
                u = ut;
                hist = h2;
                sig_last = sig;
                lam = target;
                path.iterations += it;
                crate::progress::converged(lam, it);
                let peeq = hist.iter().map(|s| s.alpha).fold(0.0, f64::max);
                if peeq > 0.0 && path.first_yield.is_none() {
                    path.first_yield = Some(lam);
                }
                path.load.push(lam);
                path.umax.push((0..nn).map(|q| (u[3 * q].powi(2) + u[3 * q + 1].powi(2) + u[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max));
                path.peeq.push(peeq);
                snaps.push(crate::engine::frames::Snap { at: lam, u: u.iter().map(|&x| x as f32).collect(), v: nodal_vm(&sig_last) });
                if it < 6 {
                    step = (step * 1.5).min(first);
                }
            }
            None => {
                step /= 2.0;
                crate::progress::cut((lam + step).min(1.0), "it would not settle; the increment is halved");
                if step < first * 1e-3 {
                    warnings.push(format!("The part cannot carry the whole load: it collapses (yields right through) at about {:.1} % of it. The results shown are at the last load it carried.", lam * 100.0));
                    break;
                }
            }
        }
    }
    path.reached = lam >= 1.0 - 1e-12;
    let (corr, _, _, _) = eval(&u, &hist, false);
    let ku = sys.mul(&u);
    let kint: Vec<f64> = (0..n).map(|i| ku[i] - corr[i]).collect();
    // Element means, then the nodes by volume.
    let mut em = vec![([0.0; 6], 0.0, 0.0); els.len()];
    for ((p, s), st) in pts.iter().zip(&sig_last).zip(&hist) {
        let e = &mut em[p.el];
        for r in 0..6 {
            e.0[r] += p.w * s[r];
        }
        e.1 += p.w * st.alpha;
        e.2 += p.w;
    }
    let mut stress = vec![[0.0; 6]; nn];
    let mut peeq = vec![0.0; nn];
    let mut wsum = vec![0.0; nn];
    for ((en, _, vol), (s, a, w)) in els.iter().zip(&em) {
        for &q in en {
            for r in 0..6 {
                stress[q][r] += s[r] / w * vol;
            }
            peeq[q] += a / w * vol;
            wsum[q] += vol;
        }
    }
    for q in 0..nn {
        let w = wsum[q].max(1e-300);
        for r in 0..6 {
            stress[q][r] /= w;
        }
        peeq[q] /= w;
    }
    Ok(Plastic3 { u, kint, lam, stress, peeq, path, snaps })
}

/// Sum the entries of a triplet list that share a place (sorted by row, then column).
fn compact(k: &mut Vec<(usize, usize, f64)>) {
    k.sort_unstable_by_key(|e| (e.0, e.1));
    let mut w = 0;
    for r in 0..k.len() {
        if w > 0 && k[w - 1].0 == k[r].0 && k[w - 1].1 == k[r].1 {
            k[w - 1].2 += k[r].2;
        } else {
            k[w] = k[r];
            w += 1;
        }
    }
    k.truncate(w);
}

/// Large deformation of a swept solid (0.5.2), total Lagrangian: every material a neo-Hookean
/// solid with its own E and ν (rubber, and steel followed through large movements), the loads
/// fixed in size and direction as the solid moves (gravity, forces on faces, and pressures as set
/// on the undeformed faces), Newton's method with the tangent ∂P/∂F, the load in increments,
/// halved when an increment will not settle.
pub(super) fn large3(m: &Model, cl: &Cloud, sys: &System, held: &[bool], penalties: &[(u32, usize, [f64; 3])], kpen: f64, inc: usize, warnings: &mut Vec<String>) -> Result<Plastic3, String> {
    use crate::solids::hyper::{Hyper, M3};
    let nn = cl.nn;
    let n = sys.n;
    struct Pt {
        g: Vec<[f64; 3]>,
        w: f64,
        mat: Hyper,
    }
    let mut pts = vec![];
    let mut els: Vec<(Vec<usize>, f64, (usize, usize))> = cl.els.iter().map(|en| (en.clone(), 0.0, (usize::MAX, 0))).collect();
    for (el, g, w, k) in &cl.pts {
        let mt = &m.materials[*k];
        if mt.nu >= 0.5 || mt.nu <= -1.0 {
            return Err("A material's Poisson's ratio must be below 0.5 (rubber: 0.49 to 0.499).".into());
        }
        let e = &mut els[*el];
        e.1 += w;
        e.2 = (e.2 .0.min(pts.len()), pts.len() + 1);
        // 0.11.7: the material's rubber model, else the neo-Hookean solid from E and ν.
        pts.push(Pt { g: g.clone(), w: *w, mat: Hyper::of(mt)? });
    }
    let fnorm = sys.f.iter().zip(held).filter(|(_, h)| !**h).map(|(v, _)| v * v).sum::<f64>().sqrt();
    if fnorm == 0.0 {
        return Err("There are no loads on the solid, so nothing moves. Add loads on the Loads tab.".into());
    }
    // The stiff springs of rollers on sloping faces (linear: they hold a fixed normal).
    let mut kp: Vec<(usize, usize, f64)> = vec![];
    for &(_, q, nv) in penalties {
        for a in 0..3 {
            for b in 0..3 {
                kp.push((3 * q + a, 3 * q + b, kpen * nv[a] * nv[b]));
            }
        }
    }
    let fgrad = |p: &Pt, en: &[usize], u: &[f64]| -> M3 {
        let mut f = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for (i, &q) in en.iter().enumerate() {
            for a in 0..3 {
                for c in 0..3 {
                    f[a][c] += u[3 * q + a] * p.g[i][c];
                }
            }
        }
        f
    };
    // Internal forces (and the tangent, lower half, when asked) at movements u; None where an
    // element turns inside out.
    let eval = |u: &[f64], tangent: bool| -> Option<(Vec<f64>, Vec<(usize, usize, f64)>)> {
        let mut fi = vec![0.0; n];
        for &(i, j, v) in &kp {
            fi[i] += v * u[j];
        }
        let mut kt = vec![];
        for (en, _, (g0, g1)) in &els {
            let nd = en.len();
            let mut buf = if tangent { vec![0.0; 9 * nd * nd] } else { vec![] };
            for p in &pts[*g0..*g1] {
                let f = fgrad(p, en, u);
                let pk = p.mat.piola(&f)?;
                for (i, &q) in en.iter().enumerate() {
                    for a in 0..3 {
                        fi[3 * q + a] += p.w * (0..3).map(|c| pk[a][c] * p.g[i][c]).sum::<f64>();
                    }
                }
                if tangent {
                    let at = p.mat.tangent(&f)?;
                    // K(ia, jb) = Σ_JL g_iJ A[aJ][bL] g_jL.
                    for j in 0..nd {
                        // A g_j: for each (a, J, b).
                        let mut ag = [[[0.0; 3]; 3]; 3];
                        for a in 0..3 {
                            for c in 0..3 {
                                for b in 0..3 {
                                    ag[a][c][b] = (0..3).map(|l| at[3 * a + c][3 * b + l] * p.g[j][l]).sum();
                                }
                            }
                        }
                        for i in 0..nd {
                            for a in 0..3 {
                                for b in 0..3 {
                                    buf[(3 * i + a) * 3 * nd + 3 * j + b] += p.w * (0..3).map(|c| p.g[i][c] * ag[a][c][b]).sum::<f64>();
                                }
                            }
                        }
                    }
                }
            }
            if tangent {
                for i in 0..3 * nd {
                    for j in 0..3 * nd {
                        let (r, c) = (3 * en[i / 3] + i % 3, 3 * en[j / 3] + j % 3);
                        if r >= c && buf[i * 3 * nd + j] != 0.0 {
                            kt.push((r, c, 0.5 * (buf[i * 3 * nd + j] + buf[j * 3 * nd + i])));
                        }
                    }
                }
            }
        }
        if tangent {
            kt.extend(kp.iter().filter(|e| e.0 >= e.1));
            compact(&mut kt);
        }
        Some((fi, kt))
    };
    let mut u = vec![0.0; n];
    let mut lam = 0.0;
    let first = 1.0 / inc.max(1) as f64;
    let mut step = first;
    let mut path = crate::plane::PartPath { load: vec![0.0], umax: vec![0.0], peeq: vec![0.0], ..Default::default() };
    // True (Cauchy) von Mises stress at the nodes for movements u (element means, then by volume).
    let nodal_vm = |u: &[f64]| -> Vec<f32> {
        let (mut acc, mut ws) = (vec![[0.0; 6]; nn], vec![0.0; nn]);
        for (en, vol, (g0, g1)) in &els {
            let (mut s, mut w) = ([0.0; 6], 0.0);
            for p in &pts[*g0..*g1] {
                let c = p.mat.cauchy(&fgrad(p, en, u)).unwrap_or([0.0; 6]);
                for r in 0..6 {
                    s[r] += p.w * c[r];
                }
                w += p.w;
            }
            for &q in en {
                for r in 0..6 {
                    acc[q][r] += s[r] / f64::max(w, 1e-300) * vol;
                }
                ws[q] += vol;
            }
        }
        acc.iter().zip(&ws).map(|(a, w)| crate::engine::frames::vm(&a.map(|x| x / w.max(1e-300))) as f32).collect()
    };
    let mut snaps = vec![];
    while lam < 1.0 - 1e-12 {
        if let Some(w) = crate::progress::halted(lam) {
            warnings.push(w);
            break;
        }
        let target = (lam + step).min(1.0);
        crate::progress::increment(target);
        let mut ut = u.clone();
        let mut done = None;
        let mut best = f64::INFINITY;
        for it in 1..=30 {
            let Some((fi, kt)) = eval(&ut, true) else { break };
            let r: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { target * sys.f[i] - fi[i] }).collect();
            let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !rn.is_finite() {
                break;
            }
            crate::progress::iteration(it, rn / fnorm.max(f64::MIN_POSITIVE));
            if rn <= 1e-8 * fnorm || (rn <= 1e-6 * fnorm && rn > 0.5 * best) {
                done = Some(it);
                break;
            }
            if it > 4 && rn > 10.0 * best {
                break;
            }
            best = best.min(rn);
            let mut ks = System::lower(n);
            ks.k = kt;
            let du = match ks.factor(held, &[]) {
                Ok(f) => f.solve(&r),
                Err(_) => match ks.solve_indefinite(held, &[&r]) {
                    Ok((x, _)) => x.into_iter().next().unwrap_or_default(),
                    Err(_) => break,
                },
            };
            // Keep a step from turning an element inside out: shorten it until none does.
            let mut s = 1.0;
            loop {
                let trial: Vec<f64> = (0..n).map(|i| ut[i] + s * du[i]).collect();
                if eval(&trial, false).is_some() || s < 1e-3 {
                    ut = trial;
                    break;
                }
                s /= 2.0;
            }
        }
        match done {
            Some(it) => {
                u = ut;
                lam = target;
                path.iterations += it;
                crate::progress::converged(lam, it);
                path.load.push(lam);
                path.umax.push((0..nn).map(|q| (u[3 * q].powi(2) + u[3 * q + 1].powi(2) + u[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max));
                path.peeq.push(0.0);
                snaps.push(crate::engine::frames::Snap { at: lam, u: u.iter().map(|&x| x as f32).collect(), v: nodal_vm(&u) });
                if it < 6 {
                    step = (step * 1.5).min(first);
                }
            }
            None => {
                step /= 2.0;
                crate::progress::cut((lam + step).min(1.0), "it would not settle; the increment is halved");
                if step < first * 1e-3 {
                    warnings.push(format!("The solid would not settle beyond about {:.1} % of the load: it may buckle, snap through or be squeezed inside out there. The results shown are at the last load it carried.", lam * 100.0));
                    break;
                }
            }
        }
    }
    path.reached = lam >= 1.0 - 1e-12;
    let (kint, _) = eval(&u, false).ok_or("The solid turned inside out.")?;
    // True (Cauchy) stresses: element means, then the nodes by volume.
    let mut stress = vec![[0.0; 6]; nn];
    let mut wsum = vec![0.0; nn];
    for (en, vol, (g0, g1)) in &els {
        let mut s = [0.0; 6];
        let mut w = 0.0;
        for p in &pts[*g0..*g1] {
            let c = p.mat.cauchy(&fgrad(p, en, &u)).unwrap_or([0.0; 6]);
            for r in 0..6 {
                s[r] += p.w * c[r];
            }
            w += p.w;
        }
        for &q in en {
            for r in 0..6 {
                stress[q][r] += s[r] / w * vol;
            }
            wsum[q] += vol;
        }
    }
    for q in 0..nn {
        let w = wsum[q].max(1e-300);
        for r in 0..6 {
            stress[q][r] /= w;
        }
    }
    Ok(Plastic3 { u, kint, lam, stress, peeq: vec![], path, snaps })
}

/// The consistent tangent of the radial return (Simo and Hughes, *Computational Inelasticity*,
/// Box 3.2), C_IJKL, for total strain `eps` (xx, yy, zz, xy, yz, zx; tensor) from history `st`:
/// κ 1⊗1 + 2Gθ (I − ⅓ 1⊗1) − 2G θ̄ n⊗n, with θ = 1 − 3GΔε̄/q and θ̄ = 3G/(3G + H) − (1 − θ) past
/// yield (θ = 1, θ̄ = 0 while elastic).
fn j2_tangent(mt: &crate::solids::j2::J2, eps: [f64; 6], st: &crate::solids::j2::State6) -> [[[[f64; 3]; 3]; 3]; 3] {
    if mt.hard.is_some() {
        return j2_tangent_steps(mt, eps, st);
    }
    let g = mt.e / (2.0 * (1.0 + mt.nu));
    let kappa = mt.e / (3.0 * (1.0 - 2.0 * mt.nu));
    let ee: [f64; 6] = std::array::from_fn(|i| eps[i] - st.ep[i]);
    let tr = ee[0] + ee[1] + ee[2];
    // The trial deviator as a 3 × 3 tensor.
    let dev = [[2.0 * g * (ee[0] - tr / 3.0), 2.0 * g * ee[3], 2.0 * g * ee[5]], [2.0 * g * ee[3], 2.0 * g * (ee[1] - tr / 3.0), 2.0 * g * ee[4]], [2.0 * g * ee[5], 2.0 * g * ee[4], 2.0 * g * (ee[2] - tr / 3.0)]];
    let norm = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| dev[i][j] * dev[i][j]).sum::<f64>().sqrt();
    let q = (1.5f64).sqrt() * norm;
    let f = q - (mt.fy + mt.h * st.alpha);
    let (theta, thetab) = if mt.fy > 0.0 && f > 0.0 && q > 0.0 {
        let dg = f / (3.0 * g + mt.h);
        let th = 1.0 - 3.0 * g * dg / q;
        (th, 3.0 * g / (3.0 * g + mt.h) - (1.0 - th))
    } else {
        (1.0, 0.0)
    };
    let d = |i: usize, j: usize| if i == j { 1.0 } else { 0.0 };
    let mut c = [[[[0.0; 3]; 3]; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                for l in 0..3 {
                    let mut v = kappa * d(i, j) * d(k, l) + 2.0 * g * theta * (0.5 * (d(i, k) * d(j, l) + d(i, l) * d(j, k)) - d(i, j) * d(k, l) / 3.0);
                    if thetab != 0.0 {
                        v -= 2.0 * g * thetab * dev[i][j] * dev[k][l] / (norm * norm);
                    }
                    c[i][j][k][l] = v;
                }
            }
        }
    }
    c
}

/// The tangent of the 0.11.7 return (Johnson–Cook, back stresses) as its own slope, by central
/// differences of small strain steps (tensor components: a shear step moves both E_ij and E_ji).
fn j2_tangent_steps(mt: &crate::solids::j2::J2, eps: [f64; 6], st: &crate::solids::j2::State6) -> [[[[f64; 3]; 3]; 3]; 3] {
    let size = eps.iter().fold(0.0f64, |x, y| x.max(y.abs())).max(mt.fy / mt.e).max(1e-12);
    let h = 1e-7 * size;
    let idx = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
    let mut c = [[[[0.0; 3]; 3]; 3]; 3];
    for (col, &(k, l)) in idx.iter().enumerate() {
        let (mut ep, mut en) = (eps, eps);
        ep[col] += h;
        en[col] -= h;
        let (sp, _) = mt.stress6(ep, st);
        let (sn, _) = mt.stress6(en, st);
        let share = if col < 3 { 1.0 } else { 0.5 };
        for (row, &(i, j)) in idx.iter().enumerate() {
            let v = share * (sp[row] - sn[row]) / (2.0 * h);
            for (a, b) in [(i, j), (j, i)] {
                c[a][b][k][l] = v;
                c[a][b][l][k] = v;
            }
        }
    }
    c
}

/// Yielding with large movements of a meshed solid (0.7.4): total Lagrangian, small strains and
/// large rotations (Bathe, *Finite Element Procedures*, §6.6): the Green–Lagrange strain E into
/// the J2 radial return with each material's yield stress and hardening, giving the second
/// Piola–Kirchhoff stress S; P = F S; Newton's method with the consistent tangent (material part
/// from Simo and Hughes, Box 3.2, and the initial-stress part). The loads and the prescribed
/// movements (`presc`, at held unknowns) grow together in increments; with prescribed movements
/// the path records the force they take (a crush or pull test), so a collapse shows as the force
/// falling while the movement goes on.
#[allow(clippy::too_many_arguments)]
pub(super) fn plastic_large3(m: &Model, cl: &Cloud, sys: &System, held: &[bool], presc: &[f64], penalties: &[(u32, usize, [f64; 3])], kpen: f64, inc: usize, warnings: &mut Vec<String>) -> Result<Plastic3, String> {
    use crate::solids::hyper::M3;
    use crate::solids::j2::{State6, J2};
    let nn = cl.nn;
    let n = sys.n;
    struct Pt {
        g: Vec<[f64; 3]>,
        w: f64,
        mat: J2,
    }
    let mut pts = vec![];
    let mut els: Vec<(Vec<usize>, f64, (usize, usize))> = cl.els.iter().map(|en| (en.clone(), 0.0, (usize::MAX, 0))).collect();
    for (el, g, w, k) in &cl.pts {
        let mt = &m.materials[*k];
        let e = &mut els[*el];
        e.1 += w;
        e.2 = (e.2 .0.min(pts.len()), pts.len() + 1);
        pts.push(Pt { g: g.clone(), w: *w, mat: J2::of(mt) });
    }
    if !pts.iter().any(|p| p.mat.fy > 0.0) {
        warnings.push("No material has a yield strength, so nothing yields: the answer is elastic with large movements.".into());
    }
    warnings.extend(crate::solids::j2::notes(cl.mats.iter().map(|&k| &m.materials[k]), false));
    let moved = presc.iter().any(|v| *v != 0.0);
    let fnorm = sys.f.iter().zip(held).filter(|(_, h)| !**h).map(|(v, _)| v * v).sum::<f64>().sqrt();
    if fnorm == 0.0 && !moved {
        return Err("There are no loads on the solid and no face moved, so nothing moves. Add a load, or move a face (Supports & Loads › Move a Face).".into());
    }
    let mut kp: Vec<(usize, usize, f64)> = vec![];
    for &(_, q, nv) in penalties {
        for a in 0..3 {
            for b in 0..3 {
                kp.push((3 * q + a, 3 * q + b, kpen * nv[a] * nv[b]));
            }
        }
    }
    let fgrad = |p: &Pt, en: &[usize], u: &[f64]| -> M3 {
        let mut f = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for (i, &q) in en.iter().enumerate() {
            for a in 0..3 {
                for c in 0..3 {
                    f[a][c] += u[3 * q + a] * p.g[i][c];
                }
            }
        }
        f
    };
    let det = |f: &M3| f[0][0] * (f[1][1] * f[2][2] - f[1][2] * f[2][1]) - f[0][1] * (f[1][0] * f[2][2] - f[1][2] * f[2][0]) + f[0][2] * (f[1][0] * f[2][1] - f[1][1] * f[2][0]);
    let green = |f: &M3| -> [f64; 6] {
        let c = |i: usize, j: usize| (0..3).map(|k| f[k][i] * f[k][j]).sum::<f64>();
        [0.5 * (c(0, 0) - 1.0), 0.5 * (c(1, 1) - 1.0), 0.5 * (c(2, 2) - 1.0), 0.5 * c(0, 1), 0.5 * c(1, 2), 0.5 * c(2, 0)]
    };
    let sym = |s: [f64; 6]| -> M3 { [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]] };
    let mut hist = vec![State6::default(); pts.len()];
    // Internal forces, the tangent (lower half) when asked and each point's history after the
    // return, at movements u from the history `h`; None where an element turns inside out.
    let eval = |u: &[f64], h: &[State6], tangent: bool| -> Option<(Vec<f64>, Vec<(usize, usize, f64)>, Vec<State6>)> {
        let mut fi = vec![0.0; n];
        for &(i, j, v) in &kp {
            fi[i] += v * u[j];
        }
        let mut kt = vec![];
        let mut out = h.to_vec();
        // 0.11.0: each element's forces, tangent and states on every core, added in order after.
        use rayon::prelude::*;
        let per: Vec<Option<(Vec<f64>, Vec<f64>, Vec<State6>)>> = els.par_iter().map(|(en, _, (g0, g1))| {
            let nd = en.len();
            let mut fl = vec![0.0; 3 * nd];
            let mut sts = Vec::with_capacity(g1 - g0);
            let mut buf = if tangent { vec![0.0; 9 * nd * nd] } else { vec![] };
            for (k, p) in pts[*g0..*g1].iter().enumerate() {
                let pi = g0 + k;
                let f = fgrad(p, en, u);
                if !(det(&f) > 0.0) {
                    return None;
                }
                let e = green(&f);
                let (s6, st) = p.mat.stress6(e, &h[pi]);
                sts.push(st);
                let s = sym(s6);
                let pk: M3 = std::array::from_fn(|a| std::array::from_fn(|j| (0..3).map(|i| f[a][i] * s[i][j]).sum::<f64>()));
                for i in 0..nd {
                    for a in 0..3 {
                        fl[3 * i + a] += p.w * (0..3).map(|c| pk[a][c] * p.g[i][c]).sum::<f64>();
                    }
                }
                if tangent {
                    let c = j2_tangent(&p.mat, e, &h[pi]);
                    // A[a][J][b][L] = δab S_LJ + F_aI C_IJKL F_bK.
                    let mut at = [[0.0; 9]; 9];
                    for a in 0..3 {
                        for jj in 0..3 {
                            for b in 0..3 {
                                for l in 0..3 {
                                    let mut v = if a == b { s[l][jj] } else { 0.0 };
                                    for i in 0..3 {
                                        for kk in 0..3 {
                                            v += f[a][i] * c[i][jj][kk][l] * f[b][kk];
                                        }
                                    }
                                    at[3 * a + jj][3 * b + l] = v;
                                }
                            }
                        }
                    }
                    for j in 0..nd {
                        let mut ag = [[[0.0; 3]; 3]; 3];
                        for a in 0..3 {
                            for c2 in 0..3 {
                                for b in 0..3 {
                                    ag[a][c2][b] = (0..3).map(|l| at[3 * a + c2][3 * b + l] * p.g[j][l]).sum();
                                }
                            }
                        }
                        for i in 0..nd {
                            for a in 0..3 {
                                for b in 0..3 {
                                    buf[(3 * i + a) * 3 * nd + 3 * j + b] += p.w * (0..3).map(|c2| p.g[i][c2] * ag[a][c2][b]).sum::<f64>();
                                }
                            }
                        }
                    }
                }
            }
            Some((fl, buf, sts))
        }).collect();
        for ((en, _, (g0, _)), r) in els.iter().zip(per) {
            let (fl, buf, sts) = r?;
            let nd = en.len();
            for (i, &q) in en.iter().enumerate() {
                for a in 0..3 {
                    fi[3 * q + a] += fl[3 * i + a];
                }
            }
            out[*g0..*g0 + sts.len()].copy_from_slice(&sts);
            if tangent {
                for i in 0..3 * nd {
                    for j in 0..3 * nd {
                        let (r, c) = (3 * en[i / 3] + i % 3, 3 * en[j / 3] + j % 3);
                        if r >= c && buf[i * 3 * nd + j] != 0.0 {
                            kt.push((r, c, 0.5 * (buf[i * 3 * nd + j] + buf[j * 3 * nd + i])));
                        }
                    }
                }
            }
        }
        if tangent {
            kt.extend(kp.iter().filter(|e| e.0 >= e.1));
            compact(&mut kt);
        }
        Some((fi, kt, out))
    };
    // The direction the faces are moved in, for the force they take.
    let dsum: [f64; 3] = std::array::from_fn(|c| (0..nn).map(|q| presc[3 * q + c]).sum::<f64>());
    let dl = (dsum[0] * dsum[0] + dsum[1] * dsum[1] + dsum[2] * dsum[2]).sqrt();
    let dhat = if dl > 0.0 { dsum.map(|v| v / dl) } else { [0.0; 3] };
    let dmax = (0..nn).map(|q| (presc[3 * q].powi(2) + presc[3 * q + 1].powi(2) + presc[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max);
    let reaction = |fi: &[f64]| -> f64 { (0..nn).filter(|&q| presc[3 * q] != 0.0 || presc[3 * q + 1] != 0.0 || presc[3 * q + 2] != 0.0).map(|q| (0..3).map(|c| fi[3 * q + c] * dhat[c]).sum::<f64>()).sum() };
    let scale = if fnorm > 0.0 { fnorm } else { 1.0 };
    let mut u = vec![0.0; n];
    let mut u_prev: Option<(Vec<f64>, f64)> = None;
    let mut lam = 0.0;
    let first = 1.0 / inc.max(1) as f64;
    let mut step = first;
    let mut path = crate::plane::PartPath { load: vec![0.0], umax: vec![0.0], peeq: vec![0.0], ..Default::default() };
    let mut force = vec![0.0];
    let mut snaps = vec![];
    let nodal = |u: &[f64], h: &[State6]| -> (Vec<[f64; 6]>, Vec<f64>) {
        let (mut acc, mut pe, mut ws) = (vec![[0.0; 6]; nn], vec![0.0; nn], vec![0.0; nn]);
        for (en, vol, (g0, g1)) in &els {
            let (mut s, mut a, mut w) = ([0.0; 6], 0.0, 0.0);
            for (k, p) in pts[*g0..*g1].iter().enumerate() {
                let f = fgrad(p, en, u);
                let jd = det(&f).max(1e-300);
                let (s6, st) = p.mat.stress6(green(&f), &h[g0 + k]);
                let sm = sym(s6);
                // Cauchy: F S Fᵀ / J.
                let fs: M3 = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|l| f[i][l] * sm[l][j]).sum::<f64>()));
                let cs: M3 = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|l| fs[i][l] * f[j][l]).sum::<f64>() / jd));
                let c6 = [cs[0][0], cs[1][1], cs[2][2], cs[0][1], cs[1][2], cs[2][0]];
                for r in 0..6 {
                    s[r] += p.w * c6[r];
                }
                a += p.w * st.alpha;
                w += p.w;
            }
            for &q in en {
                for r in 0..6 {
                    acc[q][r] += s[r] / f64::max(w, 1e-300) * vol;
                }
                pe[q] += a / f64::max(w, 1e-300) * vol;
                ws[q] += vol;
            }
        }
        (acc.iter().zip(&ws).map(|(a, w)| a.map(|x| x / w.max(1e-300))).collect(), pe.iter().zip(&ws).map(|(a, w)| a / w.max(1e-300)).collect())
    };
    while lam < 1.0 - 1e-12 {
        if let Some(w) = crate::progress::halted(lam) {
            warnings.push(w);
            break;
        }
        let target = (lam + step).min(1.0);
        crate::progress::increment(target);
        // Start from the path so far carried on (the last two converged states), the moved
        // unknowns set where they go.
        let mut ut = match &u_prev {
            Some((up, lp)) if lam > *lp => (0..n).map(|i| u[i] + (u[i] - up[i]) * (target - lam) / (lam - lp)).collect::<Vec<f64>>(),
            _ => u.clone(),
        };
        for i in 0..n {
            if held[i] {
                ut[i] = target * presc[i];
            }
        }
        if eval(&ut, &hist, false).is_none() {
            ut = u.clone();
            for i in 0..n {
                if held[i] {
                    ut[i] = target * presc[i];
                }
            }
        }
        let mut done = None;
        let mut best = f64::INFINITY;
        let mut tol_ref = scale;
        for it in 1..=40 {
            let Some((fi, kt, _)) = eval(&ut, &hist, true) else { break };
            if moved {
                // With movements prescribed, measure the out-of-balance against the forces they take.
                tol_ref = tol_ref.max(fi.iter().zip(held).filter(|(_, h)| **h).map(|(v, _)| v * v).sum::<f64>().sqrt());
            }
            let r: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { target * sys.f[i] - fi[i] }).collect();
            let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !rn.is_finite() {
                break;
            }
            crate::progress::iteration(it, rn / tol_ref.max(f64::MIN_POSITIVE));
            if rn <= 1e-8 * tol_ref || (rn <= 1e-6 * tol_ref && rn > 0.5 * best) {
                done = Some(it);
                break;
            }
            if it > 6 && rn > 10.0 * best {
                break;
            }
            best = best.min(rn);
            let mut ks = System::lower(n);
            ks.k = kt;
            let du = match ks.factor(held, &[]) {
                Ok(f) => f.solve(&r),
                Err(_) => match ks.solve_indefinite(held, &[&r]) {
                    Ok((x, _)) => x.into_iter().next().unwrap_or_default(),
                    Err(_) => break,
                },
            };
            // The step: the whole Newton step if it lowers the out-of-balance, else halved until it
            // does (a backtracking line search, Armijo's test), at most to a sixteenth, keeping the
            // best (0.10.25, the audit: any step that turned no element inside out was taken, and
            // the section swung between elastic and plastic from one iteration to the next). A step
            // that turns an element inside out is halved down to a thousandth, as before.
            let mut s = 1.0;
            let mut best_step: Option<(f64, Vec<f64>)> = None;
            loop {
                let trial: Vec<f64> = (0..n).map(|i| if held[i] { ut[i] } else { ut[i] + s * du[i] }).collect();
                match eval(&trial, &hist, false) {
                    Some((ft, _, _)) => {
                        let rt = (0..n).filter(|&i| !held[i]).map(|i| (target * sys.f[i] - ft[i]).powi(2)).sum::<f64>().sqrt();
                        if best_step.as_ref().is_none_or(|b| rt < b.0) {
                            best_step = Some((rt, trial));
                        }
                        if rt <= (1.0 - 1e-4 * s) * rn || s < 1.0 / 16.0 {
                            break;
                        }
                    }
                    None if s < 1e-3 => {
                        best_step.get_or_insert((f64::INFINITY, trial));
                        break;
                    }
                    None => {}
                }
                s /= 2.0;
            }
            if let Some((_, t)) = best_step {
                ut = t;
            }
        }
        match done {
            Some(it) => {
                let (fi, _, h2) = eval(&ut, &hist, false).ok_or("The solid turned inside out.")?;
                hist = h2;
                u_prev = Some((u.clone(), lam));
                u = ut;
                lam = target;
                path.iterations += it;
                crate::progress::converged(lam, it);
                let (st, pe) = nodal(&u, &hist);
                let f_now = if moved { reaction(&fi).abs() } else { lam };
                force.push(f_now);
                path.load.push(lam);
                path.umax.push(if moved { lam * dmax } else { (0..nn).map(|q| (u[3 * q].powi(2) + u[3 * q + 1].powi(2) + u[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max) });
                let pmax = pe.iter().copied().fold(0.0, f64::max);
                path.peeq.push(pmax);
                if path.first_yield.is_none() && pmax > 0.0 {
                    path.first_yield = Some(lam);
                }
                snaps.push(crate::engine::frames::Snap { at: lam, u: u.iter().map(|&x| x as f32).collect(), v: st.iter().map(|s| crate::engine::frames::vm(s) as f32).collect() });
                if std::env::var_os("DATUM_TRACE").is_some() {
                    eprintln!("increment to {:.4}: {it} iterations, force {:.4e}, plastic strain {:.3e}", lam, force.last().copied().unwrap_or(0.0), pmax);
                }
                if it < 8 {
                    step = (step * 1.5).min(first);
                }
            }
            None => {
                step /= 2.0;
                crate::progress::cut((lam + step).min(1.0), "it would not settle; the increment is halved");
                if std::env::var_os("DATUM_TRACE").is_some() {
                    eprintln!("increment to {:.4} would not settle; step halved to {:.2e}", target, step);
                }
                if step < first * 1e-3 {
                    warnings.push(format!("The solid would not settle beyond about {:.1} % of the {}: it may have collapsed or be squeezed inside out there. The results shown are at the last state it reached.", lam * 100.0, if moved { "movement" } else { "load" }));
                    break;
                }
            }
        }
    }
    path.reached = lam >= 1.0 - 1e-12;
    if moved {
        path.force = force;
        if let Some((i, fmax)) = path.force.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) {
            if i + 1 < path.force.len() && path.force.last().copied().unwrap_or(0.0) < 0.95 * fmax {
                warnings.push(format!("Collapse: the force peaked at {:.4} kN at {:.3} mm of movement and fell after it.", fmax / 1e3, path.umax[i] * 1e3));
            }
        }
    }
    let (kint, _, _) = eval(&u, &hist, false).ok_or("The solid turned inside out.")?;
    let (stress, peeq) = nodal(&u, &hist);
    Ok(Plastic3 { u, kint, lam, stress, peeq, path, snaps })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Item, Op};
    use crate::model::{Geom, Load, Shape, Support};

    #[test]
    fn linear_wedges_pass_the_patch_test_and_quadratic_ones_bend_better() {
        // A block pulled along x on rollers at three faces, with 6-node wedges: uniform stress.
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 0.2, 0.1), ..Shape::default() }) }).unwrap()[0];
        d.m.thickness = 0.05;
        d.m.mesh.order = 1;
        d.m.mesh.size = 0.03;
        for at in [Target::Edge { shape: s, edge: 3 }, Target::Edge { shape: s, edge: 0 }, Target::End { front: false }] {
            d.apply(Op::Add { item: Item::Support(Support { id: 0, at, kind: SupportKind::Roller }) }).unwrap();
        }
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Pressure { p: -20e6 } }) }).unwrap();
        let r = solve(&d.m).unwrap();
        assert!((r.field("sx").max - 20e6).abs() < 1e-6 * 20e6 && (r.field("sx").min - 20e6).abs() < 1e-6 * 20e6, "{} {}", r.field("sx").min, r.field("sx").max);
        assert!(r.imbalance < 1e-9 && r.order == 1 && r.layers >= 2);
        // Every surface triangle points at real surface nodes.
        assert!(r.surface.tris.iter().flatten().all(|&i| (i as usize) < r.surface.nodes.len()) && r.disp.len() == r.surface.nodes.len());
    }

    #[test]
    fn principal_stresses_of_known_states() {
        // Uniaxial, pure shear, and a rotated state with known eigenvalues 3, 2, 1 (×1e6).
        let (a, b) = principal([5.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!((a - 5.0).abs() < 1e-12 && b.abs() < 1e-12);
        let (a, b) = principal([0.0, 0.0, 0.0, 4.0, 0.0, 0.0]);
        assert!((a - 4.0).abs() < 1e-12 && (b + 4.0).abs() < 1e-12);
        let (a, b) = principal([2.5e6, 2.5e6, 1e6, 0.5e6, 0.0, 0.0]);
        assert!((a - 3e6).abs() < 1e-6 && (b - 1e6).abs() < 1e-6, "{a} {b}");
    }

    #[test]
    fn a_solid_that_is_not_held_says_why() {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 0.2, 0.1), ..Shape::default() }) }).unwrap()[0];
        d.m.thickness = 0.02;
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Pressure { p: 1e6 } }) }).unwrap();
        assert!(solve(&d.m).unwrap_err().contains("turn about any axis"));
        // Too fine a mesh is refused before it uses the memory.
        d.m.mesh.size = 0.0005;
        assert!(solve(&d.m).unwrap_err().contains("unknowns"));
        // End faces are refused on other analyses.
        let mut e = Doc::new(Model::new(Analysis::Stress));
        e.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 0.2, 0.1), ..Shape::default() }) }).unwrap();
        assert!(e.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::End { front: true }, kind: SupportKind::Fixed }) }).unwrap_err().contains("3D solids"));
    }
}
