"""Shared neck-to-chest/head skin blending helper for male characters (Steve, Reed, ...).

All rotations use Sculta's verified ZYX Euler order: R = Rz(rz) @ Ry(ry) @ Rx(rx).
Works in body space (GLB position + move offset) and returns pre-deformed GLB
positions so that Sculta's skin(bones=["*_b_head"], max_influences=1) produces
the smoothly blended pose:
    chest (fixed, z <= ~1.53) -> neck (T_neck) -> head (M = T_neck o T_head).
"""
from __future__ import annotations

import math
import numpy as np


def euler_zyx_mat(rot_deg) -> np.ndarray:
    """Return 3x3 rotation matrix Rz(rz) @ Ry(ry) @ Rx(rx) for degrees (rx, ry, rz)."""
    rx, ry, rz = (math.radians(float(a)) for a in rot_deg)
    cx, sx = math.cos(rx), math.sin(rx)
    cy, sy = math.cos(ry), math.sin(ry)
    cz, sz = math.cos(rz), math.sin(rz)
    Rx = np.array([[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]], dtype=np.float64)
    Ry = np.array([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]], dtype=np.float64)
    Rz = np.array([[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]], dtype=np.float64)
    return Rz @ Ry @ Rx


def _smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - edge0) / max(edge1 - edge0, 1e-8), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def make_weights(
    pos: np.ndarray,
    faces: np.ndarray,
    offset=(0.0, -0.006, -0.040),
    z_chest: float = 1.53,
    z_neck: float = 1.575,
    z_head: float = 1.625,
    jaw_delta: np.ndarray | None = None,
    smooth_iters: int = 3,
) -> np.ndarray:
    """Compute per-vertex (w_chest, w_neck, w_head) weights summing to 1.0.

    - z <= z_chest: 100% chest (fixed to collar)
    - z around z_neck: mostly neck
    - z >= z_head: 100% head
    - chin / jaw / beard / ears mask (from jaw_open delta + front/side y limit)
      is locked to 100% head and smoothed gently over mesh neighbors.
    """
    p = np.asarray(pos, dtype=np.float64) + np.asarray(offset, dtype=np.float64)
    z = p[:, 2]
    y = p[:, 1]
    x = p[:, 0]

    # Smooth height ramps: chest -> neck -> head
    u_neck = _smoothstep(z_chest, z_neck, z)
    u_head = _smoothstep(z_neck, z_head, z)

    w_chest = 1.0 - u_neck
    w_neck = u_neck * (1.0 - u_head)
    w_head = u_head

    # Mask for chin / jaw / beard / ears -> 100% head
    head_mask = np.zeros(len(p), dtype=np.float64)
    if jaw_delta is not None:
        jmag = np.linalg.norm(np.asarray(jaw_delta, dtype=np.float64), axis=1)
        head_mask = np.maximum(head_mask, (jmag > 0.002).astype(np.float64))
    # Front chin/jaw region and ears stay rigid with the head
    front_jaw = (y < -0.068) & (z > 1.585)
    head_mask = np.maximum(head_mask, front_jaw.astype(np.float64))
    ears = (np.abs(x) > 0.065) & (z > 1.62)
    head_mask = np.maximum(head_mask, ears.astype(np.float64))

    # Smooth the mask over mesh edges
    if smooth_iters > 0 and len(faces) > 0:
        f = np.asarray(faces, dtype=np.int32)
        n = len(p)
        deg = np.zeros(n, dtype=np.float64)
        for a, b in ((0, 1), (1, 2), (2, 0)):
            np.add.at(deg, f[:, a], 1.0)
            np.add.at(deg, f[:, b], 1.0)
        deg = np.maximum(deg, 1.0)
        for _ in range(smooth_iters):
            acc = np.zeros(n, dtype=np.float64)
            for a, b in ((0, 1), (1, 2), (2, 0)):
                np.add.at(acc, f[:, a], head_mask[f[:, b]])
                np.add.at(acc, f[:, b], head_mask[f[:, a]])
            # Preserve hard 1.0 inside the original jaw/chin mask
            head_mask = np.maximum(head_mask * 0.5 + (acc / deg) * 0.5, head_mask)

    head_mask = np.clip(head_mask, 0.0, 1.0)
    # Apply head_mask so masked vertices are 100% head
    w_chest = w_chest * (1.0 - head_mask)
    w_neck = w_neck * (1.0 - head_mask)
    w_head = w_head * (1.0 - head_mask) + head_mask

    total = np.maximum(w_chest + w_neck + w_head, 1e-12)
    w = np.stack([w_chest / total, w_neck / total, w_head / total], axis=1)
    return w.astype(np.float32)


def bend(
    pos: np.ndarray,
    neck_rot,
    head_rot,
    neck_at,
    head_at,
    offset,
    head_weight: np.ndarray,
) -> np.ndarray:
    """Pre-bend face vertices in GLB space so Sculta's head bone skinning yields a smooth neck.

    If both neck_rot and head_rot are zero, returns `pos` unchanged (bit-exact).
    """
    nr = np.asarray(neck_rot, dtype=np.float64)
    hr = np.asarray(head_rot, dtype=np.float64)
    if np.all(np.abs(nr) < 1e-9) and np.all(np.abs(hr) < 1e-9):
        return np.asarray(pos, dtype=np.float32)

    off = np.asarray(offset, dtype=np.float64)
    n_at = np.asarray(neck_at, dtype=np.float64)
    h_at = np.asarray(head_at, dtype=np.float64)
    p = np.asarray(pos, dtype=np.float64) + off

    Rn = euler_zyx_mat(nr)
    Rh = euler_zyx_mat(hr)

    # T_neck(p) = Rn @ (p - neck_at) + neck_at
    p_neck = (p - n_at) @ Rn.T + n_at
    # M(p) = T_neck(Rh @ (p - head_at) + head_at)
    p_local_head = (p - h_at) @ Rh.T + h_at
    p_head = (p_local_head - n_at) @ Rn.T + n_at

    # Weights: accept either (N, 3) = [w_chest, w_neck, w_head] or (N,) = w_head
    w = np.asarray(head_weight, dtype=np.float64)
    if w.ndim == 2 and w.shape[1] == 3:
        wc, wn, wh = w[:, 0:1], w[:, 1:2], w[:, 2:3]
    else:
        wh = w.reshape(-1, 1)
        wc = 1.0 - wh
        wn = np.zeros_like(wh)

    target = wc * p + wn * p_neck + wh * p_head

    # Apply inverse(M) to target so Sculta's M restores target
    # M^-1(q) = Rh^T @ (Rn^T @ (q - neck_at) + neck_at - head_at) + head_at
    q1 = (target - n_at) @ Rn + n_at
    q2 = (q1 - h_at) @ Rh + h_at

    return (q2 - off).astype(np.float32)
