//! The mesher relies on two promises: a distance is never overstated, and it changes by at most
//! 1 mm per mm moved. These tests check both at random places.

use green::{field::Field, json, math::*, scene, shape};

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn within(&mut self, lo: V, hi: V, room: f64) -> V {
        [0, 1, 2].map(|i| lo[i] - room + self.next() * (hi[i] - lo[i] + 2.0 * room))
    }
}

fn parts(text: &str) -> Vec<shape::Part> {
    let j = json::parse(&format!("{{\"parts\":[{text}]}}")).unwrap();
    scene::read(&j).unwrap_or_else(|e| panic!("{text}: {} {}", e[0].path, e[0].msg)).parts
}

const NEW: [&str; 26] = [
    r#"{"shape":"coil","ring":10,"d":2,"pitch":5,"turns":6}"#,
    r#"{"shape":"coil","ring":10,"r":2,"pitch":30,"turns":0.7,"left":true}"#,
    r#"{"shape":"coil","ring":6,"r":1,"pitch":60,"turns":1.5}"#,
    r#"{"shape":"thread","d":10,"pitch":1.5,"h":12}"#,
    r#"{"shape":"thread","d":10,"core":7,"root":2.4,"tip":0.6,"pitch":3,"h":15,"left":true}"#,
    r#"{"shape":"gear","teeth":12,"module":2,"h":6}"#,
    r#"{"shape":"text","text":"Rag 8&?","size":10,"h":2}"#,
    r#"{"shape":"wall","points":[[0,0],[20,0,6],[20,20]],"thick":3,"h":8,"round":1}"#,
    r#"{"shape":"tube","flat":true,"r":4,"points":[[0,0,0],[0,0,30,12],[30,0,30]]}"#,
    r#"{"shape":"tube","flat":true,"smooth":true,"r":4,"points":[[0,0,0],[0,5,20],[20,0,30]]}"#,
    r#"{"shape":"box","size":[30,20,10],"corners":6,"round":2}"#,
    r#"{"shape":"loft","sections":[[0,0,0,12,8],[2,1,10,8,6],[0,3,22,14,5],[-3,0,30,4]]}"#,
    r#"{"shape":"loft","flat":true,"straight":true,"square":1,"sections":[[0,0,0,12,8],[0,0,20,3,6]]}"#,
    r#"{"shape":"loft","sections":[{"at":[0,0,0],"size":[10,4]},{"at":[10,0,2],"size":[6,3],"turn":60,"square":0.6},{"at":[20,4,0],"size":[2,2]}]}"#,
    r#"{"shape":"loft","level":true,"sections":[[0,-9,0,5,5],[0,-6,2,10,12],[0,-3,8,14,16],[0,0,14,8,9]]}"#,
    r#"{"shape":"strap","points":[[0,0,0],[10,4,6],[20,0,10]],"smooth":true,"width":5,"thick":1.2}"#,
    r#"{"shape":"strap","closed":true,"points":[[-10,-8,0],[10,-8,2],[10,8,0],[-10,8,2]],"width":4,"thick":1}"#,
    r#"{"shape":"sphere","r":10,"scale":[1.6,0.5,1]}"#,
    r#"{"shape":"capsule","r":6,"h":30,"relief":{"kind":"folds","size":6,"depth":2}}"#,
    r#"{"shape":"capsule","r":6,"h":30,"relief":{"kind":"folds","size":4,"depth":1.5,"along":[1,0,1],"near":[[4,0,6,7],[0,0,-8,5]]}}"#,
    r#"{"shape":"sphere","r":9,"relief":{"kind":"strands","size":2,"depth":1}}"#,
    r#"{"shape":"sphere","r":9,"relief":{"kind":"rough","size":3,"depth":2,"seed":4}}"#,
    r#"{"shape":"sphere","r":9,"relief":{"kind":"ribs","size":2,"depth":1}}"#,
    r#"{"shape":"sphere","r":9,"relief":[{"kind":"weave","size":2,"depth":1},{"kind":"rough","size":8,"depth":1}]}"#,
    r#"{"shape":"sphere","r":10},{"op":"panel","shape":"box","size":[8,40,8],"raise":0.8,"blend":0.5},{"op":"panel","shape":"cylinder","r":2,"h":40,"raise":-1}"#,
    r#"{"shape":"capsule","r":6,"h":30},{"shape":"strap","hug":true,"closed":true,"points":[[-8,-8,-4],[8,-8,4],[8,8,4],[-8,8,-4]],"width":3,"thick":1}"#,
];

