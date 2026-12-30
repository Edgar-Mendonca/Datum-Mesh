use super::*;
use crate::basics::{v2, v3, Frame};
use crate::brep::build::{cone, cuboid, cylinder, prism, sphere, Profile, ProfilePiece};

fn bx(x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64, name: &str) -> Solid {
    cuboid(&Frame { o: v3(x, y, z), ..Frame::WORLD }, dx, dy, dz, name).unwrap()
}

fn vol(s: &Solid) -> f64 {
    s.mass().unwrap().volume
}

fn ok(a: &Solid, b: &Solid, op: Op) -> Solid {
    let s = boolean(a, b, op, "op").unwrap_or_else(|e| panic!("{op:?}: {e}"));
    assert!(s.check().is_empty(), "{op:?}: {:?}", s.check());
    s
}

#[test]
fn box_with_box() {
    let a = bx(0.0, 0.0, 0.0, 2.0, 2.0, 2.0, "a");
    let b = bx(1.0, 1.0, 1.0, 2.0, 2.0, 2.0, "b");
    for (op, v) in [(Op::Union, 15.0), (Op::Intersect, 1.0), (Op::Subtract, 7.0)] {
        assert!((vol(&ok(&a, &b, op)) - v).abs() < 1e-12, "{op:?}");
    }
    // Offset along one axis only: faces on common planes, merged.
    let c = bx(1.0, 0.0, 0.0, 2.0, 2.0, 2.0, "c");
    let u = ok(&a, &c, Op::Union);
    assert!((vol(&u) - 12.0).abs() < 1e-12);
    assert_eq!(u.counts().f, 6, "{:?}", u.names().0);
    let i = ok(&a, &c, Op::Intersect);
    assert!((vol(&i) - 4.0).abs() < 1e-12);
    assert_eq!(i.counts().f, 6);
    let d = ok(&a, &c, Op::Subtract);
    assert!((vol(&d) - 4.0).abs() < 1e-12);
    assert_eq!(d.counts().f, 6);
}

