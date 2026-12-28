"""The hole, thread, hardware, printing toolbox and plugin icons."""

import math

from shapely.geometry import Polygon
from shapely.ops import unary_union

from engine import (BODY, C30, FULL, Scene, box, cone, cyl, frags_of, iso, loft, over, prism, shade, sphere, tinted,
                    union_frags, visible)
from kit import hexagon
from solids import split, subtract

# Screen facing things are turned off the 45 degree view, so one side face stays visible and they keep their depth.
NX, NY = math.cos(math.radians(26)), math.sin(math.radians(26))
S = math.sqrt(0.5)


def F(u, v, z):
    """u runs right, v toward the eye."""
    return (u * NY + v * NX, v * NY - u * NX, z)


def tipped(deg):
    """Tips the top toward the eye, so a flat ring or hole opens up."""
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))

    def turn(p):
        a, b = (p[0] + p[1]) / 2, (p[0] - p[1]) / 2
        a, z = a * c + p[2] * s * math.sqrt(0.5), p[2] * c - a * s * math.sqrt(2)
        return (a + b, a - b, z)

    return turn


def tilt(solid, deg):
    return solid.moved(tipped(deg))


def fprism(pts, z0, z1):
    return prism(pts, z0, z1).moved(lambda p: F(*p))


def slab(profile, v0, v1):
    """A convex (u, z) profile run toward the eye."""
    return loft([F(u, v0, z) for u, z in profile], [F(u, v1, z) for u, z in profile])


def oblique(sx, sy):
    """The front face stays a true rectangle and depth, v below zero, runs up and right."""
    def at(u, v, z):
        x, y = (u - sx * v) / (2 * C30), sy * v
        return (x + y, y - x, z)

    return at


FLAT, DEEP = oblique(0.55, 0.45), oblique(0.4, 0.55)


def oslab(profile, v0, v1, at=FLAT):
    return loft([at(u, v0, z) for u, z in profile], [at(u, v1, z) for u, z in profile])


def turned(z0, z1, r0, r1=None, n=40):
    """An upright cylinder or cone on the DEEP section face."""
    def ring(z, r):
        return [DEEP(r * math.cos(2 * math.pi * i / n), r * math.sin(2 * math.pi * i / n), z) for i in range(n)]

    return loft(ring(z0, r0), ring(z1, r0 if r1 is None else r1))


def arc2(cu, cz, r, a0, a1, n=24):
    turn = [math.radians(a0 + (a1 - a0) * i / n) for i in range(n + 1)]
    return [(cu + r * math.cos(t), cz + r * math.sin(t)) for t in turn]


# The helpers below draw in screen units, x right and y down.
def P(x, y):
    q = x / (2 * C30)
    return (q, -q, -y)


def ellipse(cx, cy, a, b, n=48, a0=0.0, a1=2 * math.pi):
    return [(cx + a * math.cos(a0 + (a1 - a0) * i / n), cy + b * math.sin(a0 + (a1 - a0) * i / n)) for i in range(n)]


def turn_line(cx, r, y, drop, n=24):
    """The near half of one turn round an upright rod, falling by drop."""
    return [(cx - r * math.cos(t), y + r * 0.34 * math.sin(t) - drop * t / math.pi)
            for t in (math.pi * i / n for i in range(n + 1))]


def paint(s, g, a, accent=False, gap=False):
    for q in getattr(g, "geoms", [g]):
        if q.geom_type != "Polygon" or q.area <= 0.05:
            continue
        if q.interiors:
            x = q.interiors[0].centroid.x
            for x0, x1 in ((-999, x), (x, 999)):
                half = Polygon([(x0, -999), (x1, -999), (x1, 999), (x0, 999)])
                paint(s, q.intersection(half), a, accent, gap)
            continue
        s.poly([P(*c) for c in list(q.exterior.coords)[:-1]], accent=accent, alpha=a, gap=gap)
    return s


