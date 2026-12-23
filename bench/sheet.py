"""Draws two rows of STL files the same way, for comparing by eye.

    blender -b --factory-startup --python bench/sheet.py -- OUT.png COLUMNS FILE.stl ...
"""
import math, os, sys
import bpy
from mathutils import Vector

out, cols, *files = sys.argv[sys.argv.index("--") + 1:]
cols = int(cols)
bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete()
view = Vector((0.62, -0.92, 0.6)).normalized()
right = Vector((0, 0, 1)).cross(view).normalized()
up = view.cross(right)
for i, f in enumerate(files):
    if not os.path.exists(f):
        continue
    bpy.ops.wm.stl_import(filepath=f)
    o = bpy.context.selected_objects[0]
    pts = [Vector(c) for c in o.bound_box]
    mid = sum(pts, Vector()) / 8
    size = max(max(abs((p - mid).dot(a)) for p in pts) for a in (right, up)) * 2
    k = 0.86 / size
    o.scale = (k, k, k)
    o.location = right * (i % cols) - up * (i // cols) - mid * k
rows = math.ceil(len(files) / cols)
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
bpy.context.collection.objects.link(cam)
cam.data.type = "ORTHO"
cam.data.ortho_scale = max(cols, rows)
cam.location = right * ((cols - 1) / 2) - up * ((rows - 1) / 2) + view * 20
cam.rotation_euler = view.to_track_quat("Z", "Y").to_euler()
s = bpy.context.scene
s.camera = cam
s.render.engine = "BLENDER_WORKBENCH"
s.display.shading.light = "STUDIO"
s.display.shading.show_cavity = True
s.display.shading.color_type = "SINGLE"
s.display.shading.single_color = (0.55, 0.65, 0.78)
s.render.resolution_x, s.render.resolution_y = cols * 260, rows * 260
s.render.film_transparent = False
s.world = bpy.data.worlds.new("w")
s.world.color = (1, 1, 1)
s.render.filepath = out
bpy.ops.render.render(write_still=True)
