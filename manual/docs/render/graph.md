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
| Pattern | Noise pattern, Cell pattern, Wave pattern, Scratch pattern, Brushed pattern |
| Image | Picture |
| Colour | Gradient, Two colour blend, Blend, Colour |
| Convert | Edge angle, Calculate, Bump |
| Input | Number |

Calculate takes Add, Subtract, Multiply, Minimum, Maximum or Power. Bump turns a height into a bumped normal for the Material node's Normal input.

## Put a picture on a part

1. Add a Picture node and click its File row, or drop a PNG, JPEG or WebP on the canvas. A file dropped on a Picture node replaces its picture.
2. Wire Color into the Material node's Colour. Value is the picture's lightness and Alpha its transparency.
3. Set Width in mm. The height follows the picture's shape.

Box puts the picture on from six sides and Edge blend softens where they meet. Flat, Cylinder and Sphere wrap it around the middle of the part. Repeat set to Once places it a single time, for a logo, and the material shows around it.

Set Use as to Data for a roughness map, and to Normal map for a normal map, which adds a Normal output. For relief from a height map, wire Value into Bump.

The picture is kept inside the .funda file and in an exported material library. If a File row says the file is missing, choose it again.

An input the renderers do not draw yet is listed under the material on the Material tab.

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
