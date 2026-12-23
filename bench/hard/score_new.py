"""Scores the three objects added for green 0.2. Uses the same method as score.py.

    blender -b --factory-startup --python bench/hard/score_new.py -- NAME=FILE.stl ...
"""
import importlib.util, json, os, sys
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("hard_score", os.path.join(here, "score.py"))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
hyp, TAU = np.hypot, 2 * np.pi


def cap(p):
    x, y, z = p.T
    r, a = hyp(x, y), np.arctan2(y, x)
    turn = np.round(a / (TAU / 24)) * TAU / 24
    groove = hyp(x - 20 * np.cos(turn), y - 20 * np.sin(turn)) < 1.5
    off = (z - 7 - 4 * a / TAU + 2) % 4 - 2
    ridge = (r > 15) & (r < 17) & (z > 2) & (z < 12) & (abs(off) < 0.5 + 0.7 * (r - 15) / 1.5)
    return (z > 0) & (z < 18) & (r < 20) & ~groove & ((r > 16.5) | (z > 15) | ridge)


def stairs(p):
    x, y, z = p.T
    out = (hyp(x, y) < 5) & (z > 0) & (z < 75)
    for n in range(12):
        a, top = n * np.pi / 6, 5 + 5 * n
        u, v = x * np.cos(a) + y * np.sin(a), y * np.cos(a) - x * np.sin(a)
        out |= (u > 0) & (u < 40) & (abs(v) < 6) & (z < top) & (z > top - 3)
        out |= (hyp(u - 37, v) < 1) & (z > top - 1) & (z < top + 15)
    t = np.linspace(0, 11 * np.pi / 6, 700)
    line = np.stack([37 * np.cos(t), 37 * np.sin(t), 20 + 60 * t / TAU], 1)
    near = np.nonzero(abs(hyp(x, y) - 37) < 1.6)[0]
    for part in np.array_split(near, max(1, len(near) // 2000)):
        out[part] |= (((p[part, None] - line) ** 2).sum(-1).min(1)) < 2.25
    return out


def sheet(x, z):
    """Is the point in the bent sheet, seen from the front? Bends are arcs about their centres."""
    c, s = 0.5, 3**0.5 / 2
    lip = (abs(x - 70) < 2) & (z >= 8) & (z < 16)
    r1 = hyp(x - 64, z - 8)
    bend1 = (x >= 64) & (z <= 8) & (abs(r1 - 6) < 2)
    left = 10 * 3**0.5
    base = (x >= left) & (x <= 64) & (abs(z - 2) < 2)
    along, off = x * c + (z - 2) * s, -x * s + (z - 2) * c
    back = (along >= left) & (along < 80) & (abs(off) < 2)
    r2 = hyp(x - left, z - 12)
    bend2 = (x <= left) & (along <= left) & (abs(r2 - 10) < 2)
    return lip | bend1 | base | back | bend2


def stand(p):
    x, y, z = p.T
    along = (x - 25) * 0.5 + (z - 45.3) * 3**0.5 / 2
    off = -(x - 25) * 3**0.5 / 2 + (z - 45.3) * 0.5
    hole = (hyp(along, y) < 8) & (abs(off) < 4)
    screws = (hyp(x - 40, abs(y) - 20) < 2.5) & (z < 5)
    return sheet(x, z) & (abs(y) < 30) & ~hole & ~screws


def fades(p):
    r, z = hyp(p[:, 0], p[:, 1]), p[:, 2]
    return ~((r > 14.5) & (r < 16.9) & (z > 1.5) & (z < 12.5)) & ~((z > 17) & (r < 17))


m.OBJECTS.update({
    "cap": dict(truth=cap, box=[[-19.94, -19.94, 0], [19.94, 19.94, 18]], shells=1, band=0.15, zones=[
        ("whole", [-21, -21, -1], [21, 21, 19], 0.005, fades),
        ("grooves", [-20.5, -20.5, 0], [20.5, 20.5, 18], 0.02, lambda p: hyp(p[:, 0], p[:, 1]) > 18),
        ("thread", [-16.4, -16.4, 5], [16.4, 16.4, 9], 0.03, lambda p: abs(hyp(p[:, 0], p[:, 1]) - 15.7) < 0.6)]),
    "stairs": dict(truth=stairs, box=[[-40, -40, 0], [40, 40, 76.5]], shells=1, band=0.2, zones=[
        ("whole", [-41, -41, -1], [41, 41, 78], 0.005, None),
        ("steps", [-40, -40, 0], [40, 40, 62], 0.01, lambda p: hyp(p[:, 0], p[:, 1]) > 6),
        ("posts and rail", [-39, -39, 4], [39, 39, 77], 0.02, lambda p: abs(hyp(p[:, 0], p[:, 1]) - 37) < 1.8)]),
    "stand": dict(truth=stand, box=[[5.32, -30, 0], [72, 30, 72.28]], shells=1, band=0.2, zones=[
        ("whole", [4, -31, -1], [73, 31, 73], 0.005, None),
        ("sheet", [4, -30, -1], [73, 30, 73], 0.01, lambda p: near_sheet(p)),
        ("cable hole", [14, -9, 34], [36, 9, 56], 0.02, lambda p: near_sheet(p, 1.8)),
        ("base holes", [36, -24, 0.1], [44, 24, 3.9], 0.02, lambda p: abs(abs(p[:, 1]) - 20) < 4)]),
})


def near_sheet(p, room=3.0):
    along, off = p[:, 0] * 0.5 + (p[:, 2] - 2) * 3**0.5 / 2, -p[:, 0] * 3**0.5 / 2 + (p[:, 2] - 2) * 0.5
    return ((abs(off) < room) & (along > 15)) | (p[:, 2] < 5) | (p[:, 0] > 66)


def engraving(path):
    """The letters are gaps in the material just below the top."""
    t, bad = m.load(path), []
    step = 0.2
    g = np.arange(-15, 15.1, step)
    h = np.arange(-7, 7.1, step)
    q = np.stack(np.meshgrid(g, h), -1).reshape(-1, 2)
    n, k = len(g), len(h)
    solid = m.inside(t, np.column_stack([q, np.full(len(q), 17.7)])).reshape(k, n)
    deep = m.inside(t, np.column_stack([q, np.full(len(q), 17.1)])).reshape(k, n)
    if solid.all():
        return ["no engraving"], {}
    y, x = np.nonzero(~solid)
    x0, x1, y0, y1 = g[x.min()], g[x.max()], h[y.min()], h[y.max()]
    need = lambda ok, msg: None if ok else bad.append(msg)
    need(19.3 <= x1 - x0 + step <= 28.7, f"text is {x1 - x0 + step:.1f} wide")
    need(7.4 <= y1 - y0 + step <= 8.7, f"text is {y1 - y0 + step:.1f} high")
    need(abs(x0 + x1) < 2 and abs(y0 + y1) < 2, "text is off centre")
    need(deep.all(), "text is cut too deep")
    marks = [c for c in m.islands(~solid) if c > 12]
    need(len(marks) == 4, f"{len(marks)} separate letters, expected 4")
    # The closed loops of O and P must both be in the left half, or the word is mirrored.
    left, right = solid.copy(), solid.copy()
    half = n // 2
    loops = lambda s: len([c for c in m.islands(s) if c > 4]) - 1
    need(loops(solid) == 2, f"{loops(solid)} closed loops in the letters, expected 2")
    left[:, half:] = True
    right[:, :half] = True
    need(loops(left) == 2 and loops(right) == 0, "the word does not read from left to right")
    return bad, {"text": [round(float(v), 1) for v in (x0, x1, y0, y1)]}


if __name__ == "__main__":
    for arg in sys.argv[sys.argv.index("--") + 1:]:
        name, path = arg.split("=", 1)
        s = m.score(name, path)
        if name == "cap" and "bodies" in s:
            bad, extra = engraving(path)
            s["failed"] += bad
            s["pass"] = not s["failed"]
            s["wrong_percent"].update(extra)
        print("SCORE", json.dumps({"object": name, "file": path, **s}), flush=True)
