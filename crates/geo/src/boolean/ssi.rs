//! Surface–surface intersection. In closed form where the surfaces allow it (Hoffmann 1989,
//! §§ 7.2–7.3; Patrikalakis and Maekawa 2002, § 5.4): plane with plane (a line), cylinder (a
//! circle, an ellipse, one or two lines), sphere and a cone square to its axis (circles);
//! parallel cylinders (lines); two cylinders of one radius whose axes cross (two ellipses, in
//! the planes bisecting the axes: the curves of the Steinmetz solid); two spheres; a sphere, a
//! cone or a cylinder on one axis with another (circles); a plane with a torus square to or
//! along its axis (circles). Every other pair of analytic surfaces is traced by marching
//! (Patrikalakis and Maekawa § 5.8.2): from a point on both surfaces, a step along the tangent
//! ∇f × ∇g, then Newton's method back onto both (the least change that satisfies the two
//! equations), and the points joined by cubic pieces with the exact tangents (Hermite form,
//! as Bézier segments; Piegl and Tiller § 9.3.5), refined until each piece's middle is within
//! the fitting tolerance of both surfaces. Curves are given whole, or long enough to cross the
//! region where the faces are; the caller keeps what lies on both faces.

use super::geom::{implicit, local_radius, same_surface};
use crate::basics::{Bbox, Frame, Point3, Vec3};
use crate::brep::{CurveGeom, SurfGeom};
use crate::curve::{Circle, Line};
use crate::intersect::{plane_cylinder, plane_plane, plane_sphere, PlanePlane, Section};
use crate::nurbs::{hom, NurbsCurve};
use crate::surface::Plane;
use crate::tol::Tolerance;

/// What two surfaces have in common.
#[derive(Clone, Debug)]
pub enum Ssi {
    /// The same surface.
    Coincident,
    Curves(Vec<CurveGeom>),
}

/// How the intersection is asked for: the region of interest (both faces' boxes), the
/// snapping distance, the fitting tolerance for marched curves and the points known to lie on
/// both surfaces (from the faces' edges) where marching starts.
pub struct Ask<'a> {
    pub region: Bbox,
    pub tol: Tolerance,
    pub snap: f64,
    pub fit: f64,
    pub seeds: &'a [Point3],
}

fn line_across(o: Point3, d: Vec3, region: &Bbox) -> CurveGeom {
    let c = region.centre();
    let m = (c - o).dot(d);
    let l = region.diagonal() * 0.75 + 1e-9;
    CurveGeom::Line(Line { o, d, t0: m - l, t1: m + l })
}

fn circle_about(centre: Point3, z: Vec3, x_hint: Vec3, r: f64) -> Option<CurveGeom> {
    Some(CurveGeom::Circle(Circle::full(Frame::new(centre, z, x_hint)?, r)))
}

/// The intersection of two analytic surfaces.
pub fn intersect(a: &SurfGeom, b: &SurfGeom, ask: &Ask) -> Result<Ssi, String> {
    if matches!(a, SurfGeom::Nurbs(_)) || matches!(b, SurfGeom::Nurbs(_)) {
        return Err("a face on a free-form (NURBS) surface cannot be cut yet".into());
    }
    if same_surface(a, b, &ask.tol, ask.snap) {
        return Ok(Ssi::Coincident);
    }
    match closed_form(a, b, ask).or_else(|| closed_form(b, a, ask)) {
        Some(c) => Ok(Ssi::Curves(c)),
        None => march(a, b, ask).map(Ssi::Curves),
    }
}

fn sections(s: Section, region: &Bbox) -> Vec<CurveGeom> {
    match s {
        Section::None | Section::Point(_) => vec![],
        Section::Line(l) => vec![line_across(l.o, l.d, region)],
        Section::Lines(l, m) => vec![line_across(l.o, l.d, region), line_across(m.o, m.d, region)],
        Section::Circle(c) => vec![CurveGeom::Circle(c)],
        Section::Ellipse(e) => vec![CurveGeom::Ellipse(e)],
    }
}

