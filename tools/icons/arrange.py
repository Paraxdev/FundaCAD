"""Icons of the arrange tools: move, patterns, booleans and the body helpers."""

import math

import numpy as np
from shapely import affinity
from shapely.geometry import LineString, Point, Polygon
from shapely.ops import unary_union

from engine import BODY, FULL, Frag, Scene, box, cyl, frags_of, iso, loft, rot_z, stroke, tinted, union_frags
from kit import arrow3, pipe, turn
from solids import inter, subtract


def uv(u, v, z):
    """u runs level to the right on screen, v toward the eye."""
    k = 2 ** -0.5
    return ((u + v) * k, (v - u) * k, z)


def edges(x, y, z, dx, dy, dz):
    """The nine edges of a box that face the eye."""
    P = lambda i, j, k: (x + i * dx, y + j * dy, z + k * dz)
    return [(P(*a), P(*b)) for a, b in (
        ((0, 0, 1), (1, 0, 1)), ((1, 0, 1), (1, 1, 1)), ((1, 1, 1), (0, 1, 1)), ((0, 1, 1), (0, 0, 1)),
        ((1, 0, 0), (1, 1, 0)), ((1, 1, 0), (0, 1, 0)), ((1, 0, 0), (1, 0, 1)), ((1, 1, 0), (1, 1, 1)),
        ((0, 1, 0), (0, 1, 1)))]


def move():
    n, reach = 7, 12.5
    s = Scene()
    for tip in ((0, 0, 1), (1, 0, 0), (0, 1, 0)):
        a, b = (tuple(n / 2 + t * d for t in tip) for d in (n / 2 + 1.4, reach))
        s.solid(arrow3(a, b, 0.7, (1.8, 3.6), src=2), "changed")
    return s.solid(frags_of(box(0, 0, 0, n, n, n)), "body")


def rotate():
    s = Scene()
    around = lambda a0, a1, head=None: pipe(turn(4, 4, 4, 9.2, a0, a1, 48), 0.75, 3, 12, head)
    s.solid(around(135, 315), "changed", group="turn")
    s.solid(frags_of(box(0, 0, 0, 8, 8, 9)), "body")
    # the front half, its tail tucked into the end of the back half
    return s.solid(around(-46, 104, (2.2, 4.6)), "changed", group="turn")


def scale():
    s = Scene()
    s.solid(frags_of(box(*uv(-9, 3, 0), 5, 5, 5)), "body")
    s.solid(frags_of(box(0, -5, 0, 10, 10, 10), 1), "changed")
    return s.solid(arrow3(uv(-8.5, 4, 9), uv(-2.0, 4, 16.5), 0.7, src=2), "full")


def mirror():
    s = Scene()
    for k, (sign, kind) in enumerate(((-1, "body"), (1, "changed"))):
        side = lambda v: [uv(sign * a, v, z) for a, z in ((1.8, 0), (10.5, 0), (1.8, 13))]
        s.solid(frags_of(loft(side(-3), side(3)), k), kind)
    for a, b in ((-4, 1.2), (4.4, 9.6), (12.8, 18)):
        s.line([uv(0, 0, a), uv(0, 0, b)], 1.8, gap=False, cap="flat")
    return s


def standing(c, px, pz, scene=None):
    """Two by two cubes in a plane facing the eye, the original at the bottom left."""
    s = scene or Scene()
    for j in range(2):
        for i in range(2):
            cube = box(i * px, -i * px, j * pz, c, c, c)
            s.solid(frags_of(cube, j * 2 + i), "body" if (i, j) == (0, 0) else "changed")
    return s


def pattern():
    return standing(5.5, 7.5, 10.6)


def pattern_linear():
    s = Scene()
    c, p = 6.4, 8.6
    for i in range(3):
        s.solid(frags_of(box(i * p, 0, 0, c, c, c), i), "body" if i == 0 else "changed")
    return s.solid(arrow3((1, c + 3, 0), (2 * p + c, c + 3, 0), 0.65, src=9), "full")


def pattern_rect():
    c, px, pz = 6, 8.4, 9.8
    s = standing(c, px, pz)
    u0, z0 = -c * 0.707 - 2.6, -c * 0.5 - 2.8
    s.solid(arrow3(uv(u0, 0.7 * c, 0), uv(u0, 0.7 * c, pz + c * 0.6), 0.6, src=8), "full")
    s.solid(arrow3(uv(0, 0.7 * c, z0), uv(1.414 * px + 1, 0.7 * c, z0), 0.6, src=9), "full")
    return s


