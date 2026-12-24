# green: guide for agents

Write JSON, run `green build model.json -o model.stl --png view.png`, read the report, look at the picture, fix, repeat.
Making something from a picture, or a figure, clothes or anything else soft? Read "Detailed models" too.
Input can also come from standard input. Use `-o x.stl` for printing and `-o x.glb` for games, web and colour.

You do not need Python or any other script: arcs, threads, text, patterns, sums and measuring are all built in.

Millimetres. x is right, y is back, z is up. Angles are in degrees. The front of the model faces -y.

    {"parts": [
      {"id": "plate", "shape": "box", "size": [60, 40, 6], "round": 2, "on": "ground"},
      {"id": "post", "shape": "cylinder", "r": 8, "h": 30, "on": "plate", "blend": 3},
      {"id": "holes", "op": "cut", "shape": "cylinder", "d": 5, "h": "through", "in": "plate", "at": [23, 13, 0], "mirror": "xy"}
     ],
     "check": {"pieces": 1, "size": [60, 40, 36]}}

## Shapes

Every shape is centred on its position, except where noted.

| shape | fields |
|---|---|
| box | size [x, y, z], round (every edge), corners (only the four upright edges) |
| cylinder | r or d, h, round |
| cone | r1 (bottom), r2 (top, 0 for a point), h, round |
| sphere | r or d |
| ellipsoid | size [x, y, z] |
| capsule | r or d, h (full length) |
| torus | ring (centre to middle of the tube), r (tube radius) |
| prism | sides, r (to a corner) or flats (across flat sides), h, round |
| extrude | points [[x, y], ...] around the edge, h, round, smooth. Points are used as given; h is centred |
| wall | points [[x, y], ...] along its middle, thick, h, round, smooth, closed (joins the ends), dash [line, gap] for stitches. For blades, ribs and rims. Ends are rounded |
| revolve | points [[radius, z], ...], round, smooth, to_axis (fills the profile in to the centre). Points are used as given |
| tube | points [[x, y, z], ...], r or d, smooth, flat (square ends instead of round), hug. Points are used as given |
| loft | sections [[x, y, z, width, depth], ...]: an oval that changes size along a line, for limbs, bodies, bottles and handles. flat (cut-off ends), straight (no curve between sections), level (sections stay level instead of turning with the line), square (0 oval to 1 box). A section can also be {"at", "size": [width, depth], "turn", "square"} |
| strap | points [[x, y, z], ...], width, thick, smooth, closed, hug. A flat band |
| thread | d (outside), pitch, h. Metric shape unless you set core (diameter), root and tip (ridge width at core and outside). left |
| coil | ring (centre to middle of the wire), r or d of the wire, pitch, turns, left. Height is pitch * turns + d |
| gear | teeth, module or d (outside), h. Two gears mesh when their modules match and the centres are module * (teeth1 + teeth2) / 2 apart |
| text | text, size (height of capitals), h, stroke, spacing (extra), align (left, center, right), round. "\n" starts a new line |
| group | parts. Its cuts affect only the parts inside it |

Threads and coils start at +x at their bottom end and climb counter-clockwise; `rotate` them to change that.
For a nut, cut a thread about 0.4 mm larger in `d` and `core`. Text reads from above, or with `axis` "y" from the front.

## Points

In `extrude`, `revolve`, `wall` and `tube`, a point can be:

- `[x, y]`: a sharp corner. In a tube, `[x, y, z]`.
- `[x, y, 5]`: a corner rounded with a 5 mm radius. In a tube, `[x, y, z, 30]` is a bend of 30 mm radius.
- `{"via": [x, y], "to": [x, y]}`: an arc from the point before, through via.

`smooth` instead draws one flowing curve through plain points.

## Sums

Any number can be a formula in quotes, using names from `vars`. It knows + - * / ^ ( ), sqrt, sin, cos, tan, asin, acos, atan, abs, min, max and pi.

    {"vars": {"wall": 2, "inner": "40 - 2 * wall"},
     "parts": [{"shape": "box", "size": ["inner", "inner", 10], "at": ["17 / sqrt(2)", 0, 0]}]}

