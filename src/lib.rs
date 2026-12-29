//! The command line and OpenKumite's WASI builder share this conversion.
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_ehrgeiz_converter::{Wanted, pack};
use ok_pak_common::builder::{Game, Input, InputKind, Job, NOTE, Out, Pak, PakBuilder, Part, Sources};
use std::collections::BTreeSet;

mod motions;
mod moves;
#[path = "../game/src/roster.rs"]
pub mod roster;
use roster::{ARENAS, FIGHTERS};

const LOGIC: &[u8] = include_bytes!("../logic/ehrgeiz.wasm");
const MUSIC: &str = "music";

pub const GAME: Game = Game {
    id: "ehrgeiz",
    name: "Ehrgeiz",
    version: env!("CARGO_PKG_VERSION"),
    data: 3,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: "ehrgeiz",
        name: "Ehrgeiz: God Bless the Ring",
        about: "PlayStation, USA (SLUS-00809). Arcade, local fights for four and online.",
        choose: "Choose a CUE with its BIN, a CHD, or a ZIP or 7z of the disc. ISO images have no music.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        // Most models are written twice: with their motions and without.
        bytes: 649_000_000,
        optional: &[Part { id: MUSIC, name: "Music", bytes: 183_000_000 }],
    }],
};

/// Every file the game reads.
pub fn files(music: bool) -> BTreeSet<String> {
    let fighters = FIGHTERS.iter().enumerate().flat_map(|(i, f)| (0..f.costumes).map(move |c| roster::model(i, c)));
    let rest = ARENAS.iter().filter_map(|a| a.sky).flat_map(|s| s.0.iter().copied());
    let arenas = (0..ARENAS.len()).flat_map(|i| [true, false].map(|arcade| roster::arena_file(i, arcade)));
    let rest = arenas.chain(rest.map(str::to_owned)).chain(roster::SOUNDS.iter().map(|s| format!("sfx/{}.wav", s.1)));
    let rest = rest.chain((0..FIGHTERS.len()).flat_map(|i| [roster::moves(i), roster::motions(i)]));
    let tracks = ARENAS.iter().map(|a| a.music).chain([roster::MENU_MUSIC]).filter(|_| music);
    fighters.chain(rest).chain(roster::pictures()).chain(tracks.map(str::to_owned)).collect()
}

pub struct Ehrgeiz;

impl PakBuilder for Ehrgeiz {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }
    fn logic(&self) -> &'static [u8] {
        LOGIC
    }
    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let disc = job.disc(from, game)?;
        let data = disc.data()?;
        let wanted = !from.get(game).is_some_and(|s| s.skip.iter().any(|p| p == MUSIC));
        if wanted && !data.whole_sectors() {
            (job.log)(&format!("{NOTE}This image keeps no music. Building without it."));
        }
        let list = files(wanted && data.whole_sectors());
        // The converter writes from several threads; Pak::take then adds the files in a fixed order.
        let made = job.folder(game);
        let moves = moves::read(data)?;
        let clip = |fighter: usize, name: &str| {
            moves[fighter].has(name) || (0..ARENAS.len()).any(|arena| roster::win(fighter, arena) == name)
        };
        let ctx = job.ctx(&made);
        pack(&ctx, data, &Wanted { clip: &clip, file: &|path| list.contains(path) })?;
        (job.log)("Packing the motions");
        for (i, fighter) in moves.iter().enumerate() {
            for costume in 0..FIGHTERS[i].costumes {
                job.go()?;
                let file = roster::model(i, costume);
                let (model, motions, tracks) =
                    motions::split(&ctx.out.read(&file)?, costume == 0).with_context(|| file.clone())?;
                ctx.out.write(&file, &model)?;
                if costume == 0 {
                    ctx.out.write(&roster::motions(i), &motions)?;
                    ctx.out.write(&roster::moves(i), fighter.text(&tracks)?.as_bytes())?;
                }
            }
        }
        for path in &list {
            ensure!(ctx.out.exists(path), "the disc has no {path}");
        }
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&made)?;
        pak.finish()
    }
}
