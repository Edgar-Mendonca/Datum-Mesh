# Datum Mesh's bricks side by side with Gmsh's meshes

Datum Mesh 0.11.5's own hex mesher (mapped and swept bricks) against Gmsh 4.12.1, an open mesher run as a separate program: its transfinite hexahedra (two passes, for solids that are blocks of six four-sided faces) and its tetrahedra. Each solid of the hex mesher's corpus is made by the geometry engine and meshed in both orders at the corpus's element size; then four problems with known answers are meshed at several sizes by each and solved by Datum Mesh. Written by `cargo test -p datum-cad --release gmsh_side_by_side -- --ignored` (`crates/cad/src/compare.rs`). Times are wall-clock on the machine that wrote the record (meshing includes writing the solids out and reading the mesh back; Gmsh's includes starting the program) and will differ elsewhere. SI units.

## The corpus, meshed three ways

Scaled Jacobian (SJ): 1 for a perfect element, at corner nodes. Aspect: the longest edge over the shortest of each element. Volume error: the mesh's volume against the solid's exact one. A refusal is the mesher's own reason, shortened.

| Solid | Order | Mesher | Elements | Nodes | SJ smallest | SJ mean | Aspect mean | Aspect largest | Volume error | Time (s) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Cube 20 mm | linear | Datum Mesh bricks | 64 | 125 | 1.000 | 1.000 | 1.00 | 1.00 | 8.5e-16 | 0.00 |
| Cube 20 mm | linear | Gmsh transfinite bricks | 64 | 125 | 1.000 | 1.000 | 1.00 | 1.00 | 1.1e-15 | 0.17 |
| Cube 20 mm | linear | Gmsh tetrahedra | 1126 | 340 | 0.188 | 0.598 | 1.54 | 4.07 | 1.3e-15 | 0.15 |
| Cube 20 mm | quadratic | Datum Mesh bricks | 64 | 425 | 1.000 | 1.000 | 1.00 | 1.00 | 6.4e-16 | 0.00 |
| Cube 20 mm | quadratic | Gmsh transfinite bricks | 64 | 425 | 1.000 | 1.000 | 1.00 | 1.00 | 0.0e0 | 0.25 |
| Cube 20 mm | quadratic | Gmsh tetrahedra | 1126 | 2075 | 0.188 | 0.598 | 1.54 | 4.07 | 1.7e-15 | 0.21 |
| Block 100 × 20 × 20 mm | linear | Datum Mesh bricks | 320 | 525 | 1.000 | 1.000 | 1.00 | 1.00 | 2.5e-15 | 0.01 |
| Block 100 × 20 × 20 mm | linear | Gmsh transfinite bricks | 320 | 525 | 1.000 | 1.000 | 1.00 | 1.00 | 8.5e-16 | 0.17 |
| Block 100 × 20 × 20 mm | linear | Gmsh tetrahedra | 1841 | 559 | 0.235 | 0.574 | 1.60 | 3.84 | 3.4e-16 | 0.19 |
| Block 100 × 20 × 20 mm | quadratic | Datum Mesh bricks | 320 | 1865 | 1.000 | 1.000 | 1.00 | 1.00 | 1.7e-15 | 0.02 |
| Block 100 × 20 × 20 mm | quadratic | Gmsh transfinite bricks | 320 | 1865 | 1.000 | 1.000 | 1.00 | 1.00 | 8.5e-16 | 0.28 |
| Block 100 × 20 × 20 mm | quadratic | Gmsh tetrahedra | 1841 | 3418 | 0.235 | 0.574 | 1.60 | 3.84 | 3.4e-16 | 0.23 |
| L 40 × 30 mm, 10 wide, 10 thick | linear | Datum Mesh bricks | 384 | 625 | 1.000 | 1.000 | 1.00 | 1.00 | 6.2e-15 | 0.01 |
| L 40 × 30 mm, 10 wide, 10 thick | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| L 40 × 30 mm, 10 wide, 10 thick | linear | Gmsh tetrahedra | 2147 | 659 | 0.229 | 0.582 | 1.56 | 4.17 | 2.8e-16 | 0.19 |
| L 40 × 30 mm, 10 wide, 10 thick | quadratic | Datum Mesh bricks | 384 | 2225 | 1.000 | 1.000 | 1.00 | 1.00 | 7.1e-15 | 0.03 |
| L 40 × 30 mm, 10 wide, 10 thick | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| L 40 × 30 mm, 10 wide, 10 thick | quadratic | Gmsh tetrahedra | 2147 | 4006 | 0.229 | 0.582 | 1.56 | 4.17 | 7.1e-16 | 0.23 |
| Quarter ring, radii 20 and 40 mm, 15 thick | linear | Datum Mesh bricks | 160 | 270 | 0.995 | 0.995 | 1.57 | 1.99 | 6.4e-3 | 0.02 |
| Quarter ring, radii 20 and 40 mm, 15 thick | linear | Gmsh transfinite bricks | 280 | 450 | 0.998 | 0.998 | 1.28 | 1.62 | 2.1e-3 | 0.19 |
| Quarter ring, radii 20 and 40 mm, 15 thick | linear | Gmsh tetrahedra | 1286 | 395 | 0.167 | 0.586 | 1.57 | 5.52 | 2.9e-5 | 0.20 |
| Quarter ring, radii 20 and 40 mm, 15 thick | quadratic | Datum Mesh bricks | 160 | 951 | 0.995 | 0.995 | 1.57 | 1.99 | 3.1e-6 | 0.02 |
| Quarter ring, radii 20 and 40 mm, 15 thick | quadratic | Gmsh transfinite bricks | 280 | 1605 | 0.998 | 0.998 | 1.28 | 1.62 | 3.3e-7 | 0.24 |
| Quarter ring, radii 20 and 40 mm, 15 thick | quadratic | Gmsh tetrahedra | 1286 | 2401 | 0.167 | 0.586 | 1.57 | 5.52 | 4.6e-7 | 0.25 |
| Cylinder Ø20 × 100 mm | linear | Datum Mesh bricks | 3360 | 3977 | 0.707 | 0.951 | 1.85 | 2.12 | 1.1e-2 | 0.08 |
| Cylinder Ø20 × 100 mm | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Cylinder Ø20 × 100 mm | linear | Gmsh tetrahedra | 9760 | 2302 | 0.196 | 0.607 | 1.55 | 4.34 | 7.7e-3 | 0.50 |
| Cylinder Ø20 × 100 mm | quadratic | Datum Mesh bricks | 3360 | 15237 | 0.707 | 0.951 | 1.85 | 2.12 | 9.8e-6 | 0.26 |
| Cylinder Ø20 × 100 mm | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Cylinder Ø20 × 100 mm | quadratic | Gmsh tetrahedra | 9760 | 15708 | 0.196 | 0.607 | 1.55 | 4.34 | 4.5e-6 | 0.65 |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | linear | Datum Mesh bricks | 3264 | 4335 | 0.998 | 0.998 | 1.23 | 1.42 | 2.5e-3 | 0.07 |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | linear | Gmsh tetrahedra | 19916 | 4839 | 0.199 | 0.611 | 1.54 | 4.03 | 2.0e-5 | 0.93 |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | quadratic | Datum Mesh bricks | 3264 | 16218 | 0.998 | 0.998 | 1.23 | 1.42 | 4.8e-7 | 0.29 |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Tube, radii 20 and 30 mm, 40 tall (full revolve) | quadratic | Gmsh tetrahedra | 19916 | 32677 | 0.199 | 0.611 | 1.54 | 4.03 | 1.2e-7 | 1.44 |
| Ring with cone-shaped ends (full revolve) | linear | Datum Mesh bricks | 3968 | 5270 | 0.893 | 0.893 | 1.19 | 1.30 | 1.7e-3 | 0.17 |
| Ring with cone-shaped ends (full revolve) | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Ring with cone-shaped ends (full revolve) | linear | Gmsh tetrahedra | 20052 | 4868 | 0.139 | 0.606 | 1.55 | 5.62 | 2.5e-5 | 0.94 |
| Ring with cone-shaped ends (full revolve) | quadratic | Datum Mesh bricks | 3968 | 19716 | 0.893 | 0.893 | 1.19 | 1.30 | 2.2e-7 | 0.33 |
| Ring with cone-shaped ends (full revolve) | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Ring with cone-shaped ends (full revolve) | quadratic | Gmsh tetrahedra | 20052 | 32915 | 0.139 | 0.606 | 1.55 | 5.62 | 1.1e-7 | 1.25 |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | linear | Datum Mesh bricks | 1792 | 3648 | 0.995 | 0.995 | 1.30 | 1.57 | 6.5e-3 | 0.59 |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | linear | Gmsh tetrahedra | 12074 | 4024 | 0.217 | 0.670 | 1.44 | 5.16 | 7.1e-5 | 1.26 |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | quadratic | Datum Mesh bricks | 1792 | 12704 | 0.995 | 0.995 | 1.30 | 1.57 | 3.3e-6 | 0.56 |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| 90° pipe elbow, Ø120 × 10 mm wall, bend radius 300 | quadratic | Gmsh tetrahedra | 12074 | 24146 | 0.217 | 0.670 | 1.44 | 5.16 | 1.3e-6 | 1.66 |
| A box on a box the full depth (T outline) | linear | Datum Mesh bricks | 216 | 378 | 1.000 | 1.000 | 1.00 | 1.00 | 2.4e-15 | 0.01 |
| A box on a box the full depth (T outline) | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| A box on a box the full depth (T outline) | linear | Gmsh tetrahedra | 1258 | 409 | 0.204 | 0.600 | 1.52 | 3.95 | 8.8e-16 | 0.19 |
| A box on a box the full depth (T outline) | quadratic | Datum Mesh bricks | 216 | 1325 | 1.000 | 1.000 | 1.00 | 1.00 | 2.1e-15 | 0.02 |
| A box on a box the full depth (T outline) | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| A box on a box the full depth (T outline) | quadratic | Gmsh tetrahedra | 1258 | 2428 | 0.204 | 0.600 | 1.52 | 3.95 | 1.3e-15 | 0.21 |
| Plate 80 × 50 × 10 mm with a Ø20 hole | linear | Datum Mesh bricks | 288 | 448 | 0.414 | 0.757 | 3.16 | 6.98 | 2.2e-3 | 0.02 |
| Plate 80 × 50 × 10 mm with a Ø20 hole | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Plate 80 × 50 × 10 mm with a Ø20 hole | linear | Gmsh tetrahedra | 3254 | 1002 | 0.199 | 0.578 | 1.56 | 4.14 | 1.7e-3 | 0.28 |
| Plate 80 × 50 × 10 mm with a Ø20 hole | quadratic | Datum Mesh bricks | 288 | 1616 | 0.414 | 0.757 | 3.16 | 6.98 | 4.3e-6 | 0.04 |
| Plate 80 × 50 × 10 mm with a Ø20 hole | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Plate 80 × 50 × 10 mm with a Ø20 hole | quadratic | Gmsh tetrahedra | 3254 | 6113 | 0.199 | 0.578 | 1.56 | 4.14 | 2.6e-6 | 0.36 |
| Cone Ø40 × 40 mm | linear | Datum Mesh bricks | refused: Body1 comes to a point (Body1/F2:side:l2 closes to its tip, as a cone does): bricks there would be flat, so it is refused | | | | | | |  |
| Cone Ø40 × 40 mm | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Cone Ø40 × 40 mm | linear | Gmsh tetrahedra | 2453 | 712 | 0.096 | 0.547 | 1.64 | 7.60 | 8.5e-3 | 0.39 |
| Cone Ø40 × 40 mm | quadratic | Datum Mesh bricks | refused: Body1 comes to a point (Body1/F2:side:l2 closes to its tip, as a cone does): bricks there would be flat, so it is refused | | | | | | |  |
| Cone Ø40 × 40 mm | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Cone Ø40 × 40 mm | quadratic | Gmsh tetrahedra | 2453 | 4431 | 0.090 | 0.547 | 1.64 | 7.79 | 9.9e-6 | 0.46 |
| A box on a smaller box, narrower both ways | linear | Datum Mesh bricks | refused: Body1 cannot be meshed in bricks by mapping or sweeping: no two faces of it are joined all round by four-sided faces, so it cannot be swept from one to … | | | | | | |  |
| A box on a smaller box, narrower both ways | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| A box on a smaller box, narrower both ways | linear | Gmsh tetrahedra | 943 | 314 | 0.219 | 0.604 | 1.54 | 3.84 | 6.8e-16 | 0.19 |
| A box on a smaller box, narrower both ways | quadratic | Datum Mesh bricks | refused: Body1 cannot be meshed in bricks by mapping or sweeping: no two faces of it are joined all round by four-sided faces, so it cannot be swept from one to … | | | | | | |  |
| A box on a smaller box, narrower both ways | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| A box on a smaller box, narrower both ways | quadratic | Gmsh tetrahedra | 943 | 1845 | 0.219 | 0.604 | 1.54 | 3.84 | 5.1e-16 | 0.19 |
| Triangular prism | linear | Datum Mesh bricks | refused: Body1 cannot be meshed in bricks by mapping or sweeping: Body1/F2:top has 3 corners and is not a rectangle-cornered outline, a disc, a ring or a plate … | | | | | | |  |
| Triangular prism | linear | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Triangular prism | linear | Gmsh tetrahedra | 492 | 181 | 0.188 | 0.538 | 1.66 | 3.92 | 9.9e-16 | 0.13 |
| Triangular prism | quadratic | Datum Mesh bricks | refused: Body1 cannot be meshed in bricks by mapping or sweeping: Body1/F2:top has 3 corners and is not a rectangle-cornered outline, a disc, a ring or a plate … | | | | | | |  |
| Triangular prism | quadratic | Gmsh transfinite bricks | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | |  |
| Triangular prism | quadratic | Gmsh tetrahedra | 492 | 1021 | 0.188 | 0.538 | 1.66 | 3.92 | 4.2e-16 | 0.13 |

