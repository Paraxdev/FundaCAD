"""Writes shipped.fmat and the filament pack, the materials a new document offers.

    python tools/materials/build.py

An id stays what it is once released, documents store it. Sizes are in mm, made for parts of 10 to 200 mm.
"""

import json
from pathlib import Path

from looks import *

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "crates/fundacad-core/assets/materials/shipped.fmat"
FILAMENTS = ROOT / "plugins/filaments.fmat"
MATERIALS = []
# What a field is without its key. Documents leave it out, so a value kept here would read as an edit.
DEFAULTS = {"metalness": 0.1, "roughness": 0.55, "ior": 1.5, "sheenRoughness": 0.8, "iridescenceIor": 1.33, "wearWidth": 1}


def add(group, id, name, color, g=None, **fields):
    m = {"id": id, "name": name, "color": color, "group": group}
    m.update((k, v) for k, v in fields.items() if DEFAULTS.get(k) != v)
    if g:
        m["surfaceGraph"] = g
    MATERIALS.append(m)


G = "metal"
add(G, "aluminum", "Aluminum, machined", "#a2a6aa", worked(14, 0.38, 0.5, "#9da1a5", "#a6aaae"), metalness=0.9, roughness=0.42)
add(G, "aluminum-brushed", "Aluminum, brushed", "#9b9fa3", brushed("#8c9094", "#a6aaae", 0.38, 0.52), metalness=0.9, roughness=0.42, anisotropy=0.5)
add(G, "aluminum-polished", "Aluminum, polished", "#a9acaf", drift(16, 0.08, 0.15), metalness=1, roughness=0.12)
add(G, "aluminum-blasted", "Aluminum, blasted", "#a5a8ab", grained(0.35, 0.35, 0.02, 0.56, 0.66), metalness=0.9, roughness=0.6)
add(G, "aluminum-cast", "Aluminum, die cast", "#8f9296", grained(0.9, 0.45, 0.04, 0.5, 0.64), metalness=0.85, roughness=0.56)
add(G, "aluminum-knurled", "Aluminum, knurled", "#a0a4a8", knurled(1.4, 0.4), metalness=0.95, roughness=0.32)
add(G, "aluminum-black", "Anodized, black", "#1b1c1f", grained(0.35, 0.25, 0.015, 0.4, 0.5), metalness=0.75, roughness=0.45)
for id, name, color in [("aluminum-gray", "gray", "#5a5e63"), ("aluminum-blue", "blue", "#1f4f9e"), ("aluminum-red", "red", "#a01f2a"),
                        ("aluminum-orange", "orange", "#c4581a"), ("aluminum-gold", "gold", "#b08a3a"),
                        ("aluminum-green", "green", "#2f7d4a"), ("aluminum-purple", "purple", "#5b3a94")]:
    add(G, id, f"Anodized, {name}", color, grained(0.35, 0.25, 0.015, 0.34, 0.44), metalness=0.85, roughness=0.38)
add(G, "steel", "Steel, machined", "#8f959b", graph([
    noise("noise", 12),
    mix("drift", "noise", 0.22, 0.33),
    node("scratches", "scratches", {"scale": 30, "angle": 0.6}),
    node("rough", "mix", {"b": 0.42}, t="scratches", a="drift"),
    ramp("tone", "noise", "#8a9096", "#949aa0"),
], roughness="rough", baseColor="tone"), metalness=0.95, roughness=0.28)
add(G, "steel-stainless", "Stainless, brushed", "#97999a", brushed("#8b8d8e", "#a2a4a4", 0.3, 0.42), metalness=0.95, roughness=0.34, anisotropy=0.6)
add(G, "steel-polished", "Stainless, polished", "#b3b6b8", drift(16, 0.05, 0.11), metalness=1, roughness=0.08)
add(G, "steel-tool", "Tool steel, ground", "#7d8287", graph([
    node("ground", "scratches", {"scale": 12}),
    noise("noise", 18, 2, 0.5),
    blend("marks", 0.4, "ground", "noise"),
    ramp("tone", "marks", "#757a80", "#8b9095"),
    mix("rough", "marks", 0.24, 0.38),
    bump("bump", "ground", 0.25, 0.015),
], baseColor="tone", roughness="rough", normal="bump"), metalness=0.95, roughness=0.3, anisotropy=0.4)
add(G, "steel-black", "Steel, black oxide", "#25272b", worked(10, 0.34, 0.5, "#212327", "#2c2f34"), metalness=0.8, roughness=0.42)
add(G, "steel-zinc", "Steel, zinc plated", "#a9adb0", worked(7, 0.24, 0.4, "#a0a6ad", "#b3b2a6"), metalness=0.95, roughness=0.32)
add(G, "steel-galvanized", "Steel, galvanized", "#9ea3a7", plated(4, "#747a80", "#bcc0c3", 0.26, 0.54), metalness=0.85, roughness=0.4)
add(G, "steel-plate", "Steel, tread plate", "#8b9095", raised("tiles", {"shape": "herringbone", "width": 8, "height": 2, "joint": 3, "rounded": 1}, 1, 1.4, 0.3, 0.44), metalness=0.9, roughness=0.36)
add(G, "steel-perforated", "Steel, perforated", "#94999e", graph([
    node("holes", "dots", {"spacing": 4, "diameter": 2.4, "shift": 0.5}),
    ramp("tone", "holes", "#94999e", "#08080a"),
    mix("metal", "holes", 0.9, 0),
    mix("rough", "holes", 0.34, 1),
], baseColor="tone", metallic="metal", roughness="rough"), metalness=0.9, roughness=0.34)
add(G, "steel-damascus", "Steel, damascus", "#6a6e73", graph([
    node("layers", "wave", {"scale": 4, "angle": 0.4, "distortion": 6}),
    stops("tone", "layers", (0.2, "#3e4145"), (0.45, "#6f7479"), (0.8, "#a0a4a8")),
    mix("rough", "layers", 0.46, 0.26),
    bump("bump", "layers", 0.3, 0.03),
], baseColor="tone", roughness="rough", normal="bump"), metalness=0.9, roughness=0.36)
add(G, "iron-cast", "Cast iron", "#4b4d50", graph([
    noise("sand", 0.6, 3, 0.6),
    bump("bump", "sand", 0.6, 0.05),
    noise("noise", 16),
    mix("rough", "noise", 0.55, 0.75),
    ramp("tone", "noise", "#45474a", "#56585b"),
], normal="bump", roughness="rough", baseColor="tone"), metalness=0.75, roughness=0.65)
add(G, "titanium", "Titanium, machined", "#9a9ea3", worked(12, 0.36, 0.5, "#94989e", "#a0a3a6"), metalness=0.9, roughness=0.42)
add(G, "titanium-brushed", "Titanium, brushed", "#8f9196", brushed("#828489", "#9b9da1", 0.34, 0.48), metalness=0.9, roughness=0.4, anisotropy=0.5)
add(G, "magnesium", "Magnesium, cast", "#83868a", grained(1.1, 0.45, 0.04, 0.6, 0.74), metalness=0.75, roughness=0.66)
add(G, "zinc", "Zinc, die cast", "#8b9096", worked(9, 0.38, 0.54, "#81878d", "#979b9f"), metalness=0.85, roughness=0.45)
add(G, "lead", "Lead", "#5d6167", tarnished(0.46, 0.66, "#6d7278", "#4c5056"), metalness=0.8, roughness=0.55)
add(G, "tungsten", "Tungsten carbide", "#5f6266", drift(10, 0.22, 0.32), metalness=0.95, roughness=0.26)
add(G, "nickel", "Nickel", "#aba496", drift(16, 0.14, 0.24), metalness=1, roughness=0.18)
add(G, "chrome", "Chrome", "#e8ecf0", metalness=1, roughness=0.03)
add(G, "brass", "Brass", "#c9a227", tarnished(0.24, 0.4, "#cca52a", "#b08d32"), metalness=0.9, roughness=0.3)
add(G, "brass-brushed", "Brass, brushed", "#b8963a", brushed("#a5842f", "#c9a648", 0.3, 0.44), metalness=0.95, roughness=0.36, anisotropy=0.6)
add(G, "brass-aged", "Brass, aged", "#7d6430", tarnished(0.34, 0.6, "#a88437", "#4d3f26"), metalness=0.8, roughness=0.46)
add(G, "bronze", "Bronze", "#8c6239", tarnished(0.28, 0.46, "#96683c", "#6d4c2e"), metalness=0.9, roughness=0.36)
add(G, "copper", "Copper", "#b06a3b", tarnished(0.2, 0.38, "#b56d3d", "#99593a"), metalness=0.95, roughness=0.25)
add(G, "copper-brushed", "Copper, brushed", "#ac6a45", brushed("#9a5b38", "#bd7a52", 0.3, 0.44), metalness=0.95, roughness=0.36, anisotropy=0.6)
add(G, "silver", "Silver", "#c9c8c4", drift(18, 0.1, 0.19), metalness=1, roughness=0.14)
add(G, "gold", "Gold", "#d4af37", drift(18, 0.16, 0.25), metalness=1, roughness=0.2)
add(G, "gold-rose", "Gold, rose", "#c98a6c", drift(18, 0.14, 0.23), metalness=1, roughness=0.18)
add(G, "gold-white", "Gold, white", "#c2bba9", drift(18, 0.1, 0.19), metalness=1, roughness=0.14)

