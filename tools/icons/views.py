"""Planes, axes, view cubes, render modes and analysis tools."""

import math

from shapely import affinity
from shapely.geometry import MultiPoint, Point, Polygon
from shapely.ops import unary_union

from engine import Scene, arrow2d, box, cyl, frags_of, iso, loft, prism, rot_z, sphere, stroke, union_frags
from kit import arrow3, pipe


def pane(s, pts, accent=True, fill=0.42, w=1.5, alpha=1.0):
    s.line(pts, w, accent=accent, alpha=alpha, closed=True)
    s.poly(pts, accent=accent, alpha=fill, gap=False)
    return s


def flat(x0, y0, z, dx, dy):
    return [(x0, y0, z), (x0 + dx, y0, z), (x0 + dx, y0 + dy, z), (x0, y0 + dy, z)]


def upright(y, x0, z0, dx, dz):
    return [(x0, y, z0), (x0 + dx, y, z0), (x0 + dx, y, z0 + dz), (x0, y, z0 + dz)]


def turned(a, d, z):
    """A frame turned 45 degrees: a runs level across the screen, d toward the eye."""
    r = math.sqrt(0.5)
    return ((a + d) * r, (d - a) * r, z)


def slab(profile, d0, d1):
    return loft([turned(a, d0, z) for a, z in profile], [turned(a, d1, z) for a, z in profile])


def rect(a0, a1, z0, z1):
    return [(a0, z0), (a1, z0), (a1, z1), (a0, z1)]


def disc(x, y, r):
    return Point(x, y).buffer(r, quad_segs=24)


def planes():
    I = {}
    I["plane"] = pane(Scene(), upright(0, 0, 0, 12, 13), fill=0.45, w=2.0)

    rod = lambda z0, z1, src: frags_of(cyl(0, 0, z0, z1, 3.8), src)
    s = Scene().solid(rod(0, 8, 0), "body")
    pane(s, flat(-6.5, -6.5, 8, 13, 13), fill=0.55, w=1.6)
    s.solid(rod(8.02, 14, 1), "body")
    I["datumPlane"] = s

    side = lambda x: [(x, 0, 0), (x, 10, 0), (x, 10, 13), (x, 0, 13)]
    s = pane(Scene(), side(0), accent=False, fill=0.4, w=1.1)
    s.solid(arrow3((1.5, 5, 6.5), (17.5, 5, 6.5), 0.8), "changed")
    pane(s, side(22), fill=0.5, w=1.1)
    I["offsetPlane"] = s

    wall = lambda y, src: frags_of(box(0, y, 0, 8.5, 1.4, 11), src)
    s = Scene().solid(wall(0, 0), "body")
    pane(s, upright(8.7, 0, 0, 8.5, 11), w=1.7, fill=0.65)
    s.solid(wall(16, 1), "body")
    I["midplane"] = s

    s = pane(Scene(), upright(0, 0, 0, 14, 13), w=0.9, fill=0.4)
    for i, (x, z) in enumerate(((0, 0), (14, 0), (0, 13))):
        s.solid(frags_of(sphere(x, 0.5, z, 1.7), i), "full")
    I["planePoints"] = s
    return I


def datums():
    I = {}
    at = lambda x, r: [(x, r * math.cos(t), r * math.sin(t)) for t in (2 * math.pi * i / 40 for i in range(40))]
    s = Scene().solid(frags_of(loft(at(0, 4.8), at(11, 4.8))), "body")
    for k in range(5):
        a = -8 + 5.75 * k
        s.line([(a, 0, 0), (a + 4, 0, 0)], 1.3, accent=True, gap=0.5, cap="flat")
    I["datumAxis"] = s

    s = Scene().solid(frags_of(sphere(0, 0, 0, 3.4)), "changed")
    for u, v in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        s.line([(6.4 * u, 6.4 * v), (11 * u, 11 * v)], 1.5, gap=False)
    I["datumPoint"] = s

    s = Scene()
    for i, tip in enumerate(((0, 0, 16), (16, 0, 0), (0, 16, 0))):
        s.solid(arrow3(tuple(t / 8 for t in tip), tip, 0.75, src=i), "changed")
    # pulled toward the eye, so it covers where the axes meet
    I["origin"] = s.solid(frags_of(sphere(6, 6, 6, 2.1), 5), "full")
    return I


def view_cube():
    return rot_z(box(-5, -5, 0, 10, 10, 10), -18)


