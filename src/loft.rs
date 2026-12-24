//! Shapes drawn through a row of cross-sections, such as limbs, bodies, heads and straps.
//! They become a closed skin of small triangles, and the distance to that skin is exact.

use crate::math::*;
use std::f64::consts::TAU;

/// One cross-section: its centre, the directions of its width and depth, and half its size along each.
#[derive(Clone, Copy)]
pub struct Ring {
    pub c: V,
    pub w: V,
    pub d: V,
    pub half: [f64; 2],
    /// 0 is an oval, 1 is nearly a rectangle.
    pub square: f64,
}

struct Node {
    lo: V,
    hi: V,
    /// First triangle of a leaf, or the second child. The first child always follows its parent.
    at: u32,
    /// Triangles in a leaf, 0 for a branch.
    n: u32,
}

pub struct Skin {
    tri: Vec<[V; 3]>,
    nodes: Vec<Node>,
    pts: Vec<V>,
    /// For a grid of places: a triangle that is near, and whether the place is inside. A good first
    /// guess saves most of the search.
    hint: Vec<(u32, bool)>,
    many: [usize; 3],
    step: f64,
}

const LEAF: usize = 4;

impl Skin {
    /// Join the rings, closing both ends with domes, or flat when `flat` is set.
    pub fn new(rings: &[Ring], flat: bool, closed: bool) -> Skin {
        let widest = rings.iter().map(|r| r.half[0].max(r.half[1])).fold(0.0, f64::max);
        // Enough sides to stay within 0.02 mm of a true curve.
        let sides = (TAU / (2.0 * (1.0 - (0.02 / widest).min(0.05)).acos())).ceil().clamp(20.0, 96.0) as usize;
        let sides = sides.next_multiple_of(4);
        let mut all: Vec<Ring> = vec![];
        let n = rings.len();
        let dome = |r: &Ring, out: V| -> Vec<Ring> {
            let b = r.half[0].min(r.half[1]);
            const STEPS: usize = 7;
            (1..STEPS).map(|i| {
                let (s, c) = (i as f64 / STEPS as f64 * TAU / 4.0).sin_cos();
                Ring { c: add(r.c, mul(out, b * s)), half: [r.half[0] - b * (1.0 - c), r.half[1] - b * (1.0 - c)], ..*r }
            }).collect()
        };
        // The domes stand straight up from the end sections.
        let (first, last) = (cross(rings[0].d, rings[0].w), cross(rings[n - 1].w, rings[n - 1].d));
        let round = !flat && !closed;
        if round {
            all.extend(dome(&rings[0], first).into_iter().rev());
        }
        all.extend(rings);
        if round {
            all.extend(dome(&rings[n - 1], last));
        }
        let mut pts: Vec<V> = all.iter().flat_map(|r| (0..sides).map(|i| r.at(i as f64 / sides as f64))).collect();
        let mut face: Vec<[usize; 3]> = vec![];
        let m = all.len();
        for k in 0..if closed { m } else { m - 1 } {
            let (a, b) = (k * sides, (k + 1) % m * sides);
            for i in 0..sides {
                let j = (i + 1) % sides;
                face.push([a + i, a + j, b + j]);
                face.push([a + i, b + j, b + i]);
            }
        }
        if !closed {
            let tip = |r: &Ring, out: V| if round { add(r.c, mul(out, r.half[0].min(r.half[1]))) } else { r.c };
            let (p, q) = (pts.len(), pts.len() + 1);
            pts.push(tip(&rings[0], first));
            pts.push(tip(&rings[n - 1], last));
            let e = (m - 1) * sides;
            for i in 0..sides {
                let j = (i + 1) % sides;
                face.push([p, j, i]);
                face.push([q, e + i, e + j]);
            }
        }
        let mut tri: Vec<[V; 3]> = face.iter().map(|f| f.map(|i| pts[i])).collect();
        tri.retain(|t| len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) > 1e-12);
        let mut nodes = vec![];
        let count = tri.len();
        grow(&mut tri, 0, count, &mut nodes);
        let size = sub(nodes[0].hi, nodes[0].lo);
        let step = (size[0] * size[1] * size[2] / (count as f64 / 3.0).clamp(64.0, 6000.0)).cbrt();
        let step = step.max(size[0].max(size[1]).max(size[2]) / 60.0);
        let many = size.map(|s| (s / step).ceil().max(1.0) as usize);
        let mut skin = Skin { tri, nodes, pts, hint: vec![], many, step };
        let mut last = 0;
        skin.hint = (0..many[0] * many[1] * many[2])
            .map(|i| {
                let p = skin.middle([i % many[0], i / many[0] % many[1], i / many[0] / many[1]]);
                last = skin.nearest(p, last).1;
                (last, skin.inside(p))
            })
            .collect();
        skin
    }

    fn middle(&self, i: [usize; 3]) -> V {
        [0, 1, 2].map(|k| self.nodes[0].lo[k] + (i[k] as f64 + 0.5) * self.step)
    }

    pub fn reach(&self, d: V) -> f64 {
        self.pts.iter().map(|p| dot(*p, d)).fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn dist(&self, p: V) -> f64 {
        let i = [0, 1, 2].map(|k| (((p[k] - self.nodes[0].lo[k]) / self.step).max(0.0) as usize).min(self.many[k] - 1));
        let (near, isin) = self.hint[i[0] + self.many[0] * (i[1] + self.many[1] * i[2])];
        let d = self.nearest(p, near).0.sqrt();
        // With no surface on the way to the grid's place, both are on the same side.
        let isin = if d > len(sub(p, self.middle(i))) { isin } else { self.inside(p) };
        if isin { -d } else { d }
    }

    /// The squared distance to the nearest triangle, and its number. `guess` is where to start.
    fn nearest(&self, p: V, guess: u32) -> (f64, u32) {
        let away = |n: &Node| (0..3).map(|i| (n.lo[i] - p[i]).max(p[i] - n.hi[i]).max(0.0).powi(2)).sum::<f64>();
        let (mut best, mut who) = (near2(p, &self.tri[guess as usize]), guess);
        let mut stack = [(0u32, 0.0f64); 48];
        let mut top = 1;
        stack[0] = (0, away(&self.nodes[0]));
        while top > 0 {
            top -= 1;
            let (i, far) = stack[top];
            if far >= best {
                continue;
            }
            let n = &self.nodes[i as usize];
            if n.n > 0 {
                for t in n.at..n.at + n.n {
                    let d = near2(p, &self.tri[t as usize]);
                    if d < best {
                        (best, who) = (d, t);
                    }
                }
                continue;
            }
            let (a, b) = (i + 1, n.at);
            let (da, db) = (away(&self.nodes[a as usize]), away(&self.nodes[b as usize]));
            // The nearer child is looked at first.
            let pair = if da < db { [(b, db), (a, da)] } else { [(a, da), (b, db)] };
            for x in pair {
                if x.1 < best {
                    stack[top] = x;
                    top += 1;
                }
            }
        }
        (best, who)
    }

    /// Count the skin's crossings along +x: in one way is plus, out the other way is minus.
    fn inside(&self, p: V) -> bool {
        let mut wound = 0;
        let mut stack = [0u32; 48];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top];
            let n = &self.nodes[i as usize];
            if p[0] > n.hi[0] || p[1] < n.lo[1] || p[1] > n.hi[1] || p[2] < n.lo[2] || p[2] > n.hi[2] {
                continue;
            }
            if n.n == 0 {
                stack[top] = i + 1;
                stack[top + 1] = n.at;
                top += 2;
                continue;
            }
            for t in &self.tri[n.at as usize..(n.at + n.n) as usize] {
                // Seen along x, is the point inside this triangle? Shared edges are counted once.
                let mut w = 0;
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (up, lo, hi) = if a[2] <= p[2] && b[2] > p[2] {
                        (1, a, b)
                    } else if b[2] <= p[2] && a[2] > p[2] {
                        (-1, b, a)
                    } else {
                        continue;
                    };
                    let y = lo[1] + (p[2] - lo[2]) / (hi[2] - lo[2]) * (hi[1] - lo[1]);
                    if p[1] < y {
                        w += up;
                    }
                }
                if w != 0 {
                    let m = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                    if m[0].abs() > 1e-300 {
                        let x = t[0][0] - (m[1] * (p[1] - t[0][1]) + m[2] * (p[2] - t[0][2])) / m[0];
                        if x > p[0] {
                            wound += w;
                        }
                    }
                }
            }
        }
        wound != 0
    }
}

