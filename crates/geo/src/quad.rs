//! Numerical integration for lengths, areas and volumes: adaptive Gauss–Kronrod (7 Gauss points
//! inside 15 Kronrod points; the difference of the two estimates is the error estimate, and an
//! interval whose error is too large is halved), and fixed Gauss–Legendre rules in one and two
//! parameters. Nodes and weights of G7–K15: Kronrod (1965), as tabulated in Piessens et al.,
//! *QUADPACK* (1983). Gauss–Legendre nodes found by Newton's method on Pₙ (Abramowitz and Stegun
//! §25.4.29; Press et al., *Numerical Recipes*, §4.5).

const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];
/// Gauss weights for the nodes XGK[1], XGK[3], XGK[5] and 0.
const WG: [f64; 4] = [0.129_484_966_168_869_7, 0.279_705_391_489_276_7, 0.381_830_050_505_118_9, 0.417_959_183_673_469_4];

fn gk15(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64) -> (f64, f64) {
    let (c, h) = ((a + b) / 2.0, (b - a) / 2.0);
    let fc = f(c);
    let (mut k, mut g) = (WGK[7] * fc, WG[3] * fc);
    for i in 0..7 {
        let s = f(c - h * XGK[i]) + f(c + h * XGK[i]);
        k += WGK[i] * s;
        if i % 2 == 1 {
            g += WG[i / 2] * s;
        }
    }
    (k * h, (k - g).abs() * h)
}

/// ∫ f from `a` to `b` to within about `tol` (absolute), halving intervals up to 30 times.
pub fn integrate(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, tol: f64) -> f64 {
    fn go(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, tol: f64, depth: u32) -> f64 {
        let (v, e) = gk15(f, a, b);
        if e <= tol || depth == 0 || (b - a).abs() < 1e-14 * (a.abs() + b.abs()) {
            return v;
        }
        let m = (a + b) / 2.0;
        go(f, a, m, tol / 2.0, depth - 1) + go(f, m, b, tol / 2.0, depth - 1)
    }
    if a == b {
        return 0.0;
    }
    go(f, a, b, tol.max(1e-300), 30)
}

/// The n-point Gauss–Legendre rule on [−1, 1]: (nodes, weights).
pub fn gauss_legendre(n: usize) -> (Vec<f64>, Vec<f64>) {
    let (mut x, mut w) = (vec![0.0; n], vec![0.0; n]);
    for i in 0..n.div_ceil(2) {
        let mut z = (std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut dp = 1.0;
        for _ in 0..100 {
            let (mut p1, mut p2) = (1.0, 0.0);
            for j in 0..n {
                let p3 = p2;
                p2 = p1;
                p1 = ((2 * j + 1) as f64 * z * p2 - j as f64 * p3) / (j + 1) as f64;
            }
            dp = n as f64 * (z * p1 - p2) / (z * z - 1.0);
            let dz = p1 / dp;
            z -= dz;
            if dz.abs() < 1e-16 {
                break;
            }
        }
        x[i] = -z;
        x[n - 1 - i] = z;
        w[i] = 2.0 / ((1.0 - z * z) * dp * dp);
        w[n - 1 - i] = w[i];
    }
    (x, w)
}

/// ∫∫ f over the cells of a grid given by its break lines in u and v, each cell split `sub` ×
/// `sub` and integrated with an n × n Gauss–Legendre rule.
pub fn integrate_2d(f: &mut dyn FnMut(f64, f64) -> f64, us: &[f64], vs: &[f64], sub: usize, n: usize) -> f64 {
    let (x, w) = gauss_legendre(n);
    let split = |b: &[f64]| -> Vec<f64> {
        let mut out = vec![];
        for p in b.windows(2) {
            for k in 0..sub {
                out.push(p[0] + (p[1] - p[0]) * k as f64 / sub as f64);
            }
        }
        out.extend(b.last());
        out
    };
    let (us, vs) = (split(us), split(vs));
    let mut sum = 0.0;
    for a in us.windows(2) {
        let (cu, hu) = ((a[0] + a[1]) / 2.0, (a[1] - a[0]) / 2.0);
        for b in vs.windows(2) {
            let (cv, hv) = ((b[0] + b[1]) / 2.0, (b[1] - b[0]) / 2.0);
            for i in 0..n {
                for j in 0..n {
                    sum += w[i] * w[j] * hu * hv * f(cu + hu * x[i], cv + hv * x[j]);
                }
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_integrate_known_functions() {
        let mut f = |x: f64| x.sin();
        assert!((integrate(&mut f, 0.0, std::f64::consts::PI, 1e-14) - 2.0).abs() < 1e-14);
        let mut g = |x: f64| x.sqrt();
        assert!((integrate(&mut g, 0.0, 1.0, 1e-13) - 2.0 / 3.0).abs() < 1e-12);
        for n in [1, 2, 5, 16, 20] {
            let (x, w) = gauss_legendre(n);
            assert!((w.iter().sum::<f64>() - 2.0).abs() < 1e-14);
            // Exact for x^(2n−2).
            let s: f64 = x.iter().zip(&w).map(|(x, w)| w * x.powi(2 * n as i32 - 2)).sum();
            assert!((s - 2.0 / (2 * n - 1) as f64).abs() < 1e-13, "{n}");
        }
        let mut h = |u: f64, v: f64| u * u * v;
        assert!((integrate_2d(&mut h, &[0.0, 1.0], &[0.0, 2.0], 2, 4) - 2.0 / 3.0).abs() < 1e-14);
    }
}
