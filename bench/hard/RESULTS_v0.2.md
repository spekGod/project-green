# Harder test, second run: green v0.2

The latest results are in [RESULTS_v0.4.md](RESULTS_v0.4.md).

23 December 2026. The same six objects with the same wording and scorer, plus three new objects
(`specs_new.json`, `score_new.py`). Three tries each, 27 fresh Sonnet agents, all with green v0.2.
Specs, scorers and green were frozen before any agent ran. Blender was not run again.
`results_v0.2.png` shows one or two tries of each object.

## Result

All 27 models passed.

| Object | Passed | v0.1 tokens | v0.2 tokens | v0.2 time |
|---|---|---|---|---|
| Pipe elbow | 3/3 | 2,358 | 1,818 | 22, 23 s |
| Print-in-place hinge | 3/3 | 3,217 | 3,011 | 25, 25 s |
| Threaded bolt | 3/3 | 6,034 | 3,530 | 32 s |
| Impeller | 3/3 | 2,973 | 2,158 | 23, 27 s |
| Nameplate with text | 3/3 | 4,283 | 1,792 | 17, 17, 23 s |
| Chess knight | 3/3 | 8,433 | 10,664 | 105, 121 s |
| Screw cap (new) | 3/3 | | 5,373 | 53, 179 s |
| Spiral staircase (new) | 3/3 | | 2,035 | 22, 24 s |
| Bent phone stand (new) | 3/3 | | 2,470 | 25, 28 s |

Tokens are the average output tokens per try. Times leave out tries that a usage limit interrupted.
Over the six old objects: 68,916 tokens, against 81,893 with v0.1 (16% fewer) and 126,146 with Blender (45% fewer).

## Python

| Tries | v0.1, six objects | v0.2, six objects | v0.2, three new objects |
|---|---|---|---|
| First JSON written by Python | 16 of 18 | 1 of 18 | 1 of 9 |
| Python wrote or edited the model at any point | 17 of 18 | 4 of 18 | 1 of 9 |
| Any Python at all | 17 of 18 | 9 of 18 | 4 of 9 |

- The knights were first written by hand, then changed with Python edits.
- Eight agents (all bolts, all caps, a hinge, an impeller) used Python only to check their model:
  the thread's radius, the bore, or the slope. green has no command that measures at a chosen place.
- One hinge and one staircase used a Python loop for the repeated parts.
  Two staircases wrote all twelve steps out by hand, because no pattern turns and climbs at once.

Counted from the agents' logs with `usage.py`, then read by hand.

## Limits

- v0.2 was designed after seeing the six old objects. The three new ones were written by the same author as green.
- Everything passed, so the test does not show where green breaks.
- A usage limit stopped nine agents partway. They were resumed with their work intact.
- Two agents (elbow 2, impeller 1) listed the names of neighbouring folders, against their rules. Neither opened one.
- The knights' looks were not judged blind this time.
- One model (Sonnet) was tested.

## After this test: green v0.3 on the bolt and cap

v0.3 added `green measure`. Six fresh Sonnet agents, three tries each at the bolt and the cap,
the two objects where every v0.2 agent had used Python. Same wording and scorers, frozen again.

| | v0.2 | v0.3 |
|---|---|---|
| Passed | 6 of 6 | 6 of 6 |
| Used Python for anything | 6 of 6 | 0 of 6 |
| Used `green measure` | | 6 of 6 |
| Tokens per bolt | 3,530 | 2,465 |
| Tokens per cap | 5,373 | 3,338 |
| Time, bolt | 32 s (one try) | 26, 27, 28 s |
| Time, cap | 53, 179 s | 34, 37, 42 s |

Tokens fell by 35% over the six tries. Times for v0.2 leave out interrupted tries.

- Two cap agents placed the thread 2 mm too low, saw it by measuring before their first build, and fixed it.
- Fault found: exactly where two parts touch, measure reports solid material as empty, with a note.
  All three bolt agents asked at z = 14, where the shank meets the thread, and added overlap that was not needed.
  The bolts still passed. Fixed in v0.3.1, where the same question gives solid material.
  The same fault made `thinnest` miss thin walls built from two touching parts; that is fixed too.
- One cap agent wrote a range without a step (`z=0:14.9`) and had to ask again.
- Six tries at two objects is a small test, and both objects were the reason for the new command.
