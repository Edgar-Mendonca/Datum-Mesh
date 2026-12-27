//! Sweeping (0.11.4): the layers of a swept solid between its source face and its target face.
//! The boundary of each layer is known (on the side faces); its inside is placed by a weighted
//! affine fit of the source boundary onto the layer's boundary, applied to the source's inside
//! points (the least-squares map of Knupp, "Next-generation sweep tool: a method for generating
//! all-hex meshes on two-and-one-half dimensional geometries", 7th International Meshing
//! Roundtable, 1998; Roca and Sarrate, "An automatic and general least-squares projection
//! procedure for sweep meshing", Engineering with Computers 26, 2010). The fit is made in the
//! source's own plane frame, so a flat source (whose points do not fix the out-of-plane part of
//! a 3D map) is handled: the in-plane part is fitted, and the out-of-plane direction follows as
//! the cross product of the fitted in-plane directions, scaled by their mean stretch. A
//! translation or a rotation is reproduced exactly.
//!
//! What the fit leaves at the boundary (where the layer is not an affine image of the source)
//! is spread inside by inverse-distance weights, and layers are blended between the fit from
//! the source and the fit from the target, by their place between them.

use super::geom::{add, cross, dot, mul, norm, sub, unit, P};

/// x ↦ d + M (u, v) + h s m̂, with (u, v, h) the point's coordinates in the source frame.
#[derive(Clone, Debug)]
pub struct Affine {
    c: P,
    e1: P,
    e2: P,
    n: P,
    d: P,
    m1: P,
    m2: P,
    mn: P,
}

impl Affine {
    pub fn apply(&self, x: P) -> P {
        let q = sub(x, self.c);
        let (u, v, h) = (dot(q, self.e1), dot(q, self.e2), dot(q, self.n));
        add(self.d, add(add(mul(self.m1, u), mul(self.m2, v)), mul(self.mn, h)))
    }
}

/// The weighted centroid and the frame of the plane that best fits `pts` (the normal is the
/// direction of least spread, signed by `side` when given).
fn frame(pts: &[P], w: &[f64], side: Option<P>) -> Option<(P, P, P, P)> {
    let ws: f64 = w.iter().sum();
    if ws <= 0.0 {
        return None;
    }
    let c = pts.iter().zip(w).fold([0.0; 3], |a, (p, &wi)| add(a, mul(*p, wi / ws)));
    let mut cov = [[0.0; 3]; 3];
    for (p, &wi) in pts.iter().zip(w) {
        let q = sub(*p, c);
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += wi * q[i] * q[j];
            }
        }
    }
    let (vals, vecs) = sym_eigen(cov);
    // Smallest spread: the normal; largest: the first in-plane direction.
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&a, &b| vals[a].total_cmp(&vals[b]));
    if vals[idx[1]] <= 1e-24 * vals[idx[2]].max(1e-300) {
        return None; // the points lie on a line
    }
    let mut n = vecs[idx[0]];
    if let Some(s) = side {
        if dot(n, s) < 0.0 {
            n = mul(n, -1.0);
        }
    }
    let e1 = vecs[idx[2]];
    let e2 = cross(n, e1);
    Some((c, unit(e1), unit(e2), unit(n)))
}

/// Eigenvalues and unit eigenvectors of a symmetric 3 × 3 matrix (Jacobi rotations).
fn sym_eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [P; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= 1e-30 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-300) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() <= 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let vecs = [0, 1, 2].map(|j| [v[0][j], v[1][j], v[2][j]]);
    ([a[0][0], a[1][1], a[2][2]], vecs)
}

