//! Rubber (0.5.2): the compressible neo-Hookean solid, for large strains,
//!   W = μ/2 (J^(−2/3) I₁ − 3) + κ/2 (J − 1)²,
//! with the first Piola–Kirchhoff stress
//!   P = μ J^(−2/3) (F − I₁/3 F⁻ᵀ) + κ (J − 1) J F⁻ᵀ
//! (Bonet and Wood, *Nonlinear Continuum Mechanics for Finite Element Analysis*, §6.5; Simo and
//! Hughes §9). At small strains it is Hooke's law with μ = E/2(1 + ν) and κ = E/3(1 − 2ν), so
//! steel and rubber alike can be followed through large movements.

pub type M3 = [[f64; 3]; 3];

#[derive(Clone, Copy, Debug)]
pub struct NeoHooke {
    pub mu: f64,
    pub kappa: f64,
}

pub fn det(f: &M3) -> f64 {
    f[0][0] * (f[1][1] * f[2][2] - f[1][2] * f[2][1]) - f[0][1] * (f[1][0] * f[2][2] - f[1][2] * f[2][0]) + f[0][2] * (f[1][0] * f[2][1] - f[1][1] * f[2][0])
}

/// The inverse transpose F⁻ᵀ.
fn inv_t(f: &M3, j: f64) -> M3 {
    // F⁻ᵀ is the cofactor matrix over det F.
    [
        [(f[1][1] * f[2][2] - f[1][2] * f[2][1]) / j, (f[1][2] * f[2][0] - f[1][0] * f[2][2]) / j, (f[1][0] * f[2][1] - f[1][1] * f[2][0]) / j],
        [(f[0][2] * f[2][1] - f[0][1] * f[2][2]) / j, (f[0][0] * f[2][2] - f[0][2] * f[2][0]) / j, (f[0][1] * f[2][0] - f[0][0] * f[2][1]) / j],
        [(f[0][1] * f[1][2] - f[0][2] * f[1][1]) / j, (f[0][2] * f[1][0] - f[0][0] * f[1][2]) / j, (f[0][0] * f[1][1] - f[0][1] * f[1][0]) / j],
    ]
}

impl NeoHooke {
    pub fn new(e: f64, nu: f64) -> NeoHooke {
        NeoHooke { mu: e / (2.0 * (1.0 + nu)), kappa: e / (3.0 * (1.0 - 2.0 * nu)) }
    }

    /// The first Piola–Kirchhoff stress P[a][J] of the deformation gradient F[a][J]; None where
    /// the element has turned inside out (det F ≤ 0).
    pub fn piola(&self, f: &M3) -> Option<M3> {
        let j = det(f);
        if !(j > 0.0) {
            return None;
        }
        let fit = inv_t(f, j);
        let i1: f64 = f.iter().flatten().map(|v| v * v).sum();
        let c = self.mu * j.powf(-2.0 / 3.0);
        let v = self.kappa * (j - 1.0) * j;
        Some(std::array::from_fn(|a| std::array::from_fn(|k| c * (f[a][k] - i1 / 3.0 * fit[a][k]) + v * fit[a][k])))
    }

    /// The tangent A = ∂P/∂F (A[3a + J][3b + L]), by central differences of P.
    pub fn tangent(&self, f: &M3) -> Option<[[f64; 9]; 9]> {
        let h = 1e-6;
        let mut out = [[0.0; 9]; 9];
        for b in 0..3 {
            for l in 0..3 {
                let (mut fp, mut fm) = (*f, *f);
                fp[b][l] += h;
                fm[b][l] -= h;
                let (pp, pm) = (self.piola(&fp)?, self.piola(&fm)?);
                for a in 0..3 {
                    for k in 0..3 {
                        out[3 * a + k][3 * b + l] = (pp[a][k] - pm[a][k]) / (2.0 * h);
                    }
                }
            }
        }
        Some(out)
    }

    /// The Cauchy (true) stress σ = P Fᵀ / J as (xx, yy, zz, xy, yz, zx).
    pub fn cauchy(&self, f: &M3) -> Option<[f64; 6]> {
        let p = self.piola(f)?;
        let j = det(f);
        let s = |a: usize, b: usize| (0..3).map(|k| p[a][k] * f[b][k]).sum::<f64>() / j;
        Some([s(0, 0), s(1, 1), s(2, 2), s(0, 1), s(1, 2), s(2, 0)])
    }

