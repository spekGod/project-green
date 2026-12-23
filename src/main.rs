use green::{build, export, json::J, measure, problems, render, scene::Problem};
use std::io::Read;

const HELP: &str = r#"green: JSON in, checked 3D model out

  green build [FILE] [-o MODEL]... [--png PICTURE] [--detail draft|normal|fine]
  green measure FILE QUESTION...
  green guide

FILE is the JSON to build; leave it out, or use -, to read standard input.
-o writes .stl or .glb, and can be used more than once.
--png writes one picture with six views, including a cut through the middle.

measure says where there is material, without building anything. Fix some coordinates
and it reports along the one left out. r is the distance from the z axis, a the angle from +x.
  "x=5 y=0"        up along z          "r=8 a=0,90,180"  up along z, at three angles
  "a=0 z=7"        outward from z      "r=8 z=7"         round a circle, in degrees
  "z=7"            a slice             "x=5 y=0 z=2"     one point
  "0,0,5 to 9,0,8" between two points  "a=0 z=2:9:0.5"   a range, from:to:step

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
        Some("guide") => print!("{}", include_str!("../GUIDE.md")),
        Some("version" | "--version") => println!("green {}", env!("CARGO_PKG_VERSION")),
        None | Some("help" | "--help" | "-h") => println!("{HELP}"),
        Some(c) => stop(2, "", &format!("unknown command \"{c}\""), "use build, measure, guide or help"),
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

fn run(args: &[String]) {
    let start = std::time::Instant::now();
    let (mut file, mut out, mut png, mut detail) = (None, vec![], None, None);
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
            "--detail" => match next() {
                d if ["draft", "normal", "fine"].contains(&d.as_str()) => detail = Some(d),
                _ => stop(2, "--detail", "must be draft, normal or fine", ""),
            },
            f if file.is_none() && (f == "-" || !f.starts_with('-')) => file = Some(f.to_string()),
            f => stop(2, f, "unexpected argument", "run: green help"),
        }
    }
    let b = build(&input(file.as_deref().unwrap_or("-")), detail.as_deref()).unwrap_or_else(|e| refuse(e));
    let mut files = vec![];
    let mut save = |path: &str, data: Vec<u8>| {
        if let Err(e) = std::fs::write(path, &data) {
            stop(3, path, &format!("cannot write the file: {e}"), "");
        }
        files.push(J::obj(vec![("path", J::s(path)), ("kb", J::n((data.len() as f64 / 1000.0).ceil()))]));
    };
    for o in &out {
        save(o, if o.ends_with(".stl") { export::stl(&b.mesh) } else { export::glb(&b.mesh, &b.color) });
    }
    if let Some(p) = &png {
        save(p, export::png(render::SIZE.0, render::SIZE.1, &render::sheet(&b.mesh, &b.color, b.lo, b.hi)));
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