In bricks, Datum Mesh's mesher meshed 10 of the 13 solids (cube, block, l, qring, cylinder, tube, ring, elbow, steps, plate); Gmsh's transfinite mapping meshed 3 (cube, block, qring). Gmsh meshed every solid in tetrahedra.

## Known answers against the number of equations

Each problem meshed by each mesher at each element size (mm), solved by Datum Mesh. Equations: the unknowns solved for, after the supports. Error: the answer's difference from the known one, over the known one.

### Cantilever 100 × 20 × 20 mm, fixed at one end, 1 kN across the other

Known answer: Timoshenko beam: PL³/3EI + PL/(κGA), κ = 5/6 = 1.257268e-4 m. The beam formula leaves out what the fixed end does in 3D (it holds the section from narrowing as it bends there, so the solid is a little stiffer): every mesher's finest meshes agree with each other far better than with the formula, so its error cannot fall much under about 1.3 % on this short cantilever (L/h = 5), and the summary counts to 2 % and 1.3 %.

| Mesher | Order | Size (mm) | Elements | Nodes | Equations | SJ smallest | Mesh (s) | Solve (s) | Answer | Error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Datum Mesh bricks | linear | 10 | 40 | 99 | 270 | 1.000 | 0.00 | 0.00 | 1.222644e-4 | 2.75e-2 |
| Datum Mesh bricks | linear | 5 | 320 | 525 | 1500 | 1.000 | 0.01 | 0.03 | 1.234387e-4 | 1.82e-2 |
| Datum Mesh bricks | linear | 3.3 | 1080 | 1519 | 4410 | 1.000 | 0.01 | 0.11 | 1.237891e-4 | 1.54e-2 |
| Datum Mesh bricks | linear | 2.5 | 2560 | 3321 | 9720 | 1.000 | 0.02 | 0.29 | 1.239442e-4 | 1.42e-2 |
| Datum Mesh bricks | quadratic | 10 | 40 | 321 | 900 | 1.000 | 0.00 | 0.01 | 1.233290e-4 | 1.91e-2 |
| Datum Mesh bricks | quadratic | 5 | 320 | 1865 | 5400 | 1.000 | 0.02 | 0.19 | 1.239337e-4 | 1.43e-2 |
| Datum Mesh bricks | quadratic | 3.3 | 1080 | 5593 | 16380 | 1.000 | 0.06 | 0.80 | 1.240759e-4 | 1.31e-2 |
| Datum Mesh bricks | quadratic | 2.5 | 2560 | 12465 | 36720 | 1.000 | 0.14 | 2.28 | 1.241374e-4 | 1.26e-2 |
| Gmsh transfinite bricks | linear | 10 | 40 | 99 | 270 | 1.000 | 0.17 | 0.00 | 1.222644e-4 | 2.75e-2 |
| Gmsh transfinite bricks | linear | 5 | 320 | 525 | 1500 | 1.000 | 0.17 | 0.03 | 1.234387e-4 | 1.82e-2 |
| Gmsh transfinite bricks | linear | 3.3 | 1080 | 1519 | 4410 | 1.000 | 0.19 | 0.09 | 1.237891e-4 | 1.54e-2 |
| Gmsh transfinite bricks | linear | 2.5 | 2560 | 3321 | 9720 | 1.000 | 0.21 | 0.28 | 1.239442e-4 | 1.42e-2 |
| Gmsh transfinite bricks | quadratic | 10 | 40 | 321 | 900 | 1.000 | 0.19 | 0.02 | 1.233290e-4 | 1.91e-2 |
| Gmsh transfinite bricks | quadratic | 5 | 320 | 1865 | 5400 | 1.000 | 0.22 | 0.16 | 1.239337e-4 | 1.43e-2 |
| Gmsh transfinite bricks | quadratic | 3.3 | 1080 | 5593 | 16380 | 1.000 | 0.31 | 0.83 | 1.240759e-4 | 1.31e-2 |
| Gmsh transfinite bricks | quadratic | 2.5 | 2560 | 12465 | 36720 | 1.000 | 0.46 | 2.45 | 1.241374e-4 | 1.26e-2 |
| Gmsh tetrahedra | linear | 10 | 254 | 110 | 294 | 0.235 | 0.13 | 0.00 | 6.948102e-5 | 4.47e-1 |
| Gmsh tetrahedra | linear | 5 | 1841 | 559 | 1584 | 0.235 | 0.19 | 0.03 | 1.037900e-4 | 1.74e-1 |
| Gmsh tetrahedra | linear | 3.3 | 5910 | 1527 | 4359 | 0.199 | 0.32 | 0.11 | 1.143116e-4 | 9.08e-2 |
| Gmsh tetrahedra | linear | 2.5 | 12669 | 2969 | 8613 | 0.188 | 0.51 | 0.22 | 1.180730e-4 | 6.09e-2 |
| Gmsh tetrahedra | quadratic | 10 | 254 | 579 | 1626 | 0.235 | 0.13 | 0.03 | 1.235286e-4 | 1.75e-2 |
| Gmsh tetrahedra | quadratic | 5 | 1841 | 3418 | 9939 | 0.235 | 0.21 | 0.26 | 1.239580e-4 | 1.41e-2 |
| Gmsh tetrahedra | quadratic | 3.3 | 5910 | 10008 | 29229 | 0.199 | 0.41 | 1.10 | 1.241181e-4 | 1.28e-2 |
| Gmsh tetrahedra | quadratic | 2.5 | 12669 | 20332 | 59925 | 0.188 | 0.79 | 3.43 | 1.241439e-4 | 1.26e-2 |

