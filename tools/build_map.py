#!/usr/bin/env python3
"""Rebuilds the island: every step in order, about ten minutes. Run from anywhere.

Each step is its own script and explains itself. `rework_map.py` always starts from the files
kept in `tools/map_export/before_rework/`, so running this twice gives the same map.
Needs numpy, scipy and pillow. Afterwards run `cargo test -p zs_core`: it walks into every building.
"""
import subprocess
import sys
from pathlib import Path

STEPS = ("rework_map", "add_blocks", "add_services", "add_landmarks", "scatter", "make_trees", "forests",
         "add_civic", "world_streets", "world_scenes", "bridges", "bus_stops", "furnish", "world_variants", "map_windows", "make_grass_mask", "nature_ground")

for step in STEPS:
    print("==", step, flush=True)
    subprocess.run([sys.executable, str(Path(__file__).with_name(step + ".py"))], check=True)
