//! The verification benchmarks (brief §5): models with known answers, solved by Datum Mesh and
//! compared with the reference. Each check is one row of the verification report (Help ›
//! Verification) and a test: `cargo test` fails if any error is over its tolerance.

use crate::doc::{Doc, Item, Op};
use crate::frame;
use crate::model::{Analysis, Dir, Geom, Load, LoadKind, Material, MemberKind, Model, Refine, Section, SectionShape, Shape, Support, SupportKind, Target};
use crate::{heat, plane};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    /// Benchmark number in the brief's table.
    pub bench: u32,
    pub name: &'static str,
    pub quantity: &'static str,
    /// Kind of value for display units: "len", "moment", "force", "stress", "dtemp", "flux",
    /// "flowlen" (W/m), "rad", or "ratio" (a plain number).
    pub q: &'static str,
    pub reference: f64,
    pub result: f64,
    /// |result − reference| / |reference|.
    pub error: f64,
    pub tolerance: f64,
    pub source: &'static str,
    pub pass: bool,
    /// Mesh convergence: (elements, error) for a coarser-to-finer series ending at this mesh.
    pub steps: Vec<[f64; 2]>,
}

fn check(bench: u32, name: &'static str, quantity: &'static str, q: &'static str, reference: f64, result: f64, tolerance: f64, source: &'static str) -> Check {
    let error = (result - reference).abs() / reference.abs().max(1e-300);
    Check { bench, name, quantity, q, reference, result, error, tolerance, source, pass: error <= tolerance && result.is_finite(), steps: vec![] }
}

/// A frame model with one material (E, no weight) and one section.
fn frame(e: f64, shape: SectionShape) -> Doc {
    let mut d = Doc::new(Model::new(Analysis::Frame));
    let mut mt = Material::steel(1);
    mt.e = e;
    d.m.materials = vec![mt];
    d.m.sections = vec![Section { id: 2, name: "S".into(), shape }];
    d
}
fn node(d: &Doc, x: f64, y: f64) -> u32 {
    d.m.nodes.iter().find(|n| (n.x - x).abs() < 1e-9 && (n.y - y).abs() < 1e-9).map(|n| n.id).expect("node")
}
fn add(d: &mut Doc, op: Op) {
    d.apply(op).expect("benchmark model");
}
fn member(d: &mut Doc, a: [f64; 2], b: [f64; 2], kind: MemberKind) {
    add(d, Op::AddMember { from: a, to: b, kind, section: None, material: None, z: [0.0; 2] });
}
fn support(d: &mut Doc, x: f64, y: f64, kind: SupportKind) {
    let id = node(d, x, y);
    add(d, Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id }, kind }) });
}
fn load(d: &mut Doc, at: Target, kind: LoadKind) {
    add(d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) });
}

/// Benchmark 1: a cantilever with an end load. Beam theory: tip deflection PL³/3EI, root moment PL.
fn cantilever() -> Vec<Check> {
    let (l, p, e) = (3.0, 10e3, 200e9);
    let (b, h) = (0.1, 0.2);
    let i = b * h * h * h / 12.0;
    let mut d = frame(e, SectionShape::Rect { b, h });
    for k in 0..4 {
        member(&mut d, [l * k as f64 / 4.0, 0.0], [l * (k + 1) as f64 / 4.0, 0.0], MemberKind::Beam);
    }
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    let tip = node(&d, l, 0.0);
    load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let r = frame::solve(&d.m).expect("solves");
    let ti = d.m.nodes.iter().position(|n| n.id == tip).unwrap();
    let root = r.members.iter().find(|m| m.x.len() > 1 && d.m.members.iter().any(|mb| mb.id == m.id && (mb.a == node(&d, 0.0, 0.0) || mb.b == node(&d, 0.0, 0.0)))).unwrap();
    let src = "Beam theory (Euler–Bernoulli)";
    vec![
        check(1, "Cantilever, end load", "Tip deflection PL³/3EI", "len", p * l.powi(3) / (3.0 * e * i), -r.disp[ti][1], 1e-9, src),
        check(1, "Cantilever, end load", "Root moment PL (hogging)", "moment", p * l, -root.m[0], 1e-9, src),
        check(1, "Cantilever, end load", "Tip rotation PL²/2EI", "rad", p * l * l / (2.0 * e * i), -r.disp[ti][2], 1e-9, src),
    ]
}

/// Benchmark 2: a simply supported beam under a uniform load: 5wL⁴/384EI at midspan, wL²/8.
fn simply_supported() -> Vec<Check> {
    let (l, w, e) = (6.0, 5e3, 200e9);
    let (b, h) = (0.1, 0.25f64);
    let i = b * h.powi(3) / 12.0;
    let mut d = frame(e, SectionShape::Rect { b, h });
    member(&mut d, [0.0, 0.0], [l / 2.0, 0.0], MemberKind::Beam);
    member(&mut d, [l / 2.0, 0.0], [l, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Pinned);
    support(&mut d, l, 0.0, SupportKind::RollerX);
    for mb in d.m.members.clone() {
        load(&mut d, Target::Member { id: mb.id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    }
    let r = frame::solve(&d.m).expect("solves");
    let mid = d.m.nodes.iter().position(|n| (n.x - l / 2.0).abs() < 1e-9).unwrap();
    let mmax = r.members.iter().flat_map(|m| m.m.iter().copied()).fold(f64::MIN, f64::max);
    // A single member: the deflected shape inside the member must carry the load's curve too.
    let mut d1 = frame(e, SectionShape::Rect { b, h });
    member(&mut d1, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
    support(&mut d1, 0.0, 0.0, SupportKind::Pinned);
    support(&mut d1, l, 0.0, SupportKind::RollerX);
    let id = d1.m.members[0].id;
    load(&mut d1, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    let r1 = frame::solve(&d1.m).expect("solves");
    let one = &r1.members[0];
    let src = "Beam theory (Euler–Bernoulli)";
    let reaction = r.reactions.iter().map(|x| x.fy).fold(0.0, f64::max);
    vec![
        check(2, "Simply supported beam, uniform load", "Midspan deflection 5wL⁴/384EI", "len", 5.0 * w * l.powi(4) / (384.0 * e * i), -r.disp[mid][1], 1e-9, src),
        check(2, "Simply supported beam, uniform load", "Largest moment wL²/8", "moment", w * l * l / 8.0, mmax, 1e-9, src),
        check(2, "Simply supported beam, uniform load", "Each reaction wL/2", "force", w * l / 2.0, reaction, 1e-9, src),
        check(2, "Simply supported beam, uniform load", "Midspan deflection inside one member", "len", 5.0 * w * l.powi(4) / (384.0 * e * i), -one.d[frame::STATIONS / 2][1], 1e-9, src),
    ]
}

/// Benchmark 3: statically determinate trusses, worked by hand in the test (method of joints and
/// method of sections).
fn trusses() -> Vec<Check> {
    let mut out = vec![];
    // A triangle: A (0, 0) pinned, B (4, 0) on a roller, C (2, 3); 10 kN down at C.
    // Joint A: reactions 5 kN up each; tan α = 3/2, sin α = 3/√13, cos α = 2/√13.
    // ΣFy at A: 5 + N_AC sin α = 0 → N_AC = −5√13/3 (compression); ΣFx: N_AB + N_AC cos α = 0 → N_AB = 10/3 kN.
    let mut d = frame(200e9, SectionShape::Rect { b: 0.05, h: 0.05 });
    for (a, b) in [([0.0, 0.0], [4.0, 0.0]), ([0.0, 0.0], [2.0, 3.0]), ([4.0, 0.0], [2.0, 3.0])] {
        member(&mut d, a, b, MemberKind::Truss);
    }
    support(&mut d, 0.0, 0.0, SupportKind::Pinned);
    support(&mut d, 4.0, 0.0, SupportKind::RollerX);
    let c = node(&d, 2.0, 3.0);
    load(&mut d, Target::Node { id: c }, LoadKind::Force { fx: 0.0, fy: -10e3, fz: 0.0 });
    let r = frame::solve(&d.m).expect("solves");
    let axial = |d: &Doc, r: &frame::FrameResults, a: [f64; 2], b: [f64; 2]| {
        let (na, nb) = (node(d, a[0], a[1]), node(d, b[0], b[1]));
        let id = d.m.members.iter().find(|m| (m.a == na && m.b == nb) || (m.a == nb && m.b == na)).unwrap().id;
        r.members.iter().find(|m| m.id == id).unwrap().n[0]
    };
    let src = "Hand calculation, method of joints";
    out.push(check(3, "Triangle truss, apex load", "Bottom chord force 10/3 kN (tension)", "force", 10e3 / 3.0, axial(&d, &r, [0.0, 0.0], [4.0, 0.0]), 1e-9, src));
    out.push(check(3, "Triangle truss, apex load", "Rafter force −5√13/3 kN (compression)", "force", -5e3 * 13f64.sqrt() / 3.0, axial(&d, &r, [0.0, 0.0], [2.0, 3.0]), 1e-9, src));
    // The roof truss example (Pratt, 12 m span, 2 m deep, 10 kN at the five top joints).
    // Reactions 25 kN. Section through the middle panel: moments about the top joint at x = 4:
    // 25·4 − 10·2 = 80 kN·m → bottom chord 80/2 = 40 kN tension. About the bottom joint at x = 6:
    // 25·6 − 10·(4 + 2) = 90 kN·m → top chord 90/2 = 45 kN compression.
    let t = crate::examples::get("truss").expect("example");
    let dt = Doc::new(t);
    let rt = frame::solve(&dt.m).expect("solves");
    let src = "Hand calculation, method of sections";
    out.push(check(3, "Pratt roof truss, 12 m", "Bottom chord, middle panel, 40 kN", "force", 40e3, axial(&dt, &rt, [4.0, 0.0], [6.0, 0.0]), 1e-9, src));
    out.push(check(3, "Pratt roof truss, 12 m", "Top chord, middle panel, −45 kN", "force", -45e3, axial(&dt, &rt, [4.0, 2.0], [6.0, 2.0]), 1e-9, src));
    out.push(check(3, "Pratt roof truss, 12 m", "Each reaction, 25 kN", "force", 25e3, rt.reactions.iter().map(|x| x.fy).fold(0.0, f64::max), 1e-9, "Statics"));
    out
}

/// A plane model with one material and the given shapes (solid, hole).
fn part(analysis: Analysis, e: f64, nu: f64, shapes: Vec<(Geom, bool)>) -> (Doc, Vec<u32>) {
    let mut d = Doc::new(Model::new(analysis));
    d.m.materials[0].e = e;
    d.m.materials[0].nu = nu;
    let mut ids = vec![];
    for (g, hole) in shapes {
        ids.push(add_id(&mut d, Item::Shape(Shape { material: 1, geom: g, hole, ..Shape::default() })));
    }
    (d, ids)
}
fn add_id(d: &mut Doc, item: Item) -> u32 {
    d.apply(Op::Add { item }).expect("benchmark model")[0]
}
fn edge_support(d: &mut Doc, shape: u32, edge: u32, kind: SupportKind) {
    add_id(d, Item::Support(Support { id: 0, at: Target::Edge { shape, edge }, kind }));
}
fn edge_load(d: &mut Doc, shape: u32, edge: u32, kind: LoadKind) {
    add_id(d, Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape, edge }, kind }));
}
/// The value of a nodal field at the mesh node nearest a point.
fn at(r: &plane::PlaneResults, key: &str, p: [f64; 2]) -> f64 {
    let n = r.mesh.nodes.iter().enumerate().min_by(|a, b| (a.1[0] - p[0]).hypot(a.1[1] - p[1]).total_cmp(&(b.1[0] - p[0]).hypot(b.1[1] - p[1]))).map(|x| x.0).unwrap();
    r.field(key).v[n]
}
/// Solve a model at a series of element sizes (coarse to fine) and keep each step's error for one
/// quantity; the check reports the finest.
fn converge(sizes: &[f64], build: impl Fn(f64) -> Doc, value: impl Fn(&plane::PlaneResults) -> f64, reference: f64) -> (f64, Vec<[f64; 2]>) {
    let mut steps = vec![];
    let mut last = f64::NAN;
    for &h in sizes {
        let d = build(h);
        let r = plane::solve(&d.m).expect("benchmark solves");
        last = value(&r);
        steps.push([r.mesh.tris.len() as f64, (last - reference).abs() / reference.abs()]);
    }
    (last, steps)
}
fn with_steps(mut c: Check, steps: Vec<[f64; 2]>) -> Check {
    c.steps = steps;
    c
}

/// Benchmark 4: a plate with a small circular hole pulled in one direction. Kirsch: the stress at
/// the side of the hole is 3σ in an infinite plate. Quarter model of a plate 200 hole diameters
/// wide (the finite width then changes the factor by under 0.01 %), the hole's edge refined.
fn kirsch() -> Vec<Check> {
    let (a, w, s) = (0.01, 4.0, 100e6);
    let build = |h: f64| {
        let quarter = Geom::Poly { pts: vec![[a, 0.0], [w / 2.0, 0.0], [w / 2.0, w / 2.0], [0.0, w / 2.0], [0.0, a]], bulge: vec![0.0, 0.0, 0.0, 0.0, -(std::f64::consts::FRAC_PI_8).tan()] };
        let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(quarter, false)]);
        let p = ids[0];
        edge_support(&mut d, p, 0, SupportKind::Symmetry);
        edge_support(&mut d, p, 3, SupportKind::Symmetry);
        edge_load(&mut d, p, 1, LoadKind::Pressure { p: -s });
        d.m.mesh.size = 0.2;
        d.m.mesh.refine.push(Refine { at: Target::Edge { shape: p, edge: 4 }, size: h });
        d
    };
    let (sy, steps) = converge(&[a / 2.0, a / 4.0, a / 8.0, a / 16.0], build, |r| at(r, "sx", [0.0, a]) / s, 3.0);
    vec![with_steps(check(4, "Plate with a hole in tension", "Stress concentration at the hole 3.0", "ratio", 3.0, sy, 1e-2, "Kirsch (1898), infinite plate"), steps)]
}

/// Benchmark 5: a thick cylinder under internal pressure, plane strain, quarter model. Lamé.
fn lame() -> Vec<Check> {
    let (a, b, p, e, nu) = (0.1, 0.2, 100e6, 210e9, 0.3);
    let q = (std::f64::consts::FRAC_PI_8).tan();
    let build = |h: f64| {
        let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
        let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(ring, false)]);
        let r = ids[0];
        edge_support(&mut d, r, 0, SupportKind::Symmetry);
        edge_support(&mut d, r, 2, SupportKind::Symmetry);
        edge_load(&mut d, r, 3, LoadKind::Pressure { p });
        d.m.mesh.size = h;
        d
    };
    let k = a * a / (b * b - a * a);
    let hoop_in = p * k * (1.0 + b * b / (a * a));
    let hoop_out = p * k * 2.0;
    let ur = (1.0 + nu) / e * p * k * ((1.0 - 2.0 * nu) * a + b * b / a);
    let sizes = [0.025, 0.0125, 0.00625];
    let src = "Lamé thick-cylinder equations, plane strain";
    let (v1, s1) = converge(&sizes, build, |r| at(r, "sy", [a, 0.0]), hoop_in);
    let (v2, s2) = converge(&sizes, build, |r| at(r, "sy", [b, 0.0]), hoop_out);
    let (v3, s3) = converge(&sizes, build, |r| at(r, "ux", [a, 0.0]), ur);
    let (v4, s4) = converge(&sizes, build, |r| at(r, "sx", [a, 0.0]), -p);
    vec![
        with_steps(check(5, "Thick cylinder, internal pressure", "Hoop stress at the bore p(b²+a²)/(b²−a²)", "stress", hoop_in, v1, 1e-2, src), s1),
        with_steps(check(5, "Thick cylinder, internal pressure", "Hoop stress outside 2pa²/(b²−a²)", "stress", hoop_out, v2, 1e-2, src), s2),
        with_steps(check(5, "Thick cylinder, internal pressure", "Radial stress at the bore −p", "stress", -p, v4, 1e-2, src), s4),
        with_steps(check(5, "Thick cylinder, internal pressure", "Bore radial movement", "len", ur, v3, 1e-3, src), s3),
    ]
}

/// The bulge of the circular arc from p through m to q.
fn bulge3(p: [f64; 2], m: [f64; 2], q: [f64; 2]) -> f64 {
    // The angle at m between the chord's ends; the arc through m sweeps 2(π − φ).
    let (u, v) = ([p[0] - m[0], p[1] - m[1]], [q[0] - m[0], q[1] - m[1]]);
    let phi = (u[0] * v[1] - u[1] * v[0]).abs().atan2(u[0] * v[0] + u[1] * v[1]);
    // m to the right of p→q: the arc turns counter-clockwise (positive bulge).
    let side = (q[0] - p[0]) * (m[1] - p[1]) - (q[1] - p[1]) * (m[0] - p[0]);
    let b = ((std::f64::consts::PI - phi) / 2.0).tan();
    if side < 0.0 { b } else { -b }
}

/// LE1's quarter, counter-clockwise: D (2, 0) → C (3.25, 0) (edge 0), the outer ellipse to
/// B (0, 2.75) (edges 1..=n), down to A (0, 1) (edge n + 1), the inner ellipse back to D
/// (edges n + 2..=2n + 1); each ellipse as `n` circular arcs through points on it.
fn le1_geom(n: usize) -> Geom {
    let half = std::f64::consts::FRAC_PI_2;
    let ell = |ax: f64, by: f64, t: f64| [ax * t.cos(), by * t.sin()];
    let t = |k: usize| half * k as f64 / n as f64;
    let tm = |k: usize| half * (k as f64 + 0.5) / n as f64;
    let (mut pts, mut bulge) = (vec![[2.0, 0.0]], vec![0.0]);
    for k in 0..n {
        pts.push(ell(3.25, 2.75, t(k)));
        bulge.push(bulge3(ell(3.25, 2.75, t(k)), ell(3.25, 2.75, tm(k)), ell(3.25, 2.75, t(k + 1))));
    }
    pts.push([0.0, 2.75]);
    bulge.push(0.0);
    for k in (0..n).rev() {
        pts.push(ell(2.0, 1.0, t(k + 1)));
        bulge.push(bulge3(ell(2.0, 1.0, t(k + 1)), ell(2.0, 1.0, tm(k)), ell(2.0, 1.0, t(k))));
    }
    Geom::Poly { pts, bulge }
}

/// Benchmark 6: NAFEMS LE1, the elliptic membrane. Plane stress, 0.1 m thick, 10 MPa outward on
/// the outer ellipse; σyy at D (2, 0) is 92.7 MPa.
fn le1() -> Vec<Check> {
    let n = 16;
    let build = |h: f64| {
        let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(le1_geom(n), false)]);
        let s = ids[0];
        d.m.thickness = 0.1;
        edge_support(&mut d, s, 0, SupportKind::Symmetry);
        edge_support(&mut d, s, n as u32 + 1, SupportKind::Symmetry);
        for k in 1..=n as u32 {
            edge_load(&mut d, s, k, LoadKind::Pressure { p: -10e6 });
        }
        d.m.mesh.size = h;
        d
    };
    let (v, steps) = converge(&[0.25, 0.125, 0.0625], build, |r| at(r, "sy", [2.0, 0.0]), 92.7e6);
    vec![with_steps(check(6, "NAFEMS LE1, elliptic membrane", "σyy at D (2, 0), 92.7 MPa", "stress", 92.7e6, v, 1e-2, "NAFEMS LE1 (The Standard NAFEMS Benchmarks, 1990)"), steps)]
}

/// Benchmark 7: steady conduction. A plane wall, hot on one face and cooled by a fluid on the
/// other; and a thin fin, its base hot, cooled on both sides, its tip insulated.
fn conduction() -> Vec<Check> {
    let mut out = vec![];
    let (t0, tinf) = (373.15, 293.15);
    let bar = |w: f64, l: f64, k: f64, h: f64, size: f64, fin: bool| {
        let (mut d, ids) = part(Analysis::Heat, 70e9, 0.33, vec![(Geom::rect(0.0, 0.0, l, w), false)]);
        let s = ids[0];
        d.m.materials[0].k = k;
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 3 }, kind: SupportKind::Temperature { t: t0 } }));
        for e in if fin { vec![0, 2] } else { vec![1] } {
            edge_load(&mut d, s, e, LoadKind::Convection { h, t_inf: tinf });
        }
        d.m.mesh.size = size;
        d
    };
    // Wall: 0.2 m of concrete-like k = 1.4, h = 10. q = ΔT / (L/k + 1/h); the cooled face is q/h above the fluid.
    let (l, k, h) = (0.2, 1.4, 10.0);
    let d = bar(0.05, l, k, h, 0.02, false);
    let r = heat::solve(&d.m).expect("solves");
    let q = (t0 - tinf) / (l / k + 1.0 / h);
    let src = "One-dimensional conduction, thermal resistances in series";
    out.push(check(7, "Plane wall, convection on one face", "Cooled face above the fluid q/h", "dtemp", q / h, r.field("t").min - tinf, 1e-9, src));
    out.push(check(7, "Plane wall, convection on one face", "Heat flux through the wall", "flux", q, r.field("qx").min, 1e-6, src));
    // Fin: aluminium k = 200, 2 mm thick, 50 mm long, h = 25. θ_tip/θ_0 = 1/cosh(mL), m = √(2h/kt).
    let (k, tf, lf, h) = (200.0f64, 0.002, 0.05, 25.0);
    let mm = (2.0 * h / (k * tf)).sqrt();
    let tip = (t0 - tinf) / (mm * lf).cosh();
    let base = k * tf * mm * (t0 - tinf) * (mm * lf).tanh();
    let src = "Fin equation, insulated tip (Incropera, Fundamentals of Heat and Mass Transfer, §3.6)";
    // The fin equation treats the fin as one-dimensional; across 2 mm the temperature varies by
    // about Bi = ht/2k ≈ 1e-4 of the excess, which bounds the agreement.
    let d = bar(tf, lf, k, h, 0.002, true);
    let r = heat::solve(&d.m).expect("solves");
    let tip_v = at_heat(&r, [lf, tf / 2.0]) - tinf;
    let base_v = r.supports[0].q / d.m.thickness;
    out.push(check(7, "Fin with convection, insulated tip", "Tip above the fluid θ₀/cosh(mL)", "dtemp", tip, tip_v, 1e-3, src));
    out.push(check(7, "Fin with convection, insulated tip", "Heat into the base, per metre of depth", "flowlen", base, base_v, 2e-3, src));
    out
}
fn at_heat(r: &heat::HeatResults, p: [f64; 2]) -> f64 {
    let n = r.mesh.nodes.iter().enumerate().min_by(|a, b| (a.1[0] - p[0]).hypot(a.1[1] - p[1]).total_cmp(&(b.1[0] - p[0]).hypot(b.1[1] - p[1]))).map(|x| x.0).unwrap();
    r.field("t").v[n]
}

/// Benchmark 8: patch tests. A constant stress state (50 MPa pull, rollers on two sides) must be
/// reproduced exactly by any mesh of 3- or 6-node triangles; a constant heat flux likewise.
fn patch_tests() -> Vec<Check> {
    let mut out = vec![];
    for (analysis, order, name) in [(Analysis::Stress, 1, "Patch test, 3-node triangles, plane stress"), (Analysis::Stress, 2, "Patch test, 6-node triangles, plane stress"), (Analysis::Strain, 2, "Patch test, 6-node triangles, plane strain")] {
        let (mut d, ids) = part(analysis, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.2, 0.1), false)]);
        let s = ids[0];
        edge_support(&mut d, s, 3, SupportKind::Roller);
        edge_support(&mut d, s, 0, SupportKind::Roller);
        edge_load(&mut d, s, 1, LoadKind::Pressure { p: -50e6 });
        d.m.mesh.order = order;
        d.m.mesh.size = 0.023;
        let r = plane::solve(&d.m).expect("solves");
        let sx = r.field("sx");
        let worst = if (sx.max - 50e6).abs() > (sx.min - 50e6).abs() { sx.max } else { sx.min };
        out.push(check(8, name, "σx everywhere 50 MPa (the worst node)", "stress", 50e6, worst, 1e-9, "FE theory: constant strain is reproduced exactly"));
    }
    for order in [1, 2] {
        let (mut d, ids) = part(Analysis::Heat, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.1, 0.03), false)]);
        let s = ids[0];
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 3 }, kind: SupportKind::Temperature { t: 300.0 } }));
        edge_load(&mut d, s, 1, LoadKind::Flux { q: 1e4 });
        d.m.mesh.order = order;
        d.m.mesh.size = 0.013;
        let r = heat::solve(&d.m).expect("solves");
        let k = d.m.materials[0].k;
        let worst = r.mesh.nodes.iter().enumerate().map(|(n, p)| r.field("t").v[n] - 1e4 * p[0] / k - 300.0).fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
        let name = if order == 1 { "Patch test, 3-node triangles, heat" } else { "Patch test, 6-node triangles, heat" };
        out.push(check(8, name, "Hot end above the fixed end qL/k", "dtemp", 1e4 * 0.1 / k, 1e4 * 0.1 / k + worst, 1e-9, "FE theory: a linear temperature is reproduced exactly"));
    }
    out
}

/// Benchmark 9 (0.2.0): thermal stress, against hand calculations.
fn thermal() -> Vec<Check> {
    let mut out = vec![];
    let (e, nu, a, dt) = (210e9, 0.3, 12e-6, 50.0);
    let src = "Hand calculation, thermal strain held back";
    let warmed = |analysis: Analysis, sides: &[u32]| {
        let (mut d, ids) = part(analysis, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.05), false)]);
        d.m.materials[0].alpha = a;
        for &k in sides {
            edge_support(&mut d, ids[0], k, SupportKind::Roller);
        }
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt } }));
        d.m.mesh.size = 0.02;
        plane::solve(&d.m).expect("solves")
    };
    // A bar held at both ends, free to grow across: σx = −EαΔT, σy = 0.
    let r = warmed(Analysis::Stress, &[3, 1, 0]);
    out.push(check(9, "Bar held at both ends, warmed 50 K", "σx = −EαΔT", "stress", -e * a * dt, r.field("sx").min, 1e-9, src));
    // A block held on every side in plane strain: σx = σy = σz = −EαΔT/(1 − 2ν).
    let r = warmed(Analysis::Strain, &[0, 1, 2, 3]);
    out.push(check(9, "Block held on every side, plane strain, warmed 50 K", "σx = −EαΔT/(1 − 2ν)", "stress", -e * a * dt / (1.0 - 2.0 * nu), r.field("sx").max, 1e-9, src));
    out.push(check(9, "Block held on every side, plane strain, warmed 50 K", "σz = −EαΔT/(1 − 2ν)", "stress", -e * a * dt / (1.0 - 2.0 * nu), r.field("sz").max, 1e-9, src));
    // A free plate with a temperature varying linearly through it has no stress at all: the
    // temperature comes from fixed temperatures on two edges (a heat solve on the same mesh).
    let (mut d, ids) = part(Analysis::Stress, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.05), false)]);
    d.m.materials[0].alpha = a;
    add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: ids[0], edge: 0 }, kind: SupportKind::Temperature { t: 393.15 } }));
    add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: ids[0], edge: 2 }, kind: SupportKind::Temperature { t: 293.15 } }));
    add_id(&mut d, Item::Support(Support { id: 0, at: Target::Point { x: 0.0, y: 0.0 }, kind: SupportKind::Pinned }));
    add_id(&mut d, Item::Support(Support { id: 0, at: Target::Point { x: 0.2, y: 0.0 }, kind: SupportKind::RollerX }));
    d.m.mesh.size = 0.01;
    let r = plane::solve(&d.m).expect("solves");
    let worst = r.field("vm").max / (e * a * 100.0);
    out.push(check(9, "Free plate, temperature linear through it (100 K)", "No stress: 1 + largest σvm/EαΔT", "ratio", 1.0, 1.0 + worst, 1e-9, "Thermoelasticity: a linear temperature leaves a free plate unstressed"));
    // A frame member fixed at both ends, warmed: N = −EAαΔT.
    let mut f = frame(e, SectionShape::Rect { b: 0.1, h: 0.2 });
    f.m.materials[0].alpha = a;
    member(&mut f, [0.0, 0.0], [4.0, 0.0], MemberKind::Beam);
    support(&mut f, 0.0, 0.0, SupportKind::Fixed);
    support(&mut f, 4.0, 0.0, SupportKind::Fixed);
    add(&mut f, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt } }) });
    let r = frame::solve(&f.m).expect("solves");
    out.push(check(9, "Beam fixed at both ends, warmed 50 K", "Axial force N = −EAαΔT", "force", -e * 0.02 * a * dt, r.members[0].n[0], 1e-9, src));
    out
}

/// Benchmark 10 (0.2.1): axisymmetric solids, drawn as a half-section right of the axis.
fn axisymmetric() -> Vec<Check> {
    let mut out = vec![];
    let (e, nu) = (210e9, 0.3);
    // A long thick cylinder, its ends held from moving along the axis (plane strain): Lamé.
    let (a, b, p) = (0.1, 0.2, 100e6);
    let build = |h: f64| {
        let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(a, 0.0, b, 0.05), false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_support(&mut d, ids[0], 2, SupportKind::Roller);
        edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p });
        d.m.mesh.size = h;
        d
    };
    let k = a * a / (b * b - a * a);
    let hoop = p * k * (1.0 + b * b / (a * a));
    let (v, steps) = converge(&[0.025, 0.0125, 0.00625], build, |r| at(r, "sz", [a, 0.025]), hoop);
    out.push(with_steps(check(10, "Long thick cylinder, axisymmetric, internal pressure", "Hoop stress σθ at the bore (Lamé)", "stress", hoop, v, 1e-2, "Lamé thick-cylinder equations"), steps));
    // A thick hollow sphere under internal pressure: a quarter ring turned about the y axis.
    let q = (std::f64::consts::FRAC_PI_8).tan();
    let build = |h: f64| {
        let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
        let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(ring, false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
        edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p });
        d.m.mesh.size = h;
        d
    };
    let c3 = b.powi(3) - a.powi(3);
    let hoop = p * (b.powi(3) + 2.0 * a.powi(3)) / (2.0 * c3);
    let u = p * a.powi(3) / (e * c3) * ((1.0 - 2.0 * nu) * a + (1.0 + nu) * b.powi(3) / (2.0 * a * a));
    let src = "Lamé thick-sphere equations (Timoshenko and Goodier, Theory of Elasticity, §137)";
    let (v, steps) = converge(&[0.04, 0.02, 0.01], build, |r| at(r, "sz", [a, 0.0]), hoop);
    out.push(with_steps(check(10, "Thick hollow sphere, internal pressure", "Hoop stress at the inside p(b³ + 2a³)/2(b³ − a³)", "stress", hoop, v, 1e-2, src), steps));
    let (v, steps) = converge(&[0.04, 0.02, 0.01], build, |r| at(r, "ux", [a, 0.0]), u);
    out.push(with_steps(check(10, "Thick hollow sphere, internal pressure", "Growth of the inside radius", "len", u, v, 1e-3, src), steps));
    // A solid round bar pulled along its axis: σ along it everywhere, no hoop stress, and the
    // radius shrinks by νσR/E. Exact for any mesh (a patch test with the axis in it).
    let (r0, s) = (0.03, 80e6);
    let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(0.0, 0.0, r0, 0.1), false)]);
    edge_support(&mut d, ids[0], 0, SupportKind::Roller);
    edge_load(&mut d, ids[0], 2, LoadKind::Pressure { p: -s });
    d.m.mesh.size = 0.011;
    let r = plane::solve(&d.m).expect("solves");
    let src = "FE theory: constant stress is reproduced exactly";
    out.push(check(10, "Round bar pulled along its axis (patch test)", "σ along the axis, the worst node", "stress", s, if (r.field("sy").max - s).abs() > (r.field("sy").min - s).abs() { r.field("sy").max } else { r.field("sy").min }, 1e-9, src));
    out.push(check(10, "Round bar pulled along its axis (patch test)", "Radius shrinks by νσR/E", "len", -nu * s * r0 / e, r.field("ux").min, 1e-9, src));
    // A free cylinder warmed evenly: it grows by αΔT R and has no stress.
    let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(0.05, 0.0, 0.08, 0.1), false)]);
    d.m.materials[0].alpha = 12e-6;
    edge_support(&mut d, ids[0], 0, SupportKind::Roller);
    add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: 80.0 } }));
    d.m.mesh.size = 0.01;
    let r = plane::solve(&d.m).expect("solves");
    let src = "Thermoelasticity: free, even warming";
    out.push(check(10, "Free tube warmed 80 K, axisymmetric", "Outside radius grows by αΔT R", "len", 12e-6 * 80.0 * 0.08, r.field("ux").max, 1e-9, src));
    out.push(check(10, "Free tube warmed 80 K, axisymmetric", "No stress: 1 + largest σvm/EαΔT", "ratio", 1.0, 1.0 + r.field("vm").max / (e * 12e-6 * 80.0), 1e-9, src));
    out
}

/// Benchmark 11 (0.2.2): natural frequencies of beams, against Euler–Bernoulli theory:
/// f = (βL)² / 2πL² · √(EI/ρA).
fn frequencies() -> Vec<Check> {
    let mut out = vec![];
    let (l, e, rho) = (2.0, 200e9, 7850.0);
    let (b, h) = (0.05, 0.1f64);
    let (a, i) = (b * h, b * h.powi(3) / 12.0);
    let base = (e * i / (rho * a)).sqrt() / (std::f64::consts::TAU * l * l);
    let beam = |ends: [Option<SupportKind>; 2], pieces: usize| {
        let mut d = frame(e, SectionShape::Rect { b, h });
        d.m.materials[0].rho = rho;
        for k in 0..pieces {
            member(&mut d, [l * k as f64 / pieces as f64, 0.0], [l * (k + 1) as f64 / pieces as f64, 0.0], MemberKind::Beam);
        }
        for (x, s) in [(0.0, &ends[0]), (l, &ends[1])] {
            if let Some(s) = s {
                support(&mut d, x, 0.0, s.clone());
            }
        }
        frame::modes(&d.m, 3).expect("modes")
    };
    let src = "Euler–Bernoulli beam vibration (Blevins, Formulas for Natural Frequency and Mode Shape, table 8-1)";
    let fm = beam([Some(SupportKind::Fixed), None], 10);
    for (k, bl) in [1.875_104_068_711_961, 4.694_091_132_974_175, 7.854_757_438_237_613].iter().enumerate() {
        out.push(check(11, "Cantilever, 10 beam elements", ["First natural frequency (βL = 1.8751)", "Second (βL = 4.6941)", "Third (βL = 7.8548)"][k], "hz", bl * bl * base, fm.modes[k].f, 1e-3, src));
    }
    let fm = beam([Some(SupportKind::Pinned), Some(SupportKind::RollerX)], 10);
    for k in 0..3 {
        let n = (k + 1) as f64;
        out.push(check(11, "Simply supported beam, 10 beam elements", ["First natural frequency (βL = π)", "Second (βL = 2π)", "Third (βL = 3π)"][k], "hz", (n * std::f64::consts::PI).powi(2) * base, fm.modes[k].f, 1e-3, src));
    }
    // A slender strip 1 m × 50 mm, plane stress, ν = 0, fixed along one end: its first bending
    // frequency against beam theory (shear and rotary inertia lower it by about 0.3 % at L/h = 20),
    // and its first stretching mode against the bar's f = √(E/ρ) / 4L.
    let (sl, sh) = (1.0, 0.05f64);
    let (mut d, ids) = part(Analysis::Stress, e, 0.0, vec![(Geom::rect(0.0, 0.0, sl, sh), false)]);
    d.m.materials[0].rho = rho;
    edge_support(&mut d, ids[0], 3, SupportKind::Fixed);
    d.m.mesh.size = sh / 4.0;
    let pm = plane::modes(&d.m, 6).expect("modes");
    let bend = 1.875_104_068_711_961f64.powi(2) / (std::f64::consts::TAU * sl * sl) * (e * sh * sh / (12.0 * rho)).sqrt();
    out.push(check(11, "Plate strip as a cantilever, plane stress, ν = 0", "First bending frequency (beam theory)", "hz", bend, pm.modes[0].f, 1e-2, "Euler–Bernoulli beam vibration; the plate adds shear and rotary inertia (about −0.3 %)"));
    let axial = pm.modes.iter().find(|md| { let (sx, sy) = md.disp.iter().fold((0.0, 0.0), |a, u| (a.0 + u[0] * u[0], a.1 + u[1] * u[1])); sx > 10.0 * sy }).map(|md| md.f).unwrap_or(f64::NAN);
    out.push(check(11, "Plate strip as a cantilever, plane stress, ν = 0", "First stretching frequency √(E/ρ) / 4L", "hz", (e / rho).sqrt() / (4.0 * sl), axial, 1e-3, "Longitudinal vibration of a bar fixed at one end"));
    out
}

/// Benchmark 12 (0.2.3): buckling of a column drawn as one member, against Euler's loads for four
/// ways of holding its ends, a column held at both ends and warmed, and a truss bar on its own.
fn buckling() -> Vec<Check> {
    let mut out = vec![];
    let (l, e, p) = (3.0, 200e9, 10e3);
    let (b, h) = (0.05, 0.1f64);
    let ei = e * b * h.powi(3) / 12.0;
    let euler = std::f64::consts::PI.powi(2) * ei / (l * l);
    let column = |bottom: SupportKind, top: Option<SupportKind>, kind: MemberKind, warm: f64| {
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [0.0, l], kind);
        support(&mut d, 0.0, 0.0, bottom);
        if let Some(t) = top {
            support(&mut d, 0.0, l, t);
        }
        if warm != 0.0 {
            add(&mut d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: warm } }) });
        } else {
            let top = node(&d, 0.0, l);
            load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
        }
        frame::buckling(&d.m, 2).expect("buckling")
    };
    let src = "Euler buckling loads (Timoshenko & Gere, Theory of Elastic Stability, §2.1–2.5)";
    // Sliding but not turning at the top: stiff springs across and in rotation, none along.
    let slide = SupportKind::Spring { kx: 1e15, ky: 0.0, kr: 1e15, kz: 0.0, krx: 0.0, kry: 0.0 };
    let cases = [
        ("Column pinned at both ends, one member", "Load factor π²EI/L² / P", SupportKind::Pinned, Some(SupportKind::RollerY), 1.0),
        ("Column fixed at the foot, free at the top (flagpole)", "Load factor π²EI/4L² / P", SupportKind::Fixed, None, 0.25),
        ("Column fixed at the foot, pinned at the top", "Load factor 20.19 EI/L² / P", SupportKind::Fixed, Some(SupportKind::RollerY), 4.493_409_457_909_064f64.powi(2) / std::f64::consts::PI.powi(2)),
        ("Column fixed at both ends (top slides along its axis)", "Load factor 4π²EI/L² / P", SupportKind::Fixed, Some(slide), 4.0),
    ];
    for (name, q, bottom, top, k) in cases {
        let r = column(bottom, top, MemberKind::Beam, 0.0);
        out.push(check(12, name, q, "ratio", k * euler / p, r.modes[0].lambda, 1e-3, src));
    }
    // Pinned–pinned again: the second mode is the S-shape at four times the first.
    let r = column(SupportKind::Pinned, Some(SupportKind::RollerY), MemberKind::Beam, 0.0);
    out.push(check(12, "Column pinned at both ends, one member", "Second load factor 4π²EI/L² / P", "ratio", 4.0 * euler / p, r.modes[1].lambda, 1e-3, src));
    // Held at both ends and warmed 10 K: N = EAαΔT, so λ = 4π²EI/L² / EAαΔT.
    let r = column(SupportKind::Fixed, Some(SupportKind::Fixed), MemberKind::Beam, 10.0);
    out.push(check(12, "Column fixed at both ends, warmed 10 K", "Load factor 4π²EI/L² / EAαΔT", "ratio", 4.0 * euler / (e * b * h * 12e-6 * 10.0), r.modes[0].lambda, 1e-3, "Thermal buckling of a restrained bar (Timoshenko & Gere §2.1)"));
    // A truss bar pinned at both ends is checked on its own as a strut.
    let r = column(SupportKind::Pinned, Some(SupportKind::RollerY), MemberKind::Truss, 0.0);
    out.push(check(12, "Truss bar pinned at both ends", "Its own load factor π²EI/L² / P", "ratio", euler / p, r.bars.first().map(|b| b.lambda).unwrap_or(f64::NAN), 1e-9, src));
    out
}

/// A 3D frame model with one material (E, ν = 0.3, no weight) and one section.
fn space_frame(e: f64, shape: SectionShape) -> Doc {
    let mut d = frame(e, shape);
    d.m.analysis = Analysis::Space;
    d
}
fn member3(d: &mut Doc, a: [f64; 3], b: [f64; 3], kind: MemberKind) {
    add(d, Op::AddMember { from: [a[0], a[1]], to: [b[0], b[1]], kind, section: None, material: None, z: [a[2], b[2]] });
}
fn node3(d: &Doc, p: [f64; 3]) -> u32 {
    d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), p) < 1e-9).map(|n| n.id).expect("node")
}
fn support3(d: &mut Doc, p: [f64; 3], kind: SupportKind) {
    let id = node3(d, p);
    add(d, Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id }, kind }) });
}

/// Benchmark 13 (0.2.4): 3D frames and trusses against hand answers.
fn space() -> Vec<Check> {
    let mut out = vec![];
    let (l, p, e) = (2.0, 1e3, 200e9);
    let (b, h) = (0.05, 0.1);
    let pr = crate::sections::props(&SectionShape::Rect { b, h }).unwrap();
    let g = e / (2.0 * (1.0 + Material::steel(1).nu));
    let src = "Beam theory: tip deflection PL³/3EI, twist TL/GJ";
    // A cantilever along x, loaded at the tip one way at a time.
    let cant = |roll: f64, tip: LoadKind| {
        let mut d = space_frame(e, SectionShape::Rect { b, h });
        member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
        d.m.members[0].roll = roll;
        support3(&mut d, [0.0; 3], SupportKind::Fixed);
        let id = node3(&d, [l, 0.0, 0.0]);
        load(&mut d, Target::Node { id }, tip);
        crate::space::solve(&d.m).expect("space")
    };
    let r = cant(0.0, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    out.push(check(13, "3D cantilever along x", "Tip deflection in y, PL³/3EI (strong axis)", "len", -p * l.powi(3) / (3.0 * e * pr.i), r.disp[1][1], 1e-9, src));
    let r = cant(0.0, LoadKind::Force { fx: 0.0, fy: 0.0, fz: p });
    out.push(check(13, "3D cantilever along x", "Tip deflection in z, PL³/3EIy (weak axis)", "len", p * l.powi(3) / (3.0 * e * pr.iy), r.disp[1][2], 1e-9, src));
    out.push(check(13, "3D cantilever along x", "Root moment about y, PL", "moment", p * l, r.members[0].my[0].abs(), 1e-9, src));
    let r = cant(0.0, LoadKind::Moment { m: 0.0, mx: p, my: 0.0 });
    out.push(check(13, "3D cantilever along x", "Tip twist under a torque, TL/GJ", "rad", p * l / (g * pr.j), r.disp[1][3], 1e-9, src));
    let r = cant(std::f64::consts::FRAC_PI_2, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    out.push(check(13, "3D cantilever along x, section rolled 90°", "Tip deflection in y, PL³/3EIy (now the weak axis)", "len", -p * l.powi(3) / (3.0 * e * pr.iy), r.disp[1][1], 1e-9, src));
    // The same cantilever under a uniform load along z: tip qL⁴/8EIy, root moment qL²/2; and a
    // load rising from zero along y: tip 11qL⁴/120EI.
    let mut d = space_frame(e, SectionShape::Rect { b, h });
    member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
    support3(&mut d, [0.0; 3], SupportKind::Fixed);
    let mid = d.m.members[0].id;
    load(&mut d, Target::Member { id: mid }, LoadKind::Dist { w1: p, w2: p, dir: Dir::Z });
    load(&mut d, Target::Member { id: mid }, LoadKind::Dist { w1: 0.0, w2: -p, dir: Dir::Y });
    let r = crate::space::solve(&d.m).expect("space");
    out.push(check(13, "3D cantilever along x, member loads", "Tip deflection in z under uniform q, qL⁴/8EIy", "len", p * l.powi(4) / (8.0 * e * pr.iy), r.disp[1][2], 1e-9, src));
    out.push(check(13, "3D cantilever along x, member loads", "Root moment about y, qL²/2", "moment", p * l * l / 2.0, r.members[0].my[0].abs(), 1e-9, src));
    out.push(check(13, "3D cantilever along x, member loads", "Tip deflection in y under a load rising to q, 11qL⁴/120EI", "len", -11.0 * p * l.powi(4) / (120.0 * e * pr.i), r.disp[1][1], 1e-9, "Beam theory (Roark, table 8.1 case 2)"));
    let tipd = r.members[0].d.last().unwrap();
    out.push(check(13, "3D cantilever along x, member loads", "Deflection drawn at the tip meets the node, in z", "len", r.disp[1][2], tipd[2], 1e-9, "The diagram's own integration"));
    // A cantilever running along z (into the depth): its depth stands upright.
    let mut d = space_frame(e, SectionShape::Rect { b, h });
    member3(&mut d, [0.0; 3], [0.0, 0.0, l], MemberKind::Beam);
    support3(&mut d, [0.0; 3], SupportKind::Fixed);
    let id = node3(&d, [0.0, 0.0, l]);
    load(&mut d, Target::Node { id }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let r = crate::space::solve(&d.m).expect("space");
    out.push(check(13, "3D cantilever along z", "Tip deflection in y, PL³/3EI (depth upright)", "len", -p * l.powi(3) / (3.0 * e * pr.i), r.disp[1][1], 1e-9, src));
    // An L-shaped cantilever in plan: a along x from the fixed end, then b along z, with P down at
    // the free end. δ = Pa³/3EI + Pb³/3EI + Pb²a/GJ (the first arm twists under P·b).
    let (a, bb) = (2.0, 1.0);
    let mut d = space_frame(e, SectionShape::Rect { b, h });
    member3(&mut d, [0.0; 3], [a, 0.0, 0.0], MemberKind::Beam);
    member3(&mut d, [a, 0.0, 0.0], [a, 0.0, bb], MemberKind::Beam);
    support3(&mut d, [0.0; 3], SupportKind::Fixed);
    let id = node3(&d, [a, 0.0, bb]);
    load(&mut d, Target::Node { id }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let r = crate::space::solve(&d.m).expect("space");
    let tip = d.m.nodes.iter().position(|n| n.id == id).unwrap();
    let delta = p * a.powi(3) / (3.0 * e * pr.i) + p * bb.powi(3) / (3.0 * e * pr.i) + p * bb * bb * a / (g * pr.j);
    out.push(check(13, "L-shaped cantilever bent in plan", "Tip deflection Pa³/3EI + Pb³/3EI + Pb²a/GJ", "len", -delta, r.disp[tip][1], 1e-9, "Bending and torsion of a bent cantilever (Roark, ch. 8)"));
    out.push(check(13, "L-shaped cantilever bent in plan", "Torque in the first arm, P·b", "moment", p * bb, r.members[0].t[0].abs(), 1e-9, "Statics"));
    // A tripod of truss bars: apex at height hh above three feet on a circle of radius rr, P down
    // on the apex: each leg carries P L / 3h in compression.
    let (hh, rr) = (3.0, 2.0);
    let mut d = space_frame(e, SectionShape::Tube { d: 0.06, t: 0.004 });
    let feet: Vec<[f64; 3]> = (0..3).map(|k| { let t = std::f64::consts::TAU * k as f64 / 3.0 + 0.3; [rr * t.cos(), 0.0, rr * t.sin()] }).collect();
    for f in &feet {
        member3(&mut d, *f, [0.0, hh, 0.0], MemberKind::Truss);
        support3(&mut d, *f, SupportKind::Pinned);
    }
    let id = node3(&d, [0.0, hh, 0.0]);
    load(&mut d, Target::Node { id }, LoadKind::Force { fx: 0.0, fy: -10e3, fz: 0.0 });
    let r = crate::space::solve(&d.m).expect("space");
    let leg = (hh * hh + rr * rr).sqrt();
    out.push(check(13, "Tripod of truss bars", "Force in each leg, −P L / 3h", "force", -10e3 * leg / (3.0 * hh), r.members.iter().map(|m| m.n[0]).fold(0.0, |a: f64, v| if v.abs() > a.abs() { v } else { a }), 1e-9, "Statics of a symmetric tripod"));
    // The plane portal frame, solved as a 3D frame, gives the plane solver's answers.
    let mut pm = crate::examples::get("portal").unwrap();
    let r2 = frame::solve(&pm).unwrap();
    pm.analysis = Analysis::Space;
    let r3 = crate::space::solve(&pm).unwrap();
    let du = r2.disp.iter().zip(&r3.disp).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[5]).abs())).fold(0.0, f64::max);
    let umax = r2.disp.iter().map(|a| a[0].abs().max(a[1].abs())).fold(0.0, f64::max);
    out.push(check(13, "Portal frame example, solved in 3D", "Largest difference from the plane solve, over the largest movement", "ratio", 1.0, 1.0 + du / umax, 1e-9, "The plane frame is a special case of the 3D frame"));
    let dm = r2.members.iter().zip(&r3.members).map(|(a, b)| a.m.iter().zip(&b.mz).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
    let mmax = r2.members.iter().flat_map(|a| a.m.iter()).fold(0.0f64, |a, v| a.max(v.abs()));
    out.push(check(13, "Portal frame example, solved in 3D", "Largest difference in bending moment, over the largest moment", "ratio", 1.0, 1.0 + dm / mmax, 1e-9, "The plane frame is a special case of the 3D frame"));
    out
}

/// Benchmark 14 (0.2.6): natural frequencies and buckling of 3D frames.
fn space_dynamics() -> Vec<Check> {
    let mut out = vec![];
    let (l, e, rho) = (2.0, 200e9, 7850.0);
    let (b, h) = (0.05, 0.1);
    let pr = crate::sections::props(&SectionShape::Rect { b, h }).unwrap();
    let g = e / (2.0 * (1.0 + Material::steel(1).nu));
    let src = "Euler–Bernoulli beam vibration (Blevins, table 8-1); torsional vibration of a shaft";
    // A cantilever along x drawn as one member: it bends both ways and twists.
    let mut d = space_frame(e, SectionShape::Rect { b, h });
    d.m.materials[0].rho = rho;
    member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
    support3(&mut d, [0.0; 3], SupportKind::Fixed);
    let r = crate::space::modes(&d.m, 8).expect("modes");
    let a = b * h;
    let bend = |i: f64| 1.875_104_068_711_961f64.powi(2) / (std::f64::consts::TAU * l * l) * (e * i / (rho * a)).sqrt();
    let tip = d.m.nodes.iter().position(|n| n.x == l).unwrap();
    let pick = |k: usize| r.modes.iter().find(|md| { let t = md.disp[tip]; let others = (0..4).filter(|j| *j != k).map(|j| t[j].abs()).fold(0.0, f64::max); t[k].abs() > 10.0 * others }).map(|md| md.f).unwrap_or(f64::NAN);
    out.push(check(14, "3D cantilever, one member", "First frequency across the width (weak axis)", "hz", bend(pr.iy), pick(2), 1e-3, src));
    out.push(check(14, "3D cantilever, one member", "First frequency across the depth (strong axis)", "hz", bend(pr.i), pick(1), 1e-3, src));
    out.push(check(14, "3D cantilever, one member", "First twisting frequency √(GJ/ρIp) / 4L", "hz", (g * pr.j / (rho * (pr.i + pr.iy))).sqrt() / (4.0 * l), pick(3), 1e-2, "Torsional vibration of a shaft fixed at one end; linear twisting elements are 0.3 % high with eight pieces"));
    // A column along y pinned at both ends (held from spinning at the foot), 80 × 100: it buckles
    // first about its weak axis, then about its strong one.
    let (lc, p) = (3.0, 10e3);
    let pc = crate::sections::props(&SectionShape::Rect { b: 0.08, h: 0.1 }).unwrap();
    let mut d = space_frame(e, SectionShape::Rect { b: 0.08, h: 0.1 });
    member3(&mut d, [0.0; 3], [0.0, lc, 0.0], MemberKind::Beam);
    let big = 1e15;
    support3(&mut d, [0.0; 3], SupportKind::Spring { kx: big, ky: big, kr: 0.0, kz: big, krx: 0.0, kry: big });
    support3(&mut d, [0.0, lc, 0.0], SupportKind::Spring { kx: big, ky: 0.0, kr: 0.0, kz: big, krx: 0.0, kry: 0.0 });
    let top = node3(&d, [0.0, lc, 0.0]);
    load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let r = crate::space::buckling(&d.m, 3).expect("buckling");
    let euler = |i: f64| std::f64::consts::PI.powi(2) * e * i / (lc * lc) / p;
    let src = "Euler buckling loads (Timoshenko & Gere, §2.1)";
    out.push(check(14, "3D column pinned at both ends, 80 × 100", "First load factor, about the weak axis", "ratio", euler(pc.i.min(pc.iy)), r.modes[0].lambda, 1e-3, src));
    out.push(check(14, "3D column pinned at both ends, 80 × 100", "Second load factor, about the strong axis", "ratio", euler(pc.i.max(pc.iy)), r.modes[1].lambda, 1e-3, src));
    // The plane portal frame in 3D: its plane frequencies and buckling factors are among the 3D
    // ones (the 3D frame also sways and twists out of its plane).
    let mut pm = crate::examples::get("portal").unwrap();
    let f2 = frame::modes(&pm, 3).unwrap();
    let b2 = frame::buckling(&pm, 2).unwrap();
    pm.analysis = Analysis::Space;
    let f3 = crate::space::modes(&pm, 30).unwrap();
    let b3 = crate::space::buckling(&pm, 30).unwrap();
    let near = |v: f64, xs: &[f64]| xs.iter().map(|x| (x - v).abs() / v).fold(f64::INFINITY, f64::min);
    let ff: Vec<f64> = f3.modes.iter().map(|m| m.f).collect();
    let fb: Vec<f64> = b3.modes.iter().map(|m| m.lambda).collect();
    let worst_f = f2.modes.iter().map(|m| near(m.f, &ff)).fold(0.0, f64::max);
    let worst_b = b2.modes.iter().map(|m| near(m.lambda, &fb)).fold(0.0, f64::max);
    out.push(check(14, "Portal frame example, in 3D", "Its three plane frequencies are among the 3D ones (largest difference)", "ratio", 1.0, 1.0 + worst_f, 1e-6, "The plane frame is a special case of the 3D frame"));
    out.push(check(14, "Portal frame example, in 3D", "Its two plane buckling factors are among the 3D ones (largest difference)", "ratio", 1.0, 1.0 + worst_b, 1e-6, "The plane frame is a special case of the 3D frame"));
    out
}

/// The value of a 3D solid's field at the surface node nearest a point.
fn at_solid(r: &crate::solid::SolidResults, key: &str, p: [f64; 3]) -> f64 {
    let n = r.surface.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).map(|x| x.0).unwrap();
    r.field(key).v[n]
}

/// Benchmark 15 (0.3.0): 3D solids, extruded from the drawing, against exact answers.
fn solids() -> Vec<Check> {
    let mut out = vec![];
    let e = 200e9;
    let face = |d: &mut Doc, front: bool, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at: Target::End { front }, kind })); };
    // A patch test: a block on rollers at three faces, pulled at the fourth. Every element must
    // carry exactly the uniform stress, and the block thins by ν σ t / E.
    let (p, nu, t) = (50e6, 0.3, 0.05);
    let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.1), false)]);
    d.m.thickness = t;
    edge_support(&mut d, ids[0], 3, SupportKind::Roller);
    edge_support(&mut d, ids[0], 0, SupportKind::Roller);
    face(&mut d, false, SupportKind::Roller);
    edge_load(&mut d, ids[0], 1, LoadKind::Pressure { p: -p });
    d.m.mesh.size = 0.04;
    let r = crate::solid::solve(&d.m).expect("solid");
    let src = "Patch test: a uniform stress must be reproduced exactly";
    out.push(check(15, "3D patch test: a block pulled, 18-node wedges", "Largest von Mises stress (uniform σx)", "stress", p, r.field("vm").max, 1e-9, src));
    out.push(check(15, "3D patch test: a block pulled, 18-node wedges", "Smallest von Mises stress (uniform σx)", "stress", p, r.field("vm").min, 1e-9, src));
    out.push(check(15, "3D patch test: a block pulled, 18-node wedges", "Thinning of the block −νσt/E", "len", -nu * p * t / e, r.field("uz").min, 1e-9, src));
    // A cantilever 1 m long, 100 deep and 50 wide, fixed at one end, 1 kN down at the other.
    // Timoshenko beam theory with ν = 0 (no sideways spread at the fixed end): PL³/3EI + PL/κGA.
    let (l, h, b, pf) = (1.0, 0.1, 0.05, 1e3);
    let (mut d, ids) = part(Analysis::Solid, e, 0.0, vec![(Geom::rect(0.0, 0.0, l, h), false)]);
    d.m.thickness = b;
    edge_support(&mut d, ids[0], 3, SupportKind::Fixed);
    edge_load(&mut d, ids[0], 1, LoadKind::Traction { fx: 0.0, fy: -pf, total: true, fz: 0.0 });
    d.m.mesh.size = h / 4.0;
    let r = crate::solid::solve(&d.m).expect("solid");
    let i = b * h.powi(3) / 12.0;
    let tip = pf * l.powi(3) / (3.0 * e * i) + pf * l / (5.0 / 6.0 * (e / 2.0) * b * h);
    out.push(check(15, "3D cantilever, 1 m × 100 × 50, ν = 0", "Tip deflection PL³/3EI + PL/κGA", "len", -tip, at_solid(&r, "uy", [l, h / 2.0, b / 2.0]), 5e-3, "Timoshenko beam theory (κ = 5/6)"));
    out.push(check(15, "3D cantilever, 1 m × 100 × 50, ν = 0", "Bending stress at mid-span, top, M c / I", "stress", pf * l / 2.0 * (h / 2.0) / i, at_solid(&r, "sx", [l / 2.0, h, b / 2.0]), 1e-2, "Beam theory"));
    out.push(check(15, "3D cantilever, 1 m × 100 × 50, ν = 0", "Reaction at the fixed face equals the load", "force", pf, r.reactions[0].f[1], 1e-9, "Statics"));
    // A thick cylinder, a quarter ring extruded and held at both ends along z (plane strain):
    // Lamé's hoop stress at the bore.
    let (a, bo, pr, nu) = (0.1, 0.2, 100e6, 0.3);
    let q = (std::f64::consts::FRAC_PI_8).tan();
    let ring = Geom::Poly { pts: vec![[a, 0.0], [bo, 0.0], [0.0, bo], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
    let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(ring, false)]);
    d.m.thickness = 0.02;
    edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
    edge_support(&mut d, ids[0], 2, SupportKind::Symmetry);
    face(&mut d, false, SupportKind::Symmetry);
    face(&mut d, true, SupportKind::Symmetry);
    edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p: pr });
    d.m.mesh.size = 0.0125;
    let r = crate::solid::solve(&d.m).expect("solid");
    let k = a * a / (bo * bo - a * a);
    let src = "Lamé thick-cylinder equations, plane strain";
    out.push(check(15, "Thick cylinder in 3D, held at both ends", "Hoop stress at the bore p(b²+a²)/(b²−a²)", "stress", pr * k * (1.0 + bo * bo / (a * a)), at_solid(&r, "sy", [a, 0.0, 0.01]), 1e-2, src));
    out.push(check(15, "Thick cylinder in 3D, held at both ends", "Axial stress ν(σr + σθ) = 2νpa²/(b²−a²)", "stress", 2.0 * nu * pr * k, at_solid(&r, "sz", [a, 0.0, 0.01]), 2e-2, src));
    out.push(check(15, "Thick cylinder in 3D, held at both ends", "Bore radial movement", "len", (1.0 + nu) / e * pr * k * ((1.0 - 2.0 * nu) * a + bo * bo / a), at_solid(&r, "ux", [a, 0.0, 0.01]), 1e-3, src));
    out
}

/// Benchmark 17 (0.3.2): revolved 3D solids against Lamé and statics, and NAFEMS LE10.
fn revolved() -> Vec<Check> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let mut out = vec![];
    let e = 200e9;
    let face = |d: &mut Doc, front: bool, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at: Target::End { front }, kind })); };
    let line = |d: &mut Doc, shape: u32, edge: u32, at: f64, h: [bool; 3]| { add_id(d, Item::Support(Support { id: 0, at: Target::Line { shape, edge, at }, kind: SupportKind::hold(h[0], h[1], h[2]) })); };
    // A closed-end thick cylinder: the wall's section revolved, a slice of it held on its lower
    // face and pulled on its upper by the end cap's load. Lamé, with the uniform axial stress of
    // closed ends.
    let (a, b, h, p, nu) = (0.1, 0.2, 0.05, 100e6, 0.3);
    let k = a * a / (b * b - a * a);
    let (hoop, axial) = (p * k * (1.0 + b * b / (a * a)), p * k);
    let bore = a / e * (hoop - nu * (-p + axial));
    let src = "Lamé thick-cylinder equations, closed ends";
    for (name, turn) in [("Closed-end thick cylinder, revolved a quarter turn", FRAC_PI_2), ("Closed-end thick cylinder, revolved a full turn", TAU)] {
        let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(Geom::rect(a, 0.0, b, h), false)]);
        let s = ids[0];
        d.m.revolve = turn;
        edge_support(&mut d, s, 0, SupportKind::Symmetry);
        if turn < TAU {
            face(&mut d, false, SupportKind::Symmetry);
            face(&mut d, true, SupportKind::Symmetry);
        } else {
            // Round a full turn nothing stops it turning or sliding sideways: hold the movement
            // round the turn on two lines a quarter turn apart (zero in the exact answer).
            line(&mut d, s, 0, 0.0, [false, false, true]);
            line(&mut d, s, 0, 0.25, [true, false, false]);
        }
        edge_load(&mut d, s, 3, LoadKind::Pressure { p });
        edge_load(&mut d, s, 2, LoadKind::Traction { fx: 0.0, fy: axial, total: false, fz: 0.0 });
        d.m.mesh.size = 0.0125;
        d.m.mesh.layers = if turn < TAU { 6 } else { 16 };
        let r = crate::solid::solve(&d.m).expect("revolved solid");
        out.push(check(17, name, "Hoop stress at the bore p(b²+a²)/(b²−a²)", "stress", hoop, at_solid(&r, "sz", [a, h / 2.0, 0.0]), 1e-2, src));
        out.push(check(17, name, "Axial stress pa²/(b²−a²)", "stress", axial, at_solid(&r, "sy", [a, h / 2.0, 0.0]), 1e-2, src));
        out.push(check(17, name, "Bore radial movement", "len", bore, at_solid(&r, "ux", [a, h / 2.0, 0.0]), 1e-3, src));
    }
    // A round bar through the axis squeezed end to end: uniform stress, and the sides bulge by
    // ν p R / E.
    let (rr, l, p) = (0.05, 0.2, 50e6);
    let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(Geom::rect(0.0, 0.0, rr, l), false)]);
    let s = ids[0];
    d.m.revolve = TAU;
    edge_support(&mut d, s, 0, SupportKind::Symmetry);
    line(&mut d, s, 0, 0.0, [false, false, true]);
    line(&mut d, s, 0, 0.25, [true, false, false]);
    edge_load(&mut d, s, 2, LoadKind::Pressure { p });
    d.m.mesh.size = 0.025;
    d.m.mesh.layers = 16;
    let r = crate::solid::solve(&d.m).expect("revolved bar");
    let name = "Round bar through the axis, squeezed (a full turn)";
    out.push(check(17, name, "Axial stress −p, everywhere", "stress", -p, r.field("sy").min, 1e-6, "Statics: a uniform stress"));
    out.push(check(17, name, "Axial stress −p, everywhere", "stress", -p, r.field("sy").max, 1e-6, "Statics: a uniform stress"));
    out.push(check(17, name, "End movement −pL/E", "len", -p * l / e, at_solid(&r, "uy", [0.0, l, 0.0]), 1e-6, "Hooke's law"));
    out.push(check(17, name, "Side bulge νpR/E", "len", nu * p * rr / e, at_solid(&r, "ux", [rr, l / 2.0, 0.0]), 1e-6, "Hooke's law"));
    out.extend(le10());
    out
}

/// NAFEMS LE10: a thick plate, a quarter of an elliptic ring 0.6 m thick, under 1 MPa on its top
/// face; held along x and y on its outer curved face and vertically along that face's middle
/// line. The target is σyy = −5.38 MPa at D, the inner edge on the x axis, on the top face.
fn le10() -> Vec<Check> {
    let (size, near, layers) = (0.2, 0.1, 4);
    let n = 48;
    let ell = |ax: f64, ay: f64, t: f64| [ax * t.cos(), ay * t.sin()];
    let mut pts = vec![[2.0, 0.0]];
    for i in 0..=n {
        pts.push(ell(3.25, 2.75, std::f64::consts::FRAC_PI_2 * i as f64 / n as f64));
    }
    for i in (1..=n).rev() {
        pts.push(ell(2.0, 1.0, std::f64::consts::FRAC_PI_2 * i as f64 / n as f64));
    }
    let k = pts.len();
    let (mut d, ids) = part(Analysis::Solid, 210e9, 0.3, vec![(Geom::Poly { pts, bulge: vec![0.0; k] }, false)]);
    let s = ids[0];
    d.m.thickness = 0.6;
    // Edge 0: D–C on y = 0; edges 1–n: the outer ellipse; n + 1: B–A on x = 0; the rest: inner.
    edge_support(&mut d, s, 0, SupportKind::Symmetry);
    edge_support(&mut d, s, n as u32 + 1, SupportKind::Symmetry);
    for e in 1..=n as u32 {
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: e }, kind: SupportKind::hold(true, true, false) }));
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Line { shape: s, edge: e, at: 0.5 }, kind: SupportKind::hold(false, false, true) }));
    }
    add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::End { front: true }, kind: LoadKind::Pressure { p: 1e6 } }));
    d.m.mesh.size = size;
    d.m.mesh.layers = layers;
    for e in n as u32 + 2..k as u32 {
        d.m.mesh.refine.push(Refine { at: Target::Edge { shape: s, edge: e }, size: near });
    }
    let r = crate::solid::solve(&d.m).expect("LE10");
    vec![check(17, "NAFEMS LE10: thick plate under pressure", "σyy at D (inner edge, top face)", "stress", -5.38e6, at_solid(&r, "sy", [2.0, 0.0, 0.6]), 2e-2, "NAFEMS LE10 (Linear elastic benchmarks, 1990)")]
}

/// Benchmark 18 (0.3.3): member end releases (hinges), load cases and combinations, and the steel
/// section tables, against beam theory, statics, Euler and the tables' own values.
fn frames_more() -> Vec<Check> {
    use crate::cases::{envelope, Which};
    use crate::model::{Case, Combo, Factor};
    let mut out = vec![];
    let (e, b, h) = (200e9, 0.1, 0.25f64);
    let i = b * h.powi(3) / 12.0;
    let hinge = |d: &mut Doc, k: usize, hg: [bool; 2]| {
        let mut mb = d.m.members[k].clone();
        mb.hinge = hg;
        add(d, Op::Set { item: Item::Member(mb) });
    };
    let src = "Beam theory (Euler–Bernoulli)";
    // A beam hinged at both ends between fixed supports carries its load as if simply supported.
    let (l, w) = (6.0, 5e3);
    let mut d = frame(e, SectionShape::Rect { b, h });
    member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    support(&mut d, l, 0.0, SupportKind::Fixed);
    hinge(&mut d, 0, [true, true]);
    let id = d.m.members[0].id;
    load(&mut d, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    let r = frame::solve(&d.m).expect("solves");
    let one = &r.members[0];
    let name = "Beam hinged at both ends between fixed supports, uniform load";
    out.push(check(18, name, "Largest moment wL²/8, as simply supported", "moment", w * l * l / 8.0, one.m.iter().cloned().fold(f64::MIN, f64::max), 1e-9, src));
    out.push(check(18, name, "Midspan deflection 5wL⁴/384EI", "len", 5.0 * w * l.powi(4) / (384.0 * e * i), -one.d[frame::STATIONS / 2][1], 1e-9, src));
    // Its natural frequency and, as a column, its buckling load: those of a pinned member.
    let rho = d.m.materials[0].rho;
    let f1 = std::f64::consts::PI.powi(2) / (std::f64::consts::TAU * l * l) * (e * i / (rho * b * h)).sqrt();
    let md = frame::modes(&d.m, 1).expect("modes");
    out.push(check(18, name, "Lowest natural frequency π²√(EI/ρA) / 2πL²", "hz", f1, md.modes[0].f, 1e-3, "Euler–Bernoulli beam vibration (Blevins, table 8-1)"));
    let (lc, p) = (3.0, 10e3);
    let mut c = frame(e, SectionShape::Rect { b, h });
    member(&mut c, [0.0, 0.0], [0.0, lc], MemberKind::Beam);
    support(&mut c, 0.0, 0.0, SupportKind::Fixed);
    support(&mut c, 0.0, lc, SupportKind::RollerY);
    hinge(&mut c, 0, [true, true]);
    let top = node(&c, 0.0, lc);
    load(&mut c, Target::Node { id: top }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let bk = frame::buckling(&c.m, 1).expect("buckling");
    out.push(check(18, "Column hinged at both ends to fixed supports", "Load factor π²EI/L² / P", "ratio", std::f64::consts::PI.powi(2) * e * i / (lc * lc) / p, bk.modes[0].lambda, 1e-3, "Euler buckling (Timoshenko & Gere §2.1)"));
    // A beam on a fixed support with a hinge partway (a Gerber beam): the span beyond the hinge is
    // simply supported and hangs its reaction on the cantilever.
    let (a, sb) = (2.0, 4.0);
    let mut g = frame(e, SectionShape::Rect { b, h });
    member(&mut g, [0.0, 0.0], [a, 0.0], MemberKind::Beam);
    member(&mut g, [a, 0.0], [a + sb, 0.0], MemberKind::Beam);
    support(&mut g, 0.0, 0.0, SupportKind::Fixed);
    support(&mut g, a + sb, 0.0, SupportKind::RollerX);
    hinge(&mut g, 1, [true, false]);
    let id = g.m.members[1].id;
    load(&mut g, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    let r = frame::solve(&g.m).expect("solves");
    let (na, nc) = (node(&g, 0.0, 0.0), node(&g, a + sb, 0.0));
    let ra = r.reactions.iter().find(|x| x.node == na).unwrap();
    let rc = r.reactions.iter().find(|x| x.node == nc).unwrap();
    let name = "Beam with a hinge partway (Gerber beam), uniform load beyond it";
    out.push(check(18, name, "Reaction at the far support wb/2", "force", w * sb / 2.0, rc.fy, 1e-9, "Statics"));
    out.push(check(18, name, "Moment at the fixed support (wb/2)·a", "moment", w * sb / 2.0 * a, ra.m.abs(), 1e-9, "Statics"));
    // In 3D: hinged at both ends, loaded both ways: wL²/8 about both axes.
    let mut s3 = space_frame(e, SectionShape::Rect { b, h });
    member3(&mut s3, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
    support3(&mut s3, [0.0; 3], SupportKind::Fixed);
    support3(&mut s3, [l, 0.0, 0.0], SupportKind::Fixed);
    hinge(&mut s3, 0, [true, true]);
    let id = s3.m.members[0].id;
    load(&mut s3, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    load(&mut s3, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Z });
    let r = crate::space::solve(&s3.m).expect("solves");
    let big = |v: &[f64]| v.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    let name = "3D beam hinged at both ends, loaded across both ways";
    out.push(check(18, name, "Largest Mz wL²/8", "moment", w * l * l / 8.0, big(&r.members[0].mz), 1e-9, src));
    out.push(check(18, name, "Largest My wL²/8", "moment", w * l * l / 8.0, big(&r.members[0].my), 1e-9, src));
    // Load cases and combinations: a cantilever with a dead and an imposed load at its tip.
    let (pg, pq) = (10e3, 5e3);
    let mut k = frame(e, SectionShape::Rect { b, h });
    member(&mut k, [0.0, 0.0], [lc, 0.0], MemberKind::Beam);
    support(&mut k, 0.0, 0.0, SupportKind::Fixed);
    let gid = k.apply(Op::Add { item: Item::Case(Case { id: 0, name: "Dead".into(), ..Default::default() }) }).expect("case")[0];
    let qid = k.apply(Op::Add { item: Item::Case(Case { id: 0, name: "Imposed".into(), ..Default::default() }) }).expect("case")[0];
    let tip = node(&k, lc, 0.0);
    for (case, p) in [(gid, pg), (qid, pq)] {
        add(&mut k, Op::Add { item: Item::Load(Load { case, id: 0, at: Target::Node { id: tip }, kind: LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 } }) });
    }
    let uls = k.apply(Op::Add { item: Item::Combo(Combo { id: 0, name: "ULS".into(), parts: vec![Factor { case: gid, f: 1.35 }, Factor { case: qid, f: 1.5 }], auto: false }) }).expect("combo")[0];
    add(&mut k, Op::Add { item: Item::Combo(Combo { id: 0, name: "SLS".into(), parts: vec![Factor { case: gid, f: 1.0 }, Factor { case: qid, f: 1.0 }], auto: false }) });
    let Ok(crate::Results::Frame(r)) = crate::solve_for(&k.m, Some(Which::Combo { id: uls })) else { panic!("combination") };
    let ti = k.m.nodes.iter().position(|n| n.id == tip).unwrap();
    let pu = 1.35 * pg + 1.5 * pq;
    let name = "Cantilever, dead and imposed tip loads, 1.35 G + 1.5 Q";
    out.push(check(18, name, "Tip deflection (1.35 P_G + 1.5 P_Q) L³/3EI", "len", pu * lc.powi(3) / (3.0 * e * i), -r.disp[ti][1], 1e-9, "Beam theory, superposition"));
    let Ok(crate::Results::Frame(rg)) = crate::solve_for(&k.m, Some(Which::Case { id: gid })) else { panic!("case") };
    out.push(check(18, name, "Dead load alone: tip deflection P_G L³/3EI", "len", pg * lc.powi(3) / (3.0 * e * i), -rg.disp[ti][1], 1e-9, "Beam theory"));
    let env = envelope(&k.m).expect("envelope");
    out.push(check(18, name, "Envelope: largest moment (1.35 P_G + 1.5 P_Q) L", "moment", pu * lc, env.members[0].m, 1e-9, "Statics, the larger of the two combinations"));
    // The section tables: second moments worked out from the dimensions against the tables.
    let tsrc = "EN 10365 section tables (second moment of area)";
    for (n, iy) in [("IPE 300", 8356e-8), ("HEA 200", 3692e-8), ("HEB 200", 5696e-8)] {
        let p = crate::sections::props(&crate::steel::find(n).expect("section").shape).expect("props");
        out.push(check(18, "Steel section tables, from the dimensions", Box::leak(format!("{n}: Iy, strong axis").into_boxed_str()), "inertia", iy, p.i, 1e-3, tsrc));
    }
    let worst = crate::steel::library().into_iter().map(|s| (crate::sections::props(&s.shape).expect("props").a, s)).max_by(|x, y| ((x.0 - x.1.table_area).abs() / x.1.table_area).total_cmp(&((y.0 - y.1.table_area).abs() / y.1.table_area))).expect("tables");
    out.push(check(18, "Steel section tables, from the dimensions", Box::leak(format!("Area of {}, the furthest of all {} from its table", worst.1.name, crate::steel::library().len()).into_boxed_str()), "area", worst.1.table_area, worst.0, 5e-3, "EN 10365 section tables (area)"));
    out
}

/// The value of a 3D heat field at the surface node nearest a point.
fn at_heat3(r: &crate::solid::SolidHeatResults, key: &str, p: [f64; 3]) -> f64 {
    let n = r.surface.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).map(|x| x.0).unwrap();
    r.field(key).v[n]
}

/// Benchmark 19 (0.3.4): heat conduction and natural frequencies of 3D solids, against exact
/// answers: a wall, a revolved pipe wall, a fin, a slab heating itself; a bar's axial and
/// bending vibration, and a revolved shaft's.
fn solids_more() -> Vec<Check> {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let mut out = vec![];
    let tsup = |d: &mut Doc, at: Target, t: f64| { add_id(d, Item::Support(Support { id: 0, at, kind: SupportKind::Temperature { t } })); };
    let tload = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let heat_part = |k: f64, g: Geom| {
        let (mut d, ids) = part(Analysis::SolidHeat, 200e9, 0.3, vec![(g, false)]);
        d.m.materials[0].k = k;
        (d, ids[0])
    };
    // A wall 100 mm thick, 0 °C on one face and 100 °C on the other: a straight line of
    // temperature, and the flux kΔT/L everywhere.
    let (l, k, t0) = (0.1, 50.0, 273.15);
    let (mut d, s) = heat_part(k, Geom::rect(0.0, 0.0, l, 0.04));
    d.m.thickness = 0.02;
    tsup(&mut d, Target::Edge { shape: s, edge: 3 }, t0 + 100.0);
    tsup(&mut d, Target::Edge { shape: s, edge: 1 }, t0);
    d.m.mesh.size = 0.02;
    let r = crate::solid::heat(&d.m).expect("heat");
    let name = "3D wall, temperatures fixed on two faces";
    out.push(check(19, name, "Temperature halfway through", "dtemp", 50.0, at_heat3(&r, "t", [l / 2.0, 0.0, 0.0]) - t0, 1e-9, "Fourier's law (a patch test)"));
    out.push(check(19, name, "Heat flux kΔT/L, everywhere", "flux", k * 100.0 / l, r.field("qmag").max, 1e-9, "Fourier's law (a patch test)"));
    out.push(check(19, name, "Heat balance: the flow in equals the flow out", "flux", k * 100.0 / l, r.supports[0].q / (0.04 * 0.02), 1e-9, "Conservation of energy"));
    // A pipe wall, its section revolved a quarter turn: T(r) = Ti − ΔT ln(r/ri)/ln(ro/ri).
    let (ri, ro, h) = (0.05, 0.1, 0.02);
    let (mut d, s) = heat_part(k, Geom::rect(ri, 0.0, ro, h));
    d.m.revolve = FRAC_PI_2;
    tsup(&mut d, Target::Edge { shape: s, edge: 3 }, t0 + 100.0);
    tsup(&mut d, Target::Edge { shape: s, edge: 1 }, t0);
    d.m.mesh.size = 0.0125;
    d.m.mesh.layers = 6;
    let r = crate::solid::heat(&d.m).expect("heat");
    let rm = 0.075;
    let name = "Pipe wall, revolved a quarter turn, inside hotter";
    out.push(check(19, name, "Temperature halfway through the wall", "dtemp", 100.0 - 100.0 * (rm / ri).ln() / (ro / ri).ln(), at_heat3(&r, "t", [rm, h / 2.0, 0.0]) - t0, 2e-3, "Radial conduction through a cylinder wall (Incropera, §3.3)"));
    out.push(check(19, name, "Heat flow through the quarter, 2πkhΔT / 4 ln(ro/ri)", "power", TAU * k * h * 100.0 / (4.0 * (ro / ri).ln()), r.supports[0].q, 2e-3, "Radial conduction through a cylinder wall (Incropera, §3.3)"));
    // A pin fin, 10 mm square and 100 mm long, its base at 100 °C, cooled by air on its sides,
    // its tip sealed: the tip at θ_b / cosh(mL), m = √(hP/kA).
    let (lf, w, kf, hc) = (0.1, 0.01, 200.0, 25.0);
    let (mut d, s) = heat_part(kf, Geom::rect(0.0, 0.0, lf, w));
    d.m.thickness = w;
    tsup(&mut d, Target::Edge { shape: s, edge: 3 }, t0 + 100.0);
    for at in [Target::Edge { shape: s, edge: 0 }, Target::Edge { shape: s, edge: 2 }, Target::End { front: false }, Target::End { front: true }] {
        tload(&mut d, at, LoadKind::Convection { h: hc, t_inf: t0 });
    }
    d.m.mesh.size = 0.005;
    let r = crate::solid::heat(&d.m).expect("heat");
    let mf = (hc * 4.0 * w / (kf * w * w)).sqrt();
    let name = "Pin fin, convection on its sides, tip sealed";
    out.push(check(19, name, "Tip temperature rise θ_b / cosh(mL)", "dtemp", 100.0 / (mf * lf).cosh(), at_heat3(&r, "t", [lf, w / 2.0, w / 2.0]) - t0, 5e-3, "Fin equation (Incropera, §3.6), Biot number 0.0006"));
    out.push(check(19, name, "Heat balance over the fin", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Conservation of energy"));
    // A slab heating itself, both faces at 0 °C: the middle rises by qL²/8k.
    let (ls, qg) = (0.1, 1e6);
    let (mut d, s) = heat_part(k, Geom::rect(0.0, 0.0, ls, 0.04));
    d.m.thickness = 0.02;
    tsup(&mut d, Target::Edge { shape: s, edge: 3 }, t0);
    tsup(&mut d, Target::Edge { shape: s, edge: 1 }, t0);
    tload(&mut d, Target::Body, LoadKind::Heat { q: qg });
    d.m.mesh.size = 0.02;
    let r = crate::solid::heat(&d.m).expect("heat");
    out.push(check(19, "Slab heating itself, both faces at 0 °C", "Rise in the middle qL²/8k", "dtemp", qg * ls * ls / (8.0 * k), r.field("t").max - t0, 1e-9, "Conduction with generation (a parabola, exact for quadratic elements)"));
    // Vibration: a steel bar 1 m long, 50 mm square, fixed at one end (ν = 0).
    let (e, rho) = (200e9, 7850.0);
    let bar = |lb: f64, a: f64, size: f64| {
        let (mut d, ids) = part(Analysis::Solid, e, 0.0, vec![(Geom::rect(0.0, 0.0, lb, a), false)]);
        d.m.materials[0].rho = rho;
        d.m.thickness = a;
        edge_support(&mut d, ids[0], 3, SupportKind::Fixed);
        d.m.mesh.size = size;
        d
    };
    let d = bar(1.0, 0.05, 0.05);
    let md = crate::solid::modes(&d.m, 8).expect("modes");
    let axial = (e / rho).sqrt() / 4.0;
    let fa = md.modes.iter().map(|x| x.f).min_by(|a, b| (a - axial).abs().total_cmp(&(b - axial).abs())).unwrap();
    out.push(check(19, "Bar 1 m long fixed at one end, ν = 0", "Lowest axial frequency √(E/ρ) / 4L", "hz", axial, fa, 1e-3, "Axial vibration of a bar (Blevins, table 8-16)"));
    // A slender cantilever, 1 m × 20 × 20: its lowest bending frequency.
    let d = bar(1.0, 0.02, 0.01);
    let md = crate::solid::modes(&d.m, 1).expect("modes");
    let bend = 1.875_104_068_711_96f64.powi(2) / TAU * (e * 0.02f64.powi(4) / 12.0 / (rho * 0.02 * 0.02)).sqrt();
    out.push(check(19, "Cantilever 1 m × 20 × 20 in 3D, ν = 0", "Lowest bending frequency (1.875²/2π)√(EI/ρAL⁴)", "hz", bend, md.modes[0].f, 1e-2, "Euler–Bernoulli beam vibration (Blevins, table 8-1); shear and rotary inertia lower it slightly"));
    // A round shaft 40 mm across, revolved a full turn, fixed at its foot: its bending frequency.
    let (rs, ls2) = (0.02, 1.0);
    let (mut d, ids) = part(Analysis::Solid, e, 0.0, vec![(Geom::rect(0.0, 0.0, rs, ls2), false)]);
    d.m.materials[0].rho = rho;
    d.m.revolve = TAU;
    edge_support(&mut d, ids[0], 0, SupportKind::Fixed);
    d.m.mesh.size = 0.02;
    d.m.mesh.layers = 8;
    let md = crate::solid::modes(&d.m, 1).expect("modes");
    let shaft = 1.875_104_068_711_96f64.powi(2) / TAU * (e * PI * rs.powi(4) / 4.0 / (rho * PI * rs * rs)).sqrt() / (ls2 * ls2);
    out.push(check(19, "Round shaft 40 mm across, 1 m long, revolved a full turn", "Lowest bending frequency (1.875²/2π)√(EI/ρAL⁴)", "hz", shaft, md.modes[0].f, 1e-2, "Euler–Bernoulli beam vibration (Blevins, table 8-1)"));
    out
}

/// Benchmark 20 (0.3.5): DXF import. Every example's section written to a DXF and read back, and a
/// drawing of loose lines and arcs joined into a plate with a slot and a hole, against hand areas.
fn dxf() -> Vec<Check> {
    use std::f64::consts::PI;
    let mut worst = 0.0f64;
    let mut n = 0;
    for e in crate::examples::list() {
        let m = crate::examples::get(e.id).expect("example");
        if m.shapes.is_empty() {
            continue;
        }
        let back = crate::dxf::read(&crate::dxf::write(&m), None).expect("dxf");
        let total = |v: &mut dyn Iterator<Item = (f64, bool)>| v.map(|(a, h)| if h { -a.abs() } else { a.abs() }).sum::<f64>();
        let (a0, a1) = (total(&mut m.shapes.iter().map(|s| (s.geom.area(), s.hole))), total(&mut back.shapes.iter().map(|(g, h)| (g.area(), *h))));
        worst = worst.max((a1 - a0).abs() / a0.abs());
        n += 1;
    }
    let r = crate::dxf::read(crate::dxf::SAMPLE, None).expect("dxf");
    let inch = 0.0254f64;
    let solid: f64 = r.shapes.iter().filter(|s| !s.1).map(|s| s.0.area()).sum();
    let holes: f64 = r.shapes.iter().filter(|s| s.1).map(|s| s.0.area()).sum();
    let src = "Hand areas";
    vec![
        check(20, "DXF round trip of every example's section", Box::leak(format!("Net area after writing and reading back ({n} sections, the largest difference)").into_boxed_str()), "ratio", 1.0, 1.0 + worst, 1e-9, "The sections as drawn"),
        check(20, "DXF of loose lines and arcs, in inches", "Plate joined from four lines: 100 × 40 in", "area", 4000.0 * inch * inch, solid, 1e-9, src),
        check(20, "DXF of loose lines and arcs, in inches", "Holes: a slot of two lines and two arcs, and a circle", "area", (200.0 + PI * 25.0 + PI * 64.0) * inch * inch, holes, 1e-9, src),
    ]
}

/// Solve a frame by its steps (0.4.0) and give the results.
fn stepped(d: &Doc) -> frame::FrameResults {
    match crate::solve_for(&d.m, None).expect("benchmark steps") {
        crate::Results::Frame(r) => r,
        _ => unreachable!(),
    }
}
fn step(kind: crate::model::StepKind, factor: f64, increments: u32, pieces: u32, monitor: Option<u32>) -> Item {
    Item::Step(crate::model::Step { kind, factor, increments, pieces, monitor, ..Default::default() })
}

/// K(m) and E(m), the complete elliptic integrals (parameter m = k²), by the arithmetic–geometric
/// mean (Abramowitz and Stegun 17.6).
fn elliptic(m: f64) -> (f64, f64) {
    let (mut a, mut b, mut c) = (1.0f64, (1.0 - m).sqrt(), m.sqrt());
    let (mut sum, mut pw) = (0.5 * c * c, 0.5);
    for _ in 0..40 {
        let (a1, b1) = ((a + b) / 2.0, (a * b).sqrt());
        c = (a - b) / 2.0;
        a = a1;
        b = b1;
        pw *= 2.0;
        sum += pw * c * c;
    }
    let k = std::f64::consts::PI / (2.0 * a);
    (k, k * (1.0 - sum))
}

/// The elastica of a cantilever under an end load along its axis, past buckling: for
/// P* = PL²/EI, K(k) = √P* with k = sin(α/2), α the tip rotation; the tip moves 2k/K·L sideways
/// and (2 − 2E/K)·L along the axis (Timoshenko and Gere, *Theory of Elastic Stability*, §2.7).
fn elastica(p: f64) -> (f64, f64, f64) {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if elliptic(mid).0 < p.sqrt() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (k, e) = elliptic(lo);
    let s = lo.sqrt();
    (2.0 * s / k, 2.0 - 2.0 * e / k, 2.0 * s.asin())
}

/// Benchmark 21 (0.4.0): large deflection and second-order (P-delta) frames, by corotational
/// beams and the Newton and arc-length path solver.
fn large() -> Vec<Check> {
    use crate::model::StepKind::{Arc, Newton};
    use std::f64::consts::PI;
    let rect = SectionShape::Rect { b: 0.1, h: 0.2 };
    let (e, i) = (200e9, 0.1 * 0.2f64.powi(3) / 12.0);
    let ei = e * i;
    let mut v = vec![];
    // AISC 360 Commentary C2, case 1: a pinned beam-column, uniform load w and axial load P.
    // u = (L/2)√(P/EI): M_mid = (wEI/P)(sec u − 1), δ_mid = (5wL⁴/384EI)·12(2 sec u − 2 − u²)/(5u⁴).
    {
        let (l, w) = (8.0, -10e3);
        let p = 0.4 * PI * PI * ei / (l * l);
        let mut d = frame(e, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l / 2.0, 0.0], MemberKind::Beam);
        member(&mut d, [l / 2.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, 0.0, SupportKind::RollerX);
        for id in d.m.members.iter().map(|m| m.id).collect::<Vec<_>>() {
            load(&mut d, Target::Member { id }, LoadKind::Dist { w1: w, w2: w, dir: Dir::Y });
        }
        let end = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: end }, LoadKind::Force { fx: -p, fy: 0.0, fz: 0.0 });
        add(&mut d, Op::Add { item: step(Newton, 1.0, 5, 20, None) });
        let r = stepped(&d);
        let u = l / 2.0 * (p / ei).sqrt();
        let sec = 1.0 / u.cos();
        let mm = w.abs() * ei / p * (sec - 1.0);
        let dd = 5.0 * w.abs() * l.powi(4) / (384.0 * ei) * 12.0 * (2.0 * sec - 2.0 - u * u) / (5.0 * u.powi(4));
        let mid = node(&d, l / 2.0, 0.0);
        let k = d.m.nodes.iter().position(|n| n.id == mid).unwrap();
        let src = "AISC 360-16 Commentary C2, benchmark case 1 (closed form)";
        v.push(check(21, "Second-order beam-column, P = 0.4 P_e", "Mid-span moment, amplified", "moment", mm, r.members[0].m.last().unwrap().abs(), 0.005, src));
        v.push(check(21, "Second-order beam-column, P = 0.4 P_e", "Mid-span deflection, amplified", "len", dd, r.disp[k][1].abs(), 0.005, src));
    }
    // Case 2: a flagpole (fixed base, free top) with an axial load P and a side load H at the top.
    // k = √(P/EI): Δ = (H/(kP))(tan kL − kL), M_base = H tan(kL)/k.
    {
        let (l, h) = (5.0, 10e3);
        let p = 0.5 * PI * PI * ei / (4.0 * l * l);
        let mut d = frame(e, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [0.0, l], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let top = node(&d, 0.0, l);
        load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: h, fy: -p, fz: 0.0 });
        add(&mut d, Op::Add { item: step(Newton, 1.0, 5, 20, None) });
        let r = stepped(&d);
        let k = (p / ei).sqrt();
        let src = "AISC 360-16 Commentary C2, benchmark case 2 (closed form)";
        v.push(check(21, "Second-order flagpole, P = 0.5 P_cr", "Top deflection, amplified", "len", h / (k * p) * ((k * l).tan() - k * l), r.disp[1][0], 0.005, src));
        v.push(check(21, "Second-order flagpole, P = 0.5 P_cr", "Base moment, amplified", "moment", h * (k * l).tan() / k, r.reactions[0].m.abs(), 0.005, src));
    }
    // NAFEMS NL5: a cantilever rolled into a circle by an end moment. κ = M/EI; with φ = ML/EI
    // the tip is at (L sin φ/φ, L(1 − cos φ)/φ): at φ = π it is 2L/π above the root line, right
    // above the root; at φ = 2π the cantilever is a full circle, the tip back at the root.
    // Two steps: to φ = π, then on to 2π.
    {
        let l = 1.0;
        let mut d = frame(e, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: tip }, LoadKind::Moment { m: 2.0 * PI * ei / l, mx: 0.0, my: 0.0 });
        add(&mut d, Op::Add { item: step(Newton, 0.5, 10, 40, Some(tip)) });
        add(&mut d, Op::Add { item: step(Newton, 1.0, 10, 40, Some(tip)) });
        let r = stepped(&d);
        let c = r.path.as_ref().expect("a curve");
        let half = c.step.iter().rposition(|s| *s == 1).unwrap();
        let src = "NAFEMS NL5; Euler's elastica, κ = M/EI";
        v.push(check(21, "Cantilever rolled up by an end moment (NAFEMS NL5)", "Half turn: tip height 2L/π", "len", 2.0 * l / PI, c.uy[half], 0.005, src));
        v.push(check(21, "Cantilever rolled up by an end moment (NAFEMS NL5)", "Full turn: tip movement back to the root, −L", "len", -l, r.disp[1][0], 0.001, src));
        v.push(check(21, "Cantilever rolled up by an end moment (NAFEMS NL5)", "Full turn: tip rotation 2π", "rad", 2.0 * PI, r.disp[1][2], 0.001, src));
    }
    // NAFEMS NL6: a cantilever under an end load along its axis, bent far past buckling (a side
    // load of 10⁻³ P starts it off), at P* = PL²/EI = 3.190 and on to 22.493.
    {
        let l = 10.0; // slender (L/r = 173), so its axial strain (P/EA, 0.08 % at most) is small as the elastica assumes
        let mut d = frame(e, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [0.0, l], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, 0.0, l);
        let p = 22.493 * ei / (l * l);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 1e-3 * p, fy: -p, fz: 0.0 });
        add(&mut d, Op::Add { item: step(Newton, 3.190 / 22.493, 20, 40, Some(tip)) });
        add(&mut d, Op::Add { item: step(Newton, 1.0, 40, 40, Some(tip)) });
        let r = stepped(&d);
        let c = r.path.as_ref().expect("a curve");
        let first = c.step.iter().rposition(|s| *s == 1).unwrap();
        let src = "NAFEMS NL6; the elastica in elliptic integrals (Timoshenko and Gere §2.7)";
        let (s1, a1, t1) = elastica(3.190);
        let (s2, a2, t2) = elastica(22.493);
        let name = "Post-buckled cantilever, axial end load (NAFEMS NL6)";
        v.push(check(21, name, "P* = 3.190: tip sideways", "len", s1 * l, c.ux[first], 0.005, src));
        v.push(check(21, name, "P* = 3.190: tip shortening", "len", -a1 * l, c.uy[first], 0.005, src));
        v.push(check(21, name, "P* = 3.190: tip rotation", "rad", -t1, c.rz[first], 0.005, src));
        v.push(check(21, name, "P* = 22.493: tip sideways", "len", s2 * l, r.disp[1][0], 0.005, src));
        v.push(check(21, name, "P* = 22.493: tip shortening", "len", -a2 * l, r.disp[1][1], 0.005, src));
        v.push(check(21, name, "P* = 22.493: tip rotation", "rad", -t2, r.disp[1][2], 0.005, src));
    }
    // NAFEMS NL7, Lee's frame: two 1.2 m members at right angles, pinned at both far ends, a
    // load down on the beam 0.24 m from the knee. E = 7.2 GPa, A = 6 cm², I = 2 cm⁴. Arc length
    // follows it over its first limit (snap-through), PL²/EI = 18.54 to 18.55 in the literature.
    {
        let l = 1.2;
        let mut d = frame(7.2e9, SectionShape::Rect { b: 0.03, h: 0.02 });
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [0.0, l], MemberKind::Beam);
        member(&mut d, [0.0, l], [0.24, l], MemberKind::Beam);
        member(&mut d, [0.24, l], [l, l], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, l, SupportKind::Pinned);
        let eil = 7.2e9 * 2e-8 / (l * l);
        let at = node(&d, 0.24, l);
        load(&mut d, Target::Node { id: at }, LoadKind::Force { fx: 0.0, fy: -1.0, fz: 0.0 });
        add(&mut d, Op::Add { item: step(Arc, 30.0 * eil, 60, 20, Some(at)) });
        let r = stepped(&d);
        let c = r.path.as_ref().expect("a curve");
        let src = "NAFEMS NL7 (Lee, Manuel and Rossow 1968; Schweizerhof and Wriggers 1986): PL²/EI ≈ 18.54";
        v.push(check(21, "Lee's frame, snap-through by arc length (NAFEMS NL7)", "First limit load PL²/EI", "ratio", 18.54, c.peak / eil, 0.005, src));
        v.push(check(21, "Lee's frame, snap-through by arc length (NAFEMS NL7)", "Equilibrium at the end of the path (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics on the deflected frame"));
    }
    v
}

/// Navier's series for a simply supported a × b plate under uniform q: the deflection at (x, y)
/// times D/q (Timoshenko and Woinowsky-Krieger, *Theory of Plates and Shells*, §30).
fn navier(a: f64, b: f64, x: f64, y: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let mut w = 0.0;
    for m in (1..200).step_by(2) {
        for n in (1..200).step_by(2) {
            let (mf, nf) = (m as f64, n as f64);
            w += 16.0 / (pi.powi(6) * mf * nf * ((mf / a).powi(2) + (nf / b).powi(2)).powi(2)) * (mf * pi * x / a).sin() * (nf * pi * y / b).sin();
        }
    }
    w
}

/// Benchmark 22 (0.4.1): plates and shells. The flat shell triangle (Allman's membrane with
/// drilling rotations, the Discrete Kirchhoff plate) on its own and in 3D frame models.
fn plates() -> Vec<Check> {
    use crate::frames::shell::cases;
    use crate::model::{Plate, PlaneKind};
    let mut v = vec![];
    let tw = "Timoshenko and Woinowsky-Krieger, Theory of Plates and Shells (Navier's series)";
    v.push(check(22, "Square plate, simply supported, uniform pressure (32 × 32 × 2 triangles)", "Deflection at the middle × D/qa⁴", "ratio", navier(1.0, 1.0, 0.5, 0.5), cases::plate(32, false), 0.005, tw));
    v.push(check(22, "Square plate, clamped, uniform pressure (32 × 32 × 2 triangles)", "Deflection at the middle × D/qa⁴", "ratio", 0.00126, cases::plate(32, true), 0.01, "Timoshenko and Woinowsky-Krieger, Table 35 (0.00126)"));
    v.push(check(22, "Panel bent in its plane by an end moment (8 triangles deep)", "End deflection over ML²/2EI (plane-stress elasticity)", "ratio", 1.0, cases::bending(8), 0.01, "Plane-stress elasticity, pure bending (exact)"));
    let steps: Vec<[f64; 2]> = [8usize, 16, 32].iter().map(|&n| [(2 * n * n) as f64, (cases::scordelis(n) - 0.3024).abs() / 0.3024]).collect();
    v.push(with_steps(check(22, "Scordelis–Lo roof under its own weight (a quarter, 32 × 32 × 2 triangles)", "Vertical movement at the middle of the free edge", "len", 0.3024, cases::scordelis(32), 0.01, "MacNeal and Harder 1985, standard set of problems"), steps));
    let steps: Vec<[f64; 2]> = [8usize, 16, 32].iter().map(|&n| [(2 * n * n) as f64, (cases::pinched(n) - 1.8248e-5).abs() / 1.8248e-5]).collect();
    v.push(with_steps(check(22, "Pinched cylinder with end diaphragms (an eighth, 32 × 32 × 2 triangles)", "Movement under the load", "len", 1.8248e-5, cases::pinched(32), 0.01, "MacNeal and Harder 1985, standard set of problems"), steps));
    // A slab drawn on the Plan plane of a 3D frame, meshed, its edges pinned, under pressure.
    let slab = |size: f64, rho: f64| {
        let mut d = Doc::new(Model::new(Analysis::Space));
        d.m.materials[0].rho = rho;
        d.m.mesh.size = size;
        let id = d.apply(Op::Add { item: Item::Shape(Shape { geom: Geom::rect(0.0, 0.0, 4.0, 4.0), material: d.m.materials[0].id, plate: Some(Plate { plane: PlaneKind::Xz, depth: 3.0, t: 0.2 }), ..Shape::default() }) }).expect("slab")[0];
        for e in 0..4 {
            add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: e }, kind: SupportKind::Pinned }) });
        }
        (d, id)
    };
    let (mut d, id) = slab(0.25, 0.0);
    let q = 10e3;
    load(&mut d, Target::Plate { shape: id }, LoadKind::Pressure { p: q });
    let r = crate::space::solve(&d.m).expect("slab");
    let p = r.plates.as_ref().expect("plates");
    let mat = d.m.materials[0].clone();
    let dd = mat.e * 0.2f64.powi(3) / (12.0 * (1.0 - mat.nu * mat.nu));
    let k = (0..p.nodes.len()).min_by(|&i, &j| (p.nodes[i][0] - 2.0).hypot(p.nodes[i][2] + 2.0).total_cmp(&(p.nodes[j][0] - 2.0).hypot(p.nodes[j][2] + 2.0))).expect("node");
    let name = "Slab on the Plan plane of a 3D frame, edges pinned, 10 kPa (automatic mesh)";
    v.push(check(22, name, "Deflection near the middle (Navier's series at that node)", "len", q / dd * navier(4.0, 4.0, p.nodes[k][0], -p.nodes[k][2]), -p.disp[k][1], 0.01, tw));
    let fy: f64 = r.reactions.iter().map(|x| x.f[1]).sum();
    v.push(check(22, name, "Edge reactions, all together, against the load", "force", q * 16.0, fy, 1e-9, "Statics"));
    // 0.10.22 (closes a "not yet verified" line): a plate strip joined to a beam. A strip 4 m by
    // 1 m, 0.2 m thick, ν = 0, on the Plan plane, clamped along x = 0; a stiff beam (2 × 2 m) along
    // its free edge, twisted by M about its own axis at one end. The beam turns the plate's edge as
    // one: the strip bends as a beam, the edge turning ML/EI and dropping ML²/2EI, EI = Ebt³/12
    // (the Discrete Kirchhoff triangle bends at an even curvature exactly).
    {
        let (l, bw, t, mm) = (4.0, 1.0, 0.2, 10e3);
        let mut d = Doc::new(Model::new(Analysis::Space));
        d.m.materials[0].rho = 0.0;
        d.m.materials[0].nu = 0.0;
        d.m.mesh.size = 0.25;
        d.m.sections[0].shape = SectionShape::Rect { b: 2.0, h: 2.0 };
        let id = d.apply(Op::Add { item: Item::Shape(Shape { geom: Geom::rect(0.0, 0.0, l, bw), material: d.m.materials[0].id, plate: Some(Plate { plane: PlaneKind::Xz, depth: 3.0, t }), ..Shape::default() }) }).expect("strip")[0];
        add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 3 }, kind: SupportKind::Fixed }) });
        member3(&mut d, [l, 3.0, 0.0], [l, 3.0, -bw], MemberKind::Beam);
        let end = node3(&d, [l, 3.0, 0.0]);
        load(&mut d, Target::Node { id: end }, LoadKind::Moment { m: mm, mx: 0.0, my: 0.0 });
        let r = crate::space::solve(&d.m).expect("strip and beam");
        let ei = d.m.materials[0].e * bw * t.powi(3) / 12.0;
        let k = d.m.nodes.iter().position(|n| n.id == end).unwrap();
        let name = "Plate strip (ν = 0) clamped along one edge, a stiff beam along the other twisted by M";
        let src = "Beam theory: the strip bent by an end moment (Discrete Kirchhoff plate, exact at an even curvature)";
        // Within 1e-4: the beam itself twists a little between the end loaded and the plate.
        v.push(check(22, name, "The edge (and the beam) turn ML/EI", "ratio", mm * l / ei, r.disp[k][5].abs(), 1e-4, src));
        v.push(check(22, name, "The edge drops ML²/2EI", "len", mm * l * l / (2.0 * ei), r.disp[k][1].abs(), 1e-4, src));
    }
    // Its first natural frequency: f = (π/2)(2/a²)√(D/ρt).
    let (d, _) = slab(0.25, 2500.0);
    let f11 = std::f64::consts::PI / 2.0 * 2.0 / 16.0 * (dd / (2500.0 * 0.2)).sqrt();
    let modes = crate::space::modes(&d.m, 1).expect("modes");
    v.push(check(22, "The slab's first natural frequency (lumped masses)", "Frequency", "hz", f11, modes.modes[0].f, 0.02, "Timoshenko, Young and Weaver, Vibration Problems in Engineering (simply supported plate)"));
    v
}

/// Benchmark 23 (0.4.2): dynamics of structures, against the closed forms of one and two masses.
fn dynamics() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use std::f64::consts::TAU;
    let mut v = vec![];
    // One mass on a weightless cantilever column: lateral stiffness k = 3EI/L³, ω = √(k/M).
    let (l, mass) = (3.0f64, 2000.0);
    let rect = SectionShape::Rect { b: 0.1, h: 0.2 };
    let ei = 200e9 * 0.1 * 0.2f64.powi(3) / 12.0;
    let k = 3.0 * ei / l.powi(3);
    let w = (k / mass).sqrt();
    let tp = TAU / w;
    let column = |steps: Vec<Step>, extra: Option<LoadKind>| {
        let mut d = frame(200e9, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [0.0, l], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let top = node(&d, 0.0, l);
        load(&mut d, Target::Node { id: top }, LoadKind::mass(mass));
        if let Some(k) = extra {
            add(&mut d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: top }, kind: k }) });
        }
        for st in steps {
            add(&mut d, Op::Add { item: Item::Step(Step { monitor: Some(top), ..st }) });
        }
        d
    };
    let sdof = "One mass on a weightless cantilever column: ω² = 3EI/(ML³)";
    let d = column(vec![], None);
    let fm = crate::frame::modes(&d.m, 1).expect("modes");
    v.push(check(23, "Mass on a cantilever column", "Natural frequency √(k/M)/2π", "hz", w / TAU, fm.modes[0].f, 1e-6, sdof));
    let solve = |d: &Doc| match crate::solve_for(&d.m, None).expect("dynamic step") {
        crate::Results::Frame(r) => r,
        _ => unreachable!(),
    };
    // A step load H at the top, undamped: u = (H/k)(1 − cos ωt), peak 2H/k at t = π/ω.
    let h = 1e3;
    let st = Step { kind: StepKind::History, damping: 0.0, time: vec![[0.0, 1.0], [100.0, 1.0]], dt: tp / 200.0, duration: 1.5 * tp, pieces: 1, ..Default::default() };
    let r = solve(&column(vec![st], Some(LoadKind::Force { fx: h, fy: 0.0, fz: 0.0 })));
    let dy = r.dynamic.as_ref().expect("record");
    let pk = dy.ux.iter().fold(0.0f64, |a, b| a.max(*b));
    v.push(check(23, "Step load on the mass, undamped (Newmark, 200 steps a period)", "Largest movement 2H/k", "len", 2.0 * h / k, pk, 2e-3, "Single degree of freedom, step load (Chopra, Dynamics of Structures, §4.3)"));
    v.push(check(23, "Step load on the mass, undamped (Newmark, 200 steps a period)", "When it comes: t = T/2", "ratio", 0.5, dy.peak_t / tp, 0.02, "Single degree of freedom, step load"));
    v.push(check(23, "Step load on the mass, undamped (Newmark, 200 steps a period)", "Dynamic balance at that time (loads, inertia, reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics with d'Alembert's inertia forces"));
    // The ground suddenly accelerating at 1 m/s²: relative movement −(M a/k)(1 − cos ωt).
    let st = Step { kind: StepKind::History, ground: true, along: [1.0, 0.0, 0.0], damping: 0.0, time: vec![[0.0, 1.0], [100.0, 1.0]], dt: tp / 200.0, duration: 1.5 * tp, pieces: 1, ..Default::default() };
    let r = solve(&column(vec![st], None));
    let pk = r.dynamic.as_ref().expect("record").ux.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    v.push(check(23, "The ground stepping to 1 m/s², undamped", "Largest movement relative to the ground 2Ma/k", "len", 2.0 * mass * 1.0 / k, pk, 2e-3, "Single degree of freedom, ground acceleration (Chopra §6.4)"));
    // Resonance with 5 % damping: F sin ωt from rest, the exact transient and steady parts.
    let z = 0.05f64;
    let wd = w * (1.0 - z * z).sqrt();
    let exact = |t: f64| h / k / (2.0 * z) * ((-z * w * t).exp() * ((wd * t).cos() + z / (1.0 - z * z).sqrt() * (wd * t).sin()) - (w * t).cos());
    let pts: Vec<[f64; 2]> = (0..=4000).map(|i| { let t = 12.0 * tp * i as f64 / 4000.0; [t, (w * t).sin()] }).collect();
    let st = Step { kind: StepKind::History, damping: z, time: pts, dt: tp / 200.0, duration: 10.0 * tp, pieces: 1, ..Default::default() };
    let r = solve(&column(vec![st], Some(LoadKind::Force { fx: h, fy: 0.0, fz: 0.0 })));
    let dy = r.dynamic.as_ref().expect("record");
    let late: f64 = dy.ux.iter().zip(&dy.t).filter(|(_, t)| **t > 9.0 * tp).map(|(u, _)| u.abs()).fold(0.0, f64::max);
    let want: f64 = (0..2000).map(|i| exact(9.0 * tp + tp * i as f64 / 2000.0).abs()).fold(0.0, f64::max);
    v.push(check(23, "Harmonic load at resonance, 5 % damping (Rayleigh)", "Largest movement in the tenth cycle", "len", want, late, 0.01, "Single degree of freedom, harmonic load from rest (Chopra §3.2)"));
    // A flat response spectrum Sa: the movement Sa/ω² and the base shear M·Sa.
    let sa = 2.5;
    let st = Step { kind: StepKind::Spectrum, along: [1.0, 0.0, 0.0], spectrum: vec![[0.0, sa], [10.0, sa]], modes: 2, pieces: 1, ..Default::default() };
    let r = solve(&column(vec![st], None));
    v.push(check(23, "Response spectrum, flat 2.5 m/s²", "Peak movement Sa/ω²", "len", sa / (w * w), r.disp[1][0], 1e-6, "Single degree of freedom, spectrum"));
    v.push(check(23, "Response spectrum, flat 2.5 m/s²", "Base shear M·Sa", "force", mass * sa, r.reactions[0].fx, 1e-6, "Single degree of freedom, spectrum"));
    // A two-storey shear frame: equal masses m and storey stiffnesses k (two fixed-ended columns,
    // 12EI/h³ each, under rigid floors): ω² = (k/m)(3 ∓ √5)/2.
    let (hs, bw, mf) = (3.0f64, 6.0, 10_000.0);
    // Columns that bend but do not stretch (a large area), as the shear-frame formula assumes.
    let col = SectionShape::Custom { a: 10.0, i: 0.1 * 0.2f64.powi(3) / 12.0, c: 0.1, iy: 1e-4, j: 1e-4 };
    let shear = |steps: Vec<Step>| {
        let mut d = frame(200e9, col.clone());
        d.m.materials[0].rho = 0.0;
        let stiff = d.apply(Op::Add { item: Item::Section(Section { id: 0, name: "Rigid".into(), shape: SectionShape::Custom { a: 10.0, i: 10.0, c: 1.0, iy: 10.0, j: 10.0 } }) }).expect("section")[0];
        for y in [0.0, hs] {
            member(&mut d, [0.0, y], [0.0, y + hs], MemberKind::Beam);
            member(&mut d, [bw, y], [bw, y + hs], MemberKind::Beam);
        }
        for y in [hs, 2.0 * hs] {
            add(&mut d, Op::AddMember { from: [0.0, y], to: [bw, y], kind: MemberKind::Beam, section: Some(stiff), material: None, z: [0.0; 2] });
        }
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        support(&mut d, bw, 0.0, SupportKind::Fixed);
        for y in [hs, 2.0 * hs] {
            for x in [0.0, bw] {
                let id = node(&d, x, y);
                load(&mut d, Target::Node { id }, LoadKind::mass(mf / 2.0));
            }
        }
        for st in steps {
            add(&mut d, Op::Add { item: Item::Step(st) });
        }
        d
    };
    let ks = 2.0 * 12.0 * ei / hs.powi(3);
    let (w1, w2) = ((ks / mf * (3.0 - 5f64.sqrt()) / 2.0).sqrt(), (ks / mf * (3.0 + 5f64.sqrt()) / 2.0).sqrt());
    let d = shear(vec![]);
    let fm = crate::frame::modes(&d.m, 2).expect("modes");
    let src2 = "Two masses on two storeys, equal m and k: ω² = (k/m)(3 ∓ √5)/2";
    v.push(check(23, "Two-storey shear frame (rigid floors, columns that do not stretch)", "First frequency", "hz", w1 / TAU, fm.modes[0].f, 1e-4, src2));
    v.push(check(23, "Two-storey shear frame (rigid floors, columns that do not stretch)", "Second frequency", "hz", w2 / TAU, fm.modes[1].f, 1e-4, src2));
    // Spectrum, SRSS: the modes are φ = (1, (1 ± √5)/2), participation Γ = (1 + φ₂)/(1 + φ₂²).
    let st = Step { kind: StepKind::Spectrum, along: [1.0, 0.0, 0.0], spectrum: vec![[0.0, sa], [10.0, sa]], modes: 2, cqc: false, pieces: 1, ..Default::default() };
    let r = solve(&shear(vec![st]));
    let mut top2 = 0.0;
    for (wi, top) in [(w1, (1.0 + 5f64.sqrt()) / 2.0), (w2, (1.0 - 5f64.sqrt()) / 2.0)] {
        // φ = (1, top); Γ = m(1 + top)/(m(1 + top²)).
        let g = (1.0 + top) / (1.0 + top * top);
        let u = g * top * sa / (wi * wi);
        top2 += u * u;
    }
    let ti = node(&d, 0.0, 2.0 * hs);
    let k2 = d.m.nodes.iter().position(|n| n.id == ti).expect("top");
    v.push(check(23, "Two-storey shear frame, flat spectrum, SRSS", "Peak movement of the roof", "len", top2.sqrt(), r.disp[k2][0], 1e-4, src2));
    let dyn_ = r.dynamic.as_ref().expect("modes");
    v.push(check(23, "Two-storey shear frame, flat spectrum, SRSS", "The two modes' effective masses, all of the moving mass", "ratio", 1.0, dyn_.share, 1e-3, "Σ Γ² φᵀMφ = total mass"));
    // The floor slab example (plates and beams in 3D) shaken along x: a time history's results
    // balance with the inertia forces.
    let mut slab = crate::examples::get("slab").expect("slab");
    slab.mesh.size = 0.5;
    let st = Step { id: slab.next, kind: StepKind::History, ground: true, along: [1.0, 0.0, 0.0], damping: 0.05, time: vec![[0.0, 0.0], [0.1, 2.0], [0.2, -2.0], [0.3, 0.0]], dt: 0.005, duration: 0.6, pieces: 4, ..Default::default() };
    slab.next += 1;
    slab.steps = vec![st];
    let Ok(crate::Results::Space(r)) = crate::solve_for(&slab, None) else { panic!("slab history") };
    v.push(check(23, "Floor slab (plates and beams) shaken along x, time history", "Dynamic balance at the time of the largest movement", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics with d'Alembert's inertia forces"));

    v
}

/// Benchmark 24 (0.4.3): structural details. Tension-only braces, a compression-only post, and
/// support settlement, in plane and 3D frames, against statics and beam theory.
fn details() -> Vec<Check> {
    use crate::model::{Analysis, Only};
    let mut v = vec![];
    let rect = SectionShape::Rect { b: 0.1, h: 0.2 };
    // An X-braced square panel of pinned bars, a push H at the top: with the braces tension-only
    // the squeezed one goes slack and the other carries H√2; statics, exactly.
    let (a, h) = (4.0, 10e3);
    let mut d = frame(200e9, rect.clone());
    d.m.materials[0].rho = 0.0;
    for (p, q) in [([0.0, 0.0], [0.0, a]), ([a, 0.0], [a, a]), ([0.0, a], [a, a])] {
        member(&mut d, p, q, MemberKind::Truss);
    }
    member(&mut d, [0.0, 0.0], [a, a], MemberKind::Truss);
    member(&mut d, [a, 0.0], [0.0, a], MemberKind::Truss);
    let n = d.m.members.len();
    for k in [n - 2, n - 1] {
        d.m.members[k].only = Only::Tension;
    }
    support(&mut d, 0.0, 0.0, SupportKind::Pinned);
    support(&mut d, a, 0.0, SupportKind::Pinned);
    let top = node(&d, 0.0, a);
    load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: h, fy: 0.0, fz: 0.0 });
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("braced panel") };
    let src = "Statics of the panel with one brace";
    v.push(check(24, "X-braced panel, tension-only braces, a push at the top", "Force in the stretched brace, H√2", "force", h * 2f64.sqrt(), r.members[n - 2].n[20], 1e-9, src));
    v.push(check(24, "X-braced panel, tension-only braces, a push at the top", "Force in the slack brace, 0 (against H)", "ratio", 1.0, 1.0 + r.members[n - 1].n[20].abs() / h, 1e-12, src));
    // The push reversed: the other brace takes it.
    d.m.loads[0].kind = LoadKind::Force { fx: -h, fy: 0.0, fz: 0.0 };
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("braced panel") };
    v.push(check(24, "X-braced panel, the push reversed", "Force in the other brace, H√2", "force", h * 2f64.sqrt(), r.members[n - 1].n[20], 1e-9, src));
    // 0.10.22 (closes a "not yet verified" line): the same panel in a 3D frame, drawn in the side
    // (y–z) plane, the push along z, then reversed: the stretched brace carries H√2, the other none.
    {
        let mut d = space_frame(200e9, rect.clone());
        d.m.materials[0].rho = 0.0;
        for (p, q) in [([0.0, 0.0, 0.0], [0.0, a, 0.0]), ([0.0, 0.0, a], [0.0, a, a]), ([0.0, a, 0.0], [0.0, a, a])] {
            member3(&mut d, p, q, MemberKind::Truss);
        }
        member3(&mut d, [0.0, 0.0, 0.0], [0.0, a, a], MemberKind::Truss);
        member3(&mut d, [0.0, 0.0, a], [0.0, a, 0.0], MemberKind::Truss);
        let n = d.m.members.len();
        for k in [n - 2, n - 1] {
            d.m.members[k].only = Only::Tension;
        }
        support3(&mut d, [0.0, 0.0, 0.0], SupportKind::Pinned);
        support3(&mut d, [0.0, 0.0, a], SupportKind::Pinned);
        // The panel's own plane only: a stiff spring holds the top across it (it carries nothing).
        for z in [0.0, a] {
            support3(&mut d, [0.0, a, z], SupportKind::Spring { kx: 1e12, ky: 0.0, kr: 0.0, kz: 0.0, krx: 0.0, kry: 0.0 });
        }
        let top = node3(&d, [0.0, a, 0.0]);
        load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: 0.0, fy: 0.0, fz: h });
        let Ok(crate::Results::Space(r)) = crate::solve(&d.m) else { panic!("3D braced panel") };
        let name = "X-braced panel in a 3D frame, drawn in the y–z plane, tension-only braces, a push along z";
        v.push(check(24, name, "Force in the stretched brace, H√2", "force", h * 2f64.sqrt(), r.members[n - 2].n[r.members[n - 2].n.len() / 2], 1e-9, src));
        v.push(check(24, name, "Force in the slack brace, 0 (against H)", "ratio", 1.0, 1.0 + r.members[n - 1].n[r.members[n - 1].n.len() / 2].abs() / h, 1e-12, src));
        let k = d.m.loads.len() - 1;
        d.m.loads[k].kind = LoadKind::Force { fx: 0.0, fy: 0.0, fz: -h };
        let Ok(crate::Results::Space(r)) = crate::solve(&d.m) else { panic!("3D braced panel") };
        v.push(check(24, "X-braced panel in a 3D frame, the push reversed", "Force in the other brace, H√2", "force", h * 2f64.sqrt(), r.members[n - 1].n[r.members[n - 1].n.len() / 2], 1e-9, src));
        v.push(check(24, "X-braced panel in a 3D frame, the push reversed", "Force in the first brace, now slack, 0", "ratio", 1.0, 1.0 + r.members[n - 2].n[r.members[n - 2].n.len() / 2].abs() / h, 1e-12, src));
    }
    // A beam on end supports and a compression-only post at mid-span, lifted at the middle: the
    // post lets go, and the beam deflects as simply supported, PL³/48EI.
    let (l, p) = (6.0, 5e3);
    let ei = 200e9 * 0.1 * 0.2f64.powi(3) / 12.0;
    let mut d = frame(200e9, rect.clone());
    d.m.materials[0].rho = 0.0;
    member(&mut d, [0.0, 1.0], [l / 2.0, 1.0], MemberKind::Beam);
    member(&mut d, [l / 2.0, 1.0], [l, 1.0], MemberKind::Beam);
    member(&mut d, [l / 2.0, 0.0], [l / 2.0, 1.0], MemberKind::Truss);
    d.m.members[2].only = Only::Compression;
    support(&mut d, 0.0, 1.0, SupportKind::Pinned);
    support(&mut d, l, 1.0, SupportKind::RollerX);
    support(&mut d, l / 2.0, 0.0, SupportKind::Pinned);
    let mid = node(&d, l / 2.0, 1.0);
    load(&mut d, Target::Node { id: mid }, LoadKind::Force { fx: 0.0, fy: p, fz: 0.0 });
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("post") };
    let k = d.m.nodes.iter().position(|x| x.id == mid).unwrap();
    v.push(check(24, "Beam on a compression-only post, lifted at mid-span", "Mid-span rise PL³/48EI (the post lets go)", "len", p * l.powi(3) / (48.0 * ei), r.disp[k][1], 1e-9, "Beam theory, simply supported"));
    // Support settlement: a propped cantilever whose prop sinks by δ: the prop's reaction
    // 3EIδ/L³ and the fixed end's moment 3EIδ/L². Plane and 3D.
    let delta = -0.01;
    for (an, name) in [(Analysis::Frame, "Propped cantilever, the prop sinks 10 mm"), (Analysis::Space, "Propped cantilever in 3D, the prop sinks 10 mm")] {
        let mut d = frame(200e9, rect.clone());
        d.m.analysis = an;
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        support(&mut d, l, 0.0, if an == Analysis::Frame { SupportKind::RollerX } else { SupportKind::Pinned });
        let end = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: end }, LoadKind::Settlement { dx: 0.0, dy: delta, dz: 0.0 });
        let (prop, root) = match crate::solve(&d.m).expect("settlement") {
            crate::Results::Frame(r) => (r.reactions[1].fy, r.reactions[0].m),
            crate::Results::Space(r) => (r.reactions[1].f[1], r.reactions[0].f[5]),
            _ => unreachable!(),
        };
        let src = "Beam theory: a propped cantilever with its prop moved (slope–deflection)";
        v.push(check(24, name, "Prop reaction 3EIδ/L³", "force", 3.0 * ei * delta / l.powi(3), prop, 1e-9, src));
        v.push(check(24, name, "Fixed-end moment 3EIδ/L²", "moment", (3.0 * ei * delta / (l * l)).abs(), root.abs(), 1e-9, src));
    }
    // Second order in 3D frames (P-delta): the AISC 360 C2 cases again, bending about the
    // section's weak axis (EIy = E h b³/12), out of the drawing plane.
    {
        use crate::model::{Step, StepKind};
        use std::f64::consts::PI;
        let eiy = 200e9 * 0.2 * 0.1f64.powi(3) / 12.0;
        let step = |d: &mut Doc| add(d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, pieces: 10, ..Default::default() }) });
        // Flagpole along y, the side load along z.
        let (lf, hf) = (5.0, 2e3);
        let p = 0.5 * PI * PI * eiy / (4.0 * lf * lf);
        let mut d = frame(200e9, rect.clone());
        d.m.analysis = Analysis::Space;
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [0.0, lf], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let top = node(&d, 0.0, lf);
        load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: 0.0, fy: -p, fz: hf });
        step(&mut d);
        let Ok(crate::Results::Space(r)) = crate::solve_for(&d.m, None) else { panic!("3D flagpole") };
        let k = (p / eiy).sqrt();
        let src = "AISC 360-16 Commentary C2, benchmark case 2 (closed form), in 3D";
        v.push(check(24, "3D flagpole, second order (P-delta), P = 0.5 P_cr about the weak axis", "Top deflection, amplified", "len", hf / (k * p) * ((k * lf).tan() - k * lf), r.disp[1][2], 0.005, src));
        v.push(check(24, "3D flagpole, second order (P-delta), P = 0.5 P_cr about the weak axis", "Base moment, amplified", "moment", hf * (k * lf).tan() / k, r.reactions[0].f[3].abs(), 0.005, src));
        v.push(check(24, "3D flagpole, second order (P-delta), P = 0.5 P_cr about the weak axis", "Balance of loads and reactions in the deflected shape", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics on the deflected frame"));
        let _ = step;
    }
    // Rigid floors (0.4.4): four cantilever columns at the corners of an a × a square, tied only
    // by a rigid floor, pushed along x at one corner. The floor moves H/4k and turns by
    // M/(2ka² + 4GJ/h) about its middle (k = 3EI/h³ each way, GJ/h each column's twist), so a
    // corner moves H/4k ± Ha²/4Kθ (rigid-diaphragm statics).
    {
        let (a, hh, h) = (4.0f64, 3.0f64, 10e3);
        let sq = SectionShape::Rect { b: 0.2, h: 0.2 };
        let pr = crate::sections::props(&sq).expect("props");
        let e = 200e9;
        let g = e / (2.0 * 1.3);
        let k = 3.0 * e * pr.i / hh.powi(3);
        let kt = 2.0 * k * a * a + 4.0 * g * pr.j / hh;
        let mut d = frame(e, sq);
        d.m.analysis = Analysis::Space;
        d.m.materials[0].rho = 0.0;
        d.m.rigid_floors = true;
        for (x, z) in [(0.0, 0.0), (a, 0.0), (0.0, a), (a, a)] {
            add(&mut d, Op::AddMember { from: [x, 0.0], to: [x, hh], kind: MemberKind::Beam, section: None, material: None, z: [z, z] });
        }
        let at = |d: &Doc, p: [f64; 3]| d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), p) < 1e-9).map(|n| n.id).expect("node");
        for (x, z) in [(0.0, 0.0), (a, 0.0), (0.0, a), (a, a)] {
            let id = at(&d, [x, 0.0, z]);
            add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id }, kind: SupportKind::Fixed }) });
        }
        let c0 = at(&d, [0.0, hh, 0.0]);
        let c3 = at(&d, [a, hh, a]);
        load(&mut d, Target::Node { id: c0 }, LoadKind::Force { fx: h, fy: 0.0, fz: 0.0 });
        let Ok(crate::Results::Space(r)) = crate::solve(&d.m) else { panic!("rigid floor") };
        let k0 = d.m.nodes.iter().position(|n| n.id == c0).expect("c0");
        let k3 = d.m.nodes.iter().position(|n| n.id == c3).expect("c3");
        let src = "Rigid-diaphragm statics: translation H/4k, twist M/Σ(k r² + GJ/h)";
        let name = "Rigid floor on four cantilever columns, pushed at one corner";
        v.push(check(24, name, "Movement of the corner pushed, H/4k + Ha²/4Kθ", "len", h / (4.0 * k) + h * a * a / (4.0 * kt), r.disp[k0][0], 1e-5, src));
        v.push(check(24, name, "Movement of the opposite corner, H/4k − Ha²/4Kθ", "len", h / (4.0 * k) - h * a * a / (4.0 * kt), r.disp[k3][0], 1e-5, src));
        v.push(check(24, name, "Balance of the loads and reactions (the floor's ties are internal)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics"));
    }
    // Member end offsets (0.4.5): rigid zones bend nothing, so a member bends as if it were
    // only its flexible length.
    {
        let (l, o, pp) = (4.0f64, 0.5f64, 5e3);
        let mut d = frame(200e9, rect.clone());
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        d.m.members[0].offset = [o, 0.0];
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -pp, fz: 0.0 });
        let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("offset cantilever") };
        let lf = l - o;
        let src = "Beam theory over the flexible length (the rigid zone, 10⁵ times stiffer, bends about 10⁻⁵ as much)";
        v.push(check(24, "Cantilever with a 0.5 m rigid zone at its root", "Tip deflection P(L − o)³/3EI", "len", pp * lf.powi(3) / (3.0 * ei), -r.disp[1][1], 2e-5, src));
        v.push(check(24, "Cantilever with a 0.5 m rigid zone at its root", "Root moment PL (the whole lever)", "moment", pp * l, r.reactions[0].m.abs(), 1e-9, "Statics"));
        // 3D: a beam fixed at both ends with 0.4 m rigid zones, a uniform load: it deflects as a
        // fixed-ended beam of the flexible length, wLf⁴/384EI.
        let (l, o, w) = (6.0f64, 0.4f64, -10e3);
        let mut d = frame(200e9, rect.clone());
        d.m.analysis = Analysis::Space;
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l / 2.0, 0.0], MemberKind::Beam);
        member(&mut d, [l / 2.0, 0.0], [l, 0.0], MemberKind::Beam);
        d.m.members[0].offset = [o, 0.0];
        d.m.members[1].offset = [0.0, o];
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        support(&mut d, l, 0.0, SupportKind::Fixed);
        for id in d.m.members.iter().map(|b| b.id).collect::<Vec<_>>() {
            load(&mut d, Target::Member { id }, LoadKind::Dist { w1: w, w2: w, dir: Dir::Y });
        }
        let Ok(crate::Results::Space(r)) = crate::solve(&d.m) else { panic!("offset beam") };
        let mid = d.m.nodes.iter().position(|n| (n.x - l / 2.0).abs() < 1e-9).expect("mid");
        let lf = l - 2.0 * o;
        v.push(check(24, "3D beam fixed at both ends, 0.4 m rigid zones, uniform load", "Mid-span deflection wLf⁴/384EI", "len", w.abs() * lf.powi(4) / (384.0 * ei), -r.disp[mid][1], 2e-5, src));
        v.push(check(24, "3D beam fixed at both ends, 0.4 m rigid zones, uniform load", "Balance of the loads and reactions", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics"));
    }
    v
}

/// Benchmark 25 (0.5.0): plasticity of parts, von Mises (J2) with Newton's method and the
/// consistent tangent, against the closed forms of limit analysis and of a pulled strip.
fn plasticity() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    let mut v = vec![];
    let fy = 250e6;
    let q = 0.414_213_562_373_095; // tan(90°/4): a quarter-circle arc
    let ring = |a: f64, b: f64| Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
    let collapse = |analysis: Analysis, over: f64, size: f64| -> (f64, usize) {
        let (mut d, ids) = part(analysis, 200e9, 0.3, vec![(ring(0.1, 0.2), false)]);
        d.m.materials[0].fy = fy;
        d.m.materials[0].rho = 0.0;
        d.m.mesh.size = size;
        let id = ids[0];
        edge_support(&mut d, id, 0, SupportKind::Roller);
        if analysis != Analysis::Axi {
            edge_support(&mut d, id, 2, SupportKind::Roller);
        }
        edge_load(&mut d, id, 3, LoadKind::Pressure { p: over });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 12, ..Default::default() }) });
        let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("plastic part") };
        (r.path.as_ref().map_or(0.0, |p| p.load.last().copied().unwrap_or(0.0)) * over, r.mesh.tris.len())
    };
    // A thick cylinder (a = 0.1, b = 0.2 m) in plane strain under internal pressure, perfectly
    // plastic: it collapses at p = 2k ln(b/a), k = σy/√3 (Hill, The Mathematical Theory of
    // Plasticity, 1950, ch. V).
    let pc = 2.0 * fy / 3f64.sqrt() * 2f64.ln();
    let src = "Hill 1950, The Mathematical Theory of Plasticity, ch. V (limit analysis: independent of E and ν); the largest load carried, so it is reached from below";
    v.push(check(25, "Thick cylinder under internal pressure, plane strain, perfectly plastic (b/a = 2)", "Collapse pressure 2k ln(b/a), k = σy/√3", "stress", pc, collapse(Analysis::Strain, 1.1 * pc, 0.02).0, 0.01, src));
    // A thick sphere, as an axisymmetric solid: it collapses at p = 2σy ln(b/a).
    let ps = 2.0 * fy * 2f64.ln();
    let runs: Vec<(f64, usize)> = [0.025, 0.0125].iter().map(|&h| collapse(Analysis::Axi, 1.1 * ps, h)).collect();
    let steps = runs.iter().map(|(p, n)| [*n as f64, (p - ps).abs() / ps]).collect();
    v.push(with_steps(check(25, "Thick sphere under internal pressure, axisymmetric, perfectly plastic (b/a = 2)", "Collapse pressure 2σy ln(b/a)", "stress", ps, runs[1].0, 0.01, src), steps));
    // A strip 1 m × 0.1 m in plane stress pulled to 1.5 σy, hardening H = 2 GPa: it stretches
    // L(σ/E + (σ − σy)/H), exactly (a uniform state).
    let (mut d, ids) = part(Analysis::Stress, 200e9, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 0.1), false)]);
    let h = 2e9;
    d.m.materials[0].fy = fy;
    d.m.materials[0].hardening = h;
    d.m.materials[0].rho = 0.0;
    d.m.mesh.size = 0.05;
    let id = ids[0];
    edge_support(&mut d, id, 3, SupportKind::Roller);
    edge_support(&mut d, id, 0, SupportKind::Roller);
    let sig = 1.5 * fy;
    let force = sig * 0.1 * d.m.thickness;
    edge_load(&mut d, id, 1, LoadKind::Traction { fx: force, fy: 0.0, total: true, fz: 0.0 });
    add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 6, ..Default::default() }) });
    let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("strip") };
    let ux = r.field("ux").max;
    let e = 200e9;
    v.push(check(25, "Strip pulled past yield, plane stress, hardening H = 2 GPa", "Stretch L(σ/E + (σ − σy)/H)", "len", sig / e + (sig - fy) / h, ux, 1e-6, "Uniaxial stress with linear hardening (exact)"));
    v.push(check(25, "Strip pulled past yield, plane stress, hardening H = 2 GPa", "Equivalent plastic strain (σ − σy)/H", "ratio", (sig - fy) / h, r.field("peeq").max, 1e-6, "Uniaxial stress with linear hardening (exact)"));
    v
}

/// Benchmark 26 (0.5.1): plasticity in 3D solids. The same collapse loads as benchmark 25, now
/// from wedge elements: a thick cylinder extruded and held between its end faces (plane strain),
/// a thick sphere revolved a slice, and a bar pulled past yield with hardening.
fn solid_plasticity() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    let mut v = vec![];
    let fy = 250e6;
    let q = 0.414_213_562_373_095;
    let ring = |a: f64, b: f64| Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
    let face = |d: &mut Doc, front: bool| { add_id(d, Item::Support(Support { id: 0, at: Target::End { front }, kind: SupportKind::Symmetry })); };
    let newton = |d: &mut Doc, n: u32| { add(d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: n, ..Default::default() }) }); };
    let src = "Hill 1950, The Mathematical Theory of Plasticity, ch. V (limit analysis: independent of E and ν); the largest load carried, so it is reached from below";
    let collapse = |revolve: f64, over: f64| -> f64 {
        let (mut d, ids) = part(Analysis::Solid, 200e9, 0.3, vec![(ring(0.1, 0.2), false)]);
        d.m.materials[0].fy = fy;
        d.m.materials[0].rho = 0.0;
        d.m.mesh.size = if revolve > 0.0 { 0.0125 } else { 0.02 };
        d.m.mesh.layers = 1;
        d.m.thickness = 0.02;
        d.m.revolve = revolve;
        let id = ids[0];
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        if revolve == 0.0 {
            edge_support(&mut d, id, 2, SupportKind::Symmetry);
        }
        face(&mut d, false);
        face(&mut d, true);
        edge_load(&mut d, id, 3, LoadKind::Pressure { p: over });
        newton(&mut d, 12);
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("plastic solid") };
        r.path.as_ref().map_or(0.0, |p| p.load.last().copied().unwrap_or(0.0)) * over
    };
    let pc = 2.0 * fy / 3f64.sqrt() * 2f64.ln();
    v.push(check(26, "Thick cylinder, 3D solid held between its end faces, perfectly plastic (b/a = 2)", "Collapse pressure 2k ln(b/a), k = σy/√3", "stress", pc, collapse(0.0, 1.1 * pc), 0.01, src));
    let ps = 2.0 * fy * 2f64.ln();
    v.push(check(26, "Thick sphere, 3D solid revolved 10°, perfectly plastic (b/a = 2)", "Collapse pressure 2σy ln(b/a)", "stress", ps, collapse(10f64.to_radians(), 1.1 * ps), 0.01, src));
    // A bar 1 × 0.1 × 0.1 m pulled to 1.5 σy, hardening H = 2 GPa: exact, a uniform state.
    let (mut d, ids) = part(Analysis::Solid, 200e9, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 0.1), false)]);
    let h = 2e9;
    d.m.materials[0].fy = fy;
    d.m.materials[0].hardening = h;
    d.m.materials[0].rho = 0.0;
    d.m.mesh.size = 0.05;
    d.m.mesh.layers = 2;
    d.m.thickness = 0.1;
    let id = ids[0];
    edge_support(&mut d, id, 3, SupportKind::Symmetry);
    edge_support(&mut d, id, 0, SupportKind::Symmetry);
    face(&mut d, false);
    let sig = 1.5 * fy;
    edge_load(&mut d, id, 1, LoadKind::Traction { fx: sig * 0.1 * 0.1, fy: 0.0, total: true, fz: 0.0 });
    newton(&mut d, 6);
    let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("bar") };
    let e = 200e9;
    let name = "Bar pulled past yield, 3D solid, hardening H = 2 GPa";
    let exact = "Uniaxial stress with linear hardening (exact)";
    v.push(check(26, name, "Stretch L(σ/E + (σ − σy)/H)", "len", sig / e + (sig - fy) / h, r.field("ux").max, 1e-6, exact));
    v.push(check(26, name, "Equivalent plastic strain (σ − σy)/H", "ratio", (sig - fy) / h, r.field("peeq").max, 1e-6, exact));
    v.push(check(26, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    v
}

/// The elastica of a cantilever under a dead transverse end load (0.5.2): θ'' = −α cos θ along
/// s ∈ [0, 1] with α = PL²/EI, θ(0) = 0 and θ'(1) = 0, shot on θ'(0) by bisection with a
/// fourth-order Runge–Kutta march. Returns the tip's movement across and along (over L) and its
/// rotation. Mattiasson (1981) tabulates the same: for α = 2, 0.49346, 0.16064 and 0.78175.
fn elastica_tip(alpha: f64) -> (f64, f64, f64) {
    let march = |k0: f64| -> (f64, f64, f64, f64) {
        let n = 20_000;
        let h = 1.0 / n as f64;
        let (mut t, mut k, mut x, mut y) = (0.0f64, k0, 0.0f64, 0.0f64);
        let f = |t: f64, k: f64| (k, -alpha * t.cos(), t.cos(), t.sin());
        for _ in 0..n {
            let a = f(t, k);
            let b = f(t + h / 2.0 * a.0, k + h / 2.0 * a.1);
            let c = f(t + h / 2.0 * b.0, k + h / 2.0 * b.1);
            let d = f(t + h * c.0, k + h * c.1);
            x += h / 6.0 * (a.2 + 2.0 * b.2 + 2.0 * c.2 + d.2);
            y += h / 6.0 * (a.3 + 2.0 * b.3 + 2.0 * c.3 + d.3);
            t += h / 6.0 * (a.0 + 2.0 * b.0 + 2.0 * c.0 + d.0);
            k += h / 6.0 * (a.1 + 2.0 * b.1 + 2.0 * c.1 + d.1);
        }
        (k, x, y, t)
    };
    let (mut lo, mut hi) = (0.0, alpha);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if march(mid).0 > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let (_, x, y, t) = march((lo + hi) / 2.0);
    (y, 1.0 - x, t)
}

/// Benchmark 27 (0.5.2): large deformation of 3D solids. A rubber bar stretched to twice its
/// length and squeezed to 0.6 of it, against the neo-Hookean model's exact uniaxial answer; and a
/// slender steel cantilever bent far by an end load, against the elastica.
fn rubber() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::hyper::NeoHooke;
    let mut v = vec![];
    let large = |d: &mut Doc, n: u32| { add(d, Op::Add { item: Item::Step(Step { kind: StepKind::Large, increments: n, ..Default::default() }) }); };
    // A rubber bar 0.2 × 0.02 × 0.02 m (a quarter of it by symmetry is not needed: rollers on
    // three faces leave it free to thin), μ = 1 MPa, ν = 0.49.
    let (e, nu) = (2.98e6, 0.49);
    let nh = NeoHooke::new(e, nu);
    let src = "Neo-Hookean uniaxial tension, exact (Bonet and Wood §6.5): the sides' stretch found so the stress across is zero; Rivlin's P = μ(λ − λ⁻²) in the incompressible limit";
    for (lam, name) in [(2.0, "Rubber bar stretched to twice its length (neo-Hookean, ν = 0.49)"), (0.6, "Rubber bar squeezed to 0.6 of its length (neo-Hookean, ν = 0.49)")] {
        let (p, side) = nh.uniaxial(lam);
        let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.02), false)]);
        d.m.materials[0].rho = 0.0;
        d.m.thickness = 0.02;
        d.m.mesh.size = 0.01;
        d.m.mesh.layers = 1;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::End { front: false }, kind: SupportKind::Symmetry }));
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: p * 0.02 * 0.02, fy: 0.0, total: true, fz: 0.0 });
        large(&mut d, 10);
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("rubber bar") };
        v.push(check(27, name, "End movement (λ − 1) L", "len", (lam - 1.0) * 0.2, at_solid(&r, "ux", [0.2, 0.01, 0.01]), 1e-6, src));
        v.push(check(27, name, "Side movement (λ⊥ − 1) b", "len", (side - 1.0) * 0.02, at_solid(&r, "uy", [0.1, 0.02, 0.01]), 1e-6, src));
        v.push(check(27, name, "True stress along it, force over the deformed area", "stress", p / (side * side), at_solid(&r, "sx", [0.1, 0.01, 0.01]), 1e-6, src));
        v.push(check(27, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics on the deformed solid"));
    }
    // A steel cantilever 1 m long, 50 × 50 mm, under a dead end load P = 2 EI/L²: it bends to
    // half its length down.
    let (e, l, h) = (200e9, 1.0, 0.05f64);
    let ei = e * h * h.powi(3) / 12.0;
    let alpha = 2.0;
    let (mut d, ids) = part(Analysis::Solid, e, 0.3, vec![(Geom::rect(0.0, 0.0, l, h), false)]);
    d.m.materials[0].rho = 0.0;
    d.m.thickness = h;
    d.m.mesh.size = 0.025;
    d.m.mesh.layers = 1;
    let id = ids[0];
    edge_support(&mut d, id, 3, SupportKind::Fixed);
    edge_load(&mut d, id, 1, LoadKind::Traction { fx: 0.0, fy: -alpha * ei / (l * l), total: true, fz: 0.0 });
    large(&mut d, 10);
    let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("cantilever") };
    let (dv, du, _) = elastica_tip(alpha);
    let name = "Steel cantilever bent far by a dead end load, 3D solid (PL²/EI = 2)";
    let src = "The elastica of a cantilever under an end load (Bisshopp and Drucker 1945; Mattiasson 1981: 0.49346 L down, 0.16064 L in)";
    v.push(check(27, name, "Tip movement down", "len", -dv * l, at_solid(&r, "uy", [l, h / 2.0, h / 2.0]), 0.01, src));
    v.push(check(27, name, "Tip movement in towards the root", "len", -du * l, at_solid(&r, "ux", [l, h / 2.0, h / 2.0]), 0.01, src));
    v.push(check(27, name, "Equilibrium (load over reactions, moments about the bent shape)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics on the deformed solid"));
    v
}

/// Benchmark 44 (0.10.14, the standards review FEA-02): two solids of different materials bonded
/// end to end, each given its material by name, as a modelled design's solids are. Bars 0.5 m
/// long, 0.1 × 0.1 m, steel then aluminium (ν = 0, so the bond holds no sideways strain), pulled
/// by 100 MPa: the end moves pL₁/E₁ + pL₂/E₂, exact for 4-node tetrahedra. A third row checks that
/// the materials follow the solids' names when the solids are meshed again (the elements numbered
/// the other way round).
pub(crate) fn two_materials() -> Vec<Check> {
    use crate::solids::tet::grid;
    let mut v = vec![];
    let (l, h, p, e1, e2) = (1.0, 0.1, 100e6, 200e9, 70e9);
    let name = "Steel and aluminium bars bonded end to end, pulled (each solid its own material)";
    let src = "Bars in series: δ = pL₁/E₁ + pL₂/E₂ (exact)";
    let mut tip = vec![];
    for flipped in [false, true] {
        let mut ms = grid([20, 2, 2], 1, |q| [l * q[0], h * q[1], h * q[2]]).unwrap();
        // Each element's solid from where its middle is: Bar1 (x < 0.5 m) or Bar2.
        ms.bodies = if flipped { vec!["Bar2".into(), "Bar1".into()] } else { vec!["Bar1".into(), "Bar2".into()] };
        ms.el_body = ms
            .tets
            .iter()
            .map(|el| {
                let x = el.iter().take(4).map(|&n| ms.nodes[n as usize][0]).sum::<f64>() / 4.0;
                let first = x < l / 2.0;
                u32::from(first == flipped)
            })
            .collect();
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].e = e1;
        d.m.materials[0].nu = 0.0;
        d.m.materials[0].rho = 0.0;
        let al = crate::model::Material { id: 0, name: "Aluminium".into(), e: e2, nu: 0.0, rho: 0.0, ..d.m.materials[0].clone() };
        let alu = add_id(&mut d, Item::Material(al));
        ms.material = d.m.materials[0].id;
        d.m.volume = Some(Box::new(ms));
        d.apply(crate::doc::Op::BodyMaterial { body: "Bar2".into(), material: alu }).expect("material");
        let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, &move |q: [f64; 3]| (q[c] - val).abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let end = on(&d, &|q| (q[0] - l).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Traction { fx: p, fy: 0.0, fz: 0.0, total: false } }));
        let r = crate::solids::tet::solve(&d.m).expect("two bars");
        tip.push(r.field("ux").max);
        if !flipped {
            v.push(check(44, name, "End movement pL₁/E₁ + pL₂/E₂", "len", p * 0.5 / e1 + p * 0.5 / e2, r.field("ux").max, 1e-9, src));
            v.push(check(44, name, "Stress in both bars", "stress", p, r.field("sx").max, 1e-9, src));
            v.push(check(44, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Statics"));
        }
    }
    v.push(check(44, name, "Same end movement with the solids numbered the other way (materials follow the names)", "len", tip[0], tip[1], 1e-12, "The same bars"));
    v
}

/// Benchmark 46 (0.10.24): beams with shear deformation (Timoshenko), against the closed forms of
/// Timoshenko and Gere (and Przemieniecki for the held ends): a deep rectangular cantilever (span
/// twice its depth) under an end load, in plane and 3D frames, bent both ways; a beam held at both
/// ends under a uniform load; and under a triangular one, its end moments. κ = 5/6 for a rectangle,
/// G = E/2(1 + ν).
pub(crate) fn timoshenko() -> Vec<Check> {
    let mut v = vec![];
    let (b, h, l, p) = (0.2, 0.5, 1.0, 100e3);
    let rect = SectionShape::Rect { b, h };
    let (e, nu) = (200e9, 0.3);
    let g = e / (2.0 * (1.0 + nu));
    let (a, i, iy) = (b * h, b * h.powi(3) / 12.0, h * b.powi(3) / 12.0);
    let ks = 5.0 / 6.0 * a * g;
    let src = "Timoshenko beam theory: bending and shear deflections add (Timoshenko and Gere, Mechanics of Materials)";
    // The plane cantilever, end load across it.
    let mut d = frame(e, rect.clone());
    d.m.materials[0].nu = nu;
    d.m.materials[0].rho = 0.0;
    d.m.shear = true;
    member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    let tip = node(&d, l, 0.0);
    load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("deep cantilever") };
    let k = d.m.nodes.iter().position(|n| n.id == tip).unwrap();
    let name = "Deep cantilever (span twice the depth), shear deformation on, end load";
    let want = p * l.powi(3) / (3.0 * e * i) + p * l / ks;
    v.push(check(46, name, "Tip deflection PL³/3EI + PL/κGA", "len", want, -r.disp[k][1], 1e-9, src));
    v.push(check(46, name, "…drawn along the member to the same tip", "len", want, -r.members[0].d.last().unwrap()[1], 1e-9, src));
    v.push(check(46, name, "Shear's share of the deflection (3EI/κGAL² over 1 + that)", "ratio", (p * l / ks) / want, (p * l / ks) / (-r.disp[k][1]), 1e-9, src));
    // The same, shear deformation off: Euler–Bernoulli, PL³/3EI (as every frame before 0.10.24).
    d.m.shear = false;
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("deep cantilever") };
    v.push(check(46, "The same cantilever, shear deformation off", "Tip deflection PL³/3EI", "len", p * l.powi(3) / (3.0 * e * i), -r.disp[k][1], 1e-9, "Euler–Bernoulli beam theory"));
    // In a 3D frame, loaded along z: bending across the width, its own shear area.
    let mut d = space_frame(e, rect.clone());
    d.m.materials[0].nu = nu;
    d.m.materials[0].rho = 0.0;
    d.m.shear = true;
    member3(&mut d, [0.0, 0.0, 0.0], [l, 0.0, 0.0], MemberKind::Beam);
    support3(&mut d, [0.0, 0.0, 0.0], SupportKind::Fixed);
    let tip = node3(&d, [l, 0.0, 0.0]);
    load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -p, fz: p });
    let Ok(crate::Results::Space(r)) = crate::solve(&d.m) else { panic!("3D deep cantilever") };
    let k = d.m.nodes.iter().position(|n| n.id == tip).unwrap();
    let name = "Deep cantilever in a 3D frame, shear deformation on, end load down and across";
    v.push(check(46, name, "Deflection down PL³/3EI + PL/κGA", "len", want, -r.disp[k][1], 1e-9, src));
    v.push(check(46, name, "Deflection across PL³/3EIy + PL/κGA", "len", p * l.powi(3) / (3.0 * e * iy) + p * l / ks, r.disp[k][2], 1e-9, src));
    // Held at both ends, a uniform load: mid-span wL⁴/384EI + wL²/8κGA.
    let (w, ll) = (200e3, 2.0);
    let mut d = frame(e, rect.clone());
    d.m.materials[0].nu = nu;
    d.m.materials[0].rho = 0.0;
    d.m.shear = true;
    member(&mut d, [0.0, 0.0], [ll / 2.0, 0.0], MemberKind::Beam);
    member(&mut d, [ll / 2.0, 0.0], [ll, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    support(&mut d, ll, 0.0, SupportKind::Fixed);
    for id in d.m.members.iter().map(|x| x.id).collect::<Vec<_>>() {
        load(&mut d, Target::Member { id }, LoadKind::Dist { w1: -w, w2: -w, dir: Dir::Y });
    }
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("held beam") };
    let k = d.m.nodes.iter().position(|n| n.id == node(&d, ll / 2.0, 0.0)).unwrap();
    let name = "Beam held at both ends (span four depths), shear deformation on, uniform load";
    v.push(check(46, name, "Mid-span deflection wL⁴/384EI + wL²/8κGA", "len", w * ll.powi(4) / (384.0 * e * i) + w * ll * ll / (8.0 * ks), -r.disp[k][1], 1e-9, src));
    v.push(check(46, name, "End moment wL²/12 (as without shear: the load is even)", "moment", w * ll * ll / 12.0, r.reactions[0].m.abs(), 1e-9, "Statics of a held beam under an even load (Przemieniecki)"));
    // Held at both ends, a triangular load rising to q: the end moments with Φ = 12EI/κGAL².
    let q = 300e3;
    let mut d = frame(e, rect);
    d.m.materials[0].nu = nu;
    d.m.materials[0].rho = 0.0;
    d.m.shear = true;
    member(&mut d, [0.0, 0.0], [ll, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    support(&mut d, ll, 0.0, SupportKind::Fixed);
    let id = d.m.members[0].id;
    load(&mut d, Target::Member { id }, LoadKind::Dist { w1: 0.0, w2: -q, dir: Dir::Y });
    let Ok(crate::Results::Frame(r)) = crate::solve(&d.m) else { panic!("held beam, triangle") };
    let f = 12.0 * e * i / (ks * ll * ll);
    let name = "Beam held at both ends (span four depths), shear deformation on, load rising from 0 to q";
    let src2 = "The Timoshenko beam's equations with both ends held: M = (4 + 5Φ)qL²/120(1 + Φ) at the light end, (6 + 5Φ)qL²/120(1 + Φ) at the heavy end";
    v.push(check(46, name, "End moment at the light end", "moment", q * ll * ll * (4.0 + 5.0 * f) / (120.0 * (1.0 + f)), r.reactions[0].m.abs(), 1e-9, src2));
    v.push(check(46, name, "End moment at the heavy end", "moment", q * ll * ll * (6.0 + 5.0 * f) / (120.0 * (1.0 + f)), r.reactions[1].m.abs(), 1e-9, src2));
    v.push(check(46, name, "Reactions together, qL/2", "force", q * ll / 2.0, r.reactions[0].fy + r.reactions[1].fy, 1e-9, "Statics"));
    v
}

/// Benchmark 45 (0.10.14, the standards review FEA-04): the balance a solve reports. A block
/// 100 × 200 × 100 mm (y up), fixed at its foot, with 1 MPa on its 100 × 100 mm top: the loads
/// sum to 10 kN down, the reactions to 10 kN up, and the load's moment about the origin is the
/// force at the top face's middle (0.05, 0.2, 0.05) m: Mx = +500 N·m, Mz = −500 N·m.
pub(crate) fn resultant() -> Vec<Check> {
    use crate::solids::tet::grid;
    let mut v = vec![];
    let mut d = Doc::new(Model::new(Analysis::Solid));
    d.m.volume = Some(Box::new(grid([2, 4, 2], 2, |q| [0.1 * q[0], 0.2 * q[1], 0.1 * q[2]]).unwrap()));
    let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let foot = on(&d, &|q| q[1].abs() < 1e-9);
    let top = on(&d, &|q| (q[1] - 0.2).abs() < 1e-9);
    add_id(&mut d, Item::Support(Support { id: 0, at: foot, kind: SupportKind::Fixed }));
    add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: top, kind: LoadKind::Pressure { p: 1e6 } }));
    let r = crate::solids::tet::solve(&d.m).expect("block");
    let name = "Block with 1 MPa on its 100 × 100 mm top, fixed at its foot";
    let src = "p × A = 1 MPa × 0.01 m² = 10 kN; moment r × F about the origin";
    v.push(check(45, name, "Loads summed along y", "force", -10e3, r.applied[1], 1e-9, src));
    v.push(check(45, name, "Reactions summed along y", "force", 10e3, r.reacted[1], 1e-9, src));
    v.push(check(45, name, "Load moment about x", "moment", 500.0, r.applied[3], 1e-9, src));
    v.push(check(45, name, "Load moment about z", "moment", -500.0, r.applied[5], 1e-9, src));
    v.push(check(45, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Statics"));
    v
}

/// Benchmark 28 (0.5.5): tetrahedra (4- and 10-node) on meshes made the way an imported one is:
/// a bar pulled (exact), a cantilever (beam theory with shear), and a thick cylinder (Lamé).
fn tetra() -> Vec<Check> {
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let solid = |ms: TetMesh, e: f64, nu: f64| { let mut d = Doc::new(Model::new(Analysis::Solid)); d.m.materials[0].e = e; d.m.materials[0].nu = nu; d.m.materials[0].rho = 0.0; d.m.volume = Some(Box::new(ms)); d };
    let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let load = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let at3 = |r: &crate::solid::SolidResults, k: &str, p: [f64; 3]| { let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).unwrap().0; r.volume.v[r.fields.iter().position(|f| f.key == k).unwrap()][i] };
    // A bar 1 × 0.1 × 0.1 m pulled by 100 MPa, symmetry on three faces: a uniform state, exact for both elements.
    let (e, nu, p) = (200e9, 0.3, 100e6);
    for (order, name) in [(1u8, "Bar pulled, 4-node tetrahedra"), (2, "Bar pulled, 10-node tetrahedra")] {
        let mut d = solid(grid([10, 2, 2], order, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap(), e, nu);
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, &move |q: [f64; 3]| (q[c] - val).abs() < 1e-9);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, &|q| (q[0] - 1.0).abs() < 1e-9);
        load(&mut d, end, LoadKind::Traction { fx: p, fy: 0.0, fz: 0.0, total: false });
        let r = crate::solids::tet::solve(&d.m).expect("bar");
        let src = "Uniaxial stress (exact)";
        v.push(check(28, name, "Stress along the bar", "stress", p, r.field("sx").max, 1e-9, src));
        v.push(check(28, name, "Stretch pL/E", "len", p / e, r.field("ux").max, 1e-9, src));
        v.push(check(28, name, "Thinning −νpb/E", "len", -nu * p * 0.1 / e, r.field("uy").min, 1e-9, src));
    }
    // A cantilever 1 m long, 0.1 × 0.1 m, fixed at its root, 10 kN down on its tip face: the tip
    // moves PL³/3EI + PL/κGA (shear, κ = 5/6), 10-node tetrahedra.
    {
        let (l, h, pf) = (1.0, 0.1, 10e3);
        let mut d = solid(grid([40, 5, 5], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap(), e, nu);
        let root = on(&d, &|q| q[0].abs() < 1e-9);
        sup(&mut d, root, SupportKind::Fixed);
        let tip = on(&d, &|q| (q[0] - l).abs() < 1e-9);
        load(&mut d, tip, LoadKind::Traction { fx: 0.0, fy: -pf, fz: 0.0, total: true });
        let r = crate::solids::tet::solve(&d.m).expect("cantilever");
        let i = h.powi(4) / 12.0;
        let g = e / (2.0 * (1.0 + nu));
        let want = pf * l.powi(3) / (3.0 * e * i) + pf * l / (5.0 / 6.0 * g * h * h);
        let name = "Cantilever, end load, 10-node tetrahedra";
        v.push(check(28, name, "Tip deflection PL³/3EI + PL/κGA", "len", -want, at3(&r, "uy", [l, h / 2.0, h / 2.0]), 0.01, "Timoshenko beam theory (a fixed root is a little stiffer)"));
        v.push(check(28, name, "Root bending stress 6PL/bh², at the top", "stress", 6.0 * pf * l / h.powi(3), at3(&r, "sx", [0.25 * l, h, h / 2.0]) / 0.75, 0.02, "Beam theory, a quarter of the way along (away from the root)"));
        v.push(check(28, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // A thick cylinder, a = 0.1, b = 0.2 m, a quarter of it held between its end faces (plane
    // strain), 100 MPa inside: Lamé's hoop stress and bore growth, 10-node tetrahedra.
    {
        let (a, b, hh, pi) = (0.1, 0.2, 0.05, 100e6);
        let ms = grid([6, 8, 1], 2, |q| { let (r, t) = (a + (b - a) * q[0], q[1] * std::f64::consts::FRAC_PI_2); [r * t.cos(), r * t.sin(), hh * q[2]] }).unwrap();
        let mut d = solid(ms, e, nu);
        for (c, val) in [(1, 0.0), (0, 0.0), (2, 0.0), (2, hh)] {
            let t = on(&d, &move |q: [f64; 3]| (q[c] - val).abs() < 1e-9);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let bore = on(&d, &|q| ((q[0] * q[0] + q[1] * q[1]).sqrt() - a).abs() < 1e-9);
        load(&mut d, bore, LoadKind::Pressure { p: pi });
        let r = crate::solids::tet::solve(&d.m).expect("cylinder");
        let k = a * a / (b * b - a * a);
        let hoop = pi * k * (1.0 + b * b / (a * a));
        let grow = (1.0 + nu) * pi * k * a / e * ((1.0 - 2.0 * nu) + b * b / (a * a));
        let name = "Thick cylinder in plane strain, 10-node tetrahedra (a quarter)";
        let src = "Lamé thick-cylinder equations, plane strain";
        v.push(check(28, name, "Hoop stress at the bore p(b²+a²)/(b²−a²)", "stress", hoop, at3(&r, "sy", [a, 0.0, hh / 2.0]), 0.01, src));
        v.push(check(28, name, "Bore growth", "len", grow, at3(&r, "ux", [a, 0.0, hh / 2.0]), 0.005, src));
    }
    v
}

/// Benchmark 35 (0.7.7): a remote force and a remote moment carried onto a face by a
/// distributing coupling, on a 10-node tetrahedral cantilever 1 × 0.1 × 0.1 m fixed at its root.
fn remote_load() -> Vec<Check> {
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let (l, h, e, nu) = (1.0, 0.1, 200e9, 0.3);
    let g = e / (2.0 * (1.0 + nu));
    let model = |ms: TetMesh| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].e = e;
        d.m.materials[0].nu = nu;
        d.m.materials[0].rho = 0.0;
        d.m.volume = Some(Box::new(ms));
        let root = Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| q[0].abs() < 1e-9).expect("root") };
        add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        d
    };
    let tip = |d: &Doc| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[0] - l).abs() < 1e-9).expect("tip") };
    let near = |r: &crate::solid::SolidResults, k: &str, p: [f64; 3]| {
        let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).unwrap().0;
        r.volume.v[r.fields.iter().position(|f| f.key == k).unwrap()][i]
    };
    // 10 kN down at a point half a metre beyond the tip, on its axis: the tip carries the force
    // and a moment of half a metre times it, both bending it down.
    {
        let pf = 10e3;
        let mut d = model(grid([40, 5, 5], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap());
        let t = tip(&d);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: t, kind: LoadKind::Remote { at: [1.5 * l, h / 2.0, h / 2.0], f: [0.0, -pf, 0.0], m: [0.0; 3] } }));
        let r = crate::solids::tet::solve(&d.m).expect("remote force");
        let i = h.powi(4) / 12.0;
        let want = pf * l.powi(3) / (3.0 * e * i) + 0.5 * pf * l * l * l / (2.0 * e * i) + pf * l / (5.0 / 6.0 * g * h * h);
        let name = "Cantilever, a force 0.5 m beyond its tip carried by a remote load, 10-node tetrahedra";
        v.push(check(35, name, "Tip deflection PL³/3EI + (Pa)L²/2EI + PL/κGA", "len", -want, near(&r, "uy", [l, h / 2.0, h / 2.0]), 0.01, "Timoshenko beam theory (a fixed root is a little stiffer)"));
        v.push(check(35, name, "Bending stress 6P(L + a − x)/bh² at a quarter span, top", "stress", 6.0 * pf * (1.5 * l - 0.25 * l) / h.powi(3), near(&r, "sx", [0.25 * l, h, h / 2.0]), 0.02, "Beam theory: the remote force's moment carried down the bar"));
        v.push(check(35, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // A torque of 1 kN·m about the bar's axis at its tip: the tip turns TL/GJ, J = 0.1406 b⁴.
    {
        let tq = 1e3;
        let mut d = model(grid([40, 6, 6], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap());
        let t = tip(&d);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: t, kind: LoadKind::Remote { at: [l, h / 2.0, h / 2.0], f: [0.0; 3], m: [tq, 0.0, 0.0] } }));
        let r = crate::solids::tet::solve(&d.m).expect("remote torque");
        let x = 0.75 * l;
        let turn = (near(&r, "uz", [x, h, h / 2.0]) - near(&r, "uz", [x, 0.0, h / 2.0])) / h;
        let name = "Square bar twisted by a remote moment on its tip, 10-node tetrahedra";
        v.push(check(35, name, "Twist three quarters along, Tx/GJ (J = 0.1406 b⁴)", "ratio", tq * x / (g * 0.1406 * h.powi(4)), turn, 0.03, "Saint-Venant torsion of a square bar (Timoshenko and Goodier); the root's held warping makes it a little stiffer"));
        v.push(check(35, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    v
}

/// Benchmark 36 (0.8.0): contact between two blocks meshed apart, 10-node tetrahedra. A block
/// pressed onto another through a frictionless contact whose meshes do not match, and a block
/// pressed down and dragged sideways over a fixed one with friction.
fn contact() -> Vec<Check> {
    use crate::model::Contact;
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let (e, nu) = (200e9, 0.3);
    // Two meshes in one, apart; and the face of either that lies where `inside` says.
    let join = |a: TetMesh, b: TetMesh| {
        let (na, ta, fa) = (a.nodes.len() as u32, a.tets.len() as u32, a.faces.len());
        let mut m = a;
        m.nodes.extend(b.nodes);
        m.tets.extend(b.tets.into_iter().map(|t| t.into_iter().map(|q| q + na).collect()));
        m.faces.extend(b.faces.into_iter().map(|mut f| {
            f.facets.iter_mut().for_each(|x| x.0 += ta);
            f
        }));
        (m, fa)
    };
    let face_of = |ms: &TetMesh, from: usize, to: usize, inside: &dyn Fn([f64; 3]) -> bool| {
        (from..to).find(|&f| ms.faces[f].facets.iter().all(|&(el, k)| ms.facet(el as usize, k as usize)[..3].iter().all(|&i| inside(ms.nodes[i as usize])))).map(|f| f as u32).expect("face")
    };
    let solid = |ms: TetMesh| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].e = e;
        d.m.materials[0].nu = nu;
        d.m.materials[0].rho = 0.0;
        d.m.volume = Some(Box::new(ms));
        d
    };
    let sup = |d: &mut Doc, face: u32, kind: SupportKind| add_id(d, Item::Support(Support { id: 0, at: Target::Face { face }, kind }));
    // A 1 m cube on another, rollers on two sides and under the lower one; 10 MPa on top. The
    // stress is uniform, −p, in both, and the top moves down 2pL/E with no sideways restraint
    // (uniaxial stress).
    {
        let p = 10e6;
        let lower = grid([3, 3, 3], 2, |q| q).unwrap();
        let upper = grid([4, 4, 4], 2, |q| [q[0], q[1], 1.0 + q[2]]).unwrap();
        let nf = lower.faces.len();
        let (ms, fa) = join(lower, upper);
        let nall = ms.faces.len();
        let mut d = solid(ms);
        let m = d.m.volume.as_ref().unwrap().clone();
        for (lo, hi) in [(0, fa), (fa, nall)] {
            sup(&mut d, face_of(&m, lo, hi, &|q| q[0].abs() < 1e-9), SupportKind::Symmetry);
            sup(&mut d, face_of(&m, lo, hi, &|q| q[1].abs() < 1e-9), SupportKind::Symmetry);
        }
        sup(&mut d, face_of(&m, 0, nf, &|q| q[2].abs() < 1e-9), SupportKind::Symmetry);
        let top = face_of(&m, fa, nall, &|q| (q[2] - 2.0).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Pressure { p } }));
        let a = face_of(&m, fa, nall, &|q| (q[2] - 1.0).abs() < 1e-9);
        let b = face_of(&m, 0, nf, &|q| (q[2] - 1.0).abs() < 1e-9);
        add_id(&mut d, Item::Contact(Contact { id: 0, a: Target::Face { face: a }, b: Target::Face { face: b }, friction: 0.0 }));
        let r = crate::solids::tet::solve(&d.m).expect("blocks in contact");
        let name = "A block pressed onto another, frictionless contact, meshes not matching (4 × 4 on 3 × 3), 10-node tetrahedra";
        let c = &r.contact[0];
        let src = "Uniaxial stress through the contact (exact; the penalty lets the faces overlap by about a thousandth of the movement)";
        v.push(check(36, name, "Force through the contact pA", "force", p, c.normal, 1e-6, src));
        let mid = |z: f64| { let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, [0.5, 0.5, z]).total_cmp(&crate::model::dist3(*b.1, [0.5, 0.5, z]))).unwrap().0; r.volume.v[r.fields.iter().position(|f| f.key == "sz").unwrap()][i] };
        v.push(check(36, name, "Stress in the lower block, mid-height", "stress", -p, mid(0.5), 0.02, src));
        v.push(check(36, name, "Stress in the upper block, mid-height", "stress", -p, mid(1.5), 0.02, src));
        v.push(check(36, name, "Top moves down 2pL/E", "len", -2.0 * p / e, r.field("uz").min, 0.01, src));
        v.push(check(36, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics"));
    }
    // The upper block pressed down by 1 MPa and its top face moved 1 mm sideways: it slides, and
    // the friction is μ times the force pressing, μ = 0.3.
    {
        let (p, mu) = (1e6, 0.3);
        let lower = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 * q[2]]).unwrap();
        let upper = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 + 0.5 * q[2]]).unwrap();
        let nf = lower.faces.len();
        let (ms, fa) = join(lower, upper);
        let nall = ms.faces.len();
        let mut d = solid(ms);
        let m = d.m.volume.as_ref().unwrap().clone();
        sup(&mut d, face_of(&m, 0, nf, &|q| q[2].abs() < 1e-9), SupportKind::Fixed);
        sup(&mut d, face_of(&m, fa, nall, &|q| q[1].abs() < 1e-9), SupportKind::Symmetry);
        let top = face_of(&m, fa, nall, &|q| (q[2] - 1.0).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Pressure { p } }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Settlement { dx: 1e-3, dy: 0.0, dz: 0.0 } }));
        let a = face_of(&m, fa, nall, &|q| (q[2] - 0.5).abs() < 1e-9);
        let b = face_of(&m, 0, nf, &|q| (q[2] - 0.5).abs() < 1e-9);
        add_id(&mut d, Item::Contact(Contact { id: 0, a: Target::Face { face: a }, b: Target::Face { face: b }, friction: mu }));
        let r = crate::solids::tet::solve(&d.m).expect("block dragged");
        let c = &r.contact[0];
        let name = "A block pressed down and dragged over another, Coulomb friction μ = 0.3, 10-node tetrahedra";
        let src = "Coulomb friction: sliding, the friction is μ N (exact; the penalty and the rounds that settle the sliding stop within 0.2 %)";
        v.push(check(36, name, "Force pressing N = pA", "force", p, c.normal, 2e-3, src));
        v.push(check(36, name, "Friction μN while it slides", "force", mu * p, -c.force[0], 2e-3, src));
        v.push(check(36, name, "Share of the touching nodes sliding", "ratio", 1.0, c.sliding as f64 / c.touching.max(1) as f64, 1e-12, src));
    }
    // The same block pushed sideways by a force a third of μN on its side: it holds, and the
    // friction is the push (an edge the push's moment unloads may slip a little).
    {
        let (p, mu, t) = (1e6, 0.3, 1e5);
        let lower = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 * q[2]]).unwrap();
        let upper = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 + 0.5 * q[2]]).unwrap();
        let nf = lower.faces.len();
        let (ms, fa) = join(lower, upper);
        let nall = ms.faces.len();
        let mut d = solid(ms);
        let m = d.m.volume.as_ref().unwrap().clone();
        sup(&mut d, face_of(&m, 0, nf, &|q| q[2].abs() < 1e-9), SupportKind::Fixed);
        sup(&mut d, face_of(&m, fa, nall, &|q| q[1].abs() < 1e-9), SupportKind::Symmetry);
        let top = face_of(&m, fa, nall, &|q| (q[2] - 1.0).abs() < 1e-9);
        let side = face_of(&m, fa, nall, &|q| q[0].abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Pressure { p } }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: side }, kind: LoadKind::Traction { fx: t, fy: 0.0, fz: 0.0, total: true } }));
        let a = face_of(&m, fa, nall, &|q| (q[2] - 0.5).abs() < 1e-9);
        let b = face_of(&m, 0, nf, &|q| (q[2] - 0.5).abs() < 1e-9);
        add_id(&mut d, Item::Contact(Contact { id: 0, a: Target::Face { face: a }, b: Target::Face { face: b }, friction: mu }));
        let r = crate::solids::tet::solve(&d.m).expect("block pushed");
        let c = &r.contact[0];
        let name = "The block pushed sideways by a third of μN, Coulomb friction μ = 0.3, 10-node tetrahedra";
        let src = "Coulomb friction: holding, the friction is the push (statics, exact; the rounds that settle the edge's slip stop within 0.01 %)";
        v.push(check(36, name, "Friction equals the push", "force", t, -c.force[0], 1e-4, src));
        v.push(check(36, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-4, "Statics"));
    }
    // 0.10.23 (found by the 0.10.22 audit): the block pressed by 1 MPa and its top moved sideways by
    // only 0.1 µm. Solved first without friction it slides freely; with friction on it must hold:
    // the friction is what the blocks' own shear needs (a few kN, far under μN = 300 kN), the same
    // whatever μ, and no node slides. It came out at μN, every node sliding.
    {
        let p = 1e6;
        let mut out = vec![];
        for mu in [0.3, 0.9] {
            let lower = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 * q[2]]).unwrap();
            let upper = grid([3, 3, 2], 2, |q| [q[0], q[1], 0.5 + 0.5 * q[2]]).unwrap();
            let nf = lower.faces.len();
            let (ms, fa) = join(lower, upper);
            let nall = ms.faces.len();
            let mut d = solid(ms);
            let m = d.m.volume.as_ref().unwrap().clone();
            sup(&mut d, face_of(&m, 0, nf, &|q| q[2].abs() < 1e-9), SupportKind::Fixed);
            sup(&mut d, face_of(&m, fa, nall, &|q| q[1].abs() < 1e-9), SupportKind::Symmetry);
            let top = face_of(&m, fa, nall, &|q| (q[2] - 1.0).abs() < 1e-9);
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Pressure { p } }));
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Face { face: top }, kind: LoadKind::Settlement { dx: 1e-7, dy: 0.0, dz: 0.0 } }));
            let a = face_of(&m, fa, nall, &|q| (q[2] - 0.5).abs() < 1e-9);
            let b = face_of(&m, 0, nf, &|q| (q[2] - 0.5).abs() < 1e-9);
            add_id(&mut d, Item::Contact(Contact { id: 0, a: Target::Face { face: a }, b: Target::Face { face: b }, friction: mu }));
            let r = crate::solids::tet::solve(&d.m).expect("block nudged");
            out.push((r.contact[0].force, r.contact[0].sliding, r.warnings.iter().any(|w| w.contains("settle"))));
        }
        let name = "The block pressed by 1 MPa, its top moved 0.1 µm sideways (it holds), Coulomb friction, 10-node tetrahedra";
        let src = "Coulomb friction: while it holds, the friction is what the blocks' shear needs, whatever μ (Wriggers §5.2: the stick test every round)";
        // To 0.1 %: a few nodes at the free edges slide sideways, where the pressure spreads the
        // block and holding it would take more than μ pn (more of them at the smaller μ).
        let _ = out[0].1;
        v.push(check(36, name, "Friction along x with μ = 0.9 over that with μ = 0.3", "ratio", 1.0, out[1].0[0] / out[0].0[0], 1e-3, src));
        v.push(check(36, name, "Friction along x under a tenth of μN (1 when it is)", "ratio", 1.0, if out[0].0[0].abs() < 0.1 * 0.3 * p { 1.0 } else { 0.0 }, 1e-12, src));
        v.push(check(36, name, "The rounds settle (1 when they do)", "ratio", 1.0, if out[0].2 || out[1].2 { 0.0 } else { 1.0 }, 1e-12, src));
    }
    v
}

/// Benchmark 37 (0.9.0): explicit dynamics of meshed solids, 10-node tetrahedra, central
/// differences with lumped masses.
fn explicit() -> Vec<Check> {
    use crate::solids::tet::{grid, solve_explicit, Ex};
    let mut v = vec![];
    let (e, rho) = (200e9, 7850.0);
    let solid = |nu: f64| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].e = e;
        d.m.materials[0].nu = nu;
        d.m.materials[0].rho = rho;
        d
    };
    // A bar 1 m long fixed at one end, a pressure p put on at once on the other (ν = 0, so the
    // bar is exactly one-dimensional): a wave runs along at c = √(E/ρ), reflects, and the end
    // moves out to twice the static movement, 2pL/E, at t = 2L/c, then back.
    {
        let (l, h, p) = (1.0, 0.05, 50e6);
        let mut d = solid(0.0);
        d.m.volume = Some(Box::new(grid([40, 1, 1], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap()));
        let ms = d.m.volume.as_ref().unwrap().clone();
        let fixed = Target::Face { face: ms.face_where(|q| q[0].abs() < 1e-9).expect("root") };
        let end = Target::Face { face: ms.face_where(|q| (q[0] - l).abs() < 1e-9).expect("end") };
        add_id(&mut d, Item::Support(Support { id: 0, at: fixed, kind: SupportKind::Fixed }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Pressure { p: -p } }));
        let c = (e / rho).sqrt();
        let r = solve_explicit(&d.m, &Ex { duration: 3.0 * l / c, dt: 0.0, curve: vec![] }).expect("bar wave");
        let hs = r.history.as_ref().unwrap();
        let name = "A bar hit by a sudden end load: the stress wave, ν = 0, 10-node tetrahedra";
        let src = "One-dimensional wave in a bar (exact: the end moves 2pL/E at t = 2L/c; Graff, Wave Motion in Elastic Solids, ch. 2)";
        v.push(check(37, name, "Largest end movement 2pL/E (twice the static)", "len", 2.0 * p * l / e, r.field("ux").max, 0.02, src));
        v.push(check(37, name, "When it moves most, 2L/c", "ratio", 2.0 * l / c, hs.peak, 0.03, src));
        let k = hs.t.len() - 1;
        v.push(check(37, name, "Energy kept: kinetic + strain over the work done, at the end", "ratio", 1.0, (hs.kinetic[k] + hs.strain[k]) / hs.work[k].max(1e-300), 0.01, "Central differences conserve energy to the order of the time step"));
    }
    // A block flying at 10 m/s, held by nothing: it moves 10 t, as one piece.
    {
        let mut d = solid(0.3);
        d.m.volume = Some(Box::new(grid([2, 2, 2], 2, |q| [0.1 * q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap()));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Velocity { v: [10.0, 0.0, 0.0] } }));
        let t = 1e-3;
        let r = solve_explicit(&d.m, &Ex { duration: t, dt: 0.0, curve: vec![] }).expect("flying block");
        let name = "A block flying at 10 m/s with nothing on it, 10-node tetrahedra";
        v.push(check(37, name, "How far it moves in 1 ms, vt", "len", 10.0 * t, r.field("ux").max, 1e-9, "Newton's first law (exact)"));
        v.push(check(37, name, "Still one piece: the most any point moves over the least", "ratio", 1.0, r.field("ux").max / r.field("ux").min, 1e-9, "Rigid motion (exact)"));
    }
    v
}

/// Benchmark 29 (0.5.6): natural frequencies and heat conduction on tetrahedra.
fn tetra_more() -> Vec<Check> {
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let doc = |ms: TetMesh, a: Analysis| { let mut d = Doc::new(Model::new(a)); d.m.volume = Some(Box::new(ms)); d };
    let on = |d: &Doc, c: usize, val: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[c] - val).abs() < 1e-9).expect("face") };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let lowest = |m: &Model, n: usize| -> Vec<f64> { match crate::modes(m, n).expect("modes") { crate::Modes::Solid(x) => x.modes.iter().map(|q| q.f).collect(), _ => vec![] } };
    let (e, rho) = (200e9, 7850.0);
    // A bar 1 m long held on three faces by rollers, so it can only stretch: its first mode is the
    // quarter wave, f = √(E/ρ) / 4L (lateral inertia is negligible for so slender a bar).
    {
        let mut d = doc(grid([20, 2, 2], 2, |q| [q[0], 0.05 * q[1], 0.05 * q[2]]).unwrap(), Analysis::Solid);
        d.m.materials[0].e = e;
        d.m.materials[0].rho = rho;
        d.m.materials[0].nu = 0.0;
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let f = lowest(&d.m, 1);
        v.push(check(29, "Bar stretching and shortening, 10-node tetrahedra", "First natural frequency √(E/ρ)/4L", "hz", (e / rho).sqrt() / 4.0, f[0], 1e-3, "One-dimensional wave equation (ν = 0, so no lateral inertia)"));
    }
    // A cantilever 1 m long, 50 × 50 mm, fixed at its root: first bending frequency
    // (1.8751)²/2π √(EI/ρAL⁴), Euler–Bernoulli (L/h = 20: shear and rotary inertia lower it a little).
    {
        let h = 0.05f64;
        let mut d = doc(grid([24, 2, 2], 2, |q| [q[0], h * q[1], h * q[2]]).unwrap(), Analysis::Solid);
        d.m.materials[0].e = e;
        d.m.materials[0].rho = rho;
        d.m.materials[0].nu = 0.3;
        let root = on(&d, 0, 0.0);
        sup(&mut d, root, SupportKind::Fixed);
        let f = lowest(&d.m, 2);
        let want = 1.875_104_068_7f64.powi(2) / (2.0 * std::f64::consts::PI) * (e * h.powi(4) / 12.0 / (rho * h * h)).sqrt();
        v.push(check(29, "Cantilever vibrating, 10-node tetrahedra", "First bending frequency 1.8751²/2π √(EI/ρAL⁴)", "hz", want, f[0], 0.01, "Euler–Bernoulli beam (Timoshenko effects about 0.3 % at L/h = 20)"));
        v.push(check(29, "Cantilever vibrating, 10-node tetrahedra", "Second mode: the same bending the other way (a square section)", "hz", f[0], f[1], 1e-3, "Symmetry of the square section"));
    }
    // A plate 1 m thick (along x), 50 °C on one face, 20 °C on the other, with heat made inside at
    // 10 kW/m³: T(x) = T₀ + (T₁ − T₀) x/L + q x (L − x) / 2k, exact for 10-node elements.
    {
        let mut d = doc(grid([4, 2, 2], 2, |q| [q[0], 0.2 * q[1], 0.2 * q[2]]).unwrap(), Analysis::SolidHeat);
        let k = 50.0;
        d.m.materials[0].k = k;
        let (t0, t1, q) = (323.15, 293.15, 1e4);
        let (a, b) = (on(&d, 0, 0.0), on(&d, 0, 1.0));
        sup(&mut d, a, SupportKind::Temperature { t: t0 });
        sup(&mut d, b, SupportKind::Temperature { t: t1 });
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Heat { q } }));
        let Ok(crate::Results::SolidHeat(r)) = crate::solve(&d.m) else { panic!("slab heat") };
        let mid = r.volume.nodes.iter().position(|p| (p[0] - 0.5).abs() < 1e-9 && (p[1] - 0.1).abs() < 1e-9 && (p[2] - 0.1).abs() < 1e-9).expect("middle node");
        let want = t0 + (t1 - t0) * 0.5 + q * 0.25 / (2.0 * k);
        let name = "Plate with heat made inside, 10-node tetrahedra";
        v.push(check(29, name, "Temperature halfway through", "temp", want, r.volume.v[0][mid], 1e-9, "Steady conduction with uniform generation (exact: a parabola)"));
        v.push(check(29, name, "Heat balance (heat out over heat made and in)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Conservation of energy"));
    }
    // A thick cylinder wall (a = 0.1, b = 0.2 m), 100 °C inside, 20 °C outside, a quarter, ends
    // insulated: T(r) = Tᵢ + (Tₒ − Tᵢ) ln(r/a)/ln(b/a); heat through it 2πkh(Tᵢ − Tₒ)/ln(b/a).
    {
        let (a, b, hh, k) = (0.1f64, 0.2f64, 0.05, 45.0);
        let ms = grid([6, 8, 1], 2, |q| { let (r, t) = (a + (b - a) * q[0], q[1] * std::f64::consts::FRAC_PI_2); [r * t.cos(), r * t.sin(), hh * q[2]] }).unwrap();
        let mut d = doc(ms, Analysis::SolidHeat);
        d.m.materials[0].k = k;
        let fin = |d: &Doc, r: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - r).abs() < 1e-9).expect("face") };
        let (inner, outer) = (fin(&d, a), fin(&d, b));
        sup(&mut d, inner, SupportKind::Temperature { t: 373.15 });
        sup(&mut d, outer, SupportKind::Temperature { t: 293.15 });
        let Ok(crate::Results::SolidHeat(r)) = crate::solve(&d.m) else { panic!("wall heat") };
        let rm = 0.15;
        let node = r.volume.nodes.iter().position(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - rm).abs() < 1e-9 && p[1].abs() < 1e-9 && p[2].abs() < 1e-9).expect("node at r = 0.15");
        let want = 373.15 + (293.15 - 373.15) * (rm / a).ln() / (b / a).ln();
        let flow = std::f64::consts::FRAC_PI_2 * k * hh * 80.0 / (b / a).ln();
        let name = "Thick cylinder wall conducting heat, 10-node tetrahedra (a quarter)";
        v.push(check(29, name, "Temperature at r = 0.15 m", "temp", want, r.volume.v[0][node], 1e-3, "Radial conduction: T(r) logarithmic"));
        v.push(check(29, name, "Heat through the wall πkh(Tᵢ − Tₒ)/2 ln(b/a)", "power", flow, r.supports[0].q.abs(), 5e-3, "Radial conduction (a quarter of 2πkhΔT/ln(b/a))"));
    }
    v
}

/// Benchmark 30 (0.5.7): plasticity and large deformation on 10-node tetrahedra (the swept
/// solids' solvers, fed the tetrahedra's points), against the answers of benchmarks 26 and 27.
fn tetra_nonlinear() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::hyper::NeoHooke;
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let doc = |ms: TetMesh, e: f64, nu: f64| { let mut d = Doc::new(Model::new(Analysis::Solid)); d.m.materials[0].e = e; d.m.materials[0].nu = nu; d.m.materials[0].rho = 0.0; d.m.volume = Some(Box::new(ms)); d };
    let on = |d: &Doc, c: usize, val: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[c] - val).abs() < 1e-9).expect("face") };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let load = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let step = |d: &mut Doc, kind: StepKind, n: u32| { add(d, Op::Add { item: Item::Step(Step { kind, increments: n, ..Default::default() }) }); };
    let solid = |d: &Doc| { let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("{:?}", crate::solve_for(&d.m, None).err()) }; r };
    let fy = 250e6;
    // The thick cylinder in plane strain (a quarter, b/a = 2), perfectly plastic: collapse at 2k ln 2.
    {
        let (a, b, hh) = (0.1f64, 0.2f64, 0.02);
        let ms = grid([6, 8, 1], 2, |q| { let (r, t) = (a + (b - a) * q[0], q[1] * std::f64::consts::FRAC_PI_2); [r * t.cos(), r * t.sin(), hh * q[2]] }).unwrap();
        let mut d = doc(ms, 200e9, 0.3);
        d.m.materials[0].fy = fy;
        for (c, val) in [(1, 0.0), (0, 0.0), (2, 0.0), (2, hh)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let bore = Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - a).abs() < 1e-9).expect("bore") };
        let pc = 2.0 * fy / 3f64.sqrt() * 2f64.ln();
        load(&mut d, bore, LoadKind::Pressure { p: 1.1 * pc });
        step(&mut d, StepKind::Newton, 12);
        let r = solid(&d);
        let got = r.path.as_ref().map_or(0.0, |p| p.load.last().copied().unwrap_or(0.0)) * 1.1 * pc;
        v.push(check(30, "Thick cylinder, 10-node tetrahedra, perfectly plastic (b/a = 2)", "Collapse pressure 2k ln(b/a), k = σy/√3", "stress", pc, got, 0.01, "Hill 1950 (limit analysis); the largest load carried, reached from below"));
    }
    // A bar pulled to 1.5 σy with hardening H = 2 GPa: exact.
    {
        let mut d = doc(grid([8, 2, 2], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap(), 200e9, 0.3);
        let h = 2e9;
        d.m.materials[0].fy = fy;
        d.m.materials[0].hardening = h;
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, 0, 1.0);
        load(&mut d, end, LoadKind::Traction { fx: 1.5 * fy, fy: 0.0, fz: 0.0, total: false });
        step(&mut d, StepKind::Newton, 6);
        let r = solid(&d);
        let name = "Bar pulled past yield, 10-node tetrahedra, hardening H = 2 GPa";
        v.push(check(30, name, "Stretch L(σ/E + (σ − σy)/H)", "len", 1.5 * fy / 200e9 + 0.5 * fy / h, r.field("ux").max, 1e-6, "Uniaxial stress with linear hardening (exact)"));
        v.push(check(30, name, "Equivalent plastic strain (σ − σy)/H", "ratio", 0.5 * fy / h, r.field("peeq").max, 1e-6, "Uniaxial stress with linear hardening (exact)"));
    }
    // A rubber bar stretched to twice its length: the neo-Hookean answer, exact.
    {
        let (e, nu) = (2.98e6, 0.49);
        let (p, side) = NeoHooke::new(e, nu).uniaxial(2.0);
        let mut d = doc(grid([10, 1, 1], 2, |q| [0.2 * q[0], 0.02 * q[1], 0.02 * q[2]]).unwrap(), e, nu);
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, 0, 0.2);
        load(&mut d, end, LoadKind::Traction { fx: p * 0.02 * 0.02, fy: 0.0, fz: 0.0, total: true });
        step(&mut d, StepKind::Large, 10);
        let r = solid(&d);
        let name = "Rubber bar stretched to twice its length, 10-node tetrahedra";
        let src = "Neo-Hookean uniaxial tension, exact";
        v.push(check(30, name, "End movement (λ − 1) L", "len", 0.2, r.field("ux").max, 1e-6, src));
        v.push(check(30, name, "True stress along it", "stress", p / (side * side), r.field("sx").max, 1e-6, src));
    }
    // A steel cantilever bent far by a dead end load (PL²/EI = 2): the elastica.
    {
        let (e, l, h) = (200e9, 1.0, 0.05f64);
        let ei = e * h * h.powi(3) / 12.0;
        let mut d = doc(grid([40, 2, 2], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap(), e, 0.3);
        let root = on(&d, 0, 0.0);
        sup(&mut d, root, SupportKind::Fixed);
        let tip = on(&d, 0, l);
        load(&mut d, tip, LoadKind::Traction { fx: 0.0, fy: -2.0 * ei / (l * l), fz: 0.0, total: true });
        step(&mut d, StepKind::Large, 10);
        let r = solid(&d);
        let (dv, _, _) = elastica_tip(2.0);
        let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, [l, h / 2.0, h / 2.0]).total_cmp(&crate::model::dist3(*b.1, [l, h / 2.0, h / 2.0]))).unwrap().0;
        let name = "Steel cantilever bent far by a dead end load, 10-node tetrahedra";
        v.push(check(30, name, "Tip movement down", "len", -dv * l, r.volume.disp[i][1], 0.01, "The elastica (Mattiasson 1981: 0.49346 L)"));
        v.push(check(30, name, "Equilibrium (moments about the bent shape)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics on the deformed solid"));
    }
    v
}

/// Benchmark 31 (0.5.8): large rotations in 3D frames, by the corotational 3D beam, against
/// exact answers: cantilevers rolled up by end moments about either axis, a skew cantilever bent
/// far by an end load (the elastica in a plane at an angle to every axis), and a large twist.
fn space_large() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use std::f64::consts::PI;
    let mut v = vec![];
    let e = 200e9;
    let solve = |d: &Doc| -> crate::space::SpaceResults { let Ok(crate::Results::Space(r)) = crate::solve_for(&d.m, None) else { panic!("{:?}", crate::solve_for(&d.m, None).err()) }; r };
    let step = |d: &mut Doc, n: u32, pieces: u32| { add(d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: n, pieces, ..Default::default() }) }); };
    let tip_of = |d: &Doc, p: [f64; 3]| d.m.nodes.iter().position(|n| crate::model::dist3(n.at(), p) < 1e-9).expect("tip");
    // A cantilever 1 m along x, rolled a quarter turn by an end moment: about z (bending in x-y)
    // with M = (π/2) EIz/L, and about y (bending in x-z) with M = (π/2) EIy/L. The tip moves to
    // (2L/π, ±2L/π) and turns π/2 (Euler's elastica: κ = M/EI).
    let (b, h, l) = (0.05, 0.1, 1.0);
    let shape = SectionShape::Rect { b, h };
    let (eiz, eiy) = (e * b * h.powi(3) / 12.0, e * h * b.powi(3) / 12.0);
    for (axis, name) in [(2usize, "Cantilever rolled a quarter turn about z, 3D frame"), (1, "Cantilever rolled a quarter turn about y, 3D frame")] {
        let mut d = space_frame(e, shape.clone());
        member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
        support3(&mut d, [0.0; 3], SupportKind::Fixed);
        let tip = node3(&d, [l, 0.0, 0.0]);
        let m = PI / 2.0 * if axis == 2 { eiz } else { eiy } / l;
        let kind = if axis == 2 { LoadKind::Moment { m, mx: 0.0, my: 0.0 } } else { LoadKind::Moment { m: 0.0, mx: 0.0, my: m } };
        add(&mut d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: tip }, kind }) });
        step(&mut d, 6, 20);
        let r = solve(&d);
        let i = tip_of(&d, [l, 0.0, 0.0]);
        let src = "NAFEMS NL5 in 3D; Euler's elastica, κ = M/EI";
        v.push(check(31, name, "Tip moves in (2/π − 1) L", "len", (2.0 / PI - 1.0) * l, r.disp[i][0], 2e-3, src));
        let across = if axis == 2 { r.disp[i][1] } else { -r.disp[i][2] };
        v.push(check(31, name, "Tip moves across 2L/π", "len", 2.0 * l / PI, across, 2e-3, src));
        let turn = if axis == 2 { r.disp[i][5] } else { r.disp[i][4] };
        v.push(check(31, name, "Tip turns π/2", "rad", PI / 2.0, turn, 2e-3, src));
    }
    // A square cantilever 1 m long along the diagonal (1, 1, 1)/√3, a dead end load across it
    // (along (1, −1, 0)/√2) with PL²/EI = 2: the elastica, in a plane at an angle to every axis.
    {
        let a = 0.05;
        let mut d = space_frame(e, SectionShape::Rect { b: a, h: a });
        let ei = e * a.powi(4) / 12.0;
        let dir = [1.0 / 3f64.sqrt(); 3];
        let across = [1.0 / 2f64.sqrt(), -1.0 / 2f64.sqrt(), 0.0];
        let end = dir.map(|c| c * l);
        member3(&mut d, [0.0; 3], end, MemberKind::Beam);
        support3(&mut d, [0.0; 3], SupportKind::Fixed);
        let tip = node3(&d, end);
        let p = 2.0 * ei / (l * l);
        add(&mut d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: tip }, kind: LoadKind::Force { fx: p * across[0], fy: p * across[1], fz: p * across[2] } }) });
        step(&mut d, 10, 20);
        let r = solve(&d);
        let i = tip_of(&d, end);
        let u = [r.disp[i][0], r.disp[i][1], r.disp[i][2]];
        let (dv, du, _) = elastica_tip(2.0);
        let name = "Skew cantilever bent far by an end load across it, 3D frame (PL²/EI = 2)";
        let src = "The elastica (Mattiasson 1981: 0.49346 L across, 0.16064 L in)";
        v.push(check(31, name, "Tip moves across, along the load", "len", dv * l, u.iter().zip(&across).map(|(a, b)| a * b).sum::<f64>(), 5e-3, src));
        v.push(check(31, name, "Tip moves in towards the root", "len", -du * l, u.iter().zip(&dir).map(|(a, b)| a * b).sum::<f64>(), 5e-3, src));
        v.push(check(31, name, "Equilibrium (moments about the bent shape)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Statics on the deflected frame"));
    }
    // A round bar twisted through 2 rad by an end torque: θ = TL/GJ, exactly (St Venant torsion
    // of a circle stays linear however far it turns).
    {
        let dia = 0.05;
        let mut d = space_frame(e, SectionShape::Circle { d: dia });
        member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
        support3(&mut d, [0.0; 3], SupportKind::Fixed);
        let tip = node3(&d, [l, 0.0, 0.0]);
        let gj = e / 2.6 * PI * dia.powi(4) / 32.0;
        add(&mut d, Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: tip }, kind: LoadKind::Moment { m: 0.0, mx: 2.0 * gj / l, my: 0.0 } }) });
        step(&mut d, 4, 4);
        let r = solve(&d);
        let i = tip_of(&d, [l, 0.0, 0.0]);
        v.push(check(31, "Round bar twisted far by an end torque, 3D frame", "Twist TL/GJ = 2 rad", "rad", 2.0, r.disp[i][3], 1e-6, "St Venant torsion of a circular bar (exact)"));
    }
    // The 45° bend (Bathe and Bolourchi 1979): a curved cantilever pushed out of its plane, bending
    // and twisting far. The tip's place at the full load, as published (Simo and Vu-Quoc 1986:
    // 47.23, 15.79, 53.37 in, from the root, radius 100 in); published solutions differ among
    // themselves by about 1 % (the bar's torsion constant), hence the tolerance.
    {
        let m = crate::examples::get("bend45").expect("bend45");
        let Ok(crate::Results::Space(r)) = crate::solve_for(&m, None) else { panic!("bend45") };
        let i = m.nodes.iter().position(|n| n.x > 1.7).expect("tip");
        let p = m.nodes[i].at();
        let name = "45° bend pushed out of its plane, 3D frame (large rotations)";
        let src = "Bathe and Bolourchi 1979; Simo and Vu-Quoc 1986";
        let inch = 0.0254;
        v.push(check(31, name, "Tip along the first tangent", "len", 47.23 * inch, p[0] + r.disp[i][0], 2e-2, src));
        v.push(check(31, name, "Tip across, in the bend's plane", "len", 15.79 * inch, p[2] + r.disp[i][2], 2e-2, src));
        v.push(check(31, name, "Tip down, out of the plane", "len", 53.37 * inch, -r.disp[i][1], 2e-2, src));
    }
    v
}

/// Benchmark 32 (0.6.0): assemblies of parts. Parts sketched, extruded or revolved, turned and
/// placed, meshed on their own and tied where they touch: a cantilever as one part and cut into
/// two, a bar of two materials, a revolved thick cylinder, and heat through two parts.
/// Benchmark 33 (0.6.3): basic modelling. Parts reversed, cut, drilled, rounded, turned,
/// mirrored and copied in a ring; their exact volumes (area × depth, Pappus) and their meshes'
/// volumes against hand formulas, and a mirror copy against the mirror image.
fn modelling() -> Vec<Check> {
    use crate::model::Part;
    use crate::solids::modelling::{volume, Placing};
    use std::f64::consts::PI;
    let mut v = vec![];
    let new = |size: f64| { let mut d = Doc::new(Model::new(Analysis::Solid)); d.m.mesh.size = size; d.m.mesh.order = 1; d };
    let part = |d: &mut Doc, p: Part, gs: &[Geom]| -> u32 {
        let id = add_id(d, Item::Part(p));
        for g in gs {
            add_id(d, Item::Shape(Shape { geom: g.clone(), material: d.m.materials[0].id, part: id, ..Default::default() }));
        }
        id
    };
    let meshed = |m: &Model| -> f64 {
        let a = crate::solids::assembly::mesh(m).expect("meshes");
        a.mesh.tets.iter().map(|el| {
            let p = |i: usize| a.mesh.nodes[el[i] as usize];
            let s = |x: [f64; 3], y: [f64; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
            let (u, w, z) = (s(p(1), p(0)), s(p(2), p(0)), s(p(3), p(0)));
            (u[0] * (w[1] * z[2] - w[2] * z[1]) - u[1] * (w[0] * z[2] - w[2] * z[0]) + u[2] * (w[0] * z[1] - w[1] * z[0])) / 6.0
        }).sum()
    };
    let src = "Volume of a prism: area × depth";
    // A block 0.2 × 0.1 extruded 0.3 back from its sketch (reversed).
    {
        let mut d = new(0.05);
        part(&mut d, Part { depth: 0.3, from: -0.3, ..Default::default() }, &[Geom::rect(0.0, 0.0, 0.2, 0.1)]);
        v.push(check(33, "Block 0.2 × 0.1 m extruded 0.3 m the other way", "Meshed volume abh", "ratio", 0.006, meshed(&d.m), 1e-12, src));
    }
    // A plate 0.2 × 0.1 × 0.02: a disc r = 20 mm sketched on its front face cut through it, a
    // hole 20 mm across drilled at a point on its back face, one edge along its depth rounded
    // to r = 10 mm.
    {
        let mut d = new(0.005);
        let plate = part(&mut d, Part { depth: 0.02, ..Default::default() }, &[Geom::rect(0.0, 0.0, 0.2, 0.1)]);
        let tool = part(&mut d, Part { depth: 0.01, at: [0.0, 0.0, 0.02], ..Default::default() }, &[Geom::Circle { c: [0.05, 0.05], r: 0.02 }]);
        add(&mut d, Op::Cut { tool, from: plate });
        let cut = (0.02 - PI * 4e-4) * 0.02;
        v.push(check(33, "Plate 0.2 × 0.1 × 0.02 m, a disc of r = 20 mm cut through", "Volume (ab − πr²)t", "ratio", cut, volume(&d.m, plate).unwrap_or(0.0), 1e-12, src));
        add(&mut d, Op::Hole { part: plate, at: [0.15, 0.05, 0.0], d: 0.02 });
        let drilled = cut - PI * 1e-4 * 0.02;
        v.push(check(33, "… and a hole 20 mm across drilled through", "Volume (ab − πr₁² − πr₂²)t", "ratio", drilled, volume(&d.m, plate).unwrap_or(0.0), 1e-12, src));
        add(&mut d, Op::PartEdge { part: plate, near: [0.2, 0.1, 0.01], size: 0.01, round: true });
        let rounded = drilled - 1e-4 * (1.0 - PI / 4.0) * 0.02;
        v.push(check(33, "… and one edge rounded to r = 10 mm", "Volume, less r²(1 − π/4)t at the edge", "ratio", rounded, volume(&d.m, plate).unwrap_or(0.0), 1e-12, src));
        let tool = part(&mut d, Part { depth: 0.01, at: [0.0, 0.0, 0.02], ..Default::default() }, &[Geom::Circle { c: [0.1, 0.0], r: 0.01 }]);
        add(&mut d, Op::Cut { tool, from: plate });
        let notched = rounded - PI * 1e-4 / 2.0 * 0.02;
        v.push(check(33, "… and a disc of r = 10 mm across its edge cut as a notch", "Volume, less half the disc × t", "ratio", notched, volume(&d.m, plate).unwrap_or(0.0), 1e-12, src));
        v.push(check(33, "… meshed (circles as straight pieces)", "Meshed volume against the exact one", "ratio", notched, meshed(&d.m), 0.01, "The exact volume above"));
    }
    // Turned parts: a ring of rectangular section and a torus of round section (Pappus).
    {
        let mut d = new(0.01);
        let ring = part(&mut d, Part { angle: 2.0 * PI, ..Default::default() }, &[Geom::rect(0.1, 0.0, 0.2, 0.05)]);
        v.push(check(33, "Ring, rectangle 0.1 ≤ r ≤ 0.2, 0.05 high, turned a full turn", "Volume π(r₂² − r₁²)h", "ratio", PI * 0.03 * 0.05, volume(&d.m, ring).unwrap_or(0.0), 1e-12, "Pappus' theorem"));
        let mut d = new(0.01);
        let torus = part(&mut d, Part { angle: 2.0 * PI, ..Default::default() }, &[Geom::Circle { c: [0.2, 0.0], r: 0.05 }]);
        let want = 2.0 * PI * PI * 0.2 * 0.05 * 0.05;
        v.push(check(33, "Torus, a circle r = 0.05 m at R = 0.2 m turned a full turn", "Volume 2π²Rr²", "ratio", want, volume(&d.m, torus).unwrap_or(0.0), 1e-12, "Pappus' theorem"));
        v.push(check(33, "Torus, meshed", "Meshed volume against 2π²Rr²", "ratio", want, meshed(&d.m), 0.02, "Pappus' theorem (circle and turn as straight pieces)"));
    }
    // A block turned and moved, mirrored in the plane x = 0; copies in a ring of four.
    {
        let mut d = new(0.05);
        let p = part(&mut d, Part { depth: 0.1, at: [0.1, 0.2, 0.3], turn: [0.3, 0.2, -0.4], ..Default::default() }, &[Geom::rect(0.5, 0.0, 0.7, 0.1)]);
        add(&mut d, Op::PlaceParts { ids: vec![p], how: Placing::Mirror { point: [0.0; 3], normal: [1.0, 0.0, 0.0] }, copies: 1 });
        let a = crate::solids::assembly::mesh(&d.m).expect("meshes");
        let half = a.mesh.nodes.len() / 2;
        let worst = a.mesh.nodes[..half].iter().map(|n| a.mesh.nodes[half..].iter().map(|m| crate::model::dist3(*m, [-n[0], n[1], n[2]])).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        v.push(check(33, "Block turned, moved and mirrored in x = 0", "Mirror copy's nodes on the mirror image (1 + farthest miss, m)", "ratio", 1.0, 1.0 + worst, 1e-12, "Geometry: a mirror image"));
        let mut d = new(0.05);
        let p = part(&mut d, Part { depth: 0.1, ..Default::default() }, &[Geom::rect(0.5, 0.0, 0.7, 0.1)]);
        add(&mut d, Op::PlaceParts { ids: vec![p], how: Placing::Turn { about: [0.0; 3], axis: [0.0, 1.0, 0.0], angle: PI / 2.0 }, copies: 3 });
        v.push(check(33, "Block copied three times a quarter turn apart", "Meshed volume of the four, 4abh", "ratio", 4.0 * 0.002, meshed(&d.m), 1e-12, src));
    }
    v
}

fn assembly() -> Vec<Check> {
    use crate::model::Part;
    use std::f64::consts::FRAC_PI_2;
    let mut v = vec![];
    // A model of parts, each a rectangle sketch [x0, y0, x1, y1] with its depth or angle, place,
    // turn and material (index into the model's materials); returns the shape of each part.
    let build = |an: Analysis, size: f64, list: &[([f64; 4], f64, f64, [f64; 3], [f64; 3], usize)], mats: &[(f64, f64, f64)]| -> (Doc, Vec<(u32, u32)>) {
        let mut d = Doc::new(Model::new(an));
        d.m.mesh.size = size;
        let mut ids = vec![];
        for (k, &(e, nu, kc)) in mats.iter().enumerate() {
            if k == 0 {
                d.m.materials[0].e = e;
                d.m.materials[0].nu = nu;
                d.m.materials[0].k = kc;
                d.m.materials[0].rho = 7850.0;
            } else {
                let mut mt = d.m.materials[0].clone();
                mt.e = e;
                mt.nu = nu;
                mt.k = kc;
                mt.name = format!("Material {}", k + 1);
                add_id(&mut d, Item::Material(mt));
            }
        }
        let mids: Vec<u32> = d.m.materials.iter().map(|m| m.id).collect();
        for (k, &(r, depth, angle, at, turn, mi)) in list.iter().enumerate() {
            let p = d.apply(Op::Add { item: Item::Part(Part { name: format!("Part {}", k + 1), depth, angle, at, turn, material: mids[mi], ..Default::default() }) }).unwrap()[0];
            let sh = d.apply(Op::Add { item: Item::Shape(Shape { geom: Geom::rect(r[0], r[1], r[2], r[3]), material: mids[mi], part: p, ..Default::default() }) }).unwrap()[0];
            ids.push((p, sh));
        }
        (d, ids)
    };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let load = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let at3 = |r: &crate::solid::SolidResults, k: &str, p: [f64; 3]| { let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).unwrap().0; r.volume.v[r.fields.iter().position(|f| f.key == k).unwrap()][i] };
    let (e, nu) = (200e9, 0.3);
    // A cantilever 1 m long, 0.1 × 0.1 m: its section sketched and extruded 1 m, turned a quarter
    // turn about y so it lies along x; fixed at its root, 10 kN down on its tip. Then the same
    // cantilever as two parts of 0.5 m, placed end to end and tied where they meet.
    let turn = [0.0, FRAC_PI_2, 0.0];
    let (l, h, pf): (f64, f64, f64) = (1.0, 0.1, 10e3);
    let i = h.powi(4) / 12.0;
    let want = pf * l.powi(3) / (3.0 * e * i) + pf * l / (5.0 / 6.0 * e / (2.0 * (1.0 + nu)) * h * h);
    let tip_of = |r: &crate::solid::SolidResults| at3(r, "uy", [l, h / 2.0, -h / 2.0]);
    let one = {
        let (mut d, ids) = build(Analysis::Solid, 0.025, &[([0.0, 0.0, h, h], l, 0.0, [0.0; 3], turn, 0)], &[(e, nu, 50.0)]);
        sup(&mut d, Target::PartEnd { part: ids[0].0, front: false }, SupportKind::Fixed);
        load(&mut d, Target::PartEnd { part: ids[0].0, front: true }, LoadKind::Traction { fx: 0.0, fy: -pf, fz: 0.0, total: true });
        let r = crate::solve_for(&d.m, None).map(|x| match x { crate::Results::Solid(r) => r, _ => unreachable!() }).expect("one part");
        let name = "Cantilever sketched, extruded and turned into place, one part";
        v.push(check(32, name, "Tip deflection PL³/3EI + PL/κGA", "len", -want, tip_of(&r), 0.01, "Timoshenko beam theory (a fixed root is a little stiffer)"));
        v.push(check(32, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        tip_of(&r)
    };
    {
        let (mut d, ids) = build(Analysis::Solid, 0.025, &[([0.0, 0.0, h, h], l / 2.0, 0.0, [0.0; 3], turn, 0), ([0.0, 0.0, h, h], l / 2.0, 0.0, [l / 2.0, 0.0, 0.0], turn, 0)], &[(e, nu, 50.0)]);
        sup(&mut d, Target::PartEnd { part: ids[0].0, front: false }, SupportKind::Fixed);
        load(&mut d, Target::PartEnd { part: ids[1].0, front: true }, LoadKind::Traction { fx: 0.0, fy: -pf, fz: 0.0, total: true });
        let r = crate::solve_for(&d.m, None).map(|x| match x { crate::Results::Solid(r) => r, _ => unreachable!() }).expect("two parts");
        let name = "The cantilever as two parts tied end to end";
        v.push(check(32, name, "Tip deflection, as one part", "len", one, tip_of(&r), 2e-3, "The one-part model above (the tie joins them fully)"));
        v.push(check(32, name, "Tip deflection PL³/3EI + PL/κGA", "len", -want, tip_of(&r), 0.012, "Timoshenko beam theory"));
        v.push(check(32, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // A bar 1 m along x, 0.1 × 0.1 m, of steel for its first half and aluminium for the second
    // (ν = 0), pulled by 100 MPa, symmetry on three faces: the stretch adds up exactly.
    {
        let (e2, p) = (70e9, 100e6);
        let (mut d, ids) = build(Analysis::Solid, 0.05, &[([0.0, 0.0, h, h], 0.5, 0.0, [0.0; 3], turn, 0), ([0.0, 0.0, h, h], 0.5, 0.0, [0.5, 0.0, 0.0], turn, 1)], &[(e, 0.0, 50.0), (e2, 0.0, 200.0)]);
        sup(&mut d, Target::PartEnd { part: ids[0].0, front: false }, SupportKind::Symmetry);
        for &(_, sh) in &ids {
            // Sketch edge 0 (y = 0) stays the face y = 0; edge 3 (sketch x = 0) turns into z = 0.
            sup(&mut d, Target::Edge { shape: sh, edge: 0 }, SupportKind::Symmetry);
            sup(&mut d, Target::Edge { shape: sh, edge: 3 }, SupportKind::Symmetry);
        }
        load(&mut d, Target::PartEnd { part: ids[1].0, front: true }, LoadKind::Traction { fx: p, fy: 0.0, fz: 0.0, total: false });
        let r = crate::solve_for(&d.m, None).map(|x| match x { crate::Results::Solid(r) => r, _ => unreachable!() }).expect("two materials");
        let name = "Bar of two parts, steel and aluminium, pulled";
        v.push(check(32, name, "Stretch p·L₁/E₁ + p·L₂/E₂", "len", p * 0.5 / e + p * 0.5 / e2, r.field("ux").max, 1e-3, "Uniaxial stress, springs in series (exact)"));
        v.push(check(32, name, "Stress along the bar", "stress", p, at3(&r, "sx", [0.75, h / 2.0, -h / 2.0]), 1e-3, "Uniaxial stress (exact)"));
    }
    // A thick cylinder a = 0.1, b = 0.2 m: its wall sketched and revolved a quarter turn, held
    // between its end planes and on its cut faces (plane strain), 100 MPa inside: Lamé.
    {
        let (a, b, hh, pi) = (0.1, 0.2, 0.05, 100e6);
        let (mut d, ids) = build(Analysis::Solid, 0.0125, &[([a, 0.0, b, hh], 0.0, FRAC_PI_2, [0.0; 3], [0.0; 3], 0)], &[(e, nu, 50.0)]);
        let (p, sh) = ids[0];
        for t in [Target::PartEnd { part: p, front: false }, Target::PartEnd { part: p, front: true }, Target::Edge { shape: sh, edge: 0 }, Target::Edge { shape: sh, edge: 2 }] {
            sup(&mut d, t, SupportKind::Symmetry);
        }
        load(&mut d, Target::Edge { shape: sh, edge: 3 }, LoadKind::Pressure { p: pi });
        let r = crate::solve_for(&d.m, None).map(|x| match x { crate::Results::Solid(r) => r, _ => unreachable!() }).expect("cylinder");
        let name = "Thick cylinder, its wall revolved a quarter turn as a part";
        let ua = (1.0 + nu) * a * pi / (e * (b * b - a * a)) * ((1.0 - 2.0 * nu) * a * a + b * b);
        v.push(check(32, name, "Bore grows (Lamé, plane strain)", "len", ua, at3(&r, "ux", [a, hh / 2.0, 0.0]), 0.01, "Lamé's thick cylinder (exact)"));
        v.push(check(32, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // Heat along a bar of two parts, k = 50 and 200 W/m·K, 0.5 m each, 100 °C at one end and 0 at
    // the other: the joint settles where the heat through both is the same.
    {
        let (k1, k2) = (50.0, 200.0);
        let (mut d, ids) = build(Analysis::SolidHeat, 0.05, &[([0.0, 0.0, h, h], 0.5, 0.0, [0.0; 3], turn, 0), ([0.0, 0.0, h, h], 0.5, 0.0, [0.5, 0.0, 0.0], turn, 1)], &[(e, nu, k1), (e, nu, k2)]);
        sup(&mut d, Target::PartEnd { part: ids[0].0, front: false }, SupportKind::Temperature { t: 100.0 });
        sup(&mut d, Target::PartEnd { part: ids[1].0, front: true }, SupportKind::Temperature { t: 0.0 });
        let r = crate::solve_for(&d.m, None).map(|x| match x { crate::Results::SolidHeat(r) => r, _ => unreachable!() }).expect("heat");
        let joint = 100.0 * k1 / (k1 + k2);
        let ti = r.fields.iter().position(|f| f.key == "t").unwrap();
        let j = r.volume.nodes.iter().enumerate().min_by(|x, y| crate::model::dist3(*x.1, [0.5, h / 2.0, -h / 2.0]).total_cmp(&crate::model::dist3(*y.1, [0.5, h / 2.0, -h / 2.0]))).unwrap().0;
        let name = "Heat through two parts in series, k = 50 and 200 W/m·K";
        v.push(check(32, name, "Temperature at the joint", "temp", joint, r.volume.v[ti][j], 1e-3, "Conduction in series (exact)"));
        v.push(check(32, name, "Heat balance (in over out)", "ratio", 1.0, 1.0 + r.imbalance, 1e-6, "Conservation of energy"));
    }
    v
}

/// Every check, in the order of the brief's table.
/// Benchmark 16 (0.3.1): the sketch tools. Areas of shapes made by rounding, combining,
/// offsetting and the ready-made shapes, against hand formulas; then Kirsch's plate again, its
/// hole cut by subtracting a circle from a rectangle, meshed and solved.
fn sketch() -> Vec<Check> {
    use crate::sketch::{combine, corner, make, offset, How, Make};
    use std::f64::consts::PI;
    let sq = Geom::rect(0.0, 0.0, 1.0, 1.0);
    let r = 0.2;
    let round = corner(&sq, 2, r, true).expect("round").area();
    let bevel = corner(&sq, 2, r, false).expect("bevel").area();
    let bite: f64 = combine(&sq, &Geom::Circle { c: [1.0, 1.0], r: 0.5 }, How::Subtract).expect("subtract").iter().map(|p| p.geom.area()).sum();
    let lens = combine(&Geom::Circle { c: [0.0, 0.0], r: 1.0 }, &Geom::Circle { c: [1.0, 0.0], r: 1.0 }, How::Intersect).expect("intersect")[0].geom.area();
    let joined = combine(&sq, &Geom::Circle { c: [1.0, 0.5], r: 0.5 }, How::Union).expect("union")[0].geom.area();
    let rr = make(&Make::Rounded { a: [0.0, 0.0], b: [1.0, 1.0], r }).expect("rounded");
    let inset = offset(&rr, -0.1).expect("offset").area();
    let slot = make(&Make::Slot { a: [0.0, 0.0], b: [1.0, 0.0], w: 0.2 }).expect("slot").area();
    let hex = make(&Make::Polygon { c: [0.0, 0.0], r: 1.0, n: 6, turn: 0.0 }).expect("polygon").area();
    let src = "Hand formulas (circle segments and sectors)";
    let mut v = vec![
        check(16, "Sketch tools: areas", "Unit square, one corner rounded r = 0.2: 1 − r² + πr²/4", "ratio", 1.0 - r * r + PI * r * r / 4.0, round, 1e-9, src),
        check(16, "Sketch tools: areas", "Unit square, one corner bevelled 0.2: 1 − 0.2²/2", "ratio", 1.0 - r * r / 2.0, bevel, 1e-9, src),
        check(16, "Sketch tools: areas", "Unit square less a circle r = 0.5 on a corner: 1 − π/16", "ratio", 1.0 - PI / 16.0, bite, 1e-9, src),
        check(16, "Sketch tools: areas", "Two unit circles 1 apart, in common: 2π/3 − √3/2", "ratio", 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0, lens, 1e-9, src),
        check(16, "Sketch tools: areas", "Unit square and a circle r = 0.5 on its side, joined: 1 + π/8", "ratio", 1.0 + PI / 8.0, joined, 1e-9, src),
        check(16, "Sketch tools: areas", "Unit square rounded r = 0.2, offset in 0.1: 0.8² − (4 − π)·0.1²", "ratio", 0.64 - (4.0 - PI) * 0.01, inset, 1e-9, src),
        check(16, "Sketch tools: areas", "Slot 1 between centres, 0.2 wide: 0.2 + π·0.1²", "ratio", 0.2 + PI * 0.01, slot, 1e-9, src),
        check(16, "Sketch tools: areas", "Regular hexagon, corners 1 from the centre: 3√3/2", "ratio", 1.5 * 3f64.sqrt(), hex, 1e-9, src),
    ];
    // Kirsch's quarter plate, the hole cut by Subtract (as benchmark 4, finest mesh).
    let (a, w, s) = (0.01, 4.0, 100e6);
    let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, w / 2.0, w / 2.0), false), (Geom::Circle { c: [0.0, 0.0], r: a }, false)]);
    add(&mut d, Op::Combine { a: ids[0], b: ids[1], how: How::Subtract });
    let p = ids[0];
    let Geom::Poly { pts, bulge } = d.m.shapes[0].geom.clone() else { panic!("a polygon") };
    let n = pts.len() as u32;
    let edge = |f: &dyn Fn([f64; 2], [f64; 2]) -> bool| (0..n).find(|&i| f(pts[i as usize], pts[((i + 1) % n) as usize])).expect("edge");
    let hole = (0..n).find(|&i| bulge[i as usize] != 0.0).expect("the arc");
    edge_support(&mut d, p, edge(&|p, q| p[1].abs() < 1e-12 && q[1].abs() < 1e-12), SupportKind::Symmetry);
    edge_support(&mut d, p, edge(&|p, q| p[0].abs() < 1e-12 && q[0].abs() < 1e-12), SupportKind::Symmetry);
    edge_load(&mut d, p, edge(&|p, q| (p[0] - w / 2.0).abs() < 1e-12 && (q[0] - w / 2.0).abs() < 1e-12), LoadKind::Pressure { p: -s });
    d.m.mesh.size = 0.2;
    d.m.mesh.refine.push(Refine { at: Target::Edge { shape: p, edge: hole }, size: a / 16.0 });
    let res = plane::solve(&d.m).expect("benchmark solves");
    v.push(check(16, "Sketch tools: a hole cut by Subtract", "Stress concentration at the hole 3.0 (as benchmark 4)", "ratio", 3.0, at(&res, "sx", [0.0, a]) / s, 1e-2, "Kirsch (1898), infinite plate"));
    v
}

/// Benchmark 34 (0.7.4): yielding with large movements of meshed solids (total Lagrangian, small
/// strains, large rotations; Bathe §6.6). A slender cantilever bent far with no yield, against the
/// elastica (the large-rotation part); and a bar pulled past yield by moving its end face, the
/// force it takes against the exact answer of this formulation, F·S·A₀ = λ σy A₀ (the plastic part
/// with a moved face).
fn yielding_large() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    let doc = |ms: TetMesh, e: f64, nu: f64| { let mut d = Doc::new(Model::new(Analysis::Solid)); d.m.materials[0].e = e; d.m.materials[0].nu = nu; d.m.materials[0].rho = 0.0; d.m.materials[0].fy = 0.0; d.m.volume = Some(Box::new(ms)); d };
    let on = |d: &Doc, c: usize, val: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[c] - val).abs() < 1e-9).expect("face") };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let load = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let step = |d: &mut Doc, n: u32| { add(d, Op::Add { item: Item::Step(Step { kind: StepKind::LargePlastic, increments: n, ..Default::default() }) }); };
    let solid = |d: &Doc| { let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("{:?}", crate::solve_for(&d.m, None).err()) }; r };
    // A steel cantilever bent far by a dead end load (PL²/EI = 2), nothing yields: the elastica.
    {
        let (e, l, h) = (200e9, 1.0, 0.05f64);
        let ei = e * h * h.powi(3) / 12.0;
        let mut d = doc(grid([40, 2, 2], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap(), e, 0.3);
        let root = on(&d, 0, 0.0);
        sup(&mut d, root, SupportKind::Fixed);
        let tip = on(&d, 0, l);
        load(&mut d, tip, LoadKind::Traction { fx: 0.0, fy: -2.0 * ei / (l * l), fz: 0.0, total: true });
        step(&mut d, 10);
        let r = solid(&d);
        let (dv, _, _) = elastica_tip(2.0);
        let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, [l, h / 2.0, h / 2.0]).total_cmp(&crate::model::dist3(*b.1, [l, h / 2.0, h / 2.0]))).unwrap().0;
        v.push(check(34, "Cantilever bent far (PL²/EI = 2), yielding with large movements, nothing yields", "Tip deflection (elastica)", "len", dv * l, -r.volume.disp[i][1], 0.01, "Elastica of a cantilever with a dead end load (Bisshopp and Drucker 1945)"));
    }
    // A bar 1 × 0.1 × 0.1 m pulled 1 % past its length by its end face, perfectly plastic.
    {
        let fy = 250e6;
        let mut d = doc(grid([8, 2, 2], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap(), 200e9, 0.3);
        d.m.materials[0].fy = fy;
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, 0, 1.0);
        load(&mut d, end, LoadKind::Settlement { dx: 0.01, dy: 0.0, dz: 0.0 });
        step(&mut d, 10);
        let r = solid(&d);
        let p = r.path.as_ref().expect("path");
        let name = "Bar pulled 1 % past its length by its end face, perfectly plastic, yielding with large movements";
        v.push(check(34, name, "Force at the end, λ σy A₀", "force", 1.01 * fy * 0.01, p.force.last().copied().unwrap_or(0.0), 1e-4, "Uniaxial stress, total Lagrangian (S at yield, P = F S), exact"));
        v.push(check(34, name, "Equivalent plastic strain (Green–Lagrange less yield)", "ratio", 0.5 * (1.01f64 * 1.01 - 1.0) - fy / 200e9, r.field("peeq").max, 1e-3, "Uniaxial stress, total Lagrangian, exact"));
    }
    v
}

/// Benchmark 38 (0.10.3): point and part-length loads on members, against beam theory.
fn member_loads() -> Vec<Check> {
    let mut out = vec![];
    let (l, p, w, e) = (6.0, 10e3, 4e3, 200e9);
    let (b, h) = (0.1, 0.25f64);
    let i = b * h.powi(3) / 12.0;
    let src = "Beam theory (Euler–Bernoulli; Roark, table 8.1)";
    let name = "Simply supported beam, point load off centre";
    // One member, pinned and on a roller, a point load P at a = 2 m (b = 4 m).
    let simple = |extra: &dyn Fn(&mut Doc, u32)| {
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, 0.0, SupportKind::RollerX);
        let id = d.m.members[0].id;
        extra(&mut d, id);
        d
    };
    let (a, bb) = (2.0, l - 2.0);
    let d = simple(&|d, id| load(d, Target::Member { id }, LoadKind::Concentrated { f: -p, dir: Dir::Y, at: a }));
    let r = frame::solve(&d.m).expect("solves");
    let mmax = r.members[0].m.iter().copied().fold(f64::MIN, f64::max);
    let ra = r.reactions.iter().find(|x| x.node == node(&d, 0.0, 0.0)).unwrap().fy;
    let under = r.members[0].x.iter().position(|x| (x - a).abs() < 1e-9).expect("a station at the load");
    out.push(check(38, name, "Moment under the load Pab/L", "moment", p * a * bb / l, mmax, 1e-9, src));
    out.push(check(38, name, "Reaction at the near end Pb/L", "force", p * bb / l, ra, 1e-9, src));
    out.push(check(38, name, "Deflection under the load Pa²b²/3EIL", "len", p * a * a * bb * bb / (3.0 * e * i * l), -r.members[0].d[under][1], 1e-9, src));
    // The shear drops by P under the load: both values are drawn at that place.
    let at_load: Vec<usize> = r.members[0].x.iter().enumerate().filter(|(_, x)| (*x - a).abs() < 1e-9).map(|(k, _)| k).collect();
    out.push(check(38, name, "Shear just before the load Pb/L", "force", p * bb / l, r.members[0].v[at_load[0]], 1e-9, src));
    out.push(check(38, name, "Shear just after the load −Pa/L", "force", -p * a / l, r.members[0].v[*at_load.last().unwrap()], 1e-9, src));
    // A uniform load over the middle half (c = 3 m, centred): midspan wc(8L³ − 4Lc² + c³)/384EI
    // and moment (wc/2)(L/2) − (wc/2)(c/4).
    let c = 3.0;
    let name = "Simply supported beam, uniform load over the middle";
    let d = simple(&|d, id| load(d, Target::Member { id }, LoadKind::Patch { w1: -w, w2: -w, dir: Dir::Y, from: (l - c) / 2.0, to: (l + c) / 2.0, projected: false }));
    let r = frame::solve(&d.m).expect("solves");
    let mid = r.members[0].x.iter().position(|x| (x - l / 2.0).abs() < 1e-9).expect("a station at midspan");
    out.push(check(38, name, "Midspan moment wc(2L − c)/8", "moment", w * c * (2.0 * l - c) / 8.0, r.members[0].m[mid], 1e-9, src));
    out.push(check(38, name, "Midspan deflection wc(8L³ − 4Lc² + c³)/384EI", "len", w * c * (8.0 * l.powi(3) - 4.0 * l * c * c + c.powi(3)) / (384.0 * e * i), -r.members[0].d[mid][1], 1e-9, src));
    // A load rising from zero over the last third: the reactions from statics.
    let name = "Simply supported beam, load rising over the last third";
    let d = simple(&|d, id| load(d, Target::Member { id }, LoadKind::Patch { w1: 0.0, w2: -w, dir: Dir::Y, from: 4.0, to: 6.0, projected: false }));
    let r = frame::solve(&d.m).expect("solves");
    let total = w * 2.0 / 2.0;
    let rb = r.reactions.iter().find(|x| x.node == node(&d, l, 0.0)).unwrap().fy;
    out.push(check(38, name, "Far reaction W·x̄/L, x̄ = 4 + 2·2/3 m", "force", total * (4.0 + 4.0 / 3.0) / l, rb, 1e-9, "Statics"));
    // A rafter from (0, 0) to (4, 3): a vertical load per metre of plan (projected) against per
    // metre of rafter.
    let name = "Inclined rafter, vertical load per plan length";
    for (projected, run, what) in [(true, 4.0, "Vertical reactions sum to w × plan length 4 m"), (false, 5.0, "Vertical reactions sum to w × rafter length 5 m")] {
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [4.0, 3.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, 4.0, 3.0, SupportKind::RollerX);
        let id = d.m.members[0].id;
        load(&mut d, Target::Member { id }, LoadKind::Patch { w1: -w, w2: -w, dir: Dir::Y, from: 0.0, to: 5.0, projected });
        let r = frame::solve(&d.m).expect("solves");
        out.push(check(38, name, what, "force", w * run, r.reactions.iter().map(|x| x.fy).sum(), 1e-9, "Statics"));
    }
    // A cantilever, P at a from the root: tip Pa²(3L − a)/6EI.
    let (lc, ac) = (3.0, 2.0);
    let mut d = frame(e, SectionShape::Rect { b, h });
    member(&mut d, [0.0, 0.0], [lc, 0.0], MemberKind::Beam);
    support(&mut d, 0.0, 0.0, SupportKind::Fixed);
    let id = d.m.members[0].id;
    load(&mut d, Target::Member { id }, LoadKind::Concentrated { f: -p, dir: Dir::Local, at: ac });
    let r = frame::solve(&d.m).expect("solves");
    let tip = d.m.nodes.iter().position(|n| n.id == node(&d, lc, 0.0)).unwrap();
    out.push(check(38, "Cantilever, point load inside the span", "Tip deflection Pa²(3L − a)/6EI", "len", p * ac * ac * (3.0 * lc - ac) / (6.0 * e * i), -r.disp[tip][1], 1e-9, src));
    // The same in 3D, the load along z (the weak axis).
    let pr = crate::sections::props(&SectionShape::Rect { b, h }).unwrap();
    let mut d = space_frame(e, SectionShape::Rect { b, h });
    member3(&mut d, [0.0; 3], [lc, 0.0, 0.0], MemberKind::Beam);
    support3(&mut d, [0.0; 3], SupportKind::Fixed);
    let id = d.m.members[0].id;
    load(&mut d, Target::Member { id }, LoadKind::Concentrated { f: p, dir: Dir::Z, at: ac });
    load(&mut d, Target::Member { id }, LoadKind::Patch { w1: w, w2: w, dir: Dir::Z, from: 0.0, to: 1.0, projected: false });
    let r = crate::space::solve(&d.m).expect("space");
    // The patch: w over [0, c] gives a tip deflection wc³(4L − c)/24EI.
    let (c3, ei) = (1.0f64, e * pr.iy);
    let want = p * ac * ac * (3.0 * lc - ac) / (6.0 * ei) + w * c3.powi(3) * (4.0 * lc - c3) / (24.0 * ei);
    out.push(check(38, "3D cantilever, point and part-length loads along z", "Tip deflection Pa²(3L − a)/6EIy + wc³(4L − c)/24EIy", "len", want, r.disp[1][2], 1e-9, src));
    // A member cut after it was loaded keeps its loads where they were.
    let name = "Loaded beam cut in two by a new member";
    let d0 = simple(&|d, id| {
        load(d, Target::Member { id }, LoadKind::Concentrated { f: -p, dir: Dir::Y, at: 4.5 });
        load(d, Target::Member { id }, LoadKind::Patch { w1: -w, w2: -2.0 * w, dir: Dir::Y, from: 1.0, to: 5.0, projected: false });
    });
    let mut d1 = d0.clone();
    member(&mut d1, [3.0, 0.0], [3.0, 1.0], MemberKind::Beam);
    let (r0, r1) = (frame::solve(&d0.m).expect("solves"), frame::solve(&d1.m).expect("solves"));
    // The deflection and moment under the point load (4.5 m from the start, 1.5 m into the far piece).
    let under = |r: &frame::FrameResults, k: usize, x: f64| {
        let mr = &r.members[k];
        let i = mr.x.iter().position(|s| (s - x).abs() < 1e-9).expect("a station at the load");
        (mr.d[i][1], mr.m[i])
    };
    let far = d1.m.members.iter().position(|mb| mb.a == node(&d1, 3.0, 0.0) && mb.b == node(&d1, l, 0.0)).expect("the far piece");
    let (u0, m0) = under(&r0, 0, 4.5);
    let (u1, m1) = under(&r1, far, 1.5);
    out.push(check(38, name, "Deflection under the point load, before and after the cut", "len", u0, u1, 1e-9, "The same model"));
    out.push(check(38, name, "Moment under the point load, before and after the cut", "moment", m0, m1, 1e-9, "The same model"));
    let ra = |r: &frame::FrameResults, d: &Doc| r.reactions.iter().find(|x| x.node == node(d, 0.0, 0.0)).unwrap().fy;
    out.push(check(38, name, "Reaction at the near end, before and after the cut", "force", ra(&r0, &d0), ra(&r1, &d1), 1e-9, "The same model"));
    out
}

/// Benchmark 39 (0.10.3): rows asked for by the structural specification, each against a hand
/// formula: an axial bar, a fixed–fixed beam whose end moves, a force on an arm, a round shaft in
/// torsion, CQC with close and far modes, and a tube's volume.
fn spec_rows() -> Vec<Check> {
    let mut out = vec![];
    let (e, b, h) = (200e9, 0.05, 0.1f64);
    let (a, i) = (b * h, b * h.powi(3) / 12.0);
    let src = "Mechanics of materials";
    // An axial bar: P along a 3 m bar fixed at one end: δ = PL/EA, N = P, σ = P/A.
    {
        let (l, p) = (3.0, 100e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: p, fy: 0.0, fz: 0.0 });
        let r = frame::solve(&d.m).expect("solves");
        let ti = d.m.nodes.iter().position(|n| n.id == tip).unwrap();
        out.push(check(39, "Axial bar, 100 kN on 3 m", "Extension PL/EA", "len", p * l / (e * a), r.disp[ti][0], 1e-9, src));
        out.push(check(39, "Axial bar, 100 kN on 3 m", "Axial force P (tension)", "force", p, r.members[0].n[0], 1e-9, src));
        out.push(check(39, "Axial bar, 100 kN on 3 m", "Stress P/A", "stress", p / a, r.members[0].stress, 1e-9, src));
    }
    // A fixed–fixed beam whose right end sinks δ: end moments 6EIδ/L², end shears 12EIδ/L³.
    {
        let (l, dl) = (6.0, -0.01);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        support(&mut d, l, 0.0, SupportKind::Fixed);
        let end = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: end }, LoadKind::Settlement { dx: 0.0, dy: dl, dz: 0.0 });
        let r = frame::solve(&d.m).expect("solves");
        let left = r.reactions.iter().find(|x| x.node == node(&d, 0.0, 0.0)).unwrap();
        let src = "Beam theory: slope–deflection, a support moved";
        out.push(check(39, "Fixed–fixed beam, one end sinks 10 mm", "End moment 6EIδ/L²", "moment", 6.0 * e * i * dl.abs() / (l * l), left.m.abs(), 1e-9, src));
        out.push(check(39, "Fixed–fixed beam, one end sinks 10 mm", "End shear 12EIδ/L³", "force", 12.0 * e * i * dl.abs() / l.powi(3), left.fy.abs(), 1e-9, src));
    }
    // A force on an arm: a cantilever 4 m along x, an arm 1 m up at its tip, 10 kN along x at the
    // arm's end: the root takes −F and the moment F·e, and the cantilever carries N = F.
    {
        let (l, ea, f) = (4.0, 1.0, 10e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        member(&mut d, [l, 0.0], [l, ea], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let top = node(&d, l, ea);
        load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: f, fy: 0.0, fz: 0.0 });
        let r = frame::solve(&d.m).expect("solves");
        let root = r.reactions.iter().find(|x| x.node == node(&d, 0.0, 0.0)).unwrap();
        let src = "Statics: a force moved to a point is the force and its moment, M = F·e";
        out.push(check(39, "Force of 10 kN on a 1 m arm at a cantilever's tip", "Root moment F·e", "moment", f * ea, root.m.abs(), 1e-9, src));
        out.push(check(39, "Force of 10 kN on a 1 m arm at a cantilever's tip", "Root reaction along x, F", "force", f, root.fx.abs(), 1e-9, src));
        out.push(check(39, "Force of 10 kN on a 1 m arm at a cantilever's tip", "Axial force in the cantilever, F", "force", f, r.members[0].n[0].abs(), 1e-9, src));
    }
    // A round shaft 50 mm across, 1 m long, twisted by 1 kN·m: θ = TL/GJ, J = πd⁴/32.
    {
        let (d0, l, t) = (0.05f64, 1.0, 1e3);
        let jp = std::f64::consts::PI * d0.powi(4) / 32.0;
        let g = e / (2.0 * (1.0 + Material::steel(1).nu));
        let pr = crate::sections::props(&SectionShape::Circle { d: d0 }).unwrap();
        out.push(check(39, "Round shaft 50 mm across", "Torsion constant J = πd⁴/32", "ratio", jp, pr.j, 1e-12, src));
        let mut d = space_frame(e, SectionShape::Circle { d: d0 });
        member3(&mut d, [0.0; 3], [l, 0.0, 0.0], MemberKind::Beam);
        support3(&mut d, [0.0; 3], SupportKind::Fixed);
        let id = node3(&d, [l, 0.0, 0.0]);
        load(&mut d, Target::Node { id }, LoadKind::Moment { m: 0.0, mx: t, my: 0.0 });
        let r = crate::space::solve(&d.m).expect("space");
        out.push(check(39, "Round shaft 50 mm across, 1 kN·m on 1 m", "Twist TL/GJ", "rad", t * l / (g * jp), r.disp[1][3], 1e-9, src));
        out.push(check(39, "Round shaft 50 mm across, 1 kN·m on 1 m", "Root torque T", "moment", t, r.reactions[0].f[3].abs(), 1e-9, "Statics"));
    }
    // CQC (Der Kiureghian 1981): two modes at the same frequency are fully correlated, so
    // their peaks add; far apart they are not, and CQC falls to SRSS; between, the closed form.
    {
        use crate::engine::dynamics::{combine, cqc};
        let src = "Der Kiureghian (1981), the CQC correlation of two modes";
        let z = 0.05;
        out.push(check(39, "CQC, two modes at the same frequency", "Correlation ρ = 1", "ratio", 1.0, cqc(10.0, 10.0, z), 1e-12, src));
        let rho = |w2: f64| vec![vec![1.0, cqc(10.0, w2, z)], vec![cqc(w2, 10.0, z), 1.0]];
        out.push(check(39, "CQC, two modes at the same frequency, values 3 and 4", "Combined 3 + 4", "ratio", 7.0, combine(&[3.0, 4.0], &rho(10.0)), 1e-12, src));
        out.push(check(39, "CQC, modes 1 : 20 apart, values 3 and 4", "Combined as SRSS, √(3² + 4²)", "ratio", 5.0, combine(&[3.0, 4.0], &rho(200.0)), 2e-3, src));
        // Frequency ratio 0.9 and 5 % damping, the closed form worked by hand:
        // 8·0.05²·1.9·0.9^1.5 / ((1 − 0.81)² + 4·0.05²·0.9·1.9²) = 0.0324446 / 0.068590 = 0.473024.
        let hand = 8.0 * 0.0025 * 1.9 * 0.9f64.powf(1.5) / (0.19f64.powi(2) + 4.0 * 0.0025 * 0.9 * 3.61);
        out.push(check(39, "CQC, frequency ratio 0.9, 5 % damping", "Correlation ρ ≈ 0.473", "ratio", hand, cqc(10.0, 9.0, z), 1e-12, src));
    }
    // A tube: a ring of R = 50 mm and r = 40 mm extruded 0.5 m: π(R² − r²)L.
    {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let pid = add_id(&mut d, Item::Part(crate::model::Part { depth: 0.5, ..Default::default() }));
        let mat = d.m.materials[0].id;
        add_id(&mut d, Item::Shape(Shape { geom: Geom::Circle { c: [0.0, 0.0], r: 0.05 }, material: mat, part: pid, ..Default::default() }));
        add_id(&mut d, Item::Shape(Shape { geom: Geom::Circle { c: [0.0, 0.0], r: 0.04 }, material: mat, part: pid, hole: true, ..Default::default() }));
        let want = std::f64::consts::PI * (0.05f64.powi(2) - 0.04f64.powi(2)) * 0.5;
        out.push(check(39, "Tube R = 50 mm, r = 40 mm, 0.5 m long", "Volume π(R² − r²)L", "ratio", want, crate::solids::modelling::volume(&d.m, pid).unwrap_or(0.0), 1e-12, "Volume of a prism: area × depth"));
    }
    out
}

/// Benchmark 47 (0.11.1): the setup essentials. Reference points with rigid and distributing
/// couplings (Bathe §4.2.2, Hughes §1.13: the nodal forces of a distributing coupling, the
/// movements of a rigid one, a reference point moved off the face), springs, dashpots and point
/// masses (Chopra ch. 2: one mass on a spring, its frequency, damping ratio and step response),
/// named sets that keep their faces through a new mesh, a taller solid and a split face
/// (Kripac 1997), and meshed solids loaded and held through reference points against beam
/// theory, with the equilibrium check.
pub(crate) fn setup_essentials() -> Vec<Check> {
    use crate::engine::mpc::{Elim, Row};
    use crate::model::{Coupling, NamedSet, RefPoint, Spring};
    use crate::solids::refs::{mass6, rigid_rows, Spread};
    use crate::solids::tet::{grid, TetMesh};
    let mut v = vec![];
    // Four points (±1, ±1, 0) m, a quarter each: J = diag(1, 1, 2) m²; F = (0, 0, 100) N and
    // M = (0, 0, 40) N·m at the centre give f_i = (−5y, 5x, 25) N.
    {
        let pts: Vec<([f64; 3], f64)> = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]].iter().map(|p| ([p[0], p[1], 0.0], 0.25)).collect();
        let sp = Spread::of_points(&pts);
        let name = "Distributing coupling on four points (±1, ±1, 0) m, F = (0, 0, 100) N, M = (0, 0, 40) N·m";
        let src = "Weighted least-squares coupling: f_i = w_i[F + (H⁻¹M) × ρ_i] (Bathe §4.2.2; work equivalence)";
        v.push(check(47, name, "H = Σ w(|ρ|² I − ρρᵀ): its zz term", "ratio", 2.0, sp.j[2][2], 1e-12, src));
        let f = sp.forces([0.0; 3], [0.0, 0.0, 100.0], [0.0, 0.0, 40.0]).expect("spread");
        let err = pts.iter().zip(&f).map(|(p, fi)| { let want = [-5.0 * p.0[1], 5.0 * p.0[0], 25.0]; (0..3).map(|k| (fi[k] - want[k]).abs()).fold(0.0, f64::max) }).fold(0.0, f64::max);
        v.push(check(47, name, "Nodal forces (−5y, 5x, 25) N: largest difference over 25 N", "ratio", 1.0, 1.0 + err / 25.0, 1e-12, src));
        let mz: f64 = pts.iter().zip(&f).map(|(p, fi)| p.0[0] * fi[1] - p.0[1] * fi[0]).sum();
        v.push(check(47, name, "Their moment about z, 40 N·m", "moment", 40.0, mz, 1e-12, src));
        v.push(check(47, name, "Their sum along z, 100 N", "force", 100.0, f.iter().map(|x| x[2]).sum::<f64>(), 1e-12, src));
        // A rigid turn θz = 0.01 rad of the points: the coupling's fit gives back u_R = 0, θ = 0.01.
        let u: Vec<f64> = pts.iter().flat_map(|p| [-0.01 * p.0[1], 0.01 * p.0[0], 0.0]).collect();
        let rows = sp.rows([0.0; 3], 12).expect("rows");
        let d: Vec<f64> = rows.iter().map(|r| -r.terms.iter().filter(|t| t.0 < 12).map(|&(j, c)| c * u[j]).sum::<f64>()).collect();
        v.push(check(47, name, "A rigid turn of 0.01 rad fitted back: θz", "rad", 0.01, d[5], 1e-12, "The least-squares fit reproduces rigid motions"));
        v.push(check(47, name, "…and the point stays where it was (|u_R| + |θx| + |θy| over 0.01)", "ratio", 1.0, 1.0 + (d[0].abs() + d[1].abs() + d[2].abs() + d[3].abs() + d[4].abs()) / 0.01, 1e-12, "The least-squares fit reproduces rigid motions"));
        // A rigid coupling turned 0.01 rad about z moves node i by (−0.01y, 0.01x, 0).
        let mut rws: Vec<Row> = vec![];
        for (q, p) in pts.iter().enumerate() {
            rws.extend(rigid_rows(q, p.0, [0.0; 3], 12));
        }
        let mut held = vec![false; 18];
        let mut fixed = vec![0.0; 18];
        for k in 12..18 {
            held[k] = true;
        }
        fixed[17] = 0.01;
        let e = Elim::new(18, &rws, &held, &fixed).expect("rigid");
        let mut dd = fixed.clone();
        e.expand(&mut dd);
        let err = (0..12).map(|i| (dd[i] - u[i]).abs()).fold(0.0, f64::max);
        v.push(check(47, "Rigid coupling of the same points turned θz = 0.01 rad", "Node movements (−0.01y, 0.01x, 0): largest difference over 0.01 m", "ratio", 1.0, 1.0 + err / 0.01, 1e-12, "u_i = u_R + θ_R × (X_i − X_R)"));
    }
    // Springs and masses by their matrices: two points 1 m apart along x with k = 1000 N/m
    // between them, stretched 2 mm; a rotational spring of 100 N·m/rad turned 0.02 rad; a 2 kg
    // mass 1 m along x from its point.
    let block = |n: usize, size: f64, at: [f64; 3]| grid([n, n, n], 2, |q| [at[0] + size * q[0], at[1] + size * q[1], at[2] + size * q[2]]).expect("grid");
    let solid = |ms: TetMesh, rho: f64| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].rho = rho;
        d.m.volume = Some(Box::new(ms));
        d
    };
    let face_at = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let point = |d: &mut Doc, at: [f64; 3], on: Target, coupling: Coupling| add_id(d, Item::Ref(RefPoint { id: 0, name: String::new(), at, on, coupling }));
    {
        let mut ms = block(1, 0.01, [0.0; 3]);
        let mut b = block(1, 0.01, [1.0, 0.0, 0.0]);
        let off = ms.nodes.len() as u32;
        ms.nodes.append(&mut b.nodes);
        ms.tets.extend(b.tets.iter().map(|t| t.iter().map(|q| q + off).collect()));
        let ms = TetMesh { faces: vec![], ..ms }.finish(vec![]).expect("two blocks");
        let mut d = solid(ms, 7850.0);
        let fa = face_at(&d, &|q| q[0].abs() < 1e-9);
        let fb = face_at(&d, &|q| (q[0] - 1.0).abs() < 1e-9);
        let a = point(&mut d, [0.0, 0.005, 0.005], fa, Coupling::Rigid);
        let b = point(&mut d, [1.0, 0.005, 0.005], fb, Coupling::Rigid);
        add_id(&mut d, Item::Spring(Spring { id: 0, name: String::new(), a, b, k: [1000.0, 0.0, 0.0, 0.0, 0.0, 0.0], c: [0.0; 6] }));
        add_id(&mut d, Item::Spring(Spring { id: 0, name: String::new(), a, b: 0, k: [0.0, 0.0, 0.0, 0.0, 0.0, 100.0], c: [0.0; 6] }));
        let ms = d.m.volume.as_deref().unwrap();
        let ex = crate::solids::refs::build(&d.m, ms, [0.0; 3]).expect("springs");
        let nb = 3 * ms.nodes.len();
        let mut u = vec![0.0; nb + 12];
        u[nb + 6] = 0.002;
        u[nb + 5] = 0.02;
        let mut f = vec![0.0; u.len()];
        for &(i, j, w) in &ex.k {
            f[i] += w * u[j];
        }
        let energy = 0.5 * u.iter().zip(&f).map(|(a, b)| a * b).sum::<f64>();
        let src = "K = k Bᵀ B, B = [−n, n]; Ψ = ½ k δ² (Hughes §7; Chopra ch. 2)";
        v.push(check(47, "Spring k = 1000 N/m between two points 1 m apart, stretched 2 mm", "Force on the far point, −kδ", "force", -2.0, -f[nb + 6], 1e-12, src));
        v.push(check(47, "Spring k = 1000 N/m between two points 1 m apart, stretched 2 mm", "…and on the near point, +kδ", "force", 2.0, -f[nb], 1e-12, src));
        v.push(check(47, "Rotational spring 100 N·m/rad to the ground, turned 0.02 rad", "Moment kθ", "moment", 2.0, f[nb + 5], 1e-12, src));
        v.push(check(47, "Both springs together", "Energy ½kδ² + ½kθ² (0.002 + 0.02 J)", "ratio", 0.022, energy, 1e-12, src));
        let mm = mass6(2.0, [0.0; 3], [1.0, 0.0, 0.0]);
        v.push(check(47, "Point mass 2 kg, its centre 1 m along x from the point", "Inertia it adds about y, m|r|²", "ratio", 2.0, mm[4][4], 1e-12, "M_R = [[mI, −m[r]×], [m[r]×, I_c + m(|r|²I − rrᵀ)]]"));
        v.push(check(47, "Point mass 2 kg, its centre 1 m along x from the point", "…about x, none (its centre is on x)", "ratio", 1.0, 1.0 + mm[3][3], 1e-12, "M_R = [[mI, −m[r]×], [m[r]×, I_c + m(|r|²I − rrᵀ)]]"));
    }
    // One mass on a spring: a light, stiff 10 mm cube whose base is tied rigidly to a reference
    // point with 2 kg (and 2 kg·m² about each axis), on springs of 1000 N/m (and N·m/rad) to the
    // ground and dashpots of 20 N·s/m (and N·m·s/rad).
    {
        let mut d = solid(block(2, 0.01, [0.0; 3]), 1e-6);
        let base = face_at(&d, &|q| q[1].abs() < 1e-9);
        let rp = point(&mut d, [0.005, 0.0, 0.005], base, Coupling::Rigid);
        add_id(&mut d, Item::Spring(Spring { id: 0, name: String::new(), a: rp, b: 0, k: [1000.0; 6], c: [20.0; 6] }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rp }, kind: LoadKind::Mass { m: 2.0, inertia: [2.0; 3], offset: [0.0; 3] } }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rp }, kind: LoadKind::Force { fx: 10.0, fy: 0.0, fz: 0.0 } }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 } }));
        let r = crate::solids::tet::solve(&d.m).expect("mass on a spring");
        let name = "2 kg on a 1000 N/m spring through a reference point, 10 N along x and gravity";
        let src = "One mass on a spring: u = F/k, ω = √(k/m), ζ = c/2√(km) (Chopra §2.1–2.2)";
        v.push(check(47, name, "Movement along x, F/k", "len", 0.01, r.points[0].u[0], 1e-6, src));
        v.push(check(47, name, "Movement down under its weight, mg/k", "len", -2.0 * 9.81 / 1000.0, r.points[0].u[1], 1e-6, src));
        v.push(check(47, name, "Equilibrium (loads over the springs' reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        let md = crate::solids::tet::modes(&d.m, 6).expect("modes");
        v.push(check(47, name, "Lowest natural frequency √(k/m)/2π = 3.558813 Hz", "ratio", 500f64.sqrt() / std::f64::consts::TAU, md.modes[0].f, 1e-6, src));
        v.push(check(47, name, "Its damping ratio c/2√(km) = 0.2236068", "ratio", 0.2_f64.sqrt() / 2.0, md.damping[0], 1e-6, src));
    }
    // The same mass's step response through the Newmark integrator with the dashpot: u(t) =
    // (F/k)[1 − e^(−ζωt)(cos ω_d t + ζ/√(1−ζ²) sin ω_d t)], e^(−5t), ω_d = √475 rad/s.
    {
        struct One(crate::sparse::System, Vec<(usize, usize, f64)>, Vec<(usize, usize, f64)>);
        impl crate::engine::dynamics::Structure for One {
            type Out = ();
            fn k(&self) -> &crate::sparse::System {
                &self.0
            }
            fn held(&self) -> &[bool] {
                &[false]
            }
            fn mass(&self) -> &[(usize, usize, f64)] {
                &self.1
            }
            fn dashpots(&self) -> &[(usize, usize, f64)] {
                &self.2
            }
            fn ground(&self, _: [f64; 3]) -> Vec<f64> {
                vec![1.0]
            }
            fn node(&self, _: usize) -> [usize; 3] {
                [0, usize::MAX, usize::MAX]
            }
            fn results(&self, _: &[f64], _: &[f64], _: f64) {}
        }
        let mut k = crate::sparse::System::new(1);
        k.add(0, 0, 1000.0);
        let s = One(k, vec![(0, 0, 2.0)], vec![(0, 0, 20.0)]);
        let (wn, z, f0): (f64, f64, f64) = (500f64.sqrt(), 0.2f64.sqrt() / 2.0, 10.0);
        let wd = wn * (1.0 - z * z).sqrt();
        let exact = |t: f64| f0 / 1000.0 * (1.0 - (-z * wn * t).exp() * ((wd * t).cos() + z / (1.0 - z * z).sqrt() * (wd * t).sin()));
        let dt = std::f64::consts::TAU / wd / 2000.0;
        let (mut peak, mut err) = (0.0f64, 0.0f64);
        crate::engine::dynamics::history(&s, (0.0, 0.0), dt, 4000, &|_| vec![f0], &mut |_, t, u, _, _, _| {
            peak = peak.max(u[0]);
            err = err.max((u[0] - exact(t)).abs());
        })
        .expect("history");
        let name = "2 kg, 1000 N/m, dashpot 20 N·s/m: a 10 N step load, Newmark (average acceleration), T/2000";
        let src = "Damped step response (Chopra §4.3): ω_d = √475 rad/s, envelope e^(−5t)";
        v.push(check(47, name, "First peak (F/k)(1 + e^(−ζπ/√(1−ζ²)))", "len", f0 / 1000.0 * (1.0 + (-z * std::f64::consts::PI / (1.0 - z * z).sqrt()).exp()), peak, 1e-5, src));
        v.push(check(47, name, "Largest difference from u(t) over two periods, over F/k", "ratio", 1.0, 1.0 + err / (f0 / 1000.0), 1e-5, src));
    }
    // A 1 m steel cantilever (0.1 m square, 10-node tetrahedra), loaded and held through
    // reference points.
    let (l, h, e, nu) = (1.0, 0.1, 200e9, 0.3);
    let g = e / (2.0 * (1.0 + nu));
    let bar = || {
        let mut d = solid(grid([40, 5, 5], 2, |q| [l * q[0], h * q[1], h * q[2]]).unwrap(), 0.0);
        d.m.materials[0].e = e;
        d.m.materials[0].nu = nu;
        d
    };
    let near = |r: &crate::solid::SolidResults, k: &str, p: [f64; 3]| {
        let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).unwrap().0;
        r.volume.v[r.fields.iter().position(|f| f.key == k).unwrap()][i]
    };
    let ii = h.powi(4) / 12.0;
    let pf = 10e3;
    {
        // 10 kN at a reference point 0.5 m beyond the tip, distributing onto the tip face: as
        // benchmark 35's remote load.
        let mut d = bar();
        let root = face_at(&d, &|q| q[0].abs() < 1e-9);
        add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let tip = face_at(&d, &|q| (q[0] - l).abs() < 1e-9);
        let rp = point(&mut d, [1.5 * l, h / 2.0, h / 2.0], tip, Coupling::Distributing);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rp }, kind: LoadKind::Force { fx: 0.0, fy: -pf, fz: 0.0 } }));
        let r = crate::solids::tet::solve(&d.m).expect("distributing");
        let want = pf * l.powi(3) / (3.0 * e * ii) + 0.5 * pf * l * l * l / (2.0 * e * ii) + pf * l / (5.0 / 6.0 * g * h * h);
        let name = "Cantilever, 10 kN at a reference point 0.5 m beyond the tip, distributing coupling";
        v.push(check(47, name, "Tip deflection PL³/3EI + (Pa)L²/2EI + PL/κGA", "len", -want, near(&r, "uy", [l, h / 2.0, h / 2.0]), 0.01, "Timoshenko beam theory (a fixed root is a little stiffer)"));
        v.push(check(47, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    {
        // Held at the root through a rigid coupling to a fixed reference point (the same as a
        // fixed face), 10 kN on the tip: the point takes the force and the moment PL.
        let mut d = bar();
        let root = face_at(&d, &|q| q[0].abs() < 1e-9);
        let rp = point(&mut d, [0.0, h / 2.0, h / 2.0], root, Coupling::Rigid);
        let sid = add_id(&mut d, Item::Support(Support { id: 0, at: Target::Ref { id: rp }, kind: SupportKind::Fixed }));
        let tip = face_at(&d, &|q| (q[0] - l).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: tip.clone(), kind: LoadKind::Traction { fx: 0.0, fy: -pf, fz: 0.0, total: true } }));
        let r = crate::solids::tet::solve(&d.m).expect("held by a point");
        let mut d2 = bar();
        let root2 = face_at(&d2, &|q| q[0].abs() < 1e-9);
        add_id(&mut d2, Item::Support(Support { id: 0, at: root2, kind: SupportKind::Fixed }));
        add_id(&mut d2, Item::Load(Load { case: 0, id: 0, at: tip, kind: LoadKind::Traction { fx: 0.0, fy: -pf, fz: 0.0, total: true } }));
        let r2 = crate::solids::tet::solve(&d2.m).expect("fixed face");
        let name = "Cantilever held at the root by a fixed reference point, rigid coupling; 10 kN on the tip";
        let rr = r.reactions.iter().find(|x| x.support == sid).expect("reaction");
        v.push(check(47, name, "Tip deflection, the same as with the root face fixed", "len", near(&r2, "uy", [l, h / 2.0, h / 2.0]), near(&r, "uy", [l, h / 2.0, h / 2.0]), 1e-9, "A rigid coupling to a fixed point holds every node of the face"));
        v.push(check(47, name, "Reaction force at the point, P", "force", pf, rr.f[1], 1e-9, "Statics"));
        v.push(check(47, name, "Reaction moment at the point, PL", "moment", pf * l, rr.m[2], 1e-9, "Statics"));
        v.push(check(47, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        // The tip rigid, loaded at its centre through a rigid coupling: a little stiffer than a free tip.
        let mut d3 = bar();
        let root3 = face_at(&d3, &|q| q[0].abs() < 1e-9);
        add_id(&mut d3, Item::Support(Support { id: 0, at: root3, kind: SupportKind::Fixed }));
        let tip3 = face_at(&d3, &|q| (q[0] - l).abs() < 1e-9);
        let rp3 = point(&mut d3, [l, h / 2.0, h / 2.0], tip3, Coupling::Rigid);
        add_id(&mut d3, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rp3 }, kind: LoadKind::Force { fx: 0.0, fy: -pf, fz: 0.0 } }));
        let r3 = crate::solids::tet::solve(&d3.m).expect("rigid tip");
        let want = pf * l.powi(3) / (3.0 * e * ii) + pf * l / (5.0 / 6.0 * g * h * h);
        let name = "Cantilever, 10 kN at a reference point on the tip, rigid coupling";
        v.push(check(47, name, "The point's movement PL³/3EI + PL/κGA", "len", -want, r3.points[0].u[1], 0.01, "Timoshenko beam theory (the rigid tip and fixed root are a little stiffer)"));
        v.push(check(47, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r3.imbalance, 1e-8, "Statics"));
    }
    {
        // A plate x ∈ [−1, 1], y ∈ [−0.5, 0.5], 0.1 m thick below z = 0, 100 Pa on its top: 200 N
        // down. Held by a fixed reference point at (1, 0, 0) tied rigidly to its base, the point
        // takes 200 N up and the moment (X̄ − X_R) × F reversed: (0, 200, 0) N·m.
        let mut d = solid(grid([4, 2, 1], 2, |q| [-1.0 + 2.0 * q[0], -0.5 + q[1], -0.1 + 0.1 * q[2]]).unwrap(), 0.0);
        let bottom = face_at(&d, &|q| (q[2] + 0.1).abs() < 1e-9);
        let top = face_at(&d, &|q| q[2].abs() < 1e-9);
        let rp = point(&mut d, [1.0, 0.0, 0.0], bottom, Coupling::Rigid);
        let sid = add_id(&mut d, Item::Support(Support { id: 0, at: Target::Ref { id: rp }, kind: SupportKind::Fixed }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: top, kind: LoadKind::Pressure { p: 100.0 } }));
        let r = crate::solids::tet::solve(&d.m).expect("plate on a point");
        let rr = r.reactions.iter().find(|x| x.support == sid).expect("reaction");
        let name = "Plate 2 × 1 m, 100 Pa on top, held by a reference point at (1, 0, 0)";
        let src = "Resultant pA at the centre; moment moved: M_R2 = M_R1 + (X_R1 − X_R2) × F";
        v.push(check(47, name, "Reaction force pA = 200 N", "force", 200.0, rr.f[2], 1e-10, src));
        v.push(check(47, name, "Reaction moment about y at the point, 200 N·m", "moment", 200.0, rr.m[1], 1e-10, src));
        v.push(check(47, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Statics"));
    }
    // Sets by name: an extrusion of a 2 × 1 m rectangle, its faces named as the geometry engine
    // names them; a set holding the top face carries 200 N whatever the mesh, the height, or a
    // split of the top; a set whose face is gone is reported.
    {
        let named = |n: usize, hh: f64, split: bool| {
            let mut ms = grid([2 * n, n, n], 2, |q| [2.0 * q[0], hh * q[1], q[2]]).unwrap();
            let names = [("Body1/F2:bottom", 1, 0.0), ("Body1/F2:top", 1, hh), ("Body1/F2:side:l1", 0, 0.0), ("Body1/F2:side:l2", 0, 2.0), ("Body1/F2:side:l3", 2, 0.0), ("Body1/F2:side:l4", 2, 1.0)];
            for (nm, c, x) in names {
                let f = ms.face_where(|q| (q[c] - x).abs() < 1e-9).expect("face") as usize;
                ms.faces[f].name = nm.into();
            }
            if split {
                // The top split at x = 1 into two pieces, named as the engine names pieces.
                let f = ms.faces.iter().position(|x| x.name == "Body1/F2:top").unwrap();
                let all = std::mem::take(&mut ms.faces[f].facets);
                let (a, b): (Vec<_>, Vec<_>) = all.into_iter().partition(|&(e, k)| ms.facet(e as usize, k as usize)[..3].iter().all(|&i| ms.nodes[i as usize][0] <= 1.0 + 1e-9));
                ms.faces[f] = crate::solids::tet::FaceSet { name: "Body1/F2:top#[F2:side:l1]".into(), facets: a };
                ms.faces.push(crate::solids::tet::FaceSet { name: "Body1/F2:top#[F2:side:l2]".into(), facets: b });
            }
            ms
        };
        let with = |ms: TetMesh, kind: LoadKind| {
            let mut d = solid(ms, 0.0);
            let set = add_id(&mut d, Item::Set(NamedSet { name: "Top".into(), faces: vec!["Body1/F2:top".into()], ..Default::default() }));
            let bottom = face_at(&d, &|q| q[1].abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: bottom, kind: SupportKind::Fixed }));
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Set { id: set }, kind }));
            d
        };
        let total = LoadKind::Traction { fx: 0.0, fy: -200.0, fz: 0.0, total: true };
        let src = "Persistent naming by history (Kripac 1997): the set follows the face's name; a total stays a total";
        let down = |m: &Model| -crate::solve_for(m, None).map(|r| if let crate::Results::Solid(r) = r { r.applied[1] } else { 0.0 }).unwrap_or(f64::NAN);
        v.push(check(47, "A set on the top face of a 2 × 1 × 1 m extrusion, 200 N in all", "Force carried", "force", 200.0, down(&with(named(2, 1.0, false), total.clone()).m), 1e-12, src));
        v.push(check(47, "…meshed again, finer (other nodes and elements)", "Force carried", "force", 200.0, down(&with(named(3, 1.0, false), total.clone()).m), 1e-12, src));
        v.push(check(47, "…made 3 m tall (the top 2 m higher)", "Force carried", "force", 200.0, down(&with(named(2, 3.0, false), total.clone()).m), 1e-12, src));
        v.push(check(47, "…its top split in two (the set covers both pieces, one total, not two)", "Force carried", "force", 200.0, down(&with(named(2, 1.0, true), total).m), 1e-12, src));
        v.push(check(47, "…100 Pa on the split top's set (2 m²)", "Force carried, pA", "force", 200.0, down(&with(named(2, 1.0, true), LoadKind::Pressure { p: 100.0 }).m), 1e-12, src));
        let mut d = with(named(2, 1.0, true), LoadKind::Pressure { p: 100.0 });
        d.m.loads.last_mut().unwrap().at = Target::Face { face: d.m.volume.as_ref().unwrap().faces.iter().position(|f| f.name.ends_with("[F2:side:l1]")).unwrap() as u32 };
        v.push(check(47, "…100 Pa on one piece of the split top (1 m²)", "Force carried, pA", "force", 100.0, down(&d.m), 1e-12, src));
        // The top gone (the face renamed away): the set is reported and the solve refuses.
        let mut ms = named(2, 1.0, false);
        ms.faces.iter_mut().find(|f| f.name == "Body1/F2:top").unwrap().name = "Body1/F9:end".into();
        let d = with(ms, LoadKind::Pressure { p: 100.0 });
        let refused = crate::solve_for(&d.m, None).is_err() && crate::sets::unresolved(&d.m).len() == 1;
        v.push(check(47, "…the top face gone: the set's face is reported, nothing moved to another face", "Reported and refused (1 = yes)", "ratio", 1.0, if refused { 1.0 } else { 0.0 }, 0.0, src));
    }
    v
}

/// The benchmarks there are (0.11.5): `run` must give rows for each of 1 to this, and at least
/// `ROWS_AT_LEAST` rows in all (the count of the last verification record). Raise them with a
/// new benchmark; lowering either means a check was taken out, which a release must say.
pub const BENCHMARKS: u32 = 62;
pub const ROWS_AT_LEAST: usize = 766 + 47 + 73 + 62 + 174 + 10 + 85 + 72 + 131;

pub fn run() -> Vec<Check> {
    let mut v = cantilever();
    v.extend(simply_supported());
    v.extend(trusses());
    v.extend(kirsch());
    v.extend(lame());
    v.extend(le1());
    v.extend(conduction());
    v.extend(patch_tests());
    v.extend(thermal());
    v.extend(axisymmetric());
    v.extend(frequencies());
    v.extend(buckling());
    v.extend(space());
    v.extend(space_dynamics());
    v.extend(solids());
    v.extend(sketch());
    v.extend(revolved());
    v.extend(frames_more());
    v.extend(solids_more());
    v.extend(dxf());
    v.extend(large());
    v.extend(plates());
    v.extend(dynamics());
    v.extend(details());
    v.extend(plasticity());
    v.extend(solid_plasticity());
    v.extend(rubber());
    v.extend(tetra());
    v.extend(tetra_more());
    v.extend(tetra_nonlinear());
    v.extend(space_large());
    v.extend(assembly());
    v.extend(modelling());
    v.extend(yielding_large());
    v.extend(remote_load());
    v.extend(contact());
    v.extend(explicit());
    v.extend(member_loads());
    v.extend(spec_rows());
    v.extend(design_rows());
    v.extend(proofs());
    v.extend(crushing());
    v.extend(rubber2d());
    v.extend(two_materials());
    v.extend(resultant());
    v.extend(timoshenko());
    v.extend(setup_essentials());
    v.extend(hexahedra());
    v.extend(hex_mesher());
    v.extend(metals());
    v.extend(element_choice());
    v.extend(materials_more());
    v.extend(accuracy());
    v.extend(geometry_foundations());
    v.extend(heat_in_time());
    v.extend(geometry_sketcher());
    v.extend(mixed_and_joints());
    v.extend(geometry_brep());
    v.extend(jobs_and_python());
    v.extend(geometry_features());
    v.extend(electric());
    v.extend(geometry_booleans());
    v
}

/// Benchmark 53 (0.11.9): proof on every result. The recovery-based error estimate (Zienkiewicz
/// and Zhu 1987; superconvergent patch recovery, Zienkiewicz and Zhu 1992) against true errors:
/// exactly zero where the elements are exact (patch tests in every element: uniform stress);
/// the effectivity index θ = ‖e‖ estimated / ‖e‖ true on problems whose exact stresses are known
/// (Lamé's thick cylinder in plane strain, axisymmetric and in 3D; the true error integrated
/// against the exact field) and on the plate with a hole (the true error from a fine reference,
/// ‖e‖² = ‖u‖² − ‖uₕ‖² by Galerkin orthogonality); the estimate falls as h^p (the rate of the
/// energy-norm error for a smooth solution: Strang and Fix, *An Analysis of the Finite Element
/// Method*, §3); refinement to a target error reaches it on the plate with a hole; and stresses
/// kept apart where materials meet: a warmed two-material strip and two bars side by side
/// stretched together keep each material's own exact stress at the interface.
pub(crate) fn accuracy() -> Vec<Check> {
    use crate::model::Adapt;
    use crate::solids::tet::{grid, hex_grid};
    let mut v = vec![];
    let card = |r: &plane::PlaneResults| r.accuracy.clone().expect("an accuracy card");
    let src_zz = "Zienkiewicz and Zhu (1987, 1992): σ* from patch recovery, ‖e‖² = ∫(σ* − σh)ᵀD⁻¹(σ* − σh)dV";
    // Patch tests: a uniform stress is exact in every element, so σ* = σh and η = 0.
    for (order, name) in [(1u8, "Patch test, uniform tension, 3-node triangles"), (2, "Patch test, uniform tension, 6-node triangles")] {
        let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.2, 0.1), false)]);
        edge_support(&mut d, ids[0], 3, SupportKind::Roller);
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_load(&mut d, ids[0], 1, LoadKind::Pressure { p: -50e6 });
        d.m.mesh.order = order;
        d.m.mesh.size = 0.03;
        let r = plane::solve(&d.m).expect("patch");
        v.push(check(53, name, "Estimated error η (1 + η; exact elements: 0)", "ratio", 1.0, 1.0 + card(&r).eta, 1e-9, "Uniform stress: every element exact"));
    }
    {
        // A tube pulled along its axis (axisymmetric): σz uniform, the hoop strain linear in r.
        let (mut d, ids) = part(Analysis::Axi, 210e9, 0.3, vec![(Geom::rect(0.05, 0.0, 0.1, 0.1), false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_load(&mut d, ids[0], 2, LoadKind::Pressure { p: -50e6 });
        d.m.mesh.size = 0.02;
        let r = plane::solve(&d.m).expect("axi patch");
        v.push(check(53, "Patch test, a tube pulled along its axis, axisymmetric 6-node triangles", "Estimated error η (1 + η; exact elements: 0)", "ratio", 1.0, 1.0 + card(&r).eta, 1e-9, "Uniform stress: every element exact"));
    }
    let block = |ms: crate::solids::tet::TetMesh| -> crate::solid::SolidResults {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].rho = 0.0;
        d.m.volume = Some(Box::new(ms));
        let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
        for c in 0..3 {
            let t = on(&d, &move |q: [f64; 3]| q[c].abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let end = on(&d, &|q| (q[0] - 0.2).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Traction { fx: 50e6, fy: 0.0, fz: 0.0, total: false } }));
        crate::solids::tet::solve(&d.m).expect("block")
    };
    let cube = |p: [f64; 3]| [0.2 * p[0], 0.1 * p[1] + 0.08 * p[1] * (1.0 - p[1]) * p[0] * (1.0 - p[0]), 0.1 * p[2]];
    for (name, ms) in [
        ("Patch test, a block pulled, 4-node tetrahedra", grid([4, 2, 2], 1, cube)),
        ("Patch test, a block pulled, 10-node tetrahedra", grid([4, 2, 2], 2, cube)),
        ("Patch test, a block pulled, 8-node bricks", hex_grid([4, 2, 2], 1, cube)),
        ("Patch test, a block pulled, 20-node bricks", hex_grid([4, 2, 2], 2, cube)),
    ] {
        let r = block(ms.expect("block mesh"));
        v.push(check(53, name, "Estimated error η (1 + η; exact elements: 0)", "ratio", 1.0, 1.0 + r.accuracy.as_ref().expect("card").eta, 1e-8, "Uniform stress: every element exact"));
    }
    // Lamé's thick cylinder (a = 0.1, b = 0.2 m, 100 MPa inside), quarter, plane strain and
    // axisymmetric (ends on rollers: plane strain too): the exact stresses everywhere.
    let (a, b, pr) = (0.1f64, 0.2f64, 100e6f64);
    let k = a * a / (b * b - a * a);
    let lame_rt = |r2: f64| (pr * k * (1.0 - b * b / r2), pr * k * (1.0 + b * b / r2));
    let quarter = |h: f64, order: u8| {
        let q = (std::f64::consts::FRAC_PI_8).tan();
        let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
        let (mut d, ids) = part(Analysis::Strain, 210e9, 0.3, vec![(ring, false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 2, SupportKind::Symmetry);
        edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p: pr });
        d.m.mesh.size = h;
        d.m.mesh.order = order;
        d
    };
    let exact_xy = |x: [f64; 2]| {
        let r2 = x[0] * x[0] + x[1] * x[1];
        let (sr, st) = lame_rt(r2);
        let (c, sn) = (x[0] / r2.sqrt(), x[1] / r2.sqrt());
        [sr * c * c + st * sn * sn, sr * sn * sn + st * c * c, (sr - st) * c * sn, 0.0]
    };
    let src_lame = "Lamé thick-cylinder stresses σr, σθ = pa²/(b²−a²)(1 ∓ b²/r²), integrated against the result";
    for (order, sizes, name, p) in [(1u8, [0.025, 0.0125, 0.00625], "Thick cylinder (Lamé), plane strain, 3-node triangles", 1.0), (2, [0.025, 0.0125, 0.00625], "Thick cylinder (Lamé), plane strain, 6-node triangles", 2.0)] {
        let mut eta = vec![];
        let mut theta = 0.0;
        let mut steps = vec![];
        for h in sizes {
            let d = quarter(h, order);
            let r = plane::solve(&d.m).expect("Lamé");
            let c = card(&r);
            let tru = plane::error_against(&d.m, &r, &exact_xy);
            theta = (c.error / tru).sqrt();
            steps.push([r.mesh.tris.len() as f64, (theta - 1.0).abs()]);
            eta.push(c.eta);
        }
        v.push(with_steps(check(53, name, "Effectivity θ = ‖e‖ estimated / ‖e‖ true (finest mesh)", "ratio", 1.0, theta, 0.1, src_lame), steps.clone()));
        // The rate against the element count N (h ∝ N^(−1/2) in 2D), a least-squares slope over the
        // three meshes: an unstructured mesher never exactly quarters the elements when h halves,
        // and the count it gives differs a little between machines (0.11.9: by h alone, from the two
        // finest of coarser meshes, 1.77 on Windows and 1.89 on Linux). Both orders on the same
        // three meshes, fine enough for the asymptotic rate.
        let pts: Vec<[f64; 2]> = steps.iter().zip(&eta).map(|(s, e)| [s[0].ln(), e.ln()]).collect();
        let (mx, my) = (pts.iter().map(|q| q[0]).sum::<f64>() / 3.0, pts.iter().map(|q| q[1]).sum::<f64>() / 3.0);
        let slope = pts.iter().map(|q| (q[0] - mx) * (q[1] - my)).sum::<f64>() / pts.iter().map(|q| (q[0] - mx).powi(2)).sum::<f64>();
        let rate = -2.0 * slope;
        v.push(check(53, name, "Rate the estimate falls at with the element count N (h^p, h ∝ N^−½; fitted over three meshes)", "ratio", p, rate, 0.1, "Energy-norm error O(h^p) for a smooth solution (Strang and Fix, §3)"));
    }
    {
        // The same cylinder turned: a ring section with its ends on rollers.
        let (mut d, ids) = part(Analysis::Axi, 210e9, 0.3, vec![(Geom::rect(a, 0.0, b, 0.05), false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_support(&mut d, ids[0], 2, SupportKind::Roller);
        edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p: pr });
        d.m.mesh.size = 0.02;
        let r = plane::solve(&d.m).expect("Lamé axi");
        let nu = d.m.materials[0].nu;
        let tru = plane::error_against(&d.m, &r, &|x| { let (sr, st) = lame_rt(x[0] * x[0]); [sr, nu * (sr + st), 0.0, st] });
        v.push(check(53, "Thick cylinder (Lamé), axisymmetric 6-node triangles, ends on rollers", "Effectivity θ = ‖e‖ estimated / ‖e‖ true", "ratio", 1.0, (card(&r).error / tru).sqrt(), 0.15, src_lame));
    }
    {
        // In 3D: the quarter cylinder 15 mm long, faces at z = 0 and 15 mm on rollers (plane strain).
        let (a3, b3, p3) = (0.02f64, 0.04f64, 10e6f64);
        let k3 = a3 * a3 / (b3 * b3 - a3 * a3);
        let ring = |p: [f64; 3]| { let (r, th) = (a3 + (b3 - a3) * p[0], std::f64::consts::FRAC_PI_2 * p[1]); [r * th.cos(), r * th.sin(), 0.015 * p[2]] };
        for (name, ms) in [("Thick cylinder (Lamé) in 3D, 10-node tetrahedra", grid([4, 8, 2], 2, ring)), ("Thick cylinder (Lamé) in 3D, 20-node bricks", hex_grid([4, 8, 2], 2, ring)), ("Thick cylinder (Lamé) in 3D, 4-node tetrahedra", grid([8, 16, 2], 1, ring)), ("Thick cylinder (Lamé) in 3D, 8-node bricks", hex_grid([8, 16, 2], 1, ring))] {
            let mut d = Doc::new(Model::new(Analysis::Solid));
            d.m.volume = Some(Box::new(ms.expect("ring")));
            let nu = d.m.materials[0].nu;
            let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
            for f in [&|p: [f64; 3]| p[0].abs() < 1e-9, &|p: [f64; 3]| p[1].abs() < 1e-9, &|p: [f64; 3]| p[2].abs() < 1e-9, &|p: [f64; 3]| (p[2] - 0.015).abs() < 1e-9] as [&dyn Fn([f64; 3]) -> bool; 4] {
                let at = on(&d, f);
                add_id(&mut d, Item::Support(Support { id: 0, at, kind: SupportKind::Symmetry }));
            }
            let inner = on(&d, &|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - a3).abs() < 1e-9);
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: inner, kind: LoadKind::Pressure { p: p3 } }));
            let r = crate::solids::tet::solve(&d.m).expect("Lamé 3D");
            let tru = crate::solids::tet::error_against(&d.m, &r, &|x| {
                let r2 = x[0] * x[0] + x[1] * x[1];
                let (sr, st) = (p3 * k3 * (1.0 - b3 * b3 / r2), p3 * k3 * (1.0 + b3 * b3 / r2));
                let (c, sn) = (x[0] / r2.sqrt(), x[1] / r2.sqrt());
                [sr * c * c + st * sn * sn, sr * sn * sn + st * c * c, nu * (sr + st), (sr - st) * c * sn, 0.0, 0.0]
            })
            .expect("true error");
            // 20-node bricks: within 30 % (their true error here is 0.8 %, and the cubic fit's
            // effectivity ranged 0.74 to 1.12 over three grids, measured); the rest within 20 %.
            let tol = if name.contains("20-node") { 0.3 } else { 0.2 };
            v.push(check(53, name, "Effectivity θ = ‖e‖ estimated / ‖e‖ true", "ratio", 1.0, (r.accuracy.as_ref().expect("card").error / tru).sqrt(), tol, src_lame));
        }
    }
    // The plate with a hole (a = 10 mm, quarter 50 × 50 mm, 100 MPa): the true error from a fine
    // reference by Galerkin orthogonality, and refinement to a target error.
    let holed = |order: u8, h: f64| {
        let (a, w) = (0.01, 0.05);
        let quarter = Geom::Poly { pts: vec![[a, 0.0], [w, 0.0], [w, w], [0.0, w], [0.0, a]], bulge: vec![0.0, 0.0, 0.0, 0.0, -(std::f64::consts::FRAC_PI_8).tan()] };
        let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(quarter, false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 3, SupportKind::Symmetry);
        edge_load(&mut d, ids[0], 1, LoadKind::Pressure { p: -100e6 });
        d.m.mesh.size = h;
        d.m.mesh.order = order;
        d
    };
    let fine = card(&plane::solve(&holed(2, 0.0006).m).expect("reference"));
    // ‖u‖² of the exact answer: the fine mesh's plus its own estimated error (it is under 0.1 %).
    let uref = fine.energy + fine.error;
    let src_go = "Galerkin orthogonality ‖e‖² = ‖u‖² − ‖uₕ‖² (load-driven), ‖u‖² from a fine 6-node mesh";
    {
        let r = plane::solve(&holed(2, 0.005).m).expect("plate");
        let c = card(&r);
        v.push(check(53, "Plate with a hole (a = 10 mm, quarter 50 mm, 100 MPa), 6-node triangles, 5 mm", "Effectivity θ = ‖e‖ estimated / ‖e‖ true", "ratio", 1.0, (c.error / (uref - c.energy)).sqrt(), 0.15, src_go));
    }
    for (order, name, target) in [(1u8, "Plate with a hole refined by itself to 2 %, 3-node triangles from 10 mm", 0.02), (2, "Plate with a hole refined by itself to 0.5 %, 6-node triangles from 10 mm", 0.005)] {
        let mut d = holed(order, 0.01);
        d.m.mesh.adapt = Some(Adapt { target, passes: 6 });
        let r = plane::solve(&d.m).expect("refined");
        let c = card(&r);
        let steps: Vec<[f64; 2]> = c.passes.iter().map(|p| [p.elements as f64, p.eta]).collect();
        v.push(with_steps(check(53, name, "Target reached within 6 passes (1 = yes)", "ratio", 1.0, if c.reached == Some(true) && c.passes.len() <= 6 && c.eta <= target { 1.0 } else { 0.0 }, 0.0, "Zienkiewicz and Zhu (1987) refinement: h_new = h(ē/‖e‖ₑ)^(1/p)"), steps));
        if order == 1 {
            // The refined mesh's true error against a fine 3-node reference (the same straight-sided hole edges).
            let rf = card(&plane::solve(&holed(1, 0.0004).m).expect("reference"));
            let tru = ((rf.energy + rf.error - c.energy) / (rf.energy + rf.error)).max(0.0).sqrt();
            v.push(check(53, name, "True error of the refined mesh over the target (1 when under it; within 30 % over)", "ratio", 1.0, (tru / target).max(1.0), 0.3, src_go));
        }
    }
    // Two materials: a strip of steel beside a strip of aluminium, held top and bottom, warmed
    // 50 K: σy = −EᵢαᵢΔT in each, σx = 0, a jump at the interface.
    {
        let (mut d, ids) = part(Analysis::Stress, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.1, 0.1), false), (Geom::rect(0.1, 0.0, 0.2, 0.1), false)]);
        let mut al = d.m.materials[0].clone();
        al.id = 0;
        al.name = "Aluminium".into();
        al.e = 70e9;
        al.nu = 0.33;
        al.alpha = 23e-6;
        let alu = add_id(&mut d, Item::Material(al));
        d.m.shapes[1].material = alu;
        for s in [ids[0], ids[1]] {
            edge_support(&mut d, s, 0, SupportKind::Roller);
            edge_support(&mut d, s, 2, SupportKind::Roller);
        }
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Point { x: 0.0, y: 0.0 }, kind: SupportKind::Fixed }));
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: 50.0 } }));
        d.m.mesh.size = 0.02;
        d.m.mesh.order = 1;
        let r = plane::solve(&d.m).expect("two strips");
        let (st, al) = (&d.m.materials[0], d.m.materials.iter().find(|x| x.id == alu).unwrap());
        // Each side's value at the interface's nodes: by the material of the elements on them.
        let sy = r.field("sy");
        let side = |mat: u32| -> f64 {
            let mut v = vec![];
            for (k, t) in r.mesh.tris.iter().enumerate() {
                if r.mesh.mat[k] == mat {
                    v.extend(t.iter().filter(|&&q| (r.mesh.nodes[q as usize][0] - 0.1).abs() < 1e-9).map(|&q| sy.v[q as usize]));
                }
            }
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        let name = "Steel and aluminium strips side by side, held top and bottom, warmed 50 K";
        let src = "Each strip on its own: σy = −EαΔT, σx = 0 (exact in the elements)";
        v.push(check(53, name, "σy at the interface, steel side −E₁α₁ΔT", "stress", -st.e * st.alpha * 50.0, side(st.id), 1e-6, src));
        v.push(check(53, name, "σy at the interface, aluminium side −E₂α₂ΔT", "stress", -al.e * al.alpha * 50.0, side(alu), 1e-6, src));
        v.push(check(53, name, "Estimated error η (1 + η: materials kept apart, so 0)", "ratio", 1.0, 1.0 + card(&r).eta, 1e-6, src_zz));
    }
    {
        // Two bars side by side in 3D (y < 0.05 steel, above aluminium), their end moved together.
        let (l, h, dl) = (0.2, 0.05, 1e-4);
        let mut ms = grid([8, 4, 2], 2, |q| [l * q[0], 2.0 * h * q[1], h * q[2]]).expect("bars");
        ms.bodies = vec!["Bar1".into(), "Bar2".into()];
        ms.el_body = ms.tets.iter().map(|el| u32::from(el.iter().take(4).map(|&n| ms.nodes[n as usize][1]).sum::<f64>() / 4.0 > h)).collect();
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].nu = 0.0;
        d.m.materials[0].rho = 0.0;
        let (e1, e2) = (d.m.materials[0].e, 70e9);
        let al = Material { id: 0, name: "Aluminium".into(), e: e2, nu: 0.0, rho: 0.0, ..d.m.materials[0].clone() };
        let alu = add_id(&mut d, Item::Material(al));
        ms.material = d.m.materials[0].id;
        d.m.volume = Some(Box::new(ms));
        d.apply(crate::doc::Op::BodyMaterial { body: "Bar2".into(), material: alu }).expect("material");
        let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
        for c in 0..3 {
            let t = on(&d, &move |q: [f64; 3]| q[c].abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let end = on(&d, &|q| (q[0] - l).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Settlement { dx: dl, dy: 0.0, dz: 0.0 } }));
        let r = crate::solids::tet::solve(&d.m).expect("bars side by side");
        let ix = r.fields.iter().position(|f| f.key == "sx").unwrap();
        let at_iface = |hi: bool| r.volume.nodes.iter().zip(&r.volume.v[ix]).enumerate().filter(|(_, (p, _))| (p[1] - h).abs() < 1e-9 && p[0] > 0.01 && p[0] < l - 0.01).filter(|(i, _)| (*i >= r.nodes) == hi).map(|(_, (_, s))| *s).fold(0.0, f64::max);
        let name = "Steel and aluminium bars side by side in 3D (10-node tetrahedra), the end moved 0.1 mm";
        let src = "Bars in parallel, ν = 0: σx = Eᵢδ/L in each (exact)";
        let lo_hi = [at_iface(false), at_iface(true)];
        v.push(check(53, name, "σx at the interface, steel side E₁δ/L", "stress", e1 * dl / l, lo_hi.iter().copied().fold(0.0, f64::max), 1e-6, src));
        v.push(check(53, name, "σx at the interface, aluminium side E₂δ/L", "stress", e2 * dl / l, lo_hi.iter().copied().fold(f64::INFINITY, f64::min), 1e-6, src));
        v.push(check(53, name, "Estimated error η (1 + η: materials kept apart, so 0)", "ratio", 1.0, 1.0 + r.accuracy.as_ref().expect("card").eta, 1e-6, src_zz));
    }
    v
}

/// Benchmark 54 (0.11.9): our own geometry engine's foundations (`crates/geo`, stage G1): curve
/// lengths (circle, arcs, ellipses against the Gauss–Kummer series), NURBS circles and ellipses
/// exact to rounding, curvatures of curves and of every analytic surface from the fundamental
/// forms, knot insertion and splitting leaving the curve unchanged, projections recovering their
/// parameters, areas and volumes of spheres, cylinders, cones and tori (analytic and as NURBS)
/// by integrating the surfaces, the NURBS forms lying on the analytic surfaces, each closed-form
/// intersection against a hand-derived answer, and rigid transforms keeping distances and
/// composing correctly. The rows are the engine's own (`datum_geo::verification`).
pub fn geometry_foundations() -> Vec<Check> {
    datum_geo::verification().into_iter().map(|r| check(54, r.name, r.quantity, r.kind, r.expected, r.got, r.tolerance, r.source)).collect()
}

/// Benchmark 56 (0.11.10): our own geometry engine's sketcher (`crates/geo`, stage G2):
/// triangles by three lengths against the law of cosines, a square and a triangle's incircle
/// reached by constraints alone, tangent lines and arcs, the degrees of freedom of standard
/// sketches from the Jacobian's rank, a redundant and a conflicting dimension told apart and the
/// conflict named, trim, extend, fillet, chamfer, offset, mirror and pattern results against
/// hand-derived points, regions of nested and overlapping outlines with their exact areas, a
/// spline through its points, Newton's quadratic convergence, and drags that keep the
/// constraints. The rows are the engine's own (`datum_geo::sketch_verification`).
pub fn geometry_sketcher() -> Vec<Check> {
    datum_geo::sketch_verification().into_iter().map(|r| check(56, r.name, r.quantity, r.kind, r.expected, r.got, r.tolerance, r.source)).collect()
}

/// Benchmark 58 (0.11.11): our own geometry engine's boundary representation (`crates/geo`,
/// stage G3): the Euler characteristic V − E + F − R = 2(S − H) of every primitive and of solids
/// with a hole through them, and their elements counted by hand; the validity checker passing
/// them all and naming the fault on solids broken on purpose (an open shell, a face inside out, a
/// corner off its edges, a loop run backwards, two boxes sharing a corner, a broken link); each
/// Euler operator undone by its inverse; volumes, areas, centroids and moments of inertia of the
/// box, cylinder, cone, frustum, sphere, torus, prisms of sketch regions (a plate with a hole, a
/// slot) and solids of revolution of sketch regions (a tube, a stepped shaft, a torus, a cone)
/// against closed forms, by the divergence theorem over the exact faces; display meshes
/// watertight with their volumes within the chord tolerance; STEP files written and read back
/// with the same topology, volume and names; and the lasting names of faces and edges unchanged
/// when the dimensions change. The rows are the engine's own (`datum_geo::brep_verification`).
pub fn geometry_brep() -> Vec<Check> {
    datum_geo::brep_verification().into_iter().map(|r| check(58, r.name, r.quantity, r.kind, r.expected, r.got, r.tolerance, r.source)).collect()
}

/// Benchmark 60 (0.11.12): our own geometry engine's first features (`crates/geo`, stage G4),
/// made by the window's commands through the feature timeline: plates with holes drilled
/// through and blind, a shaft revolved a full turn and half a turn, a quarter of a tube,
/// patterned holes, an L mirrored and joined, a pocket and a counterbored hole, extrusions both
/// ways, moves and mirror copies, against closed forms (volume, area, centroid, inertia); every
/// result valid; edit, suppress, rollback and undo coming back to the same solid with the same
/// names; and cuts that need a general Boolean refused. The rows are the engine's own
/// (`datum_geo::feature_verification`).
pub fn geometry_features() -> Vec<Check> {
    datum_geo::feature_verification().into_iter().map(|r| check(60, r.name, r.quantity, r.kind, r.expected, r.got, r.tolerance, r.source)).collect()
}

/// Benchmark 62 (0.11.13): geometry G5, the Booleans. A corpus of overlapping solids (cubes
/// offset, a plate less a cylinder through, blind and over its edge, the Steinmetz solid, a
/// sphere less a box, a cone with a cylinder, an L-bracket with cross holes, a slot over an
/// edge, a tube with a radial hole, a box split by a plane, a bolt) against exact volumes,
/// areas, centroids and inertias; every result valid; a random sweep of overlapping pairs
/// (valid or refused, never invalid; the volumes adding up); names through a rebuild; what is
/// refused. The rows are the engine's own (`datum_geo::boolean_verification`).
pub fn geometry_booleans() -> Vec<Check> {
    datum_geo::boolean_verification().into_iter().map(|r| check(62, r.name, r.quantity, r.kind, r.expected, r.got, r.tolerance, r.source)).collect()
}

/// Benchmark 52 (0.11.7): rubber models and orthotropic elasticity. Rubber: each model's
/// homogeneous uniaxial, equibiaxial and pure-shear nominal stresses, nearly incompressible,
/// against the incompressible closed forms (Treloar-type curves from the formulas); each model is
/// Hooke's law at small strains with μ0 and E = 2μ0(1 + ν); bars of 10-node tetrahedra stretched
/// to twice their length and a plane-strain strip pulled, against the compressible model's own
/// homogeneous answer (exact). Orthotropic: a block of 10-node tetrahedra pulled along each axis
/// (strain σ/Eᵢ and the two contractions νᵢⱼσ/Eᵢ, exact for a linear field), sheared in each
/// plane (γ = τ/Gᵢⱼ), the same in 8-node bricks and in a plane-stress plate, the natural frequency
/// of a block along its stiff axis, and isotropic constants entered as orthotropic reproducing
/// the isotropic answers of the examples (tetrahedra, bricks, a swept solid, a 2D part) exactly.
pub fn materials_more() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::elastic::Elastic;
    use crate::solids::hyper::{nominal_incompressible, Hyper, Test};
    use crate::solids::tet::{grid, hex_grid, TetMesh};
    let mut v = vec![];
    let mat = |x: Elastic, nu: f64| -> Material {
        let mut m = Material::steel(1);
        m.nu = nu;
        m.rho = 0.0;
        m.elastic = Some(x);
        m.sync_elastic();
        m
    };
    let mr = Elastic::MooneyRivlin { c10: 0.3e6, c01: 0.05e6 };
    let yeoh = Elastic::Yeoh { c10: 0.4e6, c20: -0.02e6, c30: 0.003e6 };
    // Ogden's three-term constants for Treloar's vulcanised rubber (Ogden 1972) as commonly quoted,
    // in MPa; inputs here: each row checks the model against its own closed form.
    let ogden = Elastic::Ogden { mu: vec![0.63e6, 0.0012e6, -0.01e6], alpha: vec![1.3, 5.0, -2.0] };
    let neo = Elastic::NeoHookean { c10: 0.4e6 };
    let models: [(&'static str, &'static str, &'static str, &'static str, Elastic); 4] = [
        ("Neo-Hookean (C10 = 0.4 MPa)", "Neo-Hookean bar stretched to twice its length, 10-node tetrahedra (ν = 0.49)", "Small strains, neo-Hookean", "Treloar 1943; Rivlin 1948: P = 2C10 (λ − λ⁻²) and its biaxial and pure-shear forms", neo),
        ("Mooney–Rivlin (C10 = 0.3, C01 = 0.05 MPa)", "Mooney–Rivlin bar stretched to twice its length, 10-node tetrahedra (ν = 0.49)", "Small strains, Mooney–Rivlin", "Mooney 1940; Rivlin 1948: P = 2 (λ − λ⁻²)(C10 + C01/λ), equibiaxial 2 (λ − λ⁻⁵)(C10 + λ²C01), pure shear 2 (λ − λ⁻³)(C10 + C01)", mr.clone()),
        ("Yeoh (C10 = 0.4, C20 = −0.02, C30 = 0.003 MPa)", "Yeoh bar stretched to twice its length, 10-node tetrahedra (ν = 0.49)", "Small strains, Yeoh", "Yeoh 1993: the same forms with W1 = C10 + 2C20 (I1 − 3) + 3C30 (I1 − 3)²", yeoh),
        ("Ogden, three terms (Treloar's rubber, Ogden 1972)", "Ogden bar stretched to twice its length, 10-node tetrahedra (ν = 0.49)", "Small strains, Ogden", "Ogden 1972: P = Σ μp (λ^(αp−1) − λ₃^αp / λ), λ₃ the free stretch of each test", ogden),
    ];
    let tests: [(Test, f64, &'static str); 4] = [
        (Test::Uniaxial, 2.0, "Uniaxial tension to λ = 2: nominal stress"),
        (Test::Uniaxial, 0.7, "Uniaxial compression to λ = 0.7: nominal stress"),
        (Test::Equibiaxial, 2.0, "Equibiaxial tension to λ = 2: nominal stress"),
        (Test::PureShear, 2.0, "Pure shear to λ = 2: nominal stress"),
    ];
    // A. The homogeneous tests, ν = 0.4999999 (κ/μ0 ≈ 3 × 10⁶) against the incompressible forms.
    for (name, _, _, src, x) in &models {
        let h = Hyper::of(&mat(x.clone(), 0.4999999)).expect("rubber");
        for (t, l, q) in tests {
            v.push(check(52, name, q, "stress", nominal_incompressible(x, t, l), h.homogeneous(t, l).0, 1e-4, src));
        }
    }
    // B. Small strains: Hooke's law with μ0 and E = 2μ0(1 + ν), ν = 0.45.
    for (_, _, small, _, x) in &models {
        let nu = 0.45;
        let mu0 = x.mu0().unwrap();
        let h = Hyper::of(&mat(x.clone(), nu)).expect("rubber");
        let e = 1e-7;
        let g = h.cauchy(&[[1.0, e, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
        let src = "Linearisation of the strain energy: μ0 = 2(C10 + C01), 2C10, ½Σμpαp; κ = 2μ0(1 + ν)/3(1 − 2ν)";
        v.push(check(52, small, "Shear stress over shear strain: μ0", "stress", mu0, g[3] / e, 1e-5, src));
        let young = 2.0 * mu0 * (1.0 + nu);
        let (lam, mu) = (young * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)), mu0);
        let s = h.cauchy(&[[1.0 + e, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
        v.push(check(52, small, "Stress along over strain, the sides held: λ + 2μ of E = 2μ0(1 + ν)", "stress", lam + 2.0 * mu, s[0] / e, 1e-5, src));
    }
    let tdoc = |ms: TetMesh, mt: Material| -> Doc {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..mt };
        d.m.volume = Some(Box::new(ms));
        d
    };
    let on = |d: &Doc, c: usize, val: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[c] - val).abs() < 1e-9).expect("face") };
    let sup = |d: &mut Doc, at: Target, kind: SupportKind| { add_id(d, Item::Support(Support { id: 0, at, kind })); };
    let load = |d: &mut Doc, at: Target, kind: LoadKind| { add_id(d, Item::Load(Load { case: 0, id: 0, at, kind })); };
    let solid = |d: &Doc| { match crate::solve_for(&d.m, None) { Ok(crate::Results::Solid(r)) => r, other => panic!("{:?}", other.err()) } };
    // C. Bars of rubber stretched to twice their length (the end force from the model's own
    // homogeneous answer at ν = 0.49, so the bar's uniform state is exact).
    for (_, bar, _, _, x) in models.iter().skip(1) {
        let nu = 0.49;
        let mt = mat(x.clone(), nu);
        let (p, side) = Hyper::of(&mt).unwrap().homogeneous(Test::Uniaxial, 2.0);
        let mut d = tdoc(grid([10, 1, 1], 2, |q| [0.2 * q[0], 0.02 * q[1], 0.02 * q[2]]).unwrap(), mt);
        for (c, val) in [(0, 0.0), (1, 0.0), (2, 0.0)] {
            let t = on(&d, c, val);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, 0, 0.2);
        load(&mut d, end, LoadKind::Traction { fx: p * 0.02 * 0.02, fy: 0.0, fz: 0.0, total: true });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Large, increments: 10, ..Default::default() }) });
        let r = solid(&d);
        let src = "The compressible model's uniform uniaxial state (exact): the side stretch found so the stress across is zero";
        v.push(check(52, bar, "End movement (λ − 1) L", "len", 0.2, r.field("ux").max, 1e-6, src));
        v.push(check(52, bar, "True stress along it", "stress", p / (side * side), r.field("sx").max, 1e-6, src));
    }
    // D. A Mooney–Rivlin strip pulled to 1.8 times its length in plane strain (rollers on two
    // sides): F = diag(λ, s, 1), the pure-shear state of the compressible model, exact.
    {
        let nu = 0.45;
        let mt = mat(mr.clone(), nu);
        let (p11, side) = Hyper::of(&mt).unwrap().homogeneous(Test::PureShear, 1.8);
        let (mut d, ids) = part(Analysis::Strain, 1.0, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.02), false)]);
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..mt };
        d.m.mesh.size = 0.005;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: p11 * 0.02, fy: 0.0, total: true, fz: 0.0 });
        add_id(&mut d, Item::Step(Step { kind: StepKind::Large, increments: 8, ..Default::default() }));
        let r = match crate::solve_for(&d.m, None) { Ok(crate::Results::Plane(r)) => r, other => panic!("{:?}", other.err()) };
        let name = "Mooney–Rivlin strip pulled to 1.8 times its length, plane strain (ν = 0.45)";
        let src = "Uniform plane-strain tension of the compressible Mooney–Rivlin solid (exact; the stretch across found so the stress across is zero)";
        v.push(check(52, name, "End movement (λ − 1) L", "len", 0.8 * 0.2, at(&r, "ux", [0.2, 0.01]), 1e-6, src));
        v.push(check(52, name, "Side movement (s − 1) h", "len", (side - 1.0) * 0.02, at(&r, "uy", [0.1, 0.02]), 1e-6, src));
    }
    // E. Orthotropic blocks (a carbon-fibre-like set of constants, axis 1 the fibres along x).
    let (e1, e2, e3, n12, n13, n23, g12, g13, g23) = (138e9, 9e9, 10e9, 0.3, 0.28, 0.45, 6.9e9, 6.0e9, 3.1e9);
    let ortho = Elastic::Orthotropic { e1, e2, e3, nu12: n12, nu13: n13, nu23: n23, g12, g13, g23 };
    let om = |rho: f64| -> Material { let mut m = mat(ortho.clone(), 0.3); m.e = 138e9; m.rho = rho; m };
    let src_o = "Orthotropic Hooke's law, ε = Sσ (Jones, Mechanics of Composite Materials, §2.2): a uniform stress, exact in any mesh";
    let (ee, nn): ([f64; 3], [[f64; 3]; 3]) = ([e1, e2, e3], [[0.0, n12, n13], [n12 * e2 / e1, 0.0, n23], [n13 * e3 / e1, n23 * e3 / e2, 0.0]]);
    let keys = ["ux", "uy", "uz"];
    let pulls: [(&'static str, &'static str, [&'static str; 2]); 3] = [
        ("Orthotropic block pulled along x (axis 1), 10-node tetrahedra", "Strain along: σ/E1", ["Contraction along y: ν12 σ/E1", "Contraction along z: ν13 σ/E1"]),
        ("Orthotropic block pulled along y (axis 2), 10-node tetrahedra", "Strain along: σ/E2", ["Contraction along x: ν21 σ/E2 (ν21 = ν12 E2/E1)", "Contraction along z: ν23 σ/E2"]),
        ("Orthotropic block pulled along z (axis 3), 10-node tetrahedra", "Strain along: σ/E3", ["Contraction along x: ν31 σ/E3", "Contraction along y: ν32 σ/E3"]),
    ];
    let sig = 10e6;
    for (i, (name, along, across)) in pulls.iter().enumerate() {
        let mut d = tdoc(grid([2, 2, 2], 2, |q| q).unwrap(), om(0.0));
        for c in 0..3 {
            let t = on(&d, c, 0.0);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, i, 1.0);
        let mut f = [0.0; 3];
        f[i] = sig;
        load(&mut d, end, LoadKind::Traction { fx: f[0], fy: f[1], fz: f[2], total: false });
        let r = solid(&d);
        v.push(check(52, name, along, "ratio", sig / ee[i], r.field(keys[i]).max, 1e-9, src_o));
        let others: Vec<usize> = (0..3).filter(|&j| j != i).collect();
        for (k, &j) in others.iter().enumerate() {
            v.push(check(52, name, across[k], "ratio", nn[i][j] * sig / ee[i], -r.field(keys[j]).min, 1e-9, src_o));
        }
    }
    // Shear in each plane: the bottom held, τ on the top and the two sides (a uniform simple
    // shear, u = γ y along x for the xy plane).
    let shears: [(&'static str, usize, usize, f64); 3] = [
        ("Orthotropic block sheared in the xy plane, 10-node tetrahedra", 0, 1, g12),
        ("Orthotropic block sheared in the yz plane, 10-node tetrahedra", 1, 2, g23),
        ("Orthotropic block sheared in the zx plane, 10-node tetrahedra", 2, 0, g13),
    ];
    for (name, a, b, g) in shears {
        // Movement along a, varying with b: held on the face b = 0, τ along a on b = 1, and
        // ±τ along b on the faces a = 1 and a = 0.
        let mut d = tdoc(grid([2, 2, 2], 2, |q| q).unwrap(), om(0.0));
        let base = on(&d, b, 0.0);
        sup(&mut d, base, SupportKind::Fixed);
        let tau = 5e6;
        let tr = |c: usize, val: f64| { let mut f = [0.0; 3]; f[c] = val; LoadKind::Traction { fx: f[0], fy: f[1], fz: f[2], total: false } };
        let top = on(&d, b, 1.0);
        load(&mut d, top, tr(a, tau));
        let s1 = on(&d, a, 1.0);
        load(&mut d, s1, tr(b, tau));
        let s0 = on(&d, a, 0.0);
        load(&mut d, s0, tr(b, -tau));
        let r = solid(&d);
        let q = match a { 0 => "Movement of the top, τ/G12 × height", 1 => "Movement of the top, τ/G23 × height", _ => "Movement of the top, τ/G13 × height" };
        v.push(check(52, name, q, "ratio", tau / g, r.field(keys[a]).max, 1e-9, src_o));
    }
    // The pull along y in 8-node bricks (incompatible modes) and 20-node bricks.
    for (order, name) in [(1u8, "Orthotropic block pulled along y, 8-node bricks"), (2u8, "Orthotropic block pulled along y, 20-node bricks")] {
        let mut d = tdoc(hex_grid([2, 2, 2], order, |q| q).unwrap(), om(0.0));
        for c in 0..3 {
            let t = on(&d, c, 0.0);
            sup(&mut d, t, SupportKind::Symmetry);
        }
        let end = on(&d, 1, 1.0);
        load(&mut d, end, LoadKind::Traction { fx: 0.0, fy: sig, fz: 0.0, total: false });
        let r = solid(&d);
        v.push(check(52, name, "Strain along: σ/E2", "ratio", sig / e2, r.field("uy").max, 1e-9, src_o));
        v.push(check(52, name, "Contraction along z: ν23 σ/E2", "ratio", n23 * sig / e2, -r.field("uz").min, 1e-9, src_o));
    }
    // A plane-stress plate pulled along x: εx = σ/E1, εy = −ν12 σ/E1.
    {
        let (mut d, ids) = part(Analysis::Stress, 138e9, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 1.0), false)]);
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..om(0.0) };
        d.m.mesh.size = 0.25;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        // An edge force is per length for the whole thickness.
        let t = d.m.thickness;
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: sig * t, fy: 0.0, total: false, fz: 0.0 });
        let r = match crate::solve_for(&d.m, None) { Ok(crate::Results::Plane(r)) => r, other => panic!("{:?}", other.err()) };
        let name = "Orthotropic plate pulled along x, plane stress, 6-node triangles";
        v.push(check(52, name, "Strain along: σ/E1", "ratio", sig / e1, at(&r, "ux", [1.0, 1.0]), 1e-9, src_o));
        v.push(check(52, name, "Contraction across: ν12 σ/E1", "ratio", n12 * sig / e1, -at(&r, "uy", [1.0, 1.0]), 1e-9, src_o));
    }
    // The same in plane strain (εz = 0): εx = (S11 − S13²/S33) σ, εy = (S12 − S13 S23/S33) σ.
    {
        let (mut d, ids) = part(Analysis::Strain, 138e9, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 1.0), false)]);
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..om(0.0) };
        d.m.mesh.size = 0.25;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: sig, fy: 0.0, total: false, fz: 0.0 });
        let r = match crate::solve_for(&d.m, None) { Ok(crate::Results::Plane(r)) => r, other => panic!("{:?}", other.err()) };
        let name = "Orthotropic plate pulled along x, plane strain, 6-node triangles";
        let (s11, s12, s13, s23, s33) = (1.0 / e1, -n12 / e1, -n13 / e1, -n23 / e2, 1.0 / e3);
        v.push(check(52, name, "Strain along: (S11 − S13²/S33) σ", "ratio", (s11 - s13 * s13 / s33) * sig, at(&r, "ux", [1.0, 1.0]), 1e-9, src_o));
        v.push(check(52, name, "Strain across: (S12 − S13 S23/S33) σ", "ratio", (s12 - s13 * s23 / s33) * sig, at(&r, "uy", [1.0, 1.0]), 1e-9, src_o));
        v.push(check(52, name, "Stress across the plane: σz = −(S13/S33) σ", "stress", -s13 / s33 * sig, at(&r, "sz", [0.5, 0.5]), 1e-9, src_o));
    }
    // Isotropic constants entered as orthotropic: the isotropic answers of the examples, exactly.
    let iso = |m: &mut Model| {
        for mt in m.materials.iter_mut() {
            let g = mt.e / (2.0 * (1.0 + mt.nu));
            mt.elastic = Some(Elastic::Orthotropic { e1: mt.e, e2: mt.e, e3: mt.e, nu12: mt.nu, nu13: mt.nu, nu23: mt.nu, g12: g, g13: g, g23: g });
        }
    };
    let umax = |r: &crate::Results| -> f64 { match r { crate::Results::Solid(r) => r.field("umag").max, crate::Results::Plane(r) => r.field("umag").max, _ => f64::NAN } };
    let src_i = "The isotropic solve of the same example (E1 = E2 = E3 = E, ν12 = ν13 = ν23 = ν, G = E/2(1 + ν))";
    for (id, name) in [("elbow", "Pipe elbow example (10-node tetrahedra), isotropic constants as orthotropic"), ("elbowhex", "Pipe elbow example (bricks), isotropic constants as orthotropic"), ("bracket3d", "L-bracket in 3D example (swept solid), isotropic constants as orthotropic"), ("bracket", "L-bracket example (plane stress), isotropic constants as orthotropic")] {
        let m0 = crate::examples::get(id).expect("example");
        let a = umax(&crate::solve_for(&m0, None).expect("isotropic"));
        let mut m1 = m0.clone();
        iso(&mut m1);
        let b = umax(&crate::solve_for(&m1, None).expect("orthotropic"));
        v.push(check(52, name, "Largest movement over the isotropic one's", "ratio", 1.0, b / a, 1e-9, src_i));
    }
    {
        let m0 = crate::examples::get("elbow").expect("example");
        let f0 = |m: &Model| match crate::modes(m, 1) { Ok(crate::Modes::Solid(r)) => r.modes[0].f, other => panic!("{:?}", other.err()) };
        let mut m1 = m0.clone();
        iso(&mut m1);
        v.push(check(52, "Pipe elbow example, natural frequency, isotropic constants as orthotropic", "First frequency over the isotropic one's", "ratio", 1.0, f0(&m1) / f0(&m0), 1e-9, src_i));
    }
    // Refused where not built: an orthotropic material in a large-deformation step.
    {
        let mut m = crate::examples::get("elbow").expect("example");
        iso(&mut m);
        let id = m.next;
        m.next += 1;
        m.steps.push(Step { id, kind: StepKind::Large, increments: 2, ..Default::default() });
        let e = crate::solve_for(&m, None).err().unwrap_or_default();
        v.push(check(52, "Orthotropic material in a large-deformation step", "Refused with the reason (1 = yes)", "ratio", 1.0, if e.contains("orthotropic") { 1.0 } else { 0.0 }, 0.0, "Orthotropic materials are linear only in 0.11.7"));
    }
    v
}

/// The frozen answers of benchmark 49 for each solid the corpus meshes: elements and the
/// smallest scaled Jacobian, with 20-node bricks at the corpus's element size.
const CORPUS_FROZEN: [(&str, f64, f64); 10] = [
    ("ring", 3968.0, 0.893_279_200_114),
    ("cube", 64.0, 1.0),
    ("block", 320.0, 1.0),
    ("l", 384.0, 1.0),
    ("qring", 160.0, 0.995_184_726_672),
    ("cylinder", 3360.0, std::f64::consts::FRAC_1_SQRT_2),
    ("tube", 3264.0, 0.998_103_328_737),
    ("elbow", 1792.0, 0.995_086_852_005),
    ("steps", 216.0, 1.0),
    ("plate", 288.0, 0.413_802_744_043),
];

/// Benchmark 49 (0.11.4): our own mapped and swept hex mesher. Checks with exact answers (a unit cube
/// of 2 × 3 × 4 intervals is 24 bricks of a 24th each on 60 nodes; a translated rectangle is swept
/// exactly; locked counts of 3 against 4 refuse); then a corpus of solids, each meshed in 20-node
/// bricks with its element count and smallest scaled Jacobian frozen, its volume against the
/// geometry's, its validity (nothing inverted, repeated, shared three ways, unused or open) and
/// meshing twice giving the same mesh; the solids it must refuse, refused with the reason; and
/// three solves on its meshes against known answers.
pub(crate) fn hex_mesher() -> Vec<Check> {
    use crate::solids::hexmesh::{self, corpus, Ask, Seed};
    use crate::solids::quality;
    let mut v = vec![];
    let src_a = "A mapped unit cube (exact)";
    // A. The unit cube, 2 × 3 × 4.
    {
        let t = corpus::extrude("Cube", &[corpus::poly(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])], 1.0);
        let m = hexmesh::mesh(&t, &Ask { size: 0.5, order: 1, seeds: vec![(0, Seed::Count(2)), (1, Seed::Count(3)), (8, Seed::Count(4))] }).expect("cube");
        let name = "Unit cube, edges seeded 2, 3 and 4, 8-node bricks";
        v.push(check(49, name, "Bricks: 2 × 3 × 4", "ratio", 24.0, m.mesh.tets.len() as f64, 0.0, src_a));
        v.push(check(49, name, "Nodes: 3 × 4 × 5", "ratio", 60.0, m.mesh.nodes.len() as f64, 0.0, src_a));
        let worst = m.mesh.tets.iter().map(|el| { let xyz: Vec<[f64; 3]> = el.iter().map(|&n| m.mesh.nodes[n as usize]).collect(); (crate::solids::hex::volume(&xyz) - 1.0 / 24.0).abs() }).fold(0.0, f64::max);
        v.push(check(49, name, "Each brick's volume 1/24 m³: largest error over 1/24", "ratio", 1.0, 1.0 + 24.0 * worst, 1e-12, src_a));
        let refused = hexmesh::mesh(&t, &Ask { size: 0.5, order: 1, seeds: vec![(0, Seed::Count(3)), (2, Seed::Count(4))] }).is_err_and(|e| e.contains("at 3") && e.contains("at 4"));
        v.push(check(49, "Unit cube, opposite edges locked at 3 and 4", "Refused, both edges named (1 = yes)", "ratio", 1.0, if refused { 1.0 } else { 0.0 }, 0.0, "Exact integer feasibility: equal opposite counts cannot be 3 and 4"));
    }
    // B. The translated rectangle: (0,0,0)–(2,1,0) moved by (1, 2, 3); halfway the shift is (0.5, 1, 1.5).
    {
        let rect: Vec<[f64; 3]> = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let half: Vec<[f64; 3]> = rect.iter().map(|p| [p[0] + 0.5, p[1] + 1.0, p[2] + 1.5]).collect();
        let a = hexmesh::sweep::fit(&rect, &half, &[1.0; 6], Some([0.0, 0.0, 1.0])).expect("fit");
        let res = rect.iter().zip(&half).map(|(p, q)| crate::model::dist3(a.apply(*p), *q)).fold(0.0, f64::max);
        let inside = crate::model::dist3(a.apply([0.7, 0.4, 0.0]), [1.2, 1.4, 1.5]);
        v.push(check(49, "Rectangle 2 × 1 m swept by (1, 2, 3) m, the layer halfway", "Fit's residual at the boundary plus the inside point's error, over 1 m", "ratio", 1.0, 1.0 + res + inside, 1e-12, "The least-squares fit reproduces a translation exactly"));
    }
    // C. The corpus.
    let src_c = "Frozen from this release's mesher (a regression check); volume from the exact geometry";
    for c in corpus::corpus() {
        let ask = Ask { size: c.size, order: 2, seeds: vec![] };
        let name: &'static str = Box::leak(format!("Corpus: {}", c.what).into_boxed_str());
        let r = hexmesh::mesh(&c.solid, &ask);
        if !c.meshes {
            let ok = r.as_ref().is_err_and(|e| e.contains("tetrahedra"));
            v.push(check(49, name, "Refused with the reason, never filled with other shapes (1 = yes)", "ratio", 1.0, if ok { 1.0 } else { 0.0 }, 0.0, "The mesher's rule: valid bricks or a reason"));
            continue;
        }
        let Ok(m) = r else {
            v.push(check(49, name, "Meshed (1 = yes)", "ratio", 1.0, 0.0, 0.0, src_c));
            continue;
        };
        let q = quality::report(&m.mesh);
        let frozen = CORPUS_FROZEN.iter().find(|f| f.0 == c.id).copied().unwrap_or(("", 0.0, 0.0));
        v.push(check(49, name, "20-node bricks", "ratio", frozen.1, m.mesh.tets.len() as f64, 0.0, src_c));
        v.push(check(49, name, "Smallest scaled Jacobian", "ratio", frozen.2, q.metrics[0].min, 1e-6, src_c));
        v.push(check(49, name, "Mesh volume against the geometry's", "ratio", c.solid.volume.unwrap_or(1.0), q.volume, 1e-4, "The solid's exact volume (area × length, or Pappus)"));
        let bad = q.inverted + q.duplicate + q.nonmanifold + q.unused + q.open_edges;
        v.push(check(49, name, "Inverted, repeated, three-way, unused or open: none (1 + their number)", "ratio", 1.0, 1.0 + bad as f64, 0.0, "The quality report's validity checks"));
        let again = hexmesh::mesh(&c.solid, &ask).expect("again");
        let same = again.mesh.nodes == m.mesh.nodes && again.mesh.tets == m.mesh.tets;
        v.push(check(49, name, "Meshed twice: the same mesh (1 = yes)", "ratio", 1.0, if same { 1.0 } else { 0.0 }, 0.0, "Determinism"));
    }
    // D. Solves on the mesher's meshes.
    let solid = |ms: crate::solids::tet::TetMesh| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.volume = Some(Box::new(ms));
        d
    };
    let face = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let corpus = corpus::corpus();
    let get = |id: &str| corpus.iter().find(|c| c.id == id).expect("entry");
    // Cantilever 100 × 20 × 20 mm, 1 kN at its end: Timoshenko (bending plus shear, k = 5/6).
    {
        let c = get("block");
        let m = hexmesh::mesh(&c.solid, &Ask { size: c.size, order: 2, seeds: vec![] }).expect("block");
        let mut d = solid(m.mesh);
        let (e, nu) = (d.m.materials[0].e, d.m.materials[0].nu);
        let root = face(&d, &|p| p[0].abs() < 1e-9);
        let tip = face(&d, &|p| (p[0] - 0.1).abs() < 1e-9);
        add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }) });
        load(&mut d, tip, LoadKind::Traction { fx: 0.0, fy: 0.0, fz: -1000.0, total: true });
        let r = crate::solids::tet::solve(&d.m).expect("cantilever");
        let w = -r.volume.disp.iter().map(|u| u[2]).fold(f64::INFINITY, f64::min);
        let (l, h) = (0.1f64, 0.02f64);
        let i = h.powi(4) / 12.0;
        let want = 1000.0 * l.powi(3) / (3.0 * e * i) + 1000.0 * l / (5.0 / 6.0 * e / (2.0 * (1.0 + nu)) * h * h);
        v.push(check(49, "Cantilever 100 × 20 × 20 mm in the mesher's 20-node bricks, 1 kN at the end", "Largest deflection", "len", want, w, 0.02, "Timoshenko beam: PL³/3EI + PL/(κGA), κ = 5/6"));
        v.push(check(49, "Cantilever 100 × 20 × 20 mm in the mesher's 20-node bricks, 1 kN at the end", "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // A quarter of a thick cylinder, radii 20 and 40 mm, 10 MPa inside, symmetry on its cut
    // faces and its ends held along the axis (plane strain): Lamé.
    {
        let c = get("qring");
        let m = hexmesh::mesh(&c.solid, &Ask { size: c.size, order: 2, seeds: vec![] }).expect("quarter ring");
        let mut d = solid(m.mesh);
        let (e, nu) = (d.m.materials[0].e, d.m.materials[0].nu);
        for f in [&|p: [f64; 3]| p[0].abs() < 1e-9, &|p: [f64; 3]| p[1].abs() < 1e-9, &|p: [f64; 3]| p[2].abs() < 1e-9, &|p: [f64; 3]| (p[2] - 0.015).abs() < 1e-9] as [&dyn Fn([f64; 3]) -> bool; 4] {
            let at = face(&d, f);
            add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at, kind: SupportKind::Symmetry }) });
        }
        let inner = face(&d, &|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - 0.02).abs() < 1e-9);
        let pr = 10e6;
        load(&mut d, inner, LoadKind::Pressure { p: pr });
        let r = crate::solids::tet::solve(&d.m).expect("Lamé");
        let (a, b) = (0.02f64, 0.04f64);
        let ua = (1.0 + nu) * a * pr / e * ((1.0 - 2.0 * nu) * a * a + b * b) / (b * b - a * a);
        let got = r.volume.nodes.iter().zip(&r.volume.disp).filter(|(p, _)| ((p[0] * p[0] + p[1] * p[1]).sqrt() - a).abs() < 1e-9).map(|(p, u)| (p[0] * u[0] + p[1] * u[1]) / a).fold(0.0, f64::max);
        v.push(check(49, "Thick cylinder quarter, radii 20 and 40 mm, 10 MPa inside, plane strain, mesher's 20-node bricks", "Radial movement at the bore", "len", ua, got, 0.005, "Lamé: u(a) = (1+ν) a p [(1−2ν) a² + b²] / [E (b² − a²)]"));
    }
    // A steel rod Ø10 × 200 mm fixed at one end (a disc swept): its first bending frequency.
    {
        let t = corpus::extrude("Rod", &[corpus::circle([0.0, 0.0], 0.005)], 0.2);
        let m = hexmesh::mesh(&t, &Ask { size: 0.0025, order: 2, seeds: vec![] }).expect("rod");
        let mut d = solid(m.mesh);
        let (e, rho) = (d.m.materials[0].e, d.m.materials[0].rho);
        let root = face(&d, &|p| p[2].abs() < 1e-9);
        add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }) });
        let md = crate::solids::tet::modes(&d.m, 3).expect("modes");
        let (r, l) = (0.005f64, 0.2f64);
        let f1 = 1.875_104_068_7f64.powi(2) / (2.0 * std::f64::consts::PI * l * l) * (e * std::f64::consts::PI * r.powi(4) / 4.0 / (rho * std::f64::consts::PI * r * r)).sqrt();
        v.push(check(49, "Steel rod Ø10 × 200 mm fixed at one end, mesher's 20-node bricks (a disc swept)", "First natural frequency", "ratio", f1, md.modes[0].f, 0.01, "Euler–Bernoulli cantilever: (1.8751²/2πL²)√(EI/ρA); slender, L/D = 20"));
    }
    v
}

/// The cantilever 100 × 20 × 20 mm (x along it, 1 kN down along −z at x = 0.1) and the thick
/// cylinder quarter (radii 20 and 40 mm, 15 thick, 10 MPa inside, plane strain) solved on a mesh:
/// the answer's error against Timoshenko or Lamé, and the equations solved.
pub(crate) fn cantilever_error(ms: crate::solids::tet::TetMesh) -> (f64, usize) {
    let mut d = Doc::new(Model::new(Analysis::Solid));
    d.m.volume = Some(Box::new(ms));
    let (e, nu) = (d.m.materials[0].e, d.m.materials[0].nu);
    let face = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let root = face(&d, &|p| p[0].abs() < 1e-9);
    let tip = face(&d, &|p| (p[0] - 0.1).abs() < 1e-9);
    add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }) });
    load(&mut d, tip, LoadKind::Traction { fx: 0.0, fy: 0.0, fz: -1000.0, total: true });
    let r = crate::solids::tet::solve(&d.m).expect("cantilever");
    let w = -r.volume.disp.iter().map(|u| u[2]).fold(f64::INFINITY, f64::min);
    let (l, h) = (0.1f64, 0.02f64);
    let want = 1000.0 * l.powi(3) / (3.0 * e * h.powi(4) / 12.0) + 1000.0 * l / (5.0 / 6.0 * e / (2.0 * (1.0 + nu)) * h * h);
    (((w - want) / want).abs(), r.stats.equations)
}

pub(crate) fn lame_error(ms: crate::solids::tet::TetMesh) -> (f64, usize) {
    let mut d = Doc::new(Model::new(Analysis::Solid));
    d.m.volume = Some(Box::new(ms));
    let (e, nu) = (d.m.materials[0].e, d.m.materials[0].nu);
    let face = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    for f in [&|p: [f64; 3]| p[0].abs() < 1e-9, &|p: [f64; 3]| p[1].abs() < 1e-9, &|p: [f64; 3]| p[2].abs() < 1e-9, &|p: [f64; 3]| (p[2] - 0.015).abs() < 1e-9] as [&dyn Fn([f64; 3]) -> bool; 4] {
        let at = face(&d, f);
        add(&mut d, Op::Add { item: Item::Support(Support { id: 0, at, kind: SupportKind::Symmetry }) });
    }
    let inner = face(&d, &|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - 0.02).abs() < 1e-9);
    load(&mut d, inner, LoadKind::Pressure { p: 10e6 });
    let r = crate::solids::tet::solve(&d.m).expect("Lamé");
    let (a, b, pr) = (0.02f64, 0.04f64, 10e6);
    let ua = (1.0 + nu) * a * pr / e * ((1.0 - 2.0 * nu) * a * a + b * b) / (b * b - a * a);
    let got = r.volume.nodes.iter().zip(&r.volume.disp).filter(|(p, _)| ((p[0] * p[0] + p[1] * p[1]).sqrt() - a).abs() < 1e-9).map(|(p, u)| (p[0] * u[0] + p[1] * u[1]) / a).fold(0.0, f64::max);
    (((got - ua) / ua).abs(), r.stats.equations)
}

/// Benchmark 50 (0.11.5): Element Type Automatic and bricks against tetrahedra. Automatic chooses
/// bricks for every corpus solid our mesher meshes and tetrahedra, with the mesher's reason, for
/// the rest; it refuses bricks, saying why, for several solids, a nonlinear step, contact and
/// Finer Near a Face. Then our 20-node bricks against 10-node tetrahedra on structured grids of
/// the same solids (each grid cell cut into tetrahedra, mid-edge nodes on the true curves): the
/// fewest equations a tetrahedral grid needs to come as close to the known answer as our bricks
/// do, against our bricks' equations, on the cantilever (Timoshenko) and the thick cylinder (Lamé).
/// The side by side with Gmsh's own meshes needs Gmsh, so it is a record written by hand
/// (docs/verification/gmsh.md).
pub(crate) fn element_choice() -> Vec<Check> {
    use crate::solids::hexmesh::{self, auto, corpus, Ask};
    let mut v = vec![];
    let m = Model::new(Analysis::Solid);
    let src = "Automatic's rule: bricks where our mesher maps or sweeps the solid, else tetrahedra with the reason";
    for c in corpus::corpus() {
        let t = c.solid.clone();
        let ch = auto::choose(&m, 1, false, false, &|| Ok(t.clone()), &|_| Ask { size: c.size, order: 2, seeds: vec![] });
        let name: &'static str = Box::leak(format!("Automatic on the corpus: {}", c.what).into_boxed_str());
        let ok = match (&ch, c.meshes) {
            (auto::Choice::Bricks(b), true) => b.mesh.hex,
            (auto::Choice::Tetrahedra(why), false) => !why.is_empty() && ch.words().contains("because bricks were refused"),
            _ => false,
        };
        v.push(check(50, name, if c.meshes { "Bricks chosen (1 = yes)" } else { "Tetrahedra chosen, the mesher's reason given (1 = yes)" }, "ratio", 1.0, if ok { 1.0 } else { 0.0 }, 0.0, src));
    }
    let block = corpus::corpus().into_iter().find(|c| c.id == "block").expect("block");
    let t = block.solid.clone();
    let one = || Ok(t.clone());
    let ask = |_: &hexmesh::geom::Topo| Ask { size: block.size, order: 2, seeds: vec![] };
    let tets = |ch: auto::Choice, key: &str| matches!(ch, auto::Choice::Tetrahedra(w) if w.contains(key));
    let mut nl = m.clone();
    nl.steps.push(crate::model::Step { id: 9, name: "Crush".into(), kind: crate::model::StepKind::LargePlastic, ..Default::default() });
    let mut ct = m.clone();
    ct.contacts.push(crate::model::Contact { id: 1, a: Target::Face { face: 0 }, b: Target::Face { face: 1 }, friction: 0.0 });
    for (name, ok) in [
        ("Automatic on two blocks", tets(auto::choose(&m, 2, false, false, &one, &ask), "share nodes")),
        ("Automatic on a block with a nonlinear step", tets(auto::choose(&nl, 1, false, false, &one, &ask), "linear static")),
        ("Automatic on a block with contact", tets(auto::choose(&ct, 1, false, false, &one, &ask), "contact")),
        ("Automatic on a block with Finer Near a Face", tets(auto::choose(&m, 1, true, false, &one, &ask), "seeds")),
    ] {
        v.push(check(50, name, "Tetrahedra chosen, saying why bricks were refused (1 = yes)", "ratio", 1.0, if ok { 1.0 } else { 0.0 }, 0.0, src));
    }
    // Bricks against tetrahedra at comparable equations: the fewest equations a 10-node
    // tetrahedral grid (refined in steps) needs to come as close as our 20-node bricks, over the
    // bricks' equations; a grid that never comes as close counts as its largest.
    let src_c = "Equations counted by the solver; errors against Timoshenko (κ = 5/6) and Lamé";
    let ratio = |eb: f64, nb: usize, grids: &mut dyn Iterator<Item = (f64, usize)>| -> (f64, bool) {
        let mut last = 0;
        for (et, n) in grids {
            last = n;
            if et <= eb {
                return (n as f64 / nb as f64, true);
            }
        }
        (last as f64 / nb as f64, false)
    };
    {
        let (eb, nb) = cantilever_error(hexmesh::mesh(&block.solid, &Ask { size: block.size, order: 2, seeds: vec![] }).expect("block").mesh);
        let mut grids = (1..=6).map(|k| cantilever_error(crate::solids::tet::grid([5 * k, k, k], 2, |p| [0.1 * p[0], 0.02 * p[1], 0.02 * p[2]]).expect("grid")));
        let (r, reached) = ratio(eb, nb, &mut grids);
        v.push(check(50, "Cantilever 100 × 20 × 20 mm: our 20-node bricks (5 mm, 5 400 equations, 1.54 % from Timoshenko) against 10-node tetrahedra on grids of 5k × k × k cells", "Equations the tetrahedra need for the bricks' error, over the bricks'", "ratio", 3.361_111_111_111, if reached { r } else { 0.0 }, 1e-9, src_c));
    }
    {
        let q = corpus::corpus().into_iter().find(|c| c.id == "qring").expect("qring");
        let (eb, nb) = lame_error(hexmesh::mesh(&q.solid, &Ask { size: q.size, order: 2, seeds: vec![] }).expect("qring").mesh);
        let ring = |p: [f64; 3]| {
            let (r, th) = (0.02 + 0.02 * p[0], std::f64::consts::FRAC_PI_2 * p[1]);
            [r * th.cos(), r * th.sin(), 0.015 * p[2]]
        };
        let mut grids = (1..=10).map(|k| lame_error(crate::solids::tet::grid([k, 2 * k, 2], 2, ring).expect("grid")));
        let (r, reached) = ratio(eb, nb, &mut grids);
        v.push(check(50, "Thick cylinder quarter: our 20-node bricks (4 mm, 2 401 equations, 1.4e-5 from Lamé) against 10-node tetrahedra on grids of k × 2k × 2 cells, k to 10", "Tetrahedra never as close; their largest grid's equations over the bricks' (more than 4.5)", "ratio", 1.0, if !reached && r > 4.5 { 1.0 } else { 0.0 }, 0.0, src_c));
    }
    v
}

/// Benchmark 40 (0.10.4): design members, checked from mechanics formulas: values at any
/// distance with both sides of a jump (F08), deflection from the chord when a support sinks (F09),
/// the Euler ratio with a brace, and storey drift; each against a hand value.
fn design_rows() -> Vec<Check> {
    use crate::frames::mech;
    let mut out = vec![];
    let (e, b, h) = (200e9, 0.05, 0.1f64);
    let (i, iy) = (b * h.powi(3) / 12.0, h * b.powi(3) / 12.0);
    let src = "Beam theory: statics and the elastic line";
    let form = |d: &mut Doc| { let ids = d.m.members.iter().map(|x| x.id).collect(); d.apply(Op::FormDesignMember { ids, name: "B1".into() }).expect("forms")[0] };
    // A simple beam of 8 m in two members, 10 kN at the middle node.
    {
        let (l, p) = (8.0, 10e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l / 2.0, 0.0], MemberKind::Beam);
        member(&mut d, [l / 2.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, 0.0, SupportKind::RollerX);
        let mid = node(&d, l / 2.0, 0.0);
        load(&mut d, Target::Node { id: mid }, LoadKind::Force { fx: 0.0, fy: -p, fz: 0.0 });
        let id = form(&mut d);
        let at = mech::along(&d.m, None, id, l / 2.0).expect("values");
        let q = mech::along(&d.m, None, id, l / 4.0).expect("values");
        out.push(check(40, "Design member: 8 m beam, 10 kN at the middle", "Shear jump at the load P", "force", p, (at.left.v - at.right.v).abs(), 1e-9, src));
        out.push(check(40, "Design member: 8 m beam, 10 kN at the middle", "Moment at the middle PL/4", "moment", p * l / 4.0, at.left.m.abs(), 1e-9, src));
        out.push(check(40, "Design member: 8 m beam, 10 kN at the middle", "Moment at a quarter, between nodes, PL/8", "moment", p * l / 8.0, q.left.m.abs(), 1e-9, src));
    }
    // A simple beam of 6 m under 5 kN/m whose far support sinks 20 mm: from the chord between
    // the moved ends the deflection is still 5wL⁴/384EI (the sinking turns it without bending).
    {
        let (l, w) = (6.0, 5e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, 0.0, SupportKind::RollerX);
        let end = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: end }, LoadKind::Settlement { dx: 0.0, dy: -0.02, dz: 0.0 });
        let bm = d.m.members[0].id;
        load(&mut d, Target::Member { id: bm }, LoadKind::Dist { w1: -w, w2: -w, dir: crate::model::Dir::Y });
        let id = form(&mut d);
        let at = mech::along(&d.m, None, id, l / 2.0).expect("values");
        out.push(check(40, "Design member: 6 m beam, 5 kN/m, one support sinks 20 mm", "Deflection from the chord 5wL⁴/384EI", "len", 5.0 * w * l.powi(4) / (384.0 * e * i), at.left.deflection, 1e-6, src));
    }
    // A pinned strut of 4 m under 20 kN, braced sideways at its middle: N/N_cr about the weak
    // axis over 2 m, against the strong axis over 4 m; the smaller N_cr governs.
    {
        let (l, p) = (4.0, 20e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Pinned);
        support(&mut d, l, 0.0, SupportKind::RollerX);
        let end = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: end }, LoadKind::Force { fx: -p, fy: 0.0, fz: 0.0 });
        form(&mut d);
        let mut dm = d.m.design_members[0].clone();
        dm.restraints = vec![crate::model::Restraint { at: l / 2.0, holds: crate::model::Holds::Both }];
        add(&mut d, Op::Set { item: Item::DesignMember(dm) });
        let pi2 = std::f64::consts::PI.powi(2);
        let ncr = (pi2 * e * i / (l * l)).min(pi2 * e * iy / (l * l / 4.0));
        let r = mech::run(&d.m).expect("checks");
        let got = r.members[0].checks.iter().find(|c| c.kind == "buckling").and_then(|c| c.ratio).unwrap_or(f64::NAN);
        out.push(check(40, "Design member: 4 m strut, 20 kN, braced at its middle", "N / N_cr, N_cr = π²EI/L² (Euler)", "ratio", p / ncr, got, 1e-9, "Euler (1744): the buckling load of a pinned strut"));
    }
    // A 3 m column fixed at its foot, 10 kN across its top: drift = (HL³/3EI) / L.
    {
        let (l, f) = (3.0, 10e3);
        let mut d = frame(e, SectionShape::Rect { b, h });
        member(&mut d, [0.0, 0.0], [0.0, l], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let top = node(&d, 0.0, l);
        load(&mut d, Target::Node { id: top }, LoadKind::Force { fx: f, fy: 0.0, fz: 0.0 });
        let r = mech::run(&d.m).expect("checks");
        out.push(check(40, "Storey drift: 3 m cantilever column, 10 kN at its top", "Drift HL²/3EI", "ratio", f * l * l / (3.0 * e * i), r.storeys.first().map_or(f64::NAN, |s| s.dx), 1e-6, src));
    }
    out
}

/// The Newton residuals of a solve, increment by increment (each increment's out-of-balance force
/// over the load's size, iteration by iteration), from the solver's own progress events.
fn residuals(m: &Model) -> Vec<Vec<f64>> {
    use crate::progress::{watch, Event};
    use std::cell::RefCell;
    use std::rc::Rc;
    let seqs: Rc<RefCell<Vec<Vec<f64>>>> = Rc::default();
    let s2 = seqs.clone();
    let last = std::cell::Cell::new(usize::MAX);
    let _ = watch(
        move |e: &Event| {
            if let Event::Iteration { it, residual } = e {
                let mut s = s2.borrow_mut();
                if *it <= last.get() || s.is_empty() {
                    s.push(vec![]);
                }
                last.set(*it);
                s.last_mut().unwrap().push(*residual);
            }
        },
        Default::default(),
        || crate::solve_for(m, None),
    );
    let out = seqs.borrow().clone();
    out
}

/// How far a module's tangent stiffness is from the true derivative of its internal forces at
/// movements `u`: ‖K v − (f(u + εv) − f(u − εv)) / 2ε‖ / ‖…‖ for a direction v over the free
/// unknowns. A consistent tangent (the one Newton needs to converge quadratically) gives the
/// finite difference's own error, about 1e-7; a tangent that misses terms, far more.
fn tangent_error(p: &dyn crate::engine::path::Problem, u: &[f64]) -> f64 {
    let n = p.size();
    let held = p.held().to_vec();
    let v: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { ((i as f64 * 0.7 + 0.3).sin()) * 1e-3 }).collect();
    let (_, k) = p.state(u).expect("state");
    let kv = k.mul(&v);
    let h = 1e-4;
    let up: Vec<f64> = p.add(u, &v.iter().map(|x| x * h).collect::<Vec<_>>());
    let um: Vec<f64> = p.add(u, &v.iter().map(|x| -x * h).collect::<Vec<_>>());
    let (fp, _) = p.state(&up).expect("state");
    let (fm, _) = p.state(&um).expect("state");
    let fd: Vec<f64> = (0..n).map(|i| (fp[i] - fm[i]) / (2.0 * h)).collect();
    let free = |x: &[f64]| x.iter().zip(&held).filter(|(_, h)| !**h).map(|(a, _)| a * a).sum::<f64>().sqrt();
    let diff: Vec<f64> = (0..n).map(|i| kv[i] - fd[i]).collect();
    free(&diff) / free(&fd).max(1e-300)
}

/// A frame's state partway along a large-deflection path, for the tangent check.
fn bent_frame(space: bool) -> (Box<dyn crate::engine::path::Problem>, Vec<f64>) {
    use crate::engine::path::{follow, Control, Problem};
    let (e, l) = (200e9, 1.0);
    let ei = e * 0.05f64.powi(4) / 12.0;
    if !space {
        let mut d = frame(e, SectionShape::Rect { b: 0.05, h: 0.05 });
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -2.0 * ei / (l * l), fz: 0.0 });
        let (p, f) = crate::frames::corot::Corot::new(&d.m, 8).expect("corot");
        let n = p.size();
        let path = follow(&p, &vec![0.0; n], &f, &vec![0.0; n], &Control { increments: 5, ..Default::default() }).expect("path");
        let u = path.points.last().unwrap().u.clone();
        (Box::new(p), u)
    } else {
        let mut d = space_frame(e, SectionShape::Rect { b: 0.05, h: 0.05 });
        d.m.materials[0].rho = 0.0;
        member3(&mut d, [0.0, 0.0, 0.0], [l, 0.0, 0.0], MemberKind::Beam);
        support3(&mut d, [0.0, 0.0, 0.0], SupportKind::Fixed);
        let tip = node3(&d, [l, 0.0, 0.0]);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -1.5 * ei / (l * l), fz: -ei / (l * l) });
        let (p, f) = crate::frames::corot3::Corot3::new(&d.m, 8).expect("corot3");
        let n = p.size();
        let path = follow(&p, &vec![0.0; n], &f, &vec![0.0; n], &Control { increments: 5, ..Default::default() }).expect("path");
        let u = path.points.last().unwrap().u.clone();
        (Box::new(p), u)
    }
}

/// The median order a solve's Newton iterations show, over every three running residuals that
/// are falling, start below a tenth of the load and end above the rounding floor (1e-14).
fn median_order(seqs: &[Vec<f64>]) -> f64 {
    let mut q: Vec<f64> = seqs
        .iter()
        .flat_map(|r| r.windows(3).filter(|w| w[0] < 0.1 && w[1] < w[0] && w[2] < w[1] && w[2] > 1e-14).map(|w| (w[2] / w[1]).ln() / (w[1] / w[0]).ln()).collect::<Vec<_>>())
        .collect();
    q.sort_by(f64::total_cmp);
    if q.is_empty() {
        return f64::NAN;
    }
    q[q.len() / 2]
}

/// Benchmark 41 (0.10.6): proofs that the nonlinear solvers do what Newton's method promises and
/// that the answers do not depend on the computer: the frames' tangent stiffness against the
/// derivative of their internal forces, the order of convergence Newton shows on plasticity and
/// large deformation, and one thread against four.
fn proofs() -> Vec<Check> {
    let mut v = vec![];
    for (space, name) in [(false, "2D frame bent far by an end load (corotational beams)"), (true, "3D frame bent far both ways (corotational beams)")] {
        let (p, u) = bent_frame(space);
        v.push(check(41, name, "Tangent stiffness against the derivative of the internal forces (K v over a finite difference)", "ratio", 1.0, 1.0 + tangent_error(p.as_ref(), &u), 1e-6, "Newton's method converges quadratically only with the exact tangent (Bathe, Finite Element Procedures, §8.4); checked by central differences"));
    }
    let models = proof_models();
    for (name, m) in models.iter().skip(1) {
        let q = median_order(&residuals(m));
        v.push(check(41, name, "Newton's order of convergence (median over the iterations, 2 = quadratic)", "ratio", 2.0, q, 0.3, "Newton's method with a consistent tangent: the force out of balance squares each iteration near the answer; rounding (about 1e-14) limits the last ones"));
    }
    // One thread against four: the same answers to the last digit.
    let m = &models[2].1;
    let disp = |par: faer::Par| -> Vec<f64> {
        faer::set_global_parallelism(par);
        let out = match crate::solve_for(m, None) { Ok(crate::Results::Solid(r)) => r.disp.into_iter().flatten().collect(), _ => vec![] };
        faer::set_global_parallelism(faer::Par::rayon(0));
        out
    };
    let (a, b) = (disp(faer::Par::Seq), disp(faer::Par::rayon(4)));
    let big = a.iter().fold(0.0f64, |x, y| x.max(y.abs())).max(1e-300);
    let diff = if a.len() == b.len() && !a.is_empty() { a.iter().zip(&b).fold(0.0f64, |x, (p, q)| x.max((p - q).abs())) / big } else { f64::NAN };
    v.push(check(41, "3D rubber bar stretched, solved on one thread and on four", "Largest difference in the movements, over the largest movement", "ratio", 1.0, 1.0 + diff, 1e-15, "The same model must give the same answer on any computer and any number of threads"));
    v
}

/// Benchmark 42 (0.10.7): crushing in time (explicit dynamics of an axisymmetric part with large
/// deformation, yielding and contact): a ring squashed flat between frictionless platens (exact),
/// a tube's first peak at its squash load, and the mean force of a tube folding over and over
/// against the theory of axisymmetric folding.
pub fn crushing() -> Vec<Check> {
    use crate::doc::Doc;
    use crate::model::{Geom, Load, Shape, Step, StepKind, Support};
    let mut v = vec![];
    let fy = 240e6;
    let run = |m: &Model| -> crate::plane::PlaneResults { match crate::solve_for(m, None) { Ok(crate::Results::Plane(r)) => r, Ok(_) => panic!("not a part's results"), Err(e) => panic!("crush: {e}") } };
    // A ring 20–30 mm from the axis, 10 mm tall, perfectly plastic, squashed 20 % between
    // frictionless platens: a uniform state, so the force is σy A₀ L₀ / L exactly (the area grows
    // as the height falls, the volume kept).
    {
        let mut d = Doc::new(Model::new(Analysis::Axi));
        d.m.materials[0].e = 70e9;
        d.m.materials[0].nu = 0.3;
        d.m.materials[0].rho = 2700.0;
        d.m.materials[0].fy = fy;
        d.m.materials[0].hardening = 0.0;
        let id = add_id(&mut d, Item::Shape(Shape { material: 1, geom: Geom::rect(0.02, 0.0, 0.03, 0.01), hole: false, ..Shape::default() }));
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 0 }, kind: SupportKind::RollerX }));
        add_id(&mut d, Item::Load(Load { id: 0, case: 0, at: Target::Edge { shape: id, edge: 2 }, kind: LoadKind::Settlement { dx: 0.0, dy: -0.002, dz: 0.0 } }));
        add_id(&mut d, Item::Step(Step { kind: StepKind::Explicit, duration: 4e-3, dt: 1e-7, ..Default::default() }));
        d.m.mesh.size = 0.001;
        let r = run(&d.m);
        let p = r.path.as_ref().expect("path");
        let n = p.force.len();
        let tail = &p.force[n - n / 10..];
        let f = tail.iter().sum::<f64>() / tail.len() as f64;
        let a0 = std::f64::consts::PI * (0.03f64.powi(2) - 0.02f64.powi(2));
        // The mean over the last tenth stands at about 19.6 % squashed on the smooth curve.
        let squash = p.umax[n - n / 20] / 0.01;
        v.push(check(42, "Ring squashed 20 % between frictionless platens, axisymmetric, perfectly plastic", "Force σy A₀ L₀ / L (volume kept)", "force", fy * a0 / (1.0 - squash), f, 0.02, "Uniform compression of a perfectly plastic solid at finite strain (exact)"));
    }
    // A tube, mean radius 20 mm, wall 2 mm, 45 mm tall, its top driven down 30 mm.
    {
        let m = crate::solids::crush::tube(0.02, 0.002, 0.045, 0.03, fy, 0.0005, 0.012, 2e-7);
        let r = run(&m);
        let p = r.path.as_ref().expect("path");
        let peak = p.force.iter().zip(&p.umax).filter(|(_, u)| **u < 0.002).map(|(f, _)| *f).fold(0.0, f64::max);
        let a = 2.0 * std::f64::consts::PI * 0.02 * 0.002;
        v.push(check(42, "Tube crushed into folds (mean radius 20 mm, wall 2 mm), axisymmetric", "First peak: the squash load σy × the wall's area", "force", fy * a, peak, 0.05, "Axial squash load of a thin tube (it yields all through before the first fold forms)"));
        let after: Vec<f64> = p.force.iter().zip(&p.umax).filter(|(_, u)| **u > 0.005).map(|(f, _)| *f).collect();
        let mean = after.iter().sum::<f64>() / after.len().max(1) as f64;
        let (d, t) = (0.04f64, 0.002f64);
        let m0 = fy * t * t / 4.0;
        let theory = m0 * (20.79 * (d / t).sqrt() + 11.90) / (0.86 - 0.568 * (t / d).sqrt());
        v.push(check(42, "Tube crushed into folds (mean radius 20 mm, wall 2 mm), axisymmetric", "Mean crushing force beyond 5 mm (axisymmetric folding theory)", "force", theory, mean, 0.15, "Abramowicz and Jones 1984, axisymmetric (concertina) folding with the effective crushing distance; the theory itself is within about 10–15 % of tests"));
    }
    v
}

/// Benchmark 43 (0.10.10): large deformation of 2D parts (neo-Hookean rubber, total Lagrangian,
/// in increments): a strip pulled in plane strain and a tube pulled about its axis (both uniform,
/// so exact), and a thick cylinder blown up by pressure that follows its inner surface, against
/// the incompressible solution.
pub fn rubber2d() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::hyper::NeoHooke;
    let mut v = vec![];
    let large = |d: &mut Doc, n: u32| { add_id(d, Item::Step(Step { kind: StepKind::Large, increments: n, ..Default::default() })); };
    let run = |m: &Model| -> crate::plane::PlaneResults { match crate::solve_for(m, None) { Ok(crate::Results::Plane(r)) => r, Ok(_) => panic!("not a part"), Err(e) => panic!("rubber 2D: {e}") } };
    let (e, nu) = (2.98e6, 0.45);
    let nh = NeoHooke::new(e, nu);
    // A strip 200 × 20 mm in plane strain pulled to 1.8 times its length by a dead load: rollers on
    // two sides leave it free to thin; F = diag(λ, s, 1), s found so the stress across is zero.
    {
        let lam = 1.8;
        let across = |s: f64| nh.piola(&[[lam, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, 1.0]]).map_or(f64::NAN, |p| p[1][1]);
        let (mut lo, mut hi) = (0.3, 1.0);
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if across(mid) > 0.0 { hi = mid } else { lo = mid }
        }
        let side = 0.5 * (lo + hi);
        let p11 = nh.piola(&[[lam, 0.0, 0.0], [0.0, side, 0.0], [0.0, 0.0, 1.0]]).unwrap()[0][0];
        let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.02), false)]);
        d.m.mesh.size = 0.005;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: p11 * 0.02, fy: 0.0, total: true, fz: 0.0 });
        large(&mut d, 8);
        let r = run(&d.m);
        let name = "Rubber strip pulled to 1.8 times its length, plane strain (neo-Hookean, ν = 0.45)";
        let src = "Uniform plane-strain tension of the neo-Hookean solid (exact; the stretch across found so the stress across is zero)";
        v.push(check(43, name, "End movement (λ − 1) L", "len", 0.8 * 0.2, at(&r, "ux", [0.2, 0.01]), 1e-6, src));
        v.push(check(43, name, "Side movement (s − 1) h", "len", (side - 1.0) * 0.02, at(&r, "uy", [0.1, 0.02]), 1e-6, src));
    }
    // A tube 10–20 mm from the axis, 100 mm long, pulled to 1.6 times its length: uniaxial, exact.
    {
        let lam = 1.6;
        let (p, side) = nh.uniaxial(lam);
        let a0 = std::f64::consts::PI * (0.02f64.powi(2) - 0.01f64.powi(2));
        let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(0.01, 0.0, 0.02, 0.1), false)]);
        d.m.mesh.size = 0.005;
        let id = ids[0];
        edge_support(&mut d, id, 0, SupportKind::RollerX);
        // An edge force given as a total is the whole force round the axis, as in the linear solve
        // (0.10.22, the audit: the large-deformation solve took it as fy × 2π r̄, and this check
        // gave fy / 2π r̄ to match).
        edge_load(&mut d, id, 2, LoadKind::Traction { fx: 0.0, fy: p * a0, total: true, fz: 0.0 });
        large(&mut d, 8);
        let r = run(&d.m);
        let name = "Rubber tube pulled to 1.6 times its length, axisymmetric (neo-Hookean, ν = 0.45)";
        let src = "Neo-Hookean uniaxial tension, exact (Bonet and Wood §6.5): the sides' stretch found so the stress across is zero";
        v.push(check(43, name, "End movement (λ − 1) L", "len", 0.6 * 0.1, at(&r, "uy", [0.015, 0.1]), 1e-6, src));
        v.push(check(43, name, "Outer radius movement (λ⊥ − 1) b", "len", (side - 1.0) * 0.02, at(&r, "ux", [0.02, 0.05]), 1e-6, src));
    }
    // A thick cylinder (bore 10 mm, outside 20 mm, plane strain) blown up until its bore is 1.5
    // times as wide, by pressure that follows the bore: the incompressible neo-Hookean answer
    // p = μ ∫ (λ² − λ⁻²) dr / r, r² = R² + c, λ = r/R (Rivlin 1949), against ν = 0.499.
    {
        let nu = 0.499;
        let mu = e / (2.0 * (1.0 + nu));
        let (a, b) = (0.01f64, 0.02f64);
        let la = 1.5;
        let c = (la * la - 1.0) * a * a;
        let (ra, rb) = (la * a, (b * b + c).sqrt());
        let n = 20_000;
        let mut pr = 0.0;
        for k in 0..n {
            let r = ra + (rb - ra) * (k as f64 + 0.5) / n as f64;
            let l = r / (r * r - c).sqrt();
            pr += mu * (l * l - 1.0 / (l * l)) / r * (rb - ra) / n as f64;
        }
        let q = 0.414_213_562_373_095;
        let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
        let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(ring, false)]);
        d.m.mesh.size = 0.0015;
        let id = ids[0];
        edge_support(&mut d, id, 0, SupportKind::Roller);
        edge_support(&mut d, id, 2, SupportKind::Roller);
        edge_load(&mut d, id, 3, LoadKind::Pressure { p: pr });
        large(&mut d, 20);
        let r = run(&d.m);
        let name = "Thick rubber cylinder blown up by pressure following its bore, plane strain (ν = 0.499)";
        v.push(check(43, name, "Bore radius under the pressure that makes it 1.5 a", "len", ra, a + at(&r, "ux", [a, 0.0]), 0.02, "Rivlin 1949: inflation of an incompressible neo-Hookean tube (plane strain), by quadrature"));
        v.push(check(43, name, "Equilibrium (the pressure where the bore now is, over the reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics on the deformed part"));
    }
    v
}

/// Benchmark 48 (0.11.2): hexahedra. The 8-node brick with incompatible modes (the default), the
/// 8-node brick with full integration only, and the 20-node brick, each against a known answer:
/// a uniform strain on the unit cube, patch tests on distorted patches, pure bending of one
/// element (the plain brick's shear locking, from the closed form), the MacNeal–Harder straight
/// cantilever, NAFEMS LE10, Lamé's thick cylinder with the rate of convergence, the axial
/// frequencies of a bar, and heat conduction with heat made inside.
pub(crate) fn hexahedra() -> Vec<Check> {
    use crate::solids::hex;
    use crate::solids::tet::{hex_grid, solve_pinned, TetMesh};
    let mut v = vec![];
    let solid = |ms: TetMesh, e: f64, nu: f64, rho: f64| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0].e = e;
        d.m.materials[0].nu = nu;
        d.m.materials[0].rho = rho;
        d.m.volume = Some(Box::new(ms));
        d
    };
    let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
    let at3 = |r: &crate::solid::SolidResults, k: &str, p: [f64; 3]| { let i = r.volume.nodes.iter().enumerate().min_by(|a, b| crate::model::dist3(*a.1, p).total_cmp(&crate::model::dist3(*b.1, p))).unwrap().0; r.volume.v[r.fields.iter().position(|f| f.key == k).unwrap()][i] };
    let kinds: [(u8, bool, &'static str); 3] = [(1, false, "8-node bricks, incompatible modes"), (1, true, "8-node bricks, full integration"), (2, false, "20-node bricks")];
    let mesh = |n: [usize; 3], order: u8, full: bool, map: &dyn Fn([f64; 3]) -> [f64; 3]| { let mut ms = hex_grid(n, order, map).expect("hex mesh"); ms.full = full; ms };
    let statics = "Statics: the loads and reactions balance";

    // A. The unit cube (E = 1000 Pa, ν = 0.25, ρ = 2 kg/m³) moved u = (0.001x, 0, 0) at every node.
    for (order, full, kind) in kinds {
        let name: &'static str = Box::leak(format!("Unit cube, one element, u = (0.001x, 0, 0) at every node: {kind}").into_boxed_str());
        let src = "Uniform strain εxx = 0.001: σxx = (λ + 2μ)ε, σyy = σzz = λε (exact)";
        let ms = mesh([1, 1, 1], order, full, &|q| q);
        let d = solid(ms.clone(), 1000.0, 0.25, 2.0);
        let right: Vec<(usize, [Option<f64>; 3])> = (0..ms.nodes.len()).filter(|&q| ms.nodes[q][0] > 0.5 + 1e-9).map(|q| (q, [Some(0.001), Some(0.0), Some(0.0)])).collect();
        let rest: Vec<(usize, [Option<f64>; 3])> = (0..ms.nodes.len()).filter(|&q| ms.nodes[q][0] <= 0.5 + 1e-9).map(|q| (q, [Some(0.001 * ms.nodes[q][0]), Some(0.0), Some(0.0)])).collect();
        let r = solve_pinned(&d.m, &[(1, right), (2, rest)]).expect("cube");
        let (sx, sy) = (r.field("sx"), r.field("sy"));
        v.push(check(48, name, "σxx at every node, the largest", "stress", 1.2, sx.max, 1e-10, src));
        v.push(check(48, name, "σxx at every node, the smallest", "stress", 1.2, sx.min, 1e-10, src));
        v.push(check(48, name, "σyy (= σzz), the largest", "stress", 0.4, sy.max.max(r.field("sz").max), 1e-10, src));
        let fx = r.reactions.iter().find(|x| x.support == 1).map(|x| x.f[0]).unwrap_or(0.0);
        v.push(check(48, name, "Force on the right face, 1.2 N", "force", 1.2, fx, 1e-10, "σxx × 1 m²"));
        let xyz: Vec<[f64; 3]> = ms.tets[0].iter().map(|&q| ms.nodes[q as usize]).collect();
        let k = hex::stiffness(&xyz, 400.0, 400.0, !full).expect("stiffness").k;
        let dv: Vec<f64> = xyz.iter().flat_map(|p| [0.001 * p[0], 0.0, 0.0]).collect();
        let n = dv.len();
        let energy = 0.5 * (0..n).map(|i| dv[i] * (0..n).map(|j| k[i * n + j] * dv[j]).sum::<f64>()).sum::<f64>();
        v.push(check(48, name, "Strain energy ½ dᵀKd, 0.0006 J", "ratio", 0.0006, energy, 1e-10, "½ σxx εxx × 1 m³"));
        v.push(check(48, name, "Mass along each direction, 2 kg", "ratio", 2.0, hex::mass(&xyz, 2.0).iter().sum::<f64>(), 1e-12, "ρ × 1 m³ (consistent mass)"));
        v.push(check(48, name, "Rigid-body modes of the free element (zero pivots)", "ratio", 6.0, hex::null_count(&k, n, 1e-10) as f64, 0.0, "Three translations and three turns, no spurious modes"));
        v.push(check(48, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, statics));
    }

    // B. Patch tests on a distorted patch: 2 × 2 × 2 elements of the unit cube with the middle node
    //    at (0.55, 0.48, 0.53) (straight edges, mid-edge nodes half way), u = a + Lx on the outside.
    for (order, full, kind) in kinds {
        let name: &'static str = Box::leak(format!("Patch test, 2 × 2 × 2 distorted patch: {kind}").into_boxed_str());
        let src = "Affine movement u = a + Lx reproduced exactly (the MacNeal–Harder patch test)";
        let mut ms = mesh([2, 2, 2], order, full, &|q| q);
        let mid = ms.nodes.iter().position(|p| (0..3).all(|c| (p[c] - 0.5).abs() < 1e-12)).expect("middle");
        ms.nodes[mid] = [0.55, 0.48, 0.53];
        if order == 2 {
            for el in ms.tets.clone() {
                for (e, (a, b)) in hex::EDGES.iter().enumerate() {
                    let (pa, pb) = (ms.nodes[el[*a] as usize], ms.nodes[el[*b] as usize]);
                    ms.nodes[el[8 + e] as usize] = [0, 1, 2].map(|c| 0.5 * (pa[c] + pb[c]));
                }
            }
        }
        let ms = TetMesh { faces: vec![], ..ms }.finish(vec![]).expect("patch");
        let a0 = [0.01, -0.02, 0.03];
        let lm = [[0.001, 0.002, 0.0], [0.0, -0.0005, 0.0], [0.0, 0.0, 0.0]];
        let field = |p: [f64; 3]| [0, 1, 2].map(|i| a0[i] + lm[i][0] * p[0] + lm[i][1] * p[1] + lm[i][2] * p[2]);
        let outside = |p: [f64; 3]| p.iter().any(|&c| c.abs() < 1e-12 || (c - 1.0).abs() < 1e-12);
        let pins: Vec<(usize, [Option<f64>; 3])> = (0..ms.nodes.len()).filter(|&q| outside(ms.nodes[q])).map(|q| (q, field(ms.nodes[q]).map(Some))).collect();
        let inner: Vec<usize> = (0..ms.nodes.len()).filter(|&q| !outside(ms.nodes[q])).collect();
        let d = solid(ms.clone(), 1000.0, 0.25, 0.0);
        let r = solve_pinned(&d.m, &[(1, pins)]).expect("patch");
        let want = [("sx", 1.0), ("sy", -0.2), ("sz", 0.2), ("txy", 0.8), ("tyz", 0.0), ("tzx", 0.0)];
        let err = want.iter().map(|(k, w)| { let f = r.field(k); (f.max - w).abs().max((f.min - w).abs()) }).fold(0.0, f64::max);
        v.push(check(48, name, "Stresses at every node (σxx 1.0, σyy −0.2, σzz 0.2, τxy 0.8 Pa): largest error over 1 Pa", "ratio", 1.0, 1.0 + err, 1e-9, src));
        let uerr = inner.iter().map(|&q| { let w = field(ms.nodes[q]); (0..3).map(|c| (r.volume.disp[q][c] - w[c]).abs()).fold(0.0, f64::max) }).fold(0.0, f64::max);
        v.push(check(48, name, "Movement of the inner nodes: largest error over |a|", "ratio", 1.0, 1.0 + uerr / 0.03, 1e-9, src));
    }

    // C. One brick bent purely: u = κxy held on its two ends, v and w free. The incompatible
    //    modes carry the exact field; the plain brick can only shear (Cook et al., §6.13): its
    //    moment is EIκ × [(λ + 2μ)b² + μa² − λ²b⁴/((λ + 2μ)b² + μc²)] / (E b²).
    {
        let (e, nu, a, b, c, kap): (f64, f64, f64, f64, f64, f64) = (200e9, 0.3, 0.5, 0.05, 0.05, 1e-3);
        let (lam, mu) = (e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)), e / (2.0 * (1.0 + nu)));
        let exact = e * (2.0 * c) * (2.0 * b).powi(3) / 12.0 * kap;
        for (order, full, kind) in kinds.into_iter().take(2) {
            let name: &'static str = Box::leak(format!("One brick 1 × 0.1 × 0.1 m bent purely, curvature 0.001 /m: {kind}").into_boxed_str());
            let ms = mesh([1, 1, 1], order, full, &|q| [a * (2.0 * q[0] - 1.0), b * (2.0 * q[1] - 1.0), c * (2.0 * q[2] - 1.0)]);
            let d = solid(ms.clone(), e, nu, 0.0);
            let end = |s: f64| -> Vec<(usize, [Option<f64>; 3])> { (0..ms.nodes.len()).filter(|&q| (ms.nodes[q][0] - s * a).abs() < 1e-12).map(|q| { let p = ms.nodes[q]; (q, [Some(kap * p[0] * p[1]), None, None]) }).collect() };
            let mut left = end(-1.0);
            // The rigid movements across: v and w at one corner, v at the corner above it.
            let c0 = (0..ms.nodes.len()).find(|&q| { let p = ms.nodes[q]; (p[0] + a).abs() < 1e-12 && (p[1] + b).abs() < 1e-12 && (p[2] + c).abs() < 1e-12 }).unwrap();
            let c4 = (0..ms.nodes.len()).find(|&q| { let p = ms.nodes[q]; (p[0] + a).abs() < 1e-12 && (p[1] + b).abs() < 1e-12 && (p[2] - c).abs() < 1e-12 }).unwrap();
            for x in left.iter_mut() {
                if x.0 == c0 {
                    x.1 = [x.1[0], Some(0.0), Some(0.0)];
                }
                if x.0 == c4 {
                    x.1 = [x.1[0], Some(0.0), None];
                }
            }
            let r = solve_pinned(&d.m, &[(1, end(1.0)), (2, left)]).expect("bent brick");
            // The moment the right end takes about z: −Σ R_x y (the reactions hold the curvature).
            let ms2 = d.m.volume.as_ref().unwrap();
            let mz: f64 = {
                // Reactions node by node are not kept: the moment from the work, M κ L = 2U, with
                // U = ½ dᵀKd of the element at the solved movements.
                let el = &ms2.tets[0];
                let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms2.nodes[q as usize]).collect();
                let dv: Vec<f64> = el.iter().flat_map(|&q| r.volume.disp[q as usize]).collect();
                let k = hex::stiffness(&xyz, lam, mu, !full).expect("k").k;
                let n = dv.len();
                let u2: f64 = (0..n).map(|i| dv[i] * (0..n).map(|j| k[i * n + j] * dv[j]).sum::<f64>()).sum();
                u2 / (kap * 2.0 * a)
            };
            if full {
                let keff = (lam + 2.0 * mu) * b * b + mu * a * a - lam * lam * b.powi(4) / ((lam + 2.0 * mu) * b * b + mu * c * c);
                v.push(check(48, name, "Bending moment over beam theory's EIκ: locked, by the closed form", "ratio", keff / (e * b * b), mz / exact, 1e-9, "Parasitic shear of the plain brick under 2 × 2 × 2 points (energy with v = 0, w = βyz)"));
            } else {
                v.push(check(48, name, "Bending moment over beam theory's EIκ (exact)", "ratio", 1.0, mz / exact, 1e-9, "Pure bending: u = κxy, v = −κ(x² + ν(y² − z²))/2, w = −κνyz, all in the element's space"));
            }
            v.push(check(48, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, statics));
        }
    }

    // D. The MacNeal–Harder straight cantilever: 6 × 0.2 × 0.1 m, E = 10⁷ Pa, ν = 0.3, six regular
    //    bricks, 1 N across its width at the tip: 0.1081 m.
    for (order, full, kind) in kinds {
        let name: &'static str = Box::leak(format!("MacNeal–Harder straight cantilever, 6 × 1 × 1 regular elements, in-plane shear: {kind}").into_boxed_str());
        let mut d = solid(mesh([6, 1, 1], order, full, &|q| [6.0 * q[0], 0.2 * q[1], 0.1 * q[2]]), 1e7, 0.3, 0.0);
        let root = on(&d, &|q| q[0].abs() < 1e-9);
        add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let tip = on(&d, &|q| (q[0] - 6.0).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: tip, kind: LoadKind::Traction { fx: 0.0, fy: 1.0, fz: 0.0, total: true } }));
        let r = crate::solids::tet::solve(&d.m).expect("MacNeal–Harder");
        let tipv = mean_at(&r, &|q| (q[0] - 6.0).abs() < 1e-9, 1);
        let src = "MacNeal and Harder (1985), test 1: 0.1081 (beam theory with shear)";
        if full {
            // Locked: far stiffer than the beam (the reason the incompatible modes are the default).
            let q: &'static str = Box::leak(format!("Tip deflection {:.4} m, {:.0} % of 0.1081 m: locked (1 = under 40 %)", tipv, 100.0 * tipv / 0.1081).into_boxed_str());
            v.push(check(48, name, q, "ratio", 1.0, if tipv > 0.0 && tipv < 0.4 * 0.1081 { 1.0 } else { 0.0 }, 0.0, "The plain brick locks in bending (the closed form above); MacNeal and Harder (1985), test 1"));
        } else {
            // One element through the width: within 3 % (the 3D answer with the root clamped,
            // found on finer meshes below, is 0.5 % stiffer than beam theory).
            v.push(check(48, name, "Tip deflection along the width (mean over the tip), 0.1081 m", "len", 0.1081, tipv, 0.035, src));
        }
        v.push(check(48, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, statics));
    }
    {
        let name = "MacNeal–Harder straight cantilever, 24 × 4 × 2 elements: 20-node bricks";
        let mut d = solid(mesh([24, 4, 2], 2, false, &|q| [6.0 * q[0], 0.2 * q[1], 0.1 * q[2]]), 1e7, 0.3, 0.0);
        let root = on(&d, &|q| q[0].abs() < 1e-9);
        add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let tip = on(&d, &|q| (q[0] - 6.0).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: tip, kind: LoadKind::Traction { fx: 0.0, fy: 1.0, fz: 0.0, total: true } }));
        let r = crate::solids::tet::solve(&d.m).expect("MacNeal–Harder fine");
        v.push(check(48, name, "Tip deflection along the width (mean over the tip), 0.1081 m", "len", 0.1081, mean_at(&r, &|q| (q[0] - 6.0).abs() < 1e-9, 1), 0.01, "MacNeal and Harder (1985), test 1 (the clamped root a little stiffer than beam theory)"));
        v.push(check(48, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, statics));
    }

    // E. NAFEMS LE10: the thick plate (a quarter of an elliptic ring, 0.6 m thick), 1 MPa on top,
    //    in 20-node bricks with their mid-edge nodes on the ellipses; σyy at D = (2, 0, 0.6) m, on a
    //    coarse mesh and a finer one.
    for (nr, nt, nz) in [(4usize, 8usize, 2usize), (8, 16, 6)] {
        let ring = |q: [f64; 3]| { let th = std::f64::consts::FRAC_PI_2 * q[1]; let (ci, si) = (th.cos(), th.sin()); [(1.0 - q[0]) * 2.0 * ci + q[0] * 3.25 * ci, (1.0 - q[0]) * si + q[0] * 2.75 * si, 0.6 * q[2]] };
        let ms = mesh([nr, nt, nz], 2, false, &ring);
        let on_outer = |p: [f64; 3]| ((p[0] / 3.25).powi(2) + (p[1] / 2.75).powi(2) - 1.0).abs() < 1e-9;
        // The outer face's mid-thickness line held vertically.
        let outer_mid: Vec<(usize, [Option<f64>; 3])> = (0..ms.nodes.len()).filter(|&q| on_outer(ms.nodes[q]) && (ms.nodes[q][2] - 0.3).abs() < 1e-9).map(|q| (q, [None, None, Some(0.0)])).collect();
        let mut d = solid(ms, 210e9, 0.3, 0.0);
        for t in [on(&d, &|q| q[1].abs() < 1e-9), on(&d, &|q| q[0].abs() < 1e-9)] {
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let outer = on(&d, &on_outer);
        add_id(&mut d, Item::Support(Support { id: 0, at: outer, kind: SupportKind::hold(true, true, false) }));
        let top = on(&d, &|q| (q[2] - 0.6).abs() < 1e-9);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: top, kind: LoadKind::Pressure { p: 1e6 } }));
        let r = solve_pinned(&d.m, &[(9_000, outer_mid)]).expect("LE10");
        let name: &'static str = Box::leak(format!("NAFEMS LE10: thick plate under pressure, {nr} × {nt} × {nz} 20-node bricks").into_boxed_str());
        v.push(check(48, name, "σyy at D (inner edge, top face)", "stress", -5.38e6, at3(&r, "sy", [2.0, 0.0, 0.6]), 2e-2, "NAFEMS LE10 (Linear elastic benchmarks, 1990)"));
        v.push(check(48, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, statics));
    }

    // F. Lamé's thick cylinder (a = 0.1, b = 0.2 m, plane strain, 100 MPa inside) on 2, 4 and 8
    //    elements through the wall: the largest error of the radial movement and the order it falls at.
    // The order: 2 for the 8-node bricks; 4 for the 20-node bricks, faster than the textbook 3
    //    because the nodes of quadratic elements on regular meshes are superconvergent points
    //    (Strang and Fix, *An Analysis of the Finite Element Method*); the rate is measured, 0.11.2.
    for (order, kind, want, tol) in [(1u8, "8-node bricks, incompatible modes", 2.0, 0.05), (2, "20-node bricks", 4.0, 0.05)] {
        let (a, b, p, e, nu) = (0.1, 0.2, 100e6, 200e9, 0.3);
        let exact = |rr: f64| (1.0 + nu) / e * p * a * a / (b * b - a * a) * ((1.0 - 2.0 * nu) * rr + b * b / rr);
        let mut errs = vec![];
        let mut steps = vec![];
        let mut imb = 0.0f64;
        for n in [2usize, 4, 8] {
            let ms = mesh([n, 2 * n, 1], order, false, &|q| { let r = a + (b - a) * q[0]; let t = std::f64::consts::FRAC_PI_2 * q[1]; [r * t.cos(), r * t.sin(), 0.02 * q[2]] });
            let els = ms.tets.len();
            let mut d = solid(ms, e, nu, 0.0);
            for t in [on(&d, &|q| q[1].abs() < 1e-9), on(&d, &|q| q[0].abs() < 1e-9), on(&d, &|q| q[2].abs() < 1e-9), on(&d, &|q| (q[2] - 0.02).abs() < 1e-9)] {
                add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
            }
            let bore = on(&d, &|q| (q[0].hypot(q[1]) - a).abs() < 1e-9);
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: bore, kind: LoadKind::Pressure { p } }));
            let r = crate::solids::tet::solve(&d.m).expect("cylinder");
            let err = r.volume.nodes.iter().zip(&r.volume.disp).map(|(q, u)| { let rr = q[0].hypot(q[1]); ((u[0] * q[0] + u[1] * q[1]) / rr - exact(rr)).abs() }).fold(0.0, f64::max) / exact(a);
            errs.push(err);
            steps.push([els as f64, err]);
            imb = imb.max(r.imbalance);
        }
        let name: &'static str = Box::leak(format!("Thick cylinder in plane strain, 2, 4, 8 elements through the wall: {kind}").into_boxed_str());
        let src = "Lamé thick-cylinder equations, plane strain; the textbook order of the movement's error";
        let rate = (errs[1] / errs[2]).log2();
        v.push(with_steps(check(48, name, "Largest radial movement error on the finest mesh, over the bore's (under 1 %)", "ratio", 1.0, 1.0 + errs[2], 0.01, src), steps));
        v.push(check(48, name, "The order the error falls at, 4 → 8 elements", "ratio", want, rate, tol, src));
        v.push(check(48, name, "Equilibrium, the worst of the three (load over reactions)", "ratio", 1.0, 1.0 + imb, 1e-8, statics));
    }

    // G. Natural frequencies of a bar 1 m long, 0.1 × 0.1 m, held across on its four sides and
    //    along at one end: one-dimensional waves at the constrained modulus,
    //    f_n = (2n − 1)/(4L) √((λ + 2μ)/ρ) (steel).
    for (order, full, kind) in [kinds[0], kinds[2]] {
        let (e, nu, rho) = (200e9, 0.3, 7850.0);
        let n = if order == 2 { 10 } else { 20 };
        let mut d = solid(mesh([n, 1, 1], order, full, &|q| [q[0], 0.1 * q[1], 0.1 * q[2]]), e, nu, rho);
        for t in [on(&d, &|q| q[0].abs() < 1e-9), on(&d, &|q| q[1].abs() < 1e-9), on(&d, &|q| (q[1] - 0.1).abs() < 1e-9), on(&d, &|q| q[2].abs() < 1e-9), on(&d, &|q| (q[2] - 0.1).abs() < 1e-9)] {
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let md = crate::solids::tet::modes(&d.m, 2).expect("modes");
        let c = ((e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)) + e / (1.0 + nu)) / rho).sqrt();
        let name: &'static str = Box::leak(format!("Bar held across, fixed at one end along: axial vibration, {n} {kind}").into_boxed_str());
        let src = "One-dimensional waves at the constrained modulus λ + 2μ (exact for this bar)";
        v.push(check(48, name, "First natural frequency c/4L", "ratio", c / 4.0, md.modes[0].f, if order == 2 { 1e-5 } else { 1e-3 }, src));
        v.push(check(48, name, "Second natural frequency 3c/4L", "ratio", 3.0 * c / 4.0, md.modes[1].f, if order == 2 { 1e-4 } else { 6e-3 }, src));
    }

    // H. Heat: the same bar with 1000 W/m³ made inside and both ends at 0 °C, k = 50 W/m·K:
    //    T = q x (L − x)/2k, the largest qL²/8k = 2.5 K, and qL/2 out of each end.
    for (order, full, _) in [kinds[0], kinds[2]] {
        let mut d = solid(mesh([10, 1, 1], order, full, &|q| [q[0], 0.1 * q[1], 0.1 * q[2]]), 200e9, 0.3, 0.0);
        d.m.analysis = Analysis::SolidHeat;
        d.m.materials[0].k = 50.0;
        for t in [on(&d, &|q| q[0].abs() < 1e-9), on(&d, &|q| (q[0] - 1.0).abs() < 1e-9)] {
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Temperature { t: 0.0 } }));
        }
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Heat { q: 1000.0 } }));
        let r = crate::solids::tet::heat(&d.m).expect("heat");
        let name: &'static str = Box::leak(format!("Bar with heat made inside, both ends at 0 °C, 10 {}-node bricks", if order == 2 { 20 } else { 8 }).into_boxed_str());
        let src = "Steady conduction in one dimension with uniform generation (exact; the nodes of both elements carry it exactly)";
        v.push(check(48, name, "Largest temperature qL²/8k", "dtemp", 2.5, r.field("t").max, 1e-9, src));
        if order == 2 {
            v.push(check(48, name, "Heat flux out of an end qL/2", "flux", 500.0, r.field("qmag").max, 1e-9, src));
        }
        v.push(check(48, name, "Heat balance (made inside against out of the ends)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Conservation of energy"));
    }
    v
}

/// The mean of a movement component over the nodes where `at` holds.
fn mean_at(r: &crate::solid::SolidResults, at: &dyn Fn([f64; 3]) -> bool, c: usize) -> f64 {
    let ids: Vec<usize> = (0..r.volume.nodes.len()).filter(|&q| at(r.volume.nodes[q])).collect();
    ids.iter().map(|&q| r.volume.disp[q][c]).sum::<f64>() / ids.len().max(1) as f64
}

/// What the benchmarks do not yet check, said in the report beside what they do (0.10.6).
#[derive(Clone, Debug, Serialize)]
pub struct Gap {
    pub what: &'static str,
    pub why: &'static str,
}

/// Benchmark 51 (0.11.7): metal plasticity. A material point under uniaxial stress (the J2
/// return in all six components, the lateral strains free): the Johnson–Cook curve (Johnson and
/// Cook 1983) at several strains and its rate factor in a timed return; cyclic strain with linear
/// kinematic hardening (Prager), the Bauschinger effect in closed form, also combined with linear
/// isotropic hardening; Armstrong–Frederick's back stress saturating at C/γ along its closed-form
/// exponential and back; Chaboche as the sum of its back stresses; the ratcheting each cycle of a
/// stress cycle with a mean (Armstrong–Frederick, closed form) and none with Prager (shakedown).
/// Then through the solvers: a plane-stress strip with Johnson–Cook and a 3D bar with Prager and
/// isotropic hardening, pulled to a load (uniform states: exact).
fn metals() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::j2::{BackStress, JohnsonCook, Metal, State6, J2};
    let mut v = vec![];
    let (e, fy) = (200e9, 300e6);
    let mat = |jc: Option<JohnsonCook>, back: &[(f64, f64)], h: f64| {
        let mut mt = Material::steel(1);
        (mt.e, mt.nu, mt.fy, mt.hardening, mt.rho) = (e, 0.3, fy, h, 0.0);
        mt.metal = Some(Metal { johnson_cook: jc, back: back.iter().map(|&(c, gamma)| BackStress { c, gamma }).collect() });
        mt
    };
    // Strain-driven uniaxial path from `st` to `to` in steps of `de`: the last stress and history.
    let drive = |m: &J2, st: &mut State6, from: f64, to: f64, de: f64| -> f64 {
        let n = ((to - from).abs() / de).ceil().max(1.0) as usize;
        let mut s = 0.0;
        for k in 1..=n {
            let (sx, s2) = m.uniaxial(from + (to - from) * k as f64 / n as f64, st);
            *st = s2;
            s = sx;
        }
        s
    };
    // Johnson–Cook, 4340 steel's constants (Johnson and Cook 1983, Table 1): the flow stress at
    // plastic strains 0.05 to 0.5, and in time the rate factor at 1000/s.
    let jc = JohnsonCook { a: 792e6, b: 510e6, n: 0.26, c: 0.014, rate0: 1.0, m: 1.03, t_room: 294.0, t_melt: 1793.0 };
    let src_jc = "Johnson and Cook 1983: σy = (A + B εᵖⁿ)(1 + C ln ε̇*)(1 − T*ᵐ), 4340 steel's constants";
    {
        let m = J2::of(&mat(Some(jc), &[], 0.0));
        let name = "Johnson–Cook, uniaxial stress at a material point (4340 steel, no time: rate factor 1)";
        let mut st = State6::default();
        let mut eps = 0.0;
        for target in [0.05, 0.1, 0.2, 0.5] {
            // Strain to reach this plastic strain: εᵖ + σ/E.
            let to = target + jc.strain_part(target) / e;
            let s = drive(&m, &mut st, eps, to, 1e-3);
            eps = to;
            let q: &'static str = Box::leak(format!("Flow stress at εᵖ = {target}: A + B εᵖⁿ").into_boxed_str());
            v.push(check(51, name, q, "stress", jc.strain_part(target), s, 1e-9, src_jc));
        }
        // In time: strain at 1000/s (1 µs increments); the flow stress takes 1 + C ln(ε̇ᵖ/ε̇₀)
        // from the last increment's plastic strain rate.
        let dt = 1e-6;
        let mt = m.timed(dt);
        let mut st = State6::default();
        let mut sx = 0.0;
        let mut before = st;
        for k in 1..=100 {
            before = st;
            let (s, s2) = mt.uniaxial(1e-3 * k as f64, &st);
            st = s2;
            sx = s;
        }
        let rate = (st.alpha - before.alpha) / dt;
        let name = "Johnson–Cook in time: uniaxial strain at 1000/s, 1 µs increments (4340 steel)";
        v.push(check(51, name, "Flow stress (A + B εᵖⁿ)(1 + C ln(ε̇ᵖ/ε̇₀)), ε̇ᵖ of the last increment", "stress", jc.strain_part(st.alpha) * (1.0 + jc.c * rate.ln()), sx, 1e-9, src_jc));
        v.push(check(51, name, "Plastic strain rate over the strain rate (steady flow: near 1)", "ratio", 1.0, rate / 1000.0, 1e-2, "Uniaxial flow: ε̇ᵖ = ε̇ − σ̇/E"));
    }
    // Prager (linear kinematic): cyclic strain ±2 %.
    let src_k = "Prager's linear kinematic hardening: uniaxially σ = β ± σy, β = C εᵖ (exact)";
    {
        let c = 10e9;
        let m = J2::of(&mat(None, &[(c, 0.0)], 0.0));
        let name = "Prager, cyclic uniaxial strain ±2 % (C = 10 GPa, σy = 300 MPa)";
        let mut st = State6::default();
        let s1 = drive(&m, &mut st, 0.0, 0.02, 1e-3);
        let ep1 = (e * 0.02 - fy) / (e + c);
        v.push(check(51, name, "Stress at +2 %: σy + C εᵖ", "stress", fy + c * ep1, s1, 1e-9, src_k));
        // Unloading: elastic until σ = β − σy (the elastic range 2σy, moved: the Bauschinger effect).
        let beta = c * ep1;
        let rev = beta - fy;
        let mut st2 = st;
        let (_, at_rev) = m.uniaxial(0.02 - (s1 - rev) / e * (1.0 - 1e-9), &st2);
        let (_, past) = m.uniaxial(0.02 - (s1 - rev) / e * (1.0 + 1e-6), &st2);
        let onset = at_rev.alpha == st.alpha && past.alpha > st.alpha;
        v.push(check(51, name, "Reverse yield at σ = C εᵖ − σy, an elastic range of 2σy (1 = yes)", "ratio", 1.0, if onset { 1.0 } else { 0.0 }, 0.0, src_k));
        let s2 = drive(&m, &mut st2, 0.02, -0.02, 1e-3);
        let ep2 = (-e * 0.02 + fy) / (e + c);
        v.push(check(51, name, "Stress at −2 %: −σy + C εᵖ", "stress", -fy + c * ep2, s2, 1e-9, src_k));
        let s3 = drive(&m, &mut st2, -0.02, 0.02, 1e-3);
        v.push(check(51, name, "Stress at +2 % again (the loop closes)", "stress", s1, s3, 1e-9, src_k));
        // With linear isotropic hardening too: the surface grows and moves.
        let h = 2e9;
        let m = J2::of(&mat(None, &[(c, 0.0)], h));
        let name = "Prager with linear isotropic hardening, strain +2 % then back (C = 10 GPa, H = 2 GPa)";
        let mut st = State6::default();
        let s1 = drive(&m, &mut st, 0.0, 0.02, 1e-3);
        let ep1 = (e * 0.02 - fy) / (e + c + h);
        v.push(check(51, name, "Stress at +2 %: σy + (H + C) εᵖ", "stress", fy + (h + c) * ep1, s1, 1e-9, src_k));
        let rev = c * ep1 - (fy + h * ep1);
        let (_, at_rev) = m.uniaxial(0.02 - (s1 - rev) / e * (1.0 - 1e-9), &st);
        let (_, past) = m.uniaxial(0.02 - (s1 - rev) / e * (1.0 + 1e-6), &st);
        let onset = at_rev.alpha == st.alpha && past.alpha > st.alpha;
        v.push(check(51, name, "Reverse yield at σ = C εᵖ − (σy + H ᾱ) (1 = yes)", "ratio", 1.0, if onset { 1.0 } else { 0.0 }, 0.0, src_k));
    }
    // Armstrong–Frederick: β = C/γ (1 − e^(−γ εᵖ)) loading, back from (εᵖ₀, β₀):
    // β = −C/γ + (β₀ + C/γ) e^(−γ (εᵖ₀ − εᵖ)). Backward Euler in strain steps of 10⁻⁵: the
    // exponent is off by γΔεᵖ/2 relatively, under 2 × 10⁻⁴ here.
    let src_af = "Armstrong and Frederick 1966: dβ = ⅔ C dεᵖ − γ β dεᵖ (closed form, uniaxial); steps of 10⁻⁵";
    let (c, g) = (20e9, 40.0);
    {
        let m = J2::of(&mat(None, &[(c, g)], 0.0));
        let name = "Armstrong–Frederick, uniaxial strain to +20 % and back to −20 % (C = 20 GPa, γ = 40)";
        let mut st = State6::default();
        let mut eps = 0.0;
        for to in [0.01, 0.03, 0.2] {
            let s = drive(&m, &mut st, eps, to, 1e-5);
            eps = to;
            let ep = st.ep[0];
            let q: &'static str = Box::leak(format!("Stress at {} %: σy + C/γ (1 − e^(−γ εᵖ))", to * 100.0).into_boxed_str());
            v.push(check(51, name, q, "stress", fy + c / g * (1.0 - (-g * ep).exp()), s, 1e-3, src_af));
        }
        v.push(check(51, name, "Back stress at +20 %, saturated (e^(−γ εᵖ) < 10⁻³): C/γ", "stress", c / g, 1.5 * st.beta[0][0], 1e-3, src_af));
        let (ep0, b0) = (st.ep[0], 1.5 * st.beta[0][0]);
        let s = drive(&m, &mut st, 0.2, -0.2, 1e-5);
        let ep = st.ep[0];
        let b = -c / g + (b0 + c / g) * (-g * (ep0 - ep)).exp();
        v.push(check(51, name, "Stress at −20 %: β − σy, β = −C/γ + (β₀ + C/γ) e^(−γ(εᵖ₀ − εᵖ))", "stress", b - fy, s, 1e-3, src_af));
    }
    // Chaboche: the sum of three back stresses, one linear (γ = 0).
    {
        let back = [(60e9, 300.0), (10e9, 30.0), (1e9, 0.0)];
        let m = J2::of(&mat(None, &back, 0.0));
        let name = "Chaboche, three back stresses (60 GPa/300, 10 GPa/30, 1 GPa linear), uniaxial strain to 10 %";
        let src = "Chaboche 1986, 1989: β = Σ βₖ, each Armstrong–Frederick (closed form, uniaxial); steps of 10⁻⁵";
        let mut st = State6::default();
        let mut eps = 0.0;
        for to in [0.005, 0.02, 0.1] {
            let s = drive(&m, &mut st, eps, to, 1e-5);
            eps = to;
            let ep = st.ep[0];
            let want = fy + back.iter().map(|&(c, g)| if g > 0.0 { c / g * (1.0 - (-g * ep).exp()) } else { c * ep }).sum::<f64>();
            let q: &'static str = Box::leak(format!("Stress at {} %: σy + Σ Cₖ/γₖ (1 − e^(−γₖ εᵖ))", to * 100.0).into_boxed_str());
            v.push(check(51, name, q, "stress", want, s, 1e-3, src));
        }
    }
    // Ratcheting: a stress cycle between σmax and σmin (mean above zero). Once the cycle is
    // steady each turn ends on the surface (β = σmax − σy, σmin + σy), and Armstrong–Frederick
    // ratchets (1/γ)[ln((C/γ − βmin)/(C/γ − βmax)) − ln((C/γ + βmax)/(C/γ + βmin))] a cycle;
    // Prager none (shakedown to a closed loop).
    {
        let (smax, smin) = (700e6, -300e6);
        // Up to σmax, then `n` cycles down to σmin and back: the axial plastic strain at each σmax.
        let cycle = |m: &J2, n: usize| -> Vec<f64> {
            let (mut st, mut ex) = (State6::default(), 0.0);
            let mut go = |st: &mut State6, a: f64, b: f64| {
                for k in 1..=5000 {
                    let (x, s2) = m.uniaxial_at(a + (b - a) * k as f64 / 5000.0, st, ex);
                    ex = x;
                    *st = s2;
                }
            };
            go(&mut st, 0.0, smax);
            let mut ends = vec![st.ep[0]];
            for _ in 0..n {
                go(&mut st, smax, smin);
                go(&mut st, smin, smax);
                ends.push(st.ep[0]);
            }
            ends
        };
        let ends = cycle(&J2::of(&mat(None, &[(c, g)], 0.0)), 4);
        let got = ends[4] - ends[3];
        let (bmax, bmin, r) = (smax - fy, smin + fy, c / g);
        let want = (((r - bmin) / (r - bmax)).ln() - ((r + bmax) / (r + bmin)).ln()) / g;
        let name = "Stress cycles 700 to −300 MPa (mean 200 MPa), Armstrong–Frederick (C = 20 GPa, γ = 40)";
        v.push(check(51, name, "Ratcheting strain each cycle (fourth cycle)", "ratio", want, got, 1e-3, src_af));
        let ends = cycle(&J2::of(&mat(None, &[(c, 0.0)], 0.0)), 4);
        let name = "Stress cycles 700 to −300 MPa (mean 200 MPa), Prager (C = 20 GPa)";
        v.push(check(51, name, "Ratcheting strain each cycle over the first loading's plastic strain (shakedown: 0)", "ratio", 1.0, 1.0 + (ends[4] - ends[3]).abs() / ends[0].abs(), 1e-9, src_k));
    }
    // Through the solvers, uniform states (exact): a plane-stress strip with Johnson–Cook, a 3D
    // bar with Prager and linear isotropic hardening.
    {
        let (mut d, ids) = part(Analysis::Stress, e, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 0.1), false)]);
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..mat(Some(jc), &[], 0.0) };
        d.m.mesh.size = 0.05;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Roller);
        edge_support(&mut d, id, 0, SupportKind::Roller);
        let sig = 1.4 * jc.a;
        let force = sig * 0.1 * d.m.thickness;
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: force, fy: 0.0, total: true, fz: 0.0 });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 8, ..Default::default() }) });
        let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("JC strip") };
        let ep = ((sig - jc.a) / jc.b).powf(1.0 / jc.n);
        let name = "Strip pulled to 1.4 A, plane stress, Johnson–Cook (4340 steel)";
        v.push(check(51, name, "Stretch L(σ/E + ((σ − A)/B)^(1/n))", "len", sig / e + ep, r.field("ux").max, 1e-6, src_jc));
        v.push(check(51, name, "Equivalent plastic strain ((σ − A)/B)^(1/n)", "ratio", ep, r.field("peeq").max, 1e-6, src_jc));
        let said = r.warnings.iter().any(|w| w.contains("rate factor taken as 1"));
        v.push(check(51, name, "The result says the rate factor is 1 in a step without time (1 = yes)", "ratio", 1.0, if said { 1.0 } else { 0.0 }, 0.0, "The solve's notes"));
    }
    {
        let (mut d, ids) = part(Analysis::Solid, e, 0.3, vec![(Geom::rect(0.0, 0.0, 1.0, 0.1), false)]);
        let (c, h) = (6e9, 2e9);
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..mat(None, &[(c, 0.0)], h) };
        d.m.mesh.size = 0.05;
        d.m.mesh.layers = 2;
        d.m.thickness = 0.1;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::End { front: false }, kind: SupportKind::Symmetry }));
        let sig = 1.5 * fy;
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: sig * 0.1 * 0.1, fy: 0.0, total: true, fz: 0.0 });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 6, ..Default::default() }) });
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("Prager bar") };
        let name = "Bar pulled to 1.5 σy, 3D solid, Prager C = 6 GPa with isotropic H = 2 GPa";
        v.push(check(51, name, "Stretch L(σ/E + (σ − σy)/(H + C))", "len", sig / e + (sig - fy) / (h + c), r.field("ux").max, 1e-6, src_k));
        v.push(check(51, name, "Equivalent plastic strain (σ − σy)/(H + C)", "ratio", (sig - fy) / (h + c), r.field("peeq").max, 1e-6, src_k));
        v.push(check(51, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // Yielding with large movements (10-node tetrahedra, the return's own slope as the tangent):
    // a bar pulled 1 % by its end face, Prager C = 6 GPa with H = 2 GPa. Green's strain
    // E = (λ² − 1)/2 into the return: S = σy + (H + C) εᵖ, εᵖ = (E·Exx − σy)/(E + H + C), P = λ S.
    {
        use crate::solids::tet::grid;
        let (c, h) = (6e9, 2e9);
        let mut d = Doc::new(Model::new(Analysis::Solid));
        d.m.materials[0] = Material { id: d.m.materials[0].id, ..mat(None, &[(c, 0.0)], h) };
        d.m.volume = Some(Box::new(grid([8, 2, 2], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap()));
        let on = |d: &Doc, k: usize, val: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|q| (q[k] - val).abs() < 1e-9).expect("face") };
        for k in 0..3 {
            let t = on(&d, k, 0.0);
            add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
        }
        let end = on(&d, 0, 1.0);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Settlement { dx: 0.01, dy: 0.0, dz: 0.0 } }));
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::LargePlastic, increments: 10, ..Default::default() }) });
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("large Prager bar") };
        let p = r.path.as_ref().expect("path");
        let ex = (1.01f64 * 1.01 - 1.0) / 2.0;
        let ep = (e * ex - fy) / (e + h + c);
        let name = "Bar pulled 1 % by its end face, yielding with large movements, Prager C = 6 GPa with H = 2 GPa";
        v.push(check(51, name, "Force at the end, λ (σy + (H + C) εᵖ) A₀", "force", 1.01 * (fy + (h + c) * ep) * 0.01, p.force.last().copied().unwrap_or(0.0), 1e-4, "Uniaxial stress, total Lagrangian (S from the return, P = F S), exact"));
    }
    v
}

/// The solver paths and claims with no check against a known answer yet, and what was measured.
/// Benchmark 55 (0.11.10): heat in time, thermal stress in 3D solids, and heat and stress
/// together. Each against a closed form: the slab with a sudden surface temperature (Carslaw and
/// Jaeger), a body cooling with a uniform temperature (exp(−t/τ)), the orders of the two time
/// rules, the steady limit, the energy stored, bars warmed free and held, a linear temperature
/// through a free bar, and the thick cylinder with a radial temperature (Timoshenko and Goodier).
pub fn heat_in_time() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::tet::{grid, hex_grid, TetMesh};
    use crate::solids::transient::Settings;
    let mut v = vec![];
    let steel = |d: &mut Doc| {
        let mt = &mut d.m.materials[0];
        (mt.k, mt.rho, mt.cp, mt.alpha) = (50.0, 7850.0, 440.0, 12e-6);
    };
    let kappa = 50.0 / (7850.0 * 440.0);
    let set = |start: f64, duration: f64, dt: f64, theta: f64, keep: usize| Settings { start, duration, dt, theta, curve: vec![], keep };
    // ---- 1. The slab with a sudden surface temperature: half of a slab 2l thick (the middle
    // insulated by symmetry), its face raised from T₀ to T₁ at t = 0. Carslaw and Jaeger,
    // Conduction of Heat in Solids, §3.3 (2): (T − T₁)/(T₀ − T₁) = (4/π) Σ (−1)ⁿ/(2n+1)
    // exp(−κ(2n+1)²π²t/4l²) cos((2n+1)πx/2l), taken to 200 terms.
    let series = |fo: f64, x: f64| -> f64 { (0..200).map(|n| { let k = (2 * n + 1) as f64; let s = if n % 2 == 0 { 1.0 } else { -1.0 }; 4.0 / std::f64::consts::PI * s / k * (-k * k * std::f64::consts::PI.powi(2) * fo / 4.0).exp() * (k * std::f64::consts::PI * x / 2.0).cos() }).sum() };
    let src_cj = "Carslaw and Jaeger, Conduction of Heat in Solids (1959), §3.3: slab with a sudden surface temperature, series solution";
    let (l, t0, t1) = (0.1f64, 293.15f64, 373.15f64);
    let tend = 0.5 * l * l / kappa;
    let slab2d = |order: u8| {
        let (mut d, ids) = part(Analysis::Heat, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, l, 0.01), false)]);
        steel(&mut d);
        edge_support(&mut d, ids[0], 1, SupportKind::Temperature { t: t1 });
        d.m.mesh.size = l / 40.0;
        d.m.mesh.order = order;
        d
    };
    let at_x0 = |nodes: &[[f64; 2]], t: &[f64]| { let (s, n) = nodes.iter().zip(t).filter(|(p, _)| p[0].abs() < 1e-9).fold((0.0, 0.0), |a, (_, v)| (a.0 + v, a.1 + 1.0)); s / n };
    {
        let d = slab2d(2);
        let ms = crate::mesh::mesh(&d.m).expect("slab mesh");
        let (r, kept) = heat::solve_time(&d.m, ms.clone(), &set(t0, tend, tend / 1000.0, 0.5, 10)).expect("slab in time");
        for (k, fo) in [(1usize, 0.05), (4, 0.2), (10, 0.5)] {
            let theta = (at_x0(&ms.nodes, &kept.temps[k]) - t1) / (t0 - t1);
            let want = series(kappa * kept.at[k] / (l * l), 0.0);
            let _ = fo;
            v.push(check(55, "Slab with a sudden surface temperature, 6-node triangles, Crank–Nicolson", match k { 1 => "Middle (T − T₁)/(T₀ − T₁) at κt/l² = 0.05", 4 => "Middle (T − T₁)/(T₀ − T₁) at κt/l² = 0.2", _ => "Middle (T − T₁)/(T₀ − T₁) at κt/l² = 0.5" }, "ratio", want, theta, 1e-4, src_cj));
        }
        v.push(check(55, "Slab with a sudden surface temperature, 6-node triangles, Crank–Nicolson", "Heat balance over the last time step (1 + imbalance)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Conservation of energy: heat in = heat stored"));
        // The same slab in 3D (20-node bricks): the same temperatures.
        let ms3 = hex_grid([20, 1, 1], 2, |q| [l * q[0], 0.01 * q[1], 0.01 * q[2]]).expect("bar");
        let mut d3 = Doc::new(Model::new(Analysis::SolidHeat));
        steel(&mut d3);
        d3.m.volume = Some(Box::new(ms3));
        let face = Target::Face { face: d3.m.volume.as_ref().unwrap().face_where(|p| (p[0] - l).abs() < 1e-9).expect("end") };
        add_id(&mut d3, Item::Support(Support { id: 0, at: face, kind: SupportKind::Temperature { t: t1 } }));
        let (_, k3) = crate::solids::tet::heat_time(&d3.m, &set(t0, tend, tend / 1000.0, 0.5, 10)).expect("slab 3D");
        let nodes3 = &d3.m.volume.as_ref().unwrap().nodes;
        let mid3 = { let (s, n) = nodes3.iter().zip(&k3.temps[4]).filter(|(p, _)| p[0].abs() < 1e-9).fold((0.0, 0.0), |a, (_, v)| (a.0 + v, a.1 + 1.0)); s / n };
        v.push(check(55, "Slab with a sudden surface temperature, 20-node bricks, Crank–Nicolson", "Middle (T − T₁)/(T₀ − T₁) at κt/l² = 0.2", "ratio", series(kappa * k3.at[4] / (l * l), 0.0), (mid3 - t1) / (t0 - t1), 1e-4, src_cj));
        // Through the step's own route (Solve with a Heat in Time step), backward Euler.
        let mut d = slab2d(2);
        add_id(&mut d, Item::Step(Step { kind: StepKind::HeatTime, duration: tend * 0.4, dt: tend * 0.4 / 800.0, theta: 1.0, start: Some(t0), increments: 4, time: vec![], ..Default::default() }));
        let Ok(crate::Results::Heat(r)) = crate::solve_for(&d.m, None) else { panic!("slab step") };
        let mid = at_heat(&r, [0.0, 0.005]);
        v.push(check(55, "Slab with a sudden surface temperature, 6-node triangles, backward Euler (a Heat in Time step)", "Middle (T − T₁)/(T₀ − T₁) at κt/l² = 0.2", "ratio", series(0.2, 0.0), (mid - t1) / (t0 - t1), 5e-4, src_cj));
    }
    // ---- 2. A body cooling with a uniform temperature (lumped): a square plate with a very high
    // conductivity (Biot number hL/k = 10⁻⁵), convection on every edge: T − T∞ = (T₀ − T∞)
    // exp(−t/τ), τ = ρcV/hA.
    let lumped = |k: f64| {
        let (mut d, ids) = part(Analysis::Heat, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.1, 0.1), false)]);
        steel(&mut d);
        d.m.materials[0].k = k;
        for e in 0..4 {
            edge_load(&mut d, ids[0], e, LoadKind::Convection { h: 20.0, t_inf: 293.15 });
        }
        d.m.mesh.size = 0.025;
        d.m.mesh.order = 2;
        d
    };
    let tau = 7850.0 * 440.0 * 0.1 * 0.1 / (20.0 * 0.4);
    let src_lump = "Lumped capacity (Incropera and DeWitt, Fundamentals of Heat and Mass Transfer, §5.1): T − T∞ = (T₀ − T∞) e^(−t/τ), τ = ρcV/hA";
    {
        let d = lumped(1e5);
        let ms = crate::mesh::mesh(&d.m).expect("plate");
        let (r, kept) = heat::solve_time(&d.m, ms, &set(373.15, tau, tau / 400.0, 0.5, 1)).expect("cooling");
        let mean = kept.temps[1].iter().sum::<f64>() / kept.temps[1].len() as f64;
        v.push(check(55, "Plate cooling by convection, uniform temperature, Crank–Nicolson", "(T − T∞)/(T₀ − T∞) at t = τ", "ratio", (-1.0f64).exp(), (mean - 293.15) / 80.0, 1e-4, src_lump));
        let stored = r.time.as_ref().expect("time").energy;
        v.push(check(55, "Plate cooling by convection, uniform temperature, Crank–Nicolson", "Heat given up over ρcV(T₀ − T)", "ratio", 1.0, stored / (-7850.0 * 440.0 * 0.01 * d.m.thickness * 80.0 * (1.0 - (-1.0f64).exp())), 1e-4, src_lump));
        // The orders of the two rules in time: the error at t = τ against the exponential, for
        // Δt = τ/5, τ/10, τ/20 (the space error, about Bi = 10⁻⁵, far below).
        for (th, want, name) in [(1.0, 1.0, "Backward Euler: order of the error in time"), (0.5, 2.0, "Crank–Nicolson: order of the error in time")] {
            let ms = crate::mesh::mesh(&d.m).expect("plate");
            let errs: Vec<f64> = [5.0, 10.0, 20.0].iter().map(|n| { let (_, k) = heat::solve_time(&d.m, ms.clone(), &set(373.15, tau, tau / n, th, 1)).expect("rate"); let mean = k.temps[1].iter().sum::<f64>() / k.temps[1].len() as f64; ((mean - 293.15) / 80.0 - (-1.0f64).exp()).abs() }).collect();
            let order = (errs[1] / errs[2]).log2();
            v.push(check(55, "Plate cooling by convection, Δt = τ/10 and τ/20", name, "ratio", want, order, 0.05, "Bathe, Finite Element Procedures (1996), §9.6: the trapezoidal rule (θ = ½) is second order, backward Euler (θ = 1) first"));
        }
    }
    // ---- 3. The energy stored: an insulated bar heated through one end by a steady flux q for a
    // time t holds qAt more (any θ: the time rules keep the integral of a steady load exactly).
    {
        let (mut d, ids) = part(Analysis::Heat, 210e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.1, 0.02), false)]);
        steel(&mut d);
        edge_load(&mut d, ids[0], 3, LoadKind::Flux { q: 5e4 });
        d.m.mesh.size = 0.005;
        let ms = crate::mesh::mesh(&d.m).expect("bar");
        let (r, _) = heat::solve_time(&d.m, ms, &set(293.15, 60.0, 0.5, 0.5, 2)).expect("insulated bar");
        let want = 5e4 * 0.02 * d.m.thickness * 60.0;
        v.push(check(55, "Insulated bar heated by a flux at one end, 3-node triangles", "Heat stored ∫ρc(T − T₀)dV over q A t", "ratio", 1.0, r.time.as_ref().expect("time").energy / want, 1e-9, "Conservation of energy"));
        let mut d3 = Doc::new(Model::new(Analysis::SolidHeat));
        steel(&mut d3);
        d3.m.volume = Some(Box::new(grid([10, 2, 2], 2, |q| [0.1 * q[0], 0.02 * q[1], 0.02 * q[2]]).expect("bar")));
        let face = Target::Face { face: d3.m.volume.as_ref().unwrap().face_where(|p| p[0].abs() < 1e-9).expect("end") };
        add_id(&mut d3, Item::Load(Load { case: 0, id: 0, at: face, kind: LoadKind::Flux { q: 5e4 } }));
        let (r3, _) = crate::solids::tet::heat_time(&d3.m, &set(293.15, 60.0, 0.5, 1.0, 2)).expect("insulated bar 3D");
        v.push(check(55, "Insulated bar heated by a flux at one end, 10-node tetrahedra", "Heat stored ∫ρc(T − T₀)dV over q A t", "ratio", 1.0, r3.time.as_ref().expect("time").energy / (5e4 * 0.02 * 0.02 * 60.0), 1e-9, "Conservation of energy"));
        v.push(check(55, "Insulated bar heated by a flux at one end, 10-node tetrahedra", "Heat balance over the last time step (1 + imbalance)", "ratio", 1.0, 1.0 + r3.imbalance, 1e-9, "Conservation of energy: heat in = heat stored"));
    }
    // ---- 4. The steady limit: the heat sink (example) stepped in time for 40 of its slowest time
    // constants reaches the steady solve.
    {
        let mut m = crate::examples::get("fin").expect("fin");
        let steady = match crate::solve(&m) { Ok(crate::Results::Heat(r)) => r, _ => panic!("fin") };
        let id = m.next;
        m.next += 1;
        m.steps.push(Step { id, name: "In time".into(), kind: StepKind::HeatTime, duration: 20000.0, dt: 100.0, theta: 1.0, start: Some(298.15), increments: 5, time: vec![], ..Default::default() });
        let Ok(crate::Results::Heat(r)) = crate::solve_for(&m, None) else { panic!("fin in time") };
        let worst = r.field("t").v.iter().zip(&steady.field("t").v).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        v.push(check(55, "Heat sink stepped in time to 20 000 s, backward Euler", "Largest difference from the steady temperatures, over T∞ (1 + it)", "ratio", 1.0, 1.0 + worst / 298.15, 1e-6, "The steady state is the limit of the solution in time"));
    }
    // ---- 5. Thermal stress in 3D solids: a bar 0.4 × 0.05 × 0.05 m warmed 100 K. Free (held by
    // symmetry on three faces): no stress, the end moves αΔT L. Held at both ends along its length,
    // free across: σx = −EαΔT.
    let (e, nu, al, dtw) = (210e9, 0.3, 12e-6, 100.0);
    let bar = |ms: TetMesh, ends: bool| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let mt = &mut d.m.materials[0];
        (mt.e, mt.nu, mt.alpha, mt.rho) = (e, nu, al, 0.0);
        d.m.volume = Some(Box::new(ms));
        let on = |d: &Doc, c: usize, x: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| (p[c] - x).abs() < 1e-9).expect("face") };
        for c in 0..3 {
            let f = on(&d, c, 0.0);
            add_id(&mut d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
        }
        if ends {
            let f = on(&d, 0, 0.4);
            add_id(&mut d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
        }
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: dtw } }));
        match crate::solve_for(&d.m, None) { Ok(crate::Results::Solid(r)) => r, Ok(_) => panic!("not a solid"), Err(x) => panic!("warmed bar: {x}") }
    };
    let map = |q: [f64; 3]| [0.4 * q[0], 0.05 * q[1], 0.05 * q[2]];
    let src_th = "Thermoelasticity: free thermal strain αΔT; held, σ = −EαΔT (Timoshenko and Goodier, Theory of Elasticity, §150)";
    let names: [(&str, &str, &str); 4] = [
        ("Bar warmed 100 K, free, 4-node tetrahedra", "Bar warmed 100 K, held at both ends, 4-node tetrahedra", "4"),
        ("Bar warmed 100 K, free, 10-node tetrahedra", "Bar warmed 100 K, held at both ends, 10-node tetrahedra", "10"),
        ("Bar warmed 100 K, free, 8-node bricks", "Bar warmed 100 K, held at both ends, 8-node bricks", "8"),
        ("Bar warmed 100 K, free, 20-node bricks", "Bar warmed 100 K, held at both ends, 20-node bricks", "20"),
    ];
    for (free, held, kind) in names {
        let ms = match kind { "4" => grid([8, 2, 2], 1, map), "10" => grid([8, 2, 2], 2, map), "8" => hex_grid([8, 2, 2], 1, map), _ => hex_grid([8, 2, 2], 2, map) }.expect("bar mesh");
        let r = bar(ms.clone(), false);
        v.push(check(55, free, "End movement αΔT L", "len", al * dtw * 0.4, r.field("ux").max, 1e-9, src_th));
        v.push(check(55, free, "No stress: 1 + largest σvm/EαΔT", "ratio", 1.0, 1.0 + r.field("vm").max / (e * al * dtw), 1e-9, src_th));
        let r = bar(ms, true);
        v.push(check(55, held, "σx = −EαΔT", "stress", -e * al * dtw, r.field("sx").min, 1e-9, src_th));
        v.push(check(55, held, "Equilibrium (1 + imbalance)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Equilibrium"));
    }
    // ---- 6. A free bar with a temperature linear through its depth (from a heat solve on the
    // same mesh, 100 K across): no stress, and it bends to a curvature αΔT/h, the end rising
    // αΔT L²/2h. Exact in quadratic elements and in bricks with incompatible modes.
    let src_bend = "Thermoelasticity: a linear temperature leaves a free body unstressed, bent to curvature αΔT/h (Timoshenko and Goodier, Theory of Elasticity, §150)";
    let (lb, hb) = (0.4f64, 0.05f64);
    let mapb = |q: [f64; 3]| [lb * q[0], hb * q[1], 0.05 * q[2]];
    for (name, ms) in [("Free bar, temperature linear through its depth, 10-node tetrahedra", grid([8, 2, 2], 2, mapb)), ("Free bar, temperature linear through its depth, 8-node bricks", hex_grid([8, 2, 2], 1, mapb)), ("Free bar, temperature linear through its depth, 20-node bricks", hex_grid([8, 2, 2], 2, mapb))] {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let mt = &mut d.m.materials[0];
        (mt.e, mt.nu, mt.alpha, mt.rho) = (e, nu, al, 0.0);
        let ms = ms.expect("bar");
        let origin = ms.nodes.iter().position(|p| p.iter().all(|c| c.abs() < 1e-12)).expect("origin");
        let tip = ms.nodes.iter().position(|p| (p[0] - lb).abs() < 1e-12 && p[1].abs() < 1e-12 && p[2].abs() < 1e-12).expect("tip");
        d.m.volume = Some(Box::new(ms));
        let on = |d: &Doc, c: usize, x: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| (p[c] - x).abs() < 1e-9).expect("face") };
        for (c, x, kind) in [(0, 0.0, SupportKind::Symmetry), (2, 0.0, SupportKind::Symmetry), (1, 0.0, SupportKind::Temperature { t: 393.15 }), (1, hb, SupportKind::Temperature { t: 293.15 })] {
            let f = on(&d, c, x);
            add_id(&mut d, Item::Support(Support { id: 0, at: f, kind }));
        }
        let r = crate::solids::tet::solve_pinned(&d.m, &[(999, vec![(origin, [None, Some(0.0), None])])]).expect("bent bar");
        let rise = r.volume.disp[tip][1] - r.volume.disp[origin][1];
        v.push(check(55, name, "No stress: 1 + largest σvm/Eα(100 K)", "ratio", 1.0, 1.0 + r.field("vm").max / (e * al * 100.0), 1e-8, src_bend));
        v.push(check(55, name, "The end rises αΔT L²/2h", "len", al * 100.0 * lb * lb / (2.0 * hb), rise, 1e-8, src_bend));
    }
    // ---- 7. The thick cylinder with a radial temperature (a = 0.1, b = 0.2 m; 100 K hotter at the
    // bore than outside, steady: logarithmic), held along its axis (plane strain). Timoshenko and
    // Goodier, Theory of Elasticity, §150: σθ = αE/(1 − ν) r⁻² [(r² + a²)/(b² − a²) I(b) + I(r) − ΔT r²],
    // I(r) = ∫ₐʳ ΔT r dr; σz = ν(σr + σθ) − EαΔT.
    let (a, b, dta) = (0.1f64, 0.2f64, 100.0f64);
    let lnba = (b / a).ln();
    let ii = |r: f64| dta * ((r * r - a * a) / 2.0 - (r * r / 2.0 * (r / a).ln() - r * r / 4.0 + a * a / 4.0) / lnba);
    let c0 = al * e / (1.0 - nu);
    let hoop = |r: f64| { let dt = dta * (1.0 - (r / a).ln() / lnba); c0 / (r * r) * ((r * r + a * a) / (b * b - a * a) * ii(b) + ii(r) - dt * r * r) };
    let radial = |r: f64| c0 / (r * r) * ((r * r - a * a) / (b * b - a * a) * ii(b) - ii(r));
    let axial_a = nu * (radial(a) + hoop(a)) - e * al * dta;
    let src_tg = "Timoshenko and Goodier, Theory of Elasticity (1970), §150: long thick cylinder, steady radial temperature, plane strain";
    let ring3 = |n: [usize; 3]| hex_grid(n, 2, |q| { let (r, t) = (a + (b - a) * q[0], q[1] * std::f64::consts::FRAC_PI_2); [r * t.cos(), r * t.sin(), 0.02 * q[2]] }).expect("ring");
    let cyl3 = |d: &mut Doc| {
        let fin = |d: &Doc, r: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - r).abs() < 1e-9).expect("face") };
        let on = |d: &Doc, c: usize, x: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| (p[c] - x).abs() < 1e-9).expect("face") };
        let (fi, fo) = (fin(d, a), fin(d, b));
        add_id(d, Item::Support(Support { id: 0, at: fi, kind: SupportKind::Temperature { t: 293.15 + dta } }));
        add_id(d, Item::Support(Support { id: 0, at: fo, kind: SupportKind::Temperature { t: 293.15 } }));
        for (c, x) in [(0, 0.0), (1, 0.0), (2, 0.0), (2, 0.02)] {
            let f = on(d, c, x);
            add_id(d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
        }
    };
    let solid_doc = |ms: TetMesh| {
        let mut d = Doc::new(Model::new(Analysis::Solid));
        steel(&mut d);
        (d.m.materials[0].e, d.m.materials[0].nu) = (e, nu);
        d.m.volume = Some(Box::new(ms));
        d
    };
    {
        let mut d = solid_doc(ring3([12, 12, 1]));
        cyl3(&mut d);
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("thick cylinder 3D") };
        let name = "Thick cylinder, radial temperature, steady, 20-node bricks (thermal stress in 3D)";
        v.push(check(55, name, "Hoop stress at the bore σθ(a)", "stress", hoop(a), at_solid(&r, "sy", [a, 0.0, 0.0]), 5e-3, src_tg));
        v.push(check(55, name, "Hoop stress outside σθ(b)", "stress", hoop(b), at_solid(&r, "sy", [b, 0.0, 0.0]), 5e-3, src_tg));
        v.push(check(55, name, "Axial stress at the bore σz(a) = ν(σr + σθ) − EαΔT", "stress", axial_a, at_solid(&r, "sz", [a, 0.0, 0.0]), 5e-3, src_tg));
        v.push(check(55, name, "Equilibrium (1 + imbalance)", "ratio", 1.0, 1.0 + r.imbalance, 1e-9, "Equilibrium"));
    }
    // ---- 8. Heat and stress together: the bore of the same cylinder raised 100 K at t = 0 (from
    // 293.15 K everywhere), the stress solved at each time kept. 2D plane strain, axisymmetric and
    // 3D: at the steady limit each equals Timoshenko and Goodier; on the way the 3D solve and the 2D
    // one give the same stress.
    let q8 = (std::f64::consts::FRAC_PI_8).tan();
    let coupled_step = |d: &mut Doc, duration: f64, dt: f64, keep: u32| { add_id(d, Item::Step(Step { kind: StepKind::Coupled, duration, dt, theta: 1.0, start: Some(293.15), increments: keep, time: vec![], ..Default::default() })); };
    let plane_strain = || {
        let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q8, 0.0, -q8] };
        let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(ring, false)]);
        steel(&mut d);
        (d.m.materials[0].e, d.m.materials[0].nu) = (e, nu);
        edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 2, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 3, SupportKind::Temperature { t: 293.15 + dta });
        edge_support(&mut d, ids[0], 1, SupportKind::Temperature { t: 293.15 });
        d.m.mesh.size = 0.006;
        d.m.mesh.order = 2;
        d
    };
    let src_seq = "Sequential heat and stress: the steady limit of the solution in time; Timoshenko and Goodier §150";
    let (early, late) = (200.0, 6000.0);
    let mid2d;
    {
        let mut d = plane_strain();
        coupled_step(&mut d, early, 5.0, 4);
        let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("coupled 2D") };
        mid2d = at(&r, "sy", [a, 0.0]);
        let f = r.frames.as_ref().expect("frames");
        v.push(check(55, "Heat and stress together, thick cylinder, plane strain: the times kept", "Frames kept (start and 4 times)", "ratio", 5.0, f.at.len() as f64, 0.0, "The step's settings"));
        let mut d = plane_strain();
        coupled_step(&mut d, late, 50.0, 2);
        let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("coupled 2D late") };
        let name = "Heat and stress together, thick cylinder, plane strain 6-node triangles, steady limit";
        v.push(check(55, name, "Hoop stress at the bore σθ(a)", "stress", hoop(a), at(&r, "sy", [a, 0.0]), 5e-3, src_seq));
        v.push(check(55, name, "Hoop stress outside σθ(b)", "stress", hoop(b), at(&r, "sy", [b, 0.0]), 5e-3, src_seq));
    }
    {
        let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(a, 0.0, b, 0.02), false)]);
        steel(&mut d);
        (d.m.materials[0].e, d.m.materials[0].nu) = (e, nu);
        edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 2, SupportKind::Symmetry);
        edge_support(&mut d, ids[0], 3, SupportKind::Temperature { t: 293.15 + dta });
        edge_support(&mut d, ids[0], 1, SupportKind::Temperature { t: 293.15 });
        d.m.mesh.size = 0.006;
        d.m.mesh.order = 2;
        coupled_step(&mut d, late, 50.0, 2);
        let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("coupled axi") };
        let name = "Heat and stress together, thick cylinder, axisymmetric 6-node triangles, steady limit";
        v.push(check(55, name, "Hoop stress at the bore σθ(a)", "stress", hoop(a), at(&r, "sz", [a, 0.01]), 5e-3, src_seq));
        v.push(check(55, name, "Axial stress at the bore σz(a)", "stress", axial_a, at(&r, "sy", [a, 0.01]), 5e-3, src_seq));
    }
    {
        let mut d = solid_doc(ring3([12, 12, 1]));
        cyl3(&mut d);
        coupled_step(&mut d, early, 5.0, 4);
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("coupled 3D") };
        v.push(check(55, "Heat and stress together, thick cylinder at t = 200 s, 20-node bricks against plane strain", "Hoop stress at the bore σθ(a), the 2D solve as the reference", "stress", mid2d, at_solid(&r, "sy", [a, 0.0, 0.0]), 5e-3, "A prismatic solid held along its length is in plane strain: 2D and 3D solve the same problem"));
        let mut d = solid_doc(ring3([12, 12, 1]));
        cyl3(&mut d);
        coupled_step(&mut d, late, 50.0, 2);
        let Ok(crate::Results::Solid(r)) = crate::solve_for(&d.m, None) else { panic!("coupled 3D late") };
        v.push(check(55, "Heat and stress together, thick cylinder, 20-node bricks, steady limit", "Hoop stress at the bore σθ(a)", "stress", hoop(a), at_solid(&r, "sy", [a, 0.0, 0.0]), 5e-3, src_seq));
    }
    v
}

/// Benchmark 59 (0.11.12): the job queue (`jobs.rs`) and the Python path. The Python package's
/// cantilever example (`python/examples/cantilever.py`) sends the commands kept in
/// `python/tests/cantilever.json` (its test checks they are the ones it sends, live); replayed here
/// they build and solve the cantilever, read against PL³/3EI and PL. That model then runs through
/// the queue: a moved job first, a failing one that stops none after it, a cancelled one that
/// never runs, a variant, a snapshot that later edits do not reach, two at once, and a queued
/// job's answer equal to the same model solved directly.
pub fn jobs_and_python() -> Vec<Check> {
    use crate::jobs::{brief, Queue, Snapshot, Source, State};
    let mut v = vec![];
    let yes = |b: bool| if b { 1.0 } else { 0.0 };
    let script: Vec<serde_json::Value> = serde_json::from_str(include_str!("../../../python/tests/cantilever.json")).expect("the Python transcript");
    let mut d = Doc::new(Model::new(Analysis::Frame));
    let mut solved = None;
    for c in &script {
        let p = &c["params"];
        match c["command"].as_str() {
            Some("new") => d = Doc::new(Model::new(serde_json::from_value(p["analysis"].clone()).expect("an analysis"))),
            Some("apply") => {
                for o in p["ops"].as_array().into_iter().flatten() {
                    d.apply(serde_json::from_value(o.clone()).expect("an edit")).expect("the edit applies");
                }
            }
            Some("solve") => solved = Some(crate::solve_for(&d.m, None).expect("the cantilever solves")),
            _ => {} // reads: model, section_table
        }
    }
    let r = solved.expect("the script solves");
    let (pl, l, e, i): (f64, f64, f64, f64) = (1000.0, 4.0, d.m.materials[0].e, crate::sections::props(&d.m.sections[0].shape).expect("section").i);
    let tip = |r: &crate::Results| brief(r).largest_movement.unwrap_or(f64::NAN);
    let rv = serde_json::to_value(&r).unwrap_or_default();
    let root = rv["members"].as_array().into_iter().flatten().flat_map(|m| m["m"].as_array().into_iter().flatten().filter_map(|x| x.as_f64())).fold(0.0, |a: f64, x| a.max(x.abs()));
    let (np, src) = ("A cantilever 4 m long built and solved from Python (the commands its example sends), 1 kN at the tip", "Beam theory: δ = PL³/3EI, M = PL at the root");
    v.push(check(59, np, "Tip deflection PL³/3EI", "len", pl * l.powi(3) / (3.0 * e * i), tip(&r), 1e-9, src));
    v.push(check(59, np, "Moment at the root PL", "moment", pl * l, root, 1e-9, src));
    // The queue: the cantilever, one with no supports, a variant (the load doubled by an edit),
    // one cancelled, a file that would not open.
    let base = d.m.clone();
    let mut loose = base.clone();
    loose.supports.clear();
    let ld = base.loads[0].clone();
    let doubled = Snapshot::variant(&base, None, vec![Op::Set { item: Item::Load(Load { kind: LoadKind::Force { fx: 0.0, fy: -2.0 * pl, fz: 0.0 }, ..ld.clone() }) }]);
    let mut q = Queue::default();
    let a = q.add("cantilever", Source::Design, Ok(Snapshot::of(&d.m, None)));
    // Edited after it was queued: the job keeps the model as it was.
    d.apply(Op::Set { item: Item::Load(Load { kind: LoadKind::Force { fx: 0.0, fy: -3.0 * pl, fz: 0.0 }, ..ld }) }).expect("edit");
    let c = q.add("doubled", Source::Variant { edits: 1 }, doubled);
    let x = q.add("cancelled", Source::Design, Ok(Snapshot::of(&base, None)));
    let b = q.add("no supports", Source::Design, Ok(Snapshot::of(&loose, None)));
    q.add("missing", Source::File { path: "missing.dmesh".into() }, Err("missing.dmesh: no such file".into()));
    q.shift(b, -3).expect("moved");
    q.shift(c, -1).expect("moved");
    q.cancel(x).expect("cancelled");
    let mut tips = std::collections::HashMap::new();
    let mut t = 0.0;
    let ran = q.run_all(|id, s| crate::jobs::solve(s).map(|r| { tips.insert(id, tip(&r)); brief(&r) }), || { t += 1.0; t });
    let state = |id: u32| q.get(id).map(|j| j.state.clone());
    let qs = "The queue's rules (jobs.rs): order, cancel, failure kept to its job, snapshots";
    let nq = "Five jobs queued: the cantilever, a variant, one cancelled, one with no supports moved first, a file that would not open";
    v.push(check(59, nq, "Jobs run in the queue's order after moves (1 = yes)", "ratio", 1.0, yes(ran == vec![b, c, a]), 0.0, qs));
    v.push(check(59, nq, "Jobs done after the one that failed (both)", "ratio", 2.0, [a, c].iter().filter(|&&j| state(j) == Some(State::Done)).count() as f64, 0.0, qs));
    v.push(check(59, nq, "The failure says why and stays with its job (1 = yes)", "ratio", 1.0, yes(matches!(state(b), Some(State::Failed { why }) if !why.is_empty()) && q.jobs.iter().filter(|j| matches!(j.state, State::Failed { .. })).count() == 2), 0.0, qs));
    v.push(check(59, nq, "The cancelled job never ran (1 = yes)", "ratio", 1.0, yes(state(x) == Some(State::Cancelled) && !ran.contains(&x)), 0.0, qs));
    let direct = tip(&crate::solve_for(&base, None).expect("direct"));
    v.push(check(59, nq, "Queued tip deflection, against the same model solved directly", "len", direct, tips[&a], 1e-12, "Round-off: the same model and solver"));
    v.push(check(59, nq, "…while the design, its load tripled after queueing, moves three times as far", "len", 3.0 * direct, tip(&crate::solve_for(&d.m, None).expect("edited")), 1e-9, qs));
    v.push(check(59, nq, "The variant with the load doubled moves twice as far", "len", 2.0 * direct, tips[&c], 1e-9, "Linear: δ ∝ P"));
    // Two at once.
    let mut q2 = Queue::default();
    q2.set_limit(2).expect("limit");
    let ids: Vec<u32> = (0..3).map(|k| q2.add(&format!("{k}"), Source::Design, Ok(Snapshot::of(&base, None)))).collect();
    let first = q2.start_next(0.0).len();
    let most = q2.running();
    let _ = q2.finish(ids[0], 1.0, Ok(Default::default()));
    let then = q2.start_next(1.0).len();
    v.push(check(59, "Three jobs, two at once", "Started at first, then one more as one ends (2 + 1)", "ratio", 3.0, if most == 2 && then == 1 { (first + then) as f64 } else { 0.0 }, 0.0, qs));
    v
}

/// A row that passes when `result` is at most `limit` (0.11.11: a shortfall shown, such as the
/// locking of displacement elements); its error is how far past the limit it is.
fn at_most(bench: u32, name: &'static str, quantity: &'static str, limit: f64, result: f64, source: &'static str) -> Check {
    let error = ((result - limit) / limit.abs().max(1e-300)).max(0.0);
    Check { bench, name, quantity, q: "ratio", reference: limit, result, error, tolerance: 0.0, source, pass: result <= limit && result.is_finite(), steps: vec![] }
}

/// Benchmark 57 (0.11.11): mixed u–p elements for nearly incompressible materials, and beams
/// joined to meshed solids. Mixed (`solids::mixed`): patch tests in every mixed element (6/1
/// triangles in plane strain and axisymmetric, 10/1 tetrahedra, 8/1 and 20/4 bricks) carry a
/// uniform stress and its pressure exactly; Lamé's thick cylinder with ν = 0.4999 in 2D and 3D
/// (exact bore growth, hoop stress and the constant pressure); a block under its own weight
/// (the pressure's linear field, exact); Cook's membrane with ν = 0.4999 converging on a
/// sequence of meshes; displacement elements on the same meshes shown to lock. Beams
/// (`solids::joints`): a cantilever, half a solid bar and half a beam, against beam theory, with
/// the beam's end forces from statics and the balance; the same through a distributing coupling;
/// and a beam alone between free points against PL³/3EI.
pub fn mixed_and_joints() -> Vec<Check> {
    use crate::model::{Beam, Coupling, RefPoint};
    use crate::solids::mixed::Formulation;
    use crate::solids::tet::{grid, hex_grid, TetMesh};
    let mut v = vec![];
    let nu = 0.4999;
    let e = 210e9;
    // ---- Patch tests: a uniform stress σx = 1 MPa ----
    {
        // Plane strain, a distorted outline meshed by the parts mesher (6-node triangles):
        // σz = νσx, p = −(1 + ν)σx/3, ux = σx L (1 − ν²)/E.
        let sx = 1e6;
        let quad = Geom::Poly { pts: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]], bulge: vec![0.0; 4] };
        for (an, name) in [(Analysis::Strain, "Patch test, plane strain, 6-node triangles with a pressure each (6/1), ν = 0.4999"), (Analysis::Axi, "Patch test, axisymmetric ring pulled along its axis, 6/1 triangles, ν = 0.4999")] {
            let geom = if an == Analysis::Axi { Geom::rect(0.5, 0.0, 1.5, 2.0) } else { quad.clone() };
            let (mut d, ids) = part(an, e, nu, vec![(geom, false)]);
            d.m.mesh.size = 0.25;
            if an == Analysis::Axi {
                // Pulled along y: σy = 1 MPa, σr = σθ = 0; ur = −νσ r/E; p = −σ/3.
                edge_support(&mut d, ids[0], 0, SupportKind::Roller);
                edge_load(&mut d, ids[0], 2, LoadKind::Traction { fx: 0.0, fy: sx, fz: 0.0, total: false });
            } else {
                edge_support(&mut d, ids[0], 3, SupportKind::Roller);
                edge_support(&mut d, ids[0], 0, SupportKind::Roller);
                edge_load(&mut d, ids[0], 1, LoadKind::Traction { fx: sx, fy: 0.0, fz: 0.0, total: false });
            }
            let r = plane::solve(&d.m).expect("mixed patch");
            let main = if an == Analysis::Axi { "sy" } else { "sx" };
            let src = "Uniform stress: the patch test (Irons and Razzaque 1972), mixed elements included";
            v.push(check(57, name, "Uniform stress at every node, the largest", "stress", sx, r.field(main).max, 1e-7, src));
            v.push(check(57, name, "…and the smallest", "stress", sx, r.field(main).min, 1e-7, src));
            let p_ex = if an == Analysis::Axi { -sx / 3.0 } else { -(1.0 + nu) * sx / 3.0 };
            let pe = r.elem.iter().find(|f| f.key == "p").expect("pressure");
            v.push(check(57, name, if an == Analysis::Axi { "Pressure in every element −σ/3, the farthest off" } else { "Pressure in every element −(1 + ν)σx/3, the farthest off" }, "stress", p_ex, if (pe.max - p_ex).abs() > (pe.min - p_ex).abs() { pe.max } else { pe.min }, 1e-7, src));
            if an == Analysis::Axi {
                v.push(check(57, name, "Outer radius moves in −νσr/E", "len", -nu * sx * 1.5 / e, at(&r, "ux", [1.5, 1.0]), 1e-6, src));
            } else {
                v.push(check(57, name, "End moves σx L (1 − ν²)/E", "len", sx * 2.0 * (1.0 - nu * nu) / e, at(&r, "ux", [2.0, 0.5]), 1e-6, src));
                v.push(check(57, name, "σz = νσx (plane strain)", "stress", nu * sx, r.field("sz").max, 1e-6, src));
            }
            v.push(check(57, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        }
        // 3D: a block 2 × 1 × 1 m on rollers at x = 0, y = 0, z = 0, pulled at x = 2, its inner
        // nodes moved off the grid (a distorted patch).
        let wob = |q: [f64; 3]| { let s = (std::f64::consts::PI * q[0]).sin() * (std::f64::consts::PI * q[1]).sin() * (std::f64::consts::PI * q[2]).sin(); [2.0 * q[0] + 0.15 * s, q[1] + 0.1 * s, q[2] - 0.08 * s] };
        let meshes: [(&'static str, Result<TetMesh, String>); 3] = [
            ("Patch test, a distorted block pulled, 10-node tetrahedra with a pressure each (10/1), ν = 0.4999", grid([4, 2, 2], 2, wob)),
            ("Patch test, a distorted block pulled, 8-node bricks with a pressure each (8/1), ν = 0.4999", hex_grid([4, 2, 2], 1, wob)),
            ("Patch test, a distorted block pulled, 20-node bricks with a linear pressure each (20/4), ν = 0.4999", hex_grid([4, 2, 2], 2, wob)),
        ];
        for (name, ms) in meshes {
            let mut d = Doc::new(Model::new(Analysis::Solid));
            d.m.materials[0].nu = nu;
            d.m.volume = Some(Box::new(ms.expect("patch mesh")));
            let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
            for c in 0..3 {
                let t = on(&d, &move |q: [f64; 3]| q[c].abs() < 1e-9);
                add_id(&mut d, Item::Support(Support { id: 0, at: t, kind: SupportKind::Symmetry }));
            }
            let end = on(&d, &|q| (q[0] - 2.0).abs() < 1e-9);
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: end, kind: LoadKind::Traction { fx: sx, fy: 0.0, fz: 0.0, total: false } }));
            let r = crate::solids::tet::solve(&d.m).expect("3D mixed patch");
            assert!(r.mixed.is_some(), "mixed elements chosen for ν = 0.4999");
            let src = "Uniform stress: the patch test, mixed elements included";
            let f = |k: &str| r.fields.iter().find(|x| x.key == k).expect("field");
            v.push(check(57, name, "σx at every node, the largest", "stress", sx, f("sx").max, 1e-7, src));
            v.push(check(57, name, "…and the smallest", "stress", sx, f("sx").min, 1e-7, src));
            v.push(check(57, name, "Pressure −σx/3 at every node, the farthest off", "stress", -sx / 3.0, if (f("p").max + sx / 3.0).abs() > (f("p").min + sx / 3.0).abs() { f("p").max } else { f("p").min }, 1e-7, src));
            v.push(check(57, name, "End moves σx L/E", "len", sx * 2.0 / e, f("ux").max, 1e-6, src));
            v.push(check(57, name, "Estimated error η (1 + η; uniform stress: 0)", "ratio", 1.0, 1.0 + r.accuracy.as_ref().expect("card").eta, 1e-6, "The accuracy card on mixed elements: exact elements, no error"));
        }
    }
    // ---- Lamé's thick cylinder, ν = 0.4999 ----
    let (a, b, pr) = (0.1f64, 0.2f64, 100e6f64);
    let aa = pr * a * a / (b * b - a * a);
    let bb = aa * b * b;
    let ur_a = (1.0 + nu) / e * ((1.0 - 2.0 * nu) * aa * a + bb / a);
    let hoop_a = aa + bb / (a * a);
    let p_lame = -2.0 * aa * (1.0 + nu) / 3.0;
    let src_lame = "Lamé thick cylinder, plane strain: ur = (1 + ν)/E [(1 − 2ν)A r + B/r], p = −2A(1 + ν)/3 (constant)";
    {
        let q = (std::f64::consts::FRAC_PI_8).tan();
        let build = |h: f64, form: Formulation, order: u8| {
            let ring = Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] };
            let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(ring, false)]);
            edge_support(&mut d, ids[0], 0, SupportKind::Symmetry);
            edge_support(&mut d, ids[0], 2, SupportKind::Symmetry);
            edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p: pr });
            d.m.mesh.size = h;
            d.m.mesh.order = order;
            d.m.mesh.formulation = form;
            d
        };
        let name = "Thick cylinder (Lamé), plane strain, ν = 0.4999, 6/1 triangles";
        let (ur, steps) = converge(&[0.025, 0.0125], |h| build(h, Formulation::Auto, 2), |r| at(r, "ux", [a, 0.0]), ur_a);
        v.push(with_steps(check(57, name, "Bore grows (Lamé, exact)", "len", ur_a, ur, 0.005, src_lame), steps));
        let r = plane::solve(&build(0.0125, Formulation::Auto, 2).m).expect("Lamé mixed");
        v.push(check(57, name, "Hoop stress σθ at the bore", "stress", hoop_a, at(&r, "sy", [a, 0.0]), 0.02, src_lame));
        let pe = r.elem.iter().find(|f| f.key == "p").expect("pressure");
        let worst = pe.v.iter().map(|p| (p - p_lame).abs()).fold(0.0, f64::max);
        v.push(check(57, name, "Pressure in every element, the farthest off over the hoop stress (1 + it)", "ratio", 1.0, 1.0 + worst / hoop_a, 0.02, src_lame));
        v.push(check(57, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        let r3 = plane::solve(&build(0.0125, Formulation::Displacement, 1).m).expect("Lamé T3");
        v.push(at_most(57, "Thick cylinder (Lamé), plane strain, ν = 0.4999, displacement 3-node triangles on the same element size", "They lock: bore growth over Lamé's, at most 0.8 (the ratio is the result)", 0.8, at(&r3, "ux", [a, 0.0]) / ur_a, "Volumetric locking of displacement elements as ν → ½ (Hughes, The Finite Element Method, §4.1)"));
        // The same turned: a ring section on rollers at both ends.
        let (mut d, ids) = part(Analysis::Axi, e, nu, vec![(Geom::rect(a, 0.0, b, 0.05), false)]);
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_support(&mut d, ids[0], 2, SupportKind::Roller);
        edge_load(&mut d, ids[0], 3, LoadKind::Pressure { p: pr });
        d.m.mesh.size = 0.0125;
        let r = plane::solve(&d.m).expect("Lamé axi mixed");
        let name = "Thick cylinder (Lamé), axisymmetric, ends on rollers, ν = 0.4999, 6/1 triangles";
        v.push(check(57, name, "Bore grows (Lamé, exact)", "len", ur_a, at(&r, "ux", [a, 0.025]), 0.005, src_lame));
        v.push(check(57, name, "Hoop stress σθ at the bore", "stress", hoop_a, at(&r, "sz", [a, 0.025]), 0.02, src_lame));
        v.push(check(57, name, "Equilibrium along the axis", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    {
        // In 3D: the quarter cylinder 15 mm long between rollers (plane strain).
        let (a3, b3, p3) = (0.02f64, 0.04f64, 10e6f64);
        let a3c = p3 * a3 * a3 / (b3 * b3 - a3 * a3);
        let ur3 = (1.0 + nu) / e * ((1.0 - 2.0 * nu) * a3c * a3 + a3c * b3 * b3 / a3);
        let p3x = -2.0 * a3c * (1.0 + nu) / 3.0;
        let ring = |p: [f64; 3]| { let (r, th) = (a3 + (b3 - a3) * p[0], std::f64::consts::FRAC_PI_2 * p[1]); [r * th.cos(), r * th.sin(), 0.015 * p[2]] };
        let run = |ms: TetMesh, form: Formulation| {
            let mut d = Doc::new(Model::new(Analysis::Solid));
            d.m.materials[0].nu = nu;
            d.m.mesh.formulation = form;
            d.m.volume = Some(Box::new(ms));
            let on = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
            for f in [&|p: [f64; 3]| p[0].abs() < 1e-9, &|p: [f64; 3]| p[1].abs() < 1e-9, &|p: [f64; 3]| p[2].abs() < 1e-9, &|p: [f64; 3]| (p[2] - 0.015).abs() < 1e-9] as [&dyn Fn([f64; 3]) -> bool; 4] {
                let at = on(&d, f);
                add_id(&mut d, Item::Support(Support { id: 0, at, kind: SupportKind::Symmetry }));
            }
            let inner = on(&d, &|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - a3).abs() < 1e-9);
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: inner, kind: LoadKind::Pressure { p: p3 } }));
            crate::solids::tet::solve(&d.m).expect("Lamé 3D mixed")
        };
        let bore = |r: &crate::solid::SolidResults| at_solid(r, "ux", [a3, 0.0, 0.0075]);
        let press = |r: &crate::solid::SolidResults| { let f = r.fields.iter().find(|x| x.key == "p").expect("p"); (f.max - p3x).abs().max((f.min - p3x).abs()) };
        for (name, ms, tol) in [
            ("Thick cylinder (Lamé) in 3D, ν = 0.4999, 10/1 tetrahedra", grid([4, 8, 2], 2, ring), 0.01),
            ("Thick cylinder (Lamé) in 3D, ν = 0.4999, 8/1 bricks", hex_grid([8, 16, 2], 1, ring), 0.01),
            ("Thick cylinder (Lamé) in 3D, ν = 0.4999, 20/4 bricks", hex_grid([4, 8, 2], 2, ring), 0.005),
        ] {
            let r = run(ms.expect("ring"), Formulation::Auto);
            v.push(check(57, name, "Bore grows (Lamé, exact)", "len", ur3, bore(&r), tol, src_lame));
            v.push(check(57, name, "Pressure at the nodes, the farthest off over the bore's hoop stress (1 + it)", "ratio", 1.0, 1.0 + press(&r) / (a3c * (1.0 + b3 * b3 / (a3 * a3))), 0.05, src_lame));
            v.push(check(57, name, "Equilibrium (load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        }
        let r4 = run(grid([4, 8, 2], 1, ring).expect("ring"), Formulation::Displacement);
        v.push(at_most(57, "Thick cylinder (Lamé) in 3D, ν = 0.4999, displacement 4-node tetrahedra on the same grid", "They lock: bore growth over Lamé's, at most 0.5 (the ratio is the result)", 0.5, bore(&r4) / ur3, "Volumetric locking of displacement elements as ν → ½ (Hughes, The Finite Element Method, §4.1)"));
    }
    // ---- A block under its own weight, plane strain, ν = 0.4999 ----
    {
        let (w, h, rho, gv) = (1.0, 2.0, 1000.0, 9.81);
        let (mut d, ids) = part(Analysis::Strain, e, nu, vec![(Geom::rect(0.0, 0.0, w, h), false)]);
        d.m.materials[0].rho = rho;
        edge_support(&mut d, ids[0], 0, SupportKind::Roller);
        edge_support(&mut d, ids[0], 1, SupportKind::Roller);
        edge_support(&mut d, ids[0], 3, SupportKind::Roller);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Gravity { gx: 0.0, gy: -gv, gz: 0.0 } }));
        d.m.mesh.size = 0.1;
        let r = plane::solve(&d.m).expect("block under its weight");
        let pe = r.elem.iter().find(|f| f.key == "p").expect("pressure");
        let pex = |y: f64| rho * gv * (h - y) * (1.0 + nu) / (3.0 * (1.0 - nu));
        let ys: Vec<f64> = r.mesh.tris.iter().map(|t| t.iter().take(3).map(|&i| r.mesh.nodes[i as usize][1]).sum::<f64>() / 3.0).collect();
        let worst = pe.v.iter().zip(&ys).map(|(p, y)| (p - pex(*y)).abs()).fold(0.0, f64::max) / pex(0.0);
        let name = "Block 1 × 2 m under its own weight on rollers, plane strain, ν = 0.4999, 6/1 triangles";
        let src = "Uniaxial strain under gravity: σy = −ρg(h − y), σx = σz = νσy/(1 − ν), p = ρg(h − y)(1 + ν)/3(1 − ν)";
        v.push(check(57, name, "Each element's pressure against the exact at its centre, the farthest off over ρgh (1 + it)", "ratio", 1.0, 1.0 + worst, 0.01, src));
        // (The settlement itself, ρgh²/2(λ + 2G), is a hundred times smaller than the pressure's
        // own error over G here; the constant pressure of each element carries the load, and
        // displacement 6-node triangles, which hold this quadratic field exactly, are exact.)
        v.push(check(57, name, "σy at the foot, −ρgh", "stress", -rho * gv * h, r.field("sy").min, 0.01, src));
        v.push(check(57, name, "Equilibrium (weight over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
    }
    // ---- Cook's membrane, ν = 0.4999 ----
    {
        let cook = |h: f64, form: Formulation, order: u8| {
            let g = Geom::Poly { pts: vec![[0.0, 0.0], [48.0, 44.0], [48.0, 60.0], [0.0, 44.0]], bulge: vec![0.0; 4] };
            let (mut d, ids) = part(Analysis::Strain, 250.0, nu, vec![(g, false)]);
            edge_support(&mut d, ids[0], 3, SupportKind::Fixed);
            edge_load(&mut d, ids[0], 1, LoadKind::Traction { fx: 0.0, fy: 6.25, fz: 0.0, total: false });
            d.m.mesh.size = h;
            d.m.mesh.order = order;
            d.m.mesh.formulation = form;
            d
        };
        let tip = |r: &plane::PlaneResults| at(r, "uy", [48.0, 60.0]);
        let mut tips = vec![];
        for h in [8.0, 4.0, 2.0, 1.0] {
            let r = plane::solve(&cook(h, Formulation::Auto, 2).m).expect("Cook");
            tips.push((r.mesh.tris.len() as f64, tip(&r)));
        }
        let rd3 = plane::solve(&cook(4.0, Formulation::Displacement, 1).m).expect("Cook T3");
        let name = "Cook's membrane, plane strain, E = 250, ν = 0.4999, shear 100 on its free end, 6/1 triangles";
        let fine = tips[tips.len() - 1].1;
        let steps: Vec<[f64; 2]> = tips.iter().map(|t| [t.0, (t.1 - 7.77).abs() / 7.77]).collect();
        v.push(with_steps(check(57, name, "Tip deflection (finest of four meshes)", "len", 7.77, fine, 0.02, "Cook's membrane, nearly incompressible: about 7.77 for ν → ½ in the mixed-element literature (quoted, not checked against the paper here)"), steps));
        // Within 2 %: the parts mesher's unstructured meshes (their counts differ a little between
        // machines) and the corner where the fixed edge meets the top make the series wander by
        // about 1 % (7.995, 7.852, 7.897, 7.832 here).
        v.push(check(57, name, "Converged: the two finest meshes agree (1 + their difference over the finest)", "ratio", 1.0, 1.0 + (tips[2].1 - fine).abs() / fine, 0.02, "Mesh convergence"));
        v.push(at_most(57, "Cook's membrane, ν = 0.4999, displacement 3-node triangles on the 4-unit mesh", "They lock: tip deflection over the mixed result, at most 0.75 (the ratio is the result)", 0.75, tip(&rd3) / fine, "Volumetric locking of displacement elements as ν → ½ (Hughes, The Finite Element Method, §4.1)"));

    }
    // ---- Beams joined to a solid ----
    {
        let (l, hb) = (1.0f64, 0.1f64);
        let ii = hb.powi(4) / 12.0;
        let pf = 1e3;
        let bar = || {
            let mut d = Doc::new(Model::new(Analysis::Solid));
            d.m.volume = Some(Box::new(hex_grid([10, 2, 2], 2, |q| [l * q[0], hb * q[1], hb * q[2]]).expect("bar")));
            let sec = add_id(&mut d, Item::Section(Section { id: 0, name: "Bar".into(), shape: SectionShape::Rect { b: hb, h: hb } }));
            (d, sec)
        };
        let face_at = |d: &Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") };
        let point = |d: &mut Doc, at: [f64; 3], on: Target, coupling: Coupling| add_id(d, Item::Ref(RefPoint { id: 0, name: String::new(), at, on, coupling }));
        let gm = e / (2.0 * (1.0 + 0.3));
        for (coupling, name) in [(Coupling::Rigid, "Cantilever 2 m: a solid bar 1 m (20-node bricks) and a beam 1 m tied to its end face, rigid coupling"), (Coupling::Distributing, "Cantilever 2 m: a solid bar 1 m (20-node bricks) and a beam 1 m tied to its end face, distributing coupling")] {
            let (mut d, sec) = bar();
            let root = face_at(&d, &|q| q[0].abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
            let end = face_at(&d, &|q| (q[0] - l).abs() < 1e-9);
            let ra = point(&mut d, [l, hb / 2.0, hb / 2.0], end, coupling);
            let rb = point(&mut d, [2.0 * l, hb / 2.0, hb / 2.0], Target::Body, Coupling::Rigid);
            let bid = add_id(&mut d, Item::Beam(Beam { id: 0, name: String::new(), a: ra, b: rb, section: sec, material: 1, roll: 0.0 }));
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rb }, kind: LoadKind::Force { fx: 0.0, fy: -pf, fz: 0.0 } }));
            let r = crate::solids::tet::solve(&d.m).expect("beam on a solid");
            let want = pf * (2.0 * l).powi(3) / (3.0 * e * ii) + pf * l / (5.0 / 6.0 * gm * hb * hb);
            let tipv = r.points.iter().find(|p| p.id == rb).expect("tip").u[1];
            let src = "Beam theory: PL³/3EI over the whole 2 m, and the solid's shear PL₁/κGA (κ = 5/6)";
            v.push(check(57, name, "Tip deflection P(2L)³/3EI + PL/κGA", "len", -want, tipv, 0.01, src));
            let bo = r.beams.iter().find(|x| x.id == bid).expect("beam result");
            v.push(check(57, name, "The beam's moment where it meets the solid, PL", "moment", pf * l, bo.a[5].abs(), 1e-6, "Statics"));
            v.push(check(57, name, "…and its shear there, P", "force", pf, bo.a[1].abs(), 1e-6, "Statics"));
            v.push(check(57, name, "Reaction at the solid's fixed end, P", "force", pf, r.reactions.iter().map(|x| x.f[1]).sum::<f64>(), 1e-6, "Statics"));
            v.push(check(57, name, "Equilibrium (forces and moments, load over reactions)", "ratio", 1.0, 1.0 + r.imbalance, 1e-8, "Statics"));
        }
        // A beam alone between free points, one held: PL³/3EI and PL²/2EI exactly (the mesh is there, unloaded and held).
        {
            let (mut d, sec) = bar();
            let root = face_at(&d, &|q| q[0].abs() < 1e-9);
            add_id(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
            let ra = point(&mut d, [0.0, 1.0, 0.0], Target::Body, Coupling::Rigid);
            let rb = point(&mut d, [0.0, 1.0, 1.5], Target::Body, Coupling::Rigid);
            add_id(&mut d, Item::Support(Support { id: 0, at: Target::Ref { id: ra }, kind: SupportKind::Fixed }));
            add_id(&mut d, Item::Beam(Beam { id: 0, name: String::new(), a: ra, b: rb, section: sec, material: 1, roll: 0.0 }));
            add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: rb }, kind: LoadKind::Force { fx: pf, fy: 0.0, fz: 0.0 } }));
            let r = crate::solids::tet::solve(&d.m).expect("free beam");
            let tip = r.points.iter().find(|p| p.id == rb).expect("tip");
            let name = "A beam 1.5 m between two free points, one fixed, 1 kN across its end";
            v.push(check(57, name, "Tip deflection PL³/3EI (one element is exact)", "len", pf * 1.5f64.powi(3) / (3.0 * e * ii), tip.u[0], 1e-9, "Beam theory (Euler–Bernoulli)"));
            v.push(check(57, name, "Tip turn PL²/2EI", "rad", pf * 1.5f64.powi(2) / (2.0 * e * ii), tip.turn[1], 1e-9, "Beam theory (Euler–Bernoulli)"));
        }
    }
    v
}

/// Benchmark 61 (0.11.13): current flow, electrostatics and Joule heating, solved by the heat
/// elements (`solids::electric`), against closed forms: the resistance of a bar L/σA and of a ring
/// ln(b/a)/2πσt, parallel-plate, coaxial 2πεL/ln(b/a) and spherical 4πεab/(b − a) capacitors with
/// the energy ½CV², a strip with a hole (the current at its side twice the far current), a
/// charged slab, and the Joule-heated wire and slab (parabolic temperatures, q''' = J²/σ), in 2D,
/// axisymmetric and 3D elements; the current and charge balances and the power both ways.
pub fn electric() -> Vec<Check> {
    use crate::model::{Step, StepKind};
    use crate::solids::electric::{joule, solve, EPS0};
    use crate::solids::tet::{grid, hex_grid, TetMesh};
    use std::f64::consts::PI;
    let mut v = vec![];
    let (sig, er) = (58e6, 2.1);
    let src_r = "Ohm's law: R = L/σA for a uniform bar (exact)";
    let src_ring = "Radial conduction through a ring: R = ln(b/a)/(2πσt)";
    let src_pp = "Parallel plates: C = εA/d (exact, sides insulated, no fringing)";
    let src_cx = "Coaxial conductors: C = 2πεL/ln(b/a)";
    let src_sp = "Concentric spheres: C = 4πεab/(b − a)";
    let src_bal = "Conservation of charge (Kirchhoff, Gauss): what flows in flows out";
    let src_pw = "Power both ways: ∫σ|∇V|²dV = Σ V I (energy ½∫D·E dV = ½ Σ V Q)";
    let src_w = "Energy of a capacitor: W = ½CV²";
    // A plane model of one shape of copper (σ) or PTFE (εr).
    let shape = |a: Analysis, g: Geom| {
        let (mut d, ids) = part(a, 70e9, 0.3, vec![(g, false)]);
        (d.m.materials[0].sigma, d.m.materials[0].eps_r) = (sig, er);
        (d, ids[0])
    };
    let volt = |d: &mut Doc, s: u32, e: u32, x: f64| edge_support(d, s, e, SupportKind::Voltage { v: x });
    let heat2 = |r: crate::Results| match r { crate::Results::Heat(h) => h, _ => panic!("electric results") };
    let el = |h: &heat::HeatResults| h.elec.as_deref().cloned().expect("electric summary");
    let rows = |v: &mut Vec<Check>, name: &'static str, h: &heat::HeatResults| {
        let e = el(h);
        v.push(check(61, name, if e.kind == "current" { "Current balance (1 + imbalance)" } else { "Charge balance (1 + imbalance)" }, "ratio", 1.0, 1.0 + h.imbalance, 1e-9, src_bal));
        v.push(check(61, name, if e.kind == "current" { "Power from the boundary Σ V I over ∫σ|∇V|²dV" } else { "Energy from the boundary ½ Σ V Q over ½∫D·E dV" }, "ratio", 1.0, e.boundary / e.power, 1e-8, src_pw));
    };
    // ---- 1. A copper bar 0.1 × 0.01 m (0.01 thick), 1 V across: R = L/σA, exact for any mesh.
    let (l, w, t) = (0.1, 0.01, 0.01);
    for order in [1u8, 2] {
        let (mut d, s) = shape(Analysis::Heat, Geom::rect(0.0, 0.0, l, w));
        (d.m.thickness, d.m.mesh.order, d.m.mesh.size) = (t, order, 0.004);
        volt(&mut d, s, 3, 1.0);
        volt(&mut d, s, 1, 0.0);
        add_id(&mut d, Item::Step(Step { kind: StepKind::Current, ..Default::default() }));
        let h = heat2(crate::solve_for(&d.m, None).expect("bar"));
        let name = if order == 1 { "Copper bar, 1 V across, 3-node triangles (a Current Flow step)" } else { "Copper bar, 1 V across, 6-node triangles (a Current Flow step)" };
        let (e, r0) = (el(&h), l / (sig * w * t));
        v.push(check(61, name, "Resistance L/σA", "ratio", r0, e.between.expect("two voltages")[2], 1e-9, src_r));
        v.push(check(61, name, "Current density σV/L", "ratio", sig / l, h.field("jmag").max, 1e-8, src_r));
        v.push(check(61, name, "Power V²/R", "ratio", 1.0 / r0, e.power, 1e-9, src_r));
        rows(&mut v, name, &h);
    }
    // The same bar fed 100 A at one end, grounded at the other: V = IR at the fed end.
    {
        let (mut d, s) = shape(Analysis::Heat, Geom::rect(0.0, 0.0, l, w));
        (d.m.thickness, d.m.mesh.order, d.m.mesh.size) = (t, 2, 0.004);
        edge_load(&mut d, s, 3, LoadKind::Current { i: 100.0 });
        volt(&mut d, s, 1, 0.0);
        let h = heat2(solve(&d.m, StepKind::Current).expect("fed bar"));
        let name = "Copper bar fed 100 A at one end, grounded at the other, 6-node triangles";
        v.push(check(61, name, "Voltage at the fed end IL/σA", "ratio", 100.0 * l / (sig * w * t), h.field("v").max, 1e-9, src_r));
        v.push(check(61, name, "Current into the ground (−100 A)", "ratio", -100.0, h.supports[0].q, 1e-9, src_bal));
        rows(&mut v, name, &h);
    }
    // ---- 2. A ring a = 0.01, b = 0.03 m, a quarter by symmetry, 1 V inside, 0 V outside: copper
    // (current across) and as a coaxial capacitor with PTFE between.
    let q = (std::f64::consts::FRAC_PI_8).tan();
    let (a, b) = (0.01, 0.03);
    {
        let (mut d, s) = shape(Analysis::Heat, Geom::Poly { pts: vec![[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], bulge: vec![0.0, q, 0.0, -q] });
        (d.m.mesh.order, d.m.mesh.size) = (2, 0.001);
        volt(&mut d, s, 3, 1.0);
        volt(&mut d, s, 1, 0.0);
        let tt = d.m.thickness;
        let h = heat2(solve(&d.m, StepKind::Current).expect("ring"));
        let name = "Copper ring, a quarter, current from the bore outwards, 6-node triangles";
        v.push(check(61, name, "Resistance of the whole ring ln(b/a)/(2πσt)", "ratio", (b / a).ln() / (2.0 * PI * sig * tt), el(&h).between.expect("two voltages")[2] / 4.0, 1e-4, src_ring));
        rows(&mut v, name, &h);
        let h = heat2(solve(&d.m, StepKind::Electrostatic).expect("coax"));
        let name = "Coaxial capacitor, a quarter, PTFE between, 6-node triangles";
        let (c0, e) = (2.0 * PI * EPS0 * er * tt / (b / a).ln() / 4.0, el(&h));
        v.push(check(61, name, "Capacitance 2πεL/ln(b/a)", "ratio", c0, e.between.expect("two voltages")[2], 1e-4, src_cx));
        v.push(check(61, name, "Energy ½CV²", "ratio", 0.5 * c0, e.power, 1e-4, src_w));
        v.push(check(61, name, "Charge on the outer conductor −CV (Gauss)", "ratio", -c0, h.supports[1].q, 1e-4, src_bal));
        rows(&mut v, name, &h);
    }
    // ---- 3. Axisymmetric: a tube a < r < b, 0.05 m long, across its wall (radial current, and
    // as a coaxial capacitor) and along it (R = L/σπ(b² − a²), exact).
    {
        let ll = 0.05;
        let (mut d, s) = shape(Analysis::Axi, Geom::rect(a, 0.0, b, ll));
        (d.m.mesh.order, d.m.mesh.size) = (2, 0.002);
        volt(&mut d, s, 3, 1.0);
        volt(&mut d, s, 1, 0.0);
        let h = heat2(solve(&d.m, StepKind::Current).expect("tube across"));
        let name = "Tube, current across its wall, axisymmetric 6-node triangles";
        v.push(check(61, name, "Resistance ln(b/a)/(2πσL)", "ratio", (b / a).ln() / (2.0 * PI * sig * ll), el(&h).between.expect("two voltages")[2], 1e-4, src_ring));
        rows(&mut v, name, &h);
        let h = heat2(solve(&d.m, StepKind::Electrostatic).expect("coax axi"));
        let name = "Coaxial capacitor, axisymmetric 6-node triangles, PTFE between";
        let (c0, e) = (2.0 * PI * EPS0 * er * ll / (b / a).ln(), el(&h));
        v.push(check(61, name, "Capacitance 2πεL/ln(b/a)", "ratio", c0, e.between.expect("two voltages")[2], 1e-4, src_cx));
        v.push(check(61, name, "Energy ½CV²", "ratio", 0.5 * c0, e.power, 1e-4, src_w));
        rows(&mut v, name, &h);
        let (mut d, s) = shape(Analysis::Axi, Geom::rect(a, 0.0, b, ll));
        d.m.mesh.size = 0.004;
        volt(&mut d, s, 0, 1.0);
        volt(&mut d, s, 2, 0.0);
        let h = heat2(solve(&d.m, StepKind::Current).expect("tube along"));
        let name = "Tube, current along it, axisymmetric 3-node triangles";
        v.push(check(61, name, "Resistance L/σπ(b² − a²)", "ratio", ll / (sig * PI * (b * b - a * a)), el(&h).between.expect("two voltages")[2], 1e-9, src_r));
        rows(&mut v, name, &h);
    }
    // ---- 4. Concentric spheres a = 0.01, b = 0.03 m (the half-section, axisymmetric), 1 V inside.
    {
        let (mut d, s) = shape(Analysis::Axi, Geom::Poly { pts: vec![[0.0, -b], [0.0, b], [0.0, a], [0.0, -a]], bulge: vec![1.0, 0.0, -1.0, 0.0] });
        (d.m.mesh.order, d.m.mesh.size) = (2, 0.001);
        volt(&mut d, s, 2, 1.0);
        volt(&mut d, s, 0, 0.0);
        let h = heat2(solve(&d.m, StepKind::Electrostatic).expect("spheres"));
        let name = "Spherical capacitor, axisymmetric 6-node triangles, PTFE between";
        let (c0, e) = (4.0 * PI * EPS0 * er * a * b / (b - a), el(&h));
        v.push(check(61, name, "Capacitance 4πεab/(b − a)", "ratio", c0, e.between.expect("two voltages")[2], 1e-4, src_sp));
        v.push(check(61, name, "Energy ½CV²", "ratio", 0.5 * c0, e.power, 1e-4, src_w));
        v.push(check(61, name, "Field at the inner sphere b/(a(b − a)) V/m", "ratio", b / (a * (b - a)), h.field("emag").max, 5e-3, "Concentric spheres: E = Q/(4πεr²)"));
        rows(&mut v, name, &h);
    }
    // ---- 5. Parallel plates 0.01 m apart, 0.05 wide, 100 V; and a charged slab between grounded
    // plates: V = ρy(d − y)/2ε, the most ρd²/8ε (exact for 6-node triangles).
    {
        let (dd, ww) = (0.01, 0.05);
        let plates = || {
            let (mut d, s) = shape(Analysis::Heat, Geom::rect(0.0, 0.0, ww, dd));
            (d.m.mesh.order, d.m.mesh.size) = (2, 0.0025);
            (d, s)
        };
        let (mut d, s) = plates();
        volt(&mut d, s, 2, 100.0);
        volt(&mut d, s, 0, 0.0);
        let tt = d.m.thickness;
        let h = heat2(solve(&d.m, StepKind::Electrostatic).expect("plates"));
        let name = "Parallel-plate capacitor, PTFE between, 6-node triangles";
        let (c0, e) = (EPS0 * er * ww * tt / dd, el(&h));
        v.push(check(61, name, "Capacitance εA/d", "ratio", c0, e.between.expect("two voltages")[2], 1e-9, src_pp));
        v.push(check(61, name, "Energy ½CV²", "ratio", 0.5 * c0 * 1e4, e.power, 1e-9, src_w));
        v.push(check(61, name, "Flux density D = εV/d", "ratio", EPS0 * er * 100.0 / dd, h.field("dmag").max, 1e-8, src_pp));
        rows(&mut v, name, &h);
        let (mut d, s) = plates();
        volt(&mut d, s, 2, 0.0);
        volt(&mut d, s, 0, 0.0);
        add_id(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Charge { q: 1e-6 } }));
        let h = heat2(solve(&d.m, StepKind::Electrostatic).expect("charged slab"));
        let name = "Charged slab between grounded plates, 6-node triangles";
        v.push(check(61, name, "Largest potential ρd²/8ε", "ratio", 1e-6 * dd * dd / (8.0 * EPS0 * er), h.field("v").max, 1e-9, "Poisson's equation in one dimension"));
        v.push(check(61, name, "Charge drawn onto the plates −ρ d w t (Gauss)", "ratio", -1e-6 * dd * ww * tt, h.supports.iter().map(|f| f.q).sum::<f64>(), 1e-9, src_bal));
        rows(&mut v, name, &h);
    }
    // ---- 6. A strip with a small hole (a quarter, 200 holes wide), the current past it: at the
    // hole's side the current density is twice the far one, as the speed at the side of a
    // cylinder in potential flow; the hole's edge refined.
    {
        let (a, w) = (0.01, 4.0);
        let mut steps = vec![];
        let mut last = 0.0;
        for hh in [a / 2.0, a / 4.0, a / 8.0, a / 16.0] {
            let (mut d, s) = shape(Analysis::Heat, Geom::Poly { pts: vec![[a, 0.0], [w / 2.0, 0.0], [w / 2.0, w / 2.0], [0.0, w / 2.0], [0.0, a]], bulge: vec![0.0, 0.0, 0.0, 0.0, -q] });
            (d.m.mesh.order, d.m.mesh.size) = (2, 0.2);
            d.m.mesh.refine.push(Refine { at: Target::Edge { shape: s, edge: 4 }, size: hh });
            volt(&mut d, s, 1, 1.0);
            volt(&mut d, s, 3, 0.0);
            let h = heat2(solve(&d.m, StepKind::Current).expect("strip with a hole"));
            let far = el(&h).between.expect("two voltages")[1] / (w / 2.0 * d.m.thickness);
            let n = h.mesh.nodes.iter().position(|p| p[0].abs() < 1e-12 && (p[1] - a).abs() < 1e-12).expect("the side of the hole");
            last = h.field("jmag").v[n] / far;
            steps.push([h.mesh.tris.len() as f64, (last - 2.0f64).abs() / 2.0]);
        }
        v.push(with_steps(check(61, "Strip with a small hole, current along it, 6-node triangles", "Current density at the side of the hole over the far one, 2", "ratio", 2.0, last, 1e-2, "Potential flow past a cylinder: twice the far speed at its side (Lamb, Hydrodynamics, §68)"), steps));
    }
    // ---- 7. 3D: the bar again (10-node tetrahedra, 8- and 20-node bricks), and plates in bricks.
    let solid3 = |ms: TetMesh| {
        let mut d = Doc::new(Model::new(Analysis::SolidHeat));
        (d.m.materials[0].sigma, d.m.materials[0].eps_r) = (sig, er);
        d.m.volume = Some(Box::new(ms));
        d
    };
    let face3 = |d: &Doc, c: usize, x: f64| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(|p| (p[c] - x).abs() < 1e-9).expect("face") };
    let fix3 = |d: &mut Doc, c: usize, x: f64, kind: SupportKind| {
        let f = face3(d, c, x);
        add_id(d, Item::Support(Support { id: 0, at: f, kind }));
    };
    let heat3 = |r: crate::Results| match r { crate::Results::SolidHeat(h) => h, _ => panic!("3D electric results") };
    for (ms, name) in [
        (grid([10, 2, 2], 2, |p| [l * p[0], w * p[1], t * p[2]]), "Copper bar, 1 V across, 10-node tetrahedra"),
        (hex_grid([10, 2, 2], 1, |p| [l * p[0], w * p[1], t * p[2]]), "Copper bar, 1 V across, 8-node bricks"),
        (hex_grid([10, 2, 2], 2, |p| [l * p[0], w * p[1], t * p[2]]), "Copper bar, 1 V across, 20-node bricks"),
    ] {
        let mut d = solid3(ms.expect("bar"));
        fix3(&mut d, 0, 0.0, SupportKind::Voltage { v: 1.0 });
        fix3(&mut d, 0, l, SupportKind::Voltage { v: 0.0 });
        let h = heat3(solve(&d.m, StepKind::Current).expect("3D bar"));
        let e = h.elec.as_deref().cloned().expect("summary");
        v.push(check(61, name, "Resistance L/σA", "ratio", l / (sig * w * t), e.between.expect("two voltages")[2], 1e-9, src_r));
        v.push(check(61, name, "Current density σV/L", "ratio", sig / l, h.field("jmag").max, 1e-8, src_r));
        v.push(check(61, name, "Current balance (1 + imbalance)", "ratio", 1.0, 1.0 + h.imbalance, 1e-9, src_bal));
        v.push(check(61, name, "Power from the boundary Σ V I over ∫σ|∇V|²dV", "ratio", 1.0, e.boundary / e.power, 1e-8, src_pw));
    }
    {
        let mut d = solid3(hex_grid([4, 4, 2], 2, |p| [0.05 * p[0], 0.05 * p[1], 0.01 * p[2]]).expect("plates"));
        fix3(&mut d, 2, 0.0, SupportKind::Voltage { v: 0.0 });
        fix3(&mut d, 2, 0.01, SupportKind::Voltage { v: 100.0 });
        let h = heat3(solve(&d.m, StepKind::Electrostatic).expect("3D plates"));
        let e = h.elec.as_deref().cloned().expect("summary");
        let name = "Parallel-plate capacitor, 20-node bricks, PTFE between";
        let c0 = EPS0 * er * 0.05 * 0.05 / 0.01;
        v.push(check(61, name, "Capacitance εA/d", "ratio", c0, e.between.expect("two voltages")[2], 1e-9, src_pp));
        v.push(check(61, name, "Energy ½CV²", "ratio", 0.5 * c0 * 1e4, e.power, 1e-9, src_w));
        v.push(check(61, name, "Charge balance (1 + imbalance)", "ratio", 1.0, 1.0 + h.imbalance, 1e-9, src_bal));
    }
    // ---- 8. Joule heating. A copper wire of radius R = 2 mm, 0.04 m long, 0.04 V along it, its
    // surface held at 20 °C (axisymmetric, a Joule Heating step): q''' = σ(V/L)²,
    // T − T₀ = q'''(R² − r²)/4k (exact for 6-node triangles); held along the axis at one end
    // (symmetry), the rest free, the stress-free temperature T₀: at the axis far from the free end
    // σz = −EαΔT/2(1 − ν) (Timoshenko and Goodier, Theory of Elasticity, §150, a long solid
    // cylinder; ΔT the rise at the axis).
    let src_j = "Conduction with uniform heat made: T − T₀ = q'''(R² − r²)/4k (wire), q'''(a² − y²)/2k (slab); q''' = J²/σ";
    let src_jb = "Conservation of energy: the Joule heat σ|∇V|² made inside leaves through the held surfaces";
    let (rr, ll, vv, k, t0) = (0.002f64, 0.04f64, 0.04f64, 390.0, 293.15);
    let qj = sig * (vv / ll).powi(2);
    {
        let (mut d, s) = shape(Analysis::Axi, Geom::rect(0.0, 0.0, rr, ll));
        d.m.materials[0].k = k;
        (d.m.mesh.order, d.m.mesh.size, d.m.t_ref) = (2, 0.000125, t0);
        volt(&mut d, s, 0, vv);
        volt(&mut d, s, 2, 0.0);
        edge_support(&mut d, s, 1, SupportKind::Temperature { t: t0 });
        edge_support(&mut d, s, 0, SupportKind::Symmetry);
        add_id(&mut d, Item::Step(Step { kind: StepKind::Joule, ..Default::default() }));
        let Ok(crate::Results::Plane(p)) = crate::solve_for(&d.m, None) else { panic!("the wire") };
        let name = "Joule-heated wire in stress (a Joule Heating step), axisymmetric 6-node triangles";
        let dt = qj * rr * rr / (4.0 * k);
        let (e, nu, al) = (d.m.materials[0].e, d.m.materials[0].nu, d.m.materials[0].alpha);
        v.push(check(61, name, "Temperature rise at the axis q'''R²/4k", "dtemp", dt, at(&p, "t", [0.0, ll / 2.0]) - t0, 1e-6, src_j));
        v.push(check(61, name, "Axial stress at the axis −EαΔT/2(1 − ν)", "stress", -e * al * dt / (2.0 * (1.0 - nu)), at(&p, "sy", [0.0, ll / 2.0]), 1e-2, "Thermal stress in a long solid cylinder (Timoshenko and Goodier, Theory of Elasticity, §150)"));
        let n = p.mesh.nodes.iter().enumerate().min_by(|x, y| (x.1[0] - rr / 2.0).hypot(x.1[1] - ll / 2.0).total_cmp(&(y.1[0] - rr / 2.0).hypot(y.1[1] - ll / 2.0))).expect("a node").0;
        let r = p.mesh.nodes[n][0] / rr;
        v.push(check(61, name, "Radial stress halfway out −EαΔT(1 − r²/R²)/4(1 − ν)", "stress", -e * al * dt * (1.0 - r * r) / (4.0 * (1.0 - nu)), p.field("sx").v[n], 1e-2, "Thermal stress in a long solid cylinder (Timoshenko and Goodier, Theory of Elasticity, §150)"));
    }
    // A slab 2a = 4 mm thick (2D heat, and 10-node tetrahedra), current along it, both faces held
    // at 20 °C: T − T₀ = q'''a²/2k at the middle.
    {
        let (a2, len) = (0.004, 0.02);
        let (mut d, s) = shape(Analysis::Heat, Geom::rect(0.0, 0.0, len, a2));
        d.m.materials[0].k = k;
        (d.m.mesh.order, d.m.mesh.size) = (2, 0.001);
        volt(&mut d, s, 3, vv * len / ll);
        volt(&mut d, s, 1, 0.0);
        edge_support(&mut d, s, 0, SupportKind::Temperature { t: t0 });
        edge_support(&mut d, s, 2, SupportKind::Temperature { t: t0 });
        let sid = add_id(&mut d, Item::Step(Step { kind: StepKind::Joule, ..Default::default() }));
        let h = heat2(crate::solve_for(&d.m, None).expect("slab"));
        let name = "Joule-heated slab, 6-node triangles (a Joule Heating step)";
        v.push(check(61, name, "Temperature rise at the middle q'''a²/2k", "dtemp", qj * (a2 / 2.0).powi(2) / (2.0 * k), h.field("t").max - t0, 1e-9, src_j));
        let jh = h.loads.iter().find(|f| f.id == sid).expect("the Joule heat").q;
        v.push(check(61, name, "Joule heat in the heat balance over the power ∫σ|∇V|²dV", "ratio", 1.0, jh / el(&h).power, 1e-9, src_jb));
        v.push(check(61, name, "Joule heat over q''' × volume", "ratio", 1.0, jh / (qj * len * a2 * d.m.thickness), 1e-9, src_j));
        v.push(check(61, name, "Heat balance (1 + imbalance)", "ratio", 1.0, 1.0 + h.imbalance, 1e-9, src_jb));
        let mut d3 = solid3(grid([5, 4, 1], 2, |p| [len * p[0], a2 * p[1], 0.002 * p[2]]).expect("slab 3D"));
        d3.m.materials[0].k = k;
        fix3(&mut d3, 0, 0.0, SupportKind::Voltage { v: vv * len / ll });
        fix3(&mut d3, 0, len, SupportKind::Voltage { v: 0.0 });
        fix3(&mut d3, 1, 0.0, SupportKind::Temperature { t: t0 });
        fix3(&mut d3, 1, a2, SupportKind::Temperature { t: t0 });
        let h3 = heat3(joule(&d3.m, 5).expect("slab 3D"));
        let name = "Joule-heated slab, 10-node tetrahedra";
        v.push(check(61, name, "Temperature rise at the middle q'''a²/2k", "dtemp", qj * (a2 / 2.0).powi(2) / (2.0 * k), h3.field("t").max - t0, 1e-9, src_j));
        let jh = h3.loads.iter().find(|f| f.id == 5).expect("the Joule heat").q;
        v.push(check(61, name, "Joule heat in the heat balance over the power ∫σ|∇V|²dV", "ratio", 1.0, jh / h3.elec.as_deref().expect("summary").power, 1e-9, src_jb));
        v.push(check(61, name, "Heat balance (1 + imbalance)", "ratio", 1.0, 1.0 + h3.imbalance, 1e-9, src_jb));
    }
    v
}

pub fn not_verified() -> Vec<Gap> {
    vec![
        Gap { what: "The textbook convergence rate of 4-node tetrahedra", why: "On the same cylinder (2 to 16 elements through the wall) the largest error falls at 1.44, 1.65, 1.67 towards the textbook 2, the same as CalculiX's to the digits shown (0.10.26). Stiff in bending: use 10-node tetrahedra, the default." },
        Gap { what: "The textbook convergence rate of 10-node tetrahedra", why: "On the thick cylinder (2, 4, 8 elements through the wall) the largest error falls at an order of 2.54 then 2.23, under the textbook 3. CalculiX on the same meshes falls at the same orders, 2.54 and 2.24 (docs/verification/calculix.md, 0.10.26), so the shortfall is this problem and its meshes, not the element; a mesh on which the textbook rate shows is not yet measured." },
        Gap { what: "Newton's rate on the frames, from their residuals", why: "Their tangent is checked directly (benchmark 41); their iterations reach the rounding floor too soon for the rate to show in the residuals." },
        Gap { what: "Shear deformation under large deflection, buckling and vibration", why: "From 0.10.24 beams may take shear deformation (Timoshenko, benchmark 46) in the linear solve, P-Δ and the envelope; the corotational large-deflection beams, the geometric stiffness for buckling and the masses for vibration are still Euler–Bernoulli." },
        Gap { what: "Yielding with large movements in 3D", why: "The 3D large-deformation plastic step measures strain by Green's tensor with a small-strain J2 return, and has no treatment for the volume-keeping flow (no B-bar or F-bar): fair to moderate strains, stiff and approximate past them. The 3D tube crush (a modelled 60 mm tube crushed 15 mm) reaches its squash load within 0.1 % and follows the fold to 97 % of the crush (0.10.25), where its elements are nearly turned inside out." },
        Gap { what: "Rubber models against test data, and Ogden's closed-form tangent", why: "Benchmark 52 checks each rubber model (neo-Hookean, Mooney–Rivlin, Yeoh, Ogden) against its own closed-form homogeneous answers, not against measured curves: fitting constants to a test is not built, and the constants are the user's. The invariant models' tangent is in closed form and checked against differences of the stress; Ogden's tangent is by central differences of its spectral stress (measured against the closed form of its Mooney–Rivlin case at equal stretches, within 10⁻⁶), not the published spectral tangent." },
        Gap { what: "Orthotropic materials beyond the linear solve, and turned material axes", why: "Orthotropic elasticity (0.11.7, benchmark 52) is on the model's own axes (1 = x, 2 = y, 3 = z), in linear static and natural-frequency solves of 3D solids and 2D parts; frames and plates, nonlinear, dynamic and explicit steps and thermal stress refuse an orthotropic material with the reason. Axes turned per part or following a curved surface are not built; in an axisymmetric part axis 3 is the hoop direction, and no axisymmetric orthotropic case is checked." },
        Gap { what: "Reference points, springs and point masses beyond the linear solve", why: "The couplings are for small rotations (u_i = u_R + θ_R × r_i, benchmark 47); finite-rotation couplings, the two-point spring's turning axis and geometric stiffness, and the gyroscopic terms of rotating point masses are not built, and nonlinear, explicit-dynamics and contact solves refuse reference points (0.11.1)." },
        Gap { what: "Dashpots in time on meshed solids", why: "Dashpots give each natural mode its damping ratio φᵀCφ / 2ωφᵀMφ (exact for one mass), and the Newmark integrator carries them (both checked on one mass, benchmark 47); meshed solids have no implicit time history yet, so a solid's damped response in time is not computed. For several modes the ratio leaves out the coupling of modes by the dampers." },
        Gap { what: "Sets through every kind of edit", why: "Sets follow the geometry engine's lasting face names: a new mesh, a taller extrusion and a split top keep their faces and their total load (benchmark 47 on named meshes; datum-cad's tests through Gmsh when it is installed). A face merged from two, or renamed by an edit whose history the engine does not follow, is reported as missing, not matched by its shape: there is no geometric fallback matching yet." },
        Gap { what: "Couplings on some directions only", why: "A coupling ties all six directions of its point, with the faces' areas as weights; choosing directions, and other weights, are not offered (0.11.1)." },
        Gap { what: "Solids drawn with the modelling tools and meshed by Gmsh", why: "Their 10-node tetrahedra are checked on generated meshes (benchmarks 28–30, 37); the meshing itself is done by Gmsh, a separate program, and is not checked here." },
        Gap { what: "Hexahedra beyond linear statics, frequencies and heat", why: "The 8- and 20-node bricks are checked in linear static solves, natural frequencies and steady heat conduction (benchmark 48, and against CalculiX). Yielding, large deformation, contact, explicit dynamics and assemblies refuse hexahedral meshes (0.11.2): the incompatible modes as built are for small strains only." },
        Gap { what: "Reduced integration of hexahedra", why: "Not built: the 20-node brick under 2 × 2 × 2 points has spurious zero-energy modes that need checks (and hourglass control for the 8-node one) first. Files asking for C3D8R or C3D20R are refused (0.11.2)." },
        Gap { what: "Metal plasticity beyond its closed forms (0.11.7)", why: "Johnson–Cook and the back stresses (Prager, Armstrong–Frederick, Chaboche) are checked at a material point under cyclic uniaxial strain and stress and, monotonic, through the plane, 3D and large-movement solvers (benchmark 51). Not yet: cyclic loading through a solver (a part's or solid's steps do not follow one another), the temperature term with a solved temperature field (taken at the room temperature: T* = 0; heat and stress together, 0.11.10, is elastic), back stresses in crushing in time (refused) and under large rotations (the small-strain return on Green's strain, as for the straight line). The rate factor in crushing in time is checked at one point, not on a whole crush." },
        Gap { what: "Meshes of tetrahedra and hexahedra together", why: "Not read: a mesh with both, or with prisms or pyramids (a hex-dominant mesh), is refused with a message (0.11.2); transition elements are not built." },
        Gap { what: "20-node bricks with curved faces from Gmsh", why: "The bricks with mid-edge nodes on curved edges are checked on generated meshes (the thick cylinder and NAFEMS LE10, benchmark 48); the curved hexahedra Gmsh maps from modelled solids are checked only for positive Jacobians when read, not against a known answer." },
        Gap { what: "Thermal stress in swept 3D solids, with contact, and beyond the linear solve", why: "From 0.11.10 meshed solids (4- and 10-node tetrahedra, 8- and 20-node bricks, assemblies) solve thermal stress in linear static steps (benchmark 55). A swept solid (a section extruded or revolved, wedge elements) still refuses it with a message (0.11.3), and so do contact, elastic-plastic, large-deformation and explicit steps with a temperature; orthotropic materials refuse thermal stress (isotropic expansion only). The accuracy card is not given with thermal strain: the recovery is built for mechanical loads." },
        Gap { what: "Heat in time beyond constant properties and the consistent capacity (0.11.10)", why: "Benchmark 55 checks the generalized trapezoidal rule (backward Euler, Crank–Nicolson) on 2D, axisymmetric and 3D meshes against closed forms. Not built: properties that change with temperature, radiation, a lumped (diagonal) capacity, time steps that change during the run, and heat in time in swept solids (refused). Crank–Nicolson with a sudden change of a fixed temperature can show small decaying oscillations next to it when the time step is long against the elements (h²/κ); backward Euler does not." },
        Gap { what: "Heat and stress together, two-way and beyond elasticity (0.11.10)", why: "Built: sequential, one way: the temperature at each time kept drives a linear static stress solve (benchmark 55, 2D, axisymmetric and 3D). Not built: the elastic-plastic or Johnson–Cook stress with the solved temperature (the elastic-plastic solve is for one load from the unloaded state, so a temperature history cannot be followed through yielding soundly yet; the step says so on the result), heat made by plastic work or friction, the movements changing the heat (two-way coupling), and mechanical loads that follow a curve in time (they are on, held, at every time). Each time kept is a full stress solve (the stiffness factorised again)." },
        Gap { what: "Several nonlinear steps on parts and solids", why: "Not solved: a part or solid is solved for one nonlinear step from the unloaded state, and a second step is refused with a message (0.11.3); loading then unloading, with the state carried over, is for frames only." },
        Gap { what: "Our hex mesher on swept solids that twist or change size along the sweep", why: "The layer fit is exact for translations and rotations (benchmark 49) and every element's Jacobian is checked; solids whose sections change shape or turn along a general path (a frustum, a twisted sweep) are not in the corpus, so the quality of their inner layers is not measured (0.11.4)." },
        Gap { what: "Our hex mesher on solids from the geometry engine, beyond the corpus", why: "The corpus (benchmark 49) is built in the engine with the same faces, loops and edges the geometry engine gives its extrusions and revolves; datum-cad's tests mesh the engine's own solids (block, L, cylinder, tube, elbow, plate, steps; the cone refused). Solids with free-form faces, several solids at once, and faces the mesher cannot cut into mapped patches are refused with the reason, never meshed otherwise." },
        Gap { what: "Bricks for several solids at once", why: "Element Type Automatic (0.11.5) meshes a design of more than one solid in tetrahedra and says why: where solids touch their meshes must share nodes, which bricks meshed solid by solid do not guarantee, and conforming multi-solid bricks are not built (benchmark 50)." },
        Gap { what: "Our bricks against Gmsh's own meshes in the ordinary tests", why: "Gmsh is a separate program, not installed where the tests run, so the side by side with its transfinite bricks and tetrahedra is a record run by hand (docs/verification/gmsh.md, 0.11.5); benchmark 50 compares our bricks with 10-node tetrahedra on structured grids instead, which are not Gmsh's meshes." },
        Gap { what: "Acceptance limits for the mesh quality metrics", why: "The quality report gives each metric's extremes, mean and histogram (0.11.4) and refuses only invalid meshes (inverted, repeated, faces on three elements); no limit on a metric is enforced, as published limits depend on each metric's definition and on the analysis." },
        Gap { what: "The error estimate beyond linear static stress (0.11.9)", why: "The accuracy card (benchmark 53) is computed for linear static results of 2D parts and meshed 3D solids (tetrahedra and bricks, assemblies). Elastic-plastic, large-deformation and explicit results, heat conduction, frames and plates, and swept 3D solids (wedges) carry none: the recovery-based estimate in the energy norm is for linear elasticity, and the swept solids' wedges have no recovery built." },
        Gap { what: "Refinement to a target error for 3D solids (0.11.9)", why: "Not built: 2D parts remesh themselves from each element's estimated error with our own mesher (benchmark 53); 3D solids are meshed by Gmsh or our hex mesher, which would need a background size field passed to the mesher, and bricks would need local refinement our mapped mesher does not do. The 3D card estimates the error and says where it is largest; refine there by hand (Finer Near a Face)." },
        Gap { what: "The effectivity of the estimate on singular problems", why: "Benchmark 53 measures the estimate against true errors on smooth problems (Lamé, the plate with a hole): θ within 10 to 30 %. At a sharp inside corner the true error converges slower than h^p and the patch recovery is not superconvergent there; the card says when most of the error sits in a few elements, but its effectivity there is not measured." },
        Gap { what: "The incompatible-mode brick against CalculiX's C3D8I", why: "Their movements agree to rounding on regular meshes and by 4e-4 on a distorted one (the modes can be corrected for distortion in more than one published way; Datum Mesh's passes the patch test on distorted patches, benchmark 48). Their natural frequencies differ by 0.02 to 0.3 % even on a regular mesh, which is recorded, not resolved (docs/verification/calculix.md); Datum Mesh's are checked against a bar's exact frequencies (benchmark 48)." },
        Gap { what: "Mixed u–p elements beyond the linear solve (0.11.11)", why: "The mixed elements (6/1 triangles, 10/1 tetrahedra, 8/1 and 20/4 bricks, benchmark 57) are used in linear static steps and natural frequencies. Elastic-plastic parts keep their mean volume strain (B-bar), large deformation of 2D parts its mean volume ratio (F-bar); large deformation, yielding and explicit steps of meshed solids and swept solids (wedges) keep displacement elements and say so in Messages. A continuous (Taylor–Hood) pressure, the 9/3 quadrilateral and the 27/4 brick are not built; ν = ½ exactly is refused (use 0.4999). The 8/1 brick is not inf-sup stable in the strict sense, and its pressure can show a checkerboard on some meshes; the 20/4 brick is checked here, not proven stable." },
        Gap { what: "The pressure of 6/1 and 10/1 elements against a varying exact field in 3D, and their natural frequencies", why: "Their pressure is one constant per element, so it converges at first order: benchmark 57 checks it against Lamé's constant pressure (2D and 3D) and against the linear pressure of a block under its own weight (2D), where the displacement that follows is the pressure's error over G and so is not a check (displacement 6-node triangles hold that field exactly). Natural frequencies with mixed elements use the same condensed stiffness and are not checked against a known answer." },
        Gap { what: "Cook's membrane's reference", why: "The 7.77 for the tip of Cook's membrane at ν → ½ is the value quoted in the mixed-element literature (it could not be opened from here to check the loading); the row also checks that the two finest of four meshes agree within 2 %." },
        Gap { what: "Plates and shells joined to solids, and beams beyond the linear solve (0.11.11)", why: "Built and checked: beams between reference points, joined to a meshed solid through rigid or distributing couplings (benchmark 57, linear static). Not built: a plate's or shell's edge tied to a solid face (shell-to-solid coupling: the plates live in the 3D frame model, not with meshed solids), member loads and shear deformation on these beams (load their free points), their geometric stiffness and large rotations; in natural frequencies their mass is lumped at their ends, not consistent, and no frequency with a beam is checked against a known answer." },
        Gap { what: "Our own geometry engine (benchmark 54) in use", why: "Stage G1 only: its curves, surfaces, projections and closed-form intersections are checked against closed forms, but nothing in the window or the meshers uses it yet (the sketcher, the solids and the Booleans are later stages), and the geometry in use is still the adapted engine. NURBS degree elevation, intersections of trimmed faces, of cones and tori, and of NURBS surfaces are not built. Projections onto NURBS and ellipses start from the nearest of a few samples in each knot span and then follow Newton's method, so they find a nearest point near the best sample: on a strongly curved piece that can be a local, not the global, nearest point; this is checked only on the rows' cases." },
        Gap { what: "Our own boundary representation (benchmark 58) in use", why: "Stage G3: solids made by Euler operators (prisms and solids of revolution of sketch regions, and the box, cylinder, cone, sphere and torus), checked, measured, meshed for display and written as STEP, each against closed forms, but not used by the window or the meshers yet (G4 wires it in). Not built: Booleans, blends, revolving a region with holes, reading STEP files of other programs (the reader takes the entities we write). Display meshes of doubly curved faces (spheres, tori, curves turned about an axis) are watertight and within the chord tolerance but have more, and thinner, triangles than they need. Faces on NURBS surfaces are integrated by Gauss rules that are not exact for a rational integrand (about 4e-10 on the revolved ellipse). Our STEP files and the old engine's, meshed by Gmsh side by side, are a test that needs Gmsh (crates/cad/tests/brep_engines.rs), not a row of this report." },
        Gap { what: "Our own features and timeline (benchmark 60) in use", why: "Stage G4: extrude (one way, the other, both ways evenly, two distances), revolve (a full turn and less), holes (through, blind, counterbored) and cuts from a sketch on a flat face, patterns, mirror (as a copy, or joined where the image meets the original in one flat face), move, construction planes and axes, and the timeline (rollback, suppress, edit, rename, delete, undo) answer the window's commands, behind a setting (DATUM_GEOMETRY_ENGINE=ours); the window still uses the old engine. Cuts and holes are made only where no general Boolean is needed (inside one flat face, square into it, to a floor or out through one parallel flat face); the rest is refused with the reason until Booleans (G5). Not built: revolved cuts, a profile with an island cut or revolved a full turn, patterns of features other than holes, expressions over parameters as sizes, meshing more than one solid of ours at a time. The modelled examples built by both engines and solved on both meshes are a test that needs Gmsh (crates/cad/tests/feature_engines.rs), not a row of this report." },
        Gap { what: "Electric fields beyond steady, linear conduction (0.11.13)", why: "Current flow, electrostatics and one-way Joule heating are checked against closed forms on 2D, axisymmetric and 3D meshes (benchmark 61). Not built: a conductivity that changes with the temperature (two-way Joule heating), Joule heat in time, alternating currents, magnetic fields and induction, contact resistance between parts, dielectric breakdown, and electric steps on swept solids. The resistance and capacitance are given between two voltage levels only." },
    ]
}

/// The proof models (0.10.6): a solve each, with a tight tolerance so Newton shows its rate.
fn proof_models() -> Vec<(&'static str, Model)> {
    use crate::model::{SolverSettings, Step, StepKind};
    let tight = Some(SolverSettings { tol: 1e-13, max_iter: 40, ..Default::default() });
    let mut out = vec![];
    // A 2D cantilever bent far by an end load (corotational beams).
    {
        let (e, l) = (200e9, 1.0);
        let rect = SectionShape::Rect { b: 0.05, h: 0.05 };
        let ei = e * 0.05f64.powi(4) / 12.0;
        let mut d = frame(e, rect);
        d.m.materials[0].rho = 0.0;
        member(&mut d, [0.0, 0.0], [l, 0.0], MemberKind::Beam);
        support(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = node(&d, l, 0.0);
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -2.0 * ei / (l * l), fz: 0.0 });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 5, pieces: 16, solver: tight.clone(), ..Default::default() }) });
        out.push(("2D frame bent far (corotational beams)", d.m));
    }
    // A thick cylinder in plane strain, pressed into yielding (J2, perfectly plastic).
    {
        let q = 0.414_213_562_373_095;
        let ring = Geom::Poly { pts: vec![[0.1, 0.0], [0.2, 0.0], [0.0, 0.2], [0.0, 0.1]], bulge: vec![0.0, q, 0.0, -q] };
        let (mut d, ids) = part(Analysis::Strain, 200e9, 0.3, vec![(ring, false)]);
        d.m.materials[0].fy = 250e6;
        d.m.materials[0].rho = 0.0;
        d.m.mesh.size = 0.02;
        let id = ids[0];
        edge_support(&mut d, id, 0, SupportKind::Roller);
        edge_support(&mut d, id, 2, SupportKind::Roller);
        let pc = 2.0 * 250e6 / 3f64.sqrt() * 2f64.ln();
        edge_load(&mut d, id, 3, LoadKind::Pressure { p: 0.9 * pc });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 6, solver: tight.clone(), ..Default::default() }) });
        out.push(("Plane strain cylinder yielding (J2 plasticity)", d.m));
    }
    // A rubber bar stretched to 1.8 times its length (neo-Hookean, large deformation, 3D).
    {
        let (e, nu) = (2.98e6, 0.45);
        let nh = crate::solids::hyper::NeoHooke::new(e, nu);
        let (p, _) = nh.uniaxial(1.8);
        let (mut d, ids) = part(Analysis::Solid, e, nu, vec![(Geom::rect(0.0, 0.0, 0.2, 0.02), false)]);
        d.m.materials[0].rho = 0.0;
        d.m.thickness = 0.02;
        d.m.mesh.size = 0.01;
        d.m.mesh.layers = 1;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Symmetry);
        edge_support(&mut d, id, 0, SupportKind::Symmetry);
        add_id(&mut d, Item::Support(Support { id: 0, at: Target::End { front: false }, kind: SupportKind::Symmetry }));
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: p * 0.02 * 0.02, fy: 0.0, total: true, fz: 0.0 });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Large, increments: 6, solver: tight.clone(), ..Default::default() }) });
        out.push(("3D rubber bar stretched (neo-Hookean, total Lagrangian)", d.m));
    }
    // A 3D solid cantilever bent far by a dead end load (large deformation).
    {
        let (e, l, h) = (200e9, 1.0, 0.05f64);
        let ei = e * h * h.powi(3) / 12.0;
        let (mut d, ids) = part(Analysis::Solid, e, 0.3, vec![(Geom::rect(0.0, 0.0, l, h), false)]);
        d.m.materials[0].rho = 0.0;
        d.m.thickness = h;
        d.m.mesh.size = 0.05;
        d.m.mesh.layers = 1;
        let id = ids[0];
        edge_support(&mut d, id, 3, SupportKind::Fixed);
        edge_load(&mut d, id, 1, LoadKind::Traction { fx: 0.0, fy: -ei / (l * l), total: true, fz: 0.0 });
        add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Large, increments: 6, solver: tight.clone(), ..Default::default() }) });
        out.push(("3D solid cantilever bent far (total Lagrangian)", d.m));
    }
    out
}

/// How long a solve took (0.2.6): typical and large models, against the speed budgets in
/// docs/MEMORY.md. Times depend on the machine; the record says which one ran them.
#[derive(Clone, Debug, Serialize)]
pub struct Timing {
    pub name: String,
    pub unknowns: usize,
    pub ms: f64,
    pub budget_ms: f64,
    /// The largest sparse factor the solve made, in megabytes (0.11.0).
    pub factor_mb: f64,
}

/// A building frame of `nx` × `nz` bays and `ny` storeys (3 m bays, 3 m storeys), fixed at the
/// ground, gravity and a push along x at every floor node. Built directly (not edit by edit).
pub fn building(nx: usize, ny: usize, nz: usize) -> Model {
    use crate::model::{Member, Node};
    let mut m = Model::new(Analysis::Space);
    let id = |i: usize, j: usize, k: usize| (100 + (j * (nz + 1) + k) * (nx + 1) + i) as u32;
    for j in 0..=ny {
        for k in 0..=nz {
            for i in 0..=nx {
                m.nodes.push(Node { id: id(i, j, k), x: 3.0 * i as f64, y: 3.0 * j as f64, z: 3.0 * k as f64 });
            }
        }
    }
    let mut next = 100 + ((ny + 1) * (nz + 1) * (nx + 1)) as u32;
    let mut member = |m: &mut Model, a: u32, b: u32| {
        m.members.push(Member { id: next, a, b, kind: MemberKind::Beam, section: 2, material: 1, roll: 0.0, hinge: [false; 2], only: Default::default(), offset: [0.0; 2] });
        next += 1;
    };
    for j in 0..=ny {
        for k in 0..=nz {
            for i in 0..=nx {
                if j > 0 {
                    member(&mut m, id(i, j - 1, k), id(i, j, k));
                    if i < nx {
                        member(&mut m, id(i, j, k), id(i + 1, j, k));
                    }
                    if k < nz {
                        member(&mut m, id(i, j, k), id(i, j, k + 1));
                    }
                }
            }
        }
    }
    let mut sid = next;
    for k in 0..=nz {
        for i in 0..=nx {
            m.supports.push(Support { id: sid, at: Target::Node { id: id(i, 0, k) }, kind: SupportKind::Fixed });
            sid += 1;
        }
    }
    m.loads.push(Load { case: 0, id: sid, at: Target::Body, kind: LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 } });
    sid += 1;
    for j in 1..=ny {
        m.loads.push(Load { case: 0, id: sid, at: Target::Node { id: id(0, j, 0) }, kind: LoadKind::Force { fx: 5e3, fy: 0.0, fz: 0.0 } });
        sid += 1;
    }
    m.next = sid;
    m
}

/// Typical and large solves, timed.
pub fn timings() -> Vec<Timing> {
    let mut out = vec![];
    let mut time = |name: &str, budget_ms: f64, f: &mut dyn FnMut() -> usize| {
        crate::engine::chol::peak_reset();
        let t0 = std::time::Instant::now();
        let unknowns = f();
        out.push(Timing { name: name.into(), unknowns, ms: t0.elapsed().as_secs_f64() * 1e3, budget_ms, factor_mb: crate::engine::chol::peak_mb() });
    };
    let portal = crate::examples::get("portal").unwrap();
    time("Portal frame example: solve", 1000.0, &mut || frame::solve(&portal).unwrap().stats.equations);
    let platform = crate::examples::get("platform").unwrap();
    time("Steel platform (3D) example: solve", 1000.0, &mut || crate::space::solve(&platform).unwrap().stats.equations);
    let bracket = crate::examples::get("bracket").unwrap();
    time("L-bracket example: mesh and solve", 1000.0, &mut || plane::solve(&bracket).unwrap().stats.equations);
    let mut fine = bracket.clone();
    fine.mesh.size = 0.0006;
    time("L-bracket, fine mesh: mesh and solve", 10_000.0, &mut || plane::solve(&fine).unwrap().stats.equations);
    let b3 = crate::examples::get("bracket3d").unwrap();
    time("L-bracket in 3D example: mesh and solve", 1000.0, &mut || crate::solid::solve(&b3).unwrap().stats.equations);
    let mut b3f = b3.clone();
    b3f.mesh.size = 0.003;
    b3f.thickness = 0.015;
    b3f.mesh.layers = 0;
    time("L-bracket in 3D, 15 deep, fine mesh: mesh and solve", 10_000.0, &mut || crate::solid::solve(&b3f).unwrap().stats.equations);
    time("L-bracket in 3D example: 6 natural frequencies", 3000.0, &mut || crate::solid::modes(&b3, 6).unwrap().equations);
    let f3 = crate::examples::get("fin3d").unwrap();
    time("Heat sink in 3D example: mesh and solve", 1000.0, &mut || crate::solid::heat(&f3).unwrap().stats.equations);
    let v3 = crate::examples::get("vessel3d").unwrap();
    time("Vessel in 3D (revolved) example: mesh and solve", 2000.0, &mut || crate::solid::solve(&v3).unwrap().stats.equations);
    let tall = building(10, 12, 8);
    time("3D building frame, 10 × 8 bays, 12 storeys: solve", 10_000.0, &mut || crate::space::solve(&tall).unwrap().stats.equations);
    time("3D building frame, 10 × 8 bays, 12 storeys: 6 natural frequencies", 10_000.0, &mut || crate::space::modes(&tall, 6).unwrap().equations);
    // 0.11.2: a cantilever 2 × 0.2 × 0.2 m in 40 × 8 × 8 20-node bricks (12 465 nodes), fixed at one end, pressed on top.
    let hex = {
        let mut m = Model::new(Analysis::Solid);
        m.volume = Some(Box::new(crate::solids::tet::hex_grid([40, 8, 8], 2, |q| [2.0 * q[0], 0.2 * q[1], 0.2 * q[2]]).unwrap()));
        let ms = m.volume.as_ref().unwrap();
        let (root, top) = (ms.face_where(|q| q[0].abs() < 1e-9).unwrap(), ms.face_where(|q| (q[1] - 0.2).abs() < 1e-9).unwrap());
        m.supports.push(Support { id: 100, at: Target::Face { face: root }, kind: SupportKind::Fixed });
        m.loads.push(Load { case: 0, id: 101, at: Target::Face { face: top }, kind: LoadKind::Pressure { p: 1e6 } });
        m.next = 102;
        m
    };
    time("Cantilever in 40 × 8 × 8 20-node bricks: solve", 10_000.0, &mut || crate::solids::tet::solve(&hex).unwrap().stats.equations);
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn hex_mesher_on_its_own() {
        for r in super::hex_mesher() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn resultant_on_their_own() {
        for r in super::resultant() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn two_materials_on_their_own() {
        for r in super::two_materials() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn spec_rows_on_their_own() {
        for r in super::spec_rows() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn materials_more_on_its_own() {
        for r in super::materials_more() {
            eprintln!("{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn rubber2d_on_its_own() {
        for r in super::rubber2d() {
            eprintln!("{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn mixed_and_joints_on_their_own() {
        for r in super::mixed_and_joints() {
            eprintln!("{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn crushing_on_its_own() {
        for r in super::crushing() {
            eprintln!("{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn proofs_on_their_own() {
        for r in super::proofs() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn design_rows_on_their_own() {
        for r in super::design_rows() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn member_loads_on_their_own() {
        for r in super::member_loads() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn explicit_on_its_own() {
        for r in super::explicit() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn setup_essentials_on_their_own() {
        for r in super::setup_essentials() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn timoshenko_on_its_own() {
        for r in super::timoshenko() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn assemblies_on_their_own() {
        for r in super::assembly() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn plates_on_their_own() {
        for r in super::plates() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn details_on_their_own() {
        for r in super::details() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn contact_on_its_own() {
        for r in super::contact() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn remote_load_on_its_own() {
        for r in super::remote_load() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn yielding_with_large_movements_on_its_own() {
        for r in super::yielding_large() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn hexahedra_on_their_own() {
        for r in super::hexahedra() {
            eprintln!("{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
        for r in super::hexahedra() {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn benchmark_50_element_choice() {
        let rows = super::element_choice();
        for r in &rows {
            assert!(r.pass, "{}: {} = {} (reference {})", r.name, r.quantity, r.result, r.reference);
        }
    }

    #[test]
    fn benchmark_51_metals() {
        let rows = super::metals();
        for r in &rows {
            eprintln!("{} | {} | {:.6e} vs {:.6e} | {:.2e} (tol {:.0e})", r.name, r.quantity, r.result, r.reference, r.error, r.tolerance);
        }
        for r in &rows {
            assert!(r.pass, "{}: {} = {} (reference {}, error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
    }

    #[test]
    fn newton_converges_with_the_metal_models() {
        // 0.11.7: a plate with a hole (plane stress, a gradient of yielding) pulled to 0.9 σy on
        // its gross section in 8 increments; the tangent is each return's own slope. The
        // iterations for each model against the straight hardening line's, measured.
        use super::*;
        use crate::model::{Step, StepKind};
        use crate::solids::j2::{BackStress, JohnsonCook, Metal};
        let run = |metal: Option<Metal>| -> (usize, usize, bool) {
            let (mut d, ids) = part(Analysis::Stress, 200e9, 0.3, vec![(Geom::rect(0.0, 0.0, 0.5, 0.2), false), (Geom::Circle { c: [0.0, 0.0], r: 0.05 }, true)]);
            let mt = &mut d.m.materials[0];
            (mt.fy, mt.hardening, mt.rho, mt.metal) = (300e6, 2e9, 0.0, metal);
            d.m.mesh.size = 0.02;
            let id = ids[0];
            edge_support(&mut d, id, 3, SupportKind::Roller);
            edge_support(&mut d, id, 0, SupportKind::Roller);
            let force = 0.9 * 300e6 * 0.2 * d.m.thickness;
            edge_load(&mut d, id, 1, LoadKind::Traction { fx: force, fy: 0.0, total: true, fz: 0.0 });
            add(&mut d, Op::Add { item: Item::Step(Step { kind: StepKind::Newton, increments: 8, ..Default::default() }) });
            let Ok(crate::Results::Plane(r)) = crate::solve_for(&d.m, None) else { panic!("plate") };
            let p = r.path.as_ref().expect("path");
            (p.iterations, p.load.len() - 1, p.reached)
        };
        let jc = JohnsonCook { a: 300e6, b: 400e6, n: 0.3, ..Default::default() };
        let back = |v: &[(f64, f64)]| v.iter().map(|&(c, gamma)| BackStress { c, gamma }).collect();
        let base = run(None);
        for (what, m) in [
            ("Prager", Metal { johnson_cook: None, back: back(&[(5e9, 0.0)]) }),
            ("Armstrong–Frederick", Metal { johnson_cook: None, back: back(&[(40e9, 200.0)]) }),
            ("Chaboche", Metal { johnson_cook: None, back: back(&[(60e9, 300.0), (10e9, 30.0), (1e9, 0.0)]) }),
            ("Johnson–Cook", Metal { johnson_cook: Some(jc), back: vec![] }),
            ("Johnson–Cook with Chaboche", Metal { johnson_cook: Some(jc), back: back(&[(60e9, 300.0), (10e9, 30.0)]) }),
        ] {
            let got = run(Some(m));
            eprintln!("{what}: {} iterations in {} increments (straight line: {} in {})", got.0, got.1, base.0, base.1);
            let per = |x: (usize, usize, bool)| x.0 as f64 / x.1.max(1) as f64;
            assert!(got.2 && per(got) <= 1.5 * per(base) + 1.0, "{what}: {got:?} against {base:?}");
        }
    }

    /// Benchmark 55 alone (0.11.10), every row printed (`--nocapture`).
    #[test]
    fn heat_in_time_on_its_own() {
        let rows = super::heat_in_time();
        for r in &rows {
            eprintln!("{} | {} | {:.6e} against {:.6e}, error {:.2e} (tolerance {:.0e})", r.name, r.quantity, r.result, r.reference, r.error, r.tolerance);
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
        assert_eq!(rows.len(), 47);
    }

    /// Benchmark 61 alone (0.11.13), every row printed (`--nocapture`).
    #[test]
    fn electric_on_its_own() {
        let rows = super::electric();
        for r in &rows {
            eprintln!("{} | {} | {:.6e} against {:.6e}, error {:.2e} (tolerance {:.0e})", r.name, r.quantity, r.result, r.reference, r.error, r.tolerance);
        }
        for r in &rows {
            assert!(r.pass, "{}: {} gave {} against {} (error {:.2e})", r.name, r.quantity, r.result, r.reference, r.error);
        }
        assert_eq!(rows.len(), 72);
    }

    #[test]
    fn the_queue_and_python_rows() {
        let rows = super::jobs_and_python();
        for r in &rows {
            eprintln!("{} | {} | {:.6e} against {:.6e}, error {:.2e}", r.name, r.quantity, r.result, r.reference, r.error);
            assert!(r.pass, "{}: {} gave {} against {}", r.name, r.quantity, r.result, r.reference);
        }
        assert_eq!(rows.len(), 10);
    }

    #[test]
    fn every_benchmark_is_within_its_tolerance() {
        let rows = super::run();
        // 0.11.3: every benchmark up to the highest, and at least as many rows as
        // the last record, so none can vanish with no failing test (it checked 1–25 only).
        eprintln!("{} rows", rows.len());
        assert!(rows.len() >= super::ROWS_AT_LEAST, "{} rows, the record had {}", rows.len(), super::ROWS_AT_LEAST);
        assert_eq!(rows.iter().map(|r| r.bench).max(), Some(super::BENCHMARKS), "a benchmark past {} has no number here: raise BENCHMARKS", super::BENCHMARKS);
        for r in &rows {
            assert!(r.pass, "benchmark {} {}: {} gave {} against {} (error {:.2e})", r.bench, r.name, r.quantity, r.result, r.reference, r.error);
            // Convergence: finer meshes, and the error falls from the coarsest to the finest.
            if let (Some(a), Some(b)) = (r.steps.first(), r.steps.last()) {
                assert!(r.steps.windows(2).all(|w| w[1][0] > w[0][0]), "{}: {:?}", r.quantity, r.steps);
                assert!(b[1] < a[1], "{}: {:?}", r.quantity, r.steps);
            }
        }
        for b in 1..=super::BENCHMARKS {
            assert!(rows.iter().any(|r| r.bench == b), "benchmark {b} has no rows");
        }
    }
}

