//! Finds the few parts that matter at each place, so models with many parts stay quick to build.
//! Space is split into cubes. Each cube keeps only the parts that can affect the surface inside it.
//! This relies on every shape's distance changing by at most 1 mm per mm moved.

use crate::math::*;
use crate::mesh::parallel;
use crate::shape::*;

/// One part, with the copies of it that matter here.
struct Pick<'a> {
    i: usize,
    part: &'a Part,
    at: Vec<Spot<'a>>,
}

struct Spot<'a> {
    x: Xf,
    /// For a group: what is left of its own parts.
    inner: Option<Vec<Pick<'a>>>,
}

enum Node<'a> {
    Leaf(Vec<Pick<'a>>),
    Split(Vec<Node<'a>>),
}

pub struct Field<'a> {
    parts: &'a [Part],
    lo: V,
    /// Side of a top cube.
    side: f64,
    n: [usize; 3],
    tree: Vec<Node<'a>>,
}

const TOP: f64 = 4.0;
const DEPTH: usize = 4;

fn whole(parts: &[Part]) -> Vec<Pick<'_>> {
    let inner = |p: &'_ Part| -> bool { matches!(p.solid, Solid::Group(_)) && p.hollow.is_none() };
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let spot = |x: &Xf| Spot { x: *x, inner: if let (true, Solid::Group(g)) = (inner(part), &part.solid) { Some(whole(g)) } else { None } };
            Pick { i, part, at: part.at.iter().map(spot).collect() }
        })
        .collect()
}

impl Spot<'_> {
    fn dist(&self, part: &Part, q: V) -> f64 {
        match &self.inner {
            Some(v) => value(v, q),
            None => part.own(q),
        }
    }
}

impl Pick<'_> {
    fn near(&self, p: V, limit: f64) -> Option<f64> {
        let mut best = limit;
        let mut hit = false;
        for s in &self.at {
            let q = s.x.unrot(sub(p, s.x.t));
            if self.part.at_least(q) < best {
                let d = s.dist(self.part, q);
                if d < best {
                    best = d;
                    hit = true;
                }
            }
        }
        hit.then_some(best)
    }
}

fn value(list: &[Pick], p: V) -> f64 {
    combine(list.iter().map(|k| (k.part, move |limit: f64| k.near(p, limit))))
}

fn weight(list: &[Pick]) -> usize {
    list.iter().flat_map(|k| &k.at).map(|s| s.inner.as_ref().map_or(1, |v| weight(v))).sum()
}

/// Drop everything that cannot change the result within `r` of `c`.
fn prune<'a>(list: &[Pick<'a>], c: V, r: f64) -> Vec<Pick<'a>> {
    let two = 2.0 * r + 1e-6;
    let e: Vec<f64> = list.iter().map(|k| k.near(c, f64::INFINITY).unwrap_or(f64::INFINITY)).collect();
    let mut stay = vec![false; list.len()];
    let mut d = f64::INFINITY;
    // The same without blends, as `owner` sees it. Parts that only decide the colour stay too.
    let mut o = f64::INFINITY;
    let mut i = 0;
    while i < list.len() {
        let (op, k) = (list[i].part.op, list[i].part.blend);
        if op == Op::Add && k == 0.0 {
            // Plain parts in a row are interchangeable, so all are compared with the nearest.
            let end = (i..list.len()).find(|&j| list[j].part.op != Op::Add || list[j].part.blend > 0.0).unwrap_or(list.len());
            d = e[i..end].iter().fold(d, |a, b| a.min(*b));
            o = e[i..end].iter().fold(o, |a, b| a.min(*b));
            for j in i..end {
                stay[j] = e[j] <= d.max(o) + two;
            }
            i = end;
            continue;
        }
        stay[i] = match op {
            Op::Add => e[i] <= (d + k).max(o) + two,
            Op::Cut => e[i] <= (k - d).max(-o) + two,
            Op::Keep => e[i] >= (d - k).min(o) - two,
        };
        o = match op {
            Op::Add => o.min(e[i]),
            Op::Cut => o.max(-e[i]),
            Op::Keep => o.max(e[i]),
        };
        d = join(op, k, d, e[i]);
        i += 1;
    }
    let keep = |j: usize| {
        let k = &list[j];
        let at = k.at.iter().filter_map(|s| {
            let q = s.x.unrot(sub(c, s.x.t));
            if k.at.len() > 1 && (k.part.at_least(q) > e[j] + two || s.dist(k.part, q) > e[j] + two) {
                return None;
            }
            Some(Spot { x: s.x, inner: s.inner.as_ref().map(|v| prune(v, q, r)) })
        });
        Pick { i: k.i, part: k.part, at: at.collect() }
    };
    (0..list.len()).filter(|&j| stay[j]).map(keep).collect()
}

