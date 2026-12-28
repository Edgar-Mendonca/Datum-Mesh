//! Natural frequencies (0.2.2) and buckling (0.2.3): the lowest eigenvalues of K φ = ω² M φ by subspace iteration with
//! one sparse Cholesky factorisation of K (faer), and a small dense eigenproblem on the subspace
//! each step (Cholesky and Jacobi rotations). Mass matrices come from each analysis (frame.rs,
//! plane.rs); this file only does the numbers.

use crate::sparse::System;
use faer::Mat;
use serde::Serialize;

/// One mode: its frequency and its shape over every unknown (held ones zero), scaled so the
/// largest movement is 1.
#[derive(Clone, Debug, Serialize)]
pub struct Mode {
    /// Hz.
    pub f: f64,
    /// ω² (rad²/s²), the eigenvalue.
    pub lambda: f64,
    pub shape: Vec<f64>,
    /// 0.10.14: how well the mode satisfies its equation, ‖K φ − λ M φ‖ / ‖K φ‖ over the free
    /// unknowns (0 exact).
    pub residual: f64,
}

/// The subspace iteration's limit: a solve that reaches it stopped without settling.
pub const MAX_ITERS: usize = 300;

/// 0.10.14 (the standards review FEA-03): ‖K φ − λ B φ‖ / ‖K φ‖ over the unknowns not held.
pub fn residual(k: &System, b: &[(usize, usize, f64)], held: &[bool], lambda: f64, shape: &[f64]) -> f64 {
    let kphi = k.mul(shape);
    let mut bphi = vec![0.0; shape.len()];
    for &(i, j, v) in b {
        bphi[i] += v * shape[j];
    }
    let (mut r, mut n) = (0.0, 0.0);
    for i in 0..shape.len() {
        if held.get(i).copied().unwrap_or(false) {
            continue;
        }
        r += (kphi[i] - lambda * bphi[i]).powi(2);
        n += kphi[i].powi(2);
    }
    if n > 0.0 { (r / n).sqrt() } else { 0.0 }
}

/// 0.10.14: a warning when the modes did not settle (the iteration limit was reached) or one of
/// them satisfies its equation poorly; `what` names them ("natural frequencies", "buckling modes").
pub fn note(what: &str, iters: usize, residuals: &[f64]) -> Option<String> {
    let (worst, at) = residuals.iter().enumerate().fold((0.0f64, 0), |(w, k), (i, r)| if *r > w { (*r, i) } else { (w, k) });
    if iters >= MAX_ITERS {
        Some(format!("The {what} did not settle within {MAX_ITERS} iterations (the largest residual is {worst:.1e}, mode {}): treat the higher modes with care, or ask for fewer.", at + 1))
    } else if worst > 1e-6 {
        Some(format!("Mode {} of the {what} satisfies its equation only to {worst:.1e} (‖Kφ − λMφ‖/‖Kφ‖): treat it with care.", at + 1))
    } else {
        None
    }
}

/// The lowest `count` modes of K φ = λ M φ, with the unknowns in `held` fixed at zero. `m` holds
/// the mass entries as (row, col, value) triplets, both halves of the symmetric matrix.
pub fn lowest(k: &System, m: &[(usize, usize, f64)], held: &[bool], count: usize) -> Result<(Vec<Mode>, usize), String> {
    let (found, iters) = subspace(k, m, held, count, Kind::Vibration)?;
    let modes = found.into_iter().map(|(lambda, shape)| Mode { f: lambda.max(0.0).sqrt() / std::f64::consts::TAU, residual: residual(k, m, held, lambda, &shape), lambda, shape }).collect();
    Ok((modes, iters))
}

