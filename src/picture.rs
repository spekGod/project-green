//! Reads PNG pictures, so a model can be compared with one.

use crate::render::Image;

/// A picture and how solid each point is, 0 to 255.
pub fn read(data: &[u8]) -> Result<(Image, Vec<u8>), String> {
    if data.get(..8) != Some(b"\x89PNG\r\n\x1a\n") {
        return Err("only PNG pictures can be read; convert it first, for example with: sips -s format png photo.jpg --out photo.png".into());
    }
    let broken = || "the PNG file is damaged".to_string();
    let word = |i: usize| data.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize).ok_or_else(broken);
    let (mut head, mut body, mut colors, mut clear) = (&data[..0], vec![], &data[..0], &data[..0]);
    let mut at = 8;
    while at < data.len() {
        let n = word(at)?;
        let part = data.get(at + 8..(at + 8).saturating_add(n)).ok_or_else(broken)?;
        match &data[at + 4..at + 8] {
            b"IHDR" => head = part,
            b"PLTE" => colors = part,
            b"tRNS" => clear = part,
            b"IDAT" => body.extend(part),
            b"IEND" => break,
            _ => {}
        }
        at += n + 12;
    }
    if head.len() != 13 {
        return Err(broken());
    }
    let (w, h) = (word(16)?, word(20)?);
    let (deep, kind) = (head[8], head[9]);
    let parts = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err(broken()),
    };
    if (deep != 8 && deep != 16) || head[12] != 0 {
        return Err("only plain PNG pictures with 8 or 16 bits per colour can be read; save it again without interlacing".into());
    }
    if w == 0 || h == 0 || w.saturating_mul(h) > 100_000_000 {
        return Err("the picture is empty or larger than 100 megapixels".into());
    }
    let wide = deep as usize / 8;
    let (step, row) = (parts * wide, w * parts * wide);
    let mut raw = unzip(body.get(2..).ok_or_else(broken)?, (row + 1) * h).ok_or_else(broken)?;
    if raw.len() != (row + 1) * h {
        return Err(broken());
    }
    // Undo the filter each row was stored with.
    for y in 0..h {
        let (above, now) = raw.split_at_mut(y * (row + 1));
        let above = if y > 0 { &above[(y - 1) * (row + 1) + 1..] } else { &[] };
        let filter = now[0];
        let now = &mut now[1..=row];
        for x in 0..row {
            let a = if x >= step { now[x - step] as i32 } else { 0 };
            let b = above.get(x).map_or(0, |v| *v as i32);
            let c = if x >= step { above.get(x - step).map_or(0, |v| *v as i32) } else { 0 };
            let guess = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let (p, q, r) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    if p <= q && p <= r { a } else if q <= r { b } else { c }
                }
                _ => return Err(broken()),
            };
            now[x] = now[x].wrapping_add(guess as u8);
        }
    }
    let (mut rgb, mut solid) = (Vec::with_capacity(w * h * 3), Vec::with_capacity(w * h));
    for y in 0..h {
        for x in 0..w {
            let p = |i: usize| raw[y * (row + 1) + 1 + x * step + i * wide];
            let (c, a) = match kind {
                0 => ([p(0); 3], 255),
                2 => ([p(0), p(1), p(2)], 255),
                3 => {
                    let i = p(0) as usize;
                    let c = colors.get(i * 3..i * 3 + 3).ok_or_else(broken)?;
                    ([c[0], c[1], c[2]], clear.get(i).copied().unwrap_or(255))
                }
                4 => ([p(0); 3], p(1)),
                _ => ([p(0), p(1), p(2)], p(3)),
            };
            rgb.extend(c);
            solid.push(a);
        }
    }
    Ok((Image { w, h, rgb }, solid))
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, n: usize) -> Option<usize> {
        let mut v = 0;
        for i in 0..n {
            v |= (*self.data.get(self.at >> 3)? as usize >> (self.at & 7) & 1) << i;
            self.at += 1;
        }
        Some(v)
    }

    fn symbol(&mut self, code: &Code) -> Option<usize> {
        let (mut v, mut first, mut index) = (0, 0, 0);
        for n in 1..16 {
            v |= self.take(1)?;
            let count = code.count[n];
            if v < first + count {
                return Some(code.order[index + v - first]);
            }
            index += count;
            first = (first + count) << 1;
            v <<= 1;
        }
        None
    }
}

/// How many codes there are of each length, and their symbols in order.
struct Code {
    count: [usize; 16],
    order: Vec<usize>,
}

fn code(long: &[usize]) -> Code {
    let mut count = [0; 16];
    long.iter().for_each(|n| count[*n] += 1);
    count[0] = 0;
    let mut order: Vec<usize> = (0..long.len()).filter(|i| long[*i] > 0).collect();
    order.sort_by_key(|i| long[*i]);
    Code { count, order }
}

/// Unpack deflate data, up to `most` bytes.
fn unzip(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut b = Bits { data, at: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(most);
    loop {
        let last = b.take(1)?;
        let (lit, far) = match b.take(2)? {
            0 => {
                b.at = b.at.next_multiple_of(8);
                let n = b.take(16)?;
                b.take(16)?;
                let i = b.at / 8;
                out.extend(data.get(i..i + n)?);
                b.at += n * 8;
                if last == 1 || out.len() > most {
                    break;
                }
                continue;
            }
            1 => {
                let long: Vec<usize> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                (code(&long), code(&[5; 30]))
            }
            2 => {
                let (n, m, k) = (b.take(5)? + 257, b.take(5)? + 1, b.take(4)? + 4);
                let mut long = [0; 19];
                for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(k) {
                    long[i] = b.take(3)?;
                }
                let first = code(&long);
                let mut long: Vec<usize> = vec![];
                while long.len() < n + m {
                    let (v, times) = match b.symbol(&first)? {
                        16 => (*long.last()?, 3 + b.take(2)?),
                        17 => (0, 3 + b.take(3)?),
                        18 => (0, 11 + b.take(7)?),
                        s => (s, 1),
                    };
                    long.extend(std::iter::repeat_n(v, times));
                }
                (code(&long[..n]), code(&long[n..n + m]))
            }
            _ => return None,
        };
        loop {
            let s = b.symbol(&lit)?;
            if s == 256 || out.len() > most {
                break;
            }
            if s < 256 {
                out.push(s as u8);
                continue;
            }
            let s = s - 257;
            let run = match s {
                0..=7 => s + 3,
                28 => 258,
                _ => {
                    let extra = s / 4 - 1;
                    ((4 + s % 4) << extra) + 3 + b.take(extra)?
                }
            };
            let s = b.symbol(&far)?;
            let back = if s < 4 { s + 1 } else { ((2 + s % 2) << (s / 2 - 1)) + 1 + b.take(s / 2 - 1)? };
            let from = out.len().checked_sub(back)?;
            for i in 0..run {
                out.push(out[from + i]);
            }
        }
        if last == 1 || out.len() > most {
            break;
        }
    }
    Some(out)
}
