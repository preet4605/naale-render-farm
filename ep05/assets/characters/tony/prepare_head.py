"""Build Tony's head assets into tony/parts/ (reads tony_head_v1 only for the base face).

    python -B prepare_head.py

Everything is seeded, so a cold start (the farm) gives the same files.
Writes: tony_skin_col.png / tony_skin_nrm.png (1024), tony_skin_orm.png (512),
tony_base.npz (face, new UVs, lid margins), tony_hair.npz (static strands),
tony_bound.npz (brows and goatee bound to face triangles), tony_iris.npz (eyes).
"""
from pathlib import Path
import numpy as np
from PIL import Image
from scipy.spatial import cKDTree

HERE = Path(__file__).resolve().parent
SRC = HERE.parent / "tony_head_v1" / "parts"
OUT = HERE / "parts"
FILES = ("tony_skin_col.png", "tony_skin_nrm.png", "tony_skin_orm.png",
         "tony_base.npz", "tony_hair.npz", "tony_bound.npz", "tony_iris.npz")

EYE_X, EYE_Z = 0.02787, 1.7463
CEN = np.array([0.0, 0.012, 1.772])
Z0, Z1 = 1.512, 1.846          # height covered by the skin texture


def sm(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def ga(x, c, w):
    return np.exp(-((x - c) / w) ** 2)


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def vnoise(p, cell, seed):
    """Smooth 3D value noise in -1..1 for points p (N,3)."""
    q = p / cell + seed * 17.31
    i = np.floor(q).astype(np.int64)
    f = q - i
    f = f * f * (3 - 2 * f)
    out = 0.0
    for dx in (0, 1):
        for dy in (0, 1):
            for dz in (0, 1):
                h = (i[:, 0] + dx) * 73856093 ^ (i[:, 1] + dy) * 19349663 ^ (i[:, 2] + dz) * 83492791
                h = (h ^ (h >> 13)) * 1274126177
                v = ((h ^ (h >> 16)) & 0xFFFF) / 32767.5 - 1.0
                w = (f[:, 0] if dx else 1 - f[:, 0]) * (f[:, 1] if dy else 1 - f[:, 1]) * (f[:, 2] if dz else 1 - f[:, 2])
                out = out + v * w
    return out


def warp(p):
    """Broader, squarer jaw than the base scan (keeps Tony apart from Reed)."""
    q = np.array(p, dtype=np.float64)
    x, y, z = q[:, 0], q[:, 1], q[:, 2]
    jaw = ga(z, 1.660, 0.036) * sm(0.016, 0.050, np.abs(x)) * (1 - sm(0.050, 0.085, y))
    q[:, 0] *= 1 + 0.085 * jaw
    chin = ga(z, 1.632, 0.014) * ga(np.abs(x), 0.019, 0.009) * sm(-0.045, -0.070, y)
    q[:, 1] -= 0.0020 * chin
    q[:, 2] -= 0.0012 * chin
    return q


def hairline(p):
    """Height of the hairline under each point (front is -y). Uneven, a little receded at the temples."""
    d = p - CEN
    ang = np.arctan2(d[:, 0], -d[:, 1])
    a = np.abs(ang)
    z = np.interp(a, [0.0, 0.25, 0.52, 0.72, 0.95, 1.15, 1.35, 1.52, 1.75, 2.1, 2.5, 3.15],
                  [1.8035, 1.8045, 1.8090, 1.8010, 1.7760, 1.7550, 1.7400, 1.7640, 1.7560, 1.7180, 1.6960, 1.6900])
    return z + 0.0020 * np.sin(ang * 9 + 0.8) + 0.0013 * np.sin(ang * 23 - 0.4) + 0.0010 * np.sin(ang * 47 + 2)


def is_ear(p):
    return (np.abs(p[:, 0]) > 0.0625) & (((p[:, 1] - 0.016) / 0.026) ** 2 + ((p[:, 2] - 1.727) / 0.045) ** 2 < 1)


def vertex_normals(p, f):
    n = np.zeros_like(p)
    fn = np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]])
    for k in range(3):
        np.add.at(n, f[:, k], fn)
    return unit(n)


def sample_surface(p, n, f, count, rng):
    """Area-weighted random points on triangles f. Returns (points, normals, tri, bary)."""
    area = np.linalg.norm(np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]]), axis=1)
    tri = rng.choice(len(f), count, p=area / area.sum())
    r1, r2 = np.sqrt(rng.random(count)), rng.random(count)
    b = np.stack([1 - r1, r1 * (1 - r2), r1 * r2], 1)
    pts = (p[f[tri]] * b[:, :, None]).sum(1)
    nr = unit((n[f[tri]] * b[:, :, None]).sum(1))
    return pts, nr, tri, b


