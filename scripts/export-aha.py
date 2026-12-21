"""blender -b --factory-startup --python-exit-code 1 -P scripts/export-aha.py -- /path/to/Aha_lotto_model.7z [proof-directory]"""

import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

import bmesh
import bpy

OUT = Path(__file__).resolve().parents[1] / 'public/vtuber/studio/aha'


def prepare(source):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.fbx(filepath=str(source), use_image_search=False)
    for obj in list(bpy.context.scene.objects):
        # Stencil and VFX passes are not surface geometry.
        if obj.name in {'Face_Mask', 'Effect_01', 'Effect_05'}:
            bpy.data.objects.remove(obj, do_unlink=True)
        elif obj.type == 'MESH':
            mesh = obj.data
            while len(mesh.uv_layers) > 1:
                mesh.uv_layers.remove(mesh.uv_layers[-1])
            if obj.name == 'Face':
                # The additive eye highlight would render as an opaque disk.
                base = mesh.materials.find('Nihilux_11_Mat_Face')
                assert base == 0
                bm = bmesh.new()
                bm.from_mesh(mesh)
                # The upper-right atlas island is a second face for the game's
                # 2D expressions. Drawing it covers the rigged eyes and lips.
                uv = bm.loops.layers.uv.active
                faces = [f for f in bm.faces if f.material_index != base or
                         all(l[uv].uv.x > .8 and l[uv].uv.y > .9 for l in f.loops)]
                bmesh.ops.delete(bm, geom=faces, context='FACES')
                bm.to_mesh(mesh)
                bm.free()
                while len(mesh.materials) > 1:
                    mesh.materials.pop(index=len(mesh.materials) - 1)

    # Strip packed shader channels before browser decoders can premultiply RGB.
    scene = bpy.context.scene
    scene.view_settings.view_transform = 'Standard'
    scene.render.image_settings.color_mode = 'RGB'
    scene.render.dither_intensity = 0
    images = {}
    for mat in {m for o in scene.objects if o.type == 'MESH' for m in o.data.materials}:
        props = json.loads((source.parent / 'Materials' / (mat.name + '.json')).read_text())
        name = props['m_SavedProperties']['m_TexEnvs']['_MainTex']['m_Texture']['Name']
        if name not in images:
            image = bpy.data.images.load(str(source.parent / 'Textures' / (name + '.png')))
            image.alpha_mode = 'NONE'
            rgb = str(source.parent / (name + '.png'))
            image.save_render(rgb, scene=scene)
            bpy.data.images.remove(image)
            images[name] = bpy.data.images.load(rgb)
        tree = mat.node_tree
        tree.nodes.clear()
        tex = tree.nodes.new('ShaderNodeTexImage')
        tex.image = images[name]
        shader = tree.nodes.new('ShaderNodeBsdfPrincipled')
        shader.inputs['Roughness'].default_value = 1
        tree.links.new(tex.outputs['Color'], shader.inputs['Base Color'])
        if mat.name.endswith(('Body_Glasses', 'Body_Trans')):
            shader.inputs['Alpha'].default_value = 0.45
            mat.surface_render_method = 'BLENDED'
        output = tree.nodes.new('ShaderNodeOutputMaterial')
        tree.links.new(shader.outputs[0], output.inputs['Surface'])


archive, *proof = sys.argv[sys.argv.index('--') + 1:]
OUT.mkdir(parents=True, exist_ok=True)
glb = OUT / 'aha.glb'
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run(['7z', 'x', '-o' + tmp, archive], check=True)
    source, = Path(tmp).rglob('*.fbx')
    prepare(source)
    bpy.ops.export_scene.gltf(filepath=str(glb), export_format='GLB', export_yup=True,
                              export_animations=False, export_morph=False, export_vertex_color='NONE')
    print('Archive and GLB bytes:', Path(archive).stat().st_size, glb.stat().st_size)
    if glb.stat().st_size > 35 * 1024**2:
        print('WARNING: GLB exceeds 35 MiB')
    checks = runpy.run_path(str(Path(__file__).with_name('validate-aha.py')))
    rig = OUT / 'rig.json'
    mapping = {'up': '+Y', 'front': '+Z', 'left': '+X',
               'bindWorldTranslationMm': checks['poses'](),
               'bindWorldYawDegrees': {'turn': {'Head_M': 25}}}
    rig.write_text(json.dumps(mapping, indent=2) + '\n')
    cloth = checks['cloth_asset'](glb, write=True)
    (OUT / 'SHA256SUMS').write_text(''.join(
        f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n'
        for path in [glb, rig, OUT / 'credits.txt', cloth]))
    if proof:
        checks['validate'](glb, proof[0])
