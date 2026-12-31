"""Flat icons: interface glyphs in one weight, and sketch, constraint and dimension tools with an accent part."""

import math
import random

from shapely import affinity
from shapely.geometry import LineString, Point, Polygon
from shapely.geometry import box as rect
from shapely.ops import substring, unary_union

from engine import W, Scene, arrow2d, circle, dot, fill, over, stroke, subpaths


def rr(x, y, w, h, r):
    return (f"M{x + r} {y}H{x + w - r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x + w - r} {y + h}"
            f"H{x + r}A{r} {r} 0 0 1 {x} {y + h - r}V{y + r}A{r} {r} 0 0 1 {x + r} {y}Z")


def dash(d, on=2.0, off=1.8, w=W):
    out = []
    for pts, closed in subpaths(d):
        line = LineString(pts + [pts[0]] if closed else pts)
        t = 0.0
        while t < line.length:
            seg = substring(line, t, min(t + on, line.length))
            out.append(seg.buffer(w / 2, quad_segs=6, cap_style="round"))
            t += on + off
    return unary_union(out)


def ui(*geoms):
    s = Scene(flat=True)
    s.geom(unary_union(list(geoms)))
    return s


def tool(base=(), acc=(), points=()):
    """points sit on top of the accent entity and clear a gap around themselves."""
    s = Scene(flat=True)
    if base:
        s.geom(unary_union(list(base)), gap=False)
    if acc:
        s.geom(unary_union(list(acc)), accent=True)
    if points:
        s.geom(unary_union(list(points)))
    return s


def polyline(*pts):
    return "M" + "L".join(f"{x} {y}" for x, y in pts)


def ngon(cx, cy, r, n, a0=-90):
    pts = [(cx + r * math.cos(math.radians(a0 + 360 * i / n)), cy + r * math.sin(math.radians(a0 + 360 * i / n)))
           for i in range(n)]
    return polyline(*pts) + "Z", pts


def gear():
    from shapely.geometry import Point, Polygon
    from shapely import affinity
    body = Point(12, 12).buffer(6.6, quad_segs=24)
    tooth = Polygon([(10.4, 2.8), (13.6, 2.8), (14.3, 7), (9.7, 7)])
    teeth = [affinity.rotate(tooth, 45 * i, origin=(12, 12)) for i in range(8)]
    g = unary_union([body] + teeth).buffer(0.5).buffer(-0.5)
    edge = g.exterior.buffer(W / 2, quad_segs=6, join_style="round")
    return unary_union([edge, circle(12, 12, 3)])


def double_arrow(a, b, head=3.0, w=W):
    m = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
    return unary_union([arrow2d(m, a, w, head), arrow2d(m, b, w, head)])


def round_arrow(cx, cy, r, a0, a1, w=W, head=4.6):
    """An arc in degrees with a filled head on its end, turned to sit on the circle."""
    at = lambda q, a: (cx + q * math.cos(math.radians(a)), cy + q * math.sin(math.radians(a)))
    side = 1 if a1 > a0 else -1
    span = math.degrees(head / r)
    neck = a1 - side * span
    line = LineString([at(r, a0 + (neck + side * span * 0.3 - a0) * i / 48) for i in range(49)])
    tip = Polygon([at(r, a1), at(r - head * 0.58, neck), at(r + head * 0.58, neck)])
    return unary_union([line.buffer(w / 2, quad_segs=8), tip.buffer(0.3, quad_segs=4)])


LETTERS = {"A": (6.4, "M0 9L3.2 0L6.4 9M1.1 6H5.3"), "B": (5.4, "M0 0V9H3A2.4 2.4 0 0 0 3 4.2H0M0 0H2.6A2.1 2.1 0 0 1 2.6 4.2"),
           "C": (6.0, "M6 1.6A3.6 4.5 0 1 0 6 7.4"), "G": (6.2, "M6 1.7A3.6 4.5 0 1 0 6.2 6.6V4.9H3.9"),
           "1": (2.2, "M0 1.8L2.2 0V9"), "2": (4.8, "M0 2.2A2.4 2.3 0 0 1 4.8 2.4C4.8 4.6 1.4 6.4 0 9H4.8"),
           "3": (4.6, "M0.2 1.4A2.3 2.2 0 1 1 2.2 4.2A2.4 2.4 0 1 1 0 7.4")}


def text(word, x, y, size=1.0, w=1.5, space=2.4):
    """Letters drawn as strokes, their top left at (x, y)."""
    out = []
    for c in word:
        width, d = LETTERS[c]
        for pts, closed in subpaths(d):
            line = LineString([(x + px * size, y + py * size) for px, py in pts])
            out.append(line.buffer(w / 2, quad_segs=8, join_style="round"))
        x += (width + space) * size
    return unary_union(out)