impl Ring {
    /// A point on the edge, `t` of the way round.
    fn at(&self, t: f64) -> V {
        let (s, c) = (t * TAU).sin_cos();
        let e = 1.0 - 0.85 * self.square;
        let bend = |x: f64| if x.abs() < 1e-12 { 0.0 } else { x.signum() * x.abs().powf(e) };
        add(self.c, add(mul(self.w, self.half[0] * bend(c)), mul(self.d, self.half[1] * bend(s))))
    }
}

/// Sort triangles into boxes inside boxes.
fn grow(tri: &mut [[V; 3]], first: usize, count: usize, nodes: &mut Vec<Node>) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mine = &mut tri[first..first + count];
    for p in mine.iter().flatten() {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let me = nodes.len();
    nodes.push(Node { lo, hi, at: first as u32, n: count as u32 });
    if count <= LEAF {
        return;
    }
    let size = sub(hi, lo);
    let ax = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap();
    let mid = count / 2;
    let key = |t: &[V; 3]| t[0][ax] + t[1][ax] + t[2][ax];
    mine.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
    grow(tri, first, mid, nodes);
    let second = nodes.len() as u32;
    grow(tri, first + mid, count - mid, nodes);
    nodes[me].at = second;
    nodes[me].n = 0;
}

/// Squared distance from a point to a triangle.
fn near2(p: V, t: &[V; 3]) -> f64 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let two = |v: V| dot(v, v);
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return two(ap);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return two(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return two(sub(ap, mul(ab, d1 / (d1 - d3))));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return two(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return two(sub(ap, mul(ac, d2 / (d2 - d6))));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return two(sub(bp, mul(sub(c, b), w)));
    }
    let k = 1.0 / (va + vb + vc);
    two(sub(ap, add(mul(ab, vb * k), mul(ac, vc * k))))
}

