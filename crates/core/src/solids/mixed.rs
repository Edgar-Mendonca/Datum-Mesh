//! Mixed displacement–pressure (u–p) elements for nearly incompressible materials (0.11.11).
//!
//! As the bulk modulus κ grows against the shear modulus G (ν → ½), displacement elements lock:
//! the volume must hardly change at every integration point, and the displacement field cannot
//! do that and still bend. The u–p formulation (Bathe, *Finite Element Procedures*, §4.4.3;
//! Zienkiewicz and Taylor, *The Finite Element Method*, vol. 1, ch. 11; Simo and Hughes,
//! *Computational Inelasticity*, §4.4 for the mean-dilatation form) splits the stress into its
//! deviatoric part from the displacements and a pressure p interpolated on its own,
//!
//!   σ = 2G e′(u) − p m,   with   ∫ q (ε_v(u) − ε_v0 + p/κ) dV = 0 for every pressure shape q,
//!
//! (m = (1, 1, 1, 0, 0, 0), ε_v the volume strain, ε_v0 the free thermal one, 3αΔT). The pressure
//! here is **discontinuous**, element by element, so it is condensed out of each element before
//! assembly: with K_dev = ∫ Bᵀ D_dev B, G = ∫ N_pᵀ b_v and M = ∫ N_pᵀ N_p,
//!
//!   K = K_dev + κ Gᵀ M⁻¹ G,   f_th = κ Gᵀ M⁻¹ t (t = ∫ N_pᵀ ε_v0),   p = −κ M⁻¹ (G u − t).
//!
//! The system stays symmetric and positive definite for any finite κ, the solver is the same, and
//! κ = ∞ (ν = ½ exactly) is not taken (a material must have ν < ½).
//!
//! The elements, chosen to fit the meshers' elements:
//! - **6-node triangles with one pressure each (6/1, P2–P0)** in plane strain and axisymmetric
//!   parts: inf-sup stable (Boffi, Brezzi and Fortin, *Mixed Finite Element Methods*, §8.6), the
//!   pressure first order. The 6/3 triangle with a linear discontinuous pressure is not stable and
//!   locks; a continuous (Taylor–Hood) pressure would need global pressure unknowns and an
//!   indefinite solve, and is not built.
//! - **10-node tetrahedra with one pressure each (10/1, P2–P0)**: stable in 3D too (the quadratic
//!   field's edge values control each face's flux exactly).
//! - **8-node bricks with one pressure each (8/1, mean dilatation; Nagtegaal, Parks and Rice 1974,
//!   Hughes 1980)**: the incompatible modes stay, deviatoric only (their mean volume strain is zero
//!   exactly by the Taylor–Beresford–Wilson correction), so the brick still bends. Not inf-sup
//!   stable in the strict sense (checkerboard pressures on some meshes); the displacements are
//!   sound, and the pressure is shown averaged at the nodes.
//! - **20-node bricks with a linear discontinuous pressure (20/4)**: the brick Bathe's §4.4.3
//!   tables put beside the stable 27/4; checked on the thick cylinder and the patch tests here
//!   (benchmark 57), not proven stable.
//!
//! 3- and 4-node elements are not given a mixed form: with one pressure each they lock
//! (too many constraints for their movements). Plane stress has no volume constraint (σz = 0
//! frees the thickness), so it keeps its displacement elements.

use crate::model::{Analysis, Model};
use serde::{Deserialize, Serialize};

/// How elements carry the volume (0.11.11, Mesh › Formulation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Formulation {
    /// Mixed u–p where a material in use is nearly incompressible (ν ≥ 0.49), else displacement.
    #[default]
    Auto,
    /// Mixed u–p on every element that has a mixed form.
    Mixed,
    /// Displacement elements only (as before 0.11.11).
    Displacement,
}

impl Formulation {
    pub fn is_auto(&self) -> bool {
        *self == Formulation::Auto
    }
}

/// Poisson's ratio from which Automatic uses mixed elements.
pub const AUTO_NU: f64 = 0.49;

