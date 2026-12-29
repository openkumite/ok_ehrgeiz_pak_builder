//! Fights with the fighters, arenas and sounds of the player's own Ehrgeiz disc.
// (its menus are for its own pak alone)
#![cfg_attr(not(feature = "game"), allow(dead_code))]
pub mod fight;
pub mod kit;
pub mod model;
mod online;
#[allow(dead_code)]
pub mod roster;
mod show;
mod ui;
mod view;

use anyhow::{Context, Result};
use fight::{Event, Fight, GAUGE, HEALTH, Mode, Phase, Rules, State, Trace};
use glam::{Vec2, Vec3};
use kit::Kit;
use kumite_sdk::{self as sdk, Align, Draw, Game, Input, Key, MusicFile, Row, SoundFile};
use online::Online;
use roster::{ARENAS, FIGHTERS, Ground};
use std::{collections::BTreeMap, sync::Arc};
use ui::{Canvas, Font, Sheet, Way};
use view::Camera;

/// Of the players, or of the two teams.
const COLORS: [[u8; 4]; 4] = [[255, 90, 80, 255], [90, 160, 255, 255], [250, 210, 70, 255], [100, 220, 120, 255]];
fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("missing {file}"))
}
fn png(bytes: &[u8]) -> Result<image::RgbaImage> {
    Ok(image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.into_rgba8())
}
/// Plays one of the disc's sounds by its number.
fn play(number: u16) {
    for &(_, file, percent) in roster::SOUNDS.iter().filter(|s| s.0 == number) {
        let path = format!("assets/sfx/{file}.wav");
        let volume = f32::from(percent) / 50.;
        sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
    }
}
fn cycle(i: usize, by: i32, count: usize) -> usize {
    (i as i32 + by).rem_euclid(count as i32) as usize
}
fn ground(arena: usize, arcade: bool) -> Ground {
    let arena = &ARENAS[arena];
    arena.arcade.filter(|_| arcade).unwrap_or(arena.ground)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// The four panels.
    Main,
    /// What the fighting game offers.
    Title,
    Options,
    Online,
    /// A small game's rules.
    Brief,
    Select,
    Stage,
    Battle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Arcade,
    Versus,
    Solo,
    Teams,
    Free,
    Online,
    Practice,
    Options,
    Exit,
}
const MENU: [(Item, &str); 9] = [
    (Item::Arcade, "ARCADE MODE"),
    (Item::Versus, "VS MODE"),
    (Item::Solo, "VS COMPUTER"),
    (Item::Teams, "2 VS 2"),
    (Item::Free, "FREE FOR ALL"),
    (Item::Online, "ONLINE"),
    (Item::Practice, "PRACTICE"),
    (Item::Options, "OPTIONS"),
    (Item::Exit, "EXIT GAME"),
];
/// What the menus of a fight lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Resume,
    Characters,
    Stage,
    Again,
    Title,
    Main,
    Exit,
}
const PAUSE: [(Choice, &str); 4] = [
    (Choice::Resume, "CONTINUE GAME"),
    (Choice::Characters, "CHAR SELECT"),
    (Choice::Main, "EXIT TO TOP MENU"),
    (Choice::Exit, "EXIT GAME"),
];
/// After a match.
const AFTER: [(Choice, &str); 4] = [
    (Choice::Characters, "CHAR SELECT"),
    (Choice::Stage, "STAGE SELECT"),
    (Choice::Again, "GAME START"),
    (Choice::Title, "EXIT TO TITLE"),
];
/// Ticks from the last strike of a match to that menu.
const REST: u16 = 180;
/// The panel's icon and place, its own panel, and whether it can be played.
const SMALL: [(&str, [f32; 2], &str, bool); 4] = [
    ("title_408_01-01", [76., 261.], "title_408_01-05", true),
    ("title_408_01-03", [76., 321.], "title_408_01-08", false),
    ("title_408_01-00", [139., 380.], "title_408_01-04", false),
    ("title_408_01-02", [199., 380.], "title_408_01-07", false),
];
/// Fights in the arcade: one in every arena.
const LADDER: usize = ARENAS.len();
const LEVELS: [&str; 5] = ["VERY EASY", "EASY", "NORMAL", "HARD", "VERY HARD"];
/// Seconds of a round; 0: without end.
const TIMES: [u16; 4] = [30, 60, 99, 0];
/// Ticks one has to choose a character.
const PATIENCE: u32 = 60 * 60;
/// Stamina a heart vessel holds.
const VESSEL: i32 = 46;
const SAVE: &str = "options";

/// What the fights are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Course {
    Match,
    Arcade,
    Practice,
    Infinity,
}

/// Kept between visits: indexes of `LEVELS` and `TIMES`, rounds to win, and hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Options {
    level: usize,
    goal: u8,
    time: usize,
    hp: i32,
    music: bool,
}
impl Options {
    fn load(bytes: Option<Vec<u8>>) -> Self {
        let read = |b: &[u8]| -> Option<Self> {
            let &[level, goal, time, hp, music] = b else { return None };
            let known = usize::from(level) < LEVELS.len() && (1..=5).contains(&goal) && usize::from(time) < TIMES.len();
            let hp = i32::from(hp) * 2;
            (known && hp >= 44).then_some(Self { level: level.into(), goal, time: time.into(), hp, music: music != 0 })
        };
        bytes.as_deref().and_then(read).unwrap_or(Self { level: 2, goal: 2, time: 1, hp: HEALTH, music: true })
    }
    fn bytes(&self) -> [u8; 5] {
        [self.level as u8, self.goal, self.time as u8, (self.hp / 2) as u8, self.music.into()]
    }
    fn change(&mut self, row: usize, by: i32) {
        match row {
            0 => self.level = cycle(self.level, by, LEVELS.len()),
            1 => self.goal = cycle(usize::from(self.goal) - 1, by, 5) as u8 + 1,
            2 => self.time = cycle(self.time, by, TIMES.len()),
            3 => self.hp = stamina(self.hp, by),
            4 => self.music ^= by != 0,
            _ => {}
        }
    }
}
fn stamina(hp: i32, by: i32) -> i32 {
    (hp + 10 * by).clamp(44, 304)
}

