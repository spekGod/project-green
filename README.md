<div align="center">

# project-green

**3D models from plain JSON, made for AI agents.**

An agent describes a shape. `green` builds it, draws it, measures it, and says what is wrong.

[![Release](https://img.shields.io/github/v/release/spekGod/project-green?color=2e9e5b)](https://github.com/spekGod/project-green/releases) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-2e9e5b)](LICENSE) ![Written in Rust](https://img.shields.io/badge/written_in-Rust-b7410e) ![Dependencies: none](https://img.shields.io/badge/dependencies-none-2e9e5b) ![Size: 800 KB](https://img.shields.io/badge/size-800_KB-2e9e5b)

[Install](#install) · [See it work](#see-it-work) · [Complex models](#complex-models) · [Features](#features) · [Results](#results) · [Guide for agents](GUIDE.md)

<img src="assets/examples.png" alt="Eight models made with green: a robot, a thumbscrew with a spring, a spiral staircase, a mug, a sign, an enclosure, a vase and a stool" width="100%">

<sub>Every model here is a short JSON file in <a href="examples">examples/</a>, drawn by <code>green</code> itself.</sub>

</div>

## Why

AI agents can design objects, but the usual tools make them write long scripts, and then leave them guessing whether the result is right.

`green` is **one 800 KB file**, with no Python, no Blender and no graphics card. The agent writes JSON, which it already knows, and gets back facts it can act on.

## Install

On macOS or Linux:

```bash
curl -fsSL https://github.com/spekGod/project-green/releases/latest/download/install.sh | sh
```

This downloads about half a megabyte and puts one file, `green`, in `~/.local/bin`, after checking the download against its published checksum. It needs no admin rights, and tells you if that folder is not on your path. Run it again to update, or delete the file to uninstall.

Then make something:

```bash
curl -fsSL https://raw.githubusercontent.com/spekGod/project-green/main/examples/robot.json \
  | green build - -o robot.glb --png robot.png
```

<details>
<summary><b>Windows, sizes, other ways to install, and settings</b></summary>

**Windows:** download [green-x86_64-pc-windows-msvc.zip](https://github.com/spekGod/project-green/releases/latest/download/green-x86_64-pc-windows-msvc.zip) and put `green.exe` in a folder on your path.

**Size:** 800 KB is the program for Macs with Apple silicon in version 0.4.1. The others are 750 KB (Windows), 913 KB (Intel Mac), 922 KB (Linux on ARM) and 1.1 MB (Linux on x86).

**By hand:** the [latest release](https://github.com/spekGod/project-green/releases/latest) has a file for each system, and `SHA256SUMS` to check them with. The programs are not signed by Apple or Microsoft, so a copy downloaded with a browser may show a warning.

**With [Rust](https://rustup.rs):**

```bash
cargo install --git https://github.com/spekGod/project-green
```

**Settings for the installer:** `GREEN_INSTALL_DIR` chooses the folder and `GREEN_VERSION` the version:

```bash
curl -fsSL https://github.com/spekGod/project-green/releases/latest/download/install.sh \
  | GREEN_INSTALL_DIR=/opt/tools GREEN_VERSION=0.4.1 sh
```

[Read the installer](install.sh) first if you like. It is short.

</details>

To let an agent use it, add one line to its instructions:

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

## Complex models

An AI agent was given one picture of a hiker, seen from the front, side and back, and used only `green` to model it. It took **7 minutes 10 seconds** from the request to this finished, watertight figure.

<img src="assets/hiker.png" alt="One model of a hiker from five angles, with an orange and cream jacket, two small bags, cargo trousers and laced boots" width="100%">

A decorated Christmas tree with a toy train, and a camera with a zoom lens and a picture on its screen:

<img src="assets/christmas_tree.png" alt="A Christmas tree with baubles, bells, garland and presents, circled by a toy train, from two sides and from above" width="100%">

<img src="assets/dslr_camera.png" alt="A DSLR camera from the front and the back, with lettering on the lens, dials, buttons and a Christmas tree on the screen" width="100%">

| | [Hiker](examples/hiker.json) | [Christmas tree](examples/christmas_tree.json) | [Camera](examples/dslr_camera.json) |
|---|--:|--:|--:|
| Lines of JSON | 208 | 175 | 143 |
| Shapes written | 163 | 130 | 114 |
| Shapes after repeats and mirrors | 301 | 828 | 423 |
| Triangles | 184,362 | 377,148 | 165,026 |
| Separate pieces | 1 | 1 | 1 |
| Time to build | **6.1 s** | **5.8 s** | **6.7 s** |

<details>
<summary><b>How this was timed</b></summary>

- **Building** is the whole `green build` command, writing a GLB and a picture. It is the middle of five runs with green 0.4.1 on an Apple M3 with 8 GB of memory, in normal use. The slowest runs took 7.0, 6.9 and 7.5 seconds.
- **Making the hiker** is one try by Claude Opus 5.6, from the logged time of the request to the end of the last build. It includes reading the picture, writing the JSON, five full builds, close-ups to check details, and a short interruption. The agent had already made the other two models, so it knew the format.
- **The tree and the camera** were made side by side, with some checks in Blender, so there is no fair time for making them.
- The pictures come from `green`'s own renderer, set to draw larger and from other angles than `--png` does.

</details>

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
| `.github/workflows/release.yml` | builds and tests each system, and publishes releases |

To work on the code, clone the repository and run `cargo build --release` and `cargo test`.

</details>

## Limits

- Surfaces are close approximations, not exact CAD geometry, and there is no STEP output.
- Very thin details on a large model can be lost. The report warns when that is likely. Detail is capped, so `--detail fine` does not sharpen models as large as the Christmas tree, which shows nothing finer than about 0.7 mm.
- Text comes in one built-in font. There are no textures and no animation.
- The benchmark was only run on macOS. The tests run on macOS, Linux and Windows.

## Licence

[MIT](LICENSE)
