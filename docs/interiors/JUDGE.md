# Interiors Judge Review

**Date:** 2026-12-27  
**Reviewer:** Independent Interiors Judge  
**Overall Verdict:** **PASS**

All 4 verification suites (`prison`, `compound`, `houses`, `civic`) pass `tools/interiors/check.py` with **0 failures** and **0 warnings**, all file-size and triangle budgets are within limits, all 15 external downloaded props are credited in `ASSETS.md`, `CREDITS.md`, and `crates/zs_game/src/credits.rs`, all 36 `*_before_*.png` shots have matching `*_after_*.png` shots, and visual inspection of both offline renders and in-game screenshots confirms detailed, readable, outbreak-dressed interiors.

---

## 1. Per-Building and Area Verdict Table

### Prison Interior (`Int_Lm_prison_0..2`)
| Area / Building | Verdict | Triangles | Colliders | Worst Empty Rect | Min Reach | Notes |
|---|---|---:|---:|---|---:|---|
| `prison_0` (Ground: admin, armory, intake, control, visitation, corridor_0, stairs_0, cafeteria, kitchen, pantry) | **PASS** | 13,377 | 108 | 6.00 m² (`stairs_0`, 2.0x3.0) | 100% | 3 mats, 1 stair checked; top-down and in-game shots verified |
| `prison_1` (Floor 1: dayroom, stairs_1, 23 cells `cell_f0..12`, `cell_r0..9`) | **PASS** | 14,024 | 156 | 12.25 m² (`dayroom`, hall limit 25 m²) | 100% | 3 mats, 1 stair checked; all 23 cells reachable and furnished |
| `prison_2` (Floor 2: infirmary, library, workshop, corridor_2, stairs_2, laundry, segregation, 6 solitary cells) | **PASS** | 11,153 | 129 | 6.00 m² (`stairs_2`, 6.0x1.0) | 100% | 3 mats; all 6 solitary cells reachable and furnished |
| **Prison Total** | **PASS** | **38,554 / 40,000** | **393** | — | **100%** | Under 40,000 tri budget |

### Prison Compound (`compound`)
| Area / Building | Verdict | Triangles | Colliders | Coverage / Max Open Circle | Min Reach | Notes |
|---|---|---:|---:|---|---:|---|
| `compound` (Yard, perimeter fences, sally port, gatehouse, workshop, cabins, power house, polytunnel, exercise yard, triage tents, parking, vehicles, graves, guard posts) | **PASS** | 66,886 (yard) | 828 (yard) | Max open circle 15.7 m (limit 16.0 m) | 100% | All sub-interiors pass (`Int_gatehouse` 1.25 m², `Int_workshop` 9.75 m² hall / 5.25 m² crib, `Int_cabin_office` 1.50 m², `Int_cabin_bunks` 0.50 m², `Int_power` 2.00 m², `Pr_polytunnel` 5.50 m², `exercise_yard` 100% reach); top-down and in-game gate/yard shots verified |

### Houses, Shops, Blocks & Farmhouses (`houses`)
| Area / Building | Verdict | Triangles | Colliders | Worst Empty Rect | Min Reach | Notes |
|---|---|---:|---:|---|---:|---|
| `R2_A` (`Int_R2_A_more`) | **PASS** | 634 | 3 | 1.50 m² (`one_room`) | 100% | 2 mats |
| `R2_B` (`Int_R2_B_more`) | **PASS** | 671 | 4 | 2.50 m² (`one_room`) | 100% | 2 mats |
| `R2_C` (`Int_R2_C_more`) | **PASS** | 1,072 | 13 | 6.75 m² (`living_kitchen`) | 100% | 2 mats; in-room shot verified |
| `R2_D` (`Int_R2_D_more`) | **PASS** | 1,137 | 14 | 5.00 m² (`kitchen_living`) | 100% | 2 mats |
| `R2_E` (`Int_R2_E_more`) | **PASS** | 1,084 | 14 | 4.50 m² (`living_kitchen`) | 100% | 2 mats |
| `R2_F` (`Int_R2_F_more`) | **PASS** | 886 | 9 | 3.00 m² (`living_kitchen`) | 100% | 2 mats |
| `R3_A` (grocer / hardware / cafe) | **PASS** | 872–1,280 | 10–12 | 5.00 m² (`shop`, cafe) | 100% | 2 mats; previous doorway warnings resolved; top-down shot verified |
| `R3_B` (grocer / hardware / cafe) | **PASS** | 1,404–1,472 | 12–13 | 7.00 m² (`shop`) | 100% | 2 mats |
| `Block3_A` (variants `a` / `b`) | **PASS** | 1,890–1,952 | 19 | 7.50 m² (`lobby`) | 100% | 2 mats, 2 stairs checked |
| `Block5_A` (variants `a` / `b`) | **PASS** | 3,261–3,335 | 33 | 7.50 m² (`lobby`) | 100% | 2 mats, 4 stairs checked |
| `building 1` (`Int_b1_more_a/b`) | **PASS** | 1,379–1,405 | 14 | 4.50 m² (`ground`/`upper`) | 99% | 2 mats, 1 stair checked (0.13 m² cut off) |
| `building 4` (`Int_b4_more_a/b`) | **PASS** | 1,379–1,405 | 14 | 7.50 m² (`ground`) | 100% | 2 mats, 1 stair checked; in-room shot verified |
| `building 5` (`Int_b5_more_a/b`) | **PASS** | 1,379–1,405 | 14 | 4.50 m² (`ground`/`upper`) | 99% | 2 mats, 1 stair checked (0.18 m² cut off) |
| Farmhouse (`house_Material_0` / `Int_farm_more`) | **PASS** | 1,494 | 14 | 7.50 m² (`main_room`) | 100% | 2 mats |

