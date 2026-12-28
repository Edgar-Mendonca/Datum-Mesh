//! Elastic models of a material beyond isotropic Hooke's law (0.11.7): orthotropic linear
//! elasticity, and the rubber (hyperelastic) models used by large-deformation steps.
//!
//! A material with no model (`Material::elastic` unset) is isotropic with its E and ν, and in a
//! large-deformation step the compressible neo-Hookean solid of `hyper.rs` built from them, as
//! before 0.11.7.
//!
//! Orthotropic: nine constants on the model's axes (material axis 1 = x, 2 = y, 3 = z; in a 2D
//! part 1 = x, 2 = y and 3 = across the plane, the hoop direction in an axisymmetric part).
//! ν_ij is the contraction along j over the stretch along i under a pull along i, so
//! ν_ji = ν_ij E_j / E_i. The compliance (Voigt order xx, yy, zz, xy, yz, zx, engineering
//! shear strains) is
//!   S = [1/E1 −ν21/E2 −ν31/E3; −ν12/E1 1/E2 −ν32/E3; −ν13/E1 −ν23/E2 1/E3] ⊕ diag(1/G12, 1/G23, 1/G13)
//! (Jones, *Mechanics of Composite Materials*, §2.2; Lekhnitskii, *Theory of Elasticity of an
//! Anisotropic Body*), and D = S⁻¹. The constants are accepted only if S is positive definite
//! (every E and G above zero and the normal block's leading minors above zero), so the strain
//! energy is positive for every strain.
//!
//! Rubber: the strain energy splits into an isochoric part in the invariants of the isochoric
//! stretch F̄ = J^(−1/3) F (or its principal stretches λ̄ᵢ) and the volumetric part κ/2 (J − 1)²:
//! - neo-Hookean: W = C10 (Ī1 − 3); μ0 = 2 C10;
//! - Mooney–Rivlin (Mooney 1940; Rivlin 1948): W = C10 (Ī1 − 3) + C01 (Ī2 − 3); μ0 = 2 (C10 + C01);
//! - Yeoh (Yeoh 1993): W = C10 (Ī1 − 3) + C20 (Ī1 − 3)² + C30 (Ī1 − 3)³; μ0 = 2 C10;
//! - Ogden (Ogden 1972): W = Σ μp/αp (λ̄1^αp + λ̄2^αp + λ̄3^αp − 3); μ0 = ½ Σ μp αp.
//!
//! μ0 is the initial shear modulus. The bulk modulus is κ = 2 μ0 (1 + ν) / 3 (1 − 2ν) from the
//! material's Poisson's ratio, and its Young's modulus is set to E = 2 μ0 (1 + ν), so at small
//! strains each model is Hooke's law with that E and ν, and a linear step on a rubber part uses
//! the same stiffness the rubber has at rest.

use serde::{Deserialize, Serialize};

/// A material's elastic model; see the module notes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "model", rename_all = "kebab-case")]
pub enum Elastic {
    /// Orthotropic linear elasticity on the model's axes (Pa; ratios).
    Orthotropic { e1: f64, e2: f64, e3: f64, nu12: f64, nu13: f64, nu23: f64, g12: f64, g13: f64, g23: f64 },
    /// Neo-Hookean rubber, W = C10 (Ī1 − 3) (Pa).
    NeoHookean { c10: f64 },
    /// Two-term Mooney–Rivlin rubber (Pa).
    MooneyRivlin { c10: f64, c01: f64 },
    /// Three-term Yeoh rubber (Pa).
    Yeoh { c10: f64, c20: f64, c30: f64 },
    /// N-term Ogden rubber: μp (Pa) and αp, one pair per term.
    Ogden { mu: Vec<f64>, alpha: Vec<f64> },
}

/// The most terms an Ogden model takes.
pub const OGDEN_TERMS: usize = 6;

impl Elastic {
    /// A rubber model (large deformation), not a linear one.
    pub fn is_rubber(&self) -> bool {
        !matches!(self, Elastic::Orthotropic { .. })
    }