## Combining

Parts are applied in order.

- `op`: "add" (default), "cut" removes this shape from everything before it, "keep" leaves only the overlap.
- `blend`: mm. Smooths the join with everything before it, about like a fillet of that radius.
- `hollow`: wall thickness in mm. Add `open`: "top", or a list of faces, to open it. Without `open` the space is sealed.
- `scale`: a number or [x, y, z], stretches the part about its own centre.
- `h`: "through" on a cut cylinder, prism or extrude goes right through everything before it.

## Placing

Use one of these to avoid working out coordinates. The part is centred on its target; `at` then moves it.

- `on`: "id" puts it on the top. "id.left" puts it against that face. "ground" puts it on z = 0.
- `under`: "id" puts it below.
- `into`: "id" sinks it so it is level with the top. Use it for pockets and holes. "id.front" and so on also work.
- `in`: "id" puts it at the target's centre.
- `gap`: mm between the two. Negative sinks `on` parts in. For `into`, positive goes deeper and negative sticks out.
- `at`: [x, y, z]. `rotate`: [x, y, z]. `axis`: "x", "y" or "z" lays the shape's length along that axis.
- `repeat`: {"ring": 6, "r": 30} with optional start, arc and axis, {"grid": [4, 2], "step": [20, 15]}, or {"at": [[x, y, z], ...]}.
  A ring can climb: {"ring": 12, "turn": 30, "rise": 5} turns each copy 30 degrees further and lifts it 5 mm more. The first copy stays where it is.
  For spiral stairs, draw one step reaching out along +x (or a group of step and post) and repeat it. A matching rail is a `coil` with pitch = rise * 360 / turn.
  {"scatter": 40, "size": [20, 1, 10], "seed": 1} spreads copies unevenly through a box, for freckles, gravel or leaves.
- `mirror`: "x" also adds a copy flipped left to right. "xy" gives four copies. Needs `at` to move it off the centre.

`at` moves a part before it is copied. To move a whole pattern, place it with `in`, `on` or `into`, or put it in a group and move the group.

Faces are top, bottom, left, right, front and back. Only earlier parts in the same list can be targets.
Targets are measured by their outer box before any cuts. An extrude or wall with `axis` "y" is drawn in x and z; with "x", in y and z.

## Detailed models

**Reuse.** Describe a part once in `define`, then place it like any shape:

    {"define": {"buckle": [{"shape": "box", "size": [5, 2, 4]}, {"op": "cut", "shape": "box", "size": [3, 9, 1.5]}]},
     "parts": [{"use": "buckle", "at": [0, 0, 5]}, {"use": "buckle", "at": [9, 0, 5], "scale": 1.5, "rotate": [0, 30, 0]}]}

**Pockets, seams and patches that follow the surface.** `"op": "panel"` lifts what is already there wherever the shape covers it, by `raise` mm. Below 0 sinks it, so a box or `wall` makes a groove. `"op": "paint"` only changes the colour, best for thin seams and lines. `soft` fades the edge over that many mm.

    {"op": "panel", "shape": "box", "size": [12, 20, 14], "round": 1, "at": [8, -10, 40], "raise": 0.8, "color": "#2d5560"}

**Straps, cords and zips that lie on the surface.** Give a `strap` or `tube` `"hug": "id"`, or true for everything before it. Rough points are enough: they are moved onto the surface. `gap` lifts it, below 0 sinks it.

**Cloth, hair and texture.** `relief` adds a pattern to a part or a whole group. `size` is the distance between ridges, `depth` their height.

    "relief": {"kind": "folds", "size": 9, "depth": 3, "along": "z", "near": [[0, 0, 48, 30]]}

- `kind`: "folds" (cloth, running round the limb), "strands" (hair), "rough", "ribs" (knitted cuffs), "weave".
- `along`: the way the limb or hair runs. `stretch`: how long each ridge is. `seed`: another arrangement.
- `near`: [[x, y, z, radius], ...] keeps it to some places, such as knees and elbows. It is full at the centre and gone at the radius, so make the radius about twice the limb's width. Use a list of reliefs to mix them.
- Put relief on a group with only the cloth, and panels after that group, so pockets and zips stay crisp.

