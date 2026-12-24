//! Shapes as signed distance functions: negative inside, positive outside.
//! No function here ever overstates the distance to the surface, which the mesher relies on.

use crate::loft::Skin;
use crate::math::*;
use crate::relief::Relief;
use std::f64::consts::TAU;

pub type P2 = [f64; 2];

pub enum Solid {
    /// `rc` rounds the four upright edges only; `rd` rounds every edge.
    Box { h: V, rd: f64, rc: f64 },
    Cyl { r: f64, hh: f64, rd: f64 },
    Sphere { r: f64 },
    Ellipsoid { a: V },
    Capsule { r: f64, hh: f64 },
    Torus { ring: f64, r: f64 },
    /// Outline in x,y pulled along z. `pts` is already shrunk by `rd`.
    Extrude { pts: Chain<2>, hh: f64, rd: f64 },
    /// Outline in (radius, z) spun about z. `pts` is already shrunk by `rd`.
    Revolve { pts: Chain<2>, rd: f64 },
    /// `flat` ends are cut square instead of rounded.
    Tube { pts: Chain<3>, r: f64, flat: Option<Ends> },
    /// Lines in x,y with a thickness, pulled along z. Also used for text.
    Wall { lines: Vec<Chain<2>>, w: f64, hh: f64, rd: f64 },
    Thread(Thread),
    Coil(Coil),
    Loft(Skin),
    Group(Vec<Part>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Add,
    Cut,
    Keep,
    /// Raises, sinks or only colours the surface of everything before it, inside this shape.
    Panel,
}

pub struct Hollow {
    pub wall: f64,
    /// Open faces: axis, sign, where the face is, and where the walls start to run straight.
    pub open: Vec<(usize, f64, f64, f64)>,
    /// The outside also runs straight, used for rounded shapes.
    pub straight: bool,
}

pub struct Part {
    pub id: String,
    pub op: Op,
    pub blend: f64,
    /// For a panel: how far it stands out. Below 0 it is sunk in, and 0 only colours.
    pub raise: f64,
    /// A colour. The top byte is the finish.
    pub color: Option<u32>,
    /// The colour fades in over this many mm from the shape's edge.
    pub soft: f64,
    pub solid: Solid,
    pub hollow: Option<Hollow>,
    pub scale: V,
    pub relief: Vec<Relief>,
    /// The grid size that shows this part well.
    pub fine: f64,
    /// A smaller grid than this shows nothing more.
    pub enough: f64,
    pub at: Vec<Xf>,
    /// Bounding box in the shape's own space: its centre and half its size.
    pub bbox: (V, V),
}

/// A line through many points. Runs of segments are boxed so far ones can be skipped.
pub struct Chain<const N: usize> {
    pub pts: Vec<[f64; N]>,
    boxes: Vec<([f64; N], [f64; N])>,
}

const RUN: usize = 8;

impl<const N: usize> Chain<N> {
    pub fn new(pts: Vec<[f64; N]>) -> Self {
        let boxes = (0..pts.len().max(2) - 1)
            .step_by(RUN)
            .map(|i| {
                let run = &pts[i..(i + RUN + 1).min(pts.len())];
                let side = |f: fn(f64, f64) -> f64| std::array::from_fn(|k| run.iter().map(|p| p[k]).reduce(f).unwrap());
                (side(f64::min), side(f64::max))
            })
            .collect();
        Chain { pts, boxes }
    }

    /// The line joined back to its start.
    pub fn closed(mut pts: Vec<[f64; N]>) -> Self {
        pts.push(pts[0]);
        Chain::new(pts)
    }

    fn run(&self, i: usize) -> &[[f64; N]] {
        &self.pts[i * RUN..(i * RUN + RUN + 1).min(self.pts.len())]
    }

    /// Squared distance from `p` to run `i`'s box.
    fn away(&self, i: usize, p: &[f64; N]) -> f64 {
        let (lo, hi) = &self.boxes[i];
        (0..N).map(|k| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0).powi(2)).sum()
    }

