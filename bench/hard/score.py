"""Scores the harder objects. Uses only numpy, and nothing from green.

Each object is written here a second time as a plain inside/outside formula. Random points are tested
against the model; points closer than BAND to the ideal surface are skipped.

    blender -b --factory-startup --python bench/hard/score.py -- NAME=FILE.stl ...
"""
import json, os, sys
import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from score import load, shells

BAND = 0.3
hyp = np.hypot


def pipe(p, r):
    x, y, z = p.T
    a = (z <= 20) & (hyp(x, y) < r)
    b = (z > 20) & (x < 30) & (hyp(hyp(x - 30, z - 20) - 30, y) < r)
    c = (x >= 30) & (z > 20) & (hyp(y, z - 50) < r)
    return a | b | c


def elbow(p):
    x, y, z = p.T
    ends = (z > 0) & (x < 50)
    f1 = (z < 5) & (hyp(x, y) < 22)
    f2 = (x > 45) & (hyp(y, z - 50) < 22)
    k = 17 / 2**0.5
    h1 = (z < 6) & (hyp(abs(x) - k, abs(y) - k) < 2.5)
    h2 = (x > 44) & (hyp(abs(y) - k, abs(z - 50) - k) < 2.5)
    return (pipe(p, 12) | f1 | f2) & ends & ~pipe(p, 9) & ~h1 & ~h2


def hinge(p):
    x, y, z = p.T
    r = hyp(x, z - 5)
    k = np.floor((y + 30) / 12.1)
    on = ((y + 30) - 12.1 * k < 11.6) & (abs(y) < 30)
    left, right = on & (k % 2 == 0), on & (k % 2 == 1)
    low = (z > 0) & (z < 3)
    leaf = low & (abs(x) > 6) & (abs(x) < 35) & (abs(y) < 30) & ~(hyp(abs(x) - 22, abs(y) - 18) < 2)
    a = left & ((r < 5) | (low & (x < 0) & (x > -6.01)))
    b = right & ((r < 5) | (low & (x > 0) & (x < 6.01))) & (r > 2.5)
    return leaf | a | b | ((r < 2) & (abs(y) < 30))


def bolt(p):
    x, y, z = p.T
    r = hyp(x, y)
    head = (z > 0) & (z < 6.4) & (abs(y) < 8.5) & (abs(x) * 3**0.5 / 2 + abs(y) / 2 < 8.5)
    plain = (z >= 6.4) & (z < 14) & (r < 5)
    off = (z - 20 - 3 * np.arctan2(y, x) / (2 * np.pi) + 1.5) % 3 - 1.5
    ridge = (r < 5) & (abs(off) < 1.2 - 0.6 * (r - 3.5))
    return head | plain | ((z >= 14) & (z < 40) & ((r < 3.5) | ridge))


def circle(a, b, c):
    m = 2 * np.array([[b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]], float)
    o = np.linalg.solve(m, [np.dot(b, b) - np.dot(a, a), np.dot(c, c) - np.dot(a, a)])
    return o, np.linalg.norm(np.subtract(a, o))


def impeller(p):
    x, y, z = p.T
    r = hyp(x, y)
    o, big = circle((10, 0), (24, -5), (33, -18))
    ang = lambda q: np.arctan2(q[1] - o[1], q[0] - o[0])
    a0, a1 = ang((10, 0)), ang((33, -18))
    blade = np.zeros(len(p), bool)
    for i in range(8):
        t = i * np.pi / 4
        u, v = x * np.cos(t) + y * np.sin(t), y * np.cos(t) - x * np.sin(t)
        a = np.arctan2(v - o[1], u - o[0])
        blade |= (abs(hyp(u - o[0], v - o[1]) - big) < 1) & (a < max(a0, a1)) & (a > min(a0, a1))
    blade &= (z > 0) & (z < 16 - 7 * (r - 10) / 28)
    return (((z > 0) & (z < 3) & (r < 40)) | ((z > 0) & (z < 18) & (r < 10)) | blade) & (r > 3)


def nameplate(p):
    x, y, z = p.T
    edge = np.maximum(abs(x) - 41, 0), np.maximum(abs(y) - 11, 0)
    d = hyp(*edge) + np.minimum(np.maximum(abs(x) - 41, abs(y) - 11), 0) - 4
    return (z > 0) & (d < 0) & ((z < 3) | ((z < 4.5) & (d > -2))) & ~((hyp(x + 37, y) < 2.5) & (z < 3.01))