### Thick cylinder quarter, radii 20 and 40 mm, 15 thick, 10 MPa inside, plane strain

Known answer: Lamé: u(a) = (1+ν) a p [(1−2ν) a² + b²] / [E (b² − a²)] = 1.854244e-6 m.

| Mesher | Order | Size (mm) | Elements | Nodes | Equations | SJ smallest | Mesh (s) | Solve (s) | Answer | Error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Datum Mesh bricks | linear | 8 | 24 | 60 | 116 | 0.981 | 0.02 | 0.00 | 1.828578e-6 | 1.38e-2 |
| Datum Mesh bricks | linear | 4 | 160 | 270 | 642 | 0.995 | 0.02 | 0.01 | 1.844630e-6 | 5.18e-3 |
| Datum Mesh bricks | linear | 2 | 1280 | 1683 | 4477 | 0.999 | 0.03 | 0.12 | 1.851797e-6 | 1.32e-3 |
| Datum Mesh bricks | quadratic | 8 | 24 | 193 | 419 | 0.981 | 0.02 | 0.01 | 1.854106e-6 | 7.41e-5 |
| Datum Mesh bricks | quadratic | 4 | 160 | 951 | 2401 | 0.995 | 0.03 | 0.07 | 1.854221e-6 | 1.26e-5 |
| Datum Mesh bricks | quadratic | 2 | 1280 | 6293 | 17259 | 0.999 | 0.10 | 0.96 | 1.854243e-6 | 7.38e-7 |
| Gmsh transfinite bricks | linear | 8 | 42 | 96 | 200 | 0.994 | 0.18 | 0.00 | 1.828578e-6 | 1.38e-2 |
| Gmsh transfinite bricks | linear | 4 | 280 | 450 | 1110 | 0.998 | 0.18 | 0.02 | 1.844630e-6 | 5.18e-3 |
| Gmsh transfinite bricks | linear | 2 | 2240 | 2871 | 7777 | 1.000 | 0.22 | 0.22 | 1.851797e-6 | 1.32e-3 |
| Gmsh transfinite bricks | quadratic | 8 | 42 | 316 | 722 | 0.994 | 0.21 | 0.02 | 1.853964e-6 | 1.51e-4 |
| Gmsh transfinite bricks | quadratic | 4 | 280 | 1605 | 4159 | 0.998 | 0.24 | 0.13 | 1.854228e-6 | 8.82e-6 |
| Gmsh transfinite bricks | quadratic | 2 | 2240 | 10805 | 30027 | 1.000 | 0.42 | 2.11 | 1.854246e-6 | 1.14e-6 |
| Gmsh tetrahedra | linear | 8 | 504 | 188 | 408 | 0.182 | 0.14 | 0.01 | 1.818650e-6 | 1.92e-2 |
| Gmsh tetrahedra | linear | 4 | 1286 | 395 | 921 | 0.167 | 0.19 | 0.01 | 1.831832e-6 | 1.21e-2 |
| Gmsh tetrahedra | linear | 2 | 8973 | 2109 | 5436 | 0.191 | 0.46 | 0.15 | 1.853691e-6 | 2.98e-4 |
| Gmsh tetrahedra | quadratic | 8 | 504 | 1054 | 2628 | 0.182 | 0.18 | 0.05 | 1.857372e-6 | 1.69e-3 |
| Gmsh tetrahedra | quadratic | 4 | 1286 | 2401 | 6263 | 0.167 | 0.23 | 0.16 | 1.856215e-6 | 1.06e-3 |
| Gmsh tetrahedra | quadratic | 2 | 8973 | 14427 | 39937 | 0.191 | 0.66 | 2.11 | 1.854555e-6 | 1.68e-4 |

