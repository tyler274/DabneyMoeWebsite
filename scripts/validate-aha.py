"""Run via export-aha.py with a proof directory to compare the FBX and GLB."""

from math import pi, radians
from pathlib import Path

import hashlib
import json
import math
import struct
import sys

if 'bpy' in sys.modules:
    import bpy
    import numpy as np
    from mathutils import Matrix, Vector
    from mathutils.kdtree import KDTree


def read_mesh(glb):
    """Read the final GLB accessor order, including UV splits, not Blender indices."""
    data = glb.read_bytes()
    magic, version, size, length = struct.unpack_from('<4s3I', data)
    assert (magic, version, size) == (b'glTF', 2, len(data))
    doc = json.loads(data[20:20+length])
    binary = memoryview(data)[28+length:]

    def accessor(index):
        spec = doc['accessors'][index]
        view = doc['bufferViews'][spec['bufferView']]
        count = {'SCALAR': 1, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}[spec['type']]
        fmt = struct.Struct('<' + str(count) + {5121: 'B', 5123: 'H', 5125: 'I', 5126: 'f'}[spec['componentType']])
        start = view.get('byteOffset', 0) + spec.get('byteOffset', 0)
        stride = view.get('byteStride', fmt.size)
        return [fmt.unpack_from(binary, start + stride * i) for i in range(spec['count'])]

    skin, = doc['skins']
    names = [doc['nodes'][node]['name'] for node in skin['joints']]
    bind = {}
    for name, inv in zip(names, accessor(skin['inverseBindMatrices'])):
        bind[name] = tuple(-sum(inv[4*i+k]*inv[12+k] for k in range(3)) /
                           sum(inv[4*i+k]**2 for k in range(3)) for i in range(3))
    batches = []
    for mesh in doc['meshes']:
        for primitive in mesh['primitives']:
            attrs = primitive['attributes']
            vertices = []
            for xyz, ids, weights in zip(*(accessor(attrs[key]) for key in ('POSITION', 'JOINTS_0', 'WEIGHTS_0'))):
                vertices.append((xyz, [(names[i], w) for i, w in zip(ids, weights) if w > 0]))
            batches.append((mesh['name'], vertices))
    return hashlib.sha256(data).hexdigest(), bind, batches


def sub(a, b):
    return tuple(x-y for x, y in zip(a, b))


def dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def cross(a, b):
    return tuple(a[i-2]*b[i-1] - a[i-1]*b[i-2] for i in range(3))


def closest(p, tri):
    """Barycentrics of the closest point on a closed triangle, including edges."""
    a, b, c = tri
    ab, ac, ap = sub(b, a), sub(c, a), sub(p, a)
    d1, d2 = dot(ab, ap), dot(ac, ap)
    if d1 <= 0 and d2 <= 0:
        return (1, 0)
    bp = sub(p, b)
    d3, d4 = dot(ab, bp), dot(ac, bp)
    if d3 >= 0 and d4 <= d3:
        return (0, 1)
    vc = d1*d4 - d3*d2
    if vc <= 0 and d1 >= 0 and d3 <= 0:
        v = d1 / (d1 - d3)
        return (1-v, v)
    cp = sub(p, c)
    d5, d6 = dot(ab, cp), dot(ac, cp)
    if d6 >= 0 and d5 <= d6:
        return (0, 0)
    vb = d5*d2 - d1*d6
    if vb <= 0 and d2 >= 0 and d6 <= 0:
        return (1-d2/(d2-d6), 0)
    va = d3*d6 - d5*d4
    if va <= 0 and d4 >= d3 and d5 >= d6:
        return (0, (d5-d6)/((d4-d3)+(d5-d6)))
    return (va/(va+vb+vc), vb/(va+vb+vc))


def intersects(a, b, triangle):
    p, q, r = triangle
    edge, other, ray = sub(q, p), sub(r, p), sub(b, a)
    h = cross(ray, other)
    det = dot(edge, h)
    if abs(det) < 1e-12:
        return False
    s = sub(a, p)
    u = dot(s, h) / det
    q = cross(s, edge)
    v, t = dot(ray, q)/det, dot(other, q)/det
    return 0 <= u <= 1 and 0 <= v <= 1-u and 0 <= t <= 1


