//! Draws the finished mesh from six angles into one picture, on the processor.
//! It draws the exported triangles, not the ideal shape, so what you see is what you get.

use crate::export::corner_normals;
use crate::math::*;
use crate::mesh::{parallel, Mesh};

const TILE: usize = 400;
const FINE: usize = 2;
pub const SIZE: (usize, usize) = (TILE * 3, TILE * 2);
const PAPER: [f64; 3] = [250.0, 250.0, 248.0];

struct View {
    name: &'static str,
    /// From the object towards the viewer.
    to: V,
    /// Which sizes to print.
    show: &'static [usize],
    slice: bool,
}

const VIEWS: [View; 6] = [
    View { name: "ABOVE", to: [0.62, -0.92, 0.7], show: &[], slice: false },
    View { name: "FRONT", to: [0.0, -1.0, 0.0], show: &[0, 2], slice: false },
    View { name: "TOP", to: [0.0, 0.0, 1.0], show: &[0, 1], slice: false },
    View { name: "BELOW", to: [-0.62, 0.92, -0.7], show: &[], slice: false },
    View { name: "RIGHT", to: [1.0, 0.0, 0.0], show: &[1, 2], slice: false },
    View { name: "CUT IN HALF, FRONT", to: [0.0, -1.0, 0.0], show: &[], slice: true },
];

pub fn sheet(m: &Mesh, color: &[u32], lo: V, hi: V) -> Vec<u8> {
    let normals = corner_normals(m);
    let tiles = parallel(VIEWS.iter().collect(), |v| tile(m, color, &normals, lo, hi, v));
    let mut out = vec![0u8; SIZE.0 * SIZE.1 * 3];
    for (i, t) in tiles.iter().enumerate() {
        let (x, y) = (i % 3 * TILE, i / 3 * TILE);
        for r in 0..TILE {
            let at = ((y + r) * SIZE.0 + x) * 3;
            out[at..at + TILE * 3].copy_from_slice(&t[r * TILE * 3..(r + 1) * TILE * 3]);
        }
    }
    out
}