def flush(s, body, changed):
    """Body and accent faces hiding each other, with no gap where they meet."""
    frags = body + changed
    seen = [g.buffer(0) for g in visible(frags)]
    weld = lambda gs: unary_union(gs).buffer(0.02).buffer(-0.02)
    paint(s, weld(seen), 0.001, gap=True)
    n = len(body)
    for tint, fr, gs, accent in ((BODY, frags[:n], seen[:n], False), (FULL, frags[n:], seen[n:], True)):
        low = 0.0
        for t in sorted({f.tone() for f in fr}):
            a = tinted(tint, t)
            paint(s, weld([g for f, g in zip(fr, gs) if f.tone() >= t]), over(low, a), accent)
            low = a
    return s


def thread(s, y0, y1, R, r, pitch, chamfer):
    lit, dim = [], []
    for k in range(-1, int((y1 - y0) / pitch) + 3):
        y = y0 + pitch * k
        crest = turn_line(0, R, y, pitch / 2)
        lit.append(Polygon(turn_line(0, r, y - pitch / 2, pitch / 2) + crest[::-1]).buffer(0))
        dim.append(Polygon(crest + turn_line(0, r, y + pitch / 2, pitch / 2)[::-1]).buffer(0))
    end = turn_line(0, R - chamfer, y1, 0)[::-1]
    keep = Polygon([*turn_line(0, R, y0, 0), (R, y1 - chamfer), *end, (-R, y1 - chamfer)]).buffer(0)
    sil = unary_union(lit + dim).intersection(keep).buffer(0.03).buffer(-0.03)
    paint(s, sil, 0.45, True)
    return paint(s, unary_union(lit).intersection(sil), over(0.45, 1.0), True)


def drillbit(s, y0, y1, r, tip, pitch):
    body = Polygon([*ellipse(0, y0, r, r * 0.34, 25, math.pi, 2 * math.pi + math.pi / 25),
                    (r, y1), (0, y1 + tip), (-r, y1)]).buffer(0)

    def edge(y):
        return [(-r - 0.1 + (2 * r + 0.2) * i / 16, y - pitch * 0.5 * i / 16 + 1.3 * math.sin(math.pi * i / 16))
                for i in range(17)]

    flutes = [Polygon(edge(y) + edge(y + pitch * 0.5)[::-1]).buffer(0) for y in (y0 + pitch * k for k in range(-2, 5))]
    paint(s, body, 0.45, gap=True)
    paint(s, unary_union(flutes).intersection(body), over(0.45, 1.0))
    return paint(s, Polygon(ellipse(0, y0, r, r * 0.34)), 0.6)


def insert(s, y0, R, h=3.8, g=1.2, ribs=4):
    """A heat-set insert: two collars with coarse straight ribs, a groove between them and a dark bore."""
    e = 0.34

    def can(ya, yb, q):
        far = ellipse(0, ya, q, q * e, 25, math.pi, 2 * math.pi + math.pi / 24)
        near = ellipse(0, yb, q, q * e, 25, 0, math.pi + math.pi / 24)
        return Polygon(far + near).buffer(0)

    cans = [can(y0, y0 + h, R), can(y0 + h + g, y0 + 2 * h + g, R)]
    paint(s, unary_union(cans + [can(y0 + h, y0 + h + g, R * 0.75)]), 0.5, gap=True)
    step = 2 * R / ribs
    bars = [Polygon([(x, y0 - 3), (x + step * 0.55, y0 - 3), (x + step * 0.55, y0 + 3 * h), (x, y0 + 3 * h)])
            for x in (-R + step * (k + 0.25) for k in range(ribs))]
    paint(s, unary_union(bars).intersection(unary_union(cans)), 0.8)
    paint(s, Polygon(ellipse(0, y0, R, R * e)), 0.95)
    for k in (0.36, 0.14):
        s.knock([P(*c) for c in ellipse(0, y0, R * k, R * k * e, 36)], R * e * 0.66, closed=True)
    return s


