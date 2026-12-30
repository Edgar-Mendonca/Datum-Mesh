//! The geometric questions a Boolean asks: each analytic surface as an implicit function (its
//! signed distance, positive on the side its normal Sᵤ × Sᵥ points to, with its unit gradient),
//! the roots of a function along a parameter (sampled, then bisected; a near-zero minimum
//! between samples is searched by golden sections, so a tangent touch or two close roots are
//! not passed over), pieces of curves between parameters, and each face's chart: its loops in
//! its parameter plane (`mass::uv_face`) as polygons, to say whether a point of the surface is
//! inside the face, on its boundary or outside (Hoffmann, *Geometric and Solid Modeling*, 1989,
//! ch. 4: every incidence decided once, within one tolerance; point membership classification).

use crate::basics::{Bbox, Point3, Vec3};
use crate::brep::mass::{uv_face, UvFace};
use crate::brep::{CurveGeom, EId, FId, Solid, SurfGeom};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// The signed distance from a surface (positive along its natural normal Sᵤ × Sᵥ) and the unit
/// gradient there; `None` for a NURBS surface, which has no closed implicit form.
pub fn implicit(s: &SurfGeom, p: Point3) -> Option<(f64, Vec3)> {
    let radial = |f: &crate::basics::Frame, l: Vec3| -> (f64, Vec3) {
        let rho = l.x.hypot(l.y);
        let r = if rho > 0.0 { (f.x * l.x + f.y * l.y) / rho } else { f.x };
        (rho, r)
    };
    Some(match s {
        SurfGeom::Plane(pl) => (pl.height(p), pl.frame.z),
        SurfGeom::Cylinder(c) => {
            let (rho, r) = radial(&c.frame, c.frame.local(p));
            (rho - c.r, r)
        }
        SurfGeom::Cone(c) => {
            let l = c.frame.local(p);
            let (rho, r) = radial(&c.frame, l);
            let (sa, ca) = c.alpha.sin_cos();
            ((rho - c.r0) * ca - l.z * sa, r * ca - c.frame.z * sa)
        }
        SurfGeom::Sphere(sp) => {
            let d = p - sp.centre();
            let n = d.norm();
            (n - sp.r, if n > 0.0 { d / n } else { sp.frame.z })
        }
        SurfGeom::Torus(t) => {
            let l = t.frame.local(p);
            let (rho, r) = radial(&t.frame, l);
            let w = r * (rho - t.big_r) + t.frame.z * l.z;
            let n = w.norm();
            (n - t.r, if n > 0.0 { w / n } else { r })
        }
        SurfGeom::Nurbs(_) => return None,
    })
}

/// Whether the point lies on the surface, within `snap`.
pub fn on_surface(s: &SurfGeom, p: Point3, snap: f64) -> bool {
    implicit(s, p).is_some_and(|(d, _)| d.abs() <= snap)
}

/// The smallest radius of curvature of a surface near p (for marching steps); infinite for a
/// plane. A cone's grows with the distance from its apex.
pub fn local_radius(s: &SurfGeom, p: Point3) -> f64 {
    match s {
        SurfGeom::Plane(_) => f64::INFINITY,
        SurfGeom::Cylinder(c) => c.r,
        SurfGeom::Cone(c) => {
            let l = c.frame.local(p);
            l.x.hypot(l.y) / c.alpha.cos().max(1e-12)
        }
        SurfGeom::Sphere(sp) => sp.r,
        SurfGeom::Torus(t) => t.r,
        SurfGeom::Nurbs(_) => 0.0,
    }
}

