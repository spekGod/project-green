//! Turns the distance function into triangles by dual contouring.
//! A cell gets one vertex per separate piece of surface inside it, which keeps the mesh closed
//! and lets sharp edges stay sharp.

use crate::math::*;
use crate::field::Field;
use std::sync::Mutex;

pub struct Mesh {
    pub v: Vec<V>,
    pub f: Vec<[u32; 3]>,
}

struct Grid<'a> {
    parts: &'a Field<'a>,
    o: V,
    cell: f64,
    n: [usize; 3],
}

const BLOCK: usize = 8;

/// Run `work` on every item, on all processor cores, and return the results in order.
pub fn parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    let count = items.len();
    let queue = Mutex::new(items.into_iter().enumerate());
    let done = Mutex::new(Vec::with_capacity(count));
    std::thread::scope(|s| {
        for _ in 0..n.min(count) {
            s.spawn(|| loop {
                let next = queue.lock().unwrap().next();
                let Some((i, item)) = next else { break };
                let r = work(item);
                done.lock().unwrap().push((i, r));
            });
        }
    });
    let mut out = done.into_inner().unwrap();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

impl Grid<'_> {
    fn at(&self, i: usize, j: usize, k: usize) -> V {
        [self.o[0] + i as f64 * self.cell, self.o[1] + j as f64 * self.cell, self.o[2] + k as f64 * self.cell]
    }

    /// Fill a cube of samples, skipping cubes the surface cannot reach. `z0` is where `slab` starts.
    fn fill(&self, slab: &mut [f32], z0: usize, c: [usize; 3], size: usize) {
        let end = [0, 1, 2].map(|i| (c[i] + size).min(self.n[i]));
        if (0..3).any(|i| c[i] >= end[i]) {
            return;
        }
        let half = (size - 1) as f64 / 2.0;
        let mid = add(self.at(c[0], c[1], c[2]), [half * self.cell; 3]);
        let d = self.parts.dist(mid);
        if size > 1 && d.abs() <= half * self.cell * 1.7321 + 1e-6 {
            for b in 0..8 {
                let h = size / 2;
                self.fill(slab, z0, [c[0] + (b & 1) * h, c[1] + (b >> 1 & 1) * h, c[2] + (b >> 2) * h], h);
            }
            return;
        }
        for k in c[2]..end[2] {
            for j in c[1]..end[1] {
                let row = ((k - z0) * self.n[1] + j) * self.n[0];
                slab[row + c[0]..row + end[0]].fill(d as f32);
            }
        }
    }

    /// Where the surface crosses the segment from `a` to `b`.
    fn crossing(&self, a: V, b: V) -> V {
        let (mut lo, mut hi) = (0.0, 1.0);
        let (mut fa, mut fb) = (self.parts.dist(a), self.parts.dist(b));
        let at = |t: f64| add(a, mul(sub(b, a), t));
        let flip = if fa < 0.0 { 1.0 } else { -1.0 };
        fa *= flip;
        fb *= flip;
        for _ in 0..30 {
            if hi - lo < 1e-7 || fb - fa < 1e-14 {
                break;
            }
            let t: f64 = lo - fa * (hi - lo) / (fb - fa);
            let t = t.clamp(lo + (hi - lo) * 0.001, hi - (hi - lo) * 0.001);
            let f = self.parts.dist(at(t)) * flip;
            if f.abs() < 1e-7 * self.cell {
                return at(t);
            }
            // Halve the stale end so both sides keep closing in.
            if f < 0.0 {
                lo = t;
                fa = f;
                fb *= 0.5;
            } else {
                hi = t;
                fb = f;
                fa *= 0.5;
            }
        }
        at((lo + hi) / 2.0)
    }
}

/// The two corners of edge `e`. Corners are numbered x + 2y + 4z; edges are 4 per axis.
fn edge(e: usize) -> (usize, usize) {
    let (a, k) = (e / 4, e % 4);
    let c = (k & 1) << ((a + 1) % 3) | (k >> 1) << ((a + 2) % 3);
    (c, c | 1 << a)
}

