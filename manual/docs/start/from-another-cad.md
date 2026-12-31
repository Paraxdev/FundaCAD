# Coming from another CAD program

If you already model in 3D, most of FundaCAD will feel familiar. Find the kind of program you know below, it tells you what is the same and what to watch for.

## You know a history based program

You sketch, extrude, round the edges, and change a number later. FundaCAD works the same way.

| You are used to | In FundaCAD |
| --- | --- |
| A tree or timeline of features | The [History card](../model/timeline.md), Ctrl+Shift+2 |
| A sketch that has to be fully defined | A sketch may stay loose. The palette says what can still move, see [Constraints](../sketch/constraints.md) |
| Named dimensions and equations | [Parameters](../model/parameters.md), under Assemble on the rail |
| Rolling back to add a step in the middle | The marker between the steps in the History |
| Parts and assemblies in separate files | One file holds all the bodies. [Joint](../model/joint.md) fits them together and [Insert Document](../files/link.md) brings in another file |
| Choosing join or cut for each extrude | Drag away from a body to add to it, into it to cut. Operation in the step's rows sets it, or makes a new body |

## You know a direct modeler

You push and pull faces and never look at a feature list. You can start that way here too.

![The top of a block pulled up by 8 mm, with the arrow and the value box on it](../img/presspull-top.png)

1. Press Q for [Press/Pull](../model/press-pull.md), click a face and drag the arrow.
2. To drag faces with no tool open, switch on Drag faces to push and pull in Edit, Preferences, Navigation.
3. Each change is still kept as a step, so you can go back and type a better number. [History and direct edits](../model/history-and-edits.md) shows how the two fit together.
4. An imported STEP file works the same way, although it has no steps of its own.

## You know a mesh modeler

You shape points, edges and polygons. Here a part is a solid with exact faces, a cylinder is really round and has no segments.

| You are used to | In FundaCAD |
| --- | --- |
| Moving vertices and edges by hand | [Freeform](../model/freeform.md), a smooth body with a cage of points you pull |
| Bevel | [Fillet or chamfer](../model/fillet-chamfer.md), F and B |
| Boolean modifiers | [Union, Subtract and Intersect](../model/combine.md) |
| An extrude of a face | Press/Pull on a face, or a [sketch](../sketch/start.md) on it and Extrude |
| Subdividing to get a smooth surface | Not needed, only the [export](../files/export.md) turns the part into triangles |
| Editing an STL | A mesh comes in with flat faces only, see [Clean up a mesh](../files/mesh-tools.md) |

Sizes matter more than in a mesh program. Type them while a tool is open, instead of scaling by eye.

## Moving around

Left always selects. At first, a right drag turns the view, and a middle drag or Shift and a right drag moves it.

If your hands know another way, open Edit, Preferences, Navigation and pick one under Mouse and keys: the middle button can turn the view, with Shift or Ctrl to move it, or Alt and the left button.

## Bring your work along

1. Export from the old program as STEP if it can. Solids arrive as solids, with their colors.
2. Use STL, 3MF or OBJ only when there is nothing better, they hold triangles and not the real shape.
3. Bring drawings in as DXF or SVG, they become sketches.

The steps and sizes of the old program do not come along, whatever the format. [Import](../files/import.md) lists every file type.

## Next

Make [Your first bracket](first-bracket.md). It takes you through a sketch, an extrude, holes and an export, and you will know where everything is.
