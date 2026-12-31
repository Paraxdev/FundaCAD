# Freeform bodies

Freeform makes a smooth body you shape by hand: pull its points, edges and faces and the surface follows. Use it for grips, casings and other soft shapes that sketches do not reach. It is under Create on the rail.

![A freeform block with the net of points and edges on it, beside the Freeform card](../img/freeform-block.png)

## Making one

1. Click Freeform and choose a shape in the card: Block, Ball, Rod, Ring or Sheet, or one made [from a sketch](#from-a-sketch).
2. Set its size and how many faces it has. More faces give more points to pull. The first change to the shape removes these rows.
3. Click a point, an edge or a face of the body. Shift or Ctrl adds to the selection, and a drag from empty space draws a box around several.
4. Drag it, or use the gizmo: arrows move, rings turn and cubes scale. X, Y and Z in the card take exact values.
5. Press Enter or Done to keep the body. Cancel takes back everything since you opened it.

On a touchscreen tap a part first, then drag it. Each tap adds another part, a second tap on the same one lets go of it, and a tap on empty space lets go of all. A drag from anywhere else turns the view.

Double-click the step in the History card to shape the body again. While the card is open, Undo takes back one change at a time.

## From a sketch

| Shape | What it does |
|---|---|
| Extrusion | Raises a closed area by the height, a negative one goes to the other side. Holes go through |
| Revolution | Turns a closed area about an axis, all the way or by an angle |
| Pipe | Follows a line or a ring of lines with a round section |

Select an area or a sketch before you click Freeform and the body starts from it, as an Extrusion, or as a Pipe when the sketch has only open lines. In the card you can choose another sketch, area, line or axis. The axes are the construction lines of the sketch, its X and Y and the straight sides of the area, as long as the area lies on one side of them.

Corners you drew stay sharp and curves are smooth. More points on the outline follow a curve more closely. The body does not change when you edit the sketch later.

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
