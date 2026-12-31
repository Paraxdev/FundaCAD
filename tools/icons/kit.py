"""Parts the tool icons share: round 3D arrows, pipes and rounded blocks."""

import math

import numpy as np

from engine import loft, union_frags


def hexagon(cx, cy, r, a0=0.0):
    return [(cx + r * math.cos(math.radians(a0 + 60 * k)), cy + r * math.sin(math.radians(a0 + 60 * k))) for k in range(6)]


def turn(cx, cy, z, r, a0, a1, n=32):
    """Points of an arc in the plane z, in degrees."""
    return [(cx + r * math.cos(t), cy + r * math.sin(t), z) for t in (math.radians(a0 + (a1 - a0) * k / n) for k in range(n + 1))]


def rounded(x0, y0, dx, dy, r, n=8):
    """The outline of a rounded rectangle, counterclockwise, for prism()."""
    out = []
    for cx, cy, a in ((x0 + dx - r, y0 + dy - r, 0), (x0 + r, y0 + dy - r, 90), (x0 + r, y0 + r, 180), (x0 + dx - r, y0 + r, 270)):
        out += [(cx + r * math.cos(t), cy + r * math.sin(t)) for t in (math.radians(a + 90 * k / n) for k in range(n + 1))]
    return out


def hoop(at, along, r, n=20, u=None):
    """A circle of radius r around the direction `along`, its first point on the side of u."""
    d = np.array(along, float)
    d /= np.linalg.norm(d)
    u = np.cross(d, (0, 0, 1) if abs(d[2]) < 0.9 else (1, 0, 0)) if u is None else u - (u @ d) * d
    u /= np.linalg.norm(u)
    v = np.cross(d, u)
    return [tuple(np.array(at, float) + r * (math.cos(t) * u + math.sin(t) * v)) for t in (math.tau * i / n for i in range(n))], u


def pipe(path, r, src=0, n=20, head=None):
    """Faces of a round tube along a 3D polyline. head = (radius, length) puts a cone on its end, the tip on the last point."""
    path = [np.array(p, float) for p in path]
    tip = path[-1]
    if head:
        while len(path) > 2 and np.linalg.norm(path[-2] - tip) < head[1]:
            path.pop(-2)
        d = tip - path[-2]
        path[-1] = tip - d / np.linalg.norm(d) * head[1]
    rings, u = [], None
    for i, at in enumerate(path):
        before = path[i - 1] if i else at - (path[1] - at)
        after = path[i + 1] if i + 1 < len(path) else at + (at - before)
        ring, u = hoop(at, after - before, r, n, u)
        rings.append(ring)
    solids = [loft(a, b) for a, b in zip(rings, rings[1:])]
    if head:
        solids.append(loft(hoop(path[-1], tip - path[-1], head[0], n, u)[0], hoop(tip, tip - path[-1], 0.03, n, u)[0]))
    out = union_frags(solids, src, lambda i, j: abs(i - j) == 1)
    for f in out:
        f.thin = r < 1.2
    return out


def arrow3(a, b, r=0.6, head=None, src=0, both=False):
    """A round 3D arrow from a to b, a cone for its head."""
    head = head or (r * 2.7, r * 5.6)
    if not both:
        return pipe([a, b], r, src, head=head)
    m = tuple((p + q) / 2 for p, q in zip(a, b))
    return pipe([m, a], r, src, head=head) + pipe([m, b], r, src, head=head)
