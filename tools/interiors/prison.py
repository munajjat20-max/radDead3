"""The cell house, one node per floor (so the floors one cannot see are culled)."""
from world_landmarks import prison_block

from . import prison_cells, prison_plan as plan, prison_support
from .common import join


def areas():
    _, shell, _ = prison_block()
    out = []
    for n, (floor, wall) in enumerate(zip((plan.L0, plan.L1, plan.L2), plan.walls())):
        parts = [wall] + [f for hand in (prison_cells, prison_support) if (f := hand.floor(n))]
        start = (0.0, 5.6, floor) if n == 0 else (-8.85, -4.65, floor)      # the front door, or the stair head
        out.append(join(f"Int_Lm_prison_{n}", parts, host="Lm_prison", spaces=plan.spaces(floor=floor), shell=shell, starts=[start]))
    return out
