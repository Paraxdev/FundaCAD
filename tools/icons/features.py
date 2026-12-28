"""Feature tools: what the tool makes is the accent, the body it works on stays in the ink tones."""

import math

from shapely.geometry import Point, Polygon
from shapely.geometry import box as rect

from engine import Scene, Solid, box, cyl, frags_of, loft, prism, ring, stroke, union_frags
from kit import curved_arrow, rounded, tube, turn
from solids import split, subtract

GREY, MADE, LIGHT = "body", "changed", "full"


def at(u, v, z=0.0):
    """The ground point that lands on the iso screen point (u, v) when lifted by z."""
    x = u / math.cos(math.radians(30))
    y = 2 * (v + z)
    return (y + x) / 2, (y - x) / 2


def chain(i, j):
    return abs(i - j) == 1


def arc_arrow(scene, pts, base, end, w, head):
    """curved_arrow for short arcs, where the head's gap would otherwise eat the whole shaft."""
    scene.arrow(pts[-1 - base], pts[-1], w, head)
    return scene.line(pts[:-end], w, accent=True, gap=False)


def ball(u, v, r):
    sil = Point(u, v).buffer(r, quad_segs=24)
    lit = Point(u - 0.3 * r, v - 0.3 * r).buffer(0.9 * r, quad_segs=24).intersection(sil)
    top = Point(u - 0.3 * r, v - 0.4 * r).buffer(0.45 * r, quad_segs=24)
    return dict(sil=sil, top=top, left=lit.difference(top))


def along_y(profile, y0, y1):
    return loft([(x, y0, z) for x, z in profile], [(x, y1, z) for x, z in profile])


def dashed(scene, a, b, n, w=1.2, accent=False, duty=0.55, cap="round"):
    step = 1 / (n - 1 + duty)
    lerp = lambda t: tuple(p + (q - p) * t for p, q in zip(a, b))
    for i in range(n):
        scene.line([lerp(i * step), lerp(i * step + duty * step)], w, accent=accent, cap=cap, gap=i == 0)
    return scene


def extrude():
    s = Scene().solid(frags_of(box(0, 0, 0, 12, 12, 1.4)), GREY)
    s.solid(frags_of(box(2, 2, 1.4, 8, 8, 10), 1), MADE)
    x, y = at(12.6, 7)
    return s.arrow((x, y, -1), (x, y, 15), w=2.4, head=5.2)


def revolve():
    flange, boss = cyl(0, 0, 0, 4.4, 8.6), cyl(0, 0, 4.4, 11, 4.6)
    s = Scene().solid(union_frags([flange, boss], 0, chain), MADE)
    s.line([(0, 0, 11.5), (0, 0, 25)], 1.8, gap=False)
    return curved_arrow(s, turn(0, 0, 18.6, 6.2, 195, -60, 48), w=1.9, head=3.8, accent=False)


def sweep():
    # The path plane is turned so that the start profile faces the eye and the S does not foreshorten.
    hx, hy = math.cos(math.radians(290)), math.sin(math.radians(290))
    R, rise, lead = 4.5, 5, 2
    bend = [math.pi / 2 * i / 14 for i in range(15)]
    pts = [(0, 0)] + [(lead + R * math.sin(t), R - R * math.cos(t)) for t in bend]
    pts += [(lead + 2 * R - R * math.cos(t), rise + R * math.sin(t)) for t in bend]
    pts += [(2 * lead + 2 * R, rise + R)]
    path = [(h * hx, h * hy, z) for h, z in pts]
    part, _ = tube([p for i, p in enumerate(path) if i == 0 or math.dist(p, path[i - 1]) > 1e-6], 3.0)
    s = Scene().part(part, MADE)
    x, y, z = path[-1]
    s.arrow((x, y, z), (x + 7 * hx, y + 7 * hy, z), w=2.2, head=4.2, accent=False)
    return s.poly([(-hy * 5.2 * math.cos(t), hx * 5.2 * math.cos(t), 5.2 * math.sin(t))
                   for t in (math.tau * i / 48 for i in range(48))])


def lofted():
    height, base = 12, 1.6

    # Rounded squares share their edge directions, which keeps every quad between two of them flat.
    def section(k):
        a = 3.6 + 4.0 * (1 - k) ** 1.6
        return [(x, y, base + height * k) for x, y in rounded(-a, -a, 2 * a, 2 * a, a * (0.05 + 0.945 * k ** 0.7))]

    slices = []
    for j in range(16):
        lo, hi = section(j / 16), section((j + 1) / 16)
        slices.append(Solid([hi, lo[::-1]] + [[lo[i - 1], lo[i], hi[i], hi[i - 1]] for i in range(len(lo))]))
    s = Scene().solid(frags_of(box(-8.6, -8.6, 0, 17.2, 17.2, base)), GREY)
    s.solid(union_frags(slices, 1, chain), MADE)
    return s.solid(frags_of(cyl(0, 0, base + height, base + height + 1.8, 4.6), 2), GREY)