    /// The initial shear modulus of a rubber model (Pa); None for orthotropic.
    pub fn mu0(&self) -> Option<f64> {
        match self {
            Elastic::Orthotropic { .. } => None,
            Elastic::NeoHookean { c10 } | Elastic::Yeoh { c10, .. } => Some(2.0 * c10),
            Elastic::MooneyRivlin { c10, c01 } => Some(2.0 * (c10 + c01)),
            Elastic::Ogden { mu, alpha } => Some(0.5 * mu.iter().zip(alpha).map(|(m, a)| m * a).sum::<f64>()),
        }
    }

    /// The model's name for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Elastic::Orthotropic { .. } => "orthotropic",
            Elastic::NeoHookean { .. } => "neo-Hookean",
            Elastic::MooneyRivlin { .. } => "Mooney–Rivlin",
            Elastic::Yeoh { .. } => "Yeoh",
            Elastic::Ogden { .. } => "Ogden",
        }
    }

    /// Check the constants; the reason when they cannot describe a stable material.
    pub fn check(&self) -> Result<(), String> {
        let fin = |v: &[f64]| v.iter().all(|x| x.is_finite());
        match self {
            Elastic::Orthotropic { e1, e2, e3, nu12, nu13, nu23, g12, g13, g23 } => {
                if !fin(&[*e1, *e2, *e3, *nu12, *nu13, *nu23, *g12, *g13, *g23]) {
                    return Err("the orthotropic constants must be numbers".into());
                }
                if [e1, e2, e3, g12, g13, g23].iter().any(|v| **v <= 0.0) {
                    return Err("every orthotropic modulus (E1, E2, E3, G12, G13, G23) must be greater than zero".into());
                }
                let s = self.normal_compliance().expect("orthotropic");
                // Leading minors of the normal block (the shear block is diagonal and positive).
                let m1 = s[0][0];
                let m2 = s[0][0] * s[1][1] - s[0][1] * s[1][0];
                let m3 = det3(&s);
                if !(m1 > 0.0 && m2 > 0.0 && m3 > 0.0) {
                    return Err("these orthotropic constants do not give a positive strain energy for every strain (the compliance is not positive definite): check that ν12² < E1/E2, ν13² < E1/E3, ν23² < E2/E3 and 1 − ν12ν21 − ν23ν32 − ν13ν31 − 2ν21ν32ν13 > 0".into());
                }
                Ok(())
            }
            Elastic::NeoHookean { c10 } => {
                if !(c10.is_finite() && *c10 > 0.0) {
                    return Err("the neo-Hookean C10 must be greater than zero".into());
                }
                Ok(())
            }
            Elastic::MooneyRivlin { c10, c01 } => {
                if !fin(&[*c10, *c01]) || !(c10 + c01 > 0.0) {
                    return Err("the Mooney–Rivlin constants must be numbers with C10 + C01 greater than zero (the initial shear modulus is 2 (C10 + C01))".into());
                }
                Ok(())
            }
            Elastic::Yeoh { c10, c20, c30 } => {
                if !fin(&[*c10, *c20, *c30]) || !(*c10 > 0.0) {
                    return Err("the Yeoh constants must be numbers with C10 greater than zero (the initial shear modulus is 2 C10)".into());
                }
                Ok(())
            }
            Elastic::Ogden { mu, alpha } => {
                if mu.is_empty() || mu.len() != alpha.len() || mu.len() > OGDEN_TERMS {
                    return Err(format!("an Ogden model needs 1 to {OGDEN_TERMS} terms, each a μ and an α"));
                }
                if !fin(mu) || !fin(alpha) {
                    return Err("the Ogden constants must be numbers".into());
                }
                // Ogden (1972): μp αp > 0 for every term keeps the energy positive and the
                // material stable.
                if mu.iter().zip(alpha).any(|(m, a)| !(m * a > 0.0)) {
                    return Err("each Ogden term needs μ·α greater than zero (μ and α of the same sign, α not zero)".into());
                }
                Ok(())
            }
        }
    }

    /// The 3 × 3 normal block of the orthotropic compliance.
    fn normal_compliance(&self) -> Option<[[f64; 3]; 3]> {
        let Elastic::Orthotropic { e1, e2, e3, nu12, nu13, nu23, .. } = *self else { return None };
        Some([[1.0 / e1, -nu12 / e1, -nu13 / e1], [-nu12 / e1, 1.0 / e2, -nu23 / e2], [-nu13 / e1, -nu23 / e2, 1.0 / e3]])
    }

    /// The orthotropic elasticity matrix D (Voigt xx, yy, zz, xy, yz, zx; engineering shears).
    pub fn d6(&self) -> Option<[[f64; 6]; 6]> {
        let Elastic::Orthotropic { g12, g13, g23, .. } = *self else { return None };
        let c = inv3(&self.normal_compliance()?);
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = c[i][j];
            }
        }
        d[3][3] = g12;
        d[4][4] = g23;
        d[5][5] = g13;
        Some(d)
    }

    /// The orthotropic elasticity of a 2D part for (εx, εy, γxy, εθ): plane stress (σz = 0),
    /// plane strain (εz = 0) or axisymmetric (axis 3 the hoop direction); and the row that gives
    /// σz from (εx, εy) in plane strain.
    pub fn d_plane(&self, plane_stress: bool, axi: bool) -> Option<([[f64; 4]; 4], [f64; 2])> {
        let Elastic::Orthotropic { g12, .. } = *self else { return None };
        let d6 = self.d6()?;
        let mut d = [[0.0; 4]; 4];
        if plane_stress {
            let s = self.normal_compliance()?;
            let s2 = [[s[0][0], s[0][1]], [s[1][0], s[1][1]]];
            let det = s2[0][0] * s2[1][1] - s2[0][1] * s2[1][0];
            d[0][0] = s2[1][1] / det;
            d[1][1] = s2[0][0] / det;
            d[0][1] = -s2[0][1] / det;
            d[1][0] = d[0][1];
            d[2][2] = g12;
            return Some((d, [0.0, 0.0]));
        }
        for (r, i) in [(0, 0), (1, 1), (3, 2)] {
            for (c, j) in [(0, 0), (1, 1), (3, 2)] {
                d[r][c] = d6[i][j];
            }
        }
        d[2][2] = g12;
        if !axi {
            for k in 0..4 {
                d[3][k] = 0.0;
                d[k][3] = 0.0;
            }
        }
        Some((d, [d6[2][0], d6[2][1]]))
    }
}

