"""The painted lines of the roads. They are part of the road's own texture, so they follow every
bend and slope, cannot flicker against the asphalt and cost no triangles.

    python tools/road_lines.py <picture.png>     # writes the texture to look at

The texture is a sheet of four columns, each one road width (8 m) across and 16 m along, that
repeat along the road: highway with a dashed centre line, highway with a solid one (sharp bends),
street, and the mouth of a junction (zebra crossing in its first half, stop line in its second).
Traffic keeps right, as the cars' driver sits on the left. `rework_map.py` maps the roads onto it.
"""
import io
import sys

import numpy as np
from PIL import Image

from world_textures import clouds, picture

NAME = "road_marked"
WIDE, LONG = 8.0, 16.0              # metres of one column
PX = 32                             # pixels a metre, like the plain asphalt's 128 to 4 m
MOUTH = 8.0                         # metres of road a junction's markings take
DASHED, SOLID, STREET, ENDS = range(4)
SHORT = 20.0                        # a road shorter than this between its junctions gets no crossings
BEND = 60.0                         # radius in metres under which the centre line is solid
WHITE, YELLOW = (0.60, 0.59, 0.54), (0.56, 0.43, 0.15)
LINE = 0.17


def texture(asphalt):
    """The sheet, painted on the island's plain asphalt (128 px, 4 m)."""
    rng = np.random.default_rng(16)
    n = int(LONG * PX)
    tiled = np.tile(np.asarray(asphalt.convert("RGB"), float) / 255, (4, 8, 1))
    white, yellow = np.zeros((n, 2 * n)), np.zeros((n, 2 * n))

    def paint(layer, column, u0, u1, v0=0.0, v1=LONG):
        u0, u1 = (np.array((u0, u1)) + WIDE * column) * PX
        layer[round(v0 * PX):round(v1 * PX), round(u0):round(u1)] = 1

    mid = (WIDE - LINE) / 2, (WIDE + LINE) / 2
    for column in (DASHED, SOLID):
        for edge in (0.35, WIDE - 0.35 - LINE):
            paint(white, column, edge, edge + LINE)
    for column in (DASHED, STREET):
        for v in (2.0, 10.0):
            paint(yellow, column, *mid, v, v + 4.0)
    paint(yellow, SOLID, *mid)
    for u in np.arange(0.75, WIDE - 0.8, 1.0):       # the zebra crossing, with its stop line behind it
        paint(white, ENDS, u, u + 0.5, 0.7, 3.3)
    for top, stop in ((0.0, 4.2), (MOUTH, MOUTH + 0.7)):
        paint(white, ENDS, WIDE / 2, WIDE - 0.4, stop, stop + 0.4)
        paint(yellow, ENDS, *mid, stop + 0.4, top + MOUTH)

    # worn off in patches, thinner everywhere, most where the wheels run
    worn = np.hstack([clouds(n, rng, 16, 4), clouds(n, rng, 16, 4)])
    u = (np.arange(2 * n) / PX) % WIDE
    wheels = np.exp(-((np.abs(np.abs(u - WIDE / 2) - 1.9) - 0.75) / 0.3) ** 2)
    left = np.clip((worn - 0.3 - 0.12 * wheels) / 0.14, 0.25, 1) * (0.72 + 0.2 * rng.random(worn.shape))
    out = tiled * (1 - 0.1 * wheels[None, :, None])
    for layer, colour in ((white, WHITE), (yellow, YELLOW)):
        a = (layer * left)[..., None]
        out = out * (1 - a) + np.array(colour) * a
    return picture(out)


def material(glb):
    """The index of the lines' material in the road file, its picture drawn afresh."""
    doc = glb.doc
    view = doc["bufferViews"][doc["images"][0]["bufferView"]]
    start = view.get("byteOffset", 0)
    data = io.BytesIO()
    sheet = texture(Image.open(io.BytesIO(bytes(glb.bin[start:start + view["byteLength"]]))))
    sheet.quantize(128, dither=Image.Dither.NONE).save(data, "PNG", optimize=True)
    while len(glb.bin) % 4:
        glb.bin.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(data.getvalue())})
    glb.bin.extend(data.getvalue())
    for image in doc["images"]:
        if image.get("name") == NAME:
            image["bufferView"] = len(doc["bufferViews"]) - 1
            return [m.get("name") for m in doc["materials"]].index(NAME)
    doc["images"].append({"name": NAME, "mimeType": "image/png", "bufferView": len(doc["bufferViews"]) - 1})
    doc["textures"].append({**doc["textures"][0], "source": len(doc["images"]) - 1})
    doc["materials"].append({"doubleSided": True, "name": NAME, "pbrMetallicRoughness": {
        "baseColorTexture": {"index": len(doc["textures"]) - 1}, "metallicFactor": 0, "roughnessFactor": 0.95}})
    return len(doc["materials"]) - 1


