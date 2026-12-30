"""Outro: the red sliver turns flat, becomes a line, and the title opens from it (90+ frames)."""
from pathlib import Path
from . import *

HERE = Path(__file__).resolve().parent


class Title(Effect):
    t = 0.

    def layers(self, w, h, get_matte=None):
        t, S = self.t, h/1920
        yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)/S
        def part(name):
            return cv2.resize(cv2.imread(str(HERE/name), 0), (w, h), interpolation=cv2.INTER_AREA).astype(np.float32)/255
        out = np.zeros((h, w, 3), np.float32)
        turn = ease(t/17)
        ang = radians(68)*(1-turn)
        grow = ease((t-9)/17)
        half, thick = 34+346*grow, 7-4.6*grow
        dx, dy = xx-540, yy-968
        u, v = dx*cos(ang)-dy*sin(ang), dx*sin(ang)+dy*cos(ang)
        width = thick*np.sqrt(np.clip(1-(u/half)**2, 0, 1))
        core = np.clip(width-np.abs(v)+.6, 0, 1.2)*(np.abs(u) < half)
        halo = np.exp(-np.abs(v)/26)*np.exp(-(np.maximum(0, np.abs(u)-half*.8)/40)**2)
        pulse = 1+.18*sin(t*.42)
        out += core[..., None]*(R*2.6+W*.10)*pulse + halo[..., None]*R*.17*pulse
        a = ease((t-22)/14)
        if a > 0:   # letters rise out of the line and cool from red to white
            m = part('title_a.png')*np.clip((yy-(968-250*a))/26, 0, 1)
            k = ease((t-28)/18)
            out += m[..., None]*(mix(R*1.7, W*.92, k))
            out += cv2.GaussianBlur(m, (0, 0), 14*S)[..., None]*R*.55*(1-.7*k)
        b = ease((t-46)/14)
        if b > 0:
            m = part('title_b.png')
            out += m[..., None]*mix(R, V(1, .20, .16), .5)*b*.95
        out *= 1-ease((t-90)/6)*0
        yield out.astype(np.float32), np.zeros((h, w, 1), np.float32), True, None


def build(frame, params):
    s = Title(params, [0, 0, 0])
    s.t = float(frame)
    return s
