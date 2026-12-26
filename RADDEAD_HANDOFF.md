# RadDead handoff for Claude Code (24 Dec 2026)

RadDead is a first-person bodycam zombie survival game for Android, written in Rust with Bevy 0.16.
This file lists what the last session changed, why, where it is, and what is still open.

**Work in:** `C:\Github\Raddead\radDead3` (clone of github.com/munajjat20-max/radDead3)
**State:** the changes sit in that folder **uncommitted**, on top of commit `3e6244d`. Nothing was pushed.
**Checked:** the PC build compiles, all 388 tests pass, and screenshots of the running game were looked at.
**Not checked:** the Android build, and anything on a real phone.

---

## 1. Do these first

1. **Sounds: done, do not copy the old ones back.** `assets\audio` now holds our own sounds, made by `tools\make_sounds.py`, and is in Git.
   - The `audio` folder in the old `RadDead` copy is ElevenLabs. It must never go into this public repo.
2. **Delete four files nothing uses any more:**
   - `crates\zs_game\assets\models\wpn_p90.glb`
   - `crates\zs_game\assets\models\wpn_p90_mag.glb`
   - `crates\zs_game\assets\terrain\terrain_atlas.png`
   - `crates\zs_game\assets\terrain\terrain_dirt_normal.png`
3. **Run the tests:** `cargo test -p zs_core` and `cargo test -p zs_game`
4. **Build the APK:** `powershell -ExecutionPolicy Bypass -File tools\build_apk.ps1`. The result goes to `C:\Github\Raddead\Apk build radDead\RadDead.apk`. Fix any Android-only compile errors.
5. **Test on the phone** (list in section 7). Wans commits with GitHub Desktop: do not commit or push unless he asks.

---

## 2. Folders

| Folder | What it is |
|---|---|
| `C:\Github\Raddead\radDead3` | **Current project. Work here.** |
| `C:\Github\Raddead\RadDead` | Older copy, without vehicles or this update. Its `audio` folder is ElevenLabs: do not copy it. |
| `C:\Github\Raddead\Apk build radDead` | Built APKs. `RadDead.apk` there is from before this update. |
| `C:\Github\Raddead\Map build` | Older Blender map files and notes |
| `C:\Github\RadDead-Cinematic` | Cutscenes. Separate project, not touched. |

Inside `radDead3`:

| Folder | What it holds |
|---|---|
| `crates\zs_core\src` | Game rules without graphics: movement, guns, holds, reloads, zombies, routes, colliders. Has the tests. |
| `crates\zs_core\tests` | Bigger tests: walking into every building, smooth motion, zombie scenarios |
| `crates\zs_game\src` | The Bevy game: drawing, input, map streaming, menus, sound |
| `crates\zs_game\assets\models` | Guns, soldier, zombies, props |
| `crates\zs_game\assets\models\map` | `map_kit.glb` (one mesh per kind of thing), `map_roads.glb` |
| `crates\zs_game\assets\terrain` | Map placements, colliders, heights, ground textures |
| `crates\zs_game\assets\shaders` | WGSL shaders |
| `tools` | Python scripts that build the map, guns and zombies |
| `tools\map_export\before_rework` | Starting files for the map build |
| `android` | Gradle project for the APK |
| `docs` | Notes. `2026-12-24-swarm-update.md` is the short version of this file. |

---

## 3. What was done and why

### Towns and landmarks
The service buildings and landmarks were plain boxes and many houses were identical.
- Rebuilt: hospital, clinics, police, fire station, fuel stations, prison, port, airport, quarry and town blocks.
- Added pavements, shopfronts, alleys, yards, a clock tower, water towers, and paint variants so neighbours differ.
- Added 17 hand-placed story scenes (barricade, crash, camp, sealed tunnel, triage, last boat and more).
- **Files:** `tools\world_kit.py` (mesh builder), `world_textures.py`, `world_landmarks.py`, `world_props.py`, `world_streets.py`, `world_scenes.py`, `world_variants.py`, `add_blocks.py`, `add_services.py`, `add_landmarks.py`

### Nature, light and air
The ground was flat grey and the woods ended 140 m away.
- Ground with five blended layers, new water with shore and waves, trees that sway, simple far trees up to 640 m on phones.
- A tuned look for day, dusk and night. The film effect used to turn night pictures grey: its white now fades at night.
- **Files:** `terrain.rs`, `terrain\water.rs`, `grass.rs`, `grass\far_trees.rs`, `grass\leaves.rs`, `daynight.rs`, `weather.rs`, `bodycam_film.rs`; shaders `terrain`, `water`, `leaves`, `sky`, `bodycam_film`; `tools\nature_ground.py`, `make_trees.py`, `forests.py`

