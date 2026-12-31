# Draw with keys

Line, Rectangle, Circle and Ellipse can be drawn without a click. Typing each point is exact and often quicker than aiming when you copy a drawing on paper.

![The X and Y boxes with 5 and -7 typed for the first corner of a rectangle](../img/typed-point.png)

## Start a sketch

1. Press Ctrl+5 for the top view.
2. Press S. Seen straight on, the sketch opens on the plane you look at, here XY. Ctrl+1 to Ctrl+4 give you the upright planes.
3. Press R, C or L for Rectangle, Circle or Line. Ellipse is in the command palette (Ctrl+K).

From any other view S waits for a plane: click one in the view or in Items, or press Shift+`]` until the line at the bottom says Planes, step with `]` and press Enter.

## Type a point

With a tool ready, press Enter or just start typing. Two boxes open for X and Y, measured from the origin of the sketch.

1. Press R, type `5`, Tab, `-7` and press Enter. The first corner is at 5, -7.
2. Type `40`, Tab, `20` and press Enter. The rectangle is 40 wide and 20 high.

| Type in X | It means |
| --- | --- |
| `20`, then `10` in Y | The point at 20, 10 |
| `20,10` | The same pair in one box |
| `@5,3` | 5 along X and 3 along Y from the last point |
| `@5` | 5 along X, the same Y as the last point |

In a language with a decimal comma, such as Deutsch, a pair takes a semicolon: `20;10`. The semicolon works in every language.

After the first point the box asks for [sizes](exact-sizes.md) instead. Type `@` first to get X and Y back, so a line goes on with `@40,0`, Enter, `@0,20`, Enter, and closes when an end meets the start.

## Move a cursor

| Key | What it does |
| --- | --- |
| Arrows | Move the cursor one grid step. The grid step follows the zoom |
| Shift+arrows, Alt+arrows | A finer step, a coarser step |
| Tab, Shift+Tab | Next and previous snap near the cursor |
| Enter | Places the point at the cursor, with the snap kept |
| Shift+Enter | Opens the X and Y boxes there |
| Esc | Drops what is half drawn, then the tool, then closes the sketch |

## A plate with a hole

1. Open a sketch on XY as above.
2. Press R. Type `5`, Tab, `-7`, Enter. Type `40`, Tab, `20`, Enter.
3. Press C. Type `25`, Tab, `3`, Enter. Type `10`, Enter.
4. Press E for [Extrude](../model/extrude.md). Tab lights the closed areas one after the other. Stop on the one with the hole and press Enter.
5. Type `8` and press Enter. The plate is 8 mm thick, with the hole through it.

With Single key shortcuts turned off in [Preferences](../reference/preferences.md), letters do nothing on their own. Pick the tools in the command palette then.
