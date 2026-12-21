"""Aha 2D art direction, draw stack, rig and performance poses.

The supplied GLB is the read-only reference for colors, proportions, fabric
patterns and landmarks. Coordinates below are millimeters on the paper, with
(0,0) above the crown and +X on the character's left. There is no 3D runtime.
"""

import hashlib
import json
from math import cos, sin, radians
from pathlib import Path
import subprocess

from project import TOOLS, expression, motion, pendulum, svg

CENTER = 704
SCALE = 1.5
SIDES = [('R', -1), ('L', 1)]
SOURCE = '1e8421d7f0a37594880ac3cbbe226afd2beaa58abc55e6c5e16bf4dba1c2ebe7'


def paint(work, glb, env):
    if hashlib.sha256(glb.read_bytes()).hexdigest() != SOURCE:
        raise ValueError('This rig requires the original supplied Aha GLB')
    subprocess.run(['blender', '-b', '-t', '4', '--factory-startup', '-noaudio', '--disable-autoexec',
                    '--python-exit-code', '1', '-P', TOOLS / 'panels.py', '--', glb],
                   env=env, check=True, timeout=180)
    positions = json.loads(Path('plates.json').read_text())
    layers = []

    def plate(*names):
        for name in names:
            layers.append((name, *positions.pop(name), Path(name+'.png').read_bytes()))

    def draw(name, bounds, ink, mirror=1):
        x, y, w, h = bounds
        dx = x if mirror == 1 else -x-w
        transform = f'scale({SCALE}) translate({-dx} {-y}) scale({mirror} 1)'
        pixels = svg(round(w*SCALE), round(h*SCALE), f'<g transform="{transform}">{ink}</g>')
        layers.append((name, round((CENTER+dx)*SCALE), round(y*SCALE), pixels))

    plate('BackHair', 'CascadeR', 'CascadeL', 'RibbonR', 'RibbonL', 'Train', 'LegR', 'LegL')
    # Underpaint both shoulder sockets and glove joints, including the parts
    # that in the bind pose are inside the sleeves. They follow separate pivots.
    for side, sign in SIDES:
        draw('Shoulder'+side, (70, 350, 66, 72), '''
            <path fill="#ecdce4" stroke="#b1869c" stroke-width="1.4"
             d="M78 376 Q88 348 116 361 Q139 375 126 403 Q117 421 96 407Z"/>''', sign)
        draw('Hinge'+side, (226, 520, 64, 64), '''
            <circle fill="#988ba5" stroke="#756682" cx="258" cy="552" r="23"/>''', sign)
        plate('Arm'+side, 'Cuff'+side)
    # The upper and lower panels also have a painted overlap at the waist.
    draw('Waist', (-82, 534, 164, 130), '''
        <path d="M-73 538L73 538L81 660L-81 660Z" fill="#60546e"/>
        <path d="M-72 553Q0 584 72 553L78 602Q0 631 -78 602Z" fill="#9888a5"/>''')
    plate('Skirt', 'Bodice', 'Collar', 'RearPins')
    draw('Face', (-84, 106, 168, 196), '''
        <defs><linearGradient id="skin" x2="0" y2="1">
         <stop stop-color="#eecfdc"/><stop offset=".62" stop-color="#fff7f3"/>
         <stop offset="1" stop-color="#f9e6e4"/></linearGradient>
         <radialGradient id="rose"><stop stop-color="#f898a7" stop-opacity=".48"/>
          <stop offset="1" stop-color="#fda8b6" stop-opacity="0"/></radialGradient></defs>
        <path d="M-56 197 C-87 185 -81 251 -55 252 L55 252 C81 251 87 185 56 197Z"
         fill="#f2ced0" stroke="#a5798e" stroke-width="1.2"/>
        <path d="M0 114 C87 112 78 191 63 240 C56 265 17 292 0 296
                 C-17 292 -56 265 -63 240 C-78 191 -87 112 0 114Z"
         fill="url(#skin)" stroke="#9b6f88" stroke-width="1.55"/>
        <path d="M-65 227 Q-63 268 0 295 Q49 268 60 249 Q29 283 0 290 Q-43 270 -65 227" fill="#edc4d0"/>
        <ellipse cx="-43" cy="239" rx="19" ry="13" fill="url(#rose)"/>
        <ellipse cx="43" cy="239" rx="19" ry="13" fill="url(#rose)"/>''')
    draw('Nose', (-8, 230, 16, 22), '''
        <path d="M1 233 Q-3 241 -2 243 L2 245 Q-4 245 -4 241" fill="#d38991"/>
        <ellipse cx="1" cy="240" rx="1.2" ry="2.3" fill="white"/>''')
    for side, sign in SIDES:
        # The iris deliberately extends under both lids and is clipped by the
        # animated sclera. Each white, lash, lower rim and brow remains editable.
        rect = (10, 196, 62, 46)
        draw('White'+side, rect, '''
            <defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="#b8abc6"/>
              <stop offset=".5" stop-color="#fffeff"/></linearGradient></defs>
            <path d="M16 220 C21 205 43 203 58 214 C55 230 33 235 16 220Z" fill="url(#shade)"/>''', sign)
        draw('Iris'+side, rect, '''
            <defs><linearGradient id="iris" x2="0" y2="1">
             <stop stop-color="#241042"/><stop offset=".38" stop-color="#610698"/>
             <stop offset=".66" stop-color="#b544ce"/><stop offset="1" stop-color="#ffbded"/>
            </linearGradient></defs>
            <ellipse cx="37" cy="217" rx="11.8" ry="14.2" fill="url(#iris)" stroke="#392051" stroke-width="1.4"/>
            <ellipse cx="37" cy="216" rx="4.8" ry="8.6" fill="#351347"/>
            <path fill="#f49de8" d="M27 221 Q37 236 47 219 Q41 228 37 222 Q32 228 27 221"/>
            <path fill="#fff" d="M37 211 L38 215 L42 216 L38 217 L37 222 L36 217 L32 216 L36 215Z"/>
            <circle fill="white" cx="30" cy="211" r="3.3"/><circle fill="white" cx="44" cy="221" r="1.8"/>''', sign)
        draw('Lid'+side, rect, '''
            <path d="M15 222 C18 207 33 201 52 207 L59 202 L57 207 L67 205 L59 212 L65 211
                     L56 219 C54 207 24 204 15 222Z" fill="#4a234c"/>
            <path d="M20 210 Q31 199 49 205 Q33 197 20 210" fill="#a35f83"/>
            <path d="M49 208 L54 201 L53 209" fill="#60335c"/>''', sign)
        draw('Lower'+side, rect, '''
            <path d="M24 226 Q45 234 56 218 L59 220 L56 221 L56 225 L53 223 Q43 236 24 226" fill="#814064"/>
            <path d="M43 229 L47 233 L46 228 M37 230 L39 233 L40 229" fill="#854f77"/>''', sign)
    # Closed-line and phoneme shapes use separate art. Teeth and tongue share
    # the mouth aperture, not a second mask that could leak through the chin.
    mouth = (-24, 258, 48, 28)
    draw('Mouth', mouth, '<path d="M-15 266 Q0 260 15 266 Q1 294 -15 266Z" fill="#8c3a58"/>')
    draw('Teeth', mouth, '<path d="M-16 258 L16 258 L14 268 Q0 271 -14 268Z" fill="#fffcf1"/>')
    draw('Tongue', mouth, '<ellipse cx="0" cy="280" rx="12" ry="8" fill="#f38897"/>')
    draw('Lip', mouth, '''<path d="M-15 266 Q0 270 15 266 Q0 273 -15 266" fill="#a3556c"/>
         <path d="M-5 272 Q0 273 5 272 Q1 276 -5 272" fill="white"/>''')
    plate('LockL', 'LockR', 'Fringe')
    for side, sign in SIDES:
        draw('Brow'+side, (12, 180, 54, 22), '''
            <path d="M16 193 Q25 183 60 188 Q26 187 18 196Z" fill="#895679" fill-opacity=".87"/>''', sign)
    plate('Ornaments')
    assert not positions, positions
    return 2112, 2592, layers


