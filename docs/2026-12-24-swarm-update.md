# Update of 24 December 2026

Base: commit 3e6244d. Everything below was checked on a PC with software graphics, not on a phone.

## What changed
- **Towns:** new hospital, clinics, police, fire station, fuel stations, prison, port, airport and town blocks (`tools/world_*.py`),
  pavements, shopfronts, alleys, paint schemes, and 17 story scenes.
- **Nature:** new ground, water, sky, trees with wind, far trees and light for each part of the day (`terrain.rs`, `grass/`, `daynight.rs`).
- **Guns:** every finger and palm fitted per gun (`zs_core/src/grip_data.rs`), sights centred, darker M4, moving slides, bolts and pump.
- **Motion:** a reload per gun, bolt and pump cycling, landing, throwing, zombie steps and blends (`gun_action.rs`, `reload.rs`, `motion.rs`).
- **Speed:** map packed at build time, squares built on worker threads, light bodies for far zombies, a spatial grid for walls,
  quality setting (Low, Medium, High) that also sets the 3D picture's size, and a frame-rate log in developer mode.

## Checking tools (desktop only)
- `RADDEAD_EYES=file.csv` (`name,x,z,yaw,pitch,hours`) with `RADDEAD_SHOTS=folder`: pictures through the player's eyes.
- `RADDEAD_ANIM=reload:3,fire:5` with `RADDEAD_ANIM_OUT=folder`: films an action frame by frame.
- `RADDEAD_PERF=file.csv`: runs one fixed trip and times every system.
- `cargo run -p zs_core --example dump_holds > holds.json`, then `python tools/check_grips.py holds.json`: measures every grip.

## Measured, old to new
- Start until the map is loaded: 3.3 s to 1.2 s on the same PC.
- Shadow triangles running through City A: 2.02 to 1.50 million. Forest view: 576 to 367 thousand triangles.
- Time per frame (software graphics, desktop settings): City A run -11%, forest -3 to -5%, City A by car +8%, port +10 to +20%.

## Open
- Frame rate on the phone and the tablet. The Android build itself (GitHub or the laptop has to compile it).
- The port draws more than before. The P90 is gone: key 7 is now the Marten 9 (`tools/make_marten.py`).
- While a magazine is carried, fingers sink up to 2 cm into it on some guns; at the ready the right forearm touches the stock.
