//! Gives triangles their colours, and cuts them where two colours meet so the line stays crisp.

use crate::math::*;
use crate::mesh::{parallel, Mesh, Raw};
use std::collections::HashMap;

/// Colours this close can fade into each other without a visible line.
fn alike(a: u32, b: u32) -> bool {
    let off = |s: u32| (a >> s & 255).abs_diff(b >> s & 255);
    a >> 24 == b >> 24 && off(0) + off(8) + off(16) <= 40
}

/// One colour per triangle, after cutting the triangles that a line between colours runs through.
pub fn split(raw: Raw, owners: &[(usize, Option<u32>)], at: impl Fn(V) -> u32 + Sync) -> (Raw, Vec<u32>) {
    let Raw { mesh: Mesh { mut v, f }, mut cell, coarse, fine, stretch } = raw;
    let own = |i: u32| owners[i as usize].1.unwrap_or(crate::export::PLAIN);
    let mut lines: Vec<(u32, u32)> = f
        .iter()
        .flat_map(|f| (0..3).map(move |k| (f[k], f[(k + 1) % 3])))
        .filter(|(a, b)| a < b && !alike(own(*a), own(*b)))
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let cuts = parallel(lines.chunks(512).collect(), |c| {
        c.iter()
            .map(|&(a, b)| {
                let (p, q) = (v[a as usize], v[b as usize]);
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..8 {
                    let t = (lo + hi) / 2.0;
                    if alike(at(add(p, mul(sub(q, p), t))), own(a)) { lo = t } else { hi = t }
                }
                (lo + hi) / 2.0
            })
            .collect::<Vec<f64>>()
    })
    .concat();
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    for ((a, b), t) in lines.into_iter().zip(cuts) {
        // A line that passes this close to a corner may as well go through it.
        if !(0.15..=0.85).contains(&t) {
            continue;
        }
        let (p, q) = (v[a as usize], v[b as usize]);
        mid.insert((a, b), v.len() as u32);
        v.push(add(p, mul(sub(q, p), t)));
        cell.push(cell[a as usize].min(cell[b as usize]));
    }
    let mut out: Vec<[u32; 3]> = Vec::with_capacity(f.len());
    for t in f {
        let m: [Option<u32>; 3] = std::array::from_fn(|k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            mid.get(&(a.min(b), a.max(b))).copied()
        });
        match m {
            [None, None, None] => out.push(t),
            [Some(x), Some(y), Some(z)] => out.extend([[t[0], x, z], [x, t[1], y], [z, y, t[2]], [x, y, z]]),
            _ => {
                // Turn the triangle so that its first side is cut and its last is not.
                let k = (0..3).find(|&k| m[k].is_some() && m[(k + 2) % 3].is_none()).unwrap();
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let x = m[k].unwrap();
                match m[(k + 1) % 3] {
                    None => out.extend([[a, x, c], [x, b, c]]),
                    Some(y) => out.extend([[x, b, y], [a, x, y], [a, y, c]]),
                }
            }
        }
    }
    let middle = |f: &[u32; 3]| mul(f.iter().fold([0.0; 3], |a, i| add(a, v[*i as usize])), 1.0 / 3.0);
    let color = parallel(out.chunks(4096).collect(), |c| c.iter().map(|f| at(middle(f))).collect::<Vec<_>>()).concat();
    (Raw { mesh: Mesh { v, f: out }, cell, coarse, fine, stretch }, color)
}

/// A colour for each corner, so that colours can fade across a triangle.
pub fn corners(m: &Mesh, color: &[u32], at: impl Fn(V) -> u32 + Sync) -> Vec<[u32; 3]> {
    let jobs: Vec<usize> = (0..m.f.len()).collect();
    parallel(jobs.chunks(4096).collect(), |c| {
        c.iter()
            .map(|&i| {
                let p = m.f[i].map(|x| m.v[x as usize]);
                let mid = mul(add(add(p[0], p[1]), p[2]), 1.0 / 3.0);
                // Looking slightly inside keeps a corner on the line from taking the wrong side's colour.
                p.map(|q| at(add(mul(q, 0.94), mul(mid, 0.06)))).map(|c| if alike(c, color[i]) { c } else { color[i] })
            })
            .collect::<Vec<_>>()
    })
    .concat()
}
