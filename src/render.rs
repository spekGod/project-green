//! Draws the finished mesh into a picture, on the processor.
//! It draws the exported triangles, not the ideal shape, so what you see is what you get.

use crate::export::corner_normals;
use crate::math::*;
use crate::mesh::{parallel, Mesh};

/// Points per pixel, each way.
const FINE: usize = 2;
const PAPER: V = [250.0, 250.0, 248.0];
/// Marks the solid material seen in a cut.
const INSIDE: V = [9.0; 3];

#[derive(Clone)]
pub struct View {
    pub name: String,
    /// From the object towards the viewer.
    pub to: V,
    /// Which sizes to print.
    show: &'static [usize],
    slice: bool,
    /// Look only at this place: centre and size in mm.
    pub spot: Option<(V, f64)>,
}

const NAMED: [(&str, V, &[usize], bool); 9] = [
    ("above", [0.62, -0.92, 0.7], &[], false),
    ("front", [0.0, -1.0, 0.0], &[0, 2], false),
    ("top", [0.0, 0.0, 1.0], &[0, 1], false),
    ("below", [-0.62, 0.92, -0.7], &[], false),
    ("right", [1.0, 0.0, 0.0], &[1, 2], false),
    ("cut", [0.0, -1.0, 0.0], &[], true),
    ("back", [0.0, 1.0, 0.0], &[0, 2], false),
    ("left", [-1.0, 0.0, 0.0], &[1, 2], false),
    ("bottom", [0.0, 0.0, -1.0], &[0, 1], false),
];

pub const HINT: &str = "use front, back, left, right, top, bottom, above, below, cut or degrees like \"30,15\" (turned, raised); add \"on ID\" or \"at x,y,z size 40\" to look closer";

impl View {
    /// Read "front", "30,15", "front on head" or "front at 0,0,50 size 20".
    pub fn read(text: &str, places: &[(String, V, V)]) -> Result<View, String> {
        let w: Vec<&str> = text.split_whitespace().collect();
        let nums = |s: &str| s.split(',').map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<Vec<_>>>();
        let what = w.first().copied().unwrap_or("");
        let mut v = match NAMED.iter().find(|n| n.0 == what) {
            Some(n) => View { name: n.0.to_uppercase(), to: n.1, show: n.2, slice: n.3, spot: None },
            None => match nums(what).as_deref() {
                Some([turn, tilt]) if tilt.abs() <= 90.0 => {
                    let ((s, c), (up, flat)) = (turn.to_radians().sin_cos(), tilt.to_radians().sin_cos());
                    View { name: what.into(), to: [s * flat, -c * flat, up], show: &[], slice: false, spot: None }
                }
                _ => return Err(format!("unknown view \"{what}\"")),
            },
        };
        v.spot = match w[1.min(w.len())..] {
            [] => None,
            ["on", id] => {
                let Some((_, lo, hi)) = places.iter().find(|p| p.0 == id) else { return Err(format!("no part has the id \"{id}\"")) };
                v.name += &format!(" {}", id.to_uppercase());
                let size = sub(*hi, *lo);
                Some((mul(add(*lo, *hi), 0.5), size[0].max(size[1]).max(size[2]) * 1.1))
            }
            ["at", at, "size", size] => match (nums(at).as_deref(), size.parse::<f64>()) {
                (Some([x, y, z]), Ok(s)) if s > 0.0 => Some(([*x, *y, *z], s)),
                _ => return Err(format!("cannot read \"{text}\"")),
            },
            _ => return Err(format!("cannot read \"{text}\"")),
        };
        Ok(v)
    }
}

/// A finished picture.
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize) -> Image {
        Image { w, h, rgb: vec![PAPER[0] as u8; w * h * 3] }
    }

    pub fn put(&mut self, from: &Image, x: usize, y: usize) {
        for r in 0..from.h.min(self.h - y) {
            let at = ((y + r) * self.w + x) * 3;
            self.rgb[at..at + from.w * 3].copy_from_slice(&from.rgb[r * from.w * 3..(r + 1) * from.w * 3]);
        }
    }
}

/// How places in the model become places in the picture.
pub struct Camera {
    pub to: V,
    pub right: V,
    pub up: V,
    mid: V,
    /// Pixels per mm.
    pub scale: f64,
    centre: [f64; 2],
}

