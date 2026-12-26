//! The sparse Cholesky factorisation every positive-definite solve shares (0.11.0, speed):
//! - the lower triangle built straight into compressed columns by a counting sort, repeated
//!   entries summed (no general sort of the triplets);
//! - the ordering and symbolic factorisation kept for the last few patterns seen, so Newton rounds,
//!   load cases and time steps on one mesh order and analyse it once.
//!
//! The numeric factorisation and the triangular solves are faer's (MIT).

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::perm::PermRef;
use faer::sparse::linalg::cholesky::{factorize_symbolic_cholesky, IntranodeLbltRef, LltRef, SymbolicCholesky, SymmetricOrdering};
use faer::sparse::{SparseColMat, SymbolicSparseColMat};
use faer::{Conj, MatMut, Par, Side};
use std::sync::{Arc, Mutex};

/// The lower triangle (row ≥ column) of an m × m matrix from (row, col, value) entries, repeated
/// entries summed; entries above the diagonal are ignored. Rows within a column come out sorted.
pub fn lower_csc(m: usize, entries: impl Iterator<Item = (usize, usize, f64)> + Clone) -> SparseColMat<usize, f64> {
    // Count per column, then place, then sort and merge each column's rows.
    let mut ptr = vec![0usize; m + 1];
    for (i, j, _) in entries.clone() {
        if i >= j {
            ptr[j + 1] += 1;
        }
    }
    for j in 0..m {
        ptr[j + 1] += ptr[j];
    }
    let mut next = ptr.clone();
    let mut rows = vec![0usize; ptr[m]];
    let mut vals = vec![0.0f64; ptr[m]];
    for (i, j, v) in entries {
        if i >= j {
            let p = next[j];
            rows[p] = i;
            vals[p] = v;
            next[j] += 1;
        }
    }
    // Sort and merge each column on its own (in parallel), then close the gaps.
    let mut cols: Vec<(&mut [usize], &mut [f64])> = Vec::with_capacity(m);
    let (mut rs, mut vs) = (rows.as_mut_slice(), vals.as_mut_slice());
    for j in 0..m {
        let len = ptr[j + 1] - ptr[j];
        let (r, rt) = std::mem::take(&mut rs).split_at_mut(len);
        let (v, vt) = std::mem::take(&mut vs).split_at_mut(len);
        cols.push((r, v));
        rs = rt;
        vs = vt;
    }
    use rayon::prelude::*;
    let kept: Vec<usize> = cols
        .into_par_iter()
        .map_init(Vec::new, |scratch: &mut Vec<(usize, f64)>, (r, v)| {
            scratch.clear();
            scratch.extend(r.iter().copied().zip(v.iter().copied()));
            // A stable sort: repeated entries summed in the order given (rounding beside a tie's
            // stiff penalty springs depends on it).
            scratch.sort_by_key(|e| e.0);
            let mut w = 0;
            let mut k = 0;
            while k < scratch.len() {
                let (row, mut val) = scratch[k];
                k += 1;
                while k < scratch.len() && scratch[k].0 == row {
                    val += scratch[k].1;
                    k += 1;
                }
                r[w] = row;
                v[w] = val;
                w += 1;
            }
            w
        })
        .collect();
    let mut out_ptr = vec![0usize; m + 1];
    let mut w = 0;
    for j in 0..m {
        rows.copy_within(ptr[j]..ptr[j] + kept[j], w);
        vals.copy_within(ptr[j]..ptr[j] + kept[j], w);
        w += kept[j];
        out_ptr[j + 1] = w;
    }
    rows.truncate(w);
    vals.truncate(w);
    let sym = SymbolicSparseColMat::new_checked(m, m, out_ptr, None, rows);
    SparseColMat::new(sym, vals)
}

/// The symbolic factorisations of the last few patterns, each with its pattern's fingerprint.
static KEPT: Mutex<Vec<(u64, usize, Arc<SymbolicCholesky<usize>>)>> = Mutex::new(Vec::new());

