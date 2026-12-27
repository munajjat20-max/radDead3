#!/usr/bin/env python3
"""Turns the towns from houses on grass into streets: pavements with kerbs, shop signs and awnings,
porches and leftovers on the houses, filled alleys, fenced back yards, street furniture, and one
tall landmark per larger town.

    python tools/world_streets.py

Run after forests.py and before world_scenes.py. Pavements go into map_roads.glb, one mesh per
128 m square; the rest are `Pr_` kinds in the map kit. Places come from the houses themselves, whose
fronts all stand 3 m back from the street, and from a fixed seed.
"""
import numpy as np
from scipy.spatial import cKDTree

import concept
import world_props as props
from add_blocks import save_instances
from add_landmarks import Island
from fix_buildings import KIT, ROUTES, SOLIDS, read_csv, solid_row, to_world, write_csv
from glb_edit import Glb, compact
from grow_island import kit_bounds
from rework_map import PLACES
from world_kit import Model

ROADS = KIT.parent / "map_roads.glb"
CHUNK = 128.0
KERB, DEEP = 0.1, 3.3    # height of the pavement and how far it runs from the house front to the road
LANDMARKS = (("Lm_clock_tower", props.clock_tower, "City A", (-3.4, 3.4, -3.4, 3.4)),
             ("Lm_water_tower", props.water_tower, "City B", (-4.4, 4.4, -4.4, 4.4)),
             *(("Lm_church", props.church, town, (-6.6, 6.6, -7.0, 8.6)) for town in ("North Ridge", "Highland", "Southwest Village")))
# which shops a town has; a port has a bar, not a bookshop
CITY = ("grocer", "pharmacy", "cafe", "books", "tailor", "bank", "bar", "laundry", "market")
BRICKTOWN = ("hardware", "butcher", "market", "grocer", "laundry", "bar", "pharmacy", "tailor")
TRADES = {"City A": CITY, "City B": BRICKTOWN, "Port": ("bar", "motel", "hardware", "laundry", "grocer")}
VILLAGE = ("grocer", "hardware", "butcher", "cafe")


def shop_like(name):
    return name.startswith("R3_") or name.startswith("Block")


