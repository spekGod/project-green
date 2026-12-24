//! Turns the JSON input into parts, working out where everything goes.
//! Every problem is collected, with its path and a hint, so an agent can fix them all in one go.

use crate::font;
use crate::formula;
use crate::json::J;
use crate::loft::{directions, rings, Ring, Skin};
use crate::math::*;
use crate::path::{gear, trace, Stop};
use crate::relief::{Relief, KINDS};
use crate::shape::*;

pub struct Problem {
    pub path: String,
    pub msg: String,
    pub hint: String,
}

pub struct Scene {
    pub parts: Vec<Part>,
    pub check: Option<J>,
    pub detail: Option<String>,
    pub vars: Vec<(String, f64)>,
}

const COMMON: [&str; 23] = [
    "id", "shape", "op", "at", "rotate", "axis", "on", "under", "into", "in", "gap", "repeat", "mirror", "blend",
    "hollow", "open", "color", "finish", "scale", "relief", "raise", "soft", "detail",
];

const SHAPES: [(&str, &[&str]); 19] = [
    ("box", &["size", "round", "corners"]),
    ("cylinder", &["r", "d", "h", "round"]),
    ("cone", &["r1", "r2", "h", "round"]),
    ("sphere", &["r", "d"]),
    ("ellipsoid", &["size"]),
    ("capsule", &["r", "d", "h"]),
    ("torus", &["ring", "r"]),
    ("prism", &["sides", "r", "flats", "h", "round"]),
    ("extrude", &["points", "h", "round", "smooth"]),
    ("revolve", &["points", "round", "smooth", "to_axis"]),
    ("tube", &["points", "r", "d", "smooth", "flat", "hug"]),
    ("loft", &["sections", "straight", "flat", "square", "level"]),
    ("strap", &["points", "width", "thick", "smooth", "closed", "hug", "square"]),
    ("wall", &["points", "thick", "h", "round", "smooth", "closed", "dash"]),
    ("thread", &["r", "d", "pitch", "h", "core", "root", "tip", "left"]),
    ("coil", &["ring", "r", "d", "pitch", "turns", "left"]),
    ("gear", &["teeth", "module", "d", "h"]),
    ("text", &["text", "size", "h", "stroke", "spacing", "align", "round"]),
    ("group", &["parts"]),
];

const ALIASES: [(&str, &str); 29] = [
    ("cube", "box"),
    ("cuboid", "box"),
    ("ball", "sphere"),
    ("pipe", "tube"),
    ("sweep", "tube"),
    ("ring", "torus"),
    ("lathe", "revolve"),
    ("polygon", "extrude"),
    ("hexagon", "prism"),
    ("disc", "cylinder"),
    ("union", "group"),
    ("subtract", "cut"),
    ("helix", "coil"),
    ("spring", "coil"),
    ("spiral", "coil"),
    ("screw", "thread"),
    ("bolt", "thread"),
    ("letters", "text"),
    ("label", "text"),
    ("blade", "wall"),
    ("rib", "wall"),
    ("cog", "gear"),
    ("limb", "loft"),
    ("body", "loft"),
    ("taper", "loft"),
    ("ribbon", "strap"),
    ("belt", "strap"),
    ("band", "strap"),
    ("torso", "loft"),
];

/// Fields that hold numbers, where text is read as a formula.
const NUMBERS: [&str; 48] = [
    "size", "r", "d", "h", "r1", "r2", "ring", "sides", "flats", "points", "via", "to", "round", "corners", "blend",
    "hollow", "gap", "at", "rotate", "grid", "step", "start", "arc", "thick", "pitch", "core", "root", "tip", "turns",
    "teeth", "module", "turn", "rise", "stroke", "spacing", "min_wall", "volume_cm3", "sections", "width", "scale",
    "raise", "soft", "depth", "near", "dash", "scatter", "square", "seed",
];

const FACES: [(&str, usize, f64); 6] =
    [("top", 2, 1.0), ("bottom", 2, -1.0), ("right", 0, 1.0), ("left", 0, -1.0), ("back", 1, 1.0), ("front", 1, -1.0)];

const COLORS: [(&str, u32); 14] = [
    ("white", 0xf2f2f2),
    ("black", 0x26262a),
    ("gray", 0x8e9299),
    ("grey", 0x8e9299),
    ("red", 0xd23c3c),
    ("orange", 0xe8833a),
    ("yellow", 0xf0c53f),
    ("green", 0x4fa35a),
    ("blue", 0x3f74c9),
    ("purple", 0x8358b8),
    ("pink", 0xe58bb0),
    ("brown", 0x8a5a3c),
    ("wood", 0xc79a63),
    ("steel", 0xaab4c0),
];

/// How shiny a surface is. The number goes in a colour's top byte.
pub const FINISHES: [(&str, u32); 5] = [("satin", 0), ("matte", 1), ("gloss", 2), ("metal", 3), ("skin", 4)];

/// Contact overlap in mm. Keeps touching parts joined without changing sizes noticeably.
const TOUCH: f64 = 0.002;

pub fn nearest<'a>(word: &str, options: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let word = word.to_lowercase();
    options
        .map(|o| (edits(&word, o), o))
        .min_by_key(|(n, _)| *n)
        .filter(|(n, o)| *n <= 1 + o.len() / 4)
        .map(|(_, o)| o)
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, c) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let next = (diag + (c != b[j]) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Work out every formula in the input.
fn settle(j: &J, path: &str, number: bool, vars: &[(String, f64)], bad: &mut Vec<Problem>) -> J {
    match j {
        J::Obj(o) => J::Obj(
            o.iter()
                .map(|(k, v)| {
                    let number = NUMBERS.contains(&k.as_str()) || k.ends_with("_size");
                    let fixed = k == "h" && v.str() == Some("through");
                    (k.clone(), if fixed { v.clone() } else { settle(v, &join(path, k), number, vars, bad) })
                })
                .collect(),
        ),
        J::Arr(a) => J::Arr(a.iter().enumerate().map(|(i, v)| settle(v, &format!("{path}[{i}]"), number, vars, bad)).collect()),
        J::Str(s) if number => match formula::eval(s, vars) {
            Ok(n) => J::Num(n),
            Err(e) => {
                bad.push(Problem { path: path.into(), msg: format!("cannot work out \"{s}\": {e}"), hint: "a number, or a formula with + - * / ( ), sqrt, sin and names from \"vars\"".into() });
                J::Num(1.0)
            }
        },
        _ => j.clone(),
    }
}

/// The named values in "vars". Each may use the ones before it.
fn vars(j: &J, bad: &mut Vec<Problem>) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = vec![];
    let mut wrong = |path: String, msg: String| bad.push(Problem { path, msg, hint: "{\"vars\": {\"wall\": 2, \"inner\": \"40 - 2 * wall\"}}".into() });
    match j.get("vars") {
        None => {}
        Some(J::Obj(o)) => {
            for (k, v) in o {
                let path = format!("vars.{k}");
                if !formula::name_ok(k) {
                    wrong(path, format!("\"{k}\" cannot be used as a name"));
                    continue;
                }
                let n = match v {
                    J::Num(n) => Ok(*n),
                    J::Str(s) => formula::eval(s, &out),
                    _ => Err(format!("must be a number or a formula, not {}", v.kind())),
                };
                match n {
                    Ok(n) => out.push((k.clone(), n)),
                    Err(e) => wrong(path, e),
                }
            }
        }
        Some(_) => wrong("vars".into(), "must be an object of names and values".into()),
    }
    out
}

pub fn read(j: &J) -> Result<Scene, Vec<Problem>> {
    let mut c = Ctx { bad: vec![], smallest: f64::INFINITY, defs: vec![], depth: 0 };
    let names = vars(j, &mut c.bad);
    let j = &settle(j, "", false, &names, &mut c.bad);
    let mut scene = Scene { parts: vec![], check: j.get("check").cloned(), detail: None, vars: names };
    c.known(j, "", &["parts", "vars", "define", "check", "detail", "note"]);
    match j.get("define") {
        None => {}
        Some(J::Obj(o)) => {
            for (k, v) in o {
                match v {
                    J::Arr(a) if !a.is_empty() => c.defs.push((k.clone(), v.clone())),
                    _ => c.bad(&format!("define.{k}"), "must be a list of parts", "{\"define\": {\"bolt\": [{\"shape\": \"cylinder\", \"d\": 6, \"h\": 20}]}}"),
                }
            }
        }
        Some(_) => c.bad("define", "must be an object of names and lists of parts", "{\"define\": {\"bolt\": [{\"shape\": \"cylinder\", \"d\": 6, \"h\": 20}]}}"),
    }
    if let Some(d) = j.get("detail") {
        match d.str() {
            Some(s @ ("draft" | "normal" | "fine")) => scene.detail = Some(s.into()),
            _ => c.bad("detail", "detail must be \"draft\", \"normal\" or \"fine\"", ""),
        }
    }
    match j.get("parts") {
        Some(J::Arr(a)) if !a.is_empty() => scene.parts = c.parts(a, "parts"),
        _ if !matches!(j, J::Obj(_)) => c.bad("", "the input must be an object", "start with {\"parts\": [...]}"),
        _ => c.bad("parts", "\"parts\" must be a list with at least one part", "{\"parts\": [{\"shape\": \"box\", \"size\": [20, 20, 10]}]}"),
    }
    if c.bad.is_empty() { Ok(scene) } else { Err(c.bad) }
}

