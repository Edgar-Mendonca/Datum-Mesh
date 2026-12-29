//! Hexahedra (0.11.2): 8-node and 20-node isoparametric bricks for meshed solids, with the
//! 4- and 8-node quadrilaterals of their faces (Bathe, *Finite Element Procedures*, §5.3;
//! Zienkiewicz and Taylor, *The Finite Element Method*, vol. 1, §8.7; Hughes, *The Finite Element
//! Method*, §3.5).
//!
//! The reference cube is (ξ, η, ζ) ∈ [−1, 1]³. Corners go round the bottom (ζ = −1) then the top:
//! (−,−,−), (+,−,−), (+,+,−), (−,+,−), then the same with ζ = +1. A 20-node element's mid-edge
//! nodes follow on the edges (0,1), (1,2), (2,3), (3,0), (4,5), (5,6), (6,7), (7,4), (0,4), (1,5),
//! (2,6), (3,7) (the order of the CalculiX input format; files that order them otherwise are
//! mapped by each mid-node's two ends, not by position).
//!
//! The 8-node element, by default, is enhanced with the nine incompatible displacement modes
//! (1 − ξ²), (1 − η²), (1 − ζ²) in each direction of Wilson, Taylor, Doherty and Ghaboussi (1973),
//! with the correction of Taylor, Beresford and Wilson (1976): the modes' gradients are taken with
//! the Jacobian at the centre, J₀, and scaled by det J₀ / det J, so ∫ G dV = det J₀ J₀⁻ᵀ Σ w ∂m/∂ξ
//! = 0 exactly under 2 × 2 × 2 Gauss points and a distorted element still passes the constant
//! strain patch test. The modes are condensed out element by element (K = K_dd − K_dα K_αα⁻¹ K_αd)
//! and recovered for the stresses (α = −K_αα⁻¹ K_αd d). Why this form and not a general enhanced
//! assumed strain family (Simo and Rifai 1990): for the small-strain linear analyses built here
//! Simo and Rifai show that incompatible modes corrected this way are a particular enhanced
//! strain element, and this form needs no choice of mode set or rank study of our own; it
//! removes the shear locking of the plain 8-node brick in bending (benchmark 48 shows both). It is
//! not the enhanced form needed for large strains, which hex meshes refuse in this release.
//!
//! The 8-node element with full 2 × 2 × 2 integration and no modes is kept for files that ask for
//! it (C3D8). The 20-node element is integrated fully, 3 × 3 × 3; reduced integration is not
//! built (it needs hourglass checks first).

/// The corners of the reference cube.
pub const CORNER: [[f64; 3]; 8] = [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]];
/// The twelve edges, by corner, in mid-node order.
pub const EDGES: [(usize, usize); 12] = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
/// The six faces by their corners, each ordered so the right-hand rule points out of the element:
/// ζ = −1, ζ = +1, η = −1, ξ = +1, η = +1, ξ = −1 (CalculiX faces S1 to S6 in the same order).
pub const FACES: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];

/// The edge joining corners `a` and `b`.
pub fn edge_of(a: usize, b: usize) -> Option<usize> {
    EDGES.iter().position(|&(p, q)| (p, q) == (a, b) || (p, q) == (b, a))
}

/// The natural coordinates of the nodes (8 or 20), in element order.
pub fn node_ref(nd: usize) -> Vec<[f64; 3]> {
    let mut v = CORNER.to_vec();
    if nd == 20 {
        for (a, b) in EDGES {
            v.push([0, 1, 2].map(|k| (CORNER[a][k] + CORNER[b][k]) / 2.0));
        }
    }
    v
}

/// Shape functions and their derivatives in (ξ, η, ζ), for 8 or 20 nodes.
pub fn shape(nd: usize, x: [f64; 3]) -> (Vec<f64>, Vec<[f64; 3]>) {
    let mut n = Vec::with_capacity(nd);
    let mut d = Vec::with_capacity(nd);
    if nd == 8 {
        for c in CORNER {
            let f = [0, 1, 2].map(|k| 1.0 + c[k] * x[k]);
            n.push(f[0] * f[1] * f[2] / 8.0);
            d.push([c[0] * f[1] * f[2] / 8.0, f[0] * c[1] * f[2] / 8.0, f[0] * f[1] * c[2] / 8.0]);
        }
        return (n, d);
    }
    // Serendipity corners: (1 + aξ)(1 + bη)(1 + cζ)(aξ + bη + cζ − 2) / 8.
    for c in CORNER {
        let f = [0, 1, 2].map(|k| 1.0 + c[k] * x[k]);
        let s = c[0] * x[0] + c[1] * x[1] + c[2] * x[2] - 2.0;
        let p = f[0] * f[1] * f[2];
        n.push(p * s / 8.0);
        d.push([0, 1, 2].map(|k| {
            let others: f64 = (0..3).filter(|&j| j != k).map(|j| f[j]).product();
            (c[k] * others * s + p * c[k]) / 8.0
        }));
    }
    // Mid-edge nodes: (1 − ξ²)(1 + bη)(1 + cζ) / 4 along ξ, and the same along η and ζ.
    for (a, b) in EDGES {
        let m = [0, 1, 2].map(|k| (CORNER[a][k] + CORNER[b][k]) / 2.0);
        let along = (0..3).find(|&k| m[k] == 0.0).unwrap_or(0);
        let f = [0, 1, 2].map(|k| if k == along { 1.0 - x[k] * x[k] } else { 1.0 + m[k] * x[k] });
        n.push(f[0] * f[1] * f[2] / 4.0);
        d.push([0, 1, 2].map(|k| {
            let df = if k == along { -2.0 * x[k] } else { m[k] };
            let rest: f64 = (0..3).filter(|&j| j != k).map(|j| f[j]).product();
            df * rest / 4.0
        }));
    }
    (n, d)
}