def section(cutters):
    """The deep block the hole icons share, cut in half through the hole's axis."""
    blk = oslab([(-8, 0), (8, 0), (8, 10.5), (-8, 10.5)], -10, 0, DEEP)
    return subtract(blk, cutters)


def cut_block(cutters):
    rest, cut = section(cutters)
    return Scene().solid(rest, "body").solid(cut, "changed")


def holes():
    I = {}
    I["app/holeSimple"] = cut_block([turned(-1, 12, 3.4)])
    I["app/holeCounterbore"] = cut_block([turned(6.4, 14, 5.0), turned(-1, 12, 2.2)])
    I["app/holeCountersink"] = cut_block([turned(7.1, 10.52, 2.2, 5.6), turned(-1, 12, 2.2)])
    I["app/holeInsert"] = insert(cut_block([turned(4.0, 14, 4.4), turned(-1, 5, 2.6)]), -17.0, 4.6)

    rest, cut = subtract(box(-7, -7, 0, 14, 14, 5), [cyl(0, 0, -1, 9, 4.8)])
    I["app/hole"] = drillbit(Scene().solid(rest, "body").solid(cut, "changed"), -18.5, -8.5, 3.2, 2.8, 6.5)

    R = 5.0
    s = Scene()
    shank = Polygon([(-R, 0), *turn_line(0, R, 6.6, 0), (R, 0)]).buffer(0)
    cap = Polygon(ellipse(0, 0, R, R * 0.34))
    side = shank.difference(cap)
    paint(s, side, 0.36)
    paint(s, side.intersection(Polygon([(-R, -9), (R * 0.35, -9), (R * 0.35, 29), (-R, 29)])), over(0.36, 0.52))
    paint(s, cap, 0.75)
    I["app/thread"] = thread(s, 6.6, 21.6, R, 3.3, 3.0, 1.4)
    return I


def bored(solids, hole, src):
    """Faces of a union with a hole taken out of it."""
    out = []
    for i, p in enumerate(solids):
        others = [(o, -1e-6 if j < i else 1e-6) for j, o in enumerate(solids) if j != i]
        out += frags_of(p, src, keep_out=others + [hole])
    return out


def fasteners():
    def hexa(x, y, r, h):
        px = P(x, 0)
        return prism(hexagon(px[0], px[1], r, 15), -y, h - y)

    R = 3.6
    s = Scene().solid(frags_of(hexa(0, 0, 6.2, 4.2)), "changed")
    paint(s, Polygon([(-R, 2.4), *turn_line(0, R, 6.4, 0), (R, 2.4)]), 0.56, True, gap=True)
    thread(s, 6.4, 19, R, R - 1.0, 2.9, 0.9)
    x, y = P(11.0, 0)[:2]
    rest, cut = subtract(hexa(11.0, 15.0, 5.6, 3.8), [cyl(x, y, -17, -9, 2.8)])
    return s.solid(rest, "body").solid(cut, "body")


def gear():
    def tooth(a):
        return prism([(r * math.cos(a) - w * math.sin(a), r * math.sin(a) + w * math.cos(a))
                      for r, w in ((5.4, -1.45), (8.2, -0.85), (8.2, 0.85), (5.4, 1.45))], 0, 4.0)

    hub = cyl(0, 0, 4.0, 7.2, 3.6)
    wheel = [cyl(0, 0, 0, 4.0, 6.0)] + [tooth(math.radians(9 + 36 * i)) for i in range(10)] + [hub]
    hole = cyl(0, 0, -1, 12, 1.9)
    s = Scene().solid(bored(wheel, hole, 0), "changed")
    return s.solid(frags_of(hole, 1, keep_in=[hub], flip=True), "body")


