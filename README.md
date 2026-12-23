<div align="center">

# project-green

**3D models from plain JSON, made for AI agents.**

An agent describes a shape. `green` builds it, draws it, measures it, and says what is wrong.

[![Release](https://img.shields.io/github/v/release/spekGod/project-green?color=2e9e5b)](https://github.com/spekGod/project-green/releases) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-2e9e5b)](LICENSE) ![Written in Rust](https://img.shields.io/badge/written_in-Rust-b7410e) ![Dependencies: none](https://img.shields.io/badge/dependencies-none-2e9e5b)

[Quick start](#quick-start) · [See it work](#see-it-work) · [Features](#features) · [Results](#results) · [Guide for agents](GUIDE.md)

<img src="assets/examples.png" alt="Eight models made with green: a robot, a thumbscrew with a spring, a spiral staircase, a mug, a sign, an enclosure, a vase and a stool" width="100%">

<sub>Every model here is a short JSON file in <a href="examples">examples/</a>, drawn by <code>green</code> itself.</sub>

</div>

## Why

AI agents can design objects, but the usual tools make them write long scripts, and then leave them guessing whether the result is right.

`green` is one small program with no Python, no Blender and no graphics card. The agent writes JSON, which it already knows, and gets back facts it can act on.

## Quick start

You need [Rust](https://rustup.rs).

```bash
git clone https://github.com/spekGod/project-green
cd project-green
cargo build --release
./target/release/green build examples/robot.json -o robot.glb --png robot.png
```

To let an agent use it, put `green` on its path and add one line to its instructions:

> Make 3D models with the command-line tool `green`. Run `green guide` first to learn the format.

## See it work

**1. The agent writes JSON.** Here is a thumbscrew: a gear for a knob, a real thread and a spring.

```json
{
  "vars": {"pitch": 1.5, "long": 24},
  "parts": [
    {"id": "knob", "shape": "gear", "teeth": 24, "d": 26, "h": 7,
     "on": "ground", "color": "orange"},
    {"id": "trim", "op": "keep", "shape": "cylinder", "d": 25.4, "h": 7, "round": 1,
     "on": "ground"},
    {"id": "screw", "shape": "thread", "d": 10, "pitch": "pitch", "h": "long",
     "on": "knob", "color": "steel"},
    {"id": "spring", "shape": "coil", "ring": 8, "d": 1.4, "pitch": 3.2, "turns": 4,
     "on": "knob", "gap": -0.5, "color": "blue"}
  ],
  "check": {"pieces": 1}
}
```

**2. `green` draws it** from five angles, plus a cut through the middle.

<img src="assets/thumbscrew.png" alt="Six views of the thumbscrew, including a cut through the middle that shows the thread" width="100%">

**3. It reports what it built** (shortened here):

```json
{"ok": true, "size": [25.399, 25.4, 31], "volume_cm3": 4.914, "pieces": 1, "watertight": true,
 "checks": [{"check": "pieces", "ok": true, "want": 1, "got": 1}]}
```

**4. It explains mistakes**, with the place and a suggested fix:

```json
{"ok": false, "errors": [
  {"path": "parts[2].on",
   "message": "there is no earlier part with the id \"nob\"",
   "hint": "did you mean \"knob\"?"},
  {"path": "parts[3].shape",
   "message": "unknown shape \"coyl\"",
   "hint": "did you mean \"coil\"?"}]}
```

**5. It answers questions** about any wall, hole or thread, without building the model:

```console
$ green measure examples/thumbscrew.json "a=0 z=20"
{"ok":true,"measured":[{"at":{"a":0,"z":20},"along":"r","solid":[[0,4.3],[7.3,8.7]]}],"ms":21}
```

Going outward at a height of 20 mm, there is screw up to 4.3 mm, then a gap, then the spring's wire from 7.3 to 8.7 mm.

## Features

| Feature | What you get |
|---|---|
| **Ready-made shapes** | Boxes, cylinders, gears, threads, springs, text, walls, tubes, free outlines and more |
| **Combine** | Add, cut, keep, hollow out, round edges, and blend parts smoothly into each other |
| **Place by relationship** | `"on": "knob"` instead of working out coordinates |
| **Patterns** | Rings, grids, mirrors and climbing spirals |
| **Formulas** | Any number can be a sum, such as `"40 - 2 * wall"` |
| **Checks** | Size, volume, loose pieces, thinnest wall, watertight or not |
| **Measuring** | Ask where there is material along a line, round a circle or across a slice |
| **Output** | STL for 3D printing, GLB with colours, and a PNG with six views |

The [guide](GUIDE.md) covers all of it on one page. `green guide` prints the same text.

## Results

Fresh AI agents were given nine objects to make, three tries each, including a threaded bolt, a print-in-place hinge, a chess knight and a screw cap. A separate checker, which uses no `green` code, tested every model.

- **27 of 27 models passed.**
- **51% fewer output tokens** than agents using Blender, on the six objects made with both.
- **No agent needed a script** to write its first JSON. Two later edited theirs with one.

| Six objects, 18 tries | Blender | green 0.1 | green 0.2 | green 0.4 |
|---|--:|--:|--:|--:|
| Output tokens | 126,146 | 81,893 | 68,916 | **62,219** |

<img src="assets/agents.png" alt="Ten of the models made by agents: an elbow, a hinge, a bolt, an impeller, a nameplate, two knights, a cap, a staircase and a phone stand" width="100%">

Blender's agents passed every check too, in an earlier run. These are small tests with one AI model, run by the author of `green`, and the tool was improved using these same objects.
Full details and limits: [0.4](bench/hard/RESULTS_v0.4.md) · [0.2 and 0.3](bench/hard/RESULTS_v0.2.md) · [0.1 against Blender](bench/hard/RESULTS.md)

## How it works

```mermaid
flowchart TD
    A[JSON] --> B[Distance formulas]
    B --> C[Triangles on a grid]
    C --> D[Simplified mesh]
    D --> E["STL / GLB"]
    D --> F[Picture]
    D --> G[Report]
    B --> H[Measurements]
```

Each shape is a formula for the distance to its surface, which makes cutting, rounding and blending reliable. The formulas become triangles on a grid with sharp edges kept, and unneeded triangles are then merged.

<details>
<summary><b>Where things are in the code</b></summary>

| File | Job |
|---|---|
| `src/scene.rs` | reads the JSON, places parts, reports mistakes |
| `src/formula.rs` | sums and named values |
| `src/path.rs`, `src/font.rs` | arcs, rounded corners, gear teeth and letters |
| `src/shape.rs` | the shapes and how they combine |
| `src/field.rs` | skips parts too far away to matter |
| `src/mesh.rs` | turns shapes into triangles |
| `src/simplify.rs` | removes unneeded triangles |
| `src/lib.rs` | measures and checks the result |
| `src/measure.rs` | answers where there is material |
| `src/render.rs`, `src/export.rs` | pictures, STL and GLB |

Run the tests with `cargo test`.

</details>

## Limits

- Surfaces are close approximations, not exact CAD geometry, and there is no STEP output.
- Very thin details on a large model can be lost. The report warns when that is likely.
- Text comes in one built-in font. There are no textures and no animation.
- It has only been tested on macOS so far.

## Licence

[MIT](LICENSE)
