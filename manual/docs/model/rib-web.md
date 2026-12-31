# Rib and web

Rib and Web turn an open sketch line into a wall that stiffens the part. Both are under Create on the rail.

## Rib

1. Start a sketch on a plane that cuts through the part, and draw a line from one wall to the other. The ends may stop a little short or run on past the walls.
2. Pick the sketch, choose Rib, and drag the arrow or type the thickness.
3. Press Enter or click to apply, or Esc to cancel.

The space between the line and the part is filled, with the thickness across the sketch plane. Lines and arcs that join end to end make one rib.

## Web

1. Start a sketch on a plane above the floor of the part, and draw one or more lines. They may cross.
2. Pick the sketch, choose Web, and drag the arrow or type the thickness.
3. Press Enter or click to apply.

Each line becomes a wall that runs down to the part. Set Depth in the History card to stop the walls before they reach the floor.

A hole in the floor under a wall stays open, and a line wholly over a hole goes down to the bottom of the hole. The step shows a warning when:

1. a line is left out, because it lies over nothing, lies inside the part, or has a floor that Depth does not reach
2. a narrow slot or ring groove that runs far across a wall was filled

## Side and direction

The first switch beside the value puts the wall in the middle of the line, inside or outside it. Flip fills the other way from the line. A sketch with only closed areas cannot make a rib or web, use [Extrude](extrude.md) for those.

The step's rows in the History card change all of this later.
