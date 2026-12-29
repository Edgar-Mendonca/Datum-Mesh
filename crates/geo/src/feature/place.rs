//! Placing solids: copies moved rigidly (patterns, Move with a copy), mirror images, and a
//! mirror image joined to its original where the two meet in one flat face on the mirror plane.
//!
//! A reflection turns a solid inside out: every loop is run the other way round (each
//! half-edge starts where it used to end, `next` and `prev` change places) and each edge's two
//! half-edges change places, so `he[0]` still runs along the mirrored curve. The analytic
//! surfaces get the right-handed frame (M x, −M y, M z), which keeps the outward side where it
//! was; a mirrored NURBS surface keeps its parameters, so its normal turns over and the face's
//! sense with it. Circles and ellipses get (M x, M y, M x × M y), which keeps their parameter.
//!
//! Joining (Mäntylä 1988, §12.4, gluing; here by relinking the half-edges directly): the two
//! faces on the plane go, each of their edges becomes one edge between the two faces either
//! side, their vertices one vertex; then faces either side of a joined edge on one plane are
//! merged (kef, or kemr where they are already one face and the edge would close a ring), and a
//! vertex left between two straight edges in one line is taken away (kev), the two edges one.

use crate::basics::{v2, Frame, Point3, Transform, Vec2, Vec3};
use crate::brep::{CurveGeom, EId, FId, HId, Solid, SurfGeom, VId};
use crate::curve::{Circle, Ellipse, Line};
use std::collections::HashMap;

/// The reflection in the plane through `o` with normal `n`: p ↦ p − 2((p − o)·n) n.
pub fn reflection(o: Point3, n: Vec3) -> Transform {
    let n = n.unit().unwrap_or(Vec3::Z);
    let a = [n.x, n.y, n.z];
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = if i == j { 1.0 } else { 0.0 } - 2.0 * a[i] * a[j];
        }
    }
    Transform { r, t: n * (2.0 * o.dot(n)) }
}

fn surf_frame(f: &Frame, m: &Transform) -> Frame {
    Frame { o: m.point(f.o), x: m.vector(f.x), y: -m.vector(f.y), z: m.vector(f.z) }
}
fn curve_frame(f: &Frame, m: &Transform) -> Frame {
    let (x, y) = (m.vector(f.x), m.vector(f.y));
    Frame { o: m.point(f.o), x, y, z: x.cross(y) }
}

/// The mirror image of a solid in the reflection `m`, its names kept.
pub fn mirrored(s: &Solid, m: &Transform) -> Solid {
    let mut out = s.clone();
    for v in out.verts.iter_mut().flatten() {
        v.p = m.point(v.p);
    }
    for e in out.edges.iter_mut().flatten() {
        e.curve = e.curve.as_ref().map(|c| match c {
            CurveGeom::Line(l) => CurveGeom::Line(Line { o: m.point(l.o), d: m.vector(l.d), ..*l }),
            CurveGeom::Circle(c) => CurveGeom::Circle(Circle { frame: curve_frame(&c.frame, m), ..*c }),
            CurveGeom::Ellipse(c) => CurveGeom::Ellipse(Ellipse { frame: curve_frame(&c.frame, m), ..*c }),
            CurveGeom::Nurbs(c) => CurveGeom::Nurbs(crate::nurbs::NurbsCurve { pw: c.pw.iter().map(|h| {
                let w = h[3];
                let p = m.point(crate::basics::v3(h[0] / w, h[1] / w, h[2] / w));
                [p.x * w, p.y * w, p.z * w, w]
            }).collect(), ..c.clone() }),
        });
        e.he = [e.he[1], e.he[0]];
    }
    for f in out.faces.iter_mut().flatten() {
        let flip = |u: (f64, f64)| (-u.1, -u.0);
        f.surface = f.surface.as_ref().map(|g| match g {
            SurfGeom::Plane(x) => SurfGeom::Plane(crate::surface::Plane { frame: surf_frame(&x.frame, m), v: flip(x.v), ..*x }),
            SurfGeom::Cylinder(x) => SurfGeom::Cylinder(crate::surface::Cylinder { frame: surf_frame(&x.frame, m), u: flip(x.u), ..*x }),
            SurfGeom::Cone(x) => SurfGeom::Cone(crate::surface::Cone { frame: surf_frame(&x.frame, m), u: flip(x.u), ..*x }),
            SurfGeom::Sphere(x) => SurfGeom::Sphere(crate::surface::Sphere { frame: surf_frame(&x.frame, m), u: flip(x.u), ..*x }),
            SurfGeom::Torus(x) => SurfGeom::Torus(crate::surface::Torus { frame: surf_frame(&x.frame, m), u: flip(x.u), ..*x }),
            SurfGeom::Nurbs(x) => SurfGeom::Nurbs(crate::nurbs::NurbsSurface { pw: x.pw.iter().map(|r| r.iter().map(|h| {
                let w = h[3];
                let p = m.point(crate::basics::v3(h[0] / w, h[1] / w, h[2] / w));
                [p.x * w, p.y * w, p.z * w, w]
            }).collect()).collect(), ..x.clone() }),
        });
        if matches!(f.surface, Some(SurfGeom::Nurbs(_))) {
            f.sense = !f.sense;
        }
    }
    // Every loop the other way round.
    let ends: Vec<Option<VId>> = (0..s.hes.len()).map(|h| s.hes[h].as_ref().map(|_| s.end_of(h))).collect();
    for (h, x) in out.hes.iter_mut().enumerate() {
        if let Some(x) = x {
            x.origin = ends[h].unwrap();
            std::mem::swap(&mut x.next, &mut x.prev);
        }
    }
    out
}

