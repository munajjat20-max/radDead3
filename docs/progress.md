# Progress

Newest first. One or two lines each.

- 2026-12-27: Phase 2 map upgrade: smoothed roads (`13% -> 9%` steepest grade, 6 river bridges, short-segment fix in `tools/road_lines.py`), expanded island (`1,441 -> 1,738` buildings, wider house pads), increased debris/cars (`6,553` rubble, `95` pile-ups, `110` barricades, `288` cars, `659` litter), and stronger facade weathering (`tools/world_variants.py`).
- 2026-12-27: Interiors overhaul complete across 89 areas (prison, compound, houses, and 18 civic/resort/terminal buildings) in `tools/interiors/` and `tools/furnish.py`; `map_kit.glb` (133,910 tris), `raddead_map.blend`, and `interior_furniture.json` updated.
- 2026-12-24: Seven new places on the same island (Riverside, North Moor, South Point, Highcliff, East Farms, West Cove, Eastmoor), the roads to them (`PLACES`, `ROADS` in `tools/rework_map.py`) and painted road lines (`tools/road_lines.py`).
- 2026-12-25: More public buildings (police, fire, school, library, post office, town hall, bus station and more: `tools/add_civic.py`) and 65 bus stops (`tools/bus_stops.py`). A map rebuild no longer puts grass on roads or lifts beach props.
- 2026-12-24: Vehicles reworked: springs, tyres, gears, crashes and shoving in `zs_core/src/vehicle.rs` (tests in `tests/vehicles.rs`); 20 shaped models in `zs_game/src/vehicle_mesh/`. Headlamps glow but light nothing. The soldier rides the motorcycles (`fp_rig::ride`, seats in `vehicle_mesh/bike.rs`); both feet stay on the rests when stopped.
- 2026-12-24: Water works in the game: wading, swimming, diving (crouch) in murky water, air, splashes, sinking things; zombies keep out of deep water. Rules in `zs_core::water` and `movement`, effects in `water_fx.rs`.
- 2026-12-24: The five river crossings are real bridges (`tools/bridges.py`, `Br_` models). `map_decks.csv` lists the decks; `zs_core/tests/bridges.rs` crosses them all. `make_sounds.py` now makes 254 sounds.
- 2026-12-24: Four new zombies: crawler, screamer, bloater and riot. Rules in `zs_core/src/{crawl,special}.rs`, shown by `special_zombies.rs`, models by `tools/build_zombies.py`.
  Pictures of one kind: `RADDEAD_KINDS=crawler:4,riot:15` with `RADDEAD_EYES` and `RADDEAD_SHOTS`.
- 2026-12-24: `tools/make_sounds.py` makes 236 sounds of our own. They replaced the ElevenLabs ones, so `assets/audio` may now be committed.
- 2026-12-24: Added `CLAUDE.md`, these docs, and the `explorer` and `checker` agents. No game code changed.
- 2026-12-24: Zombies are posed in one place: `zs_core/zombie_pose.rs` works out the whole body (planted feet, swings, flinches, falls) and `zs_game/zombie_motion.rs` shows it. The berserker uses it too, so its baked clips now only move its fingers. A kind with its own pose carries `OwnPose`. A blow lands only when the shown hand or teeth reach the player (`attack::Blows`).
- 2026-12-24: Large update to towns, nature, guns, animation and speed. Short version: [update](2026-12-24-swarm-update.md). Full version and next steps: [handoff](../RADDEAD_HANDOFF.md).
- 2026-12-17: Island rework and vehicles. Plan and open tasks: [island work split](2026-12-16-island-work-split.md).
