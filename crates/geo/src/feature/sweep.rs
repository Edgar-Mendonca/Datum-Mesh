//! Sweeps of a closed profile (stage G4): along a straight line (extrude: blind, the other way,
//! both ways evenly, or two distances) and about an axis by an angle (revolve less than a full
//! turn). A full turn is `brep::build::revolve` (the seam topology); a sweep has the topology of
//! a prism whatever its path (Mäntylä 1988, §12.2): the profile made a lamina (holes as rings),
//! one side of it swept by a strut from every vertex and a face between each pair of
//! neighbouring struts. Only the geometry differs: straight struts and extruded side surfaces for
//! a line, circular arcs and surfaces of revolution for a turn.
//!
//! A turn whose profile has a straight piece on the axis: that piece sweeps no area. Its two
//! struts have no length and are taken away (kev), and the face they bounded is merged into the
//! start face (kef), so the start and end faces meet along the axis, as a wedge does.

use crate::basics::{Frame, Point3, Transform, Vec3};
use crate::brep::build::{extruded, revolved, sense_of, Profile, ProfilePiece};
use crate::brep::{CurveGeom, EId, FId, HId, Name, Solid, SurfGeom, VId};
use crate::curve::{Circle, Line};
use crate::surface::Plane;
use crate::tol::Tolerance;

/// The path a profile is swept along.
#[derive(Clone, Copy, Debug)]
pub enum Path {
    /// Straight, by this vector.
    Line(Vec3),
    /// About `axis.z` through `axis.o` (right-hand rule) by `angle` radians, 0 < angle < 2π.
    Turn { axis: Frame, angle: f64 },
}

impl Path {
    /// The motion from the start of the path to its end.
    pub fn transform(&self) -> Transform {
        match *self {
            Path::Line(d) => Transform::translation(d),
            Path::Turn { axis, angle } => Transform::rotation(axis.o, axis.z, angle).unwrap_or_default(),
        }
    }
    /// The direction a point moves at the start of the path (zero on a turn's axis).
    pub fn dir(&self, p: Point3) -> Vec3 {
        match *self {
            Path::Line(d) => d,
            Path::Turn { axis, .. } => axis.z.cross(p - axis.o),
        }
    }
    /// The radius of the circle a point turns on (∞ for a line).
    fn radius(&self, p: Point3) -> f64 {
        match *self {
            Path::Line(_) => f64::INFINITY,
            Path::Turn { axis, .. } => {
                let l = axis.local(p);
                l.x.hypot(l.y)
            }
        }
    }
    /// The curve a point follows: a line, or an arc about the axis; `None` on the axis.
    fn strut(&self, p: Point3, tol: &Tolerance) -> Option<CurveGeom> {
        match *self {
            Path::Line(d) => Some(CurveGeom::Line(Line { o: p, d: d.unit()?, t0: 0.0, t1: d.norm() })),
            Path::Turn { axis, angle } => {
                let l = axis.local(p);
                let r = l.x.hypot(l.y);
                if r <= tol.linear * 1e3 {
                    return None;
                }
                let c = axis.at(0.0, 0.0, l.z);
                let x = (p - c).unit()?;
                Some(CurveGeom::Circle(Circle { frame: Frame { o: c, x, y: axis.z.cross(x), z: axis.z }, r, t0: 0.0, t1: angle }))
            }
        }
    }
}

/// Cuts a loop through the points `pts` (each piece's start, in order) into the face of
/// half-edge `x`, as a ring round a new face (the disc): a bridge from x's vertex (mev), mev
/// round the loop, mef to close it, kemr to take the bridge away. Returns the loop's edges in
/// order, each with `he[0]` in the disc, and the disc.
pub(crate) fn ring_in(s: &mut Solid, x: HId, pts: &[Point3]) -> Result<(Vec<EId>, FId), String> {
    let (br, _) = s.mev(x, x, pts[0])?;
    let mut tip = s.e(br).he[1];
    let mut es = vec![];
    for &q in &pts[1..] {
        let (e, _) = s.mev(tip, tip, q)?;
        es.push(e);
        tip = s.e(e).he[1];
    }
    let (ec, disc) = if es.is_empty() {
        s.mef(tip, tip)?
    } else {
        let out0 = s.e(es[0]).he[0];
        s.mef(out0, tip)?
    };
    // The closing edge's half-edge in the disc runs on from the last point to the first.
    let [a, b] = s.e(ec).he;
    if s.face_of(a) != disc {
        s.em(ec).he = [b, a];
    }
    es.push(ec);
    let ring_side = s.e(br).he[1];
    s.kemr(br, ring_side)?;
    Ok((es, disc))
}

/// What sweeping a loop made: the struts with their far vertices, the new edges, the side faces.
pub(crate) type Swept = (Vec<(EId, VId)>, Vec<EId>, Vec<FId>);

