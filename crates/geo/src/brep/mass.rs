//! Mass properties of a solid by the divergence theorem: for a closed, outward-oriented shell,
//! ∫ dV = ⅓ ∮ x·n dA, ∫ xᵢ dV = ½ ∮ xᵢ² nᵢ dA, ∫ xᵢ² dV = ⅓ ∮ xᵢ³ nᵢ dA and ∫ xᵢ xⱼ dV =
//! ½ ∮ xᵢ² xⱼ nᵢ dA (B. Mirtich, "Fast and accurate computation of polyhedral mass properties",
//! *Journal of Graphics Tools* 1, 1996, §3, there over polygons; here over the exact surfaces).
//! Each face's integral ∫∫ g(u, v) du dv over its region of the parameter plane, trimmed by its
//! loops, is turned into one round its boundary by Green's theorem: ∮ G(u, v) dv with
//! G(u, v) = ∫ g(s, v) ds from a fixed u₀ to u, both by Gauss–Legendre rules on pieces short
//! enough (a turn of at most π/8 on the angles) that they are exact to rounding on the analytic
//! surfaces. The face's loops are taken into its parameter plane (`uv_loops`): each edge's points
//! by the surface's inverse, unwrapped across the period of a closed surface, a seam's two sides
//! a period apart.

use super::{CurveGeom, FId, HId, LId, Solid, SurfGeom};
use crate::basics::{v3, Point3, Vec3};
use crate::quad::gauss_legendre;
use crate::surface::SurfDerivs;
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// One half-edge of a loop in the face's parameter plane.
#[derive(Clone, Debug)]
pub(crate) struct UvPiece {
    pub h: HId,
    pub curve: CurveGeom,
    /// The curve's parameter where the half-edge starts and where it ends.
    pub ta: f64,
    pub tb: f64,
    /// Parameters at which (u, v) is known, from ta to tb, close enough together that the
    /// angles between them change by less than half a turn, and (u, v) there, unwrapped.
    pub anchors: Vec<(f64, [f64; 2])>,
}

/// A face's loops in its parameter plane.
#[derive(Clone, Debug)]
pub(crate) struct UvFace {
    pub surf: SurfGeom,
    pub sense: bool,
    pub periods: [Option<f64>; 2],
    pub loops: Vec<(LId, Vec<UvPiece>)>,
}

fn wrap_near(x: f64, near: f64, p: Option<f64>) -> f64 {
    match p {
        Some(p) => x - ((x - near) / p).round() * p,
        None => x,
    }
}

impl UvFace {
    /// (u, v) at curve parameter t of piece k of loop l, unwrapped like its anchors.
    pub fn uv_at(&self, pc: &UvPiece, t: f64, tol: &Tolerance) -> [f64; 2] {
        let (u, v) = self.surf.uv(pc.curve.point(t), tol);
        // The nearest anchor before t (in the running direction).
        let fwd = pc.tb >= pc.ta;
        let mut near = pc.anchors[0].1;
        for (ta, uv) in &pc.anchors {
            if (fwd && *ta <= t) || (!fwd && *ta >= t) {
                near = *uv;
            }
        }
        let d = self.surf.surface().derivs(u, v);
        let u = if d.su.norm() <= 1e-9 * d.sv.norm() { near[0] } else { wrap_near(u, near[0], self.periods[0]) };
        [u, wrap_near(v, near[1], self.periods[1])]
    }
    /// A point of the surface for unwrapped parameters (a NURBS surface is evaluated back in its
    /// domain; the analytic ones are periodic by themselves).
    pub fn derivs(&self, u: f64, v: f64) -> SurfDerivs {
        let s = self.surf.surface();
        if let SurfGeom::Nurbs(_) = self.surf {
            let [(ua, _), (va, _)] = s.domain();
            let w = |x: f64, a: f64, p: Option<f64>| p.map_or(x, |p| a + (x - a).rem_euclid(p));
            return s.derivs(w(u, ua, self.periods[0]), w(v, va, self.periods[1]));
        }
        s.derivs(u, v)
    }
}