fn det3(a: &[[f64; 3]; 3]) -> f64 {
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

fn inv3(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let d = det3(a);
    let c = |r: usize, s: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (s1, s2) = ((s + 1) % 3, (s + 2) % 3);
        a[r1][s1] * a[r2][s2] - a[r1][s2] * a[r2][s1]
    };
    // The inverse is the transposed cofactor matrix over the determinant.
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / d))
}

impl crate::model::Material {
    /// Keep a rubber material's Young's modulus at 2 μ0 (1 + ν), so a linear step uses the
    /// stiffness the rubber has at rest (0.11.7). Called whenever a material is added or set.
    pub fn sync_elastic(&mut self) {
        if let Some(mu0) = self.elastic.as_ref().and_then(|x| x.mu0()) {
            if mu0 > 0.0 && self.nu > -1.0 && self.nu < 0.5 {
                self.e = 2.0 * mu0 * (1.0 + self.nu);
            }
        }
    }

    /// The orthotropic elasticity matrix of this material, if it is orthotropic.
    pub fn ortho(&self) -> Option<[[f64; 6]; 6]> {
        self.elastic.as_ref().and_then(|x| x.d6())
    }

    /// The material's isotropic or orthotropic elasticity matrix (Voigt xx, yy, zz, xy, yz, zx;
    /// engineering shears).
    pub fn d6(&self) -> [[f64; 6]; 6] {
        if let Some(d) = self.ortho() {
            return d;
        }
        let (lam, mu) = (self.e * self.nu / ((1.0 + self.nu) * (1.0 - 2.0 * self.nu)), self.e / (2.0 * (1.0 + self.nu)));
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = lam + if i == j { 2.0 * mu } else { 0.0 };
            }
            d[i + 3][i + 3] = mu;
        }
        d
    }
}

