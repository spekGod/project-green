# green 0.1 against Blender 5.3.1 scripts

23 December 2026. Twenty fresh Claude Sonnet agents, one per object and tool, one try each. Same instructions apart from the tool. The specs and scorer were fixed before any agent ran, and the scorer uses no green code.

![Top row: green. Bottom row: Blender.](results.png)

| object | passed: green / Blender | output tokens: green / Blender | seconds: green / Blender |
|---|---|---|---|
| plate | yes / yes | 2131 / 2120 | 19.7 / 19.0 |
| mug | yes / yes | 1471 / 4635 | 17.9 / 35.5 |
| box | yes / yes | 1682 / 3169 | 22.8 / 26.5 |
| bracket | yes / yes | 1508 / 2443 | 18.0 / 20.7 |
| nut | yes / yes | 1191 / 2889 | 17.2 / 22.2 |
| gear | yes / yes | 1237 / 3015 | 20.1 / 23.0 |
| vase | yes / yes | 2883 / 3634 | 161.0 (stalled) / 29.4 |
| stool | yes / yes | 1808 / 4553 | 19.0 / 34.4 |
| duck | yes / yes | 1975 / 7076 | 20.1 / 57.7 |
| spring | yes / yes | 1078 / 2576 | 30.8 / 21.7 |

- Quality: a tie, 10 out of 10 each.
- Output tokens: 17,000 against 36,100, or 53% fewer with green.
- Time over the nine objects without the vase: 20.6 against 29.0 seconds on average, or 29% less with green.
- Text read by the agents grew by about the same amount on both sides, because green agents had to read the guide.
- The green vase agent ran a stray `cat` command that waited for input until it timed out. Its model was already saved. The stall was not caused by green, but its time is left out.

## What it does not show

- One try per object is too few to compare reliability, and every model passed, so the objects were too easy to separate the tools on quality.
- Only one model, Sonnet, was tested.

## Main weakness found

Three of the ten green agents (box, gear, spring) wrote Python to generate their JSON, which is what green is meant to avoid. The format has no box with only its upright edges rounded, no coil, and no easy way to write round or toothed outlines.