### Guns and hands
Fingers clipped into guns, and one shared grip did not fit every gun.
- Every finger and palm is fitted to each gun. Ready and aimed, fingers sink in 3 mm at most.
- Sights are centred within 0.1 pixel. The AK got a rear notch and front post, the M4 is dark instead of flat grey.
- The shotgun thumb lies along the stock, so it no longer covers the view.
- `soldier_player.glb` had an empty visor mesh that made the body fail to load in debug builds. Fixed.
- **Files:** `zs_core\src\grip_data.rs` (fitted finger data), `weapon_hold.rs`, `fp_rig.rs`, `tools\gun_parts.py`, `check_grips.py`, `sight_line.py`

### New SMG: Marten 9 (replaces the P90 on key 7)
An original design with a ring rear sight and a hooded post, because the P90 had no iron sights.
- 30 rounds, 19 damage, 0.070 s between shots, 2.4 s reload. About 2,300 triangles with its magazine.
- Separate moving parts: `part_trigger`, `part_bolt` (charging handle) and the magazine.
- It still uses the P90's sounds (`smg_single`, `smg_reload`, `p90_dry_fire`).
- **Files:** `tools\make_marten.py`, `wpn_marten.glb`, `wpn_marten_mag.glb`; numbers in `weapon.rs`, `weapon_hold.rs`, `gun_action.rs`, `grip_data.rs`, `bullets.rs`

### Animation
- A reload per gun, with a different ending when the gun is empty. Long guns lift so the magazine change is on screen.
- Slides, bolts, pump and triggers move. New landing, throwing, draw and swap motion.
- Zombies: smooth blends, own starting phase, steps when turning, stride matched to size.
- **Files:** `zs_core\src\gun_action.rs`, `reload.rs`, `bodycam.rs`, `motion.rs`, `throwable.rs`; `zs_game\src\player.rs`, `weapons.rs`, `throwables.rs`, `zombies.rs`; test `zs_core\tests\continuity.rs`

### Speed
- `build.rs` packs the map CSVs into bytes at compile time, so the game no longer parses them at start.
- Map squares are built on worker threads, nearest first, with a time limit per frame.
- Walls and trunks are found through a grid. At most 4 zombies plan a route per frame. Zombies past 14 m use a light body.
- Glass, foundations, signs, decals and indoor furniture cast no shadows.
- Quality setting (Low, Medium, High) that also sets the 3D picture size: 50, 70 or 100%. Phones start on Medium.
- Developer mode shows the frame rate and writes a log.
- Unused models and compiled-in map data are left out of the APK (`ignoreAssetsPattern` in `android\app\build.gradle`).
- **Files:** `map_visuals.rs`, `map.rs`, `nav_stream.rs`, `mobile.rs`, `perf.rs`, `settings.rs`, `zombies.rs`, `build.rs`; `zs_core\src\placements.rs`, `solid.rs`, `nav.rs`; `tools\make_zombie_lods.py`

Measured on a PC **without a graphics card**, so use these as comparisons, not as phone frame rates:

| | Before | After |
|---|---|---|
| Start until the map is loaded | 3.3 s | 1.2 s |
| City A, running, time per frame | 874 ms | 774 ms |
| City A, by car | 404 ms | 437 ms |
| Forest, running | 644 ms | 612 ms |
| Port, running | 957 ms | 1151 ms |

---

## 4. Rules for changing things

**Map:** never edit `map_kit.glb`, `map_roads.glb` or the `terrain\map_*.csv` files by hand. They are built.
```
pip install numpy scipy pillow
python tools\build_map.py
cargo test -p zs_core --test buildings
```
Change the script for that step, then rebuild (about 2 minutes). New kit models go into `tools\map_export\before_rework\map_kit.glb`.

**Marten 9 model:** edit `tools\make_marten.py`, then run it, then `python tools\gun_parts.py`. If the grip or front end changes shape, the hands must be fitted again. The fitting scripts are not in the repo, so keep those shapes.

**APK assets:** `.csv` and `.bin` files are left out of the APK. Load new ones with `include_bytes!`, not the asset server.

