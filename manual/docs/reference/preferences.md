# Preferences

Preferences holds the settings that belong to you, not to a document. Open it from Edit, Preferences…, or press Ctrl+,. Most changes apply at once.

![The Appearance page of Preferences, with the list of pages on the left](../img/appearance-page.png)

## Pages

| Page | What it sets |
| --- | --- |
| Appearance | Theme, Home background, Units, Interface size, Language, Reset settings… |
| Viewport | Rendering mode, Background, Reflections, Environment brightness, Bloom, Tangent edges, Path tracer |
| Navigation | Mouse and keys, Camera smoothing, Orbit pivot, Release inertia, Drag faces to push and pull, Drag edges to fillet, Scrolling, Two-finger scroll |
| Accessibility | Contrast, Solid panels, Animations, Hover delay, click targets, labels and messages, see [Accessibility](accessibility.md) |
| AI assistants | See [Connect an AI assistant](../ai/connect.md) |
| Plugins | See [Plugins](../plugins/index.md) |
| Updates | When and where FundaCAD looks for a new version, see [Updates](#updates) |
| Experimental | Log level and the limits FundaCAD keeps for stability |
| Keyboard shortcuts | See [Shortcuts](shortcuts.md) |

## Settings worth knowing

| When | Set | To |
| --- | --- | --- |
| The view is slow or jerky | Viewport, Rendering mode | Performance, or Potato on a very slow computer |
| A metal part looks nearly black | Viewport, Reflections | Another room than Flat, such as Studio |
| Lines across smooth fillets get in the way | Viewport, Tangent edges | Faint or Hide |
| The view turns about the wrong place | Navigation, Orbit pivot | Under cursor, Origin or Selection |
| Two fingers on a touchpad do the wrong thing | Navigation, Scrolling and Two-finger scroll | Touchpad, then Orbits or Pans |
| You want to push a face without opening a tool | Navigation, Drag faces to push and pull | On, it is off at first |
| You fillet edges by accident | Navigation, Drag edges to fillet | Off, it is on at first |
| Path traced fails on your graphics card | Viewport, Path tracer | CPU, much slower but always works |

Units changes only what you see, a document always keeps millimeters.

## Size

Interface size, under Appearance, makes every panel, menu and label larger or smaller. Ctrl+Plus and Ctrl+Minus step it from anywhere in the app, and Ctrl+0 puts it back to 100%.

At a large size, or in a small window, the tool rail scrolls when it no longer fits. An arrow at its top or bottom pages through the tools out of sight.

## Language

Language, under Appearance, changes FundaCAD's text at once. It starts in English. Deutsch, Français, Español, 简体中文 and 日本語 are machine translated, and some parts stay English. To correct a line or add a language, see [Correct a translation](language.md).

The command palette also finds a command by its English name in every language.

Numbers follow the language. In Deutsch, Français and Español a comma is the decimal mark, so `1,5` means 1.5, and lists take a semicolon. A number that could also mean a thousand, such as `1,500` in English, is refused, so write `1.5` or `1500`.

## Themes

Theme colors the whole app. FundaCAD Noir is the default. FundaCAD Light, High Contrast Dark, High Contrast Light and Color-Blind Safe are there too. The colors of Color-Blind Safe stay apart for every common kind of color blindness. System follows your computer's light, dark and contrast settings.

Two colors are yours to pick on top of any theme. Pick one of the swatches, or any color with the last one:

1. **Accent** colors buttons, highlights and everything switched on. When the color would be hard to read on the theme, FundaCAD makes it a little lighter or darker.
2. **Selection color** colors the faces, edges, bodies and sketch lines you select in the 3D view.

Both stay when you change the theme. **Follow theme** goes back to the theme's own color.

### Your own theme

A theme is a `.css` file with one color per line:

```css
/* name: Harbor */
:root {
  color-scheme: dark;
  --bg: #10181f;
  --panel: #17222c;
  --text: #e8f0f5;
  --accent: #5cc8ff;
}
```

1. **Export theme…** writes the theme in use with all its colors. Change the values and keep the names.
2. **Import theme…** adds the file. Any color you leave out comes from FundaCAD Noir, or from FundaCAD Light when the file says `color-scheme: light`. Values are hex or `rgb()`.
3. **Remove** asks first, then takes the theme away again.

FundaCAD only reads the colors it knows and runs nothing in the file. A line it cannot read stops the import, and the message names the line and what is wrong with it. A theme with too little contrast still works, and the page names the color pairs that fall short, the worst first. Theme files in `.json` from older versions import too.

[Dracula](https://github.com/Paraxdev/fundacad/blob/main/crates/fundacad-app/src/theme/ready/dracula.css) and [Solarized Light](https://github.com/Paraxdev/fundacad/blob/main/crates/fundacad-app/src/theme/ready/solarized-light.css) used to be in the list and are ready files now. If you used one of them, it is still there.

## Updates

1. **Check for updates automatically** is on to start with. Off, nothing is sent until you use Help, Check for Updates….
2. **Check** picks how often: Every launch, Daily or Weekly.
3. **Channel** picks which versions you get. Changing it can install an older one, and FundaCAD asks first.
4. **Check now** looks at once.

| Channel | What you get |
| --- | --- |
| Stable | Finished versions only |
| Release Candidate | The next version early, for testing |
| Develop | Every new build first, some things in it may not work yet |

How a new version is installed is on the [Install](../start/install.md#updates) page.

## Put things back

Reset settings… at the end of Appearance puts every setting back, your shortcuts too. Your recent documents, materials, environments, themes, language files and plugins stay. A backup of the settings is saved first.

## Experimental

Experimental raises the limits FundaCAD keeps for stability. The limits of [Path traced](../render/view-modes.md), such as samples per pixel, bounces of each kind and firefly clamps, are in the path tracer's own panel, and a button opens it.

| Limit | Default | From | To |
| --- | --- | --- | --- |
| Triangles in an editable import | 150000 | 1000 | 5000000 |
| Faces in a mesh import | 60000 | 1000 | 1000000 |
| Import file size in MB, four times as much for STEP, IGES, BREP and FreeCAD files | 256 | 1 | 4096 |
| Rebuild time limit in seconds | 60 | 10 | 3600 |
| Undo steps | 200 | 10 | 2000 |
| Rebuild cache in GB | Auto | 1 | 500 |

A limit is stored when you press Enter or leave its field. A value outside the range is not taken, and the card says which numbers are. The engine of each open document takes a new limit as soon as it is idle, and the document is then built once in full with the next change. When FundaCAD ends unexpectedly twice in a row after a limit was changed, the next start puts these limits back at their defaults and names them.

Log level sets how much goes into the [log](../start/install.md#where-fundacad-keeps-its-files).

These can make FundaCAD unstable or crash it. Reset on the Limits card puts all six back, and so does Reset settings on the Appearance page, which names the changed ones before it does.
