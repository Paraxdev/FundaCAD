# Draw shapes

While a sketch is open, the rail holds the drawing tools. The line at the bottom of the view names the running tool and says what it wants next.

![A rectangle, a circle and a slot that is being drawn, with its width in the value box](../img/drawing-slot.png)

| Tool | What you click |
| --- | --- |
| Line (L) | A point per click, Enter or Esc to stop |
| Rectangle (R) | Two corners |
| Circle (C) | The center, then a point on the rim |
| Ellipse | The center, the end of the first axis, then how far the second axis reaches |
| Arc (A) | The start, the end, then a point the arc passes through |
| Polygon | The center, then a corner |
| Slot | The two arc centers, then the width |
| Spline | The points it passes through, Enter to finish |
| Point | One click per point |
| Text | Where the text goes, or drag a box for it |

## Buttons with more than one tool

1. Line also holds Point.
2. Rectangle also holds Center Rect and Rect 3-Pt.
3. Circle also holds Circle 2-Pt, Circle 3-Pt and Ellipse.
4. Spline also holds Control Point Spline.

Such a button runs the tool you used last. Right-click it, or press and hold it, to pick another.

## Ellipses

1. Pick Ellipse from the Circle button.
2. Click the center.
3. Click the end of the first axis. It sets the first radius and the angle.
4. Move away from that axis and click to set the second radius.

Both radii can be typed, see [Type exact sizes](exact-sizes.md). With no tool running, drag the center or the outline to move the ellipse, or the end of an axis to resize and turn it.

Lines, arcs and circles trim exactly at an ellipse. The ellipse itself can be mirrored, moved, turned, scaled and patterned, but not trimmed or offset.
