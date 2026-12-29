//! Beams joined to meshed solids (0.11.11): mixed-dimension models.
//!
//! A beam runs between two reference points (`model::Beam`). Each point has six movements (three
//! along, three small turns); a point tied to faces of the solid carries the beam's end into the
//! solid through its coupling (`refs`):
//!
//! - **rigid**: every node of the faces follows the point as one rigid body, so the face stays
//!   plane and the beam's section is clamped to it (u_i = u_R + θ_R × r_i);
//! - **distributing**: the point moves as the faces' weighted least-squares rigid fit, and the
//!   beam's end force and moment reach the faces as tractions whose resultant and moment are
//!   exactly the beam's (Bathe, *Finite Element Procedures*, §4.2.2): the face deforms freely.
//!
//! The beam itself is the linear 12 × 12 Euler–Bernoulli element of a 3D frame (Przemieniecki,
//! *Theory of Matrix Structural Analysis*, ch. 5; Bathe §5.4.1): axial EA/L, torsion GJ/L, and
//! bending in its two principal planes, in the member's local axes (`space::axes`, turned by the
//! roll), carried to global axes by K = Tᵀ K_l T. It is exact for loads at its ends, so one
//! element spans the beam. A free point (tied to nothing) is the beam's own node, to load, hold
//! or join to further beams. Small movements; no shear deformation, no member loads (load a free
//! point). A plate's edge tied to a solid (shell-to-solid coupling) is not built in this release.

use crate::frames::sections;
use crate::model::Model;
use serde::Serialize;

/// A beam's end forces in its local axes (x along it, y the section's depth, z), from end a's
/// side: (N, Vy, Vz, T, My, Mz) at a and at b, the force the beam's end exerts on its point
/// reversed (the internal force there, tension positive).
#[derive(Clone, Debug, Serialize)]
pub struct BeamOut {
    pub id: u32,
    pub a: [f64; 6],
    pub b: [f64; 6],
    pub length: f64,
    /// The largest of |N|/A + |My|/Zy + |Mz|/Zz at the two ends (Pa).
    pub stress: f64,
}

/// One beam's stiffness in global axes (12 × 12, the a then b point's six movements), its local
/// axes and the local stiffness.
pub struct BeamEl {
    pub kg: [[f64; 12]; 12],
    pub kl: [[f64; 12]; 12],
    pub r: [[f64; 3]; 3],
    pub l: f64,
    pub area: f64,
    pub zz: f64,
    pub zy: f64,
}

/// The local stiffness of a straight Euler–Bernoulli beam (u, v, w, θx, θy, θz at a, then b).
pub fn k_local(l: f64, ea: f64, gj: f64, eiz: f64, eiy: f64) -> [[f64; 12]; 12] {
    let mut k = [[0.0; 12]; 12];
    let mut put = |idx: [usize; 2], v: f64| {
        k[idx[0]][idx[0]] += v;
        k[idx[1]][idx[1]] += v;
        k[idx[0]][idx[1]] -= v;
        k[idx[1]][idx[0]] -= v;
    };
    put([0, 6], ea / l);
    put([3, 9], gj / l);
    // Bending in x–y (v, θz) and in x–z (w, θy, with θy = −dw/dx).
    for (v, t, ei, s) in [(1, 5, eiz, 1.0), (2, 4, eiy, -1.0)] {
        let (k1, k2, k3, k4) = (12.0 * ei / l.powi(3), 6.0 * ei / (l * l), 4.0 * ei / l, 2.0 * ei / l);
        let idx = [v, t, v + 6, t + 6];
        let m = [[k1, s * k2, -k1, s * k2], [s * k2, k3, -s * k2, k4], [-k1, -s * k2, k1, -s * k2], [s * k2, k4, -s * k2, k3]];
        for i in 0..4 {
            for j in 0..4 {
                k[idx[i]][idx[j]] += m[i][j];
            }
        }
    }
    k
}

