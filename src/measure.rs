//! Answers "where is there material?" along a line, round a circle or across a slice.
//! It asks the distance function itself, so nothing has to be built first.

use crate::field::Field;
use crate::formula;
use crate::json::J;
use crate::math::*;
use crate::mesh::parallel;
use crate::scene::Problem;

/// Most places one question may ask about.
const MOST: usize = 2000;
/// Samples along the longer side of a slice.
const SAMPLES: f64 = 500.0;
/// Closer to a surface than this counts as on it.
const ON: f64 = 1e-7;
/// Shortest step along a line, in mm. Thinner gaps and walls are not seen.
const STEP: f64 = 1e-3;

const HINT: &str = "\"x=5 y=0\" measures along z, \"r=8 a=0,90\" along z at two angles, \"a=0 z=7\" outward, \"r=8 z=7\" round a circle, \"z=7\" a slice, \"0,0,5 to 20,0,9\" any line";

/// Is there material at `p`, where the distance is `d`?
/// Where two parts touch the distance is 0 although the place is inside the model.
/// A real surface has empty space close by on one side; a join between parts has none.
pub fn solid_at(field: &Field, p: V, d: f64) -> bool {
    if d.abs() > ON {
        return d < 0.0;
    }
    // Uneven steps, so that they leave the join whichever way it faces.
    let step = [0.61e-4, 0.37e-4, 0.83e-4];
    (0..8).all(|k| field.dist(add(p, [0, 1, 2].map(|i| if k >> i & 1 == 1 { step[i] } else { -step[i] }))) <= ON)
}

enum Ask {
    Fixed(Vec<(char, f64)>),
    Line(V, V),
}

pub fn measure(field: &Field, lo: V, hi: V, vars: &[(String, f64)], questions: &[String]) -> Result<J, Vec<Problem>> {
    let (mut asks, mut bad) = (vec![], vec![]);
    for q in questions {
        match read(q, vars) {
            Ok(a) => asks.extend(a),
            Err(msg) => bad.push(Problem { path: q.clone(), msg, hint: HINT.into() }),
        }
    }
    if !bad.is_empty() {
        return Err(bad);
    }
    Ok(J::Arr(parallel(asks, |a| answer(field, lo, hi, &a))))
}

/// Split on commas that are not inside brackets.
fn items(s: &str) -> Vec<&str> {
    let mut deep = 0;
    s.split(|c| {
        deep += (c == '(') as i32 - (c == ')') as i32;
        c == ',' && deep == 0
    })
    .map(str::trim)
    .collect()
}

fn read(q: &str, vars: &[(String, f64)]) -> Result<Vec<Ask>, String> {
    let eval = |s: &str| formula::eval(s, vars).map_err(|e| format!("cannot work out \"{s}\": {e}"));
    if let Some((a, b)) = q.split_once(" to ") {
        let point = |s: &str| -> Result<V, String> {
            let v = items(s).into_iter().map(eval).collect::<Result<Vec<_>, _>>()?;
            v.try_into().map_err(|_| "a line needs two points of three numbers each".to_string())
        };
        let (a, b) = (point(a)?, point(b)?);
        return if len(sub(a, b)) > STEP { Ok(vec![Ask::Line(a, b)]) } else { Err("the two points are the same".into()) };
    }

    // Each name runs up to its "=", and its values up to the next name.
    let mut fixed: Vec<(char, Vec<f64>)> = vec![];
    let mut rest = q.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=').ok_or("expected a coordinate, \"=\" and a value")?;
        let name = name.trim();
        let key = match name {
            "x" | "y" | "z" | "r" | "a" => name.chars().next().unwrap(),
            _ => return Err(format!("unknown coordinate \"{name}\"; use x, y, z, r (from the z axis) or a (angle from +x)")),
        };
        if fixed.iter().any(|f| f.0 == key) {
            return Err(format!("\"{key}\" is given twice"));
        }
        let end = after.find('=').map_or(after.len(), |i| {
            let before = after[..i].trim_end();
            before.rfind(|c: char| !c.is_alphanumeric() && c != '_').map_or(0, |j| j + 1)
        });
        let mut values = vec![];
        for item in items(after[..end].trim().trim_end_matches(',')) {
            let ends: Vec<&str> = item.split(':').collect();
            match ends[..] {
                [one] => values.push(eval(one)?),
                [from, to, by] => {
                    let (from, to, by) = (eval(from)?, eval(to)?, eval(by)?);
                    let n = ((to - from) / by + 1e-9).floor();
                    if n.is_nan() || n < 0.0 || n > MOST as f64 {
                        return Err(format!("\"{item}\" is not a usable range; write from:to:step"));
                    }
                    values.extend((0..=n as usize).map(|i| from + by * i as f64));
                }
                _ => return Err(format!("\"{item}\" is not a usable range; write from:to:step")),
            }
        }
        fixed.push((key, values));
        rest = after[end..].trim_start();
    }
    let has = |k: char| fixed.iter().any(|f| f.0 == k);
    let (flat, round) = (has('x') || has('y'), has('r') || has('a'));
    if flat && round {
        return Err("use x and y, or r and a, but not both".into());
    }
    if round && fixed.len() == 1 {
        return Err("give one more coordinate; only x, y or z alone makes a slice".into());
    }
    if fixed.iter().any(|f| f.0 == 'r' && f.1.iter().any(|r| *r < 0.0 || (*r == 0.0 && !has('a')))) {
        return Err("r must be more than 0".into());
    }
    if fixed.is_empty() {
        return Err("nothing to measure".into());
    }
    if fixed.iter().map(|f| f.1.len()).product::<usize>() > MOST {
        return Err(format!("this asks for more than {MOST} measurements"));
    }
    let mut all: Vec<Vec<(char, f64)>> = vec![vec![]];
    for (k, values) in &fixed {
        all = all.iter().flat_map(|a| values.iter().map(move |v| [&a[..], &[(*k, *v)]].concat())).collect();
    }
    Ok(all.into_iter().map(Ask::Fixed).collect())
}

