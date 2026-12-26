"""Flat icons: interface glyphs in one weight, and sketch, constraint and dimension tools with an accent part."""

import math

from shapely.geometry import LineString
from shapely.ops import substring, unary_union

from engine import EMPTY, W, Scene, arrow2d, circle, dot, fill, stroke, subpaths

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
    I["history"] = ui(stroke("M4.5 12a7.5 7.5 0 1 0 2.2-5.3"), stroke("M4.5 4.5v2.8h2.8"), stroke("M12 8v4.2l2.8 1.8"))
    I["computeAll"] = ui(stroke("M12 4a8 8 0 1 1-7.4 5"), stroke("M4 4v5h5"))
    I["versions"] = ui(circle(6, 5, 2), circle(6, 19, 2), circle(18, 8, 2), stroke("M6 7v10"), stroke("M18 10c0 4-6 3-11.2 7.6"))
    I["sync"] = ui(stroke("M8 4v16M5 7l3-3 3 3"), stroke("M16 20V4M13 17l3 3 3-3"))
    I["link"] = ui(stroke("M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1"), stroke("M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"))
    I["copy"] = ui(stroke(rr(9, 9, 11, 11, 1.5)), stroke("M5 15V5.5A1.5 1.5 0 0 1 6.5 4H15"))
    I["error"] = ui(fill("M12 2.5a9.5 9.5 0 1 0 0 19a9.5 9.5 0 1 0 0-19zM10.9 6.5h2.2l-.3 8h-1.6zM12 15.9a1.3 1.3 0 1 0 0 2.6a1.3 1.3 0 1 0 0-2.6z"))
    I["warning"] = ui(stroke("M12 3.5L21.5 20H2.5z"), stroke("M12 9.5v4.5"), dot(12, 17, 1.15))
    I["bug"] = ui(stroke(rr(8, 8, 8, 11, 4)), stroke("M9.5 8a2.5 2.5 0 0 1 5 0"), stroke("M8 11H4.5M8 15H4.5M16 11h3.5M16 15h3.5"), stroke("M9.5 5.5L8 3.5M14.5 5.5L16 3.5"))
    I["camera"] = ui(stroke("M3.5 8.5h3.2l1.5-2.2h7.6l1.5 2.2h3.2v10H3.5z"), circle(12, 13, 3.5))
    I["commit"] = ui(circle(12, 12, 3.5), stroke("M3 12h5.5M15.5 12H21"))
    I["pen"] = ui(stroke("M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4 12.5-12.5z"), stroke("M14.5 5.5l4 4"))
    I["properties"] = ui(stroke(rr(4.5, 3.5, 15, 17, 1.5)), stroke("M8 8h8M8 12h8M8 16h5"))
    I["parameters"] = ui(stroke("M4 7h3M11 7h9M4 12h9M17 12h3M4 17h1M9 17h11"), circle(9, 7, 2), circle(15, 12, 2), circle(7, 17, 2))
    I["items"] = ui(stroke("M12 3.5l8.5 4.5-8.5 4.5L3.5 8z"), stroke("M3.5 12l8.5 4.5 8.5-4.5"), stroke("M3.5 16l8.5 4.5 8.5-4.5"))
    I["palette"] = ui(stroke(rr(4, 4, 16, 16, 2)), stroke("M4 9.5h16"), dot(8, 14.5, 1.4), dot(12, 14.5, 1.4), dot(16, 14.5, 1.4))
    I["componentColors"] = ui(stroke(rr(3.5, 3.5, 8.5, 8.5, 1.5)), stroke(rr(12, 12, 8.5, 8.5, 1.5)), stroke(rr(14, 4, 6.5, 6.5, 1.5)))
    I["dice"] = ui(stroke(rr(4, 4, 16, 16, 3)), dot(9, 9, 1.5), dot(15, 15, 1.5), dot(12, 12, 1.5))
    I["filament"] = ui(circle(12, 12, 8.5), circle(12, 12, 3), stroke("M12 3.5v5.5"))
    I["magnet"] = ui(stroke("M6 4.5v7a6 6 0 0 0 12 0v-7"), stroke("M10 4.5v7a2 2 0 0 0 4 0v-7"), stroke("M6 8h4M14 8h4"))
    I["isolate"] = ui(stroke("M3.5 8V4.5H7M17 4.5h3.5V8M20.5 16v3.5H17M7 19.5H3.5V16"), stroke(rr(8.5, 8.5, 7, 7, 1.5)))
    I["refImage"] = ui(stroke(rr(3.5, 5, 17, 14, 1.5)), circle(9, 10, 1.6), stroke("M4 17.5l5-4.5 3.5 3 3-2.5 4.5 4"))
    I["insertDocument"] = ui(stroke("M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"), stroke("M14 3v5h5"), stroke("M12 11v6M9 14h6"))
    I["cleanUp"] = ui(stroke("M15 4l1.2 2.8L19 8l-2.8 1.2L15 12l-1.2-2.8L11 8l2.8-1.2z"), stroke("M4 20l5-5M7 20.5l3.5-3.5M4 16.5L7.5 13"))
    I["select-all"] = ui(dash(rr(3, 3, 18, 18, 2), 2.6, 2.2), stroke("M12 7.6l4.2 2.4v4.8L12 17.2l-4.2-2.4V10z"))
    I["removeBody"] = ui(stroke("M5 7h14"), stroke("M10 7V4.6a.6.6 0 0 1 .6-.6h2.8a.6.6 0 0 1 .6.6V7"), stroke("M6.5 7l.9 12a1 1 0 0 0 1 .95h7.2a1 1 0 0 0 1-.95l.9-12"), stroke("M10.5 10.5v6M13.5 10.5v6"))
    I["text"] = ui(stroke("M5 5.5h14M12 5.5V19"))
    I["material"] = ui(circle(12, 12, 8.5), stroke("M6.6 8.2a6.6 6.6 0 0 1 4.2-2.6"), stroke("M17.2 15.4a6.6 6.6 0 0 1-4.4 2.9"))
    I["light"] = ui(circle(12, 10, 4.6), stroke("M9.5 17.5h5M10.3 20.5h3.4"), stroke("M12 2v1.4M4.5 5l1.1 1M19.5 5l-1.1 1"))
    I["lightArea"] = ui(stroke(rr(4, 4, 16, 6, 1.4)), stroke("M8 14l-1 6M12 14v6M16 14l1 6"))
    rays = "".join(f"M{12 + 6 * math.cos(a):.2f} {12 + 6 * math.sin(a):.2f}L{12 + 9 * math.cos(a):.2f} {12 + 9 * math.sin(a):.2f}"
                   for a in (math.pi / 4 * i for i in range(8)))
    I["lightPoint"] = ui(circle(12, 12, 3.2), stroke(rays))
    I["lightSun"] = ui(dot(12, 12, 4.6), stroke(rays.replace("M", "M").replace(" ", " ")))
    I["lightSpot"] = ui(circle(12, 5, 2.2), stroke("M10.2 7.2L4.5 20H19.5L13.8 7.2"))
    I["mechanism"] = ui(stroke("M3 20.5h18"), circle(6, 17, 1.6), circle(18, 17, 1.6), circle(8, 7, 1.6), circle(16, 9, 1.6),
                        stroke("M6.3 15.4L7.7 8.6M9.5 7.4l5 1.2M16.4 10.6l1.2 4.8"))
    I["faceCenter"] = ui(stroke(rr(4, 4, 16, 16, 1.5)), stroke("M12 7.5v2.5M12 14v2.5M7.5 12H10M14 12h2.5"), dot(12, 12, 1.2))
    I["view-fit"] = ui(stroke("M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3"),
                       stroke("M12 7.5l4 2.25v4.5L12 16.5l-4-2.25v-4.5z"))
    I["view-reset"] = ui(stroke("M5.2 12a6.8 6.8 0 1 0 2-4.8"), stroke("M5.2 3.8v3.9h3.9"), dot(12, 12, 1.6))
    I["curvature"] = ui(stroke("M3 17Q12 3 21 17"), stroke("M7 11l-1-4M12 8V3.5M17 11l1-4"))
    I["thicknessTotal"] = ui(stroke("M4 5h16M4 19h16"), stroke("M12 7.5v9"), stroke("M9.5 10L12 7.5 14.5 10M9.5 14L12 16.5 14.5 14"))
    I["depth"] = ui(stroke("M4 5h16"), stroke("M12 8v11"), stroke("M8.5 15.5L12 19l3.5-3.5"))
    I["boltCircle"] = ui(circle(12, 12, 8.5, 1.2), *[dot(12 + 8.5 * math.cos(a), 12 + 8.5 * math.sin(a), 2.1)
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
    I["node-math"] = ui(stroke("M12 5v8M8 9h8M8 18h8"))
    I["node-mix"] = ui(circle(9, 12, 5.5), circle(15, 12, 5.5))
    I["node-noise"] = ui(stroke("M4 8c2.7-2 5.3 2 8 0s5.3-2 8 0M4 12c2.7-2 5.3 2 8 0s5.3-2 8 0M4 16c2.7-2 5.3 2 8 0s5.3-2 8 0"))
    I["node-position"] = ui(stroke("M12 3.5v17M3.5 12h17"), circle(12, 12, 4.5))
    I["node-direction"] = ui(stroke("M3.5 18.5h17M12 18.5V4.5M8 8.5l4-4 4 4"))
    I["node-mapping"] = ui(stroke(rr(3.5, 11, 9.5, 9.5, 1.5)), stroke("M11 5.5h7.5V13M18.5 5.5L13 11"))
    I["node-split"] = ui(stroke("M3.5 12H9M9 12l6-6.5h5.5M9 12h11.5M9 12l6 6.5h5.5"))
    I["node-combine"] = ui(stroke("M20.5 12H15M15 12L9 5.5H3.5M15 12H3.5M15 12l-6 6.5H3.5"))
    I["node-vectormath"] = ui(stroke("M4 20L13 11M8.5 11H13v4.5"), stroke("M17.5 3.5v7M14 7h7"))
    I["node-switch"] = ui(dot(5, 12, 1.9), dot(19, 5.5, 1.9), dot(19, 12, 1.9), dot(19, 18.5, 1.9), stroke("M5 12L19 5.5"))
    I["node-output"] = ui(circle(12, 12, 8), dot(12, 12, 3.5))
    I["node-ramp"] = ui(stroke(rr(4, 4, 16, 16, 2)), fill("M6 4h6v16H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"))
    I["node-scratches"] = ui(stroke("M5 17L11 5M10 19l7-12M15 19l4-8"))
    I["node-voronoi"] = ui(stroke("M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"), stroke("M12 12l7.5-4.2M12 12v8.5M12 12L4.5 7.8"))
    I["node-wave"] = ui(stroke("M3 12c1.5-5 4.5-5 6 0s4.5 5 6 0 4.5-5 6 0"))
    I["node-remap"] = ui(stroke("M5 4v16M19 4v16M5 7l14 4M5 17l14-4"))
    I["node-blend"] = ui(stroke(rr(3.5, 3.5, 11, 11, 2)), stroke(rr(9.5, 9.5, 11, 11, 2)), fill("M9.5 9.5h5v5h-5z"))
    I["node-invert"] = ui(stroke(rr(4, 4, 16, 16, 2)), fill("M5 5h14L5 19z"))
    I["node-huesat"] = ui(circle(12, 12, 8), stroke("M12 12V4M12 12l6.9 4M12 12l-6.9 4"))
    I["node-brightness"] = ui(circle(12, 12, 4), stroke("M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M18.4 5.6l-1.8 1.8M7.4 16.6l-1.8 1.8"))
    I["node-gamma"] = ui(stroke("M4 4v16h16"), stroke("M4 20C5 11 11 5.5 20 4.5"))
    I["node-curve"] = ui(stroke("M4 19C10 19 14 5 20 5"), dot(4, 19, 2), dot(12, 12, 2), dot(20, 5, 2))

    I["node-brick"] = ui(stroke("M3 5h18v14H3zM3 9.7h18M3 14.3h18M12 5v4.7M7.5 9.7v4.6M16.5 9.7v4.6M12 14.3V19"))
    I["node-tiles"] = ui(stroke("M8 4.5h8l4 7.5-4 7.5H8L4 12z"), stroke("M8 4.5L6.5 2M16 4.5L17.5 2M20 12h3M16 19.5l1.5 2.5M8 19.5L6.5 22M4 12H1"))
    I["node-checker"] = ui(stroke(rr(4, 4, 16, 16, 1)), fill("M4 4h8v8H4zM12 12h8v8h-8z"))
    I["node-dots"] = ui(*[dot(x, y, 1.9) for x in (5.5, 12, 18.5) for y in (5.5, 12, 18.5)])
    I["node-fade"] = ui(stroke(rr(3, 6, 18, 12, 1)), fill("M3 6h5v12H3z"), stroke("M11 6v12M14.5 6v12M17.5 6v12"))
    I["node-wood"] = ui(circle(12, 12, 9), circle(11, 12.5, 5.5), circle(10.5, 13, 2.2))
    I["node-marble"] = ui(stroke(rr(4, 4, 16, 16, 2)), stroke("M4 9c5 0 5 5 9 5s4-3 7-3M9 4c0 4 5 4 6 8s-1 5 1 8"))
    I["node-whitenoise"] = ui(fill("M4 4h4v4H4zM12 4h4v4h-4zM8 8h4v4H8zM16 12h4v4h-4zM4 12h4v4H4zM12 16h4v4h-4zM16 6h4v2h-4zM6 18h4v2H6z"))
    I["node-flakes"] = ui(stroke("M4 8l4-4 3 4-4 3zM14 6l5-1 1 4-5 1zM5 16l3-2 3 4-4 2zM14 15l3-2 4 3-3 4z"))
    I["node-bodyrandom"] = ui(stroke(rr(4, 4, 16, 16, 3)), dot(8.5, 8.5, 1.6), dot(15.5, 8.5, 1.6), dot(12, 12, 1.6), dot(8.5, 15.5, 1.6), dot(15.5, 15.5, 1.6))

    # sketch entities: the drawn entity in the accent, its defining points in the ink
    pt = lambda x, y, r=1.9: dot(x, y, r)
    I["line"] = tool(acc=[stroke("M4.5 19.5L19.5 4.5")], points=[pt(4.5, 19.5), pt(19.5, 4.5)])
    I["arc"] = tool(acc=[stroke("M4 19A14 14 0 0 1 20 10.5")], points=[pt(4, 19), pt(20, 10.5)])
    I["circle"] = tool([pt(12, 12, 1.6)], [circle(12, 12, 8)])
    I["circle2"] = tool(acc=[circle(12, 12, 8)], points=[pt(4, 12), pt(20, 12)])
    tri = [(12 + 8 * math.cos(math.radians(a)), 12 + 8 * math.sin(math.radians(a))) for a in (-90, 30, 150)]
    I["circle3"] = tool(acc=[circle(12, 12, 8)], points=[pt(x, y) for x, y in tri])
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
    I["trim"] = tool([stroke("M4 20L20 4"), stroke("M4 4l8 8")], [dash("M14.2 14.2L20 20", 1.8, 1.7)])
    I["extend"] = tool([stroke("M20 4v16"), stroke("M3.5 12h7")], [stroke("M12.5 12h3.5"), arrow2d((12.5, 12), (17.8, 12), W, 3.2)])
    I["break"] = tool([stroke("M3.5 12h5.5M15 12h5.5")], [stroke("M11 7v10M13 7v10")])

    # constraints: the geometry in the ink, the relation in the accent
    I["coincident"] = tool([stroke("M4 19l6.2-5.2M20 5l-6.2 5.2")], [dot(12, 12, 2.6)])
    I["collinear"] = tool([stroke("M3 16.5L9.5 13M14.5 10.5L21 7")], [dot(12, 11.75, 1.9)])
    I["concentric"] = tool([circle(12, 12, 8.3), dot(12, 12, 1.4)], [circle(12, 12, 4.3)])
    I["equal"] = tool([stroke("M4 8.5h16M4 15.5h16")], [stroke("M10.5 6v5M13.5 6v5M10.5 13v5M13.5 13v5")])
    I["parallel"] = tool([stroke("M5.5 20L12 4")], [stroke("M12 20L18.5 4")])
    I["perpendicular"] = tool([stroke("M5 4v15h15")], [stroke("M5 13.5h5.5V19")])
    I["horizontal"] = tool(acc=[stroke("M4 12h16")], points=[pt(4, 12), pt(20, 12)])
    I["vertical"] = tool(acc=[stroke("M12 4v16")], points=[pt(12, 4), pt(12, 20)])
    I["tangent"] = tool([circle(10, 14, 5.5)], [stroke("M3 7.5L21 4.3")])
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
    I["continuityG1"] = tool([stroke("M5 3v8")] + dots(1), [stroke("M5 11a8 8 0 0 0 8 8h7")])
    I["continuityG2"] = tool([stroke("M5 3v4")] + dots(2), [stroke("M5 7c0 8 4 12 12 12h3")])
    I["continuityG3"] = tool([stroke("M5 3v3")] + dots(3), [stroke("M5 6c0 9.5 4.5 13 12 13h3")])
    return I
