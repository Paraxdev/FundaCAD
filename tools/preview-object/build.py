"""Builds crates/fundacad-app/assets/preview/object.mesh from object.funda beside it.

python build.py <fundacad-engine>. Needs numpy and scipy.
"""

import json
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

HERE = Path(__file__).resolve().parents[2] / "crates/fundacad-app/assets/preview"
SOURCE = HERE / "object.funda"
TOLERANCE = 0.04
STEP = 1 / 2048

engine = sys.argv[1]
out = subprocess.run([engine, "rebuild", SOURCE, "--json"], capture_output=True, text=True, check=True).stdout
result = json.loads(out.strip().splitlines()[-1])["result"]
assert not result.get("featureErrors"), result["featureErrors"]
(body,) = result["bodies"]
fine_at = np.array(body["positions"]).reshape(-1, 3)
fine_up = np.array(body["normals"]).reshape(-1, 3)
fine_tri = np.array(body["indices"]).reshape(-1, 3)
fine_face = np.array(body["faceIds"])

with tempfile.TemporaryDirectory() as d:
    stl = Path(d) / "object.stl"
    subprocess.run([engine, "export", SOURCE, "--out", stl, "--tolerance", str(TOLERANCE)], check=True, capture_output=True)
    raw = stl.read_bytes()
row = np.dtype([("n", "<f4", 3), ("p", "<f4", (3, 3)), ("a", "<u2")])
coarse = np.frombuffer(raw, row, offset=84)["p"].astype(float)

# An STL has neither faces nor smooth normals, both come from the fine mesh of the same body.
corners = {f: np.unique(fine_tri[fine_face == f]) for f in np.unique(fine_face)}
centers = cKDTree(fine_at[fine_tri].mean(1))
trees = {f: cKDTree(fine_at[v]) for f, v in corners.items()}
flat = np.cross(coarse[:, 1] - coarse[:, 0], coarse[:, 2] - coarse[:, 0])
flat /= np.maximum(np.linalg.norm(flat, axis=1, keepdims=True), 1e-12)


def face_of(tri, up):
    best = None
    for f in np.unique(fine_face[centers.query(tri.mean(0), 24)[1]]):
        d, i = trees[f].query(tri)
        n = fine_up[corners[f][i]]
        score = d.sum() + 0.5 * (1 - (n @ up)).sum()
        if best is None or score < best[0]:
            best = (score, f, n)
    return best


verts, index, faces = {}, [], []
for tri, up in zip(coarse, flat):
    _, f, normals = face_of(tri, up)
    # Slivers on a seam can catch the normal from across it.
    normals = np.where((normals @ up > 0)[:, None], normals, up)
    for p, n in zip(tri, normals):
        key = (*np.rint(p / STEP).astype(int), *np.rint(n / np.linalg.norm(n) * 32767).astype(int))
        index.append(verts.setdefault((f, key), len(verts)))
    faces.append(f)
table = np.array([k for _, k in verts], "<i2")
assert len(table) < 65536 and max(faces) < 256
blob = np.array([len(table), len(faces)], "<u4").tobytes()
blob += table.T.tobytes() + np.array(index, "<u2").tobytes() + np.array(faces, "u1").tobytes()
packed = zlib.compress(blob, 9)
(HERE / "object.mesh").write_bytes(packed)
print(len(table), "vertices", len(faces), "triangles", len(set(faces)), "faces", len(packed), "bytes")