fn tile(m: &Mesh, color: &[u32], normals: &[[V; 3]], lo: V, hi: V, view: &View) -> Vec<u8> {
    let to = unit(view.to);
    let right = if to[2] > 0.99 { [1.0, 0.0, 0.0] } else { unit(cross([0.0, 0.0, 1.0], to)) };
    let up = cross(to, right);
    let mid = mul(add(lo, hi), 0.5);
    let half = mul(sub(hi, lo), 0.5);
    let spread = |d: V| (0..3).map(|i| d[i].abs() * half[i]).sum::<f64>();
    let n = TILE * FINE;
    let room = (TILE as f64 / 2.0 - 34.0) * FINE as f64;
    let scale = room / spread(right).max(spread(up)).max(1e-9);
    let centre = [n as f64 / 2.0, n as f64 / 2.0 + 10.0 * FINE as f64];
    let light = unit(add(add(mul(to, 0.9), mul(up, 0.75)), mul(right, -0.45)));

    let mut depth = vec![f64::NEG_INFINITY; n * n];
    let mut face = vec![[0.0f64; 3]; n * n];
    let mut paint = vec![PAPER; n * n];
    for ((f, ns), c) in m.f.iter().zip(normals).zip(color) {
        let p = f.map(|i| {
            let q = sub(m.v[i as usize], mid);
            [centre[0] + dot(q, right) * scale, centre[1] - dot(q, up) * scale, dot(q, to), q[1]]
        });
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-12 || (area > 0.0 && !view.slice) {
            continue;
        }
        let span = |k: usize| {
            let (a, b) = (p[0][k].min(p[1][k]).min(p[2][k]), p[0][k].max(p[1][k]).max(p[2][k]));
            ((a - 0.5).ceil().max(0.0) as usize, ((b - 0.5).floor().max(-1.0) + 1.0).min(n as f64) as usize)
        };
        let (xs, ys) = (span(0), span(1));
        for y in ys.0..ys.1 {
            for x in xs.0..xs.1 {
                let (u, v) = (x as f64 + 0.5, y as f64 + 0.5);
                let w = |a: [f64; 4], b: [f64; 4]| ((b[0] - a[0]) * (v - a[1]) - (b[1] - a[1]) * (u - a[0])) / area;
                let k = [w(p[1], p[2]), w(p[2], p[0]), w(p[0], p[1])];
                if k.iter().any(|t| *t < 0.0) {
                    continue;
                }
                let mix = |i: usize| k[0] * p[0][i] + k[1] * p[1][i] + k[2] * p[2][i];
                let (z, at) = (mix(2), y * n + x);
                if z <= depth[at] || (view.slice && mix(3) < 0.0) {
                    continue;
                }
                depth[at] = z;
                if area > 0.0 {
                    // Seeing the inside of the surface means we are looking at solid material.
                    face[at] = [9.0; 3];
                    paint[at] = if (x + y) / (5 * FINE) % 2 == 0 { [226.0, 120.0, 92.0] } else { [236.0, 146.0, 120.0] };
                    continue;
                }
                let nm = unit([0, 1, 2].map(|i| k[0] * ns[0][i] + k[1] * ns[1][i] + k[2] * ns[2][i]));
                let lit = 0.42 + 0.6 * dot(nm, light).max(0.0);
                face[at] = nm;
                paint[at] = [16, 8, 0].map(|s| ((c >> s & 255) as f64 * lit).min(255.0));
            }
        }
    }
    // Dark lines where depth or direction jumps.
    let jump = 2.5 / scale * 4.0 + 1e-6;
    let mut line = vec![false; n * n];
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            let i = y * n + x;
            line[i] = [i + 1, i + n].iter().any(|&j| {
                let (a, b) = (depth[i], depth[j]);
                if a == f64::NEG_INFINITY || b == f64::NEG_INFINITY {
                    return a != b;
                }
                (face[i] != face[j] && dot(face[i], face[j]) < 0.8) || ((a - b).abs() > jump && face[i] != [9.0; 3])
            });
        }
    }
    let mut out = vec![0u8; TILE * TILE * 3];
    for y in 0..TILE {
        for x in 0..TILE {
            let mut s = [0.0; 3];
            for j in 0..FINE * FINE {
                let i = (y * FINE + j / FINE) * n + x * FINE + j % FINE;
                let c = if line[i] { paint[i].map(|c| c * 0.35) } else { paint[i] };
                (0..3).for_each(|k| s[k] += c[k] / (FINE * FINE) as f64);
            }
            if x == TILE - 1 || y == TILE - 1 {
                s = [205.0; 3];
            }
            (0..3).for_each(|k| out[(y * TILE + x) * 3 + k] = s[k] as u8);
        }
    }
    let mut label = view.name.to_string();
    for &i in view.show {
        label += &format!("  {} {:.1}", ["X", "Y", "Z"][i], 2.0 * half[i]);
    }
    text(&mut out, &label);
    out
}

/// 3 by 5 letters, one octal digit per row.
fn letter(c: char) -> u32 {
    match c {
        '0' => 0o75557, '1' => 0o26227, '2' => 0o71747, '3' => 0o71317, '4' => 0o55711,
        '5' => 0o74717, '6' => 0o74757, '7' => 0o71222, '8' => 0o75757, '9' => 0o75717,
        'A' => 0o25755, 'B' => 0o65656, 'C' => 0o34443, 'D' => 0o65556, 'E' => 0o74647,
        'F' => 0o74644, 'G' => 0o34553, 'H' => 0o55755, 'I' => 0o72227, 'L' => 0o44447,
        'N' => 0o65555, 'O' => 0o25552, 'P' => 0o65644, 'R' => 0o65655, 'T' => 0o72222,
        'U' => 0o55557, 'V' => 0o55552, 'W' => 0o55775, 'X' => 0o55255, 'Y' => 0o55222,
        'Z' => 0o71247, '.' => 0o00002, ',' => 0o00024, '-' => 0o00700, _ => 0,
    }
}

fn text(img: &mut [u8], s: &str) {
    const DOT: usize = 2;
    for (i, c) in s.chars().enumerate() {
        for b in 0..15 {
            if letter(c) >> (14 - b) & 1 == 0 {
                continue;
            }
            for d in 0..DOT * DOT {
                let x = 10 + i * 4 * DOT + b % 3 * DOT + d % DOT;
                let y = 10 + b / 3 * DOT + d / DOT;
                if x < TILE {
                    img[(y * TILE + x) * 3..][..3].fill(50);
                }
            }
        }
    }
}