**Surface finish.** `finish` next to `color`: "satin", "matte", "gloss", "metal" or "skin".

**Fine detail.** Small parts get a finer grid by themselves. `"detail": 0.2` on a part asks for a 0.2 mm grid there; `"detail": "fine"` next to `parts` sets the whole model. When there is not enough room for it all, a warning names the parts that got too coarse a grid. Without that warning every part has enough.

**Look closely.** `--view` chooses what to draw, and can be repeated: `--view front --view "30,15" --view "front on head" --view "right at 0,-10,40 size 25" --size 1000`. "30,15" is turned 30 degrees and seen from 15 above.

**Compare with a picture.** `green compare` measures the model against a PNG with a plain background:

    green compare model.json photo.png --view front --crop 0,0,500,900 --view left --crop 700,0,960,900 --rows 30 --png compare.png

`match` is how much of the two outlines overlaps, 1 being all. Each of `rows` gives a height (`up`) with where the `picture` and the `model` are, and `wider_by`, all in the model's mm.
Work from the largest differences: get body proportions right first, then clothes, then small parts. Eyes and colours cannot be judged by outline, so look at `compare.png` as well.

## Checks

State what must be true. The command exits with 1 if a check fails.

`pieces`, `size`, `min_size`, `max_size`, `volume_cm3` [least, most], `min_wall`, `sealed_cavities`

## Reading the report

- `pieces` above 1 means something is loose. `separate_pieces` names the parts and the distance. Fix it with `gap` or `at`.
- `thinnest` is the thinnest wall and where it is. Below about 1 mm rarely prints well. The cut end of a thread is always thin.
- `warnings` names parts that are hidden and cuts that miss.
- `grid_mm` is the largest and smallest grid used.
- `surface_error_mm` is how far the triangles stray from the ideal shape. Use `--detail fine` to lower it.
- Errors give the path of each mistake and usually a hint. All mistakes are listed at once.

## Measuring

`green measure model.json QUESTION...` says exactly where there is material. It takes milliseconds and needs no STL.
Fix some coordinates and it reports along the one you leave out. r is the distance from the z axis, a the angle from +x, counter-clockwise from above.

| question | answer |
|---|---|
| "x=5 y=0" | stretches of material along z. Fix any two of x, y, z |
| "r=8 a=0,90,180" | along z, at three angles |
| "a=0 z=7" | outward from the z axis. Gives a wall, a bore or a thread's radius |
| "r=8 z=7" | round a circle, in degrees. A stretch across +x runs past 360 |
| "z=7" | a slice: size, centre and area of each solid area and each enclosed gap. Also x or y |
| "0,0,5 to 9,0,8" | between two points, in mm from the first |
| "x=5 y=0 z=2" | whether that point is solid |

Values can be lists, ranges (`z=2:9:0.5` is from, to, step) and formulas with names from `vars`. Ask several questions in one go.

    green measure bolt.json "a=0,90 z=20:23:0.5" "z=30"
    {"ok":true,"measured":[{"at":{"a":0,"z":20},"along":"r","solid":[[0,5]]}, ...]}

- `solid` lists where material starts and ends: `[[0, 3], [7, 10]]` has a gap from 3 to 7. `[]` means none.
- In a slice, holes and engraved letters are in `gaps`. Notches that reach the outside are not gaps; use a circle for those.
- A line exactly along an outside face is unclear and gets a `note`. Move it by 0.01. Joins between touching parts count as solid.
- It measures the exact shape. The STL differs by up to `surface_error_mm`, and very small gaps can close at draft detail.

## Tips

- Round shapes touch flat ones at a single point. Use `gap` of about -1 so they join.
- Make a cut stick out past the surface: `"into": "cup", "gap": -5` with extra `h`. Rounded cuts otherwise leave a thin lip.
- Keep `round` smaller than the wall on open shapes, or the rim becomes sharp.
- Use `--detail draft` while trying things out.
- `color` takes "#rrggbb" or a simple name. Only GLB and the picture show it.
