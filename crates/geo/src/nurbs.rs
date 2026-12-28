//! NURBS curves and surfaces, after L. Piegl and W. Tiller, *The NURBS Book*, 2nd ed. (1997).
//! Control points are kept in homogeneous form (w·x, w·y, w·z, w), so a rational curve is a
//! polynomial one in four dimensions projected (ch. 4). Knot vectors are clamped: the first and
//! last knots repeat degree + 1 times, so the curve starts and ends at its end control points.
//!
//! Algorithms used, by their numbers in the book: A2.1 (find the knot span), A2.2 (the non-zero
//! basis functions), A2.3 (their derivatives), A4.1/A4.2 with eq. 4.8 (rational curve points and
//! derivatives), A3.6/A4.4 (rational surface derivatives), A5.1 (knot insertion), A7.1 (an exact
//! circular arc as a rational quadratic) and §8.5 (surfaces of revolution, here the tensor
//! product of the arc with a profile).

use crate::basics::{v3, Frame, Point3, Transform, Vec3};
use crate::curve::Curve;
use crate::surface::{SurfDerivs, Surface};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// A homogeneous control point (w·x, w·y, w·z, w).
pub type Hom = [f64; 4];

pub fn hom(p: Point3, w: f64) -> Hom {
    [p.x * w, p.y * w, p.z * w, w]
}
fn cart(h: Hom) -> Point3 {
    v3(h[0] / h[3], h[1] / h[3], h[2] / h[3])
}
fn axpy(acc: &mut Hom, a: f64, x: &Hom) {
    for k in 0..4 {
        acc[k] += a * x[k];
    }
}
fn binom(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |b, i| b * (n - i) as f64 / (i + 1) as f64)
}

/// A2.1: the span index i with U[i] ≤ u < U[i+1] (the last non-empty span at the end), for a
/// clamped knot vector of n + 1 control points and degree p.
pub fn find_span(n: usize, p: usize, u: f64, knots: &[f64]) -> usize {
    if u >= knots[n + 1] {
        return n;
    }
    if u <= knots[p] {
        return p;
    }
    let (mut lo, mut hi) = (p, n + 1);
    let mut mid = (lo + hi) / 2;
    while u < knots[mid] || u >= knots[mid + 1] {
        if u < knots[mid] { hi = mid } else { lo = mid }
        mid = (lo + hi) / 2;
    }
    mid
}

