# Environment and camera

The Environment tab of the Render workspace sets the room and the light around the part. The Camera tab keeps views, sets the lens and saves a picture.

![The Environment tab with six studios, Rotation, Brightness, Backdrop, Floor and Key light](../img/environment-tab.png)

## Pick a room

Each tile shows a few finishes in the light of its room. A metal is almost all reflection, so the room changes it the most. The Model workspace uses the same room.

| Studio | Look |
| --- | --- |
| Studio | Neutral, even light, the default |
| Soft box | One large light above, for a product picture |
| Warm key | Orange light, blue fill |
| Dusk | Dark, with a bright rim |
| Bright room | High key, white walls |
| Flat | Sky and ground only, easiest to read |

For a room of your own, press Import HDR… under Your environments and pick a panorama. Exposure evens out how bright the file is. The document carries the file, so it opens with the same light on another computer. Save as… keeps the whole look under a name.

## Light the part

1. Rotation turns the room around the part.
2. Brightness sets how strongly the room and the key light light it. At 0.00x only your own [lights](lights.md) and glowing faces are left. The Model workspace keeps at least 0.40x, and brightens a dark panorama until the part can be seen.
3. Under Key light, press Aim and drag the sun on the model. Enter keeps it, Esc puts it back, and Reset returns to the default. With an HDR there is no key light.
4. Shadows adds a real shadow from the key light. It is off to start with.
5. Bloom spills light off faces that glow. Set Amount to 0 for none.

## Backdrop and floor

1. Backdrop is what is behind the model: Theme, Dark, Mid gray, Light, or Environment to see the room itself.
2. Set Floor to Shadow catcher for an invisible floor that shows only the shadow. It lies under the model and follows it.
3. To put it somewhere else, choose Placed beside Position, then type the middle as X, Y and Z and the side length as Size, in mm. It stays there when the model changes and is saved with the document. Under the model takes it back.

## Show it as a print

Turn on Show as a print, under Printed look, to see layer lines and droop on the part, and set Layer height to yours. It only changes the view, not the shape or an export.

## Set the lens

![The Camera tab with the lens, depth of field, picture size and Save picture](../img/camera-tab.png)

1. Field of view: a low number keeps edges nearly parallel, like a drawing, a high one makes near corners look big. 45° is the default.
2. Blur: turn it up and pick an Aperture from f/1.4 to f/22. What the view is centered on stays sharp. It shows in Path traced only.

A straight on view has no lens, so neither does anything there.

## Save a view

A saved view keeps where the camera stands, the field of view, the projection and the shape of the picture. Saved views belong to the document, so they are there on another computer too.

1. Set up the view, then press Save this view under Saved views in the Camera tab.
2. Press a saved view to go back to it. The one on screen is highlighted.
3. To name it, right-click it and pick Rename, or press F2 while it has the keys. Enter keeps the name, Escape drops it.
4. To change it, go to the new view, right-click the saved one and pick Update to this view.
5. To remove it, right-click it and pick Delete, or press Delete while it has the keys.

Undo takes back saving, renaming, updating and deleting, one step each. Going to a saved view changes nothing in the document, and your own field of view and projection come back when you leave Render.

## Save a picture

1. Frame the view as you want it.
2. Under Picture, pick a Shape. View takes the shape of the view, at 1× to 4× its size. 1:1, 4:3, 4:5, 16:9 and 9:16 take a size in pixels, the height follows the width you type. For any other shape, type the height too.
3. For a traced picture, switch the view to [Path traced](view-modes.md) first and leave Path traced on under Picture. Samples per pixel is under Path tracer, on its Picture side.
4. For a plain picture, stay in Realtime or Matcap. Edge lines adds the outlines.
5. Press Save picture… and choose where the file goes.

With a shape other than View, the view dims what the picture leaves out. The same frame counts for Matcap, Realtime and Path traced, and the size stays set for your next model. A picture too large for this computer is saved smaller in the same shape, the line under Size says so.

While it traces, the button reads Cancel render. The grid, the origin arrows and the sketch planes are always left out.

## On a slow computer

Preferences, Viewport, Rendering mode is Normal, Performance or Potato. Performance drops the heavy effects, such as the floor, shadows and clear glass, and turns on by itself on a computer without a graphics card or with little memory. Potato is the lowest quality.
