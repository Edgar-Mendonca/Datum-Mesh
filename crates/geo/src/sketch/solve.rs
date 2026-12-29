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
use super::linalg::{min_norm_lsq, OrderedQr};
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

    /// Solves with points pulled toward targets (a drag): the constraints hold, and each point
    /// goes as near its target as they allow. Without a solution the sketch is left as it was.
    pub fn solve_toward(&mut self, targets: &[(usize, Vec2)]) -> Report {
        let sys = self.system();
        let n = sys.cols.len();
        let scale = self.size();
        let tol = self.tolerance().linear;
        let target = tol * 1e-3;
        let rtol = 1e-9;
        let x0 = self.vars.clone();
        let mut rep = Report { unknowns: n, ..Report::default() };
        let indep_norm = |sk: &Sketch, qr: &OrderedQr| -> f64 {
            let (r, _, _) = sk.linearise(&sys, scale);
            qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max)
        };
        let mut converged = false;
        let base0 = self.vars.clone();
        for it in 0..120 {
            let (r, jac, _of) = self.linearise(&sys, scale);
            let qr = OrderedQr::new(&jac, n, rtol);
            let now = qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max);
            rep.history.push(now);
            // The least-change step (Nocedal and Wright §10.3, for min |x − x₀|² subject to the
            // equations): of the corrections that satisfy the linearised equations, the one that
            // ends nearest where the solve began. Its fixed points are the solutions nearest x₀.
            let back: Vec<f64> = sys.cols.iter().map(|&c| base0[c] - self.vars[c]).collect();
            let rhs: Vec<f64> = qr.indep.iter().map(|&i| -r[i] - jac[i].iter().zip(&back).map(|(a, b)| a * b).sum::<f64>()).collect();
            let mut dx = qr.min_norm(&rhs);
            for (d, b) in dx.iter_mut().zip(&back) {
                *d += b;
            }
            if !targets.is_empty() {
                // The targets as least squares in the null space of the constraints.
                let ns = qr.null_space();
                let mut a = vec![];
                let mut b = vec![];
                for &(p, t) in targets {
                    let q = self.pt(p);
                    for (axis, want) in [(0usize, t.x), (1, t.y)] {
                        let Some(col) = sys.col_of[self.points[p] + axis] else { continue };
                        a.push(ns.iter().map(|z| z[col]).collect::<Vec<f64>>());
                        let cur = if axis == 0 { q.x } else { q.y };
                        b.push(want - cur - dx[col]);
                    }
                }
                if !ns.is_empty() && !a.is_empty() {
                    let z = min_norm_lsq(&a, &b);
                    for (zk, v) in z.iter().zip(&ns) {
                        for (d, vi) in dx.iter_mut().zip(v) {
                            *d += zk * vi;
                        }
                    }
                }
            }
            let step = dx.iter().map(|x| x.abs()).fold(0.0, f64::max);
            rep.iterations = it;
            if now <= target && step <= 1e-10 * scale {
                converged = true;
                break;
            }
            // Backtracking: halve the step until the independent residuals fall (or stay small);
            // a least-change step that will not do falls back to the plain minimum-norm one.
            let start = self.vars.clone();
            let mut ok = false;
            for plain in [false, true] {
                if plain {
                    dx = qr.min_norm(&qr.indep.iter().map(|&i| -r[i]).collect::<Vec<f64>>());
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
                converged = now <= target;
                break;
            }
        }
        if !converged {
            let (r, jac, _) = self.linearise(&sys, scale);
            let qr = OrderedQr::new(&jac, n, rtol);
            converged = qr.indep.iter().map(|&i| r[i].abs()).fold(0.0, f64::max) <= target;
        }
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
