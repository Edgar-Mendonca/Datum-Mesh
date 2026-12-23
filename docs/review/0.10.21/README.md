# 0.10.21 review: results tools

The user's plan (2026-12-22): 0.10.21 the results tools, 0.10.22 an audit, then every new module in 0.11.x. These pictures were taken in the real program (debug build, 1536 × 864, Linux web view) with the L-bracket and the tube between two plates examples.

| # | Picture | What it shows |
|---|---|---|
| 1 | [1-results-tree-and-ribbon-1536.png](1-results-tree-and-ribbon-1536.png) | The L-bracket solved. The tree gives the largest and smallest von Mises stress and where they are (286.7 MPa at 20.24, 27.81 mm). The Results tab has Colour Bands, Display Groups, Along a Path, Report Builder and Export |
| 2 | [2-colour-bands-1536.png](2-colour-bands-1536.png) | Colour Bands: 6 to 24 bands, banded or smooth, three colour scales, and a fixed lowest and highest value (the result's own range shown as the hint) |
| 3 | [3-exact-bands-in-3d-1536.png](3-exact-bands-in-3d-1536.png) | A 3D assembly solved. Its bands meet where the value crosses each edge, drawn through a colour texture |
| 4 | [4-display-groups-parts-1536.png](4-display-groups-parts-1536.png) | Display Groups on the assembly: the engine names each part's surface (Tube, Base plate, Top plate). "only" keeps one part; a box can limit the drawing; Save Group keeps the group in the model |
| 5 | [5-tube-only-range-follows-1536.png](5-tube-only-range-follows-1536.png) | The tube alone. The colours now span its own range (2.89 to 34 MPa); the legend says part of the model is shown and offers Show all |
| 6 | [6-graph-along-a-path-1536.png](6-graph-along-a-path-1536.png) | Along a Path in a plane part: points can be added, the readout follows the pointer, and the values can be copied as CSV or sent to Datum Plot. Where the path leaves the part, the curve stops |
| 7 | [7-report-builder-1536.png](7-report-builder-1536.png) | Report Builder: the report's sections ticked and ordered, the result pictures chosen, notes, and the view as shown |

## Found in the real program and fixed
- In this web view the legend's result picker drew a white box with light text: it is now drawn by the window, so it reads the same everywhere (pictures 3 to 5).
- Right-clicking a piece to show it alone left every piece unticked. Each piece now has a visible "only" link.
- In a 3D assembly of one material the engine gave a single piece. Its parts are now named element by element, so they can be shown one by one (engine test `each_part_is_its_own_piece_of_the_drawn_surface`).
- In the dark legend, the "Showing part of the model" line wrapped and cut off its link.

## Checked
- Window checks: 17 new checks. They cover the tree's extremes and menu; a box group saved, drawn and shown again; export of CSV and PNG; a path with more points, the readout and Send to Datum Plot; the report builder's sections, order and notes; At a Point on the tube's increments; and 4 Colour Bands checks.
- Engine tests:
  - CSV read back exactly.
  - The VTU file's counts, offsets and values.
  - A frame written station by station.
  - The command line's `export`.
  - Each drawn triangle's solid or part.
  - Display groups saved, trimmed and undone.

## Not in this version
- Export writes the result as solved, not the moment the animation shows, and not every increment in one file.
- The cut face of a solid is not limited by display groups; the outline and mesh lines of hidden pieces of a plane part still show.
- A path's default line runs through the middle of the part's bounding box, so in an L-shape it crosses only one leg until its points are moved.
- Display groups by face or by member, a cover page and a Word file for the report, and plastic and contact energy are still planned (in 0.11.x).