#[test]
fn box_minus_cylinder_through_and_blind() {
    let a = bx(0.0, 0.0, 0.0, 4.0, 4.0, 1.0, "a");
    let c = cylinder(&Frame { o: v3(2.0, 2.0, -1.0), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap();
    let s = ok(&a, &c, Op::Subtract);
    assert!((vol(&s) - (16.0 - PI)).abs() < 1e-10, "{}", vol(&s));
    let c2 = cylinder(&Frame { o: v3(2.0, 2.0, 0.5), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap();
    let s2 = ok(&a, &c2, Op::Subtract);
    assert!((vol(&s2) - (16.0 - PI * 0.5)).abs() < 1e-10, "{}", vol(&s2));
    // A cylinder across an edge of the box.
    let c3 = cylinder(&Frame { o: v3(4.0, 2.0, -1.0), ..Frame::WORLD }, 1.0, 3.0, "c").unwrap();
    let s3 = ok(&a, &c3, Op::Subtract);
    assert!((vol(&s3) - (16.0 - PI / 2.0)).abs() < 1e-10, "{}", vol(&s3));
}

#[test]
fn steinmetz() {
    let x = Frame { o: v3(-2.0, 0.0, 0.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
    let y = Frame { o: v3(0.0, -2.0, 0.0), x: Vec3::Z, y: Vec3::X, z: Vec3::Y };
    let (a, b) = (cylinder(&x, 1.0, 4.0, "a").unwrap(), cylinder(&y, 1.0, 4.0, "b").unwrap());
    let s = ok(&a, &b, Op::Intersect);
    assert!((vol(&s) - 16.0 / 3.0).abs() < 1e-9, "{}", vol(&s));
}

#[test]
fn sphere_minus_box() {
    let s = sphere(&Frame::WORLD, 1.0, "s").unwrap();
    let b = bx(0.0, -2.0, -2.0, 3.0, 4.0, 4.0, "b");
    let h = ok(&s, &b, Op::Subtract);
    assert!((vol(&h) - 2.0 * PI / 3.0).abs() < 1e-9, "{}", vol(&h));
    let b2 = bx(-2.0, -2.0, 0.5, 4.0, 4.0, 4.0, "b");
    let cap = PI * 0.25 * (3.0 - 0.5) / 3.0;
    let h2 = ok(&s, &b2, Op::Subtract);
    assert!((vol(&h2) - (4.0 * PI / 3.0 - cap)).abs() < 1e-9, "{}", vol(&h2));
}

#[test]
fn cone_with_cylinder() {
    let c = cylinder(&Frame::WORLD, 1.0, 2.0, "c").unwrap();
    let k = cone(&Frame { o: v3(0.0, 0.0, 1.0), ..Frame::WORLD }, 1.5, 0.0, 2.0, "k").unwrap();
    let overlap = PI * 2.0 / 3.0 + PI * (1.0 - 0.421875) / 2.25;
    let u = ok(&c, &k, Op::Union);
    assert!((vol(&u) - (2.0 * PI + 1.5 * PI - overlap)).abs() < 1e-9, "{}", vol(&u));
    let i = ok(&c, &k, Op::Intersect);
    assert!((vol(&i) - overlap).abs() < 1e-9, "{}", vol(&i));
}

#[test]
fn bracket_with_cross_holes() {
    let base = bx(0.0, 0.0, 0.0, 4.0, 2.0, 0.5, "base");
    let up = bx(0.0, 0.0, 0.0, 0.5, 2.0, 3.0, "up");
    let l = ok(&base, &up, Op::Union);
    assert!((vol(&l) - 6.5).abs() < 1e-12);
    let h1 = cylinder(&Frame { o: v3(2.5, 1.0, -1.0), ..Frame::WORLD }, 0.3, 3.0, "h1").unwrap();
    let h2 = cylinder(&Frame { o: v3(-1.0, 1.0, 2.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X }, 0.3, 3.0, "h2").unwrap();
    let s = ok(&ok(&l, &h1, Op::Subtract), &h2, Op::Subtract);
    assert!((vol(&s) - (6.5 - PI * 0.09)).abs() < 1e-10, "{}", vol(&s));
}

#[test]
fn plate_with_slot_over_an_edge() {
    let plate = bx(0.0, 0.0, 0.0, 4.0, 2.0, 0.5, "p");
    let fr = Frame { o: v3(0.0, 0.0, -1.0), ..Frame::WORLD };
    let at = |x: f64, y: f64| fr.at(x, y, 0.0);
    let arc = |cx: f64, t0: f64| CurveGeom::Circle(Circle { frame: Frame { o: at(cx, 1.0), ..fr }, r: 0.3, t0, t1: t0 + PI });
    let line = |a: Point3, b: Point3| CurveGeom::Line(Line { o: a, d: (b - a).unit().unwrap(), t0: 0.0, t1: a.dist(b) });
    let p = Profile { frame: fr, loops: vec![vec![
        ProfilePiece { curve: line(at(3.0, 0.7), at(5.0, 0.7)), tag: "a".into() },
        ProfilePiece { curve: arc(5.0, -PI / 2.0), tag: "b".into() },
        ProfilePiece { curve: line(at(5.0, 1.3), at(3.0, 1.3)), tag: "c".into() },
        ProfilePiece { curve: arc(3.0, PI / 2.0), tag: "d".into() },
    ]] };
    let slot = prism(&p, 3.0, "slot", "s0", "s1").unwrap();
    let s = ok(&plate, &slot, Op::Subtract);
    assert!((vol(&s) - (4.0 - (0.045 * PI + 0.6) * 0.5)).abs() < 1e-10, "{}", vol(&s));
    let _ = v2(0.0, 0.0);
}

/// ∫∫ over the disc of radius a (in y, z) of the chord 2√(R² − y²): the volume of a cylinder
/// of radius a across the axis of a cylinder of radius R, inside it.
fn cross_volume(a: f64, r: f64) -> f64 {
    let (x, w) = crate::quad::gauss_legendre(64);
    let mut s = 0.0;
    for k in 0..16 {
        let (lo, hi) = (-PI / 2.0 + PI * k as f64 / 16.0, -PI / 2.0 + PI * (k + 1) as f64 / 16.0);
        for (xi, wi) in x.iter().zip(&w) {
            let t = 0.5 * (lo + hi) + 0.5 * (hi - lo) * xi;
            let y = a * t.sin();
            s += wi * 0.5 * (hi - lo) * 2.0 * a * t.cos() * 2.0 * (r * r - y * y).sqrt() * a * t.cos();
        }
    }
    s
}

#[test]
fn tube_with_radial_hole() {
    let outer = cylinder(&Frame::WORLD, 1.0, 4.0, "t").unwrap();
    let inner = cylinder(&Frame { o: v3(0.0, 0.0, -1.0), ..Frame::WORLD }, 0.6, 6.0, "i").unwrap();
    let tube = ok(&outer, &inner, Op::Subtract);
    let vt = PI * (1.0 - 0.36) * 4.0;
    assert!((vol(&tube) - vt).abs() < 1e-10);
    let hole = cylinder(&Frame { o: v3(-2.0, 0.0, 2.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X }, 0.3, 4.0, "h").unwrap();
    let s = ok(&tube, &hole, Op::Subtract);
    let exact = vt - (cross_volume(0.3, 1.0) - cross_volume(0.3, 0.6));
    assert!((vol(&s) - exact).abs() < 1e-8, "{} against {exact}", vol(&s));
}

#[test]
fn box_split_by_an_inclined_plane() {
    let a = bx(0.0, 0.0, 0.0, 2.0, 1.0, 1.0, "a");
    let (lo, hi) = split_by_plane(&a, v3(1.0, 0.0, 0.0), v3(1.0, 0.0, 1.0), "split").unwrap();
    assert!((vol(&lo) - 0.5).abs() < 1e-12 && (vol(&hi) - 1.5).abs() < 1e-12, "{} {}", vol(&lo), vol(&hi));
}

#[test]
fn face_split_by_a_plane() {
    let a = bx(0.0, 0.0, 0.0, 2.0, 1.0, 1.0, "a");
    let f = a.face_named("+Z").unwrap();
    let s = split_face(&a, f, v3(1.0, 0.0, 0.0), Vec3::X, "sf").unwrap();
    assert_eq!(s.counts().f, 7);
    assert!((vol(&s) - 2.0).abs() < 1e-12);
    let names = s.names().0.iter().map(|n| n.role.clone()).collect::<Vec<_>>();
    assert!(names.contains(&"+Z#[a:-X]".to_string()) && names.contains(&"+Z#[a:+X]".to_string()), "{names:?}");
}

pub(crate) struct Lcg(pub u64);
impl Lcg {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The i-th pair of the robustness sweep: two of box, cylinder, sphere and cone, of random
/// sizes, turned and moved at random so that they overlap.
pub(crate) fn random_pair(i: u64) -> (Solid, Solid) {
    let mut r = Lcg(i.wrapping_mul(7919).wrapping_add(17));
    for _ in 0..3 {
        r.next();
    }
    let shape = |r: &mut Lcg, name: &str| -> Solid {
        let k = (r.next() * 4.0) as usize;
        let s = match k {
            0 => cuboid(&Frame::WORLD, 0.5 + r.next() * 1.5, 0.5 + r.next() * 1.5, 0.5 + r.next() * 1.5, name),
            1 => cylinder(&Frame::WORLD, 0.3 + r.next() * 0.7, 0.5 + r.next() * 1.5, name),
            2 => sphere(&Frame::WORLD, 0.3 + r.next() * 0.9, name),
            _ => cone(&Frame::WORLD, 0.4 + r.next() * 0.6, r.next() * 0.3, 0.5 + r.next() * 1.0, name),
        }
        .unwrap();
        let ax = v3(r.next() - 0.5, r.next() - 0.5, r.next() - 0.5);
        let t = crate::basics::Transform::rotation(Vec3::ZERO, ax, r.next() * 6.0).unwrap().then(&crate::basics::Transform::translation(v3(r.next() - 0.5, r.next() - 0.5, r.next() - 0.5)));
        s.transformed(&t)
    };
    (shape(&mut r, "a"), shape(&mut r, "b"))
}

#[test]
fn random_pairs() {
    let only: Option<u64> = std::env::var("DATUM_BOOL_PAIR").ok().and_then(|x| x.parse().ok());
    let mut stats = (0, 0, 0);
    let mut bad = vec![];
    for i in 0..30u64 {
        if only.is_some_and(|o| o != i) {
            continue;
        }
        let (a, b) = random_pair(i);
        let (va, vb) = (vol(&a), vol(&b));
        let t0 = std::time::Instant::now();
        let res: Vec<Result<Solid, String>> = [Op::Union, Op::Intersect, Op::Subtract].iter().map(|&op| boolean(&a, &b, op, "op")).collect();
        let t1 = t0.elapsed().as_secs_f64();
        let kinds = |s: &Solid| s.face_ids().map(|f| s.f(f).surface.as_ref().unwrap().kind()).collect::<Vec<_>>().join(",");
        eprintln!("pair {i}: [{}] [{}] {:.2} s", kinds(&a), kinds(&b), t1);
        for x in &res {
            match x {
                Ok(s) => {
                    stats.0 += 1;
                    assert!(s.check().is_empty());
                }
                Err(e) => {
                    stats.1 += 1;
                    eprintln!("pair {i}: refused: {e}");
                }
            }
        }
        if let (Ok(u), Ok(n), Ok(d)) = (&res[0], &res[1], &res[2]) {
            let (vu, vn, vd) = (vol(u), vol(n), vol(d));
            let e1 = (vu + vn - va - vb).abs() / (va + vb);
            let e2 = (vd - (va - vn)).abs() / (va + vb);
            if e1 > 1e-7 || e2 > 1e-7 {
                stats.2 += 1;
                bad.push(format!("pair {i}: union {vu} meet {vn} minus {vd}, a {va} b {vb}: {e1:.1e} {e2:.1e}"));
            }
        }
    }
    eprintln!("valid {} refused {} additivity off {}", stats.0, stats.1, stats.2);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn touching_and_refusals() {
    let a = bx(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, "a");
    // Face to face: glued into one.
    let b = bx(1.0, 0.0, 0.0, 1.0, 1.0, 1.0, "b");
    let u = ok(&a, &b, Op::Union);
    assert!((vol(&u) - 2.0).abs() < 1e-12 && u.counts().f == 6, "{}", u.counts().f);
    // Face to part of a face.
    let c = bx(1.0, 0.25, 0.25, 1.0, 0.5, 0.5, "c");
    let u = ok(&a, &c, Op::Union);
    assert!((vol(&u) - 1.25).abs() < 1e-12);
    // Along an edge only, at a corner only: refused.
    let e = bx(1.0, 1.0, 0.0, 1.0, 1.0, 1.0, "e");
    let r = boolean(&a, &e, Op::Union, "op");
    eprintln!("edge: {r:?}", r = r.as_ref().map(|s| s.counts()));
    let k = bx(1.0, 1.0, 1.0, 1.0, 1.0, 1.0, "k");
    let r2 = boolean(&a, &k, Op::Union, "op");
    eprintln!("corner: {:?}", r2.as_ref().map(|s| s.counts()));
    for s in [&r, &r2].into_iter().flatten() {
        assert!(s.check().is_empty());
    }
    // Subtracting a solid that only touches leaves the solid.
    let d = ok(&a, &b, Op::Subtract);
    assert!((vol(&d) - 1.0).abs() < 1e-12);
    // The bolt: a shank and a head meeting in a disc.
    let shank = cylinder(&Frame::WORLD, 0.4, 2.0, "shank").unwrap();
    let head = cylinder(&Frame { o: v3(0.0, 0.0, 2.0), ..Frame::WORLD }, 0.65, 0.5, "head").unwrap();
    let bolt = ok(&head, &shank, Op::Union);
    assert!((vol(&bolt) - PI * (0.16 * 2.0 + 0.4225 * 0.5)).abs() < 1e-10, "{}", vol(&bolt));
    assert_eq!(bolt.counts().f, 5, "{:?}", bolt.names().0);
    // Lens of two spheres.
    let s1 = sphere(&Frame::WORLD, 1.0, "s1").unwrap();
    let s2 = sphere(&Frame { o: v3(1.0, 0.0, 0.0), ..Frame::WORLD }, 1.0, "s2").unwrap();
    let lens = ok(&s1, &s2, Op::Intersect);
    assert!((vol(&lens) - 5.0 * PI / 12.0).abs() < 1e-9, "{}", vol(&lens));
}

mod session {
    use crate::feature::session::Session;
    use serde_json::{json, Value};
    use std::f64::consts::PI;

    fn run(s: &mut Session, script: &[(&str, Value)]) {
        for (id, p) in script {
            s.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        for b in s.bodies() {
            assert!(b.solid.check().is_empty(), "{}: {:?}", b.name, b.solid.check());
        }
    }
    fn vols(s: &Session) -> Vec<f64> {
        s.bodies().iter().map(|b| b.solid.mass().unwrap().volume * 1e9).collect()
    }
    fn faces(s: &Session) -> Vec<String> {
        let mut v: Vec<String> = s.bodies().iter().flat_map(|b| b.solid.names().0.into_iter().map(|n| format!("{}/{}", b.name, crate::feature::timeline::shown(&n)))).collect();
        v.sort();
        v
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn combine_split_and_primitives() {
        let two = || vec![("solid.box", json!({"corner": [0, 0, 0], "length": 20, "width": 20, "height": 20})), ("solid.box", json!({"corner": [10, 10, 10], "length": 20, "width": 20, "height": 20}))];
        for (op, v) in [("join", 15000.0), ("cut", 7000.0), ("intersect", 1000.0)] {
            let mut s = Session::new();
            let mut sc = two();
            sc.push(("solid.combine", json!({"target": "Body1", "tools": ["Body2"], "operation": op})));
            run(&mut s, &sc);
            assert_eq!(s.bodies().len(), 1);
            assert!(close(vols(&s)[0], v), "{op}: {:?}", vols(&s));
            eprintln!("{op}: {:?}", faces(&s));
        }
        let mut s = Session::new();
        run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 20, "height": 10})), ("solid.split_body", json!({"body": "Body1", "plane": {"origin": [10, 0, 0], "normal": [1, 0, 0]}}))]);
        assert_eq!(s.bodies().len(), 2);
        assert!(close(vols(&s)[0], 6000.0) && close(vols(&s)[1], 2000.0), "{:?}", vols(&s));
        eprintln!("split: {:?}", faces(&s));
        let mut s = Session::new();
        run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 20, "height": 10})), ("solid.split_face", json!({"faces": [[20, 10, 10]], "body": "Body1", "plane": {"origin": [10, 0, 0], "normal": [1, 0, 0]}}))]);
        assert_eq!(s.bodies()[0].solid.counts().f, 7);
        let mut s = Session::new();
        run(&mut s, &[("solid.sphere", json!({"center": [0, 0, 0], "radius": 10})), ("solid.cone", json!({"base": [30, 0, 0], "radius": 10, "top_radius": 4, "height": 20}))]);
        assert!(close(vols(&s)[0], 4.0 / 3.0 * PI * 1000.0) && close(vols(&s)[1], PI * 20.0 / 3.0 * (100.0 + 40.0 + 16.0)), "{:?}", vols(&s));
    }

    #[test]
    fn refusals_of_g4_lifted() {
        let plate = || vec![("sketch.create", json!({"plane": "XY"})), ("sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "positive"}))];
        // A cut across the plate's edge.
        let mut s = Session::new();
        let mut sc = plate();
        sc.extend([("sketch.create", json!({"plane": "XY"})), ("sketch.circle.center", json!({"center": [40, 10], "radius": 5})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "cut"}))]);
        run(&mut s, &sc);
        assert!(close(vols(&s)[0], 8000.0 - PI * 25.0 * 10.0 / 2.0), "{:?}", vols(&s));
        eprintln!("cut over edge: {:?}", faces(&s));
        // A hole into a curved face, and through a tube.
        let mut s = Session::new();
        run(&mut s, &[("solid.cylinder", json!({"base": [0, 0, 0], "radius": 10, "height": 40})), ("solid.hole", json!({"position": [10, 0, 20], "diameter": 4, "depth": 5}))]);
        assert!(vols(&s)[0] < PI * 4000.0 && vols(&s)[0] > PI * 4000.0 - PI * 4.0 * 6.0, "{:?}", vols(&s));
        eprintln!("hole curved: {:?}", faces(&s));
        // A cut with an island.
        let mut s = Session::new();
        let mut sc = vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 40, "height": 10}))];
        sc.extend([("sketch.create", json!({"plane": {"face": [20, 20, 10], "body": "Body1"}})), ("sketch.rectangle.two_point", json!({"p0": [10, 10], "p1": [30, 30]})), ("sketch.circle.center", json!({"center": [20, 20], "radius": 4})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 5.0, "direction": "negative", "operation": "cut", "profiles": [0]}))]);
        let r = (|| -> Result<(), String> {
            for (id, p) in &sc {
                s.run(id, p)?;
            }
            Ok(())
        })();
        eprintln!("island: {r:?} {:?}", vols(&s));
        // A pocket breaking into a side face (a step).
        let mut s = Session::new();
        let mut sc = plate();
        sc.extend([("sketch.create", json!({"plane": {"face": [20, 10, 10], "body": "Body1"}})), ("sketch.rectangle.two_point", json!({"p0": [30, -5], "p1": [50, 25]})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 4.0, "direction": "negative", "operation": "cut"}))]);
        run(&mut s, &sc);
        assert!(close(vols(&s)[0], 8000.0 - 10.0 * 20.0 * 4.0), "{:?}", vols(&s));
        // A revolved cut: a groove round a cylinder.
        let mut s = Session::new();
        run(&mut s, &[("solid.cylinder", json!({"base": [0, 0, 0], "radius": 10, "height": 40})), ("sketch.create", json!({"plane": "XZ"})), ("sketch.rectangle.two_point", json!({"p0": [8, -18], "p1": [12, -22]})), ("sketch.finish", json!({})), ("solid.revolve", json!({"axis": "y", "angle": 360, "operation": "cut"}))]);
        let groove = PI * (100.0 - 64.0) * 4.0;
        eprintln!("groove: {:?} want {}", vols(&s), PI * 4000.0 - groove);
        // A mirror joined where it meets in two faces.
        let mut s = Session::new();
        run(&mut s, &[("sketch.create", json!({"plane": "XY"})), ("sketch.line", json!({"points": [[0, 0], [20, 0], [20, 20], [0, 20], [0, 15], [10, 15], [10, 5], [0, 5], [0, 0]]})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "positive"})), ("solid.mirror", json!({"bodies": ["Body1"], "plane": "YZ", "combine": true}))]);
        assert_eq!(s.bodies().len(), 1);
        assert!(close(vols(&s)[0], 2.0 * (400.0 - 100.0) * 10.0), "{:?}", vols(&s));
        // A join onto a box.
        let mut s = Session::new();
        run(&mut s, &[("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 20, "height": 10})), ("sketch.create", json!({"plane": "XY"})), ("sketch.circle.center", json!({"center": [20, 10], "radius": 5})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 30.0, "direction": "positive", "operation": "join"}))]);
        assert_eq!(s.bodies().len(), 1);
        assert!(close(vols(&s)[0], 8000.0 + PI * 25.0 * 20.0), "{:?}", vols(&s));
        // A cut patterned along the plate (each copy over the edge too), and a boss patterned.
        let mut s = Session::new();
        let mut sc = plate();
        sc.extend([("sketch.create", json!({"plane": "XY"})), ("sketch.circle.center", json!({"center": [8, 20], "radius": 3})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "cut"})), ("solid.pattern.rectangular", json!({"features": [4], "dir1": [1, 0, 0], "count1": 3, "spacing1": 12}))]);
        run(&mut s, &sc);
        assert!(close(vols(&s)[0], 8000.0 - 3.0 * PI * 9.0 * 10.0 / 2.0), "{:?}", vols(&s));
        assert_eq!(faces(&s).iter().filter(|n| n.starts_with("Body1/F4:side:c1@F5.")).count(), 2, "{:?}", faces(&s));
        eprintln!("pattern: {:?}", faces(&s));
        // Names stay through a rebuild with other sizes.
        let mut s = Session::new();
        let mut sc = plate();
        sc.extend([("sketch.create", json!({"plane": "XY"})), ("sketch.circle.center", json!({"center": [40, 10], "radius": 5})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "cut"}))]);
        run(&mut s, &sc);
        let n0 = faces(&s);
        s.run("timeline.edit", &json!({"feature": 2, "set": {"extent.distance": "8"}})).unwrap();
        assert_eq!(faces(&s), n0);
        assert!(close(vols(&s)[0], 6400.0 - PI * 25.0 * 8.0 / 2.0), "{:?}", vols(&s));
    }
}

