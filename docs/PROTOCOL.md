# Engine wire protocol

The frontend and the geometry engine (`crates/fundacad-engine`, `crates/fundacad-geom`)
talk JSON messages and binary reply frames. It is a request/response protocol: every
request carries a client-generated `id`; every terminal reply echoes that `id`.
Concurrent calls are matched by `id`, not by ordering.

This document describes the wire shapes as implemented by the engine (the dispatch in
`crates/fundacad-engine/src/lib.rs` and `crates/fundacad-geom/src/jobs.rs`) and consumed
in `src/geometry/client.ts`. If the two ever disagree, the code is the source of truth,
update this file to match it, not the other way around.

Two transports carry the same messages:

- **Tauri IPC**, in the app. The engine is a worker process of the same executable
  (`fundacad --engine`) and talks to the app's supervisor (`src-tauri/src/engine.rs`)
  over stdio, one message per `[u32 LE payload_len][u8 kind][payload]`, kind `1` for
  UTF-8 JSON text and `2` for a binary reply frame, no handshake or token
  (`crates/fundacad-protocol/src/stdio.rs`, `docs/ENGINE.md` section 2.1). The
  supervisor relays every message to the webview on one channel with the kind byte in
  front (`IpcTransport` in `src/geometry/transport.ts`).
- **A loopback WebSocket**, `ws://127.0.0.1:8765`, served by `fundacad-engine --ws` (and
  `fundacad --engine --ws`) for `npm run dev` in a browser, the e2e scripts and the MCP
  server's private engine, and by the app's own engine for a live session.

The sidecar this protocol was first written for lives on the `legacy` branch.
Where its behavior differed from this engine's, the difference is recorded there.

## Connecting

Over the WebSocket, the URL carries a shared secret as a query parameter:

```
ws://127.0.0.1:8765/?token=<token>
```

`fundacad-engine --ws` takes the token and port from `FUNDACAD_ENGINE_TOKEN` and
`FUNDACAD_ENGINE_PORT` (the retired `FUNDACAD_SIDECAR_*` names still answer), or mints a
token and prints `TOKEN <t>` on its first line. A browser in development passes it on the
page URL, `http://localhost:5173/?token=<t>`. The app's live session port has its own
per-launch token, written to `session.json` for the MCP server (docs/MCP.md). A
connection missing or misquoting the token, or one whose `Origin` header isn't the Tauri
webview / dev server, is closed with WebSocket close code 1008. There is no
unauthenticated mode. Over Tauri IPC there is no token: only the app's own webview can
reach the supervisor.

## Request envelope

```jsonc
{ "id": "<client-generated string, e.g. a UUID>", "op": "<op name>", "doc": "<document session id>", /* op-specific fields */ }
```

`doc` names the open document the request works for (the app sends its document session's id, third after `id` and
`op`, so the desktop relay reads it from the request's first bytes). It is optional: a request without it belongs to
the document `""`. The held document a delta rebuild patches is kept per connection and `doc`, and `doc_end` ends
every job of one `doc`. App wide ops (`ping`, `cancel`, `listFonts`, `tessellateText`, `session_release`,
`session_state`, `session_leave`, `session_guide`, `session_ask`, `session_answer`) carry no `doc`. `doc_end` names the `doc` it ends, and
`session_host` and `session_propose` name the live session's document, never a job's.

## Reply envelope

A **terminal** reply always has the same top-level shape:

```jsonc
// success
{ "id": "<matching id>", "ok": true, "result": { /* op-specific */ } }
// failure
{ "id": "<matching id>", "ok": false, "error": { "message": "...", "feature_id": "...", "code": "..." /* both optional */ } }
```

`rebuild` and `computeAll` additionally stream **non-terminal progress frames** with no
`ok` field, see "Progress frames" below; a client must not resolve a pending call on
one of those.

## Ops

### `rebuild`

Rebuilds the document and returns tessellated geometry. Supports two request shapes:

**Full send** (first call, or after a resync):
```jsonc
{ "op": "rebuild", "id": "...", "document": { /* CadDocument */ }, "revision": 1,
  "tolerance": 0.1, "known": { "<bodyId>": "<etag>", ... } }
```

**Delta send** (the engine already holds a document from a prior full send):
```jsonc
{ "op": "rebuild", "id": "...", "baseRevision": 1, "revision": 2,
  "ops": {
    "length": 5,               // truncate/pad the held feature list to this length
    "set": [[2, { /* feature */ }], ...],  // [index, feature] pairs that changed
    "parameters": { /* optional, only when changed */ },
    "bodyVisibility": { /* optional, only when changed */ }
  },
  "tolerance": 0.1, "known": { "<bodyId>": "<etag>", ... } }
```

`tolerance` defaults to `0.1` server-side if omitted. `known` maps body id -> the etag
of the mesh payload the client already holds, for the per-body cache described below.

Reply `result` is one of:

- **Resync needed**, the worker doesn't hold a document at `baseRevision` (first
  connection, worker respawn, or a missed message): `{ "resync": true }`. The client
  must retry with a full send.
- **Nothing built yet** (e.g. only sketches, no solid): `{ "protocol": 2, "bodies": [], "bbox": null }`,
  plus whichever of `bodyIds`/`datumPlanes`/`sketchPlanes`/`datumMarks` below apply, since
  none of those four needs a solid to resolve (a document can be nothing but datum planes).
- **Built** (protocol v2, per-body payloads, see below):
  ```jsonc
  {
    "protocol": 2,
    "bodies": [ /* one entry per live body, full payload or "unchanged" stub */ ],
    "bbox": { "min": [x,y,z], "max": [x,y,z] },
    "bodyIds": { "<feature id>:<index>": "<body id>", ... },        // optional, see below
    "diagnostics": [ /* selector resolutions worth reporting; see below */ ],
    "datumPlanes": { "<datumPlane id>": { "origin": [..], "normal": [..], "xdir": [..] } },
    "sketchPlanes": { "<sketch id>":     { "origin": [..], "normal": [..], "xdir": [..] } },
    "datumMarks": { "<datum id>": { "origin": [..], /* ... */ } },   // optional, see below
    "projectionUpdates": [ /* the lenient sibling of projectGeometry; see below */ ],  // optional
    "featureError": { "message": "...", "feature_id": "...", "code": "..." },   // optional
    "featureErrors": [ { "message": "...", "feature_id": "...", "code": "..." }, ... ],  // optional
    "skippedFeatures": [ { "feature_id": "...", "type": "...", "message": "unknown feature type: ..." } ]  // optional
  }
  ```

  `bodyIds` is a body's id remembered against where it came from (the feature that made
  it, and which of that feature's bodies it was, `crates/fundacad-core/src/body_ids.rs`), so switching
  off, failing or reordering a feature leaves every other body's id alone; a document
  with no map yet is numbered by position, once, the same as before the map existed.
  It is present only when it changed from the document's own `bodyIds`, and the
  frontend writes it straight back so the next rebuild sees the same ids again.
  `datumMarks` is `datumPlanes`'s sibling for datum axes and points that
  FOLLOW geometry (an axis anchored to an edge), present only for the ones that moved,
  the same fallback rule as `sketchPlanes`. `projectionUpdates` is the automatic,
  LENIENT refresh of a sketch's `"projected"` entities against `projectGeometry`'s
  cached sources; it rides along only when the refresh found a real change, and unlike
  `projectGeometry` itself it never refuses an ambiguous match outright, it keeps the
  last good shape and flags the entity stale instead.

  `datumPlanes` and `sketchPlanes` say where the build actually PUT each plane, for
  features anchored to a body face. The feature's own `plane` is the cache written at
  pick time, and once the face moves the two part company, so a client that draws from
  the cache draws the sketch at the old position while the geometry cut from it lands
  at the new one. `datumPlanes` carries every datum and has its `offset` already
  applied; `sketchPlanes` carries only the sketches that MOVED, so an absent id means
  the cache is still right. Both are display state and are never written back into the
  document.
  `featureError`/`featureErrors` are present only when one or more features failed and
  were recorded as no-ops; the geometry that *did* build is still returned (a failing
  feature never blanks the whole model). `featureError` is the most-downstream failure,
  for a single-line banner; `featureErrors` carries all of them.

  `skippedFeatures` lists the features whose type neither the engine nor a plugin on
  disk knows, typically from a file a newer FundaCAD wrote. They are left out of the
  build without being an error: the reply is a successful one, with or without bodies,
  and the features after them build on what exists. With no bodies, a reply that lists
  skips still carries `featureError` and `featureErrors` rather than turning into a
  failed one. It is present whenever the list is not empty. A feature of a type a plugin
  declares but cannot run is an error instead, since the user can fix that. An error on
  a feature that names a skipped one, or a body only a skipped one made, ends with
  `(<name> is from a newer version of FundaCAD and is not built here)`, `<name>` being
  the skipped feature's `name` or else its id, and drops advice the user cannot follow
  ("fix that sketch first", "no longer exists" becomes "was not built").

  `diagnostics` is omitted when empty, but when present it is **complete for the whole
  document**, an incrementally-resumed rebuild replays the diagnostics of its cached
  prefix rather than reporting only the features it re-ran. Clients may rely on that:
  the "Re-pick face" repair is offered only when the build carries a repairable entry,
  so a partial array would silently withdraw a repair path on exactly the documents
  that need it. (Before 0.1.70 the array *was* partial, a resumed build re-reported
  every error with zero diagnostics.)

  A diagnostic may carry a machine-readable **`code`** beside its human `reason`:
  `ambiguousReference` (the selector matched several candidates), `referenceNotFound`
  (it matched nothing), `planeTilted` (a face-anchored plane's face is no longer
  parallel, so the plane kept its cached placement), `sealedVoid` (a Cut closed a
  cavity inside a body instead of reaching its surface) and `partialCut` (a Cut the
  kernel only made with its tool in slices, where no second slicing confirmed how much
  it removed, so part of the tool may be left uncut). Adding a code is a pure addition,
  an unrecognized one must read as "unclassified", and the prose match on `ambiguous
  nearest pick` is still honored, so an engine older than the field keeps its repair
  affordance. The first two are repairable by picking a face; `planeTilted` is not,
  because the candidate filter is taken against the cached normal and re-picking the
  same tilted face reproduces the same diagnostic; neither is `sealedVoid`, which
  describes a RESULT rather than a resolution and has no reference to re-pick, nor
  `partialCut`, for the same reason.

  An advisory (`lossy: false`) says in its `reason` what a feature left behind, on the
  feature that did it and once, not on every feature after it. Its `code` is
  `bodySplit` (a cut left a body in more pieces), or one of the four ways a solid body
  stops being a closed solid that faces outward: `openShell` (edges that bound only one
  face), `nonManifold` (an edge shared by more than two faces), `flippedFaces` (two
  faces that disagree about which side is inside) and `insideOut` (closed, and all of
  it facing inward). A cut, a join or a measurement of such a body can come out wrong
  without failing, which is why the build says so. A body with no solid in it at all
  is `notSolid`, said only when the feature was meant to give a solid and the bodies
  it worked on were closed solids facing outward: an import that does not close, a
  copy of a surface, and a surface a later feature was handed and passed on (what a
  thicken starts from) are surfaces on purpose and say nothing. `patchMisses` comes
  once per edge of a `fillSurface` loop that does not reach its continuity, measured
  on the made surface: `edge` is a selector of that edge, and `slopeOff` the largest
  miss in degrees where the slope is off, absent where only the curvature is.