/// Gauss–Legendre points in the cube: `n` = 2 or 3 per direction (weights sum to 8).
pub fn gauss(n: usize) -> Vec<([f64; 3], f64)> {
    let g: Vec<(f64, f64)> = if n == 2 {
        let a = 1.0 / 3f64.sqrt();
        vec![(-a, 1.0), (a, 1.0)]
    } else {
        let a = (0.6f64).sqrt();
        vec![(-a, 5.0 / 9.0), (0.0, 8.0 / 9.0), (a, 5.0 / 9.0)]
    };
    let mut out = vec![];
    for &(z, wz) in &g {
        for &(y, wy) in &g {
            for &(x, wx) in &g {
                out.push(([x, y, z], wx * wy * wz));
            }
        }
    }
    out
}

/// The full rule for an element of `nd` nodes: 2 × 2 × 2 for 8 nodes, 3 × 3 × 3 for 20.
pub fn rule(nd: usize) -> Vec<([f64; 3], f64)> {
    gauss(if nd == 8 { 2 } else { 3 })
}

/// The Jacobian J (∂x_r/∂ξ_c), its determinant and its inverse at a point.
fn jac(xyz: &[[f64; 3]], d: &[[f64; 3]]) -> ([[f64; 3]; 3], f64, [[f64; 3]; 3]) {
    let mut j = [[0.0; 3]; 3];
    for (p, dn) in xyz.iter().zip(d) {
        for r in 0..3 {
            for c in 0..3 {
                j[r][c] += p[r] * dn[c];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0]) + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    let inv = [
        [(j[1][1] * j[2][2] - j[1][2] * j[2][1]) / det, (j[0][2] * j[2][1] - j[0][1] * j[2][2]) / det, (j[0][1] * j[1][2] - j[0][2] * j[1][1]) / det],
        [(j[1][2] * j[2][0] - j[1][0] * j[2][2]) / det, (j[0][0] * j[2][2] - j[0][2] * j[2][0]) / det, (j[0][2] * j[1][0] - j[0][0] * j[1][2]) / det],
        [(j[1][0] * j[2][1] - j[1][1] * j[2][0]) / det, (j[0][1] * j[2][0] - j[0][0] * j[2][1]) / det, (j[0][0] * j[1][1] - j[0][1] * j[1][0]) / det],
    ];
    (j, det, inv)
}

/// A reference gradient carried to x: inv(J)ᵀ v.
fn to_x(inv: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| inv[0][r] * v[0] + inv[1][r] * v[1] + inv[2][r] * v[2])
}

/// Global gradients of the shape functions at a point, the functions, and det J.
pub fn grads(xyz: &[[f64; 3]], x: [f64; 3]) -> (Vec<[f64; 3]>, Vec<f64>, f64) {
    let (n, d) = shape(xyz.len(), x);
    let (_, det, inv) = jac(xyz, &d);
    (d.iter().map(|dn| to_x(&inv, *dn)).collect(), n, det)
}

/// det J at a point.
pub fn det_at(xyz: &[[f64; 3]], x: [f64; 3]) -> f64 {
    let (_, d) = shape(xyz.len(), x);
    jac(xyz, &d).1
}

/// The smallest det J over the element's integration points and corners, over its volume / 8 (1
/// for a parallelepiped; not above zero for an element turned inside out or folded).
pub fn worst_jacobian(xyz: &[[f64; 3]]) -> f64 {
    let pts: Vec<[f64; 3]> = rule(xyz.len()).into_iter().map(|p| p.0).chain(CORNER).collect();
    let v: f64 = volume(xyz);
    pts.iter().map(|&x| det_at(xyz, x)).fold(f64::INFINITY, f64::min) / (v / 8.0).abs().max(1e-300) * v.signum()
}

