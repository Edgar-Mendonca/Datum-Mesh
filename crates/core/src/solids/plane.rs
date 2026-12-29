//! Plane stress and plane strain on the triangle mesh: isoparametric 3- and 6-node triangles,
//! edge pressure and forces, gravity and point loads as consistent nodal loads, supports on edges
//! and points (rollers on sloping or curved edges by a stiff spring along the normal), the solve,
//! stresses recovered to the nodes, and the reactions with the equilibrium check.

use crate::mesh::{self, Mesh};
use crate::model::{Analysis, LoadKind, Model, SupportKind, Target};
use crate::sparse::{Stats, System};
use serde::Serialize;

/// Forces a support pushes with, summed over its nodes.
#[derive(Clone, Debug, Serialize)]
pub struct Reaction {
    pub support: u32,
    pub fx: f64,
    pub fy: f64,
}

/// One result field over the nodes, with where it is largest and smallest.
#[derive(Clone, Debug, Serialize)]
pub struct Field {
    pub key: &'static str,
    pub v: Vec<f64>,
    pub min: f64,
    pub max: f64,
    pub at_min: [f64; 2],
    pub at_max: [f64; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct PlaneResults {
    pub mesh: Mesh,
    /// Triangles for drawing: 6-node triangles split into four, so contours follow the curved field.
    #[serde(skip_serializing)]
    pub draw: Vec<[u32; 3]>,
    /// Nodal displacements (m).
    pub disp: Vec<[f64; 2]>,
    /// ux, uy, umag, sx, sy, txy, sz, vm, s1, s2, sf (safety factor against yield; 0 where unknown).
    pub fields: Vec<Field>,
    /// Stresses per element, from the element's own values (not averaged with its neighbours):
    /// sx, sy, txy, sz, vm, s1, s2, sf. Where they differ much from the smoothed fields, the mesh
    /// is too coarse there.
    pub elem: Vec<Field>,
    pub reactions: Vec<Reaction>,
    /// Every applied load and every reaction summed (Fx, Fy, and M about the origin).
    pub applied: [f64; 3],
    pub reacted: [f64; 3],
    /// The size of the loads: nodal forces summed without signs, and their moments likewise.
    pub scale: [f64; 2],
    /// The equilibrium check, as for frames: the largest imbalance over the load scale.
    pub imbalance: f64,
    /// 0.10.22 (the audit): why the balance was not checked, when it was not (an explicit crush,
    /// where inertia carries part of the load); `imbalance` is then not a check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchecked: Option<&'static str>,
    pub stats: Stats,
    pub warnings: Vec<String>,
    /// Plasticity (0.5.0): the load factor against the largest movement, increment by
    /// increment, and how far it got.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PartPath>,
    /// The increments as frames to play (0.6.4), at the mesh nodes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<crate::engine::frames::Frames>,
    /// Moved far, so drawn true to size (0.10.10: large deformation, crushing).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
    /// 0.11.9: how far to trust the result (elastic static solves): the estimated error, the
    /// verdict, where the error is largest and any passes of refinement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<Box<super::accuracy::Accuracy>>,
    /// 0.11.10, heat and stress together: how the heat was stepped in time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<Box<crate::solids::transient::TimeInfo>>,
    /// 0.11.11: the mixed u–p elements used (None: displacement elements); their pressure is
    /// the field `p`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixed: Option<&'static str>,
}

/// An elastic-plastic solve's record (0.5.0).
#[derive(Clone, Debug, Default, Serialize)]
pub struct PartPath {
    /// The load factor of each converged increment, the largest movement and the largest
    /// equivalent plastic strain then.
    pub load: Vec<f64>,
    pub umax: Vec<f64>,
    pub peeq: Vec<f64>,
    /// The load factor at which the part first yields (by its first plastic increment), the
    /// largest reached, and whether it reached the whole load.
    pub first_yield: Option<f64>,
    pub reached: bool,
    pub iterations: usize,
    /// With faces moved by set amounts (0.7.4): the force they take at each increment (N), the
    /// movement being `umax`; empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub force: Vec<f64>,
}

impl PlaneResults {
    pub fn field(&self, k: &str) -> &Field {
        self.fields.iter().find(|f| f.key == k).expect("field")
    }
    pub fn imbalance(&self) -> f64 {
        self.imbalance
    }
}

/// Sums of nodal forces: the net force and moment about the origin, and the forces' unsigned size.
#[derive(Default)]
struct Tally {
    sum: [f64; 3],
    scale: [f64; 2],
}
impl Tally {
    fn add(&mut self, p: [f64; 2], f: [f64; 2]) {
        let m = p[0] * f[1] - p[1] * f[0];
        self.sum[0] += f[0];
        self.sum[1] += f[1];
        self.sum[2] += m;
        self.scale[0] += f[0].abs() + f[1].abs();
    }
}

/// The equilibrium check: |ΣF| over the force scale and |ΣM| over the moment scale.
pub fn imbalance(applied: [f64; 3], reacted: [f64; 3], scale: [f64; 2]) -> f64 {
    let f = if scale[0] > 0.0 { (applied[0] + reacted[0]).abs().max((applied[1] + reacted[1]).abs()) / scale[0] } else { 0.0 };
    let m = if scale[1] > 0.0 { (applied[2] + reacted[2]).abs() / scale[1] } else { 0.0 };
    f.max(m)
}

/// Shape functions and their (ξ, η) derivatives at a point of the reference triangle.
pub(crate) fn shape(order: u8, xi: f64, eta: f64) -> (Vec<f64>, Vec<[f64; 2]>) {
    let l1 = 1.0 - xi - eta;
    if order == 1 {
        return (vec![l1, xi, eta], vec![[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]]);
    }
    let (l2, l3) = (xi, eta);
    let n = vec![l1 * (2.0 * l1 - 1.0), l2 * (2.0 * l2 - 1.0), l3 * (2.0 * l3 - 1.0), 4.0 * l1 * l2, 4.0 * l2 * l3, 4.0 * l3 * l1];
    // dL1 = (−1, −1), dL2 = (1, 0), dL3 = (0, 1).
    let d = vec![
        [-(4.0 * l1 - 1.0), -(4.0 * l1 - 1.0)],
        [4.0 * l2 - 1.0, 0.0],
        [0.0, 4.0 * l3 - 1.0],
        [4.0 * (l1 - l2), -4.0 * l2],
        [4.0 * l3, 4.0 * l2],
        [-4.0 * l3, 4.0 * (l1 - l3)],
    ];
    (n, d)
}

/// Gauss points on the reference triangle (ξ, η, weight; weights sum to ½).
pub(crate) fn gauss(order: u8) -> &'static [(f64, f64, f64)] {
    const G1: [(f64, f64, f64); 1] = [(1.0 / 3.0, 1.0 / 3.0, 0.5)];
    // Six points, exact for degree 4 (curved 6-node triangles).
    const A: f64 = 0.445_948_490_915_965;
    const B: f64 = 0.091_576_213_509_771;
    const WA: f64 = 0.111_690_794_839_005;
    const WB: f64 = 0.054_975_871_827_661;
    const G6: [(f64, f64, f64); 6] = [(A, A, WA), (1.0 - 2.0 * A, A, WA), (A, 1.0 - 2.0 * A, WA), (B, B, WB), (1.0 - 2.0 * B, B, WB), (B, 1.0 - 2.0 * B, WB)];
    if order == 1 { &G1 } else { &G6 }
}

/// Reference coordinates of an element's nodes (for stresses at the nodes).
pub(crate) const NODES_REF: [(f64, f64); 6] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.0), (0.5, 0.5), (0.0, 0.5)];

/// The strain–displacement matrix at a point: B (4 × 2n: εx, εy, γxy and, for axisymmetric
/// solids, the hoop strain u/r), the shape functions and det J.
fn bmat(xy: &[[f64; 2]], order: u8, xi: f64, eta: f64, axi: bool) -> (Vec<[f64; 4]>, Vec<f64>, f64) {
    let (n, d) = shape(order, xi, eta);
    let (mut j11, mut j12, mut j21, mut j22) = (0.0, 0.0, 0.0, 0.0);
    for (k, p) in xy.iter().enumerate() {
        j11 += d[k][0] * p[0];
        j12 += d[k][0] * p[1];
        j21 += d[k][1] * p[0];
        j22 += d[k][1] * p[1];
    }
    let det = j11 * j22 - j12 * j21;
    // dN/dx, dN/dy from the inverse Jacobian; columns of B per node: (εx, εy, γxy) for ux and uy.
    let r: f64 = n.iter().zip(xy).map(|(ni, p)| ni * p[0]).sum();
    let mut b = vec![[0.0; 4]; 2 * xy.len()];
    for k in 0..xy.len() {
        let dx = (j22 * d[k][0] - j12 * d[k][1]) / det;
        let dy = (-j21 * d[k][0] + j11 * d[k][1]) / det;
        // On the axis u = 0, and u/r tends to ∂u/∂r.
        let hoop = if !axi { 0.0 } else if r > 1e-12 * (j11.abs() + j22.abs()) { n[k] / r } else { dx };
        b[2 * k] = [dx, 0.0, dy, hoop];
        b[2 * k + 1] = [0.0, dy, dx, 0.0];
    }
    (b, n, det)
}

/// The elasticity matrix for (εx, εy, γxy, εθ); the hoop row and column are used by
/// axisymmetric solids only.
fn dmat(a: Analysis, e: f64, nu: f64) -> [[f64; 4]; 4] {
    match a {
        Analysis::Strain | Analysis::Axi => {
            let c = e / ((1.0 + nu) * (1.0 - 2.0 * nu));
            let h = if a == Analysis::Axi { c * nu } else { 0.0 };
            let hh = if a == Analysis::Axi { c * (1.0 - nu) } else { 0.0 };
            [[c * (1.0 - nu), c * nu, 0.0, h], [c * nu, c * (1.0 - nu), 0.0, h], [0.0, 0.0, c * (1.0 - 2.0 * nu) / 2.0, 0.0], [h, h, 0.0, hh]]
        }
        _ => {
            let c = e / (1.0 - nu * nu);
            [[c, c * nu, 0.0, 0.0], [c * nu, c, 0.0, 0.0], [0.0, 0.0, c * (1.0 - nu) / 2.0, 0.0], [0.0; 4]]
        }
    }
}
/// The material's elasticity for the part (0.11.7: orthotropic on the model's axes, axis 3
/// across the plane or round the hoop).
fn dmat_of(a: Analysis, mt: &crate::model::Material) -> [[f64; 4]; 4] {
    match mt.elastic.as_ref().and_then(|x| x.d_plane(a == Analysis::Stress, a == Analysis::Axi)) {
        Some((d, _)) => d,
        None => dmat(a, mt.e, mt.nu),
    }
}
fn dot4(d: &[[f64; 4]; 4], v: [f64; 4]) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| d[i][0] * v[0] + d[i][1] * v[1] + d[i][2] * v[2] + d[i][3] * v[3])
}

