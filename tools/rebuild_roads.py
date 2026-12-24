#!/usr/bin/env python3
"""Rebuilds the island's road network: connected, on the ground, with clean junctions.

    python tools/rebuild_roads.py

Needs numpy and scipy. Run it after `tools/fix_buildings.py` (it reads the fixed colliders
to keep roads out of buildings). Reads the roads the map export wrote,

    crates/zs_game/assets/models/map/map_roads.glb

(kept as `tools/map_export/map_roads.glb` the first time) and writes the new network over
it. Also updates `map_instances.csv` and `map_solids.csv` (trees and props cleared off new
roads, cars set down on the road surface).

What the export had, and what this makes of it:

* 13 straight highways (8.0 to 8.15 m wide) and 43 straight streets (7.2 to 7.65 m) cut
  into 128 m pieces. Every highway stopped 15 to 50 m short of its town's streets, so no
  road actually led into a town. Here each highway end is carried on to the nearest street
  end with a connector of its own width, around nothing (buildings are checked).
* Crossing streets were two quads lying on each other at the same height (z-fighting).
  Here every crossing, T and connection is a junction: the roads stop at its edge and one
  junction surface joins them, so no two surfaces ever overlap. Streets that overshot a
  crossing by a few metres are trimmed back into a T.
* 453 road vertices floated more than 0.3 m (up to 6.9 m) and 36 sank under the land, and
  the game pulled the road toward the camera (`depth_bias`) to hide the rest. Here every
  vertex is set on the drawn terrain (the same triangles `terrain.rs` builds) plus a few
  centimetres, with vertices at most 2 m apart, and checked densely so the land never
  shows through and nothing floats.
* All streets are 7.2 m and all highways 8.0 m; junctions blend between them.
* The street texture (asphalt with a dashed centre line) was laid flat in world metres, so
  its line repeated every 4 m across the street at whatever angle the street ran: streets
  looked hatched. Here it runs along each street, and junctions use the plain asphalt.
* The ten farmhouses had no road. Each gets a 4.5 m lane from its front door to the nearest
  highway, with a T-junction: straight out of the door first, and round the house when the
  highway is behind it (never through or under it).
* Trees and plants floating or sunk more than 0.3 m are set on the land, and pieces left
  over open sea are removed.
"""

import csv
import json
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

from glb_edit import Glb, compact

ROOT = Path(__file__).resolve().parent.parent
ROADS = ROOT / "crates" / "zs_game" / "assets" / "models" / "map" / "map_roads.glb"
TERRAIN = ROOT / "crates" / "zs_game" / "assets" / "terrain"
EXPORT = ROOT / "tools" / "map_export" / "map_roads.glb"
GENERATOR = "RadDead tools/rebuild_roads.py"

HIGHWAY, STREET, LANE = 8.0, 7.2, 4.5
LIFT = 0.06          # road surface above the drawn terrain, metres
TILE_ALONG = 6.0     # metres of road per repeat of the street texture (one centre-line dash)
SPACING = 2.0        # longest road edge, metres
CHUNK = 128.0
GRID, SIDE = 512, 5000.0
CELL = SIDE / (GRID - 1)
SPAWN = (1578.0, 2187.0)
FARMHOUSE = "house_Material_0"
FARM_DOOR = (0.72, 3.8)   # the farmhouse's front door, in its own frame (see fix_buildings.py)
# The farmhouse's walls in its own frame (both rooms, fix_buildings.py `FARM_ROOMS`), grown by
# half a lane and a margin: a lane never runs through or under the house.
FARM_KEEP_OUT = (-9.2 - 3.0, 4.9 + 3.0, -3.85 - 3.0, 3.8 + 3.0)
FARM_LEAD = 8.0           # the lane leaves the door straight ahead this far before it turns
HEIGHTS = np.fromfile(TERRAIN / "terrain_heightfield.bin", dtype="<f4").reshape(GRID, GRID)


def terrain(x, z):
    """Height of the drawn terrain at world (x, z): the triangles `terrain.rs` builds, each cell
    split from (row, col + 1) to (row + 1, col)."""
    x, z = np.asarray(x, float), np.asarray(z, float)
    col = np.clip((x + SPAWN[0]) / CELL, 0, GRID - 1 - 1e-6)
    row = np.clip((z + SPAWN[1]) / CELL, 0, GRID - 1 - 1e-6)
    c0, r0 = np.floor(col).astype(int), np.floor(row).astype(int)
    fc, fr = col - c0, row - r0
    a, b = HEIGHTS[r0, c0], HEIGHTS[r0, c0 + 1]
    d, e = HEIGHTS[r0 + 1, c0], HEIGHTS[r0 + 1, c0 + 1]
    first = a + (b - a) * fc + (d - a) * fr
    second = e + (d - e) * (1 - fc) + (b - e) * (1 - fr)
    return np.where(fc + fr <= 1, first, second)


