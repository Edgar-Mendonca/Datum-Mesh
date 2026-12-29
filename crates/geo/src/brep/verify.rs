//! The B-rep's rows of the verification report (benchmark 58 in `datum-core`): the Euler
//! characteristic of every primitive and of solids with a hole through them; validity, and the
//! faults named on solids broken on purpose; each Euler operator undone by its inverse; volumes,
//! areas, centroids and inertias against closed forms; display meshes watertight and their
//! volumes within the chord tolerance; STEP files read back the same; lasting names kept through
//! a change of dimensions. Lengths in metres.

use super::build::{cone, cuboid, cylinder, extrude_region, prism, revolve_region, sphere, torus, Profile};
use super::{step, Fault, Solid};
use crate::basics::{v2, v3, Frame, Vec3};
use crate::sketch::{regions, Region, Sketch};
use crate::verify::Row;
use std::f64::consts::PI;

const MA: &str = "Mäntylä, An Introduction to Solid Modeling (1988), §9.2: V − E + F − R = 2(S − H)";
const VAL: &str = "Mäntylä (1988), §§2.2, 10.3: a closed, oriented 2-manifold, its links consistent";
const MI: &str = "Closed form; by the divergence theorem over the exact faces (Mirtich 1996)";
const MESH: &str = "Chord tolerance δ: an inscribed polygon loses about (4/3)(δ/r) of its area";
const P21: &str = "ISO 10303-21 (clear text encoding), AP214; read back by our own reader";
const NAMES: &str = "Lasting names: (feature, role), the same after the dimensions change";
const HAND: &str = "Counted by hand";

fn yes(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

fn at() -> Frame {
    Frame { o: v3(0.1, 0.2, 0.3), ..Frame::WORLD }
}

fn tilted() -> Frame {
    Frame::new(v3(0.3, -0.2, 0.1), v3(1.0, 2.0, 2.0), v3(0.0, 1.0, 0.0)).unwrap()
}

/// A plate w × d with a round hole of radius r centred at (cx, cy), as a sketch region.
fn plate_with_hole(w: f64, d: f64, cx: f64, cy: f64, r: f64) -> Region {
    let mut sk = Sketch::new();
    let (a, b, c, e) = (v2(0.0, 0.0), v2(w, 0.0), v2(w, d), v2(0.0, d));
    sk.line(a, b);
    sk.line(b, c);
    sk.line(c, e);
    sk.line(e, a);
    sk.circle(v2(cx, cy), r);
    regions(&sk).into_iter().find(|x| x.material && !x.holes.is_empty()).expect("a region with a hole")
}

/// A slot: two straight sides of length l, ends of radius r (an obround).
fn slot(l: f64, r: f64) -> Region {
    let mut sk = Sketch::new();
    sk.line(v2(0.0, -r), v2(l, -r));
    sk.arc(v2(l, 0.0), v2(l, -r), v2(l, r));
    sk.line(v2(l, r), v2(0.0, r));
    sk.arc(v2(0.0, 0.0), v2(0.0, r), v2(0.0, -r));
    regions(&sk).into_iter().find(|x| x.material).expect("the slot's region")
}

/// A rectangle [x0, x1] × [y0, y1] as a sketch region.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    let mut sk = Sketch::new();
    let (a, b, c, d) = (v2(x0, y0), v2(x1, y0), v2(x1, y1), v2(x0, y1));
    sk.line(a, b);
    sk.line(b, c);
    sk.line(c, d);
    sk.line(d, a);
    regions(&sk).into_iter().find(|x| x.material).expect("the rectangle's region")
}

/// A stepped shaft's half profile against the y axis: radius r1 up to h1, r2 from h1 to h2.
fn stepped(r1: f64, h1: f64, r2: f64, h2: f64) -> Region {
    let mut sk = Sketch::new();
    let p = [v2(0.0, 0.0), v2(r1, 0.0), v2(r1, h1), v2(r2, h1), v2(r2, h2), v2(0.0, h2)];
    for i in 0..p.len() {
        sk.line(p[i], p[(i + 1) % p.len()]);
    }
    regions(&sk).into_iter().find(|x| x.material).expect("the shaft's region")
}

fn circle_region(c: (f64, f64), r: f64) -> Region {
    let mut sk = Sketch::new();
    sk.circle(v2(c.0, c.1), r);
    regions(&sk).into_iter().find(|x| x.material).expect("the circle's region")
}

