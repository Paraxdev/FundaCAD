# Changelog

What changed in each build, newest first. Everything under **Unreleased**
ships in the next rolling beta, and the release notes on the
[beta release](https://github.com/Paraxdev/fundacad/releases/tag/beta) are
generated from that section.

Older entries still say SindriCAD or Neocad, and are left that way on
purpose: this project began as a fork of the first, shipped for a while under
the second, and those entries describe builds that really were called that.
Rewriting them would misattribute the work and misdate the name.

Builds are versioned `0.2.<build number>` (`0.1.` before the floating shell) and every green `main` produces one, so
most entries land under Unreleased and stay there until a milestone is worth
naming. To draw that line, rename the heading to `## 0.2.NN (YYYY-MM-DD)` and
open a fresh `## Unreleased` above it. Cutting in the same commit as the last
change is tidiest, but not required: when Unreleased is empty the release job
falls back to the newest named section, so the build carrying a cut still
publishes real notes.

This file starts on 2026-08-03. For anything before that, see the
[commit history](https://github.com/MakerViking/sindricad/commits/main).

## Unreleased

### Added

- **A guided first bracket walks you from a sketch to an exported part.** Click
  Your first bracket on Home, or choose Help, Guided First Bracket, or find it
  with the command search (Ctrl+K). A bubble and a ring lead you through 14 steps:
  sketch an L, extrude it, round the inside corner, add screw holes, change the
  extrude's distance in History and export STL for your slicer. Each step moves
  on by itself once you have done what it asks, and Stop ends the guide at any
  step. The manual's Your first bracket page has the same steps in prose.

- **AI assistants can be turned off.** Preferences, AI assistants (MCP) has a
  Let AI assistants reach this window box. Off, no assistant can see or edit
  the open document, and nothing waits for one in the background. It is on
  unless you turn it off, and Reset settings leaves it as it is.

- **Ctrl+1 to Ctrl+7 pick a view, and a screen reader hears where the model is
  seen from.** Front, Back, Left, Right, Top, Bottom and Isometric (Cmd on
  macOS) go by the key's place on the digit row, so an AZERTY keyboard uses the
  same keys, and they work from a value box too. Every view is in the command
  palette and under Look in the right-click menu. After a view, an arrow key
  turn, Reset camera or a view cube click, a screen reader hears the view, or
  the nearest side with how far the view is turned and tilted, and the
  projection. On a layout whose digit key types a plus or minus, such as 6 on
  French AZERTY, Ctrl with that key still changes the interface size. Choosing a
  view no longer closes the sketch you are drawing.

- **Printability says what it found.** When a check ends, a screen reader
  hears the count, each kind, and the largest overhang with its area and face.
  A failed or cancelled check is spoken too.

- **Up and Down step the value in Extrude, Press/Pull, Fillet and Chamfer.**
  Shift steps finer, Page Up and Page Down take ten steps, and a screen reader
  hears each new value and, in the box, the size of a step. Ctrl+Z takes a
  step back like typing. A box that holds a parameter name is left as typed.

- **The Stress panel offers Perceptual, Rainbow or Greyscale colours, banded or
  smooth.** Colour map and Bands sit under the colour bar. The body and the bar
  change at once, with no new Run, and the choice is kept across studies and
  restarts.

- **Measure, Properties and Stress readouts read as label and value pairs.** A
  screen reader now hears each label with its value in the Measure panel, the
  Properties panel and the Stress key rows and details, and can list them as
  term and definition pairs.

- **Printability findings are a list you can walk.** Each finding is a button
  that names its face and its height above the bed, an overhang from where it
  starts. Tab lights the face, Enter turns the view to it.

- **Interference rows are buttons, and the result is spoken.** Tab lights a
  pair the way hovering does, a press keeps it lit, and a screen reader hears
  how many clashes and close pairs the check found. A clash row's value says
  overlap and a close pair's says apart.

- **Picked faces and edges are named.** Target editor and Mirror rows read
  like "Face 8 of Bracket", rows of one name are told apart, and each Remove
  says which row it takes away. Target editor rows take keyboard focus and
  light their geometry like a hover.

- **Stress results say where the highest values are.** Peak stress and Max
  deflection are listed with their x, y and z, and a press flies the view to
  that point.

- **The Stress colour bar labels its quarter marks.** Ticks at 25, 50 and 75
  percent carry their values, not only the two ends.

- **The manual has a Beta and a Dev version.** fundacad.dev opens the Beta
  manual, and a switch at the top of every page opens the same page in Dev.
  Help, Manual in the app opens the version that matches your build.

- **Interface size.** Preferences, Accessibility, Vision has an Interface size
  from 80 to 200 percent that makes every panel, menu and label larger or
  smaller. Ctrl+Plus, Ctrl+Minus and Ctrl+0 (Cmd on a Mac) change it from
  anywhere and say the new size, the command palette has Larger Interface,
  Smaller Interface and Reset Interface Size, and the size is kept across a
  restart. The page no longer refuses browser zoom either.

- **Every control fits at a large size or in a small window.** The tool rail
  and the view controls on the right scroll when they do not fit, an arrow at
  either end pages through what is out of sight, and Tab scrolls each control
  into view. A title bar too narrow for the document name and the Model and
  Render switch moves them to the top of the File menu. At 200 percent in the
  smallest window every control can still be reached.

- **Comfortable text.** Preferences, Accessibility, Vision has a Comfortable
  text box that spaces lines, letters and words further apart. Buttons, tabs
  and labels grow or wrap to fit the wider text instead of cutting it short.

- **Viewport labels.** Beside it, Small, Medium, Large or Extra large sizes the
  sketch dimensions, constraint marks, plane names and the view cube, on their
  own or on top of the Interface size. Medium is the default.

- **G3 fillets.** The fillet box has a third continuity icon, G3, on key 3. It
  eases into the faces with no jump in curvature and none in how fast the
  curvature changes either. G2 and G3 now need both faces flat across the edge,
  so they are greyed out on an edge that runs along a curved face, and a
  document saved with a G2 fillet on such an edge no longer builds. Opening that
  fillet turns it back to G1 and says why, and Enter saves it.
- **Stress results open with a plain verdict.** The first line says whether the
  part holds and with how much margin, or where it is likely to fail, and a pin
  marks the weakest spot on the part. A line under it says how far it bends and
  how much larger it is drawn. When the weakest spot is a sharp inside corner or
  the edge of a support, the verdict says it is a rough reading.

- **The stress preview bends smoothly.** The coloured part is drawn from a finer
  copy of the analysed surface, so curved faces and the bend look smooth and the
  colours blend instead of jumping. Sharp edges and flat faces stay as they are,
  and every number and reading still comes from the analysis itself.

- **Stress results play and pause the bend.** A Play button right under the
  result swings the part between still and bent, and Pause holds it where it is,
  so you can stop on any pose without leaving the tool. Going back to Set up or
  turning the colours off pauses it too.

- **The Stress panel has Set up and Results tabs.** Set up holds the body,
  supports, loads, own weight and material, with Run in a bar at the bottom and
  Cancel only while it runs. Results opens by itself when a Run finishes and
  shows the safety factor, peak stress and deflection, with the rest under
  Details. When the model or the setup changes after a Run, Results says so and
  offers Run again. Closing the panel keeps the last result, so opening it again
  shows the colours and readings without another Run. The panel wears the app's
  own selects, switches and buttons, its buttons say what they do (Click on body,
  Use selected faces), directions read Down, Up, Left and so on, and the hint
  says Ready once the setup can run.

- **Mirror asks for what to mirror and the line or plane in a panel.** In a
  sketch and on the model, Mirror opens a small panel with two fields, Objects
  and Mirror line (Mirror plane on the model). The icon beside a field makes it
  the one your clicks fill, and Objects moves on to the line or plane by itself.
  What you selected before starting is already in Objects. A preview shows the
  result, Enter or the check applies it as one undo step, and Esc cancels. On
  the model the plane can be an origin plane, a datum plane or a flat face; a
  flat face adds a Mirror plane datum that follows it. Selected bodies offer
  Mirror in the selection toolbar.

- **The section is saved with the document.** A cut that is on is saved in the
  file and is back when you open it. New and Open no longer carry a cut over
  from the document before, undo leaves the cut alone, and an older version
  keeps the cut in the file when it saves.

- **Clicks and hovers reach only what a section keeps.** With a cut on, a
  click to select, hovering, measuring, fillet edge picks and face picks skip
  the cut half, and a selected body's glow stops at the cut. A click on the
  hatched cut surface selects its body and never a face hidden behind it. Box
  select still takes both halves.

- **Filament materials get sheen, anisotropy, flakes and scatter.** A material's
  Advanced section in the Render workspace has Sheen for a soft velvet rim,
  Anisotropy for highlights that streak along the layer lines, Flakes and Flake
  size for glitter, and Scatter for a milky see-through finish. A glowing
  material can turn Lights other parts off, it still glows and blooms but lights
  nothing around it. Realtime draws sheen, anisotropy and scatter on capable
  machines; flakes are stored and drawn by a later update. A build older than the
  one that keeps unknown material fields drops these fields when it saves the file.

- **Saving keeps the geometry a newer feature refers to.** A feature this version
  does not know can name stored geometry in any field, and the app and MCP
  `doc_save` now write that geometry into the file instead of leaving it out.

- **A .fundab keeps the parts a newer version added.** Sections of a kind this
  version does not read are kept on open and written back when the file is saved
  as .fundab again.

- **MCP `doc_open` says when a file is from a newer version**, with a `note:`
  line naming the feature types this build does not know, the same facts the
  app's open notice gives. An older file with a feature type the app renames on
  open is told apart, with a note to open and save it in the app first.

- **Opening a file from a newer version says what it leaves out.** One notice
  names the features this version does not know, says they are kept and saved
  with the file, and that bodies after them may differ. It replaces the old
  warning that unknown data may be lost, which is no longer true.

- **Saving keeps what a newer version wrote.** Top level data, element fields
  and a stress study, environment or saved versions this version cannot read
  are written back unchanged, so opening a newer file here and saving it does
  not take anything away from the newer version.

- **History greys a feature this version does not know.** It keeps its place,
  shows its type name, and says it is not included but kept and saved with the
  file. Its values cannot be edited here, so it stays as the newer version wrote
  it.

- **A feature this version does not know no longer fails the build.** A file
  from a newer FundaCAD can hold a feature type this build has never heard of.
  It is now left out of the build and listed as skipped instead of raised as a
  failure, and the features after it build on what exists. MCP `build` names it
  as `SKIPPED`.

- **Home.** The app starts on Home, a screen over the viewport with your recent
  documents as cards, Blank to start a new document and Open… to find one on
  disk. Escape or the close button goes back to the document, File > Home and
  the home button in the title bar bring it back, and Show Home on startup
  turns it off. A card says when the document was last edited. A document that
  was moved or deleted stays on the list marked Not found until you remove it,
  from its card or its right click menu, and the list keeps 50 documents.
  Search by name or folder (Ctrl+F) and sort by last opened, last edited or
  name.
- **Templates.** Home starts a new document from a built-in template: a
  plate with four holes sized by parameters, and the wall bracket and pinned
  lever with their stress studies ready to run. The document starts untitled,
  so Save asks where to keep it.
- **Previews on Home.** A card shows a picture of the model, taken from the
  front right corner when you save, or the first time you open a document that
  has none. The pictures are kept on this computer and load as the cards scroll
  into view, so a list of hundreds of documents stays quick. A document changed
  by another program shows a plain card until you open it again.
- **Project folders on Home.** Add folder puts a folder of your own under
  Folders, and its view lists the documents in it and in its subfolders, four
  levels deep, sorted by last edited or name. Blank or a template started from
  a folder view saves into that folder by default. Remove from Home, on the
  folder's right click menu, takes it off Home and leaves it on disk.
- **Versions on Home.** Versions on a card lists the document's branches and
  saved versions without opening it. Open on a branch opens the document on
  that branch, Restore opens it at a version as one step Ctrl+Z undoes, and
  Open copy does the same as a new untitled document, so the file stays as it
  is. For the open document the list includes versions not saved to the file
  yet.
- **Mechanisms.** A `mechanism` feature joins bodies with revolute, slider and
  rigid joints, closed loops included, and poses them all at once: the ground
  stays put, one joint is driven to an `angle` or `offset`, and every other
  part follows, so a four bar or a slider-crank moves as one piece instead of a
  move feature per part fed angles worked out by hand. The linkage stays on the
  branch it was modelled on, a value it cannot reach fails the build naming the
  joint that stays apart and by how much, and motions the joints leave free are
  reported. Joints and mechanisms take a new `axis` connector, the line of a
  pin, hole, circle or straight edge, so a pin and its hole line up directly.
- **Stress analysis.** The engine can now tell how a part bends and where it is
  most stressed under load: fix some of its faces, push on others with a force
  or a pressure, pick a material (PLA, PETG, ABS, ASA, nylon, PC, aluminium,
  steel or your own), and the `stress` op answers with the peak von Mises
  stress and where it is, the largest deflection, the safety factor against
  yield and a stress colour map of the surface. It fills the part with
  quadratic tetrahedra and solves a linear static analysis written in Rust, on
  a copy of the body, so the model is never changed, and it says plainly when
  the answer needs care: a deflection too large for a linear analysis, a peak
  at a sharp inside corner or where a fixture ends, too few elements through a
  thin wall, and printed parts being weaker across their layers. An assistant
  runs the same analysis through the MCP `stress` tool, which answers with a
  short report and a picture of the part coloured from blue to red by stress.
  In the app, Inspect, Analyze, Stress opens a panel that takes the fixed and
  loaded faces from the selection and paints the part by stress, with a legend.
- **Pins, sliders and gravity in stress analysis.** A support can now be
  fixed, pinned or a slider. A pin holds a hole or a shaft and lets it turn
  about its axis, a slider holds a face only along its normal so the part can
  slide along it, and gravity adds the part's own weight from the material's
  density. A part that can still move is refused with the motion it has left,
  such as a turn about the pin, and the reply gives the reaction at each
  support. The MCP `stress` tool takes the same supports and gravity.
- **Hands-on stress tools.** The Stress panel saves its setup with the
  document, so a part reopens ready to run. Each force draws an arrow in the
  view whose tip you drag to set its direction and size, pressures and gravity
  draw arrows too, and supports are tinted by kind with a pin's axis drawn.
  After a run, a slider bends the part by its deflection, exaggerated or at
  true scale and animated if you like, and Probe reads the stress and the
  deflection under the cursor and pins readouts to the part.
- **Stress samples.** `examples/stress` has a wall bracket and a lever on a
  pin, each with its supports, loads and material set up, to open and run.
- **Stress loads and supports placed with a click.** A load on part of a face,
  the crook of a hook or the seat of a screw, used to need that face cut first
  so there was a face to select. Now Place on a load's or a support's row arms
  it, and a click on the body puts a spot there, drawn as an orb: the load or
  the hold acts on the body's surface inside it. Drag the orb's rim, or type
  the radius, to size it, and Shift click to place several. A spot stays on
  the side of a thin wall it was put on. Whole faces still go in from a
  selection, and one row can have both. Over MCP, `stress` takes the same
  thing as `spots`, each a point and a radius.
- **The bodies a cut or join acts on, in its properties.** An extrude, revolve,
  sweep, loft, thicken or press/pull that joins, cuts or intersects now shows
  a Bodies acted on row. Empty, it acts on every shown body it reaches, as
  before. Naming the bodies there keeps it on them whether or not they are
  shown, which is what the engine's refusal about a hidden body asks for.
- **Merging overlapping sketch shapes over MCP.** The new `sketch_merge` tool
  replaces closed shapes of a sketch that overlap or touch, rectangles,
  circles, polygons, slots and loops of lines and arcs, with the outline of
  their union. Where two overlapping rectangles made three areas that each
  needed a `regions` point, the sketch has one, and the reply gives a point
  inside it. Constraints on the merged shapes are dropped, and shapes sized by
  parameters are merged only when asked to, since the outline is fixed numbers.
- **Sketch shortcuts over MCP.** A sketch may give an outline as a `polyline`,
  a list of points that can close on itself, and a rectangle by two opposite
  corners. They are stored as the lines and centred rectangle the app already
  draws, so a ten sided outline is one entity to write instead of ten lines
  whose ends must match by hand. New entities are now checked when a sketch is
  added or its entities updated: an unknown type, a missing or unread field, or
  an id used twice is refused with what it should be.
- **A 3D-printability check, in the app and over MCP.** The new `printability` tool looks at
  the built parts the way a slicer would and lists what will go wrong on an FDM
  printer: faces that lean out past the overhang angle, walls thinner than two
  nozzle widths, floors thinner than two layers, gaps narrow enough to fuse,
  flat ceilings bridged further than the printer can, and shells that are not
  closed solids. Each finding names its face and ends in a `view` focus. Nozzle,
  layer, angle and limits can be set, and `layFlat` checks the parts the way
  `export` would lay them on the bed. In the app, Printability in the 3D
  Printing Toolbox's PRINT group runs the same check on the selected bodies, or
  on all of them, lists what it found by body and colours the faces by kind;
  clicking a line turns the view to it.
- **Section properties over MCP.** The new `section` tool cuts the built
  bodies with a plane, across X, Y or Z or at any angle, and gives each body's
  outline as closed loops with its area, centroid, second moments of area,
  section modulus and polar moment, which is what a quick beam or spring check
  needs.
- **Check a mechanism for clashes over MCP.** The new `interference` tool
  reports which bodies overlap, by how much and where, and which pairs come
  closer than a clearance, without changing the document. Its `sweep` steps a
  parameter (`{param: "press", from: 0, to: 12, steps: 13}`) and gives the
  clashes and the smallest gap at every step. Checking a fit used to mean an
  intersect feature, which replaced its target body when the parts did overlap
  and failed the build when they did not.
- **Many edits in one MCP call, and shorter replies.** `edit` applies a list of
  feature and parameter changes all or nothing and can build once at the end.
  Edits no longer print the whole timeline, `feature_update` names the fields it
  changed instead of echoing the feature, and `build` lists only the bodies that
  changed since the last build (`full: true` lists them all).
- **A feature's name names its bodies.** Give a box, an extrude or any other
  feature that makes a body a `name` and the body is called that in the build,
  the part list and the STEP file, instead of "Cylinder" or "Box copy".
- **Export a file per part, laid flat.** MCP `export` takes `separate` (one file
  per body, named after it), `body` (one body) and `layFlat` (each part turned
  onto its largest flat face, or a face you pick, and set side by side on the
  bed).

- **A Flatpak for Linux.** The beta release now carries
  `FundaCAD_<version>_x86_64.flatpak`, repackaged from the `.deb` on the GNOME
  runtime, which brings its own WebKitGTK and GTK. It runs where the AppImage
  cannot find them, NixOS, rpm-ostree systems and SteamOS included. It does
  not update itself; install the new file over it.

- **Press/pull can move the end of a hole along the hole.** Picking the cone,
  cap or floor at the end of a hole offers "Along axis" beside the value, and
  a round end starts on it: the hole gets deeper or shallower and its end keeps
  its shape, where pushing along the normal widened a drilled channel's cone
  until it broke out of a thin wall. Any face whose neighbours are all walls
  along one line qualifies, a cylinder parallel to it or a flat wall containing
  it; anything else is refused with a clear error. The feature stores
  `direction: "axis"`, so documents saved before build along the normal as
  they always did.
- **Datum planes tilt and spin, and stay parametric.** Creating a datum plane
  now shows an offset arrow and a slim ring for each tilt and the spin at the
  plane's pivot, snapping in 5° steps (Shift 1°, Alt free), with every value
  typeable. Double-click a datum plane to bring the same handles back. The
  plane stores `tiltX`, `tiltY`, `spin`, `shiftX` and `shiftY` relative to its
  reference, and a plane made on another datum plane follows it (`planeId`),
  so moving the parent or changing a parameter bound to a tilt moves the plane
  and the sketches and bodies built on it. Move on a selected datum plane
  writes the same relative fields.
- **One ring look for every rotation handle.** The datum plane's rings and the
  Move gizmo's rings are thin and faint until the cursor is on one; that ring
  lights and thickens and the others step back, so three rings read as one
  ball rather than a tangle. The grab band is as wide as before.
- **Aim the key light in Render.** Environment, Key light, Aim puts a sun on a
  stalk over the model; drag it to swing the light that casts the shadows, in
  5° steps (Shift 1°, Alt free), or type the azimuth and elevation. Reset puts
  it back over the right shoulder.
- **A plugin's tools fold under its own heading in the selection rail.** Pick a
  face and the app's own verbs (Fillet, Press/Pull, Shell, …) stay flat at the
  top, while a plugin's tools sit under a collapsible section named after the
  plugin, "3D Printing Toolbox", "Surface Texture", so a busy selection reads as
  the app's tools plus a labelled subset per plugin rather than one long mixed
  list.

- **History clicks: single to inspect, double to edit.** A single click on a
  history step now only selects it, opening its values and lighting the datum it
  made, without moving the model. A double-click edits it: the rollback marker
  drops onto that step (the steps after it roll away, so the timeline reads the
  same as the view), its own inputs come on screen, and finishing or Escape
  springs the marker back to the tip. The saved marker is left untouched
  throughout, so a save mid-edit still records the latest. This replaces the
  older behaviour where a single click quietly opened the editor and a
  double-click scrubbed the view. A history click, the transport buttons and the
  marker drag are all inert while an edit or sketch is in progress, so nothing
  gets swapped out from under a running tool.

- **The geometry Edit button carries a pencil.** The "Edit" on a feature's
  Edges / Faces / Bodies row (the one that opens the affected-geometry editor)
  now reads as an edit affordance rather than a bare word.

- **The selection editor (what a feature is applied to) is docked bottom-left.**
  The list of a feature's affected edges, faces or bodies now sits under the
  Items browser at the same width, beside the tool rail, where the fillet edge
  list also lives, rather than floating over the model. It scrolls when long,
  and clicking a row pins the highlight on the geometry it names (hover still
  lights it too).

- **A member list for the Fillet and Chamfer tools.** While sizing a blend, a
  panel lists every edge in it with a button to drop each one and an "Add edge"
  affordance, which is easier than hunting orange lines in the view when a blend
  has many edges. It also surfaces the unresolved members, saved edges the
  current geometry no longer draws, that were previously invisible, so a blend
  carrying a stale reference can be cleaned up.

- **Offset Plane starts from a selected face.** With a planar face selected,
  the Offset Plane tool skips the pick step and offsets from that face directly,
  keeping the face as the datum's reference so the plane follows it, the same
  shortcut sketching on a selected face already takes.

- **Two more built-in themes: Dracula and Solarized Light**, sitting in the
  theme picker next to FundaCAD Noir with no upload needed. Dracula is dark,
  Solarized Light is the app's first built-in light theme, both drawn from
  their well-known canonical palettes.

- **A Colour-Blind Safe built-in theme** that stays readable for every kind of
  colour blindness. Its four signal colours (a violet accent, a teal ok, an
  amber warn and a red error) were simulation-checked so no two collapse under
  protanopia, deuteranopia or tritanopia, and their lightness also steps apart
  so ok, warn and error still separate under monochromacy, where hue carries
  nothing. The accent is violet rather than a second blue, which would have
  merged with the teal ok for a tritanope, and ok leans teal rather than pure
  green so it keeps a blue axis under red-green blindness. Surfaces are
  near-neutral so those signals are what the eye lands on.

- **Three Noir tints: Noir Blue, Noir Red and Noir Orange**, the built-in
  theme's same dark shell with only the accent swapped, for anyone who wants
  FundaCAD Noir's look without its mint-green (or Dracula's purple).

- The Funda Engine begins: a root Cargo workspace and a `fundacad-geom` crate
  that links OpenCASCADE 7.8.1 statically through the vendored bindings and
  runs real kernel tests (volume, boolean cut, per-face tessellation in the
  protocol v2 body payload shape). Nothing shipped changes yet: the sidecar is
  still the engine. The plan, the decision record and the per-module list
  are in `docs/ENGINE.md`, including the `alpha` rolling
  release that will carry the Funda Engine with a work-in-progress warning.

- **A second rolling release, `alpha`, for the Funda Engine.** It is
  built with the engine compiled into the app, carries no sidecar runtime at
  all, and opens its notes with a warning that it is a work in progress and not
  for real work: unported features fail in a rebuild with the skipped-feature
  banner, and plugin geometry does not run yet. Files it saves are ordinary
  `.funda` documents that open in the beta. It updates only from its own feed,
  so a beta install is never offered one of these builds and the beta stays the
  complete app. Nothing is published from it until the first green run.

- **FundaCAD 1.0.0 alpha: the Funda Engine is `main` now and releases as the
  rolling `alpha`** (it was `prealpha-rust`, versioned 0.3). The new engine
  is the major upgrade, so the app is 1.0.0 and each alpha build is
  `1.0.<build number>`. The sidecar moved to the `legacy` branch, which
  keeps publishing the rolling beta, built from the `legacy` branch (0.2), and
  its update feed, so beta installs carry on as before and are never offered a
  1.0 build. Alpha because the Funda Engine is less tested than the beta; its
  notes ask for a report of anything that builds differently. Files open in
  both.

- **MCP is part of the app.** The MCP server an AI assistant drives FundaCAD
  through is no longer a plugin to install: it ships beside the app as
  `fundacad-mcp`, and Preferences has an AI assistants (MCP) section with the
  live document setting, who is connected right now, and the setup to paste
  into Claude Code, Claude Desktop or any other MCP host, with a Copy button.
  An install that still has the old MCP server plugin has it removed on first
  start, with a note saying where the new settings are.

- **Plugin geometry runs on the Funda Engine as sandboxed WebAssembly.** The
  3D Printing Toolbox, Screws, Printing and Texture plugins each ship a
  component beside their sidecar half, and each matches it on its own test
  corpus, down to the textured mesh triangle by triangle. A component has no
  file, network or environment access beyond what its manifest grants, a
  memory cap and the same time budgets the beta used.

- **The 1.0 alpha carries no sidecar at all.** The previous engine, its
  bundled runtime and the sidecar half of every plugin are gone from `main`;
  the Funda Engine is the only engine, and plugin bundles carry only their
  WebAssembly component. The engine's answers are still checked against the
  sidecar's, frozen on every corpus it was compared on. The sidecar
  continues on the `legacy` branch, which keeps publishing the beta. A plugin
  the alpha installs has no sidecar half, so on a machine running both, the
  beta builds that plugin's features again once it reinstalls its own copy.

- **Saving a document with an imported part works in the alpha.** The Funda
  Engine kept imported geometry in a directory of its own choosing rather than
  the app's, so saving a document with an import stopped with "could not be
  found in local storage". It is told the app's directory now, as the beta's
  sidecar always did.

### Added

- **A Hole tool.** Click a flat face to drill a hole there, click more spots to add holes and click a hole to take it away. Type a size like M3 or a plain diameter, and a depth or "through". The switch in the box steps through simple, counterbore, countersink and heat-set insert. Sizes follow ISO clearance holes (close, normal or loose fit) or tap drills from M2 to M10, counterbores fit socket head screws and countersinks 90 degree flat heads, and the insert preset sizes a bore with a small lead-in for M2 to M5 brass inserts. Every dimension is a row under the feature afterwards, parameters can drive them, and double-clicking the hole reopens it to move, add or remove positions. An optional 118 degree drill point and a Tapped label are there too.

- **Pick several materials and delete them together.** In the Render workspace's material list Ctrl and Shift click pick several, and a right-click offers Delete and Remove from the model, which takes a material off every body and face wearing it while keeping it in the library. The Delete key works on the picked materials too, and deleting one the model is wearing asks first.

- **Unsaved changes show a star, and closing asks about them.** The window title and the name in the title bar read `bracket.funda*` while there are changes that are not saved. Closing the window then asks whether to save, not save, or stay; a Save As that is cancelled keeps the window open rather than losing the work.

- **Reset camera**, a button beside Views and Shift+Home, puts the view back where a fresh window opens: level, looking in from the front right corner and framed on the model. New does the same, looking at the origin.

- **Click a body, then click it again for a face.** The first click on a body selects the whole body and raises the move gizmo; a click on the body you already have selects the face or edge under the cursor, and further clicks on that body keep picking faces. Clicking another body takes that body whole. Resting on a body for a moment highlights the face under the pointer instead, and a click takes whatever is highlighted; how long that moment is sits in Preferences, Accessibility, Hover delay. This is the new default, called Body, then face, beside Faces and Bodies in the selection menu, and 3 on the keyboard.

- **Clicking a folder in the item tree selects everything in it**, its subfolders and their bodies included. Ctrl or Shift adds the folder to the selection, or takes it out again when all of it was already in. The caret opens and closes a folder, and so does a double-click.

- **Turning with the move gizmo shows a dial.** While a ring is held, a dashed circle in the ring's plane carries a tick every step, the swept angle is shaded, and a badge at its leading edge reads the angle. A turn now goes in 15 degree steps, 1 with Shift, and one drag can go past half a turn.

- **Two document formats, picked by the extension.** `.funda` is readable JSON again, something you can open in an editor, diff and keep in version control, with any imported geometry carried in one `geometry` block at the end. `.fundab` is the compact binary file with error correction, the way `.bgcode` sits beside `.gcode`. Save As offers both. Opening reads the format from the file itself, so every document saved so far still opens, including binary files named `.funda` by the release before this one; saving one of those writes JSON unless you Save As `.fundab`.

- **An imported file's own colours become materials.** A STEP assembly that was coloured in the CAD system it came from arrives coloured here: each colour becomes a material, named for the colour when the file gives it no name, and the parts wear it. A colour close to something already in the library reuses that material rather than adding a near-identical row, so importing two revisions of an assembly does not leave you with two libraries of similar greys. A subassembly's colour applies to the parts inside it, which is how assemblies are usually coloured; a part the file left alone is left alone here too. The colours were always read, carried in the import, and then dropped on the floor, so a fully coloured assembly used to open as a few thousand identical grey bodies.

- **Materials, and a library to keep them in.** Edit ▸ Materials, or the command palette, opens the library: ten starter materials, an editor for colour, metalness, roughness and opacity, and Apply to whatever bodies are selected. A body also has Material on its right-click menu, in the tree and on the model, and it acts on the whole selection when the body you clicked is part of one. The library is a plain JSON file you can export, hand to somebody, and import again: importing merges by id, so bringing in an edited export updates what you already had instead of unassigning every body wearing something the incoming file happens not to contain. Materials are appearance only, nothing here is sent to the modelling engine and nothing about the geometry changes.

- **Viewport lighting, reflections and background are settings now**, in Preferences. Reflections default to a studio environment, which is what makes a metal look like metal: a physically-based metal is almost entirely reflection, so with nothing to reflect it renders nearly black. Flat is still there and is the clearer way to read a shape. Background can follow the theme or sit on a fixed dark, mid grey or light ground, which is what you want when comparing two finishes. Brightness moves the lights and the reflections together so the two cannot drift apart.

- **Bodies can be filed into folders of your own.** Right-click Bodies and pick New element, or right-click a body (in the tree or in the model) and use Move to, and drag rows into a folder once it exists. Elements nest, they carry the visibility toggle for everything inside them, and a body that is in none of them sits at the top level exactly as it always has. This is aimed at a large import: a file that arrives as three thousand bodies is one list nobody can read, and the structure the file itself carried, where it carried any, is somebody else's idea of how the thing is organised rather than yours. Selecting several bodies and choosing New element files all of them at once, which is the whole gesture for pulling a subassembly out of an import worth sorting. Deleting an element never deletes what was in it: its contents move up to where the folder was. None of this is geometry. Nothing here is sent to the modelling engine, and a document with every element deleted rebuilds byte for byte the same as one that never had any, because sorting a model must not be able to change it.

- **An assistant connected over MCP can read a geometry file in.** A new `doc_import` tool takes a STEP, STL, 3MF, OBJ, BREP or GLB file and puts it in the timeline as a body, so asking one to design a bracket that fits a part now starts with the part rather than with a description of it. Once imported it is ordinary geometry: it can be measured, cut, filleted and modelled against, and `inspect` gives the selectors for its faces and edges. Importing was the one thing the app could do that an assistant could not, since an import feature refers to its geometry by content hash and only the import itself can put the geometry where that hash resolves. The file does not have to be sitting on this computer: an assistant that is holding the file rather than a path to it, an upload, or something in its own sandbox, can send the file itself with the call, and a text format like STEP can go as it is. A host that hands its model a file does not always hand it a path, and asking for one it does not have was enough to stop an import that was otherwise ready to go. It can also send the file compressed, and in pieces. Both matter for a part of any real size: a STEP file is text and gzips to about a tenth, and pieces lift the limit from what fits in one message to as many as it takes, so a part that arrived as an upload is now importable rather than merely nearly. Nothing reaches the document until the last piece does, so a half-sent file never appears in the window as an edit. And when a file is too big even for that, the tool says what to do instead, in the refusal itself: ask for its path on this computer, or open it here with File, Import Mesh, which puts it in the document for the assistant to measure. That last part is the one that matters most. An assistant that decides a reference part cannot be sent does not stop, it models against a simplified stand-in it invented, and the result is wrong in the one way nothing afterwards catches, because every measurement it takes agrees with every other one.

- **A bug report now carries what the renderer actually did.** The report the bug button copies has a new section listing the last stretch of the pipeline that turns a rebuild into what you see: what the geometry engine sent, which bodies were rebuilt and which were reused untouched, when the app and the engine lost sync, and the result of the check that the scene holds exactly the model. Anything that fails that check is kept for the whole session rather than scrolling away, because the gap between something looking wrong and somebody deciding to report it is usually however long they spend trying to work around it first.

- **Extrude can now go both ways at once.** Press the Symmetric button in the depth box, or **Alt+S**, while you are setting the depth, or turn Symmetric on in the feature's values afterwards, and the profile is swept the same distance out of each side of its plane. This is what a sketch made on a datum plane inside a part needs: there is material on both sides of that plane, so a one-directional extrude has to guess which side you meant, and a cut that guesses wrong either misses the body or hollows out its middle. The depth you type is the distance to each side, so the result is twice that long and centred on the sketch.

- **A texture's heightmap can be changed after the fact.** Choosing Heightmap in a committed texture's values now offers the image as well, with the same file picker the tool panel has. Before, that dropdown could switch the pattern to the one that reads a picture and then give you nowhere to name one, so the only way to a different image was to delete the texture and make it again.

- **The printer connection, the 3D mouse and multi-material are now capabilities you can turn off**, in Preferences under Plugins. Off is not a hidden menu: their code is never loaded, their menu and ribbon entries are gone, and the 3D-mouse reader never opens the device, so nothing else on the machine has to compete with FundaCAD for it. Each one says what it uses in the same words a downloaded plugin does, and says plainly that it is part of the app rather than something held at arm's length. The printer connection and the 3D mouse stay on unless you turn them off; multi-material stays off, as before, and the setting you already had is carried over.

- **Plugins can now come from anywhere, not only from us.** Paste a link, or pick a zip you already have. Either way it is read and described first: what it will be able to do, what it will not, and where it came from, all before anything is installed. Reading is not installing, and nothing is written until you say so. A plugin from somewhere else gets exactly the same permission screen ours get and exactly the same limits, because where something came from was never what decided what it could do.

- **Plugins: optional parts of the app you download when you want them, and not before.** Preferences has a Plugins section. Each one says up front what it will be able to reach, and the screen shows two lists: what it asked for, and what it did not. Nothing is downloaded until that screen is answered, and a bundle that arrives asking for more than the screen showed is refused and deleted rather than installed. Downloads come from this project's own releases and nowhere else. A plugin that runs as its own program says so on the same screen, because the permissions describe what it can reach through the app, not a cage around it.

- **The MCP server is the first plugin**, so an assistant can drive the app without a copy of the source. Installing it produces the settings block to paste into the assistant, pointing at the sidecar's runtime the app already installed. Nothing changes for anyone running it from a checkout.

- **An AI assistant can now work on the document you have open, instead of on a copy.** Connected through MCP, its edits appear in the window as it makes them, each one a single undo, and a badge next to the document name says who is connected and what they last did. Before this, an assistant started a geometry engine of its own and handed its work back as a file you had to open, so nothing it did was visible while it did it. Preferences has an Assistants section with three settings: don't share, share read-only, or share and allow edits. It can only ever *offer* an edit, the window decides whether to take it, and refuses one written against a model that has since changed, so an assistant cannot overwrite what you did while it was thinking.

### Changed

- **Stress colours rise from dark to light.** The new Perceptual colour map is
  the default, so the colours can be ranked by brightness alone and read with
  red and green colour blindness. Rainbow is still under Colour map.

- **The Flatpak no longer reaches your whole home folder.** It reaches the
  FundaCAD folder in Documents, which it makes when it starts, and the files you
  pick in its file chooser. An AI assistant works in that folder too. For any
  other file FundaCAD opens the file chooser with the assistant's request in its
  title, and Cancel refuses it. With no window open, or Live document set to Do
  not share, the assistant can only use the FundaCAD folder.

- **On Linux the AppImage and the Flatpak open as native Wayland windows.** They
  no longer go through XWayland, and still use X11 where the session has no
  Wayland. The Flatpak no longer asks for every device, only game controllers
  and the spacenavd socket for a 3D mouse. If the window opens blank or closes
  at start on Wayland, safe mode opens the AppImage and the `.deb` through X11.
  To stay on X11, put `GDK_BACKEND=x11` in front of the AppImage command, or
  run `flatpak override --user --nosocket=wayland dev.fundacad.app` once.

- **No text is smaller than 11 px.** Labels, counts and badge digits that were
  9 or 10 px are 11 px now, and the error under a field or a dimension is 12 px.
  Every text size follows the Interface size.

- **Sketch Mirror applies on Enter, not on the line click.** Pick the line,
  check the preview, then press Enter or the check.

- **Confirming a section keeps the cut on.** Enter, the check and Esc end
  editing a section and leave the cut on, where Esc and the cross used to remove
  it. The handle and the offset box go away, F is Fillet again, and orbit,
  select, measure and other tools work with the cut on. A Section on chip at the
  top of the view has Edit to bring the handle back, Flip to keep the other half
  and Off to remove the cut.

- **The origin planes are three small tiles that no longer cross.** While Sketch
  or another tool asks for a plane, XY, XZ and YZ show as small rounded tiles
  beside the origin, each in its own quadrant with its name inside, instead of
  three large squares through each other. They stay the same size on screen as
  you zoom, so they no longer cover the grid or the part, and shrink only when
  the part itself is small on screen. A tile inside or behind a body draws
  faint and can still be clicked. A tile seen edge on hides its name.

- **Saving a .fundab with a big import is several times faster on a computer
  with several cores.** A 69 MB imported STEP assembly saves in about 0.4
  seconds instead of about 1.8, or 0.6 seconds on four cores. On one core it
  takes as long as before. The file is the same size, and every FundaCAD that
  reads .fundab opens it as before.

- **A .fundab that was being opened when FundaCAD closed opens fine the next
  time.** Its imported geometry, left half copied, made the next rebuild fail;
  opening the file again now copies it whole. Opening a .fundab with a big
  import for the first time on a computer is also a little faster.

- **The Rust engine is the rolling beta now, and the Python engine is
  retired.** Builds of `main` publish to the
  [beta release](https://github.com/Paraxdev/fundacad/releases/tag/beta),
  titled FundaCAD 1.0 beta, and read `beta/latest.json`; it was the `alpha`
  release before. The `legacy` branch publishes nothing more, and its last
  build stays on the permanent `legacy-final` release. The `alpha` release is
  kept for a while and gets a copy of the beta's update manifest, so alpha
  installs move over once self-update is switched on.

- **The origin marker no longer looks like a Move gizmo.** It was three shaded arrows in the Move gizmo's own colours and was easy to take for one left behind. It is now three thin, muted axis lines that fade out towards their ends, with a small neutral dot at the origin, drawn faintly and below every handle. Revolve still takes an axis by clicking one of them.

- **The printer connection lives entirely in its plugin.** Sending jobs, print status, the camera, the slicer hand-off and the colored 3MF project all run from the Printer connection plugin now, and with it off or uninstalled nothing about printers is left in the app. Your printer list and slicer location move into the plugin the first time they are used, so nothing needs setting up again. Update the plugin together with the app: it now asks to talk to devices on your local network, where it used to ask to control your printer.

- **One finish across the whole app.** Dialogs, the command palette, the menu bar's menus, toasts, the console, the parameters and shortcut sheets, the welcome screen, the render dock and the surface graph editor now wear the same glass as the floating shell: squircle corners, a blurred tinted fill and a lit rim, with buttons, fields and selects to match.

- **Every right-click menu is FundaCAD's.** A right-click the app has no menu for no longer opens the webview's own menu, and text fields get a Cut, Copy, Paste and Select all menu in the same style.

- **The version line moves to 0.2** with the floating shell. Builds are `0.2.<build number>` from here, and the updater sees every one of them as newer than any 0.1 build.

- **Importing a large STEP assembly is about three times faster.** A 1,097 body printer assembly went from 258 s to about 85 s: parts used more than once are meshed once and moved to their other places, the unique ones are meshed across several processes at the same time, spline faces are simplified once per part, and the pass that groups split faces for picking runs eight times faster with the same result.

- The item tree indents one caret per level, so a folder's contents sit visibly inside it and a body lines up with the folders beside it.

- Two heavy geometry operations from two different clients can no longer run at the same time. The rule that they must not was in place and was enforced per connection, so it held only while exactly one program was ever connected.

- Clicking a body now opens the move gizmo on it. Picking a body IS reaching for it, so the obvious gesture, click the thing, drag it, no longer needs a second command first. A plain click elsewhere moves the gizmo to the next body, or puts it away over empty space, in one click rather than two.
- Each drag of the move gizmo is its own row in the timeline, so an undo takes back the last nudge instead of the whole sitting, and the next drag starts from the pose the last one produced.

### Fixed

- **The printer camera says why it has no picture.** A camera that stayed at "No camera frame yet"
  and then "camera unavailable" now adds the reason, such as the connection error, the HTTP status
  or "reply was not an image", in the window and in the console. On macOS the app now carries a
  Local Network usage description, and a "No route to host" error points at the Local Network
  switch in System Settings. A first run no longer lists two printers that belong to the
  developer, it writes one example entry to edit in `printers.json`.

- **A chamfer too large for a plate full of holes is refused with the size that fits.**
  Chamfering the top of a plate with about two hundred holes at a size that does not
  fit took close to a minute to work out the size to offer, long enough that the engine
  was restarted as stalled and no offer came. The search now looks first at the rims
  that run into each other, finishes in about two thirds of the time, and keeps the
  engine alive while it works.

- **A chamfer on the rim of a round hole cuts the rim.** Where a hole's rim chamfer
  needed the slower build that follows the edge, its cut was turned into the hole
  instead of onto the rim, so the chamfer failed there and a refused chamfer offered a
  size a hair under the one that fits. It now cuts the rim, and the offer is the size
  that fits.

- **The Capsule holder's threads no longer ask you to check their seams.** Every helical
  cut that had to be cut in pieces showed a note to check the seams, even where the cut
  is whole. A cut that two different ways of splitting agree on is now quiet, and one
  that nothing confirmed still shows the note.

- **The size a refused chamfer offers builds.** A two distance chamfer that did not fit
  offered only its first distance, and that size was refused again, a chamfer dragged
  too large could offer a size the finished chamfer refused, and some chamfers offered
  a size another corner refused. The offer now names both distances a two distance
  chamfer takes, and every offered size builds.

- **An Interference check no longer shows up in the next document.** A check
  still running when you opened another document reopened the panel there with
  the old pairs. Its result is now dropped.

- **Automatic projection stays in perspective inside your model.** Looking along an axis from inside a closed model, such as a room, snapped to a flat orthographic picture of its outside, and a held arrow key flashed that picture several times a second. Automatic now keeps perspective while the eye is inside the model's bounds, in every view mode and in the Classic camera, and still goes orthographic on an axis from outside. Picking a view on an axis, from the view cube or a named view, still shows it orthographic even from inside, and the next step or drag from it goes back to perspective. An orthographic view stays orthographic while you zoom, pan or fit it, and while a rebuild grows the model around it.

- **A dropdown's arrow stays put.** Hovering a dropdown, such as the Items
  filter, slid its arrow up and out of sight, and an open list showed none. The
  arrow now holds still, points right while the list is closed and turns down
  while it is open, like the arrows on the Items tree.

- **A STEP file whose edges lost their vertices imports whole.** Some exporters
  (SolidWorks 2014 seen) write an edge whose end names another entity where a
  vertex belongs, and the whole surface model read as an empty part. The
  vertices are rebuilt from the edges and curves next to them, with a note, and
  a file that builds nothing at all is now an error that says so.

- **One body of tens of thousands of faces is drawn.** It meshes on a coarser
  tier sized to fit the frame cap, and at full quality when that surely fits,
  so the 89,776 face Aventador STEP shows instead of being too detailed to
  display. Meshing it beats as it goes, so the engine no longer reaps it as
  stalled.

- **A file past the import size cap names a way through.** A text mesh such as
  OBJ is pointed at binary STL, a binary mesh at decimating, and a STEP past
  1 GiB at splitting the assembly or importing a binary STL of it.

- **Sketch Mirror copies polygons and slots as themselves.** A mirrored polygon
  or slot came out as a stray point.

- **A mirror across a datum plane shows that plane.** Its Plane row read XY;
  it now names the datum, and lists the datum planes above the mirror.

- **Restoring a version that cannot be read says so.** A saved version with a
  modelling step missing from the file made its row in the Versions panel fail
  to open, and Restore did nothing and said nothing. The row now opens with the
  step names it has, and Restore tells you why the version cannot be restored
  and leaves the document as it was.

- **A damaged file opens with what can be read in it.** A palette slot that was
  not a colour came back as a slot with no name or colour, a materials list
  with no readable row left the document with an empty library instead of the
  starter set, and a body name that was a number, a rollback marker that was
  not a step count, or a saved view with no direction were carried as they
  were. Each is now left out, or put back to the default for a palette slot,
  which keeps its place since bodies point at slots by number.

- **A plugin's edit of the whole document keeps its versions and project state.**
  A plugin that read the document and set it back wiped the saved versions for
  good, and with them the stress study, environment, palette, materials,
  elements and body and face colours until an Undo, and multiplied every sketch
  polygon's angle by about 57 each time. The plugin now gets the whole document, and no
  plugin or assistant edit changes the versions, so one saved while an
  assistant's edit was on its way stays too.

- **A two distance chamfer puts each distance on the face where it fits.** On
  the vertical edges of a 20 mm box, 3/12 was refused although 12 at one
  corner of each face and 3 at the other fits, and 1/12 came back carved one
  edge at a time without a word. A two distance chamfer that fits no way round,
  or that only the fallback build could make and would leave stepped where its
  edge ends on a slanted or rounded face, is now refused, and so is one that
  fits or just meets across a face with an inside corner but that only the
  fallback build could make, like the top of an L with 5 + 5 on its 10 mm arm
  or 2/8 where that corner turns 225 degrees: the fallback build left a wedge
  standing in the corner without a word. Some of these used to build with a
  warning about another corner while a concave fill was clipped without one.

- **One Undo takes back an import and the colours its file carried.** Each
  colour used to be an undo step of its own, so a coloured assembly took many
  Undos, and one with more than 49 colours could not be undone at all. An
  import undone while it was still building now gets its colours back on Redo.

- **Undo waits while an import reads its file.** An Undo pressed then took
  back the step before the import, and the import landing a moment later wiped
  it from Redo, so that work was gone for good. Undo and Redo come back as soon
  as the import is in the history.

- **A hole takes the size or depth typed just before Enter.** An Enter pressed
  within a moment of the last key could make the hole at the size it started
  with, M3 where M6 was typed.

- **Undo, Redo and the value box fields are named for screen readers.** The
  icon buttons and the inputs on the canvas and in a feature's properties now
  carry their names, not only a tooltip.

- **A .fundab whose first few bytes are damaged opens again.** It was taken
  for a text file and refused with "stream did not contain valid UTF-8". It now
  opens from the copy of its header at the end, and says it was repaired.

- **A document with a section this build cannot read still builds.** The
  engine refused the whole job when, say, a newer `materials` row or `versions`
  repo did not fit, which an MCP session could send. It now leaves that section
  out and builds the features.

- **A body is measured as large as it is after a slanted cut through a spline
  face.** A lofted or organic face that is cut off at a slant has surface left
  over beyond the cut, and the exact bounding box counted that too. A revolve
  87.48 mm across that only had material removed was reported 87.48 x 92.24 x
  56.25 by `inspect`, the MCP build line and lay flat, and a block with a duct
  lofted out through its wall measured 26 mm instead of 20. The same box picks
  the bodies a join, cut or intersect without `targets` acts on, so a pad 2 mm
  clear of that block was fused into it as a second loose solid with no error.
  The box now follows the face as it is trimmed. The size the app shows and
  fits the view to came from the mesh and was right.

  Existing documents change on rebuild where a join, cut or intersect without
  targets reached a body only through such a box: it now leaves that body
  alone.

- **A tapered extrude cuts what it should over an outline with inside corners.**
  A tapered cut along a long concave outline could hand back the body with the
  whole tool as a loose solid beside it and nothing removed, with no error.
  Downwards or both ways the same outline failed with a bare `RuntimeError`,
  and where a narrow part of the outline closed up before the far end the
  result was an unsound or empty solid, a stalled kernel, or "Cut removed
  nothing". The sides of a straight sided outline now meet in an edge at every
  inside corner in either direction, a part of it that closes up ends in a
  ridge while the rest tapers on, and a taper the kernel cannot build fails
  with a sentence. A cut whose result reaches outside its body is refused, and
  a cut the kernel refuses in every retry says so instead of claiming it
  removed nothing.

  An outline with arcs or splines in it tapers downwards as it does upwards.
  Downwards, or off a face that looks down, a rounded rectangle tapered past
  its corner radius came out about 1 percent short and a spline outline with a
  corner failed. Drawn clockwise, such an outline tapered upwards came out
  below its sketch plane, and both ways gave only one half. A disc tapered
  past its tip was an hourglass and is the cone now.

  Existing documents change on rebuild in those cases, and a little where an
  upward taper or a tapered press/pull runs over an inside corner of a
  straight sided outline: the corner was rounded with a sliver of a cone and
  is an edge now, so an L outline at 30 degrees over 3 mm goes from 100.72 to
  100.08 mm3 and has one face fewer.

- **The AppImage says what to install when WebKitGTK is missing.** It uses the
  system's GTK and WebKitGTK, and without them it died with a bare loader
  error. It now lists the missing libraries and the install command for the
  distribution (apt, dnf, pacman, zypper, xbps, emerge), and on NixOS,
  rpm-ostree systems and read-only systems points to the Flatpak, which
  brings its own WebKitGTK.

- **The app icon is the FundaCAD cube everywhere.** The window, installer and
  launcher icons were still an atom; they are now generated from `assets/brand/fundacad-mark.svg`. The AppImage's
  `.DirIcon` and the root icon its desktop file names are the same 256×256
  cube, where the latter was the 32×32 one, and it fills the empty 256×256
  theme slot.

- **Another client's job no longer shows up as this document's rebuild.** With
  an AI assistant (or any second client) running a long import on the same
  engine, a freshly opened document's History said "Rebuilding" with a Cancel
  that did nothing, while its own rebuild was simply waiting in the queue. The
  engine now tells a client when its request waits behind someone else's job
  and whose it is, so the History says "Waiting: Claude is importing a file",
  an empty document keeps its empty history but still says what it is
  waiting for, and Cancel withdraws only this window's own request, never the
  other job. Each connection also keeps its own
  held document, so an edit sent as a delta can no longer land on a document
  another client sent under the same revision number. The frame rate readout
  says "render idle" rather than "idle", which read as the engine's state.

- Changing a feature's `type` with the MCP `feature_update` now takes effect. The new type was dropped from the patch, so a fillet patched into a chamfer stayed a fillet and failed at the next build for want of its radius. The update is now checked as the new type straight away, and one missing a field the new type needs is refused with those fields named.

- An `ofFace` edge selector now takes any face selector as its face, such as a face picked by a point, as well as a fingerprint. A fillet early in the timeline has no fingerprint yet for a face that later cuts reshape.

- **A document an assistant fetched and sent back builds with the same body ids.** The MCP `doc_get` left out the `bodyIds` map, so a document passed to `doc_set` in another session was numbered like a file saved before the map existed, where a join took a fresh id: the floor became body2, a join naming body1 failed, and a scale meant for the sphere stretched the floor. `doc_get` now hands out the map, and a document sent to `doc_set` without one, by an assistant or a plugin, is numbered as a new document, where a join keeps its target's id. Opening a file is unchanged.

- **A press/pull whose `operation` disagrees with its distance is named before the build.** On a press/pull `operation` is only a label for the sign of the distance, so an assistant that wrote `"operation": "cut"` with a positive distance got a join with nothing said. The MCP check now names the mismatch and points to `mode`, which the schema now documents as the field that makes a push sweep the face into a prism and combine it.

- **A cut that severs a small piece off a body keeps it, and says so.** A piece under 0.1% of the body it came off was taken for leftover boolean residue and silently thrown away, so pushing a pin channel's conical ceiling up with press/pull, which cut through the thin spike around it, lost the whole tip above the break with nothing said. Only true residue, under a millionth of the body, is dropped now. The timeline chip and the MCP build reply say "the cut split Body1 into 2 pieces", and a press/pull whose offset runs out through a face it does not touch adds "the offset broke through the outside of Body1".

- **A tool's hint no longer slides under the tool rail.** With the Render panel open, or in a narrow window, the hint along the bottom of the view sat partly beneath Section View. It now centres in the space the floating cards leave free on its row and wraps when that space is narrow.

- **Opening a document no longer claims its booleans, imports or lofts need a missing plugin.** The check for feature types this build cannot make only recognised types with a number to edit, so every boolean, import, loft, sweep, mirror, split and press/pull set off a "features of a kind this build does not know" notice. Those were never at risk and built as normal.

- **A plane a tool asks for is no longer hidden inside the part.** While Sketch, a datum plane or Split asks for a plane, the origin and datum planes draw over the model and a click on one takes it even with a body behind or in front of it, so an imported assembly that swallows the origin no longer hides the planes it is built around.

- **A zoomed out assembly no longer z-fights.** The near clipping plane stayed at 0.1 mm however far the camera went, which left a printer seen from two metres with depth steps of 2.4 mm. It now moves out with the camera's distance from the model, never past the model's nearest point.

- **Imported STEP colours come in as the part was coloured.** A colour a STEP file gives a whole solid is now preferred over the face colours SolidWorks leaves behind from features, which turned black and cyan printer parts red. Right-click an imported assembly, Imported colors, to take the face colours instead.

- Hovering a dragged material over the model no longer stutters: the target is picked once per frame and the view redraws only when it changes.

- A `.fundab` file of a small part is no longer padded to 2.4 MB. Every section was cut into a full group of shards whatever its size; a section now gets shards fitted to its length, with the same parity.

- **Something added to the timeline can now be acted on straight away.** Internally, a step that added a feature and then wanted the bodies it made had to wait for the rebuild first, and waiting did not actually wait: when a rebuild was already running, which it always is at that moment, the wait returned at once and the next step ran against the previous state. Nothing you could see was wrong, because the only two things doing this were the import paths that put an imported file's colours on the bodies it produced, and they quietly put them on nothing. Both work now.

- **An assistant connected over MCP now picks up FundaCAD when you open it, instead of only when it was already running.** The connector asked "is FundaCAD open?" once, when it started, and an assistant app starts its connectors when the assistant itself launches, not when you begin a conversation. So the question was asked before you had any reason to open FundaCAD, and answering no meant the assistant worked on a private copy for the rest of that session, however early you opened the app afterwards. It looked like the connector refusing to use the app in front of it. It now asks again while the answer can still change, and switches to your open document when it finds one. Work an assistant has already built on its private copy is left alone, since adopting your document would throw that away, and it says in its log which of the two it is on and where it looked for the app.

- **A body no longer draws shredded and doubled after a rebuild.** When a rebuild arrived in pieces, the previous version of a body was held on screen so there was never a hole where it used to be, and it was meant to be swapped out the moment its replacement landed. If that replacement never arrived, the swap never happened and the old copy was left in the scene with nothing pointing at it, so the finished rebuild drew its own new copy on top. Two versions of one body a hair apart fight over every pixel they share, which is why it looked like a corrupt or badly tessellated mesh: speckled dark facets across the surface, doubled edges, and every hole appearing twice. It was neither. The old copy is now dropped when the rebuild takes over, and the app checks after every rebuild that the scene holds exactly the model and nothing more, so if anything like this happens again it is recorded rather than left to a screenshot.

- **The extrude arrow can be dragged, including when it is inside the part.** Re-opening a committed extrude to change its depth seeded the number into the box and locked it, so that a hand that merely moved across the viewport could not overwrite a saved depth. Nothing could unlock it except retyping, which left an arrow drawn on screen that did nothing at all when pulled. You can now take hold of the arrow and drag it, and doing so takes the number back from the keyboard the way dragging any other handle in the app does. The arrow also draws through solid material now, like every other handle: an extrude that pushes into the part put its own arrow inside the part, so the control vanished exactly when the operation was a cut.

- **Changing a parameter no longer rebuilds the whole model.** It now rebuilds the features that actually read the parameter, and everything after them, which is what changing a feature by hand has always done. Before, any parameter edit threw away the entire in-progress cache and replayed the document from the very first feature, so dragging a slider was the slowest way to change a number in the app: on a 122-feature plate whose last feature was the only reader of the only parameter, a drag cost 0.9 s per tick against 0.016 s for typing the identical number into that feature as a literal. Those two are now the same speed, because they do the same amount of work.

- **A cut that hollows out the middle of a part instead of opening its surface now says so**, with an amber mark on the feature in the timeline and the reason in its tooltip. The usual way to get one is a sketch on a plane buried inside the body: the pocket comes out as a sealed bubble that cannot be seen, selected or printed, and because it removes exactly as much material as the open pocket you wanted, nothing could tell the difference. The build is not refused, a deliberate hollow is legal, and a cut that splits a part into two pieces is not one of these and stays quiet.

- A fillet on a circular edge, split into pieces, now picks as one too: a torus is unchanged by writing its axis the other way, so the direction could not be part of its identity at all.
- A threaded bore now picks as one wall. A cylinder's axis is a line, and the kernel is free to write its direction either way along that line: the spool's thread crest came back as eight faces of one bore with seven written downwards and one upwards, and the odd one out was rejected on that alone. Pulling the crest moved seven eighths of a wall. Which side is solid is now measured off the face's real outward normal instead of being inferred from a flag that turns over with the axis, so a bore and the shaft around it are still never joined.

- A wall interrupted by a hairline gap now picks as one wall. A climbing revolve whose profile is as tall as its pitch would have crest meeting root along a line, which is non-manifold and makes every later boolean quietly do nothing, so the sweep stops the crest a hair short of the next root. That hair had no shared edge across it, so the two turns either side of it picked as two faces. A gap no wider than the kernel's own clearance now counts as touching; anything wider was drawn on purpose and still reads as two.

- A revolve's pitch and angle handles can now both be used in one sitting. Letting go of either one used to commit and close the tool, so setting the climb meant reopening the tool to set the turn. A release now stays armed and builds what was dragged, so the second handle aims at the shape the first one made.

- **A sketch drawn on a body face follows that face.** It stored only the plane
  it resolved to, with no memory of the face, so it recorded where the face used
  to be. Measured: a 40x40 box 10 tall with a circle sketched on its top and cut
  5 mm down is an open pocket, 14994.7 mm3 in one shell. Raise the box to 20 and
  the sketch stays at 10, so the cut lands INSIDE the solid: 30994.7 mm3 in TWO
  shells, a sealed cavity nobody can see, print or select, and the build stays
  green with no error at all. Lower the box to 5 and the sketch floats above it.
  A sketch picked on a face now stores that face, the sidecar re-derives the
  plane every rebuild, and all three heights come out as one clean pocket. The
  overlay and the sketch editor read the plane the build used, so reopening a
  sketch cannot re-bake the stale one and undo the follow.

  Datum planes already followed their face, and this fixes them too: the old
  match was plain nearest, so growing a box from 10 to 20 left the top face and
  the bottom face exactly equidistant from the saved point and the datum refused
  as ambiguous. Candidates are filtered to faces facing the way the saved plane
  did and ranked by IN-PLANE distance, since the point stays over its face
  however far that face slides along the normal. A side wall can no longer take
  the anchor, nor a parallel sibling (raising a boss keeps the boss, not the
  plate under it), nor the floor of a slot cut beneath the point. A face split in
  two by a slot is accepted rather than called ambiguous, because both halves are
  the same plane. A tie across two genuinely different planes still refuses.

  It never fails the build. A sketch is a root, so a face that has tilted,
  vanished or gone ambiguous keeps the cached plane, everything downstream still
  builds, and the feature reports which of the three happened. The first two
  offer Re-pick; a tilt does not, and says so, because re-picking the same tilted
  face would reproduce the same message.

  Documents saved before this carry no face and are untouched.

- **A wall the kernel had to store in pieces is picked as one wall.** Cut a
  helical groove into a shank and what survives between the turns is one region
  of one cylinder, but a face may not wrap more than once around a periodic
  surface, so it comes back as one face per turn: seven of them on the spool
  document. No repair merges them, because there is no single face for them to
  become. Clicking one and pulling it moved a stripe. A pick now takes the whole
  run, and the hover shows the run before the click takes it, so a threaded
  shank moves as the one surface it is. Shift still takes a single piece, the
  way it already took a single edge out of a tangent chain. Only faces that
  share an edge AND sit on the same analytic surface, seen from the same side,
  are ever gathered: a box's opposite walls are the same plane from two sides
  and a bore is the same cylinder as the shaft around it, and neither joins.

- **A sketch click on a plane turned edge-on is declined instead of landing off
  the side of the world.** Orbit up over the top of a sketch and the plane rolls
  away until you are looking along it. The click was still honoured, at a point
  nowhere near where it was aimed: measured on the XY plane at a 130 mm standoff,
  a click 90 px above the view centre lands 13.8 mm out square-on, 257 mm out at
  9 degrees, 12 metres out at a sixteenth of a degree, and 1.35 KILOMETRES out at
  the orbit's own clamp, where the camera lies exactly in the plane. Past that
  the ray misses the plane and the click did nothing at all, with nothing said
  either way. Within 5.7 degrees of edge-on the click is now declined and the
  reason is said out loud. Every camera above that draws exactly as it did.

- **The move gizmo's arrowheads are the size of every other arrowhead.** They
  were 20 px long and 14 px across on a 72 px arrow, against the origin triad's
  18.5 by 9.7 and the edge handle's 9 by 9, and they are the only ones drawn on
  top of the model rather than off at the world origin. Matched to the triad's
  in absolute pixels. The arrow is hit-tested against an invisible sleeve now,
  the way a rotation ring already was, so it is no harder to grab than before,
  and easier at the tip: the drawn cone tapers to nothing and used to be the
  hardest part of the arrow to press.

- **A thread whose turns meet exactly can be cut with again.** Draw the section
  as tall as the pitch, so each crest lands on the next root with no flat
  between them, and the solid pinches to a LINE where the turns meet. OCCT
  reports that shape as valid and then quietly does nothing with it: subtracting
  such a thread from a block that should have lost 610.4 mm3 took 0.410, and the
  refusal that followed, "Subtract removed nothing", pointed at the boolean
  rather than at the thread. Welding the turns does not fix it, because the
  overlap between two crests is a lens whose width vanishes with its height and
  the kernel never gets a real intersection to find. Clearance does: the crest
  now stops a thousandth of a millimetre short of the root, ten times the
  measured floor and a thousandth of a printed layer, and the sweep stays one
  clean five-faced solid that cuts to within 0.06% of the hand-computed answer.
  A section genuinely TALLER than its climb is still refused, unchanged.

- **The values panel keeps one place.** It followed the history entry it
  belonged to along the bottom strip, on the argument that the entry's column
  tied the values to the operation. A long history breaks that argument: the
  strip scrolls, so the column slides out from under a panel being typed into,
  two entries a few pixels apart throw the panel across the window, and near the
  left edge it lands over the view controls and has to be lifted off them. It
  holds one berth now, against the right edge above the strip, and only its
  contents change.

- **A right-click on a dimension badge keeps the selection.** A badge sits on
  the geometry it labels, and a line's length badge lands at the midpoint, which
  is exactly where a right-click on that line is aimed. The press replaced the
  whole selection with the single entity under the cursor, so two lines picked
  for a Parallel or Perpendicular constraint were gone before the menu they were
  picked for was built. Only the primary button acts. *(Ported from upstream.)*

- **A pointer moved while a tool owns it no longer paints the model a frame
  later.** Hover was judged when the deferred pass ran rather than when the move
  arrived, so every "click a body / a face / an edge" step that handed the
  pointer back left one face of the model painted under the next step's prompt.

- **An imported mesh is judged body by body, and every part of a 3MF is
  counted.** The face limit was compared against the sum over every body in the
  file, so a two-object slicer project whose bodies are 1,850 and 1,737 faces was
  refused at their total, while either part on its own walked in. It is the
  largest single body now, the refusal names which body, and a separate
  whole-file backstop still stops a file that is too much to draw at once.
  Separately, all the triangle counters read only the first .model part, and in
  the production extension Bambu, Orca and PrusaSlicer write that part is a
  manifest with no triangles in it at all. *(Ported from upstream.)*

- **A SpaceMouse axis that is only leaking from a stronger one is ignored.** A
  puck spills a few counts onto its neighbours under a hard deflection, and once
  that leak clears the absolute deadzone nothing tells it apart from deliberate
  input, so a hard tilt also zoomed. Any axis below a quarter of the strongest
  MAPPED axis of the same frame is dropped; the settings preview runs the same
  filter as the viewport instead of its own copy of the deadzone, a suppressed
  axis dims in the readout, and the fraction is a slider under Deadzone.
  *(Ported from upstream.)*

### Added

- **A boolean asks which body to keep, and then which body to use.** Union,
  Subtract and Intersect took a body selection made beforehand and, failing
  that, put up a list of body names. A list of names is the wrong place to
  answer "which of these two solids": the answer is in the viewport and so is
  the question. Both are asked there now, in the order the operation reads, with
  the body under the cursor lit and the one already spoken for excluded. A
  selection of two or more bodies still commits straight away, because that
  gesture remains the only way to give one boolean several tool bodies.

- **Sizing a thread shows the thread.** It used to show nothing at all: you
  picked a face, a number moved in a box, and the thread appeared when you
  pressed Enter. Now the curve the groove will be cut along is drawn while the
  hand moves, from the same arithmetic the sidecar sweeps along, and the real cut
  arrives once the value settles. Two registers rather than one because a twenty
  turn thread is a real sweep through the kernel: rebuilding it every frame would
  make the drag lurch, and drawing only the curve would leave you guessing
  whether a groove that coarse can be cut at all.

- **A previewed value that cannot be built says so, where you are typing it.**
  Live previews ask the sidecar to build a value before it is committed, and the
  sidecar sometimes refuses: a thread whose turns would run into each other, a
  fillet larger than the edge it sits on. That answer used to go nowhere you were
  looking, so the model went on showing the last thing that did build while the
  boxes read the number that did not. The measures now turn red and carry the
  kernel's own sentence, which names the measurement that is wrong and what to
  change, in the heads-up box for a drag and under the row for a typed value. It
  goes the moment the value becomes buildable again. Every tool that previews
  gets this, not just the one it was built for.
- **A model that is not what the values say is withdrawn to a ghost.** The shape
  and the position stay legible, so a drag through an unbuildable range does not
  take the part away and back several times a second, but the claim that it is
  your part does not. Fainter than see-through, which is a working mode rather
  than a warning.

- **A revolve's sweep is dragged round a curved arrow.** It rides the sweep's own
  circle, at the real radius and in the real plane, and continues from where the
  helix ends: pull it round and the turns pile up, which is how 3600 degrees
  becomes an answer you arrive at rather than one you type. It sits beside the
  straight arrow that sets the pitch, at right angles to it, so neither needs a
  label. Both are still typed into the same two boxes.
- **The curved arrow stops where the geometry would.** Past a full turn, a climb
  shorter than the profile is tall makes each turn run into the last, and the
  sidecar refuses that build. The arrow meets a wall exactly there instead, so
  the limit is found by feel while you ask for it rather than read off an error
  afterwards. Pulling the other way, back below a turn, keeps working. A revolve
  that does not climb at all stops at one turn, since the second would re-sweep
  the solid the first one made.

- **A value typed into Properties shows its result before you commit it.** Type
  1600 into a revolve's angle, stop, and the part turns 1600 degrees while the
  box still has focus; press Enter to keep it, or leave the field and it goes
  back to what the document says. The real feature, rebuilt by the sidecar in
  the timeline position it will occupy, not a drawn approximation of it. A
  preview is not an undo step, so Enter is still what commits. Fields driven by
  an expression are unchanged and still answer on Enter.

### Fixed

- **A dragged handle can no longer disagree with the number beside it.** Typing
  in one of a tool's value boxes freezes it against the cursor, which is what
  stops a moving hand from overwriting a number you meant. A deliberate drag on
  the handle that owns that field now takes it back, so the geometry and the
  readout cannot say two different things.
- **A revolve's pitch arrow stays readable when you look down its axis.** That is
  not an odd view of a thread, it is the view that shows the turns, and the
  arrow collapsed to a blob with no length to read or aim at.

### Changed

- **The app is called FundaCAD.** Neocad is a brand somebody else holds, so the
  product name, the window title, the wordmark, the installer, the bundle
  identifier `dev.fundacad.app` and the repository have all moved. New documents
  save as `.funda`.

  Nothing you already have stops working. `.neocad` and `.sindri` both keep
  opening, permanently and by design: there is no upgrade step that can reach a
  file already sitting on someone's disk, so a name dropped from the read list
  is that person's work refusing to open. Opening a `.neocad` and saving over it
  keeps the `.neocad`; only Save As offers the new name. Every stored setting,
  theme, units, layout, recent files, the SpaceMouse map, is carried forward
  from its old key, and now through a chain of names rather than a single
  fallback, so a value last written two names ago is still found.

  The bundle identifier changing means an installer treats this as a new
  application rather than as an upgrade of the old one.

- **The default palette is Apollo** (lospec.com/palette-list/apollo). The
  previous grey palette is still there under Theme as "Concrete", along with
  Forge, Slate, Moss and Paper. Shape is untouched: a theme here has only ever
  been a repaint.

### Added

- **The Sketch Palette lists what is holding the sketch.** A Relations section
  under the toggles, showing every constraint on the open sketch, what it acts
  on, and its driving value where it has one. Hovering a row lights that
  geometry on the drawing, which is how you tell which two lines "Line 1 and
  Line 3" means; clicking selects them; the cross on the hovered row deletes
  the constraint. Above the list is the degrees-of-freedom count, so "fully
  defined" is a thing you can read rather than a shade of white you have to
  notice. The glyphs on the canvas answer "what is holding this line", and they
  are still there, on the same Show Constraints toggle. The list answers "what
  is holding this sketch", which is the question people actually ask, and no
  glyph pinned to geometry can answer it, because a glyph you cannot find looks
  exactly like a glyph that is not there.

  It also lists the relations nobody drew. Two endpoints at the same position
  compile to one point in the solver, so a chain drawn end to end is genuinely
  joined with no constraint recorded anywhere: the corner holds, and there is
  nothing in the file, on the canvas or in the timeline to say so. Those appear
  as implied, dimmed and dashed and with no delete button, because there is no
  record to delete. Writing coincident constraints for them instead would be
  redundant with the merge, and redundant is exactly what the over-defined
  warning is for.

- **Windows has a portable build.** `Neocad_<version>_x64_portable.zip` on the
  release page: unzip it wherever you like and run `neocad.exe`. Nothing is
  installed, no admin rights are asked for, and several builds can sit beside
  each other, which an installer cannot do. It carries the same files the
  installer lays down, geometry engine included, so the only thing it needs from
  the machine is the WebView2 runtime that Windows 11 and an up-to-date Windows
  10 already have.

  The zip drops one thing the installer keeps: a tree of editor autocompletion
  stubs that arrives with the geometry engine's dependencies and that a headless
  engine never reads. It held every one of the payload's longest file paths, and
  Windows still refuses to create a path over 260 characters, so unzipping into
  anything but a short folder failed. Both staging scripts drop it now, so the
  installed build and the zip stay the same set of files.

  The zip is unpacked FROM the installer rather than assembled separately, so it
  cannot quietly come to hold a different set of files than the installed build.
  Portable means no installer, not no traces: preferences and recent files stay
  in your user profile either way, and the readme inside the zip says so.

- **Revolve can climb while it turns, which is how you make a thread.** Draw the
  thread's cross section in a plane through the axis, set **Pitch** to the
  thread's pitch, and wind **Angle** past 360 for as many turns as the thread is
  long: 3600 for ten turns. Join it to a shank or Cut it out of a bore, whichever
  the thread is. Nothing else about the feature changes, and a revolve with no
  pitch is the flat revolve it always was.

  Pitch is how far one full turn rises, not how far the whole revolve does, so it
  is the number printed on the thread's spec and it stays right however many
  turns are wound on. A negative pitch runs the thread the other way down the
  axis, independently of which way the angle turns.

  Two things it refuses, rather than building quietly and wrongly: a section
  taller along the axis than one turn's climb, where every turn would eat the one
  before, and a section centred on the axis, which gives the climb no side to
  start from. Draw the section so it reaches a little way INTO the part it joins.
  A section that merely touches the surface meets it edge on, and that is the one
  case a union genuinely cannot resolve.

- **The pitch has an arrow on the model, not just a field in a panel.** Edit a
  revolve (double click it, or Edit from its context menu) and the thread's path
  is drawn as a dashed helix with a handle at the far end of it. Pull the handle
  up the axis and the helix stretches; let go and the thread is built. Pitch and
  Angle sit in a box beside it, so a number off a spec can still be typed.

  The handle moves the END of the sweep and writes the PITCH, which are different
  numbers: ten turns rise ten times the pitch, so dragging the end 15mm sets 1.5.
  Dragging past a full turn will not go below a climb the section can fit
  through, because that thread cannot be built, so the arrow simply stops there.
  A typed pitch is left exactly as typed and refused with a reason if it will not
  work, since quietly rewriting a deliberate number is worse than explaining it.

- **The beta release publishes even when there is no signing key.** The build
  that assembles the release used to stop outright unless the in-app updater's
  signing key was set up, so nothing was published at all: no installers, no
  download page, nothing to install. The installers do not need that key, and
  they are what people actually download.

  It now publishes them either way, and holds back only the update manifest,
  which is the one thing an unsigned build must not put out: a manifest points
  installed copies at bundles they would then refuse. The release notes say
  which of the two builds it is, so "does this update itself?" has an answer on
  the page rather than in a build log.

- **Model size is no longer a hard limit on what you can open.** Until now the
  finished geometry had to reach the 3D view as one piece, and there was a
  ceiling on how big that piece could be, about 128 MB. The 356 MB reference
  assembly came in at 95% of it, so a model only a few per cent larger simply
  refused to open, with a message telling you to hide some bodies in a document
  you could not open in the first place.

  The geometry is now sent in pieces and put back together as it arrives, so
  there is no ceiling to hit. Nothing about the models you already have changes,
  the same geometry, drawn the same way, but a document that used to be turned
  away now opens. A single body that is enormous on its own is still refused,
  and that message now tells you which body it is.

- **A large assembly now appears piece by piece instead of all at once.** The
  last stretch of opening a big model used to be one long pause with the
  previous document still on screen. Parts now fill in as they arrive, and the
  view frames the finished model before the first one lands, so the camera
  settles once and stays put while the rest appears. Measured on a 3,000-part
  assembly: it fills in over eight steps rather than arriving in a single jump.
  Picking and tools stay off until it has finished loading, which is when a
  selection would have survived anyway.

- **A very large assembly now opens instead of killing the app.** Importing the
  file worked, but on a 356 MB assembly of about 3,000 parts the app then died
  partway through drawing it, with no message. Two separate causes, both fixed.

  The finished geometry was too big to hand to the 3D view in one piece. Most of
  that turned out to be the model's edge lines, which were being sent as text;
  they are now sent in a compact binary form, about a quarter of the size and
  visually identical. On top of that, a document with more than about a thousand
  parts is now drawn at a slightly coarser level of detail, and above roughly two
  thousand parts coarser again. Curved surfaces on those very large assemblies
  are therefore a little less smooth than on an ordinary document, which is the
  trade that lets them open at all. Documents below that size are drawn exactly
  as before.

  The second cause was the step that works out how big the model is, so the view
  knows where to point the camera. On an assembly this size that single
  calculation took over a minute and a half, long enough that the geometry engine
  was assumed to have hung and was restarted, every time. It now measures the
  model already prepared for drawing, which takes no measurable time at all.

  If a model is still too large to display, SindriCAD now says so and names the
  size, rather than closing the connection to the geometry engine and leaving the
  app looking like it crashed.

- **Large STEP assemblies import.** A STEP file over 256 MB was refused outright,
  which ruled out most real assemblies exported from a full CAD system. STEP,
  STP and BREP files can now be up to 1 GB. Mesh formats keep the old limit on
  purpose: an STL of the same size is a far larger triangle count and a much
  heavier document, so the number that is safe for one is not safe for the other.

  Two things came with it. Before an import starts, SindriCAD works out roughly
  how much memory the file will need and checks that against what your machine
  actually has free. If it will not fit, you get a sentence saying how much is
  needed and how much is available, instead of the app being killed partway
  through and reporting that the geometry engine crashed. And once a large
  assembly is in, SindriCAD tells you what to expect from it rather than letting
  you discover it: above about a thousand bodies the 3D view starts to lag when
  you orbit, and above three thousand it is slow. Everything else, including
  modelling, export and printing, is unaffected at any of those sizes.

- **Exports show that they are running, and can be stopped.** Exporting replays
  your whole feature history, so on a large document it takes as long as an
  import does. Until now it did that with nothing on screen to say so and no way
  to stop it. Both the model export and the print-project export now show
  progress and have a working Stop button.

- **Exporting a STEP assembly keeps its structure.** Opening an assembly kept its
  tree, names and colours; exporting one then flattened all three, so a file you
  could open was a file you could not ship. A STEP export now carries the
  assembly hierarchy, the per-part names, the colours the original file
  carried, and the position of every part, including repeated subassemblies that
  appear in several places. Re-importing your own export gives you back what you
  started with: same parts, same names, same colours, same positions, same face
  count.

  Parts that contain no solid survive the round trip too. They used to vanish on
  the way in; now they make it all the way back out.

  Documents you modelled yourself also carry their body names into the exported
  file, so a part arrives called "Base Plate" rather than "Solid".

  Still not there: 3MF and glTF exports do not yet carry the tree, only STEP
  does, and a subassembly still cannot be renamed.

- **Imported STEP assemblies keep their structure.** A STEP file that contains an
  assembly is no longer flattened into a pile of bodies called Body1, Body2,
  Body3. The Browser now shows the tree the CAD system wrote: subassemblies as
  collapsible groups, parts under them with the names from the file, and each
  part still individually selectable. A product holding several solids, the
  common "M3 Nut (x20)" pattern, stays one named group whose pieces can be picked
  apart. Assembly groups start collapsed, and the eye on a group shows or hides
  everything inside it in one step.

  Two things came out of this that are worth naming. Parts that a file describes
  but that contain no solid used to be dropped without a word; they are kept now,
  so nothing in a file silently fails to arrive. And importing a large assembly
  got substantially faster as a side effect of the rework: on a 356 MB test
  assembly the import went from about 190 seconds to about 99.

  Two limits to be aware of. Subassembly names come from the file and cannot be
  renamed in the Browser, though individual bodies still can. And part colours
  from the file are recorded but not shown on screen, because colour in SindriCAD
  means which filament prints a body.

### Changed

- **Revolve asks for its axis by having you point at one.** Starting a revolve
  used to put up a list reading "X axis / Y axis / Z axis / an edge", in front of
  a viewport that was already drawing three labelled arrows at the origin, and
  answering "an edge" then asked the same question a second time in the viewport.
  Now the arrows are the control: hover lights the one under the cursor, click it
  to spin about it, or click any straight edge on the model instead. The arms
  carry an undrawn hit sleeve about a fingertip wide, because a shaft a pixel and
  a half across is not something anyone can aim at.

- **A revolve is a new body unless you say otherwise.** The second modal, asking
  New Body / Join / Cut before anything had been drawn, is gone. Nearly every
  revolve is a new body, and the Operation row on the feature changes it in one
  click afterwards, with the result on screen to look at while deciding.

- **A very large assembly opens about 40% faster.** Opening the 356 MB,
  3,000-part reference assembly for the first time went from roughly five
  minutes to under three, measured end to end on the same machine. Two things
  accounted for nearly all of it. Extracting the model's edge lines was spending
  almost all of its time on bookkeeping rather than on geometry, and is now
  about eleven times faster. And every surface in the model was being measured
  twice on every open, once to track which feature created it and once to draw
  it; the second measurement now reuses the first. What ends up on screen is
  unchanged: the same parts, the same edges, the same level of detail, down to
  the last point.

  Importing the STEP file itself is not part of that saving and is unchanged.
  That stage is almost entirely inside the geometry kernel, and every setting
  that could shorten it either made no difference or quietly dropped parts of
  the model, which is not a trade worth making. It is also paid only once per
  file: reopening a document you have already imported does not repeat it.

- **Progress while a large model is prepared for drawing now means something.**
  After the feature history finishes rebuilding there is a further stage that
  prepares every part for display, which on a large assembly runs for over two
  minutes. That entire stage showed the word "meshing" with the bar sitting at
  zero and offered no way to stop it. It now counts the parts as it works
  through them, and a Stop button appears for any rebuild long enough to want
  one.

- **Hiding and showing bodies is instant on a large assembly.** Clicking the eye
  next to a body rebuilt the whole 3D scene, which on a 3,000-part assembly
  locked the window up for about two thirds of a second every time. Hiding parts
  is the normal way to work with an assembly that size. Toggling visibility
  changes no geometry, so nothing is rebuilt for it now.

- **Importing an STL or 3MF is faster.** The same bookkeeping problem behind the
  edge-line saving above was also sitting in the mesh import path. A prismatic
  part imports between 1.3 and 6 times faster depending on its size, and the
  resulting model is identical.

- **The geometry cache no longer grows without limit.** SindriCAD keeps prepared
  geometry on disk so that a document you have opened before opens quickly.
  Nothing ever removed the older parts of it, so on a machine used for large
  assemblies it could reach several gigabytes and carry on from there. The cache
  is now given a size budget worked out from the free space on the drive it sits
  on, between 512 MB and 8 GB, and the least recently used entries are dropped
  once that is exceeded. What goes first is whatever is cheapest to recreate, so
  a dropped entry costs a moment of extra work rather than a full rebuild. Saved
  documents are never touched by this. Setting `SINDRI_CACHE_MAX_GB` overrides
  the budget for anyone who wants a specific size.

- **A saved `.sindri` file is now a container, and is much smaller.** Geometry
  used to be written into the document as text, which made files far bigger than
  the geometry in them and meant a part used twice was stored twice. A `.sindri`
  is now an archive holding the document and its geometry separately, with each
  distinct piece of geometry stored once. On the test documents the saved file is
  about a sixth of its former size.

  **Files you already have still open**, and are quietly upgraded to the new
  layout when you save them. The one thing to know before you update: a file
  saved by this build **cannot be opened by an older build of SindriCAD**. If you
  need to move a document back to an older version, keep a copy before saving it
  here.

- **"Each body separately" writes a folder.** Choosing to export each body to its
  own file used to scatter the files next to the name you picked, so choosing
  `parts.step` produced `parts-Body1.step`, `parts-Body2.step` and so on. The
  file the save dialog asked you to confirm overwriting was never actually
  written, which meant it was the only one that could not be overwritten: the
  files that were written replaced any existing ones of the same name without
  asking. The export now creates a folder named after your chosen file and puts
  the parts inside it, and if a folder of that name already exists it stops and
  says so rather than writing over what is in it.

  Body names that a filesystem cannot take are handled properly now too: very
  long names in non-Latin scripts are trimmed to fit, and names that Windows
  reserves, such as a body called "Con" or "Aux", no longer produce an
  unexplained failure on that platform.

- **STL and 3MF exports use one quality setting.** Untextured models took a
  different route out of SindriCAD from textured ones and were tessellated at a
  different setting. Both now use the same export quality. For most shapes the
  result is identical; for a strongly curved one, such as a torus, the exported
  mesh has roughly half as many triangles. The largest deviation from the true
  surface is 0.02 mm either way, which is far below what any printer can
  resolve, so this shows up as a smaller file rather than a visibly coarser part.

### Fixed

- **A drawn line ends where the cursor snapped, to the last digit.** A line's
  endpoint was rebuilt from its own length and angle when it was committed, even
  when neither had been typed, so every point the cursor caught on took a round
  trip out to polar and back, through a division by 180, a multiplication by pi
  and two trigonometric functions. It came back a few parts in a million out: a
  corner placed exactly on a grid intersection was stored as 5.999995816. The
  sketcher's exact reasoning all sits downstream of that. The lattice test
  allows a millionth and rejected it, so the grid half of the
  horizontal/vertical auto-constrain never fired on a drawn line at all and the
  three-degree guess had been carrying the whole feature on its own. Typed
  values are still reconstructed, because a number the user typed is the one
  that has to come true.

- **The last segment of a closed profile can carry a constraint now.** Closing a
  chain skipped the horizontal/vertical inference outright, on the good grounds
  that the closing segment's direction is not chosen, it is whatever is left
  between the two ends already placed, and guessing an intent from it invents
  one. Exactly on an axis is not a guess though, and the skip was the reason a
  closed thread profile came out of the sketcher with no constraint on it
  anywhere while its last segment stood perfectly vertical. It gets the exact
  rules and not the guess: on the lattice, or precisely on an axis, and nothing
  otherwise.

- **A point that lines up with a corner now lands on the grid too.** A guide
  answers one coordinate and the lattice answers either, and the two were never
  asked in the same breath: alignment returned as soon as it had anything to
  say, so the axis it had nothing to say about kept the raw cursor value even
  with a grid line a fraction of a pixel away. A thread profile drawn on a 1mm
  grid closed on a vertex at x = 20 exactly, up the first vertex's column, and
  y = 5.007223063281328, seven microns off a line that was on screen at the
  time and enough to leave the sketch reading 5.01. Both mechanisms were already
  per-axis; they compose now.

- **The snap ring stays the size of a snap ring.** It is a screen-sized marker
  held as world geometry, and its size was written only when the pointer moved,
  so any zoom that arrived without one, a wheel notch, the SpaceMouse, the
  ViewCube, left it at the millimetres it had. Wheeling in on the point it was
  standing on inflated it with everything else: fourteen notches took it from 6
  pixels across to 44, an orange disc sitting over the drawing. It follows the
  camera now, like the grid and the annotations around it. It also goes down
  when the pointer leaves the canvas, rather than staying where the cursor
  happened to exit.

- **No snap ring on empty grid while you are just looking.** With the select
  tool armed there is nothing to place, so a ring on a bare grid intersection
  or an alignment line was advertising a position that no click was going to
  put anything at. Under select it now marks only anchors on real geometry, an
  endpoint, a midpoint, a centre, which are the things a click there grabs.
  Every drawing tool still gets the whole lattice.

- **Sketch annotations are sized for where you are looking, not for the plane's
  origin.** A grid cell, an arrowhead, a dimension's stand-off are pixel
  quantities baked into world geometry, and the mm-per-pixel used to bake them
  was measured at the sketch plane's origin. Under an orthographic camera that
  is as good as anywhere; while a sketch is square to the screen the camera IS
  orthographic, which is why it never showed. Orbit out of the plane and the rig
  turns perspective, where mm-per-pixel falls off with distance, and a profile
  drawn 20mm out from its plane's origin was having its furniture sized for a
  point 20mm behind it, measured at better than 2x wrong on a mild orbit and
  worse the closer you get. It measures at the camera target now, which is what
  the model's own ground grid has always done.

- **Typing an angle at a climbing revolve now changes the revolve.** With the
  pitch arrow open, typing 600 into the angle box redrew the dashed helix and
  left the model as the 360 it was built as, so the number said one thing and the
  shape said another. A typed value now rebuilds the feature in place once the
  typing settles, so the thread on screen is the thread the boxes describe. The
  document is still only written when you press Enter, and dragging the arrow
  still previews with the dashed line rather than a rebuild per frame.

- **A Join that comes back smaller than it started now says what went wrong.**
  A union cannot remove material, so when the result is smaller than the body
  was, the boolean itself has failed, and the reason is almost always that the
  two shapes meet along a surface instead of crossing one another. That case was
  caught, but reported as "the profile is already inside the body", which is the
  one explanation a shrinking union cannot have. It now names the real cause and
  says to move the profile so it reaches into the body.

- **A slot cut into a face now removes material instead of nothing.** A closed
  sketch loop is pushed along the direction its own outline faces, and that
  direction comes from the direction the outline is drawn in. Slots are built
  right-hand side first, which makes them run the opposite way round from every
  other shape, so a slot was extruded out of the back of the plane it was drawn
  on. On a base plane through the origin the part is on both sides of the
  sketch, so the wrong direction still cut something and nothing looked amiss.
  On a face, where the material is on one side only, the same slot cut nothing
  at all and said so with "Cut removed nothing", which reads as a problem with
  the sketch rather than with its direction.

  A row of vent slots in the wall of a housing is the ordinary case, and it did
  not work. Any hand-drawn closed outline traced clockwise had the same
  problem, and now does not either: an outline is turned to face its own plane
  before anything is built from it.

- **An empty document now shows the grid and the origin instead of nothing.**
  With no geometry to frame, the view was pointed away from the scene entirely,
  so a new document looked like a black window with no way to tell what had
  gone wrong. It now settles on a hand-sized view of the origin, which puts the
  ground grid at a legible scale. This was never visible while SindriCAD opened
  on a built-in example part, and appeared as soon as it started empty.

- **Choosing a sketch plane from the Browser no longer disables every tool.**
  Answering "select a plane" by clicking the plane in the Browser tree, rather
  than in the 3D view, left the plane picker running underneath. From then on
  every tool that first checks whether another tool is busy, extrude, fillet,
  shell, press/pull, measure and section among them, did nothing at all when
  clicked, gave no message explaining why, and stayed that way until SindriCAD
  was restarted.

- **The Units dropdown is no longer white with grey text on the dark title
  bar.** Native controls, a dropdown and its popup list among them, are drawn
  by the browser engine rather than by SindriCAD, and they default to the light
  palette however dark the page around them is. The dropdowns are now told to
  use the dark palette, so the closed control, its list and its scrollbars all
  match the rest of the window.

- **The panels no longer paint over the timeline.** In a short window the
  browser, the 3D view and the inspector stretched to the height of whichever
  panel had the most content in it, ran past the bottom of the window, and
  covered the timeline underneath, hiding the buttons in the bottom-left corner
  with nothing to indicate they were still there. The panels are now bounded by
  the space they are given rather than by what is inside them.

- **Leaving a sketch clears its prompt.** The hint line kept telling you to
  click two corners and type a width long after the sketch had closed and the
  toolbar had switched back to solid tools, so the app was asking for something
  it had stopped listening for.

- **Starting a new document, or opening one, no longer leaves the old model on
  screen.** If a rebuild was still running, "New" emptied the document but left
  the previous model in the 3D view, said nothing about it, and hiding the body
  did not remove it, because there was no longer a body in the document to hide.
  On a large assembly the rebuild can run for minutes, and for all of that time
  the app looked broken. Replacing the document now clears the view and stops
  the build that belonged to the old one, so the new document appears straight
  away.

- **SindriCAD opens on an empty canvas.** It used to start by loading a built-in
  example part, so every launch began by building geometry you had not asked
  for, and "New" was the first thing most people pressed. Anything you were
  working on when SindriCAD last closed is still restored as before.


- **Exporting a large assembly now produces a file.** On an assembly of about
  3,000 parts, exporting to STEP wrote nothing at all. The export was working
  fine: it simply takes about a minute to write a file that size, and the
  watchdog that looks for a wedged geometry engine gives up after one minute. So
  the export was killed seconds before it finished, you were told the geometry
  engine had been restarted, and the file you asked for was never created.
  Export now gets a time budget scaled to the size of the document, the way
  import already did. The same assembly exports in about 48 seconds and writes a
  984 MB file.

- **Importing an OBJ file works.** OBJ was listed in both the Open and Import
  file pickers and failed every single time with a raw developer error, because
  the reader underneath only ever accepted STL and 3MF. OBJ files now import
  properly, including ones whose faces are quads or larger polygons.

- **A dense mesh no longer crashes the geometry engine.** Importing a detailed
  scanned or organic STL of around 150,000 triangles killed the geometry engine
  outright after about half a minute. Just below that size it did not crash, but
  it worked for two minutes before reporting that the model was not something
  SindriCAD can edit. Both cases are answered immediately now: the shape of the
  mesh is checked first, and a curved or organic surface that cannot become an
  editable model is refused in well under a second. Meshes that did import
  before are unaffected, including detailed prismatic parts with many holes.

- **A very large assembly now opens every time, and reopens in seconds.** The
  previous build could open a 356 MB assembly of about 3,000 parts, but only
  around two attempts in five. The others failed silently: the model never
  appeared, nothing was written to the log, and the app sat showing the previous
  document with no error to go on.

  The cause was the step that restores a previous build from the on-disk cache.
  On a document that size it took over two minutes, and it ran without reporting
  any progress, so the watchdog that looks for a stuck geometry engine assumed
  the worst and restarted it. That happened before the rebuild had printed
  anything at all, which is why there was never a message to find. The restore
  now reports progress as it works, and the identity check it spent almost all
  of that time on has been replaced with a far cheaper one, so the same step
  finishes in about two seconds.

  Reopening a document of that size went from roughly 48 seconds to under 11.
  Most of the rest of that saving is in the drawing data: on a large assembly it
  is now kept on disk between sessions, where before nearly all of it was thrown
  away and rebuilt from scratch on every open. Opening such a file for the first
  time is unchanged, and still takes a few minutes.

  Two other operations could fail the same silent way on an assembly of this
  size, checking for clashes and running a cut or join against thousands of
  bodies. Both now report progress instead of being mistaken for a hang.
- **The group names under the toolbar are no longer cut in half.** CREATE,
  MODIFY, CONSTRUCT and INSPECT were sitting in a toolbar of fixed height with
  slightly more content than would fit, so the bottom of the lettering was
  simply clipped. How much you lost depended on the font your system draws with,
  which is why it showed up on macOS and on Linux and was easy to miss
  elsewhere. Measured here at 7 pixels of a 13 pixel caption, so a little over
  half. The toolbar now takes the height its contents actually need, on every
  platform and at any window size, and still scrolls sideways when the window is
  too narrow for every tool. Reported from macOS and, separately, as
  [#10](https://github.com/MakerViking/sindricad/issues/10).

- **A circle diameter now takes a typed value even where the constraint solver
  will not start.** On a machine whose WebView2 refuses to run the sketch
  solver, typing a new diameter on a circle did nothing at all: no change, no
  message. Rectangles kept working, which made it look like a problem with
  circles specifically, and that is how it was reported. The cause is that a
  circle's diameter and a line's length are the only two dimensions applied by
  the solver rather than written straight to the shape, so they were the only
  two that vanished when it was missing.

  Both are now applied to the shape directly when there is no solver, and
  SindriCAD says once that it has done so. The dimension is still recorded, so
  it drives the geometry properly as soon as the solver is available, and a
  sketch made this way is no different from one made on a working machine.

  If you see the message about the solver not starting, updating the Microsoft
  Edge WebView2 Runtime is still the real fix: without it, dimensions do not
  hold when other geometry moves.

- **A long export is no longer cut off partway.** Exporting, checking for
  clashes, and projecting geometry each had two minutes to finish, whatever the
  document. A large assembly can legitimately need longer, and the failure fed
  itself: giving up restarted the geometry engine, which discarded the cached
  work, so every retry started from cold and hit the same wall. These now run
  for as long as they are making progress, and are only stopped if the geometry
  engine genuinely gets stuck, which is now noticed in one minute rather than two.

- **Running out of memory says so.** A file too large for the machine's memory
  ended with the operating system killing the geometry engine, which SindriCAD
  could only report as "the geometry kernel crashed". That sent people looking
  for a fault in their model when there was none. The cause is named now, before
  the work starts.

- **Stopping an export is no longer reported as a failure.** Pressing Stop
  produced an error dialog reading "Export failed: cancelled", which is your own
  action handed back to you as a problem. It now just stops.
- **The geometry engine starts on Windows machines whose font folder holds a file
  it cannot read.** Starting SindriCAD could fail outright with "the geometry
  engine could not start on this computer", and the message blamed your
  installation, which was wrong and left nothing to act on. The real cause was
  one file in `C:\Windows\Fonts`. The geometry library scans that folder the
  moment it loads, and a single font it cannot parse took the whole engine down
  with it: either a font collection saved under a plain `.ttf` name, or an old
  bitmap font that is not really a font file at all. Both are ordinary things to
  have on a Windows install, and neither has anything to do with your model. The
  scan now skips a file it cannot read instead of giving up, and names the
  skipped file in the engine log. Reported by four people across four builds.

- **An ordinary mouse is no longer mistaken for a 3D mouse.** SindriCAD looks for
  a 3Dconnexion SpaceMouse at startup, and 3Dconnexion's older devices share a
  manufacturer id with every Logitech mouse and keyboard ever made. On a machine
  where the system does not say what a device is for, SindriCAD trusted that id
  alone, opened whatever it found and fed the result to the camera, so moving an
  ordinary mouse could spin the model. It now asks the device itself what it is
  and ignores anything that does not declare itself a multi-axis controller. A
  real SpaceMouse is unaffected, including models not known by name.

  The list of what was found is also recorded reliably now. It was being gathered
  before the window existed and then thrown away, so a bug report about a 3D
  mouse arrived with no trace of any hardware in it.

- **The AppImage starts on distributions that ship a current WebKit.** It carried its
  own copy of WebKit and the GTK stack around it, and on a system whose own WebKit is
  newer, that bundled copy killed its rendering process the moment the app launched. The
  window opened and stayed blank, with nothing in the log to explain it
  ([#3](https://github.com/MakerViking/sindricad/issues/3)). The AppImage now uses the
  WebKit your distribution ships, the same as the `.deb` and `.rpm` always have, and it
  is about 100 MB smaller for it. **It is no longer fully self-contained:** a system
  without WebKitGTK 4.1 and libsoup 3 installed needs them added first. The
  [Requirements](https://github.com/MakerViking/sindricad#requirements) section of the
  README lists what each build needs, and now carries a confirmed NixOS recipe.

  Thanks to [@boustanihani](https://github.com/boustanihani) for reporting this and
  for sticking with it through several rounds of diagnostics. The detail that
  cracked it came from those reports: the `.deb` worked where the AppImage did
  not, on the same machine and the same build. The fix is confirmed on NixOS
  25.05, and the `appimage-run` configuration it needed came back with that
  confirmation, which is what the README recipe is built from.

- **A window that opens without its interface now says so.** If the app failed to
  load its own page, the result was a blank window and no explanation anywhere.
  The geometry engine logs happily right up to "LISTENING 8765" above it, so the
  log read like an engine fault when it was nothing of the kind, and a report of
  it took days to place ([#3](https://github.com/MakerViking/sindricad/issues/3)).
  The app now waits twelve seconds for the interface to start, and if it has not,
  writes that plainly to `sidecar.log` along with the fact that the geometry
  engine is not the problem. This changes nothing when the app starts normally.

- **SindriCAD starts on machines with Nvidia graphics.** On Linux with the Nvidia
  driver, the window process could crash inside the driver the moment the app
  launched, before anything was drawn, so SindriCAD quit with no window and no
  message at all ([#6](https://github.com/MakerViking/sindricad/issues/6)). The
  crash comes from one specific way WebKit hands rendered frames to the window,
  and that path is now switched off when an Nvidia driver is present. Other
  graphics drivers are unaffected and keep it. The 3D viewport is still drawn by
  the GPU, but frames take a slower route to the window without it, so a heavy
  model may not feel quite as smooth on Nvidia as it otherwise would. If your
  machine does not need the fix, starting SindriCAD with
  `SINDRICAD_NO_GPU_WORKAROUND=1` leaves the setting untouched.

- **A model too large for the geometry engine now says so, instead of looking
  like a broken connection.** Opening a very large file could produce a model
  bigger than the geometry engine accepts in one message. The engine responded by
  closing the connection, and because the oversized body stayed in the document,
  every following rebuild closed it again, so the app sat there reporting
  "geometry engine connection lost" with no hint that the file was the problem
  ([#4](https://github.com/MakerViking/sindricad/issues/4)). The size is now
  checked before anything is sent, and the message names both the size of the
  model and the limit. That limit is on a single message rather than on the file
  you opened, and it is a different one from the import size described above.
  Now that geometry no longer travels inside the document, a model is much less
  likely to reach it.

- **A second copy of SindriCAD no longer breaks the first one's geometry engine.**
  Opening the app twice started two engines, and the second could not take the
  port the first was already using, so it died and the app reported "The geometry
  engine crashed (exit code 1)" with nothing pointing at the real cause. Launching
  SindriCAD again now brings the window you already have to the front instead of
  starting a second copy. If the port is unavailable for any other reason, the
  message now names the port and says what to do about it rather than blaming the
  geometry engine.

- **The geometry engine starts on NixOS, and anywhere else the environment
  points its runtime somewhere else.** Running the AppImage through
  `appimage-run` exports a variable pointing at the AppDir, and the bundled
  runtime inherited it, went looking for its standard library in the wrong
  place and died with "No module named 'encodings'" before running a line.
  The app then opened with a dead engine
  ([#3](https://github.com/MakerViking/sindricad/issues/3)). The sidecar's
  bundled runtime no longer picks up an inherited environment that pointed it
  elsewhere. Packages installed into the user's own environment are also kept
  off its path now, so a mismatched dependency in a home directory can no
  longer shadow the bundled one.
- **An engine crash now says how it died.** The message read only "The geometry
  engine crashed", and the exit status went to standard error, which a packaged
  build discards. So it never reached `sidecar.log`, the file a bug report
  attaches, and a report of a crash could not distinguish a fault in the geometry
  kernel from the system killing the process for using too much memory. On Linux
  and macOS the status is `None` for every signal death, which is precisely those
  two cases. The crash and its signal are now written to `sidecar.log`, and the
  message names the cause ("killed by SIGSEGV (11), geometry kernel fault"), so
  even a screenshot of it is enough to triage from.
- **A bug reported from inside the sketcher now carries the sketch.** An open
  sketch lives in the sketch session, not in the document, until you finish it,
  and the report attached the document. So a report filed while sketching
  carried a stale sketch, or an entirely empty document when the sketch was the
  first thing in the file, which is what happened to a dimension report on
  2026-08-02. Reports now include the sketch as it stands, and say that one was
  open, how much was in it, and whether it was new or an edit. That last part is
  recorded even when the document is not attached, since it tells you the repro
  starts by opening a sketch.

## 0.1.81 (2026-08-03)

### Changed

- **Waves is its own texture kind.** Faceted `waves` and `ribs` were producing
  byte-identical geometry: both height functions returned the same trapezoid, so
  a relief the UI names and stores separately drew exactly the other one. Faceted
  waves is now a sine polyline with eight joins per period, a rounded undulation
  against ribs' flat-topped prisms. **Existing waves documents rebuild and change
  shape.** Waves under the faceted profile takes no Land/Sharp parameter, and the
  texture panel hides that field rather than showing a control that does nothing.
- **README reorganized.** It read as Linux-only in three places and buried the
  installers two thirds of the way down. There is now a "Get it" section near the
  top, a section nav bar, per-platform install steps folded into collapsible
  blocks, and the architecture notes moved down with the other reference
  material. Offset Face, Thicken and BREP import were missing from the feature
  list and have been added.

### Added

- **Dimensions can be deleted.** Right-click a dimension for "Delete dimension",
  or select one and press Delete. Dimensional constraints draw as value badges
  rather than constraint glyphs, and the glyph click was the only delete path, so
  an unwanted or duplicated dimension used to be permanent unless you deleted the
  geometry under it. A circle's diameter badge is a property of the circle rather
  than a constraint, so it offers the action disabled instead of silently doing
  nothing.

### Fixed

- **A sketch made on a face now shares the model's grid.** The sketch plane was
  anchored on the face's own centroid, which is derived from the mesh and snaps
  to the nearest triangle centre, so it sat an arbitrary fraction of a millimetre
  off. Grid snapping rounds in plane-local coordinates, which gave every
  sketch-on-face a lattice of its own: draw one sketch snapped to the grid,
  extrude it, sketch on the new face, and the first sketch's centre was no longer
  on grid. The origin is now the global origin projected onto the face's plane,
  the same rule offset and datum planes already used, so every plane parallel to
  a base plane shares one grid. Existing documents are unaffected, since a
  sketch's plane is stored explicitly and never recomputed.
- **Dimensions can be edited without leaving the dimension tool.** The tool
  re-arms after every commit so you can dimension a whole sketch in one go, but
  labels and constraint glyphs only accepted clicks in the select tool. Anyone
  who finished dimensioning and tried to correct a value found every label inert,
  with no cursor change to explain why. Labels and glyphs are now live in the
  dimension tool as well, and dimensioning still gets the clicks it needs: a
  click that lands on geometry, or one made while a dimension is part-placed,
  goes to the tool rather than the label.
- **Double-clicking a dimension always opens its editor.** A label that sits on
  top of the geometry it measures used to lose every click to the pick
  underneath, which could leave it permanently uneditable.
- **"Open in OrcaSlicer" now works on Windows and macOS.** The default slicer
  path had no per-platform branching, so every install pointed at a Linux
  AppImage under the user's home directory. On Windows and macOS that file
  cannot exist, and since nothing in the UI writes a settings file, the default
  was the only value and the handoff was dead. SindriCAD now looks in the usual
  install locations per platform and picks the first that exists. Orca's preset
  directory was wrong in the same way and follows the same rule.
- User presets are recognised on Windows again. The check for "is this the
  user's own preset" matched the substring `/user/`, which no Windows path
  contains, so user presets were treated as system ones and lost their
  preference during preset selection.
- The texture documentation claimed every pattern closes on itself at any angle.
  Ribs and waves do; the 2D lattices (knurl, hexagon) close only at multiples of
  90 degrees, which is a property of the geometry rather than a bug.

### Security

- **postcss 8.5.15 to 8.5.25** ([GHSA-r28c-9q8g-f849](https://github.com/advisories/GHSA-r28c-9q8g-f849),
  high). A crafted `sourceMappingURL` comment could walk out of its directory and
  disclose the contents of any `.map` file on the machine running the build. This
  is a build-time dependency and the build parses no untrusted CSS, so shipped
  applications were never exposed.