/// Points on a mesh edge (quadratic or straight) and its tangent, for line integrals.
pub(crate) fn edge_geo(nodes: &[[f64; 2]], e: &mesh::BEdge, s: f64) -> ([f64; 2], [f64; 2], [f64; 3]) {
    let (a, b) = (nodes[e.n[0] as usize], nodes[e.n[2] as usize]);
    if e.n[1] == u32::MAX {
        let n = [1.0 - s, 0.0, s];
        return ([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s], [b[0] - a[0], b[1] - a[1]], n);
    }
    let m = nodes[e.n[1] as usize];
    let n = [(1.0 - s) * (1.0 - 2.0 * s), 4.0 * s * (1.0 - s), s * (2.0 * s - 1.0)];
    let dn = [4.0 * s - 3.0, 4.0 - 8.0 * s, 4.0 * s - 1.0];
    let p = [n[0] * a[0] + n[1] * m[0] + n[2] * b[0], n[0] * a[1] + n[1] * m[1] + n[2] * b[1]];
    let t = [dn[0] * a[0] + dn[1] * m[0] + dn[2] * b[0], dn[0] * a[1] + dn[1] * m[1] + dn[2] * b[1]];
    (p, t, n)
}
pub(crate) const G3: [(f64, f64); 3] = [(0.112_701_665_379_258_3, 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.887_298_334_620_741_7, 5.0 / 18.0)];

/// Mesh and solve a plane stress or plane strain model; with Refine to a Target Error
/// (0.11.9), remesh from the estimated errors and solve again until the target or the passes.
pub fn solve(m: &Model) -> Result<PlaneResults, String> {
    check_part(m)?;
    let ms = mesh::mesh(m)?;
    let r = solve_mesh(m, ms)?;
    match m.mesh.adapt {
        Some(a) => adapt(m, r, a),
        None => Ok(r),
    }
}

/// The most triangles one pass of refinement may ask for (each pass is a full solve).
pub const ADAPT_MOST: f64 = 150_000.0;

/// 0.11.9: refinement to a target error. Each pass gives every element a new size from its error
/// (`accuracy::new_sizes`), takes the smallest at each node, grades the sizes (no more than 0.3
/// times the distance between neighbours) and meshes the part again with them; the local sizes
/// asked for still hold. Stops at the target, after the passes, or when the next mesh would be
/// too large (said in the card's note).
fn adapt(m: &Model, first: PlaneResults, a: crate::model::Adapt) -> Result<PlaneResults, String> {
    use super::accuracy::{new_sizes, Pass};
    let (target, most) = a.bounded();
    let pass = |r: &PlaneResults| Pass { elements: r.mesh.tris.len(), nodes: r.mesh.nodes.len() - r.mesh.split.len(), eta: r.accuracy.as_ref().map(|x| x.eta).unwrap_or(0.0) };
    let mut passes = vec![pass(&first)];
    let mut r = first;
    let mut note = None;
    while passes.len() < most {
        let Some(acc) = r.accuracy.clone() else { break };
        if acc.eta <= target || acc.verdict == "unloaded" {
            break;
        }
        let ms = &r.mesh;
        let ne = ms.tris.len();
        let total = acc.energy + acc.error;
        // Each element's ‖e‖ₑ² back from its share (%): ‖e‖ₑ² = (v/100)² (‖u‖² + ‖e‖²)/N.
        let err = r.elem.iter().find(|f| f.key == "err").map(|f| f.v.clone()).unwrap_or_default();
        let err2: Vec<f64> = err.iter().map(|v| (v / 100.0).powi(2) * total / ne as f64).collect();
        let corner = |k: usize| [0, 1, 2].map(|q| ms.nodes[ms.tris[k][q] as usize]);
        let area = |k: usize| { let [p, q, w] = corner(k); ((q[0] - p[0]) * (w[1] - p[1]) - (w[0] - p[0]) * (q[1] - p[1])).abs() / 2.0 };
        // The size of an equilateral triangle of the same area.
        let h: Vec<f64> = (0..ne).map(|k| (4.0 * area(k) / 3f64.sqrt()).sqrt()).collect();
        let mut hn = new_sizes(&h, &err2, &acc, target, ms.order as usize);
        // Not past the triangles one pass may have: all sizes scaled up together if so.
        let count: f64 = (0..ne).map(|k| area(k) / (hn[k] * hn[k] * 0.43)).sum();
        if count > ADAPT_MOST {
            let f = (count / ADAPT_MOST).sqrt();
            hn.iter_mut().for_each(|x| *x *= f);
            note = Some(format!("Pass {} was held to about {} elements (each pass is a full solve).", passes.len() + 1, ADAPT_MOST as usize));
        }
        let mut nodal = vec![f64::INFINITY; ms.nodes.len()];
        for (k, t) in ms.tris.iter().enumerate() {
            for &q in t {
                nodal[q as usize] = nodal[q as usize].min(hn[k]);
            }
        }
        let tris: Vec<[u32; 3]> = ms.tris.iter().map(|t| [t[0], t[1], t[2]]).collect();
        let sf = mesh::SizeField::new(&ms.nodes, &tris, nodal, 0.3);
        let next = match mesh::mesh_sized(m, Some(&sf)).and_then(|ms| solve_mesh(m, ms)) {
            Ok(x) => x,
            Err(e) => {
                note = Some(format!("Refinement stopped after pass {}: {e}", passes.len()));
                break;
            }
        };
        passes.push(pass(&next));
        r = next;
    }
    let eta = r.accuracy.as_ref().map(|x| x.eta).unwrap_or(0.0);
    let reached = eta <= target;
    if !reached && note.is_none() {
        note = Some(format!(
            "The target of {:.1} % was not reached in {} passes ({:.1} % now). Where the error stays high (a sharp inside corner, a point load) the stress has no finite value to converge to: round the corner or spread the load, or allow more passes.",
            target * 100.0,
            passes.len(),
            eta * 100.0
        ));
    }
    if let Some(acc) = r.accuracy.as_mut() {
        acc.target = Some(target);
        acc.passes = passes;
        acc.reached = Some(reached);
        acc.note = note;
    }
    Ok(r)
}

/// The natural frequencies and mode shapes of a part (0.2.2), with consistent masses from each
/// material's density.
pub fn modes(m: &Model, count: usize) -> Result<PartModes, String> {
    check_part(m)?;
    let ms = mesh::mesh(m)?;
    match run(m, ms, Some(count), None, None)? {
        Out::Modes(r) => Ok(*r),
        Out::Static(_) => unreachable!(),
    }
}

