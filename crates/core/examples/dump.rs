#![recursion_limit = "512"]
//! Writes the engine's real output for the UI tests (tests_ui/fixture.json):
//! cargo run -q -p datum-core --example dump > tests_ui/fixture.json
use datum_core::{bench, examples, materials, mesh, wire};
use serde_json::json;

/// What the shell sends: results with their long arrays packed (`wire`).
fn sent<T: serde::Serialize>(r: &T) -> serde_json::Value {
    wire::encode(serde_json::to_value(r).unwrap())
}

fn main() {
    let out = |id: &str| {
        let m = examples::get(id).expect("example");
        json!({ "m": datum_core::solids::tet::for_window(&m), "path": null, "dirty": false, "undo": false, "redo": false, "created": [], "warnings": [] })
    };
    // 0.11.10: heat in time (the heat sink, 2D; the pipe elbow's heat, 3D) and heat and stress
    // together (the heated plate), each with its step.
    let timed = |id: &str, kind: datum_core::model::StepKind, duration: f64, dt: f64| {
        let mut m = examples::get(id).expect("example");
        let sid = m.next;
        m.next += 1;
        m.steps.push(datum_core::model::Step { id: sid, name: "In time".into(), kind, duration, dt, increments: 6, start: Some(298.15), time: vec![], ..Default::default() });
        m
    };
    let fintime = timed("fin", datum_core::model::StepKind::HeatTime, 600.0, 10.0);
    let hotcoupled = timed("hotplate", datum_core::model::StepKind::Coupled, 300.0, 10.0);
    let elbowtime = timed("elbowheat", datum_core::model::StepKind::HeatTime, 120.0, 10.0);
    // 0.11.13: the bus bar (Joule heating), its current flow alone, and current through the
    // elbow's wall from end to end (3D, 10-node tetrahedra).
    let electric = |m: &datum_core::model::Model, kind| {
        let mut m = m.clone();
        m.steps.clear();
        m.next += 1;
        m.steps.push(datum_core::model::Step { id: m.next - 1, name: "Electric".into(), kind, ..Default::default() });
        m
    };
    let busbar = examples::get("busbar").expect("example");
    let buscurrent = electric(&busbar, datum_core::model::StepKind::Current);
    let elbowvolt = {
        let mut m = electric(&examples::get("elbowheat").expect("example"), datum_core::model::StepKind::Current);
        let v = m.volume.as_ref().unwrap();
        let ends = [v.face_where(|p| p[1].abs() < 1e-9).unwrap(), v.face_where(|p| p[0].abs() < 1e-9).unwrap()];
        m.materials[0].sigma = 5.8e7;
        m.supports.clear();
        m.loads.clear();
        for (k, face) in ends.into_iter().enumerate() {
            m.supports.push(datum_core::model::Support { id: m.next, at: datum_core::model::Target::Face { face }, kind: datum_core::model::SupportKind::Voltage { v: if k == 0 { 0.001 } else { 0.0 } } });
            m.next += 1;
        }
        m
    };
    let outm = |m: &datum_core::model::Model| json!({ "m": datum_core::solids::tet::for_window(m), "path": null, "dirty": false, "undo": false, "redo": false, "created": [], "warnings": [] });
    // A fixed beam with no loads (0.1.1 drew a garbage deflected shape × 2e+299).
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    d.apply(datum_core::doc::Op::AddMember { from: [0.0, 0.0], to: [6.0, 0.0], kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    let id = d.m.nodes[0].id;
    d.apply(datum_core::doc::Op::Add { item: datum_core::doc::Item::Support(datum_core::model::Support { id: 0, at: datum_core::model::Target::Node { id }, kind: datum_core::model::SupportKind::Fixed }) }).unwrap();
    let noload = d.m;
    // A member whose start is off the grid (0.3 m on a 0.5 m grid): a drag must land it on the grid.
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    d.apply(datum_core::doc::Op::AddMember { from: [0.3, 0.0], to: [4.0, 0.0], kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    let id = d.m.nodes[1].id;
    d.apply(datum_core::doc::Op::Add { item: datum_core::doc::Item::Load(datum_core::model::Load { case: 0, id: 0, at: datum_core::model::Target::Node { id }, kind: datum_core::model::LoadKind::Force { fx: 0.0, fy: -1e4, fz: 0.0 } }) }).unwrap();
    let offgrid = d.m;
    // A beam with a point load and a tapering load over part of it (0.10.3).
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    d.apply(datum_core::doc::Op::AddMember { from: [0.0, 0.0], to: [8.0, 0.0], kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    let (n0, n1, mb) = (d.m.nodes[0].id, d.m.nodes[1].id, d.m.members[0].id);
    use datum_core::model::{Dir, Load, LoadKind, Support, SupportKind, Target};
    use datum_core::doc::{Item, Op};
    for (n, kind) in [(n0, SupportKind::Pinned), (n1, SupportKind::RollerX)] {
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind }) }).unwrap();
    }
    for kind in [LoadKind::Concentrated { f: -20e3, dir: Dir::Y, at: 2.5 }, LoadKind::Patch { w1: -8e3, w2: -12e3, dir: Dir::Y, from: 4.5, to: 7.5, projected: false }] {
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Member { id: mb }, kind }) }).unwrap();
    }
    let beamloads = d.m;
    // 0.11.11: a beam joined to a nearly incompressible bar of 20-node bricks (mixed u–p), 1 kN at its free end.
    let beamjoint = {
        use datum_core::model::{Beam, Coupling, RefPoint, Section, SectionShape};
        let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Solid));
        d.m.materials[0].nu = 0.4999;
        d.m.volume = Some(Box::new(datum_core::solids::tet::hex_grid([10, 2, 2], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap()));
        let face = |d: &datum_core::doc::Doc, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).unwrap() };
        let add = |d: &mut datum_core::doc::Doc, item: Item| d.apply(Op::Add { item }).unwrap()[0];
        let root = face(&d, &|q| q[0].abs() < 1e-9);
        add(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let tip = face(&d, &|q| (q[0] - 1.0).abs() < 1e-9);
        let a = add(&mut d, Item::Ref(RefPoint { id: 0, name: String::new(), at: [1.0, 0.05, 0.05], on: tip, coupling: Coupling::Rigid }));
        let b = add(&mut d, Item::Ref(RefPoint { id: 0, name: String::new(), at: [2.0, 0.05, 0.05], on: Target::Body, coupling: Coupling::Rigid }));
        let sec = add(&mut d, Item::Section(Section { id: 0, name: "Bar 100 × 100".into(), shape: SectionShape::Rect { b: 0.1, h: 0.1 } }));
        add(&mut d, Item::Beam(Beam { id: 0, name: String::new(), a, b, section: sec, material: 1, roll: 0.0 }));
        add(&mut d, Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: b }, kind: LoadKind::Force { fx: 0.0, fy: -1e3, fz: 0.0 } }));
        d.m
    };
    // A frame with faults for the model check (0.10.3): a loose node, two nodes 3 mm apart, a
    // piece on its own, two members on the same nodes.
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    for (a, b) in [([0.0, 0.0], [0.0, 4.0]), ([0.0, 4.0], [6.0, 4.0]), ([6.0, 4.0], [6.0, 0.0]), ([6.003, 4.0], [9.0, 4.0])] {
        d.apply(Op::AddMember { from: a, to: b, kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    }
    for p in [[0.0, 0.0], [6.0, 0.0]] {
        let n = d.m.nodes.iter().find(|n| n.x == p[0] && n.y == p[1]).unwrap().id;
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind: SupportKind::Fixed }) }).unwrap();
    }
    d.apply(Op::Add { item: Item::Node(datum_core::model::Node { id: 0, x: 3.0, y: 6.5, z: 0.0 }) }).unwrap();
    let mut dup = d.m.members[1].clone();
    dup.id = 900;
    d.m.members.push(dup);
    let checkdemo = d.m;
    // A design member (0.10.4): a beam of four members, 8 m on two supports, restrained at 4 m.
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    for k in 0..4 {
        d.apply(Op::AddMember { from: [2.0 * k as f64, 0.0], to: [2.0 * (k + 1) as f64, 0.0], kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    }
    for x in [0.0, 8.0] {
        let n = d.m.nodes.iter().find(|n| n.x == x).unwrap().id;
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind: if x == 0.0 { SupportKind::Pinned } else { SupportKind::RollerX } }) }).unwrap();
    }
    let ids: Vec<u32> = d.m.members.iter().map(|b| b.id).collect();
    let dmid = d.apply(Op::FormDesignMember { ids, name: "Beam B1".into() }).unwrap()[0];
    let mut dm = d.m.design_members[0].clone();
    dm.restraints = vec![datum_core::model::Restraint { at: 4.0, holds: datum_core::model::Holds::Both }];
    d.apply(Op::Set { item: Item::DesignMember(dm) }).unwrap();
    for b in d.m.members.iter().map(|b| b.id).collect::<Vec<_>>() {
        d.apply(Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Member { id: b }, kind: LoadKind::Dist { w1: -10e3, w2: -10e3, dir: Dir::Y } }) }).unwrap();
    }
    let n4 = d.m.nodes.iter().find(|n| n.x == 4.0).unwrap().id;
    d.apply(Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Node { id: n4 }, kind: LoadKind::Force { fx: 0.0, fy: -20e3, fz: 0.0 } }) }).unwrap();
    let dmdemo_checks = datum_core::frames::mech::run(&d.m).unwrap();
    let dmdemo_values = datum_core::frames::mech::along(&d.m, None, dmid, 4.0).unwrap();
    let dmdemo_info = datum_core::frames::design::info(&d.m, dmid).unwrap();
    let dmdemo = d.m;
    // Storey drift (0.10.4): a two-storey portal, 6 m wide, storeys of 3.5 m, pushed sideways.
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
    for (f, t) in [([0.0, 0.0], [0.0, 3.5]), ([0.0, 3.5], [0.0, 7.0]), ([6.0, 0.0], [6.0, 3.5]), ([6.0, 3.5], [6.0, 7.0]), ([0.0, 3.5], [6.0, 3.5]), ([0.0, 7.0], [6.0, 7.0])] {
        d.apply(Op::AddMember { from: f, to: t, kind: datum_core::model::MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
    }
    for x in [0.0, 6.0] {
        let n = d.m.nodes.iter().find(|n| n.x == x && n.y == 0.0).unwrap().id;
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind: SupportKind::Fixed }) }).unwrap();
    }
    for y in [3.5, 7.0] {
        let n = d.m.nodes.iter().find(|n| n.x == 0.0 && n.y == y).unwrap().id;
        d.apply(Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Node { id: n }, kind: LoadKind::Force { fx: 30e3, fy: 0.0, fz: 0.0 } }) }).unwrap();
    }
    let left: Vec<u32> = d.m.members.iter().filter(|b| d.m.node(b.a).unwrap().x == 0.0 && d.m.node(b.b).unwrap().x == 0.0).map(|b| b.id).collect();
    d.apply(Op::FormDesignMember { ids: left, name: "Column C1".into() }).unwrap();
    let driftdemo_checks = datum_core::frames::mech::run(&d.m).unwrap();
    let driftdemo = d.m;
    // The braced frame with its cases marked for combinations by rule (0.10.3): demonstration
    // factors typed as a user would, not any design code's.
    let mut braced_rule = examples::get("braced").unwrap();
    for c in braced_rule.cases.iter_mut() {
        match c.name.as_str() {
            "Imposed" => { c.kind = datum_core::model::CaseKind::Variable; c.psi0 = 0.7; c.psi2 = 0.3; }
            "Wind" => { c.kind = datum_core::model::CaseKind::Variable; c.psi0 = 0.6; c.psi2 = 0.0; }
            _ => {}
        }
    }
    let rule = datum_core::model::ComboRule { g_unfav: 1.35, g_fav: 1.0, q: 1.5, strength: true, strength_fav: true, service: true, long_term: true };
    let braced_rule_preview = datum_core::cases::by_rule(&braced_rule, &rule).unwrap();
    braced_rule.combo_rule = Some(rule);
    // A part with the sample DXF imported (0.3.5), as the shell sends it back.
    let imp = datum_core::dxf::read(datum_core::dxf::SAMPLE_PUB, None).unwrap();
    let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Stress));
    let created = d.apply(datum_core::doc::Op::Batch(imp.shapes.into_iter().map(|(geom, hole)| datum_core::doc::Op::Add { item: datum_core::doc::Item::Shape(datum_core::model::Shape { id: 0, name: String::new(), hole, material: 1, geom, plate: None, part: 0 }) }).collect())).unwrap();
    let dxf_out = json!({ "m": d.m, "path": null, "dirty": true, "undo": true, "redo": false, "created": created, "warnings": std::iter::once("Imported 1 shape and 2 holes from plate.dxf.".to_string()).chain(imp.warnings).collect::<Vec<_>>() });
    let out_m = |m: &datum_core::model::Model| json!({ "m": m, "path": null, "dirty": false, "undo": false, "redo": false, "created": [], "warnings": [] });
    let fix = json!({
        "examples_list": examples::list(),
        "frame": out("blank-frame"),
        "portal": out("portal"),
        "truss": out("truss"),
        "bracket": out("bracket"),
        "lug": out("lug"),
        "fin": out("fin"),
        "hotplate": out("hotplate"),
        "fintime": outm(&fintime),
        "fintime_results": sent(&datum_core::solve_for(&fintime, None).unwrap()),
        "hotcoupled": outm(&hotcoupled),
        "hotcoupled_results": sent(&datum_core::solve_for(&hotcoupled, None).unwrap()),
        "elbowtime_results": sent(&datum_core::solve_for(&elbowtime, None).unwrap()),
        "vessel": out("vessel"),
        "platform": out("platform"),
        "bracket3d": out("bracket3d"),
        "solid": out("blank-solid"),
        "bracket3d_results": sent(&datum_core::solve(&examples::get("bracket3d").unwrap()).unwrap()),
        "braced": out("braced"),
        "lee": out("lee"),
        "slab": out("slab"),
        "quake": out("quake"),
        "xbrace": out("xbrace"),
        "building": out("building"),
        "tube": out("tube"),
        "tube_results": sent(&datum_core::solve_for(&examples::get("tube").unwrap(), None).unwrap()),
        "crushtube": out_m(&examples::get("crushtube").unwrap()),
        "rubberpipe": out_m(&examples::get("rubberpipe").unwrap()),
        "rubberpipe_results": sent(&datum_core::solve_for(&examples::get("rubberpipe").unwrap(), None).unwrap()),
        "crushtube_results": sent(&datum_core::solve_for(&examples::get("crushtube").unwrap(), None).unwrap()),
        "yield3d": out("yield3d"),
        "rubber": out("rubber"),
        "elbow": out("elbow"),
        "tubeplates": out("tubeplates"),
        "tubeplates_results": sent(&datum_core::solve_for(&examples::get("tubeplates").unwrap(), None).unwrap()),
        "elbow_results": sent(&datum_core::solve_for(&examples::get("elbow").unwrap(), None).unwrap()),
        "elbowheat": out("elbowheat"),
        "busbar": out("busbar"),
        "busbar_results": sent(&datum_core::solve_for(&busbar, None).unwrap()),
        "buscurrent": outm(&buscurrent),
        "buscurrent_results": sent(&datum_core::solve_for(&buscurrent, None).unwrap()),
        "elbowvolt": outm(&elbowvolt),
        "elbowvolt_results": sent(&datum_core::solve_for(&elbowvolt, None).unwrap()),
        "elbowheat_results": sent(&datum_core::solve_for(&examples::get("elbowheat").unwrap(), None).unwrap()),
        "elbow_modes": sent(&datum_core::modes(&examples::get("elbow").unwrap(), 4).unwrap()),
        // 0.11.2: the elbow in 20-node bricks, and solved.
        "elbowhex": out("elbowhex"),
        "elbowhex_results": sent(&datum_core::solve_for(&examples::get("elbowhex").unwrap(), None).unwrap()),
        "rubber_results": sent(&datum_core::solve_for(&examples::get("rubber").unwrap(), None).unwrap()),
        "yield3d_results": sent(&datum_core::solve_for(&examples::get("yield3d").unwrap(), None).unwrap()),
        "building_results": sent(&datum_core::solve_for(&examples::get("building").unwrap(), None).unwrap()),
        "xbrace_results": sent(&datum_core::solve(&examples::get("xbrace").unwrap()).unwrap()),
        "quake_results": sent(&datum_core::solve_for(&examples::get("quake").unwrap(), None).unwrap()),
        "quake_history": sent(&datum_core::solve_for(&{
            let mut m = examples::get("quake").unwrap();
            let st = &mut m.steps[0];
            st.kind = datum_core::model::StepKind::History;
            st.ground = true;
            st.time = vec![[0.0, 0.0], [0.2, 3.0], [0.4, -3.0], [0.6, 2.0], [0.8, 0.0]];
            st.dt = 0.005;
            st.duration = 3.0;
            m
        }, None).unwrap()),
        "slab_results": sent(&datum_core::solve(&examples::get("slab").unwrap()).unwrap()),
        "slab_modes": sent(&datum_core::modes(&examples::get("slab").unwrap(), 4).unwrap()),
        "bend45": out("bend45"),
        "bend45_results": sent(&datum_core::solve_for(&examples::get("bend45").unwrap(), None).unwrap()),
        "lee_results": sent(&datum_core::solve_for(&examples::get("lee").unwrap(), None).unwrap()),
        "braced_results": sent(&datum_core::solve(&examples::get("braced").unwrap()).unwrap()),
        "braced_envelope": datum_core::cases::envelope(&examples::get("braced").unwrap()).unwrap(),
        "sections": datum_core::steel::library(),
        "dxf_import": dxf_out,
        "fin3d": out("fin3d"),
        "fin3d_results": sent(&datum_core::solve(&examples::get("fin3d").unwrap()).unwrap()),
        "bracket3d_modes": sent(&datum_core::modes(&examples::get("bracket3d").unwrap(), 6).unwrap()),
        "vessel3d": out("vessel3d"),
        "vessel3d_results": sent(&datum_core::solve(&examples::get("vessel3d").unwrap()).unwrap()),
        "space": out("blank-space"),
        "platform_results": sent(&datum_core::solve(&examples::get("platform").unwrap()).unwrap()),
        "vessel_results": sent(&datum_core::solve(&examples::get("vessel").unwrap()).unwrap()),
        "hotplate_results": sent(&datum_core::solve(&examples::get("hotplate").unwrap()).unwrap()),
        "portal_results": sent(&datum_core::solve(&examples::get("portal").unwrap()).unwrap()),
        "truss_results": sent(&datum_core::solve(&examples::get("truss").unwrap()).unwrap()),
        "bracket_results": sent(&datum_core::solve(&examples::get("bracket").unwrap()).unwrap()),
        // 0.11.9: the bracket refined by itself to a target error.
        "bracket_adapt_results": sent(&datum_core::solve(&{ let mut m = examples::get("bracket").unwrap(); m.mesh.adapt = Some(datum_core::model::Adapt { target: 0.004, passes: 4 }); m }).unwrap()),
        // 0.11.11: the bracket in plane strain, nearly incompressible: mixed u–p elements and their pressure.
        "bracket_mixed_results": sent(&datum_core::solve(&{ let mut m = examples::get("bracket").unwrap(); m.analysis = datum_core::model::Analysis::Strain; m.materials.iter_mut().for_each(|x| x.nu = 0.4999); m }).unwrap()),
        "beamjoint": outm(&beamjoint),
        "beamjoint_results": sent(&datum_core::solve(&beamjoint).unwrap()),
        "fin_results": sent(&datum_core::solve(&examples::get("fin").unwrap()).unwrap()),
        "bracket_mesh": sent(&mesh::mesh(&examples::get("bracket").unwrap()).unwrap()),
        "library": materials::library(),
        "portal_modes": sent(&datum_core::modes(&examples::get("portal").unwrap(), 6).unwrap()),
        "portal_buckle": sent(&datum_core::buckling(&examples::get("portal").unwrap(), 6).unwrap()),
        "truss_buckle": sent(&datum_core::buckling(&examples::get("truss").unwrap(), 6).unwrap()),
        "platform_modes": sent(&datum_core::modes(&examples::get("platform").unwrap(), 6).unwrap()),
        "platform_buckle": sent(&datum_core::buckling(&examples::get("platform").unwrap(), 6).unwrap()),
        "bracket_modes": sent(&datum_core::modes(&examples::get("bracket").unwrap(), 6).unwrap()),
        "verification": bench::run(),
        "not_verified": bench::not_verified(),
        "noload": out_m(&noload),
        "offgrid": out_m(&offgrid),
        "noload_results": sent(&datum_core::solve(&noload).unwrap()),
        "beamloads": out_m(&beamloads),
        "checkdemo": out_m(&checkdemo),
        "dmdemo": out_m(&dmdemo),
        "dmdemo_info": dmdemo_info,
        "dmdemo_checks": dmdemo_checks,
        "dmdemo_values": dmdemo_values,
        "driftdemo_checks": driftdemo_checks,
        "driftdemo": out_m(&driftdemo),
        "section_table_i": datum_core::sections::table(&datum_core::model::SectionShape::I { h: 0.3, b: 0.15, tw: 0.0071, tf: 0.0107, r: 0.0 }).unwrap(),
        "braced_rule": out_m(&braced_rule),
        "braced_rule_preview": braced_rule_preview,
        "checkdemo_findings": datum_core::frames::check::model_check(&checkdemo, 0.005),
        "beamloads_results": sent(&datum_core::solve(&beamloads).unwrap()),
    });
    println!("{}", serde_json::to_string(&fix).unwrap());
}
