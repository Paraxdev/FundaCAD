# Shortcuts

Press ? or use Help > Keyboard Shortcuts to see every key. The same list is the Keyboard shortcuts page of Preferences. On a Mac, use Cmd for Ctrl. Single letters are ignored while you type in a box.

![The keyboard shortcut list shown over the viewport](../img/shortcuts-overlay.png)

## Change a key

1. Press ? to open Keyboard shortcuts.
2. Click the key next to a command. Search shortcuts finds it by name.
3. Press the new keys, or Esc to cancel.
4. If another command has those keys, pick Replace or Cancel.

Clear leaves a command with no key. Reset puts one key back, Reset all a whole page, after it asks. A key marked fixed cannot be changed. A plugin with its own keys gets its own page.

The window reads in the language you chose in Preferences. Key names stay as they are on the keyboard, and the English name of a command still finds it in the search.

## Keys

| Key | In the model |
| --- | --- |
| S | Sketch |
| E | Extrude |
| Q | Press/Pull |
| F | Fillet |
| B | Chamfer |
| M | Move |
| I | Measure |
| K | Split Body |
| U | Clean Up |
| O | Offset Plane |
| Ctrl+U, Ctrl+B, Ctrl+I | Union, Subtract, Intersect |
| L, R, C, A, P | Start a sketch with Line, Rectangle, Circle, Arc or Project |
| H, Shift+H | Hide selected bodies, show all bodies |
| W | Radial menu, from the Mouse and keys plugin |
| 1, 2, 3 | Select faces, bodies, or a body then its faces |
| X, Shift+X | See through, wireframe |

| Key | In a sketch |
| --- | --- |
| L, R, C, A | Line, Rectangle, Circle, Arc |
| D | Dimension |
| T | Trim |
| O | Offset |
| F | Sketch Fillet |
| P | Project |
| M | Move/Rotate |
| K | Mirror |
| E, Q | Finish and start Extrude or Press/Pull |
| H, V | Horizontal, Vertical |
| I | Coincident or on curve |
| G, N | Tangent, Perpendicular |
| Shift+P, Shift+E, Shift+L | Parallel, Equal, Collinear |
| Shift+C, Shift+M, Shift+S | Concentric, Midpoint, Symmetric |
| Shift+F | Fix |

