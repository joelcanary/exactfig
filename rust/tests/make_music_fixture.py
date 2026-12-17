"""Write rust/tests/fixtures/music.txt: what exactfig.music.smf and exactfig.music.theory (the Python oracle) give, one
case per line. rust/tests/music_oracle.rs must agree on every line.

  smf  <title hex> <text hex> <copyright hex> <bpm> <beats> <unit> <length> <tracks> = <file hex>
       tracks: name_hex/channel/program(-1 = none)/volume/pan/t:d:n:v,t:d:n:v,…  joined by '|' ('-' = none)
  harm <mode> <skeleton d,d,…> <cadences bar:r.r;…> = <roots> <skeleton>
  voice <prev p,p,… or -> <pcs> <lo> <hi> = <count> <best or ERR>
  score <prev> <cur> = <score>
  src  <source> <slots> <bars> <name=value,… or -> = <skeleton> <feature> <perc> <dyn> <mask acc> <mask bass> <mask feature>
       feature t:i,…  perc t:n:v,…  dyn d,…  with t and d as IEEE 754 bit patterns; masks as 0/1; '-' = absent or empty

Run from the repository root:  python rust/tests/make_music_fixture.py
"""
import os
import random
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.music import smf, sources, theory  # noqa: E402


def hx(text):
    return text.encode("utf-8").hex() or "-"


def ints(xs):
    return ",".join(str(x) for x in xs) or "-"


NAMES = ["Melody", "Bass", "Pad", "ñandú", "漢字 bells", "", "x" * 70, "Percussion"]


def fb(x):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", float(x)))[0]


# arguments at the edges of each source's schema, and inside it
SRC_ARGS = {
    "pisano": [{"m": 12}, {"m": 1, "start": 5}, {"start": 100000}, {"m": 1000, "start": 0}],
    "phyllotaxis": [{"alpha": 0.25}, {"alpha": 1}, {"alpha": 0}, {"alpha": 0.6180339887498949}],
    "bresenham": [{"k": 0}, {"k": 64, "m": 1}, {"k": 3, "m": 7}],
    "koch": [{"level": 0}, {"level": 1}, {"level": 5}],
    "kepler": [{"e": 0}, {"e": 0.95}, {"e": 0.3}],
    "token_bucket": [{"C": 0}, {"C": 0.5, "r": 0}, {"C": 64, "r": 8}, {"C": 2.5, "r": 0.3}, {"r": 1}],
    "free_fall": [{"g": 0.1}, {"g": 100}, {"g": 9.81}],
    "nautilus": [{"turns": 1}, {"turns": 16}, {"turns": 3}],
    "sandpile": [{"n": 1}, {"n": 2}, {"n": 64}, {"n": 5}],
    "packard": [{"gens": 1}, {"gens": 2}, {"gens": 128}],
}


def src_line(name, slots, bars, args):
    d = sources.SOURCES[name](slots, bars, **args)
    a = ",".join(f"{k}={v!r}" for k, v in args.items()) or "-"
    feat = ",".join(f"{fb(t)}:{i}" for t, i in d.get("feature", [])) or "-"
    perc = ",".join(f"{fb(t)}:{n}:{v}" for t, n, v in d.get("perc", [])) or "-"
    dyn = ",".join(fb(x) for x in d["dyn"]) if "dyn" in d else "-"
    mask = d.get("mask", {})
    m = [("".join("1" if x else "0" for x in mask[k]) if k in mask else "-") for k in ("acc", "bass", "feature")]
    return f"src {name} {slots} {bars} {a} = {ints(d['skeleton'])} {feat} {perc} {dyn} {' '.join(m)}"