/// The element's volume (m³), by its full rule.
pub fn volume(xyz: &[[f64; 3]]) -> f64 {
    rule(xyz.len()).into_iter().map(|(x, w)| w * det_at(xyz, x)).sum()
}

/// The 3 × 3 stiffness block of nodes with gradients `gi`, `gj` for isotropic elasticity:
/// λ ∂aNi ∂bNj + μ (∂bNi ∂aNj + δab ∇Ni·∇Nj).
fn block(gi: [f64; 3], gj: [f64; 3], lam: f64, mu: f64) -> [[f64; 3]; 3] {
    let dij = gi[0] * gj[0] + gi[1] * gj[1] + gi[2] * gj[2];
    let mut b = [[0.0; 3]; 3];
    for a in 0..3 {
        for c in 0..3 {
            b[a][c] = lam * gi[a] * gj[c] + mu * (gi[c] * gj[a] + if a == c { dij } else { 0.0 });
        }
    }
    b
}

/// The gradients of the three incompatible modes at a point (Taylor–Beresford–Wilson):
/// (det J₀ / det J) J₀⁻ᵀ ∂m_j/∂ξ, with m_j = 1 − ξ_j².
fn mode_grads(inv0: &[[f64; 3]; 3], det0: f64, det: f64, x: [f64; 3]) -> [[f64; 3]; 3] {
    [0, 1, 2].map(|j| {
        let mut v = [0.0; 3];
        v[j] = -2.0 * x[j];
        to_x(inv0, v).map(|c| c * det0 / det)
    })
}

/// An element's stiffness (3·nd × 3·nd, full, row-major, N/m) and, for the 8-node element with
/// incompatible modes, X = K_αα⁻¹ K_αd (9 × 24) so the modes are α = −X d.
pub struct Stiff {
    pub k: Vec<f64>,
    pub modes: Option<Vec<f64>>,
}

/// The stiffness of an element with nodes `xyz` (m) and Lamé constants λ, μ (Pa); `modes`: an
/// 8-node element with the nine incompatible modes (condensed). Errors if det J is not above zero
/// at an integration point.
pub fn stiffness(xyz: &[[f64; 3]], lam: f64, mu: f64, modes: bool) -> Result<Stiff, String> {
    stiffness_by(xyz, modes, |gi, gj| block(gi, gj, lam, mu))
}

/// The stiffness for an elasticity matrix D (Voigt xx, yy, zz, xy, yz, zx; 0.11.7: orthotropic).
pub fn stiffness_d(xyz: &[[f64; 3]], d: &[[f64; 6]; 6], modes: bool) -> Result<Stiff, String> {
    stiffness_by(xyz, modes, |gi, gj| super::elastic::block_d(gi, gj, d))
}

fn stiffness_by(xyz: &[[f64; 3]], modes: bool, block: impl Fn([f64; 3], [f64; 3]) -> [[f64; 3]; 3]) -> Result<Stiff, String> {
    let nd = xyz.len();
    let n = 3 * nd;
    let mut k = vec![0.0; n * n];
    let modes = modes && nd == 8;
    let (inv0, det0) = {
        let (_, d) = shape(nd, [0.0; 3]);
        let (_, det, inv) = jac(xyz, &d);
        (inv, det)
    };
    let mut kaa = [[0.0f64; 9]; 9];
    let mut kad = vec![0.0f64; 9 * n];
    for (x, w) in rule(nd) {
        let (g, _, det) = grads(xyz, x);
        if !(det > 0.0) {
            return Err(inside_out());
        }
        let w = w * det;
        for i in 0..nd {
            for j in 0..=i {
                let b = block(g[i], g[j]);
                for a in 0..3 {
                    for c in 0..3 {
                        k[(3 * i + a) * n + 3 * j + c] += w * b[a][c];
                    }
                }
            }
        }
        if modes {
            let gm = mode_grads(&inv0, det0, det, x);
            for p in 0..3 {
                for q in 0..3 {
                    let b = block(gm[p], gm[q]);
                    for a in 0..3 {
                        for c in 0..3 {
                            kaa[3 * p + a][3 * q + c] += w * b[a][c];
                        }
                    }
                }
                for j in 0..nd {
                    let b = block(gm[p], g[j]);
                    for a in 0..3 {
                        for c in 0..3 {
                            kad[(3 * p + a) * n + 3 * j + c] += w * b[a][c];
                        }
                    }
                }
            }
        }
    }
    // The upper half from the lower.
    for i in 0..nd {
        for j in 0..i {
            for a in 0..3 {
                for c in 0..3 {
                    k[(3 * j + c) * n + 3 * i + a] = k[(3 * i + a) * n + 3 * j + c];
                }
            }
        }
        for a in 0..3 {
            for c in 0..a {
                k[(3 * i + c) * n + 3 * i + a] = k[(3 * i + a) * n + 3 * i + c];
            }
        }
    }
    if !modes {
        return Ok(Stiff { k, modes: None });
    }
    // Condense: X = K_αα⁻¹ K_αd by Cholesky of the 9 × 9 block, then K −= K_dα X.
    let l = chol9(&kaa).ok_or_else(|| "An 8-node element's internal modes could not be condensed (the element is degenerate); remesh it.".to_string())?;
    let mut xm = vec![0.0f64; 9 * n];
    for c in 0..n {
        let mut col = [0.0; 9];
        for r in 0..9 {
            col[r] = kad[r * n + c];
        }
        let s = solve9(&l, col);
        for r in 0..9 {
            xm[r * n + c] = s[r];
        }
    }
    for r in 0..n {
        for c in 0..n {
            let mut s = 0.0;
            for a in 0..9 {
                s += kad[a * n + r] * xm[a * n + c];
            }
            k[r * n + c] -= s;
        }
    }
    // Symmetric to rounding: keep it exactly so.
    for r in 0..n {
        for c in 0..r {
            let v = 0.5 * (k[r * n + c] + k[c * n + r]);
            k[r * n + c] = v;
            k[c * n + r] = v;
        }
    }
    Ok(Stiff { k, modes: Some(xm) })
}

