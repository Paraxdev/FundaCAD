# Joint and mechanism

Joint fits one body against another, and Mechanism builds a linkage of moving parts. Both are under Modify on the rail in the Move group.

<!-- shot: joint-mate | two bodies mated face to face -->

## Joint

1. Click Joint, then click a face on the body that moves.
2. Click the face on another body that it mates to.

The moving body lands on the second face and the handles come up. Drag the arrow to slide it off the face, drag the dial to turn it, or type Offset and Angle. The offset snaps to the grid step and the angle to 15 degrees, with Shift held the offset takes finer steps and the angle turns freely. Enter keeps the values, Esc puts them back.

Both faces are remembered, so changing either part carries the joined body along.

To place a joint again, double-click it in History, or click it in Items. A joint whose offset or angle is bound to a parameter opens its values in History instead.

## Mechanism

1. Click Mechanism, then click the ground body, the one that holds still.
2. Choose the first joint's kind: Revolute (pin), Slider or Rigid.
3. Click a face or edge on the part that moves, then one on the part it joins.
4. Add more joints the same way, then choose Done.
5. Choose the joint the drive moves, or None to close it as modelled.

Double-click the mechanism in the history to drive it. Drag the arrow or the dial, or type the value, and the linkage follows.
