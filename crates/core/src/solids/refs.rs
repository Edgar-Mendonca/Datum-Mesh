//! Reference points, springs, dashpots and point masses on meshed solids (0.11.1).
//!
//! A reference point has six unknowns after the mesh's (three movements, three small turns) and
//! is tied to its faces by a coupling, enforced exactly by elimination (`engine::mpc`):
//!
//! - **Rigid (kinematic)**: every node of the faces follows the point as a rigid body,
//!   u_i = u_R + θ_R × (X_i − X_R) (Bathe, *Finite Element Procedures*, §4.2.2; Hughes, *The
//!   Finite Element Method*, §1.13). The nodes are the slaves.
//! - **Distributing**: the point moves as the faces' weighted least-squares rigid fit, ū =
//!   (1/A)∫u dA, θ_c = J⁻¹ ∫ r × u dA with J = ∫(|r|² I − r rᵀ) dA about the faces' centre, and
//!   u_R = ū + θ_c × (X_R − c); the point is the slave. Its force F and moment M reach the nodes
//!   as the work-conjugate f_i = a_i F/A + (J⁻¹ M_c) × b_i (a_i = ∫N_i dA, b_i = ∫N_i r dA,
//!   M_c = M + (X_R − c) × F), so they keep their resultant and moment exactly and the faces stay
//!   free to deform. The same spread carries a remote load (0.7.7). A line of nodes (J singular)
//!   carries no moment and is refused.
//!
//! Springs and dashpots (Hughes §7; Chopra, *Dynamics of Structures*, ch. 2): to the ground, k
//! and c in each of the six directions; between two points apart, along the fixed line between
//! them, K = k Bᵀ B with B = [−n, n]; between two points at one place, in each direction. A point
//! mass m with its centre at r from the point and rotary inertia I_c about its centre adds
//! M_R = [[m I, −m [r]×], [m [r]×, I_c + m(|r|² I − r rᵀ)]] (small movements).

use super::tet::{facet_points, TetMesh};
use crate::engine::mpc::Row;
use crate::model::{dist3, Coupling, LoadKind, Model, RefPoint, Target};

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// [r]×: the matrix of v ↦ r × v.
pub fn skew(r: [f64; 3]) -> [[f64; 3]; 3] {
    [[0.0, -r[2], r[1]], [r[2], 0.0, -r[0]], [-r[1], r[0], 0.0]]
}
fn inv3(a: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c = |i: usize, j: usize| a[(i + 1) % 3][(j + 1) % 3] * a[(i + 2) % 3][(j + 2) % 3] - a[(i + 1) % 3][(j + 2) % 3] * a[(i + 2) % 3][(j + 1) % 3];
    let det = a[0][0] * c(0, 0) + a[0][1] * c(0, 1) + a[0][2] * c(0, 2);
    let scale = a.iter().flatten().fold(0.0f64, |x, v| x.max(v.abs()));
    if !(det.abs() > 1e-12 * scale.powi(3)) {
        return None;
    }
    Some(std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det)))
}
fn mul3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// How a load or a movement is shared over a cloud of nodes: each node's weight a_i (m²) and
/// first moment b_i (m³) about the centre `c`, the whole weight `area` and J (m⁴).
#[derive(Clone, Debug)]
pub struct Spread {
    pub nodes: Vec<usize>,
    pub a: Vec<f64>,
    pub b: Vec<[f64; 3]>,
    pub area: f64,
    pub c: [f64; 3],
    pub j: [[f64; 3]; 3],
}

