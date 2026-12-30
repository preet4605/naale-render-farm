#!/usr/bin/env python3
"""Run ep02fx (straight RGBA) and storm (RGB back / premultiplied RGBA fx) binaries."""
from __future__ import annotations

import os
import subprocess
import tempfile
from pathlib import Path
from typing import Any

import numpy as np

from shotlib import PROJECT_ROOT, ShotError, as_time, frame_tag, whole_frame

_TMP = Path(tempfile.gettempdir())
_EXE = ".exe" if os.name == "nt" else ""
DEFAULT_EP02FX = _TMP / "ep05fx-target" / "release" / f"ep02fx{_EXE}"
DEFAULT_STORM = _TMP / "ep05storm-target" / "release" / f"storm{_EXE}"
EP02FX_SRC = PROJECT_ROOT / "ep05" / "fx" / "Cargo.toml"
STORM_SRC = PROJECT_ROOT / "ep05" / "pipeline" / "storm" / "Cargo.toml"

_BUILT_EP02FX: Path | None = None
_BUILT_STORM: Path | None = None


def srgb_to_lin(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.04045, x / 12.92, np.power((x + 0.055) / 1.055, 2.4))


def _cargo_env(target_dir: str) -> dict[str, str]:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = target_dir
    if "RUSTUP_HOME" not in env and Path("/root/.rustup").is_dir():
        env["RUSTUP_HOME"] = "/root/.rustup"
    if "CARGO_HOME" not in env and Path("/root/.cargo").is_dir():
        env["CARGO_HOME"] = "/root/.cargo"
    return env