/// One integration point of an element: the strain of each unknown (engineering, xx, yy, zz,
/// xy, yz, zx; the condensed internal unknowns last), the pressure's shape functions there, the
/// weight (with det J and any 2πr or thickness) and the free volume strain ε_v0.
pub struct Point {
    pub b: Vec<[f64; 6]>,
    pub np: Vec<f64>,
    pub w: f64,
    pub ev0: f64,
}

/// A condensed u–p element: its stiffness and thermal load on the kept unknowns (n × n, row-major;
/// n), the pressure's coefficients p = A d + p0 (np × n; np), and, with internal unknowns,
/// α = a0 − X d (nc × n; nc).
#[derive(Clone, Debug)]
pub struct UpEl {
    pub k: Vec<f64>,
    pub f: Vec<f64>,
    pub pa: Vec<f64>,
    pub p0: Vec<f64>,
    pub x: Option<Vec<f64>>,
    pub a0: Option<Vec<f64>>,
}

impl UpEl {
    /// The pressure coefficients for the element's kept unknowns `d`.
    pub fn pressure(&self, d: &[f64]) -> Vec<f64> {
        let n = d.len();
        self.p0.iter().enumerate().map(|(a, p0)| p0 + (0..n).map(|j| self.pa[a * n + j] * d[j]).sum::<f64>()).collect()
    }
    /// The internal unknowns α = a0 − X d (empty without them).
    pub fn internal(&self, d: &[f64]) -> Vec<f64> {
        let (Some(x), Some(a0)) = (&self.x, &self.a0) else { return vec![] };
        let n = d.len();
        a0.iter().enumerate().map(|(r, a)| a - (0..n).map(|c| x[r * n + c] * d[c]).sum::<f64>()).collect()
    }
}

/// Cholesky of a small symmetric positive definite matrix (row-major, n × n); None if it is not.
fn chol(a: &[f64], n: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0; n * n];
    let scale = (0..n).map(|i| a[i * n + i].abs()).fold(0.0, f64::max).max(1e-300);
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            if i == j {
                if s <= 1e-13 * scale {
                    return None;
                }
                l[i * n + i] = s.sqrt();
            } else {
                l[i * n + j] = s / l[j * n + j];
            }
        }
    }
    Some(l)
}

fn chol_solve(l: &[f64], n: usize, b: &mut [f64]) {
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i * n + k] * b[k];
        }
        b[i] = s / l[i * n + i];
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in i + 1..n {
            s -= l[k * n + i] * b[k];
        }
        b[i] = s / l[i * n + i];
    }
}

/// The deviatoric stress 2G e′ of an engineering strain (shear rows G γ).
pub fn dev(g: f64, e: [f64; 6]) -> [f64; 6] {
    let v = (e[0] + e[1] + e[2]) / 3.0;
    [2.0 * g * (e[0] - v), 2.0 * g * (e[1] - v), 2.0 * g * (e[2] - v), g * e[3], g * e[4], g * e[5]]
}

/// The stress of a u–p element at a point: 2G e′(ε) − p m.
pub fn stress(g: f64, e: [f64; 6], p: f64) -> [f64; 6] {
    let mut s = dev(g, e);
    for v in s.iter_mut().take(3) {
        *v -= p;
    }
    s
}

