# Handoff: furnishing RadDead's interiors (26 Dec 2026)

Read in this order: `CLAUDE.md` (project rules), `docs/interiors/TASK.md` (the full request, word for word),
this file, `docs/interiors/BRIEF.md` (how to build furniture), `docs/interiors/WORKLOG.md`.

## Where things are
- Work folder: `C:\Github\Raddead\rd3-interiors`, branch `interiors`. **Everything is uncommitted**: never run
  `git reset`, `git clean`, `git checkout .` or `git stash` here. Wans commits; do not commit or push.
- `C:\Github\Raddead\rd3-mapveh` must stay: its `target` folder holds the Python used here (numpy, scipy, pillow, cv2)
  and the Rust build files, and `check.py before` reads its map.
- Do not touch the other `rd3-*` folders: other chats work there.
- Blender file: `C:\Github\Raddead\Map build\raddead_map.blend` (the old island; not changed so far).
- Python: `C:\Github\Raddead\rd3-mapveh\target\pyenv\Scripts\python.exe` (called `python` below).

## What each script does
| File | What |
|---|---|
| `tools/interiors/common.py` | `Space`, `Area`, `Furnish`: the shared tools |
| `prison_plan.py`, `prison.py`, `prison_cells.py`, `prison_support.py` | Prison floor plan and its rooms |
| `compound.py` | Everything inside the walls |
| `houses.py` | R2 houses, R3 shops, concrete blocks, farmhouses |
| `civic.py` | Public buildings: each has a function listed in `MAKERS` |
| `check.py`, `render.py` | Measure and draw, without the game |
| `to_blender.py` | Adds the finished interiors to the Blender file |
| `tools/furnish.py` | Places it all in the map; a step of `tools/build_map.py` |

## State, measured 26 Dec 2026 with check.py
| Part | Result | Left |
|---|---|---|
| Prison | all pass, 38,554 of 40,000 triangles, 393 colliders | A last look at the support rooms |
| Compound | all pass | Look at the west ring road and the graveyard fence; confirm the ways in (its builder reported three) |
| Houses, shops, blocks, farmhouses | all pass, 4 warnings | See "Known problems" |
| `civic.py`: hospital, clinic, police, police post, fire, fire post | all pass, and walks find their way | A look at the pictures |
| Not started | - | `Svc_town_hall`, `Svc_bus_station`, `Svc_school`, `Svc_post_office`, `Svc_library`, `Svc_supermarket`, `Svc_substation`, `Svc_waterworks`, `Rs_palm_lodge`, `Rs_seaview_tower`, `Rs_villa`, `Lm_terminal`. (`Svc_fuel` already passed.) |

"All pass" covers only what a script contains: it says nothing about buildings that are not in it yet.

## Known problems
- Shop R3_A: two boxes near a doorway at (2.7, -0.2) give warnings. Find out whether they are the old stairs.
- The houses builder's last notes, not confirmed: one building's walk seems to enter at the opposite corner (a wrong yaw?),
  and an R3_A wall has an upside-down collider over a door (base 2.25, top 2.19). A scan of the finished areas found
  no upside-down box, so look at how the R3_A wall is made.
- The map files in this folder (`map_kit.glb`, `terrain/*.csv`) come from an early test with an EMPTY prison.
  They are not finished. Rebuild before testing or committing.

## What to do next
1. Finish `civic.py` (list above). Fix the known problems.
2. `python tools/build_map.py` (about 2 minutes). `furnish.py` stops with an error if any room cannot be reached.
3. `cargo test --locked -p zs_core --test buildings`, then all of `zs_core` and `zs_game`.
4. "After" pictures: `docs/interiors/shots/<name>_after_top.png` and `_after_room.png`, same names as the "before" ones.
   Pictures and a speed check in the game: `RADDEAD_HANDOFF.md`, section 5. Prison centre: x 81.63, z 1254.56; cell house z 1206.56.
5. Judge every building and area against TASK.md in `docs/interiors/JUDGE.md` (PASS or FAIL with reasons), by a separate agent
   that built none of it. Fix each FAIL and judge again until all pass.
6. Blender: run `to_blender.py` (commands below). It copies the .blend to a dated backup before saving. Tested on a scratch copy, before a
   fix for the three concrete blocks, which came out empty; the fix itself is not tested. Test on a copy first.
   Also copy `tools/map_export/interior_furniture.json` into `Map build` as a NEW file; keep `furniture_colliders.json`.
7. Credits in `CREDITS.md`, `crates/zs_game/src/credits.rs` and `ASSETS.md` (list below). Add a line or two to `docs/progress.md`.
8. Final report as TASK.md asks. The loot chat (`rd3-loot`) must rerun its own `tools/build_loot_spawns.py` after the map changes; that script is not in this folder.

## Commands (PowerShell, from the work folder)
```powershell
$py = "C:\Github\Raddead\rd3-mapveh\target\pyenv\Scripts\python.exe"
$env:CARGO_TARGET_DIR = "C:\Github\Raddead\rd3-mapveh\target"; $env:CARGO_BUILD_JOBS = "4"; $env:CARGO_PROFILE_DEV_DEBUG = "0"
& $py tools\interiors\check.py civic                              # or prison, compound, houses
& $py tools\interiors\render.py civic Svc_police --sheet target\police.png
& $py tools\interiors\render.py prison prison_1 --eye "-8.5,4.7,1.5,-95,-8" target\dayroom.png   # u, eye height, v, yaw, pitch
& $py tools\build_map.py
cargo test --locked -p zs_core --test buildings
$blender = "C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
& $blender -b "C:\Github\Raddead\Map build\raddead_map.blend" --factory-startup -P tools\interiors\to_blender.py -- C:\Github\Raddead\rd3-interiors\target\test.blend   # to a copy
& $blender -b "C:\Github\Raddead\Map build\raddead_map.blend" --factory-startup -P tools\interiors\to_blender.py   # the real file
```
Prison floors are at 0.06, 3.06 and 6.06 m; an eye is about 1.65 m above that.

## Downloaded models used so far (authors and links: ASSETS.md)
- Kenney, Furniture Kit, CC0: basin, bin, carton_open, coffee_machine, computer_screen, lamp_table, microwave, plant, armchair, bear, sofa, radio.
- CC-BY 3.0, credit required: toolbox (jeremy), generator (KolosStudios), pallet (J-Toastie).
- Everything else is our own low-poly work or was already in the game. None of this is in the credits yet.

## Decisions already made
- The prison is not in `rd3-buildings` or the Blender file: scripts make it (`tools/world_landmarks.py`, `landmarks.py`, `world_scenes.py`).
- The empty cell house got a real floor plan: 23 cells, 6 solitary cells and the support rooms, on three floors.
- No cell is locked, so every room can be reached.
- Interiors are drawn to 40 m (`map_visuals.rs`); it was 80 m on phones and 120 m on PC.
- Public buildings, resorts and the airport terminal were added to the scope.
- Quaternius models are not used: the maker's licence page did not allow passing the files on.

## Rules that are easy to miss
- Never edit `map_kit.glb`, `map_roads.glb` or `terrain/map_*.csv` by hand: change the script and rebuild.
- No new dependencies without asking. `tools/build_apk.ps1` can install tools and touches a connected phone: ask first.
- Never create a folder called "Claude outputs". Never use the audio in the old `../RadDead`.
- Read `docs/decisions.md` before changing the look.
- Not checked by anyone yet: the furniture inside the game, its dark lighting, and speed on a phone.