/// The lowest positive load factors λ of K φ = λ (−K_G) φ (0.2.3): `g` holds the geometric
/// stiffness K_G of the loads as applied (both halves), which may be of either sign. Returns
/// (λ, shape) pairs, lowest first, the shapes scaled so the largest movement is 1.
pub fn buckling(k: &System, g: &[(usize, usize, f64)], held: &[bool], count: usize) -> Result<(Vec<(f64, Vec<f64>)>, usize), String> {
    let neg: Vec<(usize, usize, f64)> = g.iter().map(|&(i, j, v)| (i, j, -v)).collect();
    // 0.10.22 (the audit): parts pulled hard give large negative μ = 1/λ, which the subspace
    // iteration also grows; when there are more of them than its vectors, they fill it and a
    // squeezed part's buckling is lost. When fewer positive factors come back than asked for, the
    // subspace is made four times larger, up to every unknown, and the iteration run again.
    let free = held.iter().filter(|h| !**h).count();
    let (mut want, mut iters) = (count, 0);
    loop {
        let (found, it) = subspace(k, &neg, held, want, Kind::Buckling)?;
        iters += it;
        if found.len() >= count || want >= free {
            return Ok((found.into_iter().take(count).collect(), iters));
        }
        want = (want * 4).max(count + 12).min(free);
    }
}

/// 0.10.14: each buckling mode's residual ‖K φ − λ (−K_G) φ‖ / ‖K φ‖.
pub fn buckling_residuals(k: &System, g: &[(usize, usize, f64)], held: &[bool], found: &[(f64, Vec<f64>)]) -> Vec<f64> {
    let neg: Vec<(usize, usize, f64)> = g.iter().map(|&(i, j, v)| (i, j, -v)).collect();
    found.iter().map(|(l, s)| residual(k, &neg, held, *l, s)).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// K φ = λ M φ with M positive: the lowest λ.
    Vibration,
    /// K φ = λ B φ with B of either sign: the lowest positive λ, found as the largest μ = 1/λ of
    /// B φ = μ K φ (K is positive, so the small problem stays well posed).
    Buckling,
}