### Steel rod Ø10 × 200 mm fixed at one end: first natural frequency

Known answer: Euler–Bernoulli cantilever: (1.8751²/2πL²)√(EI/ρA) = 1.786144e2 Hz.

| Mesher | Order | Size (mm) | Elements | Nodes | Equations | SJ smallest | Mesh (s) | Solve (s) | Answer | Error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Datum Mesh bricks | linear | 5 | 480 | 697 | 2040 | 0.707 | 0.04 | 0.06 | 1.713157e2 | 4.09e-2 |
| Datum Mesh bricks | linear | 2.5 | 1680 | 2268 | 6720 | 0.707 | 0.06 | 0.23 | 1.752152e2 | 1.90e-2 |
| Datum Mesh bricks | linear | 1.7 | 5310 | 6664 | 19824 | 0.707 | 0.09 | 1.16 | 1.775183e2 | 6.14e-3 |
| Datum Mesh bricks | quadratic | 5 | 480 | 2525 | 7440 | 0.707 | 0.08 | 0.49 | 1.788537e2 | 1.34e-3 |
| Datum Mesh bricks | quadratic | 2.5 | 1680 | 8396 | 24960 | 0.707 | 0.14 | 1.61 | 1.787686e2 | 8.63e-4 |
| Datum Mesh bricks | quadratic | 1.7 | 5310 | 25172 | 75048 | 0.707 | 0.35 | 7.18 | 1.787462e2 | 7.38e-4 |
| Gmsh transfinite bricks | linear | 5 | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | | | |
| Gmsh transfinite bricks | quadratic | 5 | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | | | |
| Gmsh tetrahedra | linear | 5 | 4769 | 1427 | 4209 | 0.229 | 0.34 | 0.13 | 1.959790e2 | 9.72e-2 |
| Gmsh tetrahedra | linear | 2.5 | 5461 | 1606 | 4734 | 0.208 | 0.45 | 0.17 | 1.941850e2 | 8.72e-2 |
| Gmsh tetrahedra | linear | 1.7 | 16444 | 4107 | 12168 | 0.175 | 0.92 | 0.54 | 1.878567e2 | 5.17e-2 |
| Gmsh tetrahedra | quadratic | 5 | 4769 | 8740 | 25977 | 0.229 | 0.47 | 1.38 | 1.787665e2 | 8.51e-4 |
| Gmsh tetrahedra | quadratic | 2.5 | 5461 | 9909 | 29439 | 0.208 | 0.54 | 1.66 | 1.787563e2 | 7.94e-4 |
| Gmsh tetrahedra | quadratic | 1.7 | 16444 | 27330 | 81444 | 0.175 | 1.26 | 4.87 | 1.787306e2 | 6.50e-4 |

