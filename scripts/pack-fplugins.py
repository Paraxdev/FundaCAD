#!/usr/bin/env python3
"""Pack every plugin under plugins/ that ships as a package into <id>-<version>.fplugin, and write the plugin index.

A plugin ships as a package when its manifest has a `format` (docs/fc2/plugin-api.md). Its components are built
first by scripts/build-plugin-wasm.py, `--list` prints the ids to hand it. The index, fundacad-2-plugins.json, lists
each package with its download URL on the release named by --tag, its sha256 and size.

Usage:
    python scripts/pack-fplugins.py --list
    python scripts/pack-fplugins.py --out DIR --tag TAG [--repo OWNER/NAME]
    python scripts/pack-fplugins.py --check DIR
"""

import argparse
import datetime
import hashlib
import json
import os
import sys
import zipfile

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLUGINS = os.path.join(REPO, "plugins")
INDEX = "fundacad-2-plugins.json"
SCHEMA = 1
DEFAULT_REPO = "Paraxdev/FundaCAD"
# What a package holds, the rest of the folder (geometry-rs/, logic-rs/, their targets) is source.
PACKED = ("manifest.json", "geometry.wasm", "logic.wasm", "ui", "locales", "icons", "assets", "README.md", "LICENSE")
# Fixed so the same sources pack to the same bytes, and the same sha256.
ZIP_TIME = (1980, 1, 1, 0, 0, 0)


def read_manifest(src):
    with open(os.path.join(src, "manifest.json"), encoding="utf-8-sig") as fh:
        return json.load(fh)


def shippable(root=PLUGINS):
    """(folder, manifest) of every plugin that ships as a package, sorted by id."""
    out = []
    for name in sorted(os.listdir(root)):
        src = os.path.join(root, name)
        if not os.path.isfile(os.path.join(src, "manifest.json")):
            continue
        m = read_manifest(src)
        if "format" in m:
            if m.get("id") != name:
                sys.exit(f"plugins/{name}: the manifest id {m.get('id')!r} is not the folder name")
            out.append((src, m))
    return out


def file_name(m):
    return f"{m['id']}-{m['version']}.fplugin"


def files_of(src):
    """Package path to disk path, sorted."""
    files = {}
    for top in PACKED:
        p = os.path.join(src, top)
        if os.path.isfile(p):
            files[top] = p
        elif os.path.isdir(p):
            for d, dirs, names in os.walk(p):
                dirs.sort()
                for n in names:
                    full = os.path.join(d, n)
                    files[os.path.relpath(full, src).replace(os.sep, "/")] = full
    return dict(sorted(files.items()))


def pack(src, m, out_dir):
    for key in ("geometryWasm", "logic"):
        part = m.get(key)
        if part and not os.path.isfile(os.path.join(src, part)):
            sys.exit(f"plugins/{m['id']}: {key} names {part}, build it first with scripts/build-plugin-wasm.py")
    out = os.path.join(out_dir, file_name(m))
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for arc, path in files_of(src).items():
            info = zipfile.ZipInfo(arc, ZIP_TIME)
            info.external_attr = 0o644 << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            with open(path, "rb") as fh:
                z.writestr(info, fh.read())
    return out


def author_name(a):
    if isinstance(a, dict):
        a = a.get("name")
    return a if isinstance(a, str) and a else None


def one_line(s):
    return " ".join(str(s or "").split())


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def url(repo, tag, name):
    return f"https://github.com/{repo}/releases/download/{tag}/{name}"


def entry(m, path, repo, tag):
    name = os.path.basename(path)
    return {
        "id": m["id"],
        "name": m["name"],
        "version": m["version"],
        "summary": one_line(m.get("summary")),
        "author": author_name(m.get("author")),
        "hostApi": m["hostApi"],
        "file": name,
        "url": url(repo, tag, name),
        "sha256": sha256(path),
        "size": os.path.getsize(path),
        "intents": list(m.get("grants", [])),
        "icon": None,
    }


