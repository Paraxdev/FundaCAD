# Plugins

Optional pieces of the app, each one declaring what it reaches before it does
any reaching. Preferences ▸ Plugins is the whole user-facing surface, and it has
two halves.

**In the app.** Capabilities that ship inside FundaCAD and are turned on and
off: the printer connection, the 3D mouse, and multi-material. Off means the
code is never loaded, the menus and ribbon entries are gone, and on the Rust
side the 3D-mouse reader never opens the device.

**Installed.** Plugins that arrive from somewhere, and are agreed to before
they run. From this project's releases, from any HTTPS URL, or from a zip
already on the disk; once installed those are the same kind of thing, and the
screen says which it was.

MCP is not a plugin. It began as one, a test of how deep a plugin could
reach, and since an AI assistant driving the whole app is exactly what MCP is
for, it moved into the core for 1.0: `fundacad-mcp` is linked into the app and
starts with `fundacad --mcp`; Preferences has its own AI assistants (MCP)
section (`docs/MCP.md`). An install
that still has the old `FundaCAD.MCP` plugin has it removed on first start.

## The promise

One sentence, and everything else here is machinery for keeping it:

> **The promise made at install is the promise enforced, and a change to the
> promise is a change you see.**

A plugin declares what it wants to reach. That declaration IS the install
screen. A bundle that arrives asking for more than the screen said is refused
and deleted, at the point where it would otherwise have been unpacked into
place.

## What a plugin is

Four kinds, differing in where the code runs and therefore in what, if
anything, contains it. They share one permission vocabulary.

| kind | where it runs | sandboxed by |
| --- | --- | --- |
| `builtin` | inside the app, as the app | *nothing, and it does not pretend otherwise* |
| `process` | its own OS process, stdio | *nothing yet, and the install screen says so* |
| `panel` | an opaque-origin iframe, `default-src 'none'` | the browser |
| `compute` | a Worker with no fetch, no DOM | the browser |

`builtin` and `process` exist today. A built-in is the app's own code and gets
no boundary at all; what it gets is a description, on the same screen and in the
same words as everything else, and a switch that really stops it. Putting it in
the same vocabulary rather than a separate "features" checkbox is deliberate:
the question a person is answering is the same one, and two vocabularies for
one question produce two screens that describe the same reach differently. What
a built-in must never do is borrow the language of enforcement, which is what
`sandboxNote("builtin")` exists to prevent.

**A process plugin is not in a cage, and pretending otherwise would be worse
than not claiming it.** A separate process runs as the user; the OS boundary
keeps it out of the app's memory, not out of the user's files. What its grants
describe is what it can reach *through the app*, plus a promise about the rest.
The install screen says exactly that, for process plugins and only for process
plugins. Per-platform sandboxing (AppContainer, seatbelt, bubblewrap) is a
later phase, and until it lands the sentence stays.

## Grants

A closed vocabulary in `src/plugins/manifest.ts`. A manifest naming a grant
that is not in the table is **refused at parse**, not ignored: an unknown grant
means the app cannot say what the plugin wants, and the only safe reading of
that is no.

| grant | the sentence on the screen |
| --- | --- |
| `document.read` | Read the document you have open |
| `document.write` | Change the document you have open |
| `document.history` | See your edit history |
| `geometry.build` | Use the geometry engine to build and measure shapes |
| `files.read` | Read files you pick for it, or for a plugin with `geometryWasm`: Read any file you can open on this computer |
| `files.write` | Save files where you tell it to |
| `network` | Connect to *(the hosts it names)* |
| `network.local` | Talk to devices on your local network |
| `device.input` | Read the 3D mouse or other input device you have plugged in |
| `input.remap` | Change what your mouse buttons and keys do |
| `ui.panel` | Add a panel to the window |
| `process.spawn` | Start other programs on your computer |

`network` is the only parameterized one and it takes **hosts, not a boolean**.
"Can use the internet" is not a decision anyone can make; "can connect to
`api.example.com`" is.

The install screen shows **two** lists: what the plugin asked for, and what it
did not. The second is the one worth reading, and it is generated from the same
table, so the reassuring half cannot go stale while the alarming half stays
current. Hand-written reassurance goes stale silently and in the direction that
hurts.

## The plugins this project publishes

| id | what it is | asks for | kind |
| --- | --- | --- | --- |
| `FundaCAD.ExtraParameters` | sliders, toggles and choices for parameters, groups, named configurations and checks | `document.read`, `document.write` | `builtin` |
| `FundaCAD.PrintToolbox` | teardrop and bridged holes, counterbore bridges, sacrificial layers, thread-forming ribs, zip-tie channels, an elephant-foot chamfer and a vertical edge fillet, a lip and groove, screw bosses and snap hooks for printed cases, plus a bed fit check and a printability check, for printing without supports | `document.read`, `document.write`, `geometry.build` | `builtin` |
| `FundaCAD.Screws` | a library of standard and your own screws, nuts, washers and inserts, inserted as solid bodies | `document.read`, `document.write`, `geometry.build`, `files.read`, `files.write` | `builtin` |
| `FundaCAD.Printing` | printers on your network, and opening a model in a slicer | `document.read`, `files.read`, `files.write`, `network.local`, `process.spawn` | `builtin` |
| `FundaCAD.SpaceMouse` | navigating and moving with a 3D mouse | `device.input`, `document.read`, `document.write` | `builtin` |
| `FundaCAD.Gamepad` | flying the view and running commands from a game controller or a Steam Deck | `device.input`, `document.read`, `document.write` | `builtin` |
| `FundaCAD.MultiColor` | filament slots, per body and per texture color | `document.read`, `document.write` | `builtin` |
| `FundaCAD.PrintLook` | layer lines drawn across bodies in the Realtime view | `document.read` | `builtin` |
| `FundaCAD.Drawings` | drawing sheets with views, dimensions and a title block, saved as PDF, SVG or DXF | `document.read`, `document.write`, `geometry.build`, `files.write` | `builtin` |
| `FundaCAD.Organic` | node bodies: rounded solids from sized nodes linked into smooth limbs | `document.read`, `document.write` | `builtin` |
| `FundaCAD.Texture` | a printed surface texture on picked faces or a whole body | `document.read`, `document.write`, `files.read` | `builtin` |
| `FundaCAD.Navigation` | mouse button presets, an opt-in radial menu and a shortcut rebinding panel | `input.remap`, `document.read` | `builtin` |
| `FundaCAD.ReferenceImages` | a photo or a drawing on a plane or a flat face, calibrated from two points, to sketch over | `document.read`, `document.write` | `builtin` |

**THE APP SHIPS NONE OF THEM.** Every one is a zip on a release, installed like
anybody else's, and a fresh install runs nothing but the app. Three of them used
to be compiled in with a switch each, and the switch was the only control they
had because "installed" was not a question they had an answer to.

`builtin` still means something and it is worth being exact about what: the
plugin's code runs in the APPLICATION'S OWN JAVASCRIPT CONTEXT, with the
application's own reach. That is a fact about what it can do. It never was a
fact about where it came from, and the two came apart the moment these were
packaged.

Each is a directory under `plugins/`: `manifest.json`, a `README.md` saying why
it asks for what it asks for, and a `main.ts` if it has anything to run in the
window. The manifest in that directory is the one the app reads and the one the
zip carries. There is no second copy.

**Their ids were renamed** when the directories appeared: `printing`,
`spacemouse` and `multi-material` are what they were called. Each plugin lists
its own old names in its manifest, under `formerIds`, rather than the app
holding a rename table for plugins it does not otherwise know exist.

Some of the grant choices are worth stating, because the tempting answer is the
wrong one in each case. Each one lives in that plugin's own `README.md` now,
beside the manifest it explains, because JSON has no comments and the reasoning
is the half worth keeping:

- **Printing claims `process.spawn`.** Opening a model in a slicer starts
  another program on the machine, and that is the most consequential thing
  anything in this app does on the user's behalf.
- **Printing claims `network.local`, not `network`.** It reaches printers on
  the local network, and "connect to the internet" would be a worse description
  rather than a more cautious one. The app side of that grant refuses anything
  that is not a private or link-local address, so the sentence is also true.
- **The 3D mouse claims `document.write`.** Its object mode moves the selected
  body, and a move is an edit. Omitting it because the edit arrives through a
  knob rather than a dialog would be describing the input device instead of the
  effect.
- **The 3D mouse does not claim `process.spawn`**, and neither does the
  fastener library. A vocabulary whose grants are claimed whenever they are technically
  defensible is one where every screen looks the same.

### Two controls, and they mean different things

**Installed or not** is the big one. A plugin that is not installed is not on
the machine: no code, no chunk, nothing to fetch. That is the state of every
plugin on a fresh install.

**Switched off** is the smaller one, and it applies to something already
installed: the bundle stays on disk, whatever it wrote to the document stays,
and it does not run. It is what somebody reaches for to find out whether a
plugin was the cause of something. `registry.ts` records only the exception,
which ids are OFF, because installing something is already an answer to "do
you want this".

Either way, off takes effect immediately: `activate()` returns a teardown, and
the frame loop, the event listeners, the menu rows, the overlays, the paint on
the model and the Rust-side device handle all go with it.

Two things keep this true, and they check different halves.
`tests/plugins/coreIndependence.test.ts` reads every file under `src/` and under
`plugins/` and fails if anything outside a capability's own directory statically
imports something inside it. `scripts/check-no-plugin-code.mjs` reads the BUILT
BUNDLE and fails if any marker of a plugin's code is in it, because what keeps
plugin code out of a shipped build is one `import.meta.env.DEV` branch in
`activate.ts` and nothing fails loudly if that branch is written a way rollup
cannot drop.

