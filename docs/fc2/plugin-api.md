# FundaCAD 2 plugin API

How to build a FundaCAD 2 plugin: what goes in a `.fplugin` package, what the manifest says, what the host offers, and how to build, pack, sign and install one. Written for a developer or an AI agent working from this page alone. The design and its reasons are in [plugins-v2.md](plugins-v2.md).

## Status

| Part | State |
| --- | --- |
| `.fplugin` read, checks, digest, ed25519 signature | built (`crates/fundacad-app/src/plugins/package.rs`) |
| Install by File, Open, by dropping on the window, or by starting FundaCAD with the file | built, consent on Preferences, Plugins |
| Uninstall, switch on and off | built |
| Get plugins, a list of published packages to install or update | built, Preferences, Plugins, Get plugins, see [The plugin list](#the-plugin-list) |
| `geometry.wasm` (feature types, shape generators, exporters) | runs in the engine, world `fundacad:plugin` (`crates/fundacad-geom/wit/plugin.wit`) |
| `logic.wasm` (commands, panels, tool cards, events) | runs in the app, world `fundacad:app@1` (`crates/fundacad-app/wit/app.wit`): commands, timers, notes, a settings section under the plugin's row, `tool.start` of a feature type the manifest declares and has a form for, a side panel per named surface (`panel.open`), `param.set` as one undo step, `shape.insert` of an engine generator's solid as one undo step, and `doc.read`, `param.get`, `selection.get`, `selection.placement` over the open document. dragging a panel node onto the view, body menu rows on its own shapes and dragging those shapes to a new face. the view's pointer while its own tool runs, with points, lines and labels it asks the view to draw. Requests, programs, exports and keys, each asked about at its first use, see [Reaching outside the app](#reaching-outside-the-app). Tool cards are not hosted yet |
| Declarative UI | the node schema is read and checked (`src/plugins/ui_tree`), the host draws trees a logic component renders, and a `ui/<featureType>.json` feature form becomes that feature's rows in the inspector and its tool |
| FundaCAD publisher key | not minted yet, so no package shows "Published by FundaCAD" |
| Template repo, `cargo xtask pack` | not published yet, the steps below do the same by hand |

Write geometry plugins today. Logic runs for commands and settings, the rest of section 4 lands slice by slice.

## Package layout

A `.fplugin` is a zip. Name it `<Id>-<version>.fplugin`, for example `Acme.Knurl-1.0.0.fplugin`.

```
manifest.json          required
geometry.wasm          optional, engine side component, world fundacad:plugin
logic.wasm             optional, app side component, world fundacad:app
ui/*.json              optional, declarative forms and panels
locales/<lang>.json    UI strings, en required when there is UI
icons/*.svg            the plugin's icons, see plugin-icons.md: icon in lists and consent, glyph on its tools,
                       <featureType> for one tool, each with an optional .accent.svg, the host tints both
assets/                read-only data the plugin reads by name
README.md, LICENSE     optional docs
signature.json         optional, see Signing
```

Rules the installer enforces, any failure refuses the whole file:

| Rule | Limit |
| --- | --- |
| File size | 64 MB |
| Unpacked size | 256 MB, counted from the bytes read, not the sizes the zip declares. An entry that unpacks to another size than it declares is refused. |
| Entries | 4096 |
| Entry paths | relative, `/` separated, no `..`, no `.` segment, no empty segment, no `\`, no `:`, no `<>"|?*` or control characters, no segment ending in `.` or a space, no Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, with or without an extension), at most 160 bytes and 8 levels, no links, no duplicates compared case blind |
| `manifest.json` | present, valid, `format` 1, `hostApi` this build offers |
| `geometryWasm`, `logic` | named file present and starts with the wasm magic `\0asm` |
| Signature | absent, or valid over the digest |
| Id | not the id of a plugin compiled into FundaCAD, and not a folder already there without an `installed.json` |
| Update | an installed id may only be replaced by a package signed with the same key, or unsigned again when it was unsigned, and never by an older version |
| Install | the unpacked files are hashed again on consent and must still match the digest shown |

## Manifest

`manifest.json`, UTF-8 JSON object.

```json
{
  "format": 1,
  "hostApi": "1.0",
  "id": "Acme.Knurl",
  "name": "Knurl",
  "version": "1.0.0",
  "summary": "Knurled grip on picked faces.",
  "author": { "name": "Acme", "url": "https://acme.example" },
  "homepage": "https://acme.example/knurl",
  "license": "MIT",
  "grants": ["document.read", "geometry.build"],
  "featureTypes": ["knurl"],
  "geometryWasm": "geometry.wasm",
  "translations": { "de": { "name": "Rändel", "summary": "Rändelung auf gewählten Flächen." } }
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `format` | yes | Package format, `1`. A higher number is refused. |
| `hostApi` | yes | `major.minor` the plugin was built against. Refused when the major differs or the minor is newer than the host's (`1.7` now: 1.7 added `http.send`, `reply.bytes`, `job.cancel`, `secret.ask`, `secret.has`, `secret.forget`, `program.list`, `program.pick`, `program.start`, `doc.info` and `doc.export`; 1.6 added the `sheet` node, `sheet.open`, `sheet.close`, `body.outline`, `doc.data.get`, `doc.data.set`, `file.save`, a `text` node that takes typing and its `search`, `value` on a `toggle` and a `text`, the `shape` node, a button's `place` and a column's `scroll`; 1.5 added the form's `standsAlone`, the view's `values` event, `first` and `new` on its `start` and its `decimalMark`; 1.4 added `labelArgs` on a list item and an overlay label and `{place}` in a `repeat` row's label; 1.3 added the view's `key` event and `issue`, `labelArgs` on a `label` or `help` and the `error` tone; 1.2 added `view.popup`, the view's `start`, `end`, `typed` and `dismiss` events and its `params`, `tool.edit` outside a view event, an overlay line's `width`, a point's `shape` and the axis tones, and the form's `waitsForHint`; 1.1 added `panel.open`, `panel.close`, `shape.insert`, `selection.placement`, the `chips` choice, a choice's `value`, the `summary` node, a choice's `caption`, `notify.with`, a node's `drag`, `menu.register`, `mover.register`, `shape.replace`, the `repeat` node, `view.register`, `view.claim`, `view.overlay` and `tool.edit`). |
| `id` | yes | `Publisher.Name`. Each part starts with a letter, holds letters, digits and `-`, at most 31 characters. It is the install folder name, compared case blind. |
| `name` | yes | One line. |
| `version` | yes | Semver. |
| `summary` | no | One short line, shown under the name. |
| `author` | no | `{ "name", "url" }`, shown as stated by the package. |
| `homepage`, `license` | no | Shown on the row. |
| `grants` | yes | List, may be empty. See Grants. Unknown or repeated grant refuses the package. |
| `hosts` | with `network` | Host names the plugin may reach, `.example.com` covers subdomains. Required with `network`, refused without it. |
| `featureTypes` | no | Feature type names `geometry.wasm` builds. Each belongs to the plugin installed first that declares it, and the install page names a clash. |
| `shapeGenerators`, `exporters` | no | Names `geometry.wasm` provides. |
| `geometryWasm` | no | Path of the engine component inside the zip. |
| `logic` | no | Path of the app component inside the zip. |
| `formerIds` | no | Older ids, for a renamed plugin. |
| `contributes` | no | `{ "tools": [...], "keys": {...} }`, the tools to offer for what is selected and the keys its commands start with. See [Tools for the selection](#tools-for-the-selection) and [Keys for the commands](#keys-for-the-commands). Older versions of FundaCAD ignore it, so it needs no higher `hostApi`. |
| `translations` | no | `{ "<lang>": { "name", "summary" } }`. A bad entry is dropped, not fatal. |

`kind` and `enabledByDefault` belong to FundaCAD 1 manifests and are ignored in a package: installing is switching on.

### Tools for the selection

A command the logic registers is always in the command palette. Listed here, it is also offered while it fits what is selected: in the selection rail, in the right click menus of an edge, a face and a body, in the menu of a body row, and first in an empty palette search.

```json
"contributes": {
  "tools": [
    { "command": "knurl", "feature": "knurl" },
    { "command": "compare", "fits": [{ "pick": "bodies", "min": 2, "max": 2 }], "icon": "compare" }
  ]
}
```

| Key | Meaning |
| --- | --- |
| `command` | The id the logic gives `command.register`. The name shown is the command's own, one that is not registered is not offered. |
| `feature` | One of the manifest's `featureTypes`. The tool is offered for the kinds of pick its form `ui/<featureType>.json` takes, with the form's icon. |
| `fits` | In place of `feature`, for a command without a form: 1 to 4 entries of `pick` (`faces`, `edges` or `bodies`) with `min` (1 without it) and `max` (no limit without it). One that fits is enough. |
| `icon` | With `fits`, a file in the package's `icons/`. Without it the command's own name is looked for, see [Icons for a plugin](plugin-icons.md). |

What is selected stays selected when the command runs, `selection.get` reads it. When edges, faces and bodies are selected together, the rail goes by the edges, then the faces. At most 64 tools, in the order listed, each command once. An entry that does not read refuses the package at its install, and the message names it. FundaCAD.PrintToolbox and FundaCAD.Texture are examples to copy.

### Keys for the commands

Every command the logic registers has a row in the Keyboard shortcuts window, in a group under the plugin's name, where the person sets, clears and resets its key. A plugin can ask for a key to start with:

```json
"contributes": {
  "keys": { "compare": "Ctrl+Shift+J", "knurl": "F8" }
}
```

The name is the id the logic gives `command.register`, the key is written as the window shows it, with Ctrl and Shift, and Ctrl is Cmd on a Mac. Alt is not available. FundaCAD gives the command its key only while nothing else has it: a key of the app, one the person set and one of a plugin started earlier all go first, and the row then says what has the key. At most 64 keys, each once. An entry that does not read refuses the package at its install, and the message names it.

## Grants

Ask for the fewest. The consent lists each in plain words. `network`, `network.local`, `process.spawn` and `secrets` are asked about once more at their first use, each host, program and key on its own, see [Reaching outside the app](#reaching-outside-the-app).

| Grant | Lets the plugin |
| --- | --- |
| `document.read` | read the open document, parameters, selection |
| `document.write` | add, change, remove features, set parameters, import |
| `document.history` | read the edit history |
| `geometry.build` | build and measure shapes in the engine |
| `files.read` | read files the person picks. With `geometryWasm` the engine reads any path on this computer, the consent says so, and a network path only when the feature, its mesh pass or the export options name it |
| `files.write` | save files where the person says |
| `network` | HTTPS to `hosts` only, at public addresses |
| `network.local` | HTTP to devices on the local network |
| `device.input` | read controllers and 3D mice through the host |
| `process.spawn` | start a slicer found on this computer or a program the person picked |
| `secrets` | have the host keep its keys in the system keychain, scoped to its id |

`input.remap` and `ui.panel` are FundaCAD 1 grants: still parsed, never needed in a package.

## Geometry component

`geometry.wasm` is a WebAssembly component for the world in `crates/fundacad-geom/wit/plugin.wit`, built for `wasm32-wasip2`. The engine creates a fresh instance per call, with no WASI files, network or environment. Working examples, each a Rust crate with `wit-bindgen`:

| Plugin | Crate | Shows |
| --- | --- | --- |
| Print Toolbox | `plugins/FundaCAD.PrintToolbox/geometry-rs`, `logic-rs`, `ui/` | 8 feature types on picked faces and bodies, their forms and the commands that start them |
| Texture | `plugins/FundaCAD.Texture/geometry-rs` | a feature type and a mesh pass |
| Screws | `plugins/FundaCAD.Screws/geometry-rs` | a shape generator with a catalog |
| Printing | `plugins/FundaCAD.Printing/geometry-rs` | an exporter |

A feature of a type the plugin declares is stored in the document as `{ "type": "<featureType>", ... }` with its own fields. The engine calls the component with the feature, the solids it reads and the parameters, and the component returns the solid. A document whose plugin is missing keeps the feature and reports `unknown feature type`.

## Logic component

`logic.wasm`, world `fundacad:app@1`, one instance while the plugin is on. Exports `activate(locale)`, `render(surface-id) -> node`, `on-event(event)`, `deactivate()`. It never draws: it returns a tree of nodes (`column`, `row`, `section`, `label`, `number`, `slider`, `choice`, `toggle`, `text`, `target`, `file`, `button`, `shape`, `list`, `grid`, `image`, `progress`, `summary`, `sheet`) and the host draws them with the app's own components. Calls into the host are checked against the grants, a call without its grant returns a refusal naming the grant. The full node, handle, call and event tables are in [plugins-v2.md, section 4](plugins-v2.md#4-host-api-for-wasm-plugins).

Each call runs under a 50 ms budget: past it the log warns, three overruns in a row unload the plugin, and a call ten budgets long is stopped. Budgets count the time the thread ran, not the time it waited for a core, and a call is stopped after 2 s in any case. What nobody at the window started, timers and replies with the renders after them, may run 2.5 s out of any 5 s, more unloads the plugin. Memory is capped at 256 MB across all its memories, WASI has no files, network or environment, a plugin may not wait (`poll` and `pollable.block` trap, so a sleep unloads it), and a trap unloads the plugin. What a call that trapped had asked of the app is dropped, so it changes nothing in the document or the window. A plugin keeps at most 64 commands and 16 timers over its life, one call leaves at most 64 entries of each kind for the app with texts cut at 4 KB, and what it asks while rendering is dropped. `notify(key)` shows a note, `notify.with(key, args, tone)` fills each `{name}` in the key's text with that argument's value (data, never looked up, at most 8 arguments) and shows it as `info` or `error`. Settings are capped at 1 MB, written whole through a temporary file at most every 5 s and when the plugin stops, and a file that does not read is kept as `settings.json.bad`. The install record keeps SHA-256 digests of manifest.json and the logic file (a plain relative `.wasm` path), and the app refuses to run a package whose files no longer match. A compiled check runs before the consent dialog, so a component that does not load or imports what the host does not offer is refused.

`view.register(featureType, hover)` (document.read, a type the manifest declares) hands the plugin the view while the tool of that type runs: each press, drag, release and, with `hover`, each move with no button reaches `on-event` as a `ui` event, surface `view`, action `down`, `drag`, `up` or `hover`, value `{ "phase", "at": [x, y] (view pixels), "ray": { "origin", "direction" }, "hit": { "point", "normal", "body" } or null, "shift", "alt", "camera": { "clip", "size", "eye", "target" }, "feature": { "id", "values" }, "params": { name: value } }`, `params` the document's parameter values a bound field evaluates against (left out of `hover`, as is `decimalMark`, the app's `,` or `.` for a number a panel shows), where `clip` is the 16 numbers of the clip from world matrix, column major, and a point `p` lands at view pixel ((x/w + 1) / 2 * width, (1 - y/w) / 2 * height) of `clip * [p, 1]` with `size` [width, height], so a plugin hit tests its handles in pixels as the app does. The plugin also hears action `start` when its tool starts, or reopens a step, and `end` when it ends (value `{ "phase": "end", "feature": { "id" } }`), the moment to open and close a panel. A pick armed while the tool runs ends it and starts it again: `start` carries `first`, true once for each run of the tool, and `new`, true when the tool added the step and false when a saved one was reopened. And action `camera` (no `at`) when the view zoomed or turned since the last event, to redraw handles sized in pixels. `start` always comes before the first press. Every event but `end` carries `"issue"`, the running feature's build error in the engine's words or null, and the plugin hears action `issue` when a rebuild changed it, to say why in its panel. Action `values`, with everything a press carries but a real `at`, ray or hit, comes when the running step's values or the document's parameters are not what the last event carried: a value typed in the card, a parameter changed, or the plugin's own `tool.edit` once it is in the document, so a plugin that answers every `values` with an edit must stop when nothing is left to change. Delete or Backspace with no field focused, while no press is held, comes as action `key` with `"key": "delete"`; answered with `view.claim()` it was the plugin's, else the app deletes what is picked as usual. A view event runs under 8 ms, half a frame, with the same overrun rules as other calls. Only a `down` the plugin answers with `view.claim()` is its own: then its drags and its release come to it and the view neither orbits nor selects, otherwise the press is the view's. `tool.edit(values)` (document.write) gives the running feature these values, its id and type kept, from a view event or, while the tool runs, any other (a press in the plugin's panel), refused when none of its tools runs; during a drag the host sends the newest values to the engine at most every 60 ms and once more on release, while the plugin sees them at once. `view.popup(json)` (document.read) shows the app's value popup by a point, `{ "at": [x, y, z], "offset": [dx, dy] px, "fields": [{ "label": key, "unit", "value": text with a point, "kind": "length", "angle" or "count", "positive" }] (1 to 4), "focus": index or null, "problem": key or null }`, or closes it with none, the focus taken when the popup first shows, when `focus` changes or after a release; a value the host reads and checks comes back as action `typed` with `"field"` and `"number"`, and Esc or Cancel as action `dismiss`. And `view.overlay(json)` sets what the host draws over the model while the tool runs, in place of the last: `{ "points": [{ "at": [x, y, z], "radius": 1 to 32 px, "tone" }], "lines": [{ "points": [[x, y, z], ...], "dashed", "tone", "width": 0.5 to 8 px }], "labels": [{ "at", "text", "labelArgs" }] }`, a point's `shape` `dot` or `square`, tone `normal`, `accent`, `dim`, `warn` or the axis colors `x`, `y`, `z`, at most 512 points, 128 lines of 2 to 256 points, 64 labels of 256 bytes and 256 KB, a key the host does not know refusing all of it. A label's text is a key into the package's locales or data.

The tree `render` returns is JSON, the same schema as `ui/*.json`. Every node has `type` and a unique `id`, and may have `visible`, `enabled`, `label`, `visibleWhen` and `labelWhen`; a node type or key the host does not know refuses the whole tree. `number`, `slider`, `choice`, `toggle`, `text`, `target`, `file`, `button` and `shape` need `label`. A condition is `{ "field", "is": [values], "not": [values] }`, or `{ "all": [conditions] }` or `{ "any": [conditions] }` on its own, at most 4 deep and 64 parts, `labelWhen` is a list of `{ "when": condition, "label": key }`, and field nodes take a `default`. Every text is a key into the package's `locales/<lang>.json`, then `en.json`; a text that is no key shows as written, so data the plugin holds (a printer's name, a count) needs none. A tree holds at most 2000 nodes, 24 levels and 1 MB. A `choice` has `style` `dropdown`, `segmented` or `chips` (a wrapping row, for long lists such as sizes), and may carry `caption: false`, which hides its label above it while a screen reader still reads it, and `value`, the choice the logic holds, which wins over the host's copy on every render so the logic can move it (a new family resets its size). A `summary` shows `rows` of `{ "label": key, "value": text }`, a spec read out line by line; each row counts as a node. A `text` with `search: true` is drawn as a search field without a caption. A `column` with `scroll: true` directly under a panel's root scrolls on its own while the rest of the panel stays, when the window is tall enough for both. Choices side by side in a `row` share its width, and one with more than two options opens as a list there.

A `button` or a `shape` with `drag: true`, or a `list` with it for each item, can be dragged onto the view. Until the pointer is over the view a ghost with `dragLabel` (data, at most 256 bytes, the node's label without one) or the item's text follows it. Letting go sends a `ui` event with action `drop` and value `{ "placement": { "origin", "zAxis" } }`, plus `"item"` for a list: on a face or in a hole's rim, or off the model standing on the floor under the pointer. A list row that is not selected yet sends `select` as its drag starts. A `button` with `place: true` does the same by clicks: a press puts the part on the picked face, or else in the hand, and the next click in the view puts it down, both sent as `drop`. Esc or a second press on the button ends it. Without an open document the button sends a plain `press`.

A `shape` shows a still of what one of the manifest's `shapeGenerators` makes: `generator`, `params` as `shape.insert` takes them, and `threads`, at most 8 of `{ "diameter", "pitch", "from", "to", "left" }` in millimeters along the shape's own Z, drawn on its cylinders so a plain body can stand in for one with a cut helix. The host makes the shape in the background and keeps the last ones. While a node of the same surface is dragged or placed, the view draws that shape where it would land.

### Panels

`panel.open("<surface>")` shows the side panel drawn from `render("<surface>")`, beside the inspector; any surface name of lowercase letters, digits, `-`, `_` and `.` up to 64 bytes, except `settings`. One panel is open at a time, a later open replaces it. The root's `label` is the panel's title, the plugin's name without one. Open it from a command (a rail tool alias runs a command too), close it with `panel.close("<surface>")`, which closes only that surface. The host keeps the values of its fields as the settings section does, sends every change, press and select as a `ui` event, and a `ui` event with action `close` when the person closes it. The tree is rendered again after every event the plugin gets and after `invalidate("<surface>")`, otherwise the last one is drawn.

### Shapes

`shape.insert(generator, params, placement, label)` needs `document.write`. It runs `generator`, which must be one of the manifest's `shapeGenerators`, in the engine on the JSON object `params` (at most 64 KB) at `placement` (`{ "origin": [x, y, z], "zAxis": [x, y, z] }`, the origin along +Z without one), and inserts the solid as one `import` feature whose `generatedBy` is `{ plugin, generator, spec: params, placement }`, one undo step named after the `label` key. A call inserts at most 8 shapes. It returns a request id at once; the `reply` event with that id carries the new feature's id, or why there is none, `cancelled` when the person stopped it. The host says nothing on a failure, the logic tells the person (a `notify.with` in its own words).

`shape.replace(feature, generator, params, placement, label)` needs `document.write` and works only on a feature one of the plugin's own `shape.insert` calls made. It runs the generator again and swaps that feature's solid for the new one at `placement`, keeping its id and name, as one undo step named by the `label` key with `{name}` the feature's name; the reply is as `shape.insert`'s. `mover.register()`, also behind `document.write`, lets the person drag those bodies across the view: letting go sends a `ui` event with surface `""`, action `move` and value `{ "feature": id, "placement": where it landed or null }`, which the logic answers with a `shape.replace`.

### Body menu rows

`menu.register(id, label)` needs `document.read`. It offers a row, the `label` key, in the context menu of every body one of the plugin's `shape.insert` calls made (its `import` feature's `generatedBy.plugin` is the plugin). Choosing it sends a `ui` event with surface `""`, node `id`, action `menu` and value the feature's id as JSON; the logic reads the rest with `doc.read`. `id` is lowercase letters, digits, `.` and `-`, at most 64 bytes, and a call registers at most 8 rows.

### Sheets

`sheet.open("<surface>")` shows a page in place of the model view, drawn from `render("<surface>")`, whose root is a `sheet` node. One sheet is open at a time and a panel may stand beside it. The host pans and zooms it, and draws a Back button that closes it. Starting a tool, a sketch or anything else that is picked on the model closes it too, as does opening another document. While a tool or a sketch is open the sheet is refused. A plugin whose sheet or panel is closed for it, or gives its place to another plugin's, gets `close` on that surface. `sheet.close("<surface>")` closes only that surface.

A `sheet` has `width` and `height` in millimeters (at most 5000), `track` and `marks` (at most 20000). Lengths are millimeters of the page, y down from its top left corner. The key that names a mark is its kind:

| Mark | Other keys | What it draws |
|---|---|---|
| `"line": [x, y, ...]` | `close`, `width`, `dash`, `tone` | a line through the points |
| `"segments": [x1, y1, x2, y2, ...]` | `width`, `dash`, `tone` | a line for each four numbers, one mark for many lines of one look |
| `"arc": [cx, cy, r, start, sweep]` | `width`, `dash`, `tone` | an arc, degrees, clockwise as seen |
| `"fill": [x, y, ...]` | `tone` | a filled shape |
| `"text": "..."` | `at`, `size`, `turn`, `anchor`, `tone` | data, never a key. `at` is on its baseline, `size` the height of a capital, `turn` degrees counterclockwise, `anchor` `start`, `middle` or `end` |
| `"outline": request` | `view`, `part`, `at`, `scale`, `width`, `dash`, `tone` | view number `view` of a `body.outline` reply, its `visible`, `smooth` or `hidden` part, the model's origin at `at` |
| `"area": "<id>"` | `at`, `size`, `picked` | a rectangle the pointer finds, framed while it is hovered or picked |

`width` is 0.25 without one, `tone` is `ink`, `dim` or `accent`, and `dash` holds at most 8 lengths of 0.1 or more. The paper is white and its ink dark in every theme.

The sheet sends `ui` events on its surface: `press` with `{ "area": id or null, "at": [x, y], "reach", "clicks" }`, `drag` and `drop` with `{ "area", "at", "by": [dx, dy] }` for a press that began on an area, `key` with `"escape"` or `"delete"`, `close` when the person leaves it, and, with `track`, `move` with `{ "at", "reach" }` while no button is held, at most every 16 ms. `reach` is how far from the pointer, in millimeters of the page, a point may be and still be meant. An edit of the document while the sheet is open reaches the plugin as `document-changed`.

`body.outline(request)` (document.read, geometry.build) has the engine draw the document's bodies flat: `{ "views": [{ "from": [x, y, z], "up": [x, y, z] }], "bodies": [ids], "hidden": true }`, at most 24 views, all bodies without a list. The `reply` event carries `{ "views": [{ "visible", "smooth", "hidden", "centers": [[x, y, r]], "axes": [[x1, y1, x2, y2]], "bounds": [x0, y0, x1, y1] or null, "exact" }] }`, curves being `["line", x1, y1, x2, y2]`, `["circle", cx, cy, r]`, `["arc", cx, cy, r, start, sweep]` in radians or `["poly", x, y, ...]`, in the model's millimeters with y up. The host keeps the last 16 replies for `outline` marks.

### What a plugin keeps in a document

`doc.data.get()` (document.read) reads the JSON this plugin keeps in the open document, `doc.data.set(value, label)` (document.write) replaces it as one undo step named by the `label` key, or drops it with none. At most 1 MB. It is saved with the document under `pluginData.<Id>`, and stays there while the plugin is off or missing.

### Saving a file

`file.save(name, bytes)` (files.write) asks the person where to save a file of at most 64 MB, `name` the plain file name offered. The `reply` event carries the name it was saved under, or why it was not, `cancelled` when the person closed the dialog.

### Reaching outside the app

These calls return a request id at once and are answered by a `reply` event. The person is asked at the first use of each host and program, Do not allow being the preselected answer. Their word is kept until they change it under the plugin's row in Preferences, Plugins, Esc counts as no until the next start, and after three questions lost in a run a plugin is not heard any more in that run. A refusal is a reply that is not `ok` with the body `refused`, so a plugin has to go on without that part. A cancelled call says `cancelled`. At most 4 calls run at a time, a call that runs longer than a second shows in the plugin's panel and on its row with Cancel, and long ones say how far they are by `ui` events with an empty surface, node the request id, action `progress` and value `{ "done", "total" }` in bytes, `total` null when it is not known. `job.cancel(request)` ends one.

`http.send(request)` takes a method, a url, headers, a body of at most 64 MB and a timeout of at most 15 minutes. `https://` needs `network` and a host of the manifest, on port 443 and at a public address. `http://` needs `network.local` and a device on the local network, by name or IPv4 address. Nothing reaches the computer FundaCAD runs on. The name is resolved once and the connection stays on the address checked, no proxy is used and a redirect is handed back instead of followed. The reply body is `{ "status", "headers": [[name, value]], "size" }`, its bytes, at most 16 MB, come from `reply.bytes(request)`, once.

`secret.ask(name, label, origin)` (secrets) has the host ask for a key named by the `label` key and keep it in the system keychain, for `origin` alone, as in `https://api.example.com`. The plugin never sees it: a header value of `http.send` holds `{secret:name}` and the host puts the key in, only for a url of that origin. `secret.has(name)` says whether one is kept.

`program.list()` (process.spawn) answers with `[{ "id", "label", "kind": "slicer" or "program", "allowed": true, false or null }]`, the slicers found and the programs the person picked, never their paths. `program.pick()` opens a file dialog and answers with the entry of the program picked. `program.start(id, args, once)` starts one directly, with no shell and at most 32 arguments, each a text or the file of a `doc.export` reply. Shells, script runners and the system's own programs are refused whoever picks them. With `once`, one still open on the same arguments is brought to the front instead. At most 8 it started may be open at a time.

`doc.info()` (document.read) is `{ "name", "open", "bodies": [{ "id", "hidden" }] }`, `open` another number once another document is open. `doc.export(request)` (document.read and files.write) writes the open document into a folder the host keeps for the plugin: `{ "format": "3mf", "3mf-project", "stl" or "step", "name", "bodies": [ids] or null for all, "hidden", "refinement": "low", "medium" or "high", "preset": a program's id or null }`. The same name writes the same file again. The reply is `{ "file", "size", "preset" }`, or `no bodies` or `all hidden` when there is nothing to write. `plugins/FundaCAD.Printing/logic-rs` uses these calls.

The row of the plugin lists what the person allowed and what the plugin did: each request, program, export and saved file with its time, duration and size, never their contents.

### Feature forms

`ui/<featureType>.json`, for a type in `featureTypes`, is the form of that feature, read when the package is found, whether or not it is on, so a document keeps showing its values. The root's `label` is the tool's name. Each `number`, `choice`, `toggle`, `file` and `target` is a row, `visibleWhen` says when it applies (against the feature's values with the form's defaults in place of what it leaves out), and `labelWhen` renames it. A field's `default` is what the tool starts with and what a number means while the feature leaves it out. A `number` takes `min`, `max`, `positive` (only above zero), and a `count` with `step` 1 takes whole numbers. A `target` picks `faces`, `bodies` or `edges` and says `empty` for what no pick means; with both a faces and a bodies target, picked faces must be on one body and the first body picked is taken whole when no face is. A `target` with `min` 0 may stay empty, so it never holds the feature back, one with `min` above 1 holds OK back until that many are picked, and the running tool's step shows no build error until then, and a `bodies` target with `max` above 1 takes every body picked as a list (not beside a `faces` target); a `hint` says what to pick while the target is empty. A `file` takes `filter` extensions and the `filterName` the dialog shows. The root may carry a `form` object: `glyph`, an icon of the package's `icons/` or one the app ships (`toolbox/teardrop`), without it `icons/<type>.svg`, then `icons/glyph.svg`, then `icons/icon.svg` (see [plugin-icons.md](plugin-icons.md)), `addAtOnce`, true to add the feature as soon as what is picked fills it and then edit it in place, and `fromView`, `{"<choice field>": "buildDirection"}` to start that choice on the Overhang card's build direction (one of `+Z -Z +X -X +Y -Y`), `reopens`, true to let History's Edit and a double click reopen a saved step in the tool while the package's logic holds the view for the type (`view-register`), `standsAlone`, true for a tool that builds with nothing picked: it starts in an empty document and arms no pick, every `target` has `min` 0, and a face already picked goes into a `faces` target, as one selector when its `max` is 1, and `waitsFor`, a `repeat` field whose list being empty marks the step as waiting for its first item, so the running tool's step shows no build error, and `waitsForHint`, a key of the package's locales that OK says, refusing, while that list is empty. OK also refuses while a `positive` row of a `repeat` holds 0 or less. Enter does what OK does while no field holds the keys, and Enter in a row takes its value and hands the keys back, so a second Enter keeps the step. An unknown key there refuses the form. `tool.start("<featureType>")` starts it on what is picked. A form for a type the app builds itself is ignored. A `repeat` (`field`, `key`, `children`) gives each item of the list in `field` its own rows: its children are `number` or `slider` rows with plain fields, and the child `sx` of the item whose `key` value is `n3` is the row `<field>.n3.sx`, checked by the child's rules. A child's label fills `{<key>}` with the item's key, `{place}` with where the item stands in the list from 1, and each of its `labelArgs` (`{"axis": "X"}`, data, at most 8), items without a plain key get no rows, and a repeat holds no other repeat. Only feature forms read it. `plugins/FundaCAD.Texture/ui/texture.json` is a full example.


## Digest

SHA-256 over the lines `<path>\0<hex sha256 of the entry>\n`, one per entry except `signature.json`, sorted by path, hex lowercase. Zip order and timestamps do not change it. The consent shows its first 16 hex digits and `installed.json` keeps all of it.

```sh
# the same digest in a shell, from an unpacked package folder
find . -type f ! -name signature.json | sed 's|^\./||' | LC_ALL=C sort | while read -r p; do
  printf '%s\0%s\n' "$p" "$(sha256sum "$p" | cut -d' ' -f1)"
done | sha256sum
```

## Signing

Optional. `signature.json` beside the manifest:

```json
{ "alg": "ed25519", "publicKey": "<base64 32 bytes>", "signature": "<base64 64 bytes>", "signer": "Acme" }
```

`signer` is not covered by the signature, so the consent never shows it, only the key's fingerprint. It is kept in `installed.json`, at most 64 characters.

The signature is over the digest's 32 raw bytes. What the person sees:

| Package | Consent says |
| --- | --- |
| Signed with FundaCAD's publisher key | Published by FundaCAD |
| Signed with the key this id was installed with | Signed with the key accepted before, and its fingerprint |
| Signed with a new key | Signed with a key not seen before, and its fingerprint |
| Unsigned | Unsigned, in warning color. It still installs. |
| Signature does not verify | Refused |
| Different key than the installed copy | Refused, remove the old one first |

Developers sign their own plugins. FundaCAD's maintainer signs the official ones.

## Build and pack

Until the template repo ships, by hand:

1. Build the geometry component: `cargo build --release --target wasm32-wasip2` in your geometry crate, then copy the `.wasm` to `geometry.wasm`. In this repository `python scripts/build-plugin-wasm.py` does it for the bundled ones.
2. Lay out the package folder as above, with `manifest.json` at its root.
3. Zip the folder's contents, not the folder: `cd pkg && zip -r -X ../Acme.Knurl-1.0.0.fplugin .`
4. Optional, sign: compute the digest, sign its 32 bytes with your ed25519 key, write `signature.json`, and add it to the zip.
5. Install: open the file in FundaCAD (File, Open), drop it on the window, or start FundaCAD with its path. Preferences, Plugins shows the consent with what it will be able to do, Cancel or Install.

For development, `FUNDACAD_PLUGIN_DIR=<folder holding your unpacked plugin folder>` loads it without packing, as the engine reads that root first. A folder there needs an `installed.json` with `{"consented": {"grants": [...]}}` matching the manifest's grants.

## Where it goes

| Path | What |
| --- | --- |
| `<config>/plugins/<Id>/` | the unpacked package, plus `installed.json` (id, version, digest, signer, consented grants and hosts, time, source file name) |
| `<config>/plugins/.staging-*` | a package read and waiting for consent, deleted on Cancel and at the next start |
| `<config>/plugins/disabled_ids.json` | ids switched off, read by the engine |
| `<config>/plugin-data/<Id>/` | its settings, `access.json` (the hosts, programs and key names the person answered for), `activity.json` (what it did, the last 200 lines) and `staging/` (its exports). Remove deletes all but the settings, which it asks about |
| `<config>/plugin-index.json` | the last plugin list fetched, shown when offline |
| `<config>/plugin-downloads/` | the last package downloaded from the list, before its consent |

`<config>` is FundaCAD's settings folder (`FUNDA_CONFIG_DIR` overrides it, a `FUNDA_SHOT` run without it gets a throwaway folder in the temp dir). Remove on the plugin's row deletes its folder. Switching it off keeps it installed.

## The plugin list

Preferences, Plugins, Get plugins reads a list of packages, fetched only when the tab opens or Refresh is pressed. Its address is the `pluginIndexUrl` setting, editable on the same tab, and defaults to `fundacad-2-plugins.json` on the `v2-experimental` release of Paraxdev/FundaCAD. A web address or a local file both work, so a fork can publish its own, and a package `url` that is a relative path is read beside a local list.

```json
{"schema": 1, "generated": "2026-12-04T00:00:00Z", "plugins": [
  {"id": "FundaCAD.Screws", "name": "Screws", "version": "1.0.0", "summary": "...", "author": "...",
   "hostApi": "1.3", "file": "screws.fplugin", "url": "https://.../screws.fplugin",
   "sha256": "<hex>", "size": 123, "intents": ["document.read"], "icon": null}
]}
```

Unknown fields are ignored and an entry that does not read (bad id, no version, a `sha256` that is not 64 hex digits, no size) is skipped. A card offers Install, Update when the list has a newer version than the one installed, Installed, or Incompatible when its `hostApi` is another major or a newer minor than this FundaCAD offers. `intents` are grant names, shown in the consent's words. A download larger or different from `size` and `sha256` is refused, then the file goes through the same reading and consent as an opened one: the list never installs anything by itself.

## What may change

A plugin built for host API 1.x keeps running in every later FundaCAD that offers major 1. For whoever changes the host:

| Change | In major 1 |
| --- | --- |
| A new function in the `host` interface, a new node kind or node key, a new manifest key, a new `ui` action, a new field in a JSON reply or event value | allowed, raises the minor when a plugin can depend on it |
| A new export of the world, a new case in `event`, a new field in a record | not allowed, no built plugin would load any more |
| A changed signature, a changed meaning, a lower limit | not allowed, add a new function instead |
| A new kind of entry in a JSON list that plugins already read | not allowed, add a new function instead |
| A function that is replaced | stays for all of major 1, is named here with its replacement, and logs one line per plugin that calls it |

A plugin ignores JSON fields it does not know. The package name stays `fundacad:app@1.0.0`, the minor is only in `hostApi`. The engine side, `fundacad:plugin@0.1.0`, does not change at all, not even its name, since every component built so far imports it by that name.

A package on disk that asks for a newer host API, one an update brought before FundaCAD went back to an older version, stays in the list and says so. Its logic does not start, its geometry still builds and its forms still show, so a document made with it opens.

Tests hold this: `crates/fundacad-app/plugin-fixtures/frozen` keeps a component as it was built for 1.7, which has to load and run, and a copy of `plugin.wit`, which has to match.

## Checklist for an agent

1. Pick an id `Publisher.Name` and the fewest grants.
2. Write the geometry crate against `plugin.wit`, test it with the engine's wasm host as the examples do.
3. Write `manifest.json` with `format` 1, `hostApi` the lowest minor that has everything it calls (the `hostApi` row under [Manifest](#manifest) lists what each one added), every feature type the component builds, `geometryWasm`, and `contributes.tools` for what should be offered on a selection.
4. Pack, then open the file in FundaCAD, accept, and use the feature. No warnings in the log, the row shows no problem line.