struct Ctx {
    bad: Vec<Problem>,
    /// Narrowest dimension named in the current part, used to pick a fine enough grid.
    smallest: f64,
    /// The parts in "define", by name.
    defs: Vec<(String, J)>,
    /// How many "use" parts we are inside of.
    depth: usize,
}

impl Ctx {
    fn bad(&mut self, path: &str, msg: &str, hint: &str) {
        // A definition used twice would report each mistake twice.
        if self.bad.iter().any(|b| b.path == path && b.msg == msg) {
            return;
        }
        self.bad.push(Problem { path: path.into(), msg: msg.into(), hint: hint.into() });
    }

    fn known(&mut self, j: &J, path: &str, allowed: &[&str]) {
        let J::Obj(items) = j else { return };
        for (k, _) in items {
            if !allowed.contains(&k.as_str()) {
                let hint = match nearest(k, allowed.iter().copied()) {
                    Some(n) => format!("did you mean \"{n}\"?"),
                    None => format!("allowed here: {}", allowed.join(", ")),
                };
                self.bad(&join(path, k), &format!("unknown field \"{k}\""), &hint);
            }
        }
    }

    /// A number, if the field is there.
    fn num(&mut self, j: &J, path: &str, key: &str) -> Option<f64> {
        let v = j.get(key)?;
        if v.num().is_none() {
            self.bad(&join(path, key), &format!("must be a number, not {}", v.kind()), "");
        }
        v.num()
    }

    /// A size: must be there and be above zero.
    fn size(&mut self, j: &J, path: &str, key: &str) -> f64 {
        match j.get(key).map(|v| v.num()) {
            Some(Some(n)) if n > 0.0 && n < 1e6 => {
                self.smallest = self.smallest.min(if key.starts_with('r') && key != "ring" { n * 2.0 } else { n });
                n
            }
            Some(_) => {
                self.bad(&join(path, key), "must be a number above 0, in mm", "");
                1.0
            }
            None => {
                self.bad(path, &format!("missing \"{key}\""), "");
                1.0
            }
        }
    }

    /// Radius from "r", or from "d" as a diameter.
    fn radius(&mut self, j: &J, path: &str) -> f64 {
        match (j.get("r"), j.get("d")) {
            (Some(_), Some(_)) => {
                self.bad(path, "give \"r\" or \"d\", not both", "r is the radius, d is the diameter");
                1.0
            }
            (None, Some(_)) => self.size(j, path, "d") / 2.0,
            _ => self.size(j, path, "r"),
        }
    }

    fn list(&mut self, j: &J, path: &str, key: &str, what: &str, ok: impl Fn(usize) -> bool) -> Option<Vec<f64>> {
        let v = j.get(key)?;
        let nums: Option<Vec<f64>> = v.arr().and_then(|a| a.iter().map(|x| x.num()).collect());
        match nums {
            Some(n) if ok(n.len()) => Some(n),
            _ => {
                self.bad(&join(path, key), &format!("must be {what}"), "");
                None
            }
        }
    }

    fn vec3(&mut self, j: &J, path: &str, key: &str) -> Option<V> {
        self.list(j, path, key, "a list of 3 numbers [x, y, z]", |n| n == 3).map(|v| [v[0], v[1], v[2]])
    }

    fn sizes(&mut self, j: &J, path: &str) -> V {
        let v = self.vec3(j, path, "size");
        if j.get("size").is_none() {
            self.bad(path, "missing \"size\"", "\"size\": [x, y, z]");
        }
        let v = v.unwrap_or([1.0; 3]);
        if v.iter().any(|n| *n <= 0.0 || *n > 1e6) {
            self.bad(&join(path, "size"), "every size must be above 0, in mm", "");
            return [1.0; 3];
        }
        self.smallest = v.iter().fold(self.smallest, |a, b| a.min(*b));
        v
    }

    /// Points, with rounded corners and arcs worked out. `closed` joins the last back to the first.
    fn points<const N: usize>(&mut self, j: &J, path: &str, least: usize, closed: bool) -> Option<Vec<[f64; N]>> {
        let what = if N == 2 { "[a, b]" } else { "[x, y, z]" };
        let msg = format!("must be a list of at least {least} points like {what}");
        let Some(v) = j.get("points") else {
            self.bad(path, &format!("missing \"points\", which {msg}"), "");
            return None;
        };
        let here = join(path, "points");
        let hint = "a third number rounds that corner; {\"via\": [..], \"to\": [..]} is an arc through via";
        let hint = if N == 2 { hint } else { "a fourth number is a bend radius; {\"via\": [..], \"to\": [..]} is an arc through via" };
        let Some(list) = v.arr() else {
            self.bad(&here, &msg, hint);
            return None;
        };
        let nums = |v: &J| -> Option<Vec<f64>> { v.arr()?.iter().map(|x| x.num()).collect() };
        let point = |v: Option<Vec<f64>>| -> Option<[f64; N]> { v?.try_into().ok() };
        let mut stops: Vec<Stop<N>> = vec![];
        for (i, q) in list.iter().enumerate() {
            let stop = if matches!(q, J::Obj(_)) {
                self.known(q, &format!("{here}[{i}]"), &["via", "to"]);
                let end = |k: &str| point(q.get(k).and_then(nums));
                end("to").zip(end("via")).map(|(p, via)| Stop { p, r: 0.0, via: Some(via) })
            } else {
                nums(q).and_then(|mut n| {
                    let r = if n.len() == N + 1 { n.pop()? } else { 0.0 };
                    point(Some(n)).filter(|_| r >= 0.0).map(|p| Stop { p, r, via: None })
                })
            };
            match stop {
                Some(s) if s.via.is_none() && s.r == 0.0 && stops.last().is_some_and(|l| l.p == s.p) => {}
                Some(s) => stops.push(s),
                None => {
                    self.bad(&format!("{here}[{i}]"), &format!("must be a point like {what}"), hint);
                    return None;
                }
            }
        }
        if closed && stops.len() > 1 && stops[stops.len() - 1].via.is_none() && stops[0].p == stops[stops.len() - 1].p {
            stops.pop();
        }
        let arcs = stops.iter().any(|s| s.via.is_some());
        if stops.len() < if arcs { 2 } else { least } {
            self.bad(&here, &format!("needs at least {least} different points"), "");
            return None;
        }
        if self.flag(j, path, "smooth") {
            if arcs || stops.iter().any(|s| s.r > 0.0) {
                self.bad(&here, "use either \"smooth\" or corner radii and arcs, not both", "");
            }
            let pts: Vec<[f64; N]> = stops.iter().map(|s| s.p).collect();
            return Some(curve(&pts, closed));
        }
        match trace(&stops, closed) {
            Ok(p) => Some(p),
            Err((i, e)) => {
                self.bad(&format!("{here}[{i}]"), &e, "");
                None
            }
        }
    }

    fn flag(&mut self, j: &J, path: &str, key: &str) -> bool {
        match j.get(key) {
            None => false,
            Some(J::Bool(b)) => *b,
            Some(_) => {
                self.bad(&join(path, key), "must be true or false", "");
                false
            }
        }
    }

    fn round(&mut self, j: &J, path: &str, most: f64) -> f64 {
        let r = self.num(j, path, "round").unwrap_or(0.0);
        if r < 0.0 || r > most + 1e-9 {
            self.bad(&join(path, "round"), &format!("must be between 0 and {most:.2} for this shape"), "it cannot be more than half of the shortest side");
            return 0.0;
        }
        r.min(most * 0.9999)
    }

    fn parts(&mut self, items: &[J], path: &str) -> Vec<Part> {
        let mut done: Vec<Part> = vec![];
        for (i, j) in items.iter().enumerate() {
            let p = format!("{path}[{i}]");
            if !matches!(j, J::Obj(_)) {
                self.bad(&p, &format!("a part must be an object, not {}", j.kind()), "");
                continue;
            }
            let part = self.part(j, &p, i, &done);
            if done.iter().any(|d| d.id == part.id) {
                self.bad(&join(&p, "id"), &format!("the id \"{}\" is already used", part.id), "give each part its own id");
            }
            done.push(part);
        }
        done
    }