That test used to carry exceptions. The printer connection "owned" `src/print/`
and three components in `src/components/overlays/`; the 3D mouse owned
`src/input/spacemouse.ts` and a fourth component. It passed, and what it proved
was narrower than it sounded: nothing imported those files, but they were in the
app's own tree, typechecked with it, and one line from being coupled again. Each
capability is now a directory and each predicate is a path prefix, so there is
nowhere for an exception to hide.

Whatever a capability owns in the document survives being turned off. Slot
assignments are saved, loaded and exported exactly as before, so turning
multi-material back on finds the work still there. A toggle that ate data would
not be a toggle.

## How a downloaded plugin's code runs

A plugin that DRAWS, a menu row, a Vue component, paint on the model, runs in
the application's own JavaScript context. It has to: none of that is expressible
from a Worker or from a separate process. So there is no sandbox to put such a
plugin in, and pretending otherwise on the consent screen would be the worst of
both. What there is instead is an origin rule.

**Code loaded this way runs with the application's own reach. Therefore it is
loaded only from a bundle this project published.** `sandboxNote("builtin")`
tells the person exactly that, in the words they read on the screen where they
decide: "Part of FundaCAD itself. The list above is what it uses, not a limit on
it."

| | |
| --- | --- |
| `scripts/build-plugin-code.mjs` | builds a plugin directory into `main.js`, one IIFE taking one argument |
| `src/plugins/host.ts`, `hostUi.ts` | the whole of what a plugin may import: `fundacad` and `fundacad/ui` |
| `src/plugins/loader.ts` | evaluates that module against the running app's own vue, pinia, three and host |
| `src-tauri`'s `plugin_code` | the origin rule, enforced where the bytes are |

`vue`, `pinia`, `three`, `fundacad` and `fundacad/ui` are externalized by the
build and supplied by the loader. Not to save bytes: two copies of Vue is two
reactivity systems that cannot see each other's refs, two Pinias are two store
registries so one `defineStore` call returns two different stores, and two
three.js make `instanceof` false between them. Each fails at runtime, quietly,
looking like a bug in the plugin.

`new Function` rather than `import()`, because the policy is `script-src 'self'`
and a blob URL is not a script source. That makes plugin loading the SECOND
reason `'unsafe-eval'` is in the policy; `tests/security/csp.test.ts` names both
and reads this file as text to check the second, so the grant can never outlive
its reasons.

### What is not finished

`verify_plugin_signature` fails closed the moment a public key exists, and there
is no key. Until there is one, the anchor is GitHub's TLS and this repository's
path, which is the same anchor the updater has before ITS signature check.
Generating a key pair has a custody consequence and is not a decision to take on
somebody's behalf.

## What the app lets a plugin add

A capability that only had a switch would be a capability that could not do
anything. Three of them needed to put things on screen, and for a long time the
app did it for them: `App.vue` mounted a camera panel and a filament dialog by
name, `app/menubarDef.ts` wrote out the 3D mouse's menu behind a capability
check and cached the input module so it could tick the right mode,
`ui/ribbonDefs.ts` held a PRINT group plus a list of which of its buttons to
remove again, `app/actions.ts` had three print cases, `stores/dialogs.ts` and
`stores/panels.ts` each carried a field for somebody else's window, and the
browser panel carried a filament palette with a LAN probe and a thirty-second
staleness poll in it. Every one of those was the app knowing what a capability
IS, and every one was an edit a fourth capability would have needed.

`src/plugins/contrib.ts` is what replaced them. A plugin calls `contribute` once,
with everything it adds, and gets back the removal:

| point | what it fills |
| --- | --- |
| `menus` | rows in a menu that exists, or a whole menu that does not; a core menu is named by its English name (File, Edit, View, Help) in every language. A row or menu label may be a function that returns the text, read again each time the menu shows, with `refName` as the name refs and the harness find it by. A plugin's own rows follow the language when it ships its own lines, see Your plugin in other languages |
| `ribbon` | a group of buttons, with a collapse priority |
| `actions` | action ids, reached from the ribbon, the palette, the keymap and every context menu |
| `overlays` | components mounted for the life of the capability |
| `browserSections` | a panel in the browser, drawn as its own component; `label: () => t("...")` names its tree row in the chosen language |
| `renderSections` | a block at the end of one Render dock tab (`material`, `environment` or `camera`), drawn as its own component |
| `materialPresets` | `() => { group, materials }[]`, starting points under the Render dock's New material menu, one submenu per group |
| `bodyMenu` | rows on a body's right-click menu |
| `paint` | colors for bodies and faces, asked for fresh at every rebuild |
| `relief` | `() => { all?, bodies? }`, fine parallel ridges drawn through a body's shading (`axis`, `pitch` in mm, `depth` as a fraction of the pitch, optional `tintJitter` and `cavity`); a body's entry is preferred over `all` and a null takes `all` off it; asked for fresh at every rebuild |
| `palette` | the colors a tool may offer |
| `importedBody` | an imported mesh carried a color of its own |
| `provides` | a value offered to OTHER plugins, by name |
| `tools` | a modeling tool: what it consumes, and whether it is running |
| `features` | how a feature type is drawn and edited |
| `icons` | a mark for a verb the app does not have |
| `pointerBindings` | which button and modifiers orbit, pan, zoom, open the menu or start a gesture (needs `input.remap`) |
| `onPointerGesture` | called when a binding's gesture drag starts, with the press point and pointer id |
| `keymap` | keys moved to other actions, contributed ones included (needs `input.remap`) |
| `settings` | the plugin's own settings, declared or drawn by its own component, shown under its row in Preferences ▸ Plugins (see [Settings](#settings)) |

A `renderSections` block is `{ key, component, tab }` and is mounted after the
core sections of that tab, re-read whenever a contribution changes. To look like
the dock, draw it with the rows from `fundacad/ui`: `RenderSection` (title, hint
and a slot), `RenderSlider` (`label`, `value`, `min`, `max`, `step`, emits
`update`), `RenderSwitch` (`label`, `value`, emits `update`) and `RenderChoices`
(`label`, `value`, `options` of `{ id, label }`, emits `update`).

Anything a plugin draws follows [DESIGN.md](DESIGN.md): use these components and the app's classes and tokens, never a background, blur or shadow of its own.

A `materialPresets` entry is a `MaterialDef`. Picking one adds a plain copy to
the document under a fresh id and name, as one undo step, so the file opens
without the plugin. Each entry is normalized like a material read from a file,
and one that is not a material is skipped. `MaterialDef`, `BodyFinish`,
`SurfaceGraph` and `SurfaceNode` are exported as types from `fundacad`.

Four things this deliberately is not. There is no generic "run this on event X".
There is no way to replace a core behavior: `app/actions.ts` reaches its own
`switch` before it asks the table, so a contribution naming `save` is inert, and
that is the order of the code rather than a check that could be forgotten. The
one exception is what the mouse buttons and keys do. `pointerBindings` and
`keymap` replace the default binding table and move keys, and they come with
three rules: the default lives in core, one plugin's table is active at a time
(a second plugin contributing one is refused, not silently preferred), and
removing the plugin restores the default. `contribute` refuses both without the
`input.remap` grant. Selection is not rebindable, the left button alone always
selects and Shift or Ctrl with it adds to the selection, so a left binding
must hold Alt, and the keys handled before the table (undo, save, Escape, Tab, `?`)
cannot be taken. The `?nav=legacy` camera ignores the table. There
is no way to read another plugin's contributions except `service()`, which hands
back an opaque value the app never looks inside, the same arrangement as grant
strings, which Rust compares without knowing what one means. And the table names
no plugin, anywhere.

**The signal is the contribution, not the switch.** These are different moments:
a capability is switched on, and some milliseconds later its module is fetched
and its `activate()` runs. A surface that redraws on the switch redraws while the
rows it wants are still loading and is then left showing the previous state
permanently, because nothing else is coming. `TitleBar.vue` and `RibbonBar.vue`
watch `onContribChange` for exactly this reason. It is written down because it
was got wrong, and because no unit test caught it, a rendered app did.

### Your plugin in other languages

A plugin may ship its own lines in `locales/<code>.json` beside its code, `en.json` complete, and read them with
`pluginText` from `fundacad`. It never reads a core key. The chain per line is the person's own `<id>:<key>` line,
the plugin's file for the language, its base language, then English. The full format is in `docs/I18N.md`.

```ts
// lines.ts
import { pluginText } from "fundacad";

export const { t, tEnglish } = pluginText<typeof import("./locales/en.json")>(
  "Acme.Rivets",
  import.meta.glob("./locales/*.json", { eager: true, import: "default" }),
);
```

```ts
contribute("Acme.Rivets", {
  menus: [{ menu: "File", items: [{ label: () => t("menu.file.send"), refName: "Send to Printer…", onClick }] }],
  ribbon: [
    {
      group: "PRINT",
      get label() { return t("group.print"); },
      items: [{ action: "print-send", get label() { return t("tool.send"); }, refName: "Send to Printer", iconName: "printerSend" }],
    },
  ],
});
```

