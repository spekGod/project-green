//! Small ups and downs added to a surface: cloth folds, hair, ribs, weave and roughness.
//! The distance is then divided by how steep the relief can be, so it is never overstated.

use crate::math::*;
use std::f64::consts::TAU;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Folds,
    Strands,
    Rough,
    Ribs,
    Weave,
}

pub const KINDS: [(&str, Kind); 5] =
    [("folds", Kind::Folds), ("strands", Kind::Strands), ("rough", Kind::Rough), ("ribs", Kind::Ribs), ("weave", Kind::Weave)];

impl Kind {
    /// The steepest slope of each pattern, measured over many millions of places, with a margin.
    fn steepest(self) -> f64 {
        match self {
            Kind::Folds => 18.0,
            Kind::Strands => 5.8,
            Kind::Rough => 5.8,
            Kind::Ribs => TAU,
            Kind::Weave => 5.5,
        }
    }

    /// Height between -1 and 1. The pattern repeats about once per unit.
    pub fn height(self, p: V) -> f64 {
        match self {
            Kind::Folds => {
                // Bend the folds so they wander, fork and fade like cloth.
                let bend = noise([p[0] * 0.6 + 7.3, p[1] * 0.6 - 2.1, p[2] * 0.35 + 4.7]);
                let q = [p[0], p[1], p[2] + 0.55 * bend];
                let ridge = |q: V| {
                    let n = noise(q) / 0.28;
                    2.0 / (1.0 + n * n) - 1.0
                };
                let big = ridge(q);
                let small = ridge([q[0] * 1.7 + 3.1, q[1] * 1.7 + 9.2, q[2] * 1.9 - 5.4]);
                0.8 * big + 0.2 * small
            }
            Kind::Strands => (noise(p) + 0.5 * noise([p[0] * 2.1 + 5.2, p[1] * 2.1 - 1.3, p[2] * 2.1 + 8.8])).clamp(-1.0, 1.0),
            Kind::Rough => (noise(p) + 0.5 * noise([p[0] * 2.0 + 5.2, p[1] * 2.0 - 1.3, p[2] * 2.0 + 8.8])).clamp(-1.0, 1.0),
            Kind::Ribs => (p[2] * TAU / 2.0).sin().abs() * 2.0 - 1.0,
            Kind::Weave => {
                let [x, y, z] = p.map(|v| v * TAU / 2.0);
                (x.sin() * y.cos() + y.sin() * z.cos() + z.sin() * x.cos()) / 1.5
            }
        }
    }
}

#[derive(Clone)]
pub struct Relief {
    pub kind: Kind,
    /// Half the height from the lowest to the highest point.
    pub amp: f64,
    /// Turns a place into the pattern's own space, where one unit is one repeat.
    pub map: [V; 3],
    pub shift: V,
    /// Only near these places: centre and radius. Empty means everywhere.
    pub near: Vec<(V, f64)>,
}

impl Relief {
    /// How much the height can change per mm.
    pub fn slope(&self) -> f64 {
        let row = self.map.iter().map(|r| len(*r)).fold(0.0, f64::max);
        let fade = self.near.iter().map(|n| 1.5 / n.1).fold(0.0, f64::max);
        self.amp * (self.kind.steepest() * row + fade)
    }

    pub fn height(&self, p: V) -> f64 {
        let mut w = 1.0;
        if !self.near.is_empty() {
            w = 0.0;
            for (c, r) in &self.near {
                let t = (1.0 - len(sub(p, *c)) / r).clamp(0.0, 1.0);
                w = f64::max(w, t * t * (3.0 - 2.0 * t));
            }
            if w == 0.0 {
                return 0.0;
            }
        }
        let q = add([dot(self.map[0], p), dot(self.map[1], p), dot(self.map[2], p)], self.shift);
        self.amp * w * self.kind.height(q)
    }
}

/// Smooth random hills between about -1 and 1, one per unit (gradient noise).
pub fn noise(p: V) -> f64 {
    let f = p.map(f64::floor);
    let c = f.map(|x| x as i64 as u32);
    let r = sub(p, f);
    let s = r.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let corner = |i: u32, j: u32, k: u32| {
        let mut h = c[0].wrapping_add(i).wrapping_mul(0x9e37_79b1) ^ c[1].wrapping_add(j).wrapping_mul(0x85eb_ca77) ^ c[2].wrapping_add(k).wrapping_mul(0xc2b2_ae3d);
        h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 13;
        let d = [r[0] - i as f64, r[1] - j as f64, r[2] - k as f64];
        let (a, b) = match h >> 8 & 3 {
            0 => (d[0], d[1]),
            1 => (d[1], d[2]),
            _ => (d[2], d[0]),
        };
        (if h & 1 == 0 { a } else { -a }) + (if h & 2 == 0 { b } else { -b })
    };
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let line = |j: u32, k: u32| mix(corner(0, j, k), corner(1, j, k), s[0]);
    mix(mix(line(0, 0), line(1, 0), s[1]), mix(line(0, 1), line(1, 1), s[1]), s[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_pattern_is_steeper_than_it_says() {
        for (name, kind) in KINDS {
            let mut dice = 88172645463325252u64;
            let mut roll = || {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice >> 11) as f64 / (1u64 << 53) as f64
            };
            let (mut worst, mut lo, mut hi): (f64, f64, f64) = (0.0, 9.0, -9.0);
            for _ in 0..1_500_000 {
                let p = [0; 3].map(|_| roll() * 400.0 - 200.0);
                let h = 1e-4;
                let g = [0, 1, 2].map(|i| (kind.height(add(p, axis(i, h))) - kind.height(sub(p, axis(i, h)))) / (2.0 * h));
                worst = worst.max(len(g));
                lo = lo.min(kind.height(p));
                hi = hi.max(kind.height(p));
            }
            println!("{name}: slope {worst:.2} of {:.2}, height {lo:.2} to {hi:.2}", kind.steepest());
            assert!(worst <= kind.steepest() && worst > kind.steepest() * 0.6, "{name}: {worst}");
            assert!(lo >= -1.0001 && hi <= 1.0001, "{name}: {lo} to {hi}");
        }
    }
}