def validate_cloth(data, batches):
    assert data['version'] == 1 and data['counts'] == [len(v) for _, v in batches]
    triangles = []
    for group, panel in enumerate(data['panels']):
        points = panel['rest']
        assert len(points) == len(panel['attach']) and 0 < panel['thickness'] < .01
        assert panel['pins'] and max(panel['pins']) < len(points)
        assert all(math.isfinite(v) and abs(v) < 2 for p in points for v in p)
        for indices in panel['faces']:
            assert len(set(indices)) == 3 and min(indices) >= 0
            tri = [points[i] for i in indices]
            assert math.hypot(*cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))) > 1e-6
            for other, ids, geom in triangles:
                if group == other and not set(indices).isdisjoint(ids):
                    continue  # Only explicitly welded seams and shared edges are adjacent.
                if any(max(a) < min(b) or min(a) > max(b) for a, b in zip(zip(*tri), zip(*geom))):
                    continue
                assert not any(intersects(p[i-1], p[i], q) for p, q in [(tri, geom), (geom, tri)]
                               for i in range(3)), ('crossing at rest', group, indices, other, ids)
            triangles.append((group, indices, tri))
    seen = set()
    for batch, vertex, face, u, v, strength in data['bindings']:
        assert (batch, vertex) not in seen
        seen.add((batch, vertex))
        assert 0 <= batch < len(batches) and 0 <= vertex < data['counts'][batch]
        assert 0 <= face < len(triangles) and min(u, v) >= 0 and u+v <= 1.00001 and 0 < strength <= 1
    assert {triangles[b[2]][0] for b in data['bindings']} == set(range(len(data['panels'])))
    print(f"{len(triangles)} garment faces, {len(seen)} skin bindings, 0 nonadjacent rest crossings")


def cloth_asset(glb, write=False):
    digest, joints, batches = read_mesh(glb)
    # An inexpensive runtime guard against loading the Aha sidecar on a different
    # mesh. Full SHA-256 verification remains part of the export and CI gates.
    signature = 2166136261
    for _, vertices in batches:
        for p, _ in vertices:
            for word in struct.unpack('<3I', struct.pack('<3f', *p)):
                signature = ((signature ^ word) * 16777619) & 0xffffffff
    data = dict(version=1, mesh=digest, signature=signature, counts=[len(v) for _, v in batches], panels=[], bindings=[])
    triangles = {}
    offset = 0

    def panel(group, rows, attach, thickness, loop=False):
        nonlocal offset
        cols = len(rows[0])
        rest = [[round(x, 6) for x in p] for row in rows for p in row]
        faces = []
        for r in range(len(rows)-1):
            for c in range(cols if loop else cols-1):
                a, b = r*cols+c, r*cols+(c+1) % cols
                faces.extend([[a, b, a+cols], [b, b+cols, a+cols]])
        assert all(name in joints for name in attach)
        data['panels'].append(dict(group=group, thickness=thickness, rest=rest, faces=faces,
                                   attach=attach, pins=list(range(cols)), welded=loop,
                                   # Only faces meeting this panel's own sewn armhole
                                   # are exempt from that upper arm, never its forearm.
                                   armholes={str(i): 'L' if rest[face[0]][0] > 0 else 'R'
                                             for i, face in enumerate(faces)
                                             if max(rest[x][1] for x in face) > 1.23 and
                                             max(abs(rest[x][0]) for x in face) > .06}))
        triangles[group] = [(offset+i, [rest[j] for j in face]) for i, face in enumerate(faces)]
        offset += len(faces)

    # Measured inner/outer edges in GLB metres. The skeleton extends 74 cm below
    # the visible hem, so neither bone endpoints nor a uniform width are suitable.
    edges = [(1.322, .125, .151, -.038, -.042), (1.234, .136, .166, -.052, -.058),
             (1.157, .152, .176, -.070, -.077), (1.075, .158, .185, -.089, -.095),
             (.992, .162, .191, -.109, -.114), (.914, .164, .204, -.124, -.135),
             (.814, .163, .228, -.140, -.162), (.705, .161, .254, -.157, -.192),
             (.607, .192, .285, -.175, -.222), (.510, .216, .312, -.190, -.236),
             (.410, .232, .323, -.222, -.262), (.311, .258, .362, -.245, -.286),
             (.210, .268, .385, -.270, -.291), (.110, .270, .406, -.291, -.300),
             (.026, .264, .286, -.295, -.301)]
    for side, sign in [('L', 1), ('R', -1)]:
        rows = [[(sign*x, y, z), (sign*xx, y, zz)] for y, x, xx, z, zz in edges]
        if side == 'R':
            rows[0] = [(-.149, 1.244, -.051), (-.17, 1.244, -.061)]
            del rows[1]
        group = f'Ribbon{side}'
        panel(group, rows, [group+'_01_JNT']*2+['Chest_M']*(len(rows)*2-2), .0035)

    # The longitudinal panel seams share vertex indices, including the wrap.
    for name, profile in [('skirt', [(1.097, .11, .093, .032), (1.036, .149, .119, .026),
                                      (.966, .17, .138, .020), (.898, .194, .162, .017),
                                      (.825, .22, .18, .015)]),
                          ('coat', [(1.346, .096, .048, -.006), (1.32, .097, .055, .005),
                                     (1.30, .094, .066, .017), (1.247, .097, .079, .037),
                                     (1.181, .088, .068, .030),
                                     (1.104, .10, .079, .030)])]:
        rows, attach = [], []
        for y, rx, rz, center in profile:
            row = []
            for c in range(12):
                t = c*math.pi/6
                x = rx*math.sin(t)
                row.append((x, y, center+rz*math.cos(t)))
                if name == 'skirt':
                    attach.append('Skirt_JNT')
                elif y > 1.34 and abs(x) > .06:
                    attach.append('Scapula_L' if x > 0 else 'Scapula_R')
                else:
                    attach.append('Chest_M' if y > 1.2 else 'Spine2_M' if y > 1.14 else 'Spine1_M')
            rows.append(row)
        panel(name, rows, attach, .0025, True)

    for i, (_, vertices) in enumerate(batches):
        for j, (xyz, weights) in enumerate(vertices):
            key = max(weights, key=lambda pair: pair[1])[0]
            if key.startswith(('RibbonL_', 'RibbonR_')):
                group, strength = key[:7], 1
            elif key.startswith('Skirt') and 'Ribbon' not in key:
                group = 'skirt'
                strength = sum(w for bone, w in weights if bone.startswith('Skirt'))
            elif i == 1 and key.startswith(('Chest_M', 'Spine1_M', 'Spine2_M', 'Scapula_')) and 1.103 < xyz[1] < 1.35:
                group, strength = 'coat', .8
            else:
                continue
            def candidate(entry):
                face, tri = entry
                u, v = closest(xyz, tri)
                dist = math.dist(xyz, [a*u+b*v+c*(1-u-v) for a, b, c in zip(*tri)])
                return dist, face, u, v
            _, face, u, v = min(map(candidate, triangles[group]))
            data['bindings'].append([i, j, face, round(u, 5), round(v, 5), min(1, round(strength, 5))])
    validate_cloth(data, batches)
    path = glb.with_name('cloth.json')
    if write:
        path.write_text(json.dumps(data, separators=(',', ':')) + '\n')
    else:
        assert json.loads(path.read_text()) == data, 'stale Aha cloth proxy or render weights'
    return path


