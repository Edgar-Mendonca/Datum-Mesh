# Datum Mesh side by side with CalculiX

The same mesh, material, supports and loads solved by Datum Mesh 0.10.25 and by CalculiX (This is Version 2.21), an open solver run as a separate program for this check only. The CalculiX input is written from the mesh: pressures as CalculiX face loads, an edge force split 1/6, 2/3, 1/6 on each quadratic edge, so Datum Mesh's own load vectors are checked too. "Difference" is the largest difference of the movement at any node over the largest movement (for frequencies, the relative difference). Written by `cargo test -p datum-core --lib ccx -- --ignored` (`crates/core/src/ccx.rs`). SI units.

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
