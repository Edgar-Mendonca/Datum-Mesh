//! The dense linear algebra the sketch solver needs, written here (the crate depends only on
//! serde): a Householder QR of the Jacobian's rows taken in order, which skips a row that lies in
//! the span of the rows before it (so the rank, the independent equations, the dependent ones and
//! what each dependent one is a combination of all come from one factorisation); the minimum-norm
//! solution of the independent equations; the null space; a symmetric eigensolver (Jacobi) for
//! small pseudo-inverses; and Gaussian elimination with partial pivoting.
//!
//! Golub and Van Loan, *Matrix Computations*, 4th ed. (2013): Householder QR (§5.2), rank
//! deficiency and the minimum-norm solution (§5.5), the cyclic Jacobi method (§8.5). Nocedal and
//! Wright, *Numerical Optimization*, 2nd ed. (2006), §10.2: rank from a QR factorisation.

/// A Householder QR of Aᵀ, where A's rows (the equations) are taken in order: row j is reduced by
/// the reflectors of the independent rows before it, and is dependent when what is left of it is
/// below `rtol` × its length. Aᵀ restricted to the independent rows is Q₁R₁₁.
pub struct OrderedQr {
    pub n: usize,
    /// (first row it acts on, its vector u, 2/uᵀu).
    hh: Vec<(usize, Vec<f64>, f64)>,
    /// R's columns, one per independent row (column j has j + 1 entries).
    r: Vec<Vec<f64>>,
    /// The rows that are independent of those before them, in order.
    pub indep: Vec<usize>,
    /// The dependent rows: (row, its coordinates along the first columns of Q at that point).
    pub dep: Vec<(usize, Vec<f64>)>,
}

impl OrderedQr {
    pub fn new(rows: &[Vec<f64>], n: usize, rtol: f64) -> OrderedQr {
        let mut q = OrderedQr { n, hh: vec![], r: vec![], indep: vec![], dep: vec![] };
        for (j, g) in rows.iter().enumerate() {
            let len = g.iter().map(|x| x * x).sum::<f64>().sqrt();
            let mut v = g.clone();
            q.apply_t(&mut v);
            let k = q.hh.len();
            let tail = v[k..].iter().map(|x| x * x).sum::<f64>().sqrt();
            if k >= n || len == 0.0 || !tail.is_finite() || tail <= rtol * len {
                q.dep.push((j, v[..k].to_vec()));
                continue;
            }
            let alpha = if v[k] > 0.0 { -tail } else { tail };
            let mut u = v[k..].to_vec();
            u[0] -= alpha;
            let uu: f64 = u.iter().map(|x| x * x).sum();
            q.hh.push((k, u, 2.0 / uu));
            let mut col = v[..k].to_vec();
            col.push(alpha);
            q.r.push(col);
            q.indep.push(j);
        }
        q
    }
    pub fn rank(&self) -> usize {
        self.hh.len()
    }
    fn reflect(h: &(usize, Vec<f64>, f64), w: &mut [f64]) {
        let (k, u, beta) = h;
        let s: f64 = u.iter().zip(&w[*k..]).map(|(a, b)| a * b).sum::<f64>() * beta;
        for (wi, ui) in w[*k..].iter_mut().zip(u) {
            *wi -= s * ui;
        }
    }
    /// w ← Qᵀ w.
    pub fn apply_t(&self, w: &mut [f64]) {
        for h in &self.hh {
            Self::reflect(h, w);
        }
    }
    /// w ← Q w.
    pub fn apply(&self, w: &mut [f64]) {
        for h in self.hh.iter().rev() {
            Self::reflect(h, w);
        }
    }
    /// The x of least length with Aᵢx = bᵢ for every independent row i (`b` in their order):
    /// R₁₁ᵀy = b, x = Q₁y.
    pub fn min_norm(&self, b: &[f64]) -> Vec<f64> {
        let k = self.rank();
        let mut y = vec![0.0; self.n];
        for j in 0..k {
            let s: f64 = (0..j).map(|i| self.r[j][i] * y[i]).sum();
            y[j] = (b[j] - s) / self.r[j][j];
        }
        self.apply(&mut y);
        y
    }
    /// Which independent rows (positions in `indep`) a dependent row is a combination of: the
    /// coefficients c with R₁₁c = w (its coordinates), those above `ctol` × |w|.
    pub fn combination(&self, w: &[f64], ctol: f64) -> Vec<usize> {
        let k = w.len();
        let mut c = vec![0.0; k];
        for i in (0..k).rev() {
            let s: f64 = (i + 1..k).map(|j| self.r[j][i] * c[j]).sum();
            c[i] = (w[i] - s) / self.r[i][i];
        }
        // Scale by the length of each independent row's column so the test is unit-free.
        let wn = w.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        (0..k).filter(|&i| (c[i] * self.r[i][i]).abs() > ctol * wn).collect()
    }
    /// The least-squares multipliers λ with Σ λᵢ Aᵢ ≈ g over the independent rows (in their
    /// order): R₁₁λ = (Q₁ᵀg)₁…ₖ.
    pub fn multipliers(&self, g: &[f64]) -> Vec<f64> {
        let k = self.rank();
        let mut c = g.to_vec();
        self.apply_t(&mut c);
        let mut l = vec![0.0; k];
        for i in (0..k).rev() {
            let s: f64 = (i + 1..k).map(|j| self.r[j][i] * l[j]).sum();
            l[i] = (c[i] - s) / self.r[i][i];
        }
        l
    }
    /// The null space of the independent rows: n − rank orthonormal vectors.
    pub fn null_space(&self) -> Vec<Vec<f64>> {
        (self.rank()..self.n)
            .map(|j| {
                let mut e = vec![0.0; self.n];
                e[j] = 1.0;
                self.apply(&mut e);
                e
            })
            .collect()
    }
    /// How free each variable is: 1 − |Q₁ᵀeᵢ|², the squared length of eᵢ's part in the null space
    /// (0: fixed by the equations, 1: untouched by them).
    pub fn freedom(&self) -> Vec<f64> {
        let k = self.rank();
        (0..self.n)
            .map(|i| {
                let mut e = vec![0.0; self.n];
                e[i] = 1.0;
                self.apply_t(&mut e);
                (1.0 - e[..k].iter().map(|x| x * x).sum::<f64>()).max(0.0)
            })
            .collect()
    }
}