fn fingerprint(a: &SparseColMat<usize, f64>) -> u64 {
    // FNV-1a over the column pointers and row indices.
    let mut h = 0xcbf29ce484222325u64;
    let s = a.symbolic();
    for &x in s.col_ptr().iter().chain(s.row_idx().iter()) {
        h = (h ^ x as u64).wrapping_mul(0x100000001b3);
    }
    h
}

/// The symbolic factorisation for this pattern (faer's approximate minimum degree ordering):
/// kept from before, or made now.
fn symbolic(a: &SparseColMat<usize, f64>) -> Result<Arc<SymbolicCholesky<usize>>, String> {
    let m = a.nrows();
    let key = fingerprint(a);
    if let Some(s) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == key && e.1 == m) {
        return Ok(s.2.clone());
    }
    let sym = factorize_symbolic_cholesky(a.symbolic(), Side::Lower, SymmetricOrdering::Amd, Default::default()).map_err(|e| format!("Could not order the stiffness matrix: {e:?}"))?;
    let sym = Arc::new(sym);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= 4 {
        kept.remove(0);
    }
    kept.push((key, m, sym.clone()));
    Ok(sym)
}

/// A factor's memory, handed on to the next factorisation.
static SPARE: Mutex<Option<Vec<f64>>> = Mutex::new(None);

/// The largest factor made since the last `peak_reset`, in stored entries (0.11.0, for the
/// memory column of the verification record).
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn peak_reset() {
    PEAK.store(0, std::sync::atomic::Ordering::Relaxed);
}
/// The largest factor's memory, in megabytes.
pub fn peak_mb() -> f64 {
    PEAK.load(std::sync::atomic::Ordering::Relaxed) as f64 * 8.0 / 1e6
}

/// Give back the memory kept for the next factorisation (at the end of an analysis, so an idle
/// program holds none).
pub fn release() {
    *SPARE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A numeric Cholesky factorisation L Lᵀ of a positive-definite matrix given by its lower triangle.
pub struct Chol {
    sym: Arc<SymbolicCholesky<usize>>,
    vals: Vec<f64>,
}

impl Chol {
    /// None when the matrix is not positive definite.
    pub fn new(a: &SparseColMat<usize, f64>) -> Result<Option<Chol>, String> {
        let sym = symbolic(a)?;
        PEAK.fetch_max(sym.len_val(), std::sync::atomic::Ordering::Relaxed);
        // The last factor's memory, when it is large enough: fresh pages cost the system more than
        // the factorisation's own work on large models (0.11.0).
        let mut vals = SPARE.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|v: &Vec<f64>| v.capacity() >= sym.len_val()).unwrap_or_default();
        vals.clear();
        vals.resize(sym.len_val(), 0.0);
        let par = faer::get_global_parallelism();
        let mut buf = MemBuffer::try_new(sym.factorize_numeric_llt_scratch::<f64>(par, Default::default())).map_err(|_| "Not enough memory to factorise the stiffness matrix.".to_string())?;
        let ok = sym.factorize_numeric_llt::<f64>(&mut vals, a.as_ref(), Side::Lower, Default::default(), par, MemStack::new(&mut buf), Default::default()).is_ok();
        Ok(ok.then_some(Chol { sym, vals }))
    }
    /// Solve in place for every column of `b`.
    pub fn solve(&self, b: MatMut<'_, f64>) {
        let par = Par::Seq;
        let mut buf = MemBuffer::new(self.sym.solve_in_place_scratch::<f64>(b.ncols(), par));
        LltRef::new(&self.sym, &self.vals).solve_in_place_with_conj(Conj::No, b, par, MemStack::new(&mut buf));
    }
    /// Stored entries of the factor (for the solver report).
    pub fn fill(&self) -> usize {
        self.vals.len()
    }
}

