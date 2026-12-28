//! Proof on every result (0.11.9): how far to trust a static stress result.
//!
//! **The estimate.** A recovery-based error estimate in the energy norm (Zienkiewicz and Zhu,
//! "A simple error estimator and adaptive procedure for practical engineering analysis", IJNME 24,
//! 1987). The element stresses σh jump between elements; a smoother stress σ* recovered from them
//! is closer to the true one, so ‖e‖² ≈ ∫ (σ* − σh)ᵀ D⁻¹ (σ* − σh) dV, summed element by element.
//! σ* is recovered by superconvergent patch recovery (Zienkiewicz and Zhu, "The superconvergent
//! patch recovery and a posteriori error estimates", parts 1 and 2, IJNME 33, 1992): round each
//! corner node, a complete polynomial of the elements' own degree is fitted by least squares to the
//! stresses at the elements' sampling points (the centroid of linear elements, the Gauss points of
//! quadratic ones), and the nodes of the patch take its value; a node in several patches takes the
//! mean of their values. A patch with too few points for its polynomial (a corner of the part held
//! by one element) fits one degree lower, down to the patch's mean.
//!
//! **Materials kept apart.** A patch holds the elements of one material only, and a node where
//! materials meet has one recovered stress per material (`Split`): the true stress jumps there, so
//! smoothing across would report the jump as error. The nodal stresses shown are averaged the same
//! way, one value per material at such a node.
//!
//! **The numbers.** ‖u‖² = ∫ σhᵀ D⁻¹ σh dV, which is twice the strain energy (the energy norm of the
//! paper: ‖u‖² = ∫ εᵀ D ε dV); η = ‖e‖ / √(‖u‖² + ‖e‖²), the paper's relative error. Each element's
//! share is shown as the error the whole result would have if every element were like it:
//! 100 ‖e‖ₑ √(N / (‖u‖² + ‖e‖²)) %, so the root mean square of the field over the elements is η.
//!
//! **The verdict.** η ≤ 5 %: good (stresses to within a few per cent where they matter);
//! η ≤ 10 %: acceptable for most design checks; above: refine. Where the error is largest is the
//! middle of the element with the largest ‖e‖ₑ. Near a singular point (a sharp inside corner, a
//! point load) the local error never falls with refinement; the card says so when most of the error
//! sits in a few elements.
//!
//! **Refinement** (2D parts): each element's new size from the classic rule
//! h_new = h (ē / ‖e‖ₑ)^(1/p), where ē = η_target √((‖u‖² + ‖e‖²)/N) is the error each element
//! would carry with the error spread evenly (Zienkiewicz and Zhu 1987, §5), p the element order;
//! bounded to between a fifth and twice the old size per pass.

use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;

/// η at or under this is good.
pub const GOOD: f64 = 0.05;
/// η at or under this is acceptable.
pub const FAIR: f64 = 0.10;
/// The balance check passes at or under this (the window's own threshold).
pub const BALANCED: f64 = 1e-6;

/// One pass of refinement: the mesh it used and its estimated error.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Pass {
    pub elements: usize,
    pub nodes: usize,
    pub eta: f64,
}

/// The accuracy card of a static stress result.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Accuracy {
    /// The estimated relative error in the energy norm, η (0 to 1).
    pub eta: f64,
    /// ‖e‖², the estimated error in the energy norm squared (J; J/m in plane strain).
    pub error: f64,
    /// ‖u‖² = ∫ σᵀ D⁻¹ σ dV, twice the strain energy (J; J/m in plane strain).
    pub energy: f64,
    /// "good", "acceptable", "refine", or "unloaded" (nothing stressed: no estimate).
    pub verdict: &'static str,
    /// The verdict in a sentence, SI units (the window writes its own in the person's units).
    pub words: String,
    /// The middle of the element with the largest error (m; z is 0 in 2D).
    pub at: [f64; 3],
    /// The share of ‖e‖² in the tenth of the elements with the most error.
    pub share: f64,
    /// The equilibrium check (the result's own), and whether it passed.
    pub imbalance: f64,
    pub balanced: bool,
    /// Elements estimated.
    pub elements: usize,
    /// How σ* was recovered.
    pub method: &'static str,
    /// Refinement to a target error: the target (0 to 1), each pass, whether it was reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Pass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached: Option<bool>,
    /// Why refinement was not done, or how it ended (a sentence), when asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub const METHOD: &str = "Superconvergent patch recovery, by material (Zienkiewicz and Zhu 1992); error in the energy norm (Zienkiewicz and Zhu 1987)";