impl Camera {
    fn new(to: V, lo: V, hi: V, w: f64, h: f64, edge: f64) -> Camera {
        let to = unit(to);
        let right = if to[2].abs() > 0.99 { [1.0, 0.0, 0.0] } else { unit(cross([0.0, 0.0, 1.0], to)) };
        let up = cross(to, right);
        let half = mul(sub(hi, lo), 0.5);
        let spread = |d: V| (0..3).map(|i| d[i].abs() * half[i]).sum::<f64>().max(1e-9);
        let scale = ((w / 2.0 - edge) / spread(right)).min((h / 2.0 - edge) / spread(up));
        Camera { to, right, up, mid: mul(add(lo, hi), 0.5), scale, centre: [w / 2.0, h / 2.0] }
    }

    fn see(&self, p: V) -> V {
        let q = sub(p, self.mid);
        [self.centre[0] + dot(q, self.right) * self.scale, self.centre[1] - dot(q, self.up) * self.scale, dot(q, self.to)]
    }

    /// How high a row of the picture is in the model.
    pub fn level(&self, y: f64) -> f64 {
        let v = (self.centre[1] - y) / self.scale;
        if self.up[2] > 0.999 { self.mid[2] + v } else { v }
    }

    /// The place in the model behind a point of the picture.
    pub fn place(&self, x: f64, y: f64, z: f64) -> V {
        let across = mul(self.right, (x - self.centre[0]) / self.scale);
        add(self.mid, add(add(across, mul(self.up, (self.centre[1] - y) / self.scale)), mul(self.to, z)))
    }
}

/// Everything needed to draw one model.
pub struct Scene<'a> {
    pub mesh: &'a Mesh,
    pub tint: &'a [[u32; 3]],
    pub lo: V,
    pub hi: V,
    normals: Vec<[V; 3]>,
}