    fn part(&mut self, j: &J, path: &str, index: usize, done: &[Part]) -> Part {
        let id = match j.get("id") {
            Some(J::Str(s)) if !s.is_empty() && !s.contains('.') => s.clone(),
            None => format!("part{}", index + 1),
            _ => {
                self.bad(&join(path, "id"), "must be text without a dot", "");
                format!("part{}", index + 1)
            }
        };
        let op = match j.get("op").map(|o| o.str().unwrap_or("?")) {
            None | Some("add") => Op::Add,
            Some("cut") => Op::Cut,
            Some("keep") => Op::Keep,
            Some("panel" | "paint") => Op::Panel,
            _ => {
                self.bad(&join(path, "op"), "op must be \"add\", \"cut\", \"keep\", \"panel\" or \"paint\"", "cut removes this shape from the parts before it; keep leaves only the overlap; panel raises their surface inside this shape; paint only colours it");
                Op::Add
            }
        };
        if op != Op::Add && done.is_empty() {
            self.bad(&join(path, "op"), "the first part must be an \"add\"", "put the solid first, then the parts that cut it");
        }
        let outside = std::mem::replace(&mut self.smallest, f64::INFINITY);
        let solid = self.solid(j, path, op, done);
        let hollow = self.hollow(j, path, &solid);
        let color = self.color(j, path);
        let scale = self.scale(j, path);
        let relief = self.relief(j, path);
        let mut raise = 0.0;
        if op == Op::Panel && j.get("op").and_then(|o| o.str()) == Some("panel") {
            raise = self.num(j, path, "raise").unwrap_or(0.5);
            if raise == 0.0 {
                self.bad(&join(path, "raise"), "must not be 0", "above 0 stands out, below 0 is sunk in; use \"op\": \"paint\" to only change the colour");
            }
            // The foot and the top of the step must not fall in the same cell.
            self.smallest = self.smallest.min(raise.abs());
            // Keep the height as asked on parts with relief, where distances are understated.
            raise *= ease(done);
        } else if j.get("raise").is_some() {
            self.bad(&join(path, "raise"), "\"raise\" only works with \"op\": \"panel\"", "");
        }
        let soft = self.num(j, path, "soft").unwrap_or(0.0);
        if j.get("soft").is_some() && (op != Op::Panel || soft <= 0.0) {
            self.bad(&join(path, "soft"), "must be above 0, and only works with \"op\": \"paint\" or \"panel\"", "the colour fades in over this many mm from the shape's edge");
        }
        if op == Op::Panel && raise == 0.0 && color.is_none() && !matches!(solid, Solid::Group(_)) {
            self.bad(path, "paint needs a \"color\"", "");
        }
        // The grid that shows this part well: a few cells across its narrowest dimension.
        let mut fine = self.smallest / 3.0 * scale[0].min(scale[1]).min(scale[2]);
        let mut enough = 0.0;
        if op == Op::Panel {
            enough = fine * 1.4;
            fine *= 1.5;
        }
        // Five cells show a ridge well.
        let ridge = relief.iter().map(|r| 0.2 / r.map.iter().map(|m| len(*m)).fold(0.0, f64::max)).fold(f64::INFINITY, f64::min);
        if ridge < fine {
            (fine, enough) = (ridge, ridge.min(fine * 0.5));
        }
        if j.get("detail").is_some() {
            match j.get("detail").and_then(|d| d.num()) {
                Some(d) if d > 0.0 => (fine, enough) = (d / 1.6, d),
                _ => self.bad(&join(path, "detail"), "must be a grid size in mm, above 0", "smaller shows more; \"detail\": \"fine\" for the whole model goes next to \"parts\""),
            }
        }
        self.smallest = outside;
        // 1.17 makes the blend match a fillet of the given radius where two flat faces meet.
        let blend = self.num(j, path, "blend").unwrap_or(0.0) * 1.17;
        if blend < 0.0 {
            self.bad(&join(path, "blend"), "must be 0 or more", "");
        }
        let blend = blend.max(0.0);
        let mut part = Part { id, op, blend, raise, color, soft, solid, hollow, scale, relief, fine, enough, at: vec![], bbox: ([0.0; 3], [0.0; 3]) };
        part.set_box();
        self.place(j, path, &mut part, done);
        part
    }