fn answer(field: &Field, lo: V, hi: V, ask: &Ask) -> J {
    let fixed = match ask {
        Ask::Line(a, b) => {
            let long = len(sub(*b, *a));
            let dir = unit(sub(*b, *a));
            let (solid, skims) = walk(field, |t| add(*a, mul(dir, t)), 0.0, long, 1.0);
            return line(vec![("from", J::nums(a)), ("to", J::nums(b)), ("along", J::s("mm from the first point"))], solid, skims);
        }
        Ask::Fixed(f) => f,
    };
    let of = |k: char| fixed.iter().find(|f| f.0 == k).map(|f| f.1);
    let at = J::Obj(fixed.iter().map(|(k, v)| (k.to_string(), J::n(*v))).collect());
    let round = of('r').is_some() || of('a').is_some();
    let polar = |r: f64, a: f64, z: f64| add(Xf::turn(2, a).rot([r, 0.0, 0.0]), axis(2, z));

    if fixed.len() == 3 {
        let p = if round { polar(of('r').unwrap(), of('a').unwrap(), of('z').unwrap()) } else { ['x', 'y', 'z'].map(|k| of(k).unwrap()) };
        let d = field.dist(p);
        let solid = solid_at(field, p, d);
        let mut out = vec![("at", at), ("solid", J::Bool(solid))];
        if d.abs() <= ON && !solid {
            out.push(("note", J::s("this point is on a surface")));
        }
        return J::obj(out);
    }
    if fixed.len() == 1 {
        let i = ['x', 'y', 'z'].iter().position(|k| *k == fixed[0].0).unwrap();
        return slice(field, lo, hi, i, fixed[0].1, at);
    }
    if !round {
        let i = (0..3).find(|i| of(['x', 'y', 'z'][*i]).is_none()).unwrap();
        let base = ['x', 'y', 'z'].map(|k| of(k).unwrap_or(0.0));
        let (solid, skims) = walk(field, |t| add(base, axis(i, t)), lo[i] - 1.0, hi[i] + 1.0, 1.0);
        return line(vec![("at", at), ("along", J::s(["x", "y", "z"][i]))], solid, skims);
    }
    match (of('r'), of('a'), of('z')) {
        (Some(r), Some(a), None) => {
            let (solid, skims) = walk(field, |z| polar(r, a, z), lo[2] - 1.0, hi[2] + 1.0, 1.0);
            line(vec![("at", at), ("along", J::s("z"))], solid, skims)
        }
        (None, Some(a), Some(z)) => {
            let far = lo[0].abs().max(hi[0].abs()).hypot(lo[1].abs().max(hi[1].abs())) + 1.0;
            let (solid, skims) = walk(field, |r| polar(r, a, z), 0.0, far, 1.0);
            line(vec![("at", at), ("along", J::s("r"))], solid, skims)
        }
        (Some(r), None, Some(z)) => {
            let (mut solid, skims) = walk(field, |a| polar(r, a, z), 0.0, 360.0, r.to_radians());
            // A stretch across +x is one stretch, not two.
            if solid.len() > 1 && solid[0][0] == 0.0 && solid[solid.len() - 1][1] == 360.0 {
                let first = solid.remove(0);
                solid.last_mut().unwrap()[1] = 360.0 + first[1];
            }
            line(vec![("at", at), ("along", J::s("a"))], solid, skims)
        }
        _ => unreachable!(),
    }
}

