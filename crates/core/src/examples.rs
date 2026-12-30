//! The worked examples (File › Examples), built in code: the six chosen for the convention, and
//! blank models of each kind.

use crate::doc::{Doc, Item, Op};
use crate::model::{Analysis, Dir, Geom, Load, LoadKind, MemberKind, Model, Shape, Support, SupportKind, Target};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Example {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub analysis: Analysis,
    /// The heading it is listed under on File › Examples (0.6.1); "Blank" for the templates.
    pub group: &'static str,
}

/// The headings of File › Examples, in order, each from simple to harder.
pub const GROUPS: [&str; 7] = ["Frames and trusses", "3D frames", "Plane parts and heat", "3D solids and assemblies", "Nonlinear: large deflection, yielding, rubber", "Dynamics", "Blank"];

fn group_of(id: &str) -> &'static str {
    match id {
        "portal" | "truss" | "braced" | "xbrace" => "Frames and trusses",
        "platform" | "slab" | "bend45" => "3D frames",
        "lug" | "bracket" | "flange" | "fin" | "vessel" | "hotplate" | "busbar" => "Plane parts and heat",
        "bracket3d" | "fin3d" | "vessel3d" | "elbow" | "elbowhex" | "elbowheat" | "tubeplates" => "3D solids and assemblies",
        "lee" | "tube" | "crushtube" | "rubberpipe" | "yield3d" | "rubber" => "Nonlinear: large deflection, yielding, rubber",
        "quake" | "building" => "Dynamics",
        _ => "Blank",
    }
}

pub fn list() -> Vec<Example> {
    let e = |id, name, what, analysis| Example { id, name, what, analysis, group: group_of(id) };
    // Blank models first, then each heading of File › Examples in order (a stable sort keeps the
    // order within each heading, simple to harder).
    let mut v = vec![
        // 0.10.3: four starting points (the user); heat is a choice inside the 2D part and the 3D solid.
        e("blank-frame", "2D frame", "Beams and trusses in a plane: a beam, a portal frame, a bridge, a roof truss.", Analysis::Frame),
        e("blank-space", "3D frame", "Beams, trusses and plates in space: buildings, towers, platforms.", Analysis::Space),
        e("blank-stress", "2D part", "A flat slice of a solid: a plate with a hole, a bracket, a vessel wall. Stress or heat.", Analysis::Stress),
        e("blank-solid", "3D solid", "Model a part in 3D, mesh it and solve: stress, heat, vibration, fast events in time.", Analysis::Solid),
        e("portal", "Portal frame", "A pitched portal frame with wind on one side and load on the roof.", Analysis::Frame),
        e("truss", "Roof truss", "A 12 m roof truss of pinned bars carrying purlin loads.", Analysis::Frame),
        e("braced", "Braced frame", "A two-storey steel frame: HEB columns, IPE beams pinned at their ends, one braced bay, and dead, imposed and wind load cases with combinations.", Analysis::Frame),
        e("xbrace", "Tension-only bracing", "A two-storey frame braced with crossed rods that only pull: under wind the rods being squeezed go slack and the others carry the push; one support has settled 10 mm.", Analysis::Frame),
        e("quake", "Frame in an earthquake", "A three-storey steel frame with its floors' masses, shaken sideways by a design response spectrum: the modes, their share of the mass, and the peak forces combined by CQC (Results › Dynamics).", Analysis::Frame),
        e("lee", "Snap-through frame", "Lee's frame: two slender members at right angles, pinned at their far ends, loaded near the knee. Solved past its limit load by arc length: it snaps through (Results › Load–Deflection).", Analysis::Frame),
        e("crushtube", "Tube crushed into folds", "An aluminium tube (mean radius 20 mm, wall 2 mm, 70 mm tall) crushed 50 mm between two platens, in time: it folds over and over, each fold pressing on the last, and the force rises and falls with each new fold. Axisymmetric; solving takes about half a minute.", Analysis::Axi),
        e("rubberpipe", "Rubber pipe blown up", "A thick rubber pipe (bore 20 mm, outside 40 mm, a quarter of it, plane strain) blown up by pressure inside until its bore is half as wide again: the pressure turns with the bore as it grows, and the pipe thins. Large deformation in increments; Results › Load–Deflection shows it stiffening less and less.", Analysis::Strain),
        e("tube", "Thick tube yielding", "A thick steel tube (bore 200 mm, outside 400 mm) under 250 MPa inside, in plane strain: past its first yield the plastic zone spreads out from the bore (Equivalent plastic strain), short of collapse at 284 MPa (Results › Load–Deflection).", Analysis::Strain),
        e("lug", "Lifting lug", "A plate with a pin hole, pulled through the pin.", Analysis::Stress),
        e("bracket", "L-bracket", "An L-bracket with a fillet in the corner, where the stress gathers.", Analysis::Stress),
        e("flange", "Flange plate", "A round plate with a pressurised bore and six bolt holes.", Analysis::Stress),
        e("fin", "Heat sink", "A heat sink with four fins cooled by air.", Analysis::Heat),
        e("bracket3d", "L-bracket in 3D", "The L-bracket as a solid 10 mm thick: the stress through the thickness, in 3D.", Analysis::Solid),
        e("fin3d", "Heat sink in 3D", "The heat sink as a 3D solid 30 mm deep, cooled by air on every face, its ends too: temperatures and heat flow in 3D.", Analysis::SolidHeat),
        e("vessel", "Pressure vessel", "A cylinder with a round head under 2 MPa inside, as a half-section turned about its axis.", Analysis::Axi),
        e("vessel3d", "Vessel in 3D", "The pressure vessel revolved a quarter turn about its axis: a 3D solid with symmetry on its cut faces.", Analysis::Solid),
        e("elbowheat", "Hot pipe elbow (tetrahedra)", "The pipe elbow carrying oil at 120 °C, cooled by still air at 20 °C outside: temperatures and heat flow through the wall of an imported-style tetrahedral mesh.", Analysis::SolidHeat),
        e("elbow", "Pipe elbow (tetrahedra)", "A 90° steel pipe elbow, 120 mm across with a 10 mm wall, fixed at one end and pulled 4 kN at the other: a mesh of 10-node tetrahedra as a mesher makes one (File › Import Mesh reads yours), faces found by themselves, half of it by symmetry.", Analysis::Solid),
        e("elbowhex", "Pipe elbow (bricks)", "The same steel pipe elbow meshed in 20-node bricks (hexahedra), two through the wall: the same supports and load, a sixth as many elements as the tetrahedra, the same movement, and the stress on the bend as finer meshes give it.", Analysis::Solid),
        e("yield3d", "Holed plate yielding in 3D", "A steel plate 100 mm wide and 10 mm thick with a 20 mm hole, pulled at 250 MPa: as a 3D solid, the plastic zones grow from the hole's edges across the net section (Equivalent plastic strain; Results › Load–Deflection).", Analysis::Solid),
        e("rubber", "Rubber finger bending far", "A soft rubber finger 100 mm long, 10 × 10 mm, held at its root and pushed down 0.75 N at its tip: a large-deformation step follows it as it curls down, drawn true to size (Results › Load–Deflection).", Analysis::Solid),
        e("tubeplates", "Tube between two plates (parts)", "An aluminium tube 50 mm across with a 2 mm wall, 100 mm tall, standing between two steel plates 80 × 80 × 10 mm: three parts, the tube's wall revolved a full turn and each plate extruded, placed and tied where they touch. The bottom plate is held underneath and 1 MPa presses on the top one.", Analysis::Solid),
        e("platform", "Steel platform", "A 6 × 4 m platform on four columns, 3 m up, braced on two sides, carrying a floor load and a push from the side: a 3D frame.", Analysis::Space),
        e("building", "Building in an earthquake", "A three-storey steel building in 3D, 2 × 1 bays, with rigid concrete floors carrying their mass, shaken along x by a design spectrum: the floors sway and twist as one (Results › Dynamics).", Analysis::Space),
        e("bend45", "Curved cantilever bent out of its plane", "A 45° curved bar of radius 2.54 m, 25.4 mm square, fixed at one end and pushed 2.67 kN down at the other, out of the bend's plane: a large-deflection step follows it as it bends and twists far in 3D, drawn true to size (Results › Load–Deflection).", Analysis::Space),
        e("slab", "Floor slab", "A 6 × 4 m floor slab 200 mm thick on four columns with edge beams, carrying 5 kPa and its own weight: a plate joined to a 3D frame.", Analysis::Space),
        e("hotplate", "Heated plate", "A steel plate with a hole, fixed at its cool edge and heated at the other: thermal stress.", Analysis::Stress),
        e("busbar", "Bus bar heated by its current", "A copper bus bar carrying 2000 A past its bolt holes: the voltage, the current crowding round the holes, the heat it makes (Joule heating) and the temperatures it reaches.", Analysis::Heat),
    ];
    v.sort_by_key(|x| if x.group == "Blank" { 0 } else { 1 + GROUPS.iter().position(|g| *g == x.group).unwrap_or(GROUPS.len()) });
    v
}