def ribbons(path, up, width, colors):
    """Flat strands along path (M,S,3): two triangles a step, edges tilted so they
    shade round. width (M,S). colors (M,S,3)."""
    M, S = path.shape[:2]
    tan = unit(np.gradient(path, axis=1))
    up = unit(up - (up * tan).sum(2, keepdims=True) * tan)
    side = np.cross(tan, up)
    w = width[..., None]
    pos = np.stack([path - side * w * 0.5, path + side * w * 0.5], 2)
    nrm = np.stack([unit(up - side * 0.75), unit(up + side * 0.75)], 2)
    col = np.repeat(colors[:, :, None], 2, 2) * np.array([0.85, 1.15])[None, None, :, None]
    vid = np.arange(M * S * 2).reshape(M, S, 2)
    a, b = vid[:, :-1, 0], vid[:, :-1, 1]
    c, d = vid[:, 1:, 0], vid[:, 1:, 1]
    F = np.concatenate([np.stack([a, b, d], -1).reshape(-1, 3), np.stack([a, d, c], -1).reshape(-1, 3)])
    pf, nf = pos.reshape(-1, 3), nrm.reshape(-1, 3)
    fn = np.cross(pf[F[:, 1]] - pf[F[:, 0]], pf[F[:, 2]] - pf[F[:, 0]])
    flip = (fn * nf[F[:, 0]]).sum(1) < 0
    F[flip] = F[flip][:, ::-1]
    return pf.astype(np.float32), nf.astype(np.float32), F.astype(np.int32), np.clip(col.reshape(-1, 3), 0, 1).astype(np.float32)


# ---------------------------------------------------------------- head hair
def build_hair(P, N, F):
    rng = np.random.default_rng(41)
    pts, nr, _, _ = sample_surface(P, N, F[(P[F].mean(1)[:, 2] > 1.66)], 260000, rng)
    keep = ~is_ear(pts)
    pts, nr = pts[keep], nr[keep]
    tree = cKDTree(pts)

    def project(x, h):
        _, i = tree.query(x, k=6)
        s, n = pts[i].mean(1), unit(nr[i].mean(1))
        return s + n * h[:, None], n

    # roots, evenly spread by rejection on a minimum distance grid
    cand = rng.choice(len(pts), 120000, replace=False)
    edge = pts[cand, 2] - hairline(pts[cand])
    cand, edge = cand[edge > -0.001], edge[edge > -0.001]
    cell = np.floor(pts[cand] / 0.0019).astype(np.int64)
    _, first = np.unique(cell, axis=0, return_index=True)
    cand, edge = cand[first], edge[first]
    thin = rng.random(len(cand)) < 0.30 + 0.70 * sm(-0.001, 0.009, edge)
    cand, edge = cand[thin], edge[thin]
    if len(cand) > 11000:
        pick = rng.choice(len(cand), 11000, replace=False)
        cand, edge = cand[pick], edge[pick]
    R, RN = pts[cand], nr[cand]
    M = len(R)
    x, y, z = R.T
    top = sm(1.788, 1.812, z) * (1 - sm(0.048, 0.064, np.abs(x)))
    top = np.maximum(top, sm(-0.030, -0.052, y) * sm(1.792, 1.806, z) * (1 - sm(0.050, 0.064, np.abs(x))))
    front = sm(-0.020, -0.060, y) * top
    back = sm(0.045, 0.085, y) * (1 - top)

    L = (0.011 + 0.032 * top + 0.024 * front + 0.010 * back) * rng.uniform(0.75, 1.2, M)
    L *= 0.45 + 0.55 * sm(0.0, 0.010, edge)
    lift = (0.0009 + 0.0062 * top + 0.0068 * front + 0.0006 * back) * rng.uniform(0.6, 1.3, M)
    lift *= 0.3 + 0.7 * sm(0.0, 0.008, edge)

    def flow(q, tp):
        bk = sm(0.040, 0.088, q[:, 1])[:, None]
        wave = 0.20 * np.sin(q[:, 0] * 120 + q[:, 1] * 55)
        g_top = np.stack([0.42 + 1.3 * wave - 2.0 * q[:, 0], np.ones(len(q)), np.full(len(q), 0.10)], 1)
        g_side = np.stack([wave * 0.3, np.full(len(q), 0.9), np.full(len(q), -0.34)], 1)
        g_back = np.stack([-q[:, 0] * 4, np.full(len(q), 0.15), -np.ones(len(q))], 1)
        return tp * g_top + (1 - tp) * ((1 - bk) * g_side + bk * g_back)

    S = 6
    t = np.linspace(0, 1, S)
    path = np.zeros((M, S, 3))
    up = np.zeros((M, S, 3))
    cur = R.copy()
    path[:, 0], up[:, 0] = R - RN * 0.0004, RN
    jit = unit(rng.normal(size=(M, 3))) * 0.16
    for j in range(1, S):
        tp = np.maximum(sm(1.782, 1.812, cur[:, 2]) * (1 - sm(0.050, 0.068, np.abs(cur[:, 0]))), top)[:, None]
        g = flow(cur, tp) + jit
        _, n = project(cur, np.zeros(M))
        g = unit(g - (g * n).sum(1, keepdims=True) * n)
        nxt = cur + g * (L / (S - 1))[:, None]
        h = 0.0004 + lift * np.sin(np.pi * min(1.0, 0.08 + 0.74 * t[j])) ** 0.8
        path[:, j], up[:, j] = project(nxt, h)
        cur = path[:, j]

    # clumps: neighbouring strands draw together towards the tips
    guides = rng.choice(M, 420, replace=False)
    _, near = cKDTree(R[guides]).query(R)
    g = guides[near]
    pull = (rng.uniform(0.45, 0.9, len(guides))[near] * (0.45 + 0.55 * top))[:, None, None] * (t[None, :, None] ** 1.1)
    path = path + pull * (path[g] - path)
    path += (unit(rng.normal(size=(M, 3))) * rng.uniform(0, 0.0012, (M, 1)))[:, None] * t[None, :, None] ** 2

    width = rng.uniform(0.00095, 0.00150, (M, 1)) * (1.35 - 0.35 * top[:, None]) * np.interp(t, [0, 0.55, 0.85, 1], [1, 0.9, 0.55, 0.08])[None]
    base = np.array([0.017, 0.0085, 0.0045])[None] * rng.uniform(0.62, 1.45, (M, 1))
    clump_tone = rng.uniform(0.75, 1.3, len(guides))[near]
    base = base * clump_tone[:, None]
    grey = (rng.random(M) < 0.09 * sm(0.048, 0.062, np.abs(x)) * sm(0.040, -0.01, y)) | (rng.random(M) < 0.002)
    base[grey] = np.array([0.065, 0.055, 0.050]) * rng.uniform(0.8, 1.2, (int(grey.sum()), 1))
    col = base[:, None] * (0.7 + 0.75 * sm(0.0, 0.9, t))[None, :, None]
    pos, nrm, idx, c = ribbons(path, up, width, col)
    np.savez_compressed(OUT / "tony_hair.npz", pos=pos, nrm=nrm, idx=idx, col=c)
    print("hair strands", M, "triangles", len(idx))


