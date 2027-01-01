#!/usr/bin/env python3
"""Shows whether a change to the engine has altered how any existing film looks.

  python3 tools/guard.py save     BEFORE the change: draws one picture of every shot of the examples and tests
  python3 tools/guard.py check    AFTER building: draws them again and names every picture that changed
A film of your own can be added to both: python3 tools/guard.py save myfilm/film.json
Ends with 1 if something changed. Never run "save" after the change: that would hide what it broke."""
import glob, os, sys

TOOLS = os.path.dirname(os.path.abspath(__file__))
ENGINE = os.path.dirname(TOOLS)
OUT = os.path.join(ENGINE, "guard")
sys.path.insert(0, TOOLS)
import film as F
import numpy as np
from PIL import Image


def films(extra):
    own = sorted(glob.glob(os.path.join(ENGINE, "examples", "*", "film.json")) + glob.glob(os.path.join(ENGINE, "tests", "*", "*.json")))
    return own + [os.path.abspath(p) for p in extra]


def pictures(path):
    """(name, picture) for the middle of every shot."""
    q = F.load(path)
    name = os.path.relpath(path, ENGINE).replace(os.sep, "__").replace("..", "up")[:-len(".json")]
    size = F.small(q, 270)
    for i, (a, b, _) in enumerate(q["shots"]): yield f"{name}__{i + 1}.png", F.one(q, (a + b) // 2, size)


def main():
    a = sys.argv[1:]
    if a[:1] == ["save"]:
        os.makedirs(OUT, exist_ok=True)
        for old in glob.glob(os.path.join(OUT, "*.png")): os.remove(old)
        n = 0
        for path in films(a[1:]):
            for name, pic in pictures(path): pic.save(os.path.join(OUT, name)); n += 1
        print(f"saved {n} pictures in {OUT}. Now make your change, run sh build.sh, then: python3 tools/guard.py check")
        return 0
    if a[:1] == ["check"]:
        if not glob.glob(os.path.join(OUT, "*.png")): sys.exit("nothing saved yet: run \"python3 tools/guard.py save\" with the engine as it was BEFORE your change")
        same, changed, new, seen = 0, [], [], set()
        for path in films(a[1:]):
            for name, pic in pictures(path):
                seen.add(name)
                was = os.path.join(OUT, name)
                if not os.path.exists(was): new.append(name); continue
                with Image.open(was) as im: before = np.asarray(im.convert("RGB"))
                if before.shape == (pic.height, pic.width, 3) and np.array_equal(before, np.asarray(pic)): same += 1
                else: changed.append(name); pic.save(os.path.join(OUT, name[:-4] + ".now"), "PNG")
        lost = [os.path.basename(p) for p in glob.glob(os.path.join(OUT, "*.png")) if os.path.basename(p) not in seen]
        for name in new: print("NOT SAVED BEFORE:", name)
        for name in lost: print("GONE:", name)
        for name in changed: print(f"CHANGED: {name}   (before: guard/{name}, now: guard/{name[:-4]}.now)")
        print(f"{same} the same, {len(changed)} changed, {len(lost)} gone, {len(new)} not saved before")
        if changed or lost: print("The change altered films that already worked. Put the old behaviour back before going on."); return 1
        return 0
    sys.exit(__doc__)


if __name__ == "__main__": sys.exit(main())