def surface(x, z):
    """Where the road surface goes: on the highest drawn terrain within half a metre (so the
    land cannot rise through between two road vertices), plus `LIFT`."""
    x, z = np.asarray(x, float), np.asarray(z, float)
    best = terrain(x, z)
    for dx, dz in ((0.5, 0), (-0.5, 0), (0, 0.5), (0, -0.5)):
        best = np.maximum(best, terrain(x + dx, z + dz))
    return best + LIFT


# --- reading the old network ----------------------------------------------------------------

def segments(glb):
    """The straight roads of the export: (start, end, width, kind) on the ground plane."""
    out = []
    for kind_code, kind in ((0, "highway"), (1, "street")):
        tris = []
        for node in glb.doc["nodes"]:
            for prim in glb.doc["meshes"][node["mesh"]]["primitives"]:
                if prim.get("material") == kind_code:
                    attrs, t = glb.primitive_arrays(prim)
                    tris.append(attrs["POSITION"][t])
        tris = np.concatenate(tris)
        verts = tris.reshape(-1, 3)[:, [0, 2]]
        # Pieces of one road share vertices across chunk cuts; overlapping roads do not.
        tree = cKDTree(verts)
        parent = list(range(len(tris)))

        def find(i):
            while parent[i] != i:
                parent[i] = parent[parent[i]]
                i = parent[i]
            return i

        for a, b in tree.query_pairs(0.05):
            ra, rb = find(a // 3), find(b // 3)
            if ra != rb:
                parent[ra] = rb
        groups = {}
        for i in range(len(tris)):
            groups.setdefault(find(i), []).append(i)
        for members in groups.values():
            pts = tris[members].reshape(-1, 3)[:, [0, 2]]
            mid = pts.mean(0)
            _, _, vt = np.linalg.svd(pts - mid, full_matrices=False)
            along = (pts - mid) @ vt[0]
            across = (pts - mid) @ vt[1]
            centre = mid + vt[1] * (across.max() + across.min()) / 2
            out.append([centre + vt[0] * along.min(), centre + vt[0] * along.max(), kind])
    return out


# --- the new network ------------------------------------------------------------------------

class Network:
    def __init__(self):
        self.nodes = []            # positions on the ground plane
        self.edges = []            # (node a, node b, width, material)

    def node(self, p, merge=0.5):
        p = np.asarray(p, float)
        for i, q in enumerate(self.nodes):
            if np.linalg.norm(q - p) < merge:
                return i
        self.nodes.append(p)
        return len(self.nodes) - 1

    def edge(self, a, b, width, material):
        if a != b:
            self.edges.append((a, b, width, material))

    def split(self, edge_index, point):
        """Splits an edge at `point` (on it) and returns the new node."""
        a, b, w, m = self.edges[edge_index]
        n = self.node(point)
        self.edges[edge_index] = (a, n, w, m)
        self.edges.append((n, b, w, m))
        return n


def cross(a0, a1, b0, b1):
    """Where the lines a0-a1 and b0-b1 meet: (t along a, s along b), or None if parallel."""
    da, db = a1 - a0, b1 - b0
    den = da[0] * db[1] - da[1] * db[0]
    if abs(den) < 1e-9:
        return None
    w = b0 - a0
    return (w[0] * db[1] - w[1] * db[0]) / den, (w[0] * da[1] - w[1] * da[0]) / den


def build_network(old, solids, farms, links=()):
    net = Network()
    streets = [(a, b) for a, b, k in old if k == "street"]
    highways = [(a, b) for a, b, k in old if k == "highway"]

    # Streets: trim or extend each end that is near another street into a T, find crossings.
    trimmed = []
    for i, (a, b) in enumerate(streets):
        a, b = a.copy(), b.copy()
        for j, (c, d) in enumerate(streets):
            if i == j:
                continue
            hit = cross(a, b, c, d)
            if hit is None:
                continue
            t, s = hit
            length = np.linalg.norm(b - a)
            if not (-0.02 <= s <= 1.02):
                continue
            # An end within a street's width past (or short of) the other street: snap it there.
            reach = STREET * 1.2 / length
            if abs(t) < reach:
                a = a + (b - a) * t
            elif abs(t - 1) < reach:
                b = a + (b - a) * t
        trimmed.append((a, b))
    street_edges = []
    for a, b in trimmed:
        street_edges.append(len(net.edges))
        net.edge(net.node(a), net.node(b), STREET, 1)
    # Crossings and Ts in the middle of a street become nodes on it.
    changed = True
    while changed:
        changed = False
        for i in range(len(net.edges)):
            a, b, w, m = net.edges[i]
            pa, pb = net.nodes[a], net.nodes[b]
            for k, q in enumerate(net.nodes):
                if k in (a, b):
                    continue
                ab = pb - pa
                t = np.dot(q - pa, ab) / np.dot(ab, ab)
                if 0.02 < t < 0.98 and np.linalg.norm(pa + ab * t - q) < 0.3:
                    net.split(i, q)
                    changed = True
                    break
            if changed:
                break
        if changed:
            continue
        for i in range(len(net.edges)):
            for j in range(i + 1, len(net.edges)):
                a, b, _, _ = net.edges[i]
                c, d, _, _ = net.edges[j]
                if len({a, b, c, d}) < 4:
                    continue
                hit = cross(net.nodes[a], net.nodes[b], net.nodes[c], net.nodes[d])
                if hit and 0.02 < hit[0] < 0.98 and 0.02 < hit[1] < 0.98:
                    point = net.nodes[a] + (net.nodes[b] - net.nodes[a]) * hit[0]
                    n = net.split(i, point)
                    for e in range(len(net.edges)):
                        if net.edges[e][:2] == (c, d):
                            net.split(e, net.nodes[n])
                            break
                    changed = True
                    break
            if changed:
                break

    # Highways, each end carried on to the nearest street end it can reach without crossing a
    # building.
    def ends():
        degree = np.zeros(len(net.nodes), int)
        for a, b, _, m in net.edges:
            if m == 1:
                degree[a] += 1
                degree[b] += 1
        return [i for i, d in enumerate(degree) if d == 1]

    def blocked(p, q, width):
        return any(corridor_hits(p, q, width, s) for s in solids)

    def inside_street(p):
        for ea, eb, w, m in net.edges:
            if m != 1:
                continue
            pa, pb = net.nodes[ea], net.nodes[eb]
            ab = pb - pa
            t = np.clip(np.dot(p - pa, ab) / np.dot(ab, ab), 0.0, 1.0)
            if np.linalg.norm(pa + ab * t - p) < (STREET + HIGHWAY) / 2 + 1.0:
                return True
        return False

    report = []
    retracted = 0
    for a, b in highways:
        # A highway that runs on into a town's streets lies on top of them: pull its end back
        # until it is clear, and let the join below carry it in.
        for end, other in ((0, 1), (1, 0)):
            p, q = (a, b) if end == 0 else (b, a)
            direction = (q - p) / np.linalg.norm(q - p)
            moved = False
            while inside_street(p) and np.linalg.norm(q - p) > 20.0:
                p = p + direction * 1.0
                moved = True
            retracted += moved
            if end == 0:
                a = p
            else:
                b = p
        na, nb = net.node(a, 0.01), net.node(b, 0.01)
        net.edge(na, nb, HIGHWAY, 0)
        for n, other in ((na, nb), (nb, na)):
            p = net.nodes[n]
            out = p - net.nodes[other]
            out = out / np.linalg.norm(out)
            # Carry the highway straight on into the town, to the first street it meets: a T
            # (or the street's end). Without one ahead, to the nearest point of any street.
            choices = []
            for i, (ea, eb, w, m) in enumerate(net.edges):
                if m != 1:
                    continue
                pa, pb = net.nodes[ea], net.nodes[eb]
                hit = cross(p, p + out, pa, pb)
                if hit and 0.0 < hit[0] < 120.0 and -0.05 <= hit[1] <= 1.05:
                    choices.append((hit[0], i, float(np.clip(hit[1], 0.0, 1.0))))
                ab = pb - pa
                for t in (float(np.clip(np.dot(p - pa, ab) / np.dot(ab, ab), 0.0, 1.0)), 0.0, 1.0):
                    q = pa + ab * t
                    d = np.linalg.norm(q - p)
                    turn = np.arccos(np.clip(np.dot((q - p) / max(d, 1e-6), out), -1, 1))
                    # A bend costs like extra distance: straight on is best.
                    choices.append((d + 40.0 * turn, i, t))
            best = None
            for cost, i, t in sorted(choices):
                ea, eb, _, _ = net.edges[i]
                q = net.nodes[ea] + (net.nodes[eb] - net.nodes[ea]) * t
                length = np.linalg.norm(q - p)
                # The way in must not run along another street on its way (z-fighting), only
                # meet the street it joins.
                over = any(inside_street(p + (q - p) * f) for f in np.arange(0.0, max(0.0, 1.0 - (STREET + 2.0) / max(length, 1e-6)), 2.0 / max(length, 1e-6)))
                if length < 120.0 and not over and not blocked(p, q, HIGHWAY):
                    best = (cost, i, t)
                    break
            if best is None:
                raise SystemExit(f"highway end at {p.round(1)} has no street it can reach")
            _, i, t = best
            ea, eb, _, _ = net.edges[i]
            q = net.nodes[ea] + (net.nodes[eb] - net.nodes[ea]) * t
            # Ends of a street (within a road's width) join there; elsewhere the street is split.
            length = np.linalg.norm(net.nodes[eb] - net.nodes[ea])
            if t * length < STREET:
                target = ea
            elif (1 - t) * length < STREET:
                target = eb
            else:
                target = net.split(i, q)
            net.edge(n, target, HIGHWAY, 0)
            report.append(np.linalg.norm(net.nodes[target] - p))

    # Farm lanes, from each front door to the nearest highway, out of the door first and round
    # the house if the highway is behind it.
    lanes = []
    for x, z, yaw in farms:
        path = farm_lane_start(x, z, yaw)
        best = None
        for i, (a, b, w, m) in enumerate(net.edges):
            if m != 0:
                continue
            pa, pb = net.nodes[a], net.nodes[b]
            ab = pb - pa
            t = np.clip(np.dot(path[-1] - pa, ab) / np.dot(ab, ab), 0.05, 0.95)
            q = pa + ab * t
            d = np.linalg.norm(q - path[-1])
            if best is None or d < best[0]:
                best = (d, i, q)
        _, i, q = best
        path = path + farm_lane_around(x, z, yaw, path[-1], q)
        length, grade = 0.0, 0.0
        for p0, p1 in zip(path, path[1:] + [q]):
            run = np.linalg.norm(p1 - p0)
            steps = np.linspace(0, 1, int(run / 2) + 2)
            line = p0[None, :] + (p1 - p0)[None, :] * steps[:, None]
            land = terrain(line[:, 0], line[:, 1])
            if land.min() < 0.5:
                raise SystemExit(f"the lane from the farmhouse at ({x:.1f}, {z:.1f}) would cross water")
            grade = max(grade, np.abs(np.diff(land)).max() / (run / (len(steps) - 1)))
            length += run
        n = net.split(i, q)
        nodes = [net.node(p) for p in path] + [n]
        for a, b in zip(nodes, nodes[1:]):
            net.edge(a, b, LANE, 1)
        lanes.append((length, grade))

    # Roads out of the new settlements (tools/grow_island.py): from the end of the main street
    # straight to the nearest highway, or to the first road it meets on the way.
    joined = []
    for p in links:
        start = net.node(p)
        options = []
        for i, (a, b, w, m) in enumerate(net.edges):
            if m != 0:
                continue
            pa, pb = net.nodes[a], net.nodes[b]
            ab = pb - pa
            t = np.clip(np.dot(p - pa, ab) / np.dot(ab, ab), 0.05, 0.95)
            q = pa + ab * t
            options.append((np.linalg.norm(q - p), i, q))
        found = None
        for _, i, q in sorted(options, key=lambda o: o[0])[:40]:
            # Stop at the first road crossed, so no two roads lie on each other.
            first = (1.0, i, q)
            for k, (a, b, w, m) in enumerate(net.edges):
                if start in (a, b):
                    continue
                hit = cross(p, q, net.nodes[a], net.nodes[b])
                if hit and 0.02 < hit[0] < first[0] and 0.02 < hit[1] < 0.98:
                    first = (hit[0], k, p + (q - p) * hit[0])
            _, i, q = first
            line = p[None, :] + (q - p)[None, :] * np.linspace(0, 1, int(np.linalg.norm(q - p) / 2) + 2)[:, None]
            if terrain(line[:, 0], line[:, 1]).min() >= 0.5 and not blocked(p, q, STREET + 2.0):
                found = (i, q)
                break
        if found is None:
            raise SystemExit(f"no dry way from the settlement at ({p[0]:.1f}, {p[1]:.1f}) to a highway")
        i, q = found
        a, b, _, _ = net.edges[i]
        length = np.linalg.norm(net.nodes[b] - net.nodes[a])
        t = np.dot(q - net.nodes[a], net.nodes[b] - net.nodes[a]) / length ** 2
        if t * length < STREET:
            target = a
        elif (1 - t) * length < STREET:
            target = b
        else:
            target = net.split(i, q)
        net.edge(start, target, STREET, 1)
        joined.append(np.linalg.norm(net.nodes[target] - p))
    report.extend([])
    return net, report, lanes, retracted, joined


def farm_frame(x, z, yaw):
    """The farmhouse's own frame (as Bevy turns it): local (u, v) to world and back."""
    c, s = np.cos(yaw), np.sin(yaw)
    to_world = lambda u, v: np.array([x + u * c + v * s, z - u * s + v * c])
    to_local = lambda p: ((p[0] - x) * c - (p[1] - z) * s, (p[0] - x) * s + (p[1] - z) * c)
    return to_world, to_local


def farm_lane_start(x, z, yaw):
    """The lane's first points: just outside the front door, and straight out from it."""
    to_world, _ = farm_frame(x, z, yaw)
    u, v = FARM_DOOR
    return [to_world(u, v + 1.5), to_world(u, v + FARM_LEAD)]


def farm_lane_around(x, z, yaw, start, goal):
    """Corners that take the lane from `start` (in front of the house) round the house to
    `goal` when the straight way would cross the keep-out box; none when it does not."""
    to_world, to_local = farm_frame(x, z, yaw)
    u0, u1, v0, v1 = FARM_KEEP_OUT
    a, b = np.array(to_local(start)), np.array(to_local(goal))

    def crosses(p, q):
        # Slab test of the segment against the box.
        lo, hi = 0.0, 1.0
        for k, (m0, m1) in enumerate(((u0, u1), (v0, v1))):
            d = q[k] - p[k]
            if abs(d) < 1e-9:
                if not (m0 < p[k] < m1):
                    return False
                continue
            t0, t1 = sorted(((m0 - p[k]) / d, (m1 - p[k]) / d))
            lo, hi = max(lo, t0), min(hi, t1)
        return lo < hi

    if not crosses(a, b):
        return []
    side = u1 if b[0] > (u0 + u1) / 2 else u0
    corners = [np.array([side, a[1]])]
    if crosses(corners[0], b):
        corners.append(np.array([side, v0 if b[1] < v0 else b[1]]))
    return [to_world(*p) for p in corners]


def corridor_hits(p, q, width, solid):
    """Whether a road from `p` to `q` of `width` runs into a solid taller than a kerb that
    stands on the ground (a wall, a trunk)."""
    cx, cz, hx, hz, yaw, base, height = solid
    if height < 0.5 or hx > 30 or hz > 30:
        return False
    d = q - p
    length = np.linalg.norm(d)
    if length < 1e-6:
        return False
    along = d / length
    side = np.array([-along[1], along[0]])
    c = np.array([cx, cz]) - p
    reach = np.hypot(hx, hz)
    u, v = np.dot(c, along), np.dot(c, side)
    return -reach < u < length + reach and abs(v) < width / 2 + reach * 0.7


# --- meshing --------------------------------------------------------------------------------

def junction_radius(net, n):
    widths = [w for a, b, w, _ in net.edges if n in (a, b)]
    if len(widths) < 2:
        return 0.0
    # Far enough out that the edges of two roads meeting at the narrowest angle no longer touch.
    dirs = []
    for a, b, w, _ in net.edges:
        if n in (a, b):
            other = b if a == n else a
            d = net.nodes[other] - net.nodes[n]
            dirs.append((d / np.linalg.norm(d), w))
    worst = np.pi
    for i in range(len(dirs)):
        for j in range(i + 1, len(dirs)):
            worst = min(worst, np.arccos(np.clip(np.dot(dirs[i][0], dirs[j][0]), -1, 1)))
    w = max(widths)
    if worst > np.pi * 0.9:
        # Two roads meeting nearly straight: a short blend only.
        radius = w * 0.5
    else:
        radius = w / 2 / np.tan(max(worst, 0.6) / 2) + 0.5
    # Never past the middle of the shortest road leaving the junction.
    shortest = min(np.linalg.norm(net.nodes[b if a == n else a] - net.nodes[n]) for a, b, _, _ in net.edges if n in (a, b))
    return min(radius, shortest * 0.45)


def ribbon(p, q, width_p, width_q, material, uv_of):
    """A road strip from p to q, vertices at most `SPACING` apart, set on the terrain."""
    d = q - p
    length = np.linalg.norm(d)
    along = d / length
    side = np.array([-along[1], along[0]])
    n_along = max(1, int(np.ceil(length / SPACING)))
    n_across = max(2, int(np.ceil(max(width_p, width_q) / SPACING)))
    rows = []
    for i in range(n_along + 1):
        t = i / n_along
        c = p + d * t
        w = width_p + (width_q - width_p) * t
        rows.append([c + side * w * (k / n_across - 0.5) for k in range(n_across + 1)])
    pts = np.array(rows).reshape(-1, 2)
    tris = []
    cols = n_across + 1
    for i in range(n_along):
        for k in range(n_across):
            a = i * cols + k
            tris += [(a, a + cols, a + 1), (a + 1, a + cols, a + cols + 1)]
    # The texture runs with the road: across it once, along it every `TILE_ALONG` metres, so
    # the street's centre line and edges follow the street.
    uv = np.array([(k / n_across, length * (i / n_along) / TILE_ALONG) for i in range(n_along + 1) for k in range(n_across + 1)])
    return pts, np.array(tris), material, uv


def junction_patch(net, n, radius, material):
    """One surface joining every road at node n: a fan from the middle to the trimmed road ends
    and the arcs between them, with a ring halfway so nothing is far from a vertex."""
    centre = net.nodes[n]
    rim = []
    for a, b, w, _ in net.edges:
        if n not in (a, b):
            continue
        other = b if a == n else a
        d = net.nodes[other] - centre
        d = d / np.linalg.norm(d)
        side = np.array([-d[1], d[0]])
        end = centre + d * radius
        rim += [end - side * w / 2, end + side * w / 2]
    angles = [np.arctan2(p[1] - centre[1], p[0] - centre[0]) for p in rim]
    order = np.argsort(angles)
    rim = [rim[i] for i in order]
    # Close the gaps between road mouths along the circle through the corners.
    outline = []
    for i in range(len(rim)):
        a, b = rim[i], rim[(i + 1) % len(rim)]
        outline.append(a)
        gap = np.linalg.norm(b - a)
        steps = int(np.ceil(gap / SPACING))
        for k in range(1, steps):
            outline.append(a + (b - a) * k / steps)
    pts = [centre] + [centre + (p - centre) * 0.5 for p in outline] + outline
    m = len(outline)
    tris = []
    for i in range(m):
        j = (i + 1) % m
        tris += [(0, 1 + i, 1 + j), (1 + i, 1 + m + i, 1 + j), (1 + j, 1 + m + i, 1 + m + j)]
    pts = np.array(pts)
    # Plain asphalt laid flat in metres: a junction has no one direction for a centre line.
    uv = np.c_[(pts[:, 0] + SPAWN[0]) / 4.0, (pts[:, 1] - 2809.0) / 4.0]
    return pts, np.array(tris), material, uv


def mesh(net):
    """Every road and junction as (ground points, triangles, material)."""
    radius = [junction_radius(net, n) for n in range(len(net.nodes))]
    parts = []
    for a, b, w, m in net.edges:
        pa, pb = net.nodes[a], net.nodes[b]
        d = (pb - pa) / np.linalg.norm(pb - pa)
        p = pa + d * radius[a]
        q = pb - d * radius[b]
        if np.dot(q - p, d) <= 0.5:
            continue
        parts.append(ribbon(p, q, w, w, m, None))
    for n in range(len(net.nodes)):
        if radius[n] > 0:
            materials = {m for a, b, _, m in net.edges if n in (a, b)}
            # Always the plain (highway) asphalt: the street texture's lines have no direction here.
            parts.append(junction_patch(net, n, radius[n], 0))
    return parts


def check(parts):
    """The land never above the road and the road never far above the land, sampled densely."""
    worst_under, worst_float = 0.0, 0.0
    for pts, tris, _, _ in parts:
        y = surface(pts[:, 0], pts[:, 1])
        for t in tris:
            for s, r in ((1 / 3, 1 / 3), (0.1, 0.1), (0.8, 0.1), (0.1, 0.8), (0.45, 0.45), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)):
                p = pts[t[0]] + (pts[t[1]] - pts[t[0]]) * s + (pts[t[2]] - pts[t[0]]) * r
                road = y[t[0]] + (y[t[1]] - y[t[0]]) * s + (y[t[2]] - y[t[0]]) * r
                land = terrain(p[0], p[1])
                worst_under = max(worst_under, land - road)
                worst_float = max(worst_float, road - land)
    return worst_under, worst_float


