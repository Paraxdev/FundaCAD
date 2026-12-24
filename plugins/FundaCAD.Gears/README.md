# Gears

Involute gears as exact solids: outer or ring, straight, helical or
herringbone, with the gear that runs with it beside it at the right center
distance. A gear is one feature in the history. Every number can be a parameter
name, and a fillet or a boolean after it follows an edit.

The `gear` feature's fields and their defaults are listed for agents in
`crates/fundacad-mcp/src/schema.json`.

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

## Why it asks for what it asks for

| grant | what it does with it |
| --- | --- |
| `document.read` | reads the gear's own values and the face it stands on |
| `document.write` | adds the gear to your history |

It reads no files, writes no files, and reaches no network.

## What is in here

| | |
| --- | --- |
| `shared/gear.rs` | the maths, every size checked, every refusal in words, no kernel |
| `geometry-rs/src/lib.rs` | claims the feature type from the geometry engine |
| `geometry-rs/src/fields.rs` | the feature's values with their defaults |
| `geometry-rs/src/stand.rs` | where a part stands, and the hole for its shaft |
| `geometry-rs/src/gear.rs` | the outline as a solid, the ring and the mate |

`shared/` is mounted with `#[path]`, so a window side crate can read the same
numbers the solid is built from. Build with
`python scripts/build-plugin-wasm.py FundaCAD.Gears`.