# ------------------------------------------------- brows and goatee (bound)
def bind(P, F, pos, nrm, M):
    """Store strands in the frame of the face triangle under each root."""
    V = len(pos) // M
    pos, nrm = pos.reshape(M, V, 3).astype(np.float64), nrm.reshape(M, V, 3).astype(np.float64)
    roots = pos[:, :2].mean(1)
    cen = P[F].mean(1)
    _, cand = cKDTree(cen).query(roots, k=10)
    tri = np.zeros(M, np.int32)
    bary = np.zeros((M, 3))
    for i, p in enumerate(roots):
        best = 1e9
        for ti in cand[i]:
            a, b, c = P[F[ti]]
            v0, v1, v2 = b - a, c - a, p - a
            d00, d01, d11, d20, d21 = v0 @ v0, v0 @ v1, v1 @ v1, v2 @ v0, v2 @ v1
            den = d00 * d11 - d01 * d01
            if abs(den) < 1e-18:
                continue
            v = (d11 * d20 - d01 * d21) / den
            w = (d00 * d21 - d01 * d20) / den
            bb = np.clip([1 - v - w, v, w], 0, 1)
            bb = bb / max(bb.sum(), 1e-9)
            dist = np.linalg.norm(p - bb @ P[F[ti]])
            if dist < best:
                best, tri[i], bary[i] = dist, ti, bb
    v0, v1, v2 = (P[F[tri, k]] for k in range(3))
    e1 = unit(v1 - v0)
    n = unit(np.cross(v1 - v0, v2 - v0))
    e2 = np.cross(n, e1)
    origin = v0 * bary[:, :1] + v1 * bary[:, 1:2] + v2 * bary[:, 2:]
    R = np.stack([e1, e2, n], 1)                     # (M,3,3)
    lp = np.einsum("mvc,mkc->mvk", pos - origin[:, None], R)
    ln = np.einsum("mvc,mkc->mvk", nrm, R)
    return tri, bary.astype(np.float32), lp.astype(np.float32), ln.astype(np.float32)


