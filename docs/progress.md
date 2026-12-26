# Progress

Newest first. One or two lines each.

- 2026-12-26: Tasks 4–8 done: 17-part hit springs & events (`HitSprings`, `BodyPart`, `HitTaken`, `LimbLost`, `KnockedDown`, `Died`), mass-weighted ragdoll with tube repulsion & sleep (`step_on`), limb loss & crawling (`dismember.rs`, bone hiding in `zombie_motion.rs`, 20 s limbless bleed-out), hand follow-through & Bloater Smash/Hammer clamp, AI Director (`director.rs`), fair spawning (`KillMemory`, `can_spawn_fair`), stuck recovery, and far 26 m/40 m speedups.
- 2026-12-26: Tasks 2, 3 and 3b done: upright zombie carriage (`Carriage`, `UPRIGHT_SHARE = 0.5`, chest-up/belly-flat crawlers), straight chasing without moonwalking (pivoting crawlers), and zombie foot-height tracking with sparse upper-floor/stair pathfinding (`NavGrid::find_path_3d`, 3D sight/hearing/crowd checks).
- 2026-12-26: All 17 zombie bodies are now our own (`PEOPLE` in `tools/build_zombies.py`, explicit `SEEDS`): Walkers (4), Brutes (2), Sprinters (2), Limpers (2), Listeners (2), Crawler, Screamer, Bloater, Riot and rebuilt Berserker (on the shared 56 bones). Removed the ten old `zombie_male_a..e` / `zombie_female_a..e` models and the outside Berserker credit.
- 2026-12-25: New sprinter, limper and listener bodies, a man and a woman each (`PEOPLE` in `tools/build_zombies.py`). Both limpers have the bad LEFT leg, and a limper now always drags that one (`skeleton::limp_side`); other kinds still limp on either side.
- 2026-12-25: Fixed the joints of the new Walkers and Brutes: round shoulders with the arm up, no stub at the wrist, joined heels, one low shoulder, heavier Brutes. The far bodies are now chosen by how little of their inside shows in any bend (`Whole` in `tools/make_zombie_lods.py`). A shoe must reach over the ankle, or the shin stands on top of it: `shoe()` checks this.
- 2026-12-24: Six new bodies for the Walker (4) and the Brute (2), with real clothes, shoes, hair and faces. Made by the `PEOPLE` part of `tools/build_zombies.py`; the old bodies stay for the other kinds.
- 2026-12-24: Water works in the game: wading, swimming, diving (crouch) in murky water, air, splashes, sinking things; zombies keep out of deep water. Rules in `zs_core::water` and `movement`, effects in `water_fx.rs`.
- 2026-12-24: The five river crossings are real bridges (`tools/bridges.py`, `Br_` models). `map_decks.csv` lists the decks; `zs_core/tests/bridges.rs` crosses them all. `make_sounds.py` now makes 254 sounds.
- 2026-12-24: Four new zombies: crawler, screamer, bloater and riot. Rules in `zs_core/src/{crawl,special}.rs`, shown by `special_zombies.rs`, models by `tools/build_zombies.py`.
  Pictures of one kind: `RADDEAD_KINDS=crawler:4,riot:15` with `RADDEAD_EYES` and `RADDEAD_SHOTS`.
- 2026-12-24: `tools/make_sounds.py` makes 236 sounds of our own. They replaced the ElevenLabs ones, so `assets/audio` may now be committed.
- 2026-12-24: Added `CLAUDE.md`, these docs, and the `explorer` and `checker` agents. No game code changed.
- 2026-12-24: Zombies are posed in one place: `zs_core/zombie_pose.rs` works out the whole body (planted feet, swings, flinches, falls) and `zs_game/zombie_motion.rs` shows it. The berserker uses it too, so its baked clips now only move its fingers. A kind with its own pose carries `OwnPose`. A blow lands only when the shown hand or teeth reach the player (`attack::Blows`).
- 2026-12-24: Large update to towns, nature, guns, animation and speed. Short version: [update](2026-12-24-swarm-update.md). Full version and next steps: [handoff](../RADDEAD_HANDOFF.md).
- 2026-12-17: Island rework and vehicles. Plan and open tasks: [island work split](2026-12-16-island-work-split.md).