/// The distance between the lines o1 + s z1 and o2 + t z2 and the point halfway between their
/// nearest points (`None` if parallel).
fn axes_meet(o1: Point3, z1: Vec3, o2: Point3, z2: Vec3) -> Option<(f64, Point3)> {
    let n = z1.cross(z2);
    let nn = n.norm2();
    if nn <= 1e-24 {
        return None;
    }
    let w = o2 - o1;
    let s = w.cross(z2).dot(n) / nn;
    let t = w.cross(z1).dot(n) / nn;
    let (p, q) = (o1 + z1 * s, o2 + z2 * t);
    Some((p.dist(q), (p + q) * 0.5))
}

/// The pairs answered in closed form, a first; `None` sends the pair to marching.
fn closed_form(a: &SurfGeom, b: &SurfGeom, ask: &Ask) -> Option<Vec<CurveGeom>> {
    let (tol, snap, region) = (&ask.tol, ask.snap, &ask.region);
    let tsec = Tolerance { linear: snap, angular: tol.angular * 1e3 };
    match (a, b) {
        (SurfGeom::Plane(p), SurfGeom::Plane(q)) => Some(match plane_plane(p, q, &tsec) {
            PlanePlane::Line { p: o, d } => vec![line_across(o, d, region)],
            _ => vec![],
        }),
        (SurfGeom::Plane(p), SurfGeom::Cylinder(c)) => Some(sections(plane_cylinder(p, c, &tsec), region)),
        (SurfGeom::Plane(p), SurfGeom::Sphere(s)) => Some(sections(plane_sphere(p, s, &tsec), region)),
        (SurfGeom::Plane(p), SurfGeom::Cone(c)) => {
            if !tsec.parallel(p.frame.z, c.frame.z) {
                return None;
            }
            let h = c.frame.local(p.frame.o).z;
            let rho = c.r0 + h * c.alpha.tan();
            Some(if rho > snap { circle_about(c.frame.at(0.0, 0.0, h), c.frame.z, c.frame.x, rho).into_iter().collect() } else { vec![] })
        }
        (SurfGeom::Plane(p), SurfGeom::Torus(t)) => {
            if tsec.parallel(p.frame.z, t.frame.z) {
                let h = t.frame.local(p.frame.o).z;
                if h.abs() >= t.r - snap {
                    return Some(vec![]);
                }
                let w = (t.r * t.r - h * h).sqrt();
                let c = t.frame.at(0.0, 0.0, h);
                return Some([t.big_r - w, t.big_r + w].iter().filter_map(|&r| circle_about(c, t.frame.z, t.frame.x, r)).collect());
            }
            if tsec.perpendicular(p.frame.z, t.frame.z) && p.height(t.frame.o).abs() <= snap {
                let x = p.frame.z.cross(t.frame.z).unit()?;
                return Some([1.0, -1.0].iter().filter_map(|&s| circle_about(t.frame.o + x * (s * t.big_r), p.frame.z, x, t.r)).collect());
            }
            None
        }
        (SurfGeom::Cylinder(c), SurfGeom::Cylinder(d)) => {
            if tsec.parallel(c.frame.z, d.frame.z) {
                let l = c.frame.local(d.frame.o);
                let dd = l.x.hypot(l.y);
                if dd <= snap || dd > c.r + d.r + snap || dd < (c.r - d.r).abs() - snap {
                    return Some(vec![]);
                }
                let ux = (c.frame.x * l.x + c.frame.y * l.y) / dd;
                let uy = c.frame.z.cross(ux);
                let x = (dd * dd + c.r * c.r - d.r * d.r) / (2.0 * dd);
                let y2 = c.r * c.r - x * x;
                let pts: Vec<f64> = if y2 <= (snap * c.r).max(0.0) { vec![0.0] } else { vec![-y2.sqrt(), y2.sqrt()] };
                return Some(pts.iter().map(|&y| line_across(c.frame.o + ux * x + uy * y, c.frame.z, region)).collect());
            }
            let (dist, m) = axes_meet(c.frame.o, c.frame.z, d.frame.o, d.frame.z)?;
            if dist <= snap && (c.r - d.r).abs() <= snap {
                // Two ellipses, in the planes through the crossing point square to z1 ∓ z2.
                let mut out = vec![];
                for n in [c.frame.z - d.frame.z, c.frame.z + d.frame.z] {
                    let pl = Plane::new(Frame::with_z(m, n)?, (0.0, 0.0), (0.0, 0.0));
                    out.extend(sections(plane_cylinder(&pl, c, &tsec), region));
                }
                return Some(out);
            }
            None
        }
        (SurfGeom::Sphere(s), SurfGeom::Sphere(q)) => {
            let w = q.centre() - s.centre();
            let d = w.norm();
            if d <= snap || d >= s.r + q.r - snap || d <= (s.r - q.r).abs() + snap {
                return Some(vec![]);
            }
            let z = w / d;
            let x = (d * d + s.r * s.r - q.r * q.r) / (2.0 * d);
            Some(circle_about(s.centre() + z * x, z, s.frame.x, (s.r * s.r - x * x).sqrt()).into_iter().collect())
        }
        (SurfGeom::Sphere(s), SurfGeom::Cylinder(c)) => {
            let l = c.frame.local(s.centre());
            if l.x.hypot(l.y) > snap {
                return None;
            }
            if s.r <= c.r + snap {
                return Some(vec![]);
            }
            let w = (s.r * s.r - c.r * c.r).sqrt();
            Some([l.z - w, l.z + w].iter().filter_map(|&z| circle_about(c.frame.at(0.0, 0.0, z), c.frame.z, c.frame.x, c.r)).collect())
        }
        (SurfGeom::Sphere(s), SurfGeom::Cone(c)) => {
            let l = c.frame.local(s.centre());
            if l.x.hypot(l.y) > snap {
                return None;
            }
            let t = c.alpha.tan();
            // (r0 + z t)² + (z − zc)² = R².
            let (qa, qb, qc) = (1.0 + t * t, 2.0 * (c.r0 * t - l.z), c.r0 * c.r0 + l.z * l.z - s.r * s.r);
            let disc = qb * qb - 4.0 * qa * qc;
            if disc <= 0.0 {
                return Some(vec![]);
            }
            let sq = disc.sqrt();
            Some([(-qb - sq) / (2.0 * qa), (-qb + sq) / (2.0 * qa)].iter().filter(|&&z| c.r0 + z * t > snap).filter_map(|&z| circle_about(c.frame.at(0.0, 0.0, z), c.frame.z, c.frame.x, c.r0 + z * t)).collect())
        }
        (SurfGeom::Cone(c), SurfGeom::Cylinder(d)) => {
            if !tsec.parallel(c.frame.z, d.frame.z) {
                return None;
            }
            let l = c.frame.local(d.frame.o);
            if l.x.hypot(l.y) > snap {
                return None;
            }
            let t = c.alpha.tan();
            if t.abs() <= 1e-12 {
                return Some(vec![]);
            }
            let z = (d.r - c.r0) / t;
            Some(circle_about(c.frame.at(0.0, 0.0, z), c.frame.z, c.frame.x, d.r).into_iter().collect())
        }
        (SurfGeom::Cone(c), SurfGeom::Cone(d)) => {
            if !tsec.parallel(c.frame.z, d.frame.z) {
                return None;
            }
            let l = c.frame.local(d.frame.o);
            if l.x.hypot(l.y) > snap {
                return None;
            }
            // In c's frame: ρ = r0c + z tc and ρ = r0d + s (z − h) td, s = ±1 for d's direction.
            let s = c.frame.z.dot(d.frame.z).signum();
            let (tc, td) = (c.alpha.tan(), d.alpha.tan());
            let den = tc - s * td;
            if den.abs() <= 1e-12 {
                return Some(vec![]);
            }
            let z = (d.r0 - s * l.z * td - c.r0) / den;
            let rho = c.r0 + z * tc;
            Some(if rho > snap { circle_about(c.frame.at(0.0, 0.0, z), c.frame.z, c.frame.x, rho).into_iter().collect() } else { vec![] })
        }
        _ => None,
    }
}

