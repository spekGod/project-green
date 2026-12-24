//! STL, GLB and PNG files.

use crate::json::J;
use crate::math::*;
use crate::mesh::Mesh;

pub const PLAIN: u32 = 0x9fb3c8;

/// How metallic and how rough each finish is, in the order of `scene::FINISHES`.
const LOOKS: [(f64, f64); 5] = [(0.0, 0.7), (0.0, 1.0), (0.0, 0.25), (1.0, 0.35), (0.0, 0.6)];

pub fn face_normal(m: &Mesh, f: &[u32; 3]) -> V {
    let [a, b, c] = f.map(|i| m.v[i as usize]);
    cross(sub(b, a), sub(c, a))
}

/// A normal for every triangle corner: smooth over curves, split at edges sharper than 35 degrees.
pub fn corner_normals(m: &Mesh) -> Vec<[V; 3]> {
    let faces: Vec<V> = m.f.iter().map(|f| face_normal(m, f)).collect();
    let units: Vec<V> = faces.iter().map(|n| unit(*n)).collect();
    let mut around = vec![vec![]; m.v.len()];
    for (i, f) in m.f.iter().enumerate() {
        f.iter().for_each(|x| around[*x as usize].push(i));
    }
    m.f.iter()
        .enumerate()
        .map(|(i, f)| {
            f.map(|x| {
                let near = around[x as usize].iter().filter(|&&g| dot(units[g], units[i]) > 0.82);
                unit(near.fold([0.0; 3], |s, &g| add(s, faces[g])))
            })
        })
        .collect()
}

pub fn stl(m: &Mesh) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out[..5].copy_from_slice(b"green");
    out.extend((m.f.len() as u32).to_le_bytes());
    for f in &m.f {
        let n = unit(face_normal(m, f));
        for p in [n].into_iter().chain(f.map(|i| m.v[i as usize])) {
            p.iter().for_each(|x| out.extend((*x as f32).to_le_bytes()));
        }
        out.extend([0, 0]);
    }
    out
}

