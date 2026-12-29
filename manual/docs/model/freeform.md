# Freeform bodies

Freeform makes a smooth body you shape by hand: pull its points, edges and faces and the surface follows. Use it for grips, casings and other soft shapes that sketches do not reach. It is under Create on the rail.

<!-- shot: freeform-pull | rounded block with one point pulled up by the gizmo -->

## Making one

1. Click Freeform and choose a shape in the card: Block, Ball, Rod, Ring or Sheet.
2. Set its size and how many faces it has. More faces give more points to pull. The first change to the shape removes these rows.
3. Click a point, an edge or a face of the body. Shift or Ctrl adds to the selection, and a drag from empty space draws a box around several.
4. Drag it, or use the gizmo: arrows move, rings turn and cubes scale. X, Y and Z in the card take exact values.
5. Press Enter or Done to keep the body. Cancel takes back everything since you opened it.

On a touchscreen tap a part first, then drag it. Each tap adds another part, a second tap on the same one lets go of it, and a tap on empty space lets go of all. A drag from anywhere else turns the view.

Double-click the step in the History card to shape the body again. While the card is open, Undo takes back one change at a time.

## Picking

| Setting | What it does |
|---|---|
| All, Points, Edges, Faces | Limits clicks to one kind of part |
| On surface | Points and edges lie on the smooth surface |
| On cage | Shows the straight cage that shapes the surface |

## Changing the shape

The card lists what fits the parts you have picked.

| Button | Pick | What it does |
|---|---|---|
| Edge loop | One edge | Cuts a new edge all the way around |
| Add points | Edges or faces | Adds a point in the middle of each |
| Join points | Two points of one face | Splits the face with a new edge |
| Extrude | Faces | Pushes them out by the distance, a negative one pushes in |
| Inset | Faces | Puts a smaller face inside each |
| Bridge | Two faces | Makes a tunnel between them |
| Sharpen | Edges | Makes them sharp, the same button makes them smooth again |
| Weld | Points, or two open edges | Merges them |
| Unweld | Edges | Opens the body along them |
| Fill hole | One open edge | Closes the hole with a face |
| Refine | Nothing | Splits each face into four, the shape stays |
| Thicken | Nothing, on an open surface | Gives it a thickness and closes it |
| Delete | Any part | Removes it |

Symmetry mirrors every change across the plane through the middle of the body, for X, Y or Z. Move the whole body and the planes go with it.

## Result

A closed body can be a solid or a surface. A solid can also be joined to, cut from or intersected with the bodies you have, with Operation. An open one, such as a Sheet or a body with a deleted face, is always a surface.