/// The loops of face f in its parameter plane, each half-edge's (u, v) continuous along it and
/// from one half-edge to the next; on a closed surface a seam's half-edge is put on the side of
/// the period that keeps the loop running anticlockwise in (u, v) when the face's sense is true
/// (clockwise when false): up the high side of a u-seam, along the low side of a v-seam.
pub(crate) fn uv_face(s: &Solid, f: FId, tol: &Tolerance) -> Option<UvFace> {
    let fc = s.faces.get(f)?.as_ref()?;
    let surf = fc.surface.clone()?;
    let periods = surf.periods();
    let mut out = UvFace { surf, sense: fc.sense, periods, loops: vec![] };
    let [(du0, _), (dv0, _)] = out.surf.surface().domain();
    for &l in &fc.loops {
        let hs = s.loop_hes(l);
        let mut pieces: Vec<UvPiece> = vec![];
        let mut seam: Vec<Option<(usize, bool)>> = vec![];
        for &h in &hs {
            let e = s.h(h).edge?;
            let curve = s.e(e).curve.clone()?;
            let (a, b) = curve.range();
            let (ta, tb) = if s.along(h) { (a, b) } else { (b, a) };
            let mut cuts = curve.pieces();
            // More cuts where the curve runs fast through the parameter plane (near a pole,
            // or across a sphere): no window turns more than π/16 in u or v.
            if !matches!(out.surf, SurfGeom::Plane(_)) {
                let uv = |t: f64| out.surf.uv(curve.point(t), tol);
                for _ in 0..6 {
                    let mut more = vec![cuts[0]];
                    let mut any = false;
                    for w in cuts.windows(2) {
                        let (a, b) = (uv(w[0]), uv(w[1]));
                        let du = wrap_near(b.0, a.0, periods[0]) - a.0;
                        let dv = wrap_near(b.1, a.1, periods[1]) - a.1;
                        if du.abs() > PI / 16.0 || dv.abs() > PI / 16.0 {
                            more.push(0.5 * (w[0] + w[1]));
                            any = true;
                        }
                        more.push(w[1]);
                    }
                    cuts = more;
                    if !any || cuts.len() > 4096 {
                        break;
                    }
                }
            }
            if ta > tb {
                cuts.reverse();
            }
            // At a pole or apex u is not defined there: take it from the nearest point that has one.
            let raw: Vec<(f64, f64, f64, bool)> = cuts.iter().map(|&t| {
                let (u, v) = out.surf.uv(curve.point(t), tol);
                let d = out.surf.surface().derivs(u, v);
                (t, u, v, d.su.norm() <= 1e-9 * d.sv.norm())
            }).collect();
            let fixed: Vec<(f64, f64, f64)> = (0..raw.len()).map(|i| {
                let (t, u, v, sing) = raw[i];
                if !sing {
                    return (t, u, v);
                }
                let near = (0..raw.len()).filter(|&j| !raw[j].3).min_by_key(|&j| j.abs_diff(i));
                (t, near.map_or(u, |j| raw[j].1), v)
            }).collect();
            let mut anchors: Vec<(f64, [f64; 2])> = vec![];
            for &(t, u, v) in &fixed {
                let uv = match anchors.last() {
                    Some((_, p)) => [wrap_near(u, p[0], periods[0]), wrap_near(v, p[1], periods[1])],
                    None => [u, v],
                };
                anchors.push((t, uv));
            }
            // A seam: both sides of the edge in this face, and constant in a closed parameter.
            let mate = s.mate(h);
            let mut sm = None;
            if s.face_of(mate) == f {
                let (first, last) = (anchors[0].1, anchors[anchors.len() - 1].1);
                for k in 0..2 {
                    if let Some(p) = periods[k] {
                        let span = anchors.iter().map(|x| x.1[k]).fold(f64::NEG_INFINITY, f64::max) - anchors.iter().map(|x| x.1[k]).fold(f64::INFINITY, f64::min);
                        if span <= 1e-7 * p {
                            let d = last[1 - k] - first[1 - k];
                            let high = if k == 0 { (d > 0.0) == fc.sense } else { (d < 0.0) == fc.sense };
                            sm = Some((k, high));
                            break;
                        }
                    }
                }
            }
            seam.push(sm);
            pieces.push(UvPiece { h, curve, ta, tb, anchors });
        }
        // Start from a seam if there is one; place each piece after the one before it.
        let start = seam.iter().position(|x| x.is_some()).unwrap_or(0);
        let n = pieces.len();
        let order: Vec<usize> = (0..n).map(|i| (start + i) % n).collect();
        let mut prev_end: Option<[f64; 2]> = None;
        let doms = [du0, dv0];
        for &i in &order {
            let first = pieces[i].anchors[0].1;
            let mut shift = [0.0; 2];
            for k in 0..2 {
                let Some(p) = periods[k] else { continue };
                match seam[i] {
                    Some((kk, high)) if kk == k => {
                        let low = doms[k] + (first[k] - doms[k]).rem_euclid(p);
                        let low = if low > doms[k] + p * (1.0 - 1e-9) { doms[k] } else { low };
                        let target = low + if high { p } else { 0.0 };
                        // Keep the seam within a period of the rest of the loop.
                        let target = match prev_end {
                            Some(pe) if (pe[k] - target).abs() > 1.5 * p => target + ((pe[k] - target) / p).round() * p,
                            _ => target,
                        };
                        shift[k] = target - first[k];
                    }
                    _ => {
                        if let Some(pe) = prev_end {
                            shift[k] = ((pe[k] - first[k]) / p).round() * p;
                        }
                    }
                }
            }
            for a in pieces[i].anchors.iter_mut() {
                a.1[0] += shift[0];
                a.1[1] += shift[1];
            }
            prev_end = Some(pieces[i].anchors[pieces[i].anchors.len() - 1].1);
        }
        let ordered: Vec<UvPiece> = order.iter().map(|&i| pieces[i].clone()).collect();
        out.loops.push((l, ordered));
    }
    Some(out)
}

