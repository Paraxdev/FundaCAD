"""Checks svg icons against the rules in docs/fc2/plugin-icons.md: python check.py my-plugin/icons"""

import os
import re
import sys
import xml.etree.ElementTree as ET

NS = "{http://www.w3.org/2000/svg}"
ROOT = {"viewBox", "fill", "width", "height"}
PATH = {"d", "fill-opacity", "fill-rule"}
EDGE = 1.0
MOST = 24 * 1024
_TOK = re.compile(r"[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?")
_ARGS = dict(M=2, L=2, H=1, V=1, C=6, S=4, Q=4, T=2, A=7)


def points(d):
    """The end points of an svg path. Curves in an icon stay close to their ends."""
    tok, i, cmd = _TOK.findall(d), 0, None
    x = y = sx = sy = 0.0
    out = []
    while i < len(tok):
        if tok[i].isalpha():
            cmd, i = tok[i], i + 1
        if cmd is None:
            raise ValueError("a path starts with M")
        c = cmd.upper()
        if c == "Z":
            x, y, cmd = sx, sy, None if i < len(tok) and not tok[i].isalpha() else cmd
            continue
        if c not in _ARGS:
            raise ValueError(f"unknown path command {cmd}")
        v = [float(t) for t in tok[i:i + _ARGS[c]]]
        if len(v) < _ARGS[c]:
            raise ValueError("a path command lacks numbers")
        i += len(v)
        ox, oy = (x, y) if cmd.islower() else (0.0, 0.0)
        if c == "H":
            x = ox + v[0]
        elif c == "V":
            y = oy + v[0]
        else:
            x, y = ox + v[-2], oy + v[-1]
        if c == "M":
            sx, sy, cmd = x, y, "l" if cmd == "m" else "L"
        out.append((x, y))
    return out


def faults(svg, accented=False):
    """What the app could not draw as one of its own, in words. A base may be empty when all of it is `accented`."""
    out = []
    if len(svg.encode("utf8")) > MOST:
        out.append(f"larger than {MOST // 1024} KB")
    if "<!" in svg or "<?" in svg.lstrip()[5:]:
        return out + ["a doctype, comment or entity, leave only the svg element"]
    try:
        root = ET.fromstring(svg)
    except ET.ParseError as e:
        return out + [f"not readable: {e}"]
    if root.tag != NS + "svg":
        return out + ["the root is not an svg element with xmlns http://www.w3.org/2000/svg"]
    if root.get("viewBox") != "0 0 24 24":
        out.append("viewBox is not 0 0 24 24")
    if root.get("fill") != "currentColor":
        out.append("the svg element needs fill=\"currentColor\"")
    out += [f"{a} on the svg element" for a in root.attrib if a not in ROOT]
    if not len(root) and not accented:
        out.append("nothing drawn")
    for e in root:
        if e.tag != NS + "path":
            out.append(f"{e.tag.removeprefix(NS)} is not a path, outline it")
            continue
        out += [f"{a} on a path, only fill, in one color" for a in e.attrib if a not in PATH]
        try:
            alpha = float(e.get("fill-opacity", 1))
            ends = points(e.get("d", ""))
        except ValueError as why:
            out.append(str(why))
            continue
        if not 0 < alpha <= 1:
            out.append("fill-opacity is not above 0 and up to 1")
        if any(not EDGE <= c <= 24 - EDGE for p in ends for c in p):
            out.append(f"drawn closer than {EDGE} to the edge of the 24 grid")
    return out


def main(folder):
    bad = files = 0
    for at, _, names in sorted(os.walk(folder)):
        for name in sorted(n for n in names if n.endswith(".svg")):
            path = os.path.join(at, name)
            files += 1
            with open(path, encoding="utf8") as f:
                why = faults(f.read(), os.path.exists(path[:-4] + ".accent.svg"))
            if name.endswith(".accent.svg") and not os.path.exists(path[:-len(".accent.svg")] + ".svg"):
                why.append("an accent layer without its base")
            bad += len(why)
            for w in why:
                print(f"{os.path.relpath(path, folder)}: {w}")
    print(f"{files} files, {bad} faults")
    return 1 if bad or not files else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1]))
