# The node editor

The node editor shows a material as a chain of small blocks called nodes. Use it when a material needs more than one pattern or picture. The Material tab shows the same material as fields, and a change in one shows in the other.

![The node editor with three nodes, Marble, Material and Surface out](../img/material-nodes.png)

## Open it

1. In the Render workspace, click a material on the Material tab.
2. Press Nodes beside its name. The editor opens over the lower part of the view, with your part above it.
3. Close puts it away. Every change is an undo step.

A new material has one Material node wired into Surface out. Its inputs are the sections of [the Material tab](editing.md#the-settings).

## Add and wire nodes

1. Press Add, or Shift+A for a menu at the pointer. Type to search the list.
2. Drag from a dot on the right of a node to a dot on the left of another.
3. Drag off a wired input to unplug it.

| Kind | What it is for |
| --- | --- |
| Patterns | Noise, cells, waves, scratches, brick, tiles, checker, dots, wood, marble, flakes, a weave of threads, thread chips or a Picture |
| Edges | Edge wear, Edge angle and Ambient occlusion find edges and corners |
| Color | Turn a number into a color with Gradient, or blend and change colors |
| Math | Calculate, Remap a range, a fixed Number, or Switch between inputs |
| Vectors | Move, turn and bend a pattern |
| Surface | Bump for relief, Layer, Mix materials, Library material, and Surface for a plain material in between |

## Put a picture on a part

1. Add a Picture node and click its File row, or drop a PNG, JPEG or WebP on the editor.
2. Wire its Color into the Material node's Color.
3. Set Width in mm. The height follows.
4. Set Projection. Box covers all six sides, Flat, Cylinder and Sphere wrap the picture around the part.

For a label on one side, set Projection to **Decal (+)** or **Decal (−)** and choose the axis. Z with **Decal (+)** is the top. A decal appears once, and its transparent pixels show the material.

Set Use as to Normal map for a normal map, or to Data for a roughness map. The picture is kept inside the document.

## Add relief

1. Add a Bump node.
2. Wire a pattern's Value into its Height, and its Normal into the Material node's Normal.

Bump changes only how the light falls. The outline of the part stays smooth.

## Size and place a pattern

Every size is in mm. A pattern too small to see from where you stand turns into its average color, so it does not flicker.

1. Unplugged, a pattern sits at the point of the surface. Wire something into its Position to read it elsewhere.
2. **Move, turn, scale** moves the pattern, turns it around X, Y and Z, or enlarges it.
3. **Position** gives the point itself, measured In the model, From the body center or In the body's box. Take the body center when copies of a part should all look the same.
4. **Body** gives each body a random number, so copies can differ.

To bend a wave into marble, add a scaled noise to the position with Vector math and wire the result into the Position of a Wave pattern. Marble in the library shows how.

## Mix two materials

1. On the Material tab, press Mix with… and pick the second material.
2. In the editor, wire a pattern or a picture into Amount. 0 shows A and 1 shows B.

A Library material node follows every edit of the material it names. Chipped paint on steel in the library is made this way, open it to see how.

## Lay one material over another

A layer lies over the material with depth between them, like lacquer over paint. Turn the view and the lower one slides under the upper one, as it does under real resin.

![A ball of woven carbon fiber under clear resin beside one in a paint that goes from green to purple](../img/material-layers.jpg)

1. On the Material tab, press Put a layer over it and pick the material for the top.
2. In the node editor, set the Depth (mm) of the Layer node. That is how far the Base lies below the Top.
3. Set Coverage, or wire a pattern into it. At 1 the Top is everywhere, at 0 only the Base shows.
4. For more layers, wire another Layer node into Base.

What the Top does to the Base:

1. A Top that is clear, one with Glass at 1, becomes a coat. Its Color and Tint depth tint what lies below.
2. A Top that lets no light through hides the Base where it lies. Use it for flakes that cover a part of the surface.
3. Glass, Subsurface Scattering and Emission of the Base show wherever the Top does not hide them.

For one clear coat you need no Layer node. Raise Clearcoat on the Material tab and set Clearcoat thickness, the pattern below then lies that deep. The coat stays smooth over a rough or woven pattern. Wire Clearcoat normal to give it a relief of its own.

Carbon fiber and the car paints in the library are made this way, open one to see how.

## Drive glass and glow

Every input of the Material node takes a wire, so one part can be clear in one place and frosted in another. A number wired into Emission sets how strongly it glows, a color is the light itself. Dispersion shows in Path traced only.

When a graph is too big to draw, the Material tab names the inputs it leaves out. Take some nodes out.

## Keys

| Key or mouse | What it does |
| --- | --- |
| Middle drag, wheel | Pan, zoom |
| Home | Show every node |
| Shift+A | Add a node |
| X or Delete | Delete the picked nodes |
| Shift+D | Duplicate them |
| Ctrl+G | Fold them into a group |
| F2 | Rename a node |
| M | Mute a node, so it passes its input on |
| Ctrl+right drag | Cut wires |
