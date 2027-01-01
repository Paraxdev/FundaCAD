# calloop-wayland-source fork for FundaCAD 2

The crates.io release 0.4.1, MIT, without its examples and tests. `crates/fundacad-app` pulls it in through
`[patch.crates-io]`.

| File | Change |
|---|---|
| src/lib.rs | a protocol error met while reading from or writing to the compositor ends the event loop with an error. The release drops it, the loop then spins forever on a connection that is gone and the app never shows a window |