#[test]
fn benchmark_rows_pass() {
    let rows = super::verify::boolean_verification();
    let bad: Vec<String> = rows.iter().filter(|r| !r.pass()).map(|r| format!("{} | {}: {} against {} ({:.1e})", r.name, r.quantity, r.got, r.expected, r.error())).collect();
    eprintln!("{} rows", rows.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The sweep over more pairs (DATUM_SWEEP=n, default the benchmark's), with the reasons for the
/// refusals counted.
#[test]
#[ignore]
fn sweep_pairs_report() {
    let n: u64 = std::env::var("DATUM_SWEEP").ok().and_then(|x| x.parse().ok()).unwrap_or(super::verify::SWEEP);
    let (mut ok_, mut inv) = (0, 0);
    let mut why: std::collections::BTreeMap<String, usize> = Default::default();
    let mut worst: f64 = 0.0;
    let grid = std::env::var("DATUM_SWEEP_GRID").is_ok();
    for i in 0..n {
        let (a, b) = if grid { super::verify::grid_pair(i) } else { super::verify::random_pair(i) };
        let r: Vec<Result<Solid, String>> = [Op::Union, Op::Intersect, Op::Subtract].iter().map(|&op| boolean(&a, &b, op, "op")).collect();
        for x in &r {
            match x {
                Ok(s) if s.check().is_empty() => ok_ += 1,
                Ok(_) => inv += 1,
                Err(e) => *why.entry(e.clone()).or_default() += 1,
            }
        }
        let v = |x: &Result<Solid, String>| x.as_ref().map_or(0.0, vol);
        if r[0].is_ok() && r[2].is_ok() && (r[1].is_ok() || r[1].as_ref().err().is_some_and(|e| e.contains("do not overlap"))) {
            let (va, vb) = (vol(&a), vol(&b));
            worst = worst.max(((v(&r[0]) + v(&r[1]) - va - vb).abs() / (va + vb)).max((v(&r[2]) - va + v(&r[1])).abs() / (va + vb)));
        }
    }
    eprintln!("{n} pairs, {} operations: {ok_} valid, {inv} invalid, refused {:?}; worst additivity error {worst:.2e}", 3 * n, why);
    assert_eq!(inv, 0);
}

#[test]
fn display_meshes_of_results() {
    let c = cylinder(&Frame::WORLD, 10.0, 20.0, "c").unwrap();
    let k = cone(&Frame { o: v3(0.0, 0.0, 10.0), ..Frame::WORLD }, 15.0, 0.0, 20.0, "k").unwrap();
    let u = ok(&c, &k, Op::Union);
    let m = u.mesh(u.bbox().diagonal() * 1e-3, 0.2).unwrap();
    assert!(m.watertight());
    let mp = u.mass().unwrap();
    for (f, a) in &mp.face_areas {
        let am: f64 = m.tris.iter().zip(&m.face).filter(|(_, &g)| g == *f).map(|(t, _)| {
            let [p, q, r] = t.map(|i| m.pos[i as usize]);
            (q - p).cross(r - p).norm() / 2.0
        }).sum();
        eprintln!("{} {}: exact {a:.4} mesh {am:.4}", u.f(*f).name, u.f(*f).surface.as_ref().unwrap().kind());
    }
    // The display mesh of a frustum's side runs a little over its area (thin triangles across
    // the curvature, as the G3 mesher makes them): its volume within 1 %.
    assert!((m.volume() - mp.volume).abs() < 1e-2 * mp.volume, "{} {}", m.volume(), mp.volume);
}

#[test]
#[ignore]
fn grid_failures() {
    let n: u64 = std::env::var("DATUM_SWEEP").ok().and_then(|x| x.parse().ok()).unwrap_or(200);
    for i in 0..n {
        let (a, b) = super::verify::grid_pair(i);
        for op in [Op::Union, Op::Intersect, Op::Subtract] {
            if let Err(e) = boolean(&a, &b, op, "op") {
                if !e.contains("do not overlap") {
                    let d = |s: &Solid| {
                        let bb = s.bbox();
                        format!("{} [{:.1},{:.1},{:.1}]-[{:.1},{:.1},{:.1}]", s.face_ids().map(|f| s.f(f).surface.as_ref().unwrap().kind()).collect::<Vec<_>>().join(","), bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z)
                    };
                    eprintln!("grid {i} {op:?}: {e}\n   a {}\n   b {}", d(&a), d(&b));
                }
            }
        }
    }
}
