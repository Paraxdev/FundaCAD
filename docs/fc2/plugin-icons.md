# Icons for a plugin

How to give a plugin icons that look like the app's own: small solids seen from above at an angle, gray for what is there, the theme accent for what the tool makes. For people, and for an AI agent working from this page alone.

## Files

Put them in the package's `icons/` folder.

| File | Shown |
| --- | --- |
| `icon.svg` | The plugin in Preferences, Plugins, in the plugin list and on the consent page |
| `glyph.svg` | Any tool of the plugin that has no icon of its own |
| `<featureType>.svg` | The tool and the History steps of that feature type |
| `<name>.svg` | A form that names it: `"form": { "glyph": "<name>" }` in `ui/<featureType>.json` |
| `<command>.svg`, or the `icon` named there | A tool the manifest lists under [`contributes.tools`](plugin-api.md#tools-for-the-selection) with `fits` |

An icon is two files, `name.svg` in the ink color and `name.accent.svg` over it in the accent color. The app colors both, so they follow the light and dark themes and any accent. The second is optional. When all of the icon is accent, `name.svg` holds an empty `<svg>`.

A plugin without icons shows a puzzle piece. A form may also name an icon the app ships, such as `toolbox/teardrop`.

## Rules the app holds a file to

A file that breaks one is left out, and the log says why.

- The root is `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">`. `width="24"` and `height="24"` may be added, nothing else, and no `<?xml?>` line before it.
- Inside are only `<path>` elements with `d`, `fill-opacity` and `fill-rule`. No strokes, groups, transforms, gradients, styles, text, images, comments or doctype. Turn strokes into outlines.
- Every path draws something, and no number in `d` is over 1000.
- At most 24 KB a file and 64 files a package, none in a subfolder. Names are up to 64 letters, digits, `-` and `_`.

`tools/icons/check.py` in this repo checks the same rules, and that nothing comes closer than 1 unit to the edge:

```sh
python tools/icons/check.py my-plugin/icons
```

## Rules for the drawing

**Meaning first**

- Show what a person already pictures when they hear the tool's name: a bolt with a head and a thread for fasteners, a plate with a round opening for a hole. Cover the name and ask someone what the icon does. If they have to think, change the idea, not the details.
- One idea, at most three objects and five repeats of one thing.
- The part that carries the meaning takes at least 40 percent of the picture. A base plate under it stays thin.
- Gray is what was there before. Accent is what the tool makes, changes or picks. An accent on anything else is wrong.
- A tool that is a motion has an arrow. Removing has a cross, adding has a plus. Letters and numbers only where they are the subject, such as a text tool.
- When the point is inside, cut the front of the block away.
- At 20 px the outline alone tells it from the plugin's other icons. Look at it blurred too, as on a phone or from across the desk: two bodies that run into one blob need a step or a gap between them.

**Shape**

- The view is isometric: x runs right and down, y left and down, z up. You see the top, the left front face and the right front face of a box. A point (x, y, z) lands on screen at `(0.866 * (x - y), 0.5 * (x + y) - z)`, scaled and centered to fit.
- The longest side is 20 to 22 of the 24 units, centered.
- Parts that do not touch, or lie over one another, have a clear gap of about 1 unit between them. The gap is empty, not a dark line.
- Circles are true ones in space. On a level face they show as ellipses 0.577 as tall as wide, never flatter.
- Lines that carry the meaning are 1.1 to 1.7 units wide. The outline of something that is not there any more is about 0.8 wide, and complete or dashed evenly.
- What repeats has even distances on screen, and what turns or stands around a middle is centered on it.
- Arrows are thin round rods with a cone for a head, in the same view as the body: shaft 1.2 to 1.6 wide, head 3 to 4 wide. A straight one stands on the middle of the face it belongs to and points along its normal. A turning one lies in the plane it turns in, passes behind the body and comes back in front of it. No flat arrows next to solids.
- Outer corners are rounded by about 0.4.

**Light**

There is no color in the file, a tone is a `fill-opacity`. The app's own files stack the faces so no seam shows between them: the whole outline at the right front tone, over it the left front and top at the opacity that brings them to theirs, over that the top. A path of opacity `a` over one of `b` gives `1 - (1 - a) * (1 - b)`, so 0.3 over 0.27 makes 0.49 and 0.65 over that makes 0.82.

| Face | Gray part, in `name.svg` | Accent part, in `name.accent.svg` |
| --- | --- | --- |
| Top | 0.82 | 1 |
| Left front | 0.49 | 0.67 |
| Right front | 0.27 | 0.40 |

Round bodies go through the steps between in four or more bands. An arrow, a plus or a line in gray is flat at 1.

## Way 1, a script

The app's own icons come from Python scripts in `tools/icons`. You describe solids, the scripts take care of the view, the light, the gaps, the fit and the two files. This gives the closest match, and an AI agent does better with it than with writing paths.

```sh
git clone https://github.com/Paraxdev/FundaCAD
cd FundaCAD/tools/icons
python -m venv .venv && .venv/bin/pip install -r requirements.txt
```

`my_icons.py`, in your own project:

```python
from engine import Scene, box, cyl, frags_of
from solids import subtract


def build():
    plate, wall = subtract(box(0, 0, 0, 14, 14, 3), [cyl(7, 7, -1, 4, 3.4)])
    pin = frags_of(cyl(7, 7, 8, 15, 3), 5)
    icon = Scene().solid(plate + wall, "body").solid(pin, "changed")
    return {"icon": icon}
```

```sh
.venv/bin/python build.py --script ../../../my-plugin/my_icons.py --out ../../../my-plugin/icons --sheet sheet.html
```

`sheet.html` shows them at 20 and 40 px on both themes. On Windows use `.venv\Scripts\python`.

| Piece | Does |
| --- | --- |
| `box(x, y, z, dx, dy, dz)`, `cyl(cx, cy, z0, z1, r)`, `cone(cx, cy, z0, z1, r0, r1)`, `sphere(cx, cy, cz, r)`, `prism(points, z0, z1)`, `loft(low, high)` | A convex solid |
| `frags_of(solid, src)` | Its faces. Give solids that are not one body different `src` numbers |
| `union_frags([solids], src)` | Several solids as one body |
| `subtract(solid, [cutters])` | The body left over, and the walls the cut made |
| `Scene().solid(faces, kind)` | Draws them: `"body"` gray, `"changed"` accent, `"full"` light gray, `"ghost"` see through with an outline |
| `.solid(..., group="a")` | Solids of one group touch without a gap |
| `.solid(..., gap=0.4, soft=0.2)` | A narrower gap, and less rounding for small parts |
| `arrow3(a, b, r)`, `pipe(points, r, head=(radius, length))` from `kit` | The faces of a straight or a bent round arrow |
| `.line(points, w, accent=True)` | A line through points in space |
| `kit.py` | Also arcs for `pipe`, hexagons and rounded blocks |

`features.py`, `parts.py`, `arrange.py` and `views.py` hold every icon of the app and are the best examples to copy from.

## Way 2, by hand or with an AI that writes SVG

Copy this pair and change it. It is a gray block with an accent block on top.

`icon.svg`

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">
  <path fill-opacity="0.27" d="M5.4 11.19L5.4 13.61L12 17.42L18.6 13.61L18.6 11.19L21.37 12.78Q21.8 13.03 21.8 13.53L21.8 14.93Q21.8 15.43 21.37 15.68L12.43 20.84Q12 21.09 11.57 20.84L2.63 15.68Q2.2 15.43 2.2 14.93L2.2 13.53Q2.2 13.03 2.63 12.78z"/>
  <path fill-opacity="0.3" d="M5.4 11.19L5.4 13.61L12 17.42L18.6 13.61L18.6 11.19L21.37 12.78Q21.8 13.03 21.37 13.28L12 18.69L12 21.09L2.63 15.68Q2.2 15.43 2.2 14.93L2.2 13.53Q2.2 13.03 2.63 12.78z"/>
  <path fill-opacity="0.65" d="M5.4 11.19L5.4 13.61L12 17.42L18.6 13.61L18.6 11.19L21.37 12.78Q21.8 13.03 21.37 13.28L12 18.69L2.63 13.28Q2.2 13.03 2.63 12.78z"/>
</svg>
```

`icon.accent.svg`

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">
  <path fill-opacity="0.4" d="M11.57 2.65Q12 2.4 12.43 2.65L17.17 5.38Q17.6 5.63 17.6 6.13L17.6 12.53Q17.6 13.03 17.17 13.28L12.43 16.02Q12 16.27 11.57 16.02L6.83 13.28Q6.4 13.03 6.4 12.53L6.4 6.13Q6.4 5.63 6.83 5.38z"/>
  <path fill-opacity="0.45" d="M11.57 2.65Q12 2.4 12.43 2.65L17.17 5.38Q17.6 5.63 17.17 5.88L12 8.87L12 16.27L6.83 13.28Q6.4 13.03 6.4 12.53L6.4 6.13Q6.4 5.63 6.83 5.38z"/>
  <path d="M11.57 2.65Q12 2.4 12.43 2.65L17.17 5.38Q17.6 5.63 17.17 5.88L12 8.87L6.83 5.88Q6.4 5.63 6.83 5.38z"/>
</svg>
```

A drawing program works too: draw filled shapes on a 24 by 24 page, one file for each layer, outline all strokes, flatten groups and transforms, then replace every fill color with the opacity from the table and remove what `check.py` names.

## A prompt for an AI agent

Paste this with the two lines filled in. An agent that can run Python and look at images gets the best result.

```text
Draw the icons of a FundaCAD plugin.

What the plugin does: <one or two sentences>
Icons wanted: icon (the plugin itself), <featureType> (what that tool does), ...

Read docs/fc2/plugin-icons.md in https://github.com/Paraxdev/FundaCAD and follow it. Use way 1 when you can run Python,
way 2 when you cannot.

For each icon, first write down in one sentence what a person who has never seen this plugin pictures when they hear the
tool's name. Draw that. Do not copy another program's icon.

After each version, render the sheet and look at it at 20 and 40 px, on dark and on light. Then answer honestly:
- With the name hidden, would someone name this tool within a second?
- Is the accent only on what the tool makes, changes or picks?
- Does the outline alone tell it from the other icons in the set?
- Is any line thinner than 0.8 units, anything crowded, uneven, off center or cut off?
- Are circles true circles in space, and does every arrow stand on its face along the normal?
If an answer is bad, change the idea before the details. Plan on three rounds or more. If you can start a second agent,
show it only the picture without names and ask what each icon does.

Finish with python tools/icons/check.py <icons folder>, which must report 0 faults.
```

## Before you publish

- `check.py` reports 0 faults.
- The icons are yours to share. Do not trace another program's icons or use a brand's logo without permission.
- Install the package and look at the plugin's row, the tool and a History step, on the light and the dark theme.