    /// Squared distance, or `best` if that is smaller.
    fn dist2(&self, p: [f64; N], mut best: f64) -> f64 {
        for i in 0..self.boxes.len() {
            if self.away(i, &p) < best {
                best = self.run(i).windows(2).fold(best, |b, w| b.min(seg(&p, &w[0], &w[1])));
            }
        }
        best
    }
}

/// Square ends of a tube: where each is, which way it faces, and how many segments belong to it.
pub struct Ends {
    pub at: [(V, V); 2],
    pub own: [usize; 2],
}

/// A core with a helical ridge around it. The ridge starts at +x at the bottom.
pub struct Thread {
    pub core: f64,
    pub outer: f64,
    /// Half the ridge's width at the core and at the tip.
    pub root: f64,
    pub tip: f64,
    pub pitch: f64,
    pub hand: f64,
    pub hh: f64,
}

/// A round wire along a helix. It starts at +x at the bottom.
pub struct Coil {
    pub ring: f64,
    pub r: f64,
    pub pitch: f64,
    pub turns: f64,
    pub hand: f64,
}

impl Thread {
    /// Signed distance to the ridge's outline, at radius `r` and height `u` from the ridge's middle.
    fn profile(&self, r: f64, u: f64) -> f64 {
        let (c, o) = (self.core, self.outer);
        let edge = [[c, self.pitch - self.root], [c, self.root], [o, self.tip], [o, 0.0]];
        let d = edge.windows(2).map(|w| seg(&[r, u], &w[0], &w[1])).fold(f64::INFINITY, f64::min).sqrt();
        let inside = r < c || r < o && u < self.root - (self.root - self.tip) * (r - c) / (o - c);
        if inside { -d } else { d }
    }

    fn dist(&self, p: V) -> f64 {
        let r = p[0].hypot(p[1]);
        let u = p[2] + self.hh - self.hand * self.pitch * p[1].atan2(p[0]) / TAU;
        let u = (u - self.pitch * (u / self.pitch).round()).abs();
        // The slope of the thread makes the outline look further away than it is.
        let deep = self.root.min(self.outer - self.core);
        let lean = 1f64.hypot(self.pitch / (TAU * (self.core - deep).max(self.core * 0.1)));
        let d = if r < self.core {
            -(self.core - r).max(-self.profile(self.core, u) / lean)
        } else {
            self.profile(r, u) / lean
        };
        d.max(p[2].abs() - self.hh)
    }
}

impl Coil {
    pub fn half(&self) -> f64 {
        self.pitch * self.turns / 2.0
    }

    fn dist(&self, p: V) -> f64 {
        let (r, z, a) = (p[0].hypot(p[1]), p[2] + self.half(), self.hand * p[1].atan2(p[0]));
        let (c, end) = (self.pitch / TAU, self.turns * TAU);
        let far = |f: f64| (self.ring - r).powi(2) + 2.0 * self.ring * r * (1.0 - (f - a).cos()) + (z - c * f).powi(2);
        // On each turn the nearest point lies between the point's own angle and its own height.
        let turn = |k: f64| {
            let (g, f0) = (self.ring * r, a + TAU * k);
            let (x0, cc) = (z / c - f0, c * c);
            let (side, x0) = (x0.signum(), x0.abs());
            // Past this angle the wire only moves away again.
            let most = if cc < g { (-cc / g).acos() } else { TAU / 2.0 };
            let (mut lo, mut hi) = (0.0, x0.min(most));
            let mut x = (x0 * cc / (g + cc)).min(hi);
            for _ in 0..8 {
                let f = g * x.sin() + cc * (x - x0);
                if f > 0.0 { hi = x } else { lo = x }
                let next = x - f / (g * x.cos() + cc);
                x = if next >= lo && next <= hi { next } else { (lo + hi) / 2.0 };
            }
            f0 + side * x
        };
        let k = ((z / c - a) / TAU).round();
        let best = turn(k);
        let mut d = far(best.clamp(0.0, end));
        if !(0.0..=end).contains(&best) {
            // Past an end, the nearest point can be the end itself or the last full turn.
            let last = k.min(((end - a) / TAU).floor()).max((-a / TAU).ceil());
            for f in [0.0, end, turn(last), turn(last - 1.0), turn(last + 1.0)] {
                d = d.min(far(f.clamp(0.0, end)));
            }
        }
        d.sqrt() - self.r
    }
}