/// One natural mode of a part: frequency and the movement of every node (largest 1).
#[derive(Clone, Debug, Serialize)]
pub struct PartMode {
    pub f: f64,
    pub disp: Vec<[f64; 2]>,
}
#[derive(Clone, Debug, Serialize)]
pub struct PartModes {
    pub mesh: Mesh,
    #[serde(skip_serializing)]
    pub draw: Vec<[u32; 3]>,
    pub modes: Vec<PartMode>,
    pub equations: usize,
    pub iterations: usize,
    pub ms: f64,
    /// 0.10.14: each mode's residual ‖Kφ − λMφ‖/‖Kφ‖, and a warning when they did not settle.
    pub residuals: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

enum Out {
    Static(Box<PlaneResults>),
    Modes(Box<PartModes>),
}

pub(crate) fn check_part(m: &Model) -> Result<(), String> {
    if !matches!(m.analysis, Analysis::Stress | Analysis::Strain | Analysis::Axi) {
        return Err("This solves plane stress, plane strain and axisymmetric models.".into());
    }
    if m.loads.iter().any(|l| matches!((&l.kind, &l.at), (crate::model::LoadKind::Settlement { .. }, crate::model::Target::Edge { .. }))) {
        return Err("An edge moved by a set amount is solved in time: make the step an explicit one (Solve › Steps), as for crushing (0.10.7).".into());
    }
    if m.analysis == Analysis::Axi {
        if let Some(b) = m.bounds() {
            if b[0] < -1e-9 * (b[2] - b[0]).max(b[3] - b[1]) {
                return Err("An axisymmetric part is drawn as its half-section to the right of the axis (x is the radius, x ≥ 0): move it so no part of it is left of x = 0.".into());
            }
        }
    }
    Ok(())
}

pub fn solve_mesh(m: &Model, ms: Mesh) -> Result<PlaneResults, String> {
    match run(m, ms, None, None, None)? {
        Out::Static(r) => Ok(*r),
        Out::Modes(_) => unreachable!(),
    }
}

/// 0.11.10: a linear static solve on the mesh with every node's temperature given (heat and
/// stress together), the thermal strain from its change from the stress-free temperature.
pub(crate) fn solve_temps(m: &Model, ms: Mesh, temps: &[f64]) -> Result<PlaneResults, String> {
    match run(m, ms, None, None, Some(temps))? {
        Out::Static(r) => Ok(*r),
        Out::Modes(_) => unreachable!(),
    }
}

/// The consistent mass ∫ ρ Nᵀ N over each element, for both directions (6-point rule: exact for
/// 6-node triangles' mass).
fn mass(m: &Model, ms: &Mesh, area_w: &dyn Fn([f64; 2]) -> f64) -> Vec<(usize, usize, f64)> {
    let rho: std::collections::HashMap<u32, f64> = m.materials.iter().map(|x| (x.id, x.rho)).collect();
    let mut out = vec![];
    for (k, tri) in ms.tris.iter().enumerate() {
        let r = rho.get(&ms.mat[k]).copied().unwrap_or(0.0);
        let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
        let nd = xy.len();
        let mut me = vec![0.0; nd * nd];
        for &(xi, eta, w) in gauss(2) {
            let (_, n, det) = bmat(&xy, ms.order, xi, eta, false);
            let pt = [n.iter().zip(&xy).map(|(ni, p)| ni * p[0]).sum::<f64>(), 0.0];
            let f = w * det * area_w(pt) * r;
            for i in 0..nd {
                for j in 0..nd {
                    me[i * nd + j] += n[i] * n[j] * f;
                }
            }
        }
        for i in 0..nd {
            for j in 0..nd {
                for c in 0..2 {
                    out.push((2 * tri[i] as usize + c, 2 * tri[j] as usize + c, me[i * nd + j]));
                }
            }
        }
    }
    out
}

/// An elastic-plastic solve of a part (0.5.0): the loads in `increments` steps, every material
/// with a yield strength yielding by von Mises (J2) with its hardening.
pub fn solve_plastic(m: &Model, increments: usize) -> Result<PlaneResults, String> {
    check_part(m)?;
    if m.analysis == Analysis::Heat {
        return Err("Plasticity is for parts in stress, not heat conduction.".into());
    }
    let ms = mesh::mesh(m)?;
    match run(m, ms, None, Some(increments.max(1)), None)? {
        Out::Static(r) => Ok(*r),
        Out::Modes(_) => unreachable!(),
    }
}

fn run(m: &Model, ms: Mesh, modes_wanted: Option<usize>, plastic: Option<usize>, given: Option<&[f64]>) -> Result<Out, String> {
    let axi = m.analysis == Analysis::Axi;
    let t = if m.analysis == Analysis::Strain { 1.0 } else { m.thickness };
    // What an area or a length of the drawing stands for: the thickness in plane stress, a metre
    // in plane strain, and the full circle 2πr in an axisymmetric solid.
    let area_w = |p: [f64; 2]| if axi { std::f64::consts::TAU * p[0] } else { t };
    // Edge forces are per length for the whole thickness in a plate; round the circle when turned.
    let len_w = |p: [f64; 2]| if axi { std::f64::consts::TAU * p[0] } else { 1.0 };
    let nn = ms.nodes.len();
    let mut sys = System::new(2 * nn);
    let mut warnings = vec![];
    let g = m.loads.iter().filter_map(|l| if let (LoadKind::Gravity { gx, gy, .. }, Target::Body) = (&l.kind, &l.at) { Some([*gx, *gy]) } else { None }).fold([0.0, 0.0], |a, b| [a[0] + b[0], a[1] + b[1]]);
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    let ord = ms.order;
    // Thermal stress (0.2.0): the change of temperature at every node from the stress-free one,
    // from fixed temperatures, fluxes and convection solved on this mesh, plus any uniform change.
    let (temps, dt) = temperatures(m, &ms, given)?;
    if temps.is_none() && m.loads.iter().any(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Heat { .. })) {
        warnings.push("Heat fluxes and generation need a fixed temperature or convection somewhere to set the temperatures for thermal stress; they were left out.".into());
    }
    // The free thermal strain (x, y, xy, hoop); in plane strain the held length along the body
    // adds (1 + ν); a turned solid grows round its circumference too.
    let eps0 = |mt: &crate::model::Material, dt: f64| { let e = mt.alpha * dt * if m.analysis == Analysis::Strain { 1.0 + mt.nu } else { 1.0 }; [e, e, 0.0, if axi { e } else { 0.0 }] };
    // 0.11.11: mixed u–p elements (6/1) for a nearly incompressible material, in linear solves.
    let mixed = super::mixed::choose(m, ord, false, 0, plastic.is_some(), &mut warnings)?;
    let mut upels: Vec<super::mixed::UpEl> = Vec::with_capacity(if mixed.is_some() { ms.tris.len() } else { 0 });
    for (k, tri) in ms.tris.iter().enumerate() {
        let mt = mats.get(&ms.mat[k]).ok_or("A shape's material is missing.")?;
        let d = dmat_of(m.analysis, mt);
        let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
        let nd = 2 * xy.len();
        let mut ke = vec![0.0; nd * nd];
        let mut fe = vec![0.0; nd];
        if mixed.is_some() {
            let (gm, kappa) = super::mixed::moduli(mt.e, mt.nu);
            let mut pts = vec![];
            for &(xi, eta, w) in gauss(ord) {
                let (b, n, det) = bmat(&xy, ord, xi, eta, axi);
                if det <= 0.0 {
                    return Err("The mesh has a folded element; try a different element size.".into());
                }
                let pt = [n.iter().zip(&xy).map(|(ni, p)| ni * p[0]).sum::<f64>(), 0.0];
                let f = w * det * area_w(pt);
                let ev0 = dt.as_ref().map_or(0.0, |dt| 3.0 * mt.alpha * n.iter().zip(tri.iter()).map(|(ni, &i)| ni * dt[i as usize]).sum::<f64>());
                pts.push(super::mixed::Point { b: b.iter().map(|c| super::mixed::from_plane(*c)).collect(), np: vec![1.0], w: f, ev0 });
                if g != [0.0, 0.0] && mt.rho > 0.0 {
                    for (q, ni) in n.iter().enumerate() {
                        fe[2 * q] += ni * mt.rho * g[0] * f;
                        fe[2 * q + 1] += ni * mt.rho * g[1] * f;
                    }
                }
            }
            let el = super::mixed::element(&pts, gm, kappa, 0)?;
            for i in 0..nd {
                fe[i] += el.f[i];
                for j in i..nd {
                    ke[i * nd + j] = el.k[i * nd + j];
                }
            }
            upels.push(el);
        }
        for &(xi, eta, w) in gauss(ord).iter().filter(|_| mixed.is_none()) {
            let (b, n, det) = bmat(&xy, ord, xi, eta, axi);
            if det <= 0.0 {
                return Err("The mesh has a folded element; try a different element size.".into());
            }
            let pt = [n.iter().zip(&xy).map(|(ni, p)| ni * p[0]).sum::<f64>(), 0.0];
            let f = w * det * area_w(pt);
            // DB columns.
            let db: Vec<[f64; 4]> = b.iter().map(|c| dot4(&d, *c)).collect();
            for i in 0..nd {
                for j in i..nd {
                    let v = (b[i][0] * db[j][0] + b[i][1] * db[j][1] + b[i][2] * db[j][2] + b[i][3] * db[j][3]) * f;
                    ke[i * nd + j] += v;
                }
            }
            if g != [0.0, 0.0] && mt.rho > 0.0 {
                for (q, ni) in n.iter().enumerate() {
                    fe[2 * q] += ni * mt.rho * g[0] * f;
                    fe[2 * q + 1] += ni * mt.rho * g[1] * f;
                }
            }
            if let Some(dt) = &dt {
                // f = ∫ Bᵀ D ε₀.
                let s0 = dot4(&d, eps0(mt, n.iter().zip(tri.iter()).map(|(ni, &i)| ni * dt[i as usize]).sum()));
                for i in 0..nd {
                    fe[i] += (b[i][0] * s0[0] + b[i][1] * s0[1] + b[i][2] * s0[2] + b[i][3] * s0[3]) * f;
                }
            }
        }
        let dof = |i: usize| 2 * tri[i / 2] as usize + i % 2;
        for i in 0..nd {
            for j in i..nd {
                let v = ke[i * nd + j];
                sys.add(dof(i), dof(j), v);
                if i != j {
                    sys.add(dof(j), dof(i), v);
                }
            }
            sys.f[dof(i)] += fe[i];
        }
    }
    // Edge loads.
    // The length of an edge (in a turned solid, the area of the surface it sweeps).
    let edge_len = |shape: u32, edge: u32| -> f64 {
        ms.edges.iter().filter(|e| e.shape == shape && e.edge == edge).map(|e| G3.iter().map(|&(s, w)| { let (p, tg, _) = edge_geo(&ms.nodes, e, s); w * tg[0].hypot(tg[1]) * len_w(p) }).sum::<f64>()).sum()
    };
    let point_node = |x: f64, y: f64| ms.points.iter().find(|p| p.0 == [x, y]).map(|p| p.1 as usize);
    for l in &m.loads {
        match (&l.kind, &l.at) {
            (LoadKind::Pressure { .. } | LoadKind::Traction { .. }, Target::Edge { shape, edge }) => {
                let tr_total = if let LoadKind::Traction { fx, fy, total: true, .. } = l.kind { let len = edge_len(*shape, *edge); if len > 0.0 { Some([fx / len, fy / len]) } else { None } } else { None };
                for e in ms.edges.iter().filter(|e| e.shape == *shape && e.edge == *edge) {
                    for &(s, w) in &G3 {
                        let (pt, tg, n) = edge_geo(&ms.nodes, e, s);
                        // Mesh edges run with the material on their left: the outward normal is (ty, −tx).
                        let jl = tg[0].hypot(tg[1]);
                        let out = [tg[1] / jl, -tg[0] / jl];
                        let tr = match l.kind {
                            LoadKind::Pressure { p } => [-p * out[0], -p * out[1]],
                            LoadKind::Traction { fx, fy, total, .. } => if total { tr_total.unwrap_or([0.0, 0.0]) } else { [fx, fy] },
                            _ => [0.0, 0.0],
                        };
                        for (q, ni) in n.iter().enumerate() {
                            let node = e.n[q];
                            if node == u32::MAX {
                                continue;
                            }
                            for c in 0..2 {
                                // Pressure acts per area (times the thickness); an edge force is per
                                // length of edge for the whole thickness, or the whole force.
                                let tt = if matches!(l.kind, LoadKind::Pressure { .. }) { area_w(pt) } else { len_w(pt) };
                                sys.f[2 * node as usize + c] += ni * tr[c] * w * jl * tt;
                            }
                        }
                    }
                }
            }
            (LoadKind::Bearing { .. }, Target::Edge { .. }) if axi => warnings.push("A pin load does not act on an axisymmetric solid (a pin is not round the axis); it was left out.".into()),
            (LoadKind::Bearing { fx, fy }, Target::Edge { shape, edge }) => {
                // The pin presses where the edge's outward normal points against the force:
                // p = p₀ max(0, −n·F̂), pushing into the part; p₀ makes the push along F̂ equal |F|.
                let f = fx.hypot(*fy);
                if f == 0.0 {
                    continue;
                }
                let dir = [fx / f, fy / f];
                let es: Vec<&mesh::BEdge> = ms.edges.iter().filter(|e| e.shape == *shape && e.edge == *edge).collect();
                let cos = |tg: [f64; 2]| { let jl = tg[0].hypot(tg[1]); (-(tg[1] / jl * dir[0] - tg[0] / jl * dir[1])).max(0.0) };
                let along: f64 = es.iter().map(|e| G3.iter().map(|&(s, w)| { let (_, tg, _) = edge_geo(&ms.nodes, e, s); let c = cos(tg); c * c * w * tg[0].hypot(tg[1]) }).sum::<f64>()).sum();
                if along <= 0.0 {
                    warnings.push("A pin load pushes away from its edge everywhere (the edge faces the other way): it was left out. Put it on the far side of the hole, or reverse the force.".into());
                    continue;
                }
                let p0 = f / along;
                for e in &es {
                    for &(s, w) in &G3 {
                        let (_, tg, n) = edge_geo(&ms.nodes, e, s);
                        let jl = tg[0].hypot(tg[1]);
                        let out = [tg[1] / jl, -tg[0] / jl];
                        let p = p0 * cos(tg);
                        for (q, ni) in n.iter().enumerate() {
                            let node = e.n[q];
                            if node != u32::MAX {
                                for c in 0..2 {
                                    sys.f[2 * node as usize + c] -= ni * p * out[c] * w * jl;
                                }
                            }
                        }
                    }
                }
            }
            (LoadKind::Force { fx, fy, .. }, Target::Point { x, y }) => {
                if let Some(n) = point_node(*x, *y) {
                    sys.f[2 * n] += fx;
                    sys.f[2 * n + 1] += fy;
                } else {
                    warnings.push(format!("A point load at ({x}, {y}) is outside the part; it was left out."));
                }
            }
            (LoadKind::Gravity { .. }, _) => {}
            (LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. } | LoadKind::Warming { .. }, _) => {}
            _ => warnings.push("A load that does not act on parts (it belongs to frames) was left out.".into()),
        }
    }
    let mut applied = Tally::default();
    for n in 0..nn {
        applied.add(ms.nodes[n], [sys.f[2 * n], sys.f[2 * n + 1]]);
    }
    if applied.scale[0] == 0.0 {
        warnings.push("The model has no loads, so nothing moves. Add a pressure, an edge force, a point force or gravity (Loads tab).".into());
    }
    // Supports.
    let mut held = vec![false; 2 * nn];
    let diag_mean = {
        let mut dg = vec![0.0; 2 * nn];
        for &(i, j, v) in &sys.k {
            if i == j {
                dg[i] += v;
            }
        }
        dg.iter().sum::<f64>() / dg.len().max(1) as f64
    };
    let kpen = 1e7 * diag_mean;
    let mut penalties: Vec<(u32, usize, [f64; 2])> = vec![]; // (support, node, normal)
    let mut springs: Vec<(u32, usize, f64, f64)> = vec![];
    let mut sup_nodes: Vec<(u32, Vec<(usize, [bool; 2])>)> = vec![];
    for s in &m.supports {
        let mut nodes: Vec<(usize, [bool; 2])> = vec![];
        if matches!(s.kind, SupportKind::Temperature { .. }) {
            // Fixed temperatures set the temperatures for thermal stress; they hold nothing.
            continue;
        }
        match (&s.kind, &s.at) {
            (k, Target::Edge { shape, edge }) => {
                let es: Vec<&mesh::BEdge> = ms.edges.iter().filter(|e| e.shape == *shape && e.edge == *edge).collect();
                match k {
                    SupportKind::Fixed | SupportKind::Pinned => {
                        for e in &es {
                            for &n in e.n.iter().filter(|n| **n != u32::MAX) {
                                nodes.push((n as usize, [true, true]));
                            }
                        }
                    }
                    SupportKind::Roller | SupportKind::Symmetry => {
                        // The normal at each node, averaged over the mesh edges that meet there.
                        let mut nrm: std::collections::BTreeMap<usize, [f64; 2]> = std::collections::BTreeMap::new();
                        for e in &es {
                            for (q, &n) in e.n.iter().enumerate() {
                                if n == u32::MAX {
                                    continue;
                                }
                                let (_, tg, _) = edge_geo(&ms.nodes, e, q as f64 / 2.0);
                                let jl = tg[0].hypot(tg[1]);
                                let v = nrm.entry(n as usize).or_insert([0.0, 0.0]);
                                v[0] += tg[1] / jl;
                                v[1] -= tg[0] / jl;
                            }
                        }
                        for (n, v) in nrm {
                            let l = v[0].hypot(v[1]);
                            let nv = [v[0] / l, v[1] / l];
                            if nv[1].abs() < 1e-9 {
                                nodes.push((n, [true, false]));
                            } else if nv[0].abs() < 1e-9 {
                                nodes.push((n, [false, true]));
                            } else {
                                penalties.push((s.id, n, nv));
                            }
                        }
                    }
                    _ => warnings.push("A support that does not act on parts was left out.".into()),
                }
            }
            (k, Target::Point { x, y }) => {
                let Some(n) = point_node(*x, *y) else { continue };
                match k {
                    SupportKind::Fixed | SupportKind::Pinned => nodes.push((n, [true, true])),
                    SupportKind::RollerX => nodes.push((n, [false, true])),
                    SupportKind::RollerY => nodes.push((n, [true, false])),
                    SupportKind::Spring { kx, ky, .. } => springs.push((s.id, n, *kx, *ky)),
                    _ => warnings.push("A support that does not act on a point was left out.".into()),
                }
            }
            _ => warnings.push("A support on a node of a frame does not act on parts; it was left out.".into()),
        }
        for (n, h) in &nodes {
            held[2 * n] |= h[0];
            held[2 * n + 1] |= h[1];
        }
        sup_nodes.push((s.id, nodes));
    }
    if axi {
        // Points on the axis cannot move away from it.
        let size = m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(1.0);
        for (n, p) in ms.nodes.iter().enumerate() {
            if p[0].abs() <= 1e-9 * size {
                held[2 * n] = true;
            }
        }
    }
    for &(_, n, nv) in &penalties {
        for a in 0..2 {
            for b in 0..2 {
                sys.add(2 * n + a, 2 * n + b, kpen * nv[a] * nv[b]);
            }
        }
    }
    for &(_, n, kx, ky) in &springs {
        sys.add(2 * n, 2 * n, kx);
        sys.add(2 * n + 1, 2 * n + 1, ky);
    }
    if let Some(count) = modes_wanted {
        let t0 = std::time::Instant::now();
        let mm = mass(m, &ms, &area_w);
        let (found, iterations) = crate::modal::lowest(&sys, &mm, &held, count)?;
        let residuals: Vec<f64> = found.iter().map(|md| md.residual).collect();
        let warnings = crate::modal::note("natural frequencies", iterations, &residuals).into_iter().collect();
        let equations = held.iter().filter(|h| !**h).count();
        let modes = found.into_iter().map(|md| PartMode { f: md.f, disp: (0..nn).map(|i| [md.shape[2 * i], md.shape[2 * i + 1]]).collect() }).collect();
        let draw = draw_tris(&ms);
        return Ok(Out::Modes(Box::new(PartModes { mesh: ms, draw, modes, equations, iterations, ms: t0.elapsed().as_secs_f64() * 1e3, residuals, warnings })));
    }
    // Plasticity (0.5.0): the elastic-plastic solve gives the movements, the correction of the
    // internal forces (K u minus them) and each element's stresses and plastic strain.
    let mut path = None;
    let mut frames = None;
    let mut corr = vec![0.0; 2 * nn];
    let mut gauss_out: Option<Vec<([f64; 4], f64)>> = None;
    let (u, stats) = if let Some(inc) = plastic {
        let t0 = std::time::Instant::now();
        let pe = plastic_solve(m, &ms, &sys, &held, inc, &area_w, dt.as_deref(), &mut warnings)?;
        corr = pe.corr;
        gauss_out = Some(pe.elem);
        // Stopped short (collapse): the loads it carries are that share of them.
        let lam = pe.path.load.last().copied().unwrap_or(1.0);
        if lam < 1.0 {
            for v in applied.sum.iter_mut() {
                *v *= lam;
            }
            for v in applied.scale.iter_mut() {
                *v *= lam;
            }
            for v in sys.f.iter_mut() {
                *v *= lam;
            }
        }
        path = Some(pe.path);
        frames = crate::engine::frames::Frames::from_snaps("load", "vm", &pe.snaps, &(0..nn).collect::<Vec<_>>(), 2);
        (pe.u, Stats { equations: held.iter().filter(|h| !**h).count(), ms: t0.elapsed().as_secs_f64() * 1e3, ..Default::default() })
    } else {
        sys.solve(&held, &vec![0.0; 2 * nn])?
    };
    if let Some(res) = stats.residual.filter(|r| *r > super::mixed::residual_limit(m)) {
        // Rollers on curved or sloping edges are stiff springs, so a part they hold only nearly
        // (a roller on one arc lets it turn about the arc's centre) is not caught as a mechanism.
        warnings.push(format!("The supports barely hold the part (the equations were solved only to {:.0e}): it can probably turn or slide. Add a fixed or pinned support, or rollers on edges at an angle to each other.", res));
    }
    // Reactions: K u − f at held unknowns (each node counted once, for the support that holds it
    // first), plus the stiff springs of rollers on sloping edges and the springs.
    let ku: Vec<f64> = sys.mul(&u).iter().zip(&corr).map(|(a, c)| a - c).collect();
    let mut taken = vec![false; 2 * nn];
    let mut reactions = vec![];
    let mut reacted = Tally::default();
    for (sid, nodes) in &sup_nodes {
        let mut r = [0.0; 2];
        let mut add = |n: usize, f: [f64; 2]| {
            r[0] += f[0];
            r[1] += f[1];
            reacted.add(ms.nodes[n], f);
        };
        for (n, h) in nodes {
            let mut f = [0.0; 2];
            for c in 0..2 {
                if h[c] && !taken[2 * n + c] {
                    taken[2 * n + c] = true;
                    f[c] = ku[2 * n + c] - sys.f[2 * n + c];
                }
            }
            add(*n, f);
        }
        for &(s2, n, nv) in &penalties {
            if s2 == *sid {
                let un = u[2 * n] * nv[0] + u[2 * n + 1] * nv[1];
                add(n, [-kpen * un * nv[0], -kpen * un * nv[1]]);
            }
        }
        for &(s2, n, kx, ky) in &springs {
            if s2 == *sid {
                add(n, [-kx * u[2 * n], -ky * u[2 * n + 1]]);
            }
        }
        reactions.push(Reaction { support: *sid, fx: r[0], fy: r[1] });
    }
    // As for frames: moments are judged against the forces times the model's reach from the
    // origin (a pressure on a bore centred there has no moment of its own to compare with).
    let reach = ms.nodes.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max) + m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(0.0);
    applied.scale[1] = applied.scale[0] * reach;
    // In a turned solid, radial forces round the circle cancel by themselves and moments about the
    // origin mean nothing: only the forces along the axis must balance.
    let imbalance = if axi {
        if applied.scale[0] > 0.0 { (applied.sum[1] + reacted.sum[1]).abs() / applied.scale[0] } else { 0.0 }
    } else {
        imbalance(applied.sum, reacted.sum, applied.scale)
    };
    // Stresses at each element's nodes, averaged over the elements of the same material that
    // share a node (weighted by area). 0.11.9: a node where materials meet has one value per
    // material (`Split`): the stress jumps there, and averaging across hid the jump.
    let split = super::accuracy::Split::new(nn, &ms.tris, |e| ms.mat[e]);
    let nd = split.len();
    let did = |k: usize, q: usize| split.id(ms.tris[k][q], ms.mat[k]);
    let mut acc = vec![[0.0f64; 4]; nd];
    let mut wsum = vec![0.0f64; nd];
    let ne = ms.tris.len();
    let mut ecols: Vec<(&'static str, Vec<f64>)> = ["sx", "sy", "txy", "sz", "vm", "s1", "s2", "sf"].iter().map(|k| (*k, Vec::with_capacity(ne))).collect();
    let mut centres = Vec::with_capacity(ne);
    for (k, tri) in ms.tris.iter().enumerate() {
        let mt = mats[&ms.mat[k]];
        let d = dmat_of(m.analysis, mt);
        let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
        let (_, _, det0) = bmat(&xy, ord, 1.0 / 3.0, 1.0 / 3.0, axi);
        let area = det0.abs() / 2.0;
        let mut es = [0.0f64; 4];
        for (q, &(xi, eta)) in NODES_REF.iter().take(tri.len()).enumerate() {
            let (b, _, _) = bmat(&xy, ord, xi, eta, axi);
            let mut eps = [0.0; 4];
            for (i, c) in b.iter().enumerate() {
                let ui = u[2 * tri[i / 2] as usize + i % 2];
                for r in 0..4 {
                    eps[r] += c[r] * ui;
                }
            }
            // 0.11.11, mixed: 2G e′ − p m from the whole strain (an even thermal expansion has
            // no deviatoric part; it enters through the pressure).
            let mix6 = upels.get(k).map(|el| {
                let de: Vec<f64> = tri.iter().flat_map(|&i| [u[2 * i as usize], u[2 * i as usize + 1]]).collect();
                super::mixed::stress(mt.e / (2.0 * (1.0 + mt.nu)), super::mixed::from_plane(eps), el.pressure(&de)[0])
            });
            // Stress comes from the strain beyond the free thermal strain.
            let dtn = dt.as_ref().map(|v| v[tri[q] as usize]).unwrap_or(0.0);
            let e0 = eps0(mt, dtn);
            for r in 0..4 {
                eps[r] -= e0[r];
            }
            let s4 = dot4(&d, eps);
            let mut s = [s4[0], s4[1], s4[2]];
            // The stress across the plane: plane strain holds the length along the body
            // (σz = ν(σx + σy) − EαΔT); a turned solid has its hoop stress σθ.
            let mut sz = match m.analysis {
                Analysis::Strain => match mt.elastic.as_ref().and_then(|x| x.d_plane(false, false)) {
                    // Orthotropic (0.11.7; no thermal strain, refused before): σz = D31 εx + D32 εy.
                    Some((_, row)) => row[0] * eps[0] + row[1] * eps[1],
                    None => mt.nu * (s[0] + s[1]) - mt.e * mt.alpha * dtn,
                },
                Analysis::Axi => s4[3],
                _ => 0.0,
            };
            if let Some(s6) = mix6 {
                s = [s6[0], s6[1], s6[3]];
                sz = s6[2];
            }
            // Elastic-plastic: the element's own stress (the mean of its points').
            if let Some(g) = &gauss_out {
                let (sg, _) = g[k];
                s = [sg[0], sg[1], sg[3]];
                sz = sg[2];
            }
            let n = did(k, q);
            for r in 0..3 {
                acc[n][r] += s[r] * area;
            }
            acc[n][3] += sz * area;
            wsum[n] += area;
            for (r, v) in [s[0], s[1], s[2], sz].iter().enumerate() {
                es[r] += v / tri.len() as f64;
            }
        }
        for (c, v) in ecols.iter_mut().zip(stress_set(es, mt.fy)) {
            c.1.push(v);
        }
        centres.push([(xy[0][0] + xy[1][0] + xy[2][0]) / 3.0, (xy[0][1] + xy[1][1] + xy[2][1]) / 3.0]);
    }
    let fy_node = {
        // The weakest yield strength of the elements at each node.
        let mut v = vec![f64::INFINITY; nd];
        for (k, tri) in ms.tris.iter().enumerate() {
            let fy = mats[&ms.mat[k]].fy;
            for q in 0..tri.len() {
                let n = did(k, q);
                v[n] = v[n].min(fy);
            }
        }
        v
    };
    // The nodes shown: the mesh's, then one more at an interface for each material past the first.
    let shown: Vec<[f64; 2]> = (0..nd).map(|i| ms.nodes[split.base(i)]).collect();
    let mut cols: Vec<(&'static str, Vec<f64>)> = ["ux", "uy", "umag", "sx", "sy", "txy", "sz", "vm", "s1", "s2", "sf"].iter().map(|k| (*k, Vec::with_capacity(nd))).collect();
    for i in 0..nd {
        let n = split.base(i);
        let w = wsum[i].max(1e-300);
        let st = stress_set([acc[i][0] / w, acc[i][1] / w, acc[i][2] / w, acc[i][3] / w], fy_node[i]);
        let vals = [u[2 * n], u[2 * n + 1], u[2 * n].hypot(u[2 * n + 1]), st[0], st[1], st[2], st[3], st[4], st[5], st[6], st[7]];
        for (k, v) in vals.iter().enumerate() {
            cols[k].1.push(*v);
        }
    }
    // 0.11.11: the mixed elements' pressure (positive in compression, −(σx + σy + σz)/3), each
    // element's own and averaged at the nodes by area within one material.
    let pe: Option<Vec<f64>> = (!upels.is_empty()).then(|| upels.iter().zip(&ms.tris).map(|(el, tri)| el.pressure(&tri.iter().flat_map(|&i| [u[2 * i as usize], u[2 * i as usize + 1]]).collect::<Vec<f64>>())[0]).collect());
    if let Some(pe) = &pe {
        let mut acc = vec![0.0; nd];
        let mut w = vec![0.0; nd];
        for (k, tri) in ms.tris.iter().enumerate() {
            let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
            let a = bmat(&xy, ord, 1.0 / 3.0, 1.0 / 3.0, axi).2.abs();
            for q in 0..tri.len() {
                acc[did(k, q)] += pe[k] * a;
                w[did(k, q)] += a;
            }
        }
        cols.push(("p", acc.iter().zip(&w).map(|(a, w)| a / w.max(1e-300)).collect()));
        ecols.push(("p", pe.clone()));
    }
    // 0.11.9: the accuracy card of an elastic result, and each element's estimated error.
    let mut accuracy = None;
    if gauss_out.is_none() {
        let (card, err) = estimate(m, &ms, &split, &u, dt.as_deref(), &area_w, imbalance, pe.as_deref());
        let mut node_err = vec![0.0; nd];
        let mut cnt = vec![0.0; nd];
        for (k, tri) in ms.tris.iter().enumerate() {
            for q in 0..tri.len() {
                node_err[did(k, q)] += err[k];
                cnt[did(k, q)] += 1.0;
            }
        }
        for (v, c) in node_err.iter_mut().zip(&cnt) {
            *v /= f64::max(*c, 1.0);
        }
        cols.push(("err", node_err));
        ecols.push(("err", err));
        accuracy = Some(Box::new(card));
    }
    let mut fields: Vec<Field> = cols.into_iter().map(|(key, v)| field(key, v, &shown)).collect();
    if let Some(g) = &gauss_out {
        // Equivalent plastic strain at the nodes, from the elements round each (by area).
        let mut acc = vec![0.0; nn];
        let mut w = vec![0.0; nn];
        for (k, tri) in ms.tris.iter().enumerate() {
            let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
            let (_, _, det0) = bmat(&xy, ord, 1.0 / 3.0, 1.0 / 3.0, axi);
            for &n in tri {
                acc[n as usize] += g[k].1 * det0.abs();
                w[n as usize] += det0.abs();
            }
        }
        fields.push(field("peeq", (0..nd).map(|i| { let i = split.base(i); if w[i] > 0.0 { acc[i] / w[i] } else { 0.0 } }).collect(), &shown));
    }
    if let Some(t) = temps {
        fields.push(field("t", (0..nd).map(|i| t[split.base(i)]).collect(), &shown));
    }
    let elem = ecols.into_iter().map(|(key, v)| field(key, v, &centres)).collect();
    let disp = (0..nd).map(|i| { let n = split.base(i); [u[2 * n], u[2 * n + 1]] }).collect();
    // The mesh as shown: each element on its material's nodes (the same mesh where there is one material).
    let tris: Option<Vec<Vec<u32>>> = (nd > nn).then(|| (0..ms.tris.len()).map(|k| (0..ms.tris[k].len()).map(|q| did(k, q) as u32).collect()).collect());
    let mut ms = ms;
    if let Some(tris) = tris {
        ms.tris = tris;
        ms.nodes = shown;
        ms.split = split.of.clone();
    }
    let draw = draw_tris(&ms);
    let size = m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(1.0);
    let umax = (0..nn).map(|n| u[2 * n].hypot(u[2 * n + 1])).fold(0.0, f64::max);
    if umax > 0.1 * size {
        warnings.push(format!("The largest movement is {:.0} % of the part's size: far beyond small deflections, so this linear answer is not reliable. Check the supports, loads and units.", umax / size * 100.0));
    }
    Ok(Out::Static(Box::new(PlaneResults { unchecked: None, mesh: ms, draw, disp, fields, elem, reactions, applied: applied.sum, reacted: reacted.sum, scale: applied.scale, imbalance, stats, warnings, path, frames, large: false, accuracy, time: None, mixed })))
}

/// The 3-point rule on the triangle (exact to degree 2): the sampling points of 6-node triangles
/// for the recovery (their stresses there are the most accurate; Zienkiewicz and Zhu 1992).
const G3T: [(f64, f64); 3] = [(1.0 / 6.0, 1.0 / 6.0), (2.0 / 3.0, 1.0 / 6.0), (1.0 / 6.0, 2.0 / 3.0)];

/// The stress (x, y, xy, and the hoop or across-the-plane one) of element `k` at a point.
fn stress_at(m: &Model, ms: &Mesh, k: usize, d: &[[f64; 4]; 4], mt: &crate::model::Material, u: &[f64], dt: Option<&[f64]>, xi: f64, eta: f64, pe: Option<&[f64]>) -> ([f64; 2], [f64; 6], f64, Vec<f64>) {
    let axi = m.analysis == Analysis::Axi;
    let tri = &ms.tris[k];
    let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
    let (b, n, det) = bmat(&xy, ms.order, xi, eta, axi);
    let mut eps = [0.0; 4];
    for (i, c) in b.iter().enumerate() {
        let ui = u[2 * tri[i / 2] as usize + i % 2];
        for r in 0..4 {
            eps[r] += c[r] * ui;
        }
    }
    let p = [n.iter().zip(&xy).map(|(ni, q)| ni * q[0]).sum(), n.iter().zip(&xy).map(|(ni, q)| ni * q[1]).sum()];
    if let Some(pe) = pe {
        // 0.11.11, mixed: 2G e′ − p m (the hoop stress in the fourth place of a turned solid).
        let s6 = super::mixed::stress(mt.e / (2.0 * (1.0 + mt.nu)), super::mixed::from_plane(eps), pe[k]);
        return (p, [s6[0], s6[1], s6[3], if axi { s6[2] } else { 0.0 }, 0.0, 0.0], det, n);
    }
    if let Some(dt) = dt {
        let t: f64 = n.iter().zip(tri).map(|(ni, &i)| ni * dt[i as usize]).sum();
        let e = mt.alpha * t * if m.analysis == Analysis::Strain { 1.0 + mt.nu } else { 1.0 };
        for (r, e0) in [e, e, 0.0, if axi { e } else { 0.0 }].iter().enumerate() {
            eps[r] -= e0;
        }
    }
    let s4 = dot4(d, eps);
    (p, [s4[0], s4[1], s4[2], s4[3], 0.0, 0.0], det, n)
}

/// 0.11.9: the recovery-based error estimate of an elastic result (`accuracy`): σ* by patch
/// recovery within each material, then each element's ‖e‖² = ∫ (σ* − σh)ᵀ D⁻¹ (σ* − σh) dV and
/// ‖u‖² = ∫ σhᵀ D⁻¹ σh dV by the 6-point rule (exact for the 6-node triangle's degree-4 integrand).
/// Returns the card and each element's error (%); the card's `error` and `energy` give ‖e‖ₑ² back.
fn estimate(m: &Model, ms: &Mesh, split: &super::accuracy::Split, u: &[f64], dt: Option<&[f64]>, area_w: &dyn Fn([f64; 2]) -> f64, imbalance: f64, pe: Option<&[f64]>) -> (super::accuracy::Accuracy, Vec<f64>) {
    use super::accuracy as acc;
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    // In plane stress and strain the in-plane stresses carry all the energy (σz does no work in
    // plane strain, εz = 0); a turned solid adds its hoop stress.
    let comps = if m.analysis == Analysis::Axi { 4 } else { 3 };
    let ne = ms.tris.len();
    let dm: Vec<[[f64; 4]; 4]> = (0..ne).map(|k| dmat_of(m.analysis, mats[&ms.mat[k]])).collect();
    let sample_pts: &[(f64, f64)] = if ms.order == 2 { &G3T } else { &[(1.0 / 3.0, 1.0 / 3.0)] };
    let samples: acc::Samples = (0..ne)
        .map(|k| sample_pts.iter().map(|&(xi, eta)| { let (p, s, _, _) = stress_at(m, ms, k, &dm[k], mats[&ms.mat[k]], u, dt, xi, eta, pe); ([p[0], p[1], 0.0], s) }).collect())
        .collect();
    let nodes3: Vec<[f64; 3]> = ms.nodes.iter().map(|p| [p[0], p[1], 0.0]).collect();
    let rm = acc::Mesh { dim: 2, nodes: &nodes3, els: &ms.tris, corners: 3, degree: ms.order as usize, mat: &ms.mat, comps: 4 };
    let star = acc::recover(&rm, split, &samples);
    let mut err2 = vec![0.0; ne];
    let mut u2 = vec![0.0; ne];
    let mut centres = Vec::with_capacity(ne);
    for k in 0..ne {
        let mut d6 = [[0.0; 6]; 6];
        for i in 0..4 {
            for j in 0..4 {
                d6[i][j] = dm[k][i][j];
            }
        }
        let c = acc::inverse(&d6, comps);
        let tri = &ms.tris[k];
        for &(xi, eta, w) in gauss(2) {
            let (p, sh, det, n) = stress_at(m, ms, k, &dm[k], mats[&ms.mat[k]], u, dt, xi, eta, pe);
            let mut ds = [0.0; 6];
            for (q, nq) in n.iter().enumerate() {
                let s = &star[split.id(tri[q], ms.mat[k])];
                for r in 0..4 {
                    ds[r] += nq * s[r];
                }
            }
            for r in 0..4 {
                ds[r] -= sh[r];
            }
            let f = w * det.abs() * area_w(p);
            err2[k] += f * acc::energy(&c, &ds, comps);
            u2[k] += f * acc::energy(&c, &sh, comps);
        }
        let xy: Vec<[f64; 2]> = tri.iter().take(3).map(|&i| ms.nodes[i as usize]).collect();
        centres.push([(xy[0][0] + xy[1][0] + xy[2][0]) / 3.0, (xy[0][1] + xy[1][1] + xy[2][1]) / 3.0, 0.0]);
    }
    acc::card(&err2, &u2, &centres, imbalance)
}

/// 0.11.9, for the benchmarks: the true error of a solved part in the energy norm squared,
/// ∫ (σ − σh)ᵀ D⁻¹ (σ − σh) dV against an exact stress field (x, y, xy, hoop or across), by the
/// 6-point rule. Mechanical loads only (no free thermal strain).
pub(crate) fn error_against(m: &Model, r: &PlaneResults, exact: &dyn Fn([f64; 2]) -> [f64; 4]) -> f64 {
    let ms = &r.mesh;
    let axi = m.analysis == Analysis::Axi;
    let t = if m.analysis == Analysis::Strain { 1.0 } else { m.thickness };
    let comps = if axi { 4 } else { 3 };
    let u: Vec<f64> = r.disp.iter().flat_map(|d| [d[0], d[1]]).collect();
    let pe = r.elem.iter().find(|f| f.key == "p");
    let mut total = 0.0;
    for k in 0..ms.tris.len() {
        let mt = m.materials.iter().find(|x| x.id == ms.mat[k]).expect("material");
        let d = dmat_of(m.analysis, mt);
        let mut d6 = [[0.0; 6]; 6];
        for i in 0..4 {
            for j in 0..4 {
                d6[i][j] = d[i][j];
            }
        }
        let c = super::accuracy::inverse(&d6, comps);
        for &(xi, eta, w) in gauss(2) {
            let (p, sh, det, _) = stress_at(m, ms, k, &d, mt, &u, None, xi, eta, pe.map(|f| &f.v[..]));
            let ex = exact(p);
            let ds = [ex[0] - sh[0], ex[1] - sh[1], ex[2] - sh[2], ex[3] - sh[3], 0.0, 0.0];
            total += w * det.abs() * if axi { std::f64::consts::TAU * p[0] } else { t } * super::accuracy::energy(&c, &ds, comps);
        }
    }
    total
}

/// What the elastic-plastic solve hands back to `run`.
struct PlasticOut {
    u: Vec<f64>,
    /// K u minus the true internal forces: Σ ∫ Bᵀ (D ε − σ) dV.
    corr: Vec<f64>,
    /// Each element's mean stress (xx, yy, zz, xy) and equivalent plastic strain.
    elem: Vec<([f64; 4], f64)>,
    path: PartPath,
    snaps: Vec<crate::engine::frames::Snap>,
}

/// Initial-stress iterations (0.5.0): the elastic stiffness factorised once; every iteration
/// takes the out-of-balance force from the stresses the J2 return gives at each point, and
/// solves for a correction. The load goes on in increments; one that will not converge is
/// halved, and when no smaller one helps the part has reached its collapse load.
fn plastic_solve(m: &Model, ms: &Mesh, sys: &System, held: &[bool], inc: usize, area_w: &dyn Fn([f64; 2]) -> f64, dt: Option<&[f64]>, warnings: &mut Vec<String>) -> Result<PlasticOut, String> {
    use crate::solids::j2::{State, J2};
    let axi = m.analysis == Analysis::Axi;
    let stress_plane = m.analysis == Analysis::Stress;
    let ord = ms.order;
    let mats: std::collections::HashMap<u32, &crate::model::Material> = m.materials.iter().map(|x| (x.id, x)).collect();
    if !ms.mat.iter().any(|id| mats.get(id).is_some_and(|mt| J2::of(mt).fy > 0.0)) {
        warnings.push("No material has a yield strength, so nothing yields: the answer is elastic.".into());
    }
    warnings.extend(crate::solids::j2::notes(m.materials.iter().filter(|x| ms.mat.contains(&x.id)), false));
    // Every integration point: element, B, weight, the material, the free thermal strain.
    struct Pt {
        el: usize,
        b: Vec<[f64; 4]>,
        /// B-bar: the volumetric part of the strain replaced by the element's mean (so flow
        /// that keeps volume does not lock the element); row 4 is εzz (plane strain) or εθ.
        bb: Vec<[f64; 4]>,
        w: f64,
        mat: J2,
        d: [[f64; 4]; 4],
        e0: [f64; 4],
        dofs: Vec<usize>,
    }
    let mut pts = vec![];
    for (k, tri) in ms.tris.iter().enumerate() {
        let mt = mats.get(&ms.mat[k]).ok_or("A shape's material is missing.")?;
        let xy: Vec<[f64; 2]> = tri.iter().map(|&i| ms.nodes[i as usize]).collect();
        let dofs: Vec<usize> = tri.iter().flat_map(|&i| [2 * i as usize, 2 * i as usize + 1]).collect();
        for &(xi, eta, w) in gauss(ord) {
            let (b, n, det) = bmat(&xy, ord, xi, eta, axi);
            let pt = [n.iter().zip(&xy).map(|(ni, p)| ni * p[0]).sum::<f64>(), 0.0];
            let dtp = dt.map_or(0.0, |v| n.iter().zip(tri.iter()).map(|(ni, &i)| ni * v[i as usize]).sum());
            let e = mt.alpha * dtp * if m.analysis == Analysis::Strain { 1.0 + mt.nu } else { 1.0 };
            pts.push(Pt { el: k, bb: b.clone(), b, w: w * det * area_w(pt), mat: J2::of(mt), d: dmat(m.analysis, mt.e, mt.nu), e0: [e, e, 0.0, if axi { e } else { 0.0 }], dofs: dofs.clone() });
        }
        // B-bar for plane strain and turned solids (not plane stress, which cannot lock).
        if !stress_plane {
            let mine: Vec<usize> = (pts.len() - gauss(ord).len()..pts.len()).collect();
            let nd = dofs.len();
            let vol = |p: &Pt, i: usize| p.b[i][0] + p.b[i][1] + p.b[i][3];
            let wsum: f64 = mine.iter().map(|&g| pts[g].w).sum();
            let mean: Vec<f64> = (0..nd).map(|i| mine.iter().map(|&g| pts[g].w * vol(&pts[g], i)).sum::<f64>() / wsum).collect();
            for &g in &mine {
                for i in 0..nd {
                    let dv = (mean[i] - vol(&pts[g], i)) / 3.0;
                    let row = pts[g].b[i];
                    pts[g].bb[i] = [row[0] + dv, row[1] + dv, row[2], row[3] + dv];
                }
            }
        }
    }
    let n = sys.n;
    let fac = sys.factor(held, &[])?;
    let fnorm = sys.f.iter().zip(held).filter(|(_, h)| !**h).map(|(v, _)| v * v).sum::<f64>().sqrt();
    if fnorm == 0.0 {
        return Err("There are no loads on the part, so nothing yields. Add loads on the Loads tab.".into());
    }
    // The stresses, the internal-force correction (K u minus the true internal forces) and the
    // tangent's change (Σ ∫ Bᵀ (D_ep − D) B) at movements u, from the committed histories. Each
    // point's tangent D_ep is the return mapping's own slope, by small strain steps (so it is
    // the consistent tangent, for plane stress too), only where the point yields.
    let ret = |p: &Pt, em: [f64; 4], st: &State| -> ([f64; 4], State) {
        if stress_plane {
            let (s2, st3, _) = p.mat.plane_stress([em[0], em[1], em[2] / 2.0], st);
            (s2, st3)
        } else {
            p.mat.stress([em[0], em[1], em[3], em[2] / 2.0], st)
        }
    };
    let as_b = |s: [f64; 4]| [s[0], s[1], s[3], if stress_plane { 0.0 } else { s[2] }];
    let eval = |u: &[f64], hist: &[State], tangent: bool, lam: f64| -> (Vec<f64>, Vec<State>, Vec<[f64; 4]>, Vec<(usize, usize, f64)>) {
        let mut corr = vec![0.0; n];
        let mut out = Vec::with_capacity(pts.len());
        let mut sig = Vec::with_capacity(pts.len());
        let mut dk = vec![];
        for (p, st) in pts.iter().zip(hist) {
            // The strain the elastic stiffness sees (B) and the one the material sees (B-bar).
            let (mut e, mut eb) = ([0.0; 4], [0.0; 4]);
            for (i, (c, cb)) in p.b.iter().zip(&p.bb).enumerate() {
                let ui = u[p.dofs[i]];
                for r in 0..4 {
                    e[r] += c[r] * ui;
                    eb[r] += cb[r] * ui;
                }
            }
            // The free thermal strain, grown with the load as its forces are (0.10.22, the audit:
            // it was all there from the first increment, so the solver balanced a load that was
            // not there and yielded where nothing should). The elastic part (B, the 2D D) takes it
            // in the reduced form, (1 + ν)αΔT in plane strain; the material, a 3D point held in
            // length, takes αΔT along x, y and z (it took (1 + ν)αΔT, 30 % too much stress).
            let e0 = p.e0.map(|v| v * lam);
            let es = [e[0] - e0[0], e[1] - e0[1], e[2] - e0[2], e[3] - e0[3]];
            let em = if axi || stress_plane {
                [eb[0] - e0[0], eb[1] - e0[1], eb[2] - e0[2], eb[3] - e0[3]]
            } else {
                let a = e0[0] / (1.0 + p.mat.nu);
                [eb[0] - a, eb[1] - a, eb[2], eb[3] - a]
            };
            let (s, st2) = ret(p, em, st);
            let de = dot4(&p.d, es);
            let sv = as_b(s);
            for (i, (c, cb)) in p.b.iter().zip(&p.bb).enumerate() {
                corr[p.dofs[i]] += p.w * (0..4).map(|r| c[r] * de[r] - cb[r] * sv[r]).sum::<f64>();
            }
            // Plane strain and turned solids see B-bar, so every point's tangent changes; plane
            // stress only where it yields.
            if tangent && !stress_plane && st2.alpha <= st.alpha {
                let d3 = dmat(Analysis::Axi, p.mat.e, p.mat.nu);
                let dbb: Vec<[f64; 4]> = p.bb.iter().map(|c| dot4(&d3, *c)).collect();
                let db: Vec<[f64; 4]> = p.b.iter().map(|c| dot4(&p.d, *c)).collect();
                for i in 0..p.b.len() {
                    for j in 0..p.b.len() {
                        let v = p.w * (0..4).map(|r| p.bb[i][r] * dbb[j][r] - p.b[i][r] * db[j][r]).sum::<f64>();
                        if v != 0.0 {
                            dk.push((p.dofs[i], p.dofs[j], v));
                        }
                    }
                }
            }
            if tangent && st2.alpha > st.alpha {
                let mut dep = [[0.0; 4]; 4];
                let size = em.iter().fold(0.0f64, |x, y| x.max(y.abs())).max(p.mat.fy / p.mat.e);
                let used = if stress_plane { 3 } else { 4 };
                for c in 0..used {
                    let h = 1e-7 * size;
                    let mut ep = em;
                    ep[c] += h;
                    let mut emn = em;
                    emn[c] -= h;
                    let (sp, _) = ret(p, ep, st);
                    let (sn, _) = ret(p, emn, st);
                    let (bp, bn) = (as_b(sp), as_b(sn));
                    for r in 0..4 {
                        dep[r][c] = (bp[r] - bn[r]) / (2.0 * h);
                    }
                }
                // The tangent's change: B̄ᵀ D_ep B̄ − Bᵀ D B (D_ep made symmetric, as the exact one is).
                let mut dsym = [[0.0; 4]; 4];
                for r in 0..4 {
                    for c in 0..4 {
                        dsym[r][c] = 0.5 * (dep[r][c] + dep[c][r]);
                    }
                }
                let dbb: Vec<[f64; 4]> = p.bb.iter().map(|c| dot4(&dsym, *c)).collect();
                let db: Vec<[f64; 4]> = p.b.iter().map(|c| dot4(&p.d, *c)).collect();
                for i in 0..p.b.len() {
                    for j in 0..p.b.len() {
                        let v = p.w * (0..4).map(|r| p.bb[i][r] * dbb[j][r] - p.b[i][r] * db[j][r]).sum::<f64>();
                        if v != 0.0 {
                            dk.push((p.dofs[i], p.dofs[j], v));
                        }
                    }
                }
            }
            out.push(st2);
            sig.push(s);
        }
        (corr, out, sig, dk)
    };
    let mut hist = vec![State::default(); pts.len()];
    let mut u = vec![0.0; n];
    let mut lam = 0.0;
    let first = 1.0 / inc as f64;
    let mut step = first;
    let mut path = PartPath { load: vec![0.0], umax: vec![0.0], peeq: vec![0.0], ..Default::default() };
    let mut snaps = vec![];
    let mut sig_last = vec![[0.0; 4]; pts.len()];
    while lam < 1.0 - 1e-12 {
        if let Some(w) = crate::progress::halted(lam) {
            warnings.push(w);
            break;
        }
        let target = (lam + step).min(1.0);
        crate::progress::increment(target);
        let mut ut = u.clone();
        let mut done = None;
        for it in 1..=25 {
            let (corr, h2, sig, dk) = eval(&ut, &hist, true, target);
            let ku = sys.mul(&ut);
            let r: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { target * sys.f[i] - (ku[i] - corr[i]) }).collect();
            let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !rn.is_finite() {
                break;
            }
            crate::progress::iteration(it, rn / fnorm.max(f64::MIN_POSITIVE));
            if rn <= 1e-8 * fnorm {
                done = Some((h2, sig, it));
                break;
            }
            // Newton: the tangent K + ΔK (elastic where nothing yields: the factors kept).
            let du = if dk.is_empty() {
                fac.solve(&r)
            } else {
                let mut kt = System::new(n);
                kt.k = sys.k.clone();
                kt.k.extend(dk);
                match kt.solve_many(held, &[&r]) {
                    Ok((x, _)) => x.into_iter().next().unwrap_or_default(),
                    Err(_) => break,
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
                path.umax.push((0..n / 2).map(|i| u[2 * i].hypot(u[2 * i + 1])).fold(0.0, f64::max));
                path.peeq.push(peeq);
                // A frame for animation (0.6.4): von Mises from the element means, at the nodes.
                let (mut es, mut ec) = (vec![[0.0; 4]; ms.tris.len()], vec![0.0; ms.tris.len()]);
                for (p, s) in pts.iter().zip(&sig_last) {
                    for r in 0..4 {
                        es[p.el][r] += s[r];
                    }
                    ec[p.el] += 1.0;
                }
                let (mut nv, mut nc) = (vec![0.0; n / 2], vec![0.0; n / 2]);
                for ((tri, s), c) in ms.tris.iter().zip(&es).zip(&ec) {
                    let v = crate::engine::frames::vm(&[s[0] / c, s[1] / c, s[2] / c, s[3] / c, 0.0, 0.0]);
                    for &q in tri.iter() {
                        nv[q as usize] += v;
                        nc[q as usize] += 1.0;
                    }
                }
                snaps.push(crate::engine::frames::Snap { at: lam, u: u.iter().map(|&x| x as f32).collect(), v: nv.iter().zip(&nc).map(|(v, c)| (v / f64::max(*c, 1.0)) as f32).collect() });
                if it < 6 {
                    step = (step * 1.5).min(first);
                }
            }
            None => {
                step /= 2.0;
                crate::progress::cut((lam + step).min(1.0), "it did not converge in 25 iterations; the increment is halved");
                if step < first * 1e-3 {
                    warnings.push(format!("The part cannot carry the whole load: it collapses (yields right through) at about {:.1} % of it. The results shown are at the last load it carried.", lam * 100.0));
                    break;
                }
            }
        }
    }
    path.reached = lam >= 1.0 - 1e-12;
    let (corr, _, _, _) = eval(&u, &hist, false, lam.min(1.0));
    // Each element's mean stress and plastic strain.
    let ne = ms.tris.len();
    let mut elem = vec![([0.0; 4], 0.0); ne];
    let mut cnt = vec![0.0; ne];
    for ((p, s), st) in pts.iter().zip(&sig_last).zip(&hist) {
        let e = &mut elem[p.el];
        for r in 0..4 {
            e.0[r] += s[r];
        }
        e.1 += st.alpha;
        cnt[p.el] += 1.0;
    }
    for (e, c) in elem.iter_mut().zip(&cnt) {
        for r in 0..4 {
            e.0[r] /= c;
        }
        e.1 /= c;
    }
    Ok(PlasticOut { u, corr, elem, path, snaps })
}

/// Temperatures for thermal stress: the nodal temperatures when the model has fixed temperatures
/// or convection (solved as heat conduction on the same mesh), and the change from the
/// stress-free temperature at every node (with any uniform change added). None when nothing warms.
fn temperatures(m: &Model, ms: &Mesh, given: Option<&[f64]>) -> Result<(Option<Vec<f64>>, Option<Vec<f64>>), String> {
    let uniform: f64 = m.loads.iter().filter_map(|l| if let (LoadKind::Warming { dt }, Target::Body) = (&l.kind, &l.at) { Some(*dt) } else { None }).sum();
    let heat = m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. })) || m.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { h, .. } if h > 0.0));
    let temps = if let Some(t) = given {
        Some(t.to_vec())
    } else if heat {
        let mut hm = m.clone();
        // Heat conduction on the same mesh (weighted round the axis for a turned solid).
        hm.analysis = if m.analysis == Analysis::Axi { Analysis::Axi } else { Analysis::Heat };
        hm.supports.retain(|s| matches!(s.kind, SupportKind::Temperature { .. }));
        hm.loads.retain(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }));
        let r = crate::heat::solve_mesh(&hm, ms.clone()).map_err(|e| format!("The temperatures for thermal stress could not be found: {e}"))?;
        Some(r.fields.into_iter().find(|f| f.key == "t").map(|f| f.v).unwrap_or_default())
    } else {
        None
    };
    let dt = match (&temps, uniform != 0.0) {
        (Some(t), _) => Some(t.iter().map(|x| x - m.t_ref + uniform).collect()),
        (None, true) => Some(vec![uniform; ms.nodes.len()]),
        (None, false) => None,
    };
    Ok((temps, dt))
}

