"""The node graphs the shipped materials are made of. `a` to `b` are colors, `lo` to `hi` a gloss."""

from pathlib import Path

PATTERNS = Path(__file__).resolve().parents[2] / "crates/fundacad-osl/src/patterns"


def node(id, kind, params=None, **links):
    out = {"id": id, "type": kind}
    if params:
        out["params"] = params
    if links:
        out["in"] = {k: v.replace(".", ":") for k, v in links.items()}
    return out


def noise(id, scale, detail=3, rough=0.55, position=None, **more):
    at = {"position": position} if position else {}
    return node(id, "noise", {"scale": scale, "detail": detail, "roughness": rough, **more}, **at)


def mix(id, t, a, b):
    """`a` where `t` is 0, `b` where it is 1."""
    return node(id, "mix", {"a": a, "b": b}, t=t)


def blend(id, t, a, b):
    return node(id, "mix", {"t": t}, a=a, b=b)


def ramp(id, t, a, b):
    return node(id, "ramp", {"colorA": a, "colorB": b}, t=t)


def stops(id, t, *at):
    return node(id, "colorramp", {"stops": ";".join(f"{p}:{c}" for p, c in at)}, t=t)


def bump(id, height, strength, depth):
    return node(id, "bump", {"strength": strength, "distance": depth}, height=height)


def graph(nodes, **surface):
    links = {k: v.replace(".", ":") for k, v in surface.items()}
    ends = [{"id": "bsdf", "type": "principled", "in": links}, {"id": "out", "type": "output", "in": {"surface": "bsdf"}}]
    return {"nodes": nodes + ends, "output": "out"}


def over(nodes, a, b, t):
    """The surface `a` with `b` over it where `t` is 1."""
    ends = [node("mix", "mixmaterials", None, a=a, b=b, t=t), node("out", "output", None, surface="mix")]
    return {"nodes": nodes + ends, "output": "out"}


def drift(scale, lo, hi):
    return graph([noise("noise", scale), mix("rough", "noise", lo, hi)], roughness="rough")


def worked(scale, lo, hi, a, b):
    """The gloss and a faint shift in color from one noise."""
    return graph([noise("noise", scale), mix("rough", "noise", lo, hi), ramp("tone", "noise", a, b)],
                 roughness="rough", baseColor="tone")


def tarnished(lo, hi, bright, dull):
    return graph([noise("noise", 22, 4), mix("rough", "noise", lo, hi), stops("tone", "noise", (0.3, bright), (0.8, dull))],
                 roughness="rough", baseColor="tone")


def brushed(a, b, lo, hi):
    return graph([
        node("brush", "brushed", {"scale": 8}),
        noise("noise", 20, 2, 0.5),
        blend("streaks", 0.35, "brush", "noise"),
        ramp("tone", "brush", a, b),
        mix("rough", "streaks", lo, hi),
        bump("bump", "brush", 0.3, 0.02),
    ], baseColor="tone", roughness="rough", normal="bump")


def grained(scale, strength, depth, lo, hi):
    return graph([
        noise("grain", scale, 3, 0.6),
        bump("bump", "grain", strength, depth),
        noise("noise", 15),
        mix("rough", "noise", lo, hi),
    ], normal="bump", roughness="rough")


def layers(height, depth, lo, hi):
    """The layers of a 3D print, stacked along the body's own Z."""
    return graph([
        node("place", "position"),
        node("along", "split", None, vector="place.body"),
        node("turns", "remap", {"fromMin": 0, "fromMax": height, "toMin": 0, "toMax": 6.2832}, value="along.z"),
        node("ridge", "math", {"op": "sine"}, a="turns"),
        node("bead", "remap", {"fromMin": -1, "fromMax": 1, "toMin": 0, "toMax": 1}, value="ridge"),
        bump("bump", "bead", 0.5, depth),
        noise("noise", 9, 2, 0.5),
        mix("rough", "noise", lo, hi),
    ], normal="bump", roughness="rough")


def solid(pale, dark, pore, ray, rough, relief=0.1, **wood):
    """Solid wood. `rough` is the gloss of the wood and of its pores."""
    return graph([
        node("wood", "solidwood", {"colorA": pale, "colorB": dark, "poreColor": pore, "rayColor": ray, **wood}),
        mix("rough", "wood.pores", *rough),
        bump("bump", "wood.height", 0.6, relief),
    ], baseColor="wood", roughness="rough", normal="bump")


