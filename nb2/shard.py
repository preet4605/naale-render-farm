"""shard.py <index> <total> <start> <end> : render this worker's equal share of 24-frame segments into out/."""
import os, pathlib, subprocess, sys, time
import cv2, numpy as np

H = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(H))
import captions

FF = os.environ.get("FFMPEG", "ffmpeg")
W, HH, SEG, N = 1080, 1920, 24, 1296
COST = [1.0] * ((N + SEG - 1) // SEG)


def mine(i, n, s, e, only=()):
    load = [0.0] * n
    out = []
    for a in sorted(
        [a for a in range(s // SEG * SEG, e, SEG) if not only or a in only],
        key=lambda a: -COST[a // SEG],
    ):
        k = load.index(min(load))
        load[k] += COST[a // SEG]
        if k == i:
            out.append(a)
    return out


if __name__ == "__main__":
    i, n, s, e = map(int, sys.argv[1:5])
    e = min(e, N)
    O = H / "out"
    O.mkdir(exist_ok=True)
    B = H / "target/release/naale"
    only = (
        tuple(int(x) for x in sys.argv[5].split(","))
        if len(sys.argv) > 5 and sys.argv[5]
        else ()
    )
    for a in mine(i, n, s, e, only):
        z = min(a + SEG, N)
        t0 = time.time()
        part = O / f"{a:04d}.part.mp4"
        p = subprocess.Popen(
            [str(B), str(a), str(z), str(W), str(HH), "1"],
            stdout=subprocess.PIPE,
            cwd=H,
        )
        x = subprocess.Popen(
            [
                FF, "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
                "-s", "1080x1920", "-r", "24", "-i", "-",
                "-vf", "scale=out_color_matrix=bt709:out_range=tv",
                "-c:v", "libx264", "-preset", "medium",
                "-crf", "18", "-maxrate", "14M", "-bufsize", "28M",
                "-pix_fmt", "yuv420p", "-colorspace", "bt709",
                "-color_primaries", "bt709", "-color_trc", "bt709",
                "-video_track_timescale", "12288", str(part),
            ],
            stdin=subprocess.PIPE,
        )
        for f in range(a, z):
            b = p.stdout.read(W * HH * 3)
            if len(b) != W * HH * 3:
                raise SystemExit(f"renderer stopped at frame {f}")
            im = np.frombuffer(b, "u1").reshape(HH, W, 3)
            if (W, HH) != (1080, 1920):
                im = cv2.resize(im, (1080, 1920), interpolation=cv2.INTER_LANCZOS4)
            im = cv2.addWeighted(im, 1.12, cv2.GaussianBlur(im, (0, 0), 1.6), -0.12, 0)
            x.stdin.write(captions.draw(im.copy(), f).tobytes())
        x.stdin.close()
        if x.wait() or p.wait():
            raise SystemExit(f"segment {a} failed")
        part.rename(O / f"{a:04d}.mp4")
        print(f"segment {a}-{z-1}: {(time.time()-t0)/(z-a):.2f} s/frame", flush=True)