def write(glb, parts):
    """Replaces every node of the road file with the new pieces, cut into 128 m chunks. A piece's
    material is an index, or (name in the chunk's mesh, index)."""
    doc = glb.doc
    doc["nodes"], doc["meshes"] = [], []
    doc["scenes"] = [{"nodes": []}]
    doc["scene"] = 0
    doc["asset"]["generator"] = GENERATOR
    chunks = {}
    for pts, tris, m, uv in parts:
        mid = pts.mean(0)
        kind, m = m if isinstance(m, tuple) else ("hw" if m == 0 else "st", m)
        key = (int(np.floor(mid[0] / CHUNK)), int(np.floor(mid[1] / CHUNK)), kind, m)
        chunks.setdefault(key, []).append((pts, tris, uv))
    for (cx, cz, kind, m), pieces in sorted(chunks.items()):
        pos, idx, uvs, base = [], [], [], 0
        for pts, tris, uv in pieces:
            y = surface(pts[:, 0], pts[:, 1])
            pos.append(np.c_[pts[:, 0], y, pts[:, 1]])
            idx.append(tris + base)
            uvs.append(uv)
            base += len(pts)
        pos = np.concatenate(pos)
        idx = np.concatenate(idx)
        uv = np.concatenate(uvs)
        # Upward normals from the terrain slope.
        nrm = np.zeros_like(pos)
        for t in idx:
            n = np.cross(pos[t[1]] - pos[t[0]], pos[t[2]] - pos[t[0]])
            if n[1] < 0:
                n = -n
            nrm[t] += n
        nrm /= np.linalg.norm(nrm, axis=1, keepdims=True)
        # Wind every triangle to face up.
        for k, t in enumerate(idx):
            if np.cross(pos[t[1]] - pos[t[0]], pos[t[2]] - pos[t[0]])[1] < 0:
                idx[k] = t[[0, 2, 1]]
        prim = {"attributes": {}, "material": m}
        glb.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv}, idx)
        name = f"road_{kind}_{cx}_{cz}"
        if doc["meshes"] and doc["meshes"][-1]["name"] == name:
            doc["meshes"][-1]["primitives"].append(prim)
            continue
        doc["meshes"].append({"name": name, "primitives": [prim]})
        doc["nodes"].append({"name": name, "mesh": len(doc["meshes"]) - 1})
        doc["scenes"][0]["nodes"].append(len(doc["nodes"]) - 1)