**Design decisions by Wans (keep these):**
- Dark, moody, low-res bodycam look, but never blocky. No crosshair.
- The idle gun points at the middle of the screen. Iron sights line up with the view.
- Pistols: one hand when running, both hands at idle and aim. All other guns: always two hands.
- Weapon handling follows Roblox TTK. The UMP9 hold is the approved reference.
- Island layout and names stay: 1 hospital, 3 clinics, 1 prison. Other public buildings (police, fire, bus, school, town hall and so on) grow with each settlement (`tools/add_civic.py`, `tools/bus_stops.py`; Wans, 24 Dec 2026).
- The app stays under 700 MB. It must run on a OnePlus Ace 6T and a OnePlus Pad 3.
- Public repo: credit every asset in `CREDITS.md` and `credits.rs`, and only use licences that allow it.
- Never create a folder called "Claude outputs" in the repo.

---

## 5. Checking tools (PC only)

PowerShell, from `C:\Github\Raddead\radDead3`. Variables stay set until you close the window.

| Purpose | Set, then run `cargo run -p zs_game` |
|---|---|
| Photos of guns | `$env:RADDEAD_SHOTS="target\shots"; $env:RADDEAD_GUNS="7"; $env:RADDEAD_ROOM="1"` |
| Photos of places | `$env:RADDEAD_SHOTS="target\shots"; $env:RADDEAD_EYES="views.csv"` (each line: `name,x,z,yaw,pitch,hours`) |
| Film a motion | `$env:RADDEAD_ANIM="reload:3,empty:7,sprint:1"; $env:RADDEAD_ANIM_OUT="target\film"; $env:RADDEAD_ROOM="1"` |
| Speed test | `$env:RADDEAD_PERF="target\perf.csv"`, then `python tools\perf_report.py target\perf.csv` |
| Speed with a crowd | The speed test plus `$env:RADDEAD_LOAD="30,10"` (30 living and 10 dead zombies in view) |
| Start at an hour | `$env:RADDEAD_HOUR="19"` |
| Start with the flashlight on | `$env:RADDEAD_LIGHT="1"` |

How zombies stand, chase, crowd and fall, as tables: `cargo run -p zs_core --example zombie_baseline`.

