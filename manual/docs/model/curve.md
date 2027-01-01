# 3D curve

A 3D curve is a line in space. It makes no body, a sweep, a pipe and a path pattern follow it.

## Draw one

1. Choose 3D Curve under Create on the rail.
2. Click the points in order: a corner, the middle of an edge, a datum point, a point of a sketch or a spot on a face. The dot under the pointer shows where the point lands.
3. For a place with nothing to click on, press **Add Point**. The point stands beside the last one, type its X, Y and Z in the rows of the card.
4. Press Enter.

Click a point again to take it out. A point that sits on the model or on a sketch follows it, and has no X, Y and Z to type. Two neighboring points at the same place are refused.

From three points on, the step has two switches:

1. **Smooth** draws one bend through all points. Without it the points are joined by straight lines.
2. **Closed** leads the curve back to its first point.

## Use it as a path

Sweep, Pipe and Path Pattern take the curve like a sketch: click its line while they wait for a path, or choose it under Path in the step. When it is the only path in view, it is taken at once.

The curve has a row in the Datums folder of Items. Its eye hides the line, and what follows it stays as it is. A curve is never exported and has no mass.
