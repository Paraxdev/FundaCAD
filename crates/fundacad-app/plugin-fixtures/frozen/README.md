What plugins were built from and against, kept as it was. The tests load these to hold what
`docs/fc2/plugin-api.md` promises under "What may change". Never rebuild or edit them.

- `logic-1.7.wasm` is `logic-probe` as of commit 73ac745a4, built against host API 1.7. It imports every function of
  that version. When a later minor is released, add a file for it and keep this one.
- `plugin-0.1.0.wit` is the engine world `fundacad:plugin@0.1.0`, which does not change at all.