### The brick tube example: steel tube Ø60 × 10 mm wall, 200 tall, fixed at its base, 2 kN sideways at the top

Known answer: Timoshenko beam with Cowper's (1966) shear coefficient of a thick tube = 5.665133e-5 m.

| Mesher | Order | Size (mm) | Elements | Nodes | Equations | SJ smallest | Mesh (s) | Solve (s) | Answer | Error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Datum Mesh bricks | linear | 10 | 260 | 546 | 1560 | 0.971 | 0.07 | 0.05 | 6.050511e-5 | 6.80e-2 |
| Datum Mesh bricks | linear | 5 | 2000 | 3075 | 9000 | 0.992 | 0.11 | 0.20 | 5.760893e-5 | 1.69e-2 |
| Datum Mesh bricks | linear | 3.3 | 6954 | 9424 | 27816 | 0.997 | 0.14 | 0.87 | 5.704463e-5 | 6.94e-3 |
| Datum Mesh bricks | quadratic | 10 | 260 | 1885 | 5460 | 0.971 | 0.09 | 0.13 | 5.650213e-5 | 2.63e-3 |
| Datum Mesh bricks | quadratic | 5 | 2000 | 11200 | 33000 | 0.992 | 0.20 | 1.51 | 5.659680e-5 | 9.62e-4 |
| Datum Mesh bricks | quadratic | 3.3 | 6954 | 35188 | 104310 | 0.997 | 0.54 | 7.82 | 5.662451e-5 | 4.73e-4 |
| Gmsh transfinite bricks | linear | 10 | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | | | |
| Gmsh transfinite bricks | quadratic | 10 | refused: Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept | | | | | | | | |
| Gmsh tetrahedra | linear | 10 | 2311 | 795 | 2286 | 0.237 | 0.30 | 0.04 | 5.329640e-5 | 5.92e-2 |
| Gmsh tetrahedra | linear | 5 | 14911 | 4076 | 11880 | 0.191 | 0.75 | 0.31 | 5.535768e-5 | 2.28e-2 |
| Gmsh tetrahedra | linear | 3.3 | 47879 | 11367 | 33396 | 0.180 | 2.16 | 1.12 | 5.596718e-5 | 1.21e-2 |
| Gmsh tetrahedra | quadratic | 10 | 2311 | 4696 | 13788 | 0.237 | 0.31 | 0.30 | 5.648435e-5 | 2.95e-3 |
| Gmsh tetrahedra | quadratic | 5 | 14911 | 26216 | 77448 | 0.191 | 1.24 | 3.47 | 5.659344e-5 | 1.02e-3 |
| Gmsh tetrahedra | quadratic | 3.3 | refused: The mesh has 77898 nodes; Datum Mesh solves up to 66000 (200 000 unknowns) | | | | | | | | |

