//! Solids built by Euler operators with exact geometry: a prism (a closed profile swept along
//! its plane's normal) and a solid of revolution (a closed profile turned a full turn about an
//! axis in its plane), and from them the primitives: box, cylinder, cone and frustum, sphere,
//! torus. Profiles come from a sketch's closed regions (`Profile::from_region`), so the
//! sketcher's regions feed the features of G4.
//!
//! **The prism** follows Mäntylä (1988), §12.2: the profile's outer loop becomes a lamina (mvfs,
//! then mev round the loop and mef to close it: two faces back to back), each hole is cut into
//! one of them (mev a bridge, mev round the hole, mef to close it, kemr the bridge, kfmrh the
//! hole's face into the other side as a ring), and the side facing along the normal is swept:
//! every vertex of it gets a strut (mev) and every pair of neighbouring struts is joined (mef),
//! each join cutting off one side face. The swept face ends as the top.
//!
//! **The solid of revolution** has the topology of the surfaces of revolution with a seam
//! (Stroud, *Boundary Representation Modelling Techniques*, 2006, §3): each profile piece off the
//! axis gives one face, each profile vertex off the axis a full circle, each piece a seam edge
//! where its face closes on itself; a piece square to the axis gives a plane face (a disc or an
//! annulus) with no seam. A profile with one piece along the axis is built as a chain from axis
//! to axis (mvfs, mev for each piece, mef for each circle; kev takes away a seam that ends on the
//! axis in a disc, kemr one across an annulus); a profile clear of the axis also gets the two
//! circles of its first vertex (mef twice), whose faces are glued (kfmrh, mekr, kev, kef: the
//! loop gluing of Mäntylä §12.4), giving the hole through the middle (H = 1).

use super::{CurveGeom, EId, FId, Name, Solid, SurfGeom, VId};
use crate::basics::{v2, v3, Frame, Point3, Transform, Vec2, Vec3};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::nurbs::{hom, NurbsSurface};
use crate::sketch::geom2::Seg;
use crate::sketch::Region;
use crate::surface::{Cone, Cylinder, Plane, Sphere, Torus};
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// A piece of a profile: a curve in space, run from its start to its end, and the tag its face
/// is named by.
#[derive(Clone, Debug)]
pub struct ProfilePiece {
    pub curve: CurveGeom,
    pub tag: String,
}

impl ProfilePiece {
    pub fn start(&self) -> Point3 {
        self.curve.start()
    }
    pub fn end(&self) -> Point3 {
        self.curve.end()
    }
    pub(crate) fn reversed(&self) -> ProfilePiece {
        ProfilePiece { curve: self.curve.reversed(), tag: self.tag.clone() }
    }
    fn samples(&self, n: usize) -> Vec<Point3> {
        let (a, b) = self.curve.range();
        (0..n).map(|i| self.curve.point(a + (b - a) * i as f64 / n as f64)).collect()
    }
    /// The two halves of a closed piece.
    fn halves(&self) -> Option<(ProfilePiece, ProfilePiece)> {
        let (a, b) = self.curve.range();
        let m = 0.5 * (a + b);
        let (x, y) = match &self.curve {
            CurveGeom::Circle(c) => (CurveGeom::Circle(Circle { t1: m, ..*c }), CurveGeom::Circle(Circle { t0: m, ..*c })),
            CurveGeom::Ellipse(c) => (CurveGeom::Ellipse(Ellipse { t1: m, ..*c }), CurveGeom::Ellipse(Ellipse { t0: m, ..*c })),
            CurveGeom::Nurbs(c) => {
                let (x, y) = c.split(m)?;
                (CurveGeom::Nurbs(x), CurveGeom::Nurbs(y))
            }
            CurveGeom::Line(_) => return None,
        };
        Some((ProfilePiece { curve: x, tag: format!("{}.0", self.tag) }, ProfilePiece { curve: y, tag: format!("{}.1", self.tag) }))
    }
}

/// A closed profile on a plane: `frame`'s xy plane, its normal z. Loops of pieces, the outer
/// first; each runs on from where the one before it ends.
#[derive(Clone, Debug)]
pub struct Profile {
    pub frame: Frame,
    pub loops: Vec<Vec<ProfilePiece>>,
}

