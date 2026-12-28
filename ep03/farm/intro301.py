"""Standalone Option A intro treatment for shot 301."""
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont, ImageStat

SIZE = (1080, 1920)
FRAME_COUNT = 44
FONTS = Path("/usr/share/fonts/truetype/dejavu")
EYES_PATH = Path("ep03/farm/ep02_eyes.png")
FLASH_COLOR = (155, 215, 255)
DECODE = "scale=in_color_matrix=bt709:in_range=tv:out_range=full,format=rgb24"
ENCODE = "scale=out_color_matrix=bt709:in_range=full:out_range=tv,format=yuv420p"


def opacity(frame):
    if 15 <= frame <= 19:
        t = (frame - 15) / 5.0
    elif 20 <= frame <= 36:
        t = 1.0
    elif 37 <= frame <= 42:
        t = (42 - frame) / 5.0
    else:
        return 0
    t = max(0.0, min(1.0, t))
    return round(255 * t * t * (3 - 2 * t))


def zoom_eyes(eyes_img, zoom):
    crop_w = round(SIZE[0] / zoom)
    crop_h = round(SIZE[1] / zoom)
    left = max(0, min(SIZE[0] - crop_w, round(540 - crop_w / 2.0)))
    top = max(0, min(SIZE[1] - crop_h, round(490 - crop_h / 2.0)))
    return eyes_img.crop((left, top, left + crop_w, top + crop_h)).resize(
        SIZE, Image.Resampling.LANCZOS
    )


def title():
    mask = Image.new("L", SIZE)
    pen = ImageDraw.Draw(mask)
    earlier_bounds = None
    for words, filename, size, tracking, y in [
        ("QUANTUMANIA", "DejaVuSerif.ttf", 44, 7, 282),
        ("EARLIER", "DejaVuSerif-Bold.ttf", 62, 5, 356),
    ]:
        path = FONTS / filename
        if not path.is_file():
            raise FileNotFoundError(path)
        font = ImageFont.truetype(str(path), size)
        advances = [font.getlength(c) + tracking for c in words]
        word_width = sum(advances) - tracking
        start_x = 540 - word_width / 2
        if words == "EARLIER":
            earlier_bounds = (start_x, start_x + word_width)
        x = start_x
        for char, advance in zip(words, advances):
            pen.text((round(x), y), char, font=font, anchor="lm", fill=255)
            x += advance
    word_left, word_right = earlier_bounds
    gap = 30
    rule_len = 96
    pen.line((round(word_left - gap - rule_len), 356, round(word_left - gap), 356), fill=215)
    pen.line((round(word_right + gap), 356, round(word_right + gap + rule_len), 356), fill=215)
    shadow = Image.new("RGBA", SIZE, (7, 4, 20, 0))
    shadow.paste(
        (7, 4, 20, 205),
        (0, 3, 1080, 1923),
        mask.filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(4)),
    )
    edge = Image.new("RGBA", SIZE)
    edge.paste((166, 133, 226, 175), (0, 2, 1080, 1922), mask)
    silver = Image.new("RGBA", SIZE, (229, 232, 241, 0))
    silver.putalpha(mask)
    return Image.alpha_composite(Image.alpha_composite(shadow, edge), silver)


def overlay(base, frame):
    layer = base.copy()
    alpha = opacity(frame)
    layer.putalpha(base.getchannel("A").point(lambda a: a * alpha / 255))
    return layer


def decode_args(movie, frame=None):
    select = "" if frame is None else f"select=eq(n\\,{frame}),"
    return ("-i", movie, "-vf", select + DECODE)


def encode_args(pattern, movie):
    return (
        "-framerate", "24", "-start_number", "0", "-i", pattern,
        "-vf", ENCODE, "-frames:v", str(FRAME_COUNT), "-an", "-c:v", "libx264",
        "-preset", "slow", "-crf", "18", "-maxrate", "14M", "-bufsize", "28M",
        "-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709",
        "-colorspace", "bt709", "-movflags", "+faststart", movie,
    )


def check_parity(frame, source, output):
    delta = [b - a for a, b in zip(ImageStat.Stat(source).mean, ImageStat.Stat(output).mean)]
    mae = ImageStat.Stat(ImageChops.difference(source, output)).mean
    print(f"Frame {frame} RGB signed mean delta={delta} MAE={mae}", flush=True)
    if max(map(abs, delta)) > 5 or max(mae) > 12:
        raise ValueError(f"Color drift at frame {frame}")


def main():
    if (
        os.getenv("GITHUB_ACTIONS") != "true"
        or os.getenv("GITHUB_EVENT_NAME") != "workflow_dispatch"
        or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted"
    ):
        raise SystemExit("Requires manual dispatch on GitHub-hosted Actions")

    def verify(path):
        data = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-count_frames", "-show_streams",
            "-of", "json", str(path),
        ]))
        stream, = data["streams"]
        expected = dict(
            codec_type="video",
            codec_name="h264",
            width=1080,
            height=1920,
            avg_frame_rate="24/1",
            r_frame_rate="24/1",
            nb_read_frames=str(FRAME_COUNT),
            pix_fmt="yuv420p",
            color_space="bt709",
            color_transfer="bt709",
            color_primaries="bt709",
        )
        for key, value in expected.items():
            if stream.get(key) != value:
                raise ValueError(f"{path}: {key} expected {value}, got {stream.get(key)}")

    def ffmpeg(*args):
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-n", *args], check=True)

    source = Path("original/shot_301.mp4")
    verify(source)
    with Image.open(EYES_PATH) as raw_eyes:
        if raw_eyes.size != SIZE:
            raise ValueError(f"{EYES_PATH}: expected size {SIZE}, got {raw_eyes.size}")
        eyes_img = raw_eyes.convert("RGB")

    flash_layer = Image.new("RGB", SIZE, FLASH_COLOR)
    base = title()
    output = Path("intro-301")
    output.mkdir()
    movie = output / source.name

    with TemporaryDirectory() as tmp:
        pattern = Path(tmp) / "%03d.png"
        ffmpeg(*decode_args(source), "-fps_mode", "passthrough", "-start_number", "0", pattern)

        for frame in range(0, 12):
            u = frame / 11.0
            zoom = 1.0 + 1.85 * (u * u)
            zoom_eyes(eyes_img, zoom).save(Path(tmp) / f"{frame:03d}.png")

        Image.blend(zoom_eyes(eyes_img, 2.85), flash_layer, 0.58).save(Path(tmp) / "012.png")

        frame13_path = Path(tmp) / "013.png"
        with Image.open(frame13_path) as orig_13:
            Image.blend(orig_13.convert("RGB"), flash_layer, 0.42).save(frame13_path)

        for frame in range(15, 43):
            path = Path(tmp) / f"{frame:03d}.png"
            with Image.open(path) as image:
                result = Image.alpha_composite(image.convert("RGBA"), overlay(base, frame))
            result.convert("RGB").save(path)

        ffmpeg(*encode_args(pattern, movie))
        verify(movie)

        frame = 43
        sample = Path(tmp) / f"output_{frame}.png"
        ffmpeg(*decode_args(movie, frame), "-frames:v", "1", "-update", "1", sample)
        with Image.open(Path(tmp) / f"{frame:03d}.png") as orig_43, Image.open(sample) as decoded_43:
            check_parity(frame, orig_43, decoded_43)

    for frame in (0, 10, 12, 24, 43):
        proof = output / f"proof_{frame:03d}.png"
        ffmpeg(*decode_args(movie, frame), "-frames:v", "1", "-update", "1", proof)
        with Image.open(proof) as image:
            image.verify()


if __name__ == "__main__":
    main()
