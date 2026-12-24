# Decisions

By Wans. Keep these:
- Dark, moody, low-res bodycam look, but never blocky. No crosshair.
- The idle gun points at the middle of the screen. Iron sights line up with the view.
- Pistols: one hand when running, both hands at idle and aim. All other guns: always two hands.
- Weapon handling follows Roblox TTK. The UMP9 hold is the approved reference.
- Island layout and names stay: 1 hospital, 3 clinics, 1 prison. Other public buildings (police, fire, bus, school, town hall and so on) grow with each settlement (`tools/add_civic.py`, `tools/bus_stops.py`; Wans, 24 Dec 2026).
- The app stays under 700 MB and must run on a OnePlus Ace 6T and a OnePlus Pad 3.
- The repo is public: only use assets whose licence allows it.

How it is built:
- Game rules live in `zs_core` with tests. `zs_game` stays thin.
- The map is built by scripts from `tools/map_export/before_rework/`.
- The Marten 9 replaced the P90 on key 7, because the P90 had no iron sights.

Source: `RADDEAD_HANDOFF.md`. Still waiting for Wans: "Decisions needed" in the [island work split](2026-12-16-island-work-split.md).
