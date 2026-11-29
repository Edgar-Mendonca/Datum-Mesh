# 0.10.19 review: geometry tools

All screenshots are from the real program (1440 × 900), 29 November 2026: the example "Bracket with a hole, modelled" (File › Examples › 3D solids and assemblies), then a 40 × 30 × 20 box added overlapping it; and a new sketch for the sketcher's tools.

| # | Screenshot | What it shows |
|---|---|---|
| 1 | [1-assembly-tab-tools.png](1-assembly-tab-tools.png) | The Assembly tab of a modelled solid: **Reference** (Plane ▾, Axis ▾, Point), **Faces** (Split, Delete, Replace a Face), **Check** (Overlaps, Exploded), **Clean up** (Repair). Place Against and Repeat a Part are shown as planned for 0.11 |
| 2 | [2-plane-off-a-face-and-split-menu.png](2-plane-off-a-face-and-split-menu.png) | Plane ▾ › Off a face, then a click on the top face: **Plane1**, 10 mm above, drawn see-through; a **Point** at the hole's centre (Point1 in the history). Then Split a Face, a click on the front face: the menu of planes to split it by, Plane1 among them |
| 3 | [3-face-split-through-a-point.png](3-face-split-through-a-point.png) | "Through the point clicked, square to X": SplitFace1, the solid has 8 faces |
| 4 | [4-repair-dialog.png](4-repair-dialog.png) | Repair: which solid, the gap to sew, whether to patch holes |
| 5 | [5-overlaps.png](5-overlaps.png) | Overlaps with the box added: Body1 with Body2, 5,125 mm³ |
| 6 | [6-exploded-far-apart.png](6-exploded-far-apart.png) | Exploded ▾ › Far apart: the box drawn away from the bracket (the view only) |
| 7 | [7-sketch-open-ends.png](7-sketch-open-ends.png) | In a sketch, a line, and Inspect › Open Ends: both its ends ringed in red |
| 8 | [8-sketch-tangent-arc.png](8-sketch-tangent-arc.png) | Tangent Arc from the line's end: the arc goes on tangent (T), and the open ends move to the new loose ends |

## Found while checking, fixed before release
- On the Assembly tab the mesh was drawn instead of the solids, so no face could be clicked: the Assembly tab now shows the modelled solids, as the Geometry tab does.
- A plane off a face was refused: the face's index is now sent with it.
- Reference planes were made but not drawn: now see-through squares (shot 2).
- The Repair dialog's fields overlapped (now one under another, with a check).
- Overlaps showed no volume (fixed: 5,125 mm³ in shot 5).
- Exploded's first spread did not open a gap between solids that overlap: it now spreads them clearly, with "a little apart" and "far apart" under its arrow.

## Not in this version (said plainly)
- Place Against, Repeat a Part and Find Contact Pairs move to 0.11.
- Small stacked buttons (Tangent Arc, Tangent Circle, Project Solids, Open Ends) show only their icons when the ribbon is squeezed; their names are in their tooltips. Giving them names pushed the whole sketch ribbon to hide every name, which is worse.
- Exploded is the view only; Overlaps lists the pairs but does not highlight them; Replace a Face takes a plane, not another face.