def ensure_ep02fx() -> Path:
    global _BUILT_EP02FX
    env_bin = os.environ.get("EP02FX")
    if env_bin:
        bin_path = Path(env_bin)
        if not (bin_path.is_file() and os.access(bin_path, os.X_OK)):
            raise ShotError(f"EP02FX binary missing or not executable: {bin_path}")
        return bin_path
    if _BUILT_EP02FX is not None and _BUILT_EP02FX.is_file():
        return _BUILT_EP02FX
    if not EP02FX_SRC.is_file():
        raise ShotError(f"ep02fx source not found ({EP02FX_SRC})")
    env = _cargo_env(str(_TMP / "ep05fx-target"))
    res = subprocess.run(
        ["cargo", "build", "--release", "--offline", "--locked", "--manifest-path", str(EP02FX_SRC)],
        env=env,
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise ShotError(f"failed to build ep02fx:\n{res.stderr[-1200:]}")
    if not DEFAULT_EP02FX.is_file():
        raise ShotError(f"ep02fx build succeeded but binary missing at {DEFAULT_EP02FX}")
    _BUILT_EP02FX = DEFAULT_EP02FX
    return _BUILT_EP02FX


def ensure_storm() -> Path:
    global _BUILT_STORM
    env_bin = os.environ.get("STORM")
    if env_bin:
        bin_path = Path(env_bin)
        if not (bin_path.is_file() and os.access(bin_path, os.X_OK)):
            raise ShotError(f"STORM binary missing or not executable: {bin_path}")
        return bin_path
    if _BUILT_STORM is not None and _BUILT_STORM.is_file():
        return _BUILT_STORM
    if not STORM_SRC.is_file():
        raise ShotError(f"storm source not found ({STORM_SRC})")
    env = _cargo_env(str(_TMP / "ep05storm-target"))
    res = subprocess.run(
        ["cargo", "build", "--release", "--offline", "--locked", "--manifest-path", str(STORM_SRC)],
        env=env,
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise ShotError(f"failed to build storm:\n{res.stderr[-1200:]}")
    if not DEFAULT_STORM.is_file():
        raise ShotError(f"storm build succeeded but binary missing at {DEFAULT_STORM}")
    _BUILT_STORM = DEFAULT_STORM
    return _BUILT_STORM


def write_camera_row(path: Path, cam: dict[str, Any]) -> None:
    eye = cam["eye"]
    tgt = cam["target"]
    line = (
        f"{whole_frame(cam['frame'])} "
        f"{eye[0]:.7f} {eye[1]:.7f} {eye[2]:.7f} "
        f"{tgt[0]:.7f} {tgt[1]:.7f} {tgt[2]:.7f} "
        f"{float(cam['fov']):.6f} {float(cam['roll']):.6f}\n"
    )
    path.write_text(line, encoding="utf-8")


def render_fx_frame(
    effect: str,
    frame: int | float,
    w: int,
    h: int,
    cam: dict[str, Any],
    params_path: Path,
    work_dir: Path,
) -> tuple[np.ndarray, np.ndarray, bool]:
    """Render one ep02fx frame. Returns (rgb_lin (H,W,3), alpha (H,W,1), is_premul=False)."""
    if not params_path.is_file():
        raise ShotError(f"missing fx params file: {params_path}")
    bin_path = ensure_ep02fx()
    t = as_time(frame)
    tag = frame_tag(t)
    cam_path = work_dir / f"cam_f{tag}.txt"
    write_camera_row(cam_path, cam)

    # Single-row camera.txt guarantees ep02fx uses this exact camera row for time `t`
    res = subprocess.run(
        [str(bin_path), effect, str(t), str(t), str(w), str(h), str(cam_path), str(params_path)],
        capture_output=True,
    )
    if res.returncode != 0:
        err = res.stderr.decode("utf-8", errors="replace").strip()
        raise ShotError(f"ep02fx '{effect}' failed on frame {t} (rc={res.returncode}): {err}")
    expected = w * h * 4
    if len(res.stdout) != expected:
        raise ShotError(
            f"ep02fx '{effect}' returned {len(res.stdout)} bytes, expected {expected} ({w}x{h}x4)"
        )
    raw = np.frombuffer(res.stdout, dtype=np.uint8).reshape((h, w, 4))
    rgb_lin = srgb_to_lin(raw[:, :, :3].astype(np.float32) / 255.0)
    alpha = (raw[:, :, 3:4].astype(np.float32)) / 255.0
    return rgb_lin, alpha, False


def render_storm_frame(
    layer: str,
    frame: int | float,
    w: int,
    h: int,
    cam: dict[str, Any],
    work_dir: Path,
) -> tuple[np.ndarray, np.ndarray, bool]:
    """Render one storm frame. 'back' is opaque RGB24; 'fx' is premultiplied RGBA32."""
    bin_path = ensure_storm()
    t = as_time(frame)
    tag = frame_tag(t)
    cam_path = work_dir / f"cam_f{tag}.txt"
    flash_path = work_dir / f"flash_f{tag}.json"
    write_camera_row(cam_path, cam)

    res = subprocess.run(
        [
            str(bin_path),
            str(t),
            str(t),
            str(w),
            str(h),
            layer,
            str(cam_path),
            str(flash_path),
        ],
        capture_output=True,
    )
    if res.returncode != 0:
        err = res.stderr.decode("utf-8", errors="replace").strip()
        raise ShotError(f"storm '{layer}' failed on frame {t} (rc={res.returncode}): {err}")
    if layer == "back":
        expected = w * h * 3
        if len(res.stdout) != expected:
            raise ShotError(
                f"storm 'back' returned {len(res.stdout)} bytes, expected {expected} ({w}x{h}x3)"
            )
        raw = np.frombuffer(res.stdout, dtype=np.uint8).reshape((h, w, 3))
        rgb_lin = srgb_to_lin(raw.astype(np.float32) / 255.0)
        alpha = np.ones((h, w, 1), dtype=np.float32)
        return rgb_lin, alpha, False
    else:
        expected = w * h * 4
        if len(res.stdout) != expected:
            raise ShotError(
                f"storm 'fx' returned {len(res.stdout)} bytes, expected {expected} ({w}x{h}x4)"
            )
        raw = np.frombuffer(res.stdout, dtype=np.uint8).reshape((h, w, 4))
        rgb_lin = srgb_to_lin(raw[:, :, :3].astype(np.float32) / 255.0)
        alpha = (raw[:, :, 3:4].astype(np.float32)) / 255.0
        # storm fx layer is PREMULTIPLIED
        return rgb_lin, alpha, True