/// The half pipe elbow of the tetrahedra examples: bend radius 300 mm, outside radius 60 mm, wall
/// 10 mm, 10-node tetrahedra.
fn elbow_mesh() -> Result<crate::solids::tet::TetMesh, String> {
    elbow_of(false)
}

/// The elbow's half in 10-node tetrahedra, or (0.11.2) in 20-node bricks.
fn elbow_of(hex: bool) -> Result<crate::solids::tet::TetMesh, String> {
    let (rb, ro, ri) = (0.3, 0.06, 0.05);
    let map = |q: [f64; 3]| {
        let (r, th, ph) = (ri + (ro - ri) * q[0], q[1] * std::f64::consts::PI, q[2] * std::f64::consts::FRAC_PI_2);
        let rr = rb + r * th.cos();
        [rr * ph.cos(), rr * ph.sin(), r * th.sin()]
    };
    let mut ms = if hex { crate::solids::tet::hex_grid([2, 12, 16], 2, map)? } else { crate::solids::tet::grid([2, 12, 16], 2, map)? };
    ms.source = format!("Structured mesh of {}", ms.kind());
    Ok(ms)
}

fn sup(at: Target, kind: SupportKind) -> Op {
    Op::Add { item: Item::Support(Support { id: 0, at, kind }) }
}
fn load(at: Target, kind: LoadKind) -> Op {
    Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) }
}
fn shape(geom: Geom, hole: bool) -> Op {
    Op::Add { item: Item::Shape(Shape { material: 1, geom, hole, ..Shape::default() }) }
}
fn poly(pts: &[[f64; 2]], bulge: &[(usize, f64)]) -> Geom {
    let mut b = vec![0.0; pts.len()];
    for (i, v) in bulge {
        b[*i] = *v;
    }
    Geom::Poly { pts: pts.iter().map(|p| [p[0] / 1000.0, p[1] / 1000.0]).collect(), bulge: b }
}
fn circle(x: f64, y: f64, r: f64) -> Geom {
    Geom::Circle { c: [x / 1000.0, y / 1000.0], r: r / 1000.0 }
}
fn edge(shape: u32, edge: u32) -> Target {
    Target::Edge { shape, edge }
}
fn node(d: &Doc, x: f64, y: f64) -> Target {
    Target::Node { id: d.m.nodes.iter().find(|n| (n.x - x).abs() < 1e-9 && (n.y - y).abs() < 1e-9).map(|n| n.id).unwrap_or(0) }
}
fn member(d: &Doc, a: [f64; 2], b: [f64; 2]) -> Target {
    let id = |p: [f64; 2]| d.m.nodes.iter().find(|n| (n.x - p[0]).abs() < 1e-9 && (n.y - p[1]).abs() < 1e-9).map(|n| n.id).unwrap_or(0);
    let (a, b) = (id(a), id(b));
    Target::Member { id: d.m.members.iter().find(|m| (m.a == a && m.b == b) || (m.a == b && m.b == a)).map(|m| m.id).unwrap_or(0) }
}
const QUARTER: f64 = 0.414_213_562_373_095; // tan(90°/4)

/// A worked example by id (None if there is no such example).
pub fn get(id: &str) -> Option<Model> {
    let ex = list().into_iter().find(|e| e.id == id)?;
    let mut d = Doc::new(Model::new(ex.analysis));
    d.m.name = ex.name.into();
    let r = build(id, &mut d);
    debug_assert!(r.is_ok(), "{id}: {r:?}");
    r.ok()?;
    Some(d.m)
}

