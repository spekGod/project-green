//! JSON in, checked 3D model out.

pub mod compare;
pub mod export;
pub mod field;
pub mod font;
pub mod formula;
pub mod json;
pub mod loft;
pub mod math;
pub mod measure;
pub mod mesh;
pub mod paint;
pub mod path;
pub mod picture;
pub mod relief;
pub mod render;
pub mod scene;
pub mod shape;
pub mod simplify;

use field::Field;
use json::J;
use math::*;
use mesh::{parallel, Mesh, Raw};
use shape::*;

pub struct Built {
    pub mesh: Mesh,
    /// One colour per triangle. The top byte is the finish.
    pub color: Vec<u32>,
    /// A colour for each triangle's corners, which differ where a colour fades.
    pub tint: Vec<[u32; 3]>,
    /// The space each named part takes up.
    pub places: Vec<(String, V, V)>,
    pub lo: V,
    pub hi: V,
    pub report: Vec<(&'static str, J)>,
    pub passed: bool,
}

pub fn problems(list: Vec<scene::Problem>) -> J {
    J::Arr(
        list.into_iter()
            .map(|p| {
                let mut o = vec![("path", J::s(p.path)), ("message", J::s(p.msg))];
                if !p.hint.is_empty() {
                    o.push(("hint", J::s(p.hint)));
                }
                J::obj(o)
            })
            .collect(),
    )
}

fn problem(path: &str, msg: String, hint: &str) -> Vec<scene::Problem> {
    vec![scene::Problem { path: path.into(), msg, hint: hint.into() }]
}

/// The parts, and a box that holds all of them.
fn load(text: &str) -> Result<(scene::Scene, V, V), Vec<scene::Problem>> {
    let j = json::parse(text).map_err(|e| problem("", format!("not valid JSON: {e}"), ""))?;
    let scene = scene::read(&j)?;
    let parts = &scene.parts;
    let (lo, hi) = scene::bounds(parts);
    let room = swell(parts);
    let (lo, hi) = (sub(lo, [room; 3]), add(hi, [room; 3]));
    let size = sub(hi, lo);
    if size.iter().any(|s| s.is_nan() || *s <= 0.0) {
        return Err(problem("parts", "nothing is left of the model".into(), "a \"keep\" part does not overlap the parts before it"));
    }
    Ok((scene, lo, hi))
}

/// Where there is material, for each question. See `measure::HINT` for how to ask.
pub fn measure(text: &str, questions: &[String]) -> Result<J, Vec<scene::Problem>> {
    let (scene, lo, hi) = load(text)?;
    measure::measure(&Field::new(&scene.parts, lo, hi), lo, hi, &scene.vars, questions)
}

pub fn build(text: &str, detail: Option<&str>) -> Result<Built, Vec<scene::Problem>> {
    let (scene, lo, hi) = load(text)?;
    let parts = &scene.parts;
    let size = sub(hi, lo);
    let mut warnings: Vec<String> = vec![];
    // Cells across the longest side, how much finer or coarser than usual, and the most blocks.
    let (steps, factor, most) = match detail.or(scene.detail.as_deref()) {
        Some("draft") => (90.0, 1.6, 6_000),
        Some("fine") => (320.0, 0.5, 40_000),
        _ => (180.0, 0.9, 18_000),
    };
    let base = size[0].max(size[1]).max(size[2]) / steps;
    let field = Field::new(parts, sub(lo, [3.0 * base; 3]), add(hi, [3.0 * base; 3]));
    let raw = mesh::build(&field, lo, hi, base, factor, most);
    if raw.mesh.f.is_empty() {
        return Err(problem("parts", "nothing is left of the model".into(), "a cut or keep removed everything"));
    }
    let (coarse, cell) = (raw.coarse, raw.fine);
    let owners = parallel(raw.mesh.v.chunks(4096).collect(), |c| c.iter().map(|p| field.owner(*p)).collect::<Vec<_>>()).concat();
    let near: Vec<(V, f64)> = raw.mesh.v.iter().copied().zip(raw.cell.iter().copied()).collect();
    let mut rough = vec![];
    idle(parts, &near, "", &mut warnings, &mut rough);
    // Coarser cells than asked for only matter where a part gets too few of them to keep its shape.
    if raw.stretch > 1.0 {
        let finer = if most < 40_000 { "use --detail fine, " } else { "" };
        if !rough.is_empty() {
            let more = if rough.len() > 6 { format!(" and {} more", rough.len() - 6) } else { String::new() };
            warnings.push(format!(
                "there is not enough room for all the detail asked for, so {}{more} may look rough or lose detail; {finer}make their smallest sizes larger, or build them as a model of their own",
                rough.iter().take(6).map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", "),
            ));
        } else if raw.stretch >= 4.0 && field.everything().has_cuts() {
            warnings.push(format!(
                "there is not enough room for all the detail asked for: walls or gaps left by cuts that are thinner than {:.1} mm may be missing; {finer}or build that area as a model of its own",
                base / 8.0 * raw.stretch,
            ));
        }
    }
    let (pieces, holes) = pieces(&raw.mesh, &owners, parts, cell, &mut warnings);
    let thin = thinnest(&field, &raw);

