"""Planes, axes, view cubes, render modes and analysis tools."""

import math

from shapely import affinity
from shapely.geometry import MultiPoint, Point, Polygon
from shapely.ops import unary_union

from engine import Scene, arrow2d, box, cyl, frags_of, iso, loft, prism, rot_z, sphere, stroke, union_frags
from kit import curved_arrow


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
    s = pane(Scene(), side(0), accent=False, fill=0.4, w=1.7)
    s.arrow((1.5, 5, 6.5), (16.5, 5, 6.5), w=2.4, head=5.4)
    pane(s, side(22), fill=0.5, w=1.8)
    I["offsetPlane"] = s

    wall = lambda y, src: frags_of(box(0, y, 0, 8.5, 1.4, 11), src)
    s = Scene().solid(wall(0, 0), "body")
    pane(s, upright(8.7, 0, 0, 8.5, 11), w=1.7, fill=0.65)
    s.solid(wall(16, 1), "body")
    I["midplane"] = s

    s = pane(Scene(), upright(0, 0, 0, 16, 14), w=1.6, fill=0.45)
    for x, z in ((2.8, 2.8), (13.4, 4.4), (5.6, 11.4)):
        s.line([(x, 0, z)], 3.2)
    I["planePoints"] = s
    return I


def datums():
    I = {}
    at = lambda x, r: [(x, r * math.cos(t), r * math.sin(t)) for t in (2 * math.pi * i / 40 for i in range(40))]
    s = Scene().solid(frags_of(loft(at(0, 4.8), at(11, 4.8))), "body")
    for a, b in ((-8, -1.5), (1.5, 6.5), (8.6, 9.6), (11, 19)):
        s.line([(a, 0, 0), (b, 0, 0)], 2.3, accent=True, gap=False, cap="flat")
    I["datumAxis"] = s

    s = Scene().solid(frags_of(sphere(0, 0, 0, 3.9)), "changed")
    r = math.sqrt(0.5)
    for k in (-1, 1):
        s.line([(k * 6.2 * r, -k * 6.2 * r, 0), (k * 11 * r, -k * 11 * r, 0)], 2.2, gap=False)
        s.line([(0, 0, k * 6.2), (0, 0, k * 11)], 2.2, gap=False)
    I["datumPoint"] = s

    s = Scene()
    for tip in ((0, 0, 17), (17, 0, 0), (0, 17, 0)):
        s.arrow((0, 0, 0), tip, w=2.4, head=4.4)
    s.line([(0, 0, 0)], 4.2, gap=False)
    I["origin"] = s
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
        s.line([(10, 10, 10), end], 2.5, accent=True, gap=False)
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
    s.geom(stroke("M3 3.2L8.7 9L14.2 5.8", 2.2), accent=True)
    s.geom(arrow2d((13.4, 6.3), (20.4, 2.8), 2.2, 4.6), accent=True, gap=False)
    I["view-pathtraced"] = s
    return I


def zebra():
    height = lambda x: 2.7 * math.sin(2 * math.pi * x / 17)
    xs = [i * 0.5 for i in range(35)]
    segs = []
    for a, b in zip(xs, xs[1:]):
        sec = lambda y: [(a, y, height(a) - 2.4), (b, y, height(b) - 2.4), (b, y, height(b)), (a, y, height(a))]
        segs.append(loft(sec(0), sec(16)))
    s = Scene().solid(union_frags(segs, 0, lambda i, j: abs(i - j) == 1), "full")
    for y in (1.2, 6.6, 12.0):
        s.poly([(x, y, height(x)) for x in xs] + [(x, y + 2.8, height(x)) for x in xs[::-1]], accent=True, gap=False)
    return s


def overhang():
    part = [slab(rect(0, 5.5, -1, 17), 0, 5), slab([(5.5, 6), (16.5, 14), (16.5, 17), (5.5, 17)], 0, 5)]
    s = Scene().solid(union_frags(part, 0), "body")
    s.poly([turned(a, 5, z) for a, z in ((5.5, 6), (16.5, 14), (16.5, 17), (5.5, 9.4))], accent=True)
    s.arrow(turned(11.8, 5, 7.6), turned(11.8, 5, -1), w=2.4, head=4.8)
    return s