/// Mesh nodes split by material: where elements of several materials share a node, each material
/// past the first gets a node of its own (numbered after the mesh's nodes), so stresses can differ
/// across the interface. A mesh of one material is not split: every node keeps its number.
#[derive(Clone, Debug, Default)]
pub struct Split {
    /// The mesh node of each added node (added node k is number `nn + k`).
    pub of: Vec<u32>,
    first: Vec<u32>,
    more: HashMap<(u32, u32), u32>,
    nn: usize,
}

impl Split {
    pub fn new(nn: usize, els: &[Vec<u32>], mat: impl Fn(usize) -> u32) -> Split {
        let mut s = Split { of: vec![], first: vec![u32::MAX; nn], more: HashMap::new(), nn };
        for (e, el) in els.iter().enumerate() {
            let m = mat(e);
            for &n in el {
                let f = &mut s.first[n as usize];
                if *f == u32::MAX {
                    *f = m;
                } else if *f != m && !s.more.contains_key(&(n, m)) {
                    s.more.insert((n, m), (nn + s.of.len()) as u32);
                    s.of.push(n);
                }
            }
        }
        s
    }
    /// The node shown for mesh node `n` in an element of material `m`.
    pub fn id(&self, n: u32, m: u32) -> usize {
        if self.first.get(n as usize) == Some(&m) || self.of.is_empty() {
            n as usize
        } else {
            self.more.get(&(n, m)).map(|&x| x as usize).unwrap_or(n as usize)
        }
    }
    /// Nodes in all (the mesh's and the added ones).
    pub fn len(&self) -> usize {
        self.nn + self.of.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The mesh node behind node `i` (itself, or what an added node copies).
    pub fn base(&self, i: usize) -> usize {
        if i < self.nn { i } else { self.of[i - self.nn] as usize }
    }
}

/// What the recovery needs of a solved mesh.
pub struct Mesh<'a> {
    /// 2 or 3: the coordinates used.
    pub dim: usize,
    pub nodes: &'a [[f64; 3]],
    pub els: &'a [Vec<u32>],
    /// Corner nodes per element (the first of each element's nodes).
    pub corners: usize,
    /// The element's degree: 1 (linear) or 2 (quadratic).
    pub degree: usize,
    pub mat: &'a [u32],
    /// Stress components used (4 in 2D: x, y, xy and the hoop or across-the-plane; 6 in 3D).
    pub comps: usize,
}

/// Each element's sampling points: where (m) and the element's stress there (Pa).
pub type Samples = Vec<Vec<([f64; 3], [f64; 6])>>;