class Front:
    """The face seen from the front: y and normal for any (x, z)."""

    def __init__(self, P, N, F, rng):
        f = F[(P[F].mean(1)[:, 1] < -0.035) & (P[F].mean(1)[:, 2] > 1.60) & (P[F].mean(1)[:, 2] < 1.79)]
        pts, nr, _, _ = sample_surface(P, N, f, 200000, rng)
        ok = nr[:, 1] < -0.05
        self.p, self.n = pts[ok], nr[ok]
        self.tree = cKDTree(self.p[:, [0, 2]])

    def __call__(self, x, z):
        q = np.stack([x, z], 1)
        d, i = self.tree.query(q, k=24)
        y = np.where(d < 0.0012, self.p[i, 1], 1.0).min(1)    # outermost sheet
        y = np.where(y > 0.5, self.p[i[:, 0], 1], y)
        return np.stack([x, y, z], 1), self.n[i[:, 0]]


def short_strands(front, x, z, direction, length, lift, width, colors, rng, S=5):
    M = len(x)
    t = np.linspace(0, 1, S)
    d = unit(np.stack([direction[:, 0], direction[:, 1]], 1))
    path, up = np.zeros((M, S, 3)), np.zeros((M, S, 3))
    for j in range(S):
        p, n = front(x + d[:, 0] * length * t[j], z + d[:, 1] * length * t[j])
        h = 0.00018 + lift * np.sin(np.pi * min(1.0, 0.05 + 0.62 * t[j]))
        path[:, j], up[:, j] = p + n * h[:, None], n
    w = width[:, None] * np.interp(t, [0, 0.45, 1], [0.85, 1.0, 0.06])[None]
    col = colors[:, None] * (0.85 + 0.35 * t)[None, :, None]
    return ribbons(path, up, w, col)


def build_brows(front):
    rng = np.random.default_rng(5)
    X, Z, D, L, W, C = [], [], [], [], [], []
    for s in (-1.0, 1.0):
        M = 620
        u = rng.beta(1.25, 1.35, M)                       # 0 inner .. 1 outer
        x = 0.0105 + 0.0400 * u
        mid = np.interp(u, [0, 0.35, 0.68, 1], [1.7560, 1.7592, 1.7605, 1.7558])
        half = np.interp(u, [0, 0.3, 0.65, 1], [0.0034, 0.0032, 0.0023, 0.0006])
        v = np.clip(rng.normal(0, 0.55, M), -1.25, 1.25)  # -1 lower .. 1 upper
        z = mid + half * v + (0.0006 if s < 0 else 0.0)
        ang = np.interp(u, [0, 0.14, 0.35, 0.7, 1], [78, 55, 22, 2, -22]) - 24 * v * sm(0.1, 0.3, u)
        ang = np.radians(ang + rng.normal(0, 7, M))
        X.append(s * x), Z.append(z)
        D.append(np.stack([s * np.cos(ang), np.sin(ang)], 1))
        L.append(rng.uniform(0.0036, 0.0066, M) * np.interp(u, [0, 0.8, 1], [0.9, 1.0, 0.7]))
        W.append(rng.uniform(0.00030, 0.00050, M) * np.interp(u, [0, 0.7, 1], [1.0, 1.0, 0.75]))
        C.append(np.array([0.018, 0.009, 0.005])[None] * rng.uniform(0.6, 1.4, (M, 1)))
    x, z, d, L, W, C = map(np.concatenate, (X, Z, D, L, W, C))
    lift = rng.uniform(0.0002, 0.0007, len(x))
    return short_strands(front, x, z, d, L, lift, W, C, rng, S=4), len(x)


def beard_density(x, z):
    """0..1 goatee coverage: moustache, soul patch, chin, and the narrow links round the mouth."""
    ax = np.abs(x)
    p = np.stack([x, np.zeros_like(x), z], 1)
    jag = 0.0011 * vnoise(p, 0.0040, 3) + 0.0006 * vnoise(p, 0.0017, 4)
    u = np.clip(ax / 0.029, 0, 1)
    top = 1.6896 - 0.0062 * u ** 2.2                      # moustache upper edge
    bot = 1.6806 - 0.0075 * sm(0.45, 1.0, u)              # just above the lip
    soft = 0.0011
    must = sm(-soft, soft, top + jag - z) * sm(-soft, soft, z - (bot + jag * 0.5)) * (1 - sm(0.0245, 0.0305, ax + jag))
    must *= 1 - 0.55 * ga(x, 0, 0.0016) * sm(1.684, 1.689, z)
    centre = 0.0252 + 0.0028 * sm(1.672, 1.650, z) - 0.0060 * sm(1.650, 1.636, z)
    link = (1 - sm(0.0026, 0.0050, np.abs(ax - centre) + jag * 0.8)) * sm(1.640, 1.648, z) * (1 - sm(1.678, 1.683, z))
    chin_w = np.interp(z, [1.622, 1.630, 1.640, 1.652, 1.658], [0.009, 0.018, 0.0255, 0.0245, 0.017])
    chin = (1 - sm(-0.003, 0.002, ax - chin_w + jag * 1.6)) * sm(1.6235, 1.629, z + jag) * (1 - sm(1.6535, 1.6585, z + jag + 0.004 * sm(0.006, 0.02, ax)))
    soul = (1 - sm(0.0030, 0.0062, ax + jag * 0.7)) * sm(1.652, 1.655, z) * (1 - sm(1.6615, 1.6640, z))
    return np.clip(np.maximum.reduce([must, link * 0.92, chin, soul]), 0, 1)


