//! Turns points with rounded corners and arcs into plain lines. Works in two and three dimensions.
//! Also draws gear outlines.

use std::f64::consts::{PI, TAU};

pub struct Stop<const N: usize> {
    pub p: [f64; N],
    /// Corner radius, 0 for a sharp corner.
    pub r: f64,
    /// Arrive here along the arc through this point.
    pub via: Option<[f64; N]>,
}

/// Lines may stray this far from a true arc, in mm.
const FINE: f64 = 0.004;

fn mix<const N: usize>(a: [f64; N], s: f64, b: [f64; N], t: f64) -> [f64; N] {
    std::array::from_fn(|i| a[i] * s + b[i] * t)
}

fn dot<const N: usize>(a: [f64; N], b: [f64; N]) -> f64 {
    (0..N).map(|i| a[i] * b[i]).sum()
}

fn len<const N: usize>(a: [f64; N]) -> f64 {
    dot(a, a).sqrt()
}

/// Points along an arc about `c`, starting after direction `x` and turning towards `y` by `angle`.
fn sweep<const N: usize>(out: &mut Vec<[f64; N]>, c: [f64; N], r: f64, x: [f64; N], y: [f64; N], angle: f64) {
    let step = 2.0 * (1.0 - (FINE / r).min(0.03)).acos();
    let n = (angle.abs() / step).ceil().clamp(1.0, 720.0) as usize;
    for i in 1..=n {
        let (s, k) = (angle * i as f64 / n as f64).sin_cos();
        out.push(mix(c, 1.0, mix(x, k * r, y, s * r), 1.0));
    }
}

/// On failure, gives the position of the point that is wrong and what is wrong with it.
pub fn trace<const N: usize>(stops: &[Stop<N>], closed: bool) -> Result<Vec<[f64; N]>, (usize, String)> {
    let n = stops.len();
    let mut out = vec![];
    // How much of each point's straight neighbours its corner uses up.
    let mut used = vec![0.0; n];
    let edge = |i: usize| len(mix(stops[(i + 1) % n].p, 1.0, stops[i].p, -1.0));
    let mut turn = vec![0.0; n];
    for (i, s) in stops.iter().enumerate().filter(|(_, s)| s.r > 0.0) {
        if !closed && (i == 0 || i == n - 1) {
            return Err((i, "the first and last point cannot have a corner radius".into()));
        }
        if s.via.is_some() || stops[(i + 1) % n].via.is_some() {
            return Err((i, "a corner radius only works between two straight lines, not next to an arc".into()));
        }
        let (a, b) = (stops[(i + n - 1) % n].p, stops[(i + 1) % n].p);
        let (u, v) = (mix(a, 1.0, s.p, -1.0), mix(b, 1.0, s.p, -1.0));
        let cos = dot(u, v) / (len(u) * len(v));
        turn[i] = PI - cos.clamp(-1.0, 1.0).acos();
        if turn[i] > PI - 1e-3 {
            return Err((i, "the line turns straight back here, so the corner cannot be rounded".into()));
        }
        used[i] = s.r * (turn[i] / 2.0).tan();
    }
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        if used[i] + used[j] > edge(i) + 1e-6 {
            let k = if used[i] > used[j] { i } else { j };
            return Err((k, format!("a corner radius of {} does not fit: the side is {:.2} long and its corners need {:.2}", stops[k].r, edge(i), used[i] + used[j])));
        }
    }
    for (i, s) in stops.iter().enumerate() {
        if let Some(via) = s.via {
            if i == 0 {
                return Err((i, "the first point must be a plain point, not an arc".into()));
            }
            let a = stops[i - 1].p;
            let (u, w) = (mix(via, 1.0, a, -1.0), mix(s.p, 1.0, a, -1.0));
            let (uu, ww, uw) = (dot(u, u), dot(w, w), dot(u, w));
            let k = 2.0 * (uu * ww - uw * uw);
            if k <= 1e-12 * uu * ww || k == 0.0 {
                return Err((i, "the three points of this arc are on one straight line".into()));
            }
            let c = mix(a, 1.0, mix(u, ww * (uu - uw) / k, w, uu * (ww - uw) / k), 1.0);
            let r = len(mix(a, 1.0, c, -1.0));
            let x = mix(a, 1.0 / r, c, -1.0 / r);
            // The second direction, on the side of `via`, or of the end when `via` is opposite.
            let side = |p: [f64; N]| {
                let q = mix(p, 1.0, c, -1.0);
                mix(q, 1.0, x, -dot(q, x))
            };
            let y = if len(side(via)) > 1e-6 * r { side(via) } else { side(s.p) };
            let y = mix(y, 1.0 / len(y), y, 0.0);
            let angle = |p: [f64; N]| {
                let q = mix(p, 1.0, c, -1.0);
                dot(q, y).atan2(dot(q, x)).rem_euclid(TAU)
            };
            let (f, g) = (angle(via), angle(s.p));
            sweep(&mut out, c, r, x, y, if g > f { g } else { g - TAU });
            *out.last_mut().unwrap() = s.p;
        } else if s.r > 0.0 && turn[i] > 1e-6 {
            let (a, b) = (stops[(i + n - 1) % n].p, stops[(i + 1) % n].p);
            let to = |q: [f64; N]| {
                let e = mix(q, 1.0, s.p, -1.0);
                mix(e, 1.0 / len(e), e, 0.0)
            };
            let (u, v) = (to(a), to(b));
            let m = mix(u, 1.0, v, 1.0);
            let c = mix(s.p, 1.0, m, s.r / (turn[i] / 2.0).cos() / len(m));
            let from = mix(s.p, 1.0, u, used[i]);
            let x = mix(from, 1.0 / s.r, c, -1.0 / s.r);
            // The arc leaves along the line's own direction, which is -u.
            out.push(from);
            sweep(&mut out, c, s.r, x, mix(u, -1.0, u, 0.0), turn[i]);
        } else {
            out.push(s.p);
        }
    }
    let same = |a: [f64; N], b: [f64; N]| len(mix(a, 1.0, b, -1.0)) < 1e-9;
    out.dedup_by(|a, b| same(*a, *b));
    if closed && out.len() > 1 && same(out[0], out[out.len() - 1]) {
        out.pop();
    }
    Ok(out)
}

/// Outline of a gear with 20 degree involute teeth. The first tooth points at +x.
pub fn gear(teeth: usize, module: f64) -> Vec<[f64; 2]> {
    let z = teeth as f64;
    let pitch = module * z / 2.0;
    let base = pitch * 20f64.to_radians().cos();
    let (foot, top) = (pitch - 1.25 * module, pitch + module);
    let inv = |a: f64| a.tan() - a;
    // Half the angle a tooth covers at radius r.
    let half = |r: f64| PI / (2.0 * z) + inv(20f64.to_radians()) - inv((base / r.max(base)).min(1.0).acos());
    let low = base.max(foot);
    let mut side: Vec<(f64, f64)> = if foot < low { vec![(foot, half(low))] } else { vec![] };
    for i in 0..=10 {
        let r = low + (top - low) * i as f64 / 10.0;
        side.push((r, half(r).max(0.02 / z)));
    }
    let mut out = vec![];
    for t in 0..teeth {
        let mid = TAU * t as f64 / z;
        let at = |r: f64, a: f64| [r * (mid + a).cos(), r * (mid + a).sin()];
        out.extend(side.iter().map(|(r, a)| at(*r, -a)));
        out.push(at(top, 0.0));
        out.extend(side.iter().rev().map(|(r, a)| at(*r, *a)));
        out.push(at(foot, PI / z));
    }
    out
}
