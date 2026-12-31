# Capture

Takes the manual's pictures again from `pictures.toml`. For each entry it starts FundaCAD with settings of its own, opens a small document, runs the entry's steps, saves the window and cuts the crop out of it. It needs a build with the `shot` feature, an engine and Pillow.

```sh
cargo build --manifest-path crates/fundacad-app/Cargo.toml --features shot
python manual/tools/capture/capture.py --app crates/fundacad-app/target/debug/fundacad-app.exe --list
python manual/tools/capture/capture.py --app crates/fundacad-app/target/debug/fundacad-app.exe --only history-steps,items-groups
python manual/tools/capture/capture.py --app crates/fundacad-app/target/debug/fundacad-app.exe --only history-steps --whole --out shots
```

Pictures go over the files in `manual/docs/img` unless `--out` names a folder. Look at each one before you commit it.

| option | meaning |
|---|---|
| `--app` | the build, or `FUNDACAD_CAPTURE_APP` |
| `--engine` | an engine that is not beside the app, or `FUNDACAD_ENGINE_EXE` |
| `--starter` | a program that starts the app, for example on a desktop of its own, or `FUNDACAD_CAPTURE_STARTER` |
| `--only` | names of pictures, split by commas |
| `--out` | a folder to write to |
| `--whole` | with `--out`, keep the whole window, to find a crop in it |
| `--list` | only name the pictures and their pages |

## An entry

```toml
[[picture]]
file = "manual/docs/img/hole-on-face.png"
document = "manual/tools/capture/documents/Block.funda"
steps = ["toggle-history", "toggle-items", "fit", "select:f0.5", "hole", "wait:1500"]
crop = [350, 200, 1150, 690]
alt = "A hole previewed on the top of a block, with its card beside it"
uses = ["model/hole"]
```

| key | meaning |
|---|---|
| `file` | the picture from the repo root, `.jpg` for a render |
| `document` | what to open, Home without one |
| `title` | the file name in the title bar, the name of the document by default |
| `window` | the size of the window, 1600 x 1000 by default |
| `steps` | what to run before the picture, in order |
| `wait` | ms from the start to the picture, 8000 by default, a render needs about 20000 |
| `settings` | settings on top of `settings.json` |
| `theme` | a theme id, `fundacad` by default |
| `crop` | x, y, width and height in the window |
| `alt` | the alt text on every page that shows it |
| `uses` | those pages, without `.md` |

## Steps

| step | what it does |
|---|---|
| `hole` | any command id, the same as in the Command palette |
| `select:f0.5,e0.1` | selects face 5 and edge 1 of body 0, `b0` is a body, `ks` the sketch `s`, `os` opens the step `s` |
| `select:@5:-10` | a point for the armed sketch tool, and `light:@5:-10` puts its cursor there |
| `key:enter` | a key press inside FundaCAD |
| `camera:80,-110,90,0,0,8` | the eye and what it looks at in mm, straight down needs an eye slightly before its target |
| `focus-viewport` | gives the keyboard back to the viewport |
| `wait:800` | ms to wait |

Steps that send the pointer (`click:`, `drag:` and alike) are not allowed: they depend on where a button stands in that build. A crop leaves out the timing chips at the bottom, which change with every run.

Plugins are off, as after a fresh install. A picture of a plugin needs `settings = { plugins = [] }`, and the plugin packages in the folder that `FUNDACAD_PLUGIN_DIR` names.

`python tests/manual/test_capture.py` checks the entries, their documents and the pages that show them.