- A label is a getter or a function, so it follows a language switch without contributing again.
- `refName` is the literal English name. The palette finds the tool by it in every language, and the harness locates it by it. A ribbon button or a tool contribution without one has no English alias.
- `group` stays the stable id and is what groups match on. `label` on the group is the shown heading, the first running plugin that gives one wins, so plugins that share a group should use the same line. A core group (CREATE, MODIFY and the rest) keeps the core heading whatever a plugin says.
- A `keymap` row's `label` may be a getter too, `get label() { return t("keys.rivet"); }`. The Keyboard Shortcuts window reads it each time it draws, so the row follows the language. A plain string stays in the plugin's language, and the window finds the row by what it shows.
- A plugin without locales changes nothing, its text stays as written.
- A plugin that must also run on an older app guards the call: `import * as host from "fundacad"`, then use its own `en.json` when `host.pluginText` is missing.

### A modeling tool, which is what the last three points are for

The first ten points came out of capabilities that add to the EDGES of the
window: a panel, a settings block, a menu row, colors on a body. Surface Texture
was a different question, and it is the one that says whether any of this works,
because a tool is a peer of Fillet and Press/Pull rather than an addition to
them. Twenty-three files under `src/` named it, from the engine that constructed
it to the dispatcher that ran it to the properties panel that decided its Seed
row was worth drawing.

Most of what it needed already existed. The ribbon button went through `ribbon`,
the action behind it through `actions`, the docked panel through `overlays`.
Three things did not:

`tools` is the capability row: what the tool acts on, and whether it is running.
Both halves earn their place. Without the first, a contributed tool has a ribbon
button and nothing else, selecting a face offers Fillet, Press/Pull and Delete
Face and stays silent about the tool that is the whole reason a face is selected.
Without the second, `app/toolBusy.ts` believes the window is idle while a plugin
owns the pick, so it dispatches a second tool over the top of the first and the
user has two prompts and one Escape key.

`features` is how the feature the tool leaves behind is DRAWN and EDITED: its
mark and its name in the history, its dropdowns and its switch, which of its
value rows a given pattern actually reads, what its shape slider is called, and
what a double-click on it does. One point rather than five, because they are all
the same sentence and five would be five things to remember, four of which fail
silently.

`icons` is a mark for a verb the app does not have. It is resolved AFTER the
app's own icons: a plugin fills a name the app has not, and nothing else. This markup reaches the DOM through `Icon.vue`,
which is the one sanctioned `v-html` in the app, and it is safe on the same terms
core markup is, every value is a compile-time constant in a bundle whose code
already runs with the whole of the app's reach.

### The line a plugin may not cross

**A plugin owns a feature outright: its schema, its rows, and the geometry that
builds it. What it may not do is make a file unreadable.**

That is the second version of this rule. The first said a plugin owned how
something was CREATED and PRESENTED, and never whether a saved file still built,
so `texture` stayed in the `Feature` union in `src/types.ts`, its geometry stayed
in the engine, and `document/numFields.ts` kept its numeric rows. It sounded
generous and it described something worse: an application that built textures
whether or not the plugin existed, and a plugin that was a panel in front of it.
Uninstalling changed nothing about what FundaCAD could do.

So the boundary moved, and it now runs where the honest cost is:

| | owner |
| --- | --- |
| the feature's fields and rows (`textureForm.ts`) | the plugin |
| the displacement (`geometry-rs/`, a component the engine runs) | the plugin |
| the rebuild-time handler for the `texture` type | the plugin |
| carrying, saving and re-saving a feature nobody can build | the app |
| saying which plugin is missing, by name | the app |

**What the app still guarantees.** It can hold a feature whose type it does not
define: `PluginFeature` in `src/types.ts` is two known keys and an index
signature, so the values round-trip untouched through a load and a save. They
stay in the value rows, listed by their own field names since nothing else knows
what to call them, and a parameter bound to one keeps resolving
(`featureNumFields` falls back to the raw fields for exactly this). Uninstalling
a plugin costs you the building, never the numbers.

**What it costs.** A document that uses a plugin's feature needs that plugin.
The build reports it per feature, with the plugin named
(`missing` in `crates/fundacad-geom/src/plugins/mod.rs`), and the app says it once at the
document level when the file opens (`src/document/missingPlugins.ts`). Both
sentences lead with the reassurance that nothing has been lost, because the
question a person actually has is whether their part survived.

**Switched off is not uninstalled.** The toggle in Plugins means "stop this
running without removing it", and it is usually reached for to find out whether
something is causing a problem. It takes away every window surface the plugin
contributes, and it leaves the geometry registered, because the plugin's files
are still on disk and the toggle's one standing rule is that it never touches
your document. Toggling a plugin off to diagnose a UI problem must not silently
rebuild your model smooth. Uninstalling is the removal that costs the building,
and that is the one the warning is for.

`e2e/texture_plugin.cjs` ends by switching the plugin off, because this is the
claim most worth checking against a running app rather than against a test that
could be measuring its own fake.

### Owning a feature type

Two declarations in `manifest.json`, and they answer two different questions:

```json
{
  "featureTypes": ["teardropHole"],
  "geometryWasm": "geometry.wasm"
}
```

`featureTypes` is read when the plugin is **not** running, off the manifest
rather than off any contribution, which is the whole point: a plugin that is
uninstalled or switched off contributes nothing, and this is what lets the
warning name it anyway.

`geometryWasm` names the plugin's geometry: a **WebAssembly component** the
engine's plugin host runs (wasmtime), built from a Rust crate in the plugin
folder.

- The crate lives in `plugins/<id>/geometry-rs/`, is its own cargo workspace,
  builds as a `cdylib` for `wasm32-wasip2`, and generates its bindings from
  `crates/fundacad-geom/wit/plugin.wit` with `wit-bindgen`.
  `plugins/FundaCAD.PrintToolbox/geometry-rs` is the worked example.
- `python scripts/build-plugin-wasm.py <plugin id>` compiles it and writes
  `plugins/<id>/geometry.wasm`. That file is a build artifact, ignored by git
  like `main.js`, and `scripts/build-plugins.py` builds it again when it packs
  the bundle, so the zip carries the component and never the crate.
  `rustup target add wasm32-wasip2` once per machine.
- The file `geometryWasm` names must really be inside the plugin folder. A
  link to a file elsewhere, such as a cargo target dir, is refused as outside
  the installed copy, so copy the build output in instead (the build script
  already writes a copy).
- The world exports four hooks: `run-feature` (a rebuild-time handler),
  `resolve-pass` and `displace` (a mesh pass, a tessellation-time hook that runs
  against the FINAL shape, so the effect survives the booleans and fillets
  applied after it, with a `code-version` that keys the mesh caches),
  `write-export` and `generate-shape`. `register` returns what the component
  claims, and every name in it must be declared in the manifest, or the plugin
  does not load.
- It imports a generic kernel: solids from primitives, sketches, edges and
  wires (lines, arcs, circles, ellipses and curves through points), prisms,
  revolves and a helical sweep, a loft through closed sections that may end in
  a point, an affine map (a sphere stretched into an ellipsoid), booleans with
  their options, fillet and chamfer, face selectors, a face's surface and its
  stored triangulation to displace, a planar Delaunay triangulation, blobs, and
  one `output.write` for an exporter's bytes. A feature that makes a solid of
  its own hands it to `feature.combine` with its operation and targets, and it
  joins, cuts or intersects exactly as the app's own features do. Shapes stay in the engine, a plugin
  holds handles to them; nothing crosses as BREP bytes per call. A mesh pass
  claims faces with a tag of its own that comes back with each face it
  displaces, because nothing a component holds survives from one call to the
  next.
- Numbers come from the engine where they have to be exact: `numeric` is the
  platform's C math library, and the Delaunay triangulation is Qhull.
  Transcendentals a crate compiles in itself can land one ulp away, and on a
  lattice one ulp is enough to flip a tie.
- **It is sandboxed**, because it can be: no network, no environment, a memory
  cap and a time budget, an export writes only to the path the host chose, and
  files are read only through the `files` import, which is refused unless the
  manifest grants `files.read` (a heightmap image, a slicer's own presets).
  That is a property of the format, not a promise the plugin makes.
- Every in-repo plugin with engine geometry ships a component: PrintToolbox,
  Screws, Printing and Texture. Each was held to the sidecar half it replaced on
  its own corpus, and the sidecar half's answers are frozen in `tests/golden/`
  (`plugins`, `screws_ops`, `printing_ops`, `texture`), checked on every push.
  Organic was born a component and has no sidecar half; its node bodies are
  checked against analytic volumes in `crates/fundacad-geom/tests/plugin_node_body.rs`.

On the window side the plugin contributes `numFields` and `targets` alongside
the dropdowns it already contributed, because `document/numFields.ts` and
`features/selectionTargets.ts` no longer name a type they do not own.

A feature of a plugin with no `geometryWasm` fails by name. The retired
sidecar build on `legacy` used its own manifest key instead, and the app
offers its own bundle of the same plugin in its place.

The app installs its plugins from the release it was built for, `beta`,
`development` or a stable release's tag (`RELEASE_TAG` in
`src/plugins/index.ts`). `bundle`
packs those bundles with their
components, from the same commit as the host that runs them. The app tells its
worker where installed plugins are with `FUNDACAD_PLUGIN_DIR`
(`<app data>/plugins`), and MCP mode tells a private engine the same directory.

### Geometry that becomes an import, not a feature

Some geometry is worth generating once and then keeping, not rebuilding: a standard screw is the
same solid every time, and a document full of them should not stop building the day the library is
uninstalled. So a plugin's geometry component may also claim a SHAPE GENERATOR, `generate-shape`,
named in the manifest's `shapeGenerators` (`plugins/FundaCAD.Screws` claims `fastener`).

