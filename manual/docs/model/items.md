# The Items card

The Items card lists what is in the document. Ctrl+Shift+1 shows or hides it.

![The Items card with a Hardware element that holds two bodies, one of them hidden](../img/items-groups.png)

Origin, Bodies and Sketches are always there. Planes, Datums, Joints, Mechanisms, Lights and Parameters appear once you have one. The list at the top shows only one kind: All items, Bodies, Planes and axes, or Sketches.

## Rows

1. Click selects a row, Ctrl+click adds one, and Shift+click takes a run.
2. Double-click opens a step such as a sketch, and renames a body. F2 renames the selected row.
3. Right-click a body for Move to, Material, Visibility, Rename and Delete.
4. Right-click a sketch to edit it, or to export it as DXF or SVG.

While a new sketch waits for its plane, click a plane under Origin or Planes to start on it.

## Hiding

1. Click a row's eye to hide or show it.
2. Alt+click an eye to show only that row, and Alt+click it again to bring the rest back.
3. H hides the selected bodies, and Shift+H shows them all.
4. The More button at the top of the card hides the selected bodies, shows the hidden ones or swaps the two.

A hidden body is left out of any join, cut or intersect, unless the step names it as a target.

## Elements

An element is a folder for bodies.

1. Right-click the Bodies heading and choose New element.
2. Drag bodies onto the element. Dropping one body onto another puts both in a new element.

Clicking an element selects every body inside it, and its eye hides or shows them all.

## The Geometry tab

The Geometry tab, beside Items, lists the faces, edges and vertices of one body and the planes of the document. Use it to see what a body is made of, or to find a face something else covers. Browse Faces and Edges in the command palette (Ctrl+K) opens it.

1. Body picks the body to list.
2. Faces, Edges, Vertices and Planes pick the list. A vertex is where edges end.
3. Type and Facing narrow it, for example to flat faces that face up. Edges have no Facing, planes have only Facing, and vertices have neither.

| Row | Beside it |
| --- | --- |
| Flat face 4 | its area, the way it faces and the step that made it |
| Straight edge 11 | its length |
| Round edge 3 | its diameter, or its radius when it is an arc |
| Vertex 3 | its X, Y and Z |
| XY plane | origin |

Hover a row to light it in the view. The number is the row's place on its body, and it can change after a build. A list shows 100 rows at a time, and Previous and Next turn the page.

A click on a row marks it, and gives it to a sketch that waits for its plane. To select a face or an edge from this list, step to it with [the bracket keys](picking.md#pick-with-keys). Datum Point, Datum Axis and Plane, 3 Pts take a vertex row too.