fn seg_curve(f: &Frame, seg: &Seg, t0: f64, t1: f64) -> Option<CurveGeom> {
    let at = |p: Vec2| f.at(p.x, p.y, 0.0);
    let dir = |d: Vec2| f.x * d.x + f.y * d.y;
    Some(match seg {
        Seg::Line { .. } => {
            let (a, b) = (at(seg.point(t0)), at(seg.point(t1)));
            CurveGeom::Line(Line { o: a, d: (b - a).unit()?, t0: 0.0, t1: a.dist(b) })
        }
        Seg::Arc { c, r, .. } => CurveGeom::Circle(Circle { frame: Frame { o: at(*c), ..*f }, r: *r, t0, t1 }),
        Seg::Ell { c, u, a, b, .. } => {
            let x = dir(*u).unit()?;
            CurveGeom::Ellipse(Ellipse { frame: Frame { o: at(*c), x, y: f.z.cross(x), z: f.z }, a: *a, b: *b, t0, t1 })
        }
        Seg::Spline { n, .. } => {
            let mut c = n.transformed(&Transform::from_frame(f));
            let (a, b) = c.range();
            if t1 < b {
                c = c.split(t1)?.0;
            }
            if t0 > a {
                c = c.split(t0)?.1;
            }
            CurveGeom::Nurbs(c)
        }
    })
}

impl Profile {
    /// A sketch's region on the plane `frame` (the sketch's units are taken as metres). Each
    /// piece is tagged "side:c<curve>" by the sketch curve it lies on, with ".k" when a curve
    /// gives a region more than one piece.
    pub fn from_region(frame: &Frame, r: &Region) -> Result<Profile, String> {
        let mut count: std::collections::HashMap<usize, usize> = Default::default();
        for p in r.loops.iter().flatten() {
            *count.entry(p.curve).or_default() += 1;
        }
        let mut k: std::collections::HashMap<usize, usize> = Default::default();
        let mut loops = vec![];
        for lp in &r.loops {
            let mut out = vec![];
            for p in lp {
                let c = seg_curve(frame, &p.seg, p.t0, p.t1).ok_or("a piece of the region is too short to make an edge")?;
                let c = if p.forward { c } else { c.reversed() };
                let tag = if count[&p.curve] > 1 {
                    let i = k.entry(p.curve).or_default();
                    *i += 1;
                    format!("side:c{}.{}", p.curve, *i - 1)
                } else {
                    format!("side:c{}", p.curve)
                };
                out.push(ProfilePiece { curve: c, tag });
            }
            loops.push(out);
        }
        Ok(Profile { frame: *frame, loops })
    }
    /// A polygon of straight sides on `frame`'s plane, tagged by `tags`.
    pub fn polygon(frame: &Frame, pts: &[Vec2], tags: &[&str]) -> Profile {
        let n = pts.len();
        let lp = (0..n)
            .map(|i| {
                let (a, b) = (frame.at(pts[i].x, pts[i].y, 0.0), frame.at(pts[(i + 1) % n].x, pts[(i + 1) % n].y, 0.0));
                ProfilePiece { curve: CurveGeom::Line(Line { o: a, d: (b - a).unit().unwrap_or(frame.x), t0: 0.0, t1: a.dist(b) }), tag: tags[i].to_string() }
            })
            .collect();
        Profile { frame: *frame, loops: vec![lp] }
    }
    pub(crate) fn size(&self) -> f64 {
        crate::basics::Bbox::of(self.loops.iter().flatten().flat_map(|p| p.samples(8))).diagonal()
    }
    /// ½∮ (x dy − y dx) of a loop in the frame's xy coordinates (by fine sampling: only its sign
    /// and rough size are used).
    pub(crate) fn signed_area(&self, lp: &[ProfilePiece], f: &dyn Fn(Point3) -> Vec2) -> f64 {
        let pts: Vec<Vec2> = lp.iter().flat_map(|p| p.samples(64)).map(f).collect();
        let n = pts.len();
        (0..n).map(|i| pts[i].cross(pts[(i + 1) % n])).sum::<f64>() / 2.0
    }
    /// Checks that each loop closes, splits closed single pieces, and turns the outer loop
    /// anticlockwise and the holes clockwise about the normal.
    pub(crate) fn normalised(&self, min_pieces: usize) -> Result<Profile, String> {
        let tol = Tolerance::for_size(self.size());
        let gap = tol.linear * 1e3;
        let mut loops = vec![];
        for (k, lp) in self.loops.iter().enumerate() {
            if lp.is_empty() {
                return Err("a loop of the profile has no pieces".into());
            }
            let mut lp = lp.clone();
            while lp.len() < min_pieces {
                let (a, b) = lp[0].halves().ok_or("a loop of one straight piece cannot close")?;
                lp = vec![a, b];
            }
            for i in 0..lp.len() {
                if lp[i].end().dist(lp[(i + 1) % lp.len()].start()) > gap {
                    return Err(format!("the profile's loop {} is not closed: a piece ends {:.3e} m from where the next starts", k + 1, lp[i].end().dist(lp[(i + 1) % lp.len()].start())));
                }
            }
            let a = self.signed_area(&lp, &|p| {
                let l = self.frame.local(p);
                v2(l.x, l.y)
            });
            if a.abs() <= gap * gap {
                return Err("a loop of the profile encloses no area".into());
            }
            if (k == 0) != (a > 0.0) {
                lp = lp.iter().rev().map(|p| p.reversed()).collect();
            }
            loops.push(lp);
        }
        // Loops must not touch: a vertex of two loops would not be manifold.
        let starts: Vec<(usize, Point3)> = loops.iter().enumerate().flat_map(|(k, l)| l.iter().map(move |p| (k, p.start()))).collect();
        for (i, a) in starts.iter().enumerate() {
            for b in &starts[i + 1..] {
                if a.0 != b.0 && a.1.dist(b.1) <= gap {
                    return Err("two loops of the profile touch at a point".into());
                }
            }
        }
        Ok(Profile { frame: self.frame, loops })
    }
}