def rotate(x, y, cx, cy, degrees):
    a = radians(degrees)
    return cx+(x-cx)*cos(a)-(y-cy)*sin(a), cy+(x-cx)*sin(a)+(y-cy)*cos(a)


def author(rig):
    for prefix in ['Angle', 'BodyAngle']:
        for axis in 'XYZ':
            rig.param(prefix+axis, (-30, 0, 30))
    for side, _ in SIDES:
        rig.param('Eye'+side+'Open', (0, .35, 1), 1)
        rig.param('Eye'+side+'Smile', (0, 1))
        rig.param('Brow'+side+'Y')
        rig.param('Arm'+side, (-1, -.5, 0, .5, 1))
        rig.param('Elbow'+side, (-1, -.5, 0, .5, 1))
    for name in ['EyeBallX', 'EyeBallY', 'MouthForm', 'Ribbon', 'Hair', 'Bangs', 'Hem']:
        rig.param(name)
    rig.param('MouthOpenY', (0, .35, 1))

    def bind(name, axes=(), deform=lambda x,y,p: (x,y), *, parent='Torso', box=None, **options):
        # Convert the original bind landmarks to the current paper resolution.
        def point(x,y,p):
            x,y = deform(x/SCALE-CENTER,y/SCALE,p)
            return ((x+CENTER)*SCALE,y*SCALE)
        warp = None
        if box:
            x,y,w,h = box
            warp = ((x+CENTER)*SCALE,y*SCALE,w*SCALE,h*SCALE)
        rig.shape(name,axes,point,parent=parent,warp=warp,**options)

    def torso(x,y,p):
        turn, nod, lean = (p['BodyAngle'+k] for k in 'XYZ')
        weight = min(1, max(0, (980-y)/575))
        x = x*(1-.10*abs(turn)*weight)+turn*weight*26
        y += 26*nod*weight
        return rotate(x,y,0,745,-lean*weight*10)

    def head(x,y,p):
        turn, nod, lean = (p['Angle'+k] for k in 'XYZ')
        weight = max(0, min(1, (565-y)/290))
        # A curved yaw lattice makes the near and far eyelids foreshorten
        # differently. Fade to the body at the ends of the long side locks.
        x += weight*(turn*(16-13*min(1,(x/98)**2))-.08*abs(turn)*x)
        y += weight*(-12*nod-4*abs(turn)*(x/110)**2)
        return rotate(x,y,0,276,-lean*weight*15)

    bind('Torso', ['BodyAngleX','BodyAngleY','BodyAngleZ'], torso, parent=None,
         box=(-840,-100,1680,1880), grid=(8,16))
    bind('Head', ['AngleX','AngleY','AngleZ'], head, box=(-160,-40,320,620), grid=(12,15))
    for name in ['Face','Ornaments','RearPins']:
        bind(name,parent='Head',grid=(14,14))
    bind('Nose',['AngleX'],lambda x,y,p: (x+6*p['AngleX'],y),parent='Head')
    bind('Fringe',['Bangs'],lambda x,y,p:(x+7*p['Bangs']*max(0,(y-118)/96),y),parent='Head',grid=(12,12))
    bind('Collar',['Bangs'],lambda x,y,p:(x+6*p['Bangs']*max(0,(y-330)/100),y))
    bind('Waist')
    bind('Bodice',grid=(10,16))
    for name in ['Skirt','Train']:
        bind(name,['Hem'],lambda x,y,p:(x+38*p['Hem']*max(0,(y-628)/580),y),grid=(16,14))
    for name in ['BackHair','CascadeL','CascadeR']:
        def trail(x,y,p):
            fade = max(0,min(1,(540-y)/250))
            tip = max(0,(y-255)/1180)
            return x+80*p['Hair']*tip**1.6+9*p['AngleX']*fade,y
        bind(name,['Hair','AngleX'],trail,grid=(16,24))

    for side,sign in SIDES:
        bind('Leg'+side,grid=(6,18))
        bind('Lock'+side,['Hair'],lambda x,y,p:(x+14*p['Hair']*max(0,(y-173)/340)**1.4, y),
             parent='Head',grid=(10,18))
        bind('Ribbon'+side,['Ribbon'],lambda x,y,p:(x+110*p['Ribbon']*max(0,(y-409)/1280)**1.5, y),grid=(8,24))
        shoulder, elbow = 'Arm'+side, 'Elbow'+side
        def raise_arm(x,y,p):
            angle = p[shoulder]*(82 if p[shoulder]>0 else 30)
            return rotate(x,y,sign*99,389,-sign*angle)
        def bend(x,y,p):
            return rotate(x,y,sign*258,552,-sign*p[elbow]*92)
        upper, lower = 'Lift'+side, 'Bend'+side
        bind(upper,[shoulder],raise_arm,box=(-650,0,1300,1050),grid=(2,2))
        bind(lower,[elbow],bend,parent=upper,box=(-550,250,1100,700),grid=(2,2))
        bind(shoulder,parent=upper)
        bind('Hinge'+side,parent=upper)
        bind('Shoulder'+side,parent=upper)
        bind('Cuff'+side,parent=lower)
        blink, smile, brow = 'Eye'+side+'Open', 'Eye'+side+'Smile', 'Brow'+side+'Y'
        white = 'White'+side
        def eyelid(x,y,p):
            curve = 220-.135*(sign*x-16)-4*p[smile]*(1-((sign*x-37)/21)**2)
            return x,curve+(y-curve)*(.01+.99*p[blink])
        bind(white,[blink,smile],eyelid,parent='Head',alpha=lambda p:min(1,3*p[blink]))
        bind('Iris'+side,['EyeBallX','EyeBallY'],lambda x,y,p:(x+8*p['EyeBallX'],y-5*p['EyeBallY']),
             parent='Head',mask=white)
        def lashes(x,y,p):
            t = (sign*x-37)/21
            return x,y+(1-p[blink])*max(0,12*(1-t*t)+1)*(1-.35*p[smile])
        bind('Lid'+side,[blink,smile],lashes,parent='Head',grid=(14,4))
        bind('Lower'+side,[blink,smile],eyelid,parent='Head',alpha=lambda p:p[blink])
        bind('Brow'+side,[brow],lambda x,y,p:(x,y-9*p[brow]*(1-(sign*x-37)/45)),parent='Head')

    def phoneme(x,y,p):
        f, op = p['MouthForm'], p['MouthOpenY']
        return x*(1+.35*f),266+(y-266)*(.04+.96*op)-5*f*(x/15)**2
    for name in ['Mouth','Tongue','Teeth']:
        bind(name,['MouthForm','MouthOpenY'],phoneme,parent='Head',grid=(10,4),
             mask=None if name=='Mouth' else 'Mouth', alpha=lambda p:min(1,3*p['MouthOpenY']))
    bind('Lip',['MouthForm','MouthOpenY'],lambda x,y,p:(x*(1+.35*p['MouthForm']),y-5*p['MouthForm']*(x/15)**2),
         parent='Head',alpha=lambda p:max(0,1-3*p['MouthOpenY']),grid=(10,4))
    rig.data['physics']['groups'] = [pendulum('Ribbon','BodyAngleX',12,.96), pendulum('Hair','AngleX',11,.91),
                                      pendulum('Bangs','AngleX',5,1.15), pendulum('Hem','BodyAngleZ',8,.92)]
    rig.data['expressions'] = [expression('Wink',EyeLOpen=0,EyeLSmile=1,MouthForm=.8),
                               expression('Delighted',EyeLSmile=1,EyeRSmile=1,BrowLY=.8,BrowRY=.8,MouthForm=1),
                               expression('Doubt',BrowLY=-1,BrowRY=1,MouthForm=-.75),
                               expression('Wave',ArmL=.68,ElbowL=.66,MouthForm=.8)]
    rig.data['motion'] = motion(AngleX=[0,10,18,12,-8,-5,0],BodyAngleX=[0,6,8,6,-6,-3,0],
                                EyeLOpen=[1,1,0,1,1,1,1],MouthForm=[0,.4,1,1,.8,.3,0],
                                ArmL=[0,.45,.7,.65,.7,.5,0],ElbowL=[0,.3,.75,.42,.75,.25,0])
