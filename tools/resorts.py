"""Three beach resorts, each its own style, on the island's longest sandy shores (far apart).

Called from add_landmarks.py, which owns the island being edited. Each resort is laid out in a
frame on the shore: u along the beach, v out to sea (+) or inland (-), origin at the waterline.

* Palm Cove Resort: tropical. A timber lodge under a thatched hip roof, bungalows on stilts
  along the beach, a boardwalk, a pool and a thatched beach bar, palms all round.
* Grand Seaview Hotel: modern. An eight-storey white tower with glass-railed balconies and blue
  fins on the sea side, a long pool deck with cabanas, rows of umbrellas on the sand.
* Villa Azure: Mediterranean. Three cream two-storey villas with terracotta hip roofs and blue
  shutters round a pergola and a mosaic pool.
"""
import numpy as np

from add_blocks import SILL, HEAD, STOREY, WALL, add_to_kit, model, weathered
from fix_buildings import to_world
from grow_island import corners, overlap
from make_trees import cone, material, primitive
from world_kit import tint

COLOURS = {"RD_rs_thatch": ((0.2, 0.15, 0.07), "RD_plaster_cream"), "RD_rs_white": ((0.48, 0.48, 0.45), "RD_plaster_cream"),
           "RD_rs_cream": ((0.5, 0.42, 0.3), "RD_plaster_cream"), "RD_rs_terracotta": ((0.32, 0.09, 0.035), "RD_plaster_cream"),
           "RD_rs_azure": ((0.02, 0.1, 0.28), "RD_roof_rust"), "RD_rs_teal": ((0.02, 0.18, 0.2), "RD_roof_rust"),
           "RD_rs_coral": ((0.4, 0.09, 0.06), "RD_plaster_cream"), "RD_rs_canvas": ((0.45, 0.43, 0.38), "RD_plaster_cream"),
           "RD_rs_tile": ((0.22, 0.22, 0.21), "RD_concrete"),
           "RD_lm_metal": ((0.12, 0.13, 0.14), "RD_roof_rust"), "RD_lm_red": ((0.3, 0.04, 0.025), "RD_roof_rust")}
# how each walkable building looks (world_kit.shell)
STYLES = {"Rs_palm_lodge": dict(wall="RD_wood", colour=(1.0, 0.95, 0.9), trim=tint(150, 134, 104), window=(1.6, 0.8, 2.3), seed=81, parapet=0.1, boarded=0.1),
          "Rs_seaview_tower": dict(colour=tint(196, 198, 190), trim=tint(120, 134, 142), base=tint(48, 78, 108), window=(1.9, 0.5, 2.4), spacing=2.9, seed=82, boarded=0.08, broken=0.25),
          "Rs_villa": dict(colour=tint(196, 180, 146), trim=tint(150, 134, 106), base=tint(140, 88, 62), seed=83, boarded=0.15, parapet=0.1, spacing=2.8, margin=2.17)}
POOL = (0.03, 0.2, 0.24, 0.85)
NAMES = ("Palm Cove Resort", "Grand Seaview Hotel", "Villa Azure")


def box(u, v, w, d, y0, y1):
    return (u - w / 2, y0, v - d / 2, u + w / 2, y1, v + d / 2)


def hip(hx, hz, y0, rise, over=0.5):
    """A hip roof over a hx by hz (half sizes) building, eaves at y0, as triangles."""
    x, z = hx + over, hz + over
    ridge = max(x - z, 0.0)
    a, b = np.array((-ridge, y0 + rise, 0.0)), np.array((ridge, y0 + rise, 0.0))
    c = [np.array(p, float) for p in ((-x, y0, -z), (x, y0, -z), (x, y0, z), (-x, y0, z))]
    return [(c[0], a, b), (c[0], b, c[1]), (c[2], b, a), (c[2], a, c[3]), (c[1], b, c[2]), (c[3], a, c[0])]


