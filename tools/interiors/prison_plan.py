"""The cell house's floor plan: walls, doors and rooms. Its shell (`world_landmarks.prison_block`) is
30 by 13 m outside, 29.5 by 12.5 inside, three floors, the front door at u = 0, v = +6.25 and one
stair along the back wall: on every floor its foot is at u = -13.75 and its head at u = -9.55
(v from -6.25 to -5.15, open to the floor below). Windows, front and back, are centred on multiples of `BAY`,
so the inner walls stand on half multiples, between two windows.

Two hands furnish it: `prison_cells.py` the rooms marked C, `prison_support.py` the rooms marked S.
"""
from .common import Furnish, Space

L0, L1, L2 = 0.06, 3.06, 6.06
IN_U, IN_V = 14.75, 6.25
BAY = 2.2667
STAIR = (-13.75, -9.55, -6.25, -5.15)       # keep 1.2 m clear beside it and 0.9 m at both ends
CEILING = 2.8                               # above each floor
FRONT, REAR = 0.66, -1.06                   # the corridor's walls on the floors 0 and 2
A, B, C, D = (round(BAY * k, 2) for k in (1.5, 2.5, 3.5, 5.5))      # 3.40, 5.67, 7.93, 12.47
S0 = round(BAY / 2, 2)                      # 1.13
T = 0.06                                    # half an inner wall

_F, _R = (FRONT + T, IN_V), (-IN_V, REAR - T)
ROOMS = {   # name: (hand, u0, u1, v0, v1, floor)
    # ground floor
    "admin": ("S", -IN_U, -C - T, *_F, L0), "armory": ("S", -C + T, -A - T, *_F, L0),
    "intake": ("C", -A + T, A - T, *_F, L0), "control": ("S", A + T, C - T, *_F, L0),
    "visitation": ("S", C + T, IN_U, *_F, L0), "corridor_0": ("S", -IN_U, IN_U, REAR + T, FRONT - T, L0),
    "stairs_0": ("C", -IN_U, -C - T, *_R, L0), "cafeteria": ("S", -C + T, B - T, *_R, L0),
    "kitchen": ("S", B + T, D - T, *_R, L0), "pantry": ("S", D + T, IN_U, *_R, L0),
    # first floor: the cell block round its dayroom
    "dayroom": ("C", -IN_U, IN_U, -3.59, 3.59, L1), "stairs_1": ("C", -IN_U, -C - T, -IN_V, -3.65, L1),
    # second floor
    "infirmary": ("S", -IN_U, -B - T, *_F, L2), "library": ("S", -B + T, A - T, *_F, L2),
    "workshop": ("S", A + T, IN_U, *_F, L2), "corridor_2": ("S", -IN_U, IN_U, REAR + T, FRONT - T, L2),
    "stairs_2": ("C", -IN_U, -C - T, *_R, L2), "laundry": ("S", -C + T, S0 - T, *_R, L2),
    "segregation": ("C", S0 + T, IN_U, -3.59, REAR - T, L2),
}
HALLS = ("cafeteria", "dayroom")
CELL_EDGES = [round(BAY * (k - 6.5), 2) for k in range(14)]     # 13 front cells on the first floor
REAR_EDGES = [round(BAY * (k - 3.5), 2) for k in range(11)]     # 10 rear cells
SEG_EDGES = [round(BAY * (k + 0.5), 2) for k in range(7)]       # 6 solitary cells on the second


def cells():
    """name: (hand, u0, u1, v0, v1, floor) of each cell; its barred front or door is at v = +-3.65."""
    def row(name, edges, v0, v1, floor):
        return {f"{name}{k}": ("C", a + T, b - T, v0, v1, floor) for k, (a, b) in enumerate(zip(edges, edges[1:]))}
    return row("cell_f", CELL_EDGES, 3.71, IN_V, L1) | row("cell_r", REAR_EDGES, -IN_V, -3.71, L1) | row("solitary_", SEG_EDGES, -IN_V, -3.71, L2)


def spaces(hand=None, floor=None):
    return [Space(name, *r[1:], name in HALLS) for name, r in {**ROOMS, **cells()}.items()
            if hand in (None, r[0]) and floor in (None, r[5])]


def walls():
    """The inner walls with their doorways (at least 1.2 m), and the cell dividers. Cell fronts are
    left to `prison_cells.py`. Returns one `Furnish` per floor."""
    g, one, two = (Furnish() for _ in range(3))
    g.wall((-IN_U, FRONT), (IN_U, FRONT), L0, [(-11.7, -10.5), (-6.2, -5.0), (-1.0, 1.0), (5.0, 6.2), (10.6, 11.8)])
    g.wall((-IN_U, REAR), (IN_U, REAR), L0, [(-12.0, -10.4), (-4.8, -3.2), (1.6, 3.2), (8.2, 9.4), (13.0, 14.2)])
    for u in (-C, -A, A, C):
        g.wall((u, FRONT), (u, IN_V), L0)
    g.wall((-C, -IN_V), (-C, REAR), L0)
    g.wall((B, -IN_V), (B, REAR), L0, [(-3.4, -2.2)])       # cafeteria to kitchen
    g.wall((D, -IN_V), (D, REAR), L0)
    for u in CELL_EDGES[1:-1]:
        one.wall((u, 3.65), (u, IN_V), L1)
    for u in REAR_EDGES[:-1]:
        one.wall((u, -IN_V), (u, -3.65), L1)
    two.wall((-IN_U, FRONT), (IN_U, FRONT), L2, [(-10.6, -9.4), (-1.7, -0.5), (8.4, 9.6)])
    two.wall((-IN_U, REAR), (IN_U, REAR), L2, [(-12.0, -10.4), (-4.0, -2.8), (4.2, 5.4)])
    for u in (-B, A):
        two.wall((u, FRONT), (u, IN_V), L2)
    for u in (-C, S0):
        two.wall((u, -IN_V), (u, REAR), L2)
    for u in SEG_EDGES[1:-1]:
        two.wall((u, -IN_V), (u, -3.65), L2)
    return [g, one, two]
