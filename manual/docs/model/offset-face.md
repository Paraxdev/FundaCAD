# Offset face

Offset Face moves faces along their normals while the body stays closed, and the neighboring faces stretch to follow. It works on flat and cylindrical faces, under **Modify** → **Surfaces** on the rail.

<!-- shot: offset-face | block face offset outward -->

1. Click Offset Face, then click a face. Ctrl-click adds more faces of the same body.
2. Drag the arrow, or type the distance.
3. Press Enter or click to apply, or Esc to cancel.

Letting go of the arrow only ends the drag, so you can still type a value.

A round face is resized instead of moved. A full cylinder takes a diameter, part of one takes a radius.

The value box has one option, depending on the face:

1. Total, on a flat face of a wall: read and type the whole thickness to the opposite face instead of the change.
2. Tangent faces follow, on a round face with faces running smoothly into it: on by default, those faces move along so a slot narrows as one. Off, a size they cannot meet is refused.

## Surface Patch

Surface Patch closes a loop of edges with a surface. Where the loop lies in one plane the patch is flat, where it does not the patch bends to run through every edge.

1. Choose **Modify** → **Surfaces** → **Surface Patch** and pick the edges on one body that form a single closed loop. You can also select the edges before you start the tool.
2. Choose how the patch meets the faces beside the loop under **Continuity**.
3. Turn on **Join to body** to close an open body with the patch, or leave it off for a surface of its own.
4. Check the preview and confirm.

| Continuity | What it does |
| --- | --- |
| Touch | Meets the edges, with a crease where the faces beside them come in at another angle. |
| Tangent | Runs on from the faces without a crease. |
| Curvature | Also bends the way the faces bend at the edge. |

An edge can differ from the others: click the row **Touch only**, **Tangent** or **Curvature** below **Edges** and pick it there. Around a hole in a solid the patch meets the face that has the hole in it.

Where an edge cannot meet its face as asked, for example at a corner where two faces ask for two directions, the patch is still made and its step in History says so. While the step is open the edge is marked in the view, with how many degrees it is off or that its curvature is not reached. Choose Touch for that edge, or a milder continuity.

Join to body makes a solid once nothing is left open. It is refused on a body that is a solid already, because a face there has nothing to close.

Without Join to body the original body stays unchanged. To change the outline, reopen the Surface Patch step in [History](timeline.md) and edit its edge selection.