    /// Uniaxial tension (exact, 0.5.2's benchmark): the nominal stress (force over the original
    /// area) at stretch λ along the bar, the sides free; their stretch found by Newton's method so
    /// the stress across is zero. Returns (nominal stress, side stretch).
    pub fn uniaxial(&self, lam: f64) -> (f64, f64) {
        let mut s = 1.0 / lam.sqrt();
        let across = |s: f64| self.piola(&[[lam, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]]).map_or(f64::NAN, |p| p[1][1]);
        for _ in 0..100 {
            let r = across(s);
            let d = (across(s + 1e-9) - across(s - 1e-9)) / 2e-9;
            if !(d.abs() > 0.0) {
                break;
            }
            let ds = r / d;
            s -= ds;
            if ds.abs() < 1e-15 {
                break;
            }
        }
        let p = self.piola(&[[lam, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]]).map_or(f64::NAN, |p| p[0][0]);
        (p, s)
    }
}


/// The rubber models of 0.11.7 beside the neo-Hookean solid (`solids::elastic` for the strain
/// energies and their sources), each with the volumetric part κ/2 (J − 1)².
#[derive(Clone, Debug)]
pub enum Hyper {
    /// The compressible neo-Hookean solid from E and ν (every material with no model).
    Neo(NeoHooke),
    /// W(Ī1, Ī2): neo-Hookean (C10), Mooney–Rivlin (C10, C01) and Yeoh (C10, C20, C30).
    Invariants { c10: f64, c01: f64, c20: f64, c30: f64, kappa: f64 },
    /// Ogden, in principal stretches: (μp, αp) per term.
    Ogden { terms: Vec<(f64, f64)>, kappa: f64 },
}