/// Whether two surfaces are the same set of points (their faces may face either way).
pub fn same_surface(a: &SurfGeom, b: &SurfGeom, tol: &Tolerance, snap: f64) -> bool {
    let par = |x: Vec3, y: Vec3| x.cross(y).norm() <= 1e3 * tol.angular;
    let axis_dist = |o1: Point3, z1: Vec3, o2: Point3| (o2 - o1 - z1 * (o2 - o1).dot(z1)).norm();
    match (a, b) {
        (SurfGeom::Plane(p), SurfGeom::Plane(q)) => par(p.frame.z, q.frame.z) && p.height(q.frame.o).abs() <= snap,
        (SurfGeom::Cylinder(p), SurfGeom::Cylinder(q)) => par(p.frame.z, q.frame.z) && axis_dist(p.frame.o, p.frame.z, q.frame.o) <= snap && (p.r - q.r).abs() <= snap,
        (SurfGeom::Sphere(p), SurfGeom::Sphere(q)) => p.centre().dist(q.centre()) <= snap && (p.r - q.r).abs() <= snap,
        (SurfGeom::Cone(p), SurfGeom::Cone(q)) => {
            let apex = |c: &crate::surface::Cone| c.frame.o - c.frame.z * (c.r0 / c.alpha.tan().max(1e-300));
            p.frame.z.dot(q.frame.z) > 0.0 && par(p.frame.z, q.frame.z) && (p.alpha - q.alpha).abs() <= 1e3 * tol.angular && apex(p).dist(apex(q)) <= snap
        }
        (SurfGeom::Torus(p), SurfGeom::Torus(q)) => par(p.frame.z, q.frame.z) && p.frame.o.dist(q.frame.o) <= snap && (p.big_r - q.big_r).abs() <= snap && (p.r - q.r).abs() <= snap,
        _ => false,
    }
}