    let plain = owners.iter().all(|o| o.1 == owners[0].1);
    let first = owners[0].1.unwrap_or(export::PLAIN);
    let (raw, color) = if plain {
        let n = raw.mesh.f.len();
        (raw, vec![first; n])
    } else {
        paint::split(raw, &owners, |p| field.owner(p).1.unwrap_or(export::PLAIN))
    };
    let tol = raw.cell.iter().map(|c| c * 0.05).collect();
    let (mut mesh, mut color) = simplify::simplify(raw.mesh, &color, tol, |p| field.dist(p));
    // Merging moves points a little; put them back on the true surface.
    parallel(mesh.v.chunks_mut(1024).collect(), |c| {
        for p in c {
            let start = *p;
            for _ in 0..3 {
                *p = sub(*p, mul(field.gradient(*p, cell * 1e-3), field.dist(*p)));
            }
            if len(sub(*p, start)) > coarse * 0.1 {
                *p = start;
            }
        }
    });
    weld(&mut mesh, &mut color);
    let tint = if plain || !fades(parts) {
        color.iter().map(|c| [*c; 3]).collect()
    } else {
        paint::corners(&mesh, &color, |p| field.owner(p).1.unwrap_or(export::PLAIN))
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.v {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let size = sub(hi, lo);
    let volume = volume(&mesh);
    let area = mesh.f.iter().map(|f| len(export::face_normal(&mesh, f)) / 2.0).sum::<f64>();
    let open = open_edges(&mesh);

    let mut report = vec![
        ("size", J::nums(&size)),
        ("min", J::nums(&lo)),
        ("max", J::nums(&hi)),
        ("volume_cm3", J::n(volume / 1000.0)),
        ("area_cm2", J::n(area / 100.0)),
        ("pieces", J::n(pieces.len() as f64)),
        ("watertight", J::Bool(open == 0)),
    ];
    if pieces.len() > 1 {
        report.push(("separate_pieces", J::Arr(pieces.iter().take(12).cloned().collect())));
    }
    if holes > 0 {
        report.push(("sealed_cavities", J::n(holes as f64)));
    }
    if let Some((t, p)) = thin {
        report.push(("thinnest", J::obj(vec![("mm", J::n((t * 100.0).round() / 100.0)), ("at", J::nums(&p.map(|x| (x * 10.0).round() / 10.0)))])));
    }
    report.push(("surface_error_mm", J::n(worst_miss(&field, &mesh))));
    report.push(("triangles", J::n(mesh.f.len() as f64)));
    report.push(("grid_mm", J::nums(&[coarse, cell])));

    let facts = Facts { size, volume, pieces: pieces.len(), holes, thin: thin.map_or(f64::INFINITY, |t| t.0), cell };
    let checks = match &scene.check {
        Some(c) => check(c, &facts)?,
        None => vec![],
    };
    let passed = open == 0 && checks.iter().all(|c| c.0);
    if !checks.is_empty() {
        report.push(("checks", J::Arr(checks.into_iter().map(|c| c.1).collect())));
    }
    if !warnings.is_empty() {
        report.push(("warnings", J::strs(&warnings)));
    }
    let place = |p: &Part| {
        let (a, b) = scene::bounds(std::slice::from_ref(p));
        (p.id.clone(), a, b)
    };
    let places = parts.iter().map(place).collect();
    Ok(Built { mesh, color, tint, places, lo, hi, report, passed })
}

/// Does any colour fade in, instead of having a hard edge?
fn fades(parts: &[Part]) -> bool {
    parts.iter().any(|p| p.soft > 0.0 || matches!(&p.solid, Solid::Group(g) if fades(g)))
}

pub fn volume(m: &Mesh) -> f64 {
    m.f.iter().map(|f| f.map(|i| m.v[i as usize])).map(|[a, b, c]| dot(a, cross(b, c)) / 6.0).sum()
}

/// Largest distance between the triangles and the ideal surface, measured at corners and centres.
fn worst_miss(field: &Field, m: &Mesh) -> f64 {
    parallel(m.f.chunks(1024).collect(), |c| {
        c.iter()
            .flat_map(|f| {
                let [a, b, c] = f.map(|i| m.v[i as usize]);
                [a, mul(add(add(a, b), c), 1.0 / 3.0)]
            })
            .map(|p| field.dist(p).abs())
            .fold(0.0, f64::max)
    })
    .into_iter()
    .fold(0.0, f64::max)
}

/// Edges that are not matched by the same edge running the other way.
pub fn open_edges(m: &Mesh) -> usize {
    // Going both ways along an edge the same number of times means it is closed.
    let mut e: Vec<(u32, u32, i32)> = Vec::with_capacity(m.f.len() * 3);
    for f in &m.f {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            e.push(if a < b { (a, b, 1) } else { (b, a, -1) });
        }
    }
    e.sort_unstable();
    e.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)).filter(|c| c.iter().map(|x| x.2).sum::<i32>() != 0).count()
}

