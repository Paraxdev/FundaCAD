# Contributing to FundaCAD

Thanks for your interest in FundaCAD. A few ground rules keep the project healthy and its
licensing clean.

## License of your contributions

FundaCAD is released under **AGPL-3.0-only** (see [`LICENSE`](LICENSE)). By submitting a
contribution (a pull request, a patch, or any code or content), you agree that:

1. Your contribution is licensed to the project and its users under **AGPL-3.0-only**.
2. You grant the project maintainer (the copyright holder) a perpetual, irrevocable,
   worldwide, royalty-free right to **relicense your contribution under other terms**,
   including a commercial license.

This is what lets FundaCAD stay open source under the AGPL while the maintainer can also
offer a commercial license to organizations that cannot use AGPL software. It is the same
inbound-relicensable model used by projects like GitLab and Qt. You confirm you have the
right to grant this, meaning the work is yours or your employer has authorized it.

> This is a lightweight contributor agreement, not legal advice. A formal CLA or DCO
> document may replace it later.

## Before you open a pull request

A problem or an idea starts as an issue: New issue offers a Problem report and an Idea form.

- Branch from `dev` and open the pull request against `dev`. `dev` publishes the
  development build on every push, and `main`, the beta, only moves when a green `dev` is
  promoted or a hotfix lands (docs/ENGINE.md section 7).
- Code is formatted, and CI fails on anything `cargo fmt` would change. Run it in the top folder,
  in `crates/fundacad-app` and in each `plugins/*/geometry-rs`, never `cargo fmt --all`, which
  rewrites the vendored `third_party/`.
- `cargo test --workspace --features fundacad-engine/ws` in the top folder and `cargo test` in
  `crates/fundacad-app` must pass, and so must every golden check,
  `fundacad-engine golden-check tests/golden/<name>.golden.json`.
- Keep geometry in the engine. The app owns the document and the viewport.
- Refer to geometry through queryable selectors (axis, normal, nearest point), never through
  a topology index, so references survive edits that renumber the topology.

## Building from source