# Zones: name, low corner, high corner, most mismatches allowed, extra condition.
OBJECTS = {
    "elbow": dict(truth=elbow, box=[[-22, -22, 0], [50, 22, 72]], shells=1, zones=[
        ("whole", [-23, -23, -1], [51, 23, 73], 0.005, None),
        ("bore", [-13, -10, 0], [50, 10, 63], 0.01, lambda p: pipe(p, 9)),
        ("bottom flange holes", [-16, -16, 0], [16, 16, 5], 0.02, lambda p: hyp(p[:, 0], p[:, 1]) > 12.5),
        ("side flange holes", [45, -16, 34], [50, 16, 66], 0.02, lambda p: hyp(p[:, 1], p[:, 2] - 50) > 12.5)]),
    "hinge": dict(truth=hinge, box=[[-35, -30, 0], [35, 30, 10]], shells=2, zones=[
        ("whole", [-36, -31, -1], [36, 31, 11], 0.005, None),
        ("barrel", [-6, -30, 0], [6, 30, 10], 0.015, None),
        ("space round the pin", [-2.6, -17.5, 2.4], [2.6, 17.5, 7.6], 0.03, lambda p: abs(hyp(p[:, 0], p[:, 2] - 5) - 2.25) < 0.2)], band=0.12),
    "bolt": dict(truth=bolt, box=[[-9.815, -8.5, 0], [9.815, 8.5, 40]], shells=1, zones=[
        ("whole", [-11, -9.5, -1], [11, 9.5, 13.9], 0.01, None),
        ("thread", [-5.5, -5.5, 17.5], [5.5, 5.5, 36.5], 0.03, None),
        ("ridge", [-5, -5, 17.5], [5, 5, 36.5], 0.06, lambda p: abs(hyp(p[:, 0], p[:, 1]) - 4.25) < 0.5)], band=0.2),
    "impeller": dict(truth=impeller, box=[[-40, -40, 0], [40, 40, 18]], shells=1, zones=[
        ("whole", [-41, -41, -1], [41, 41, 19], 0.005, None),
        ("blades", [-36, -36, 3.4], [36, 36, 16], 0.015, lambda p: (hyp(p[:, 0], p[:, 1]) > 11) & (hyp(p[:, 0], p[:, 1]) < 36))]),
    "nameplate": dict(truth=nameplate, box=[[-45, -15, 0], [45, 15, 4.5]], shells=1, zones=[
        ("base", [-46, -16, -1], [46, 16, 2.9], 0.005, None),
        ("border", [-46, -16, 3.1], [46, 16, 5.5], 0.01, lambda p: (abs(p[:, 0] - 6) > 34) | (abs(p[:, 1]) > 7.5))], text=True),
    "knight": dict(shells=1),
}