def curvature():
    ctrl = ((0, 0), (7, 1.5), (12, -0.5), (12.6, -10))

    def bez(t):
        a, b = (1 - t) ** 3, 3 * (1 - t) ** 2 * t
        c, d = 3 * (1 - t) * t * t, t ** 3
        return tuple(a * ctrl[0][k] + b * ctrl[1][k] + c * ctrl[2][k] + d * ctrl[3][k] for k in (0, 1))

    def off(t, h):
        p, q = bez(max(0.0, t - 1e-3)), bez(min(1.0, t + 1e-3))
        L = math.dist(p, q)
        return (bez(t)[0] - (q[1] - p[1]) / L * h, bez(t)[1] + (q[0] - p[0]) / L * h)

    comb = lambda t: off(t, 0.3 + 9.2 * math.exp(-((t - 0.62) / 0.27) ** 2))
    face = lambda p: turned(p[0], 3, p[1])
    ts = [i / 40 for i in range(41)]
    segs = [slab([bez(a), bez(b), off(b, -2.8), off(a, -2.8)], 0, 3) for a, b in zip(ts, ts[1:])]
    s = Scene().solid(union_frags(segs, 0, lambda i, j: abs(i - j) == 1), "body")
    for t in (0.14, 0.31, 0.47, 0.62, 0.77, 0.9):
        s.line([face(bez(t)), face(comb(t))], 1.15, accent=True, gap=False)
    s.line([face(comb(t)) for t in ts], 1.3, accent=True, gap=False)
    return s


def analysis():
    I = {"zebra": zebra(), "draftAnalysis": overhang(), "curvature": curvature()}

    s = Scene().solid(frags_of(box(0, 0, 0, 7, 7, 8.5)), "body").solid(frags_of(box(0, 0, 8.55, 7, 7, 8.5), 1), "changed")
    for z in (0, 17):
        s.line([turned(5.8, 4.9, z), turned(13, 4.9, z)], 1.4, accent=True, gap=False)
    a, b = turned(10, 4.9, 0.6), turned(10, 4.9, 16.4)
    s.arrow(turned(10, 4.9, 8.5), a, w=2.0, head=4.0)
    s.arrow(turned(10, 4.9, 8.5), b, w=2.0, head=4.0)
    I["thicknessTotal"] = s

    s = Scene().solid(frags_of(box(1.5, 2, 0, 8, 15, 4)), "body")
    ruler = box(3, -1, 6, 5.6, 21, 1.4)
    s.solid(frags_of(ruler, 1), "changed")
    for i in range(1, 8):
        y = -1 + i * 2.625
        s.knock([(8.6, y, 7.4), (8.6 - (3.0 if i % 2 == 0 else 1.9), y, 7.4)], 0.85)
    I["measure"] = s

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
    s.arrow(turned(L - 2, 3, 12), turned(L - 2, 3, bend(L - 2) + 5.8), w=2.4, head=4.6, accent=False)
    I["stress"] = s
    return I


def checker_ball(cx, cy, r):
    """A material preview: a checkered ball on a puck, drawn flat so that the cells meet without gaps."""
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
    puck = affinity.scale(disc(cx, 0, 6.2), 1, 0.34, origin=(cx, 0))
    low = affinity.translate(puck, 0, 20.4).union(affinity.translate(puck, 0, 19.2))
    s = Scene(flat=True).geom(low.difference(ball.buffer(0.8)), alpha=0.4, gap=False)
    s.geom(affinity.translate(puck, 0, 19.2).difference(ball.buffer(0.8)), alpha=0.35, gap=False)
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
    arc = [turned(8.0 * math.cos(t), 4, 8.0 * math.sin(t)) for t in (math.radians(118 + 204 * k / 30) for k in range(31))]
    curved_arrow(s, arc, w=2.0, head=4.6)
    # without this the head clears a gap in its own shaft
    s.els[-1]["gap"] = False
    I["mechanism"] = s

    I["material"] = checker_ball(12, 10.2, 8.6)

    board = affinity.rotate(affinity.scale(disc(12, 11, 1), 10.4, 8.6), -20, origin=(12, 11))
    board = board.difference(disc(20.4, 18.2, 4.4)).difference(disc(15.6, 14.4, 2.0))
    s = Scene(flat=True).geom(affinity.translate(board, 0, 1.8), alpha=0.28, gap=False)
    s.geom(board, alpha=0.5, gap=False)
    for x, y, accent, alpha in ((6.2, 13.4, True, 0.55), (6.8, 7.8, True, 1.0), (12.2, 6.0, False, 1.0), (17.4, 8.4, True, 1.0),
                                (9.8, 16.4, False, 1.0)):
        s.geom(disc(x, y, 2.1), accent=accent, alpha=alpha)
    I["componentColors"] = s
    return I


def build():
    I = {}
    for part in (planes(), datums(), views(), render_modes(), analysis(), things()):
        I.update(part)
    return {f"app/{k}": v for k, v in I.items()}