G = "print"
first_filament = len(MATERIALS)
for id, name, color in [("pla-white", "PLA, white", "#e4e3df"), ("pla-gray", "PLA, gray", "#7d8186"),
                        ("pla-black", "PLA, black", "#1e1f22"), ("pla-orange", "PLA, orange", "#e0661a"),
                        ("pla-red", "PLA, red", "#b92a2c"), ("pla-yellow", "PLA, yellow", "#e2b21c"),
                        ("pla-green", "PLA, green", "#3f9a4f"), ("pla-blue", "PLA, blue", "#2560b8")]:
    add(G, id, name, color, layers(0.4, 0.05, 0.46, 0.56), metalness=0, roughness=0.5)
add(G, "pla-silk-gold", "PLA silk, gold", "#c79a3a", layers(0.4, 0.05, 0.26, 0.34), metalness=0.45, roughness=0.3, anisotropy=0.6, anisotropyRotation=90)
add(G, "pla-silk-silver", "PLA silk, silver", "#a6a9ae", layers(0.4, 0.05, 0.26, 0.34), metalness=0.5, roughness=0.3, anisotropy=0.6, anisotropyRotation=90)
add(G, "pla-silk-copper", "PLA silk, copper", "#b0643f", layers(0.4, 0.05, 0.26, 0.34), metalness=0.45, roughness=0.3, anisotropy=0.6, anisotropyRotation=90)
add(G, "pla-matte-black", "PLA matte, black", "#2a2b2e", layers(0.4, 0.04, 0.78, 0.88), metalness=0, roughness=0.84)
add(G, "pla-glitter-gold", "PLA glitter, gold on black", "#202126", over(
    layers(0.4, 0.05, 0.38, 0.48)["nodes"][:-1] + glitter("flakes", 0.42, 0.095, 0.35, cutoff=0.09) + [
        node("gold", "surface", {"baseColorColor": "#edb64e", "metallic": 1, "roughness": 0.23}, normal="flakes.normal"),
    ], "bsdf", "gold", "flakes-there"), metalness=0, roughness=0.43)
add(G, "pla-speckled", "PLA, speckled", "#d9d4c6", printed(glitter("specks", 0.42, 0.045, 0, cutoff=0.09) + [
    node("tone", "blend", {"aColor": "#d9d4c6", "bColor": "#353336"}, t="specks-there"),
], 0.4, 0.05, 0.57, 0.67), metalness=0, roughness=0.62)
add(G, "pla-marble", "PLA, marble", "#d6d4cf", printed([
    noise("specks", 0.9, 3, 0.7),
    stops("tone", "specks", (0.36, "#4b4c4e"), (0.42, "#a9a8a5"), (0.48, "#dddbd6")),
], 0.4, 0.05, 0.5, 0.6), metalness=0)
add(G, "pla-wood", "PLA, wood filled", "#a9804f", printed([
    noise("fibers", 0.8, 3, 0.7),
    ramp("tone", "fibers", "#8d6539", "#c39a66"),
], 0.4, 0.06, 0.8, 0.92), metalness=0, roughness=0.86)
add(G, "pla-glow", "PLA, glowing", "#c9eeb0", layers(0.4, 0.05, 0.48, 0.58), metalness=0, roughness=0.53, emissive=0.12, subsurfaceWeight=0.4, subsurfaceRadius=[0.6, 1, 0.5])
add(G, "petg-black", "PETG, black", "#17181a", layers(0.4, 0.05, 0.2, 0.3), metalness=0, roughness=0.25)
add(G, "petg-orange", "PETG, orange", "#e8742a", layers(0.4, 0.06, 0.16, 0.26), metalness=0, roughness=0.2, transmissionWeight=0.6, ior=1.57)
add(G, "petg-clear", "PETG, translucent", "#dfe9ee", layers(0.4, 0.06, 0.16, 0.26), metalness=0, roughness=0.2, transmissionWeight=0.85, ior=1.57)
add(G, "abs-white", "ABS print, white", "#dedacd", layers(0.4, 0.05, 0.56, 0.66), metalness=0, roughness=0.6)
add(G, "abs-black", "ABS print, black", "#1d1e20", layers(0.4, 0.05, 0.56, 0.66), metalness=0, roughness=0.6)
add(G, "asa-gray", "ASA, gray", "#6c7075", layers(0.4, 0.05, 0.68, 0.8), metalness=0, roughness=0.74)
add(G, "nylon-carbon", "Nylon, carbon filled", "#2b2c2f", printed([
    node("fibers", "flakes", {"scale": 0.07, "cover": 0.2, "tilt": 0}),
    ramp("tone", "fibers", "#27282b", "#3c3f44"),
], 0.4, 0.06, 0.76, 0.9), metalness=0.05, roughness=0.84)
add(G, "tpu-black", "TPU, black", "#222326", layers(0.4, 0.05, 0.66, 0.78), metalness=0, roughness=0.72, sheen=0.2)
add(G, "tpu-white", "TPU, white", "#dcdcd7", layers(0.4, 0.05, 0.5, 0.62), metalness=0, subsurfaceWeight=0.3, subsurfaceRadius=[1, 1, 0.95])
after_filaments = len(MATERIALS)
add(G, "nylon-sintered", "Nylon, sintered", "#dcdad4", grained(0.4, 0.6, 0.05, 0.84, 0.95), metalness=0, roughness=0.9)
add(G, "nylon-sintered-black", "Nylon, dyed black", "#232427", grained(0.4, 0.55, 0.05, 0.8, 0.92), metalness=0, roughness=0.86)
add(G, "steel-sintered", "Stainless, sintered", "#82837f", grained(0.5, 0.6, 0.05, 0.54, 0.7), metalness=0.8, roughness=0.62)

G = "resin"
add(G, "resin-gray", "Resin, gray", "#8b8f93", drift(12, 0.34, 0.42), metalness=0, roughness=0.38, subsurfaceWeight=0.25, subsurfaceRadius=[0.8, 0.8, 0.8], subsurfaceScale=0.6)
add(G, "resin-white", "Resin, white", "#e6e5e0", drift(12, 0.32, 0.4), metalness=0, roughness=0.36, subsurfaceWeight=0.4, subsurfaceRadius=[1, 0.96, 0.9], subsurfaceScale=0.8)
add(G, "resin-black", "Resin, black", "#1c1d1f", drift(12, 0.28, 0.36), metalness=0, roughness=0.32)
add(G, "resin-tough", "Resin, tough blue", "#4f7f97", drift(12, 0.38, 0.46), metalness=0, roughness=0.42, subsurfaceWeight=0.45, subsurfaceRadius=[0.4, 0.8, 1], subsurfaceScale=0.8)
add(G, "resin-castable", "Resin, castable", "#2f8a63", drift(12, 0.34, 0.44), metalness=0, roughness=0.39, subsurfaceWeight=0.6, subsurfaceRadius=[0.3, 1, 0.6])
add(G, "resin-dental", "Resin, dental", "#ddc79c", drift(12, 0.3, 0.4), metalness=0, roughness=0.35, subsurfaceWeight=0.6, subsurfaceRadius=[1, 0.8, 0.5])
add(G, "resin-clear", "Resin, clear", "#f3f0dc", metalness=0, roughness=0.12, transmissionWeight=1, attenuationColor="#e6dfa8", attenuationDistance=40)
add(G, "resin-amber", "Resin, amber", "#ffffff", metalness=0, roughness=0.08, transmissionWeight=1, attenuationColor="#d0691a", attenuationDistance=10)
add(G, "epoxy", "Epoxy, cast", "#ffffff", metalness=0, roughness=0.02, transmissionWeight=1, ior=1.55, attenuationColor="#f0e2b0", attenuationDistance=60)
add(G, "epoxy-blue", "Epoxy, blue swirl", "#1f6f9c", graph([
    noise("swirl", 14, 4, 0.5, distortion=2),
    stops("tone", "swirl", (0.3, "#0d3f6b"), (0.5, "#1f7fae"), (0.7, "#8fd0de")),
], baseColor="tone"), metalness=0.2, roughness=0.3, clearcoat=1, subsurfaceWeight=0.3, subsurfaceRadius=[0.3, 0.7, 1])

G = "plastic"
for id, name, color in [("plastic-white", "white", "#e8e8e8"), ("plastic-gray", "gray", "#83878c"), ("plastic-black", "black", "#1f2022"),
                        ("plastic-red", "red", "#b8262a"), ("plastic-orange", "orange", "#dc6418"),
                        ("plastic-yellow", "yellow", "#e3ac12"), ("plastic-green", "green", "#2f8b4d"), ("plastic-blue", "blue", "#1f58ac")]:
    add(G, id, f"Plastic, {name}", color, drift(25, 0.3, 0.37), metalness=0, roughness=0.34)
