use green::{build, export, json, json::J, open_edges, Built};
use std::f64::consts::PI;

fn make(parts: &str) -> Built {
    build(&format!("{{\"parts\": [{parts}]}}"), None).unwrap_or_else(|e| {
        panic!("{}", e.iter().map(|p| format!("{}: {} ({})", p.path, p.msg, p.hint)).collect::<Vec<_>>().join("\n"))
    })
}

fn get<'a>(b: &'a Built, key: &str) -> &'a J {
    &b.report.iter().find(|r| r.0 == key).unwrap_or_else(|| panic!("no {key} in the report")).1
}

fn volume(b: &Built) -> f64 {
    get(b, "volume_cm3").num().unwrap() * 1000.0
}

fn warnings(b: &Built) -> String {
    b.report.iter().find(|r| r.0 == "warnings").map_or(String::new(), |r| r.1.write())
}

/// Volume within 0.5%, exact size within 0.05 mm, closed mesh, one piece.
fn solid(parts: &str, want: f64, size: [f64; 3]) {
    let b = make(parts);
    let v = volume(&b);
    assert!((v / want - 1.0).abs() < 0.005, "{parts}\nvolume {v}, expected {want}");
    for i in 0..3 {
        let got = b.hi[i] - b.lo[i];
        assert!((got - size[i]).abs() < 0.05, "{parts}\nsize {got} on axis {i}, expected {}", size[i]);
    }
    assert_eq!(open_edges(&b.mesh), 0, "{parts}");
    assert_eq!(get(&b, "pieces").num(), Some(1.0), "{parts}");
}

