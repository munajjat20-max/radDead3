# Interiors worklog

Worktree `C:\Github\Raddead\rd3-interiors`, branch `interiors`. Nothing is committed: Wans commits.

| # | Agent | Task | Files it owns | Status |
|---|---|---|---|---|
| 0 | Lead | Floor plan, contract, combining | `tools/interiors/common.py`, `prison_plan.py`, `tools/furnish.py`, `build_map.py`, `world_landmarks.py` | plan done |
| 1 | Research | References, asset shortlist | `RESEARCH.md`, `ASSETS.md` (shortlist) | done |
| 2 | Cell blocks | Cells, dayroom, solitary, intake, stairs | `tools/interiors/prison_cells.py` | done, 33 spaces pass |
| 3 | Prison support | All other prison rooms | `tools/interiors/prison_support.py` | passes, pictures not finished |
| 4 | Compound | Yard and everything inside the walls | `tools/interiors/compound.py`, `riot()` in `world_scenes.py` | passes, last look not finished |
| 5 | Other buildings | R2, R3, R4 blocks, farmhouses | `tools/interiors/houses.py` | passes, see HANDOFF.md |
| 5b | Other buildings, second hand | Public buildings, resorts, airport terminal | `tools/interiors/civic.py` | done, all 18 buildings pass |
| 6 | QA | Measures and pictures | `tools/interiors/check.py`, `render.py` | tools done, final run waiting |
| 7 | Judge | PASS or FAIL per building | `JUDGE.md` | waiting |

## What was found
- The prison is made by scripts in this repo: `world_landmarks.prison_block()` (cell house, 30 x 13 m, 3 floors, 1 stair), `landmarks.sites()` (wall 210 x 180 m, gate on the south side), `world_scenes.riot()` (the yard). It is not in `rd3-buildings` nor in `Map build\raddead_map.blend`, which is the old island.
- R2 houses have furniture (about 9 pieces). R3 shops can be entered but are bare. The R4 blocks can be entered and have stairs, with a table and a shelf or bed per floor.

## Handoffs
- Agent 3: 40 cleaned downloads for `f.mesh(name, u, y, v, yaw)` in `tools/map_export/props/` (front +v at yaw 0; triangles in brackets). Kenney, CC0: stove (336), fridge (238), fridge_small (144), dryer_home (258), microwave (151), coffee_machine (164), kitchen_unit (114), kitchen_sink (316), kitchen_wall_unit (80, hang it), basin (313), toilet (227), bathtub (599), bed_single (212), bed_double (261), sofa (123), armchair (124), chair_padded (178), coffee_table (116), desk (193), drawers (234), bookcase_open (292), lamp_floor (60), lamp_table (60), television_old (280), radio (432), computer_screen (72), laptop (68), books (62), bear (133, a wall trophy on a plaque, not a toy), carton (60), carton_open (60), bin (68), plant (60), coat_stand (185). CC-BY 3.0: locker (511), storage_shelf (96), toolbox (336), generator (478), concrete_barrier (164), pallet (308). Too heavy and skipped: file_cabinet, crt_monitor, cardboard_boxes, pos_machine, open_locker, cot, vending_machine, basketball_hoop. `tone=(r, g, b)` recolours; `stop=False` for small things on tables. Say in your report which ones you use, for the credits.
- Agent 2: `stamp(f, prop, u, y, v, yaw, flip, tip)` in `prison_cells.py` turns, mirrors or tips a prop with its colliders; props `locker`, `crate`, `carton`, `stretcher`, `hose`, `board`, `lamp`, `mop`, `bin_`. No downloads used.

## Completion (2026-12-27)
- Finished the remaining 12 civic, resort, and terminal buildings in `tools/interiors/civic.py` (all 18 buildings complete).
- Fixed `furnish.py` rounding and restored `before_rework`.
- Rebuilt map across 89 areas (133,910 tris). Budgets: `map_kit.glb` 44,188,476 B (+13.84 MB), total assets 96.93 MB.
- Full Rust test suite passed: `zs_core` 378 passed, `buildings` 4/4 passed, `zs_game` 13 passed.
- Generated after-shots, updated `Map build\raddead_map.blend` (backup `raddead_map_backup_2026-12-27.blend`), and copied `interior_furniture.json` to `Map build\`.
- Updated `CREDITS.md`, `crates/zs_game/src/credits.rs`, `docs/interiors/ASSETS.md`, and `docs/progress.md` with the 15 external props used (`12` Kenney Furniture Kit + `3` Poly Pizza CC-BY 3.0) and RadDead's own interiors work.
