"""Geometry and SVG output for the app icons.

Solids are convex polyhedra projected isometrically. A scene lists elements back to front, each later element clears a
small gap in the ones before it, and every element lands in one of two layers: the base svg, tinted with the ink, and
the accent svg, tinted with the theme accent by the app.
"""

import math
import re

import numpy as np
import shapely
from shapely import affinity
from shapely.geometry import LineString, Point, Polygon
from shapely.ops import unary_union

GAP, SEAM, SOFT = 0.75, 0.4, 0.6
W = 1.7
FIT = 19.6
C30 = math.cos(math.radians(30))
# Opacity of a face that looks along x, y and up. Faces between them get a tone between, so round bodies shade softly.
BODY = (0.34, 0.50, 0.72)
FULL = (0.56, 0.78, 1.0)
MID, STEP = 0.45, 0.075
GHOST = (0.09, 0.13, 0.18)
GHOST_LINE = (0.9, 0.5)
EPS = 1e-6
VIEW = np.array([1.0, 1.0, 1.0])
EMPTY = Polygon()


def iso(p):
    x, y, z = p
    return ((x - y) * C30, (x + y) * 0.5 - z)


# ---------- convex solids ----------
class Solid:
    def __init__(self, faces):
        self.faces = [np.array(f, float) for f in faces]
        self.planes = []
        c = np.mean(np.vstack(self.faces), axis=0)
        for f in self.faces:
            n = np.zeros(3)
            for i in range(len(f)):
                n += np.cross(f[i], f[(i + 1) % len(f)])
            n /= np.linalg.norm(n)
            if n @ (f.mean(axis=0) - c) < 0:
                n = -n
            self.planes.append((n, float(n @ f[0])))

    def moved(self, fn):
        return Solid([[fn(p) for p in f] for f in self.faces])


def box(x0, y0, z0, dx, dy, dz):
    x1, y1, z1 = x0 + dx, y0 + dy, z0 + dz
    return Solid([
        [(x0, y0, z1), (x0, y1, z1), (x1, y1, z1), (x1, y0, z1)],
        [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)],
        [(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)],
        [(x0, y0, z0), (x0, y0, z1), (x1, y0, z1), (x1, y0, z0)],
        [(x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0)],
        [(x0, y0, z0), (x0, y1, z0), (x0, y1, z1), (x0, y0, z1)],
    ])


def loft(lo, hi):
    """Convex solid between two rings with the same vertex count."""
    n = len(lo)
    faces = [list(hi), list(lo)[::-1]]
    for i in range(n):
        faces.append([lo[i], lo[(i + 1) % n], hi[(i + 1) % n], hi[i]])
    return Solid(faces)


def ring(cx, cy, z, r, n=40, a0=0.0):
    return [(cx + r * math.cos(a0 + 2 * math.pi * i / n), cy + r * math.sin(a0 + 2 * math.pi * i / n), z)
            for i in range(n)]


def cyl(cx, cy, z0, z1, r, n=40):
    return loft(ring(cx, cy, z0, r, n), ring(cx, cy, z1, r, n))


def cone(cx, cy, z0, z1, r0, r1, n=40):
    return loft(ring(cx, cy, z0, r0, n), ring(cx, cy, z1, max(r1, 0.02), n))


def prism(pts, z0, z1):
    return loft([(x, y, z0) for x, y in pts], [(x, y, z1) for x, y in pts])


def sphere(cx, cy, cz, r, nu=36, nv=18):
    faces = []

    def pt(i, j):
        t, f = 2 * math.pi * i / nu, math.pi * j / nv
        return (cx + r * math.sin(f) * math.cos(t), cy + r * math.sin(f) * math.sin(t), cz + r * math.cos(f))

    for j in range(nv):
        for i in range(nu):
            q = []
            for p in (pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1)):
                if all(math.dist(p, u) > 1e-9 for u in q):
                    q.append(p)
            if len(q) >= 3:
                faces.append(q)
    return Solid(faces)


def rot_z(solid, deg, cx=0.0, cy=0.0):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return solid.moved(lambda p: (cx + (p[0] - cx) * c - (p[1] - cy) * s, cy + (p[0] - cx) * s + (p[1] - cy) * c, p[2]))


