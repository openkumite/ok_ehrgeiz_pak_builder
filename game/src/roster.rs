//! Which of the disc's motions and files the game uses. The builder includes this file to keep only those.

#[path = "sounds.rs"]
mod sounds;
pub use sounds::{CUE, SOUNDS};

pub struct Fighter {
    pub name: &'static str,
    /// The converter's file name without the costume.
    pub file: &'static str,
    pub costumes: usize,
    /// The picture of its full name in the selection.
    pub title: u8,
    /// The clips of its two victory poses: which one it shows depends on the arena.
    pub win: [&'static str; 2],
    /// The frame a special lets something fly, unless the motion says a later one, and its metres a tick.
    pub shot: (u16, f32),
    /// The part of the model that shows the weapon in use, and those it takes the place of.
    pub drawn: (&'static str, &'static [&'static str]),
}
/// The sword in the hand, and it on the back with an empty hand.
const SWORD: (&str, &[&str]) = ("part4", &["part3"]);

const BEAST: &str = "Move 002";
/// In the first arena all of them hold up the prize.
const PRIZE: &str = "Shared 916";
/// The clip of a victory there.
pub fn win(fighter: usize, arena: usize) -> &'static str {
    let own = FIGHTERS[fighter].win;
    match arena {
        0 if own[0] != BEAST => PRIZE,
        5 | 7 | 8 | 10 => own[1],
        _ => own[0],
    }
}

const fn human(name: &'static str, title: u8, file: &'static str, win: [&'static str; 2]) -> Fighter {
    Fighter { name, title, file, costumes: 2, win, shot: (0, 0.25), drawn: SWORD }
}
const fn beast(name: &'static str, title: u8, file: &'static str, costumes: usize) -> Fighter {
    Fighter { name, title, file, costumes, win: [BEAST; 2], shot: (0, 0.25), drawn: SWORD }
}

pub const FIGHTERS: [Fighter; 18] = [
    beast("RIO", 0, "00_rio", 2),
    // A slow rocket.
    Fighter { shot: (0, 0.055), ..human("HAN", 16, "01_han_daehan", ["Extra 000"; 2]) },
    // The arm with the gun.
    Fighter {
        shot: (12, 1.2),
        drawn: ("part5", &["part2"]),
        ..human("GODHAND", 15, "02_godhand", ["Extra 001", "Extra 002"])
    },
    Fighter { drawn: ("part2", &["part1"]), ..human("LEE", 19, "03_lee_shuwen", ["Extra 003"; 2]) },
    human("INOBA", 17, "04_dasher_inoba", ["Extra 002"; 2]),
    beast("BEAST", 0, "05_unnamed_beast", 1),
    Fighter { shot: (0, 0.7), ..human("SASUKE", 22, "06_sasuke", ["Extra 001", "Move 145"]) },
    human("NASEEM", 21, "07_naseem", ["Extra 002"; 2]),
    human("YOKO", 26, "08_yoko", ["Extra 000", "Extra 002"]),
    // She becomes a beast.
    Fighter { drawn: ("part4", &["part1", "part3"]), ..human("JO", 18, "09_jo", ["Extra 000"; 2]) },
    human("CLOUD", 13, "10_cloud_strife", ["Move 043"; 2]),
    human("TIFA", 24, "11_tifa_lockhart", ["Extra 000"; 2]),
    beast("DJANGO", 14, "12_django", 2),
    human("SEPHIROTH", 23, "13_sephiroth", ["Extra 000"; 2]),
    human("KOJI", 20, "14_koji_masuda", ["Extra 000"; 2]),
    // Blades out of the sleeves; the hands stay.
    Fighter { drawn: ("part5", &[]), ..human("CLAIR", 12, "15_clair_andrews", ["Extra 000"; 2]) },
    Fighter { shot: (0, 0.7), ..human("YUFFIE", 27, "16_yuffie_kisaragi", ["Extra 000"; 2]) },
    Fighter { shot: (12, 1.2), ..human("VINCENT", 25, "17_vincent_valentine", ["Extra 000"; 2]) },
];

pub struct Arena {
    pub name: &'static str,
    /// The model without its ending, and its preview in the stage selection.
    pub file: &'static str,
    pub preview: &'static str,
    pub music: &'static str,
    pub ground: Ground,
    /// The sine of the camera's look down.
    pub tilt: f32,
    /// The arcade's own version, where it has other ledges.
    pub arcade: Option<Ground>,
    /// The height of that floor in metres.
    pub level: f32,
    /// What surrounds it: pictures side by side, and how often they go round.
    pub sky: Option<(&'static [&'static str], u8)>,
    /// All modes share the arcade's model.
    pub one: bool,
    /// The first and last joint of the model that moves so. One can move in several ways.
    pub moves: &'static [(u8, u8, Motion)],
}
/// In the model's own unit, as measured on the original.
#[derive(Clone, Copy)]
pub enum Motion {
    /// Links that pass by, one after the other, round and round in 256 ticks: the way around, and the middle of it.
    Pass([f32; 3], [f32; 3]),
    /// Turns about X, Y and Z, 4096 to a full one, a tick.
    Turn([f32; 3]),
    /// To and fro along Z, this far each way, in 120 ticks.
    Sway(f32),
}
const fn arena(
    name: &'static str,
    file: &'static str,
    preview: &'static str,
    music: &'static str,
    ground: Ground,
) -> Arena {
    Arena { name, file, preview, music, ground, arcade: None, tilt: 0.39, level: 0., sky: None, one: false, moves: &[] }
}
/// Where the middle of a fighter can go, in metres. Half a metre inside of the walls and edges.
#[derive(Clone, Copy)]
pub struct Ground {
    /// Least x and z, greatest x and z.
    pub floor: [f32; 4],
    /// How much of each corner a slanted wall takes: least x and z, greatest x, greatest z, both.
    pub cuts: [f32; 4],
    /// What stands or gapes inside. A side at 99 has no way out.
    pub blocks: &'static [[f32; 4]],
    /// Between the two fighters of a new round.
    pub start: [f32; 2],
    /// Where the camera looks, in degrees from +Z to +X. It never turns: the stages are open on its side.
    pub yaw: f32,
}
const fn ground(floor: [f32; 4], cuts: [f32; 4], blocks: &'static [[f32; 4]]) -> Ground {
    Ground { floor, cuts, blocks, start: [0.; 2], yaw: -135. }
}
impl Ground {
    const fn seen(mut self, start: [f32; 2], yaw: f32) -> Self {
        (self.start, self.yaw) = (start, yaw);
        self
    }
}
pub const fn plain(floor: [f32; 4]) -> Ground {
    ground(floor, [0.; 4], &[])
}
/// In the order of the stage selection, with the tracks one hears there.
pub const ARENAS: [Arena; 11] = [
    Arena {
        tilt: 0.325,
        sky: Some((&["images/fight_047_01-00.png"], 24)),
        ..arena(
            "DOME",
            "arenas/arena_03",
            "fight_518_01-00",
            "music/BGM004_4.flac",
            ground([-3.8, -3.8, 3.8, 3.8], [0.7; 4], &[]).seen([0., 0.], 180.),
        )
    },
    Arena {
        tilt: 0.341,
        sky: Some((&["images/fight_049_01-00.png", "images/fight_049_01-01.png"], 6)),
        ..arena(
            "ROOF",
            "arenas/arena_09",
            "fight_518_09-00",
            "music/BGM004_3.flac",
            ground([-3.72, -3.72, 3.72, 3.72], [0.; 4], &[[-99., -99., -0.89, -0.93], [-99., -99., 0.75, -2.02]])
                .seen([0.68, 0.68], -135.),
        )
    },
    Arena {
        level: 0.348,
        moves: &[(5, 5, Motion::Turn([-15., 0., 0.]))],
        arcade: Some(plain([0.42, -5.99, 7.49, -2.]).seen([4.12, -3.98], -152.2)),
        ..arena(
            "AIRSHIP",
            "arenas/arena_17",
            "fight_518_04-00",
            "music/BGM003_1.flac",
            plain([0.42, -5.99, 7.49, 0.]).seen([4.12, -3.98], -152.2),
        )
    },
    Arena {
        arcade: Some(ground([-5.7, -5.7, 1.35, 1.35], [0.; 4], &[[-99., -99., -5., -4.7]]).seen([-3.12, -2.42], -135.)),
        ..arena(
            "HONG KONG",
            "arenas/arena_14",
            "fight_518_05-00",
            "music/BGM004_0.flac",
            plain([-5.7, -5.7, 1.35, 1.35]).seen([-3.12, -2.42], -135.),
        )
    },
    Arena {
        tilt: 0.407,
        moves: &[
            (3, 8, Motion::Pass([8.19, 0., 0.], [-1.9, 0., 0.])),
            (9, 11, Motion::Turn([0., 0., 100.])),
            (2, 2, Motion::Sway(0.03)),
            (11, 11, Motion::Sway(0.03)),
        ],
        ..arena(
            "TRAIN",
            "arenas/arena_04",
            "fight_518_07-00",
            "music/BGM004_2.flac",
            plain([-4.27, -1.68, 4.4, 1.54]).seen([0., 0.], -140.),
        )
    },
    Arena {
        tilt: 0.374,
        sky: Some((&["images/fight_048_01-00.png", "images/fight_048_01-01.png"], 6)),
        arcade: Some(ground([-2.97, -3.05, 2.3, 2.2], [0., 0., 0., 0.3], &[])),
        ..arena(
            "COLOSSEUM",
            "arenas/arena_07",
            "fight_518_06-00",
            "music/BGM003_3.flac",
            ground([-2.97, -3.05, 3.69, 2.2], [0., 0., 0., 0.3], &[]),
        )
    },
    Arena {
        tilt: 0.558,
        arcade: Some(plain([-3.65, -0.3, 3.65, 3.65]).seen([0., 1.7], -135.)),
        ..arena(
            "DIG SITE",
            "arenas/arena_16",
            "fight_518_08-00",
            "music/BGM003_0.flac",
            plain([-3.65, -3.52, 3.65, 3.65]),
        )
    },
    Arena {
        level: 1.675,
        arcade: Some(ground([-3.66, -5., 3.66, 3.66], [0.; 4], &[[-0.55, -0.5, 99., 99.]])),
        ..arena("SHELTER", "arenas/arena_12", "fight_518_11-00", "music/BGM003_5.flac", plain([-3.66, -5., 3.66, 3.66]))
    },
    Arena {
        tilt: 0.469,
        one: true,
        moves: &[(11, 17, Motion::Pass([0., 2.389, -4.778], [0., -0.1, 0.2]))],
        ..arena(
            "ELEVATOR",
            "arenas/arena_15",
            "fight_518_02-00",
            "music/BGM003_4.flac",
            plain([-3.44, -3.07, 3.44, 3.6]),
        )
    },
    Arena {
        tilt: 0.308,
        sky: Some((&["images/fight_050_01-00.png", "images/fight_050_01-01.png"], 6)),
        ..arena(
            "UNDERGROUND",
            "arenas/arena_10",
            "fight_518_10-00",
            "music/BGM002_4.flac",
            ground([-4.4, -4.4, 4.4, 4.4], [2.6; 4], &[]).seen([0., 0.], 180.),
        )
    },
    Arena {
        tilt: 0.308,
        arcade: Some(ground([-3.66, -3.66, 3.66, 3.66], [2.4, 0., 0., 0.], &[[0.9, 0.85, 99., 99.]])),
        ..arena(
            "COMPUTER",
            "arenas/arena_05",
            "fight_518_00-00",
            "music/BGM003_2.flac",
            ground([-3.66, -3.66, 3.66, 3.66], [2.4, 0., 0., 0.], &[]),
        )
    },
];
/// The arcade has arenas of its own; all other modes share the second ones.
pub fn arena_file(arena: usize, arcade: bool) -> String {
    let Arena { file, one, .. } = ARENAS[arena];
    format!("{file}{}.glb", if arcade || one { "" } else { "b" })
}
pub const MENU_MUSIC: &str = "music/BGM005_4.flac";

/// The order of the character selection, then those one has to win on the original.
pub const ORDER: [usize; 16] = [2, 3, 4, 6, 7, 8, 9, 10, 11, 13, 1, 14, 15, 12, 17, 16];

/// The pictures of the menus, the display and the effects, by the disc's own numbers.
pub fn pictures() -> impl Iterator<Item = String> {
    let sheets: [(&str, std::ops::Range<usize>); 15] = [
        ("title_154_01-", 0..58),
        ("title_171_01-", 0..90),
        ("fight_053_01-", 76..124),
        ("fight_500_01-", 0..20),
        ("fight_501_01-", 0..4),
        ("fight_503_01-", 0..57),
        ("fight_519_01-", 0..4),
        ("title_340_01-", 0..2),
        ("title_347_01-", 0..2),
        ("title_408_01-", 0..11),
        ("title_475_01-", 0..5),
        ("fight_052_01-", 1..2),
        ("fight_052_01-", 11..25),
        ("fight_052_01-", 31..41),
        ("fight_052_01-", 57..61),
    ];
    let sheets = sheets.into_iter().flat_map(|(name, range)| range.map(move |i| format!("{name}{i:02}")));
    let previews = ARENAS.iter().map(|a| a.preview.to_owned()).chain(["fight_518_03-00".to_owned()]);
    sheets
        .chain(previews)
        .chain(ORDER.iter().map(|i| format!("portrait_{i:02}")))
        .map(|name| format!("images/{name}.png"))
}

/// Contact sounds: guarded, then by a strike's strength from 2 on.
pub const GUARDED: u16 = CUE + 3;
pub const CONTACT: [u16; 6] = [CUE + 4, CUE + 5, CUE + 6, CUE + 7, CUE + 8, CUE + 9];
/// A body meets the floor.
pub const THUMP: u16 = 0x94;
/// A round is announced, then the bell.
pub const ANNOUNCE: u16 = 0xbc;
pub const BELL: u16 = 0xbe;
/// The menu's own.
pub const SELECT: u16 = 0x86;
pub const MOVE: u16 = 1;
pub const CONFIRM: u16 = 2;
pub const CANCEL: u16 = 3;
/// The first menu has its own.
pub const PANEL_MOVE: u16 = 0x2001;
pub const PANEL_CONFIRM: u16 = 0x2002;
/// The number of the link a run follows when the stick is let go. The disc has no such one.
pub const STOP: u16 = 0xff;

pub fn model(fighter: usize, costume: usize) -> String {
    format!("models/fighters/{}_{}.glb", FIGHTERS[fighter].file, costume + 1)
}

/// Entries of a fighter's action table, and the ones the game starts. The motions they lead to come along.
pub const ACTION_COUNT: usize = 528;
pub const ACTIONS: &[std::ops::Range<usize>] = &[
    IDLE..7,
    0xe..0xf,
    JUMP..0x37,
    0x3a..0x4c,
    RISE..0x68,
    RUN..0xb5,
    0xbd..0xc1,
    0xe2..0xfd,
    0x118..0x134,
    CHARGE..0x145,
    0x15e..0x161,
    0x16d..0x175,
    THROW..0x1c7,
];
/// Far from everybody, then the stance close to an opponent.
pub const IDLE: usize = 0;
pub const STANCE: usize = 0x31;
/// Ducking: down, held and up again.
pub const GUARD: [usize; 3] = [0x33, 0xe, 2];
/// Jumping in place, then with a direction.
pub const JUMP: usize = 0x2d;
/// Turns on the spot; the same while guarding.
pub const TURN: std::ops::Range<usize> = 0x3c..0x40;
pub const GUARD_TURN: std::ops::Range<usize> = 0x40..0x44;
pub const RISE: usize = 0x61;
/// The first strides, for eight ways from ahead and to the left on, then the two that repeat.
pub const RUN: usize = 0x93;
pub const STRIDE: usize = 0x9b;
/// Steps while guarding: the first ones and the ones that repeat.
pub const CREEP: usize = 0xa1;
/// Strikes in the air, in place and with a direction.
pub const AIR: usize = 0xbf;
/// The charge of a special, what follows it, and what a full one becomes.
pub const CHARGE: usize = 0x140;
/// Reaching for a throw.
pub const GRAB: usize = 0x160;
/// Three each for a victim seen from ahead, its right, behind and its left.
pub const THROW: usize = 0x1bb;
pub const THROWS: [usize; 4] = [0x1c5, THROW + 3, THROW + 6, THROW];
/// Kinds of reaction to a hit.
pub const REACTIONS: usize = 60;
/// A fighter's moves and motions, as the builder writes them.
pub fn moves(fighter: usize) -> String {
    format!("moves/{fighter:02}.txt")
}
pub fn motions(fighter: usize) -> String {
    format!("moves/{fighter:02}.bin")
}