/// The condensed u–p element from its integration points, for shear modulus `g` and bulk
/// modulus `kappa`; the last `nc` unknowns are internal (an 8-node brick's incompatible modes) and
/// condensed too.
pub fn element(pts: &[Point], g: f64, kappa: f64, nc: usize) -> Result<UpEl, String> {
    let nt = pts.first().map_or(0, |p| p.b.len());
    let np = pts.first().map_or(0, |p| p.np.len());
    if nt <= nc || np == 0 || !(kappa.is_finite() && kappa > 0.0) {
        return Err("A mixed element needs a finite bulk modulus (Poisson's ratio below ½) and a pressure.".into());
    }
    let mut kd = vec![0.0; nt * nt];
    let mut gm = vec![0.0; np * nt];
    let mut m0 = vec![0.0; np * np];
    let mut t = vec![0.0; np];
    for p in pts {
        let bv: Vec<f64> = p.b.iter().map(|c| c[0] + c[1] + c[2]).collect();
        for i in 0..nt {
            let bi = &p.b[i];
            for j in 0..=i {
                let bj = &p.b[j];
                let nrm = bi[0] * bj[0] + bi[1] * bj[1] + bi[2] * bj[2] - bv[i] * bv[j] / 3.0;
                let sh = bi[3] * bj[3] + bi[4] * bj[4] + bi[5] * bj[5];
                kd[i * nt + j] += p.w * (2.0 * g * nrm + g * sh);
            }
        }
        for a in 0..np {
            for j in 0..nt {
                gm[a * nt + j] += p.w * p.np[a] * bv[j];
            }
            for b in 0..np {
                m0[a * np + b] += p.w * p.np[a] * p.np[b];
            }
            t[a] += p.w * p.np[a] * p.ev0;
        }
    }
    for i in 0..nt {
        for j in 0..i {
            kd[j * nt + i] = kd[i * nt + j];
        }
    }
    let lm = chol(&m0, np).ok_or("A mixed element's pressure could not be set up (the element is degenerate); remesh it.")?;
    // H = M⁻¹ G (np × nt), h = M⁻¹ t.
    let mut h = gm.clone();
    for j in 0..nt {
        let mut col: Vec<f64> = (0..np).map(|a| gm[a * nt + j]).collect();
        chol_solve(&lm, np, &mut col);
        for a in 0..np {
            h[a * nt + j] = col[a];
        }
    }
    let mut hv = t.clone();
    chol_solve(&lm, np, &mut hv);
    // K = K_dev + κ Gᵀ H, f = κ Gᵀ h.
    let mut k = kd;
    let mut f = vec![0.0; nt];
    for i in 0..nt {
        for j in 0..nt {
            k[i * nt + j] += kappa * (0..np).map(|a| gm[a * nt + i] * h[a * nt + j]).sum::<f64>();
        }
        f[i] = kappa * (0..np).map(|a| gm[a * nt + i] * hv[a]).sum::<f64>();
    }
    for i in 0..nt {
        for j in 0..i {
            let v = 0.5 * (k[i * nt + j] + k[j * nt + i]);
            k[i * nt + j] = v;
            k[j * nt + i] = v;
        }
    }
    let n = nt - nc;
    // p = −κ (H q − h), q = (d, α).
    let p_of = |pa: &mut Vec<f64>, p0: &mut Vec<f64>, x: Option<(&[f64], &[f64])>| {
        for a in 0..np {
            for j in 0..n {
                let mut v = h[a * nt + j];
                if let Some((xm, _)) = x {
                    v -= (0..nc).map(|r| h[a * nt + n + r] * xm[r * n + j]).sum::<f64>();
                }
                pa[a * n + j] = -kappa * v;
            }
            let mut c = -hv[a];
            if let Some((_, a0)) = x {
                c += (0..nc).map(|r| h[a * nt + n + r] * a0[r]).sum::<f64>();
            }
            p0[a] = -kappa * c;
        }
    };
    let mut pa = vec![0.0; np * n];
    let mut p0 = vec![0.0; np];
    if nc == 0 {
        p_of(&mut pa, &mut p0, None);
        return Ok(UpEl { k, f, pa, p0, x: None, a0: None });
    }
    // Condense the internal unknowns: X = K_αα⁻¹ K_αd, a0 = K_αα⁻¹ f_α.
    let kaa: Vec<f64> = (0..nc).flat_map(|r| (0..nc).map(move |c| (r, c))).map(|(r, c)| k[(n + r) * nt + n + c]).collect();
    let la = chol(&kaa, nc).ok_or("An 8-node element's internal modes could not be condensed (the element is degenerate); remesh it.")?;
    let mut xm = vec![0.0; nc * n];
    for c in 0..n {
        let mut col: Vec<f64> = (0..nc).map(|r| k[(n + r) * nt + c]).collect();
        chol_solve(&la, nc, &mut col);
        for r in 0..nc {
            xm[r * n + c] = col[r];
        }
    }
    let mut a0: Vec<f64> = (0..nc).map(|r| f[n + r]).collect();
    chol_solve(&la, nc, &mut a0);
    let mut kc = vec![0.0; n * n];
    let mut fc = vec![0.0; n];
    for r in 0..n {
        for c in 0..n {
            kc[r * n + c] = k[r * nt + c] - (0..nc).map(|a| k[r * nt + n + a] * xm[a * n + c]).sum::<f64>();
        }
        fc[r] = f[r] - (0..nc).map(|a| k[r * nt + n + a] * a0[a]).sum::<f64>();
    }
    for r in 0..n {
        for c in 0..r {
            let v = 0.5 * (kc[r * n + c] + kc[c * n + r]);
            kc[r * n + c] = v;
            kc[c * n + r] = v;
        }
    }
    p_of(&mut pa, &mut p0, Some((&xm, &a0)));
    Ok(UpEl { k: kc, f: fc, pa, p0, x: Some(xm), a0: Some(a0) })
}