def umbrella(u, v, colour_name, out):
    out.setdefault("RD_lm_metal", []).append(box(u, v, 0.08, 0.08, 0.0, 2.3))
    out.setdefault(colour_name, []).extend(("tri", t) for t in cone(2.0, 2.6, 1.4, 0.0, 8, at=(u, v)))


def loungers(us, v, out, colour="RD_rs_white"):
    for u in us:
        out.setdefault(colour, []).append(box(u, v, 0.7, 1.9, 0.25, 0.4))
        out[colour].append(box(u, v - 0.75, 0.7, 0.5, 0.4, 0.85))
        out.setdefault("RD_lm_metal", []).append(box(u, v, 0.6, 1.7, 0.0, 0.25))


def pool(u, v, w, d, rim, out):
    out.setdefault("RD_rs_tile", []).append(box(u, v, w + 2 * rim, d + 2 * rim, -0.3, 0.12))
    out.setdefault("RD_rs_pool", []).append(box(u, v, w, d, 0.12, 0.16))


def split(parts):
    """Boxes and triangles of a parts dict, kept apart for the kit."""
    boxes = {k: [p for p in v if p[0] != "tri"] for k, v in parts.items()}
    tris = {k: [p[1] for p in v if p[0] == "tri"] for k, v in parts.items()}
    return {k: v for k, v in boxes.items() if v}, {k: v for k, v in tris.items() if v}


