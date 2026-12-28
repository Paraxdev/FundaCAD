"""Feature tools: what the tool makes is the accent, the body it works on stays in the ink tones."""

import math

from shapely.geometry import Point, Polygon

from engine import Scene, Solid, box, cyl, frags_of, loft, prism, ring, stroke, union_frags
from kit import arrow3, pipe, rounded, turn
from solids import split, subtract

GREY, MADE, LIGHT = "body", "changed", "full"


def at(u, v, z=0.0):
    """The ground point that lands on the iso screen point (u, v) when lifted by z."""
    x = u / math.cos(math.radians(30))
    y = 2 * (v + z)
    return (y + x) / 2, (y - x) / 2


def chain(i, j):
    return abs(i - j) == 1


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
    s = Scene().solid(frags_of(box(-7, -7, 0, 14, 14, 1.2)), GREY)
    s.solid(frags_of(box(-4.6, -4.6, 1.2, 9.2, 9.2, 7.5), 1), MADE)
    return s.solid(arrow3((0, 0, 9.6), (0, 0, 19.5), 0.75, src=2), LIGHT)


def revolve():
    flange, boss = cyl(0, 0, 0, 4, 8.4), cyl(0, 0, 4, 8, 4.4)
    s = Scene()
    around = lambda a0, a1, head=None: pipe(turn(0, 0, 14.5, 7.4, a0, a1, 40), 0.7, 3, 12, head)
    s.solid(around(135, 225), LIGHT, group="turn")
    s.solid(union_frags([flange, boss], 0, chain), MADE)
    s.solid(pipe([(0, 0, 8), (0, 0, 22)], 0.6, 1), LIGHT)
    return s.solid(around(135, -95, (2.1, 4.4)), LIGHT, group="turn")


def sweep():
    """A round section run along a path that rises and bends over."""
    R, lead, r = 6.5, 3.5, 2.7
    path = [(0, 0, 0)] + [(R - R * math.cos(t), 0, lead + R * math.sin(t)) for t in (math.pi / 2 * i / 14 for i in range(15))]
    path.append((R + 2.5, 0, lead + R))
    s = Scene().solid(frags_of(box(-5, -5, -1.2, 10, 10, 1.2), 0), GREY)
    s.solid(pipe(path, r, 1, 28), MADE)
    return s.solid(arrow3((R + 2.6, 0, lead + R), (R + 11, 0, lead + R), 0.65, src=2), LIGHT)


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
    """The whole block, hollowed out from the top."""
    rest, cavity = subtract(box(0, 0, 0, 12, 12, 12), [box(1.7, 1.7, 1.7, 8.6, 8.6, 12)])
    return Scene().solid(cavity, MADE, group="shell").solid(rest, GREY, group="shell", gap=0.5)


def draft():
    """A side leaned away from the upright it had, which is drawn dashed."""
    wedge = along_y([(0, 0), (13, 0), (5, 12), (0, 12)], 0, 10)
    rest, face = split(wedge, lambda i, n: n[0] > 0.01 and n[2] > 0.01)
    s = Scene().solid(rest, GREY).solid(face, MADE)
    for a, b, n in (((13, 0, 1.5), (13, 0, 12), 4), ((13, 0, 12), (6, 0, 12), 3)):
        dashed(s, a, b, n, 1.0, duty=0.55, cap="flat")
    pts = [(13 - 17.4 * math.sin(t), 0, 17.4 * math.cos(t)) for t in (math.radians(a) for a in range(-5, 33))]
    return s.solid(pipe(pts, 0.6, 3, 12, (1.7, 3.6)), LIGHT)


def thicken():
    """A thin skin given thickness along its normal."""
    def sheet(r0, r1, src):
        ring = lambda a, r: (r * math.sin(a), r * math.cos(a) - 16)
        angles = [math.radians(-30 + 60 * k / 16) for k in range(17)]
        return union_frags([along_y([ring(a, r0), ring(b, r0), ring(b, r1), ring(a, r1)], 0, 14)
                            for a, b in zip(angles, angles[1:])], src, chain)

    s = Scene().solid(sheet(14.2, 16, 0), GREY, soft=0.2)
    s.solid(sheet(16.7, 20.5, 1), MADE, gap=0.5, soft=0.3)
    return s.solid(arrow3((0, 7, 4.5), (0, 7, 14.5), 0.75, src=2), LIGHT, gap=0.6)


def emboss():
    """A letter standing out of a plate."""
    letter = [box(-4.6, 0, -6, 3.2, 1.8, 12), box(-1.4, 0, 2.9, 6.2, 1.8, 3.1), box(-1.4, 0, -1.9, 4.6, 1.8, 2.9)]
    s = Scene().solid(frags_of(box(-7.5, -2.4, -8.5, 15, 2.4, 17)), GREY)
    return s.solid(union_frags(letter, 1), MADE)


def fill_surface():
    outline = [(0, 0), (11, -2), (15, 7), (7, 14), (-1, 9)]
    inner = list(Polygon(outline).buffer(-2.2, join_style=2).exterior.coords)[:-1]
    rest, wall = subtract(prism(outline, 0, 4), [prism(inner, -1, 5)])
    s = Scene().solid(rest, GREY).solid(wall, GREY)
    return s.poly([(x, y, 4) for x, y in inner], accent=True)


def presspull():
    """One face of a block pulled out along its normal."""
    s = Scene().solid(frags_of(box(0, 0, 0, 7.5, 12, 11)), GREY)
    s.solid(frags_of(box(7.5, 0, 0, 5, 12, 11), 1), MADE, gap=0.55)
    return s.solid(arrow3((12.6, 6, 5.5), (23, 6, 5.5), 0.75, src=2), LIGHT)


def offset_face():
    s = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 6)), GREY)
    s.solid(frags_of(box(0, 0, 14, 11, 11, 1.6), 1), MADE)
    for x, y in ((1.0, 10.0), (10.0, 1.0)):
        s.solid(arrow3((x, y, 6), (x, y, 13.4), 0.6, (1.45, 3.0), src=3), LIGHT, gap=0.5)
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
    """The top of a post cast down on a plate."""
    s = Scene().solid(frags_of(box(-8, -8, 0, 16, 16, 1.2)), GREY)
    s.poly(ring(0, 0, 1.2, 5.2), accent=True, gap=0.5)
    s.solid(frags_of(cyl(0, 0, 12.5, 16, 5.2), 1), GREY)
    s.poly(ring(0, 0, 16, 5.2), accent=True, gap=0.5)
    k = 5.2 * math.sqrt(0.5)
    for x, y in ((-k, k), (k, -k)):
        dashed(s, (x, y, 11.6), (x, y, 2.2), 5, 1.0, duty=0.55, cap="flat")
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
    pencil(s, (11.6, 14.6), 52, 13, 1.75)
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
