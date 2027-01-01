# Plan: our own geometry engine (2026-12-28, approved by the user)

**Goal.** Replace the adapted geometry engine in `geometry/` with one written by us, the same way the
solver was written: from published methods, tested against known answers, in small numbered
releases. When the last adapted line is gone, `geometry/` and its credit lines in NOTICE go with it.
Until then the credit stays, as the licences require.

**Scale.** The adapted engine is about 1.2 million lines; the window uses a small part of it:
93 commands (74 sketch, 28 solid, 14 timeline, a few construct, inspect and parameter ones), STEP
export for Gmsh, display meshes, named faces for supports and loads, and the B-rep read into `Topo`
for our hex mesher. Ours does not have to be as large; it has to do those things well.

## Rules for the work

1. **Clean room.** Whoever writes the new engine does not open `geometry/`. What they may use: the
   textbooks below, the public STEP standard (ISO 10303-21 and the AP203/AP214 schemas), the list of
   commands the window sends (names, parameters, what the user sees), and black-box results of the
   old engine (volumes, areas, counts of faces and edges) for comparison. Every diff is reviewed for
   copied names, comments or structure before it is merged.
2. **Its own crate in the root workspace** (`crates/geo`), pure Rust, unit-tested, with its own
   benchmark in the verification report (exact volumes, areas, centroids and moments of inertia of
   known solids).
3. **Side by side until it is better.** `crates/cad` gets one small interface for a geometry engine
   with two implementations. Each command moves to ours only when ours passes every test the old
   one passes on it, plus the difference tests (the same command scripts run through both, results
   compared). The window never knows which engine answered.
4. **Old files keep opening.** A design stores its feature history (the commands with their
   parameters). Ours replays that history; nothing of the old engine's internal format is needed.

## Sources

- M. Mäntylä, *An Introduction to Solid Modeling* (1988): the boundary representation, Euler
  operators, the half-edge structure, splitting and Boolean set operations.
- C. M. Hoffmann, *Geometric and Solid Modeling* (1989): robust Booleans, surface intersection,
  tolerances.
- L. Piegl and W. Tiller, *The NURBS Book* (2nd ed., 1997): curves and surfaces, knot insertion,
  projection, fitting, offsets.
- N. M. Patrikalakis and T. Maekawa, *Shape Interrogation for Computer Aided Design and
  Manufacturing* (2002): intersections, marching, offsets and blends.
- J. C. Owen, "Algebraic solution for geometry from dimensional constraints" (1991), and R. Light
  and D. Gossard, "Modification of geometric models through variational geometry" (1982): sketch
  constraint solving and degrees of freedom.
- J. R. Shewchuk's papers on robust predicates and Delaunay refinement: display meshes.
- ISO 10303-21 and AP203/AP214: STEP files.

## Stages (one or more releases each)

| Stage | What | Done when |
|---|---|---|
| G1 Foundations | Points, vectors, frames, transforms; lines, circles, ellipses, NURBS curves; planes, cylinders, cones, spheres, tori, NURBS surfaces; one tolerance policy | Each curve and surface evaluates, projects and measures against closed forms |
| G2 Sketcher | 2D curves, constraints and dimensions solved by Newton with a least-squares step, degrees of freedom from the Jacobian's rank, conflicts named; trim, extend, offset, fillet, chamfer, patterns, mirror; closed regions found for profiles | Every sketch command the window sends works on ours; the sketch examples rebuild the same |
| G3 B-rep core | Half-edge solid with Euler operators, validity checks (closed, oriented, manifold), lasting names for faces and edges (feature + role), mass properties, display meshes, STEP export (Part 21) | Primitives and their exact volumes, areas and inertias; STEP files Gmsh meshes the same as before |
| G4 First features | Extrude, revolve, cut, hole, rectangular and circular patterns, mirror, move, planes and axes, on planes and quadrics; the feature timeline (rollback, suppress, edit, rename) | The modelled examples (bracket, heat sink, shaft, tube) built by ours: same volumes, same named faces, same results in the solver |
| G5 Booleans | Union, subtract, intersect, split by a plane, split a face, combine; plane, cylinder, cone, sphere intersections in closed form, NURBS by marching; tolerant classification | A corpus of overlapping solids against exact volumes; no invalid solid ever returned (refused with the reason instead) |
| G6 Blends | Constant-radius fillets and equal-distance chamfers between planes and quadrics (rolling ball), shell, draft, press-pull, delete face | Fillet volumes against closed forms; shells and drafts on the corpus |
| G7 STEP in | Reading AP203/AP214 solids into our B-rep, sewing faces that do not close, simple repair | The import corpus opens, meshes and solves as before |
| G8 The rest | Sweep, loft, splines in sketches, interference, assemblies of parts | Every command the window sends answered by ours |
| Switch | Ours the default for one release with the old one as a fallback, then `geometry/` deleted, its credit removed from NOTICE, the installer smaller | All examples, benchmarks and UI checks pass with the old engine gone |

## Releases

Each release carries one solver item and one geometry stage, built side by side:
G1 0.11.9, G2 0.11.10, G3 0.11.11, G4 0.11.12, G5 0.11.13, G6 0.11.16, G7 0.11.17, G8 0.11.18 (two
releases of window work, 0.11.14 and 0.11.15, came first by the user's decision), the
switch 0.12.0. Our engine stays behind a setting until 0.12.0. A stage that is not ready ships what
is proven and moves the rest up one.

## What this gives along the way

- After G4, most models people make (sketch, extrude, revolve, holes, patterns) run on our engine.
- STEP import for meshing can go straight to Gmsh before G7, so imported parts keep working.
- The hex mesher reads our B-rep directly; `Topo` no longer needs a translation step.

## Risks, said plainly

- Booleans and fillets on general surfaces are the hardest part of any geometry engine. Ours will
  start with planes and quadrics, which cover most analysis parts, and refuse what it cannot do
  rather than return a broken solid.
- Some commands of the old engine may be dropped if nobody uses them; each drop is named in the
  changelog.
- This is many releases of work; Booleans and blends may take more than one release each.