/// Sweeps the loop whose edges are `es` (each with `he[0]` in the face being swept, in order):
/// a strut from the start of each edge to `ends[i]` (mev) and a side face between each pair of
/// neighbouring struts (mef), so the face ends bounded by the new edges. Returns the struts with
/// their far vertices, the new edges (each with `he[0]` in the swept face) and the side faces,
/// side i along edge i. A loop of one closed edge has one strut, a seam: its side face has the
/// strut on both sides.
pub(crate) fn sweep_loop(s: &mut Solid, es: &[EId], ends: &[Point3]) -> Result<Swept, String> {
    let hs: Vec<HId> = es.iter().map(|&e| s.e(e).he[0]).collect();
    let f = s.face_of(hs[0]);
    let (mut up, mut down, mut st) = (vec![], vec![], vec![]);
    for (i, &h) in hs.iter().enumerate() {
        let (e, v) = s.mev(h, h, ends[i])?;
        up.push(s.e(e).he[0]);
        down.push(s.e(e).he[1]);
        st.push((e, v));
    }
    if hs.len() == 1 {
        // mef at one vertex makes the new face the closed edge alone; that is the swept face's
        // new boundary, and the loop it leaves (strut up, the new edge, strut down, the old
        // edge) is the side: the two loops change faces.
        let (e, nf) = s.mef(down[0], down[0])?;
        let wall = s.h(up[0]).lp;
        let cap = s.f(nf).loops[0];
        let k = s.f(f).loops.iter().position(|&l| l == wall).ok_or("the swept loop is not in its face")?;
        s.fm(f).loops[k] = cap;
        s.fm(nf).loops = vec![wall];
        s.loops[wall].as_mut().unwrap().face = nf;
        s.loops[cap].as_mut().unwrap().face = f;
        let [a, b] = s.e(e).he;
        if s.face_of(a) != f {
            s.em(e).he = [b, a];
        }
        return Ok((st, vec![e], vec![nf]));
    }
    let (mut sf, mut te) = (vec![], vec![]);
    for i in 0..hs.len() {
        let nxt = s.h(up[(i + 1) % hs.len()]).next;
        let (e, f) = s.mef(down[i], nxt)?;
        te.push(e);
        sf.push(f);
    }
    Ok((st, te, sf))
}

/// A profile moved rigidly.
pub fn moved(p: &Profile, t: &Transform) -> Profile {
    Profile { frame: p.frame.transformed(t), loops: p.loops.iter().map(|l| l.iter().map(|q| ProfilePiece { curve: q.curve.transformed(t), tag: q.tag.clone() }).collect()).collect() }
}

/// The same profile with its plane's normal the other way (its loops are turned to suit).
pub fn flipped(p: &Profile) -> Profile {
    let f = p.frame;
    Profile { frame: Frame { o: f.o, x: f.x, y: -f.y, z: -f.z }, loops: p.loops.clone() }
}