/// The shear and bulk moduli of an isotropic material (Pa).
pub fn moduli(e: f64, nu: f64) -> (f64, f64) {
    (e / (2.0 * (1.0 + nu)), e / (3.0 * (1.0 - 2.0 * nu)))
}

/// The materials the model's elements use, as (E, ν, orthotropic or rubber-model).
fn used(m: &Model) -> Vec<&crate::model::Material> {
    m.materials.iter().filter(|x| m.uses_material(x.id)).collect()
}

/// Does the study ask for mixed elements: Mixed, or Automatic with a nearly incompressible
/// material in use?
pub fn wanted(m: &Model) -> bool {
    match m.mesh.formulation {
        Formulation::Mixed => true,
        Formulation::Displacement => false,
        Formulation::Auto => used(m).iter().any(|x| x.nu >= AUTO_NU),
    }
}

/// The residual ‖Ku − f‖/‖f‖ above which a linear solve says the supports barely hold (0.11.11).
/// 10⁻⁸ as before; with a nearly incompressible material (ν ≥ 0.49) the stiffness of the volume,
/// κ/G times the shear's, sets the rounding floor of K u itself (machine precision × ‖K‖‖u‖), so
/// the limit grows by κ/G (5 000 at ν = 0.4999): a near mechanism still shows far above it.
pub fn residual_limit(m: &Model) -> f64 {
    let ratio = used(m).iter().filter(|x| x.nu >= AUTO_NU && x.nu < 0.5).map(|x| { let (g, k) = moduli(x.e, x.nu); k / g }).fold(1.0, f64::max);
    1e-8 * ratio
}