/// Squared distance from `p` to the segment from `a` to `b`.
fn seg<const N: usize>(p: &[f64; N], a: &[f64; N], b: &[f64; N]) -> f64 {
    let (mut ee, mut we) = (0.0, 0.0);
    for i in 0..N {
        ee += (b[i] - a[i]) * (b[i] - a[i]);
        we += (p[i] - a[i]) * (b[i] - a[i]);
    }
    let t = (we / ee.max(1e-300)).clamp(0.0, 1.0);
    (0..N).map(|i| (p[i] - a[i] - (b[i] - a[i]) * t).powi(2)).sum()
}

/// Distance to a closed outline. With `spun`, edges lying on the axis are not surface.
fn outline(line: &Chain<2>, p: P2, spun: bool) -> f64 {
    let (mut d, mut inside) = (f64::INFINITY, false);
    for i in 0..line.boxes.len() {
        let (lo, hi) = line.boxes[i];
        let near = line.away(i, &p) < d;
        let level = p[1] >= lo[1] && p[1] <= hi[1] && p[0] <= hi[0];
        if !near && !level {
            continue;
        }
        for w in line.run(i).windows(2) {
            let (a, b) = (w[0], w[1]);
            if near && !(spun && a[0] == 0.0 && b[0] == 0.0) {
                d = d.min(seg(&p, &a, &b));
            }
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
        }
    }
    if inside { -d.sqrt() } else { d.sqrt() }
}

fn corner(a: f64, b: f64) -> f64 {
    a.max(b).min(0.0) + a.max(0.0).hypot(b.max(0.0))
}

impl Solid {
    pub fn dist(&self, p: V) -> f64 {
        match self {
            Solid::Box { h, rd, rc } if rc > rd => {
                let q = [p[0].abs() - h[0] + rc, p[1].abs() - h[1] + rc];
                corner(corner(q[0], q[1]) - rc + rd, p[2].abs() - h[2] + rd) - rd
            }
            Solid::Box { h, rd, .. } => {
                let q = [p[0].abs() - h[0] + rd, p[1].abs() - h[1] + rd, p[2].abs() - h[2] + rd];
                let out = [q[0].max(0.0), q[1].max(0.0), q[2].max(0.0)];
                len(out) + q[0].max(q[1]).max(q[2]).min(0.0) - rd
            }
            Solid::Cyl { r, hh, rd } => corner(p[0].hypot(p[1]) - r + rd, p[2].abs() - hh + rd) - rd,
            Solid::Sphere { r } => len(p) - r,
            Solid::Ellipsoid { a } => {
                let k = len([p[0] / a[0], p[1] / a[1], p[2] / a[2]]);
                (k - 1.0) * a[0].min(a[1]).min(a[2])
            }
            Solid::Capsule { r, hh } => len([p[0], p[1], p[2] - p[2].clamp(-hh, *hh)]) - r,
            Solid::Torus { ring, r } => (p[0].hypot(p[1]) - ring).hypot(p[2]) - r,
            Solid::Extrude { pts, hh, rd } => corner(outline(pts, [p[0], p[1]], false), p[2].abs() - hh + rd) - rd,
            Solid::Revolve { pts, rd } => outline(pts, [p[0].hypot(p[1]), p[2]], true) - rd,
            Solid::Tube { pts, r, flat: None } => pts.dist2(p, f64::INFINITY).sqrt() - r,
            Solid::Tube { pts, r, flat: Some(ends) } => {
                let line = &pts.pts;
                let n = line.len() - 1;
                let (a, b) = (ends.own[0], n - ends.own[1]);
                let part = |i: usize, j: usize| line[i..=j].windows(2).map(|w| seg(&p, &w[0], &w[1])).fold(f64::INFINITY, f64::min).sqrt() - r;
                let past = |e: usize| dot(sub(p, ends.at[e].0), ends.at[e].1);
                if a >= b {
                    return part(0, n).max(past(0)).max(past(1));
                }
                let first = part(0, a).max(past(0));
                let last = part(b, n).max(past(1));
                first.min(last).min(part(a, b))
            }
            Solid::Wall { lines, w, hh, rd } => {
                let d = lines.iter().fold(f64::INFINITY, |d, l| l.dist2([p[0], p[1]], d)).sqrt();
                corner(d - w + rd, p[2].abs() - hh + rd) - rd
            }
            Solid::Thread(t) => t.dist(p),
            Solid::Coil(c) => c.dist(p),
            Solid::Loft(s) => s.dist(p),
            Solid::Group(parts) => dist(parts, p),
        }
    }

