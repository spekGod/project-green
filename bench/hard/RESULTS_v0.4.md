# Harder test, third run: green v0.4

23 December 2026. All nine objects again with green v0.4.0: same wording, same specs, same scorers.
Three tries each, 27 fresh Sonnet agents. Specs, scorers and green were frozen before any agent ran.
Blender was not run again; its numbers come from the first run ([RESULTS.md](RESULTS.md)).

![Try 2 of each object, plus the third knight](results_v0.4.png)

## Result

All 27 models passed.

| Object | Passed | Blender tokens | v0.1 tokens | v0.2 tokens | v0.4 tokens | v0.4 time |
|---|---|---|---|---|---|---|
| Pipe elbow | 3/3 | 4,625 | 2,358 | 1,818 | 1,923 | 20, 23, 24 s |
| Print-in-place hinge | 3/3 | 7,702 | 3,217 | 3,011 | 3,253 | 26, 28, 29 s |
| Threaded bolt | 3/3 | 6,199 | 6,034 | 3,530 | 1,955 | 21, 21, 27 s |
| Impeller | 3/3 | 5,312 | 2,973 | 2,158 | 1,896 | 18, 21, 21 s |
| Nameplate with text | 3/3 | 5,276 | 4,283 | 1,792 | 1,565 | 15, 17, 20 s |
| Chess knight | 3/3 | 12,934 | 8,433 | 10,664 | 10,147 | 84, 141, 194 s |
| Screw cap | 3/3 | | | 5,373 | 2,963 | 27, 30, 37 s |
| Spiral staircase | 3/3 | | | 2,035 | 2,047 | 20, 20, 22 s |
| Bent phone stand | 3/3 | | | 2,470 | 3,108 | 28, 30, 36 s |

Tokens are the average output tokens per try.

| Total tokens | Blender | v0.1 | v0.2 | v0.4 |
|---|---|---|---|---|
| Six objects, 18 tries | 126,146 | 81,893 | 68,916 | 62,219 |
| All nine objects, 27 tries | | | 98,550 | 86,574 |

On the six objects made with both tools, v0.4 agents wrote 51% fewer tokens than Blender agents.
Against v0.2 they wrote 10% fewer on those six, and 12% fewer on all nine.

- The bolt and the cap improved most, by 45% each. Those agents used to write Python to check their threads.
- The stand rose by 26%, the hinge by 8% and the elbow by 6%. The staircase did not change.
- With three tries each, small differences for a single object may be chance.

## Scripts

| | v0.1, six objects | v0.2, nine objects | v0.4, nine objects |
|---|---|---|---|
| First JSON written by a script | 16 of 18 | 2 of 27 | 0 of 27 |
| A script wrote or edited the model at any point | 17 of 18 | 5 of 27 | 2 of 27 |
| Any script at all | 17 of 18 | 13 of 27 | 2 of 27 |

- A script here means Python, awk or similar. Both v0.4 cases were knights that were first written by hand:
  one was then edited with Python and one with awk.
- One stand agent also ran an empty Python command that did nothing. It is not counted.
- 25 of 27 agents used `green measure`. The other two made knights.
- All three staircases used the new climbing ring, each in under 500 bytes of JSON.
  With v0.2, two agents wrote all twelve steps by hand and one used a Python loop.

Counted from the agents' logs with `usage.py`, then read by hand.

## Limits

- **The guide gave the staircase away.** Its example of a climbing ring uses 12 copies, 30 degrees and 5 mm,
  which are exactly this staircase's numbers. The three staircases show that agents find and use the pattern,
  not that they would work it out for a different one.
- `measure` and the climbing ring were added because of these same objects. No object here was new to green v0.4.
- Everything passed again, so the test does not show where green breaks.
- Blender was run once, earlier the same day, and only on the first six objects.
- Up to nine agents shared one computer, so times are rough.
- Some agents broke the rule to stay in their own folder. Two caps and one knight kept temporary files one level up,
  one impeller agent listed the names of neighbouring folders, and one stand agent listed the names in green's own folder.
  None opened another agent's model or green's files.
- The knights' looks were not judged.
- One model (Sonnet) was tested, by the author of green.