def build_beard(front):
    rng = np.random.default_rng(11)
    gx, gz = np.meshgrid(np.arange(-0.036, 0.036, 0.00082), np.arange(1.621, 1.693, 0.00082))
    x = gx.ravel() + rng.uniform(-0.0005, 0.0005, gx.size)
    z = gz.ravel() + rng.uniform(-0.0005, 0.0005, gx.size)
    dens = beard_density(x, z)
    keep = rng.random(len(x)) < dens ** 1.5 * 0.90
    x, z, dens = x[keep], z[keep], dens[keep]
    M = len(x)
    ax, s = np.abs(x), np.sign(x)
    must = z > 1.6790
    d = np.stack([-s * 0.10 * sm(0.006, 0.02, ax), -np.ones(M)], 1)
    d[must] = np.stack([s[must] * (0.45 + 0.55 * sm(0.0, 0.012, ax[must])), -0.55 - 0.35 * sm(0.014, 0.028, ax[must])], 1)
    ang = rng.normal(0, 0.24, M)
    d = np.stack([d[:, 0] * np.cos(ang) - d[:, 1] * np.sin(ang), d[:, 0] * np.sin(ang) + d[:, 1] * np.cos(ang)], 1)
    L = rng.uniform(0.0022, 0.0046, M) * (0.55 + 0.45 * dens)
    L[must] *= 0.95
    lift = rng.uniform(0.0004, 0.0016, M) * (0.4 + 0.6 * dens)
    W = rng.uniform(0.00032, 0.00056, M)
    C = np.array([0.020, 0.011, 0.006])[None] * rng.uniform(0.55, 1.5, (M, 1))
    grey = rng.random(M) < np.where((z < 1.646) & (ax > 0.006), 0.09, 0.02)
    C[grey] = np.array([0.13, 0.115, 0.10])
    return short_strands(front, x, z, d, L, lift, W, C, rng, S=4), M


# -------------------------------------------------------------------- skin
def cylinder_uv(P, F):
    """New unwrap: one texel is about a third of a millimetre on the face."""
    a = np.arctan2(P[:, 0], -(P[:, 1] - 0.012))           # 0 = front, +-pi = nape
    u = 0.5 + 0.5 * np.sign(a) * (np.abs(a) / np.pi) ** 0.72
    v = (Z1 - P[:, 2]) / (Z1 - Z0)
    F = F.copy()
    extra = []
    remap = {}
    for ti in np.flatnonzero((np.ptp(u[F], axis=1) > 0.5) & (P[F][:, :, 1].mean(1) > 0.03)):
        for k in range(3):
            i = F[ti, k]
            if u[i] < 0.5:
                if i not in remap:
                    remap[i] = len(u) + len(extra)
                    extra.append(i)
                F[ti, k] = remap[i]
    vmap = np.r_[np.arange(len(P)), np.array(extra, np.int64)]
    U = np.stack([u[vmap], v[vmap]], 1)
    U[len(P):, 0] = 1.0
    return vmap.astype(np.int32), U.astype(np.float32), F.astype(np.int32)


