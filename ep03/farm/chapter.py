"""Standalone chapter treatment for shot 302."""
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageChops, ImageStat

SIZE = (1080, 1920)
FONTS = Path("/usr/share/fonts/truetype/dejavu")


def opacity(frame):
    t = max(0, min(9, frame - 47, 112 - frame) / 9)
    return round(255 * t * t * (3 - 2 * t))


def title():
    mask = Image.new("L", SIZE)
    pen = ImageDraw.Draw(mask)
    for words, filename, size, tracking, y in [
        ("BENEATH BATTLEWORLD", "DejaVuSerif.ttf", 46, 6, 278),
        ("PART 3", "DejaVuSerif-Bold.ttf", 68, 3, 356),
    ]:
        path = FONTS / filename
        if not path.is_file():
            raise FileNotFoundError(path)
        font = ImageFont.truetype(str(path), size)
        advances = [font.getlength(c) + tracking for c in words]
        x = 540 - (sum(advances) - tracking) / 2
        for char, advance in zip(words, advances):
            pen.text((round(x), y), char, font=font, anchor="lm", fill=255)
            x += advance
    for x in (274, 710):
        pen.line((x, 356, x + 96, 356), fill=215)
    shadow = Image.new("RGBA", SIZE, (7, 4, 20, 0))
    shadow.paste((7, 4, 20, 205), (0, 3, 1080, 1923),
                 mask.filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(4)))
    edge = Image.new("RGBA", SIZE)
    edge.paste((166, 133, 226, 175), (0, 2, 1080, 1922), mask)
    silver = Image.new("RGBA", SIZE, (229, 232, 241, 0))
    silver.putalpha(mask)
    return Image.alpha_composite(Image.alpha_composite(shadow, edge), silver)


def overlay(base, frame):
    layer = base.copy()
    layer.putalpha(base.getchannel("A").point(lambda a: a * opacity(frame) / 255))
    return layer


DECODE = "scale=in_color_matrix=bt709:in_range=tv:out_range=full,format=rgb24"
ENCODE = "scale=out_color_matrix=bt709:in_range=full:out_range=tv,format=yuv420p"


def decode_args(movie, frame=None):
    select = "" if frame is None else f"select=eq(n\\,{frame - 44}),"
    return ("-i", movie, "-vf", select + DECODE)


def encode_args(pattern, movie):
    return ("-framerate", "24", "-start_number", "44", "-i", pattern,
               "-vf", ENCODE, "-frames:v", "80", "-an", "-c:v", "libx264", "-preset", "slow",
               "-crf", "18", "-maxrate", "14M", "-bufsize", "28M",
               "-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc",
               "bt709", "-colorspace", "bt709", "-movflags", "+faststart", movie)


def check_parity(frame, source, output):
    delta = [b - a for a, b in zip(ImageStat.Stat(source).mean, ImageStat.Stat(output).mean)]
    mae = ImageStat.Stat(ImageChops.difference(source, output)).mean
    print(f"Frame {frame} RGB signed mean delta={delta} MAE={mae}", flush=True)
    if max(map(abs, delta)) > 5 or max(mae) > 12:
        raise ValueError(f"Color drift at frame {frame}")


def main():
    if (os.getenv("GITHUB_ACTIONS") != "true" or
            os.getenv("GITHUB_EVENT_NAME") != "workflow_dispatch" or
            os.getenv("RUNNER_ENVIRONMENT") != "github-hosted"):
        raise SystemExit("Requires manual dispatch on GitHub-hosted Actions")

    def verify(path):
        data = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-count_frames", "-show_streams",
            "-of", "json", str(path)]))
        stream, = data["streams"]
        expected = dict(codec_type="video", codec_name="h264", width=1080,
                        height=1920, avg_frame_rate="24/1", r_frame_rate="24/1",
                        nb_read_frames="80", pix_fmt="yuv420p", color_space="bt709",
                        color_transfer="bt709", color_primaries="bt709")
        for key, value in expected.items():
            if stream.get(key) != value:
                raise ValueError(f"{path}: {key} expected {value}, got {stream.get(key)}")

    def ffmpeg(*args):
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-n",
                        *args], check=True)

    source = Path("original/shot_302.mp4")
    verify(source)
    base = title()
    output = Path("chapter-302")
    output.mkdir()
    movie = output / source.name
    with TemporaryDirectory() as tmp:
        pattern = Path(tmp) / "%03d.png"
        ffmpeg(*decode_args(source), "-fps_mode", "passthrough", "-start_number", "44", pattern)
        for frame in range(48, 112):
            path = Path(tmp) / f"{frame:03d}.png"
            with Image.open(path) as image:
                result = Image.alpha_composite(image.convert("RGBA"), overlay(base, frame))
            result.convert("RGB").save(path)
        ffmpeg(*encode_args(pattern, movie))
        verify(movie)
        for frame in (46, 118):
            sample = Path(tmp) / f"output_{frame}.png"
            ffmpeg(*decode_args(movie, frame), "-frames:v", "1", "-update", "1", sample)
            with Image.open(Path(tmp) / f"{frame:03d}.png") as original, Image.open(sample) as decoded:
                check_parity(frame, original, decoded)
    for frame in (51, 80, 108):
        proof = output / f"proof_{frame:03d}.png"
        ffmpeg(*decode_args(movie, frame),
               "-frames:v", "1", "-update", "1", proof)
        with Image.open(proof) as image:
            image.verify()


if __name__ == "__main__":
    main()
