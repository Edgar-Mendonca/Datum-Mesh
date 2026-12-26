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
