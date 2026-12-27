# The node editor

The Material nodes editor shows a material as a graph of small blocks called nodes. It is the same material the Material tab shows as fields, so a change in one shows in the other. It opens over the lower part of the view, with your part above it as a live preview.

![The node editor with a Noise pattern node wired into the material](../img/render-node-editor.png)

## Open it

1. In the Render workspace, pick a material on the Material tab.
2. Press Edit nodes beside its name.
3. Close puts it away. Every change is an undo step.

A new graph has a Material node wired into Surface out. The Material node holds the material's Color, Metalness, Roughness, IOR, Glass, Translucency, Emission and Clearcoat.

## Add and wire nodes

1. Press Add, or Shift+A for a menu at the pointer. Type to search the list.
2. Drag from a node's output dot to an input dot of another node.
3. Drag off a wired input to unplug it, or hold Ctrl and right drag across wires to cut them.

| Kind | Nodes |
| --- | --- |
| Patterns | Noise pattern, Cell pattern, Wave pattern, Scratch pattern, Brushed pattern, Picture, Brick, Tiles, Checker, Dots, Gradient by position, Wood, Marble, White noise, Flakes, Random per body |
| Edges | Edge angle, Edge wear, Ambient occlusion |
| Color | Gradient, Two color blend, Blend, Color blend, Invert, Hue and saturation, Brightness and contrast, Gamma, Curve, Color |
| Math | Calculate, Remap, Number, Switch |
| Vectors | Position, Surface direction, "Move, turn, scale", Split, Combine, Vector math |
| Surface | Bump, Mix materials, Library material |

Bump turns a height into a bumped normal for the Material node's Normal input.

## Build with bricks, tiles and grain

Every size is in mm. A pattern too small to see from where you stand turns into its average color, so it does not flicker.

| Node | What it draws |
| --- | --- |
| Brick | Rows of bricks. Row shift sets how far each row is moved, 0.5 is half a brick |
| Tiles | Square, Hexagon or Herringbone. Herringbone also has a height, its width is rounded to a whole number of heights |
| Checker | Two colors in squares |
| Dots | Round dots in rows, 1 on a dot and 0 between them |
| Gradient by position | From 0 to 1 along an axis, from the center of the body or around an axis |
| Wood, Marble | A block with the grain running through it, so a cut face shows it go on |
| White noise | A random number for each small cube |
| Flakes | Small flakes that each face their own way, for metallic paint |
| Random per body | One number for each body, so copies can differ |

Brick, Tiles, Dots and Cell pattern have a Random output, a number for each brick, tile, dot or cell. Joint is 1 between tiles. Wire Value into Bump for relief, and Normal of Flakes into the Material node's Normal.

Edge blend softens where the six sides meet on a round part.

## Calculate, Remap and change colors

Calculate lists its operations in four groups.

| Group | Operations |
| --- | --- |
| Arithmetic | Add, Subtract, Multiply, Divide, Power, Logarithm, Square root, Absolute, Sign |
| Compare | Minimum, Maximum, Smooth minimum, Smooth maximum, Greater than, Less than, Equal |
| Rounding | Round, Round down, Round up, Fraction, Remainder, Wrap, Ping-pong, Snap to step |
| Angles | Sine, Cosine, Tangent, in radians |

Greater than, Less than and Equal give 1 or 0, Equal within its Tolerance. An operation that reads one number shows only A. A result with no value, such as a division by 0, is 0. Keep 0 to 1 holds the result in that range.

Remap carries a number from one range to another. Linear keeps going past the ends unless Keep 0 to 1 is set, Smooth eases into both ends and Stepped jumps in as many steps as you give it.

Color blend puts color B over color A by Amount, with Mix, Multiply, Screen, Overlay, Add, Subtract, Darken, Lighten, Difference, Soft light, Hue, Saturation, Color or Value.

Invert, Hue and saturation, Brightness and contrast, Gamma and Curve change one color. Curve shows a small plot: click the line to add a point, drag a point to move it, and press Delete to remove the picked one. A curve holds 2 to 8 points and changes red, green and blue alike.

## Put a picture on a part

1. Add a Picture node and click its File row, or drop a PNG, JPEG or WebP on the canvas. A file dropped on a Picture node replaces its picture.
2. Wire Color into the Material node's Color. Value is the picture's lightness and Alpha its transparency.
3. Set Width in mm. The height follows the picture's shape.

Box puts the picture on from six sides and Edge blend softens where they meet. Flat, Cylinder and Sphere wrap it around the middle of the part. Repeat set to Once places it a single time, for a logo, and the material shows around it.

Set Use as to Data for a roughness map, and to Normal map for a normal map, which adds a Normal output. For relief from a height map, wire Value into Bump.

For a label on one side, set Projection to **Decal (+)** or **Decal (−)** and choose the axis. For example, on a box with a horizontal lid choose Z and the positive side for the top, or the negative side for the bottom. Only surfaces facing that direction receive the image. This applies to every body using the material.

A decal appears once. Use Width, rotation and the two offsets to place it. Connect the picture directly to Color to let the material show through transparent pixels. Changing back to Flat restores your previous Repeat setting.

The picture is kept inside the .funda file and in an exported material library. If a File row says the file is missing, choose it again.

## Move and bend a pattern

Every pattern and the Picture node has a Position input. Unplugged, the pattern is drawn at the point of the surface. A wire says where to read it instead.

1. Position gives that point in mm. World counts from the model's origin, Body from the middle of the body.
2. Move, turn, scale places the pattern: it is moved, turned around X, Y and Z, and enlarged.
3. Surface direction gives the way the surface faces, and the way to the viewer.
4. Vector math adds, scales, turns and measures vectors. Split and Combine take one apart into X, Y and Z and put it back together. A direction of zero length counts as Z.

To bend a wave into marble:

1. Add a Noise pattern and wire it into A of a Vector math node set to Scale. Set the factor to how far the wave may bend, in mm.
2. Add a second Vector math node set to Add. Wire Position into A and the scaled noise into B.
3. Wire the result into the Position input of a Wave pattern, and the wave into a Gradient.

Marble in the library is made this way.

A square socket carries a vector. A number wired into one fills X, Y and Z, a vector wired into a number gives its length, and a color and a vector pass into each other as red, green and blue for X, Y and Z.

Switch passes on one of up to 6 inputs, the one its whole number names. Kind says whether they are numbers, colors or vectors.

Bump works on a bent pattern too. It reads everything wired into its height three times per point, so a long chain in front of a Bump costs more than the same chain in front of a color.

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
