"""Feature tools: what the tool makes is the accent, the body it works on stays in the ink tones."""

import math

from shapely.geometry import Point, Polygon

from engine import Scene, Solid, box, cyl, frags_of, iso, loft, prism, ring, shade, stroke, union_frags, visible
from kit import arrow3, hoop, pipe, rounded, turn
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


def tube():
    """An elbow of a hollow pipe, both of its open ends turned to the eye."""
    R, r, bore, far = 6.5, 4.2, 2.7, 13
    bend = [(R - R * math.cos(t), 0, R - R * math.sin(t)) for t in (math.pi / 2 * i / 14 for i in range(15))]
    wall = pipe([(0, 0, far), *bend, (far, 0, 0)], r, 0, 28)
    for f in wall:
        if max(f.n) > 0.999 and abs(f.d - far) < 1e-6:
            f.region = f.region.difference(Point(0, 0).buffer(bore))
    s = Scene().solid(wall, MADE, group="tube")
    for k, axis in enumerate(((0, 0, 1), (1, 0, 0)), 1):
        ends = (tuple(a * d for a in axis) for d in (far - 6, far))
        s.solid(frags_of(loft(*(hoop(p, axis, bore, 32)[0] for p in ends)), k, flip=True), MADE, concave=True, group="tube")
    return s


def in_space(spots, r=1.5, n=9, src=1):
    """A round line through spots of the ground and up, bent smoothly at each."""
    p = [spots[0], *spots, spots[-1]]
    mid = lambda a, b, c, d, t: tuple(
        0.5 * (2 * q + (s - o) * t + (2 * o - 5 * q + 4 * s - u) * t * t + (3 * q - o - 3 * s + u) * t ** 3)
        for o, q, s, u in zip(a, b, c, d))
    line = [mid(*p[i:i + 4], k / n) for i in range(len(p) - 3) for k in range(n)] + [spots[-1]]
    return pipe(line, r, src, 16)


def curve():
    """A line that leaves the ground, with the points it runs through."""
    spots = [(*at(u, v, 9), 9) for u, v in ((-9, 8), (-5.6, -3.6), (0, 0), (5.6, 3.6), (9, -8))]
    s = Scene().solid(in_space(spots), MADE)
    for spot in spots[::2]:
        s.part(ball(*iso(spot), 2.9), LIGHT)
    return s


def crossed():
    """A post cut by a slanted plane, and the line where the two meet."""
    r, tilt = 6.2, 0.75
    s = Scene().solid(frags_of(cyl(0, 0, 0, 19, r)), GREY)
    ring = [(r * math.cos(a), r * math.sin(a), 9.5 + tilt * r * (math.sin(a) - math.cos(a)) / math.sqrt(2))
            for a in (math.tau * i / 40 for i in range(41))]
    return s.solid(pipe(ring, 1.5, 1, 14), MADE)


def bridged():
    """Two blocks apart, and the bend that joins their edges."""
    half = lambda x: frags_of(box(x - 3.5, -3.5, 0, 7, 7, 7))
    s = Scene().solid(half(-8), GREY).solid(half(8), GREY)
    span = [(-8 * math.cos(t), 0, 7.5 + 9 * math.sin(t) ** 0.8) for t in (math.pi * i / 24 for i in range(25))]
    return s.solid(pipe(span, 1.7, 1, 16), MADE)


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


