# Credits

## 3D models

- **Polygonal Modern Weapons Collection 1** by Aligned Games
  https://sketchfab.com/Johannesnienaber
  https://sketchfab.com/3d-models/polygonal-modern-weapons-collection-1-a35fc24f512e448ebed403beffe09c0d
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Used for the M4, pump shotgun, AWM sniper rifle, AK-47 and M1911
  (`wpn_m4.glb`, `wpn_shotgun.glb`, `wpn_awm.glb`, `wpn_ak47.glb`, `wpn_m1911.glb`
  and their magazines). Changes made: each gun was split out of the collection,
  re-centred and scaled to real size, turned to point forward, its origin moved
  to the shooting hand, and its materials made less metallic
  (`tools/prepare_weapons.py --aligned`, `tools/replace_guns.py`).

- **Glock 19 and UMP9** (`wpn_g19.glb`, `wpn_ump9.glb`): made for RadDead by
  `tools/replace_guns.py`, painted from the colour palette of the Aligned Games collection above.

- **Marten 9** (`wpn_marten.glb` and its magazine): RadDead's own design, modelled by `tools/make_marten.py`.

- **Modular Modern House Pack** by CN Entertainment
  https://sketchfab.com/3d-models/modular-modern-house-pack-61f151233c8b486ca05243d0cf61b8e0
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/). Used in `assets/models/map/map_kit.glb`.
  Kit houses and shops `R2_*`, `R3_*` and `props/house_r2.glb`. Changes: new materials and window trim, lintels and roofs (`tools/fix_buildings.py`, `tools/restyle_assets.py`); window openings cut through the walls.

- **Old Concrete Building Pack | Lowpoly** by Frid.blend
  https://sketchfab.com/Fridqeir
  https://sketchfab.com/3d-models/old-concrete-building-pack-lowpoly-4387dbb08a37418e8c07c992a5a9500a
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/). Used in `assets/models/map/map_kit.glb`.
  Apartment blocks `building 1/4/5`. Changes: doors and floors added (`tools/fix_buildings.py`); new materials, windows cut through the walls (`tools/restyle_assets.py`).

- **House** by lucsxf49
  https://sketchfab.com/3d-models/house-cefb76b294a54ffdbd2de590cd380d6c
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/). Used in `assets/models/map/map_kit.glb`.
  Farmhouses `house_Material_0`. Changes: stood upright; doors cut, walls, floors and lintels added (`tools/fix_buildings.py`); new materials, windows cut through the walls (`tools/restyle_assets.py`).

- **Low-Poly Tires** by CommonSpence
  https://sketchfab.com/3d-models/low-poly-tires-ee5c23e22d754841ab101fa3f6f55a9e
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/). Used in `assets/models/map/map_kit.glb`.
  Tyre piles `Deb_tires`. Changes: textures replaced by a plain rubber colour (`tools/restyle_assets.py`).

- **Low Poly Furniture Pack** by Burak Mescioglu
  https://sketchfab.com/3d-models/low-poly-furniture-pack-d7f855c7718744b89ad692364596f073
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/). Used in `assets/models/map/map_kit.glb`.
  Furniture sets `Int_R2_*`. Changes: placed inside the kit houses (`tools/fix_buildings.py`).

- **Furniture Kit** by Kenney
  https://opengameart.org/content/furniture-kit
  Licence: **CC0** (public domain). Used in `assets/models/map/map_kit.glb` via `tools/interiors/`:
  `armchair`, `basin`, `bear`, `bin`, `carton_open`, `coffee_machine`, `computer_screen`,
  `lamp_table`, `microwave`, `plant`, `radio`, `sofa`.
  Changes: scaled to real size, recoloured to the game's dark palette, and baked into the kit atlas.

- **Toolbox** by jeremy
  https://poly.pizza/m/20JcnkCnbAc
  Licence: **CC BY 3.0** (https://creativecommons.org/licenses/by/3.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Used in `assets/models/map/map_kit.glb` (`toolbox`). Changes: scaled to real size and recoloured to the kit palette.

- **Generator** by KolosStudios
  https://poly.pizza/m/K58RQ63qR5
  Licence: **CC BY 3.0** (https://creativecommons.org/licenses/by/3.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Used in `assets/models/map/map_kit.glb` (`generator`). Changes: scaled to real size and recoloured to the kit palette.

- **Wooden Pallet** by J-Toastie
  https://poly.pizza/m/XSKlcrzyi6
  Licence: **CC BY 3.0** (https://creativecommons.org/licenses/by/3.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Used in `assets/models/map/map_kit.glb` (`pallet`). Changes: scaled to real size, texture shrunk, and recoloured to the kit palette.

- **Interior furniture and building interiors** (parametric interior furniture, prison,
  compound, and civic, resort and terminal interiors): made for RadDead by `tools/interiors/` and `tools/furnish.py`.

- **Street props, rubble and plants** in the map: made for RadDead by `tools/replace_assets.py`.

- **Walker zombies** (`zombie_male_a` to `e`, `zombie_female_a` to `e`), their idle clip and
  their walk cycle: made for RadDead by `tools/build_zombies.py`.

- **Crawler, screamer, bloater and riot zombie** (`zombie_crawler`, `zombie_screamer`,
  `zombie_bloater`, `zombie_riot`): made for RadDead by `tools/build_zombies.py`.

- **Free Military Soldier (rigged)** by BAMEN
  https://sketchfab.com/3d-models/free-military-soldier-rigged-e9c56308a67d4a3db62e914fafa4d198
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Kept as `assets/models/soldier/soldier.glb`. Change made: every bone was put
  back to the bind pose so the rig starts in its modelled stance. It is the player's
  whole body: `assets/models/soldier/soldier_player.glb` is the same model with its head
  and neck triangles in their own nodes (`tools/build_soldier_rig.py`), so they only
  cast a shadow in first person.

- **zombie** by rato biônico games
  https://sketchfab.com/3d-models/zombie-c82e9d41565c4e1da7346629a77921b2
  https://sketchfab.com/felip32pppp
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Used for the rare berserker zombie (`assets/models/zombies/zombie_berserker.glb`).

- **PSX/PS1 Rusty Cars** by domi
  https://sketchfab.com/3d-models/psxps1-rusty-cars-7e3ca54fb0bd40e9af69db7d719d8ad5
  https://sketchfab.com/domi236
  Licence: **CC BY 4.0** (https://creativecommons.org/licenses/by/4.0/), so this
  credit must also appear in the game's credits screen and on the store page.
  Wrecked cars (`assets/models/props/rusty_cars.glb`). Changes: the cars in
  `assets/models/map/map_kit.glb` have new paint textures (`tools/restyle_assets.py`).

Note on the soldier files: `soldier_arm_*.glb` and `fp_soldier_*.glb` come from the
BAMEN soldier above; the game no longer draws them, and `tools/build_soldier_rig.py`
fits the skeleton's grips and stances to them.

## Sound and music

- Sound effects (guns, reloads, zombie voices, screams, bursts, armour, footsteps, ambience, menu clicks, impacts,
  and every `_room` version): made for RadDead by `tools/make_sounds.py`.
- Brick and glass breaking sounds: made for RadDead by `tools/break_sounds.py`.
- Menu music: made by Wans (`assets/audio/music/menu_theme.ogg`, currently a silent placeholder).

## Engine

- **Bevy** (MIT or Apache 2.0) and **Rust**; Bevy's built-in Fira Mono font (SIL Open Font Licence).
- Models were prepared in **Blender**.

The in-game credits screen (main menu, Credits) lists all of the above from
`crates/zs_game/src/credits.rs`; keep that file and this one in step.
