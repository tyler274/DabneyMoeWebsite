"""Run via export-aha.py with a proof directory to compare the FBX and GLB."""

from math import pi, radians
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.kdtree import KDTree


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