def script(id, pattern, params=None, **links):
    """One of our own patterns in Open Shading Language, its text goes into the material."""
    code = (PATTERNS / f"{pattern}.osl").read_text(encoding="utf-8")
    return node(id, "script", {"code": code, "unit": 1, **(params or {})}, **links)


def metallic(size, a, b, edge, rough=0.26, far=0.36, tilt=0.12):
    """Flakes that face their own way, each from `a` to `b`, darker toward `edge` where the surface turns away."""
    return graph([
        node("flakes", "flakes", {"scale": size, "cover": 0.95, "tilt": tilt}),
        ramp("flake", "flakes", a, b),
        node("away", "fresnel", {"power": 1.6}),
        node("tone", "blend", {"bColor": edge}, a="flake", t="away"),
        faded("rough", "flakes", rough, far),
    ], baseColor="tone", normal="flakes.normal", roughness="rough")


def muted(color, by):
    """`color` taken `by` of the way to its own gray."""
    rgb = [int(color[i:i + 2], 16) for i in (1, 3, 5)]
    gray = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
    return "#" + "".join(f"{round(c + (gray - c) * by):02x}" for c in rgb)


def glitter(id, size, share, tilt, cutoff=0.02):
    """Single flakes over `share` of the surface, and `id`-there, 1 on them."""
    return [
        node(id, "flakes", {"scale": size, "cover": share, "tilt": tilt}),
        node(f"{id}-on", "math", {"op": "greater", "b": cutoff}, a=id),
        node(f"{id}-there", "mix", {"b": share}, a=f"{id}-on", t=f"{id}.unseen"),
    ]


def under(id, top, base, there, depth):
    return node(id, "layer", {"depth": depth}, top=top, base=base, cover=there)


def layered(nodes, top, base, there, depth):
    """The Material node with the links `top` over the plain surface `base`, which lies `depth` mm deeper."""
    return {"nodes": nodes + [
        node("bsdf", "principled", None, **top),
        base,
        under("layers", "bsdf", base["id"], there, depth),
        node("out", "output", None, surface="layers"),
    ], "output": "out"}


def shifting(*colors):
    """Flakes whose color goes with the angle they are seen at, from facing the eye to edge on, and a few brighter ones
    closer to the top."""
    at = [1 - 0.72 * i / (len(colors) - 1) for i in range(len(colors))]
    return layered(glitter("spark", 0.09, 0.08, 0.14) + [
        node("eye", "direction"),
        node("flakes", "flakes", {"scale": 0.07, "cover": 0.95, "tilt": 0.1}),
        node("facing", "vectormath", {"op": "dot"}, a="flakes.normal", b="eye.view"),
        stops("hue", "facing.value", *reversed(list(zip(at, colors)))),
        ramp("shade", "flakes", "#cfcfcf", "#ffffff"),
        node("tone", "blend", {"mode": "multiply", "t": 1}, a="hue", b="shade"),
        node("bright", "blend", {"bColor": "#ffffff", "t": 0.12}, a="hue"),
        faded("rough", "flakes", 0.26, 0.34),
    ], {"baseColor": "bright", "normal": "spark.normal", "roughness": "rough"},
        node("paint", "surface", {"metallic": 1}, baseColor="tone", normal="flakes.normal", roughness="rough"), "spark-there", 0.05)


def pearl(ground, near, far, share):
    """Fine flakes in a clear layer over a plain color, their own going from `near` to `far` as the surface turns."""
    return layered(glitter("flakes", 0.05, share, 0.12) + [
        node("away", "fresnel", {"power": 1.2}),
        ramp("tone", "away", near, far),
        faded("rough", "flakes", 0.28, 0.36),
    ], {"baseColor": "tone", "normal": "flakes.normal", "roughness": "rough"},
        node("ground", "surface", {"baseColorColor": ground, "roughness": 0.5}), "flakes-there", 0.04)


def pick(id, t, a, b):
    """`a` or `b` by `t`, all three linked."""
    return node(id, "mix", None, t=t, a=a, b=b)


def plated(scale, a, b, lo, hi):
    """The crystals hot dip zinc freezes into."""
    return graph([
        node("cells", "voronoi", {"scale": scale}),
        noise("noise", 9),
        blend("spangle", 0.35, "cells.random", "noise"),
        ramp("tone", "spangle", a, b),
        mix("rough", "spangle", lo, hi),
    ], baseColor="tone", roughness="rough")


