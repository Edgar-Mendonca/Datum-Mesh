//! Named sets (0.11.1): what a set's faces are in the current mesh, what it can no longer find,
//! and a frame's sets turned into the nodes and members they hold.
//!
//! A face is kept by its lasting name (`Body1/F2:top`), which follows how the face was made
//! through every edit of the design (persistent naming by history: Kripac, *A mechanism for
//! persistently naming topological entities in history-based parametric solid models*, 1997;
//! Capoyleas, Chen and Hoffmann, *Generic naming in generative, constraint-based design*, 1996).
//! The rules: a name matches the face of that name; a face split by an edit is matched by all of
//! its pieces (their names are the old name, `#`, and what tells them apart), so a load on the
//! set covers the whole of what the face was, and a total force stays one total; a name no face
//! has is reported and the solve refuses, the set is never moved to the nearest face.

use crate::model::{face_words, Load, LoadKind, Model, NamedSet, Support, Target};
use crate::solids::tet::TetMesh;

/// Whether the face named `face` is the face kept as `stored`, or a piece of it.
pub fn matches(stored: &str, face: &str) -> bool {
    face == stored || face.strip_prefix(stored).is_some_and(|rest| rest.starts_with('#'))
}

/// The faces of the mesh a set's name stands for.
pub fn faces_named(ms: &TetMesh, stored: &str) -> Vec<usize> {
    ms.faces.iter().enumerate().filter(|(_, f)| matches(stored, &f.name)).map(|(i, _)| i).collect()
}

/// The mesh faces a target covers: a face, or every face of a set (each once); None for a target
/// that is not on faces.
pub fn faces_of(m: &Model, ms: &TetMesh, at: &Target) -> Option<Vec<usize>> {
    match at {
        Target::Face { face } => ((*face as usize) < ms.faces.len()).then(|| vec![*face as usize]),
        Target::Set { id } => {
            let set = m.sets.iter().find(|s| s.id == *id)?;
            let mut out: Vec<usize> = set.faces.iter().flat_map(|n| faces_named(ms, n)).collect();
            out.sort_unstable();
            out.dedup();
            Some(out)
        }
        _ => None,
    }
}

/// A set's faces no face of the mesh answers to, in words; empty before the solid is meshed.
pub fn unresolved(m: &Model) -> Vec<String> {
    let Some(ms) = m.volume.as_deref() else { return vec![] };
    let mut out = vec![];
    for s in &m.sets {
        for n in &s.faces {
            if faces_named(ms, n).is_empty() {
                out.push(format!("set {} holds {}, which the solid no longer has", s.name, face_words(n)));
            }
        }
    }
    out
}

/// 0.11.3 (audit DM-05): supports, loads and reference points on a set that holds nothing they
/// act on (no faces of the mesh, no nodes, or no members for a distributed load), in words. They
/// added nothing to the solve, with no word; the solve now refuses them.
pub fn empty(m: &Model) -> Vec<String> {
    let frame = m.analysis.is_frame();
    let ms = m.volume.as_deref();
    // What the set lacks for this item, or None when it holds something it acts on.
    let lacks = |id: u32, members: bool| -> Option<String> {
        let x = set(m, id)?;
        let what = if frame {
            if members { x.members.is_empty().then_some("members") } else { x.nodes.is_empty().then_some("nodes") }
        } else if let Some(ms) = ms {
            faces_of(m, ms, &Target::Set { id }).is_some_and(|f| f.is_empty()).then_some("faces of the mesh")
        } else {
            None
        };
        what.map(|w| format!("set {}, which holds no {w}", x.name))
    };
    let mut out = vec![];
    for s in &m.supports {
        if let Target::Set { id } = s.at {
            if let Some(w) = lacks(id, false) {
                out.push(format!("support {} is on {w}", s.id));
            }
        }
    }
    for l in &m.loads {
        if let Target::Set { id } = l.at {
            if let Some(w) = lacks(id, matches!(l.kind, LoadKind::Dist { .. })) {
                out.push(format!("load {} is on {w}", l.id));
            }
        }
    }
    for r in &m.refs {
        if let Target::Set { id } = r.on {
            if let Some(w) = lacks(id, false) {
                out.push(format!("reference point {} is tied to {w}", r.name));
            }
        }
    }
    out
}

/// Refuse a solve while something is on a set that holds nothing it acts on (0.11.3).
pub fn refuse_empty(m: &Model) -> Result<(), String> {
    let e = empty(m);
    if e.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} nothing to act on: {}. Put the right items in the set (Model tree, Sets), or move the support or load to another set, then solve.",
        if e.len() == 1 { "One item has" } else { "Some items have" },
        e.join("; ")
    ))
}

/// The set of this id.
pub fn set(m: &Model, id: u32) -> Option<&NamedSet> {
    m.sets.iter().find(|s| s.id == id)
}