def scratch(x0, y0, x1, y1, w, bow=0.0):
    """A line that swells and runs out to nothing, like a cut in a surface."""
    dx, dy = x1 - x0, y1 - y0
    L = math.hypot(dx, dy)
    nx, ny = -dy / L, dx / L
    mid = lambda t: (x0 + dx * t + nx * bow * math.sin(math.pi * t), y0 + dy * t + ny * bow * math.sin(math.pi * t))
    half = lambda t: w / 2 * math.sin(math.pi * t ** 0.7) ** 0.6 if 0 < t < 1 else 0.05
    ts = [i / 24 for i in range(25)]
    side = lambda k: [(mid(t)[0] + k * nx * half(t), mid(t)[1] + k * ny * half(t)) for t in ts]
    return Polygon(side(1) + side(-1)[::-1]).buffer(0)


def shaded(*layers):
    """(geometry, opacity) pairs, without gaps between them."""
    s = Scene(flat=True)
    for g, alpha in layers:
        s.geom(g, alpha=alpha, gap=False)
    return s


def fade():
    n, frame = 22, fill(rr(3, 5.5, 18, 13, 2))
    s, low = Scene(flat=True), 0.0
    # Every step lies over the ones before it, so no seam shows between them.
    for i in range(n):
        a = (i + 1) / n
        s.geom(frame.intersection(rect(3 + 18 * i / n, 0, 24, 24)), alpha=over(low, a), gap=False)
        low = a
    return s


def hue_ring():
    n, ring = 24, circle(12, 12, 7.2, 4.2)
    s, low = Scene(flat=True), 0.0
    knob = dot(12 + 7.2 * math.cos(math.radians(-45)), 12 + 7.2 * math.sin(math.radians(-45)), 2.6)
    for i in range(n):
        a = 0.12 + 0.88 * (i + 1) / n
        wedge = Polygon([(12, 12)] + [(12 + 20 * math.cos(t), 12 + 20 * math.sin(t))
                                      for t in (math.radians(-45 + 360 * (i + (n - i) * k / 48) / n) for k in range(49))])
        s.geom(ring.intersection(wedge.buffer(0)), alpha=over(low, a), gap=False)
        low = a
    return s.geom(knob).geom(dot(12, 12, 2.2), gap=False)