- **Fatal**, nothing built at all: `{ "error": { "message": "...", "feature_id": "..." } }`.
- **Stalled worker**, one operation ran past the stall timeout (60 s of no build
  progress): the engine returns
  `{ "error": { "message": "one operation stalled for over N s, the geometry kernel was restarted; progress up to the last checkpoint is kept" } }`
  and then ends itself with exit code 75 when another process started it and starts it again (the app's worker, the
  app's live engine and the one a private MCP session starts). An engine on `--ws` that nobody owns abandons the job
  thread instead, which keeps its wedged call and never takes another job, while a fresh thread takes the queue. Ops with a bounded cost keep a wall clock
  instead (25 s, 180 s for `generateShape`) and answer
  `{ "error": { "message": "operation timed out, geometry too complex or degenerate" } }`.
- **Crashed worker**: `{ "error": { "message": "the geometry kernel crashed on this operation" } }`.

#### Per-body payload (protocol v2)

Each entry in `bodies` is either an **unchanged stub**:
```jsonc
{ "id": "b1", "name": "Body1", "etag": "3f9a...", "unchanged": true }
```
or a **full payload**, when the client's `known` etag for that body is stale or absent:
```jsonc
{
  "id": "b1", "name": "Body1", "etag": "3f9a...",
  "positions": [ /* flat float array, xyz per vertex */ ],
  "normals": [ /* flat float array, one per vertex; omitted, not null, when the tessellator kept none */ ],
  "indices": [ /* flat triangle index array */ ],
  "faceIds": [ /* per-triangle face id, local to this body */ ],
  "faceOwners": [ /* per-face owner id or null, for feature highlighting */ ],
  "edges": [ { "points": [...], "body": "b1", "smooth": true, "curvature": [0.065, 0.052] } ],  // "smooth" present only when the edge's two faces meet tangentially; "curvature" only when a face curves across the edge, per mm of radius then per mm of chord (the first times the radius a chord sized fillet makes there): a G2 or G3 fillet there takes up that curvature, and fits smaller sizes only, once the one for its size type times its size reaches 1e-6, 1e30 when unreadable or the edge has three or more faces. A binary frame packs it as "curvature": [[edge index, per radius, per chord], ...]
  "faceCount": 12,
  "fault": "is not a closed solid, 4 of its edges bound only one face, so it has no inside"
}
```
`fault` is present only for a body that is not a closed solid facing outward: an
open shell, an edge shared by more than two faces, faces that disagree about which
side is inside, an inside out solid or a surface. It says why, worded to follow the
body's name, in the same words as `inspect`'s `fault` (plus `"is inside out, its
faces point into the material"`, which inspect turns over to answer instead). The app
shows it in place of the body's volume and mass. A sound body's payload has no such key.

`nodeRef` (an imported part's `"<import feature id>/<manifest node index>"`),
`faceColors` (a packed per-face color string) and `partColor` (a whole-body hex
color) are optional envelope fields that can appear on EITHER shape, stub or full,
since a body's own mesh not changing does not mean its coloring didn't; they are
kept out of the etag below for the same reason.

The client (`Geometry.assemble()` in `src/geometry/client.ts`) keeps the last full
payload per body id and merges stubs + full payloads into one flat mesh (vertex/index/
faceId offsets rebased per body), reproducing the pre-v2 single-mesh `RebuildReply`
shape for the rest of the app. If a stub's etag doesn't match anything the client is
holding (e.g. state lost across a worker respawn), `assemble()` returns `null` and the
client resyncs with one full request.

`etag` only ever needs to compare equal, its VALUE carries no meaning to the client.
The engine hashes the payload itself (blake2b-128 of
`positions`/`normals`/`indices`/`faceIds`/`edges` and every other payload field, such as
`faceOwners`, `bbox` and `fault`, 32 hex digits, envelope fields like
`id`/`name`/colors excluded), so identical geometry gets the same etag even across a
worker restart that emptied every cache, not just within one running worker's.

### `computeAll`

MCAD-style "Compute All": bypasses every cache layer (the engine's RAM prefix cache,
mesh cache, and disk checkpoints/blobs) before doing one cold full rebuild. Always a
full send, never a delta:

```jsonc
{ "op": "computeAll", "id": "...", "document": { /* CadDocument */ }, "revision": 2, "tolerance": 0.1 }
```

Reply shape is identical to `rebuild`'s built/fatal cases above (protocol v2, no
resync case since this is always a full send). Streams the same progress frames.

### `blendFit`

A rebuild asked for with `"draft": true` refuses a fillet or chamfer that does not fit without searching for the
size that would: its error carries `"searching": true`, with no `code` and no advice on the size where the search
decides them, and the result `"draft": true`. The same rebuild without `draft` does the search, and this op does it
for a document that is no longer the open one:

```jsonc
{ "op": "blendFit", "id": "...", "document": { /* CadDocument */ }, "feature": "<feature id>" }
```

Reply: `{ "refusal": { /* as in featureErrors */ } }`, or `{}` when the feature builds. A cancel stops the search.

### `export`

Rebuilds (from the warm in-worker cache, not a cold rebuild) and writes one file.

```jsonc
{ "op": "export", "id": "...", "document": { /* CadDocument */ },
  "format": "step" | "stl" | "3mf" | "glb" | "obj",
  "path": "/abs/path/out.step", "body": "<bodyId>", "separate": false,
  "palette": [ { "color": "#rrggbb" }, ... ],    // optional, GLB and OBJ per-body color slots
  "bodyColors": { "<bodyId>": 0 },               // optional, body id -> palette index
  "mesh": { "surfaceDeviation": 0.02, "normalDeviation": 17.2,
            "maxEdgeLength": 0, "unit": "mm", "binary": true } }   // optional
```

`body` (export just one body) and `separate` (write every live body to its own file, in
a NEW SIBLING FOLDER named after `path`'s own stem, not `<base>-<name>.<ext>`) are
optional. `palette`/`bodyColors` matter only for `glb` and `obj`, and there only for
a body that wears no material of the document (`bodyMaterial`, `faceMaterials`): one absent from
`bodyColors`, or given an out-of-range index, falls back to palette slot `0` if one
exists, else no color override. A material brings its color, metalness, roughness, emission and
the pictures laid by the mesh's own texture coordinates. `obj` writes an `.mtl` file and the
pictures next to `path`, replacing files of those names only when `path` itself exists already. `mesh` fields are each independently clamped rather
than rejected: `surfaceDeviation` mm in `[1e-4, 10]` (default `0.02`, the largest gap
between the body and a facet), `normalDeviation` degrees in `[0.5, 90]` (default about
`17.2`, i.e. `0.3` rad, the largest angle between neighboring facets), `maxEdgeLength`
mm in `[0, 1e6]` (`0` disables the post-pass), `unit` one of `mm|cm|m|in|ft` (default
`mm`, divides mesh-format positions only, STEP always writes native millimeters), and
`binary` (default `true`, STL only, 3MF and GLB have no ASCII form). STL, 3MF and GLB
are all hand-rolled writers, not an OCCT exporter, so a
plugin-textured body's per-face color survives on those three formats; STEP goes
through XCAF (`STEPCAFControl_Writer`), which is why textured bodies lose their surface
detail there (see the warning below). The STEP writer additionally stamps the file's
`FILE_NAME` originating-system field as `"FundaCAD"`.

Reply:

```jsonc
{ "path": "/abs/path/out.step" }                       // default / single-body
{ "path": "/abs/path/out", "paths": ["...", "..."] }   // separate: "path" is the new FOLDER
{ "path": "...", "warnings": [{ "message": "...", "feature_id": "...", "code": "..." }] }
```

Export is "export what built": a feature failure never blocks exporting the bodies that
did build; only zero live bodies is a hard `{ "error": {...} }`. A `warnings` entry can
also carry no `feature_id` at all, raised by the export itself rather than by a
feature: STEP export with a plugin-displaced (textured) body present ("surface
displacement from a plugin is not represented in STEP exports"), or a mesh export past
500,000 triangles but under the 10,000,000-triangle hard cap ("export is very dense (N
triangles)"); past the hard cap it is instead a hard `{ "error": {...} }` naming the
count. `separate` into a folder that already exists is also a hard error naming it.

### `exportWith`

Rebuilds, meshes every live body at export grade (with the same triangle budget as
`export`), and hands the meshes to an exporter a plugin's geometry component
registered (docs/PLUGINS.md). What the file looks like is the plugin's.

```jsonc
{ "op": "exportWith", "id": "...", "document": { /* CadDocument */ },
  "path": "/abs/path/out.ext",
  "exporter": "<name the plugin registered>",
  "options": { /* passed to the exporter verbatim, capped at 256 KiB JSON */ } }
```

A missing or overlong `exporter`, or `options` failing the size/type check, replies
`{ "error": { "message": "exportWith: bad exporter" } }` (or `bad options`) before any
rebuild runs. An exporter no installed plugin provides is an error naming it.
Otherwise the reply matches `export`'s shape (`path` + optional `warnings`), plus an
optional `info` object the exporter chose to report.

Plugin geometry runs in WebAssembly components inside each plugin, sandboxed by the
engine's plugin host (`docs/ENGINE.md` section 2.3).

### `topology`

One body's faces in plain numbers and which faces each wire edge joins, for a list that
describes them in words. It is `inspect` without selectors, neighbors and whole body
measures, so it costs much less, and it adds a flat face's size, a round face's length
and hole or boss. Rebuilds through the same warm cache. It beats the job's heartbeat and
stops on `cancel` between faces.

```jsonc
{ "op": "topology", "id": "...", "document": { /* CadDocument */ },
  "body": "body1",        // required, an id or a name
  "faces": [3],           // optional, only these faces, and no edgeFaces
  "maxFaces": 200000 }    // optional
```

Reply:
```jsonc
{ "body": "body1", "faceCount": 9,
  "faces": [
    { "i": 0, "surface": "plane", "area": 2400.0, "centroid": [x,y,z],
      "normal": [0,0,1], "size": [60.0, 40.0] },
    { "i": 7, "surface": "cylinder", "area": 628.319, "centroid": [x,y,z], "axis": [0,0,1],
      "radius": 5.0, "length": 20.0, "wraps": true, "concave": true },
    { "i": 3, "surface": "cone", "area": 90.1, "centroid": [x,y,z], "axis": [0,1,0],
      "semiAngle": 0.52, "length": 8.0, "wraps": true, "concave": false },
    { "i": 4, "surface": "sphere", "area": 50.2, "centroid": [x,y,z], "radius": 2.0, "concave": false },
    { "i": 5, "surface": "torus", "area": 44.0, "centroid": [x,y,z], "axis": [0,0,1],
      "major": 9.0, "radius": 1.5, "wraps": true, "concave": false },
    { "i": 8, "surface": "bspline", "area": 412.0, "centroid": [x,y,z] }
  ],
  "edgeFaces": [[0, 3], [3, 4], [7]],  // one per wire edge of this body, in wire order
  "truncated": { "faces": 1234 },      // only when a cap was hit
  "errors": [ { "message": "...", "feature_id": "..." } ] }
```

- `i` is the face's number in the mesh's `faceIds`, so `faceStart + i` is its id in the
  viewport. `faceCount` counts every face of the body, where the mesh's own `faceCount`
  stops at the last face with triangles, so a row can have no triangles to pick.
- `surface` is `plane`, `cylinder`, `cone`, `sphere`, `torus`, `bspline` or `other`. A face
  gives only the facts of its surface, and a reference scan's one face has no more than `i`,
  `surface` and maybe `area`.
- `centroid` is the middle of the face's area, which for a whole bore is on its axis. This
  is not `inspect`'s `centroid`, which is a point on a curved face.
- `normal` is outward, and only on a plane. `axis` is a line, its sign means nothing.
- `size` is `[long, short]` of the smallest area rectangle around the boundary in the
  face's plane, so a rectangle turned in its plane or a slanted face reads its true sides.
  A curved outline can read up to about 0.0002 mm small.
- `length` is how far the boundary spreads along `axis`.
- `concave` is true where the material lies away from the axis or center, a bore or a
  pocket. `radius` on a torus is its tube, `major` its ring.
- `edgeFaces` lists a seam's one face once, and holds every wire edge whatever `maxFaces`
  says. It can name a face past the cap.
- `faces` is sorted and a number past the last face is left out, since a number can go
  stale when the document changes. A `faces` that is not a list of whole numbers, a missing
  `body` or an unknown one is an `error`, and so is an empty document, which has no body.

### `bodyOutline`

The bodies drawn flat, hidden lines apart, for a technical drawing.

```jsonc
{ "op": "bodyOutline", "id": "...", "document": { /* CadDocument */ },
  "views": [{ "from": [0, -1, 0], "up": [0, 0, 1] }],  // 1 to 24, the side looked from and what is up
  "bodies": ["body1"],      // optional, default every body
  "hidden": true,           // optional
  "tolerance": 0.05 }       // optional, for curves that are no line, circle or arc

{ "id": "...", "ok": true, "views": [{
    "visible": [["line", 0, 0, 40, 0], ["circle", 10, 10, 4]],
    "smooth": [["arc", 0, 0, 5, 0, 1.5708]],  // center, radius, start and sweep in radians, counterclockwise
    "hidden": [["poly", 0, 0, 1, 2, 2, 3]],
    "centers": [[10, 10, 4]], "axes": [[10, -1, 10, 21]],
    "bounds": [0, 0, 40, 20], "exact": true }],
  "bodies": ["body1"], "errors": [] }
```

Coordinates are model millimeters, y up, the model's origin at 0, 0. `exact` is false when a body has too many faces
for the exact projection.

### `interference`

Pairwise interference (clash) check among the document's live bodies. Display
only: the result never enters the document or undo history.

```jsonc
{ "op": "interference", "id": "...", "document": { /* CadDocument */ },
  "clearance": 0.2 }   // optional, mm: turns on the near-miss pass below
```

Reply:
```jsonc
{ "pairs": [
    { "a": "<bodyId>", "b": "<bodyId>", "aName": "...", "bName": "...",
      "volume": 12.34, "bbox": { "min": [x,y,z], "max": [x,y,z] },
      "positions": [...], "indices": [...] }   // coarse overlap-solid mesh, omitted if untessellatable
  ],
  "clearances": [   // only present when "clearance" was given
    { "a": "<bodyId>", "b": "<bodyId>", "aName": "...", "bName": "...",
      "distance": 0.1, "pointA": [x,y,z], "pointB": [x,y,z] }
  ],
  "truncated": true, "message": "...",   // only present if the candidate-pair cap was hit
  "unchecked": [    // only present when a body of a candidate pair could not be judged
    { "id": "<bodyId>", "name": "...", "reason": "has faces that point the wrong way, at 65 of its edges ..." }
  ],
  "uncheckedPairs": 2   // with "unchecked": the candidate pairs that were not tested
}
```
`pairs` has one entry per pair whose boolean intersection volume exceeds a small
epsilon; `positions`/`indices` are a display-tolerance triangulation of the
overlap solid itself, for drawing it as a highlight, not exported geometry.
`clearances` has one entry per pair that does NOT overlap but comes within
`clearance` mm of each other, with the exact distance and one nearest point on
each body. A cheap bounding-box reject (widened by `clearance` when given)
skips most pairs before the (crashable) boolean intersection or exact-distance
call runs; the real per-pair work (a boolean or a distance search) is capped at
`_MAX_INTERFERENCE_OPS` (400) candidate pairs, past which the sweep stops and
reports `truncated`/`message` rather than running unbounded on a dense
assembly. `clearance` omitted or 0 skips the near-miss pass entirely, callers
that never asked for it pay nothing extra.

The intersection means something only between closed solids that face outward, and
the kernel answers for anything else without an error and wrong. So each body of a
candidate pair is judged first. One that is inside out and otherwise sound is turned
over on a copy and checked as any other. One that is a surface, has edges that bound
one face or more than two, or has faces that disagree about which side is inside is
listed in `unchecked`, with a `reason` worded to follow its name, and no pair with it
is tested for overlap or for clearance: an empty `pairs` beside `unchecked` is not a
clear result. A body whose box reaches no other is never listed, it overlaps nothing
whatever it is.

### `motionRange`

How far one value of a `joint` or a `mechanism` runs each way before two bodies meet. The document is not
changed, and `min` and `max` of the step are left out of account.

```jsonc
{ "op": "motionRange", "id": "...", "document": { /* CadDocument */ },
  "feature": "f5", "field": "angle",   // or "offset"
  "value": 15,          // optional, where to start from, else the step's own value
  "budget": 120,        // optional, ms after which it answers with what it has
  "so_far": { /* the last reply */ } }   // optional, goes on from there
```

Reply:
```jsonc
{ "done": true, "value": 15,
  "low":  { "at": -261.83, "end": "contact", "done": true, "a": "body2", "aName": "...", "b": "body4", "bName": "..." },
  "high": { "at": 90, "end": "stuck", "done": true },   // "contact" | "stuck", the linkage locks | "free"
  "movers": ["body2"], "pressed": [], "checks": 31 }    // for `so_far`, and how many positions were built
```
`at` is the furthest clear value found, to 0.01. Bodies that touch where the motion starts, or are in each other
by more than 0.02 mm there, do not end it. A side with `done` false is still being looked at.

### `faceAnchor`

Where a picked point sits on one face, in the terms a `textOnFace` stores: the
face's fingerprint for a `by: "match"` selector and the point as fractions of the
face's (u, v) range. Rebuilds through the same warm cache as `inspect`.

```jsonc
{ "op": "faceAnchor", "id": "...", "document": { /* CadDocument */ },
  "face": { /* a face Selector */ }, "point": [x,y,z], "body": "body1" }   // body optional
```

Reply, or `{ "reason": "..." }` when the face is not found or the point does not project:
```jsonc
{ "body": "body1",
  "surface": "cylinder",       // "plane" | "cylinder" | "cone" | "sphere" | "other"
  "at": [0.25, 0.5],           // fractions of the face's u and v range
  "normal": [0, 1, 0],         // out of the material at the point
  "fp": { /* select::face_fingerprint */ } }
```

### `faceAxis`

The axis a press/pull with `direction: "axis"` would move one face along, so the
press/pull tool can offer that direction and draw its arrow. Rebuilds through the
same warm cache as `inspect`.

```jsonc
{ "op": "faceAxis", "id": "...", "document": { /* CadDocument */ },
  "face": { /* a face Selector */ }, "body": "body1" }   // body optional
```

Reply, either the axis or why the face has none:
```jsonc
{ "axis": { "origin": [x,y,z], "dir": [x,y,z] },   // dir points out of the material
  "hole": true,    // a round end coaxial with a bore's walls: the tool starts on the axis
  "sameAsNormal": false }   // a flat face square to the axis moves the same either way
{ "reason": "the walls around the face do not all run along one axis" }
```

Either reply also carries `resize` when the face is a cylinder, cone, sphere or
torus, which is what the tool reads a resize in (R or diameter) and decides whether to
offer Tangent faces follow from:
```jsonc
"resize": {
  "kind": "cylinder",          // "cylinder" | "cone" | "sphere" | "torus"
  "size": 2.0,                 // radius, tube radius, or 0 for a cone
  "full": false,               // goes all the way round, from the face's own UV range
  "concave": true,             // the outward normal looks at the axis: a bore, a slot end
  "axis": { "origin": [x,y,z], "dir": [x,y,z] },   // absent on a sphere
  "centre": [x,y,z],           // a sphere only
  "contact": 2.0,              // the size where a neighbor would first be left behind, or null
  "tangent": {
    "faces": 2,                // faces that run smoothly into it
    "lostWhen": "shrink",      // "shrink" | "grow" | null: which way leaves them behind
    "run": [[x,y,z], ...],     // a point inside each face of its tangent run, itself included
    "closed": true,            // the run closes into one loop of planes and cylinders along its axis
    "followable": true         // followTangent can carry the run along
  }
}
```

### `stress`

A linear static stress analysis of one body, in mm, N and MPa. Display only: the
result never enters the document or undo history. The document is rebuilt through
the same warm cache as `inspect`; a copy of the body is meshed (the live body and its
viewport mesh are left alone), filled with tetrahedra by isosurface stuffing and solved
on quadratic (10 node) tetrahedra with faer's sparse Cholesky, on one thread, so the
same request gives the same answer every time.

```jsonc
{ "op": "stress", "id": "...", "document": { /* CadDocument */ },
  "body": "body3",                      // id or name; one closed solid
  "fixed": [ /* face Selectors */ ],    // held still in every direction
  "supports": [                         // optional, more ways to hold it, after `fixed`
    { "type": "fixed",  "faces": [ /* ... */ ] },   // the default type, as `fixed`
    { "type": "pinned", "faces": [ /* ... */ ] },   // round faces: free to turn about the axis
    { "type": "slider", "faces": [ /* ... */ ] }    // held along the face normal only
  ],
  "gravity": true,       // optional: true is [0, 0, -9.81] m/s2, or [gx, gy, gz]
  "loads": [
    { "faces": [ /* face Selectors */ ], "force": [0, 0, -20] },  // N, the total, spread by area
    { "faces": [ /* ... */ ], "pressure": 0.5 },                  // MPa, pushing into the faces
    { "spots": [ { "at": [12, 0, 3.5], "radius": 4 } ], "force": [0, 0, -50] }  // no face of its own
  ],
  "material": "PLA",     // optional, default PLA; a preset or {"E", "nu", "yield", "ultimate", "elongation", "density", "name"}
  "made": "printed",     // optional, "printed" | "resin" | "molded" | "metal"
  "layers": [0, 0, 1],   // optional, the direction a printed part's layers stack in
  "size": 1.5,           // optional, starting element size in mm
  "maxElements": 30000,  // optional, default 30000, at most 80000, a ceiling for every pass
  "refine": "standard",  // optional, "off" | "standard" (default) | "fine"
  "finer": true }        // optional, only after an error that offers it, runs past the limits once
```

- `fixed` and each load's `faces` take one face selector or a list (the same forms
  `inspect` hands back in each face's `selector`). A selector that picks no face of the
  body, or carries a `body` other than the one analyzed, is refused.
- At least one face is held, by `fixed`, `supports` or both. A support's `type` is
  `fixed` when left out, and an unknown one is refused. A `pinned` support takes only
  faces on a cylinder (a hole or a pin), each with its own axis read from the model, and
  holds its nodes towards that axis and along it. A `slider` holds its nodes along the
  normal of each of its faces they lie on: the exact normal of a plane, cylinder, cone,
  sphere, torus or other surface turned about an axis, read from the model, so a slider on
  a hole or a shaft leaves the slide along its axis and the turn about it free and one on a
  ball leaves the turns about its center free; for a free-form face, the area weighted
  normal of the boundary triangles lying on that face around the node. A node where two
  faces of one slider meet at an angle is held along both normals, as with two sliders. A
  support holds the nodes lying on its faces, and not the corners of the volume mesh's
  triangles that round its edges over onto the faces beside it. A node a fixed support holds is fixed;
  otherwise it is held in every direction its supports hold it. Those directions are
  eliminated exactly, in a frame of the node's own, not by a penalty.
- The body must be held against every rigid motion: the directions each piece is held in
  must stop all three slides and all three turns. When they do not, the refusal names a
  motion left free, as `the body can still slide along X, add a support that holds it
  that way`, `the body can still turn about the pin's axis through (x, y, z), add another
  support` or `the body can still turn about the hole's axis through (x, y, z), a slider
  leaves a hole free to turn, add another support` (an axis that is no pin's and no round
  slider face's is named by its direction).
- A load, or a fixed support, may give `spots` in place of `faces` or beside them, each
  `{at, radius}`: the part of the body's surface within `radius` mm of the point `at`. A
  spot is found on the boundary of the volume mesh: the triangle `at` lies on, then every
  triangle reached across shared edges whose center is within the radius, so a spot on one
  side of a thin wall does not take the other side. A force is one total over a load's
  faces and spots together, a pressure pushes into each. A face a spot takes part of is
  still loaded and held whole by whatever names the face. A spot on a `pinned` or `slider`
  support is refused, one more than its radius and an element away from the body is
  refused as `spot 1 of load 1 (loads[0]) is not on body1`, and one that takes fewer than
  four triangles runs with a warning that it is smaller than the elements.
- `gravity` needs a density: the presets carry one, a custom material takes `density` in
  g/cm3, and without one the request is refused (`gravity needs the material's density in
  g/cm3`). The body force rho g (rho in t/mm3, g in mm/s2, so N per cubic mm) is spread by
  the consistent quadratic element load vector, scaled by the body's volume over the
  mesh's so the weight is the real body's. With gravity on, `loads` may be empty. A
  `gravity` vector of no length is no gravity, so without a load it is refused as one.
- A load has exactly one of `force` and `pressure`. A pressure on a planar face is
  applied as that face's resultant (pressure times its area as tessellated, along
  minus its outward normal), since the volume mesh rounds sharp edges over within
  about one element; on a curved face it follows the surface, scaled to the face's
  tessellated area. A face with curved edges reads a fraction of a percent small.
- Material presets, names case-insensitive, are the table in
  `crates/fundacad-core/src/stress_materials.rs`, each with the ways it is made, its
  figures, the share of its strength and stiffness it keeps across printed layers, and
  the source of them. A custom material needs `E` and `nu`; `yield` is judged before
  `ultimate`, without either the reply's `safetyFactor` is null, and without `density`
  there is no gravity. `elongation` is the elongation at break in %.
- `made` must fit a preset, and is refused with the presets that do. Only a printed part
  takes `layers`, which alone means `"made": "printed"`. With it the material is
  transversely isotropic about that direction, softer and weaker across the layers. Without
  `made` and `layers` a study is solved and judged as before either existed.
- The part is judged for each way it can give, and the one nearest its margin is the answer.
  `yield`: the peak von Mises stress against the strength, margin 1.5. `snap`, in place of
  `yield` for a material with an `elongation` under 10: the larger of the von Mises stress
  and the largest pull against the strength, margin 2. `split`, with `layers`: the pull
  across the layers and the shear along them, `sqrt(p^2 + 3 s^2)` with pressing taken as no
  pull, against the strength across the layers, margin 2.
- `refine`: every mode first solves the mesh `off` solves. `standard` then estimates the
  stress error of each element, splits the elements where it is high and solves once more,
  within `maxElements` and about twice the first solve's time, unless the stress gaps of
  the split elements say the peak cannot move by more than about 3%, then the split mesh is
  not solved and the answer is `off`'s; `fine` runs up to three
  refined solves and may take six times as long; `off` stops after the first, the answer of
  before refinement existed. A refined solve does not split the elements at a sharp inside corner,
  at the edge of a fixed or pinned face, or at a sharp edge of the part, whose readings grow
  as elements get smaller. Any other value is refused naming the three.
- `size` defaults to about 70% of `maxElements` for the body's volume, and at most
  half its typical thickness `2 V / A`. A size smaller than `maxElements` allows is
  grown to fit before anything is meshed (a warning says so). `maxElements` above
  80000 is capped there with a warning. The factorization may take at most 3 GB, and
  less when the machine has less free, which a compact part usually passes above
  about 50000 elements (a slender or thin walled one goes further). A mesh that would
  not fit is refused with the `maxElements` that would.
- Without `size`, a mesh that comes apart or loses a face the study needs is meshed again
  finer by itself, up to about 148000 elements, what 15 s of a release build allows. When
  that takes fewer elements, only the walls too thin for the size and the fixed or loaded
  faces too narrow for it get smaller ones, a half or a quarter of it, and `mesh.size` is
  the size everywhere else. Otherwise the whole part gets smaller elements.
  `maxElements` limits this retry, except with `"refine": "fine"`. Past that the error
  carries `"finer": { "elements": 180000, "seconds": 20 }`, a rough estimate that uses
  the graded mesh count when smaller. The same request with `"finer": true` may then
  reach 250000 elements and 8 GiB once. The free memory rule still applies. There is no
  `finer` when that many elements would not fit that memory: 8 GiB holds about 220000
  elements of a thin walled part and about 100000 of a part with no thin wall, whose
  `seconds` are about 4 times as long, so such a part that loses a face past the 148000
  gets no `finer`. An error from a wall that gave way names its thickness and place
  in `message`.
- A study the solver would run with a warning, only some fixed faces lost, also retries,
  within `maxElements` (30000 by default). When a retry keeps those faces the answer has a
  finer mesh and other numbers than the warned run of an earlier build. When none does,
  it stays on the first mesh with its warning. An explicit `size` never retries.
- A load only on fixed faces does nothing to the part: it is refused when every load
  is and gravity is off, and otherwise draws a warning.

Reply:
```jsonc
{ "body": "body3", "name": "Spring",
  "material": { "name": "PLA", "E": 3500, "nu": 0.36, "yield": 50, "density": 1.24 },
  "mesh": { "nodes": 41210, "elements": 24102, "size": 3.0, "finest": 0.78, "minDihedral": 14.2,
            "passes": [ { "elements": 9554, "maxVonMises": 12.63 }, { "elements": 24102, "maxVonMises": 14.1 } ],
            "stop": "passes" },
  "maxVonMises": { "value": 31.2, "at": [x,y,z], "face": 4 },   // face null when the peak is inside
  "maxDisplacement": { "value": 0.84, "at": [x,y,z], "vector": [dx,dy,dz] },
  "made": "printed",                   // only when the request or the material says
  "layers": { "normal": [0, 0, 1], "strength": 0.63, "stiffness": 0.94 },  // only with `layers`
  "safetyFactor": 1.6,                 // strength / stress of `failure`
  "failure": { "mode": "split", "at": [x,y,z], "face": 4, "stress": 19.7, "strength": 31.5, "needs": 2 },
                                      // mode "yield" | "snap" | "split"; null when nothing is judged
  "applied": [0, 0, -20.1], "reaction": [0, 0, 20.1],   // N; they balance
  "weight": [0, 0, -0.1],             // N, gravity's pull, part of `applied`; null without
  "reactions": [[0, 0, 12], [0, 0, 8.1]],   // N, one per support: `fixed` (when given),
                                      // then `supports` in order; they sum to `reaction`
  "warnings": ["..."],
  "surface": { "positions": [...], "indices": [...], "faceIds": [...],
               "vonMises": [...], "displacement": [...], "stress": [...] },
  "errors": [ /* feature failures, only when a feature failed */ ] }
```

- `mesh.nodes` counts the quadratic mesh's nodes (corners and mid-edge nodes). `size` is
  the starting element size, `finest` the smallest mean edge of any element, `passes` one
  entry per solve, the last being the result; `nodes`, `elements` and `minDihedral` are
  the final mesh's. `stop` says why refinement ended: `off`, `passes` (all the mode's),
  `settled` (the next pass could not move the peak, `standard` only), `elements` (no room
  under `maxElements`), `time` (about a minute), `memory` (the solver's limit) or
  `unrefinable` (nothing left to split); older engines omit it.
- `maxVonMises.face` is the face index (the `i` of `inspect`, the mesh `faceIds`) the
  peak lies on: of the boundary triangles touching it, the face with the most area.
- `safetyFactor` is null when the material has no strength or nothing is stressed.
- `material.density` is null when the material has none.
- `reactions` splits the reaction among the supports: a node two supports share gives
  each the part along the directions it holds, or all of it to a fixed one.
- `surface` is the boundary of the final, refined volume mesh, outward wound: `positions` (xyz per
  vertex), `indices` (three per triangle), `faceIds` (one per triangle), and per vertex
  `vonMises` (MPa), `displacement` (xyz, mm) and `stress` (the smoothed stress tensor, xx yy
  zz xy yz zx, MPa, whose von Mises is `vonMises`), as inline JSON numbers like the overlap
  meshes of `interference`, positions rounded to 4 places and the fields to 6. A reader
  blending values inside a triangle blends `stress` and takes its von Mises, since
  blended `vonMises` dents where a component changes sign.
- `warnings`, in plain words: a deflection above a tenth of the part's smallest
  bounding size (a linear analysis is not trustworthy there), a load only on fixed
  faces, a peak near an edge where two faces fold inward by more than 30 degrees or
  where a held face ends, naming how it is held (`where a slider face ends`; stress there
  grows as the mesh is refined), elements larger than half the typical thickness `2 V / A`
  (thin walls may get fewer than two through them), an element size grown to stay within
  `maxElements`, held faces too narrow for any node to lie on them, and for plastics that
  printed parts are weaker across their layers, a peak that moved by more than 10% with
  the last refinement, and a refinement stopped early to stay within about a minute or the
  solver's memory.
- A refusal is an ordinary error reply, `{"ok": false, "error": {"message"}}`: no body
  or an unknown one, a body that is not one closed solid facing outward, no held face, no load (and no gravity) or
  loads only on fixed faces, a selector that picks nothing, an unknown material or
  support type, a pinned support on a face that is not round, gravity without a
  density, a part too thin for the elements (allow more elements or use a smaller
  size), a body the supports do not hold, or a mesh too large for the memory. A support or
  a load is named as the app's panel numbers it, from 1, then by its place in the request,
  as `support 1 (supports[0]) is pinned, which needs cylindrical faces (a hole or a pin),
  but its face is flat, pick the round face of the hole or the pin`; a face is told by what
  it is, never by an index. When a feature of the document failed, the message
  names the first failure and the error carries its `feature_id`. The analysis beats the job's heartbeat throughout and stops
  on `cancel`; the factorization, one long call, finishes before a cancel takes effect.

### `printability`

What would go wrong printing the bodies in layers of extruded plastic: overhangs past
the angle that prints unsupported, walls under two nozzle widths, floors under two
layers, gaps narrow enough to fuse, flat ceilings bridged too far, and shells that are
not closed. Display only, like `stress`. The document is rebuilt through the warm
cache; each body is meshed on a copy at the fine tolerance `section` uses (0.01, the
live body and its viewport mesh are left alone), and the checks are rays and angles on
those triangles, which are what an STL export holds. The MCP `printability` tool is
this op with its `report` printed.

```jsonc
{ "op": "printability", "id": "...", "document": { /* CadDocument */ },
  "bodies": ["body1", "Bracket"],   // optional, ids or names; default every body
  "nozzle": 0.4, "layer": 0.2,      // mm, optional
  "overhang": 45,                    // degrees from vertical that print unsupported
  "minGap": 0.2, "maxBridge": 10,   // mm, optional
  "checks": ["overhang", "wall", "gap", "bridge", "open"],  // optional, default all
  "up": "+Z",                        // optional: +X, -X, +Y, -Y, +Z or -Z
  "layFlat": true,                   // or {"body1": 4}; not with `up`
  "all": false }                     // the report lists every finding, not five a kind
```

- As modeled (no `layFlat`) the bodies print as one object on one bed at the lowest
  point of any of them along `up`, so a body can stand on another and two bodies
  closer than `minGap` print fused. `layFlat` puts each body on its own bed on the face
  `export {layFlat}` would: the face given, else its largest flat face, else as
  modeled; then no gap between bodies counts.
- Keys it does not know are passed over, as by every op.

Reply:
```jsonc
{ "header": "+Z up as modeled, bed at z = 0",
  "report": "Printability, +Z up as modeled, ...",   // the text the MCP tool prints
  "settings": { "nozzle": 0.4, "layer": 0.2, "overhang": 45, "minGap": 0.2,
                "maxBridge": 10, "up": "+Z", "layFlat": false },  // up null when laid flat
  "bodies": [ { "id": "body1", "name": "Box", "up": [0, 0, 1], "bed": 0,
                "bedFace": null, "openEdges": 0, "solids": 1, "insideOut": false } ],
  "findings": [ { "kind": "wall", "body": "body2", "face": 1,
                  "other": { "body": "body2", "face": 0 },
                  "value": 0.6, "limit": 0.8, "area": 200, "low": 0,
                  "at": [x, y, z], "extent": 22.4, "note": "" } ],
  "errors": [ /* feature failures */ ] }
```

- `kind` is `overhang`, `bridge`, `wall`, `floor`, `gap`, `fused` (two bodies printed
  as one that would join), `meshHole` (a face without triangles, or two faces
  meshed apart) or `flatTriangle` (triangles without area the mesh still holds,
  the engine removes every one it can without opening the mesh).
- `face` and `other.face` are face indices, the `i` of `inspect` and the mesh
  `faceIds`. `other` is the facing face of a wall, floor, gap or fused pair, null
  otherwise.
- `value` is, for an overhang, its steepest lean past vertical in degrees (90 is a
  flat ceiling); for a bridge its span; for a wall, floor, gap or fused pair the
  thickness or gap; all in mm; for a mesh hole the count of open mesh edges; for
  flat triangles their count. `limit`
  is what a bridge, wall, floor, gap or fused pair was held to, 0 otherwise. `low` is
  an overhang's lowest point above the bed. `at` and `extent` are where to look and
  how big the region is.
- `findings` lists everything found on the mesh, ordered as `report` lists it: by
  body, by kind, the worst first, then the fused pairs. What the exact shape says is
  on the body instead: `openEdges` (edges that bound one face, an open shell),
  `solids` (more than 1 is separate pieces), `insideOut` (a closed shell whose
  volume is negative) and `fault` (`inspect`'s, why the body is not closed solids,
  null for one that is). `bedFace` is the face a laid flat body sits on.
- With no body built, `bodies` and `findings` are empty, `report` says
  `Nothing built to check.` and `errors` says why, whatever `bodies` asked for.
- A refusal is an ordinary error reply: a setting out of range, `up` and `layFlat`
  together, a body asked for that is not there, or a `layFlat` face that is missing or
  not flat. The check beats the job's heartbeat throughout and stops on `cancel`
  between its steps.

### `inspect`

Exact B-rep measurements of the document's live bodies. Rebuilds through the same
warm cache `export` and `interference` use, so asking what a model measures right
after building it costs a cache hit rather than a second rebuild.

```jsonc
{ "op": "inspect", "id": "...", "document": { /* CadDocument */ },
  "detail": true,          // omit the per-face/per-edge lists with false
  "bodies": ["body1"],     // optional: only these body ids (or names)
  "maxFaces": 400, "maxEdges": 800 }
```

Reply:
```jsonc
{ "bodies": [ {
    "id": "body1", "name": "Body1",
    "volume": 6283.19, "area": 1884.96, "centerOfMass": [x,y,z],
    "bbox": { "min": [...], "max": [...], "size": [...] },
    "faceCount": 3, "edgeCount": 3, "solidCount": 1,
    "fault": "is not a closed solid, 4 of its edges bound only one face, so it has no inside",   // only when it has one
    "insideOut": true,       // only when that is all that is wrong with it
    "faces": [ { "i": 0, "surface": "cylinder", "area": 1256.64,
                 "centroid": [...], "normal": [...], "point": [...],
                 "radius": 10.0, "axis": [0,0,1], "wraps": true,
                 "neighbors": [1,2],
                 "selector": { "kind":"face", "by":"match", "fp": {...}, "body":"body1" } } ],
    "edges": [ { "i": 1, "curve": "line", "length": 20.0, "mid": [...], "dir": [...],
                 "faces": [0,0], "seam": true, "openBoundary": true,
                 "selector": { "kind":"edge", "by":"match", "fp": {...}, "body":"body1" } } ],
    "truncated": { "faces": 0, "edges": 0 }   // only when a cap was hit
  } ],
  "errors": [ { "message": "...", "feature_id": "..." } ] }
```

Three fields are not measurements and matter more than the measurements:

- **`selector`** on every face and edge, authored by `geom_select`'s own
  fingerprint functions. A caller that has never clicked on anything can address
  the geometry it just read about.
- **`point`** is the centroid PROJECTED onto the face, so it genuinely lies on it.
  A washer's flat face has its centroid in the hole, and `by:"nearest"` scores by
  true point-to-surface distance.
- **`seam`** on an edge whose two ancestor faces are the SAME face, and `wraps` on
  a face that closes on itself. Those are exactly the edge a blend refuses and the
  face a linear press/pull has no direction for. An edge with fewer than two
  ancestor faces (a mesh-import border, or a body whose shell doesn't close) carries
  `openBoundary` instead.

- **`fault`** on a body that is not closed solids: a surface, edges that bound one
  face or more than two, or faces that disagree about which side is inside. It is the
  reason in words that follow the body's name, and `volume` is null beside it: what
  such a skin integrates to is a number and not a volume. A body that is closed and
  only faces inward carries `insideOut` instead, and its `volume` is what the skin
  encloses.

Failing features are REPORTED in `errors`, not raised: a document with one red
feature still has bodies, and looking at what did build is the point.

Face indices `i` are positions in the body's `shape.faces()`, the same numbering
the tessellator and the frontend's face ids use.

### `projectGeometry`

Projects edges, whole face boundaries, sketch curves or a body's silhouette onto a
plane, for a sketch's `"projected"` entities. Rebuilds through the same warm cache as
`export`/`interference`/`inspect`. This is the STRICT sibling of `rebuild`'s own
automatic projection refresh (`projectionUpdates`, above): a source this op cannot
match exactly is refused outright, per source, rather than resolved with a guess.

```jsonc
{ "op": "projectGeometry", "id": "...",
  "document": { /* CadDocument, truncated to the prefix before the sketch that holds the projection */ },
  "plane": "XY" | "<datumPlane featureId>" | { "origin": [..], "normal": [..], "xdir": [..] },
  "sources": [
    { "kind": "edge", "body": "<bodyId>", "sel": { /* Selector */ } },
    { "kind": "faceBoundary", "body": "<bodyId>", "sel": { /* Selector */ } },
    { "kind": "sketchCurve", "sketch": "<sketchFeatureId>", "entity": "<entityId>" },
    { "kind": "silhouette", "body": "<bodyId>" }
  ] }   // "sources" optional, default []
```

Reply:
```jsonc
{ "results": [
    { "source_index": 0, "ok": true, "curves": [ { "fp": {...}, "curve": {...} } ] },
    { "source_index": 1, "ok": false, "curves": [], "error": "the source geometry no longer exists on the body" }
] }
```
`fp` (a `geom_select` fingerprint) is present only for `edge`/`faceBoundary` sources.
`curve` is one of four shapes, exact where exactness survives projection (a circle
whose axis stays parallel to the plane normal stays a circle) and sampled to a poly
otherwise: `{"kind":"line", "x1":..,"y1":..,"x2":..,"y2":..}`,
`{"kind":"circle", "x":..,"y":..,"r":..}`,
`{"kind":"arc", "x1":..,"y1":..,"x2":..,"y2":..,"mx":..,"my":..}`,
`{"kind":"poly", "pts":[[x,y], ...]}`. A whole-request failure (a bad plane spec, a
prefix rebuild that fails outright) is `{ "error": { "message": "..." } }`; per-source
failures never raise, they land in that source's own `results[i]` instead.

### `import`

Reads an external geometry file into a blob-stored shape for an `import` feature.
Path-based, the engine reads the file directly, the frontend never ships file
bytes over the socket. Formats: `step`/`stp`, `brep`, `stl`, `3mf`, `obj`, `glb`.

```jsonc
{ "op": "import", "id": "...", "path": "/abs/path/in.step", "format": "step" }
```

Reply:
```jsonc
{
  "geom": "<blob store content hash>",
  "solid": true,
  "faces": 6,
  "name": "MyPart",
  "color": "#rrggbb",          // omitted, not null, when the file carries no color
  "nodes": [ { "name": "...", "parent": 0, "color": "#rrggbb" }, ... ],  // STEP assemblies only
  "parts": [ { "node": 0, "faces": 12, "faceColors": "<packed>", "color": "#rrggbb" }, ... ],  // STEP assemblies only
  "materials": [ { "name": "Oak", "color": "#rrggbb", "metalness": 0, "roughness": 0.5, "pictures": [ { "slot": "baseColor", "image": "<blob hash>" }, ... ] }, ... ],  // mesh files with materials
  "worn": [ [0, 1, null], ... ],  // per body, the index in materials of each face
  "notes": [ "Housing 4: 5 faces did not close into a solid and stay a surface, 4 open edges" ]  // omitted when there is nothing to say
}
```
or `{ "error": { "message": "..." } }`. `geom` is a content hash into the durable blob
store, not inline geometry, and `faces` is the shape's total face count, an integer,
not a list. (An older document's `import` feature may still carry a legacy `brep`
field, inline base64 BREP from before the blob store existed; a feature's own read
prefers `geom` but falls back to `brep`, and a fresh `import` reply never writes `brep`
again, `migrateGeometry` below one-way upgrades an old one.) Given a longer budget than
a normal rebuild (mesh read + B-rep build can run longer).

A STEP product that reads without a solid has its faces sewn at 0.001 mm, one
group at a time, a group being what the file declared as one solid or one
surface model. A group whose faces all end in closed shells becomes solids
facing outward, so a file whose faces share no edge still imports as bodies
that have a volume. A group that does not close stays one surface body, with
its faces joined where they meet. A face with no area is replaced by the flat
face across its outline or left out, and an edge the file draws away from its
face is laid on it. An edge the file draws more than 0.001 mm from the faces it bounds,
such as a straight line where two curved faces meet, is redrawn along the curve where
those faces meet, between its own two corners; an outline that then runs the wrong way
is turned and tolerances are reset. The redrawn solid is kept only when the kernel
accepts it, its skin is closed and its exact volume agrees with a mesh of it, and the
note says how many edges were redrawn and how far off they were. Otherwise the solid
stays as the file has it and the note says how many edges are off, how far, and why
they were not redrawn, because a section or a mesh can gap there. Redrawing one solid
stops after 10 s and a whole read after 30 s, the rest stays as the file has it, and a
cancel stops it like any other step of the read.
`materials` and `worn` come from glTF, OBJ and .blend files. The app adds them to the document's
material library and to `bodyMaterial` or `faceMaterials`, an engine host that does not
want them leaves them out. A picture is read only from inside the file or from a file in the
same folder or below it. The texture coordinates stay with the mesh itself, a mesh whose
materials lay pictures by them comes in as a reference mesh.

`notes` says each of these in a sentence led by the body's
name, what did not close first. The app stores them on the feature, and every
rebuild repeats them as `importNote` diagnostics. A product that already holds a solid is not sewn, and
the geometry of a feature that is already stored is never touched.

A closed solid that faces into its material is turned outward before it is stored,
with a note such as `1 solid was inside out, its faces pointed into the material, so
it was turned outward`, led by the part's name in an assembly. The STEP reader turns
such a solid as it reads it, holding its shell reversed, and the import counts a
solid with a reversed shell that now faces outward with a clean skin; a file that
faces outward pays nothing for this. For a mesh (STL, 3MF, OBJ, GLB) or a BREP file
the import checks each solid itself, and a solid with voids is turned when every one
of its shells faces the wrong way. A solid whose faces disagree with each other
about which side is inside, or whose shells do, is left as the file has it and the
build reports it. The STEP reader mends some solids whose faces disagree and then
turns them, which come in mended with the same note; one it reverses but cannot
mend gets no note and keeps the build's warning. A document whose blob is
already stored keeps it as it is, inside out or not: a face selector saved against it
carries the normal it had, and the build keeps reporting it as `insideOut`.

A mesh becomes an editable solid up to 150,000 triangles. Above that, and below it where the
mesh is too curved for that many flat faces, it comes in as a reference mesh with `scan: true`
and a note that says so, up to 10 million triangles. GLB import additionally refuses a file whose glTF keeps geometry in a buffer other than the
embedded one ("this glTF keeps its geometry in an external buffer, only a
self-contained .glb imports"): the engine's hand-written GLB reader only ever looks at
the embedded BIN chunk. STL/3MF/OBJ import has no OCCT reader
binding; the engine parses these formats itself, the same "OCCT doesn't help here" precedent the export
side's mesh writers already set.

### `migrateGeometry`

A one-way, opportunistic upgrade the FRONTEND calls on document open, not tied to any
feature-tree rebuild: turns an `import` feature's legacy inline base64 `brep` field
into a blob-store `geom` hash. Skipping it is safe and idempotent, `import`'s own read
already prefers `geom` and falls back to `brep` forever, so a document that never gets
migrated just keeps paying the inline-base64 size cost.

```jsonc
{ "op": "migrateGeometry", "id": "...",
  "items": [ { "id": "<featureId>", "brep": "<base64>" }, ... ] }   // "items" optional, default []
```

Reply:
```jsonc
{ "items": [ { "id": "<featureId>", "geom": "<blob store content hash>" }, ... ],
  "failed": [ { "id": "<featureId>", "message": "..." } ] }
```
Per-item failures are REPORTED in `failed`, never raised: one unreadable legacy body
must not block migrating the rest, and the document keeps its inline copy for anything
that fails either way. Runs in the worker process deliberately: this parses geometry
out of a file the user opened, which may be hostile, in a process whose crash does not
take anything important with it.

### `generateShape`

Runs a shape generator a plugin's geometry component registered (docs/PLUGINS.md) on plain JSON
parameters, outside any document.

```jsonc
{ "op": "generateShape", "id": "...", "generator": "fastener", "params": { ... },
  "output": "mesh",                                           // or "store"
  "placement": { "origin": [0, 0, 0], "zAxis": [0, 0, 1] } }  // optional
```

Reply: `{ "solid": true, "solids": 1, "valid": true, "faces": 20, "volume": 132.2,
"bbox": { "min": [...], "max": [...] } }` plus, for `mesh`, `"mesh": { "positions", "indices",
"normals" }` (flat arrays, one normal per position) and, for `store`, `"geom"`: the blob store hash
an `import` feature carries. An unknown generator, a generator's refusal, a bad placement or a
result with no solid is `{ "error": { "message": "..." } }`. Budget 180 s, a modeled thread on a
long bolt is thousands of helical faces. Like `exportWith`, this is plugin geometry, run by
the engine's WebAssembly plugin host (`docs/ENGINE.md` section 2.3).

### `tessellateText`

A sketch `text` entity's glyph outlines, for the sketch editor's live preview, without
building a solid.

```jsonc
{ "op": "tessellateText", "id": "...",
  "entity": { "type": "text", "text": "Hi", "height": 5, "style": "regular",
              "align": "left", "angle": 0, "font": "Arial", "x": 0, "y": 0,
              "boxWidth": 40, "positionOnPath": 0.5 },
  "pathEntity": { /* optional line/arc/circle/spline entity, a text-on-path anchor */ } }
```

Reply: `{ "faces": [ { "outer": [[x,y], ...], "holes": [ [[x,y], ...], ... ] }, ... ] }`,
one entry per glyph FACE (a glyph with one counter, like "o", is one face with one
hole; a glyph with two, like "B", is one face with two holes). Every coordinate is
already in FINAL sketch-2D space, anchor, rotation, alignment and path placement all
applied, so the preview's face count matches the extruded solid's exactly, both call
the same helper. On any failure: `{ "error": { "message": "..." } }`; a font/glyph
failure that does not raise instead answers `{ "faces": [] }`, not an error.

### `listFonts`

No request fields beyond the envelope.

```jsonc
{ "op": "listFonts", "id": "..." }
```

Reply: `{ "families": [...], "styles": { "<family>": ["regular", "bold", "italic", "bolditalic"] } }`,
a sorted, deduplicated list of font family names, never file paths, and for each the styles
it has a face of its own for. Never errors to the caller: an unreadable font, or a
machine with nothing usable, just answers no families. The engine reads it from
`fontdb`'s own system font discovery, not OCCT's `Font_FontMgr` (`docs/ENGINE.md`
section 2.3).

### `session_*`, the live session

Eight ops that share one document between the app window and an outside client
(the MCP server, `crates/fundacad-mcp`). They are answered on the **read path**, never behind
the heavy-op lock: the window publishes on a loop, and a publish that queued
behind a rebuild would make the window invisible to an agent for exactly as long
as the agent's own build took. The rules, and why they are these rules, are in
`crates/fundacad-engine/src/live.rs`.

One **host** (the window) owns the document and is the only thing that may raise
its revision. Any number of **guests** may read it and propose a replacement.
The connection is the identity: whoever holds the socket holds the role, and
losing the socket gives it up.

```jsonc
// the window, on its loop: publish what is open, collect what has been asked for
{ "op": "session_host", "id": "...", "document": { /* CadDocument */ },
  "revision": 12, "title": "spool.funda",
  "status": { "canEdit": true, "applied": ["p3"], "building": false,
              "refused": [ { "id": "p2", "message": "..." } ] } }
// -> { "ok": true, "guests": ["an assistant"], "proposals": [ { "id": "p4",
//      "name": "an assistant", "note": "feature_add: cylinder",
//      "baseRevision": 12, "document": { ... } } ] }
// A proposal of a whole other document carries "replaces": true. The window may
// refuse it (an import is still read into its document) and lists it in "refused".

// the window, on the way out. Takes the document with it: a document with no
// host is not one anyone may act on.
{ "op": "session_release", "id": "..." }          // -> { "ok": true }

// a guest reading. Also its heartbeat, which is why the name is on a READ.
{ "op": "session_state", "id": "...", "name": "an assistant" }
// -> { "attached": true, "starting": false, "revision": 12, "title": "...", "status": { ... },
//      "document": { ... }, "guests": [...] }
// `starting` is true until a window first hosts or 30 s pass, so a guest can wait for a page still loading.

// a guest offering an edit
{ "op": "session_propose", "id": "...", "document": { ... }, "baseRevision": 12,
  "note": "feature_add: cylinder", "name": "an assistant", "replaces": false }
// -> { "ok": true, "proposal": "p4", "revision": 12 }
// -> { "ok": false, "reason": "stale" | "no-host" | "backlog",
//      "revision": 14, "message": "..." }

{ "op": "session_leave", "id": "..." }            // -> { "ok": true }

// guide mode, a guest: its heartbeat, an optional command, and what the guide shows now.
// Never carries the document, so a guest may poll it several times a second.
{ "op": "session_guide", "id": "...", "name": "an assistant",
  "command": { "kind": "highlight", "target": { "ui": "pick:fillet" },
               "caption": "Open Fillet", "step": 1, "of": 3 } }
// -> { "ok": true, "attached": true, "seq": 5, "guide": { /* the window's state */ } | null }
// -> { "ok": false, "reason": "no-host", "message": "..." }

// guide mode, the host: what its guide shows, and the commands waiting for it
{ "op": "session_guide", "id": "...", "state": { "ack": 5, "step": { ... }, "wait": null,
  "stopped": null } }
// -> { "ok": true, "commands": [ { "kind": "highlight", "seq": 5, "guest": "c1f", ... } ] }
```

Commands are `highlight` (`target` is one of `ui`, a control id; `model`, a selector;
`region`, viewport fractions `{x, y, w, h}`; an optional `keys`, the step in words for keys
alone, capped like `caption`), `clear`, and `wait` (`until`, a list of
`next`, `tool`, `feature`, `selection`, `value`, with optional `tool` and `field`).
The engine keeps the newest step (a highlight or a clear) and the newest wait, never a
backlog: a window too old to take them shows up as no `ack` rather than as a full queue.
A guest that leaves or expires takes its commands with it, and a new host starts with no
guide. The `state` is opaque to the engine; the window fills `ack` (the newest `seq` it
acted on), `step`, `wait` (with `done` once it is decided) and `stopped` (`n` counts the
user's Stop presses, so a guest reports each one once). A guest sending `state` is
refused with `not the host`.

```jsonc
// a guest asking the user to pick a path in the window's file dialog (the Flatpak MCP
// server, for a path outside its folder). kind is open, save or folder.
{ "op": "session_ask", "id": "...", "name": "an assistant",
  "ask": { "kind": "save", "tool": "doc_save", "path": "/home/me/bracket.funda", "exts": ["funda"] } }
// -> { "ok": true, "askId": "a3f...-1" }
// -> { "ok": false, "reason": "no-host" | "busy" | "bad-ask", "message": "..." }

// the guest's poll, also its heartbeat; "cancel": true drops the ask
{ "op": "session_ask", "id": "...", "askId": "a3f...-1" }
// -> { "ok": true, "answered": false }
// -> { "ok": true, "answered": true, "path": "/run/user/1000/doc/ab12/bracket.funda" | null,
//      "closed": true }

// the window, after the dialog closes: the picked path, or null for Cancel
{ "op": "session_answer", "id": "...", "askId": "a3f...-1", "path": "..." | null }
// -> { "ok": true } | { "ok": false, "reason": "not the host" | "unknown" }
```

A `session_host` reply carries `"asks": [ { "askId", "kind", "tool", "path", "exts", "name" } ]`
while any are open. Every reply hands each open ask until it is answered, so one in a reply
that never reached the window is not lost, and the host shows each `askId` once. A guest has
one ask open at a time. A release or a new host answers open asks with `path: null` and
`closed: true`, and a guest that leaves or stops polling for `GUEST_TTL` takes its ask with it.

A proposal is refused if `baseRevision` is not the current revision. That is the
rule that stops an agent's edit landing on a model the user has since changed,
the selector it wrote may now address a different face. Three named reasons
rather than one failure, because the guest's next move differs for each: give
up, read again, or wait.

`status` is opaque to the engine and is passed through verbatim. The window puts
`canEdit` in it (so a guest refuses an edit up front instead of waiting out its
own timeout) and `applied`, the ids of the proposals it has taken, which is the
acknowledgment a guest waits on. Not "the revision moved", which also moves for
the user's own edits, and not "the published document equals what I offered",
which is never true: the window migrates a document on the way in and adds
`version`, `suppressed` and the visibility overlays on the way back out.

### `cancel`

Answered on the read path, ahead of any op queued behind the heavy-op lock, so it is
heard WHILE a job runs rather than queued after it, the entire point (a slow import or
rebuild can hold the worker a long time, and canceling it has to interrupt that, not
wait for it).

```jsonc
{ "op": "cancel", "id": "...", "target": "<request id>" }   // "target" optional
```

Reply: `{ "cancelled": true }` if something was actually stopped, `{ "cancelled": false }`
if nothing was running, or `target` named a request that had already finished (a race
between the click and the job completing must not cancel a different, unrelated job
that started meanwhile). Omitting `target` cancels whatever this connection has running.
A cancel only ever reaches the connection's own requests: another client's job on the
same engine is never stopped by it. A `target` still waiting in the queue is withdrawn
and answered `{ "ok": false, "cancelled": true, ... }` at once, before the ack.
Booleans, defeaturing and meshing stop inside the kernel call. The engine cannot
interrupt the others, such as a blend or a sweep, so a cancel not
honored within a grace period makes the app's supervisor kill and respawn the worker
process (an engine on `--ws` times this itself and ends as for a stalled worker above); the operation it
was running then answers `{ "ok": false, "cancelled": true, ... }` rather than the
generic "the geometry kernel crashed on this operation" reply, so the caller can tell a
deliberate cancel apart from a real crash.

### `doc_end`

Answered on the read path, like `cancel`. Ends one document of this connection, or every one:

```jsonc
{ "op": "doc_end", "id": "...", "doc": "<document session id>" }
{ "op": "doc_end", "id": "...", "all": true }
```

Every queued request of that document is withdrawn and answered `{ "ok": false, "cancelled": true, ... }` before
the ack, its running job is stopped (and answers with `cancelled` too), and a later request naming that `doc` gets the
same answer without running. After the running job, the engine drops the held document of the ended `doc`
and, when no document holds one any more, the rebuild cache's snapshots and mesh payloads (disk checkpoints stay).
Reply: `{ "ended": <jobs ended, running and queued> }`. A `doc_end` with neither field is an error. Closing a
connection ends all of its documents the same way. The desktop relay gives an ended document's running job the hard
cancel grace before it restarts the worker, and a page that attaches in place of another ends every document first.

### `ping`

Liveness check with no side effects: `{ "op": "ping", "id": "..." }` -> `{ "pong": true, "build": {...} }`.

`build` names the source the engine executable was built from, so a client holding two
engines (the MCP server, with the app's and one it started) can tell whether they build a
document the same way:

```jsonc
{ "commit": "<git commit>", "commitDate": "2026-10-13", "changes": "<16 hex digits>" }
```

`changes` is there only when the engine's source (`crates/` less `crates/fundacad-mcp`,
`third_party/`, the workspace `Cargo.toml` and `Cargo.lock`) had uncommitted changes, and is
a hash of them. `fundacad-engine` and `fundacad --engine` built from the same tree say the
same thing (`crates/fundacad-engine/build_identity.rs`). An executable built without git
answers `"build": {}` and an engine older than the field answers no `build`, and neither can
be compared.

### Unknown op

Any other `op` value replies `{ "error": { "message": "unknown op: <op>" } }`.

## Progress frames

During a `rebuild` or `computeAll`, the engine sends interim frames on the same
connection, reusing the request's `id` but with **no `ok` field**:

```jsonc
{ "id": "<same id as the request>", "status": "building", "phase": 1, "feature": 3 }
```

`phase` is what the job is doing: `0` preparing (copying the model it resumes from), `1` running a
feature, `2` saving a checkpoint, `3` meshing, `4` assembling the reply. `feature` is the index of the
feature running, `-1` outside phase `1`. `meshed` / `meshTotal` count the bodies really being meshed
(a body served from a cache is not counted, and a rebuild with none never enters phase `3`), both `-1`
outside it. These fire roughly once a second during a long rebuild. An
`import` streams the same way with `status: "importing"` and `phase` / `label` / `pct`.

Every client of one engine shares its job thread, so a request can wait behind another
client's job (an assistant's import while the window rebuilds). The waiting client is
told so, and told again when its own request starts:

```jsonc
{ "id": "<same id>", "status": "queued", "behind": { "who": "assistant", "name": "Claude", "op": "import" } }
{ "id": "<same id>", "status": "started" }
```

`who` is `app` (the window hosting the live document), `assistant` (a live-session guest,
with the `name` it gave) or `session` (anyone else). A request that waits only behind the
same connection's own jobs gets neither frame. Progress, queue frames and replies only
ever go to the connection that sent the request, and each connection has its own held
document for deltas, so a delta is never applied to another client's document.

A client must route **any** frame carrying a `status` string to its progress listeners
and never treat one as the terminal reply, the real `{ "ok": ... }` reply always
follows once the rebuild finishes (or the worker is judged stalled/crashed, per the
`rebuild` error cases above). Guarding on `status === "building"` alone is a trap: an
unrecognized status then falls through to the pending-request map and resolves the
caller with a frame carrying no `ok`, so the caller reports failure while the engine
happily keeps working.

## Binary mesh frames (`"binary": true`)

`rebuild` and `computeAll` accept `"binary": true`, which moves the per-body mesh arrays
out of the JSON header and into raw little-endian buffers appended to the same frame:

```
[u32 LE header_len][header_len bytes UTF-8 JSON header][pad to 4][buf0][buf1]...
```

The header is the normal `{"id","ok","result"}` envelope, except each mesh array
(`positions`/`normals` → f32, `indices`/`faceIds` → u32) is replaced by `{"$buf": i}`
referencing `result.$buffers[i] = {"dtype","len"}` (`len` is an **element** count) in
on-wire order; the client walks `$buffers` to compute offsets sequentially. A body's
edge polylines are packed the same way into `{"$pts","$counts","body"}`, where `$counts`
holds each edge's **point** count. Everything else, stubs, `faceOwners`, `bbox`,
`diagnostics`, stays inline JSON in the header.

Both dtypes are 4 bytes/element, so after the single header pad every buffer is
4-aligned for free. **INVARIANT: adding a wider dtype requires per-buffer padding.**

## Chunked replies (`"chunked": true`)

A successful `rebuild`/`computeAll` mesh reply can exceed any single frame the socket
will carry (`_MAX_FRAME`, 128 MiB, a DoS control, mirrored in `client.ts` as
`MAX_MESSAGE_BYTES`). `"chunked": true` (which also requires `"binary": true`) splits
the reply across several frames instead, so document size stops being a hard limit.

Each chunk is a **self-contained binary frame** in exactly the layout above, its own
header, its own pad, its own `$buffers` table. Buffer indices are therefore **frame-local**
and each chunk decodes independently. The framing rides in one extra envelope field:

```jsonc
{ "id": "<request id>",
  "stream": { "sid": "<per-reply id>", "seq": 0, "final": false },
  "status": "chunk",          // NON-final frames only
  "ok": true,                 // the FINAL frame only
  "result": { /* ... */ } }
```

- **`seq: 0` (the head)** carries every non-body field (`protocol`, `bbox`, `bodyIds`,
  `diagnostics`, `datumMarks`, `projectionUpdates`, `featureError(s)`) plus a
  **`manifest`**: one entry per body of the reply, in final order, as
  `{id, name, etag, nodeRef?, faceColors?, partColor?, unchanged?}` plus
  `{faceCount, nVerts3, nIdx, nTris, nEdges, hasNormals?}` **for full bodies only**.
  Sizes are absent on stubs by design, the engine does not have them, because those
  arrays live in the client's own per-body cache. The head carries no `bodies`.
- **`seq: 1..N`** each carry a contiguous slice of `bodies` (plus its `$buffers`), in
  manifest order. Order is load-bearing: the client accumulates each body's global
  `faceStart` by it, and face picking keys off those ranges.
- The **final** frame carries `ok: true` and `stream.final: true` and no `status`; it is
  what resolves the request.

A client must treat the stream as complete only when `final` is set, `seq` arrived dense
from 0, and the accumulated body count equals the manifest length. The count check is
load-bearing rather than defensive: `assemble()` prunes its per-body cache to the ids it
was handed, so silently accepting a short stream would evict the missing body and corrupt
the *next* rebuild's `known` map too.

Two invariants a client may rely on, neither of them local to the sending code:

- **Streams never interleave.** `_serialized` holds its lock across the whole of
  `_dispatch`, including every send.
- **No `building` frame lands mid-stream**, even though it shares the request `id`: the
  worker has already returned before the first chunk goes out.

Chunking is **binary-only**. There is deliberately no JSON-text chunk form: a text frame
carrying `status` is routed to progress listeners and dropped.

Negotiation is per request, exactly like `binary`. An older engine ignores the unknown
flag and answers with one frame; an older client never sets it and gets one frame. So
neither side can emit a stream the other cannot read. When the flag *is* set, every
successful mesh reply is streamed, not just large ones, so the multi-frame path is
exercised constantly rather than for the first time on a user's oversized assembly.

Two cases still end a reply with a terminal **text** error, which supersedes any partial
stream: a cancel arriving between chunks (`{"ok": false, "cancelled": true, ...}`), and a
**single body** whose own payload exceeds the frame cap, the one case chunking cannot
fix, since a body is the indivisible unit of a chunk. That error names the offending body.

## Bad input

Malformed JSON on the socket gets `{ "id": null, "ok": false, "error": { "message": "bad JSON: ..." } }`
(no request `id` to echo). Any exception raised while handling a request is caught and
turned into `{ "id": "...", "ok": false, "error": { "message": "<exception text>" } }`
rather than dropping the connection.
