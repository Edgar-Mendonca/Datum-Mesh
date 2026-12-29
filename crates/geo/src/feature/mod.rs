//! The first features (stage G4 of docs/PLAN-GEOMETRY.md): sweeps of sketch regions (extrude,
//! revolve), cuts and holes that can be made exactly without a general Boolean (a pocket or a
//! hole through a planar face, its floor parallel to the face or its wall ending on a parallel
//! face), patterns, mirror, moving a body, reference planes and axes; and the feature timeline
//! that replays them (rollback, suppress, edit, rename) with lasting names on the faces and
//! edges.

pub mod sweep;
#[cfg(test)]
mod tests;
pub mod cut;
pub mod profile;
pub mod place;
pub mod timeline;
pub mod session;
pub mod verify;
