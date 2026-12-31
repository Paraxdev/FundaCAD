# Change what you drew

With no tool running, clicks select and drag what you drew.

![An outline offset outward, with the new copy dashed and a box for its distance](../img/offset-outline.png)

1. Click a shape to select it. Shift or Ctrl click adds more.
2. Drag across empty space for a box. Left to right takes what lies wholly inside, right to left also takes what it touches.
3. Drag a point or a line to move it.
4. Press Delete to remove the selection, or right-click it and pick Delete.

## Edit tools

| Tool | What it does | What you click |
| --- | --- | --- |
| Trim (T) | Removes a piece of a curve up to where it crosses others. A curve that crosses nothing goes whole. | The piece to remove |
| Extend | Grows a line or arc to the next curve it meets | Near the end to grow |
| Break | Splits a line or arc in two | Where to split it |
| Fillet (F) | Rounds the corner between two lines | Two lines, then type the radius in R |
| Chamfer | Cuts the corner off straight | Two lines, then type the setback in D |
| Offset (O) | Draws a parallel copy | A curve or a face edge, then move the mouse to the side and distance, or type it |

The Offset button also holds Extend and Break, and the Fillet button holds Chamfer.

Right-click while placing an offset to switch Chain Selection or Flip the side. With Chain Selection on, as it starts, the whole connected outline offsets as one.

## Move, turn and resize

Select shapes and press M for Move/Rotate. The gizmo appears in the sketch: drag an arrow or the square to slide, the ring to turn, a cube to resize. Enter applies and Esc drops it. [Move](../model/move.md) explains the gizmo.

With nothing selected, Move/Rotate asks you to select shapes, then click a point to move from and a point to move to.

Copy, Rotate and Scale are in the command palette (Ctrl+K).

## Mirror

1. Select what to mirror, then click Mirror on the rail. A panel opens with two lists, Objects and Mirror line, and your selection is already in Objects.
2. Click the line to mirror across. It can be a line, a construction line, a projected edge, or the X or Y axis through the origin.
3. Check the preview, then press Enter or click Mirror.

With nothing selected, Mirror starts on Objects. Click shapes, or inside a closed shape to take its whole outline, then press Enter to move on to Mirror line.

1. Shift or Ctrl click always adds to Objects.
2. Click a list, or press Tab, to choose which one your clicks fill.
3. Esc cancels and gives back the selection you had.

## Control point splines

Right-click a spline and pick **Edit as Control Points** to shape it by control points instead of the points it passes through. The new curve stays within 0.2 % of the old one's size. An open spline keeps its ends and the constraints on them. A closed spline stays closed but loses the constraints on its points.

Select a control point spline to see its control polygon and every control point. Press a control point to pick it, it fills in. A spline that is not selected shows only the control points a constraint or dimension holds.

With a control point picked, press **Delete** or right-click and pick **Delete Control Point** to remove it. The constraints on that point go, the others stay on their points. A spline keeps at least one more control point than its degree, so a degree 3 spline stops at 4.

Double-click a control point spline to add a control point there, the curve keeps its shape and the new point is picked. On a selected spline you can also double-click its control polygon. The control points next to the new one move, and the constraints on them go.