    /// How far the shape reaches in direction `d` (a unit vector).
    pub fn reach(&self, d: V) -> f64 {
        let flat = d[0].hypot(d[1]);
        match self {
            Solid::Box { h, rd, rc } if rc > rd => {
                d[0].abs() * (h[0] - rc) + d[1].abs() * (h[1] - rc) + flat * (rc - rd) + d[2].abs() * (h[2] - rd) + rd
            }
            Solid::Box { h, rd, .. } => (0..3).map(|i| d[i].abs() * (h[i] - rd)).sum::<f64>() + rd,
            Solid::Cyl { r, hh, rd } => flat * (r - rd) + d[2].abs() * (hh - rd) + rd,
            Solid::Sphere { r } => *r,
            Solid::Ellipsoid { a } => len([a[0] * d[0], a[1] * d[1], a[2] * d[2]]),
            Solid::Capsule { r, hh } => d[2].abs() * hh + r,
            Solid::Torus { ring, r } => flat * ring + r,
            Solid::Extrude { pts, hh, rd } => {
                top(pts.pts.iter().map(|q| q[0] * d[0] + q[1] * d[1])) + d[2].abs() * (hh - rd) + rd
            }
            Solid::Revolve { pts, rd } => top(pts.pts.iter().map(|q| q[0] * flat + q[1] * d[2])) + rd,
            Solid::Tube { pts, r, flat: None } => top(pts.pts.iter().map(|q| dot(*q, d))) + r,
            Solid::Tube { pts, r, flat: Some(ends) } => {
                // Discs at the ends, balls everywhere between.
                let disc = |e: &(V, V)| dot(e.0, d) + r * (1.0 - dot(e.1, d).powi(2)).max(0.0).sqrt();
                let n = pts.pts.len();
                let side = |i: usize, t: V| dot(pts.pts[i], d) + r * (1.0 - dot(t, d).powi(2)).max(0.0).sqrt();
                let along = (1..n - 1).map(|i| side(i, unit(sub(pts.pts[i], pts.pts[i - 1]))).max(side(i, unit(sub(pts.pts[i + 1], pts.pts[i])))));
                top(along).max(disc(&ends.at[0])).max(disc(&ends.at[1]))
            }
            Solid::Wall { lines, w, hh, rd } => {
                top(lines.iter().flat_map(|l| &l.pts).map(|q| q[0] * d[0] + q[1] * d[1])) + flat * (w - rd) + d[2].abs() * (hh - rd) + rd
            }
            Solid::Thread(t) => flat * t.outer + d[2].abs() * t.hh,
            Solid::Coil(c) => flat * c.ring + d[2].abs() * c.half() + c.r,
            Solid::Loft(s) => s.reach(d),
            Solid::Group(parts) => reach(parts, d),
        }
    }
}

fn top(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, f64::max)
}

