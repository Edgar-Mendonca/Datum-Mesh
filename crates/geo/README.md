# datum-geo

Datum Mesh's own geometry engine, written by us. This is stage G1 (foundations) of
`docs/PLAN-GEOMETRY.md`:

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

It is not used by the window yet: the sketcher (G2) and the boundary representation (G3) come
next. Units are SI (metres, radians). Pure Rust; its only dependency is serde.

## Clean room

This engine is written from the published methods below and from first principles. Whoever
works on it does not open, read or copy the code of the geometry engine in `geometry/` (or
`crates/cad/src/`, which drives it), nor any other geometry engine's source. Black-box results of
the old engine (volumes, areas, counts) may be used for comparison.

## Sources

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
