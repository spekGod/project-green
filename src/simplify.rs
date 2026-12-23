//! Merges triangles that are not needed, so flat faces cost almost nothing.
//! Edges collapse cheapest first, and only while the surface moves less than `tol`.

use crate::math::*;
use crate::mesh::Mesh;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

type Q = [f64; 10];

fn plane(n: V, p: V) -> Q {
    let d = -dot(n, p);
    [n[0] * n[0], n[0] * n[1], n[0] * n[2], n[0] * d, n[1] * n[1], n[1] * n[2], n[1] * d, n[2] * n[2], n[2] * d, d * d]
}

fn error(q: &Q, p: V) -> f64 {
    let [x, y, z] = p;
    (q[0] * x * x + 2.0 * q[1] * x * y + 2.0 * q[2] * x * z + 2.0 * q[3] * x + q[4] * y * y + 2.0 * q[5] * y * z
        + 2.0 * q[6] * y
        + q[7] * z * z
        + 2.0 * q[8] * z
        + q[9])
        .max(0.0)
}

struct Move {
    cost: f64,
    error: f64,
    a: u32,
    b: u32,
    stamp: (u32, u32),
    to: V,
}
impl PartialEq for Move {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Move {}
impl PartialOrd for Move {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Move {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.a.cmp(&self.a)).then(o.b.cmp(&self.b))
    }
}

struct Work {
    v: Vec<V>,
    q: Vec<Q>,
    f: Vec<[u32; 3]>,
    dead: Vec<bool>,
    around: Vec<Vec<u32>>,
    stamp: Vec<u32>,
    heap: BinaryHeap<Move>,
    tol: f64,
    fixed: Vec<bool>,
}

fn normal(v: [V; 3]) -> V {
    cross(sub(v[1], v[0]), sub(v[2], v[0]))
}

/// 1 for an equal-sided triangle, close to 0 for a sliver.
fn quality(v: [V; 3]) -> f64 {
    let l = (0..3).map(|i| sub(v[i], v[(i + 1) % 3])).map(|e| dot(e, e)).sum::<f64>();
    3.4641 * len(normal(v)) / l.max(1e-300)
}

/// `color` is one colour per triangle. Points on a border between colours stay where they are.
/// `dist` is the distance to the true surface, which no merged triangle may miss by more than `tol`.
pub fn simplify(m: Mesh, color: &[u32], tol: f64, dist: impl Fn(V) -> f64) -> (Mesh, Vec<u32>) {
    let n = m.v.len();
    let mut seen = vec![None; n];
    let mut fixed = vec![false; n];
    for (f, c) in m.f.iter().zip(color) {
        for x in f.map(|x| x as usize) {
            fixed[x] |= *seen[x].get_or_insert(*c) != *c;
        }
    }
    // Working near the origin keeps the arithmetic accurate.
    let mid = mul(m.v.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / n.max(1) as f64);
    let mut w = Work {
        v: m.v.iter().map(|p| sub(*p, mid)).collect(),
        q: vec![[0.0; 10]; n],
        dead: vec![false; m.f.len()],
        f: m.f,
        around: vec![vec![]; n],
        stamp: vec![0; n],
        heap: BinaryHeap::new(),
        tol,
        fixed,
    };
    for (i, t) in w.f.iter().enumerate() {
        let p = t.map(|x| w.v[x as usize]);
        let q = plane(unit(normal(p)), p[0]);
        for x in t {
            w.around[*x as usize].push(i as u32);
            (0..10).for_each(|k| w.q[*x as usize][k] += q[k]);
        }
    }
    for i in 0..w.f.len() {
        for k in 0..3 {
            let (a, b) = (w.f[i][k], w.f[i][(k + 1) % 3]);
            if a < b {
                w.push(a, b);
            }
        }
    }
    while let Some(mv) = w.heap.pop() {
        if (w.stamp[mv.a as usize], w.stamp[mv.b as usize]) == mv.stamp {
            w.collapse(mv, |p| dist(add(p, mid)).abs());
        }
    }
    let mut new = vec![u32::MAX; n];
    let (mut v, mut f, mut t) = (vec![], vec![], vec![]);
    for (i, face) in w.f.iter().enumerate().filter(|(i, _)| !w.dead[*i]) {
        t.push(color[i]);
        f.push(face.map(|x| {
            let x = x as usize;
            if new[x] == u32::MAX {
                new[x] = v.len() as u32;
                v.push(add(w.v[x], mid));
            }
            new[x]
        }));
    }
    (Mesh { v, f }, t)
}

