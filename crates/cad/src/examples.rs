//! Worked examples modelled with the geometry engine (0.7.4): each a short recipe of modelling
//! commands (as the window sends them), then the analysis: the material, the steps, and supports
//! and loads put on the mesh's faces found by where they are, once Gmsh has meshed the solids.

use crate::engines::GeometryEngine;
use crate::Cad;
use datum_core::model::{Analysis, Load, LoadKind, Model, Step, StepKind, Support, SupportKind, Target};
use datum_core::solids::tet::TetMesh;
use serde_json::{json, Value};

/// One modelled example, listed on File › Examples under `group`.
pub struct Modelled {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub group: &'static str,
}

/// The faces a support or load goes on, by where they are (model axes, m, Y up).
#[derive(Clone, Copy)]
pub enum Pick {
    /// Every face whose nodes all have this coordinate (axis 0, 1, 2 = x, y, z).
    Plane(usize, f64),
    /// Every face whose nodes all lie at this distance from the Y axis.
    RadiusY(f64),
    /// Every face no earlier pick took.
    Rest,
}

/// What goes on the faces picked.
#[derive(Clone)]
pub enum Put {
    Support(SupportKind),
    Load(LoadKind),
}

/// An example's analysis: the model (material, steps) and what goes where.
pub struct Setup {
    pub model: Model,
    pub places: Vec<(Pick, Put)>,
    /// The element size (mm) to mesh with.
    pub size: f64,
}

pub fn list() -> Vec<Modelled> {
    vec![
        Modelled { id: "m-bracket", name: "Bracket with a hole, modelled", what: "A plate bracket 80 × 50 × 10 mm with a bolt hole, modelled (sketch, extrude), held at one end and pushed 2 kN down at the other: the stress gathers at the root and round the hole.", group: "3D solids and assemblies" },
        Modelled { id: "m-shaft", name: "Stepped shaft, modelled", what: "A shaft with a shoulder, revolved from its half-section, held at one end and bent at the other: the stress gathers at the shoulder.", group: "3D solids and assemblies" },
        Modelled { id: "m-tubecrush", name: "Tube crushed until it collapses", what: "An aluminium tube (Ø40 × 2 mm, 60 mm tall) pushed down 6 mm by a platen: it yields, its wall folds, and the force peaks at the squash load σy A and then falls. Solving takes a few minutes.", group: "Nonlinear: large deflection, yielding, rubber" },
        Modelled { id: "m-heatsink", name: "Heat sink, modelled", what: "An aluminium heat sink with five fins, modelled from one sketch: its base held at 80 °C and air at 20 °C blowing over the rest (h = 25 W/m²K): the temperature falling along the fins and the heat it sheds.", group: "3D solids and assemblies" },
        Modelled { id: "m-tubehex", name: "Steel tube in bricks (our hex mesher)", what: "A steel tube Ø60 × 10 mm wall, 200 mm tall, revolved a full turn and meshed in 20-node bricks by Datum Mesh's own mesher (a ring swept along the tube), fixed at its base and pushed 2 kN sideways at the top: the tip moves as beam theory says, and Mesh Statistics shows the mesh's quality report.", group: "3D solids and assemblies" },
        Modelled { id: "m-tuning", name: "Plate ringing: natural frequencies", what: "A steel strip held at one end, modelled and meshed: its first natural frequencies and mode shapes, against beam theory for the first.", group: "Dynamics" },
    ]
}

fn run(c: &mut dyn GeometryEngine, id: &str, p: Value) -> Result<(), String> {
    c.run(id, &p).map(|_| ()).map_err(|e| format!("{id}: {e}"))
}

fn material(m: &mut Model, id: &str, hardening: f64) -> Result<(), String> {
    let mut mt = datum_core::materials::get(id).ok_or("material")?.to_material(1);
    mt.hardening = hardening;
    m.materials = vec![mt];
    Ok(())
}

/// The design and the analysis of an example.
pub fn build(id: &str) -> Result<(Cad, Setup), String> {
    let mut c = Cad::new();
    let s = setup(id, &mut c)?;
    Ok((c, s))
}