impl Scene<'_> {
    pub fn new<'a>(mesh: &'a Mesh, tint: &'a [[u32; 3]], lo: V, hi: V) -> Scene<'a> {
        Scene { mesh, tint, lo, hi, normals: corner_normals(mesh) }
    }

    /// Width divided by height, seen from this side.
    pub fn shape(&self, to: V) -> f64 {
        let c = Camera::new(to, self.lo, self.hi, 1.0, 1.0, 0.0);
        let span = |d: V| {
            let (a, b) = self.mesh.v.iter().map(|p| dot(*p, d)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
            (b - a).max(1e-9)
        };
        span(c.right) / span(c.up)
    }

    /// Six views in one picture.
    pub fn sheet(&self, tile: usize) -> Image {
        let views: Vec<View> = NAMED[..6].iter().map(|n| View::read(n.0, &[]).unwrap()).collect();
        let tiles = parallel(views, |v| self.draw(&v, tile, tile, true));
        let mut out = Image::new(tile * 3, tile * 2);
        for (i, t) in tiles.iter().enumerate() {
            out.put(t, i % 3 * tile, i / 3 * tile);
        }
        out
    }

    /// Chosen views side by side, each as wide as it needs to be.
    pub fn row(&self, views: &[View], tall: usize) -> Image {
        let tiles = parallel(views.to_vec(), |v| {
            let shape = if v.spot.is_some() { 1.0 } else { self.shape(v.to) + 0.12 };
            self.draw(&v, (tall as f64 * shape.clamp(0.35, 1.8)) as usize, tall, false)
        });
        let mut out = Image::new(tiles.iter().map(|t| t.w).sum(), tall);
        let mut x = 0;
        for t in &tiles {
            out.put(t, x, 0);
            x += t.w;
        }
        out
    }

    fn draw(&self, view: &View, w: usize, h: usize, lines: bool) -> Image {
        let (lo, hi) = match view.spot {
            Some((c, s)) => (sub(c, [s / 2.0; 3]), add(c, [s / 2.0; 3])),
            None => (self.lo, self.hi),
        };
        let edge = if lines { 34.0 * h as f64 / 400.0 } else { h as f64 * if view.spot.is_some() { 0.0 } else { 0.03 } };
        let mut cam = Camera::new(view.to, lo, hi, (w * FINE) as f64, (h * FINE) as f64, edge * FINE as f64);
        if let Some((_, s)) = view.spot {
            cam.scale = h as f64 * FINE as f64 / s;
        } else if lines {
            cam.centre[1] += 10.0 * FINE as f64;
        }
        let mut out = self.shoot(&cam, w, h, view.slice, lines).0;
        let mut label = view.name.replace("CUT", "CUT IN HALF, FRONT");
        for &i in view.show.iter().filter(|_| view.spot.is_none()) {
            label += &format!("  {} {:.1}", ["X", "Y", "Z"][i], self.hi[i] - self.lo[i]);
        }
        text(&mut out, &label, 10, 10);
        for y in 0..h {
            for x in if y == h - 1 { 0..w } else { w - 1..w } {
                out.rgb[(y * w + x) * 3..][..3].fill(205);
            }
        }
        out
    }

    /// The model alone, filling a picture of this height exactly. Also says which pixels it covers.
    pub fn portrait(&self, to: V, w: usize, h: usize) -> (Image, Vec<bool>, Camera) {
        let mut cam = Camera::new(to, self.lo, self.hi, 1.0, 1.0, 0.0);
        let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &self.mesh.v {
            let q = [dot(sub(*p, cam.mid), cam.right), dot(sub(*p, cam.mid), cam.up)];
            for i in 0..2 {
                a[i] = a[i].min(q[i]);
                b[i] = b[i].max(q[i]);
            }
        }
        cam.mid = add(cam.mid, add(mul(cam.right, (a[0] + b[0]) / 2.0), mul(cam.up, (a[1] + b[1]) / 2.0)));
        cam.scale = (h * FINE) as f64 / (b[1] - a[1]);
        cam.centre = [(w * FINE) as f64 / 2.0, (h * FINE) as f64 / 2.0];
        let (image, depth) = self.shoot(&cam, w, h, false, false);
        let n = w * FINE;
        let on = (0..w * h).map(|i| depth[(i / w * FINE) * n + i % w * FINE] > f64::NEG_INFINITY).collect();
        cam.scale /= FINE as f64;
        cam.centre = [w as f64 / 2.0, h as f64 / 2.0];
        (image, on, cam)
    }

    /// How far each point of a picture is towards the viewer, seen from a light.
    fn shade_map(&self, cam: &Camera, n: usize) -> Vec<f32> {
        let mut depth = vec![f32::NEG_INFINITY; n * n];
        for f in &self.mesh.f {
            let p = f.map(|i| cam.see(self.mesh.v[i as usize]));
            fill(&p, n, n, |at, _, z| depth[at] = depth[at].max(z as f32));
        }
        depth
    }

    fn shoot(&self, cam: &Camera, w: usize, h: usize, slice: bool, lines: bool) -> (Image, Vec<f64>) {
        let (wide, tall) = (w * FINE, h * FINE);
        let count = wide * tall;
        let mut depth = vec![f64::NEG_INFINITY; count];
        let mut face = vec![[0.0f64; 3]; count];
        let mut paint = vec![PAPER; count];
        let mut finish = vec![0u8; count];
        for ((f, ns), c) in self.mesh.f.iter().zip(&self.normals).zip(self.tint) {
            let v = f.map(|i| self.mesh.v[i as usize]);
            let p = v.map(|q| cam.see(q));
            let back = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]) > 0.0;
            if back && !slice {
                continue;
            }
            fill(&p, wide, tall, |at, k, z| {
                if z <= depth[at] || (slice && (0..3).map(|i| k[i] * v[i][1]).sum::<f64>() < cam.mid[1]) {
                    return;
                }
                depth[at] = z;
                if back {
                    // Seeing the inside of the surface means we are looking at solid material.
                    face[at] = INSIDE;
                    paint[at] = if (at % wide + at / wide) / (5 * FINE) % 2 == 0 { [226.0, 120.0, 92.0] } else { [236.0, 146.0, 120.0] };
                    return;
                }
                let mix = |g: &dyn Fn(usize) -> f64| k[0] * g(0) + k[1] * g(1) + k[2] * g(2);
                face[at] = unit([0, 1, 2].map(|i| mix(&|j| ns[j][i])));
                paint[at] = [16, 8, 0].map(|s| mix(&|j| (c[j] >> s & 255) as f64));
                finish[at] = (c[0] >> 24) as u8;
            });
        }

        // The main light comes from the viewer's upper left.
        let light = unit(add(add(mul(cam.to, 0.75), mul(cam.up, 0.8)), mul(cam.right, -0.55)));
        let half = unit(add(light, cam.to));
        let reach = len(sub(self.hi, self.lo)) / 2.0;
        let middle = mul(add(self.lo, self.hi), 0.5);
        let n = (tall * 2 / 3).clamp(500, 1600);
        let lamp = Camera::new(light, sub(middle, [reach; 3]), add(middle, [reach; 3]), n as f64, n as f64, 2.0);
        let lamp = Camera { scale: (n as f64 / 2.0 - 2.0) / reach, ..lamp };
        let map = if slice { vec![] } else { self.shade_map(&lamp, n) };
        let shadow = |p: V, nm: V| -> f64 {
            if map.is_empty() {
                return 1.0;
            }
            let q = lamp.see(add(p, mul(nm, 2.5 / lamp.scale)));
            let mut open = 0.0;
            for j in 0..25 {
                let (x, y) = (q[0] + (j % 5) as f64 * 0.9 - 1.8, q[1] + (j / 5) as f64 * 0.9 - 1.8);
                let seen = x < 0.0 || y < 0.0 || x as usize >= n || y as usize >= n || (map[y as usize * n + x as usize] as f64) < q[2] + 1.5 / lamp.scale;
                open += if seen { 0.04 } else { 0.0 };
            }
            open
        };
        // Corners and dents get less light from around them.
        let size = tall as f64 / cam.scale;
        let hidden = |at: usize, p: V, nm: V| -> f64 {
            let (x, y) = ((at % wide) as f64, (at / wide) as f64);
            let start = ((at % wide % FINE) + (at / wide % FINE) * FINE) as f64 / (FINE * FINE) as f64;
            let mut sum = 0.0;
            for j in 0..16 {
                let r = size * if j % 2 == 0 { 0.012 } else { 0.04 } * (0.5 + 0.5 * start);
                let (s, c) = ((j as f64 + start) / 16.0 * std::f64::consts::TAU).sin_cos();
                let (u, v) = (x + c * r * cam.scale, y + s * r * cam.scale);
                if u < 0.0 || v < 0.0 || u as usize >= wide || v as usize >= tall {
                    continue;
                }
                let z = depth[v as usize * wide + u as usize];
                if z == f64::NEG_INFINITY {
                    continue;
                }
                let d = sub(cam.place(u.floor(), v.floor(), z), p);
                let l = len(d).max(1e-9);
                sum += (dot(d, nm) / l - 0.12).max(0.0) / (1.0 + (l / r / 1.5).powi(2));
            }
            (1.0 - sum / 16.0 * 2.4).max(0.25)
        };
        let jump = 10.0 / cam.scale + 1e-6;
        let rows = parallel((0..h).collect(), |y| {
            let mut row = Vec::with_capacity(w * 3);
            for x in 0..w {
                let mut s = [0.0; 3];
                for j in 0..FINE * FINE {
                    let at = (y * FINE + j / FINE) * wide + x * FINE + j % FINE;
                    let mut c = paint[at];
                    let (d, nm) = (depth[at], face[at]);
                    if d > f64::NEG_INFINITY && nm != INSIDE {
                        let p = cam.place((at % wide) as f64, (at / wide) as f64, d);
                        let open = hidden(at, p, nm);
                        let lit = dot(nm, light);
                        let (shine, tight, tinted) = [(0.05, 12, 0.0), (0.0, 1, 0.0), (0.4, 60, 0.0), (0.55, 24, 0.8), (0.05, 10, 0.0)][finish[at].min(4) as usize];
                        // Where the surface turns away from the light it darkens by itself.
                        let t = (lit / 0.35).clamp(0.0, 1.0);
                        let key = if t > 0.0 { 1.0 - (1.0 - shadow(p, nm)) * t * t * (3.0 - 2.0 * t) } else { 1.0 };
                        let around = (0.47 + 0.1 * dot(nm, cam.up) + 0.06 * dot(nm, cam.to)) * open;
                        // Light bleeds a little past the shadow's edge on skin, and reddens there.
                        let warm = if finish[at] == 4 { [1.35, 1.0, 0.95] } else { [1.0; 3] };
                        let soft = if finish[at] == 4 { ((lit + 0.35) / 1.35).max(0.0) * (0.3 + 0.7 * key) } else { lit.max(0.0) * key };
                        let spark = shine * dot(nm, half).max(0.0).powi(tight) * key * 255.0;
                        let edge = 1.0 - soft.min(1.0);
                        c = [0, 1, 2].map(|i| {
                            let body = c[i] * (around * (1.0 + (warm[i] - 1.0) * edge * 0.5) + 0.62 * soft) * (1.0 - 0.35 * tinted);
                            body + spark * (1.0 - tinted + tinted * c[i] / 255.0)
                        });
                    }
                    // Dark lines where depth or direction jumps.
                    let (px, py) = (at % wide, at / wide);
                    if px + 1 < wide && py + 1 < tall {
                        let line = [at + 1, at + wide].iter().any(|&o| {
                            let e = depth[o];
                            if d == f64::NEG_INFINITY || e == f64::NEG_INFINITY {
                                return d != e;
                            }
                            (lines && nm != face[o] && dot(nm, face[o]) < 0.6) || ((d - e).abs() > jump && nm != INSIDE)
                        });
                        if line {
                            c = c.map(|c| c * if lines { 0.4 } else { 0.7 });
                        }
                    }
                    (0..3).for_each(|k| s[k] += c[k].min(255.0) / (FINE * FINE) as f64);
                }
                row.extend(s.map(|v| v as u8));
            }
            row
        });
        (Image { w, h, rgb: rows.concat() }, depth)
    }
}

