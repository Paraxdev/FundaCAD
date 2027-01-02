# Fillet and chamfer

Fillet (F) rounds an edge and Chamfer (B) cuts it at an angle.

![Two edges of a block picked for a fillet of 4 mm, with its card and the value box](../img/fillet-two-edges.png)

1. Click an edge, or select a face first to treat every edge around it.
2. Drag the arrow, or type a size. Up and Down [step it by keys](../reference/shortcuts.md#value-box-keys).
3. Press Enter.

Fillet also starts from a click on an edge while Extrude or Press/Pull is open and has its value, which finishes that step first.

Letting go of the arrow keeps the tool open, so the size and the box options can still change. Click another edge to add it, or a picked edge to drop it. With several edges picked, the arrow stands on the last one and sizes them all.

Tab swaps between fillet and chamfer without starting over. Dragging the arrow back past the edge swaps them too.

If the size is too big for the shape, the prompt says so and you type a smaller one.

## Which edges a click takes

1. A click takes the whole run of edges that flow smoothly from the one you picked.
2. Shift+click takes exactly one.
3. Zoomed in close on an edge, a click takes just that one.

## Shape of the round

The chip beside the size, with a small curve drawn on it, sets the shape of a fillet. Its value runs from 0, a chamfer, through 0.5, the circular round, to 1, a sharp corner. Drag it sideways or scroll on it, or click it to type a value, slide it or pick a preset:

1. Chamfer, 0.
2. Flat, close to a chamfer.
3. Soft.
4. Round, 0.5, the circular default.
5. Sharp, 1, the fullest the fillet builds, barely off the corner.

## Continuity

The three icons in the fillet box pick how the round meets the faces. Keys 1, 2 and 3 pick them too, or Alt+1, Alt+2 and Alt+3 while you type the size.

1. G1: a circular round.
2. G2: eases into the faces with no jump in curvature, so the highlight runs on smoothly.
3. G3: also has no jump in how fast the curvature changes.

While you drag, the preview shows the picked shape, and it changes as soon as you pick another one.

G2 sets back 1.55 times the radius and G3 1.46 times, so on a narrow face they run off it sooner than G1. Every shape of the chip works with all three.

G2 and G3 build on:

1. a line between two flat faces, at any angle, inside or outside
2. a line where a face curves across it and keeps its shape along it, such as the straight edges of a half round post
3. a full round rim, of a cylinder, a cone, a dome or a ring
4. an edge where the faces change along it, such as the rim of a hole through a pipe
5. the corner where three square faces meet with equal radii

Beside a face that curves across the edge only smaller sizes fit, and a size that is too large says the largest that does. If the round cannot keep the chosen continuity along the edge, try G1. Where rounds meet at a corner beside a curved face they cross in a crease, and the step says so.

## Rows of the step

1. Size Type: Radius, or Chord Length, which sizes the round by the width across it.
2. Type, on a chamfer: Equal Distance, or Two-Distance with its own Distance 2.
3. Include Tangent Edges: on by default. Off, the round stops at the picked edges.