/// Subspace iteration with one sparse Cholesky factorisation of K: X ← K⁻¹ B X, then
/// Rayleigh–Ritz on the subspace. Returns (λ, shape) pairs and the iterations taken.
fn subspace(k: &System, m: &[(usize, usize, f64)], held: &[bool], count: usize, kind: Kind) -> Result<(Vec<(f64, Vec<f64>)>, usize), String> {
    let n = k.n;
    let mut map = vec![usize::MAX; n];
    let mut nf = 0;
    for i in 0..n {
        if !held[i] {
            map[i] = nf;
            nf += 1;
        }
    }
    if nf == 0 {
        return Err(match kind {
            Kind::Vibration => "Everything is held: nothing can vibrate.",
            Kind::Buckling => "Everything is held: nothing can buckle.",
        }
        .into());
    }
    let mut diag = vec![0.0f64; nf];
    for &(i, j, v) in &k.k {
        let (a, b) = (map[i], map[j]);
        if a != usize::MAX && a == b {
            diag[a] += v;
        }
    }
    let unsupported = match kind {
        Kind::Vibration => "Natural frequencies need the model held so it cannot move as a whole: add supports (a free body has zero frequencies).",
        Kind::Buckling => "Buckling needs the model held so it cannot move as a whole: add supports.",
    };
    if !diag.iter().all(|d| *d > 0.0 && d.is_finite()) {
        return Err(unsupported.into());
    }
    let mr: Vec<(usize, usize, f64)> = m.iter().filter(|&&(i, j, _)| map[i] != usize::MAX && map[j] != usize::MAX).map(|&(i, j, v)| (map[i], map[j], v)).collect();
    let mut mdiag = vec![0.0f64; nf];
    for &(i, j, v) in &mr {
        if i == j {
            mdiag[i] += v;
        }
    }
    match kind {
        Kind::Vibration if !mdiag.iter().any(|v| *v > 0.0) => return Err("The model has no mass: give the materials a density (Home › Materials).".into()),
        Kind::Buckling if !mdiag.iter().any(|v| *v > 0.0) => return Err("Nothing in the model is squeezed by the loads, so it cannot buckle. Buckling needs members in compression.".into()),
        _ => {}
    }
    // Start vectors grow from where B is large against K; for buckling that is |B|.
    let mdiag: Vec<f64> = mdiag.iter().map(|v| v.abs()).collect();
    // 0.11.0: the shared Cholesky factorisation (its ordering kept, its memory reused).
    let a = super::chol::lower_csc(nf, k.k.iter().map(|&(i, j, v)| (map[i], map[j], v)).filter(|&(a, b, _)| a != usize::MAX && b != usize::MAX));
    let llt = super::chol::Chol::new(&a)?.ok_or_else(|| unsupported.to_string())?;
    // Probe for a hidden zero pivot, as the static solver does.
    let mut px = Mat::<f64>::zeros(nf, 1);
    for i in 0..nf {
        px[(i, 0)] = diag[i];
    }
    llt.solve(px.as_mut());
    if (0..nf).any(|i| !(px[(i, 0)].abs() < 1e15)) {
        return Err(unsupported.into());
    }
    let mmul = |x: &Mat<f64>| -> Mat<f64> {
        let mut y = Mat::<f64>::zeros(nf, x.ncols());
        for &(i, j, v) in &mr {
            for c in 0..x.ncols() {
                y[(i, c)] += v * x[(j, c)];
            }
        }
        y
    };
    // Masses on a few nodes of weightless members (0.4.2): only the movements with mass can
    // vibrate, so there are no more modes than those, and the subspace is no larger.
    let big = mdiag.iter().fold(0.0f64, |a, b| a.max(*b));
    let massive = match kind {
        Kind::Vibration => mdiag.iter().filter(|v| **v > 1e-12 * big).count(),
        Kind::Buckling => nf,
    };
    let count = count.min(nf).min(massive);
    let p = match kind {
        Kind::Vibration => (2 * count).max(count + 8),
        // Negative μ (buckling under the loads reversed) compete for the subspace too.
        Kind::Buckling => (3 * count).max(count + 12),
    }
    .min(nf)
    .min(massive);
    // Start: the B diagonal, then unit pushes where B is large against K, then a fixed
    // pseudo-random mix (so every mode has something to grow from).
    let mut x = Mat::<f64>::zeros(nf, p);
    let mut order: Vec<usize> = (0..nf).collect();
    order.sort_by(|&i, &j| (mdiag[j] / diag[j]).total_cmp(&(mdiag[i] / diag[i])));
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for c in 0..p {
        for i in 0..nf {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            x[(i, c)] = if c == 0 { mdiag[i] } else { ((seed % 2001) as f64 / 1000.0 - 1.0) * 1e-3 * mdiag[i] };
        }
        if c > 0 && c - 1 < order.len() {
            x[(order[c - 1], c)] += mdiag[order[c - 1]].max(1e-30);
        }
    }
    let mut lam = vec![0.0; p];
    let mut iters = 0;
    for it in 0..MAX_ITERS {
        iters = it + 1;
        let mx = mmul(&x);
        let mut y = mx.clone();
        llt.solve(y.as_mut());
        // Rayleigh–Ritz: Kr = Yᵀ K Y = Yᵀ B X, Br = Yᵀ B Y.
        let my = mmul(&y);
        let mut kr = vec![vec![0.0; p]; p];
        let mut mrr = vec![vec![0.0; p]; p];
        for a in 0..p {
            for b in 0..p {
                let (mut s1, mut s2) = (0.0, 0.0);
                for i in 0..nf {
                    s1 += y[(i, a)] * mx[(i, b)];
                    s2 += y[(i, a)] * my[(i, b)];
                }
                kr[a][b] = s1;
                mrr[a][b] = s2;
            }
        }
        for a in 0..p {
            for b in 0..a {
                let (u, v) = ((kr[a][b] + kr[b][a]) / 2.0, (mrr[a][b] + mrr[b][a]) / 2.0);
                kr[a][b] = u;
                kr[b][a] = u;
                mrr[a][b] = v;
                mrr[b][a] = v;
            }
        }
        // The values, in the order wanted (lowest λ first), and their vectors in the same order.
        let (l2, q) = match kind {
            Kind::Vibration => general_eigen(&kr, &mrr).or_else(|_| general_eigen_on_range(&kr, &mrr, f64::INFINITY))?,
            Kind::Buckling => {
                let (mu, q) = general_eigen(&mrr, &kr).or_else(|_| general_eigen_on_range(&mrr, &kr, f64::NEG_INFINITY))?;
                let order: Vec<usize> = (0..p).rev().collect();
                (order.iter().map(|&c| if mu[c] > 0.0 { 1.0 / mu[c] } else { f64::INFINITY }).collect(), q.iter().map(|row| order.iter().map(|&c| row[c]).collect()).collect())
            }
        };
        let mut xn = Mat::<f64>::zeros(nf, p);
        for c in 0..p {
            for k2 in 0..p {
                let w = q[k2][c];
                if w != 0.0 {
                    for i in 0..nf {
                        xn[(i, c)] += y[(i, k2)] * w;
                    }
                }
            }
        }
        let done = it > 1 && (0..count).all(|i| l2[i] == lam[i] || (l2[i] - lam[i]).abs() <= 1e-12 * l2[i].abs().max(1e-300));
        lam = l2;
        x = xn;
        if done {
            break;
        }
    }
    let found = (0..count)
        .filter(|&c| lam[c].is_finite())
        .map(|c| {
            let mut shape = vec![0.0; n];
            for i in 0..n {
                if map[i] != usize::MAX {
                    shape[i] = x[(map[i], c)];
                }
            }
            let big = shape.iter().fold(0.0f64, |a, v| if v.abs() > a.abs() { *v } else { a });
            if big != 0.0 {
                shape.iter_mut().for_each(|v| *v /= big);
            }
            (lam[c], shape)
        })
        .collect();
    Ok((found, iters))
}

