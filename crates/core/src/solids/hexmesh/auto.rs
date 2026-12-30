//! Element Type Automatic (0.11.5): bricks where Datum Mesh's own mesher maps or sweeps the
//! solid, otherwise tetrahedra. The choice is made for the whole model, as a mesh holds one kind
//! of element. Falling back to tetrahedra is the one sanctioned fallback, and it is never quiet:
//! the reason bricks were refused travels with the mesh (`TetMesh::choice`) to the mesh
//! statistics and the Messages.
//!
//! Bricks are refused, before any meshing, when the model asks for what bricks do not solve in
//! this release (a step other than a linear one, contact), when Finer Near a Face is set (bricks
//! take their sizes from seeds), and when there is more than one solid: our mesher meshes one
//! solid at a time, and where solids touch their meshes must share nodes, which separately
//! meshed bricks do not guarantee. Then the solid is meshed, and refused if the mesher cannot
//! map or sweep it or if its mesh fails the validity checks (`quality::refuse`).

use super::geom::Topo;
use super::{Ask, Meshed};
use crate::model::{Model, StepKind};

/// What Automatic chose.
#[derive(Clone, Debug)]
pub enum Choice {
    /// Bricks by our mesher, valid.
    Bricks(Box<Meshed>),
    /// Tetrahedra (by Gmsh), and why bricks were refused.
    Tetrahedra(String),
}

impl Choice {
    /// The words for the mesh statistics and the Messages.
    pub fn words(&self) -> String {
        match self {
            Choice::Bricks(m) => format!("Element Type Automatic chose bricks: Datum Mesh's mesher {}.", m.method),
            Choice::Tetrahedra(why) => format!("Element Type Automatic chose tetrahedra (meshed by Gmsh), because bricks were refused: {why}"),
        }
    }
}

/// Why the model itself rules bricks out, before any meshing (None: it does not).
pub fn refused_by_model(m: &Model) -> Option<String> {
    if let Some(s) = m.steps.iter().find(|s| s.kind != StepKind::Linear && !s.kind.in_heat_time() && !s.kind.is_electric()) {
        let kind = match s.kind {
            StepKind::Newton | StepKind::Arc => "large-deflection",
            StepKind::Spectrum => "response-spectrum",
            StepKind::History => "time-history",
            StepKind::Large => "large-deformation",
            StepKind::LargePlastic => "yielding with large movements",
            StepKind::Explicit => "explicit-dynamics",
            StepKind::Linear | StepKind::HeatTime | StepKind::Coupled | StepKind::Current | StepKind::Electrostatic | StepKind::Joule => "linear",
        };
        return Some(format!("the step \"{}\" is a {kind} step, and bricks are solved by linear static steps, natural frequencies and steady heat conduction in this release.", s.name));
    }
    if !m.contacts.is_empty() {
        return Some("the model has contact, which is solved on tetrahedra in this release.".into());
    }
    None
}

/// Why the job rules bricks out before meshing: the model's reason, Finer Near a Face, solids
/// meshed apart, or more than one solid (None: try bricks).
pub fn refused_before(m: &Model, solids: usize, fine: bool, apart: bool) -> Option<String> {
    if let Some(r) = refused_by_model(m) {
        return Some(r);
    }
    if fine {
        return Some("Finer Near a Face is set on the mesh, and bricks take their sizes from seeds on edges (Mesh › Seeds).".into());
    }
    if apart {
        return Some("the solids are meshed apart for contact, which is solved on tetrahedra in this release.".into());
    }
    if solids > 1 {
        return Some(format!("the design has {solids} solids. Datum Mesh's mesher meshes one solid at a time, and where solids touch their meshes must share nodes, which bricks meshed solid by solid do not guarantee; one mesh of tetrahedra shares them."));
    }
    None
}

/// A mesher's refusal as a reason: its advice to choose tetrahedra by hand is dropped, as
/// Automatic has chosen them.
pub fn reason(e: &str) -> String {
    let cut = [" Mesh it with tetrahedra", " Mesh them with tetrahedra"].iter().filter_map(|k| e.find(k)).min();
    match cut {
        Some(i) => e[..i].trim_end().to_string(),
        None => e.trim_end().to_string(),
    }
}

