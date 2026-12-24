use green::{build, json::J, measure, mesh::Mesh};

fn ask(model: &str, questions: &[&str]) -> Vec<J> {
    let q: Vec<String> = questions.iter().map(|s| s.to_string()).collect();
    let found = measure(model, &q).unwrap_or_else(|e| panic!("{}", e.iter().map(|p| format!("{}: {}", p.path, p.msg)).collect::<Vec<_>>().join("\n")));
    found.arr().unwrap().to_vec()
}

fn spans(j: &J) -> Vec<[f64; 2]> {
    j.get("solid").unwrap().arr().unwrap().iter().map(|s| [0, 1].map(|i| s.arr().unwrap()[i].num().unwrap())).collect()
}

fn same(model: &str, question: &str, want: &[[f64; 2]]) {
    let got = spans(&ask(model, &[question])[0]);
    let ok = got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (0..2).all(|i| (g[i] - w[i]).abs() < 1e-3));
    assert!(ok, "{question}\ngot {got:?}\nexpected {want:?}");
}

const BLOCK: &str = r#"{"vars":{"wide":40},"parts":[
    {"id":"block","shape":"box","size":["wide",30,10],"on":"ground"},
    {"op":"cut","shape":"cylinder","d":8,"h":"through","at":[10,5,0]},
    {"id":"post","shape":"cylinder","d":6,"h":20,"at":[-10,0,20]}]}"#;

#[test]
fn lines_find_every_edge() {
    same(BLOCK, "y=5 z=3", &[[-20.0, 6.0], [14.0, 20.0]]);
    same(BLOCK, "x=10 y=5", &[]);
    // The post stands on the block: touching parts are one stretch.
    same(BLOCK, "x=-10 y=0", &[[0.0, 30.0]]);
    same(BLOCK, "a=0 z=3", &[[0.0, 20.0]]);
    same(BLOCK, "a=180 z=20", &[[7.0, 13.0]]);
    same(BLOCK, "-30,5,3 to 30,5,3", &[[10.0, 36.0], [44.0, 50.0]]);
    // Down a slope of 45 degrees, distances are along the line.
    let s = 2f64.sqrt();
    same(BLOCK, "0,-10,15 to 0,10,-5", &[[5.0 * s, 15.0 * s]]);
    // Names from vars, sums, and commas inside brackets.
    same(BLOCK, "y = max(5, 2), z=wide / 10", &[[-20.0, 6.0], [14.0, 20.0]]);
}

