//! Transfinite interpolation (0.11.4): points inside a four-sided patch from its four sides, and
//! inside a block from its six faces (Gordon and Hall, "Construction of curvilinear co-ordinate
//! systems and applications to mesh generation", Int. J. Numer. Meth. Engng 7, 1973). The
//! discrete form takes each side as the points placed on it; the blending parameters at a grid
//! point come from where the points sit along the sides (the fractions of their lengths), so
//! unevenly spaced sides are followed (Thompson, Warsi and Mastin, *Numerical Grid Generation*,
//! 1985, ch. VIII).
//!
//! 2D: X(s, t) = (1 − s) L(t) + s R(t) + (1 − t) B(s) + t T(s)
//!              − [(1 − s)(1 − t) P₀₀ + s(1 − t) P₁₀ + (1 − s) t P₀₁ + s t P₁₁].
//! 3D, the Boolean sum of the three one-way projectors: X = (P_u + P_v + P_w − P_u P_v − P_u P_w −
//! P_v P_w + P_u P_v P_w) X_∂, i.e. the six faces blended, less the twelve edges, plus the eight
//! corners. A grid of a mapped box is reproduced exactly.

use super::geom::{add, dist, mul, sub, P};

/// Fractions of the length along a polyline (0 at the first point, 1 at the last).
pub fn fractions(pts: &[P]) -> Vec<f64> {
    let mut c = vec![0.0];
    for w in pts.windows(2) {
        let l = c[c.len() - 1] + dist(w[0], w[1]);
        c.push(l);
    }
    let total = c[c.len() - 1];
    if total <= 0.0 {
        let n = (pts.len().max(2) - 1) as f64;
        return (0..pts.len()).map(|i| i as f64 / n).collect();
    }
    c.iter().map(|v| v / total).collect()
}

/// A grid of points `n0 + 1` by `n1 + 1`, `at(a, b)` = `p[a + (n0 + 1) b]`.
#[derive(Clone, Debug)]
pub struct Grid {
    pub n0: usize,
    pub n1: usize,
    pub p: Vec<P>,
}

impl Grid {
    pub fn at(&self, a: usize, b: usize) -> P {
        self.p[a + (self.n0 + 1) * b]
    }
}

/// The 2D patch from its sides: `bottom` from corner (0, 0) to (1, 0), `top` from (0, 1) to
/// (1, 1) (as many points as `bottom`), `left` from (0, 0) to (0, 1) and `right` from (1, 0) to
/// (1, 1) (as many as `left`). The corners must agree. Grid index a runs along bottom, b along left.
pub fn tfi2(bottom: &[P], right: &[P], top: &[P], left: &[P]) -> Grid {
    let (n0, n1) = (bottom.len() - 1, left.len() - 1);
    let (sb, st, tl, tr) = (fractions(bottom), fractions(top), fractions(left), fractions(right));
    let (p00, p10, p01, p11) = (bottom[0], bottom[n0], top[0], top[n0]);
    let mut p = Vec::with_capacity((n0 + 1) * (n1 + 1));
    for b in 0..=n1 {
        for a in 0..=n0 {
            let x = if b == 0 {
                bottom[a]
            } else if b == n1 {
                top[a]
            } else if a == 0 {
                left[b]
            } else if a == n0 {
                right[b]
            } else {
                // Where the line joining bottom and top at a meets the line joining left and right at b.
                let (ds, dt) = (st[a] - sb[a], tr[b] - tl[b]);
                let den = 1.0 - ds * dt;
                let s = (sb[a] + tl[b] * ds) / den;
                let t = (tl[b] + sb[a] * dt) / den;
                let lin = add(add(mul(left[b], 1.0 - s), mul(right[b], s)), add(mul(bottom[a], 1.0 - t), mul(top[a], t)));
                let bil = add(add(mul(p00, (1.0 - s) * (1.0 - t)), mul(p10, s * (1.0 - t))), add(mul(p01, (1.0 - s) * t), mul(p11, s * t)));
                sub(lin, bil)
            };
            p.push(x);
        }
    }
    Grid { n0, n1, p }
}

/// A block's six faces as grids: `x0`, `x1` at i = 0, n0 over (j, k); `y0`, `y1` at j = 0, n1
/// over (i, k); `z0`, `z1` at k = 0, n2 over (i, j). Edges and corners must agree.
pub struct Faces {
    pub x0: Grid,
    pub x1: Grid,
    pub y0: Grid,
    pub y1: Grid,
    pub z0: Grid,
    pub z1: Grid,
}

