# Large STEP import: numbers and plan

Measured on the dev desktop (Windows 11, 32 GB), release engine, tolerance 0.1 mm (the client default linear
deflection). Four private models, named here by size only. Every after run gives the same reply hash and the same
mesh hash as the before run, so the fixes change speed, not output.

## How to measure

1. Build the engine and the bench: `cargo build --release -p fundacad-cli --bin fundacad-engine` and
   `cargo build --release -p fundacad-client --example import_bench`.
2. Run `import_bench <file> [--tol 0.1] [--timeout 900]` with `XDG_CACHE_HOME` pointed at a scratch folder, so the
   checkpoint cache stays out of the user's data.
3. It prints one JSON line: import and rebuild wall time, reply and mesh hashes, decode time, reply size and the
   client's peak memory.
4. The worker runs with `FUNDACAD_BENCH_PHASES=1` and prints `[bench]` lines on stderr: `step ReadFile`,
   `step Transfer`, `step walk`, `step heal, sew`, then the summed CPU seconds per phase and the peak memory of the
   import and of the rebuild.
5. In the app, an upload of more than 100 ms logs `scene built in` and `gpu upload of N bodies took`.

Phase meaning:

| Phase | What runs |
|---|---|
| ReadFile | STEP text parse (OCCT, one thread) |
| Ahead | `step ahead`, the solids turned into shapes on all cores before Transfer |
| Transfer | the rest of the STEP entities to shapes and the XCAF document, Ahead included (OCCT, one thread) |
| Walk | assembly walk: colors, names, placements, sewing and healing of loose faces |
| Rest of import | canonicalize products, write the blob |
| Rebuild | bind the assembly, tessellate, edges, face owners, soundness, checkpoint save |
| Decode | client side reply decode |

## Before and after

Wall seconds. Engine peak is import / rebuild in MiB.

| Model | Run | ReadFile | Transfer | Walk | Import | Rebuild | Total | Engine peak | Client peak |
|---|---|---|---|---|---|---|---|---|---|
| 148 MB assembly A | before | 8.7 | 31.1 | 46.1 | 94 | 13 to 18 | 95 to 111 | 905 / 1977 | 293 |
| | after | 8.8 | 28.6 | 2.2 | 45.4 | 11.9 | 57.4 | 814 / 1391 | 299 |
| 282 MB assembly B | before | 9.5 | 40.3 | 8.6 | 65.7 | 20.9 | 86.6 | 1525 / 1525 | 343 |
| | after | 10.6 | 40.6 | 0.9 | 59.2 | 15.6 | 74.8 | 1524 / 1557 | 343 |
| 422 MB assembly C | before | 16.2 | 94.2 | 35.4 | 158.2 | 74.0 | 232.1 | 2292 / 2292 | 493 |
| | after | 15.5 | 108.2 | 0.03 | 136.6 | 50.2 | 187.0 | 2292 / 2292 | 507 |
| 517 MB single body D | before | 27.5 | 136.2 | 101.7 | 283.9 | 39.0 | 322.9 | 2458 / 3248 | 368 |
| | after | 29.5 | 128.8 | 12.8 | 184.0 | 27.4 | 211.4 | 2500 / 3259 | 367 |

Sizes: A 1097 bodies and 7.1M triangles (240 MiB reply), B 1410 bodies and 10.1M triangles (284 MiB),
C 2236 bodies and 15.3M triangles (435 MiB), D one body of 90k faces and 1.9M triangles (82 MiB). Client decode
is 0.1 to 0.4 s on all four. No run hit the 15 min cap.

In the app (shot build, after engine), A took 35.8 s to import and 8.4 s to rebuild, then 0.9 s to
build the scene and 0.18 s to upload its 1097 bodies to the GPU. App side work is about 2% of the wait.

The validity check of D (89,776 faces) run on its own takes 15 to 19 s on all cores and 62 to 71 s on one, with the
same answer in all 12 runs (dev engine).

ReadFile and Transfer did not change, they swing by up to 20% between runs on this machine.

### Solids on several threads

Measured later, dev engine, while other builds ran, so the times swing. The made file is 100 MB with 300 copies of one
machined part (600 bodies, 56,100 faces). C and D did not fit in the free memory of that day and wait for their turn.