def views():
    I = {}
    c = view_cube()
    face = {k: [tuple(p) for p in c.faces[i]] for i, k in enumerate(("top", "bottom", "front", "back", "right", "left"))}
    for k in ("top", "front", "right"):
        I[f"view-{k}"] = Scene().solid(frags_of(c), "body").poly(face[k], accent=True)

    # hidden faces are seen through a glass cube, only its outline drawn
    corners = {iso(tuple(p)): tuple(p) for f in c.faces for p in f}
    hull = MultiPoint(list(corners)).convex_hull.exterior.coords
    outline = [corners[min(corners, key=lambda p: math.dist(p, q))] for q in hull]
    for k in ("back", "left", "bottom"):
        s = Scene().solid(frags_of(c), "ghost").poly(face[k], accent=True)
        s.line(outline, 1.2)
        I[f"view-{k}"] = s

    c = box(0, 0, 0, 10, 10, 10)
    s = Scene().solid(frags_of(c), "body")
    for end in ((0, 10, 10), (10, 0, 10), (10, 10, 0)):
        s.line([(10, 10, 10), end], 1.3, accent=True, gap=0.45)
    I["view-iso"] = s
    return I


def turned_cube(deg=17):
    return rot_z(box(-5, -5, 0, 10, 10, 10), deg)


def render_modes():
    I = {}
    top = [tuple(p) for p in turned_cube().faces[0]]
    bot = [(x, y, 0) for x, y, _ in top]
    far = bot[min(range(4), key=lambda i: top[i][0] + top[i][1])]
    edges = [e for i in range(4) for e in ((top[i], top[(i + 1) % 4]), (bot[i], bot[(i + 1) % 4]), (top[i], bot[i]))]
    s = Scene()
    for e in sorted(edges, key=lambda e: far not in e):
        hidden = far in e
        s.line(list(e), 1.1 if hidden else 1.6, alpha=0.5 if hidden else 1.0, gap=False)
    I["wireframe"] = s

    # half shaded, half wire: the two ways to show one body
    s = Scene().solid(frags_of(prism([(0, 0), (10, 10), (0, 10)], 0, 10)), "changed")
    for e in (((10, 10, 0), (10, 0, 0)), ((10, 0, 0), (10, 0, 10)), ((10, 0, 10), (10, 10, 10)),
              ((10, 0, 10), (0, 0, 10)), ((10, 10, 0), (10, 10, 10))):
        s.line(list(e), 1.5, gap=False)
    I["shaded"] = s

    ball = lambda kind, x0, y0, x1, y1: Scene(box=(x0, y0, x1, y1)).solid(frags_of(sphere(0, 0, 0, 6, 48, 24)), kind)

    s = ball("changed", 2.5, 2.5, 21.5, 21.5)
    s.cut(disc(12, 12, 6.8).difference(disc(13.4, 13.6, 6.6)).intersection(disc(10, 10, 5)))
    I["view-matcap"] = s

    bolt = Polygon([(17.6, 8.6), (11.4, 16.6), (15.4, 16.6), (13.4, 23), (21.6, 13.8), (17.4, 13.8), (21, 8.6)])
    I["view-realtime"] = ball("body", 1.5, 1.5, 18.5, 18.5).geom(bolt, accent=True)

    s = ball("body", 5.5, 8.8, 18.5, 21.8)
    s.geom(affinity.scale(disc(12, 21.6, 8), 1, 0.16).difference(disc(12, 15.3, 7.4)), alpha=0.4, gap=False)
    s.geom(stroke("M3 3.2L8.7 9L14.2 5.8", 1.7), accent=True)
    s.geom(arrow2d((13.4, 6.3), (20.4, 2.8), 1.7, 3.8), accent=True, gap=False)
    I["view-pathtraced"] = s
    return I


def zebra():
    """Reflected stripes bending over a ball."""
    x0, y0, r = 12, 12, 9.4
    lean, tip = math.radians(-32), math.radians(38)

    def at(f, t):
        x, y, z = math.sin(f) * math.cos(t), math.cos(f), math.sin(f) * math.sin(t)
        y, z = y * math.cos(tip) - z * math.sin(tip), y * math.sin(tip) + z * math.cos(tip)
        return x * math.cos(lean) - y * math.sin(lean), x * math.sin(lean) + y * math.cos(lean), z

    ball, bands = disc(x0, y0, r), []
    for k in range(0, 10, 2):
        for i in range(4):
            f0, f1 = (math.pi * (k + 0.5 + q / 4) / 10 for q in (i, i + 1))
            for j in range(72):
                t0, t1 = math.tau * j / 72, math.tau * (j + 1) / 72
                q = [at(*c) for c in ((f0, t0), (f0, t1), (f1, t1), (f1, t0))]
                if sum(p[2] for p in q) > 0:
                    bands.append(Polygon([(x0 + r * p[0], y0 - r * p[1]) for p in q]).buffer(0.02))
    bands = unary_union(bands).intersection(ball)
    lit = disc(x0 - r * 0.22, y0 - r * 0.28, r)
    s = Scene(flat=True).geom(ball, alpha=0.2, gap=False)
    s.geom(ball.difference(bands), alpha=0.5, gap=False)
    return s.geom(ball.difference(bands).intersection(lit), alpha=0.55, gap=False)