/// What a linear solve of a 2D part or a meshed solid uses (0.11.11): `Ok(Some(text))` for mixed
/// elements (the text says which), `Ok(None)` for displacement elements (a note pushed to
/// `warnings` when mixed was wanted and cannot be used), or an error when Mixed was chosen and
/// cannot be used at all. `order`: 1 or 2 (triangles, tetrahedra); `hex`: bricks (8 or 20 nodes
/// by `per`); `nonlinear`: an elastic-plastic, large-deformation or explicit solve.
pub fn choose(m: &Model, order: u8, hex: bool, per: usize, nonlinear: bool, warnings: &mut Vec<String>) -> Result<Option<&'static str>, String> {
    if !wanted(m) {
        return Ok(None);
    }
    let asked = m.mesh.formulation == Formulation::Mixed;
    let no = |why: String, warnings: &mut Vec<String>| -> Result<Option<&'static str>, String> {
        if asked {
            Err(why)
        } else {
            warnings.push(format!("A material is nearly incompressible (ν ≥ {AUTO_NU}), but displacement elements were used: {why}"));
            Ok(None)
        }
    };
    if m.analysis == Analysis::Stress {
        if asked {
            warnings.push("Plane stress has no volume constraint (the thickness is free to change), so displacement elements were used; mixed u–p elements are for plane strain, axisymmetric parts and 3D solids.".into());
        }
        return Ok(None);
    }
    if nonlinear {
        let why = "the mixed u–p elements are built for linear static steps and natural frequencies; elastic-plastic parts already take the mean volume strain (B-bar), large deformation of 2D parts the mean volume ratio (F-bar), and 3D large deformation, yielding and explicit steps keep displacement elements in this release.";
        warnings.push(format!("Mixed u–p elements were not used: {why}"));
        return Ok(None);
    }
    if let Some(x) = used(m).iter().find(|x| x.ortho().is_some()) {
        return no(format!("material {} is orthotropic, and the u–p split needs an isotropic bulk modulus.", x.name), warnings);
    }
    if let Some(x) = used(m).iter().find(|x| !(x.nu < 0.5)) {
        return Err(format!("Material {} has Poisson's ratio {}: at ½ or above the bulk modulus is infinite or negative. Use 0.4999 for a nearly incompressible material.", x.name, x.nu));
    }
    if hex {
        return Ok(Some(if per == 8 { "8-node bricks with a constant pressure in each (8/1, mean dilatation), incompatible modes kept" } else { "20-node bricks with a linear pressure in each (20/4)" }));
    }
    if order != 2 {
        let what = if m.analysis.is_solid() { "4-node tetrahedra" } else { "3-node triangles" };
        return no(format!("{what} have no mixed form (with a pressure each they lock too); choose quadratic elements (Mesh › Elements)."), warnings);
    }
    Ok(Some(if m.analysis.is_solid() { "10-node tetrahedra with a constant pressure in each (10/1)" } else { "6-node triangles with a constant pressure in each (6/1)" }))
}