/// The number of integrated quantities: area, volume, three first moments, six second moments.
const K: usize = 11;

/// g(u, v) for each quantity, about the point c.
fn integrand(d: &SurfDerivs, c: Point3) -> [f64; K] {
    let n = d.su.cross(d.sv);
    let x = d.p - c;
    [
        n.norm(),
        x.dot(n) / 3.0,
        x.x * x.x * n.x / 2.0,
        x.y * x.y * n.y / 2.0,
        x.z * x.z * n.z / 2.0,
        x.x * x.x * x.x * n.x / 3.0,
        x.y * x.y * x.y * n.y / 3.0,
        x.z * x.z * x.z * n.z / 3.0,
        x.x * x.x * x.y * n.x / 2.0,
        x.y * x.y * x.z * n.y / 2.0,
        x.z * x.z * x.x * n.z / 2.0,
    ]
}

const NG: usize = 8;

/// ∫ g(s, v) ds from a to b (both unwrapped u values).
fn inner(uf: &UvFace, a: f64, b: f64, v: f64, c: Point3, gl: &(Vec<f64>, Vec<f64>)) -> [f64; K] {
    let mut acc = [0.0; K];
    if a == b {
        return acc;
    }
    let n = match &uf.surf {
        SurfGeom::Plane(_) => 1,
        SurfGeom::Nurbs(s) => {
            let spans = (s.knots_u.windows(2).filter(|w| w[1] > w[0]).count()).max(1);
            let r = s.knots_u[s.knots_u.len() - 1] - s.knots_u[0];
            ((b - a).abs() / r * spans as f64 * 8.0).ceil().max(1.0) as usize
        }
        _ if uf.surf.angular(0) => ((b - a).abs() / (PI / 8.0)).ceil().max(1.0) as usize,
        _ => 1,
    };
    let h = (b - a) / n as f64;
    for k in 0..n {
        let (lo, hi) = (a + h * k as f64, a + h * (k + 1) as f64);
        let (m, r) = (0.5 * (lo + hi), 0.5 * (hi - lo));
        for (x, w) in gl.0.iter().zip(&gl.1) {
            let g = integrand(&uf.derivs(m + r * x, v), c);
            for q in 0..K {
                acc[q] += w * r * g[q];
            }
        }
    }
    acc
}