fn mul(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// Eigenvalues and eigenvectors (columns of the matrix) of a symmetric 3 × 3 matrix, by cyclic
/// Jacobi rotations (Golub and Van Loan, *Matrix Computations*, §8.5).
pub fn eig_sym(a: &M3) -> ([f64; 3], M3) {
    let mut a = *a;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        let scale = a[0][0] * a[0][0] + a[1][1] * a[1][1] + a[2][2] * a[2][2];
        if off <= 1e-32 * scale {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A ← Jᵀ A J for the rotation J in the (p, q) plane.
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for k in 0..3 {
                let (vkp, vkq) = (v[k][p], v[k][q]);
                v[k][p] = c * vkp - s * vkq;
                v[k][q] = s * vkp + c * vkq;
            }
            a[p][q] = 0.0;
            a[q][p] = 0.0;
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

impl Hyper {
    /// The model of a material: its rubber model if it has one, else the neo-Hookean solid from
    /// E and ν (as before 0.11.7). Refused for an orthotropic material.
    pub fn of(mt: &crate::model::Material) -> Result<Hyper, String> {
        use crate::solids::elastic::Elastic;
        let Some(x) = &mt.elastic else { return Ok(Hyper::Neo(NeoHooke::new(mt.e, mt.nu))) };
        x.check().map_err(|e| format!("{}: {e}.", mt.name))?;
        let mu0 = x.mu0().unwrap_or(0.0);
        let kappa = 2.0 * mu0 * (1.0 + mt.nu) / (3.0 * (1.0 - 2.0 * mt.nu));
        Ok(match x {
            Elastic::Orthotropic { .. } => return Err(format!("{} is orthotropic, which large-deformation steps do not take: orthotropic materials work in linear static and natural-frequency steps. Use an isotropic or rubber model for large deformation.", mt.name)),
            Elastic::NeoHookean { c10 } => Hyper::Invariants { c10: *c10, c01: 0.0, c20: 0.0, c30: 0.0, kappa },
            Elastic::MooneyRivlin { c10, c01 } => Hyper::Invariants { c10: *c10, c01: *c01, c20: 0.0, c30: 0.0, kappa },
            Elastic::Yeoh { c10, c20, c30 } => Hyper::Invariants { c10: *c10, c01: 0.0, c20: *c20, c30: *c30, kappa },
            Elastic::Ogden { mu, alpha } => Hyper::Ogden { terms: mu.iter().copied().zip(alpha.iter().copied()).collect(), kappa },
        })
    }

    /// The first Piola–Kirchhoff stress; None where det F ≤ 0.
    pub fn piola(&self, f: &M3) -> Option<M3> {
        match self {
            Hyper::Neo(n) => n.piola(f),
            Hyper::Invariants { kappa, .. } => {
                let j = det(f);
                if !(j > 0.0) {
                    return None;
                }
                let k = Inv::at(f, j);
                let (w1, w2, ..) = self.w_derivs(k.i1b, k.i2b);
                let up = kappa * (j - 1.0);
                Some(std::array::from_fn(|a| std::array::from_fn(|c| w1 * k.d1[a][c] + w2 * k.d2[a][c] + up * j * k.fit[a][c])))
            }
            Hyper::Ogden { terms, kappa } => {
                // S = Σ Sᵢ Nᵢ⊗Nᵢ with the principal Kirchhoff stresses
                // τᵢ = Σp μp (λ̄ᵢ^αp − ⅓ Σk λ̄k^αp) + κ (J − 1) J, Sᵢ = τᵢ / λᵢ²; P = F S.
                let j = det(f);
                if !(j > 0.0) {
                    return None;
                }
                let c: M3 = std::array::from_fn(|i| std::array::from_fn(|k| (0..3).map(|a| f[a][i] * f[a][k]).sum()));
                let (l2, n) = eig_sym(&c);
                if l2.iter().any(|v| !(*v > 0.0)) {
                    return None;
                }
                let jm = j.powf(-1.0 / 3.0);
                let lb: [f64; 3] = l2.map(|v| v.sqrt() * jm);
                let mut tau = [kappa * (j - 1.0) * j; 3];
                for &(mu, al) in terms {
                    let p = lb.map(|v| v.powf(al));
                    let mean = (p[0] + p[1] + p[2]) / 3.0;
                    for i in 0..3 {
                        tau[i] += mu * (p[i] - mean);
                    }
                }
                let s: M3 = std::array::from_fn(|a| std::array::from_fn(|b| (0..3).map(|i| tau[i] / l2[i] * n[a][i] * n[b][i]).sum()));
                Some(mul(f, &s))
            }
        }
    }

    /// The derivatives of the isochoric energy in (Ī1, Ī2): (W1, W2, W11, W12, W22).
    fn w_derivs(&self, i1b: f64, _i2b: f64) -> (f64, f64, f64, f64, f64) {
        let Hyper::Invariants { c10, c01, c20, c30, .. } = *self else { return (0.0, 0.0, 0.0, 0.0, 0.0) };
        let x = i1b - 3.0;
        (c10 + 2.0 * c20 * x + 3.0 * c30 * x * x, c01, 2.0 * c20 + 6.0 * c30 * x, 0.0, 0.0)
    }

    /// The tangent A = ∂P/∂F (A[3a + J][3b + L]): in closed form for the invariant models
    /// (Bonet and Wood §6.4–6.5; Holzapfel, *Nonlinear Solid Mechanics*, §6.4); for Ogden by
    /// central differences of P (h = 10⁻⁶ on F), whose spectral stress stays exact when two or
    /// three stretches are equal (the eigenvectors are then any in their plane, and Sᵢ are equal
    /// there), tested against the closed form at equal stretches through Ogden's Mooney–Rivlin
    /// case (α = 2, −2).
    pub fn tangent(&self, f: &M3) -> Option<[[f64; 9]; 9]> {
        match self {
            Hyper::Neo(n) => n.tangent(f),
            Hyper::Invariants { kappa, .. } => {
                let j = det(f);
                if !(j > 0.0) {
                    return None;
                }
                let k = Inv::at(f, j);
                let (w1, w2, w11, w12, w22) = self.w_derivs(k.i1b, k.i2b);
                let (up, upp) = (kappa * (j - 1.0), *kappa);
                let (g1, g2) = (j.powf(-2.0 / 3.0), j.powf(-4.0 / 3.0));
                let c: M3 = std::array::from_fn(|i| std::array::from_fn(|l| (0..3).map(|a| f[a][i] * f[a][l]).sum()));
                let bm: M3 = std::array::from_fn(|i| std::array::from_fn(|l| (0..3).map(|a| f[i][a] * f[l][a]).sum()));
                let fc = mul(f, &c);
                let d = |i: usize, l: usize| if i == l { 1.0 } else { 0.0 };
                let fit = &k.fit;
                let mut out = [[0.0; 9]; 9];
                for a in 0..3 {
                    for kk in 0..3 {
                        for b in 0..3 {
                            for l in 0..3 {
                                // ∂F⁻ᵀ[a][K]/∂F[b][L] = −F⁻ᵀ[b][K] F⁻ᵀ[a][L].
                                let dfit = -fit[b][kk] * fit[a][l];
                                // ∂(F C)[a][K]/∂F[b][L] = δab C[L][K] + F[a][L] F[b][K] + B[a][b] δKL.
                                let dfc = d(a, b) * c[l][kk] + f[a][l] * f[b][kk] + bm[a][b] * d(kk, l);
                                let dd1 = -2.0 / 3.0 * fit[b][l] * k.d1[a][kk] + g1 * (2.0 * d(a, b) * d(kk, l) - 4.0 / 3.0 * f[b][l] * fit[a][kk] - 2.0 / 3.0 * k.i1 * dfit);
                                let di2 = 2.0 * k.i1 * f[b][l] - 2.0 * fc[b][l];
                                let dd2 = -4.0 / 3.0 * fit[b][l] * k.d2[a][kk] + g2 * (4.0 * f[b][l] * f[a][kk] + 2.0 * k.i1 * d(a, b) * d(kk, l) - 2.0 * dfc - 4.0 / 3.0 * di2 * fit[a][kk] - 4.0 / 3.0 * k.i2 * dfit);
                                let v = w11 * k.d1[a][kk] * k.d1[b][l]
                                    + w12 * (k.d1[a][kk] * k.d2[b][l] + k.d2[a][kk] * k.d1[b][l])
                                    + w22 * k.d2[a][kk] * k.d2[b][l]
                                    + w1 * dd1
                                    + w2 * dd2
                                    + (upp * j + up) * j * fit[a][kk] * fit[b][l]
                                    + up * j * dfit;
                                out[3 * a + kk][3 * b + l] = v;
                            }
                        }
                    }
                }
                Some(out)
            }
            Hyper::Ogden { .. } => fd_tangent(|g| self.piola(g), f),
        }
    }

    /// The Cauchy (true) stress σ = P Fᵀ / J as (xx, yy, zz, xy, yz, zx).
    pub fn cauchy(&self, f: &M3) -> Option<[f64; 6]> {
        let p = self.piola(f)?;
        let j = det(f);
        let s = |a: usize, b: usize| (0..3).map(|k| p[a][k] * f[b][k]).sum::<f64>() / j;
        Some([s(0, 0), s(1, 1), s(2, 2), s(0, 1), s(1, 2), s(2, 0)])
    }

    /// A homogeneous test at stretch λ along x, the other stretches found by Newton's method so
    /// the free directions carry no stress: uniaxial (y and z free, equal), equibiaxial (λ along
    /// x and y, z free) or pure shear (y held at 1, z free). Returns (nominal stress along x,
    /// the free stretch).
    pub fn homogeneous(&self, test: Test, lam: f64) -> (f64, f64) {
        let fof = |s: f64| match test {
            Test::Uniaxial => [[lam, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]],
            Test::Equibiaxial => [[lam, 0.0, 0.0], [0.0, lam, 0.0], [0.0, 0.0, s]],
            Test::PureShear => [[lam, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, s]],
        };
        let free = |s: f64| self.piola(&fof(s)).map_or(f64::NAN, |p| p[2][2]);
        let mut s = match test {
            Test::Uniaxial => 1.0 / lam.sqrt(),
            Test::Equibiaxial => 1.0 / (lam * lam),
            Test::PureShear => 1.0 / lam,
        };
        for _ in 0..100 {
            let r = free(s);
            let h = 1e-7 * s;
            let d = (free(s + h) - free(s - h)) / (2.0 * h);
            if !(d.abs() > 0.0) {
                break;
            }
            let ds = r / d;
            s -= ds;
            if ds.abs() < 1e-15 {
                break;
            }
        }
        (self.piola(&fof(s)).map_or(f64::NAN, |p| p[0][0]), s)
    }
}

/// The homogeneous tests of rubber (Treloar 1944; Rivlin and Saunders 1951).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Test {
    Uniaxial,
    Equibiaxial,
    PureShear,
}

/// The incompressible nominal stress along the stretch of a homogeneous test (closed form,
/// Treloar, *The Physics of Rubber Elasticity*, ch. 10; Ogden 1972): with W1, W2 at the test's
/// invariants, uniaxial 2 (λ − λ⁻²)(W1 + W2/λ), equibiaxial 2 (λ − λ⁻⁵)(W1 + λ² W2), pure shear
/// 2 (λ − λ⁻³)(W1 + W2); Ogden Σ μp (λ^(αp−1) − λ^(−αp/2−1)), Σ μp (λ^(αp−1) − λ^(−2αp−1)) and
/// Σ μp (λ^(αp−1) − λ^(−αp−1)).
pub fn nominal_incompressible(x: &crate::solids::elastic::Elastic, test: Test, l: f64) -> f64 {
    use crate::solids::elastic::Elastic;
    let st = match test {
        Test::Uniaxial => [l, 1.0 / l.sqrt(), 1.0 / l.sqrt()],
        Test::Equibiaxial => [l, l, 1.0 / (l * l)],
        Test::PureShear => [l, 1.0, 1.0 / l],
    };
    if let Elastic::Ogden { mu, alpha } = x {
        return mu.iter().zip(alpha).map(|(m, a)| m * (l.powf(a - 1.0) - st[2].powf(*a) / l)).sum();
    }
    let i1 = st.iter().map(|v| v * v).sum::<f64>();
    let (w1, w2) = match *x {
        Elastic::NeoHookean { c10 } => (c10, 0.0),
        Elastic::MooneyRivlin { c10, c01 } => (c10, c01),
        Elastic::Yeoh { c10, c20, c30 } => (c10 + 2.0 * c20 * (i1 - 3.0) + 3.0 * c30 * (i1 - 3.0).powi(2), 0.0),
        _ => (0.0, 0.0),
    };
    match test {
        Test::Uniaxial => 2.0 * (l - l.powi(-2)) * (w1 + w2 / l),
        Test::Equibiaxial => 2.0 * (l - l.powi(-5)) * (w1 + l * l * w2),
        Test::PureShear => 2.0 * (l - l.powi(-3)) * (w1 + w2),
    }
}

/// The isochoric invariants and their derivatives at F.
struct Inv {
    i1: f64,
    i2: f64,
    i1b: f64,
    i2b: f64,
    fit: M3,
    /// ∂Ī1/∂F = J^(−2/3) (2F − ⅔ I1 F⁻ᵀ).
    d1: M3,
    /// ∂Ī2/∂F = J^(−4/3) (2 I1 F − 2 F C − ⁴⁄₃ I2 F⁻ᵀ).
    d2: M3,
}

impl Inv {
    fn at(f: &M3, j: f64) -> Inv {
        let fit = inv_t(f, j);
        let c: M3 = std::array::from_fn(|i| std::array::from_fn(|l| (0..3).map(|a| f[a][i] * f[a][l]).sum()));
        let i1 = c[0][0] + c[1][1] + c[2][2];
        let trc2: f64 = c.iter().flatten().map(|v| v * v).sum();
        let i2 = 0.5 * (i1 * i1 - trc2);
        let (g1, g2) = (j.powf(-2.0 / 3.0), j.powf(-4.0 / 3.0));
        let fc = mul(f, &c);
        let d1 = std::array::from_fn(|a| std::array::from_fn(|k| g1 * (2.0 * f[a][k] - 2.0 / 3.0 * i1 * fit[a][k])));
        let d2 = std::array::from_fn(|a| std::array::from_fn(|k| g2 * (2.0 * i1 * f[a][k] - 2.0 * fc[a][k] - 4.0 / 3.0 * i2 * fit[a][k])));
        Inv { i1, i2, i1b: g1 * i1, i2b: g2 * i2, fit, d1, d2 }
    }
}

/// ∂P/∂F by central differences (h = 10⁻⁶).
fn fd_tangent(p: impl Fn(&M3) -> Option<M3>, f: &M3) -> Option<[[f64; 9]; 9]> {
    let h = 1e-6;
    let mut out = [[0.0; 9]; 9];
    for b in 0..3 {
        for l in 0..3 {
            let (mut fp, mut fm) = (*f, *f);
            fp[b][l] += h;
            fm[b][l] -= h;
            let (pp, pm) = (p(&fp)?, p(&fm)?);
            for a in 0..3 {
                for k in 0..3 {
                    out[3 * a + k][3 * b + l] = (pp[a][k] - pm[a][k]) / (2.0 * h);
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_strains_give_hookes_law() {
        let m = NeoHooke::new(200e9, 0.3);
        let e = 1e-7;
        let f = [[1.0 + e, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let s = m.cauchy(&f).unwrap();
        let (lam, mu) = (200e9 * 0.3 / (1.3 * 0.4), 200e9 / 2.6);
        assert!((s[0] - (lam + 2.0 * mu) * e).abs() < 1e-5 * (lam + 2.0 * mu) * e, "{}", s[0]);
        assert!((s[1] - lam * e).abs() < 1e-5 * lam * e);
    }

    #[test]
    fn a_rigid_rotation_carries_no_stress() {
        let m = NeoHooke::new(5e6, 0.49);
        let (c, s) = (0.6f64, 0.8f64);
        let f = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        assert!(m.cauchy(&f).unwrap().iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn nearly_incompressible_rubber_follows_rivlin() {
        // Incompressible neo-Hookean uniaxial: P = μ (λ − λ⁻²) (2 C10 = μ).
        let m = NeoHooke { mu: 1e6, kappa: 1e10 };
        for lam in [0.5, 1.5, 2.0, 3.0] {
            let (p, s) = m.uniaxial(lam);
            let want = m.mu * (lam - 1.0 / (lam * lam));
            assert!((p - want).abs() < 1e-3 * want.abs(), "{lam}: {p} {want}");
            assert!((s - 1.0 / lam.sqrt()).abs() < 1e-3);
        }
    }

    #[test]
    fn the_tangent_matches_the_stress() {
        let m = NeoHooke::new(10e6, 0.45);
        let f = [[1.3, 0.2, 0.0], [-0.1, 0.9, 0.05], [0.0, 0.1, 1.1]];
        let a = m.tangent(&f).unwrap();
        // Symmetric (major symmetry of a hyperelastic tangent).
        for r in 0..9 {
            for c in 0..9 {
                assert!((a[r][c] - a[c][r]).abs() < 1e-5 * m.mu, "{r} {c}");
            }
        }
    }

    use crate::solids::elastic::Elastic;

    fn rubber(x: Elastic, nu: f64) -> Hyper {
        let mut m = crate::model::Material::steel(1);
        m.nu = nu;
        m.elastic = Some(x);
        m.sync_elastic();
        Hyper::of(&m).unwrap()
    }

    fn models() -> Vec<(&'static str, Elastic)> {
        vec![
            ("neo-Hookean", Elastic::NeoHookean { c10: 0.4e6 }),
            ("Mooney–Rivlin", Elastic::MooneyRivlin { c10: 0.3e6, c01: 0.05e6 }),
            ("Yeoh", Elastic::Yeoh { c10: 0.4e6, c20: -0.02e6, c30: 0.003e6 }),
            ("Ogden 3", Elastic::Ogden { mu: vec![0.63e6, 0.0012e6, -0.01e6], alpha: vec![1.3, 5.0, -2.0] }),
        ]
    }

    // A general F, F with two equal stretches, and F = I (all equal).
    fn states() -> Vec<M3> {
        vec![
            [[1.3, 0.2, 0.0], [-0.1, 0.9, 0.05], [0.0, 0.1, 1.1]],
            [[1.5, 0.0, 0.0], [0.0, 0.82, 0.0], [0.0, 0.0, 0.82]],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            // A rotated equibiaxial stretch (two equal principal stretches off the axes).
            [[1.2 * 0.6, -1.2 * 0.8, 0.0], [1.2 * 0.8, 1.2 * 0.6, 0.0], [0.0, 0.0, 0.7]],
        ]
    }

    #[test]
    fn each_tangent_matches_finite_differences_of_its_stress() {
        for (name, x) in models() {
            let h = rubber(x, 0.45);
            for f in states() {
                let a = h.tangent(&f).unwrap();
                let fd = fd_tangent(|g| h.piola(g), &f).unwrap();
                let scale = a.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
                for r in 0..9 {
                    for c in 0..9 {
                        assert!((a[r][c] - fd[r][c]).abs() < 1e-6 * scale, "{name} {r} {c}: {} {}", a[r][c], fd[r][c]);
                        // Major symmetry of a hyperelastic tangent.
                        assert!((a[r][c] - a[c][r]).abs() < 1e-6 * scale, "{name} {r} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn ogden_with_alpha_two_and_minus_two_is_mooney_rivlin_stress_and_tangent() {
        // W = μ1/2 (Σλ̄² − 3) + μ2/(−2) (Σλ̄⁻² − 3) = C10 (Ī1 − 3) + C01 (Ī2 − 3) with C10 = μ1/2,
        // C01 = −μ2/2: the measure of the Ogden tangent at equal stretches against a closed form.
        let og = rubber(Elastic::Ogden { mu: vec![0.6e6, -0.1e6], alpha: vec![2.0, -2.0] }, 0.48);
        let mr = rubber(Elastic::MooneyRivlin { c10: 0.3e6, c01: 0.05e6 }, 0.48);
        for f in states() {
            let (po, pm) = (og.piola(&f).unwrap(), mr.piola(&f).unwrap());
            for a in 0..3 {
                for k in 0..3 {
                    assert!((po[a][k] - pm[a][k]).abs() < 1e-9 * 1e6, "{a}{k}: {} {}", po[a][k], pm[a][k]);
                }
            }
            let (to, tm) = (og.tangent(&f).unwrap(), mr.tangent(&f).unwrap());
            let scale = tm.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
            let worst = (0..81).map(|i| (to[i / 9][i % 9] - tm[i / 9][i % 9]).abs()).fold(0.0, f64::max);
            assert!(worst < 1e-6 * scale, "{f:?}: {worst:e} of {scale:e}");
        }
    }

    #[test]
    fn every_model_is_hookes_law_at_small_strains() {
        let nu = 0.45;
        for (name, x) in models() {
            let mu0 = x.mu0().unwrap();
            let h = rubber(x, nu);
            let e = 1e-7;
            let s = h.cauchy(&[[1.0 + e, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
            let young = 2.0 * mu0 * (1.0 + nu);
            let (lam, mu) = (young * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)), mu0);
            assert!((s[0] - (lam + 2.0 * mu) * e).abs() < 1e-5 * (lam + 2.0 * mu) * e, "{name}: {}", s[0]);
            assert!((s[1] - lam * e).abs() < 1e-5 * lam * e, "{name}");
            let g = h.cauchy(&[[1.0, e, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
            assert!((g[3] - mu * e).abs() < 1e-5 * mu * e, "{name}: shear {}", g[3]);
        }
    }

    #[test]
    fn nearly_incompressible_models_follow_the_closed_forms() {
        for (name, x) in models() {
            let h = rubber(x.clone(), 0.4999999);
            for t in [Test::Uniaxial, Test::Equibiaxial, Test::PureShear] {
                for l in [0.7, 1.5, 2.5] {
                    let (p, _) = h.homogeneous(t, l);
                    let want = nominal_incompressible(&x, t, l);
                    assert!((p - want).abs() < 2e-4 * want.abs(), "{name} {t:?} {l}: {p} {want}");
                }
            }
        }
    }

    #[test]
    fn the_unset_model_is_the_neo_hookean_solid_from_e_and_nu() {
        let m = crate::model::Material::steel(1);
        let Hyper::Neo(n) = Hyper::of(&m).unwrap() else { panic!() };
        let o = NeoHooke::new(m.e, m.nu);
        assert_eq!((n.mu, n.kappa), (o.mu, o.kappa));
        let mut m = m;
        m.elastic = Some(Elastic::Orthotropic { e1: 1e9, e2: 1e9, e3: 1e9, nu12: 0.3, nu13: 0.3, nu23: 0.3, g12: 0.4e9, g13: 0.4e9, g23: 0.4e9 });
        assert!(Hyper::of(&m).unwrap_err().contains("orthotropic"));
    }

    #[test]
    fn jacobi_finds_the_principal_values() {
        let a = [[4.0, 1.0, 0.5], [1.0, 3.0, 0.2], [0.5, 0.2, 2.0]];
        let (l, v) = eig_sym(&a);
        for i in 0..3 {
            for r in 0..3 {
                let av = (0..3).map(|k| a[r][k] * v[k][i]).sum::<f64>();
                assert!((av - l[i] * v[r][i]).abs() < 1e-13);
            }
        }
    }
}
