# datum-geo

Datum Mesh's own geometry engine, written by us: stages G1 (foundations), G2 (the sketcher) and
G3 (the boundary representation) of `docs/PLAN-GEOMETRY.md`.

## G1, foundations

- points and vectors in 2D and 3D, frames, rigid transforms, bounding boxes (`basics`);
- one tolerance policy, linear (relative to the model's size, with an absolute floor) and
  angular, used by every comparison (`tol`);
- curves that evaluate, measure, project, split, reverse and move: line segment, circle and arc,
  ellipse and elliptic arc, NURBS (`curve`, `nurbs`);
- surfaces that evaluate (with first and second derivatives), give normals and curvatures,
  project and move: plane, cylinder, cone, sphere, torus, NURBS; each analytic surface also as an
  exact rational NURBS surface (`surface`, `nurbs`);
- intersections in closed form: line–plane, line–sphere, line–cylinder, plane–plane,
  plane–cylinder, plane–sphere, with the tangent and degenerate cases (`intersect`);
- numerical integration for lengths, areas and volumes (`quad`);
- `verification()`: its rows of the verification report (benchmark 54), each against a closed
  form or a hand-derived answer.

## G2, the sketcher (`sketch`)

- **Curves on a plane**: points, lines, circles, arcs (centre and two ends held on one radius),
  ellipses (centre, end of the major axis, minor radius), fit-point splines (cubic global
  interpolation through G1's NURBS), lone points; a construction flag; points shared where
  curves join, as the window draws them.
- **Constraints and dimensions as residual equations** (`cons`): coincident, point on curve,
  horizontal and vertical (lines or two points), parallel, perpendicular, collinear, equal,
  concentric, midpoint, symmetric, tangent (a direction at a joint, a distance elsewhere), fix;
  distance, horizontal and vertical distance, point to line, radius, diameter, angle between two
  lines and of one line; driven (reference) dimensions that measure and hold nothing; hidden ties
  for patterns and offsets. Each residual is written once over `Real` and evaluated with dual
  numbers (`dual`) for an exact Jacobian.
- **The solver** (`solve`, `linalg`): Newton's method with minimum-norm steps for the equations,
  and least-change steps (sequential quadratic programming on min |x − x₀|², the equations'
  curvature by central differences of their exact gradients) so the geometry moves as little as it
  can from where it was drawn; a Householder QR of the Jacobian's rows in the order the
  constraints were made gives the rank, the degrees of freedom left (unknowns − rank), what is
  still free (the null space), redundant constraints (implied, and they hold) and conflicting ones
  (implied, and they do not), each named with the constraints it conflicts with. Dragging: the
  dragged points weigh a million times the rest, so they reach their targets as far as the
  constraints allow and the rest moves least.
- **Shapes and edit tools** (`tools`): rectangles (two corners, centre, three points, rounded),
  regular polygons (inside or around a circle, by one side), slots, ellipses with their axes,
  arcs by three points, by centre and ends and tangent to a curve's end, circles by centre, two or
  three points or tangent to two curves; trim, extend, offset (chains of lines and arcs, corners
  met again), fillet, chamfer, mirror, rectangular and circular patterns, each with the
  constraints that keep its shape.
- **Closed regions** (`regions`): curves cut where they cross (and where collinear lines overlap),
  dangling pieces pruned, faces traced in the planar graph; outer loops, holes and nesting
  (a region inside an odd number of others is not material); outlines as points; exact areas.
- **The window's commands** (`adapter`): `Session::run(id, params)` answers every `sketch.*`
  command the window sends (and `parameters.change` for a dimension's value) and `scene()`
  describes the sketches as the window draws them. It is not wired into the window yet:
  `crates/cad/tests/sketch_engines.rs` runs the same command scripts through the engine the window
  uses and through this one and compares the results. `sketch.project` is refused until there
  are solids (G3), as are sketches on faces and named construction planes.
- `sketch_verification()`: its rows of the verification report (benchmark 56).

## G3, the boundary representation (`brep`)

- **The half-edge structure** (Mäntylä 1988, ch. 10): solids of faces, loops (outer and rings),
  half-edges, edges and vertices, each face on a G1 surface (plane, cylinder, cone, sphere,
  torus, NURBS) with its sense, each edge on a G1 curve (line, circle, ellipse, NURBS).
- **Euler operators** (`euler`, Mäntylä ch. 9, 11): mvfs, mev, mef, kemr, kfmrh and their
  inverses kvfs, kev, kef, mekr, mfkrh, each keeping V − E + F − R = 2(S − H).
- **The checker** (`check`): closed (every edge two half-edges), oriented (they run opposite
  ways; each face's loops anticlockwise about its outward side; the volume positive), manifold
  (each vertex one fan), loops closed, links consistent, the Euler–Poincaré formula, every
  vertex on its edges and every edge on its faces within the tolerance; faults named, never a
  panic.
- **Solids built by Euler operators** (`build`): the prism of a closed profile (a lamina, holes
  cut and made rings, the top swept: Mäntylä §12.2) and the solid of revolution of one (the
  seam topology: a face per profile piece, a circle per vertex, a seam where a face closes;
  profiles clear of the axis glued into a solid with a hole through it); from them the box,
  cylinder, cone and frustum, sphere and torus; profiles from the sketcher's regions
  (`Profile::from_region`, `extrude_region`, `revolve_region`).
- **Lasting names**: every face and edge has (feature, role), such as ("box1", "+X"),
  ("extrude1", "side:c4.0") (the face of sketch curve 4's first piece) or edges by their two
  faces; the same after the dimensions change.
- **Mass properties** (`mass`): volume, area, centroid and the inertia tensor about the centroid
  by the divergence theorem (Mirtich 1996, §3) over the exact faces: each face's integral over
  its trimmed region of the parameter plane turned by Green's theorem into one round its loops,
  by Gauss–Legendre on pieces where the rule is exact to rounding.
- **Display meshes** (`mesh`): edges sampled once to a chord and angle tolerance, faces cut by
  ear clipping in their parameter planes (holes bridged), curved faces refined by splitting the
  longest edge of every triangle too far from the surface (both triangles beside it, so the mesh
  stays conforming); watertight along the solid's edges.
- **STEP** (`step`): ISO 10303-21 text in AP214 (planes, cylinders, cones, spheres, tori,
  B-spline surfaces; lines, circles, ellipses, B-spline curves; lasting names on faces and
  edges), and a reader of that text that rebuilds the solid. `crates/cad/tests/brep_engines.rs`
  meshes our STEP files and the old engine's of the same primitives with Gmsh and compares them.
- `brep_verification()`: its rows of the verification report (benchmark 58).

Not built yet: Booleans (G5), blends (G6), reading other programs' STEP files beyond our own
entities (G7); a profile with holes cannot be revolved yet (it would leave a hollow inside).

It is not used by the window yet: the first features (G4) come next. Units are SI
(metres, radians) for the engine; the adapter works in the window's millimetres and degrees.
Pure Rust; its dependencies are serde and serde_json.

## Clean room

This engine is written from the published methods below and from first principles. Whoever
works on it does not open, read or copy the code of the geometry engine in `geometry/` (or
`crates/cad/src/`, which drives it), nor any other geometry engine's source. Black-box results of
the old engine (volumes, areas, counts) may be used for comparison.

## Sources

For the boundary representation: M. Mäntylä, *An Introduction to Solid Modeling* (1988); B. G.
Baumgart, "A polyhedron representation for computer vision" (1975), the winged edge; I. Stroud,
*Boundary Representation Modelling Techniques* (2006); B. Mirtich, "Fast and accurate computation
of polyhedral mass properties", *Journal of Graphics Tools* 1 (1996); G. H. Meisters, "Polygons
have ears" (1975) and D. Eberly, "Triangulation by ear clipping" (2008); M.-C. Rivara on
longest-edge bisection (1984); ISO 10303-21 and the AP214 schema.

For the sketcher: R. Light and D. Gossard, "Modification of geometric models through
variational geometry", *Computer-Aided Design* 14 (1982); J. C. Owen, "Algebraic solution for
geometry from dimensional constraints" (1991); W. Bouma, I. Fudos, C. Hoffmann, J. Cai and R.
Paige, "A geometric constraint solver", *Computer-Aided Design* 27 (1995); C. Hoffmann, A.
Lomonosov and M. Sitharam on decomposition plans (2001); J. Nocedal and S. Wright, *Numerical
Optimization*, 2nd ed. (2006): Newton and Gauss–Newton (ch. 10–11), the null-space method and
SQP (ch. 16, 18); G. Golub and C. Van Loan, *Matrix Computations*, 4th ed. (2013): Householder QR,
rank deficiency, Jacobi; M. de Berg et al., *Computational Geometry* (2008): planar graphs and
their faces; Piegl and Tiller §9.2 for fit-point splines.

For the foundations:

- L. Piegl and W. Tiller, *The NURBS Book*, 2nd ed. (1997): basis functions (A2.1–A2.3), curve
  and surface points and derivatives (A3.6, A4.1–A4.4), knot insertion (A5.1), point inversion
  (§6.1), exact conics (A7.1, §7.3), surfaces of revolution (§8.5).
- M. P. do Carmo, *Differential Geometry of Curves and Surfaces* (1976): curvature of curves
  (§1.5), the fundamental forms and the Gaussian and mean curvatures (§3.3).
- C. M. Hoffmann, *Geometric and Solid Modeling* (1989): tolerances, quadric intersections.
- N. M. Patrikalakis and T. Maekawa, *Shape Interrogation for Computer Aided Design and
  Manufacturing* (2002): plane sections of the natural quadrics.
- M. Mäntylä, *An Introduction to Solid Modeling* (1988): the half-edge structure (ch. 10), the
  Euler operators (ch. 9, 11), sweeps and gluing (ch. 12).
- R. Piessens et al., *QUADPACK* (1983): the Gauss–Kronrod G7–K15 rule.
