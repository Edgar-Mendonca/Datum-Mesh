# Datum Mesh geometry engine

The sketching and 3D modelling behind Datum Mesh: sketches with dimensions and constraints, extrude,
revolve, sweep, loft, holes, fillets, chamfers, booleans, STEP in and out, and the hand-off of solids
to Gmsh for meshing (`crates/analysis`). It runs headless: the Datum Mesh window (`../ui`) drives it
through the bridge in `../crates/cad`; the results and the analysis are Datum Mesh's own engine
(`../crates/core`).

- `crates/` the engine: `brep` (the B-rep kernel) and `brep-record`, `geom`, `kernel`, `sketch`,
  `doc` (the design and its file format), `engine` (the commands), `step`, `io`, `analysis` (Gmsh).
- `assets/`: the fonts, appearance and render libraries the engine embeds; `examples/`: designs its
  tests open.

The 0.7.0 egui program, its window crates and the third-party code patched for it were removed
(0.11.9): nothing here is a program of its own.

The engine is adapted from open-source code under the MIT and Apache-2.0 licences, changed and
renamed for Datum Mesh. Its credits and licences are kept as those licences require: `NOTICE`,
`LICENSE-MIT`, `LICENSE-APACHE`, `ATTRIBUTION.md`, `THIRD-PARTY-LICENSES.txt`, and
`crates/brep/NOTICE-UPSTREAM`.

Read `AGENTS.md` before changing the engine.