/// The engineering strain of a 2D column (εx, εy, γxy, εθ) as a 3D one (εθ, or 0 in plane
/// strain, as εzz).
pub fn from_plane(c: [f64; 4]) -> [f64; 6] {
    [c[0], c[1], c[3], c[2], 0.0, 0.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube of one 8-node... here a single 10-node tetrahedron through the solid's own
    /// shape functions: constant strain gives the exact stress, a rigid movement no energy.
    fn tet_points(xyz: &[[f64; 3]]) -> Vec<Point> {
        crate::solids::tet::rule(2)
            .into_iter()
            .map(|(x, w)| {
                let (g, _, det) = crate::solids::tet::grads(xyz, 2, x);
                let b = g.iter().flat_map(|gi| [[gi[0], 0.0, 0.0, gi[1], 0.0, gi[2]], [0.0, gi[1], 0.0, gi[0], gi[2], 0.0], [0.0, 0.0, gi[2], 0.0, gi[1], gi[0]]]).collect();
                Point { b, np: vec![1.0], w: w * det, ev0: 0.0 }
            })
            .collect()
    }

    fn tet10() -> Vec<[f64; 3]> {
        let c = [[0.0, 0.0, 0.0], [1.0, 0.1, 0.0], [0.2, 1.1, 0.0], [0.1, 0.2, 0.9]];
        let mut v = c.to_vec();
        for (a, b) in [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)] {
            v.push([0, 1, 2].map(|k| (c[a][k] + c[b][k]) / 2.0));
        }
        v
    }

    #[test]
    fn constant_strain_and_rigid_movement() {
        let xyz = tet10();
        let (g, kappa) = moduli(1e6, 0.4999);
        let el = element(&tet_points(&xyz), g, kappa, 0).unwrap();
        let n = 30;
        // A rigid turn about z and a shift: no force.
        let d: Vec<f64> = xyz.iter().flat_map(|p| [0.3 - 0.01 * p[1], 0.2 + 0.01 * p[0], -0.1]).collect();
        let f: Vec<f64> = (0..n).map(|i| (0..n).map(|j| el.k[i * n + j] * d[j]).sum()).collect();
        let big = el.k.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        assert!(f.iter().all(|v| v.abs() < 1e-9 * big), "{f:?}");
        assert!(el.pressure(&d)[0].abs() < 1e-9 * kappa);
        // A uniform stretch εxx = 1e-3: p = −κ εv, σxx = 2G(2/3)e − p.
        let d: Vec<f64> = xyz.iter().flat_map(|p| [1e-3 * p[0], 0.0, 0.0]).collect();
        let p = el.pressure(&d)[0];
        assert!((p + kappa * 1e-3).abs() < 1e-9 * kappa * 1e-3);
        let s = stress(g, [1e-3, 0.0, 0.0, 0.0, 0.0, 0.0], p);
        let lam = kappa - 2.0 * g / 3.0;
        assert!((s[0] - (lam + 2.0 * g) * 1e-3).abs() < 1e-9 * s[0].abs());
        assert!((s[1] - lam * 1e-3).abs() < 1e-9 * s[0].abs());
        // Symmetric.
        assert!((0..n).all(|i| (0..n).all(|j| el.k[i * n + j] == el.k[j * n + i])));
    }

    #[test]
    fn same_as_displacement_element_when_compressible_and_one_point() {
        // With one pressure and a one-point rule, the condensed element is the displacement one.
        let xyz = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let (g, kappa) = moduli(200e9, 0.3);
        let pts: Vec<Point> = crate::solids::tet::rule(1)
            .into_iter()
            .map(|(x, w)| {
                let (gd, _, det) = crate::solids::tet::grads(&xyz, 1, x);
                let b = gd.iter().flat_map(|gi| [[gi[0], 0.0, 0.0, gi[1], 0.0, gi[2]], [0.0, gi[1], 0.0, gi[0], gi[2], 0.0], [0.0, 0.0, gi[2], 0.0, gi[1], gi[0]]]).collect();
                Point { b, np: vec![1.0], w: w * det, ev0: 0.0 }
            })
            .collect();
        let el = element(&pts, g, kappa, 0).unwrap();
        let lam = kappa - 2.0 * g / 3.0;
        let (gd, _, det) = crate::solids::tet::grads(&xyz, 1, [0.25; 3]);
        let v = det / 6.0;
        for i in 0..4 {
            for j in 0..4 {
                for a in 0..3 {
                    for b in 0..3 {
                        let dij: f64 = (0..3).map(|c| gd[i][c] * gd[j][c]).sum();
                        let want = v * (lam * gd[i][a] * gd[j][b] + g * (gd[i][b] * gd[j][a] + if a == b { dij } else { 0.0 }));
                        let got = el.k[(3 * i + a) * 12 + 3 * j + b];
                        assert!((got - want).abs() < 1e-6 * g, "{got} {want}");
                    }
                }
            }
        }
    }

    #[test]
    fn thermal_volume_strain_is_free() {
        // A free expansion εv0 everywhere: the load moves the element by exactly αΔT, no stress.
        let xyz = tet10();
        let (g, kappa) = moduli(1e6, 0.45);
        let mut pts = tet_points(&xyz);
        for p in pts.iter_mut() {
            p.ev0 = 3e-3;
        }
        let el = element(&pts, g, kappa, 0).unwrap();
        let d: Vec<f64> = xyz.iter().flat_map(|p| [1e-3 * p[0], 1e-3 * p[1], 1e-3 * p[2]]).collect();
        let n = 30;
        let r: Vec<f64> = (0..n).map(|i| (0..n).map(|j| el.k[i * n + j] * d[j]).sum::<f64>() - el.f[i]).collect();
        let big = el.f.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        assert!(r.iter().all(|v| v.abs() < 1e-9 * big));
        assert!(el.pressure(&d)[0].abs() < 1e-9 * kappa * 1e-3);
    }
}