/// The outward side of a face made from a profile piece: at the piece's middle, `outward` from
/// the piece's point and tangent; the face's sense is whether its surface's normal agrees.
pub(crate) fn sense_of(s: &SurfGeom, piece: &CurveGeom, offset: Vec3, outward: &dyn Fn(Point3, Vec3) -> Vec3, tol: &Tolerance) -> bool {
    let (a, b) = piece.range();
    let (p, d) = piece.d1(0.5 * (a + b));
    let p = p + offset;
    let (u, v) = s.uv(p, tol);
    let n = s.surface().normal(u, v).unwrap_or(Vec3::ZERO);
    n.dot(outward(p, d)) > 0.0
}

/// The surface of a prism's side face swept by a profile piece along d.
pub(crate) fn extruded(c: &CurveGeom, d: Vec3) -> SurfGeom {
    let h = d.norm();
    let n = d / h;
    match c {
        CurveGeom::Line(l) => {
            let x = l.d;
            SurfGeom::Plane(Plane::new(Frame { o: l.point(l.t0), x, y: n, z: x.cross(n) }, (0.0, l.t1 - l.t0), (0.0, h)))
        }
        CurveGeom::Circle(ci) => {
            let x = ci.frame.x;
            let frame = Frame { o: ci.frame.o, x, y: n.cross(x), z: n };
            SurfGeom::Cylinder(Cylinder { frame, r: ci.r, u: (0.0, 2.0 * PI), v: (0.0, h) })
        }
        _ => {
            let nc = match c {
                CurveGeom::Ellipse(e) => e.to_nurbs(),
                CurveGeom::Nurbs(n) => n.clone(),
                _ => unreachable!(),
            };
            let pw: Vec<Vec<[f64; 4]>> = nc.pw.iter().map(|q| {
                let w = q[3];
                let p = v3(q[0] / w, q[1] / w, q[2] / w);
                vec![hom(p, w), hom(p + d, w)]
            }).collect();
            SurfGeom::Nurbs(NurbsSurface { degree: (nc.degree, 1), knots_u: nc.knots.clone(), knots_v: vec![0.0, 0.0, h, h], pw })
        }
    }
}

