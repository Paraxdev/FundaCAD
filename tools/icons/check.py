"""Checks svg icons against the rules in docs/fc2/plugin-icons.md: python check.py my-plugin/icons"""

import os
import re
import sys

EDGE = 1.0
MOST = 24 * 1024
FILES = 64
_NAME = re.compile(r"[A-Za-z0-9_-]{1,64}(\.accent)?\.svg")
_NUM = re.compile(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")
_FLAG = re.compile("[01]")
_GAP = re.compile(r"[ \t\r\n]*,?[ \t\r\n]*")
_BLANK = re.compile(r"[ \t\r\n]*")
_ATTR = re.compile(r"""\s+([^\s=]+)=("[^"]*"|'[^']*')""")
_ARGS = dict(M=2, L=2, H=1, V=1, C=6, S=4, Q=4, T=2, A=7, Z=0)


def points(d):
    """The end points of an svg path. Curves in an icon stay close to their ends."""
    i = _BLANK.match(d).end()
    if d[i:i + 1] not in ("M", "m"):
        raise ValueError("a path starts with M")
    x = y = sx = sy = 0.0
    out, drawn = [], False
    while i < len(d):
        cmd, i = d[i], _BLANK.match(d, i + 1).end()
        c = cmd.upper()
        if c not in _ARGS:
            raise ValueError(f"{cmd!r} in a path")
        if c == "Z":
            x, y = sx, sy
            continue
        first = True
        while True:
            v = []
            for k in range(_ARGS[c]):
                if v or not first:
                    i = _GAP.match(d, i).end()
                m = (_FLAG if c == "A" and k in (3, 4) else _NUM).match(d, i)
                if not m:
                    raise ValueError(f"{cmd} lacks numbers")
                v.append(float(m[0]))
                i = m.end()
                if abs(v[-1]) > 1000:
                    raise ValueError("a number over 1000 in a path")
            ox, oy = (x, y) if cmd.islower() else (0.0, 0.0)
            if c == "H":
                x = ox + v[0]
            elif c == "V":
                y = oy + v[0]
            else:
                x, y = ox + v[-2], oy + v[-1]
            if c == "M" and first:
                sx, sy = x, y
            else:
                drawn = True
            out.append((x, y))
            first = False
            i = _BLANK.match(d, i).end()
            if d[i:i + 1] not in tuple("0123456789+-.,"):
                break
    if not drawn:
        raise ValueError("a path that draws nothing")
    return out


def attributes(s):
    out, i = {}, 0
    while s[i:].strip():
        m = _ATTR.match(s, i)
        if not m:
            raise ValueError(f"cannot read {s[i:].strip()[:40]}")
        if m[1] in out or "&" in m[2] or "<" in m[2]:
            raise ValueError(f"{m[1]} is not plain")
        out[m[1]], i = m[2][1:-1], m.end()
    return out


def on_root(a):
    out = []
    if a.get("xmlns") != "http://www.w3.org/2000/svg":
        out.append("xmlns is not http://www.w3.org/2000/svg")
    if a.get("viewBox") != "0 0 24 24":
        out.append("viewBox is not 0 0 24 24")
    if a.get("fill") != "currentColor":
        out.append('the svg element needs fill="currentColor"')
    if any(a.get(k, "24") != "24" for k in ("width", "height")):
        out.append("width and height are 24 or left out")
    return out + [f"{k} on the svg element" for k in a if k not in ("xmlns", "viewBox", "fill", "width", "height")]


def on_path(a):
    out = [f"{k} on a path, only fill, in one color" for k in a if k not in ("d", "fill-opacity", "fill-rule")]
    alpha = a.get("fill-opacity", "1")
    if not _NUM.fullmatch(alpha) or not 0 < float(alpha) <= 1:
        out.append("fill-opacity is not above 0 and up to 1")
    if a.get("fill-rule", "nonzero") not in ("nonzero", "evenodd"):
        out.append("fill-rule is not nonzero or evenodd")
    if "d" not in a:
        return out + ["a path without d"]
    if any(not EDGE <= c <= 24 - EDGE for p in points(a["d"]) for c in p):
        out.append(f"drawn closer than {EDGE} to the edge of the 24 grid")
    return out


def faults(svg, accented=False):
    """What the app could not draw as one of its own, in words. A base may be empty when all of it is `accented`."""
    out = [f"larger than {MOST // 1024} KB"] if len(svg.encode("utf8")) > MOST else []
    rest, depth, closed, paths = svg.lstrip("\ufeff").strip(), 0, False, 0
    try:
        while rest:
            if closed:
                raise ValueError("something after the svg element")
            if rest[0] != "<":
                raise ValueError("text between the elements")
            tag, end, rest = rest[1:].partition(">")
            rest = rest.lstrip()
            if not end:
                raise ValueError("an element is not closed")
            single = tag.endswith("/")
            if depth == 1 and tag == "/svg":
                depth, closed = 0, True
            elif depth == 2 and tag == "/path":
                depth = 1
            elif depth == 0:
                if not tag.startswith("svg"):
                    raise ValueError("the root is not an svg element, nothing may stand before it")
                out += on_root(attributes(tag.removesuffix("/")[3:]))
                depth, closed = 1, single
            elif depth == 1:
                if not tag.startswith("path"):
                    raise ValueError(f"{(tag.split() or [''])[0]} is not a path, outline it")
                out += on_path(attributes(tag.removesuffix("/")[4:]))
                paths += 1
                depth = 1 if single else 2
            else:
                raise ValueError("an element inside a path")
        if not closed:
            raise ValueError("the svg element is not closed")
    except ValueError as why:
        return out + [str(why)]
    return out if paths or accented else out + ["nothing drawn"]


def main(folder):
    bad = files = 0
    for at, _, names in sorted(os.walk(folder)):
        for name in sorted(n for n in names if n.endswith(".svg")):
            path = os.path.join(at, name)
            files += 1
            with open(path, "rb") as f:
                try:
                    why = faults(f.read().decode("utf8"), os.path.exists(path[:-4] + ".accent.svg"))
                except UnicodeDecodeError:
                    why = ["not UTF-8 text"]
            if not _NAME.fullmatch(name):
                why.append("the name is not up to 64 letters, digits, - and _")
            if os.path.normpath(at) != os.path.normpath(folder):
                why.append("in a subfolder, where the app does not look")
            if name.endswith(".accent.svg") and not os.path.exists(path[:-len(".accent.svg")] + ".svg"):
                why.append("an accent layer without its base")
            bad += len(why)
            for w in why:
                print(f"{os.path.relpath(path, folder)}: {w}")
    if files > FILES:
        bad += 1
        print(f"more than {FILES} files")
    print(f"{files} files, {bad} faults")
    return 1 if bad or not files else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1]))