/// The eigenvalues (ascending) and vectors of A z = λ B z for small dense symmetric A and positive
/// definite B: B = L Lᵀ, then L⁻¹ A L⁻ᵀ by Jacobi rotations; the vectors are in the columns.
fn general_eigen(a: &[Vec<f64>], b: &[Vec<f64>]) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let p = a.len();
    let mut l = vec![vec![0.0; p]; p];
    for i in 0..p {
        for j in 0..=i {
            let s: f64 = b[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
            if i == j {
                if s <= 0.0 {
                    return Err("The solve lost its way (a matrix that should be positive is not); try a finer mesh or check the densities.".into());
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    // C = L⁻¹ A L⁻ᵀ: solve L W = A, then L Cᵀ = Wᵀ.
    let fwd = |l: &[Vec<f64>], rhs: &[f64]| { let mut x = vec![0.0; p]; for i in 0..p { x[i] = (rhs[i] - (0..i).map(|k| l[i][k] * x[k]).sum::<f64>()) / l[i][i]; } x };
    let w: Vec<Vec<f64>> = (0..p).map(|c| fwd(&l, &(0..p).map(|r| a[r][c]).collect::<Vec<_>>())).collect(); // columns of L⁻¹A
    let mut c = vec![vec![0.0; p]; p];
    for r in 0..p {
        let row: Vec<f64> = (0..p).map(|k| w[k][r]).collect(); // row r of L⁻¹A
        let col = fwd(&l, &row);
        c[r][..p].copy_from_slice(&col[..p]);
    }
    for i in 0..p {
        for j in 0..i {
            let v = (c[i][j] + c[j][i]) / 2.0;
            c[i][j] = v;
            c[j][i] = v;
        }
    }
    let v = jacobi(&mut c);
    let mut idx: Vec<usize> = (0..p).collect();
    idx.sort_by(|&i, &j| c[i][i].total_cmp(&c[j][j]));
    let vals: Vec<f64> = idx.iter().map(|&i| c[i][i]).collect();
    // z = L⁻ᵀ y for each eigenvector y.
    let mut q = vec![vec![0.0; p]; p];
    for (col, &i) in idx.iter().enumerate() {
        let y: Vec<f64> = (0..p).map(|r| v[r][i]).collect();
        let mut z = vec![0.0; p];
        for r in (0..p).rev() {
            z[r] = (y[r] - (r + 1..p).map(|k| l[k][r] * z[k]).sum::<f64>()) / l[r][r];
        }
        for r in 0..p {
            q[r][col] = z[r];
        }
    }
    Ok((vals, q))
}

/// Jacobi rotations on the symmetric `c` until it is diagonal (its diagonal then holds the
/// eigenvalues); returns the rotations, whose columns are the eigenvectors.
fn jacobi(c: &mut [Vec<f64>]) -> Vec<Vec<f64>> {
    let p = c.len();
    let mut v = vec![vec![0.0; p]; p];
    for i in 0..p {
        v[i][i] = 1.0;
    }
    for _ in 0..100 {
        let off: f64 = (0..p).flat_map(|i| (0..p).filter(move |j| *j != i).map(move |j| (i, j))).map(|(i, j)| c[i][j] * c[i][j]).sum();
        let tot: f64 = (0..p).map(|i| c[i][i] * c[i][i]).sum::<f64>() + off;
        if off <= 1e-30 * tot {
            break;
        }
        for i in 0..p {
            for j in i + 1..p {
                if c[i][j].abs() <= 1e-300 {
                    continue;
                }
                let th = (c[j][j] - c[i][i]) / (2.0 * c[i][j]);
                let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
                let t = if th == 0.0 { 1.0 } else { t };
                let (cs, sn) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
                for k in 0..p {
                    let (a1, a2) = (c[k][i], c[k][j]);
                    c[k][i] = cs * a1 - sn * a2;
                    c[k][j] = sn * a1 + cs * a2;
                }
                for k in 0..p {
                    let (a1, a2) = (c[i][k], c[j][k]);
                    c[i][k] = cs * a1 - sn * a2;
                    c[j][k] = sn * a1 + cs * a2;
                }
                for k in 0..p {
                    let (a1, a2) = (v[k][i], v[k][j]);
                    v[k][i] = cs * a1 - sn * a2;
                    v[k][j] = sn * a1 + cs * a2;
                }
            }
        }
    }
    v
}

/// 0.11.7: A z = λ B z when B, the small problem's positive matrix, has lost rank: the subspace's
/// vectors became dependent (many shapes asked of a problem with fewer: a frame's geometric
/// stiffness acts only through members carrying axial force). Solved on the range of B
/// (B = V D Vᵀ, the directions with D above round-off kept, z = V D^(−1/2) w); the missing values
/// are `pad` with zero vectors, so they are never taken as answers.
fn general_eigen_on_range(a: &[Vec<f64>], b: &[Vec<f64>], pad: f64) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let p = a.len();
    let mut d = b.to_vec();
    let v = jacobi(&mut d);
    let dmax = (0..p).map(|i| d[i][i]).fold(0.0f64, f64::max);
    let keep: Vec<usize> = (0..p).filter(|&i| d[i][i] > 1e-10 * dmax).collect();
    let k = keep.len();
    if k == 0 {
        return Err("The solve lost its way (a matrix that should be positive is not); try a finer mesh or check the densities.".into());
    }
    // T = V_k D_k^(−1/2) (p × k); C = Tᵀ A T.
    let t: Vec<Vec<f64>> = (0..p).map(|r| keep.iter().map(|&i| v[r][i] / d[i][i].sqrt()).collect()).collect();
    let at: Vec<Vec<f64>> = (0..p).map(|r| (0..k).map(|c| (0..p).map(|m| a[r][m] * t[m][c]).sum()).collect()).collect();
    let mut c: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| (0..p).map(|r| t[r][i] * at[r][j]).sum()).collect()).collect();
    for i in 0..k {
        for j in 0..i {
            let x = (c[i][j] + c[j][i]) / 2.0;
            c[i][j] = x;
            c[j][i] = x;
        }
    }
    let w = jacobi(&mut c);
    let mut idx: Vec<usize> = (0..k).collect();
    idx.sort_by(|&i, &j| c[i][i].total_cmp(&c[j][j]));
    let found: Vec<(f64, Vec<f64>)> = idx.iter().map(|&i| (c[i][i], (0..p).map(|r| (0..k).map(|m| t[r][m] * w[m][i]).sum()).collect())).collect();
    let pads = (0..p - k).map(|_| (pad, vec![0.0; p]));
    let all: Vec<(f64, Vec<f64>)> = if pad < 0.0 { pads.chain(found).collect() } else { found.into_iter().chain(pads).collect() };
    let vals = all.iter().map(|x| x.0).collect();
    let q = (0..p).map(|r| all.iter().map(|x| x.1[r]).collect()).collect();
    Ok((vals, q))
}

#[cfg(test)]
mod tests {

    /// 0.10.14 (the standards review FEA-03): each mode says how well it satisfies its equation.
    /// Three springs in a row with unit masses: the residuals are at round-off, so no warning;
    /// a solve that ran to the iteration limit, or a poor residual, gives one.
    #[test]
    fn modes_report_their_residual_and_whether_they_settled() {
        let mut k = System::new(3);
        for (i, j, v) in [(0, 0, 2.0), (0, 1, -1.0), (1, 0, -1.0), (1, 1, 2.0), (1, 2, -1.0), (2, 1, -1.0), (2, 2, 1.0)] {
            k.k.push((i, j, v));
        }
        let m: Vec<(usize, usize, f64)> = (0..3).map(|i| (i, i, 1.0)).collect();
        let (modes, iters) = lowest(&k, &m, &[false; 3], 2).unwrap();
        assert!(iters < MAX_ITERS);
        for md in &modes {
            assert!(md.residual < 1e-10, "{}", md.residual);
            assert!((md.residual - residual(&k, &m, &[false; 3], md.lambda, &md.shape)).abs() < 1e-15);
        }
        let res: Vec<f64> = modes.iter().map(|m| m.residual).collect();
        assert!(note("natural frequencies", iters, &res).is_none());
        assert!(note("natural frequencies", MAX_ITERS, &res).unwrap().contains("did not settle"));
        assert!(note("natural frequencies", 10, &[1e-12, 3e-4]).unwrap().contains("Mode 2"));
        // A wrong eigenvalue is seen at once.
        assert!(residual(&k, &m, &[false; 3], modes[0].lambda * 1.1, &modes[0].shape) > 1e-3);
    }

    use super::*;

    #[test]
    fn a_chain_of_masses_and_springs() {
        // n equal masses on n equal springs, the first spring to the ground, the last mass free:
        // ω² = (4k/m) sin²((2j − 1)π / (2(2n + 1))), j = 1..n.
        let (n, k, ms) = (12, 1000.0, 2.0);
        let mut s = System::new(n + 1);
        for i in 0..n {
            s.add(i, i, k);
            s.add(i + 1, i + 1, k);
            s.add(i, i + 1, -k);
            s.add(i + 1, i, -k);
        }
        let mass: Vec<(usize, usize, f64)> = (1..=n).map(|i| (i, i, ms)).collect();
        let mut held = vec![false; n + 1];
        held[0] = true;
        let (modes, _) = lowest(&s, &mass, &held, 4).unwrap();
        for (j, md) in modes.iter().enumerate() {
            let x = (2 * j + 1) as f64 * std::f64::consts::PI / (2.0 * (2 * n + 1) as f64);
            let exact = 4.0 * k / ms * x.sin().powi(2);
            assert!((md.lambda - exact).abs() < 1e-9 * exact, "mode {}: {} vs {exact}", j + 1, md.lambda);
            assert!((md.f - exact.sqrt() / std::f64::consts::TAU).abs() < 1e-9 * md.f);
        }
        // Nothing held: refused with a reason.
        assert!(lowest(&s, &mass, &vec![false; n + 1], 2).unwrap_err().contains("supports"));
    }

    #[test]
    fn a_chain_of_springs_buckles_like_its_eigenvalues() {
        // K = tridiagonal springs, B = I: the buckling factors are K's eigenvalues; with B = −I
        // (everything in tension) there is no buckling at all.
        let (n, k) = (10, 50.0);
        let mut s = System::new(n + 1);
        for i in 0..n {
            s.add(i, i, k);
            s.add(i + 1, i + 1, k);
            s.add(i, i + 1, -k);
            s.add(i + 1, i, -k);
        }
        let mut held = vec![false; n + 1];
        held[0] = true;
        let g: Vec<(usize, usize, f64)> = (1..=n).map(|i| (i, i, -1.0)).collect();
        let (b, _) = buckling(&s, &g, &held, 3).unwrap();
        for (j, (l, _)) in b.iter().enumerate() {
            let x = (2 * j + 1) as f64 * std::f64::consts::PI / (2.0 * (2 * n + 1) as f64);
            let exact = 4.0 * k * x.sin().powi(2);
            assert!((l - exact).abs() < 1e-9 * exact, "factor {}: {l} vs {exact}", j + 1);
        }
        // Half squeezed, half stretched: only the squeezed half can buckle, still positive.
        let g: Vec<(usize, usize, f64)> = (1..=n).map(|i| (i, i, if i % 2 == 0 { -1.0 } else { 1.0 })).collect();
        let (b, _) = buckling(&s, &g, &held, 2).unwrap();
        assert!(b.iter().all(|(l, _)| *l > 0.0) && b[0].0 <= b[1].0);
        let g: Vec<(usize, usize, f64)> = (1..=n).map(|i| (i, i, 1.0)).collect();
        assert!(buckling(&s, &g, &held, 2).unwrap_err().contains("squeezed"));
    }

    #[test]
    fn one_squeezed_member_among_many_pulled_hard_still_buckles() {
        // 0.10.22 (the audit): K = I; one unknown squeezed (λ = 1), n pulled with |μ| from 10 to
        // 40 times larger. With n past the subspace's size the pulled ones filled it and the
        // squeezed one was lost: "no buckling".
        for n in [5, 12, 20, 40, 80] {
            let mut s = System::new(n + 1);
            for i in 0..=n {
                s.add(i, i, 1.0);
            }
            let mut g = vec![(0, 0, -1.0)];
            g.extend((1..=n).map(|i| (i, i, 10.0 + 30.0 * i as f64 / n as f64)));
            let (b, _) = buckling(&s, &g, &vec![false; n + 1], 1).unwrap();
            assert!(!b.is_empty() && (b[0].0 - 1.0).abs() < 1e-9, "{n} pulled: {:?}", b.first().map(|x| x.0));
        }
    }

    #[test]
    fn the_small_eigen_solver_matches_a_known_pair() {
        // A = [[2, 1], [1, 2]], B = I: λ = 1, 3.
        let (v, q) = general_eigen(&[vec![2.0, 1.0], vec![1.0, 2.0]], &[vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
        assert!((v[0] - 1.0).abs() < 1e-14 && (v[1] - 3.0).abs() < 1e-14);
        assert!((q[0][0] + q[1][0]).abs() < 1e-14, "first vector is (1, −1)/√2");
    }
}
