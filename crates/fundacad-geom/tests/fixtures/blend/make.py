"""Writes workshop.blend: run with -b --factory-startup --python make.py, the file lands beside this one."""

import math
import os

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))

for thing in list(bpy.data.objects):
    bpy.data.objects.remove(thing)
scene = bpy.context.scene
scene.name = "Workshop"
for name in ("workspaces", "brushes", "palettes", "linestyles", "worlds", "collections", "cameras", "lights", "meshes", "materials"):
    held = getattr(bpy.data, name)
    keep = {bpy.context.workspace} if name == "workspaces" else set()
    bpy.data.batch_remove([x for x in held if x not in keep])
scene.unit_settings.scale_length = 0.001


def picture(name, pixels, colors=True):
    image = bpy.data.images.new(name, 2, 2, alpha=False)
    image.colorspace_settings.name = "sRGB" if colors else "Non-Color"
    image.pixels = [v for p in pixels for v in (*p, 1.0)]
    image.pack()
    return image


def material(name):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    tree = made.node_tree
    return tree, next(n for n in tree.nodes if n.type == "BSDF_PRINCIPLED")


tree, shader = material("Oak")
shader.inputs["Roughness"].default_value = 0.35
shader.inputs["Metallic"].default_value = 0.0
shader.inputs["Coat Weight"].default_value = 0.5
grain = tree.nodes.new("ShaderNodeTexImage")
grain.image = picture("grain", [(1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 1)])
place = tree.nodes.new("ShaderNodeMapping")
place.inputs["Scale"].default_value = (3, 2, 1)
place.inputs["Rotation"].default_value = (0, 0, 0.5)
place.inputs["Location"].default_value = (0.25, -0.5, 0)
where = tree.nodes.new("ShaderNodeTexCoord")
tree.links.new(where.outputs["UV"], place.inputs["Vector"])
tree.links.new(place.outputs["Vector"], grain.inputs["Vector"])
tree.links.new(grain.outputs["Color"], shader.inputs["Base Color"])
bumps = tree.nodes.new("ShaderNodeTexImage")
bumps.image = picture("bumps", [(0.5, 0.5, 1)] * 4, colors=False)
turned = tree.nodes.new("ShaderNodeNormalMap")
turned.inputs["Strength"].default_value = 0.7
tree.links.new(bumps.outputs["Color"], turned.inputs["Color"])
tree.links.new(turned.outputs["Normal"], shader.inputs["Normal"])

tree, shader = material("Brass")
shader.inputs["Base Color"].default_value = (0.8, 0.5, 0.1, 1)
shader.inputs["Metallic"].default_value = 1.0
shader.inputs["Roughness"].default_value = 0.2
clouds = tree.nodes.new("ShaderNodeTexNoise")
tree.links.new(clouds.outputs["Fac"], shader.inputs["Roughness"])

box = bpy.data.meshes.new("Box")
box.from_pydata(
    [(x, y, z) for z in (0, 4) for y in (0, 6) for x in (0, 10)],
    [],
    [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (1, 3, 7, 5), (3, 2, 6, 7), (2, 0, 4, 6)],
)
box.materials.append(bpy.data.materials["Oak"])
box.materials.append(bpy.data.materials["Brass"])
box.polygons[1].material_index = 1
laid = box.uv_layers.new(name="Laid")
for i, loop in enumerate(laid.data):
    loop.uv = ((i % 4 in (1, 2)) * 1.0, (i % 4 in (2, 3)) * 1.0 + i // 4)

wedge = bpy.data.meshes.new("Wedge")
ring = [(5 * math.cos(t * math.tau / 5), 5 * math.sin(t * math.tau / 5)) for t in range(5)]
wedge.from_pydata(
    [(x, y, z) for z in (0, 3) for x, y in ring],
    [],
    [(4, 3, 2, 1, 0), (5, 6, 7, 8, 9)] + [(i, (i + 1) % 5, 5 + (i + 1) % 5, 5 + i) for i in range(5)],
)
wedge.materials.append(bpy.data.materials["Brass"])


def put(name, data, parent=None):
    thing = bpy.data.objects.new(name, data)
    scene.collection.objects.link(thing)
    thing.parent = parent
    return thing


bench = put("Bench", box)
bench.location = (20, -10, 5)
bench.rotation_euler = (0.3, -0.2, 1.1)
bench.scale = (1, 2, 0.5)
knob = put("Knob", wedge, bench)
knob.location = (3, 4, 8)
knob.rotation_mode = "QUATERNION"
knob.rotation_quaternion = (0.9, 0.1, -0.3, 0.2)
twin = put("Twin", wedge)
twin.location = (-30, 0, 0)
twin.rotation_mode = "ZYX"
twin.rotation_euler = (0.4, 0.5, -0.6)
twin.modifiers.new("Bevel", "BEVEL")
wire = bpy.data.curves.new("Wire", "CURVE")
put("Wire", wire)

bpy.context.preferences.filepaths.save_version = 0
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "workshop.blend"), compress=True)
bpy.context.view_layer.update()
for thing in (bench, knob, twin):
    print("WORLD", thing.name, [[round(v, 6) for v in row] for row in thing.matrix_world])