def clip(poly, n, d):
    out = []
    m = len(poly)
    for i in range(m):
        a, b = poly[i], poly[(i + 1) % m]
        da, db = n @ a - d, n @ b - d
        if da <= 0:
            out.append(a)
        if (da < 0) != (db < 0) and da != db:
            out.append(a + da / (da - db) * (b - a))
    return out


def inside(poly, solid, grow):
    for n, d in solid.planes:
        poly = clip(poly, n, d + grow)
        if len(poly) < 3:
            return []
    return poly


class Frag:
    """A visible face region, kept in 2D coordinates of its plane."""

    # Rounding the corners of a thin part would eat all of it.
    thin = False
    # How far the tones of a round body lie apart, a wider step makes a smaller file.
    step = STEP

    def __init__(self, n, d, region, src, face):
        self.n, self.d, self.region, self.src, self.face = n, d, region, src, face
        self.k = int(np.argmax(np.abs(n)))
        self.ax = [i for i in range(3) if i != self.k]

    def lift(self, a, b):
        p = np.zeros(3)
        p[self.ax[0]], p[self.ax[1]] = a, b
        p[self.k] = (self.d - self.n[self.ax[0]] * a - self.n[self.ax[1]] * b) / self.n[self.k]
        return p

    def screen(self):
        s = [iso(self.lift(*q)) for q in ((0, 0), (1, 0), (0, 1))]
        m = [s[1][0] - s[0][0], s[2][0] - s[0][0], s[1][1] - s[0][1], s[2][1] - s[0][1], s[0][0], s[0][1]]
        return affinity.affine_transform(self.region, m)

    def depth(self, u, v):
        x0 = (u / C30 + 2 * v) / 2
        y0 = (2 * v - u / C30) / 2
        return (self.d - self.n @ np.array([x0, y0, 0.0])) / (self.n @ VIEW)

    def tone(self):
        """0 for a face along x, MID along y, 1 for one that looks up."""
        v = self.n[1] ** 2 * MID + self.n[2] ** 2 if self.n[2] > -1e-9 else self.n[1] ** 2 * MID
        return round(round(float(v) / self.step) * self.step, 3) if v < 0.97 else 1.0


def frags_of(solid, src=0, keep_out=(), keep_in=(), flip=False, only=None):
    """Front faces of a solid, minus what lies inside keep_out solids, limited to keep_in solids.

    keep_out holds solids or (solid, grow) pairs. A positive grow also drops faces lying on that solid's surface, which
    is how coincident faces of a union go away."""
    out = []
    for fi, (face, (n, d)) in enumerate(zip(solid.faces, solid.planes)):
        if only is not None and not only(fi, n):
            continue
        nn, dd = (-n, -d) if flip else (n, d)
        if nn @ VIEW <= 1e-6:
            continue
        k = int(np.argmax(np.abs(n)))
        ax = [i for i in range(3) if i != k]
        flat2 = lambda pts: Polygon([(p[ax[0]], p[ax[1]]) for p in pts]).buffer(0)
        region = flat2(face)
        for s in keep_in:
            poly = inside(list(face), s, EPS)
            region = region.intersection(flat2(poly)) if len(poly) >= 3 else EMPTY
        for s in keep_out:
            s, grow = s if isinstance(s, tuple) else (s, -EPS)
            poly = inside(list(face), s, grow)
            if len(poly) >= 3:
                region = region.difference(flat2(poly))
        if region.area > 1e-4:
            out.append(Frag(nn, dd, region, src, fi))
    return out


def union_frags(solids, src=0, touching=None):
    """Faces of a union of convex solids. touching(i, j) can skip pairs that never meet."""
    out = []
    for i, s in enumerate(solids):
        ko = [(o, -EPS if j < i else EPS) for j, o in enumerate(solids)
              if j != i and (touching is None or touching(i, j))]
        out += frags_of(s, src, keep_out=ko)
    return out


def affine_depth(f):
    d0 = f.depth(0.0, 0.0)
    return (f.depth(1.0, 0.0) - d0, f.depth(0.0, 1.0) - d0, d0)


def halfplane(a, b, c):
    sq = [(-300, -300), (300, -300), (300, 300), (-300, 300)]
    out = []
    for i in range(4):
        p, q = sq[i], sq[(i + 1) % 4]
        fp, fq = a * p[0] + b * p[1] + c, a * q[0] + b * q[1] + c
        if fp > 0:
            out.append(p)
        if (fp > 0) != (fq > 0):
            t = fp / (fp - fq)
            out.append((p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])))
    return Polygon(out) if len(out) >= 3 else EMPTY


