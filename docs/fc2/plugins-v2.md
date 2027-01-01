# FundaCAD 2 plugins, v2: downloadable `.fplugin` files

Status: package install, uninstall and the consent are built, see [plugin-api.md](plugin-api.md) for the spec a plugin is written against and what is still missing. The extension is `.fplugin` (decided 2026-12-02), read `.plugin` below as `.fplugin`. Core is Extra Parameters and Navigation; every other plugin is hidden from release builds behind the `dev-plugins` feature until it is hosted as a package.

Original status: design, not built. Replaces the bundled native model in `crates/fundacad-app/src/plugins` (see `docs/PLUGINS.md` for FundaCAD 1's model this inherits its security rules from).

## The decision

1. FC2 ships no plugins. The app binary contains no plugin code and the installer contains no `.plugin` files.
2. What is fundamental to using a CAD app is core: part of the app, no manifest, no switch in Preferences, Plugins.
3. Everything else is a `.plugin` file the person downloads, opens or drops on the window, and accepts on a consent dialog that lists its grants, the same act as running a downloaded exe.
4. GPUI cannot run in wasm, so a plugin never draws. The host renders a declarative UI the plugin describes, the plugin's logic runs as a WebAssembly component, and its geometry runs as today in the engine's wasm host (`crates/fundacad-geom/wit/plugin.wit`).
5. The `.plugin` name and a public template repo tell developers: clone the template, ask an AI agent to build your plugin, run one command, get a file you can share.

## 1. Inventory

Sizes are non-test Rust lines in `crates/fundacad-app/src/plugins/<dir>`, then the lines of the files that use GPUI. Wasm sizes are the built `plugins/<Id>/geometry.wasm`.

| Id | Dir | What it does | Grants | Native parts | Wasm | Rust (all / GPUI) |
| --- | --- | --- | --- | --- | --- | --- |
| FundaCAD.ExtraParameters | `extra_params` | Sliders, toggles, choices, groups for parameters, named configurations, checks that warn | document.read, document.write | panel over the document's own JSON keys | none | 1053 / 571 |
| FundaCAD.Navigation | `navigation` | Which mouse button orbits and pans, radial menu, shortcut moves | input.remap, document.read | hooks the viewport's input | none | 329 / 120 |
| FundaCAD.SpaceMouse | `spacemouse` | Flies the view from a 3D mouse | device.input, document.read | HID reader thread (`hidapi`, `spnav` on Linux), frame loop | none | 1202 / 382 |
| FundaCAD.Gamepad | `gamepad` | Flies the view and runs commands from a controller or Steam Deck | device.input, document.read, document.write | `gilrs` reader thread, frame loop, dock | none | 724 / 562 |
| FundaCAD.Onshape | `onshape` | Import part studios from an Onshape link with the person's API keys | document.write, network (`.onshape.com`) | HTTPS client (`ureq`), HMAC signing, OS keystore (`keyring`), modal | none | 1436 / 519 |
| FundaCAD.Organic | `organic` | Node Bodies: sized nodes placed and dragged in the view, chains become fused limbs | document.read, document.write | tool card, view hook (pointer, paint, labels, value popup), node panel | `organic` feature, 143 KB | 1986 / 1207 |
| FundaCAD.Texture | `texture` | Surface relief on faces or a body, heightmap from an image | document.read, document.write, files.read | `FeatureKind` rows, rail tool | `texture` feature and mesh pass, 835 KB | 277 / 277 |
| FundaCAD.PrintToolbox | `toolbox` | Teardrop and roof holes, bridged counterbores, sacrificial layers, 8 feature types | document.read, document.write, geometry.build | `FeatureKind` rows for 8 types | 8 features, 193 KB | 424 / 424 |
| FundaCAD.Screws | `screws` | Fastener library, preview, drop into the model as an import solid | document.*, geometry.build, files.* | catalog browser, placing in view | `fastener` generator, 211 KB, catalog JSON | 884 / 545 |
| FundaCAD.Printing | `printing` | Moonraker printers on the LAN, send jobs, status pill, camera, open in slicer | document.read, files.*, network.local, process.spawn | LAN HTTP, camera poller, slicer launcher, status pill | `print-project-3mf` exporter, 280 KB | 2816 / 1303 |
| FundaCAD.MCP | (none) | Leftover folder, only `__pycache__` and `tests`, nothing tracked | | | | 0 |

Shared host code: `mod.rs` 429, `manifest.rs` 204, `manager.rs` 91, `features.rs` 45, `device_tick.rs` 62.

### Recommendation

Core (three, each justified):

| Id | Becomes | Why it cannot be a plugin |
| --- | --- | --- |
| ExtraParameters | Part of core Parameters: controls, groups, configurations, checks | Its data already lives in the document (`paramDefs[n].control`, `paramExtras`). A document that has configurations or failing checks must show them on every install, or the file silently means less on a machine without the plugin. Configurations are a fundamental CAD concept. |
| Navigation | Preferences, Mouse and keys | Input mapping for the app's own viewport is a preference, not an extension. As a plugin it would need an `input.remap` grant that can intercept every click, which is the most dangerous grant on the list for 329 lines of code. Dropping it removes that grant. |
| SpaceMouse | Core 3D mouse support | A 3D mouse is standard CAD hardware and is expected to work out of the box. HID cannot be reached from wasm, so the host would own the reader anyway and the "plugin" would be only a mapping table. |

Downloadable (seven): Organic, Texture, PrintToolbox, Screws, Printing, Onshape, Gamepad. Each moves to its own repo made from the template and is released as a `.plugin`. Gamepad needs the host to expose controller state (section 4), it does not justify core because it is niche.

Delete `plugins/FundaCAD.MCP/`.

## 2. The `.plugin` package

A zip file with the extension `.plugin`. Name it `<Id>-<version>.plugin`, for example `FundaCAD.Texture-2.0.0.plugin`.

```
manifest.json          required
logic.wasm             optional, app-side component, world fundacad:app@1
geometry.wasm          optional, engine-side component, world fundacad:plugin@1
ui/                    optional, declarative forms and panels (*.json)
locales/<lang>.json    UI strings, en required
icons/*.svg            icon in lists and consent, glyph on its tools, the host tints them, see plugin-icons.md
assets/                read-only data the plugin reads by name (catalogs, presets, images)
README.md, LICENSE     shown from the plugin's row
signature.json         optional, see below
```

A plugin with neither `logic.wasm` nor `geometry.wasm` is valid (a pure form, a preset pack).

### Manifest fields

| Field | Example | Notes |
| --- | --- | --- |
| `format` | `1` | Package format. Unknown major is refused. |
| `id` | `Acme.Gusset` | `Publisher.Name`, as today (`manifest::id_ok`). |
| `name`, `summary` | | Default language, `translations` as today for others. |
| `version` | `1.2.0` | Semver of the plugin. |
| `hostApi` | `1.0` | The host API it was built against. Host refuses a different major or a newer minor. |
| `author` | `{ "name", "url" }` | Shown as "stated by the package" unless the signer is known. |
| `homepage`, `license` | | Shown on the row. |
| `grants` | `["document.write"]` | Section 4 list. Unknown grant is refused at parse, as today. |
| `hosts` | `[".onshape.com"]` | Required with `network`, as today. |
| `logic`, `geometryWasm` | `"logic.wasm"` | Paths inside the zip. |
| `contributes` | see below | What it adds, so the consent dialog can say it before anything runs. |
| `formerIds` | | Kept, for renamed plugins and FC1 settings. |

`contributes` holds `tools`, the commands offered for what is selected, see [plugin-api.md](plugin-api.md#tools-for-the-selection). `featureTypes`, `shapeGenerators` and `exporters` are keys of their own, and commands and panels are registered by the logic. `kind` and `enabledByDefault` are dropped: every plugin is the same kind, and installing one is turning it on.

### Digest and signature

1. **Package digest**: SHA-256 over the sorted lines `<path>\0<sha256 of entry>\n` of every entry except `signature.json`. It does not change when a zip tool reorders entries or alters timestamps. The consent dialog shows it, and `installed.json` records it.
2. **Signature** (optional): `signature.json` is `{ "alg": "ed25519", "publicKey", "signature", "signer" }`, the signature is over the digest's 32 bytes.
3. Verification at install:

| Case | Behavior |
| --- | --- |
| Signature valid, key is FundaCAD's publisher key compiled into the app | Dialog says "Published by FundaCAD". Grants are still listed and consent is still asked. |
| Signature valid, key seen before for this id | Dialog shows the signer name the person accepted then. |
| Signature valid, new key | Dialog shows the key fingerprint, "signed by a key you have not seen". |
| Signature present but invalid, or digest mismatch | Refused, no override. The file was changed after signing. |
| No signature | Allowed. Dialog shows "Unsigned: nobody vouches that this file is what its author built" in warning color. |
| Update whose key differs from the installed one's | Refused. The person must uninstall first, which makes the change of hands visible. |

Key custody (decided 2026-12-02): the FundaCAD maintainer holds the publisher key and signs the official plugins by hand. Third party developers sign their own plugins with a key they make with the template's `pack --keygen`.

## 3. Install flow

1. The person opens a `.plugin` (File, Open, the OS file association set by the installer, or drag and drop on the window). Opening never runs anything.
2. The host reads the file with a size cap (64 MB), unpacks into `<config>/plugins/.staging-<random>/` with FC1's extractor refusals (`..`, absolute paths, drive letters, backslashes, symlinks, entry count and unpacked size limits).
3. It parses `manifest.json`, checks `format` and `hostApi`, computes the digest, verifies the signature, and compiles both wasm modules (a module that does not compile is refused before the dialog, so consent is never asked for something that cannot load).
4. The consent dialog opens. Nothing is installed until it is answered. Cancel has focus.
5. On Install the staging folder is renamed to `<config>/plugins/<Id>/` and `installed.json` is written there (digest, signer key, accepted grants, version, time, source file name). The plugin starts. A failure at any step leaves what was installed before untouched and deletes the staging folder.

`<config>` is `settings::config_dir()`. The plugin's own writable data (settings, caches) lives in `<config>/plugin-data/<Id>/`, never inside its install folder, so an update replaces code without touching data.

### Consent dialog

| Section | Contents |
| --- | --- |
| Header | Icon, name, version, `author.name`, homepage |
| Trust | Signed by FundaCAD / signed by `<signer>` / signed by new key `<fingerprint>` / Unsigned (warning) |
| Adds | Commands, rail tools, feature types, generators, exporters, panels |
| May use | Each grant in plain words with its tier (low, medium, high). `network` lists its hosts. `process.spawn` says "can start programs on this computer". |
| Runs | "Runs in a sandbox: it can only do what is listed above." (true now for every plugin, unlike FC1's builtin kind) |
| File | File name, size, digest (first 16 hex digits grouped, full value on expand with copy button) |
| Buttons | Cancel, Install |

### Update, disable, uninstall

| Action | Behavior |
| --- | --- |
| Update | Open a newer `.plugin` with the same id. Same signer and no new grants: a short "Update X from 1.2 to 1.3?" dialog. New grants: the full dialog with the new ones highlighted. A downgrade says so. The old folder is kept as `<Id>.previous/` until the next start succeeds, for rollback. No auto-update in v2 (no catalog, FC1's rule). |
| Disable | Switch on its row in Preferences, Plugins, as today (`plugins` settings key and `disabled_ids.json` for the engine). The instance is dropped, its commands and tools hidden. |
| Uninstall | Button on its row, confirm. Deletes `<config>/plugins/<Id>/`, its secrets in the OS keystore, and asks whether to keep `<config>/plugin-data/<Id>/`. |
| Missing plugin | A document with a feature type nobody owns keeps the feature, shows its values read-only and says "Needs plugin `<Id>`". Screws already avoids this by storing an import blob, and that pattern is the recommended one for generators. |

## 4. Host API for wasm plugins

Two components, two hosts:

| File | Runs in | Lifetime | World |
| --- | --- | --- | --- |
| `geometry.wasm` | engine (`fundacad-geom`, wasmtime) | fresh instance per call, as today | `fundacad:plugin@1` (today's `0.1.0` frozen and renamed) |
| `logic.wasm` | app (new wasmtime host in `fundacad-app`) | one instance while enabled, keeps state | `fundacad:app@1` |

Every call into `logic.wasm` runs under an epoch budget (50 ms per event, 2 ms per frame tick, warning in the log when exceeded, unloaded after repeated overruns) and a 256 MB memory cap. WASI has no files, network or environment, as in the engine. Slow work (network, builds, process) is asynchronous: the call returns a request id and the answer arrives as an event.

### Exports of `logic.wasm`

| Export | Purpose |
| --- | --- |
| `activate(locale)` | Register commands, read settings. |
| `render(surface-id) -> node` | The UI tree of a panel, tool card or settings section. Called after `invalidate()`. |
| `on-event(event)` | Every event below. |
| `deactivate()` | Before disable or uninstall. |

### Declarative UI schema

The host draws every node with the app's own components, theme tokens, keyboard handling and accessibility. A plugin chooses no colors, sizes or fonts.

| Node | Fields | Covers |
| --- | --- | --- |
| `column`, `row`, `section` | children, `title`, `collapsed` (a section with it and a title opens and closes under that title, starting as given), `scroll` on a column | layout |
| `label`, `help` | text key, `tone` (normal, dim, warn, error), `labelArgs` filling `{name}` with data | captions, warnings |
| `number` | `field`, `kind` (length, angle, count), `min`, `max`, `step`, `bindable` | today's `inspector::Kind` rows, parameter binding |
| `slider` | as `number` | ExtraParameters style controls |
| `choice` | `field`, `options`, `style` (dropdown, segmented, chips) | `ChoiceField`, catalog chip rows |
| `toggle` | `field` | `ToggleField` |
| `text` | `field`, `secret`, `search` | API keys, names, a catalog's search |
| `target` | `field`, `pick` (faces, edges, bodies), `min`, `max` | `TargetField`, `pick-faces` |
| `file` | `field`, `filter` | `FileField` (host dialog, plugin gets a handle, never a path) |
| `button` | `id`, `label`, `style` (primary, secondary, danger), `drag`, `dragLabel` (dragged onto the view, a `drop` event with the placement), `place` (put on the picked face or the next click) | actions |
| `shape` | `generator`, `params`, `threads`, `drag`, `dragLabel` | the still of a generated part, which a drag carries over the view |
| `list` | `items` (id, label, detail, icon, `labelArgs` for its label and detail), `selected`, `reorder`, `drag`, `remove` (an X on each row, action `remove`) | node list, printers, catalog |
| `grid` | as `list` with thumbnails | fastener families |
| `image` | asset name or bytes handle | camera snapshot, previews |
| `progress` | `value`, `label` | print progress, long imports |
| `summary` | `rows` (label key, value text) | a fastener's spec |
| `repeat` | `field` (a list), `key`, `children` (number or slider rows, `labelArgs`) | a feature form's rows per item, `nodes.n3.sx` |
| `sheet` | `width`, `height`, `track`, `marks` (line, segments, arc, fill, text, outline, area) | a page in place of the model view, only as the root |

Every node has `id`, `visible`, `enabled` and an accessible label. Static forms (feature types, settings) can be plain JSON in `ui/` with conditions (`visibleWhen`, `labelWhen`, `requires`, defaults), so the host can show a document's feature values in the plugin's words even while the plugin is disabled, as `FeatureKind` does now.

Surfaces a tree can fill: tool card (shared, as today), side panel (dock), modal dialog, settings section under the plugin's row, status pill (one line plus progress, above the status bar), and value popup anchored at a view handle.

### View handles

The host draws them in the viewport, the plugin only places them. This replaces `viewport::plugin_view::ViewHook` for plugins.

| Handle | Fields | Drag |
| --- | --- | --- |
| `point` | position, radius in px or mm, `tone` | free on view plane, on surface, or none |
| `polyline` | points, `dashed` | none |
| `arrow` | origin, direction, length | along its axis, reports distance |
| `ring` | center, normal, radius | radial, reports radius |
| `label` | position, text | none |
| `ghost` | shape handle from a generator or a mesh | follows the cursor, snaps to faces |
| `frame` | box corners, `dashed` | none |

Snapping, step sizes (`viewport::move_step`, `snap_scale_factor`) and the undo grouping of a drag are the host's.

Hosted now (hostApi 1.1): `view.register(featureType, hover)` sends the pointer to the logic as `ui` events on surface `view` (`down`, `drag`, `up`, `hover`) with the view pixel, the ray, the hit and the running feature, each under an 8 ms view budget; `view.claim()` in a `down` keeps the press and its drag from the view; `tool.edit(values)` rewrites the running feature; `view.overlay` draws `points`, `lines` (`dashed`) and `labels` in the host's view colors. The handle kinds above past these (`arrow`, `ring`, `ghost`, `frame`, host side drags) are not hosted yet.

### Document, geometry and app calls

The vocabulary stays the MCP server's (`crates/fundacad-mcp/src/server.rs`), as FC1's broker decided: one broker, one grant check per op.

| Call | Grant |
| --- | --- |
| `doc.read`, `doc.data.get`, `param.get`, `inspect`, `selection.get`, `selection.placement`, `menu.register` (a body menu row on its own shapes) | document.read |
| `feature.add/update/remove/move`, `param.set`, `doc.data.set`, `doc.import` (bytes plus a source label), `shape.insert` (a manifest generator's solid as one import feature), `shape.replace` and `mover.register` (its own generated shapes only) | document.write |
| `build`, `generate-shape` preview, `body.outline` (the bodies as flat curves) | geometry.build (plus document.read) |
| `export` with an own exporter, `file.save` | files.write (through the save dialog) |
| `tool.start(feature-type)`, `command.register`, `command.run`, `panel.open/close(surface)`, `sheet.open/close(surface)` | none |
| `settings.get/set` (plugin-scoped) | none |
| `assets.read(name)` | none |
| `dialog.open-file`, `dialog.save-file` | files.read, files.write |
| `secret.ask/has/forget` (OS keystore, scoped to the id, put into a request's headers by the host and never shown to the plugin) | secrets (new) |
| `http.send` to a manifest host, HTTPS, public addresses, redirects back to the plugin | network |
| `http.send` to a private or link-local address | network.local |
| `program.list/pick/start`, a program found or picked, confirmed once by the person | process.spawn |
| `doc.info`, `doc.export` into a folder the host keeps | document.read, files.write |
| `device.gamepads()`, `view.fly(velocity)` | device.input |
| `timer.every(ms)`, `log`, `invalidate`, `notify`, `notify.with` | none |

### Events

`command`, `ui` (field changed, button, item selected, reordered), `tool` (start, ok, cancel), `handle` (hover, press, drag start, move, end, with world point and constrained value), `view-click` (empty space, with ray and surface point), `selection-changed`, `document-changed` (debounced), `reply` (request id plus result for http, build, dialog, process), `timer`, `frame` (only while the plugin asked for frames, for device input), `locale-changed`.

### Grants

Kept from today: document.read, document.write, document.history, geometry.build, files.read, files.write, network, network.local, device.input, process.spawn. Added: secrets. Removed: input.remap (Navigation is core), ui.panel (every plugin may describe UI, the host draws it, so it is no risk). A call without its grant returns a refusal value naming the grant, never a trap.

### What the current plugins need beyond the obvious

| Plugin | Fits v1 schema? | Needs |
| --- | --- | --- |
| Texture | yes | feature form with conditions, `file` row for the heightmap |
| PrintToolbox | yes, ported | 8 feature forms with `visibleWhen`, a `form` object for the rail icon, adding at once and the Overhang card's build direction, an optional bodies target taking every body picked, a `hint` per faces target; its eight commands keep the rail tool ids; the app carries no native toolbox any more |
| Screws | yes, ported | a `shape` preview, a search and a list of sizes in a side panel, `drag` and `place` with face snap, `menu.register` for Fastener Specs, `mover.register` and `shape.replace` to re-place on drag; the app carries no native Fasteners any more |
| Onshape | mostly | `http.send` with a request signed by the host, since `secret.ask` keeps the key from the plugin, `doc.import` of STEP bytes with the link as source, modal surface |
| Printing | mostly | `network.local`, `image` refreshed by bytes, `process.spawn` for the slicer, status pill, exporter stays in `geometry.wasm` |
| Gamepad | not yet | `frame` events at display rate, `device.gamepads`, `view.fly`, `command.run`; the host keeps `gilrs` |
| Organic | not yet | the full view handle set with drags, value popup at a handle, `list` with nested chains, per-frame budget for drag feedback |

## 5. Template repo

`fundacad-plugin-template`, public, "Use this template" on GitHub.

```
AGENTS.md               the brief for an AI agent (below)
CLAUDE.md               one line: read AGENTS.md
README.md               for humans: clone, edit, `cargo xtask pack`, open the file in FundaCAD
plugin/manifest.json
plugin/ui/*.json
plugin/locales/en.json
plugin/icons/icon.svg, glyph.svg
plugin/assets/
logic/                  Rust crate, wasm32-wasip2, wit-bindgen against wit/app.wit
geometry/               Rust crate, optional, against wit/plugin.wit
wit/                    host WIT and JSON schemas for manifest and ui, pinned to hostApi
xtask/                  check, pack, sign, keygen, dev
tests/                  host simulator tests
.github/workflows/release.yml   pack on tag, attach the .plugin to the GitHub release
```

### `cargo xtask pack`

1. Build `logic` and `geometry` for `wasm32-wasip2` in release.
2. Validate `manifest.json` and every `ui/*.json` against the schemas in `wit/`, check every UI string key exists in `locales/en.json`, check each `target`, `number` and `button` has an accessible label.
3. Zip deterministically (sorted entries, fixed timestamps) into `dist/<Id>-<version>.plugin`.
4. Compute and print the digest. With `--sign <keyfile>`, write `signature.json`.

### AGENTS.md outline

1. What a FundaCAD plugin is, in five lines: declarative UI, logic in wasm, geometry in wasm, grants.
2. Hard rules: no GPUI and no drawing, ask for the fewest grants, never name file paths, every string through `locales`, geometry returns handles not BREP.
3. File map of this repo.
4. Recipes: add a command, add a panel, add a feature type with a form and its geometry, add a setting, call the network.
5. UI schema cheat sheet and WIT cheat sheet (generated from `wit/`).
6. Commands: `cargo xtask check`, `cargo test`, `cargo xtask pack`, `cargo xtask dev`.
7. Definition of done: check and tests pass, pack succeeds, the plugin loads in `xtask dev` without log warnings, `en` complete.
8. Common mistakes, and how to read a refusal value.

### Example plugin

`Example.Standoff`: one command and one feature type. The tool card has a `target` (faces), `number` rows (outer diameter, height, hole diameter), a `choice` (round, hex), and the geometry builds the standoff on each picked face and fuses it. It shows a form, a pick, geometry, i18n and one test, and nothing else.

### Testing locally

1. `cargo test` runs the logic against `fundacad-plugin-sim`, a crate published from the main repo that implements `fundacad:app@1` without a window: send events, assert the rendered tree and the broker calls.
2. Geometry tests run the component in the engine's wasm host through the same crate (headless engine), as `plugins/FundaCAD.Texture/geometry-rs/tests` does today.
3. `cargo xtask dev` starts FundaCAD with `FUNDACAD_PLUGIN_DIR` pointing at the unpacked `plugin/` folder (the variable exists today) and a `--plugin-dev` flag that skips consent for that folder only, shows a "Dev" badge on the row, and reloads on rebuild.
4. `fundacad-cli plugin verify <file>.plugin` prints manifest, grants, digest and signature status, the same checks install runs.

## 6. Migration plan

Ordered riskiest first. Each slice is one agent, one branch, landed on `dev` before the next that depends on it. Native plugins keep working until their port lands.

| # | Slice | Proves or delivers | Risk |
| --- | --- | --- | --- |
| 1 | App-side wasm host: wasmtime component runtime in `fundacad-app` (or a shared crate with `fundacad-geom`), long-lived instance, epoch budget, event queue on the GPUI thread, a hello panel. Measure binary size, start cost and a 60 Hz `frame` round trip. | That the model is viable at all. Go or no-go gate. | highest |
| 2 | Declarative UI renderer v1: the node table, tool card, panel, modal, settings and status pill surfaces, with tests rendering trees. | Host-drawn UI matches the native look. | high |
| 3 | View handles and the Organic port. | Direct manipulation works through the boundary. If it cannot, Organic waits and the API is revised before others build on it. | high |
| 4 | Package crate: read, extractor limits, digest, ed25519 verify, `fundacad-cli plugin verify`. Fuzz the zip reader. | The trust base. | high |
| 5 | Install flow: open, drop, file association, consent dialog, `installed.json`, update with grant diff, rollback, disable, uninstall, missing-plugin rows. | Section 3. | medium |
| 6 | Feature forms in `ui/*.json` replacing `FeatureKind`, then the Texture and PrintToolbox ports. | Static forms readable while disabled. | medium |
| 7 | `grid`, `ghost` handle, and the Screws port with its catalog in `assets/`. | | medium |
| 8 | `http.request`, `secret.*`, `doc.import`, and the Onshape port. | Network grant without a native client per plugin. | medium |
| 9 | `network.local`, `image`, `process.spawn`, and the Printing port. | The widest grant set. | medium |
| 10 | `frame` events, `device.gamepads`, `view.fly`, and the Gamepad port. | | medium |
| 11 | Core moves: ExtraParameters into the Parameters panel, Navigation into Preferences, SpaceMouse into core input. Keep their FC1 settings keys, drop their manifests and the `input.remap` and `ui.panel` grants. | | low |
| 12 | Template repo, `fundacad-plugin-sim`, `xtask`, AGENTS.md, Example.Standoff, release workflow. | The developer story. | low |
| 13 | Removal: delete `NATIVES` and the ported modules, move each `plugins/<Id>` to its own repo from the template, release signed `.plugin` files, drop the checkout root from `plugins::roots()`, rewrite `docs/PLUGINS.md`. | FC2 ships no plugins. | low |

Decided 2026-12-02:

1. The FundaCAD maintainer holds the publisher key and signs official plugins. Other developers sign their own.
2. `logic.wasm` runs in the app process by default, and in a helper process when a plugin needs it (long running work, device or network access, or a plugin that crashed before). Slice 1 builds the in process host with the boundary kept narrow enough to move behind a helper.
3. A `.plugin` is not a renamed wasm file but a zip holding the manifest, the wasm modules and assets. The template's `pack` builds it in one step. The installer registers the `.plugin` extension on each OS (`docs/PACKAGING.md`).
