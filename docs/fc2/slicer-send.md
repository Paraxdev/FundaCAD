# Send to Slicer

FundaCAD.Printing's Send to Slicer (`open-in-slicer`) and Update in Slicer (`update-in-slicer`) commands. The panel and
the steps of a send are the package's own, `plugins/FundaCAD.Printing/logic-rs`, so they work in every build. It calls
`program.list`, `doc.export` and `program.start` ([plugin-api.md](plugin-api.md#reaching-outside-the-app)), whose code
is in `crates/fundacad-app/src/plugins/calls/` on top of `plugins/printing/` (`slicer.rs`, `project.rs`, `presets.rs`).
A build with the feature `dev-plugins` runs the older dialog in `plugins/printing/mod.rs` in its place.

The first send to a slicer asks whether the plugin may start it. The answer is kept and can be changed on the plugin's
row in Preferences, Plugins.

## The panel

- Slicer: every OrcaSlicer, Bambu Studio and PrusaSlicer install found (Program Files and `%LOCALAPPDATA%\Programs` on
  Windows, `/Applications` and `~/Applications` bundles on macOS, packaged binaries, Flatpak exports and AppImages in
  `~/Applications` or `~/.local/bin` on Linux), plus every program picked with Choose program. All three
  open the Orca project 3MF; only Orca gets the user's Orca machine preset flattened into it.
- File name: the staged file's name, by default the last one sent, else the document's name, else its file name.
- Mesh resolution: the Low, Medium and High faceting presets of Export.
- Include hidden bodies: off by default, hidden bodies stay out of the project.

The slicer, mesh resolution and hidden bodies choice are kept in the plugin's settings.

## Colors

Each body becomes one object whose extruder is its own filament: its palette slot when it has one, else the color of
its appearance material, else the first filament. Equal colors share a filament, past eight a body takes the nearest
one. The filament colors and the palette's filament types land in `project_settings.config`, so the slicer shows the
project in its colors.

## Sending again

The staged 3MF keeps its path (`<plugin data>/staging/<name>.3mf`), so a second send of the same document overwrites
it. When the slicer FundaCAD started on that file is still running, FundaCAD does not start another: it brings that
window forward (Windows by its process, macOS through `open -a`, Linux has no portable way and the toast asks to
switch) and the toast says to right click the model and choose Reload from disk.

OrcaSlicer does not watch the files it opened. Starting it again on the same file opens a second window, or, with its
"single instance" preference on, hands the file to the running window, which loads it as another project or import.
Neither updates the open plate in place, so FundaCAD leaves the slicer as it is and relies on Orca's own Reload from
disk and Reload All from disk, which read the objects again from the file they came from, the staged 3MF. Bodies added
in FundaCAD after the first send are not part of a reload; a fresh Send to Slicer after closing the slicer picks them
up. This was checked against the strings of OrcaSlicer 2.x (`Reload from disk`, `Reload all from disk`,
`source_file`), not yet by hand in a running Orca.

Update in Slicer repeats the last send of the open document with the same choices, without the dialog.

## Printing

Most printers have no API FundaCAD could reach, so printing goes through the slicer: slice there and send from its
Device tab (Bambu, OctoPrint, PrusaLink, Moonraker). The direct Moonraker path for Klipper printers, Send to Printer
with its filament mapping, is only in builds with `dev-plugins` until the package has it.

## Linux and `orcaslicer://`

FundaCAD starts the slicer program directly with the file as its one argument, it does not open `orcaslicer://`
links or rely on a file association, so the Linux URL handler issue does not affect it. On Linux the Flatpak export
scripts (`io.github.orcaslicer.OrcaSlicer`, the older `io.github.softfever.OrcaSlicer`, `com.bambulab.BambuStudio`,
`com.prusa3d.PrusaSlicer`) and any AppImage named after a slicer are found and started the same way. Since a Flatpak
cannot read every folder, the staged file lives in the plugin's data folder under the user's home.