/// Beam `b`'s element, from its points `pa`, `pb`.
pub fn element(m: &Model, b: &crate::model::Beam, pa: [f64; 3], pb: [f64; 3]) -> Result<BeamEl, String> {
    let sec = m.sections.iter().find(|x| x.id == b.section).ok_or_else(|| format!("{}'s section does not exist.", b.name))?;
    let mt = m.materials.iter().find(|x| x.id == b.material).ok_or_else(|| format!("{}'s material does not exist.", b.name))?;
    let p = sections::props(&sec.shape).map_err(|e| format!("{}'s section: {e}", b.name))?;
    let l = crate::model::dist3(pa, pb);
    if !(l > 0.0) {
        return Err(format!("{}'s two points are at the same place.", b.name));
    }
    let g = mt.e / (2.0 * (1.0 + mt.nu));
    let kl = k_local(l, mt.e * p.a, g * p.j, mt.e * p.i, mt.e * p.iy);
    let r = crate::space::axes(pa, pb, b.roll);
    // T = diag(R, R, R, R): local = R global.
    let t = |i: usize, j: usize| if i / 3 == j / 3 { r[i % 3][j % 3] } else { 0.0 };
    let mut kt = [[0.0; 12]; 12];
    for i in 0..12 {
        for j in 0..12 {
            kt[i][j] = (0..12).map(|q| kl[i][q] * t(q, j)).sum();
        }
    }
    let mut kg = [[0.0; 12]; 12];
    for i in 0..12 {
        for j in 0..12 {
            kg[i][j] = (0..12).map(|q| t(q, i) * kt[q][j]).sum();
        }
    }
    Ok(BeamEl { kg, kl, r, l, area: p.a, zz: p.z(), zy: p.zy() })
}

/// The beams' stiffness as triplets on the unknowns of their points (`refs::base`).
pub fn stiffness(m: &Model, nn: usize) -> Result<Vec<(usize, usize, f64)>, String> {
    let mut out = vec![];
    for b in &m.beams {
        let (Some(ia), Some(ib)) = (super::refs::index(m, b.a), super::refs::index(m, b.b)) else { return Err(format!("{} joins reference points that do not exist.", b.name)) };
        let el = element(m, b, m.refs[ia].at, m.refs[ib].at)?;
        let base = [super::refs::base(nn, ia), super::refs::base(nn, ib)];
        for i in 0..12 {
            for j in 0..12 {
                if el.kg[i][j] != 0.0 {
                    out.push((base[i / 6] + i % 6, base[j / 6] + j % 6, el.kg[i][j]));
                }
            }
        }
    }
    Ok(out)
}

/// The beams' masses for natural frequencies, lumped: half of ρAL on each end's three
/// movements, and on each end's turns ρL/2 (I_y + I_z) and the bending share ρAL³/24 (the end's
/// half of the beam turning about its end). Diagonal, in global axes (isotropic in the turns).
pub fn masses(m: &Model, nn: usize) -> Vec<(usize, usize, f64)> {
    let mut out = vec![];
    for b in &m.beams {
        let (Some(ia), Some(ib)) = (super::refs::index(m, b.a), super::refs::index(m, b.b)) else { continue };
        let (Some(sec), Some(mt)) = (m.sections.iter().find(|x| x.id == b.section), m.materials.iter().find(|x| x.id == b.material)) else { continue };
        let Ok(p) = sections::props(&sec.shape) else { continue };
        let l = crate::model::dist3(m.refs[ia].at, m.refs[ib].at);
        let (half, turn) = (mt.rho * p.a * l / 2.0, mt.rho * l / 2.0 * (p.i + p.iy) + mt.rho * p.a * l.powi(3) / 24.0);
        for base in [super::refs::base(nn, ia), super::refs::base(nn, ib)] {
            for k in 0..6 {
                let v = if k < 3 { half } else { turn };
                if v > 0.0 {
                    out.push((base + k, base + k, v));
                }
            }
        }
    }
    out
}

