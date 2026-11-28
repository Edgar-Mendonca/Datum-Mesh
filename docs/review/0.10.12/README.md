# 0.10.12 review: editing that behaves

All screenshots are from the real program, driven step by step on a virtual screen, 28 November 2026: a rectangle drawn freely (no sizes typed) with a line across it, then edited.

| # | Screenshot | What it shows | What to look at |
|---|---|---|---|
| 1 | [01-free-rectangle-and-line.png](01-free-rectangle-and-line.png) | A rectangle and a line through the origin, nothing sized | Blue curves (free to move); the panel says 7 sizes or positions still free and explains the colours |
| 2 | [02-corner-dragged.png](02-corner-dragged.png) | The bottom-right corner dragged with Select | The rectangle grew; its sides stayed level and upright (their H and V constraints held) |
| 3 | [03-box-select-drawing.png](03-box-select-drawing.png) | Dragging on empty sheet | The selection box |
| 4 | [04-box-selected.png](04-box-selected.png) | The box let go | All 5 curves selected; the panel offers Construction and Delete. The ribbon stays as it was (it used to change to the pattern sizes) |
| 5 | [05-right-click-a-line.png](05-right-click-a-line.png) | Right-click on the top line | Make Construction, Dimension It, Delete, and Remove Horizontal (the constraint on it) |
| 6 | [06-trim-preview.png](06-trim-preview.png) | Trim, pointer on the line left of the rectangle | The piece Trim will cut is shown in red before the click |
| 7 | [07-trimmed.png](07-trimmed.png) | The click | That piece is gone; the rest stays |
| 8 | [08-finish-only-finishes.png](08-finish-only-finishes.png) | Finish Sketch | No solid is made by itself; the sketch is selected (its card on the right) |
| 9 | [09-extrude-panel.png](09-extrude-panel.png) | Extrude, 30 typed | The panel says which sketch it extrudes ("from Sketch1"); the solid follows as you type |
| 10 | [10-extruded-one-step.png](10-extruded-one-step.png) | OK | One Extrude in the history |
| 11 | [11-one-undo-takes-it-back.png](11-one-undo-takes-it-back.png) | One Undo | The whole extrusion is gone in one step; the sketch is still there |

## Done in 0.10.12
- Drag points and curves within their constraints; box select; right-click menus on curves, dimensions and constraint icons; Trim preview; a colour legend; easier picking.
- The ribbon no longer changes when something is selected (Rectangular pattern asks in a dialog).
- Finish Sketch only finishes; Extrude and Revolve use the selected sketch; the Extrude panel is one step (OK one undo step, Cancel no trace, expressions passed to the engine).

## Not in this version (said plainly)
- Revolve has no panel yet: it is made at once with the angle on the ribbon. Fillet and Sweep picking (which edges, which path) are still as before.
- The 2D part and 2D frames still use the older canvas: that is 0.10.13.

## Checks that ran
- Window checks (Playwright, mocked engine): all pass, with new checks for drag, box select, right-click, Trim preview, the Rectangular dialog, Finish without Extrude, Extrude as one step, an expression as the distance, and Cancel.
- Real program under Xvfb: the steps in the table.
- Rust and licence checks: see the release commit.
