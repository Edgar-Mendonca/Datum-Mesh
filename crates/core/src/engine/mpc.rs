//! Linear constraints between unknowns (0.11.1: couplings of reference points), enforced exactly
//! by elimination (Bathe, *Finite Element Procedures*, §4.2.2; Hughes, *The Finite Element
//! Method*, §1.13 on constraints): each row Σ c_j d_j = b makes one unknown, its slave, a
//! combination of the others, d = T q + d0, and the system solved is Tᵀ K T q = Tᵀ (f − K d0),
//! still symmetric and positive definite, so the shared Cholesky solves it. Reactions at held
//! unknowns are Tᵀ (K d − f) there; masses and dampers reduce the same way (Tᵀ M T).
//!
//! Rows are taken in order. Each is first written in the unknowns that are not slaves already
//! (earlier slaves substituted); its slave is the unknown it prefers if that one is free (not
//! held) and carries a fair share of the row, else its largest free coefficient (pivoting, so the
//! elimination stays well conditioned). Held unknowns stay in the expressions as masters, so
//! their reactions take the constraint forces. A row left with only held unknowns is redundant
//! when their values satisfy it (dropped, counted) and contradictory otherwise (refused).

use crate::sparse::System;
use std::collections::HashMap;

/// One constraint Σ c_j d_j = b, with the unknown it would rather make its slave.
#[derive(Clone, Debug)]
pub struct Row {
    pub terms: Vec<(usize, f64)>,
    pub b: f64,
    pub prefer: Option<usize>,
}

/// The constraints solved for their slaves: d_s = Σ t_j d_j + g for every slave s.
#[derive(Clone, Debug, Default)]
pub struct Elim {
    pub n: usize,
    slaves: HashMap<usize, (Vec<(usize, f64)>, f64)>,
    /// Rows that said nothing new (redundant), dropped.
    pub redundant: usize,
}

fn merge(terms: impl IntoIterator<Item = (usize, f64)>) -> Vec<(usize, f64)> {
    let mut acc: HashMap<usize, f64> = HashMap::new();
    for (j, c) in terms {
        *acc.entry(j).or_insert(0.0) += c;
    }
    let mut v: Vec<(usize, f64)> = acc.into_iter().filter(|(_, c)| *c != 0.0).collect();
    v.sort_unstable_by_key(|x| x.0);
    v
}

impl Elim {
    /// Solve `rows` for their slaves; `held` unknowns stay at `fixed`. An error names a
    /// contradiction (two constraints that cannot both hold).
    pub fn new(n: usize, rows: &[Row], held: &[bool], fixed: &[f64]) -> Result<Elim, String> {
        let mut e = Elim { n, slaves: HashMap::new(), redundant: 0 };
        // Which slaves' expressions use each unknown.
        let mut users: HashMap<usize, Vec<usize>> = HashMap::new();
        for row in rows {
            let scale = row.terms.iter().fold(0.0f64, |a, t| a.max(t.1.abs()));
            if scale == 0.0 {
                continue;
            }
            // The row in free, independent unknowns; the rest to the right-hand side.
            let mut b = row.b;
            let mut size = row.b.abs();
            let mut terms = vec![];
            for &(j, c) in &row.terms {
                if let Some((ex, g)) = e.slaves.get(&j) {
                    terms.extend(ex.iter().map(|&(k, t)| (k, c * t)));
                    b -= c * g;
                    size += (c * g).abs();
                } else {
                    terms.push((j, c));
                }
            }
            // Held unknowns stay in the expressions (their values come in through the solve, and
            // their reactions take the constraint forces back), but are never slaves.
            let all: Vec<(usize, f64)> = merge(terms).into_iter().filter(|t| t.1.abs() > 1e-12 * scale).collect();
            let free: Vec<(usize, f64)> = all.iter().copied().filter(|t| !held[t.0]).collect();
            let big = free.iter().fold(0.0f64, |a, t| a.max(t.1.abs()));
            if free.is_empty() {
                let mut rest = b;
                for &(j, c) in &all {
                    rest -= c * fixed[j];
                    size += (c * fixed[j]).abs();
                }
                if rest.abs() <= 1e-9 * size.max(f64::MIN_POSITIVE) || rest == 0.0 {
                    e.redundant += 1;
                    continue;
                }
                return Err("Two constraints contradict each other: a coupled face is also held or moved by a support in a way the coupling cannot follow. Take the support off the coupled face, or put it on the reference point.".into());
            }
            let s = match row.prefer.and_then(|p| free.iter().find(|t| t.0 == p)) {
                Some(&(p, c)) if c.abs() >= 0.1 * big => p,
                _ => free.iter().fold((usize::MAX, 0.0f64), |a, t| if t.1.abs() > a.1 { (t.0, t.1.abs()) } else { a }).0,
            };
            let cs = free.iter().find(|t| t.0 == s).map(|t| t.1).unwrap_or(1.0);
            let ex: Vec<(usize, f64)> = all.iter().filter(|t| t.0 != s).map(|&(j, c)| (j, -c / cs)).collect();
            let g = b / cs;
            // Earlier slaves that used s now use its expression.
            if let Some(list) = users.remove(&s) {
                for k in list {
                    let Some((old, gk)) = e.slaves.get(&k).cloned() else { continue };
                    let a = old.iter().filter(|t| t.0 == s).map(|t| t.1).sum::<f64>();
                    if a == 0.0 {
                        continue;
                    }
                    let new = merge(old.into_iter().filter(|t| t.0 != s).chain(ex.iter().map(|&(j, c)| (j, a * c))));
                    for &(j, _) in &new {
                        users.entry(j).or_default().push(k);
                    }
                    e.slaves.insert(k, (new, gk + a * g));
                }
            }
            for &(j, _) in &ex {
                users.entry(j).or_default().push(s);
            }
            e.slaves.insert(s, (ex, g));
        }
        Ok(e)
    }