fn edge_between(a: usize, b: usize) -> usize {
    let (ax, low) = ((a ^ b).trailing_zeros() as usize, a & b);
    ax * 4 + (low >> ((ax + 1) % 3) & 1) + 2 * (low >> ((ax + 2) % 3) & 1)
}

/// Group a cell's crossed edges into separate surface pieces.
fn pieces(inside: u8) -> [u8; 12] {
    let isin = |c: usize| inside >> c & 1 == 1;
    let mut g: [u8; 12] = std::array::from_fn(|i| i as u8);
    let mut link = |a: usize, b: usize| {
        let (x, y) = (g[a], g[b]);
        g.iter_mut().filter(|v| **v == x).for_each(|v| *v = y);
    };
    for a in 0..3 {
        let (b, d) = ((a + 1) % 3, (a + 2) % 3);
        for s in 0..2 {
            let c = [0, 1 << b, 1 << b | 1 << d, 1 << d].map(|x| x | s << a);
            let e: [usize; 4] = std::array::from_fn(|i| edge_between(c[i], c[(i + 1) % 4]));
            let cut: Vec<usize> = (0..4).filter(|&i| isin(c[i]) != isin(c[(i + 1) % 4])).map(|i| e[i]).collect();
            match cut.len() {
                2 => link(cut[0], cut[1]),
                // Both diagonals differ: always keep the two inside corners apart. The cell on the
                // other side of this face makes the same choice, so the mesh has no cracks.
                4 => (0..4).filter(|&i| isin(c[i])).for_each(|i| link(e[i], e[(i + 3) % 4])),
                _ => {}
            }
        }
    }
    g
}

/// The point that best fits all the tangent planes. It may leave the cell by half a cell, because
/// a sharp edge can cut a cell's corner without its best point being inside.
fn fit(pts: &[(V, V)], lo: V, cell: f64) -> V {
    let n = pts.len() as f64;
    let mid = mul(pts.iter().fold([0.0; 3], |a, p| add(a, p.0)), 1.0 / n);
    let (mut m, mut rhs) = ([[0.0; 3]; 3], [0.0; 3]);
    for (p, g) in pts {
        let d = dot(*g, sub(*p, mid));
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += g[i] * g[j];
            }
            rhs[i] += g[i] * d;
        }
    }
    let slack = cell * 0.5;
    let mut e = eigen(m);
    e.sort_by(|a, b| b.0.total_cmp(&a.0));
    for keep in (1..=3).rev() {
        if e[keep - 1].0 < 0.02 * e[0].0 {
            continue;
        }
        let x = e[..keep].iter().fold(mid, |x, (l, v)| add(x, mul(*v, dot(*v, rhs) / l)));
        if (0..3).all(|i| x[i] >= lo[i] - slack && x[i] <= lo[i] + cell + slack) {
            return x;
        }
    }
    mid
}

/// Eigenvalues and vectors of a symmetric matrix (Jacobi).
fn eigen(mut m: [V; 3]) -> [(f64, V); 3] {
    let mut v = Xf::ID.m;
    for _ in 0..12 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-14 {
                continue;
            }
            let th = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = if th < 0.0 { -1.0 } else { 1.0 } / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (a, b) = (m[k][p], m[k][q]);
                m[k][p] = c * a - s * b;
                m[k][q] = s * a + c * b;
            }
            for k in 0..3 {
                let (a, b) = (m[p][k], m[q][k]);
                m[p][k] = c * a - s * b;
                m[q][k] = s * a + c * b;
                let (a, b) = (v[p][k], v[q][k]);
                v[p][k] = c * a - s * b;
                v[q][k] = s * a + c * b;
            }
        }
    }
    [(m[0][0], v[0]), (m[1][1], v[1]), (m[2][2], v[2])]
}

