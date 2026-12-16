# RadDead island: Sonnet / Opus work split

> **Update, after the concept-map rework (same day).** The map now follows the concept picture
> (`tools/concept.py`; rebuild with `python tools/rework_map.py && python tools/map_windows.py`).
> Done since this plan: the broken tree meshes and the stale `map_brick.csv`, the road tunnel,
> the runway and helipad, the prison wall, harbour jetties. Still open: hospital, clinic, police,
> fire and fuel station models, port cranes and containers, quarry dressing. The concept shows a
> fourth clinic (Central); the report allows three. Parts below that describe the old layout are out of date.

Spec: `RadDead_Master_Island_Development_Report_v2_Blender_Assets.docx`. This is a split with order and done-checks, not a step-by-step plan. Each Opus task writes its own detailed plan before code.

## Where the game is today (checked in the repo)

| Area | Today | Report wants |
|---|---|---|
| Buildings | 392, tallest 7.2 m | 3 and 4 to 6 storey blocks, landmarks |
| Services | no hospital, clinic, police, fire, prison or fuel models | 1 hospital, 3 clinics, 2 police, 1 prison, 1+ fire, several fuel |
| Trees | **Broken:** each of the 5 tree meshes is a whole scattered forest, nearest point about 1.5 km from its own origin. 30,153 placements draw it, so placed trees should not appear where they stand, though their trunks still block | better shapes, several families, LOD |
| Grass | 10,027 clumps on the whole 5 km island, drawn to 40 m on phone | continuous cover |
| Water | one level for sea, rivers and lakes | mountain lake, waterfalls |
| Tunnel | none; ground is a single height per point | walkable tunnel with lights and collision |
| Streaming | 128 m squares, shared meshes, range per kind | keep and extend |

## Rules for both models

- Read this file and only the files your task names. Do not re-audit the project.
- `tools/rework_map.py` rebuilds placements from `tools/map_export/before_rework/`. A hand edit to `map_instances.csv` or `map_solids.csv` is lost on the next run, so put new placements in the script.
- New asset or placement: run `python tools/map_windows.py`, then `cargo test -p zs_core` (the building test walks into every building).
- Models: glTF, 1 unit = 1 m, Y up. Pure logic goes in `zs_core` with tests; `zs_game` stays thin.
- No new dependencies. No loot, missions or combat changes.
- Another session appears to be editing this repo today. Re-read a file before editing it.

## Sonnet (follows an existing pattern)

| # | Task | Done when | Needs |
|---|---|---|---|
| S0 | Re-run `tools/map_windows.py` so `map_brick.csv` matches the new positions; add a test | every brick box is within 1 m of a building (now: median 181 m off) | none |
| S1 | **Urgent.** Replace the 5 broken tree meshes with one simple centred tree each, same names, in `map_kit.glb` | every tree vertex within 15 m of the mesh origin (test); trees visible at their trunks in game | none |
| S2 | Baseline: new town positions in `tools/shot_tour.csv`, screenshots, frame time on the phone in City, forest, open field | numbers and shots saved in `docs/` | user's phone |
| S3 | Tree meshes: tall tropical, jungle, woodland, sapling, coastal, dead (Blender, `vegetation-artist`) | in `map_kit.glb`, trunk-only collision, tris no higher than today's kind it replaces | none |
| S4 | Grass, fern, weed and dry-grass clumps (`vegetation-artist`) | 6 meshes, under 150 tris each | none |
| S5 | Rocks, boulders, clusters, logs and their placement (`environment-artist`) | placed by the script, none on roads or in buildings | none |
| S6 | Building variants from the O4 kit: 3 two-storey, 2 three-storey, 2 four-to-six-storey, shops, warehouses | building test passes on every one | O4 |
| S7 | Landmarks: hospital, clinic, police, fire station, prison, fuel station (`prop-artist`, `apocalypse-worlds`) | building test passes | O4 |
| S8 | Place services and points of interest in the script | asserts: hospital 1, clinic 3, police 2, prison 1, fire >= 1, fuel >= 6 | O3, S7 |
| S9 | Port: containers, cranes, docks, boats, trucks | placed on the west coast, roads reach it | O3 |
| S10 | Bridge models over today's flat decks, signs, guardrails, streetlights, culverts | road-walk check: 0 blocked points | O3 |
| S11 | Story props: broken fences, wrecks, debris, farm gear (`set-dressing`) | placed by the script | S8 |
| S12 | Asset manifest, before/after shots, known limits | matches report section 19 | last |

## Opus (engine, design, or risky)

| # | Task | Why it is hard | Done when | Needs |
|---|---|---|---|---|
| O1 | Grass cover made around the player at run time from the terrain splat map and a fixed seed, not from CSV | millions of clumps cannot be stored; phone overdraw | none on road, building, water or steep rock; same seed gives same grass; frame time measured | S2, S4 |
| O2 | Far trees: cheap LOD with Bevy `VisibilityRange` | forests vanish at 140 m, and a longer range costs frames | forest visible to the fog edge; frame time no worse than baseline | S1, S2, S3 |
| O3 | Geography plan: City A, City B, port, three villages, prison, airstrip, quarry, roads, in `rework_map.py` | every placement task depends on it | top-down image approved by the user | decisions below |
| O4 | Modular building kit and the first three-storey block with stairs, windows and collision | sets the pattern S6 and S7 copy | player walks to every floor in a test and in game | none |
| O5 | Water at more than one level: streams, forest and mountain lakes, ponds, waterfalls | `zs_core/src/water.rs` assumes one level; depth, shore sound and drawing read it | lake above sea level draws and wades correctly | O3 |
| O6 | Mountain tunnel: hole in terrain, floor and wall solids, lights, portals | ground is one height per point; walking, zombie routes and bullets all read it | player and zombie walk through both ways | O3, tunnel endpoints |
| O7 | Final validation and frame-time comparison, review of Sonnet's work | judgement | report section 18 ticked, with numbers | all |

## Order

1. S0, S1, S2
2. O4, O3 (in parallel); S3, S4, S5
3. S6, S7, then S8, S9, S10
4. O1, O2
5. O5, O6
6. S11, O7, S12

## Decisions needed from Wans

1. **Tunnel endpoints.** The red-circled map the report refers to was not attached.
2. **Base terrain.** Recommended: keep today's reworked terrain (same coastline, City already central-west). The other choice is restoring the old terrain and redoing the placements.
3. **Water above sea level.** Recommended: ship sea-level streams and ponds first, do O5 last.

## Research notes

- Unity's terrain "paint holes" and the older trick of covering the entrance with a portal model both point to the same tunnel method: cut the terrain at each mouth, then give the inside its own floor and walls.
- PUBG's team added points of interest and a river to Erangel during development to widen how players move; here the port, prison and quarry should each sit where a road or river gives more than one way in.