/// The recovered stress σ* at every node (split by material; numbered as `split`).
pub fn recover(ms: &Mesh, split: &Split, samples: &Samples) -> Vec<[f64; 6]> {
    // Each shown corner node's patch: the elements of its material round it.
    let mut patches: HashMap<usize, Vec<usize>> = HashMap::new();
    for (e, el) in ms.els.iter().enumerate() {
        for &c in el.iter().take(ms.corners) {
            patches.entry(split.id(c, ms.mat[e])).or_default().push(e);
        }
    }
    let mut keys: Vec<usize> = patches.keys().copied().collect();
    keys.sort_unstable();
    let fits: Vec<(usize, Vec<(usize, [f64; 6])>)> = keys
        .par_iter()
        .map(|&v| {
            let els = &patches[&v];
            let o = ms.nodes[split.base(v)];
            let pts: Vec<&([f64; 3], [f64; 6])> = els.iter().flat_map(|&e| samples[e].iter()).collect();
            let size = pts.iter().map(|(p, _)| dist(*p, o)).fold(0.0, f64::max).max(1e-300);
            let local = |p: [f64; 3]| [0, 1, 2].map(|c| (p[c] - o[c]) / size);
            let fit = (0..=ms.degree).rev().find_map(|deg| fit(ms.dim, deg, ms.comps, pts.iter().map(|(p, s)| (local(*p), s))));
            let mut out = vec![];
            for &e in els {
                for &n in &ms.els[e] {
                    let x = local(ms.nodes[n as usize]);
                    let val = match &fit {
                        Some(f) => f.at(x),
                        // Nothing fits (no points): the elements' mean.
                        None => mean(&samples[e]),
                    };
                    out.push((split.id(n, ms.mat[e]), val));
                }
            }
            (v, out)
        })
        .collect();
    let mut acc = vec![[0.0; 6]; split.len()];
    let mut cnt = vec![0u32; split.len()];
    for (_, vals) in fits {
        for (i, s) in vals {
            for c in 0..6 {
                acc[i][c] += s[c];
            }
            cnt[i] += 1;
        }
    }
    for (a, &k) in acc.iter_mut().zip(&cnt) {
        if k > 0 {
            for c in a.iter_mut() {
                *c /= k as f64;
            }
        }
    }
    acc
}

fn mean(s: &[([f64; 3], [f64; 6])]) -> [f64; 6] {
    let mut m = [0.0; 6];
    for (_, v) in s {
        for c in 0..6 {
            m[c] += v[c] / s.len().max(1) as f64;
        }
    }
    m
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The terms of a complete polynomial of degree 0–3 in 2 or 3 coordinates.
fn terms(dim: usize, deg: usize, x: [f64; 3]) -> Vec<f64> {
    let mut t = vec![1.0];
    if deg >= 1 {
        t.extend_from_slice(&x[..dim]);
    }
    if deg >= 2 {
        for i in 0..dim {
            for j in i..dim {
                t.push(x[i] * x[j]);
            }
        }
    }
    if deg >= 3 {
        for i in 0..dim {
            for j in i..dim {
                for k in j..dim {
                    t.push(x[i] * x[j] * x[k]);
                }
            }
        }
    }
    t
}

struct Fit {
    dim: usize,
    deg: usize,
    /// Coefficients, term by term, for each stress component.
    a: Vec<[f64; 6]>,
}
impl Fit {
    fn at(&self, x: [f64; 3]) -> [f64; 6] {
        let t = terms(self.dim, self.deg, x);
        let mut s = [0.0; 6];
        for (ti, ai) in t.iter().zip(&self.a) {
            for c in 0..6 {
                s[c] += ti * ai[c];
            }
        }
        s
    }
}

/// The least-squares polynomial through the points (normal equations by Cholesky), or None when
/// there are fewer points than terms or they do not fix it (points in a line, say).
fn fit<'a>(dim: usize, deg: usize, comps: usize, pts: impl Iterator<Item = ([f64; 3], &'a [f64; 6])>) -> Option<Fit> {
    let nt = terms(dim, deg, [0.0; 3]).len();
    let mut a = vec![0.0; nt * nt];
    let mut b = vec![[0.0; 6]; nt];
    let mut count = 0;
    for (x, s) in pts {
        let t = terms(dim, deg, x);
        for i in 0..nt {
            for j in 0..nt {
                a[i * nt + j] += t[i] * t[j];
            }
            for c in 0..comps {
                b[i][c] += t[i] * s[c];
            }
        }
        count += 1;
    }
    // A quadratic needs twice its terms in points, so a patch on the boundary (two or three
    // elements) is not fitted by a polynomial that swings between them; a linear one its terms.
    if count < if deg >= 2 { 2 * nt } else { nt } {
        return None;
    }
    // Cholesky, refusing a pivot that is lost against the diagonal (an ill-posed fit).
    let dmax = (0..nt).map(|i| a[i * nt + i]).fold(0.0, f64::max);
    let mut l = vec![0.0; nt * nt];
    for i in 0..nt {
        for j in 0..=i {
            let mut s = a[i * nt + j];
            for k in 0..j {
                s -= l[i * nt + k] * l[j * nt + k];
            }
            if i == j {
                if s <= 1e-8 * dmax {
                    return None;
                }
                l[i * nt + i] = s.sqrt();
            } else {
                l[i * nt + j] = s / l[j * nt + j];
            }
        }
    }
    let mut y = b;
    for i in 0..nt {
        for c in 0..comps {
            let mut s = y[i][c];
            for k in 0..i {
                s -= l[i * nt + k] * y[k][c];
            }
            y[i][c] = s / l[i * nt + i];
        }
    }
    for i in (0..nt).rev() {
        for c in 0..comps {
            let mut s = y[i][c];
            for k in i + 1..nt {
                s -= l[k * nt + i] * y[k][c];
            }
            y[i][c] = s / l[i * nt + i];
        }
    }
    Some(Fit { dim, deg, a: y })
}

