//! The command line and OpenKumite's WASI builder share this conversion.
use anyhow::{Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_ehrgeiz_converter::{Wanted, pack};
use ok_pak_common::builder::{Game, Input, InputKind, Job, NOTE, Out, Pak, PakBuilder, Part, Sources};
use std::collections::BTreeSet;

#[path = "../game/src/roster.rs"]
pub mod roster;
use roster::{ARENAS, FIGHTERS};

const LOGIC: &[u8] = include_bytes!("../logic/ehrgeiz.wasm");
const MUSIC: &str = "music";

pub const GAME: Game = Game {
    id: "ehrgeiz",
    name: "Ehrgeiz",
    version: env!("CARGO_PKG_VERSION"),
    data: 1,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: "ehrgeiz",
        name: "Ehrgeiz: God Bless the Ring",
        about: "PlayStation, USA (SLUS-00809). Versus CPU and local versus.",
        choose: "Choose a CUE with its BIN, a CHD, or a ZIP or 7z of the disc. ISO images have no music.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 175_500_000,
        optional: &[Part { id: MUSIC, name: "Music", bytes: 160_800_000 }],
    }],
};

/// Every file the game reads.
pub fn files(music: bool) -> BTreeSet<String> {
    let fighters = FIGHTERS.iter().enumerate().flat_map(|(i, f)| (0..f.costumes).map(move |c| roster::model(i, c)));
    let rest = ARENAS.iter().map(|a| a.file).chain(roster::HITS).chain(roster::LOGO);
    let rest = rest.chain([roster::HEAVY, roster::BLOCK, roster::SELECT]);
    let tracks = ARENAS.iter().map(|a| a.music).chain([roster::MENU_MUSIC]).filter(|_| music);
    fighters.chain(rest.chain(tracks).map(str::to_owned)).collect()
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
        let clip = |fighter: usize, name: &str| FIGHTERS[fighter].clips().any(|c| c == name);
        pack(&job.ctx(&made), data, &Wanted { clip: &clip, file: &|path| list.contains(path) })?;
        for path in &list {
            ensure!(job.ctx(&made).out.exists(path), "the disc has no {path}");
        }
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&made)?;
        pak.finish()
    }
}