/// A2.2: the p + 1 basis functions N(span − p .. span, p) at u.
pub fn basis_funs(span: usize, u: f64, p: usize, knots: &[f64]) -> Vec<f64> {
    let mut n = vec![0.0; p + 1];
    let (mut left, mut right) = (vec![0.0; p + 1], vec![0.0; p + 1]);
    n[0] = 1.0;
    for j in 1..=p {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        for r in 0..j {
            let temp = n[r] / (right[r + 1] + left[j - r]);
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    n
}

/// A2.3: ders[k][j] is the k-th derivative of N(span − p + j, p) at u, for k = 0 ..= nd
/// (rows past p are zero).
pub fn ders_basis_funs(span: usize, u: f64, p: usize, nd: usize, knots: &[f64]) -> Vec<Vec<f64>> {
    let mut ders = vec![vec![0.0; p + 1]; nd + 1];
    let mut ndu = vec![vec![0.0; p + 1]; p + 1];
    let (mut left, mut right) = (vec![0.0; p + 1], vec![0.0; p + 1]);
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right[r + 1] + left[j - r];
            let temp = ndu[r][j - 1] / ndu[j][r];
            ndu[r][j] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j][j] = saved;
    }
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let n = nd.min(p);
    let mut a = vec![vec![0.0; p + 1]; 2];
    for r in 0..=p {
        let (mut s1, mut s2) = (0, 1);
        a[0][0] = 1.0;
        for k in 1..=n {
            let mut d = 0.0;
            let (rk, pk) = (r as isize - k as isize, p - k);
            if r >= k {
                a[s2][0] = a[s1][0] / ndu[pk + 1][rk as usize];
                d = a[s2][0] * ndu[rk as usize][pk];
            }
            let j1 = if rk >= -1 { 1 } else { (-rk) as usize };
            let j2 = if r as isize - 1 <= pk as isize { k - 1 } else { p - r };
            for j in j1..=j2 {
                let rj = (rk + j as isize) as usize;
                a[s2][j] = (a[s1][j] - a[s1][j - 1]) / ndu[pk + 1][rj];
                d += a[s2][j] * ndu[rj][pk];
            }
            if r <= pk {
                a[s2][k] = -a[s1][k - 1] / ndu[pk + 1][r];
                d += a[s2][k] * ndu[r][pk];
            }
            ders[k][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut f = p as f64;
    for (k, row) in ders.iter_mut().enumerate().take(n + 1).skip(1) {
        for x in row.iter_mut() {
            *x *= f;
        }
        f *= (p - k) as f64;
    }
    ders
}

fn check_knots(p: usize, n_ctrl: usize, knots: &[f64]) -> Result<(), String> {
    if n_ctrl < p + 1 {
        return Err(format!("degree {p} needs at least {} control points, not {n_ctrl}", p + 1));
    }
    if knots.len() != n_ctrl + p + 1 {
        return Err(format!("{} knots for {n_ctrl} control points of degree {p}: {} are needed", knots.len(), n_ctrl + p + 1));
    }
    if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) {
        return Err("the knots must be finite and never decrease".into());
    }
    let m = knots.len() - 1;
    if knots[..=p].iter().any(|&k| k != knots[0]) || knots[m - p..].iter().any(|&k| k != knots[m]) || knots[0] == knots[m] {
        return Err(format!("the knot vector must be clamped: its first and last knots repeated {} times", p + 1));
    }
    let mut inner = knots[p + 1..m - p].to_vec();
    inner.dedup();
    if let Some(k) = inner.iter().find(|&&k| knots.iter().filter(|&&x| x == k).count() > p) {
        return Err(format!("the inner knot {k} is repeated more than {p} times"));
    }
    Ok(())
}

/// A NURBS curve of degree p on a clamped knot vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NurbsCurve {
    pub degree: usize,
    pub knots: Vec<f64>,
    /// Homogeneous control points.
    pub pw: Vec<Hom>,
}

impl NurbsCurve {
    /// A curve from control points and weights (all weights 1 for a non-rational curve).
    pub fn new(degree: usize, knots: Vec<f64>, points: &[Point3], weights: &[f64]) -> Result<NurbsCurve, String> {
        if points.len() != weights.len() {
            return Err("one weight for each control point".into());
        }
        if weights.iter().any(|&w| !(w > 0.0 && w.is_finite())) {
            return Err("the weights must be positive".into());
        }
        check_knots(degree, points.len(), &knots)?;
        Ok(NurbsCurve { degree, knots, pw: points.iter().zip(weights).map(|(&p, &w)| hom(p, w)).collect() })
    }
    pub fn points(&self) -> Vec<Point3> {
        self.pw.iter().map(|&h| cart(h)).collect()
    }
    pub fn weights(&self) -> Vec<f64> {
        self.pw.iter().map(|h| h[3]).collect()
    }
    /// A straight segment as a degree-1 curve, parameter 0 to 1.
    pub fn segment(a: Point3, b: Point3) -> NurbsCurve {
        NurbsCurve { degree: 1, knots: vec![0.0, 0.0, 1.0, 1.0], pw: vec![hom(a, 1.0), hom(b, 1.0)] }
    }
    /// A7.1: the arc of the ellipse c + a cos θ x + b sin θ y from θ0 to θ1 (radians, θ1 > θ0,
    /// at most a full turn) as an exact rational quadratic in up to four pieces of at most 90°,
    /// parameter 0 to 1. The middle control point of each piece is where the end tangents meet,
    /// with weight cos(Δθ/2) (§7.3, eq. 7.33); the ellipse is the affine image of the circle,
    /// and NURBS are affinely invariant, so the same weights serve it.
    pub fn elliptic_arc(f: &Frame, a: f64, b: f64, t0: f64, t1: f64) -> NurbsCurve {
        let theta = (t1 - t0).clamp(1e-300, 2.0 * PI);
        let narcs = (theta / (PI / 2.0) - crate::tol::Tolerance::ANGULAR).ceil().clamp(1.0, 4.0) as usize;
        let dt = theta / narcs as f64;
        let w1 = (dt / 2.0).cos();
        let at = |t: f64, s: f64| f.at(s * a * t.cos(), s * b * t.sin(), 0.0);
        let mut pw = vec![hom(at(t0, 1.0), 1.0)];
        for i in 0..narcs {
            let mid = t0 + (i as f64 + 0.5) * dt;
            pw.push(hom(at(mid, 1.0 / w1), w1));
            pw.push(hom(at(t0 + (i + 1) as f64 * dt, 1.0), 1.0));
        }
        let mut knots = vec![0.0; 3];
        for i in 1..narcs {
            let k = i as f64 / narcs as f64;
            knots.extend([k, k]);
        }
        knots.extend([1.0; 3]);
        NurbsCurve { degree: 2, knots, pw }
    }
    pub fn circular_arc(f: &Frame, r: f64, t0: f64, t1: f64) -> NurbsCurve {
        NurbsCurve::elliptic_arc(f, r, r, t0, t1)
    }
    fn n(&self) -> usize {
        self.pw.len() - 1
    }
    fn span(&self, u: f64) -> usize {
        find_span(self.n(), self.degree, u, &self.knots)
    }
    /// The distinct knots: the curve is smooth between them.
    pub fn distinct_knots(&self) -> Vec<f64> {
        let mut k = self.knots.clone();
        k.dedup();
        k
    }
    fn multiplicity(&self, u: f64) -> usize {
        self.knots.iter().filter(|&&k| k == u).count()
    }
    /// A5.1: the same curve with the knot u inserted r times (r + its multiplicity ≤ degree).
    pub fn insert_knot(&self, u: f64, r: usize) -> Result<NurbsCurve, String> {
        let (p, a, b) = (self.degree, self.knots[0], *self.knots.last().unwrap());
        if !(u > a && u < b) {
            return Err(format!("the knot {u} is not inside ({a}, {b})"));
        }
        let s = self.multiplicity(u);
        if r + s > p {
            return Err(format!("the knot {u} would be repeated {} times, more than the degree {p}", r + s));
        }
        if r == 0 {
            return Ok(self.clone());
        }
        let (np, up, pw) = (self.n(), &self.knots, &self.pw);
        let k = self.span(u);
        let mp = np + p + 1;
        let mut uq = vec![0.0; mp + r + 1];
        uq[..=k].copy_from_slice(&up[..=k]);
        for x in uq.iter_mut().skip(k + 1).take(r) {
            *x = u;
        }
        uq[k + 1 + r..].copy_from_slice(&up[k + 1..=mp]);
        let mut qw = vec![[0.0; 4]; np + r + 1];
        qw[..=k - p].copy_from_slice(&pw[..=k - p]);
        qw[k - s + r..].copy_from_slice(&pw[k - s..=np]);
        let mut rw: Vec<Hom> = (0..=p - s).map(|i| pw[k - p + i]).collect();
        let mut l = k - p;
        for j in 1..=r {
            l = k - p + j;
            for i in 0..=p - j - s {
                let alpha = (u - up[l + i]) / (up[i + k + 1] - up[l + i]);
                let mut h = [0.0; 4];
                axpy(&mut h, alpha, &rw[i + 1]);
                axpy(&mut h, 1.0 - alpha, &rw[i]);
                rw[i] = h;
            }
            qw[l] = rw[0];
            qw[k + r - j - s] = rw[p - j - s];
        }
        if l + 1 < k - s {
            qw[l + 1..k - s].copy_from_slice(&rw[1..k - s - l]);
        }
        Ok(NurbsCurve { degree: p, knots: uq, pw: qw })
    }
}

impl Curve for NurbsCurve {
    fn range(&self) -> (f64, f64) {
        (self.knots[0], *self.knots.last().unwrap())
    }
    /// A4.2 on the homogeneous points, then eq. 4.8: C⁽ᵏ⁾ = (A⁽ᵏ⁾ − Σᵢ C(k, i) w⁽ⁱ⁾ C⁽ᵏ⁻ⁱ⁾) / w.
    fn derivs(&self, t: f64, nd: usize) -> Vec<Vec3> {
        let (a, b) = self.range();
        let t = t.clamp(a, b);
        let p = self.degree;
        let span = self.span(t);
        let nders = ders_basis_funs(span, t, p, nd, &self.knots);
        let ad: Vec<Hom> = (0..=nd)
            .map(|k| {
                let mut h = [0.0; 4];
                for j in 0..=p {
                    axpy(&mut h, nders[k][j], &self.pw[span - p + j]);
                }
                h
            })
            .collect();
        let mut ck: Vec<Vec3> = Vec::with_capacity(nd + 1);
        for k in 0..=nd {
            let mut v = v3(ad[k][0], ad[k][1], ad[k][2]);
            for i in 1..=k {
                v -= ck[k - i] * (binom(k, i) * ad[i][3]);
            }
            ck.push(v / ad[0][3]);
        }
        ck
    }
    fn breaks(&self) -> Vec<f64> {
        self.distinct_knots()
    }
    /// Splits by inserting t until it is repeated `degree` times: the control point there is
    /// the curve's point, and each half keeps the knots on its side (A5.1; §5.2).
    fn split(&self, t: f64) -> Option<(NurbsCurve, NurbsCurve)> {
        let (a, b) = self.range();
        if !(t > a && t < b) {
            return None;
        }
        let p = self.degree;
        let c = self.insert_knot(t, p - self.multiplicity(t).min(p)).ok()?;
        let first = c.knots.iter().position(|&k| k == t)?;
        let left = NurbsCurve { degree: p, knots: c.knots[..first].iter().copied().chain(std::iter::repeat_n(t, p + 1)).collect(), pw: c.pw[..first].to_vec() };
        let right = NurbsCurve { degree: p, knots: std::iter::repeat_n(t, p + 1).chain(c.knots[first + p..].iter().copied()).collect(), pw: c.pw[first - 1..].to_vec() };
        Some((left, right))
    }
    /// The same points in the other order, on the reflected knots Uᵢ' = a + b − U₍ₘ₋ᵢ₎.
    fn reversed(&self) -> NurbsCurve {
        let (a, b) = self.range();
        NurbsCurve { degree: self.degree, knots: self.knots.iter().rev().map(|k| a + b - k).collect(), pw: self.pw.iter().rev().copied().collect() }
    }
    fn transformed(&self, t: &Transform) -> NurbsCurve {
        NurbsCurve { degree: self.degree, knots: self.knots.clone(), pw: self.pw.iter().map(|&h| hom(t.point(cart(h)), h[3])).collect() }
    }
}

/// A NURBS surface: degrees (p, q), clamped knot vectors in u and v, and a net of homogeneous
/// control points `pw[i][j]`, i along u.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NurbsSurface {
    pub degree: (usize, usize),
    pub knots_u: Vec<f64>,
    pub knots_v: Vec<f64>,
    pub pw: Vec<Vec<Hom>>,
}