def pattern_circular():
    """Copies round an axis, the first of them gray, with the way they turn."""
    n, h, ring = 4.2, 3.4, 10
    s = Scene()
    for k in range(6):
        a = math.radians(225 + 60 * k)
        x, y = ring * math.cos(a), ring * math.sin(a)
        s.solid(frags_of(box(x - n / 2, y - n / 2, 0, n, n, h), k), "changed" if k else "body", gap=0.5)
    s.solid(frags_of(cyl(0, 0, 0, 2.2, 1.4), 20), "full")
    return s.solid(pipe(turn(0, 0, 0.6, 4.7, 122, 326, 48), 0.45, 21, 10, (1.35, 2.8)), "full", gap=0.5)


def pattern_path():
    """Copies standing along a bend and turned with it, the first of them gray, the bend drawn in front as an arrow."""
    c, reach, sway = 6.6, 9.6, 12.0
    v = lambda u: -sway * math.sin(math.pi / 2 * u / reach)
    s = Scene()
    for i, u in enumerate((-reach, 0, reach)):
        x, y, _ = uv(u, v(u), 0)
        slope = -sway * math.pi / 2 / reach * math.cos(math.pi / 2 * u / reach)
        cube = rot_z(box(x - c / 2, y - c / 2, 0, c, c, c), math.degrees(math.atan(slope)), x, y)
        s.solid(frags_of(cube, i), "changed" if i else "body")
    bend = [uv(u + 4.2, v(u) + 8.4, 0.9) for u in (reach * (-1 + k / 12) for k in range(25))]
    s.solid(pipe(bend, 0.9, 20, head=(2.1, 3.8)), "full")
    return s


def split_body():
    s = Scene()
    d = 5.5
    for k, (kind, pts) in enumerate((("body", [(0, 0), (8.5, 0), (3.5, 10), (0, 10)]),
                                     ("changed", [(8.5 + d, 0), (12 + d, 0), (12 + d, 10), (3.5 + d, 10)]))):
        s.solid(frags_of(loft([(x, 0, z) for x, z in pts], [(x, 9, z) for x, z in pts]), k), kind)
    top, bottom = np.array((3.5 + d / 2, 9, 10)), np.array((8.5 + d / 2, 9, 0))
    for a, b in ((-0.3, -0.05), (0.13, 0.38), (0.6, 0.85), (1.05, 1.3)):
        s.line([tuple(top + (bottom - top) * a), tuple(top + (bottom - top) * b)], 1.8, gap=False, cap="flat")
    return s


def section():
    """A counterbored round part cut through the middle, the cut face turned to the eye."""
    r, h, a, b, depth = 8.5, 12, 2.4, 4.8, 5
    s = Scene()
    outer = cyl(0, 0, 0, h, r, 64)
    bore, wide = cyl(0, 0, -1, h + 1, a, 40), cyl(0, 0, h - depth, h + 1, b, 48)
    front = rot_z(box(0, -r - 2, -2, r + 2, 2 * r + 4, h + 4), 45)
    rest = frags_of(outer, 0, keep_out=[bore, wide, front])
    inside = (frags_of(bore, 1, keep_in=[outer], keep_out=[wide, front], flip=True)
              + frags_of(wide, 2, keep_in=[outer], keep_out=[front], flip=True))
    s.solid(rest + inside, "body")
    for side in (-1, 1):
        profile = [(a, 0), (r, 0), (r, h), (b, h), (b, h - depth), (a, h - depth)]
        s.poly([uv(side * u, 0, z) for u, z in profile], accent=True, gap=False)
    return s


def ghost_edges(s, runs):
    """Thin outlines of a body that is not there any more."""
    for pts in runs:
        s.line(pts, 0.8, alpha=0.75, gap=False)
    return s


def union():
    a, b = box(0, 0, 0, 9, 9, 7.5), cyl(9.5, 3.5, 0, 11.5, 4.6)
    return Scene().solid(frags_of(a, 0, keep_out=[(b, 1e-6)]) + frags_of(b, 0, keep_out=[a]), "changed")


def bite():
    """A block with a round post taken out of its near corner."""
    n, r, h = 11, 5.4, 8
    rest, cut = subtract(box(0, 0, 0, n, n, h), [cyl(n, n, -1, h + 1, r, 64)])
    s = Scene().solid(rest, "body", group="block").solid(cut, "changed", group="block")
    up = 4.5
    runs = [turn(n, n, h + up, r, 0, 360, 64), turn(n, n, 0, r, -45, 135)]
    runs += [[turn(n, n, z, r, t, t, 1)[0] for z in (0, h + up)] for t in (-45, 135)]
    return ghost_edges(s, runs)


