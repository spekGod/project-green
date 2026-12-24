//! Turns the distance function into triangles by dual contouring.
//! Space is split into blocks of 8 x 8 x 8 cells. Blocks near small features are split again, so
//! detail costs time only where it is needed. A cell gets one vertex per separate piece of surface
//! inside it, which keeps the mesh closed, also where large cells meet small ones.

use crate::field::Field;
use crate::math::*;
use std::sync::Mutex;

pub struct Mesh {
    pub v: Vec<V>,
    pub f: Vec<[u32; 3]>,
}

/// The mesh before simplifying, with the size of the cell each vertex came from.
pub struct Raw {
    pub mesh: Mesh,
    pub cell: Vec<f64>,
    /// Largest and smallest cell used.
    pub coarse: f64,
    pub fine: f64,
    /// How much larger the small cells became because there was not enough room, 1 when there was.
    pub stretch: f64,
}

/// Cells along a block, and grid points.
const N: i32 = 8;
const P: usize = 9;
const NONE: u32 = u32::MAX;
/// Blocks can be split this many times.
const LEVELS: u32 = 7;

struct Block {
    /// Corner and cell size, in the smallest possible cells.
    o: [i32; 3],
    u: i32,
    inside: [u64; 12],
    /// A block next to this one has smaller cells.
    finer: bool,
}

enum Node {
    /// The surface does not come here.
    Empty,
    Leaf(u32),
    Split(Box<[Node; 8]>),
}

struct Grid<'a> {
    parts: &'a Field<'a>,
    o: V,
    /// The smallest possible cell.
    unit: f64,
    /// Side of a top block, in units.
    side: i32,
    n: [i32; 3],
    top: Vec<Node>,
}

/// A grid edge that the surface crosses.
struct Edge {
    key: u16,
    p: V,
    n: V,
    /// The cells around it, in order: block and cell.
    cells: [(u32, u16); 4],
    flip: bool,
}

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

fn idx(i: [i32; 3]) -> usize {
    (i[0] + i[1] * P as i32 + i[2] * (P * P) as i32) as usize
}

fn cell_id(i: [i32; 3]) -> u16 {
    (i[0] + i[1] * N + i[2] * N * N) as u16
}

impl Block {
    fn isin(&self, i: [i32; 3]) -> bool {
        let k = idx(i);
        self.inside[k / 64] >> (k % 64) & 1 == 1
    }

    /// The cell holding the unit cube at `q`.
    fn cell(&self, q: [i32; 3]) -> u16 {
        cell_id([0, 1, 2].map(|k| (q[k] - self.o[k]) / self.u))
    }
}

/// `i` moved along axis `a`.
fn go(mut i: [i32; 3], a: usize, by: i32) -> [i32; 3] {
    i[a] += by;
    i
}

