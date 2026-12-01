# Game controller

Flies the view and runs commands from a game controller or a Steam Deck.

## Default layout

| Input | Does |
| --- | --- |
| Left stick | Pan |
| Right stick | Rotate |
| Right / left trigger | Zoom in / out |
| A | Enter |
| B | Escape |
| X / RB | Undo / Redo |
| Y | Command palette |
| D-pad | Top, Front, Isometric and Right views |
| Right stick click | Fit view |
| View / Menu | Reset camera / Save |

The speeds, the deadzone and the inverts sit under this plugin's row in
Preferences > Plugins. Every button except the triggers can be rebound there,
to any command the palette has or to a key.

FundaCAD 1's on-screen cursor (LB) is not in FundaCAD 2 yet, a stored cursor
binding is kept and does nothing.

## Steam Deck

Start FundaCAD from Steam (Add a Non-Steam Game) so Steam Input presents the
Deck as a controller, the "Gamepad with Mouse Trackpad" layout keeps both
trackpads working as a mouse.

## Where the pad is read

`crates/fundacad-app/src/plugins/gamepad`, through gilrs on its own thread,
only while the plugin is on. A 3D mouse that shows up as a pad is skipped and
left to the 3D mouse plugin.

## Why these grants

`device.input` because it reads the controller. `document.write` because a
button can run any command, Undo and Save included, and those are edits.