/// Automatic's choice for a model of `solids` solids (`first` reads the first into the mesher's
/// form, or says why it cannot be; it is only asked when there is one), with `ask` giving its
/// sizes and seeds. `fine`: Finer Near a Face is
/// set; `apart`: the solids are meshed apart.
pub fn choose(m: &Model, solids: usize, fine: bool, apart: bool, first: &dyn Fn() -> Result<Topo, String>, ask: &dyn Fn(&Topo) -> Ask) -> Choice {
    if solids == 0 {
        return Choice::Tetrahedra("there is no solid to mesh in bricks.".into());
    }
    if let Some(r) = refused_before(m, solids, fine, apart) {
        return Choice::Tetrahedra(r);
    }
    let t = match first() {
        Ok(t) => t,
        Err(e) => return Choice::Tetrahedra(reason(&e)),
    };
    let t = &t;
    match bricks(t, &ask(t)) {
        Ok(mesh) => Choice::Bricks(Box::new(mesh)),
        Err(e) => Choice::Tetrahedra(reason(&e)),
    }
}

/// One solid in bricks by our mesher, refused if the mesh fails the validity checks.
pub fn bricks(t: &Topo, ask: &Ask) -> Result<Meshed, String> {
    let m = super::mesh(t, ask)?;
    super::super::quality::refuse(&m.mesh).map_err(|e| format!("{} was meshed in bricks, but the mesh is not valid: {e}", t.name))?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Analysis, Step};
    use crate::solids::hexmesh::corpus;

    fn ask(c: f64) -> impl Fn(&Topo) -> Ask {
        move |_| Ask { size: c, order: 2, seeds: vec![] }
    }

    #[test]
    fn automatic_bricks_every_solid_the_mesher_maps_and_says_why_for_the_rest() {
        let m = Model::new(Analysis::Solid);
        assert!(m.mesh.auto, "new models start with Automatic");
        for c in corpus::corpus() {
            let t = c.solid.clone();
            let ch = choose(&m, 1, false, false, &|| Ok(t.clone()), &ask(c.size));
            match (&ch, c.meshes) {
                (Choice::Bricks(b), true) => assert!(b.mesh.hex && ch.words().contains("chose bricks"), "{}", c.id),
                (Choice::Tetrahedra(why), false) => {
                    assert!(!why.is_empty() && !why.contains("Mesh it with tetrahedra"), "{}: {why}", c.id);
                    assert!(ch.words().contains("because bricks were refused"), "{}", c.id);
                }
                _ => panic!("{}: {}", c.id, ch.words()),
            }
        }
    }

    #[test]
    fn automatic_refuses_bricks_for_what_they_do_not_solve_and_for_several_solids() {
        let c = corpus::corpus().into_iter().find(|c| c.id == "block").unwrap();
        let mut m = Model::new(Analysis::Solid);
        let t = c.solid.clone();
        let one = || Ok(t.clone());
        assert!(matches!(choose(&m, 1, false, false, &one, &ask(c.size)), Choice::Bricks(_)));
        // Several solids: tetrahedra, saying why (the solid is not even read).
        let ch = choose(&m, 2, false, false, &|| panic!("not read"), &ask(c.size));
        assert!(matches!(&ch, Choice::Tetrahedra(w) if w.contains("2 solids") && w.contains("share nodes")), "{}", ch.words());
        // Finer Near a Face, solids apart, a solid not read.
        assert!(matches!(choose(&m, 1, true, false, &one, &ask(c.size)), Choice::Tetrahedra(w) if w.contains("Finer Near a Face")));
        assert!(matches!(choose(&m, 1, false, true, &one, &ask(c.size)), Choice::Tetrahedra(w) if w.contains("apart")));
        assert!(matches!(choose(&m, 1, false, false, &|| Err("Body1 is a mesh of triangles. Mesh it with tetrahedra (Mesh › Element Type).".into()), &ask(c.size)), Choice::Tetrahedra(w) if w == "Body1 is a mesh of triangles."));
        assert!(matches!(choose(&m, 0, false, false, &one, &ask(c.size)), Choice::Tetrahedra(_)));
        // A nonlinear step: bricks are linear only.
        m.steps.push(Step { id: 9, name: "Crush".into(), kind: StepKind::LargePlastic, ..Default::default() });
        assert!(matches!(choose(&m, 1, false, false, &one, &ask(c.size)), Choice::Tetrahedra(w) if w.contains("\"Crush\"") && w.contains("yielding")));
        m.steps.clear();
        m.contacts.push(crate::model::Contact { id: 1, a: crate::model::Target::Face { face: 0 }, b: crate::model::Target::Face { face: 1 }, friction: 0.0 });
        assert!(refused_by_model(&m).is_some_and(|w| w.contains("contact")));
    }
}