/// Visit every point of a `w` by `h` picture inside a triangle, with its mix of corners and depth.
fn fill(p: &[V; 3], w: usize, h: usize, mut f: impl FnMut(usize, [f64; 3], f64)) {
    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
    if area.abs() < 1e-12 {
        return;
    }
    let span = |k: usize, n: usize| {
        let (a, b) = (p[0][k].min(p[1][k]).min(p[2][k]), p[0][k].max(p[1][k]).max(p[2][k]));
        ((a - 0.5).ceil().max(0.0) as usize, ((b - 0.5).floor().max(-1.0) + 1.0).min(n as f64) as usize)
    };
    let (xs, ys) = (span(0, w), span(1, h));
    for y in ys.0..ys.1 {
        for x in xs.0..xs.1 {
            let (u, v) = (x as f64 + 0.5, y as f64 + 0.5);
            let at = |a: V, b: V| ((b[0] - a[0]) * (v - a[1]) - (b[1] - a[1]) * (u - a[0])) / area;
            let k = [at(p[1], p[2]), at(p[2], p[0]), at(p[0], p[1])];
            if k.iter().all(|t| *t >= 0.0) {
                f(y * w + x, k, k[0] * p[0][2] + k[1] * p[1][2] + k[2] * p[2][2]);
            }
        }
    }
}

