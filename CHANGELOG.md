# Changelog

## 0.11.15 — 2027-01-02

A simpler window: fewer tabs, tool tabs that appear when they are needed, one way to move through the steps, no pop-ups over the model, and the family's square look.

- **Eight main tabs** instead of up to thirteen: Home, Geometry, Materials, Loads (Temperatures & Heat for heat models), Mesh, Analysis, View, Help. Assembly became the Parts group on Geometry (New Part, Standard Parts, Assembly ▾), Interactions a group on Loads, and the Tools tab went: the materials library and sections to Materials, Verification and Python to Help, Options to File. Each tab shows only what the model takes: a solid swept from a section gets its section tools, a modelled solid its feature tools (Geometry of a swept solid: 17 groups to 8). Nothing folds at 1440 px; at 1280 px at most two groups on three tabs. Every command is still there: a UI check walks the ribbon against the list of the old one.
- **Tool tabs.** RESULT TOOLS (Results, Animate) appear on the right once there are results; SKETCH TOOLS (Sketch) while a sketch is open, with Finish and Cancel last.
- **Animation in the ribbon.** The floating Animation panel is gone: Result Tools › Animate has Play, Pause, To the Start, Loop, Speed, a slider for the moment (the load, an increment, a time, a mode's swing), Deformed Shape and Shape Scale; the legend says where the animation stands ("▶ 49 % of the load").
- **One linked step rail.** The six steps only; a step opens its ribbon tab and its part of the tree, and a tab lights its step. Results is dimmed until there are results. The rail's Tools, the tree's Model/Results tabs and the column of small icons beside the view are gone (their commands are on the ribbon, in File, the status bar and Ctrl+K).
- **The line above the view.** Where you are (model › item) and the next step with one button ("Next: add a support  LOADS →", "Next: Solve (F5)"); after a solve the balance and safety factor; while sketching the dimensions and degrees of freedom left, with Finish Sketch. It replaces the pop-up hints.
- **View toolbar** at the bottom centre, square, that nothing covers: Select, Rotate, Pan, Zoom (what a left-button drag does), Fit, Iso, Front, Top, Right, Section, Edges.
- **Legend header**: the result, its unit, the step and case, so a screenshot explains itself; the result picker and other controls below the colour scale.
- **Max and min markers**: square markers on 3D solids and 2D parts at the points the tree lists, with their values; click one for its node and coordinates; a box on the legend hides them.
- **The bottom panel in the status bar**: Messages (with a count of new warnings), Solver, Log, Mesh stats or Tables, Jobs and Python are buttons; the panel opens for a solve that takes a while and folds away when it ends.
- **Icons**: one picture per command (117 new), in the Petrol accent; square corners on the ribbon, tabs, menus, badges, toolbar, markers and cards.
- **Planned features**: items that are built no longer show as planned, and no badge names a release that is already out.

Fixed while testing: Measure, Shell and Draft had other commands' pictures; Display Groups and Report Builder were built but still listed as planned; a clicked tab kept a focus ring; the status bar wrapped at 1280 px; the properties card could cover the view toolbar; the memory readout was cut short after a solve.

Not built or not verified: markers on frames (the engine does not report extreme points for them); a Zoom drag in 2D; the mouse modes were checked by which button is on, not by dragging in the real app; the dark theme of the new frame; a moment line for the natural-modes bar.

## 0.11.14 — 2027-01-01

A new Home page, laid out like the other Datum apps, with every example shown as a picture of its solved result; and the memory the program uses, in the status bar.

- **Home.** The File sidebar in rows (icon and name side by side), as in the other Datum apps. **New**: Start a new study, then the blank 2D frame, 3D frame, 2D part (stress or heat) and 3D solid (stress or heat), each with a new picture. **Examples** on Home itself: every example with a picture of its solved result, in headed groups, with chips to show one kind (frames, 3D frames, 2D parts, 3D solids, nonlinear, dynamics, heat, electric) and the search. **Recent**: name, folder and date; a file that has moved is shown as not found instead of failing to open. The update card stays on the right, and goes below the tiles on a narrower window. The separate Examples page is gone; File › Examples and Home › Examples ▾ open Home at its examples.
- **Example pictures.** Made by solving each example in the window (`tools/example-pictures.sh`) and shipped beside the program (296 kB for all 35), so they cost the window nothing at start; a missing picture falls back to the example's outline drawing.
- **Import** in the File sidebar: what the ribbon's Import offers for the open model.
- **Memory in the status bar**: how much memory Datum Mesh uses, with everything it started (the window, Gmsh meshing, the Python panel's Python), refreshed every few seconds; the tooltip gives Gmsh's and Python's shares and the most used this run.
- **Roadmap:** two releases of window work come first (0.11.14 and 0.11.15, the simpler window next); acoustics, piezoelectrics and the later geometry stages move to 0.11.16–0.11.18.

Fixed while testing: memory counted each thread as a whole program on Linux (10 GB shown for 572 MB); the pictures in a results report were drawn 26 px wide since 0.10.0; a stray border in the examples search box.

Not verified: the pictures in the Windows installer and the memory tooltip's Gmsh and Python shares on Windows (checked on Linux, the shares with test values). Three pictures could be framed better (a ringing plate shows its static result; the crushed tube and the curved cantilever are small in their frames).

## 0.11.13 — 2026-12-30

Electricity: current flow, electrostatics and Joule heating; and the fifth stage of our own geometry engine, its Booleans. Two new benchmarks (61 and 62, 203 checks).

- **Current Flow (a new step).** Steady conduction of electricity in 2D parts, axisymmetric parts and meshed solids (tetrahedra and bricks, assemblies), solved by the same elements as heat conduction. Voltage on edges and faces, current into an edge or face. Results: voltage, current density, electric field and the power made, with a current balance check (current in equals current out) and the power found two ways; with voltages fixed at two levels, the resistance between them.
- **Electrostatic (a new step).** Potential, electric field and flux density from fixed voltages and surface or volume charges, with a charge balance (Gauss) check, the stored energy two ways and, between two conductors, the capacitance.
- **Joule Heating (a new step).** The power a current makes, σ|E|², heats the part: steady heat conduction with that heat as its own flow in the heat balance, then, in stress parts and meshed solids, the thermal stress it causes.
- **Materials:** electrical conductivity and relative permittivity in the Materials dialog; conductivities for copper, brass, four aluminium alloys and three stainless steels, and permittivities for PTFE, polyethylene and polystyrene in the library, each with its source.
- **Example:** a copper bus bar heated by 2000 A.
- **Our own geometry engine, stage G5: Booleans** (`crates/geo`, written from the methods). Union, subtract and intersect; split a solid by a plane; split a face; combine. Planes, cylinders, cones, spheres and tori are intersected in closed form, other analytic pairs by marching; faces are split, each piece classified against the other solid, and every result checked. Solids that only touch along an edge or at a point, and faces on spline surfaces, are refused with the reason, never returned broken. With Booleans, the first features no longer refuse cuts and holes across an edge or into curved faces, pockets with islands, revolved cuts and patterns of cuts. Across 22 scripts, the old engine and ours give the same volumes, the same named faces in 21 (the crossed cylinders are named in a different number of pieces) and, for a slotted plate meshed and solved, the same result to 0.01 %. The window still uses the old engine; ours is behind a setting until 0.12.0.
- **Benchmark 61 (72 checks):** a bar's resistance L/σA in every element, a ring's ln(b/a)/2πσt, coaxial, spherical and parallel-plate capacitors and ½CV², a charged slab, the current crowding at a hole in a strip (twice the far current), a wire and a slab heated by their current against the closed forms, the wire's thermal stress, and the current, charge and heat balances.
- **Benchmark 62 (131 checks):** volumes, areas, centres and inertias of Boolean results against closed forms (offset cubes, plates less cylinders, the solid common to two crossed cylinders 16r³/3, a sphere less a box, a lens, a cone with a cylinder, a bracket with cross holes, a tube with a radial hole, a box split by an inclined plane); two random sweeps of overlapping solids in which no invalid solid is ever returned and volumes add up; names kept through a rebuild; refusals.
- **Command line and MCP:** the `solve` summary has an `electric` entry.

Fixed while testing: the results tree called any heat model's step "Steady heat conduction", including Heat in Time; the Results tab offered heat-flux contours for current-flow results.

Not built or not verified: a conductivity that changes with temperature (two-way Joule heating), Joule heating in time, alternating current and magnetic fields, contact resistance, electric steps on swept solids (refused); electrostatics and 3D electric results were not tried in the real app (they are covered by the benchmarks and UI checks); in our geometry engine, Booleans on spline faces, solids touching only along an edge or at a point, patterns of other features, and meshing a split into several bodies.

## 0.11.12 — 2026-12-29

A queue of analyses that run while you work, Python to drive the program, and the fourth stage of our own geometry engine: its first features. Two new benchmarks (59 and 60, 95 checks).

- **Job queue (Analysis › Job Queue, or the Jobs tab in the bottom panel).** Queue this design, each load combination, each load case, or other `.dmesh` files; they run in the background one at a time or up to four at once while you keep working. Each job shows its progress and time, can be moved, cancelled or removed, and opens its results when it is done. A job keeps the design as it was when queued, and a file that will not open fails alone while the rest run. Jobs are not kept when the program closes.
- **Python (the Python tab, or the Python button).** A small Python package shipped with the program (`datum_mesh`, standard library only) drives the engine: build models, solve, read results, run batches, and record the commands as a script the command line replays. The panel runs your own Python 3 with the package ready and the open model handed over, streams the output, and says plainly when no Python is found. No Python is installed with the program. Examples: a cantilever checked against PL³/3EI, a batch of four lengths, and opening a model.
- **Command line and MCP:** `datum-mesh-cli batch a.dmesh b.dmesh [--parallel N] [--case K | --combo K]`, also an MCP tool; it exits with 2 if any job failed.
- **Our own geometry engine, stage G4: the first features** (`crates/geo`, written from the methods). Extrude one way, the other way, both ways or by two distances; revolve by a full or part turn; pockets, through cuts, and simple, blind and counterbored holes; rectangular and circular patterns of bodies and holes; mirror (as a copy or joined), move and turn; planes (offset, through three points, at an angle, midplane) and axes; and the feature timeline: edit, suppress, roll back, rename, undo and redo, with face names that last through a rebuild. Cuts that would need a general Boolean are refused with the reason (Booleans come in 0.11.13), never returned as a broken solid. The window still uses the old engine; ours is behind a setting until 0.12.0. The six modelled examples (bracket, shaft, heat sink, two tubes, a ringing strip) built by both engines from the same commands have the same volumes and the same named faces in the same places; five solved give the same results to within 0.1 % (the crushed tube was meshed, not solved, as it takes minutes).
- **Benchmark 59 (10 checks):** the queue's order after moves, a failing job not stopping the others, cancelled jobs never running, a queued result equal to a direct solve, a design edited after queueing leaving the job's model alone, variants, jobs at once; and the Python example's commands replayed against PL³/3EI and PL.
- **Benchmark 60 (85 checks):** volumes, areas, centres and inertias of featured solids against closed forms (plates with holes, a revolved stepped shaft, a quarter tube, hole patterns, a mirrored bracket, a pocket and a counterbore; largest error 3e-15), the validity of every solid, timeline round trips, names unchanged by edits, and three refusals.

Fixed while testing: opening a job's results solved under a combination left the case picker on the first load case; the queue's largest node movement read like the tree's largest deflection, and is now labelled as such. File › Roadmap now loads when opened, which makes room at startup.

Not built or not verified: queuing a variant with your own edits from the window (the engine and Python can); keeping jobs between sessions; cancelling a running linear solve before its next increment; a line-by-line Python prompt; the Windows-only paths of the Python panel (the `py` launcher, the installed package folder) were not run here; cuts across a face's edge, into curved faces or with islands, revolved cuts, a full revolve of a profile with holes, patterns of features other than holes, and expressions as sizes in our geometry engine.

## 0.11.11 — 2026-12-29

Nearly incompressible materials without locking, beams joined to solids, and the third stage of our own geometry engine: its solid structure. Two new benchmarks (57 and 58, 236 checks).

- **Mixed elements (Mesh › Formulation).** Elements that carry a pressure as well as the movement, so materials with Poisson's ratio near ½ (rubber, soft tissue, plastic flow) no longer lock and read too stiff: 6-node triangles in plane strain and axisymmetric parts, 10-node tetrahedra, and 8- and 20-node bricks, each with its pressure condensed inside the element (Bathe §4.4.3). Automatic (the default) uses them when a material has ν ≥ 0.49; Mixed and Displacement choose. A new result, Pressure (mixed elements). Linear static and natural frequencies; other steps keep displacement elements and say so. **Existing linear models with ν ≥ 0.49 now give different, better results.**
- **Beams joined to solids (Supports & Loads › Beam to a Point).** A beam between two reference points, each tied to a face of a meshed solid by rigid or distributing coupling, so one model can be part beam and part solid. Its end forces and stress are in its card, the tree and the results page; it is drawn in the 3D view.
- **Our own geometry engine, stage G3: the solid structure** (`crates/geo`, written from the methods). Solids of faces, edges and points joined by half-edges and built only by Euler operators; a checker that names every fault (open edges, faces inside out, edges off their surfaces) instead of failing; faces and edges with lasting names that survive a change of size; volume, area, centre and inertia from the exact surfaces; display meshes that close; STEP files written and read back. Boxes, cylinders, cones, spheres, tori, and prisms and solids of revolution from the sketcher's regions. The window does not use it yet (that comes with extrude and revolve, G4). For the same six solids, the old engine and ours give the same faces, edges and points, and Gmsh meshes both STEP files to the same volume.
- **Benchmark 57 (62 checks):** patch tests of every mixed element; Lamé's thick cylinder with ν = 0.4999 in plane strain, axisymmetric and 3D (bore growth, hoop stress, pressure, balance); the locking of ordinary elements shown as a ratio; a block under its own weight; Cook's membrane; a cantilever half solid and half beam against the beam formula, both couplings.
- **Benchmark 58 (174 checks):** the Euler characteristic and validity of every solid; faults found and named on solids broken on purpose; each Euler operator undone by its inverse; volumes, areas, centres and inertias against closed forms (largest error 3e-15); watertight display meshes converging to the exact volume; STEP round trips; lasting names after a change of size.
- **Command line and MCP:** the `solve` summary has `mixed` and `beams` entries.

Fixed while testing: a false "supports barely hold" warning on nearly incompressible models; the solve summary called bricks "tetrahedra" with mixed elements; tiny round-off shown as forces in a beam's card.

Not built or not verified: a plate or shell edge tied to a solid; loads along a joined beam, its shear deformation and large rotation; mixed elements in nonlinear, large-deformation and explicit steps and in swept solids; a continuous-pressure element; the 8-node brick's possible checkerboard pressure; frequencies with mixed elements; Cook's membrane reference value quoted from the literature, not re-checked here; revolving a sketch region with holes, part turns, Booleans and blends in our geometry engine.

## 0.11.10 — 2026-12-29

Heat in time, and heat and stress solved together; thermal stress in meshed 3D solids; and the second stage of our own geometry engine, its sketcher. Two new benchmarks (55 and 56, 120 checks).

- **Heat in Time (a new step).** Conduction stepped through time by the generalized trapezoidal rule: backward Euler or Crank–Nicolson (Bathe §9.6), with a consistent capacity matrix factorised once. The step sets its length, time step, starting temperature, the times kept and a curve that the heat loads and fixed temperatures follow. For 2D heat models, axisymmetric parts, and meshed solids and assemblies (tetrahedra and bricks). Results at every time kept, with the heat stored since the start; the flows are reported over the last time step with the heat going into storage, so the heat balance stays an exact check.
- **Heat and Stress Together (a new step).** At each time kept, a static solve with that time's temperatures (sequential, one way), in plane stress, plane strain, axisymmetric parts and meshed solids. The Times list, the player and At a Point browse movement, von Mises stress and temperature through time.
- **Thermal stress in meshed 3D solids.** Refused since 0.11.3, now solved on 4- and 10-node tetrahedra and 8- and 20-node bricks, with the temperatures from a heat solve on the same mesh or from the step in time. New: Face Temperature and the Thermal group on meshed solids.
- **Specific heat** in the Materials dialog and the library (from Datum Atlas, with each value's source).
- **Our own geometry engine, stage G2: the sketcher** (`crates/geo`, written from the methods). Points, lines, circles, arcs, ellipses and splines; every constraint and dimension the window offers, solved together by a least-change Newton method; how many degrees of freedom are left, and which constraints are redundant or conflict, each conflict named with the constraints it combines with; trim, extend, offset, fillet, chamfer, mirror and patterns; and the closed regions a sketch makes, with holes. The window does not use it yet: replaying the window's sketch commands on both engines, 104 of 109 steps give the same sketch (the 5 that differ are explained in the comparison test).
- **Benchmark 55 (47 checks):** a slab given a sudden surface temperature against the series solution, in triangles and bricks; a plate cooling; the order of the error in time (1 for backward Euler, 2 for Crank–Nicolson); energy stored in an insulated bar; the steady limit; bars warmed free and held, and bent by a temperature through their depth, in every 3D element; and a thick cylinder with a radial temperature (Timoshenko and Goodier §150), in 2D and 3D, alone and through time.
- **Benchmark 56 (73 checks):** triangles from three lengths, squares by constraints alone, the circle inside a 3-4-5 triangle, tangent lines and arcs, degree-of-freedom counts, redundant and conflicting constraints, every edit tool's result and the areas of regions, against exact answers.
- **Command line and MCP:** the `solve` summary has an `in_time` entry.

Fixed while testing: angle dimensions on a sketch were listed in radians, so 60° showed as "1.047°".

Not built or not verified: heat in time and thermal stress on swept solids (refused); yielding or Johnson–Cook softening with the solved temperature; heat from plastic work or friction (two-way coupling); mechanical loads following a curve in time; thermal stress with contact, nonlinear or explicit steps, or orthotropic materials (refused); temperature-dependent properties and radiation; Crank–Nicolson can wobble next to a sudden change of a fixed temperature; the sketcher's trim, offset and tangency for ellipses and splines, fillet and chamfer except between two lines, and sketches saved by our own engine.

## 0.11.9 — 2026-12-28

Proof on every result, and the first stage of our own geometry engine. Two new benchmarks (53 and 54, 126 checks).

- **The accuracy card.** Every linear static result of a 2D part, a meshed solid or an assembly now says how far to trust it: the estimated error in the energy norm (Zienkiewicz and Zhu's recovery-based estimate, the stresses recovered by superconvergent patch recovery), a verdict (good to 5 %, acceptable to 10 %, refine above), where the error is largest and how much of it sits in a tenth of the elements (a warning of a sharp inside corner or a point load when most of it does), and the equilibrium check. It is on the legend (Show, Details) and at the top of the results page.
- **Estimated error (%)**: a new result to colour by, one value per element.
- **Mesh › Accuracy › Refine to a Target Error (2D parts):** 10, 5, 2 or 1 %, in at most 3, 5 or 8 solves; each pass resizes the elements from their estimated error, and the card lists every pass. Solids are not refined by themselves yet; their card says where to refine by hand.
- **Stresses kept apart where materials meet.** Nodal stresses are averaged only within one material, so a jump in stress at an interface shows as a jump, in 2D parts and in meshed solids.
- **Our own geometry engine, stage G1** (`crates/geo`, written from the textbooks): points, frames and rigid transforms, one tolerance rule, lines, arcs, ellipses and NURBS curves, planes, cylinders, cones, spheres, tori and NURBS surfaces, and the closed-form intersections between lines, planes, spheres and cylinders. Benchmark 54 checks 100 lengths, areas, volumes, curvatures, projections and intersections against exact answers. Not used by the window yet.
- **Licences in the installer.** The program now installs its licence and notice files (a `licences` folder beside it), including those of the adapted geometry engine.
- **Smaller source tree.** The adapted geometry engine's parts the program never used (its own window, GPU drawing, devices and tools) were removed, and 386 unused libraries with them; nothing the program does changed.
- **Command line and MCP:** the `solve` summary has an `accuracy` entry.

Fixed while testing: two shapes sharing an edge left a seam of missing triangles along it (their points came out a rounding apart); the points are now merged.

Not built or not verified: an estimate for nonlinear, dynamic, heat, frame and plate results, swept solids and crushing; refinement of 3D solids; the estimate's effectivity at singular points; geometry intersections with cones, tori and NURBS, and trimmed faces.

## 0.11.8 — 2026-12-28

The material models of 0.11.7 on the ribbon. They were only on the Materials dialog's tabs, and every button in the ribbon's material group was dimmed (planned), so the new models looked unbuilt.

- **Materials › Material Models:** Elastic Model… (orthotropic, or a rubber model: neo-Hookean, Mooney–Rivlin, Yeoh, Ogden) and Metal Plasticity… (the straight line, Johnson–Cook, kinematic hardening), each opening the Materials dialog on its tab. Shown for 2D parts and solids, not for frames or heat, which take neither. The features still to come stay dimmed beside them.
- **Roadmap renumbered:** the accuracy card is now 0.11.9, heat and stress together 0.11.10, more physics 0.11.11 on.

No change to the engine; the verification record is the same 640 checks.

## 0.11.7 — 2026-12-28

Materials: how metals harden past yield, rubber models for large stretches, and materials stiffer one way than another. Two new benchmarks (51 and 52, 88 checks).

- **Metal plasticity (Materials › Yielding).** The Johnson–Cook flow stress, (A + B εᵖⁿ)(1 + C ln ε̇*)(1 − T*ᵐ), in place of the straight hardening line; and kinematic hardening with up to three back stresses: Prager (linear), Armstrong–Frederick and Chaboche, alone or with either isotropic law. Solved by radial return with one scalar equation (Simo and Hughes, ch. 3) in plane stress, plane strain, axisymmetric and 3D yielding, yielding with large movements, and (Johnson–Cook) crushing in time, where the rate factor uses each point's plastic strain rate. Without a time the rate factor is 1, and the temperature term is taken at room temperature; each result says so. Benchmark 51 (29 checks): the flow stress, cyclic loops against their closed forms, ratcheting and shakedown, and the models through the solvers.
- **Rubber models (Materials › Elastic).** Mooney–Rivlin, Yeoh and Ogden (up to six terms), and neo-Hookean by C10, for large-deformation steps; the bulk stiffness from Poisson's ratio. A linear step uses the rubber's stiffness at rest. Benchmark 52 checks each model's uniaxial, equibiaxial and pure-shear stress against the closed forms, its small-strain stiffness, and bars and a strip of rubber stretched to twice their length.
- **Orthotropic elasticity (Materials › Elastic).** Nine constants (E1, E2, E3, ν12, ν13, ν23, G12, G13, G23) on the model's axes, in linear static and natural-frequency solves of 3D solids (tetrahedra, bricks, swept solids, assemblies) and 2D parts. Constants that are not stable are refused, saying why. Benchmark 52: blocks pulled and sheared along each axis, in tetrahedra, bricks and plates, and isotropic constants entered as orthotropic giving the isotropic answers.
- **Many buckling shapes solve.** Asking for many buckling shapes (30 on the portal frame) failed with "a matrix that should be positive is not"; the eigen-solver now works in the independent directions only, and the lowest shapes match a solve for few to 13 digits.
- **Four Johnson–Cook metals in the library:** 4340 steel, OFHC copper, cartridge brass and 2024-T351, with A, B, n, C, m, the melting temperature and the density from Johnson and Cook's 1983 Table 1 (checked against the scanned paper) and the other values from the library's nearest grade. The paper gives no room temperature; 294 K is our choice, and each entry's source says so.
- **Command line and MCP:** `apply` sets a material's `metal` and `elastic` models.

Refused with the reason rather than solved: an orthotropic material in frames and plates, nonlinear, dynamic or explicit steps, or thermal stress; back stresses in crushing in time; a material with both a metal model and a rubber or orthotropic model.

Fixed while testing: an orthotropic material that nothing was made of stopped a rubber model's large-deformation step; a rubber or orthotropic material's General tab drew a straight stress–strain line.

Not built or not verified: material axes turned per part or along an edge; cyclic loading through a solver; the Johnson–Cook temperature term with a solved temperature field; back stresses under large rotations; an axisymmetric orthotropic case; fitting rubber constants to test data; the Ogden tangent is by differences (checked against the closed form to 1e-6).

## 0.11.6 — 2026-12-28

The last four findings of the outside review of 0.11.1, each with a test. Materials move to 0.11.7, the accuracy card to 0.11.8, coupled fields to 0.11.9.

- **A damaged file is not solved until its repairs are accepted.** A file that opened with repairs (a list that could not be read, a setting out of range, lost geometry) could be solved at once, though it might have lost loads or supports. Each repair is now listed under Repaired When Opened in the Model tree; solve, natural frequencies and buckling refuse, naming them, until Accept the Repairs (undoable). Saved before accepting, the file keeps the list. On the command line: `apply {"AcceptRepairs": {}}`.
- **Fewer modes than asked for are said.** More than 30 asked for gave 30 with no word, and a model with fewer ways to move than asked gave fewer; both now come with a warning, shown in Messages and the modes panel. The command line and MCP server gain `modes` (natural frequencies, or buckling load factors with `buckling: true`), which they lacked.
- **The crush's safety factor uses each node's own material.** A 2D crush in time took the first material's yield stress at every node; each node now takes the lowest yield stress of the elements around it, as 3D solids already did.
- **Tell Me (Ctrl+K) offers no thermal loads on a 3D solid in stress,** which the engine refuses; the ribbon already hid them.

Not changed: stresses are still averaged across the boundary between two materials (planned with the accuracy card, 0.11.8). Seen while testing: buckling the portal frame for 30 shapes fails ("a matrix that should be positive is not"); one to a few shapes solve.

## 0.11.5 — 2026-12-27

The third of three meshing releases: our bricks set beside Gmsh's meshes on the same solids, the element chosen for each model, and a Gmsh service that can be stopped.

- **Element Type › Automatic, the default for new models.** Bricks where our mesher can map or sweep the solid and the mesh passes the validity checks; otherwise tetrahedra, with the reason in Mesh Statistics and Messages, never quietly. Bricks are kept to linear steps without contact or Finer Near a Face, and to one solid (conforming bricks across several solids are not built). Files saved before keep the element type they had. Of the modelled examples, the bracket with a hole, the heat sink, the brick tube and the ringing plate go to bricks; the stepped shaft (a face meets the revolve axis) and the tube crush (a yielding step) to tetrahedra.
- **Our bricks beside Gmsh's meshes** (`docs/verification/gmsh.md`, written by hand with Gmsh installed). On the 13-solid corpus our mesher bricks 10 solids, Gmsh's transfinite mapping 3, Gmsh's tetrahedra all 13. Solved by Datum Mesh, 20-node bricks reached Lamé's thick cylinder within 0.1 % with 419 equations against 39 937 for Gmsh's 10-node tetrahedra, and the tube within 1 % with 5 460 against 13 788. Gmsh does better where the record says so: it meshes every solid, its tetrahedra matched our bricks on a rod's frequency at the same size, reached the cantilever's floor with fewer equations, and its linear tetrahedra follow curved faces more closely than our linear bricks.
- **A hardened Gmsh service.** A failing exit status is an error quoting the end of Gmsh's output; a time limit (600 s by default, in Element Type › Gmsh's time limit) and Stop end the process; each job has its own folder, removed afterwards.
- **Each element's solid by construction.** Gmsh writes one physical volume per solid and our mesher carries the solid's number; overlapping solids are refused. Placing elements by position is kept only for meshes that carry no solids, and refuses an element in no solid or in several, naming it. A face tied between two named faces is refused, naming both.
- **Command line and MCP:** `element_type` (automatic, tetrahedra or hexahedra, order, Gmsh's time limit); `mesh_quality` gives how the mesh was made and why.
- **Benchmark 50** (19 checks): Automatic's choice for each corpus solid and model kind, and 20-node bricks against 10-node tetrahedra on structured grids (the tetrahedra need 3.4 times the equations on the cantilever and never come as close on Lamé).
- **Fixed:** meshing ended by Stop read "Failed" in the monitor; it reads "Stopped".

Not built or not verified: bricks for several solids together; stresses not compared between the meshers; meshing time at scale; the Gmsh time limit and Stop not exercised on Windows (tested on Linux); Stop does not reach the meshing done when an example opens; the command line cannot mesh modelled solids.

## 0.11.4 — 2026-12-27

Our own hexahedral mesher: the second of three meshing releases. 0.11.2 added the bricks; this one meshes solids in them without Gmsh; 0.11.5 compares the two and chooses the element for each solid.

- **Mapped and swept bricks, written from published methods** (Gordon–Hall transfinite interpolation, Mitchell's interval assignment, the weighted least-squares sweep of Knupp and of Roca and Sarrate).
  - Blocks are filled by the 3D transfinite interpolation; a side of a face may be several curves.
  - Solids with two end faces joined all round by four-sided faces are swept: straight, along an arc, or a full turn. End faces can be four-sided, made of rectangles (L, T and frame outlines), a disc (a square and four patches round it), a ring, or four sides round one round hole.
  - Meshed now in bricks: blocks, L and T extrusions, a quarter ring, a cylinder, a tube, a full revolve, the pipe elbow and a plate with a round hole. 20-node bricks have their mid-side nodes on the true curves and surfaces.
  - Refused, with the reason and tetrahedra offered: a cone (it comes to a point), a box on a smaller box, three-cornered end faces, solids with free-form faces where points must be placed on them, and several solids at once. Never filled with other shapes, never a quiet fall-back.
- **Edge seeds (Mesh › Seeds).** A count or a size on any edge, kept by the edge's lasting name so it survives a remesh; a seed whose edge is gone is kept and reported. Counts are worked out together: opposite sides equal, shared edges equal; counts that cannot agree are refused, naming the edges.
- **A mesh quality report (Mesh Statistics)**, for bricks and tetrahedra: scaled Jacobian, aspect ratio, shape and skew, each with its definition, minimum, mean, maximum and histogram; checks for inverted and repeated elements, faces shared by three elements, unused nodes, an open boundary, and the mesh's volume against the solid's. A mesh with inverted, repeated or three-way elements is refused before solving.
- **Element Type › Hexahedra** now uses our mesher. Gmsh's mapped hexahedra stay available as a mesh setting for 0.11.5's comparison. Seeds and quality are in the command line and MCP server too (`seed`, `mesh_quality`).
- **Example:** a steel tube in 20-node bricks.
- **Benchmark 49** (62 checks): a unit cube with 2 × 3 × 4 intervals (24 bricks, 60 nodes, each 1/24 of the volume), conflicting locked counts refused, a translated sweep reproduced exactly, and a corpus of 13 solids with each count, smallest scaled Jacobian, volume error, validity and repeatability frozen. Solved in our bricks: a cantilever within 1.54 % of Timoshenko, a thick cylinder within 1.4e-5 of Lamé, a rod's first frequency within 1.0e-3.

Not built or not verified: edges cannot yet be picked in the 3D view for seeds (the panel lists them by name, with lengths from the display, about 0.2 % short on circles); messages give the internal face names; general sweeps (a frustum, a twist) and free-form faces are not in the corpus; the plate's O-grid has a smallest scaled Jacobian of 0.41, valid but stretched away from the hole.

## 0.11.3 — 2026-12-27

Fixes from an outside review of 0.11.1: places where a model solved and gave a wrong answer with no word now refuse, with the reason. The hexahedral mesher moves to 0.11.4 and its comparison with Gmsh to 0.11.5.

- **A nonlinear step on a part or a 3D solid must be the only step.** Parts and solids are solved for one step's load from the unloaded state; a second step replaced the first instead of following it. The Steps dialog says so. Steps that follow one another stay for frames.
- **A missing material is named, not replaced.** A mesh, an element or a body naming a material that is not in the model took the first material. The check and the solve now name the missing one; the material a mesh uses cannot be deleted. A file repaired on opening still gets the first material, with a warning. An element with no material in a model with exactly one material uses that one, as before.
- **A support, load or reference point on a set that holds nothing it acts on is refused** (a set with no faces of the mesh, no nodes, or no members for a distributed load). Solve, frequencies and buckling name the set and the item.
- **Two different prescribed movements of one direction of a node are refused**, naming both (a moved face sharing an edge with a fixed one, say). The same value given twice still solves.
- **Thermal loads on a 3D solid in stress are refused** (they were left out with a warning); the window no longer offers them for 3D solids. Thermal stress in 3D is now a recorded gap.
- **A residual the solve does not measure reads "not measured"**, not 0.0e0 (elastic-plastic, explicit and large-deformation solves).
- **Updates and Gmsh.** An update is installed only with its checksums file, matched by exact file name. The Gmsh bundled in the installer is one pinned version with its SHA-256 checked when the installer is built.
- **The verification record** requires every benchmark from 1 to 48 and every row, and shows each check's tolerance (Help › Verification).
- **Names.** "Impact" is now "Explicit dynamics (elastic)": it is not a crash or impact analysis yet. The README gives no fixed count of checks; VISION is brought up to date.
- **.inp files.** Only the plain C3D4, C3D10, C3D8, C3D8I and C3D20 are read; modified, hybrid, coupled and reduced variants are refused by name. A surface naming a missing set or element, or a tetrahedron face S5 or S6, is refused (S5 and S6 were dropped).
- **Element Type's tooltip** no longer covers the first entry of its menu.

Models that solved before and now refuse: a nonlinear step beside other steps on parts or solids, thermal loads on 3D solids, empty sets, clashing moved faces, missing materials, and the .inp variants above. Every example still solves and balances, and all 471 benchmark checks pass.

Not changed: the crush's safety-factor field still takes the first material's yield stress, which is wrong for a crush with several materials.

## 0.11.2 — 2026-12-27

Hexahedra: the first of three meshing releases. This one adds the brick elements; 0.11.3 adds our own hexahedral mesher, and 0.11.4 compares it with Gmsh's.

- **8-node and 20-node bricks for meshed solids.**
  - The 8-node brick has incompatible modes (Wilson, Taylor, Doherty and Ghaboussi, with the correction of Taylor, Beresford and Wilson), so it bends without the shear locking of the plain element and still passes the patch test when distorted. Files that ask for the plain element (C3D8) get it, fully integrated.
  - The 20-node brick is fully integrated, 3 × 3 × 3, with curved edges.
  - Both have consistent mass, loads and supports on their four- and eight-node faces, sets and reference points on those faces, and stresses extrapolated to the nodes.
- **What they solve:** linear static, natural frequencies and steady heat. Nonlinear, explicit and contact solves refuse a hex mesh with the reason, and assemblies stay in tetrahedra.
- **Meshes read:** Gmsh files with 8- and 20-node hexahedra, and .inp files with C3D8, C3D8I and C3D20 (surfaces S1 to S6). Every element is checked for a positive Jacobian; a mirrored one is renumbered and a folded one refused. Mixed tetrahedra and hexahedra, prisms, pyramids, 27-node bricks and reduced integration are refused with the reason.
- **Mesh › Element Type for solids:** tetrahedra or hexahedra, quadratic or linear. Hexahedra are meshed by Gmsh's mapped meshing where the solid is a block of six four-sided faces (an extruded rectangle, a swept ring, boxes side by side). Any other solid is refused with the reason and tetrahedra are offered: never a mesh filled out with other shapes. The view, the tree and the results show the element kind, and brick meshes are drawn with their own edges.
- **A new worked example:** the pipe elbow in 384 20-node bricks.
- **Benchmark 48, hexahedra (61 checks):**

  | Check | Result |
  | --- | --- |
  | Unit cube in tension: stresses, force, energy, mass, six rigid modes (all three elements) | exact to 2e-15 |
  | Distorted patch test | exact to 1.4e-13 |
  | One brick in pure bending | incompatible modes exact; the plain element 39.6 times too stiff, as the closed form says |
  | Thin cantilever, 6 × 1 × 1 bricks | incompatible modes 2.2 %, 20-node 3.0 %; the plain element gives 9 % of the deflection (locked) |
  | NAFEMS LE10 thick plate, σyy at D (−5.38 MPa) | −5.42 MPa coarse, −5.30 MPa fine (within 2 %) |
  | Thick cylinder under pressure, convergence rate | 1.96 for 8 nodes (2 expected), 3.90 for 20 nodes (4 at the nodes) |
  | Bar's axial frequencies | within 2.3e-3 (8 nodes) and 3.4e-5 (20 nodes) |
  | Heat with generation: peak temperature, end flux, balance | exact to 7e-15 |

- **Side by side with CalculiX 2.21** (added to the CalculiX record): cantilevers, regular and distorted, and a curved thick cylinder agree to 8e-8 for C3D8 and C3D20, and the regular C3D8I one to 7e-8; frequencies agree to 8e-8 for C3D8 and C3D20. The distorted C3D8I movement differs by 4e-4, and C3D8I frequencies by up to 2.8e-3: recorded as found, not explained.
- **Not built or not yet verified, and listed in the record:** reduced integration with hourglass control; mixed and transition meshes; bricks in nonlinear, explicit or contact solves; local mesh sizes with hexahedra; Gmsh's curved 20-node meshes are checked only for their Jacobians. The cutting plane and VTU export show bricks split into tetrahedra, and the Steps dialog still offers nonlinear steps on a hex mesh (the solve then refuses them).

## 0.11.1 — 2026-12-26

Setup essentials: the first of three releases that close the biggest gaps in setting up a model.

- **Named sets.** A set is a group of faces (or, on frames, of nodes and members) that a load or support can act on as one. Faces are kept by their lasting names, so a set survives a remesh, a changed size and a split face (a total load stays one total over all the pieces). A face that no longer exists is reported, and the solve refuses rather than guessing a nearby face. Mesh › Sets.
- **Reference points.** A point in space joined to a face or a set, rigidly (the face moves as a rigid body) or by a distributing coupling (the face's nodes share the point's force and moment by area, and the face stays free to deform). A point can carry forces, moments, supports (fixed, pinned, or chosen movements and turns), springs and masses; its reactions are given at the point, force and moment. Couplings are enforced exactly by eliminating unknowns, not by stiff penalty springs. Loads › Reference Points.
- **Springs, dampers and point masses on solids.** Springs and dashpots in six directions, to the ground or between two points; a point mass with its inertia and an offset from the point. Natural frequencies include the masses, and each mode has its damping ratio from the dashpots.
- **IGES, FreeCAD and Rhino files open,** as STEP files do (the ribbon's STEP button is now Model File).
- **Benchmark 47, setup essentials (38 checks):** a distributing coupling's nodal forces and moments against the hand calculation, exact; a rigid turn passed exactly to the nodes; a 2 kg mass on a 1000 N/m spring through a reference point on a meshed solid (deflection, weight, 3.558813 Hz and a damping ratio of 0.2236, to about 1e-9); Newmark with a dashpot against the exact damped response (1.5e-6); tetrahedral cantilevers loaded or held through reference points against beam theory (within 1 %, reactions to 3e-11); sets kept through a remesh, a taller solid and a split face. Every equilibrium check closes.
- **Not yet verified, and listed in the record:** large rotations of couplings and springs; dashpots in a solid's time history (solids have no implicit time history yet); sets after merging faces or renames the geometry engine does not track; couplings on only some directions. Reference points work in linear static solves and natural frequencies; nonlinear, explicit and contact solves refuse them. Sets and couplings are not yet built for plane parts.

## 0.11.0 — 2026-12-26

Speed: the first of the 0.11 releases. The same answers, in about half the time.

- **Every timed solve is 1.6 to 2 times faster** than in 0.10.26, on the same machine (release build, from the two verification records):

  | Model | 0.10.26 | 0.11.0 |
  | --- | --- | --- |
  | L-bracket in 3D, mesh and solve | 629 ms | 348 ms |
  | L-bracket in 3D, fine mesh (89 628 unknowns) | 5.2 s | 3.2 s |
  | L-bracket in 3D, 6 natural frequencies | 1.3 s | 0.68 s |
  | Vessel in 3D (revolved) | 982 ms | 578 ms |
  | 3D building frame, 12 storeys | 190 ms | 96 ms |
  | The same building, 6 natural frequencies | 2.7 s | 1.7 s |
  | The 3D tube crush (29 increments, yielding, large movements) | 306 s | 174 s |

- **What changed, in the engine's one shared solver:**
  - The stiffness matrix is built straight into its sparse columns, the columns on every core. There is no longer a general sort of millions of entries.
  - The fill-reducing ordering is kept for each matrix pattern, so Newton rounds, load cases and time steps on one mesh order it once. The crush's 448 factorisations now spend half a second on ordering.
  - Past a limit point, where the stiffness is no longer positive, a symmetric indefinite factorisation uses the same ordering. It is checked against its residual, and the general LU (four to five times the work) is used only if that check fails.
  - A large factor's memory is reused from one solve to the next within an analysis, and handed back at its end.
  - Element matrices, and the stresses of yielding solids in each Newton round, are worked out on every core. They are added in a fixed order, so every result is the same whatever the number of cores.
- **The verification record now gives each timed solve's largest factor in memory,** against a budget of 1 GB. The fine 3D bracket's is 518 MB.
- **Tried and left out:**
  - A nested-dissection ordering of our own halved the fill on a regular block of points. But it left 10 % more fill than minimum degree on real tetrahedral meshes, thin or chunky, so it is not used.
  - An iterative solver: at these sizes the direct solver is faster. One would need a multigrid preconditioner to pay, and stays on the roadmap for much larger models.
- **Checked:**
  - All 372 checks of the verification record pass.
  - The crush follows the same 29 increments to the same 57.33 kN peak.
  - New tests: a grid solved and its ordering kept, an indefinite system solved, and the assembly benchmarks on their own.

## 0.10.26 — 2026-12-23

The last of the 0.10.22 audit's open items: tetrahedron convergence, tiny strains and speed.

- **Large-deformation steps under very small loads now finish.** At a strain near 1e-9 the rubber law's stress cancels to about 1e-7 of itself, so the tolerance of 1e-8 could never be met: a 100 N pull on a steel tube stopped at 12.5 % and was called a possible collapse. Newton's method now also stops at that rounding floor: within a hundred times the tolerance, no longer falling, and with its corrections down to a millionth of the movement. At a limit point Newton stalls too, but with corrections that stay large, so that still fails; the first form of this rule let a load-controlled path end a hair past a snap-through limit, and the gate caught it. The tube now takes the whole load, and matches the linear solve to 1e-4.
- **Tetrahedron convergence, settled with CalculiX.** On the thick cylinder, the 10-node tetrahedra's largest error falls at an order of 2.54 then 2.23, under the textbook 3. CalculiX on the same meshes falls at 2.54 and 2.24, and the 4-node ones match it to the digits shown. So the shortfall is the problem and its meshes, not the element. The table is in `docs/verification/calculix.md`.
- **Speed, measured.** Every timed solve is within its budget. A profile of the 3D L-bracket (18 180 unknowns, 0.62 s) found no single hot spot:
  - assembling the stiffness, about a fifth;
  - clearing memory and the residual check, under a tenth;
  - the rest, mostly the sparse factorisation.

  Nothing was changed for speed: no change here would be worth its risk.
- With this release every item the 0.10.22 audit left open is fixed or settled. What the checks still do not cover is listed in Help › Verification.

## 0.10.25 — 2026-12-23

The 3D tube crush goes on (the third of the 0.10.22 audit's open items).

- **The large-deformation step of yielding solids now checks each Newton step.** It takes the whole step if that lowers the out-of-balance, else halves it until it does (a backtracking line search). Before, any step that turned no element inside out was taken, so the section swung between elastic and plastic from one iteration to the next.
- **The modelled tube** (radius 20 mm, wall 2 mm, 60 mm long, crushed 15 mm):
  - It now follows the fold to 97 % of the crush, where it stopped at 46 %.
  - Its first increment is halved 3 times instead of 6.
  - Its peak force, 57.33 kN, matches the squash load σy A = 57.30 kN.
  - It now takes 306 s instead of 241 s (release build), because it goes twice as far.
- Still to do, and now listed in Help › Verification:
  - The 3D yielding step measures strain with Green's tensor and a small-strain return, so it is approximate at large strain.
  - Its tetrahedra have no treatment for flow that keeps volume.

## 0.10.24 — 2026-12-23

Shear in deep beams (the second of the 0.10.22 audit's open items).

- **Beams can bend with shear deformation (Timoshenko).** Tick **Shear deformation** in the model's settings (2D and 3D frames). Each beam then takes Φ = 12EI/κGAL² in its stiffness, in the end loads of a varying load, and in the shape drawn along it.
- **The shear areas come from the section's shape:** a rectangle 5/6 A, a round bar 9/10 A, a thin tube A/2, a box its webs or flanges, an I or channel its depth times the web (and 5/6 of its flanges across), an angle each leg. A section given by its values has none.
- **Off by default, so every model solves as before.** When it is off and a beam is deep (span under five times its depth), the solve now says the deflection is under-estimated.
- **Checked (benchmark 46, to 1e-9):**
  - A deep cantilever's tip, PL³/3EI + PL/κGA, in plane and 3D frames, both ways, and the shape drawn to it.
  - A held beam's mid-span under a uniform load, wL⁴/384EI + wL²/8κGA.
  - A held beam's end moments under a rising load, (4 + 5Φ)qL²/120(1 + Φ) and (6 + 5Φ)qL²/120(1 + Φ).
- Not yet with shear deformation: large-deflection beams, buckling and vibration (listed in Help › Verification).

## 0.10.23 — 2026-12-23

Friction that holds (the first of the fixes the 0.10.22 audit left open; the user: "fix issues first and keep the series 0.10.x").

- **Coulomb friction now holds where it should.** When faces first slid in the solve without friction, every node that had moved was set sliding, and none could hold again. So a block pressed down and nudged 0.1 µm sideways came out with friction μN (300 kN), where its own shear needs about 3.4 kN.
- **How:** each round now decides, for every touching node, whether it holds or slides, from the start of the step. Sticking and sliding use the same tangential spring (the sticking one was a thousand times stiffer, so the two could not hand over).
- **Checked (benchmark 36):**
  - The nudged block holds, with nearly the same friction for μ = 0.3 and 0.9 (0.1 %: a few nodes at its free edges do slide sideways) and far under μN.
  - The dragged block still slides at μN.
  - The block pushed by a third of μN still holds exactly.
- The window starts with less code: a part's Results page now loads when first opened (the startup code had reached its 480 kB budget; it is 472 kB).
- The roadmap: 0.10.24 shear in deep beams, 0.10.25 the 3D tube crush, 0.10.26 tetrahedron convergence, tiny strains and speed; then the new modules.

## 0.10.22 — 2026-12-23

Audit and proof (the user's plan: an audit, verification and fixes before the new modules of 0.11.x).

**Side by side with CalculiX.** The same mesh, material, supports and loads solved by Datum Mesh and by CalculiX 2.21 (an open solver, run as a separate program for the check only), written to `docs/verification/calculix.md`:
- A 3D cantilever (10-node and 4-node tetrahedra), a quarter thick cylinder and an L-bracket in plane strain agree to within 1e-7 to 1e-4 of the largest movement.
- The first four natural frequencies of the cantilever agree to within 5e-6.
- The axisymmetric pressure vessel agrees to 1.5e-4.
- The L-bracket in plane stress differs by 0.7 %: CalculiX solves plane parts as a slice of 3D elements, which the clamped edge stiffens.

**Fixed (found by reading the solvers against their methods):**
- **3D frames:** a member sloping in the side (y–z) plane, or running diagonally in plan, had its web lying on its side. The local y axis now stands in the vertical plane through every member that is not vertical. Members in the x–y plane and along z keep the axes they had.
- **The envelope** of load cases solved every case linearly: tension-only braces pushed, and P-Δ and large-deflection steps were left out. Each case is now solved as the model's own solve does.
- **Tension-only and compression-only members under temperature:** a slack member was put back as soon as its ends moved apart, without allowing for how much it grows on its own. A warmed brace could go in and out until the rounds ran out.
- **Elastic-plastic plane parts with temperature:**
  - In plane strain, the material took 1.3 times the thermal stress.
  - In every analysis, the thermal strain was all there from the first increment while its load grew. A part free to grow could report a collapse at 0 %.
- **Large-deformation turned (axisymmetric) parts:** an edge force given as a total was 2πr̄ times off. Benchmark 43's rubber tube had been given its force divided by 2πr̄ to match. It now gives the whole force, and still agrees with the exact answer to 1e-6.
- **Arc length** could finish past the step's whole load (1.66 times it, in one case) and call it reached. It now ends at the whole load.
- **Buckling:** a squeezed part among many parts pulled hard could be missed ("no buckling"). The search now widens until it finds the factors asked for.
- **Explicit crush:** the balance check, which does not run there (the moving part's inertia carries load), said "balanced, 0 %". It now says "not checked" and why.
- **3D frames:** a member that a plate runs along loses its rigid ends; this now says so in a warning.

**Newly verified:**
- Tension-only braces in a 3D frame, drawn in the side plane and pushed both ways: H√2 and 0, exactly.
- A plate joined to a beam: a plate strip clamped along one edge, turned through a stiff beam on the other, bends as beam theory says, to 1e-4.

**Found and not yet fixed** (listed in Help › Verification under "Not yet verified"):
- Friction that should hold after the faces first slid without friction comes out at μN. Fixing it needs a new friction solver, planned.
- Every beam is Euler–Bernoulli, so a deep beam is too stiff.
- 10-node tetrahedra converge at an order of about 2.2 to 2.5 in the largest error on a smooth problem, under the textbook 3. The 4-node ones converge at about 1.7.
- Large-deformation parts under loads near a strain of 1e-9 can stop early.
- **The 3D tube crush** (a modelled tube crushed 15 mm in a large-deformation step) still halves its first increment six times, then follows the fold to 46 % of the crush and stops there. A predictor for its first try (Bathe §6.3.2) was tried and taken out: the first increment settled sooner, but the run then crept along in tiny steps. The causes the audit names, a step search with no check of the out-of-balance and small-strain plasticity used at large strains, are for the next release.
- No speed work was done in this release: the solve times are in the verification record, now written from the release build.

## 0.10.21 — 2026-12-23

Results tools (the user's plan: 0.10.21 the results tools, 0.10.22 an audit, then the new modules in 0.11.x).

- **Colour Bands** (Results › Colour Bands, or Bands… in the legend): 6 to 24 bands or smooth colours; blue to red, viridis, or cool to warm for values either side of zero; a fixed lowest and highest value for a result, with what lies outside drawn grey. Hover a band in the legend for its exact edges. In 3D the bands now meet exactly where the value crosses their edge (a colour texture read by value), instead of blurring between corners.
- **The results tree** says where the result shown is largest and smallest; lists the increments or times solved (click one to go to it), the modes, the load cases (click one to solve it) and the saved display groups; right-click a result for its colours, a graph, display groups and export.
- **Display Groups** (Results › Display Groups): show some solids (or materials) only, or what lies inside a box; the colours and the legend then span what is shown. Named groups are saved in the model file and undone like any change; they leave the results up to date.
- **Export** (Results › Export): the results as CSV (every node, or every station of every member) or as a VTU file (the mesh with its values, for free open viewers), written by the engine in SI units; a PNG of the view with the result's colour bar under it.
- **Graphs** with a readout under the pointer, **Copy as CSV** and **Send to Datum Plot**: a result **along a path** of several points through a part or a solid (2D now too); a result **at a point** through every increment or time; the natural frequencies by mode; the movement and energies of an impact.
- **Report Builder** (Results › Report Builder): tick the report's sections, put them in order, choose the result pictures, add your notes and the view as shown, then print or save as PDF. A new section, "What was checked, and what was not", lists what the benchmarks do not yet cover.
- The command line and the MCP server have `export` too (solve, then write CSV or VTU).
- The legend's result picker reads the same in every web view (one drew a white box with light text). The parts of a 3D assembly are named in its results, so they can be shown one by one.
- The roadmap: every new module (materials, analyses, meshing, jobs and Python, heat and stress together, current flow and Joule heating, acoustics, piezoelectrics) is now in 0.11.x; 0.10.22 is the audit.
- Security: serde_json 1.0.157 (RUSTSEC-2026-0649, -0650, -0659; the nightly checks had failed since 11 December).
- The whole window's size budget is 1.9 MB (was 1.8): every new tool loads only when first used; startup stays under 480 kB.

## 0.10.20 — 2026-12-01

Readable at any size (the user's review).

- **Every button keeps its name.** When the ribbon cannot fit, names get smaller first; then whole groups fold, from the right, into one named button ("Modify ▾", "Arrange ▾") that opens its tools under it, each with its name. A name is never hidden. In a sketch, Create and Constrain fold last; Finish Sketch, Cancel and Sizes never fold.
- **Extrude's arrow drags smoothly**: while you drag, the see-through solid stretches with the pointer at screen speed; the solid is made once, when you let go.
- **The properties card opens at its full height**: the view bar now steps to its left while the card is open (it used to cut the card short). The sketch's card closes when Extrude or Revolve opens, so the view is clear.
- Clearer names: the two "Construction" buttons are now **Make Construction** (for what is selected) and the sketch panel's **Draw as** switch (for what you draw next); Home › Units says the model's real units (mm, N, MPa for parts and solids; m, kN for frames), as the units box does.
- The sketch's hint wraps to a second line instead of being cut off.
- Checked at 1536 × 780, 1366 × 768 and 1280 × 720: every tab of a 3D solid, a 2D part and a frame, and the sketcher (the window tests' new audit mode, `AUDIT=dir`).

## 0.10.19 — 2026-11-29

Geometry tools the engine already had, now in the window (the planned map's 0.10.19 items).

**Assembly tab (modelled solids)**
- **Reference** geometry: a **Plane** off a face (by an offset under Sizes), midway between two faces, or off the floor, front or side; an **Axis** along an edge or through a hole or cylinder; a **Point** at the centre of a round edge. They can be sketched on and used to split.
- **Faces**: **Split a Face** by a plane (the origin planes, a reference plane, or one through the point clicked, square to X, Y or Z); **Delete a Face** (a rounded edge, a boss, a blind hole: the faces around it close the gap; the engine says when it cannot, as for a hole straight through); **Replace a Face** by moving it to a plane.
- **Check**: **Overlaps** lists the solids that overlap and by how much; **Exploded** draws the solids apart, a little or far (the view only).
- **Clean up**: **Repair** sews the gaps of an imported solid and patches its holes if asked; a sound solid is left alone, with the reason.
- Reference planes are drawn in the 3D view as see-through squares, and the Assembly tab shows the modelled solids (not the mesh), so their faces can be picked.

**Sketcher**
- **Tangent Arc** goes on from the end of a line or arc, held tangent; **Tangent Circle** touches two curves (its radius under Sizes).
- **Project Solids** brings the solids' outlines, seen square to the sketch, into it.
- **Open Ends** marks each point where only one curve ends: a shape that is not closed cannot be extruded.

**Also**
- Place Against, Repeat a Part and Find Contact Pairs move to 0.11 (they need more than the engine offers today). Section View is the view bar's Section (0.10.18).
- Unused style rules from the family's shared skeleton are gone, so the window stays within its size budget; the Assembly tab's tools load when the tab is opened.

## 0.10.18 — 2026-11-29

A quick view bar (the user's review).

- A small bar floats over the 3D view, on the right above Fit: **Fit**, **Iso**, **Front**, **Top**, **Right**, **Section** and the drawing style, each with its name under its icon.
- **Section** cuts the model through its middle, square to X, then Y, then Z, then off. Only the model is cut: the floor stays whole, and a result's own cut is kept.
- The style button steps through **Edges** (shaded with edges), **Shaded**, **Wire** and **See-thru**, and is remembered.
- Drag the bar by its grip to anywhere over the view; × hides it, leaving a small **View** tab that brings it back. Where it is, and whether it is shown, are remembered.
- Docked on the right, the bar stays clear of the properties card: the card stops above it (and scrolls if it is long).

## 0.10.17 — 2026-11-29

Extrude and Revolve that behave (the user's review).

- While Extrude or Revolve is open, what it makes is shown **see-through**, in the accent colour; it becomes a solid only on OK.
- **Drag the arrow** on the end face to set the distance; the number follows as you drag.
- **Pick the regions** to use: the sketch's regions are drawn on its plane, and a click leaves one out or takes it back. It opens as drawn (a circle inside a square is a hole); click the circle to fill it, or leave out the square to extrude only the circle. "as drawn" goes back.
- A **compact panel**: a slim size field with its own arrows (and the wheel), small Out / In / Both (or the axis for Revolve), the regions in use, and OK and Cancel as ticks in its header. Revolve has the same panel, with its angle and axis.
- Every change rebuilds the feature, so it is always one step of the history: OK keeps it, Cancel leaves no trace.
- **Names on the ribbon**: when the ribbon is squeezed, big buttons keep a small name under their icon (two lines at most); only when even that cannot fit do the names go, and the key sketch tools keep theirs.
- **Implicit, explicit or modal**: each analysis step says how it is solved, in the tree, in the step dialog (its kinds grouped under Implicit, Explicit and Modal) and on the new-study cards.

## 0.10.16 — 2026-11-29

Dimensions that feel right (the user's review).

- Dimension has its own icon and keeps its name on the ribbon, however narrow the window. So do Trim, the constraint button and Finish Sketch.
- **D** picks the Dimension tool.
- Click a line, a circle or an arc (or two items), and the dimension follows the pointer, drawn as it will be. Click where it goes, and its value box opens there, filled with the size it has now. Type the size (or a parameter, W / 2) and press Enter: one step to undo. A line's dimension is level, upright or along the line depending on where you place it.
- The arrow under Dimension gives its kinds: Smart Dimension, Horizontal, Vertical, Angle, Radius, Diameter and Measure.
- **Measure** reads a length, a distance between two items or an angle without fixing anything; Keep as Reference keeps it on the sketch as a reference size.
- Right-click a curve › Dimension It starts the same way.
- The geometry tools planned for 0.10.16 move to 0.10.17.

## 0.10.15 — 2026-11-28

Datum Mesh under its own name throughout.

- The geometry engine behind sketching and 3D modelling is now kept and named as part of Datum Mesh (`geometry/`): its parts, files, messages and folders carry Datum names, and its B-rep kernel is kept in the repository instead of being fetched from elsewhere. The engine is adapted from open-source code; the credit is kept in the licence and notice files, as those licences require.
- STEP files exported from Datum Mesh name Datum Mesh as the program that wrote them.
- Files saved by earlier versions open as before.
- A check in the tests keeps the old names out of everything but the credit files.
- The geometry tools planned for 0.10.15 move to 0.10.16.

## 0.10.14 — 2026-11-28

Nothing lost silently: a new mesh keeps what it cannot place, each solid keeps its material, and the modes say how well they settled.

**3D solids meshed again**
- After the design changes and the solids are meshed again, supports, loads, contacts and finer mesh sizes follow their faces by name. One whose face is gone is no longer taken off: it is kept under **Needs repair** in the tree, named with the face it was on. Its card offers **Put on a Face** (then click the face) or Delete. Nothing is solved while something waits for repair, and the message says which items and which faces.
- If a face of that name comes back (the change is undone in the design), what waited on it goes back by itself.

**Materials**
- Each modelled solid can have its own material: right-click the solid (in the tree or the view) › Material. It is kept by the solid's name when the solids are meshed again, and a material in use by a solid is not deleted.

**Vibration and buckling**
- Each mode shows its residual, ‖Kφ − λMφ‖ / ‖Kφ‖ (how well it satisfies its equation), and the results say how many iterations the solve took. A solve that reaches its iteration limit, or a mode with a poor residual, now says so instead of returning quietly.

**Verification**
- Benchmark 44: steel and aluminium bars bonded end to end, each solid its own material, pulled: the end moves pL₁/E₁ + pL₂/E₂ (exact), the same with the solids numbered the other way.
- Benchmark 45: 1 MPa on a 100 × 100 mm face sums to 10 kN, the reactions to 10 kN back, with the load's moment about the origin (exact).
- The saved verification record is brought up to date (docs/verification/0.10.14.md), with the commit and platform it ran on.

## 0.10.13 — 2026-11-28

One sketcher everywhere: 2D parts and 2D frames are drawn with the same sketcher as 3D solids.

**2D parts**
- Geometry › Sketch the Outline opens the sketcher over the 2D view, with its panel, dimensions, constraints and sizes typed as you draw. Finish Sketch makes its closed regions the part: outlines become shapes, the loops inside them holes, and arcs stay arcs.
- Supports, loads and finer mesh sizes follow the edges they were on (an edge made longer or shorter keeps them). Any whose edge is gone is taken off and named in a message, so you can put it back; Undo brings the old outline back. One step to undo.
- Sketch the Outline again reopens the same sketch, with its dimensions and constraints, as long as the part is as the sketch left it; otherwise the sketch is drawn afresh from the part.
- The older drawing tools stay, and older files open as before.

**2D frames**
- Geometry › Sketch Members draws the frame with the sketcher (it opens about 12 m across); Finish Sketch makes the lines members, beams or truss bars, joined where they meet.

**Also**
- While sketching, Ctrl+A selects every curve of the sketch, and the model's own card stays out of the way.
- Coordinates that come from the sketcher are rounded to the nanometre (no 1e-16 m nodes).

## 0.10.12 — 2026-11-28

Editing that behaves: drag what you drew, select with a box, right-click for what applies, see what Trim cuts, and Extrude as one clean step.

**Sketching**
- Drag a point or a curve with Select: the sketch moves as its constraints allow, live; the drag is one step to undo.
- Drag on empty sheet to select everything inside a box (Shift adds to the selection).
- Right-click a curve: Make Construction (or back), Dimension It, Delete, and each constraint on it to remove. Right-click a dimension: change it, make it a reference or driving, move its value back, delete it.
- Trim shows in red the piece it will cut before you click.
- The sketch panel explains the colours: blue free to move, black fixed, red cannot be met.
- The ribbon no longer changes when something is selected: Rectangular pattern asks its rows, columns and spacings in a small dialog.
- Curves are easier to pick (8 pixels either side).
- While a sketch is open, Ctrl+Z and Ctrl+Y undo and redo the sketch's own changes, and Delete only removes what is selected in the sketch.

**Extrude and Revolve**
- Finish Sketch only finishes: no solid is made by itself. The finished sketch is selected, and Extrude and Revolve use the sketch selected in the tree (or the last one).
- The Extrude panel is one step: OK keeps the solid as a single step of the history (one Undo takes it back whole); Cancel takes back the extrusion and every change the panel made. The distance may be a parameter or an expression (plate_thickness, W / 2); the engine checks it and says when it cannot use it.

## 0.10.11 — 2026-11-28

Sketching that feels right: dimensions you can see and change, constraints you can see and remove, sizes typed as you draw, and a sketch panel.

**Sketching**
- Dimensions are drawn as dimensions: extension lines, arrows and the value. Double-click a value to change it (a number, or a parameter such as W / 2); drag a value to move it. A reference size, which only measures, is shown in brackets.
- Constraint icons sit beside what they tie (H level, V upright, M midpoint, parallel, perpendicular, equal, tangent…). Point at one and the curves it ties light up; click it to select it and press Delete to remove it. One that cannot be met with the others is shown in red.
- Sizes typed while drawing: after the first click of a rectangle, circle, line or polygon, boxes follow the pointer for its width and height, diameter, length and angle, or radius. Tab between them, Enter to place; each size typed is kept as a dimension.
- Lines drawn nearly level or upright show H or V with a guide and are held so; ends that meet are joined.
- The sketch panel on the right: how defined the sketch is (sizes and positions still free, Fully defined in green, Over-defined in red), Normal or Construction lines, what the sheet shows (dimensions, constraints, points), snap to the grid, constraints added as you draw, what is selected (a dimension can be made a reference or driving again), Look At, Finish Sketch and Cancel.

**Planes and hints**
- A click on a plane at the origin no longer starts a sketch by itself: a short menu offers New Sketch, Look At and Plane at an Offset.
- Hint cards close with ×, or for good with Don't show again; Help › Show Hints Again brings them back. The 3D hint sits in the top corner, out of the way of the planes.

**Behind the scenes**
- Faster checks; releases carry a build-provenance attestation.
- The sketch sheet loads with the 3D view, so the window starts a little lighter.

## 0.10.10 — 2026-11-11

Rubber and large movements in 2D parts, with pressure that turns with the surface.

- Large deformation of axisymmetric and plane-strain parts: Solve › Steps › Large deformation (rubber, in increments). Neo-Hookean rubber, total Lagrangian, followed through large movements by the same Newton solver as frames and solids; drawn true to size and played increment by increment.
- Pressure turns with the surface in these steps: normal to the deformed edge, over its deformed length and, round an axis, its deformed radius (a follower load, with its own stiffness).
- Elements that do not lock as rubber nears incompressibility (each element's mean volume change), with consistent edge loads round an axis: a uniform stretch comes out exact.
- File › Examples › Rubber pipe blown up: a thick rubber pipe inflated until its bore is half as wide again.
- Fixed: Help's topic on crushing showed its 0.10.7 paragraph in its title.

**Verification**
- Benchmark 43: a rubber strip pulled to 1.8 times its length in plane strain and a rubber tube pulled to 1.6 times about its axis (both exact, within 1e-15), and a thick rubber cylinder blown up by pressure following its bore against the incompressible solution (Rivlin 1949; within 0.2 %), with its balance on the deformed shape.

## 0.10.9 — 2026-11-10

A fix to 0.10.8's solver.

- Fixed: 0.10.8's line search acted on every Newton iteration and slowed large-rotation frames (the curved cantilever bent out of its plane took 81 increments instead of 11; the answers were right). Plain Newton now runs first, as before; an increment that will not settle is tried again with the line search before it is cut.

## 0.10.8 — 2026-11-09

A steadier nonlinear solver and a lighter start.

- Newton's method with a line search: a correction that would leave more force out of balance than before is halved until it helps, so large-deflection steps of frames are cut back less often and a member is not folded through by one wild correction. Near the answer the whole correction is kept, so convergence stays quadratic (benchmark 41).
- The window starts a little lighter: Help › Verification and Help › Command Line are loaded when first opened.

## 0.10.7 — 2026-11-09

Progressive folding: a tube crushed between two platens folds over and over, each fold pressing on the last, with the force rising and falling as each new fold forms.

**Crushing in time**
- Axisymmetric and plane-strain parts can be crushed in time: Loads › Move an Edge (how far the platen travels) and Solve › Steps › Add a crushing step (in time).
- Our own explicit solver for them: large deformation, yielding (J2 plasticity at finite strain), the folds pressing on each other and on the platens (frictionless contact), stepped in time by central differences. Quadrilaterals with the pressure taken once at each element's centre, so yielding does not lock them; a grid of even elements over a rectangular section.
- Mass scaling, said in the messages: the time step you set is made stable by scaling the density, and elements squashed in the folds get the mass they need to stay stable; the kinetic energy is reported against the work done.
- File › Examples › Tube crushed into folds: an aluminium tube (mean radius 20 mm, wall 2 mm) crushed 50 mm; it folds three times in about half a minute. Play it in Animate; Results › Load–Deflection shows the first peak (the squash load) and the mean force after it.

**Verification**
- Benchmark 42: a ring squashed 20 % between frictionless platens (exact: σy A₀ L₀/L, within 0.03 %), the tube's first peak against the squash load (within 3 %), and its mean crushing force against the theory of axisymmetric folding (Abramowicz and Jones 1984; within 11 % on a 30 mm crush, 1 % on the example's 50 mm).

## 0.10.6 — 2026-11-09

Proving it: the verification report says what failed and what is not yet verified, and new checks prove the nonlinear solvers converge as Newton's method promises and give the same answers on any number of threads.

**Verification**
- Help › Verification, the dated record and `datum-mesh-cli verify` now say what failed (none) and list what is not yet verified, with what was measured: the mesh convergence rates of tetrahedra (4-node ones are stiff in bending; use 10-node ones, the default), plates joined to beams, tension-only members in 3D frames, and the meshing of modelled solids by Gmsh.
- Benchmark 41, proofs: the frames' tangent stiffness equals the derivative of their internal forces (2D and 3D, within 1e-9); Newton's order of convergence measured on yielding (2.0), rubber (2.3) and a solid bent far (1.7, rounding stops the last iterations); a solid solved on one thread and on four gives the same movements to the last digit.

## 0.10.5 — 2026-11-09

Driving it: the animation player moves to a panel at the side and plays every time, and Datum Mesh runs without its window, from a command line or an AI agent.

**Animation**
- The player is a panel at the right of the view, not a bar over the drawing: play, back to the start, the slider, the speed and looping, with × to close it (Animate › Animation Panel brings it back).
- Fixed: Play on the ribbon often did nothing just after a solve (the panel, arriving, undid it); Play at the end with Loop off stopped at once instead of starting again.

**Command line and AI agents**
- datum-mesh-cli, installed beside the program: make, open, edit, solve and check models with the same engine and the same edits as the window, answering in JSON; scripts of commands; the verification benchmarks.
- An MCP server (datum-mesh-cli mcp) so AI agents drive the same commands; Help › Command Line shows where it is and the line to connect an agent.
- Not yet from the command line: meshing solids made with the modelling tools, and pictures of results.

## 0.10.4 — 2026-11-09

Design foundations, from mechanics formulas: the real beams and columns of a frame, what they carry along their length, and checks that show their working. Not a design code: every factor is yours, and the report says what is not checked.

**Design members**
- Form a design member from members end to end in a straight line (Geometry › Form Design Member); it is found again after splitting or adding nodes, and members that bend, branch, leave a gap or differ are refused with the reason.
- Its card: the chain of members, restraints typed in (distance from the start; holds sideways, twisting or both) and the segments between them; Dissolve undoes it. A broken design member or a restraint off its length shows in the model check.
- The whole section table in Materials › Sections: area, second moments, elastic and plastic moduli, radii of gyration and torsion constant, both ways.

**Results › Design Members**
- Mechanics Checks: stress |N|/A + |M|/Z against the yield strength; the largest compression against the Euler load π²EI/(KL)² both ways (the weak way over the longest length between sideways restraints); deflection from the line between the member's moved ends against span over your ratio. Each combination is solved on its own, so N and M always come from one combination at one place.
- Statuses in words: pass, fail, not checked (and why), missing data (a yield strength, say); click a member for each check's formula and values; a list of what is never checked (lateral–torsional buckling, shear, local buckling, interaction, torsion, connections, any standard).
- Storey Drift: each storey's movement against the one below over its height, against your limit.
- Values Along: axial force, shear, moment and deflection at any distance along a design member, both sides of a point load or joint.

**Verification**
- Benchmark 40 (6 rows): the shear jump under a point load, PL/4 and PL/8 between nodes, 5wL⁴/384EI from the chord with a support sunk 20 mm, N/N_cr with a brace, and the drift of a cantilever column. All pass.

## 0.10.3 — 2026-11-08

Model care and frames: the user's specifications turned into tools, every piece shown and approved before this release. Calculations stay on open, published formulas; no design code's numbers are built in.

**Starting and modelling**
- Four starting points: 2D frame, 3D frame, 2D part (Stress or Heat) and 3D solid.
- The origin (point, axes and planes) in the tree, with show/hide eyes on it, on sketches and on bodies.
- Each way of drawing a shape has its own icon in the ▾ menus; the view cube is light and see-through, and its edges and corners pick the views between faces (a corner is isometric).
- The workflow bar: a done step has a light green ground; a Tools group with Parts, Library, Python (planned) and Options.
- Standard parts: metric hexagon bolts, nuts, plain washers and dowel pins, by click or drag onto the view.

**Frames**
- Point loads and loads over part of a member, even or tapering, along the member or per length of its projection; the shear drops straight down under a point load.
- Split, reverse and merge members, and merge nodes closer than a tolerance; loads, hinges and offsets go with them.
- Member orientation in 3D: an angle, or the section's depth facing a point or a direction, with each member's local axes drawn.
- A model check in the panel under the view: loose and nearly meeting nodes, overlapping members, pieces nothing holds, very short members; a row selects what it is about.
- Tables: loads (case, place, kind, direction, values) and assignments (kind, section, material, hinges, rigid ends, roll), typed into in place.
- Combinations by rule: cases marked permanent, variable or left out with their ψ factors, and your own γ factors; strength with each variable case leading, service and long-term, previewed before they are made.

**Solving and checking**
- Mesh statistics: elements, sizes, how many are good, fair, poor or bad, and the worst ones with where they are.
- Solver settings for frames' large-deflection steps: tolerance, iterations, smallest and most increments, growth.
- Status badges in words, kept apart: the model, the solve and the balance; none claims a design check.
- Things that must never be confused have their own icons (releases and pins, rigid links and members, uniform and gradient temperature, each kind of analysis step).
- Every planned feature shows on its ribbon tab, dimmed, with the release that brings it.

**Fixed**
- A 2D frame loaded only inside its members said it had no loads, and its balance check was skipped.
- A frame free to spin could be answered with huge movements when rounding hid the mechanism; it now says it can move without resistance.

**Verification**
- Benchmark 38: point and part-length member loads (16 rows); benchmark 39: an axial bar, a fixed–fixed beam with a sinking end, a force on an arm, a round shaft in torsion, CQC with close and far modes and a tube's volume (15 rows). All pass.

## 0.10.2 — 2026-11-08

The window brought to the approved mock-ups, screen by screen, and the first tables and managers.

**The look of the mock-ups**
- The tree: one dense tree of rows with icons, no numbered step circles; counts as plain grey numbers on the right; the ? and + only on the row under the pointer; wider to start with.
- The title bar: the app's name by its mark, New and Open, and in the middle the file with what it is (its analysis, linear or nonlinear, its units).
- Results in 3D on a dark ground with a faint grid; a finished solve opens the tree's Results tab.
- The Results tab is a tree: what was solved at its head; each result with its largest value (a frame's diagrams, deflection, reactions and utilisation; a 3D frame's colour-by results; a part's or solid's contours), a click showing it in the view; Checks (equilibrium, the smallest safety factor); Graphs and tables.
- The results legend is a dark card in the view: the result at its head, the colour bands running up its side with their values, the deformed shape, the cut and the balance check below; ▾ folds it to one line.
- The pop-up card is a property sheet: a label and its value on one line, small section heads, Delete at the foot.
- The bar above the view keeps only what works (the case, the materials, the steps, a frame's snap, shading, fit and zoom, planned features, units); the dimmed controls are gone from it, each still on its tab's Coming menu.
- The workflow bar has Python (planned) and Options at its foot.

**Tables and managers**
- A frame's nodes and members in tables in the bottom panel (Geometry › Nodes & Members): typed into as a sheet is, picked with the view, every change undoable.
- Paste from a sheet: rows of x, y (z) become nodes, rows of x, y to x, y members with their nodes, rows of two node numbers members between them; headings and rows not understood are left out and said in Messages.
- The material manager: a search over the materials, General, Elastic, Yielding and Heat tabs (Damage and Rate planned), and the stress–strain curve the solver uses beside them.
- The step manager: the starting state, then each step numbered with its status; every cell typed into in place.
- A time history: the bar above the view says when the results are, what drove it and its damping; the bottom panel opens Graphs, the movement against time beside the record as given.

**Size**
- The help cards' words load just after the window opens: startup code 482 to 453 kB. The whole window's budget is 1.8 MB (was 1.6 MB).

## 0.10.1 — 2026-11-07

Every module has its place: the tabs and the bar above the view of the approved mock-ups, and the whole map of features still to come, now over a hundred.

**New tabs**
- Assembly (3D solids): New Part, Move or Copy, Turn or Pattern, and what the assembly is made of; coming: repeating a part, checking overlaps, an exploded view, placing one part against another.
- Interactions (3D solids): Contact (two solids pressing and sliding with friction); coming: tie, coupling, rigid body, connectors, finding contact pairs by themselves, self-contact, friction by pair of materials.
- Animate (every model but heat): Play, To the Start, Loop, Speed, the player bar and the deformed shape.

**The bar above the view follows the tab**
- Materials: how many, and the Materials dialog; coming: colour by material or by section.
- Analysis: the steps and whether they are linear, and the Steps dialog; coming: show only the loads of a step.
- A frame's Geometry: snapping to the grid; coming: numbers, sections, releases and local axes drawn, snapping to nodes and midpoints.
- A 3D frame's results: coming: plate results on the top or bottom face.

**The whole map**
- 46 more planned features, each with its greyed dialog: paste from a sheet, node and member tables, splitting a member, portal frame, truss and building generators, rigid ends, sweep, loft, parameters, the material manager and assignments, rate dependence, creep, plate thickness by region, a loads table, inclined supports, water pressure, a force at a point away, seeds and element types, mesh statistics, the step manager, line search, damping, steady and random vibration, graphs of any result, results along a path, energies, storey drift, plate reinforcement, a report builder, video, your own units, templates and running many models.
- Every planned feature now carries the release of the agreed roadmap (0.10.2 tables and managers, 0.11 results tools, 0.12 materials, 0.13 setup, 0.14 harder analyses, 0.15 mesh, jobs and Python, 1.0 design checks); File › Roadmap lists them by release.
- The bottom panel shows Tables (0.10.2) beside Jobs and Python, dimmed.

## 0.10.0 — 2026-11-07

A new look, and the whole program laid out: every module has its place in the window, and the features still to come are already there, dimmed, with the release that brings them.

**The new look**
- A new accent, Petrol, through the whole window, light and dark; loads stay red so they stand out from it.
- A new mark: a tetrahedron, the element the solver uses, in the family tile. The Windows icons are made from it.

**The window**
- A ribbon tab for every module: Geometry, Materials, Loads & BCs (Temperatures & Heat for heat), Mesh (not for frames, which need none), Analysis, Results, View, Tools and Help.
- A bar above the view with what you change most: the load case, what a click picks, how the model is drawn, fit and zoom, and the units. The "Planned features" switch is there too.
- A narrow strip of the step's tools beside the tree.
- The tree has Model and Results tabs; step 6 shows the results there. A filter box at the top leaves only the rows that match.
- The bottom panel shows the Jobs and Python tabs that are coming, dimmed.

**The whole map (planned features)**
- About 60 planned features have their place: on their ribbon tab (under one "Coming" button), in their step of the tree, and in File › Roadmap by release.
- Clicked, a planned feature opens the dialog it will have, every field shown and greyed, with the release that brings it; nothing in it can run.
- View › Show planned features (or the switch above the view) hides them all; it is on to start with.

**File**
- Home: five blank models in a row (heat added), Examples and Roadmap as wide links, and recent models as rows.
- Examples in folders by kind (frames, 3D frames, parts and heat, 3D solids and assemblies, nonlinear, dynamics, verification), with a search across them all.

**Not in this release**
- The tube-crush example's first increment still does not settle; it moves to 0.11.
- Every module's own screens, greyed where not built yet, come in 0.10.1.

## 0.9.1 — 2026-11-07

A window laid out for the work: the steps down the left, the whole middle for the model, a card that pops up when you pick something, and a terminal along the bottom that follows every solve.

**Layout**
- The workflow bar at the far left: Geometry, Materials, Loads, Mesh, Solve, Results, each ticked when done (Mesh is greyed for frames, which need none). Click one and its tools open in the ribbon and the tree goes to it.
- The properties card pops up over the view when you pick something (a member, a load, a face, a feature) and closes with × or Esc, so the model has the whole width. The model's own settings open from its name at the top of the tree; step 6 opens the results card.
- The results card: what was solved, the balance check, each result's smallest and largest value (click one to show it), the smallest safety factor, and the way to the tables, graphs and report.
- The steps panel and the card widen by dragging their edge, and keep their width.
- The old side bar (Model, Mesh, Results, Report) is gone; the tables and the report have a bar with the way back to the model.

**The terminal (bottom panel)**
- Messages: everything the window tells you is kept with its time: each edit (added, changed, deleted, moved), each model opened, each solve started, finished, stopped or failed, every warning and error. Pop-up notes no longer vanish for good.
- Solver monitor: the solve as it runs: the load increment and the iteration, the load reached, how far from balance each iteration is (with a graph), the increments cut back and why, the time reached in an impact, how long it has taken and about how long is left. It opens by itself when a solve takes more than a second.
- Stop ends a solve at its next increment or time step, keeping what it reached, as a collapse does.
- Log: the same as plain lines, to copy.
- The engine reports its own progress (`progress.rs`), from the frame path follower, plasticity of parts and solids, large deformation, contact, impact and time history; the window only shows it.

**Fixes**
- The Mesh view of a 3D solid opened the flat drawing sheet and said there was nothing to mesh; it now draws the elements on the solid in 3D (Mesh › Show Elements).
- Opening a modelled example meshes it with Gmsh off the window's thread: the window no longer freezes for the ten seconds that takes, and says what it is doing.
- Pop-up notes sit above the bottom panel.

**Found with the monitor, not fixed yet**
- The tube-crush example's first increment does not settle (the force out of balance stays near the load for over 100 iterations, cut back five times): why that solve takes minutes. Next.

## 0.9.0 — 2026-11-07

Impact: fast events in a meshed solid, stepped in time.

**Explicit dynamics**
- Solve › Analysis › Impact (explicit dynamics), for meshed solids (modelled or imported): a load put on suddenly (or following a factor against time), or a solid that starts moving, stepped through time by central differences with lumped masses. The time step is found from the mesh's highest frequency and kept at 90 % of the stable limit; set how long to follow it in Solve › Steps (milliseconds: waves cross steel at about 5 km/s).
- Supports & Loads › Velocity: the whole solid (or one face, ▾) starts moving: a bar hitting a wall, a part dropped onto a fixed face.
- The player shows the solid moving in time; the stresses shown are at the moment it moves most, with the balance of loads, inertia forces and reactions then. Results › In Time graphs the largest movement and the energy moving, stored and together.
- New benchmark 37: a bar hit by a sudden end load (the end moves out to twice the static movement at 2L/c, within 1 % and 2 %; the energy kept within 0.1 %), and a block in free flight (exact).
- Our own solver (Bathe §9.2; lumped masses by HRZ), no outside code.
- In the real app a 200 mm steel bar hitting a wall at 10 m/s: the free end moved 0.375 mm (1D theory, 0.40 mm), the stress about ρcv ≈ 400 MPa, the energy kept to 100 %.

**Fixes**
- Switching a step to Impact gives it an impact's own time (1 ms, the stable step) instead of 2 s, which would take millions of steps.

**Not yet**
- Contact, yielding and large movements in time (crash): explicit steps are elastic and small-strain for now.

## 0.8.0 — 2026-11-07

Contact: solids that touch can press on each other and slide, held back by friction.

**Contact between solids**
- Supports & Loads › Contact: pick two solids that touch and a friction coefficient. They are meshed apart (before, touching solids were always joined) and every pair of faces where they meet gets a contact, listed under Contacts in the tree; the Inspector sets the friction and which face is kept out of which.
- Where the faces press they push each other apart; where they would pull they part; along each other they hold until the friction reaches μ times the pressing force, then slide (Coulomb). A solid held only by friction stays held; one held only by frictionless contact is reported as free.
- Results › Contact pressure, and a Contact table under Tables (the force through each contact, its friction, how many nodes touch and slide, the largest pressure and overlap).
- Our own solver: node to surface with a penalty (the faces may overlap by about a thousandth of the movement), friction as a return mapping, found by solving again until which nodes touch and slide stops changing.
- New benchmark 36: a block pressed onto another through meshes that do not match (the force through the contact exact, the stress in both within 2 %), a block dragged over another (friction μN within 0.2 %), and one pushed by less than μN (it holds; the friction is the push).
- Help › Contact between solids.

**Not yet**
- Contact is solved in one linear step: not yet with yielding, large movements or crushing (the folds of a crushed tube pressing on each other), nor bolt pretension; those come with the next steps.

## 0.7.7 — 2026-11-07

Loads off the part, a finer mesh where it matters, and more ways to read the results.

**Remote force**
- Supports & Loads › Remote Force: a force and a moment acting at a point off the face (a pin, a shaft's coupling, a load on a bracket's arm), carried onto the face you click. The face takes the force, and the moment the force makes from that point, spread as a traction that varies linearly over it, so it stays free to deform. It starts at the face's centre; move its point in the Inspector. It is drawn as an arrow at the point with a line to the face.
- New benchmark 35: a cantilever loaded through a remote force half a metre beyond its tip (deflection within 1 % of beam theory, bending stress within 2 %), and a square bar twisted by a remote moment (twist within 3 % of Saint-Venant torsion), each in equilibrium.

**Mesh**
- Mesh › Finer Near a Face: click a face and the solids are meshed again with elements a quarter of the size near it, growing back over a few elements; click it again to take it off. Its size is in the tree under Mesh, and it follows the face when the solids change.

**Results**
- Results › Along a Line: the result shown, graphed along a straight line through the solid (from one side to the other through its middle to start; type the ends).
- The section view under the results is labelled X, Y and Z as the view shows them (Z up).
- The report of a modelled solid names its solids and features, and says how it was meshed (it called the tetrahedra wedges before).

## 0.7.6 — 2026-11-07

More modelling, files in and out, and buildings laid out by level.

**Modelling**
- Sweep: a closed profile carried along a path drawn in another sketch, with an optional twist and a scale at the end (pipes, rails, springs).
- Loft: a solid through closed sections on different planes (a square base to a round top).
- Draft: click a side face to slope it by the draft angle, as a moulded or cast part needs.
- Split: a solid cut in two by a plane square to X, Y or Z; the pieces are meshed joined.
- Measure: click a face or an edge for its area, length, diameter or radius; click a second for the distance and angle between them. Mass lists each solid's volume, area, centre of mass and mass from its material.
- New Sketch ▾ lists the planes you have made (Offset Plane, Levels).

**Files**
- Import › STEP brings in the solids of a STEP file from another CAD program, ready to mesh and analyse (mesh files and DXF sections are under its ▾).
- Export saves the solids as a STEP file or an STL surface.

**Buildings**
- Levels: a plane at each floor and a grid of column lines on the ground, from storey height and bay sizes. New Sketch ▾ › On Level 1 draws that floor's beams at its height; the grid is dashed and never becomes members.
- Closed Shapes become Plates: a rectangle, polygon or circle drawn on its own becomes a slab or wall (0.2 m thick to start), not four beams round it.

**Ribbon**
- The Geometry ribbon fits again: Sweep and Loft, Draft and Split, and Parameters beside Offset Plane take small buttons; Sizes shows only when a tool has a size.

## 0.7.5 — 2026-11-07

3D frames drawn as they will be built, and solids made in one go.

**Frames drawn with their sections**
- Each member of a 3D frame is drawn as its section (I, channel, angle, box, tube, rectangle, circle) swept along it, turned as the solver turns it, so you can see which way up each member is. View › Section shapes turns it off.

**Primitives and Combine**
- Box, Cylinder, Cone and Sphere (Geometry › Primitives) are made in one go from a point and their sizes, and land in the history like any feature.
- Combine joins solids into one, cuts some out of another, or keeps only what they share.

**More sketch shapes**
- A rectangle with rounded corners (the radius beside the button), an ellipse (centre, end of the long axis, a point across) and a spline through the points you click (double-click or Enter on the last one).

## 0.7.4 — 2026-11-07

Frames drawn with the sketch tools, every example's animation checked, and heat on the modelled solids.

**3D frames drawn with the sketch tools**
- New Sketch on a 3D frame works as it does for a part: click a plane (the view turns to it), draw lines and arcs, size them with dimensions and constraints. Finish Sketch makes every line a beam (or a truss bar: Lines become Truss Bars), joined where they meet. Sketch on the next plane for the next frame.
- The plane sketch of before (members and plates drawn one by one) is still there as Members & Plates.
- The sketch starts at the scale of a building (about 10 m across).

**Planes the right way up**
- Sketching on the front or side plane now looks at it from the front (or the right) with Z up the screen: before, a shape drawn upward on the front plane ended up below the floor.

**Animations**
- Every example was solved and its animation checked against what the window draws (a new test runs them all). The two earthquake examples played their peak values as if they grew with a load: a response spectrum is not played now; its modes are (Results › Modes).

**Heat on the modelled solids**
- New example, Heat sink, modelled: five fins made from one sketch, the base at 80 °C and air at 20 °C on the rest. It solves with heat in balancing heat out.

## 0.7.3 — 2026-11-07

The solids you model can now be analysed: meshed, held, loaded and solved.

**Analysis of the modelled solids**
- Go to Supports & Loads (or Mesh, or press Solve) and the solids are meshed by themselves into 10-node tetrahedra by Gmsh, which is now installed with Datum Mesh. The bar over the view says how many elements and nodes.
- Click a face to hold it (Fixed, Pinned, Roller, Symmetry, Held directions) or to load it (Force, Pressure, Face force). A force on a face is shared over the face.
- Faces are named after the step that made them: "Body1: Extrude1 top", "Extrude1 side 3". Supports and loads stay on their faces when you change the design: it is meshed again before the next solve.
- Results as for any solid: von Mises, principal stress, displacement and safety factor in colour on the deformed shape, the cut plane, the probe, the player and the equilibrium check.
- Step 1 shows the solids as modelled; the later steps show the mesh. Mesh › Element Size sets the size; Mesh › Show Elements draws them.

**Crushing and collapse** (brought forward from 0.7.4)
- A new step, Crushing and collapse: yielding with large movements, so a part can be followed past its peak load as it folds. Supports & Loads › Move a Face pushes a face by a set amount, like a crusher's platen; Results › Load–Deflection then draws the force on it against its movement.
- New example, Tube crushed until it collapses: an aluminium tube pushed down 6 mm. The force peaks at its squash load σy A (57.3 kN) and falls as the wall folds.

**Examples modelled with the new tools**
- A bracket with a hole, a stepped shaft (revolved), the crushed tube, and a steel strip's natural frequencies. Each opens with its history, mesh, supports, loads and steps, ready to solve.

**No more 3D / Section switch**
- The view is always 3D. Solids made the older way (a section extruded or turned) have Edit Section to change their outline, and Finish Editing to come back.

**Fixes**
- The File page's Roadmap icon is the same colour as the others.

**How it is built**
- Gmsh (GPL) is installed beside Datum Mesh in its own folder and run as a separate program; Datum Mesh writes the solids out for it and reads back the mesh it makes. Checked: a steel cantilever modelled, meshed and solved agrees with beam theory to within 4 %.
- Crushing: total Lagrangian with small strains and large rotations (Bathe, *Finite Element Procedures* §6.6), von Mises yielding with the consistent tangent (Simo and Hughes). New benchmark 34: a cantilever bent far against the elastica (within 1 %), and a bar pulled past yield by its end face against the exact force (within 0.01 %).

**Not yet**
- Folds pressing on each other need contact (0.8): the tube is crushed 6 mm, not flat. Natural frequencies and heat work on the modelled solids (the strip example); buckling of solids and more examples come in 0.7.4. Finer mesh near chosen faces comes with the interactions in 0.7.7.

## 0.7.2 — 2026-11-06

Modelling that feels right: a history you can edit, sketching on any plane with the view turning to it, a grid that follows the zoom, and no leftovers of the old section view.

**History**
- The tree lists every feature in order (Sketch1, Extrude1, Hole1…), and a timeline under the 3D view shows the same, with buttons to step back and forth.
- Right-click a feature: Edit Feature (its sizes, changed in place), Edit Sketch, Rename (F2), Suppress, Roll Back Here, Roll to the End, Delete (Del). Double-click edits. Right-click a solid, in the tree or the 3D view: Sketch on a face of it, Rename, Delete.
- The browser's own right-click menu never shows any more.
- A feature picked in the history shows in the inspector, with Edit, Suppress and Delete.

**Sketching on a plane**
- New Sketch asks for a plane: click one of the three planes at the origin, or a flat face of a solid, or choose Floor, Front or Side.
- The view turns smoothly to face the plane, and you draw on it over the 3D view. Finish Sketch turns the view back to 3D, framing what was drawn.
- A closed shape finished goes straight on to Extrude: the solid is made at once, and the Extrude panel changes it as you type the distance, press − and +, or turn the mouse wheel over it; Out, In or Both ways; OK keeps it, Cancel takes it away.

**Grid**
- The floor grid has big squares with small squares inside, sized to how close you are looking and centred under the view. The sketch sheet uses the same rule.

**Solids**
- A solid made with the modelling tools has no 3D/Section bar and no section, thickness or sweep settings: those belonged to the old extruded-section solids, which keep them.

**Not yet**
- Supports, loads, meshing and solving on the new solids come in 0.7.3, laid out as the usual analysis steps.

## 0.7.1 — 2026-11-06

The Datum window again, laid out in numbered steps, with full sketching and 3D modelling.

**Steps**
- The tree on the left is laid out in the order a model is made: 1 Geometry, 2 Properties, 3 Supports & Loads, 4 Mesh, 5 Analysis, 6 Results. Each step shows ✓ when it is done or says what it still needs; click it and the ribbon shows that step's tools.
- New Properties step: materials (with Assign to the selection) and sections.

**Sketching** (Geometry › New Sketch, on the floor, front or side plane, on a face of a solid, or on an offset plane)
- Create: line; arc by 3 points or by centre and ends; circle by centre and radius, 2 points or 3 points; rectangle by 2 corners, centre and corner, or 3 points; polygon inside or around a circle or by one side, any number of sides; slot centre to centre or overall. Each shape's ▾ lists its ways; the way last used stays on the button. Construction lines (dashed guides).
- Modify: trim, extend, offset, fillet, chamfer. Pattern: mirror, circular, rectangular.
- Constrain: dimensions typed on the drawing (lengths, diameters, radii, distances and angles, or named parameters such as W / 2); coincident, tangent, parallel, perpendicular, equal, concentric, collinear, midpoint, symmetry, horizontal or vertical, fix. Free curves are drawn blue, fully defined ones black.
- Sketch report, parameters, snapping to the grid and to ends, a preview of each shape as it is placed.

**3D modelling**
- Create: extrude (out, in or both ways), revolve, hole (through or to a depth). Shapes drawn inside a closed shape become holes.
- Modify: fillet and chamfer (click an edge), shell and press pull (click a face).
- Arrange: move, turn or copy; mirror; pattern in rows and columns or round an axis. Construct: offset plane.
- The sketches and solids are kept in the .dmesh file, with autosave and recovery.

**How it is built**
- Sketching and solids come from an open-source geometry engine (MIT or Apache-2.0, credited in NOTICE), working behind the Datum window; nothing of its own window is used.

**Not yet**
- Supports, loads, meshing and solving on these new solids come in 0.7.2 (the solids of 0.6 and the frames still analyse as before).

## 0.7.0 — 2026-11-05

**Withdrawn on 2026-11-06.** This release was the open CAD program it was built on, renamed, rather than a Datum app; it is no longer offered. 0.7.1 brings the Datum window back, laid out in numbered steps, with the CAD program's geometry engine working behind it.

A new start: Datum Mesh is now a full 3D modeller with the analysis laid out in steps.

**A new program**
- Datum Mesh is rebuilt on an open-source CAD program (MIT or Apache-2.0, credited in NOTICE), in the Datum look: the crimson accent and the Datum mark. It is quick and smooth, and it has a full set of modelling tools.
- Sketch tools with their variants:
  - line and arc chains;
  - circle by centre, by two points or by three points;
  - rectangle by two corners, by three points or by its centre;
  - polygon with any number of sides, drawn inside or outside a circle or by one edge;
  - slots.
  - Dimensions and constraints are typed, and the sketch is solved as you draw.
- 3D tools: extrude, revolve, sweep, loft, fillet, chamfer, shell, hole, patterns and mirror, with a history timeline you can edit. Parts can be joined into assemblies, and STEP files can be opened and saved.
- Design files are `.dmx`. Files from 0.6 and earlier (`.dmesh`) do not open in this version; 0.6.4 stays on the releases page for them.

**Simulation, step by step**
- The Simulation workspace (the workspace menu, top left) puts the analysis in order on one bar:
  1. **Material**: pick it from the library.
  2. **Supports & Loads**: click faces, then Fixed, Roller or Symmetry, or a force (kN, along X, Y, Z) or a pressure (MPa). Each set shows as a chip, and × removes it.
  3. **Mesh**: the element size (or automatic), then Mesh.
  4. **Solve**: says what is still missing, then solves.
  5. **Results**: von Mises stress or movement in colour bands, on the deformed shape, with a legend.
- The study is saved in the design and follows its faces by name.
- Parts are meshed into ten-node tetrahedra by Gmsh. Gmsh is installed beside the program and always runs as a separate program (GPL). The solve uses Datum Mesh's own verified engine and checks equilibrium every time.

**Not in 0.7.0 (they return in 0.7.x)**
- Frames, trusses and plane parts.
- Natural frequencies, buckling, heat, yielding, large deformation and time histories.
- The results player.
- The report.
- All of these remain in the engine and its 268 verification checks; the new window will reach them in the coming releases (docs/MEMORY.md, roadmap).

## 0.6.4 — 2026-11-04

Results that move: play any solved result.

**The player**
- A bar over the drawing of every solved result: Play and Pause, back to the start, a slider to any moment, the speed (0.25× to 4×) and Loop.
- A linear result grows from no load to the whole load: the shape, the colours and the diagrams in proportion, against the whole result's colour scale.
- A nonlinear result (yielding, large deformation, large deflection, past the limit) plays through its increments, the slider showing the load factor; its colours (von Mises stress) grow as it yields.
- A time history plays through its times, the slider showing the time.
- A natural frequency or buckling mode swings, at the speed set; the slider holds it at any point of its swing.

**Engine**
- Nonlinear solves and time histories keep up to 60 frames for playing: the movements of the drawn points (and von Mises stress for parts and solids) at each.

## 0.6.3 — 2026-11-03

Basic modelling: shape and arrange parts in 3D.

**Extrude**
- Finish Sketch on a new part opens the Extrude panel over the 3D view: extrude or revolve, the distance or the angle, and which way (out of the sketch, into it, or both ways evenly). A preview follows as you type; OK keeps it. Geometry › Extrude (or Extrude… in the Inspector) opens it again for the part selected. The Inspector also has Which way.

**Sketch on a face**
- New Sketch, then click a flat face of a part: the new part starts on that face and goes out of it. On a front or back face, Cut Through on the sketch bar cuts the sketch's outlines right through the part: a hole where an outline lies inside it, a notch where it runs across its edge.

**Features** (Geometry › Features)
- Hole: set Ø and click a part's front or back face; the hole goes right through.
- Fillet and Chamfer: set the size and click a part near an edge along its depth; that edge is rounded or bevelled all the way along.
- Cut: select a part and cut it right through another; its outlines become holes there.

**Arrange** (Geometry › Arrange)
- Move or Copy (a row of copies), Turn or Pattern (about an axis through a point; copies round it make a ring), Mirror (in a plane, as a copy or in place). Steps, points and axes are typed with Z up. Parts are picked by clicking them in 3D (Shift or Ctrl to add); the ones picked are tinted.

**Volume and mass**
- The Inspector gives each part's volume and mass, worked out exactly from its sketch (area × depth, or Pappus' theorem when turned).

**Verification**
- Benchmark 33: a reversed block, a plate cut through, drilled, rounded and notched, a ring and a torus turned, a mirror copy and a ring of copies; exact volumes and meshed volumes against hand formulas.

**Fixed**
- A selected part was let go of after every change.
- An automatic element size gave every part about 15 000 tetrahedra, so three small copies went over the node limit; the parts now share one budget by volume.
- When the parts cannot be meshed together, the 3D view shows their outlines (and the bar says why) instead of a misleading picture.
- A garbled file whose part's material was dropped would not open.
- The 3D frame's Repeat took its step in y-up axes; it is now X, Y, Z with Z up, as shown elsewhere.

## 0.6.2 — 2026-11-03

Sketch on a plane: drawing in 3D starts with a sketch, square to you, on a plane you pick.

**New Sketch**
- Geometry › New Sketch, then click one of the three squares at the origin (Front X-Z, Side Y-Z, Top X-Y) or a button on the bar. The view turns square to the plane and the sketch lies over the model, lined up with it, so what you draw sits where it goes in 3D.
- A Sketch tab opens with the drawing tools, and Finish Sketch and Cancel. Finish keeps what you drew; Cancel takes back every change made while sketching.
- The sketch bar names the plane, moves it along its normal (type the offset, or pick a plane that already has nodes), takes typed points (across, up, or @d-across, d-up from the last point), and turns the view: Turn the View looks round the model in 3D with the sketch kept open, starting from the sketch's side; Look At comes back square to it.
- A line nearly level or upright with the last point snaps level or upright. Sizes are typed, not solved: there are no sketch constraints to keep.

**3D solids**
- New Sketch makes a new part on the plane picked and opens its sketch with the Rectangle tool; Finish selects the part so its depth or revolve angle can be set in the Inspector; an empty sketch makes no part. Edit Sketch in the Inspector opens a part's sketch the same way.

**3D frames**
- Beams, truss bars, nodes and plates are drawn in a sketch on a plane too (the Sketch tab has Line (Beam), Truss Bar, Node and the plate tools). The Front/Side/Plan bar above the 3D view, Tab to turn the plane, and the 3D typed X, Y, Z point give way to the sketch.
- While sketching, the pointer and the status bar give coordinates with Z up.

## 0.6.1 — 2026-11-03

A cleaner start: examples in their own place, and 3D with Z up, a view cube and planes to draw on.

**Examples**
- File › Home shows the blank models to start from; the worked examples have their own page, File › Examples, under headings (frames and trusses, 3D frames, plane parts and heat, 3D solids and assemblies, nonlinear, dynamics), each from simple to harder. The Examples button on the Home tab lists them by heading too.

**3D, Z up**
- 3D models are shown with Z up, as CAD programs do: the floor is the X-Y plane. Coordinates, loads, supports, part placement and results are shown and typed that way. Files are unchanged, and plane frames and sections keep x across and y up.
- A view cube at the top right: click Front, Back, Left, Right, Top or Bottom to look from that side; the house goes back to the corner view. An axes key at the bottom left turns with the view.
- A floor grid that stays the same size as you draw and fades into the distance, with the axes at the origin.
- 3D models open in the 3D view. A blank 3D solid offers a new part; a blank 3D frame shows three small planes at the origin.

**Drawing 3D frames**
- Pick Beam, then a plane to draw on: one of the three squares at the origin (Front X-Z, Side Y-Z, Top X-Y), or the bar above the view. The view turns to face the plane, and still turns freely. The plane is drawn at a fixed size, faint, and the rest of the model stays in view.

## 0.6.0 — 2026-11-02

Parts and assembly: 3D models made of several parts.

**Parts**
- Geometry › New Part adds a part and opens its sketch. Draw its outline and holes with the usual tools, then extrude it by a depth or revolve it about its axis (a full turn for a ring, a tube or a shaft).
- Each part has its own material and element size, and is moved and turned into place in the Inspector. The tree lists the parts; 3D shows each in its own colour; Sketch shows the sketch of the part picked beside it.
- Parts that touch are tied together where they touch, so they act as one. Supports and loads go on a part's faces: click the face in 3D.
- Static stress, natural frequencies, heat and plasticity solve the whole assembly. Each part is meshed into tetrahedra on its own and the parts are joined.
- A new example: an aluminium tube standing between two steel plates, the first step towards crushing a tube.

**Fixed**
- Opening a saved 3D frame dropped every member running along z (depth), and the loads on them: a member's ends were compared by x and y only. Every example now opens exactly as it was saved, checked by a test.
- An empty 3D frame showed a large tilted grid off to one side: the floor and the work plane now cover the same space, and the plane stands on the floor.

**Trust**
- Help › Verification: 257 checks, all passing. New: benchmark 32, assemblies: a cantilever sketched, extruded and turned into place (within 0.8 % of beam theory), the same cantilever as two parts tied end to end (within 0.02 % of one part), a bar of steel and aluminium in series (exact to 2 × 10⁻⁶), a thick cylinder's wall revolved as a part (Lamé, 2 × 10⁻⁶), and heat through two parts of different conductivity (3 × 10⁻⁶).

## 0.5.9 — 2026-11-02

Easier to find your way, and 3D frames drawn in 3D.

**Draw 3D frames in the 3D view**
- Pick Beam, Truss or Node and click in the 3D view. Points snap to nodes, else to the grid on a work plane; each click goes on from the last point, and the plane moves through it.
- Tab turns the work plane (Front, Side, Plan) through the last point, so the next member can go off in any direction, along z too.
- Type a point and press Enter: x, y, z, or @dx, dy, dz from the last point. The point under the pointer shows its coordinates and the member's length. Esc stops at the last point.
- An empty 3D frame opens on a view of a few metres of space, ready to draw in. Front, Side and Plan still show one plane flat, for drawing many members on it.

**Icons coloured by meaning**
- Supports are green, loads red, heat orange, geometry and parts blue, the mesh teal, materials amber, solving green and results in their own colours, in the ribbon and the model tree alike.

**Public text**
- Product and file-format names are trademarks of their owners and are used only to describe file compatibility (README, NOTICE). The checks that keep commercial product names out of the app's text now cover its documents and the whole window.

## 0.5.8 — 2026-11-01

3D frames turn far.

**Large rotations in 3D frames**
- A large-deflection step on a 3D frame now follows large rotations in space: every beam is cut into pieces that turn as rigid bodies and bend a little on their own (corotational beams), so bending both ways, twist and their coupling are all taken in. Before, a 3D frame's large-deflection step was second order (P-delta) only.
- Past limit loads (arc length) works for 3D frames too, so snap-through shows in 3D as it does in plane frames.
- Results › Load–Deflection for 3D frames: the load against the movement in x, y or z of the node the step follows, or how far it has turned; the deflected shape is drawn true to size. Send to Datum Plot takes the curve.
- A new example, the curved cantilever bent out of its plane: a 45° bend pushed down at its tip, bending and twisting far.
- With plates in the model, a large-deflection step on a 3D frame stays second order (P-delta), as before.

**Trust**
- Help › Verification: 246 checks, all passing. New: benchmark 31, large rotations in 3D frames: a cantilever rolled a quarter turn about either axis (within 0.05 % of the elastica), a skew cantilever bent far by a load across it (within 0.1 %), a bar twisted 2 rad (exact), and the 45° bend of Bathe and Bolourchi (within 1.1 % of the published tip, whose sources differ by about 1 %). Lee's frame built in 3D snaps through at the plane frame's limit load.

## 0.5.7 — 2026-11-01

Imported meshes yield and stretch.

**Nonlinear steps on imported meshes**
- Solve › Steps on a mesh of tetrahedra: an **elastic-plastic** step (von Mises with hardening, up to collapse) or a **large-deformation** step (rubber, and parts that move far), as for swept 3D solids, with the plastic strain, the load–deflection curve and true-size drawing.
- The same solvers serve swept and imported solids: they now take any mesh's integration points, so each improvement reaches both.

**Trust**
- Help › Verification: 233 checks, all passing. New: benchmark 30, the earlier nonlinear answers on 10-node tetrahedra: the thick cylinder's collapse pressure (within 0.3 % of Hill), a bar hardening past yield (exact), a rubber bar stretched to twice its length (exact), and a cantilever bent far (within 0.12 % of the elastica). Benchmarks 26 and 27 give the same numbers as before to the last digit.

## 0.5.6 — 2026-11-01

Imported meshes vibrate and conduct heat.

**Natural frequencies of imported meshes**
- Solve › Natural Frequencies on a mesh of tetrahedra: the lowest frequencies and their mode shapes, with consistent masses (each material's density), shown swinging in 3D.

**Heat conduction in imported meshes**
- Set Analysis to 3D heat conduction (Inspector, nothing selected): fixed temperatures, heat flux and convection on the mesh's faces, heat made inside; temperatures, heat flux and the heat balance.
- New example: the pipe elbow carrying hot oil, cooled by air.

**Trust**
- Help › Verification: 226 checks, all passing. New: benchmark 29: a bar's stretching vibration (exact to 2e-8), a cantilever's bending vibration (within 0.3 % of beam theory, its two equal modes equal), a plate with heat made inside (exact), and radial conduction through a thick cylinder wall (temperature within 0.003 %, heat flow within 0.001 %).

**Fixes**
- The colour bar labelled a narrow range with the same number on every band (114.1 to 114.5 °C read 114): its labels now carry the digits that tell them apart.
- The model's name could be crowded out of the top of the tree by its analysis.

## 0.5.5 — 2026-11-01

Parts of any shape: tetrahedra and imported meshes.

**Import a mesh**
- Geometry › Import › **Mesh** (or File › New › 3D solid › From a mesh file): a tetrahedral mesh made in a mesher, as Gmsh `.msh` (ASCII, format 2.2 or 4.1) or `.inp` in the CalculiX input format (C3D4 and C3D10), in the length unit you choose.
- The outer surface is split into faces where it turns more than 35°, and the file's named surfaces (Gmsh physical surfaces, `*SURFACE` and `*NSET`) keep their names. The faces are listed in the tree and shown in 3D.
- Supports (fixed, pinned, roller, symmetry, held directions) and loads (pressure, face forces, gravity) go on faces: pick the tool, click a face. The mesh's material is chosen in the Inspector.
- Solved with our own 4-node and 10-node tetrahedra for static stress: contours, deformed shape, cutting plane, probe, reactions and the equilibrium check, as for every 3D solid.
- New example: a steel pipe elbow meshed in 10-node tetrahedra.

**Trust**
- Help › Verification: 219 checks, all passing. New: benchmark 28, tetrahedra: a bar pulled (exact for both elements), a cantilever against beam theory with shear (within 0.8 %, its clamped root a little stiffer), and a thick cylinder against Lamé (hoop stress within 0.1 %, bore growth within 0.02 %).
- Mesh files are read with checks; a fuzz test throws 6 000 damaged `.msh` and `.inp` files at the readers.

**Window**
- Printing and the report load when first opened, so the window starts lighter.

## 0.5.4 — 2026-11-01

Datum Mesh talks to the rest of the family.

**Datum Link**
- Results › **Send to Datum Plot**: a load–deflection curve, a time history or the natural frequencies, as a table (SI units) that opens in Datum Plot for graphs.
- Results › **Send to Datum Calc**: the largest stress, movement, moment or temperature, the smallest safety factor and the lowest frequency, as values with units for a hand check.
- Materials › **From Datum Atlas…**: a material sent from Datum Atlas joins the model with its values and source, checked first.
- When the other app is not installed, the data is saved and copied, ready to paste, and the message says where to get it. The packet format is shared by all eight Datum apps (`docs/LINKS.md`).

**Window**
- Clearer icons for tools that looked alike: plane stress and plane strain, heat in 2D and 3D, temperature change and edge temperature, rollers along x and y, the moment, shear and axial diagrams, utilisation, mesh quality and mesh lines, reports.
- Fixes: on the Loads tab the loads group's name was pushed out of sight by its column of four buttons.

**Trust**
- Every packet read from another program is checked; a fuzz test throws 3 000 damaged ones at the reader.

## 0.5.3 — 2026-11-01

A clearer model tree, and a guided start.

**The model tree**
- Every branch and every item has its own icon (beams and truss bars, nodes, shapes and holes, materials, sections, each kind of support and load), and each branch folds with a guide line down its items; long lists start folded.
- Each branch says whether it is done (✓) or needs something (!), and why when you point at it: no supports yet, no loads, a material without the yield strength an elastic-plastic step needs, results out of date.
- An empty branch shows what to add and starts the right tool when clicked.
- New branches, in the order a model is built: loads grouped by load case, combinations, the analysis steps, and the results (the drawing, the tables and equilibrium, the report).
- Right-click an item to delete it. The ? and + on every branch stay.

**New study**
- File › New (Ctrl+N) asks what you are analysing (a 2D truss, 2D frame, 3D frame, 2D part, 3D solid, or heat in a part or solid), which kind (plane stress, plane strain or turned; extruded or revolved) and what you want to know (static, large deflection, plastic, rubber, earthquake…), then makes the model with that analysis set up and the right drawing tool ready.

## 0.5.2 — 2026-11-01

Rubber, and 3D solids that move far.

**Large deformation of 3D solids**
- Solve › Steps › **Add a large-deformation step** on a 3D solid: it is followed through large movements and strains, every material a neo-Hookean solid with its own E and ν. Rubber stretches and squashes as it really does; steel parts bend far while staying elastic. Newton's method on the deformed solid (total Lagrangian), the load in increments.
- The deformed shape is drawn true to size; stresses are true stresses on the deformed solid; Results › **Load–Deflection** draws the load against the largest movement.
- Help › Rubber and large deformation.
- New example: a soft rubber finger curling down under a push at its tip.

**Trust**
- Help › Verification: 208 checks, all passing. New: benchmark 27, a rubber bar stretched to twice its length and squeezed to 0.6 of it (stretch, thinning and true stress exact to 1e-14 against the neo-Hookean answer), and a slender cantilever bent far by an end load against the elastica (tip within 0.1 % down and 0.4 % in), balanced about the bent shape.

## 0.5.1 — 2026-11-01

3D solids that yield.

**Plasticity in 3D solids**
- Solve › Steps › **Add an elastic-plastic step** now works on 3D solids too, extruded or revolved: von Mises with each material's hardening, the load in increments, each solved by Newton's method with the consistent tangent; B-bar keeps the wedge elements from locking as they yield. If the solid cannot carry the whole load it collapses, and the solve says at what share of it.
- Results: **Equivalent plastic strain** on the 3D view, and Results › **Load–Deflection** for 3D solids.
- New example: a holed steel plate in 3D pulled past yield, the plastic zones spreading across the net section from the hole.

**Trust**
- Help › Verification: 197 checks, all passing. New: benchmark 26, plasticity in 3D solids: the collapse pressure of a thick cylinder held between its end faces (within 0.4 %) and of a thick sphere revolved a slice (within 0.6 %) against Hill's limit analysis, and a bar pulled past yield with hardening (stretch and plastic strain exact, balanced to 3e-13).

## 0.5.0 — 2026-11-01

Parts that yield: the first nonlinear material.

**Plasticity**
- Solve › Steps › **Add an elastic-plastic step** on a part (plane stress, plane strain or axisymmetric): the load goes on in increments and, where the von Mises stress reaches a material's yield strength, it yields, hardening as its new **Hardening** value says (Materials; 0 for perfectly plastic). The stress spreads to the rest of the part.
- Each increment is solved by Newton's method with the consistent tangent of the von Mises return mapping; plane strain and turned parts use B-bar so yielding, which keeps the volume, does not lock the elements. If the part cannot carry the whole load it collapses, and the solve says at what share of it.
- Results: **Equivalent plastic strain** contours, and Results › **Load–Deflection**: the load against the largest movement, with when it first yields.
- New example: a thick steel tube yielding under internal pressure.

**Trust**
- Help › Verification: 192 checks, all passing. New: benchmark 25, the collapse pressure of a thick cylinder in plane strain (within 0.4 %) and of a thick sphere (axisymmetric, converging to within 0.6 %) against Hill's limit analysis, and a strip pulled past yield with hardening (stretch and plastic strain exact).

## 0.4.5 — 2026-11-01

Rigid end zones at joints.

**Member end offsets**
- Inspector › **Rigid end at the start / end**: the length of a beam inside a deep column (or of a column inside a deep beam) where it cannot bend. The member bends only between its rigid zones, which are drawn thick; a hinge sits at the face of the joint. They act in every solve: static, second order, large deflection, natural frequencies, buckling and dynamics, plane and 3D.
- The frame in an earthquake now has rigid ends of half a column's depth on its beams.

**Fixes**
- Time histories keep their balance check sharp on frames with very stiff parts (rigid zones, rigid floors): each step is refined with the same factors.

**Trust**
- Help › Verification: 188 checks, all passing. New in benchmark 24: a cantilever with a rigid zone at its root (tip deflection over its flexible length, within 0.001 %; root moment exact) and a 3D beam fixed at both ends with rigid zones under a uniform load (within 0.001 %, balanced).

## 0.4.4 — 2026-11-01

Rigid floors for buildings.

**Rigid floors**
- Model › **Rigid floors** (3D frames): every floor, the nodes at one height above the lowest, moves as one rigid plate in its own plane, sliding along x and z and turning about y together, as a concrete floor ties a building's columns. It acts in static solves, second order, natural frequencies and dynamics, so floors sway and twist as one in an earthquake.
- New example: a three-storey steel building in 3D with rigid floors and their masses, shaken by a design spectrum: its modes sway along z, twist, and sway along x.

**Polish**
- Results › Dynamics shows modes that move no mass along the shaking as 0, not as round-off.
- Pictures for the newer examples on the start page.

**Trust**
- Help › Verification: 184 checks, all passing. New in benchmark 24: four cantilever columns tied only by a rigid floor and pushed at one corner, against rigid-diaphragm statics (the floor's sway and twist, within 0.0001 %), and the floor's ties balance among themselves.

## 0.4.3 — 2026-11-01

Structural details: bracing that only pulls, supports that settle, and second order in 3D.

**Members that only pull or only push**
- Inspector › **Carries**: tension only (a rod, a cable, a slender brace) or compression only (a strut on a bearing). Under the loads, a member that would carry the other kind of force drops out and the frame is solved again, until nothing changes. Slack members are drawn dashed and counted under the drawing.
- New example: a two-storey frame braced with crossed rods that only pull, under wind, with one support settled.

**Support settlement**
- Loads › **Settlement**: a support that sinks or slides by a set amount, in the directions it holds; the moments and reactions it causes are in the results. It belongs to a load case and is scaled by combinations. Plane and 3D frames.

**Second order in 3D frames**
- A large-deflection step on a 3D frame now solves it to second order (P-delta): every member's axial force softens or stiffens it, found again until it settles; the frame balances in its deflected shape.

**Trust**
- Help › Verification: 181 checks, all passing. New: benchmark 24, an X-braced panel with tension-only braces against statics (exact, both ways), a beam on a compression-only post that lets go (exact), a propped cantilever whose prop sinks, plane and 3D (exact), and a 3D flagpole bent about its weak axis to second order against the closed form (within 0.0001 %), balanced in its deflected shape.

## 0.4.2 — 2026-10-31

Dynamics for structures: response spectrum and time history.

**Dynamics**
- Loads › **Mass**: a mass at a node, for natural frequencies and dynamics (it is in every load case and adds no weight to a static solve). Natural frequencies now include point masses, also on weightless members.
- Solve › Steps › **Add a response spectrum**: shake a frame (plane or 3D, with its plates) along x, y or z by a design spectrum you type as (period, acceleration) points; choose the damping, the number of modes and CQC or SRSS. The peak forces, moments, movements and reactions are combined from the modes.
- Solve › Steps › **Add a time history**: a factor on a load case against time, or the ground's acceleration against time, followed step by step (Newmark's average acceleration, Rayleigh damping at the first two modes). The model shows the results at the time of the largest movement, with the inertia forces among the loads so the reactions balance.
- Results › **Dynamics**: a spectrum's modes with their periods, spectral accelerations, participation and share of the mass (aim for 90 %); a time history's movement against time and every node's largest movement.
- New example: a three-storey steel frame in an earthquake.

**Trust**
- Help › Verification: 170 checks, all passing. New: benchmark 23, a mass on a cantilever column against the closed forms (frequency exact; a step load's peak 2H/k, the ground stepping, resonance with 5 % damping, all within 0.01 %; a flat spectrum's movement and base shear exact), a two-storey shear frame's frequencies and spectrum (within 0.003 %), and the dynamic balance of a time history on the floor slab with its plates.
- Random dynamic steps on every frame example solve and balance, or say why.

## 0.4.1 — 2026-10-31

Plates and shells: slabs, walls and panels in 3D frames.

**Plates**
- On a working plane of a 3D frame (Front, Side or Plan, at a depth), Geometry › **Plate**: draw a rectangular, polygonal or round plate, with openings. Set the thickness for new plates on the ribbon, or each plate's in the Inspector.
- Plates bend (thin-plate theory) and carry forces in their own plane, and join the frame: frame nodes on a plate become its mesh nodes, and beams along a plate's edge are joined to it all along. Plates on different planes join along an edge they share.
- Supports on a plate's edges (fixed or pinned), Loads › **Plate Pressure** on the whole plate, and self-weight. Plates are meshed into triangles automatically (Mesh › Element Size).
- Results: in the 3D view the plates are coloured by von Mises stress (the worse face), movement, moments or membrane forces, on the deflected shape; the Results page lists their largest and smallest values and where. Natural frequencies include the plates, and their mode shapes move in the 3D view.
- New example: a floor slab on four columns with edge beams.

**Trust**
- Help › Verification: 157 checks, all passing. New: benchmark 22, square plates simply supported and clamped (Navier's series and Timoshenko's tables, within 0.6 %), a panel bent in its own plane (exact elasticity, 0.5 %), the Scordelis–Lo roof (0.8 %) and the pinched cylinder (0.4 %) from the standard shell problems, a slab drawn in a 3D frame (0.3 %, its edge reactions exact), and the slab's first natural frequency (0.3 %).
- Random plates on random planes, with random edge supports and pressures, solve and balance or say why.

## 0.4.0 — 2026-10-31

The engine grows a core: analysis steps, and frames that bend far.

**Large deflection and P-delta for frames**
- Solve › **Steps**: solve a plane frame in steps. A **large-deflection** step applies the load in increments and finds the frame's balance in its deflected shape: second-order (P-delta) effects, large rotations, and the loss of stiffness as a frame nears the most it can carry. A step **past limit loads** follows the path by arc length, over the largest load and down again, so a frame that snaps through shows it.
- Each step has its load (a case, a combination, or the one picked on the Loads tab) times a factor, its increments, how many pieces each beam is cut into, and the node its curve follows. Steps carry on from where the one before ended.
- Results › **Load–Deflection**: the load against a node's movement or rotation through the solution, with the first limit load named and the unstable part of the path marked.
- The deflected shape of a large-deflection solution is drawn true to size; the diagrams, reactions and equilibrium check are for the deflected frame.
- New example: a snap-through frame (Lee's frame), solved past its limit load.

**The engine**
- One engine of a core and modules: the core (sparse solver, eigenvalues, load cases, and a new path solver: Newton and arc length) with frames and solids as modules on it. The vision for what comes next is in docs/VISION.md.

**Trust**
- Help › Verification: 149 checks, all passing. New: benchmark 21, a beam-column and a flagpole against the closed-form second-order answers of AISC 360 (within 0.13 %), a cantilever rolled into a full circle by an end moment (NAFEMS NL5; the tip comes back to the root exactly), a column bent far past buckling against the exact elastica (NAFEMS NL6, within 0.2 %), and Lee's frame snapping through (NAFEMS NL7: first limit PL²/EI = 18.56 against 18.54).
- Damaged files with bad steps or a revolve angle out of range open with the bad values put right, and say so.

## 0.3.5 — 2026-10-30

Sections from CAD.

**DXF**
- Geometry › **DXF**: import a part's section drawn in CAD (ASCII DXF). Lines and arcs that meet end to end, polylines with their arcs, and circles become outlines; outlines inside others become holes; arcs stay arcs. Units come from the drawing or are picked when importing. Splines, ellipses, text and blocks are left out, and the import says how many. One step to undo.
- File › Export › **Section as DXF**: the part's outline and holes as closed polylines and circles in millimetres, for CAD.

**Fixes**
- Tools marked as planned no longer give release numbers that have passed.

**Trust**
- Help › Verification: 134 checks, all passing. New: benchmark 20, every example's section written to a DXF and read back (areas the same to 10⁻⁹), and a drawing of loose lines and arcs in inches joined into a plate with a slot and a hole (areas exact).
- Damaged DXF files (cut short, lines dropped, numbers garbled or swapped: 300 of them) are read as far as they go or refused with a reason, never a crash, and nothing read is not a number.

## 0.3.4 — 2026-10-30

3D solids conduct heat and vibrate.

**3D heat conduction**
- Home › **3D Heat**: a part's section extruded or revolved, as for a 3D solid, solved for steady heat conduction. Fix temperatures on faces, add heat flux, convection to air (on side faces and the back and front faces) and heat generation, by clicking faces in the 3D view or edges in Section.
- Temperatures and heat flux (in x, y, z and its size) coloured over the part, with the cutting plane to see inside, the probe, and a Results page with the largest and smallest values and the heat flowing through each fixed temperature and each load, adding up to the heat balance.
- New example: the heat sink as a 3D solid, cooled by air on every face.

**Natural frequencies of 3D solids**
- Solve › **Natural Frequencies** now works for 3D solids, extruded or revolved, with consistent masses: the lowest frequencies are listed under the 3D view and each mode swings on the part's surface. Six frequencies of the 3D L-bracket (18 000 unknowns) take about 2 s.

**Trust**
- Help › Verification: 131 checks, all passing. New: benchmark 19, a wall with fixed face temperatures (exact), a pipe wall revolved a quarter turn (temperature and heat flow within 0.001 %), a pin fin cooled by air against the fin equation (0.03 %), a slab heating itself (exact), and three vibrations: a bar's axial frequency (exact to 10⁻⁸), a 3D cantilever's bending frequency (0.03 %) and a revolved shaft's (0.1 %).
- Random 3D solids, extruded and revolved, now also conduct heat (their heat always balances) and vibrate (their frequencies positive and rising), or say why they cannot.

## 0.3.3 — 2026-10-30

Frames for everyday structural analysis: load cases and combinations, hinges, steel section tables.

**Load cases and combinations**
- Loads › **Cases and Combinations**: name load cases (dead, imposed, wind, …) and build combinations of them, each case times your own factor. The loads already drawn go into the first case.
- Pick a case or a combination on the Loads tab: only its loads are drawn, new loads go into the picked case, and Solve (and Buckling) solve it. The legend says which one the results are for. A load's case can be changed in the Inspector.
- Results › **Envelope**: every combination solved in turn, with each member's largest and smallest axial force, its largest shear, moment, twisting and deflection, its largest utilisation and the combination that gives it, and the range of every reaction.
- Datum Mesh does not apply a design code: the factors are yours.

**Hinges**
- A beam can have a **hinge** at either end (Inspector): it carries no bending moment there, as in a pinned beam-to-column connection. In 3D both bending moments are released; twisting is still carried, unless no rigid beam holds the node (a ball joint). Hinges act in the static solve, natural frequencies and buckling, and are drawn as small circles.

**Steel section tables**
- Sections › **From the tables**: European rolled IPE, HEA and HEB sections (56 sizes, EN 10365 nominal dimensions). Their properties are worked out from the dimensions with the root fillets (a new root radius for I-sections), and agree with the tables.

**Examples and fixes**
- New example: a two-storey braced steel frame with HEB columns, IPE beams pinned at their ends, a braced bay, three load cases and three combinations.
- Escape closes a dialog left open under one that has just closed (focus was lost).

**Trust**
- Help › Verification: 120 checks, all passing. New: benchmark 18, a beam hinged at both ends between fixed supports (simply supported: wL²/8, 5wL⁴/384EI, its natural frequency and, as a column, π²EI/L²), a beam with a hinge partway (statics), a 3D beam hinged both ways, a combination 1.35 G + 1.5 Q and its envelope against superposition, and the tables' second moments (IPE 300, HEA 200, HEB 200, within 0.01 %) and areas (all 56 within 0.5 %).
- Random frames now have hinges, and random load cases always add up: a combination's results equal its cases' results times their factors, in 2D and 3D.

## 0.3.2 — 2026-10-30

Revolved 3D solids, a cutting plane through the results, and faces picked in 3D.

**Revolved solids**
- A 3D solid can now be **revolved** about the y axis instead of extruded (Inspector, with nothing selected): shafts, hubs, discs and vessels from their half-section, drawn right of the axis.
- Turn it a full 360°, or a sector (90°, say) with symmetry on its two cut faces, which are then the back and front faces. The section can reach the axis: the part is solid through its middle.
- New example: the pressure vessel revolved a quarter turn.

**Supports**
- **Held directions**: hold only x, y or z of a face (Loads › Hold Directions, or a support's Inspector).
- A support can be a **line along a face** at any fraction of the way through (Inspector › Where), as NAFEMS LE10 asks for.

**3D view**
- **Click a face** in the 3D view to put the support or load picked on it: a side face, or the back or front face.
- **Cutting plane**: once solved, cut across x, y or z (under the view) and slide the plane through the part; the inside is coloured by the result shown.

**Trust**
- Help › Verification: 105 checks, all passing. New: benchmark 17, a closed-end thick cylinder revolved a quarter turn and a full turn against Lamé (hoop stress 0.2 %, axial 0.7 %, bore movement 0.007 %), a round bar through the axis squeezed end to end (exact to 1 part in 10¹³), and **NAFEMS LE10**, the thick plate under pressure (σyy at D within 1.4 % of −5.38 MPa).
- Random 3D solids now include revolved ones (some through the axis, some a full turn), held directions and line supports: all 60 solve with their reactions balancing the loads, or say why they cannot.

## 0.3.1 — 2026-10-30

Sketch tools: shape a part's section with rounds, bevels, cut-outs and patterns before it is solved.

**Sketch tools** (Geometry, and Format on a selected shape)
- **Round Corners** (fillet) and **Bevel Corners** (chamfer): any corner between two straight edges, one or all at once, at a typed radius or distance. ⌒ in the Inspector's corner table rounds just that corner.
- **Union**, **Subtract** and **Intersect** two shapes: click one, Shift+click the other. Arcs and circles stay true arcs and circles, so a support or load on a round edge is still on one edge. Rings left inside become holes. Supports and loads move to the edges they lie on, and an outline keeps its edge numbers where it can.
- Ready-made **Slot**, **Rounded Rectangle** and **Regular Polygon** from typed sizes, as a shape or a hole.
- **Offset** an outline in or out (a wall of a given thickness, a clearance round a hole); arcs keep their centres.
- **Linear** and **Circular Patterns**: copies of shapes in a row or round a centre (bolt circles), with the supports and loads on their edges.
- Every tool is one step to undo, and is in Tell Me (Ctrl+K).

**Trust**
- Help › Verification: 94 checks, all passing. New: benchmark 16, the areas of eight shapes made by the sketch tools against hand formulas (to 1 part in 10⁹), and the plate with a hole again, its hole cut by Subtract, giving the same stress concentration of 3.0.
- Random pairs of shapes (60 of them, circles, rectangles, slots and rounded rectangles) are combined all three ways: the areas always add up (union plus intersection equals the two shapes), and every result passes the model's checks and meshes.

## 0.3.0 — 2026-10-29

3D solids: a part's outline extruded by its thickness and solved in 3D.

**3D solids**
- Home › **3D Solid**: draw the outline and holes in **Section**, exactly as for a plane part, and set the thickness; the part is extruded along z and shown in the 3D view.
- Supports and loads go on faces: an edge in Section stands for its side face, and the **back** and **front** faces have their own buttons while a support or load is being placed. Fixed, roller and symmetry supports; pressures, face forces (now with Fz too) and gravity.
- The section's mesh is swept through the thickness in layers of wedges: 18-node wedges from the quadratic mesh (accurate), 6-node from the linear one. Layers are automatic, or set in the Inspector.
- Once solved, the surface is coloured by any of 14 results (von Mises, σ1, σ3, each stress and shear, the displacements, the safety factor) on the deformed shape; hover to read a value. The Results page and report give the largest and smallest values anywhere inside, with where, the reactions and the equilibrium check in six sums.
- New examples: the L-bracket as a 3D solid, and a blank 3D solid.

**Quicker solves**
- The sparse solver now uses every core of the computer, and big 3D models store half the matrix: about 90 000 unknowns of a 3D solid solve in about 6 s and 1.2 GB on four cores.
- A 3D solid is limited to 200 000 unknowns, with a message saying how to make the mesh coarser, so a too-fine mesh cannot run the computer out of memory.

**Trust**
- Help › Verification: 85 checks, all passing. New: a 3D patch test (a uniform stress reproduced to 1 part in 10¹⁴, with the thinning), a 3D cantilever against Timoshenko beam theory (0.005 %) and its bending stress, and a thick cylinder in 3D against Lamé (hoop stress 0.5 %, bore movement 0.003 %).
- Random 3D solids (40 of them) solve with their reactions balancing the loads in all six sums, or say why they cannot.

## 0.2.6 — 2026-10-29

3D frames vibrate and buckle; the app starts lighter and keeps to size and speed budgets.

**3D frames**
- Solve › **Natural Frequencies** and **Buckling** now work for 3D frames: beams bend both ways and twist as they vibrate, and buckle by bending about either axis. The shapes swing in the 3D view; the lists, tables and printed report are as for plane frames.
- Truss bars in compression are checked on their own about their weaker axis.
- Buckling in 3D is by bending only: twisting and lateral-torsional buckling of open sections (I, channel) are not checked yet, and the Results page says so.

**Lighter and quicker**
- The 3D view's code loads only when a 3D frame is shown: the window starts with a third of the code it had (282 kB, was 863 kB).
- The fonts are bundled once, not twice (the window is 1.1 MB, was 1.2 MB).
- Size budgets checked on every build: the installer stays under 5 MB, the window's startup code under 400 kB.
- Solve times are in the verification record: the examples solve in milliseconds, a fine mesh of 141 000 unknowns in about 1.5 s, and six frequencies of a 12-storey 3D building frame (147 000 unknowns) in about 2.3 s.

**Trust**
- Help › Verification: 76 checks, all passing. New: a 3D cantilever's frequencies across its width, across its depth and in twisting; a column buckling about its weak and then its strong axis; and the portal frame in 3D, whose plane frequencies and buckling factors are found again to 1 part in 10¹².

## 0.2.5 — 2026-10-29

- Windows now lists the publisher as Datum.

## 0.2.4 — 2026-10-29

3D frames: frames and trusses in space, drawn on planes and seen in 3D.

**3D frames**
- Home › **3D Frame**: beams that stretch, twist and bend about both axes of their section, and truss bars, anywhere in space. y is up and z is depth.
- Members are drawn on a working plane: **Front** (x-y), **Side** (z-y) or **Plan** (x-z), at a depth you pick or type; members off the plane are shown faint. The status bar reads x, y and z.
- The **3D view** shows the whole frame with its supports and loads: turn it with the left button, pan with the right, zoom with the wheel; Front, Top and Iso buttons. Click nodes and members to select them, or to put supports and loads on them.
- Geometry › **Repeat** copies the selected members (or the whole frame) a step along any direction, with their supports and loads, and joins the copies with beams or truss bars: draw one frame, repeat it into bays.
- The Inspector takes z for nodes, Fz and moments about x, y and z, member loads along z, gravity in z, springs in all six directions, and the **roll** of a beam's section about its axis.
- Sections give the second moment about the other axis and the torsion constant J (thin-walled formulas for boxes, I and channel sections; your own values for custom sections).

**Results in 3D**
- Once solved, the members are drawn on their deflected shape and coloured by utilisation, axial force, torque, either bending moment, shear or deflection, with a colour scale. Hover a member to read N, Vy, Vz, T, Mz, My and the deflection.
- The Results page and the printed report have six sums in the equilibrium check, six reactions per support and every member's forces; the report draws the frame isometric.

**Trust**
- Help › Verification: 69 checks, all passing. New: a 3D cantilever bending each way, twisting and with its section rolled, under point and member loads; one along z; an L-shaped cantilever bent in plan, where bending and twisting add up; a tripod of truss bars; and the portal frame solved in 3D, giving the plane solver's answers to 1 part in 10¹³.
- Random 3D frames (150 of them) solve with their reactions balancing the loads, or say why they cannot.

**Not yet in 3D**: natural frequencies and buckling (plane frames have both).

## 0.2.3 — 2026-10-29

Buckling of frames: how far the loads can grow before a frame buckles.

**Buckling**
- Solve › **Buckling**: the six lowest load factors of a frame or truss and their buckled shapes. Every load on the model, self-weight and warming included, times the load factor buckles it.
- The axial forces come from a static solve first; members in compression soften the frame until it buckles. Beams are cut into eight pieces each, so a column drawn as one member buckles as it should.
- Truss bars in compression are also checked on their own as pinned struts (π²EI/L²), weakest first, and the bar that buckles before the frame is named.
- The load factors are listed on the Results page and in the printed report; a factor below 1 is flagged.

**Better natural frequencies**
- Beams are cut into eight pieces for natural frequencies too, so higher modes of frames drawn with few members are now accurate.

**Trust**
- Help › Verification: 54 checks, all passing. New: Euler's buckling loads for a column held four ways (pinned, flagpole, fixed and pinned, fixed at both ends) and its second mode, all within 0.05 %; a column held at both ends and warmed; a truss bar checked as a strut.

## 0.2.2 — 2026-10-29

Natural frequencies: how frames and parts vibrate on their own.

**Natural frequencies**
- Solve › **Natural Frequencies**: the six lowest frequencies and their mode shapes, for frames and trusses and for parts in plane stress, plane strain or axisymmetric.
- Pick a mode under the canvas to see it move; a frame bends along each member, a part deforms and is coloured by how far it moves. Back to the static results with one click.
- Masses come from each material's density (consistent masses: beams, truss bars and triangles); the supports hold the model as for a static solve. A model free to float away, or without density, says so.
- The frequencies, periods and ω are listed on the Results page and in the printed report.

**Trust**
- Help › Verification: 47 checks, all passing. New: the first three frequencies of a cantilever and of a simply supported beam against beam theory (within 0.05 %), and a plate strip's bending (0.16 % below beam theory, as shear and rotary inertia make it) and stretching frequencies.
- The solver is checked against the exact frequencies of a chain of masses and springs, to one part in a billion.

**Fixed**
- A part's fill no longer covers its mode shape (found in the app).

## 0.2.1 — 2026-10-29

Axisymmetric solids: pressure vessels, shafts, discs and nozzles solved from their half-section.

**Axisymmetric**
- Home › **Axisymmetric**: draw the half-section to the right of the y axis; it is turned a full circle about it. The canvas shows the axis.
- Results named as engineers read them: radial, axial and hoop stress (σr, σz, σθ), radial and axial displacement, von Mises, principal stresses and the safety factor.
- Points on the axis are held from moving off it by themselves. Loads and reactions are totals for the full circle; the equilibrium check sums the forces along the axis.
- Thermal stress works here too: temperatures are solved round the axis, then the stress.
- A new worked example, **Pressure vessel**: a cylinder with a hemispherical head under 2 MPa. The hoop stress in the cylinder agrees with pr/t.

**Trust**
- Help › Verification: 39 checks, all passing. New: a long thick cylinder (Lamé) and a thick hollow sphere under pressure (hoop stress and growth of the bore), each on three meshes with the error falling; a round bar pulled along its axis and a free tube warmed evenly, both exact.

**Meshing**
- The automatic element size is finer for thin parts (about 800 triangles over the part), so a thin wall gets several elements through it instead of one.

## 0.2.0 — 2026-10-29

Thermal stress: parts and frames that are warmed or cooled push on what holds them. The first release on the way to 3D (see the roadmap).

**Thermal stress**
- **Temperature Change** (Loads tab): the whole model warms or cools by the same amount from its stress-free temperature (20 °C unless you change it, in the Inspector with nothing selected).
- In a part, hold edges at temperatures and add convection: Solve finds the temperatures first, on the same mesh, then the stress. Temperature appears among the results, beside the stresses.
- Frame members grow by αΔT per length; where they cannot, they push on their supports.
- Plane strain holds the length along the body, as it should: σz = ν(σx + σy) − EαΔT.
- A new worked example, **Heated plate**: a steel plate with a hole, fixed at a cool wall and heated at its other edge.

**Trust**
- Help › Verification: 32 checks, all passing. New: a bar held at both ends and warmed (σ = −EαΔT), a block held on every side in plane strain (σ = −EαΔT/(1 − 2ν)), a free plate with a temperature varying in a straight line through it (no stress at all), and a beam fixed at both ends and warmed (N = −EAαΔT).

**Fixed**
- A part held only by a roller on one curved edge can turn about the edge's centre; it now says the supports barely hold it, instead of giving numbers without a warning. Found by the random-model tests.
- Where a round hole crosses a round outline, a tiny triangle could fold inside out; it no longer does. Found by the random-model tests.
- Labels of the largest and smallest values near the right edge of the canvas no longer run off it.

## 0.1.4 — 2026-10-29

Polish: large parts open faster, a pin load for lugs and clevises, members joined where they cross when you ask, and the small problems left over from the 0.1.1 review.

**Loads and drawing**
- **Pin load**: a pin or bolt pulling on the part through a hole. It presses only on the side of the hole it pushes into, most in line with the force, and the part carries exactly the force you give. The lifting lug example now uses it.
- **Join Where They Cross** (Format tab): select members that cross and join them with a node at each crossing; loads along them are split there. Crossing members are otherwise left apart, as X-bracing usually is.
- Dragging lands what you grab on the grid, even if it started off the grid.
- Load arrows and edge loads move with their node or shape while you drag it.

**Speed**
- Results of large parts reach the window about three times smaller: a 25 000-element part sends 6 MB instead of 22 MB. Values keep seven significant digits; the sums behind the equilibrium check keep full precision.

**Your work**
- Saving writes a temporary file and then swaps it in, so a crash or a full disk never leaves a half-written model.
- Undoing back to the saved model clears the "changed" mark.
- A new autosave interval in Options applies at once, without restarting.
- A damaged file whose settings cannot be read (an unknown kind of analysis, a negative id counter, a negative thickness) now opens with the default settings and says which were reset, instead of refusing to open.

**Print**
- The title block gives the units the model actually uses (frames: m for the drawing, mm, kN, kN·m and MPa).
- A frame's printed equilibrium check now includes the moments, and says whether the reactions balance the loads.

**And** the largest and smallest values' labels no longer overlap when they are close together.

## 0.1.3 — 2026-10-28

Parts are meshed and solved: plane stress, plane strain and steady heat conduction, with stress and temperature contours, a probe, the deformed shape, a materials library and a printed results report. Help › Verification now covers every benchmark in the plan.

**Meshing**
- Solve (F5) splits a part into triangles automatically, keeping their angles above a minimum (25° by default) and holes and fillets round.
- Element size: automatic, coarser or finer (Mesh tab, or type it in the Inspector). Refine Near: click an edge or a point to make the elements a quarter of the size there; they grow back gradually into the rest of the part.
- Quadratic 6-node triangles (accurate, the default) or linear 3-node triangles.
- The Mesh view shows the triangles coloured by quality (smallest angle), with the numbers of elements and nodes, the smallest angle and the worst aspect ratio.

**Solving parts**
- Plane stress (thin plates, with a thickness) and plane strain (long bodies).
- Supports on edges and points: fixed, pinned, roller (sliding along the edge, also on sloping and curved edges) and symmetry.
- Loads: pressure on edges, edge forces (the whole force or per length), point forces, and gravity from each material's density.
- **Heat conduction**: fixed temperatures, heat flux, convection to a fluid and heat generated inside; temperatures and heat flux.

**Results of parts**
- Contours in 12 bands, blue to red (or the colour-blind-safe scale in Options): von Mises stress, principal stresses, σx, σy, τxy, σz in plane strain, displacement, the safety factor against yield, temperature and heat flux.
- Smoothed (averaged at nodes) or per element, so you can see where the mesh is too coarse.
- The deformed shape, drawn larger by a round factor you can change; mesh lines on or off.
- The largest and smallest values marked on the part; hover anywhere to read the values at that point.
- The equilibrium check for parts (forces and moments), and the heat balance for heat models: what flows in equals what flows out.
- View › Results: the check, the reactions or heat flows at every support and load, the largest and smallest value of every result with where it is, and the mesh and solver report.

**Materials library**
- 54 metals and plastics copied from Datum Atlas, each with its source: steels, stainless steels, cast irons, aluminium, copper, titanium, magnesium and nickel alloys, and common plastics. Home › Materials › From the library. Atlas has no Poisson's ratio, so typical values for each family are used and said so.

**Report**
- The printed report and the new Report view now include, for parts, the mesh and its quality, contour pictures with their scales, the largest and smallest values, the reactions or heat flows and the equilibrium check.

**Trust**
- Help › Verification: 27 checks, all passing. New: a plate with a hole (stress concentration 3.0, Kirsch), a thick cylinder under pressure (Lamé), NAFEMS LE1 (the elliptic membrane, 92.7 MPa), a plane wall and a fin cooled by convection, and patch tests for 3- and 6-node triangles in stress, strain and heat. The plate, cylinder and LE1 are solved on three or four meshes, and the error falls as the mesh gets finer. The record is in [docs/verification/0.1.3.md](docs/verification/0.1.3.md).

**Also**
- Editing large frames is faster: a model with 10 000 members took 50 ms per edit, now 14 ms.

## 0.1.2 — 2026-10-28

A fixes release: thirteen problems found by reviewing and using 0.1.1, each now covered by a test.

**Results you can trust on screen**
- The moment, shear and axial diagrams and the utilisation colours now follow when you pan or zoom; before, they could stay behind, away from their members.
- The equilibrium check compares against the size of the loads, so loads that cancel out (a moment on its own, a balanced pair of forces) no longer report a huge imbalance, and the moments are now checked as well as the forces.
- A model with no loads says so, instead of drawing a meaningless deflected shape.
- A load on a node that no member reaches is named in a warning instead of being dropped silently.
- Rounding noise such as 1.5e-14 kN·m is shown as 0.
- Members divided into many short pieces (a beam in 1 000 parts) are no longer mistaken for a mechanism, and they solve to full accuracy.

**Drawing**
- A member drawn to the middle of another now joins it there: the member is split, and loads along it are split with it. Before, the two crossed without touching.
- A node dragged, moved with the arrow keys or typed onto another node joins it, instead of leaving two separate nodes at the same place.
- Adding or removing a corner of a part keeps every support and load on the edge it was on; a corner added in an arc keeps the arc's shape.

**Typing and units**
- Negative numbers can be typed into the corner table, "1,5" is read as 1.5 and "1,200" as 1200, and clearing a field no longer sets it to 0.
- Switching to US units gives the grid a round step in feet or inches; member lengths in the tables use the same unit as the drawing.

**Your work**
- Opening a model, an example or a recent file asks whether to save the changes to the one that is open.

**And** the blank model shows its "draw a frame" card again.

## 0.1.1 — 2026-10-28

Frames and trusses solve: press Solve (F5) and see the deflected shape, the moment, shear and axial diagrams, the reactions and the equilibrium check.

**Solving**
- 2D beam elements (axial force, shear and bending) and truss bars (axial force only), solved with a sparse solver in a few milliseconds.
- Point forces and moments at nodes, uniform and linearly varying loads on members (along x, along y or across the member), and self-weight from each material's density.
- Fixed, pinned, roller and spring supports.
- A model that can move without resistance (a missing support, a truss without triangles) says so instead of giving numbers.

**Results**
- The deflected shape, drawn larger by a round factor you can change with a slider.
- Bending moment (drawn on the tension side), shear force and axial force diagrams, with the values at the ends and the peaks.
- Reactions as arrows with their values.
- Utilisation colours: below 50 %, 50 to 100 %, and over 100 % of the yield strength.
- A probe: hover a member to read N, V, M and the deflection at that point.
- **The equilibrium check**: the reactions are added up and compared with the loads after every solve, on screen and in the report.
- View › Results: reactions, every member's largest forces, deflection, stress and utilisation, and the solver report.
- After an edit, the results stay on screen but are marked out of date until you solve again.

**Trust**
- **Help › Verification** solves the benchmarks in front of you and compares them with the known answers: a cantilever (tip deflection, rotation and root moment), a simply supported beam under a uniform load, and two trusses worked by hand. All 12 checks agree to better than one part in a billion. The same checks run as tests before every release; the record is in [docs/verification/0.1.1.md](docs/verification/0.1.1.md).

**Printing**: the report page adds the equilibrium check, the reactions and the member results when the model is solved.

## 0.1.0 — 2026-10-28

The first version: the Datum Mesh window, the drawing canvas, and models that save and open. Solving arrives in the next releases: frames and trusses in 0.1.1, parts in 0.1.2.

**Frames and trusses**
- Draw beams and truss bars on a grid: click two points for each member; a node is made at each end, or an existing node is used.
- Nodes at typed coordinates; move anything by dragging or with the arrow keys, always landing on the grid.
- Sections: rectangle, round bar, tube, box, I, channel, angle, or your own values; the area, second moment of area and extreme fibre distance are worked out for you.

**Parts**
- Rectangles, circles and polygons, with edges that can be arcs (fillets and rounded ends), and holes cut out of them.
- Plane stress (with a thickness), plane strain and heat conduction.

**Supports and loads**
- Fixed, pinned, roller, spring and symmetry supports on nodes, edges and points.
- Forces, moments, uniform and linearly varying member loads, pressure and forces on edges, gravity.
- Heat: fixed temperatures, heat flux, convection and heat generation.
- Every value in SI (mm, kN, MPa, °C) or US (in, kip, ksi, °F) units; files keep SI, so switching never rounds anything.

**Worked examples**: a portal frame with wind and roof loads, a roof truss, a lifting lug, an L-bracket with a fillet, a flange plate with bolt holes, and a heat sink.

**And** the Datum family window: ribbon, File page, options, print to PDF with a title block, a ? card beside every tool, Tell Me (Ctrl+K), light and dark themes, recovery of unsaved work, and updates from inside the app. Damaged model files open as far as possible and say what was left out.