    fn solid(&mut self, j: &J, path: &str, op: Op, done: &[Part]) -> Solid {
        let dummy = Solid::Sphere { r: 1.0 };
        if j.get("use").is_some() {
            return self.used(j, path);
        }
        let shape = match j.get("shape") {
            Some(J::Str(s)) => s.as_str(),
            None if j.get("parts").is_some() => "group",
            _ => {
                let names: Vec<&str> = SHAPES.iter().map(|s| s.0).collect();
                self.bad(path, "missing \"shape\"", &format!("one of: {}", names.join(", ")));
                return dummy;
            }
        };
        let Some((_, own)) = SHAPES.iter().find(|s| s.0 == shape) else {
            let names = SHAPES.iter().map(|s| s.0);
            let hint = match ALIASES.iter().find(|a| a.0 == shape).map(|a| a.1).or(nearest(shape, names.clone())) {
                Some(n) => format!("did you mean \"{n}\"?"),
                None => format!("one of: {}", names.collect::<Vec<_>>().join(", ")),
            };
            self.bad(&join(path, "shape"), &format!("unknown shape \"{shape}\""), &hint);
            return dummy;
        };
        self.known(j, path, &[&COMMON[..], own, &["note"]].concat());

        match shape {
            "box" => {
                let h = mul(self.sizes(j, path), 0.5);
                let rc = self.num(j, path, "corners").unwrap_or(0.0);
                let most = h[0].min(h[1]);
                if rc < 0.0 || rc > most + 1e-9 {
                    self.bad(&join(path, "corners"), &format!("must be between 0 and {most:.2} for this box"), "it cannot be more than half of the shorter side");
                }
                Solid::Box { h, rd: self.round(j, path, h[0].min(h[1]).min(h[2])), rc: rc.clamp(0.0, most * 0.9999) }
            }
            "cylinder" => {
                let (r, hh) = (self.radius(j, path), self.height(j, path, op, done));
                Solid::Cyl { r, hh, rd: self.round(j, path, r.min(hh)) }
            }
            "cone" => {
                let hh = self.size(j, path, "h") / 2.0;
                let mut r = [0.0; 2];
                for (i, key) in ["r1", "r2"].into_iter().enumerate() {
                    match self.num(j, path, key) {
                        Some(v) if v >= 0.0 => r[i] = v,
                        Some(_) => self.bad(&join(path, key), "must be 0 or more", ""),
                        None if j.get(key).is_none() => self.bad(path, &format!("missing \"{key}\""), "r1 is the bottom radius, r2 the top; use 0 for a point"),
                        None => {}
                    }
                }
                if r[0] + r[1] <= 0.0 {
                    self.bad(path, "r1 and r2 cannot both be 0", "");
                    return dummy;
                }
                self.smallest = self.smallest.min(2.0 * r[0].max(r[1]));
                let mut pts = vec![[0.0, -hh], [r[0], -hh], [r[1], hh], [0.0, hh]];
                pts.dedup();
                if pts[0] == pts[pts.len() - 1] {
                    pts.pop();
                }
                self.spun(j, path, pts)
            }
            "sphere" => Solid::Sphere { r: self.radius(j, path) },
            "ellipsoid" => Solid::Ellipsoid { a: mul(self.sizes(j, path), 0.5) },
            "capsule" => {
                let (r, h) = (self.radius(j, path), self.size(j, path, "h"));
                if h < 2.0 * r {
                    self.bad(&join(path, "h"), "a capsule's h is its full length, so it must be at least twice the radius", "");
                }
                Solid::Capsule { r, hh: (h / 2.0 - r).max(0.0) }
            }
            "torus" => {
                let (ring, r) = (self.size(j, path, "ring"), self.size(j, path, "r"));
                if r >= ring {
                    self.bad(&join(path, "r"), "the tube radius \"r\" must be smaller than \"ring\"", "ring is measured from the centre to the middle of the tube");
                }
                Solid::Torus { ring, r }
            }
            "prism" => {
                let n = self.num(j, path, "sides").unwrap_or(0.0);
                if !(3.0..=64.0).contains(&n) || n.fract() != 0.0 {
                    self.bad(&join(path, "sides"), "must be a whole number from 3 to 64", "");
                    return dummy;
                }
                let half = std::f64::consts::PI / n;
                let r = match (j.get("flats"), j.get("r")) {
                    (Some(_), None) => self.size(j, path, "flats") / 2.0 / half.cos(),
                    (None, Some(_)) => self.size(j, path, "r"),
                    _ => {
                        self.bad(path, "give \"r\" (centre to corner) or \"flats\" (across flat sides)", "");
                        return dummy;
                    }
                };
                // One flat side faces the front.
                let pts = (0..n as usize)
                    .map(|i| {
                        let a = (2 * i + 1) as f64 * half - std::f64::consts::FRAC_PI_2;
                        [r * a.cos(), r * a.sin()]
                    })
                    .collect();
                self.pulled(j, path, op, done, pts)
            }
            "extrude" => {
                let Some(pts) = self.points(j, path, 3, true) else { return dummy };
                self.pulled(j, path, op, done, pts)
            }
            "revolve" => {
                let to_axis = self.flag(j, path, "to_axis");
                let Some(mut pts) = self.points::<2>(j, path, if to_axis { 2 } else { 3 }, !to_axis) else { return dummy };
                let given = |q: &J| q.arr().and_then(|q| q.first()?.num());
                if j.get("smooth").is_some() && !j.get("points").and_then(|p| p.arr()).is_some_and(|p| p.iter().filter_map(given).any(|r| r < 0.0)) {
                    // A smooth curve can swing slightly past the axis.
                    pts.iter_mut().for_each(|q| q[0] = q[0].max(0.0));
                }
                if pts.iter().any(|q| q[0] < 0.0) {
                    self.bad(&join(path, "points"), "points are [radius, z], and a radius cannot be below 0", "");
                    return dummy;
                }
                if to_axis {
                    for q in [pts[pts.len() - 1], pts[0]] {
                        if q[0] > 0.0 {
                            pts.push([0.0, q[1]]);
                        }
                    }
                }
                self.spun(j, path, pts)
            }
            "tube" => {
                let r = self.radius(j, path);
                let Some(pts) = self.points::<3>(j, path, 2, false) else { return dummy };
                let flat = self.flag(j, path, "flat").then(|| {
                    let n = pts.len() - 1;
                    let own = |step: &dyn Fn(usize) -> f64| {
                        let mut far = 0.0;
                        1 + (0..n).take_while(|i| { far += step(*i); far < 2.0 * r }).count()
                    };
                    let long = |i: usize| len(sub(pts[i + 1], pts[i]));
                    Ends {
                        at: [(pts[0], unit(sub(pts[0], pts[1]))), (pts[n], unit(sub(pts[n], pts[n - 1])))],
                        own: [own(&long).min(n), own(&|i| long(n - 1 - i)).min(n)],
                    }
                });
                let pts = match self.hug(j, path, done) {
                    Some(on) => {
                        let gap = self.num(j, path, "gap").unwrap_or(0.0);
                        let (at, up) = settle_on(&on, &pts, r, false);
                        at.iter().zip(up).map(|(p, n)| add(*p, mul(n, gap))).collect()
                    }
                    None => pts,
                };
                if flat.is_some() && j.get("hug").is_some() {
                    self.bad(&join(path, "flat"), "does not work together with \"hug\"", "");
                }
                Solid::Tube { pts: Chain::new(pts), r, flat }
            }
            "loft" => self.loft(j, path),
            "strap" => self.strap(j, path, done),
            "wall" => {
                let closed = self.flag(j, path, "closed");
                let w = self.size(j, path, "thick") / 2.0;
                let hh = self.height(j, path, op, done);
                let rd = self.round(j, path, w.min(hh));
                let Some(pts) = self.points::<2>(j, path, if closed { 3 } else { 2 }, closed) else { return dummy };
                if j.get("dash").is_some() {
                    let Some(d) = self.list(j, path, "dash", "two lengths, [line, gap]", |n| n == 2).filter(|d| d[0] > 0.0 && d[1] > 0.0) else {
                        self.bad(&join(path, "dash"), "must be two lengths above 0, [line, gap]", "for stitches, try [2, 1.2]");
                        return dummy;
                    };
                    let line = if closed { [&pts[..], &pts[..1]].concat() } else { pts };
                    let lines: Vec<Chain<2>> = dashes(&line, d[0], d[1]).into_iter().map(Chain::new).collect();
                    if lines.len() > 4000 {
                        self.bad(&join(path, "dash"), "makes more than 4000 dashes", "use longer ones");
                    }
                    return Solid::Wall { lines, w, hh, rd };
                }
                Solid::Wall { lines: vec![if closed { Chain::closed(pts) } else { Chain::new(pts) }], w, hh, rd }
            }
            "thread" => self.thread(j, path, op, done),
            "coil" => {
                let (ring, r) = (self.size(j, path, "ring"), self.radius(j, path));
                let (pitch, turns) = (self.size(j, path, "pitch"), self.num(j, path, "turns").unwrap_or(0.0));
                if r >= ring {
                    self.bad(path, "the wire radius must be smaller than \"ring\"", "ring is measured from the centre to the middle of the wire");
                }
                if !(turns > 0.0 && turns <= 1000.0) {
                    self.bad(&join(path, "turns"), "must be a number above 0, up to 1000", "the coil is pitch * turns + 2 * r high");
                }
                let hand = if self.flag(j, path, "left") { -1.0 } else { 1.0 };
                Solid::Coil(Coil { ring, r, pitch, turns: turns.max(0.01), hand })
            }
            "gear" => {
                let n = self.num(j, path, "teeth").unwrap_or(0.0);
                if !(6.0..=300.0).contains(&n) || n.fract() != 0.0 {
                    self.bad(&join(path, "teeth"), "must be a whole number from 6 to 300", "");
                    return dummy;
                }
                let m = match (j.get("module"), j.get("d")) {
                    (Some(_), None) => self.size(j, path, "module"),
                    (None, Some(_)) => {
                        let m = self.num(j, path, "d").unwrap_or(1.0).max(1e-3) / (n + 2.0);
                        self.smallest = self.smallest.min(m);
                        m
                    }
                    _ => {
                        self.bad(path, "give \"module\" or \"d\" (diameter over the teeth)", "two gears mesh when their modules are equal, with centres module * (teeth1 + teeth2) / 2 apart");
                        return dummy;
                    }
                };
                self.pulled(j, path, op, done, gear(n as usize, m))
            }
            "text" => self.text(j, path, op, done),
            _ => match j.get("parts") {
                Some(J::Arr(a)) if !a.is_empty() => {
                    let inner = self.parts(a, &join(path, "parts"));
                    if inner.is_empty() { dummy } else { Solid::Group(inner) }
                }
                _ => {
                    self.bad(path, "a group needs a \"parts\" list", "");
                    dummy
                }
            },
        }
    }

    /// A copy of parts described once in "define".
    fn used(&mut self, j: &J, path: &str) -> Solid {
        let dummy = Solid::Sphere { r: 1.0 };
        self.known(j, path, &[&COMMON[..], &["use", "note"]].concat());
        let name = j.get("use").and_then(|u| u.str()).unwrap_or("?").to_string();
        let Some((_, J::Arr(list))) = self.defs.iter().find(|d| d.0 == name).cloned() else {
            let hint = match nearest(&name, self.defs.iter().map(|d| d.0.as_str())) {
                Some(n) => format!("did you mean \"{n}\"?"),
                None if self.defs.is_empty() => "describe it first: {\"define\": {\"bolt\": [parts]}, \"parts\": [...]}".into(),
                None => format!("defined: {}", self.defs.iter().map(|d| d.0.as_str()).collect::<Vec<_>>().join(", ")),
            };
            self.bad(&join(path, "use"), &format!("nothing called \"{name}\" is in \"define\""), &hint);
            return dummy;
        };
        if self.depth >= 8 {
            self.bad(&format!("define.{name}"), "uses itself, or is nested more than 8 deep", "");
            return dummy;
        }
        self.depth += 1;
        let inner = self.parts(&list, &format!("define.{name}"));
        self.depth -= 1;
        if inner.is_empty() { dummy } else { Solid::Group(inner) }
    }

