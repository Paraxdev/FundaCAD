# Constraints

A constraint is a rule the sketch keeps true, such as "this line stays horizontal". Change one size and everything tied to it moves with it.

![A dimensioned rectangle, with the Dimensions and Relations lists in the sketch palette](../img/sketch-constraints.png)

The color of the curves tells you how free the sketch still is:

1. **Blue**: the curve can still move.
2. **White**, or dark on a light theme: the curve is held, it cannot move.
3. **Red**: two rules disagree.

The top of the palette says the same in words, such as "3 shapes can still move" or "Fully defined". Hover the line to light up what is loose, click it to select those shapes. Polygons, slots and text always count as loose, no rule reaches them.

These are the colors of the dark themes. The light ones use deeper shades, and Color-Blind Safe has its own blue, yellow and off-white.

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

Click a rule's icon on the sketch to delete it, and press **Ctrl+Z** if you want it back. Rest the pointer on the icon first to see which shapes it holds. An icon on a pattern opens the pattern instead.

A rule that came from a snap, such as an end placed on a line, is a loose one: it gives way when an edit needs it to. Click its icon to keep it for good, and click again to delete it.

## The Relations list

The palette lists every rule under **Relations**, one row each. It shows while **Show Constraints** is on.

1. The line on top says how free the sketch is, such as "2 degrees of freedom" or "Fully defined".
2. Hover a row to light up the shapes it holds, click it to select the first of them.
3. The cross on a row deletes the rule. The pin beside it, on rules marked "snapped", keeps a loose one for good.
4. A row says so when its rule conflicts with others or repeats one. Delete one of them to clear it.
5. Rows marked "implied" are ends that sit on the same spot. There is nothing to delete there.

## The Shapes list

**Shapes** sits above the dimensions, closed until you open it. Each shape has a row that says which ways it can still move: "free in X", "free in X and Y", "free in size", "free in X, Y and size", or "fixed". A construction shape says so too, as in "Line 3, construction, free in X".

Hover a row to light the shape, click it to select it. X and Y are the sketch's own axes. Polygons, slots and text have no freedom words, and while rules conflict no row has any.

## Loose ends

A sketch that will not extrude usually has a gap. The top of the palette counts the open ends, and each click on that line takes the view to the next one, close enough to see the gap. While you sketch, markers show the ends that keep it open:

1. **Red dot**: an end that touches nothing. A ring marks the one the view went to.
2. **Amber dot**: an end that meets another curve, but no rule holds it there.

**Tie Loose Ends**, the last entry of Constrain, ties every amber end in one step you can undo. When red ends sit close together, up to a tenth of the sketch's size and at most 10 mm, it offers **Close gap** to tie them across. Farther apart, draw a line to close them.

When Extrude finds no closed area, its message says how many ends are open.

![Amber dots on the corners of an outline drawn without snapping, and red dots on a line whose ends touch nothing](../img/sketch-loose-ends.png)