fn line(mut out: Vec<(&str, J)>, solid: Vec<[f64; 2]>, skims: bool) -> J {
    out.push(("solid", J::Arr(solid.iter().map(|s| J::nums(s)).collect())));
    if skims {
        out.push(("note", J::s("part of this line lies on a surface and counts as empty; move it slightly for a clear answer")));
    }
    J::obj(out)
}

/// Stretches of material from `t0` to `t1`. `speed` is mm moved per unit of t.
/// Also says whether some of the way lies on a surface.
fn walk(field: &Field, at: impl Fn(f64) -> V, t0: f64, t1: f64, speed: f64) -> (Vec<[f64; 2]>, bool) {
    let look = |t: f64| {
        let p = at(t);
        let d = field.dist(p);
        (d, solid_at(field, p, d))
    };
    let mut solid: Vec<[f64; 2]> = vec![];
    let (mut t, (mut d, mut full)) = (t0, look(t0));
    let mut from = full.then_some(t0);
    let (mut skim, mut skims) = (0.0, false);
    while t < t1 {
        // The surface is at least |d| away, so nothing is missed on the way.
        let next = (t + d.abs().max(STEP) / speed).min(t1);
        let (e, then) = look(next);
        skim = if d.abs() <= ON && e.abs() <= ON && !full && !then { skim + (next - t) * speed } else { 0.0 };
        skims |= skim > 0.02;
        if full != then {
            let (mut a, mut b) = (t, next);
            for _ in 0..40 {
                let m = (a + b) / 2.0;
                if look(m).1 == full { a = m } else { b = m }
            }
            match from.take() {
                Some(f) => solid.push([f, b]),
                None => from = Some(b),
            }
        }
        (t, d, full) = (next, e, then);
    }
    solid.extend(from.map(|f| [f, t1]));
    // Two parts that touch have no gap between them.
    solid.dedup_by(|b, a| {
        let touch = (b[0] - a[1]) * speed < STEP * 1.5;
        if touch {
            a[1] = b[1];
        }
        touch
    });
    (solid, skims)
}

struct Area {
    /// Length inside along each direction, and samples inside, in grid steps.
    along: [f64; 2],
    count: f64,
    lo: [f64; 2],
    hi: [f64; 2],
    solid: bool,
    edge: bool,
}

impl Area {
    fn new(solid: bool) -> Area {
        Area { along: [0.0; 2], count: 0.0, lo: [f64::INFINITY; 2], hi: [f64::NEG_INFINITY; 2], solid, edge: false }
    }

    /// Each direction is exact one way and rounded to whole rows the other. Together the rounding cancels.
    fn area(&self, cell: f64) -> f64 {
        self.along[0] * self.along[1] / self.count * cell * cell
    }
}