/// The inverse of the leading `n` × `n` block of a matrix (Gauss–Jordan with pivoting), for the
/// compliance D⁻¹; zero where the block is singular.
pub fn inverse(d: &[[f64; 6]; 6], n: usize) -> [[f64; 6]; 6] {
    let mut a = [[0.0; 12]; 6];
    for i in 0..n {
        for j in 0..n {
            a[i][j] = d[i][j];
        }
        a[i][n + i] = 1.0;
    }
    for c in 0..n {
        let p = (c..n).max_by(|&x, &y| a[x][c].abs().total_cmp(&a[y][c].abs())).unwrap_or(c);
        if a[p][c].abs() < 1e-300 {
            return [[0.0; 6]; 6];
        }
        a.swap(c, p);
        let piv = a[c][c];
        for j in 0..2 * n {
            a[c][j] /= piv;
        }
        for r in 0..n {
            if r != c {
                let f = a[r][c];
                for j in 0..2 * n {
                    a[r][j] -= f * a[c][j];
                }
            }
        }
    }
    let mut out = [[0.0; 6]; 6];
    for i in 0..n {
        for j in 0..n {
            out[i][j] = a[i][n + j];
        }
    }
    out
}

/// sᵀ C s over the first `n` components.
pub fn energy(c: &[[f64; 6]; 6], s: &[f64; 6], n: usize) -> f64 {
    let mut e = 0.0;
    for i in 0..n {
        for j in 0..n {
            e += s[i] * c[i][j] * s[j];
        }
    }
    e
}

/// The card from each element's ‖e‖ₑ² and ‖u‖ₑ² and middle, and the result's balance; with the
/// per-element field (%) to colour.
pub fn card(err2: &[f64], u2: &[f64], centres: &[[f64; 3]], imbalance: f64) -> (Accuracy, Vec<f64>) {
    let n = err2.len();
    let e2: f64 = err2.iter().sum();
    let uu: f64 = u2.iter().sum();
    let total = uu + e2;
    let balanced = imbalance <= BALANCED;
    if !(total > 0.0) || n == 0 {
        let words = "Nothing is stressed, so there is no error to estimate.".to_string();
        return (Accuracy { verdict: "unloaded", words, imbalance, balanced, elements: n, method: METHOD, ..Default::default() }, vec![0.0; n]);
    }
    let eta = (e2 / total).sqrt();
    let field: Vec<f64> = err2.iter().map(|x| 100.0 * (x.max(0.0) * n as f64 / total).sqrt()).collect();
    let worst = (0..n).max_by(|&a, &b| err2[a].total_cmp(&err2[b])).unwrap_or(0);
    let mut sorted: Vec<f64> = err2.to_vec();
    sorted.sort_unstable_by(|a, b| b.total_cmp(a));
    let tenth = n.div_ceil(10);
    let share = if e2 > 0.0 { sorted.iter().take(tenth).sum::<f64>() / e2 } else { 0.0 };
    let verdict = if eta <= GOOD { "good" } else if eta <= FAIR { "acceptable" } else { "refine" };
    let at = centres.get(worst).copied().unwrap_or([0.0; 3]);
    let mut words = format!(
        "Estimated error {:.1} % in the energy norm: {}. Largest near ({:.4}, {:.4}, {:.4}) m; a tenth of the elements hold {:.0} % of it. {}",
        eta * 100.0,
        match verdict {
            "good" => "good",
            "acceptable" => "acceptable for most checks",
            _ => "refine the mesh where the error is largest",
        },
        at[0],
        at[1],
        at[2],
        share * 100.0,
        if balanced { format!("Equilibrium: the reactions balance the loads (to {imbalance:.0e}).") } else { format!("Equilibrium: the reactions do not balance the loads ({imbalance:.1e}); check the supports.") }
    );
    if share > 0.8 && n >= 50 {
        words.push_str(" Most of the error is in a few elements: a sharp inside corner or a point load there makes a peak stress that keeps rising as the mesh is refined.");
    }
    (Accuracy { eta, error: e2, energy: uu, verdict, words, at, share, imbalance, balanced, elements: n, method: METHOD, ..Default::default() }, field)
}

