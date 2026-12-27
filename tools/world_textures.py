"""The four neutral materials of the hand-made buildings (`world_kit.py`), drawn from fixed seeds:
`RD_render` (grimy plaster), `RD_sheet` (painted corrugated metal), `RD_signs` (invented shop and
service names) and `RD_decor` (doors, shutters, boards, posters, graffiti, wire; cut out by alpha).

    python tools/world_textures.py <folder>     # writes them as PNGs to look at
"""
import io
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

FONT = "/usr/share/fonts/truetype/liberation/LiberationSansNarrow-Bold.ttf"
if not os.path.exists(FONT):    # Windows: the letters Liberation was drawn to replace, just as wide
    FONT = "C:/Windows/Fonts/ARIALNB.TTF"


def noise(size, cells, rng):
    """Smooth tiling noise, 0 to 1."""
    grid = rng.random((cells, cells))
    at = np.arange(size) * cells / size
    i, f = at.astype(int), at % 1
    f = f * f * (3 - 2 * f)
    j = (i + 1) % cells
    a = grid[i][:, i] * (1 - f) + grid[i][:, j] * f
    b = grid[j][:, i] * (1 - f) + grid[j][:, j] * f
    return a * (1 - f[:, None]) + b * f[:, None]


def clouds(size, rng, start=4, octaves=5):
    out = sum(noise(size, start * 2 ** k, rng) / 2 ** k for k in range(octaves))
    return (out - out.min()) / (out.max() - out.min())


def picture(values):
    return Image.fromarray((np.clip(values, 0, 1) * 255).astype(np.uint8))