def bearing():
    def ring(r0, r1, src):
        outer, hole = tilt(cyl(0, 0, 0, 3, r1, 32), 25), tilt(cyl(0, 0, -2, 6, r0, 32), 25)
        return frags_of(outer, src, keep_out=[hole]) + frags_of(hole, src + 1, keep_in=[outer], flip=True)

    s = Scene().solid(ring(7.4, 9.3, 0), "body").solid(ring(1.7, 4.4, 10), "body")
    for i in range(5):
        t = 2 * math.pi * i / 5 + math.radians(45)
        ball = sphere(5.9 * math.cos(t), 5.9 * math.sin(t), 2.4, 2.2, 18, 10)
        s.solid(frags_of(tilt(ball, 25), 20 + i), "changed")
    return s


def hardware():
    return {"screws/fasteners": fasteners(), "gears/gear": gear(), "gears/pulley": pulley(),
            "gears/bearing": bearing()}


def pulley():
    """Two pulleys on the right face plane, +y running to the left, with the belt around both."""
    big, small, gap, left = 5.6, 3.0, 12.0, -5.0
    lean = math.asin((big - small) / gap)
    ends = ((left, big, math.pi / 2 - lean, 3 * math.pi / 2 + lean), (left + gap, small, -math.pi / 2 + lean, math.pi / 2 - lean))

    def side(profile, x0, x1):
        return loft([(x0, -u, z) for u, z in profile], [(x1, -u, z) for u, z in profile])

    def loop(grow, n=16):
        return [(cu + (r + grow) * math.cos(a0 + (a1 - a0) * k / n), (r + grow) * math.sin(a0 + (a1 - a0) * k / n))
                for cu, r, a0, a1 in ends for k in range(n + 1)]

    inner, outer = loop(0), loop(1.6)
    n = len(inner)
    segs = [side([inner[i], outer[i], outer[(i + 1) % n], inner[(i + 1) % n]], -1.3, 1.3) for i in range(n)]
    s = Scene().solid(union_frags(segs, 0, lambda i, j: abs(i - j) in (1, n - 1)), "body")

    def disc(cu, r, x0, x1):
        return side([(cu + r * math.cos(2 * math.pi * i / 40), r * math.sin(2 * math.pi * i / 40)) for i in range(40)], x0, x1)

    for i, (cu, r) in enumerate(((left, big), (left + gap, small))):
        wheel, hole = disc(cu, r - 0.2, -1.3, 1.7), disc(cu, r * 0.36, -5, 6)
        s.solid(frags_of(wheel, 1 + i, keep_out=[hole]) + frags_of(hole, 5 + i, keep_in=[wheel], flip=True), "changed")
    return s


def plate(profile, height):
    """An upright plate with a sideways hole of the given (u, z) profile."""
    blk = oslab([(-8, 0), (8, 0), (8, height), (-8, height)], -6, 0)
    return subtract(blk, [oslab(profile, -20, 5)])


def teardrop():
    drop = arc2(0, 6.6, 4.8, 135, 405) + [(0, 6.6 + 4.8 * math.sqrt(2))]
    rest, cut = plate(drop, 16.2)
    s = Scene().solid(rest, "body").solid(cut, "changed")
    return s.line([FLAT(u, 0, z) for u, z in drop], 1.5, accent=True, closed=True)


def roof_bridge():
    r, cz, top = 5.2, 7.0, 12.2
    rest, cut = plate(arc2(0, cz, r, 180, 360) + [(r, top), (-r, top)], 15.6)
    s = Scene().solid(rest, "body").solid(cut, "body")
    corner = [(-r - 0.6, cz), (-r - 0.6, top + 0.6), (0, top + 0.6)] + arc2(0, cz, r, 90, 180, 16)
    for side in (1, -1):
        paint(s, Polygon([iso(FLAT(side * u, 0, z)) for u, z in corner]).buffer(0), 0.95, True)
    return s


