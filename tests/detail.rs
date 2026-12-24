//! Shapes and fields for detailed models, and comparing with a picture.

use green::{build, compare, export, json, json::J, open_edges, picture, render, Built};
use std::f64::consts::PI;

fn whole(text: &str) -> Built {
    let b = build(text, None).unwrap_or_else(|e| panic!("{text}\n{}", e.iter().map(|p| format!("{}: {} ({})", p.path, p.msg, p.hint)).collect::<Vec<_>>().join("\n")));
    assert_eq!(open_edges(&b.mesh), 0, "{text}");
    b
}

fn make(parts: &str) -> Built {
    whole(&format!("{{\"parts\": [{parts}]}}"))
}

fn num(b: &Built, key: &str) -> f64 {
    b.report.iter().find(|r| r.0 == key).and_then(|r| r.1.num()).unwrap_or_else(|| panic!("no {key}"))
}

fn volume(b: &Built) -> f64 {
    num(b, "volume_cm3") * 1000.0
}

fn close(got: f64, want: f64, share: f64) {
    assert!((got / want - 1.0).abs() < share, "got {got}, expected {want}");
}

#[test]
fn lofts_match_their_formulas() {
    // An oval column, a cone cut off flat, and level sections that slide sideways.
    let b = make(r#"{"shape":"loft","flat":true,"sections":[[0,0,0,20,10],[0,0,15,20,10],[0,0,30,20,10]]}"#);
    close(volume(&b), PI * 10.0 * 5.0 * 30.0, 0.01);
    let b = make(r#"{"shape":"loft","flat":true,"straight":true,"sections":[[0,0,0,20],[0,0,30,10]]}"#);
    close(volume(&b), PI * 30.0 / 3.0 * (100.0 + 50.0 + 25.0), 0.01);
    let b = make(r#"{"shape":"loft","flat":true,"straight":true,"level":true,"sections":[[0,0,0,20,20],[15,0,30,20,20]]}"#);
    close(volume(&b), PI * 100.0 * 30.0, 0.01);
    assert!((b.hi[2] - 30.0).abs() < 0.05 && b.lo[2].abs() < 0.05, "level ends stay level");
    // Round ends add half a ball each.
    let b = make(r#"{"shape":"loft","sections":[[0,0,0,10],[0,0,30,10]]}"#);
    close(volume(&b), PI * 25.0 * 30.0 + 4.0 / 3.0 * PI * 125.0, 0.01);
}

#[test]
fn scaling_stretches_a_part() {
    let b = make(r#"{"shape":"sphere","r":10,"scale":[2,1,0.5]}"#);
    close(volume(&b), 4.0 / 3.0 * PI * 1000.0, 0.01);
    assert!((b.hi[0] - 20.0).abs() < 0.05 && (b.hi[2] - 5.0).abs() < 0.05);
}

#[test]
fn definitions_can_be_reused() {
    let b = whole(r#"{"define":{"nut":[{"shape":"prism","sides":6,"flats":10,"h":5},{"op":"cut","shape":"cylinder","r":3,"h":"through"}]},
        "parts":[{"use":"nut"},{"use":"nut","at":[30,0,0],"scale":2}]}"#);
    let one = (0.8660254 * 100.0 - PI * 9.0) * 5.0;
    close(volume(&b), one * 9.0, 0.01);
    assert_eq!(num(&b, "pieces"), 2.0);
}

#[test]
fn panels_change_only_the_surface_inside_them() {
    let on = |raise: f64| volume(&make(&format!(r#"{{"shape":"box","size":[30,30,10]}},{{"op":"panel","shape":"box","size":[10,10,8],"at":[0,0,6],"raise":{raise}}}"#)));
    close(on(1.0), 9100.0, 0.002);
    close(on(-1.0), 8900.0, 0.002);
    // On folded cloth it is nearly as thick as asked, a little less where the folds are steep.
    let cloth = |more: &str| make(&format!(r#"{{"shape":"box","size":[40,40,10],"round":2,"relief":{{"kind":"folds","size":10,"depth":2}}}}{more}"#));
    let more = volume(&cloth(r#",{"op":"panel","shape":"box","size":[24,24,20],"at":[0,0,10],"raise":1}"#)) - volume(&cloth(""));
    assert!((490.0..=600.0).contains(&more), "a 24 x 24 x 1 panel added {more} mm3");
}

#[test]
fn a_step_gets_cells_of_half_its_height() {
    // Larger cells hold both the foot and the top of the step, which makes its edge ragged.
    let grid = |detail: &str| {
        let b = build(r#"{"parts":[{"shape":"box","size":[60,60,100]},{"op":"panel","shape":"box","size":[20,20,20],"at":[0,-30,0],"raise":0.8}]}"#, Some(detail)).ok().unwrap();
        let g = b.report.iter().find(|r| r.0 == "grid_mm").unwrap().1.arr().unwrap()[1].num().unwrap();
        g
    };
    assert!(grid("normal") <= 0.42 && grid("fine") <= 0.42, "{} {}", grid("normal"), grid("fine"));
    assert!(grid("fine") > 0.2, "more than enough: {}", grid("fine"));
}

#[test]
fn relief_stays_within_its_depth() {
    for kind in ["folds", "strands", "rough", "ribs", "weave"] {
        let b = make(&format!(r#"{{"shape":"box","size":[30,30,10],"relief":{{"kind":"{kind}","size":5,"depth":1.5}}}}"#));
        // Seen from the side, since ribs go round and leave the top flat.
        // The triangles may stray a few hundredths of a mm from the shape.
        assert!(b.hi[0] <= 15.8 && b.hi[0] > 15.05, "{kind}: {}", b.hi[0]);
    }
    let b = make(r#"{"shape":"box","size":[40,10,10],"relief":{"kind":"rough","size":3,"depth":1,"near":[[-20,0,0,10]]}}"#);
    assert!((b.hi[0] - 20.0).abs() < 0.01 && (b.lo[0] + 20.0).abs() > 0.02, "relief only on the left");
}

#[test]
fn straps_and_tubes_lie_on_what_they_hug() {
    let b = make(r#"{"id":"ball","shape":"sphere","r":20},{"shape":"strap","hug":"ball","points":[[-18,-14,0],[18,-14,8]],"width":5,"thick":1.5,"color":"red"}"#);
    assert_eq!(num(&b, "pieces"), 1.0);
    // Everything red is close to the ball.
    for f in b.mesh.f.iter().zip(&b.color).filter(|x| *x.1 != export::PLAIN).map(|x| x.0) {
        let p = b.mesh.v[f[0] as usize];
        let r = green::math::len(p);
        assert!((19.0..=21.7).contains(&r), "the strap is {r} from the centre");
    }
    let b = make(r#"{"shape":"box","size":[40,40,10]},{"shape":"tube","hug":true,"r":0.6,"points":[[-15,0,9],[15,0,9]]}"#);
    assert_eq!(num(&b, "pieces"), 1.0);
    assert!((b.hi[2] - 5.6).abs() < 0.05);
}

#[test]
fn scattered_copies_and_dashes_are_counted() {
    let b = make(r#"{"shape":"box","size":[1,1,1],"repeat":{"scatter":20,"size":[60,60,0],"seed":3}}"#);
    assert_eq!(num(&b, "pieces"), 20.0);
    let b = make(r#"{"shape":"wall","thick":1,"h":1,"points":[[0,0],[29,0]],"dash":[2,2.5]}"#);
    assert_eq!(num(&b, "pieces"), 7.0);
}

#[test]
fn small_parts_get_small_cells() {
    let b = make(r#"{"shape":"box","size":[150,150,20]},{"shape":"sphere","r":0.8,"at":[30,20,13],"color":"red"}"#);
    let grid = b.report.iter().find(|r| r.0 == "grid_mm").unwrap().1.arr().unwrap().iter().map(|x| x.num().unwrap()).collect::<Vec<_>>();
    assert!(grid[0] > 0.7 && grid[1] < 0.55, "{grid:?}");
    close(volume(&b), 450_000.0 + 4.0 / 3.0 * PI * 0.512, 0.0005);
    assert_eq!(num(&b, "pieces"), 2.0);
}

#[test]
fn thin_walls_left_by_cuts_are_found() {
    // A lid 0.6 mm thick on four corners, on a model whose cells are 1 mm.
    let b = make(r#"{"shape":"box","size":[180,100,40]},{"op":"cut","shape":"box","size":[170,200,30],"at":[0,0,4.4]},{"op":"cut","shape":"box","size":[200,90,30],"at":[0,0,4.4]}"#);
    close(volume(&b), 180.0 * 100.0 * 10.0 + 4.0 * 5.0 * 5.0 * 30.0, 0.005);
    assert_eq!(num(&b, "pieces"), 1.0);
    assert!((b.hi[2] - 20.0).abs() < 0.05, "the lid is there");
    // And a slot 0.5 mm wide, left between a block and a hole that is nearly filled again.
    let b = make(r#"{"shape":"box","size":[180,40,40]},{"op":"cut","shape":"box","size":[20,60,60]},{"shape":"box","size":[19.5,40,40],"at":[0.25,0,0]}"#);
    assert_eq!(num(&b, "pieces"), 2.0);
}

#[test]
fn colours_fade_and_finishes_become_materials() {
    let b = make(r#"{"shape":"sphere","r":10,"color":"white"},{"op":"paint","shape":"sphere","r":8,"at":[0,-10,0],"soft":6,"color":"red"},
        {"shape":"box","size":[6,6,6],"at":[0,0,12],"color":"blue","finish":"metal"}"#);
    let greens: std::collections::BTreeSet<u32> = b.tint.iter().flatten().filter(|c| **c >> 24 == 0).map(|c| c >> 8 & 255).collect();
    assert!(greens.len() > 30, "only {} shades", greens.len());
    let glb = export::glb(&b.mesh, &b.tint);
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc = json::parse(std::str::from_utf8(&glb[20..20 + n]).unwrap()).unwrap();
    assert_eq!(doc.get("materials").unwrap().arr().unwrap().len(), 2);
}

#[test]
fn mistakes_in_new_fields_are_explained() {
    let cases = [
        (r#"{"parts":[{"use":"nut"}]}"#, "parts[0].use", "describe it first"),
        (r#"{"define":{"bolt":[{"shape":"sphere","r":1}]},"parts":[{"use":"bolts"}]}"#, "parts[0].use", "did you mean \"bolt\""),
        (r#"{"define":{"a":[{"use":"a"}]},"parts":[{"use":"a"}]}"#, "define.a", ""),
        (r#"{"parts":[{"shape":"loft","sections":[[0,0,0,5]]}]}"#, "parts[0].sections", "each is"),
        (r#"{"parts":[{"shape":"sphere","r":5,"relief":{"kind":"fold","size":3,"depth":1}}]}"#, "parts[0].relief.kind", "did you mean \"folds\""),
        (r#"{"parts":[{"shape":"sphere","r":5},{"op":"paint","shape":"sphere","r":2}]}"#, "parts[1]", ""),
        (r#"{"parts":[{"shape":"sphere","r":5,"raise":1}]}"#, "parts[0].raise", ""),
        (r#"{"parts":[{"shape":"sphere","r":5,"color":"red","finish":"shiny"}]}"#, "parts[0].finish", "one of: satin"),
        (r#"{"parts":[{"shape":"strap","points":[[0,0,0],[9,0,0]],"width":3,"thick":1,"hug":"x"}]}"#, "parts[0].hug", ""),
    ];
    for (input, path, hint) in cases {
        let e = build(input, None).err().unwrap_or_else(|| panic!("accepted: {input}"));
        assert!(e.iter().any(|p| p.path == path && p.hint.contains(hint)), "{input}\ngot {:?}", e.iter().map(|p| (&p.path, &p.msg, &p.hint)).collect::<Vec<_>>());
    }
}

#[test]
fn views_are_read() {
    let places = [("head".to_string(), [0.0; 3], [10.0; 3])];
    let read = |t: &str| render::View::read(t, &places);
    assert_eq!(read("front").ok().unwrap().to, [0.0, -1.0, 0.0]);
    let v = read("90,0").ok().unwrap().to;
    assert!((v[0] - 1.0).abs() < 1e-9, "turned 90 degrees is the right side, got {v:?}");
    assert_eq!(read("30,15 on head").ok().unwrap().spot.unwrap().0, [5.0; 3]);
    assert_eq!(read("top at 1,2,3 size 9").ok().unwrap().spot, Some(([1.0, 2.0, 3.0], 9.0)));
    for bad in ["", "sideways", "30", "front on foot", "front at 1,2 size 3", "front size 4"] {
        assert!(read(bad).is_err(), "accepted {bad}");
    }
}

#[test]
fn pictures_are_read() {
    // Our own writer, then a file from another program that uses every row filter and packed codes.
    let rgb: Vec<u8> = (0..40 * 30 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let (p, solid) = picture::read(&export::png(40, 30, &rgb)).ok().unwrap();
    assert_eq!((p.w, p.h, p.rgb == rgb), (40, 30, true));
    assert!(solid.iter().all(|a| *a == 255));
    let (p, solid) = picture::read(include_bytes!("filters.png")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((p.w, p.h), (24, 20));
    for y in 0..20 {
        for x in 0..24 {
            let want = [(x * 10) as u8, (y * 12) as u8, ((x * y) % 256) as u8];
            assert_eq!(p.rgb[(y * 24 + x) * 3..][..3], want, "at {x},{y}");
            assert_eq!(solid[y * 24 + x], if x < 4 { 0 } else { 255 });
        }
    }
    assert!(picture::read(b"\xff\xd8\xff not a png").err().unwrap().contains("sips"));
    assert!(picture::read(&include_bytes!("filters.png")[..120]).is_err());
}

#[test]
fn comparing_finds_what_differs() {
    let vase = |w: f64| make(&format!(r#"{{"shape":"loft","flat":true,"level":true,"sections":[[0,0,0,30,30],[0,0,30,{w},30],[0,0,60,20,20]],"color":"orange"}}"#));
    let look = |b: &Built| -> render::Image {
        let s = render::Scene::new(&b.mesh, &b.tint, b.lo, b.hi);
        let (img, on, _) = s.portrait([0.0, -1.0, 0.0], 500, 600);
        // Put it on a plain background with room around it.
        let mut out = render::Image::new(700, 700);
        for (i, _) in on.iter().enumerate().filter(|x| *x.1) {
            let at = ((i / 500 + 40) * 700 + i % 500 + 100) * 3;
            out.rgb[at..at + 3].copy_from_slice(&img.rgb[i * 3..i * 3 + 3]);
        }
        out
    };
    let run = |model: &Built, seen: &render::Image| {
        let s = render::Scene::new(&model.mesh, &model.tint, model.lo, model.hi);
        let ask = compare::Ask { to: [0.0, -1.0, 0.0], crop: None, rows: 11 };
        let r = compare::compare(&s, seen, &vec![255; 700 * 700], &ask).unwrap_or_else(|e| panic!("{e}")).0;
        let get = |k: &str| r.iter().find(|x| x.0 == k).unwrap().1.clone();
        (get("match").num().unwrap(), get("rows"))
    };
    let (thin, wide) = (vase(20.0), vase(28.0));
    let picture = look(&thin);
    let (same, _) = run(&thin, &picture);
    assert!(same > 0.97, "the same model matches only {same}");
    let (off, rows) = run(&wide, &picture);
    assert!(off < 0.9, "a wider model matches {off}");
    let middle = &rows.arr().unwrap()[5];
    let by = middle.get("wider_by").and_then(J::num).unwrap();
    assert!((by - 8.0).abs() < 0.6, "8 mm wider in the middle, reported {by}");
    assert!((middle.get("up").and_then(J::num).unwrap() - 30.0).abs() < 0.6);
}