/// Refuse a solve that cannot take an orthotropic material (0.11.7): orthotropic materials work
/// in linear static and natural-frequency solves of 3D solids and 2D parts, with no thermal
/// strain; frames and plates, nonlinear, dynamic and explicit steps, and thermal stress refuse
/// them with the reason rather than treat them as isotropic.
pub fn refuse_orthotropic(m: &crate::model::Model) -> Result<(), String> {
    use crate::model::{Analysis, LoadKind, StepKind};
    let Some(mt) = m.materials.iter().find(|x| x.ortho().is_some() && m.uses_material(x.id)) else { return Ok(()) };
    let why = match m.analysis {
        Analysis::Heat | Analysis::SolidHeat => return Ok(()),
        Analysis::Frame | Analysis::Space => "frames, trusses and plates",
        _ if m.steps.iter().any(|s| s.kind != StepKind::Linear) => "a nonlinear or dynamic step",
        _ if m.loads.iter().any(|l| matches!(l.kind, LoadKind::Warming { .. } | LoadKind::Flux { .. } | LoadKind::Heat { .. } | LoadKind::Convection { .. })) || m.supports.iter().any(|s| matches!(s.kind, crate::model::SupportKind::Temperature { .. })) => "thermal stress",
        _ => return Ok(()),
    };
    Err(format!("{} is orthotropic, which {why} does not take yet: orthotropic materials work in linear static and natural-frequency solves of 3D solids and 2D parts. Make the material isotropic (Home › Materials) or use a linear step.", mt.name))
}

/// The stiffness of an element of a 3D solid for D in Voigt order: the block for nodes i and j,
/// K_ab = Σ Bᵢᵀ D Bⱼ with Bᵢ the strain–displacement block of node i (gradient `gi`).
pub fn block_d(gi: [f64; 3], gj: [f64; 3], d: &[[f64; 6]; 6]) -> [[f64; 3]; 3] {
    let b = |g: [f64; 3]| -> [[f64; 3]; 6] { [[g[0], 0.0, 0.0], [0.0, g[1], 0.0], [0.0, 0.0, g[2]], [g[1], g[0], 0.0], [0.0, g[2], g[1]], [g[2], 0.0, g[0]]] };
    let (bi, bj) = (b(gi), b(gj));
    let mut out = [[0.0; 3]; 3];
    for a in 0..3 {
        for c in 0..3 {
            let mut v = 0.0;
            for r in 0..6 {
                if bi[r][a] == 0.0 {
                    continue;
                }
                for s in 0..6 {
                    v += bi[r][a] * d[r][s] * bj[s][c];
                }
            }
            out[a][c] = v;
        }
    }
    out
}