/// Files store points less exactly than they are worked out. Neighbours that would be written as the
/// same point become one, so no triangle has a side of no length.
fn weld(m: &mut Mesh, color: &mut Vec<u32>) {
    let place = |i: u32| m.v[i as usize].map(|x| x as f32);
    let mut to: Vec<u32> = (0..m.v.len() as u32).collect();
    let mut found = false;
    for f in &m.f {
        for k in 0..3 {
            let (mut a, mut b) = (f[k], f[(k + 1) % 3]);
            if place(a) != place(b) {
                continue;
            }
            while to[a as usize] != a {
                a = to[a as usize];
            }
            while to[b as usize] != b {
                b = to[b as usize];
            }
            to[a.max(b) as usize] = a.min(b);
            found = true;
        }
    }
    if !found {
        return;
    }
    // Each point leads to a lower one, so one pass from the lowest up settles them all.
    for i in 0..to.len() {
        to[i] = to[to[i] as usize];
    }
    let (mut f, mut c) = (vec![], vec![]);
    for (t, col) in m.f.iter().zip(color.iter()) {
        let t = t.map(|x| to[x as usize]);
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            f.push(t);
            c.push(*col);
        }
    }
    (m.f, *color) = (f, c);
}

/// Warn about parts that leave no mark on the finished surface.
/// Warn about parts that nothing of can be seen, and collect those whose cells are too large for them.
fn idle(parts: &[Part], pts: &[(V, f64)], prefix: &str, warnings: &mut Vec<String>, rough: &mut Vec<String>) {
    let marks = parallel(parts.iter().collect(), |p| {
        let near: Vec<(V, f64)> = pts
            .iter()
            .copied()
            .filter(|(v, cell)| {
                let reach = cell * 0.4 + p.blend;
                // Panels work on everything inside them, other parts only where their own surface is.
                p.near(*v, reach).is_some_and(|d| d > -reach || p.op == Op::Panel)
            })
            .collect();
        near
    });
    for (p, near) in parts.iter().zip(marks) {
        let name = format!("{prefix}{}", p.id);
        if near.is_empty() {
            warnings.push(match p.op {
                Op::Add => format!("\"{name}\" cannot be seen: it is completely inside other parts, was cut away, or is thinner than the grid"),
                Op::Cut => format!("the cut \"{name}\" removes nothing: it misses the parts before it, or only touches their surface"),
                Op::Panel => format!("\"{name}\" changes nothing: the surface of the parts before it does not pass through it"),
                Op::Keep => format!("\"{name}\" changes nothing: the parts before it already fit inside it"),
            });
        } else if let (Solid::Group(inner), None) = (&p.solid, &p.hollow) {
            let by = p.squeeze();
            let local: Vec<(V, f64)> = p.at.iter().flat_map(|x| near.iter().map(|(v, c)| (p.enter(x.unrot(sub(*v, x.t))), c / by))).collect();
            idle(inner, &local, &format!("{name}."), warnings, rough);
        } else {
            // `fine` is a third of the narrowest size, so beyond twice that there are under 1.5 cells across.
            let mut cells: Vec<f64> = near.iter().map(|n| n.1).collect();
            let mid = cells.len() / 2;
            if *cells.select_nth_unstable_by(mid, f64::total_cmp).1 > p.fine * 2.0 {
                rough.push(name);
            }
        }
    }
}

