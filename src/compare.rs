//! Measures a model against a picture: how wide it is at each height, its outline and its colours.

use crate::json::J;
use crate::math::*;
use crate::mesh::parallel;
use crate::render::{text, Camera, Image, Scene};

const TALL: usize = 800;

/// Which part of the picture to look at, and how many heights to report.
pub struct Ask {
    pub to: V,
    pub crop: Option<[usize; 4]>,
    pub rows: usize,
}

/// The report, and a picture of both with their outlines on top of each other.
pub fn compare(scene: &Scene, picture: &Image, solid: &[u8], ask: &Ask) -> Result<(Vec<(&'static str, J)>, Image), String> {
    let [x0, y0, x1, y1] = ask.crop.unwrap_or([0, 0, picture.w, picture.h]);
    if x1 <= x0 + 8 || y1 <= y0 + 8 || x1 > picture.w || y1 > picture.h {
        return Err(format!("the crop must be left,top,right,bottom inside the picture, which is {} by {}", picture.w, picture.h));
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let pixel = |x: usize, y: usize| -> [f64; 3] {
        let i = ((y + y0) * picture.w + x + x0) * 3;
        [0, 1, 2].map(|k| picture.rgb[i + k] as f64)
    };
    let on = subject(w, h, &pixel, &|x, y| solid[(y + y0) * picture.w + x + x0] > 127);
    let (mut a, mut b) = ([usize::MAX; 2], [0; 2]);
    for i in (0..w * h).filter(|i| on[*i]) {
        for (k, v) in [i % w, i / w].into_iter().enumerate() {
            a[k] = a[k].min(v);
            b[k] = b[k].max(v + 1);
        }
    }
    if b[1] < a[1] + 8 {
        return Err("no subject was found in the picture; it needs a plain background, or crop closer".into());
    }

    // Bring the picture's subject to the same height as the model, side by side with it.
    let k = (b[1] - a[1]) as f64 / TALL as f64;
    let shape = scene.shape(ask.to);
    let wide = ((((b[0] - a[0]) as f64 / k).max(shape * TALL as f64) * 1.06) as usize).clamp(40, 4 * TALL) / 2 * 2;
    let (model, isin, cam) = scene.portrait(ask.to, wide, TALL);
    let mid = (a[0] + b[0]) as f64 / 2.0;
    let from = |x: usize, y: usize| -> Option<(usize, usize)> {
        let (u, v) = (mid + (x as f64 + 0.5 - wide as f64 / 2.0) * k, a[1] as f64 + (y as f64 + 0.5) * k);
        (u >= 0.0 && u < w as f64 && v < h as f64).then_some((u as usize, v as usize))
    };
    let want: Vec<bool> = (0..wide * TALL).map(|i| from(i % wide, i / wide).is_some_and(|(x, y)| on[y * w + x])).collect();
    let mut shown = Image::new(wide, TALL);
    for i in 0..wide * TALL {
        if let Some((x, y)) = from(i % wide, i / wide) {
            shown.rgb[i * 3..i * 3 + 3].copy_from_slice(&pixel(x, y).map(|c| c as u8));
        }
    }
    let (both, any) = want.iter().zip(&isin).fold((0, 0), |(b, a), (x, y)| (b + (*x && *y) as usize, a + (*x || *y) as usize));

    // Spans across the subject at each height, in the model's own coordinates.
    let round = |v: f64| J::n((v * 10.0).round() / 10.0);
    let along = |cam: &Camera, x: usize| {
        let ax = (0..3).max_by(|a, b| cam.right[*a].abs().total_cmp(&cam.right[*b].abs())).unwrap();
        let p = cam.place(x as f64, 0.0, 0.0);
        if cam.right[ax].abs() > 0.999 { p[ax] } else { (x as f64 - wide as f64 / 2.0) / cam.scale }
    };
    let spans = |m: &[bool], img: &Image, y: usize| -> (Vec<J>, Vec<J>, f64) {
        let (mut out, mut colors, mut sum) = (vec![], vec![], 0.0);
        let mut x = 0;
        while x < wide {
            if !m[y * wide + x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < wide && m[y * wide + x] {
                x += 1;
            }
            if x - start < 3 {
                continue;
            }
            sum += (x - start) as f64 / cam.scale;
            let (a, b) = (along(&cam, start), along(&cam, x));
            out.push(J::Arr(vec![round(a.min(b)), round(a.max(b))]));
            let mut mix = [0.0; 3];
            let mid = (start + x) / 2;
            let few: Vec<usize> = (0..9).map(|i| ((y.max(1) - 1 + i / 3).min(TALL - 1)) * wide + (mid + i % 3).clamp(1, wide) - 1).collect();
            few.iter().for_each(|i| (0..3).for_each(|k| mix[k] += img.rgb[i * 3 + k] as f64 / 9.0));
            colors.push(J::s(&format!("#{:02x}{:02x}{:02x}", mix[0] as u8, mix[1] as u8, mix[2] as u8)));
        }
        (out, colors, sum)
    };
    let (mut rows, mut off) = (vec![], 0.0);
    for r in 0..ask.rows {
        let t = (r as f64 + 0.5) / ask.rows as f64;
        let y = (t * TALL as f64) as usize;
        let (p, pc, pw) = spans(&want, &shown, y);
        let (m, _, mw) = spans(&isin, &model, y);
        off += (pw - mw).abs();
        rows.push(J::obj(vec![
            ("up", round(cam.level(y as f64))),
            ("picture", J::Arr(p)),
            ("model", J::Arr(m)),
            ("wider_by", round(mw - pw)),
            ("picture_colors", J::Arr(pc)),
        ]));
    }
    let tone = |img: &Image, m: &[bool]| {
        let n = m.iter().filter(|x| **x).count().max(1) as f64;
        [0, 1, 2].map(|k| (0..m.len()).filter(|i| m[*i]).map(|i| img.rgb[i * 3 + k] as f64).sum::<f64>() / n)
    };
    let hex = |c: [f64; 3]| J::s(&format!("#{:02x}{:02x}{:02x}", c[0] as u8, c[1] as u8, c[2] as u8));
    let report = vec![
        ("match", J::n((both as f64 / any.max(1) as f64 * 1000.0).round() / 1000.0)),
        ("mean_width_off_mm", round(off / ask.rows as f64)),
        ("model_mm", J::Arr(vec![round(shape * TALL as f64 / cam.scale), round(TALL as f64 / cam.scale)])),
        ("picture_mm", J::Arr(vec![round((b[0] - a[0]) as f64 / k / cam.scale), round(TALL as f64 / cam.scale)])),
        ("mean_color", J::obj(vec![("picture", hex(tone(&shown, &want))), ("model", hex(tone(&model, &isin)))])),
        ("rows", J::Arr(rows)),
    ];

    // Blue: only in the picture. Red: only in the model.
    let mut lay = Image::new(wide, TALL);
    for i in 0..wide * TALL {
        let c = match (want[i], isin[i]) {
            (true, true) => (0..3).map(|k| 120 + (shown.rgb[i * 3 + k] as usize * 100 / 255) as u8).collect::<Vec<_>>(),
            (true, false) => vec![40, 90, 230],
            (false, true) => vec![230, 60, 40],
            _ => continue,
        };
        lay.rgb[i * 3..i * 3 + 3].copy_from_slice(&c);
    }
    let mut out = Image::new(wide * 3, TALL + 40);
    for (i, (img, name)) in [(&shown, "PICTURE"), (&model, "MODEL"), (&lay, "BLUE IS MISSING, RED IS EXTRA")].into_iter().enumerate() {
        out.put(img, i * wide, 30);
        text(&mut out, name, i * wide + 10, 10);
    }
    Ok((report, out))
}

/// Which points belong to the subject: everything the plain background does not reach from the edges.
fn subject(w: usize, h: usize, pixel: &(dyn Fn(usize, usize) -> [f64; 3] + Sync), solid: &(dyn Fn(usize, usize) -> bool + Sync)) -> Vec<bool> {
    let see = parallel((0..h).collect(), |y| (0..w).map(|x| solid(x, y)).collect::<Vec<_>>()).concat();
    if see.iter().any(|s| !s) {
        return largest(w, h, see);
    }
    let rim: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    let at = |i: usize| pixel(i % w, i / w);
    let off = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max);
    let mut usual: [f64; 3] = [0.0; 3];
    for (k, u) in usual.iter_mut().enumerate() {
        let mut v: Vec<f64> = rim.iter().map(|i| at(*i)[k]).collect();
        v.sort_by(f64::total_cmp);
        *u = v[v.len() / 2];
    }
    // The background may change slowly, such as in a soft shadow, but not suddenly.
    let mut back = vec![false; w * h];
    let mut todo: Vec<usize> = rim.into_iter().filter(|i| off(at(*i), usual) < 40.0).collect();
    todo.iter().for_each(|i| back[*i] = true);
    while let Some(i) = todo.pop() {
        let c = at(i);
        for j in beside(i, w, h) {
            if !back[j] && off(at(j), c) < 7.0 && off(at(j), usual) < 60.0 {
                back[j] = true;
                todo.push(j);
            }
        }
    }
    largest(w, h, back.into_iter().map(|b| !b).collect())
}

fn beside(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)].into_iter().filter(|n| n.0).map(|n| n.1)
}

/// Keep the largest connected area and anything at least a tenth of its size.
fn largest(w: usize, h: usize, on: Vec<bool>) -> Vec<bool> {
    let mut group = vec![0usize; w * h];
    let mut sizes = vec![0usize];
    for i in 0..w * h {
        if !on[i] || group[i] > 0 {
            continue;
        }
        let id = sizes.len();
        let (mut todo, mut n) = (vec![i], 0);
        group[i] = id;
        while let Some(j) = todo.pop() {
            n += 1;
            for k in beside(j, w, h) {
                if on[k] && group[k] == 0 {
                    group[k] = id;
                    todo.push(k);
                }
            }
        }
        sizes.push(n);
    }
    let most = sizes.iter().copied().max().unwrap_or(0);
    group.into_iter().map(|g| g > 0 && sizes[g] * 10 >= most).collect()
}
