# Datum Mesh geometry engine (geometry/): notes for agents

This folder is Datum Mesh's geometry engine, run headless behind the Datum window (`../ui`, through
`../crates/cad`). It is adapted from open-source code (MIT or Apache-2.0; credits in NOTICE and
ATTRIBUTION.md) and renamed for Datum Mesh (0.10.15); the B-rep kernel is kept in `crates/brep`.
The egui program that was the 0.7.0 window (withdrawn in 0.7.1) was removed with its crates in
0.11.9. Read the repository's root `CLAUDE.md` and `docs/MEMORY.md` first; they govern this
folder too.

## What is ours here
- `crates/analysis` (datum-analysis): the study (material, supports and loads on named faces, mesh
  size), meshing through Gmsh (a separate program), the trace from mesh faces back to model faces,
  and the solve with `datum-core` (the root `crates/core`, our verified engine).
- Branding: the name Datum Mesh in user-visible text, the mark (`assets/icons/ui/source/glyphs.rs`
  `brand_mark_styled`, `assets/icons/app/shared/source/app_icon.rs`), the crimson accent
  (`assets/styles/ui/palettes.rs`), the app ID, the updater (our GitHub releases,
  `DatumMesh-x.y.z-setup.exe`), design files
  `.dmx`.
- Turned off: AI-client connections and agent chat at start-up, the control channel by default.

## Rules kept from upstream (they keep the app solid)
- No unwrap/expect/panic in non-test code; errors are `Result` with a message a user can act on.
- Colours from theme tokens; one camera path; layering geom → sketch/kernel/render → doc → io →
  engine (analysis sits beside engine).
- Everything a user does is a command or a stored change of the design (undo works).
- Keep the licence files (LICENSE-MIT, LICENSE-APACHE, NOTICE, THIRD-PARTY-LICENSES.txt,
  ATTRIBUTION.md) and the About box's notices.

## Not kept
- Upstream's contribution process (claims, draft PRs, its CI tasks), the wasm build, the upstream packaging and branding. Public text still never names or compares with commercial products
  (root CLAUDE.md).

## Building and checking
The engine is built as part of the root workspace (`crates/cad`). Its own checks:
`cd geometry && cargo clippy -p datum-analysis --no-deps -- -D warnings`, `cargo test -p datum-analysis`,
`cargo deny check`. Gmsh for development: `DATUM_GMSH=/path/to/gmsh`. The release workflow fetches
`gmsh.exe` and builds the setup.