/// Reach of a list of parts. Cuts are ignored, so this can be larger than the real thing.
pub fn reach(parts: &[Part], d: V) -> f64 {
    parts.iter().fold(f64::NEG_INFINITY, |m, p| match p.op {
        Op::Add => m.max(p.reach(d)),
        Op::Cut | Op::Panel => m,
        Op::Keep => m.min(p.reach(d)),
    })
}

impl Part {
    /// Distance in the shape's own space, or less, from its bounding box alone.
    pub fn at_least(&self, q: V) -> f64 {
        let (c, h) = &self.bbox;
        let e = [0, 1, 2].map(|i| (q[i] - c[i]).abs() - h[i]);
        len(e.map(|x| x.max(0.0))) + e[0].max(e[1]).max(e[2]).min(0.0)
    }

    /// Distance in the shape's own space.
    pub fn own(&self, p: V) -> f64 {
        self.finish(self.plain(self.enter(p)), p)
    }

    /// From the part's space to the space its shape is described in.
    pub fn enter(&self, p: V) -> V {
        if self.scale == [1.0; 3] { p } else { [p[0] / self.scale[0], p[1] / self.scale[1], p[2] / self.scale[2]] }
    }

    pub fn squeeze(&self) -> f64 {
        self.scale[0].min(self.scale[1]).min(self.scale[2])
    }

    /// Turn the plain shape's distance into this part's, adding its scale and relief.
    pub fn finish(&self, d: f64, p: V) -> f64 {
        let mut d = d * self.squeeze();
        if !self.relief.is_empty() {
            let (mut up, mut steep, mut most) = (0.0, 1.0, 0.0);
            for r in &self.relief {
                up += r.height(p);
                steep += r.slope();
                most += r.amp;
            }
            // Away from the surface the plain shape says more than the relief does.
            d = ((d - up) / steep).clamp(d - most, d + most);
        }
        d
    }

    /// The grid this part asks for, when everything is to be `factor` times as coarse as usual.
    pub fn grid(&self, factor: f64) -> f64 {
        // When room is short, steps and lines on the surface become rough before solid parts, which
        // would fall to pieces.
        let factor = if self.op == Op::Panel || factor < 1.5 { factor } else { (factor / 4.0).max(1.5) };
        (self.fine * factor).max(self.enough)
    }

    /// How much the distance grows per mm close to the surface, which relief makes smaller.
    pub fn ease(&self) -> f64 {
        let inner = if let Solid::Group(parts) = &self.solid { ease(parts) } else { 1.0 };
        inner / (1.0 + self.relief.iter().map(|r| r.slope()).sum::<f64>())
    }

    /// How far outside its plain shape a part can stand.
    pub fn swell(&self) -> f64 {
        let own: f64 = self.relief.iter().map(|r| r.amp).sum();
        let inner = if let Solid::Group(parts) = &self.solid { swell(parts) } else { 0.0 };
        own + inner * self.scale[0].max(self.scale[1]).max(self.scale[2])
    }

    fn plain(&self, p: V) -> f64 {
        let Some(h) = &self.hollow else { return self.solid.dist(p) };
        let mut q = p;
        let mut beyond = f64::NEG_INFINITY;
        for &(ax, s, face, plane) in &h.open {
            beyond = beyond.max(p[ax] * s - face);
            if q[ax] * s > plane {
                q[ax] = plane * s;
            }
        }
        // At an open face the walls run straight up, so a rounded shape still gets a flat rim.
        let inner = self.solid.dist(q);
        let outer = if h.straight { inner.max(beyond) } else { self.solid.dist(p) };
        outer.max(-(inner + h.wall))
    }

    /// Distance to the nearest copy, or None when every copy is further than `limit`.
    pub fn near(&self, p: V, limit: f64) -> Option<f64> {
        let mut best = limit;
        let mut hit = false;
        for x in &self.at {
            let q = x.unrot(sub(p, x.t));
            if self.at_least(q) < best {
                let d = self.own(q);
                if d < best {
                    best = d;
                    hit = true;
                }
            }
        }
        hit.then_some(best)
    }

