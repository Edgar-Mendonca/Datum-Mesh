//! Solids for checking the hex mesher (0.11.4), built here as the geometry engine builds them:
//! an extruded outline (a bottom, a top and one side face for each piece of the outline, a seam
//! up a full circle), a revolved outline (two end faces, or none for a full turn, and one face of
//! revolution for each piece), and a cone. The corpus (benchmark 49) is a list of them with what
//! the mesher should do with each. Lengths in metres.

use super::geom::{add, cross, mul, Curve, Edge, Face, Surf, Topo, P};
use std::f64::consts::{PI, TAU};

/// A piece of an outline in its plane: from `p` to the next piece's `p` (to itself for a lone
/// piece), straight, or round `arc = (centre, counter-clockwise)`.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub p: [f64; 2],
    pub arc: Option<([f64; 2], bool)>,
}

pub fn line(p: [f64; 2]) -> Piece {
    Piece { p, arc: None }
}
pub fn arc(p: [f64; 2], c: [f64; 2], ccw: bool) -> Piece {
    Piece { p, arc: Some((c, ccw)) }
}
/// A whole circle (one piece starting at angle 0).
pub fn circle(c: [f64; 2], r: f64) -> Vec<Piece> {
    vec![arc([c[0] + r, c[1]], c, true)]
}
/// A polygon of straight pieces.
pub fn poly(pts: &[[f64; 2]]) -> Vec<Piece> {
    pts.iter().map(|&p| line(p)).collect()
}

/// The plane curve of a piece from `a` to `b` (outline coordinates), placed by `at`.
fn piece_curve(pc: &Piece, b: [f64; 2], at: &dyn Fn([f64; 2]) -> P, ex: P, ey: P) -> Curve {
    match pc.arc {
        None => Curve::Line { a: at(pc.p), b: at(b) },
        Some((c, ccw)) => {
            let r = ((pc.p[0] - c[0]).powi(2) + (pc.p[1] - c[1]).powi(2)).sqrt();
            let t0 = (pc.p[1] - c[1]).atan2(pc.p[0] - c[0]);
            let mut t1 = (b[1] - c[1]).atan2(b[0] - c[0]);
            let closed = (pc.p[0] - b[0]).abs() < 1e-15 && (pc.p[1] - b[1]).abs() < 1e-15;
            if ccw {
                while t1 <= t0 + 1e-12 { t1 += TAU; }
                if !closed { while t1 - t0 > TAU { t1 -= TAU; } }
            } else {
                while t1 >= t0 - 1e-12 { t1 -= TAU; }
                if !closed { while t0 - t1 > TAU { t1 += TAU; } }
            }
            Curve::Arc { c: at(c), x: ex, y: ey, r, t0, t1 }
        }
    }
}

/// The area inside an outline's loops (the first the outside, the rest holes), exactly.
pub fn area(loops: &[Vec<Piece>]) -> f64 {
    let signed = |lp: &Vec<Piece>| -> f64 {
        let mut s = 0.0;
        for (i, pc) in lp.iter().enumerate() {
            let b = lp[(i + 1) % lp.len()].p;
            match piece_curve(pc, b, &|q| [q[0], q[1], 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]) {
                Curve::Arc { c, r, t0, t1, .. } => s += 0.5 * (r * r * (t1 - t0) + r * (c[0] * (t1.sin() - t0.sin()) - c[1] * (t1.cos() - t0.cos()))),
                _ => s += 0.5 * (pc.p[0] * b[1] - b[0] * pc.p[1]),
            }
        }
        s
    };
    let mut a = signed(&loops[0]).abs();
    for h in &loops[1..] {
        a -= signed(h).abs();
    }
    a
}