/// The prism of a profile, `height` along its plane's normal (height > 0), as feature `feature`:
/// its faces named `start` (on the profile's plane), `end` (the far one) and each side by its
/// piece's tag; edges by their faces.
pub fn prism(p: &Profile, height: f64, feature: &str, start: &str, end: &str) -> Result<Solid, String> {
    if !(height > 0.0 && height.is_finite()) {
        return Err("the height of a prism must be a positive length".into());
    }
    let p = p.normalised(2)?;
    let tol = Tolerance::for_size(p.size() + height);
    let n = p.frame.z;
    let d = n * height;
    let mut s = Solid::default();
    // The lamina: the outer loop.
    let outer = &p.loops[0];
    let k = outer.len();
    let (v0, ft, h0) = s.mvfs(outer[0].start());
    let mut loop_edges: Vec<Vec<EId>> = vec![vec![]];
    let mut loop_verts: Vec<Vec<VId>> = vec![vec![v0]];
    let mut tip = h0;
    for pc in &outer[..k - 1] {
        let (e, v) = s.mev(tip, tip, pc.end())?;
        loop_edges[0].push(e);
        loop_verts[0].push(v);
        tip = s.e(e).he[1];
    }
    let first = s.e(loop_edges[0][0]).he[0];
    let (ec, fb) = s.mef(tip, first)?;
    loop_edges[0].push(ec);
    // Each hole: cut into the bottom face, then its face put into the top as a ring.
    for hole in &p.loops[1..] {
        let x = s.e(loop_edges[0][0]).he[1];
        let (br, w0) = s.mev(x, x, hole[0].start())?;
        let mut tip = s.e(br).he[1];
        let (mut es, mut vs) = (vec![], vec![w0]);
        for pc in &hole[..hole.len() - 1] {
            let (e, v) = s.mev(tip, tip, pc.end())?;
            es.push(e);
            vs.push(v);
            tip = s.e(e).he[1];
        }
        let out0 = s.e(es[0]).he[0];
        let (ec, fd) = s.mef(out0, tip)?;
        // The closing edge runs from the last vertex to the first in the hole's own order: that
        // half-edge is the one in the hole's face.
        let [a, b] = s.e(ec).he;
        if s.face_of(a) != fd {
            s.em(ec).he = [b, a];
        }
        es.push(ec);
        let ring_side = s.e(br).he[1];
        s.kemr(br, ring_side)?;
        s.kfmrh(ft, fd)?;
        loop_edges.push(es);
        loop_verts.push(vs);
    }
    // The sweep of the top face.
    let mut sides: Vec<Vec<FId>> = vec![];
    let mut tops: Vec<Vec<EId>> = vec![];
    let mut verticals: Vec<Vec<EId>> = vec![];
    for (li, es) in loop_edges.iter().enumerate() {
        let hs: Vec<_> = es.iter().map(|&e| s.e(e).he[0]).collect();
        let (mut up, mut down, mut vert) = (vec![], vec![], vec![]);
        for (i, &h) in hs.iter().enumerate() {
            let (e, _) = s.mev(h, h, p.loops[li][i].start() + d)?;
            up.push(s.e(e).he[0]);
            down.push(s.e(e).he[1]);
            vert.push(e);
        }
        let (mut sf, mut te) = (vec![], vec![]);
        for i in 0..hs.len() {
            let nxt = s.h(up[(i + 1) % hs.len()]).next;
            let (e, f) = s.mef(down[i], nxt)?;
            te.push(e);
            sf.push(f);
        }
        sides.push(sf);
        tops.push(te);
        verticals.push(vert);
    }
    // Geometry and names.
    let fr = p.frame;
    s.fm(fb).surface = Some(SurfGeom::Plane(Plane::new(fr, (0.0, 0.0), (0.0, 0.0))));
    s.fm(fb).sense = false;
    s.fm(fb).name = Name::new(feature, start);
    s.fm(ft).surface = Some(SurfGeom::Plane(Plane::new(Frame { o: fr.o + d, ..fr }, (0.0, 0.0), (0.0, 0.0))));
    s.fm(ft).sense = true;
    s.fm(ft).name = Name::new(feature, end);
    let shift = Transform::translation(d);
    for (li, lp) in p.loops.iter().enumerate() {
        for (i, pc) in lp.iter().enumerate() {
            s.em(loop_edges[li][i]).curve = Some(pc.curve.clone());
            s.em(tops[li][i]).curve = Some(pc.curve.transformed(&shift));
            let a = pc.start();
            s.em(verticals[li][i]).curve = Some(CurveGeom::Line(Line { o: a, d: n, t0: 0.0, t1: height }));
            let surf = extruded(&pc.curve, d);
            let sense = sense_of(&surf, &pc.curve, d * 0.5, &|_, t| t.cross(n), &tol);
            let f = s.fm(sides[li][i]);
            f.surface = Some(surf);
            f.sense = sense;
            f.name = Name::new(feature, &pc.tag);
        }
    }
    s.name_edges(feature);
    Ok(s)
}

