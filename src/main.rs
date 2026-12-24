use green::{build, compare, export, json::J, measure, picture, problems, render, scene::Problem};
use std::io::Read;

mod mcp;

const HELP: &str = r#"green: JSON in, checked 3D model out

  green build [FILE] [-o MODEL]... [--png PICTURE] [--detail draft|normal|fine]
  green measure FILE QUESTION...
  green compare FILE PICTURE [--view VIEW [--crop L,T,R,B]]... [--rows N] [--png PICTURE]
  green mcp
  green guide

FILE is the JSON to build; leave it out, or use -, to read standard input.
-o writes .stl or .glb, and can be used more than once.
--png writes one picture with six views, including a cut through the middle.
--view draws the picture from there instead, and can be used more than once: front, back,
left, right, top, bottom, above, below, cut, or "30,15" for degrees turned and raised.
Look closer with "front on ID" or "front at x,y,z size 40". --size sets the height in pixels.

compare builds the model and measures it against a PNG picture with a plain background. It
reports where each is at every height, in the model's mm. --crop picks one subject, in pixels.
With several subjects in one picture, give a --view and --crop for each.

measure says where there is material, without building anything. Fix some coordinates
and it reports along the one left out. r is the distance from the z axis, a the angle from +x.
  "x=5 y=0"        up along z          "r=8 a=0,90,180"  up along z, at three angles
  "a=0 z=7"        outward from z      "r=8 z=7"         round a circle, in degrees
  "z=7"            a slice             "x=5 y=0 z=2"     one point
  "0,0,5 to 9,0,8" between two points  "a=0 z=2:9:0.5"   a range, from:to:step

mcp serves build and edit to agents over the Model Context Protocol, on standard input and
output. Each reply carries the report and a picture.

The report is printed as JSON. Sizes are in mm and z points up.

Exit codes: 0 built and every check passed, 1 built but a check failed,
2 the input or command is wrong, 3 a file could not be read or written."#;

fn stop(code: i32, path: &str, msg: &str, hint: &str) -> ! {
    let mut e = vec![("path", J::s(path)), ("message", J::s(msg))];
    if !hint.is_empty() {
        e.push(("hint", J::s(hint)));
    }
    println!("{}", J::obj(vec![("ok", J::Bool(false)), ("errors", J::Arr(vec![J::obj(e)]))]).write());
    std::process::exit(code)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("build") => run(&args[1..]),
        Some("measure") => ask(&args[1..]),
        Some("compare") => against(&args[1..]),
        Some("mcp") => mcp::serve(),
        Some("guide") => print!("{}", include_str!("../GUIDE.md")),
        Some("version" | "--version") => println!("green {}", env!("CARGO_PKG_VERSION")),
        None | Some("help" | "--help" | "-h") => println!("{HELP}"),
        Some(c) => stop(2, "", &format!("unknown command \"{c}\""), "use build, measure, compare, mcp, guide or help"),
    }
}

fn refuse(e: Vec<Problem>) -> ! {
    println!("{}", J::obj(vec![("ok", J::Bool(false)), ("errors", problems(e))]).write());
    std::process::exit(2)
}

fn input(file: &str) -> String {
    let text = if file == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map(|_| s)
    } else {
        std::fs::read_to_string(file)
    };
    text.unwrap_or_else(|e| stop(3, file, &format!("cannot read the input: {e}"), ""))
}

fn ask(args: &[String]) {
    let start = std::time::Instant::now();
    let usage = "green measure model.json \"r=8 a=0,90\" \"z=7\"; use - as the file to read standard input";
    let (file, questions) = match args {
        [f, q @ ..] if !q.is_empty() && !f.contains('=') => (f, q),
        _ => stop(2, "", "measure needs a JSON file and at least one question", usage),
    };
    if file.ends_with(".stl") || file.ends_with(".glb") {
        stop(2, file, "measure reads the JSON, not the finished model", usage);
    }
    let found = measure(&input(file), questions).unwrap_or_else(|e| refuse(e));
    println!("{}", J::obj(vec![("ok", J::Bool(true)), ("measured", found), ("ms", J::n(start.elapsed().as_millis() as f64))]).write());
}

fn write(path: &str, data: &[u8]) -> J {
    if let Err(e) = std::fs::write(path, data) {
        stop(3, path, &format!("cannot write the file: {e}"), "");
    }
    J::obj(vec![("path", J::s(path)), ("kb", J::n((data.len() as f64 / 1000.0).ceil()))])
}

fn level(d: String) -> Option<String> {
    if !["draft", "normal", "fine"].contains(&d.as_str()) {
        stop(2, "--detail", "must be draft, normal or fine", "");
    }
    Some(d)
}

