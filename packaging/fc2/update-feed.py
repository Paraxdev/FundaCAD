#!/usr/bin/env python3
"""Writes FundaCAD 2's latest.json, the feed the in-app updater reads (crates/fundacad-app/src/diag/update.rs).

Usage: update-feed.py <dir> <version> <download base url> <out latest.json>

Only a file in <dir> with its <file>.sig beside it gets an entry. The keys are fc2-<os>-<arch>-<kind>, so FundaCAD 1,
which reads windows-x86_64 and the like, never takes one. Exits 1 when no file was signed.
"""

import datetime
import json
import sys
from pathlib import Path

PLATFORMS = {
    "fc2-windows-x86_64-setup": "fundacad-2-experimental-windows-x64-setup.exe",
    "fc2-windows-x86_64-portable": "fundacad-2-experimental-windows-x64-portable.exe",
    "fc2-windows-aarch64-setup": "fundacad-2-experimental-windows-arm64-setup.exe",
    "fc2-linux-x86_64-appimage": "FundaCAD-2-experimental-x86_64.AppImage",
    "fc2-linux-aarch64-appimage": "FundaCAD-2-experimental-aarch64.AppImage",
    "fc2-darwin-aarch64-app": "fundacad-2-experimental-macos-arm64.app.tar.gz",
}


def main() -> int:
    if len(sys.argv) != 5:
        print(__doc__, file=sys.stderr)
        return 2
    folder, version, base, out = Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/"), Path(sys.argv[4])
    platforms = {}
    for key, name in PLATFORMS.items():
        sig = folder / f"{name}.sig"
        if not (folder / name).is_file():
            print(f"no {name} in this build, {key} left out")
        elif not sig.is_file():
            print(f"{name} has no signature, {key} left out")
        else:
            platforms[key] = {"signature": sig.read_text(encoding="ascii").strip(), "url": f"{base}/{name}"}
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    feed = {"version": version, "pub_date": now, "platforms": platforms}
    out.write_text(json.dumps(feed, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(feed, indent=2))
    return 0 if platforms else 1


if __name__ == "__main__":
    sys.exit(main())