def noise():
    levels, n, c = (0.0, 0.2, 0.45, 0.7, 1.0), 8, 2.2
    rnd = random.Random(4)
    picks = [rnd.choice(levels) for _ in range(n * n)]
    s = Scene(flat=True)
    for level in levels[1:]:
        cells = [rect(12 + (i % n - n / 2) * c, 12 + (i // n - n / 2) * c, 12 + (i % n - n / 2 + 1) * c, 12 + (i // n - n / 2 + 1) * c)
                 for i, pick in enumerate(picks) if pick == level]
        s.geom(unary_union(cells), alpha=level, gap=False)
    return s


def grain():
    """The face of a plank, its grain running along it and around a knot."""
    face = fill(rr(2.8, 4.8, 18.4, 14.4, 1.8))
    lines = [affinity.scale(Point(14.4, 12).buffer(1, quad_segs=16), 1.9, 1.1)]
    for off in (1, 2, 3):
        for side in (1, -1):
            pts = []
            for i in range(61):
                x = 2 + 20 * i / 60
                swell = 2.3 * math.exp(-((x - 14.4) / (2.6 + off * 0.7)) ** 2) * (1.05 - 0.27 * off)
                pts.append((x, 12 + side * (off * 2.05 - 1.0 + swell) + 0.25 * math.sin(x * 0.7)))
            lines.append(LineString(pts).buffer(0.55))
    marks = unary_union(lines).intersection(face.buffer(-1.2))
    return shaded((face.difference(face.buffer(-1.4)), 1.0), (marks, 1.0))


def tiles():
    """A floor of small hexagons in a frame."""
    frame, r = fill(rr(3, 3, 18, 18, 2.6)), 3.75
    cells = []
    for i in range(-3, 4):
        for j in range(-3, 4):
            cx, cy = 12 + math.sqrt(3) * r * (i + (j % 2) / 2), 12 + 1.5 * r * j
            cells.append(Polygon(ngon(cx, cy, r, 6)[1]).buffer(-0.6))
    return shaded((unary_union(cells).intersection(frame), 1.0),)


def occlusion():
    """A ball in front of a sheet, with the part of the sheet it hides drawn faint."""
    sheet, ball = stroke(rr(3.4, 3.4, 12, 12, 1.4)), dot(14.2, 14.2, 6.4)
    rim = circle(14.2, 14.2, 5.6)
    return shaded((sheet.difference(ball.buffer(0.7)), 1.0), (rim, 1.0), (sheet.intersection(ball.buffer(-2.3)), 0.35))


def scissors(cx, cy, turn=0.0, size=1.0, w=1.5):
    """Open scissors with the point of the cut at (cx, cy), the blades up."""
    parts = []
    for k in (1, -1):
        parts += [stroke(f"M{-2.6 * k} -7.2L{2.0 * k} 3.4", w), circle(3.0 * k, 5.8, 2.1, w)]
    g = affinity.rotate(affinity.scale(unary_union(parts), size, size, origin=(0, 0)), turn, origin=(0, 0))
    return affinity.translate(g, cx, cy)


def broken_chain():
    """Three links in a row, the middle one snapped."""
    link = lambda x: stroke(rr(x, 8.6, 7.4, 6.8, 3.4), 1.6)
    ends = unary_union([link(1.9), link(14.7)])
    middle = stroke("M7 12H10.2M13.8 12H17", 1.7)
    sparks = stroke("M12 3.6V6.2M8.6 4.4L9.6 6.4M15.4 4.4L14.4 6.4M12 20.4V17.8M8.6 19.6L9.6 17.6M15.4 19.6L14.4 17.6", 1.3)
    return ui(ends.difference(middle.buffer(0.7)), middle, sparks)


def tangent():
    """The line rests on the circle, stroke on stroke."""
    a, r, cx, cy = math.radians(-105), 6.2, 11.6, 14.2
    tx, ty = cx + r * math.cos(a), cy + r * math.sin(a)
    ux, uy = -math.sin(a), math.cos(a)
    d = lambda k: (tx + ux * k, ty + uy * k)
    s = Scene(flat=True).geom(circle(cx, cy, r))
    return s.geom(LineString([d(-8.2), d(8.8)]).buffer(W / 2), accent=True, gap=False)


def curvature():
    """A curve with its curvature comb: teeth at right angles, longest where it bends most."""
    at = lambda t: (3.2 + 17.6 * t, 19.6 - 7.4 * math.sin(math.pi * t) ** 1.25)
    n, pts, tops = 60, [at(i / 60) for i in range(61)], []
    for i, (x, y) in enumerate(pts):
        (x0, y0), (x1, y1) = pts[max(i - 1, 0)], pts[min(i + 1, n)]
        L = math.hypot(x1 - x0, y1 - y0)
        k = 1.6 + 6.0 * math.sin(math.pi * i / n) ** 2.4
        tops.append((x + (y1 - y0) / L * k, y - (x1 - x0) / L * k))
    comb = [LineString([pts[i], tops[i]]).buffer(0.5) for i in range(6, 55, 8)]
    return tool(acc=[LineString(tops[5:56]).buffer(0.6)] + comb, points=[LineString(pts).buffer(0.9)])


def build():
    I = {}
    # interface glyphs
    I["caretDown"] = ui(stroke("M6 9.5l6 6 6-6"))
    I["caretRight"] = ui(stroke("M9.5 6l6 6-6 6"))
    I["check"] = ui(stroke("M4.5 12.5l4.8 4.8L19.5 7"))
    I["close"] = ui(stroke("M6.5 6.5l11 11M17.5 6.5l-11 11"))
    I["plus"] = ui(circle(12, 12, 8.5), stroke("M8 12h8M12 8v8"))
    I["minus"] = ui(circle(12, 12, 8.5), stroke("M8 12h8"))
    I["more"] = ui(dot(6, 12, 1.6), dot(12, 12, 1.6), dot(18, 12, 1.6))
    I["dot"] = ui(dot(12, 12, 4))
    eye = "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"
    I["visible"] = ui(stroke(eye), circle(12, 12, 2.9))
    slash = stroke("M4 4l16 16")
    I["hidden"] = ui(unary_union([stroke(eye), circle(12, 12, 2.9)]).difference(stroke("M4 4l16 16", 4.2)), slash)
    I["refLocked"] = ui(stroke(rr(5.5, 11, 13, 9, 1.5)), stroke("M8.5 11V8a3.5 3.5 0 0 1 7 0v3"))
    I["refUnlocked"] = ui(stroke(rr(5.5, 11, 13, 9, 1.5)), stroke("M8.5 11V8a3.5 3.5 0 0 1 6.8-1.2"))
    I["play"] = ui(stroke("M7.5 5.2v13.6L18.5 12z"))
    I["pause"] = ui(fill(rr(6.5, 5, 3.6, 14, 1)), fill(rr(13.9, 5, 3.6, 14, 1)))
    I["skipEnd"] = ui(stroke("M6 5.5v13L15.5 12z"), stroke("M18.5 5.5v13"))
    I["skipStart"] = ui(stroke("M18 5.5v13L8.5 12z"), stroke("M5.5 5.5v13"))
    I["stepBack"] = ui(stroke("M15.5 5.5v13L6.5 12z"))
    I["stepForward"] = ui(stroke("M8.5 5.5v13l9-6.5z"))
    I["undo"] = ui(stroke("M4.5 9h9.5a5.5 5.5 0 0 1 0 11h-6"), stroke("M8.5 5L4.5 9l4 4"))
    I["redo"] = ui(stroke("M19.5 9H10a5.5 5.5 0 0 0 0 11h6"), stroke("M15.5 5l4 4-4 4"))
    I["search"] = ui(circle(10.5, 10.5, 6), stroke("M15 15l5 5"))
    I["settings"] = ui(gear())
    I["home"] = ui(stroke("M3.5 11L12 4l8.5 7"), stroke("M5.5 9.5V20h4.5v-6h4v6h4.5V9.5"))
    I["open"] = ui(stroke("M3 6.5h6l2 2.5h10v10H3z"))
    I["element"] = ui(stroke("M3 7.5A1.5 1.5 0 0 1 4.5 6h4L11 8.5h8.5A1.5 1.5 0 0 1 21 10v7.5A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z"))
    I["save"] = ui(stroke("M5 4h11l3 3v13H5z"), stroke("M8.5 4v4.5h6V4"), stroke("M8.5 20v-5.5h7V20"))
    I["import"] = ui(stroke("M12 3.5v10.5M8 10l4 4 4-4"), stroke("M4 16v3.5h16V16"))
    I["export"] = ui(stroke("M5 12v7.5h14V12"), stroke("M12 15V4M8.5 7.5L12 4l3.5 3.5"))
    I["history"] = ui(round_arrow(12, 12, 8, 150, -168), stroke("M12 7.6V12l3 1.9"))
    I["computeAll"] = ui(round_arrow(12, 12, 7.8, 195, 350), round_arrow(12, 12, 7.8, 15, 170))
    I["versions"] = ui(circle(6, 4.8, 2.1), circle(6, 19.2, 2.1), circle(18, 6.6, 2.1), stroke("M6 6.9V17.1M18 8.7C18 14.2 6.6 11 6 17.1"))
    I["sync"] = ui(stroke("M8 4v16M5 7l3-3 3 3"), stroke("M16 20V4M13 17l3 3 3-3"))
    I["link"] = ui(stroke("M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1"), stroke("M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"))
    I["trash"] = ui(stroke("M4.5 7h15M9 7l.8-3h4.4L15 7M6.5 7l.9 13h9.2l.9-13M10.2 11v5M13.8 11v5"))
    I["copy"] = ui(stroke(rr(9, 9, 11, 11, 1.5)), stroke("M5 15V5.5A1.5 1.5 0 0 1 6.5 4H15"))
    I["code"] = ui(stroke("M8 6.5L2.8 12L8 17.5M16 6.5L21.2 12L16 17.5M13.8 4.5L10.2 19.5"))
    I["error"] = ui(fill("M12 2.5a9.5 9.5 0 1 0 0 19a9.5 9.5 0 1 0 0-19zM10.9 6.5h2.2l-.3 8h-1.6zM12 15.9a1.3 1.3 0 1 0 0 2.6a1.3 1.3 0 1 0 0-2.6z"))
    I["warning"] = ui(stroke("M12 3.5L21.5 20H2.5z"), stroke("M12 9.5v4.5"), dot(12, 17, 1.15))
    I["bug"] = ui(stroke(rr(8.2, 8.4, 7.6, 11.4, 3.8), 1.4), stroke("M9.4 8.6a2.7 2.7 0 0 1 5.2 0M12 12v7.6", 1.4),
                  stroke("M8.2 12.4L5 10.8M15.8 12.4L19 10.8M8.2 15H4.2M15.8 15H19.8M8.6 17.6L5.4 20M15.4 17.6L18.6 20", 1.4),
                  stroke("M10 6.2L8.4 3.8M14 6.2L15.6 3.8", 1.4))
    I["camera"] = ui(stroke("M3.5 8.5h3.2l1.5-2.2h7.6l1.5 2.2h3.2v10H3.5z"), circle(12, 13, 3.5))
    I["commit"] = ui(dot(12, 12, 3.7), stroke("M2.8 12h3.6M17.6 12H21.2"))
    I["pen"] = ui(stroke("M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4 12.5-12.5z"), stroke("M14.5 5.5l4 4"))
    I["properties"] = ui(stroke(rr(4.5, 3.5, 15, 17, 1.5)), stroke("M8 8h8M8 12h8M8 16h5"))
    I["parameters"] = ui(stroke("M4 7h3M11 7h9M4 12h9M17 12h3M4 17h1M9 17h11"), circle(9, 7, 2), circle(15, 12, 2), circle(7, 17, 2))
    I["items"] = ui(stroke("M12 3.5l8.5 4.5-8.5 4.5L3.5 8z"), stroke("M3.5 12l8.5 4.5 8.5-4.5"), stroke("M3.5 16l8.5 4.5 8.5-4.5"))
    I["palette"] = ui(stroke(rr(4, 4, 16, 16, 2)), stroke("M4 9.5h16"), dot(8, 14.5, 1.4), dot(12, 14.5, 1.4), dot(16, 14.5, 1.4))
    I["dice"] = ui(stroke(rr(4, 4, 16, 16, 3)), dot(9, 9, 1.5), dot(15, 15, 1.5), dot(12, 12, 1.5))
    I["refImage"] = ui(stroke(rr(3.5, 5, 17, 14, 1.5)), circle(9, 10, 1.6), stroke("M4 17.5l5-4.5 3.5 3 3-2.5 4.5 4"))
    I["insertDocument"] = ui(stroke("M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"), stroke("M14 3v5h5"), stroke("M12 11v6M9 14h6"))
    I["select-all"] = ui(dash(rr(3, 3, 18, 18, 2), 2.6, 2.2), stroke("M12 7.6l4.2 2.4v4.8L12 17.2l-4.2-2.4V10z"))
    I["text"] = tool(acc=[stroke("M5 5.2H19M12 5.2V19.4", 2.9), stroke("M5 5.2V8.4M19 5.2V8.4M9 19.4H15", 2.3)])
    I["light"] = ui(stroke("M9.4 16.6C9.4 14.4 7 13.4 7 10.4a5 5 0 0 1 10 0C17 13.4 14.6 14.4 14.6 16.6Z", 1.5),
                    stroke("M9.8 19h4.4M10.8 21.2h2.4", 1.5), stroke("M12 1.9V2.8M3.6 6L4.4 6.5M20.4 6L19.6 6.5", 1.5))
    I["lightArea"] = ui(stroke(rr(4, 4, 16, 6, 1.4)), stroke("M8 14l-1 6M12 14v6M16 14l1 6"))
    rays = "".join(f"M{12 + 6 * math.cos(a):.2f} {12 + 6 * math.sin(a):.2f}L{12 + 9 * math.cos(a):.2f} {12 + 9 * math.sin(a):.2f}"
                   for a in (math.pi / 4 * i for i in range(8)))
    sun = "".join(f"M{12 + 7.3 * math.cos(a):.2f} {12 + 7.3 * math.sin(a):.2f}L{12 + 9.4 * math.cos(a):.2f} {12 + 9.4 * math.sin(a):.2f}"
                  for a in (math.pi / 4 * i for i in range(8)))
    I["lightPoint"] = ui(circle(12, 12, 3.2), stroke(rays))
    I["lightSun"] = ui(dot(12, 12, 4.1), stroke(sun))
    I["lightSpot"] = ui(fill(rr(9.4, 2.4, 5.2, 3, 1)), fill("M9 6.4H15L16.8 10.4H7.2Z").buffer(0.4),
                        stroke("M7 13.8L3.6 20.6M12 13.8V20.6M17 13.8L20.4 20.6"))
    I["faceCenter"] = ui(stroke(rr(3.2, 3.2, 17.6, 17.6, 1.8), 1.2), stroke("M12 5.8v2.4M12 15.8v2.4M5.8 12h2.4M15.8 12h2.4", 1.5), dot(12, 12, 1.7))
    I["view-fit"] = ui(stroke("M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3"),
                       stroke("M12 7.5l4 2.25v4.5L12 16.5l-4-2.25v-4.5z"))
    I["view-reset"] = ui(round_arrow(12, 12, 8, 150, -168), dot(12, 12, 2))
    I["depth"] = ui(stroke("M4 5h16"), stroke("M12 8v11"), stroke("M8.5 15.5L12 19l3.5-3.5"))
    I["boltCircle"] = tool([circle(12, 12, 8.3, 1.1)], [dot(12 + 8.3 * math.cos(a), 12 + 8.3 * math.sin(a), 2.0)
                                                       for a in (math.pi / 3 * i - math.pi / 2 for i in range(6))])
    I["gridHoles"] = ui(*[dot(6 + 6 * i, 6 + 6 * j, 2.1) for i in range(3) for j in range(3)])
    I["hexHoles"] = ui(*[dot(x, y, 2.1) for x, y in ((12, 5.5), (6.4, 8.75), (17.6, 8.75), (12, 12), (6.4, 15.25), (17.6, 15.25), (12, 18.5))])
    hexes = []
    for cx, cy in ((12, 7.2), (7.8, 14.5), (16.2, 14.5)):
        d, _ = ngon(cx, cy, 4.6, 6, -90)
        hexes.append(stroke(d))
    I["honeycomb"] = ui(*hexes)
    # node editor glyphs
    I["node-brushed"] = ui(stroke("M4 7h16M4 10.5h13M4 14h16M4 17.5h11"))
    I["node-colorramp"] = ui(stroke(rr(4, 6, 16, 12, 2)), stroke("M9.3 6v12M14.7 6v12"))
    I["node-fresnel"] = ui(circle(12, 12, 8), fill("M12 4a8 8 0 0 0 0 16z"))
    I["node-rgb"] = ui(stroke("M12 3.5c3.2 3.9 5.6 6.9 5.6 10.1a5.6 5.6 0 0 1-11.2 0C6.4 10.4 8.8 7.4 12 3.5zM9.2 14a2.9 2.9 0 0 0 2.8 2.8"))
    I["node-value"] = ui(stroke("M3.5 12h4M13.5 12h7"), circle(10.5, 12, 3))
    I["node-math"] = ui(stroke("M12 5v8M8 9h8M8 18h8"))
    I["node-mix"] = ui(circle(9, 12, 5.5), circle(15, 12, 5.5))
    I["node-layer"] = ui(stroke("M12 3.6L20.5 8 12 12.4 3.5 8z"), stroke("M3.5 12L12 16.4 20.5 12"), stroke("M3.5 16L12 20.4 20.5 16"))
    I["node-noise"] = ui(stroke("M4 8c2.7-2 5.3 2 8 0s5.3-2 8 0M4 12c2.7-2 5.3 2 8 0s5.3-2 8 0M4 16c2.7-2 5.3 2 8 0s5.3-2 8 0"))
    I["node-position"] = ui(stroke("M12 3.5v17M3.5 12h17"), circle(12, 12, 4.5))
    I["unlink"] = broken_chain()
    I["node-bump"] = ui(stroke("M2.8 15.6H6C9.6 15.6 9.4 9.4 12 9.4s2.4 6.2 6 6.2h3.2"))
    I["node-displacement"] = ui(stroke("M3 19.5h18"), stroke("M3 14.5h4c3 0 2.4-4.5 5-4.5s2 4.5 5 4.5h4"), stroke("M12 7V2.8M9.8 5L12 2.8 14.2 5"))
    I["node-occlusion"] = occlusion()
    I["node-edge"] = ui(stroke("M4 20.5V11a7 7 0 0 1 7-7h9.5", 2.4), stroke("M9.4 20.5V13a3.6 3.6 0 0 1 3.6-3.6h7.5", 1.3))
    I["node-camera"] = ui(stroke(rr(3, 7, 12.5, 10, 2)), stroke("M15.5 11l5-3v8l-5-3"))
    I["node-projection"] = ui(circle(4.6, 12, 1.6), stroke("M6.4 11L13 6.5M6.4 13L13 17.5"), stroke("M13 6.5l7-2v15l-7-2z"))
    I["node-near"] = ui(stroke(rr(2.5, 6.5, 6.5, 11, 1.5)), stroke(rr(15, 6.5, 6.5, 11, 1.5)), stroke("M10.7 12h2.6"))
    I["node-direction"] = ui(stroke("M3.5 20h17M12 15.6V4M8 8l4-4 4 4"))
    I["node-mapping"] = ui(stroke(rr(3.5, 11, 9.5, 9.5, 1.5)), stroke("M11 5.5h7.5V13M18.5 5.5L13 11"))
    I["node-split"] = ui(stroke("M3.5 12H9M9 12l6-6.5h5.5M9 12h11.5M9 12l6 6.5h5.5"))
    I["node-combine"] = ui(stroke("M20.5 12H15M15 12L9 5.5H3.5M15 12H3.5M15 12l-6 6.5H3.5"))
    I["node-vectormath"] = ui(stroke("M4 20L13 11M8.5 11H13v4.5"), stroke("M17.5 3.5v7M14 7h7"))
    I["node-switch"] = ui(dot(5, 12, 1.9), dot(19, 5.5, 1.9), dot(19, 12, 1.9), dot(19, 18.5, 1.9), stroke("M5 12L19 5.5"))
    I["node-reroute"] = ui(stroke("M3 12h5.6M15.4 12H21"), dot(12, 12, 3.4))
    I["group"] = ui(stroke("M3.5 8V5a1.5 1.5 0 0 1 1.5-1.5h3M16 3.5h3A1.5 1.5 0 0 1 20.5 5v3M20.5 16v3a1.5 1.5 0 0 1-1.5 1.5h-3M8 20.5H5A1.5 1.5 0 0 1 3.5 19v-3"),
                    stroke(rr(7.5, 7.5, 9, 9, 1.5)))
    I["ungroup"] = ui(stroke(rr(3.5, 3.5, 8.5, 8.5, 1.5)), stroke(rr(12, 12, 8.5, 8.5, 1.5)))
    I["mute"] = ui(circle(12, 12, 8.5), stroke("M6 18L18 6"))
    I["node-output"] = ui(circle(12, 12, 8), dot(12, 12, 3.5))
    I["node-ramp"] = ui(stroke(rr(4, 4, 16, 16, 2)), fill("M6 4h6v16H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"))
    I["node-scratches"] = ui(scratch(3, 17.4, 15.6, 3.4, 1.7, 0.5), scratch(8.6, 20.8, 20.8, 7.4, 2.0, -0.6),
                             scratch(5.6, 6.8, 9.4, 3.0, 1.2), scratch(3.4, 10.4, 20.4, 13.4, 1.2, 0.5),
                             scratch(15.6, 20.6, 19.8, 16.4, 1.3), scratch(4.2, 21, 8.2, 16.2, 1.2))
    I["node-voronoi"] = ui(stroke("M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"), stroke("M12 12l7.5-4.2M12 12v8.5M12 12L4.5 7.8"))
    I["node-wave"] = ui(stroke("M3 12c1.5-5 4.5-5 6 0s4.5 5 6 0 4.5-5 6 0"))
    I["node-remap"] = ui(stroke("M5 4v16M19 4v16M5 7l14 4M5 17l14-4"))
    I["node-blend"] = ui(stroke(rr(3.5, 3.5, 11, 11, 2)), stroke(rr(9.5, 9.5, 11, 11, 2)), fill("M9.5 9.5h5v5h-5z"))
    I["node-invert"] = ui(stroke(rr(4, 4, 16, 16, 2)), fill("M5 5h14L5 19z"))
    I["node-huesat"] = hue_ring()
    I["node-brightness"] = ui(circle(12, 12, 4), stroke("M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M18.4 5.6l-1.8 1.8M7.4 16.6l-1.8 1.8"))
    I["node-gamma"] = ui(stroke("M4 4v16h16"), stroke("M4 20C5 11 11 5.5 20 4.5"))
    I["node-curve"] = ui(stroke("M4 17.5C14.5 17.5 9.5 6.5 20 6.5"), dot(4, 17.5, 2), dot(20, 6.5, 2))

    I["node-brick"] = ui(stroke("M3 5h18v14H3zM3 9.7h18M3 14.3h18M12 5v4.7M7.5 9.7v4.6M16.5 9.7v4.6M12 14.3V19"))
    I["node-tiles"] = tiles()
    I["node-checker"] = ui(stroke(rr(4, 4, 16, 16, 1)), fill("M4 4h8v8H4zM12 12h8v8h-8z"))
    I["node-dots"] = ui(*[dot(x, y, 1.9) for x in (5.5, 12, 18.5) for y in (5.5, 12, 18.5)])
    I["node-fade"] = fade()
    I["node-wood"] = grain()
    I["node-marble"] = ui(stroke(rr(4, 4, 16, 16, 2)), stroke("M4 9c5 0 5 5 9 5s4-3 7-3M9 4c0 4 5 4 6 8s-1 5 1 8"))
    I["node-whitenoise"] = noise()
    I["node-flakes"] = ui(stroke("M4 8l4-4 3 4-4 3zM14 6l5-1 1 4-5 1zM5 16l3-2 3 4-4 2zM14 15l3-2 4 3-3 4z"))
    I["node-weave"] = ui(stroke("M8 3.5v4M8 12.6v7.9M16 3.5v7.9M16 16.5v4M3.5 8.2h7.9M16.5 8.2h4M3.5 16h4M12.6 16h7.9", 2.6))
    I["node-chips"] = ui(stroke("M3.6 9.4L12.4 4.6l1.7 3.1-8.8 4.8zM15.6 9.2l3.4-1 2.4 8.6-3.4 1zM4.2 15.6l9-1 .4 3.5-9 1z"))
    I["node-script"] = ui(stroke(rr(3.5, 4, 17, 16, 2)), stroke("M7.5 9l3 3-3 3M12.5 15.5h4"))
    I["node-bodyrandom"] = ui(stroke(rr(4, 4, 16, 16, 3)), dot(8.5, 8.5, 1.6), dot(15.5, 8.5, 1.6), dot(12, 12, 1.6), dot(8.5, 15.5, 1.6), dot(15.5, 15.5, 1.6))

    # sketch entities: the drawn entity in the accent, its defining points in the ink
    pt = lambda x, y, r=1.9: dot(x, y, r)
    I["line"] = tool(acc=[stroke("M4.5 19.5L19.5 4.5")], points=[pt(4.5, 19.5), pt(19.5, 4.5)])
    I["arc"] = tool(acc=[stroke("M4 19A14 14 0 0 1 20 10.5")], points=[pt(4, 19), pt(20, 10.5)])
    I["circle"] = tool([pt(12, 12, 1.6)], [circle(12, 12, 8)])
    I["circle2"] = tool(acc=[circle(12, 12, 8)], points=[pt(4, 12), pt(20, 12)])
    tri = [(12 + 8 * math.cos(math.radians(a)), 12 + 8 * math.sin(math.radians(a))) for a in (-90, 30, 150)]
    I["circle3"] = tool(acc=[circle(12, 12, 8)], points=[pt(x, y) for x, y in tri])
    I["ellipse"] = tool([pt(12, 12, 1.6)], [stroke("M4.2 16.5A9 5.2 -30 1 1 19.8 7.5A9 5.2 -30 1 1 4.2 16.5Z")], [pt(19.8, 7.5), pt(9.4, 7.5)])
    I["rectangle"] = tool(acc=[stroke("M4 6h16v12H4z")], points=[pt(4, 18), pt(20, 6)])
    I["rectangle3"] = tool(acc=[stroke("M3 13L12 4.5 21 11 12 19.5z")], points=[pt(3, 13), pt(12, 4.5), pt(21, 11)])
    I["centerRectangle"] = tool(acc=[stroke("M4 6h16v12H4z")], points=[pt(12, 12, 1.7), pt(20, 6)])
    pent, pv = ngon(12, 12.6, 8.4, 5)
    I["polygon"] = tool([pt(12, 12.6, 1.6)], [stroke(pent)])
    I["slot"] = tool([pt(8, 12, 1.6), pt(16, 12, 1.6)], [stroke("M8 7.5A4.5 4.5 0 0 0 8 16.5H16A4.5 4.5 0 0 0 16 7.5Z")])
    I["spline"] = tool(acc=[stroke("M3.5 17C7 5 11 5 12.5 12S18 19 20.5 7")], points=[pt(3.5, 17), pt(12.5, 12), pt(20.5, 7)])
    I["bspline"] = tool([dash("M3.5 19L7.5 5H16.5L20.5 19", 1.4, 1.4, 1.0), fill(rr(5.9, 3.4, 3.2, 3.2, 0.5)), fill(rr(14.9, 3.4, 3.2, 3.2, 0.5))],
                        [stroke("M3.5 19C7.5 5 16.5 5 20.5 19")])
    I["point"] = tool([stroke("M12 3.5v3M12 17.5v3M3.5 12h3M17.5 12h3")], [dot(12, 12, 3)])
    I["offset"] = tool([stroke(rr(8, 8, 8, 8, 1))], [dash(rr(3.5, 3.5, 17, 17, 3.5), 2.4, 1.9)])
    I["trim"] = tool([scissors(9.6, 12, 90, 0.92), stroke("M20 13.4V21")], [dash("M20 3V10.6", 2.4, 2.8)])
    I["extend"] = tool([stroke("M20 4v16"), stroke("M3.5 12h7")], [stroke("M12.5 12h3.5"), arrow2d((12.5, 12), (17.8, 12), W, 3.2)])
    I["break"] = tool([stroke("M3 12h4.2M16.8 12H21")], [stroke("M10 6.6v10.8M14 6.6v10.8")])

    # constraints: the geometry in the ink, the relation in the accent
    I["coincident"] = tool([stroke("M3.4 19.4L10.4 9.4L20.6 13.8")], [dot(10.4, 9.4, 3)])
    I["collinear"] = tool(acc=[stroke("M2.4 17.5L21.6 6.5", 1.3)], points=[stroke("M6.2 15.3L9.2 13.6M14.8 10.4L17.8 8.7", 2.2)])
    I["concentric"] = tool([circle(12, 12, 8.3), dot(12, 12, 1.4)], [circle(12, 12, 4.3)])
    I["equal"] = tool([stroke("M3.5 7h4.6M15.9 7h4.6M3.5 17h4.6M15.9 17h4.6")], [stroke("M10.3 4.4v5.2M13.7 4.4v5.2M10.3 14.4v5.2M13.7 14.4v5.2")])
    I["parallel"] = tool([stroke("M5.5 20L12 4")], [stroke("M12 20L18.5 4")])
    I["perpendicular"] = tool([stroke("M5 4v15h15")], [stroke("M5 13.5h5.5V19")])
    I["horizontal"] = tool([stroke("M3 7.4H21", 1.3)], [stroke("M4 14.6h16")], [pt(4, 14.6), pt(20, 14.6)])
    I["vertical"] = tool([stroke("M7.4 3V21", 1.3)], [stroke("M14.6 4v16")], [pt(14.6, 4), pt(14.6, 20)])
    I["tangent"] = tangent()
    I["symmetric"] = tool([dot(5.5, 12, 2.1), dot(18.5, 12, 2.1)], [dash("M12 3v18", 2, 1.8)])
    I["midpoint"] = tool([stroke("M3 12h6.5M14.5 12H21")], [dot(12, 12, 2.4)])
    I["fix"] = tool([stroke("M4 20.5h16")], [stroke("M12 4v8"), stroke("M8.5 4h7"), fill("M8.5 12.5h7L12 17.5z").buffer(0.6).buffer(-0.2)])
    # dimensions: extension lines in the ink, the measure in the accent
    I["dimension"] = tool([stroke("M4 6v13M20 6v13")], [double_arrow((6, 12.5), (18, 12.5))])
    I["distance"] = tool([pt(5, 18), pt(19, 18)], [stroke("M5 14.5V7M19 14.5V7"), double_arrow((7, 9.5), (17, 9.5))])
    I["angle"] = tool([stroke("M4 19h16"), stroke("M4 19L15 5.5")], [stroke("M12 19a8 8 0 0 0-2.7-6")])
    I["radius"] = tool([circle(12, 12, 8.3), dot(12, 12, 1.5)], [arrow2d((12, 12), (17.8, 6.2), W, 3.2)])
    I["diameter"] = tool([circle(12, 12, 8.3)], [double_arrow((6.4, 17.6), (17.6, 6.4), 3.0)])
    # continuity: the joint in the ink, the blended curve in the accent, the order counted in dots
    dots = lambda k: [dot(19.5 - 3.2 * i, 4.5, 1.25) for i in range(k)]
    I["continuityG1"] = tool([stroke("M4 3v7.4"), text("G1", 11.2, 3.4, 0.78, 1.5, 2.6)], [stroke("M4 13a7 7 0 0 0 7 7h9.6")])
    I["continuityG2"] = tool([stroke("M4 3v4.6"), text("G2", 10.4, 3.4, 0.78, 1.5, 2.4)], [stroke("M4 10.2C4 17 7.4 20 14 20h6.6")])
    I["curvature"] = curvature()
    I["continuityG3"] = tool([stroke("M4 3v2.6"), text("G3", 10.4, 3.4, 0.78, 1.5, 2.4)], [stroke("M4 8.2C4 17 8 20 17 20h3.6")])
    return I
