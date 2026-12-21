"""Blender -b, CPU only. Trace costume and hair islands into independent paint plates.

The source bind pose is only a pattern. Draw hidden regions too: every plate has
its own depth buffer. No skeleton, projected 3D physics or renderer at playback.
"""
import collections
import json
from pathlib import Path
import struct
import sys
import zlib

import bpy
import numpy as np


# Coordinates here and in aha.py are in mm, +Y down from the top of the page.
SCALE = 1.5
CENTER = 704
TOP = 1712


def png(path, pixels):
    def chunk(key, data):
        return struct.pack('>I', len(data)) + key + data + struct.pack('>I', zlib.crc32(key + data))
    h, w = pixels.shape[:2]
    data = b''.join(b'\x00'+row.tobytes() for row in pixels)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(data)) + chunk(b'IEND', b''))


def components(mesh):
    edges = collections.defaultdict(set)
    for edge in mesh.edges:
        i, j = edge.vertices
        edges[i].add(j)
        edges[j].add(i)
    index = {}
    for vertex in mesh.vertices:
        if vertex.index in index:
            continue
        queue = [vertex.index]
        while queue:
            i = queue.pop()
            if i not in index:
                index[i] = vertex.index
                queue.extend(edges[i])
    return index


def paint_plate(obj, group, center, extent, front):
    x, y, z = center
    side = 'L' if x > 0 else 'R'
    if obj == 'Hair':
        if group.startswith(('HairFL', 'HairFR', 'HairFM')) or (y < -72 and extent[0] < 55 and extent[2] > 1490):
            return 'Fringe'
        if group.startswith(('HairL', 'HairR')) or (y < -36 and extent[2] > 1470 and extent[0] > 35):
            return 'Lock'+side
        if extent[2] < 1490 and extent[0] > 200:
            return 'Cascade'+side
        return 'BackHair'
    if group.startswith(('HairB', 'HairAss')):
        return 'Cascade'+side
    if group in ('Head_M', 'EaringL_01_JNT', 'EaringR_01_JNT') and extent[2] > 1450:
        return 'Ornaments' if front < -38 or extent[2] > 1590 else 'RearPins'
    if group.startswith(('RibbonL', 'RibbonR')):
        return 'Ribbon'+side
    if group.startswith(('Elbow', 'Wrist')) or 'Finger' in group:
        return 'Cuff'+side
    if group.startswith('Shoulder') and 'Ribbon' not in group:
        return 'Arm'+side
    if group.startswith(('Hip', 'Knee', 'Ankle', 'Toes')):
        return 'Leg'+side
    if group.startswith(('Skirt', 'Root', 'Spine1', 'SpineBtf')):
        return 'Train' if y > 68 else 'Skirt'
    if group.startswith(('NeckBtf', 'NeckRibbon', 'NecRibbon', 'Earing')):
        return 'Collar'
    return 'Bodice'


def collect(obj, plates):
    mesh = obj.data
    xyz = np.array([obj.matrix_world @ v.co for v in mesh.vertices])*1000
    islands = components(mesh)
    groups = collections.defaultdict(list)
    for i, root in islands.items():
        groups[root].append(i)
    labels = [obj.vertex_groups[max(v.groups, key=lambda g: g.weight).group].name for v in mesh.vertices]
    names = {}
    for root, vertices in groups.items():
        group = collections.Counter(labels[i] for i in vertices).most_common(1)[0][0]
        points = xyz[vertices]
        names[root] = paint_plate(obj.name, group, points.mean(axis=0), np.abs(points).max(axis=0), points[:,1].min())
    uv = np.array([corner.uv for corner in mesh.uv_layers.active.data])
    xyz = np.stack((xyz[:,0]+CENTER, TOP-xyz[:,2], -xyz[:,1]), axis=1)
    for tri in mesh.loop_triangles:
        ids = list(tri.vertices)
        name = names[islands[ids[0]]]
        group = labels[ids[0]]
        center = xyz[ids].mean(axis=0)
        # The long glove is a single island crossing the elbow. Cut it on
        # the diagonal hinge and overlap the seam with a separate joint cap.
        if name.startswith('Arm') and abs(center[0]-CENTER)+center[1] > 810:
            name = 'Cuff'+name[-1]
        material = obj.data.materials[tri.material_index].name
        alpha = .55 if material.endswith(('Trans', 'Glasses')) else 1.
        texture = 'Hair' if obj.name == 'Hair' else 'Body'
        plates[name].append((xyz[ids], uv[list(tri.loops)], texture, alpha))


