//! Solving a sketch: Newton's method on the constraint equations with the minimum-norm step
//! (Gauss–Newton for an under-determined system: of all the corrections that satisfy the
//! linearised equations, the shortest, so the geometry moves as little as it can from where it
//! was drawn; Nocedal and Wright 2006, §10.3 and §11.1), with a backtracking line search.
//!
//! The Jacobian's rows are factorised in the order the constraints were made (`OrderedQr`): a
//! row in the span of earlier ones is dependent. At the solution a dependent equation that holds
//! is redundant (implied by the others); one that does not is in conflict, and the independent
//! equations it is a combination of are named with it (Light and Gossard 1982: over-defined
//! sketches show as rank deficiency). The degrees of freedom left are the unknowns less the rank;
//! what is still free is read from the null space. Dragging adds the dragged points' targets as
//! least-squares equations solved in the null space of the constraints, so the constraints hold
//! exactly and the point goes as near the pointer as they allow.

use super::cons::Kind;
use super::dual::{Dual, Real};
use super::linalg::OrderedQr;
use super::{Geom, Sketch};
use crate::basics::Vec2;

/// What one equation (one or two rows) stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum EqOf {
    /// An arc's ends held at one radius.
    Arc(usize),
    Con(usize),
}

/// The result of the last solve.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub converged: bool,
    pub iterations: usize,
    /// The largest residual of the independent equations at each iteration.
    pub history: Vec<f64>,
    pub unknowns: usize,
    pub rank: usize,
    /// Degrees of freedom left: unknowns − rank.
    pub dof: usize,
    /// Constraints that cannot be met with the others (indices into `cons`).
    pub failing: Vec<usize>,
    /// Each failing constraint with the ones it conflicts with.
    pub conflicts: Vec<(usize, Vec<usize>)>,
    /// Constraints implied by the others, each with the ones that imply it.
    pub redundant: Vec<usize>,
    pub implied_by: Vec<(usize, Vec<usize>)>,
    /// How free each variable is (by variable index; 0 fixed, up to 1).
    pub freedom: Vec<f64>,
}

struct System {
    cols: Vec<usize>,
    col_of: Vec<Option<usize>>,
    eqs: Vec<EqOf>,
}

impl Sketch {
    fn system(&self) -> System {
        let mut used = vec![false; self.vars.len()];
        for (_, c) in self.alive() {
            for p in c.geom.points() {
                used[self.points[p]] = true;
                used[self.points[p] + 1] = true;
            }
            for s in c.geom.scalars() {
                used[self.scalars[s]] = true;
            }
        }
        for &p in &self.ground {
            used[self.points[p]] = false;
            used[self.points[p] + 1] = false;
        }
        let cols: Vec<usize> = (0..self.vars.len()).filter(|&i| used[i]).collect();
        let mut col_of = vec![None; self.vars.len()];
        for (k, &i) in cols.iter().enumerate() {
            col_of[i] = Some(k);
        }
        let mut eqs: Vec<EqOf> = self.alive().filter(|(_, c)| matches!(c.geom, Geom::Arc { .. })).map(|(i, _)| EqOf::Arc(i)).collect();
        eqs.extend(self.cons.iter().enumerate().filter(|(_, k)| k.alive && !k.driven).map(|(i, _)| EqOf::Con(i)));
        System { cols, col_of, eqs }
    }

    fn eq_vars(&self, e: EqOf) -> Vec<usize> {
        match e {
            EqOf::Arc(c) => {
                let Geom::Arc { c, s, e } = self.curves[c].geom else { return vec![] };
                [c, s, e].iter().flat_map(|&p| [self.points[p], self.points[p] + 1]).collect()
            }
            EqOf::Con(i) => self.cons[i].kind.vars(self),
        }
    }

    fn eq_eval<T: Real>(&self, e: EqOf, g: &dyn Fn(usize) -> T, scale: f64, out: &mut Vec<T>) {
        match e {
            EqOf::Arc(c) => {
                let Geom::Arc { c, s, e } = self.curves[c].geom else { return };
                let p = |i: usize| (g(self.points[i]), g(self.points[i] + 1));
                let (c, s, e) = (p(c), p(s), p(e));
                let d = |a: (T, T)| ((a.0 - c.0) * (a.0 - c.0) + (a.1 - c.1) * (a.1 - c.1)).sqrt();
                out.push(d(e) - d(s));
            }
            EqOf::Con(i) => self.cons[i].kind.residual(self, g, scale, out),
        }
    }

