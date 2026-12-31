"""Writes the app icons, and optionally a contact sheet. See README.md."""

import argparse
import os
import runpy
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import arrange  # noqa: E402
import check  # noqa: E402
import features  # noqa: E402
import glyphs  # noqa: E402
import parts  # noqa: E402
import solids  # noqa: E402
import views  # noqa: E402

OUT = os.path.normpath(os.path.join(HERE, "..", "..", "crates", "fundacad-app", "assets", "icons"))
THEMES = (("Dark", "#1b1826", "#c4bcd0", "#4bf9bc"), ("Light", "#f4f2f7", "#1b1826", "#4a4fb5"))


def icons(only=None, script=None):
    if script:
        defs = runpy.run_path(script)["build"]()
    else:
        defs = {f"app/{k}": v for k, v in glyphs.build().items()}
        for module in (solids, features, parts, arrange, views):
            twice = defs.keys() & (more := module.build()).keys()
            if twice:
                sys.exit(f"{module.__name__}.py draws again: {', '.join(sorted(twice))}")
            defs.update(more)
    out, failed = {}, []
    for name in sorted(defs):
        if only and name not in only and name.removeprefix("app/") not in only:
            continue
        try:
            out[name] = defs[name].render()
        except Exception as e:
            failed.append(f"{name}: {e!r}")
    return out, failed


def write(rendered, folder, prune=True):
    for name, (base, accent) in rendered.items():
        os.makedirs(os.path.dirname(os.path.join(folder, name)), exist_ok=True)
        with open(os.path.join(folder, name + ".svg"), "w", encoding="utf8", newline="\n") as f:
            f.write(base)
        ap = os.path.join(folder, name + ".accent.svg")
        if accent:
            with open(ap, "w", encoding="utf8", newline="\n") as f:
                f.write(accent)
        elif os.path.exists(ap):
            os.remove(ap)
    if prune:
        for d in sorted({os.path.dirname(n) for n in rendered}):
            for f in os.listdir(os.path.join(folder, d)):
                stem = f[:-len(".accent.svg")] if f.endswith(".accent.svg") else f[:-4]
                if f.endswith(".svg") and f"{d}/{stem}".lstrip("/") not in rendered:
                    print("not generated, left alone:", f"{d}/{f}".lstrip("/"))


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
    html = f"""<!doctype html><html><head><meta charset="utf-8"><title>App icons</title><style>
body{{margin:0;font:9px/1.2 system-ui,sans-serif}} section{{padding:10px 12px}} h2{{font-size:12px;margin:0 0 6px;font-weight:600}}
table{{border-collapse:collapse}} td{{width:72px;padding:6px 2px;text-align:center;vertical-align:top}}
.i{{display:inline-block;position:relative}} .n{{opacity:.55;margin-top:3px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;width:72px}}
</style></head><body>{''.join(parts)}</body></html>"""
    with open(path, "w", encoding="utf8") as f:
        f.write(html)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default=OUT, help="folder to write the svgs to, the app's icon folder by default")
    ap.add_argument("--sheet", help="also write a contact sheet html to this path")
    ap.add_argument("--script", help="a python file whose build() returns {name: Scene}, for a plugin's own icons")
    ap.add_argument("names", nargs="*", help="only these icons")
    a = ap.parse_args()
    if a.script and a.out == OUT:
        ap.error("--script needs --out, the plugin's icons folder")
    rendered, failed = icons(set(a.names) or None, a.script)
    write(rendered, a.out, prune=not a.names)
    if a.sheet:
        sheet(rendered, a.sheet)
    print(f"{len(rendered)} icons, {sum(1 for b, x in rendered.values() if x)} with an accent layer")
    bad = [f"failed: {why}" for why in failed]
    bad += [f"{n}: {why}" for n, (b, x) in rendered.items() for svg in (b, x) if svg for why in check.faults(svg, svg is b and bool(x))]
    if bad:
        sys.exit("\n".join(bad))


if __name__ == "__main__":
    main()