/// Newton's method onto both surfaces: the least move that zeroes both distances, to rounding.
fn onto(a: &SurfGeom, b: &SurfGeom, mut p: Point3, size: f64) -> Option<Point3> {
    for _ in 0..40 {
        let ((fa, ga), (fb, gb)) = (implicit(a, p)?, implicit(b, p)?);
        if fa.abs().max(fb.abs()) <= 1e-15 * size {
            return Some(p);
        }
        let c = ga.dot(gb);
        let det = 1.0 - c * c;
        if det <= 1e-14 {
            return None;
        }
        let l0 = (fa - c * fb) / det;
        let l1 = (fb - c * fa) / det;
        p = p - ga * l0 - gb * l1;
    }
    let ((fa, _), (fb, _)) = (implicit(a, p)?, implicit(b, p)?);
    (fa.abs().max(fb.abs()) <= 1e-12 * size).then_some(p)
}

fn tangent(a: &SurfGeom, b: &SurfGeom, p: Point3) -> Option<Vec3> {
    let ((_, ga), (_, gb)) = (implicit(a, p)?, implicit(b, p)?);
    let t = ga.cross(gb);
    (t.norm() > 1e-6).then(|| t / t.norm())
}

fn seg_dist(p: Point3, a: Point3, b: Point3) -> (f64, f64) {
    let d = b - a;
    let t = if d.norm2() > 0.0 { ((p - a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 };
    ((a + d * t).dist(p), t)
}

/// The branches through the seeds, traced and fitted.
fn march(a: &SurfGeom, b: &SurfGeom, ask: &Ask) -> Result<Vec<CurveGeom>, String> {
    let size = ask.region.diagonal().max(1e-300);
    let hmax = size / 40.0;
    // The step: a twentieth of the smaller radius of curvature there.
    let step = |p: Point3| (0.05 * local_radius(a, p).min(local_radius(b, p))).min(hmax).max(size * 1e-6);
    let region = ask.region.expanded(size * 0.02);
    let mut branches: Vec<(Vec<Point3>, bool)> = vec![];
    for &s0 in ask.seeds {
        let Some(s) = onto(a, b, s0, size) else { continue };
        if !region.contains(s, 0.0) {
            continue;
        }
        let h0 = step(s);
        if branches.iter().any(|(pts, _)| pts.windows(2).any(|w| seg_dist(s, w[0], w[1]).0 <= 0.5 * h0.max(w[0].dist(w[1])))) {
            continue;
        }
        let Some(t0) = tangent(a, b, s) else {
            return Err("the two surfaces touch tangentially where they meet".into());
        };
        let trace = |dir: f64| -> Result<(Vec<Point3>, bool), String> {
            let mut pts = vec![s];
            let mut d = t0 * dir;
            let mut h = h0;
            loop {
                let p = *pts.last().unwrap();
                let hp = step(p);
                h = h.min(hp);
                let Some(mut t) = tangent(a, b, p) else { return Err("the two surfaces touch tangentially where they meet".into()) };
                if t.dot(d) < 0.0 {
                    t = -t;
                }
                let Some(q) = onto(a, b, p + t * h, size) else {
                    h *= 0.5;
                    if h < hp * 1e-3 {
                        return Err("marching along where the surfaces meet did not converge".into());
                    }
                    continue;
                };
                let tq = tangent(a, b, q).map(|x| if x.dot(t) < 0.0 { -x } else { x });
                let turn = tq.map_or(1.0, |x| x.angle(t));
                if (q.dist(p) < 0.3 * h || turn > 0.25) && h > hp * 1e-3 {
                    h *= 0.5;
                    continue;
                }
                if pts.len() > 3 && seg_dist(s, p, q).0 <= 0.6 * h {
                    pts.push(s);
                    return Ok((pts, true));
                }
                pts.push(q);
                d = q - p;
                h = (h * 1.5).min(step(q));
                if !region.contains(q, 0.0) {
                    return Ok((pts, false));
                }
                if pts.len() > 50_000 {
                    return Err("the curve where the surfaces meet is too long to trace".into());
                }
            }
        };
        let (fwd, closed) = trace(1.0)?;
        let pts = if closed {
            fwd
        } else {
            let (back, _) = trace(-1.0)?;
            back.into_iter().rev().chain(fwd.into_iter().skip(1)).collect()
        };
        branches.push((pts, closed));
    }
    let mut out = vec![];
    for (mut pts, closed) in branches {
        // The known points on the branch become nodes of it.
        for &s0 in ask.seeds {
            let Some(s) = onto(a, b, s0, size) else { continue };
            if s.dist(s0) > ask.snap {
                continue;
            }
            let (i, (d, t)) = match pts.windows(2).enumerate().map(|(i, w)| (i, seg_dist(s, w[0], w[1]))).min_by(|x, y| x.1 .0.total_cmp(&y.1 .0)) {
                Some(x) => x,
                None => continue,
            };
            let hs = step(s);
            if d > hs {
                continue;
            }
            let near = |p: Point3| p.dist(s) <= hs * 0.05;
            if near(pts[i]) {
                pts[i] = s;
                if closed && i == 0 {
                    *pts.last_mut().unwrap() = s;
                }
            } else if near(pts[i + 1]) {
                pts[i + 1] = s;
                if closed && i + 1 == pts.len() - 1 {
                    pts[0] = s;
                }
            } else if t > 0.0 && t < 1.0 {
                pts.insert(i + 1, s);
            }
        }
        // Fitted to a fraction of the tolerance of the curve's own size, which the result is
        // at least as large as.
        let own = crate::basics::Bbox::of(pts.iter().copied()).diagonal();
        let f = (0.25 * crate::tol::Tolerance::for_size(own).linear).min(ask.fit);
        out.push(CurveGeom::Nurbs(fit(a, b, pts, f, size)?));
    }
    Ok(out)
}

/// The points joined by cubic Hermite pieces with the surfaces' exact tangents, each piece
/// split until its middle is within `fit` of both surfaces.
fn fit(a: &SurfGeom, b: &SurfGeom, mut pts: Vec<Point3>, fit: f64, size: f64) -> Result<NurbsCurve, String> {
    pts.dedup_by(|x, y| x.dist(*y) <= 1e-12 * size);
    if pts.len() < 2 {
        return Err("the curve where the surfaces meet is a point".into());
    }
    let bezier = |p0: Point3, t0: Vec3, p1: Point3, t1: Vec3| -> [Point3; 4] {
        let d = p0.dist(p1);
        [p0, p0 + t0 * (d / 3.0), p1 - t1 * (d / 3.0), p1]
    };
    let tangents = |pts: &[Point3]| -> Result<Vec<Vec3>, String> {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let t = tangent(a, b, pts[i]).ok_or("the two surfaces touch tangentially where they meet")?;
                let along = if i + 1 < n { pts[i + 1] - pts[i] } else { pts[i] - pts[i - 1] };
                Ok(if t.dot(along) < 0.0 { -t } else { t })
            })
            .collect()
    };
    for _ in 0..16 {
        let ts = tangents(&pts)?;
        let mut worse = vec![];
        for i in 0..pts.len() - 1 {
            let c = bezier(pts[i], ts[i], pts[i + 1], ts[i + 1]);
            let m = (c[0] + c[1] * 3.0 + c[2] * 3.0 + c[3]) * 0.125;
            let e = implicit(a, m).map_or(f64::INFINITY, |x| x.0.abs()).max(implicit(b, m).map_or(f64::INFINITY, |x| x.0.abs()));
            if e > fit {
                worse.push((i, m));
            }
        }
        if worse.is_empty() {
            let mut knots = vec![0.0; 4];
            let mut cps = vec![hom(pts[0], 1.0)];
            let mut s = 0.0;
            for i in 0..pts.len() - 1 {
                let c = bezier(pts[i], ts[i], pts[i + 1], ts[i + 1]);
                s += pts[i].dist(pts[i + 1]);
                cps.extend([hom(c[1], 1.0), hom(c[2], 1.0), hom(c[3], 1.0)]);
                knots.extend(if i + 2 < pts.len() { vec![s; 3] } else { vec![s; 4] });
            }
            return Ok(NurbsCurve { degree: 3, knots, pw: cps });
        }
        for (i, m) in worse.into_iter().rev() {
            let q = onto(a, b, m, size).ok_or("fitting the curve where the surfaces meet did not converge")?;
            pts.insert(i + 1, q);
        }
    }
    Err("the curve where the surfaces meet could not be fitted closely enough".into())
}