def main():
    rnd = random.Random(20261217)
    out = []
    for case in range(400):
        length = rnd.choice([1920 * 8, 1440 * 12, 1920 * 16, 960, 7])
        tracks = []
        for _ in range(rnd.randint(0, 7)):
            notes = []
            for _ in range(rnd.randint(0, 40)):
                t = rnd.randint(0, length + 50)
                d = rnd.choice([-5, 0, 1, 10, 240, 480, 960, length])
                notes.append((t, d, rnd.randint(-20, 150), rnd.randint(-10, 140)))
            tracks.append(dict(name=rnd.choice(NAMES), channel=rnd.randint(0, 20), program=rnd.choice([None, 0, 48, 130, 73]),
                               volume=rnd.randint(-5, 140), pan=rnd.randint(-5, 140), notes=notes))
        title = rnd.choice(["Untitled", "Pisano · day", "漢字", "", "a" * 64])
        text = rnd.choice(["pisano (exactfig)", "é", "", "x" * 200])
        cpr = rnd.choice(["", "(c) Joel", "© 2026 ñ", "漢"])
        bpm, beats, unit = rnd.randint(30, 220), rnd.choice([3, 4, 6]), rnd.choice([2, 4, 8])
        b = smf.encode(title=title, text=text, bpm=bpm, beats_per_bar=beats, beat_unit=unit, length_ticks=length,
                       tracks=tracks, copyright=cpr or None)
        tr = "|".join(f"{hx(t['name'])}/{t['channel']}/{-1 if t['program'] is None else t['program']}/{t['volume']}/{t['pan']}/"
                      + (",".join(f"{a}:{d}:{n}:{v}" for a, d, n, v in t["notes"]) or "-") for t in tracks) or "-"
        out.append(f"smf {hx(title)} {hx(text)} {hx(cpr)} {bpm} {beats} {unit} {length} {tr} = {b.hex()}")
    for case in range(600):
        mode = rnd.choice(list(theory.MODES))
        n = rnd.randint(1, 40)
        skel = [rnd.randint(-9, 16) for _ in range(n)]
        half, pre = theory.CADENCE[mode]
        cad = {0: [0]}
        for bb in range(1, n):
            x = rnd.random()
            if x < 0.15:
                cad[bb] = half
            elif x < 0.25:
                cad[bb] = pre
            elif x < 0.32:
                cad[bb] = [0]
            elif x < 0.36:
                cad[bb] = [rnd.randint(0, 6), rnd.randint(0, 6)]
        roots, sk = theory.harmonize(mode, skel, cad)
        cs = ";".join(f"{k}:{'.'.join(map(str, v))}" for k, v in sorted(cad.items()))
        out.append(f"harm {mode} {ints(skel)} {cs} = {ints(roots)} {ints(sk)}")
    for case in range(500):
        mode = rnd.choice(list(theory.MODES))
        sc = theory.MODES[mode]
        tonic = rnd.randint(36, 84)
        pcs = theory.chord_pcs(sc, tonic % 12, rnd.randint(0, 6), rnd.random() < 0.5)
        lo, hi = tonic - 19, tonic + 2
        if rnd.random() < 0.1:
            hi = lo + rnd.randint(0, 6)
        prev = None if rnd.random() < 0.3 else sorted(rnd.sample(range(lo - 3, hi + 3), 4))
        cnt = len(theory.voicings(pcs, lo, hi, 4))
        try:
            best = ints(theory.best_voicing(prev, pcs, lo, hi, 4))
        except ValueError:
            best = "ERR"
        out.append(f"voice {ints(prev) if prev else '-'} {ints(pcs)} {lo} {hi} = {cnt} {best}")
    for case in range(300):
        prev = [rnd.randint(30, 80) for _ in range(4)]
        cur = [p + rnd.choice([-12, -7, -5, -2, -1, 0, 0, 1, 2, 5, 7, 12]) for p in prev]
        out.append(f"score {ints(prev)} {ints(cur)} = {theory.voice_leading_score(prev, cur, 4)}")
    for name in sources.SOURCES:
        for bars in (8, 13, 16, 24, 33, 64):
            for pb in (1, 2):
                out.append(src_line(name, bars * pb, bars, {}))
        for args in SRC_ARGS.get(name, []):
            for bars, pb in ((8, 2), (17, 1), (64, 2)):
                out.append(src_line(name, bars * pb, bars, args))
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "music.txt")
    with open(path, "w", encoding="ascii", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(len(out), "cases ->", path)


if __name__ == "__main__":
    main()
