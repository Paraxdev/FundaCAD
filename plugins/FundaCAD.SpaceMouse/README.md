# 3D mouse

Navigates the view with a 3D mouse. It never edits the document.

| Puck | Does |
| --- | --- |
| Slide left or right, lift or press | Pan |
| Push forward or pull back | Zoom |
| Twist | Turn around the vertical |
| Tilt forward or back | Tilt the view |
| Button 1 | Fit view |
| Button 2 | Isometric view |

The mode, the sensitivities, the deadzone, the cross-axis filter and which axis
drives what sit under this plugin's row in Preferences > Plugins. The View menu
gets Object mode, Camera mode and 3D Mouse Settings while the plugin is on.

FundaCAD 2's camera has no roll, so the roll axis drives nothing.

## Where the device is read

`crates/fundacad-app/src/plugins/spacemouse`. A reader thread opens the device
through HID only while the plugin is on. On Linux it asks spacenavd first
(`crates/fundacad-spnav`), then reads the kernel's input events
(`/dev/input/event*`), and falls back to HID.

## Why these grants

`device.input` for the puck. Object mode only flips the direction of the view
navigation, so nothing here asks to write to the document.