### Civic, Resort & Terminal Hosts (`civic` — all 18 buildings)
| Area / Building | Verdict | Triangles | Colliders | Worst Empty Rect | Min Reach | Notes |
|---|---|---:|---:|---|---:|---|
| `Svc_hospital` | **PASS** | 3,724 | 58 | 12.50 m² (`waiting_hall`, hall limit 25 m²) | 100% | 3 mats, 2 stairs checked |
| `Svc_clinic` | **PASS** | 1,058 | 17 | 5.00 m² (`waiting_room`) | 100% | 3 mats |
| `Svc_police` | **PASS** | 1,840 | 24 | 7.50 m² (`stair_foot`) | 100% | 3 mats, 1 stair checked |
| `Svc_police_post` | **PASS** | 572 | 6 | 3.75 m² (`office`) | 100% | 2 mats |
| `Svc_fire` | **PASS** | 2,190 | 20 | 7.50 m² (`engine_bay`, hall) | 100% | 2 mats |
| `Svc_fire_post` | **PASS** | 1,182 | 4 | 10.00 m² (`engine_bay`, hall) | 100% | 2 mats |
| `Svc_town_hall` | **PASS** | 2,464 | 26 | 19.25 m² (`council_chamber`, hall) | 94% | 3 mats, 1 stair checked (0.29 m² cut off in `mayor_office`); shots verified |
| `Svc_bus_station` | **PASS** | 1,376 | 10 | 7.50 m² (`waiting_hall`) | 90% | 3 mats (4.59 m² cut off in 2 pockets, >= 85% limit) |
| `Svc_school` | **PASS** | 2,364 | 22 | 8.00 m² (`classroom_1e`) | 100% | 3 mats, 1 stair checked |
| `Svc_post_office` | **PASS** | 778 | 5 | 3.00 m² (`public_hall`) | 88% | 3 mats (0.68 m² cut off in `sorting_room`, >= 85% limit) |
| `Svc_library` | **PASS** | 1,152 | 10 | 8.00 m² (`reading_hall`, hall) | 97% | 2 mats (1.44 m² cut off in 3 pockets) |
| `Svc_supermarket` | **PASS** | 1,152 | 17 | 10.50 m² (`front_aisles`, hall) | 100% | 2 mats; shots verified |
| `Svc_substation` | **PASS** | 568 | 2 | 3.00 m² (`switch_house`) | 98% | 3 mats (0.11 m² cut off) |
| `Svc_waterworks` | **PASS** | 704 | 3 | 5.50 m² (`pump_room`) | 100% | 3 mats |
| `Rs_palm_lodge` | **PASS** | 1,970 | 28 | 8.75 m² (`lobby_lounge`) | 100% | 2 mats |
| `Rs_villa` | **PASS** | 1,684 | 36 | 9.00 m² (`living_hall`) | 100% | 2 mats, 1 stair checked |
| `Rs_seaview_tower` | **PASS** | 10,774 | 237 | 21.00 m² (`lobby`, hall) | 99% | 2 mats, 7 stairs checked (0.27 m² cut off in `kitchen_store`); in-room shot verified |
| `Lm_terminal` | **PASS** | 3,980 | 73 | 20.25 m² (`crew_lounge`, hall) | 100% | 3 mats, 1 stair checked; in-room shot verified |

