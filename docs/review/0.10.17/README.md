# 0.10.17 review: Extrude and Revolve that behave

All screenshots are from the real program, driven on a virtual screen (1440 × 900), 29 November 2026: a 100 × 80 rectangle with a Ø30 circle in its middle, then Extrude.

| # | Screenshot | What it shows |
|---|---|---|
| 1 | [1-see-through-preview-as-drawn.png](1-see-through-preview-as-drawn.png) | Extrude opens: the solid is **see-through** (accent colour) until OK. The panel is compact; the regions are "1 of 2 (as drawn: holes stay open)", so the circle is a hole. The arrow stands on the end face. The ribbon keeps small names under every icon (Box, Combine, Fillet, Chamfer, Shell, Press Pull…) |
| 2 | [2-circle-clicked-hole-filled.png](2-circle-clicked-hole-filled.png) | A click on the circle: it is used too ("All 2", "as drawn" to go back): the hole fills |
| 3 | [3-dragging-the-arrow.png](3-dragging-the-arrow.png) | Dragging the arrow outward |
| 4 | [4-dragged-to-45.png](4-dragged-to-45.png) | Released: 45 mm, the preview follows |
| 5 | [5-ok-makes-it-solid.png](5-ok-makes-it-solid.png) | OK (the tick): now it is a solid, one step in the history |
| 6 | [6-steps-implicit-explicit.png](6-steps-implicit-explicit.png) | Analysis › Steps: the kinds of step under **Implicit** and **Explicit** (frames also show **Modal** for the response spectrum). The tree and the new-study cards say the same |

## Done
- See-through preview until OK; drag arrow on the end face; regions picked in the view (as drawn first); compact panel with the size's own arrows, Out / In / Both, OK and Cancel as ticks; Revolve gets the same panel (angle, axis).
- Every change rebuilds the feature: always one step of the history.
- Squeezed ribbons keep small names; the key sketch tools keep full names.
- Steps marked implicit, explicit or modal.

## Found while checking, fixed before release
- The arrow sat in the middle of the region, which for a plate with a hole is inside the hole: it now stands on the end face, at a point in the material.
- The panel said "All 2" while the engine (rightly) left the inner circle out as a hole: it now starts as drawn, by the engine's own rule, and says so.

## Not in this version
- Revolve has no drag handle: its angle is typed (or stepped with the arrows and the wheel).