def rasterize(uv, F, attrs, size):
    """Interpolate per-vertex attrs into texture space."""
    img = np.zeros((size, size, attrs.shape[1]))
    hit = np.zeros((size, size), bool)
    px = uv * size - 0.5
    for tri in F:
        a, b, c = px[tri]
        x0, y0 = np.floor(np.minimum(np.minimum(a, b), c)).astype(int)
        x1, y1 = np.ceil(np.maximum(np.maximum(a, b), c)).astype(int)
        x0, y0, x1, y1 = max(x0, 0), max(y0, 0), min(x1, size - 1), min(y1, size - 1)
        den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
        if abs(den) < 1e-9 or x1 < x0 or y1 < y0:
            continue
        gx, gy = np.meshgrid(np.arange(x0, x1 + 1), np.arange(y0, y1 + 1))
        l0 = ((b[1] - c[1]) * (gx - c[0]) + (c[0] - b[0]) * (gy - c[1])) / den
        l1 = ((c[1] - a[1]) * (gx - c[0]) + (a[0] - c[0]) * (gy - c[1])) / den
        l2 = 1 - l0 - l1
        m = (l0 >= -0.02) & (l1 >= -0.02) & (l2 >= -0.02)
        val = l0[m, None] * attrs[tri[0]] + l1[m, None] * attrs[tri[1]] + l2[m, None] * attrs[tri[2]]
        img[gy[m], gx[m]] = val
        hit[gy[m], gx[m]] = True
    # fill the gutters from the nearest painted texel
    from scipy.ndimage import distance_transform_edt
    _, (iy, ix) = distance_transform_edt(~hit, return_indices=True)
    return img[iy, ix]


def crease(x, z, x0, z0, x1, z1, width):
    """Soft line segment from (x0,z0) to (x1,z1), fading at both ends."""
    dx, dz = x1 - x0, z1 - z0
    t = np.clip(((x - x0) * dx + (z - z0) * dz) / (dx * dx + dz * dz), 0, 1)
    d = np.hypot(x - x0 - t * dx, z - z0 - t * dz)
    return np.exp(-(d / width) ** 2) * sm(0, 0.25, t) * (1 - sm(0.6, 1.0, t))


def lines_of(P):
    """Wrinkle strength (0..1) at each point."""
    x, y, z = P.T
    ax = np.abs(x)
    front = sm(-0.025, -0.060, y)
    wav = 0.0016 * vnoise(P, 0.012, 9)
    out = np.zeros(len(x))
    # beside the eyes
    for z0, z1, k in ((1.7478, 1.7520, 1.0), (1.7452, 1.7448, 0.85), (1.7428, 1.7378, 0.7)):
        out = np.maximum(out, k * crease(ax, z + wav * 0.4, 0.0435, z0, 0.0560, z1, 0.00055))
    out = np.maximum(out, 0.45 * crease(ax, z, 0.0175, 1.7385, 0.0400, 1.7372, 0.0008))
    # forehead
    for zc, k in ((1.7750, 0.65), (1.7855, 0.85), (1.7945, 0.45)):
        out = np.maximum(out, k * ga(z + wav + 3.0 * x * x, zc, 0.00085) * (1 - sm(0.022, 0.045, ax + wav * 3)))
    # between nose and mouth, and the two frown lines
    out = np.maximum(out, 0.6 * crease(ax, z, 0.0165, 1.7055, 0.0320, 1.6770, 0.0012))
    out = np.maximum(out, 0.5 * crease(ax, z, 0.0060, 1.7575, 0.0085, 1.7690, 0.0007))
    return out * front