    /// Ovals of changing size along a line.
    fn loft(&mut self, j: &J, path: &str) -> Solid {
        let dummy = Solid::Sphere { r: 1.0 };
        let here = join(path, "sections");
        let hint = "each is [x, y, z, width, depth], or {\"at\": [x, y, z], \"size\": [width, depth], \"turn\": 0, \"square\": 0.3}";
        let Some(list) = j.get("sections").and_then(|s| s.arr()).filter(|s| s.len() > 1) else {
            self.bad(&here, "must be a list of at least 2 cross-sections", hint);
            return dummy;
        };
        let every = self.part_of_one(j, path, "square").unwrap_or(0.0);
        let mut rows: Vec<[f64; 7]> = vec![];
        for (i, s) in list.iter().enumerate() {
            let p = format!("{here}[{i}]");
            let row = if matches!(s, J::Obj(_)) {
                self.known(s, &p, &["at", "size", "turn", "square"]);
                let at = self.vec3(s, &p, "at");
                let size = self.list(s, &p, "size", "[width, depth]", |n| n == 2);
                let turn = self.num(s, &p, "turn").unwrap_or(0.0);
                let square = self.part_of_one(s, &p, "square").unwrap_or(every);
                at.zip(size).map(|(a, s)| [a[0], a[1], a[2], s[0], s[1], turn, square])
            } else {
                let n: Option<Vec<f64>> = s.arr().and_then(|a| a.iter().map(|x| x.num()).collect());
                match n.as_deref() {
                    Some([x, y, z, w]) => Some([*x, *y, *z, *w, *w, 0.0, every]),
                    Some([x, y, z, w, d]) => Some([*x, *y, *z, *w, *d, 0.0, every]),
                    _ => None,
                }
            };
            match row {
                Some(r) if r[3] > 0.0 && r[4] > 0.0 => {
                    if rows.last().is_some_and(|l| l[..3] == r[..3]) {
                        self.bad(&p, "is at the same place as the one before", "");
                        return dummy;
                    }
                    rows.push(r);
                }
                _ => {
                    self.bad(&p, "must be a cross-section with a place and sizes above 0", hint);
                    return dummy;
                }
            }
        }
        let narrow = rows.iter().map(|r| r[3].min(r[4])).fold(f64::INFINITY, f64::min);
        // A pointed end should not ask for a tiny grid all along the shape.
        let mut widths: Vec<f64> = rows.iter().map(|r| r[3].min(r[4])).collect();
        widths.sort_by(f64::total_cmp);
        self.smallest = self.smallest.min(narrow.max(widths[widths.len() / 2] * 0.5));
        let straight = self.flag(j, path, "straight");
        let mut all = vec![];
        for i in 0..rows.len() - 1 {
            let get = |k: isize| {
                let k = i as isize + k;
                let last = rows.len() - 1;
                if k < 0 {
                    std::array::from_fn(|c| 2.0 * rows[0][c] - rows[1][c])
                } else if k as usize > last {
                    std::array::from_fn(|c| 2.0 * rows[last][c] - rows[last - 1][c])
                } else {
                    rows[k as usize]
                }
            };
            let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
            let long = len([c[0] - b[0], c[1] - b[1], c[2] - b[2]]);
            let steps = if straight { 1 } else { (long / (narrow * 0.12).max(0.4)).ceil().clamp(4.0, 24.0) as usize };
            for s in 0..steps {
                all.push(flow(&a, &b, &c, &d, s as f64 / steps as f64));
            }
        }
        all.push(rows[rows.len() - 1]);
        for r in &mut all {
            r[3] = r[3].max(0.01);
            r[4] = r[4].max(0.01);
            r[6] = r[6].clamp(0.0, 1.0);
        }
        let at: Vec<V> = all.iter().map(|r| [r[0], r[1], r[2]]).collect();
        let half: Vec<[f64; 2]> = all.iter().map(|r| [r[3] / 2.0, r[4] / 2.0]).collect();
        let (turn, square): (Vec<f64>, Vec<f64>) = all.iter().map(|r| (r[5], r[6])).unzip();
        let mut ways = directions(&at, false);
        if self.flag(j, path, "level") {
            // Every section faces the way the whole shape runs most.
            let long = sub(at[at.len() - 1], at[0]);
            let i = (0..3).max_by(|a, b| long[*a].abs().total_cmp(&long[*b].abs())).unwrap();
            if at.windows(2).any(|w| (w[1][i] - w[0][i]) * long[i] <= 0.0) {
                self.bad(&join(path, "level"), &format!("needs sections that go steadily along {}", ["x", "y", "z"][i]), "leave out \"level\" to turn each section with the line");
                return dummy;
            }
            ways.fill(axis(i, long[i].signum()));
        }
        Solid::Loft(Skin::new(&rings(&at, &ways, &half, &turn, &square), self.flag(j, path, "flat"), false))
    }