/// A symmetric indefinite factorisation P L B Lᵀ Pᵀ (Bunch–Kaufman pivoting within each block of
/// the factor, faer's), for a tangent past a limit point (0.11.0): the same ordering and storage as
/// the Cholesky factor, where a general LU needed several times the work. Its pivoting stays within
/// blocks, so callers check the answer's residual and fall back to LU when it is poor.
pub struct Indef {
    sym: Arc<SymbolicCholesky<usize>>,
    vals: Vec<f64>,
    sub: Vec<f64>,
    fwd: Vec<usize>,
    inv: Vec<usize>,
}

impl Indef {
    pub fn new(a: &SparseColMat<usize, f64>) -> Result<Indef, String> {
        let sym = symbolic(a)?;
        PEAK.fetch_max(sym.len_val(), std::sync::atomic::Ordering::Relaxed);
        let m = a.nrows();
        let (mut vals, mut sub, mut fwd, mut inv) = (vec![0.0; sym.len_val()], vec![0.0; m], vec![0usize; m], vec![0usize; m]);
        let par = faer::get_global_parallelism();
        let mut buf = MemBuffer::try_new(sym.factorize_numeric_intranode_lblt_scratch::<f64>(par, Default::default())).map_err(|_| "Not enough memory to factorise the stiffness matrix.".to_string())?;
        sym.factorize_numeric_intranode_lblt::<f64>(&mut vals, &mut sub, &mut fwd, &mut inv, a.as_ref(), Side::Lower, par, MemStack::new(&mut buf), Default::default());
        Ok(Indef { sym, vals, sub, fwd, inv })
    }
    pub fn solve(&self, b: MatMut<'_, f64>) {
        let par = Par::Seq;
        let mut buf = MemBuffer::new(self.sym.solve_in_place_scratch::<f64>(b.ncols(), par));
        let perm = PermRef::new_checked(&self.fwd, &self.inv, self.fwd.len());
        IntranodeLbltRef::new(&self.sym, &self.vals, &self.sub, perm).solve_in_place_with_conj(Conj::No, b, par, MemStack::new(&mut buf));
    }
}

/// y = A x for a symmetric matrix given by its lower triangle.
pub fn sym_mul(a: &SparseColMat<usize, f64>, x: &[f64]) -> Vec<f64> {
    let (ptr, rows, vals) = (a.symbolic().col_ptr(), a.symbolic().row_idx(), a.val());
    let mut y = vec![0.0; x.len()];
    for j in 0..x.len() {
        for p in ptr[j]..ptr[j + 1] {
            let i = rows[p];
            y[i] += vals[p] * x[j];
            if i != j {
                y[j] += vals[p] * x[i];
            }
        }
    }
    y
}