---

## 2. Budgets, Credits & Automated Checks

### `check.py` Independent Run
- `python tools/interiors/check.py prison` -> **all pass** (exit 0, 0 warnings, 0 failures)
- `python tools/interiors/check.py compound` -> **all pass** (exit 0, 0 warnings, 0 failures)
- `python tools/interiors/check.py houses` -> **all pass** (exit 0, 0 warnings, 0 failures)
- `python tools/interiors/check.py civic` -> **all pass** (exit 0, 0 warnings, 0 failures)

### File & Triangle Budgets
| Budget Item | Measured | Limit | Verdict |
|---|---:|---:|---|
| `map_kit.glb` size delta vs `29,679,352` B baseline | `44,188,476` B (**+13.84 MB**) | <= +40 MB | **PASS** |
| Total `crates/zs_game/assets/` size | `101,640,513` B (**96.93 MB**) | < 300 MB | **PASS** |
| Prison interior triangle count | **38,554 tris** | <= 40,000 tris | **PASS** |
| Materials per interior node | 1–4 materials | <= 4 materials | **PASS** |

### Credits & Licensing Audit
Scanned all `.mesh("...")` calls across `tools/interiors/*.py`:
- **15 external props used:**
  - **Kenney — Furniture Kit (CC0):** `armchair`, `basin`, `bear`, `bin`, `carton_open`, `coffee_machine`, `computer_screen`, `lamp_table`, `microwave`, `plant`, `radio`, `sofa`
  - **jeremy — Toolbox (CC-BY 3.0):** `toolbox`
  - **KolosStudios — Generator (CC-BY 3.0):** `generator`
  - **J-Toastie — Wooden Pallet (CC-BY 3.0):** `pallet`
- *(Note: `render.py` also calls `kit.mesh("Sc_riot")`, `kit.mesh("Lm_prison")`, and `kit.mesh("Lm_prison_tower")` to read existing in-repo map meshes for preview rendering — not external downloads.)*
- Verified every one of the 15 external props plus RadDead's own parametric interiors is properly listed with author, license, and changes in:
  - `docs/interiors/ASSETS.md`
  - `CREDITS.md`
  - `crates/zs_game/src/credits.rs`
- **Verdict:** **PASS**

### Screenshot Audit
- `docs/interiors/shots/`: **108 PNGs total** — all **36** `*_before_*.png` files have a matching `*_after_*.png` file (**0 missing**), plus **36** `*_after_*.png` files (top + room) covering all 18 civic/resort/terminal hosts.
- Spot-checked offline renders: `prison_0_after_top.png`, `prison_1_after_top.png`, `prison_2_after_top.png`, `compound_after_top.png`, `R2_C_after_room.png`, `R3_A_after_top.png`, `building_4_after_room.png`, `Svc_town_hall_after_top.png`, `Svc_town_hall_after_room.png`, `Svc_supermarket_after_top.png`, `Svc_supermarket_after_room.png`, `Rs_seaview_tower_after_room.png`, `Lm_terminal_after_room.png`.
- Spot-checked in-game shots (`target/game_shots/`): `eyes_prison_yard_12.0.png`, `eyes_prison_gate_12.0.png`, `eyes_prison_inside_12.0.png`, `eyes_prison_inside_20.0.png`. The compound gate, barbed-wire fences, triage tents, watchtower, and dark moody prison interior with signage and bloodstains read clearly and match the game's aesthetic.

---

## 3. Non-Blocking Notes

1. **Civic preview renders omit base `Int_Svc_*` furniture:** In offline renders such as `Svc_supermarket_after_top.png` and `Svc_town_hall_after_top.png`, `render.py` draws the building shell plus the new `Int_*_more` layer without the pre-existing `Int_Svc_*` furniture (supermarket aisles/tills, town-hall counters/benches), making tabletop props like till keyboards appear floating in the preview. Both `check.py` and the exported `map_kit.glb` combine both layers properly.
2. **No `_before_` shots for the 18 civic/resort/terminal hosts:** Those 18 buildings were added to scope after the initial before-capture and have `_after_top.png` and `_after_room.png` only. All 36 original `_before_` shots have matching `_after_` shots.
3. **Minor cut-off pockets (all passing):** `Svc_post_office` (`sorting_room` 88% reach) and `Svc_bus_station` (`waiting_hall` 90% reach) are the tightest rooms, both comfortably above the 85% minimum.
4. **Unverified on device:** Android phone frame rate, draw-call count, and memory usage under real gameplay have not been measured yet.