    /// A flat band along a line, which can lie on the parts before it.
    fn strap(&mut self, j: &J, path: &str, done: &[Part]) -> Solid {
        let closed = self.flag(j, path, "closed");
        let (width, thick) = (self.size(j, path, "width"), self.size(j, path, "thick"));
        let square = self.part_of_one(j, path, "square").unwrap_or(0.8);
        let Some(pts) = self.points::<3>(j, path, if closed { 3 } else { 2 }, closed) else { return Solid::Sphere { r: 1.0 } };
        let half = [width / 2.0, thick / 2.0];
        let Some(on) = self.hug(j, path, done) else {
            let n = pts.len();
            let r = rings(&pts, &directions(&pts, closed), &vec![half; n], &vec![0.0; n], &vec![square; n]);
            return Solid::Loft(Skin::new(&r, true, closed));
        };
        let gap = self.num(j, path, "gap").unwrap_or(0.0);
        let (at, up) = settle_on(&on, &pts, width, closed);
        // Sunk in a little, so a strap over a bump still touches at its edges.
        let lift = thick * 0.4 + gap;
        let at: Vec<V> = at.iter().zip(&up).map(|(p, n)| add(*p, mul(*n, lift))).collect();
        let r: Vec<Ring> = directions(&at, closed)
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let d = unit(sub(up[i], mul(t, dot(t, up[i]))));
                Ring { c: at[i], w: cross(d, t), d, half, square }
            })
            .collect();
        Solid::Loft(Skin::new(&r, true, closed))
    }

    /// What a strap or tube should lie on: true for everything before it, or one part's id.
    fn hug<'a>(&mut self, j: &J, path: &str, done: &'a [Part]) -> Option<Box<dyn Fn(V) -> f64 + 'a>> {
        match j.get("hug")? {
            J::Bool(false) => None,
            J::Bool(true) if !done.is_empty() => Some(Box::new(move |p| dist(done, p))),
            J::Str(s) if done.iter().any(|d| d.id == *s) => {
                let on = done.iter().find(|d| d.id == *s)?;
                Some(Box::new(move |p| on.dist(p)))
            }
            _ => {
                self.bad(&join(path, "hug"), "must be true, or the id of an earlier part in this list", "the line is moved onto that surface");
                None
            }
        }
    }

    fn part_of_one(&mut self, j: &J, path: &str, key: &str) -> Option<f64> {
        let v = self.num(j, path, key)?;
        if !(0.0..=1.0).contains(&v) {
            self.bad(&join(path, key), "must be from 0 to 1", "0 is an oval, 1 nearly a rectangle");
        }
        Some(v.clamp(0.0, 1.0))
    }

    fn scale(&mut self, j: &J, path: &str) -> V {
        let v = match j.get("scale") {
            None => return [1.0; 3],
            Some(J::Num(n)) => Some([*n; 3]),
            Some(_) => self.vec3(j, path, "scale"),
        };
        match v {
            Some(v) if v.iter().all(|n| *n >= 0.01 && *n <= 100.0) => v,
            _ => {
                self.bad(&join(path, "scale"), "must be one number, or [x, y, z], each from 0.01 to 100", "1 keeps the size; to flip a part use \"mirror\"");
                [1.0; 3]
            }
        }
    }

    fn relief(&mut self, j: &J, path: &str) -> Vec<Relief> {
        let one;
        let list = match j.get("relief") {
            None => return vec![],
            Some(J::Arr(a)) => &a[..],
            Some(o) => {
                one = [o.clone()];
                &one[..]
            }
        };
        let mut out = vec![];
        for (i, r) in list.iter().enumerate() {
            let p = if list.len() > 1 { format!("{path}.relief[{i}]") } else { join(path, "relief") };
            let hint = "{\"kind\": \"folds\", \"depth\": 1, \"size\": 8}";
            if !matches!(r, J::Obj(_)) {
                self.bad(&p, "must be an object, or a list of them", hint);
                continue;
            }
            self.known(r, &p, &["kind", "depth", "size", "along", "stretch", "near", "seed"]);
            let name = r.get("kind").and_then(|k| k.str()).unwrap_or("?");
            let Some((_, kind)) = KINDS.iter().find(|k| k.0 == name) else {
                let names = KINDS.map(|k| k.0);
                let hint = nearest(name, names.into_iter()).map_or(format!("one of: {}", names.join(", ")), |n| format!("did you mean \"{n}\"?"));
                self.bad(&join(&p, "kind"), &format!("unknown kind of relief \"{name}\""), &hint);
                continue;
            };
            let mut above = |k: &str| match r.get(k).and_then(|v| v.num()) {
                Some(v) if v > 0.0 => v,
                _ => {
                    self.bad(&join(&p, k), "must be a number above 0, in mm", hint);
                    1.0
                }
            };
            let (depth, size) = (above("depth"), above("size"));
            if depth > size {
                self.bad(&join(&p, "depth"), "must not be more than \"size\", or the relief would tear", "depth is the height from low to high, size the distance between ridges");
            }
            let named = |s: &str| ["x", "y", "z"].iter().position(|a| *a == s).map(|i| axis(i, 1.0));
            let along = match r.get("along") {
                None => [0.0, 0.0, 1.0],
                Some(J::Str(s)) if named(s).is_some() => named(s).unwrap(),
                Some(J::Arr(_)) => self.vec3(r, &p, "along").map(unit).filter(|v| len(*v) > 0.5).unwrap_or([0.0, 0.0, 1.0]),
                Some(_) => {
                    self.bad(&join(&p, "along"), "must be \"x\", \"y\", \"z\" or a direction like [1, 0, 2]", "the way the limb, or the hair, runs");
                    [0.0, 0.0, 1.0]
                }
            };
            use crate::relief::Kind::*;
            let stretch = match r.get("stretch").map(|s| s.num()) {
                None => match kind { Folds => 3.0, Strands => 12.0, _ => 1.0 },
                Some(Some(s)) if (1.0..=100.0).contains(&s) => s,
                Some(_) => {
                    self.bad(&join(&p, "stretch"), "must be from 1 to 100", "how much longer than wide each ridge is");
                    1.0
                }
            };
            // Folds run round the limb, so they are packed along it. Strands run along the hair.
            let (long, cross_wise) = if matches!(kind, Strands) { (1.0 / stretch, 1.0) } else { (1.0, 1.0 / stretch) };
            let u = unit(cross(along, if along[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
            let w = cross(along, u);
            let map = [mul(u, cross_wise / size), mul(w, cross_wise / size), mul(along, long / size)];
            let seed = r.get("seed").and_then(|s| s.num()).unwrap_or(0.0);
            let still = matches!(kind, Ribs | Weave);
            let shift = if still { [0.0; 3] } else { [seed * 13.7 + 0.31, seed * 7.1 + 0.57, seed * 3.3 + 0.13] };
            let mut near = vec![];
            if let Some(n) = r.get("near") {
                let spot = |v: &J| -> Option<[f64; 4]> { v.arr()?.iter().map(|x| x.num()).collect::<Option<Vec<f64>>>()?.try_into().ok() };
                match n.arr().and_then(|a| a.iter().map(spot).collect::<Option<Vec<_>>>()) {
                    Some(v) if !v.is_empty() && v.iter().all(|s| s[3] > 0.0) => near = v.iter().map(|s| ([s[0], s[1], s[2]], s[3])).collect(),
                    _ => self.bad(&join(&p, "near"), "must be a list of places like [[x, y, z, radius], ...]", "the relief fades out towards each radius"),
                }
            }
            out.push(Relief { kind: *kind, amp: depth / 2.0, map, shift, near });
        }
        out
    }

    fn thread(&mut self, j: &J, path: &str, op: Op, done: &[Part]) -> Solid {
        let outer = self.radius(j, path);
        let pitch = self.size(j, path, "pitch");
        let hh = self.height(j, path, op, done);
        // Standard metric proportions, unless given.
        let core = self.num(j, path, "core").map_or(outer - 0.5413 * pitch, |d| d / 2.0);
        let root = self.num(j, path, "root").unwrap_or(0.75 * pitch) / 2.0;
        let tip = self.num(j, path, "tip").unwrap_or(0.125 * pitch).min(2.0 * root) / 2.0;
        let mut ok = true;
        if !(core > 0.0 && core < outer) {
            self.bad(path, &format!("the core is {:.2} across, but must be above 0 and below the outer diameter {:.2}", core * 2.0, outer * 2.0), "core is the diameter below the ridge; a smaller pitch gives a thicker core");
            ok = false;
        }
        if !(root > 0.0 && root * 2.0 <= pitch + 1e-9 && tip >= 0.0) {
            self.bad(path, "\"root\", the ridge's width at the core, must be above 0 and no more than \"pitch\"", "tip is the width at the outside");
            ok = false;
        }
        if !ok {
            return Solid::Sphere { r: 1.0 };
        }
        self.smallest = self.smallest.min(outer - core);
        let hand = if self.flag(j, path, "left") { -1.0 } else { 1.0 };
        Solid::Thread(Thread { core, outer, root, tip, pitch, hand, hh })
    }

    fn text(&mut self, j: &J, path: &str, op: Op, done: &[Part]) -> Solid {
        let dummy = Solid::Sphere { r: 1.0 };
        let Some(text) = j.get("text").and_then(|t| t.str()).filter(|t| !t.trim().is_empty()) else {
            self.bad(&join(path, "text"), "must be the text to write", "{\"shape\": \"text\", \"text\": \"HELLO\", \"size\": 10, \"h\": 1}");
            return dummy;
        };
        let size = self.size(j, path, "size");
        let hh = self.height(j, path, op, done);
        let w = if j.get("stroke").is_some() { self.size(j, path, "stroke") } else { 0.17 * size };
        self.smallest = self.smallest.min(w);
        if w > size * 0.25 {
            self.bad(&join(path, "stroke"), &format!("must be at most a quarter of the size, {:.2}", size * 0.25), "thicker lines would fill in the letters");
            return dummy;
        }
        let gap = 0.13 * size + self.num(j, path, "spacing").unwrap_or(0.0);
        let shift = match j.get("align").map(|a| a.str().unwrap_or("?")) {
            None | Some("center") => 0.5,
            Some("left") => 0.0,
            Some("right") => 1.0,
            _ => {
                self.bad(&join(path, "align"), "must be \"left\", \"center\" or \"right\"", "");
                0.5
            }
        };
        let rd = self.round(j, path, (w / 2.0).min(hh));
        let k = (size - w) / 10.0;
        let rows: Vec<&str> = text.split('\n').collect();
        let mut lines = vec![];
        for (n, row) in rows.iter().enumerate() {
            let y = ((rows.len() - 1) as f64 / 2.0 - n as f64) * size * 1.6 - (size - w) / 2.0;
            let (mut x, mut end, first) = (0.0, 0.0, lines.len());
            for c in row.chars() {
                if c == ' ' {
                    x += size * 0.4;
                    continue;
                }
                let Some((strokes, wide)) = font::lines(c) else {
                    self.bad(&join(path, "text"), &format!("the font has no \"{c}\""), "it has A-Z, a-z, 0-9 and . , : - _ + = / ! ? # & ( ) % * < > ' \"");
                    return dummy;
                };
                lines.extend(strokes.into_iter().map(|l| l.into_iter().map(|p| [x + w / 2.0 + p[0] * k, y + p[1] * k]).collect::<Vec<P2>>()));
                end = x + wide * k + w;
                x = end + gap;
            }
            lines[first..].iter_mut().flatten().for_each(|p| p[0] -= end * shift);
        }
        Solid::Wall { lines: lines.into_iter().map(Chain::new).collect(), w: w / 2.0, hh, rd }
    }

    /// Half of "h", where a cut may say "through" to go right through everything before it.
    fn height(&mut self, j: &J, path: &str, op: Op, done: &[Part]) -> f64 {
        if j.get("h").and_then(|h| h.str()) == Some("through") {
            if op != Op::Cut {
                self.bad(&join(path, "h"), "\"through\" only works with \"op\": \"cut\"", "");
            }
            let (lo, hi) = bounds(done);
            let at = j.get("at").and_then(|a| a.arr()).map_or(0.0, |a| a.iter().filter_map(|x| x.num()).map(f64::abs).sum());
            return if lo[0].is_finite() { len(sub(hi, lo)) + at + 1.0 } else { 1.0 };
        }
        self.size(j, path, "h") / 2.0
    }

    fn pulled(&mut self, j: &J, path: &str, op: Op, done: &[Part], pts: Vec<P2>) -> Solid {
        let hh = self.height(j, path, op, done);
        let rd = self.round(j, path, hh);
        let pts = self.outline(path, pts, rd, false);
        Solid::Extrude { pts: Chain::closed(pts), hh, rd }
    }

    fn spun(&mut self, j: &J, path: &str, pts: Vec<P2>) -> Solid {
        let rd = self.round(j, path, 1e6);
        let pts = self.outline(path, pts, rd, true);
        Solid::Revolve { pts: Chain::closed(pts), rd }
    }

    fn outline(&mut self, path: &str, mut pts: Vec<P2>, rd: f64, spun: bool) -> Vec<P2> {
        if crosses_itself(&pts) {
            self.bad(&join(path, "points"), "the outline crosses itself", "list the points in order around the edge");
        }
        let a = area2(&pts);
        if a.abs() < 1e-6 {
            self.bad(&join(path, "points"), "the outline has no area", if spun { "add \"to_axis\": true to fill the profile in to the centre" } else { "" });
        }
        if a < 0.0 {
            pts.reverse();
        }
        match shrink(&pts, rd, spun) {
            Some(p) => p,
            None => {
                self.bad(&join(path, "round"), "too large for this outline", "use a smaller round");
                pts
            }
        }
    }

    fn hollow(&mut self, j: &J, path: &str, solid: &Solid) -> Option<Hollow> {
        if j.get("hollow").is_none() {
            if j.get("open").is_some() {
                self.bad(&join(path, "open"), "\"open\" only works together with \"hollow\"", "\"hollow\": 2 sets a 2 mm wall");
            }
            return None;
        }
        let wall = self.size(j, path, "hollow");
        let thin = (0..3).map(|i| solid.reach(axis(i, 1.0)) + solid.reach(axis(i, -1.0))).fold(f64::INFINITY, f64::min);
        if wall * 2.0 >= thin {
            self.bad(&join(path, "hollow"), &format!("a {wall} mm wall leaves no space inside a shape {thin:.1} mm across"), "");
        }
        let names: Vec<&str> = match j.get("open") {
            None => vec![],
            Some(J::Str(s)) => vec![s],
            Some(J::Arr(a)) => a.iter().map(|x| x.str().unwrap_or("?")).collect(),
            Some(_) => vec!["?"],
        };
        let rd = match solid {
            Solid::Box { rd, .. } | Solid::Cyl { rd, .. } | Solid::Extrude { rd, .. } | Solid::Revolve { rd, .. } => *rd,
            _ => 0.0,
        };
        let mut open = vec![];
        for n in names {
            match FACES.iter().find(|f| f.0 == n) {
                Some(&(_, ax, s)) => {
                    let face = solid.reach(axis(ax, s));
                    open.push((ax, s, face, face - wall.max(rd) - wall * 0.01));
                }
                None => self.bad(&join(path, "open"), "must be a face name, or a list of them", "top, bottom, left, right, front or back"),
            }
        }
        Some(Hollow { wall, open, straight: rd > 0.0 })
    }

    fn color(&mut self, j: &J, path: &str) -> Option<u32> {
        let finish = match j.get("finish") {
            None => 0,
            Some(f) => match FINISHES.iter().find(|x| Some(x.0) == f.str()) {
                Some(x) => x.1 << 24,
                None => {
                    self.bad(&join(path, "finish"), "unknown finish", &format!("one of: {}", FINISHES.map(|f| f.0).join(", ")));
                    0
                }
            },
        };
        let Some(c) = j.get("color") else {
            if finish != 0 {
                self.bad(&join(path, "finish"), "needs a \"color\" next to it", "");
            }
            return None;
        };
        let s = c.str().unwrap_or("?");
        let hex = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        let found = hex.or(COLORS.iter().find(|c| c.0 == s).map(|c| c.1));
        if found.is_none() {
            let names: Vec<&str> = COLORS.iter().map(|c| c.0).collect();
            self.bad(&join(path, "color"), "unknown colour", &format!("use \"#rrggbb\" or one of: {}", names.join(", ")));
        }
        found.map(|c| c | finish)
    }

    fn place(&mut self, j: &J, path: &str, part: &mut Part, done: &[Part]) {
        let mut spin = Xf::ID;
        if let Some(a) = j.get("axis") {
            // An outline pulled along y is drawn in x and z, as seen from the front.
            let drawn = matches!(part.solid, Solid::Extrude { .. } | Solid::Wall { .. });
            spin.m = match a.str() {
                Some("z") => spin.m,
                Some("x") => [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                Some("y") if drawn => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
                Some("y") => [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
                _ => {
                    self.bad(&join(path, "axis"), "must be \"x\", \"y\" or \"z\"", "");
                    spin.m
                }
            };
        }
        let r = self.vec3(j, path, "rotate").unwrap_or([0.0; 3]);
        for i in 0..3 {
            spin = Xf::turn(i, r[i]).after(&spin);
        }
        let at = self.vec3(j, path, "at").unwrap_or([0.0; 3]);
        let copies = self.copies(j, path);
        // Where the part touches its target is worked out before "at" moves it.
        part.at = copies.iter().map(|c| c.after(&spin)).collect();
        let anchor = self.anchor(j, path, part, done);
        part.at = copies.iter().map(|c| Xf::shift(anchor).after(&c.after(&Xf::shift(at).after(&spin)))).collect();
    }

    fn anchor(&mut self, j: &J, path: &str, part: &Part, done: &[Part]) -> V {
        let used: Vec<&str> = ["on", "under", "into", "in"].into_iter().filter(|k| j.get(k).is_some()).collect();
        let gap = self.num(j, path, "gap").unwrap_or(0.0);
        if used.is_empty() {
            if j.get("gap").is_some() && j.get("hug").is_none() {
                self.bad(&join(path, "gap"), "\"gap\" needs \"on\", \"under\" or \"into\"", "");
            }
            return [0.0; 3];
        }
        if used.len() > 1 {
            self.bad(path, &format!("use only one of {}", used.join(", ")), "add \"at\" to fine-tune the position");
            return [0.0; 3];
        }
        let how = used[0];
        let Some(target) = j.get(how).and_then(|v| v.str()) else {
            self.bad(&join(path, how), "must be the id of an earlier part", "");
            return [0.0; 3];
        };
        let (name, face) = target.split_once('.').unwrap_or((target, if how == "under" { "bottom" } else { "top" }));
        let Some(&(_, ax, s)) = FACES.iter().find(|f| f.0 == face) else {
            self.bad(&join(path, how), &format!("unknown face \"{face}\""), "top, bottom, left, right, front or back");
            return [0.0; 3];
        };
        if name == "ground" {
            return axis(2, part.reach(axis(2, -1.0)) + gap);
        }
        let Some(t) = done.iter().find(|d| d.id == name) else {
            let hint = match nearest(name, done.iter().map(|d| d.id.as_str())) {
                Some(n) => format!("did you mean \"{n}\"?"),
                None if done.is_empty() => "only parts listed earlier, in the same list, can be used".into(),
                None => format!("earlier parts in this list: {}", done.iter().map(|d| d.id.as_str()).collect::<Vec<_>>().join(", ")),
            };
            self.bad(&join(path, how), &format!("there is no earlier part with the id \"{name}\""), &hint);
            return [0.0; 3];
        };
        let mut a = [0.0; 3];
        for i in 0..3 {
            a[i] = (t.reach(axis(i, 1.0)) - t.reach(axis(i, -1.0))) / 2.0;
        }
        let edge = t.reach(axis(ax, s));
        match how {
            "in" => {}
            "into" => a[ax] = s * (edge + if part.op == Op::Cut { TOUCH } else { 0.0 } - gap - part.reach(axis(ax, s))),
            _ => a[ax] = s * (edge + gap - TOUCH + part.reach(axis(ax, -s))),
        }
        a
    }

    fn copies(&mut self, j: &J, path: &str) -> Vec<Xf> {
        let mut out = vec![Xf::ID];
        if let Some(r) = j.get("repeat") {
            let p = join(path, "repeat");
            self.known(r, &p, &["ring", "r", "axis", "start", "arc", "turn", "rise", "grid", "step", "at", "scatter", "size", "seed"]);
            // A field that belongs to another kind of pattern would otherwise be ignored without a word.
            let kind = ["ring", "at", "grid", "scatter"].into_iter().find(|k| r.get(k).is_some());
            let fits: &[&str] = match kind {
                Some("ring") => &["r", "axis", "start", "arc", "turn", "rise"],
                Some("grid") => &["step"],
                Some("scatter") => &["size", "seed"],
                _ => &[],
            };
            for k in ["r", "axis", "start", "arc", "turn", "rise", "grid", "step", "at", "scatter", "size", "seed"] {
                if let (Some(kind), true) = (kind, Some(k) != kind && r.get(k).is_some() && !fits.contains(&k)) {
                    let hint = match (kind, k) {
                        ("ring", "step") => "use \"turn\" for the degrees between copies and \"rise\" for how far each one climbs",
                        ("grid", "rise") => "a grid can climb with a third count and step, like {\"grid\": [1, 1, 5], \"step\": [0, 0, 10]}",
                        _ => "remove it, or use one kind of pattern: \"ring\", \"grid\", \"at\" or \"scatter\"",
                    };
                    self.bad(&join(&p, k), &format!("\"{k}\" does not work with \"{kind}\""), hint);
                }
            }
            if r.get("ring").is_some() {
                out = self.ring(r, &p);
            } else if r.get("scatter").is_some() {
                let n = self.num(r, &p, "scatter").unwrap_or(0.0);
                let size = self.vec3(r, &p, "size");
                let Some(size) = size.filter(|s| (1.0..=2000.0).contains(&n) && n.fract() == 0.0 && s.iter().all(|x| *x >= 0.0)) else {
                    self.bad(&p, "needs a whole number of copies up to 2000, and the \"size\" of the box to scatter them in", "{\"scatter\": 40, \"size\": [10, 4, 6], \"seed\": 1}");
                    return out;
                };
                // Evenly spread but irregular: each new place is the best of a few random ones.
                let mut dice = (r.get("seed").and_then(|s| s.num()).unwrap_or(0.0).to_bits() ^ 0x9e37_79b9_7f4a_7c15) | 1;
                let mut roll = || {
                    dice ^= dice << 13;
                    dice ^= dice >> 7;
                    dice ^= dice << 17;
                    (dice >> 11) as f64 / (1u64 << 53) as f64 - 0.5
                };
                let mut spots: Vec<V> = vec![];
                for _ in 0..n as usize {
                    let tries: Vec<V> = (0..6).map(|_| [roll() * size[0], roll() * size[1], roll() * size[2]]).collect();
                    let room = |p: &V| spots.iter().map(|q| len(sub(*p, *q))).fold(f64::INFINITY, f64::min);
                    let best = tries.into_iter().max_by(|a, b| room(a).total_cmp(&room(b))).unwrap();
                    spots.push(best);
                }
                out = spots.into_iter().map(Xf::shift).collect();
            } else if let Some(a) = r.get("at") {
                let spot = |v: &J| -> Option<V> { v.arr()?.iter().map(|x| x.num()).collect::<Option<Vec<f64>>>()?.try_into().ok() };
                match a.arr().and_then(|a| a.iter().map(spot).collect::<Option<Vec<V>>>()) {
                    Some(v) if !v.is_empty() => out = v.into_iter().map(Xf::shift).collect(),
                    _ => self.bad(&join(&p, "at"), "must be a list of places like [[x, y, z], ...]", ""),
                }
            } else if r.get("grid").is_some() {
                let n = self.list(r, &p, "grid", "a list of 1 to 3 counts, like [4, 2]", |n| (1..4).contains(&n));
                let step = self.list(r, &p, "step", "a list of 1 to 3 distances, like [20, 15]", |n| (1..4).contains(&n));
                let (Some(n), Some(step)) = (n, step) else {
                    self.bad(&p, "a grid needs \"step\", the distance between copies", "{\"grid\": [4, 2], \"step\": [20, 15]}");
                    return out;
                };
                if step.len() < n.len() || n.iter().any(|c| *c < 1.0 || c.fract() != 0.0 || *c > 500.0) || n.iter().product::<f64>() > 2000.0 {
                    self.bad(&p, "grid counts must be whole numbers from 1, with one step each and 2000 copies at most", "");
                    return out;
                }
                let get = |i: usize| (n.get(i).map_or(1, |c| *c as usize), step.get(i).copied().unwrap_or(0.0));
                let (x, y, z) = (get(0), get(1), get(2));
                out.clear();
                for k in 0..z.0 {
                    for l in 0..y.0 {
                        for m in 0..x.0 {
                            let mid = |c: (usize, f64), i: usize| (i as f64 - (c.0 - 1) as f64 / 2.0) * c.1;
                            out.push(Xf::shift([mid(x, m), mid(y, l), mid(z, k)]));
                        }
                    }
                }
            } else {
                self.bad(&p, "needs \"ring\", \"grid\", \"at\" or \"scatter\"", "{\"ring\": 6, \"r\": 30} or {\"grid\": [4, 2], \"step\": [20, 15]}");
            }
        }
        if let Some(m) = j.get("mirror") {
            let s = m.str().unwrap_or("?");
            if s.is_empty() || s.chars().any(|c| !"xyz".contains(c)) {
                self.bad(&join(path, "mirror"), "must be \"x\", \"y\", \"z\" or several, like \"xy\"", "");
                return out;
            }
            for c in s.bytes() {
                let flip = Xf::flip((c - b'x') as usize);
                out = out.iter().copied().chain(out.iter().map(|x| flip.after(x))).collect();
            }
        }
        out
    }

    fn ring(&mut self, r: &J, p: &str) -> Vec<Xf> {
        let n = self.num(r, p, "ring").unwrap_or(0.0);
        if !(1.0..=2000.0).contains(&n) || n.fract() != 0.0 {
            self.bad(&join(p, "ring"), "must be a whole number of copies, from 1 to 2000", "");
            return vec![Xf::ID];
        }
        let rad = self.num(r, p, "r").unwrap_or(0.0);
        let start = self.num(r, p, "start").unwrap_or(0.0);
        let arc = self.num(r, p, "arc").unwrap_or(360.0);
        let turn = self.num(r, p, "turn");
        let rise = self.num(r, p, "rise").unwrap_or(0.0);
        if turn.is_some() && r.get("arc").is_some() {
            self.bad(&join(p, "turn"), "use \"turn\" or \"arc\", not both", "turn is the angle between copies, arc the angle from the first to the last");
        }
        let ax = match r.get("axis").map(|a| a.str().unwrap_or("?")) {
            None | Some("z") => 2,
            Some("x") => 0,
            Some("y") => 1,
            _ => {
                self.bad(&join(p, "axis"), "must be \"x\", \"y\" or \"z\"", "");
                2
            }
        };
        let step = turn.unwrap_or(if arc.abs() >= 360.0 { arc / n } else { arc / (n - 1.0).max(1.0) });
        // The first copy sits at +x, or at +z when turning about x or y.
        let out = Xf::shift(axis(if ax == 2 { 0 } else { 2 }, rad));
        let copy = |i: f64| Xf::shift(axis(ax, i * rise)).after(&Xf::turn(ax, start + i * step)).after(&out);
        (0..n as usize).map(|i| copy(i as f64)).collect()
    }
}

pub fn bounds(parts: &[Part]) -> (V, V) {
    let mut b = ([0.0; 3], [0.0; 3]);
    for i in 0..3 {
        b.0[i] = -reach(parts, axis(i, -1.0));
        b.1[i] = reach(parts, axis(i, 1.0));
    }
    b
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.into() } else { format!("{path}.{key}") }
}

/// A point `t` of the way from `b` to `c`, on a smooth curve through all four (Catmull-Rom).
fn flow<const N: usize>(a: &[f64; N], b: &[f64; N], c: &[f64; N], d: &[f64; N], t: f64) -> [f64; N] {
    std::array::from_fn(|k| {
        0.5 * (2.0 * b[k]
            + (c[k] - a[k]) * t
            + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * t * t
            + (3.0 * b[k] - a[k] - 3.0 * c[k] + d[k]) * t * t * t)
    })
}

/// Points at even steps along a line.
fn even(pts: &[V], step: f64, closed: bool) -> Vec<V> {
    let line = if closed { [pts, &pts[..1]].concat() } else { pts.to_vec() };
    let long: f64 = line.windows(2).map(|w| len(sub(w[1], w[0]))).sum();
    let n = (long / step).ceil().clamp(4.0, 600.0) as usize;
    let (mut out, mut i, mut before) = (vec![], 0, 0.0);
    for k in 0..if closed { n } else { n + 1 } {
        let want = long * k as f64 / n as f64;
        while i + 2 < line.len() && before + len(sub(line[i + 1], line[i])) < want {
            before += len(sub(line[i + 1], line[i]));
            i += 1;
        }
        let (a, b) = (line[i], line[i + 1]);
        let t = ((want - before) / len(sub(b, a)).max(1e-12)).clamp(0.0, 1.0);
        out.push(add(a, mul(sub(b, a), t)));
    }
    out
}

/// Move a line onto a surface and pull it taut, so it spans dents and small folds.
/// Gives the places and which way is out.
fn settle_on(on: &dyn Fn(V) -> f64, pts: &[V], width: f64, closed: bool) -> (Vec<V>, Vec<V>) {
    let mut at = even(pts, (width / 4.0).clamp(0.4, 2.0), closed);
    let n = at.len();
    let up = |p: V| {
        let h = 0.05;
        unit([0, 1, 2].map(|i| on(add(p, axis(i, h))) - on(sub(p, axis(i, h)))))
    };
    let land = |p: V, both: bool| {
        let mut p = p;
        for _ in 0..80 {
            let d = on(p);
            if d.abs() < 0.01 || (!both && d > 0.0) {
                break;
            }
            p = sub(p, mul(up(p), d));
        }
        p
    };
    for p in &mut at {
        *p = land(*p, true);
    }
    let around = |v: &[V], i: usize| {
        let (a, b) = if closed { ((i + n - 1) % n, (i + 1) % n) } else { (i.max(1) - 1, (i + 1).min(n - 1)) };
        add(mul(v[i], 0.5), mul(add(v[a], v[b]), 0.25))
    };
    for _ in 0..12 {
        let next: Vec<V> = (0..n).map(|i| if !closed && (i == 0 || i == n - 1) { at[i] } else { land(around(&at, i), false) }).collect();
        at = next;
    }
    let mut out: Vec<V> = at.iter().map(|p| up(*p)).collect();
    for _ in 0..8 {
        out = (0..n).map(|i| unit(around(&out, i))).collect();
    }
    (at, out)
}

/// Cut a line into dashes of length `on` with gaps of `off`.
fn dashes(line: &[P2], on: f64, off: f64) -> Vec<Vec<P2>> {
    let (mut out, mut now, mut left, mut drawing) = (vec![], vec![line[0]], on, true);
    for w in line.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        loop {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l <= left {
                left -= l;
                if drawing {
                    now.push(b);
                }
                break;
            }
            a = [a[0] + (b[0] - a[0]) * left / l, a[1] + (b[1] - a[1]) * left / l];
            if drawing {
                now.push(a);
                out.push(std::mem::take(&mut now));
            } else {
                now = vec![a];
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
    }
    if drawing && now.len() > 1 {
        out.push(now);
    }
    out
}

/// A smooth curve through the points (Catmull-Rom).
fn curve<const N: usize>(p: &[[f64; N]], closed: bool) -> Vec<[f64; N]> {
    const STEPS: usize = 10;
    let n = p.len() as isize;
    let get = |i: isize| -> [f64; N] {
        if closed {
            return p[i.rem_euclid(n) as usize];
        }
        if i >= 0 && i < n {
            return p[i as usize];
        }
        // Past the ends, carry on in a straight line.
        let (a, b) = if i < 0 { (p[0], p[1]) } else { (p[n as usize - 1], p[n as usize - 2]) };
        std::array::from_fn(|k| 2.0 * a[k] - b[k])
    };
    let mut out = vec![];
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        out.extend((0..STEPS).map(|s| flow(&a, &b, &c, &d, s as f64 / STEPS as f64)));
    }
    if !closed {
        out.push(p[n as usize - 1]);
    }
    out
}