/// Each element's new size from its error (Zienkiewicz and Zhu 1987): h (ē / ‖e‖ₑ)^(1/p),
/// ē = η_t √((‖u‖² + ‖e‖²)/N), bounded to between a fifth and twice the old size.
pub fn new_sizes(h: &[f64], err2: &[f64], acc: &Accuracy, target: f64, p: usize) -> Vec<f64> {
    let n = h.len().max(1) as f64;
    let ebar = target * ((acc.energy + acc.error) / n).sqrt();
    h.iter()
        .zip(err2)
        .map(|(&h, &e2)| {
            let e = e2.max(0.0).sqrt();
            let f = if e > 0.0 { (ebar / e).powf(1.0 / p as f64) } else { 2.0 };
            h * f.clamp(0.2, 2.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_is_exact_for_its_own_polynomial() {
        let f = |p: [f64; 3]| 1.0 + 2.0 * p[0] - 3.0 * p[1] + 0.5 * p[0] * p[1] + p[1] * p[1];
        let pts: Vec<([f64; 3], [f64; 6])> = (0..12).map(|k| { let p = [(k % 4) as f64 * 0.3, (k / 4) as f64 * 0.4 + 0.1 * k as f64 % 0.2, 0.0]; (p, [f(p), 0.0, 0.0, 0.0, 0.0, 0.0]) }).collect();
        let ft = fit(2, 2, 1, pts.iter().map(|(p, s)| (*p, s))).expect("fits");
        assert!((ft.at([0.7, 0.2, 0.0])[0] - f([0.7, 0.2, 0.0])).abs() < 1e-9);
        // Too few points for a quadratic: refused.
        assert!(fit(2, 2, 1, pts.iter().take(5).map(|(p, s)| (*p, s))).is_none());
    }

    #[test]
    fn a_split_keeps_one_material_meshes_as_they_are() {
        let els = vec![vec![0, 1, 2], vec![1, 3, 2]];
        let one = Split::new(4, &els, |_| 1);
        assert_eq!(one.len(), 4);
        assert_eq!(one.id(2, 1), 2);
        let two = Split::new(4, &els, |e| e as u32 + 1);
        assert_eq!(two.len(), 6);
        assert_eq!((two.id(1, 1), two.id(1, 2), two.id(3, 2)), (1, 4, 3));
        assert_eq!(two.base(5), 2);
    }

    #[test]
    fn the_inverse_inverts() {
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = if i == j { 4.0 } else { 1.0 };
            }
        }
        let c = inverse(&d, 3);
        for i in 0..3 {
            let s: f64 = (0..3).map(|k| d[i][k] * c[k][i]).sum();
            assert!((s - 1.0).abs() < 1e-12);
        }
    }
}