/// The block's points, index i + (n0 + 1)(j + (n1 + 1) k), by the Boolean sum.
pub fn tfi3(f: &Faces) -> Vec<P> {
    let (n0, n1, n2) = (f.z0.n0, f.z0.n1, f.x0.n1);
    // Each direction's fractions, the mean of its four edges'.
    let mean = |lines: [Vec<P>; 4]| -> Vec<f64> {
        let fr: Vec<Vec<f64>> = lines.iter().map(|l| fractions(l)).collect();
        (0..fr[0].len()).map(|i| fr.iter().map(|v| v[i]).sum::<f64>() / 4.0).collect()
    };
    let u = mean([(0..=n0).map(|i| f.z0.at(i, 0)).collect(), (0..=n0).map(|i| f.z0.at(i, n1)).collect(), (0..=n0).map(|i| f.z1.at(i, 0)).collect(), (0..=n0).map(|i| f.z1.at(i, n1)).collect()]);
    let v = mean([(0..=n1).map(|j| f.z0.at(0, j)).collect(), (0..=n1).map(|j| f.z0.at(n0, j)).collect(), (0..=n1).map(|j| f.z1.at(0, j)).collect(), (0..=n1).map(|j| f.z1.at(n0, j)).collect()]);
    let w = mean([(0..=n2).map(|k| f.x0.at(0, k)).collect(), (0..=n2).map(|k| f.x0.at(n1, k)).collect(), (0..=n2).map(|k| f.x1.at(0, k)).collect(), (0..=n2).map(|k| f.x1.at(n1, k)).collect()]);
    let mut out = Vec::with_capacity((n0 + 1) * (n1 + 1) * (n2 + 1));
    for k in 0..=n2 {
        for j in 0..=n1 {
            for i in 0..=n0 {
                let x = if i == 0 {
                    f.x0.at(j, k)
                } else if i == n0 {
                    f.x1.at(j, k)
                } else if j == 0 {
                    f.y0.at(i, k)
                } else if j == n1 {
                    f.y1.at(i, k)
                } else if k == 0 {
                    f.z0.at(i, j)
                } else if k == n2 {
                    f.z1.at(i, j)
                } else {
                    let (a, b, c) = (u[i], v[j], w[k]);
                    let ua = [1.0 - a, a];
                    let vb = [1.0 - b, b];
                    let wc = [1.0 - c, c];
                    let (ie, je, ke) = ([0, n0], [0, n1], [0, n2]);
                    let xf = |s: usize, jj: usize, kk: usize| if s == 0 { f.x0.at(jj, kk) } else { f.x1.at(jj, kk) };
                    let yf = |s: usize, ii: usize, kk: usize| if s == 0 { f.y0.at(ii, kk) } else { f.y1.at(ii, kk) };
                    let mut x = [0.0; 3];
                    let mut acc = |p: P, wt: f64| x = add(x, mul(p, wt));
                    // Faces.
                    acc(f.x0.at(j, k), ua[0]);
                    acc(f.x1.at(j, k), ua[1]);
                    acc(f.y0.at(i, k), vb[0]);
                    acc(f.y1.at(i, k), vb[1]);
                    acc(f.z0.at(i, j), wc[0]);
                    acc(f.z1.at(i, j), wc[1]);
                    for s in 0..2 {
                        for t in 0..2 {
                            // Edges along k (i, j at ends), along j (i, k at ends), along i (j, k at ends).
                            acc(xf(s, je[t], k), -ua[s] * vb[t]);
                            acc(xf(s, j, ke[t]), -ua[s] * wc[t]);
                            acc(yf(s, i, ke[t]), -vb[s] * wc[t]);
                            for r in 0..2 {
                                acc(xf(s, je[t], ke[r]), ua[s] * vb[t] * wc[r]);
                            }
                        }
                    }
                    let _ = ie;
                    x
                };
                out.push(x);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_and_a_block_of_a_mapped_box_come_back_exactly() {
        // A parallelogram patch with unevenly spaced sides: bilinear, so exact.
        let map = |s: f64, t: f64| [2.0 * s + 0.5 * t, t, 0.3 * s];
        let ss = [0.0, 0.1, 0.4, 1.0];
        let ts = [0.0, 0.7, 1.0];
        let g = tfi2(&ss.map(|s| map(s, 0.0)), &ts.map(|t| map(1.0, t)), &ss.map(|s| map(s, 1.0)), &ts.map(|t| map(0.0, t)));
        for (b, &t) in ts.iter().enumerate() {
            for (a, &s) in ss.iter().enumerate() {
                assert!(dist(g.at(a, b), map(s, t)) < 1e-14, "{a} {b}");
            }
        }
        // A trilinear block 2 × 3 × 4 from its faces.
        let m3 = |u: f64, v: f64, w: f64| [u + 0.1 * v * w, 2.0 * v + 0.2 * u, 3.0 * w + 0.1 * u * v];
        let n = [2usize, 3, 4];
        let face = |fix: usize, at: f64| {
            let (a, b) = match fix { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
            let mut p = vec![];
            for jb in 0..=n[b] {
                for ia in 0..=n[a] {
                    let mut c = [0.0; 3];
                    c[fix] = at;
                    c[a] = ia as f64 / n[a] as f64;
                    c[b] = jb as f64 / n[b] as f64;
                    p.push(m3(c[0], c[1], c[2]));
                }
            }
            Grid { n0: n[a], n1: n[b], p }
        };
        let fs = Faces { x0: face(0, 0.0), x1: face(0, 1.0), y0: face(1, 0.0), y1: face(1, 1.0), z0: face(2, 0.0), z1: face(2, 1.0) };
        let pts = tfi3(&fs);
        for k in 0..=4 {
            for j in 0..=3 {
                for i in 0..=2 {
                    let want = m3(i as f64 / 2.0, j as f64 / 3.0, k as f64 / 4.0);
                    // Spacing is even along each line, so the fractions are the parameters.
                    assert!(dist(pts[i + 3 * (j + 4 * k)], want) < 1e-12, "{i} {j} {k}");
                }
            }
        }
    }
}