/// Points on both surfaces found along lines of a grid over a box of the first surface's
/// parameters: where the second's distance changes sign, bisected and moved onto both.
pub fn grid_seeds(a: &SurfGeom, b: &SurfGeom, uv: [(f64, f64); 2], size: f64) -> Vec<Point3> {
    let mut out = vec![];
    let (nl, ns) = (24, 64);
    let s = a.surface();
    for dir in 0..2 {
        for i in 0..=nl {
            let fix = if dir == 0 { uv[1].0 + (uv[1].1 - uv[1].0) * i as f64 / nl as f64 } else { uv[0].0 + (uv[0].1 - uv[0].0) * i as f64 / nl as f64 };
            let at = |k: f64| -> Point3 {
                if dir == 0 { s.point(uv[0].0 + (uv[0].1 - uv[0].0) * k, fix) } else { s.point(fix, uv[1].0 + (uv[1].1 - uv[1].0) * k) }
            };
            let g = |k: f64| implicit(b, at(k)).map_or(0.0, |x| x.0);
            let mut prev = g(0.0);
            for j in 1..=ns {
                let k = j as f64 / ns as f64;
                let cur = g(k);
                if (prev < 0.0) != (cur < 0.0) {
                    let (mut lo, mut hi, mut flo) = ((j - 1) as f64 / ns as f64, k, prev);
                    for _ in 0..60 {
                        let m = 0.5 * (lo + hi);
                        let fm = g(m);
                        if (fm < 0.0) == (flo < 0.0) {
                            lo = m;
                            flo = fm;
                        } else {
                            hi = m;
                        }
                    }
                    if let Some(p) = onto(a, b, at(0.5 * (lo + hi)), size) {
                        out.push(p);
                    }
                }
                prev = cur;
            }
        }
    }
    out
}

/// Whether the pair has no closed form here and will be traced by marching.
pub fn needs_marching(a: &SurfGeom, b: &SurfGeom, tol: &Tolerance, snap: f64) -> bool {
    if same_surface(a, b, tol, snap) || matches!(a, SurfGeom::Nurbs(_)) || matches!(b, SurfGeom::Nurbs(_)) {
        return false;
    }
    let ask = Ask { region: Bbox::of([Vec3::ZERO, Vec3 { x: 1.0, y: 1.0, z: 1.0 }]), tol: *tol, snap, fit: snap, seeds: &[] };
    closed_form(a, b, &ask).is_none() && closed_form(b, a, &ask).is_none()
}
