# RadDead

First-person bodycam zombie survival for Android. Rust 2024, Bevy 0.16.
This folder is the current project. `../RadDead` is an older copy: do not work there.

## Layout
- `crates/zs_core`: game rules without graphics, unit tested. New rules go here, with tests.
- `crates/zs_game`: the Bevy game: drawing, input, map streaming, menus, sound.
- `tools/`: Python scripts that build the map, guns and zombies. `android/`: the APK project.
- `RADDEAD_HANDOFF.md`: what the 24 Dec 2026 update changed, and what is open.
- `docs/`: progress, decisions, known issues. Read only the one the task needs.

## Commands
- Build: `cargo build --locked`
- Test: `cargo test --locked -p zs_core`, then `cargo test --locked -p zs_game`
- Run on the PC: `cargo run -p zs_game`. Photo, film and speed checks: handoff, section 5.
- Map: `python tools/build_map.py` (about 2 minutes), then `cargo test -p zs_core --test buildings`
- APK: `tools/build_apk.ps1`. It can install tools and puts the app on a connected phone, so ask first.

## Rules
- The main agent plans and does all editing. `explorer` finds code; `checker` builds and tests. Neither edits.
- Nothing is done until `checker` confirms it compiles.
- Another agent may be working here. Run `git status` first and re-read a file before editing it.
- Do not commit or push unless Wans asks: he commits with GitHub Desktop.
- Only commit sounds we made ourselves (`tools/make_sounds.py`, `tools/break_sounds.py`, Wans's music). Never copy in the old `../RadDead` audio: it is ElevenLabs.
- Never hand-edit `map_kit.glb`, `map_roads.glb` or `terrain/map_*.csv`. Change the script, then rebuild the map.
- `.csv` and `.bin` files are left out of the APK. Load new ones with `include_bytes!`.
- Models are `.glb`, 1 unit = 1 m, Y up.
- Credit every new asset in `CREDITS.md` and `credits.rs`. No new dependencies without asking.
- Never create a folder called "Claude outputs".
- Read `docs/decisions.md` before changing guns, hands, the look or the island.
- To improve a rule, agent or skill, suggest it and wait for approval.
- After finishing work, update `docs/` in a line or two.