| Model | Run | Ahead | Transfer | Import | Import and rebuild | Engine peak |
|---|---|---|---|---|---|---|
| 300 machined parts | before | none | 44.8 | 64.6 | 94.2 | 861 |
| | after, `FUNDACAD_THREADS=1` | none | 33.2 | 52.1 | | 863 |
| | after | 6.0 | 9.2 | 24.8 | 53.5 | 891 |
| `printer_3000`, 35 solids placed 3000 times | before | none | 1.6 | 2.7 | | |
| | after | 0.05 | 1.9 | | | |
| A | before | none | 38.9 | 69.6 | | 751 |
| | after | 21.1 | 24.6 | 59.1 | | 818 |
| B | before | none | 61.0 | 102.7 | 141.2 | 1529 |
| | after | 13.7 | 17.3 | 57.4 | 95.8 | 1529 |
| An assembly of 36 MB, 776 bodies | before | none | 39.1 | 50.5 | 65.7 | 312 |
| | after | 18.3 | 19.3 | 27.1 | 37.2 | 371 |
| An assembly of 78 MB, 4352 bodies | before | none | 8.1 | 16.6 | 42.6 | 499 |
| | after | 1.9 | 3.6 | 13.7 | 30.1 | 499 |
| An assembly of 45 MB, 655 bodies | before | none | 15.3 | 25.0 | | 233 |
| | after | 3.9 | 5.3 | 16.9 | | 304 |

The reply hash and the mesh hash are the same in every row of a model. A file of a few solids placed many times gains
nothing, its time is in the placing.

## What changed

| Fix | Where | Effect |
|---|---|---|
| Face and solid colors come from one map of the product's sub-shape labels | `xcaf.hxx` | `ColorTool::GetColor(shape)` searched every label and added a label per miss, quadratic in the faces of the file. Walk: A 46 s to 2 s, C 35 s to 0 |
| A loose product heals only when every sewn shell closes, the closed shells heal on all cores | `step_loose.hxx` | A spent 30 s healing shells it then threw away |
| The per face area and validity checks before sewing run on all cores | `step_loose.hxx` | D walk 71 s to 13 s |
| Face owners computed at import travel with the built body when its shape is unchanged | `builder`, `mesh`, `reply` | rebuild no longer recomputes `owner_keys`, which took 20 to 165 s of CPU |
| Checkpoint save writes and fingerprints bodies in parallel | `cache/checkpoint.rs` | `after_feature` 4 to 15 s down to 1 to 2 s on the assemblies |
| The largest share group starts first | `par.rs` | the 87 placed copies of one part of A no longer start last |
| The parsed file is freed after the transfer, before the walk copies and sews | `xcaf.hxx` | import peak, dev engine, three runs each: A 794 to 811 MiB to 746 to 749, D 2443 to 2479 MiB to 2403 to 2409 |
| The solids of the file are transferred on all cores, each by a reader of its own, the serial transfer takes them and does the rest | `step_parallel.hxx` | Transfer of the 300 machined parts 33 s to 9 s |
| The distinct products are canonicalized on all cores, shapes that share a face or an edge on one | `import/mod.rs` | bodies, names, colors and order unchanged, C spent 4.6 s there on one thread |
| The look for bodies that came out unsound runs on all cores | `builder/mod.rs` | 1.5 s to 0.6 s on A, 3.5 s to 1.3 s on an assembly of 655 bodies |
| The reader no longer looks for layers, properties, tolerances, materials and views, which nothing uses | `xcaf.hxx` | Transfer of the same file 45 s to 33 s |
| Cancel works while the file is read: the text comes in pieces and each batch of loaded records polls | `xcaf.hxx`, `step_refs.rs` | A, dev engine: answered at once in the text, within 5 s while its records load, where it was up to 11 s |

## The Items card

A big assembly lists thousands of rows. The card keeps its row list until the document, the built bodies, the folded
folders, the filter, the failed features or the language change, so a camera move, a hover or a selection click
reuses it. A folded folder builds none of its rows, and a folded Bodies folder skips the body tree walk.

## Where the time still goes

| Cost | Size | Notes |
|---|---|---|
| Transfer | A 25 s and B 17 s with threads on the solids, C and D still to be measured again | placing and coloring stay on one thread, and so does a single big body |
| ReadFile | 9 to 30 s | OCCT parse, one thread |
| Rebuild `edges` | C 117 s CPU | per body edge polylines |
| Rebuild `body_payload` | C 333 s CPU, D 14 s on one body | meshing, bands and payload per body |
| `face_bands` | B 34 s CPU | |
| D checkpoint | `after_feature` 6.9 s for one body | one big blob, one thread |
| Engine peak | 2.3 to 3.3 GB | the XCAF document and the shapes stay alive through the walk, the parsed file no longer does |

## Plan

1. Transfer: the solids run on all cores now. OCCT's shared state was checked in its source and by repeated runs, not by
   a race checker, which needs OCCT built for it. Run one before the next kernel update. `FUNDACAD_THREADS=1` reads on
   one thread as before.
2. Placed copies: mesh one product once and send its placements, instead of a full payload per copy. Cuts rebuild CPU,
   reply size and client memory on the assemblies.
3. Edges and face bands: profile `edges` on the C and `face_bands` on the B, both scale with face count.
4. Stream bodies to the app as they mesh, so the first parts show while the rest build.
5. Single big body: split the D's checkpoint blob and `body_payload` by face ranges so one body uses more than one
   core.
6. Free the XCAF document as soon as the walk is done, as the parsed file is now freed after the transfer. The
   transfer holds both, so measure first whether it still sets the peak.
