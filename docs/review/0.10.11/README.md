# 0.10.11 review: sketching that feels right

All screenshots are from the real program (the Datum Mesh window with its geometry engine), driven step by step on a virtual screen, 28 November 2026. The task is the one from your review: a square with a centred hole.

| # | Screenshot | What it shows | What to look at |
|---|---|---|---|
| 1 | [01-plane-menu-and-hint.png](01-plane-menu-and-hint.png) | A blank 3D solid. A click on the front plane opens a short menu instead of starting a sketch | The menu: New Sketch on the front (XZ), Look At, Plane at an Offset. The hint card now sits in the top corner with × and "Don't show again" |
| 2 | [02-empty-sketch-and-panel.png](02-empty-sketch-and-panel.png) | New Sketch chosen: the sheet faces the plane, the sketch panel is on the right, Rectangle ▾ open | The panel: "Nothing drawn yet", Draw as Normal or Construction, Show (dimensions, constraints, points, snap, constraints as I draw), Look At, Finish Sketch, Cancel |
| 3 | [03-typed-sizes.png](03-typed-sizes.png) | Rectangle · centre and corner, first click at the origin, then 100, Tab, 80 typed | The W and H boxes beside the pointer; the preview already has the typed size. Enter places it |
| 4 | [04-square-with-hole-fully-defined.png](04-square-with-hole-fully-defined.png) | A circle at the origin with Ø 40 typed | Dimensions drawn with extension lines and arrows (100, 80, Ø40); constraint icons H, V, M; the panel says **Fully defined** in green |
| 5 | [05-change-a-dimension.png](05-change-a-dimension.png) | Double-click on 100 | The value opens in place to change; the bottom line it measures is lit |
| 6 | [06-dimension-selected-in-panel.png](06-dimension-selected-in-panel.png) | 120 typed, Enter | The square is now 120 wide and the hole stays in the middle. The selected size shows in the panel with Make Reference and Delete |
| 7 | [07-point-at-a-constraint.png](07-point-at-a-constraint.png) | The pointer on the H icon at the top left | The top line it holds level lights up, with its name in a tip |
| 8 | [08-constraint-removed-one-free.png](08-constraint-removed-one-free.png) | The H icon clicked, Delete pressed | The top line turns blue (free to move) and the panel says "1 size or position still free" |
| 9 | [09-finished-and-extruded.png](09-finished-and-extruded.png) | Finish Sketch | The plate with its hole. (Extrude still opens by itself after Finish; that changes in 0.10.12) |

## Done in 0.10.11
- Hint cards close (×), or for good (Don't show again); Help › Show Hints Again brings them back.
- A click on a plane asks what to do: New Sketch, Look At, Plane at an Offset.
- The sketch panel on the right while sketching.
- Dimensions drawn as dimensions; double-click to change; drag the value to move it; reference sizes in brackets.
- Constraint icons beside what they tie; point to light up, click to select, Delete to remove; red when they cannot be met.
- Sizes typed while drawing (rectangle, circle, line, polygon), kept as dimensions.
- Lines drawn nearly level or upright show H or V and are held so.

## Not in this version (said plainly)
- "Select Face for Loads" in the plane menu: loads on a face need the mesh, so it stays in step 3 for now.
- Look At for a flat face of a solid (only the three origin planes for now).
- When a sketch item is selected, the ribbon still swaps to the pattern controls. That and the rest of editing (dragging, colours, trim preview, box select, right-click on curves, Finish that only finishes) are 0.10.12.
- The 2D part and 2D frames still use the older drawing canvas until 0.10.13.

## Checks that ran
- Window checks (Playwright, mocked engine): all pass, including new checks for each item above.
- Real program under Xvfb: the steps in the table.
- Engine and Rust checks: see the release commit (clippy, cargo test, cargo deny).