    pub fn is_empty(&self) -> bool {
        self.slaves.is_empty()
    }
    pub fn is_slave(&self, i: usize) -> bool {
        self.slaves.contains_key(&i)
    }
    /// How many slaves the constraints made.
    pub fn count(&self) -> usize {
        self.slaves.len()
    }

    fn of(&self, i: usize) -> std::borrow::Cow<'_, [(usize, f64)]> {
        match self.slaves.get(&i) {
            Some((ex, _)) => std::borrow::Cow::Borrowed(ex.as_slice()),
            None => std::borrow::Cow::Owned(vec![(i, 1.0)]),
        }
    }

    /// The slaves' constant parts d0 (zero elsewhere).
    pub fn d0(&self) -> Vec<f64> {
        let mut d = vec![0.0; self.n];
        for (&s, (_, g)) in &self.slaves {
            d[s] = *g;
        }
        d
    }

    /// Tᵀ K T and Tᵀ (f − K d0) of a lower-stored or full system; the slaves' rows are empty
    /// (hold them, `held`). Refuses when the coupled faces would fill too much of the matrix.
    pub fn reduce(&self, k: &System) -> Result<System, String> {
        let mut out = System { n: k.n, k: Vec::with_capacity(k.k.len()), f: vec![0.0; k.n], half: true, general: false };
        let d0 = self.d0();
        let kd0 = if d0.iter().any(|v| *v != 0.0) { k.mul(&d0) } else { vec![0.0; k.n] };
        let rhs: Vec<f64> = k.f.iter().zip(&kd0).map(|(f, x)| f - x).collect();
        out.f = self.reduce_vec(&rhs);
        const MOST: usize = 60_000_000;
        for &(i, j, v) in &k.k {
            if !self.is_slave(i) && !self.is_slave(j) {
                // (A fully stored entry above the diagonal is the twin of one below it.)
                if i >= j {
                    out.k.push((i, j, v));
                }
                continue;
            }
            if !k.half && i < j {
                continue;
            }
            let (a, b) = (self.of(i), self.of(j));
            for &(p, cp) in a.iter() {
                for &(q, cq) in b.iter() {
                    let w = cp * cq * v;
                    if p >= q {
                        out.k.push((p, q, w));
                    }
                    // The implied twin (j, i) of an off-diagonal entry.
                    if i != j && q >= p {
                        out.k.push((q, p, w));
                    }
                }
            }
            if out.k.len() > MOST {
                return Err("A distributing coupling with springs or masses on a face this large fills too much of the matrix: use a rigid coupling, a smaller face, or a coarser mesh there.".into());
            }
        }
        Ok(out)
    }

    /// Tᵀ M T of entries given in both halves (masses, dampers), both halves kept.
    pub fn reduce_full(&self, m: &[(usize, usize, f64)]) -> Vec<(usize, usize, f64)> {
        let mut out = Vec::with_capacity(m.len());
        for &(i, j, v) in m {
            if !self.is_slave(i) && !self.is_slave(j) {
                out.push((i, j, v));
                continue;
            }
            for &(p, cp) in self.of(i).iter() {
                for &(q, cq) in self.of(j).iter() {
                    out.push((p, q, cp * cq * v));
                }
            }
        }
        out
    }

    /// Tᵀ r.
    pub fn reduce_vec(&self, r: &[f64]) -> Vec<f64> {
        let mut out = r.to_vec();
        for (&s, (ex, _)) in &self.slaves {
            out[s] = 0.0;
            for &(j, c) in ex {
                out[j] += c * r[s];
            }
        }
        out
    }

    /// The slaves' values from the others' (d = T q + d0, in place).
    pub fn expand(&self, d: &mut [f64]) {
        for (&s, (ex, g)) in &self.slaves {
            d[s] = g + ex.iter().map(|&(j, c)| c * d[j]).sum::<f64>();
        }
    }

    /// `held` with every slave held too (its row is empty in the reduced system).
    pub fn held(&self, held: &[bool]) -> Vec<bool> {
        let mut h = held.to_vec();
        for &s in self.slaves.keys() {
            h[s] = true;
        }
        h
    }

    /// Solve K d = f with the constraints and the held unknowns at `fixed`; returns d (slaves
    /// filled in) and the solver's report.
    pub fn solve(&self, k: &System, held: &[bool], fixed: &[f64]) -> Result<(Vec<f64>, crate::sparse::Stats), String> {
        let r = self.reduce(k)?;
        let mut fx = fixed.to_vec();
        for &s in self.slaves.keys() {
            fx[s] = 0.0;
        }
        let (mut d, st) = r.solve(&self.held(held), &fx)?;
        self.expand(&mut d);
        Ok((d, st))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two springs k1 = 1, k2 = 2 to the ground on unknowns 0 and 1, tied d1 = 2 d0, pulled by 1
    /// on unknown 0: d0 = 1 / (k1 + 4 k2) = 1/9, by elimination; Tᵀ(Kd − f) is zero where free.
    #[test]
    fn a_tie_between_two_springs() {
        let mut s = System::lower(2);
        s.add(0, 0, 1.0);
        s.add(1, 1, 2.0);
        s.f[0] = 1.0;
        let rows = [Row { terms: vec![(1, 1.0), (0, -2.0)], b: 0.0, prefer: Some(1) }];
        let e = Elim::new(2, &rows, &[false; 2], &[0.0; 2]).unwrap();
        let (d, _) = e.solve(&s, &[false; 2], &[0.0; 2]).unwrap();
        assert!((d[0] - 1.0 / 9.0).abs() < 1e-14 && (d[1] - 2.0 / 9.0).abs() < 1e-14, "{d:?}");
        // The slave held by a support: its row goes to the other unknown, which is then held.
        let e = Elim::new(2, &rows, &[false, true], &[0.0, 0.5]).unwrap();
        let (d, _) = e.solve(&s, &[false, true], &[0.0, 0.5]).unwrap();
        assert!((d[0] - 0.25).abs() < 1e-14 && (d[1] - 0.5).abs() < 1e-14, "{d:?}");
        // A repeated row is redundant; a contradicting one refused.
        let twice = [rows[0].clone(), rows[0].clone()];
        assert_eq!(Elim::new(2, &twice, &[false; 2], &[0.0; 2]).unwrap().redundant, 1);
        let both = [Row { terms: vec![(0, 1.0)], b: 0.0, prefer: None }, Row { terms: vec![(0, 1.0)], b: 1.0, prefer: None }];
        assert!(Elim::new(2, &both, &[false; 2], &[0.0; 2]).is_err());
    }
}
