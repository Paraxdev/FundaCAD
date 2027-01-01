# Plugins

A plugin adds something not everyone needs, such as screws, gears or real textures. Extra Parameters comes with FundaCAD, you install the others when you want them.

<!-- shot: prefs-plugins | Plugins page with a switch per plugin -->

| Plugin | What it is for |
| --- | --- |
| [Extra Parameters](extra-parameters.md) | Sliders, groups and saved sets of values |
| [Fasteners](screws.md) | Screws, nuts, washers and inserts |
| [Gears](gears.md) | Gears that print and mesh, with the matching gear, belt pulleys and printed bearings |
| [Surface Texture](texture.md) | Knurling, ribs and other real textures |
| [Node Bodies](organic.md) | Smooth solids built from sized points |
| [3D Printing Toolbox](print-toolbox.md) | Holes and edges that print without supports, and lids, screw posts and snap hooks for printed cases |
| Technical Drawings | Sheets with views of the part |

## Install one

1. Open Edit, Preferences, Plugins and choose the Get plugins tab.
2. Find the plugin and press Install.
3. Read what it can and cannot do, then press Install again.

If you have a `.fplugin` file, drop it on the window, or press Choose a file under Add a plugin. Nothing runs until you install it.

## Use its tools

Select an edge, a face or a body. The plugin tools that work on it are in the tool rail and in the right click menu, beside FundaCAD's own. Press Ctrl+K for every tool, the ones for your selection come first.

## Turn one off, or remove it

Each plugin on the Installed tab has a switch. Off deletes nothing, a design that uses the plugin still builds and your work comes back when you switch it on again.

Remove deletes the plugin from your computer. Its settings stay in case you install it again, unless you choose Remove and forget settings.

## Change its settings

Click Settings on the plugin's row. Reset to defaults puts back all of that plugin's settings.

## Not in the released versions yet

These work only in a FundaCAD you built from source with the feature `dev-plugins`.

| Plugin | What it is for |
| --- | --- |
| [Printer connection](printing.md) | Open a part in your slicer and send jobs |
| [Game controller](gamepad.md) | Navigate with a gamepad |
| [3D mouse](spacemouse.md) | Navigate with a 3D mouse |
| Cloud import link | Import a document from a cloud CAD service by its link, in the File menu |

The mouse buttons for orbit and pan are no plugin, they are in [Preferences](../reference/preferences.md) under Navigation. 