/// An outline in the xy plane extruded `h` along z.
pub fn extrude(name: &str, loops: &[Vec<Piece>], h: f64) -> Topo {
    let mut t = Topo { name: name.into(), volume: Some(area(loops) * h), ..Default::default() };
    let at = |z: f64| move |q: [f64; 2]| [q[0], q[1], z];
    let (ex, ey) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let mut bottom_loops = vec![];
    let mut top_loops = vec![];
    let mut sides = vec![];
    for lp in loops {
        let base = t.verts.len();
        let n = lp.len();
        for pc in lp {
            t.verts.push(at(0.0)(pc.p));
        }
        for pc in lp {
            t.verts.push(at(h)(pc.p));
        }
        let e0 = t.edges.len();
        for (i, pc) in lp.iter().enumerate() {
            let b = lp[(i + 1) % n].p;
            t.edges.push(Edge { v: [base + i, base + (i + 1) % n], curve: piece_curve(pc, b, &at(0.0), ex, ey), name: format!("{name}/e{}", e0 + i) });
        }
        for (i, pc) in lp.iter().enumerate() {
            let b = lp[(i + 1) % n].p;
            t.edges.push(Edge { v: [base + n + i, base + n + (i + 1) % n], curve: piece_curve(pc, b, &at(h), ex, ey), name: format!("{name}/e{}", e0 + n + i) });
        }
        for (i, pc) in lp.iter().enumerate() {
            t.edges.push(Edge { v: [base + i, base + n + i], curve: Curve::Line { a: at(0.0)(pc.p), b: at(h)(pc.p) }, name: format!("{name}/e{}", e0 + 2 * n + i) });
        }
        bottom_loops.push((0..n).map(|i| (e0 + i, true)).collect::<Vec<_>>());
        top_loops.push((0..n).map(|i| (e0 + n + i, true)).collect::<Vec<_>>());
        for (i, pc) in lp.iter().enumerate() {
            let surf = match pc.arc {
                None => {
                    let b = lp[(i + 1) % n].p;
                    let d = [b[0] - pc.p[0], b[1] - pc.p[1], 0.0];
                    let nn = cross(d, [0.0, 0.0, 1.0]);
                    let l = (nn[0] * nn[0] + nn[1] * nn[1]).sqrt();
                    Surf::Plane { o: at(0.0)(pc.p), n: mul(nn, 1.0 / l) }
                }
                Some((c, _)) => Surf::Cylinder { o: at(0.0)(c), a: [0.0, 0.0, 1.0], r: ((pc.p[0] - c[0]).powi(2) + (pc.p[1] - c[1]).powi(2)).sqrt() },
            };
            let lp2 = vec![(e0 + i, true), (e0 + 2 * n + (i + 1) % n, true), (e0 + n + i, false), (e0 + 2 * n + i, false)];
            sides.push(Face { loops: vec![lp2], surf, name: format!("{name}/side{}", e0 / 3 + i) });
        }
    }
    t.faces.push(Face { loops: bottom_loops, surf: Surf::Plane { o: [0.0; 3], n: [0.0, 0.0, -1.0] }, name: format!("{name}/bottom") });
    t.faces.push(Face { loops: top_loops, surf: Surf::Plane { o: [0.0, 0.0, h], n: [0.0, 0.0, 1.0] }, name: format!("{name}/top") });
    t.faces.extend(sides);
    t
}