add(G, "plastic-textured-black", "Textured, black", "#2a2b2d", grained(0.3, 0.5, 0.02, 0.62, 0.78), metalness=0, roughness=0.7)
add(G, "plastic-textured-gray", "Textured, gray", "#9a9da1", grained(0.3, 0.5, 0.02, 0.62, 0.78), metalness=0, roughness=0.7)
add(G, "soft-touch", "Soft touch, black", "#26272a", drift(20, 0.7, 0.78), metalness=0, roughness=0.74, sheen=0.35, sheenRoughness=0.4)
add(G, "acrylic-opal", "Acrylic, opal white", "#f2f2ef", metalness=0, roughness=0.12, subsurfaceWeight=0.9, subsurfaceRadius=[1, 0.95, 0.9], subsurfaceScale=2.5)
add(G, "abs-natural", "ABS, natural", "#ddd3b4", drift(20, 0.36, 0.46), metalness=0, roughness=0.41, subsurfaceWeight=0.2, subsurfaceRadius=[1, 0.9, 0.7])
add(G, "polycarbonate", "Polycarbonate, clear", "#fafcfd", metalness=0, roughness=0.04, transmissionWeight=1, ior=1.585, attenuationColor="#cfe0ea", attenuationDistance=150)
add(G, "polycarbonate-smoked", "Polycarbonate, gray", "#ffffff", metalness=0, roughness=0.05, transmissionWeight=1, ior=1.585, attenuationColor="#7a756f", attenuationDistance=45)
add(G, "nylon-natural", "Nylon, natural", "#e3dcc6", drift(18, 0.44, 0.54), metalness=0, roughness=0.49, subsurfaceWeight=0.7, subsurfaceRadius=[1, 0.92, 0.75], subsurfaceScale=1.4)
add(G, "nylon-glass-filled", "Nylon, glass filled", "#2b2d2f", graph([
    node("fibers", "scratches", {"scale": 4, "angle": 0.3}),
    noise("noise", 1.2, 3, 0.6),
    blend("skin", 0.6, "fibers", "noise"),
    ramp("tone", "skin", "#232527", "#3b3d40"),
    mix("rough", "skin", 0.5, 0.68),
    bump("bump", "noise", 0.3, 0.02),
], baseColor="tone", roughness="rough", normal="bump"), metalness=0, roughness=0.6)
add(G, "acetal-white", "Acetal (POM), white", "#ecebe6", drift(18, 0.3, 0.4), metalness=0, roughness=0.35, subsurfaceWeight=0.45, subsurfaceRadius=[1, 1, 0.95])
add(G, "acetal-black", "Acetal (POM), black", "#1a1b1d", worked(12, 0.32, 0.44, "#18191b", "#212225"), metalness=0, roughness=0.38)
add(G, "ptfe", "PTFE", "#f0f0ed", drift(16, 0.5, 0.6), metalness=0, ior=1.35, subsurfaceWeight=0.7, subsurfaceRadius=[1, 1, 1], subsurfaceScale=1.2)
add(G, "peek", "PEEK", "#a98d64", worked(14, 0.38, 0.5, "#a08459", "#b3976e"), metalness=0, roughness=0.44)
add(G, "pvc-gray", "PVC, gray", "#737a80", drift(20, 0.38, 0.48), metalness=0, roughness=0.43)
add(G, "hdpe", "HDPE, natural", "#e4e7e6", drift(14, 0.42, 0.54), metalness=0, roughness=0.48, subsurfaceWeight=1, subsurfaceRadius=[1, 1, 1], subsurfaceScale=3)
add(G, "polypropylene", "Polypropylene", "#e6ebec", drift(14, 0.26, 0.36), metalness=0, roughness=0.31, ior=1.49, transmissionWeight=0.55, subsurfaceWeight=0.6, subsurfaceRadius=[1, 1, 1], subsurfaceScale=3)
add(G, "polyurethane", "Polyurethane, amber", "#d99a3a", drift(14, 0.24, 0.32), metalness=0, roughness=0.28, transmissionWeight=0.5, subsurfaceWeight=0.6, subsurfaceRadius=[1, 0.6, 0.2], subsurfaceScale=3)
add(G, "phenolic", "Phenolic, brown", "#43241a", graph([
    noise("flow", 12, 4, 0.6, distortion=1.2),
    stops("tone", "flow", (0.35, "#331a12"), (0.65, "#5b3222")),
], baseColor="tone"), metalness=0, roughness=0.24)

G = "composite"
FIBER = ("#3e3f43", "#3e3f43")
RESIN = {"clearcoat": 1, "clearcoatRoughness": 0.02, "clearcoatThickness": 0.3}
add(G, "carbon", "Carbon fiber, gloss", "#1c1d20", cloth("twill", 2, *FIBER, 0.46, 0.58, 0.75), metalness=1, roughness=0.46, **RESIN)
add(G, "carbon-satin", "Carbon fiber, satin", "#232427", cloth("twill", 2, *FIBER, 0.46, 0.58, 0.75), metalness=1, roughness=0.46, **{**RESIN, "clearcoatRoughness": 0.32})
add(G, "carbon-plain", "Carbon fiber, plain weave", "#1c1d20", cloth("plain", 2.5, *FIBER, 0.46, 0.58, 0.75), metalness=1, roughness=0.46, **RESIN)
add(G, "carbon-red", "Carbon fiber, red thread", "#5a1a1e", hybrid(2, "#3e3f43", "#a31119", 0.46, 0.45), metalness=1, roughness=0.46, **RESIN)
add(G, "carbon-forged", "Carbon fiber, forged", "#26272a", pressed(13, 4.8, "#050506", "#6e6f75", 0.42, 0.58, 0.75, metallic="chips.cover"), metalness=1, roughness=0.44, specularIntensity=0, **RESIN)
add(G, "aramid", "Aramid fiber", "#a88a2c", cloth("twill", 2, "#b5861c", "#b5861c", 0.42, 0.55, 0.75, strands=32, gap=0.03, bulge=0.5), metalness=0.35, roughness=0.45, **RESIN)
add(G, "fiberglass", "Fiberglass", "#b6bb9e", matted(14, 0.5, "#a2a787", "#dee2cc", "#bdc2a6", 0.4, 0.5), metalness=0, roughness=0.4, **RESIN, subsurfaceWeight=0.4, subsurfaceRadius=[0.9, 1, 0.8])
add(G, "glass-laminate", "Glass laminate", "#b9b571", cloth("plain", 0.8, "#8c8d60", "#989869", 0.4, 0.5, 0.4, strands=16, gap=0, bulge=0.3), metalness=0, roughness=0.42, **{**RESIN, "clearcoatRoughness": 0.28}, subsurfaceWeight=0.3, subsurfaceRadius=[0.9, 1, 0.5])
add(G, "circuit-board", "Circuit board", "#17593a", woven(0.7, "#134d32", "#1d6845", 0.015, 0.24, 0.34), metalness=0, roughness=0.3, clearcoat=0.5)

G = "paint"
add(G, "powder-black", "Powder coat, black", "#202124", grained(0.8, 0.45, 0.04, 0.5, 0.6), metalness=0, roughness=0.55)
add(G, "powder-white", "Powder coat, white", "#e2e2de", grained(0.8, 0.45, 0.04, 0.5, 0.6), metalness=0, roughness=0.55)
add(G, "powder-gray", "Powder coat, gray", "#6f747a", grained(0.8, 0.45, 0.04, 0.5, 0.6), metalness=0)
add(G, "powder-red", "Powder coat, red", "#9c2024", grained(0.8, 0.45, 0.04, 0.5, 0.6), metalness=0)
add(G, "powder-blue", "Powder coat, blue", "#1f4a86", grained(0.8, 0.45, 0.04, 0.5, 0.6), metalness=0)
add(G, "paint-gloss-red", "Gloss paint, red", "#a51321", metalness=0, roughness=0.42, clearcoat=1)
add(G, "paint-gloss-white", "Gloss paint, white", "#e9e9e6", metalness=0, roughness=0.42, clearcoat=1)
add(G, "paint-gloss-black", "Gloss paint, black", "#111214", metalness=0, roughness=0.42, clearcoat=1)
add(G, "paint-gloss-blue", "Gloss paint, blue", "#12448f", metalness=0, roughness=0.42, clearcoat=1)
add(G, "paint-gloss-yellow", "Gloss paint, yellow", "#e0a800", metalness=0, roughness=0.42, clearcoat=1)
add(G, "paint-safety-orange", "Safety orange", "#ef5a10", drift(20, 0.36, 0.44), metalness=0, roughness=0.4)
add(G, "paint-satin-gray", "Satin paint, gray", "#6b7076", drift(20, 0.42, 0.5), metalness=0, roughness=0.46)
add(G, "paint-matte-olive", "Matte paint, olive", "#565b3c", drift(18, 0.82, 0.92), metalness=0, roughness=0.88)
add(G, "paint-primer", "Primer, gray", "#8a8d8e", grained(0.5, 0.3, 0.02, 0.86, 0.95), metalness=0, roughness=0.9)
add(G, "paint-wrinkle", "Wrinkle paint", "#222326", graph([
    noise("folds", 1.6, 3, 0.5, kind="ridged", distortion=1),
    bump("bump", "folds", 0.8, 0.2),
], normal="bump"), metalness=0, roughness=0.5)
add(G, "paint-hammered", "Hammered paint", "#3d6152", graph([
    node("dents", "voronoi", {"feature": "smooth", "scale": 2.2}),
    bump("bump", "dents", 0.7, 0.35),
], normal="bump"), metalness=0.45, roughness=0.32, clearcoat=0.6)
LACQUER = {"clearcoat": 1, "clearcoatRoughness": 0.02, "clearcoatThickness": 0.05}
for id, name, color, dark, light, edge in [("carpaint-blue", "blue", "#1c3f7c", "#244f93", "#3f79cf", "#0c1c44"), ("carpaint-red", "red", "#8e1420", "#8f1521", "#d32f3c", "#3a060d"),
                                           ("carpaint-black", "black", "#15161a", "#2b2d32", "#54575e", "#0b0b0d"), ("carpaint-silver", "silver", "#a9adb2", "#adb1b6", "#e2e4e7", "#6d7278")]:
    add(G, id, f"Car paint, {name}", color, metallic(0.08, dark, light, edge), metalness=1, roughness=0.3, **LACQUER)