def counterbore_bridge():
    """Looks down into a counterbore, the first bridging layer leaving a slot over the small bore."""
    R, br, b0, floor, top = 6.8, 4.6, 2.6, 1.0, 5.0
    blk = tilt(box(-8, -8, 0.6, 16, 16, top - 0.6), 30)
    big, small = tilt(cyl(0, 0, floor, 9, R), 30), tilt(cyl(0, 0, -3, floor, br), 30)

    def bar(side):
        half = [(math.sqrt(R * R - v * v), side * v) for v in (b0 + (R - 0.4 - b0) * i / 8 for i in range(9))]
        pts = half + [(-u, v) for u, v in half[::-1]]
        return tilt(loft(*[[((u + v) * S, (v - u) * S, z) for u, v in pts] for z in (floor, floor + 1.2)]), 30)

    bars = [bar(-1), bar(1)]
    rest = frags_of(blk, 0, keep_out=[big, small])
    rest += frags_of(big, 1, keep_in=[blk], flip=True, keep_out=[(small, 1e-4)] + bars)
    rest += frags_of(small, 2, keep_in=[blk], flip=True, keep_out=[big])
    s = flush(Scene(), rest, frags_of(bars[0], 5) + frags_of(bars[1], 6))
    turn = tipped(30)
    return s.knock([turn((x, y, top)) for x, y in ellipse(0, 0, R, R)], 0.7, closed=True)


def sacrificial_layer():
    r = 4.8
    blk = oslab([(-8, 0), (8, 0), (8, 10.5), (-8, 10.5)], -10, 0, DEEP)
    hole = turned(-3, 14, r)
    half = [(r * math.cos(t), -r * math.sin(t)) for t in (math.pi * i / 30 for i in range(31))]
    layer = loft(*[[DEEP(u, v, z) for u, v in half] for z in (3.2, 5.0)])
    rest = frags_of(blk, 0, keep_out=[hole]) + frags_of(hole, 1, keep_in=[blk], flip=True, keep_out=[layer])
    return flush(Scene(), rest, frags_of(layer, 9))


def thread_ribs():
    r, h = 5.8, 5.5
    outer, hole = tilt(cyl(0, 0, 0, h, 8), 30), tilt(cyl(0, 0, -3, h + 3, r), 30)
    ribs = []
    for a in (math.radians(225 + 120 * k) for k in range(3)):
        pts = [(q * math.cos(a) - w * math.sin(a), q * math.sin(a) + w * math.cos(a))
               for q, w in ((r + 0.2, -1.6), (2.0, -1.1), (2.0, 1.1), (r + 0.2, 1.6))]
        ribs.append(tilt(prism(pts, 0, h), 30))
    rest = frags_of(outer, 0, keep_out=[hole]) + frags_of(hole, 1, keep_in=[outer], flip=True, keep_out=ribs)
    return flush(Scene(), rest, [f for k, rib in enumerate(ribs) for f in frags_of(rib, 3 + k)])


def elephant_foot():
    W, H, c, hc = 5.5, 10, 2.4, 4.0

    def square(a, z):
        return [(-a, -a, z), (a, -a, z), (a, a, z), (-a, a, z)]

    s = Scene().solid(frags_of(box(-W - 2, -W - 2, -2.2, 2 * W + 4, 2 * W + 4, 1.6)), "body")
    foot = frags_of(loft(square(W - c, 0), square(W, hc)), 1, only=lambda i, n: i > 1)
    return flush(s, frags_of(box(-W, -W, hc, 2 * W, 2 * W, H - hc), 2), foot)


def vertical_fillet():
    a, R = 12, 3.6
    outline = (arc2(a - R, a - R, R, 0, 90, 8) + arc2(R, a - R, R, 90, 180, 8) + [(0, 0)]
               + arc2(a - R, R, R, 270, 360, 8))
    blk = prism(outline, 0, 11)
    rest, band = split(blk, lambda i, n: abs(n[2]) < 0.5 and abs(n[0]) > 0.03 and abs(n[1]) > 0.03)
    return flush(Scene(), rest, band)


