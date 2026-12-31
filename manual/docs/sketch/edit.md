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

1. Select what to mirror, then click Mirror on the rail. A panel opens with your selection under Objects.
2. Click the line to mirror across: a line, a construction line, a projected edge, or the X or Y axis.
3. Check the preview, then press Enter.

With nothing selected, click the shapes first, or inside a closed shape to take its whole outline, and press Enter to move on to Mirror line. Tab goes back and forth between the two lists. Esc cancels and gives back the selection you had.

## Control point splines

A spline passes through the points you clicked. Control points pull it from the outside instead, which is easier for a long even curve.

1. Right-click a spline and pick **Edit as Control Points**. The curve hardly changes, by less than 0.2 % of its size.
2. Select the spline to see its control points, and drag one to bend the curve.
3. Double-click the curve to add a control point there. The curve keeps its shape.
4. Click a control point and press **Delete** to remove it. The constraints on it go too.

A spline needs at least one more control point than its degree, so one of degree 3 stops at 4. A closed spline loses the constraints on its points when you change it to control points.