The window reaches it through `GeometryBackend.generateShape(name, params, opts)`, which runs the
`generateShape` op (`docs/PROTOCOL.md`). `output: "mesh"` answers a mesh
for a preview the plugin draws itself. `output: "store"` writes the solid to the blob store and
answers `geom`, the same content hash an imported STEP file gets, and `placement` carries the
shape's origin to a point with its +Z along a direction first.

The plugin then adds an ordinary `import` feature with that `geom`. It is saved in the container,
rebuilt from the blob, and needs neither the generator nor the plugin again. `generatedBy` on the
feature (`{ plugin, spec }`) records what it was made from, for the plugin to read back; the build
ignores it. A generator's refusal reaches the person as its message.

The generator declares no feature type, so the manifest lists `shapeGenerators` beside `geometryWasm`
instead of `featureTypes` (the packager refuses geometry that declares neither), and there is nothing
for the missing-plugin warning to say about a document that uses it.

`saveTextFile` and `openTextFile` in `fundacad` are the file half such a library needs: a text file
the person picks, through the native dialog in the app and a download or an upload in a browser.

`announce(text, priority)` in `fundacad` speaks a line through the app's own live regions, polite by default and
`"assertive"` for a failure. Use it for a result that appears with no focus move, since the status line is not read.

`toast(text)` in `fundacad` shows and speaks a line, and returns its id. A plugin takes down its own toast with
`dismissToast(id)`, by the id `toast()` gave it, for example when its panel closes.

### Two plugins that need each other

The filament palette is the case that made this concrete. A palette is a list of
colors in a document, which belongs to the color capability; "what is actually
loaded in toolhead 3 right now" can only be answered by something that can reach
the machine. Neither can draw that panel alone, and neither should import the
other.

So the panel belongs to the capability that owns the data, and the printer
contributes the answer under a name the two of them agree on (`filaments`),
through the app, which stores it and hands it back without looking inside. With
the printer switched off the panel is not hidden by a check: it has no way to
learn what is loaded, so it draws nothing, which is what it should do on a
machine with no printer anyway.

### Keep it accessible

A plugin's panel is used with a keyboard, a screen reader and voice control as
well as a mouse. The base controls are one way to get much of that without
writing it again:

- Draw with the controls in `fundacad/ui` (`Button`, `IconButton`, `TextField`,
  `NumberField`, `Select`, `Checkbox`, `Switch`, `Slider`, `Segmented`) inside a
  `FieldRow`, rather than a raw `input`, `select` or `button`. They carry the
  focus ring, the keys, the disabled reason and the spoken state, and they
  follow the theme. `scripts/check-ui-controls.mjs` counts the raw ones.
- Every control needs a name. Give it `label`, or `labelledby` with the id of
  the text that names it (`FieldRow` hands its label's id to its slot). An
  `IconButton`'s `tip` is its name. A dev build warns about an unnamed control.
- Give a value its unit. `NumberField` takes `unit="mm"` or `unit="deg"`, a
  `caption` for any other unit word, or `unitless` for a count, and `Slider`
  takes `unit` and `valueText`, so a screen reader says "width, 60 mm" and not a
  bare number.
- Say what a screen reader user would otherwise miss. `announce(text, priority)`
  from `fundacad/ui` (the same one `fundacad` exports) speaks once through the
  app's own live regions: a long job that finished, a result drawn away from
  focus, a check that started failing. A `toast` is spoken as well as shown,
  unless it is `silent`, so a line it carries needs no `announce` too. A list of
  problems a person has to fix is a `role="alert"` element, spoken when it
  changes after an edit, not on first draw. Use one or the other for a problem,
  never both, or it is heard twice. A list that changes with every key is
  better as plain text with one `announce` that waits for a pause.
- A composite widget of the plugin's own, such as a grid of swatches, moves
  focus with the arrow keys and keeps one Tab stop. `useRovingFocus` from
  `fundacad/ui` is the helper the base controls use for that.
- An empty label fails validation. `contribute` refuses a menu, a menu row, a
  ribbon group, a ribbon button, a tool or a feature row whose label is empty
  or only spaces, naming the plugin and the place. The manifest refuses an
  empty name, and the settings schema an empty label.

## Where a plugin's source lives

**A plugin is a directory under `plugins/` with a `manifest.json` in it.** That
is the entire rule. Adding a plugin is adding a directory: no script, workflow
or list is edited, and a directory without a manifest is skipped rather than
packaged into something that cannot be installed.

```
plugins/
  FundaCAD.ExtraParameters/ manifest.json, README.md, main.ts, view.ts, state.ts,
                           ParametersSection.vue, SetupPanel.vue
  FundaCAD.Gamepad/        manifest.json, README.md, main.ts, gamepad.ts, state.ts,
                           GamepadSection.vue
  FundaCAD.Organic/        manifest.json, README.md, main.ts, nodeForm.ts, nodeTool.ts,
                           panel.ts, NodePanel.vue, geometry-rs/
  FundaCAD.MultiColor/     manifest.json, README.md, main.ts, palette.ts,
                           PaletteSection.vue
  FundaCAD.PrintLook/      manifest.json, README.md, main.ts, look.ts, settings.ts,
                           LayerLinesSection.vue
  FundaCAD.PrintToolbox/   manifest.json, README.md, main.ts, printForm.ts,
                           faceTool.ts, geometry-rs/
  FundaCAD.Printing/       manifest.json, README.md, main.ts, printerClient.ts,
                           native.ts, slicer.ts, printFlow.ts, printDialog.ts,
                           printStatusLine.ts, printStatus.ts, exportProject.ts,
                           state.ts, PrintStatusPill.vue, CameraPanel.vue,
                           FilamentMappingDialog.vue, FilamentMappingHost.vue,
                           geometry-rs/
  FundaCAD.Screws/         manifest.json, README.md, main.ts, catalogue.ts, spec.ts,
                           search.ts, library.ts, state.ts, insert.ts, LibraryPanel.vue,
                           FastenerPreview.vue, CustomForm.vue, catalogue/, geometry-rs/
  FundaCAD.SpaceMouse/     manifest.json, README.md, main.ts, spacemouse.ts,
                           SpaceMouseSection.vue
```

A capability's Vue components live there too, and that is the point rather than
an oddity: a settings window that only one capability opens is that
capability's, wherever the rest of the app happens to keep its components.

`plugins/` is a plugin's OWN source. `src/plugins/` is the app's side of the
arrangement: the vocabulary, the broker, the runner, the registry and the
screen. The two are not the same thing and are not in the same place.

### Ids are `Publisher.Name`

An id is a global name in a space anybody may publish into. Without a publisher
segment the first two people to write an exporter both call it `exporter`, and
the second installs over the first.

It is also a **directory name**, which is what the rest of the rule is about.
Every segment must start with an ASCII letter, so `.`, `..`, `.ssh` and
`.staging-x` cannot be spelled at all. That is not defense in depth, it is the
defense: an id is joined onto the plugins root in Rust, so `safe_id` in
`src-tauri/src/plugins/bundle.rs` is a path guard wearing the word "id", and
`ID` in `src/plugins/manifest.ts` is the same rule on this side.

Two ids differing only in case are treated as **one plugin**, by `sameId()`.
Windows and macOS would give `Someone.Tool` and `someone.tool` the same
directory and Linux would give them two, so without that rule an install
replaces somebody else's plugin on one machine and sits beside it on another.
Equal everywhere is the strict reading and the only one safe to standardize on.

### One manifest, three readers

The manifest in the directory is the only copy. Three programs read it:

| | |
| --- | --- |
| the app | `src/plugins/shipped.ts` globs `plugins/*/manifest.json` at build time |
| the packager | `scripts/build-plugins.py` reads it to decide what to zip |
| the installer | reads the packaged copy back out of the zip and checks it against what the user agreed to |

It used to be two copies: a JSON literal in `registry.ts` or `index.ts`, and the
plugin's own file for the bundle to carry. Two copies of a permission list is
two lists that can disagree, and the copy that would have taken precedence is the
one the consent screen never showed. `tests/plugins/offered.test.ts` now asserts
that the offered entry and the file on disk are the same value, with a control
that the comparison can still fail.

**A `builtin` is never packaged.** Its code is the app's own code; there is no
zip for it to arrive in and nothing that could install one. The packager skips
it, and `officialPlugins()` leaves it out, because offering to download one
would be offering a 404 behind a consent screen somebody has just answered.

The packager refuses anything else that could not work once installed: a
manifest whose `id` disagrees with the directory name, an id that is not a
usable id, an unknown kind, or a missing entry point for the kind it claims. A
bundle missing its entry point installs perfectly and then does nothing, which
is the most annoying shape a failure can have.

### Two things that broke on the way here

**A shipped plugin's TypeScript is still the app's TypeScript, and moving it out
of `src/` moved it out of the typechecker.** `tsconfig.json` included
`src/**/*.ts`, so `plugins/*/main.ts` compiled into the bundle with nobody
checking its types. It was found by putting a deliberate type error in one and
getting no output at all. `plugins/**/*.ts` is in `include` now.

**Nothing should work out where the repository root is by counting directories
up from itself.** The earlier plugin MCP server's engine link did, with two `dirname`
calls that meant "the checkout" only while the plugin sat one level down. Its
Rust successor (`crates/fundacad-mcp/src/link.rs`) walks upward until it finds a
target directory, so the directory can be renamed under it, and it finds nothing
when installed beside the app, which is exactly when the environment override
is supposed to take over.

## Where a plugin comes from

Three routes in, and they differ only in where the manifest is read from.

1. **A suggestion we ship.** The short list compiled into the build
   (`src/plugins/index.ts`). Its manifest is known before anything is fetched,
   so there is nothing to download in order to decide.
2. **A URL.** Any HTTPS URL. The only account of what the bundle wants is
   inside the bundle, so it is fetched and unpacked to be read, and only then
   described on a screen.
3. **A zip on disk.** Read the same way, through the same pipeline.

There is no index and no served catalog, and there will not be one: a
document whose only job is to be believed is a document that can lie, and the
suggestions cost nothing to carry in the build.

**Any HTTPS URL is a widening, and a deliberate one.** The check used to admit
only this repository's releases. That was never the thing making a plugin safe,
the grants it declared and the sandbox its kind runs in are, and an origin
allowlist containing only ourselves is not a permission model, it is a
distribution monopoly wearing one. What survives is the part that was always
doing the work: `allowed_bundle_url` insists on HTTPS and on an authority that
means what it reads, refusing userinfo (`https://github.com@evil.example.com/…`
resolves nowhere near GitHub), non-numeric ports, whitespace, control
characters and anything that is not a host.

HTTPS is the non-negotiable half. Over plain HTTP the bytes are whatever the
network decided they should be, and the digest check, the manifest comparison
and the extractor would all then run faithfully against an attacker's archive.
It is also what makes the origin on the consent screen worth showing: with TLS,
the host in the URL is the host that answered. **Every redirect hop is checked
too**, not just the URL that was typed, otherwise an approved host could
answer `302` to plain HTTP and the check would have secured one request out of
two.

**"Official" is a label, not a permission.** `is_official_url` answers only
whether we published it. It is decided in Rust from the URL the bytes actually
came from, stored on the record, and shown on the row. It skips no screen,
grants nothing, and a bundle claiming it in its own manifest is ignored, a
bundle claiming to be ours is precisely the one that must not be believed for
saying so.

The download happens in Rust rather than the webview. The content security
policy names the loopback engine and nothing else, and widening it so a
`fetch()` could reach an arbitrary host would open every host to every script
in the window for the sake of one download.

## Installing, step by step

**Reading first, for anything not already described.** The consent screen has to
say what a plugin asks for before it is installed, and for a bundle nobody has
seen, the only account of that is inside it. So `plugin_inspect_url` /
`plugin_inspect_file` fetch or read it, unpack it into a scratch directory, read
one file, and delete the directory again. Fetching is not running: nothing is
executed, nothing is left behind, nothing is recorded as installed, and the
extractor's refusals all apply exactly as they do on the real thing, because it
is the same function.

The digest of what was read comes back and is passed down as a pin when the
install happens. The install is a second fetch, and between the two the asset
could change; without the pin the screen would have described one bundle while
another was installed.

Then, for all three routes:

1. The screen renders the manifest's permissions, and the origin. Nothing is
   installed until it is answered.
2. Fetch over HTTPS, or read the file. A `sha256` is enforced when given, and
   the inspect step gives one. A build cannot carry the digest of an asset
   republished after it shipped, so for a suggestion installed without an
   inspect, the digest of what arrived is recorded rather than demanded.
3. Unpack into `<app data>/plugins/.staging-<id>/`. Every entry that would
   escape that directory is refused: `..`, absolute paths, drive letters,
   backslashes, symlinks, and archives over the entry-count or unpacked-size
   limits.
4. Read the bundle's own `manifest.json` and compare kind, grants and hosts
   against what the screen showed. A mismatch is refused **by name** and the
   staging directory is deleted. This is the step a local file does not get to
   skip: if picking a file bypassed it, picking a file would be the way around
   the consent screen.
5. Only then does the staging directory become `<app data>/plugins/<id>/`.

A failure at any step leaves whatever was installed before exactly as it was.

`installed.json` lives inside the plugin's own directory rather than in a
settings key, so deleting the directory really does uninstall it. A directory
with no readable record is not reported as installed: nobody has a record of
agreeing to whatever is in there.

## The screen

Preferences ▸ Plugins is driven by **what is installed**, not by what shipped.
A plugin from our releases, from a URL somebody was given, and from a zip on
disk are all the same kind of row once installed; the suggestions appear
underneath as things not installed yet, which is all they are.

The origin is shown for anything we did not publish, and only then, a label on
every row is a label nobody reads. It sits above the two permission lists rather
than below them, because it is the half of the question a person can actually
judge, and a note underneath an argument is a note read after the decision.

A row whose record will not parse is not described at all. `installedManifest`
returns null and the screen says so plainly, because a row that cannot be
described accurately must not be described reassuringly.

A plugin's settings are under its own row, behind a **Settings** disclosure,
the way an add-on's preferences sit under it. Nothing a plugin adds gets a
category of its own in the Preferences sidebar. Above the rows a search box
finds a setting in any plugin by its label, description or group, and opens
the rows that match. A changed setting has a reset arrow beside it, and
**Reset to defaults** puts back all of that plugin's. **Remove** keeps the
plugin's settings, so a reinstall finds them, unless **Remove forgets its
settings** is ticked first. In a development build every plugin that runs from
this repository without being installed has a row too, "Running from source",
so its settings have somewhere to be.

## Settings

A plugin declares what it wants to ask; the app draws it, keeps it and hands
it back. `definePluginSettings(pluginId, schema)` (from `fundacad`) returns a
handle, and the plugin contributes it:

```ts
export const settings = definePluginSettings("Me.Thing", {
  version: 1,
  props: [
    { key: "speed", type: "number", label: "Speed", default: 1, min: 0, max: 5, step: 0.1 },
    { key: "gap", type: "number", label: "Gap", unit: "length", default: 0.2, min: 0 },
    { key: "mode", type: "enum", label: "Mode", default: "a", options: [{ id: "a", label: "A" }, { id: "b", label: "B" }] },
    { key: "list", type: "data", default: [] },
  ],
  legacy: () => null,
});
contribute("Me.Thing", { settings: [{ key: "main", settings, component: MyExtraPart }] });
```

The types are `boolean`, `number` (`min`, `max`, `step`, `integer`, and a
`unit`: `length` is stored in mm and shown in the display unit, `angle` in
degrees, anything else is a suffix; the arrow keys move it by `step`, ten
steps with Shift), `enum` (options with labels), `string`,
`colour` (`#rrggbb`), `key` (a combination like `Ctrl+K`, captured by pressing
it), `file` (a path, with a Choose button in the desktop app) and `data`, a
value the plugin's own component edits that the app keeps and resets but never
draws. Every property has a `label`, an optional `description`, `group` and
`visibleWhen(values)`. A schema that does not hold together (a repeated key, a
default outside its range or not among its options, an unknown type) is
refused when it is declared, not when somebody opens Preferences.

Numbers are typed, not dragged, and read through the same grammar as every
other field, so `1 in` in a length is 25.4 mm and `abc` says why it is not a
value without storing anything. The component, if there is one, is drawn below
the declared rows, for what a schema cannot say: Navigation's key rebinding,
the 3D mouse's live axes and test cube (loaded async, so the row builds WebGL
only while it is open), Onshape's keys in the credential store.