fn triangle_region(r: f64, h: f64) -> Region {
    let mut sk = Sketch::new();
    sk.line(v2(0.0, 0.0), v2(r, 0.0));
    sk.line(v2(r, 0.0), v2(0.0, h));
    sk.line(v2(0.0, h), v2(0.0, 0.0));
    regions(&sk).into_iter().find(|x| x.material).expect("the triangle's region")
}

/// The solids of the report: name, solid, its genus by hand, (V, E, F) by hand.
/// A solid of the report: its name, itself, its genus by hand, and (V, E, F) by hand.
type Case = (&'static str, Solid, i64, (usize, usize, usize));

fn solids() -> Vec<Case> {
    let y = v2(0.0, 1.0);
    vec![
        ("Box 0.3 × 0.2 × 0.1 m", cuboid(&at(), 0.3, 0.2, 0.1, "box1").unwrap(), 0, (8, 12, 6)),
        ("Cylinder r 0.05, h 0.2 m", cylinder(&at(), 0.05, 0.2, "cyl1").unwrap(), 0, (2, 3, 3)),
        ("Cone r 0.05, h 0.12 m", cone(&at(), 0.05, 0.0, 0.12, "cone1").unwrap(), 0, (2, 2, 2)),
        ("Frustum r 0.06 to 0.03, h 0.1 m", cone(&at(), 0.06, 0.03, 0.1, "frustum1").unwrap(), 0, (2, 3, 3)),
        ("Sphere r 0.07 m", sphere(&at(), 0.07, "sphere1").unwrap(), 0, (2, 1, 1)),
        ("Torus R 0.1, r 0.03 m", torus(&at(), 0.1, 0.03, "torus1").unwrap(), 1, (1, 2, 1)),
        ("Prism: plate 0.2 × 0.1 with a hole r 0.03, 0.04 thick", extrude_region(&at(), &plate_with_hole(0.2, 0.1, 0.05, 0.05, 0.03), 0.04, "extrude1").unwrap(), 1, (12, 18, 8)),
        ("Prism: slot 0.1 long, r 0.02, 0.03 thick", extrude_region(&at(), &slot(0.1, 0.02), 0.03, "extrude2").unwrap(), 0, (8, 12, 6)),
        ("Revolved rectangle 0.05–0.08 × 0.1 (a tube)", revolve_region(&at(), &rect(0.05, 0.0, 0.08, 0.1), v2(0.0, 0.0), y, "revolve1").unwrap(), 1, (4, 6, 4)),
        ("Revolved stepped shaft r 0.04 / 0.025", revolve_region(&at(), &stepped(0.04, 0.05, 0.025, 0.12), v2(0.0, 0.0), y, "revolve2").unwrap(), 0, (4, 6, 5)),
        ("Revolved circle r 0.02 at 0.06 (a torus in two faces)", revolve_region(&at(), &circle_region((0.06, 0.0), 0.02), v2(0.0, 0.0), y, "revolve3").unwrap(), 1, (2, 4, 2)),
        ("Revolved triangle r 0.05, h 0.08 (a cone)", revolve_region(&at(), &triangle_region(0.05, 0.08), v2(0.0, 0.0), y, "revolve4").unwrap(), 0, (2, 2, 2)),
    ]
}

pub fn brep_verification() -> Vec<Row> {
    let mut v: Vec<Row> = vec![];
    let mut row = |name: &'static str, quantity: &'static str, kind: &'static str, expected: f64, got: f64, tolerance: f64, source: &'static str| v.push(Row { name, quantity, kind, expected, got, tolerance, source });
    let all = solids();
    // Topology.
    for (name, s, h, (nv, ne, nf)) in &all {
        let c = s.counts();
        row(name, "V − E + F − R, which is 2(S − H)", "ratio", (2 * (1 - h)) as f64, c.chi() as f64, 0.0, MA);
        row(name, "Vertices + edges + faces, against the count by hand", "ratio", (nv + ne + nf) as f64, (c.v + c.e + c.f) as f64, 0.0, HAND);
        row(name, "Faults found by the checker (none)", "ratio", 0.0, s.check().len() as f64, 0.0, VAL);
    }
    // Faults on purpose, each named.
    let b = cuboid(&Frame::WORLD, 1.0, 1.0, 1.0, "box").unwrap();
    {
        let mut s = b.clone();
        let f = s.face_named("+Z").unwrap();
        let l = s.f(f).loops[0];
        for h in s.loop_hes(l) {
            s.hes[h] = None;
        }
        s.loops[l] = None;
        s.faces[f] = None;
        let n = s.check().iter().filter(|x| matches!(x, Fault::OpenEdge { .. })).count();
        row("A box with its top face taken away", "Edges named open (its four)", "ratio", 4.0, n as f64, 0.0, VAL);
    }
    {
        let mut s = b.clone();
        let f = s.face_named("+X").unwrap();
        s.fm(f).sense = !s.f(f).sense;
        let k = s.check();
        row("A box with one face's sense turned", "That face named inside out (1 = yes)", "ratio", 1.0, yes(k.len() == 1 && matches!(k[0], Fault::FaceInsideOut { face, .. } if face == f)), 0.0, VAL);
    }
    {
        let mut s = b.clone();
        let vtx = s.vertex_ids().next().unwrap();
        s.verts[vtx].as_mut().unwrap().p += v3(1e-3, 0.0, 0.0);
        let n = s.check().iter().filter(|x| matches!(x, Fault::VertexOffCurve { .. })).count();
        row("A box with a corner moved 1 mm off its edges", "Edges named not ending at it (its three)", "ratio", 3.0, n as f64, 0.0, VAL);
    }
    {
        let mut s = b.clone();
        let f = s.face_named("-Y").unwrap();
        let l = s.f(f).loops[0];
        let hs = s.loop_hes(l);
        let ends: Vec<usize> = hs.iter().map(|&h| s.end_of(h)).collect();
        for (&h, &e) in hs.iter().zip(&ends) {
            let x = s.hm(h);
            std::mem::swap(&mut x.next, &mut x.prev);
            x.origin = e;
        }
        let n = s.check().iter().filter(|x| matches!(x, Fault::SameDirection { .. })).count();
        row("A box with one face's loop run backwards", "Edges named with both sides the same way (its four)", "ratio", 4.0, n as f64, 0.0, VAL);
    }
    {
        let mut s = b.clone();
        let other = cuboid(&Frame { o: v3(1.0, 1.0, 1.0), ..Frame::WORLD }, 1.0, 1.0, 1.0, "box2").unwrap();
        let n0 = s.verts.len();
        s.absorb(&other);
        // The second box's corner at (1, 1, 1) made the same vertex as the first box's.
        let mine = s.vertex_ids().find(|&x| x < n0 && s.v(x).p.dist(v3(1.0, 1.0, 1.0)) < 1e-12).unwrap();
        let theirs = s.vertex_ids().find(|&x| x >= n0 && s.v(x).p.dist(v3(1.0, 1.0, 1.0)) < 1e-12).unwrap();
        for h in s.he_ids().collect::<Vec<_>>() {
            if s.h(h).origin == theirs {
                s.hm(h).origin = mine;
            }
        }
        s.verts[theirs] = None;
        let k = s.check();
        // V − E + F − R = 15 − 24 + 12 = 3 is odd too, and is named.
        row("Two boxes sharing only a corner", "That vertex named non-manifold, χ = 3 named odd (1 = yes)", "ratio", 1.0, yes(k == vec![Fault::NonManifoldVertex { vertex: mine }, Fault::EulerOdd { chi: 3 }]), 0.0, VAL);
    }
    {
        let mut s = b.clone();
        let h = s.he_ids().next().unwrap();
        let n = s.h(h).next;
        s.hm(h).next = s.h(n).next;
        let k = s.check();
        row("A box with one half-edge's link broken", "Faults found, none of them a panic (1 = yes)", "ratio", 1.0, yes(!k.is_empty() && k.iter().all(|x| matches!(x, Fault::BadLinks { .. }))), 0.0, VAL);
    }
    // Euler operators and their inverses.
    {
        let same = |a: &Solid, b: &Solid| a.counts() == b.counts() && b.check().is_empty() && (a.mass().unwrap().volume - b.mass().unwrap().volume).abs() < 1e-14;
        let mut s = b.clone();
        let f = s.face_named("+Z").unwrap();
        let hs = s.loop_hes(s.f(f).loops[0]);
        let (e, _) = s.mef(hs[0], hs[2]).unwrap();
        let c = s.counts();
        let ok1 = c.e == 13 && c.f == 7 && c.chi() == 2;
        s.kef(e, f).unwrap();
        row("mef across the top of a box, then kef", "E + 1, F + 1, then the box again (1 = yes)", "ratio", 1.0, yes(ok1 && same(&b, &s)), 0.0, MA);
        let mut s = b.clone();
        let h = s.he_ids().next().unwrap();
        let (e, nv) = s.mev(h, h, v3(0.5, 0.5, 0.5)).unwrap();
        let c = s.counts();
        let ok1 = c.v == 9 && c.e == 13 && c.chi() == 2;
        s.kev(e, nv).unwrap();
        row("mev (a strut into a face), then kev", "V + 1, E + 1, then the box again (1 = yes)", "ratio", 1.0, yes(ok1 && same(&b, &s)), 0.0, MA);
        let mut s = b.clone();
        let h = s.he_ids().next().unwrap();
        let (e, _) = s.mev(h, h, v3(0.5, 0.5, 0.5)).unwrap();
        let [_, z] = s.e(e).he;
        let face = s.face_of(h);
        let ring = s.kemr(e, z).unwrap();
        let c = s.counts();
        let ok1 = c.e == 12 && c.r == 1 && c.chi() == 2 && s.l(ring).face == face;
        let lone = s.l(ring).he;
        let back_to = s.he_ids().find(|&x| s.h(x).lp != ring && s.face_of(x) == s.l(ring).face && s.h(x).origin == s.h(h).origin).unwrap();
        let e2 = s.mekr(back_to, lone).unwrap();
        let nv = s.h(lone).origin;
        s.kev(e2, nv).unwrap();
        row("kemr (a strut's edge taken, its tip left as a ring), then mekr and kev", "E − 1, R + 1, then the box again (1 = yes)", "ratio", 1.0, yes(ok1 && same(&b, &s)), 0.0, MA);
        let holed = &all[6].1;
        let mut s = holed.clone();
        let top = s.face_named("end").unwrap();
        let ring = s.f(top).loops[1];
        let nf = s.mfkrh(top, ring).unwrap();
        let c = s.counts();
        let ok1 = c.f == 9 && c.r == 1 && c.genus() == Some(0);
        s.kfmrh(top, nf).unwrap();
        row("mfkrh (a plate's hole made a face), then kfmrh", "F + 1, R − 1, H 1 → 0, then the plate again (1 = yes)", "ratio", 1.0, yes(ok1 && same(holed, &s)), 0.0, MA);
        let mut s = Solid::default();
        let (_, f, _) = s.mvfs(v3(0.0, 0.0, 0.0));
        let c = s.counts();
        let ok = c.v == 1 && c.f == 1 && c.s == 1 && c.chi() == 2 && s.kvfs(f).is_ok() && s.counts().v == 0;
        row("mvfs, then kvfs", "A shell of one vertex and one face (χ = 2), then nothing (1 = yes)", "ratio", 1.0, yes(ok), 0.0, MA);
    }
    // Mass properties.
    let m = |s: &Solid| s.mass().unwrap();
    {
        let (a, bb, c) = (0.3, 0.2, 0.1);
        let p = m(&all[0].1);
        let vol = a * bb * c;
        row("Box 0.3 × 0.2 × 0.1 m", "Volume", "vol", vol, p.volume, 1e-12, MI);
        row("Box 0.3 × 0.2 × 0.1 m", "Area", "area", 2.0 * (a * bb + bb * c + c * a), p.area, 1e-12, MI);
        row("Box 0.3 × 0.2 × 0.1 m", "Centroid x (corner at 0.1, 0.2, 0.3)", "len", 0.1 + a / 2.0, p.centroid.x, 1e-12, MI);
        row("Box 0.3 × 0.2 × 0.1 m", "Centroid z", "len", 0.3 + c / 2.0, p.centroid.z, 1e-12, MI);
        row("Box 0.3 × 0.2 × 0.1 m", "Ixx about the centroid, V(b² + c²)/12", "ratio", vol * (bb * bb + c * c) / 12.0, p.inertia[0][0], 1e-11, MI);
        row("Box 0.3 × 0.2 × 0.1 m", "Izz about the centroid, V(a² + b²)/12", "ratio", vol * (a * a + bb * bb) / 12.0, p.inertia[2][2], 1e-11, MI);
        let t = m(&cuboid(&tilted(), a, bb, c, "boxt").unwrap());
        row("Box 0.3 × 0.2 × 0.1 m on a tilted frame", "Volume", "vol", vol, t.volume, 1e-12, MI);
        row("Box 0.3 × 0.2 × 0.1 m on a tilted frame", "Ixx + Iyy + Izz (any axes), V(a² + b² + c²)/6", "ratio", vol * (a * a + bb * bb + c * c) / 6.0, t.inertia[0][0] + t.inertia[1][1] + t.inertia[2][2], 1e-11, MI);
    }
    {
        let (r, h) = (0.05, 0.2);
        let p = m(&all[1].1);
        let vol = PI * r * r * h;
        row("Cylinder r 0.05, h 0.2 m", "Volume, πr²h", "vol", vol, p.volume, 1e-12, MI);
        row("Cylinder r 0.05, h 0.2 m", "Area, 2πr² + 2πrh", "area", 2.0 * PI * r * r + 2.0 * PI * r * h, p.area, 1e-12, MI);
        row("Cylinder r 0.05, h 0.2 m", "Centroid z, h/2 above the base", "len", 0.3 + h / 2.0, p.centroid.z, 1e-12, MI);
        row("Cylinder r 0.05, h 0.2 m", "Izz (the axis), Vr²/2", "ratio", vol * r * r / 2.0, p.inertia[2][2], 1e-11, MI);
        row("Cylinder r 0.05, h 0.2 m", "Ixx about the centroid, V(3r² + h²)/12", "ratio", vol * (3.0 * r * r + h * h) / 12.0, p.inertia[0][0], 1e-11, MI);
    }
    {
        let (r, h) = (0.05, 0.12);
        let p = m(&all[2].1);
        let vol = PI * r * r * h / 3.0;
        row("Cone r 0.05, h 0.12 m", "Volume, πr²h/3", "vol", vol, p.volume, 1e-12, MI);
        row("Cone r 0.05, h 0.12 m", "Area, πr² + πr√(r² + h²)", "area", PI * r * r + PI * r * (r * r + h * h).sqrt(), p.area, 1e-12, MI);
        row("Cone r 0.05, h 0.12 m", "Centroid z, h/4 above the base", "len", 0.3 + h / 4.0, p.centroid.z, 1e-12, MI);
        row("Cone r 0.05, h 0.12 m", "Izz (the axis), 3Vr²/10", "ratio", 0.3 * vol * r * r, p.inertia[2][2], 1e-11, MI);
        row("Cone r 0.05, h 0.12 m", "Ixx about the centroid, V(3r²/20 + 3h²/80)", "ratio", vol * (3.0 * r * r / 20.0 + 3.0 * h * h / 80.0), p.inertia[0][0], 1e-11, MI);
    }
    {
        let (r1, r2, h) = (0.06, 0.03, 0.1);
        let p = m(&all[3].1);
        let q = r1 * r1 + r1 * r2 + r2 * r2;
        row("Frustum r 0.06 to 0.03, h 0.1 m", "Volume, πh(R² + Rr + r²)/3", "vol", PI * h * q / 3.0, p.volume, 1e-12, MI);
        row("Frustum r 0.06 to 0.03, h 0.1 m", "Area, π(R² + r²) + π(R + r)√((R − r)² + h²)", "area", PI * (r1 * r1 + r2 * r2) + PI * (r1 + r2) * ((r1 - r2).powi(2) + h * h).sqrt(), p.area, 1e-12, MI);
        row("Frustum r 0.06 to 0.03, h 0.1 m", "Centroid z, h(R² + 2Rr + 3r²)/4(R² + Rr + r²)", "len", 0.3 + h * (r1 * r1 + 2.0 * r1 * r2 + 3.0 * r2 * r2) / (4.0 * q), p.centroid.z, 1e-12, MI);
    }
    {
        let r = 0.07;
        let p = m(&all[4].1);
        let vol = 4.0 / 3.0 * PI * r * r * r;
        row("Sphere r 0.07 m", "Volume, 4πr³/3", "vol", vol, p.volume, 1e-12, MI);
        row("Sphere r 0.07 m", "Area, 4πr²", "area", 4.0 * PI * r * r, p.area, 1e-12, MI);
        row("Sphere r 0.07 m", "Centroid z (centre at 0.3)", "len", 0.3, p.centroid.z, 1e-12, MI);
        row("Sphere r 0.07 m", "Ixx, 2Vr²/5", "ratio", 0.4 * vol * r * r, p.inertia[0][0], 1e-11, MI);
        row("Sphere r 0.07 m", "Izz, 2Vr²/5", "ratio", 0.4 * vol * r * r, p.inertia[2][2], 1e-11, MI);
    }
    {
        let (big, r) = (0.1, 0.03);
        let p = m(&all[5].1);
        let vol = 2.0 * PI * PI * big * r * r;
        row("Torus R 0.1, r 0.03 m", "Volume, 2π²Rr²", "vol", vol, p.volume, 1e-12, MI);
        row("Torus R 0.1, r 0.03 m", "Area, 4π²Rr", "area", 4.0 * PI * PI * big * r, p.area, 1e-12, MI);
        row("Torus R 0.1, r 0.03 m", "Izz (the axis), V(R² + 3r²/4)", "ratio", vol * (big * big + 0.75 * r * r), p.inertia[2][2], 1e-11, MI);
        row("Torus R 0.1, r 0.03 m", "Ixx, V(R²/2 + 5r²/8)", "ratio", vol * (big * big / 2.0 + 5.0 * r * r / 8.0), p.inertia[0][0], 1e-11, MI);
    }
    {
        let (w, d, cx, cy, r, h) = (0.2, 0.1, 0.05, 0.05, 0.03, 0.04);
        let p = m(&all[6].1);
        let (ap, ah) = (w * d, PI * r * r);
        let area = ap - ah;
        let gx = (ap * w / 2.0 - ah * cx) / area;
        let gy = (ap * d / 2.0 - ah * cy) / area;
        // Izz of the plate less the disc, about the centroid (parallel axes), times the height.
        let jz = ap * (w * w + d * d) / 12.0 + ap * ((w / 2.0 - gx).powi(2) + (d / 2.0 - gy).powi(2)) - (ah * r * r / 2.0 + ah * ((cx - gx).powi(2) + (cy - gy).powi(2)));
        let name = "Prism: plate 0.2 × 0.1 with a hole r 0.03, 0.04 thick";
        row(name, "Volume, (wd − πr²)h", "vol", area * h, p.volume, 1e-12, MI);
        row(name, "Area, 2(wd − πr²) + 2(w + d)h + 2πrh", "area", 2.0 * area + 2.0 * (w + d) * h + 2.0 * PI * r * h, p.area, 1e-12, MI);
        row(name, "Centroid x, the plate's less the hole's", "len", 0.1 + gx, p.centroid.x, 1e-12, MI);
        row(name, "Izz about the centroid, plate less disc by parallel axes", "ratio", jz * h, p.inertia[2][2], 1e-11, MI);
    }
    {
        let (l, r, h) = (0.1, 0.02, 0.03);
        let reg = slot(l, r);
        let p = m(&all[7].1);
        row("Prism: slot 0.1 long, r 0.02, 0.03 thick", "Volume, (2rl + πr²)h", "vol", (2.0 * r * l + PI * r * r) * h, p.volume, 1e-12, MI);
        row("Prism: slot 0.1 long, r 0.02, 0.03 thick", "Volume, the sketch region's exact area × h", "vol", reg.area * h, p.volume, 1e-12, MI);
        row("Prism: slot 0.1 long, r 0.02, 0.03 thick", "Area, 2(2rl + πr²) + (2l + 2πr)h", "area", 2.0 * (2.0 * r * l + PI * r * r) + (2.0 * l + 2.0 * PI * r) * h, p.area, 1e-12, MI);
    }
    {
        let (r1, r2, h) = (0.05, 0.08, 0.1);
        let p = m(&all[8].1);
        let vol = PI * (r2 * r2 - r1 * r1) * h;
        let name = "Revolved rectangle 0.05–0.08 × 0.1 (a tube)";
        row(name, "Volume, π(R² − r²)h", "vol", vol, p.volume, 1e-12, MI);
        row(name, "Area, 2π(R² − r²) + 2π(R + r)h", "area", 2.0 * PI * (r2 * r2 - r1 * r1) + 2.0 * PI * (r1 + r2) * h, p.area, 1e-12, MI);
        row(name, "Iyy (the axis), V(R² + r²)/2", "ratio", vol * (r1 * r1 + r2 * r2) / 2.0, p.inertia[1][1], 1e-11, MI);
    }
    {
        let (r1, h1, r2, h2) = (0.04, 0.05, 0.025, 0.12);
        let p = m(&all[9].1);
        let name = "Revolved stepped shaft r 0.04 / 0.025";
        row(name, "Volume, π(r₁²h₁ + r₂²(h₂ − h₁))", "vol", PI * (r1 * r1 * h1 + r2 * r2 * (h2 - h1)), p.volume, 1e-12, MI);
        row(name, "Area, πr₁² + 2πr₁h₁ + π(r₁² − r₂²) + 2πr₂(h₂ − h₁) + πr₂²", "area", PI * r1 * r1 + 2.0 * PI * r1 * h1 + PI * (r1 * r1 - r2 * r2) + 2.0 * PI * r2 * (h2 - h1) + PI * r2 * r2, p.area, 1e-12, MI);
    }
    {
        let (big, r) = (0.06, 0.02);
        let p = m(&all[10].1);
        let name = "Revolved circle r 0.02 at 0.06 (a torus in two faces)";
        row(name, "Volume, 2π²Rr² (Pappus)", "vol", 2.0 * PI * PI * big * r * r, p.volume, 1e-12, MI);
        row(name, "Area, 4π²Rr (Pappus)", "area", 4.0 * PI * PI * big * r, p.area, 1e-12, MI);
    }
    {
        let (r, h) = (0.05, 0.08);
        let p = m(&all[11].1);
        row("Revolved triangle r 0.05, h 0.08 (a cone)", "Volume, πr²h/3", "vol", PI * r * r * h / 3.0, p.volume, 1e-12, MI);
        row("Revolved triangle r 0.05, h 0.08 (a cone)", "Centroid y, h/4 above the base", "len", 0.2 + h / 4.0, p.centroid.y, 1e-12, MI);
    }
    {
        // Faces on NURBS surfaces: an elliptic prism (the side a rational extrusion) and an
        // ellipse turned about an axis (a rational surface of revolution).
        let (a, bb, h, big) = (0.05, 0.03, 0.02, 0.1);
        let ell = |c: (f64, f64)| {
            let mut sk = Sketch::new();
            sk.ellipse(v2(c.0, c.1), v2(c.0 + a, c.1), bb);
            regions(&sk).into_iter().find(|x| x.material).expect("the ellipse's region")
        };
        let p = extrude_region(&at(), &ell((0.0, 0.0)), h, "extrude3").unwrap();
        row("Prism: ellipse a 0.05, b 0.03, 0.02 thick (NURBS side faces)", "Faults found by the checker (none)", "ratio", 0.0, p.check().len() as f64, 0.0, VAL);
        row("Prism: ellipse a 0.05, b 0.03, 0.02 thick (NURBS side faces)", "Volume, πabh", "vol", PI * a * bb * h, m(&p).volume, 1e-12, MI);
        let r = revolve_region(&at(), &ell((big, 0.0)), v2(0.0, 0.0), v2(0.0, 1.0), "revolve5").unwrap();
        row("Revolved ellipse a 0.05, b 0.03 at 0.1 (NURBS faces of revolution)", "Faults found by the checker (none)", "ratio", 0.0, r.check().len() as f64, 0.0, VAL);
        // The rational surface's integrand is not a polynomial: the Gauss rules give it to about
        // 4 × 10⁻¹⁰, not to rounding.
        row("Revolved ellipse a 0.05, b 0.03 at 0.1 (NURBS faces of revolution)", "Volume, 2πR·πab (Pappus); quadrature on a rational surface", "vol", 2.0 * PI * big * PI * a * bb, m(&r).volume, 1e-9, MI);
    }
    // Display meshes: the smallest radius of curvature r of each, for the chord bound.
    for ((name, s, _, _), r) in all.iter().zip([f64::INFINITY, 0.05, 0.05, 0.03, 0.07, 0.03, 0.03]) {
        let size = s.bbox().diagonal();
        let exact = m(s).volume;
        let (coarse, fine) = (s.mesh(1e-2 * size, 0.5).unwrap(), s.mesh(1e-3 * size, 0.5).unwrap());
        let chord = 1e-3 * size;
        row(name, "Display mesh at chord 10⁻³ of its size: watertight (1 = yes)", "ratio", 1.0, yes(fine.watertight() && coarse.watertight()), 0.0, "Every mesh edge shared by two triangles, run opposite ways");
        row(name, "Display mesh volume at chord δ = 10⁻³ of its size, within 2δ/r", "vol", exact, fine.volume(), if r.is_finite() { 2.0 * chord / r } else { 1e-12 }, MESH);
        let (e0, e1) = (((coarse.volume() - exact) / exact).abs(), ((fine.volume() - exact) / exact).abs());
        row(name, "Display mesh volume error falls from chord 10⁻² to 10⁻³ (1 = yes)", "ratio", 1.0, yes(e1 < e0 || e0 < 1e-12), 0.0, MESH);
    }
    // STEP round trip.
    for (name, s, _, _) in &all {
        let text = step::to_step(s, "part");
        let back = step::read_solids(&text);
        let Ok(back) = back else {
            row(name, "STEP file read back (1 = yes)", "ratio", 1.0, 0.0, 0.0, P21);
            continue;
        };
        let b = &back[0];
        let (c0, c1) = (s.counts(), b.counts());
        row(name, "STEP read back: V, E, F, R the same (1 = yes)", "ratio", 1.0, yes(back.len() == 1 && c0 == c1), 0.0, P21);
        row(name, "STEP read back: valid (faults found)", "ratio", 0.0, b.check().len() as f64, 0.0, P21);
        row(name, "STEP read back: volume", "vol", m(s).volume, b.mass().map_or(f64::NAN, |x| x.volume), 1e-12, P21);
        row(name, "STEP read back: names of faces and edges the same (1 = yes)", "ratio", 1.0, yes(s.names() == b.names()), 0.0, P21);
    }
    // Lasting names through a change of dimensions.
    {
        let normals = |s: &Solid| -> Vec<(String, Vec3)> {
            let mut v: Vec<(String, Vec3)> = s.face_ids().filter_map(|f| {
                let sf = s.f(f).surface.as_ref()?;
                if let super::SurfGeom::Plane(p) = sf { Some((s.f(f).name.role.clone(), if s.f(f).sense { p.frame.z } else { -p.frame.z })) } else { None }
            }).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        let same_normals = |a: &Solid, b: &Solid| {
            let (x, y) = (normals(a), normals(b));
            x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| p.0 == q.0 && p.1.dist(q.1) < 1e-9)
        };
        let (a, b2) = (cuboid(&at(), 0.3, 0.2, 0.1, "box1").unwrap(), cuboid(&at(), 0.5, 0.15, 0.4, "box1").unwrap());
        row("Box 0.3 × 0.2 × 0.1 rebuilt 0.5 × 0.15 × 0.4", "Face and edge names the same (1 = yes)", "ratio", 1.0, yes(a.names() == b2.names()), 0.0, NAMES);
        row("Box 0.3 × 0.2 × 0.1 rebuilt 0.5 × 0.15 × 0.4", "Each named face faces the same way (1 = yes)", "ratio", 1.0, yes(same_normals(&a, &b2)), 0.0, NAMES);
        row("Box faces", "Named +X, −X, +Y, −Y, +Z, −Z along the frame's axes (1 = yes)", "ratio", 1.0, yes(normals(&a).iter().all(|(n, d)| {
            let want = match n.as_str() { "+X" => Vec3::X, "-X" => -Vec3::X, "+Y" => Vec3::Y, "-Y" => -Vec3::Y, "+Z" => Vec3::Z, _ => -Vec3::Z };
            d.dist(want) < 1e-12
        })), 0.0, NAMES);
        let (p1, p2) = (extrude_region(&at(), &plate_with_hole(0.2, 0.1, 0.05, 0.05, 0.03), 0.04, "extrude1").unwrap(), extrude_region(&at(), &plate_with_hole(0.25, 0.12, 0.08, 0.06, 0.02), 0.07, "extrude1").unwrap());
        row("Plate with a hole rebuilt with other sizes", "Face and edge names the same (1 = yes)", "ratio", 1.0, yes(p1.names() == p2.names()), 0.0, NAMES);
        row("Plate with a hole rebuilt with other sizes", "Each named plane face faces the same way (1 = yes)", "ratio", 1.0, yes(same_normals(&p1, &p2)), 0.0, NAMES);
        let hole_face = |s: &Solid| s.face_named("side:c4.0").map(|f| s.f(f).surface.as_ref().map(|x| x.kind()));
        row("Plate with a hole rebuilt with other sizes", "The hole's faces are still the cylinder of curve 4 (1 = yes)", "ratio", 1.0, yes(hole_face(&p1) == Some(Some("cylinder")) && hole_face(&p2) == Some(Some("cylinder"))), 0.0, NAMES);
        let y = v2(0.0, 1.0);
        let (r1, r2) = (revolve_region(&at(), &stepped(0.04, 0.05, 0.025, 0.12), v2(0.0, 0.0), y, "revolve2").unwrap(), revolve_region(&at(), &stepped(0.06, 0.02, 0.03, 0.2), v2(0.0, 0.0), y, "revolve2").unwrap());
        row("Stepped shaft rebuilt with other radii and lengths", "Face and edge names the same (1 = yes)", "ratio", 1.0, yes(r1.names() == r2.names()), 0.0, NAMES);
        let p = Profile::polygon(&at(), &[v2(0.0, 0.0), v2(0.1, 0.0), v2(0.05, 0.08)], &["a", "b", "c"]);
        let (t1, t2) = (prism(&p, 0.02, "tri", "start", "end").unwrap(), prism(&p, 0.05, "tri", "start", "end").unwrap());
        row("A triangle's prism rebuilt taller", "Face and edge names the same (1 = yes)", "ratio", 1.0, yes(t1.names() == t2.names() && t1.names().0.len() == 5), 0.0, NAMES);
    }
    v
}