/// An example's commands run through a geometry engine (0.11.12: either engine, the same
/// script), and its analysis.
pub fn setup(id: &str, c: &mut dyn GeometryEngine) -> Result<Setup, String> {
    let mut m = Model::new(Analysis::Solid);
    m.name = list().into_iter().find(|e| e.id == id).ok_or("That example does not exist.")?.name.to_string();
    let mut places = vec![];
    let size = match id {
        "m-bracket" => {
            // 80 × 50 plate, 10 thick, a 16 mm hole near the free end.
            run(c, "sketch.create", json!({"plane": "XY"}))?;
            run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]}))?;
            run(c, "sketch.circle.center", json!({"center": [60, 25], "radius": 8}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}))?;
            material(&mut m, "steel-1020", 0.0)?;
            // Held at x = 0; 2 kN down (the model's −y) spread over the end face at x = 80 mm.
            places.push((Pick::Plane(0, 0.0), Put::Support(SupportKind::Fixed)));
            places.push((Pick::Plane(0, 0.08), Put::Load(LoadKind::Traction { fx: 0.0, fy: -2000.0, fz: 0.0, total: true })));
            4.0
        }
        "m-shaft" => {
            // Half-section in the XZ plane, revolved about Z: Ø40 for 60 mm, then Ø25 for 60 mm.
            run(c, "sketch.create", json!({"plane": "XZ"}))?;
            run(c, "sketch.line", json!({"points": [[0, 0], [20, 0], [20, -60], [12.5, -60], [12.5, -120], [0, -120], [0, 0]]}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.revolve", json!({"axis": "y", "angle": 360}))?;
            material(&mut m, "steel-1020", 0.0)?;
            // The design's Z is the model's y: held at the wide end (y = 0), bent at the narrow end.
            places.push((Pick::Plane(1, 0.0), Put::Support(SupportKind::Fixed)));
            places.push((Pick::Plane(1, 0.12), Put::Load(LoadKind::Traction { fx: 1000.0, fy: 0.0, fz: 0.0, total: true })));
            4.0
        }
        "m-tubecrush" => {
            // Radius 20 mm, wall 2 mm, 60 mm tall.
            run(c, "sketch.create", json!({"plane": "XY"}))?;
            run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 20}))?;
            run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 18}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.extrude", json!({"distance": 60.0, "direction": "positive"}))?;
            material(&mut m, "al-6061-t6", 0.5e9)?;
            places.push((Pick::Plane(1, 0.0), Put::Support(SupportKind::Fixed)));
            places.push((Pick::Plane(1, 0.06), Put::Support(SupportKind::hold(true, false, true))));
            // Crushed 6 mm (a tenth of its length) in 24 increments: the peak at the squash load
            // σy A, then the force falls as the wall folds. Further on, the folds press on each
            // other, which needs contact (0.8).
            places.push((Pick::Plane(1, 0.06), Put::Load(LoadKind::Settlement { dx: 0.0, dy: -0.006, dz: 0.0 })));
            m.steps.push(Step { id: 90, name: "Crush 6 mm".into(), kind: StepKind::LargePlastic, increments: 24, ..Default::default() });
            4.0
        }
        "m-heatsink" => {
            // A base 60 × 6 mm with five fins 4 mm thick and 30 mm tall, 40 mm deep: one outline.
            let mut pts = vec![[0.0, 0.0], [60.0, 0.0], [60.0, 6.0]];
            for k in (0..5).rev() {
                let x = 4.0 + 12.0 * k as f64;
                pts.extend([[x + 4.0, 6.0], [x + 4.0, 36.0], [x, 36.0], [x, 6.0]]);
            }
            pts.extend([[0.0, 6.0], [0.0, 0.0]]);
            run(c, "sketch.create", json!({"plane": "XZ"}))?;
            let flipped: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], -p[1]]).collect();
            run(c, "sketch.line", json!({"points": flipped}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.extrude", json!({"distance": 40.0, "direction": "positive"}))?;
            m.analysis = Analysis::SolidHeat;
            material(&mut m, "al-6061-t6", 0.0)?;
            places.push((Pick::Plane(1, 0.0), Put::Support(SupportKind::Temperature { t: 353.15 })));
            places.push((Pick::Rest, Put::Load(LoadKind::Convection { h: 25.0, t_inf: 293.15 })));
            3.0
        }
        "m-tubehex" => {
            // Radii 20 and 30 mm, 200 mm tall, turned a full circle about the design's Z (the model's y).
            run(c, "sketch.create", json!({"plane": "XZ"}))?;
            run(c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [30, -200]}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.revolve", json!({"axis": "y", "angle": 360}))?;
            material(&mut m, "steel-1020", 0.0)?;
            // 0.11.4: hexahedra, by Datum Mesh's own mesher, at the size it opens with (so Mesh
            // and Seeds mesh it again the same). 0.11.5: Element Type Automatic (as every new
            // model) chooses the bricks; Hexahedra is kept for when Automatic is turned off.
            m.mesh.hex = true;
            m.mesh.size = 0.005;
            places.push((Pick::Plane(1, 0.0), Put::Support(SupportKind::Fixed)));
            places.push((Pick::Plane(1, 0.2), Put::Load(LoadKind::Traction { fx: 2000.0, fy: 0.0, fz: 0.0, total: true })));
            5.0
        }
        "m-tuning" => {
            // A steel strip 150 × 20 × 5 mm, held at x = 0.
            run(c, "sketch.create", json!({"plane": "XY"}))?;
            run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [150, 20]}))?;
            run(c, "sketch.finish", json!({}))?;
            run(c, "solid.extrude", json!({"distance": 5.0, "direction": "positive"}))?;
            material(&mut m, "steel-1020", 0.0)?;
            places.push((Pick::Plane(0, 0.0), Put::Support(SupportKind::Fixed)));
            3.0
        }
        _ => return Err("That example does not exist.".into()),
    };
    Ok(Setup { model: m, places, size })
}

