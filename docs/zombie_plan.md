# Zombie overhaul: plan (24 Dec 2026)

**Status: approved by Wans on 24 Dec 2026, with upper floors added (Task 3b).** Starting point: `81be270`.

**Goal:** zombies that look good and varied, chase straight, react exactly where they are shot, lose limbs, and still run well on the phone.

**How:** keep the code-driven skeleton (it already plants feet, blends and obeys joint limits). Feed it hand-made clips from Blender, baked into one small table. Extend our own ragdoll instead of adding a physics library. No new dependencies.

---

## 1. Decisions (all approved)

| # | Question | Decided |
|---|---|---|
| 1 | The models already stand upright (hips to neck leans 1 degree). The code bends them. So "upright copies" need no second set of files. | One model, two body carriages: hunched and upright. Saves about 15 MB in the APK and memory. |
| 2 | Two small edits in files you told me not to touch: `bullets.rs` (weapon) must pass the exact part and height of the hit; `hidden_spot` in `map.rs` (map) must move out so spawning can change. | Allow both, about 10 lines plus one moved function. |
| 3 | Zombies cannot follow you upstairs: their route map is flat. Walkable upper floors do exist (hotel, lodge, villas, flats). | **Wans: include upper floors in this job.** See Task 3b. |
| 4 | Sleeping bags do not exist in this game. | Build the 10 m rule with an empty list of safe places, ready for when they do. |
| 5 | Commits. | Small commits on a branch named `zombies`. `main` stays as it is until you say so. |

---

## 2. What I found

### Zombie models
All share one 56-bone skeleton, except the berserker. Heads are at 1.60 m before size changes. All use one 5.8 s idle clip; everything else is posed by code.

| Model | Triangles near / far | File KB | Used by |
|---|---|---|---|
| male_a | 7,284 / 1,456 | 904 | Walker, Limper, Sprinter, Listener, Brute (picked at random) |
| male_b | 7,456 / 1,490 | 932 | same |
| male_c | 7,254 / 1,450 | 892 | same |
| male_d | 7,398 / 1,478 | 918 | same |
| male_e | 7,070 / 1,414 | 878 | same |
| female_a | 8,772 / 1,990 | 1,089 | same |
| female_b | 8,436 / 1,900 | 1,050 | same |
| female_c | 9,002 / 2,156 | 1,123 | same |
| female_d | 8,892 / 1,990 | 1,087 | same |
| female_e | 8,712 / 1,912 | 1,071 | same |
| crawler | 8,574 / 1,714 | 977 | Crawler (own movement code) |
| screamer | 8,934 / 2,022 | 1,119 | Screamer |
| bloater | 8,082 / 1,616 | 988 | Bloater |
| riot | 8,810 / 1,762 | 1,034 | Riot |
| berserker | 3,340 / **none** | 2,670 | Berserker: own 42-bone rig, 17 clips that now only move its fingers |

Five types share the same ten bodies, so you cannot tell a Runner from a Walker by looks.

### Hunch (forward lean from hips to head, 100 zombies per type)
| Type | Idle | Walk | Chase |
|---|---|---|---|
| Walker | 38° | 41° | 51° |
| Sprinter | 43° | 49° | 64° |
| Limper | 38° | 41° | 43° |
| Listener | 38° | 41° | 48° |
| Brute | 41° | 41° | 43° |
| Berserker | 35° | 39° | 47° |
| Screamer | 38° | 41° | 50° |
| Bloater | 38° | 41° | 42° |
| Riot | 38° | 43° | 46° * |

96 to 100% of all poses lean more than 25°. **Every type is hunched.** * Riot is partly straightened later in the drawing code, which this test does not include.