/// The solid made by turning a profile a full turn about the axis through `axis_o` along
/// `axis_d`, which lies in the profile's plane. The profile is one loop, either clear of the
/// axis (the solid has a hole through it) or with one straight piece along the axis (that piece
/// makes no face); it may not cross the axis or touch it elsewhere. Faces are named by their
/// pieces' tags, edges by their faces.
pub fn revolve(p: &Profile, axis_o: Point3, axis_d: Vec3, feature: &str) -> Result<Solid, String> {
    if p.loops.len() != 1 {
        return Err("a profile with holes cannot be turned yet: it would leave a hollow inside the solid".into());
    }
    let tol = Tolerance::for_size(p.size());
    let gap = tol.linear * 1e3;
    let z = axis_d.unit().ok_or("the axis has no direction")?;
    if !tol.perpendicular(z, p.frame.z) || p.frame.local(axis_o).z.abs() > gap {
        return Err("the axis is not in the profile's plane".into());
    }
    let x0 = p.frame.z.cross(z).unit().ok_or("the axis has no direction")?;
    let pts: Vec<Point3> = p.loops[0].iter().flat_map(|q| q.samples(64)).collect();
    let rho0: Vec<f64> = pts.iter().map(|&q| (q - axis_o).dot(x0)).collect();
    let (lo, hi) = rho0.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, &r| (a.0.min(r), a.1.max(r)));
    if lo < -gap && hi > gap {
        return Err("the profile crosses the axis".into());
    }
    let x = if hi > gap { x0 } else { -x0 };
    let ax = Frame { o: axis_o, x, y: z.cross(x), z };
    let rh = |q: Point3| v2((q - axis_o).dot(x), (q - axis_o).dot(z));
    let base = Profile { frame: p.frame, loops: p.loops.clone() };
    let mut lp = base.loops[0].clone();
    if base.signed_area(&lp, &rh) < 0.0 {
        lp = lp.iter().rev().map(|q| q.reversed()).collect();
    }
    let on_axis = |q: Point3| rh(q).x.abs() <= gap;
    let axis_piece = |q: &ProfilePiece| matches!(q.curve, CurveGeom::Line(_)) && on_axis(q.start()) && on_axis(q.end());
    let along: Vec<usize> = (0..lp.len()).filter(|&i| axis_piece(&lp[i])).collect();
    for (i, q) in lp.iter().enumerate() {
        if along.contains(&i) {
            continue;
        }
        let (a, b) = q.curve.range();
        let inner = (1..64).any(|k| on_axis(q.curve.point(a + (b - a) * k as f64 / 64.0)));
        if inner {
            return Err("the profile touches the axis away from a piece along it".into());
        }
    }
    let mut s = Solid::default();
    let chain: Vec<ProfilePiece>;
    let mut seams: Vec<EId> = vec![];
    let mut verts: Vec<VId> = vec![];
    let mut circles: Vec<Option<EId>> = vec![];
    let closed;
    match along.len() {
        0 => {
            if lp.iter().any(|q| on_axis(q.start())) {
                return Err("the profile touches the axis at a point".into());
            }
            closed = true;
            chain = lp.clone();
        }
        1 => {
            let i = along[0];
            chain = (1..lp.len()).map(|k| lp[(i + k) % lp.len()].clone()).collect();
            if chain.iter().skip(1).any(|q| on_axis(q.start())) {
                return Err("the profile touches the axis at a point".into());
            }
            closed = false;
        }
        _ => return Err("the profile runs along the axis in more than one place".into()),
    }
    let m = chain.len();
    let (v0, _, h0) = s.mvfs(chain[0].start());
    verts.push(v0);
    let mut tip = h0;
    for q in &chain {
        let (e, v) = s.mev(tip, tip, q.end())?;
        seams.push(e);
        verts.push(v);
        tip = s.e(e).he[1];
    }
    circles.resize(m + 1, None);
    for i in 1..m {
        let (out_i, back) = (s.e(seams[i]).he[0], s.e(seams[i - 1]).he[1]);
        let (c, _) = s.mef(out_i, back)?;
        circles[i] = Some(c);
    }
    let phi: Vec<FId> = (0..m).map(|i| s.face_of(s.e(seams[i]).he[0])).collect();
    let planar = |q: &ProfilePiece| matches!(q.curve, CurveGeom::Line(_)) && (rh(q.start()).y - rh(q.end()).y).abs() <= gap;
    if closed {
        let out0 = s.e(seams[0]).he[0];
        let (c0, d0) = s.mef(out0, out0)?;
        let backn = s.e(seams[m - 1]).he[1];
        let (cn, dn) = s.mef(backn, backn)?;
        circles[0] = Some(c0);
        // Glue the two discs at the first vertex: one face with two rings, joined by an edge of
        // no length, that edge and the copy of the vertex taken away, then the copy of the circle.
        s.kfmrh(d0, dn)?;
        let (a, b) = (s.e(c0).he[1], s.e(cn).he[1]);
        let t = s.mekr(a, b)?;
        s.kev(t, verts[m])?;
        s.kef(cn, phi[m - 1])?;
        for (i, q) in chain.iter().enumerate() {
            if planar(q) {
                let ring = s.e(seams[i]).he[1];
                s.kemr(seams[i], ring)?;
                seams[i] = usize::MAX;
            }
        }
    } else {
        if planar(&chain[0]) {
            s.kev(seams[0], verts[0])?;
            seams[0] = usize::MAX;
        }
        if m > 1 && planar(&chain[m - 1]) {
            s.kev(seams[m - 1], verts[m])?;
            seams[m - 1] = usize::MAX;
        }
        for i in 1..m.saturating_sub(1) {
            if planar(&chain[i]) {
                let ring = s.e(seams[i]).he[1];
                s.kemr(seams[i], ring)?;
                seams[i] = usize::MAX;
            }
        }
    }
    // Geometry: seams along their pieces, circles about the axis, faces of revolution.
    for (i, q) in chain.iter().enumerate() {
        if seams[i] != usize::MAX {
            s.em(seams[i]).curve = Some(q.curve.clone());
        }
        let (surf, sense) = revolved(q, &ax, &tol);
        let f = s.fm(phi[i]);
        f.surface = Some(surf);
        f.sense = sense;
        f.name = Name::new(feature, &q.tag);
    }
    for (i, c) in circles.iter().enumerate() {
        let Some(c) = *c else { continue };
        let pt = chain[i % m].start();
        let l = ax.local(pt);
        let centre = ax.at(0.0, 0.0, l.z);
        let cx = (pt - centre).unit().unwrap_or(x);
        let circle = Circle { frame: Frame { o: centre, x: cx, y: z.cross(cx), z }, r: l.x.hypot(l.y), t0: 0.0, t1: 2.0 * PI };
        s.em(c).curve = Some(CurveGeom::Circle(circle));
        // The half-edge in the face of piece i runs so that face is on its left: (N × t)·w > 0
        // with w the piece's direction from the vertex.
        let face = phi[i % m];
        let [a, b] = s.e(c).he;
        let mine = if s.face_of(a) == face { a } else { b };
        let other = if mine == a { b } else { a };
        let w = chain[i % m].curve.d1(chain[i % m].curve.range().0).1;
        let sf = s.f(face).surface.clone().unwrap();
        let (u, v) = sf.uv(pt, &tol);
        let nrm = sf.surface().normal(u, v).unwrap_or(Vec3::ZERO) * if s.f(face).sense { 1.0 } else { -1.0 };
        let t = z.cross(cx);
        let plus = nrm.cross(t).dot(w) > 0.0;
        s.em(c).he = if plus { [mine, other] } else { [other, mine] };
    }
    s.name_edges(feature);
    Ok(s)
}