def visible(frags):
    """Each fragment's screen region with whatever lies in front of it removed."""
    sc = [shapely.set_precision(f.screen().buffer(0), 1e-5) for f in frags]
    dp = [affine_depth(f) for f in frags]
    bb = [g.bounds for g in sc]
    vis = []
    for i in range(len(frags)):
        g = sc[i]
        for j in range(len(frags)):
            if i == j or bb[i][2] < bb[j][0] or bb[j][2] < bb[i][0] or bb[i][3] < bb[j][1] or bb[j][3] < bb[i][1]:
                continue
            ov = sc[i].intersection(sc[j])
            if ov.area < 1e-4:
                continue
            a, b, c = dp[j][0] - dp[i][0], dp[j][1] - dp[i][1], dp[j][2] - dp[i][2] - 1e-6
            try:
                g = g.difference(ov.intersection(halfplane(a, b, c)))
            except shapely.errors.GEOSException:
                g = shapely.set_precision(g.buffer(0), 1e-4).difference(shapely.set_precision(ov.intersection(halfplane(a, b, c)).buffer(0), 1e-4))
        vis.append(g)
    return vis


def shade(frags, vis=None):
    vis = [f.screen() for f in frags] if vis is None else vis
    vis = [shapely.set_precision(v, 1e-4) for v in vis]
    tones = {}
    srcs = {}
    for f, g in zip(frags, vis):
        tones.setdefault(f.tone(), []).append(g)
        srcs.setdefault(f.src, []).append(g)
    sil = unary_union(vis).buffer(0.01).buffer(-0.01)
    return dict(sil=sil, tones={t: unary_union(v) for t, v in tones.items()}, srcs=[unary_union(v) for v in srcs.values()])


def tinted(k, t):
    """The opacity of tone t in the (x, y, up) opacities k."""
    x, y, up = k
    return x + (y - x) * t / MID if t <= MID else y + (up - y) * (t - MID) / (1 - MID)


# ---------- 2D paths ----------
_TOK = re.compile(r"[MmLlHhVvCcSsQqAaZz]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?")


def _arc(p0, rx, ry, phi, large, sweep, p1, n=24):
    if rx == 0 or ry == 0:
        return [p1]
    cp, sp = math.cos(math.radians(phi)), math.sin(math.radians(phi))
    dx, dy = (p0[0] - p1[0]) / 2, (p0[1] - p1[1]) / 2
    x1, y1 = cp * dx + sp * dy, -sp * dx + cp * dy
    lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1
    co = math.sqrt(max(0, num / (rx * rx * y1 * y1 + ry * ry * x1 * x1)))
    if large == sweep:
        co = -co
    cx1, cy1 = co * rx * y1 / ry, -co * ry * x1 / rx
    cx = cp * cx1 - sp * cy1 + (p0[0] + p1[0]) / 2
    cy = sp * cx1 + cp * cy1 + (p0[1] + p1[1]) / 2
    ang = lambda ux, uy, vx, vy: math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
    t1 = ang(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry)
    dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry)
    if not sweep and dt > 0:
        dt -= 2 * math.pi
    elif sweep and dt < 0:
        dt += 2 * math.pi
    out = []
    for i in range(1, n + 1):
        t = t1 + dt * i / n
        x, y = rx * math.cos(t), ry * math.sin(t)
        out.append((cp * x - sp * y + cx, sp * x + cp * y + cy))
    return out


