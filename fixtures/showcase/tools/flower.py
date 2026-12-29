"""Procedural night-blooming cereus, rendered with Cycles.

blender -b --factory-startup -P flower.py -- <absolute out dir> <first> <last> <step> <count> <size> <samples>
Frame i of `count` is the hour 19:00 + 10 h * i / (count - 1). The pictures of Evenfall (Blender 5.2, GPU):
  ... -- <frames> 0 120 1 121 1000 72
  ... -- <stills> 56 56 1 121 1600 200      (also 8, 32 and 110: the hours of the previews)
"""
import math
import random
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector

out, first, last, step, count, size, samples = sys.argv[sys.argv.index("--") + 1 :][:7]
first, last, step, count, size, samples = map(int, (first, last, step, count, size, samples))


def smooth(a, b, x):
    t = min(max((x - a) / (b - a), 0.0), 1.0)
    return t * t * (3 - 2 * t)


def lerp(a, b, t):
    return a + (b - a) * t


# ---------------------------------------------------------------- scene
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = "CYCLES"
prefs = bpy.context.preferences.addons["cycles"].preferences
for kind in ("OPTIX", "CUDA"):
    try:
        prefs.compute_device_type = kind
        prefs.get_devices()
        break
    except TypeError:
        continue
for d in prefs.devices:
    d.use = d.type != "CPU"
sc.cycles.device = "GPU"
sc.cycles.samples = samples
sc.cycles.use_denoising = True
sc.cycles.max_bounces = 8
sc.cycles.transmission_bounces = 6
sc.cycles.diffuse_bounces = 4
sc.cycles.seed = 7
sc.render.film_transparent = True
sc.render.resolution_x = sc.render.resolution_y = size
sc.render.image_settings.file_format = "PNG"
sc.render.image_settings.color_mode = "RGBA"
sc.render.image_settings.color_depth = "8"
sc.view_settings.view_transform = "AgX"
try:
    sc.view_settings.look = "AgX - High Contrast"
except TypeError:
    pass
sc.view_settings.exposure = 0.12