## Fewest equations to reach the known answer

For each problem, the fewest equations with which each mesher and order came within the error shown of the known answer (1 % and 0.1 %; for the cantilever 2 % and 1.3 %, as said above), among the meshes above ("not reached": none of its meshes did; "refused" rows count as not reached).

| Problem | Datum bricks, 8-node | Datum bricks, 20-node | Gmsh bricks, 8-node | Gmsh bricks, 20-node | Gmsh tetrahedra, 4-node | Gmsh tetrahedra, 10-node |
| --- | --- | --- | --- | --- | --- | --- |
| **Cantilever 100 × 20 × 20 mm, fixed at one end, 1 kN across the other** | | | | | | |
| … within 2.0 % | 1500 | 900 | 1500 | 900 | not reached | 1626 |
| … within 1.3 % | not reached | 36720 | not reached | 36720 | not reached | 29229 |
| **Thick cylinder quarter, radii 20 and 40 mm, 15 thick, 10 MPa inside, plane strain** | | | | | | |
| … within 1.0 % | 642 | 419 | 1110 | 722 | 5436 | 2628 |
| … within 0.1 % | not reached | 419 | not reached | 722 | 5436 | 39937 |
| **Steel rod Ø10 × 200 mm fixed at one end: first natural frequency** | | | | | | |
| … within 1.0 % | 19824 | 7440 | not reached | not reached | not reached | 25977 |
| … within 0.1 % | not reached | 24960 | not reached | not reached | not reached | 25977 |
| **The brick tube example: steel tube Ø60 × 10 mm wall, 200 tall, fixed at its base, 2 kN sideways at the top** | | | | | | |
| … within 1.0 % | 27816 | 5460 | not reached | not reached | not reached | 13788 |
| … within 0.1 % | not reached | 33000 | not reached | not reached | not reached | not reached |

Not compared here: stresses, nonlinear and contact solves (bricks are solved linearly in this release), meshes of several solids at once, and meshing time at scale.
