# Split body

Split Body (K) cuts one body into pieces with a plane. It is under Combine on the rail.

<!-- shot: split-body | block cut by a plane with arrow -->

1. Press K, then choose which side to keep: Both, Top or Bottom. Both gives two bodies, Top keeps the side the plane faces.
2. With more than one body, choose the body to split.
3. Click a plane or a flat face to cut by.
4. Drag the arrow or type an Offset to move the cut, then press Enter.

### Cut with more than a plane

Click Also cut with on the tool card to add cutters, any number of them:

1. A face cuts along its whole surface, flat or round, past its own edges.
2. A plane from Items.
3. A line of a sketch. The whole sketch cuts, straight through the body along the sketch's normal. Select the sketch first and press K to cut with it alone.
4. A body. Set the selection to Bodies, then click it. Its outside is the cut, and the body stays as it is.

All cutters work together, so one may end on another. A new split starts on the XY plane, which leaves when you add the first cutter. Choose None or a plane under Plane at any time. Top keeps the pieces in front of every cutter, Bottom the rest, Both all of them. In front of a body, a closed sketch or a round face is its outside.

A cutter that ends inside the body cuts nothing off, the step says so and the body stays whole.

To cut every visible body with a datum plane, right-click the plane in the view and choose Cut all bodies. Selecting the plane and pressing K does the same.

## Separate

Separate, next to Split Body, turns each loose piece of a body into a body of its own. Select the bodies first, or pick one from the list it shows. Each piece keeps the color, material and element of the body it came from.
