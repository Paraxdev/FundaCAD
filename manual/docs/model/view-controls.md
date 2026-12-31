# View controls

The column at the right edge of the view changes how the model looks, not the model itself.

![The Display window beside the view controls, with Shading, Overlays and Surface analysis](../img/display-options.png)

| Control | What it does |
| --- | --- |
| Snapping | Snap to Grid, and whether a sketch shows its grid, constraints and dimensions |
| Grid and units | Millimeter, centimeter or inch, and how big one grid square is at this zoom |
| Views | Default View, Fit to Model and the six sides. Its Appearance tab holds the projection and what a click selects |
| Reset camera | Goes back to the first view (Shift+Home) |
| Matcap, Realtime, Path traced | The [view modes](../render/view-modes.md), Z steps through them |
| Display | Shading, Overlays, X-Ray, Wireframe and Surface analysis |
| Screenshot | Saves the view as a PNG. Hold it or right-click it for the options |
| Versions | The saved [versions](../files/versions.md) of the document |
| History | Shows or hides the [History card](timeline.md), or the sketch options while you sketch |
| Report a problem | Opens the [report window](../start/report.md) |

## Projection

Pick it in the Appearance tab of Views. Perspective makes near things bigger, as your eyes do. Orthographic keeps equal sizes equal, which helps when you compare lengths. Automatic goes orthographic when you look straight at a side.

## Overlays and Clean view

Overlays, in Display, turns each extra the view draws on and off: Edge outlines, Selection and hover, Grid, Origin and planes, Sketches, Sketch dimensions, Gizmos and handles, Stress glyphs and Reference images.

Shift+V is Clean view. It hides every overlay at once, and pressing it again brings them back. A running tool still shows its gizmo.

## Screenshot options

A click on Screenshot saves the view as you see it. Hold the button or right-click it to choose more:

1. Size is 1, 2 or 4 times the view, or a Width in pixels. The height follows the shape of the view.
2. Transparent background leaves out everything behind the model, for a page or a drawing with its own color.
3. Grid, origin and planes shows them in the picture or leaves them out.

Type a name and press Save preset to keep these choices. A click on a preset brings them back, and Save screenshot takes the picture.

The options do not change what a plain click saves. For a rendered picture use [Save picture](../render/environment.md) in Render.

## Surface analysis

These are under Display, and on the rail under Inspect.

1. Zebra draws stripes on the model. Stripes that run on without a kink show a smooth join between faces.
2. Curvature combs draws a comb along the edges. A longer comb means a tighter bend.
3. Overhang colors the faces a print would need supports for, see [Overhang](../inspect/overhang.md).
4. Body colors gives each body its own color, so you see where one ends.
