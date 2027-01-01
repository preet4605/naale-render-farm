"""Keeps a film's words off the public farm.

  split FULL.json PUBLIC.json SECRET.json NAME   on the phone: takes captions and spoken words out
  merge FILM.json NAME                           on the farm: puts them back from $REEL_WORDS
Prints no words.
"""
import hashlib, json, os, sys

def digest(f): return hashlib.sha256(json.dumps(f, sort_keys=True, ensure_ascii=False).encode()).hexdigest()
def load(p):
    with open(p, encoding="utf-8") as h: return json.load(h)
def save(p, x):
    with open(p, "w", encoding="utf-8") as h: json.dump(x, h, ensure_ascii=False, separators=(",", ":"))

def split(full, public, secret, name):
    f = load(full); want = digest(f); talk = []
    for i, s in enumerate(f["shots"]):
        for j, c in enumerate(s.get("cast", [])):
            for k, t in enumerate(c.get("talk", [])):
                if len(t) == 3: talk.append([i, j, k, t.pop()])
    w = {"film": name, "sha": want, "captions": f.pop("captions", []), "talk": talk}
    save(public, f); save(secret, w)
    print(len(w["captions"]), "captions and", len(talk), "spoken lines taken out")

def merge(path, name):
    w = json.loads(os.environ["REEL_WORDS"]); f = load(path)
    if w["film"] != name: sys.exit("ERROR: the secret words belong to another film")
    for i, j, k, t in w["talk"]: f["shots"][i]["cast"][j]["talk"][k].append(t)
    f["captions"] = w["captions"]
    if digest(f) != w["sha"]: sys.exit("ERROR: the secret words do not fit this film.json")
    save(path, f); print("words added")

{"split": split, "merge": merge}[sys.argv[1]](*sys.argv[2:])
