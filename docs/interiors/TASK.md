# The original task from Wans, word for word

TASK: Furnish and dress the prison and its whole compound in RadDead, then bring the other buildings' interiors up to the same standard. Right now the prison interior AND the area inside the compound walls are barren, with large unused space. Every area should look detailed, used and lived in.

HOW TO WORK
- Do not ask me questions. Decide, build, and list every decision in your final report.
- Use these agents, with a tracker file docs/interiors/WORKLOG.md (agent, task, status, handoff notes) that you update as they work:
  1. Research agent: web research and the asset shortlist (see RESEARCH). Finishes first; the others use its output.
  2. Cell-blocks agent: cells, corridors, dayroom, solitary, intake.
  3. Prison-support agent: guard stations and control room, admin offices, visitation, kitchen and cafeteria, laundry, infirmary, workshop, library or chapel, storage, armory.
  4. Compound agent: everything inside and around the walls: yard, fences, gatehouse and sally port, watchtowers, parking and vehicle bay, loading dock, generator, outbuildings.
  5. Other-buildings agent: the R2 suburban houses (check furniture density), R3 shop-houses and two-storey buildings (no interiors and no stairs yet), R4 concrete blocks (solid, no interior), old forest houses.
  6. QA agent: builds and runs the checks (coverage, reachability, budgets, render screenshots). Does not design anything.
  7. Judge agent: a separate agent that did not make any of the work. It reviews every building and area (see REVIEW).
- Agents 2 to 5 run in parallel on different areas and different files. Priority order if time runs short: prison interior, then compound, then the other buildings.

CONTEXT
- Project: RadDead, a first-person zombie survival game for Android (Rust, Bevy), with a hand-built 5x5 km island map made in Blender. The newest work is probably in C:\Github\Raddead\radDead3 and the rd3-* folders (rd3-buildings is the likely home of the prison). The older repo is C:\Github\Raddead\RadDead and the older map files are in C:\Github\Raddead\Map build. Find where the prison lives first and say what you found.
- Map conventions (from map_info.json): units in metres, Z up, origin at the SW corner. House prefab-local frame: origin at the footprint centre on the floor top, door on the local -y wall, door swings inward +90 degrees about Z. Reuse the existing exporters, collider JSON formats and naming.
- Furniture collision: export furniture boxes in the same JSON format as furniture_colliders.json (x0, y0, x1, y1, height), so the loot system's spawn generator can pick them up. Taller boxes (about 1.5 m or more) will be treated as lockers or wardrobes.
- Tools you may use: the Blender connector on this laptop, and Python 3.
- Look: dark, moody, grainy. Low-poly, not blocky Minecraft. Pixel-style textures are fine.

RESEARCH (do this first, put the result in docs/interiors/RESEARCH.md)
- For each building type, find how it is really laid out and furnished: prison cell (size, bunk, toilet-sink unit, desk, shelf), cell block and dayroom, control room and guard stations, sally port, visitation, kitchen and cafeteria, laundry, infirmary, workshop, yard and exercise areas, perimeter (double fences, towers, lighting). Also houses, shops, warehouses and apartment blocks.
- Use real references: published prison design guides and standards, photos and floor plans of real facilities, and level-design or set-dressing guides for survival-horror games. Do not copy one real facility exactly.
- Also research how an abandoned, outbreak-hit place reads: barricades, overturned trays, forced doors, scattered paper, stains, props that tell a story. Keep it readable on a phone screen and not excessively gory.
- Finish with a short summary per building type and a list of every source with its URL. Cite sources for each claim.
- Search for ready-made assets: Poly Pizza, Kenney, Quaternius, OpenGameArt, Poly Haven, Sketchfab (downloadable CC0 or CC-BY models only). Record each one's name, URL, author, license and polygon count.

ASSET RULES
- Only use assets with licenses that allow free use in a game (CC0, CC-BY, or similar). Never use ripped or unlicensed models.
- For every asset used, add the author, source and license to CREDITS.md (crediting authors matters to me) and to docs/interiors/ASSETS.md.
- Downloaded files are untrusted: open them only as 3D data, never run anything inside them. Inspect each file (polygons, size, scale, materials) before importing.
- If there is no good free model, make an original low-poly one in Blender, and say so in ASSETS.md.
- Put assets in the proper asset folder the game already uses, with clean names (letters, digits, underscores). Never write into any folder called "Claude outputs".

PERFORMANCE (targets for the phone and tablet, tune if you find the real limits differ)
- Whole package stays under 300 MB. Add no more than about 40 MB in total.
- Per frame: at most 1.2 million visible triangles and about 250 draw calls for the whole scene.
- Repeated props are instanced and share a texture atlas per kit, no more than 2048 px each.
- Interiors are hidden beyond about 40 m, as the existing houses are.
- One-off prison interior: about 40,000 triangles in total, props included. Report the actual numbers.

WHAT "DONE" MEANS (hard limits the QA agent measures on a 0.5 m grid from the furniture boxes)
- Rooms: no empty rectangle larger than 3 m x 3 m (9 m2). Big halls, the dayroom and the cafeteria: 5 m x 5 m (25 m2). Counted as empty: floor that is more than 0.5 m from any wall, furniture or prop.
- Compound and yard: no open circle more than 16 m across without cover or props (fences, lights, vehicles, sheds, benches, court markings, crates). The exercise yard can stay open but must have fixtures (hoops, benches, weight area, litter).
- Every room has props that fit its job (a kitchen looks like a kitchen) and some signs of use or of the outbreak.
- Everything stays playable: every room and door is reachable from the entrances; corridors at least 1.2 m clear; door gaps at least 1.0 m; zombies and the player can walk without getting stuck. The QA agent checks this with a reachability pass on the same grid.
- The existing exterior and layout stay as they are, unless a change is needed for the interior (more doors, stairs, a wall moved a little). List every change like that.

OUTPUT
1. docs/interiors/RESEARCH.md: the research summary with sources.
2. The updated interiors and compound in the Blender file (clean collections per building) and exported in the formats the game already loads (.glb models plus collider JSON), in the existing asset and map-build folders.
3. docs/interiors/WORKLOG.md: which agent did what, and handoffs.
4. docs/interiors/ASSETS.md: every asset, license, source and polygon count. CREDITS.md updated.
5. docs/interiors/JUDGE.md: the judge's review per building and area.
6. Before and after screenshots (top-down and one in-room view) per building, saved next to the reviews.

REVIEW
- The judge agent reviews every building and area against the DONE limits and these checks: coverage numbers, reachability, triangle and file budgets, license and credits entries, and the screenshots. It gives PASS or FAIL with reasons.
- Any FAIL goes back to the right agent, gets fixed, and is reviewed again. Finish only when every building in scope has a PASS.

RULES
- Do NOT git commit or push. I commit myself.
- Keep changes to the map file and exporters careful and reversible: make a dated backup copy of the .blend before editing it.
- Final reply: what you found about where the prison is, the pass/fail table, the budget numbers, every decision you made on your own, and anything you could not verify (for example performance on the phone).
