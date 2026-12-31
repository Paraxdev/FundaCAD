# Send to Slicer

Opens the model in your slicer, in its colors: OrcaSlicer, Bambu Studio,
PrusaSlicer or a program you choose.

The commands are File, Send to Slicer and File, Update in Slicer, and both are
on the rail's Print tile. The panel holds the slicer, the file's name, the mesh
resolution and whether hidden bodies come along. The slicer, the resolution and
the hidden bodies are remembered.

Sending again under the same name writes the same file, so the slicer keeps its
project: use its Reload from disk. While the slicer started before is still
open, it is brought to the front instead of opened a second time. Update in
Slicer repeats the last send of the open document without the panel.

Printing itself goes through the slicer's own device tab. Sending G-code to a
printer straight from FundaCAD is not in this package yet, the code for it is
in `crates/fundacad-app/src/plugins/printing/` and is built with the feature
`dev-plugins` only.

## Why it asks for what it asks for

| grant | what it does with it |
| --- | --- |
| `document.read` | reads the document's name and which bodies are hidden, and has them exported |
| `files.write` | has FundaCAD write the 3MF project into this plugin's own folder |
| `process.spawn` | starts the slicer on that file, after you allowed that program by name |

It never learns where the slicer is or where the file is, and it reaches no
network.

## What is in here

| | |
| --- | --- |
| `logic-rs/src/lib.rs` | the two commands, and the export, start and answers of a send |
| `logic-rs/src/panel.rs` | the panel |
| `geometry-rs/` | the exporter `print-project-3mf`: one object per body with its filament, and the slicer's presets flattened into the project |

The send uses FundaCAD's own project export, `doc.export` in
`docs/fc2/plugin-api.md`. `docs/fc2/slicer-send.md` says how the file, the
colors and a second send work. Build with
`python scripts/build-plugin-wasm.py FundaCAD.Printing`.
