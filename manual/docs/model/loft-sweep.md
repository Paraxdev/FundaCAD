# Loft, sweep and pipe

Loft blends between profiles, Sweep pushes a profile along a path, and Pipe runs a round tube along a path without a profile.

![A square at the bottom lofted into a circle on a plane above it](../img/loft-square-to-circle.png)

## Loft

1. Draw each profile in its own sketch on a different plane, such as a circle and a square.
2. Choose Loft and click the profiles in order.
3. Press Enter.

Clicking a profile again drops it. A ring keeps its hole, so two rings loft into a tube.

The Start and End rows of the step say how the loft leaves its first and its last profile:

1. **Free** follows the blend. Without another choice both ends are free.
2. **Straight** leaves square to the plane of the profile.
3. **Tangent** runs smoothly out of the flat face the profile lies on, so the face and the loft meet without an edge you can feel. The profile has to lie on that face with its whole outline.

A held end has a strength. It says how far the end reaches towards the next profile, 1 is a good start, up to 10. Where the skin would fold over itself the step asks for a smaller strength.

## Sweep

1. Draw a closed profile in one sketch and an open curve, the path, in another. A [3D curve](curve.md) is a path too.
2. Put the profile at the start of the path, roughly square to it.
3. Choose Sweep and click the profile. With more sketches to choose from, pick the path sketch in the list.

If a sketch contains several closed areas, click inside the one you want. Picking the whole sketch in Items uses the entire sketch. If a later edit removes the selected area, pick the profile again.

The step's settings can shape the sweep along its way:

1. **Twist** turns the profile about the path, in degrees over the whole path. A negative value turns the other way.
2. **End scale** sizes the profile at the end of the path. 0.5 ends at half the size, 1 keeps it.

Both need an open path without sharp corners, and a profile that stands at one end of it. The step names the place where a bend is too tight for the profile.

The step's Operation row joins a loft or sweep to a body, or cuts it away.

## Pipe

1. Pick a sketch with the path, or one or more edges of a body, and choose Pipe. With one path in view it is taken at once, otherwise click a sketch curve, a [3D curve](curve.md) or an edge, and Ctrl+click adds more edges.
2. Drag the arrow or type the outer diameter.
3. Press Hollow for a tube. The Wall thickness row then sets its wall.
4. Press Enter.

The step's settings also hold:

1. **Bend radius** rounds the sharp corners of the path, measured on the middle line. At 0 the corners are mitered.
2. **Operation** makes a new body, joins the pipe to a body, cuts it out or keeps the overlap.
3. **Path** changes to another sketch or 3D curve, and Edges picks edges of a body in its place.

The curves of the path have to follow one another. If a sketch holds several separate lines of curves, the longest is followed and the step says so. A pipe is refused, with the place, where it runs into itself, where the path bends tighter than half its diameter, and where the wall is as thick as half its diameter.