/// Stamina and store for the next fight of the infinity battle, from those after a win and the seconds left.
fn carry(hp: i32, left: i32, store: i32, vessels: i32) -> (i32, i32) {
    let all = hp + left + store;
    (all.min(HEALTH), (all - HEALTH).clamp(0, vessels * VESSEL))
}

struct Ehrgeiz {
    view: view::View,
    sheet: Sheet,
    kits: BTreeMap<usize, Arc<Kit>>,
    page: Page,
    /// The panel of the first page, and the small game on it.
    panel: usize,
    small: usize,
    /// Index of `MENU`.
    row: usize,
    note: &'static str,
    options: Options,
    option: usize,
    mode: Mode,
    course: Course,
    /// Fights won in the arcade or in a row.
    won: usize,
    /// What the infinity battle carries on: stamina, what is stored, and the vessels for it.
    hp: [i32; 4],
    store: i32,
    vessels: i32,
    /// Of all the arcade's fights.
    spent: u32,
    /// People at the four pads; the computer plays the rest.
    humans: usize,
    /// Fighter and costume.
    picks: Vec<(usize, usize)>,
    ready: Vec<bool>,
    /// Index of `ARENAS`, or their number: any.
    stage: usize,
    arena: usize,
    fight: Fight,
    /// The row of the pause menu.
    paused: Option<usize>,
    /// Ticks on this page, the same on all computers of an online match.
    clock: u32,
    ticks: u32,
    /// Ticks the word at the start of a round still shows.
    shout: u8,
    track: &'static str,
    online: Online,
}

impl Ehrgeiz {
    fn open() -> Result<Self> {
        let sheet = Sheet::load()?;
        sdk::touch_menu(true);
        Ok(Self {
            view: Default::default(),
            sheet,
            kits: BTreeMap::new(),
            page: Page::Main,
            panel: 0,
            small: 0,
            row: 0,
            note: "",
            options: Options::load(sdk::saved(SAVE)),
            option: 0,
            mode: Mode::Versus,
            course: Course::Match,
            won: 0,
            hp: [HEALTH; 4],
            store: 0,
            vessels: 1,
            spent: 0,
            humans: 1,
            picks: vec![],
            ready: vec![],
            stage: 0,
            arena: 0,
            fight: Fight::new(Mode::Versus, &[], &[], ground(0, false), 0),
            paused: None,
            clock: 0,
            ticks: 0,
            shout: 0,
            track: "",
            online: Online::load(),
        })
    }

    fn kit(&mut self, id: usize) -> Result<Arc<Kit>> {
        if let Some(kit) = self.kits.get(&id) {
            return Ok(Arc::clone(kit));
        }
        let file = roster::moves(id);
        let kit = Arc::new(Kit::parse(std::str::from_utf8(&read(&file)?)?).with_context(|| file)?);
        self.kits.insert(id, Arc::clone(&kit));
        Ok(kit)
    }
    /// A fight of the picked fighters.
    fn match_up(&mut self) -> Result<()> {
        let ids: Vec<usize> = self.picks.iter().map(|p| p.0).collect();
        let fighters = ids.iter().map(|&id| Ok((id, self.kit(id)?))).collect::<Result<Vec<_>>>()?;
        let level = 1 + 2 * self.options.level as u32 + self.won as u32 / 2;
        let machine = |i: usize| i >= self.humans && self.course != Course::Practice;
        let skill: Vec<_> = (0..ids.len()).map(|i| machine(i).then_some(level.min(10))).collect();
        // Online every computer needs the same one, and the same rules.
        let options = if self.online.open { Options::load(None) } else { self.options };
        let seed = if self.online.open { self.clock } else { self.ticks };
        let rules = Rules {
            goal: if self.course == Course::Infinity { 1 } else { options.goal },
            seconds: if self.course == Course::Practice { 0 } else { TIMES[options.time] },
            hp: self.hp,
        };
        self.fight = Fight::new(self.mode, &fighters, &skill, ground(self.arena, self.course == Course::Arcade), seed)
            .ruled(rules);
        self.fight.show = (self.course == Course::Arcade).then_some(self.arena);
        Ok(())
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.ready = vec![false; self.picks.len()];
        if self.alone() && self.ready.len() > 1 {
            self.ready[1] = true;
        }
        (self.paused, self.note, self.shout) = (None, "", 0);
        if matches!(page, Page::Main | Page::Title | Page::Online) {
            self.online.leave();
        }
        if page == Page::Battle {
            if let Err(e) = self.match_up() {
                return sdk::exit(&format!("Ehrgeiz: {e:#}"));
            }
        } else {
            self.view.rest();
        }
        self.clock = 0;
        let share = self.humans > 1 && !self.online.open;
        sdk::share_keyboard(share && matches!(page, Page::Select | Page::Stage | Page::Battle));
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
        sdk::duck(false);
        self.music(if page == Page::Battle { ARENAS[self.arena].music } else { roster::MENU_MUSIC });
    }
    /// The game chooses the opponents.
    fn alone(&self) -> bool {
        matches!(self.course, Course::Arcade | Course::Infinity)
    }
    /// To the choice of fighters for a mode.
    fn begin(&mut self, mode: Mode, humans: usize, course: Course) {
        (self.mode, self.humans, self.course) = (mode, humans, course);
        (self.won, self.spent, self.store, self.vessels) = (0, 0, 0, 1);
        self.hp = [if self.online.open || self.alone() { HEALTH } else { self.options.hp }; 4];
        let count = match mode {
            Mode::Versus => 2,
            Mode::Teams => 4,
            Mode::Free => humans.max(3),
        };
        // Everybody else stands on another one than the first player.
        self.picks = [(2, 0), (4, 0), (10, 0), (11, 0)][..count].to_vec();
        self.go(Page::Select);
    }
    /// The next opponent: everybody once, the original's last one at the end.
    fn climb(&mut self) {
        const LAST: usize = 12;
        let foes = [4, 3, 7, 8, 6, 9, 1, 10, 11, 13, 2, 14, 15, 17, 16];
        let foes: Vec<usize> = foes.into_iter().filter(|&f| f != self.picks[0].0).collect();
        let last = self.course == Course::Arcade && self.won + 1 == LADDER;
        let id = if last { LAST } else { foes[self.won % foes.len()] };
        self.picks[1] = (id, usize::from(id == self.picks[0].0 && self.picks[0].1 == 0));
        self.arena = self.won % ARENAS.len();
        self.go(Page::Battle);
    }