pub fn build(parts: &Field, lo: V, hi: V, cell: f64) -> Mesh {
    // An uneven offset keeps flat faces from landing exactly on grid points.
    let o = sub(lo, [1.637 * cell, 1.741 * cell, 1.889 * cell]);
    let n = [0, 1, 2].map(|i| ((hi[i] - o[i]) / cell).ceil() as usize + 3);
    let g = Grid { parts, o, cell, n };
    let (nx, ny) = (n[0], n[0] * n[1]);

    let mut val = vec![0f32; ny * n[2]];
    parallel(val.chunks_mut(ny * BLOCK).enumerate().collect(), |(s, slab)| {
        for j in (0..n[1]).step_by(BLOCK) {
            for i in (0..n[0]).step_by(BLOCK) {
                g.fill(slab, s * BLOCK, [i, j, s * BLOCK], BLOCK);
            }
        }
    });
    let inside = |i: usize| val[i] < 0.0;

    // Vertices, layer by layer.
    let layers = parallel((0..n[2] - 1).collect(), |k| {
        let (mut verts, mut cells) = (vec![], vec![]);
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let at = i + j * nx + k * ny;
                let c: [usize; 8] = std::array::from_fn(|c| at + (c & 1) + (c >> 1 & 1) * nx + (c >> 2) * ny);
                let bits = (0..8).fold(0u8, |b, q| b | (inside(c[q]) as u8) << q);
                if bits == 0 || bits == 255 {
                    continue;
                }
                let group = pieces(bits);
                let mut id = [u32::MAX; 12];
                let pos = |c: usize| g.at(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2));
                let hit: [Option<(V, V)>; 12] = std::array::from_fn(|e| {
                    let (a, b) = edge(e);
                    if bits >> a & 1 == bits >> b & 1 {
                        return None;
                    }
                    let p = g.crossing(pos(a), pos(b));
                    Some((p, parts.gradient(p, cell * 1e-4)))
                });
                for e in 0..12 {
                    if hit[e].is_none() || id[e] != u32::MAX {
                        continue;
                    }
                    let same: Vec<usize> = (e..12).filter(|&f| hit[f].is_some() && group[f] == group[e]).collect();
                    let pts: Vec<(V, V)> = same.iter().map(|&f| hit[f].unwrap()).collect();
                    same.iter().for_each(|&f| id[f] = verts.len() as u32);
                    verts.push(fit(&pts, pos(0), cell));
                }
                cells.push((at, id));
            }
        }
        (verts, cells)
    });
    let mut lookup = vec![u32::MAX; val.len()];
    let (mut v, mut ids) = (vec![], vec![]);
    for (verts, cells) in layers {
        let base = v.len() as u32;
        for (at, id) in cells {
            lookup[at] = ids.len() as u32;
            ids.push(id.map(|x| if x == u32::MAX { x } else { x + base }));
        }
        v.extend(verts);
    }

    // One quad for every crossed grid edge, joining the four cells around it.
    let stride = [1, nx, ny];
    let f = parallel((1..n[2] - 1).collect(), |k| {
        let mut f: Vec<[u32; 3]> = vec![];
        for j in 1..n[1] - 1 {
            for i in 1..n[0] - 1 {
                let at = i + j * nx + k * ny;
                for a in 0..3 {
                    let (p, q) = (inside(at), inside(at + stride[a]));
                    if p == q {
                        continue;
                    }
                    let (sb, sd) = (stride[(a + 1) % 3], stride[(a + 2) % 3]);
                    let corner = |b: usize, d: usize| ids[lookup[at - b * sb - d * sd] as usize][a * 4 + b + 2 * d];
                    let mut c = [corner(1, 1), corner(0, 1), corner(0, 0), corner(1, 0)];
                    if q {
                        c.reverse();
                    }
                    // Split along the diagonal that stays closer to the real surface.
                    let off = |x: usize, y: usize| parts.dist(mul(add(v[c[x] as usize], v[c[y] as usize]), 0.5)).abs();
                    if off(0, 2) <= off(1, 3) + cell * 1e-6 {
                        f.extend([[c[0], c[1], c[2]], [c[0], c[2], c[3]]]);
                    } else {
                        f.extend([[c[0], c[1], c[3]], [c[1], c[2], c[3]]]);
                    }
                }
            }
        }
        f
    })
    .concat();
    Mesh { v, f }
}