fn build(id: &str, d: &mut Doc) -> Result<(), String> {
    let mm = 0.001;
    match id {
        "platform" => {
            d.m.notes = "Four fixed columns 3 m high at the corners of a 6 × 4 m plan; edge beams round the top and a middle beam across; one diagonal brace on the back and one on the left side. Floor 8 kN/m on the three cross beams, 4 kN pushing along x at the two left corners, and self-weight.".into();
            let (w, dp, h) = (6.0, 4.0, 3.0);
            let mut bars: Vec<([f64; 3], [f64; 3], MemberKind)> = vec![];
            for [x, z] in [[0.0, 0.0], [w, 0.0], [0.0, dp], [w, dp]] {
                bars.push(([x, 0.0, z], [x, h, z], MemberKind::Beam));
            }
            for z in [0.0, dp] {
                bars.push(([0.0, h, z], [w / 2.0, h, z], MemberKind::Beam));
                bars.push(([w / 2.0, h, z], [w, h, z], MemberKind::Beam));
            }
            for x in [0.0, w / 2.0, w] {
                bars.push(([x, h, 0.0], [x, h, dp], MemberKind::Beam));
            }
            bars.push(([0.0, 0.0, 0.0], [w / 2.0, h, 0.0], MemberKind::Truss));
            bars.push(([0.0, 0.0, dp], [0.0, h, 0.0], MemberKind::Truss));
            for (a, b, kind) in &bars {
                d.apply(Op::AddMember { from: [a[0], a[1]], to: [b[0], b[1]], kind: *kind, section: None, material: None, z: [a[2], b[2]] })?;
            }
            // Braces: a 76.1 × 4 tube.
            let mut brace = d.m.sections[0].clone();
            brace.id = 0;
            brace.name = "Tube 76.1 × 4".into();
            brace.shape = crate::model::SectionShape::Tube { d: 0.0761, t: 0.004 };
            let bs = d.apply(Op::Add { item: Item::Section(brace) })?[0];
            let at = |d: &Doc, p: [f64; 3]| d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), p) < 1e-9).map(|n| n.id).unwrap_or(0);
            let mut ops = vec![];
            for mb in d.m.members.iter().filter(|m| m.kind == MemberKind::Truss) {
                ops.push(Op::Set { item: Item::Member(crate::model::Member { section: bs, ..mb.clone() }) });
            }
            for [x, z] in [[0.0, 0.0], [w, 0.0], [0.0, dp], [w, dp]] {
                ops.push(sup(Target::Node { id: at(d, [x, 0.0, z]) }, SupportKind::Fixed));
            }
            for x in [0.0, w / 2.0, w] {
                let (a, b) = (at(d, [x, h, 0.0]), at(d, [x, h, dp]));
                let id = d.m.members.iter().find(|m| (m.a == a && m.b == b) || (m.a == b && m.b == a)).map(|m| m.id).unwrap_or(0);
                ops.push(load(Target::Member { id }, LoadKind::Dist { w1: -8e3, w2: -8e3, dir: Dir::Y }));
            }
            for z in [0.0, dp] {
                ops.push(load(Target::Node { id: at(d, [0.0, h, z]) }, LoadKind::Force { fx: 4e3, fy: 0.0, fz: 0.0 }));
            }
            ops.push(load(Target::Body, LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 }));
            d.apply(Op::Batch(ops))?;
        }
        "xbrace" => {
            d.m.notes = "Two storeys of 3.5 m, one bay of 5 m: HEB 200 columns pinned at the base, IPE 300 beams pinned to them, so only the bracing keeps it standing. Each storey is braced by two crossed 20 mm rods that only pull (Inspector › Carries). Wind 20 kN and 10 kN from the left at the floors, 15 kN/m down on each beam; the right support has settled 10 mm. Solve: the rods running down to the right carry the wind; the others are slack, shown dashed.".into();
            let sec = |d: &mut Doc, name: &str, shape: crate::model::SectionShape| -> Result<u32, String> { Ok(d.apply(Op::Add { item: Item::Section(crate::model::Section { id: 0, name: name.into(), shape }) })?[0]) };
            let col = sec(d, "HEB 200", crate::steel::find("HEB 200").ok_or("table")?.shape)?;
            let beam = sec(d, "IPE 300", crate::steel::find("IPE 300").ok_or("table")?.shape)?;
            let rod = sec(d, "Round bar 20", crate::model::SectionShape::Circle { d: 0.02 })?;
            d.apply(Op::Delete { ids: vec![d.m.sections[0].id] })?;
            let add = |d: &mut Doc, a: [f64; 2], b: [f64; 2], kind: MemberKind, section: u32| d.apply(Op::AddMember { from: a, to: b, kind, section: Some(section), material: None, z: [0.0; 2] }).map(|_| ());
            for (y0, y1) in [(0.0, 3.5), (3.5, 7.0)] {
                add(d, [0.0, y0], [0.0, y1], MemberKind::Beam, col)?;
                add(d, [5.0, y0], [5.0, y1], MemberKind::Beam, col)?;
                add(d, [0.0, y1], [5.0, y1], MemberKind::Beam, beam)?;
                add(d, [0.0, y0], [5.0, y1], MemberKind::Truss, rod)?;
                add(d, [5.0, y0], [0.0, y1], MemberKind::Truss, rod)?;
            }
            let ms: Vec<crate::model::Member> = d.m.members.iter().filter(|b| b.section != col).cloned().collect();
            d.apply(Op::Batch(ms.into_iter().map(|b| {
                let (hinge, only) = if b.section == beam { ([true, true], crate::model::Only::Both) } else { (b.hinge, crate::model::Only::Tension) };
                Op::Set { item: Item::Member(crate::model::Member { hinge, only, ..b }) }
            }).collect()))?;
            let mut ops = vec![sup(node(d, 0.0, 0.0), SupportKind::Pinned), sup(node(d, 5.0, 0.0), SupportKind::Pinned)];
            ops.push(load(node(d, 0.0, 3.5), LoadKind::Force { fx: 20e3, fy: 0.0, fz: 0.0 }));
            ops.push(load(node(d, 0.0, 7.0), LoadKind::Force { fx: 10e3, fy: 0.0, fz: 0.0 }));
            for y in [3.5, 7.0] {
                ops.push(load(member(d, [0.0, y], [5.0, y]), LoadKind::Dist { w1: -15e3, w2: -15e3, dir: Dir::Y }));
            }
            ops.push(load(node(d, 5.0, 0.0), LoadKind::Settlement { dx: 0.0, dy: -0.01, dz: 0.0 }));
            d.apply(Op::Batch(ops))?;
        }
        "quake" => {
            d.m.notes = "Three storeys of 3.5 m, one bay of 6 m: HEB 300 columns fixed at the base, IPE 400 beams, rigid joints, the beams rigid for 0.15 m at each end (half the columns' depth). Each floor carries 40 t (20 t at each end of its beam). One response spectrum step along x, 5 % damping, 6 modes combined by CQC; the spectrum rises to a plateau of 7.36 m/s² from 0.15 to 0.5 s and falls as 1/T after (an example shape: use your own code's).".into();
            let sec = |d: &mut Doc, name: &str| -> Result<u32, String> { Ok(d.apply(Op::Add { item: Item::Section(crate::model::Section { id: 0, name: name.into(), shape: crate::steel::find(name).ok_or("table")?.shape }) })?[0]) };
            let (col, beam) = (sec(d, "HEB 300")?, sec(d, "IPE 400")?);
            d.apply(Op::Delete { ids: vec![d.m.sections[0].id] })?;
            for k in 0..3 {
                let (y0, y1) = (3.5 * k as f64, 3.5 * (k + 1) as f64);
                for x in [0.0, 6.0] {
                    d.apply(Op::AddMember { from: [x, y0], to: [x, y1], kind: MemberKind::Beam, section: Some(col), material: None, z: [0.0; 2] })?;
                }
                d.apply(Op::AddMember { from: [0.0, y1], to: [6.0, y1], kind: MemberKind::Beam, section: Some(beam), material: None, z: [0.0; 2] })?;
            }
            // The beams are rigid for half a column's depth at each end (0.15 m): end offsets.
            let beams: Vec<crate::model::Member> = d.m.members.iter().filter(|b| b.section == beam).cloned().collect();
            d.apply(Op::Batch(beams.into_iter().map(|b| Op::Set { item: Item::Member(crate::model::Member { offset: [0.15, 0.15], ..b }) }).collect()))?;
            let mut ops = vec![sup(node(d, 0.0, 0.0), SupportKind::Fixed), sup(node(d, 6.0, 0.0), SupportKind::Fixed)];
            for k in 1..=3 {
                for x in [0.0, 6.0] {
                    ops.push(load(node(d, x, 3.5 * k as f64), LoadKind::mass(20_000.0)));
                }
            }
            let sa = 7.36;
            let mut spec = vec![[0.0, 0.4 * sa], [0.15, sa], [0.5, sa]];
            for t in [0.75, 1.0, 1.5, 2.0, 3.0, 4.0] {
                spec.push([t, sa * 0.5 / t]);
            }
            ops.push(Op::Add { item: Item::Step(crate::model::Step { name: "Earthquake along x".into(), kind: crate::model::StepKind::Spectrum, along: [1.0, 0.0, 0.0], spectrum: spec, damping: 0.05, modes: 6, cqc: true, pieces: 4, ..Default::default() }) });
            d.apply(Op::Batch(ops))?;
        }
        "rubberpipe" => {
            d.m.notes = "A quarter of a long rubber pipe (bore radius 10 mm, outside 20 mm), plane strain, held by rollers on its two cut faces. Rubber: E = 3 MPa, ν = 0.499 (nearly incompressible), neo-Hookean. 0.426 MPa inside, in a large-deformation step of 20 increments: the pressure follows the bore as it grows, and the bore ends 1.5 times as wide, as the incompressible solution (Rivlin 1949) says for this pressure (benchmark 43).".into();
            let (a, b) = (10.0, 20.0);
            d.apply(shape(poly(&[[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], &[(1, QUARTER), (3, -QUARTER)]), false))?;
            d.m.mesh.size = 0.0015;
            let mt = &mut d.m.materials[0];
            mt.name = "Rubber (neo-Hookean)".into();
            mt.e = 2.98e6;
            mt.nu = 0.499;
            mt.rho = 1100.0;
            mt.fy = 0.0;
            let id = d.m.shapes[0].id;
            d.apply(Op::Batch(vec![
                Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 0 }, kind: SupportKind::Roller }) },
                Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: 2 }, kind: SupportKind::Roller }) },
                Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Edge { shape: id, edge: 3 }, kind: LoadKind::Pressure { p: 0.4257e6 } }) },
                Op::Add { item: Item::Step(crate::model::Step { kind: crate::model::StepKind::Large, increments: 20, name: "Blow up".into(), ..Default::default() }) },
            ]))?;
        }
        "crushtube" => {
            let name = d.m.name.clone();
            d.m = crate::solids::crush::tube(0.02, 0.002, 0.07, 0.05, 240e6, 0.0005, 0.02, 2e-7);
            d.m.name = name;
            d.m.notes = "The wall of a round aluminium tube as its half-section (x is the radius): mean radius 20 mm, wall 2 mm, 70 mm tall, perfectly plastic at 240 MPa. Its foot is held on the bottom platen; the top platen comes down 50 mm in 0.02 s (2.5 m/s, starting smoothly), holding the top edge from moving outwards. Solve › Steps: one crushing step in time (explicit), its time step 0.2 µs made stable by mass scaling. Watch it fold in Animate › Play, and see the force against the crush in Results › Load–Deflection: the first peak is the squash load σy × the wall's area (60 kN); after it the force swings round a mean near 34 kN, which the theory of axisymmetric folding (Abramowicz and Jones 1984) puts at 34 kN.".into();
        }
        "tube" => {
            d.m.notes = "A quarter of a thick tube, bore radius 100 mm, outside 200 mm, in plane strain (a long tube), of S355 steel, perfectly plastic. 250 MPa inside, in an elastic-plastic step of 10 increments. It first yields at the bore near 177 MPa; the plastic zone then spreads outwards. Hill's limit analysis gives collapse at 2(σy/√3) ln 2 = 284 MPa: try 300 MPa and it collapses.".into();
            let (a, b) = (100.0, 200.0);
            d.apply(shape(poly(&[[a, 0.0], [b, 0.0], [0.0, b], [0.0, a]], &[(1, QUARTER), (3, -QUARTER)]), false))?;
            d.m.mesh.size = 0.012;
            let id = d.m.shapes[0].id;
            d.apply(Op::Batch(vec![
                sup(Target::Edge { shape: id, edge: 0 }, SupportKind::Roller),
                sup(Target::Edge { shape: id, edge: 2 }, SupportKind::Roller),
                load(Target::Edge { shape: id, edge: 3 }, LoadKind::Pressure { p: 250e6 }),
                Op::Add { item: Item::Step(crate::model::Step { name: "Pressure, elastic-plastic".into(), kind: crate::model::StepKind::Newton, increments: 10, ..Default::default() }) },
            ]))?;
        }
        "lee" => {
            d.m.notes = "Lee's frame (NAFEMS NL7), without self-weight: a 1.2 m column and a 1.2 m beam joined rigidly at the knee, pinned at the base and at the beam's far end; 3 kN down on the beam 0.24 m from the knee. A 30 × 20 mm bar of E = 7.2 GPa, so EI/L² = 100 N: the frame's first limit is near PL²/EI = 18.5, 1.85 kN. One step past limit loads (arc length) follows it over the top, down and back up to the full load.".into();
            let mut mt = d.m.materials[0].clone();
            mt.name = "Lee's frame material (E = 7.2 GPa)".into();
            mt.e = 7.2e9;
            mt.rho = 2700.0;
            mt.fy = 0.0;
            d.m.materials[0] = mt;
            d.m.sections[0].name = "Bar 30 × 20".into();
            d.m.sections[0].shape = crate::model::SectionShape::Rect { b: 0.03, h: 0.02 };
            for (a, b) in [([0.0, 0.0], [0.0, 1.2]), ([0.0, 1.2], [0.24, 1.2]), ([0.24, 1.2], [1.2, 1.2])] {
                d.apply(Op::AddMember { from: a, to: b, kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] })?;
            }
            let at = node(d, 0.24, 1.2);
            let Target::Node { id: mon } = at else { unreachable!() };
            d.apply(Op::Batch(vec![
                sup(node(d, 0.0, 0.0), SupportKind::Pinned),
                sup(node(d, 1.2, 1.2), SupportKind::Pinned),
                load(at, LoadKind::Force { fx: 0.0, fy: -3e3, fz: 0.0 }),
                Op::Add { item: Item::Step(crate::model::Step { name: "Past the limit".into(), kind: crate::model::StepKind::Arc, increments: 20, pieces: 10, monitor: Some(mon), ..Default::default() }) },
            ]))?;
        }
        "building" => {
            d.m.notes = "Three storeys of 3.5 m, two bays of 6 m along x and one of 5 m along z. HEB 300 columns fixed at the base, IPE 400 beams with rigid joints. The floors are rigid in their plane (Model › Rigid floors) and each carries 60 t, 10 t at each of its six column heads. One response spectrum step along x: 5 % damping, 9 modes, CQC; the same spectrum shape as the frame in an earthquake.".into();
            let sec = |d: &mut Doc, name: &str| -> Result<u32, String> { Ok(d.apply(Op::Add { item: Item::Section(crate::model::Section { id: 0, name: name.into(), shape: crate::steel::find(name).ok_or("table")?.shape }) })?[0]) };
            let (col, beam) = (sec(d, "HEB 300")?, sec(d, "IPE 400")?);
            d.apply(Op::Delete { ids: vec![d.m.sections[0].id] })?;
            let (xs, zs) = ([0.0, 6.0, 12.0], [0.0, 5.0]);
            let m3 = |d: &mut Doc, a: [f64; 3], b: [f64; 3], s: u32| d.apply(Op::AddMember { from: [a[0], a[1]], to: [b[0], b[1]], kind: MemberKind::Beam, section: Some(s), material: None, z: [a[2], b[2]] }).map(|_| ());
            for k in 0..3 {
                let (y0, y1) = (3.5 * k as f64, 3.5 * (k + 1) as f64);
                for x in xs {
                    for z in zs {
                        m3(d, [x, y0, z], [x, y1, z], col)?;
                    }
                }
                for z in zs {
                    m3(d, [0.0, y1, z], [6.0, y1, z], beam)?;
                    m3(d, [6.0, y1, z], [12.0, y1, z], beam)?;
                }
                for x in xs {
                    m3(d, [x, y1, 0.0], [x, y1, 5.0], beam)?;
                }
            }
            d.m.rigid_floors = true;
            let at = |d: &Doc, p: [f64; 3]| Target::Node { id: d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), p) < 1e-9).map(|n| n.id).unwrap_or(0) };
            let mut ops = vec![];
            for x in xs {
                for z in zs {
                    ops.push(sup(at(d, [x, 0.0, z]), SupportKind::Fixed));
                    for k in 1..=3 {
                        ops.push(load(at(d, [x, 3.5 * k as f64, z]), LoadKind::mass(10_000.0)));
                    }
                }
            }
            let sa = 7.36;
            let mut spec = vec![[0.0, 0.4 * sa], [0.15, sa], [0.5, sa]];
            for t in [0.75, 1.0, 1.5, 2.0, 3.0, 4.0] {
                spec.push([t, sa * 0.5 / t]);
            }
            ops.push(Op::Add { item: Item::Step(crate::model::Step { name: "Earthquake along x".into(), kind: crate::model::StepKind::Spectrum, along: [1.0, 0.0, 0.0], spectrum: spec, damping: 0.05, modes: 9, cqc: true, pieces: 2, ..Default::default() }) });
            d.apply(Op::Batch(ops))?;
        }
        "bend45" => {
            d.m.notes = "The 45° bend of Bathe and Bolourchi: radius 100 in (2.54 m), a 1 in (25.4 mm) square bar, E = 10⁷ psi (68.95 GPa), ν = 0; fixed at one end, 600 lbf (2.669 kN) down at the free end, across the plane the bend lies in. Eight straight members along the arc, each cut into four pieces. The free end moves about 1.36 m down, a third of the radius back towards the root, as the bar bends and twists.".into();
            let mut mt = d.m.materials[0].clone();
            mt.name = "Aluminium-like (E = 68.95 GPa, ν = 0)".into();
            mt.e = 68.95e9;
            mt.nu = 0.0;
            mt.rho = 2700.0;
            mt.fy = 0.0;
            d.m.materials[0] = mt;
            d.m.sections[0].name = "Bar 25.4 × 25.4".into();
            d.m.sections[0].shape = crate::model::SectionShape::Rect { b: 0.0254, h: 0.0254 };
            let r = 2.54;
            let p = |k: usize| { let t = std::f64::consts::FRAC_PI_4 * k as f64 / 8.0; [r * t.sin(), 0.0, r * (1.0 - t.cos())] };
            for k in 0..8 {
                let (a, b) = (p(k), p(k + 1));
                d.apply(Op::AddMember { from: [a[0], a[1]], to: [b[0], b[1]], kind: MemberKind::Beam, section: None, material: None, z: [a[2], b[2]] })?;
            }
            let at = |d: &Doc, q: [f64; 3]| d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), q) < 1e-9).map(|n| n.id).unwrap_or(0);
            let (root, tip) = (at(d, p(0)), at(d, p(8)));
            d.apply(Op::Batch(vec![
                sup(Target::Node { id: root }, SupportKind::Fixed),
                load(Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -2669.0, fz: 0.0 }),
                Op::Add { item: Item::Step(crate::model::Step { name: "Large deflection".into(), kind: crate::model::StepKind::Newton, increments: 10, pieces: 4, monitor: Some(tip), ..Default::default() }) },
            ]))?;
        }
        "tubeplates" => {
            d.m.notes = "Three parts (Model tree › Parts): the tube is its wall's section, 23 to 25 mm from the axis and 100 mm tall, revolved a full turn about the vertical axis; each plate is an 80 mm square extruded 10 mm and turned to lie flat, one under the tube and one on top. Where they touch they are tied. Aluminium tube, steel plates. The bottom plate's underside is held; 1 MPa (6.4 kN) presses on the top plate. A first step towards crushing the tube, which needs contact and explicit dynamics (0.6.1 and 0.6.2).".into();
            let mm = 0.001;
            let mut al = d.m.materials[0].clone();
            al.id = 0;
            al.name = "Aluminium 6061-T6".into();
            al.e = 68.9e9;
            al.nu = 0.33;
            al.rho = 2700.0;
            al.fy = 276e6;
            al.k = 167.0;
            al.alpha = 23.6e-6;
            let al = d.apply(Op::Add { item: Item::Material(al) })?[0];
            let steel = d.m.materials[0].id;
            let part = |d: &mut Doc, name: &str, depth: f64, angle: f64, at: [f64; 3], turn: [f64; 3], material: u32, size: f64, geom: Geom| -> Result<(u32, u32), String> {
                let p = d.apply(Op::Add { item: Item::Part(crate::model::Part { name: name.into(), depth, angle, at, turn, material, size, ..Default::default() }) })?[0];
                let s = d.apply(Op::Add { item: Item::Shape(Shape { geom, material, part: p, ..Default::default() }) })?[0];
                Ok((p, s))
            };
            let flat = [-std::f64::consts::FRAC_PI_2, 0.0, 0.0];
            let (tube, _) = part(d, "Tube", 0.0, std::f64::consts::TAU, [0.0; 3], [0.0; 3], al, 2.5 * mm, Geom::rect(23.0 * mm, 0.0, 25.0 * mm, 100.0 * mm))?;
            let (base, _) = part(d, "Base plate", 10.0 * mm, 0.0, [0.0, -10.0 * mm, 0.0], flat, steel, 8.0 * mm, Geom::rect(-40.0 * mm, -40.0 * mm, 40.0 * mm, 40.0 * mm))?;
            let (top, _) = part(d, "Top plate", 10.0 * mm, 0.0, [0.0, 100.0 * mm, 0.0], flat, steel, 8.0 * mm, Geom::rect(-40.0 * mm, -40.0 * mm, 40.0 * mm, 40.0 * mm))?;
            let _ = tube;
            d.apply(Op::Batch(vec![
                sup(Target::PartEnd { part: base, front: false }, SupportKind::Fixed),
                load(Target::PartEnd { part: top, front: true }, LoadKind::Pressure { p: 1e6 }),
            ]))?;
        }
        "slab" => {
            d.m.notes = "A floor 3 m up: a 6 × 4 m slab 200 mm thick (plate on the Plan plane) on four fixed columns, with edge beams joined to the slab along its edges. Concrete-like material (E = 30 GPa, ν = 0.2, 2 500 kg/m³). 5 kPa imposed load on the slab and self-weight.".into();
            let mut mt = d.m.materials[0].clone();
            mt.name = "Concrete C30/37 (elastic)".into();
            mt.e = 30e9;
            mt.nu = 0.2;
            mt.rho = 2500.0;
            mt.fy = 0.0;
            mt.alpha = 10e-6;
            d.m.materials[0] = mt;
            d.m.sections[0].name = "Rectangle 300 × 300".into();
            d.m.sections[0].shape = crate::model::SectionShape::Rect { b: 0.3, h: 0.3 };
            let (w, dp, h) = (6.0, 4.0, 3.0);
            for [x, z] in [[0.0, 0.0], [w, 0.0], [0.0, -dp], [w, -dp]] {
                d.apply(Op::AddMember { from: [x, 0.0], to: [x, h], kind: MemberKind::Beam, section: None, material: None, z: [z, z] })?;
            }
            for (a, b) in [([0.0, 0.0], [w, 0.0]), ([w, 0.0], [w, -dp]), ([w, -dp], [0.0, -dp]), ([0.0, -dp], [0.0, 0.0])] {
                d.apply(Op::AddMember { from: [a[0], h], to: [b[0], h], kind: MemberKind::Beam, section: None, material: None, z: [a[1], b[1]] })?;
            }
            let plate = crate::model::Plate { plane: crate::model::PlaneKind::Xz, depth: h, t: 0.2 };
            let id = d.apply(Op::Add { item: Item::Shape(Shape { name: "Slab".into(), geom: Geom::rect(0.0, 0.0, w, dp), material: d.m.materials[0].id, plate: Some(plate), ..Shape::default() }) })?[0];
            d.m.mesh.size = 0.25;
            let at = |d: &Doc, p: [f64; 3]| d.m.nodes.iter().find(|n| crate::model::dist3(n.at(), p) < 1e-9).map(|n| n.id).unwrap_or(0);
            let mut ops = vec![];
            for [x, z] in [[0.0, 0.0], [w, 0.0], [0.0, -dp], [w, -dp]] {
                ops.push(sup(Target::Node { id: at(d, [x, 0.0, z]) }, SupportKind::Fixed));
            }
            ops.push(load(Target::Plate { shape: id }, LoadKind::Pressure { p: 5e3 }));
            ops.push(load(Target::Body, LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 }));
            d.apply(Op::Batch(ops))?;
        }
        "portal" => {
            d.m.notes = "Span 12 m, eaves 5 m, ridge 6.5 m; fixed bases. Wind 2 kN/m on the left column, 6 kN/m down on the rafters.".into();
            let p = [[0.0, 0.0], [0.0, 5.0], [6.0, 6.5], [12.0, 5.0], [12.0, 0.0]];
            for w in p.windows(2) {
                d.apply(Op::AddMember { from: w[0], to: w[1], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] })?;
            }
            let mut ops = vec![sup(node(d, 0.0, 0.0), SupportKind::Fixed), sup(node(d, 12.0, 0.0), SupportKind::Fixed)];
            ops.push(load(member(d, p[0], p[1]), LoadKind::Dist { w1: 2e3, w2: 2e3, dir: Dir::X }));
            ops.push(load(member(d, p[1], p[2]), LoadKind::Dist { w1: -6e3, w2: -6e3, dir: Dir::Y }));
            ops.push(load(member(d, p[2], p[3]), LoadKind::Dist { w1: -6e3, w2: -6e3, dir: Dir::Y }));
            d.apply(Op::Batch(ops))?;
        }
        "braced" => {
            d.m.notes = "Two storeys of 3.5 m and two bays of 6 m. Columns HEB 200, continuous; floor and roof beams IPE 300, pinned to the columns at both ends (simple connections); the left bay braced with 30 mm round bars. Pinned bases. Load cases: dead (8 kN/m on the floor, 5 kN/m on the roof), imposed (10 and 3 kN/m) and wind from the left (12 kN and 6 kN at the floors). The combinations' factors are an example only: use your own.".into();
            let sec = |d: &mut Doc, name: &str, shape: crate::model::SectionShape| -> Result<u32, String> { Ok(d.apply(Op::Add { item: Item::Section(crate::model::Section { id: 0, name: name.into(), shape }) })?[0]) };
            let col = sec(d, "HEB 200", crate::steel::find("HEB 200").ok_or("table")?.shape)?;
            let beam = sec(d, "IPE 300", crate::steel::find("IPE 300").ok_or("table")?.shape)?;
            let rod = sec(d, "Round bar 30", crate::model::SectionShape::Circle { d: 0.03 })?;
            let (xs, ys) = ([0.0, 6.0, 12.0], [0.0, 3.5, 7.0]);
            let add = |d: &mut Doc, a: [f64; 2], b: [f64; 2], kind: MemberKind, section: u32| d.apply(Op::AddMember { from: a, to: b, kind, section: Some(section), material: None, z: [0.0; 2] }).map(|_| ());
            for x in xs {
                add(d, [x, 0.0], [x, 3.5], MemberKind::Beam, col)?;
                add(d, [x, 3.5], [x, 7.0], MemberKind::Beam, col)?;
            }
            for y in [3.5, 7.0] {
                add(d, [0.0, y], [6.0, y], MemberKind::Beam, beam)?;
                add(d, [6.0, y], [12.0, y], MemberKind::Beam, beam)?;
            }
            add(d, [0.0, 0.0], [6.0, 3.5], MemberKind::Truss, rod)?;
            add(d, [0.0, 3.5], [6.0, 7.0], MemberKind::Truss, rod)?;
            d.apply(Op::Delete { ids: vec![2] })?;
            // The beams are pinned to the columns.
            let beams: Vec<crate::model::Member> = d.m.members.iter().filter(|b| b.section == beam).cloned().collect();
            d.apply(Op::Batch(beams.into_iter().map(|b| Op::Set { item: Item::Member(crate::model::Member { hinge: [true, true], ..b }) }).collect()))?;
            let mut ops: Vec<Op> = xs.iter().map(|x| sup(node(d, *x, ys[0]), SupportKind::Pinned)).collect();
            d.apply(Op::Batch(std::mem::take(&mut ops)))?;
            let case = |d: &mut Doc, name: &str| -> Result<u32, String> { Ok(d.apply(Op::Add { item: Item::Case(crate::model::Case { id: 0, name: name.into(), ..Default::default() }) })?[0]) };
            let (g, q, w) = (case(d, "Dead")?, case(d, "Imposed")?, case(d, "Wind")?);
            let mut on = |c: u32, at: Target, kind: LoadKind| ops.push(Op::Add { item: Item::Load(Load { case: c, id: 0, at, kind }) });
            for (y, dead, imposed) in [(3.5, 8e3, 10e3), (7.0, 5e3, 3e3)] {
                for (a, b) in [([0.0, y], [6.0, y]), ([6.0, y], [12.0, y])] {
                    let t = member(d, a, b);
                    on(g, t.clone(), LoadKind::Dist { w1: -dead, w2: -dead, dir: Dir::Y });
                    on(q, t, LoadKind::Dist { w1: -imposed, w2: -imposed, dir: Dir::Y });
                }
            }
            on(w, node(d, 0.0, 3.5), LoadKind::Force { fx: 12e3, fy: 0.0, fz: 0.0 });
            on(w, node(d, 0.0, 7.0), LoadKind::Force { fx: 6e3, fy: 0.0, fz: 0.0 });
            d.apply(Op::Batch(ops))?;
            let combo = |name: &str, parts: &[(u32, f64)]| Op::Add { item: Item::Combo(crate::model::Combo { id: 0, name: name.into(), parts: parts.iter().map(|&(case, f)| crate::model::Factor { case, f }).collect(), auto: false }) };
            d.apply(Op::Batch(vec![combo("Combination 1", &[(g, 1.35), (q, 1.5)]), combo("Combination 2", &[(g, 1.0), (w, 1.5)]), combo("Combination 3", &[(g, 1.35), (q, 1.5), (w, 0.9)])]))?;
        }
        "truss" => {
            d.m.notes = "A 12 m Pratt truss, 2 m deep, six 2 m panels; pinned at the left, on a roller at the right; 10 kN at each top-chord joint.".into();
            let (span, h, n) = (12.0, 2.0, 6);
            let dx = span / n as f64;
            let mut ops = vec![];
            for i in 0..n {
                let (x0, x1) = (i as f64 * dx, (i + 1) as f64 * dx);
                ops.push([[x0, 0.0], [x1, 0.0]]);
                if i > 0 && i < n - 1 {
                    ops.push([[x0, h], [x1, h]]);
                }
            }
            for i in 1..n {
                let x = i as f64 * dx;
                ops.push([[x, 0.0], [x, h]]);
            }
            ops.push([[0.0, 0.0], [dx, h]]);
            ops.push([[span, 0.0], [span - dx, h]]);
            for i in 1..n / 2 {
                let x = i as f64 * dx;
                ops.push([[x, h], [x + dx, 0.0]]);
                ops.push([[span - x, h], [span - x - dx, 0.0]]);
            }
            for [a, b] in ops {
                d.apply(Op::AddMember { from: a, to: b, kind: MemberKind::Truss, section: None, material: None, z: [0.0; 2] })?;
            }
            // Truss bars: a 100 × 100 × 10 angle.
            let s = d.m.sections[0].id;
            let mut sec = d.m.sections[0].clone();
            sec.name = "Angle 100 × 100 × 10".into();
            sec.shape = crate::model::SectionShape::Angle { h: 0.1, b: 0.1, t: 0.01 };
            let mut ops = vec![Op::Set { item: Item::Section(sec) }, sup(node(d, 0.0, 0.0), SupportKind::Pinned), sup(node(d, span, 0.0), SupportKind::RollerX)];
            for i in 1..n {
                ops.push(load(node(d, i as f64 * dx, h), LoadKind::Force { fx: 0.0, fy: -10e3, fz: 0.0 }));
            }
            d.apply(Op::Batch(ops))?;
            debug_assert!(d.m.members.iter().all(|m| m.section == s));
        }
        "lug" => {
            d.m.notes = "A 20 mm steel plate, 120 mm wide with a rounded top and a 40 mm pin hole; the base is welded on and a pin bears on the top of the hole, pulling 60 kN upwards.".into();
            d.m.thickness = 20.0 * mm;
            d.m.grid = 5.0 * mm;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [120.0, 0.0], [120.0, 120.0], [0.0, 120.0]], &[(2, 1.0)]), false))?[0];
            let h = d.apply(shape(circle(60.0, 120.0, 20.0), true))?[0];
            d.apply(Op::Batch(vec![sup(edge(s, 0), SupportKind::Fixed), load(edge(h, 0), LoadKind::Bearing { fx: 0.0, fy: 60e3 })]))?;
        }
        "elbowheat" => {
            d.m.notes = "The steel pipe elbow of the stress example (bend radius 300 mm, outside radius 60 mm, wall 10 mm, the half above the bend's plane, 10-node tetrahedra), now carrying oil at 120 °C: convection inside (h = 200 W/m²K) and to still air at 20 °C outside (h = 10 W/m²K); the cut faces and the pipe's ends are insulated by symmetry. The wall is thin and steel conducts well, so nearly all the temperature drop is in the air outside: the wall sits at about 114 °C, and 84 W flows out of this half (a hand check with the two film resistances gives 83.8 W and 114.3 °C).".into();
            let ms = elbow_mesh()?;
            let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
            let radius = |p: [f64; 3]| { let rr = (p[0] * p[0] + p[1] * p[1]).sqrt(); ((rr - 0.3).powi(2) + p[2] * p[2]).sqrt() };
            let inner = ms.face_where(|p| near(radius(p), 0.05)).ok_or("elbow face")?;
            let outer = ms.face_where(|p| near(radius(p), 0.06)).ok_or("elbow face")?;
            d.m.volume = Some(Box::new(ms));
            d.m.grid = 10.0 * mm;
            d.apply(Op::Batch(vec![load(Target::Face { face: inner }, LoadKind::Convection { h: 200.0, t_inf: 393.15 }), load(Target::Face { face: outer }, LoadKind::Convection { h: 10.0, t_inf: 293.15 })]))?;
        }
        "elbow" | "elbowhex" => {
            d.m.notes = if id == "elbow" {
                "A 90° elbow of steel pipe: bend radius 300 mm, outside radius 60 mm, wall 10 mm. The half above the bend's plane is meshed in 10-node tetrahedra (this is how an imported mesh is solved; File › Import Mesh reads Gmsh .msh and CalculiX-format .inp files). Fixed at its lower end; 2 kN (4 kN on the whole elbow) pulls its other end along y, opening the bend; symmetry on the cut faces. The stress gathers on the bend's flanks, where the pipe's section ovalises."
            } else {
                "The pipe elbow of the tetrahedra example (bend radius 300 mm, outside radius 60 mm, wall 10 mm, the half above the bend's plane) meshed in 384 20-node bricks, two through the wall, their mid-edge nodes on the pipe's arcs. Bricks need a solid that maps onto blocks, as this swept ring does; meshed solids of any shape use tetrahedra (Mesh › Element Type). Fixed at its lower end, 2 kN pulls its other end along y; symmetry on the cut faces. The movement agrees with the tetrahedra's within 1 %. On the inside of the bend's flank half way round, the bricks give 13.6 MPa, as finer meshes of either kind do (13.4 to 13.6 MPa); the tetrahedra on the same grid give 12.8. The highest stress is at the corners of the fixed end, where it grows as the mesh is made finer."
            }
            .into();
            let ms = elbow_of(id == "elbowhex")?;
            let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
            let fixed = ms.face_where(|p| near(p[1], 0.0)).ok_or("elbow face")?;
            let free = ms.face_where(|p| near(p[0], 0.0)).ok_or("elbow face")?;
            let cut: Vec<u32> = (0..ms.faces.len() as u32).filter(|&f| ms.faces[f as usize].facets.iter().all(|&(e, k)| ms.facet(e as usize, k as usize)[..ms.facet_corners()].iter().all(|&i| near(ms.nodes[i as usize][2], 0.0)))).collect();
            d.m.volume = Some(Box::new(ms));
            d.m.grid = 10.0 * mm;
            let mut ops = vec![sup(Target::Face { face: fixed }, SupportKind::Fixed), load(Target::Face { face: free }, LoadKind::Traction { fx: 0.0, fy: 2e3, fz: 0.0, total: true })];
            ops.extend(cut.into_iter().map(|f| sup(Target::Face { face: f }, SupportKind::Symmetry)));
            d.apply(Op::Batch(ops))?;
        }
        "yield3d" => {
            d.m.notes = "A quarter of a plate 200 × 100 mm and 10 mm thick with a 20 mm hole in its middle, of S355 steel, perfectly plastic: symmetry on the two cut edges and on the mid-plane (so 5 mm of the thickness is drawn). 250 MPa pulls on the end, in an elastic-plastic step of 8 increments. The hole gathers the stress at its edges, which yield first, about halfway to the full load; the plastic zones then spread across the net section. It collapses when the whole net section is at yield, near 355 × 80/100 = 284 MPa: try 300 MPa.".into();
            d.m.grid = 5.0 * mm;
            d.m.thickness = 5.0 * mm;
            let s = d.apply(shape(poly(&[[10.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0], [0.0, 10.0]], &[(4, -QUARTER)]), false))?[0];
            d.apply(Op::Batch(vec![
                sup(edge(s, 0), SupportKind::Symmetry),
                sup(edge(s, 3), SupportKind::Symmetry),
                sup(Target::End { front: false }, SupportKind::Symmetry),
                load(edge(s, 1), LoadKind::Traction { fx: 250e6, fy: 0.0, total: false, fz: 0.0 }),
                Op::Add { item: Item::Step(crate::model::Step { name: "Pull, elastic-plastic".into(), kind: crate::model::StepKind::Newton, increments: 8, ..Default::default() }) },
            ]))?;
            d.m.mesh.size = 8.0 * mm;
            d.m.mesh.layers = 1;
            d.m.mesh.refine.push(crate::model::Refine { at: edge(s, 4), size: 3.0 * mm });
        }
        "rubber" => {
            d.m.notes = "A finger of soft natural rubber (E = 3 MPa, ν = 0.49: neo-Hookean, μ = 1 MPa), 100 mm long and 10 × 10 mm, fixed at its root; 0.75 N pushes down at its tip (PL²/EI = 3), in a large-deformation step of 10 increments. Small-deflection theory would put the tip 300 mm down, three times the finger's length; followed through the large deformation it curls to about 62 mm down, and the force, held vertical, bends it less and less as it turns.".into();
            d.m.grid = 5.0 * mm;
            d.m.thickness = 10.0 * mm;
            let mut mt = d.m.materials[0].clone();
            mt.name = "Natural rubber, soft".into();
            mt.e = 3e6;
            mt.nu = 0.49;
            mt.rho = 1100.0;
            mt.fy = 0.0;
            mt.k = 0.15;
            mt.alpha = 200e-6;
            mt.source = "Typical values for a soft vulcanised natural rubber (Gent, Engineering with Rubber, ch. 1)".into();
            d.m.materials[0] = mt;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 10.0], [0.0, 10.0]], &[]), false))?[0];
            d.apply(Op::Batch(vec![
                sup(edge(s, 3), SupportKind::Fixed),
                load(edge(s, 1), LoadKind::Traction { fx: 0.0, fy: -0.75, total: true, fz: 0.0 }),
                Op::Add { item: Item::Step(crate::model::Step { name: "Push, large deformation".into(), kind: crate::model::StepKind::Large, increments: 10, ..Default::default() }) },
            ]))?;
            // Two quadratic elements through the depth: within 0.1 % of the elastica (benchmark 27).
            d.m.mesh.size = 5.0 * mm;
            d.m.mesh.layers = 1;
        }
        "bracket3d" => {
            d.m.notes = "The L-bracket as a 3D solid: legs 100 mm long and 20 mm thick, 10 mm deep (the extrusion), a 10 mm fillet inside the corner. The top end is bolted to a wall (fixed face); 1.5 kN pulls down on the free end's face.".into();
            d.m.grid = 5.0 * mm;
            d.m.thickness = 10.0 * mm;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [30.0, 20.0], [20.0, 30.0], [20.0, 100.0], [0.0, 100.0]], &[(3, -QUARTER)]), false))?[0];
            d.apply(Op::Batch(vec![sup(edge(s, 5), SupportKind::Fixed), load(edge(s, 1), LoadKind::Traction { fx: 0.0, fy: -1.5e3, total: true, fz: 0.0 })]))?;
            // Elements of 5 mm, 2.5 mm round the fillet, two quadratic layers: under a second.
            d.m.mesh.size = 5.0 * mm;
            d.m.mesh.layers = 2;
            d.m.mesh.refine.push(crate::model::Refine { at: edge(s, 3), size: 2.5 * mm });
        }
        "bracket" => {
            d.m.notes = "A 10 mm steel L-bracket, legs 100 mm long and 20 mm thick, with a 10 mm fillet in the inside corner. The top is bolted to a wall; 1.5 kN pulls down on the free end.".into();
            d.m.grid = 5.0 * mm;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [30.0, 20.0], [20.0, 30.0], [20.0, 100.0], [0.0, 100.0]], &[(3, -QUARTER)]), false))?[0];
            d.apply(Op::Batch(vec![sup(edge(s, 5), SupportKind::Fixed), load(edge(s, 1), LoadKind::Traction { fx: 0.0, fy: -1.5e3, total: true, fz: 0.0 })]))?;
            // Finer elements round the fillet, where the stress peaks.
            d.m.mesh.refine.push(crate::model::Refine { at: edge(s, 3), size: 1.0 * mm });
        }
        "flange" => {
            d.m.notes = "A 200 mm round steel plate, 15 mm thick, with an 80 mm bore under 20 MPa and six 16 mm bolt holes on a 140 mm circle.".into();
            d.m.thickness = 15.0 * mm;
            d.m.grid = 5.0 * mm;
            d.apply(shape(circle(0.0, 0.0, 100.0), false))?;
            let bore = d.apply(shape(circle(0.0, 0.0, 40.0), true))?[0];
            let mut ops = vec![load(edge(bore, 0), LoadKind::Pressure { p: 20e6 })];
            for i in 0..6 {
                let t = i as f64 * std::f64::consts::PI / 3.0;
                let b = d.apply(shape(circle(70.0 * t.cos(), 70.0 * t.sin(), 8.0), true))?[0];
                ops.push(sup(edge(b, 0), SupportKind::Fixed));
            }
            d.apply(Op::Batch(ops))?;
        }
        "vessel" => {
            d.m.notes = "A steel vessel: inside radius 100 mm, wall 10 mm, a 200 mm cylinder closed by a hemispherical head, 2 MPa inside. Drawn as the half-section right of the axis (x is the radius) and cut in half at y = 0 by symmetry. The membrane hoop stress in the cylinder is pr/t ≈ 21 MPa; in the head about half that.".into();
            d.m.grid = 5.0 * mm;
            let q = (std::f64::consts::FRAC_PI_8).tan();
            let s = d.apply(shape(poly(&[[100.0, 0.0], [110.0, 0.0], [110.0, 200.0], [0.0, 310.0], [0.0, 300.0], [100.0, 200.0]], &[(2, q), (4, -q)]), false))?[0];
            d.apply(Op::Batch(vec![sup(edge(s, 0), SupportKind::Symmetry), load(edge(s, 4), LoadKind::Pressure { p: 2e6 }), load(edge(s, 5), LoadKind::Pressure { p: 2e6 })]))?;
        }
        "vessel3d" => {
            d.m.notes = "The steel pressure vessel as a 3D solid: the half-section (inside radius 100 mm, wall 10 mm, a hemispherical head) revolved a quarter turn about the y axis, with symmetry on the two cut faces and the cut at y = 0; 2 MPa inside. The hoop stress in the cylinder is about pr/t ≈ 21 MPa, in the head about half, as in the axisymmetric example.".into();
            d.m.grid = 5.0 * mm;
            d.m.revolve = std::f64::consts::FRAC_PI_2;
            let q = (std::f64::consts::FRAC_PI_8).tan();
            let s = d.apply(shape(poly(&[[100.0, 0.0], [110.0, 0.0], [110.0, 200.0], [0.0, 310.0], [0.0, 300.0], [100.0, 200.0]], &[(2, q), (4, -q)]), false))?[0];
            d.apply(Op::Batch(vec![
                sup(edge(s, 0), SupportKind::Symmetry),
                sup(Target::End { front: false }, SupportKind::Symmetry),
                sup(Target::End { front: true }, SupportKind::Symmetry),
                load(edge(s, 4), LoadKind::Pressure { p: 2e6 }),
                load(edge(s, 5), LoadKind::Pressure { p: 2e6 }),
            ]))?;
            // 5 mm elements in the section, six quadratic layers (15° each) round the quarter turn.
            d.m.mesh.size = 5.0 * mm;
            d.m.mesh.layers = 6;
        }
        "hotplate" => {
            d.m.notes = "A 200 × 60 mm steel plate, 10 mm thick, with a 20 mm hole. The left edge is welded to a cool wall at 20 °C; the right edge is heated to 220 °C. Solve finds the temperatures first, then the stress from the plate's growth held back at the wall and bent round the hole.".into();
            d.m.grid = 5.0 * mm;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [200.0, 0.0], [200.0, 60.0], [0.0, 60.0]], &[]), false))?[0];
            d.apply(shape(circle(100.0, 30.0, 10.0), true))?;
            d.apply(Op::Batch(vec![
                sup(edge(s, 3), SupportKind::Fixed),
                sup(edge(s, 3), SupportKind::Temperature { t: 293.15 }),
                sup(edge(s, 1), SupportKind::Temperature { t: 493.15 }),
            ]))?;
        }
        "busbar" => {
            d.m.notes = "A copper bus bar 300 × 40 mm, 10 mm thick, with a 13 mm bolt hole near each end, carrying 2000 A in at the left end and out at the right (0 V). Both ends are bolted to terminals held at 40 °C; its edges lose heat to air at 25 °C (h = 10 W/m²·K). A Joule Heating step solves the current first, then the heat it makes, σ|E|², in steady heat conduction. Its resistance is about L/σA = 13 µΩ, so it makes about I²R = 52 W.".into();
            d.m.thickness = 10.0 * mm;
            d.m.grid = 5.0 * mm;
            d.m.mesh.size = 4.0 * mm;
            d.m.mesh.order = 2;
            let s = d.apply(shape(poly(&[[0.0, 0.0], [300.0, 0.0], [300.0, 40.0], [0.0, 40.0]], &[]), false))?[0];
            d.apply(shape(circle(20.0, 20.0, 6.5), true))?;
            d.apply(shape(circle(280.0, 20.0, 6.5), true))?;
            let cu = crate::materials::get("cu-c11000").expect("library").to_material(d.m.materials[0].id);
            let mut ops = vec![Op::Set { item: Item::Material(cu) }, load(edge(s, 3), LoadKind::Current { i: 2000.0 }), sup(edge(s, 1), SupportKind::Voltage { v: 0.0 })];
            for e in [1, 3] {
                ops.push(sup(edge(s, e), SupportKind::Temperature { t: 313.15 }));
            }
            for e in [0, 2] {
                ops.push(load(edge(s, e), LoadKind::Convection { h: 10.0, t_inf: 298.15 }));
            }
            ops.push(Op::Add { item: Item::Step(crate::model::Step { name: "Joule heating".into(), kind: crate::model::StepKind::Joule, ..Default::default() }) });
            d.apply(Op::Batch(ops))?;
        }
        "fin" | "fin3d" => {
            d.m.notes = if id == "fin3d" { "The aluminium heat sink as a 3D solid 30 mm deep: a 60 × 6 mm base held at 80 °C on its underside, four 3 mm fins 40 mm tall, cooled by air at 25 °C (h = 25 W/m²·K) on every other face, the ends of the fins and base too." } else { "An aluminium heat sink: a 60 × 6 mm base held at 80 °C, four 3 mm fins 40 mm tall, cooled by air at 25 °C (h = 25 W/m²·K)." }.into();
            if id == "fin3d" {
                d.m.thickness = 30.0 * mm;
                d.m.mesh.size = 3.0 * mm;
                d.m.mesh.layers = 3;
            }
            d.m.grid = 1.0 * mm;
            let mut pts = vec![[0.0, 0.0], [60.0, 0.0]];
            for i in (0..4).rev() {
                let x = 4.5 + i as f64 * 17.0;
                pts.extend([[x + 3.0, 6.0], [x + 3.0, 46.0], [x, 46.0], [x, 6.0]]);
            }
            pts.insert(2, [60.0, 6.0]);
            pts.push([0.0, 6.0]);
            let s = d.apply(shape(poly(&pts, &[]), false))?[0];
            // Aluminium 6061-T6 from the materials library.
            let al = crate::materials::get("al-6061-t6").expect("library").to_material(d.m.materials[0].id);
            let mut ops = vec![Op::Set { item: Item::Material(al) }, sup(edge(s, 0), SupportKind::Temperature { t: 353.15 })];
            for e in 1..pts.len() as u32 {
                ops.push(load(edge(s, e), LoadKind::Convection { h: 25.0, t_inf: 298.15 }));
            }
            if id == "fin3d" {
                for front in [false, true] {
                    ops.push(load(Target::End { front }, LoadKind::Convection { h: 25.0, t_inf: 298.15 }));
                }
            }
            d.apply(Op::Batch(ops))?;
        }
        _ => {}
    }
    d.m.check()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.7.4 (the user: "animations do not work in some examples"): every worked example solves,
    /// and where its result plays through frames (a nonlinear step, a time history) each frame
    /// moves exactly the points the window draws; a nonlinear one always has frames.
    #[test]
    fn every_example_plays() {
        use crate::Results;
        let mut bad = vec![];
        for e in list().into_iter().filter(|e| e.group != "Blank") {
            let m = get(e.id).expect("example");
            // A response spectrum gives peak values combined from the modes, not a motion: it is
            // not played (its modes are, in Results › Modes).
            if m.steps.iter().any(|s| s.kind == crate::model::StepKind::Spectrum) {
                continue;
            }
            let nonlinear = m.steps.iter().any(|s| s.kind != crate::model::StepKind::Linear);
            let r = match crate::solve_for(&m, None) {
                Ok(r) => r,
                Err(x) => {
                    bad.push(format!("{}: does not solve: {x}", e.id));
                    continue;
                }
            };
            let (frames, drawn) = match &r {
                Results::Frame(r) => (r.frames.as_ref(), r.members.iter().map(|m| m.d.len()).sum()),
                Results::Space(r) => (r.frames.as_ref(), r.members.iter().map(|m| m.d.len()).sum()),
                Results::Plane(r) => (r.frames.as_ref(), r.disp.len()),
                Results::Solid(r) => (r.frames.as_ref(), r.disp.len()),
                Results::Heat(_) | Results::SolidHeat(_) => continue,
            };
            match frames {
                None if nonlinear => bad.push(format!("{}: a nonlinear result with no frames to play", e.id)),
                None => {}
                Some(f) => {
                    if f.at.len() < 2 {
                        bad.push(format!("{}: {} frame(s)", e.id, f.at.len()));
                    }
                    if let Some(k) = f.disp.iter().position(|d| d.len() != drawn) {
                        bad.push(format!("{}: frame {k} moves {} points, the window draws {drawn}", e.id, f.disp[k].len()));
                    }
                    if !f.v.is_empty() && f.v.iter().any(|v| v.len() != drawn) {
                        bad.push(format!("{}: a frame's colours do not match the points drawn", e.id));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn the_elbow_in_bricks_agrees_with_the_elbow_in_tetrahedra() {
        // 0.11.2: the same pipe elbow on the same grid, 10-node tetrahedra and 20-node bricks: the
        // largest movement within 1 %, and the stress inside the flank half way round (0.3 cos 45°,
        // 0.3 sin 45°, 0.05) as the example says: 13.6 MPa in bricks, 12.8 in tetrahedra (finer
        // meshes of either give 13.4 to 13.6, measured with 2304 bricks and 13 824 tetrahedra).
        let solve = |id: &str| match crate::solve_for(&super::get(id).unwrap(), None).unwrap() {
            crate::Results::Solid(r) => r,
            _ => panic!("{id}"),
        };
        let (t, h) = (solve("elbow"), solve("elbowhex"));
        assert!(h.imbalance < 1e-8 && h.warnings.is_empty(), "{:e} {:?}", h.imbalance, h.warnings);
        let (a, b) = (t.field("umag").max, h.field("umag").max);
        assert!((a - b).abs() < 0.01 * a, "movement: tetrahedra {a:e}, bricks {b:e}");
        let flank = |r: &crate::solid::SolidResults| {
            let p = [0.3 * std::f64::consts::FRAC_1_SQRT_2, 0.3 * std::f64::consts::FRAC_1_SQRT_2, 0.05];
            let i = r.volume.nodes.iter().enumerate().min_by(|x, y| crate::model::dist3(*x.1, p).total_cmp(&crate::model::dist3(*y.1, p))).unwrap().0;
            r.volume.v[r.fields.iter().position(|f| f.key == "vm").unwrap()][i]
        };
        assert!((flank(&h) - 13.6e6).abs() < 0.05e6 && (flank(&t) - 12.8e6).abs() < 0.05e6, "flank: tetrahedra {:e}, bricks {:e}", flank(&t), flank(&h));
    }

    #[test]
    fn every_worked_example_has_a_heading_and_the_blanks_come_first() {
        let l = list();
        assert!(l.iter().all(|e| (e.group == "Blank") == e.id.starts_with("blank")), "{:?}", l.iter().map(|e| (e.id, e.group)).collect::<Vec<_>>());
        let first_worked = l.iter().position(|e| e.group != "Blank").unwrap();
        assert!(l[..first_worked].iter().all(|e| e.group == "Blank") && l[first_worked..].iter().all(|e| e.group != "Blank"));
    }

    #[test]
    fn every_example_builds_and_is_valid() {
        for e in list() {
            let m = get(e.id).unwrap_or_else(|| panic!("{}", e.id));
            m.check().unwrap();
            assert_eq!(m.analysis, e.analysis);
            if !e.id.starts_with("blank") {
                // Something to hold it and something to load it (temperatures load the heated plate).
                let warmed = m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. }));
                // A heat model may be held by convection to a fluid alone (0.5.6: the hot elbow).
                let cooled = m.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { .. }));
                assert!((!m.supports.is_empty() || cooled) && (!m.loads.is_empty() || warmed), "{} has supports and loads", e.id);
            }
        }
        assert!(get("nope").is_none());
        // The heated plate keeps both its fixed support and the wall's temperature on one edge.
        assert_eq!(get("hotplate").unwrap().supports.len(), 3);
        let t = get("truss").unwrap();
        assert_eq!(t.members.len(), 6 + 4 + 5 + 2 + 4);
        assert!(t.members.iter().all(|m| m.kind == MemberKind::Truss));
        // The bracket's polygon runs counter-clockwise and its fillet takes a little area away.
        let b = get("bracket").unwrap();
        let a = b.shapes[0].geom.area();
        let square = 100.0 * 20.0 + 80.0 * 20.0 + 10.0 * 10.0;
        let fillet = 10.0 * 10.0 - std::f64::consts::PI * 100.0 / 4.0;
        assert!((a * 1e6 - (square - 100.0 + fillet)).abs() < 1e-6, "{}", a * 1e6);
    }
}
