# Known issues

- Not tested since the 24 Dec 2026 update: the Android build, and anything on a phone.
- The new sounds (`tools/make_sounds.py`) have not been heard in the game or on a phone: volumes may need work.
- The port is 10 to 20% slower than before the update.
- While the left hand carries a magazine, fingers sink 1 to 2 cm into it on most guns.
- At the ready, the right forearm sinks into the stock on the AK, M4, shotgun and AWM.
- The Marten 9 reload is 2.4 s but still uses the P90's sound, which may not match.
- `README.md` still describes the old hands without a skeleton.
- The mountain lake and the ponds above sea level are only drawn: the water rules know one level (0 m).
- Rebuilding the map on Windows redraws the sign lettering in Arial Narrow (the Linux font is missing) and lifts six `Rs_beach_*` props up to 3.2 m: put both back from git after a rebuild.
- Two wrecks just south of the bridge at (-851, 401) are too close together for a van.
- Four unused files wait to be deleted by hand (handoff, section 1).

Source: `RADDEAD_HANDOFF.md`. Not re-tested when this list was written.
