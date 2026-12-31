# Direct editing in FC2

FC2 should offer direct editing (grab a face, push and pull it, the model follows) while every drag stays a feature in the
history that regenerates. This page maps what exists and picks how face moves keep the blends around them.

## How it works today

| Piece | Where | What it does |
|---|---|---|
| History | `fundacad-geom/src/builder` | The document is a list of features, `rebuild` replays them all into bodies. |
| Face naming | `builder/owners.rs` | Each face is owned by the feature that last made it, keyed by rounded area and center. |
| Face selectors | `select/` | A press-pull stores its face as `by: tracked` (point and normal), resolved again on every rebuild. |
| Drag in the viewport | `fundacad-app/src/plastic/mod.rs` | `pick` asks the face owner for a parameter to edit (extrude distance, box size, press-pull distance). |
| No parameter maps | same | A flat face gets a new `press-pull` feature at the rollback marker, its distance is the drag. |
| Press/pull geometry | `features/press_pull.rs` | Flat face: neighbors followed along their slopes (`follow_neighbours`), else a prism fused or cut. |

## Why the filleted cube fails

| Step | Result |
|---|---|
| Cube, fillet the 4 top edges | The top face shrinks, its fingerprint changes, its owner becomes the fillet. |
| Pick the top face | The fillet has no parameter that moves a face, so a press-pull is added. |
| Press/pull runs | `follow_neighbours` bails on the smooth fillet edges and a prism is fused on the flat part only. |
| What you see | A boss rises inside the ring of fillets, which stay at the old height. A chamfer ring is worse: its slopes are carried on, so the chamfer grows. |

## Options

| Option | Keeps blend size | Works on imports | Cost | Verdict |
|---|---|---|---|---|
| Offset the face (`BRepOffsetAPI_MakeOffsetShape`) | No, tangent fillets refuse or swell | Yes | Low | Fallback only |
| `LocOpe` / `BRepFeat` local prism | No, the fillets stay behind | Yes | Low | No |
| Take blends off (`BRepAlgoAPI_Defeaturing`), push, put them back | Yes, measured size | Yes | Medium | **Chosen** |
| Edit the upstream parameter (yrsdysd9) | Yes, exact | No | Low | First choice when it maps |

## Chosen approach

1. If the face maps to a parameter (box size, extrude distance, press-pull distance) the drag edits it, as today.
2. Otherwise the drag is a `press-pull` feature with `keepBlends: true`. On a flat face ringed by blends, `keep_blends::push` takes the blends off with defeaturing, pushes the face on the sharp body, and fillets or chamfers the new edges again.
   Where the blends do not come off, `liftBlends: true` has `lift_blends::lift` cut the end of the body off just below them, move it whole and let the straight walls under it grow or shrink. It needs walls that run along the push.
   `keepBlends` and `liftBlends` are opt in, so press-pulls saved before it keep rebuilding as the recess or boss inside the blends they were made as.
3. Anything it cannot do falls back to the old press/pull: no blends, a blend with no edge it can read, defeature fails, a sharp edge it cannot match for certain, a size that does not fit the corner, uneven chamfer, the sharp push fails, refillet fails.
4. Each sharp edge is matched by running the way the blend's seam does (parallel line, or circle on the same center) and being clearly the nearest such edge, then checked against the blend's size, so a narrow face does not hand a blend its opposite edge.
5. Blend faces are known by their owner. The faces put back are recorded under their new keys, so the next face of a multi face press-pull still finds them.

| Blend kind | Found by | Size measured as |
|---|---|---|
| Fillet | Curved neighbor owned by a fillet or chamfer feature (a chamfer trimming a fillet takes its face over), meeting the face smoothly | The cylinder's radius, checked against the reach to the sharp edge and the turn between the oriented normals, `reach = r tan(turn / 2)`. Other surfaces (torus) take `reach / tan(turn / 2)` |
| Chamfer | Flat neighbor owned by a chamfer feature | Distance of its corners to the sharp edge, equal on both walls |

A curved face tangent to the pushed face that no blend feature made, like the round end of a slot, is design geometry and stays out of the ring.

## Limits of the first slice

| Case | Today | Next |
|---|---|---|
| Uneven chamfer (two distances) | Lifted over straight walls, old press/pull over leaning ones | Keep the side with `bl_chamfer_sides` |
| Ring mixing fillets and chamfers | Defeaturing both at once leaves a wrong body, so lifted over straight walls, old press/pull over leaning ones | Take the chamfers and the cones they cut into the fillets off first |
| Blends on an imported body | No owner, old press/pull | Recognize blends by shape when nothing owns them |
| Blends chained past the ring (all 12 cube edges) | Corner patches block the defeature, so lifted over straight walls, old press/pull over leaning ones | Take the whole smooth chain off, map edges by their walls |
| Variable radius, G2 / G3 blends | Old press/pull, `regrow` covers G2 when picked with a wall | Read the law from the fillet feature |
| Curved face move | Unchanged (`resize`) | Same ring logic around a resized face |
| Drag preview | Moves only the flat cap until the rebuild lands | Preview from the rebuilt shape |
| Move face (sideways) | Not yet | A `move-face` feature on the same take off and put back path |