**Storage is the app's.** One localStorage key per plugin,
`fundacad.pluginSettings.<id>`, holding `{ version, values }`. Two plugins
never share a key, and contributing a handle made for another id is refused.
That is a convention between builtin plugins, not a wall: they run in the
app's own process with its localStorage, so `definePluginSettings` trusts the
id it is given. The wall is the sandbox, where `settings_get` takes no id and
the host answers for the calling plugin. It is synchronous on purpose: plugins read their
options at module scope, before anything async has run. Secrets do not belong
here; a plugin with keys keeps them in the credential store
(`plugin_secret_*`) and draws them with its own component.

**Versions.** Raise `version` when a stored value has to be rewritten to be
read, and give `migrate(old, fromVersion)`. It runs once and the result is
written back. A value that no longer fits its property (a removed option, a
number out of range) falls back to that property's default and leaves the
others alone.

**Old keys.** `legacy()` returns whatever the plugin kept before this existed.
It is called once, only while nothing is stored under the new key, and its
result is written there. Remove with "Remove forgets its settings" ticked
leaves a marker under the key instead of deleting it, so a reinstall starts on
the defaults and does not read the old keys again. It lives in the plugin, never in the app, because
`scripts/check-no-plugin-code.mjs` fails the build if a plugin's storage key
reaches the shipped app.

**Reading and listening.** The handle has `get(key)`, `all()` (copies),
`set(key, value)` (null when stored, else the reason), `reset(key?)`,
`isDefault(key)` and `onChange(fn)`, called with the keys that changed once
per set or reset that changed any. No grant is needed for a plugin's own
settings. A sandboxed plugin, which cannot import the handle, asks the broker
for `settings_get`, answered for the calling plugin only. `openPluginSettings(id)`
opens Preferences on the plugin's row with its settings expanded; the 3D
mouse's View menu entry uses it.

What moved onto it: Navigation (preset, radial menu and its trigger; items and
keys as `data` edited by its panel), Game controller (speeds, deadzone,
inverts; buttons as `data`), 3D mouse (mode, sensitivities as a share of the
default, deadzone, cross-axis filter; axis mapping as `data`; its settings
window is gone) and the Print toolbox's bed for Bed Fit Check. The active
printer and the fastener library stay where they are, because they are state
and content rather than preferences; Texture, Organic, MultiColor and
ExtraParameters keep their options in the document and their tool panels.

## The broker: one door

Everything a plugin does to the app goes through one function, and the grant
check happens there. The value of that is not that the check is clever, it is
three lines, but that there is exactly one of it. A permission model with two
entry points has two, and the second one is the one nobody audits.

