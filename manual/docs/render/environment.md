# Environment and camera

The Environment tab of the Render workspace sets the room and the light around the part. The Camera tab keeps views, sets the lens and saves a picture.

## Pick a room

The Studio section of the Environment tab has six built in rooms. A metal is almost all reflection, so the room changes it the most.

| Room        | Look                                  |
| ----------- | ------------------------------------- |
| Studio      | Neutral room, even light, the default |
| Soft box    | One big light, product shot           |
| Warm key    | Warm light, cool shade                |
| Dusk        | Dark, with a bright rim               |
| Bright room | High key, white walls                 |
| Flat        | No reflections, easiest to read       |

## Light the part with your own HDR

1. Under Your environments, press Import HDR... and pick an .hdr or .exr panorama. You can also drop the file on the window.
2. Turn Rotation to swing the panorama round the part.
3. Use Exposure to even out how bright the file itself is, in stops.
4. Press Backdrop color behind to show the panorama behind the model instead.
5. Press Save as... and type a name to keep the whole look. Saved rooms have Rename and Delete.

A document lit by an HDR carries it, so it opens with the same light on another computer. An HDR lights the scene alone, with no key light.

## Brightness, backdrop and floor

1. Environment brightness: Amount sets how strongly the room, the key light and the fill light the model and show in its reflections, from 0.00x to 2.00x. At 0.00x only your scene lights and glowing faces light the model, so with no scene lights it renders black. Scene lights keep their own strength at any brightness. The Model workspace never goes darker than 0.40x.
2. Backdrop: the color behind the model, Theme, Dark, Mid gray or Light.
3. Floor: None, or Shadow catcher for an invisible floor that shows only the model's shadow. The Model and Render workspaces each keep their own floor, None by default. Performance mode has no floor.

## Key light, bloom and shadows

1. Key light: press Aim and drag the sun on the model to swing the light that casts the shadows, or type an Azimuth and Elevation. Enter keeps it, Esc puts it back. Reset returns to the default.
2. Bloom: Amount spills light off faces with Emission turned up, none at zero. In the Path traced view bright highlights spill too.
3. Shadows: Cast shadows adds a real shadow from the key light, off by default. It stays off in Performance mode and with an HDR.

## For a slow computer

Rendering mode in Preferences, Viewport, is Normal, Performance or Potato.

1. Performance mode drops the heavy effects, glass refraction, a high pixel ratio and the extra lights from glowing parts. It turns on by itself on a weak GPU.
2. Potato mode is the lowest quality, for slow or virtual machines, and includes Performance mode.

Denoise and Tracer on this tab set up Path traced, see [View modes](view-modes.md).

## Set the lens

![The Camera tab of the Render workspace with the Field of view slider](../img/render-camera-tab.png)

1. Field of view runs from 15° to 70°, 45° by default. A low value keeps edges nearly parallel, like a technical drawing, a high one throws the near corner at you, like a product shot.
2. Depth of field: Blur is off at zero. Turn it up, then pick an Aperture from f/1.4 to f/22. What the view is centered on stays sharp, so aim at what you want in focus.

A straight-on view has no lens, so neither setting does anything there.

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
3. For a traced picture, switch the view to Path traced (Z), see [View modes](view-modes.md). Once the picture starts clearing, Path traced and Samples show under Picture. Leave Path traced on and pick Samples: 64, 256 or 1024.
4. For a plain picture, stay in Realtime or Matcap, or turn Path traced off. Edge lines adds the outlines, and Reference images keeps your reference images in, when the model has some.
5. Press Save picture… and choose where the file goes.

With a shape other than View, the view dims what the picture leaves out. The same frame counts for Matcap, Realtime and Path traced, and the size stays set for your next model. A picture too large for this computer is saved smaller in the same shape, the line under Size says so.

While it traces, the button reads Cancel render and a bar under it counts the samples, press the button again (Enter or Space), or Escape anywhere in the Camera tab, to cancel. While the picture is being saved the button reads Saving picture… and waits. The grid, the origin arrows and the sketch planes are always left out.
