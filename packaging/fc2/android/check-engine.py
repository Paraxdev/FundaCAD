#!/usr/bin/env python3
"""Builds the same parts with two engines over stdio and compares them.

Usage: check-engine.py <repo> <reference engine> <engine under test>

Either engine may be a whole command, such as "qemu-aarch64 -L sysroot fundacad-engine-static". The plugin part needs
`scripts/build-plugin-wasm.py FundaCAD.PrintToolbox` run in <repo> first. The text part needs the Liberation fonts, for
qemu in <sysroot>/system/fonts. qemu 6.2 is too old: it ignores MADV_DONTNEED, so memory Android's allocator takes for
zeroed still holds old values and the engine crashes. 10.0 works.
"""

import json
import os
import shlex
import struct
import subprocess
import sys
import tempfile
import threading

LIMIT_S = 900


class Engine:
    def __init__(self, command, work, plugins):
        env = {
            "PATH": os.environ["PATH"],
            "HOME": work,
            "TMPDIR": work,
            "FUNDACAD_DISK_CACHE": "0",
            "FUNDACAD_SHIPPED_PLUGIN_DIR": plugins,
        }
        self.log = open(os.path.join(work, "stderr.log"), "wb")
        self.child = subprocess.Popen(
            [*shlex.split(command), "--stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, env=env
        )
        self.next = 0

    def ask(self, op, **fields):
        self.next += 1
        body = json.dumps({"id": self.next, "op": op, **fields}).encode()
        self.child.stdin.write(struct.pack("<IB", len(body), 1) + body)
        self.child.stdin.flush()
        clock = threading.Timer(LIMIT_S, self.child.kill)
        clock.start()
        try:
            while True:
                size, kind = struct.unpack("<IB", self.read(5))
                data = self.read(size)
                if kind != 1:
                    continue
                reply = json.loads(data)
                if reply.get("id") == self.next and "ok" in reply:
                    if not reply["ok"]:
                        raise RuntimeError(f"{op}: {reply.get('error')}")
                    return reply.get("result", reply)
        finally:
            clock.cancel()

    def read(self, n):
        data = self.child.stdout.read(n)
        if len(data) != n:
            raise RuntimeError(f"the engine stopped, exit code {self.child.wait()}, see {self.log.name}")
        return data

    def close(self):
        self.child.stdin.close()
        code = self.child.wait(60)
        self.log.close()
        return code


def doc(*features):
    return {"parameters": {}, "features": list(features)}


def sketch(fid, *entities, plane="XY"):
    return {"id": fid, "type": "sketch", "plane": plane, "entities": list(entities)}


def extrude(fid, of, distance, operation="new", **more):
    return {"id": fid, "type": "extrude", "sketch": of, "distance": distance, "operation": operation, **more}


def parts():
    slab = [
        sketch("s1", {"type": "rectangle", "width": 40, "height": 25, "x": 7, "y": -4}),
        extrude("e1", "s1", 12),
    ]
    yield "box, cut and fillet", doc(
        *slab,
        sketch("s2", {"type": "circle", "radius": 4.5, "x": 13, "y": -6}),
        extrude("e2", "s2", 30, "cut", symmetric=True),
        {"id": "f1", "type": "fillet", "radius": 2.5, "edges": {"by": "axis", "axis": "Z"}},
    )
    corners = [(3, 2), (31, 6), (27, 24), (9, 19)]
    lines = [
        {"type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]}
        for a, b in zip(corners, corners[1:] + corners[:1])
    ]
    yield "slanted sketch extrude", doc(sketch("s1", *lines, plane="XZ"), extrude("e1", "s1", 8.25))
    yield "text", doc(
        sketch("s1", {"type": "text", "id": "t", "text": "Rib 8", "height": 10, "font": "Liberation Sans", "x": 5, "y": 3}),
        extrude("e1", "s1", 2),
    )
    yield "plugin feature", doc(
        *slab,
        sketch("s2", {"type": "circle", "radius": 3, "x": 7, "y": 6}, plane="XZ"),
        extrude("e2", "s2", 100, "cut", symmetric=True),
        {"id": "t1", "type": "teardropHole", "faces": {"kind": "face", "by": "nearest", "point": [7, -4, 9]}},
    )


def facts(engine, document):
    built = engine.ask("rebuild", document=document, tolerance=0.1, binary=False)
    errors = built.get("errors") or []
    if errors:
        raise RuntimeError(f"rebuild: {errors}")
    bodies = engine.ask("inspect", document=document)["bodies"]
    return [
        {k: b.get(k) for k in ("volume", "area", "faceCount", "edgeCount", "solidCount", "fault")}
        | {"min": b["bbox"]["min"], "max": b["bbox"]["max"]}
        for b in bodies
    ]


def import_step(engine, path):
    reply = engine.ask("import", path=path, format="step")
    feature = {"id": "im", "type": "import", "format": "step"}
    feature.update({k: v for k, v in reply.items() if k not in ("id", "ok", "type")})
    return facts(engine, doc(feature))


def run(command, repo):
    work = tempfile.mkdtemp(prefix="fundacad-check-")
    engine = Engine(command, work, os.path.join(repo, "plugins"))
    out = {}

    def note(name, job):
        try:
            out[name] = job()
        except (RuntimeError, KeyError, OSError) as e:
            out[name] = f"failed: {e!r}"

    made = dict(parts())
    for name, document in made.items():
        note(name, lambda: facts(engine, document))
    fixture = os.path.join(repo, "tests", "fixtures", "asm_multisolid.step")
    note("STEP import", lambda: import_step(engine, fixture))
    step = os.path.join(work, "out.step")

    def round_trip(name):
        engine.ask("export", document=made[name], format="step", path=step)
        return import_step(engine, step)

    note("STEP export and back", lambda: round_trip("box, cut and fillet"))
    note("STEP export and back, text", lambda: round_trip("text"))
    try:
        code = engine.close()
        out["clean exit"] = code if code == 0 else f"failed: exit code {code}"
    except (OSError, subprocess.TimeoutExpired) as e:
        engine.child.kill()
        out["clean exit"] = f"failed: {e!r}"
    return out, engine.log.name


def close(a, b):
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(close(a[k], b[k]) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(map(close, a, b))
    if isinstance(a, float) or isinstance(b, float):
        return None not in (a, b) and abs(a - b) <= 1e-6 * max(1.0, abs(a))
    return a == b


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    repo = os.path.abspath(sys.argv[1])
    (want, _), (got, log) = run(sys.argv[2], repo), run(sys.argv[3], repo)
    bad = 0
    for name, w in want.items():
        g = got[name]
        # Two engines that fail alike have built nothing.
        same = close(w, g) and w != [] and not isinstance(w, str)
        bad += not same
        print(f"{'same' if same else 'DIFFERENT'}: {name}\n  reference {json.dumps(w)}\n  tested    {json.dumps(g)}")
    print(f"{len(want) - bad} of {len(want)} the same, the tested engine's log is {log}")
    sys.exit(bad != 0)


if __name__ == "__main__":
    main()