/// Loose pieces of the model, largest first, and the number of sealed cavities.
fn pieces(m: &Mesh, owners: &[(usize, Option<u32>)], parts: &[Part], cell: f64, warnings: &mut Vec<String>) -> (Vec<J>, usize) {
    let mut up: Vec<u32> = (0..m.v.len() as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    for f in &m.f {
        let a = root(&mut up, f[0]);
        for x in [f[1], f[2]] {
            let b = root(&mut up, x);
            up[b as usize] = a;
        }
    }
    struct Piece {
        vol: f64,
        v: Vec<u32>,
    }
    let mut list: std::collections::BTreeMap<u32, Piece> = Default::default();
    for f in &m.f {
        let [a, b, c] = f.map(|i| m.v[i as usize]);
        list.entry(root(&mut up, f[0])).or_insert(Piece { vol: 0.0, v: vec![] }).vol += dot(a, cross(b, c)) / 6.0;
    }
    for i in 0..m.v.len() as u32 {
        if let Some(p) = list.get_mut(&root(&mut up, i)) {
            p.v.push(i);
        }
    }
    let (mut solid, holes): (Vec<Piece>, Vec<Piece>) = list.into_values().partition(|p| p.vol > 0.0);
    solid.sort_by(|a, b| b.vol.total_cmp(&a.vol));
    let sample = |p: &Piece| -> Vec<V> { p.v.iter().step_by(p.v.len() / 1500 + 1).map(|i| m.v[*i as usize]).collect() };
    let names = |p: &Piece| {
        let mut o: Vec<usize> = p.v.iter().map(|i| owners[*i as usize].0).collect();
        o.sort_unstable();
        o.dedup();
        o.into_iter().map(|i| parts[i].id.as_str()).collect::<Vec<_>>()
    };
    let main = solid.first().map(sample).unwrap_or_default();
    let out = solid
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut o = vec![("parts", J::strs(&names(p))), ("volume_cm3", J::n(p.vol / 1000.0))];
            if (1..12).contains(&i) {
                // A rough search over samples, then a few exact steps back and forth.
                let closest = |to: V, among: &[u32]| {
                    let far = |i: &u32| len(sub(m.v[*i as usize], to));
                    m.v[*among.iter().min_by(|x, y| far(x).total_cmp(&far(y))).unwrap() as usize]
                };
                let pairs = sample(p).into_iter().flat_map(|a| main.iter().map(move |b| (a, *b)));
                let (mut a, mut b) = pairs.min_by(|x, y| len(sub(x.0, x.1)).total_cmp(&len(sub(y.0, y.1)))).unwrap();
                for _ in 0..4 {
                    b = closest(a, &solid[0].v);
                    a = closest(b, &p.v);
                }
                let gap = len(sub(a, b));
                o.push(("at", J::nums(&a.map(|x| (x * 10.0).round() / 10.0))));
                o.push(("about_mm_from_largest", J::n((gap * 10.0).round() / 10.0)));
            }
            J::obj(o)
        })
        .collect::<Vec<_>>();
    if solid.iter().skip(1).any(|p| p.vol < cell.powi(3) * 8.0) {
        warnings.push("there are tiny loose specks; look for shapes that barely touch or cuts that leave slivers".into());
    }
    (out, holes.len())
}

