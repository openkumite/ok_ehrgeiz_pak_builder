//! Which of the disc's motions and files the game uses. The builder includes this file to keep only those.
//! The motions were picked by measuring the converted clips: the disc's own move tables are not decoded.

pub struct Strike {
    pub clip: &'static str,
    /// The frame of the clip at which the limb is fully extended.
    pub hit: u16,
    /// How far the limb extends from the hips, and how far the clip moves the body, in metres.
    pub reach: f32,
    pub travel: f32,
}

pub struct Fighter {
    pub name: &'static str,
    /// The converter's file name without the costume.
    pub file: &'static str,
    pub costumes: usize,
    pub moves: &'static Moves,
    /// High, kick, low, special.
    pub strikes: [Strike; 4],
    pub win: Option<&'static str>,
}

/// The clips a fighter has besides the strikes.
pub struct Moves {
    pub idle: &'static str,
    pub forward: &'static str,
    pub back: &'static str,
    pub left: &'static str,
    pub right: &'static str,
    pub guard: &'static str,
    pub jump: &'static str,
    pub hurt: &'static str,
    pub gut: &'static str,
    pub fall: &'static str,
    pub rise: &'static str,
}

const HUMAN: Moves = Moves {
    idle: "Shared 006",
    forward: "Shared 736",
    back: "Shared 735",
    left: "Shared 737",
    right: "Shared 740",
    guard: "Shared 012",
    jump: "Shared 057",
    hurt: "Shared 180",
    gut: "Shared 183",
    fall: "Shared 015",
    rise: "Shared 002",
};
/// Three characters run on four legs, with a skeleton and a numbering of their own.
const BEAST: Moves = Moves {
    idle: "Move 020",
    forward: "Move 047",
    back: "Move 047",
    left: "Move 047",
    right: "Move 047",
    guard: "Move 034",
    jump: "Move 040",
    hurt: "Move 054",
    gut: "Move 053",
    fall: "Move 049",
    rise: "Move 006",
};

const fn hit(clip: &'static str, hit: u16, reach: f32, travel: f32) -> Strike {
    Strike { clip, hit, reach, travel }
}
const fn human(name: &'static str, file: &'static str, win: Option<&'static str>, strikes: [Strike; 4]) -> Fighter {
    Fighter { name, file, costumes: 2, moves: &HUMAN, strikes, win }
}
const fn beast(name: &'static str, file: &'static str, costumes: usize) -> Fighter {
    let strikes = [
        hit("Move 012", 20, 1.00, 0.41),
        hit("Move 025", 16, 1.10, 0.43),
        hit("Move 001", 26, 0.90, 1.63),
        hit("Move 026", 19, 1.20, 1.03),
    ];
    Fighter { name, file, costumes, moves: &BEAST, strikes, win: Some("Move 002") }
}

#[rustfmt::skip]
pub const FIGHTERS: [Fighter; 18] = [
    beast("RIO", "00_rio", 2),
    human("HAN DAEHAN", "01_han_daehan", Some("Extra 000"), [hit("Move 093", 10, 0.88, 0.18), hit("Move 019", 12, 1.04, 0.33), hit("Move 115", 15, 0.95, 0.69), hit("Move 002", 29, 1.11, 1.84)]),
    human("GODHAND", "02_godhand", Some("Extra 000"), [hit("Move 098", 12, 0.87, 0.68), hit("Move 013", 14, 1.05, 0.20), hit("Move 106", 35, 1.10, 0.49), hit("Move 008", 26, 1.16, 1.84)]),
    human("LEE SHUWEN", "03_lee_shuwen", Some("Extra 000"), [hit("Move 052", 12, 0.80, 0.30), hit("Move 119", 17, 0.79, 0.0), hit("Move 042", 17, 1.09, 1.11), hit("Move 039", 15, 1.02, 1.65)]),
    human("DASHER INOBA", "04_dasher_inoba", Some("Extra 000"), [hit("Move 214", 17, 0.73, 0.03), hit("Move 038", 20, 1.13, 0.08), hit("Move 123", 19, 1.04, 0.64), hit("Move 238", 20, 1.14, 1.69)]),
    beast("UNNAMED BEAST", "05_unnamed_beast", 1),
    human("SASUKE", "06_sasuke", Some("Extra 000"), [hit("Move 111", 11, 0.80, 0.10), hit("Move 088", 17, 1.08, 0.67), hit("Move 080", 13, 1.10, 0.19), hit("Move 091", 27, 1.09, 2.13)]),
    human("NASEEM", "07_naseem", Some("Extra 000"), [hit("Move 090", 10, 0.75, 0.43), hit("Move 077", 13, 1.11, 0.19), hit("Move 097", 19, 1.01, 0.24), hit("Move 058", 17, 0.83, 1.85)]),
    human("YOKO", "08_yoko", Some("Extra 000"), [hit("Move 092", 10, 0.79, 0.18), hit("Move 123", 14, 1.07, 0.27), hit("Move 143", 29, 0.98, 0.78), hit("Move 155", 19, 1.02, 1.96)]),
    human("JO", "09_jo", Some("Extra 000"), [hit("Move 117", 11, 0.66, 0.10), hit("Move 061", 17, 0.90, 0.37), hit("Move 093", 17, 1.06, 0.0), hit("Move 091", 32, 1.05, 1.38)]),
    human("CLOUD STRIFE", "10_cloud_strife", None, [hit("Move 033", 10, 0.85, 0.18), hit("Move 027", 14, 1.02, 0.12), hit("Move 012", 18, 0.80, 0.86), hit("Move 054", 13, 0.84, 1.70)]),
    human("TIFA LOCKHART", "11_tifa_lockhart", Some("Extra 000"), [hit("Move 050", 11, 0.71, 0.46), hit("Move 003", 15, 1.05, 0.07), hit("Move 052", 21, 0.93, 0.13), hit("Move 102", 19, 1.05, 1.40)]),
    beast("DJANGO", "12_django", 2),
    human("SEPHIROTH", "13_sephiroth", Some("Extra 000"), [hit("Move 028", 10, 0.94, 0.18), hit("Move 038", 15, 1.08, 0.12), hit("Move 087", 19, 0.80, 0.86), hit("Move 046", 11, 0.93, 1.70)]),
    human("KOJI MASUDA", "14_koji_masuda", Some("Extra 000"), [hit("Move 001", 11, 0.85, 0.37), hit("Move 004", 15, 1.08, 0.37), hit("Move 151", 19, 0.98, 0.64), hit("Move 175", 27, 0.83, 1.85)]),
    human("CLAIR ANDREWS", "15_clair_andrews", Some("Extra 000"), [hit("Move 015", 9, 0.80, 0.32), hit("Move 036", 16, 1.05, 0.34), hit("Move 034", 16, 1.04, 0.49), hit("Move 040", 13, 1.06, 0.78)]),
    human("YUFFIE KISARAGI", "16_yuffie_kisaragi", Some("Extra 000"), [hit("Move 066", 12, 0.75, 0.10), hit("Move 171", 16, 1.07, 0.18), hit("Move 043", 13, 1.01, 0.19), hit("Move 050", 27, 1.02, 2.13)]),
    human("VINCENT VALENTINE", "17_vincent_valentine", Some("Extra 000"), [hit("Move 017", 13, 0.90, 0.38), hit("Move 034", 14, 1.02, 0.20), hit("Move 080", 34, 1.03, 0.49), hit("Move 005", 26, 1.10, 1.84)]),
];