def build_skin(P, N, F):
    vmap, uv, fi = cylinder_uv(P, F)
    a = np.concatenate([P[vmap], N[vmap]], 1)
    rad = np.hypot(P[vmap][:, 0], P[vmap][:, 1] - 0.012)
    order = np.argsort(rad[fi].mean(1))
    span = np.ptp(uv[fi][:, :, 0], axis=1)
    order = order[span[order] < 0.2]
    img = rasterize(uv.astype(np.float64), fi[order], a, 1024)
    Q = img[..., :3].reshape(-1, 3)
    x, y, z = Q.T
    ax = np.abs(x)
    front = sm(-0.030, -0.065, y)

    def mix(col, target, w):
        return col + (np.array(target, float) / 255 - col) * np.clip(w, 0, 1)[:, None]

    col = np.tile(np.array([163, 117, 93]) / 255, (len(Q), 1))
    big, mid, fine = vnoise(Q, 0.017, 1), vnoise(Q, 0.0055, 2), vnoise(Q, 0.0014, 6)
    col *= 1 + (0.035 * big + 0.028 * mid + 0.030 * fine)[:, None]
    col[:, 0] *= 1 + 0.022 * vnoise(Q, 0.007, 7)
    col = mix(col, (170, 130, 98), 0.30 * sm(1.766, 1.790, z))                        # forehead, sallower
    col = mix(col, (160, 88, 74), (0.24 + 0.12 * mid) * ga(ax, 0.038, 0.015) * ga(z, 1.713, 0.014) * front)
    nose = ga(x, 0, 0.012) * ga(z, 1.709, 0.011) * sm(-0.075, -0.095, y)
    col = mix(col, (160, 90, 78), 0.30 * nose)
    col = mix(col, (120, 84, 84), 0.50 * ga(ax, 0.026, 0.012) * ga(z, 1.7365, 0.0045) * front)   # tired
    col = mix(col, (136, 90, 80), 0.35 * ga(ax, EYE_X, 0.016) * ga(z, 1.7530, 0.0035) * front)   # lids
    col = mix(col, (164, 88, 74), 0.35 * sm(0.062, 0.072, ax) * ga(z, 1.728, 0.030))              # ears
    col = mix(col, (128, 96, 86), 0.14 * sm(1.705, 1.690, z) * sm(1.615, 1.635, z) * front)      # shaved
    # lips
    w = np.clip(1 - (x / 0.0232) ** 2, 0, 1)
    cup = 1 - 0.20 * ga(x, 0, 0.0028) + 0.10 * ga(ax, 0.0055, 0.003)
    up = sm(-0.0007, 0.0007, 1.6732 + 0.0082 * w * cup - z) * sm(-0.0007, 0.0007, z - 1.6726)
    lo = sm(-0.0009, 0.0009, z - (1.6732 - 0.0112 * w)) * sm(-0.0007, 0.0007, 1.6736 - z)
    lips = np.maximum(up, lo) * sm(-0.060, -0.072, y) * (ax < 0.0235)
    col = mix(col, (146, 86, 76), 0.72 * lips)
    col = mix(col, (116, 62, 58), 0.45 * up * lips)
    # moles / age spots
    spots = sm(0.66, 0.88, vnoise(Q, 0.0021, 12)) * front
    col = mix(col, (122, 78, 58), 0.20 * spots)
    # shadow under the goatee
    bd = beard_density(x, z) * front * sm(-0.060, -0.075, y)
    col = mix(col, (66, 46, 37), 0.50 * bd * (0.75 + 0.25 * fine))
    # scalp under the hair, with stubble dots along the edge and short sides
    edge = z - hairline(Q)
    scalp = sm(-0.002, 0.007, edge) * ~is_ear(Q)
    col = mix(col, (50, 36, 29), 0.88 * scalp)
    stub = sm(0.25, 0.65, vnoise(Q, 0.00095, 15)) * sm(-0.008, 0.000, edge) * (1 - scalp) * ~is_ear(Q)
    col = mix(col, (62, 44, 35), 0.65 * stub)
    lines = lines_of(Q)
    col = mix(col, (100, 62, 50), 0.32 * lines)
    lash = ga(ax, EYE_X, 0.0145) * ga(z, EYE_Z + 0.0012, 0.0026) * front
    col = mix(col, (100, 64, 56), 0.35 * lash)
    col = np.clip(col, 0, 1)
    col += 0.13 * ((col @ np.array([0.30, 0.59, 0.11]))[:, None] - col)      # less orange
    col = col ** 1.40                                               # the renderer reads this nearly linear
    Image.fromarray((np.clip(col, 0, 1).reshape(1024, 1024, 3) * 255 + 0.5).astype(np.uint8)).save(OUT / "tony_skin_col.png")

    # height in metres -> tangent-space normal map
    pores = sm(0.20, 0.75, vnoise(Q, 0.00085, 21))
    hgt = -0.000135 * pores * (1 - 0.8 * lips) * (0.65 + 0.7 * ga(z, 1.712, 0.022))
    hgt += 0.000050 * vnoise(Q, 0.0024, 22) + 0.000022 * vnoise(Q, 0.0007, 23)
    hgt -= 0.00032 * lines
    hgt *= sm(1.598, 1.640, z)
    hgt += 0.000060 * lips * np.sin(x * 2300 + 3 * vnoise(Q, 0.004, 24))
    H = hgt.reshape(1024, 1024)
    pos = img[..., :3]
    du = np.linalg.norm(np.gradient(pos, axis=1), axis=2)
    dv = np.linalg.norm(np.gradient(pos, axis=0), axis=2)
    du, dv = np.clip(du, 0.00012, 0.002), np.clip(dv, 0.00012, 0.002)
    nx = -np.gradient(H, axis=1) / du
    ny = np.gradient(H, axis=0) / dv
    n = unit(np.stack([nx, ny, np.ones_like(nx)], 2))
    Image.fromarray(((n * 0.5 + 0.5) * 255 + 0.5).astype(np.uint8)).save(OUT / "tony_skin_nrm.png")

    # occlusion / roughness / metallic: forehead and nose shine, unevenly
    r = 0.66 + 0.07 * vnoise(Q, 0.009, 31) + 0.05 * fine
    r -= 0.22 * ga(x, 0, 0.034) * ga(z, 1.787, 0.018) * front
    r -= 0.16 * ga(x, 0, 0.009) * ga(z, 1.718, 0.022) * sm(-0.075, -0.095, y)
    r -= 0.08 * ga(ax, 0.040, 0.012) * ga(z, 1.722, 0.010) * front
    r -= 0.11 * lips
    r = np.where(scalp > 0.5, 0.8, r)
    orm = np.stack([np.ones_like(r), np.clip(r, 0.3, 0.9), np.zeros_like(r)], 1).reshape(1024, 1024, 3)
    Image.fromarray((orm * 255 + 0.5).astype(np.uint8)).resize((512, 512), Image.Resampling.LANCZOS).save(OUT / "tony_skin_orm.png")
    return vmap, uv, fi