if __name__ == '__main__':
    cloth_asset(Path(__file__).resolve().parents[1] / 'public/vtuber/studio/aha/aha.glb', '--write-cloth' in sys.argv)


def poses():
    mouth = {'JawdnEnd_M': (0, -6, 0), 'lipLower_M': (0, -11, 0), 'lipUpper_M': (0, 2, 0)}
    smile, blink, brow = {}, {}, {}
    for side, sign in [('L', 1), ('R', -1)]:
        smile['lipConner_' + side] = (5 * sign, 6, 0)
        for suffix, amount in [('00', 1), ('01', .55)]:
            key = f'_{suffix}_{side}'
            mouth['lipLower' + key] = (0, -10 * amount, 0)
            mouth['lipUpper' + key] = (0, 2 * amount, 0)
            for lip in ['lipLower', 'lipUpper']:
                smile[lip + key] = (sign * 3, 2 if suffix == '00' else 5, 0)
        for part, down, up in [('inn', 10, 4), ('M', 14, 5), ('out', 10, 4)]:
            blink[f'eyeup_{part}_{side}'] = (0, -down, 1)
            blink[f'eyedn_{part}_{side}'] = (0, up, 1)
        for part in ['Inn', 'Mid', 'Out']:
            for prefix in ['eyebrow', 'brow']:
                brow[f'{prefix}_{part}_{side}'] = (0, 6, 0)
    return {'neutral': {}, 'mouth': mouth, 'smile': smile, 'blink': blink, 'brow': brow, 'turn': {}}