| Key | On the focused 3D view, see [Pick with keys](../model/picking.md#pick-with-keys) |
| --- | --- |
| `]`, `[` | Step to the next or previous face, edge or plane, with a light |
| Shift+`]`, Shift+`[` | Switch what the brackets step through: Faces, Edges or Planes |
| Enter | Select the lit row only, or start a sketch on a lit plane. Gives it to a tool waiting for a pick |
| Space | Add or remove the lit row. Gives it to a tool waiting for a pick |
| Esc | Put the light out and clear the selection |

| Key | Anywhere |
| --- | --- |
| Ctrl+K | Command palette |
| Ctrl+F | Find |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Undo, Redo |
| Ctrl+S, Ctrl+Shift+S | Save, Save As |
| Ctrl+N, Ctrl+O, Ctrl+E | New, Open, Export |
| Ctrl+, | Preferences |
| Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Larger Interface, Smaller Interface, Reset Interface Size |
| Ctrl+Shift+1, Ctrl+Shift+2 | Show or hide Items and History |
| Ctrl+` | Console |
| Home, Shift+Home | Fit view, reset camera |
| Ctrl+1 to Ctrl+7 | Front, Back, Left, Right, Top, Bottom and Isometric view. They leave a sketch open and work from a value box |
| F6, Shift+F6 | Next and previous region, such as the tools, Items and the 3D view |
| Arrow keys | Turn or tilt the view 15°, 5° with Shift. With Line, Rectangle or Circle armed they move the sketch cursor instead |
| Z, Shift+Z | Next and previous view mode |
| Shift+V | Clean view, hides every overlay until pressed again |
| Del, Backspace | Delete the selected face or feature |
| Esc | Cancel the tool or clear the selection |
| Tab | While box selecting, choose what the box takes. With a sketch cursor moved by arrows, the next snap. In Extrude, the next profile |

Ctrl+1 to Ctrl+7 go by the key's place on the digit row, so an AZERTY keyboard uses the same keys. Where a digit key types a plus or minus, such as 6 on French AZERTY, Ctrl with that key changes the interface size instead. Pick that view from the Views button, Look in the right-click menu or the command palette, or [give the view another key](#change-a-key).

## Drawing by keys

With Line, Rectangle or Circle armed in a sketch, see [Draw with keys](../sketch/keyboard.md).

| Key | What it does |
| --- | --- |
| Enter, or a digit, `-`, `.`, `@` | Opens X and Y for a point, with the digit typed in X |
| Shift+Enter | Opens X and Y at any time |
| Arrows, Shift+arrows, Alt+arrows | Move the sketch cursor one grid step, finer, coarser |
| Enter after arrows | Places the point at the cursor |
| Tab, Shift+Tab after arrows | Next and previous snap near the cursor |
| X `@5,3` | 5 along X and 3 along Y from the last point |

Next Face, Previous Face, Next Edge, Previous Edge and Browse Faces and Edges have no key until you give them one. They are in the Edit menu and the command palette. The keys inside the Geometry list are on [the Items card](../model/items.md#keys-in-the-list).

Show Last Message in the command palette says the newest message again and shows it again, for a message that went by too fast. It has no key.

Describe Model and Describe Selection read the model and the selection as text, see [the view as text](../model/picking.md#the-view-as-text). They are in the View menu and the command palette, and have no key until you give them one.

Show Console in the command palette opens the console and puts focus on its heading. Ctrl+` does the same, except inside a text box, where they open it without taking focus. Closing the console puts focus back where it was. A screen reader says Error, Warning or Info before each line.

## Value box keys

In the distance and angle boxes of Extrude and Press/Pull, and the size box of Fillet and Chamfer:

| Key | What it does |
| --- | --- |
| Up, Down | Steps the number up or down, by the arrow's step at this zoom, or 1° for an angle |
| Shift+Up, Shift+Down | A finer step |
| Page Up, Page Down | Ten steps |

An empty box steps from 0. A box that holds a parameter name or an expression is left as typed, and a step past what the box takes is refused and said. Ctrl+Z takes a step back.

## Mouse

![A part turning in the viewport as the right button is dragged](../img/orbit-still.png){ .fc-motion }

| Mouse | What it does |
| --- | --- |
| Right drag | Orbit |
| Middle drag, Shift+right drag | Pan |
| Wheel | Zoom |
| Ctrl+wheel | Pan up and down (a touchpad pinch still zooms, but pans too with Scrolling set to Mouse in Preferences) |
| Right click | Context menu |
| Left click | Select a body, then a face on it |
| Left drag to the right | Box select what is fully inside |
| Left drag to the left | Box select what the box touches |
| Shift+left drag | Box select, adding to the selection |

The wheel zooms toward what is under the pointer and stops just short of it. Over a gap or beside the model it zooms toward the nearest part. Right drag close to a face to turn past it and look inside.

The Mouse and keys plugin can move orbit and pan to other buttons, see [Plugins](../plugins/index.md).

## Fingers and pen

On a touchscreen, in Windows and on Android:

| Fingers | What it does |
| --- | --- |
| Tap | Click |
| Double tap | Double click |
| One finger | Orbits from empty space, drags what it starts on, scrolls lists and panels |
| Two fingers | Pan, and pinch to zoom |
| Three fingers | Orbit from anywhere |
| Hold still | Context menu |

Windows 11 uses three fingers to switch between apps. To orbit with them, turn off Three- and four-finger touch gestures in Windows Settings, under Bluetooth & devices, Touch.

A pen works as the mouse does, and its eraser end removes the sketch line it touches. Touch the screen with the side button held for the context menu, or drag that way to box select. A hand resting beside the pen is ignored.

Use fingers only to navigate while using a pen, in Preferences, lets a finger that follows the pen orbit instead of dragging.
