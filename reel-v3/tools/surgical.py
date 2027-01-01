#!/usr/bin/env python3
"""Stdlib-only surgical editor and piece-diff helper for reel-engine film.json files.

Usage:
  surgical.py list  <film.json>
  surgical.py diff  <old_film.json> <new_film.json>
  surgical.py patch <film.json> <shot_id> <patch.json> [--out PATH] [--allow-len]
"""
import copy, hashlib, json, os, sys


def die(msg):
    sys.exit("ERROR: " + msg)


def strip_comments(s):
    out, i, q = [], 0, False
    while i < len(s):
        c = s[i]
        if q:
            out.append(c)
            if c == "\\":
                i += 1
                out.append(s[i])
            elif c == '"':
                q = False
        elif c == '"':
            q = True
            out.append(c)
        elif s.startswith("//", i):
            while i < len(s) and s[i] != "\n":
                i += 1
            continue
        elif c in "]}":
            j = len(out) - 1
            while j >= 0 and out[j].isspace():
                j -= 1
            if j >= 0 and out[j] == ",":
                out.pop(j)
            out.append(c)
        else:
            out.append(c)
        i += 1
    return "".join(out)


def load_film(path):
    if not os.path.exists(path):
        die(f"no such file: {path}")
    with open(path, encoding="utf-8") as fh:
        return json.loads(strip_comments(fh.read()))


def active(f, a, b):
    return {
        k: [c for c in f.get(k, []) if c["t"][0] < b and c["t"][1] > a]
        for k in ("overlay", "titles", "captions")
    }


def shot_bounds(f):
    fps = f.get("fps", 24)
    t = 0.0
    out = []
    for i, shot in enumerate(f.get("shots", [])):
        a = round(t * fps)
        t += float(shot["len"])
        b = round(t * fps)
        sid = str(shot.get("id", i + 1))
        out.append((i, a, b, sid, shot))
    return out, round(t * fps), fps


def cue_hashes(f, base_dir):
    res = {}
    for k, v in f.get("cues", {}).items():
        p = os.path.join(base_dir, v)
        if os.path.isfile(p):
            with open(p, "rb") as fh:
                res[k] = hashlib.sha256(fh.read()).hexdigest()
        else:
            res[k] = f"missing:{v}"
    return res


def piece_keys(f, base_dir):
    common = {
        k: v
        for k, v in f.items()
        if k in ("size", "render", "fps", "look", "materials", "models", "sharp", "fast", "images", "caption_style")
    }
    cue = cue_hashes(f, base_dir)
    bounds, total_frames, fps = shot_bounds(f)
    n = max(1, int(fps * 2))
    pieces = {}
    order = []
    for i, a, b, sid, shot in bounds:
        b = min(b, total_frames)
        who = {
            c["who"]: f["cast"][c["who"]]
            for c in shot.get("cast", [])
            if isinstance(c, dict) and "who" in c and c["who"] in f.get("cast", {})
        }
        places = f.get("places", {})
        pl = places.get(shot["place"]) if "place" in shot else next(iter(places.values()), None)
        for s in range(a, b, n):
            e = min(b, s + n)
            payload = [common, shot, a, who, pl, cue, s, e, active(f, s / fps, e / fps)]
            key = hashlib.sha256(json.dumps(payload, sort_keys=True).encode()).hexdigest()[:20]
            pieces[(s, e, sid)] = key
            order.append((s, e, sid, i + 1))
    return pieces, order, total_frames, fps


def cmd_list(path):
    f = load_film(path)
    bounds, total_frames, fps = shot_bounds(f)
    print(f"{'idx':>3}  {'id':<20}  {'frames':<11}  {'len_s':>6}  {'place':<16}  cast")
    print("-" * 80)
    for i, a, b, sid, shot in bounds:
        place = str(shot.get("place", "-"))
        cast = ",".join(
            c["who"] if isinstance(c, dict) and "who" in c else str(c)
            for c in shot.get("cast", [])
        ) or "-"
        print(f"{i + 1:>3}  {sid:<20}  {a:04d}-{b:04d}   {float(shot['len']):>6.2f}  {place:<16}  {cast}")
    print("-" * 80)
    print(f"{len(bounds)} shots, {total_frames} frames ({total_frames / fps:.2f} s @ {fps:g} fps)")