    /// A pak made without music has no such file.
    fn music(&mut self, track: &'static str) {
        let track = if self.options.music { track } else { "" };
        if self.track == track {
            return;
        }
        self.track = track;
        let path = format!("assets/{track}");
        let file = MusicFile { path: &path, gain: 0.4, looped: true, start: 0., loop_at: 0. };
        sdk::music_file(sdk::file_size(&path).filter(|_| !track.is_empty()).map(|_| file));
    }

    fn main_page(&mut self, key: Key) {
        play(match key {
            Key::Back => roster::CANCEL,
            Key::Start | Key::Button(_) => roster::PANEL_CONFIRM,
            _ => roster::PANEL_MOVE,
        });
        self.note = "";
        match (key, self.panel) {
            (Key::Back, _) => sdk::exit(""),
            (Key::Up | Key::Down, _) => self.panel ^= 2,
            // Through the small games, then on to the next panel.
            (Key::Right, 2) if self.small + 1 < SMALL.len() => self.small += 1,
            (Key::Left, 2) if self.small > 0 => self.small -= 1,
            (Key::Left | Key::Right, _) => self.panel ^= 1,
            (_, 0) => self.go(Page::Title),
            (_, 2) if SMALL[self.small].3 => self.go(Page::Brief),
            (_, 3) => self.note = "THE OPTIONS ARE KEPT BY THEMSELVES. NO CARD IS NEEDED",
            _ => self.note = "THIS GAME IS NOT PART OF THIS VERSION YET",
        }
    }

    fn title(&mut self, key: Key) {
        let item = MENU[self.row].0;
        let most = if item == Item::Teams || item == Item::Free { 4 } else { 1 };
        play(if matches!(key, Key::Start | Key::Button(_)) { roster::CONFIRM } else { roster::MOVE });
        match key {
            Key::Back => self.go(Page::Main),
            Key::Left => self.row = cycle(self.row, -1, MENU.len()),
            Key::Right => self.row = cycle(self.row, 1, MENU.len()),
            Key::Down => self.humans = self.humans.saturating_sub(1).clamp(1, most),
            Key::Up => self.humans = (self.humans + 1).min(most),
            _ => match item {
                Item::Arcade => self.begin(Mode::Versus, 1, Course::Arcade),
                Item::Versus => self.begin(Mode::Versus, 2, Course::Match),
                Item::Solo => self.begin(Mode::Versus, 1, Course::Match),
                Item::Teams => self.begin(Mode::Teams, self.humans, Course::Match),
                Item::Free => self.begin(Mode::Free, self.humans, Course::Match),
                Item::Practice => self.begin(Mode::Versus, 1, Course::Practice),
                Item::Online => self.go(Page::Online),
                Item::Options => self.go(Page::Options),
                Item::Exit => sdk::exit(""),
            },
        }
    }

    fn set_options(&mut self, key: Key) {
        const ROWS: usize = 6;
        play(if key == Key::Back { roster::CANCEL } else { roster::MOVE });
        match key {
            Key::Up => self.option = cycle(self.option, -1, ROWS),
            Key::Down => self.option = cycle(self.option, 1, ROWS),
            Key::Back => return self.go(Page::Title),
            Key::Start | Key::Button(_) if self.option + 1 == ROWS => return self.go(Page::Title),
            _ => self.options.change(self.option, if key == Key::Left { -1 } else { 1 }),
        }
        sdk::save(SAVE, &self.options.bytes());
        self.music(roster::MENU_MUSIC);
    }

