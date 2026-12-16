# RadDead (sound effects: elevenlabs.io)

First-person zombie survival for Android, written in Rust with Bevy 0.16.

This repo is the fresh start. It currently holds a grey test room for tuning
first-person movement and zombie senses before the real Blender map exists.

## Crates

| Crate | What it holds |
|---|---|
| `zs_core` | Pure game logic with no engine: movement, footstep noise, head bob, sight and hearing, pathfinding and the zombie brain. Fully unit tested. |
| `zs_game` | Thin Bevy shell: window, keyboard and mouse, drawing, debug text. It feeds input to `zs_core` and shows the result. |

## Run the test room

```
cargo run -p zs_game
```

The first build is slow because Bevy compiles with full optimisation. Later builds are fast.

| Key | Action |
|---|---|
| Click | Capture the mouse and look around |
| Esc | Release the mouse |
| W A S D | Move |
| Left Shift | Sprint (louder: zombies hear it from further away) |
| Space | Jump (about 0.8 m; hold to keep hopping). A hard landing makes noise too |
| 1 to 8 | M1911, Glock 19, AK-47, M4, Pump shotgun, AWM sniper, P90, UMP9 (each keeps its own rounds) |
| 0 | Empty hands |
| Left click | Fire (the click that captures the mouse does not fire). The AK, M4, P90 and UMP9 are automatic; the pistols, shotgun and sniper are one shot per pull (the shotgun and sniper are slow). Shots are loud: the AWM carries 120 m, the shotgun 100 m, the AK 90 m, the M1911 45 m |
| Right click (hold) | Look down the sights. The gun and hands slide until the rear and front sight sit on the middle of the screen (there is no crosshair), the view zooms in a little (pistols 66, SMGs 64, shotgun 62, rifles 60, sniper 50, from 80), the mouse turns slower to match, you walk slower and cannot sprint, and the gun sways less. Not while reloading or switching. The AWM sniper has a real scope: a second camera draws a 9 degree zoomed picture into the round lens on the scope (with a fine cross), while the rest of the screen, the gun and the hands stay in the normal view, so you see the world around the scope too |
| R | Reload |

The lamp over each zombie shows what the brain is doing: green idle, yellow
suspicious, orange investigating, red chasing, purple searching, dark red
attacking. The debug text shows each zombie's state, posture and awareness.

Zombies are ten bodies of our own (five men, five women, built by `tools/build_zombies.py`), rolled per zombie into a
walker, brute, sprinter or limper with its own size, weight, speed, lean, head tilt,
arm height, limp, skin shade and starting point in the walk clip. They never stand
inside each other, and a hit with enough momentum behind it (a sprinter into a
standing walker, a brute into anyone) knocks the other one down. It goes limp as a
ragdoll (fifteen points joined by rods, with knees and elbows that only fold the right
way), falls, flops and lies there, then gets up and goes back to chasing. Press **T** to
knock every zombie over and **J** to switch the joint limits and personalities off and on.

Each zombie has one of eight styles of idling, walking and running and one of eight
swings per attack (`zs_core::motion`, `zs_core::attack`), laid over the single walk clip
as joint turns. Idle zombies roam: they stand a few seconds, look about, shuffle to a
spot near where they started, and stand again (`ZombieConfig::roam_*`).

You have a body (torso and legs) and two hands. They come from a free
placeholder mesh with no skeleton, so the hands do not bend; instead each hand
moves as a whole: a small swing when walking, a hard pump with the hands held
lower when sprinting, a lift in the air, a dip on landing, and a lag behind
the view when you turn. The motion rules live in `zs_core/src/viewmodel.rs`.

The guns have the bodycam feel from the master plan: the gun trails behind
when you turn (it keeps pointing where it was, then swings back and
overshoots a little; the AK is heavy and trails furthest, the Glock the least;
it can fall at most about 9 degrees sideways and 6 up or down before it stops),
the camera leans into the turn, the gun drifts more after a sprint until you
catch your breath, every shot shoves the
gun back and lifts the view, the camera bob, the hands and the gun all move in step with your feet (one stride
clock in `PlayerBody::stride_cycle`: they dip together every time a foot lands,
which is also when the footstep noise is made),
guns (keys 1-8: M1911, Glock 19, AK-47, M4, shotgun, AWM sniper, P90, UMP9) come in five classes (pistol, SMG, assault rifle, shotgun, sniper) and every gun in a class is held, carried and aimed the same way (`WeaponClass` in `zs_core/src/weapon.rs`); pistols are held on one hand (like the TTK footage), every other class on two with its muzzle angled in toward the middle of the screen,
while aiming, the mouse slides the sights across the screen and the camera stays still, until the sights are 15 percent of the way from the middle to the left, right or bottom edge, or 10 percent to the top; past that line the camera turns with the mouse and the sights stay on it (`zs_core/src/sway.rs`, tuned by `SwayConfig`, in percent of the half-width of the screen with the middle at 0). A small idle drift, strafe lag and a kick on every shot move them a little too, and the scope picture and the shot ray (`SightRay`) follow the sights, not the camera,
a reload changes the magazine: the left hand leaves the fore-end, takes the magazine out (it is its own model, so it moves with the hand), and puts it back in before returning (`zs_core/src/reload.rs`; the M4 and shotgun models have no magazine part, so the M4 hand only goes to the magwell and the shotgun just dips),
sprinting carries each class its own way (pistols lifted up at the right with the
muzzle up, rifles kept low and tucked in against your chest, the shotgun and sniper
across the chest with the muzzle up, set per class in `WeaponClass::sprint_pose`), with a bouncing stride, and you cannot fire until you slow down, and a reload
dips it. The rules are in `zs_core/src/weapon.rs` and the springs in
`zs_core/src/bodycam.rs`; both are tested. A red REC stamp and the build number
sit in the top right corner.

