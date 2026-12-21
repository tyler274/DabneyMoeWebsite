"""Local paint -> Krita -> Ayatsuri AOM -> reopen -> Cubism 5.0.

The launcher keeps every asset outside the checkout. After painting, use
`rerig WORK fixture|aha` to resample the KRA, or `export WORK fixture|aha`
to export your edited AOM directly. Each run writes a new numbered directory.
"""

import itertools
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
from xml.etree import ElementTree as ET
from zipfile import ZipFile, ZIP_DEFLATED

TOOLS = Path(__file__).resolve().parent
GLB = TOOLS.parents[1] / 'public/vtuber/studio/aha/aha.glb'


def offline(work):
    env = {k: v for k, v in os.environ.items() if k in ('PATH', 'LANG', 'XDG_DATA_DIRS', 'LD_LIBRARY_PATH')}
    env.update(HOME=str(work), XDG_RUNTIME_DIR=str(work), QT_QPA_PLATFORM='offscreen',
               DBUS_SESSION_BUS_ADDRESS='disabled:', LIBGL_ALWAYS_SOFTWARE='1', ALSOFT_DRIVERS='null',
               TMPDIR=str(work), OPENBLAS_NUM_THREADS='2')
    return env


def svg(width, height, paint):
    xml = f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">{paint}</svg>'
    return subprocess.check_output(['rsvg-convert'], input=xml.encode())


def fixture():
    # Purposefully oversize the iris: closed-lid and gaze tests need a real clip.
    paint = {
        'Ribbon': '<path fill="#d84066" stroke="#8e2049" stroke-width="4" d="M220 206Q258 311 210 453L256 429L297 460Q328 330 274 202Z"/><path fill="#ffca69" d="M245 217Q285 330 239 427Q302 342 245 217"/>',
        'Seal': '<path fill="#ffe2a4" stroke="#733851" stroke-width="6" d="M256 38L457 160L256 283L55 160Z"/>',
        'WhiteL': '<path fill="white" d="M107 160Q256 24 405 160Q256 296 107 160"/>',
        'IrisL': '<circle cx="256" cy="160" r="93" fill="#1088b8"/><circle cx="256" cy="160" r="50" fill="#152358"/><circle cx="283" cy="123" r="22" fill="white"/>',
        'LidL': '<path d="M107 160Q256 24 405 160" fill="none" stroke="#282244" stroke-linecap="round" stroke-width="14"/>',
    }
    return 512, 512, [(name, 0, 0, svg(512, 512, body)) for name, body in paint.items()]


def krita(work, width, height, layers):
    image = ET.Element('image', w=str(width), h=str(height), version='0.0.3')
    stack = ET.SubElement(image, 'stack')
    with ZipFile('paint.ora', 'w') as ora:
        ora.writestr('mimetype', 'image/openraster')
        for name, x, y, pixels in reversed(layers):
            source = f'data/{name}.png'
            ora.writestr(source, pixels)
            ET.SubElement(stack, 'layer', name=name, src=source, x=str(x), y=str(y), opacity='1.0')
        ora.writestr('stack.xml', ET.tostring(image))
    subprocess.run(['krita', '--nosplash', '--export', '--export-filename', 'art.kra', 'paint.ora'],
                   env=offline(work), check=True, timeout=90)
    with ZipFile('art.kra') as kra:
        actual = [el.get('name') for el in ET.fromstring(kra.read('maindoc.xml')).iter()
                  if el.tag.split('}')[-1] == 'layer']
        assert actual == [layer[0] for layer in reversed(layers)], actual
    Path('layers.json').write_text(json.dumps([width, height, [row[0] for row in layers]], indent=2))


def pendulum(output, source='AngleX', radius=10, delay=.88):
    return dict(id='Physics'+output, name=output,
                inputs=[dict(param='Param'+source, kind='X', weight=100, reflect=True)],
                outputs=[dict(param='Param'+output, kind='Angle', vertex=1, scale=2, weight=100, reflect=False)],
                nodes=[dict(x=0, y=y, radius=y, delay=delay, acceleration=1.3, mobility=.83) for y in [0, radius]],
                norm_position=dict(min=-5, max=5, default=0), norm_angle=dict(min=-30, max=30, default=0))


def expression(name, **values):
    return dict(name=name, fade_in=.15, fade_out=.2,
                params=[dict(id='Param'+key, value=value, blend='Overwrite') for key, value in values.items()])


def motion(**channels):
    curves = []
    for key, values in channels.items():
        times = [0, .35, .6, .85, 1.2, 1.65, 2]
        segments = [0, values[0]]
        for t, value in zip(times[1:], values[1:], strict=True):
            segments.extend([0, t, value])
        curves.append(dict(Target='Parameter', Id='Param'+key, Segments=segments))
    return dict(Version=3, Meta=dict(Duration=2, Fps=60, Loop=False, CurveCount=len(curves),
                                     TotalSegmentCount=6*len(curves), TotalPointCount=7*len(curves),
                                     AreBeziersRestricted=True, UserDataCount=0, TotalUserDataSize=0), Curves=curves)