    /// Residuals and Jacobian rows (over the system's columns), and for each row its equation.
    fn linearise(&self, sys: &System, scale: f64) -> (Vec<f64>, Vec<Vec<f64>>, Vec<usize>) {
        let (mut r, mut jac, mut of) = (vec![], vec![], vec![]);
        let n = sys.cols.len();
        for (k, &e) in sys.eqs.iter().enumerate() {
            let mut val: Vec<f64> = vec![];
            self.eq_eval(e, &|v| self.vars[v], scale, &mut val);
            let start = jac.len();
            for &x in &val {
                r.push(x);
                jac.push(vec![0.0; n]);
                of.push(k);
            }
            for v in self.eq_vars(e) {
                let Some(col) = sys.col_of[v] else { continue };
                let mut d: Vec<Dual> = vec![];
                self.eq_eval(e, &|w| Dual { v: self.vars[w], d: if w == v { 1.0 } else { 0.0 } }, scale, &mut d);
                for (row, x) in d.iter().enumerate() {
                    jac[start + row][col] = if x.d.is_finite() { x.d } else { 0.0 };
                }
            }
        }
        (r, jac, of)
    }

    /// Solves the sketch where it stands.
    pub fn solve(&mut self) -> Report {
        self.solve_toward(&[])
    }

    /// Newton iterations on the constraint equations from where the sketch is: least-change
    /// steps (when `least_change`), else plain minimum-norm ones; whether they converged.
    fn settle(&mut self, sys: &System, scale: f64, target: f64, least_change: bool, history: &mut Vec<f64>) -> bool {
        let base = self.vars.clone();
        self.settle_to(sys, scale, target, least_change, &base, &[], history)
    }