def render_texture(size=512, brick_shows=False):
    """Pale render, 5 m a side: rain streaks, hairline cracks, damp, chips down to a dark undercoat, or
    to the brick (the walls of the old houses). Plain enough for metal, wood and cloth too."""
    rng = np.random.default_rng(11)
    v = 0.74 + 0.16 * (clouds(size, rng) - 0.5) + 0.05 * (rng.random((size, size)) - 0.5)
    streak = clouds(size, rng, 16, 3)[7][None, :] * clouds(size, rng, 2, 3)
    v = v - 0.22 * np.clip(streak - 0.38, 0, 1)
    image = np.stack([v, v * 0.985, v * 0.94], -1)
    damp = np.clip(clouds(size, rng, 3, 4) - 0.68, 0, 1)[..., None] * 1.3
    image = image * (1 - damp * np.array([0.5, 0.42, 0.55]))
    bare = clouds(size, rng, 4, 5)
    rows, cols = np.mgrid[:size, :size]
    course = rows // 8
    shifted = cols + (course % 2) * 10
    tone = 0.8 + 0.4 * rng.random((size // 8 + 1, size // 20 + 2))
    brick = np.array([0.40, 0.25, 0.2]) * tone[course, shifted // 20][..., None]
    brick = np.where(((rows % 8 == 0) | (shifted % 20 == 0))[..., None], 0.42, brick)
    image = np.where((bare > 0.86)[..., None], brick if brick_shows else image * 0.62, image)
    image = np.where(((bare > 0.845) & (bare <= 0.86))[..., None], image * 0.72, image)
    out = picture(image)
    draw = ImageDraw.Draw(out)
    for _ in range(9):
        p, a = rng.uniform(0, size, 2), rng.uniform(0, 6.3)
        for _ in range(rng.integers(8, 22)):
            a += rng.normal(0, 0.5)
            q = p + 9 * np.array((np.cos(a), np.sin(a)))
            draw.line([*p, *q], fill=(112, 108, 100))
            p = q
    return out


def sheet_texture(size=256):
    """Painted corrugated sheet, 2.5 m a side: ribs, a lap joint, chips and thin rust runs."""
    rng = np.random.default_rng(12)
    rib = 0.70 + 0.13 * np.sin(np.arange(size) * 2 * np.pi * 16 / size)
    v = np.broadcast_to(rib, (size, size)) * (0.88 + 0.2 * clouds(size, rng)) - 0.04 * rng.random((size, size))
    image = np.repeat(v[..., None], 3, -1)
    image[[0, 1, size // 2, size // 2 + 1]] *= 0.55
    runs = clouds(size, rng, 24, 3)[3][None, :] * clouds(size, rng, 2, 3)
    amount = np.clip((clouds(size, rng, 10, 5) - 0.8) * 6, 0, 0.8) + np.clip((runs - 0.5) * 2, 0, 0.5)
    amount = np.clip(amount, 0, 0.85)[..., None]
    return picture(image * (1 - amount) + np.array([0.33, 0.17, 0.09]) * amount)


# Sign cells are 256 by 32 pixels, two columns by thirty-two rows: (text, board, letters). Add new ones at
# the end: the first sixteen rows are drawn on their own, so what is there stays as it is.
SIGNS = {
    "hospital": ("CALDER GENERAL HOSPITAL", (196, 194, 184), (128, 22, 18)),
    "emergency": ("EMERGENCY  >", (138, 24, 18), (225, 220, 208)),
    "clinic": ("HOLLOWAY CLINIC", (196, 198, 188), (22, 92, 52)),
    "police": ("CALDER POLICE", (26, 40, 74), (222, 220, 208)),
    "fire": ("FIRE STATION No. 3", (128, 24, 16), (232, 214, 160)),
    "fuel": ("PETRAX", (205, 128, 24), (32, 28, 26)),
    "no_fuel": ("NO FUEL  NO CASH", (34, 34, 32), (206, 150, 60)),
    "prison": ("BLACKMOOR PRISON", (92, 92, 88), (24, 24, 24)),
    "port": ("CALDER PORT AUTHORITY", (34, 62, 78), (216, 214, 200)),
    "terminal": ("CALDER ISLAND AIRPORT", (46, 54, 62), (222, 216, 196)),
    "quarry": ("STONEFELL QUARRY", (190, 142, 34), (30, 28, 24)),
    "danger": ("DANGER  KEEP OUT", (178, 134, 26), (24, 22, 20)),
    "quarantine": ("QUARANTINE ZONE", (150, 30, 22), (230, 224, 206)),
    "evac": ("EVACUATION POINT B", (38, 78, 52), (224, 222, 206)),
    "check": ("MILITARY CHECKPOINT", (52, 58, 40), (214, 210, 186)),
    "stop": ("STOP  HAVE PAPERS READY", (150, 30, 22), (230, 224, 206)),
    "triage": ("TRIAGE  WAIT HERE", (200, 198, 188), (150, 26, 20)),
    "grocer": ("ORCHARD GROCERS", (44, 84, 48), (222, 208, 160)),
    "pharmacy": ("NORTHGATE PHARMACY", (190, 196, 186), (20, 96, 60)),
    "cafe": ("THE BLUE KETTLE", (38, 66, 92), (226, 214, 180)),
    "hardware": ("DUNMORE HARDWARE", (96, 42, 24), (228, 206, 156)),
    "butcher": ("HARGROVE BUTCHERS", (110, 28, 26), (228, 220, 200)),
    "books": ("LANTERN BOOKS", (52, 42, 62), (222, 200, 150)),
    "laundry": ("QUICKSPIN LAUNDRY", (62, 104, 116), (228, 226, 214)),
    "bar": ("THE LAST FERRY", (30, 30, 34), (196, 72, 44)),
    "tailor": ("FENN & SONS TAILORS", (58, 52, 44), (214, 196, 150)),
    "motel": ("HARBOUR ROOMS", (62, 44, 38), (222, 190, 130)),
    "garage": ("RIDGE ROAD GARAGE", (168, 120, 34), (30, 28, 26)),
    "market": ("CITY MARKET", (150, 62, 28), (232, 218, 176)),
    "bank": ("ISLAND SAVINGS BANK", (54, 66, 60), (206, 186, 120)),
    "farm": ("ALIVE HERE  HONK TWICE", (108, 78, 48), (226, 220, 200)),
    "turn": ("TURN BACK", (104, 76, 46), (196, 34, 24)),
    "police_post": ("VILLAGE POLICE", (26, 40, 74), (222, 220, 208)),
    "fire_post": ("VOLUNTEER FIRE BRIGADE", (128, 24, 16), (232, 214, 160)),
    "bus_station": ("CALDER BUS STATION", (30, 72, 84), (226, 222, 204)),
    "bay_1": ("BAY 1  HARBOUR", (30, 32, 34), (214, 158, 52)),
    "bay_2": ("BAY 2  CITY", (30, 32, 34), (214, 158, 52)),
    "bay_3": ("BAY 3  CANCELLED", (30, 32, 34), (190, 60, 40)),
    "no_bus": ("NO SERVICE", (34, 34, 32), (206, 150, 60)),
    "tickets": ("TICKETS", (30, 72, 84), (226, 222, 204)),
    "school": ("CALDER SCHOOL", (58, 40, 34), (226, 206, 156)),
    "town_hall": ("TOWN HALL", (150, 146, 132), (38, 34, 30)),
    "post_office": ("POST OFFICE", (124, 28, 22), (230, 208, 142)),
    "library": ("PUBLIC LIBRARY", (44, 62, 54), (224, 208, 164)),
    "supermarket": ("GOODMORROW FOODS", (206, 196, 168), (150, 48, 30)),
    "substation": ("ISLAND ELECTRIC", (52, 62, 66), (222, 190, 80)),
    "voltage": ("DANGER  HIGH VOLTAGE", (178, 134, 26), (24, 22, 20)),
    "waterworks": ("CALDER WATER WORKS", (34, 62, 88), (222, 220, 206)),
    "enquiries": ("ENQUIRIES", (188, 184, 168), (36, 40, 46)),
    "shelter": ("SHELTER FULL  GO SOUTH", (178, 172, 152), (142, 24, 18)),
    "boil": ("DO NOT DRINK", (150, 30, 22), (230, 224, 206)),
    "block_a": ("CELL BLOCK A", (60, 66, 62), (216, 210, 190)),
    "segregation": ("SEGREGATION UNIT", (112, 34, 26), (226, 218, 200)),
    "infirmary": ("INFIRMARY", (196, 196, 186), (128, 22, 18)),
    "visits": ("VISITORS  ONE HOUR", (52, 66, 78), (220, 214, 196)),
    "mess": ("MESS HALL", (84, 78, 58), (226, 216, 186)),
    "workshops": ("WORKSHOP  COUNT ALL TOOLS", (168, 124, 34), (30, 28, 24)),
    "control": ("CONTROL ROOM  STAFF ONLY", (34, 44, 60), (218, 214, 200)),
    "armoury": ("ARMOURY  SIGN FOR KEYS", (52, 58, 40), (214, 210, 186)),
    "intake": ("INTAKE  FACE THE WALL", (66, 62, 56), (222, 206, 160)),
    "chapel": ("CHAPEL AND LIBRARY", (72, 54, 42), (222, 204, 160)),
    "lockdown": ("LOCKDOWN  STAY IN CELL", (150, 30, 22), (230, 224, 206)),
    "vehicle_bay": ("ALL VEHICLES SEARCHED", (178, 134, 26), (24, 22, 20)),
}


def fitted(draw, text, width, height):
    """The largest font whose `text` fits the box."""
    points = int(height)
    while points > 6:
        font = ImageFont.truetype(FONT, points)
        x0, y0, x1, y1 = draw.textbbox((0, 0), text, font=font)
        if x1 - x0 <= width and y1 - y0 <= height * 0.8:
            break
        points -= 1
    return font, (x0, y0, x1, y1)


def signs_half(signs, seed):
    sheet = Image.new("RGB", (1024, 1024))
    draw = ImageDraw.Draw(sheet)
    for k, (text, board, letters) in enumerate(signs):
        x, y = 512 * (k % 2), 64 * (k // 2)
        draw.rectangle([x, y, x + 511, y + 63], fill=board, outline=tuple(int(c * 0.55) for c in board), width=4)
        font, (x0, y0, x1, y1) = fitted(draw, text, 450, 58)
        draw.text((x + 256 - (x0 + x1) / 2, y + 32 - (y0 + y1) / 2), text, font=font, fill=letters)
    out = np.asarray(sheet.resize((512, 512), Image.LANCZOS), float) / 255
    rng = np.random.default_rng(seed)
    out = out * (1 - 0.5 * clouds(512, rng, 8, 5)[..., None])
    chips = clouds(512, rng, 32, 3) > 0.88
    out[chips] = out[chips] * 0.4 + np.array([0.12, 0.08, 0.06])
    return out


def signs_texture():
    signs = list(SIGNS.values())
    return picture(np.concatenate([signs_half(signs[:32], 14), signs_half(signs[32:], 16)]))


# Cells of the decor sheet: (x, y, width, height) in pixels of 512.
DECOR = {
    "shutter": (0, 0, 128, 128), "shutter_tag": (128, 0, 128, 128), "door_steel": (256, 0, 64, 128),
    "door_wood": (320, 0, 64, 128), "door_glass": (384, 0, 128, 128),
    "boards": (0, 128, 96, 96), "boards_x": (96, 128, 96, 96), "dark": (192, 128, 64, 96), "curtain": (256, 128, 64, 96),
    "vent": (320, 128, 64, 64), "goods": (384, 128, 128, 64), "hazard": (384, 192, 128, 24),
    "poster_missing": (0, 224, 48, 64), "poster_zone": (48, 224, 48, 64), "poster_evac": (96, 224, 48, 64), "poster_strain": (144, 224, 48, 64),
    "tag_hear": (0, 288, 192, 48), "tag_help": (0, 336, 192, 48), "tag_out": (0, 384, 192, 48), "tag_dead": (0, 432, 192, 48),
    "fence": (192, 224, 128, 128), "wire": (320, 224, 192, 48), "blood": (320, 272, 96, 96), "hand": (416, 272, 48, 64),
    "papers": (192, 352, 128, 96), "cross_red": (464, 272, 48, 48), "cross_green": (464, 320, 48, 48),
    "helipad": (320, 368, 96, 96), "star": (416, 368, 48, 48), "arrow": (464, 368, 48, 96), "white": (416, 416, 16, 16),
    "timetable": (192, 448, 48, 64), "bus_stop": (240, 448, 48, 64), "panel": (320, 464, 96, 48), "bookcase": (416, 464, 96, 48),
}


def decor_texture():
    rng = np.random.default_rng(13)
    image = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))    # drawn at twice the size
    draw = ImageDraw.Draw(image)
    cell = lambda name: [v * 2 for v in DECOR[name]]

    def rect(name, colour, inset=0):
        x, y, w, h = cell(name)
        draw.rectangle([x + inset, y + inset, x + w - 1 - inset, y + h - 1 - inset], fill=colour)
        return x, y, w, h

    def write(name, lines, ink, y0, y1, wobble=0.0, stroke=0):
        """Lines of text spread over y0..y1 (shares of the cell's height)."""
        x, y, w, h = cell(name)
        step = h * (y1 - y0) / len(lines)
        for k, line in enumerate(lines):
            font, (_, top, _, bottom) = fitted(draw, line, w * 0.9 - 2 * stroke, step)
            left = x + (w - draw.textlength(line, font=font)) / 2
            for letter in line:
                draw.text((left, y + h * y0 + step * (k + 0.5) - (top + bottom) / 2 + rng.normal(0, wobble)), letter, font=font,
                          fill=ink, stroke_width=stroke, stroke_fill=ink)
                left += draw.textlength(letter, font=font)

    for name in ("shutter", "shutter_tag"):
        x, y, w, h = rect(name, (118, 120, 116))
        for k in range(0, h, 8):
            draw.line([x, y + k, x + w - 1, y + k], fill=(74, 76, 74), width=2)
            draw.line([x, y + k + 3, x + w - 1, y + k + 3], fill=(146, 148, 142), width=1)
        draw.rectangle([x, y + h - 14, x + w - 1, y + h - 1], fill=(70, 70, 68))
    write("shutter_tag", ["ALL GONE", "SORRY"], (138, 30, 24), 0.22, 0.78, 4, 2)
    x, y, w, h = rect("door_steel", (86, 94, 92))
    draw.rectangle([x + 8, y + 12, x + w - 9, y + h - 12], outline=(56, 62, 60), width=3)
    draw.rectangle([x + 34, y + 30, x + w - 34, y + 84], fill=(24, 30, 32), outline=(52, 56, 54), width=3)
    draw.rectangle([x + w - 26, y + 128, x + w - 16, y + 152], fill=(150, 146, 130))
    x, y, w, h = rect("door_wood", (92, 62, 40))
    for k in range(4):
        a, b = x + 14 + (k % 2) * 52, y + 20 + (k // 2) * 116
        draw.rectangle([a, b, a + 46, b + 100], outline=(54, 36, 24), width=4)
    x, y, w, h = rect("door_glass", (50, 54, 54))
    for k in range(2):
        draw.rectangle([x + 12 + k * 122, y + 14, x + 122 + k * 122, y + h - 30], fill=(20, 28, 32), outline=(88, 92, 90), width=3)
    draw.line([x + 30, y + 30, x + 90, y + 160, x + 50, y + 120], fill=(130, 146, 150), width=2)
    for name in ("boards", "boards_x"):
        x, y, w, h = rect(name, (16, 16, 17))
        for at, lean in ((0.08, 0.04), (0.32, -0.04), (0.56, 0.05), (0.79, -0.03)):
            tone = rng.uniform(0.75, 1.15)
            t = h * 0.17
            draw.polygon([(x, y + h * at), (x + w - 1, y + h * (at + lean)), (x + w - 1, y + h * (at + lean) + t), (x, y + h * at + t)],
                         fill=tuple(int(v * tone) for v in (112, 86, 58)), outline=(44, 32, 22))
            for side in (0.05, 0.93):
                draw.ellipse([x + w * side, y + h * at + t * 0.45, x + w * side + 4, y + h * at + t * 0.45 + 4], fill=(30, 28, 26))
        if name == "boards_x":
            draw.polygon([(x, y + h * 0.05), (x + w * 0.14, y), (x + w - 1, y + h * 0.93), (x + w * 0.88, y + h - 1)], fill=(126, 98, 66), outline=(44, 32, 22))
    x, y, w, h = rect("dark", (13, 15, 17))
    for _ in range(5):    # shards left in the frame
        p = rng.uniform(0, w - 24)
        draw.polygon([(x + p, y + h - 1), (x + p + 22, y + h - 1), (x + p + rng.uniform(0, 22), y + h - rng.uniform(20, 70))], fill=(58, 74, 80))
    x, y, w, h = rect("curtain", (22, 24, 26))
    for k in range(0, int(w * 0.72), 8):
        tone = 96 + int(34 * np.sin(k * 0.6))
        draw.rectangle([x + k, y, x + k + 7, y + h * (0.98 if k < w * 0.4 else 0.7)], fill=(tone, int(tone * 0.9), int(tone * 0.74)))
    x, y, w, h = rect("vent", (120, 122, 118))
    draw.ellipse([x + 12, y + 12, x + w - 12, y + h - 12], fill=(34, 36, 36), outline=(80, 82, 80), width=4)
    for a in np.arange(4) * np.pi / 4:
        c, s = np.cos(a) * w * 0.4, np.sin(a) * w * 0.4
        draw.line([x + w / 2 - c, y + h / 2 - s, x + w / 2 + c, y + h / 2 + s], fill=(94, 96, 94), width=3)
    x, y, w, h = rect("goods", (20, 18, 17))
    for shelf in range(1, 4):
        at, foot = x + 6, y + shelf * h / 3
        while at < x + w - 24:
            wide, tall = rng.uniform(8, 20), rng.uniform(16, 32)
            if rng.random() < 0.45:
                c = [(134, 48, 36), (150, 118, 48), (58, 88, 70), (62, 78, 104), (150, 144, 126)][rng.integers(5)]
                draw.rectangle([at, foot - tall, at + wide, foot - 4], fill=c)
            at += wide + 3
        draw.rectangle([x, foot - 4, x + w - 1, foot - 1], fill=(92, 84, 72))
    x, y, w, h = rect("hazard", (190, 144, 30))
    stripe = (np.add(*np.mgrid[:h, :w]) // 24) % 2 == 0
    for r in range(h):
        for c in np.nonzero(stripe[r])[0]:
            image.putpixel((x + int(c), y + r), (26, 25, 24, 255))
    for name, board, ink, lines in (
            ("poster_missing", (196, 188, 166), (40, 36, 34), ["MISSING"]),
            ("poster_zone", (170, 40, 30), (232, 226, 208), ["BY ORDER", "ZONE C", "IS", "CLOSED"]),
            ("poster_evac", (48, 88, 62), (226, 222, 204), ["FERRY", "PIER 1", "LAST BOAT", "06:00"]),
            ("poster_strain", (206, 200, 178), (34, 62, 92), ["STRAIN-B", "IS A", "CURE", "STAY CALM"])):
        x, y, w, h = rect(name, board, 2)
        write(name, lines, ink, 0.05, 0.3 if len(lines) == 1 else 0.95)
        if name == "poster_missing":
            draw.rectangle([x + 22, y + 42, x + w - 22, y + 106], fill=(96, 90, 80))
            draw.ellipse([x + 34, y + 48, x + w - 34, y + 82], fill=(150, 138, 118))
            draw.rectangle([x + 28, y + 86, x + w - 28, y + 106], fill=(120, 60, 50))
    for name, line, ink in (("tag_hear", "THEY HEAR YOU", (150, 28, 22)), ("tag_help", "HELP 4 ALIVE", (200, 196, 182)),
                            ("tag_out", "NO WAY OUT", (28, 28, 30)), ("tag_dead", "DO NOT OPEN", (150, 28, 22))):
        write(name, [line], ink, 0.05, 0.75, 3, 1)
        x, y, w, h = cell(name)
        for _ in range(9):    # the paint has run
            p, top = x + rng.uniform(24, w - 24), y + h * 0.5
            draw.line([p, top, p, top + rng.uniform(10, h * 0.42)], fill=ink, width=2)
    x, y, w, h = cell("fence")
    rows, cols = np.mgrid[:h, :w]
    wires = ((rows + cols) % 32 < 3) | ((rows - cols) % 32 < 3) | (rows < 6) | (rows >= h - 6)
    for r, c in zip(*np.nonzero(wires)):
        image.putpixel((x + int(c), y + int(r)), (112, 114, 110, 255))
    x, y, w, h = cell("wire")
    for k in range(0, w - 80, 24):
        draw.ellipse([x + k, y + 8, x + k + 78, y + h - 8], outline=(126, 126, 120), width=3)
    x, y, w, h = cell("blood")
    for _ in range(46):
        r = rng.exponential(9) + 2
        p = np.array((x + w / 2, y + h / 2)) + rng.normal(0, 26, 2)
        if x + r < p[0] < x + w - r and y + r < p[1] < y + h - r:
            draw.ellipse([p[0] - r, p[1] - r, p[0] + r, p[1] + r], fill=(66, 12, 9))
    x, y, w, h = cell("hand")
    draw.ellipse([x + 26, y + 46, x + 70, y + 92], fill=(84, 14, 11))
    for k in range(4):
        draw.line([x + 32 + k * 11, y + 54, x + 24 + k * 16, y + 14 + abs(k - 1.5) * 6], fill=(84, 14, 11), width=9)
    draw.line([x + 66, y + 74, x + 86, y + 54], fill=(84, 14, 11), width=9)
    draw.line([x + 44, y + 88, x + 42, y + 122], fill=(84, 14, 11), width=8)
    x, y, w, h = cell("papers")
    for _ in range(26):
        p, a, s = (x + rng.uniform(18, w - 18), y + rng.uniform(18, h - 18)), rng.uniform(0, 6.3), rng.uniform(7, 13)
        tone = int(rng.uniform(120, 186))
        draw.polygon([(p[0] + s * np.cos(a + b), p[1] + s * np.sin(a + b)) for b in (0.6, 2.5, 3.8, 5.7)], fill=(tone, int(tone * 0.96), int(tone * 0.84)))
    for name, ink in (("cross_red", (150, 26, 20)), ("cross_green", (24, 104, 60))):
        x, y, w, h = rect(name, (206, 202, 190))
        t = w / 6
        draw.rectangle([x + w / 2 - t, y + 12, x + w / 2 + t, y + h - 12], fill=ink)
        draw.rectangle([x + 12, y + h / 2 - t, x + w - 12, y + h / 2 + t], fill=ink)
    x, y, w, h = cell("helipad")
    draw.ellipse([x + 4, y + 4, x + w - 4, y + h - 4], outline=(200, 196, 180), width=10)
    for a, b, c, d in ((0.3, 0.26, 0.4, 0.74), (0.6, 0.26, 0.7, 0.74), (0.4, 0.45, 0.6, 0.55)):
        draw.rectangle([x + w * a, y + h * b, x + w * c, y + h * d], fill=(200, 196, 180))
    x, y, w, h = cell("star")
    spokes = [(w * (0.46 if k % 2 == 0 else 0.2), k * np.pi / 5) for k in range(10)]
    draw.polygon([(x + w / 2 + r * np.sin(a), y + h / 2 - r * np.cos(a)) for r, a in spokes], fill=(196, 170, 86))
    x, y, w, h = cell("arrow")
    draw.polygon([(x + w / 2, y + 8), (x + w - 14, y + 70), (x + w * 0.62, y + 70), (x + w * 0.62, y + h - 10),
                  (x + w * 0.38, y + h - 10), (x + w * 0.38, y + 70), (x + 14, y + 70)], fill=(196, 192, 176))
    rect("white", (190, 188, 178))
    x, y, w, h = rect("timetable", (198, 194, 178))
    draw.rectangle([x, y, x + w - 1, y + 25], fill=(30, 72, 84))
    write("timetable", ["TIMES"], (226, 222, 204), 0.0, 0.2)
    for row in range(8):
        for col in range(4):
            if (row * 5 + col * 3) % 7:
                draw.rectangle([x + 8 + col * 21, y + 34 + row * 11, x + 23 + col * 21, y + 38 + row * 11], fill=(66, 64, 60))
    draw.line([x + 8, y + 100, x + w - 10, y + 40], fill=(150, 28, 22), width=5)    # crossed out
    x, y, w, h = rect("bus_stop", (30, 72, 84))
    draw.rectangle([x + 3, y + 3, x + w - 4, y + h - 4], outline=(210, 206, 190), width=3)
    draw.rounded_rectangle([x + 18, y + 14, x + w - 19, y + 72], 8, fill=(214, 210, 194))
    draw.rectangle([x + 25, y + 26, x + w - 26, y + 48], fill=(30, 72, 84))
    for a in (24, w - 34):
        draw.rectangle([x + a, y + 72, x + a + 9, y + 80], fill=(214, 210, 194))
        draw.ellipse([x + a, y + 56, x + a + 9, y + 65], fill=(30, 72, 84))
    write("bus_stop", ["BUS"], (222, 218, 202), 0.66, 0.96)
    x, y, w, h = rect("panel", (92, 98, 96))
    for k in range(4):    # switchgear: dials over breakers
        a = x + 8 + k * 46
        draw.rectangle([a, y + 6, a + 38, y + h - 8], outline=(52, 56, 56), width=3)
        draw.ellipse([a + 8, y + 12, a + 30, y + 34], fill=(196, 192, 176), outline=(30, 30, 30), width=2)
        draw.line([a + 19, y + 24, a + 13 + 5 * k, y + 16], fill=(140, 26, 20), width=2)
        draw.rectangle([a + 14, y + 48, a + 24, y + 72], fill=(150, 40, 30) if k == 2 else (34, 36, 36))
    x, y, w, h = rect("bookcase", (26, 20, 16))
    for shelf in range(3):
        foot = y + (shelf + 1) * h // 3 - 5
        for k in range(w // 7):
            c = [(104, 44, 34), (58, 76, 64), (112, 92, 58), (52, 60, 84), (136, 126, 104), None][(k * 7 + shelf * 5 + k // 4) % 6]
            if c:
                draw.rectangle([x + k * 7 + 2, foot - 16 - (k * 5 + shelf) % 8, x + k * 7 + 7, foot - 1], fill=c)
        draw.rectangle([x, foot, x + w - 1, foot + 4], fill=(84, 58, 38))
    # colour averaged by coverage, so what is cut away leaves no dark rim
    full = np.asarray(image, float).reshape(512, 2, 512, 2, 4) / 255
    alpha = full[..., 3:].mean((1, 3))
    colour = (full[..., :3] * full[..., 3:]).mean((1, 3)) / np.maximum(alpha, 1e-6)
    colour = np.where(alpha > 0, colour, 0.35)
    colour *= 1 - 0.34 * clouds(512, rng, 10, 5)[..., None] - 0.06 * rng.random((512, 512, 1))
    return picture(np.dstack([colour, alpha]))


def paving_texture(size=256):
    """Concrete slabs of half a metre, 4 m a side: some sunk, some cracked, dirt in the joints."""
    rng = np.random.default_rng(15)
    rows, cols = np.mgrid[:size, :size]
    course = rows // 32
    shifted = (cols + (course % 2) * 16) % size
    tone = rng.uniform(0.44, 0.58, (size // 32, size // 32))[course, shifted // 32]
    v = tone + 0.12 * (clouds(size, rng, 8, 5) - 0.5) + 0.05 * (rng.random((size, size)) - 0.5)
    v = np.where((rows % 32 < 2) | (shifted % 32 < 2), 0.24, v)
    moss = np.clip(clouds(size, rng, 6, 4) - 0.7, 0, 1)[..., None] * 1.6
    out = picture(np.stack([v, v * 0.985, v * 0.95], -1) * (1 - moss * np.array([0.5, 0.35, 0.6])))
    draw = ImageDraw.Draw(out)
    for _ in range(7):
        p, a = rng.uniform(20, size - 20, 2), rng.uniform(0, 6.3)
        for _ in range(6):
            a += rng.normal(0, 0.6)
            q = p + 6 * np.array((np.cos(a), np.sin(a)))
            draw.line([*p, *q], fill=(52, 50, 46))
            p = q
    return out


TEXTURES = {"RD_paving": paving_texture, "RD_render": render_texture, "RD_sheet": sheet_texture, "RD_signs": signs_texture, "RD_decor": decor_texture}


def ensure_material(kit, name):
    """The index of a kit material, made with its texture if it is one of ours and missing."""
    doc = kit.doc
    for i, m in enumerate(doc["materials"]):
        if m.get("name") == name:
            return i
    data = io.BytesIO()
    TEXTURES[name]().save(data, "PNG")
    while len(kit.bin) % 4:
        kit.bin.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(kit.bin), "byteLength": len(data.getvalue())})
    kit.bin.extend(data.getvalue())
    doc["images"].append({"name": name, "mimeType": "image/png", "bufferView": len(doc["bufferViews"]) - 1})
    doc["textures"].append({**doc["textures"][0], "source": len(doc["images"]) - 1})    # sampled like the others: it repeats
    entry = {"name": name, "pbrMetallicRoughness": {"baseColorTexture": {"index": len(doc["textures"]) - 1}, "metallicFactor": 0.0, "roughnessFactor": 0.95}}
    if name == "RD_decor":
        entry.update(alphaMode="MASK", alphaCutoff=0.45)
    doc["materials"].append(entry)
    return len(doc["materials"]) - 1


if __name__ == "__main__":
    boxes = [(x, y, x + w, y + h) for x, y, w, h in DECOR.values()]
    for i, a in enumerate(boxes):
        assert a[2] <= 512 and a[3] <= 512, "a decor cell leaves the sheet"
        assert all(a[2] <= b[0] or b[2] <= a[0] or a[3] <= b[1] or b[3] <= a[1] for b in boxes[:i]), "decor cells overlap"
    assert len(SIGNS) <= 64, "the sign sheet is full"
    for name, make in TEXTURES.items():
        make().save(f"{sys.argv[1]}/{name}.png")
    print("ok")