Things to try: jump and watch your shadow leave the floor, sprint-jump near a
zombie and see it react to the landing, walk quietly past a zombie from behind, sprint near one, make
noise on the far side of the long wall and watch it walk around the east end,
then break line of sight while it chases you.

## Test the logic

```
cargo test -p zs_core
cargo clippy --all-targets -- -D warnings
```

## Check the game by screenshots

A scripted run plays every gun (at the ready, aimed, looking down, fired and through its
reload, plus the soldier seen from outside, crouched and prone) and saves a PNG of each step,
then quits. Hands off the mouse and keyboard while it runs.

```
set RADDEAD_SHOTS=target\shots
set RADDEAD_GUNS=345
set RADDEAD_TOUR=tools\shot_tour.csv
cargo run --release -p zs_game
```

`RADDEAD_GUNS` (optional) limits it to those weapon keys. `RADDEAD_TOUR` (optional) then flies
over every place in the file (`name,x,z`: the 11 settlements and 10 farmhouses) and looks
down a street of each (`tools/shot_tour_new.csv` has the places `tools/grow_island.py` added).
The log prints, for every picture, where each bone was drawn against where the rig solved it.
`RADDEAD_ZOMBIE_TEST=1` first brings the nearest zombie in front of the player and fires the
M4 at it, logging every hit (`ZOMBIE TEST` lines).

`RADDEAD_HOUR=21` starts the game at that hour of the day and `RADDEAD_DAY_MINUTES=2` makes a
whole day and night last two minutes (a day is 30 minutes and starts at 8 in the morning).

## Asset format

Models are glTF binary (`.glb`) in `crates/zs_game/assets/models/`, 1 unit = 1 m,
Y up, character front facing +z (what Blender's glTF export produces).

| File | What it is |
|---|---|
| `soldier/soldier_player.glb` | The player's whole body: the rigged BAMEN soldier (Mixamo skeleton) with its head and neck triangles in `fp_head_*` nodes, drawn only into shadows. Made by `tools/build_soldier_rig.py`, which also writes `zs_core/src/soldier_data.rs` (bone names, bind pose, the grips fitted to every gun, the crouch and prone poses). `zs_core::fp_rig` poses it every frame. |
| `wpn_*.glb`, `wpn_*_mag.glb` | Guns, 1 unit = 1 m, **muzzle toward -z, origin at the spot the shooting hand holds**, and their magazines with the same origin. Made by `tools/prepare_weapons.py` (`--split` cuts the magazines out). Where each gun sits and where the hands go is `zs_core::weapon_hold`; the gun hangs from the soldier's right hand bone. |
| `soldier_arm_*.glb`, `fp_soldier_crouch.glb`, `fp_soldier_prone.glb` | Not drawn any more: the grips and stances `tools/build_soldier_rig.py` fits the skeleton to. Hand space: palm centre at the origin, fingers toward -z. |
| `map/map_kit.glb`, `map/map_roads.glb`, `terrain/map_*.csv` | The island from the map export. After every export run `python tools/grow_island.py`, `python tools/fix_buildings.py`, then `python tools/rebuild_roads.py` (numpy, scipy), then `python tools/restyle_assets.py` (house materials and window trim, car textures), then `python tools/replace_assets.py` (our own street props, rubble and plants): new towns, villages, hamlets, country houses, hills, dips and trees (the export's own files are kept in `tools/map_export/original/`), doors, floors, stairs and colliders for every building, and a connected road network with clean junctions. `cargo test -p zs_core --test buildings` then walks the player into every building. |

## Not built yet

Touch controls and the Android build, bullets that hit things and zombie damage,
gun sounds and muzzle flash, the degraded lens look (grain, vignette, fisheye),
a separate gun camera so guns do not poke into walls, free aim, stairs and
slopes, jumping onto or over obstacles, hit reactions, and the
real map. See the master plan.

Known gaps in the player's hands: the pistols are held by the right hand only; the
left hand should also hold the pistol (and every other gun) while idling and aiming,
then move off screen while running so only one hand shows, as it does now. The pistol
grip still shows some of the fingers clipping into the slide and grip in the game view.
Zombie ragdoll and motion styles are built without a compiler for `zs_game`, so the
joint values may need tuning in the room.
