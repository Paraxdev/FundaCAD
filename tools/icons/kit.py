"""Parts the tool icons share: curved arrows, tubes and rounded blocks."""

import math

import numpy as np
from shapely import affinity
from shapely.geometry import LineString, Polygon
from shapely.ops import unary_union

from engine import W, iso


def hexagon(cx, cy, r, a0=0.0):
    return [(cx + r * math.cos(math.radians(a0 + 60 * k)), cy + r * math.sin(math.radians(a0 + 60 * k))) for k in range(6)]


def turn(cx, cy, z, r, a0, a1, n=32):
    """Points of an arc in the plane z, in degrees."""
    return [(cx + r * math.cos(t), cy + r * math.sin(t), z) for t in (math.radians(a0 + (a1 - a0) * k / n) for k in range(n + 1))]


def curved_arrow(scene, pts, w=W, head=3.0, accent=True, both=False):
    """An arrow along a 3D polyline, its head on the last point (and one on the first with `both`)."""
    def tail(p, h):
        # Leaves room for the head, so the line does not poke out of its tip.
        d = 0.0
        while len(p) > 2 and d < h * 0.55:
            d += float(np.linalg.norm(np.subtract(p[-1], p[-2])))
            p = p[:-1]
        return p

    body = tail(list(pts), head)
    if both:
        body = tail(body[::-1], head)[::-1]
    scene.line(body, w, accent=accent, cap="flat")
    scene.arrow(body[-1], pts[-1], w, head, accent)
    if both:
        scene.arrow(body[0], pts[0], w, head, accent)
    return scene


def tube(path, r, ends=(False, True)):
    """A round tube along a 3D polyline as a shaded part for Scene.part, plus its two end discs as 3D rings.

    Drawn from its centre line, since a tube bent toward the eye is not a stack of convex pieces."""
    pts = [iso(p) for p in path]
    line = LineString(pts)
    k = r * math.sqrt(1.5)
    sil = [line.buffer(k, quad_segs=12, cap_style="flat", join_style="round")]
    path = [np.array(p, float) for p in path]
    discs = []
    for at, d in ((path[0], path[0] - path[1]), (path[-1], path[-1] - path[-2])):
        d = d / np.linalg.norm(d)
        u = np.cross(d, (0, 0, 1) if abs(d[2]) < 0.9 else (1, 0, 0))
        u /= np.linalg.norm(u)
        v = np.cross(d, u)
        disc = [tuple(at + r * (math.cos(t) * u + math.sin(t) * v)) for t in (2 * math.pi * i / 36 for i in range(36))]
        discs.append(disc)
        sil.append(Polygon([iso(p) for p in disc]).buffer(0))
    sil = unary_union(sil)
    light = affinity.translate(line.buffer(k * 0.55, quad_segs=12), -k * 0.45, -k * 0.45).intersection(sil)
    top = [Polygon([iso(p) for p in disc]) for disc, on in zip(discs, ends) if on]
    top = unary_union(top) if top else Polygon()
    return dict(sil=sil, top=top, left=light.difference(top)), discs


def rounded(x0, y0, dx, dy, r, n=8):
    """The outline of a rounded rectangle, counterclockwise, for prism()."""
    out = []
    for cx, cy, a in ((x0 + dx - r, y0 + dy - r, 0), (x0 + r, y0 + dy - r, 90), (x0 + r, y0 + r, 180), (x0 + dx - r, y0 + r, 270)):
        out += [(cx + r * math.cos(t), cy + r * math.sin(t)) for t in (math.radians(a + 90 * k / n) for k in range(n + 1))]
    return out