def common():
    """Two glass discs that overlap, only what both hold is solid."""
    a, b = (cyl(-d, d, 0, 8, 6.6, 72) for d in (2.4, -2.4))
    s = Scene().solid(frags_of(a), "ghost").solid(frags_of(b), "ghost")
    return s.solid(inter(a, b), "changed", gap=0.4)


def warning(s, cx, cy, r):
    tri = Polygon([(cx, cy - r), (cx + r * 1.12, cy + r * 0.85), (cx - r * 1.12, cy + r * 0.85)])
    tri = tri.buffer(-0.8).buffer(0.8, quad_segs=8)
    mark = unary_union([stroke(f"M{cx} {cy - r * 0.38}V{cy + r * 0.16}", 1.6), Point(cx, cy + r * 0.53).buffer(0.9)])
    s.cut(tri.buffer(1.1))
    s.geom(tri.difference(mark), accent=True, gap=False)
    return s


def interference():
    a, b = box(0, 0, 0, 9, 9, 9), box(5, -5, 4, 9, 9, 9)
    s = Scene(box=(2, 2, 19, 19))
    s.solid(frags_of(a, 0, keep_out=[b]), "body")
    s.solid(frags_of(b, 1, keep_out=[a]), "body")
    return warning(s, 16, 16.4, 6)


def assembly():
    """Two stepped halves that fit each other, apart along the joining axis."""
    s = Scene()
    s.solid(union_frags([box(0, 0, 0, 12, 9, 4), box(0, 0, 4, 6, 9, 4)]), "body")
    s.solid(union_frags([box(6, 0, 9.5, 6, 9, 4), box(0, 0, 13.5, 12, 9, 4)], 1), "changed")
    return s