fn grow<'a>(list: &[Pick<'a>], c: V, half: f64, depth: usize) -> Node<'a> {
    let r = half * 1.7321;
    let mine = prune(list, c, r);
    if depth == 0 || weight(&mine) <= 2 || value(&mine, c).abs() > r {
        return Node::Leaf(mine);
    }
    let h = half / 2.0;
    let corner = |b: usize| add(c, [0, 1, 2].map(|i| if b >> i & 1 == 1 { h } else { -h }));
    Node::Split((0..8).map(|b| grow(&mine, corner(b), h, depth - 1)).collect())
}

impl<'a> Field<'a> {
    /// `lo` and `hi` are the corners of the space that will be looked at most.
    pub fn new(parts: &'a [Part], lo: V, hi: V) -> Field<'a> {
        let size = sub(hi, lo);
        let side = size[0].max(size[1]).max(size[2]) / TOP;
        let n = size.map(|s| (s / side).ceil().max(1.0) as usize);
        let all = whole(parts);
        let tree = if weight(&all) <= 2 {
            vec![]
        } else {
            let cubes: Vec<V> = (0..n[0] * n[1] * n[2]).map(|i| [i % n[0], i / n[0] % n[1], i / n[0] / n[1]].map(|k| k as f64 + 0.5)).collect();
            parallel(cubes, |k| grow(&all, add(lo, mul(k, side)), side / 2.0, DEPTH))
        };
        Field { parts, lo, side, n, tree }
    }

    fn picks(&self, p: V) -> Option<&[Pick<'a>]> {
        let q = mul(sub(p, self.lo), 1.0 / self.side);
        if self.tree.is_empty() || (0..3).any(|i| q[i] < 0.0 || q[i] >= self.n[i] as f64) {
            return None;
        }
        let k = q.map(|x| x as usize);
        let mut f = [0, 1, 2].map(|i| q[i] - k[i] as f64);
        let mut node = &self.tree[k[0] + self.n[0] * (k[1] + self.n[1] * k[2])];
        loop {
            match node {
                Node::Leaf(v) => return Some(v),
                Node::Split(v) => {
                    let mut b = 0;
                    for i in 0..3 {
                        f[i] *= 2.0;
                        if f[i] >= 1.0 {
                            f[i] -= 1.0;
                            b |= 1 << i;
                        }
                    }
                    node = &v[b];
                }
            }
        }
    }

    pub fn dist(&self, p: V) -> f64 {
        self.picks(p).map_or_else(|| dist(self.parts, p), |v| value(v, p))
    }

    /// Which part makes the surface at `p`: its index and colour.
    pub fn owner(&self, p: V) -> (usize, Option<u32>) {
        self.picks(p).map_or_else(|| owner(self.parts.iter().enumerate(), p), |v| owner(v.iter().map(|k| (k.i, k.part)), p))
    }

    pub fn gradient(&self, p: V, h: f64) -> V {
        let mut g = [0.0; 3];
        for i in 0..3 {
            g[i] = self.dist(add(p, axis(i, h))) - self.dist(sub(p, axis(i, h)));
        }
        unit(g)
    }
}
