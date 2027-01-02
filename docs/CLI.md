# Modeling from the command line

## Build a new part from an edit list

Save a JSON array like this as `block.json`.

```json
[
  {"op":"param", "name":"span", "expr":60},
  {"op":"add", "feature":{"id":"base", "type":"box", "length":"span", "width":24, "height":6}},
  {"op":"update", "id":"base", "patch":{"height":8}}
]
```

Run `fundacad-engine run block.json` to print the rebuilt document as
UTF-8 JSON. Capture standard output in a fresh `.funda` file on success.
Shell redirection can truncate its target even when a command fails.
Send diagnostics from standard error to a separate stream.

Each run starts with an empty document. Use the same `add`, `update`,
`move`, `remove`, `param` and `param_remove` operations as the
[MCP](MCP.md) edit tool. Its `{"ops":[...]}` envelope works too.
Only built-in features are available. Imports, plugin features and shell
commands are refused. The command uses the worker sandbox policy and
requests no writable directories.

A failed edit reports its position. A failed edit, validation or rebuild
exits with code 1 and leaves standard output empty. Usage errors exit
with code 2.

## Create a variant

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
before the model rebuilds. A changed sketch must satisfy its constraints.
If a fixed point prevents the change, the command leaves the output unwritten.

Choose a new file under an existing directory with `--out` or `-o`.
Use `.funda` or `.fundab` for binary and `.funda.json` or `.fundacad` for readable JSON.
Embedded geometry travels with the variant. If the source has extra binary
sections, choose binary to keep them. The command leaves the input intact
and never replaces an existing output.

In a script, check the exit code before exporting. Zero means the variant
was saved. One means reading, editing, rebuilding or saving failed.
Two means the arguments were invalid or the output already existed.
Diagnostics go to standard error. Run `fundacad-engine --help` for export
formats, body selection and mesh tolerance.
