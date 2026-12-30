//! Cuts that need no general Boolean (stage G4): a profile lying inside a flat face of a solid,
//! cut into the solid square to the face, either to a depth (a pocket, with a flat floor) or
//! right through to a flat face parallel to the first (a through cut). Both are made by Euler
//! operators on the solid itself (Mäntylä 1988, §12.2, the same steps as a prism's holes): the
//! profile is cut into the face as a ring round a new face (mev for a bridge, mev round the
//! profile, mef to close it, kemr to take the bridge away), that new face is swept into the solid
//! (a strut from each vertex, a wall between neighbours) and ends as the pocket's floor, or, for
//! a through cut, is put into the far face as a ring (kfmrh), which makes the hole through.
//!
//! What is refused here, with the reason, rather than built wrong: a profile that is not inside
//! the face (it would cut its edges), one with an island (it would leave a separate piece or a
//! floating top), a pocket that would break into another face on the way down, and a through
//! cut that does not come out through one flat face parallel to where it went in. The timeline
//! makes each of those by the general Boolean instead (`crate::boolean`, stage G5); this exact
//! path stays first where it applies, being faster and its names proven. Every result passes
//! the validity checks.

use super::sweep::{flipped, ring_in, sweep_loop};
use crate::basics::{v2, Frame, Point3, Vec2, Vec3};
use crate::brep::build::{extruded, sense_of, Profile};
use crate::brep::{CurveGeom, EId, FId, Name, Solid, SurfGeom};
use crate::sketch::regions::point_in;
use crate::surface::Plane;
use std::collections::HashSet;

/// How far a cut goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Depth {
    /// Right through, to the far face.
    Through,
    /// To this depth (m) below the face, ending in a flat floor.
    Blind(f64),
}

pub const NEEDS_BOOLEANS: &str = "needs the general Boolean";

/// The points of a face's loops, sampled, in the 2D coordinates of `fr` (its xy plane).
fn loop_polys(s: &Solid, f: FId, fr: &Frame, n: usize) -> Vec<Vec<Vec2>> {
    s.f(f)
        .loops
        .iter()
        .map(|&l| {
            let mut out = vec![];
            for h in s.loop_hes(l) {
                let Some(e) = s.h(h).edge else { continue };
                let Some(c) = &s.e(e).curve else { continue };
                let (a, b) = c.range();
                let fwd = s.along(h);
                let k = if matches!(c, CurveGeom::Line(_)) { 1 } else { n };
                for i in 0..k {
                    let t = if fwd { a + (b - a) * i as f64 / k as f64 } else { b - (b - a) * i as f64 / k as f64 };
                    let q = fr.local(c.point(t));
                    out.push(v2(q.x, q.y));
                }
            }
            out
        })
        .collect()
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let d = b - a;
    let t = if d.dot(d) > 0.0 { ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + d * t)).norm()
}

fn poly_dist(p: Vec2, poly: &[Vec2]) -> f64 {
    (0..poly.len()).map(|i| seg_dist(p, poly[i], poly[(i + 1) % poly.len()])).fold(f64::INFINITY, f64::min)
}

/// Whether the polygon `cut` lies inside the face whose loops are `loops` (the outer first),
/// clear of every loop by `gap`.
fn inside_face(cut: &[Vec2], loops: &[Vec<Vec2>], gap: f64) -> Result<(), String> {
    let outer = &loops[0];
    for &q in cut {
        if !point_in(outer, q) || loops[1..].iter().any(|r| point_in(r, q)) {
            return Err("the profile is not inside the face it starts on (it would cut the face's edges)".into());
        }
        if loops.iter().any(|l| poly_dist(q, l) <= gap) {
            return Err("the profile touches an edge of the face it starts on".into());
        }
    }
    for l in loops {
        for &q in l {
            if point_in(cut, q) || poly_dist(q, cut) <= gap {
                return Err("an edge of the face runs through the profile".into());
            }
        }
    }
    Ok(())
}

/// The first place a ray from `o` along `d` meets a triangle of the display mesh, not counting
/// triangles nearer than `skip`: (distance, face).
fn first_hit(m: &crate::brep::DisplayMesh, o: Point3, d: Vec3, skip: f64) -> Option<(f64, FId)> {
    let mut best: Option<(f64, FId)> = None;
    for (k, t) in m.tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| m.pos[i as usize]);
        // Möller and Trumbore (1997): o + t d = a + u (b − a) + v (c − a).
        let (e1, e2) = (b - a, c - a);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() <= 1e-30 {
            continue;
        }
        let s = o - a;
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let eps = 1e-9;
        if u < -eps || v < -eps || u + v > 1.0 + eps {
            continue;
        }
        let t = e2.dot(q) / det;
        if t > skip && best.is_none_or(|b| t < b.0) {
            best = Some((t, m.face[k]));
        }
    }
    best
}

