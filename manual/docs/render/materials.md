# Materials

Materials change how a part looks on screen, not how it prints. Use them to tell parts apart and to make a picture. A GLB export carries them along.

![A part with several materials in the Render workspace](../img/render-materials.png)

## Open the Render workspace

Pick Render on the Model and Render switch in the title bar, or Materials under Inspect. Its panel has three tabs: Material, Environment and Camera. Materials can only be changed here, or by [an AI assistant](../ai/sharing.md#ask-for-a-material).

## Put a material on a part

1. Select the bodies or faces in the model.
2. Click a tile in the Library. The panel below previews it, the model does not change yet.
3. Double-click the tile, or press the Apply button, to use it. It names what it dresses, such as Apply to 1 body.

You can also drag a tile straight onto the model. Dropping on a face dresses only that face, hold Shift while you drop to dress the whole body.

Clear takes the material off the selection. The tile the selection wears has an Applied badge.

## Previews in the Library

Each tile shows its material on a small rendered ball, lit the same way for every material, so glass, metal and glowing finishes look as they will in Realtime and in a render. The first time a material is shown its ball is drawn as Realtime shows it, then a path traced picture renders in the background, one at a time and at low load, and takes its place. While you drag a slider the ball follows in Realtime. Rendered balls are kept in `%LOCALAPPDATA%\FundaCAD 2\previews` on Windows, `~/Library/Application Support/FundaCAD 2/previews` on macOS and `~/.local/share/FundaCAD 2/previews` on Linux, about 4 KB each and never more than 8 MB in all. Deleting the folder is safe, the balls render again when needed.

## Subsurface color

Subsurface lets light travel under the surface, as in wax, skin, jade or soap. Once Subsurface is above 0, a Subsurface color row appears under it, with a swatch, its hex code and an R, G and B slider. Each slider sets how far that color travels inside the part, so the strongest channel tints the light that glows through thin edges and past the shadow line. Set all three to 1 for a white glow.

## Keep the library tidy

1. In this document lists the materials the model wears, with how many bodies and faces wear each.
2. Search materials filters the tiles by name.
3. New adds a copy of the selected material for you to change.
4. Ctrl or Shift click picks several tiles, then Remove from the model, Delete or Deselect.
5. Right-click a tile to apply it, Duplicate, Remove from the model or Delete it, Del deletes too. Whatever wore a deleted material goes back to the default gray.
6. Import… and Export… at the bottom share a material library file between documents.