/// The eigenvalues and eigenvectors (columns of the returned matrix) of a small symmetric matrix,
/// by cyclic Jacobi rotations.
pub fn sym_eigen(a: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut a: Vec<Vec<f64>> = a.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..100 {
        let off: f64 = (0..n).flat_map(|i| (0..n).filter(move |&j| j != i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let all: f64 = a.iter().flatten().map(|x| x * x).sum();
        if off <= 1e-30 * all.max(1e-300) {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = th.signum().max(0.0) * 2.0 - 1.0;
                let t = t / (th.abs() + (th * th + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (akp, akq) = (row[p], row[q]);
                    row[p] = c * akp - s * akq;
                    row[q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

/// The minimum-norm least-squares solution of A z = b for a short matrix A (s × p, s small):
/// z = Aᵀ(AAᵀ)⁺b, the pseudo-inverse from the eigen-decomposition with eigenvalues below 10⁻¹²
/// of the largest dropped.
pub fn min_norm_lsq(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let s = a.len();
    let p = a.first().map_or(0, |r| r.len());
    let aat: Vec<Vec<f64>> = (0..s).map(|i| (0..s).map(|j| a[i].iter().zip(&a[j]).map(|(x, y)| x * y).sum()).collect()).collect();
    let (lam, v) = sym_eigen(&aat);
    let top = lam.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let mut w = vec![0.0; s];
    for (k, &l) in lam.iter().enumerate() {
        if l.abs() <= 1e-12 * top || l <= 0.0 {
            continue;
        }
        let proj: f64 = (0..s).map(|i| v[i][k] * b[i]).sum::<f64>() / l;
        for i in 0..s {
            w[i] += proj * v[i][k];
        }
    }
    (0..p).map(|j| (0..s).map(|i| a[i][j] * w[i]).sum()).collect()
}

/// Solves A x = b by Gaussian elimination with partial pivoting; `None` when A is singular.
pub fn solve_dense(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            if f != 0.0 {
                for k in c..n {
                    a[r][k] -= f * a[c][k];
                }
                b[r] -= f * b[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_qr_finds_the_rank_and_the_dependent_row() {
        // Rows 0 and 1 independent; row 2 = row 0 + 2·row 1; row 3 independent.
        let rows = vec![vec![1.0, 0.0, 2.0, 0.0], vec![0.0, 1.0, 1.0, 0.0], vec![1.0, 2.0, 4.0, 0.0], vec![0.0, 0.0, 0.0, 3.0]];
        let q = OrderedQr::new(&rows, 4, 1e-12);
        assert_eq!(q.rank(), 3);
        assert_eq!(q.indep, vec![0, 1, 3]);
        assert_eq!(q.dep.len(), 1);
        assert_eq!(q.combination(&q.dep[0].1, 1e-9), vec![0, 1]);
        // The minimum-norm solution satisfies the independent rows and lies in their span.
        let x = q.min_norm(&[1.0, 2.0, 3.0]);
        for (k, &i) in q.indep.iter().enumerate() {
            let ax: f64 = rows[i].iter().zip(&x).map(|(a, b)| a * b).sum();
            assert!((ax - [1.0, 2.0, 3.0][k]).abs() < 1e-14);
        }
        let ns = q.null_space();
        assert_eq!(ns.len(), 1);
        assert!(ns[0].iter().zip(&x).map(|(a, b)| a * b).sum::<f64>().abs() < 1e-14);
        let f = q.freedom();
        assert!(f[3] < 1e-14 && f[0] > 0.1);
    }

    #[test]
    fn eigen_and_pseudo_inverse() {
        let (l, _) = sym_eigen(&[vec![2.0, 1.0], vec![1.0, 2.0]]);
        let mut l = l;
        l.sort_by(f64::total_cmp);
        assert!((l[0] - 1.0).abs() < 1e-14 && (l[1] - 3.0).abs() < 1e-14);
        // A point on a line along (3, 4)/5, asked to go to (1, 1): it goes to the projection 7/5.
        let z = min_norm_lsq(&[vec![0.6], vec![0.8]], &[1.0, 1.0]);
        assert!((z[0] - 1.4).abs() < 1e-14);
        let x = solve_dense(vec![vec![0.0, 2.0], vec![3.0, 1.0]], vec![4.0, 5.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-15 && (x[1] - 2.0).abs() < 1e-15);
    }
}
