#!/usr/bin/env python3
"""Render one interleaved shard of frames for a hybrid Sculta+storm shot (stdlib only)."""

import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

SHOT_RE = re.compile(r"^[a-z0-9_-]+$")
MIN_PNG_BYTES = 1024


def die(msg: str) -> None:
    print(f"ERROR: {msg}", file=sys.stderr, flush=True)
    sys.exit(1)


def parse_int(name: str, raw: str) -> int:
    try:
        return int(raw)
    except ValueError:
        die(f"{name} must be an integer, got {raw!r}")
        raise AssertionError


def tail_lines(text: str, count: int = 30) -> str:
    lines = text.splitlines()
    return "\n".join(lines[-count:])


def resolve_bin(env_name: str, default_name: str) -> str:
    raw = os.environ.get(env_name, default_name)
    if os.sep in raw or (os.altsep and os.altsep in raw):
        return str(Path(raw).resolve())
    return raw


def run_step(
    label: str,
    cmd: list[str],
    cwd: Path,
    stdout_path: Path | None = None,
    check_file: Path | None = None,
    expected_bytes: int | None = None,
    min_bytes: int | None = None,
) -> float:
    last_output = ""
    for attempt in range(1, 3):
        if check_file is not None and check_file.exists():
            check_file.unlink()
        if stdout_path is not None and stdout_path.exists():
            stdout_path.unlink()

        t0 = time.monotonic()
        if stdout_path is not None:
            with open(stdout_path, "wb") as out_fp:
                proc = subprocess.run(
                    cmd,
                    cwd=str(cwd),
                    stdout=out_fp,
                    stderr=subprocess.PIPE,
                    text=False,
                )
            err_text = (proc.stderr or b"").decode("utf-8", errors="replace")
        else:
            proc = subprocess.run(
                cmd,
                cwd=str(cwd),
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
            )
            err_text = proc.stdout or ""
        elapsed = time.monotonic() - t0
        last_output = err_text

        ok = proc.returncode == 0
        target = check_file if check_file is not None else stdout_path
        if ok and target is not None:
            if not target.is_file():
                ok = False
                last_output += f"\nERROR: missing output file: {target}"
            else:
                size = target.stat().st_size
                if expected_bytes is not None and size != expected_bytes:
                    ok = False
                    last_output += (
                        f"\nERROR: unexpected size for {target}: "
                        f"got {size}, expected {expected_bytes}"
                    )
                elif min_bytes is not None and size <= min_bytes:
                    ok = False
                    last_output += (
                        f"\nERROR: output too small ({size} bytes): {target}"
                    )

        if ok:
            return elapsed

        if attempt == 1:
            print(
                f"{label} attempt 1 failed (exit={proc.returncode}), retrying...",
                file=sys.stderr,
                flush=True,
            )

    print(
        f"{label} failed after 2 attempts. Last 30 lines of output:\n"
        f"{tail_lines(last_output, 30)}",
        file=sys.stderr,
        flush=True,
    )
    sys.exit(1)


def render_sculta_layer(
    sculta_bin: str,
    work_dir: Path,
    layer_dir: Path,
    layer: str,
    frame: int,
    width: int,
    height: int,
) -> tuple[float, Path]:
    out_prefix = layer_dir / f"f_{layer}_{frame:04d}.png"
    expected_png = layer_dir / f"f_{layer}_{frame:04d}_{frame:04d}.png"
    cmd = [
        sculta_bin,
        "render",
        "--scene",
        "--lit",
        "--no-strict",
        "--width",
        str(width),
        "--height",
        str(height),
        "--engine",
        "raster",
        "--aa",
        "2",
        "--transparent",
        "--frames",
        f"{frame}..{frame}",
        "--fps",
        "24",
        "--out",
        str(out_prefix),
        f"layer_{layer}.sculta",
    ]
    elapsed = run_step(
        label=f"frame {frame} layer {layer}",
        cmd=cmd,
        cwd=work_dir,
        check_file=expected_png,
        min_bytes=MIN_PNG_BYTES,
    )
    return elapsed, expected_png


