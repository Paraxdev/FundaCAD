"""Isometric icons: what a tool changes is the accent part, the body it works on stays in the ink tones."""

import math

from shapely import affinity
from shapely.geometry import Polygon
from shapely.ops import unary_union

from engine import (W, Scene, box, cone, cyl, frags_of, iso, loft, prism, ring, rot_z, sphere, stroke,
                    union_frags)
from glyphs import dash


def split(solid, pick, src=0):
    """Faces of one solid, as (rest, picked) by pick(face index, normal)."""
    return (frags_of(solid, src, only=lambda i, n: not pick(i, n)), frags_of(solid, src, only=pick))


def subtract(body, cutters):
    rest = frags_of(body, 0, keep_out=cutters)
    cut = []
    for i, c in enumerate(cutters):
        cut += frags_of(c, 1 + i, keep_in=[body], keep_out=[o for o in cutters if o is not c], flip=True)
    return rest, cut


def inter(a, b):
    return frags_of(a, 0, keep_in=[b]) + frags_of(b, 1, keep_in=[a])


def one(solid, kind="changed"):
    return Scene().solid(frags_of(solid), kind)


def torus(R, r, n=28, m=14):
    segs = []
    for i in range(n):
        a0, a1 = 2 * math.pi * i / n, 2 * math.pi * (i + 1) / n
        sec = lambda a: [((R + r * math.cos(t)) * math.cos(a), (R + r * math.cos(t)) * math.sin(a), r * math.sin(t))
                         for t in (2 * math.pi * k / m for k in range(m))]
        segs.append(loft(sec(a0), sec(a1)))
    return segs, (lambda i, j: abs(i - j) in (1, n - 1))


def cube_faces(s=10):
    return box(0, 0, 0, s, s, s)


TOP = lambda i, n: n[2] > 0.9
RIGHT = lambda i, n: n[0] > 0.9
LEFT = lambda i, n: n[1] > 0.9


def badge_plus(cx, cy, r=3.2):
    return stroke(f"M{cx - r} {cy}h{2 * r}M{cx} {cy - r}v{2 * r}")