def raised(kind, params, strength, depth, lo, hi):
    """A pattern that stands out of the sheet."""
    return graph([
        node("pattern", kind, params),
        bump("bump", "pattern", strength, depth),
        noise("noise", 14),
        mix("rough", "noise", lo, hi),
    ], normal="bump", roughness="rough")


def knurled(pitch, depth):
    return graph([
        node("left", "wave", {"scale": pitch, "angle": 0.6}),
        node("right", "wave", {"scale": pitch, "angle": 2.54}),
        node("both", "math", {"op": "min"}, a="left", b="right"),
        bump("bump", "both", 0.8, depth),
    ], normal="bump")


def woven(width, a, b, depth, lo=0.8, hi=0.95):
    """Threads that go over and under each other."""
    return graph([
        node("over", "checker", {"width": width}),
        node("warp", "wave", {"scale": width}),
        node("weft", "wave", {"scale": width, "angle": 1.5708}),
        pick("thread", "over.value", "warp", "weft"),
        noise("fuzz", width * 0.4, 2),
        blend("cloth", 0.25, "thread", "fuzz"),
        ramp("tone", "cloth", a, b),
        mix("rough", "cloth", hi, lo),
        bump("bump", "cloth", 0.7, depth),
    ], baseColor="tone", roughness="rough", normal="bump")


def faded(id, by, near, far):
    """`near` close by, `far` from where the pattern `by` is too small to see."""
    return node(id, "remap", {"toMin": near, "toMax": far}, value=f"{by}.unseen")


def cloth(weave, width, a, b, rough, far, stretch, strands=26, gap=0.04, bulge=0.5, turn=0, **surface):
    """Threads whose highlight runs across them, `a` up and `b` across. From afar both ways share one round one."""
    look = {"weave": weave, "width": width, "strands": strands, "gap": gap, "bulge": bulge, "turn": turn, "colorA": a, "colorB": b}
    return graph([node("weave", "weave", look), faded("rough", "weave", rough, far), faded("stretch", "weave", stretch, 0)],
                 baseColor="weave", roughness="rough", anisotropy="stretch", anisotropyRotation="weave.turn",
                 normal="weave.normal", **surface)


def hybrid(width, a, b, rough, dull, **surface):
    """A twill of the shiny fiber `a` one way and the plain thread `b` across."""
    return graph([node("weave", "weave", {"width": width, "colorA": a, "colorB": b}), mix("own", "weave.warp", dull, rough),
                  faded("shiny", "weave", 0.75, 0), node("stretch", "math", {"op": "multiply"}, a="shiny", b="weave.warp")],
                 baseColor="weave", roughness="own", metallic="weave.warp", anisotropy="stretch", anisotropyRotation="weave.turn",
                 normal="weave.normal", **surface)


def pressed(length, width, a, b, rough, far, stretch, strands=60, layers=0.4, tilt=0.1, uneven=0.8, **surface):
    """Chopped threads `b` pressed flat in the resin `a`."""
    look = {"length": length, "width": width, "strands": strands, "layers": layers, "tilt": tilt, "uneven": uneven,
            "colorA": a, "colorB": b}
    return graph([node("chips", "chips", look), faded("rough", "chips", rough, far), faded("stretch", "chips", stretch, 0)],
                 baseColor="chips", roughness="rough", anisotropy="stretch", anisotropyRotation="chips.turn",
                 normal="chips.normal", **surface)


def matted(length, width, resin, strand, deep, rough, far):
    """Thin chopped strands in clear resin, the lower ones fainter."""
    def strands(id, size, color, layers, tilt):
        return node(id, "chips", {"length": length * size, "width": width * size, "strands": 12, "layers": layers, "tilt": tilt,
                                  "uneven": 0.2, "colorA": resin, "colorB": color})
    return graph([strands("top", 1, strand, 0.8, 0.06), strands("low", 1.3, deep, 1.6, 0.03),
                  node("tone", "blend", {"t": 0.55}, a="low", b="top"), faded("rough", "top", rough, far)],
                 baseColor="tone", roughness="rough", normal="top.normal")


