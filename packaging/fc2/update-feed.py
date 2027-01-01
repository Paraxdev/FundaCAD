#!/usr/bin/env python3
"""Writes FundaCAD 2's latest.json, the feed the in-app updater reads (crates/fundacad-app/src/diag/update.rs).

Usage: update-feed.py <dir> <version> <download base url> <out latest.json>
       update-feed.py --newer <live latest.json> <version>
       update-feed.py --after <version> <other version>
       update-feed.py --feed-version <latest.json>
       update-feed.py --android-after <new latest.json> <live latest.json>
       update-feed.py --check <latest.json>
       update-feed.py --check-release <tag> <version> <latest: true or false>

Only a file in <dir> with its <file>.sig beside it gets an entry. The keys are fc2-<os>-<arch>-<kind>, so FundaCAD 1,
which reads windows-x86_64 and the like, never takes one. Exits 1 when no file was signed, 3 when a signature was
made with another key than the one the app ships.

The Android entry also holds the APK's version_code and size. Android installs only a higher code over a lower one, so
the app compares it before it offers the file, and an APK whose code cannot be read is left out. Every other reader
takes the url and the signature of its own key and passes over the rest.

--newer exits 0 when the live feed's version is newer than <version>, 1 when it is not.
--after exits 0 when <version> is newer than <other version>, 1 when it is not. --feed-version prints a feed's version.
--android-after exits 1 when the live feed's APK has the same or a higher version code, 0 when either has no APK.
--check exits 4 for a feed FundaCAD 1 could act on, --check-release for a release that would reach its feeds. A feed
that fails --check is never written.
"""

import base64
import datetime
import json
import re
import struct
import sys
import urllib.parse
import zipfile
from pathlib import Path

PLATFORMS = {
    "fc2-windows-x86_64-setup": "fundacad-2-experimental-windows-x64-setup.exe",
    "fc2-windows-x86_64-portable": "fundacad-2-experimental-windows-x64-portable.exe",
    "fc2-windows-aarch64-setup": "fundacad-2-experimental-windows-arm64-setup.exe",
    "fc2-linux-x86_64-appimage": "FundaCAD-2-experimental-x86_64.AppImage",
    "fc2-linux-aarch64-appimage": "FundaCAD-2-experimental-aarch64.AppImage",
    "fc2-darwin-aarch64-app": "fundacad-2-experimental-macos-arm64.app.tar.gz",
}
ANDROID = "fc2-android-aarch64-apk"
APK = "fundacad-2-experimental-android-arm64.apk"

# update_sig.rs PUBLIC_KEY, FundaCAD 1's updater key.
KEY_ID = 0x57D9422B3DE4A056

# The releases whose latest.json every installed FundaCAD 1 reads.
V1_TAGS = ("beta", "development")

FINISHED = r"\d+\.\d+\.\d+"
# What a rolling tag's feed may hold. Release Candidate ends in the finished version.
ROLLING = {"v2-rc": rf"{FINISHED}(-rc\.\d+)?", "v2-experimental": rf"{FINISHED}-indev\.\d+"}


def key_id(signature: str) -> int:
    """The key id of a Tauri .sig file, base64 of a minisign signature whose second line holds it at bytes 2..10."""
    lines = base64.b64decode(signature).decode("utf-8").splitlines()
    raw = base64.b64decode(lines[1])
    if len(raw) != 74 or raw[:2] != b"ED":
        raise ValueError("not a prehashed minisign signature")
    return int.from_bytes(raw[2:10], "little")


def version_code(apk: Path) -> int:
    """android:versionCode of the <manifest> in an APK, whose AndroidManifest.xml is a list of binary chunks."""
    with zipfile.ZipFile(apk) as z:
        xml = z.read("AndroidManifest.xml")
    at, ids = 8, ()
    while at < len(xml):
        kind, head, size = struct.unpack_from("<HHI", xml, at)
        if size < 8:
            break
        if kind == 0x0180:  # which framework attribute each of the first strings names
            ids = struct.unpack_from(f"<{(size - head) // 4}I", xml, at + head)
        elif kind == 0x0102:  # the first element
            start, step, count = struct.unpack_from("<HHH", xml, at + head + 8)
            for i in range(count):
                name, _, _, _, value = struct.unpack_from("<4xIIHHI", xml, at + head + start + i * step)
                if name < len(ids) and ids[name] == 0x0101021B:
                    return value
            break
        at += size
    raise ValueError("its manifest has no version code")


def android_after(new: Path, live: Path) -> int:
    def code(feed: Path) -> int:
        entry = json.loads(feed.read_text(encoding="utf-8"))["platforms"].get(ANDROID, {})
        return entry.get("version_code", 0)

    return 1 if 0 < code(new) <= code(live) else 0