#[test]
fn round_shapes_match_their_formulas() {
    solid(r#"{"shape":"sphere","r":20}"#, 4.0 / 3.0 * PI * 8000.0, [40.0; 3]);
    solid(r#"{"shape":"cylinder","d":30,"h":40}"#, PI * 225.0 * 40.0, [30.0, 30.0, 40.0]);
    solid(r#"{"shape":"cone","r1":20,"r2":0,"h":30}"#, PI * 400.0 * 10.0, [40.0, 40.0, 30.0]);
    solid(r#"{"shape":"torus","ring":30,"r":8}"#, 2.0 * PI * PI * 30.0 * 64.0, [76.0, 76.0, 16.0]);
    solid(r#"{"shape":"capsule","r":10,"h":50}"#, PI * 100.0 * 30.0 + 4.0 / 3.0 * PI * 1000.0, [20.0, 20.0, 50.0]);
    solid(r#"{"shape":"ellipsoid","size":[40,30,20]}"#, 4.0 / 3.0 * PI * 20.0 * 15.0 * 10.0, [40.0, 30.0, 20.0]);
}

#[test]
fn flat_shapes_match_their_formulas() {
    solid(r#"{"shape":"box","size":[40,30,20]}"#, 24000.0, [40.0, 30.0, 20.0]);
    solid(r#"{"shape":"extrude","h":10,"points":[[0,0],[30,0],[30,10],[10,10],[10,40],[0,40]]}"#, 6000.0, [30.0, 40.0, 10.0]);
    // A hexagon 20 across its flat sides, front flat facing -y.
    solid(r#"{"shape":"prism","sides":6,"flats":20,"h":10}"#, 0.8660254 * 400.0 * 10.0, [23.094, 20.0, 10.0]);
    solid(r#"{"shape":"revolve","points":[[10,0],[20,0],[20,30],[10,30]]}"#, PI * 300.0 * 30.0, [40.0, 40.0, 30.0]);
    solid(r#"{"shape":"tube","r":5,"points":[[0,0,0],[40,0,0]]}"#, PI * 25.0 * 40.0 + 4.0 / 3.0 * PI * 125.0, [50.0, 10.0, 10.0]);
}

#[test]
fn newer_shapes_match_their_formulas() {
    let round = (4.0 - PI) * 36.0;
    solid(r#"{"shape":"box","size":[40,30,8],"corners":6}"#, (1200.0 - round) * 8.0, [40.0, 30.0, 8.0]);
    solid(r#"{"shape":"extrude","h":8,"points":[[0,0,6],[40,0,6],[40,30,6],[0,30,6]]}"#, (1200.0 - round) * 8.0, [40.0, 30.0, 8.0]);
    // Two half circles make a disc.
    solid(
        r#"{"shape":"extrude","h":5,"points":[[-15,0],{"via":[0,-15],"to":[15,0]},{"via":[0,15],"to":[-15,0]}]}"#,
        PI * 225.0 * 5.0,
        [30.0, 30.0, 5.0],
    );
    // A pipe bend: two straight lengths and a quarter turn of radius 20.
    solid(r#"{"shape":"tube","flat":true,"r":5,"points":[[0,0,0],[0,0,40,20],[50,0,40]]}"#, PI * 25.0 * (20.0 + 10.0 * PI + 30.0), [55.0, 10.0, 45.0]);
    solid(r#"{"shape":"wall","thick":4,"h":10,"points":[[0,0],[30,0]]}"#, (120.0 + PI * 4.0) * 10.0, [34.0, 4.0, 10.0]);
    let turn = (2.0 * PI * 12.0f64).hypot(8.0);
    solid(r#"{"shape":"coil","ring":12,"r":2,"pitch":8,"turns":3}"#, PI * 4.0 * turn * 3.0 + 4.0 / 3.0 * PI * 8.0, [28.0, 28.0, 28.0]);
    // A trapezoid ridge: its area at each radius, summed over the ring from 7 to 10 across.
    let ridge = 2.0 * PI * (0..1000).map(|i| (i as f64 + 0.5) / 1000.0).map(|t| (3.5 + 1.5 * t) * (2.4 - 1.8 * t) / 3.0 * 1.5 / 1000.0).sum::<f64>();
    solid(r#"{"shape":"thread","d":10,"core":7,"root":2.4,"tip":0.6,"pitch":3,"h":24}"#, (PI * 12.25 + ridge) * 24.0, [10.0, 10.0, 24.0]);
}

#[test]
fn text_reads_and_measures_right() {
    let b = make(r#"{"shape":"text","text":"TOP 10","size":12,"h":2}"#);
    assert_eq!(get(&b, "pieces").num(), Some(5.0));
    assert!((b.hi[1] - 6.0).abs() < 0.05 && (b.lo[1] + 6.0).abs() < 0.05);
    assert!((b.hi[0] + b.lo[0]).abs() < 0.1);
    // Laid against the front, an L still has its foot at the bottom right, seen from the front.
    let b = make(r#"{"shape":"text","text":"L","size":10,"h":2,"axis":"y"}"#);
    let foot = b.mesh.v.iter().filter(|p| p[2] < -3.0).fold(f64::MIN, |m, p| m.max(p[0]));
    let head = b.mesh.v.iter().filter(|p| p[2] > 3.0).fold(f64::MIN, |m, p| m.max(p[0]));
    assert!(foot > head + 2.0, "foot {foot}, head {head}");
}

#[test]
fn numbers_can_be_sums() {
    let run = |v: &str, s: &str| build(&format!(r#"{{"vars":{v},"parts":[{{"shape":"box","size":[{s},10,10]}}]}}"#), Some("draft"));
    for (v, s, want) in [
        (r#"{"a":3,"b":"a * 2 + 1"}"#, r#""b""#, 7.0),
        ("{}", r#""17 / sqrt(4) - -1.5""#, 10.0),
        ("{}", r#""2 ^ 3 ** 1 * (1 + 1)""#, 16.0),
        ("{}", r#""20 * sin(30) + max(1, 2, pi) - pi""#, 10.0),
    ] {
        let b = run(v, s).ok().unwrap_or_else(|| panic!("{s} failed"));
        assert!((b.hi[0] - b.lo[0] - want).abs() < 0.01, "{s} gave {}", b.hi[0] - b.lo[0]);
    }
    let cases = [("{}", r#""widht""#, "size[0]"), ("{}", r#""3 +""#, "size[0]"), ("{}", r#""1 / 0""#, "size[0]"), (r#"{"sin":3}"#, "5", "vars.sin"), (r#"{"a":"b","b":1}"#, "5", "vars.a")];
    for (v, s, path) in cases {
        let e = run(v, s).err().unwrap_or_else(|| panic!("accepted {v} {s}"));
        assert!(e.iter().any(|p| p.path.ends_with(path)), "{v} {s}: {:?}", e.iter().map(|p| (&p.path, &p.msg)).collect::<Vec<_>>());
    }
}

#[test]
fn rings_can_climb() {
    // A pattern must equal the same copies written out one by one.
    let by_hand = |n: usize, turn: f64, rise: f64, axis: usize| {
        let part = |i: usize| {
            let mut spin = [0.0; 3];
            spin[axis] = turn * i as f64;
            let mut up = [0.0; 3];
            up[axis] = rise * i as f64;
            format!(r#"{{"at":{up:?},"rotate":{spin:?},"parts":[{{"shape":"box","size":[20,6,5],"at":[14,3,2]}}]}}"#)
        };
        make(&(0..n).map(part).collect::<Vec<_>>().join(","))
    };
    for (n, turn, rise, axis) in [(12, 30.0, 5.0, 2), (18, 40.0, 4.0, 2), (7, -25.0, -6.0, 2), (6, 50.0, 4.0, 0), (5, 35.0, 0.0, 1)] {
        let name = ["x", "y", "z"][axis];
        let a = make(&format!(r#"{{"parts":[{{"shape":"box","size":[20,6,5],"at":[14,3,2]}}],"repeat":{{"ring":{n},"turn":{turn},"rise":{rise},"axis":"{name}"}}}}"#));
        let b = by_hand(n, turn, rise, axis);
        assert!((volume(&a) / volume(&b) - 1.0).abs() < 1e-3, "{n} {turn} {rise} {name}: {} and {}", volume(&a), volume(&b));
        for i in 0..3 {
            assert!((a.lo[i] - b.lo[i]).abs() < 0.02 && (a.hi[i] - b.hi[i]).abs() < 0.02, "{n} {turn} {rise} {name}: {:?} {:?} and {:?} {:?}", a.lo, a.hi, b.lo, b.hi);
        }
    }
    // Placed as a whole: the lowest copy stands on the ground.
    let b = make(r#"{"shape":"box","size":[20,8,5],"at":[10,0,0],"on":"ground","repeat":{"ring":4,"turn":30,"rise":5}}"#);
    assert!(b.lo[2].abs() < 0.01 && (b.hi[2] - 20.0).abs() < 0.01, "{:?} {:?}", b.lo, b.hi);
}

#[test]
fn the_thinnest_wall_is_found_through_a_join() {
    for (a, b) in [(0.4, 0.4), (0.4, 0.3), (0.5, 1.0)] {
        let model = make(&format!(r#"{{"id":"a","shape":"box","size":[20,20,{a}]}},{{"shape":"box","size":[20,20,{b}],"on":"a"}}"#));
        let got = get(&model, "thinnest").get("mm").unwrap().num().unwrap();
        assert!((got - a - b).abs() < 0.011, "{a} on {b} gave {got}");
    }
}

#[test]
fn boxes_need_few_triangles() {
    assert!(make(r#"{"shape":"box","size":[100,80,60]}"#).mesh.f.len() < 100);
}

#[test]
fn rounding_keeps_the_size() {
    let r = 5.0f64;
    let edges = (4.0 - PI) * r * r / 4.0 * (30.0 + 20.0 + 10.0) * 4.0;
    let corners = (8.0 - 4.0 / 3.0 * PI) * r.powi(3);
    solid(r#"{"shape":"box","size":[40,30,20],"round":5}"#, 24000.0 - edges - corners, [40.0, 30.0, 20.0]);
    solid(r#"{"shape":"prism","sides":4,"flats":30,"h":10,"round":0.01}"#, 9000.0, [30.0, 30.0, 10.0]);
}

#[test]
fn cut_keep_and_hollow() {
    let hole = PI * 25.0 * 20.0;
    solid(r#"{"shape":"box","size":[40,30,20]},{"op":"cut","shape":"cylinder","r":5,"h":"through"}"#, 24000.0 - hole, [40.0, 30.0, 20.0]);
    solid(r#"{"shape":"box","size":[40,30,20]},{"op":"keep","shape":"box","size":[20,60,60]}"#, 12000.0, [20.0, 30.0, 20.0]);
    let open = 24000.0 - 36.0 * 26.0 * 18.0;
    solid(r#"{"shape":"box","size":[40,30,20],"hollow":2,"open":"top"}"#, open, [40.0, 30.0, 20.0]);
    let b = make(r#"{"shape":"box","size":[40,30,20],"hollow":2}"#);
    assert_eq!(get(&b, "sealed_cavities").num(), Some(1.0));
}

#[test]
fn placing_puts_parts_where_asked() {
    // Stacks: heights add up, and a base on the ground starts at zero.
    solid(
        r#"{"id":"a","shape":"box","size":[20,20,10],"on":"ground"},{"id":"b","shape":"box","size":[10,10,15],"on":"a"}"#,
        5500.0,
        [20.0, 20.0, 25.0],
    );
    let b = make(r#"{"id":"a","shape":"box","size":[20,20,10],"on":"ground"}"#);
    assert!(b.lo[2].abs() < 0.01);
    // Side by side, and hanging below.
    solid(r#"{"id":"a","shape":"box","size":[20,20,10]},{"shape":"box","size":[8,6,4],"on":"a.right"}"#, 4192.0, [28.0, 20.0, 10.0]);
    solid(r#"{"id":"a","shape":"box","size":[20,20,10]},{"shape":"box","size":[8,6,4],"under":"a"}"#, 4192.0, [20.0, 20.0, 14.0]);
    // A pocket 4 deep in the top.
    solid(r#"{"id":"a","shape":"box","size":[20,20,10]},{"op":"cut","shape":"box","size":[8,6,4],"into":"a"}"#, 4000.0 - 192.0, [20.0, 20.0, 10.0]);
}

#[test]
fn copies_and_turns() {
    let disc = PI * 1600.0 * 5.0;
    let holes = 6.0 * PI * 16.0 * 5.0;
    solid(
        r#"{"shape":"cylinder","r":40,"h":5},{"op":"cut","shape":"cylinder","r":4,"h":"through","repeat":{"ring":6,"r":28}}"#,
        disc - holes,
        [80.0, 80.0, 5.0],
    );
    solid(
        r#"{"shape":"box","size":[60,40,5]},{"op":"cut","shape":"box","size":[4,4,20],"at":[20,10,0],"mirror":"xy"}"#,
        12000.0 - 4.0 * 80.0,
        [60.0, 40.0, 5.0],
    );
    solid(
        r#"{"shape":"box","size":[60,40,5]},{"op":"cut","shape":"box","size":[4,4,20],"repeat":{"grid":[3,2],"step":[15,12]}}"#,
        12000.0 - 6.0 * 80.0,
        [60.0, 40.0, 5.0],
    );
    solid(r#"{"shape":"cylinder","r":5,"h":40,"axis":"x"}"#, PI * 25.0 * 40.0, [40.0, 10.0, 10.0]);
    let s = 0.5f64.sqrt();
    solid(r#"{"shape":"box","size":[40,10,10],"rotate":[0,0,45]}"#, 4000.0, [50.0 * s, 50.0 * s, 10.0]);
}

#[test]
fn groups_limit_cuts() {
    // The hole goes through the group's own plate but not through the block below it.
    solid(
        r#"{"id":"base","shape":"box","size":[40,40,10]},
           {"id":"top","on":"base","parts":[{"shape":"box","size":[40,40,5]},{"op":"cut","shape":"cylinder","r":10,"h":"through"}]}"#,
        24000.0 - PI * 100.0 * 5.0,
        [40.0, 40.0, 15.0],
    );
}

#[test]
fn blends_match_a_fillet() {
    // A round post on a plate. A true fillet of radius 4 adds a known ring of material.
    let plain = 100.0 * 100.0 * 10.0 + PI * 100.0 * 30.0;
    let r = 4.0f64;
    let ring = (1.0 - PI / 4.0) * r * r * 2.0 * PI * (10.0 + 0.2234 * r);
    let b = make(r#"{"id":"p","shape":"box","size":[100,100,10]},{"shape":"cylinder","r":10,"h":31,"on":"p","gap":-1,"blend":4}"#);
    let added = volume(&b) - plain;
    assert!((added / ring - 1.0).abs() < 0.2, "fillet adds {added}, expected about {ring}");
}

#[test]
fn mistakes_are_reported() {
    let b = make(r#"{"id":"a","shape":"box","size":[20,20,10]},{"id":"b","shape":"sphere","r":5,"at":[30,0,0]}"#);
    assert_eq!(get(&b, "pieces").num(), Some(2.0));
    let loose = get(&b, "separate_pieces").arr().unwrap();
    assert_eq!(loose[1].get("parts").unwrap().write(), r#"["b"]"#);
    let gap = loose[1].get("about_mm_from_largest").unwrap().num().unwrap();
    assert!((gap - 15.0).abs() < 0.5, "gap {gap}");

    let b = make(r#"{"shape":"box","size":[20,20,10]},{"id":"hole","op":"cut","shape":"sphere","r":3,"at":[0,0,30]}"#);
    assert!(warnings(&b).contains("hole\\\" removes nothing"), "{}", warnings(&b));
    let b = make(r#"{"shape":"box","size":[20,20,10]},{"id":"lost","shape":"sphere","r":3}"#);
    assert!(warnings(&b).contains("lost\\\" cannot be seen"), "{}", warnings(&b));
    let b = make(r#"{"id":"g","parts":[{"shape":"box","size":[20,20,10]},{"id":"hole","op":"cut","shape":"sphere","r":3,"at":[0,0,30]}],"at":[50,0,0]}"#);
    assert!(warnings(&b).contains("g.hole"), "{}", warnings(&b));
}

#[test]
fn checks_pass_and_fail() {
    let run = |c: &str| build(&format!(r#"{{"parts":[{{"shape":"box","size":[40,30,3]}}],"check":{c}}}"#), None).ok().unwrap().passed;
    assert!(run(r#"{"pieces":1,"size":[40,30,3],"max_size":[50,50,50],"min_size":[10,10,3],"volume_cm3":[3.5,3.7],"min_wall":3}"#));
    assert!(!run(r#"{"min_wall":4}"#));
    assert!(!run(r#"{"pieces":2}"#));
    assert!(!run(r#"{"max_size":[39,50,50]}"#));
}

#[test]
fn errors_say_where_and_how_to_fix() {
    let cases = [
        (r#"{"parts":[{"shape":"cube","size":[1,2,3]}]}"#, "parts[0].shape", "\"box\""),
        (r#"{"parts":[{"shape":"cylinder","radius":5,"h":3,"r":5}]}"#, "parts[0].radius", ""),
        (r#"{"parts":[{"shape":"box","size":[1,2,3],"colour":"red"}]}"#, "parts[0].colour", "\"color\""),
        (r#"{"parts":[{"id":"seat","shape":"sphere","r":5},{"shape":"sphere","r":5,"on":"seet"}]}"#, "parts[1].on", "\"seat\""),
        (r#"{"parts":[{"shape":"sphere","r":-5}]}"#, "parts[0].r", ""),
        (r#"{"parts":[{"op":"cut","shape":"sphere","r":5}]}"#, "parts[0].op", ""),
        (r#"{"parts":[{"shape":"box","size":[10,10,4],"round":3}]}"#, "parts[0].round", ""),
        (r#"{"parts":[{"shape":"box","size":[10,10,4],"hollow":2}]}"#, "parts[0].hollow", ""),
        (r#"{"parts":[{"shape":"extrude","h":5,"points":[[0,0],[10,10],[10,0],[0,10]]}]}"#, "parts[0].points", ""),
        (r#"{"parts":[{"shape":"extrude","h":5,"points":[[0,0,8],[10,0,8],[10,10]]}]}"#, "parts[0].points[0]", ""),
        (r#"{"parts":[{"shape":"wall","thick":2,"h":5,"points":[[0,0],{"via":[5,0],"to":[10,0]}]}]}"#, "parts[0].points[1]", ""),
        (r#"{"parts":[{"shape":"tube","r":2,"points":[[0,0,0],[0,0]]}]}"#, "parts[0].points[1]", "bend radius"),
        (r#"{"parts":[{"shape":"text","text":"a€","size":9,"h":1}]}"#, "parts[0].text", "A-Z"),
        (r#"{"parts":[{"shape":"thread","d":4,"pitch":8,"h":10}]}"#, "parts[0]", "pitch"),
        (r#"{"parts":[{"shape":"sphere","r":5,"repeat":{"ring":6,"r":30,"step":30}}]}"#, "parts[0].repeat.step", "\"turn\""),
        (r#"{"parts":[{"shape":"sphere","r":5,"repeat":{"ring":6,"arc":90,"turn":30}}]}"#, "parts[0].repeat.turn", "between copies"),
        (r#"{"parts":[{"shape":"sphere","r":5,"repeat":{"grid":[3],"step":[9],"rise":3}}]}"#, "parts[0].repeat.rise", "third count"),
        (r#"{"parts":[{"shape":"spring","r":4}]}"#, "parts[0].shape", "\"coil\""),
        (r#"{"parts":[{"shape":"sphere","r":5}],"check":{"peices":1}}"#, "check.peices", "\"pieces\""),
        (r#"{"parts":[{"shape":"sphere","r":5},{"op":"cut","shape":"sphere","r":9}]}"#, "parts", ""),
        (r#"{"parts":[{"shape":"sphere","r":5},]}"#, "", ""),
        ("[]", "", ""),
        ("", "", ""),
    ];
    for (input, path, hint) in cases {
        let e = build(input, None).err().unwrap_or_else(|| panic!("accepted: {input}"));
        assert!(e.iter().any(|p| p.path == path && p.hint.contains(hint)), "{input}\ngot {:?}", e.iter().map(|p| (&p.path, &p.msg, &p.hint)).collect::<Vec<_>>());
    }
    // All mistakes come back together.
    let e = build(r#"{"parts":[{"shape":"sphere"},{"shape":"box"},{"shape":"blob"}]}"#, None).err().unwrap();
    assert_eq!(e.len(), 3);
}

#[test]
fn exports_are_well_formed() {
    let b = make(r#"{"shape":"box","size":[20,20,10],"color":"red"},{"shape":"sphere","r":7,"at":[0,0,6],"color":"blue"}"#);
    let stl = export::stl(&b.mesh);
    assert_eq!(stl.len(), 84 + 50 * b.mesh.f.len());
    let glb = export::glb(&b.mesh, &b.tint);
    let word = |i: usize| u32::from_le_bytes(glb[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!(&glb[..4], b"glTF");
    assert_eq!(word(8), glb.len());
    let doc = json::parse(std::str::from_utf8(&glb[20..20 + word(12)]).unwrap()).unwrap();
    let bytes = doc.get("buffers").unwrap().arr().unwrap()[0].get("byteLength").unwrap().num().unwrap();
    assert_eq!(bytes as usize, word(20 + word(12)));
    // Viewers reject files whose stated bounds differ from the points themselves.
    let bin = 28 + word(12);
    let place = &doc.get("accessors").unwrap().arr().unwrap()[0];
    let count = place.get("count").unwrap().num().unwrap() as usize;
    for k in 0..3 {
        let xs = (0..count).map(|i| f32::from_le_bytes(glb[bin + i * 12 + k * 4..][..4].try_into().unwrap()));
        let lo = xs.fold(f32::MAX, f32::min);
        assert_eq!(place.get("min").unwrap().arr().unwrap()[k].num().unwrap() as f32, lo);
    }
    assert_eq!(b.color.iter().collect::<std::collections::BTreeSet<_>>().len(), 2);
}

#[test]
fn every_example_builds_and_passes() {
    for f in std::fs::read_dir("examples").unwrap() {
        let p = f.unwrap().path();
        let b = build(&std::fs::read_to_string(&p).unwrap(), Some("draft")).ok().unwrap_or_else(|| panic!("{p:?} did not build"));
        assert_eq!(open_edges(&b.mesh), 0, "{p:?}");
        let flat = b.mesh.f.iter().filter(|f| {
            let [x, y, z] = f.map(|i| b.mesh.v[i as usize].map(|x| x as f32));
            x == y || y == z || z == x
        });
        assert_eq!(flat.count(), 0, "{p:?} has triangles without width");
        assert!(b.passed, "{p:?}: {}", J::obj(b.report).write());
    }
}