add(G, "carpaint-matte", "Car paint, matte", "#4d5156", metallic(0.08, "#6d7278", "#a0a5ab", "#3c4046", 0.34, 0.42), metalness=1, roughness=0.38, **{**LACQUER, "clearcoatRoughness": 0.42})
add(G, "carpaint-flake", "Car paint, coarse flake", "#7a1d68", metallic(0.32, "#7f1c6b", "#e455c4", "#33082c", 0.18, 0.36, 0.18), metalness=1, roughness=0.25, **{**LACQUER, "clearcoatThickness": 0.2})
for id, name, color, dye in [("carpaint-candy-red", "candy red", "#9c1015", "#e0302a"), ("carpaint-candy-green", "candy green", "#0f7a3c", "#30c46a")]:
    add(G, id, f"Car paint, {name}", color, metallic(0.14, "#c2c4c6", "#eeefef", "#a9abad", 0.22), metalness=1, roughness=0.26, clearcoatColor=dye, **{**LACQUER, "clearcoatThickness": 0.15})
add(G, "carpaint-pearl", "Car paint, pearl white", "#e6e3dc", pearl("#e9e7e1", "#fff6ea", "#c9d8f4", 0.4), metalness=1, roughness=0.3, **LACQUER)
for id, name, color, colors in [("carpaint-green-purple", "green to purple", "#1a4f8f", "#00cd85 #00b6a7 #0072d8 #3a10b8 #5c1f8a"), ("carpaint-magenta-gold", "magenta to gold", "#c0567a", "#c800a8 #d8306f #e27a3c #e6b030"),
                                ("carpaint-gold-blue", "gold to blue", "#8fa53a", "#e8a42c #b9b52a #2f9f7c #1259c4 #1c2fa8"), ("carpaint-blue-copper", "blue to copper", "#33309c", "#0a4fd0 #2f2fc0 #6a2c94 #a04a4a #c8702c")]:
    add(G, id, f"Car paint, {name}", color, shifting(*(muted(c, 0.2) for c in colors.split())), metalness=1, roughness=0.15, **LACQUER)

G = "glass"
add(G, "glass", "Glass, clear", "#ffffff", metalness=0, roughness=0, transmissionWeight=1)
add(G, "glass-thin", "Glass, thin sheet", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, thinWalled=True)
add(G, "glass-frosted", "Glass, frosted", "#f4f7f9", metalness=0, roughness=0.32, transmissionWeight=1)
add(G, "glass-fluted", "Glass, fluted", "#fbfdfd", graph([
    node("flutes", "wave", {"scale": 5}),
    bump("bump", "flutes", 0.8, 0.8),
], normal="bump"), metalness=0, roughness=0.03, transmissionWeight=1)
add(G, "glass-hammered", "Glass, hammered", "#fbfdfd", graph([
    node("dents", "voronoi", {"feature": "smooth", "scale": 5}),
    bump("bump", "dents", 0.7, 0.6),
], normal="bump"), metalness=0, roughness=0.02, transmissionWeight=1)
add(G, "glass-smoked", "Glass, smoked", "#ffffff", metalness=0, roughness=0.01, transmissionWeight=1, attenuationColor="#7c8088", attenuationDistance=45)
add(G, "glass-green", "Glass, green", "#ffffff", metalness=0, roughness=0.01, transmissionWeight=1, attenuationColor="#2a8f6a", attenuationDistance=30)
add(G, "glass-blue", "Glass, cobalt blue", "#ffffff", metalness=0, roughness=0.01, transmissionWeight=1, attenuationColor="#2450c8", attenuationDistance=28)
add(G, "glass-amber", "Glass, amber", "#ffffff", metalness=0, roughness=0.01, transmissionWeight=1, attenuationColor="#c87018", attenuationDistance=28)
add(G, "mirror", "Mirror", "#d9dedd", metalness=1, roughness=0)
add(G, "acrylic-clear", "Acrylic, clear", "#fbfdfe", metalness=0, roughness=0.03, transmissionWeight=1, ior=1.49)
add(G, "acrylic-black", "Acrylic, black", "#0c0d0e", metalness=0, roughness=0.03, ior=1.49)
add(G, "acrylic-red", "Acrylic, red", "#ffffff", metalness=0, roughness=0.03, transmissionWeight=1, ior=1.49, attenuationColor="#e02030", attenuationDistance=20)
add(G, "acrylic-blue", "Acrylic, blue", "#ffffff", metalness=0, roughness=0.03, transmissionWeight=1, ior=1.49, attenuationColor="#1e70dc", attenuationDistance=20)
add(G, "acrylic-orange", "Acrylic, orange", "#ff9a4a", metalness=0, roughness=0.03, transmissionWeight=0.9, ior=1.49, attenuationColor="#ff6a10", attenuationDistance=8, emissive=0.08)
add(G, "water", "Water", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.33, attenuationColor="#9fd3dc", attenuationDistance=120)
add(G, "oil", "Oil", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.47, attenuationColor="#d8a020", attenuationDistance=25)
add(G, "ice", "Ice", "#f4fafc", graph([
    noise("frost", 9, 4, 0.6, distortion=0.8),
    stops("rough", "frost", (0.45, "#080808"), (0.7, "#5a5a5a")),
    bump("bump", "frost", 0.4, 0.4),
], roughness="rough", normal="bump"), metalness=0, roughness=0.12, transmissionWeight=1, ior=1.31, attenuationColor="#b5dbe8", attenuationDistance=60)