/// Every separate solid area and enclosed gap where the plane cuts the model.
fn slice(field: &Field, lo: V, hi: V, i: usize, c: f64, at: J) -> J {
    let (u, v) = ([1, 0, 0][i], [2, 2, 1][i]);
    let cell = (hi[u] - lo[u]).max(hi[v] - lo[v]) / SAMPLES;
    let n = [u, v].map(|k| ((hi[k] - lo[k]) / cell).ceil() as usize + 4);
    // Off centre, so that samples do not land on the middle lines of the model.
    let o = [lo[u] - 1.53 * cell, lo[v] - 1.47 * cell];
    let place = |a: f64, b: f64| {
        let mut p = [0.0; 3];
        (p[i], p[u], p[v]) = (c, o[0] + a * cell, o[1] + b * cell);
        p
    };
    let look = |p: V| {
        let d = field.dist(p);
        (d, solid_at(field, p, d))
    };
    let d = parallel((0..n[1]).collect(), |b| (0..n[0]).map(|a| look(place(a as f64, b as f64))).collect::<Vec<_>>()).concat();
    let inside = |k: usize| d[k].1;

    let mut up: Vec<usize> = (0..d.len()).collect();
    fn root(up: &mut [usize], mut k: usize) -> usize {
        while up[k] != k {
            up[k] = up[up[k]];
            k = up[k];
        }
        k
    }
    for k in 0..d.len() {
        for (ok, j) in [((k + 1) % n[0] != 0, k + 1), (k + n[0] < d.len(), k + n[0])] {
            if ok && inside(k) == inside(j) {
                let (a, b) = (root(&mut up, k), root(&mut up, j));
                up[a.max(b)] = a.min(b);
            }
        }
    }
    let mut found: std::collections::BTreeMap<usize, Area> = Default::default();
    for k in 0..d.len() {
        let p = [k % n[0], k / n[0]];
        let edge = p[0] == 0 || p[1] == 0 || p[0] + 1 == n[0] || p[1] + 1 == n[1];
        let r = root(&mut up, k);
        let mine = found.entry(r).or_insert_with(|| Area::new(inside(k)));
        mine.edge |= edge;
        mine.count += 1.0;
        for s in 0..2 {
            let j = k + [1, n[0]][s];
            if p[s] + 1 == n[s] {
                continue;
            }
            if inside(j) == inside(k) {
                found.get_mut(&r).unwrap().along[s] += 1.0;
                continue;
            }
            // The edge of the area, exactly, between these two samples.
            let (mut a, mut b) = (0.0, 1.0);
            let base = p.map(|x| x as f64);
            for _ in 0..24 {
                let m = (a + b) / 2.0;
                let q = if s == 0 { place(base[0] + m, base[1]) } else { place(base[0], base[1] + m) };
                if look(q).1 == inside(k) { a = m } else { b = m }
            }
            let x = o[s] + (base[s] + a) * cell;
            let across = o[1 - s] + base[1 - s] * cell;
            let r2 = root(&mut up, j);
            for (who, part) in [(r, a), (r2, 1.0 - a)] {
                let m = found.entry(who).or_insert_with(|| Area::new(!inside(k)));
                (m.lo[s], m.hi[s]) = (m.lo[s].min(x), m.hi[s].max(x));
                (m.lo[1 - s], m.hi[1 - s]) = (m.lo[1 - s].min(across), m.hi[1 - s].max(across));
                m.along[s] += part;
            }
        }
    }
    let list = |solid: bool| {
        let mut all: Vec<&Area> = found.values().filter(|a| a.solid == solid && !(a.edge && !solid)).collect();
        all.sort_by(|a, b| b.area(cell).total_cmp(&a.area(cell)));
        all
    };
    let show = |all: &[&Area]| {
        let one = |a: &&Area| {
            let size = [a.hi[0] - a.lo[0], a.hi[1] - a.lo[1]];
            let mid = [(a.hi[0] + a.lo[0]) / 2.0, (a.hi[1] + a.lo[1]) / 2.0];
            let short = |v: [f64; 2]| J::nums(&v.map(|x| (x * 100.0).round() / 100.0));
            J::obj(vec![("size", short(size)), ("center", short(mid)), ("area_mm2", J::n((a.area(cell) * 100.0).round() / 100.0))])
        };
        J::Arr(all.iter().take(40).map(one).collect())
    };
    let (solid, gaps) = (list(true), list(false));
    let mut out = vec![
        ("at", at),
        ("across", J::strs(&[["x", "y", "z"][u], ["x", "y", "z"][v]])),
        ("area_mm2", J::n((solid.iter().map(|a| a.area(cell)).sum::<f64>() * 100.0).round() / 100.0)),
        ("solid", show(&solid)),
        ("gaps", show(&gaps)),
        ("sees_mm", J::n(cell)),
    ];
    if solid.len() > 40 || gaps.len() > 40 {
        out.push(("note", J::s(format!("only the 40 largest are listed, of {} solid areas and {} gaps", solid.len(), gaps.len()))));
    } else if d.iter().filter(|d| d.0.abs() <= ON && !d.1).count() > 20 {
        out.push(("note", J::s("part of this slice lies on a surface and counts as empty; move it slightly for a clear answer")));
    }
    J::obj(out)
}