def smoothed(points, faces, rounds):
    """Catmull-Clark subdivision of a closed cage, its quads split so that every face is flat."""
    for _ in range(rounds):
        mid = lambda ids: [sum(points[i][k] for i in ids) / len(ids) for k in range(3)]
        centers = [mid(f) for f in faces]
        beside = {}
        for n, f in enumerate(faces):
            for i, a in enumerate(f):
                beside.setdefault(tuple(sorted((a, f[(i + 1) % len(f)]))), []).append(n)
        out = []
        for v, p in enumerate(points):
            own = [centers[n] for n, f in enumerate(faces) if v in f]
            ends = [mid(e) for e in beside if v in e]
            m, avg = len(own), lambda l, k: sum(q[k] for q in l) / len(l)
            out.append([(avg(own, k) + 2 * avg(ends, k) + (m - 3) * p[k]) / m for k in range(3)])
        at_face = len(out)
        out += centers
        at_edge = {}
        for e, ns in beside.items():
            at_edge[e] = len(out)
            out.append([(points[e[0]][k] + points[e[1]][k] + sum(centers[n][k] for n in ns)) / 4 for k in range(3)])
        quads = []
        for n, f in enumerate(faces):
            for i, a in enumerate(f):
                on, back = at_edge[tuple(sorted((a, f[(i + 1) % len(f)])))], at_edge[tuple(sorted((a, f[i - 1])))]
                quads.append([a, on, at_face + n, back])
        points, faces = out, quads
    return points, faces


def freeform():
    """A smooth body with one point pulled out of it."""
    n, h = 21, 9
    ids, points, faces = {}, [], []

    def put(i, j, k):
        if (i, j, k) not in ids:
            ids[i, j, k] = len(points)
            points.append([i * n / 2, j * n / 2, k * h / 2])
        return ids[i, j, k]

    for a in range(2):
        for b in range(2):
            q = [(a, b), (a + 1, b), (a + 1, b + 1), (a, b + 1)]
            faces.append([put(i, j, 2) for i, j in q])
            faces.append([put(i, j, 0) for i, j in q[::-1]])
            faces.append([put(i, 0, k) for i, k in q])
            faces.append([put(i, 2, k) for i, k in q[::-1]])
            faces.append([put(0, i, k) for i, k in q[::-1]])
            faces.append([put(2, i, k) for i, k in q])
    points[ids[1, 1, 2]] = [n / 2 + 3, n / 2 - 3, h + 13]
    curves = [[(1, 1, 2), (2, 1, 2), (2, 1, 1), (2, 1, 0)], [(1, 1, 2), (1, 2, 2), (1, 2, 1), (1, 2, 0)]]
    curves = [[ids[p] for p in c] for c in curves]
    pulled = ids[1, 1, 2]
    fine, quads = smoothed(points, faces, 3)
    beside = {}
    for a, b, c, d in quads:
        for p, q in ((a, b), (b, c), (c, d), (d, a)):
            beside.setdefault(p, set()).add(q)

    def along(a, b):
        """The refined edge from a to b: from every point on, the one nearest to straight ahead."""
        old, now, way = None, a, [a]
        while now != b and len(way) < 9:
            ahead = min((q for q in beside[now] if q not in way), key=lambda q: math.dist(points[b], fine[q]) if old is None
                        else -sum((fine[q][k] - fine[now][k]) * (fine[now][k] - fine[old][k]) for k in range(3))
                        / math.dist(fine[q], fine[now]))
            old, now = now, ahead
            way.append(now)
        return way

    solid = Solid([t for a, b, c, d in quads for t in ([fine[a], fine[b], fine[c]], [fine[a], fine[c], fine[d]])])
    frags = frags_of(solid)
    part = shade(frags, [g.buffer(0) for g in visible(frags)])

    def close(g):
        return g.buffer(1.0, quad_segs=10).buffer(-1.0, quad_segs=10)

    part["sil"] = close(part["sil"])
    part["tones"] = {t: close(g) for t, g in part["tones"].items()}
    part["srcs"] = []
    s = Scene().part(part, MADE)
    for c in curves:
        way = [c[0]]
        for a, b in zip(c, c[1:]):
            way += along(a, b)[1:]
        s.knock([fine[p] for p in way], 0.55)
    tip = fine[pulled]
    s.solid(arrow3(tip, (*tip[:2], tip[2] + 13), 1.15, (2.8, 5.2), src=2), LIGHT)
    return s.part(ball(*iso(tip), 2.5), LIGHT)


def build():
    return {
        "app/extrude": extrude(),
        "app/revolve": revolve(),
        "app/sweep": sweep(),
        "app/pipe": tube(),
        "app/curve": curve(),
        "app/curveCross": crossed(),
        "app/curveBridge": bridged(),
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
        "app/freeform": freeform(),
    }