def lid_margins(P, data):
    """Upper and lower lid edges, one vertex per step across each eye."""
    names = [str(n) for n in data["shape_names"]]
    out = {}
    for name, s in (("l", 1.0), ("r", -1.0)):
        dz = np.minimum(data["face_deltas"][names.index("blink_l")][:, 2], data["face_deltas"][names.index("blink_r")][:, 2])
        up, low = [], []
        for off in np.linspace(-0.0118, 0.0118, 15):
            near = (np.abs(P[:, 0] - s * EYE_X - off) < 0.0011) & (P[:, 1] < -0.070) & (np.abs(P[:, 2] - EYE_Z) < 0.010)
            u = np.flatnonzero(near & (dz < -0.0025))
            if not len(u):
                continue
            i = u[np.argmin(P[u, 2])]
            up.append(i)
            l = np.flatnonzero(near & (dz > -0.0005) & (P[:, 2] < P[i, 2] - 0.0008) & (P[:, 1] < -0.080))
            if len(l):
                low.append(l[np.argmax(P[l, 2])])
        out[f"lid_up_{name}"] = np.array(up, np.int32)
        out[f"lid_low_{name}"] = np.array(low, np.int32)
    return out


def build_iris():
    src = np.load(SRC / "tony_eyes.npz", allow_pickle=False)
    out = {k: src[k] for k in src.files}
    for side in ("eye_l", "eye_r"):
        p = src[f"{side}_pos"].astype(np.float64)
        front = p[p[:, 1] < p[:, 1].min() + 0.0005].mean(0)
        r = np.hypot(p[:, 0] - front[0], p[:, 2] - front[2])
        ang = np.arctan2(p[:, 2] - front[2], p[:, 0] - front[0])
        fr = p[:, 1] < p[:, 1].mean()
        col = np.tile(np.array([0.46, 0.38, 0.34]), (len(p), 1))
        col *= (1 - 0.35 * sm(0.007, 0.013, r))[:, None]
        streak = 1 + 0.28 * np.sin(ang * 23 + r * 2500) + 0.18 * np.sin(ang * 41)
        iris = np.array([0.075, 0.030, 0.010]) * streak[:, None] * (1.35 - 0.75 * sm(0.0022, 0.0055, r))[:, None]
        iris *= 1 - 0.80 * sm(0.0048, 0.0060, r)[:, None]
        w = (1 - sm(0.0060, 0.0067, r))[:, None] * fr[:, None]
        col = col * (1 - w) + iris * w
        col[(r < 0.0023) & fr] = 0.002
        out[f"{side}_col"] = np.clip(col, 0.002, 1).astype(np.float32)
        out[f"{side}_front"] = front.astype(np.float32)
    np.savez(OUT / "tony_iris.npz", **out)


def build():
    OUT.mkdir(parents=True, exist_ok=True)
    data = np.load(SRC / "face_shapes.npz", allow_pickle=False)
    F = data["face_idx"].reshape(-1, 3).astype(np.int64)
    P = warp(np.load(SRC / "face_tony_pos.npy"))
    N = vertex_normals(P, F)
    vmap, uv, fi = build_skin(P, N, F)
    np.savez_compressed(OUT / "tony_base.npz", pos=P.astype(np.float32), vmap=vmap, uv=uv, idx=fi, **lid_margins(P, data))
    build_hair(P, N, F)
    front = Front(P, N, F, np.random.default_rng(3))
    bound = {}
    for name, ((pos, nrm, idx, col), M) in (("brow", build_brows(front)), ("beard", build_beard(front))):
        tri, bary, lp, ln = bind(P, F, pos, nrm, M)
        bound.update({f"{name}_tri": tri, f"{name}_bary": bary, f"{name}_local_pos": lp,
                      f"{name}_local_nrm": ln, f"{name}_col": col, f"{name}_idx": idx})
        print(name, "strands", M)
    np.savez_compressed(OUT / "tony_bound.npz", **bound)
    build_iris()


def ensure():
    if not all((OUT / f).exists() for f in FILES):
        build()


if __name__ == "__main__":
    build()