impl Drop for Chol {
    fn drop(&mut self) {
        let v = std::mem::take(&mut self.vals);
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        if spare.as_ref().is_none_or(|s| s.capacity() < v.capacity()) {
            *spare = Some(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3D grid of points, each tied to its six neighbours, solved; then a second matrix of the
    /// same pattern reuses the kept ordering and still solves.
    #[test]
    fn a_grid_solves_and_its_pattern_is_kept() {
        let n = 20;
        let id = |i: usize, j: usize, k: usize| (i * n + j) * n + k;
        let entries = |d: f64| {
            let mut e = vec![];
            for i in 0..n {
                for j in 0..n {
                    for k in 0..n {
                        // Repeated diagonal entries, to be summed.
                        e.push((id(i, j, k), id(i, j, k), 3.0 + d));
                        e.push((id(i, j, k), id(i, j, k), 3.0));
                        for (c, ok) in [(i.wrapping_sub(1), j, k), (i, j.wrapping_sub(1), k), (i, j, k.wrapping_sub(1))].into_iter().zip([i > 0, j > 0, k > 0]) {
                            if ok {
                                e.push((id(i, j, k), id(c.0, c.1, c.2), -1.0));
                                // The upper twin, left out.
                                e.push((id(c.0, c.1, c.2), id(i, j, k), -1.0));
                            }
                        }
                    }
                }
            }
            e
        };
        let m = n * n * n;
        for d in [0.1, 0.7] {
            let e = entries(d);
            let a = lower_csc(m, e.iter().copied());
            let c = Chol::new(&a).unwrap().unwrap();
            let mut b = faer::Mat::<f64>::from_fn(m, 1, |i, _| (i % 7) as f64);
            c.solve(b.as_mut());
            // K x against the load, from the entries themselves (the lower ones and their twins).
            let mut kx = vec![0.0; m];
            for &(r, s, v) in &e {
                kx[r] += v * b[(s, 0)];
            }
            let r = (0..m).map(|i| (kx[i] - (i % 7) as f64).abs()).fold(0.0, f64::max);
            assert!(r < 1e-10, "{r}");
        }
        // Both matrices have one pattern, so one kept ordering; another pattern has another.
        let (a1, a2) = (lower_csc(m, entries(0.1).into_iter()), lower_csc(m, entries(0.7).into_iter()));
        assert_eq!(fingerprint(&a1), fingerprint(&a2));
        let mut fewer = entries(0.1);
        fewer.retain(|e| !(e.0 == 1 && e.1 == 0));
        assert_ne!(fingerprint(&a1), fingerprint(&lower_csc(m, fewer.into_iter())));
    }

    /// An indefinite system (a grid whose diagonal is too weak for its ties): no Cholesky factor,
    /// and the indefinite factorisation solves it.
    #[test]
    fn an_indefinite_grid_solves() {
        let n = 12;
        let id = |i: usize, j: usize, k: usize| (i * n + j) * n + k;
        let mut e = vec![];
        for i in 0..n {
            for j in 0..n {
                for k in 0..n {
                    e.push((id(i, j, k), id(i, j, k), 0.7 + 0.01 * (k as f64)));
                    if i > 0 {
                        e.push((id(i, j, k), id(i - 1, j, k), -1.0));
                    }
                    if j > 0 {
                        e.push((id(i, j, k), id(i, j - 1, k), -1.0));
                    }
                    if k > 0 {
                        e.push((id(i, j, k), id(i, j, k - 1), -1.0));
                    }
                }
            }
        }
        let m = n * n * n;
        let a = lower_csc(m, e.iter().copied());
        assert!(Chol::new(&a).unwrap().is_none());
        let f = Indef::new(&a).unwrap();
        let rhs: Vec<f64> = (0..m).map(|i| ((i * 37) % 11) as f64 - 5.0).collect();
        let mut b = faer::Mat::<f64>::from_fn(m, 1, |i, _| rhs[i]);
        f.solve(b.as_mut());
        let x: Vec<f64> = (0..m).map(|i| b[(i, 0)]).collect();
        let kx = sym_mul(&a, &x);
        let r = (0..m).map(|i| (kx[i] - rhs[i]).abs()).fold(0.0, f64::max);
        assert!(r < 1e-8, "{r}");
    }

    /// 0.11.0's release tests: a test that failed while holding the kept orderings poisoned the
    /// lock, and every later solve in the program failed with it. A panic there now breaks nothing.
    #[test]
    fn a_panic_holding_the_kept_orderings_breaks_no_later_solve() {
        let _ = std::thread::spawn(|| {
            let _held = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            let _spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
            panic!("on purpose, holding both locks");
        })
        .join();
        assert!(KEPT.is_poisoned() && SPARE.is_poisoned());
        let a = lower_csc(3, [(0, 0, 4.0), (1, 0, -1.0), (1, 1, 4.0), (2, 1, -1.0), (2, 2, 4.0)].into_iter());
        let c = Chol::new(&a).unwrap().unwrap();
        let mut b = faer::Mat::<f64>::from_fn(3, 1, |_, _| 1.0);
        c.solve(b.as_mut());
        // 4x − y = 1, −x + 4y − z = 1, −y + 4z = 1: x = z = 5/14, y = 3/7.
        assert!((b[(0, 0)] - 5.0 / 14.0).abs() < 1e-14 && (b[(1, 0)] - 3.0 / 7.0).abs() < 1e-14);
        drop(c);
        release();
    }
}