fn inside_out() -> String {
    "The mesh has a hexahedron turned inside out or folded (its Jacobian is not above zero inside it); remesh it.".into()
}

fn chol9(a: &[[f64; 9]; 9]) -> Option<[[f64; 9]; 9]> {
    let mut l = [[0.0; 9]; 9];
    let scale = (0..9).map(|i| a[i][i].abs()).fold(0.0, f64::max).max(1e-300);
    for i in 0..9 {
        for j in 0..=i {
            let mut s = a[i][j];
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            if i == j {
                if s <= 1e-13 * scale {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    Some(l)
}

fn solve9(l: &[[f64; 9]; 9], b: [f64; 9]) -> [f64; 9] {
    let mut y = [0.0; 9];
    for i in 0..9 {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i][k] * y[k];
        }
        y[i] = s / l[i][i];
    }
    let mut x = [0.0; 9];
    for i in (0..9).rev() {
        let mut s = y[i];
        for k in i + 1..9 {
            s -= l[k][i] * x[k];
        }
        x[i] = s / l[i][i];
    }
    x
}

/// Engineering strains (xx, yy, zz, γxy, γyz, γzx) at point `x` of the element, from its node
/// movements `d` (3 per node) and, for incompatible modes, X (α = −X d).
pub fn strain(xyz: &[[f64; 3]], modes: Option<&[f64]>, d: &[f64], x: [f64; 3]) -> [f64; 6] {
    strain_a0(xyz, modes, d, x, None)
}

/// 0.11.10: thermal strain in an isotropic brick. The load ∫ Bᵀ σ₀ dV for the free thermal
/// strain ε₀ = α ΔT (1, 1, 1, 0, 0, 0), σ₀ = (3λ + 2μ) α ΔT on the normal components, with αΔT
/// given at the nodes (`eps`) and interpolated; for the 8-node brick with incompatible modes
/// the modes take their share too and are condensed with it (Wilson, Taylor, Doherty and Ghaboussi
/// 1973; Taylor, Beresford and Wilson 1976): f = f_d − K_dα K_αα⁻¹ f_α, and the modes
/// α = K_αα⁻¹ f_α − X d, the first part returned as `a0`.
pub fn thermal(xyz: &[[f64; 3]], lam: f64, mu: f64, eps: &[f64], modes: bool) -> Result<(Vec<f64>, Option<[f64; 9]>), String> {
    let nd = xyz.len();
    let n = 3 * nd;
    let modes = modes && nd == 8;
    let bulk = 3.0 * lam + 2.0 * mu;
    let (inv0, det0) = {
        let (_, d) = shape(nd, [0.0; 3]);
        let (_, det, inv) = jac(xyz, &d);
        (inv, det)
    };
    let mut fd = vec![0.0; n];
    let mut fa = [0.0f64; 9];
    let mut kaa = [[0.0f64; 9]; 9];
    let mut kad = vec![0.0f64; 9 * n];
    for (x, w) in rule(nd) {
        let (g, nn, det) = grads(xyz, x);
        if !(det > 0.0) {
            return Err(inside_out());
        }
        let w = w * det;
        let s0 = bulk * nn.iter().zip(eps).map(|(a, b)| a * b).sum::<f64>() * w;
        for i in 0..nd {
            for c in 0..3 {
                fd[3 * i + c] += g[i][c] * s0;
            }
        }
        if modes {
            let gm = mode_grads(&inv0, det0, det, x);
            for p in 0..3 {
                for c in 0..3 {
                    fa[3 * p + c] += gm[p][c] * s0;
                }
                for q in 0..3 {
                    let b = block(gm[p], gm[q], lam, mu);
                    for a in 0..3 {
                        for c in 0..3 {
                            kaa[3 * p + a][3 * q + c] += w * b[a][c];
                        }
                    }
                }
                for j in 0..nd {
                    let b = block(gm[p], g[j], lam, mu);
                    for a in 0..3 {
                        for c in 0..3 {
                            kad[(3 * p + a) * n + 3 * j + c] += w * b[a][c];
                        }
                    }
                }
            }
        }
    }
    if !modes {
        return Ok((fd, None));
    }
    let l = chol9(&kaa).ok_or_else(|| "An 8-node element's internal modes could not be condensed (the element is degenerate); remesh it.".to_string())?;
    let a0 = solve9(&l, fa);
    for c in 0..n {
        fd[c] -= (0..9).map(|r| kad[r * n + c] * a0[r]).sum::<f64>();
    }
    Ok((fd, Some(a0)))
}

/// Stresses at the nodes of an isotropic brick with a free thermal strain αΔT given at its nodes
/// (`eps`), σ = D (ε − ε₀), from the 2 × 2 × 2 Gauss points as `nodal_stress` (0.11.10).
pub fn nodal_stress_thermal(xyz: &[[f64; 3]], lam: f64, mu: f64, modes: Option<&[f64]>, a0: Option<&[f64; 9]>, d: &[f64], eps: &[f64]) -> Vec<[f64; 6]> {
    let bulk = 3.0 * lam + 2.0 * mu;
    let at: Vec<[f64; 6]> = gauss(2)
        .into_iter()
        .map(|(x, _)| {
            let (nn, _) = shape(xyz.len(), x);
            let e0 = nn.iter().zip(eps).map(|(a, b)| a * b).sum::<f64>();
            let mut s = stress(lam, mu, strain_a0(xyz, modes, d, x, a0));
            for v in s.iter_mut().take(3) {
                *v -= bulk * e0;
            }
            s
        })
        .collect();
    extrapolate(xyz.len(), &at)
}

/// Strains as `strain`, the modes α = a0 − X d (0.11.10: `a0` from a thermal strain; none: 0).
pub fn strain_a0(xyz: &[[f64; 3]], modes: Option<&[f64]>, d: &[f64], x: [f64; 3], a0: Option<&[f64; 9]>) -> [f64; 6] {
    let nd = xyz.len();
    let (g, _, det) = grads(xyz, x);
    let mut e = [0.0; 6];
    let mut add = |gi: [f64; 3], ui: [f64; 3]| {
        e[0] += gi[0] * ui[0];
        e[1] += gi[1] * ui[1];
        e[2] += gi[2] * ui[2];
        e[3] += gi[1] * ui[0] + gi[0] * ui[1];
        e[4] += gi[2] * ui[1] + gi[1] * ui[2];
        e[5] += gi[2] * ui[0] + gi[0] * ui[2];
    };
    for i in 0..nd {
        add(g[i], [d[3 * i], d[3 * i + 1], d[3 * i + 2]]);
    }
    if let Some(xm) = modes {
        let n = 3 * nd;
        let alpha: Vec<f64> = (0..9).map(|r| a0.map_or(0.0, |a| a[r]) - (0..n).map(|c| xm[r * n + c] * d[c]).sum::<f64>()).collect();
        let (_, d0) = shape(nd, [0.0; 3]);
        let (_, det0, inv0) = jac(xyz, &d0);
        let gm = mode_grads(&inv0, det0, det, x);
        for p in 0..3 {
            add(gm[p], [alpha[3 * p], alpha[3 * p + 1], alpha[3 * p + 2]]);
        }
    }
    e
}

/// Stress (Pa) from engineering strain for isotropic elasticity.
pub fn stress(lam: f64, mu: f64, e: [f64; 6]) -> [f64; 6] {
    let tr = e[0] + e[1] + e[2];
    [lam * tr + 2.0 * mu * e[0], lam * tr + 2.0 * mu * e[1], lam * tr + 2.0 * mu * e[2], mu * e[3], mu * e[4], mu * e[5]]
}

/// A value at each node of the element from its values at the 2 × 2 × 2 Gauss points (in the
/// order of `gauss(2)`): the trilinear field through them, out to the corners; mid-edge nodes take
/// the mean of their ends.
pub fn extrapolate<const K: usize>(nd: usize, at_gauss: &[[f64; K]]) -> Vec<[f64; K]> {
    let r3 = 3f64.sqrt();
    let gp = gauss(2);
    let mut out: Vec<[f64; K]> = CORNER
        .iter()
        .map(|c| {
            let mut v = [0.0; K];
            for (g, s) in gp.iter().zip(at_gauss) {
                let w: f64 = (0..3).map(|k| (1.0 + c[k] * g.0[k].signum() * r3) / 2.0).product();
                for q in 0..K {
                    v[q] += w * s[q];
                }
            }
            v
        })
        .collect();
    if nd == 20 {
        for (a, b) in EDGES {
            let mut v = [0.0; K];
            for q in 0..K {
                v[q] = 0.5 * (out[a][q] + out[b][q]);
            }
            out.push(v);
        }
    }
    out
}

/// Stresses at the element's nodes, extrapolated from the 2 × 2 × 2 Gauss points, where both
/// bricks' stresses are most accurate (for the 20-node brick these are its optimal stress points,
/// Barlow 1976): the trilinear field through them, out to the
/// corners, and mid-edge nodes the mean of their ends. NAFEMS LE10 in 20-node bricks is within
/// 1 % this way and 3.5 % off taking the stresses at the nodes themselves (measured, 0.11.2).
pub fn nodal_stress(xyz: &[[f64; 3]], lam: f64, mu: f64, modes: Option<&[f64]>, d: &[f64]) -> Vec<[f64; 6]> {
    let at: Vec<[f64; 6]> = gauss(2).into_iter().map(|(x, _)| stress(lam, mu, strain(xyz, modes, d, x))).collect();
    extrapolate(xyz.len(), &at)
}

/// Stresses at the element's nodes for an elasticity matrix D (0.11.7: orthotropic).
pub fn nodal_stress_d(xyz: &[[f64; 3]], dm: &[[f64; 6]; 6], modes: Option<&[f64]>, d: &[f64]) -> Vec<[f64; 6]> {
    let at: Vec<[f64; 6]> = gauss(2).into_iter().map(|(x, _)| super::elastic::stress_d(dm, strain(xyz, modes, d, x))).collect();
    extrapolate(xyz.len(), &at)
}

/// The columns of the strain–movement matrix of a node with gradient `g`: engineering strains
/// (xx, yy, zz, xy, yz, zx) of a unit movement along x, y and z.
pub fn columns(g: [f64; 3]) -> [[f64; 6]; 3] {
    [[g[0], 0.0, 0.0, g[1], 0.0, g[2]], [0.0, g[1], 0.0, g[0], g[2], 0.0], [0.0, 0.0, g[2], 0.0, g[1], g[0]]]
}

/// 0.11.11: the pressure's shape functions of a mixed brick at natural point `x`: a constant for
/// the 8-node brick (8/1), and 1, (x − x̄)/h, (y − ȳ)/h, (z − z̄)/h for the 20-node one (20/4, a
/// linear pressure in the element's own global coordinates, x̄ its centre, h its size).
pub fn up_np(xyz: &[[f64; 3]], x: [f64; 3]) -> Vec<f64> {
    if xyz.len() == 8 {
        return vec![1.0];
    }
    let (n0, _) = shape(xyz.len(), [0.0; 3]);
    let (n, _) = shape(xyz.len(), x);
    let at = |n: &[f64]| [0, 1, 2].map(|k| n.iter().zip(xyz).map(|(a, p)| a * p[k]).sum::<f64>());
    let (c, p) = (at(&n0), at(&n));
    let h = volume(xyz).abs().cbrt().max(1e-300);
    vec![1.0, (p[0] - c[0]) / h, (p[1] - c[1]) / h, (p[2] - c[2]) / h]
}

/// 0.11.11: a mixed brick's integration points for `mixed::element`: the full rule, the nodes'
/// strain columns and, for the 8-node brick with incompatible modes (`modes`), the nine modes'
/// columns after them (condensed as `nc` = 9); `ev0`: the free volume strain 3αΔT at the nodes.
pub fn up_points(xyz: &[[f64; 3]], modes: bool, ev0: Option<&[f64]>) -> Result<Vec<super::mixed::Point>, String> {
    let nd = xyz.len();
    let modes = modes && nd == 8;
    let (inv0, det0) = {
        let (_, d) = shape(nd, [0.0; 3]);
        let (_, det, inv) = jac(xyz, &d);
        (inv, det)
    };
    let mut out = vec![];
    for (x, w) in rule(nd) {
        let (g, n, det) = grads(xyz, x);
        if !(det > 0.0) {
            return Err(inside_out());
        }
        let mut b: Vec<[f64; 6]> = g.iter().flat_map(|gi| columns(*gi)).collect();
        if modes {
            for gm in mode_grads(&inv0, det0, det, x) {
                b.extend(columns(gm));
            }
        }
        let e0 = ev0.map_or(0.0, |v| n.iter().zip(v).map(|(a, b)| a * b).sum());
        out.push(super::mixed::Point { b, np: up_np(xyz, x), w: w * det, ev0: e0 });
    }
    Ok(out)
}

/// 0.11.11: a mixed brick's stresses at its nodes, from its 2 × 2 × 2 Gauss points as
/// `nodal_stress`: 2G e′ − p m with the pressure of its own field there.
pub fn nodal_stress_up(xyz: &[[f64; 3]], g: f64, el: &super::mixed::UpEl, d: &[f64]) -> Vec<[f64; 6]> {
    let pc = el.pressure(d);
    let a0: Option<[f64; 9]> = el.a0.as_ref().map(|a| std::array::from_fn(|i| a[i]));
    let at: Vec<[f64; 6]> = gauss(2)
        .into_iter()
        .map(|(x, _)| {
            let p: f64 = up_np(xyz, x).iter().zip(&pc).map(|(a, b)| a * b).sum();
            super::mixed::stress(g, strain_a0(xyz, el.x.as_deref(), d, x, a0.as_ref()), p)
        })
        .collect();
    extrapolate(xyz.len(), &at)
}

/// The consistent mass per direction (nd × nd, kg): ∫ ρ N_i N_j dV by the full rule (exact for
/// parallelepipeds).
pub fn mass(xyz: &[[f64; 3]], rho: f64) -> Vec<f64> {
    let nd = xyz.len();
    let mut me = vec![0.0; nd * nd];
    for (x, w) in rule(nd) {
        let (_, n, det) = grads(xyz, x);
        for i in 0..nd {
            for j in 0..nd {
                me[i * nd + j] += rho * n[i] * n[j] * w * det;
            }
        }
    }
    me
}

// ---------- the faces: quadrilaterals ----------

/// The corners of the reference square, in a face's order, then its mid-edge points of (0,1),
/// (1,2), (2,3), (3,0).
const SQUARE: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];

/// Shape functions of a 4- or 8-node quadrilateral and their derivatives in (s, t).
pub fn quad_shape(nf: usize, s: f64, t: f64) -> (Vec<f64>, Vec<[f64; 2]>) {
    let mut n = vec![];
    let mut d = vec![];
    for c in SQUARE {
        let (fs, ft) = (1.0 + c[0] * s, 1.0 + c[1] * t);
        if nf == 4 {
            n.push(fs * ft / 4.0);
            d.push([c[0] * ft / 4.0, fs * c[1] / 4.0]);
        } else {
            let q = c[0] * s + c[1] * t - 1.0;
            n.push(fs * ft * q / 4.0);
            d.push([(c[0] * ft * q + fs * ft * c[0]) / 4.0, (fs * c[1] * q + fs * ft * c[1]) / 4.0]);
        }
    }
    if nf == 8 {
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            let m = [(SQUARE[a][0] + SQUARE[b][0]) / 2.0, (SQUARE[a][1] + SQUARE[b][1]) / 2.0];
            if m[0] == 0.0 {
                n.push((1.0 - s * s) * (1.0 + m[1] * t) / 2.0);
                d.push([-s * (1.0 + m[1] * t), (1.0 - s * s) * m[1] / 2.0]);
            } else {
                n.push((1.0 + m[0] * s) * (1.0 - t * t) / 2.0);
                d.push([m[0] * (1.0 - t * t) / 2.0, -(1.0 + m[0] * s) * t]);
            }
        }
    }
    (n, d)
}

