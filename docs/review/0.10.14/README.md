# 0.10.14 review: nothing lost silently

All screenshots are from the real program, driven step by step on a virtual screen, 28 November 2026: a 3D solid (a 100 × 80 rectangle extruded 20 mm) held on a side face; its sketch then redrawn as a Ø60 circle, so that side face no longer exists.

| # | Screenshot | What it shows | What to look at |
|---|---|---|---|
| 1 | [1-support-on-the-side-face.png](1-support-on-the-side-face.png) | Fixed support on a side face of the extruded block | The tree names the face: Body1: Extrude1 side 2 |
| 2 | [2-side-redrawn-as-a-circle.png](2-side-redrawn-as-a-circle.png) | Edit Sketch, the rectangle deleted, a Ø60 circle drawn | The sketch panel says 2 sizes or positions are still free (the circle's centre) |
| 3 | [3-remeshed-support-kept-to-repair.png](3-remeshed-support-kept-to-repair.png) | Finish Sketch; the solid is a disc and is meshed again | The support is **not** taken off: it is under **Needs repair** in the tree, "was on Body1: Extrude1 side 2", and one message says so |
| 4 | [4-solve-refuses-and-says-why.png](4-solve-refuses-and-says-why.png) | F5 | The solve refuses: "support 3 was on Body1, side 2 of feature 2. Select each under Needs repair … Put on a Face, or delete it" |
| 5 | [5-the-repair-card.png](5-the-repair-card.png) | The item clicked in the tree | Its card: why it waits, **Put on a Face** and Delete |
| 6 | [6-put-back-on-a-face.png](6-put-back-on-a-face.png) | Put on a Face, then a click on the disc's flat end | The support is on Body1: Extrude1 top, the Needs repair branch is gone |
| 7 | [7-solved-after-repair.png](7-solved-after-repair.png) | F5 | Solved; balance shown. (No load was given in this check, so nothing moves: the warning says so) |
| 8 | [8-material-per-solid.png](8-material-per-solid.png) | Right-click Body1 in the tree › Material | Each solid's own material, or the model's; kept by the solid's name when it is meshed again |

The modes page (a Residual column per mode, the number of iterations, and a warning at the iteration limit) is checked in the window tests (`tests_ui/run.cjs`) with the engine's own results; it is not in these screenshots.

## Done in 0.10.14 (the standards review, FEA-01 to FEA-04)
- After a design change and a new mesh, supports, loads, contacts and finer mesh sizes follow their faces by name. One whose face is gone is kept to repair, never taken off quietly; nothing is solved until it is put on a face or deleted. A face that comes back (Undo) takes its items back.
- Materials per solid, kept by name on every new mesh; a material used by a solid cannot be deleted.
- Modes report how well they settled: residual ‖Kφ − λMφ‖ / ‖Kφ‖ for every mode (frames, 3D frames, parts, solids), the iteration count, and a warning at the limit or for a poor residual.
- Benchmark 44 (two materials end to end, exact) and 45 (a 1 MPa pressure sums to 10 kN; reactions 10 kN back; moments about the origin).
- The verification record is brought up to date: [docs/verification/0.10.14.md](../../verification/0.10.14.md), the first since 0.9.1, now stating the commit and platform it ran on.
- Found while checking: the new-mesh warning was shown twice (once as "Opened with repairs"), and the solve message used the face's internal name (Body1/F2:side:l2). Both fixed before release.

## Not in this version (said plainly)
- A finer mesh size on a lost face can only be deleted (Mesh settings), not put on a face.
- A contact with both faces gone is repaired one side at a time.
- Elements are given to solids by a box and ray test, so solids that overlap each other are not told apart.