/// The surface swept by a profile piece about the axis frame's z, and the face's sense.
pub(crate) fn revolved(q: &ProfilePiece, ax: &Frame, tol: &Tolerance) -> (SurfGeom, bool) {
    let gap = tol.linear * 1e3;
    let rh = |p: Point3| {
        let l = ax.local(p);
        v2(l.x, l.z)
    };
    let (a, b) = (rh(q.start()), rh(q.end()));
    let surf = match &q.curve {
        CurveGeom::Line(_) if (a.y - b.y).abs() <= gap => SurfGeom::Plane(Plane::new(Frame { o: ax.at(0.0, 0.0, a.y), ..*ax }, (0.0, 0.0), (0.0, 0.0))),
        CurveGeom::Line(_) if (a.x - b.x).abs() <= gap => SurfGeom::Cylinder(Cylinder { frame: *ax, r: a.x, u: (0.0, 2.0 * PI), v: (a.y.min(b.y), a.y.max(b.y)) }),
        CurveGeom::Line(_) => {
            let (s, l) = if a.x <= b.x { (a, b) } else { (b, a) };
            let zc = if l.y > s.y { ax.z } else { -ax.z };
            let frame = Frame { o: ax.at(0.0, 0.0, s.y), x: ax.x, y: zc.cross(ax.x), z: zc };
            let alpha = (l.x - s.x).atan2((l.y - s.y).abs());
            SurfGeom::Cone(Cone { frame, r0: s.x, alpha, u: (0.0, 2.0 * PI), v: (0.0, (l - s).norm()) })
        }
        CurveGeom::Circle(c) => {
            let cl = rh(c.frame.o);
            let frame = Frame { o: ax.at(0.0, 0.0, cl.y), ..*ax };
            if cl.x.abs() <= gap {
                SurfGeom::Sphere(Sphere::new(frame, c.r))
            } else {
                SurfGeom::Torus(Torus::new(frame, cl.x, c.r))
            }
        }
        CurveGeom::Ellipse(_) | CurveGeom::Nurbs(_) => {
            let nc = match &q.curve {
                CurveGeom::Ellipse(e) => e.to_nurbs(),
                CurveGeom::Nurbs(n) => n.clone(),
                _ => unreachable!(),
            };
            let local = nc.transformed(&Transform::from_frame(ax).inverse());
            SurfGeom::Nurbs(NurbsSurface::revolve(ax, &local, 0.0, 2.0 * PI))
        }
    };
    let sense = sense_of(&surf, &q.curve, Vec3::ZERO, &|_, t| ax.x * t.dot(ax.z) - ax.z * t.dot(ax.x), tol);
    (surf, sense)
}

