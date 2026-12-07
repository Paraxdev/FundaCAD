# Renders assets/brand/fundacad-mark.svg into the checked-in PNG set and the Windows .ico in assets/brand/icons.
#   python brand-icons.py
# The mark is flat polygons (M, L and Z paths with a fill), so Pillow draws it at 16x and scales down, no SVG
# renderer needed. Run it again whenever the mark changes.
import os
import re
import xml.etree.ElementTree as ET

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
BRAND = os.path.join(HERE, "..", "assets", "brand")
OUT = os.path.join(BRAND, "icons")
PNG_SIZES = [16, 24, 32, 48, 64, 128, 256, 512]
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
SUPERSAMPLE = 16


def faces(svg_path):
    root = ET.parse(svg_path).getroot()
    vb = [float(v) for v in root.get("viewBox").split()]
    out = []
    for el in root.iter("{http://www.w3.org/2000/svg}path"):
        fill = el.get("fill")
        if not fill or fill == "none":
            continue
        nums = [float(n) for n in re.findall(r"-?\d+(?:\.\d+)?", el.get("d"))]
        out.append((fill, list(zip(nums[0::2], nums[1::2]))))
    return vb, out


def render(size, vb, polys):
    big = size * SUPERSAMPLE
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    scale = big / max(vb[2], vb[3])
    for fill, pts in polys:
        draw.polygon([((x - vb[0]) * scale, (y - vb[1]) * scale) for x, y in pts], fill=fill)
    return img.resize((size, size), Image.LANCZOS)


def main():
    vb, polys = faces(os.path.join(BRAND, "fundacad-mark.svg"))
    os.makedirs(OUT, exist_ok=True)
    for s in PNG_SIZES:
        render(s, vb, polys).save(os.path.join(OUT, f"fundacad-{s}.png"), optimize=True)
    frames = [render(s, vb, polys) for s in ICO_SIZES]
    frames[-1].save(
        os.path.join(OUT, "fundacad.ico"),
        format="ICO",
        sizes=[(s, s) for s in ICO_SIZES],
        append_images=frames[:-1],
    )


main()
