//! Who made what. Shown on the credits screen (main menu) and kept in step with `CREDITS.md`.
//! The names, licences and links come from the files themselves (the Sketchfab data stored in each
//! model) and from `CREDITS.md`.

use bevy::prelude::*;

/// Which page of the credits is showing.
#[derive(Resource, Default)]
pub struct CreditsPage(pub usize);

pub struct Credit {
    pub name: &'static str,
    pub author: &'static str,
    pub license: &'static str,
    pub used_for: &'static str,
}

/// Entries on one page of the credits screen.
pub const PER_PAGE: usize = 4;

const CC_BY: &str = "CC BY 4.0";
const CC_BY_3: &str = "CC BY 3.0";

pub const CREDITS: &[Credit] = &[
    Credit {
        name: "Polygonal Modern Weapons Collection 1",
        author: "Aligned Games",
        license: CC_BY,
        used_for: "M4, shotgun, AWM, AK-47 and M1911 (split out, re-centred and scaled)",
    },
    Credit {
        name: "Glock 19 and UMP9",
        author: "RadDead",
        license: "Own work",
        used_for: "Glock 19 and UMP9, painted from the Aligned Games palette",
    },
    Credit {
        name: "FREE [Military Soldier] RIGGED",
        author: "BAMEN",
        license: CC_BY,
        used_for: "Player body and first-person arms",
    },
    Credit {
        name: "Modular Modern House Pack",
        author: "CN Entertainment",
        license: CC_BY,
        used_for: "Kit houses and shops (new materials and trim)",
    },
    Credit {
        name: "Old Concrete Building Pack",
        author: "Frid.blend",
        license: CC_BY,
        used_for: "Apartment blocks (new materials, doors, floors and windows)",
    },
    Credit {
        name: "House",
        author: "lucsxf49",
        license: CC_BY,
        used_for: "Farmhouses (stood up, doors and floors added)",
    },
    Credit {
        name: "Low-Poly Tires",
        author: "CommonSpence",
        license: CC_BY,
        used_for: "Tyre piles",
    },
    Credit {
        name: "Low Poly Furniture Pack",
        author: "Burak Mescioglu",
        license: CC_BY,
        used_for: "House furniture",
    },
    Credit {
        name: "Furniture Kit",
        author: "Kenney",
        license: "CC0",
        used_for: "Interior props (armchair, basin, bear, bin, carton_open, coffee_machine, computer_screen, lamp_table, microwave, plant, radio, sofa; scaled and recoloured)",
    },
    Credit {
        name: "Toolbox",
        author: "jeremy",
        license: CC_BY_3,
        used_for: "Workshop and garage toolboxes (scaled and recoloured)",
    },
    Credit {
        name: "Generator",
        author: "KolosStudios",
        license: CC_BY_3,
        used_for: "Compound generator (scaled and recoloured)",
    },
    Credit {
        name: "Wooden Pallet",
        author: "J-Toastie",
        license: CC_BY_3,
        used_for: "Warehouse pallets (scaled, texture shrunk and recoloured)",
    },
    Credit {
        name: "Interior furniture and interiors",
        author: "RadDead",
        license: "Own work",
        used_for: "Parametric interior furniture, prison, compound, and civic, resort and terminal interiors",
    },
    Credit {
        name: "Walker zombies",
        author: "RadDead",
        license: "Own work",
        used_for: "The ten walker zombies, male and female, and their walk",
    },
    Credit {
        name: "Crawler, screamer, bloater and riot zombie",
        author: "RadDead",
        license: "Own work",
        used_for: "The four special zombies and their sounds",
    },
    Credit {
        name: "zombie",
        author: "rato bi\u{f4}nico games",
        license: CC_BY,
        used_for: "The rare berserker zombie",
    },
    Credit {
        name: "PSX/PS1 Rusty Cars",
        author: "domi",
        license: CC_BY,
        used_for: "Wrecked cars (new paint textures)",
    },
    Credit {
        name: "Sound effects",
        author: "RadDead",
        license: "Own work",
        used_for: "Guns, reloads, zombie voices, hits, footsteps, ambience, menu clicks",
    },
    Credit {
        name: "Menu music",
        author: "Wans",
        license: "Own work",
        used_for: "Main menu and pause menu (coming)",
    },
    Credit {
        name: "Bevy and Rust",
        author: "The Bevy contributors",
        license: "MIT or Apache 2.0",
        used_for: "The game engine and its built-in Fira Mono font (SIL OFL)",
    },
];

/// How many pages the credits take.
pub fn page_count() -> usize {
    CREDITS.len().div_ceil(PER_PAGE)
}