def overhang():
    part = [slab(rect(0, 5.5, -1, 17), 0, 5), slab([(5.5, 6), (16.5, 14), (16.5, 17), (5.5, 17)], 0, 5)]
    s = Scene().solid(union_frags(part, 0), "body")
    s.poly([turned(a, 5, z) for a, z in ((5.5, 6), (16.5, 14), (16.5, 17), (5.5, 9.4))], accent=True)
    ray = lambda k: turned(11 + 8 * k / 13.6, 2.5, 10 - 11 * k / 13.6)
    return s.solid(arrow3(ray(1.2), ray(11), 0.65, src=5), "full")


def analysis():
    I = {"zebra": zebra(), "draftAnalysis": overhang()}

    n = 15
    s = Scene().solid(frags_of(box(0, 0, 0, 7.5, n, 2.2)), "body")
    for i in range(1, 8):
        y = i * n / 8
        s.knock([(8.2, y, 2.2), (7.5 - (3.8 if i % 2 == 0 else 2.2), y, 2.2)], 0.7)
    for y in (0.3, n - 0.3):
        s.line([(9.8, y, 0), (15.4, y, 0)], 0.9, accent=True, gap=False)
    I["measure"] = s.solid(arrow3((12.8, 0.8, 0), (12.8, n - 0.8, 0), 0.45, (1.25, 3.0), src=3, both=True), "changed", gap=False)

    n, L = 16, 17.0
    bend = lambda a: -7.5 * (a / L) ** 2
    s = Scene().solid(frags_of(slab(rect(-3, 0, -9, 8), 0, 6)), "body")
    ends = [L * i / n for i in range(n + 1)]
    segs = [slab([(a, bend(a)), (b, bend(b)), (b, bend(b) + 5), (a, bend(a) + 5)], 1, 5) for a, b in zip(ends, ends[1:])]
    s.solid(union_frags(segs, 1, lambda i, j: abs(i - j) == 1), "body")
    # stress colors, hottest at the fixed root
    for i0, i1, alpha in ((0, 4, 1.0), (4, 8, 0.66), (8, 12, 0.34)):
        xs = ends[i0:i1 + 1]
        for d0, h0, h1 in ((5, 0, 5), (1, 5, 5)):
            s.poly([turned(a, d0, bend(a) + h0) for a in xs] + [turned(a, 5, bend(a) + h1) for a in xs[::-1]],
                   accent=True, alpha=alpha if h0 == 0 else alpha * 0.8, gap=False)
    s.solid(arrow3(turned(L - 2, 3, 12), turned(L - 2, 3, bend(L - 2) + 5.4), 0.8, src=4), "full")
    I["stress"] = s
    return I