def inside(tri, pts):
    """Signed count of surfaces above each point: 1 inside, 0 outside."""
    pts = pts + np.array([1.7e-5, 2.3e-5, 0])
    a, b, c = tri[:, 0], tri[:, 1], tri[:, 2]
    e = lambda p, q, x, y: (q[:, 0] - p[:, 0]) * (y - p[:, 1]) - (q[:, 1] - p[:, 1]) * (x - p[:, 0])
    lo, hi = tri.min(1), tri.max(1)
    n = np.cross(b - a, c - a)
    order = np.argsort(pts[:, 0])
    out = np.zeros(len(pts))
    for part in np.array_split(order, max(1, len(pts) // 100)):
        q = pts[part]
        near = np.nonzero((hi[:, 0] >= q[:, 0].min()) & (lo[:, 0] <= q[:, 0].max()) & (abs(n[:, 2]) > 1e-12))[0]
        L, H = lo[near], hi[near]
        for i, (x, y, z) in zip(part, q):
            k = near[(L[:, 0] <= x) & (H[:, 0] >= x) & (L[:, 1] <= y) & (H[:, 1] >= y) & (H[:, 2] >= z)]
            if len(k) == 0:
                continue
            u, v, w = e(b[k], c[k], x, y), e(c[k], a[k], x, y), e(a[k], b[k], x, y)
            hit = ((u >= 0) & (v >= 0) & (w >= 0)) | ((u <= 0) & (v <= 0) & (w <= 0))
            k, u, v, w = k[hit], u[hit], v[hit], w[hit]
            h = (u * a[k, 2] + v * b[k, 2] + w * c[k, 2]) / (u + v + w)
            out[i] = np.sign(n[k[h > z], 2]).sum()
    return out > 0.5


def zone_miss(tri, o, zone, rng, count=2500):
    _, lo, hi, _, only = zone
    band = o.get("band", BAND)
    p = rng.uniform(lo, hi, (count * 12, 3))
    if only:
        p = p[only(p)]
    want = o["truth"](p)
    clear = np.ones(len(p), bool)
    for d in np.vstack([np.eye(3), -np.eye(3), np.array(np.meshgrid([1, -1], [1, -1], [1, -1])).T.reshape(-1, 3) / 3**0.5]):
        clear &= o["truth"](p + d * band) == want
    p, want = p[clear][:count], want[clear][:count]
    return float((inside(tri, p) != want).mean()), len(p)


def islands(img):
    """Connected areas in a yes/no picture."""
    lab = np.where(img, np.arange(img.size).reshape(img.shape) + 1, 0)
    while True:
        new = lab
        for ax, step in ((0, 1), (0, -1), (1, 1), (1, -1)):
            new = np.where(img, np.maximum(new, np.roll(new, step, ax)), 0)
        if (new == lab).all():
            return np.unique(lab[lab > 0], return_counts=True)[1]
        lab = new


def text_check(tri, need, extra):
    step = 0.25
    xs, ys = np.arange(-30, 41.6, step), np.arange(-9, 9.1, step)
    g = np.stack(np.meshgrid(xs, ys), -1).reshape(-1, 2)
    img = inside(tri, np.column_stack([g, np.full(len(g), 3.75)])).reshape(len(ys), len(xs))
    y, x = np.nonzero(img)
    if len(x) == 0:
        return need(False, "no text")
    x0, x1, y0, y1 = xs[x.min()], xs[x.max()], ys[y.min()], ys[y.max()]
    extra["text"] = [round(float(v), 1) for v in (x0, x1, y0, y1)]
    need(49 <= x1 - x0 + step <= 67, f"text is {x1 - x0 + step:.1f} wide")
    need(11.3 <= y1 - y0 + step <= 12.9, f"text is {y1 - y0 + step:.1f} high")
    need(abs((x0 + x1) / 2 - 6) < 1 and abs((y0 + y1) / 2) < 1, "text is off centre")
    marks = [c for c in islands(img) if c > 20]
    gaps = [c for c in islands(~img) if c > 6]
    need(len(marks) == 5, f"{len(marks)} separate letters, expected 5")
    need(len(gaps) == 3, f"{len(gaps) - 1} closed loops in the letters, expected 2 (O and A)")


def score(name, path):
    o, bad, extra = OBJECTS[name], [], {}
    if not os.path.exists(path):
        return {"pass": False, "failed": ["no file"]}
    t = load(path)
    if len(t) == 0:
        return {"pass": False, "failed": ["empty file"]}
    need = lambda ok, msg: None if ok else bad.append(msg)
    _, idx = np.unique(np.round(t.reshape(-1, 3), 4), axis=0, return_inverse=True)
    f = idx.reshape(-1, 3)
    e = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]])
    e = e[e[:, 0] != e[:, 1]]
    _, inv = np.unique(np.sort(e, 1), axis=0, return_inverse=True)
    openings = int((np.bincount(inv.ravel(), np.where(e[:, 0] < e[:, 1], 1, -1)) != 0).sum())
    need(openings == 0, f"not watertight: {openings} bad edges")
    count = shells(f, f.max() + 1)
    need(count == o["shells"], f"{count} separate bodies, expected {o['shells']}")
    lo, hi = t.min((0, 1)), t.max((0, 1))
    if "box" in o:
        need(np.abs(np.array([lo, hi]) - o["box"]).max() < 0.2, f"extent {np.round(lo, 2).tolist()} to {np.round(hi, 2).tolist()}")
    rng = np.random.default_rng(7)
    for z in o.get("zones", []):
        miss, n = zone_miss(t, o, z, rng)
        extra[z[0]] = round(miss * 100, 2)
        need(miss <= z[3], f"{z[0]}: {miss:.1%} of {n} points wrong")
    if o.get("text"):
        text_check(t, need, extra)
    if name == "knight":
        need(abs(lo[2]) < 0.1 and 59.5 <= hi[2] <= 70.5, f"z runs {lo[2]:.1f} to {hi[2]:.1f}")
        low = t[(t[:, :, 2] < 3).any(1)].reshape(-1, 3)
        need(33.3 <= np.ptp(low[:, 0]) <= 34.7 and 33.3 <= np.ptp(low[:, 1]) <= 34.7, "base is not 34 wide")
        base = t[(t[:, :, 2] < 0.05).all(1)]
        area = np.linalg.norm(np.cross(base[:, 1] - base[:, 0], base[:, 2] - base[:, 0]), axis=1).sum() / 2
        need(area > 500, f"flat base only {area:.0f} mm2")
        p = rng.uniform(lo, hi, (2500, 3))
        off = (inside(t, p) != inside(t, p * [1, -1, 1])).mean()
        need(off < 0.02, f"not symmetric: {off:.1%} differs")
    return {"pass": not bad, "failed": bad, "bodies": count, "triangles": len(t), "wrong_percent": extra}


if __name__ == "__main__":
    for arg in sys.argv[sys.argv.index("--") + 1:]:
        label, path = arg.split("=", 1)
        print("SCORE", json.dumps({"object": label, "file": path, **score(label, path)}), flush=True)
