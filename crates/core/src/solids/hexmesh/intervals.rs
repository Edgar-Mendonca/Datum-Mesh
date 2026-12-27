//! Interval assignment (0.11.4): the whole number of element sides on every edge, so that each
//! mapped face has equal counts on its opposite sides, edges shared by faces have one count,
//! every link of a sweep has the same number of layers, and counts a user locked are kept
//! (Mitchell, "High fidelity interval assignment", Int. J. Comput. Geom. Appl. 10, 2000; Mitchell,
//! "Simple and fast interval assignment using nonlinear and piecewise linear objectives", 2013).
//!
//! The constraints are linear equations with whole coefficients, Σ cᵢ nᵢ = 0. They are reduced
//! exactly, in rational arithmetic, with the locked counts as constants: an equation that
//! reduces to 0 = c ≠ 0 is a contradiction, refused with the edges it involves named. What is
//! left expresses some counts (pivots) by the free ones. Whether whole free counts can give
//! whole pivots depends only on each free count's remainder after division by the least common
//! denominator of its column, so that is decided exactly by trying every remainder; then the
//! free counts are moved in steps of that denominator to bring every count to at least 1 and as
//! near its target (length over element size) as possible, the objective Σ w |n − n̂| / n̂ (w is
//! 1, and 100 for an edge whose size a user seeded, so seeds win where counts are tied). The
//! last part is a local search: when it cannot bring every count to 1 or more, the solid is
//! refused saying so; it is not a proof that no counts exist.

/// One equation Σ c n = 0 over the variables, with why it holds (for messages).
#[derive(Clone, Debug)]
pub struct Eq {
    pub terms: Vec<(usize, i64)>,
    pub why: String,
}

/// The variables (each with a name, a target and maybe a locked value) and the equations.
#[derive(Clone, Debug, Default)]
pub struct Problem {
    pub names: Vec<String>,
    pub target: Vec<f64>,
    pub lock: Vec<Option<u32>>,
    /// How much each target counts (1; a size a user seeded counts 100 times).
    pub weight: Vec<f64>,
    pub eqs: Vec<Eq>,
}

