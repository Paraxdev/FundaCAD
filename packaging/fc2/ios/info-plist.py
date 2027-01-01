#!/usr/bin/env python3
"""Writes the iOS app's Info.plist from the macOS one, which declares the same document types.

Usage: info-plist.py <macOS Info.plist> <version> <iphoneos|iphonesimulator> <icon name>... > Info.plist
"""

import plistlib
import sys

source, version, platform, *icons = sys.argv[1:]
with open(source, "rb") as f:
    info = plistlib.load(f)

for key in [
    "CFBundleIconFile",
    "LSApplicationCategoryType",
    "LSMinimumSystemVersion",
    "NSHighResolutionCapable",
    "NSSupportsAutomaticGraphicsSwitching",
]:
    del info[key]
every_way = [f"UIInterfaceOrientation{way}" for way in ("Portrait", "PortraitUpsideDown", "LandscapeLeft", "LandscapeRight")]
number = version.split("-")[0]
info |= {
    "CFBundleShortVersionString": number,
    "CFBundleVersion": number,
    "FundaCADVersion": version,
    "CFBundleSupportedPlatforms": ["iPhoneOS" if platform == "iphoneos" else "iPhoneSimulator"],
    "CFBundleIcons": {"CFBundlePrimaryIcon": {"CFBundleIconFiles": icons}},
    "CFBundleIcons~ipad": {"CFBundlePrimaryIcon": {"CFBundleIconFiles": icons}},
    "DTPlatformName": platform,
    "LSRequiresIPhoneOS": True,
    "MinimumOSVersion": "15.0",
    "UIDeviceFamily": [1, 2],
    "UIRequiredDeviceCapabilities": ["arm64", "metal"],
    "UILaunchScreen": {},
    "UISupportedInterfaceOrientations": every_way,
    "UIApplicationSceneManifest": {
        "UIApplicationSupportsMultipleScenes": False,
        "UISceneConfigurations": {
            "UIWindowSceneSessionRoleApplication": [
                {"UISceneConfigurationName": "FundaCAD", "UISceneDelegateClassName": "GPUIIosSceneDelegate"}
            ]
        },
    },
    # The app's Documents folder shows in Files, and a document is opened where it is.
    "UIFileSharingEnabled": True,
    "LSSupportsOpeningDocumentsInPlace": True,
    "UIApplicationSupportsIndirectInputEvents": True,
    "CADisableMinimumFrameDurationOnPhone": True,
    "NSLocalNetworkUsageDescription": "FundaCAD talks to the printers on your network that you add.",
}
for group in ("UTImportedTypeDeclarations", "UTExportedTypeDeclarations", "CFBundleDocumentTypes"):
    for entry in info[group]:
        entry.pop("UTTypeIconFile", None)
        entry.pop("CFBundleTypeIconFile", None)
plistlib.dump(info, sys.stdout.buffer)