/// An outline in the (x, z) plane (x the distance from the z axis, above 0) turned `angle`
/// radians about the z axis; a full turn (2π) has no end faces.
pub fn revolve(name: &str, loops: &[Vec<Piece>], angle: f64) -> Topo {
    let full = (angle - TAU).abs() < 1e-12;
    // Volume by Pappus: area × the path of its centroid; here from the first moment of the outline,
    // found by sampling its area finely in x (exact enough for a reference: 1e-9).
    let a = area(loops);
    let xbar = moment_x(loops) / a;
    let mut t = Topo { name: name.into(), volume: Some(a * xbar * angle), ..Default::default() };
    let place = |th: f64| move |q: [f64; 2]| [q[0] * th.cos(), q[0] * th.sin(), q[1]];
    let frame = |th: f64| ([th.cos(), th.sin(), 0.0], [0.0, 0.0, 1.0]);
    let mut start_loops = vec![];
    let mut end_loops = vec![];
    let mut sides = vec![];
    for lp in loops {
        let n = lp.len();
        let base = t.verts.len();
        for pc in lp {
            t.verts.push(place(0.0)(pc.p));
        }
        if !full {
            for pc in lp {
                t.verts.push(place(angle)(pc.p));
            }
        }
        let vend = |i: usize| if full { base + i } else { base + n + i };
        let (x0, y0) = frame(0.0);
        let (x1, y1) = frame(angle);
        // The section's pieces at the start (for a full turn, the seams: none for a piece at
        // right angles to the axis, whose face is a flat ring bounded by two circles).
        let flat = |i: usize| lp[i].arc.is_none() && (lp[(i + 1) % n].p[1] - lp[i].p[1]).abs() < 1e-15;
        let mut se = vec![usize::MAX; n];
        for (i, pc) in lp.iter().enumerate() {
            if full && flat(i) {
                continue;
            }
            let b = lp[(i + 1) % n].p;
            se[i] = t.edges.len();
            t.edges.push(Edge { v: [base + i, base + (i + 1) % n], curve: piece_curve(pc, b, &place(0.0), x0, y0), name: format!("{name}/e{}", t.edges.len()) });
        }
        let ee = t.edges.len();
        if !full {
            for (i, pc) in lp.iter().enumerate() {
                let b = lp[(i + 1) % n].p;
                t.edges.push(Edge { v: [vend(i), vend((i + 1) % n)], curve: piece_curve(pc, b, &place(angle), x1, y1), name: format!("{name}/e{}", ee + i) });
            }
        }
        let ea = t.edges.len();
        for (i, pc) in lp.iter().enumerate() {
            let r = pc.p[0];
            t.edges.push(Edge { v: [base + i, vend(i)], curve: Curve::Arc { c: [0.0, 0.0, pc.p[1]], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], r, t0: 0.0, t1: angle }, name: format!("{name}/e{}", ea + i) });
        }
        start_loops.push((0..n).map(|i| (se[i], true)).collect::<Vec<_>>());
        end_loops.push((0..n).map(|i| (ee + i, true)).collect::<Vec<_>>());
        for (i, pc) in lp.iter().enumerate() {
            let b = lp[(i + 1) % n].p;
            let surf = match pc.arc {
                None if (b[1] - pc.p[1]).abs() < 1e-15 => Surf::Plane { o: [0.0, 0.0, b[1]], n: [0.0, 0.0, 1.0] },
                None if (b[0] - pc.p[0]).abs() < 1e-15 => Surf::Cylinder { o: [0.0; 3], a: [0.0, 0.0, 1.0], r: b[0] },
                None => {
                    // The cone through both points: apex on the axis.
                    let (r0, z0, r1, z1) = (pc.p[0], pc.p[1], b[0], b[1]);
                    let za = z0 - r0 * (z1 - z0) / (r1 - r0);
                    let half = ((r1 - r0).abs() / (z1 - z0).abs()).atan();
                    Surf::Cone { apex: [0.0, 0.0, za], a: [0.0, 0.0, (z0 - za).signum()], half }
                }
                Some((c, _)) => {
                    let r = ((pc.p[0] - c[0]).powi(2) + (pc.p[1] - c[1]).powi(2)).sqrt();
                    if c[0].abs() < 1e-15 { Surf::Sphere { c: [0.0, 0.0, c[1]], r } } else { Surf::Torus { c: [0.0, 0.0, c[1]], a: [0.0, 0.0, 1.0], big: c[0], small: r } }
                }
            };
            let loops = if full && flat(i) {
                vec![vec![(ea + i, true)], vec![(ea + (i + 1) % n, false)]]
            } else if full {
                vec![vec![(se[i], true), (ea + (i + 1) % n, true), (se[i], false), (ea + i, false)]]
            } else {
                vec![vec![(se[i], true), (ea + (i + 1) % n, true), (ee + i, false), (ea + i, false)]]
            };
            sides.push(Face { loops, surf, name: format!("{name}/face{}", sides.len()) });
        }
    }
    if !full {
        t.faces.push(Face { loops: start_loops, surf: Surf::Plane { o: [0.0; 3], n: [0.0, -1.0, 0.0] }, name: format!("{name}/start") });
        let (c, s) = (angle.cos(), angle.sin());
        t.faces.push(Face { loops: end_loops, surf: Surf::Plane { o: [0.0; 3], n: [-s, c, 0.0] }, name: format!("{name}/end") });
    }
    t.faces.extend(sides);
    t
}

