#!/usr/bin/env python3
"""Render film frames of Episode 4. usage: ep04_shard.py SHARD TOTAL WIDTH HEIGHT START END [WORKERS]

shots/ep04/shots.json: [name, start, end) rows. shots/ep04/farm.json: {"shots": [...] or "all", "check": bool}
(check = 3 frames per shot). Frames are named by film frame. Finished frames are skipped.
"""
import json, math, os, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

shard, total, w, h, start, end = map(int, sys.argv[1:7])
workers = int(sys.argv[7]) if len(sys.argv) > 7 else 2
root = Path(__file__).resolve().parent
scenes = root / "shots" / "ep04"
out = Path(os.environ.get("OUT", root / "out" / "frames")).resolve()
out.mkdir(parents=True, exist_ok=True)
sculta = str(Path(os.environ.get("SCULTA", "bin/sculta")).resolve())
plan = json.loads(Path(os.environ.get("PLAN", scenes / "farm.json")).read_text())
CHUNK = 1 if plan["check"] else 8
jobs = []
ins = scenes / "inserts.json"          # rows: name, first film frame, end, film frame of its local frame 0; they replace the main shots there
ins = json.loads(ins.read_text()) if ins.is_file() else []
covered = {f for _, a, b, _ in ins for f in range(a, b)}
for s, a, b, z in [r + [r[1]] for r in json.loads((scenes / "shots.json").read_text())] + ins:
    if plan["shots"] == "all" or s in plan["shots"]:
        picks = [a + (b - a) * k // 20 for k in (3, 10, 18)] if plan["check"] else range(a, b)
        picks = [f for f in picks if start <= f < end and (s[0] == "x" or f not in covered)]
        while picks:            # runs of neighbouring frames only
            k = 1
            while k < min(CHUNK, len(picks)) and picks[k] == picks[0] + k: k += 1
            jobs.append((s, z, picks[:k])); picks = picks[k:]
W = scenes / "weights.json"            # seconds per frame of each shot: every machine gets about the same amount of work
W = json.loads(W.read_text()) if W.is_file() else {}
blur_rows = json.loads((scenes / 'blur.json').read_text()) if (scenes / 'blur.json').is_file() else {}
cost = lambda j: 6 + W.get(j[0], 6) * sum(max([k + 1 for a, b, k, _ in blur_rows.get(j[0], []) if a <= f - j[1] < b] or [1]) for f in j[2])
load = [0.0] * total; mine = [[] for _ in range(total)]
for j in sorted(jobs, key=lambda j: (-cost(j), j[2][0])):
    k = load.index(min(load)); load[k] += cost(j); mine[k].append(j)
jobs = mine[shard]
print("planned seconds per machine", round(min(load)), "to", round(max(load)), flush=True)

FX = os.environ.get("EP04FX") or str(root / "ep04fx/target/release/ep02fx")


def camera_table(shot, times=None):
    """Camera of every frame (or of the given moments in frames), read from the scene. Keys may move, turn, zoom and roll the camera."""
    txt = (scenes / f"{shot}.sculta").read_text(encoding="utf-8")
    v = lambda s: [float(x) for x in s.split(",")]
    m = re.search(r"^camera\(eye=\(([^)]*)\),target=\(([^)]*)\),fov=([\d.]+)", txt, re.M)
    e, g = v(m[1]), v(m[2])
    ks = [(float(a), v(b) + [float(c), *(v(r) if r else [0, 0, 0]), float(o or 0)]) for a, b, r, c, o in
          re.findall(r'key\(node="camera",t=([\d.]+),pos=\(([^)]*)\)(?:,rot=\(([^)]*)\))?,fov=([\d.]+)(?:,roll=(-?[\d.]+))?', txt)]
    rows = []
    for n, f in enumerate(times or range(260)):
        q = f / 24; i = max(0, max((k for k in range(len(ks)) if ks[k][0] <= q), default=0)); j = min(i + 1, len(ks) - 1)
        u = min(max((q - ks[i][0]) / max(ks[j][0] - ks[i][0], 1e-6), 0), 1); p = [a + (b - a) * u for a, b in zip(ks[i][1], ks[j][1])]
        d = [b - a for a, b in zip(e, g)]; rx, rz = math.radians(p[4]), math.radians(p[6])
        d = [d[0], d[1] * math.cos(rx) - d[2] * math.sin(rx), d[1] * math.sin(rx) + d[2] * math.cos(rx)]
        d = [d[0] * math.cos(rz) - d[1] * math.sin(rz), d[0] * math.sin(rz) + d[1] * math.cos(rz), d[2]]
        eye = [a + b for a, b in zip(e, p)]
        rows.append(" ".join(f"{x:.5f}" for x in (n, *eye, *(a + b for a, b in zip(eye, d)), p[3], p[7])))
    return "\n".join(rows) + "\n"


BL = scenes / "blur.json"          # shot -> [first frame, end, moments, shutter]: these frames are the average of several moments
BL = json.loads(BL.read_text()) if BL.is_file() else {}


def blur_of(shot, f):
    return next(((k, s) for a, b, k, s in BL.get(shot, []) if a <= f < b), None)


def blurred(shot, f, film):
    """One frame with real motion blur: several moments while the shutter is open, averaged in linear light."""
    import cv2, numpy as np
    k, shutter = blur_of(shot, f); fps = round(24 * k / shutter); m = round(k / shutter); dest = out / f"frame_{film:04d}.png"
    if dest.is_file() and dest.stat().st_size > 1024: return
    tmp = out / f"mb_{shot}_{f}.png"; fx = scenes / f"{shot}.fx"; file = f"{shot}.sculta"
    if fps > 240:          # the renderer allows 240 moments a second: play the scene four times slower instead
        fps = round(fps / 4); file = f"_slow_{shot}_{f}.sculta"
        (scenes / file).write_text(re.sub(r"(,t=)([\d.]+)", lambda q: f"{q[1]}{float(q[2]) * 4:.5f}", (scenes / f"{shot}.sculta").read_text(encoding="utf-8")), encoding="utf-8")
    cmd = [sculta, "render", "--scene", "--lit", "--no-strict"] + (["--transparent"] if fx.is_file() else []) + ["--engine", "raster"] + (["--renderer", "cpu"] if os.name == "nt" else [])
    p = subprocess.run(cmd + ["--aa", "2", "--width", str(w), "--height", str(h), "--frames", f"{f * m}..{f * m + k - 1}", "--fps", str(fps), "--out", str(tmp), file], cwd=scenes, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if file[0] == "_": (scenes / file).unlink()
    if p.returncode: print("blur", shot, f, p.stdout.decode(errors="replace")[-600:], flush=True)
    acc = 0; n = 0; lut = ((np.arange(256) / 255) ** 2.2).astype("float32")
    lines = fx.read_text().split("\n") if fx.is_file() else []; r = 1 if "res 1" in lines else 2; bw, bh = w // r, h // r
    par = tmp.with_suffix(".par"); par.write_text("\n".join(l for l in lines if not l.startswith("res")))
    for i in range(k):
        s = out / f"mb_{shot}_{f}_{f * m + i:04d}.png"; im = cv2.imread(str(s), -1) if s.is_file() else None
        if im is None: break
        if lines:          # the crowd stays on frame f, only the camera moves inside the shutter
            cam = tmp.with_suffix(f".c{i}"); cam.write_text(camera_table(shot, [f + i / m] * (f + 1)))
            b = subprocess.run([FX, "arena", str(f), str(f), str(bw), str(bh), str(cam), str(par)], stdout=subprocess.PIPE).stdout; cam.unlink()
            if len(b) != bw * bh * 4: break
            b = cv2.resize(np.frombuffer(b, "uint8").reshape(bh, bw, 4)[..., 2::-1], (w, h), interpolation=cv2.INTER_CUBIC); a = im[..., 3:].astype("float32") / 255
            im = (im[..., :3] * a + b * (1 - a) + .5).astype("uint8")
        acc = acc + lut[im[..., :3]]; n += 1
    if n == k: cv2.imwrite(str(tmp), ((acc / n) ** (1 / 2.2) * 255 + .5).clip(0, 255).astype("uint8")); tmp.replace(dest)
    for i in range(k): (out / f"mb_{shot}_{f}_{f * m + i:04d}.png").unlink(missing_ok=True)
    par.unlink(missing_ok=True)


def backdrop(shot, lo, hi):
    """Paint the crowd effect behind the transparent scene frames lo..hi."""
    lines = (scenes / f"{shot}.fx").read_text().split("\n"); k = 1 if "res 1" in lines else 2
    base = out / f"bg_{shot}_{lo}"; cam, par = base.with_suffix(".cam"), base.with_suffix(".par")
    cam.write_text(camera_table(shot)); par.write_text("\n".join(l for l in lines if not l.startswith("res")))
    bw, bh = w // k, h // k
    a = subprocess.Popen([FX, "arena", str(lo), str(hi), str(bw), str(bh), str(cam), str(par)], stdout=subprocess.PIPE)
    r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", f"{bw}x{bh}", "-framerate", "24", "-i", "-",
                        "-framerate", "24", "-start_number", str(lo), "-i", str(out / f"tmp_{shot}_%04d.png"),
                        "-filter_complex", f"[0]format=gbrp,scale={w}:{h}:flags=bicubic[b];[1]format=gbrap[c];[b][c]overlay=format=gbrp,format=rgb24",
                        "-frames:v", str(hi - lo + 1), "-start_number", str(lo), str(out / f"cmp_{shot}_%04d.png")], stdin=a.stdout)
    a.stdout.close(); bad = a.wait() or r.returncode
    for f in range(lo, hi + 1):
        c = out / f"cmp_{shot}_{f:04d}.png"; m = out / f"tmp_{shot}_{f:04d}.png"
        if bad: c.unlink(missing_ok=True); m.unlink(missing_ok=True)
        elif c.is_file(): c.replace(m)
    cam.unlink(); par.unlink()


