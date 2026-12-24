//! Packs the map's CSV files into bytes the game reads without parsing (`zs_core::placements` and
//! `zs_core::read_solids`). The CSVs stay the source: the map tools write them, git diffs them.

use std::path::Path;
use std::{env, fs};

use zs_core::{Solid, parse_solids, placements};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let read = |name: &str| {
        let path = format!("assets/terrain/{name}.csv");
        println!("cargo::rerun-if-changed={path}");
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    let write = |name: &str, bytes: Vec<u8>| {
        fs::write(Path::new(&out).join(format!("{name}.bin")), bytes).expect("OUT_DIR is writable");
    };
    write("map_instances", placements::pack(&read("map_instances")).unwrap_or_else(|e| panic!("map_instances.csv: {e}")));
    for name in ["map_solids", "map_windows", "map_brick"] {
        write(name, parse_solids(&read(name)).iter().flat_map(Solid::to_le_bytes).collect());
    }
}