def zip_tie():
    """A closed loop passing through the block, the square head low on the right with the tail running out of it."""
    r, w, cz, n, tw = 6.6, 2.6, 9.0, 48, 2.2
    block = oslab([(-9, cz - 9.6), (0, cz - 9.6), (0, cz - 4.2), (-9, cz - 4.2)], -3.6, 1.8)

    def at(q, a):
        return (q * math.cos(a), cz + q * math.sin(a))

    segs = [oslab([at(r - w / 2, a0), at(r + w / 2, a0), at(r + w / 2, a1), at(r - w / 2, a1)], -2.0, 0)
            for a0, a1 in ((2 * math.pi * i / n, 2 * math.pi * (i + 1) / n) for i in range(n))]
    loop = []
    for i, seg in enumerate(segs):
        near = [(segs[j], -1e-6 if j < i else 1e-6) for j in ((i - 1) % n, (i + 1) % n)]
        loop += frags_of(seg, 3, keep_out=[block] + near)
    s = Scene().solid(loop, "changed").solid(frags_of(block), "body")
    hu, hz = at(r, math.radians(-50))
    du, dz = math.cos(math.radians(-20)), math.sin(math.radians(-20))

    def q(along, across):
        return (hu + du * along - dz * across, hz + dz * along + du * across)

    tail = oslab([q(0, -tw / 2), q(10, -tw / 2 + 0.2), q(11, 0), q(10, tw / 2 - 0.2), q(0, tw / 2)], -1.6, -0.2)
    head = oslab([q(-2.8, -2.6), q(2.4, -2.6), q(2.4, 2.6), q(-2.8, 2.6)], -2.6, 0.6)
    s.solid(frags_of(tail, 41), "changed").solid(frags_of(head, 40), "changed")
    for k in (5.0, 7.4):
        ends = q(k - 0.5, tw / 2 + 0.6), q(k + 0.4, -0.1)
        s.knock([FLAT(u, -0.2, z) for u, z in ends], 0.6)
    return s


def toolbox():
    return {"toolbox/teardrop": teardrop(), "toolbox/roofBridge": roof_bridge(),
            "toolbox/counterboreBridge": counterbore_bridge(), "toolbox/sacrificialLayer": sacrificial_layer(),
            "toolbox/threadRibs": thread_ribs(), "toolbox/elephantFootChamfer": elephant_foot(),
            "toolbox/verticalFillet": vertical_fillet(), "toolbox/zipTieChannel": zip_tie()}


def knurl():
    """A knob with two sets of helical grooves crossing on it."""
    R, h, e, n = 8, 11, 0.34, 8
    body = Polygon(ellipse(0, 0, R, R * e, 37, math.pi, 2 * math.pi + math.pi / 36)[::-1]
                   + ellipse(0, h, R, R * e, 37, 0, math.pi + math.pi / 36)[::-1]).buffer(0)
    body = body.convex_hull
    s = paint(Scene(), body, 0.56, True)
    paint(s, body.intersection(Polygon([(-R, -9), (R * 0.45, -9), (R * 0.45, 30), (-R, 30)])), over(0.56, 0.85), True)
    for sign in (1, -1):
        for k in range(n):
            run = []
            for f in [i / 24 for i in range(2, 23)] + [None]:
                t = None if f is None else (2 * math.pi * k / n + sign * 0.6 * math.pi * f) % (2 * math.pi)
                if t is not None and 0.42 <= t <= math.pi - 0.42:
                    run.append(P(-R * math.cos(t), h * f + R * e * math.sin(t)))
                    continue
                if len(run) > 1:
                    s.knock(run, 1.2)
                run = []
    return paint(s, Polygon(ellipse(0, 0, R, R * e)), 0.75, gap=True)