#[test]
fn circles_join_across_the_start() {
    let holes = r#"{"parts":[{"shape":"cylinder","d":40,"h":5},{"op":"cut","shape":"box","size":[4,60,9]}]}"#;
    let gap = (2.0f64 / 15.0).asin().to_degrees();
    same(holes, "r=15 z=0", &[[90.0 + gap, 270.0 - gap], [270.0 + gap, 450.0 - gap]]);
    same(r#"{"parts":[{"shape":"cylinder","d":40,"h":5}]}"#, "r=15 z=0", &[[0.0, 360.0]]);
}

#[test]
fn a_thread_measures_as_drawn() {
    // Ridge 2.4 wide at the core (r 3.5) and 0.6 at the outside (r 5), rising 3 per turn, first ridge at z = -12 at +x.
    let t = r#"{"parts":[{"shape":"thread","d":10,"core":7,"root":2.4,"tip":0.6,"pitch":3,"h":24}]}"#;
    same(t, "a=0 z=0", &[[0.0, 5.0]]);
    same(t, "a=0 z=1.5", &[[0.0, 3.5]]);
    same(t, "a=180 z=1.5", &[[0.0, 5.0]]);
    // Half way out the ridge is 1.5 wide, and a quarter turn lifts it by 0.75.
    for (a, lift) in [(0, 0.0), (90, 0.75), (180, 1.5), (270, 2.25)] {
        let got = spans(&ask(t, &[&format!("r=4.25 a={a}")])[0]);
        assert!(got.iter().any(|s| (s[0] - lift + 0.75).abs() < 1e-3 && (s[1] - lift - 0.75).abs() < 1e-3), "{a}: {got:?}");
    }
}

#[test]
fn slices_list_areas_and_gaps() {
    let s = &ask(BLOCK, &["z=5"])[0];
    let near = |j: &J, key: &str, want: &[f64], room: f64| {
        let got = j.get(key).unwrap();
        let got = got.arr().map_or_else(|| vec![got.num().unwrap()], |a| a.iter().map(|x| x.num().unwrap()).collect::<Vec<_>>());
        assert!(got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() <= room), "{key}: got {got:?}, expected {want:?}");
    };
    let hole = std::f64::consts::PI * 16.0;
    near(s, "area_mm2", &[1200.0 - hole], 1.0);
    let (solid, gaps) = (s.get("solid").unwrap().arr().unwrap(), s.get("gaps").unwrap().arr().unwrap());
    assert_eq!((solid.len(), gaps.len()), (1, 1));
    near(&solid[0], "size", &[40.0, 30.0], 0.011);
    near(&gaps[0], "size", &[8.0, 8.0], 0.011);
    near(&gaps[0], "center", &[10.0, 5.0], 0.011);
    near(&gaps[0], "area_mm2", &[hole], 0.1);
    // Across x and z, then y and z.
    let s = ask(BLOCK, &["y=0", "x=-10"]);
    near(&s[0].get("solid").unwrap().arr().unwrap()[0], "size", &[40.0, 30.0], 0.011);
    near(&s[1].get("solid").unwrap().arr().unwrap()[0], "size", &[30.0, 30.0], 0.011);
    near(&s[1], "area_mm2", &[300.0 + 120.0], 1.0);
}

#[test]
fn points_ranges_and_surfaces() {
    let p = ask(BLOCK, &["x=0 y=0 z=5", "x=10 y=5 z=5", "r=10 a=180 z=25", "a=0,90 z=1:3:0.5"]);
    assert_eq!(p.len(), 3 + 10);
    let solid = |i: usize| p[i].get("solid").unwrap().write();
    assert_eq!([solid(0), solid(1), solid(2)], ["true", "false", "true"]);
    for q in ["z=0", "y=3 z=10", "x=0 y=0 z=10"] {
        assert!(ask(BLOCK, &[q])[0].get("note").is_some(), "{q} should say it lies on a surface");
    }
    assert!(ask(BLOCK, &["y=3 z=9.99"])[0].get("note").is_none());
}

