//! The solid the hex mesher reads (0.11.4): its vertices, edges on their curves and faces on
//! their surfaces, as a boundary representation reduced to what meshing needs. The geometry
//! engine's solids are read into this by `crates/cad`; the corpus builds it directly. Lengths are
//! in whatever unit the caller uses (metres from the window).

/// A point or a vector.
pub type P = [f64; 3];

pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: P, s: f64) -> P {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: P) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: P) -> P {
    let l = norm(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { a }
}
pub fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
pub fn dist(a: P, b: P) -> f64 {
    norm(sub(a, b))
}

/// Rotate `p` about the line through `o` along unit `a` by `t` radians (right-hand rule).
pub fn rotate(p: P, o: P, a: P, t: f64) -> P {
    let v = sub(p, o);
    let (c, s) = (t.cos(), t.sin());
    // Rodrigues: v cos t + (a × v) sin t + a (a·v)(1 − cos t).
    add(o, add(add(mul(v, c), mul(cross(a, v), s)), mul(a, dot(a, v) * (1.0 - c))))
}

/// A unit vector at right angles to `a`.
pub fn perp(a: P) -> P {
    let t = if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(a, t))
}

/// An edge's curve, run from its first vertex (fraction 0) to its second (fraction 1). Points
/// are placed by the fraction of the curve's length.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line { a: P, b: P },
    /// c + r (cos t · x + sin t · y) for t from `t0` to `t1` (x, y unit and at right angles;
    /// `t1` below `t0` runs the other way).
    Arc { c: P, x: P, y: P, r: f64, t0: f64, t1: f64 },
    /// Any other curve, as closely spaced points of it, with the length along it at each.
    Poly { pts: Vec<P>, cum: Vec<f64> },
}

impl Curve {
    /// A curve given by points along it (exact points of the true curve, closely spaced).
    pub fn poly(pts: Vec<P>) -> Curve {
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            let l = cum[cum.len() - 1] + dist(w[0], w[1]);
            cum.push(l);
        }
        Curve::Poly { pts, cum }
    }
    /// The point at fraction `s` of the length.
    pub fn at(&self, s: f64) -> P {
        match self {
            Curve::Line { a, b } => lerp(*a, *b, s),
            Curve::Arc { c, x, y, r, t0, t1 } => {
                let t = t0 + (t1 - t0) * s;
                add(*c, add(mul(*x, r * t.cos()), mul(*y, r * t.sin())))
            }
            Curve::Poly { pts, cum } => {
                let total = cum[cum.len() - 1];
                if pts.len() < 2 || total <= 0.0 {
                    return pts.first().copied().unwrap_or([0.0; 3]);
                }
                let want = s.clamp(0.0, 1.0) * total;
                let i = match cum.binary_search_by(|v| v.total_cmp(&want)) {
                    Ok(i) => i.min(pts.len() - 2),
                    Err(i) => i.saturating_sub(1).min(pts.len() - 2),
                };
                let d = cum[i + 1] - cum[i];
                lerp(pts[i], pts[i + 1], if d > 0.0 { (want - cum[i]) / d } else { 0.0 })
            }
        }
    }
    pub fn length(&self) -> f64 {
        match self {
            Curve::Line { a, b } => dist(*a, *b),
            Curve::Arc { r, t0, t1, .. } => r * (t1 - t0).abs(),
            Curve::Poly { cum, .. } => cum[cum.len() - 1],
        }
    }
    /// The circle the curve is an arc of: centre, axis (the right-hand rule along the curve's
    /// run), radius and the angle it turns through (positive).
    pub fn circle(&self) -> Option<(P, P, f64, f64)> {
        match self {
            Curve::Arc { c, x, y, r, t0, t1 } => {
                let ax = cross(*x, *y);
                Some((*c, if t1 >= t0 { ax } else { mul(ax, -1.0) }, *r, (t1 - t0).abs()))
            }
            _ => None,
        }
    }
    /// The fraction along an arc at the direction of `p` from its centre (arcs only).
    pub fn arc_frac(&self, p: P) -> Option<f64> {
        let Curve::Arc { c, x, y, t0, t1, .. } = self else { return None };
        let q = sub(p, *c);
        let t = dot(q, *y).atan2(dot(q, *x));
        let span = t1 - t0;
        let tau = std::f64::consts::TAU;
        // The turn from t0 the same way as the arc runs, in [0, 2π).
        let d = if span >= 0.0 { (t - t0).rem_euclid(tau) } else { (t0 - t).rem_euclid(tau) };
        Some(d / span.abs())
    }
}

/// A face's surface, for placing points on it.
#[derive(Clone, Debug, PartialEq)]
pub enum Surf {
    Plane { o: P, n: P },
    /// Axis through `o` along unit `a`.
    Cylinder { o: P, a: P, r: f64 },
    /// Apex, unit axis into the cone, half-angle (radians).
    Cone { apex: P, a: P, half: f64 },
    Sphere { c: P, r: f64 },
    /// Centre, unit axis, ring radius, tube radius.
    Torus { c: P, a: P, big: f64, small: f64 },
    /// A free-form surface: points are not placed on it (meshes that need it are refused).
    Other,
}