/// Shortest way straight through the material, and where.
fn thinnest(field: &Field, raw: &Raw) -> Option<(f64, V)> {
    let m = &raw.mesh;
    let picks: Vec<&[u32; 3]> = m.f.iter().step_by(m.f.len() / 12000 + 1).collect();
    let far = m.v.iter().fold(0.0, |a: f64, p| a.max(len(sub(*p, m.v[0])))) * 1.1;
    parallel(picks.chunks(256).collect(), |c| {
        let mut best: Option<(f64, V)> = None;
        for f in c {
            let cell = raw.cell[f[0] as usize];
            let p = mul(f.iter().fold([0.0; 3], |a, i| add(a, m.v[*i as usize])), 1.0 / 3.0);
            let n = field.gradient(p, cell * 1e-3);
            let start = field.dist(p);
            // Skip spots where the triangle does not lie on the surface, such as sharp corners.
            if start.abs() > cell * 0.02 || dot(n, unit(export::face_normal(m, f))) < 0.98 {
                continue;
            }
            let mut t = cell * 0.05;
            while t < far {
                let q = sub(p, mul(n, t));
                let d = field.dist(q);
                if !measure::solid_at(field, q, d) {
                    // Only opposite faces make a wall; a sharp corner is not a thin wall.
                    let far_side = field.gradient(q, cell * 1e-3);
                    if t > cell * 0.1 && dot(far_side, n) < -0.7 && best.is_none_or(|b| t < b.0) {
                        best = Some((t, p));
                    }
                    break;
                }
                t += (-d).max(cell * 0.01);
            }
        }
        best
    })
    .into_iter()
    .flatten()
    .min_by(|a, b| a.0.total_cmp(&b.0))
}

struct Facts {
    size: V,
    volume: f64,
    pieces: usize,
    holes: usize,
    thin: f64,
    cell: f64,
}

const CHECKS: [&str; 7] = ["pieces", "size", "max_size", "min_size", "volume_cm3", "min_wall", "sealed_cavities"];

fn check(c: &J, got: &Facts) -> Result<Vec<(bool, J)>, Vec<scene::Problem>> {
    let J::Obj(items) = c else {
        return Err(problem("check", "must be an object".into(), "{\"pieces\": 1, \"max_size\": [100, 100, 50]}"));
    };
    let slack = (got.cell * 0.1).max(0.05);
    let mut out = vec![];
    for (k, want) in items {
        let path = format!("check.{k}");
        let nums: Vec<f64> = match want {
            J::Num(n) => vec![*n],
            J::Arr(a) => a.iter().filter_map(|x| x.num()).collect(),
            _ => vec![],
        };
        let needs = |n: usize, what: &str| {
            if nums.len() == n { Ok(()) } else { Err(problem(&path, format!("must be {what}"), "")) }
        };
        let sized = |ok: &dyn Fn(f64, f64) -> bool| (0..3).all(|i| ok(got.size[i], nums[i]));
        let three = "a list of 3 numbers [x, y, z]";
        let (ok, have) = match k.as_str() {
            "pieces" => {
                needs(1, "a number")?;
                (got.pieces as f64 == nums[0], J::n(got.pieces as f64))
            }
            "sealed_cavities" => {
                needs(1, "a number")?;
                (got.holes as f64 == nums[0], J::n(got.holes as f64))
            }
            "min_wall" => {
                needs(1, "a number")?;
                (got.thin >= nums[0] - slack, J::n(got.thin))
            }
            "volume_cm3" => {
                needs(2, "a range [least, most]")?;
                let v = got.volume / 1000.0;
                (v >= nums[0] && v <= nums[1], J::n(v))
            }
            "size" | "max_size" | "min_size" => {
                needs(3, three)?;
                let ok = match k.as_str() {
                    "size" => sized(&|a, b| (a - b).abs() <= slack),
                    "max_size" => sized(&|a, b| a <= b + slack),
                    _ => sized(&|a, b| a >= b - slack),
                };
                (ok, J::nums(&got.size))
            }
            _ => {
                let hint = scene::nearest(k, CHECKS.into_iter()).map_or(format!("one of: {}", CHECKS.join(", ")), |n| format!("did you mean \"{n}\"?"));
                return Err(problem(&path, format!("unknown check \"{k}\""), &hint));
            }
        };
        out.push((ok, J::obj(vec![("check", J::s(k.as_str())), ("ok", J::Bool(ok)), ("want", want.clone()), ("got", have)])));
    }
    Ok(out)
}