G = "wood"
add(G, "oak", "Oak", "#b18c60", solid("#b99368", "#70492a", "#402a17", "#cdaa7c", (0.5, 0.75), ring=2.6, late=0.4, pores=0.95, poreSize=0.12, poreSpread=0.04, rays=0.45, raySize=6, fiber=0.8), metalness=0, roughness=0.5)
add(G, "walnut", "Walnut", "#553827", solid("#6f4c37", "#3c2417", "#21130b", "#775540", (0.4, 0.65), ring=3.4, late=0.42, wander=1.5, pores=0.6, poreSize=0.1, poreSpread=0.45, rays=0.1, raySize=1, fiber=0.8, figure=0.25), metalness=0, roughness=0.42)
add(G, "ash", "Ash", "#d3ba92", solid("#d3bf9a", "#93754d", "#6d5535", "#dac8a4", (0.5, 0.7), ring=3.6, late=0.34, wander=1.2, pores=0.95, poreSize=0.11, poreSpread=0.02, rays=0.1, raySize=0.8, fiber=0.7), metalness=0, roughness=0.5)
add(G, "maple", "Maple", "#dfc49e", solid("#d9be9c", "#9f7350", "#b5906d", "#c1966f", (0.36, 0.46), ring=3, late=0.14, wander=1.4, pores=0.12, poreSize=0.05, poreSpread=1, rays=0.45, raySize=0.8, fiber=0.4, figure=0.7, figureKind="curly"), metalness=0, roughness=0.37)
add(G, "birch", "Birch", "#dfc8a0", solid("#d9c196", "#b48f5e", "#a98957", "#cfb07c", (0.46, 0.56), ring=4, late=0.3, wander=2, pores=0.2, poreSize=0.06, poreSpread=1, rays=0.1, raySize=0.8, fiber=0.8, figure=0.4, figureKind="curly"), metalness=0, roughness=0.48)
add(G, "beech", "Beech", "#c0926a", solid("#c49a72", "#8f6340", "#805434", "#8a5b39", (0.44, 0.52), ring=2.2, late=0.24, wander=0.7, pores=0.15, poreSize=0.05, poreSpread=1, rays=1, raySize=1.3, fiber=0.4), metalness=0, roughness=0.46)
add(G, "cherry", "Cherry", "#7f4e35", solid("#7d4f36", "#4b2a1b", "#3a2115", "#8d6046", (0.36, 0.46), ring=2.8, late=0.28, wander=1.3, pores=0.25, poreSize=0.06, poreSpread=0.7, rays=0.35, raySize=1.4, fiber=0.6, figure=0.3), metalness=0, roughness=0.38)
add(G, "pine", "Pine", "#dcb982", solid("#e0c18c", "#ab7238", "#8f6032", "#dcb981", (0.46, 0.56), relief=0.04, ring=2.4, late=0.3, wander=1.1, pores=0.05, poreSize=0.1, poreSpread=1, rays=0, fiber=0.5, knots=0.7), metalness=0, roughness=0.48)
add(G, "fir", "Douglas fir", "#bd8657", solid("#ca9a69", "#7c3f22", "#7c4322", "#cf9b6b", (0.48, 0.58), relief=0.05, ring=2, late=0.36, wander=0.5, pores=0.05, poreSize=0.1, poreSpread=1, rays=0, fiber=0.6, knots=0), metalness=0, roughness=0.5)
add(G, "teak", "Teak", "#7b5330", solid("#885b33", "#472d19", "#2a1a0e", "#885c35", (0.5, 0.7), ring=3.2, late=0.4, wander=0.9, pores=0.6, poreSize=0.12, poreSpread=0.15, rays=0.1, raySize=0.8, fiber=0.85), metalness=0, roughness=0.52)
add(G, "mahogany", "Mahogany", "#6b3526", solid("#693a2a", "#41211a", "#24120c", "#754636", (0.34, 0.55), ring=5, late=0.35, wander=1, pores=0.6, poreSize=0.1, poreSpread=1, rays=0.15, raySize=0.7, fiber=0.7, figure=0.9), metalness=0, roughness=0.36)
add(G, "ebony", "Ebony", "#221a17", solid("#2c221e", "#14100f", "#070505", "#2a201c", (0.22, 0.4), relief=0.03, ring=3, late=0.3, wander=1.4, pores=0.35, poreSize=0.12, poreSpread=1, rays=0, fiber=0.4), metalness=0, roughness=0.24)
add(G, "bamboo", "Bamboo", "#cda566", graph([
    node("part", "bodyrandom"),
    script("board", "bamboo", {"lightColor": "#dcb878", "darkColor": "#a5783f"}, size="part.size"),
    mix("rough", "board.height", 0.6, 0.32),
    bump("bump", "board.height", 0.6, 0.08),
], baseColor="board.Color", roughness="rough", normal="bump"), metalness=0, roughness=0.36)
add(G, "wood-stained", "Wood, stained gray", "#77726a", solid("#86817a", "#4f4a44", "#282521", "#98928a", (0.55, 0.75), ring=3.2, late=0.36, pores=0.85, poreSize=0.12, poreSpread=0.04, rays=0.35, raySize=6, fiber=0.85), metalness=0, roughness=0.56)
add(G, "wood-painted", "Wood, painted white", "#dedcd5", graph([
    node("wood", "solidwood", {"ring": 3.6, "late": 0.36, "pores": 0.85, "poreSize": 0.16, "poreSpread": 0.04, "rays": 0, "fiber": 0.9}),
    node("ridges", "math", {"op": "multiply", "b": 0.35}, a="wood.value"),
    node("skin", "math", {"op": "add"}, a="wood.height", b="ridges"),
    node("worn", "math", {"op": "add"}, a="wood.pores", b="ridges"),
    stops("tone", "worn", (0, "#d4d1c9"), (0.4, "#bbb7ac"), (1, "#8f8a7e")),
    mix("rough", "wood.pores", 0.36, 0.6),
    bump("bump", "skin", 0.8, 0.2),
], baseColor="tone", roughness="rough", normal="bump"), metalness=0, roughness=0.38)
add(G, "plywood", "Birch plywood", "#dcc296", graph([
    node("part", "bodyrandom"),
    script("board", "plies", size="part.size"),
    node("long", "solidwood", {"ring": 11, "late": 0.2, "wander": 2.4, "pores": 0.25, "poreSize": 0.14, "poreSpread": 1, "rays": 0.1, "raySize": 0.8,
                               "fiber": 0.7, "figure": 0.3, "figureKind": "curly", "colorA": "#e9d5ae", "colorB": "#d3b587", "poreColor": "#b8935f", "rayColor": "#dcc093"}),
    node("short", "solidwood", {"grain": "nextSide", "ring": 11, "late": 0.2, "wander": 2.4, "pores": 0.3, "poreSize": 0.14, "poreSpread": 1, "rays": 0,
                                "fiber": 0.7, "colorA": "#d8bb8a", "colorB": "#bf9a66", "poreColor": "#8f6b3e"}),
    node("wood", "blend", None, a="long", b="short", t="board.crosswise"),
    stops("shade", "board.tone", (0, "#e6e2da"), (1, "#ffffff")),
    node("each", "blend", {"mode": "multiply", "t": 1}, a="wood", b="shade"),
    node("dark", "rgb", {"color": "#6a4a2a"}),
    node("line", "math", {"op": "multiply", "b": 0.75}, a="board.glue"),
    node("glued", "blend", None, a="each", b="dark", t="line"),
    node("hollow", "rgb", {"color": "#1e140b"}),
    node("tone", "blend", None, a="glued", b="hollow", t="board.gap"),
    bump("bump", "board.height", 0.7, 0.15),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.55)
add(G, "mdf", "MDF", "#b2906a", graph([
    noise("clouds", 9, 3, 0.55),
    noise("fluff", 0.9, 4, 0.7),
    node("specks", "voronoi", {"scale": 1.1}),
    node("few", "remap", {"fromMin": 0.86, "fromMax": 1, "toMin": 0, "toMax": 0.3}, value="specks.random"),
    node("speck", "math", {"op": "less"}, a="specks", b="few"),
    blend("felt", 0.7, "clouds", "fluff"),
    stops("board", "felt", (0.3, "#a07d57"), (0.5, "#b3916b"), (0.7, "#c3a37d")),
    node("bark", "rgb", {"color": "#6b4c30"}),
    node("dots", "math", {"op": "multiply", "b": 0.6}, a="speck"),
    node("tone", "blend", None, a="board", b="bark", t="dots"),
    bump("bump", "fluff", 0.4, 0.03),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.82)
add(G, "osb", "OSB", "#c79f66", graph([
    node("chips", "strands", {"length": 30, "width": 6.5, "thickness": 0.5, "scatter": 2.8, "uneven": 1, "fiber": 0.9}),
    noise("patches", 1.6, 3, 0.6),
    blend("each", 0.15, "chips.random", "patches"),
    stops("wood", "each", (0.1, "#a27646"), (0.26, "#c5a068"), (0.5, "#d7b984"), (0.75, "#e2ca99"), (0.92, "#ead9b2")),
    stops("grain", "chips.fiber", (0.1, "#bfa582"), (0.42, "#eadec5"), (0.7, "#ffffff")),
    node("fibers", "blend", {"mode": "multiply", "t": 1}, a="wood", b="grain"),
    stops("under", "chips.height", (0.62, "#d3c7ba"), (0.85, "#ffffff")),
    node("face", "blend", {"mode": "multiply", "t": 1}, a="fibers", b="under"),
    stops("edge", "chips.height", (0.16, "#5f4936"), (0.28, "#8a7463"), (0.4, "#ab9988"), (0.54, "#c6b7a6")),
    stops("sawn", "chips.height", (0.56, "#f4f4f4"), (0.64, "#000000")),
    node("lit", "blend", None, a="face", b="edge", t="sawn"),
    node("hollow", "rgb", {"color": "#573d24"}),
    node("tone", "blend", None, a="lit", b="hollow", t="chips.joint"),
    mix("rough", "chips.random", 0.62, 0.42),
    bump("bump", "chips.height", 0.6, 0.2),
], baseColor="tone", roughness="rough", normal="bump"), metalness=0, roughness=0.5)
add(G, "particleboard", "Particle board", "#b8935f", graph([
    node("chips", "strands", {"length": 2.2, "width": 0.7, "thickness": 0.2, "scatter": 3.14, "uneven": 1, "fiber": 0.5}),
    noise("dust", 1.4, 5, 0.75),
    noise("few", 2.4, 3, 0.6),
    blend("each", 0.25, "chips.random", "dust"),
    stops("chip", "each", (0.18, "#80592f"), (0.38, "#ad8652"), (0.62, "#c5a26e"), (0.85, "#e2c89c")),
    stops("meal", "dust", (0.3, "#a17c4a"), (0.7, "#c9a876")),
    stops("shown", "few", (0.34, "#000000"), (0.52, "#ffffff")),
    node("wood", "blend", None, a="meal", b="chip", t="shown"),
    stops("edge", "chips.height", (0.16, "#6f5a42"), (0.36, "#a58d71"), (0.54, "#c9b69c")),
    stops("sawn", "chips.height", (0.56, "#b8b8b8"), (0.64, "#000000")),
    node("tone", "blend", None, a="wood", b="edge", t="sawn"),
    bump("bump", "chips.height", 0.45, 0.05),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.82)
add(G, "cork", "Cork", "#b98a58", graph([
    *bent(1.1, 0.8, 4, 0.65),
    node("grains", "voronoi", {"feature": "rounded", "scale": 1.7}, position="bent"),
    noise("cells", 0.35, 3, 0.7),
    blend("each", 0.45, "grains.random", "cells"),
    stops("bark", "each", (0.24, "#6b462a"), (0.34, "#9c7046"), (0.5, "#b78a59"), (0.7, "#c89d6e")),
    stops("seam", "grains", (0, "#c9b8a6"), (0.14, "#ffffff")),
    node("tone", "blend", {"mode": "multiply", "t": 1}, a="bark", b="seam"),
    node("skin", "math", {"op": "add"}, a="grains", b="cells"),
    bump("bump", "skin", 0.5, 0.12),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.85)

G = "stone"
def concrete(tones, size, holes, finish=(), relief="skin", tone="color", rough=(0.94, 0.8)):
    """Soft clouds under a fine sandy skin, with a few air holes of uneven size."""
    return graph([
        noise("clouds", 22, 4, 0.5, distortion=0.5),
        noise("stains", 6, 5, 0.65),
        blend("surface", 0.38, "clouds", "stains"),
        noise("sand", 0.35, 2, 0.6),
        blend("skin", 0.22, "surface", "sand"),
        stops("tone", "skin", *tones),
        node("air", "voronoi", {"scale": size}),
        node("chance", "remap", {"fromMin": 1 - holes, "fromMax": 1, "toMin": 0, "toMax": 0.36}, value="air.random"),
        node("rim", "math", {"op": "subtract"}, a="air", b="chance"),
        stops("solid", "rim", (0, "#000000"), (0.035, "#ffffff")),
        node("shade", "rgb", {"color": "#3a3835"}),
        node("color", "blend", None, a="shade", b="tone", t="solid"),
        *finish,
        node("depth", "math", {"op": "multiply"}, a=relief, b="solid"),
        bump("bump", "depth", 0.55, 0.12),
        mix("rough", "skin", *rough),
    ], baseColor=tone, roughness="rough", normal="bump")


CONCRETE = [(0.34, "#55534f"), (0.45, "#6c6a65"), (0.54, "#7c7974"), (0.66, "#918e87")]
add(G, "concrete", "Concrete", "#75726d", concrete(CONCRETE, 1.3, 0.16), metalness=0, roughness=0.9)
add(G, "concrete-boards", "Concrete, board marked", "#75726d", concrete(CONCRETE, 1.4, 0.1, [
    node("boards", "brick", {"width": 90, "height": 11, "joint": 0.12, "rounded": 0.35}),
    node("grain", "wood", {"ring": 1.6, "wander": 1.2, "axis": "alongX"}),
    blend("print", 0.3, "boards.value", "grain.value"),
    stops("each", "boards.random", (0, "#d0d0d0"), (1, "#ffffff")),
    stops("seam", "print", (0.1, "#6a6a6a"), (0.7, "#d8d8d8"), (0.9, "#ffffff")),
    node("marked", "math", {"op": "multiply"}, a="each", b="seam"),
    node("cast", "blend", {"mode": "multiply", "t": 1}, a="color", b="marked"),
], relief="print", tone="cast"), metalness=0, roughness=0.9)
add(G, "concrete-polished", "Concrete, polished", "#716f6b", graph([
    noise("clouds", 26, 4, 0.5, distortion=0.4),
    node("stones", "voronoi", {"feature": "rounded", "scale": 2.2}),
    stops("cover", "stones", (0.16, "#000000"), (0.2, "#ffffff")),
    stops("stone", "stones.random", (0, "#3d3a36"), (0.35, "#5f5a52"), (0.7, "#85796a"), (1, "#a39d92")),
    stops("cement", "clouds", (0.3, "#605e5a"), (0.55, "#71706b"), (0.75, "#827f7a")),
    noise("ground", 12, 2, 0.5),
    stops("deep", "ground", (0.4, "#202020"), (0.6, "#e0e0e0")),
    node("shows", "math", {"op": "multiply"}, a="cover", b="deep"),
    node("tone", "blend", None, a="cement", b="stone", t="shows"),
    mix("rough", "clouds", 0.14, 0.3),
], baseColor="tone", roughness="rough"), metalness=0, roughness=0.22)
add(G, "asphalt", "Asphalt", "#3a3a3b", graph([
    node("stones", "voronoi", {"scale": 1.3}),
    noise("grit", 0.35, 3, 0.7),
    noise("rough", 1.2, 3, 0.6),
    mix("size", "stones.random", 0.32, 0.78),
    node("chipped", "math", {"op": "multiply", "b": 0.5}, a="rough"),
    node("reach", "math", {"op": "add"}, a="stones", b="chipped"),
    node("rim", "math", {"op": "subtract"}, a="size", b="reach"),
    stops("cover", "rim", (0, "#000000"), (0.05, "#ffffff")),
    stops("stone", "stones.random", (0.1, "#6a6762"), (0.35, "#454442"), (0.6, "#565451"), (0.8, "#3e3f41"), (1, "#4d4b48")),
    stops("tar", "grit", (0.35, "#161617"), (0.6, "#2c2c2d"), (0.75, "#4a4947")),
    node("tone", "blend", None, a="tar", b="stone", t="cover"),
    blend("skin", 0.45, "grit", "cover"),
    bump("bump", "skin", 0.8, 0.45),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.92)
add(G, "plaster", "Plaster", "#dedad1", speckled(2.5, "#d5d1c7", "#e6e3db", 0.35, 0.08, 4), metalness=0, roughness=0.95)
add(G, "brick", "Brick wall", "#96523d", graph([
    *bent(2.4, 0.35, 3, 0.6),
    node("laid", "brick", {"width": 21, "height": 6.5, "joint": 1, "rounded": 0.3}, position="bent"),
    stops("burnt", "laid.random", (0, "#5f3027"), (0.25, "#8a4433"), (0.55, "#9f5640"), (0.8, "#b36b4f"), (1, "#7a4a3c")),
    noise("soot", 5, 4, 0.65),
    stops("smoke", "soot", (0.3, "#8d8580"), (0.55, "#ffffff"), (0.75, "#e9ddd2")),
    node("clay", "blend", {"mode": "multiply", "t": 1}, a="burnt", b="smoke"),
    noise("sand", 0.5, 3, 0.7),
    stops("mortar", "sand", (0.3, "#6e6a62"), (0.7, "#969187")),
    node("tone", "blend", None, a="clay", b="mortar", t="laid.joint"),
    blend("face", 0.3, "laid.value", "sand"),
    bump("bump", "face", 0.7, 0.5),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.92)
add(G, "sandstone", "Sandstone", "#c0a077", graph([
    *bent(25, 4, 2),
    node("flat", "mapping", {"scaleX": 30, "scaleY": 30, "scaleZ": 1.5}, position="bent"),
    noise("beds", 2, 4, 0.6, position="flat"),
    noise("sand", 0.3, 2, 0.7),
    blend("stone", 0.5, "beds", "sand"),
    stops("tone", "stone", (0.3, "#a47a50"), (0.42, "#bd9669"), (0.52, "#c9a87d"), (0.62, "#d3b88e"), (0.72, "#c49a6a")),
    blend("skin", 0.6, "beds", "sand"),
    bump("bump", "skin", 0.6, 0.12),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.94)
add(G, "slate", "Slate", "#40464c", graph([
    noise("cleft", 13, 6, 0.55, distortion=0.8),
    node("steps", "math", {"op": "multiply", "b": 9}, a="cleft"),
    node("sheet", "math", {"op": "floor"}, a="steps"),
    node("rest", "math", {"op": "fraction"}, a="steps"),
    stops("lip", "rest", (0, "#000000"), (0.12, "#ffffff")),
    node("split", "math", {"op": "add"}, a="sheet", b="lip"),
    node("height", "math", {"op": "divide", "b": 9}, a="split"),
    noise("grain", 0.8, 3, 0.65),
    noise("stain", 24, 4),
    blend("mixed", 0.35, "cleft", "grain"),
    stops("tone", "mixed", (0.32, "#2b3137"), (0.5, "#434a51"), (0.66, "#5c6469")),
    stops("rust", "stain", (0.56, "#ffffff"), (0.72, "#c9a98c")),
    node("color", "blend", {"mode": "multiply", "t": 1}, a="tone", b="rust"),
    mix("rough", "mixed", 0.42, 0.72),
    bump("bump", "height", 0.8, 1.6),
], baseColor="color", roughness="rough", normal="bump"), metalness=0, roughness=0.6)
add(G, "granite", "Granite", "#8a837d", graph([
    noise("grains", 1.1, 2, 0.7),
    noise("clouds", 6, 2, 0.5),
    blend("stone", 0.2, "grains", "clouds"),
    stops("tone", "stone", (0.34, "#1e1e20"), (0.38, "#4a4846"), (0.41, "#8f8984"), (0.53, "#a39c96"), (0.59, "#c2bab2"), (0.63, "#e4ddd5")),
    mix("rough", "grains", 0.12, 0.22),
], baseColor="tone", roughness="rough"), metalness=0, roughness=0.17)
add(G, "marble-white", "Marble, white", "#dcdad5", graph([
    node("place", "position"),
    noise("swirl", 16, 5),
    node("middle", "vectormath", {"op": "subtract", "bX": 0.5, "bY": 0.5, "bZ": 0.5}, a="swirl"),
    node("push", "vectormath", {"op": "scale", "t": 55}, a="middle"),
    node("bent", "vectormath", {"op": "add"}, a="place", b="push"),
    node("veins", "wave", {"scale": 22, "angle": 0.6}, position="bent"),
    stops("tone", "veins", (0, "#6d7278"), (0.03, "#92959a"), (0.12, "#c3c3c1"), (0.35, "#dedcd7"), (1, "#eeece7")),
], baseColor="tone"), metalness=0, roughness=0.12)
add(G, "marble-black", "Marble, black", "#17181b", veined("#121316", "#26272b", "#d8cdb9", 18, 0.02), metalness=0, roughness=0.1)
add(G, "marble-green", "Marble, green", "#1f4a39", veined("#12352a", "#2b5f49", "#a9c7b5", 14, 0.016), metalness=0, roughness=0.12)
add(G, "travertine", "Travertine", "#cdb795", graph([
    node("beds", "wave", {"scale": 9, "angle": 1.5, "distortion": 3}),
    noise("holes", 2, 3, 0.7),
    stops("pits", "holes", (0.32, "#000000"), (0.38, "#ffffff")),
    stops("bed", "beds", (0.1, "#b99e78"), (0.5, "#cfb997"), (0.9, "#dfcfb3")),
    node("dark", "rgb", {"color": "#8d7350"}),
    node("tone", "blend", None, a="dark", b="bed", t="pits"),
    bump("bump", "pits", 0.6, 0.2),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.45)
add(G, "terrazzo", "Terrazzo", "#cfcac0", graph([
    node("chips", "voronoi", {"feature": "rounded", "scale": 3}),
    stops("cover", "chips", (0.16, "#000000"), (0.2, "#ffffff")),
    stops("stone", "chips.random", (0, "#8d8478"), (0.3, "#c4a98c"), (0.55, "#5c5a58"), (0.8, "#a65f47"), (1, "#e8e3d8")),
    node("ground", "rgb", {"color": "#dbd6cc"}),
    node("tone", "blend", None, a="ground", b="stone", t="cover"),
], baseColor="tone"), metalness=0, roughness=0.25)
add(G, "porcelain", "Porcelain, glazed", "#eceae4", metalness=0, roughness=0.45, clearcoat=1, subsurfaceWeight=0.2, subsurfaceRadius=[1, 0.9, 0.8], subsurfaceScale=0.8)
add(G, "tile-white", "Ceramic tile, white", "#e2e1dc", tiled("tiles", {"width": 15, "joint": 0.6, "rounded": 0.4, "colorA": "#e6e5e0", "colorB": "#dddbd5", "jointColor": "#96938c"}, 0.3, 0.9, 0.1), metalness=0, roughness=0.15)
add(G, "tile-hexagon", "Hexagon tile", "#3f6d74", tiled("tiles", {"shape": "hexagon", "width": 9, "joint": 0.5, "rounded": 0.4, "colorA": "#2f5a62", "colorB": "#558690", "jointColor": "#cfccc4"}, 0.3, 0.9, 0.14), metalness=0, roughness=0.2)
add(G, "alumina", "Alumina ceramic", "#e9e4d6", drift(14, 0.5, 0.62), metalness=0, roughness=0.56, subsurfaceWeight=0.25, subsurfaceRadius=[1, 0.92, 0.8])
add(G, "zirconia-black", "Zirconia, black", "#161719", metalness=0, roughness=0.09, ior=2.1)
add(G, "terracotta", "Terracotta", "#b0633f", graph([
    noise("clay", 7, 4, 0.6),
    ramp("tone", "clay", "#a05633", "#c0744d"),
    noise("grit", 0.5, 3, 0.6),
    bump("bump", "grit", 0.5, 0.05),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.92, diffuseRoughness=0.5)

G = "soft"
add(G, "rubber", "Rubber, black", "#1d1f22", grained(0.35, 0.5, 0.03, 0.8, 0.92), metalness=0, roughness=0.86)
add(G, "rubber-red", "Rubber, red", "#8f2a22", grained(0.35, 0.45, 0.03, 0.74, 0.86), metalness=0, roughness=0.8)
add(G, "rubber-ribbed", "Rubber, ribbed mat", "#232426", graph([
    node("ribs", "wave", {"scale": 3}),
    bump("bump", "ribs", 0.9, 0.7),
], normal="bump"), metalness=0, roughness=0.84)
add(G, "neoprene", "Neoprene, black", "#1f2023", threads({"width": 0.35, "gap": 0.02, "roundness": 0.5, "twist": 0.2, "uneven": 0.1, "warpColor": "#28292c", "weftColor": "#232427"}, 0.04, 0.95, 0.85), metalness=0, roughness=0.9, sheen=0.25, sheenRoughness=0.5)
add(G, "silicone", "Silicone, translucent", "#dfe3e2", drift(14, 0.36, 0.44), metalness=0, roughness=0.4, subsurfaceWeight=0.8, subsurfaceRadius=[1, 1, 0.95], subsurfaceScale=2)
add(G, "silicone-blue", "Silicone, blue", "#3f74b5", drift(14, 0.4, 0.48), metalness=0, roughness=0.44, subsurfaceWeight=0.6, subsurfaceRadius=[0.4, 0.7, 1], subsurfaceScale=1.2)
for id, name, color, grain, crease, wrinkle in [("leather", "brown", "#64402a", 0.7, 0.45, 0.35), ("leather-black", "black", "#242322", 0.8, 0.75, 0.2),
                                                ("leather-tan", "tan", "#8c5a32", 0.5, 0.3, 0.45)]:
    add(G, id, f"Leather, {name}", color, graph([
        script("hide", "leather", {"grain": grain, "crease": crease, "wrinkle": wrinkle, "baseColor": color}),
        mix("rough", "hide.height", 0.75, 0.42),
        bump("bump", "hide.height", 0.7, 0.16),
    ], baseColor="hide.Color", roughness="rough", normal="bump"), metalness=0, roughness=0.5)
add(G, "felt", "Felt, gray", "#6f7378", graph([
    *[n for k, turn in enumerate([(0, 0, 0.35), (1.2, 0, 1.7), (0.35, 1.4, 2.6)]) for n in (
        node(f"lay{k}", "mapping", {"turnX": turn[0], "turnY": turn[1], "turnZ": turn[2], "scaleX": 9}),
        noise(f"hair{k}", 0.3, 2, 0.6, distortion=0.3, position=f"lay{k}"))],
    node("two", "math", {"op": "max"}, a="hair0", b="hair1"),
    node("mat", "math", {"op": "max"}, a="two", b="hair2"),
    noise("clouds", 5),
    blend("fuzz", 0.25, "mat", "clouds"),
    stops("tone", "fuzz", (0.42, "#4b4f54"), (0.56, "#6d7176"), (0.7, "#9a9ea3")),
    bump("bump", "mat", 0.7, 0.12),
], baseColor="tone", normal="bump"), metalness=0, roughness=1, sheen=0.4, sheenRoughness=0.6)
add(G, "velvet", "Velvet, red", "#6d1220", graph([
    noise("nap", 9, 3, 0.5, distortion=1),
    noise("pile", 0.25, 2, 0.7),
    stops("lean", "nap", (0.38, "#000000"), (0.62, "#ffffff")),
    mix("tone", "lean", 0.25, 1),
    blend("cloth", 0.3, "lean", "pile"),
    ramp("color", "cloth", "#4a0b15", "#86192a"),
    node("skin", "math", {"op": "multiply", "b": 0.05}, a="pile"),
    node("folds", "math", {"op": "add"}, a="nap", b="skin"),
    bump("bump", "folds", 0.6, 1.2),
], baseColor="color", sheen="tone", normal="bump"), metalness=0, roughness=1, sheen=1, sheenRoughness=0.35, sheenColor="#d8576a")
add(G, "canvas", "Canvas, natural", "#c5b797", threads({"width": 0.8, "gap": 0.1, "roundness": 0.7, "uneven": 0.55, "warpColor": "#d2c4a2", "weftColor": "#c6b691"}, 0.16, 0.95, 0.85), metalness=0, roughness=0.92, diffuseRoughness=0.4)
add(G, "denim", "Denim, blue", "#243a60", graph([
    script("jean", "weave", {"width": 0.42, "over": 3, "gap": 0.04, "roundness": 0.7, "uneven": 0.7, "warpColor": "#1d3259", "weftColor": "#6f7f99"}),
    noise("wear", 11, 4),
    stops("faded", "wear", (0.35, "#ccd0d8"), (0.65, "#ffffff")),
    node("tone", "blend", {"mode": "multiply", "t": 1}, a="jean.Color", b="faded"),
    bump("bump", "jean.height", 0.6, 0.1),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.93, sheen=0.2, sheenRoughness=0.6)
add(G, "ballistic-nylon", "Ballistic nylon", "#1c1d20", threads({"width": 1.1, "gap": 0.05, "roundness": 0.85, "twist": 0.1, "uneven": 0.2, "warpColor": "#2a2b2f", "weftColor": "#232428"}, 0.25, 0.7, 0.42), metalness=0, roughness=0.55)
add(G, "rattan", "Rattan", "#b98a4f", threads({"width": 2.6, "gap": 0.14, "roundness": 0.75, "twist": 0, "uneven": 0.5, "warpColor": "#cd9d5e", "weftColor": "#bd8a4b"}, 1, 0.75, 0.42), metalness=0, roughness=0.5)
add(G, "cardboard", "Cardboard", "#b08a5b", graph([
    node("flutes", "wave", {"scale": 6}),
    noise("pulp", 0.7, 4, 0.7),
    blend("board", 0.7, "flutes", "pulp"),
    ramp("tone", "board", "#a07a4c", "#bf9a6b"),
    bump("bump", "flutes", 0.25, 0.08),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.95)
add(G, "paper", "Paper, white", "#ecebe5", speckled(0.6, "#e7e5de", "#f1f0eb", 0.2, 0.015), metalness=0, roughness=0.96, subsurfaceWeight=0.2, subsurfaceRadius=[1, 1, 0.95], subsurfaceScale=0.4)
add(G, "foam", "Foam, dark gray", "#3a3c40", sponge(0.42, 0.2, 0.5, "#222326", "#46494d", 0.1), metalness=0, roughness=1)
add(G, "foam-yellow", "Foam, yellow sponge", "#dcb447", sponge(1, 0.42, 0.5, "#a5812c", "#e0ba50", 0.22), metalness=0, roughness=1)
add(G, "polystyrene-foam", "Polystyrene foam", "#eceeed", graph([
    node("beads", "voronoi", {"feature": "rounded", "scale": 2.6}),
    stops("tone", "beads", (0, "#cdd2d3"), (0.1, "#e4e7e7"), (0.35, "#f2f4f3")),
    stops("puffed", "beads", (0, "#000000"), (0.12, "#8a8a8a"), (0.3, "#d8d8d8"), (0.7, "#ffffff")),
    bump("bump", "puffed", 0.8, 0.3),
], baseColor="tone", normal="bump"), metalness=0, roughness=0.8, subsurfaceWeight=0.4, subsurfaceRadius=[1, 1, 1])

G = "effect"
add(G, "light-white", "Light, white", "#fff4e2", metalness=0, roughness=0.4, emissive=0.9)
add(G, "light-green", "Indicator, green", "#42e07a", metalness=0, roughness=0.4, emissive=0.8)
add(G, "light-red", "Indicator, red", "#ff3b30", metalness=0, roughness=0.4, emissive=0.8)
add(G, "light-amber", "Indicator, amber", "#ffab1f", metalness=0, roughness=0.4, emissive=0.8)
add(G, "light-blue", "Indicator, blue", "#3f8cff", metalness=0, roughness=0.4, emissive=0.8)
add(G, "steel-rusty", "Steel, rusty", "#7a4a30", graph([
    noise("patches", 18, 5, 0.6, distortion=0.6),
    noise("flakes", 1.5, 3, 0.6),
    blend("rust", 0.25, "patches", "flakes"),
    stops("tone", "rust", (0, "#5c6166"), (0.47, "#686d72"), (0.53, "#4e2a17"), (1, "#94522a")),
    stops("mask", "rust", (0.46, "#000000"), (0.54, "#ffffff")),
    mix("rough", "mask", 0.45, 0.92),
    mix("metal", "mask", 0.9, 0.15),
    bump("bump", "flakes", 0.5, 0.05),
], baseColor="tone", roughness="rough", metallic="metal", normal="bump"), metalness=0.5, roughness=0.7)
add(G, "steel-heated", "Steel, heat tinted", "#9a8a78", graph([
    noise("drift", 8, 2, 0.5),
    node("fade", "fade", {"axis": "alongX", "start": -20, "length": 40}),
    blend("heat", 0.12, "fade", "drift"),
    stops("tone", "heat", (0.1, "#a7a9ab"), (0.35, "#c9a869"), (0.5, "#a8643f"), (0.6, "#6d3f7d"), (0.72, "#34559c"), (0.88, "#7f9fb4")),
], baseColor="tone"), metalness=0.9, roughness=0.28)
add(G, "copper-patina", "Copper, patina", "#5d9a86", graph([
    noise("patches", 14, 5, 0.6, distortion=0.5),
    stops("tone", "patches", (0.4, "#8a5436"), (0.5, "#5b7f6c"), (0.7, "#6fae99")),
    stops("mask", "patches", (0.42, "#000000"), (0.52, "#ffffff")),
    mix("rough", "mask", 0.34, 0.9),
    mix("metal", "mask", 0.95, 0.05),
], baseColor="tone", roughness="rough", metallic="metal"), metalness=0.5, roughness=0.6)
add(G, "paint-chipped", "Paint, chipped", "#1f5fa8", over([
    noise("chips", 12, 4, 0.6),
    stops("bare", "chips", (0.55, "#000000"), (0.57, "#ffffff")),
    stops("coat", "chips", (0.54, "#ffffff"), (0.56, "#000000")),
    bump("rim", "coat", 0.6, 0.1),
    node("bsdf", "principled", None, normal="rim"),
    node("steel", "librarymaterial", {"material": "steel"}),
], "bsdf", "steel", "bare"), metalness=0, roughness=0.35)
add(G, "steel-worn", "Paint, worn edges", "#3f6b52", metalness=0, roughness=0.42, wearAmount=0.55, wearWidth=1.2, wearColor="#8f959b", dirtAmount=0.4)
add(G, "iridescent", "Iridescent coating", "#2a2b33", metalness=0.9, roughness=0.16, iridescenceThickness=420, iridescenceIor=1.7)
add(G, "diamond", "Diamond", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=2.42, dispersion=5)
add(G, "ruby", "Ruby", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.77, attenuationColor="#e0183c", attenuationDistance=16)
add(G, "sapphire", "Sapphire", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.77, attenuationColor="#2450e0", attenuationDistance=18)
add(G, "emerald", "Emerald", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.58, attenuationColor="#12b060", attenuationDistance=20)
add(G, "amethyst", "Amethyst", "#ffffff", metalness=0, roughness=0, transmissionWeight=1, ior=1.55, attenuationColor="#9a50dc", attenuationDistance=24)
add(G, "jade", "Jade", "#6fb58a", graph([
    noise("clouds", 14, 4, 0.5, distortion=0.3),
    stops("tone", "clouds", (0.3, "#5ea57a"), (0.7, "#86c39c")),
    mix("rough", "clouds", 0.1, 0.16),
], baseColor="tone", roughness="rough"), metalness=0, roughness=0.12, subsurfaceWeight=1, subsurfaceRadius=[0.45, 1, 0.6], subsurfaceScale=2)
add(G, "wax", "Wax", "#f1e4c6", drift(10, 0.36, 0.46), metalness=0, roughness=0.4, subsurfaceWeight=1, subsurfaceRadius=[1, 0.7, 0.4], subsurfaceScale=1.5)

def write(path, materials):
    rows = ",\n".join(json.dumps(m, ensure_ascii=False, separators=(",", ":")) for m in materials)
    path.write_text(f'{{"version":1,"materials":[\n{rows}\n]}}\n', encoding="utf-8", newline="\n")
    print(path.name, len(materials), "materials,", path.stat().st_size, "bytes")


if __name__ == "__main__":
    ids = [m["id"] for m in MATERIALS]
    assert len(set(ids)) == len(ids), "an id is there twice"
    OUT.parent.mkdir(parents=True, exist_ok=True)
    write(FILAMENTS, MATERIALS[first_filament:after_filaments])
    write(OUT, MATERIALS[:first_filament] + MATERIALS[after_filaments:])