/// ∮ G(u, v) dv round face f's loops, G from u₀.
fn face_integral(uf: &UvFace, c: Point3, tol: &Tolerance) -> [f64; K] {
    let gl = gauss_legendre(NG);
    let mut acc = [0.0; K];
    let u0 = uf.loops.first().and_then(|l| l.1.first()).map(|p| p.anchors[0].1[0]).unwrap_or(0.0);
    for (_, pcs) in &uf.loops {
        for pc in pcs {
            for w in pc.anchors.windows(2) {
                let (ta, tb) = (w[0].0, w[1].0);
                let (m, r) = (0.5 * (ta + tb), 0.5 * (tb - ta));
                for (x, wt) in gl.0.iter().zip(&gl.1) {
                    let t = m + r * x;
                    let [u, v] = uf.uv_at(pc, t, tol);
                    let (_, dp) = pc.curve.d1(t);
                    let d = uf.derivs(u, v);
                    let (a, b, cc) = (d.su.dot(d.su), d.su.dot(d.sv), d.sv.dot(d.sv));
                    let (pu, pv) = (d.su.dot(dp), d.sv.dot(dp));
                    let det = a * cc - b * b;
                    let dv = if det > 1e-24 * (a * cc).max(1e-300) { (a * pv - b * pu) / det } else { pv / cc.max(1e-300) };
                    let g = inner(uf, u0, u, v, c, &gl);
                    for q in 0..K {
                        acc[q] += wt * r * g[q] * dv;
                    }
                }
            }
        }
    }
    acc
}

/// Volume, area, centroid and the inertia tensor about the centroid (for unit density: m⁵).
#[derive(Clone, Debug, PartialEq)]
pub struct MassProps {
    pub volume: f64,
    pub area: f64,
    pub centroid: Point3,
    /// [[Ixx, Ixy, Ixz], [Ixy, Iyy, Iyz], [Ixz, Iyz, Izz]], products of inertia with their minus
    /// signs (Ixy = −∫ x y dV about the centroid).
    pub inertia: [[f64; 3]; 3],
    /// Each face's area, by face id.
    pub face_areas: Vec<(FId, f64)>,
}

impl Solid {
    /// The signed area of each face: positive when its loops run anticlockwise about its
    /// outward side, as they should.
    pub fn face_area(&self, f: FId) -> Option<f64> {
        let tol = self.tol();
        let uf = uv_face(self, f, &tol)?;
        let g = face_integral(&uf, Vec3::ZERO, &tol);
        Some(if uf.sense { g[0] } else { -g[0] })
    }
    /// Mass properties by the divergence theorem over the exact faces. `None` if a face or
    /// edge has no geometry.
    pub fn mass(&self) -> Option<MassProps> {
        let tol = self.tol();
        let c = self.bbox().centre();
        let mut sum = [0.0; K];
        let mut face_areas = vec![];
        for f in self.face_ids() {
            let uf = uv_face(self, f, &tol)?;
            let g = face_integral(&uf, c, &tol);
            let a = if uf.sense { g[0] } else { -g[0] };
            face_areas.push((f, a));
            sum[0] += a;
            for q in 1..K {
                sum[q] += g[q];
            }
        }
        let vol = sum[1];
        let gc = v3(sum[2], sum[3], sum[4]) / vol;
        let (cxx, cyy, czz) = (sum[5] - vol * gc.x * gc.x, sum[6] - vol * gc.y * gc.y, sum[7] - vol * gc.z * gc.z);
        let (cxy, cyz, czx) = (sum[8] - vol * gc.x * gc.y, sum[9] - vol * gc.y * gc.z, sum[10] - vol * gc.z * gc.x);
        let inertia = [[cyy + czz, -cxy, -czx], [-cxy, cxx + czz, -cyz], [-czx, -cyz, cxx + cyy]];
        Some(MassProps { volume: vol, area: sum[0], centroid: c + gc, inertia, face_areas })
    }
}
