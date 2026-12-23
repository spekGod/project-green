# Harder test: green v0.1 against Blender 5.3

The latest results are in [RESULTS_v0.4.md](RESULTS_v0.4.md).

23 December 2026. Six difficult objects, three tries each with each tool, 36 fresh Sonnet agents.
Specs and scorer were fixed before any agent ran, and green was not changed.
The picture `results.png` shows try 2 of each object: green on top, Blender below.

## Result

Both tools passed 18 of 18. No agent said "done" about a model that failed.

| Object | green passed | Blender passed | green tokens | Blender tokens | green time | Blender time |
|---|---|---|---|---|---|---|
| Pipe elbow | 3/3 | 3/3 | 2,358 | 4,625 | 28 s | 45 s |
| Print-in-place hinge | 3/3 | 3/3 | 3,217 | 7,702 | 32 s | 78 s |
| Threaded bolt | 3/3 | 3/3 | 6,034 | 6,199 | 149 s, 296 s, 949 s | 50 s |
| Impeller | 3/3 | 3/3 | 2,973 | 5,312 | 63 s | 56 s |
| Nameplate with text | 3/3 | 3/3 | 4,283 | 5,276 | 35 s | 39 s |
| Chess knight | 3/3 | 3/3 | 8,433 | 12,934 | 134 s | 194 s |

Tokens are the average output tokens per try. Times are the middle of three tries, except green's bolt.
In total green agents wrote 81,893 tokens and Blender agents 126,146, which is 35% fewer.

## What it shows about green

- 17 of 18 green tries generated their JSON with a Python script. In the easy test it was 3 of 10.
- green has no helix. The bolts were stacks of 260 to 697 thin slices, and building them was very slow:
  the third bolt's file takes 16.5 s in draft detail, and the first bolt's draft build took about 3.5 minutes.
- green has no text. The letters were drawn as outlines by hand.

## Limits

- Everything passed, so the test cannot say which tool is more reliable.
- Times are rough: up to 16 agents shared one computer, and the slow bolt build slowed others down.
- The knight's checks cover size, base, symmetry and being one solid. Looks were judged by one Claude
  model from one picture, without knowing the tool: Blender 1st, 3rd, 4th; green 2nd, 5th, 6th.
  All six were recognisable as knights.
- One green agent (elbow 3) listed the project folder's file names, against its rules. It opened nothing there.
- One model (Sonnet) was tested.
## After this test: green v0.2

Added because of these results: threads, coils, gears, text, walls, arcs and rounded corners in outlines,
bends in tubes, boxes with rounded upright edges, and formulas in place of numbers.
Models with many parts also build faster: the first bolt's file went from about 3.5 minutes to 11 seconds,
and the third's from 16.5 to 2 seconds, with the same volume.

The five mechanical objects were rebuilt by hand in plain JSON, in `plain/`. All five pass the same scorer.
The bolt is 320 bytes of JSON; the agents' bolts were 126,000 to 456,000 bytes. A knight from the test also still passes.

This does not show that agents will now manage without Python. That needs fresh agents, and ideally
some new objects too, because v0.2 was designed after seeing these six.