/// The roots of f on [a, b]: `n` samples, a bisection on each change of sign, and a golden
/// section search of every local minimum of |f| that does not change sign (two roots close
/// together, or a touch: a root where the minimum is within `ftol` of zero). Sorted.
pub fn roots(f: &dyn Fn(f64) -> f64, a: f64, b: f64, n: usize, ftol: f64) -> Vec<f64> {
    let n = n.max(2);
    let ts: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
    let fs: Vec<f64> = ts.iter().map(|&t| f(t)).collect();
    let mut out = vec![];
    let bisect = |mut lo: f64, mut hi: f64, mut flo: f64| -> f64 {
        for _ in 0..200 {
            let m = 0.5 * (lo + hi);
            if m <= lo || m >= hi {
                break;
            }
            let fm = f(m);
            if fm == 0.0 {
                return m;
            }
            if (fm < 0.0) == (flo < 0.0) {
                lo = m;
                flo = fm;
            } else {
                hi = m;
            }
        }
        0.5 * (lo + hi)
    };
    for i in 0..=n {
        if fs[i] == 0.0 {
            out.push(ts[i]);
        }
        if i < n && fs[i] != 0.0 && fs[i + 1] != 0.0 && (fs[i] < 0.0) != (fs[i + 1] < 0.0) {
            out.push(bisect(ts[i], ts[i + 1], fs[i]));
        }
    }
    // Minima of |f| between samples of one sign.
    for i in 0..=n {
        let lo = if i > 0 { i - 1 } else { 0 };
        let hi = (i + 1).min(n);
        if fs[i] == 0.0 || fs[lo].abs() < fs[i].abs() || fs[hi].abs() < fs[i].abs() || (fs[lo] < 0.0) != (fs[i] < 0.0) || (fs[hi] < 0.0) != (fs[i] < 0.0) {
            continue;
        }
        if lo == hi {
            continue;
        }
        let s = if fs[i] < 0.0 { -1.0 } else { 1.0 };
        let g = |t: f64| s * f(t);
        let (mut x0, mut x3) = (ts[lo], ts[hi]);
        let r = 0.5 * (5f64.sqrt() - 1.0);
        let (mut x1, mut x2) = (x3 - r * (x3 - x0), x0 + r * (x3 - x0));
        let (mut g1, mut g2) = (g(x1), g(x2));
        for _ in 0..80 {
            if g1 < g2 {
                x3 = x2;
                x2 = x1;
                g2 = g1;
                x1 = x3 - r * (x3 - x0);
                g1 = g(x1);
            } else {
                x0 = x1;
                x1 = x2;
                g1 = g2;
                x2 = x0 + r * (x3 - x0);
                g2 = g(x2);
            }
            if g1.min(g2) < 0.0 {
                break;
            }
        }
        let (xm, gm) = if g1 < g2 { (x1, g1) } else { (x2, g2) };
        if gm < 0.0 {
            out.push(bisect(ts[lo], xm, fs[lo]));
            out.push(bisect(xm, ts[hi], f(xm)));
        } else if gm <= ftol {
            out.push(xm);
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|x, y| (*x - *y).abs() <= 1e-13 * (b - a).abs().max(1e-300));
    out
}

/// The parameter of the point of curve c nearest p (p is taken to lie on it). Closed forms for
/// the line and the conics (the angle moved into the curve's range, or onto its nearer end).
pub fn param_of(c: &CurveGeom, p: Point3, tol: &Tolerance) -> f64 {
    match c {
        CurveGeom::Line(l) => (p - l.o).dot(l.d),
        CurveGeom::Circle(ci) => ci.closest(p, tol).0,
        CurveGeom::Ellipse(e) => {
            let l = e.frame.local(p);
            let t = e.t0 + ((l.y / e.b).atan2(l.x / e.a) - e.t0).rem_euclid(2.0 * PI);
            if t <= e.t1 + 1e-12 {
                return t.min(e.t1);
            }
            if e.point(e.t0).dist(p) <= e.point(e.t1).dist(p) { e.t0 } else { e.t1 }
        }
        CurveGeom::Nurbs(_) => closest(c, p, tol).0,
    }
}

/// The piece of c between parameters t0 < t1 (for a conic t1 may pass t0 + 2π's worth of its
/// range: the angle runs on).
pub fn sub_curve(c: &CurveGeom, t0: f64, t1: f64) -> Option<CurveGeom> {
    if t1.partial_cmp(&t0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    Some(match c {
        CurveGeom::Line(l) => CurveGeom::Line(Line { t0, t1, ..*l }),
        CurveGeom::Circle(ci) => CurveGeom::Circle(Circle { t0, t1, ..*ci }),
        CurveGeom::Ellipse(e) => CurveGeom::Ellipse(Ellipse { t0, t1, ..*e }),
        CurveGeom::Nurbs(n) => {
            let (a, b) = n.range();
            let eps = 1e-12 * (b - a);
            // A cut a hair from a knot is made at the knot: a span of next to no length would
            // leave its tangent to rounding.
            let near = |t: f64| n.knots.iter().copied().min_by(|x, y| (x - t).abs().total_cmp(&(y - t).abs())).filter(|k| (k - t).abs() <= 1e-9 * (b - a)).unwrap_or(t);
            let (t0, t1) = (near(t0), near(t1));
            let mut x = n.clone();
            if t1 < b - eps {
                x = x.split(t1)?.0;
            }
            if t0 > a + eps {
                x = x.split(t0)?.1;
            }
            CurveGeom::Nurbs(x)
        }
    })
}

/// The nearest point of a curve: in closed form for the line and the circle; for the others
/// Newton's method from the nearest of the curve's break points and the middles between them.
pub fn closest(c: &CurveGeom, p: Point3, tol: &Tolerance) -> (f64, Point3) {
    match c {
        CurveGeom::Line(l) => {
            let t = (p - l.o).dot(l.d).clamp(l.t0, l.t1);
            (t, l.point(t))
        }
        CurveGeom::Circle(ci) => ci.closest(p, tol),
        _ => {
            let cut = c.pieces();
            let mut best = (cut[0], f64::INFINITY);
            for w in cut.windows(2) {
                for t in [w[0], 0.5 * (w[0] + w[1])] {
                    let d = c.point(t).dist(p);
                    if d < best.1 {
                        best = (t, d);
                    }
                }
            }
            let (a, b) = c.range();
            let mut t = best.0;
            for _ in 0..30 {
                let d = c.curve().derivs(t, 2);
                let r = d[0] - p;
                let f = d[1].dot(r);
                let fp = d[2].dot(r) + d[1].norm2();
                if fp <= 0.0 {
                    break;
                }
                let next = (t - f / fp).clamp(a, b);
                let moved = (next - t).abs() * d[1].norm();
                t = next;
                if moved <= tol.linear * 1e-3 {
                    break;
                }
            }
            let q = c.point(t);
            [(t, q), (a, c.point(a)), (b, c.point(b))].into_iter().min_by(|x, y| x.1.dist(p).total_cmp(&y.1.dist(p))).unwrap()
        }
    }
}

/// Whether the curve's points lie on the surface (nine samples).
pub fn curve_on_surface(c: &CurveGeom, s: &SurfGeom, snap: f64) -> bool {
    let (a, b) = c.range();
    (0..=8).all(|k| on_surface(s, c.point(a + (b - a) * k as f64 / 8.0), snap))
}

/// Where a point is relative to a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loc {
    Inside,
    On,
    Outside,
}

/// A face's chart: its loops in its parameter plane as polygons (unwrapped, as the mass
/// properties take them), the boxes of its edges, and the edges themselves.
#[derive(Clone, Debug)]
pub struct Chart {
    pub surf: SurfGeom,
    pub sense: bool,
    pub uvf: UvFace,
    pub polys: Vec<Vec<[f64; 2]>>,
    pub bbox: Bbox,
    /// Each boundary edge with its box; `seam` if both its sides are in this face.
    pub edges: Vec<(EId, Bbox, bool)>,
}

/// Points of a piece of a loop in the chart, from its start to just before its end.
pub fn piece_uv(uvf: &UvFace, pc: &crate::brep::mass::UvPiece, ta: f64, tb: f64, per: usize, tol: &Tolerance) -> Vec<[f64; 2]> {
    // Steps no longer than the anchors' (an eighth of a turn at most on the conics).
    let (lo, hi) = (pc.ta.min(pc.tb), pc.ta.max(pc.tb));
    let span = (hi - lo).max(1e-300);
    let nanch = pc.anchors.len().max(2) - 1;
    let n = (((tb - ta).abs() / span * nanch as f64).ceil() as usize).max(1) * per;
    (0..n).map(|i| uvf.uv_at(pc, ta + (tb - ta) * i as f64 / n as f64, tol)).collect()
}

impl Chart {
    pub fn new(s: &Solid, f: FId, tol: &Tolerance) -> Option<Chart> {
        let uvf = uv_face(s, f, tol)?;
        let mut polys = vec![];
        for (_, pcs) in &uvf.loops {
            let mut poly = vec![];
            for pc in pcs {
                let per = match pc.curve {
                    CurveGeom::Line(_) => 1,
                    CurveGeom::Nurbs(_) => 2,
                    _ => 8,
                };
                poly.extend(piece_uv(&uvf, pc, pc.ta, pc.tb, per, tol));
            }
            polys.push(poly);
        }
        let mut edges = vec![];
        let mut bbox = Bbox::default();
        for &l in &s.f(f).loops {
            for h in s.loop_hes(l) {
                let e = s.h(h).edge?;
                if edges.iter().any(|x: &(EId, Bbox, bool)| x.0 == e) {
                    continue;
                }
                let c = s.e(e).curve.as_ref()?;
                let (a, b) = c.range();
                let bb = Bbox::of((0..=32).map(|k| c.point(a + (b - a) * k as f64 / 32.0)));
                // Samples fall short of a curve's extremes by its sagitta: a margin over that.
                let bb = bb.expanded(0.01 * bb.diagonal());
                bbox = bbox.union(&bb);
                let seam = s.face_of(s.mate(h)) == f;
                edges.push((e, bb, seam));
            }
        }
        // A sphere's or torus's face reaches past its edges' box.
        if matches!(uvf.surf, SurfGeom::Sphere(_) | SurfGeom::Torus(_) | SurfGeom::Nurbs(_)) {
            bbox = bbox.union(&s.bbox());
            if let SurfGeom::Sphere(sp) = &uvf.surf {
                bbox = bbox.union(&Bbox::of([sp.centre() - Vec3 { x: sp.r, y: sp.r, z: sp.r }, sp.centre() + Vec3 { x: sp.r, y: sp.r, z: sp.r }]));
            }
        }
        if let SurfGeom::Cylinder(_) | SurfGeom::Cone(_) = &uvf.surf {
            // The face bulges out between its edges: sample its middle too.
            for poly in &polys {
                for w in poly.iter().step_by(4) {
                    bbox.add(uvf.derivs(w[0], w[1]).p);
                }
            }
        }
        let bbox = bbox.expanded(0.01 * bbox.diagonal());
        Some(Chart { surf: uvf.surf.clone(), sense: uvf.sense, uvf: uvf.clone(), polys, bbox, edges })
    }

    /// The parity of the polygons' crossings at (u, v), tried a period either way.
    pub fn inside_uv(&self, uv: [f64; 2]) -> bool {
        let pu = self.uvf.periods[0];
        let pv = self.uvf.periods[1];
        let shifts = |p: Option<f64>| -> Vec<f64> { p.map_or(vec![0.0], |p| vec![0.0, p, -p, 2.0 * p, -2.0 * p]) };
        for du in shifts(pu) {
            for dv in shifts(pv) {
                if inside_polys(&self.polys, [uv[0] + du, uv[1] + dv]) {
                    return true;
                }
            }
        }
        false
    }

    /// Where a point of the face's surface is: on the boundary (within `snap` of an edge),
    /// inside or outside.
    pub fn locate(&self, s: &Solid, p: Point3, snap: f64, tol: &Tolerance) -> Loc {
        if !self.bbox.contains(p, snap * 4.0) {
            return Loc::Outside;
        }
        for (e, bb, _) in &self.edges {
            if !bb.contains(p, snap * 4.0) {
                continue;
            }
            let c = s.e(*e).curve.as_ref().unwrap();
            if closest(c, p, tol).1.dist(p) <= snap {
                return Loc::On;
            }
        }
        let (u, v) = self.surf.uv(p, tol);
        if self.inside_uv([u, v]) { Loc::Inside } else { Loc::Outside }
    }

    /// The face's outward unit normal at a point of its surface.
    pub fn normal(&self, p: Point3) -> Option<Vec3> {
        let (_, g) = implicit(&self.surf, p)?;
        Some(if self.sense { g } else { -g })
    }
}

/// Whether (u, v) is inside the polygons by the parity of the crossings of a ray along +u.
pub fn inside_polys(polys: &[Vec<[f64; 2]>], q: [f64; 2]) -> bool {
    let mut c = false;
    for poly in polys {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            if (a[1] > q[1]) != (b[1] > q[1]) {
                let x = a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > q[0] {
                    c = !c;
                }
            }
        }
    }
    c
}