def side_arm(ways):
    """Which of three roads meeting (unit vectors out of the junction) is not the through road."""
    return max(range(3), key=lambda k: -float(ways[(k + 1) % 3] @ ways[(k + 2) % 3]))


def with_mouths(cuts, marks):
    """The road's cross cuts (metres along), with one where each junction's markings end, and which
    markings there is room for."""
    if cuts[-1] - cuts[0] < SHORT:
        return cuts, (None, None)
    extra = [c for c, mark in ((cuts[0] + MOUTH, marks[0]), (cuts[-1] - MOUTH, marks[1])) if mark]
    return np.sort(np.r_[[c for c in cuts if all(abs(c - e) > 0.3 for e in extra)], extra]), marks


def sections(cuts, points, marks, highway, across):
    """The road cut where its markings change: (first cut, last cut, texture coordinates)."""
    last = len(cuts) - 1
    kind = np.full(last, DASHED if highway else STREET)
    if highway:
        d = np.diff(points, axis=0)
        way = np.unwrap(np.arctan2(d[:, 1], d[:, 0]))
        i = np.arange(last)
        a, b = np.maximum(i - 6, 0), np.minimum(i + 6, last - 1)
        sharp = np.abs(way[b] - way[a]) > np.maximum(cuts[b] - cuts[a], 12.0) / BEND
        if len(sharp):
            kind[np.convolve(sharp, np.ones(min(9, len(sharp))), "same") > 0] = SOLID
    if marks[0]:
        kind[cuts[1:] <= cuts[0] + MOUTH + 0.01] = ENDS
    if marks[1]:
        kind[cuts[:-1] >= cuts[-1] - MOUTH - 0.01] = ENDS + 1
    out = []
    edges = np.r_[0, np.nonzero(np.diff(kind))[0] + 1, last]
    for i0, i1 in zip(edges, edges[1:]):
        k, u, v = kind[i0], np.arange(across + 1) / across, cuts[i0:i1 + 1]
        if k >= ENDS:    # seen from the junction, wherever the road was drawn from
            mark, v = (marks[0], v - cuts[0]) if k == ENDS else (marks[1], cuts[-1] - v)
            u = 1 - u if k == ENDS else u    # +u is the right of the drawn direction; the stop line is for who arrives
            v = v + (MOUTH if mark == "stop" else 0.0)
            k = ENDS
        v = v / LONG
        u = (k + 0.004 + 0.992 * u) / 4
        out.append((i0, i1, np.array([(a, b) for b in v for a in u])))
    return out


def check(parts, surface, land):
    """Lines lie on roads (their texture coordinates inside one column) and above the land."""
    lowest = np.inf
    for pts, tris, (_, painted), uv in parts:
        if not painted:
            continue
        column = uv[tris][..., 0] * 4
        assert (np.floor(column.min(1)) == np.floor(column.max(1))).all(), "a road runs across two columns of its texture"
        y = surface(pts[:, 0], pts[:, 1])
        for w in ((1, 1, 1), (4, 1, 1), (1, 4, 1), (1, 1, 4), (1, 1, 0), (0, 1, 1), (1, 0, 1)):
            w = np.array(w) / sum(w)
            at = (pts[tris] * w[None, :, None]).sum(1)
            lowest = min(lowest, float(((y[tris] * w).sum(1) - land(at[:, 0], at[:, 1])).min()))
    return lowest


if __name__ == "__main__":
    from rebuild_roads import ROADS
    from glb_edit import Glb
    road_file = Glb(ROADS)
    seen = road_file.doc["bufferViews"][road_file.doc["images"][0]["bufferView"]]
    texture(Image.open(io.BytesIO(bytes(road_file.bin[seen.get("byteOffset", 0):][:seen["byteLength"]])))).save(sys.argv[1])
