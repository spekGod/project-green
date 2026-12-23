# project-green

`green` is a small command-line tool that lets AI agents make 3D models. An agent writes JSON; `green` returns a model file, a picture and a report it can act on.

- No Python, no Blender, no graphics card, no libraries. One program.
- Agents already know JSON, so there is no new language to learn. Numbers can be formulas.
- Threads, springs, gears, text, arcs and rounded corners are built in.
- Patterns repeat a part in rings, grids or climbing spirals.
- Parts are placed by relationship ("on the seat") rather than by coordinates.
- Every build is measured: size, volume, loose pieces, thinnest wall, watertight or not.
- Any wall, hole, thread or slice can be measured from the JSON, without building it.
- Mistakes come back with their location and a suggested fix.

## Build it

Needs Rust.

    git clone https://github.com/spekGod/project-green
    cd project-green
    cargo build --release
    ./target/release/green build examples/stool.json -o stool.stl --png stool.png
    ./target/release/green measure examples/stool.json "z=5"

`green guide` prints the guide for agents, which is also in [GUIDE.md](GUIDE.md).

## How it works

Shapes are distance formulas, which makes cutting, rounding and blending reliable. They are turned into triangles on a grid with sharp edges kept, then unneeded triangles are merged.

| file | job |
|---|---|
| src/scene.rs | reads the JSON, places parts, reports mistakes |
| src/formula.rs | sums and named values |
| src/path.rs, src/font.rs | arcs, rounded corners, gear teeth and letters |
| src/shape.rs | the shapes and how they combine |
| src/field.rs | skips parts too far away to matter |
| src/mesh.rs | turns shapes into triangles |
| src/simplify.rs | removes unneeded triangles |
| src/lib.rs | measures and checks the result |
| src/measure.rs | answers where there is material |
| src/render.rs, src/export.rs | pictures, STL and GLB |

## How well it works

Tested with fresh AI agents on objects such as a threaded bolt, a print-in-place hinge, an impeller and a screw cap.
With version 0.2, all 27 models passed the checks. On the six objects also made with Blender in an earlier run, agents wrote 45% fewer tokens.
These are small tests with one AI model, written by the same author as the tool.
Details, limits and the checkers are in [bench/hard/RESULTS.md](bench/hard/RESULTS.md) and [bench/hard/RESULTS_v0.2.md](bench/hard/RESULTS_v0.2.md).

![Models made by AI agents with green](bench/hard/results_v0.2.png)

## Limits

- Surfaces are close approximations, not exact CAD geometry, and there is no STEP output.
- Very thin details on a large model can be lost. The report warns when that is likely.
- Text comes in one built-in font. There are no textures and no animation.

## Tests

    cargo test

## Licence

[MIT](LICENSE)
