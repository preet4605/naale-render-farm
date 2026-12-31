"""Soft things laid over the finished picture in linear light: dust, ring streaks, hit flashes, bloom, colour. J = what fx() of the scene wrote for this picture."""
import math
import cv2, numpy as np
_P = {}
def puff(seed, n=256):
    if seed in _P: return _P[seed]
    g = np.random.default_rng(seed); a = np.zeros((n, n), 'f4')
    for k, w in ((4, 1.), (8, .6), (16, .38), (32, .2)): a += w*cv2.resize(g.random((k+3, k+3)).astype('f4'), (n, n), interpolation=cv2.INTER_CUBIC)
    y, x = np.mgrid[-1:1:n*1j, -1:1:n*1j]; r = np.sqrt(x*x+y*y); a = (a-a.min())/(a.max()-a.min()); _P[seed] = (np.clip(1.15-r*1.15, 0, 1)**1.1*np.clip(a*1.7-.35+.25*(1-r), 0, 1)).astype('f4'); return _P[seed]
def apply(m, J, f):
    """m: BGR linear 0..1"""
    h, w = m.shape[:2]; u = w/540
    for x, y, r, a, seed, col in J.get('dust', []):
        r = r*h; x, y = x*w, y*h
        if r < 2 or a < .01 or x+r < 0 or y+r < 0 or x-r > w or y-r > h: continue
        r = min(r, 1.4*h); s = 2*r/256; M = cv2.getRotationMatrix2D((128, 128), seed*47 % 360, s); M[:, 2] += (x-128, y-128); k = cv2.warpAffine(puff(int(seed) % 9), M, (w, h))[..., None]*a; m = m*(1-k)+np.array(col[::-1], 'f4')*k
    add = np.zeros_like(m)
    for pts, r, g, col in J.get('streak', []):
        q = np.array(pts, 'f4')*(w, h)
        for i in range(len(q)-1):
            if np.abs(q[i:i+2]).max() > 3*h: continue
            cv2.line(add, tuple(int(v) for v in q[i]), tuple(int(v) for v in q[i+1]), tuple(float(c*g*((i+1)/len(q))**1.5) for c in col[::-1]), max(1, int(r*h*(i+1)/len(q))), cv2.LINE_AA)
    if add.any(): add = cv2.GaussianBlur(add, (0, 0), 5*u)+.7*cv2.GaussianBlur(add, (0, 0), 14*u)
    for x, y, r, g, col in J.get('flash', []):
        yy, xx = np.ogrid[:h, :w]; d = np.hypot(xx-x*w, yy-y*h)/(r*h); add += (np.exp(-d*d*3)*g)[..., None]*np.array(col[::-1], 'f4')
    m = m+add; b = np.clip(m-.55, 0, 2); m = m+.35*cv2.GaussianBlur(b, (0, 0), 7*u)+.18*cv2.GaussianBlur(b, (0, 0), 24*u)
    lum = m@np.array([.07, .72, .21], 'f4'); m = m+np.array([.0075, .0055, .0035], 'f4')*np.exp(-lum*18)[..., None]      # shadows keep a little cold air
    yy, xx = np.ogrid[-1:1:h*1j, -1:1:w*1j]; m = m*(1-.20*np.clip(np.hypot(xx*.8, yy*.85)-.45, 0, 1))[..., None]
    g = np.random.default_rng(f).normal(0, 1, (h, w, 1)).astype('f4'); return np.clip(m*(1+.022*g), 0, None)*J.get('fade', 1)
def to8(m): m = np.clip(m, 0, 1); return ((np.where(m <= .0031308, m*12.92, 1.055*m**(1/2.4)-.055))*255+.5).astype('uint8')
LIN = np.where(np.arange(256)/255 <= .04045, np.arange(256)/255/12.92, ((np.arange(256)/255+.055)/1.055)**2.4).astype('f4')