impl Surf {
    /// The nearest point of the surface to `p`.
    pub fn project(&self, p: P) -> P {
        match self {
            Surf::Plane { o, n } => sub(p, mul(*n, dot(sub(p, *o), *n))),
            Surf::Cylinder { o, a, r } => {
                let q = sub(p, *o);
                let h = dot(q, *a);
                let rad = sub(q, mul(*a, h));
                let l = norm(rad);
                if l <= 0.0 { return p; }
                add(add(*o, mul(*a, h)), mul(rad, r / l))
            }
            Surf::Cone { apex, a, half } => {
                let q = sub(p, *apex);
                let h = dot(q, *a);
                let rad = sub(q, mul(*a, h));
                let l = norm(rad);
                if l <= 0.0 { return p; }
                let g = add(mul(*a, half.cos()), mul(rad, half.sin() / l));
                add(*apex, mul(g, dot(q, g).max(0.0)))
            }
            Surf::Sphere { c, r } => {
                let q = sub(p, *c);
                let l = norm(q);
                if l <= 0.0 { return p; }
                add(*c, mul(q, r / l))
            }
            Surf::Torus { c, a, big, small } => {
                let q = sub(p, *c);
                let rad = sub(q, mul(*a, dot(q, *a)));
                let l = norm(rad);
                if l <= 0.0 { return p; }
                let k = add(*c, mul(rad, big / l));
                let d = sub(p, k);
                let ld = norm(d);
                if ld <= 0.0 { return p; }
                add(k, mul(d, small / ld))
            }
            Surf::Other => p,
        }
    }
    pub fn is_plane(&self) -> bool {
        matches!(self, Surf::Plane { .. })
    }
}

/// An edge between two vertices (the same one for a closed edge), on its curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub v: [usize; 2],
    pub curve: Curve,
    /// Its lasting name (`Body1/F2:side:l1|F2:top`), for seeds and messages.
    pub name: String,
}

/// A face: its loops of edges (each edge with whether the loop runs along it from its first
/// vertex), the outer loop first, and its surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub loops: Vec<Vec<(usize, bool)>>,
    pub surf: Surf,
    pub name: String,
}

/// One closed solid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topo {
    pub name: String,
    pub verts: Vec<P>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// The solid's volume from its geometry, when known.
    pub volume: Option<f64>,
}

impl Topo {
    /// The vertex a loop's use of an edge starts from.
    pub fn start(&self, (e, fwd): (usize, bool)) -> usize {
        self.edges[e].v[if fwd { 0 } else { 1 }]
    }
    pub fn end(&self, (e, fwd): (usize, bool)) -> usize {
        self.edges[e].v[if fwd { 1 } else { 0 }]
    }
    /// The point at fraction `s` along a use of an edge (in the use's direction).
    pub fn at(&self, (e, fwd): (usize, bool), s: f64) -> P {
        self.edges[e].curve.at(if fwd { s } else { 1.0 - s })
    }
    /// The faces each edge bounds.
    pub fn edge_faces(&self) -> Vec<Vec<usize>> {
        let mut out = vec![vec![]; self.edges.len()];
        for (f, face) in self.faces.iter().enumerate() {
            for lp in &face.loops {
                for &(e, _) in lp {
                    if !out[e].contains(&f) {
                        out[e].push(f);
                    }
                }
            }
        }
        out
    }
    /// A size for tolerances: the largest extent of the vertices and edge points.
    pub fn span(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        let mut take = |p: P| {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        };
        for v in &self.verts {
            take(*v);
        }
        for e in &self.edges {
            for i in 0..=8 {
                take(e.curve.at(i as f64 / 8.0));
            }
        }
        (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max).max(1e-300)
    }
    /// Points round a loop (each edge sampled), for its normal and area.
    pub fn loop_points(&self, lp: &[(usize, bool)], per: usize) -> Vec<P> {
        let mut out = vec![];
        for &u in lp {
            for i in 0..per {
                out.push(self.at(u, i as f64 / per as f64));
            }
        }
        out
    }
}

/// The area vector of a closed polygon (Newell): its normal by the right-hand rule round it,
/// as long as the area.
pub fn newell(pts: &[P]) -> P {
    let mut n = [0.0; 3];
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    mul(n, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_place_points_by_length_and_surfaces_take_points_onto_themselves() {
        let arc = Curve::Arc { c: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], r: 2.0, t0: 0.0, t1: std::f64::consts::FRAC_PI_2 };
        let m = arc.at(0.5);
        assert!((m[0] - 2f64.sqrt()).abs() < 1e-12 && (m[1] - 2f64.sqrt()).abs() < 1e-12);
        assert!((arc.length() - std::f64::consts::PI).abs() < 1e-12);
        assert!((arc.arc_frac([0.0, 5.0, 0.0]).unwrap() - 1.0).abs() < 1e-12);
        let poly = Curve::poly(vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 3.0, 0.0]]);
        assert_eq!(poly.at(0.25), [1.0, 0.0, 0.0]);
        assert!((poly.length() - 4.0).abs() < 1e-15);
        let cyl = Surf::Cylinder { o: [0.0; 3], a: [0.0, 0.0, 1.0], r: 1.0 };
        let p = cyl.project([3.0, 4.0, 7.0]);
        assert!((p[0] - 0.6).abs() < 1e-12 && (p[1] - 0.8).abs() < 1e-12 && p[2] == 7.0);
        let tor = Surf::Torus { c: [0.0; 3], a: [0.0, 0.0, 1.0], big: 3.0, small: 1.0 };
        let q = tor.project([5.0, 0.0, 0.0]);
        assert!((q[0] - 4.0).abs() < 1e-12);
        let cone = Surf::Cone { apex: [0.0; 3], a: [0.0, 0.0, 1.0], half: std::f64::consts::FRAC_PI_4 };
        let c = cone.project([1.0, 0.0, 0.0]);
        assert!((c[0] - 0.5).abs() < 1e-12 && (c[2] - 0.5).abs() < 1e-12);
        let r = rotate([1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
        assert!(r[0].abs() < 1e-15 && (r[1] - 1.0).abs() < 1e-15);
        let n = newell(&[[0.0; 3], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
        assert_eq!(n, [0.0, 0.0, 2.0]);
    }
}