/// The plane of the frame's x and z (its normal −y): where the primitives' profiles are drawn.
fn xz(f: &Frame) -> Frame {
    Frame { o: f.o, x: f.x, y: f.z, z: f.x.cross(f.z) }
}

/// A box dx × dy × dz with a corner at the frame's origin along its axes; faces "+X", "−X",
/// "+Y", "−Y", "+Z", "−Z" in the frame's axes.
pub fn cuboid(f: &Frame, dx: f64, dy: f64, dz: f64, feature: &str) -> Result<Solid, String> {
    if !(dx > 0.0 && dy > 0.0) {
        return Err("a box's sides must be positive lengths".into());
    }
    let p = Profile::polygon(f, &[v2(0.0, 0.0), v2(dx, 0.0), v2(dx, dy), v2(0.0, dy)], &["-Y", "+X", "+Y", "-X"]);
    prism(&p, dz, feature, "-Z", "+Z")
}

pub(crate) fn line(a: Point3, b: Point3) -> CurveGeom {
    CurveGeom::Line(Line { o: a, d: (b - a).unit().unwrap_or(Vec3::X), t0: 0.0, t1: a.dist(b) })
}

/// A profile of straight pieces in the frame's xz plane through points (x, z), tagged.
fn xz_polygon(f: &Frame, pts: &[(f64, f64)], tags: &[&str]) -> Profile {
    let n = pts.len();
    let at = |i: usize| f.at(pts[i % n].0, 0.0, pts[i % n].1);
    Profile { frame: xz(f), loops: vec![(0..n).map(|i| ProfilePiece { curve: line(at(i), at(i + 1)), tag: tags[i].into() }).collect()] }
}