### What is broken now
| Area | Measured or read in the code | Cause |
|---|---|---|
| Chasing | You stand still: 0% off once it has turned. You strafe: over 10° off in 23 to 29% of frames for the Listener, 13 to 18% Berserker and Sprinter, 0 to 6% the rest. | Routes are redone only every 0.5 s or later, so they run to where you were. |
| Speed | Zombies chase at 1.4 m/s; Sprinter 2.1, Berserker 2.2. You walk at 2.2 and sprint at 4.6. | Speed is tied to the old walk clip. |
| Moonwalking | It needs 0.4 s to turn to you from the side and 0.8 s from behind, and slides sideways for the last 0.3 s of that (body and movement up to 67° apart). | It walks as soon as it faces within 69° of the way. |
| Crawler | Needs 1.2 s (side) to 2.5 s (behind) to come round, and crawls away from you first | It turns in a wide arc. |
| Ragdoll | 92 to 98 of 100 bodies end with limbs over 2 cm inside each other, worst 13 to 17 cm | Only 4 distance rules, no body shapes. |
| Ragdoll | 15 to 27% still move after 5 s; Berserker bones under the floor in 80% | Floor is a flat plane; no walls, slopes, steps or other bodies. |
| Hits | 7 zones, 4 ready-made flinches each. A strong hit stops the zombie. | Neck counts as head, hand as arm, foot as leg. |
| Groups | Of 10 chasers, 2 end up inside you (0.3 to 0.4 m) | No places around you, no body for the player. |
| Spawning | Far spots behind your back can be in plain view if you turn; no memory of kills | "Behind you" counts as unseen. |

The overlap test uses simple tube shapes for the limbs, so its numbers are close, not exact.

### Speed, memory and size (PC, RTX 4050 laptop, test build, zombies all in view)
| In view | Frame (median) | Worst frame of each run | Triangles seen + shadow | Zombie posing |
|---|---|---|---|---|
| none | 6.5 ms | 15, 23, 21 ms | 0.27 + 1.39 M | 0 |
| 30 | 7.2 ms | 13, 12, 17 ms | 0.46 + 2.11 M | 0.41 ms |
| 30 + 10 bodies | 7.7 ms | 21, 20, 20 ms | 0.51 + 2.32 M | 0.65 ms |

Three runs each with `RADDEAD_LOAD`, nothing else running, 75 frames a run.

- Memory peak: 716 MB with none, 755 MB with the last case.
- Thinking costs only 0.05 ms. The cost is bones, drawing and **shadows** (+1 M triangles). Slowing distant thinking alone saves almost nothing.
- Assets folder: 78 MB. The only APK is from 4 Dec (118 MB), so the current APK size is unknown.
- **No phone was attached, so phone speed is unknown.** Developer mode already logs it to `raddead_perf.csv`.

### Where the game differs from your design
- "Runner" is called Sprinter. The "light" zombie is the Berserker: 3% of spawns, fast (1.6x) and strong (1.4x), but **heavy** (mass 2.0). There are also Limper, Brute, Crawler, Screamer, Bloater and Riot.
- Corpses last 30 s on PC but **12 s on Android**, with at most **3** there (20 on PC).
- "No unfair respawns where killed" and the sleeping-bag rule are not built.
- There is no separate "roam" state, and "search" only looks left and right on the spot.
- Matches your design: heading to a shot, flash within 15 m, followers, bottles and bricks, bullets needed, knocking over, joint limits, sinking corpses.

---

## 3. What other games do

