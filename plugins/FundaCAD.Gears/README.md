# Gears

Involute gears as exact solids: outer or ring, straight, helical or
herringbone, with the gear that runs with it beside it at the right center
distance. A gear is one feature in the history. Every number can be a parameter
name, and a fillet or a boolean after it follows an edit.

Pulleys for GT2 2 mm, HTD 3M and HTD 5M belts, with flanges and a hub.

Roller bearings printed in one go: two rings and the rollers they hold.

The fields of the `gear`, `beltPulley` and `printedBearing` features and their
defaults are listed for agents in
`crates/fundacad-mcp/src/schema.json`.

The tools are in the rail under Insert, Gears. While one runs, a panel beside
the card reads out the center distance, the diameters and the shift used, or
the pulley's diameters and height, or the bearing's rollers and hole. The
plugin's settings hold the clearances a new part starts with. Each has a
range in which any new part still builds, whichever belt it is for, and a part
that needs more takes it in its card. A new step also keeps the names of its
bodies in the app's language, in `bodyNames`.

- Module and pressure angle are measured across the tooth.
- `backlash` is the play of the pair in all, half of it on each gear.
- A small gear is shifted outwards by itself so its teeth are not undercut.
- With an outer mate, shifted teeth are cut a little shorter at the tip, so a
  quarter of a module stays free at the roots. A gear on its own keeps the full
  height. A pair whose teeth would then lose contact is refused.
- A herringbone has at most 60 teeth and a width of 9.4 modules divided by the
  sine of the helix angle, since joining its halves takes long. Helical goes to
  200 teeth, and to the width that still builds in about 20 s: 444 mm for 10
  teeth of module 1 at 45 degrees, far more for a usual gear.
- A ring needs at least 12 teeth more than the gear inside it. At a pressure
  angle under 17 degrees it can need more, or their teeth would catch.
- The gear is always the first body, with or without its mate, so its body id
  never changes.
- A pulley's grooves are arcs, HTD's with straight flanks, measured down from
  the outer circle. `clearance` moves their outline outwards and leaves the
  lip's radius as it is.
- The toothed part is 1 mm longer than the belt is wide. A flange is 1 mm thick
  at its rim and stands `flangeHeight` out past the teeth. The upper one slopes
  45 degrees underneath, so it prints without support.
- A bearing's rollers taper in by the lip at both ends, at 45 degrees, and the
  rings follow them at the `clearance`. The lip is a quarter of the roller's
  diameter or of the height, at most 0.8 mm.
- The lip must be more than 2.41 clearances. With less, a roller could slip out
  on the wide side when one ring is pushed aside. So 0.33 mm is the most
  clearance a bearing can have.
- A bearing has 6 to 200 rollers, as many as fit with the clearance between
  them. Its bodies are the outer ring, the inner ring and all rollers as one.

## Why it asks for what it asks for

| grant | what it does with it |
| --- | --- |
| `document.read` | reads the part's own values, the parameters they name and the face it stands on |
| `document.write` | adds the gear, pulley or bearing to your history |

It reads no files, writes no files, and reaches no network.

## What is in here

| | |
| --- | --- |
| `shared/gear.rs` | the gears' maths, every size checked, every refusal in words, no kernel |
| `shared/pulley.rs` | the same for the belts' grooves, the flanges and the hub |
| `shared/bearing.rs` | the same for the rings, the lip and the rollers |
| `geometry-rs/src/lib.rs` | claims the feature types from the geometry engine |
| `geometry-rs/src/fields.rs` | the feature's values with their defaults |
| `geometry-rs/src/stand.rs` | where a part stands, and the hole for its shaft |
| `geometry-rs/src/gear.rs` | the outline as a solid, the ring and the mate |
| `geometry-rs/src/pulley.rs` | the pulley as one solid |
| `geometry-rs/src/bearing.rs` | the rings and the rollers as three bodies |
| `ui/gear.json`, `ui/beltPulley.json`, `ui/printedBearing.json` | the tools' cards |
| `logic-rs/src/lib.rs` | starts a tool, opens its panel, keeps the saved clearances |
| `logic-rs/src/values.rs` | the running step's values, a bound one read from its parameter |
| `logic-rs/src/panel.rs` | the sizes in the panel |

`shared/` is mounted with `#[path]`, so the panel reads the same numbers the
solid is built from. Build with
`python scripts/build-plugin-wasm.py FundaCAD.Gears`.