def capture(folder, label):
    scene = bpy.context.scene
    rig, = [o for o in scene.objects if o.type == 'ARMATURE']
    scene.render.engine = 'CYCLES'
    scene.cycles.samples = 2
    scene.cycles.use_denoising = False
    scene.render.resolution_x = scene.render.resolution_y = 480
    scene.render.resolution_percentage = 100
    scene.render.dither_intensity = 0
    scene.view_settings.view_transform = 'Standard'
    scene.world = bpy.data.worlds.new('Studio')
    scene.world.color = (0.3, 0.3, 0.3)
    bpy.ops.object.camera_add(location=(0, -2, 1.49), rotation=(pi / 2, 0, 0))
    camera = scene.camera = bpy.context.object
    camera.data.type = 'ORTHO'
    camera.data.ortho_scale = .25
    # Compare unlit texture colors, independent of lighting and normals.
    for mat in {m for o in scene.objects if o.type == 'MESH' for m in o.data.materials}:
        nodes = mat.node_tree.nodes
        tex, = [n for n in nodes if n.type == 'TEX_IMAGE']
        tex.image.alpha_mode = 'CHANNEL_PACKED'
        emission = nodes.new('ShaderNodeEmission')
        links = mat.node_tree.links
        links.new(tex.outputs[0], emission.inputs[0])
        output = next(n for n in nodes if n.type == 'OUTPUT_MATERIAL')
        links.new(emission.outputs[0], output.inputs[0])

    results = {}
    for name, moves in poses().items():
        for bone in rig.pose.bones:
            bone.matrix_basis = Matrix.Identity(4)
        for key, (x, y, z) in moves.items():
            bone = rig.pose.bones[key]
            bind = rig.matrix_world @ bone.bone.matrix_local
            bone.location = bind.to_3x3().inverted() @ (Vector((x, -z, y)) / 1000)
        if name == 'turn':
            bone = rig.pose.bones['Head_M']
            bind = (rig.matrix_world @ bone.bone.matrix_local).to_3x3()
            bone.rotation_mode = 'QUATERNION'
            bone.rotation_quaternion = (bind.inverted() @ Matrix.Rotation(radians(25), 3, 'Z') @ bind).to_quaternion()
        bpy.context.view_layer.update()
        face = bpy.data.objects['Face'].evaluated_get(bpy.context.evaluated_depsgraph_get())
        points = [face.matrix_world @ v.co for v in face.data.vertices]
        if name != 'neutral':
            assert max((a - b).length for a, b in zip(points, results['neutral'])) > .003, name
        results[name] = points
        scene.render.filepath = str(folder / f'{label}-{name}.png')
        bpy.ops.render.render(write_still=True)
    camera.location.z = .85
    camera.data.ortho_scale = 1.85
    scene.render.filepath = str(folder / f'{label}-body.png')
    bpy.ops.render.render(write_still=True)
    return results


def skin():
    rig, = [o for o in bpy.context.scene.objects if o.type == 'ARMATURE']
    parents = {b.name: b.parent.name if b.parent else None for b in rig.data.bones}
    weighted = set()
    for obj in bpy.context.scene.objects:
        if obj.type != 'MESH':
            continue
        assert obj.find_armature() == rig, obj.name
        for v in obj.data.vertices:
            assert abs(sum(g.weight for g in v.groups) - 1) < .001, (obj.name, v.index)
            weighted.update(obj.vertex_groups[g.group].name for g in v.groups if g.weight > 0)
    assert weighted <= parents.keys()
    return parents, weighted


def pixels(path):
    image = bpy.data.images.load(str(path))
    values = np.empty(len(image.pixels), dtype=np.float32)
    image.pixels.foreach_get(values)
    return values.reshape(-1, 4)[:, :3]


def validate(glb, folder):
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    expected = skin()
    source = capture(folder, 'source')
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(glb), bone_heuristic='BLENDER', disable_bone_shape=True)
    assert skin() == expected, 'Joint hierarchy or weighted bone set changed'
    exported = capture(folder, 'glb')
    neutral = pixels(folder / 'glb-neutral.png')
    for name in [*source, 'body']:
        actual = pixels(folder / f'glb-{name}.png')
        diff = np.abs(actual - pixels(folder / f'source-{name}.png')).mean()
        changed = np.count_nonzero(np.abs(actual - neutral).max(axis=1) > .1)
        print(name, 'mean RGB error', diff, 'pixels changed from neutral', changed)
        assert diff < .001 and (name == 'neutral' or changed > 50), name
    for name, points in source.items():
        tree = KDTree(len(exported[name]))
        for index, point in enumerate(exported[name]):
            tree.insert(point, index)
        tree.balance()
        error = max(tree.find(p)[2] for p in points)
        print(name, 'max nearest vertex distance (m)', error)
        assert error < .0001, name