/// A frame with its sets turned into what they hold: a support on a set is that support on each
/// of its nodes, a force, moment or mass on each node, a distributed load on each member. None
/// when nothing is on a set.
pub fn expand(m: &Model) -> Option<Model> {
    let on_set = |t: &Target| matches!(t, Target::Set { .. });
    if !m.analysis.is_frame() || !(m.supports.iter().any(|s| on_set(&s.at)) || m.loads.iter().any(|l| on_set(&l.at))) {
        return None;
    }
    let mut out = m.clone();
    out.supports = vec![];
    for s in &m.supports {
        match &s.at {
            Target::Set { id } => {
                for &n in set(m, *id).map(|x| x.nodes.as_slice()).unwrap_or(&[]) {
                    out.supports.retain(|x| x.at != Target::Node { id: n });
                    out.supports.push(Support { at: Target::Node { id: n }, ..s.clone() });
                }
            }
            _ => out.supports.push(s.clone()),
        }
    }
    out.loads = vec![];
    for l in &m.loads {
        match &l.at {
            Target::Set { id } => {
                let x = set(m, *id);
                let members = matches!(l.kind, LoadKind::Dist { .. });
                let ids: Vec<u32> = x.map(|x| if members { x.members.clone() } else { x.nodes.clone() }).unwrap_or_default();
                for i in ids {
                    out.loads.push(Load { at: if members { Target::Member { id: i } } else { Target::Node { id: i } }, ..l.clone() });
                }
            }
            _ => out.loads.push(l.clone()),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.11.3 (audit DM-05): a support or load on a set holding nothing it acts on added
    /// nothing, with no word. The solve refuses it and names the set and the item.
    #[test]
    fn a_support_or_load_on_an_empty_or_wrong_kind_set_is_refused() {
        use crate::model::{LoadKind, SupportKind};
        // A frame: a force on a set of members only, then a distributed load on nodes only.
        let base = crate::examples::get("portal").unwrap();
        assert!(crate::solve_for(&base, None).is_ok());
        let mut m = base.clone();
        let (mb, nd) = (m.members[0].id, m.nodes[0].id);
        let (s1, s2, l1) = (m.next, m.next + 1, m.next + 2);
        m.next += 3;
        m.sets.push(NamedSet { id: s1, name: "Beams".into(), members: vec![mb], ..Default::default() });
        m.sets.push(NamedSet { id: s2, name: "Feet".into(), nodes: vec![nd], ..Default::default() });
        m.loads.push(Load { case: 0, id: l1, at: Target::Set { id: s1 }, kind: LoadKind::Force { fx: 1e3, fy: 0.0, fz: 0.0 } });
        assert!(m.check().is_ok());
        let e = crate::solve_for(&m, None).unwrap_err();
        assert!(e.contains(&format!("load {l1}")) && e.contains("set Beams, which holds no nodes"), "{e}");
        assert!(crate::modes(&m, 2).is_err(), "frequencies refuse it too");
        m.loads.last_mut().unwrap().at = Target::Set { id: s2 };
        assert!(crate::solve_for(&m, None).is_ok(), "a force on a set with a node acts");
        m.loads.last_mut().unwrap().kind = LoadKind::Dist { w1: -1e3, w2: -1e3, dir: crate::model::Dir::Y };
        let e = crate::solve_for(&m, None).unwrap_err();
        assert!(e.contains("set Feet, which holds no members"), "{e}");
        // A meshed solid: a support on a set with no faces.
        let mut m = crate::examples::get("elbow").unwrap();
        let (s, sp) = (m.next, m.next + 1);
        m.next += 2;
        m.sets.push(NamedSet { id: s, name: "Nothing".into(), ..Default::default() });
        m.supports.push(Support { id: sp, at: Target::Set { id: s }, kind: SupportKind::Fixed });
        assert!(m.check().is_ok());
        let e = crate::solve_for(&m, None).unwrap_err();
        assert!(e.contains(&format!("support {sp} is on set Nothing, which holds no faces of the mesh")), "{e}");
        // Given a face, it solves.
        m.sets.last_mut().unwrap().faces = vec![m.volume.as_ref().unwrap().faces[0].name.clone()];
        assert!(empty(&m).is_empty());
    }

    #[test]
    fn a_name_matches_its_face_and_the_pieces_of_it() {
        assert!(matches("Body1/F2:top", "Body1/F2:top"));
        assert!(matches("Body1/F2:top", "Body1/F2:top#[F2:side:l4,F4:side:l4]"));
        assert!(!matches("Body1/F2:top", "Body1/F2:top2"));
        assert!(!matches("Body1/F2:top", "Body1/F2:side:l1"));
        // A piece's own name does not cover the face it came from.
        assert!(!matches("Body1/F2:top#[F2:side:l4]", "Body1/F2:top"));
    }
}