| Topic | Lesson used here | Source |
|---|---|---|
| Pacing | Intensity rises with damage and near kills, and does not fall while fighting. Build up, hold 3 to 5 s, fade, rest 30 to 45 s. Bosses ignore it. | [Booth, Valve: AI Systems of L4D](https://www.readkong.com/page/the-ai-systems-of-left-4-dead-michael-booth-valve-9664541) (read), [Valve PDF](https://cdn.fastly.steamstatic.com/apps/valve/2009/ai_systems_of_l4d_mike_booth.pdf) |
| Chasing | Steer to a point further along the route and avoid locally. Following the exact route looks robotic. | same |
| Spawning | Only in areas near the player that nobody can see; reuse a small set of zombies. | same |
| Wounds | Separate wound models on the same skeleton; at most 2 active wounds per zombie. | [Vlachos, Valve: L4D2 wounds](https://www.slideshare.net/slideshow/gdc-2010-left4dead2-wounds/3431259) (read) |
| Ragdoll | The same method we use, with limbs as capped tubes, minimum distances between limbs, and friction. | [Jakobsen, Hitman](https://www.gamedeveloper.com/programming/advanced-character-physics) (read in part) |
| Hit reactions | Blend physics in quickly on the hit bone, then out again. | [Epic docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-driven-animation-in-unreal-engine) (search summary) |
| Cutting limbs | Shrink the bone to nothing, add a cap, throw a separate piece. | [Epic: HideBoneByName](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/USkinnedMeshComponent/HideBoneByName) (search summary) |
| Damage per part | Repeated hits on one spot wear it through. | [PC Gamer: Dead Island 2](https://www.pcgamer.com/dead-island-2-devs-detail-its-gruesome-procedural-violence-modelling-tech) (search summary) |
| Surrounding | Places around the player and a limit on attackers at once. | [Tuts+: battle circle](https://code.tutsplus.com/battle-circle-ai-let-your-player-feel-like-theyre-fighting-lots-of-enemies--gamedev-13535t) (search summary) |
| Mobile | Under about 30 skinned characters; fewer bones and slower updates far away. | [Unity manual](https://docs.unity3d.com/cn/2018.4/Manual/ModelingOptimizedCharacters.html), [MoCap Online](https://mocaponline.com/blogs/mocap-news/animation-lod-performance-guide) (search summaries) |

I found no good source on how other games switch a legless zombie to crawling. That part is our own design.

---

## 4. Shared names (fixed before any agent starts)

**Bones:** the existing `mixamorig:` names, through `zs_core::skeleton::{Joint, Side}`. No renaming. The berserker keeps its own table.

**Body parts (17):** `BodyPart` = `Head, Neck, Chest, Stomach, Pelvis, UpperArmL/R, ForearmL/R, HandL/R, ThighL/R, ShinL/R, FootL/R`. The shoulder capsule reacts as the upper arm but still counts as chest damage. `Zone` (7) stays for damage, so bullet balance does not change.

**Damage events:** `HitTaken { part, point, direction, impact, damage }`, `LimbLost { part, direction, impact }`, `KnockedDown { direction, impact }`, `Died { part, direction, impact }`. `point` and `direction` are 3D.

**Loss cases:** `Hand, Arm, OneLeg, BothLegs, BothArms, ArmLeg`. A forearm counts as `Arm`; a foot or shin counts as a leg. Two hands count as `BothArms`. More than that: both legs plus any arm uses `BothLegs` with one hand; no arms and a leg gone wriggles; all limbs gone lies still, bites within reach and bleeds out in 20 s.

**AI states:** `Idle, Roam, Investigate, Search, Chase, Attack`. Today's `Suspicious` becomes the first moment of `Investigate`.

**Carriage:** `Carriage::{Hunched, Upright}`, with `UPRIGHT_SHARE: f32 = 0.5` as the one setting.

**Clips:** `<carriage or case>_<action>_<nn>`, lower case: `upright_walk_03`, `hunched_getup_front_01`, `oneleg_attack_02`. Actions: `idle walk run attack hit death change getup_front getup_back`. Loss clips are made for the left side and mirrored in code; mirrors do not count towards the ten.

**Clip file:** `crates/zs_core/src/zombie_clips.bin`, loaded with `include_bytes!`. 15 poses a second, 20 body bones plus a finger curl per hand, no movement of the whole body. About 90 clips, estimated under 1 MB. Blender sources: `tools/zombie_clips/*.blend`.

---

## 5. Rules for every task

- Do not touch map, water, weapon or cinematic files, except decision 2.
- No new dependencies. No "Claude outputs" folder. Total under 700 MB. Models at most 9,000 triangles near and 2,200 far.
- Do not copy or rip Left 4 Dead assets. Any outside motion or model: ask first, then credit it in `CREDITS.md` and `credits.rs`.
- Look: low-poly, low-res, dark, never blocky.
- Rules go in `zs_core` with a test that failed first. Commit in small steps, never push.
- After each task: a fresh reviewer, then `checker`, then a report to Wans.

---

## 6. Tasks

Order: **0 → 1 → (2, and 3 then 3b) → (4 and 8) → 5 → 7 → 6 → finish.** Tasks 4, 5 and 7 share `zombie_pose.rs`, so they run one after the other. Tasks 3, 3b and 8 share `zombie.rs`, so they do too.

### Task 0: Prepare (Lead)
- Branch `zombies`; one worktree and build folder per coding agent.
- Moves only, no behaviour change: hit code out of `zombie.rs` into `zombie/hits.rs`; spawning out of the game's `zombies.rs` into `zombies/spawning.rs`; `hidden_spot` out of `map.rs`.
- Add the names from section 4 as each task needs them; `BodyPart` now, in `hit.rs`.
- Turn my measuring programs into the example `zombie_baseline` (prints tables) and a `RADDEAD_LOAD=30,10` speed run.
- **Check:** all tests pass as before; pictures and speed unchanged.

### Task 1: Review and better designs (Animation, medium)
- **Files:** `tools/build_zombies.py`, `tools/make_zombie_lods.py`, `assets/models/zombies/`, new `tools/zombie_views.py`.
- Our own script builds 14 of the 15 bodies, so improvements go in the script. Blender 5.3 is installed; it renders the ten angles without a window.
- First delivery: before pictures and a problem list per zombie. **Then stop for your OK.**
- Likely proposals: own bodies or clothes per type (thin torn Runner, big-eared bandaged Listener, broad Brute), new wounds, dirt, faces and hands; a far model for the berserker.
- The script also outputs 12 capped limb pieces and stump caps per body for Task 6.
- **Check:** same angles before and after; no holes, flipped faces or stretched skin; triangle limits.

### Task 2: Upright versions (Animation, medium)
- **Files:** `motion.rs`, `zombie_pose.rs`, `skeleton.rs`, `variation.rs`, new `zombie_clips.rs` and `zombie_clips.bin`, new `tools/bake_zombie_clips.py`.
- Move the hunch out of the shared pose into `Carriage::Hunched`. Add 6 upright clips each for idle, walk, run and attack.
- The crawler gets chest-up and belly-flat versions, since it has no legs to stand on.
- **Check:** upright lean from hips to head at most 10° idle and walk, 18° run, for every model; the mix is 50% within 2 points over 10,000 spawns; pictures of every pair.

### Task 3: Straight chasing (AI, low)
- **Files:** `zombie.rs`, `nav.rs`, new `zs_core/tests/chase.rs`.
- With a clear line, steer at the player every frame. Move only along the way it faces and slow down in sharp turns. Chase speeds rise in Task 7, once the run clips fit them. Use the route only when blocked, and drop it once clear. Crawlers turn on the spot.
- **Check:** every type, from front, sides and behind, on flat ground, slopes and outdoor steps, with the player still and strafing. After the first turn, movement and facing are both under 10° off in 95% of frames. Table before and after.

### Task 3b: Upper floors (AI, medium)
- **Files:** `nav.rs`, `zombie.rs`, `crowd.rs`, `perception.rs`, `nav_stream.rs`, `zombies.rs`, `zombie_motion.rs`, `special_zombies.rs`, `shot_alert.rs`, new `zs_core/tests/floors.rs`. `arena.rs` is only read: the player already climbs stairs with its functions.
- Today a zombie has no height: the game asks for the floor on the ground every time. Give `Zombie` a `feet: f32`, carried up and down steps like the player's, and use it wherever the ground floor is asked for now.
- Route map: keep the flat grid and add extra cells only where a second floor can be stood on. Two cells join when a body can really walk between them: up at most `STEP_UP` at a time, or down.
- A target is a place **and** a height. Sight, attacks, pushing apart, hit shapes and sounds must not work through a ceiling.
- A zombie that cannot reach your floor goes to the nearest point it can reach, and does not run in circles.
- **Check:** in every building the player's stairs test covers, a walker, a runner and a crawler reach the player on each floor from outside and come back down; none attacks, pushes or sees through a floor; 30 chasers on stairs do not jam for over 5 s; building the route map stays on the worker thread and takes at most 1.5 times as long as today.

### Task 4: Hit reactions (Game code, low)
- **Files:** `hit.rs`, `zombie/hits.rs`, `zombie_pose.rs`, `bullets.rs` (decision 2), new `zs_game/src/zombie_lab.rs`.
- Replace the ready-made flinches with a spring on each joint. A hit pushes the struck bone in the shot direction, and less of it reaches each next bone. Repeated hits add up to the joint limit.
- Strong hits become a stumble while walking, not a stop.
- **Check:** for all 17 parts the struck bone moves most; a hand hit turns the chest under 2°; no joint passes its limit after 10 fast hits; walking speed never drops to zero from a light hit. Test room with a label showing the part hit.

### Task 5: Falls and ragdoll (Game code, medium)
- **Files:** `ragdoll.rs`, `zombie_pose.rs`, `zombie_motion.rs`, new `zs_core/tests/ragdoll_drops.rs`.
- Simulate in the world, not on a flat plane: ground height, walls, steps and nearby bodies. Add mass per part, tube shapes that push each other apart, limits for spine, neck, hips and shoulders, friction and sleep. Start from the current speed and push at the hit point.
- Get-up clips from front and back.
- Corpse limit: raise to 10 on Android only if the phone holds up.
- **Check:** 100 drops per model over poses, directions, slopes and steps: no overlap over 2 cm in at least 98%, none over 4 cm, nothing under the floor, all asleep within 4 s, no bone stretched over 3%.

### Task 6: Losing limbs (Animation, medium, for clips; Game code, medium, for rules)
- **Files:** new `dismember.rs` (rules) and `zs_game/src/limbs.rs` (drawing), `zombie/hits.rs`, `crawl.rs`, `attack.rs`, clip file, `tools/make_sounds.py`.
- The lost part's bone shrinks to nothing, a cap covers the stump, and the ready-made piece flies off with the blood and sound. No holes, and the same method works on the far model.
- First thresholds, in damage to that part: hand 60, foot 75, forearm 100, shin 130, upper arm 150, thigh 190. The strongest weapon (160 damage) takes most limbs at once; the weakest needs many hits. To be tuned.
- Lost leg: fall, then crawl, chase and grab from the ground. Lost arm: shorter reach, other balance and attack.
- **60 clips:** for each of the 6 cases: 1 change, 2 idle, 3 move, 2 attack, 1 hit, 1 death.
- Pieces share one limit: 12 on Android, 30 on PC, and vanish with the corpse.
- **Check:** all 4,096 combinations of 12 parts pose without errors, picked from a table; hit shapes, reach and speed match; test menu to remove any part; pictures of every case.

### Task 7: Movement polish (Animation, low)
- **Files:** `motion.rs`, `attack.rs`, `foot_plant.rs`, `zombie_pose.rs`, clip file.
- Counter-turning hips and shoulders, loose wrists and fingers, and different speeds and start points in a group.
- Keep today's attack timing: at least 0.3 s wind-up, damage within 33 ms of contact.
- **Check:** planted feet slide at most 2 cm; no joint jumps between states; no two of ten zombies in step; hands stay out of the body.

### Task 8: AI and spawning (AI, medium)
- **Files:** `zombie.rs`, `perception.rs`, `crowd.rs`, `shot_alert.rs`, `population.rs`, new `director.rs`, `zombies/spawning.rs`, new `zs_game/src/zombie_dev.rs`.
- Search walks to the last known spot, checks 2 or 3 points nearby, then gives up.
- Groups: each chaser takes a place around you; at most 3 attack at once; stuck for 1.5 s means a new route or place.
- Spawning: never inside the real camera view with a clear line, never within 20 m, and not within 25 m of a kill for 90 s. More in town, few in the wild.
- Director: build up, hold 4 s, fade, rest 35 s. It changes how many and how often, never health or damage. The rare Berserker ignores it.
- Far zombies: pose every second frame beyond 26 m, no shadow beyond 25 m, think 5 times a second beyond 40 m.
- **Check:** repeatable tests for sight, sound, losing you, groups and spawning; 10,000 spawns with none in view; Director reaches every phase. Developer mode shows state, target, senses, spawn points and intensity.

### Finish (Lead, medium)
- Merge, run all tests, the speed run and films, and update `docs/` and credits.
- Build the APK into `C:\Github\Raddead\Apk build radDead`. **I will ask first**, because the script can install tools and puts the app on a connected phone.
- Give you a short phone test list.

---

## 7. Agents

| Agent | Model, effort | Tasks | Owns |
|---|---|---|---|
| Lead | this session | 0, merging, build | `lib.rs`, `mod` lists, docs |
| Animation | Opus: medium for 1, 2, 6; low for 7 | 1, 2, 6 clips, 7 | models, Blender, clips, motion files |
| Game code | Opus: low for 4; medium for 5, 6 | 4, 5, 6 code | hit, ragdoll and limb files |
| AI | Opus: low for 3; medium for 3b, 8 | 3, 3b, 8 | brain, crowd, spawning, Director |
| Reviewer | Opus, medium, new each time | after every task | nothing: read and test only |

- I can set model and effort for agents. This session's own effort is yours to set: medium is enough for merging.
- `checker` normally runs on Haiku. For this job I will start it on Opus, as you asked.
- A low-effort agent that fails the same thing twice is redone on medium, and I will tell you.

**Skills loaded:** writing-plans, brainstorming, systematic-debugging, test-driven-development, verification, git-worktrees, parallel-agents, rust-best-practices, raddead-game-libraries, ponytail, and Blender animation, rigging, creature-artist, vfx-fx, asset-optimization and lod-pipeline.
**At task time:** Blender character-artist, character-archetypes, lowpoly-style, retopology, materials, export-pipeline and qa-review; rust-review; requesting-code-review.
**Missing:** no skill for ragdoll physics in Rust, dismemberment, or game AI and Directors. Section 3 fills that gap.

---

## 8. Cost and risks

| Item | Expected change (estimate) |
|---|---|
| App size | +3 to 8 MB: limb pieces, clips, sounds, berserker far model |
| Memory | +10 to 25 MB |
| Frame time | Ragdoll and limbs add; fewer shadows and slower far posing save. Goal: no slower than today in the 30 + 10 test. |

| Risk | What I will do |
|---|---|
| **About 90 clips made by script in Blender may look stiff.** This is the biggest risk. | Show you the first 6 clips on film before making the rest. If not good enough, propose free motion capture and check its licence first. |
| 60 FPS with 30 zombies and 10 ragdolls may not hold on the phone | Report the real number and choices: fewer corpses, no zombie shadows, simpler far models. |
| Our ragdoll cannot reach the overlap goal | After a failed second try, compare with the `rapier3d` physics library and ask you. |
| Stairs are steeper than one route step (0.5 m cells) and narrow for a crowd | Join cells by walking the step in small parts. If groups still jam, let only two at a time onto a staircase. |
| Limb thresholds change the balance | Values sit in one table; you tune them after a phone test. |
| Agents clash on `zombie_pose.rs` | Tasks 4, 5, 7 and 6 use it strictly one after the other. |

**Review focus** (easy to miss, each gets a test in its task):
1. A limb shot off while the zombie is falling, getting up, attacking or knocked down (6).
2. A legless zombie in water, on a bridge or at a door (6).
3. The player on a car, a wall or a roof that no stairs reach while a group chases (3b, 8).
4. A body that dies half inside a wall or on a steep bank (5).
5. A zombie that changes to its far model while missing limbs (6).