/// σ = D ε (Voigt, engineering shears).
pub fn stress_d(d: &[[f64; 6]; 6], e: [f64; 6]) -> [f64; 6] {
    std::array::from_fn(|i| (0..6).map(|j| d[i][j] * e[j]).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carbon() -> Elastic {
        Elastic::Orthotropic { e1: 138e9, e2: 9e9, e3: 9e9, nu12: 0.3, nu13: 0.3, nu23: 0.45, g12: 6.9e9, g13: 6.9e9, g23: 3.1e9 }
    }

    #[test]
    fn isotropic_constants_give_lames_matrix() {
        let (e, nu) = (200e9, 0.3);
        let g = e / (2.0 * (1.0 + nu));
        let o = Elastic::Orthotropic { e1: e, e2: e, e3: e, nu12: nu, nu13: nu, nu23: nu, g12: g, g13: g, g23: g };
        o.check().unwrap();
        let d = o.d6().unwrap();
        let mut m = crate::model::Material::steel(1);
        m.e = e;
        m.nu = nu;
        let di = m.d6();
        for i in 0..6 {
            for j in 0..6 {
                assert!((d[i][j] - di[i][j]).abs() < 1e-12 * e, "{i} {j}");
            }
        }
    }

    #[test]
    fn a_pull_along_each_axis_gives_its_modulus_and_contractions() {
        let o = carbon();
        o.check().unwrap();
        let d = o.d6().unwrap();
        let Elastic::Orthotropic { e1, e2, e3, nu12, nu13, nu23, .. } = o else { unreachable!() };
        // Strain under σ1 = 1: S's first column; D times it gives (1, 0, 0, ...).
        let eps = [1.0 / e1, -nu12 / e1, -nu13 / e1, 0.0, 0.0, 0.0];
        let s = stress_d(&d, eps);
        assert!((s[0] - 1.0).abs() < 1e-12 && s[1].abs() < 1e-12 && s[2].abs() < 1e-12, "{s:?}");
        let eps = [-nu12 / e1, 1.0 / e2, -nu23 / e2, 0.0, 0.0, 0.0];
        let s = stress_d(&d, eps);
        assert!(s[0].abs() < 1e-12 && (s[1] - 1.0).abs() < 1e-12 && s[2].abs() < 1e-12, "{s:?}");
        let _ = e3;
    }

    #[test]
    fn unstable_constants_are_refused() {
        let Elastic::Orthotropic { e1, e2, e3, nu13, nu23, g12, g13, g23, .. } = carbon() else { unreachable!() };
        // ν12² must be below E1/E2 = 15.3.
        let bad = Elastic::Orthotropic { e1, e2, e3, nu12: 4.0, nu13, nu23, g12, g13, g23 };
        assert!(bad.check().unwrap_err().contains("positive definite"));
        let bad = Elastic::Orthotropic { e1, e2, e3, nu12: 0.3, nu13, nu23: 1.01, g12, g13, g23 };
        assert!(bad.check().is_err());
        let bad = Elastic::Orthotropic { e1, e2, e3, nu12: 0.3, nu13, nu23, g12: 0.0, g13, g23 };
        assert!(bad.check().is_err());
        assert!(Elastic::Ogden { mu: vec![1e6], alpha: vec![-2.0] }.check().is_err());
        assert!(Elastic::MooneyRivlin { c10: 1e5, c01: -2e5 }.check().is_err());
    }

    #[test]
    fn only_an_orthotropic_material_in_use_stops_a_nonlinear_step() {
        // 0.11.7, found in the real app: a rubber pipe in a large-deformation step was refused
        // because of an orthotropic material nothing was made of.
        use crate::model::{Analysis, Model, Part, Step, StepKind};
        let mut m = Model::new(Analysis::Solid);
        let mut o = m.materials[0].clone();
        (o.id, o.name, o.elastic) = (9, "Carbon/epoxy".into(), Some(carbon()));
        m.materials.push(o);
        m.steps.push(Step { kind: StepKind::Large, ..Default::default() });
        assert!(super::refuse_orthotropic(&m).is_ok());
        m.parts.push(Part { id: 5, material: 9, ..Default::default() });
        assert!(super::refuse_orthotropic(&m).unwrap_err().contains("Carbon/epoxy is orthotropic"));
    }

    #[test]
    fn the_initial_shear_moduli() {
        assert_eq!(Elastic::MooneyRivlin { c10: 0.3e6, c01: 0.1e6 }.mu0(), Some(0.8e6));
        assert_eq!(Elastic::Yeoh { c10: 0.5e6, c20: -1e4, c30: 1e3 }.mu0(), Some(1e6));
        assert_eq!(Elastic::Ogden { mu: vec![1e6, -0.5e6], alpha: vec![2.0, -2.0] }.mu0(), Some(1.5e6));
        let mut m = crate::model::Material::steel(1);
        m.nu = 0.49;
        m.elastic = Some(Elastic::MooneyRivlin { c10: 0.3e6, c01: 0.1e6 });
        m.sync_elastic();
        assert!((m.e - 2.0 * 0.8e6 * 1.49).abs() < 1e-6);
    }

    #[test]
    fn the_file_carries_the_model_and_leaves_it_out_when_unset() {
        let mut m = crate::model::Material::steel(1);
        let s = serde_json::to_string(&m).unwrap();
        assert!(!s.contains("elastic"), "{s}");
        m.elastic = Some(Elastic::Ogden { mu: vec![1e6], alpha: vec![2.0] });
        let s = serde_json::to_string(&m).unwrap();
        assert!(s.contains("\"model\":\"ogden\""), "{s}");
        let back: crate::model::Material = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
    }
}