def rib():
    ell = [box(0, 0, 0, 12, 12, 2.4), box(0, 0, 2.4, 2.4, 12, 9.6)]
    web = along_y([(2.4, 2.4), (11, 2.4), (2.4, 11)], 4.6, 7.4)
    return Scene().solid(union_frags(ell), GREY).solid(frags_of(web, 1), MADE)


def edge(kind, size=10, r=4.8):
    if kind == "fillet":
        arc = [(size - r + r * math.sin(t), size - r + r * math.cos(t)) for t in (math.pi / 2 * i / 16 for i in range(17))]
    else:
        arc = [(size - r, size), (size, size - r)]
    s = along_y([(0, 0), (size, 0)] + arc[::-1] + [(0, size)], 0, size)
    rest, band = split(s, lambda i, n: n[0] > 0.01 and n[2] > 0.01)
    return Scene().solid(rest, GREY).solid(band, MADE)


def shell():
    rest, cavity = subtract(box(0, 0, 0, 13, 13, 9.5), [box(1.25, 1.25, 1.6, 10.5, 10.5, 12)])
    return Scene().solid(cavity, MADE).solid(rest, GREY)


def draft():
    wedge = along_y([(0, 0), (12, 0), (3.5, 12), (0, 12)], 0, 10)
    rest, face = split(wedge, lambda i, n: n[0] > 0.01 and n[2] > 0.01)
    s = Scene().solid(rest, GREY).solid(face, MADE)
    dashed(s, (12, 0, 0), (12, 0, 19), 4, 1.7, duty=0.6, cap="flat")
    pts = [(12 - 16 * math.sin(t), 0, 16 * math.cos(t)) for t in (math.radians(a) for a in range(-14, 41))]
    return arc_arrow(s, pts, 14, 9, 1.9, 3.8)


def thicken():
    def sheet(t, y0, y1, src):
        prof = [(15 * math.sin(a), 15 * math.cos(a)) for a in (math.radians(-48 + 96 * k / 20) for k in range(21))]
        segs = [along_y([(a, za), (b, zb), (b, zb + t), (a, za + t)], y0, y1) for (a, za), (b, zb) in zip(prof, prof[1:])]
        return union_frags(segs, src, chain)

    s = Scene().solid(sheet(1.0, 10, 19, 0), GREY).solid(sheet(5.6, 0, 10, 1), MADE)
    return s.arrow((0, 5, 19), (0, 5, 32), w=2.4, head=4.6)


def wrap(radius, lift, shape, src):
    """A raised patch on a cylinder lying along y, shape given in (degrees from the top, y)."""
    lo, y0, hi, y1 = shape.bounds
    n = math.ceil((hi - lo) / 7)
    out = []
    for i in range(n):
        part = shape.intersection(rect(lo + (hi - lo) * i / n, y0 - 1, lo + (hi - lo) * (i + 1) / n, y1 + 1))
        for p in getattr(part, "geoms", [part]):
            if p.area < 0.01:
                continue
            ring = list(p.convex_hull.exterior.coords)[:-1]
            inner, outer = ([(r * math.sin(math.radians(a)), y, r * math.cos(math.radians(a))) for a, y in ring]
                            for r in (radius - 0.3, radius + lift))
            out.append(loft(inner, outer))
    return union_frags(out, src)


def emboss():
    frame = rect(-34, 3, 34, 12).difference(rect(-13, 6, 13, 9))
    profile = [(9 * math.sin(a), 9 * math.cos(a)) for a in (math.radians(-65 + 6.5 * i) for i in range(21))]
    bar = along_y([(profile[0][0], 0)] + profile + [(profile[-1][0], 0)], 0, 15)
    return Scene().solid(frags_of(bar), GREY).solid(wrap(9, 2.2, frame, 1), MADE)


def fill_surface():
    outline = [(0, 0), (11, -2), (15, 7), (7, 14), (-1, 9)]
    inner = list(Polygon(outline).buffer(-2.2, join_style=2).exterior.coords)[:-1]
    rest, wall = subtract(prism(outline, 0, 4), [prism(inner, -1, 5)])
    s = Scene().solid(rest, GREY).solid(wall, GREY)
    return s.poly([(x, y, 4) for x, y in inner], accent=True)


def presspull():
    s = Scene().solid(frags_of(box(0, 0, 0, 12, 12, 6)), GREY)
    s.solid(frags_of(box(1.5, 1.5, 6, 9, 9, 4.5), 1), MADE)
    x, y = at(14, 6)
    s.arrow((x, y, 8), (x, y, 17.5), w=2.4, head=4.8)
    return s.arrow((x, y, 8), (x, y, -1.5), w=2.4, head=4.8)


