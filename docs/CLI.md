# Creating a variant from the command line

Use `fundacad-engine params` to change existing parameters in a saved part.
For a bracket with parameters named `width` and `pitch`, these commands
create a wider part and export it for printing.

```sh
fundacad-engine params bracket.funda --set width=60 --set "pitch=width / 3" --out wide.funda
fundacad-engine export wide.funda --out wide.stl
```

Each `--set` takes a different name. The edits run in order, using the
same expressions as the parameter table. Quote expressions containing
spaces or shell operators. Dependent values and linked dimensions update
before the model rebuilds.

Choose a new file under an existing directory with `--out` or `-o`.
Use `.funda` or `.fundacad` for readable JSON and `.fundab` for binary.
Embedded geometry travels with the variant. If the source has extra binary
sections, use `.fundab` to keep them. The command leaves the input intact
and never replaces an existing output.

In a script, check the exit code before exporting. Zero means the variant
was saved. One means reading, editing, rebuilding or saving failed.
Two means the arguments were invalid or the output already existed.
Diagnostics go to standard error. Run `fundacad-engine --help` for export
formats, body selection and mesh tolerance.
