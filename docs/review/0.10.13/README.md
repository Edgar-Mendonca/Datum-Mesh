# 0.10.13 review: one sketcher everywhere

All screenshots are from the real program, driven step by step on a virtual screen, 28 November 2026: a 2D part (plane stress) drawn with the sketcher, given a support and a pressure, then changed; and a 2D frame drawn with the sketcher.

| # | Screenshot | What it shows | What to look at |
|---|---|---|---|
| 1 | [01-2d-part-sketch-the-outline.png](01-2d-part-sketch-the-outline.png) | A blank 2D part, Geometry tab | **Sketch the Outline**, first on the ribbon; the older tools stay beside it |
| 2 | [02-sketcher-over-the-2d-view.png](02-sketcher-over-the-2d-view.png) | Sketch the Outline pressed | The same sketcher and panel as for 3D solids, over the 2D view |
| 3 | [03-square-with-hole-sketched.png](03-square-with-hole-sketched.png) | 100 × 80 (centre rectangle, sizes typed) and Ø40 at the centre | Fully defined, as in 0.10.11 |
| 4 | [04-finished-the-part.png](04-finished-the-part.png) | Finish Sketch | The part: Shape 1 (4 corners) and Hole 1, fitted in the view |
| 5 | [05-support-and-pressure.png](05-support-and-pressure.png) | Fixed on the left edge, 1 MPa on the top edge | As before 0.10.13 |
| 6 | [06-reopened-with-dimensions.png](06-reopened-with-dimensions.png) | Sketch the Outline again | The same sketch comes back with its dimensions and constraints (not redrawn without them) |
| 7 | [07-width-changed-to-120.png](07-width-changed-to-120.png) | 100 double-clicked, 120 typed | Wider, hole still centred |
| 8 | [08-pressure-followed-support-named.png](08-pressure-followed-support-named.png) | Finish Sketch | The pressure followed the top edge (it grew); both side edges moved, so the support had nowhere to go: the message names it and says Undo brings the old outline back |
| 9 | [09-2d-frame-sketch-members.png](09-2d-frame-sketch-members.png) | A blank 2D frame, Geometry › Sketch Members | The sheet opens about 12 m across, origin bottom left, metres under the pointer |
| 10 | [10-portal-drawn.png](10-portal-drawn.png) | A portal 4 m wide, 3 m high, drawn as one line chain | V and H held as drawn; 3 sizes still free |
| 11 | [11-three-beams-four-nodes.png](11-three-beams-four-nodes.png) | Finish Sketch | Three beams on four nodes, joined where they meet. ("1 error" at the bottom is the model check: no supports yet) |

## Done in 0.10.13
- 2D parts drawn with the sketcher; the sketch becomes the part's shapes and holes in one step to undo; supports, loads and finer mesh sizes follow their edges, and any that cannot is named.
- Reopening keeps the sketch's dimensions while the part is as the sketch left it.
- 2D frames drawn with the sketcher; lines become beams or truss bars, joined.
- While sketching: Ctrl+A selects the sketch's curves; the model's card stays hidden; the 2D view's own keys leave the sketch alone.
- Found on the way and fixed in 0.10.12 before it was released: Delete in a sketch could take away the sketch finished before it; Ctrl+Z in a sketch undid the model instead of the sketch.

## Not in this version (said plainly)
- Sizes typed in the sketcher are in millimetres, also for frames drawn in metres (type 4000 for 4 m).
- An axisymmetric part's sketch is not kept right of the axis by itself; the model check still warns.
- A support whose edge is gone is named and taken off; it is not yet kept as an item to repair. That is 0.10.14, together with the same for 3D solids after a new mesh.

## Checks that ran
- Core test: an outline redrawn wider keeps the left support and the top load, takes off the load on the moved edge, keeps the shape ids, and undoes in one step.
- Bridge test: a part with an arc edge and a hole goes into the sketcher and comes back the same (area, arc, hole); the same sketch is found again; a portal sketch becomes three members on four nodes.
- Window checks (Playwright): Sketch the Outline, the sheet over the 2D view, Finish with the message; Sketch Members and Finish for a 2D frame; all earlier checks.
- Real program under Xvfb: the steps in the table.
