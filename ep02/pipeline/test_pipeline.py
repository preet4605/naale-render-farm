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

    def test_prop_rigid_transform_bbox_within_1mm(self):
        from build_scene import stage_props
        from shotlib import prop_transform_at

        with tempfile.TemporaryDirectory() as td:
            tdir = Path(td)
            prop_path = tdir / "asym_box.sculta"
            # Box centred at (2.0, 0.5, 0.3) with size (1.0, 0.4, 0.6) -> x:[1.5,2.5], y:[0.3,0.7], z:[0.0,0.6]
            prop_path.write_text(
                'mat_def("bmat", color=(0.5,0.5,0.5), metallic=0, roughness=0.5)\n'
                'p_box = box(1.0, 0.4, 0.6, z0=0.0) | move(2.0, 0.5, 0.0) | mat("bmat") | pivot((2.0, 0.5, 0.3))\n',
                encoding="utf-8",
            )
            shot = validate_shot(
                {
                    "shot": 998,
                    "sets": ["ep02/assets/kitchen/kitchen.sculta"],
                    "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
                    "props": [
                        {
                            "file": str(prop_path),
                            "at": [1.0, 2.0, 0.0],
                            "rot_z": 90.0,
                            "scale": 1.0,
                        }
                    ],
                    "camera": [{"f": 10, "eye": [0, -5, 2], "target": [0, 0, 0], "fov": 50}],
                    "layers": [{"sculta": "main"}],
                },
                tdir,
                check_files=True,
            )
            # Check key interpolation helper too
            at, rz, sc = prop_transform_at(
                {
                    "at": [0, 0, 0],
                    "rot_z": 0,
                    "scale": 1.0,
                    "keys": [
                        {"f": 10, "at": [1.0, 2.0, 0.0], "rot_z": 0.0, "ease": "linear"},
                        {"f": 20, "at": [3.0, 6.0, 2.0], "rot_z": 90.0, "ease": "linear"},
                    ],
                },
                15,
            )
            self.assertAlmostEqual(at[0], 2.0, places=6)
            self.assertAlmostEqual(at[1], 4.0, places=6)
            self.assertAlmostEqual(rz, 45.0, places=6)

            work = tdir / "work"
            names = stage_props(shot, 10, work)
            self.assertEqual(len(names), 1)
            staged = work / names[0]
            txt = staged.read_text(encoding="utf-8")
            # Pivot (2.0, 0.5, 0.3) -> rot_z 90 -> (-0.5, 2.0, 0.3) -> + (1, 2, 0) -> (0.5, 4.0, 0.3)
            self.assertIn("pivot((0.500000,4.000000,0.300000))", txt)

            # Evaluate actual bounding box via sculta eval --json
            res = subprocess.run(
                ["sculta", "eval", "--scene", "--no-strict", "--json", staged.name],
                cwd=str(work),
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr or res.stdout)
            info = json.loads(res.stdout)
            self.assertIn("parts", info)
            self.assertIn("p0_p_box", info["parts"])
            bmin = info["parts"]["p0_p_box"]["bbox_min"]
            bmax = info["parts"]["p0_p_box"]["bbox_max"]
            # Expected: rot_z(90) maps x:[1.5,2.5], y:[0.3,0.7] -> x:[-0.7,-0.3], y:[1.5,2.5]
            # Plus (1,2,0) -> x:[0.3, 0.7], y:[3.5, 4.5], z:[0.0, 0.6]
            for got, exp in zip(bmin, [0.3, 3.5, 0.0]):
                self.assertAlmostEqual(got, exp, delta=0.001)
            for got, exp in zip(bmax, [0.7, 4.5, 0.6]):
                self.assertAlmostEqual(got, exp, delta=0.001)

    def test_lipsync_json_public_safe_and_schema(self):
        ls_path = PIPELINE_DIR / "lipsync.json"
        self.assertTrue(ls_path.is_file(), "lipsync.json missing")
        data = json.loads(ls_path.read_text(encoding="utf-8"))
        self.assertGreater(len(data), 0)
        allowed_inner = {"start", "jaw", "wide", "round"}
        for cid, entry in data.items():
            self.assertIsInstance(cid, str)
            self.assertRegex(cid, r"^[A-Z]+\d+$")
            self.assertEqual(set(entry.keys()), allowed_inner)
            self.assertIsInstance(entry["start"], int)
            n = len(entry["jaw"])
            self.assertEqual(len(entry["wide"]), n)
            self.assertEqual(len(entry["round"]), n)
            for k in ("jaw", "wide", "round"):
                for v in entry[k]:
                    self.assertIsInstance(v, (int, float))
                    self.assertNotIsInstance(v, bool)
                    self.assertGreaterEqual(v, 0.0)
                    self.assertLessEqual(v, 1.0)
        for req_cue in ("C01", "C02", "C06"):
            self.assertIn(req_cue, data)

    def test_character_interpolation_blink_alive_speech_and_placement(self):
        from characters import (
            build_character_sculta,
            compose_pelvis_placement,
            evaluate_character,
            load_character_module,
        )

        # 1. Placement matrix composition: local offset (1,0,0) turned by rot_z=90 -> (0,1,0) + at
        pos, rot = compose_pelvis_placement([2.0, 3.0, 0.0], 90.0, [1.0, 0.0, -0.4], [10.0, 0.0, 15.0])
        self.assertAlmostEqual(pos[0], 2.0, places=5)
        self.assertAlmostEqual(pos[1], 4.0, places=5)
        self.assertAlmostEqual(pos[2], -0.4, places=5)
        self.assertAlmostEqual(rot[0], 10.0, places=4)
        self.assertAlmostEqual(rot[1], 0.0, places=4)
        self.assertAlmostEqual(rot[2], 105.0, places=4)

        # 2. Blink envelope on b-2 .. b+3
        ch = {
            "name": "cassie",
            "at": [0.0, 0.0, 0.0],
            "rot_z": 0.0,
            "alive": 0,
            "pose": [
                {"f": 10, "ease": "linear", "bones": {"head": [0, 0, 0], "spine": [5, 0, 0]}},
                {"f": 20, "ease": "linear", "bones": {"head": [10, 0, 0]}},
            ],
            "face": [
                {"f": 10, "ease": "linear", "brow_up": 0.2, "blink_l": 0.5},
                {"f": 20, "ease": "linear", "brow_up": 0.8},
            ],
            "blinks": [15],
            "speech": ["C01"],
        }
        expected_blink = {13: 0.0, 14: 0.6, 15: 1.0, 16: 0.7, 17: 0.3, 18: 0.0}
        for f, bv in expected_blink.items():
            st = evaluate_character(ch, f)
            # max with keyed blink_l=0.5
            self.assertAlmostEqual(st["controls"]["blink_l"], max(0.5, bv), places=5)
            self.assertAlmostEqual(st["controls"].get("blink_r", 0.0), bv, places=5)
        # Sparse interpolation: head interpolates, spine holds
        st15 = evaluate_character(ch, 15)
        self.assertAlmostEqual(st15["bones"]["head"][0], 5.0, places=5)
        self.assertAlmostEqual(st15["bones"]["spine"][0], 5.0, places=5)
        self.assertAlmostEqual(st15["controls"]["brow_up"], 0.5, places=5)
        # alive=0 produces zero chest breathing
        self.assertNotIn("chest", st15["bones"])

        # 3. alive=1 produces deterministic breathing & head drift
        ch_alive = dict(ch, alive=1.0, pose=[])
        a1 = evaluate_character(ch_alive, 10)
        a2 = evaluate_character(ch_alive, 10)
        self.assertIn("chest", a1["bones"])
        self.assertIn("head", a1["bones"])
        self.assertEqual(a1["bones"], a2["bones"])

        # 4. Speech lip sync active inside cue, absent outside
        ls = json.loads((PIPELINE_DIR / "lipsync.json").read_text(encoding="utf-8"))
        c01 = ls["C01"]
        f_mid = c01["start"] + int(np.argmax(c01["jaw"]))
        st_in = evaluate_character(ch, f_mid, lipsync=ls)
        i_mid = f_mid - c01["start"]
        self.assertAlmostEqual(st_in["controls"]["jaw_open"], 0.62 * c01["jaw"][i_mid], places=5)
        self.assertAlmostEqual(st_in["controls"]["mouth_wide"], 0.5 * c01["wide"][i_mid], places=5)
        self.assertAlmostEqual(st_in["controls"]["mouth_round"], 0.7 * c01["round"][i_mid], places=5)

        st_out = evaluate_character(ch, c01["start"] - 1, lipsync=ls)
        self.assertNotIn("jaw_open", st_out["controls"])

        # 5. Unknown cue id raises ShotError
        ch_bad = dict(ch, speech=["NO_SUCH_CUE"])
        with self.assertRaises(ShotError):
            evaluate_character(ch_bad, 10, lipsync=ls)

        # 6. Body caching and single key() per node, no units() lines
        mod = load_character_module("cassie")
        self.assertEqual(mod.PREFIX, "cs")
        prefix, src = build_character_sculta(ch, 15, lipsync=ls)
        self.assertEqual(prefix, "cs")
        self.assertNotIn("\nunits(", "\n" + src)
        import re as _re
        key_nodes = _re.findall(r'^key\(node="([^"]+)"', src, _re.M)
        self.assertEqual(len(key_nodes), len(set(key_nodes)), f"duplicate key nodes: {key_nodes}")
        self.assertIn("cs_b_pelvis", key_nodes)

    def test_acting_shots_108_110_123_valid(self):
        for snum, cue in ((108, "C01"), (110, "C02"), (123, "C06")):
            sh = load_shot(snum)
            self.assertEqual(sh["shot"], snum)
            self.assertEqual(len(sh["characters"]), 1)
            self.assertEqual(sh["characters"][0]["name"], "cassie")
            self.assertIn(cue, sh["characters"][0]["speech"])

    def test_lipsync_syllable_modulation(self):
        import re as _re

        ls = json.loads((PIPELINE_DIR / "lipsync.json").read_text(encoding="utf-8"))

        def _peaks_and_valleys(jaw, fps=24.0, min_prom=0.15, valley_thr=0.35):
            n = len(jaw)
            raw_peaks = []
            i = 1
            while i < n - 1:
                if jaw[i] >= jaw[i - 1] and jaw[i] >= jaw[i + 1]:
                    j = i
                    while j < n - 1 and jaw[j + 1] == jaw[i]:
                        j += 1
                    if (i > 0 and jaw[i] > jaw[i - 1]) and (j < n - 1 and jaw[j] > jaw[j + 1]):
                        raw_peaks.append((i + j) // 2)
                    i = j + 1
                else:
                    i += 1
            peaks = []
            for p in raw_peaks:
                h = jaw[p]
                l_min = h
                for k in range(p - 1, -1, -1):
                    if jaw[k] > h:
                        break
                    if jaw[k] < l_min:
                        l_min = jaw[k]
                r_min = h
                for k in range(p + 1, n):
                    if jaw[k] > h:
                        break
                    if jaw[k] < r_min:
                        r_min = jaw[k]
                if h - max(l_min, r_min) >= min_prom:
                    peaks.append(p)
            pairs = max(0, len(peaks) - 1)
            valleys = sum(1 for a, b in zip(peaks, peaks[1:]) if min(jaw[a:b + 1]) < valley_thr)
            return len(peaks), valleys, pairs

        total_peaks = 0
        total_dur = 0.0
        total_valleys = 0
        total_pairs = 0
        for cid, entry in ls.items():
            if _re.match(r"^N\d+$", cid):
                continue
            dur = len(entry["jaw"]) / 24.0
            if dur <= 1.5:
                continue
            npk, val, pairs = _peaks_and_valleys(entry["jaw"])
            total_peaks += npk
            total_dur += dur
            total_valleys += val
            total_pairs += pairs

        self.assertGreater(total_dur, 0.0)
        mean_pps = total_peaks / total_dur
        valley_frac = total_valleys / max(1, total_pairs)
        self.assertGreaterEqual(mean_pps, 2.5, f"peaks/s too low: {mean_pps:.2f}")
        self.assertLessEqual(mean_pps, 7.0, f"peaks/s too high: {mean_pps:.2f}")
        self.assertGreaterEqual(valley_frac, 0.60, f"valley fraction too low: {valley_frac:.2%}")

    def test_composite_roll_and_zero_bit_identical(self):
        w, h = 108, 192
        grey_rgb = np.full((h, w, 3), 0.25, dtype=np.float32)
        grey_a = np.ones((h, w, 1), dtype=np.float32)
        grade = {"exposure": 1.0, "bloom": 0.0, "ca": 0.0, "vignette": 0.0, "grain": 0.0, "light_wrap": 0.0}

        out_default = composite_frame(w, h, 42, [], grey_rgb, grey_a, [], grade)
        out_zero = composite_frame(w, h, 42, [], grey_rgb, grey_a, [], grade, roll=0.0)
        self.assertTrue(np.array_equal(out_default, out_zero), "roll=0 must be bit-identical")

        out_roll = composite_frame(w, h, 42, [], grey_rgb, grey_a, [], grade, roll=2.0)
        self.assertEqual(out_roll.shape, (h, w, 3))
        # Check all four corners have no black/empty pixels
        mid_val = int(out_zero[h // 2, w // 2, 0])
        for cy, cx in ((0, 0), (0, w - 1), (h - 1, 0), (h - 1, w - 1)):
            self.assertGreater(int(out_roll[cy, cx, 0]), mid_val - 5, f"dark corner at ({cy},{cx})")

        # Positive roll matches shotlib.cam_basis: top-center point moves CCW (left, x < w/2)
        marker_rgb = np.zeros((h, w, 3), dtype=np.float32)
        marker_rgb[20:28, w // 2 - 4 : w // 2 + 4, :] = 1.0
        out_m = composite_frame(w, h, 42, [], marker_rgb, grey_a, [], grade, roll=5.0)
        ys, xs = np.where(out_m[:, :, 0] > 100)
        self.assertGreater(len(xs), 0)
        self.assertLess(float(np.mean(xs)), w * 0.5, "positive roll must rotate top marker left (CCW)")

    def test_scene_self_contained_no_includes(self):
        import re as _re
        from build_scene import write_frame_scene, write_matte_scene

        shot = load_shot(104)
        cam = camera_at(shot, 300)
        cam_u = dict(cam, roll=0.0)
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            scene_p = write_frame_scene(shot, cam_u, work)
            txt = scene_p.read_text(encoding="utf-8")
            self.assertIsNone(
                _re.search(r"^\s*include\s+", txt, _re.M),
                "scene file must not contain include lines",
            )
            units_lines = [l for l in txt.splitlines() if l.strip().startswith("units(")]
            self.assertEqual(len(units_lines), 1, f"expected 1 units() line, got {len(units_lines)}")
            post_lines = [l for l in txt.splitlines() if l.strip().startswith("post(")]
            sky_lines = [l for l in txt.splitlines() if l.strip().startswith("sky(")]
            self.assertLessEqual(len(post_lines), 1)
            self.assertLessEqual(len(sky_lines), 1)

            # Check write_matte_scene too using a tiny synthetic shot
            p_set = work / "s.sculta"
            p_nested = work / "nested.sculta"
            p_nested.write_text('foo_part = box(1,1,1) | mat("m")\n', encoding="utf-8")
            p_set.write_text(f'include "{p_nested.name}"\nmat_def("m", color=(1,1,1))\n', encoding="utf-8")
            mshot = validate_shot(
                {
                    "shot": 997,
                    "sets": [str(p_set)],
                    "lights": [],
                    "camera": [{"f": 10, "eye": [0, -3, 1], "target": [0, 0, 0], "fov": 50, "roll": 3.0}],
                    "layers": [{"sculta": "main"}],
                },
                work,
                check_files=True,
            )
            mcam = camera_at(mshot, 10)
            m_p = write_matte_scene(mshot, dict(mcam, roll=0.0), "foo_", work)
            mtxt = m_p.read_text(encoding="utf-8")
            self.assertIsNone(_re.search(r"^\s*include\s+", mtxt, _re.M))
            self.assertNotIn("roll=", mtxt)
            self.assertIn("foo_part", mtxt)

    def test_sculta_env_and_bone_limit_error(self):
        import os
        import stat
        from render_shot import _run_sculta

        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            scene = work / "two_chars.sculta"
            scene.write_text(
                'units("m")\n' + "".join(f'bone("b{i}")\n' for i in range(156)),
                encoding="utf-8",
            )
            fake_bin = work / "fake_sculta.sh"
            fake_bin.write_text(
                "#!/bin/sh\necho 'error: bone limit exceeded (max 128)' >&2\nexit 1\n",
                encoding="utf-8",
            )
            fake_bin.chmod(fake_bin.stat().st_mode | stat.S_IEXEC)
            old_env = os.environ.get("SCULTA")
            os.environ["SCULTA"] = str(fake_bin)
            try:
                with self.assertRaises(ShotError) as ctx:
                    _run_sculta(scene, work / "out.png", 64, 64, 0, work)
                self.assertIn("156 bones", str(ctx.exception))
            finally:
                if old_env is None:
                    os.environ.pop("SCULTA", None)
                else:
                    os.environ["SCULTA"] = old_env


    def test_prop_attach_hand_r_and_visibility(self):
        import re as _re
        from build_scene import _read_bone_head, stage_props, write_frame_scene
        from characters import _mat_mul, _mat_vec, euler_zyx_to_mat, stage_characters
        from shotlib import prop_visible_at

        phone_rel = "ep02/assets/props/phone.sculta"
        attach_at = [0.02, -0.05, -0.03]
        attach_rot = [15.0, -10.0, 25.0]
        shot = validate_shot(
            {
                "shot": 996,
                "sets": ["ep02/assets/kitchen/kitchen.sculta"],
                "lights": ["ep02/assets/kitchen/kitchen_light.sculta"],
                "characters": [
                    {
                        "name": "cassie",
                        "at": [0.3, -0.2, 0.0],
                        "rot_z": 20.0,
                        "alive": 0,
                        "pose": [
                            {
                                "f": 15,
                                "bones": {
                                    "upperarm_r": [-60.0, 0.0, 15.0],
                                    "forearm_r": [-35.0, 0.0, 0.0],
                                    "hand_r": [10.0, 20.0, -15.0],
                                },
                            }
                        ],
                    }
                ],
                "props": [
                    {
                        "file": phone_rel,
                        "attach": {
                            "character": "cassie",
                            "bone": "hand_r",
                            "at": attach_at,
                            "rot": attach_rot,
                        },
                        "scale": 1.0,
                        "from": 10,
                        "to": 20,
                    },
                    {
                        "file": phone_rel,
                        "at": [1.0, 0.0, 0.5],
                        "rot_z": 0.0,
                        "scale": 1.0,
                    },
                ],
                "camera": [{"f": 15, "eye": [0, -2, 1.4], "target": [0.3, -0.2, 1.2], "fov": 50}],
                "layers": [{"sculta": "main"}],
            },
            PROJECT_ROOT,
            check_files=True,
        )

        # Visibility bounds: from inclusive, to exclusive
        self.assertFalse(prop_visible_at(shot["props"][0], 9))
        self.assertTrue(prop_visible_at(shot["props"][0], 10))
        self.assertTrue(prop_visible_at(shot["props"][0], 19))
        self.assertFalse(prop_visible_at(shot["props"][0], 20))

        # Invalid attach character raises ShotError
        with self.assertRaises(ShotError):
            validate_shot(
                {
                    "shot": 995,
                    "sets": ["ep02/assets/kitchen/kitchen.sculta"],
                    "lights": [],
                    "characters": [],
                    "props": [
                        {
                            "file": phone_rel,
                            "attach": {"character": "cassie", "bone": "hand_r", "at": [0, 0, 0], "rot": [0, 0, 0]},
                        }
                    ],
                    "camera": [{"f": 0, "eye": [0, -2, 1], "target": [0, 0, 1], "fov": 50}],
                    "layers": [{"sculta": "main"}],
                },
                PROJECT_ROOT,
                check_files=True,
            )

        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            # Frame 9: only second (always-on) prop staged
            c9 = stage_characters(shot, 9, work)
            p9 = stage_props(shot, 9, work, char_names=c9)
            self.assertEqual(len(p9), 1)
            self.assertTrue(p9[0].startswith("prop_1_"))

            # Frame 20 (to exclusive): only second prop staged
            c20 = stage_characters(shot, 20, work)
            p20 = stage_props(shot, 20, work, char_names=c20)
            self.assertEqual(len(p20), 1)
            self.assertTrue(p20[0].startswith("prop_1_"))

            # Frame 15: both phones staged with distinct p0_ / p1_ prefixes
            cam = camera_at(shot, 15)
            scene_p = write_frame_scene(shot, dict(cam, roll=0.0), work)
            scene_txt = scene_p.read_text(encoding="utf-8")
            self.assertIsNone(_re.search(r"^\s*include\s+", scene_txt, _re.M))
            self.assertIn("p0_pr_phone_body =", scene_txt)
            self.assertIn("p1_pr_phone_body =", scene_txt)
            self.assertIn(
                'skin(part="p0_pr_phone_body",bones=["cs_b_hand_r"],max_influences=1,skinning="dqs")',
                scene_txt,
            )
            # Ensure bone definition appears before skin() referencing it
            self.assertLess(
                scene_txt.index('bone(name="cs_b_hand_r"'),
                scene_txt.index('skin(part="p0_pr_phone_body"'),
            )

            # Evaluate rest-pose bbox of staged attached phone with sculta eval --json
            prop0_files = [f for f in work.iterdir() if f.name.startswith("prop_0_") and f.name.endswith("f0015.sculta")]
            self.assertEqual(len(prop0_files), 1)
            prop0_file = prop0_files[0]
            # Strip skin() lines so standalone prop eval checks pure rest geometry
            rest_only = work / "prop0_rest.sculta"
            rest_only.write_text(
                "\n".join(
                    l for l in prop0_file.read_text(encoding="utf-8").splitlines()
                    if not l.strip().startswith("skin(")
                ) + "\n",
                encoding="utf-8",
            )
            res = subprocess.run(
                ["sculta", "eval", "--scene", "--no-strict", "--json", rest_only.name],
                cwd=str(work),
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr or res.stdout)
            info = json.loads(res.stdout)
            bmin = info["parts"]["p0_pr_phone_body"]["bbox_min"]
            bmax = info["parts"]["p0_pr_phone_body"]["bbox_max"]
            phone_rest_center = [(bmin[j] + bmax[j]) * 0.5 for j in range(3)]

            # Read character bones and keys from staged char_0_cassie_f0015.sculta
            char_txt = (work / "char_0_cassie_f0015.sculta").read_text(encoding="utf-8")
            bone_full, hand_rest_head = _read_bone_head(char_txt, "hand_r")
            self.assertEqual(bone_full, "cs_b_hand_r")

            # Verify rest-pose centre matches hand_rest_head + attach_at within 1 mm
            for j in range(3):
                self.assertAlmostEqual(
                    phone_rest_center[j],
                    hand_rest_head[j] + attach_at[j],
                    delta=0.001,
                )

            # Parse bone hierarchy and key transforms to compute posed hand_r transform
            bones = {}
            for m in _re.finditer(
                r'bone\(\s*name="([^"]+)"\s*,\s*at=\(([^)]+)\)\s*,\s*to=\(([^)]+)\)(?:\s*,\s*parent="([^"]+)")?\s*\)',
                char_txt,
            ):
                bname = m.group(1)
                bat = [float(x) for x in m.group(2).split(",")]
                bparent = m.group(4)
                bones[bname] = {"at": bat, "parent": bparent}

            keys = {}
            for m in _re.finditer(
                r'key\(\s*node="([^"]+)"\s*,\s*t=0\s*(?:,\s*pos=\(([^)]+)\))?(?:,\s*rot=\(([^)]+)\))?\s*\)',
                char_txt,
            ):
                kn = m.group(1)
                kpos = [float(x) for x in m.group(2).split(",")] if m.group(2) else [0.0, 0.0, 0.0]
                krot = [float(x) for x in m.group(3).split(",")] if m.group(3) else [0.0, 0.0, 0.0]
                keys[kn] = {"pos": kpos, "rot": krot}

            def _posed_transform(bname: str):
                # Returns (R, t) such that p_posed = R @ p_rest + t
                I = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
                k = keys.get(bname, {"pos": [0.0, 0.0, 0.0], "rot": [0.0, 0.0, 0.0]})
                at = bones[bname]["at"]
                Rl = euler_zyx_to_mat(k["rot"][0], k["rot"][1], k["rot"][2])
                # Local: p' = Rl @ (p - at) + at + pos = Rl @ p + (at + pos - Rl @ at)
                r_at = _mat_vec(Rl, at)
                tl = [at[j] + k["pos"][j] - r_at[j] for j in range(3)]
                par = bones[bname]["parent"]
                if not par:
                    return Rl, tl
                Rp, tp = _posed_transform(par)
                R = _mat_mul(Rp, Rl)
                rt = _mat_vec(Rp, tl)
                t = [tp[j] + rt[j] for j in range(3)]
                return R, t

            R_hand, t_hand = _posed_transform("cs_b_hand_r")
            # Skinning with 100% weight on cs_b_hand_r applies (R_hand, t_hand) to phone_rest_center
            phone_posed_r = _mat_vec(R_hand, phone_rest_center)
            phone_posed_center = [phone_posed_r[j] + t_hand[j] for j in range(3)]
            # Hand's own posed transform applied to (hand_rest_head + attach_at)
            hand_head_r = _mat_vec(R_hand, hand_rest_head)
            hand_posed_head = [hand_head_r[j] + t_hand[j] for j in range(3)]
            off_r = _mat_vec(R_hand, attach_at)
            expected_center = [hand_posed_head[j] + off_r[j] for j in range(3)]

            err = sum((phone_posed_center[j] - expected_center[j]) ** 2 for j in range(3)) ** 0.5
            self.assertLess(err, 0.001, f"posed phone center drift {err*1000:.3f} mm >= 1 mm")
            # Also confirm the raised arm actually moved hand_r substantially (> 0.1 m)
            disp = sum((hand_posed_head[j] - hand_rest_head[j]) ** 2 for j in range(3)) ** 0.5
            self.assertGreater(disp, 0.1, f"expected raised arm to move hand_r > 0.1 m, got {disp:.3f} m")


class LeadFixesTest(unittest.TestCase):
    def test_shake_envelope_and_easing(self) -> None:
        from shotlib import _interp_ease, camera_at

        key = {"eye": [0.0, 0.0, 0.0], "target": [0.0, 1.0, 0.0], "fov": 40.0, "roll": 0.0, "ease": "linear"}
        shot = {"camera": [{**key, "f": 0}, {**key, "f": 40}],
                "shake": {"amp": 0.1, "freq": 7.0, "env": [(0, 1.0), (20, 0.0)]}}
        self.assertNotEqual(camera_at(shot, 3)["target"], key["target"])
        self.assertEqual(camera_at(shot, 20)["target"], key["target"])
        self.assertEqual(camera_at(shot, 35)["target"], key["target"])
        for ease in ("in", "out"):
            self.assertEqual((_interp_ease(ease, 0.0), _interp_ease(ease, 1.0)), (0.0, 1.0))
        self.assertGreater(_interp_ease("out", 0.3), 0.6)

    def test_armour_runs_to_seven(self) -> None:
        from characters import evaluate_character

        char = {"name": "scott", "at": [0, 0, 0], "face": [{"f": 0, "ease": "hold", "armour": 6.6, "smile": 3.0}]}
        controls = evaluate_character(char, 0)["controls"]
        self.assertAlmostEqual(controls["armour"], 6.6)
        self.assertAlmostEqual(controls["smile"], 1.0)

    def test_comments_are_dropped(self) -> None:
        import tempfile
        from build_scene import _expand_includes_text

        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "a.sculta"
            f.write_text("# Include one of these\nunits(\"m\")\na = box(1,1,1)\n", encoding="utf-8")
            self.assertEqual(_expand_includes_text(f, Path(d)), ["a = box(1,1,1)"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