/// Names the edges made since `before`: by the faces either side ("a|b", "#k" after repeats),
/// as feature `feature`; the edges that were there keep their names.
pub fn name_new_edges(s: &mut Solid, feature: &str, before: &HashSet<EId>) {
    let ids: Vec<EId> = s.edge_ids().filter(|e| !before.contains(e)).collect();
    let mut base = vec![];
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    for &e in &ids {
        let [a, b] = s.e(e).he;
        let (fa, fb) = (s.face_of(a), s.face_of(b));
        let (na, nb) = (s.f(fa).name.role.clone(), s.f(fb).name.role.clone());
        let n = if fa == fb { format!("seam:{na}") } else if na <= nb { format!("{na}|{nb}") } else { format!("{nb}|{na}") };
        *seen.entry(n.clone()).or_default() += 1;
        base.push(n);
    }
    let mut k: std::collections::HashMap<String, usize> = Default::default();
    for (&e, n) in ids.iter().zip(base) {
        let role = if seen[&n] > 1 {
            let c = k.entry(n.clone()).or_default();
            *c += 1;
            format!("{n}#{}", *c - 1)
        } else {
            n
        };
        s.em(e).name = Name::new(feature, &role);
    }
}

/// The flat face of `s` the profile lies on: its plane holds the profile's plane.
pub fn face_under(s: &Solid, p: &Profile) -> Option<FId> {
    let tol = s.tol();
    let gap = tol.linear * 1e3;
    let probe = p.loops.first()?.first()?.start();
    s.face_ids().find(|&f| {
        let Some(SurfGeom::Plane(pl)) = &s.f(f).surface else { return false };
        if !tol.parallel(pl.frame.z, p.frame.z) || pl.frame.local(probe).z.abs() > gap {
            return false;
        }
        let fr = Frame { o: pl.frame.o, x: pl.frame.x, y: pl.frame.y, z: pl.frame.z };
        let polys = loop_polys(s, f, &fr, 48);
        let q = fr.local(probe);
        point_in(&polys[0], v2(q.x, q.y)) && !polys[1..].iter().any(|r| point_in(r, v2(q.x, q.y)))
    })
}