/// A nodal field with where it is smallest and largest.
pub(crate) fn field(key: &'static str, v: Vec<f64>, nodes: &[[f64; 2]]) -> Field {
    let (mut imin, mut imax) = (0, 0);
    for i in 0..v.len() {
        if v[i] < v[imin] {
            imin = i;
        }
        if v[i] > v[imax] {
            imax = i;
        }
    }
    Field { key, min: v[imin], max: v[imax], at_min: nodes[imin], at_max: nodes[imax], v }
}

/// Triangles for drawing: 6-node triangles split into four, so contours follow the curved field.
pub(crate) fn draw_tris(ms: &Mesh) -> Vec<[u32; 3]> {
    ms.tris.iter().flat_map(|t| if t.len() == 6 { vec![[t[0], t[3], t[5]], [t[3], t[1], t[4]], [t[5], t[4], t[2]], [t[3], t[4], t[5]]] } else { vec![[t[0], t[1], t[2]]] }).collect()
}

/// σx, σy, τxy, σz → σx, σy, τxy, σz, von Mises, σ1, σ2 and the safety factor against yield
/// (0 where the yield strength is not known or nothing is stressed; at most 10⁶).
fn stress_set(s: [f64; 4], fy: f64) -> [f64; 8] {
    let (sx, sy, txy, sz) = (s[0], s[1], s[2], s[3]);
    let (c, r) = ((sx + sy) / 2.0, (((sx - sy) / 2.0).powi(2) + txy * txy).sqrt());
    let vm = von_mises(sx, sy, txy, sz);
    [sx, sy, txy, sz, vm, c + r, c - r, if fy.is_finite() && fy > 0.0 && vm > 0.0 { (fy / vm).min(1e6) } else { 0.0 }]
}