    /// A player changes their own pick. The first player then picks for the computer too.
    fn select(&mut self, player: u8, key: Key) {
        let own = usize::from(player).min(self.humans - 1);
        let i = if own == 0 && self.ready[0] {
            let next = (self.humans..self.picks.len()).find(|&i| !self.ready[i]);
            next.unwrap_or(0)
        } else {
            own
        };
        match key {
            Key::Back if self.ready.iter().take(self.humans).all(|r| !r) => {
                play(roster::CANCEL);
                self.go(if self.course == Course::Infinity { Page::Main } else { Page::Title });
            }
            Key::Back => {
                self.ready.fill(false);
                if self.alone() {
                    self.ready[1] = true;
                }
                play(roster::CANCEL);
            }
            _ if self.ready[i] => {}
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let by = if matches!(key, Key::Right | Key::Down) { 1 } else { -1 };
                let at = roster::ORDER.iter().position(|&f| f == self.picks[i].0).unwrap_or(0);
                self.picks[i].0 = roster::ORDER[cycle(at, by, roster::ORDER.len())];
                play(roster::MOVE);
            }
            // As in the original another button brings the other costume.
            Key::Start | Key::Button(_) => self.confirm(i, usize::from(matches!(key, Key::Button(1..)))),
        }
    }
    fn confirm(&mut self, i: usize, costume: usize) {
        play(roster::CONFIRM);
        let id = self.picks[i].0;
        let taken = |c| self.picks.iter().zip(&self.ready).enumerate().any(|(j, (p, r))| j != i && *r && *p == (id, c));
        let count = FIGHTERS[id].costumes;
        let costume = costume.min(count - 1);
        let costume = if !self.alone() && taken(costume) { (costume + 1) % count } else { costume };
        self.picks[i].1 = costume;
        self.ready[i] = true;
        if self.ready.iter().all(|r| *r) {
            if self.alone() { self.climb() } else { self.go(Page::Stage) }
        }
    }
    fn choose_stage(&mut self, player: u8, key: Key) {
        match key {
            Key::Back => {
                play(roster::CANCEL);
                return self.go(Page::Select);
            }
            Key::Left | Key::Right if player == 0 => {
                self.stage = cycle(self.stage, if key == Key::Right { 1 } else { -1 }, ARENAS.len() + 1);
            }
            Key::Up | Key::Down => {
                // The first player sets it for the computer too.
                let by = if key == Key::Up { 1 } else { -1 };
                let last = if player == 0 && self.humans < 2 { 4 } else { usize::from(player) + 1 };
                for hp in &mut self.hp[usize::from(player)..last] {
                    *hp = stamina(*hp, by);
                }
            }
            Key::Start | Key::Button(_) if player == 0 => {
                self.arena =
                    if self.stage < ARENAS.len() { self.stage } else { self.clock as usize * 7 % ARENAS.len() };
                play(roster::CONFIRM);
                return self.go(Page::Battle);
            }
            _ => return,
        }
        play(roster::MOVE);
    }

    /// The menu over a fight: after a match, or while it pauses.
    fn choices(&self) -> &'static [(Choice, &'static str); 4] {
        if self.fight.winner().is_some() && matches!(self.fight.phase, Phase::Over(REST..)) { &AFTER } else { &PAUSE }
    }
    fn pause(&mut self, row: usize, player: u8, key: Key) {
        let choices = self.choices();
        let choice = match key {
            Key::Up | Key::Down => {
                self.paused = Some(cycle(row, if key == Key::Up { -1 } else { 1 }, choices.len()));
                return play(roster::MOVE);
            }
            Key::Back if choices[0].0 == Choice::Resume => Choice::Resume,
            Key::Back => Choice::Title,
            Key::Start | Key::Button(0..4) => choices[row].0,
            _ => return,
        };
        play(if key == Key::Back { roster::CANCEL } else { roster::CONFIRM });
        match choice {
            Choice::Resume => self.paused = None,
            Choice::Characters => {
                let (mode, humans, course) = (self.mode, self.humans, self.course);
                self.begin(mode, humans, course);
            }
            Choice::Stage => self.go(Page::Stage),
            Choice::Again => self.go(Page::Battle),
            Choice::Title => self.go(Page::Title),
            // Online only the one who asked closes the game.
            Choice::Exit if self.online.seat.is_none_or(|seat| seat == usize::from(player)) => sdk::exit(""),
            Choice::Main | Choice::Exit => self.go(Page::Main),
        }
        sdk::duck(self.paused.is_some());
        // The button that chose must not also strike.
        sdk::release_keys();
    }

    /// After a match: the next one, another try, or back.
    fn after(&mut self, winner: usize) {
        let won = winner == 0;
        match self.course {
            Course::Arcade if won && self.won + 1 == LADDER => self.go(Page::Main),
            Course::Arcade => {
                self.won += usize::from(won);
                self.climb();
            }
            Course::Infinity if won => {
                self.won += 1;
                let p = &self.fight.players[0];
                // A win without a scratch brings another vessel.
                self.vessels = (self.vessels + i32::from(p.hp >= self.hp[0])).min(8);
                let left = i32::from(self.fight.time / 60);
                (self.hp[0], self.store) = carry(p.hp, left, self.store, self.vessels);
                self.climb();
            }
            Course::Infinity => self.go(Page::Main),
            // They have a menu instead.
            Course::Match | Course::Practice => {}
        }
    }

    fn battle(&mut self, input: &Input) {
        if let Some(row) = self.paused {
            if let Some(&(player, key)) = input.keys.first() {
                self.pause(row, player, key);
            }
            return;
        }
        let has = |key| input.keys.iter().any(|k| k.1 == key);
        if let (Some(w), Phase::Over(REST..)) = (self.fight.winner(), self.fight.phase) {
            if !self.alone() {
                self.paused = AFTER.iter().position(|c| c.0 == Choice::Again);
                return;
            }
            let press = has(Key::Start) || has(Key::Button(0));
            // A victory in the arcade goes on by itself; a button only skips what comes next.
            match self.fight.showing() {
                Some((show, tick)) if press || tick >= show.end => return self.after(w),
                None if press && self.fight.show.is_some() && w == 0 => self.fight.phase = Phase::Over(show::WAIT),
                None if press => return self.after(w),
                _ => {}
            }
            if has(Key::Back) {
                return self.go(Page::Title);
            }
        } else if has(Key::Start) || has(Key::Back) || input.blurred && !self.online.open {
            self.paused = Some(0);
            return sdk::duck(true);
        }
        self.shout = self.shout.saturating_sub(1);
        self.spent += u32::from(self.fight.phase == Phase::Fight);
        if self.course == Course::Practice {
            // Whoever is on their feet again is as good as new.
            for (p, hp) in self.fight.players.iter_mut().zip(self.hp).filter(|(p, _)| p.state == State::Free) {
                (p.hp, p.gauge) = (hp, GAUGE);
            }
        }
        for event in self.fight.tick(&input.pads) {
            match event {
                Event::Sound(number) => play(number),
                Event::Go => self.shout = 35,
                Event::Hit | Event::Block | Event::End => {}
            }
        }
    }

    fn tick(&mut self, input: &Input) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.track.is_empty() {
            self.music(roster::MENU_MUSIC);
        }
        if self.online.open {
            if let Some(input) = self.sync(input) {
                self.play(&input);
            }
        } else {
            self.online_text(&input.text);
            self.play(input);
        }
    }
    fn play(&mut self, input: &Input) {
        self.clock += 1;
        if self.page == Page::Battle {
            return self.battle(input);
        }
        let page = self.page;
        for &(player, key) in &input.keys {
            match page {
                Page::Select => self.select(player, key),
                Page::Stage => self.choose_stage(player, key),
                Page::Main => self.main_page(key),
                Page::Title => self.title(key),
                Page::Options => self.set_options(key),
                Page::Online => {
                    play(roster::MOVE);
                    self.online_key(key);
                }
                Page::Brief if key == Key::Back => self.go(Page::Main),
                Page::Brief if matches!(key, Key::Start | Key::Button(_)) => {
                    play(roster::CONFIRM);
                    self.begin(Mode::Versus, 1, Course::Infinity);
                }
                Page::Brief | Page::Battle => {}
            }
            if self.page != page {
                return;
            }
        }
        if self.page == Page::Select && self.clock >= PATIENCE {
            while let Some(i) = self.ready.iter().position(|r| !r).filter(|_| self.page == Page::Select) {
                self.confirm(i, 0);
            }
        }
    }

    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        let mut camera = None;
        // The first picture of a fight only says that it loads.
        if self.page == Page::Battle && self.clock > 0 {
            let aspect = (size[0] / size[1].max(1.)).max(0.2);
            let costumes: Vec<usize> = self.picks.iter().map(|p| p.1).collect();
            camera =
                Some(self.view.fight(&self.fight, self.arena, &costumes, self.course == Course::Arcade, aspect)?);
        }
        let mut c = Canvas::new(size, &self.sheet);
        match (self.page, camera) {
            (Page::Main, _) => self.panels(&mut c),
            (Page::Title, _) => self.logo(&mut c),
            (Page::Options, _) => self.settings(&mut c),
            (Page::Online, _) => self.lobby(&mut c),
            (Page::Brief, _) => self.brief(&mut c),
            (Page::Select, _) => self.portraits(&mut c),
            (Page::Stage, _) => self.stages(&mut c),
            (Page::Battle, None) => {
                c.fill([0, 0, 0, 255]);
                c.text(Font::Big, [340., 400.], "NOW LOADING", ui::WHITE, Align::Right);
            }
            (Page::Battle, Some(camera)) => {
                self.effects(&mut c, camera, size);
                match self.fight.showing() {
                    Some((show, tick)) => {
                        let dark = f32::from(tick + 24).max(show.end.into()) - f32::from(show.end);
                        c.fill([0, 0, 0, (dark * 255. / 24.).min(255.) as u8]);
                    }
                    None => self.hud(&mut c),
                }
            }
        }
        if self.online.stalled > 30 {
            c.text(Font::Small, [180., 430.], "WAITING FOR THE OTHER PLAYERS", ui::YELLOW, Align::Center);
        }
        sdk::draw(c.list);
        Ok(())
    }

    fn panels(&self, c: &mut Canvas) {
        c.fill([0, 0, 0, 255]);
        // Drawn on a page of 560 x 480 dots whose edges a screen cuts off.
        let put = |c: &mut Canvas, name: &str, [x, y]: [f32; 2], [w, h]: [f32; 2], on: bool| {
            let k = ui::WIDE / 506.;
            c.image(name, [(x - 27.) * k, y - 12., w * k, h], if on { ui::WHITE } else { ui::DIM });
        };
        let page = [256., 240.];
        let on = |i| self.panel == i;
        put(c, "title_347_01-00", [26., 0.], page, on(0));
        put(c, "title_347_01-01", [283., 0.], page, on(1));
        put(c, "title_408_01-09", [26., 240.], page, on(2));
        put(c, "title_408_01-10", [284., 240.], page, on(3));
        for (i, (icon, at, _, _)) in SMALL.into_iter().enumerate() {
            put(c, icon, at, [64., 58.], on(2) && self.small == i);
        }
        let name = if on(2) { SMALL[self.small].2 } else { "title_408_01-06" };
        put(c, name, [139., 264.], [128., 110.], on(2));
        c.text(Font::Small, [180., 440.], self.note, ui::YELLOW, Align::Center);
    }

    fn logo(&self, c: &mut Canvas) {
        c.fill([0, 0, 0, 255]);
        for i in 0..4 {
            let at = [180. * (i % 2) as f32, 240. * (i / 2) as f32 - 12., 180., 240.];
            c.image(&format!("fight_501_01-{i:02}"), at, ui::WHITE);
        }
        let (item, name) = MENU[self.row];
        let group = matches!(item, Item::Teams | Item::Free);
        let name = if group { format!("{name}: {} PLAYERS", self.humans.max(1)) } else { name.to_owned() };
        c.text(Font::Small, [180., 368.], &name, ui::YELLOW, Align::Center);
        let edge = 22. + name.len() as f32 * 4.;
        for (way, x) in [("fight_503_01-01", 180. - edge - 12.), ("fight_503_01-02", 180. + edge)] {
            c.plain(way, [x, 368.], ui::WHITE);
        }
    }

    /// Dark artwork, a heading and rows, the chosen one on a bar.
    fn sheet_page(c: &mut Canvas, heading: &str) {
        c.fill([0, 0, 0, 255]);
        for i in 0..4 {
            let at = [192. * (i % 2) as f32 - 12., 240. * (i / 2) as f32 - 12., 192., 240.];
            c.image(&format!("fight_519_01-{i:02}"), at, [130, 130, 130, 255]);
        }
        c.text(Font::Big, [180., 33.], heading, ui::WHITE, Align::Center);
    }
    fn row(c: &mut Canvas, y: f32, name: &str, value: &str, on: bool) {
        if on {
            c.rect([16., y - 3., 328., 46.], [170, 190, 230, 150]);
            c.arrow([20., y + 2., 12., 36.], Way::Right);
        }
        if value.is_empty() {
            return c.text(Font::Big, [180., y], name, ui::WHITE, Align::Center);
        }
        c.text(Font::Big, [40., y], name, ui::WHITE, Align::Left);
        c.text(Font::Big, [336., y], value, ui::WHITE, Align::Right);
    }
    fn settings(&self, c: &mut Canvas) {
        Self::sheet_page(c, "GAME SETTINGS");
        let o = &self.options;
        let time = if TIMES[o.time] == 0 { "INFINITY".to_owned() } else { TIMES[o.time].to_string() };
        let rows = [
            ("CPU LEVEL", LEVELS[o.level].to_owned()),
            ("SETCOUNT", o.goal.to_string()),
            ("TIME", time),
            ("HIT POINTS", o.hp.to_string()),
            ("MUSIC", if o.music { "ON" } else { "OFF" }.to_owned()),
            ("EXIT", String::new()),
        ];
        for (i, (name, value)) in rows.iter().enumerate() {
            Self::row(c, 105. + 48. * i as f32, name, value, self.option == i);
        }
    }

    fn brief(&self, c: &mut Canvas) {
        c.poster("title_475_01-01", 252., self.clock);
        c.text(Font::Big, [180., 70.], "INFINITY BATTLE", ui::WHITE, Align::Center);
        c.rect([8., 116., 344., 118.], [170, 175, 190, 255]);
        c.rect([12., 122., 336., 106.], [0, 8, 60, 255]);
        for (i, line) in [
            "Defeat opponents one after another!",
            "By winning, recover stamina based on the time remaining.",
            "Any excess stamina is stored in the heart vessel.",
            "Perfect wins increase the number of vessels.",
        ]
        .iter()
        .enumerate()
        {
            c.text(Font::Fine, [180., 128. + 24. * i as f32], line, ui::WHITE, Align::Center);
        }
    }

    fn portraits(&self, c: &mut Canvas) {
        c.hall(self.clock);
        // The arcade chooses the opponents.
        let count = if self.alone() { 1 } else { self.picks.len() };
        for (i, &(id, _)) in self.picks.iter().enumerate().take(count) {
            // Two stand on the page as in the original, more side by side.
            let (x, size) = match count {
                1 | 2 => ([84., 272.][i], 1.),
                _ => (ui::WIDE * (i as f32 + 0.5) / count as f32, 0.68),
            };
            let [w, h] = [128. * size, 220. * size];
            let at = [x - w * 0.5, 288. - h, w, h];
            let picture = format!("portrait_{id:02}");
            let dim = if self.ready[i] { [255; 4] } else { [150, 150, 150, 190] };
            let right = if count > 2 && self.mode == Mode::Teams { i > 1 } else { i % 2 == 1 };
            if right {
                c.mirrored(&picture, at, premultiplied(dim))
            } else {
                c.image(&picture, at, dim)
            }
            if count > 2 {
                c.text(Font::Small, [x, 298.], FIGHTERS[id].name, ui::WHITE, Align::Center);
            } else {
                c.name(FIGHTERS[id].title, [x + 6., 306.]);
            }
            let who = if i < self.humans { format!("{}P", i + 1) } else { "CPU".to_owned() };
            let color = if self.mode == Mode::Versus { ui::WHITE } else { COLORS[self.fight_team(i)] };
            c.image("fight_503_01-03", [x - 24., 326., 60., 63.], ui::WHITE);
            c.text(Font::Small, [x + 6., 346.], &who, color, Align::Center);
        }
        let left = (PATIENCE.saturating_sub(self.clock)).div_ceil(60);
        c.text(Font::Led, [180., 188.], &format!("{left:02}"), ui::LED, Align::Center);
        c.text(Font::Small, [180., 408.], "OTHER ATTACK BUTTONS BRING THE OTHER COSTUME", ui::WHITE, Align::Center);
    }
    fn fight_team(&self, i: usize) -> usize {
        if self.mode == Mode::Teams { i / 2 } else { i }
    }

    fn stages(&self, c: &mut Canvas) {
        c.hall(self.clock);
        c.rect([-c.margin(), 58., ui::WIDE + 2. * c.margin(), 338.], [0, 0, 0, 90]);
        c.text(Font::Big, [180., 83.], "STAGE SELECT", ui::WHITE, Align::Center);
        let (name, preview) = ARENAS.get(self.stage).map_or(("RANDOM", "fight_518_03-00"), |a| (a.name, a.preview));
        c.rect([101., 126., 158., 122.], [205, 205, 205, 255]);
        c.rect([104., 129., 152., 116.], [90, 90, 90, 255]);
        c.image(preview, [108., 132., 144., 110.], ui::WHITE);
        c.text(Font::Big, [180., 252.], name, ui::WHITE, Align::Center);
        let edge = 34. + name.len() as f32 * 8.;
        let edge = edge.max(97.);
        c.arrow([180. - edge - 11., 254., 11., 38.], Way::Left);
        c.arrow([180. + edge, 254., 11., 38.], Way::Right);
        let count = self.picks.len();
        for i in 0..count {
            let x = if count == 2 { [102., 258.][i] } else { ui::WIDE * (i as f32 + 0.5) / count as f32 };
            let text = if count == 2 { format!("HP {}", self.hp[i]) } else { self.hp[i].to_string() };
            c.arrow([x - 15., 314., 30., 14.], Way::Up);
            c.text(Font::Big, [x, 333.], &text, ui::WHITE, Align::Center);
            c.arrow([x - 15., 376., 30., 14.], Way::Down);
        }
    }

    fn lobby(&self, c: &mut Canvas) {
        let o = &self.online;
        Self::sheet_page(c, "ONLINE");
        if o.open {
            let waiting = format!("WAITING FOR PLAYERS: {} OF {}", o.connected, o.players());
            return c.text(Font::Small, [180., 220.], &waiting, ui::WHITE, Align::Center);
        }
        let digit = |(i, n): (usize, &u8)| if i == o.digit { format!("[{n}]") } else { format!(" {n} ") };
        let mode = ["1 VS 1", "2 VS 2", "FREE FOR ALL"][o.mode];
        let rows = [
            ("MODE", if o.host { mode.into() } else { format!("{mode} (THE HOST DECIDES)") }),
            ("PLAYERS", o.players().to_string()),
            ("ROOM", if o.host { "CREATE" } else { "JOIN" }.into()),
            ("CODE", o.code.iter().enumerate().map(digit).collect()),
            ("SERVER", if o.editing { format!("{}_", o.server) } else { o.server.clone() }),
            ("", if o.host { "CREATE THE ROOM" } else { "JOIN THE ROOM" }.into()),
        ];
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = 116. + 44. * i as f32;
            if i == o.row {
                c.rect([16., y - 18., 328., 36.], [170, 190, 230, 150]);
                c.arrow([20., y - 14., 10., 28.], Way::Right);
            }
            // The disc's letters lack signs that an address can have.
            c.note([40., y], 19., name, ui::WHITE, Align::Left);
            c.note([110., y], 19., value, ui::WHITE, Align::Left);
        }
        let help = match o.row {
            3 => "LEFT AND RIGHT CHOOSE A DIGIT, HIGH AND LOW CHANGE IT",
            4 if o.editing => "TYPE THE ADDRESS, THEN PRESS ENTER",
            4 => "ENTER EDITS THE SERVER THAT ALL PLAYERS USE",
            5 => "ALL NEED THE SAME SERVER, CODE AND PLAYERS",
            _ => "LEFT AND RIGHT CHANGE IT",
        };
        c.text(Font::Small, [180., 400.], if o.note.is_empty() { help } else { &o.note }, ui::YELLOW, Align::Center);
    }

    /// Hits, dust, shots and, with more than two fighters, who is who.
    fn effects(&self, c: &mut Canvas, camera: Camera, size: [f32; 2]) {
        // White with a dark, a red and a blue edge.
        const GLOW: &str = "fight_052_01-21";
        const FIRE: &str = "fight_052_01-18";
        const COLD: &str = "fight_052_01-14";
        let f = &self.fight;
        // A round picture so many metres wide around a place.
        let place = |at: Vec3, wide: f32| {
            let ([x, y], metre) = camera.project(at, size)?;
            let r = wide * metre * 0.5;
            Some([x - r, y - r, 2. * r, 2. * r])
        };
        for s in &f.sparks {
            let age = f32::from(s.age);
            let fade = |ticks: f32| (1. - age / ticks).max(0.);
            match s.trace {
                Trace::Dust | Trace::Thump => {
                    // Puffs that spread and thin out: a few at a foot, a ring around a body.
                    let ring = s.trace == Trace::Thump;
                    let count = if ring { 12 } else { 4 };
                    for i in 0..count {
                        let way = Vec2::from_angle(i as f32 * std::f32::consts::TAU / count as f32 + s.at.x * 9.);
                        let out = way * if ring { 0.35 + age * 0.04 } else { 0.06 + age * 0.012 };
                        let at = s.at + Vec3::new(out.x, 0.04 + age * 0.006, out.y);
                        let light = fade(24.) * if ring { 50. } else { 45. };
                        if let Some(at) = place(at, 0.26 + age * 0.014) {
                            c.light(GLOW, at, [light as u8; 3]);
                        }
                    }
                }
                Trace::Hit | Trace::Guard => {
                    let hit = s.trace == Trace::Hit;
                    let power = (s.power as f32 / 20.).clamp(0.7, 1.3);
                    // A guarded strike only throws sparks.
                    if let Some(at) = place(s.at, (0.6 + age * 0.045) * power).filter(|_| hit) {
                        c.light(FIRE, at, [(fade(15.) * 230.) as u8; 3]);
                    }
                    let Some(([x, y], metre)) = camera.project(s.at, size) else { continue };
                    for i in 0..if hit { 9 } else { 5 } {
                        let way = Vec2::from_angle(i as f32 * 2.4 + s.at.x * 7.);
                        let far = (0.08 + age * 0.045) * power * metre;
                        let long = 0.12 * power * fade(12.) * metre;
                        let ends = [far, far + long].map(|r| [x + way.x * r, y + way.y * r]);
                        let [r, g, b] = if hit { [255, 235, 140] } else { [190, 215, 255] };
                        let color = [r, g, b, (fade(12.) * 255.) as u8];
                        c.list.push(Draw::Line { ends, width: metre * 0.012, color });
                    }
                }
            }
        }
        for s in &f.shots {
            let look = shot(f.players[s.owner].id);
            let at = Vec3::new(s.pos.x, 1.1, s.pos.y);
            let wide = look.wide * (0.8 + 0.01 * s.power as f32);
            for i in 0..look.tail {
                let back = s.way * i as f32 * 0.16;
                let part = 1. - i as f32 / look.tail as f32;
                if let Some(at) = place(at - Vec3::new(back.x, 0., back.y), wide * (0.4 + 0.6 * part)) {
                    c.light(GLOW, at, look.color.map(|v| (f32::from(v) * part * 0.8) as u8));
                }
            }
            if let Some(at) = place(at, wide * 0.6) {
                c.light(GLOW, at, [255; 3]);
            }
        }
        for p in f.players.iter().filter(|p| p.charging() > 0) {
            // It gathers, and flashes blue when it is full.
            let full = p.charging() >= fight::FULL;
            let beat = (f.ticks % 12) as f32 / 12.;
            let color = if full { [170; 3] } else { [70, 60, 40] };
            let wide = if full { 1.6 + beat } else { 1.2 - beat * 0.6 };
            if let Some(at) = place(Vec3::new(p.pos.x, 1., p.pos.y), wide) {
                c.light(if full { COLD } else { GLOW }, at, color);
            }
        }
        if f.mode == Mode::Versus {
            return;
        }
        for (i, p) in f.players.iter().enumerate().filter(|(_, p)| p.hp > 0) {
            if let Some((at, _)) = camera.project(Vec3::new(p.pos.x, 1.95 + p.height, p.pos.y), size) {
                let text = if i < self.humans { format!("{}P", i + 1) } else { "CPU".into() };
                let (row, align) = (Row::Bottom, Align::Center);
                let label =
                    Draw::Text { text, at, size: size[1] * 0.034, align, row, mono: false, color: COLORS[p.team] };
                c.list.push(label);
            }
        }
    }

    fn hud(&self, c: &mut Canvas) {
        let f = &self.fight;
        let group = f.players.len() > 2;
        for (i, p) in f.players.iter().enumerate() {
            // Two on each side, the second one below. Both bars empty from their outer ends.
            let side = if group { i / 2 } else { i };
            let y = if group { 54. * (i % 2) as f32 } else { 0. };
            let x = [20., 212.][side];
            c.rect([x - 1., 35. + y, 130., 26.], [96, 110, 170, 255]);
            c.rect([x, 37. + y, 128., 22.], [0, 0, 0, 255]);
            let full = f.rules.hp[i % 4].max(HEALTH);
            let bar = |c: &mut Canvas, part: f32, y: f32, lines: &[[u8; 3]]| {
                let wide = 128. * part.clamp(0., 1.);
                let x = if side == 0 { x + 128. - wide } else { x };
                for (n, [r, g, b]) in lines.iter().enumerate() {
                    c.rect([x, y + 2. * n as f32, wide, 2.], [*r, *g, *b, 255]);
                }
            };
            const LIFE: [[u8; 3]; 7] =
                [[0, 40, 32], [0, 96, 80], [0, 140, 116], [0, 184, 152], [0, 140, 116], [0, 96, 80], [0, 48, 40]];
            const POWER: [[u8; 3]; 4] = [[110, 70, 70], [255, 184, 184], [255, 184, 184], [96, 56, 56]];
            bar(c, p.hp as f32 / full as f32, 37. + y, &LIFE);
            bar(c, p.gauge / GAUGE, 51. + y, &POWER);
            c.image("fight_500_01-01", [x - 7., 35. + y, 8., 26.], ui::STEEL);
            c.image("fight_500_01-04", [x + 127., 35. + y, 8., 26.], ui::STEEL);
            let color = if group { COLORS[p.team] } else { ui::NAME };
            let (edge, align) = if side == 0 { (x, Align::Left) } else { (x + 128., Align::Right) };
            c.text(Font::Small, [edge, 63. + y], FIGHTERS[p.id].name, color, align);
            // A team's rounds stand beside its first fighter.
            if group && f.mode == Mode::Teams && i % 2 == 1 {
                continue;
            }
            for n in 0..f.rules.goal {
                let at = if side == 0 { x + 114. - 14. * f32::from(n) } else { x + 14. * f32::from(n) };
                let won = n < f.wins.get(p.team).copied().unwrap_or(0);
                c.plain(if won { "fight_500_01-07" } else { "fight_500_01-06" }, [at, 66. + y], ui::WHITE);
            }
        }
        c.image("fight_500_01-00", [148., 26., 64., 44.], ui::STEEL);
        if f.rules.seconds == 0 {
            c.image("fight_500_01-19", [164., 30., 32., 36.], ui::LED);
        } else {
            c.text(Font::Led, [180., 30.], &format!("{:02}", f.time.div_ceil(60).min(99)), ui::LED, Align::Center);
        }
        match self.course {
            Course::Arcade => {
                let (s, part) = (self.spent / 60, self.spent % 60 * 100 / 60);
                let time = format!("{:02}'{:02}\"{part:02}", s / 60, s % 60);
                c.text(Font::Small, [54., 16.], &time, ui::YELLOW, Align::Left);
            }
            Course::Infinity => {
                c.text(Font::Small, [20., 16.], &format!("{} WINS", self.won), ui::YELLOW, Align::Left);
                for n in 0..self.vessels {
                    // Eight pictures from an empty heart to a full one.
                    let level = (self.store - n * VESSEL).clamp(0, VESSEL) * 7 / VESSEL;
                    let at = [20. + 17. * n as f32, 84., 16., 26.];
                    c.image(&format!("fight_052_01-{}", 32 + level), at, ui::WHITE);
                }
            }
            Course::Match | Course::Practice => {}
        }
        if let Some(row) = self.paused {
            return self.pause_page(c, row);
        }
        let alive = |team: usize| f.players.iter().any(|p| p.team == team && p.hp > 0);
        let left = (0..f.wins.len()).filter(|&t| alive(t)).count();
        let last = self.course == Course::Arcade && self.won + 1 == LADDER;
        // Whoever won without a scratch.
        let clean = f.players.iter().enumerate().any(|(i, p)| p.hp >= f.rules.hp[i % 4]);
        let word = match f.phase {
            Phase::Ready(_) => "READY".to_owned(),
            Phase::Fight if self.shout > 0 => "GO!!".to_owned(),
            Phase::Over(100..) if self.alone() && f.winner() == Some(1) => match self.course {
                Course::Arcade => "CONTINUE?".to_owned(),
                _ => "GAME OVER".to_owned(),
            },
            Phase::Over(100..) if last && f.winner() == Some(0) => "CONGRATULATIONS".to_owned(),
            Phase::Over(100..) if let (Some(w), Mode::Teams) = (f.winner(), f.mode) => format!("TEAM {} WINS", w + 1),
            Phase::Over(100..) if let (Some(w), Mode::Free) = (f.winner(), f.mode) => {
                format!("{} WINS", FIGHTERS[f.players[w].id].name)
            }
            Phase::Over(REST..) if f.show.is_some() => String::new(),
            Phase::Over(_) if left == 0 => "DRAW".to_owned(),
            Phase::Over(_) if left > 1 => "TIME UP".to_owned(),
            Phase::Over(_) if clean => "EXCELLENT".to_owned(),
            Phase::Over(_) if f.show.is_some() => if alive(0) { "YOU WIN" } else { "YOU LOSE" }.to_owned(),
            Phase::Over(_) => "K.O.".to_owned(),
            Phase::Fight => String::new(),
        };
        c.text(Font::Big, [180., 188.], &word, ui::WHITE, Align::Center);
        let waits = f.show.is_none() || f.winner() == Some(1);
        if self.alone() && waits && f.winner().is_some() && matches!(f.phase, Phase::Over(REST..)) {
            c.text(Font::Small, [180., 240.], "PRESS START", ui::YELLOW, Align::Center);
        }
    }
    fn pause_page(&self, c: &mut Canvas, row: usize) {
        let choices = self.choices();
        let after = choices[0].0 != Choice::Resume;
        if !after {
            c.fill([0, 0, 0, 150]);
        }
        c.text(Font::Big, [180., 88.], if after { "SELECT MENU" } else { "PAUSE" }, ui::WHITE, Align::Center);
        for (i, (_, name)) in choices.iter().enumerate() {
            Self::row(c, 150. + 44. * i as f32, name, "", i == row);
        }
        if after {
            return;
        }
        for (i, line) in [
            "1 HIGH   2 LOW   3 SPECIAL (HOLD TO CHARGE)   4 GUARD   L1/R1 JUMP",
            "Standing still stops high and middle strikes, guard ducks and stops low ones.",
            "Guard with high and low: throw.   Guard with a direction: step aside.",
            "Two attack buttons at once, or a run, bring other strikes.",
        ]
        .iter()
        .enumerate()
        {
            c.text(Font::Fine, [180., 336. + 24. * i as f32], line, ui::WHITE, Align::Center);
        }
    }
}

