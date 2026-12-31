# Preferences

Preferences holds the settings that belong to you, not to a document. Open it from Edit, Preferences…, or press Ctrl+,. Most changes apply at once.

![Appearance page of Preferences](../img/prefs-appearance.png)

## Pages

| Page | What it sets |
| --- | --- |
| Appearance | Theme, Icons, Home background, Units, Language, Interface size |
| Viewport | Rendering mode, Reflections, Background, Environment brightness, Tangent edges, Bloom, Path tracer |
| Navigation | Mouse and keys, Camera smoothing, Orbit pivot, Release inertia, Drag faces to push and pull, Drag edges to fillet, Scrolling, Two-finger scroll |
| Accessibility | Contrast, Solid panels, Animations, Hover delay, Larger click targets, Single key shortcuts. See [Accessibility](accessibility.md) |
| AI assistants | See [Connect an AI assistant](../ai/connect.md) |
| Plugins | See [Plugins](../plugins/index.md) |
| Updates | Check for updates automatically, Check, Channel and Check now, see [Updates](#updates) |
| Experimental | Log level and the limits FundaCAD keeps for stability |
| Keyboard shortcuts | See [Shortcuts](shortcuts.md) |

## Language

Language sets the language of FundaCAD's text, and it applies at once. System, the default, is English for now. Deutsch, Français, Español, 简体中文 and 日本語 are machine translated, and the list says so in each language's own words. A machine translated line may read oddly. So far these parts speak them, and the rest stays English until it is translated:

1. Home and the safe mode banner
2. the menu bar, the command palette, the tool rail and the Keyboard Shortcuts window
3. Items and History, the names of unnamed steps, and the unit tips
4. the properties of a step: row names, choices, hints and notes, but not yet the rows that pick faces, edges or bodies
5. Undo and Redo, the Mirror tool's prompts, the selection readout and what it says, and Describe Selection
6. Stress: its setup, results, warnings and what it says
7. the guide's step counter, buttons and hints
8. Preferences and all its sections, the Language card, the Plugins page and plugin messages, the render settings and the theme names
9. the menu rows, tools and names of plugins that ship their own language lines
10. the update notices

The command palette and the Keyboard Shortcuts window also find a command or a tool by its English name, so `save as` still finds Save As and `extrude` still finds the extrude tool in Deutsch.

Numbers follow the language, in the boxes and when you type them. In Deutsch, Français and Español a box shows a comma, `12,375`, and a comma is the decimal mark, so `1,5` and `1,500` mean 1.5, and a point works too, so `0.250` means 0.25, except a point before exactly three digits after a whole number of 1 or more, such as `1.500`, which is refused because it could be a thousand, so write `1,5` or `1500`. In English, 简体中文 and 日本語 `1,5` still means 1.5, and `1,500` is refused because it could be a thousand, so write `1.5` or `1500`. A pair of numbers in one box, and a list of choices such as `Small = 2,5; Large = 30`, takes a semicolon in a language with a decimal comma. Your own language file follows its code, so `pl.json` gives a comma and `de-CH.json` a point. Saved files always keep the point.

Your own language file corrects any line. Its name is the language code: `de.json` corrects single German lines, and `pl.json` adds Polish to the list as polski (your file), with its missing lines in English. A regional file such as `de-AT.json` takes its missing lines from German. Whenever a file of yours is in use, the list says (your file) beside its language, and beside System when System is that language. The file is a flat JSON list of lines like FundaCAD's own language files, saved as UTF-8 text, at most 256 KB. A line that is empty, holds markup, or that FundaCAD does not have, is skipped, and the card lists the skipped lines with the reason. The lines that tell you about your file, such as how many of its lines are in use, stay as FundaCAD wrote them.

Each line is the line's name, then its text. Copy the names from FundaCAD's English file, [en.json](https://github.com/Paraxdev/fundacad/blob/main/crates/fundacad-app/src/i18n/locales/en.json), which holds every line, and keep the names in braces such as `{name}` as they are, FundaCAD puts a value there. This `de.json` changes two German lines:

```json
{
  "prefs.language.title": "Sprache der Oberfläche",
  "prefs.language.reload": "Neu einlesen"
}
```

A plugin ships its own lines and follows the language too. Your file can correct one of them by putting the plugin's id and a colon before the line's name, and it reads only in that plugin. This one changes a menu row of the Printing plugin:

```json
{
  "FundaCAD.Printing:menu.file.send": "An Drucker senden…"
}
```

An installed plugin keeps its lines inside its code, so you will not find them on disk. The plugin's author lists the line names, and for the plugins that come with FundaCAD they are in `plugins/<id>/locales/en.json` in the FundaCAD source.

Notes for translators on Windows. Save the file as UTF-8, in Notepad choose Save as and set Encoding to UTF-8, or accented letters will not read back. Turn on File name extensions in the Explorer View menu (Show, File name extensions), so you can see that the file is `pl.json` and not `pl.json.txt`, which Notepad adds when it is allowed to. A file named `pl.json.txt` is read as `pl.json`, whether you pick it or put it in the languages folder, and when both are in the folder `pl.json` is the one used. A file that is not valid JSON is refused with the line and column where it breaks, for example near line 4, column 18, and a comma after the last line is the usual cause.

A count has one text for each plural form, and each language has its own forms. English has `one` and `other`, Polish has `one`, `few`, `many` and `other`, so a Polish file writes all four. With only `one` and `other` it would show "2 ścian" where Polish says "2 ściany":

```json
{
  "stress.faces.count": "{n, plural, one {# ściana} few {# ściany} many {# ścian} other {# ściany}}"
}
```

Only the text inside the inner braces is yours to translate. The rest is code and stays in English: the words `plural` and `select`, the forms `one`, `few`, `many` and `other`, the option words of a choice such as `up` in `{direction, select, up {, up (+Z)} other {}}`, and the names in braces such as `{n}`. `#` is the number. [docs/I18N.md](https://github.com/Paraxdev/fundacad/blob/main/docs/I18N.md#messages) lists every form.

Your language files go in the `languages` folder inside FundaCAD's settings folder, see [Where FundaCAD keeps its files](../start/install.md#where-fundacad-keeps-its-files). FundaCAD reads them when it starts, so restart it after you add or change one. A link in place of a file is not read, and safe mode does not read the folder.

Saved documents never hold translated text, so they open the same in every language.

## Themes

Theme colors the whole app. These ship with FundaCAD:

1. FundaCAD Noir, the default
2. FundaCAD Light
3. High Contrast Dark and High Contrast Light
4. Color-Blind Safe, its colors stay apart for every common kind of color blindness, and its Y axis is yellow

System follows your computer's light, dark and contrast settings.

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

## Size and text

Interface size, under Appearance, makes every panel, menu and label larger or smaller, from 80 to 200 percent. Ctrl+Plus, Ctrl+Minus and Ctrl+0 step it up, down and back to 100 percent from anywhere in the app, and the command palette has Larger Interface, Smaller Interface and Reset Interface Size. FundaCAD keeps the size when you restart it.

At a large size, or in a small window, the tool rail and the view controls on the right scroll when they no longer fit. An arrow at the top or bottom of the rail pages through the tools out of sight.

## Updates

1. **Check for updates automatically** is on to start with. Off, nothing is sent until you use Help > Check for Updates….
2. **Check** picks how often: Every launch, Daily or Weekly. Daily is the default, and it is grayed out while the automatic check is off.
3. **Channel** picks where new versions come from, and a build starts on the channel it came from. Changing it can install an older version, and FundaCAD asks first.
    1. **Stable** gets finished versions only.
    2. **Release Candidate** gets the next version early for testing, then the finished version.
    3. **Develop** gets every new build first, and some things in it may not work yet.
4. **Check now** looks at once. The card above it shows your version and when FundaCAD last looked.

When a newer build is found, Restart & update installs it. An install that does not update itself, such as the zip, the `.deb`, the `.rpm` or the Flatpak, says so here and offers the download page instead. See [Install](../start/install.md#updates).

## Good to know

1. Units changes the display only, geometry is always stored in millimeters.
2. Tangent edges sets how the line along a smooth fillet shows: Show, Faint or Hide.
3. Path tracer picks where Path traced runs: GPU, CPU or Auto. CPU needs no graphics card but is much slower.
4. Rendering mode lightens the view on a slow computer: Normal, Performance or Potato. Potato is the lowest quality and includes Performance.
5. Orbit pivot is what a drag turns the view about: Under cursor, Origin or Selection.
6. Animations off makes every move instant.
7. Hover delay is how long the pointer rests on a part before one face lights up instead of the whole part.
8. Drag faces to push and pull and Drag edges to fillet let you change the model by dragging a face or an edge with no tool open.

## Experimental

Experimental raises the limits FundaCAD keeps for stability. The limits of Path traced, such as samples per pixel, bounces of each kind and firefly clamps, are in the path tracer's own panel, and a button opens it.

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
