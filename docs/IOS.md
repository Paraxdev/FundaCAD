# FundaCAD on an iPhone or iPad (trial)

The trial targets iOS and iPadOS 15 or later on devices with Metal. The simulator build has run on both an iPhone
and an iPad simulator. **The device build has not been tested on hardware.** Keep a backup of your documents outside
the app.

## Install it with a free Apple ID

1. Sign in to GitHub and open the [fc2-ios runs](https://github.com/Paraxdev/FundaCAD/actions/workflows/fc2-ios.yml).
   Choose a successful run on `feat/ios-trial`.
2. Download `fc2-ios-unsigned-ipa` under Artifacts. Extract the zip and leave the `.ipa` inside it intact.
3. Connect your device to your computer. Follow the setup instructions for a sideloading tool you trust, such as
   [AltStore Classic](https://altstore.io) or [Sideloadly](https://sideloadly.io).
4. Select the `.ipa` in the tool. Use your Apple ID to sign and install the app. The download itself is unsigned.
5. If asked, trust the developer profile in Settings, General, VPN & Device Management. On iOS 16 or later, enable
   Developer Mode under Settings, Privacy & Security and follow the restart prompt.
6. Open FundaCAD. In Files, look under On My iPhone or On My iPad for the app's folder. Open and Save As also let
   you choose other locations in Files.

**Sign the app again every 7 days** with a free Apple ID. If the signature expires, the app will not open until you
refresh it. Use the same Apple ID for updates. Deleting the app also deletes its local documents.

## What is missing

1. The app cannot start a slicer, an assistant server or another program. Export a file and share it from Files.
2. Install updates with the sideloading tool. The app cannot install them itself.
3. The engine runs inside the app. A kernel crash ends the app too. Plugins run in an interpreter.
4. A hardware keyboard can enter text, but its shortcuts are unavailable. 3D mice and custom font folders are
   unsupported.

## Build it on a Mac

Use an Apple silicon Mac with Xcode, rustup, CMake, librsvg and XcodeGen. From the repository root, run these
commands to build the simulator app, capture the screens on both devices, and package the device build.

```sh
version=$(tr -d '[:space:]' < crates/fundacad-app/VERSION)
bash packaging/fc2/ios/build-app.sh target/ios simulator "$version" dist
bash packaging/fc2/ios/simulator.sh dist/FundaCAD.app shots
bash packaging/fc2/ios/build-app.sh target/ios device "$version" dist
```

The [workflow](../.github/workflows/fc2-ios.yml) also compares the simulator and Mac engines. It publishes no release.