def cmd_diff(old_path, new_path):
    old_f = load_film(old_path)
    new_f = load_film(new_path)
    old_p, _, old_total, old_fps = piece_keys(old_f, os.path.dirname(os.path.abspath(old_path)))
    new_p, new_order, new_total, new_fps = piece_keys(new_f, os.path.dirname(os.path.abspath(new_path)))

    old_keys = set(old_p.values())
    changed_pieces = []
    changed_shots = []
    seen_shots = set()
    for s, e, sid, idx in new_order:
        if new_p[(s, e, sid)] not in old_keys:
            changed_pieces.append((s, e, sid, idx))
            if sid not in seen_shots:
                seen_shots.add(sid)
                changed_shots.append(sid)

    if old_total != new_total or old_fps != new_fps:
        print(f"TIMELINE: {old_total} frames @ {old_fps:g} fps -> {new_total} frames @ {new_fps:g} fps")

    if not changed_pieces:
        print("No changed pieces.")
        return

    print(f"{len(changed_pieces)} changed piece(s) across {len(changed_shots)} shot(s):")
    for s, e, sid, idx in changed_pieces:
        print(f"  shot {idx:>2}  {sid:<20}  {s:04d}-{e:04d}  ({e - s} frames)")
    print(f"--only {','.join(changed_shots)}")


def merge_dict(base, patch):
    out = copy.deepcopy(base)
    for k, v in patch.items():
        if v is None:
            out.pop(k, None)
        elif isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = merge_dict(out[k], v)
        else:
            out[k] = copy.deepcopy(v)
    return out


def cmd_patch(film_path, shot_id, patch_path, out_path=None, allow_len=False):
    f = load_film(film_path)
    patch = load_film(patch_path)
    if not isinstance(patch, dict):
        die("patch.json must be a JSON object")

    shots = f.get("shots", [])
    idx = next((i for i, s in enumerate(shots) if str(s.get("id", i + 1)) == shot_id), None)
    if idx is None and shot_id.isdigit():
        n = int(shot_id)
        if 1 <= n <= len(shots):
            idx = n - 1
    if idx is None:
        die(f"shot not found: {shot_id}")

    old_shot = shots[idx]
    if "len" in patch and patch["len"] != old_shot.get("len") and not allow_len:
        die(
            f"refusing to change shot '{shot_id}' len from {old_shot.get('len')} to {patch['len']} "
            "(pass --allow-len to override)"
        )

    shots[idx] = merge_dict(old_shot, patch)
    target = out_path or film_path
    parent = os.path.dirname(os.path.abspath(target))
    if parent:
        os.makedirs(parent, exist_ok=True)
    with open(target, "w", encoding="utf-8") as fh:
        json.dump(f, fh, indent=2, ensure_ascii=False)
        fh.write("\n")
    print(f"patched shot {idx + 1} ({shots[idx].get('id', idx + 1)}) -> {target}")


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    cmd = a[0]
    if cmd == "list":
        if len(a) != 2:
            sys.exit(__doc__)
        cmd_list(a[1])
    elif cmd == "diff":
        if len(a) != 3:
            sys.exit(__doc__)
        cmd_diff(a[1], a[2])
    elif cmd == "patch":
        out_path = None
        allow_len = False
        pos = []
        i = 1
        while i < len(a):
            tok = a[i]
            if tok == "--out":
                if i + 1 >= len(a):
                    die("--out needs a path")
                out_path = a[i + 1]
                i += 2
            elif tok == "--allow-len":
                allow_len = True
                i += 1
            else:
                pos.append(tok)
                i += 1
        if len(pos) != 3:
            sys.exit(__doc__)
        cmd_patch(pos[0], pos[1], pos[2], out_path=out_path, allow_len=allow_len)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