def chopped(scale, tones, lo, hi, strength=0.0, depth=0.05, long=(1, 1, 1)):
    """Flat chips pressed together, each in its own tone."""
    nodes = [
        node("place", "position"),
        node("strands", "mapping", {f"scale{a}": s for a, s in zip("XYZ", long)}, position="place.body"),
        node("chips", "flakes", {"scale": scale, "cover": 1, "uneven": 0.8}, position="strands"),
        node("fiber", "noise", {"scale": scale * 0.3, "detail": 3, "roughness": 0.6}, position="strands"),
        blend("chip", 0.25, "chips", "fiber"),
        stops("tone", "chip", *tones),
        mix("rough", "chips", lo, hi),
    ]
    links = {"baseColor": "tone", "roughness": "rough"}
    if strength:
        nodes.append(bump("bump", "chip", strength, depth))
        links["normal"] = "bump"
    return graph(nodes, **links)


def threads(woven, depth, low, high):
    """Threads woven over each other, `low` the gloss between them and `high` on top of them."""
    return graph([
        script("weave", "weave", woven),
        mix("rough", "weave.height", low, high),
        bump("bump", "weave.height", 0.7, depth),
    ], baseColor="weave.Color", roughness="rough", normal="bump")


def sponge(large, small, open_, deep, skin, depth):
    """Foam with open cells of two sizes."""
    def holes(id, scale):
        return [
            node(id, "voronoi", {"scale": scale}),
            mix(f"{id}size", f"{id}.random", 0, open_),
            node(f"{id}wall", "math", {"op": "subtract"}, a=id, b=f"{id}size"),
        ]
    return graph([
        *holes("large", large),
        *holes("small", small),
        node("wall", "math", {"op": "min"}, a="largewall", b="smallwall"),
        stops("open", "wall", (0, "#000000"), (0.12, "#ffffff")),
        ramp("tone", "open", deep, skin),
        node("depth", "remap", {"fromMin": -0.35, "fromMax": 0.15}, value="wall"),
        bump("bump", "depth", 0.9, depth),
    ], baseColor="tone", normal="bump")


def bent(size, by, detail=3, roughness=0.5):
    """`bent` is the place moved about by up to `by` mm in swirls of `size` mm."""
    return [
        node("place", "position"),
        noise("swirl", size, detail, roughness),
        node("middle", "vectormath", {"op": "subtract", "bX": 0.5, "bY": 0.5, "bZ": 0.5}, a="swirl"),
        node("push", "vectormath", {"op": "scale", "t": 2 * by}, a="middle"),
        node("bent", "vectormath", {"op": "add"}, a="place", b="push"),
    ]


def veined(deep, cloud, vein, scale, thin):
    """Marble that broke and healed: the cracks swell and run out, fine ones between broad ones."""
    return graph([
        *bent(0.9 * scale, 0.3 * scale, 5, 0.6),
        node("broad", "voronoi", {"feature": "edge", "scale": 1.7 * scale}, position="bent"),
        node("fine", "voronoi", {"feature": "edge", "scale": 0.55 * scale}, position="bent"),
        noise("patches", 0.8 * scale, 4),
        stops("swell", "patches", (0.4, "#1c1c1c"), (0.68, "#ffffff")),
        node("wide", "math", {"op": "divide"}, a="broad", b="swell"),
        node("narrow", "math", {"op": "divide"}, a="fine", b="swell"),
        stops("crack", "wide", (0, "#ffffff"), (thin, "#9a9a9a"), (2.5 * thin, "#1c1c1c"), (6 * thin, "#000000")),
        stops("hair", "narrow", (0, "#7a7a7a"), (0.6 * thin, "#2a2a2a"), (1.5 * thin, "#000000")),
        node("all", "math", {"op": "max"}, a="crack", b="hair"),
        ramp("ground", "patches", deep, cloud),
        node("light", "rgb", {"color": vein}),
        node("tone", "blend", None, a="ground", b="light", t="all"),
    ], baseColor="tone")


def speckled(scale, a, b, strength, depth, detail=3):
    return graph([
        noise("grain", scale, detail, 0.65),
        ramp("tone", "grain", a, b),
        bump("bump", "grain", strength, depth),
    ], baseColor="tone", normal="bump")


def tiled(kind, params, depth, joint_rough, rough):
    """Laid pieces with their joints cut in."""
    return graph([
        node("laid", kind, params),
        mix("rough", "laid.joint", rough, joint_rough),
        bump("bump", "laid.value", 0.6, depth),
    ], baseColor="laid.color", roughness="rough", normal="bump")


def printed(tone, height, depth, lo, hi):
    """[`layers`] in the colors of `tone`."""
    g = layers(height, depth, lo, hi)
    g["nodes"] = tone + g["nodes"]
    next(n for n in g["nodes"] if n["type"] == "principled")["in"]["baseColor"] = "tone"
    return g