def checker_ball(cx, cy, r):
    """A material preview: a checkered ball, drawn flat so that the cells meet without gaps."""
    a, b = math.radians(-24), math.radians(28)

    def tilt(u, v):
        t, f = math.tau * u / 48, math.pi * v / 24
        x, y, z = math.sin(f) * math.cos(t), math.cos(f), math.sin(f) * math.sin(t)
        x, z = x * math.cos(a) - z * math.sin(a), x * math.sin(a) + z * math.cos(a)
        return x, y * math.cos(b) - z * math.sin(b), y * math.sin(b) + z * math.cos(b)

    cells = []
    for i in range(48):
        for j in range(24):
            q = [tilt(*c) for c in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
            if (i // 8 + j // 6) % 2 == 0 and sum(p[2] for p in q) > 0:
                cells.append(Polygon([(cx + r * p[0], cy - r * p[1]) for p in q]).buffer(0.02))
    ball = disc(cx, cy, r)
    checks = unary_union(cells).intersection(ball)
    lit = disc(cx - r * 0.25, cy - r * 0.3, r)
    s = Scene(flat=True)
    s.geom(ball, alpha=0.4, gap=False).geom(ball.intersection(lit).difference(checks), alpha=0.4, gap=False)
    s.geom(checks.difference(lit), accent=True, alpha=0.6, gap=False)
    return s.geom(checks.intersection(lit), accent=True, gap=False)


def things():
    I = {}

    def bar(p, q, rad, d0, d1):
        ang = math.atan2(q[1] - p[1], q[0] - p[0])
        pts = []
        for c, a0 in ((q, -90), (p, 90)):
            for k in range(13):
                t = ang + math.radians(a0 + 15 * k)
                pts.append((c[0] + rad * math.cos(t), c[1] + rad * math.sin(t)))
        return slab(pts, d0, d1)

    def pin(rad, d0, d1):
        return slab([(rad * math.cos(t), rad * math.sin(t)) for t in (2 * math.pi * i / 32 for i in range(32))], d0, d1)

    s = Scene().solid(frags_of(bar((0, 0), (14, 0), 2.6, 0, 3)), "body")
    s.solid(frags_of(bar((0, 0), (0, 14), 2.6, 3, 6), 1), "changed")
    s.solid(frags_of(pin(2.0, 6, 8), 2), "full")
    s.knock([turned(14, 3, 0)], 2.2)
    s.knock([turned(0, 6, 14)], 2.2)
    arc = [turned(10.4 * math.cos(t), 3, 10.4 * math.sin(t)) for t in (math.radians(72 - 43 * k / 30) for k in range(31))]
    s.solid(pipe(arc, 0.6, 7, head=(1.6, 3.4)), "full")
    I["mechanism"] = s

    I["material"] = checker_ball(12, 12, 9.6)

    board = affinity.rotate(affinity.scale(disc(12, 11, 1), 10.4, 8.6), -20, origin=(12, 11))
    board = board.difference(disc(20.4, 18.2, 4.4)).difference(disc(15.6, 14.4, 2.0))
    s = Scene(flat=True).geom(affinity.translate(board, 0, 1.8), alpha=0.28, gap=False)
    s.geom(board, alpha=0.5, gap=False)
    for x, y, accent, alpha in ((6.2, 13.4, True, 0.55), (6.8, 7.8, True, 1.0), (12.2, 6.0, False, 1.0), (17.4, 8.4, True, 1.0),
                                (9.8, 16.4, False, 1.0)):
        s.geom(disc(x, y, 2.1), accent=accent, alpha=alpha)
    I["componentColors"] = s
    I["filament"], I["magnet"] = spool(), magnet()
    return I


def spool():
    wheel = lambda x0, x1, r: loft(*[[(x, r * math.cos(t), r * math.sin(t)) for t in (math.tau * i / 48 for i in range(48))]
                                     for x in (x0, x1)])
    hub = wheel(-3, 14, 2.3)
    s = Scene()
    s.solid(frags_of(wheel(0, 1.5, 7.6), 0), "body").solid(frags_of(wheel(1.5, 9, 5.9), 1), "changed")
    front = wheel(9, 10.5, 7.6)
    return s.solid(frags_of(front, 2, keep_out=[hub]) + frags_of(hub, 3, keep_in=[front], flip=True), "body")


def magnet():
    """A horseshoe standing on its bend, its poles up."""
    r0, r1, leg, deep = 3.4, 7.8, 6.5, 4.6
    face = lambda pts, x0=0, x1=deep: loft(*[[(x, -u, z) for u, z in pts] for x in (x0, x1)])
    at = lambda r, t: (r * math.cos(t), r * math.sin(t))
    turns = [math.pi + math.pi * k / 24 for k in range(25)]
    bend = [face([at(r0, a), at(r1, a), at(r1, b), at(r0, b)]) for a, b in zip(turns, turns[1:])]
    s = Scene()
    legs = [face([(u, 0), (u + r1 - r0, 0), (u + r1 - r0, leg - 3.6), (u, leg - 3.6)]) for u in (-r1, r0)]
    s.solid(union_frags(bend + legs, 0), "body", group="magnet")
    for i, u in enumerate((-r1, r0)):
        s.solid(frags_of(face([(u, leg - 3.6), (u + r1 - r0, leg - 3.6), (u + r1 - r0, leg), (u, leg)]), 1 + i), "changed", group="poles", gap=0.5)
    return s


def build():
    I = {}
    for part in (planes(), datums(), views(), render_modes(), analysis(), things()):
        I.update(part)
    return {f"app/{k}": v for k, v in I.items()}