/// The mesh faces a pick finds.
pub fn faces(ms: &TetMesh, pick: Pick) -> Vec<u32> {
    let tol = 1e-7;
    // 0.11.4: bricks' facets too (four corners).
    let all = |f: &datum_core::solids::tet::FaceSet, ok: &dyn Fn([f64; 3]) -> bool| f.facets.iter().all(|&(e, k)| ms.facet(e as usize, k as usize)[..ms.facet_corners()].iter().all(|&i| ok(ms.nodes[i as usize])));
    ms.faces
        .iter()
        .enumerate()
        .filter(|(_, f)| match pick {
            Pick::Plane(a, v) => all(f, &|p| (p[a] - v).abs() < tol),
            Pick::RadiusY(r) => all(f, &|p| ((p[0] * p[0] + p[2] * p[2]).sqrt() - r).abs() < 1e-5),
            Pick::Rest => true,
        })
        .map(|(i, _)| i as u32)
        .collect()
}

/// The example's model on its mesh: the mesh as the solid and each support and load on its faces.
pub fn place(setup: &Setup, ms: TetMesh) -> Result<Model, String> {
    let mut m = setup.model.clone();
    let mut v = ms;
    v.material = m.materials[0].id;
    let mut next = m.next.max(100);
    let mut taken: Vec<u32> = vec![];
    for (pick, put) in &setup.places {
        let mut on = faces(&v, *pick);
        if matches!(pick, Pick::Rest) {
            on.retain(|f| !taken.contains(f));
        }
        taken.extend(&on);
        if on.is_empty() {
            return Err("An example's support or load found no face to go on.".into());
        }
        for face in on {
            match put {
                Put::Support(k) => m.supports.push(Support { id: next, at: Target::Face { face }, kind: k.clone() }),
                Put::Load(k) => m.loads.push(Load { case: 0, id: next, at: Target::Face { face }, kind: k.clone() }),
            }
            next += 1;
        }
    }
    m.volume = Some(Box::new(v));
    m.next = next;
    m.check()?;
    Ok(m)
}