#[test]
fn distances_are_never_overstated() {
    for text in NEW {
        let p = parts(text);
        let (lo, hi) = scene::bounds(&p);
        let mut dice = Dice(99);
        for _ in 0..60_000 {
            let a = dice.within(lo, hi, 4.0);
            let far = dice.next().powi(2) * 6.0;
            let way = unit([0; 3].map(|_| dice.next() - 0.5));
            let b = add(a, mul(way, far));
            let (x, y) = (shape::dist(&p, a), shape::dist(&p, b));
            assert!((x - y).abs() <= far * 1.0001 + 1e-6, "{text}\n{a:?} gives {x}, but {far} away at {b:?} it is {y}");
        }
    }
}

#[test]
fn a_coil_matches_its_curve() {
    let p = parts(NEW[0]);
    let mut dice = Dice(5);
    for _ in 0..500 {
        let q = dice.within([-11.0, -11.0, -16.0], [11.0, 11.0, 16.0], 3.0);
        let near = (0..=36000).map(|i| {
            let f = i as f64 / 36000.0 * 6.0;
            let (s, c) = (f * std::f64::consts::TAU).sin_cos();
            len(sub(q, [10.0 * c, 10.0 * s, f * 5.0 - 15.0]))
        });
        let want = near.fold(f64::INFINITY, f64::min) - 1.0;
        let got = shape::dist(&p, q);
        assert!((want - got).abs() < 0.002, "{q:?}: {got}, expected {want}");
    }
}

#[test]
fn skipping_far_parts_changes_nothing() {
    let models = [
        // Many plain parts, with a cut and a late addition.
        r#"{"shape":"cylinder","r":5,"h":1,"repeat":{"grid":[6,6,3],"step":[9,9,4]}},{"op":"cut","shape":"box","size":[70,3,30]},{"shape":"sphere","r":4,"at":[8,8,8]}"#,
        // Blends, groups with copies, colours and a keep.
        r#"{"shape":"ellipsoid","size":[30,20,16]},{"shape":"sphere","r":7,"at":[14,0,6],"blend":4},{"shape":"capsule","r":3,"h":30,"at":[-10,0,8],"blend":3},
           {"parts":[{"shape":"box","size":[8,8,8]},{"op":"cut","shape":"cylinder","r":2,"h":"through","blend":1}],"repeat":{"ring":5,"r":22},"color":"red"},
           {"shape":"box","size":[14,5,2],"at":[9,0,-20],"repeat":{"ring":14,"turn":50,"rise":3}},
           {"op":"cut","shape":"torus","ring":12,"r":2,"blend":2},{"op":"keep","shape":"sphere","r":25}"#,
        // Relief, scale, panels, paint, straps and scattered copies.
        r#"{"shape":"loft","sections":[[0,0,-20,18,12],[1,0,0,12,9],[0,2,20,16,14]],"color":"blue","relief":{"kind":"folds","size":6,"depth":1.5}},
           {"op":"panel","shape":"box","size":[7,30,9],"at":[0,-8,2],"raise":0.7,"color":"red"},{"op":"panel","shape":"box","size":[1,30,30],"raise":-0.6},
           {"op":"paint","shape":"sphere","r":7,"at":[8,0,10],"soft":3,"color":"white"},
           {"op":"paint","shape":"sphere","r":0.8,"at":[0,-6,-8],"color":"brown","repeat":{"scatter":25,"size":[12,8,10]}},
           {"parts":[{"shape":"box","size":[6,4,8],"round":1,"color":"green"},{"op":"panel","shape":"box","size":[4,9,3],"raise":0.5,"color":"black"}],"scale":[1.5,1,0.7],"rotate":[0,20,0],"at":[13,0,0],"mirror":"x"},
           {"shape":"strap","points":[[-12,-9,-10],[12,-9,12]],"hug":true,"width":3,"thick":1,"color":"orange"}"#,
    ];
    for text in models {
        let p = parts(text);
        let (lo, hi) = scene::bounds(&p);
        let f = Field::new(&p, lo, hi);
        let mut dice = Dice(3);
        for _ in 0..200_000 {
            let q = dice.within(lo, hi, 1.0);
            let (want, got) = (shape::dist(&p, q), f.dist(q));
            assert_eq!(want < 0.0, got < 0.0, "{q:?}: {got}, expected {want}");
            if want.abs() < 0.3 {
                assert!((want - got).abs() < 1e-9, "{q:?}: {got}, expected {want}");
                assert_eq!(f.owner(q), shape::owner(&p, q), "{q:?}");
            }
        }
    }
}