    /// The same, nearest `base0` in the norm weighted by `w` (by variable; empty: all 1): the
    /// steps are taken in variables scaled by √w, where the weighted distance is the plain one.
    #[allow(clippy::too_many_arguments)]
    fn settle_to(&mut self, sys: &System, scale: f64, target: f64, least_change: bool, base0: &[f64], w: &[f64], history: &mut Vec<f64>) -> bool {
        let n = sys.cols.len();
        let rtol = 1e-9;
        let sw: Vec<f64> = sys.cols.iter().map(|&c| w.get(c).map_or(1.0, |x| x.sqrt())).collect();
        let indep_norm = |sk: &Sketch, qr: &OrderedQr| -> f64 {
            let (r, _, _) = sk.linearise(sys, scale);
            qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max)
        };
        for _ in 0..120 {
            let (r, mut jac, _) = self.linearise(sys, scale);
            for row in jac.iter_mut() {
                for (x, s) in row.iter_mut().zip(&sw) {
                    *x /= s;
                }
            }
            let qr = OrderedQr::new(&jac, n, rtol);
            let now = qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max);
            history.push(now);
            // The least-change step (Nocedal and Wright §10.3, for min |x − x₀|² subject to the
            // equations): of the corrections that satisfy the linearised equations, the one that
            // ends nearest where the solve began. Its fixed points are the solutions nearest x₀.
            let unscale = |mut d: Vec<f64>| {
                for (x, s) in d.iter_mut().zip(&sw) {
                    *x /= s;
                }
                d
            };
            let mut dx = if least_change {
                // Sequential quadratic programming on min ½|y − y₀|² subject to the equations
                // (Nocedal and Wright §18.1, the null-space method of §16.2): the step solves the
                // linearised equations and minimises the quadratic model whose Hessian is
                // I + Σλᵢ∇²cᵢ (the equations' curvature, by central differences of their exact
                // gradients), so a large move round a curve converges quadratically too.
                let dev: Vec<f64> = sys.cols.iter().zip(&sw).map(|(&c, s)| (self.vars[c] - base0[c]) * s).collect();
                let lam_ind = qr.multipliers(&dev.iter().map(|d| -d).collect::<Vec<f64>>());
                let mut lam = vec![0.0; r.len()];
                for (k, &i) in qr.indep.iter().enumerate() {
                    lam[i] = lam_ind[k];
                }
                let dy_r = qr.min_norm(&qr.indep.iter().map(|&i| -r[i]).collect::<Vec<f64>>());
                let ns = qr.null_space();
                let gn = || {
                    let back: Vec<f64> = dev.iter().map(|d| -d).collect();
                    let rhs: Vec<f64> = qr.indep.iter().map(|&i| -r[i] - jac[i].iter().zip(&back).map(|(a, b)| a * b).sum::<f64>()).collect();
                    let mut dy = qr.min_norm(&rhs);
                    for (d, b) in dy.iter_mut().zip(&back) {
                        *d += b;
                    }
                    dy
                };
                let dy = if ns.is_empty() {
                    dy_r.clone()
                } else {
                    let hx = 1e-6 * scale;
                    let grad = |sk: &mut Sketch, col: usize, by: f64| -> Vec<f64> {
                        let v = sys.cols[col];
                        let keep = sk.vars[v];
                        sk.vars[v] = keep + by;
                        let (_, j2, _) = sk.linearise(sys, scale);
                        sk.vars[v] = keep;
                        (0..n).map(|c| j2.iter().zip(&lam).map(|(row, l)| row[c] * l).sum::<f64>() / sw[c]).collect()
                    };
                    let mut hm = vec![vec![0.0; n]; n];
                    if lam.iter().any(|l| *l != 0.0) {
                        for j in 0..n {
                            let (gp, gm) = (grad(self, j, hx), grad(self, j, -hx));
                            for i in 0..n {
                                hm[i][j] = (gp[i] - gm[i]) / (2.0 * hx) / sw[j];
                            }
                        }
                    }
                    for i in 0..n {
                        for j in 0..i {
                            let a = 0.5 * (hm[i][j] + hm[j][i]);
                            hm[i][j] = a;
                            hm[j][i] = a;
                        }
                        hm[i][i] += 1.0;
                    }
                    let hv = |v: &[f64]| -> Vec<f64> { hm.iter().map(|row| row.iter().zip(v).map(|(a, b)| a * b).sum()).collect() };
                    let hdr = hv(&dy_r);
                    let g: Vec<f64> = dev.iter().zip(&hdr).map(|(a, b)| a + b).collect();
                    let hn: Vec<Vec<f64>> = ns.iter().map(|z| hv(z)).collect();
                    let a: Vec<Vec<f64>> = ns.iter().map(|zi| hn.iter().map(|hz| zi.iter().zip(hz).map(|(p, q)| p * q).sum()).collect()).collect();
                    let b: Vec<f64> = ns.iter().map(|zi| -zi.iter().zip(&g).map(|(p, q)| p * q).sum::<f64>()).collect();
                    let pd = (0..a.len()).all(|i| a[i][i] > 0.0);
                    match super::linalg::solve_dense(a, b).filter(|_| pd) {
                        Some(z) => {
                            let mut dy = dy_r.clone();
                            for (zk, v) in z.iter().zip(&ns) {
                                for (d, vi) in dy.iter_mut().zip(v) {
                                    *d += zk * vi;
                                }
                            }
                            dy
                        }
                        None => gn(),
                    }
                };
                unscale(dy)
            } else {
                unscale(qr.min_norm(&qr.indep.iter().map(|&i| -r[i]).collect::<Vec<f64>>()))
            };
            let step = dx.iter().map(|x| x.abs()).fold(0.0, f64::max);
            if now <= target && (step <= 1e-10 * scale || !least_change) {
                return true;
            }
            if least_change {
                // A least-change step may leave the equations for a while (a large move round a
                // curve): it is brought back onto them by plain Newton steps, and kept if the
                // sketch then lies nearer where it began (or, not yet solved, if it solves).
                let dist = |sk: &Sketch| sys.cols.iter().map(|&c| w.get(c).copied().unwrap_or(1.0) * (sk.vars[c] - base0[c]).powi(2)).sum::<f64>();
                let start = self.vars.clone();
                let (d0, solved) = (dist(self), now <= target);
                let mut alpha = 1.0;
                let mut kept = false;
                for _ in 0..20 {
                    for (k, &col) in sys.cols.iter().enumerate() {
                        self.vars[col] = start[col] + alpha * dx[k];
                    }
                    let mut h = vec![];
                    if self.settle_to(sys, scale, target, false, base0, w, &mut h) && (!solved || dist(self) < d0 * (1.0 - 1e-15)) {
                        kept = true;
                        break;
                    }
                    alpha *= 0.5;
                }
                if kept {
                    continue;
                }
                self.vars = start;
                if solved {
                    return true;
                }
            }
            // Backtracking: halve the step until the independent residuals fall (or stay small);
            // a least-change step that will not do falls back to the plain minimum-norm one.
            let start = self.vars.clone();
            let mut ok = false;
            for plain in [false, true] {
                if plain {
                    dx = unscale(qr.min_norm(&qr.indep.iter().map(|&i| -r[i]).collect::<Vec<f64>>()));
                }
                let mut alpha = 1.0;
                for _ in 0..30 {
                    for (k, &col) in sys.cols.iter().enumerate() {
                        self.vars[col] = start[col] + alpha * dx[k];
                    }
                    let next = indep_norm(self, &qr);
                    if next.is_finite() && (next < now || next <= target || (now <= target && next <= 10.0 * target)) {
                        ok = true;
                        break;
                    }
                    alpha *= 0.5;
                }
                if ok && alpha > 1e-8 {
                    break;
                }
                ok = false;
            }
            if !ok {
                self.vars = start;
                return now <= target;
            }
        }
        let (r, jac, _) = self.linearise(sys, scale);
        let qr = OrderedQr::new(&jac, n, rtol);
        qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max) <= target
    }

    /// Solves with points pulled toward targets (a drag): the constraints hold, and the points go
    /// as near their targets as the constraints allow (least squares). Each step moves along the
    /// directions the constraints leave free (their null space) toward the targets, and is then
    /// brought back onto the constraints by Newton's method; it is kept if the points came nearer.
    /// Without a solution the sketch is left as it was.
    pub fn solve_toward(&mut self, targets: &[(usize, Vec2)]) -> Report {
        self.solve_inner(targets, true)
    }

    /// Plain Newton's method with minimum-norm steps from where the sketch is (no pull back
    /// toward the start): the iteration whose residuals `Report::history` records, for the
    /// convergence check.
    pub fn solve_plain(&mut self) -> Report {
        self.solve_inner(&[], false)
    }

    fn solve_inner(&mut self, targets: &[(usize, Vec2)], least_change: bool) -> Report {
        let sys = self.system();
        let n = sys.cols.len();
        let scale = self.size();
        let tol = self.tolerance().linear;
        let target = tol * 1e-3;
        let rtol = 1e-9;
        let x0 = self.vars.clone();
        let mut rep = Report { unknowns: n, ..Report::default() };
        let mut history = vec![];
        let mut converged = self.settle(&sys, scale, target, least_change, &mut history);
        if converged && !targets.is_empty() {
            // The dragged points weigh a million times the rest: the sketch settles nearest the
            // state with them at their targets, so they reach the targets the constraints allow
            // and everything else moves as little as it can. Repeated from where each pass ends,
            // the weighting's own error (a millionth of the rest's motion) goes too.
            let mut w = vec![1.0; self.vars.len()];
            for &(p, _) in targets {
                w[self.points[p]] = 1e6;
                w[self.points[p] + 1] = 1e6;
            }
            for _ in 0..4 {
                let mut base = self.vars.clone();
                for &(p, t) in targets {
                    base[self.points[p]] = t.x;
                    base[self.points[p] + 1] = t.y;
                }
                let before = self.vars.clone();
                if !self.settle_to(&sys, scale, target, true, &base, &w, &mut history) {
                    self.vars = before;
                    break;
                }
                let moved = self.vars.iter().zip(&before).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                if moved <= 1e-12 * scale {
                    break;
                }
            }
            converged = self.settle(&sys, scale, target, false, &mut history);
        }
        rep.history = history;
        rep.iterations = rep.history.len().saturating_sub(1);
        // The state at the end: rank, freedom, redundancy, conflicts.
        let (r, jac, of) = self.linearise(&sys, scale);
        let qr = OrderedQr::new(&jac, n, rtol);
        rep.rank = qr.rank();
        rep.dof = n - rep.rank;
        rep.converged = converged;
        let fr = qr.freedom();
        rep.freedom = vec![0.0; self.vars.len()];
        for (k, &col) in sys.cols.iter().enumerate() {
            rep.freedom[col] = fr[k];
        }
        let con_of = |row: usize| match sys.eqs[of[row]] {
            EqOf::Con(i) => Some(i),
            EqOf::Arc(_) => None,
        };
        // Per constraint: redundant when every row is implied by the others and holds; failing
        // when a row that is implied does not hold.
        let mut dep_rows: Vec<(usize, bool, Vec<usize>)> = vec![];
        for (row, w) in &qr.dep {
            let Some(i) = con_of(*row) else { continue };
            let mut with: Vec<usize> = qr.combination(w, 1e-9).iter().filter_map(|&k| con_of(qr.indep[k])).filter(|&k| k != i).collect();
            with.sort_unstable();
            with.dedup();
            dep_rows.push((*row, r[*row].abs() <= tol && converged, with));
        }
        for (row, holds, with) in &dep_rows {
            let i = con_of(*row).unwrap();
            if !holds {
                if !rep.failing.contains(&i) {
                    rep.failing.push(i);
                    rep.conflicts.push((i, with.clone()));
                }
            } else {
                let rows = (0..r.len()).filter(|&q| con_of(q) == Some(i)).count();
                let deps = dep_rows.iter().filter(|d| con_of(d.0) == Some(i)).count();
                if rows == deps && !rep.redundant.contains(&i) {
                    rep.redundant.push(i);
                    let mut all: Vec<usize> = dep_rows.iter().filter(|d| con_of(d.0) == Some(i)).flat_map(|d| d.2.clone()).collect();
                    all.sort_unstable();
                    all.dedup();
                    rep.implied_by.push((i, all));
                }
            }
        }
        if !converged {
            // No solution: name what is not met there, and leave the sketch as it was.
            for (row, &x) in r.iter().enumerate() {
                if x.abs() > tol {
                    if let Some(i) = con_of(row) {
                        if !rep.failing.contains(&i) {
                            rep.failing.push(i);
                            rep.conflicts.push((i, vec![]));
                        }
                    }
                }
            }
            self.vars = x0;
        }
        // A redundant constraint that is also failing is failing.
        rep.redundant.retain(|i| !rep.failing.contains(i));
        rep.implied_by.retain(|x| !rep.failing.contains(&x.0));
        self.report = rep.clone();
        rep
    }

    /// Whether a point is fixed (by the last solve).
    pub fn point_fixed(&self, p: usize) -> bool {
        if self.ground.contains(&p) {
            return true;
        }
        let v = self.points[p];
        let f = |i: usize| self.report.freedom.get(i).copied().unwrap_or(1.0);
        f(v) < 1e-10 && f(v + 1) < 1e-10
    }
    /// Whether every variable of a curve is fixed.
    pub fn curve_fixed(&self, c: usize) -> bool {
        let g = &self.curves[c].geom;
        g.points().iter().all(|&p| self.point_fixed(p)) && g.scalars().iter().all(|&s| self.report.freedom.get(self.scalars[s]).copied().unwrap_or(1.0) < 1e-10)
    }
    /// The status the window shows.
    pub fn status(&self) -> String {
        let r = &self.report;
        if !r.failing.is_empty() {
            let n = r.failing.len();
            format!("Over-defined: {n} {} cannot be met with the others", if n == 1 { "constraint or dimension" } else { "constraints or dimensions" })
        } else if r.dof == 0 {
            "Fully defined".into()
        } else {
            format!("Under-defined: {} {} still free", r.dof, if r.dof == 1 { "size or position" } else { "sizes and positions" })
        }
    }
    /// Adds a constraint and solves; a constraint the curves cannot take is refused.
    pub fn add_and_solve(&mut self, kind: Kind) -> Result<usize, String> {
        kind.check(self)?;
        let i = self.constrain(kind);
        self.solve();
        Ok(i)
    }
}