/// A cylinder of radius r from the frame's origin up its z by h: faces "bottom", "side", "top".
pub fn cylinder(f: &Frame, r: f64, h: f64, feature: &str) -> Result<Solid, String> {
    if !(r > 0.0 && h > 0.0) {
        return Err("a cylinder's radius and height must be positive lengths".into());
    }
    revolve(&xz_polygon(f, &[(0.0, 0.0), (r, 0.0), (r, h), (0.0, h)], &["bottom", "side", "top", "axis"]), f.o, f.z, feature)
}

/// A cone (r_top = 0) or frustum from radius r_bottom at the frame's origin to r_top at height
/// h up its z: faces "bottom", "side" and (a frustum) "top".
pub fn cone(f: &Frame, r_bottom: f64, r_top: f64, h: f64, feature: &str) -> Result<Solid, String> {
    if !(r_bottom > 0.0 && r_top >= 0.0 && h > 0.0) {
        return Err("a cone's radii must be positive (the top may be 0) and its height positive".into());
    }
    let p = if r_top == 0.0 { xz_polygon(f, &[(0.0, 0.0), (r_bottom, 0.0), (0.0, h)], &["bottom", "side", "axis"]) } else { xz_polygon(f, &[(0.0, 0.0), (r_bottom, 0.0), (r_top, h), (0.0, h)], &["bottom", "side", "top", "axis"]) };
    revolve(&p, f.o, f.z, feature)
}

/// A sphere of radius r about the frame's origin: one face, "surface".
pub fn sphere(f: &Frame, r: f64, feature: &str) -> Result<Solid, String> {
    if r.is_nan() || r <= 0.0 {
        return Err("a sphere's radius must be a positive length".into());
    }
    let pf = xz(f);
    let arc = CurveGeom::Circle(Circle { frame: pf, r, t0: -PI / 2.0, t1: PI / 2.0 });
    let (n, s) = (f.at(0.0, 0.0, r), f.at(0.0, 0.0, -r));
    let p = Profile { frame: pf, loops: vec![vec![ProfilePiece { curve: arc, tag: "surface".into() }, ProfilePiece { curve: line(n, s), tag: "axis".into() }]] };
    revolve(&p, f.o, f.z, feature)
}

/// A torus about the frame's z: a tube of radius r round a circle of radius big_r (> r) in the
/// frame's xy plane. One face, "surface".
pub fn torus(f: &Frame, big_r: f64, r: f64, feature: &str) -> Result<Solid, String> {
    if !(r > 0.0 && big_r > r) {
        return Err("a torus needs 0 < r < R".into());
    }
    let pf = xz(f);
    let tube = CurveGeom::Circle(Circle { frame: Frame { o: f.at(big_r, 0.0, 0.0), ..pf }, r, t0: 0.0, t1: 2.0 * PI });
    let p = Profile { frame: pf, loops: vec![vec![ProfilePiece { curve: tube, tag: "surface".into() }]] };
    revolve(&p, f.o, f.z, feature)
}

/// The solid of a sketch region turned about a line of the sketch (`a`, along `d`, in the
/// sketch's coordinates) on the plane `frame`.
pub fn revolve_region(frame: &Frame, r: &Region, a: Vec2, d: Vec2, feature: &str) -> Result<Solid, String> {
    let p = Profile::from_region(frame, r)?;
    revolve(&p, frame.at(a.x, a.y, 0.0), frame.x * d.x + frame.y * d.y, feature)
}

/// The prism of a sketch region on the plane `frame`, `h` along its normal.
pub fn extrude_region(frame: &Frame, r: &Region, h: f64, feature: &str) -> Result<Solid, String> {
    prism(&Profile::from_region(frame, r)?, h, feature, "start", "end")
}
