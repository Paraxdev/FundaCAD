# Joint and mechanism

Joint fits one body against another, and Mechanism builds a linkage of moving parts. Both are under Assemble on the rail.

<!-- shot: joint-mate | two bodies mated face to face -->

## Joint

1. Click Joint, then click a face on the body that moves.
2. Click the face on another body that it mates to.

The moving body lands on the second face and the handles come up. Drag the arrow to slide it off the face, drag the dial to turn it, or type Offset and Angle. The offset snaps to the grid step and the angle to 15 degrees, with Shift held the offset takes finer steps and the angle turns freely. Enter keeps the values, Esc puts them back.

Both faces are remembered, so changing either part carries the joined body along.

To place a joint again, double-click it in History, or click it in Items. A joint whose offset or angle is bound to a parameter opens its values in History instead.

While Stop at contact is on, a drag stops where the body first touches another one and names the two. Bodies that already touch before the drag, such as a pin in its hole, do not stop it. A typed value is taken as it is.

## Mechanism

1. Click Mechanism, then click the ground body, the one that holds still.
2. Choose the first joint's kind: Revolute (pin), Slider or Rigid.
3. Click a face or edge on the part that moves, then one on the part it joins.
4. Add more joints the same way, then choose Done. Backspace takes back the last pick or joint.
5. Choose the joint the drive moves, or None to close it as modeled.

The card beside the view lists the joints so far. Its choices also answer to their number, or to the up and down arrows with Enter. Esc drops the whole mechanism.

Double-click the mechanism in History or in Items to drive it. Drag the arrow or the dial, or type the value, and the linkage follows. A value the linkage cannot reach says so and leaves the parts where they last fit. If a parameter alone holds the value, dragging changes the parameter. With no drive, or a value held by an expression, its values open in History instead.

Stop at contact works here as it does for a joint.

### Range of motion

The card also shows the range of motion, how far the drive goes each way and what stops it there, either two parts that touch or the linkage reaching no further.

1. Double-click the mechanism in History.
2. Wait until the card shows a value, or Nothing in the way, for Lowest and Highest.
3. Click Play to watch the parts move. Play stops at the first contact and names the two parts. Play again runs the other way, and Pause holds the parts where they are.
4. Click Set as limits to keep the drive between those two values from then on.

Play stays within the range even while Stop at contact is off, and it ends at a limit that comes before the contact. A turn with nothing in the way goes round until you pause it. The parts stay where the motion ended, Esc puts them back.

Remove limits lets the drive go further again. A value past a limit is refused.
