"""The primitive solids, the plugin piece, and the cuts the other icon scripts share."""

import math

from engine import Scene, box, cone, cyl, frags_of, loft, sphere, union_frags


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


def puzzle():
    """A plugin without a mark of its own."""
    h, r = 4, 2.5
    rim = lambda x, y, z: [(x + r * math.cos(t), y, z + r * math.sin(t)) for t in (math.tau * i / 32 for i in range(32))]
    disc = lambda x, z, y0, y1: loft(rim(x, y0, z), rim(x, y1, z))
    solids = [box(0, 0, 0, 12, h, 12), disc(13.3, 6, 0, h), disc(6, 13.3, 0, h)]
    bores = [disc(1.5, 6, -1, h + 1), disc(6, 1.5, -1, h + 1)]
    out = []
    for i, s in enumerate(solids):
        others = [(o, -1e-6 if j < i else 1e-6) for j, o in enumerate(solids) if j != i]
        out += frags_of(s, 0, keep_out=others + bores)
    for b in bores:
        out += frags_of(b, 0, keep_in=[solids[0]], flip=True)
    return Scene().solid(out, "changed")


def build():
    ring, touch = torus(6.2, 2.5)
    return {
        "app/box": one(box(0, 0, 0, 11, 11, 7)),
        "app/cylinder": one(cyl(0, 0, 0, 9, 5.6)),
        "app/sphere": one(sphere(0, 0, 0, 6)),
        "app/cone": one(cone(0, 0, 0, 10, 6, 0.02)),
        "app/torus": Scene().solid(union_frags(ring, 0, touch), "changed"),
        "app/plugin": puzzle(),
    }