/// 3 by 5 letters, one octal digit per row.
fn letter(c: char) -> u32 {
    match c {
        '0' => 0o75557, '1' => 0o26227, '2' => 0o71747, '3' => 0o71317, '4' => 0o55711,
        '5' => 0o74717, '6' => 0o74757, '7' => 0o71222, '8' => 0o75757, '9' => 0o75717,
        'A' => 0o25755, 'B' => 0o65656, 'C' => 0o34443, 'D' => 0o65556, 'E' => 0o74647,
        'F' => 0o74644, 'G' => 0o34553, 'H' => 0o55755, 'I' => 0o72227, 'J' => 0o11153, 'K' => 0o55655, 'L' => 0o44447,
        'M' => 0o57755, 'N' => 0o65555, 'O' => 0o25552, 'P' => 0o65644, 'Q' => 0o25563, 'R' => 0o65655, 'S' => 0o34216, 'T' => 0o72222,
        'U' => 0o55557, 'V' => 0o55552, 'W' => 0o55775, 'X' => 0o55255, 'Y' => 0o55222,
        'Z' => 0o71247, '.' => 0o00002, ',' => 0o00024, '-' => 0o00700, _ => 0,
    }
}

pub fn text(img: &mut Image, s: &str, left: usize, top: usize) {
    const DOT: usize = 2;
    for (i, c) in s.chars().enumerate() {
        for b in 0..15 {
            if letter(c) >> (14 - b) & 1 == 0 {
                continue;
            }
            for d in 0..DOT * DOT {
                let x = left + i * 4 * DOT + b % 3 * DOT + d % DOT;
                let y = top + b / 3 * DOT + d / DOT;
                if x < img.w && y < img.h {
                    img.rgb[(y * img.w + x) * 3..][..3].fill(50);
                }
            }
        }
    }
}
