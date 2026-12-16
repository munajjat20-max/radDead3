"""The concept map, traced. Points are pixels of the 1254 px concept picture (north up);
`world` turns them into game metres (x east, z south, origin at the player spawn)."""
import numpy as np

from grow_island import SPAWN


def east_south(p):
    """Picture pixels to metres east / south of the heightfield's north-west corner."""
    p = np.asarray(p, float)
    return np.stack([342 + (p[..., 0] - 76) * 3.945, 108 + (p[..., 1] - 24) * 3.978], -1)


def world(p):
    return east_south(p) - np.array(SPAWN)


# Ridge lines: (x, y, height m) points, and the half width in metres.
RIDGES = [
    ([(1150, 60, 150), (1075, 170, 170), (1040, 260, 185), (985, 330, 150), (975, 415, 105),
      (950, 480, 115), (905, 545, 85)], 260),
    ([(1040, 260, 140), (900, 245, 80), (820, 215, 45)], 150),
    ([(985, 330, 120), (905, 420, 70), (850, 500, 35)], 130),
    ([(1040, 260, 140), (1150, 350, 70)], 150),
    ([(905, 545, 80), (865, 605, 45)], 120),
    ([(540, 815, 40), (640, 790, 80), (725, 800, 70), (800, 765, 45)], 190),
    ([(725, 800, 65), (850, 750, 50), (875, 840, 30)], 130),
    ([(400, 290, 40), (490, 300, 62), (565, 335, 40)], 170),
    ([(120, 420, 30), (165, 495, 48)], 140),
    ([(230, 120, 28), (300, 135, 32)], 140),
    ([(470, 120, 34), (545, 140, 30)], 150),
]
RIVER = [(150, 630), (190, 610), (240, 590), (290, 585), (320, 610), (360, 622), (395, 612), (430, 622),
         (460, 605), (480, 578), (520, 555), (555, 525), (575, 515), (600, 520), (625, 528), (645, 515),
         (660, 500), (680, 470), (702, 448)]
HARBOUR = [(78, 650), (150, 628), (175, 645), (110, 700), (78, 705)]
# The tunnel runs due east-west through the range, along one grid row of the heightfield.
TUNNEL_Y, TUNNEL_WEST, TUNNEL_EAST = 415, 874, 1047
