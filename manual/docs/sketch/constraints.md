# Constraints

A constraint is a rule the sketch keeps true, such as "this line stays horizontal". Change one size and everything tied to it moves with it.

![A dimensioned rectangle, with the Dimensions and Relations lists in the sketch palette](../img/sketch-constraints.png)

The color of the curves tells you how free the sketch still is:

1. **Blue**: the curve can still move.
2. **White**, or dark on a light theme: the curve is held, it cannot move.
3. **Red**: two rules disagree.

The top of the palette says the same in words, such as "3 shapes can still move" or "Fully defined". Hover the line to light up what is loose, click it to select those shapes. Polygons, slots and text always count as loose, no rule reaches them.

The names above are the dark default. The light themes use deeper shades so the curves show on a pale ground, and Color-Blind Safe uses its own blue, yellow and off-white, chosen so the states stay apart for every kind of color blindness. Switching theme repaints every sketch, open or not.

## Add a constraint

Some come for free as you draw a line. With both ends on the grid, a line whose ends share a grid row or column is made horizontal or vertical. With an end off the grid, as with Snap off, a line within about 3 degrees of horizontal or vertical is made exact.

A slanted line follows the lines near it the same way. When it runs about parallel or perpendicular to one, that line lights up, a dashed guide shows the direction, and the click keeps the rule.

Hold Ctrl while you place a point to turn all of this off. The point lands exactly where the pointer is, with no snap and no rule.

A point placed on the origin is fixed there, so the sketch starts out held. Remove its Fix row to let it move. A polygon and a rectangle drawn from its center are held by the center, a slot by the end you placed there.

1. Open **Constrain** on the rail and pick one, or press its key.
2. Click the shapes the hint line asks for.
3. Keep clicking to add more, press Esc to stop.

With shapes already selected, a constraint that fits them applies at once. Right-click a selection to see only the constraints that fit it.

A point is a line end, a corner, a center or the sketch origin. It lights up under the pointer, and with no tool running a click selects it. Shift+click a second one to select both, then press the key of the constraint.

| Constraint | Key | Click |
|---|---|---|
| Horizontal | H | a line, or two points |
| Vertical | V | a line, or two points |
| Parallel | Shift+P | two lines |
| Perpendicular | N | two lines |
| Equal | Shift+E | two lines, or two circles or arcs |
| Tangent | G | two curves |
| Coincident | I | two points, or a point and a line |
| Concentric | Shift+C | two circles or arcs |
| Midpoint | Shift+M | a point, then a line |
| Collinear | Shift+L | two lines |
| Symmetric | Shift+S | two points, then the axis |
| Fix | Shift+F | a point or a circle center, to lock it |

## Remove a rule from the drawing

Click a rule's icon on the sketch to select it. Its shapes light up, and its row in the Relations list is marked as current. Press **Delete** to remove it, and the sketch says "Deleted" and the rule's name. **Ctrl+Z** brings it back, and **Escape** or a click elsewhere drops the selection. An icon on a pattern opens the pattern instead.

## The Relations list

The palette lists every rule under **Relations**, one row each. It shows while **Show Constraints** is on.

1. The line on top says how free the sketch is, such as "2 degrees of freedom" or "Fully defined". When it changes, it is spoken too, and conflicting rules are said as an alert. Opening a sketch says nothing.
2. Each row is a button. Tab to it, or hover it, to light up what it holds. Enter, Space or a click selects those shapes.
3. A row says its state in words as well as color: "conflicting" for a rule that cannot hold, "redundant" for one that repeats another, "reference" for a measure that does not drive.
4. Each rule has its own **Delete** button, named after the rule, such as "Delete Distance 12.5 mm, Line 1 and Line 3". It shows when you hover the row or Tab into it. With a row focused, Delete or Backspace does the same. Focus then moves to the row that took its place, or the one above.
5. A dashed icon marks ends held only by where they sit, listed as "implied". There is nothing to delete there.
6. The row of the rule you selected on the sketch is marked as current.

## The Shapes list

**Shapes** sits above the dimensions, closed until you open it, and shows while **Show Constraints** is on. Each shape has a row that says which ways it can still move: "free in X", "free in X and Y", "free in size", "free in X, Y and size", or "fixed". A construction shape says so too, as in "Line 3, construction, free in X".

1. Tab to a row, or hover it, to light the shape. Enter, Space or a click selects it.
2. The words follow your edits after a short pause. While rules conflict, the rows say nothing about freedom and the line on top of the Relations list says why.
3. X and Y are the sketch's own axes. A rotated rectangle reads "fixed", and polygons, slots and text have no freedom words.

## Loose ends

A sketch that will not extrude usually has a gap. The top of the palette counts the open ends, and each click on that line takes the view to the next one, close enough to see the gap. While you sketch, markers show the ends that keep it open:

1. **Red dot**: an end that touches nothing. A ring marks the one the view went to.
2. **Amber dot**: an end that meets another curve, but no rule holds it there.

**Tie Loose Ends**, next to Constrain, ties every amber end in one step you can undo. When red ends sit close together, up to a tenth of the sketch's size and at most 10 mm, it offers **Close gap** to tie them across. Farther apart, draw a line to close them.

When Extrude finds no closed profile, its message offers the same buttons. On a small gap, press Extrude again to get a thin wall along the lines instead.

![Amber dots on the corners of an outline drawn without snapping, and red dots on a line whose ends touch nothing](../img/sketch-loose-ends.png)
