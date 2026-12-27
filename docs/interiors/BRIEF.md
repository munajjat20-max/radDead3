# Builder brief (agents 2 to 5)

RadDead is a first-person zombie game for Android (Rust, Bevy). Buildings and props come from Python makers. Goal: every room and yard detailed, used, lived in, then hit by the outbreak. Dark, moody, grainy; low-poly but not blocky Minecraft.

## Rules of the workplace
- Only `C:\Github\Raddead\rd3-interiors`. Other folders under `C:\Github\Raddead` are other people's: do not touch.
- No git commit, push, stash, checkout or reset. No folder called "Claude outputs". No new packages. No map rebuild (`build_map.py`, `furnish.py`) and no cargo: the lead does both.
- Edit only the files the worklog gives you. Need a change elsewhere? Say so in your final message. If you make a prop another agent can use, list it there too.
- No questions: decide, and list each decision in your final message (at most 40 lines) with the numbers.
- Python: `C:\Github\Raddead\rd3-mapveh\target\pyenv\Scripts\python.exe`, from the worktree's root. Scratch files go in `target\<your name>\`.

## The contract (`tools/interiors/common.py`, read it first)
- Frame of a building: metres, u right, y up, v toward the front door. Colliders are (u0, u1, v0, v1, base, top).
- Build with `Furnish` (it is `add_civic.Inside`, which is `add_services.Room`): `wall`, `table`, `chair`, `bench`, `rack`, `counter`, `bed`, `shelf`, `lockers`, `bars`, `drip`, `screen`, `litter`, `mesh` (cleaned downloads), and the model under it `f.m`: `box`, `post`, `beam`, `drum`, `quad`, `sheet`, `picture`, `both`, `with f.m.at(u, y, v, yaw)`. Colliders only by `f.stop(...)`; `f.mark(u, v, y)` for visible things without one. See `tools/add_civic.py` for good examples, `world_props.py` for outdoor props.
- Things on an angle: `m.at(..., yaw)` turns only the drawing; give an upright box round it to `stop` (or two small ones). In `compound.py`, a spot's own yaw turns drawing and colliders together.
- Materials: only `RD_render` (vertex colours: `tint(r, g, b)`), `RD_sheet` (corrugated), `RD_brick`, `RD_wood`, and the picture atlases (`RD_decor`, `RD_signs`; cells in `tools/world_textures.py`). At most 4 materials per node: each is a draw call. Do not draw faces nobody can see (`skip`).
- Models are single-sided; use `both` or `sheet` for thin things.

## Measures that must pass (`python tools/interiors/check.py prison|compound|houses [filter]`)
- Rooms: no empty rectangle above 9 m2 (0.5 m grid; empty = more than 0.5 m from any wall, furniture or mark). Cafeteria and dayroom: 25 m2. Yard: no empty circle above 16 m.
- A body of 0.35 m radius reaches every room and at least 85 % of its free floor. Ways through: 1.2 m clear in corridors, door gaps 1.0 m clear, nothing within 0.6 m of a doorway on either side. No pockets a body could be stuck in: leave gaps either under 0.3 m or over 0.8 m.
- The body steps up 0.35 m by itself: keep the tops of floor things under 0.05 m (stains, papers) or above 0.4 m.
- Furniture stands on the floor, does not pass through walls, and leaves the windows and doors usable.
- Colliders: one simple box per piece, none for chairs, papers and small litter. Shelves, wardrobes and lockers at least 1.5 m tall (loot treats them as tall), tables and beds under that.

## Look
- A room must be recognisable in one glance on a phone: 2 or 3 big pieces that say what it is, then the middle sizes, then small things on top of the surfaces (trays, cups, books, tools, bottles, papers) where the eye goes. Never leave a table bare.
- Shape: bevel or taper the big pieces (slanted headboards, rounded pipes with 6 or 8 sides, sagging mattresses), turn things a few degrees, stagger rows. No plain cubes standing for furniture.
- Rooms are dark in the game: keep furniture lighter than the floor and vary the tones; ceiling lamps, pipes and ducts under the 2.8 m ceiling count too.
- Signs of use and of the outbreak in every room: something overturned, forced, barricaded, left half done. A few small stories (a chess game, a tally on a wall, a birthday cake, keys on the floor out of a cell's reach). Little blood: a stain or two per room at most, no bodies in pieces.
- Use the sizes in `RESEARCH.md`. Look at your own work with `render.py` and fix what looks wrong; pictures decide, not the numbers alone.
- Seeded randomness only (`np.random.default_rng(n)`): the same input always gives the same map.

## Assets
- Use downloads only from `ASSETS.md`, where each is CC0 or CC-BY. Clean one into `tools/map_export/props/<name>.npz` (`pos` (n,3,3) in metres, y up, origin at the middle of its foot, front +v; `colour` (n,3) or (n,3,3) linear vertex colours like `tint` gives), under 600 triangles. The converter is `tools/interiors/import_props.py` (agent 3 owns it). Everything else is our own low-poly work.
