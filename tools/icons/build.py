"""Writes the forge icons, and optionally a contact sheet. See README.md."""

import argparse
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import glyphs  # noqa: E402
import solids  # noqa: E402

FORGE = os.path.normpath(os.path.join(HERE, "..", "..", "crates", "fundacad-app", "assets", "icons", "forge"))
THEMES = (("Dark", "#1b1826", "#c4bcd0", "#4bf9bc"), ("Light", "#f4f2f7", "#1b1826", "#4a4fb5"))


def icons(only=None):
    defs = {}
    defs.update(glyphs.build())
    defs.update(solids.build())
    out = {}
    for name in sorted(defs):
        if only and name not in only:
            continue
        try:
            out[name] = defs[name].render()
        except Exception as e:
            print("failed:", name, repr(e))
    return out


def write(rendered, folder, prune=True):
    os.makedirs(folder, exist_ok=True)
    for name, (base, accent) in rendered.items():
        with open(os.path.join(folder, name + ".svg"), "w", encoding="utf8", newline="\n") as f:
            f.write(base)
        ap = os.path.join(folder, name + ".accent.svg")
        if accent:
            with open(ap, "w", encoding="utf8", newline="\n") as f:
                f.write(accent)
        elif os.path.exists(ap):
            os.remove(ap)
    if prune:
        names = set(rendered)
        for f in os.listdir(folder):
            stem = f[:-len(".accent.svg")] if f.endswith(".accent.svg") else f[:-4]
            if f.endswith(".svg") and stem not in names:
                print("not generated, left alone:", f)


def sheet(rendered, path, sizes=(20, 40), cols=18):
    def cell(base, accent, size, ink, acc):
        layer = lambda s, c: s.replace("<svg ", f'<svg style="position:absolute;inset:0;width:{size}px;height:{size}px;color:{c}" ', 1)
        inner = layer(base, ink) + (layer(accent, acc) if accent else "")
        return f'<span class="i" style="width:{size}px;height:{size}px">{inner}</span>'

    names = list(rendered)
    parts = []
    for label, bg, ink, acc in THEMES:
        for size in sizes:
            rows = []
            for k in range(0, len(names), cols):
                row = "".join(f'<td>{cell(*rendered[n], size, ink, acc)}<div class="n">{n}</div></td>' for n in names[k:k + cols])
                rows.append(f"<tr>{row}</tr>")
            parts.append(f'<section style="background:{bg};color:{ink}"><h2>{label}, {size}px</h2><table>{"".join(rows)}</table></section>')
    html = f"""<!doctype html><html><head><meta charset="utf-8"><title>Forge icons</title><style>
body{{margin:0;font:9px/1.2 system-ui,sans-serif}} section{{padding:10px 12px}} h2{{font-size:12px;margin:0 0 6px;font-weight:600}}
table{{border-collapse:collapse}} td{{width:72px;padding:6px 2px;text-align:center;vertical-align:top}}
.i{{display:inline-block;position:relative}} .n{{opacity:.55;margin-top:3px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;width:72px}}
</style></head><body>{''.join(parts)}</body></html>"""
    with open(path, "w", encoding="utf8") as f:
        f.write(html)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default=FORGE, help="folder to write the svgs to, the app's forge pack by default")
    ap.add_argument("--sheet", help="also write a contact sheet html to this path")
    ap.add_argument("names", nargs="*", help="only these icons")
    a = ap.parse_args()
    rendered = icons(set(a.names) or None)
    write(rendered, a.out, prune=not a.names)
    if a.sheet:
        sheet(rendered, a.sheet)
    print(f"{len(rendered)} icons, {sum(1 for b, x in rendered.values() if x)} with an accent layer")


if __name__ == "__main__":
    main()
