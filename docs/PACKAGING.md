# Packaging FundaCAD

FundaCAD is a [Tauri 2](https://v2.tauri.app) desktop app with its geometry
engine compiled in:

- **Frontend**, TypeScript + Vite, built with `npm run build` (Node 22) into `dist/`.
- **App shell**, Rust (`src-tauri/`): the window, native dialogs, the document
  container, plugins, and the supervisor of the geometry engine.
- **Geometry engine**, the Funda Engine, Rust (`crates/`, docs/ENGINE.md) on OpenCASCADE, run as
  a worker process of the same executable (`fundacad --engine`), so a bundle
  carries one executable and no runtime beside it.
- **MCP server**, `fundacad-mcp`, linked into the app and started with
  `fundacad --mcp` (docs/MCP.md).

CI: [`.github/workflows/build.yml`](../.github/workflows/build.yml) builds
Linux x86_64, macOS arm64 and Windows x64, publishes the rolling `beta`
release from `main` and the rolling `development` build from `dev`
(docs/ENGINE.md section 7). The sidecar build on the `legacy`
branch is retired and publishes nothing.

## Building a bundle

```sh
npm ci
npx tauri build --config src-tauri/tauri.beta.conf.json
```

What the pieces are:

- **`tauri.conf.json`** is the whole app: the window, the Content-Security-Policy
  (no loopback origin, the engine is reached over Tauri IPC), the updater's
  feed (`beta/latest.json`) and the bundle targets. It declares no
  `resources`, so nothing but the executable and the MCP server is bundled.
- **`tauri.beta.conf.json`** adds what only a release bundle needs: updater
  artifacts and the rpm and NSIS compression settings. `fundacad-mcp` is a
  library dependency of the app, so every bundled `fundacad` also serves MCP
  over stdio when started with `--mcp`. Its private engine is the same app,
  `fundacad --engine --ws`, and its live mode attaches to the window through
  `session.json`.
- **OpenCASCADE 7.8.1 is compiled from source**, statically, by the `occt-sys`
  crate the vendored bindings (`third_party/opencascade-rs`) pull in. It needs
  cmake and a C++ toolchain and takes about twenty minutes cold. See
  [The OpenCASCADE kernel](#the-opencascade-kernel) below.
- **Plugin bundles** are packed by `scripts/build-plugins.py`, which builds each
  plugin's geometry component with `scripts/build-plugin-wasm.py` (the
  `wasm32-wasip2` target), and are published to the same release.

Linux needs the WebKitGTK stack Tauri documents, plus cmake:

```sh
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf cmake
```

Bundles land under `src-tauri/target/release/bundle/`: `.AppImage`, `.deb` and
`.rpm` on Linux, `.app` and `.dmg` on macOS, `.msi` and NSIS `-setup.exe` on
Windows. CI also publishes `src-tauri/target/release/fundacad.exe` as the
portable Windows download.

The release publishes each of them under one fixed name with no version in it,
so every build replaces the same files and the SourceForge mirror that copies
the release keeps one file per download instead of one per build:

| Platform | Files on the `beta` release |
| --- | --- |
| Linux | `FundaCAD-linux-x86_64.AppImage`, `.deb`, `.rpm`, `.flatpak` |
| Windows | `FundaCAD-windows-x64-setup.exe`, `FundaCAD-windows-x64.msi`, `FundaCAD-windows-x64-portable.exe` |
| macOS | `FundaCAD-macos-arm64.dmg`, `FundaCAD-macos-arm64.app.tar.gz` (updater) |

Signatures are the same name plus `.sig`, made by the `sign` job from the
finished bundles (the bundle job never holds the key); `latest.json` and the
`plugin-<id>.zip` bundles keep their names. The version is in the release
title and notes.

## The OpenCASCADE kernel

The build script of `opencascade-sys` (`third_party/opencascade-rs/crates/opencascade-sys/build.rs`)
finds or builds the kernel like this:

- **Where it lives.** `FUNDACAD_OCCT_ROOT` names the install directory (its
  `cmake`, `include` and `lib`, or `lib/cmake/opencascade` on Linux and macOS).
  The root `.cargo/config.toml` sets it to `<repo>/target/OCCT`, relative to the
  checkout, and cargo reads that file from `src-tauri` too, so the root
  workspace and the app share one kernel per checkout. An environment variable
  of the same name overrides it, which is how several checkouts or worktrees
  share one kernel. It has to be an absolute path: a relative one would resolve
  against the build script's own directory, so the build script refuses it.
- **Cross builds.** A build for a target other than the host (`cargo build
  --target ...`, or a macOS universal build) uses `<parent>/<target triple>/OCCT`
  beside that directory instead, `target/<triple>/OCCT` by default, so each
  target gets its own kernel.
- **First build.** When that directory holds no complete install (every
  toolkit library in `OCCT_LIBS` and the cmake config files), the kernel is
  built into it (it has to be named `OCCT` for that, a quirk of `occt-sys`).
  The build script keeps its bookkeeping in `.fundacad` inside it: a lock file,
  so two cargo runs that both need the kernel take turns and building the
  workspace and the app at once compiles it once; an `installing` marker that
  is only removed once the install finished, so an interrupted build is
  resumed rather than linked; and a `target` stamp naming the target triple
  the kernel was built for.
- **No CMake package registry.** OCCT's own build used to register its build
  tree in the CMake user package registry (`HKCU\Software\Kitware\CMake\Packages\OpenCASCADE`
  on Windows, `~/.cmake/packages/OpenCASCADE` elsewhere), and `find_package`
  fell back to that registry whenever the expected install was missing, so a
  stale or half built tree from anywhere on the machine got picked up. The
  kernel build now writes nothing there (and removes an entry for its own
  build tree should one appear) and the find step reads neither registry, it
  is pointed at the exact install instead. Entries older builds left there are
  therefore harmless.
- **Wrong toolchain.** On Windows a kernel built by MinGW (`lib/libTK*.a`, or a
  `build` configured for `MinGW Makefiles`) cannot be linked by an MSVC build,
  nor the other way round. The build script stops with a message naming the
  directory to delete instead of failing later in cmake or the linker. Use the
  rustup MSVC toolchain; a `cargo` that defaults to `windows-gnu` (a GNU rustup
  default, or another Rust install earlier on PATH) builds that target, which the build script refuses because that
  kernel crashes in ordinary fillets.
- **Optimization on Windows.** The `cmake` crate, left to pick the Visual
  Studio generator itself, replaces the Release flags with the compiler's own
  minus every `/O`, which compiled the kernel with no optimization at all. The
  build script names that same generator, so CMake's Release flags
  (`/O2 /Ob2`) stay in place. A kernel built the old way is recognized by the
  flags in its `build/CMakeCache.txt` and rebuilt once, which a cargo warning
  announces; the `release-flags` stamp in `.fundacad` keeps that to once.
- **Checked reads.** The kernel is configured with
  `BUILD_RELEASE_DISABLE_EXCEPTIONS=OFF`, so OCCT keeps its index range checks
  in Release and an out of range index in a geometry blob throws instead of
  reading wild memory, and with `BUILD_CPP_STANDARD=C++20`, under which every
  `stream >> char_array` in the shape readers stops at the array's size. A
  kernel whose `build/CMakeCache.txt` holds other values is rebuilt once; the
  `checked-reads` stamp in `.fundacad` keeps that to once. A cached kernel
  without its `build` directory is not recognized, which is why the CI cache
  key carries a version token.
- **CMake 4.** `CMAKE_POLICY_VERSION_MINIMUM=3.5` (set by the root
  `.cargo/config.toml`) lets CMake 4 configure OCCT 7.8.1, whose declared
  minimum it otherwise refuses.
- **CI** caches `target/OCCT` without its `build` directory, in `rust-geom`
  and `bundle` under one key.
- **The old location.** Builds from before this layout installed the kernel
  in `src-tauri/target/OCCT`. Nothing reads it any more, so it can be deleted.

## Flatpak

`build-flatpak` repackages the Linux `.deb` with
`packaging/flatpak/dev.fundacad.app.yml` on the GNOME runtime (Flathub), which
carries WebKitGTK 4.1 and GTK 3, and checks that `ldd` resolves every library
the binary links inside it. It runs on native Wayland with an X11 fallback,
reads game controllers through `--device=input` and a SpaceMouse through the
spacenavd socket (`/run/spnav.sock`), since hidraw would need `--device=all`,
and has no in-app updates, since the updater only replaces AppImages
(`src-tauri/src/lib.rs`). A failed Flatpak build leaves it out of the
release without holding the release back.

## FundaCAD 2 experimental downloads

`fc2-package` in [`.github/workflows/fc2-app.yml`](../.github/workflows/fc2-app.yml) builds the native app
(`crates/fundacad-app`) with `fundacad-engine` and `fundacad-mcp` beside it, and `fc2-experimental` publishes them to
the rolling `v2-experimental` pre-release with `SHA256SUMS.txt`. On Windows there are three:

- `fundacad-2-experimental-windows-x64.zip`, the portable app with no plugins but the core ones.
- `fundacad-2-experimental-windows-x64-setup.exe`, the same app as a per user NSIS install
  (`packaging/fc2/windows/installer.nsi`, built by `build-installer.sh` with the NSIS pinned in `nsis.sha256`). It
  installs to `%LOCALAPPDATA%\FundaCAD 2 Experimental`, adds a Start menu entry and an uninstaller, and registers Open
  With as the table below says. Unsigned. Only the setup carries `fundacad-thumbs.dll` (`crates/fundacad-thumbs`), which
  shows the picture inside a document as its icon in Explorer. The zip and the portable exe register nothing, so with
  them Explorer shows the plain icon.
- `fundacad-2-experimental-windows-x64-portable.exe`, one file that is the app, its engine and the MCP server. It is
  `fundacad-app` built with the `portable` feature, which links `fundacad-geom` (so OpenCASCADE) and `fundacad-mcp` in
  and dispatches on the first argument: `--engine --stdio` is the app's worker, `--engine --ws` the MCP server's
  private engine, `--mcp` the MCP server, anything else the app. The app starts its engine from its own exe, still as a
  separate sandboxed process. An empty file named `portable` beside it keeps settings, logs and previews in `data`
  beside it instead of the user's profile, unless `data` cannot be made there. Dev builds and `cargo test` leave the
  feature off and never link OpenCASCADE. The exe is a GUI subsystem binary, so `--engine` and `--mcp` print nothing
  when run by hand in a console, they only work over pipes as the app and MCP hosts run them.

Plugins are separate downloads, none ships inside the app. `fc2-fplugins` builds every plugin whose manifest has a
`format` once, on Linux, as the packages are the same for every system: `scripts/build-plugin-wasm.py` builds its
components, and `scripts/pack-fplugins.py` packs each into `<id>-<version>.fplugin` (docs/fc2/plugin-api.md) and writes
`fundacad-2-plugins.json`, the index the app reads, with each package's download URL, sha256 and size. Its `--check`
mode and `scripts/test_pack_fplugins.py` run in CI. `fc2-experimental` uploads the packages and the index with the
app, and deletes any release asset this build did not make, so a plugin no longer built drops off the release. A
build reads the index of the channel its version came from (`crates/fundacad-app/src/plugins/catalog.rs`), see the
next section.

### Android

`fc2-android` builds `fundacad-2-experimental-android-arm64.apk` for Android 10 and later on 64 bit ARM, with
`packaging/fc2/android/build-apk.sh <work-dir> --unsigned`. That downloads the NDK and the SDK parts against pinned
SHA-256 sums and builds the engine with `build-engine.sh` first. `fc2-android-sign` then signs the APK, builds nothing
and is the only job that sees the Android key. The APK goes on `v2-experimental` and on every candidate and finished
release with the other files.

- **Its entry in `latest.json`** is `fc2-android-aarch64-apk`, with the same minisign signature as the other downloads
  and also the APK's `version_code` and `size`. FundaCAD 1 and the desktop builds look up only their own key and only
  its `url` and `signature`, so they pass over it.
- **A failure** of either job leaves the APK out, the release goes on. `v2-experimental` then keeps its last good APK
  as a download, and the feed has no Android entry, so the app says that this build came without an app for Android.
- **The key** is a PKCS12 keystore with the alias `fundacad`, in the secrets `ANDROID_KEYSTORE_BASE64` and
  `ANDROID_KEYSTORE_PASSWORD` of the `updater-signing` environment. Without them the APK is built and not published.
  `packaging/fc2/android/release-cert.sha256` holds the SHA-256 of its certificate, which is public, and an APK signed
  with another key is refused. Android takes an update only from the same key, so keep a copy of the keystore.
- **The version code** is 100000 plus the workflow's run number, so every later run installs over every earlier one, on
  all channels. Android refuses a lower one. Renaming `fc2-app.yml` starts the run number again at 1, raise the 100000
  then. `release.sh` refuses a version whose APK does not have a higher code than the one on `v2-rc`, and also
  when a finished release that is out has the same or a higher code. Switching the channel in the app
  can name a build made earlier than the installed one, the app then says that it waits for the next.
- **In the app** `crates/fundacad-app/src/diag/update_android.rs` checks the download as on the other systems, then its
  key and version code, and `Installer.java` hands it to Android, which asks before it installs. An APK from before this
  has to be replaced by hand once.

By hand, on x86_64 Linux, `build-apk.sh <work-dir>` signs with a trial key it makes in the work folder, and the version
code is the count of commits, which needs the full history: in a shallow checkout the script stops until `VERSION_CODE`
is set. Such an APK does not update itself, its key is not the one of the releases. To sign with another key set
`KEYSTORE`, `KEYSTORE_PASSWORD` and, when it is not `fundacad`, `KEYSTORE_ALIAS`. An APK signed with another key installs
only after the old one is uninstalled, which deletes the app's own files.

Every installed FundaCAD 1 reads `latest.json` on the tags `beta` and `development`. `packaging/fc2/update-feed.py`
refuses a feed with a key outside `fc2-` or a download on those tags, and `--check-release` stops `fc2-experimental`
and `fc2-release` before the first upload when the tag is one of them, when the tag and the version do not belong
together, or when it would mark a version with a suffix as Latest.

### iPhone and iPad

`fc2-ios` builds an unsigned `.ipa` and plays with the app in the simulator. It is a trial, publishes nothing and runs
only on the branch `feat/ios-trial` or by hand. [IOS.md](IOS.md) has the scripts and how to install it.

### Early files from a `dev` push

The `fc2-early` job puts each download on the `v2-early` pre-release as soon as its job finishes, the Android APK
first, without waiting for the tests. They are untested and have no signature files, so installed copies are never
offered them: download and install by hand. `v2-experimental` still changes only after every job has passed. A newer
push empties `v2-early` and fills it again.

## FundaCAD 2 release channels

| Channel | Versions | Feed and plugin list | Downloads |
| --- | --- | --- | --- |
| Stable | `2.0.0` | the Latest release | the same release, `v2.0.0` |
| Release Candidate | `2.0.0-rc.1`, then `2.0.0` | `v2-rc` | `v2.0.0-rc.1`, then `v2.0.0` |
| Develop | `2.1.0-indev.412` | `v2-experimental` | `v2-experimental` |

`2.0.0-indev.N` sorts below `2.0.0-rc.N`, which sorts below `2.0.0`. `crates/fundacad-app/src/diag/update.rs` reads
the channel of a build from its version and uses it until the person picks one in Preferences > Updates. So a person
who only downloaded a candidate is on Stable once `2.0.0` is installed, and one who picked Release Candidate gets
`2.1.0-rc.1` next. `v2-rc` holds only `latest.json` and `fundacad-2-plugins.json`, both name files on the version's
own tag.

### The changelog

Release notes come from changelog commits, not from a file. When something a user would notice lands, add one empty
commit for it beside the work:

```
git commit --allow-empty -m "changelog(new): Select an edge and type a number to set its length"
```

The kinds are `new`, `faster` and `fix`, listed as New, Faster and Fixed. Write one entry per thing the user notices,
and none for a fix to something no release has had. `packaging/fc2/changelog.sh` collects them: a candidate and the
Develop build list what came since the newest release or candidate, a finished release what came since the last
finished one. A pushed entry is not rewritten, correct the text of the release instead. `CHANGELOG.md` belongs to
FundaCAD 1.

### Making a candidate or a finished release

1. Merge the commit to release into `main`. The workflow refuses every other branch.
2. Actions, fc2-app, Run workflow on `main`: kind `rc` with version `2.0.0-rc.1`, or kind `stable` with `2.0.0`. Leave
   `dry_run` on. It builds, tests, signs and checks everything and uploads nothing to a release.
3. Read the end of the `fc2-release` log, which lists the files and the notes. A platform that did not build is named
   as left out of the feed. Linux ARM64, Windows ARM64, macOS and Android do not stop a release when they fail.
4. Run it again with `dry_run` off. This builds everything a second time.

`packaging/fc2/release.sh` makes the decisions, before the build and again before the upload. The version has to fit
the kind and be newer than what is out, a candidate newer than every release and a finished version newer than every
finished one. Signing has to be on (`UPDATER_SIGNING`, see [The updater](#the-updater)).

The files go into a draft first and `latest.json` last, then the draft is published, as a prerelease for a candidate
or as Latest for a finished version. After that `v2-rc` gets the plugin list and then the feed. A finished `2.0.1`
leaves `v2-rc` alone while `2.1.0-rc.1` is on it. When the job breaks off, use Re-run failed jobs: it goes on with the
same files, also when the version is already out and only `v2-rc` is missing.
`python scripts/test_fc2_release.py` runs the script against a fake `gh`.

### Moving Develop on

Develop's version is in `crates/fundacad-app/VERSION`, and CI puts the run number in place of its last number. Change
that line to `2.1.0-indev.0` on `dev` when `2.0.0-rc.1` goes out. Until then the candidate is newer than Develop.

Never mark a FundaCAD 1 release Latest after FundaCAD 2.0. Stable reads its feed and its plugin list from the Latest
release, so its updates would stop until a FundaCAD 2 release is Latest again.

## Sizes

Measured on Windows, 2026-09-17, against a sidecar build from `legacy`:

| | sidecar (0.2.125) | Funda Engine |
|---|---|---|
| `.msi` | 162.7 MB | **23.3 MB** |
| `-setup.exe` (NSIS) | 157.3 MB | **23.1 MB** |
| `fundacad.exe` | small, plus an 800 MB sidecar runtime beside it | 62.4 MB, and nothing beside it |

MCP is linked into `fundacad.exe`, so the Windows portable download is that
single executable. It still requires the system WebView2 runtime.

## What CI checks about a bundle

- the bundle configs declare no `resources`;
- the built binary registers `engine_attach`, the IPC command the webview
  reaches the engine through, and contains the MCP stdio server;
- the AppImage carries no sidecar runtime;
- the AppImage carries a real `.DirIcon`, in place of the symlink Tauri's
  bundler leaves, and it is the same 256×256 app icon
  (`src-tauri/icons/128x128@2x.png`, generated from
  `assets/brand/fundacad-mark.svg` by `tauri icon`) as the root icon the desktop file's
  `Icon=` names and `usr/share/icons/hicolor/256x256/apps`;
- AppRun sources `packaging/appimage-deps-check.sh` first, which names any
  system library the binary cannot find and how to install it;
- every plugin that names a `geometryWasm` component has it in its bundle.

## What each installer registers for Open With

`.funda` (JSON) and `.fundab` (binary) are FundaCAD documents everywhere. Windows
and macOS take them from `bundle.fileAssociations` in `src-tauri/tauri.conf.json`;
Linux from the files in `packaging/`. The MIME types are the same on every
platform, `application/x-fundacad` and `application/x-fundacad-bundle`, and
`launch_args.rs` checks the config and the Linux files agree.

| Installer | What it registers | How the path reaches the app |
|---|---|---|
| NSIS `.exe` (Windows) | `Software\Classes\.funda` and `.fundab` (under HKCU for a per user install, HKLM for all users) point at the ProgIDs `FundaCAD document` and `FundaCAD binary document`, whose description is the Explorer Type column, `DefaultIcon` is `fundacad.exe,0` (the app icon) and `shell\open\command` is `<install dir>\fundacad.exe "%1"`. The uninstaller removes them. | argv. The exe is unquoted in that command, so an install path with spaces reaches argv in pieces; only arguments that name a document are kept, so the pieces drop out. |
| WiX `.msi` (Windows) | advertised ProgIDs `FundaCAD.funda` and `FundaCAD.fundab` with the description, and an `open` verb `"<install dir>\fundacad.exe" "%1"`. The template names no icon for them. | argv. |
| FundaCAD 2 NSIS `setup.exe` (Windows) | the same keys under HKCU for `.funda`, `.fundacad`, `.fundab` and `.fplugin`, with ProgIDs of its own (`FundaCAD2Experimental.funda` and so on) so it installs beside FundaCAD 1, and the previous ProgID kept in `<ProgID>_backup`, which the uninstaller puts back when that class still exists. A silent update leaves `.funda` and `.fundab` with an owner whose class exists. At start an installed copy takes them back from a class that is gone (`crates/fundacad-app/src/diag/file_types.rs`), as FundaCAD 1's uninstaller can leave them. `DefaultIcon` is the exe's icon resource 1, built from `crates/fundacad-app/assets/brand/icons/fundacad.ico`. The command quotes the exe, `"<install dir>\fundacad-app.exe" "%1"`. The thumbnail handler is a COM class of its own under `CLSID` in the 64 bit view, and `.funda`, `.fundacad` and `.fundab` name it under `ShellEx\{e357fccd-a995-4576-b01f-234630154e96}` unless another program's handler is there. Windows runs it in a process apart from Explorer. An update renames a DLL in use to `fundacad-thumbs.dll.old`. | argv, the first argument. |
| FundaCAD 2 `.app` / `.dmg` (macOS) | `CFBundleDocumentTypes` for `.funda`, `.fundacad`, `.fundab` and `.fplugin` with the `FundaCAD.icns` document icon, FundaCAD 1's `dev.fundacad.app.funda` and `.fundab` types imported rather than exported and ranked Default so FundaCAD 1 stays their owner, `.fundacad` exported as `dev.fundacad.experimental.fundacad` conforming to the `.funda` type, and `dev.fundacad.app.fplugin` exported. | `on_open_urls` with `file://` URLs, handed to the open window. |
| FundaCAD 2 `.deb` / `.rpm` / Flatpak (Linux) | `packaging/fc2/dev.fundacad.Experimental.mime.xml`, FundaCAD 1's MIME types with `.fundacad` added and `application/x-fundacad-plugin`, the PNG icon set in hicolor, and `MimeType=` in the desktop file. The `.deb` and `.rpm` also install a thumbnailer that runs `fundacad-app --thumbnail`, which serves the picture Home keeps for a document it has opened, or else the one inside the file. GNOME starts it in a sandbox that holds `/usr` and no `/opt`, so both packages install to `/usr/lib/fundacad-2-experimental`. Flatpak does not export thumbnailers. | `fundacad-app %f`, argv. |
| portable `fundacad.exe` | nothing. | Open With, Choose another app, still starts it with the path in argv. |
| `.app` / `.dmg` (macOS) | `CFBundleDocumentTypes` in `Info.plist` with role Editor and rank Owner, and `UTExportedTypeDeclarations` for `dev.fundacad.app.funda` (conforms to `public.json`) and `dev.fundacad.app.fundab` (conforms to `public.data`), each with its extension and MIME type. Launch Services reads it when the app is first seen, in `/Applications` or anywhere else. No document icon: Tauri 2.9's config has no field for one, so Finder shows its generic document. | `RunEvent::Opened` with `file://` URLs, at start and while the app runs. argv carries no path on macOS. |
| `.deb` / `.rpm` (Linux) | `MimeType=` in the desktop file (`packaging/fundacad.desktop.hbs`, which replaces Tauri's own) and the shared MIME info `/usr/share/mime/packages/dev.fundacad.app.xml`, which also knows a `.fundab` by its `FUNDACAD` magic. | `fundacad %F`, argv. |
| AppImage | the same desktop file inside the image, registered only by an integration tool such as AppImageLauncher. | argv. |
| Flatpak | its own copy of the desktop file and MIME info, under the `dev.fundacad.app` icon name. | argv. |

A path that arrives while FundaCAD runs goes to the open window: on Windows and
Linux the second launch hands its argv over through the single instance plugin
and exits, on macOS the Opened event comes to the running app. Every path lands
in one queue (`launch.rs`) that the page takes from once recovery has settled,
and it opens the first. `sh scripts/check-launch-args.sh` runs the parsing tests
(`src-tauri/tests/unit/launch_args.rs`) on Windows without the webview stack,
including ones that start a process with the command lines the
installers register.

## Code signing & notarization

### macOS

Unsigned `.app`/`.dmg` are blocked by Gatekeeper on other machines (the release
notes give the `xattr` workaround). With an Apple Developer ID certificate, add
the `APPLE_*` secrets and `--config src-tauri/tauri.macos-sign.conf.json`, which
turns on the hardened runtime with `Entitlements.plist`: the plugin host
compiles WebAssembly at run time, which the hardened runtime otherwise refuses.
See the [Tauri macOS signing docs](https://v2.tauri.app/distribute/sign/macos/).
Not configured here.

### Windows

Signing avoids SmartScreen warnings but is not required to run. Needs an
Authenticode certificate, see
[Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/). Not
configured here.

### Linux

AppImage, `.deb` and `.rpm` are not code signed in the Apple or Windows sense.

### The updater

Tauri's updater verifies a release with the minisign key in `tauri.conf.json`,
this project's own since 1.0.386. The release job withholds `latest.json` if
that key is upstream's again (tests/security/updater.test.ts).

The `sign` job alone holds the private key. It installs the lockfile with
`npm ci --ignore-scripts`, so the only code it runs is the tauri CLI, and it
signs the bundles the `bundle` job built. That job runs npm, crates.io and
downloaded tools, so a compromised build dependency could still get a
trojaned bundle signed. The key never reaches that code, the bytes do.

Signing needs a one time setup in the repository settings:

- an environment `updater-signing` holding the secrets
  `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and
  for FundaCAD 2's APK the two of [Android](#android), with
  deployment rules for the branches `dev` and `main` and the tags `v1.*`;
- the repository variable `UPDATER_SIGNING` set to `true`;
- the old repository level copies of both secrets deleted.

Until then the `sign` job is skipped and every release ships without
`latest.json`. On `dev` a failed `sign` job does not stop the release, it
publishes without `latest.json` and deletes the old one, since the asset names
are fixed and an old signature would pair with new bytes. Development installs
then stop updating until a signed run succeeds, and only the job's warning
says so.