/// The weighted least-squares affine map taking `from[i]` to near `to[i]`; None when the points
/// lie on a line (the fit is not defined). `side`: a direction the source normal is turned to.
pub fn fit(from: &[P], to: &[P], w: &[f64], side: Option<P>) -> Option<Affine> {
    let (c, e1, e2, n) = frame(from, w, side)?;
    // Normal equations for the basis (1, u, v), shared by the three coordinates.
    let mut a = [[0.0; 3]; 3];
    let mut b = [[0.0; 3]; 3];
    for ((p, q), &wi) in from.iter().zip(to).zip(w) {
        let d = sub(*p, c);
        let phi = [1.0, dot(d, e1), dot(d, e2)];
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += wi * phi[i] * phi[j];
            }
            for k in 0..3 {
                b[i][k] += wi * phi[i] * q[k];
            }
        }
    }
    let x = solve3(a, b)?;
    let (d, m1, m2) = (x[0], x[1], x[2]);
    let mc = cross(m1, m2);
    let s = norm(mc).sqrt();
    if !(s > 0.0) {
        return None;
    }
    Some(Affine { c, e1, e2, n, d, m1, m2, mn: mul(unit(mc), s) })
}

/// Solve A X = B for a symmetric positive 3 × 3 A and three right-hand sides (rows of X).
fn solve3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> Option<[P; 3]> {
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    let scale = a[0][0] * a[1][1] * a[2][2];
    if !(det.abs() > 1e-14 * scale.abs()) {
        return None;
    }
    let mut x = [[0.0; 3]; 3];
    for k in 0..3 {
        for i in 0..3 {
            let mut m = a;
            for r in 0..3 {
                m[r][i] = b[r][k];
            }
            let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
            x[i][k] = d / det;
        }
    }
    Some(x)
}

/// Inverse-distance weights of the boundary points (squared distance, power 2) at `x`, for
/// spreading the fit's leftover at the boundary inside.
pub fn spread(x: P, boundary: &[P], left: &[P]) -> P {
    let mut acc = [0.0; 3];
    let mut ws = 0.0;
    for (b, r) in boundary.iter().zip(left) {
        let d2 = dot(sub(x, *b), sub(x, *b));
        if d2 <= 1e-300 {
            return *r;
        }
        let w = 1.0 / (d2 * d2);
        acc = add(acc, mul(*r, w));
        ws += w;
    }
    if ws > 0.0 { mul(acc, 1.0 / ws) } else { acc }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::hexmesh::geom::{dist, rotate};

    #[test]
    fn a_translated_rectangle_is_swept_exactly_and_a_turned_one_too() {
        // The rectangle (0,0,0)–(2,1,0) moved by (1,2,3); halfway the shift is
        // (0.5, 1, 1.5), and the fit leaves nothing over.
        let rect: Vec<P> = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let w = vec![1.0; rect.len()];
        for f in [0.5, 1.0] {
            let to: Vec<P> = rect.iter().map(|p| add(*p, mul([1.0, 2.0, 3.0], f))).collect();
            let a = fit(&rect, &to, &w, Some([0.0, 0.0, 1.0])).unwrap();
            for (p, q) in rect.iter().zip(&to) {
                assert!(dist(a.apply(*p), *q) < 1e-12, "boundary at {f}");
            }
            let inside = a.apply([0.7, 0.4, 0.0]);
            assert!(dist(inside, add([0.7, 0.4, 0.0], mul([1.0, 2.0, 3.0], f))) < 1e-12, "{inside:?}");
            // A point off the source plane moves the same way.
            assert!(dist(a.apply([0.7, 0.4, 0.2]), add([0.7, 0.4, 0.2], mul([1.0, 2.0, 3.0], f))) < 1e-12);
        }
        // Turned 40° about an axis in the source's plane (a revolve): exact as well.
        let (o, ax) = ([0.0, -3.0, 0.0], [1.0, 0.0, 0.0]);
        let to: Vec<P> = rect.iter().map(|p| rotate(*p, o, ax, 0.7)).collect();
        let a = fit(&rect, &to, &w, Some([0.0, 0.0, 1.0])).unwrap();
        for q in [[0.3, 0.2, 0.0], [1.9, 0.9, 0.0], [1.0, 0.5, 0.1]] {
            assert!(dist(a.apply(q), rotate(q, o, ax, 0.7)) < 1e-12);
        }
        // Points on a line give no fit.
        assert!(fit(&[[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], &[[0.0; 3]; 3], &[1.0; 3], None).is_none());
    }
}