    pub fn dist(&self, p: V) -> f64 {
        self.near(p, f64::INFINITY).unwrap_or(f64::INFINITY)
    }

    pub fn reach(&self, d: V) -> f64 {
        top(self.at.iter().map(|x| {
            let e = x.unrot(d);
            let e = [0, 1, 2].map(|i| e[i] * self.scale[i]);
            dot(x.t, d) + self.solid.reach(unit(e)) * len(e)
        }))
    }

    pub fn set_box(&mut self) {
        for i in 0..3 {
            let k = self.scale[i];
            let (hi, lo) = (k * self.solid.reach(axis(i, 1.0)), -k * self.solid.reach(axis(i, -1.0)));
            self.bbox.0[i] = (hi + lo) / 2.0;
            self.bbox.1[i] = (hi - lo) / 2.0 + 1e-6;
        }
        let bulge = self.swell();
        self.bbox.1 = self.bbox.1.map(|h| h + bulge);
    }
}

pub fn ease(parts: &[Part]) -> f64 {
    parts.iter().filter(|p| p.op == Op::Add).map(|p| p.ease()).fold(1.0, f64::min)
}

/// How far outside their reach these parts can stand, from blends, relief and raised panels.
pub fn swell(parts: &[Part]) -> f64 {
    let most = parts.iter().map(|p| p.blend / 2.0 + if p.op == Op::Add { p.swell() } else { 0.0 }).fold(0.0, f64::max);
    most + parts.iter().filter(|p| p.op == Op::Panel).map(|p| p.raise.max(0.0)).sum::<f64>() / ease(parts)
}

/// Smooth minimum. Only changes the result where the two values are within `k`.
fn soft(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0);
    if h > 0.0 { a.min(b) - h * h / (4.0 * k) } else { a.min(b) }
}

/// Combine the distance so far, `d`, with the next part's, `e`.
pub fn join(s: &Part, d: f64, e: f64) -> f64 {
    let k = s.blend;
    match s.op {
        Op::Add => soft(d, e, k),
        Op::Cut => -soft(-d, e, k),
        Op::Keep => -soft(-d, -e, k),
        Op::Panel if s.raise > 0.0 => d.min(-soft(s.raise - d, -e, k)),
        Op::Panel if s.raise < 0.0 => d.max(soft(d - s.raise, -e, k)),
        Op::Panel => d,
    }
}

/// Combine parts in order. Each comes with a function giving its distance if that is below a limit.
pub fn combine<'a>(items: impl Iterator<Item = (&'a Part, impl Fn(f64) -> Option<f64>)>) -> f64 {
    let mut d = f64::INFINITY;
    for (s, near) in items {
        let limit = match s.op {
            Op::Add => d + s.blend,
            Op::Cut => s.blend - d,
            Op::Keep => f64::INFINITY,
            Op::Panel if s.raise > 0.0 => d,
            Op::Panel if s.raise < 0.0 => -d,
            Op::Panel => continue,
        };
        if let Some(e) = near(limit) {
            d = join(s, d, e);
        }
    }
    d
}

pub fn dist(parts: &[Part], p: V) -> f64 {
    combine(parts.iter().map(|s| (s, move |limit: f64| s.near(p, limit))))
}

/// Which part makes the surface at a place: its index and colour. For each part, `near` gives its
/// distance if that is below a limit, and `color` its colour there.
pub fn whose<'a, N, C>(parts: impl Iterator<Item = (usize, &'a Part, N, C)>) -> (usize, Option<u32>)
where
    N: Fn(f64) -> Option<f64>,
    C: Fn() -> Option<u32>,
{
    let (mut d, mut who, mut color) = (f64::INFINITY, 0, None);
    for (i, s, near, paint) in parts {
        let limit = match s.op {
            Op::Add => d,
            Op::Cut => -d,
            Op::Panel if s.raise > 0.0 => d,
            Op::Panel if s.raise == 0.0 => 1e-9,
            _ => f64::INFINITY,
        };
        let Some(e) = near(limit) else { continue };
        match s.op {
            Op::Add => {
                d = e;
                who = i;
                color = paint();
            }
            Op::Cut => {
                d = -e;
                color = s.color.or(color);
            }
            Op::Keep => d = d.max(e),
            Op::Panel => {
                if s.raise > 0.0 || e <= 1e-9 {
                    if let Some(c) = paint() {
                        let t = if s.soft > 0.0 { (-e / s.soft).clamp(0.0, 1.0) } else { 1.0 };
                        color = Some(blend_color(color.unwrap_or(crate::export::PLAIN), c, t * t * (3.0 - 2.0 * t)));
                    }
                }
                d = join(s, d, e);
            }
        }
    }
    (who, color)
}

