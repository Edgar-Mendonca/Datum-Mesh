# Datum Mesh side by side with CalculiX

The same mesh, material, supports and loads solved by Datum Mesh 0.11.10 and by CalculiX (This is Version 2.21), an open solver run as a separate program for this check only. The CalculiX input is written from the mesh: pressures as CalculiX face loads, an edge force split 1/6, 2/3, 1/6 on each quadratic edge, so Datum Mesh's own load vectors are checked too. "Difference" is the largest difference of the movement at any node over the largest movement (for frequencies, the relative difference). Written by `cargo test -p datum-core --lib ccx -- --ignored` (`crates/core/src/ccx.rs`). SI units.

| Case | Quantity | Datum Mesh | CalculiX | Difference |
| --- | --- | --- | --- | --- |
| Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top | Largest movement (480 10-node tetrahedra, 1025 nodes) | 7.491883e-3 m | 7.491883e-3 m | 6.7e-8 |
| Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top | Largest movement (480 4-node tetrahedra, 189 nodes) | 3.894190e-3 m | 3.894189e-3 m | 1.3e-7 |
| Quarter thick cylinder a = 0.1, b = 0.2 m, 100 MPa inside, plane strain | Largest movement (576 10-node tetrahedra, 1105 nodes) | 9.535828e-5 m | 9.535815e-5 m | 8.3e-5 |
| Cantilever 1 × 0.1 × 0.1 m, 10-node tetrahedra, steel | Natural frequency 1 | 8.147984e1 Hz | 8.147985e1 Hz | 7.4e-8 |
| Cantilever 1 × 0.1 × 0.1 m, 10-node tetrahedra, steel | Natural frequency 2 | 8.151462e1 Hz | 8.151463e1 Hz | 8.7e-8 |
| Cantilever 1 × 0.1 × 0.1 m, 10-node tetrahedra, steel | Natural frequency 3 | 4.888190e2 Hz | 4.888198e2 Hz | 1.7e-6 |
| Cantilever 1 × 0.1 × 0.1 m, 10-node tetrahedra, steel | Natural frequency 4 | 4.891898e2 Hz | 4.891920e2 Hz | 4.4e-6 |
| L-bracket example, plane stress, 1.5 kN on its free end | Largest movement (1420 6-node triangles, 3007 nodes) | 1.055524e-3 m | 1.047820e-3 m | 7.4e-3 |
| L-bracket example, plane strain, 1.5 kN on its free end | Largest movement (1420 6-node triangles, 3007 nodes) | 9.594577e-6 m | 9.594577e-6 m | 9.9e-8 |
| Pressure vessel example, axisymmetric, 2 MPa inside | Largest movement (895 6-node triangles, 2036 nodes) | 9.470797e-6 m | 9.470141e-6 m | 1.5e-4 |

The plane-stress L-bracket differs by 0.7 %: CalculiX solves a plane part as a slice of 3D elements as thick as the part, so along the clamped edge the slice cannot thin as plane stress lets it, and it is a little stiffer there. The same bracket in plane strain, where that slice is exact, agrees to the digits shown.

Not compared here: stresses (CalculiX prints them at its integration points, Datum Mesh at the nodes, smoothed), plasticity, contact, large movement and dynamics.

## Convergence on a smooth problem

The quarter thick cylinder (a = 0.1, b = 0.2 m, plane strain, 100 MPa inside) on meshes 2, 4, 8 (and 16) elements through the wall, each program's largest error of the radial movement against Lamé's answer, over the bore's movement, and the order it falls at between meshes.

| Elements | Through the wall | Datum Mesh error | CalculiX error | Datum Mesh order | CalculiX order |
| --- | --- | --- | --- | --- | --- |
| 4-node | 2 | 2.367e-1 | 2.367e-1 |  |  |
| 4-node | 4 | 8.710e-2 | 8.710e-2 | 1.44 | 1.44 |
| 4-node | 8 | 2.777e-2 | 2.777e-2 | 1.65 | 1.65 |
| 4-node | 16 | 8.739e-3 | 8.739e-3 | 1.67 | 1.67 |
| 10-node | 2 | 6.979e-3 | 6.965e-3 |  |  |
| 10-node | 4 | 1.198e-3 | 1.197e-3 | 2.54 | 2.54 |
| 10-node | 8 | 2.556e-4 | 2.530e-4 | 2.23 | 2.24 |

## Hexahedra (0.11.2)

The same comparison on hexahedral meshes: Datum Mesh's 8-node brick with full integration against CalculiX's C3D8, its 8-node brick with incompatible modes (the default) against C3D8I, and its 20-node brick against C3D20 (both 3 × 3 × 3 Gauss points). The distorted cantilever has every inner node moved off the grid, so no element is a parallelepiped.