/// The solid swept by profile `p` along `path`, as feature `feature`: faces `start` (the profile
/// where it was), `end` (where it ends up) and each side by its piece's tag; edges by their
/// faces. The profile's plane must not be along the path: for a line, the line crosses it; for a
/// turn, the axis lies in it and the profile stays on one side of the axis.
pub fn sweep(p: &Profile, path: &Path, feature: &str, start: &str, end: &str) -> Result<Solid, String> {
    let tol = Tolerance::for_size(p.size());
    let gap = tol.linear * 1e3;
    // The direction of motion across the profile's plane, and the plane's normal turned to it.
    let probe = p.loops.first().and_then(|l| l.first()).map(|q| q.start()).ok_or("the profile is empty")?;
    let p = match path {
        Path::Line(d) => {
            if d.norm() <= gap {
                return Err("the distance must be a positive length".into());
            }
            if !tol.parallel(*d, p.frame.z) {
                return Err("an extrusion goes square to its profile's plane".into());
            }
            if d.dot(p.frame.z) < 0.0 { flipped(p) } else { p.clone() }
        }
        Path::Turn { axis, angle } => {
            if !(*angle > 0.0 && *angle < 2.0 * std::f64::consts::PI) {
                return Err("the angle of a partial turn must be between 0° and 360°".into());
            }
            if !tol.perpendicular(axis.z, p.frame.z) || p.frame.local(axis.o).z.abs() > gap {
                return Err("the axis is not in the profile's plane".into());
            }
            let side = |q: Point3| path.dir(q).dot(p.frame.z);
            let samples: Vec<f64> = p.loops.iter().flatten().flat_map(|q| {
                let (a, b) = q.curve.range();
                (0..=16).map(move |i| a + (b - a) * i as f64 / 16.0).map(|t| side(q.curve.point(t))).collect::<Vec<_>>()
            }).collect();
            let r = p.size().max(gap);
            let (lo, hi) = samples.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, &x| (a.0.min(x / r), a.1.max(x / r)));
            if lo < -1e-9 && hi > 1e-9 {
                return Err("the profile crosses the axis".into());
            }
            let _ = probe;
            if hi <= 1e-9 { flipped(p) } else { p.clone() }
        }
    };
    let p = p.normalised(1)?;
    let n = p.frame.z;
    let mv = path.transform();
    let on_axis = |q: Point3| path.radius(q) <= gap;
    // A piece along a turn's axis sweeps nothing.
    let axis_piece = |q: &ProfilePiece| matches!(q.curve, CurveGeom::Line(_)) && on_axis(q.start()) && on_axis(q.end());
    for (k, lp) in p.loops.iter().enumerate() {
        for q in lp {
            let (a, b) = q.curve.range();
            let inner = (1..32).any(|i| on_axis(q.curve.point(a + (b - a) * i as f64 / 32.0)));
            if inner && !axis_piece(q) {
                return Err("the profile touches the axis away from a straight piece along it".into());
            }
            if axis_piece(q) && k > 0 {
                return Err("a hole of the profile lies on the axis".into());
            }
        }
    }
    let mut s = Solid::default();
    // The lamina: the outer loop, then each hole cut into the far side and made a ring.
    let outer = &p.loops[0];
    let k = outer.len();
    let (_, ft, h0) = s.mvfs(outer[0].start());
    let mut loop_edges: Vec<Vec<EId>> = vec![vec![]];
    let mut tip = h0;
    for pc in &outer[..k - 1] {
        let (e, _) = s.mev(tip, tip, pc.end())?;
        loop_edges[0].push(e);
        tip = s.e(e).he[1];
    }
    let first = if k == 1 { h0 } else { s.e(loop_edges[0][0]).he[0] };
    let (ec, fb) = s.mef(tip, first)?;
    loop_edges[0].push(ec);
    for hole in &p.loops[1..] {
        let x = s.e(loop_edges[0][0]).he[1];
        let pts: Vec<Point3> = hole.iter().map(|q| q.start()).collect();
        let (es, fd) = ring_in(&mut s, x, &pts)?;
        s.kfmrh(ft, fd)?;
        loop_edges.push(es);
    }
    // The sweep of the top face: a strut from every vertex, a side face between neighbours.
    let mut sides: Vec<Vec<FId>> = vec![];
    let mut tops: Vec<Vec<EId>> = vec![];
    let mut struts: Vec<Vec<(EId, VId)>> = vec![];
    for (li, es) in loop_edges.iter().enumerate() {
        let ends: Vec<Point3> = p.loops[li].iter().map(|q| mv.point(q.start())).collect();
        let (st, te, sf) = sweep_loop(&mut s, es, &ends)?;
        sides.push(sf);
        tops.push(te);
        struts.push(st);
    }
    // Geometry and names.
    let fr = p.frame;
    s.fm(fb).surface = Some(SurfGeom::Plane(Plane::new(fr, (0.0, 0.0), (0.0, 0.0))));
    s.fm(fb).sense = false;
    s.fm(fb).name = Name::new(feature, start);
    s.fm(ft).surface = Some(SurfGeom::Plane(Plane::new(fr.transformed(&mv), (0.0, 0.0), (0.0, 0.0))));
    s.fm(ft).sense = true;
    s.fm(ft).name = Name::new(feature, end);
    let axis_frame = |pc: &ProfilePiece| -> Option<Frame> {
        let Path::Turn { axis, .. } = *path else { return None };
        // The frame `revolved` expects: x from the axis towards the piece, in the profile's plane.
        let (a, b) = pc.curve.range();
        let m = pc.curve.point(0.5 * (a + b));
        let l = axis.local(m);
        let x = (axis.x * l.x + axis.y * l.y).unit()?;
        Some(Frame { o: axis.o, x, y: axis.z.cross(x), z: axis.z })
    };
    let mut degenerate: Vec<(usize, usize)> = vec![];
    for (li, lp) in p.loops.iter().enumerate() {
        for (i, pc) in lp.iter().enumerate() {
            s.em(loop_edges[li][i]).curve = Some(pc.curve.clone());
            s.em(tops[li][i]).curve = Some(pc.curve.transformed(&mv));
            s.em(struts[li][i].0).curve = path.strut(pc.start(), &tol);
            if axis_piece(pc) {
                degenerate.push((li, i));
                s.fm(sides[li][i]).name = Name::new(feature, &pc.tag);
                continue;
            }
            let surf = match path {
                Path::Line(d) => extruded(&pc.curve, *d),
                Path::Turn { .. } => revolved(pc, &axis_frame(pc).ok_or("a piece of the profile lies on the axis")?, &tol).0,
            };
            let sense = sense_of(&surf, &pc.curve, Vec3::ZERO, &|q, t| t.cross(path.dir(q).unit().unwrap_or(n)), &tol);
            let f = s.fm(sides[li][i]);
            f.surface = Some(surf);
            f.sense = sense;
            f.name = Name::new(feature, &pc.tag);
        }
    }
    // Struts of no length (vertices on the axis) taken away, then each face of a piece on the
    // axis merged into the start face.
    for (li, st) in struts.iter().enumerate() {
        for (i, &(e, v)) in st.iter().enumerate() {
            if s.e(e).curve.is_none() {
                let _ = (li, i);
                s.kev(e, v)?;
            }
        }
    }
    for &(li, i) in &degenerate {
        s.kef(loop_edges[li][i], fb)?;
    }
    s.name_edges(feature);
    let faults = s.check();
    if !faults.is_empty() {
        return Err(format!("the sweep did not give a valid solid ({})", faults[0]));
    }
    Ok(s)
}