/// Each beam's end forces from the solved movements `d`.
pub fn results(m: &Model, nn: usize, d: &[f64]) -> Vec<BeamOut> {
    let mut out = vec![];
    for b in &m.beams {
        let (Some(ia), Some(ib)) = (super::refs::index(m, b.a), super::refs::index(m, b.b)) else { continue };
        let Ok(el) = element(m, b, m.refs[ia].at, m.refs[ib].at) else { continue };
        let (ba, bb) = (super::refs::base(nn, ia), super::refs::base(nn, ib));
        let ug: Vec<f64> = (0..6).map(|k| d[ba + k]).chain((0..6).map(|k| d[bb + k])).collect();
        let ul: Vec<f64> = (0..12).map(|i| (0..3).map(|c| el.r[i % 3][c] * ug[3 * (i / 3) + c]).sum()).collect();
        let f: Vec<f64> = (0..12).map(|i| (0..12).map(|j| el.kl[i][j] * ul[j]).sum()).collect();
        // Internal forces: at a, N = −f_ax, V = f_a, T = −f_aθx, My = −f_aθy... signs as a cut's
        // face looking back towards a; at b the end forces themselves.
        let a = [-f[0], f[1], f[2], -f[3], -f[4], -f[5]];
        let bq = [f[6], -f[7], -f[8], f[9], f[10], f[11]];
        let s = |q: &[f64; 6]| q[0].abs() / el.area + if el.zy > 0.0 { q[4].abs() / el.zy } else { 0.0 } + if el.zz > 0.0 { q[5].abs() / el.zz } else { 0.0 };
        out.push(BeamOut { id: b.id, stress: s(&a).max(s(&bq)), a, b: bq, length: el.l });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rigid_movements_give_no_force_and_the_stiffness_is_symmetric() {
        let mut m = Model::new(crate::model::Analysis::Solid);
        m.refs = vec![
            crate::model::RefPoint { id: 10, name: "A".into(), at: [0.1, 0.2, 0.3], on: crate::model::Target::Body, coupling: Default::default() },
            crate::model::RefPoint { id: 11, name: "B".into(), at: [1.1, 0.7, -0.2], on: crate::model::Target::Body, coupling: Default::default() },
        ];
        let b = crate::model::Beam { id: 12, name: "B1".into(), a: 10, b: 11, section: 2, material: 1, roll: 0.4 };
        let el = element(&m, &b, m.refs[0].at, m.refs[1].at).unwrap();
        let big = el.kg.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs()));
        for i in 0..12 {
            for j in 0..12 {
                assert!((el.kg[i][j] - el.kg[j][i]).abs() < 1e-9 * big);
            }
        }
        // A turn θ about an axis through the origin, and a shift: u = c + θ × x at each end.
        let th = [0.01, -0.02, 0.03];
        let c = [0.5, -0.1, 0.2];
        let mv = |x: [f64; 3]| [c[0] + th[1] * x[2] - th[2] * x[1], c[1] + th[2] * x[0] - th[0] * x[2], c[2] + th[0] * x[1] - th[1] * x[0]];
        let (ua, ub) = (mv(m.refs[0].at), mv(m.refs[1].at));
        let u = [ua[0], ua[1], ua[2], th[0], th[1], th[2], ub[0], ub[1], ub[2], th[0], th[1], th[2]];
        for i in 0..12 {
            let f: f64 = (0..12).map(|j| el.kg[i][j] * u[j]).sum();
            assert!(f.abs() < 1e-9 * big, "{i}: {f}");
        }
    }

    #[test]
    fn cantilever_tip() {
        // Fixed at a, P across at b: v = PL³/3EI, θ = PL²/2EI.
        let (l, ei) = (2.0, 3.0e6);
        let k = k_local(l, 1e9, 1e6, ei, ei);
        // Solve the 2 × 2 of (v_b, θz_b).
        let (a, bq, c) = (k[7][7], k[7][11], k[11][11]);
        let p = 1000.0;
        let det = a * c - bq * bq;
        let v = c * p / det;
        let t = -bq * p / det;
        assert!((v - p * l.powi(3) / (3.0 * ei)).abs() < 1e-12 * v);
        assert!((t - p * l * l / (2.0 * ei)).abs() < 1e-12 * t);
    }
}