class Rig:
    def __init__(self, name, width, height, order):
        self.order = order
        self.box = json.loads(Path('bounds.json').read_text())
        self.warps = {}
        self.params = {}
        self.keys = {}
        self.data = dict(name=name, canvas=dict(width=width, height=height, pixels_per_unit=height*.66,
                                                origin_x=width/2, origin_y=height/2),
                         parameters=[], warp=[], layers=[], expressions=[],
                         physics=dict(fps=60, gravity_x=0, gravity_y=-1, wind_x=0, wind_y=0, groups=[]))

    def param(self, name, keys=(-1, 0, 1), default=0):
        self.params[name] = len(self.params)
        self.keys[name] = keys
        self.data['parameters'].append(dict(id='Param'+name, min=min(keys), max=max(keys),
                                            default=default, repeat=False, decimals=3))

    def shape(self, name, axes=(), transform=lambda x, y, p: (x, y), *, parent=None,
              mask=None, alpha=lambda p: 1, grid=(6, 6), warp=None):
        cols, rows = grid
        x0, y0, w, h = warp or self.box[name]
        shape = dict(id=name, parent=self.warps.get(parent), cols=cols, rows=rows, positions=[],
                     binding=dict(axes=[dict(parameter=self.params[k], keys=self.keys[k]) for k in axes]),
                     masks=[] if mask is None else [self.order.index(mask)], opacities=[])
        if parent is not None:
            px, py, pw, ph = self.box[parent]
            assert parent in self.warps
        else:
            c = self.data['canvas']
            px, py, pw, ph = c['origin_x'], c['origin_y'], c['pixels_per_unit'], c['pixels_per_unit']
        # Cubism's first axis changes fastest. Local child coordinates are in
        # the parent warp's unit square, not normalized to the whole canvas.
        for values in itertools.product(*(self.keys[k] for k in reversed(axes))):
            p = {k: v/max(self.keys[k]) for k, v in zip(reversed(axes), values)}
            shape['opacities'].append(alpha(p))
            for row in range(rows+1):
                for col in range(cols+1):
                    x, y = transform(x0+w*col/cols, y0+h*row/rows, p)
                    shape['positions'].extend((round((x-px)/pw, 8), round((y-py)/ph, 8)))
        if warp:
            self.warps[name] = len(self.warps)
            self.box[name] = warp
        self.data['warp' if warp else 'layers'].append(shape)

    def save(self):
        self.data['layers'].sort(key=lambda s: self.order.index(s['id']))
        assert [s['id'] for s in self.data['layers']] == self.order
        Path('rig.json').write_text(json.dumps(self.data, allow_nan=False))


def probe(rig):
    rig.param('EyeLOpen', (0, .5, 1), 1)
    rig.param('EyeBallX')
    rig.param('AngleX', (-30, 0, 30))
    rig.param('Ribbon')
    rig.shape('Pendulum', ['Ribbon'], lambda x, y, p: (x + p['Ribbon']*110*max(0, (y-215)/245)**1.6, y),
              warp=(0, 0, 512, 512), grid=(3, 10))
    rig.shape('Ribbon', parent='Pendulum', grid=(4, 20))
    rig.shape('Seal')
    rig.shape('WhiteL', ['EyeLOpen'], lambda x, y, p: (x, 160+(y-160)*(.01+.99*p['EyeLOpen'])),
              alpha=lambda p: min(1, p['EyeLOpen']*2))
    rig.shape('IrisL', ['EyeBallX'], lambda x, y, p: (x+p['EyeBallX']*98, y), mask='WhiteL')
    rig.shape('LidL', ['EyeLOpen'], lambda x, y, p: (x, y+(1-p['EyeLOpen'])*68*(1-((x-256)/149)**2)), grid=(24, 3))
    rig.data.update(expressions=[expression('Wink', EyeLOpen=0)],
                    motion=motion(EyeLOpen=[1,1,0,1,1,1,1], AngleX=[0,25,30,15,-30,-10,0]))
    rig.data['physics']['groups'].append(pendulum('Ribbon'))


def main(mode, directory, target):
    work = Path(directory)
    bridge = work / 'target/debug/aha-author'
    model = mode if mode in ('fixture', 'aha') else target
    if model not in ('fixture', 'aha') or mode not in ('fixture', 'aha', 'rerig', 'export'):
        raise SystemExit('Expected fixture, aha, rerig WORK MODEL, or export WORK MODEL')
    if model == 'aha' and not (work / 'fixture/latest/eye-ribbon.zip').exists():
        raise SystemExit('Export the independent fixture in this work directory first')
    folder = work / model
    folder.mkdir(exist_ok=True)
    old = folder / 'latest'
    out = folder / f'v{len(list(folder.glob("v*")))+1:03}'
    out.mkdir()
    os.chdir(out)
    if mode == 'fixture':
        krita(work, *fixture())
    elif mode == 'aha':
        from aha import paint
        krita(work, *paint(work, GLB, offline(work)))
    else:
        for src in ['art.kra', 'layers.json', 'rig.aom', 'rig.json']:
            shutil.copyfile(old / src, src)
    if mode != 'export':
        subprocess.run([bridge, 'bounds'], check=True)
        rig = Rig(model, *json.loads(Path('layers.json').read_text()))
        if model == 'aha':
            from aha import author
            author(rig)
        else:
            probe(rig)
        rig.save()
        subprocess.run([bridge, 'rig'], check=True)
    subprocess.run([bridge, 'export'], check=True)
    bundle = out / ('eye-ribbon.zip' if model == 'fixture' else 'aha-2d.zip')
    with ZipFile(bundle, 'w', ZIP_DEFLATED) as archive:
        for file in sorted(Path('runtime').iterdir()):
            archive.writestr(file.name, file.read_bytes())
    link = folder / '.new'
    link.symlink_to(out.name)
    link.replace(old)
    print(bundle, bundle.stat().st_size, 'bytes, private local import only')


if __name__ == '__main__':
    main(*sys.argv[1:])