pub struct Arena {
    pub name: &'static str,
    pub file: &'static str,
    pub music: &'static str,
    /// The part of the floor without holes and buildings: least x and z, greatest x and z, in the model's units.
    pub floor: [f32; 4],
}
const fn arena(name: &'static str, file: &'static str, music: &'static str, floor: [f32; 4]) -> Arena {
    Arena { name, file, music, floor }
}
/// The disc does not say which track belongs to which arena.
pub const ARENAS: [Arena; 9] = [
    arena("DOME", "arenas/arena_03.glb", "music/BGM003_0.flac", [-0.9, -0.9, 0.9, 0.9]),
    arena("TRAIN", "arenas/arena_04.glb", "music/BGM003_1.flac", [-1.1, -0.4, 1.1, 0.4]),
    arena("SHELTER", "arenas/arena_05.glb", "music/BGM003_2.flac", [-0.85, -0.45, 0.85, 0.28]),
    arena("COLISEUM", "arenas/arena_07.glb", "music/BGM003_3.flac", [-0.8, -0.72, 0.55, 0.18]),
    arena("ROOF", "arenas/arena_09.glb", "music/BGM003_4.flac", [-0.9, 0.22, 0.85, 0.92]),
    arena("UNDERGROUND", "arenas/arena_10.glb", "music/BGM003_5.flac", [-0.78, -0.78, 0.78, 0.78]),
    arena("HONG KONG", "arenas/arena_14.glb", "music/BGM003_6.flac", [-1.4, -1.4, 0.35, -0.15]),
    arena("ELEVATOR", "arenas/arena_15.glb", "music/BGM003_7.flac", [-0.85, -0.78, 0.9, 0.92]),
    arena("DIG", "arenas/arena_16.glb", "music/BGM004_0.flac", [-1.25, 0.12, 0.9, 0.92]),
];
pub const MENU_MUSIC: &str = "music/BGM005_0.flac";

/// Chosen by their length and spectrum, not by the game's own cue table.
pub const HITS: [&str; 3] =
    ["sfx/fight_01/00_060_5513.wav", "sfx/fight_01/00_062_5513.wav", "sfx/fight_01/00_066_5513.wav"];
pub const HEAVY: &str = "sfx/fight_01/02_060_5513.wav";
pub const BLOCK: &str = "sfx/fight_01/02_062_5513.wav";
pub const SELECT: &str = "sfx/fight_01/03_072_7796.wav";

/// The two halves of the title.
pub const LOGO: [&str; 2] = ["images/fight_115_00-00.png", "images/fight_115_01-00.png"];

pub fn model(fighter: usize, costume: usize) -> String {
    format!("models/fighters/{}_{}.glb", FIGHTERS[fighter].file, costume + 1)
}

impl Fighter {
    pub fn clips(&self) -> impl Iterator<Item = &'static str> {
        let m = self.moves;
        [m.idle, m.forward, m.back, m.left, m.right, m.guard, m.jump, m.hurt, m.gut, m.fall, m.rise]
            .into_iter()
            .chain(self.strikes.iter().map(|s| s.clip).collect::<Vec<_>>())
            .chain(self.win)
    }
}