def main():
    EXPORT.parent.mkdir(exist_ok=True)
    current = Glb(ROADS)
    if current.doc["asset"].get("generator") != GENERATOR:
        EXPORT.write_bytes(ROADS.read_bytes())
    old = Glb(EXPORT)
    roads = segments(old)
    # The new settlements' streets and the roads out of them (tools/grow_island.py).
    links = []
    extra = ROOT / "tools" / "map_export" / "extra_roads.csv"
    if extra.exists():
        for row in list(csv.reader(open(extra)))[1:]:
            if row[0] == "street":
                roads.append([np.array([float(row[1]), float(row[2])]), np.array([float(row[3]), float(row[4])]), "street"])
            elif row[0] == "link":
                links.append(np.array([float(row[1]), float(row[2])]))
    report = [f"export: {sum(1 for r in roads if r[2] == 'highway')} highways, {sum(1 for r in roads if r[2] == 'street')} streets"]

    solids = []
    with open(TERRAIN / "map_solids.csv") as f:
        for row in list(csv.reader(f))[1:]:
            solids.append(tuple(float(v) for v in row))
    instances = list(csv.reader(open(TERRAIN / "map_instances.csv")))
    farms = []
    for row in instances[1:]:
        if row[0] == "B" and row[1] == FARMHOUSE:
            farms.append((float(row[2]), float(row[4]), float(row[5])))
    # Building walls (long and thin), not tree trunks (small and square): trees are cleared.
    walls = [s for s in solids if s[6] > 1.5 and min(s[2], s[3]) < 0.4 and max(s[2], s[3]) > 0.45]
    net, joins, lanes, retracted, joined = build_network(roads, walls, farms, links)
    report.append(f"highway ends that ran on over a town's streets, pulled back: {retracted}")
    report.append(f"highway ends joined to their towns: {len(joins)} (gaps of {min(joins):.0f} to {max(joins):.0f} m closed)")
    report.append(f"farm lanes: {len(lanes)}, {min(l for l, _ in lanes):.0f} to {max(l for l, _ in lanes):.0f} m long, "
                  f"steepest {max(g for _, g in lanes) * 100:.0f}% grade")
    if joined:
        report.append(f"roads out of the new settlements: {len(joined)}, {min(joined):.0f} to {max(joined):.0f} m long")
    degree = np.zeros(len(net.nodes), int)
    for a, b, _, _ in net.edges:
        degree[a] += 1
        degree[b] += 1
    report.append(f"junctions: {(degree == 3).sum()} T, {(degree == 4).sum()} crossings, {(degree == 2).sum()} joins; "
                  f"dead ends {(degree == 1).sum()}")
    # Everything connected?
    parent = list(range(len(net.nodes)))

    def find(i):
        while parent[i] != i:
            i = parent[i]
        return i

    for a, b, _, _ in net.edges:
        parent[find(a)] = find(b)
    groups = len({find(i) for i in range(len(net.nodes))})
    report.append(f"separate networks: {groups}")

    parts = mesh(net)
    under, floating = check(parts)
    report.append(f"land above the road at worst {under * 100:.1f} cm, road above the land at worst {floating * 100:.1f} cm")
    if under > 0.0 or floating > 0.5:
        raise SystemExit("\n".join(report) + "\nroad surface check failed")

    # Clear trees, foliage and props off the roads; set cars down on them.
    footprint = []
    for pts, _, _, _ in parts:
        footprint.append(pts)
    road_pts = np.concatenate(footprint)
    road_tree = cKDTree(road_pts)
    cleared = 0
    seated = 0
    kept_rows = [instances[0]]
    removed_at = []
    over_sea = 0
    reseated = 0
    for row in instances[1:]:
        land = float(terrain(float(row[2]), float(row[4])))
        if land < 0.0:
            # Pieces the export left over open sea (a row of foliage samples off the north-west
            # corner, floating 13 m over the water).
            over_sea += 1
            continue
        if row[0] in ("T", "F") and abs(float(row[3]) - land) > 0.3:
            # Trees and plants stand on the land, not up to 0.8 m above or under it.
            row[3] = f"{land:.2f}"
            reseated += 1
        if row[0] in ("T", "F", "D"):
            p = np.array([float(row[2]), float(row[4])])
            if road_tree.query(p)[0] < (2.5 if row[0] == "T" else 1.2):
                cleared += 1
                removed_at.append(p)
                continue
        if row[0] == "C":
            p = np.array([float(row[2]), float(row[4])])
            if road_tree.query(p)[0] < 1.5:
                row[3] = f"{float(surface(p[0], p[1])):.2f}"
                seated += 1
        kept_rows.append(row)
    with open(TERRAIN / "map_instances.csv", "w", newline="") as f:
        csv.writer(f, lineterminator="\n").writerows(kept_rows)
    # Their trunks go too.
    if removed_at:
        gone = cKDTree(np.array(removed_at))
        rows = list(csv.reader(open(TERRAIN / "map_solids.csv")))
        keep = [rows[0]] + [r for r in rows[1:] if not (float(r[2]) < 0.6 and float(r[3]) < 0.6 and gone.query([float(r[0]), float(r[1])])[0] < 0.6)]
        trunks = len(rows) - len(keep)
        with open(TERRAIN / "map_solids.csv", "w", newline="") as f:
            csv.writer(f, lineterminator="\n").writerows(keep)
    else:
        trunks = 0
    report.append(f"trees and plants cleared off the roads: {cleared} (and {trunks} trunk colliders); cars set on the road: {seated}")
    report.append(f"pieces over open sea removed: {over_sea}; trees and plants set back on the land: {reseated}")

    write(current, parts)
    compact(current)
    current.save(ROADS)
    print("\n".join(report))
    print(f"wrote {ROADS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