**The vocabulary is the MCP server's tool names, unchanged.** Sixteen ops:
`schema`, the five `doc_*`, the two `param_*`, the four `feature_*`, `build`,
`inspect`, `view`, `export`. That server already speaks a defined protocol over
a token-gated socket and already has a schema for each of these. A second
vocabulary here would need a translation table, and a translation table is a
place for the two halves to disagree about what `feature_move` means. There is
one vocabulary and MCP is a transport for it.

**An op names every grant it needs, not the most interesting one.** An earlier
sketch had one grant per op, which reads well and is false: `doc_open` reads a
file AND replaces the open document, `export` needs three, and the one-grant
version would have let a plugin holding only `geometry.build` call `build` and
read the open document's body sizes back out of the answer. `build`, `inspect`,
`view` and `export` all carry `document.read` for exactly that reason.

**An op that is not in the table is refused**, exactly as an unknown grant is
refused at parse. A broker that passed through what it did not recognize would
have a hole shaped like every op added after it was written.

**Nothing throws at a plugin.** A refusal is a value with a reason in it, and a
host that throws is caught and becomes one: an exception crossing out of
untrusted code into the app's stack is a plugin's bug becoming the app's crash.
`callOrThrow` is the plugin's own opt-in for code that would rather write
straight lines, and it exists because the version a plugin author writes
otherwise is `(await b.call(op)).value`, which reads `undefined` off a refusal
and fails ten lines later as a TypeError naming neither the op nor the missing
grant.

`tests/plugins/broker.test.ts` reads the op list out of `crates/fundacad-mcp/src/server.rs` rather
than restating it. Two copies of a list drift: someone adds a tool there, nobody
adds a row here, and the new tool is either unreachable or reachable without a
permission.

## Testing a plugin

A plugin is handed a broker and nothing else, so what a plugin's tests need
injected is one host, not a mock of every part of the app.

```ts
const app = testBroker({ grants: ["document.write"] });
await app.callOrThrow("feature_add", { feature: { type: "box", x: 40 } });
expect(app.host.document().features).toHaveLength(1);
```

No Tauri, no webview, no geometry process, no window.
`tests/plugins/exampleUse.test.ts` is that written out as a plugin author would
write it, run as a test so it cannot rot.

