# Interiors assets

## Shortlist (research, 25 Dec 2026)

Downloaded into `target/asset_downloads/<folder>/` (git-ignored, 17 MB with the unpacked kit).
The 15 models in "Used in the game" below are built into `map_kit.glb` and credited in `CREDITS.md` and `credits.rs`; the rest remain unused shortlist candidates.

- Licence names are quoted from each model's own page. "CC-BY 3.0" is https://creativecommons.org/licenses/by/3.0/ : name the author, link the page, say what was changed.
- Triangles, size, materials and textures were measured from the files. Some differ from the page, so the page's figure is given too.
- Size is width x height x depth in file units (Y up). "Scale" is our suggestion to reach real size.

### Used in the game

| Model name in `f.mesh()` | Source / pack | Author | Licence | Changes | Where used |
|---|---|---|---|---|---|
| `armchair` | [Furniture Kit](https://opengameart.org/content/furniture-kit) (`loungeChair`) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `houses.py` |
| `basin` | [Furniture Kit](https://opengameart.org/content/furniture-kit) (`bathroomSink`) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `bear` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `houses.py` |
| `bin` | [Furniture Kit](https://opengameart.org/content/furniture-kit) (`trashcan`) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `carton_open` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `coffee_machine` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `computer_screen` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `lamp_table` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `microwave` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `prison_support.py` |
| `plant` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `civic.py`, `prison_support.py` |
| `radio` | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `civic.py` |
| `sofa` | [Furniture Kit](https://opengameart.org/content/furniture-kit) (`loungeSofa`) | Kenney | CC0 | Scaled to real size, recoloured to kit palette | `houses.py` |
| `toolbox` | [Toolbox](https://poly.pizza/m/20JcnkCnbAc) | jeremy | CC-BY 3.0 | Scaled to real size, recoloured to kit palette | `civic.py`, `compound.py`, `prison_support.py` |
| `generator` | [Generator](https://poly.pizza/m/K58RQ63qR5) | KolosStudios | CC-BY 3.0 | Scaled to real size, recoloured to kit palette | `compound.py` |
| `pallet` | [Wooden Pallet](https://poly.pizza/m/XSKlcrzyi6) | J-Toastie | CC-BY 3.0 | Scaled to real size, texture shrunk, recoloured to kit palette | `prison_support.py` |

RadDead own work (no external assets): parametric interior furniture, prison, compound, and civic/resort/terminal interiors in `tools/interiors/` and `tools/furnish.py`.

### Downloaded, no account needed

| Folder | Name and page | Author | Licence | Triangles (page) | Bytes | Size in file | Scale | Mats / textures | Use |
|---|---|---|---|---|---|---|---|---|---|
| kenney_furniture_kit | [Furniture Kit](https://opengameart.org/content/furniture-kit) | Kenney | CC0 | 120 models, 12 to 992 each | 5,580,414 zip | see below | 0.2 | 1 to 6 / 0 used by OBJ | Houses, flats, offices, bathrooms, kitchens |
| storage_shelf | [Storage Shelf](https://poly.pizza/m/6gKdASmfB9U) | Jarlan Perez | CC-BY 3.0 | 96 (96) | 4,588 | 1.435 x 1.960 x 0.560 | 1 | 2 / 0 | Stores, shops, property room, warehouse |
| file_cabinet | [File Cabinet](https://poly.pizza/m/9732ObD3OY) | J-Toastie | CC-BY 3.0 | 876 (552) | 66,464 | 0.760 x 1.546 x 0.659 | 0.85 | 3 / 0 | Admin, guard offices |
| locker | [Locker](https://poly.pizza/m/aGmZ4jQD2y) | J-Toastie | CC-BY 3.0 | 542 (542) | 30,216 | 0.272 x 0.798 x 0.250 | 2.3 | 3 / 0 | Staff room, visitors, workshop |
| open_locker | [Open Locker](https://poly.pizza/m/AT7YLkpg6n) | J-Toastie | CC-BY 3.0 | 1112 (1112) | 79,864 | 0.392 x 0.798 x 0.250 | 2.3 | 14 / 0 | One or two only; merge its 14 materials |
| crt_monitor | [CRT Monitor](https://poly.pizza/m/8jVB0zIXKCv) | Jarlan Perez | CC-BY 3.0 | 896 (896) | 52,564 | 0.650 x 0.790 x 0.790 | 0.6 | 4 / 0 | Control room, offices |
| generator | [Generator](https://poly.pizza/m/K58RQ63qR5) | KolosStudios | CC-BY 3.0 | 478 (478) | 30,408 | 2.091 x 1.313 x 1.014 | 1 to 1.2 | 6 / 0 | Generator pad |
| basketball_hoop | [Basket ball and hoop](https://poly.pizza/m/i3LLacyQP4) | Armory_3D | CC0 1.0 | 1328 (1328) | 116,676 | 1.390 x 2.848 x 2.300 with ball | measure the rim, make it 0.45 m | 3 / one 32 x 32 | Rim, net and ball ONLY: build the board and pole |
| wooden_pallet | [Wooden Pallet](https://poly.pizza/m/XSKlcrzyi6) | J-Toastie | CC-BY 3.0 | 308 (240) | 305,252 | 6.083 x 1.115 x 7.154 | 0.168 | 1 / one 2048 x 2048 | Dock, warehouse. Shrink texture |
| concrete_barrier | [Concrete Barrier](https://poly.pizza/m/he10X5eGD0) | J-Toastie | CC-BY 3.0 | 164 (164) | 369,900 | 1.280 x 0.634 x 0.275 | 1.5 | 1 / one 2302 x 2048 | Gatehouse, sally port. Shrink texture (over the 2048 limit) |
| cardboard_boxes | [Cardboard Boxes](https://poly.pizza/m/bb6XIhUUObg) | sirkitree | CC-BY 3.0 | 707 (707) | 58,508 | 1.490 x 0.536 x 1.884 (group) | 1 | 1 / 0 | Stock rooms, looted supplies |
| cot | [Cot](https://poly.pizza/m/fGlFPYb8CCg) | Mark Kernohan | CC-BY 3.0 | 684 (684) | 58,764 | 0.800 x 0.880 x 1.445 | 0.9 | 3 / 0 | A baby's cot for house bedrooms, NOT a camp or infirmary bed |
| toolbox | [Toolbox](https://poly.pizza/m/20JcnkCnbAc) | jeremy | CC-BY 3.0 | 336 (336) | 18,660 | 4.294 x 5.857 x 9.930 | 0.05 | 2 / 0 | Workshop, garage |
| vending_machine | [Vending Machine](https://poly.pizza/m/ZhziWexNWk) | J-Toastie | CC-BY 3.0 | 2383 (958) | 536,480 | 2.172 x 3.212 x 1.087 | 0.57 | 4 / one 2048 x 2048 | Visitor waiting, staff room. Over our 1500 target: reduce, shrink texture |
| pos_machine | [POS Machine](https://poly.pizza/m/ju1CrAV1UY) | J-Toastie | CC-BY 3.0 | 606 (606) | 47,844 | 1.290 x 1.107 x 1.139 | 0.35 | 4 / 0 | Shop till |

All files are GLB except the kit, which is OBJ and FBX in `kenney_furniture_kit/files/Models/`. The kit's own `License.txt` also says CC0.
The kit archive holds a Unity package and web shortcuts; they were not opened.

Kit pieces worth using (measured triangles; real size at 0.2 scale, width x height x depth):

| Piece | Tris | Size (m) | Piece | Tris | Size (m) |
|---|---|---|---|---|---|
| toilet | 232 | 0.63 x 0.90 x 0.95 | loungeSofa | 128 | 1.96 x 0.92 x 0.82 |
| bathroomSink | 316 | 0.68 x 1.12 x 0.58 | loungeChair | 128 | 0.98 x 0.92 x 0.82 |
| bathtub | 602 | 2.38 x 0.84 x 1.12 (shrink) | tableCoffee | 124 | 1.32 x 0.46 x 0.80 |
| kitchenCabinet | 114 | 0.86 x 0.90 x 0.90 | table | 120 | 1.68 x 0.65 x 0.89 |
| kitchenSink | 318 | 0.86 x 0.98 x 0.90 | chair | 168 | 0.40 x 0.94 x 0.40 |
| kitchenStoveElectric | 338 | 0.86 x 0.90 x 0.90 | desk | 198 | 1.47 x 0.77 x 0.78 |
| kitchenFridge | 250 | 0.86 x 1.84 x 0.58 | chairDesk | 588 | 0.67 x 1.22 x 0.63 |
| kitchenCabinetUpper | 80 | 0.86 x 0.78 x 0.44 | bookcaseOpen | 320 | 0.80 x 1.76 x 0.50 |
| washer | 720 | 0.78 x 0.94 x 0.78 | televisionVintage | 280 | 0.82 x 0.54 x 0.54 |
| dryer | 262 | 0.78 x 0.94 x 0.76 | radio | 432 | 0.63 x 0.46 x 0.20 (shrink) |
| bedSingle | 214 | 1.14 x 0.75 x 2.25 | cardboardBoxClosed | 60 | 0.43 x 0.56 x 0.43 |
| bedDouble | 264 | 1.91 x 0.75 x 2.25 | trashcan | 68 | 0.42 x 0.86 x 0.47 |
| bedBunk | 580 | 1.14 x 1.70 x 2.19 | coatRackStanding | 190 | 0.55 x 1.54 x 0.55 |

### Checked, not downloaded

| Name and page | Author | Licence | Triangles (page) | Format | Use | Without account | Why not |
|---|---|---|---|---|---|---|---|
| [Barbell](https://poly.pizza/m/AX5jGlJZlk) | Zsky | CC-BY 3.0 | 1988 | GLB | Weight area | Yes | Simple cylinders are cheaper |
| [Barbell](https://poly.pizza/m/S3myL1W9d7) | J-Toastie | CC-BY 3.0 | 3774 | GLB | Weight area | Yes | Too heavy |
| [Wooden Pallet](https://poly.pizza/m/6n7prn8XGYU) | Jarlan Perez | CC-BY 3.0 | 252 | GLB | Dock | Yes | Good spare |
| [Couch](https://poly.pizza/m/ZAezzWDcmU) | CreativeTrio | CC0 1.0 | 268 | GLB | Houses | Yes | Kit has sofas |
| [Couch](https://poly.pizza/m/obMPe0AheB) | J-Toastie | CC-BY 3.0 | 1229 | GLB | Houses | Yes | Kit has sofas |
| [Refrigirator](https://poly.pizza/m/G2vcjG4nvK) | CreativeTrio | CC0 1.0 | 190 | GLB | Kitchens | Yes | Kit has one |
| [Books](https://poly.pizza/m/dxt7dETAy9) | CreativeTrio | CC0 1.0 | 360 | GLB | Library | Yes | Kit has books at 62 |
| [camp bed](https://poly.pizza/m/b0BOXw7svtJ) | Steve B | CC-BY 3.0 | 1756 | GLB | Triage tents | Yes | Too heavy |
| [Fence](https://poly.pizza/m/ZSQMyIqPTz) | J-Toastie | CC-BY 3.0 | 1040 | GLB | Compound | Yes | A flat alpha-cut quad is far cheaper |
| [Wheelchair](https://poly.pizza/m/0gb5yuNcwbg) | Poly by Google | CC-BY 3.0 | 16964 | GLB | Infirmary | Yes | Far too heavy; build one |
| [Workbench](https://poly.pizza/m/24I9X8aeWTR) | sirkitree | CC-BY 3.0 | 6692 | GLB | Workshop | Yes | Too heavy; build one |
| [Cash register](https://poly.pizza/m/crXBxFOkCIp) | Poly by Google | CC-BY 3.0 | 3194 | GLB | Shops | Yes | Too heavy |
| [Large Electric Generator](https://poly.pizza/m/ZPlQHwiqTp) | miro_art_studio | CC-BY 3.0 | 15786 | GLB | Generator pad | Yes | Too heavy |
| [simple prison](https://opengameart.org/content/simple-prison) | herio | CC0 | not measured | ZIP, 42.9 MB | Reference | Yes | Author says it is for Unity users only |
| [Furniture Pack Low Poly](https://opengameart.org/content/furniture-pack-low-poly) | Cinnamonia | CC-BY 4.0 | not measured | ZIP, 215 KB | Houses | Yes | Spare |
| [Shelf_01](https://polyhaven.com/a/Shelf_01) | Gabriel Radić | CC0 (https://polyhaven.com/license) | 182 | glTF | Farmhouses | Yes | Large textures |
| [wooden_table_02](https://polyhaven.com/a/wooden_table_02) | Serhii Khromov | CC0 (same) | 196 | glTF | Farmhouses | Yes | Large textures |
| [Prison Wall Table](https://sketchfab.com/3d-models/none-8dafe2bef714458fa43eda878be1d817) | chuZz | CC Attribution | 248 | glTF | Cells | No | Sketchfab downloads need an account |
| [Low Poly Prisoner Bed PSX](https://sketchfab.com/3d-models/none-aad2b72c2f3d400e9f57986e94e72ef7) | gabrielsdi18 | CC Attribution | 52 | glTF | Cells | No | Same |
| [Big Prison Door](https://sketchfab.com/3d-models/none-1e99dff1f04c4c288c57763e4c76546a) | Youssou | CC Attribution | 624 | glTF | Cell block | No | Same |

Sketchfab licence and face counts come from its public search results, not from each model page.

### Decisions and warnings

- **Quaternius models are left out.** Poly Pizza and the pack page we opened say CC0, but the maker's licence page (https://quaternius.com/license.html, dated 28 Aug 2026)
  is a custom "Quaternius Asset License" that says it covers the assets wherever they were obtained and forbids passing them on as assets. That is not plainly CC0 or CC-BY.
- kenney.nl refused automated requests (403), so the kit came from Kenney's own upload on OpenGameArt instead.
- Build these ourselves, nothing suitable was found: steel bunk, combination toilet-sink, wall desk and stool, mess tables, servery, hospital bed, wheelchair, medical cabinet, workbench, weight bench, backboard, weapon rack, racking.
- Sharing one atlas: recolour everything to the game's dark palette and bake flat colours into the kit atlas, so each prop costs one material.
