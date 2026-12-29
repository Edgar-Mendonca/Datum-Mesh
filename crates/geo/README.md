# datum-geo

Datum Mesh's own geometry engine, written by us: stages G1 (foundations) and G2 (the sketcher)
of `docs/PLAN-GEOMETRY.md`.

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

It is not used by the window yet: the boundary representation (G3) comes next. Units are SI
(metres, radians) for the engine; the adapter works in the window's millimetres and degrees.
Pure Rust; its dependencies are serde and serde_json.

## Clean room

This engine is written from the published methods below and from first principles. Whoever
works on it does not open, read or copy the code of the geometry engine in `geometry/` (or
`crates/cad/src/`, which drives it), nor any other geometry engine's source. Black-box results of
the old engine (volumes, areas, counts) may be used for comparison.

## Sources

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
- M. Mäntylä, *An Introduction to Solid Modeling* (1988): for the boundary representation to
  come (G3).
- R. Piessens et al., *QUADPACK* (1983): the Gauss–Kronrod G7–K15 rule.