/// A copy moved by `t`, its faces' and edges' roles followed by `suffix` (such as "@F5.1").
pub fn copy_named(s: &Solid, t: &Transform, suffix: &str) -> Solid {
    let mut c = s.transformed(t);
    rename(&mut c, suffix);
    c
}

pub fn rename(s: &mut Solid, suffix: &str) {
    for f in s.faces.iter_mut().flatten() {
        f.name.role = format!("{}{suffix}", f.name.role);
    }
    for e in s.edges.iter_mut().flatten() {
        e.name.role = format!("{}{suffix}", e.name.role);
    }
}

/// The flat faces of s on the plane through o with normal n.
fn faces_on(s: &Solid, o: Point3, n: Vec3) -> Vec<FId> {
    let tol = s.tol();
    let gap = tol.linear * 1e3;
    s.face_ids()
        .filter(|&f| match &s.f(f).surface {
            Some(SurfGeom::Plane(p)) => tol.parallel(p.frame.z, n) && (p.frame.o - o).dot(n).abs() <= gap && s.f(f).loops.iter().all(|&l| s.loop_hes(l).iter().all(|&h| (s.v(s.h(h).origin).p - o).dot(n).abs() <= gap)),
            _ => false,
        })
        .collect()
}

/// Whether two flat faces lie on one plane facing one way.
fn same_plane(s: &Solid, a: FId, b: FId) -> bool {
    let tol = s.tol();
    let (Some(SurfGeom::Plane(p)), Some(SurfGeom::Plane(q))) = (&s.f(a).surface, &s.f(b).surface) else { return false };
    let (na, nb) = (if s.f(a).sense { p.frame.z } else { -p.frame.z }, if s.f(b).sense { q.frame.z } else { -q.frame.z });
    tol.parallel(na, nb) && na.dot(nb) > 0.0 && (q.frame.o - p.frame.o).dot(na).abs() <= tol.linear * 1e3
}

/// The area enclosed by the vertices of a run of half-edges, seen from along n.
fn run_area(s: &Solid, hs: &[HId], n: Vec3) -> f64 {
    let f = Frame::with_z(Vec3::ZERO, n).unwrap_or(Frame::WORLD);
    let pts: Vec<Vec2> = hs.iter().flat_map(|&h| {
        let e = s.h(h).edge.unwrap();
        let c = s.e(e).curve.clone().unwrap();
        let (a, b) = c.range();
        let fwd = s.along(h);
        (0..8).map(move |i| {
            let t = if fwd { a + (b - a) * i as f64 / 8.0 } else { b - (b - a) * i as f64 / 8.0 };
            c.point(t)
        }).collect::<Vec<_>>()
    }).map(|p| {
        let l = f.local(p);
        v2(l.x, l.y)
    }).collect();
    (0..pts.len()).map(|i| pts[i].cross(pts[(i + 1) % pts.len()])).sum::<f64>() / 2.0
}

