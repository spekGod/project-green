"""Scores STL files against specs.json. Uses only numpy, and nothing from green.

    blender -b --factory-startup --python bench/score.py -- NAME=FILE.stl ...
"""
import json, os, struct, sys
import numpy as np

SPECS = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "specs.json")))


def load(path):
    raw = open(path, "rb").read()
    n = struct.unpack("<I", raw[80:84])[0] if len(raw) >= 84 else -1
    if len(raw) == 84 + 50 * n:
        d = np.frombuffer(raw[84:], dtype=np.dtype([("f", "<f4", 12), ("a", "<u2")]))
        return d["f"][:, 3:].reshape(-1, 3, 3).astype(float)
    pts = [l.split()[1:4] for l in raw.decode("ascii", "replace").splitlines() if l.strip().startswith("vertex")]
    return np.array(pts, float).reshape(-1, 3, 3)


def winding(tri, pts):
    """How many times the surface wraps each point: 1 inside, 0 outside."""
    out = []
    for p in np.asarray(pts, float).reshape(-1, 3):
        a, b, c = (tri - p).transpose(1, 0, 2)
        la, lb, lc = (np.linalg.norm(x, axis=1) for x in (a, b, c))
        num = np.einsum("ij,ij->i", a, np.cross(b, c))
        den = la * lb * lc + (a * b).sum(1) * lc + (b * c).sum(1) * la + (c * a).sum(1) * lb
        out.append(np.arctan2(num, den).sum() / (2 * np.pi))
    return np.array(out)


def shells(faces, n):
    lab = np.arange(n)
    while True:
        low = lab[faces].min(1)
        new = lab.copy()
        for k in range(3):
            np.minimum.at(new, faces[:, k], low)
        new = new[new]
        if (new == lab).all():
            return len(np.unique(lab[faces]))
        lab = new


def score(name, path):
    c, bad = SPECS[name]["checks"], []
    if not os.path.exists(path):
        return {"pass": False, "failed": ["no file"]}
    t = load(path)
    if len(t) == 0:
        return {"pass": False, "failed": ["empty file"]}
    _, idx = np.unique(np.round(t.reshape(-1, 3), 4), axis=0, return_inverse=True)
    f = idx.reshape(-1, 3)
    lo, hi = t.min((0, 1)), t.max((0, 1))
    e = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]])
    e = e[e[:, 0] != e[:, 1]]
    way = np.where(e[:, 0] < e[:, 1], 1, -1)
    _, inv = np.unique(np.sort(e, 1), axis=0, return_inverse=True)
    openings = int((np.bincount(inv.ravel(), way) != 0).sum())
    count = shells(f, f.max() + 1)
    vol = float(np.einsum("ij,ij->i", t[:, 0], np.cross(t[:, 1], t[:, 2])).sum() / 6000)

    def need(ok, msg):
        if not ok:
            bad.append(msg)

    need(openings == 0, f"not watertight: {openings} bad edges")
    need(count == 1, f"{count} separate shells")
    near = lambda a, b, tol=0.15: b is None or abs(a - b) <= tol
    if "size" in c:
        need(all(near(a, b) for a, b in zip(hi - lo, c["size"])), f"size {np.round(hi - lo, 2).tolist()}")
    if "min" in c:
        need(all(near(a, b) for a, b in zip(lo, c["min"])), f"min corner {np.round(lo, 2).tolist()}")
    if "z" in c:
        need(near(lo[2], c["z"][0]) and near(hi[2], c["z"][1]), f"z runs {lo[2]:.2f} to {hi[2]:.2f}")
    for key, v in (("max_x", hi[0]), ("min_x", lo[0]), ("volume_cm3", vol), ("length_x", hi[0] - lo[0])):
        if key in c:
            need(c[key][0] <= v <= c[key][1], f"{key} {v:.2f}")
    if "size_xy_min" in c:
        need(min((hi - lo)[:2]) >= c["size_xy_min"], "too small in x or y")
    for want, key in ((1, "solid"), (0, "empty")):
        if c.get(key):
            w = winding(t, c[key])
            for p, x in zip(c[key], w):
                need((x > 0.5) == bool(want), f"should be {key} at {p}")
    if "ring" in c:
        r = c["ring"]
        for key, want in (("solid_deg", 1), ("empty_deg", 0)):
            a = np.radians(r[key] + np.arange(r["count"]) * 360 / r["count"])
            w = winding(t, np.stack([r["r"] * np.cos(a), r["r"] * np.sin(a), np.full(len(a), r["z"])], 1))
            need(((w > 0.5) == bool(want)).all(), f"teeth wrong at {key}")
    if c.get("flat_base"):
        base = t[(t[:, :, 2] < lo[2] + 0.05).all(1)]
        area = np.linalg.norm(np.cross(base[:, 1] - base[:, 0], base[:, 2] - base[:, 0]), axis=1).sum() / 2
        need(area >= 100, f"flat base only {area:.0f} mm2")
    if c.get("mirror_y"):
        p = np.random.default_rng(1).uniform(lo, hi, (300, 3))
        off = ((winding(t, p) > 0.5) != (winding(t, p * [1, -1, 1]) > 0.5)).mean()
        need(off < 0.03, f"not symmetric: {off:.0%} differs")
    return {"pass": not bad, "failed": bad, "volume_cm3": round(vol, 3), "shells": count, "triangles": len(t)}


if __name__ == "__main__":
    for arg in sys.argv[sys.argv.index("--") + 1:]:
        label, path = arg.split("=", 1)
        print("SCORE", json.dumps({"object": label, "file": path, **score(label, path)}))