pub fn owner(parts: &[Part], p: V) -> (usize, Option<u32>) {
    whose(parts.iter().enumerate().map(|(i, s)| (i, s, move |limit| s.near(p, limit), move || s.color.or_else(|| s.inner_color(p)))))
}

impl Part {
    fn inner_color(&self, p: V) -> Option<u32> {
        let Solid::Group(parts) = &self.solid else { return None };
        let local = self.at.iter().map(|x| x.unrot(sub(p, x.t)));
        let q = local.min_by(|a, b| self.own(*a).total_cmp(&self.own(*b)))?;
        owner(parts, self.enter(q)).1
    }
}

/// `t` of the way from one colour to the other. The finish switches half way.
fn blend_color(a: u32, b: u32, t: f64) -> u32 {
    if t >= 1.0 {
        return b;
    }
    let part = |s: u32| ((a >> s & 255) as f64 * (1.0 - t) + (b >> s & 255) as f64 * t).round() as u32;
    (if t < 0.5 { a } else { b }) & 0xff00_0000 | part(16) << 16 | part(8) << 8 | part(0)
}

/// Move every edge of an outline inwards by `rd`. None if the outline is too small for that.
/// With `spun`, edges on the axis stay put. The outline must run counter-clockwise.
pub fn shrink(pts: &[P2], rd: f64, spun: bool) -> Option<Vec<P2>> {
    if rd == 0.0 {
        return Some(pts.to_vec());
    }
    let n = pts.len();
    // Each edge as a unit normal (pointing in) and an offset.
    let lines: Vec<(P2, f64)> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let l = e[0].hypot(e[1]);
            let m = [-e[1] / l, e[0] / l];
            let by = if spun && a[0] == 0.0 && b[0] == 0.0 { 0.0 } else { rd };
            (m, m[0] * a[0] + m[1] * a[1] + by)
        })
        .collect();
    let mut out = vec![];
    for i in 0..n {
        let ((m, c), (k, d)) = (lines[(i + n - 1) % n], lines[i]);
        let det = m[0] * k[1] - m[1] * k[0];
        out.push(if det.abs() < 1e-9 {
            [pts[i][0] + k[0] * rd, pts[i][1] + k[1] * rd]
        } else {
            [(c * k[1] - d * m[1]) / det, (m[0] * d - k[0] * c) / det]
        });
    }
    for i in 0..n {
        let (a, b, c, d) = (pts[i], pts[(i + 1) % n], out[i], out[(i + 1) % n]);
        if (b[0] - a[0]) * (d[0] - c[0]) + (b[1] - a[1]) * (d[1] - c[1]) <= 1e-9 {
            return None;
        }
    }
    if spun {
        for p in &mut out {
            if p[0].abs() < 1e-9 {
                p[0] = 0.0;
            }
        }
    }
    Some(out)
}

pub fn area2(pts: &[P2]) -> f64 {
    let n = pts.len();
    (0..n).map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1]).sum::<f64>() / 2.0
}

/// True when any two non-neighbouring edges cross.
pub fn crosses_itself(pts: &[P2]) -> bool {
    let n = pts.len();
    let side = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, d) = (pts[i], pts[i + 1], pts[j], pts[(j + 1) % n]);
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                return true;
            }
        }
    }
    false
}