def octa(level):
    tris = [[np.array(p, float) for p in ((x, 0, 0), (0, y, 0), (0, 0, z))]
            for x in (1, -1) for y in (1, -1) for z in (1, -1)]
    unit = lambda p: p / np.linalg.norm(p)
    for _ in range(level):
        out = []
        for a, b, c in tris:
            ab, bc, ca = unit(a + b), unit(b + c), unit(c + a)
            out += [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
        tris = out
    return tris


def facets(tris, r, accent):
    """Front triangles as (region in the 24 grid, tone, accent)."""
    out = []
    for tri in tris:
        n = np.cross(tri[1] - tri[0], tri[2] - tri[0])
        if n @ np.mean(tri, axis=0) < 0:
            n = -n
        n /= np.linalg.norm(n)
        if n @ np.ones(3) <= 0.02:
            continue
        g = Polygon([(x + 12, y + 12) for x, y in (iso(p * r) for p in tri)])
        out.append((g, Frag(n, 0, None, 0, 0).tone(), accent))
    return out


def mesh(faces, edge):
    """Faceted body with its inner edges open and its outline whole. Earlier faces win where two overlap."""
    s = Scene(flat=True)
    done, laid = Polygon(), []
    for g, tone, accent in faces:
        laid.append((g.difference(done), tone, accent))
        done = done.union(g.buffer(0.02))
    inner = done.buffer(-0.45)
    seams = unary_union([LineString(pair) for g, _, _ in faces for c in [list(g.exterior.coords)]
                         for pair in zip(c, c[1:]) if inner.contains(LineString(pair).interpolate(0.5, normalized=True))])
    seams = seams.buffer(edge / 2)
    for accent, tone in sorted({(a, t) for _, t, a in laid}):
        polys = [q for q, t, a in laid if t == tone and a == accent]
        alpha = tinted(FULL if accent else BODY, tone)
        s.geom(unary_union(polys).buffer(0.01).difference(seams), accent=accent, alpha=alpha, gap=False)
    return s


def simplify_mesh():
    faces = []
    for level, accent, x0, x1 in ((1, False, 0, 11.4), (0, True, 12.6, 24)):
        half = Polygon([(x0, 0), (x1, 0), (x1, 24), (x0, 24)])
        faces += [(g.intersection(half), t, a) for g, t, a in facets(octa(level), 9.0, accent)]
    faces = [(p, t, a) for g, t, a in faces for p in getattr(g, "geoms", [g]) if isinstance(p, Polygon) and p.area > 0.3]
    return mesh(faces, 1.1)


def scan():
    s = Scene(flat=True)
    rim, mid = [(12, 5), (18.8, 9), (18.8, 17), (12, 21), (5.2, 17), (5.2, 9)], (12, 13)
    for i, alpha in enumerate((0.72, 0.34, 0.34, 0.5, 0.5, 0.72)):
        s.geom(Polygon([rim[i], rim[(i + 1) % 6], mid]).buffer(-0.28, join_style="mitre"), alpha=alpha, gap=False)
    s.geom(stroke("M2.3 13H21.7", 2.0), accent=True)
    frame = "M2.3 6.5V2.3H6.5M17.5 2.3h4.2V6.5M21.7 17.5v4.2H17.5M6.5 21.7H2.3V17.5"
    s.geom(stroke(frame, 1.8), accent=True, gap=False)
    return s


def sparkle(cx, cy, r, waist=0.24):
    pts = []
    for k in range(4):
        a = math.pi / 2 * k
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
        b = a + math.pi / 4
        pts.append((cx + r * waist * 1.4 * math.cos(b), cy + r * waist * 1.4 * math.sin(b)))
    return Polygon(pts)


def clean_up():
    s = Scene(box=(2.5, 8, 17, 22))
    s.solid(frags_of(box(0, 0, 0, 10, 10, 8)), "body")
    head = Polygon([(-2.2, 0), (2.2, 0), (5.2, 7.6), (-5.2, 7.6)])
    head = head.difference(unary_union([stroke("M0 4.2V9", 1.3), stroke("M-6 2.2H6", 1.0)]))
    broom = affinity.rotate(unary_union([head, stroke("M0 -9.5V0.5", 2.6)]), 42, origin=(0, 0))
    broom = affinity.translate(broom, 15, 10.8)
    s.cut(broom.buffer(0.9))
    s.geom(broom, accent=True, gap=False)
    s.geom(sparkle(6, 6, 4.4), accent=True)
    return s


def face():
    s = Scene().solid(frags_of(box(0, 0, 0, 10, 10, 10)), "body")
    return s.poly([(0.9, 10, 0.9), (9.1, 10, 0.9), (9.1, 10, 9.1), (0.9, 10, 9.1)], accent=True, gap=0.5)


def edge():
    s = Scene().solid(frags_of(box(0, 0, 0, 10, 10, 10)), "body")
    return s.line([(10, 10, 0.3), (10, 10, 9.7)], 1.5, accent=True, gap=0.55)


def body():
    """A machined bracket with a hole, all of it one body."""
    a, b = box(0, 0, 0, 11, 11, 4.5), box(0, 0, 4.5, 5, 11, 6)
    hole = cyl(8, 5.5, 2, 6, 2)
    faces = frags_of(a, 0, keep_out=[(b, -1e-6), hole]) + frags_of(b, 0, keep_out=[(a, 1e-6)])
    return Scene().solid(faces + frags_of(hole, 1, keep_in=[a], flip=True), "changed")


def views():
    """A cube being looked at."""
    cx, cy = 14.5, 16
    s = Scene(box=(2, 2, 18, 18))
    s.solid(frags_of(box(0, 0, 0, 10, 10, 10)), "body")
    lens = Point(cx, cy + 5).buffer(9, quad_segs=32).intersection(Point(cx, cy - 5).buffer(9, quad_segs=32))
    s.cut(lens.buffer(1.1))
    s.geom(lens.difference(lens.buffer(-1.7)).union(Point(cx, cy).buffer(2.3)), accent=True, gap=False)
    return s


def isolate():
    s = Scene()
    c, px, pz = 6.2, 7.6, 12.8
    for j in range(2):
        for i in range(2):
            x, z, shown = i * px, j * pz, (i, j) == (1, 0)
            s.solid(frags_of(box(x, -x, z, c, c, c), j * 2 + i), "changed" if shown else "ghost")
            if not shown:
                for pts in edges(x, -x, z, c, c, c):
                    s.line(list(pts), 1.2, alpha=0.4, gap=False)
    return s


def cross(cx, cy, r, w):
    return stroke(f"M{cx - r} {cy - r}L{cx + r} {cy + r}M{cx + r} {cy - r}L{cx - r} {cy + r}", w)


def remove_body():
    s = Scene(box=(2, 2, 19, 19))
    s.solid(frags_of(box(0, 0, 0, 10, 10, 10)), "body")
    s.cut(cross(16.5, 16.5, 4.2, 5.0))
    s.geom(cross(16.5, 16.5, 4.2, 2.8), accent=True, gap=False)
    return s


def build():
    makers = {
        "move": move, "rotate": rotate, "scale": scale, "mirror": mirror,
        "pattern": pattern, "patternLinear": pattern_linear, "patternRect": pattern_rect,
        "patternCircular": pattern_circular, "patternPath": pattern_path, "split": split_body, "section": section,
        "booleanUnion": union, "booleanSubtract": bite, "booleanIntersect": common,
        "interference": interference, "assembly": assembly, "simplifyMesh": simplify_mesh, "scan": scan,
        "cleanUp": clean_up, "face": face, "edge": edge, "body": body, "views": views,
        "isolate": isolate, "removeBody": remove_body,
    }
    return {f"app/{k}": f() for k, f in makers.items()}