def version_key(v: str):
    """Semver precedence, as update.rs compare()."""
    v = v.strip().lstrip("v").split("+")[0]
    core, _, pre = v.partition("-")
    nums = tuple(int(n) for n in core.split("."))
    if not pre:
        return (nums, 1, ())
    ids = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split("."))
    return (nums, 0, ids)


def newer(live: Path, version: str) -> int:
    feed = json.loads(live.read_text(encoding="utf-8"))
    return 0 if version_key(feed["version"]) > version_key(version) else 1


def feed_problems(feed: dict) -> list:
    """Why FundaCAD 1 could act on this feed, empty when it cannot."""
    errs = []
    for key, entry in feed.get("platforms", {}).items():
        if not key.startswith("fc2-"):
            errs.append(f"the key {key} does not start with fc2-, FundaCAD 1 would read it")
        url = urllib.parse.unquote(entry.get("url", ""))
        tag = re.search(r"/releases/download/([^/]+)/", url)
        if tag and tag.group(1).lower() in V1_TAGS:
            errs.append(f"{key} downloads from the tag {tag.group(1)}, which belongs to FundaCAD 1")
    return errs


def release_problems(tag: str, version: str, latest: str) -> list:
    """Why a release of <version> on <tag> must not go out, empty when it may."""
    errs = []
    name = tag.strip().removeprefix("refs/tags/")
    if not name:
        errs.append("the release has no tag")
    if name.lower() in V1_TAGS:
        errs.append(f"the tag {name} belongs to FundaCAD 1, its installs read their updates there")
    if latest not in ("true", "false"):
        errs.append(f"latest is {latest!r}, not true or false")
    if latest == "true" and not re.fullmatch(f"v?{FINISHED}", version.strip()):
        errs.append(f"{version} is not a plain release version, so it may not be marked Latest")
    if name in ROLLING:
        if not re.fullmatch(ROLLING[name], version.strip()):
            errs.append(f"{version} does not belong on {name}")
        if latest == "true":
            errs.append(f"{name} is a rolling tag, so it may not be marked Latest")
    elif re.match(r"v\d+\.", name) and name != f"v{version.strip().removeprefix('v')}":
        errs.append(f"the tag {name} does not name the version {version}")
    return errs


def report(errs: list) -> int:
    for e in errs:
        print(f"::error::{e}", file=sys.stderr)
    return 4 if errs else 0


def main() -> int:
    if len(sys.argv) == 4 and sys.argv[1] == "--newer":
        return newer(Path(sys.argv[2]), sys.argv[3])
    if len(sys.argv) == 4 and sys.argv[1] == "--after":
        return 0 if version_key(sys.argv[2]) > version_key(sys.argv[3]) else 1
    if len(sys.argv) == 3 and sys.argv[1] == "--feed-version":
        print(json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))["version"])
        return 0
    if len(sys.argv) == 4 and sys.argv[1] == "--android-after":
        return android_after(Path(sys.argv[2]), Path(sys.argv[3]))
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        return report(feed_problems(json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))))
    if len(sys.argv) == 5 and sys.argv[1] == "--check-release":
        return report(release_problems(*sys.argv[2:]))
    if len(sys.argv) != 5:
        print(__doc__, file=sys.stderr)
        return 2
    folder, version, base, out = Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/"), Path(sys.argv[4])
    platforms = {}
    for key, name in [*PLATFORMS.items(), (ANDROID, APK)]:
        sig = folder / f"{name}.sig"
        if not (folder / name).is_file():
            print(f"no {name} in this build, {key} left out")
            continue
        if not sig.is_file():
            print(f"{name} has no signature, {key} left out")
            continue
        signature = sig.read_text(encoding="ascii").strip()
        try:
            got = key_id(signature)
        except (ValueError, IndexError, UnicodeDecodeError) as e:
            print(f"{sig.name} is not a Tauri signature: {e}", file=sys.stderr)
            return 3
        if got != KEY_ID:
            print(f"{sig.name} was signed with key {got:016X}, the app only trusts {KEY_ID:016X}", file=sys.stderr)
            return 3
        platforms[key] = {"signature": signature, "url": f"{base}/{name}"}
        if key == ANDROID:
            try:
                code = version_code(folder / name)
            except (ValueError, KeyError, struct.error, zipfile.BadZipFile) as e:
                print(f"::warning::{name} does not say its version code, {key} left out: {e}", file=sys.stderr)
                del platforms[key]
                continue
            platforms[key] |= {"version_code": code, "size": (folder / name).stat().st_size}
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    feed = {"version": version, "pub_date": now, "platforms": platforms}
    if errs := feed_problems(feed):
        return report(errs)
    out.write_text(json.dumps(feed, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(feed, indent=2))
    return 0 if platforms else 1


if __name__ == "__main__":
    sys.exit(main())
