# Printed look

Printed look shows the part as if it came off an FDM printer, with its layer lines, top lines and drooping overhangs. It only changes the view, not the shape or an export. Realtime and Path traced draw the same lines.

![A knob shown as a print with 0.60 mm layers, beside the Printed look settings in the Environment tab](../img/printed-look.jpg)

## Turn it on

1. Open the Render workspace and pick the Environment tab.
2. Under Printed look, turn on Show as a print.
3. Set Layer height to the one you print with, from 0.05 to 0.60 mm.

The Model workspace then shows the lines too.

## What it draws

| On the model | In the view |
| --- | --- |
| Walls | Rounded lines, one layer high |
| Slopes | Steps, wider the flatter the slope is |
| Flat tops | Lines 0.42 mm wide, laid on the diagonal |
| Faces that point down | Rougher, sagging strands |
| The face on the build plate | Smooth |

Layers always stack along Z, with the build plate under the lowest point of the model. To see another print direction, turn the part the way it lies on your printer.

A body with a [material](materials.md) keeps its color and finish under the lines. One without looks like plain plastic. [Props](props.md) stay smooth.

## If you see no lines

1. Zoom in, or raise Layer height. Lines too fine for the screen fade into an even surface instead of a false pattern.
2. Pick Realtime or Path traced as the [view mode](view-modes.md). Matcap, X-Ray, Wireframe and the surface analysis leave the lines out.
3. In Preferences, Viewport, set Rendering mode to Normal or Performance. Potato draws no lines in Realtime.
