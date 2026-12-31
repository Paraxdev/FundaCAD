# Plugins

A plugin adds something not everyone needs, such as screws, textures or a link to your printer. All but one are on out of the box.

<!-- shot: prefs-plugins | Plugins page with a switch per plugin -->

| Plugin | What it is for |
| --- | --- |
| [Extra Parameters](extra-parameters.md) | Sliders, groups and saved sets of values |
| [Fasteners](screws.md) | Screws, nuts, washers and inserts |
| [Gears](gears.md) | Gears that print and mesh, with the matching gear, belt pulleys and printed bearings |
| [Surface Texture](texture.md) | Knurling, ribs and other real textures |
| [Node Bodies](organic.md) | Smooth solids built from sized points |
| [3D Printing Toolbox](print-toolbox.md) | Holes and edges that print without supports, and lids, screw posts and snap hooks for printed cases |
| [Printer connection](printing.md) | Open a part in your slicer and send jobs |
| [Game controller](gamepad.md) | Navigate with a gamepad |
| [3D mouse](spacemouse.md) | Navigate with a 3D mouse |
| Cloud import link | Import a document from a cloud CAD service by its link, in the File menu |
| Mouse and keys | Mouse buttons for orbit and pan, a radial menu, your own shortcuts, off by default |

[Reference images](../sketch/reference-image.md) are part of FundaCAD now, under Insert, Reference Image.

## Turn a plugin on or off

Open Edit, Preferences, Plugins. The Installed tab has a switch per plugin. Off deletes nothing, a design that uses the plugin still builds and your work comes back when you switch it on again.

Remove asks first, then deletes the plugin from your computer. Its settings stay unless you tick Remove forgets its settings.

## Change its settings

Click Settings on the plugin's row.

1. The Search plugin settings box finds a setting in any plugin.
2. The arrow beside a changed setting puts that one back.
3. Reset to defaults asks first, then puts back all of that plugin's settings.

## Install one

1. On the Get plugins tab, search the list and press Install.
2. Under Add a plugin, paste a web address and press Read it, or press Choose a file. Dropping `.fplugin` files on the window works too, several at once are asked about one after the other.

Either way FundaCAD first shows what the plugin can and cannot do, and installs it only when you press Install.