**The document ops are real.** Parameters and the timeline are plain data with
rules over them, so the double runs those rules: ids are assigned the way the
app assigns them (checked against the MCP server's own model, so the two cannot drift), a
bad edit is refused before anything is written, and a plugin that adds a feature
and reads the document back sees it.

**The four that need the kernel refuse rather than pretend.** `build`,
`inspect`, `view` and `export` need OCCT in a separate process, which a unit
test does not have. They are answered from `answers`, which the test supplies,
and the default refusal names the option to set. A canned bounding box would let
a plugin's test pass while the plugin's arithmetic was wrong, and it would pass
forever, because nothing in the test ever touched a solid.

The narrower grant set is worth using in a plugin's own tests, not just the
default: the second case every plugin should have is that it fails honestly when
it does not hold what it asked for, which is the case an author otherwise never
runs and a user eventually does, having turned something off.

## The sandbox a compute plugin runs in

A compute plugin is a Worker with one port. It has no DOM, no app, and nothing
to reach except the broker at the other end of that port. What it may ask for
there is checked against the grants recorded at INSTALL, not against anything it
says at run time: the host sends the plugin its grant list so it can plan, and
that copy is advice. A plugin editing it changes nothing.

### How a plugin's code gets into the Worker

The obvious way is a static Worker that receives the plugin's text and hands it
to the Function constructor. It works, and it would tie every compute plugin to
`'unsafe-eval'` in the policy. That grant exists here for exactly one unrelated
reason, planegcs, and `tests/security/csp.test.ts` is written to fail when
planegcs stops needing it so it gets removed. A plugin system quietly depending
on it would make that removal impossible, and nobody would find out until they
tried.

So the plugin's text is inlined into the Worker's own script instead. That
script is a blob; it imports the sandbox bootstrap from the app's own origin and
calls what the bootstrap registered:

```js
import "<the app's sandbox chunk>";
self["__fundacadStartPlugin"](async function (app) {
  // the plugin
});
```

That needs `worker-src 'self' blob:` and nothing else. `worker-src` is a
separate directive from `script-src`, which is the point of using it: a blob may
become a Worker, which has no DOM and one port, and may not become a script in
the page, which has everything.

**Measured, not assumed.** `e2e/sandbox_csp.cjs` runs this in a real browser
under the policy read from `tauri.conf.json`, with `'unsafe-eval'` stripped out
of it, and checks that the sandbox starts, has no DOM, compiles WebAssembly, and
is refused an op it did not ask for. It carries a control that removes the
`worker-src` grant and must fail.

Inlining untrusted text into a script would be alarming anywhere else and is not
here. A plugin that closes the wrapper early lands at the Worker's top level
with exactly the same nothing available to it. The boundary is the Worker.

### What the host defends against

A plugin does all of these the first time its author writes a loop wrong, so
they are conditions to survive rather than attacks to report.

| | |
| --- | --- |
| a message that is not one | dropped, never partially acted on |
| a plugin that never finishes | a deadline, after which the Worker is terminated |
| a plugin holding slow work open | a cap on ops in flight |
| a plugin that calls without pause | a cap on ops in total |
| a plugin that logs a river | lines truncated, and a cap on how many are kept |
| a plugin that speaks after `done` | ignored; the run is over once it is over |

The in-flight cap is about **concurrency, not rate**, and the difference is easy
to get wrong. An op that answers immediately never accumulates: its reply drains
before the next message is even delivered, so a plugin can make a thousand quick
calls with one outstanding throughout. What that cap bounds is many *slow* ops
held open at once.

### Where the runner is

| file | what it holds |
| --- | --- |
| `src/plugins/runner/protocol.ts` | the messages, and the parsers that refuse anything else |
| `src/plugins/runner/host.ts` | the app's end: the broker, the limits, the deadline |
| `src/plugins/runner/guest.ts` | the plugin's end: `app`, and the pending-call bookkeeping |
| `src/plugins/runner/sandbox.ts` | the module the Worker imports |
| `src/plugins/runner/spawn.ts` | the generated script, the blob, the Worker |

The host and the guest are wired to a `MessageChannel` in
`tests/plugins/sandbox.test.ts` and run in one process. That is not a stub of
the arrangement, it is the arrangement: same modules, same messages, same
serialization. What a Worker adds is isolation, which is the browser's and is
what the e2e test above is for.

**One thing a unit test could not have caught.** Vite builds `sandbox.ts` as a
worker *entry*, and an entry has no importers, so Rollup treats every export as
unreachable and drops it. The first build produced a chunk holding the op-name
array and no sandbox at all, past every test, and it would have failed at the
first line of the first plugin anybody ran. The bootstrap registers itself with
a top-level assignment now, which a bundler must keep, and
`scripts/check-sandbox-chunk.mjs` reads the built artifact and fails if it is a
husk again.

## Reaching past the window

Four ops go somewhere the webview cannot: `file_pick`, `file_read`, `file_write`
and `app_info`. They are on the **same op table**, checked by the **same
broker**, against the **same grants** as everything else, and that is the whole
design decision. The tempting shape is a second channel, a `native` object
handed to the plugin beside `app`, and a second channel is a second permission
system to keep in step with the first. There is one door.

### What a builtin plugin reaches natively

A `builtin` plugin's code runs in the window and can call the shell's commands
directly. The ones meant for it are generic, name no device and no program,
and are exactly what a third-party plugin of the same kind would get:

| command | what it does | the grant it stands behind |
| --- | --- | --- |
| `plugin_local_request` | one HTTP request to a private or link-local address, with a text, JSON or multipart body; a file part names a handle from `plugin_file_pick`, never a path; redirects are not followed, and a name is resolved and pinned before connecting | `network.local` |
| `plugin_launch` | starts the first of a list of absolute program paths that exists, with arguments and no shell | `process.spawn` |
| `plugin_system_dirs` | the home, per-user settings, per-user data and program install directories, so a plugin can build candidate paths | `process.spawn` |
| `plugin_data_read`, `plugin_data_write`, `plugin_data_path` | small files in `app data/plugin-data/<id>/`, which survives reinstalling the plugin | none |
| `plugin_data_adopt` | moves a JSON file the plugin's code kept directly under app data, from before it had a directory, into its own | none |

And in the geometry engine, an exporter a plugin's component claims
(`write-export`, docs/PLUGINS.md's component section): the engine rebuilds, meshes every body at export grade and applies the triangle
budget, then hands the meshes to the plugin's writer. The window reaches it with
`GeometryBackend.exportWith`. The printer connection's project 3MF is written
this way, and `tests/plugins/coreIndependence.test.ts` refuses any mention of a
printer or a slicer anywhere in `src/`, `src-tauri/` or the engine's `crates/`.

### A plugin never names a file

It asks. A native dialog opens, with the plugin's id and its own sentence in the
title, and if the person chooses something what comes back is a **handle**: an
opaque token, a file **name**, and a length.

```js
const picked = await app.call("file_pick", {
  purpose: "choose a profile to trace",
  extensions: ["svg"],
});
if (!picked) return "nothing chosen";          // they dismissed it
const body = await app.callOrThrow("file_read", { handle: picked.handle });
```

So "which files may this plugin read" needs no rule, no configured directory and
no sandbox root to get wrong. It is: **the ones somebody picked, this session,
for this plugin.** A plugin cannot name a file, cannot guess a handle (they are
random), and cannot use another plugin's handle, because every handle records
whose it is and the check runs on every read.

A path never crosses, not to the plugin, and not even into the window. The
handle table lives in Rust, in `src-tauri/src/plugins/handed.rs`, so the most a
plugin can learn about somebody's disk is a file name they chose to show it. A
plugin that could display `C:\Users\alice\Documents\work\part.step` has been
told the person's name and the shape of their disk in exchange for nothing it
needed.

`file_write` has no handle at all and never will: the person picks the path
every time, which is the difference between "save this file" and "may I write to
your disk".

### A dismissed dialog is an answer, not an error

`file_pick` and `file_write` return `null` when the dialog is dismissed. A
plugin that treats that as a failure will show somebody an error for having
changed their mind, so the test double takes `answers: { file_pick: null }`
precisely so that branch is reachable in a plugin's own tests. It is the one
every author forgets.

### Why `doc_open` and `doc_save` still refuse

Not because they are unfinished. Both take a **path**, which is the one thing a
plugin may not have, so they will keep refusing and their refusals name what to
do instead:

| instead of | a plugin does |
| --- | --- |
| `doc_open` | `file_pick`, then `file_read`, then `doc_set` |
| `doc_save` | `doc_get`, then `file_write` |

The alternative was to give those two ops a different meaning for a compute
plugin than they have over MCP, where the server is a process on the machine and
can open a file by naming it. One vocabulary that means two things is worse than
one vocabulary with a gap in it.

`doc_get` hands back the document as a save writes it: the geometry, its format
`version`, the versions, and the project state beside them (stress study,
environment, palette, materials, elements, body and face colors). So `doc_set`
of what `doc_get` gave loses nothing, and `doc_get` then `file_write` is a whole
save. `doc_set` is one undoable step that never changes the version history,
which belongs to the file that is open: a document sent without versions, or
with another file's, leaves them as they were, and a file brought in with
`file_read` then `doc_set` keeps its own history on disk. The same goes for the
section cut: it is the user's view, so `doc_set` ignores any `sectionView` it is
sent. The cut on screen stays as it is, or goes off when the document sent
shares no feature with the open one, as it does on Open.

### What is enforced where

| | |
| --- | --- |
| may this plugin ask at all | the broker, against the grants recorded at install |
| may the app do this yet | the host, by name, per op |
| is the desktop app under it | the host again, and it says so separately |
| whose file is this | Rust, on every read |
| does this happen at all | the person, at a native dialog, every time |

Three refusals rather than one is deliberate. "You did not ask for this", "the
app cannot do this yet" and "this is not running in the desktop app" are
different problems with different fixes, and one message that could mean any of
them is worth much less than three that cannot.

The Rust side knows nothing about `files.read` and must not learn, for the same
reason the installer next door knows nothing about `document.write`.

## The two hosts

`BrokerHost` has two implementations, and they serve the same op table.

| | |
| --- | --- |
| `src/plugins/broker/appHost.ts` | the document the window has open |
| `src/plugins/broker/testing.ts` | an in-memory app, for a plugin's own tests |

Every edit in `appHost` goes through `DocumentStore`, never around it, so a
plugin's change is one undo step, re-runs the parameter cascade, triggers the
rebuild, and is watched by the person it is happening to.

`tests/plugins/appHost.spec.ts` runs the same script of ops through both and
compares the documents that come out. That test is what makes a plugin's own
tests worth anything, and it earned its place immediately: the two disagreed
about what `param_set` replies with, because the real store validates
synchronously and commits asynchronously and so cannot hand back the evaluated
number. The double no longer promises one either.

The same test also fixed a thing this document previously got wrong. There is
more than one id scheme here: the MCP server (`crates/fundacad-mcp/src/model.rs`) names features by type
(`bx1`, `ex1`) and the app names them `f1`, `f2`, counting from what it already
has. Both are hosts for one op vocabulary and both are right. The lesson holds
either way: **read the id `feature_add` returns, never predict it.**

### Edits meant for a document the user closed

A plugin run works on the document that was open when the run started. When the
user opens, creates or discards a document while the run is still going, every
later edit of that run (`doc_set`, `doc_new`, `param_set`, `param_remove`,
`feature_add`, `feature_update`, `feature_remove`, `feature_move`) is refused
with "the document this plugin run was working on was closed, nothing was
applied", so work started for one document never lands in the next. Reads
(`doc_get`) still answer with the open document, but they do not make it the
run's own: the user picks the run's document by running the plugin. The run's
own `doc_new` is the one way it moves on, and the document it starts is then the
one it works on.

`doc_set` is also refused while an import is still being read into the open
document, since the import lands in whatever document is open when its read ends
and the one a plugin sets may be another file. The other edits are not, as they
change the document the import was started for. Try `doc_set` again once the
import has landed.

### What appHost does not serve yet

`build`, `inspect`, `view` and `export` need the geometry engine, which a plugin
cannot reach yet. `doc_open` and `doc_save` refuse permanently and for a
different reason; see above. Each refuses by name.

`file_pick`, `file_read`, `file_write` and `app_info` are served, but only when
the host was given a `NativeBridge` and a plugin id. In a browser session or a
test that passed neither, they refuse with a message naming which half is
missing rather than pretending to have opened a dialog nobody saw.

## Languages, and what runs them

A plugin's language is a compiler choice, not an architecture. There are **two
runners**, and the kind decides which.

| written in | compiles to | runs in | kind |
| --- | --- | --- | --- |
| TypeScript | JavaScript | a Worker | `compute` |
| Rust | WebAssembly | a Worker | `compute` |
| anything | a program | its own process | `process` |

WebAssembly compiles inside the sandbox, the e2e test checks it, because
`'wasm-unsafe-eval'` is inherited by the Worker and it would be unpleasant to
discover otherwise later. What is not written yet is the loader that hands a
`.wasm` its imports and calls into it, so a Rust plugin is a design with its
foundation in place rather than something that runs today.

**Rust means `wasm32`, not a native library.** A dynamic library loaded into the
app process is not a sandbox that needs tightening, it is the absence of a
boundary: it gets the whole address space and the user's full privileges. Rust
also has no stable ABI, so a plugin built against a different compiler version
can corrupt memory rather than fail to load, and a native-code loader breaks
macOS notarization and the hardened runtime. WebAssembly gives one artifact for
all three platforms instead of a per-plugin build matrix.

The size argument runs the opposite way from the obvious one. Embedding a wasm
runtime in Rust would add tens of megabytes to the installer to duplicate an
engine already in the process: the webview has a JIT'd one, and the policy in
`src-tauri/tauri.conf.json` already permits instantiating it.

**A process plugin reuses what exists.** The engine already speaks a
token-gated protocol on loopback, and its live session
(`crates/fundacad-engine/src/live.rs`) already implements the mediation a
permission model needs: one host owns the document, guests propose
replacements against a revision and cannot install one. A process plugin is a
guest. It brings its own runtime; the app ships no interpreter.

What a process does not get is a claim of containment. A process runs as the user,
and the `process` sentence on the install screen says so.

## Where the code is

| file | what it holds |
| --- | --- |
| `src/plugins/manifest.ts` | the grant vocabulary, the parser, the two lists, the promise |
| `src/plugins/broker/ops.ts` | the op vocabulary: what each needs, and why |
| `src/plugins/broker/broker.ts` | the door: check, then dispatch, and never throw at a plugin |
| `src/plugins/broker/appHost.ts` | the same door onto the document that is open |
| `src/plugins/broker/native.ts` | the four ops that reach past the window, and the bridge to Rust |
| `src/plugins/broker/testing.ts` | the app a plugin's tests are handed |
| `src/plugins/runner/*.ts` | the sandbox: protocol, host, guest, spawn |
| `src/plugins/shipped.ts` | the one glob of `plugins/*/manifest.json`, parsed |
| `src/plugins/contrib.ts` | what a plugin may add to the app, and the only way in; names no plugin |
| `src/plugins/registry.ts` | which installed plugins are switched off; names no plugin either |
| `src/plugins/settings.ts` | settings a plugin declares: the schema check, one stored key per plugin, versions and old keys |
| `src/components/overlays/PluginSettingsForm.vue` | draws a plugin's declared settings under its row |
| `src/plugins/host.ts` | `fundacad`: the whole of what a plugin may import |
| `src/plugins/hostUi.ts` | `fundacad/ui`: the four components and the four Render dock rows, kept apart so `fundacad` needs no DOM |
| `src/plugins/loader.ts` | evaluates a downloaded plugin's module against the app's own modules |
| `src/plugins/devPlugins.ts` | the plugin directories, in a DEV build only |
| `scripts/build-plugin-code.mjs` | builds one plugin directory into the module its bundle carries |
| `scripts/check-no-plugin-code.mjs` | reads the built bundle and fails if any plugin's code is in it |
| `src/plugins/activate.ts` | starting and stopping them, by dynamic import; names none of them |
| `src/plugins/index.ts` | the plugins this build offers, and the bridge to Rust |
| `src/components/overlays/PluginsSection.vue` | Preferences ▸ Plugins |
| `src-tauri/src/plugins/mod.rs` | the commands: list, inspect, install, remove |
| `src-tauri/src/plugins/bundle.rs` | the refusals, split out so they can be tested |
| `src-tauri/src/plugins/files.rs` | the dialogs and the disk |
| `src-tauri/src/plugins/handed.rs` | which files a plugin holds, split out so it can be tested |
| `src-tauri/src/plugins/localnet.rs` | a request to a device on the local network |
| `src-tauri/src/plugins/launch.rs` | starting another program, and where programs live |
| `src-tauri/src/plugins/data.rs` | a plugin's own small files |
| `plugins/<id>/manifest.json` | what it is and what it asks for; the only copy |
| `plugins/<id>/README.md` | why it asks for that |
| `plugins/<id>/main.ts` | a shipped capability's activation module: everything it contributes |
| `plugins/<id>/*.vue` | a capability's own components, mounted through `overlays` or `browserSections` |
| `plugins/<id>/geometry-rs/` | a plugin's geometry component, built into `geometry.wasm` |
| `scripts/build-plugins.py` | packaging, run by the release job |

The Rust side knows **nothing** about what a grant means, and must not learn.
It compares grant sets as opaque strings. Teaching both sides the meaning of a
grant would give them two chances to disagree about it.

## Tests

`bundle.rs` carries the refusals, `src-tauri/tests/unit/plugins/bundle.rs` the
tests of them and their controls. On Linux CI they run with everything else;
`scripts/check-plugin-guards.sh` compiles `bundle.rs` and `handed.rs` with their
tests in a crate with no Tauri in it, so they run on a Windows box without the
webview stack. It then builds a real plugin
bundle and unpacks it with the real extractor, which is the only test that
covers the packaging script and the guard together.

```sh
sh scripts/check-plugin-guards.sh
npx vitest run tests/plugins tests/security/csp.test.ts
node scripts/check-sandbox-chunk.mjs     # needs a build; runs one if there is none
node scripts/check-no-plugin-code.mjs    # reads the same build
python scripts/build-plugins.py <dir>    # builds all four bundles, needs node
node e2e/sandbox_csp.cjs                 # needs a Chromium; SC_CHROME names it
node e2e/plugin_surfaces.cjs             # needs `npx vite` on 5173 as well
```

`e2e/plugin_surfaces.cjs` is the one that starts the real app, lets the real
loader find the real plugin directories, and then switches each capability off
and on while reading the menubar and the ribbon back out of the DOM. It exists
because the async-arrival bug above was invisible to every unit test in this
repository and obvious within one run of it.

## Battle-testing this, and what it found

Surface Texture was moved out specifically to find out whether the contribution
table was real or whether it merely fitted the four capabilities it had been
written against. What the move cost, measured rather than asserted:

| | |
| --- | --- |
| new contribution points | three, then two more (`numFields`, `targets`) |
| core files that stopped naming a texture | twenty-three |
| main chunk | 4,183.29 kB -> 4,150.99 kB (932.01 -> 925.49 gzipped) |
| tests | 2,028 -> 2,118 |

The bundle got smaller, which is the arithmetic working the right way round: the
tool, its panel and its form logic left the app, and nothing was added to replace
them but three readers of a table that was already there.

**And then the move finished, because the first pass had not.** Every number
above was true and the headline was still wrong: the geometry stayed in
the engine, the `texture` variant stayed in the `Feature` union, and the value
rows and the Faces row stayed in the app's own tables. Nothing imported the
plugin, so `coreIndependence.test.ts` passed, and it was measuring the import
graph while the coupling lived in plain text. The second pass moved the schema
and the 1,992 lines of displacement into the plugin, added the geometry registry
the engine loads them through, and added the rule that would have caught it: the
core may not NAME a feature type a plugin declares. That rule is a grep, it is
cruder than the import graph, and it is the one that fails.

Where the checks are:

| | |
| --- | --- |
| `tests/plugins/contribTools.test.ts` | the three points at the table: order, collisions, and that everything goes away with the plugin |
| `tests/features/toolCapabilities.test.ts` | the rules, pure over a table the test wrote; then the merge, precedence and lifetime |
| `tests/ui/contributedIcons.test.ts` | resolution order, and that a pack the user chose is preferred over a plugin |
| `tests/ui/featureMeta.test.ts` | every type in the document format is drawn by the app or by a named plugin |
| `tests/plugins/textureTool.spec.ts` | the gesture, against a viewport and a store the test controls |
| `tests/plugins/texturePlugin.spec.ts` | the real `activate()`, then every surface asked twice: once running, once switched off |
| `tests/plugins/coreIndependence.test.ts` | nothing under `src/` statically imports the plugin |
| `e2e/texture_plugin.cjs` | all of it in a real window, ending with the plugin off and the document still building |
| `tests/viewport/streamedSelection.test.ts` | the two rules a stream adds to carrying a selection (see below) |

Two things this found that a smaller move would not have:

**`FEATURE_META` could not stay a total `Record`.** It was one, so a new feature
type with no mark was a compile error. The union is the document FORMAT, which is
a wider thing than what a build knows how to draw, and the two came apart the
moment a tool became a plugin. The check moved to `tests/ui/featureMeta.test.ts`
and got stricter on the way: every type in the union has to resolve to a mark
from the app or from a named plugin, which holds the plugins to it too.

**`fieldApplies` was a document-layer function whose entire body was one tool's
business.** It opened with `if (type !== "texture") return true;`. It is a
contribution now, and it still governs the app's own numeric rows, which is the
better arrangement, not a concession: the app owns `seed` and `angle` because a
parameter can drive them, and the plugin decides which of them a knurl reads.

### And then driving it found a bug in the application

The move above is a refactor: it says the tool can live outside `src/`, not that
the tool works. Actually using it, a browser, the real engine, eight shapes and
every pattern, twenty-eight gestures, said something else. **Ten of the
twenty-eight worked.** The rest picked a face, showed it selected, and then
refused Add with "No faces selected" over a face that was lit up on screen. Same
shape, different answer run to run, which is what "sometimes" always means.

It was not the plugin, and it was not the geometry: the same sweep straight at
the kernel displaced correctly on sixty of sixty-six shape/pattern pairs, and the
six were the harness's own bad input. It was `viewport.ts`.

**A rebuild used to reach the screen in one piece, and it does not any more.**
`setModel` was taught to carry the selection across a rebuild, capture before
the Highlighter goes, restore onto the new model, `selectionMemo.ts`. A chunked
reply reaches the screen in several installments instead, and every one of them
publishes a fresh ModelView with a fresh Highlighter. Nothing carried the
selection across those. So it was gone before the commit ran, and the commit's
own capture, reading that emptied Highlighter, correctly answered "nothing is
selected" and restored nothing. Whether a reply streams at all depends on how big
it is, which is the whole of the intermittency.

Traced rather than guessed at, by sampling the selection every 60 ms through the
gesture. The selection died mid-build, before `setModel` was called at all:

```
172ms onBuild building=true  sel=1
183ms onBuild building=true  sel=1
189ms onBuild building=true  sel=0   <- gone, and nothing had called setModel yet
213ms setModel               sel 0->0
```

**This was never a texture bug.** With no plugin loaded and no tool running, an
ordinary two-face selection was lost across an ordinary rebuild in four runs out
of four, and kept in four out of four once the stream carried it. Every
selection-driven gesture in the app was standing on this. Texture is simply the
one that could not hide it: for a fillet the selection arms a drag handle, and a
handle that flickers is a cosmetic complaint, whereas here MEMBERSHIP IS THE
SELECTION, so losing it silently is losing the gesture.

The fix is in the shared path, so it is not a plugin's:

| | |
| --- | --- |
| `viewport.ts` `streamMemo` | snapshot at `begin`, re-applied on every installment, and the commit's fallback |
| `selectionMemo.ts` `remapStreamedSelection` | a body whose chunk has not landed is not a body whose face is gone: hold the geometric fallback back rather than let it match some other body's face |
| `selectionMemo.ts` `shouldAnnounce` | a commit announces a lost selection, an installment does not, mid-stream "nothing came back" is not news, and announcing it takes the drag handle down a few milliseconds before the body lands |

Two things the plugin kept for itself, because they are about a gesture rather
than about drawing. Its rAF tick ignores the ambient selection entirely while a
rebuild is in flight, since mid-rebuild it is unknown rather than new. And a
commit pressed during a rebuild is HELD and run when the build lands, instead of
being refused, the person has finished and is waiting, and "nothing is selected"
was a lie told to them about a face they could see.

Measured the same way it was found: **twenty-eight of twenty-eight**.

And one more thing the sweep turned up, latent rather than active:
`tessellate.py` wrapped `displace_face` in a bare `except Exception: pass`. A
texture that threw was not an error, not a diagnostic and not a red timeline row,
it was a face that came out flat under a feature the timeline said was fine,
with nothing anywhere to tell that from a pattern that legitimately does nothing
there. It still falls back rather than failing the build, and now it says so.

## What comes next

1. **The geometry engine, reachable from a plugin.** `build`, `inspect`, `view`
   and `export` are the four ops still refusing for a reason that will go away.
   The file half of `export` is already answered, `doc_get` then `file_write`,
   so what is left is the kernel call itself.
2. The wasm loader in the guest, which is what makes a Rust plugin run rather
   than merely compile.
3. Somewhere to press "run". A compute plugin is installable and runnable in
   code today and has no button.
4. ~~MCP onto the broker.~~ Moot: MCP is part of the app now, not a plugin.
5. Panel plugins. Note that the policy currently forbids frames outright, and
   changing that is load-bearing for their sandbox rather than incidental.
6. OS sandboxing for process plugins, per platform.
7. **Signing.** The one that moved up the list. App-side code is loaded only
   from this project's own releases, and until there is a key that rule anchors
   on GitHub's TLS and this repository's path alone.
   `verify_plugin_signature` fails closed the moment a public key exists, so
   the remaining work is generating the pair and signing the bundles in the
   release job. Generating it has a key-custody consequence and is not a
   decision to take on somebody's behalf.
8. Revocation, once there is something to revoke.
