#!/usr/bin/env python3
"""Unit tests for the Episode 2 shot pipeline."""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

PIPELINE_DIR = Path(__file__).resolve().parent
PROJECT_ROOT = PIPELINE_DIR.parents[1]
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

from composite import composite_frame, premul_to_straight, straight_to_premul
from shard import assign_shard
from shotlib import (
    ShotError,
    camera_at,
    fov_from_lens,
    load_shot,
    load_shotlist,
    validate_shot,
)


def _dummy_shot(camera_keys, layers=None, shake=None):
    return validate_shot(
        {
            "shot": 999,
            "sets": ["ep02/assets/kitchen/kitchen.sculta"],
            "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
            "camera": camera_keys,
            "shake": shake or {"amp": 0.0, "freq": 7.0},
            "layers": layers or [{"sculta": "main"}],
        },
        PROJECT_ROOT,
        check_files=False,
    )


class TestShotPipeline(unittest.TestCase):
    def test_camera_interpolation_hits_every_key_exact(self):
        keys = [
            {"f": 10, "eye": [0.0, -2.0, 1.5], "target": [0.0, 5.0, 1.0], "fov": 60.0, "roll": 0.0, "ease": "linear"},
            {"f": 30, "eye": [2.0, 4.0, 2.5], "target": [-1.0, 12.0, 0.5], "fov": 45.0, "roll": 5.0, "ease": "smooth"},
            {"f": 55, "eye": [-1.0, 8.0, 3.0], "target": [0.0, 20.0, -2.0], "fov": 72.0, "roll": -3.0, "ease": "hold"},
            {"f": 80, "eye": [4.0, 10.0, 4.0], "target": [2.0, 25.0, 1.0], "fov": 50.0, "roll": 2.0, "ease": "linear"},
        ]
        shot = _dummy_shot(keys)
        for k in keys:
            c = camera_at(shot, k["f"], apply_shake=False)
            self.assertEqual(c["frame"], k["f"])
            for j in range(3):
                self.assertAlmostEqual(c["eye"][j], k["eye"][j], places=9)
                self.assertAlmostEqual(c["target"][j], k["target"][j], places=9)
            self.assertAlmostEqual(c["fov"], k["fov"], places=9)
            self.assertAlmostEqual(c["roll"], k["roll"], places=9)

        # Verify linear midpoint
        mid_lin = camera_at(shot, 20, apply_shake=False)
        self.assertAlmostEqual(mid_lin["eye"][0], 1.0, places=9)
        self.assertAlmostEqual(mid_lin["fov"], 52.5, places=9)

        # Verify hold segment stays on key 55 until 79, then snaps to key 80
        held = camera_at(shot, 79, apply_shake=False)
        self.assertAlmostEqual(held["eye"][0], -1.0, places=9)
        snapped = camera_at(shot, 80, apply_shake=False)
        self.assertAlmostEqual(snapped["eye"][0], 4.0, places=9)

    def test_fov_from_lens(self):
        # Wide 18mm should clamp near/at 84 deg, long lens should be smaller and clamped >= 12
        self.assertAlmostEqual(fov_from_lens(18), 84.0, places=6)
        self.assertLess(fov_from_lens(50), fov_from_lens(28))
        self.assertEqual(fov_from_lens(500), 12.0)

    def test_frame_alone_matches_frame_in_range(self):
        shot = load_shot(104)
        shot["shake"] = {"amp": 0.12, "freq": 6.5}
        target_f = 300

        # Simulate rendering alone vs inside a range
        cam_alone = camera_at(shot, target_f)
        layers_alone = list(shot["layers"])
        w, h = 54, 96
        base_rgb = np.full((h, w, 3), 0.25, dtype=np.float32)
        base_a = np.ones((h, w, 1), dtype=np.float32)
        out_alone = composite_frame(w, h, target_f, [], base_rgb, base_a, [], shot["grade"])

        cam_in_range = None
        layers_in_range = None
        out_in_range = None
        for f in range(295, 306):
            c = camera_at(shot, f)
            o = composite_frame(w, h, f, [], base_rgb, base_a, [], shot["grade"])
            if f == target_f:
                cam_in_range = c
                layers_in_range = list(shot["layers"])
                out_in_range = o

        self.assertEqual(cam_alone, cam_in_range)
        self.assertEqual(layers_alone, layers_in_range)
        self.assertTrue(np.array_equal(out_alone, out_in_range))

    def test_shotlist_covers_0_to_4295_exact(self):
        sl = load_shotlist()
        self.assertEqual(len(sl), 64, f"expected 64 shots, got {len(sl)}")
        cursor = 0
        for entry in sl:
            s, e = int(entry["start"]), int(entry["end"])
            self.assertEqual(s, cursor, f"gap/overlap at shot {entry['shot']}: start={s}, expected {cursor}")
            self.assertGreater(e, s, f"shot {entry['shot']} has empty range {s}..{e}")
            cursor = e
        self.assertEqual(cursor, 4295, f"expected end 4295, got {cursor}")

    def test_bad_inputs_exit_code_2(self):
        render_script = PIPELINE_DIR / "render_shot.py"
        with tempfile.TemporaryDirectory() as td:
            tdir = Path(td)
            # 1. Unknown layer name
            bad_layer = tdir / "bad_layer.json"
            bad_layer.write_text(json.dumps({
                "shot": 901,
                "sets": ["ep02/assets/kitchen/kitchen.sculta"],
                "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
                "camera": [{"f": 0, "eye": [0, -1, 1], "target": [0, 1, 1], "fov": 50}],
                "layers": [{"sculta": "main"}, {"fx": "unicorn_beam", "params": "x.txt", "place": "front"}],
            }))
            r1 = subprocess.run(
                [sys.executable, str(render_script), str(bad_layer), "0", "1", "64", "64", str(tdir / "o1")],
                capture_output=True, text=True,
            )
            self.assertEqual(r1.returncode, 2, r1.stderr)
            self.assertIn("unicorn_beam", r1.stderr)

            # 2. Missing file
            bad_file = tdir / "bad_file.json"
            bad_file.write_text(json.dumps({
                "shot": 902,
                "sets": ["ep02/assets/kitchen/does_not_exist.sculta"],
                "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
                "camera": [{"f": 0, "eye": [0, -1, 1], "target": [0, 1, 1], "fov": 50}],
                "layers": [{"sculta": "main"}],
            }))
            r2 = subprocess.run(
                [sys.executable, str(render_script), str(bad_file), "0", "1", "64", "64", str(tdir / "o2")],
                capture_output=True, text=True,
            )
            self.assertEqual(r2.returncode, 2, r2.stderr)
            self.assertIn("missing", r2.stderr.lower())

            # 3. Missing camera key
            bad_cam = tdir / "bad_cam.json"
            bad_cam.write_text(json.dumps({
                "shot": 903,
                "sets": ["ep02/assets/kitchen/kitchen.sculta"],
                "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
                "camera": [],
                "layers": [{"sculta": "main"}],
            }))
            r3 = subprocess.run(
                [sys.executable, str(render_script), str(bad_cam), "0", "1", "64", "64", str(tdir / "o3")],
                capture_output=True, text=True,
            )
            self.assertEqual(r3.returncode, 2, r3.stderr)
            self.assertIn("camera", r3.stderr.lower())

    def test_premul_straight_round_trip_keeps_orange_glow_orange(self):
        # Soft orange glow where RGB exceeds low alpha (e.g. R=0.80, G=0.32, B=0.04, a=0.20)
        pm = np.array([[[0.80, 0.32, 0.04]]], dtype=np.float32)
        a = np.array([[[0.20]]], dtype=np.float32)
        s_rgb, s_a = premul_to_straight(pm, a)
        pm2, a2 = straight_to_premul(s_rgb, s_a)

        # Round-trip matches premultiplied glow values closely
        self.assertTrue(np.allclose(pm2, pm, atol=1e-5))
        # Hue stays clearly orange: R > G > B and R/G ratio preserved (not clipped olive!)
        self.assertGreater(s_rgb[0, 0, 0], s_rgb[0, 0, 1])
        self.assertGreater(s_rgb[0, 0, 1], s_rgb[0, 0, 2])
        self.assertAlmostEqual(
            float(s_rgb[0, 0, 0] / s_rgb[0, 0, 1]),
            float(pm[0, 0, 0] / pm[0, 0, 1]),
            places=4,
        )
        self.assertGreaterEqual(float(a2[0, 0, 0]), 0.799)

    def test_shard_assignment_partition(self):
        items = [(104, f) for f in range(230, 250)]
        seen = []
        for s in range(6):
            part = assign_shard(items, s, 6)
            seen.extend(part)
        self.assertEqual(sorted(seen), sorted(items))


if __name__ == "__main__":
    unittest.main(verbosity=2)