/// How a shot looks: its color, metres across, and how many lights trail behind.
pub struct Shot {
    pub color: [u8; 3],
    pub wide: f32,
    pub tail: usize,
}
pub fn shot(id: usize) -> Shot {
    let (color, wide, tail) = match id {
        // A rocket and its smoke, then the line of a gun.
        1 => ([255, 190, 120], 0.7, 10),
        2 | 17 => ([255, 240, 200], 0.25, 9),
        7 => ([255, 110, 30], 1.0, 6),
        8 => ([200, 90, 255], 0.6, 4),
        11 => ([255, 220, 60], 0.8, 3),
        9 => ([255, 230, 90], 1.0, 4),
        _ => ([110, 170, 255], 0.9, 5),
    };
    Shot { color, wide, tail }
}
fn premultiplied([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let part = |v: u8| (u16::from(v) * u16::from(a) / 255) as u8;
    [part(r), part(g), part(b), a]
}

struct App(Option<Ehrgeiz>);

fn fail<T>(e: anyhow::Error) -> Option<T> {
    sdk::exit(&format!("Ehrgeiz: {e:#}"));
    None
}

impl Game for App {
    fn new() -> Self {
        Self(Ehrgeiz::open().map_or_else(fail, Some))
    }
    fn tick(&mut self, input: &Input) {
        if let Some(g) = &mut self.0 {
            g.tick(input);
        }
    }
    fn draw(&mut self, size: [f32; 2]) {
        if let Some(Err(e)) = self.0.as_mut().map(|g| g.draw(size)) {
            self.0 = fail(e);
        }
    }
}
#[cfg(feature = "game")]
sdk::game!(App);

#[cfg(test)]
mod tests;