def shutters(hx, hz, floors, out):
    """Blue shutters beside every window of the front (+v) face (the windows of add_blocks.block)."""
    for k in range(floors):
        f = 0.06 + k * STOREY
        centres = (-(hx - 1.67), hx - 1.67) if k == 0 else np.linspace(-(hx - 2.17), hx - 2.17, max(2, int(2 * hx // 3.5)))
        for c in centres:
            for side in (-1, 1):
                out.setdefault("RD_rs_azure", []).append((c + side * 0.95 - 0.25, f + SILL, hz + 0.02, c + side * 0.95 + 0.25, f + HEAD, hz + 0.08))


def find_shores(island, count=3, apart=1800.0):
    """Waterline points on the longest gentle, sandy shores, away from towns, roads and each other:
    (point, unit vector out to sea), best first."""
    from grow_island import CELL, GRID, SPAWN
    h = island.heights
    dry = h > 0
    coast = dry & ~(np.roll(dry, 1, 0) & np.roll(dry, -1, 0) & np.roll(dry, 1, 1) & np.roll(dry, -1, 1))
    rows_, cols_ = np.nonzero(coast)
    pts = np.c_[cols_ * CELL - SPAWN[0], rows_ * CELL - SPAWN[1]]
    ring = np.arange(16) * np.pi / 8
    found = []
    for p in pts:
        around = p + np.c_[np.cos(ring), np.sin(ring)] * 60
        wet = island.ground(around[:, 0], around[:, 1]) < -0.4
        if not wet.any() or wet.all():
            continue
        sea = np.c_[np.cos(ring), np.sin(ring)][wet].mean(0)
        sea /= np.linalg.norm(sea)
        yaw = float(np.arctan2(sea[0], sea[1]))
        # along the beach, 90 m each way, the waterline stays near: a long straight shore
        side = np.arange(-90.0, 91.0, 15.0)
        bx, bz = to_world(p[0], p[1], yaw, side, np.zeros_like(side))
        beach = island.ground(bx, bz)
        inland = island.ground(*to_world(p[0], p[1], yaw, side, np.full_like(side, -60.0)))
        seaward = island.ground(*to_world(p[0], p[1], yaw, side, np.full_like(side, 40.0)))
        if not ((np.abs(beach) < 3.0).all() and (inland > 1.0).all() and (inland < 12.0).all() and (seaward < 0).all()):
            continue
        quad = corners(p[0], p[1], yaw, (-100, 100, -130, 10))
        if any(overlap(quad, q) for q in island.taken):
            continue
        cu, cv = np.meshgrid(np.arange(-100.0, 101.0, 10.0), np.arange(-130.0, 1.0, 10.0))
        site = to_world(p[0], p[1], yaw, cu.ravel(), cv.ravel())
        if island.road(*site).any() or np.hypot(*(island.built - p).T).min() < 180:
            continue
        score = -float(np.ptp(inland)) - 2 * float(np.ptp(beach))
        found.append((score, p, sea, yaw))
    found.sort(key=lambda f: -f[0])
    chosen = []
    for score, p, sea, yaw in found:
        if all(np.hypot(*(p - q)) > apart for q, _, _ in chosen):
            chosen.append((p, sea, yaw))
        if len(chosen) == count:
            break
    if len(chosen) < count:
        raise SystemExit(f"only {len(chosen)} beaches long and quiet enough for a resort")
    return chosen


def build(island, rng):
    """Lays out the three resorts. Returns their (route, room) rows for the walk test and the
    road starts for link_road."""
    kit = island.kit
    for name, (colour, base) in COLOURS.items():
        weathered(kit, name, colour, base)
    water = material(kit, "RD_rs_pool", POOL[:3])
    kit.doc["materials"][water].update(alphaMode="BLEND")
    kit.doc["materials"][water]["pbrMetallicRoughness"].update(baseColorFactor=list(POOL), roughnessFactor=0.1)
    names = [m.get("name") for m in kit.doc["materials"]]

    def mesh(name, parts):
        boxes, tris = split(parts)
        add_to_kit(kit, name, boxes, "RD_concrete", {c: c for c in boxes})
        node = kit.doc["nodes"][kit.node(name)]
        for colour, t in tris.items():
            kit.doc["meshes"][node["mesh"]]["primitives"].append(primitive(kit, t, names.index(colour)))

    walks, starts = [], []
    made = set()

    def walkable(name, floors, hx, hz, roof, frame, u, v, extra=None):
        m, solid, route, top = model(floors, hx, hz, door=(-1.3, 1.3), door_top=2.6, **STYLES[name])
        if name not in made:
            m.write(kit, name)
            node = kit.doc["nodes"][kit.node(name)]
            if roof:
                kit.doc["meshes"][node["mesh"]]["primitives"].append(primitive(kit, hip(hx, hz, top + 0.1, roof[1]), names.index(roof[0])))
            if extra:
                boxes, tris = split(extra)
                add_to_kit(kit, name + "_trim", boxes, "RD_concrete", {c: c for c in boxes})
            made.add(name)
        x, y, z, yaw = place(frame, u, v)
        island.put("B", name, x, y, z, yaw, solid)
        if extra:
            island.put("B", name + "_trim", x, y, z, yaw)
        walks.append(([name, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p],
                      [f"{x:.2f}", f"{z:.2f}", f"{min(hx, hz) - WALL:.2f}"]))

    def place(frame, u, v, turn=0.0):
        p, yaw = frame
        x, z = to_world(p[0], p[1], yaw, u, v)
        return x, float(island.ground(x, z)) + 0.05, z, yaw + turn

    def put(frame, cat, name, u, v, turn=0.0, solids=()):
        x, y, z, yaw = place(frame, u, v, turn)
        island.put(cat, name, x, y, z, yaw, solids)

    def palms(frame, spots):
        for u, v in spots:
            x, y, z, yaw = place(frame, u + rng.uniform(-2, 2), v + rng.uniform(-2, 2), rng.uniform(0, 6.3))
            s = rng.uniform(0.9, 1.3)
            island.rows.append(["T", "tree_palm", f"{x:.2f}", f"{y - 0.05:.2f}", f"{z:.2f}", f"{yaw:.4f}", f"{s:.2f}", f"{s:.2f}", f"{s:.2f}"])
            island.solids.append([f"{x:.2f}", f"{z:.2f}", "0.22", "0.22", "0.0", f"{y:.2f}", "6.00"])

    shores = find_shores(island)
    for k, (p, sea, yaw) in enumerate(shores):
        frame = (p, yaw)
        level = float(np.clip(island.ground(*to_world(p[0], p[1], yaw, 0.0, -70.0)), 2.2, 7.0))
        island.clear(corners(p[0], p[1], yaw, (-105, 105, -135, 8)))
        island.basin(*to_world(p[0], p[1], yaw, 0.0, -75.0), 95.0, level)
        island.taken.append(corners(p[0], p[1], yaw, (-105, 105, -135, 8)))
        starts.append((np.array(to_world(p[0], p[1], yaw, 0.0, -128.0)), NAMES[k]))

        if k == 0:    # Palm Cove: tropical
            walkable("Rs_palm_lodge", 1, 9.0, 6.0, ("RD_rs_thatch", 3.2), frame, 0.0, -78.0)
            hut = {"RD_wood": [box(u, w, 0.25, 0.25, 0.0, 1.0) for u in (-2.3, 2.3) for w in (-2.3, 2.3)]
                   + [box(0, 0, 5.6, 5.6, 0.8, 1.0), box(0, 2.9, 2.2, 1.2, 0.8, 0.95)],
                   "RD_rs_canvas": [box(0, 0, 4.4, 4.4, 1.0, 3.4)], "RD_rs_teal": [box(0, 2.21, 1.0, 0.06, 1.0, 3.0)],
                   "RD_rs_thatch": [("tri", t) for t in hip(2.2, 2.2, 3.4, 2.0, 0.9)]}
            if "Rs_bungalow" not in made:
                mesh("Rs_bungalow", hut)
                made.add("Rs_bungalow")
            for u in (-78.0, -61.0, -44.0, -27.0, 27.0, 44.0, 61.0, 78.0):
                put(frame, "B", "Rs_bungalow", u, -40.0 + abs(u) * 0.08, solids=[(-2.8, 2.8, -2.8, 2.8, -0.3, 3.4)])
            grounds = {"RD_wood": [box(0, -45.0, 2.6, 52.0, 0.0, 0.18)]}
            pool(-24.0, -58.0, 14.0, 7.0, 2.5, grounds)
            grounds["RD_wood"] += [box(24.0 + u, -58.0 + w, 0.3, 0.3, 0.0, 2.8) for u in (-4, 4) for w in (-3, 3)]
            grounds["RD_wood"].append(box(24.0, -58.0, 5.0, 1.0, 0.0, 1.1))
            grounds["RD_rs_thatch"] = [("tri", (t[0] + (24.0, 0, -58.0), t[1] + (24.0, 0, -58.0), t[2] + (24.0, 0, -58.0))) for t in hip(4.0, 3.0, 2.8, 1.8, 0.8)]
            loungers((-34.0, -31.0, -17.0, -14.0), -52.5, grounds)
            mesh("Rs_palm_grounds", grounds)
            put(frame, "B", "Rs_palm_grounds", 0.0, 0.0, solids=[(-31.5, -16.5, -62.0, -54.0, -0.3, 0.12), (19.5, 28.5, -58.5, -57.5, -0.3, 1.1)])
            beach_colour, spots = "RD_rs_coral", [(u, w) for u in np.arange(-90, 91, 14) for w in (-24.0, -66.0, -100.0) if abs(u) > 12]
        elif k == 1:    # Grand Seaview: modern tower
            trim = {"RD_rs_tile": [], "Glass": [], "RD_rs_azure": [], "RD_lm_red": [box(0.0, 0.0, 12.0, 1.0, 25.5, 27.5)]}
            for f in range(1, 8):
                y = 0.06 + f * STOREY
                trim["RD_rs_tile"].append((-10.5, y - 0.2, 7.0, 10.5, y, 8.8))
                trim["Glass"].append((-10.5, y, 8.7, 10.5, y + 1.0, 8.8))
            trim["RD_rs_azure"] += [(u - 0.15, 0.0, 6.9, u + 0.15, 25.0, 7.3) for u in (-11.0, -5.5, 5.5, 11.0)]
            walkable("Rs_seaview_tower", 8, 11.0, 7.0, None, frame, 0.0, -85.0, trim)
            grounds = {}
            pool(0.0, -52.0, 24.0, 8.0, 4.0, grounds)
            grounds["RD_rs_tile"].append(box(0.0, -52.0, 46.0, 22.0, -0.3, 0.1))
            for u in (-19.0, 19.0):
                grounds.setdefault("RD_rs_white", []).append(box(u, -60.0, 4.0, 3.0, 0.1, 2.6))
                grounds.setdefault("RD_rs_azure", []).append(box(u, -60.0, 4.4, 3.4, 2.6, 2.8))
            loungers(np.arange(-12.0, 12.1, 3.0), -44.0, grounds)
            mesh("Rs_seaview_grounds", grounds)
            put(frame, "B", "Rs_seaview_grounds", 0.0, 0.0, solids=[(-21, -17, -61.5, -58.5, -0.3, 2.8), (17, 21, -61.5, -58.5, -0.3, 2.8)])
            beach_colour, spots = "RD_rs_azure", [(u, -26.0) for u in np.arange(-80, 81, 20)] + [(u, -110.0) for u in np.arange(-60, 61, 30)]
        else:    # Villa Azure: Mediterranean
            fronts = {}
            shutters(7.0, 5.0, 2, fronts)
            for i, (u, v) in enumerate(((-26.0, -70.0), (26.0, -70.0), (0.0, -96.0))):
                walkable("Rs_villa", 2, 7.0, 5.0, ("RD_rs_terracotta", 2.4), frame, u, v, fronts)
            grounds = {"RD_wood": []}
            pool(0.0, -62.0, 14.0, 6.0, 2.0, grounds)
            for u in np.arange(-9.0, 9.1, 3.0):
                grounds["RD_wood"] += [box(u, w, 0.25, 0.25, 0.0, 2.7) for w in (-68.0, -56.0)]
            grounds["RD_wood"] += [box(0.0, w, 18.5, 0.3, 2.7, 2.95) for w in (-68.0, -56.0)]
            grounds["RD_wood"] += [box(u, -62.0, 0.2, 12.4, 2.95, 3.1) for u in np.arange(-9.0, 9.1, 1.5)]
            grounds["RD_rs_azure"] = [box(0.0, -62.0, 14.2, 0.2, 0.12, 0.17), box(0.0, -62.0, 0.2, 6.2, 0.12, 0.17)]
            loungers((-6.0, -3.0, 3.0, 6.0), -52.5, grounds)
            mesh("Rs_villa_grounds", grounds)
            put(frame, "B", "Rs_villa_grounds", 0.0, 0.0,
                solids=[(u - 0.13, u + 0.13, w - 0.13, w + 0.13, -0.3, 2.7) for u in np.arange(-9.0, 9.1, 3.0) for w in (-68.0, -56.0)])
            beach_colour, spots = "RD_rs_white", [(u, w) for u in np.arange(-70, 71, 35) for w in (-28.0, -112.0)]

        # the beach: a row of umbrellas and loungers on the sand, in the resort's colour
        name = f"Rs_beach_{k}"
        beach = {}
        umbrella(0.0, 0.0, beach_colour, beach)
        loungers((-0.9, 0.9), 1.2, beach)
        mesh(name, beach)
        for u in np.arange(-80.0, 81.0, 10.0):
            if abs(u) > 4 and rng.random() < 0.8:
                put(frame, "P", name, u, -14.0 + rng.uniform(-2, 2), rng.uniform(-0.3, 0.3) + np.pi)
        palms(frame, spots)
    return walks, starts