impl Spread {
    /// The spread of the faces' facets, from their integration points (consistent: a_i = ∫N_i dA).
    pub fn of_facets(ms: &TetMesh, facets: &[(u32, u8)]) -> Spread {
        let pts: Vec<_> = facets.iter().flat_map(|&(e, k)| facet_points(ms, e as usize, k as usize)).collect();
        let da = |nv: &[f64; 3]| (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt();
        let area: f64 = pts.iter().map(|p| da(&p.1)).sum();
        let mut c = [0.0; 3];
        for (x, nv, _) in &pts {
            for k in 0..3 {
                c[k] += x[k] * da(nv) / area.max(f64::MIN_POSITIVE);
            }
        }
        let mut idx: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let (mut nodes, mut a, mut b) = (vec![], vec![], vec![]);
        let mut j = [[0.0; 3]; 3];
        for (x, nv, ns) in &pts {
            let w = da(nv);
            let r = sub(*x, c);
            let rr = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
            for p in 0..3 {
                for q in 0..3 {
                    j[p][q] += w * (if p == q { rr } else { 0.0 } - r[p] * r[q]);
                }
            }
            for &(q, s) in ns {
                let i = *idx.entry(q).or_insert_with(|| {
                    nodes.push(q);
                    a.push(0.0);
                    b.push([0.0; 3]);
                    nodes.len() - 1
                });
                a[i] += s * w;
                for k in 0..3 {
                    b[i][k] += s * w * r[k];
                }
            }
        }
        Spread { nodes, a, b, area, c, j }
    }

    /// The spread of a cloud of points with weights w_i > 0 (b_i = w_i ρ_i): the
    /// nodal form of a distributing coupling: J = Σ w_i (|ρ_i|² I − ρ_i ρ_iᵀ).
    pub fn of_points(pts: &[([f64; 3], f64)]) -> Spread {
        let area: f64 = pts.iter().map(|p| p.1).sum();
        let mut c = [0.0; 3];
        for (x, w) in pts {
            for k in 0..3 {
                c[k] += x[k] * w / area;
            }
        }
        let mut j = [[0.0; 3]; 3];
        let mut b = vec![];
        for (x, w) in pts {
            let r = sub(*x, c);
            let rr = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
            for p in 0..3 {
                for q in 0..3 {
                    j[p][q] += w * (if p == q { rr } else { 0.0 } - r[p] * r[q]);
                }
            }
            b.push(r.map(|v| v * w));
        }
        Spread { nodes: (0..pts.len()).collect(), a: pts.iter().map(|p| p.1).collect(), b, area, c, j }
    }

    /// The nodes' forces for a force `f` and moment `m` at `at`: f_i = a_i F/A + (J⁻¹ M_c) × b_i.
    /// None when the nodes lie on a line (no moment can be carried).
    pub fn forces(&self, at: [f64; 3], f: [f64; 3], m: [f64; 3]) -> Option<Vec<[f64; 3]>> {
        let jinv = inv3(self.j)?;
        let mf = cross(sub(at, self.c), f);
        let mc = [m[0] + mf[0], m[1] + mf[1], m[2] + mf[2]];
        let al: [f64; 3] = std::array::from_fn(|i| (0..3).map(|k| jinv[i][k] * mc[k]).sum());
        Some(self.a.iter().zip(&self.b).map(|(a, b)| { let t = cross(al, *b); std::array::from_fn(|k| a * f[k] / self.area + t[k]) }).collect())
    }

    /// The six rows d_R − L u = 0 of a distributing coupling, the point's unknowns from `base`,
    /// node q's from 3q. None for a line of nodes.
    pub fn rows(&self, at: [f64; 3], base: usize) -> Option<Vec<Row>> {
        let jinv = inv3(self.j)?;
        let sr = skew(sub(at, self.c));
        let mut rows: Vec<Row> = (0..6).map(|k| Row { terms: vec![(base + k, 1.0)], b: 0.0, prefer: Some(base + k) }).collect();
        for (i, &q) in self.nodes.iter().enumerate() {
            // θ_c = Σ P_i u_i, P_i = J⁻¹ [b_i]×; u_R = Σ (a_i/A I − [r_R]× P_i) u_i.
            let p = mul3(jinv, skew(self.b[i]));
            let sp = mul3(sr, p);
            for l in 0..3 {
                for k in 0..3 {
                    let t = if k == l { self.a[i] / self.area } else { 0.0 } - sp[k][l];
                    if t != 0.0 {
                        rows[k].terms.push((3 * q + l, -t));
                    }
                    if p[k][l] != 0.0 {
                        rows[3 + k].terms.push((3 * q + l, -p[k][l]));
                    }
                }
            }
        }
        Some(rows)
    }
}

/// The three rows u_i − u_R − θ_R × (X_i − X_R) = 0 of node `q` at `x` rigidly tied to a point
/// at `at` whose unknowns start at `base`; the node is the slave.
pub fn rigid_rows(q: usize, x: [f64; 3], at: [f64; 3], base: usize) -> [Row; 3] {
    let r = sub(x, at);
    // (θ × r)_k = −([r]× θ)_k.
    let s = skew(r);
    std::array::from_fn(|k| {
        let mut terms = vec![(3 * q + k, 1.0), (base + k, -1.0)];
        for l in 0..3 {
            if s[k][l] != 0.0 {
                terms.push((base + 3 + l, s[k][l]));
            }
        }
        Row { terms, b: 0.0, prefer: Some(3 * q + k) }
    })
}

/// The 6 × 6 mass of a point mass `m` with its centre `r` from the point and rotary inertia
/// `ic` (about x, y, z of its centre).
pub fn mass6(m: f64, ic: [f64; 3], r: [f64; 3]) -> [[f64; 6]; 6] {
    let s = skew(r);
    let rr = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
    let mut out = [[0.0; 6]; 6];
    for i in 0..3 {
        out[i][i] = m;
        for j in 0..3 {
            out[i][3 + j] = -m * s[i][j];
            out[3 + i][j] = m * s[i][j];
            out[3 + i][3 + j] = m * (if i == j { rr } else { 0.0 } - r[i] * r[j]) + if i == j { ic[i] } else { 0.0 };
        }
    }
    out
}

/// What the reference points, springs and masses add to a meshed solid of `nn` nodes: the
/// coupling rows, the springs' stiffness (both halves), the dashpots and the masses (both halves),
/// and the points' loads (force and moment, and the masses' weight under gravity `g`).
pub struct Extra {
    pub rows: Vec<Row>,
    pub k: Vec<(usize, usize, f64)>,
    pub c: Vec<(usize, usize, f64)>,
    pub m: Vec<(usize, usize, f64)>,
    pub f: Vec<f64>,
    /// Each point's position, by its index.
    pub at: Vec<[f64; 3]>,
}

/// The unknowns of reference point `i` start here.
pub fn base(nn: usize, i: usize) -> usize {
    3 * nn + 6 * i
}

/// The index of reference point `id` in the model's list.
pub fn index(m: &Model, id: u32) -> Option<usize> {
    m.refs.iter().position(|r| r.id == id)
}

/// The facets a reference point is tied to.
pub fn facets_of(m: &Model, ms: &TetMesh, r: &RefPoint) -> Result<Vec<(u32, u8)>, String> {
    let faces = crate::sets::faces_of(m, ms, &r.on).ok_or_else(|| format!("Reference point {} is not tied to a face of the mesh.", r.name))?;
    let out: Vec<(u32, u8)> = faces.iter().flat_map(|&f| ms.faces[f].facets.iter().copied()).collect();
    if out.is_empty() {
        return Err(format!("Reference point {} is tied to a set with no faces in the mesh.", r.name));
    }
    Ok(out)
}

pub fn build(m: &Model, ms: &TetMesh, g: [f64; 3]) -> Result<Extra, String> {
    let nn = ms.nodes.len();
    let n = 3 * nn + 6 * m.refs.len();
    let mut ex = Extra { rows: vec![], k: vec![], c: vec![], m: vec![], f: vec![0.0; n], at: m.refs.iter().map(|r| r.at).collect() };
    for (i, r) in m.refs.iter().enumerate() {
        let b = base(nn, i);
        // 0.11.11: a free point (a beam's own node) is tied to nothing.
        if r.on == Target::Body {
            continue;
        }
        let facets = facets_of(m, ms, r)?;
        match r.coupling {
            Coupling::Rigid => {
                let mut nodes: Vec<usize> = facets.iter().flat_map(|&(e, k)| ms.facet(e as usize, k as usize)).map(|q| q as usize).collect();
                nodes.sort_unstable();
                nodes.dedup();
                for q in nodes {
                    ex.rows.extend(rigid_rows(q, ms.nodes[q], r.at, b));
                }
            }
            Coupling::Distributing => {
                let sp = Spread::of_facets(ms, &facets);
                ex.rows.extend(sp.rows(r.at, b).ok_or_else(|| format!("Reference point {}'s faces lie along a line, so a distributing coupling cannot carry a turn or a moment: use a rigid coupling, or tie it to more faces.", r.name))?);
            }
        }
    }
    let pair = |out: &mut Vec<(usize, usize, f64)>, i: usize, j: usize, v: f64| {
        if v != 0.0 {
            out.push((i, j, v));
            if i != j {
                out.push((j, i, v));
            }
        }
    };
    // 0.11.11: beams between the points.
    ex.k.extend(super::joints::stiffness(m, nn)?);
    ex.m.extend(super::joints::masses(m, nn));
    for s in &m.springs {
        let a = index(m, s.a).ok_or("A spring starts at a reference point that does not exist.")?;
        let ba = base(nn, a);
        match index(m, s.b) {
            None => {
                for d in 0..6 {
                    pair(&mut ex.k, ba + d, ba + d, s.k[d]);
                    pair(&mut ex.c, ba + d, ba + d, s.c[d]);
                }
            }
            Some(b) => {
                let bb = base(nn, b);
                let (pa, pb) = (ex.at[a], ex.at[b]);
                let l = dist3(pa, pb);
                if l > crate::doc::SAME {
                    let nv = sub(pb, pa).map(|v| v / l);
                    for (val, out) in [(s.k[0], &mut ex.k), (s.c[0], &mut ex.c)] {
                        for p in 0..3 {
                            for q in 0..3 {
                                let w = val * nv[p] * nv[q];
                                for (i, j, sg) in [(ba + p, ba + q, 1.0), (bb + p, bb + q, 1.0), (ba + p, bb + q, -1.0), (bb + p, ba + q, -1.0)] {
                                    if w != 0.0 {
                                        out.push((i, j, sg * w));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    for d in 0..6 {
                        for (val, out) in [(s.k[d], &mut ex.k), (s.c[d], &mut ex.c)] {
                            pair(out, ba + d, ba + d, val);
                            pair(out, bb + d, bb + d, val);
                            pair(out, ba + d, bb + d, -val);
                        }
                    }
                }
            }
        }
    }
    for l in &m.loads {
        let Target::Ref { id } = l.at else { continue };
        let i = index(m, id).ok_or("A load is on a reference point that does not exist.")?;
        let b = base(nn, i);
        match l.kind {
            LoadKind::Force { fx, fy, fz } => {
                for (k, v) in [fx, fy, fz].into_iter().enumerate() {
                    ex.f[b + k] += v;
                }
            }
            // Moment m is about z (as in the plane), mx and my about x and y.
            LoadKind::Moment { m: mz, mx, my } => {
                for (k, v) in [mx, my, mz].into_iter().enumerate() {
                    ex.f[b + 3 + k] += v;
                }
            }
            LoadKind::Mass { m: mass, inertia, offset } => {
                let mm = mass6(mass, inertia, offset);
                for p in 0..6 {
                    for q in 0..6 {
                        if mm[p][q] != 0.0 {
                            ex.m.push((b + p, b + q, mm[p][q]));
                        }
                    }
                }
                // Its weight m g at its centre: the force, and its moment about the point.
                let w = g.map(|v| v * mass);
                let t = cross(offset, w);
                for k in 0..3 {
                    ex.f[b + k] += w[k];
                    ex.f[b + 3 + k] += t[k];
                }
            }
            _ => return Err("A reference point takes a force, a moment or a mass; other loads go on faces.".into()),
        }
    }
    Ok(ex)
}

/// What the grounded springs push back with at movements `d`: (spring id, point index, force, moment).
pub fn ground_forces(m: &Model, nn: usize, d: &[f64]) -> Vec<(u32, usize, [f64; 3], [f64; 3])> {
    m.springs
        .iter()
        .filter(|s| index(m, s.b).is_none())
        .filter_map(|s| {
            let a = index(m, s.a)?;
            let b = base(nn, a);
            Some((s.id, a, std::array::from_fn(|k| -s.k[k] * d[b + k]), std::array::from_fn(|k| -s.k[3 + k] * d[b + 3 + k])))
        })
        .collect()
}