impl NurbsSurface {
    pub fn new(degree: (usize, usize), knots_u: Vec<f64>, knots_v: Vec<f64>, points: &[Vec<Point3>], weights: &[Vec<f64>]) -> Result<NurbsSurface, String> {
        let nv = points.first().map_or(0, |r| r.len());
        if points.len() != weights.len() || points.iter().zip(weights).any(|(p, w)| p.len() != nv || w.len() != nv) {
            return Err("the control net and its weights must be rectangular and the same size".into());
        }
        if weights.iter().flatten().any(|&w| !(w > 0.0 && w.is_finite())) {
            return Err("the weights must be positive".into());
        }
        check_knots(degree.0, points.len(), &knots_u)?;
        check_knots(degree.1, nv, &knots_v)?;
        let pw = points.iter().zip(weights).map(|(p, w)| p.iter().zip(w).map(|(&p, &w)| hom(p, w)).collect()).collect();
        Ok(NurbsSurface { degree, knots_u, knots_v, pw })
    }
    /// The bilinear patch with corners a (u0, v0), b (u1, v0), c (u0, v1), d (u1, v1).
    pub fn bilinear(a: Point3, b: Point3, c: Point3, d: Point3, u: (f64, f64), v: (f64, f64)) -> NurbsSurface {
        NurbsSurface { degree: (1, 1), knots_u: vec![u.0, u.0, u.1, u.1], knots_v: vec![v.0, v.0, v.1, v.1], pw: vec![vec![hom(a, 1.0), hom(c, 1.0)], vec![hom(b, 1.0), hom(d, 1.0)]] }
    }
    /// §8.5: the surface swept by turning a profile about the z axis of `f` from angle u0 to u1.
    /// The profile's x is the distance from the axis and its z the height (its y is ignored).
    /// Exact: the arc's homogeneous net times the profile's, weights multiplied.
    pub fn revolve(f: &Frame, profile: &NurbsCurve, u0: f64, u1: f64) -> NurbsSurface {
        let unit = NurbsCurve::circular_arc(&Frame::WORLD, 1.0, u0, u1);
        let pw = unit
            .pw
            .iter()
            .map(|q| {
                let (qp, wq) = (cart(*q), q[3]);
                profile.pw.iter().map(|g| {
                    let (gp, wg) = (cart(*g), g[3]);
                    hom(f.at(gp.x * qp.x, gp.x * qp.y, gp.z), wq * wg)
                }).collect()
            })
            .collect();
        NurbsSurface { degree: (2, profile.degree), knots_u: unit.knots, knots_v: profile.knots.clone(), pw }
    }
}