FundaCAD 2 is a native Rust app, drawn with GPUI, in `crates/fundacad-app`. It starts the Funda
Engine (Rust), which has the Open CASCADE geometry kernel (C++) linked in, as a second program.
The first engine build also compiles Open CASCADE, which takes about twenty minutes, and later
builds reuse it. How that kernel is built, where it lives and how to share it between checkouts
is in [`docs/PACKAGING.md`](docs/PACKAGING.md#the-opencascade-kernel). FundaCAD 1 is on the
`release/1.x` branch, with its own version of this guide.

### 1. Install the tools

**Windows** (10 or 11, x64):

1. **Visual Studio 2022 Build Tools** from
   [visualstudio.microsoft.com/visual-cpp-build-tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).
   Tick the **Desktop development with C++** workload. Visual Studio 2022 Community with
   the same workload works too.
2. **CMake 3.22 or newer** from [cmake.org/download](https://cmake.org/download/), with the
   option to add it to the PATH. CMake 4 is fine.
3. **Rust 1.89 or newer** through [rustup](https://rustup.rs). Run `rustup-init.exe` and take
   the defaults, which give you the stable `x86_64-pc-windows-msvc` toolchain. Install it
   after the Build Tools, and run `rustup update` if you already have it.
4. **Git** from [git-scm.com](https://git-scm.com).

Open a new terminal so it sees the new PATH, and check:

```powershell
cmake --version    # 3.22 or newer
rustup show        # the active toolchain ends in -pc-windows-msvc, 1.89 or newer
where.exe cargo    # the first line is in C:\Users\<you>\.cargo\bin
```

Clone into a short path such as `C:\src\fundacad`. The Open CASCADE build nests deep folders
inside the checkout, and a long base path runs into the 260 character path limit of Windows.

**Linux** (Debian or Ubuntu 22.04 and newer). Other distributions need the same packages
under their own names:

```bash
sudo apt-get update
sudo apt-get install -y build-essential cmake git curl pkg-config \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig-dev \
  libfreetype-dev libx11-xcb-dev libxcb1-dev libxcursor-dev libxi-dev libudev-dev libdbus-1-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**macOS**:

```bash
xcode-select --install
brew install cmake
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

GPUI compiles Metal shaders. If `xcrun -f metal` finds nothing, run
`xcodebuild -downloadComponent MetalToolchain`, which needs the full Xcode.

### 2. Run it

The app is a Cargo workspace of its own, so build the engine in the top folder first and tell the
app where it is:

```bash
git clone https://github.com/Paraxdev/fundacad.git
cd fundacad
cargo build --release -p fundacad-cli
export FUNDACAD_ENGINE_EXE="$PWD/target/release/fundacad-engine"
cd crates/fundacad-app
cargo run
```

In PowerShell the `export` line is
`$env:FUNDACAD_ENGINE_EXE = "$PWD\target\release\fundacad-engine.exe"`. Without the variable the
app looks for `fundacad-engine` in its own folder. While cargo sits on
`Building [...] opencascade-sys(build)` it is compiling the kernel, which is normal.

### 3. Build a release

```bash
cargo build --release -p fundacad-cli -p fundacad-mcp
cd crates/fundacad-app
cargo build --release
```

Put `fundacad-app`, `fundacad-engine` and `fundacad-mcp` in one folder and start `fundacad-app`.
`cargo build --release --features portable` in `crates/fundacad-app` links all three into one
executable instead. The scripts that make the installer, the disk image, the AppImage and the
Linux packages are in `packaging/fc2/`, and `.github/workflows/fc2-app.yml` shows how CI runs them.

### 4. Run the tests

```bash
cargo test --workspace --features fundacad-engine/ws   # the engine, from the top folder
cd crates/fundacad-app && cargo test                   # the app
```

App tests that build a part need `FUNDACAD_ENGINE_EXE` from step 2 and skip themselves without it.
The tests of the plugin host need the `wasm32-wasip2` target, `rustup target add wasm32-wasip2`.

### The user manual

The manual lives in `manual/` and is built with [Zensical](https://zensical.org). To preview
it, run `pip install zensical` and then `zensical serve` inside `manual/`. It is published to
GitHub Pages in two versions on one site: Beta at `/beta/`, built from `main`, and Dev at
`/dev/`, built from `dev`. A push to either branch that touches `manual/` publishes both, and
visitors land on Beta. An old link without a version opens the same page in Beta. When Dev
fails to build, Beta still publishes alone, the run shows a warning and `/dev/` links open Beta.

To build both versions the way the workflow does, check out the other branch's `manual/`
somewhere and run this from the repo root:

```sh
python manual/tools/build_versions.py --version beta=<main checkout>/manual \
  --version dev=manual --default beta --out <empty folder>
```

Add `--zensical <path>` when `zensical` is not on the PATH. Serve the out folder with
`python -m http.server` to try the switch next to the site name.

The pages are in `manual/docs/` and the navigation is in `manual/zensical.toml`. Write for
someone who wants to print a part: short paragraphs of whole sentences, and only tool names,
menus and shortcuts you have checked in the source. A line like
`<!-- shot: name | what it shows -->` marks where a screenshot is still missing.

## Troubleshooting

- **`FundaCAD's kernel crashes when built with the MinGW (windows-gnu) toolchain`**, or cmake
  output mentioning `MinGW Makefiles`. The cargo that ran targets `windows-gnu` instead of
  `windows-msvc`. Either rustup's default toolchain is the GNU one, or a second Rust install
  (from a package manager, MSYS2 or similar) comes before rustup on the PATH.
  1. Run `rustup show`. If the default toolchain ends in `-windows-gnu`, run
     `rustup default stable-x86_64-pc-windows-msvc`.
  2. Run `where.exe cargo`. If the first line is not in `C:\Users\<you>\.cargo\bin`, another
     Rust is ahead of rustup. Uninstall it, or move `%USERPROFILE%\.cargo\bin` above it in the
     PATH, then open a new terminal. Windows reads the System Path before the User Path, so a
     Rust in the System Path needs `.cargo\bin` moved there too. To try a build without
     changing anything, put rustup first for the current PowerShell only:

     ```powershell
     $env:PATH = "$HOME\.cargo\bin;$env:PATH"
     cargo build --release -p fundacad-cli
     ```
- **`rustup` is not recognized**, or `where.exe cargo` lists nothing in
  `C:\Users\<you>\.cargo\bin`. rustup is either not installed or its folder is not on the
  PATH. If `C:\Users\<you>\.cargo\bin\rustup.exe` exists, add that folder to the User Path and
  open a new terminal. Otherwise install rustup.
- **`exceeds the OS max path limit`**, or another MSBuild error about a path being too long.
  The checkout sits too deep for the nested Open CASCADE build folders. Clone it again into a
  short path such as `C:\src\fundacad`.
- **`use of unstable library feature`** inside `opencascade-sys`'s build script, or cargo
  saying the package requires a newer rustc. The toolchain is older than 1.89, run
  `rustup update`.
- **`include could not find requested file: .../OpenCASCADEFoundationClassesTargets.cmake`**
  followed by `Builtin OpenCASCADE library not found`. Older builds registered their Open
  CASCADE build folders in CMake's package registry, and CMake picked a broken one from there.
  The current build ignores that registry, so pull the latest `main`. On an older branch, clear
  the entries, which only ever point at build folders:

  ```powershell
  reg delete HKCU\Software\Kitware\CMake\Packages\OpenCASCADE /f
  ```

  On Linux and macOS: `rm -rf ~/.cmake/packages/OpenCASCADE`.
- **`This directory holds an OpenCASCADE kernel built by MinGW or GCC`** (or `by MSVC`, or
  `built for <another target>`). A kernel from the other Windows toolchain, or for another
  target, is in the folder the message names, often left by a build with the wrong cargo.
  Delete that folder and build again.
- **`FUNDACAD_OCCT_ROOT holds no OpenCASCADE install`** or **`FUNDACAD_OCCT_ROOT has to be an
  absolute path`**. The variable points somewhere without a kernel, or is relative. Remove it
  to use the checkout's own `target/OCCT`, or set it to the absolute path of a folder that has
  one. See [`docs/PACKAGING.md`](docs/PACKAGING.md#the-opencascade-kernel).
- **`Compatibility with CMake < 3.5 has been removed from CMake`**. CMake 4 refuses the
  minimum that Open CASCADE 7.8.1 declares. The checkout's `.cargo/config.toml` sets
  `CMAKE_POLICY_VERSION_MINIMUM=3.5`, which cargo only reads when run inside the checkout. Set
  that environment variable yourself when building from elsewhere.
- **`could not find any instance of Visual Studio`**. The Build Tools are missing the
  **Desktop development with C++** workload, add it from the Visual Studio Installer.
