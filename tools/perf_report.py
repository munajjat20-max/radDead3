"""Turns RADDEAD_PERF=<file.csv> runs into a table: median, 99th percentile and worst per leg.

    python tools/perf_report.py after.csv [before.csv] [--all]
"""
import csv
import sys
from collections import defaultdict

COUNTS = ["view_triangles", "view_draws", "view_objects", "shadow_triangles", "shadow_draws", "shadow_objects",
          "materials_seen", "entities", "zombies", "mesh_assets", "material_assets", "ram_mb"]


def read(path):
    data = defaultdict(lambda: defaultdict(dict))
    steps = defaultdict(set)
    for row in csv.DictReader(open(path)):
        data[row["leg"]][row["name"]][int(row["step"])] = float(row["value"])
        steps[row["leg"]].add(int(row["step"]))
    # a system that did not run in a step cost nothing in it
    return {leg: {n: sorted(v.get(s, 0.0) for s in steps[leg]) for n, v in names.items()} for leg, names in data.items()}


def at(values, share):
    return values[min(int(len(values) * share), len(values) - 1)]


def main():
    show_all = "--all" in sys.argv
    paths = [a for a in sys.argv[1:] if not a.startswith("--")]
    after = read(paths[0])
    before = read(paths[1]) if len(paths) > 1 else {}
    for leg, names in after.items():
        if leg.startswith("settle_") and not show_all:
            continue
        print(f"\n{leg}   (median / p99 / worst" + ("; before -> after)" if before else ")"))
        order = sorted((n for n in names if n not in COUNTS), key=lambda n: -sum(names[n]))
        for name in order + [n for n in COUNTS if n in names]:
            def show(values):
                if name in COUNTS:
                    return f"{at(values, 0.5):10.0f} {at(values, 0.99):10.0f} {values[-1]:10.0f}"
                return f"{at(values, 0.5):10.2f} {at(values, 0.99):10.2f} {values[-1]:10.2f}"
            old = before.get(leg, {}).get(name)
            print(f"  {name:22}" + (show(old) + "   ->" if old else "") + show(names[name]))


main()