def petal_material(name, base, body, tip, vein, translucency=0.52, rough=0.42):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    N, L = nt.nodes.new, nt.links.new
    outn = N("ShaderNodeOutputMaterial")
    uv = N("ShaderNodeUVMap")
    sep = N("ShaderNodeSeparateXYZ")
    L(uv.outputs[0], sep.inputs[0])
    ramp = N("ShaderNodeValToRGB")
    e = ramp.color_ramp.elements
    e[0].position, e[0].color = 0.0, (*base, 1)
    e[1].position, e[1].color = 1.0, (*tip, 1)
    mid = e.new(0.34)
    mid.color = (*body, 1)
    mid2 = e.new(0.8)
    mid2.color = (*body, 1)
    L(sep.outputs[1], ramp.inputs[0])
    # Veins run along the petal: noise stretched along v.
    scale = N("ShaderNodeCombineXYZ")
    mul = N("ShaderNodeMath")
    mul.operation = "MULTIPLY"
    mul.inputs[1].default_value = 26
    L(sep.outputs[0], mul.inputs[0])
    mul2 = N("ShaderNodeMath")
    mul2.operation = "MULTIPLY"
    mul2.inputs[1].default_value = 1.6
    L(sep.outputs[1], mul2.inputs[0])
    L(mul.outputs[0], scale.inputs[0])
    L(mul2.outputs[0], scale.inputs[1])
    info = N("ShaderNodeObjectInfo")
    L(info.outputs["Random"], scale.inputs[2])
    noise = N("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 1.0
    noise.inputs["Detail"].default_value = 5
    L(scale.outputs[0], noise.inputs["Vector"])
    vr = N("ShaderNodeMapRange")
    vr.inputs["From Min"].default_value = 0.42
    vr.inputs["From Max"].default_value = 0.72
    vr.inputs["To Max"].default_value = 0.55
    L(noise.outputs[0], vr.inputs["Value"])
    mix = N("ShaderNodeMix")
    mix.data_type = "RGBA"
    L(vr.outputs[0], mix.inputs["Factor"])
    rgba = [s for s in mix.inputs if s.type == "RGBA"]
    L(ramp.outputs[0], rgba[0])
    rgba[1].default_value = (*vein, 1)
    color = [s for s in mix.outputs if s.type == "RGBA"][0]
    bump = N("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.22
    bump.inputs["Distance"].default_value = 0.02
    L(noise.outputs[0], bump.inputs["Height"])
    p = N("ShaderNodeBsdfPrincipled")
    p.inputs["Roughness"].default_value = rough
    p.inputs["Specular IOR Level"].default_value = 0.35
    p.inputs["Sheen Weight"].default_value = 0.25
    L(color, p.inputs["Base Color"])
    L(bump.outputs[0], p.inputs["Normal"])
    t = N("ShaderNodeBsdfTranslucent")
    L(color, t.inputs["Color"])
    L(bump.outputs[0], t.inputs["Normal"])
    s = N("ShaderNodeMixShader")
    s.inputs[0].default_value = translucency
    L(p.outputs[0], s.inputs[1])
    L(t.outputs[0], s.inputs[2])
    L(s.outputs[0], outn.inputs[0])
    return m


def plain(name, color, rough=0.5, translucency=0.2, emit=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    p = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    p.inputs["Base Color"].default_value = (*color, 1)
    p.inputs["Roughness"].default_value = rough
    p.inputs["Subsurface Weight"].default_value = translucency
    p.inputs["Subsurface Radius"].default_value = (0.1, 0.06, 0.04)
    if emit:
        p.inputs["Emission Color"].default_value = (*color, 1)
        p.inputs["Emission Strength"].default_value = emit
    return m


WHITE = petal_material("inner", (0.80, 0.86, 0.42), (0.93, 0.90, 0.86), (0.97, 0.80, 0.78), (0.86, 0.74, 0.70))
BLUSH = petal_material("middle", (0.85, 0.80, 0.45), (0.95, 0.84, 0.80), (0.96, 0.50, 0.44), (0.88, 0.50, 0.46))
CORAL = petal_material("outer", (0.62, 0.16, 0.10), (0.93, 0.13, 0.06), (0.98, 0.26, 0.07), (0.60, 0.05, 0.07), 0.38, 0.36)
FILAMENT = plain("filament", (0.96, 0.94, 0.80), 0.4, 0.3)
ANTHER = plain("anther", (1.0, 0.56, 0.06), 0.6, 0.2, 0.15)
STIGMA = plain("stigma", (0.98, 0.95, 0.72), 0.35, 0.4)
TUBE = plain("tube", (0.50, 0.10, 0.09), 0.42, 0.2)

NU, NV = 44, 15


def petal_mesh(p, opening, wilt):
    """Grid of one petal. The spine leaves the axis by an angle that grows with the opening;
    across, a closed petal lies on the cylinder of the bud, an open one on a shallow cup."""
    L, W = p["length"], p["width"]
    o = smooth(p["from"], p["to"], opening)
    o = o * (1 - 0.62 * wilt * p["wilt"])
    verts = np.zeros((NU, NV, 3))
    r, z = p["r0"], p["z0"]
    ds = L / (NU - 1)
    phase = p["phase"]
    for i in range(NU):
        u = i / (NU - 1)
        # Closed: bulge out, then back to the axis (an ogive). Open: sweep out, tips recurve.
        closed = 0.37 * math.cos(math.pi * u ** 0.92) - 0.085 * u
        opened = p["angle"] * (0.34 + 0.66 * u ** 0.7) + p["curl"] * (u ** 2.4) * 0.9
        th = lerp(closed, opened, o)
        th += wilt * p["wilt"] * 0.55 * u ** 2 * math.sin(phase * 3 + u * 3)
        if i:
            r = max(r + ds * math.sin(th), 0.012)
            z += ds * math.cos(th)
        w = W * (math.sin(math.pi * u ** p["peak"]) ** 0.72 if 0 < u < 1 else 0.0)
        w = w * (0.96 if o > 0.5 else 0.96) + W * 0.13 * (1 - u) ** 2
        w *= 1 - 0.28 * wilt * u
        rc = lerp(max(r, 0.05), p["cup"] * (0.55 + 0.9 * u), o)
        nx, nz = -math.cos(th), math.sin(th)  # towards the axis, across the spine
        for j in range(NV):
            v = 2 * j / (NV - 1) - 1
            x = v * w
            a = max(min(x / rc, 2.6), -2.6)
            lat, lift = rc * math.sin(a), rc * (1 - math.cos(a))
            lift += 0.02 * v * (1 - o)  # one edge over the next petal
            ruffle = p["ruffle"] * (0.25 + 0.75 * o) * abs(v) ** 2.2 * smooth(0.15, 0.7, u) * (1 - smooth(0.82, 1.0, u))
            lift += ruffle * math.sin(u * p["freq"] + phase + (1.7 if v > 0 else 0))
            lift += wilt * 0.10 * abs(v) ** 1.5 * math.sin(u * 17 + phase * 2 + v * 3)
            lift -= 0.018 * math.exp(-((v / 0.10) ** 2)) * (1 - u)  # midrib
            verts[i, j] = (r + nx * lift, lat, z + nz * lift)
    return verts


FACES = [
    (i * NV + j, i * NV + j + 1, (i + 1) * NV + j + 1, (i + 1) * NV + j)
    for i in range(NU - 1)
    for j in range(NV - 1)
]


def add_mesh(name, verts, faces, mat, uv=None, matrix=None, sub=0):
    me = bpy.data.meshes.new(name)
    me.from_pydata(verts, [], faces)
    if uv is not None:
        layer = me.uv_layers.new(name="UVMap")
        idx = np.zeros(len(me.loops), dtype=np.int32)
        me.loops.foreach_get("vertex_index", idx)
        layer.data.foreach_set("uv", np.asarray(uv, dtype=np.float32)[idx].ravel())
    me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    if matrix is not None:
        ob.matrix_world = matrix
    sc.collection.objects.link(ob)
    if sub:
        mod = ob.modifiers.new("s", "SUBSURF")
        mod.levels = mod.render_levels = sub
    return ob


UV = [((j / (NV - 1)), i / (NU - 1)) for i in range(NU) for j in range(NV)]


def tube_mesh(points, radii, sides=7):
    verts, faces = [], []
    up = Vector((0.31, 0.77, 0.55)).normalized()
    pts = [Vector(p) for p in points]
    for i, p in enumerate(pts):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        a = t.cross(up).normalized()
        b = t.cross(a)
        for k in range(sides):
            f = 2 * math.pi * k / sides
            verts.append(p + (a * math.cos(f) + b * math.sin(f)) * radii[i])
    n = len(pts)
    for i in range(n - 1):
        for k in range(sides):
            k2 = (k + 1) % sides
            faces.append((i * sides + k, i * sides + k2, (i + 1) * sides + k2, (i + 1) * sides + k))
    faces.append(tuple(range(sides))[::-1])
    faces.append(tuple((n - 1) * sides + k for k in range(sides)))
    return verts, faces


rng = random.Random(11)
PETALS = []


def layer(n, mat, length, width, angle, curl, cup, r0, z0, start, end, ruffle, peak, offset, wilt):
    for k in range(n):
        PETALS.append(
            dict(
                mat=mat,
                length=length * rng.uniform(0.93, 1.06),
                width=width * rng.uniform(0.9, 1.08),
                angle=math.radians(angle + rng.uniform(-6, 6)),
                curl=math.radians(curl + rng.uniform(-14, 14)),
                cup=cup * rng.uniform(0.9, 1.15),
                r0=r0, z0=z0, peak=peak,
                ruffle=ruffle * rng.uniform(0.6, 1.3),
                freq=rng.uniform(6, 11),
                phase=rng.uniform(0, 6.28),
                turn=2 * math.pi * (k + offset + rng.uniform(-0.11, 0.11)) / n,
                wilt=wilt * rng.uniform(0.75, 1.2),
                **{"from": start + rng.uniform(-0.03, 0.03), "to": end + rng.uniform(-0.03, 0.03)},
            )
        )


#      n   mat    len   wid   ang  curl  cup   r0    z0    from  to    ruf   peak  off  wilt
layer(7, WHITE, 1.62, 0.36, 27, 26, 0.60, 0.10, 0.00, 0.30, 1.00, 0.050, 0.92, 0.0, 0.9)
layer(9, WHITE, 1.84, 0.38, 43, 32, 0.66, 0.12, -0.04, 0.22, 0.95, 0.060, 0.95, 0.5, 1.0)
layer(10, WHITE, 2.00, 0.36, 59, 34, 0.72, 0.14, -0.10, 0.15, 0.88, 0.060, 0.98, 0.2, 1.0)
layer(11, BLUSH, 2.10, 0.27, 74, 30, 0.60, 0.15, -0.17, 0.08, 0.80, 0.045, 1.0, 0.7, 1.0)
layer(13, CORAL, 2.16, 0.125, 90, 34, 0.30, 0.15, -0.26, 0.02, 0.70, 0.020, 1.05, 0.1, 0.7)
layer(12, CORAL, 1.80, 0.095, 112, 44, 0.26, 0.14, -0.42, 0.00, 0.62, 0.016, 1.05, 0.6, 0.5)

STAMENS = [
    dict(
        turn=rng.uniform(0, 6.283),
        spread=abs(rng.gauss(0.0, 1.0)),
        length=rng.uniform(0.85, 1.25),
        bend=rng.uniform(-0.25, 0.25),
        lean=rng.uniform(0.2, 0.75),
    )
    for _ in range(170)
]


def build(opening, wilt, spin):
    for ob in list(sc.collection.objects):
        if ob.get("flower"):
            me = ob.data
            bpy.data.objects.remove(ob)
            if me and me.users == 0:
                bpy.data.meshes.remove(me)
    pose = Matrix.Rotation(spin, 4, "Z")
    made = []
    for i, p in enumerate(PETALS):
        g = petal_mesh(p, opening, wilt).reshape(-1, 3)
        m = pose @ Matrix.Rotation(p["turn"], 4, "Z")
        made.append(add_mesh(f"petal{i}", g.tolist(), FACES, p["mat"], UV, m, sub=1))
    o = smooth(0.45, 1.0, opening) * (1 - 0.5 * wilt)
    fv, ff, av, af = [], [], [], []
    for s in STAMENS:
        ang = lerp(0.04, 0.16 + 0.36 * s["lean"], o)
        r, z = 0.05 + 0.04 * s["lean"], 0.05
        L = s["length"] * lerp(0.7, 1.12, o)
        pts, d = [], L / 9
        for k in range(10):
            u = k / 9
            th = ang * (0.5 + 1.5 * u * (1 - 0.55 * u)) - wilt * 0.6 * u
            pts.append((r * math.cos(s["turn"] + s["bend"] * u), r * math.sin(s["turn"] + s["bend"] * u), z))
            r += d * math.sin(th)
            z += d * math.cos(th)
        v, f = tube_mesh(pts, [0.0072] * 10, 5)
        b = len(fv)
        fv += v
        ff += [tuple(b + q for q in t) for t in f]
        tip = Vector(pts[-1])
        side = Vector((math.cos(s["turn"] + 1.2), math.sin(s["turn"] + 1.2), 0.35)).normalized()
        v, f = tube_mesh([tip + side * t for t in (-0.034, -0.026, 0, 0.026, 0.034)], [0.004, 0.017, 0.020, 0.017, 0.004], 7)
        b = len(av)
        av += v
        af += [tuple(b + q for q in t) for t in f]
    made.append(add_mesh("filaments", fv, ff, FILAMENT, matrix=pose))
    made.append(add_mesh("anthers", av, af, ANTHER, matrix=pose))
    # Style and its star.
    top = lerp(1.0, 1.42, o)
    v, f = tube_mesh([(0, 0, 0), (0.01, 0.0, top * 0.5), (0.05, 0.02, top)], [0.026, 0.024, 0.02], 10)
    made.append(add_mesh("style", v, f, STIGMA, matrix=pose))
    sv, sf = [], []
    for k in range(13):
        a = 2 * math.pi * k / 13
        pts = []
        for q in range(6):
            t = q / 5
            rr = 0.02 + 0.15 * o * t + 0.02 * t
            pts.append((0.05 + rr * math.cos(a), 0.02 + rr * math.sin(a), top + 0.12 * t - 0.12 * o * t * t))
        v, f = tube_mesh(pts, [0.014, 0.015, 0.014, 0.013, 0.011, 0.005], 7)
        b = len(sv)
        sv += v
        sf += [tuple(b + q for q in t) for t in f]
    made.append(add_mesh("stigma", sv, sf, STIGMA, matrix=pose))
    # Floral tube, under the flower.
    pts = [(-0.5 * t + 0.42 * t * t, -2.6 * t * t, -0.05 - 3.4 * t + 0.6 * t * t) for t in [k / 14 for k in range(15)]]
    v, f = tube_mesh(pts, [0.17 - 0.085 * smooth(0, 0.35, k / 14) for k in range(15)], 20)
    made.append(add_mesh("tube", v, f, TUBE))
    for ob in made:
        ob["flower"] = True


# ---------------------------------------------------------------- light and camera
def area(name, loc, target, sz, power, color):
    d = bpy.data.lights.new(name, "AREA")
    d.shape = "DISK"
    d.size, d.energy, d.color = sz, power, color
    ob = bpy.data.objects.new(name, d)
    ob.location = loc
    ob.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    sc.collection.objects.link(ob)
    return d


key = area("key", (-3.6, -3.2, 5.6), (0, 0, 0.5), 2.4, 520, (1, 0.93, 0.86))
rim = area("rim", (3.8, 3.4, 1.6), (0, 0, 0.6), 2.0, 1250, (0.35, 0.45, 1))
rim2 = area("rim2", (-4.2, 3.0, -0.6), (0, 0, 0.4), 2.0, 900, (1, 0.35, 0.30))
heart = bpy.data.lights.new("heart", "POINT")
heart.color, heart.shadow_soft_size = (1.0, 0.72, 0.34), 0.10
hob = bpy.data.objects.new("heart", heart)
hob.location = (0, 0, 0.42)
sc.collection.objects.link(hob)

w = bpy.data.worlds.new("w")
sc.world = w
w.use_nodes = True
bg = next(n for n in w.node_tree.nodes if n.type == "BACKGROUND")

cam = bpy.data.cameras.new("cam")
cam.lens = 76
cob = bpy.data.objects.new("cam", cam)
cob.location = Vector((0.0, -6.7, 8.2))
aim = Vector((0.0, -0.12, 0.34))
cob.rotation_euler = (aim - cob.location).to_track_quat("-Z", "Y").to_euler()
sc.collection.objects.link(cob)
sc.camera = cob


def mix(a, b, t):
    return tuple(lerp(x, y, t) for x, y in zip(a, b))


for i in range(first, last + 1, step):
    hour = 19 + 10 * i / (count - 1)
    opening = smooth(19.4, 24.8, hour)
    wilt = smooth(26.3, 29.0, hour)
    night = smooth(19.3, 22.8, hour) * (1 - smooth(27.2, 29.2, hour))
    build(opening, wilt, math.radians(-16 + 3.4 * (hour - 19)))
    key.color = mix((1.0, 0.72, 0.50), (0.90, 0.93, 1.0), night)
    key.energy = lerp(600, 520, night)
    rim.color = mix((1.0, 0.45, 0.30), (0.22, 0.34, 1.0), night)
    rim2.color = mix((1.0, 0.40, 0.22), (1.0, 0.24, 0.30), night)
    heart.energy = 150 * smooth(0.25, 1.0, opening) * (1 - 0.8 * wilt)
    bg.inputs[0].default_value = (*mix((0.75, 0.36, 0.30), (0.10, 0.14, 0.55), night), 1)
    bg.inputs[1].default_value = lerp(0.45, 0.32, night)
    sc.render.filepath = f"{out}/f{i:03d}.png"
    bpy.ops.render.render(write_still=True)
    print("DONE", i, round(hour, 2), flush=True)
