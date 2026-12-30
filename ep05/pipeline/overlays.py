"""Bone-locked effects. All drawing coordinates are in a 540-wide design space."""
import math
import random

import cv2
import numpy as np

import motion
from shotlib import ShotError, camera_at, project_point, whole_frame

BLUE = (.18, .55, 1.)
EMBER = (1., .32, .08)
CHAIN = ('hand_r', 'forearm_r', 'upperarm_r', 'chest')
KINDS = ('trail', 'arcs', 'speedlines', 'impact', 'debris', 'pulse', 'tear')


def _number(x):
    return type(x) in (int, float) and math.isfinite(x)


def _vector(x, n):
    return isinstance(x, (list, tuple)) and len(x) == n and all(map(_number, x))


def _char(shot, cid):
    for c in shot.get('characters', []):
        if c.get('id', c['name']) == cid:
            return c
    raise ShotError(f"overlays: unknown character {cid!r}")


def validate(shot):
    entries = shot.get('overlays', [])
    if not isinstance(entries, list):
        raise ShotError('overlays must be a list')
    flashes = []
    for i, e in enumerate(entries):
        kind = e.get('kind') if isinstance(e, dict) else None

        def check(ok, msg):
            if not ok:
                raise ShotError(f'overlays[{i}] {kind}: {msg}')

        def bones(cid, names):
            manifest = motion.load_manifest(_char(shot, cid)['name'])
            for name in names:
                check(isinstance(name, str) and name in manifest['bones'], f'unknown bone {name!r}')

        check(kind in KINDS, 'unknown effect kind')
        if kind == 'impact':
            fs = e.get('frames')
            check(isinstance(fs, list) and 1 <= len(fs) <= 2 and
                  all(type(f) is int for f in fs) and fs == sorted(set(fs)),
                  'frames must contain one or two increasing integers')
            check(e.get('style', 'ink') == 'ink', 'style must be ink')
            flashes.extend(fs)
        elif kind in ('pulse', 'debris'):
            check(type(e.get('f')) is int, 'expected integer f')
        else:
            check(all(type(e.get(k)) is int for k in ('from', 'to')) and e['to'] > e['from'],
                  'expected integer from < to')
        for k in ('life', 'radius', 'length', 'width', 'grow'):
            if k in e:
                check(_number(e[k]) and e[k] > 0, f'{k} must be positive')
        strength = e.get('strength', 1)
        check(_number(strength) and strength >= 0, 'invalid strength')
        col = e.get('color', BLUE)
        check(_vector(col, 3) and all(0 <= x <= 1 for x in col), 'color needs RGB in 0..1')
        if kind in ('speedlines', 'impact', 'debris', 'pulse', 'trail'):
            a = e if kind == 'trail' else e.get('at')
            if isinstance(a, dict):
                bones(a.get('character'), [a.get('bone')])
                check(_vector(a.get('offset', (0, 0, 0)), 3), 'invalid offset')
            else:
                check(_vector(a, 2) and all(0 <= x <= 1 for x in a), 'invalid at anchor')
        if kind == 'arcs':
            chain = e.get('chain', CHAIN)
            check(isinstance(chain, (list, tuple)) and len(chain) >= 2, 'chain needs two or more bones')
            bones(e.get('character'), chain)
        elif kind == 'tear':
            for key in ('a', 'b'):
                bones(e.get(key), ['chest'])
            check(e['a'] != e['b'], 'a and b must be different characters')
        elif kind == 'speedlines':
            check(e.get('mode', 'radial') in ('radial', 'parallel'), 'invalid mode')
            check(_number(e.get('angle', 0)), 'invalid angle')
        elif kind == 'debris':
            check(e.get('type', 'spark') in ('glass', 'spark', 'stone'), 'invalid debris type')
            check(type(e.get('count', 26)) is int and e.get('count', 26) > 0, 'invalid count')
            direction = e.get('dir', [1, 0])
            check(_vector(direction, 2) and any(direction), 'invalid dir')
            check(_number(e.get('spread', 360)) and 0 <= e.get('spread', 360) <= 360, 'invalid spread')
    flashes.sort()
    if len(flashes) > 4:
        raise ShotError('overlays: maximum 4 impact frames per shot')
    if len(set(flashes)) != len(flashes):
        raise ShotError('overlays: duplicate impact frame')
    if any(b - a < 24 for a, b in zip(flashes, flashes[2:])):
        raise ShotError('overlays: maximum two impact frames in any 24 frames')