def build(out_dir, tag, repo=DEFAULT_REPO, root=PLUGINS):
    os.makedirs(out_dir, exist_ok=True)
    plugins = [entry(m, pack(src, m, out_dir), repo, tag) for src, m in shippable(root)]
    index = {
        "schema": SCHEMA,
        "generated": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "plugins": plugins,
    }
    with open(os.path.join(out_dir, INDEX), "w", encoding="utf-8", newline="\n") as fh:
        json.dump(index, fh, indent=2, ensure_ascii=False)
        fh.write("\n")
    return index


def check(out_dir, root=PLUGINS):
    """The problems with the index in out_dir, against the packages beside it and the plugins under root."""
    with open(os.path.join(out_dir, INDEX), encoding="utf-8") as fh:
        index = json.load(fh)
    errs = []
    if index.get("schema") != SCHEMA:
        errs.append(f"schema is {index.get('schema')!r}, not {SCHEMA}")
    want = {m["id"]: m for _, m in shippable(root)}
    got = [p.get("id") for p in index.get("plugins", [])]
    if sorted(got) != sorted(want) or len(set(got)) != len(got):
        errs.append(f"the index lists {sorted(got)}, the plugins that ship are {sorted(want)}")
    keys = {"id", "name", "version", "summary", "author", "hostApi", "file", "url", "sha256", "size", "intents", "icon"}
    for p in index.get("plugins", []):
        pid = p.get("id")
        if set(p) != keys:
            errs.append(f"{pid}: fields {sorted(set(p) ^ keys)} are missing or extra")
            continue
        path = os.path.join(out_dir, p["file"])
        if not os.path.isfile(path):
            errs.append(f"{pid}: {p['file']} is not beside the index")
            continue
        if p["sha256"] != sha256(path) or p["size"] != os.path.getsize(path):
            errs.append(f"{pid}: sha256 or size does not match {p['file']}")
        if not p["url"].endswith("/" + p["file"]):
            errs.append(f"{pid}: the url does not end in the file name")
        with zipfile.ZipFile(path) as z:
            names = set(z.namelist())
            m = json.loads(z.read("manifest.json").decode("utf-8-sig")) if "manifest.json" in names else {}
            for key in ("geometryWasm", "logic"):
                part = m.get(key)
                if part and (part not in names or not z.read(part).startswith(b"\0asm")):
                    errs.append(f"{pid}: {key} {part} is missing or not WebAssembly")
        if not m or p["file"] != file_name(m):
            errs.append(f"{pid}: {p['file']} is not named <id>-<version>.fplugin from its manifest")
            continue
        expect = {"id": m["id"], "name": m["name"], "version": m["version"], "summary": one_line(m.get("summary")),
                  "author": author_name(m.get("author")), "hostApi": m["hostApi"], "intents": m.get("grants", [])}
        for k, v in expect.items():
            if p[k] != v:
                errs.append(f"{pid}: {k} is {p[k]!r}, the manifest says {v!r}")
    return errs


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--list", action="store_true", help="print the ids of the plugins that ship as packages")
    ap.add_argument("--out", help="pack into this folder and write the index there")
    ap.add_argument("--tag", help="the release the packages are downloaded from")
    ap.add_argument("--repo", default=DEFAULT_REPO)
    ap.add_argument("--check", metavar="DIR", help="check the index and packages in DIR")
    ap.add_argument("--plugins", default=PLUGINS, help=argparse.SUPPRESS)
    a = ap.parse_args()
    if a.list:
        print(" ".join(m["id"] for _, m in shippable(a.plugins)))
    elif a.out:
        if not a.tag:
            ap.error("--out needs --tag")
        for p in build(a.out, a.tag, a.repo, a.plugins)["plugins"]:
            print(f"{p['file']}  ({p['size']} bytes)")
    elif a.check:
        errs = check(a.check, a.plugins)
        for e in errs:
            print(e, file=sys.stderr)
        if errs:
            sys.exit(1)
        print(f"{INDEX} matches its packages")
    else:
        ap.error("give --list, --out or --check")


if __name__ == "__main__":
    main()