/// Where parts touch, the inside of the model must not look like a surface.
#[test]
fn joins_between_parts_are_solid() {
    // Side by side, stacked, and side by side again with the join facing an odd way.
    let pair = |turn: &str| format!(r#"{{"parts":[{{"shape":"group","rotate":{turn},"parts":[{{"shape":"box","size":[10,10,10]}},{{"shape":"box","size":[10,10,10],"at":[10,0,0]}}]}}]}}"#);
    let flat = pair("[0,0,0]");
    same(&flat, "x=5 y=0", &[[-5.0, 5.0]]);
    same(&flat, "y=0 z=0", &[[-5.0, 15.0]]);
    let p = ask(&flat, &["x=5 y=0 z=0", "x=5", "x=5 y=5 z=0", "x=15 y=0 z=0", "x=5 y=5"]);
    assert_eq!(p[0].write(), r#"{"at":{"x":5,"y":0,"z":0},"solid":true}"#);
    assert!((p[1].get("area_mm2").unwrap().num().unwrap() - 100.0).abs() < 0.01 && p[1].get("note").is_none());
    // The rim of the join, and real faces, are still surfaces.
    for j in &p[2..] {
        assert!(j.get("note").is_some(), "{}", j.write());
    }
    let turned = pair("[20,35,50]");
    let to = |x: f64, y: f64| {
        let turn = |a: usize, d: f64| green::math::Xf::turn(a, d);
        turn(2, 50.0).rot(turn(1, 35.0).rot(turn(0, 20.0).rot([x, y, 0.0])))
    };
    let (a, b) = (to(5.0, -8.0), to(5.0, 8.0));
    same(&turned, &format!("{},{},{} to {},{},{}", a[0], a[1], a[2], b[0], b[1], b[2]), &[[3.0, 13.0]]);
    // A gap, however small, is not a join.
    same(r#"{"parts":[{"shape":"box","size":[10,10,10]},{"shape":"box","size":[10,10,10],"at":[10.01,0,0]}]}"#, "y=0 z=0", &[[-5.0, 5.0], [5.01, 15.01]]);
}

#[test]
fn slice_areas_are_right_on_long_thin_shapes() {
    for (w, d) in [(300.0, 10.0), (300.0, 1.7), (7.0, 90.0)] {
        let got = ask(&format!(r#"{{"parts":[{{"shape":"box","size":[{w},{d},4]}}]}}"#), &["z=0"])[0].get("area_mm2").unwrap().num().unwrap();
        assert!((got / (w * d) - 1.0).abs() < 1e-3, "{w} x {d} gave {got}");
    }
}

#[test]
fn unclear_questions_are_explained() {
    for (q, word) in [
        ("5", "\"=\""),
        ("q=5 z=1", "unknown coordinate"),
        ("x=5 r=2", "not both"),
        ("a=20", "one more"),
        ("x=5 x=6", "twice"),
        ("x=wdie y=0", "wdie"),
        ("x= y=0", "work out"),
        ("x=1:2 y=0", "range"),
        ("x=1:2:0 y=0", "range"),
        ("x=0:1999:1 y=0,1", "more than"),
        ("r=-1 z=0", "more than 0"),
        ("0,0 to 1,2,3", "three numbers"),
        ("1,2,3 to 1,2,3", "the same"),
        ("", "nothing"),
    ] {
        let e = measure(BLOCK, &[q.to_string()]).err().unwrap_or_else(|| panic!("accepted {q}"));
        assert!(e[0].msg.contains(word), "{q}: {}", e[0].msg);
    }
}

/// Heights where a vertical line crosses the triangles.
fn crossings(m: &Mesh, x: f64, y: f64) -> Vec<f64> {
    let mut out = vec![];
    for f in &m.f {
        let [a, b, c] = f.map(|i| m.v[i as usize]);
        let side = |p: [f64; 3], q: [f64; 3]| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let (u, v, w) = (side(b, c), side(c, a), side(a, b));
        if (u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0) {
            out.push((u * a[2] + v * b[2] + w * c[2]) / (u + v + w));
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// What is measured must also be true of the finished triangles.
#[test]
fn measurements_agree_with_the_built_model() {
    let mut tried = 0;
    for file in std::fs::read_dir("examples").unwrap().chain(std::fs::read_dir("bench/hard/plain").unwrap()) {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let b = build(&text, None).ok().unwrap();
        let grid = b.report.iter().find(|r| r.0 == "grid_mm").unwrap().1.arr().unwrap()[0].num().unwrap();
        let mut seed = 7u64;
        let mut chance = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let places: Vec<[f64; 2]> = (0..150).map(|_| [0, 1].map(|i| b.lo[i] + chance() * (b.hi[i] - b.lo[i]))).collect();
        let questions: Vec<String> = places.iter().map(|p| format!("x={} y={}", p[0], p[1])).collect();
        let found = ask(&text, &questions.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        for (p, j) in places.iter().zip(&found) {
            let hits = crossings(&b.mesh, p[0], p[1]);
            let inside = |z: f64| hits.iter().filter(|h| **h < z).count() % 2 == 1;
            let s = spans(j);
            // The middle of each stretch, and of each space between two, away from the edges.
            let gaps = s.windows(2).map(|w| ([w[0][1], w[1][0]], false));
            for (r, want) in s.iter().map(|r| (*r, true)).chain(gaps) {
                if r[1] - r[0] > grid * 2.0 {
                    tried += 1;
                    assert_eq!(inside((r[0] + r[1]) / 2.0), want, "{path:?} at {p:?}, between {r:?}; triangles at {hits:?}");
                }
            }
        }
    }
    assert!(tried > 1000, "only {tried} stretches compared");
}