/// ∫ x dA over the outline (for Pappus), by Green's theorem: ∮ x²/2 dy, arcs integrated exactly.
fn moment_x(loops: &[Vec<Piece>]) -> f64 {
    let signed = |lp: &Vec<Piece>| -> f64 {
        let mut s = 0.0;
        for (i, pc) in lp.iter().enumerate() {
            let b = lp[(i + 1) % lp.len()].p;
            match piece_curve(pc, b, &|q| [q[0], q[1], 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]) {
                Curve::Arc { c, r, t0, t1, .. } => {
                    // ∫ (cx + r cos t)² / 2 · r cos t dt.
                    let f = |t: f64| 0.5 * r * (c[0] * c[0] * t.sin() + c[0] * r * (t + t.sin() * t.cos()) + r * r * (t.sin() - t.sin().powi(3) / 3.0));
                    s += f(t1) - f(t0);
                }
                _ => {
                    let (x0, y0, x1, y1) = (pc.p[0], pc.p[1], b[0], b[1]);
                    s += (y1 - y0) * (x0 * x0 + x0 * x1 + x1 * x1) / 6.0;
                }
            }
        }
        s
    };
    let mut m = signed(&loops[0]).abs();
    for h in &loops[1..] {
        m -= signed(h).abs();
    }
    m
}

/// A cone: base radius `r` on z = 0, tip at height `h`.
pub fn cone(name: &str, r: f64, h: f64) -> Topo {
    let verts = vec![[r, 0.0, 0.0], [0.0, 0.0, h]];
    let edges = vec![
        Edge { v: [0, 1], curve: Curve::Line { a: verts[0], b: verts[1] }, name: format!("{name}/seam") },
        Edge { v: [0, 0], curve: Curve::Arc { c: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], r, t0: 0.0, t1: TAU }, name: format!("{name}/rim") },
    ];
    let faces = vec![
        Face { loops: vec![vec![(0, false), (1, true), (0, true)]], surf: Surf::Cone { apex: verts[1], a: [0.0, 0.0, -1.0], half: (r / h).atan() }, name: format!("{name}/side") },
        Face { loops: vec![vec![(1, false)]], surf: Surf::Plane { o: [0.0; 3], n: [0.0, 0.0, -1.0] }, name: format!("{name}/base") },
    ];
    Topo { name: name.into(), verts, edges, faces, volume: Some(PI * r * r * h / 3.0) }
}

/// One solid of the corpus: what it is, its geometry and the element size to mesh it with
/// (m), and whether the mesher should mesh it.
pub struct Entry {
    pub id: &'static str,
    pub what: &'static str,
    pub solid: Topo,
    pub size: f64,
    pub meshes: bool,
}