def main(argv: list[str]) -> int:
    if len(argv) != 8:
        die("usage: hybrid_shard.py SHARD TOTAL SHOT START END WIDTH HEIGHT")

    shard = parse_int("SHARD", argv[1])
    total = parse_int("TOTAL", argv[2])
    shot = argv[3]
    start = parse_int("START", argv[4])
    end = parse_int("END", argv[5])
    width = parse_int("WIDTH", argv[6])
    height = parse_int("HEIGHT", argv[7])

    if not SHOT_RE.fullmatch(shot):
        die(f"SHOT must match ^[a-z0-9_-]+$, got {shot!r}")
    if total <= 0:
        die(f"TOTAL must be > 0, got {total}")
    if shard < 0 or shard >= total:
        die(f"SHARD must satisfy 0 <= SHARD < TOTAL, got shard={shard}, total={total}")
    if width <= 0 or height <= 0:
        die(f"WIDTH and HEIGHT must be > 0, got {width}x{height}")

    frames = [f for f in range(start, end) if (f - start) % total == shard]
    if not frames:
        return 0

    root = Path.cwd()
    hybrid_dir = root / "hybrid"
    scene_file = root / "shots" / shot / "scene.sculta"
    if not scene_file.is_file():
        die(f"scene file not found: {scene_file}")

    sculta_bin = resolve_bin("SCULTA", "sculta")
    storm_bin = resolve_bin("STORM", "storm")
    export_cam_py = hybrid_dir / "export_camera.py"
    prepare_py = hybrid_dir / "prepare_sculta_layers.py"
    comp_py = hybrid_dir / "comp_frame.py"

    for p in (export_cam_py, prepare_py, comp_py):
        if not p.is_file():
            die(f"required script not found: {p}")

    frames_dir = (root / "out" / "frames").resolve()
    work_dir = (root / "out" / f"_work_{shard}").resolve()
    tmp_dir = work_dir / "_tmp"
    frames_dir.mkdir(parents=True, exist_ok=True)
    work_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir.mkdir(parents=True, exist_ok=True)

    cam_txt = work_dir / "camera.txt"
    flash_json = work_dir / "flash.json"

    try:
        # Step 1: export camera.json / camera.txt once per shard
        run_step(
            label="export_camera",
            cmd=[sys.executable, str(export_cam_py), str(scene_file), str(work_dir)],
            cwd=root,
            check_file=cam_txt,
            min_bytes=10,
        )
        # Step 3: prepare layer_a/b/c.sculta once per shard
        run_step(
            label="prepare_sculta_layers",
            cmd=[sys.executable, str(prepare_py), str(scene_file), str(work_dir)],
            cwd=root,
            check_file=work_dir / "layer_a.sculta",
            min_bytes=10,
        )

        for frame in frames:
            back_raw = tmp_dir / f"back_{frame:04d}.rgb"
            fx_raw = tmp_dir / f"fx_{frame:04d}.rgba"
            out_png = frames_dir / f"frame_{frame:04d}.png"
            layer_files = [back_raw, fx_raw]
            try:
                t_back = run_step(
                    label=f"frame {frame} storm back",
                    cmd=[
                        storm_bin,
                        str(frame),
                        str(frame),
                        str(width),
                        str(height),
                        "back",
                        str(cam_txt),
                        str(flash_json),
                    ],
                    cwd=work_dir,
                    stdout_path=back_raw,
                    expected_bytes=width * height * 3,
                )
                t_fx = run_step(
                    label=f"frame {frame} storm fx",
                    cmd=[
                        storm_bin,
                        str(frame),
                        str(frame),
                        str(width),
                        str(height),
                        "fx",
                        str(cam_txt),
                        str(flash_json),
                    ],
                    cwd=work_dir,
                    stdout_path=fx_raw,
                    expected_bytes=width * height * 4,
                )
                t_storm = t_back + t_fx

                t_a, a_png = render_sculta_layer(
                    sculta_bin, work_dir, tmp_dir, "a", frame, width, height
                )
                layer_files.append(a_png)
                t_b, b_png = render_sculta_layer(
                    sculta_bin, work_dir, tmp_dir, "b", frame, width, height
                )
                layer_files.append(b_png)
                t_c, c_png = render_sculta_layer(
                    sculta_bin, work_dir, tmp_dir, "c", frame, width, height
                )
                layer_files.append(c_png)

                t_comp = run_step(
                    label=f"frame {frame} comp",
                    cmd=[
                        sys.executable,
                        str(comp_py),
                        str(frame),
                        str(width),
                        str(height),
                        str(back_raw),
                        str(fx_raw),
                        str(a_png),
                        str(b_png),
                        str(c_png),
                        str(flash_json),
                        str(out_png),
                    ],
                    cwd=root,
                    check_file=out_png,
                    min_bytes=MIN_PNG_BYTES,
                )
                print(
                    f"frame {frame} storm {t_storm:.2f} a {t_a:.2f} "
                    f"b {t_b:.2f} c {t_c:.2f} comp {t_comp:.2f}",
                    flush=True,
                )
            finally:
                for p in layer_files:
                    if p.exists():
                        p.unlink()
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