def subpaths(d, n=16):
    """Sample an svg path into (points, closed) runs."""
    tok = _TOK.findall(d)
    i, cmd = 0, None
    cur, start, last_c = (0.0, 0.0), (0.0, 0.0), None
    runs, pts = [], []

    def num():
        nonlocal i
        v = float(tok[i])
        i += 1
        return v

    def flush(closed):
        nonlocal pts
        if len(pts) > 1:
            runs.append((pts, closed))
        pts = []

    while i < len(tok):
        if tok[i].isalpha():
            cmd = tok[i]
            i += 1
        rel = cmd.islower()
        c = cmd.upper()
        ox, oy = cur if rel else (0.0, 0.0)
        if c == "M":
            flush(False)
            cur = (ox + num(), oy + num())
            start = cur
            pts = [cur]
            cmd = "l" if rel else "L"
            last_c = None
        elif c == "L":
            cur = (ox + num(), oy + num())
            pts.append(cur)
            last_c = None
        elif c == "H":
            cur = ((cur[0] if rel else 0) + num(), cur[1])
            pts.append(cur)
            last_c = None
        elif c == "V":
            cur = (cur[0], (cur[1] if rel else 0) + num())
            pts.append(cur)
            last_c = None
        elif c in "CS":
            if c == "C":
                c1 = (ox + num(), oy + num())
            else:
                c1 = (2 * cur[0] - last_c[0], 2 * cur[1] - last_c[1]) if last_c else cur
            c2 = (ox + num(), oy + num())
            p = (ox + num(), oy + num())
            for k in range(1, n + 1):
                t = k / n
                a, b, cc, e = (1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t * t, t ** 3
                pts.append((a * cur[0] + b * c1[0] + cc * c2[0] + e * p[0], a * cur[1] + b * c1[1] + cc * c2[1] + e * p[1]))
            last_c, cur = c2, p
        elif c == "Q":
            c1 = (ox + num(), oy + num())
            p = (ox + num(), oy + num())
            for k in range(1, n + 1):
                t = k / n
                pts.append(((1 - t) ** 2 * cur[0] + 2 * (1 - t) * t * c1[0] + t * t * p[0],
                            (1 - t) ** 2 * cur[1] + 2 * (1 - t) * t * c1[1] + t * t * p[1]))
            cur, last_c = p, None
        elif c == "A":
            rx, ry, phi, la, sw = num(), num(), num(), num(), num()
            p = (ox + num(), oy + num())
            pts += _arc(cur, rx, ry, phi, int(la), int(sw), p)
            cur, last_c = p, None
        elif c == "Z":
            cur = start
            flush(True)
            pts = [cur]
            last_c = None
    flush(False)
    return runs


def stroke(d, w=W, cap="round"):
    geoms = []
    for pts, closed in subpaths(d):
        line = LineString(pts + [pts[0]] if closed else pts)
        geoms.append(line.buffer(w / 2, quad_segs=8, cap_style=cap, join_style="round"))
    return unary_union(geoms)


def fill(d):
    geoms = [Polygon(pts).buffer(0) for pts, _ in subpaths(d) if len(pts) >= 3]
    out = EMPTY
    for g in geoms:
        out = out.symmetric_difference(g)
    return out


def dot(x, y, r):
    return Point(x, y).buffer(r, quad_segs=12)


def circle(x, y, r, w=W):
    return Point(x, y).buffer(r + w / 2, quad_segs=16).difference(Point(x, y).buffer(r - w / 2, quad_segs=16))


def soft(g, r=SOFT):
    return g.buffer(-r, quad_segs=4).buffer(r, quad_segs=4) if not g.is_empty else g


def over(base, target):
    return 1 - (1 - target) / (1 - base) if base < 1 else 1.0


def d_of(g):
    out = []
    polys = [g] if isinstance(g, Polygon) else [p for p in getattr(g, "geoms", []) if isinstance(p, Polygon)]
    for p in polys:
        if p.is_empty or p.area < 0.04:
            continue
        p = p.simplify(0.03)
        for r in [p.exterior] + list(p.interiors):
            cs = list(r.coords)[:-1]
            out.append("M" + " ".join(f"{round(x, 2):g} {round(y, 2):g}" for x, y in cs) + "z")
    return "".join(out)


def path(g, a):
    d = d_of(g)
    if not d or a <= 0.001:
        return ""
    op = "" if a >= 0.999 else f' fill-opacity="{round(a, 2):g}"'
    return f'<path d="{d}"{op} fill-rule="evenodd"/>'


# ---------- scenes ----------
class Scene:
    """Elements back to front. Iso scenes take 3D points and fit themselves into the 24 grid, flat scenes draw in it."""

    def __init__(self, flat=False, fit=FIT, box=None):
        self.flat, self.fitsize, self.fitbox = flat, fit, box
        self.els = []

    # 3D content
    def solid(self, frags, kind="body", concave=False, group=None, gap=True, soft=None):
        """Solids of one group touch without a gap. gap may also be a width, soft is how far corners are rounded."""
        if soft is None:
            soft = 0.12 if group or any(f.thin for f in frags) else SOFT
        self.els.append(dict(t="csg", kind=kind, frags=frags, concave=concave, group=group, gap=gap, soft=soft))
        return self

    def part(self, part, kind="body"):
        """A shaded dict (sil, top, left) already in iso coordinates."""
        self.els.append(dict(t="part", kind=kind, part=part))
        return self

    def line(self, pts, w=W, accent=False, alpha=1.0, closed=False, gap=True, cap="round"):
        self.els.append(dict(t="line", pts=pts, w=w, accent=accent, alpha=alpha, closed=closed, gap=gap, cap=cap))
        return self

    def poly(self, pts, accent=False, alpha=1.0, gap=True):
        self.els.append(dict(t="poly", pts=pts, accent=accent, alpha=alpha, gap=gap))
        return self

    def arrow(self, a, b, w=W, head=3.0, accent=True, alpha=1.0):
        self.els.append(dict(t="arrow", a=a, b=b, w=w, head=head, accent=accent, alpha=alpha))
        return self

    def shadow(self, pts, alpha):
        """Dims what lies behind an outline, for a part that is hidden there."""
        self.els.append(dict(t="shadow", pts=pts, alpha=alpha))
        return self

    def knock(self, pts, w=1.0, closed=False):
        self.els.append(dict(t="knock", pts=pts, w=w, closed=closed))
        return self

    # 24 grid content, placed after the fit
    def geom(self, g, accent=False, alpha=1.0, gap=True):
        self.els.append(dict(t="geom", g=g, accent=accent, alpha=alpha, gap=gap))
        return self

    def cut(self, g):
        self.els.append(dict(t="cut", g=g))
        return self

    def _proj(self, p):
        return tuple(p) if self.flat or len(p) == 2 else iso(p)

    def render(self):
        """Returns (base svg, accent svg or None)."""
        solid_frags = [f for e in self.els if e["t"] == "csg" and e["kind"] not in ("ghost", "xray") for f in e["frags"]]
        vis = dict(zip(map(id, solid_frags), visible(solid_frags))) if solid_frags else {}
        for e in self.els:
            if e["t"] == "csg":
                fr = e["frags"]
                if e["kind"] in ("ghost", "xray"):
                    e["part"] = shade(fr, visible(fr) if e.get("concave") else None)
                else:
                    e["part"] = shade(fr, [vis[id(f)] for f in fr])
        T = self._fit()
        items = []
        for e in self.els:
            t = e["t"]
            if t in ("csg", "part"):
                p = e["part"]
                tones = p.get("tones") or {MID: p["left"], 1.0: p["top"]}
                p = dict(sil=T(p["sil"]), srcs=[T(g) for g in p.get("srcs", [])], tones={t: T(g) for t, g in tones.items()})
                kind = e["kind"]
                sil = soft(p["sil"], e.get("soft", SOFT))
                if kind == "fused" and len(p["srcs"]) > 1:
                    a, b = p["srcs"][0], unary_union(p["srcs"][1:])
                    sil = sil.difference(a.buffer(SEAM / 2).intersection(b.buffer(SEAM / 2)))
                items.append(dict(kind=kind, sil=sil, tones=p["tones"], gap=e.get("gap", True) and kind != "ghost",
                                  group=e.get("group")))
            elif t in ("line", "arrow", "poly"):
                g = self._stroke_geom(e, T)
                items.append(dict(kind="flat", sil=g, accent=e["accent"], alpha=e["alpha"], gap=e.get("gap", True)))
            elif t == "geom":
                items.append(dict(kind="flat", sil=e["g"], accent=e["accent"], alpha=e["alpha"], gap=e["gap"]))
            elif t == "shadow":
                g = Polygon(self._pts(e["pts"])).intersection(unary_union([it["sil"] for it in items if it["kind"] == "body"]))
                for it in items:
                    if it["kind"] == "body":
                        it["sil"] = it["sil"].difference(g)
                items.append(dict(kind="flat", sil=g, accent=False, alpha=e["alpha"], gap=False))
            elif t in ("knock", "cut"):
                g = e["g"] if t == "cut" else self._line_geom(e["pts"], e["w"], e["closed"], T)
                for it in items:
                    it["sil"] = it["sil"].difference(g)
        for i in range(len(items)):
            for j in range(i + 1, len(items)):
                gap = items[j]["gap"]
                if gap and (items[j].get("group") is None or items[i].get("group") != items[j]["group"]):
                    hole = items[j]["sil"].buffer(GAP if gap is True else gap, quad_segs=6)
                    items[i]["sil"] = items[i]["sil"].difference(hole)
        base, acc = [], []
        for it in items:
            k = it["kind"]
            if k == "flat":
                (acc if it["accent"] else base).append(path(it["sil"], it["alpha"]))
                continue
            if k == "ghost":
                tint = GHOST
                out = base
            else:
                tint = BODY if k == "body" else FULL
                out = acc if k in ("changed", "fused", "xray") else base
            sil = it["sil"]
            low = tint[0]
            out.append(path(sil, low))
            # Each tone covers every lighter one too, so no seam shows between the bands of a round body.
            levels = sorted(t for t in it["tones"] if t > 0)
            for i, t in enumerate(levels):
                a = tinted(tint, t)
                lit = unary_union([it["tones"][u] for u in levels[i:]]).buffer(0.01).buffer(-0.01)
                out.append(path(lit.intersection(sil), over(low, a)))
                low = a
            if k == "ghost":
                lw, la = GHOST_LINE
                edge = sil.difference(sil.buffer(-lw, quad_segs=6))
                base.append(path(edge, la))
        wrap = lambda el: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">' + "".join(el) + "</svg>\n"
        acc = [a for a in acc if a]
        return wrap(base), (wrap(acc) if acc else None)

    def _fit(self):
        if self.flat:
            return lambda g: g
        geoms, pad = [], 0.0
        for e in self.els:
            if e["t"] in ("csg", "part"):
                geoms.append(e["part"]["sil"])
            elif e["t"] in ("line", "poly", "arrow"):
                pts = e["pts"] if e["t"] != "arrow" else [e["a"], e["b"]]
                geoms.append(LineString([self._proj(p) for p in pts]) if len(pts) > 1 else Point(self._proj(pts[0])))
                pad = max(pad, e.get("w", 0) / 2, e.get("head", 0) * 0.45)
        minx, miny, maxx, maxy = shapely.total_bounds(geoms)
        x0, y0, x1, y1 = self.fitbox or (12 - self.fitsize / 2, 12 - self.fitsize / 2, 12 + self.fitsize / 2, 12 + self.fitsize / 2)
        s = min((x1 - x0 - 2 * pad) / max(maxx - minx, 1e-6), (y1 - y0 - 2 * pad) / max(maxy - miny, 1e-6), 1.4)
        cx, cy = (minx + maxx) / 2, (miny + maxy) / 2
        tx, ty = (x0 + x1) / 2, (y0 + y1) / 2
        self.scale = s
        self.T_pt = lambda p: ((p[0] - cx) * s + tx, (p[1] - cy) * s + ty)
        return lambda g: affinity.translate(affinity.scale(g, s, s, origin=(cx, cy)), tx - cx, ty - cy)

    def _pts(self, pts):
        q = [self._proj(p) for p in pts]
        return q if self.flat else [self.T_pt(p) for p in q]

    def _line_geom(self, pts, w, closed, T, cap="round"):
        q = self._pts(pts)
        if len(q) == 1:
            return Point(q[0]).buffer(w / 2, quad_segs=10)
        if closed:
            q = q + [q[0]]
        return LineString(q).buffer(w / 2, quad_segs=8, cap_style=cap, join_style="round")

    def _stroke_geom(self, e, T):
        if e["t"] == "line":
            return self._line_geom(e["pts"], e["w"], e["closed"], T, e.get("cap", "round"))
        if e["t"] == "poly":
            return Polygon(self._pts(e["pts"])).buffer(0)
        a, b = self._pts([e["a"], e["b"]])
        return arrow2d(a, b, e["w"], e["head"])


def arrow2d(a, b, w=W, head=3.0):
    dx, dy = b[0] - a[0], b[1] - a[1]
    L = math.hypot(dx, dy)
    ux, uy = dx / L, dy / L
    nx, ny = -uy, ux
    hb = (b[0] - ux * head, b[1] - uy * head)
    shaft = LineString([a, (b[0] - ux * head * 0.6, b[1] - uy * head * 0.6)]).buffer(w / 2, quad_segs=8, cap_style="round")
    tip = Polygon([b, (hb[0] + nx * head * 0.62, hb[1] + ny * head * 0.62), (hb[0] - nx * head * 0.62, hb[1] - ny * head * 0.62)])
    return unary_union([shaft, tip.buffer(0.35, quad_segs=4).buffer(-0.15)])
