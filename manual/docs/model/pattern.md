# Linear, circular, path and rect pattern

Linear Pattern repeats a body along a line, Circular Pattern repeats it around an axis, Path Pattern repeats it along a curve, and Rect Pattern repeats it in a grid. All four are in the Pattern button, under Transform on the rail.

![A bar with one hole repeated to a row of five](../img/hole-row.png)

1. Select what to repeat. A body repeats the whole body. A face that a feature made, such as the wall of a hole, repeats that feature, so one hole becomes a row. A step selected in the History card works the same way.
2. Choose the pattern. Copies appear as a preview.
3. Drag an arrow to set the spacing, and press [ or ] to change the count.
4. Press Enter or click to apply, or Esc to cancel.

The count of copies includes the original. To go above 100, type it in the value box. Later, the step's rows in the History card change the count, the spacing or angle, and the direction.

## Linear

The pattern starts with 4 copies along X, one body width apart, so they just touch. Drag the X, Y or Z arrow to choose the direction and the spacing. The value box has Spacing and Copies.

## Circular

The pattern starts with 4 copies over a full turn about Z, through the origin.

1. Press an arrow to turn about X, Y or Z, and drag around it to set the angle. It snaps to 15 degrees, Shift gives single degrees.
2. Click an edge or face to turn about it.
3. Press C to switch the axis between the origin and the middle of the part. Once you type in the value box, C is a letter there instead.

A full 360 degrees spreads the copies evenly. The value box has Angle and Copies, and a click off the part applies.

## Path

The pattern starts with 4 copies spread evenly along the path. The path is a sketch curve, a [3D curve](curve.md) or a chain of edges, open or closed.

1. If only one sketch is in view, the pattern follows it at once. Otherwise click a sketch curve or an edge.
2. To follow several edges that meet end to end, Ctrl+click each one and press Enter. The Edges row in the History card adds more later.
3. Press [ or ] to change the count.

The original stays where it is, and each copy makes the same move from the start of the path as the path itself does. An open path starts at the end nearest the original, a closed one at its nearest point. The step's rows in the History card change the rest:

1. **Path**: another sketch or 3D curve.
2. **Distribution**: Evenly fits the count into the length, By spacing sets the Spacing from one copy to the next. Copies that do not fit are refused, and the message says how many the path has room for.
3. **Orientation**: Along path turns each copy with the curve, Keep as is only moves it.
4. **Start offset** and **End offset**: length left free at the two ends.
5. **Flip direction**: starts at the other end.

## Rect

The pattern starts as a 3 by 3 grid in the ground plane. The X arrow sets the gap between columns, the Y arrow the gap between rows. The value box has Spacing X, Spacing Y, Copies X and Copies Y, and [ or ] changes Copies X.

To lay out holes in a sketch instead, use the sketch's [hole patterns](../sketch/hole-patterns.md).