impl Grid<'_> {
    fn at(&self, i: [i32; 3]) -> V {
        [0, 1, 2].map(|k| self.o[k] + i[k] as f64 * self.unit)
    }

    /// The block holding the unit cube at `q`.
    fn find(&self, q: [i32; 3]) -> u32 {
        if (0..3).any(|k| q[k] < 0 || q[k] >= self.n[k] * self.side) {
            return NONE;
        }
        let t = q.map(|x| x / self.side);
        let mut node = &self.top[(t[0] + self.n[0] * (t[1] + self.n[1] * t[2])) as usize];
        let mut half = self.side / 2;
        loop {
            match node {
                Node::Empty => return NONE,
                Node::Leaf(b) => return *b,
                Node::Split(v) => {
                    let bit = |k: usize| (q[k] & half != 0) as usize;
                    node = &v[bit(0) | bit(1) << 1 | bit(2) << 2];
                    half /= 2;
                }
            }
        }
    }

    /// Is the space of side `size` at `q` split into smaller blocks than that?
    fn split_at(&self, q: [i32; 3], size: i32) -> bool {
        if (0..3).any(|k| q[k] < 0 || q[k] >= self.n[k] * self.side) {
            return false;
        }
        let t = q.map(|x| x / self.side);
        let mut node = &self.top[(t[0] + self.n[0] * (t[1] + self.n[1] * t[2])) as usize];
        let mut now = self.side;
        while now > size {
            let Node::Split(v) = node else { return false };
            now /= 2;
            let bit = |k: usize| (q[k] & now != 0) as usize;
            node = &v[bit(0) | bit(1) << 1 | bit(2) << 2];
        }
        matches!(node, Node::Split(_))
    }

    /// Mark the points from `lo` to `hi` that are inside, skipping cubes the surface cannot reach.
    fn sample(&self, b: &mut Block, lo: [i32; 3], hi: [i32; 3]) {
        let (p, q) = ([0, 1, 2].map(|k| b.o[k] + lo[k] * b.u), [0, 1, 2].map(|k| b.o[k] + hi[k] * b.u));
        let one = lo == hi;
        // A single point uses its exact place, so blocks that share it always agree.
        let mid = if one { self.at(p) } else { mul(add(self.at(p), self.at(q)), 0.5) };
        let d = self.parts.dist(mid);
        if !one && d.abs() <= len(sub(self.at(q), self.at(p))) / 2.0 * 1.0001 + 1e-9 {
            let cut = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2);
            for c in 0..8 {
                let up = |k: usize| c >> k & 1 == 1;
                if (0..3).any(|k| up(k) && cut[k] == hi[k]) {
                    continue;
                }
                self.sample(b, [0, 1, 2].map(|k| if up(k) { cut[k] + 1 } else { lo[k] }), [0, 1, 2].map(|k| if up(k) { hi[k] } else { cut[k] }));
            }
            return;
        }
        if d < 0.0 {
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let k = idx([x, y, z]);
                        b.inside[k / 64] |= 1 << (k % 64);
                    }
                }
            }
        }
    }

    /// The blocks in the four quarters around an edge along `a` that starts at `p`.
    fn around(&self, p: [i32; 3], a: usize) -> [u32; 4] {
        let (b, d) = ((a + 1) % 3, (a + 2) % 3);
        [(-1, -1), (0, -1), (0, 0), (-1, 0)].map(|(x, y)| self.find(go(go(p, b, x), d, y)))
    }

    /// Where the surface crosses the segment from `a` to `b`.
    fn crossing(&self, a: V, b: V) -> V {
        let (mut lo, mut hi) = (0.0, 1.0);
        let (mut fa, mut fb) = (self.parts.dist(a), self.parts.dist(b));
        let at = |t: f64| add(a, mul(sub(b, a), t));
        let near = 1e-7 * len(sub(b, a));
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
            if f.abs() < near {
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

    /// The crossed edges that block `me` looks after. An edge shared by blocks belongs to the one
    /// with the smallest cells.
    fn edges(&self, all: &[Block], me: u32) -> Vec<Edge> {
        let b = &all[me as usize];
        let mut out = vec![];
        for a in 0..3 {
            let (s, t) = ((a + 1) % 3, (a + 2) % 3);
            for z in 0..=N {
                for y in 0..=N {
                    for x in 0..N {
                        let mut i = [0; 3];
                        (i[a], i[s], i[t]) = (x, y, z);
                        let q = b.isin(i);
                        if q == b.isin(go(i, a, 1)) {
                            continue;
                        }
                        let p = [0, 1, 2].map(|k| b.o[k] + i[k] * b.u);
                        let cells = if y > 0 && y < N && z > 0 && z < N {
                            [(-1, -1), (0, -1), (0, 0), (-1, 0)].map(|(u, v)| (me, cell_id(go(go(i, s, u), t, v))))
                        } else {
                            let near = self.around(p, a);
                            let least = near.iter().filter(|n| **n != NONE).map(|n| (all[*n as usize].u, *n)).min();
                            if least != Some((b.u, me)) {
                                continue;
                            }
                            let steps = [(-1, -1), (0, -1), (0, 0), (-1, 0)];
                            std::array::from_fn(|k| {
                                let q = go(go(p, s, steps[k].0), t, steps[k].1);
                                (near[k], if near[k] == NONE { 0 } else { all[near[k] as usize].cell(q) })
                            })
                        };
                        let hit = self.crossing(self.at(p), self.at(go(p, a, b.u)));
                        let n = self.parts.gradient(hit, b.u as f64 * self.unit * 1e-4);
                        out.push(Edge { key: (a * P * P * P + idx(i)) as u16, p: hit, n, cells, flip: !q });
                    }
                }
            }
        }
        out.sort_unstable_by_key(|e| e.key);
        out
    }

    /// The crossings along a line of length `long` from `p`, in order. Smaller blocks beside it may
    /// split it into shorter edges.
    fn walk(&self, all: &[Block], owned: &[Vec<Edge>], first: &[u32], p: [i32; 3], a: usize, long: i32, out: &mut Vec<u32>) {
        let near = self.around(p, a);
        let Some((u, who)) = near.iter().filter(|n| **n != NONE).map(|n| (all[*n as usize].u, *n)).min() else { return };
        if u < long {
            self.walk(all, owned, first, p, a, long / 2, out);
            self.walk(all, owned, first, go(p, a, long / 2), a, long / 2, out);
            return;
        }
        let b = &all[who as usize];
        let i = [0, 1, 2].map(|k| (p[k] - b.o[k]) / b.u);
        if let Ok(e) = owned[who as usize].binary_search_by_key(&((a * P * P * P + idx(i)) as u16), |e| e.key) {
            out.push(first[who as usize] + e as u32);
        }
    }

    /// Which crossings belong to the same piece of surface, found by following each cell's sides.
    /// Gives block, cell and two crossings.
    fn links(&self, all: &[Block], owned: &[Vec<Edge>], first: &[u32], me: u32) -> Vec<(u32, u16, u32, u32)> {
        let b = &all[me as usize];
        let mut out = vec![];
        let mut ring: Vec<u32> = vec![];
        for a in 0..3 {
            let (s, t) = ((a + 1) % 3, (a + 2) % 3);
            for z in 0..=N {
                for y in 0..N {
                    for x in 0..N {
                        let mut i = [0; 3];
                        (i[s], i[t], i[a]) = (x, y, z);
                        let c = [i, go(i, s, 1), go(go(i, s, 1), t, 1), go(i, t, 1)];
                        let isin = c.map(|c| b.isin(c));
                        let same = isin.iter().all(|x| *x == isin[0]);
                        let edge = z == 0 || z == N;
                        if same && !(b.finer && (edge || x == 0 || x == N - 1 || y == 0 || y == N - 1)) {
                            continue;
                        }
                        let p = [0, 1, 2].map(|k| b.o[k] + i[k] * b.u);
                        // Across the block's own side, the neighbour with smaller cells does the work.
                        let mut other = None;
                        if edge {
                            let q = if z == 0 { go(p, a, -1) } else { p };
                            let n = self.find(q);
                            if n != NONE {
                                let nb = &all[n as usize];
                                if nb.u < b.u {
                                    continue;
                                }
                                if nb.u > b.u {
                                    other = Some((n, nb.cell(q)));
                                }
                            }
                        }
                        ring.clear();
                        for (k, ax, back) in [(0, s, false), (1, t, false), (3, s, true), (0, t, true)] {
                            let from = [0, 1, 2].map(|j| b.o[j] + c[k][j] * b.u);
                            let start = ring.len();
                            let within = |j: usize| j == ax || c[k][j] > 0 && c[k][j] < N;
                            if (0..3).all(within) {
                                if b.isin(c[k]) != b.isin(go(c[k], ax, 1)) {
                                    let key = (ax * P * P * P + idx(c[k])) as u16;
                                    ring.extend(owned[me as usize].binary_search_by_key(&key, |e| e.key).map(|e| first[me as usize] + e as u32));
                                }
                                continue;
                            }
                            self.walk(all, owned, first, from, ax, b.u, &mut ring);
                            if back {
                                ring[start..].reverse();
                            }
                        }
                        let n = ring.len();
                        // Going round, the surface runs from where we enter the material to where we
                        // leave it. The cell on the other side sees the same, so there are no cracks.
                        for k in 0..n {
                            if isin[0] != (k % 2 == 1) {
                                let (e, f) = (ring[(k + n - 1) % n], ring[k]);
                                if z > 0 {
                                    out.push((me, cell_id(go(i, a, -1)), e, f));
                                }
                                if z < N {
                                    out.push((me, cell_id(i), e, f));
                                }
                                if let Some((n, cell)) = other {
                                    out.push((n, cell, e, f));
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

/// Split space until the cells are small enough for what is in them. Counts the blocks.
struct Plan<'a> {
    parts: &'a Field<'a>,
    o: V,
    unit: f64,
    /// Cells this much larger or smaller than each part asks for, but no smaller than is enough.
    factor: f64,
    /// Walls and gaps left by cuts are looked for down to this thickness.
    thin: f64,
}

impl Plan<'_> {
    fn node(&self, list: &crate::field::Local, at: [i32; 3], side: i32, out: &mut Vec<Block>) -> Node {
        let half = side as f64 * self.unit / 2.0;
        let c = [0, 1, 2].map(|k| self.o[k] + at[k] as f64 * self.unit + half);
        let r = half * 1.7321;
        let mine = self.parts.local(list, c, r);
        if self.parts.value(&mine, c).abs() > r {
            return Node::Empty;
        }
        let u = side / N;
        let small = || self.parts.finest(&mine, c, r, self.factor) < u as f64 * self.unit * 0.9;
        let missed = || u as f64 * self.unit > self.thin * 2.5 && mine.has_cuts() && self.skips(&mine, at, u);
        if u > 1 && (small() || missed()) {
            let h = side / 2;
            return Node::Split(Box::new(std::array::from_fn(|k| {
                self.node(&mine, [0, 1, 2].map(|i| at[i] + if k >> i & 1 == 1 { h } else { 0 }), h, out)
            })));
        }
        out.push(Block { o: at, u, inside: [0; 12], finer: false });
        Node::Leaf(out.len() as u32 - 1)
    }

    /// Is there a wall or a gap in this block that falls between the grid points? Parts know their
    /// own size, but not how thin a wall a cut leaves.
    fn skips(&self, mine: &crate::field::Local, at: [i32; 3], u: i32) -> bool {
        let long = u as f64 * self.unit;
        let spot = |i: [f64; 3]| [0, 1, 2].map(|k| self.o[k] + (at[k] as f64 + i[k] * u as f64) * self.unit);
        let mut d = [0.0; P * P * P];
        for (k, d) in d.iter_mut().enumerate() {
            *d = self.parts.value(mine, spot([k % P, k / P % P, k / P / P].map(|x| x as f64)));
        }
        (0..d.len()).any(|k| {
            let i = [k % P, k / P % P, k / P / P];
            (0..3).any(|a| {
                if i[a] == P - 1 {
                    return false;
                }
                let (x, y) = (d[k], d[k + [1, P, P * P][a]]);
                // With the same side at both ends there is room for this much of the other between.
                let room = long - x.abs() - y.abs();
                if (x < 0.0) != (y < 0.0) || room < self.thin {
                    return false;
                }
                let mut p = i.map(|x| x as f64);
                p[a] += (x.abs() + room / 2.0) / long;
                let v = self.parts.value(mine, spot(p));
                (v < 0.0) != (x < 0.0) && v.abs() * 2.0 > self.thin
            })
        })
    }
}

fn renumber(n: &mut Node, by: u32) {
    match n {
        Node::Empty => {}
        Node::Leaf(i) => *i += by,
        Node::Split(v) => v.iter_mut().for_each(|x| renumber(x, by)),
    }
}

/// `base` is the largest cell. Parts can ask for smaller ones, multiplied by `factor`, as long as
/// there are no more than `most` blocks.
pub fn build(parts: &Field, lo: V, hi: V, base: f64, factor: f64, most: usize) -> Raw {
    let levels = (base / (parts.finest_of_all(factor))).log2().ceil().clamp(2.0, LEVELS as f64) as u32;
    let unit = base / (1 << levels) as f64;
    let side = N << levels;
    // An uneven offset keeps flat faces from landing exactly on grid points.
    let o = sub(lo, [1.637 * base, 1.741 * base, 1.889 * base]);
    let n = [0, 1, 2].map(|i| ((hi[i] - o[i]) / base / N as f64 + 0.2).ceil() as i32);
    let spots: Vec<[i32; 3]> = (0..n[0] * n[1] * n[2]).map(|i| [i % n[0], i / n[0] % n[1], i / n[0] / n[1]].map(|k| k * side)).collect();
    let everything = parts.everything();
    // Without enough room, find about the finest grid that fits. Parts that asked for more than
    // enough give way first.
    let (mut stretch, mut over, mut tries, mut best) = (1.0, 1.0, 0, None);
    let (made, stretch) = loop {
        let plan = Plan { parts, o, unit, factor: factor * stretch, thin: base / 8.0 * stretch };
        let made = parallel(spots.clone(), |at| {
            let mut own = vec![];
            let node = plan.node(&everything, at, side, &mut own);
            (node, own)
        });
        let count: usize = made.iter().map(|m| m.1.len()).sum();
        let fits = count <= most || stretch > 1e3;
        if fits {
            best = Some((made, stretch));
        } else {
            over = stretch;
        }
        match &best {
            None => stretch *= (count as f64 / most as f64).sqrt().clamp(1.15, 4.0),
            Some((_, s)) if tries < 3 && *s > over * 1.04 => {
                tries += 1;
                stretch = (s * over).sqrt();
            }
            _ => break best.unwrap(),
        }
    };
    let (mut top, mut all) = (vec![], vec![]);
    for (mut node, own) in made {
        renumber(&mut node, all.len() as u32);
        top.push(node);
        all.extend(own);
    }
    let g = Grid { parts, o, unit, side, n, top };
    parallel(all.chunks_mut(16).collect(), |c| {
        for b in c {
            g.sample(b, [0; 3], [N; 3]);
            let long = N * b.u;
            b.finer = (0..27).any(|k| g.split_at([0, 1, 2].map(|i| b.o[i] + (k / [1, 3, 9][i] % 3 - 1) * long), long));
        }
    });
    let all = &all[..];
    let every = |f: &(dyn Fn(u32) -> Vec<Edge> + Sync)| {
        let ids: Vec<u32> = (0..all.len() as u32).collect();
        parallel(ids.chunks(16).collect(), |c| c.iter().map(|i| f(*i)).collect::<Vec<_>>()).into_iter().flatten().collect::<Vec<_>>()
    };
    let owned = every(&|i| g.edges(all, i));
    let mut first = vec![0u32];
    for e in &owned {
        first.push(first[first.len() - 1] + e.len() as u32);
    }

    // For each block: which crossings touch each cell, and which of them belong together.
    let mut touch: Vec<Vec<(u16, u32)>> = vec![vec![]; all.len()];
    for (b, list) in owned.iter().enumerate() {
        for (k, e) in list.iter().enumerate() {
            for (j, c) in e.cells.iter().enumerate() {
                if c.0 != NONE && !e.cells[..j].contains(c) {
                    touch[c.0 as usize].push((c.1, first[b] + k as u32));
                }
            }
        }
    }
    let ids: Vec<u32> = (0..all.len() as u32).collect();
    let found = parallel(ids.chunks(16).collect(), |c| c.iter().flat_map(|i| g.links(all, &owned, &first, *i)).collect::<Vec<_>>());
    let mut links: Vec<Vec<(u16, u32, u32)>> = vec![vec![]; all.len()];
    for (b, c, e, f) in found.into_iter().flatten() {
        links[b as usize].push((c, e, f));
    }
    let get = |e: u32| {
        let b = first.partition_point(|x| *x <= e) - 1;
        &owned[b][(e - first[b]) as usize]
    };

    // One vertex for each group of crossings in a cell.
    let jobs: Vec<_> = touch.into_iter().zip(links).enumerate().collect();
    let made = parallel(jobs, |(b, (mut touch, mut links))| {
        touch.sort_unstable();
        links.sort_unstable();
        let block = &all[b];
        let size = block.u as f64 * unit;
        let (mut verts, mut table) = (vec![], Vec::with_capacity(touch.len()));
        let mut l = 0;
        for cell in touch.chunk_by(|x, y| x.0 == y.0) {
            let id = cell[0].0;
            let mut group: Vec<usize> = (0..cell.len()).collect();
            while l < links.len() && links[l].0 < id {
                l += 1;
            }
            while l < links.len() && links[l].0 == id {
                let spot = |e: u32| cell.binary_search_by_key(&e, |c| c.1).ok();
                if let (Some(x), Some(y)) = (spot(links[l].1), spot(links[l].2)) {
                    let (x, y) = (group[x], group[y]);
                    group.iter_mut().filter(|v| **v == x).for_each(|v| *v = y);
                }
                l += 1;
            }
            let i = id as i32;
            let low = g.at([0, 1, 2].map(|k| block.o[k] + [i % N, i / N % N, i / N / N][k] * block.u));
            for k in 0..cell.len() {
                if group[..k].contains(&group[k]) {
                    continue;
                }
                let pts: Vec<(V, V)> = (k..cell.len()).filter(|j| group[*j] == group[k]).map(|j| get(cell[j].1)).map(|e| (e.p, e.n)).collect();
                table.extend((k..cell.len()).filter(|j| group[*j] == group[k]).map(|j| (id, cell[j].1, verts.len() as u32)));
                verts.push(fit(&pts, low, size));
            }
        }
        table.sort_unstable();
        (verts, table)
    });
    let (mut v, mut cell, mut tables, mut base_of) = (vec![], vec![], vec![], vec![]);
    for (b, (verts, table)) in made.into_iter().enumerate() {
        base_of.push(v.len() as u32);
        cell.extend(std::iter::repeat_n(all[b].u as f64 * unit, verts.len()));
        v.extend(verts);
        tables.push(table);
    }

    // One face for every crossed edge, joining the cells around it.
    let f = parallel(ids.chunks(16).collect(), |c| {
        let mut f: Vec<[u32; 3]> = vec![];
        for b in c.iter().map(|b| *b as usize) {
            for (k, e) in owned[b].iter().enumerate() {
                let id = first[b] + k as u32;
                let mut c: Vec<u32> = vec![];
                for (block, cell) in e.cells.iter().filter(|c| c.0 != NONE) {
                    let t = &tables[*block as usize];
                    if let Ok(i) = t.binary_search_by_key(&(*cell, id), |x| (x.0, x.1)) {
                        c.push(base_of[*block as usize] + t[i].2);
                    }
                }
                c.dedup();
                if c.len() > 1 && c[0] == c[c.len() - 1] {
                    c.pop();
                }
                if e.flip {
                    c.reverse();
                }
                match c[..] {
                    [x, y, z] => f.push([x, y, z]),
                    [w, x, y, z] => {
                        // Split along the diagonal that stays closer to the real surface.
                        let off = |i: u32, j: u32| parts.dist(mul(add(v[i as usize], v[j as usize]), 0.5)).abs();
                        if off(w, y) <= off(x, z) + unit * 1e-6 {
                            f.extend([[w, x, y], [w, y, z]]);
                        } else {
                            f.extend([[w, x, z], [x, y, z]]);
                        }
                    }
                    _ => {}
                }
            }
        }
        f
    })
    .concat();
    let sizes = || all.iter().map(|b| b.u);
    let (small, large) = (sizes().min().unwrap_or(1), sizes().max().unwrap_or(1));
    Raw { mesh: Mesh { v, f }, cell, coarse: large as f64 * unit, fine: small as f64 * unit, stretch }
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
