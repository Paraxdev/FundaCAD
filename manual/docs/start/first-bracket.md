# Your first bracket

This makes an L bracket with a rounded corner and a screw hole, from a flat sketch to a file for your slicer. It takes about 10 minutes and uses most of what you need every day.

## Draw the L

1. On Home, click **Blank**.
2. Press S and click the XZ tile beside the origin. It stands upright, so you draw the side of the bracket on it.
3. Press L and click the six corners of an L, about 50 mm each way with arms about 5 mm thick. Rough is fine.
4. Finish on the first corner. The inside turns blue, which means the shape is closed.
5. Press D, click a line and type its length to make it exact. Do this for the lines that matter to you.
6. Click **Exit Sketching** at the top of the rail.

If the inside stays empty, a corner is open. Look for the [red dots](../sketch/constraints.md) at the loose ends.

## Make it solid

1. Press E and click inside the L.
2. Type 25 and press Enter. The bracket is now 25 mm wide.

## Round the corner

1. Press F and click the inside edge where the two arms meet.
2. Type 4 and press Enter. The round makes the corner much stronger.

## Add a screw hole

1. Click **Hole**, under Modify on the rail.
2. Click the inside face of the upright arm, where a screw goes. Click again for a second one.
3. Pick a size in the box, then press Enter.

## Change your mind

Double-click the Extrude step in the [History](../model/timeline.md), change 25 to 30 and press Enter. The round and the holes follow. You can go back to any step this way.

## Save and print

1. Press Ctrl+S to save the document. It keeps every step.
2. Choose File > Export…, pick STL and press Export STL.
3. Open that file in your slicer.

Next, build a plate with exact sizes in [Your first part](first-part.md), or open one of the [examples](examples.md).