def raster(name, faces, textures):
    # Supersample at twice the final paint resolution and reduce in premultiplied space.
    vertices = np.concatenate([f[0][:,:2] for f in faces])*SCALE
    x0, y0 = np.floor(vertices.min(axis=0)).astype(int)-2
    w, h = np.ceil(vertices.max(axis=0)).astype(int)-[x0,y0]+2
    depth = np.full((2*h,2*w), -1e5, np.float32)
    pixels = np.zeros((2*h,2*w,4), np.uint8)
    for xyz, uv, tex, opacity in faces:
        xy = 2*(xyz[:,:2]*SCALE-[x0,y0])-.5
        a, b, c = xy
        dx, dy = b-a
        ex, ey = c-a
        det = dx*ey-dy*ex
        if abs(det)<1e-6:
            continue
        left, top = np.ceil(xy.min(axis=0)).astype(int)
        right, bottom = np.floor(xy.max(axis=0)).astype(int)
        if left>right or top>bottom:
            continue
        yy, xx = np.ogrid[top:bottom+1, left:right+1]
        v = ((xx-a[0])*ey-(yy-a[1])*ex)/det
        t = ((yy-a[1])*dx-(xx-a[0])*dy)/det
        u = 1-v-t
        z = u*xyz[0,2]+v*xyz[1,2]+t*xyz[2,2]
        area = np.s_[top:bottom+1, left:right+1]
        inside = (u>=-1e-5)&(v>=-1e-5)&(t>=-1e-5)&(z>depth[area])
        if not inside.any():
            continue
        texture = textures[tex]
        s, r = (np.stack((u[inside],v[inside],t[inside]),axis=1) @ uv).T
        ink = texture[(r*len(texture)).astype(int)%len(texture),(s*texture.shape[1]).astype(int)%texture.shape[1]]
        # Cool two-tone shadow on the far side of the cloth and hair.
        normal = np.cross(xyz[1]-xyz[0], xyz[2]-xyz[0])
        normal *= np.sign(normal[2])/max(1e-8,np.linalg.norm(normal))
        if normal[0]+normal[1] > .55:
            ink = ink * [.84,.82,.93]
        rgba = pixels[area][inside]
        rgba[:,:3] = ink
        rgba[:,3] = round(255*opacity)
        pixels[area][inside] = rgba
        depth[area][inside] = z[inside]
    small = pixels.reshape(h,2,w,2,4)
    alpha = small[:,:,:,:,3].astype(np.float32)
    weight = alpha.sum(axis=(1,3))
    rgba = np.empty((h,w,4),np.uint8)
    for k in range(3):
        rgba[:,:,k] = (small[:,:,:,:,k]*alpha).sum(axis=(1,3))/np.maximum(weight,1)
    rgba[:,:,3] = np.round(weight/4)
    # A restrained ink contour separates the white hair from its underpaint.
    opaque = (weight>64)
    edge = ~opaque & (np.roll(opaque,1,0) | np.roll(opaque,-1,0) | np.roll(opaque,1,1) | np.roll(opaque,-1,1))
    rgba[edge] = [82,54,107,135]
    png(Path(name+'.png'),rgba)
    return [int(x0),int(y0)]


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=sys.argv[-1])
    textures = {}
    for name, suffix in [('Body','Body_Color_A_L'),('Hair','Hair_Color')]:
        image = bpy.data.images['Avatar_Nihilux_11_'+suffix]
        w,h = image.size
        values = np.empty(w*h*4, np.float32)
        image.pixels.foreach_get(values)
        linear = values.reshape(h,w,4)[:,:,:3]
        rgb = np.where(linear<=.0031308, 12.92*linear, 1.055*linear**(1/2.4)-.055)
        textures[name] = np.round(255*np.clip(rgb,0,1)).astype(np.uint8)
    plates = collections.defaultdict(list)
    for name in ['Body','Avatar_Nihilux_11_Model_Body_01','Hair']:
        collect(bpy.data.objects[name], plates)
    positions = {name:raster(name,faces,textures) for name,faces in plates.items()}
    Path('plates.json').write_text(json.dumps(positions,indent=2))


main()