impl Surface for NurbsSurface {
    fn domain(&self) -> [(f64, f64); 2] {
        [(self.knots_u[0], *self.knots_u.last().unwrap()), (self.knots_v[0], *self.knots_v.last().unwrap())]
    }
    /// A3.6 on the homogeneous net, then A4.4: S⁽ᵏˡ⁾ = (A⁽ᵏˡ⁾ − Σⱼ C(l, j) w⁽⁰ʲ⁾ S⁽ᵏ,ˡ⁻ʲ⁾ −
    /// Σᵢ C(k, i) w⁽ⁱ⁰⁾ S⁽ᵏ⁻ⁱ,ˡ⁾ − Σᵢ C(k, i) Σⱼ C(l, j) w⁽ⁱʲ⁾ S⁽ᵏ⁻ⁱ,ˡ⁻ʲ⁾) / w, for k + l ≤ 2.
    fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let [(ua, ub), (va, vb)] = self.domain();
        let (u, v) = (u.clamp(ua, ub), v.clamp(va, vb));
        let (p, q) = self.degree;
        let (su, sv) = (find_span(self.pw.len() - 1, p, u, &self.knots_u), find_span(self.pw[0].len() - 1, q, v, &self.knots_v));
        let nu = ders_basis_funs(su, u, p, 2, &self.knots_u);
        let nv = ders_basis_funs(sv, v, q, 2, &self.knots_v);
        let mut a = [[[0.0; 4]; 3]; 3];
        for (k, ak) in a.iter_mut().enumerate() {
            for (l, akl) in ak.iter_mut().enumerate().take(3 - k) {
                for i in 0..=p {
                    for j in 0..=q {
                        axpy(akl, nu[k][i] * nv[l][j], &self.pw[su - p + i][sv - q + j]);
                    }
                }
            }
        }
        let mut s = [[Vec3::ZERO; 3]; 3];
        for k in 0..3 {
            for l in 0..3 - k {
                let mut x = v3(a[k][l][0], a[k][l][1], a[k][l][2]);
                for j in 1..=l {
                    x -= s[k][l - j] * (binom(l, j) * a[0][j][3]);
                }
                for i in 1..=k {
                    x -= s[k - i][l] * (binom(k, i) * a[i][0][3]);
                    for j in 1..=l {
                        x -= s[k - i][l - j] * (binom(k, i) * binom(l, j) * a[i][j][3]);
                    }
                }
                s[k][l] = x / a[0][0][3];
            }
        }
        SurfDerivs { p: s[0][0], su: s[1][0], sv: s[0][1], suu: s[2][0], suv: s[1][1], svv: s[0][2] }
    }
    fn breaks(&self) -> (Vec<f64>, Vec<f64>) {
        let (mut a, mut b) = (self.knots_u.clone(), self.knots_v.clone());
        a.dedup();
        b.dedup();
        (a, b)
    }
    fn transformed(&self, t: &Transform) -> NurbsSurface {
        NurbsSurface { pw: self.pw.iter().map(|r| r.iter().map(|&h| hom(t.point(cart(h)), h[3])).collect()).collect(), ..self.clone() }
    }
    fn to_nurbs(&self) -> NurbsSurface {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tol::Tolerance;

    fn wavy() -> NurbsCurve {
        let pts = [v3(0.0, 0.0, 0.0), v3(1.0, 2.0, 0.0), v3(2.0, -1.0, 0.5), v3(3.0, 1.0, 1.0), v3(4.0, 0.0, 0.0), v3(5.0, 2.0, -1.0)];
        NurbsCurve::new(3, vec![0.0, 0.0, 0.0, 0.0, 0.3, 0.6, 1.0, 1.0, 1.0, 1.0], &pts, &[1.0, 0.7, 2.0, 1.0, 0.5, 1.0]).unwrap()
    }

    #[test]
    fn basis_functions_sum_to_one_and_match_the_book() {
        // The book's Ex. 2.3: U = {0,0,0,1,2,3,4,4,5,5,5}, p = 2, u = 5/2: N(2..4, 2) = 1/8, 6/8, 1/8.
        let u = [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 5.0, 5.0, 5.0];
        let span = find_span(7, 2, 2.5, &u);
        assert_eq!(span, 4);
        let n = basis_funs(span, 2.5, 2, &u);
        for (a, b) in n.iter().zip([0.125, 0.75, 0.125]) {
            assert!((a - b).abs() < 1e-15);
        }
        let d = ders_basis_funs(span, 2.5, 2, 3, &u);
        // N'(2,2) = −(5/2 − 2)... the derivatives sum to zero and the row past p is zero.
        assert!(d[1].iter().sum::<f64>().abs() < 1e-14 && d[2].iter().sum::<f64>().abs() < 1e-14 && d[3].iter().all(|&x| x == 0.0));
        assert_eq!(d[0], n);
        assert_eq!(find_span(7, 2, 5.0, &u), 7);
    }

    #[test]
    fn rational_derivatives_match_differences() {
        let c = wavy();
        for t in [0.1, 0.3, 0.45, 0.8] {
            let d = c.derivs(t, 2);
            let h = 1e-6;
            let (a, b) = (c.derivs(t - h, 1), c.derivs(t + h, 1));
            let fd1 = (b[0] - a[0]) / (2.0 * h);
            let fd2 = (b[1] - a[1]) / (2.0 * h);
            assert!((fd1 - d[1]).norm() < 1e-6 * d[1].norm(), "{t}");
            // Away from a knot (C² there anyway for a cubic with simple knots).
            assert!((fd2 - d[2]).norm() < 1e-5 * d[2].norm().max(1.0), "{t}: {:?} {:?}", fd2, d[2]);
        }
    }

    #[test]
    fn knot_insertion_and_splitting_keep_the_curve() {
        let c = wavy();
        let d = c.insert_knot(0.45, 2).unwrap().insert_knot(0.3, 1).unwrap();
        for k in 0..=100 {
            let t = k as f64 / 100.0;
            assert!(c.point(t).dist(d.point(t)) < 1e-14, "{t}");
        }
        assert!(c.insert_knot(0.3, 3).is_err() && c.insert_knot(1.0, 1).is_err());
        let (l, r) = c.split(0.45).unwrap();
        assert_eq!(l.range(), (0.0, 0.45));
        assert_eq!(r.range(), (0.45, 1.0));
        for k in 0..=20 {
            let t = 0.45 * k as f64 / 20.0;
            assert!(l.point(t).dist(c.point(t)) < 1e-14);
            let t = 0.45 + 0.55 * k as f64 / 20.0;
            assert!(r.point(t).dist(c.point(t)) < 1e-14);
        }
        // Splitting at an existing knot.
        let (l, r) = c.split(0.6).unwrap();
        assert!(l.point(0.6).dist(c.point(0.6)) < 1e-14 && r.point(0.8).dist(c.point(0.8)) < 1e-14);
        let tol = Tolerance::default();
        assert!((l.length(&tol) + r.length(&tol) - c.length(&tol)).abs() < 1e-9);
        let rv = c.reversed();
        assert!(rv.point(0.2).dist(c.point(0.8)) < 1e-14);
    }

    #[test]
    fn arcs_are_exact() {
        let f = Frame::new(v3(1.0, 2.0, 3.0), v3(0.0, 1.0, 1.0), Vec3::X).unwrap();
        for (t0, t1) in [(0.0, 0.3), (0.0, 2.0 * PI), (-1.0, 2.5), (0.5, 4.0)] {
            let c = NurbsCurve::circular_arc(&f, 0.7, t0, t1);
            assert!(c.point(0.0).dist(f.at(0.7 * t0.cos(), 0.7 * t0.sin(), 0.0)) < 1e-14);
            assert!(c.point(1.0).dist(f.at(0.7 * t1.cos(), 0.7 * t1.sin(), 0.0)) < 1e-14);
            for k in 0..=200 {
                let p = c.point(k as f64 / 200.0);
                assert!((p.dist(f.o) - 0.7).abs() < 1e-14 && f.local(p).z.abs() < 1e-14);
            }
        }
    }

    #[test]
    fn surface_derivatives_match_differences() {
        let prof = NurbsCurve::circular_arc(&Frame { o: v3(2.0, 0.0, 0.0), x: Vec3::X, y: Vec3::Z, z: -Vec3::Y }, 0.5, 0.0, 2.0 * PI);
        let s = NurbsSurface::revolve(&Frame::WORLD, &prof, 0.0, 2.0 * PI);
        let h = 1e-6;
        for (u, v) in [(0.1, 0.2), (0.4, 0.7), (0.9, 0.05)] {
            let d = s.derivs(u, v);
            let (a, b) = (s.derivs(u - h, v), s.derivs(u + h, v));
            let (c, e) = (s.derivs(u, v - h), s.derivs(u, v + h));
            assert!(((b.p - a.p) / (2.0 * h) - d.su).norm() < 1e-6 * d.su.norm());
            assert!(((e.p - c.p) / (2.0 * h) - d.sv).norm() < 1e-6 * d.sv.norm());
            assert!(((b.su - a.su) / (2.0 * h) - d.suu).norm() < 1e-5 * d.suu.norm());
            assert!(((e.su - c.su) / (2.0 * h) - d.suv).norm() < 1e-5 * d.suv.norm().max(1.0));
            assert!(((e.sv - c.sv) / (2.0 * h) - d.svv).norm() < 1e-5 * d.svv.norm());
        }
        assert!(NurbsSurface::new((1, 1), vec![0.0, 0.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0], &[vec![Vec3::ZERO; 2], vec![Vec3::ZERO; 2]], &[vec![1.0, -1.0], vec![1.0, 1.0]]).is_err());
    }
}