impl Work {
    fn push(&mut self, a: u32, b: u32) {
        let (i, j) = (a as usize, b as usize);
        let (hold_a, hold_b) = (self.fixed[i], self.fixed[j]);
        if hold_a && hold_b {
            return;
        }
        let q: Q = std::array::from_fn(|k| self.q[i][k] + self.q[j][k]);
        let (p, r) = (self.v[i], self.v[j]);
        let mut best = if hold_b { (error(&q, r), r) } else { (error(&q, p), p) };
        for c in [Some(r), Some(mul(add(p, r), 0.5)), lowest(&q)].into_iter().flatten() {
            let e = error(&q, c);
            if !hold_a && !hold_b && e < best.0 - 1e-15 && len(sub(c, p)) < 2.0 * len(sub(r, p)) {
                best = (e, c);
            }
        }
        // The sum of many small errors overstates the real one, so allow more here and check later.
        if best.0 <= 30.0 * self.tol * self.tol {
            let l = sub(p, r);
            let cost = best.0 + 1e-7 * dot(l, l);
            self.heap.push(Move { cost, error: best.0, a, b, stamp: (self.stamp[i], self.stamp[j]), to: best.1 });
        }
    }

    fn neighbours(&self, a: u32) -> Vec<u32> {
        let mut n: Vec<u32> = self.around[a as usize].iter().flat_map(|f| self.f[*f as usize]).filter(|x| *x != a).collect();
        n.sort_unstable();
        n.dedup();
        n
    }

    fn collapse(&mut self, mv: Move, miss: impl Fn(V) -> f64) {
        let (a, b) = (mv.a, mv.b);
        let (na, nb) = (self.neighbours(a), self.neighbours(b));
        // Exactly two shared neighbours, or the mesh would pinch.
        if na.iter().filter(|x| nb.binary_search(x).is_ok()).count() != 2 {
            return;
        }
        let shared = |f: &[u32; 3]| f.contains(&a) && f.contains(&b);
        let flat = mv.error < 1e-10;
        if !flat && miss(mv.to) > self.tol {
            return;
        }
        for (x, _) in [(a, b), (b, a)] {
            for f in &self.around[x as usize] {
                let t = self.f[*f as usize];
                if shared(&t) {
                    continue;
                }
                let old = t.map(|k| self.v[k as usize]);
                let new = t.map(|k| if k == x { mv.to } else { self.v[k as usize] });
                let (n0, n1) = (unit(normal(old)), unit(normal(new)));
                let good = quality(new);
                if (dot(n0, n1) < 0.8 && quality(old) > 0.01) || (good < 0.03 && good < quality(old)) {
                    return;
                }
                if !flat {
                    let mid = |p: V, q: V| mul(add(p, q), 0.5);
                    let k = t.iter().position(|k| *k == x).unwrap();
                    let (p, q) = (new[(k + 1) % 3], new[(k + 2) % 3]);
                    let spots = [mul(add(add(p, q), mv.to), 1.0 / 3.0), mid(mv.to, p)];
                    if spots.into_iter().any(|s| miss(s) > self.tol) {
                        return;
                    }
                }
            }
        }
        for f in std::mem::take(&mut self.around[b as usize]) {
            if shared(&self.f[f as usize]) {
                self.dead[f as usize] = true;
                for x in self.f[f as usize] {
                    self.around[x as usize].retain(|g| *g != f);
                }
            } else {
                self.f[f as usize] = self.f[f as usize].map(|x| if x == b { a } else { x });
                self.around[a as usize].push(f);
            }
        }
        for k in 0..10 {
            self.q[a as usize][k] += self.q[b as usize][k];
        }
        self.v[a as usize] = mv.to;
        self.fixed[a as usize] |= self.fixed[b as usize];
        self.stamp[a as usize] += 1;
        self.stamp[b as usize] += 1;
        for x in self.neighbours(a) {
            self.push(a.min(x), a.max(x));
        }
    }
}

/// The point with the least error, if the planes pin one down.
fn lowest(q: &Q) -> Option<V> {
    let (r0, r1, r2) = ([q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]);
    let det = dot(r0, cross(r1, r2));
    let tr = q[0] + q[4] + q[7];
    if det.abs() < 1e-4 * tr * tr * tr {
        return None;
    }
    let b = [-q[3], -q[6], -q[8]];
    let (c0, c1, c2) = (cross(r1, r2), cross(r2, r0), cross(r0, r1));
    Some(mul(add(add(mul(c0, b[0]), mul(c1, b[1])), mul(c2, b[2])), 1.0 / det))
}
