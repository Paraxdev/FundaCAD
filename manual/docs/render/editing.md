# Edit a material

On the Material tab, click a material's tile. Its settings open under the grid, with a ball that shows it. A change shows on every part that wears the material, and the line under the name says where that is.

![The settings of a material with Type, Color, Metalness and Roughness under its preview](../img/material-settings.png)

## Start with Type

Type sets the fields that make one kind of material and shows the sections it needs: Plastic, Metal, Brushed metal, Car paint, Glass, Wax or skin, Fabric, Clay, Iridescent or Light. Pick the nearest, then change what is left.

## The settings

A folded section shows Off, or its value.

| Section | What it does |
|---|---|
| Surface | Color, Metalness (plastic to bare metal), Roughness (mirror to matte), Chalkiness, Normal and Displacement |
| Glass | Lets light through. IOR is how strongly it bends light |
| Subsurface Scattering | Lets light travel under the surface, as in skin or wax |
| Highlight | How strong and what color the reflections are, and how far they stretch |
| Sheen | A soft shine at the edges, as on velvet |
| Clearcoat | A shiny layer on top, like lacquer. Its thickness in mm sets how deep the pattern lies below it |
| Thin film | The colors of a soap bubble, set by its thickness in nm |
| Emission | Makes the material glow |
| Wear | Worn edges and dirt in the corners |

## Make glass

1. Set Type to Glass.
2. Pick Water, Glass, Crystal or Diamond, or type the IOR.
3. Tint colors the glass the deeper the light goes, and Tint depth in mm sets how deep.
4. Thin sheet is for windows and bags, light goes straight through them.
5. Dispersion splits light into rainbow colors. It shows on thick glass in Path traced.
6. Raise Roughness, under Surface, to frost it.

## Make wax, skin or marble

1. Open Subsurface Scattering and pick Skin, Wax, Milk, Marble or Jade.
2. Raise Amount until thin parts let light through.
3. Reach is how far the light travels inside. The color that travels farthest tints the thin edges.

## Make it glow

1. Raise Emission.
2. Leave Lights other parts on to light what is around it. Every glowing part adds lights, which can slow the view on a large model.
3. Turn Bloom up on the [Environment tab](environment.md#light-the-part) for a halo around it.

## Use a picture or a pattern

1. Press the round button beside a field, Plug a source.
2. Pick a pattern or a picture. The field shows its name in place of the slider.
3. The button now has Change the source, Disconnect, Remove and Show in nodes.

For more than one pattern in a row, press Nodes beside the name to open [the node editor](graph.md).

## Move or scale a pattern

Texture sets how the patterns of a material lie on the part, without the node editor. It is there for every material that has a pattern or a picture.

| Setting | What it does |
|---|---|
| Size | Makes the pattern larger or smaller, 1.00× is the size it was made in. |
| Rotation | Turns it about the vertical. |
| Tilt | Tips it up from flat. |
| Roll | Turns it about its own length. |
| Grain | Lays the grain along X, Y, Z or the longest side of the picked body. |
| Move X, Move Y, Move Z | Shifts it, in mm. |

Longest side needs one picked body that wears the material. When other bodies wear it too, the picked one gets a copy of its own, so the others stay as they are.

The settings are the numbers of the Move, turn, scale node, which the first change adds to the material. When other nodes already place the pattern, the section says so and you change it there.

None of this changes the shape. For a texture that prints, use [Surface Texture](../plugins/texture.md).