Measure the grips (use `cmd`, because PowerShell's `>` can write a text format Python cannot read):
```
cmd /c "cargo run -q -p zs_core --example dump_holds > holds.json"
python tools\check_grips.py holds.json
```

---

## 6. Known problems

- The port is 10 to 20% slower than before, because it has more detail.
- While the left hand carries a magazine, fingers sink 1 to 2 cm into it on most guns.
- At the ready, the right forearm sinks 1.4 to 2.8 cm into the stock on the AK, M4, shotgun and AWM.
- The Marten 9 reload is shorter than the P90's was (2.4 s, was 3.0 s). Its sound may no longer match.
- `README.md` still describes old hands without a skeleton. That part is out of date.
- `tools\prepare_weapons.py` still mentions the P90. It is an old script that is not part of the normal build.

## 7. Test on the phone

1. Does it install, start and have sound?
2. Turn on developer mode. Write down the frame rate in City A, the port and a forest, on Medium.
3. If it lags, try Low and compare.
4. Key 7 weapon: hold, aim, fire, reload with rounds left and when empty.
5. Night: is it dark but still readable on the phone's screen?
6. Send back the log: `Android\data\com.raddead.game\files\raddead_perf.csv`

---

## 8. Every changed file

Paths are inside `C:\Github\Raddead\radDead3`.

### New
```
crates\zs_core\examples\dump_holds.rs
crates\zs_core\src\grip_data.rs
crates\zs_core\src\gun_action.rs
crates\zs_core\src\placements.rs
crates\zs_core\tests\continuity.rs
crates\zs_game\assets\models\wpn_marten.glb
crates\zs_game\assets\models\wpn_marten_mag.glb
crates\zs_game\assets\shaders\leaves.wgsl
crates\zs_game\assets\shaders\water.wgsl
crates\zs_game\assets\terrain\far_trees.bin
crates\zs_game\assets\terrain\ground_layers.bin
crates\zs_game\assets\terrain\ground_noise.png
crates\zs_game\assets\terrain\land_cover.png
crates\zs_game\build.rs
crates\zs_game\src\anim_shots.rs
crates\zs_game\src\grass\far_trees.rs
crates\zs_game\src\grass\leaves.rs
crates\zs_game\src\perf.rs
crates\zs_game\src\terrain\water.rs
docs\2026-12-24-swarm-update.md
tools\build_map.py
tools\check_grips.py
tools\gun_parts.py
tools\make_marten.py
tools\make_zombie_lods.py
tools\map_export\before_rework\map_kit.glb
tools\nature_ground.py
tools\perf_report.py
tools\world_kit.py
tools\world_landmarks.py
tools\world_props.py
tools\world_scenes.py
tools\world_streets.py
tools\world_textures.py
tools\world_variants.py
```

### Changed
```
CREDITS.md
Cargo.toml
README.md
android\app\build.gradle
crates\zs_core\src\arena.rs
crates\zs_core\src\bodycam.rs
crates\zs_core\src\fp_rig.rs
crates\zs_core\src\lib.rs
crates\zs_core\src\motion.rs
crates\zs_core\src\nav.rs
crates\zs_core\src\reload.rs
crates\zs_core\src\solid.rs
crates\zs_core\src\throwable.rs
crates\zs_core\src\weapon.rs
crates\zs_core\src\weapon_hold.rs
crates\zs_core\src\zombie.rs
crates\zs_game\Cargo.toml
crates\zs_game\assets\models\map\map_kit.glb
crates\zs_game\assets\models\map\map_roads.glb
crates\zs_game\assets\models\soldier\soldier_player.glb
crates\zs_game\assets\models\wpn_ak47.glb
crates\zs_game\assets\models\wpn_ak47_mag.glb
crates\zs_game\assets\models\wpn_awm.glb
crates\zs_game\assets\models\wpn_awm_mag.glb
crates\zs_game\assets\models\wpn_g19.glb
crates\zs_game\assets\models\wpn_g19_mag.glb
crates\zs_game\assets\models\wpn_m1911.glb
crates\zs_game\assets\models\wpn_m1911_mag.glb
crates\zs_game\assets\models\wpn_m4.glb
crates\zs_game\assets\models\wpn_m4_mag.glb
crates\zs_game\assets\models\wpn_shotgun.glb
crates\zs_game\assets\models\wpn_ump9.glb
crates\zs_game\assets\models\wpn_ump9_mag.glb
crates\zs_game\assets\models\zombies\zombie_female_a.glb
crates\zs_game\assets\models\zombies\zombie_female_b.glb
crates\zs_game\assets\models\zombies\zombie_female_c.glb
crates\zs_game\assets\models\zombies\zombie_female_d.glb
crates\zs_game\assets\models\zombies\zombie_female_e.glb
crates\zs_game\assets\models\zombies\zombie_male_a.glb
crates\zs_game\assets\models\zombies\zombie_male_b.glb
crates\zs_game\assets\models\zombies\zombie_male_c.glb
crates\zs_game\assets\models\zombies\zombie_male_d.glb
crates\zs_game\assets\models\zombies\zombie_male_e.glb
crates\zs_game\assets\shaders\bodycam_film.wgsl
crates\zs_game\assets\shaders\sky.wgsl
crates\zs_game\assets\shaders\terrain.wgsl
crates\zs_game\assets\terrain\building_routes.csv
crates\zs_game\assets\terrain\grass_mask.bin
crates\zs_game\assets\terrain\house_interiors.csv
crates\zs_game\assets\terrain\map_brick.csv
crates\zs_game\assets\terrain\map_instances.csv
crates\zs_game\assets\terrain\map_solids.csv
crates\zs_game\assets\terrain\map_windows.csv
crates\zs_game\src\audio.rs
crates\zs_game\src\bodycam_film.rs
crates\zs_game\src\bullets.rs
crates\zs_game\src\credits.rs
crates\zs_game\src\daynight.rs
crates\zs_game\src\dev.rs
crates\zs_game\src\grass.rs
crates\zs_game\src\hud.rs
crates\zs_game\src\lib.rs
crates\zs_game\src\map.rs
crates\zs_game\src\map_visuals.rs
crates\zs_game\src\menu.rs
crates\zs_game\src\mobile.rs
crates\zs_game\src\nav_stream.rs
crates\zs_game\src\player.rs
crates\zs_game\src\settings.rs
crates\zs_game\src\shared.rs
crates\zs_game\src\shots.rs
crates\zs_game\src\terrain.rs
crates\zs_game\src\throwables.rs
crates\zs_game\src\vehicles.rs
crates\zs_game\src\weapons.rs
crates\zs_game\src\weather.rs
crates\zs_game\src\zombies.rs
docs\2026-12-16-island-work-split.md
tools\add_blocks.py
tools\add_landmarks.py
tools\add_services.py
tools\build_soldier_rig.py
tools\forests.py
tools\make_trees.py
tools\map_export\before_rework\written.sha1
tools\map_windows.py
tools\replace_guns.py
tools\resorts.py
tools\rework_map.py
tools\sight_line.py
```

### No longer used (delete by hand, see section 1)
```
crates\zs_game\assets\models\wpn_p90.glb
crates\zs_game\assets\models\wpn_p90_mag.glb
crates\zs_game\assets\terrain\terrain_atlas.png
crates\zs_game\assets\terrain\terrain_dirt_normal.png
```