/// `a` and its mirror image `b` (in the plane through `o` with normal `n`) joined into one
/// solid where they meet: each must have exactly one flat face on the plane, the same face.
pub fn glue(a: &Solid, b: &Solid, o: Point3, n: Vec3) -> Result<Solid, String> {
    let (fa, fb) = (faces_on(a, o, n), faces_on(b, o, n));
    let ([fa], [fb]) = (&fa[..], &fb[..]) else {
        return Err("the solid does not meet the mirror plane in exactly one flat face".into());
    };
    let tol = a.tol();
    let gap = tol.linear * 1e3;
    let mut c = a.clone();
    let (dv, dh, de, dl, df) = (a.verts.len(), a.hes.len(), a.edges.len(), a.loops.len(), a.faces.len());
    c.absorb(b);
    let fb = fb + df;
    let _ = (dh, de, dl);
    // The vertices of the two faces, paired by where they are.
    let ring = |s: &Solid, f: FId| -> Vec<HId> { s.f(f).loops.iter().flat_map(|&l| s.loop_hes(l)).collect() };
    let (ha, hb) = (ring(&c, *fa), ring(&c, fb));
    if ha.len() != hb.len() {
        return Err("the two faces on the plane are not the same".into());
    }
    let mut vmap: HashMap<VId, VId> = HashMap::new();
    for &h in &hb {
        let v = c.h(h).origin;
        let p = c.v(v).p;
        let w = ha.iter().map(|&x| c.h(x).origin).find(|&w| c.v(w).p.dist(p) <= gap).ok_or("the two faces on the plane do not meet vertex for vertex")?;
        vmap.insert(v, w);
    }
    // Each edge of a's face with its partner in b's (running the other way).
    let mut joined: Vec<EId> = vec![];
    for &h in &ha {
        let (u, v) = (c.h(h).origin, c.end_of(h));
        let mid = |s: &Solid, h: HId| -> Point3 {
            let cv = s.e(s.h(h).edge.unwrap()).curve.clone().unwrap();
            let (x, y) = cv.range();
            cv.point(0.5 * (x + y))
        };
        let m = mid(&c, h);
        let g = *hb.iter().find(|&&g| vmap[&c.h(g).origin] == v && vmap[&c.end_of(g)] == u && mid(&c, g).dist(m) <= gap).ok_or("the two faces on the plane do not meet edge for edge")?;
        let (ea, eb) = (c.h(h).edge.unwrap(), c.h(g).edge.unwrap());
        let (h2, g2) = (c.mate(h), c.mate(g));
        c.hm(g2).edge = Some(ea);
        let along = c.e(ea).he[0] == h;
        c.em(ea).he = if along { [g2, h2] } else { [h2, g2] };
        c.edges[eb] = None;
        joined.push(ea);
    }
    for &h in ha.iter().chain(&hb) {
        c.hes[h] = None;
    }
    for f in [*fa, fb] {
        for l in c.f(f).loops.clone() {
            c.loops[l] = None;
        }
        c.faces[f] = None;
    }
    for x in c.hes.iter_mut().flatten() {
        if let Some(w) = vmap.get(&x.origin) {
            x.origin = *w;
        }
    }
    for v in vmap.keys() {
        c.verts[*v] = None;
    }
    let _ = dv;
    // Faces either side of a joined edge on one plane made one.
    for e in joined {
        let [x, y] = c.e(e).he;
        let (f1, f2) = (c.face_of(x), c.face_of(y));
        if !same_plane(&c, f1, f2) {
            continue;
        }
        if f1 != f2 {
            // The original's face stays, with its name.
            c.kef(e, if f1 < df { f1 } else { f2 })?;
        } else {
            // One face already: the edge splits its loop in two, the inner part a ring.
            let lp = c.loop_hes(c.h(x).lp);
            let i = lp.iter().position(|&q| q == x).unwrap();
            let j = lp.iter().position(|&q| q == y).unwrap();
            let after_x: Vec<HId> = (1..lp.len()).map(|k| lp[(i + k) % lp.len()]).take_while(|&q| q != y).collect();
            let _ = j;
            let Some(SurfGeom::Plane(p)) = &c.f(f1).surface else { continue };
            let nn = if c.f(f1).sense { p.frame.z } else { -p.frame.z };
            let ring_side = if run_area(&c, &after_x, nn) < 0.0 { y } else { x };
            c.kemr(e, ring_side)?;
            // The outer loop first.
            let ls = c.f(f1).loops.clone();
            let outer = ls.iter().copied().max_by(|&p, &q| run_area(&c, &c.loop_hes(p), nn).total_cmp(&run_area(&c, &c.loop_hes(q), nn))).unwrap();
            let mut ls2 = vec![outer];
            ls2.extend(ls.into_iter().filter(|&l| l != outer));
            c.fm(f1).loops = ls2;
        }
    }
    // A vertex between two straight edges in one line taken away.
    loop {
        let mut done = true;
        for v in c.vertex_ids().collect::<Vec<_>>() {
            let out: Vec<HId> = c.he_ids().filter(|&h| c.h(h).origin == v && c.h(h).edge.is_some()).collect();
            if out.len() != 2 {
                continue;
            }
            let (e1, e2) = (c.h(out[0]).edge.unwrap(), c.h(out[1]).edge.unwrap());
            let (Some(CurveGeom::Line(l1)), Some(CurveGeom::Line(l2))) = (&c.e(e1).curve, &c.e(e2).curve) else { continue };
            if e1 == e2 || !tol.parallel(l1.d, l2.d) {
                continue;
            }
            c.kev(e1, v)?;
            let h0 = c.e(e2).he[0];
            let (p, q) = (c.v(c.h(h0).origin).p, c.v(c.end_of(h0)).p);
            c.em(e2).curve = Some(CurveGeom::Line(Line { o: p, d: (q - p).unit().ok_or("an edge of no length")?, t0: 0.0, t1: p.dist(q) }));
            done = false;
            break;
        }
        if done {
            break;
        }
    }
    let faults = c.check();
    if !faults.is_empty() {
        return Err(format!("joining gave no valid solid ({})", faults[0]));
    }
    Ok(c)
}
