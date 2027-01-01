# 3D curve

A 3D curve is a line in space, through points, where two parts cross or from one end to another. It makes no body, a sweep, a pipe and a path pattern follow it.

## Draw one

1. Choose 3D Curve under Create on the rail.
2. Click the points in order: a corner, the middle of an edge, a datum point, a point of a sketch or a spot on a face. The dot under the pointer shows where the point lands.
3. For a place with nothing to click on, press **Add Point**. The point stands beside the last one, type its X, Y and Z in the rows of the card.
4. Press Enter.

Click a point again to take it out. A point that sits on the model or on a sketch follows it, and has no X, Y and Z to type. Two neighboring points at the same place are refused.

From three points on, the step has two switches:

1. **Smooth** draws one bend through all points. Without it the points are joined by straight lines.
2. **Closed** leads the curve back to its first point.

## Draw it where two parts cross

Intersection Curve, in the same family, draws the line where two bodies meet, or a body and a plane.

1. Choose Intersection Curve and click the first body or plane.
2. Click the second one. Only one of the two can be a plane.
3. Press Enter.

What is selected when you start is taken at once. To use an origin plane, select it in Items first.

The curve follows both parts. When they meet along several lines, all of them are drawn, and a pipe or a sweep follows the longest one. When the two do not cross, the step says so.

## Join two ends

Bridge Curve runs from the end of one edge or curve to the end of another.

1. Choose Bridge Curve and click an edge, a sketch curve or a curve in space, near the end to start from.
2. Click the other one, near the end to join.
3. Choose how the curve meets each side under **Start** and **End**, and how far it follows that side with the strength below.
4. Press Enter.

| Choice | What it does |
| --- | --- |
| Touch | Meets the end in any direction. |
| Tangent | Runs on in the direction the other curve ends in. |
| Curvature | Also bends the way the other curve bends at its end. |

A strength of 1 is an even bend. A higher one keeps the curve longer in the direction of that side, up to 10. With Touch on both sides the curve is a straight line. A circle, or an end where two curves of a sketch meet, is not free and is refused.

## Use it as a path

Sweep, Pipe and Path Pattern take the curve like a sketch: click its line while they wait for a path, or choose it under Path in the step. When it is the only path in view, it is taken at once.

The curve has a row in the Datums folder of Items. Its eye hides the line, and what follows it stays as it is. A curve is never exported and has no mass.
