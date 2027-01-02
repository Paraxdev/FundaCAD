# Install

FundaCAD 2 is early and experimental. Some features are still missing or broken, so keep backups of your parts. There is no account to make.

The builds are not code signed, so each system warns you once. Want something settled? [FundaCAD 1](#fundacad-1) stays the stable choice, and both can sit on one computer.

## Download

The [download page](https://fundacad.dev/download/) offers the newest build. There are three channels:

1. **Stable**: finished versions, such as `v2.0.0`. There is none for FundaCAD 2 yet.
2. **Release Candidate**: the next finished version, out early for testing, such as `v2.0.0-rc.1`.
3. **Develop**: the [v2-experimental release](https://github.com/Paraxdev/fundacad/releases/tag/v2-experimental), rebuilt as changes land. Some things in it may not work yet.

The file names below are the same in all three, except the Android app, which only Develop has.

## Windows

1. Run `fundacad-2-experimental-windows-x64-setup.exe`. It installs for your user only, no admin rights needed.
2. When Windows protects your PC, click More info, then Run anyway.

The installer adds a Start menu entry and an uninstaller, and opens `.funda`, `.fundacad`, `.fundab` and `.fplugin` files with FundaCAD 2. Explorer then shows the model of a document as its icon, for files saved with version 2.1 or later. The other Windows files below leave the icons as they are.

The other Windows files:

1. `fundacad-2-experimental-windows-x64-portable.exe` is the whole app in one file and runs without installing. Put an empty file named `portable` beside it and it keeps its settings and logs in a `data` folder there.
2. `fundacad-2-experimental-windows-x64.zip` is the app unpacked. Start `fundacad-app.exe` and leave `fundacad-engine.exe` and `fundacad-mcp.exe` beside it.
3. For an ARM PC, take the files with `arm64` in the name.

## macOS

FundaCAD 2 runs on Macs with Apple silicon. Open `fundacad-2-experimental-macos-arm64.dmg` and drag FundaCAD 2 into Applications. Before the first start, run this once in Terminal.

```bash
xattr -dr com.apple.quarantine "/Applications/FundaCAD 2.app"
```

## Linux

The Flatpak is the safest choice. On Ubuntu, run `sudo apt install flatpak` first, then Flatpak offers to add Flathub for the runtime it needs.

```bash
flatpak install --user ./FundaCAD-2-experimental-x86_64.flatpak
flatpak run dev.fundacad.Experimental
```

It installs as its own app, so FundaCAD 1 stays where it is. Besides the network and the graphics card, it reaches only game controllers and the `spacenavd` service for a [3D mouse](../plugins/spacemouse.md#flatpak). Of your files, it reaches the FundaCAD folder in Documents and the files you pick in its file chooser.

The other files:

1. Ubuntu, Debian: `sudo apt install ./fundacad-2-experimental-linux-x64.deb`, then start it as `fundacad-2-experimental`.
2. Fedora, openSUSE: `sudo dnf install ./fundacad-2-experimental-linux-x64.rpm`.
3. Any system: the AppImage runs without installing, after `chmod +x FundaCAD-2-experimental-x86_64.AppImage`.
4. `fundacad-2-experimental-linux-x64.tar.gz` is the app unpacked. Start `fundacad-app` with the other two programs left beside it.

For an ARM computer, take the files with `arm64` or `aarch64` in the name.

To remove it, run `flatpak uninstall dev.fundacad.Experimental`, `sudo apt remove fundacad-2-experimental` or `sudo dnf remove fundacad-2-experimental`, or delete the AppImage.

## Android

The Android app comes with the Develop builds. It needs Android 10 or later on a 64 bit ARM phone or tablet.

1. On the device, open the [download page](https://fundacad.dev/download/), choose Show development builds and download `fundacad-2-experimental-android-arm64.apk`.
2. Open the file, and allow the install when Android asks.

Later versions install from inside the app, see [Updates on Android](#updates-on-android). FundaCAD 2.0 and the builds before it cannot do that yet, their Updates page says that they do not update themselves. Install a newer APK over them by hand once. Your files stay.

## Plugins

Plugins are not inside the app. Get them in Preferences > Plugins > Get plugins, see [Plugins](../plugins/index.md). Each one is also a `.fplugin` file on the same release, the same for every system, which you can drop on the window.

## Updates

When a new build is out, a message says so. Restart & update installs it, after asking you to save your changes. Your files and settings stay.

The Updates page of Preferences has these choices:

1. **Check for updates automatically** is on to start with. Off, nothing is sent until you choose Help > Check for Updates….
2. **Check** picks Every launch, Daily or Weekly. Daily is the default.
3. **Channel** picks Stable, Release Candidate or Develop, as [above](#download). Changing it can install an older version.

![The Updates page of Preferences with its Channel buttons and Check now](../img/updates-page.png)

The installer, the portable exe, the AppImage, the Mac app and the Android app update themselves. For the others, install the newer file over the old one, or update through Flatpak or your package manager.

### Updates on Android

The message about a new build says Download & install there. The download is large, so FundaCAD asks first on a metered connection such as mobile data.

1. Choose Download & install, in the message or on the Updates page of Preferences.
2. The first time, choose Open settings, turn on Allow from this source and go back. On some devices Android restarts FundaCAD at this point, then it goes on by itself.
3. Save your changes when FundaCAD asks.
4. Choose Update or Install when Android asks. Android closes FundaCAD to install, open it again afterwards.

When you cancel, FundaCAD keeps the download for the next try until you close it. An APK that is not from a FundaCAD release, such as one you built, does not update itself.

Android never installs an older build. After you change the channel, its next new build is the one you can install.

## If FundaCAD does not start properly

After two starts in a row that never showed the window, or three that closed soon after, FundaCAD asks what to do.

| Choice | What it does |
| --- | --- |
| Start normally | Tries again as before |
| Start in safe mode | Starts with default settings and no plugins, and changes nothing |
| Reset settings | Backs up your settings, then starts fresh. Your documents stay |

If safe mode works, a plugin or a setting is the cause. Restart normally on the banner leaves it. To start in safe mode yourself, add `--safe-mode` to the command that starts FundaCAD, or set `FUNDACAD_SAFE_MODE=1`.

## Where FundaCAD keeps its files

| System | Settings | Log |
| --- | --- | --- |
| Windows | `%APPDATA%\FundaCAD 2` | `%LOCALAPPDATA%\FundaCAD 2\logs` |
| macOS | `~/Library/Application Support/FundaCAD 2` | `~/Library/Logs/FundaCAD 2` |
| Linux | `~/.config/FundaCAD 2` | `~/.local/share/FundaCAD 2/logs` |
| Flatpak | `~/.var/app/dev.fundacad.Experimental/config/FundaCAD 2` | `~/.var/app/dev.fundacad.Experimental/data/FundaCAD 2/logs` |
| Portable, with a `portable` file | `data\config` beside the exe | `data\logs` beside the exe |

The log is `fundacad.log`. [Report a problem](report.md) attaches its end, with user names hidden, unless you untick it.

## FundaCAD 1

FundaCAD 1 is the stable release, [v1.0.739](https://github.com/Paraxdev/fundacad/releases/tag/v1.0.739), and stays downloadable. Its files start with `FundaCAD-`, for example `FundaCAD-windows-x64-setup.exe`, `FundaCAD-macos-arm64.dmg` and `FundaCAD-linux-x86_64.flatpak`.

FundaCAD 2 installs beside FundaCAD 1 and does not update or remove it. Settings, shortcuts, themes and plugins are not taken over, so set them again in FundaCAD 2 and install its own plugins.

Documents saved in FundaCAD 1 open in FundaCAD 2 as they are, and FundaCAD 2 saves the same `.funda` files. A part saved in FundaCAD 2 can come out different in FundaCAD 1, which ignores these four options without a message:

1. A face with fillets or chamfers around it, [dragged with no tool open](../model/drag.md). FundaCAD 2 moves the fillets and chamfers along with the face.
2. Offset in [Split Body](../model/split.md).
3. Symmetric in the sketch's [Rect Pattern](../sketch/patterns.md).
4. Symmetric in the sketch's [Circular Pat.](../sketch/patterns.md)

Keep a copy of every part you use in both versions.