/// The corpus: ten solids of the kinds the hex mesher is for, and three it refuses.
pub fn corpus() -> Vec<Entry> {
    let mm = 1e-3;
    let rect = |w: f64, h: f64| poly(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
    let e = |id, what, solid, size, meshes| Entry { id, what, solid, size, meshes };
    // A quarter ring: radii 20 and 40 mm, 15 mm thick.
    let qring = vec![line([20.0 * mm, 0.0]), arc([40.0 * mm, 0.0], [0.0, 0.0], true), line([0.0, 40.0 * mm]), arc([0.0, 20.0 * mm], [0.0, 0.0], false)];
    // An annulus for the elbow (bend radius 300 mm, outside radius 60, wall 10) and the tube.
    let ring = |c: [f64; 2], ro: f64, ri: f64| {
        let mut inner = circle(c, ri);
        inner[0].arc = Some((c, false));
        vec![circle(c, ro), inner]
    };
    let mut plate = vec![rect(80.0 * mm, 50.0 * mm)];
    let mut hole = circle([55.0 * mm, 25.0 * mm], 10.0 * mm);
    hole[0].arc = Some(([55.0 * mm, 25.0 * mm], false));
    plate.push(hole);
    vec![
        e("cube", "A cube 20 mm, mapped as one block", extrude("Cube", &[rect(20.0 * mm, 20.0 * mm)], 20.0 * mm), 5.0 * mm, true),
        e("block", "A cantilever block 100 × 20 × 20 mm, extruded", extrude("Block", &[rect(100.0 * mm, 20.0 * mm)], 20.0 * mm), 5.0 * mm, true),
        e("l", "An L 40 × 30 mm, 10 wide, extruded 10 mm (the L submapped into rectangles)", extrude("L", &[poly(&[[0.0, 0.0], [40.0 * mm, 0.0], [40.0 * mm, 10.0 * mm], [10.0 * mm, 10.0 * mm], [10.0 * mm, 30.0 * mm], [0.0, 30.0 * mm]])], 10.0 * mm), 2.5 * mm, true),
        e("qring", "A quarter ring, radii 20 and 40 mm, 15 mm thick", extrude("QuarterRing", &[qring], 15.0 * mm), 4.0 * mm, true),
        e("cylinder", "A cylinder Ø20 × 100 mm (a disc swept: a square and four patches)", extrude("Cylinder", &[circle([0.0, 0.0], 10.0 * mm)], 100.0 * mm), 2.5 * mm, true),
        e("tube", "A thick tube, radii 20 and 30 mm, 40 mm tall, revolved a full turn", revolve("Tube", &[rect(10.0 * mm, 40.0 * mm).iter().map(|p| line([p.p[0] + 20.0 * mm, p.p[1]])).collect()], TAU), 2.5 * mm, true),
        e("ring", "A ring with cone-shaped ends, radii 20 and 30 mm, revolved a full turn (no end faces: turned round from its section)", revolve("Ring", &[poly(&[[20.0 * mm, 0.0], [30.0 * mm, 5.0 * mm], [30.0 * mm, 45.0 * mm], [20.0 * mm, 40.0 * mm]])], TAU), 2.5 * mm, true),
        e("elbow", "A 90° pipe elbow, bend radius 300 mm, Ø120 × 10 mm wall (the ring swept round)", revolve("Elbow", &ring([300.0 * mm, 0.0], 60.0 * mm, 50.0 * mm), PI / 2.0), 10.0 * mm, true),
        e("steps", "A box on a box the full depth (a T outline, submapped)", extrude("Steps", &[poly(&[[0.0, 0.0], [60.0 * mm, 0.0], [60.0 * mm, 10.0 * mm], [40.0 * mm, 10.0 * mm], [40.0 * mm, 25.0 * mm], [20.0 * mm, 25.0 * mm], [20.0 * mm, 10.0 * mm], [0.0, 10.0 * mm]])], 30.0 * mm), 5.0 * mm, true),
        e("plate", "A plate 80 × 50 × 10 mm with a Ø20 hole (four patches round the hole)", extrude("Plate", &plate, 10.0 * mm), 4.0 * mm, true),
        e("cone", "A cone Ø40 × 40 mm: refused (it comes to a point)", cone("Cone", 20.0 * mm, 40.0 * mm), 4.0 * mm, false),
        e("stack", "A box on a smaller box narrower both ways: refused (it needs two source faces)", stack(), 5.0 * mm, false),
        e("triangle", "A triangular prism: refused (its ends have three corners)", extrude("Prism", &[poly(&[[0.0, 0.0], [30.0 * mm, 0.0], [0.0, 20.0 * mm]])], 10.0 * mm), 4.0 * mm, false),
    ]
}

/// A 40 × 40 × 10 mm box with a 20 × 20 × 10 mm box on top, in the middle: its top and bottom
/// do not match, and no other pair of faces is joined all round by four-sided faces.
pub fn stack() -> Topo {
    let mm = 1e-3;
    let mut t = Topo { name: "Stack".into(), volume: Some((40.0 * 40.0 * 10.0 + 20.0 * 20.0 * 10.0) * mm * mm * mm), ..Default::default() };
    let (a, b, h1, h2) = (40.0 * mm, 10.0 * mm, 10.0 * mm, 20.0 * mm);
    let big = [[0.0, 0.0], [a, 0.0], [a, a], [0.0, a]];
    let small = [[b, b], [a - b, b], [a - b, a - b], [b, a - b]];
    let mut v = |p: [f64; 2], z: f64| { t.verts.push([p[0], p[1], z]); t.verts.len() - 1 };
    let vb: Vec<usize> = big.iter().map(|&p| v(p, 0.0)).collect();
    let vm: Vec<usize> = big.iter().map(|&p| v(p, h1)).collect();
    let vs: Vec<usize> = small.iter().map(|&p| v(p, h1)).collect();
    let vt: Vec<usize> = small.iter().map(|&p| v(p, h2)).collect();
    let mut edge = |t: &mut Topo, i: usize, j: usize, nm: &str| {
        let (pa, pb) = (t.verts[i], t.verts[j]);
        t.edges.push(Edge { v: [i, j], curve: Curve::Line { a: pa, b: pb }, name: format!("Stack/{nm}") });
        t.edges.len() - 1
    };
    let ring = |t: &mut Topo, vv: &[usize], nm: &str, edge: &mut dyn FnMut(&mut Topo, usize, usize, &str) -> usize| -> Vec<usize> { (0..4).map(|i| edge(t, vv[i], vv[(i + 1) % 4], &format!("{nm}{i}"))).collect() };
    let eb = ring(&mut t, &vb, "b", &mut edge);
    let em = ring(&mut t, &vm, "m", &mut edge);
    let es = ring(&mut t, &vs, "s", &mut edge);
    let et = ring(&mut t, &vt, "t", &mut edge);
    let ub: Vec<usize> = (0..4).map(|i| edge(&mut t, vb[i], vm[i], &format!("ub{i}"))).collect();
    let us: Vec<usize> = (0..4).map(|i| edge(&mut t, vs[i], vt[i], &format!("us{i}"))).collect();
    let pl = |o: P, n: P| Surf::Plane { o, n };
    t.faces.push(Face { loops: vec![eb.iter().map(|&e| (e, true)).collect()], surf: pl([0.0; 3], [0.0, 0.0, -1.0]), name: "Stack/bottom".into() });
    t.faces.push(Face { loops: vec![em.iter().map(|&e| (e, true)).collect(), es.iter().rev().map(|&e| (e, false)).collect()], surf: pl([0.0, 0.0, h1], [0.0, 0.0, 1.0]), name: "Stack/shoulder".into() });
    t.faces.push(Face { loops: vec![et.iter().map(|&e| (e, true)).collect()], surf: pl([0.0, 0.0, h2], [0.0, 0.0, 1.0]), name: "Stack/top".into() });
    for i in 0..4 {
        let j = (i + 1) % 4;
        let d = add(t.verts[vb[j]], mul(t.verts[vb[i]], -1.0));
        t.faces.push(Face { loops: vec![vec![(eb[i], true), (ub[j], true), (em[i], false), (ub[i], false)]], surf: pl(t.verts[vb[i]], cross(d, [0.0, 0.0, 1.0])), name: format!("Stack/side{i}") });
        let d = add(t.verts[vs[j]], mul(t.verts[vs[i]], -1.0));
        t.faces.push(Face { loops: vec![vec![(es[i], true), (us[j], true), (et[i], false), (us[i], false)]], surf: pl(t.verts[vs[i]], cross(d, [0.0, 0.0, 1.0])), name: format!("Stack/upper{i}") });
    }
    t
}