/// Rings along a path, each facing its way in `ways`. `turn` is in degrees. Width runs left to right
/// wherever the path allows it.
pub fn rings(at: &[V], ways: &[V], half: &[[f64; 2]], turn: &[f64], square: &[f64]) -> Vec<Ring> {
    let worst = |k: usize| ways.iter().map(|t| t[k].abs()).fold(0.0, f64::max);
    let side = if worst(0) < 0.85 || worst(0) <= worst(1) { 0 } else { 1 };
    (0..at.len())
        .map(|i| {
            let t = ways[i];
            let mut w = unit(sub(axis(side, 1.0), mul(t, t[side])));
            let mut d = cross(t, w);
            let (s, c) = turn[i].to_radians().sin_cos();
            (w, d) = (add(mul(w, c), mul(d, s)), sub(mul(d, c), mul(w, s)));
            Ring { c: at[i], w, d, half: half[i], square: square[i] }
        })
        .collect()
}

/// Which way a line runs at each of its points.
pub fn directions(at: &[V], closed: bool) -> Vec<V> {
    let n = at.len();
    let get = |i: isize| if closed { at[i.rem_euclid(n as isize) as usize] } else { at[i.clamp(0, n as isize - 1) as usize] };
    (0..n as isize).map(|i| unit(sub(get(i + 1), get(i - 1)))).collect()
}