def pave(squares, frame, u0, u1, v0, v1, y):
    """One stretch of pavement in a house's frame, its kerb toward the road (+v), into its square."""
    x, z, yaw = frame
    cx, cz = to_world(x, z, yaw, (u0 + u1) / 2, (v0 + v1) / 2)
    m = squares.setdefault((int(cx // CHUNK), int(cz // CHUNK)), Model(ground=False))
    top, slab, stone = y + KERB, (0.95, 0.94, 0.9), (1.25, 1.22, 1.15)
    with m.at(x, 0.0, z, yaw):
        m.quad("RD_paving", [(u0, top, v1 - 0.22), (u1, top, v1 - 0.22), (u1, top, v0), (u0, top, v0)], slab)
        m.quad("RD_paving", [(u0, top + 0.01, v1), (u1, top + 0.01, v1), (u1, top + 0.01, v1 - 0.22), (u0, top + 0.01, v1 - 0.22)], stone)
        m.quad("RD_paving", [(u0, y - 0.35, v1), (u1, y - 0.35, v1), (u1, top + 0.01, v1), (u0, top + 0.01, v1)], [c * 0.7 for c in stone])
        for u, s in ((u0, -1), (u1, 1)):
            p = [(u, y - 0.35, v1), (u, y - 0.35, v0), (u, top, v0), (u, top, v1)]
            m.quad("RD_paving", p if s > 0 else [p[1], p[0], p[3], p[2]], slab)


def main():
    island = Island()
    if any(r[1].startswith("Pr_") for r in island.rows[1:]):
        raise SystemExit("streets already dressed; run the chain from rework_map.py first")
    rng = np.random.default_rng(20261223)
    kit, ground = island.kit, island.ground
    kinds = {}

    def kind(name, maker, *args, **kw):
        m, solids = props.made(maker, *args, **kw)
        m.write(kit, name)
        kinds[name] = solids
        return name

    shops = {s: (kind(f"Pr_shop_{s}", props.shopfront, s, 9.6, 2.2, 0.5, 0.22), kind(f"Pr_sign_{s}", lambda m, s=s: m.picture(s, 0.0, 2.87, 0.17, 4.4, 0.42)))
             for s in props.SHOPS}
    yards = [kind(f"Pr_yard_{k}", props.back_yard, k) for k in range(4)]
    alleys = [kind(f"Pr_alley_{k}", props.alley, k, 3.5) for k in range(3)]
    trash = [kind(f"Pr_litter_{k}", props.litter, k, ground=False) for k in range(3)]
    street = {n: kind(f"Pr_{n}", f) for n, f in (("phone", props.phone_box), ("signals", props.signals), ("notice", props.notice), ("shelter", props.shelter))}

    # --- the towns' landmarks, before anything else takes the ground ---------------------------
    for name, maker, town, rect in LANDMARKS:
        if name not in kinds:
            kind(name, maker)
        place = np.asarray(concept.world(PLACES[town][0]), float)
        x, y, z, yaw = island.plot(place, rect, by_road=True, rough=0.6, lift=-0.05)
        island.put("B", name, x, y, z, yaw, kinds[name])
        print(f"{name} {np.hypot(x - place[0], z - place[1]):.0f} m from the middle of {town}, at {x:.0f},{z:.0f}")

    # --- which town each house belongs to ------------------------------------------------------
    bounds = kit_bounds()
    bounds.update({n: (-3.97, 3.97, -3.97, 3.97) for n in ("Block3_A", "Block5_A")})
    towns = list(PLACES)
    centres = cKDTree(np.array([concept.world(PLACES[t][0]) for t in towns]))
    homes = [(r[1], float(r[2]), float(r[3]), float(r[4]), float(r[5])) for r in island.rows[1:]
             if r[0] == "B" and r[1] in bounds and r[1] != "house_Material_0"]
    # the services and landmarks too: nobody's yard may reach into them
    def extent(name):
        node = kit.doc["nodes"][kit.node(name)]
        pos = np.concatenate([kit.primitive_arrays(p)[0]["POSITION"] for p in kit.doc["meshes"][node["mesh"]]["primitives"]])
        return pos[:, 0].min(), pos[:, 0].max(), pos[:, 2].min(), pos[:, 2].max()

    big = [(r[1], float(r[2]), float(r[3]), float(r[4]), float(r[5])) for r in island.rows[1:]
           if r[0] == "B" and r[1].startswith(("Svc_", "Lm_")) and r[1] not in ("Lm_tarn", "Lm_pier", "Lm_ship", "Lm_sts")]
    reach = {**bounds, **{n: extent(n) for n in {h[0] for h in big}}}
    all_built = homes + big
    around = cKDTree(np.array([(h[1], h[3]) for h in all_built]))
    doors = {(r[0], round(float(r[1]), 1), round(float(r[2]), 1)): float(r[4]) for r in read_csv(ROUTES)[1:]}
    squares, count, last, lights = {}, {}, {}, []

    def hang(name, frame, u, v, turn=0.0, cat="P", up=0.0, solids=None):
        x, y, z, yaw = frame
        px, pz = to_world(x, z, yaw, u, v)
        rows = [cat, name, f"{px:.3f}", f"{y + up:.3f}", f"{pz:.3f}", f"{yaw + turn:.4f}", "1.000", "1.000", "1.000"]
        island.rows.append(rows)
        island.solids += [solid_row((px, y + up, pz, yaw + turn), *s) for s in (kinds[name] if solids is None else solids)]
        count[name.rsplit("_", 1)[0] if name.count("_") > 1 else name] = count.get(name.rsplit("_", 1)[0] if name.count("_") > 1 else name, 0) + 1

    for name, x, y, z, yaw in homes:
        away, t = centres.query((x, z))
        town = towns[t] if away < 420 else None
        u0, u1, v0, v1 = bounds[name]
        frame = (x, y, z, yaw)
        at = lambda u, v: to_world(x, z, yaw, np.asarray(u, float), np.asarray(v, float))
        on_road = lambda u, v: island.road(*at(u, v)).astype(bool)
        door = doors.get((name, round(x, 1), round(z, 1)), 0.0)
        near = [all_built[k] for k in around.query_ball_point((x, z), 34.0) if all_built[k][1] != x or all_built[k][3] != z]
        quads = [(h[1], h[3], h[4], reach[h[0]]) for h in near]

        def free(u, v, gap=0.4):
            """No house within `gap` of a point of this frame, and dry."""
            px, pz = at(u, v)
            for hx, hz, hyaw, (a0, a1, b0, b1) in quads:
                c, s = np.cos(hyaw), np.sin(hyaw)
                a, b = (px - hx) * c - (pz - hz) * s, (px - hx) * s + (pz - hz) * c
                if a0 - gap < a < a1 + gap and b0 - gap < b < b1 + gap:
                    return False
            return float(ground(px, pz)) > 0.8

        fronts = on_road(np.linspace(u0, u1, 5), np.full(5, v1 + 4.2)).all()
        if fronts:    # pavement from this house halfway to its neighbours, cut short at a side street
            left, right = u0 - 1.76, u1 + 1.76
            line = np.linspace(v1 - 0.1, v1 + DEEP - 0.3, 4)
            while left < u0 and on_road(np.full(4, left), line).any():
                left += 0.3
            while right > u1 and on_road(np.full(4, right), line).any():
                right -= 0.3
            us, vs = np.meshgrid(np.linspace(left, right, 6), np.linspace(v1, v1 + DEEP, 3))
            g = ground(*at(us.ravel(), vs.ravel()))
            if g.max() - g.min() < 0.3 and not on_road(us[:2].ravel(), vs[:2].ravel() - 0.2).any():
                base = float(g.max())
                pave(squares, (x, z, yaw), left, right, v1 - 0.1, v1 + DEEP, base)
                island.solids.append(solid_row((x, base, z, yaw), left, right, v1 - 0.1, v1 + DEEP, -0.3, KERB))
                count["pavement"] = count.get("pavement", 0) + 1
                walk = (x, base + KERB, z, yaw)
                roll = rng.random()
                # at the end of the front away from the door, and only where it leaves the way in free
                side = u0 + 0.9 if door > 0 else u1 - 0.9
                clear_by = lambda u, half: abs(u - door) > half + 0.8
                if roll < 0.06 and clear_by(side * 0.6, 1.9):
                    hang(street["shelter"], walk, side * 0.6, v1 + 1.9)
                elif roll < 0.10 and clear_by(side, 0.5):
                    hang(street["phone"], walk, side, v1 + 2.2, np.pi)
                elif roll < 0.15 and clear_by(side * 0.8, 1.0):
                    hang(street["notice"], walk, side * 0.8, v1 + 2.3)
                if rng.random() < (0.72 if town in ("City A", "City B") else 0.42):
                    hang(trash[rng.choice(3, p=(0.6, 0.15, 0.25))], walk, rng.uniform(u0, u1), v1 + rng.uniform(1.4, 2.2), rng.uniform(0, 6.3), "D")
                corner = left > u0 - 1.4 or right < u1 + 1.4
                if corner and town in ("City A", "City B") and rng.random() < 0.3:
                    end = left + 0.4 if left > u0 - 1.4 else right - 0.4
                    spot = at(end, v1 + 2.5)
                    if all(np.hypot(spot[0] - a, spot[1] - b) > 11 for a, b in lights):    # one to a corner
                        lights.append(spot)
                        hang(street["signals"], walk, end, v1 + 2.5)

        if town and shop_like(name):    # a trade, never the same as the last one in this town
            trades = TRADES.get(town, VILLAGE)
            choice = str(rng.choice([s for s in trades if s != last.get(town)]))
            last[town] = choice
            hang(shops[choice][0 if name.startswith("R3_") else 1], frame, 0.0, v1 - (0.06 if name.startswith("R3_") else 0.0), solids=[])
        elif name.startswith("R2_") and rng.random() < 0.92:
            extra = str(rng.choice(["porch", "dish", "boards", "store"], p=(0.3, 0.25, 0.25, 0.2)))
            roof = {"R2_A": 2.6, "R2_B": 2.7, "R2_C": 2.4, "R2_D": 2.5, "R2_E": 2.4, "R2_F": 2.4}[name[:4]]
            made = f"Pr_{extra}_{name[3]}"
            if made not in kinds:
                kind(made, props.house_extra, extra, u0, u1, roof)
            if not (extra == "store" and abs(door) > u1 - 2.4):
                hang(made, frame, 0.0, v1 - 0.06, solids=[])

        # the gap on the +u side, when a neighbour stands across it
        mid = u1 + 1.75
        if town and fronts and not free(u1 + 4.6, v1 - 1.5) and free(mid, v1 - 1.5, 0.9) and rng.random() < 0.75:
            hang(alleys[rng.integers(3)], frame, mid, v1 - 1.5)
        # the yard behind, up to 7 m deep
        if town and rng.random() < 0.80 and all(free(u, v0 - d) and not on_road(u, v0 - d) for u in (-4.2, 0, 4.2) for d in (1.5, 4.0, 6.4)):
            px, pz = at(np.array((-4, 0, 4, 0)), np.array((v0 - 6, v0 - 6, v0 - 6, v0 - 2)))
            g = ground(px, pz)
            if np.ptp(g) < 0.5:
                island.clear(np.array([at(u, v) for u, v in ((-4.6, v0 - 6.8), (4.6, v0 - 6.8), (4.6, v0 - 0.8), (-4.6, v0 - 0.8))]).reshape(4, 2))
                hang(yards[rng.integers(4)], (x, float(g.min()) + 0.02, z, yaw), 0.0, v0)

    roads = Glb(ROADS)
    for (i, j), m in sorted(squares.items()):
        m.write(roads, f"pave_{i}_{j}")
    compact(roads)
    roads.save(ROADS)
    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(kit)
    kit.save(KIT)
    print(f"pavement in {len(squares)} squares, {sum(m.triangles() for m in squares.values())} triangles; {count}")
    assert count["pavement"] > 500 and count["Pr_shop"] > 100, "the towns came out bare"


if __name__ == "__main__":
    main()
