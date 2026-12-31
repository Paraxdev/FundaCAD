# Edit a material

Click a tile in the Library and the panel under the grid shows its settings. A change shows on every part that wears the material.

![Material panel for Steel with Metalness, Roughness, Transmission, Emission and Clearcoat sliders](../img/render-material-sliders.png)

## The main settings

| Setting | What it does |
|---|---|
| Name | The name on the tile. |
| Color | The base color. |
| Metalness | Runs from plastic to bare metal. |
| Roughness | Runs from mirror to matte. |
| Transmission | How see-through it is, high gives glass. |
| Emission | Makes the material glow. |
| Clearcoat | A shiny layer on top, like lacquer. |
| Thin film | A soap bubble shimmer. |
| Highlight tint | Colors the reflections, Clear sets them back to white. |

Advanced opens Sheen and Anisotropy, and Scatter (mm) on glass.

## Emission

The warning triangle beside Emission marks a heavy effect. Every glowing body adds lights and shadows, which can slow the view on a large model, so a thin bar under the slider shows the lights filling in.

1. Lights other parts appears once Emission is above zero. Untick it to glow without lighting the parts around it.
2. The glow spills light only while Bloom Amount, on the Environment tab, is above zero.

## Glass

A see-through material that is not metal gets Glass settings.

1. Water, Glass, Crystal and Diamond set how strongly it bends light. The IOR slider sets it by number.
2. Thickness is how much glass the light passes through. It is auto, measured on each body, until you move it, and Auto sets it back.
3. Dispersion splits the light into rainbow colors, it shows on thick glass.
4. Tint colors the glass the deeper the light goes, Tint depth sets how deep.
5. Roughness frosts the glass.

Performance mode, under Viewport in Preferences, draws glass as plain see-through.

## Surface

A pattern on the surface, such as noise, scratches or brushed metal, is built in [the node editor](graph.md). Press Nodes beside the material's name.

Texture sets how the patterns of a material lie on the part, without the node editor. It is there for every material that has a pattern or a picture.

| Setting | What it does |
|---|---|
| Size | Makes the pattern larger or smaller, 1.00× is the size it was made in. |
| Rotation | Turns it about the vertical. |
| Tilt | Tips it up from flat. |
| Roll | Turns it about its own length. |
| Move X, Move Y, Move Z | Shifts it, in mm. |

The settings are the numbers of the Move, turn, scale node, which the first change adds to the material. When other nodes already place the pattern, the section says so and you change it there.

None of this changes the shape. For a texture that prints, use [Surface Texture](../plugins/texture.md).
