# 0.10.20 review: readable at any size

From the user's screenshots of 0.10.19: the Extrude drag was not smooth, the card on the right did not open properly, and many ribbon names could not be seen on a smaller screen.

| # | Picture | What it shows |
|---|---|---|
| 1 | [1-drag-stretches-live-1536.png](1-drag-stretches-live-1536.png) | Real program, 1536 × 864, **while** the arrow is dragged: the see-through solid already stands at 38.5 mm, following the pointer |
| 2 | [2-after-release-solid-made-1536.png](2-after-release-solid-made-1536.png) | After letting go: the engine's solid, the same 38.5 mm |
| 3 | [3-card-full-height-bar-beside-1536.png](3-card-full-height-bar-beside-1536.png) | The sketch's card opens at full height; the view bar sits to its left |
| 4 | [4-sketch-ribbon-and-modify-fold-1280.png](4-sketch-ribbon-and-modify-fold-1280.png) | Real program, 1280 × 720: every drawing tool, Dimension, Coincident and Finish Sketch named; **Modify ▾** opened, its tools named |
| 5 | [5-geometry-ribbon-1280.png](5-geometry-ribbon-1280.png) | 3D Geometry tab at 1280 px: Modify, Inspect, Arrange, Construct, Edit, Import and Snap folded into named buttons; nothing nameless |
| 6 | [6-geometry-ribbon-1536.png](6-geometry-ribbon-1536.png) | The same at 1536 px: almost everything open, small names |

[audit-report.txt](audit-report.txt): every tab of a 3D solid, a 2D part and a frame, and the sketcher, at 1536 × 780, 1366 × 768 and 1280 × 720 — 105 of 105 "all named".

## Changed
- Ribbon groups that do not fit fold into one named button that opens their tools with names; names are never hidden. In a sketch, Create and Constrain fold last; Exit and Sizes never.
- The drag stretches the preview at screen speed; the engine makes the solid once, on release.
- The view bar steps beside an open card instead of shortening it; the sketch's card closes when Extrude opens.
- "Make Construction" (selected curves) and the panel's "Draw as" (next curves) replace two buttons both called Construction; Home › Units matches the model's units; the sketch hint wraps to two lines.

## Not in this version
- A folded group's tools are reached by pointer, not by arrow keys.