impl Problem {
    /// A new variable; its index.
    pub fn var(&mut self, name: impl Into<String>, target: f64) -> usize {
        self.names.push(name.into());
        self.target.push(target.max(1.0));
        self.lock.push(None);
        self.weight.push(1.0);
        self.names.len() - 1
    }
    /// Σ lhs = Σ rhs.
    pub fn equal(&mut self, lhs: &[(usize, i64)], rhs: &[(usize, i64)], why: impl Into<String>) {
        let mut terms: Vec<(usize, i64)> = lhs.to_vec();
        terms.extend(rhs.iter().map(|&(v, c)| (v, -c)));
        self.eqs.push(Eq { terms, why: why.into() });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Q {
    n: i128,
    d: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

impl Q {
    fn int(n: i128) -> Q {
        Q { n, d: 1 }
    }
    fn new(n: i128, d: i128) -> Q {
        let g = gcd(n, d);
        let s = if d < 0 { -1 } else { 1 };
        Q { n: s * n / g, d: s * d / g }
    }
    fn zero(self) -> bool {
        self.n == 0
    }
    fn sub(self, o: Q) -> Q {
        Q::new(self.n * o.d - o.n * self.d, self.d * o.d)
    }
    fn mul(self, o: Q) -> Q {
        Q::new(self.n * o.n, self.d * o.d)
    }
    fn div(self, o: Q) -> Q {
        Q::new(self.n * o.d, self.d * o.n)
    }
}

/// The counts, one per variable, or why there are none.
pub fn solve(p: &Problem) -> Result<Vec<u32>, String> {
    let nv = p.names.len();
    let free_col: Vec<usize> = (0..nv).filter(|&v| p.lock[v].is_none()).collect();
    let col_of: Vec<Option<usize>> = (0..nv).map(|v| free_col.iter().position(|&c| c == v)).collect();
    let nc = free_col.len();
    // Rows: coefficients on the unlocked variables = right-hand side, and the equations in them.
    let mut rows: Vec<(Vec<Q>, Q, Vec<usize>)> = vec![];
    for (i, eq) in p.eqs.iter().enumerate() {
        let mut a = vec![Q::int(0); nc];
        let mut rhs = Q::int(0);
        for &(v, c) in &eq.terms {
            match col_of[v] {
                Some(k) => a[k] = Q::new(a[k].n + c as i128 * a[k].d, a[k].d),
                None => rhs = rhs.sub(Q::int(c as i128 * p.lock[v].unwrap_or(0) as i128)),
            }
        }
        rows.push((a, rhs, vec![i]));
    }
    // Reduced row echelon form; pivots in column order.
    let mut pivots: Vec<(usize, usize)> = vec![]; // (row, column)
    let mut r = 0;
    for c in 0..nc {
        let Some(k) = (r..rows.len()).find(|&k| !rows[k].0[c].zero()) else { continue };
        rows.swap(r, k);
        let piv = rows[r].0[c];
        let (a, b, from) = rows[r].clone();
        let a: Vec<Q> = a.iter().map(|x| x.div(piv)).collect();
        let b = b.div(piv);
        rows[r] = (a.clone(), b, from.clone());
        for k in 0..rows.len() {
            if k == r || rows[k].0[c].zero() {
                continue;
            }
            let f = rows[k].0[c];
            for j in 0..nc {
                rows[k].0[j] = rows[k].0[j].sub(f.mul(a[j]));
            }
            rows[k].1 = rows[k].1.sub(f.mul(b));
            for &e in &from {
                if !rows[k].2.contains(&e) {
                    rows[k].2.push(e);
                }
            }
        }
        pivots.push((r, c));
        r += 1;
    }
    let explain = |eqs: &[usize]| -> String {
        let mut locked: Vec<usize> = eqs.iter().flat_map(|&i| p.eqs[i].terms.iter().map(|t| t.0)).filter(|&v| p.lock[v].is_some()).collect();
        locked.sort_unstable();
        locked.dedup();
        let mut why: Vec<&str> = eqs.iter().map(|&i| p.eqs[i].why.as_str()).collect();
        why.sort_unstable();
        why.dedup();
        let l = locked.iter().map(|&v| format!("{} at {}", p.names[v], p.lock[v].unwrap_or(0))).collect::<Vec<_>>().join(", ");
        format!("{}{}", if l.is_empty() { String::new() } else { format!("the counts locked on {l} cannot all hold: ") }, why.join("; "))
    };
    // A row with nothing left but a right-hand side that is not zero: a contradiction.
    for row in &rows[r..] {
        if !row.1.zero() {
            return Err(format!("The edge counts conflict: {}.", explain(&row.2)));
        }
    }
    let piv_col: Vec<usize> = pivots.iter().map(|&(_, c)| c).collect();
    let frees: Vec<usize> = (0..nc).filter(|c| !piv_col.contains(c)).collect();
    // Whole pivots need the right remainders of the free counts: the least common denominator
    // of each free column.
    let lcm = |a: i128, b: i128| a / gcd(a, b) * b;
    let den: Vec<i128> = frees.iter().map(|&f| pivots.iter().fold(1, |d, &(row, _)| lcm(d, rows[row].0[f].d))).collect();
    let rhs_den = pivots.iter().fold(1, |d, &(row, _)| lcm(d, rows[row].1.d));
    let combos: i128 = den.iter().product::<i128>();
    if combos > 4096 {
        return Err("The edge counts are tied in too many ways to be worked out; take some seeds off.".into());
    }
    // A pivot's value at given free values (None when it is not whole).
    let pivot_values = |x: &[i128]| -> Option<Vec<i128>> {
        let mut out = vec![];
        for &(row, _) in &pivots {
            let mut s = rows[row].1;
            for (fi, &f) in frees.iter().enumerate() {
                s = s.sub(rows[row].0[f].mul(Q::int(x[fi])));
            }
            if s.d != 1 {
                return None;
            }
            out.push(s.n);
        }
        Some(out)
    };
    let full = |x: &[i128], piv: &[i128]| -> Vec<i128> {
        let mut v = vec![0i128; nv];
        for var in 0..nv {
            v[var] = match col_of[var] {
                None => p.lock[var].unwrap_or(0) as i128,
                Some(c) => match frees.iter().position(|&f| f == c) {
                    Some(fi) => x[fi],
                    None => piv[piv_col.iter().position(|&pc| pc == c).unwrap_or(0)],
                },
            };
        }
        v
    };
    let cost = |v: &[i128]| -> f64 {
        let mut s = 0.0;
        for (var, &x) in v.iter().enumerate() {
            let t = p.target[var];
            s += p.weight[var] * (x as f64 - t).abs() / t;
            if x < 1 {
                s += 1e6 * (1 - x) as f64;
            }
        }
        s
    };
    let target_of_free: Vec<f64> = frees.iter().map(|&f| p.target[free_col[f]]).collect();
    let mut best: Option<(f64, Vec<i128>)> = None;
    let mut whole = false;
    let mut res = vec![0i128; frees.len()];
    for combo in 0..combos {
        let mut c = combo;
        for (fi, d) in den.iter().enumerate() {
            res[fi] = c % d;
            c /= d;
        }
        // Start near the targets with these remainders.
        let mut x: Vec<i128> = (0..frees.len())
            .map(|fi| {
                let d = den[fi];
                let t = target_of_free[fi].round() as i128;
                let base = t - (t - res[fi]).rem_euclid(d);
                if base < 1 { base + d * ((1 - base + d - 1) / d) } else { base }
            })
            .collect();
        let Some(piv) = pivot_values(&x) else { continue };
        whole = true;
        let mut cur = cost(&full(&x, &piv));
        // Local search: one free count up or down a step at a time while the cost falls.
        let mut moved = true;
        let mut rounds = 0;
        while moved && rounds < 10_000 {
            moved = false;
            rounds += 1;
            for fi in 0..frees.len() {
                for dir in [1i128, -1] {
                    for mult in [1i128, 2, 4, 8, 16] {
                        let mut y = x.clone();
                        y[fi] += dir * den[fi] * mult;
                        if y[fi] < 1 {
                            continue;
                        }
                        if let Some(pv) = pivot_values(&y) {
                            let c2 = cost(&full(&y, &pv));
                            if c2 < cur - 1e-12 {
                                x = y;
                                cur = c2;
                                moved = true;
                                break;
                            }
                        }
                    }
                    if moved {
                        break;
                    }
                }
            }
        }
        let v = full(&x, &pivot_values(&x).unwrap_or_default());
        if best.as_ref().is_none_or(|b| cur < b.0) {
            best = Some((cur, v));
        }
    }
    let _ = rhs_den;
    if !whole {
        // No remainders give whole counts: name the equations with fractions left in them.
        let mut eqs: Vec<usize> = vec![];
        for &(row, _) in &pivots {
            if rows[row].1.d != 1 || rows[row].0.iter().any(|q| q.d != 1) {
                eqs.extend(&rows[row].2);
            }
        }
        eqs.sort_unstable();
        eqs.dedup();
        return Err(format!("No whole numbers of elements fit the edges: {}.", explain(&eqs)));
    }
    let (_, v) = best.ok_or("The edge counts could not be worked out.")?;
    if let Some(var) = (0..nv).find(|&var| v[var] < 1) {
        let eqs: Vec<usize> = (0..p.eqs.len()).filter(|&i| p.eqs[i].terms.iter().any(|t| t.0 == var)).collect();
        return Err(format!("No counts of at least one element were found for {}: {}.", p.names[var], explain(&eqs)));
    }
    Ok(v.iter().map(|&x| x as u32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_sides_get_one_count_near_their_targets_and_locked_counts_that_clash_are_refused() {
        // A face's opposite edges a and c, b and d: one count each pair, near the mean target.
        let mut p = Problem::default();
        let (a, b, c, d) = (p.var("a", 4.2), p.var("b", 2.0), p.var("c", 3.9), p.var("d", 2.2));
        p.equal(&[(a, 1)], &[(c, 1)], "opposite sides of face F");
        p.equal(&[(b, 1)], &[(d, 1)], "opposite sides of face F");
        let n = solve(&p).unwrap();
        assert_eq!((n[a], n[c], n[b], n[d]), (4, 4, 2, 2));
        // Locked 3 against locked 4: refused, both named.
        p.lock[a] = Some(3);
        p.lock[c] = Some(4);
        let e = solve(&p).unwrap_err();
        assert!(e.contains("a at 3") && e.contains("c at 4") && e.contains("opposite sides of face F"), "{e}");
        // A locked count is kept, and passed on.
        p.lock[c] = None;
        assert_eq!(solve(&p).unwrap()[c], 3);
        // An edge that is the sum of two (a submapped side), and a circle of four equal quarters.
        let mut q = Problem::default();
        let (long, s1, s2) = (q.var("long", 10.0), q.var("s1", 3.0), q.var("s2", 6.0));
        q.equal(&[(long, 1)], &[(s1, 1), (s2, 1)], "split side");
        let n = solve(&q).unwrap();
        assert_eq!(n[long], n[s1] + n[s2]);
        let mut r = Problem::default();
        let (circ, quarter) = (r.var("circle", 13.0), r.var("quarter", 3.0));
        r.equal(&[(circ, 1)], &[(quarter, 4)], "a disc's quarters");
        let n = solve(&r).unwrap();
        assert_eq!(n[circ], 4 * n[quarter]);
        // A circle locked at 6 cannot be four equal quarters: no whole numbers, refused.
        r.lock[circ] = Some(6);
        let e = solve(&r).unwrap_err();
        assert!(e.contains("No whole numbers") && e.contains("circle at 6"), "{e}");
    }
}