/// Gauss points on the square: 2 × 2 for 4-node faces, 3 × 3 for 8-node ones (weights sum to 4).
pub fn quad_rule(nf: usize) -> Vec<(f64, f64, f64)> {
    let g: Vec<(f64, f64)> = if nf == 4 {
        let a = 1.0 / 3f64.sqrt();
        vec![(-a, 1.0), (a, 1.0)]
    } else {
        let a = (0.6f64).sqrt();
        vec![(-a, 5.0 / 9.0), (0.0, 8.0 / 9.0), (a, 5.0 / 9.0)]
    };
    g.iter().flat_map(|&(t, wt)| g.iter().map(move |&(s, ws)| (s, t, ws * wt))).collect()
}

/// Gaussian elimination with complete pivoting on a symmetric matrix (n × n, row-major): how many
/// pivots fall under `tol` times the largest (the matrix's null space). For the rigid-mode checks.
pub fn null_count(a: &[f64], n: usize, tol: f64) -> usize {
    let mut m = a.to_vec();
    let big = m.iter().fold(0.0f64, |x, v| x.max(v.abs())).max(1e-300);
    let mut rank = 0;
    let mut rows: Vec<usize> = (0..n).collect();
    let mut cols: Vec<usize> = (0..n).collect();
    for k in 0..n {
        let (mut pr, mut pc, mut pv) = (k, k, 0.0f64);
        for i in k..n {
            for j in k..n {
                let v = m[rows[i] * n + cols[j]].abs();
                if v > pv {
                    (pr, pc, pv) = (i, j, v);
                }
            }
        }
        if pv <= tol * big {
            break;
        }
        rows.swap(k, pr);
        cols.swap(k, pc);
        rank += 1;
        let p = m[rows[k] * n + cols[k]];
        for i in k + 1..n {
            let f = m[rows[i] * n + cols[k]] / p;
            if f != 0.0 {
                for j in k..n {
                    m[rows[i] * n + cols[j]] -= f * m[rows[k] * n + cols[j]];
                }
            }
        }
    }
    n - rank
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(nd: usize) -> Vec<[f64; 3]> {
        node_ref(nd).into_iter().map(|p| p.map(|v| (v + 1.0) / 2.0)).collect()
    }

    #[test]
    fn shape_functions_are_a_partition_of_unity_and_one_at_their_own_node() {
        for nd in [8, 20] {
            let refs = node_ref(nd);
            for (i, &p) in refs.iter().enumerate() {
                let (n, d) = shape(nd, p);
                assert!(d.iter().flatten().all(|v| v.is_finite()), "{nd}: derivatives at node {i}");
                for (j, v) in n.iter().enumerate() {
                    assert!((v - if i == j { 1.0 } else { 0.0 }).abs() < 1e-14, "{nd}: N{j} at node {i} is {v}");
                }
            }
            for x in [[0.3, -0.2, 0.7], [-0.9, 0.1, 0.05]] {
                let (n, d) = shape(nd, x);
                assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-14);
                for k in 0..3 {
                    assert!(d.iter().map(|g| g[k]).sum::<f64>().abs() < 1e-13);
                    // The derivative against a central difference.
                    let h = 1e-6;
                    let (mut xp, mut xm) = (x, x);
                    xp[k] += h;
                    xm[k] -= h;
                    let (np, nm) = (shape(nd, xp).0, shape(nd, xm).0);
                    for i in 0..nd {
                        assert!((d[i][k] - (np[i] - nm[i]) / (2.0 * h)).abs() < 1e-8, "{nd} node {i} dir {k}");
                    }
                }
            }
        }
        for nf in [4, 8] {
            let (n, d) = quad_shape(nf, 0.3, -0.6);
            assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-14 && d.iter().map(|g| g[0]).sum::<f64>().abs() < 1e-13);
            let h = 1e-6;
            let (np, nm) = (quad_shape(nf, 0.3 + h, -0.6).0, quad_shape(nf, 0.3 - h, -0.6).0);
            for i in 0..nf {
                assert!((d[i][0] - (np[i] - nm[i]) / (2.0 * h)).abs() < 1e-8);
            }
            assert!((quad_rule(nf).iter().map(|p| p.2).sum::<f64>() - 4.0).abs() < 1e-14);
        }
    }

    #[test]
    fn the_unit_cube_has_unit_volume_and_six_rigid_modes() {
        for (nd, modes) in [(8, false), (8, true), (20, false)] {
            let xyz = cube(nd);
            assert!((volume(&xyz) - 1.0).abs() < 1e-14);
            assert!((worst_jacobian(&xyz) - 1.0).abs() < 1e-12);
            let k = stiffness(&xyz, 400.0, 400.0, modes).unwrap().k;
            assert_eq!(null_count(&k, 3 * nd, 1e-10), 6, "{nd} {modes}");
            // Mass: ρ in total along each direction.
            let me = mass(&xyz, 2.0);
            assert!((me.iter().sum::<f64>() - 2.0).abs() < 1e-13);
        }
        // An 8-node unit cube's mass: ρ/27 on the diagonal, ρ/216 between opposite corners.
        let me = mass(&cube(8), 2.0);
        assert!((me[0] - 2.0 / 27.0).abs() < 1e-15 && (me[6] - 2.0 / 216.0).abs() < 1e-15);
    }

    #[test]
    fn incompatible_modes_vanish_under_a_uniform_strain_on_a_distorted_element() {
        // A distorted brick; a linear movement field; the modes stay zero and the strain is exact.
        let mut xyz = cube(8);
        xyz[6] = [1.3, 1.2, 1.1];
        xyz[0] = [-0.1, 0.05, -0.2];
        let field = |p: [f64; 3]| [0.001 * p[0] + 0.002 * p[1], -0.0005 * p[1], 0.0003 * p[2]];
        let d: Vec<f64> = xyz.iter().flat_map(|&p| field(p)).collect();
        let st = stiffness(&xyz, 400.0, 400.0, true).unwrap();
        let x = st.modes.as_ref().unwrap();
        let alpha: Vec<f64> = (0..9).map(|r| (0..24).map(|c| x[r * 24 + c] * d[c]).sum::<f64>()).collect();
        assert!(alpha.iter().all(|a| a.abs() < 1e-15), "{alpha:?}");
        let e = strain(&xyz, st.modes.as_deref(), &d, [0.4, -0.3, 0.2]);
        let want = [0.001, -0.0005, 0.0003, 0.002, 0.0, 0.0];
        for k in 0..6 {
            assert!((e[k] - want[k]).abs() < 1e-15, "{e:?}");
        }
    }
}
