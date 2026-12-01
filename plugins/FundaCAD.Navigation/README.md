# Mouse and keys

Choose which mouse button orbits and pans, and add a radial menu at the cursor.
Off until you turn it on, turning it off puts the default mouse back.

## Button presets

| Preset | Orbit | Pan | Zoom | Context menu |
| --- | --- | --- | --- | --- |
| Right orbits (default) | Right drag | Shift+right or middle drag | Wheel | Right click |
| Middle orbits, Shift+middle pans | Middle drag | Shift+middle drag | Ctrl+middle drag, wheel | Right click |
| Middle orbits, Ctrl+middle pans | Middle drag | Ctrl+middle drag | Shift+middle drag, wheel | Right click |
| Alt+left orbits | Alt+left or right drag | Alt+Shift+left, Shift+right or middle drag | Alt+Ctrl+left drag, wheel | Right click |

The left button alone always selects, in every preset.

On Linux, some window managers take Alt+drag to move the window before the app
sees it. Pick a middle button preset there, or change the window manager's
modifier.

## Radial menu

Off by default. Turn it on under this plugin's row in Preferences > Plugins.
Hold the trigger, move towards a command and let go, or tap W and click.

The mouse trigger is Alt+right drag by default. Right drag or middle drag work
only in a preset that leaves that drag free, the row says when it does not.

## Keyboard shortcuts

Moving shortcuts stays in Preferences > Shortcuts for everyone, plugin on or
off.

## What it asks for

| Grant | Why |
| --- | --- |
| `input.remap` | to change what the mouse buttons do |
| `document.read` | to know whether something is selected or a sketch is open, for the radial menu |
