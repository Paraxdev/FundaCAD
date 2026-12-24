# The node editor

The Material nodes editor shows a material as a graph of small blocks called nodes. It is the same material the Material tab shows as fields, so a change in one shows in the other. It opens over the lower part of the view, with your part above it as a live preview.

![The node editor with a Noise pattern node wired into the material](../img/render-node-editor.png)

## Open it

1. In the Render workspace, pick a material on the Material tab.
2. Press Edit nodes beside its name.
3. Close puts it away. Every change is an undo step.

A new graph has a Material node wired into Surface out. The Material node holds the material's Colour, Metalness, Roughness, IOR, Glass, Translucency, Emission and Clearcoat.

## Add and wire nodes

1. Press Add, or Shift+A for a menu at the pointer. Type to search the list.
2. Drag from a node's output dot to an input dot of another node.
3. Drag off a wired input to unplug it, or hold Ctrl and right drag across wires to cut them.

| Kind | Nodes |
| --- | --- |
| Pattern | Picture, Noise pattern, Cell pattern, Wave pattern, Scratch pattern, Brushed pattern |
| Colour | Gradient, Two colour blend, Blend, Colour |
| Convert | Edge angle, Calculate, Bump |
| Material | Mix materials, Library material |
| Input | Number |

Calculate takes Add, Subtract, Multiply, Minimum, Maximum or Power. Bump turns a height into a bumped normal for the Material node's Normal input.

## Put a picture on a part

1. Add a Picture node and click its File row, or drop a PNG, JPEG or WebP on the canvas. A file dropped on a Picture node replaces its picture.
2. Wire Color into the Material node's Colour. Value is the picture's lightness and Alpha its transparency.
3. Set Width in mm. The height follows the picture's shape.

Box puts the picture on from six sides and Edge blend softens where they meet. Flat, Cylinder and Sphere wrap it around the middle of the part. Repeat set to Once places it a single time, for a logo, and the material shows around it.

Set Use as to Data for a roughness map, and to Normal map for a normal map, which adds a Normal output. For relief from a height map, wire Value into Bump.

The picture is kept inside the .funda file and in an exported material library. If a File row says the file is missing, choose it again.

## Mix two materials

1. On the Material tab, press Mix with… and pick the second material. The node editor shows it as a Mix materials node with a Library material node wired into B.
2. Wire a pattern or a picture into Amount. 0 shows A and 1 shows B.

Chipped paint on steel and Dusty plastic in the library are made this way, open one to see how.

The Material tab lists A, B and Amount. Choose… swaps the material and Open goes to it. A mix can feed another mix, and with one side unplugged the other shows alone.

A Library material follows every edit of the material it names. A material made with yours is refused, since it would hold itself. If the original is deleted, the node keeps its last look and shows a warning.

Colors, relief and every other input blend. Path traced sends each light path through glass or solid by chance, Realtime blends the two, and the outlines of parts behind the glass show through its solid areas too.

## Drive glass and glow

Every input of the Material node takes a wire, Glass, IOR, Tint, Tint depth and Clearcoat too, so one part can be clear in one place and frosted in another.

A value wired into Emission sets how strongly the material's own color glows. A color wired in is the light itself. Path traced lights the parts around it with what the graph shows. Realtime lights them with the average glow in the material's color.

Dispersion shows in Path traced only.

A graph can hold up to 128 steps after equal parts are shared. If it is too big, the Material tab names the inputs that are left out, so take some nodes out.

## Find your way around

| Key or mouse | What it does |
| --- | --- |
| Middle drag | Pan |
| Wheel | Zoom |
| Home | Frame every node |
| Shift+A | Add a node |
| X or Delete | Delete the selected nodes |
| M | Mute a node, so it passes its input straight on |
| Ctrl+right drag | Cut wires |