/// ½ Σ (uᵢ vᵢ₊₁ − uᵢ₊₁ vᵢ): the polygon's signed area.
pub fn poly_area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1]).sum::<f64>() / 2.0
}

/// A point well inside the region bounded by the polygons (the outer first): of the middles of
/// the spans inside on a few lines of constant v, the one farthest from the boundary.
pub fn interior_point(polys: &[Vec<[f64; 2]>]) -> Option<[f64; 2]> {
    let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in polys.iter().flatten() {
        v0 = v0.min(q[1]);
        v1 = v1.max(q[1]);
    }
    if v1.partial_cmp(&v0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let seg = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
    };
    let clear = |p: [f64; 2]| -> f64 { polys.iter().flat_map(|poly| (0..poly.len()).map(move |i| seg(p, poly[i], poly[(i + 1) % poly.len()]))).fold(f64::INFINITY, f64::min) };
    let mut best: Option<(f64, [f64; 2])> = None;
    for j in 0..23 {
        let k = (0.5 + 0.618_033_988_75 * j as f64).fract() * 0.98 + 0.01;
        let v = v0 + (v1 - v0) * k;
        let mut xs = vec![];
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                if (a[1] > v) != (b[1] > v) {
                    xs.push(a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for w in xs.windows(2) {
            let m = [0.5 * (w[0] + w[1]), v];
            if w[1] > w[0] && inside_polys(polys, m) {
                let c = clear(m);
                if best.is_none_or(|b| c > b.0) {
                    best = Some((c, m));
                }
            }
        }
    }
    best.map(|b| b.1)
}