/// Cuts the profile `p` (one loop, on the plane of the flat face `face`) into the solid square to
/// the face, to `depth`. The walls are named by the profile's pieces' tags, a pocket's floor
/// `floor`; the faces that were there keep their names, and so do their edges.
pub fn cut(s: &Solid, face: FId, p: &Profile, depth: Depth, feature: &str, floor: &str) -> Result<Solid, String> {
    let tol = s.tol();
    let gap = tol.linear * 1e3;
    let fc = s.faces.get(face).and_then(|f| f.as_ref()).ok_or("no such face")?;
    let Some(SurfGeom::Plane(pl)) = &fc.surface else {
        return Err(format!("a cut starts on a flat face; this one is curved ({NEEDS_BOOLEANS} for the rest)"));
    };
    let nf = if fc.sense { pl.frame.z } else { -pl.frame.z };
    if !tol.parallel(p.frame.z, nf) || pl.frame.local(p.frame.o).z.abs() > gap {
        return Err("the profile does not lie on the face".into());
    }
    if p.loops.len() != 1 {
        return Err(format!("a cut whose profile has an island inside it {NEEDS_BOOLEANS}"));
    }
    let p = if p.frame.z.dot(nf) < 0.0 { flipped(p) } else { p.clone() };
    let p = p.normalised(1)?;
    let fr = Frame { o: pl.frame.o, x: p.frame.x, y: p.frame.y, z: p.frame.z };
    let cut2: Vec<Vec2> = p.loops[0].iter().flat_map(|q| {
        let (a, b) = q.curve.range();
        let k = if matches!(q.curve, CurveGeom::Line(_)) { 1 } else { 48 };
        (0..k).map(move |i| q.curve.point(a + (b - a) * i as f64 / k as f64)).collect::<Vec<_>>()
    }).map(|q| {
        let l = fr.local(q);
        v2(l.x, l.y)
    }).collect();
    inside_face(&cut2, &loop_polys(s, face, &fr, 48), gap)?;
    // Down from the face: what the cut meets.
    let size = s.bbox().diagonal();
    let m = s.mesh(size * 2e-4, 0.1).ok_or("the solid has a face without geometry")?;
    let down = -nf;
    let mut starts: Vec<Point3> = cut2.iter().map(|q| fr.at(q.x, q.y, 0.0)).collect();
    // A few points inside the profile too: the middle of each triangle of a fan from a point of
    // it (only those inside).
    let n2 = cut2.len();
    for i in 1..n2.saturating_sub(1) {
        let c = (cut2[0] + cut2[i] + cut2[i + 1]) / 3.0;
        if point_in(&cut2, c) && poly_dist(c, &cut2) > gap {
            starts.push(fr.at(c.x, c.y, 0.0));
        }
    }
    let hits: Vec<Option<(f64, FId)>> = starts.iter().map(|&o| first_hit(&m, o, down, gap)).collect();
    let (h, far) = match depth {
        Depth::Through => {
            let Some(Some((t0, g))) = hits.first().copied() else { return Err("the cut does not come out of the solid".into()) };
            let flat = matches!(&s.f(g).surface, Some(SurfGeom::Plane(q)) if tol.parallel(q.frame.z, nf));
            if !flat || hits.iter().any(|x| x.is_none_or(|(t, f)| f != g || (t - t0).abs() > gap.max(size * 1e-6))) {
                return Err(format!("a cut that does not come out through one flat face parallel to where it goes in {NEEDS_BOOLEANS}"));
            }
            let Some(SurfGeom::Plane(q)) = &s.f(g).surface else { unreachable!() };
            let t = q.frame.local(fr.o).z.abs();
            let gr = Frame { o: fr.o + down * t, ..fr };
            inside_face(&cut2, &loop_polys(s, g, &gr, 48), gap).map_err(|e| format!("where it comes out: {e}"))?;
            (t, Some(g))
        }
        Depth::Blind(d) => {
            if !(d > gap && d.is_finite()) {
                return Err("the depth must be a positive length".into());
            }
            if hits.iter().any(|x| x.is_none_or(|(t, _)| t <= d + gap)) {
                return Err(format!("the pocket would break through another face of the solid on its way down; make it shallower, or cut it through (a pocket that opens into other faces {NEEDS_BOOLEANS})"));
            }
            (d, None)
        }
    };
    // Nothing of the solid inside the space the cut takes away.
    let inside = |q: Point3| {
        let l = fr.local(q);
        let z = -l.z;
        z > gap && z < h - gap && (point_in(&cut2, v2(l.x, l.y)) || poly_dist(v2(l.x, l.y), &cut2) <= gap)
    };
    for v in s.vertex_ids() {
        if inside(s.v(v).p) {
            return Err(format!("another part of the solid lies where the cut goes ({NEEDS_BOOLEANS})"));
        }
    }
    for (k, t) in m.tris.iter().enumerate() {
        if m.face[k] == face || Some(m.face[k]) == far {
            continue;
        }
        let c = t.iter().fold(Vec3::ZERO, |a, &i| a + m.pos[i as usize]) / 3.0;
        if inside(c) {
            return Err(format!("another face of the solid lies where the cut goes ({NEEDS_BOOLEANS})"));
        }
    }
    // The Euler operators.
    let mut s = s.clone();
    let before: HashSet<EId> = s.edge_ids().collect();
    let lp = &p.loops[0];
    let x = s.l(s.f(face).loops[0]).he;
    let pts: Vec<Point3> = lp.iter().map(|q| q.start()).collect();
    let (es, disc) = ring_in(&mut s, x, &pts)?;
    let d = down * h;
    let ends: Vec<Point3> = pts.iter().map(|&q| q + d).collect();
    let (st, bottoms, walls) = sweep_loop(&mut s, &es, &ends)?;
    let struts: Vec<EId> = st.iter().map(|x| x.0).collect();
    let shift = crate::basics::Transform::translation(d);
    for (i, pc) in lp.iter().enumerate() {
        s.em(es[i]).curve = Some(pc.curve.clone());
        s.em(bottoms[i]).curve = Some(pc.curve.transformed(&shift));
        s.em(struts[i]).curve = Some(CurveGeom::Line(crate::curve::Line { o: pc.start(), d: down, t0: 0.0, t1: h }));
        let surf = extruded(&pc.curve, d);
        let sense = sense_of(&surf, &pc.curve, d * 0.5, &|_, t| t.cross(down), &tol);
        let w = s.fm(walls[i]);
        w.surface = Some(surf);
        w.sense = sense;
        w.name = Name::new(feature, &pc.tag);
    }
    match far {
        Some(g) => s.kfmrh(g, disc)?,
        None => {
            let f = s.fm(disc);
            f.surface = Some(SurfGeom::Plane(Plane::new(Frame { o: fr.o + d, ..fr }, (0.0, 0.0), (0.0, 0.0))));
            f.sense = true;
            f.name = Name::new(feature, floor);
        }
    }
    name_new_edges(&mut s, feature, &before);
    let faults = s.check();
    if !faults.is_empty() {
        return Err(format!("the cut did not give a valid solid ({})", faults[0]));
    }
    Ok(s)
}
