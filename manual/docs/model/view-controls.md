# View controls

The column at the right edge of the view changes how the model looks, not the model itself.

<!-- shot: view-controls | The view controls column with the Display popover open -->

| Control | What it does |
| --- | --- |
| Snapping | What a sketch snaps to, and whether its grid, constraints and dimensions show |
| Grid and units | Turns the Grid on and picks the Units. One square gets finer as you zoom in |
| Views | Default View, Fit to Model and Reset camera |
| Projection | Automatic, Orthographic or Perspective. Automatic goes orthographic when you look straight at a side |
| Select mode | Body, then face, Faces or Bodies |
| Display | Shading, Overlays, X-Ray, Wireframe and Surface analysis |
| Screenshot | Saves the view as a PNG. Hold it or right-click it for the options |

Z steps through the [view modes](../render/view-modes.md).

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

These three are under Display, in the View menu, and at the end of Inspect on the rail.

1. Zebra draws stripes on the model. Stripes that run on without a kink show a smooth join between faces.
2. Curvature draws combs along the edges. A longer comb means a tighter bend.
3. Body Colors gives each body its own color, so you see where one ends.
