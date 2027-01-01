# 3D Printing Toolbox

Hole shapes, layer tricks and edge finishes that let a part print without
supports. Each tool but the bed fit check and the printability check is a
feature in the history, built as exact geometry, so a fillet or a boolean after
it sees the reshaped hole and an export carries it.

| tool | what it does | pick |
| --- | --- | --- |
| Teardrop | turns a sideways round hole into a teardrop whose roof leans at a set angle from the build direction, optionally cut flat | the inside face of each hole |
| Roof Bridge | squares off the top half of a sideways hole so its roof is one flat bridge | the inside face of each hole |
| Counterbore Bridge | cuts one layer to a wall to wall slot as wide as the bore, the next to a square, optionally a third to an octagon, so a counterbore's ceiling bridges cleanly | the flat floor of each counterbore |
| Sacrificial Layer | closes a hole with a membrane one or more layers thick, which the slicer bridges and you drill out afterwards | a hole's inside face, or the flat face it opens onto |
| Thread-Forming Ribs | turns a plain round hole into a self-tapping screw hole: thin axial ribs protrude inward, below a lead-in, for the screw to cut its own thread into | the inside face of each hole |
| Zip-Tie Channel | cuts a U-shaped channel under a flat face so a zip tie can loop through the part; refuses a channel that would break through the far side | the face to cut under |
| Elephant-Foot Chamfer | chamfers the outer edges of the lowest face opposite the build direction, to cancel first-layer squish | the body, or its bottom face |
| Vertical Edge Fillet | fillets every edge of a body that runs parallel to the build direction, optionally convex edges only | the body |
| Lip and Groove | raises a lip along the inner wall of one part's rim and cuts the groove it slides into in the other part, so a lid sits in line | the rim that gets the lip, then the rim that gets the groove |
| Screw Boss | stands round posts on a flat floor, in its corners or placed by hand, each with the hole for a heat-set insert or a self-tapping screw, up to a lid it also drills if one is picked | the flat floor, then the lid |
| Snap Hook | grows a bending hook on one part and cuts the pocket it catches in in the other, and says the strain when it is above the guide value of a common plastic | the face the arm stands on, then the walls of the other part |
| Bed Fit Check | a toast, not a feature: reports whether the model's bounding box fits a printer bed and, if not, the scale that would make it fit | (no pick, uses the built model) |
| Printability | a panel, not a feature: runs the engine's printability check with the nozzle, layer, overhang angle, gap and bridge limits and which way is up set in the panel, lists overhangs, thin walls and floors, gaps that would fuse, long bridges and open shells by body, and tints their faces one color per kind; hovering a line picks out its face, clicking it turns the view to it | the selected bodies, or every body when none is selected |

All thirteen live in the PRINT ribbon group. The first six are offered when faces
are selected; the chamfer and fillet act on the selected bodies, or the active
one when nothing is selected, and add their feature at once, no pick and wait.
With faces already selected a face tool acts at once too; otherwise it waits
for a pick and Enter. Every value is edited afterwards in the feature's rows.
The build direction a feature records is the one Overhang was set to when it
was made.

Lip and Groove and Snap Hook change two bodies in one step, so they wait until a
face of each is picked, and Screw Boss changes the lid too when one is picked.
A refused step leaves every body as it was.

A chamfer or fillet edge the kernel refuses is skipped rather than failing the
whole feature; the row's tooltip says how many. Elephant-Foot Chamfer only
fails outright when none of the lowest face's edges could be chamfered, and the
same for Vertical Edge Fillet.

## Why it asks for what it asks for

| grant | what it does with it |
| --- | --- |
| `document.read` | reads which faces you selected and which body they belong to, and the document the printability check is run on |
| `document.write` | adds the feature to your history |
| `geometry.build` | runs the geometry engine's printability check on the built bodies |

It reads no files, writes no files, and reaches no network.

## What happens to these features if you remove this

The file opens and every value is kept. What stops is the building: the geometry
is in `geometry-rs/`, so without this plugin the holes build in their plain shape
and each feature's row says, by name, that this plugin is not running. Install it
again and the same file builds as it did.

## What is in here

| | |
| --- | --- |
| `main.ts` | everything contributed to the window |
| `printForm.ts` | each tool as data: feature type, rows, defaults, and the feature a pick makes |
| `faceTool.ts` | the one pick tool every face-target verb runs through |
| `bodyTool.ts` | the pick-free counterpart for a verb that acts on a body: the chamfer and the fillet |
| `bedFit.ts` | the bed fit check's pure math, presets and remembered setting; not a feature |
| `printability.ts` | the printability check's settings, the request it sends, its findings in words and the face tints; pure |
| `printabilityState.ts`, `printabilityPanel.ts` | the panel's state, and running the check, tinting the faces it found and framing one |
| `PrintabilityPanel.vue` | the panel itself |
| `geometry-rs/src/lib.rs` | claims the feature types from the geometry engine |
| `geometry-rs/src/holes.rs` | teardrop and roof bridge |
| `geometry-rs/src/layers.rs` | counterbore bridge and sacrificial layer |
| `geometry-rs/src/ribs.rs` | thread-forming ribs |
| `geometry-rs/src/zip.rs` | zip-tie channel |
| `geometry-rs/src/edges.rs` | elephant-foot chamfer and vertical edge fillet |
| `geometry-rs/src/lip.rs` | lip and groove |
| `geometry-rs/src/boss.rs` | screw boss |
| `geometry-rs/src/snap.rs` | snap hook |
| `geometry-rs/src/outline.rs`, `fit.rs` | a rim's outline and its offsets, the checks between two parts |
| `geometry-rs/src/read.rs`, `g.rs` | reading picked holes, floors and bodies, and the kernel helpers |

Adding a tool is a `PrintTool` in `printForm.ts` listed in `PRINT_TOOLS`, an icon
in `main.ts`, a handler in `geometry-rs/src/lib.rs`, and its type in the manifest's
`featureTypes`.