pub fn von_mises(sx: f64, sy: f64, txy: f64, sz: f64) -> f64 {
    (0.5 * ((sx - sy).powi(2) + (sy - sz).powi(2) + (sz - sx).powi(2)) + 3.0 * txy * txy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Item, Op};
    use crate::model::{Geom, Load, Shape, Support};

    #[test]
    fn a_refined_part_keeps_its_supports_loads_and_balance() {
        // 0.11.9: refinement to a target error remeshes from a size field: the loads and supports
        // still find their edges, the balance holds, and each pass is recorded.
        let mut d = patch(Analysis::Stress, 1, 0.05);
        let s = d.m.shapes[0].id;
        d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::Circle { c: [0.1, 0.05], r: 0.02 }, hole: true, ..Shape::default() }) }).unwrap();
        let _ = s;
        d.m.mesh.adapt = Some(crate::model::Adapt { target: 0.03, passes: 4 });
        let r = solve(&d.m).unwrap();
        let a = r.accuracy.as_ref().unwrap();
        assert!(a.passes.len() >= 2 && a.passes.len() <= 4, "{:?}", a.passes);
        assert!(a.passes.windows(2).all(|w| w[1].elements > w[0].elements), "{:?}", a.passes);
        assert!(r.imbalance < 1e-9, "{}", r.imbalance);
        assert_eq!(a.target, Some(0.03));
        assert_eq!(a.reached, Some(a.eta <= 0.03));
        assert!(r.elem.iter().any(|f| f.key == "err") && r.fields.iter().any(|f| f.key == "err"));
    }

    fn patch(analysis: Analysis, order: u8, size: f64) -> Doc {
        let mut d = Doc::new(Model::new(analysis));
        d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 0.2, 0.1), ..Shape::default() }) }).unwrap();
        let s = d.m.shapes[0].id;
        // Left edge (3) and bottom edge (0) on rollers; 50 MPa pulling the right edge (1).
        for (e, k) in [(3, SupportKind::Roller), (0, SupportKind::Roller)] {
            d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: e }, kind: k }) }).unwrap();
        }
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Pressure { p: -50e6 } }) }).unwrap();
        d.m.mesh.order = order;
        d.m.mesh.size = size;
        d
    }

    #[test]
    fn the_elastic_plastic_solver_takes_warming_as_the_linear_one_does() {
        // 0.10.22 (the audit): a plate on rollers left, bottom and right, warmed 50 K, in plane
        // strain, yield strength out of reach: σx = σz = −EαΔT/(1 − ν), as the linear solve gives.
        // The elastic-plastic solver gave (1 + ν) times that.
        let mut d = patch(Analysis::Strain, 2, 0.025);
        let s = d.m.shapes[0].id;
        d.m.loads.clear();
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: SupportKind::Roller }) }).unwrap();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: 50.0 } }) }).unwrap();
        // A small pull too, so the solver has a load on free unknowns to grow.
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 2 }, kind: LoadKind::Pressure { p: -1e3 } }) }).unwrap();
        d.m.materials[0].fy = 1e12;
        let lin = solve(&d.m).unwrap();
        let pl = solve_plastic(&d.m, 4).unwrap();
        let (a, b) = (lin.field("sx").min, pl.field("sx").min);
        assert!((a - b).abs() < 1e-6 * a.abs(), "linear {a}, elastic-plastic {b}");
        let mt = &d.m.materials[0];
        assert!((a + mt.e * mt.alpha * 50.0 / (1.0 - mt.nu)).abs() < 0.01 * a.abs(), "{a}");
        // A plate free to grow (rollers left and bottom only), warmed 120 K with a real yield
        // strength: it grows without stress. The solver said it collapsed at 0 % of the load.
        let mut d = patch(Analysis::Stress, 2, 0.025);
        d.m.loads.clear();
        let s = d.m.shapes[0].id;
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: 120.0 } }) }).unwrap();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 2 }, kind: LoadKind::Pressure { p: -1e3 } }) }).unwrap();
        d.m.materials[0].fy = 250e6;
        let pl = solve_plastic(&d.m, 4).unwrap();
        assert!(pl.path.as_ref().is_none_or(|p| p.reached), "it carries the whole load");
        assert!(pl.field("vm").max < 2e4, "free to grow, it has no stress: {}", pl.field("vm").max);
    }

    #[test]
    fn patch_tests_reproduce_constant_stress_exactly() {
        // Benchmark 8 (also in bench.rs): σx = 50 MPa everywhere, σy = τ = 0, for any mesh.
        for (a, order) in [(Analysis::Stress, 1), (Analysis::Stress, 2), (Analysis::Strain, 1), (Analysis::Strain, 2)] {
            let d = patch(a, order, 0.023);
            let r = solve(&d.m).unwrap();
            let sx = r.field("sx");
            assert!((sx.max - 50e6).abs() < 1e-6 * 50e6 && (sx.min - 50e6).abs() < 1e-6 * 50e6, "{a:?} T{}: {} .. {}", if order == 1 { 3 } else { 6 }, sx.min, sx.max);
            assert!(r.field("sy").max.abs() < 1e-6 * 50e6 && r.field("txy").max.abs() < 1e-6 * 50e6);
            // ux at the right end: σ L / E' (plane strain: E' = E/(1−ν²)).
            let e = if a == Analysis::Strain { 210e9 / (1.0 - 0.09) } else { 210e9 };
            assert!((r.field("ux").max - 50e6 * 0.2 / e).abs() < 1e-6 * 50e6 * 0.2 / e);
            assert!(r.imbalance() < 1e-9, "{}", r.imbalance());
        }
    }

    #[test]
    fn an_edge_force_is_the_force_whatever_the_thickness() {
        // 0.1.3 bug found in the app: a total edge force was multiplied by the thickness, so the
        // L-bracket carried 15 N instead of 1.5 kN. Pressure acts per area: times the thickness.
        let mut d = patch(Analysis::Stress, 2, 0.03);
        d.m.thickness = 0.01;
        let s = d.m.shapes[0].id;
        d.m.loads.clear();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Traction { fx: 1.5e3, fy: 0.0, total: true, fz: 0.0 } }) }).unwrap();
        let r = solve(&d.m).unwrap();
        assert!((r.applied[0] - 1.5e3).abs() < 1e-9 * 1.5e3, "{}", r.applied[0]);
        // Per length: 2 kN/m on a 0.1 m edge is 200 N.
        if let LoadKind::Traction { fx, total, .. } = &mut d.m.loads[0].kind { *fx = 2e3; *total = false; }
        assert!((solve(&d.m).unwrap().applied[0] - 200.0).abs() < 1e-9);
        // Pressure: 1 MPa on 0.1 m × 0.01 m is 1 kN.
        d.m.loads[0].kind = LoadKind::Pressure { p: -1e6 };
        let r = solve(&d.m).unwrap();
        assert!((r.applied[0] - 1e3).abs() < 1e-9 * 1e3, "{}", r.applied[0]);
        // And the stress follows: σx = F / (h t) = 1 MPa.
        assert!((r.field("sx").max - 1e6).abs() < 1e-6 * 1e6);
    }

    #[test]
    fn a_pin_bears_on_the_near_half_of_its_hole_with_the_whole_force() {
        // A plate with a round hole, fixed along its bottom; a pin pulls 10 kN upwards. The pin
        // presses on the upper half of the hole only, and the part carries exactly 10 kN.
        let mut d = Doc::new(Model::new(Analysis::Stress));
        d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 0.1, 0.1), ..Shape::default() }) }).unwrap();
        let hole = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, hole: true, geom: Geom::Circle { c: [0.05, 0.06], r: 0.015 }, ..Shape::default() }) }).unwrap()[0];
        let s = d.m.shapes[0].id;
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 0 }, kind: SupportKind::Fixed }) }).unwrap();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: hole, edge: 0 }, kind: LoadKind::Bearing { fx: 0.0, fy: 1e4 } }) }).unwrap();
        d.m.mesh.size = 0.005;
        let r = solve(&d.m).unwrap();
        assert!((r.applied[1] - 1e4).abs() < 1e-9 * 1e4 && r.applied[0].abs() < 1e-6 * 1e4, "{:?}", r.applied);
        assert!(r.imbalance < 1e-9);
        // Below the hole's centre nothing pushes: the lower half's nodes carry no load. Check
        // through the displacement: the plate above the hole moves up, toward the pull.
        let top = r.mesh.nodes.iter().enumerate().filter(|(_, p)| (p[1] - 0.1).abs() < 1e-12).map(|(i, _)| r.disp[i][1]).fold(f64::MIN, f64::max);
        assert!(top > 0.0);
        // A pin pushing the other way on the same hole loads the lower half instead: same size.
        d.m.loads[0].kind = LoadKind::Bearing { fx: 0.0, fy: -1e4 };
        let r2 = solve(&d.m).unwrap();
        assert!((r2.applied[1] + 1e4).abs() < 1e-9 * 1e4);
    }

    #[test]
    fn a_roller_on_a_sloping_edge_holds_only_across_it() {
        // A square turned 30°: rollers on two edges, the opposite edge pulled. Constant stress
        // along the pull, none across: the penalty spring must not take load along the edge.
        let th = 30f64.to_radians();
        let rot = |x: f64, y: f64| [x * th.cos() - y * th.sin(), x * th.sin() + y * th.cos()];
        let mut d = Doc::new(Model::new(Analysis::Stress));
        d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::Poly { pts: vec![rot(0.0, 0.0), rot(0.1, 0.0), rot(0.1, 0.1), rot(0.0, 0.1)], bulge: vec![0.0; 4] }, ..Shape::default() }) }).unwrap();
        let s = d.m.shapes[0].id;
        for e in [3, 0] {
            d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: e }, kind: SupportKind::Roller }) }).unwrap();
        }
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Pressure { p: -10e6 } }) }).unwrap();
        d.m.mesh.size = 0.02;
        let r = solve(&d.m).unwrap();
        let s1 = r.field("s1");
        assert!((s1.max - 10e6).abs() < 1e-4 * 10e6 && (s1.min - 10e6).abs() < 1e-4 * 10e6, "{} {}", s1.min, s1.max);
        assert!(r.imbalance() < 1e-6, "{}", r.imbalance());
    }
}