def offset_face():
    s = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 7)), GREY)
    s.solid(frags_of(box(0, 0, 13, 11, 11, 2), 1), MADE)
    for x, y in ((0.8, 11), (11, 0.8)):
        s.arrow((x, y, 7), (x, y, 13.2), w=1.8, head=3.2)
    return s


def delete_face():
    cube = box(0, 0, 0, 10, 10, 10)
    s = Scene(box=(2.2, 2.2, 19, 19)).solid(frags_of(cube, only=lambda i, n: n[1] < 0.9), GREY)
    s.solid(frags_of(cube, only=lambda i, n: n[1] > 0.9), MADE)
    return s.geom(stroke("M15.2 15.2l5.6 5.6M20.8 15.2l-5.6 5.6", 2.6))


def imprint():
    curve = [(6 + 1.8 * math.sin(math.tau * k / 24), k / 2, 7) for k in range(25)]
    s = Scene().solid(frags_of(box(0, 0, 0, 12, 12, 7)), GREY)
    s.poly([(12, 0, 7)] + curve + [(12, 12, 7)], accent=True, gap=False)
    return s.knock(curve, 1.2)


def project():
    s = Scene().solid(frags_of(box(-8.5, -8.5, 0, 17, 17, 1.4)), GREY)
    s.poly(ring(0, 0, 1.4, 5.6), accent=True)
    s.solid(frags_of(cyl(0, 0, 14.5, 19.5, 5.6), 1), GREY)
    k = 5.6 * math.sqrt(0.5)
    for x, y in ((-k, k), (k, -k)):
        dashed(s, (x, y, 13), (x, y, 3.4), 3, 1.6, duty=0.55, cap="flat")
    return s


def pencil(scene, tip, angle, length, half):
    a = math.radians(angle)
    pt = lambda t, w: (tip[0] + math.cos(a) * t + math.sin(a) * w, tip[1] - math.sin(a) * t + math.cos(a) * w)
    neck = 1.9 * half
    scene.cut(Polygon([tip, pt(neck, half), pt(length, half), pt(length, -half), pt(neck, -half)]).buffer(0.8))
    scene.geom(Polygon([tip, pt(neck, half), pt(neck, -half)]), alpha=0.5, gap=False)
    lead = 0.42 * neck, 0.42 * half
    scene.geom(Polygon([tip, pt(*lead), pt(lead[0], -lead[1])]), gap=False)
    for side, alpha in ((half, 1.0), (-half, 0.72)):
        scene.geom(Polygon([pt(neck + 0.5, side), pt(length, side), pt(length, 0), pt(neck + 0.5, 0)]), alpha=alpha, gap=False)


def sketch():
    s = Scene(box=(2.4, 9.6, 19.6, 21.4)).solid(frags_of(box(0, 0, 0, 14, 14, 1.0)), GREY)
    corners = [(2.5, 2.5, 1), (11.5, 2.5, 1), (11.5, 11.5, 1), (2.5, 11.5, 1)]
    s.line(corners, 1.5, accent=True, closed=True)
    for p in corners:
        s.line([p], 3.0, accent=True, gap=False)
    pencil(s, (11.3, 14.8), 50, 14, 2.9)
    return s


def primitive():
    s = Scene()
    x, y = at(1.5, -4.5)
    s.solid(frags_of(box(x - 5, y - 5, -5, 10, 10, 10)), MADE)
    x, y = at(-5.5, 5.5)
    s.solid(frags_of(cyl(x, y, -5, 5, 4.6), 1), GREY)
    return s.part(ball(6.8, 6.2, 5.6), GREY)


def new_body():
    s = Scene(box=(2.2, 5.2, 18.8, 21.8)).solid(frags_of(box(0, 0, 0, 10, 10, 10)), MADE)
    return s.geom(stroke("M17.6 3.2v7.6M13.8 7h7.6", 3.0))


def build():
    return {
        "app/extrude": extrude(),
        "app/revolve": revolve(),
        "app/sweep": sweep(),
        "app/loft": lofted(),
        "app/rib": rib(),
        "app/fillet": edge("fillet"),
        "app/chamfer": edge("chamfer"),
        "app/shell": shell(),
        "app/draft": draft(),
        "app/thicken": thicken(),
        "app/emboss": emboss(),
        "app/fillSurface": fill_surface(),
        "app/presspull": presspull(),
        "app/offsetFace": offset_face(),
        "app/deleteFace": delete_face(),
        "app/imprint": imprint(),
        "app/project": project(),
        "app/sketch": sketch(),
        "app/primitive": primitive(),
        "app/newBody": new_body(),
    }