def build():
    I = {}
    # features
    I["extrude"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 2.2)), "body").solid(frags_of(box(2.25, 2.25, 2.2, 6.5, 6.5, 8.5), 1), "changed")
    low, disk, high = cyl(0, 0, -3.2, 0, 1.25), cyl(0, 0, 0, 3.6, 7.2), cyl(0, 0, 3.6, 7.2, 1.25)
    I["revolve"] = Scene().solid(frags_of(low), "body").solid(frags_of(disk, 1), "changed").solid(frags_of(high, 2), "body")

    segs = []
    n = 9
    for i in range(n):
        a0, a1 = math.radians(150 + 120 * i / n), math.radians(150 + 120 * (i + 1) / n)
        pts = [(r * math.cos(a), r * math.sin(a)) for r, a in ((4.2, a0), (7.6, a0), (7.6, a1), (4.2, a1))]
        segs.append(prism(pts, 0, 3.4))
    a = math.radians(143)
    prof = prism([(r * math.cos(t), r * math.sin(t)) for r, t in ((3.4, a - 0.1), (8.4, a - 0.1), (8.4, a), (3.4, a))], -0.8, 4.2)
    I["sweep"] = Scene().solid(frags_of(prof), "body").solid(union_frags(segs, 1, lambda i, j: abs(i - j) == 1), "changed")

    sq = lambda s, z, c=0: [(c, c, z), (c + s, c, z), (c + s, c + s, z), (c, c + s, z)]
    I["loft"] = (Scene().solid(frags_of(box(0, 0, 0, 11, 11, 1.4)), "body")
                 .solid(frags_of(loft(sq(11, 1.4), sq(4.6, 8.4, 3.2)), 1), "changed")
                 .solid(frags_of(box(3.2, 3.2, 8.4, 4.6, 4.6, 1.4), 2), "body"))

    def edge(kind, Wd=10, D=10, H=8.5, R=5.5):
        if kind == "fillet":
            arc = [(Wd - R + R * math.sin(t), H - R + R * math.cos(t)) for t in (math.pi / 2 * i / 12 for i in range(13))]
        else:
            arc = [(Wd - R, H), (Wd, H - R)]
        prof = [(0, 0), (Wd, 0)] + arc[::-1] + [(0, H)]
        s = loft([(x, 0, z) for x, z in prof], [(x, D, z) for x, z in prof])
        rest, band = split(s, lambda i, n: n[0] > 0.01 and n[2] > 0.01)
        return Scene().solid(rest, "body").solid(band, "changed")

    I["fillet"] = edge("fillet")
    I["chamfer"] = edge("chamfer")

    rest, cav = subtract(box(0, 0, 0, 11, 11, 8), [box(2.3, 2.3, 2, 6.4, 6.4, 10)])
    I["shell"] = Scene().solid(rest, "body").solid(cav, "changed")

    blk = box(0, 0, 0, 12, 12, 6)

    def hole(cutters, knocks=()):
        rest, cut = subtract(blk, cutters)
        s = Scene().solid(rest, "body").solid(cut, "changed")
        for k in knocks:
            s.knock(k, 0.9)
        return s

    I["hole"] = hole([cyl(3.6, 8.4, -1, 7, 2.2), cyl(8.4, 3.6, -1, 7, 2.2)])
    I["holeSimple"] = hole([cyl(6, 6, -1, 7, 3.3)])
    I["holeCounterbore"] = hole([cyl(6, 6, 3.6, 7, 4.2), cyl(6, 6, -1, 7, 2.2)])
    I["holeCountersink"] = hole([cone(6, 6, 2.6, 6.6, 2.2, 6.2), cyl(6, 6, -1, 7, 2.2)])
    arc = lambda z, dz: [(6 + 3.3 * math.cos(t), 6 + 3.3 * math.sin(t), z + dz * (t - math.radians(150)) / math.radians(150))
                         for t in (math.radians(150 + 150 * k / 20) for k in range(21))]
    I["holeInsert"] = hole([cyl(6, 6, -1, 7, 3.3)], [arc(3.4, 0.9), arc(1.6, 0.9)])

    head, shank = cyl(0, 0, 8.5, 11, 5.2, 6), cyl(0, 0, 0, 8.5, 3.4)
    th = Scene().solid(frags_of(shank), "changed").solid(frags_of(head, 1), "body")
    for z in (1.4, 3.6, 5.8):
        th.knock([(3.4 * math.cos(t), 3.4 * math.sin(t), z + 1.0 * (t + math.pi / 4) / math.pi)
                  for t in (math.radians(-45 + 180 * k / 20) for k in range(21))], 0.9)
    I["thread"] = th

    dr = loft([(x, 0, z) for x, z in ((0, 0), (11, 0), (7.5, 9), (0, 9))], [(x, 11, z) for x, z in ((0, 0), (11, 0), (7.5, 9), (0, 9))])
    rest, face = split(dr, lambda i, n: n[0] > 0.01 and n[2] > 0.01)
    I["draft"] = Scene().solid(rest, "body").solid(face, "changed")
    fr = loft(sq(12, 0), sq(7, 8, 2.5))
    rest, sides = split(fr, lambda i, n: n[2] < 0.99)
    I["draftAnalysis"] = Scene().solid(sides, "changed").solid(rest, "body")

    I["thicken"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 4.4)), "changed").solid(frags_of(box(0, 0, 4.4, 11, 11, 1.2), 1), "body")
    I["offsetFace"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 6)), "body").solid(frags_of(box(0, 0, 8.2, 11, 11, 1.6), 1), "changed")
    I["presspull"] = Scene().solid(frags_of(box(0, 0, 0, 8, 11, 8)), "body").solid(frags_of(box(8, 2.5, 2, 5, 6, 4), 1), "changed")

    open_box = box(0, 0, 0, 11, 11, 7)
    walls = frags_of(open_box, only=lambda i, n: n[2] < 0.9)
    inner = frags_of(open_box, 1, flip=True, only=lambda i, n: n[0] < -0.9 or n[1] < -0.9 or n[2] < -0.9)
    I["deleteFace"] = Scene().solid(walls + inner, "body").line([(0, 0, 7), (11, 0, 7), (11, 11, 7), (0, 11, 7)], W, accent=True, closed=True)

    rest, top = split(cube_faces(), TOP)
    I["face"] = Scene().solid(rest, "body").solid(top, "changed")
    I["edge"] = Scene().solid(frags_of(cube_faces()), "body").line([(10, 10, 0), (10, 10, 10)], 2.3, accent=True)

    I["split"] = Scene().solid(frags_of(box(0, 0, 0, 5.2, 11, 8)), "body").solid(frags_of(box(6.8, 0, 0, 5.2, 11, 8), 1), "changed")
    half = box(0, 0, 0, 6, 11, 9)
    rest, cutf = split(half, RIGHT)
    I["section"] = (Scene().solid(frags_of(box(6, 0, 0, 5, 11, 9), 1), "ghost").solid(rest, "body").solid(cutf, "changed"))
    I["imprint"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 5)), "body").line(ring(5.5, 5.5, 5, 3.3), W, accent=True, closed=True)

    a, b = box(0, 0, 0, 6.5, 6.5, 9), box(3.5, -3.5, 0, 7, 7, 4.5)
    I["interference"] = Scene().solid(union_frags([a, b]), "body").solid(inter(a, b), "xray")

    def wedge(x0, x1, hi_at):
        h = lambda x: 7.5 if abs(x - hi_at) < 1e-6 else 3.5
        prof = [(x0, 0), (x1, 0), (x1, h(x1)), (x0, h(x0))]
        return loft([(x, 0, z) for x, z in prof], [(x, 8, z) for x, z in prof])

    I["mirror"] = (Scene().solid(frags_of(wedge(0, 5, 5)), "body").solid(frags_of(box(6, -1.5, -1, 0.5, 11, 10), 1), "ghost")
                   .solid(frags_of(wedge(7.5, 12.5, 7.5), 2), "changed"))

    def grid(cells, s, pitch, src_first=True, offset=(0, 0)):
        sc = Scene()
        for k, (i, j) in enumerate(cells):
            sc.solid(frags_of(box(offset[0] + i * pitch, offset[1] + j * pitch, 0, s, s, s), k), "body" if k == 0 else "changed")
        return sc

    I["pattern"] = grid([(0, 0), (1, 0), (0, 1), (1, 1)], 4.6, 6.6)
    I["patternLinear"] = grid([(0, 0), (1, 0), (2, 0)], 4.4, 6.4)
    I["patternRect"] = grid([(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)], 3.4, 5.2)
    pc = Scene()
    for k in range(6):
        t = math.radians(225 + 60 * k)
        pc.solid(frags_of(cyl(6.2 * math.cos(t), 6.2 * math.sin(t), 0, 3.2, 2.1, 24), k), "body" if k == 0 else "changed")
    I["patternCircular"] = pc

    I["move"] = Scene().solid(frags_of(box(0, 0, 0, 7, 7, 7)), "ghost").solid(frags_of(box(4.5, -3.5, 0, 7, 7, 7), 1), "changed")
    cb = box(-5, -5, 0, 10, 10, 4)
    I["rotate"] = Scene().solid(frags_of(cb), "ghost").solid(frags_of(rot_z(cb, 40), 1), "changed")
    I["scale"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 11)), "ghost").solid(frags_of(box(5, 5, 0, 6, 6, 6), 1), "changed")

    # booleans
    a, b = box(0, 0, 0, 6.5, 6.5, 9), box(3.5, -3.5, 0, 7, 7, 4.5)
    I["booleanUnion"] = Scene().solid(frags_of(a, 0, keep_out=[(b, 1e-6)]) + frags_of(b, 1, keep_out=[a]), "fused")
    rest, cut = subtract(box(0, 0, 0, 11, 11, 9), [box(5.5, 5.5, 4.5, 10, 10, 10)])
    I["booleanSubtract"] = Scene().solid(rest, "body").solid(cut, "changed")
    a, b = box(0, 0, 0, 7, 7, 7), box(5, 0, 0, 7, 7, 7)
    I["booleanIntersect"] = Scene().solid(frags_of(a), "ghost").solid(frags_of(b, 1), "ghost").solid(inter(a, b), "xray")

    # primitives and bodies
    I["box"] = one(box(0, 0, 0, 11, 11, 7))
    I["cylinder"] = one(cyl(0, 0, 0, 9, 5.6))
    I["sphere"] = one(sphere(0, 0, 0, 6))
    I["cone"] = one(cone(0, 0, 0, 10, 6, 0.02))
    segs, touch = torus(6.2, 2.5)
    I["torus"] = Scene().solid(union_frags(segs, 0, touch), "changed")
    I["primitive"] = Scene().solid(frags_of(cyl(-1, 9, 0, 8, 3.2)), "body").solid(frags_of(box(2, -2, 0, 8, 8, 6), 1), "changed")
    I["newBody"] = Scene(box=(2.5, 4.5, 19.5, 21.5)).solid(frags_of(cube_faces(9)), "changed").geom(badge_plus(18.5, 5.5, 3), gap=True)
    I["body"] = one(cube_faces(), "full")
    I["assembly"] = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 4)), "full").solid(frags_of(box(2.5, 2.5, 4, 6, 6, 5), 1), "body")
    I["views"] = one(cube_faces(), "full")

    # construction geometry
    I["plane"] = one(box(0, 0, 0, 13, 13, 0.7), "full")
    I["datumPlane"] = Scene().solid(frags_of(box(3, 3, 0, 7, 7, 4.5)), "body").solid(frags_of(box(-1, -1, 7, 15, 15, 0.7), 1), "changed")
    I["offsetPlane"] = Scene().solid(frags_of(box(0, 0, 0, 13, 13, 0.7)), "body").solid(frags_of(box(0, 0, 6, 13, 13, 0.7), 1), "changed")
    I["midplane"] = (Scene().solid(frags_of(box(1, 1, 0, 11, 11, 1.4)), "body").solid(frags_of(box(-1, -1, 4.6, 15, 15, 0.7), 1), "changed")
                     .solid(frags_of(box(1, 1, 8.6, 11, 11, 1.4), 2), "body"))
    pp = Scene().solid(frags_of(box(0, 0, 0, 14, 14, 0.7)), "changed")
    for p in ((3, 3, 0.7), (11, 4, 0.7), (6, 11, 0.7)):
        pp.line([p], 3.4)
    I["planePoints"] = pp
    I["datumAxis"] = Scene().solid(frags_of(cyl(0, 0, 0, 5, 4)), "body").line([(0, 0, -4), (0, 0, 12)], 2.0, accent=True)
    I["datumPoint"] = Scene().solid(frags_of(cube_faces(9)), "body").line([(9, 9, 9)], 4.4, accent=True)
    I["origin"] = (Scene().arrow((0, 0, 0), (10, 0, 0), accent=False).arrow((0, 0, 0), (0, 10, 0), accent=False)
                   .arrow((0, 0, 0), (0, 0, 10), accent=False).line([(0, 0, 0)], 4.0))

    # views: a visible face lights up, a hidden one shows through a ghost cube
    for name, pick in (("view-top", TOP), ("view-front", LEFT), ("view-right", RIGHT)):
        rest, f = split(cube_faces(), pick)
        I[name] = Scene().solid(rest, "body").solid(f, "changed")
    hidden_faces = {"view-back": [(0, 0, 0), (10, 0, 0), (10, 0, 10), (0, 0, 10)],
                    "view-left": [(0, 0, 0), (0, 10, 0), (0, 10, 10), (0, 0, 10)],
                    "view-bottom": [(0, 0, 0), (10, 0, 0), (10, 10, 0), (0, 10, 0)]}
    for name, quad in hidden_faces.items():
        I[name] = Scene().solid(frags_of(cube_faces()), "ghost").poly(quad, accent=True, alpha=0.87, gap=False)
    I["view-iso"] = Scene().solid(frags_of(cube_faces()), "body").line([(10, 10, 10)], 4.4, accent=True)

    # render modes, picked in a list, so no accent
    cube_edges = [[(0, 0, 10), (10, 0, 10), (10, 10, 10), (0, 10, 10), (0, 0, 10)], [(10, 0, 10), (10, 0, 0), (10, 10, 0), (0, 10, 0), (0, 10, 10)],
                  [(10, 10, 0), (10, 10, 10)]]
    wf = Scene()
    for e in [[(0, 0, 0), (10, 0, 0)], [(0, 0, 0), (0, 10, 0)], [(0, 0, 0), (0, 0, 10)]]:
        wf.line(e, 1.1, alpha=0.45, gap=False)
    for e in cube_edges:
        wf.line(e, W, gap=False)
    I["wireframe"] = wf
    I["shaded"] = one(cube_faces(), "full")
    ball = lambda: Scene().solid(frags_of(sphere(0, 0, 0, 6)), "full")
    I["view-realtime"] = ball()
    I["view-matcap"] = ball().cut(stroke("M7.6 10.4a5 5 0 0 1 3.2-3.4", 1.5))
    I["view-pathtraced"] = Scene(box=(2.5, 4.5, 19.5, 21.5)).solid(frags_of(sphere(0, 0, 0, 6)), "full").geom(badge_plus(18.5, 5.5, 3), gap=True)
    stripes = unary_union([stroke(f"M{x} 26L{x + 14} -2", 1.3) for x in (-8, -3, 2, 7, 12)])
    I["zebra"] = ball().cut(stripes)
    I["simplifyMesh"] = one(sphere(0, 0, 0, 6, 7, 4))

    # analysis and other tools
    I["measure"] = (Scene().solid(frags_of(box(0, 0, 0, 13, 7, 5)), "body")
                    .arrow((6.5, 3.5, 5), (0.6, 3.5, 5), head=2.8).arrow((6.5, 3.5, 5), (12.4, 3.5, 5), head=2.8))
    I["stress"] = (Scene().solid(frags_of(box(0, 0, 0, 3, 8, 10)), "full").solid(frags_of(box(3, 2, 6, 11, 4, 3.5), 1), "body")
                   .arrow((12.5, 4, 17), (12.5, 4, 10.6)))
    plate = box(0, 0, 0, 12, 12, 1.2)
    I["project"] = (Scene().solid(frags_of(plate), "body").line([(3, 3, 1.2), (9, 3, 1.2), (9, 9, 1.2), (3, 9, 1.2)], W, accent=True, closed=True)
                    .solid(frags_of(box(3, 3, 5.5, 6, 6, 5), 1), "body"))
    I["scan"] = Scene().solid(frags_of(cube_faces()), "ghost").solid(frags_of(box(-2, -2, 4.6, 14, 14, 0.7), 1), "changed")

    sk = Scene().solid(frags_of(box(0, 0, 0, 11, 11, 1.6)), "body")
    sk.poly([(2.2, 6.2, 1.6), (8.4, 6.2, 1.6), (8.4, 7.8, 1.6), (2.2, 7.8, 1.6)], accent=True)
    pencil = Polygon([(-0.05, 1.0), (2.1, 4.6), (4.25, 1.0), (4.2, -8.0), (3.4, -8.8), (0.8, -8.8), (0, -8.0)])
    pencil = affinity.rotate(pencil, 40, origin=(2.1, 4.6))
    tx, ty = iso((8.4, 7.0, 1.6))
    pencil = affinity.translate(pencil, tx - 2.1, ty - 5.0)
    sk.poly(list(pencil.exterior.coords)[:-1], accent=True)
    I["sketch"] = sk
    return I