#[cfg(test)]
mod plastic_tests {
    use crate::doc::{Doc, Item, Op};
    use crate::model::{Analysis, Geom, Load, LoadKind, Model, Shape, Support, SupportKind, Target};

    /// A quarter of a thick cylinder, a = 0.1, b = 0.2 m, in plane strain, under internal
    /// pressure p, perfectly plastic at σy = 250 MPa.
    pub(crate) fn cylinder(p: f64, size: f64) -> Doc {
        let (a, b) = (0.1, 0.2);
        let mut d = Doc::new(Model::new(Analysis::Strain));
        d.m.materials[0].fy = 250e6;
        d.m.materials[0].rho = 0.0;
        d.m.mesh.size = size;
        let q = 0.414_213_562_373_095;
        let geom = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
        let id = d.apply(Op::Add { item: Item::Shape(Shape { geom, material: d.m.materials[0].id, ..Shape::default() }) }).unwrap()[0];
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 0 }, kind: SupportKind::Roller }) }).unwrap();
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 2 }, kind: SupportKind::Roller }) }).unwrap();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: id, edge: 3 }, kind: LoadKind::Pressure { p } }) }).unwrap();
        d
    }

    #[test]
    fn the_thick_cylinder_collapses_at_its_limit_pressure() {
        let k = 250e6 / 3f64.sqrt();
        let pc = 2.0 * k * 2f64.ln();
        let d = cylinder(1.1 * pc, 0.02);
        let r = super::solve_plastic(&d.m, 12).unwrap();
        let path = r.path.unwrap();
        let top = path.load.last().unwrap() * 1.1;
        assert!(!path.reached);
        assert!((top - 1.0).abs() < 0.01, "{top}");
        // It says it collapsed, and its results balance at the last load it carried.
        assert!(r.warnings.iter().any(|w| w.contains("collapses")));
        assert!(r.imbalance < 1e-6, "{}", r.imbalance);
    }
}