fn against(args: &[String]) {
    let start = std::time::Instant::now();
    let (mut files, mut views, mut rows, mut png, mut detail) = (vec![], vec![], 20, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut next = || it.next().cloned().unwrap_or_else(|| stop(2, a, "needs a value after it", ""));
        match a.as_str() {
            "--view" => views.push((next(), None)),
            "--png" => png = Some(next()),
            "--detail" => detail = level(next()),
            "--rows" => rows = next().parse().ok().filter(|n| (1..=200).contains(n)).unwrap_or_else(|| stop(2, a, "must be a whole number from 1 to 200", "")),
            "--crop" => {
                let c: Option<Vec<usize>> = next().split(',').map(|x| x.trim().parse().ok()).collect();
                let Some(c) = c.and_then(|c| <[usize; 4]>::try_from(c).ok()) else {
                    stop(2, a, "must be left,top,right,bottom in pixels", "for example --crop 120,0,480,900")
                };
                if views.is_empty() {
                    views.push(("front".into(), None));
                }
                views.last_mut().unwrap().1 = Some(c);
            }
            f if files.len() < 2 && (f == "-" || !f.starts_with('-')) => files.push(f),
            f => stop(2, f, "unexpected argument", "run: green help"),
        }
    }
    let [file, seen] = files[..] else { stop(2, "", "compare needs a JSON file and a PNG picture", "green compare model.json photo.png --view front") };
    let data = std::fs::read(seen).unwrap_or_else(|e| stop(3, seen, &format!("cannot read the picture: {e}"), ""));
    let (image, solid) = picture::read(&data).unwrap_or_else(|e| stop(2, seen, &e, ""));
    let b = build(&input(file), detail.as_deref()).unwrap_or_else(|e| refuse(e));
    if views.is_empty() {
        views.push(("front".into(), None));
    }
    let scene = render::Scene::new(&b.mesh, &b.tint, b.lo, b.hi);
    let (mut found, mut drawn) = (vec![], vec![]);
    for (name, crop) in views {
        let view = render::View::read(&name, &b.places).unwrap_or_else(|e| stop(2, "--view", &e, render::HINT));
        if view.spot.is_some() {
            stop(2, "--view", "compare looks at the whole model", "leave out \"on\" and \"at\"");
        }
        let (f, d) = compare::compare(&scene, &image, &solid, &compare::Ask { to: view.to, crop, rows }).unwrap_or_else(|e| stop(2, seen, &e, ""));
        found.push(J::obj([vec![("view", J::s(&name))], f].concat()));
        drawn.push(d);
    }
    let mut report = vec![("ok", J::Bool(true)), ("views", J::Arr(found))];
    if let Some(p) = png {
        let mut all = render::Image::new(drawn.iter().map(|d| d.w).max().unwrap(), drawn.iter().map(|d| d.h).sum());
        let mut y = 0;
        for d in &drawn {
            all.put(d, 0, y);
            y += d.h;
        }
        report.push(("files", J::Arr(vec![write(&p, &export::png(all.w, all.h, &all.rgb))])));
    }
    report.push(("ms", J::n(start.elapsed().as_millis() as f64)));
    println!("{}", J::obj(report).write());
}

fn run(args: &[String]) {
    let start = std::time::Instant::now();
    let (mut file, mut out, mut png, mut detail, mut views, mut size) = (None, vec![], None, None, vec![], None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut next = || it.next().cloned().unwrap_or_else(|| stop(2, a, "needs a value after it", ""));
        match a.as_str() {
            "-o" | "--out" => {
                let o = next();
                if !o.ends_with(".stl") && !o.ends_with(".glb") {
                    stop(2, "-o", &format!("cannot write \"{o}\""), "the file name must end in .stl or .glb");
                }
                out.push(o);
            }
            "--png" => png = Some(next()),
            "--view" => views.push(next()),
            "--size" => size = Some(next().parse().ok().filter(|n| (100..=4000).contains(n)).unwrap_or_else(|| stop(2, a, "must be a height from 100 to 4000 pixels", ""))),
            "--detail" => detail = level(next()),
            f if file.is_none() && (f == "-" || !f.starts_with('-')) => file = Some(f.to_string()),
            f => stop(2, f, "unexpected argument", "run: green help"),
        }
    }
    if png.is_none() && (!views.is_empty() || size.is_some()) {
        stop(2, "--view", "--view and --size need --png to say where the picture goes", "");
    }
    let b = build(&input(file.as_deref().unwrap_or("-")), detail.as_deref()).unwrap_or_else(|e| refuse(e));
    let read = |v: &String| render::View::read(v, &b.places).unwrap_or_else(|e| stop(2, "--view", &e, render::HINT));
    let views: Vec<render::View> = views.iter().map(read).collect();
    let mut files = vec![];
    for o in &out {
        files.push(write(o, &if o.ends_with(".stl") { export::stl(&b.mesh) } else { export::glb(&b.mesh, &b.tint) }));
    }
    if let Some(p) = &png {
        let scene = render::Scene::new(&b.mesh, &b.tint, b.lo, b.hi);
        let image = if views.is_empty() { scene.sheet(size.unwrap_or(800) / 2) } else { scene.row(&views, size.unwrap_or(800)) };
        files.push(write(p, &export::png(image.w, image.h, &image.rgb)));
    }
    let mut report = vec![("ok", J::Bool(b.passed))];
    report.extend(b.report);
    if !files.is_empty() {
        report.push(("files", J::Arr(files)));
    }
    report.push(("ms", J::n(start.elapsed().as_millis() as f64)));
    println!("{}", J::obj(report).write());
    std::process::exit(if b.passed { 0 } else { 1 })
}