| Case | Quantity | Datum Mesh | CalculiX | Difference |
| --- | --- | --- | --- | --- |
| Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top | Largest movement (80 8-node hexahedra, 189 nodes) — 8-node bricks, full integration (C3D8) | 6.582232e-3 m | 6.582232e-3 m | 7.3e-8 |
| Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top | Largest movement (80 8-node hexahedra, 189 nodes) — 8-node bricks, incompatible modes (C3D8I) | 7.473595e-3 m | 7.473594e-3 m | 6.5e-8 |
| Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top | Largest movement (80 20-node hexahedra, 621 nodes) — 20-node bricks (C3D20) | 7.496811e-3 m | 7.496811e-3 m | 6.7e-8 |
| Cantilever 1 × 0.1 × 0.1 m, distorted mesh, fixed at one end, 1 MPa on its top | Largest movement (80 8-node hexahedra, 189 nodes) — 8-node bricks, full integration (C3D8) | 6.578387e-3 m | 6.578387e-3 m | 7.6e-8 |
| Cantilever 1 × 0.1 × 0.1 m, distorted mesh, fixed at one end, 1 MPa on its top | Largest movement (80 8-node hexahedra, 189 nodes) — 8-node bricks, incompatible modes (C3D8I) | 7.470175e-3 m | 7.471376e-3 m | 4.0e-4 |
| Cantilever 1 × 0.1 × 0.1 m, distorted mesh, fixed at one end, 1 MPa on its top | Largest movement (80 20-node hexahedra, 621 nodes) — 20-node bricks (C3D20) | 7.495844e-3 m | 7.495844e-3 m | 6.6e-8 |
| Quarter thick cylinder a = 0.1, b = 0.2 m, 100 MPa inside, plane strain (C3D20) | Largest movement (32 20-node hexahedra, 287 nodes) | 9.532929e-5 m | 9.532929e-5 m | 6.5e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 1 — 8-node bricks, full integration (C3D8) | 8.696241e1 Hz | 8.696241e1 Hz | 2.8e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 2 — 8-node bricks, full integration (C3D8) | 8.696241e1 Hz | 8.696241e1 Hz | 2.8e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 3 — 8-node bricks, full integration (C3D8) | 5.246154e2 Hz | 5.246154e2 Hz | 7.6e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 4 — 8-node bricks, full integration (C3D8) | 5.246154e2 Hz | 5.246154e2 Hz | 7.6e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 1 — 8-node bricks, incompatible modes (C3D8I) | 8.161907e1 Hz | 8.163312e1 Hz | 1.7e-4 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 2 — 8-node bricks, incompatible modes (C3D8I) | 8.161907e1 Hz | 8.163312e1 Hz | 1.7e-4 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 3 — 8-node bricks, incompatible modes (C3D8I) | 4.942369e2 Hz | 4.928339e2 Hz | 2.8e-3 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 4 — 8-node bricks, incompatible modes (C3D8I) | 4.942369e2 Hz | 4.928339e2 Hz | 2.8e-3 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 1 — 20-node bricks (C3D20) | 8.146741e1 Hz | 8.146741e1 Hz | 3.6e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 2 — 20-node bricks (C3D20) | 8.146741e1 Hz | 8.146741e1 Hz | 3.6e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 3 — 20-node bricks (C3D20) | 4.887718e2 Hz | 4.887718e2 Hz | 6.5e-8 |
| Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end | Natural frequency 4 — 20-node bricks (C3D20) | 4.887718e2 Hz | 4.887718e2 Hz | 6.5e-8 |

On the regular meshes the full-integration and 20-node bricks agree with CalculiX's to rounding, movements and frequencies; the incompatible-mode bricks agree too, since on parallelepipeds every form of the nine modes is the same element. On the distorted mesh the incompatible-mode bricks are compared but not required to agree: the modes can be corrected for distortion in more than one published way (Datum Mesh uses Taylor, Beresford and Wilson's, which passes the patch test on any shape, benchmark 48), and the table says how far apart the two forms are there.

The incompatible-mode bricks' natural frequencies differ from C3D8I's by 0.02 to 0.3 %, some above and some below, although their stiffness agrees to rounding (the static rows). Datum Mesh condenses the nine modes out of the stiffness and gives them no mass: its mass is the 8-node brick's own, which with full integration gives C3D8's frequencies to rounding. How CalculiX's C3D8I enters a frequency solve is not known here, so this difference is recorded, not resolved; Datum Mesh's frequencies are checked against the exact axial frequencies of a bar in benchmark 48.