def blob():
    """Three joined balls under one skin, with the node skeleton that shapes them."""
    balls = [(F(0, 0, 0), 6.0), (F(10, 0, 3), 4.2), (F(3, 0, 12.5), 4.0)]
    solids = [sphere(*p, r, 36, 18) for p, r in balls]
    c, R = balls[0]
    for p, r in balls[1:]:
        d = [b - a for a, b in zip(c, p)]
        L = math.sqrt(sum(x * x for x in d))
        d = [x / L for x in d]
        k = math.hypot(d[0], d[1])
        u = (-d[1] / k, d[0] / k, 0)
        v = (d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0])

        def rg(t, q):
            return [tuple(c[i] + d[i] * t + q * (math.cos(a) * u[i] + math.sin(a) * v[i]) for i in range(3))
                    for a in (2 * math.pi * j / 24 for j in range(24))]

        waist = min(r, R) * 0.82
        solids += [loft(rg(L * 0.1, R * 0.85), rg(L * 0.55, waist)), loft(rg(L * 0.55, waist), rg(L * 0.92, r * 0.85))]
    frags = union_frags(solids)
    part = shade(frags, [g.buffer(0) for g in visible(frags)])

    def close(g):
        return g.buffer(1.3, quad_segs=10).buffer(-1.3, quad_segs=10)

    part["sil"] = close(part["sil"])
    part["tones"] = {t: close(g) for t, g in part["tones"].items()}
    part["srcs"] = []
    s = Scene().part(part, "changed")
    for p, _ in balls[1:]:
        s.line([c, p], 0.9)
    for p, _ in balls:
        s.line([p], 2.6)
    return s


def printer():
    hw, lh, zt = 4.4, 3.0, 13.5
    s = Scene().solid(frags_of(fprism([(-9, -4.5), (9, -4.5), (9, 4.5), (-9, 4.5)], -2.0, 0)), "body")
    frame = [slab([(-9, 0), (-7, 0), (-7, zt + 2.2), (-9, zt + 2.2)], -3.6, -1.6),
             slab([(7, 0), (9, 0), (9, zt + 2.2), (7, zt + 2.2)], -3.6, -1.6),
             slab([(-9, zt), (9, zt), (9, zt + 2.2), (-9, zt + 2.2)], -3.6, -1.6)]
    s.solid(union_frags(frame, 1), "body")
    s.solid(frags_of(fprism([(-hw, -1.5), (hw, -1.5), (hw, 3), (-hw, 3)], 0, 2 * lh), 5), "changed")
    s.knock([F(-hw, 3, lh), F(hw, 3, lh), F(hw, -1.5, lh)], 0.6)
    cx, cy, _ = F(0, 0.8, 0)
    head = [slab([(-3.2, zt - 1.2), (3.2, zt - 1.2), (3.2, zt + 3.4), (-3.2, zt + 3.4)], -1.6, 2.4),
            cone(cx, cy, 2 * lh + 1.6, zt - 1.2, 0.35, 2.6)]
    return s.solid(union_frags(head, 8), "full")


def others():
    return {"texture/texture": knurl(), "organic/nodeBody": blob(), "printing/print": printer(),
            "drawings/drawing": drawing()}


def drawing():
    def on(pts):
        return [(u * S, -u * S, z) for u, z in pts]

    U, Z, fold = 8.0, 19.0, 5.0
    pts = [(-U, 0), (U, 0), (U, Z - fold), (U - fold, Z), (-U, Z)]
    sheet = loft([((u - 1) * S, (-u - 1) * S, z) for u, z in pts], on(pts))
    s = Scene().solid(frags_of(sheet), "body")
    s.poly(on([(U - fold, Z), (U - fold, Z - fold), (U, Z - fold)]))
    s.line(on([(-5.0, 7.8), (3.6, 7.8), (3.6, 10.8), (-1.4, 10.8), (-1.4, 14.6), (-5.0, 14.6)]), 1.8,
           accent=True, closed=True)
    s.line(on([(-5.0, 4.6), (3.6, 4.6)]), 1.1, gap=False)
    for u in (-5.0, 3.6):
        s.line(on([(u, 3.6), (u, 5.6)]), 1.2, gap=False)
    return s.poly(on([(0.4, 0.9), (U - 1.0, 0.9), (U - 1.0, 2.6), (0.4, 2.6)]), gap=False)


def build():
    I = {}
    for group in (holes, hardware, toolbox, others):
        I.update(group())
    return I
