# Picking in the view

A click picks a body, and a second click on it picks the face or edge under the cursor. Rest the pointer on a body for a moment and its face lights up, one click takes it then.

![The selected top face of a block in orange, and the tools for a face on the rail](../img/picking-top-face.png)

## Pick modes

| Key | Picks |
| --- | --- |
| 1 | Faces and edges only |
| 2 | Bodies only |
| 3 | A body, then its faces. This is the default |

The same choice is under Select, in the Appearance tab of the Views button.

## Take several

1. Ctrl+click or Shift+click adds to the selection.
2. Drag a box to the right to take what lies fully inside it.
3. Drag a box to the left to take anything it touches.
4. Press Tab while dragging to choose what the box takes: everything, faces, sketch profiles, edges or bodies.

## Seeing through

1. X sees through the model, so you can pick what is behind.
2. Shift+X shows edges only.

## Delete a face

Select a face and press Delete. The face goes and the solid heals over the hole, even on an imported model. It is a quick way to take a hole or a fillet off a part you did not draw.

## Move the tool card

When the card of a tool covers what you want to click, drag it aside by its title. FundaCAD keeps the place for the next tools too, and a double-click on the title puts the card back. The value box beside the part has a small move icon that works the same way.

## Pick with keys

Click empty space or press F6 until focus is on the view, then use these keys. They walk the list of [the Geometry tab](items.md#the-geometry-tab), with its filters.

| Key | What it does |
| --- | --- |
| `]`, `[` | Light the next or previous row. The line at the bottom of the view names it |
| Shift+`]`, Shift+`[` | Switch between Faces, Edges and Planes |
| Enter | Select the lit row, or start a sketch on a lit plane |
| Space | Add the lit row or take it out again |
| Esc | Put the light out and clear the selection |

A tool that waits for a pick takes the lit row with Enter too. To fillet two edges:

1. Press Shift+`]` until the line says Edges.
2. Step to the first edge and press Enter, step to the second and press Space.
3. Press F, type a radius and press Enter.

Next Face, Previous Face, Next Edge and Previous Edge in the command palette (Ctrl+K) select the row straight away. You can [give them a key](../reference/shortcuts.md#change-a-key). Corner points cannot be stepped to, a click is the way to pick those.

## The view as text

Describe Model, in the command palette, opens a window with every body, its size, the center of its box and its volume, then the steps and the view. Describe Selection does the same for what is selected. Both have Copy as text, which is handy when you ask someone for help with a part.