def _project(cam, p, height):
    x, y, _ = project_point(cam, p, 540, height)
    r = math.radians(abs(cam['roll']))
    zoom = math.cos(r) + max(height / 540, 540 / height) * math.sin(r)
    return np.array([270 + (x - 270) * zoom, height/2 + (y - height/2) * zoom])


def _anchor(shot, t, a, height):
    if not isinstance(a, dict):
        return np.array([540*a[0], height*a[1]])
    c = _char(shot, a['character'])
    p = motion.bone_point(motion.pose_at(shot, c, t), motion.load_manifest(c['name']),
                          a['bone'], a.get('offset', (0, 0, 0)))
    return _project(camera_at(shot, t), p, height)


def _unit(angle):
    return np.array([math.cos(angle), math.sin(angle)])


def _normal(v):
    return np.array([-v[1], v[0]]) / max(1e-8, math.hypot(*v))


class Ink:
    """Separate antialiased masks for opaque ink, tinted light and hot filaments."""
    def __init__(self, img):
        self.img = img
        self.h, self.w = img.shape[:2]
        self.s = self.w / 540
        self.height = self.h / self.s
        self.hot, self.tint, self.dark = np.zeros((3, self.h, self.w), np.uint8)

    def poly(self, layer, pts, value):
        xy = np.rint(np.asarray(pts) * (16*self.s)).astype(np.int32)
        cv2.fillPoly(layer, [xy], int(min(value, 255)), cv2.LINE_AA, 4)

    def stroke(self, layer, pts, widths, value):
        pts = np.asarray(pts)
        d = np.gradient(pts, axis=0)
        n = np.stack((-d[:, 1], d[:, 0]), axis=1)
        n *= (np.asarray(widths) * .5 / np.maximum(.001, np.hypot(*d.T)))[:, None]
        self.poly(layer, np.vstack((pts+n, (pts-n)[::-1])), value)

    def knot(self, p, radius, value=255):
        for layer, size in ((self.tint, 1.8), (self.hot, 1)):
            cv2.circle(layer, tuple(np.rint(p*self.s*16).astype(int)),
                       round(radius*self.s*size*16), value, -1, cv2.LINE_AA, 4)

    def expose(self, color, power, narrow=False):
        mask = cv2.max(self.hot, self.tint)
        x, y, w, h = cv2.boundingRect(cv2.max(mask, self.dark))
        if not w or not power:
            return
        pad = math.ceil(self.s * 32)
        box = np.s_[max(0, y-pad):y+h+pad, max(0, x-pad):x+w+pad]
        dst = self.img[box]
        H, W = dst.shape[:2]
        small = cv2.resize(mask[box], (max(1, round(W/self.s)), max(1, round(H/self.s))),
                           interpolation=cv2.INTER_AREA)
        body = cv2.GaussianBlur(small, (7, 7), 1.4)
        if not narrow:
            fog = cv2.resize(small, (max(1, small.shape[1]//4), max(1, small.shape[0]//4)),
                             interpolation=cv2.INTER_AREA)
            fog = cv2.GaussianBlur(fog, (15, 15), 2.6)
            body = cv2.addWeighted(body, .86, cv2.resize(fog, small.shape[::-1]), 1.6, 0)
        light = cv2.addWeighted(self.tint[box], .65, cv2.resize(body, (W, H)), .95, 0)
        if cv2.countNonZero(self.dark[box]):
            alpha = 1 - self.dark[box].astype(np.float32) * (min(power, 1)/255)
            cv2.multiply(dst, cv2.merge([alpha]*3), dst)
        white = self.hot[box]
        rgb = [cv2.addWeighted(white, power/255, light, c*power/255, 0, dtype=cv2.CV_32F)
               for c in color]
        cv2.add(dst, cv2.merge(rgb), dst)


def _trail(ink, shot, t, e, rng):
    start = max(e['from'], t-e.get('length', 6))
    times = np.arange(t, start, -.125)[::-1]
    if not len(times):
        return
    pts = np.array([_anchor(shot, f, e, ink.height) for f in [start, *times]])
    u = np.linspace(0, 1, len(pts))
    d = np.gradient(pts, axis=0)
    n = np.stack((-d[:, 1], d[:, 0]), axis=1) / np.maximum(.001, np.hypot(*d.T))[:, None]
    width = e.get('width', 26)
    envelope = width * u**.72 * (1 - .55*u**14)
    profile = envelope * [rng.uniform(.88, 1.1) for _ in u]
    ink.stroke(ink.tint, pts, profile, 108)
    for side in (-1, 1):
        for j in range(0, len(u)-4, 9):
            sl = slice(j, j+5)
            path = pts[sl]+n[sl]*side*(envelope[sl, None]*.65+rng.uniform(2, 10))
            ink.stroke(ink.tint, path, [0, .6, 1.4, .9, 0], 145)
    for i, side in enumerate((-.36, -.12, .13, .38, -.56)):
        j = int(rng.uniform(.02, .42)*len(u))
        path = pts + n * (envelope * (side + .065*np.sin(10*u+i)))[:, None]
        ink.stroke(ink.hot if i in (0, 3) else ink.tint, path[j:],
                   (u[j:]-u[j])*width*(.085 if i else .16), 134+i*20)
        if j > 3:
            ink.stroke(ink.tint, path[:j-1], u[:j-1]*4, 100)
    ink.knot(pts[-1], min(width*.19, 5))


def _arcs(ink, shot, t, e, rng):
    state = motion.pose_at(shot, _char(shot, e['character']), t)
    joints = np.array([state['world'][b]['at'] for b in e.get('chain', CHAIN)])
    cam = camera_at(shot, t)
    reach = min(1, (t-e['from'])/e.get('grow', 6)) * (len(joints)-1)
    if reach <= 0:
        return
    flicker = 1 if whole_frame(t) % 2 else .78
    path = []
    for i, (a, b) in enumerate(zip(joints, joints[1:])):
        if i >= reach:
            break
        axis = b-a
        axis /= max(np.linalg.norm(axis), 1e-8)
        v = np.cross(axis, [0, 0, 1] if abs(axis[2]) < .9 else [1, 0, 0])
        v /= max(np.linalg.norm(v), 1e-8)
        q = np.cross(axis, v)
        end = min(1, reach-i)
        pa, pb = [_project(cam, p, ink.height) for p in (a, a+(b-a)*end)]
        ink.stroke(ink.tint, [pa, pb], [25, 14], 24)
        ink.knot(pa, rng.uniform(1.4, 3.1))
        for u in np.linspace(0, end, math.ceil(end*17)+1):
            phi = 8.5*(i+u) + rng.uniform(-.53, .53)
            radius = rng.uniform(.04, .09) * min(1, 9*u, 9*(1-u))
            p = a+(b-a)*u + radius*(v*math.cos(phi)+q*math.sin(phi))
            path.append(_project(cam, p, ink.height))
    if reach == len(joints)-1:
        ink.knot(path[-1], 2.4)
    for _ in range(rng.randint(4, 7)):
        p = rng.choice(path)
        d = _unit(rng.random()*math.tau)*rng.uniform(16, 64)
        twig = [p+d*u+_normal(d)*rng.uniform(-6, 6) if u else p for u in np.linspace(0, 1, 7)]
        ink.stroke(ink.hot, twig, np.linspace(1.4, 0, 7), 150*flicker)
    widths = np.array([rng.uniform(.6, 2.7) for _ in path])
    ink.stroke(ink.tint, path, widths*2.4, 195*flicker)
    ink.stroke(ink.hot, path, widths, 250*flicker)


def _speed(ink, center, e, rng):
    parallel = e.get('mode') == 'parallel'
    axis = _unit(math.radians(e.get('angle', 0)))
    for i in range(rng.randint(78, 108)):
        edge = rng.uniform(0, 540+ink.height)
        p = np.array([edge, 0.] if edge < 540 else [540., edge-540])
        if i % 2:
            p = [540, ink.height]-p
        d = center-p
        if parallel:
            d = axis*np.dot(d, axis)
        length = math.hypot(*d)
        if length < 154:
            continue
        v = d/length
        n = _normal(v)*rng.uniform(.5, 4.6)
        tip = p+v*max(0, length-rng.uniform(151, 243))*rng.uniform(.48, 1)
        base = p-v*6
        dark = rng.random() < .46
        layer = ink.dark if dark else ink.tint
        ink.poly(layer, [base-n, base+n*.35, tip], rng.uniform(95, 240) if dark else rng.uniform(12, 68))
        if not dark:
            ink.poly(ink.hot, [base, base+n*.21, .33*base+.67*tip], rng.uniform(8, 50))


def _debris(ink, center, age, e, rng, style):
    direction = math.atan2(*e.get('dir', [1, 0])[::-1])
    spread = math.radians(e.get('spread', 360))
    material = e.get('type', 'spark')
    for _ in range(e.get('count', 26)):
        velocity = _unit(direction + rng.uniform(-.5, .5)*spread)*rng.uniform(6, 45)
        p = center + velocity*age + [0, .64*age**2]
        size = rng.uniform(2.5, 11) * (1.35 if material == "glass" else 1)
        axis = _unit(rng.random()*math.tau + age*rng.uniform(-.42, .42))*size
        n = _normal(axis)*size*rng.uniform(.23, .66)
        glow = style.randint(145, 255)
        if material == 'spark':
            d = (velocity+[0, 1.28*age])*rng.uniform(.39, 1.05)
            ink.stroke(ink.hot, [p-d, p-.12*d, p], [0, size*.24, .5], glow)
        else:
            glass = material == 'glass'
            pts = [p-axis, p+n, p+axis, p+.47*axis-n*(.4 if glass else 1.4)]
            ink.poly(ink.dark, pts, 110 if glass else 245)
            if glass:
                ink.poly(ink.tint, pts[:3], glow*.53)
                ink.poly(ink.tint, [p-axis, p+.28*n, pts[3]], glow*.19)
                ink.stroke(ink.hot, [p-axis, p+.16*n, p+axis], [0, .5, 0], 95)
                if glow > 239:
                    ink.stroke(ink.hot, [p-n*3, p, p+n*3], [0, 1.2, 0], 180)
            ink.stroke(ink.hot, pts[:3], [0, 1.55, .3], glow*.74 if glass else 96)


def _pulse(ink, center, u, e, rng):
    radius = e.get('radius', 240)*(1-(1-u)**2)
    if radius < .5:
        return
    cx, cy = map(float, center*ink.s)
    r = radius*ink.s
    x0, y0 = max(0, int(cx-r)), max(0, int(cy-r))
    x1, y1 = min(ink.w, int(cx+r)+1), min(ink.h, int(cy+r)+1)
    if x0 >= x1 or y0 >= y1:
        return
    dx = np.arange(x0, x1, dtype=np.float32)-float(cx)
    dy = np.arange(y0, y1, dtype=np.float32)[:, None]-float(cy)
    dist = np.sqrt(dx**2+dy**2)
    pressure = np.maximum(0, 1-np.abs((r-dist)/(15*ink.s)-1))
    factor = 1-9*ink.s*(1-u)*pressure/np.maximum(dist, 1)
    ink.img[y0:y1, x0:x1] = cv2.remap(ink.img, cx+dx*factor, cy+dy*factor,
                                      cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    for j in range(19):
        a = j*math.tau/19
        angles = np.linspace(a, a+rng.uniform(.19, .36), 16)
        path = [center+_unit(b)*(radius+rng.uniform(-1.4, 1.4)) for b in angles]
        widths = np.sin(np.linspace(0, math.pi, 16))*rng.uniform(1.4, 5)
        ink.stroke(ink.tint, path, widths*2, 220)
        ink.stroke(ink.hot, path, widths*.58, 245)


def _tear(ink, shot, t, e, rng):
    cam = camera_at(shot, t)
    a, b = [motion.pose_at(shot, _char(shot, e[k]), t)['world'] for k in ('a', 'b')]

    def pair(bone):
        return [_project(cam, state[bone]['at'], ink.height) for state in (a, b)]

    center = np.mean(pair('chest'), axis=0)
    u = (t-e['from'])/(e['to']-e['from'])
    extent = max(90, np.linalg.norm(np.mean(pair('head'), axis=0)-center)*1.65)
    z = np.linspace(-1, 1, 81)
    shape = (1-z*z)
    band = center + np.column_stack(([rng.uniform(-7, 7) for _ in z], z*extent))
    # Refraction is confined to the seam, including its feathered ends.
    x0 = max(0, round((center[0]-36)*ink.s))
    x1 = min(ink.w, round((center[0]+36)*ink.s))
    if x1 > x0:
        y, x = np.mgrid[:ink.h, x0:x1].astype(np.float32)
        spine = np.interp(y[:, 0], band[:, 1]*ink.s, band[:, 0]*ink.s).astype(np.float32)
        shift = np.maximum(0, 1-abs(x-spine[:, None])/(29*ink.s))
        shift *= 5*ink.s*np.maximum(0, 1-((y/ink.s-center[1])/extent)**2)
        for channel, sign in ((0, 1), (2, -1)):
            ink.img[:, x0:x1, channel] = cv2.remap(ink.img[:, :, channel], x+sign*shift, y,
                                                    cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    widths = shape*np.array([rng.uniform(3, 19) for _ in z])
    for sign in (-1, 1):
        offset = shape * (18+11*np.sin(z*9+sign))
        fringe = band.copy()
        fringe[:, 0] += offset*sign
        ink.stroke(ink.tint, fringe, widths*.32, 115)
        for j in range(7, 77, 9):
            p = fringe[j]
            d = np.array([sign*rng.uniform(3, 18), rng.uniform(-30, 18)])
            ink.stroke(ink.hot, [p, p+d*.5, p+d], [0, rng.uniform(.5, 2), 0], 170)
    ink.stroke(ink.tint, band, widths*2.8, 180)
    ink.stroke(ink.hot, band, widths*.45, 255)
    joints = ('hand_r', 'thigh_l', 'upperarm_l', 'neck', 'spine', 'forearm_l',
              'hand_l', 'head', 'thigh_r', 'upperarm_r', 'pelvis', 'forearm_r', 'chest')
    for i, joint in enumerate(joints):
        if joint not in a or joint not in b:
            continue
        p, q = pair(joint)
        bow = rng.uniform(-72, 72)
        width = rng.uniform(.38, 1.94)
        snap = max(0, min(1, (u*len(joints)-i)*1.6))
        if snap == 1:
            continue
        for start, end in ((p, q), (q, p)):
            s = np.linspace(0, .5*(1-snap), 11)
            path = start + (end-start)*s[:, None]
            path[:, 1] += np.sin(s*math.pi)*bow + [0, *[rng.uniform(-3, 3) for _ in range(9)], 0]
            ink.stroke(ink.hot, path, np.linspace(width, .45*(1-snap), len(s)), 110+9*i)
            if snap:
                ink.knot(path[-1], 1.6)


def apply(shot, t, lin, w, h):
    """Draw active overlays in list order into the compositor's linear buffer."""
    validate(shot)
    frame = whole_frame(t)
    for i, e in enumerate(shot.get('overlays', [])):
        kind = e['kind']
        if kind == 'impact':
            continue
        start = e.get('from', e.get('f'))
        life = e.get('life', 9 if kind == 'pulse' else 22)
        if not start <= t < e.get('to', start+life):
            continue
        power = e.get('strength', 1.)
        if not power:
            continue
        ink = Ink(lin)
        seed = f"{shot.get('shot', 0)}:{i}"
        rng = random.Random(f'{seed}:{frame//2}')
        if kind == 'trail':
            _trail(ink, shot, t, e, rng)
        elif kind == 'arcs':
            _arcs(ink, shot, t, e, rng)
        elif kind == 'tear':
            _tear(ink, shot, t, e, rng)
        else:
            center = _anchor(shot, start if kind == 'debris' else t, e['at'], ink.height)
            age = t-start
            if kind == 'speedlines':
                _speed(ink, center, e, rng)
            elif kind == 'pulse':
                _pulse(ink, center, age/life, e, rng)
                power *= (1-age/life)**1.7
            else:
                _debris(ink, center, age, e, random.Random(seed), rng)
                power *= min(1, 3*(1-age/life))
        ink.expose(e.get('color', EMBER if kind == 'trail' else BLUE), power, kind == 'speedlines')
    return lin


def finish(shot, frame, img):
    """Ink pass after shutter integration. Accept linear RGB or display RGB8."""
    validate(shot)
    for i, e in enumerate(shot.get('overlays', [])):
        if e['kind'] != 'impact' or frame not in e['frames']:
            continue
        second = frame != e['frames'][0]
        h, w = img.shape[:2]
        scale = w/540
        center = _anchor(shot, frame, e['at'], h/scale)
        rng = random.Random(f"{shot.get('shot', 0)}:{i}:{frame//2}")
        linear = img if img.dtype != np.uint8 else (img.astype(np.float32)/255)**2.2
        lum = cv2.transform(linear, np.array([[.2126, .7152, .0722]], np.float32))
        grey = cv2.convertScaleAbs(np.sqrt(np.maximum(lum, 0)), alpha=255)
        lo, hi = np.percentile(grey[::8, ::8], [42, 78])
        lo, hi = max(33, lo), max(81, hi)
        # Light cuts through midtones near contact. Keep deep silhouettes intact.
        y = (np.arange(h, dtype=np.float32)/scale-center[1]).astype(np.float32)
        x = (np.arange(w, dtype=np.float32)/scale-center[0]).astype(np.float32)
        halo = np.maximum(0, 1-(x*x+y[:, None]**2)/190**2)
        tone = (grey > lo).astype(np.uint8)
        tone += (grey > hi*(1-.54*halo)).astype(np.uint8)
        edges = cv2.Canny(grey, 65, 135)
        k = max(1, round(1.4*scale))
        tone[cv2.dilate(edges, np.ones((k, k), np.uint8)) > 0] = 0
        if second:
            tone = 2-tone
        for j in range(52):
            v = _unit(rng.random()*math.tau)
            n = _normal(v)*rng.uniform(1, 11)
            r = rng.uniform(15, 96)
            length = rng.uniform(28, 275)*(1.35 if second else 1)
            p = center + v*r
            tri = [p, p+v*length+n, p+v*(length*.69)-n*.24]
            cv2.fillConvexPoly(tone, np.rint(np.array(tri)*scale).astype(np.int32), 0)
        palette = np.array([[.001, .002, .008], [.024, .039, .147], [.76, .935, 1]], np.float32)
        if img.dtype == np.uint8:
            palette = np.rint(255*palette**(1/2.2)).astype(np.uint8)
        return cv2.merge([cv2.LUT(tone, np.pad(c, (0, 253))) for c in palette.T])
    return img
