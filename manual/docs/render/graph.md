# The node editor

The Shader Editor shows a material as a graph of small blocks called nodes. It is the same material the Material tab shows as fields, so a change in one shows in the other. It opens over the lower part of the view, with your part above it as a live preview.

![The node editor with a Noise node wired into Output](../img/render-node-editor.png)

## Open it

1. In the Render workspace, pick a material on the Material tab.
2. Press Edit nodes beside its name.
3. Close puts it away. Every change is an undo step.

A new graph has a Principled BSDF node wired into Material Output. Principled BSDF holds the material's Base Color, Metallic, Roughness, IOR, Transmission, Subsurface, Emission and Coat.

## Add and wire nodes

1. Press Add, or Shift+A for a menu at the pointer. Type to search the list.
2. Drag from a node's output dot to an input dot of another node.
3. Drag off a wired input to unplug it, or hold Ctrl and right drag across wires to cut them.

| Kind | Nodes |
| --- | --- |
| Texture | Noise Texture, Voronoi Texture, Wave Texture, Scratches, Brushed |
| Color | Color Ramp, Two Colour Ramp, Mix, RGB |
| Converter | Fresnel, Math, Bump |
| Input | Value |

Math takes Add, Subtract, Multiply, Minimum, Maximum or Power. Bump turns a height into a Normal for the Principled BSDF.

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