/// glTF uses metres with y up, so sizes are divided by 1000 and z becomes y.
/// Each finish becomes its own material.
pub fn glb(m: &Mesh, tint: &[[u32; 3]]) -> Vec<u8> {
    let turn = |p: V| [p[0] as f32, p[2] as f32, -p[1] as f32];
    let normals = corner_normals(m);
    let mut seen = std::collections::HashMap::new();
    let (mut pos, mut nor, mut col, mut idx) = (vec![], vec![], vec![], vec![vec![]; LOOKS.len()]);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let linear = |c: u32| ((c as f64 / 255.0).powf(2.2) * 255.0).round() as u8;
    for ((f, ns), c) in m.f.iter().zip(&normals).zip(tint) {
        let idx = &mut idx[(c[0] >> 24) as usize];
        for ((i, n), c) in f.iter().zip(ns).zip(c) {
            let key = (*i, *c & 0xff_ffff, n.map(|x| (x * 1000.0).round() as i32));
            let next = seen.len() as u32;
            idx.push(*seen.entry(key).or_insert_with(|| {
                let p = turn(mul(m.v[*i as usize], 0.001));
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
                pos.extend(p);
                nor.extend(turn(*n));
                col.extend([linear(c >> 16 & 255), linear(c >> 8 & 255), linear(c & 255), 255]);
                next
            }));
        }
    }
    let count = seen.len() as f64;
    let mut bin: Vec<u8> = pos.iter().chain(&nor).flat_map(|x: &f32| x.to_le_bytes()).collect();
    bin.extend(&col);
    let mut from = bin.len() as f64;
    bin.extend(idx.iter().flatten().flat_map(|x: &u32| x.to_le_bytes()));
    let n = |v: f64| J::Num(v);
    let view = |at: f64, len: f64, target: f64| {
        J::obj(vec![("buffer", n(0.0)), ("byteOffset", n(at)), ("byteLength", n(len)), ("target", n(target))])
    };
    let access = |view: f64, kind: f64, count: f64, shape: &str| {
        vec![("bufferView", n(view)), ("componentType", n(kind)), ("count", n(count)), ("type", J::s(shape))]
    };
    let mut place = access(0.0, 5126.0, count, "VEC3");
    place.push(("min", J::nums(&lo.map(f64::from))));
    place.push(("max", J::nums(&hi.map(f64::from))));
    let mut paint = access(2.0, 5121.0, count, "VEC4");
    paint.push(("normalized", J::Bool(true)));
    let mut accessors = vec![J::obj(place), J::obj(access(1.0, 5126.0, count, "VEC3")), J::obj(paint)];
    let (mut views, mut looks, mut pieces) = (
        vec![view(0.0, count * 12.0, 34962.0), view(count * 12.0, count * 12.0, 34962.0), view(count * 24.0, count * 4.0, 34962.0)],
        vec![],
        vec![],
    );
    for (idx, (metal, rough)) in idx.iter().zip(LOOKS).filter(|x| !x.0.is_empty()) {
        let (many, k) = (idx.len() as f64, looks.len() as f64);
        let look = J::obj(vec![("metallicFactor", n(metal)), ("roughnessFactor", n(rough))]);
        looks.push(J::obj(vec![("pbrMetallicRoughness", look)]));
        pieces.push(J::obj(vec![
            ("attributes", J::obj(vec![("POSITION", n(0.0)), ("NORMAL", n(1.0)), ("COLOR_0", n(2.0))])),
            ("indices", n(3.0 + k)),
            ("material", n(k)),
        ]));
        accessors.push(J::obj(access(3.0 + k, 5125.0, many, "SCALAR")));
        views.push(view(from, many * 4.0, 34963.0));
        from += many * 4.0;
    }
    let doc = J::obj(vec![
        ("asset", J::obj(vec![("version", J::s("2.0")), ("generator", J::s("green"))])),
        ("scene", n(0.0)),
        ("scenes", J::Arr(vec![J::obj(vec![("nodes", J::nums(&[0.0]))])])),
        ("nodes", J::Arr(vec![J::obj(vec![("mesh", n(0.0))])])),
        ("materials", J::Arr(looks)),
        ("meshes", J::Arr(vec![J::obj(vec![("primitives", J::Arr(pieces))])])),
        ("accessors", J::Arr(accessors)),
        ("bufferViews", J::Arr(views)),
        ("buffers", J::Arr(vec![J::obj(vec![("byteLength", n(bin.len() as f64))])])),
    ]);
    let mut text = doc.write_exact().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    let total = 12 + 8 + text.len() + 8 + bin.len();
    for x in [2, total as u32, text.len() as u32] {
        out.extend(x.to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}

/// An RGB image as PNG, with a small built-in compressor.
pub fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    // Each row stores its difference from the row above, which suits flat shading.
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(2);
        for x in 0..w * 3 {
            let up = if y > 0 { rgb[(y - 1) * w * 3 + x] } else { 0 };
            raw.push(rgb[y * w * 3 + x].wrapping_sub(up));
        }
    }
    let table: Vec<u32> = (0..256u32)
        .map(|n| (0..8).fold(n, |c, _| if c & 1 == 1 { 0xedb88320 ^ (c >> 1) } else { c >> 1 }))
        .collect();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let body = [kind, data].concat();
        let crc = !body.iter().fold(!0u32, |c, b| table[((c ^ *b as u32) & 255) as usize] ^ (c >> 8));
        out.extend(&body);
        out.extend(crc.to_be_bytes());
    };
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &zlib(&raw));
    chunk(b"IEND", &[]);
    out
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let (mut out, mut hold, mut bits) = (vec![0x78u8, 0x01], 0u64, 0u32);
    let mut put = |v: u32, n: u32, out: &mut Vec<u8>| {
        hold |= (v as u64) << bits;
        bits += n;
        while bits >= 8 {
            out.push(hold as u8);
            hold >>= 8;
            bits -= 8;
        }
    };
    let rev = |v: u32, n: u32| v.reverse_bits() >> (32 - n);
    let symbol = |s: u32| match s {
        0..=143 => (rev(0x30 + s, 8), 8),
        144..=255 => (rev(0x190 + s - 144, 9), 9),
        256..=279 => (rev(s - 256, 7), 7),
        _ => (rev(0xc0 + s - 280, 8), 8),
    };
    put(1, 1, &mut out);
    put(1, 2, &mut out);
    let mut last = vec![usize::MAX; 1 << 15];
    let mut i = 0;
    while i < data.len() {
        let mut run = 0;
        let mut back = 0;
        if i + 3 <= data.len() {
            let h = (data[i] as usize) << 7 ^ (data[i + 1] as usize) << 4 ^ data[i + 2] as usize;
            let j = last[h & 0x7fff];
            last[h & 0x7fff] = i;
            if j != usize::MAX && i - j <= 32768 {
                run = (0..258.min(data.len() - i)).take_while(|k| data[j + k] == data[i + k]).count();
                back = i - j;
            }
        }
        if run < 3 {
            let (v, n) = symbol(data[i] as u32);
            put(v, n, &mut out);
            i += 1;
            continue;
        }
        // Length code, then distance code, each with extra bits.
        let (mut code, mut base, mut extra) = (257, 3, 0);
        if run == 258 {
            (code, base) = (285, 258);
        } else {
            while run >= base + (1 << extra) {
                base += 1 << extra;
                code += 1;
                extra = if code < 265 { 0 } else { (code - 261) / 4 };
            }
        }
        let (v, n) = symbol(code);
        put(v, n, &mut out);
        put((run - base) as u32, extra, &mut out);
        let (mut code, mut base, mut extra) = (0u32, 1, 0);
        while back >= base + (1 << extra) {
            base += 1 << extra;
            code += 1;
            extra = if code < 4 { 0 } else { code / 2 - 1 };
        }
        put(rev(code, 5), 5, &mut out);
        put((back - base) as u32, extra, &mut out);
        i += run;
    }
    let (v, n) = symbol(256);
    put(v, n, &mut out);
    put(0, 7, &mut out);
    let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + *x as u32) % 65521;
        (a, (b + a) % 65521)
    });
    out.extend((b << 16 | a).to_be_bytes());
    out
}