def one(job):
    """Render a run of neighbouring frames in one process, then retry whatever is missing."""
    shot, a, films = job
    dest = lambda f: out / f"frame_{f:04d}.png"
    p = None; t = time.time(); soft = [f for f in films if blur_of(shot, f - a)]
    for _ in range(3):
        for f in soft: blurred(shot, f - a, f)
        if soft and _ == 0: print(f"{shot} blurred {soft[0]}..{soft[-1]} {time.time() - t:.1f}s", flush=True)
        todo = [f for f in films if f not in soft and not (dest(f).is_file() and dest(f).stat().st_size > 1024)]
        if not todo and all(dest(f).is_file() for f in soft):
            break
        if not todo:
            continue
        lo, hi = todo[0] - a, todo[-1] - a
        cmd = [sculta, "render", "--scene", "--lit", "--no-strict", "--engine", "raster"]
        if os.name == "nt":
            cmd += ["--renderer", "cpu"]
        cmd += ["--aa", "2", "--width", str(w), "--height", str(h), "--frames", f"{lo}..{hi}",
                "--fps", "24", "--out", str(out / f"tmp_{shot}.png"), f"{shot}.sculta"]
        fx = (scenes / f"{shot}.fx").is_file()
        if fx:
            cmd.insert(5, "--transparent")
        t = time.time()
        p = subprocess.run(cmd, cwd=scenes, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        if fx and all((out / f"tmp_{shot}_{f:04d}.png").is_file() for f in range(lo, hi + 1)):
            backdrop(shot, lo, hi)
        for f in range(todo[0], todo[-1] + 1):
            made = out / f"tmp_{shot}_{f - a:04d}.png"
            if made.is_file() and made.stat().st_size > 1024:
                made.replace(dest(f))
        print(f"{shot} frames {todo[0]}..{todo[-1]} {time.time() - t:.1f}s", flush=True)
    missing = [f for f in films if not dest(f).is_file()]
    if missing:
        print(f"FAILED {shot} {missing}\n{p.stdout[-1500:] if p else ''}", flush=True)
    elif PACK:      # small near-lossless H.264 clip instead of eight big PNGs; the name keeps the artifact pattern
        clip = out / f"clip_{films[0]:04d}_{len(films)}.png"
        r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-framerate", "24", "-start_number", str(films[0]), "-i", str(out / "frame_%04d.png"),
                            "-frames:v", str(len(films)), "-c:v", "libx264", "-preset", "fast", "-crf", "11", "-pix_fmt", "yuv444p", "-f", "mp4", str(clip)])
        if r.returncode == 0 and clip.stat().st_size > 1024:
            for f in films:
                dest(f).unlink()
        else:
            clip.unlink(missing_ok=True)
    return not missing


PACK = os.name != "nt" and not plan["check"]
if os.name != "nt" and not shutil.which("ffmpeg"):
    subprocess.run("sudo apt-get -qq update; sudo apt-get -qq install -y --no-install-recommends ffmpeg", shell=True, stdout=subprocess.DEVNULL)
    PACK = PACK and bool(shutil.which("ffmpeg"))
if BL and os.name != "nt":
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "--break-system-packages", "numpy", "opencv-python-headless"], check=True)
    import importlib, site          # the user folder did not exist when Python started, so it is not searched yet
    for d in {site.getusersitepackages()}: site.addsitedir(d)
    importlib.invalidate_caches()
if BL:
    import cv2, numpy; print("blur ready, cv2", cv2.__version__, flush=True); cv2.setNumThreads(1)
if not Path(FX).is_file():
    subprocess.run(["cargo", "build", "--release", "--quiet", "--manifest-path", str(root / "ep04fx/Cargo.toml"), "--target-dir", str(root / "ep04fx/target")], check=True)
with ThreadPoolExecutor(workers) as ex:
    ok = list(ex.map(one, jobs))
print("shard complete" if all(ok) else "SHARD HAS MISSING FRAMES", flush=True)   # still upload what is finished
