//! Local fights with the fighters, arenas and sounds of the player's own Ehrgeiz disc.
mod fight;
mod model;
#[allow(dead_code)]
mod roster;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Event, Fight, GOAL, HEALTH, Phase};
use glam::Vec2;
use kumite_sdk::{self as sdk, Align, Draw, Game, Input, Key, MusicFile, Row, SoundFile};
use roster::{ARENAS, FIGHTERS};

const WHITE: [u8; 4] = [240, 240, 240, 255];
const RED: [u8; 4] = [226, 38, 30, 255];
const GOLD: [u8; 4] = [255, 190, 60, 255];
const SHADE: [u8; 4] = [8, 8, 14, 215];
const MODES: [&str; 2] = ["1 PLAYER VS CPU", "2 PLAYERS"];

fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("missing {file}"))
}
fn png(bytes: &[u8]) -> Result<image::RgbaImage> {
    Ok(image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.into_rgba8())
}
fn play(file: &str, volume: f32) {
    let path = format!("assets/{file}");
    sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
}
fn cycle(i: usize, forward: bool, count: usize) -> usize {
    (i + if forward { 1 } else { count - 1 }) % count
}
/// Where the fighters can go, in metres.
fn floor(arena: usize) -> [Vec2; 2] {
    let [x0, z0, x1, z1] = ARENAS[arena].floor.map(|v| v * view::ARENA_SCALE);
    [Vec2::new(x0, z0), Vec2::new(x1, z1)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Select,
    Arena,
    Battle,
}

struct Ehrgeiz {
    view: view::View,
    page: Page,
    /// Index of `MODES`.
    mode: usize,
    /// Fighter and costume.
    picks: [(usize, usize); 2],
    ready: [bool; 2],
    arena: usize,
    fight: Fight,
    paused: bool,
    ticks: u32,
    track: &'static str,
}

impl Ehrgeiz {
    fn open() -> Result<Self> {
        for (i, file) in roster::LOGO.iter().enumerate() {
            let im = png(&read(file)?)?;
            ensure!(sdk::texture(i as u32 + 1, [im.width(), im.height()], true, &im), "cannot show {file}");
        }
        sdk::touch_menu(true);
        Ok(Self {
            view: Default::default(),
            page: Page::Title,
            mode: 0,
            picks: [(10, 0), (13, 0)],
            ready: [false; 2],
            arena: 0,
            fight: Fight::new([10, 13], floor(0), true),
            paused: false,
            ticks: 0,
            track: "",
        })
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.ready = [false; 2];
        self.paused = false;
        self.fight = Fight::new(self.picks.map(|p| p.0), floor(self.arena), self.mode == 0);
        sdk::share_keyboard(self.mode == 1 && matches!(page, Page::Select | Page::Battle));
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
        sdk::duck(false);
        let track = if page == Page::Battle { ARENAS[self.arena].music } else { roster::MENU_MUSIC };
        self.music(track);
    }

    /// A pak made without music has no such file.
    fn music(&mut self, track: &'static str) {
        if self.track == track {
            return;
        }
        self.track = track;
        let path = format!("assets/{track}");
        let file = MusicFile { path: &path, gain: 0.4, looped: true, start: 0., loop_at: 0. };
        sdk::music_file(sdk::file_size(&path).map(|_| file));
    }

    /// Select: a player changes their own pick. Against the CPU the first player then picks for it too.
    fn select(&mut self, player: u8, key: Key) {
        let i = if self.mode == 1 { usize::from(player.min(1)) } else { usize::from(self.ready[0]) };
        let (id, costume) = &mut self.picks[i];
        match key {
            Key::Back if self.ready == [false; 2] => return self.go(Page::Title),
            Key::Back => self.ready = [false; 2],
            _ if self.ready[i] => return,
            Key::Left | Key::Right => {
                *id = cycle(*id, key == Key::Right, FIGHTERS.len());
                *costume = (*costume).min(FIGHTERS[*id].costumes - 1);
            }
            Key::Up | Key::Down => *costume = cycle(*costume, true, FIGHTERS[*id].costumes),
            Key::Start | Key::Button(0..4) => self.ready[i] = true,
            Key::Button(_) => return,
        }
        play(roster::SELECT, 0.5);
        if self.ready == [true; 2] {
            return self.go(Page::Arena);
        }
        for (p, pick) in self.fight.players.iter_mut().zip(self.picks) {
            p.id = pick.0;
        }
    }

    fn battle(&mut self, input: &Input) {
        let keys = || input.keys.iter().map(|k| k.1);
        let over = self.fight.winner().is_some();
        if keys().any(|k| k == Key::Back) {
            return self.go(Page::Select);
        }
        if over && matches!(self.fight.phase, Phase::Over(90..)) && keys().any(|k| k == Key::Start) {
            return self.go(Page::Battle);
        }
        let pause = !over && keys().any(|k| k == Key::Start);
        if pause || (input.blurred && !self.paused) {
            self.paused = !self.paused;
            sdk::duck(self.paused);
        }
        if self.paused {
            return;
        }
        match self.fight.tick([input.pads[0], input.pads[1]]) {
            Some(Event::Hit) => play(roster::HITS[self.fight.ticks as usize % roster::HITS.len()], 0.8),
            Some(Event::Heavy | Event::End) => play(roster::HEAVY, 1.),
            Some(Event::Block) => play(roster::BLOCK, 0.6),
            Some(Event::Go) => play(roster::SELECT, 0.8),
            None => {}
        }
    }

    fn tick(&mut self, input: &Input) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.track.is_empty() {
            self.music(roster::MENU_MUSIC);
        }
        match self.page {
            Page::Battle => return self.battle(input),
            Page::Select => {
                for p in &mut self.fight.players {
                    p.frame = p.frame.wrapping_add(1);
                }
                for &(player, key) in &input.keys {
                    if self.page == Page::Select {
                        self.select(player, key);
                    }
                }
                return;
            }
            _ => {}
        }
        let Some(&(_, key)) = input.keys.first() else { return };
        match (self.page, key) {
            (Page::Title, Key::Back) => sdk::exit(""),
            (Page::Title, Key::Up | Key::Down | Key::Left | Key::Right) => self.mode ^= 1,
            (Page::Title, _) => self.go(Page::Select),
            (_, Key::Back) => self.go(Page::Select),
            (_, Key::Up | Key::Left) => self.arena = cycle(self.arena, false, ARENAS.len()),
            (_, Key::Down | Key::Right) => self.arena = cycle(self.arena, true, ARENAS.len()),
            _ => self.go(Page::Battle),
        }
        play(roster::SELECT, 0.5);
    }

    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        let aspect = (size[0] / size[1].max(1.)).max(0.2);
        let costumes = self.picks.map(|p| p.1);
        match self.page {
            Page::Title | Page::Arena => self.view.arena(self.arena, self.ticks)?,
            page => self.view.fight(&self.fight, self.arena, costumes, aspect, page == Page::Select)?,
        }
        let mut c = Canvas::new(size);
        match self.page {
            Page::Title => {
                for i in 0..2 {
                    c.image(i + 1, [254. + 226. * i as f32, 90., 226., 128.]);
                }
                for (i, name) in MODES.iter().enumerate() {
                    let y = 330. + 46. * i as f32;
                    let on = i == self.mode;
                    c.rect([330., y - 19., 300., 38.], if on { RED } else { SHADE });
                    c.text([480., y], 20., name, WHITE, Align::Center);
                }
                c.footer("UP / DOWN: CHOOSE     ENTER: SELECT     ESC: QUIT");
            }
            Page::Select => {
                c.header("CHOOSE YOUR FIGHTER");
                for (i, x) in [240., 720.].into_iter().enumerate() {
                    let (id, costume) = self.picks[i];
                    let f = &FIGHTERS[id];
                    let color = if self.ready[i] { GOLD } else { WHITE };
                    c.rect([x - 190., 415., 380., 66.], SHADE);
                    c.text([x, 436.], 24., &format!("<  {}  >", f.name), color, Align::Center);
                    let who = if i == 1 && self.mode == 0 { "CPU".to_owned() } else { format!("PLAYER {}", i + 1) };
                    let state = if self.ready[i] { "READY".to_owned() } else { format!("COSTUME {}", costume + 1) };
                    c.text([x, 464.], 15., &format!("{who}   {state}"), color, Align::Center);
                }
                c.footer("LEFT / RIGHT: FIGHTER     UP / DOWN: COSTUME     ATTACK: READY     ESC: BACK");
            }
            Page::Arena => {
                c.header("CHOOSE THE ARENA");
                c.rect([330., 420., 300., 46.], SHADE);
                c.text([480., 443.], 24., &format!("<  {}  >", ARENAS[self.arena].name), GOLD, Align::Center);
                c.footer("LEFT / RIGHT: ARENA     ENTER: FIGHT     ESC: BACK");
            }
            Page::Battle => self.hud(&mut c),
        }
        sdk::draw(c.list);
        Ok(())
    }

    fn hud(&self, c: &mut Canvas) {
        let f = &self.fight;
        for (i, p) in f.players.iter().enumerate() {
            let full = 370.;
            let width = full * f32::from(p.hp) / f32::from(HEALTH);
            // Both bars empty toward the middle.
            let x = |w: f32| if i == 0 { 40. + full - w } else { 550. };
            c.rect([x(full) - 2., 26., full + 4., 22.], SHADE);
            c.rect([x(width), 28., width, 18.], if p.hp > 25 { GOLD } else { RED });
            let (edge, align) = if i == 0 { (40., Align::Left) } else { (920., Align::Right) };
            c.text([edge, 62.], 17., FIGHTERS[p.id].name, WHITE, align);
            for n in 0..GOAL {
                let at = if i == 0 { 396. - 18. * f32::from(n) } else { 552. + 18. * f32::from(n) };
                c.rect([at, 56., 12., 12.], if n < f.wins[i] { RED } else { SHADE });
            }
        }
        c.text([480., 38.], 30., &f.time.div_ceil(60).to_string(), WHITE, Align::Center);
        let [a, b] = f.players.map(|p| p.hp);
        let round = match f.phase {
            Phase::Ready(n) if n > 25 => format!("ROUND {}", f.wins[0] + f.wins[1] + 1),
            Phase::Ready(_) => "FIGHT".to_owned(),
            Phase::Over(0..70) if a <= 0 || b <= 0 => "K.O.".to_owned(),
            Phase::Over(0..70) => "TIME".to_owned(),
            Phase::Over(_) if let Some(w) = f.winner() => format!("{} WINS", FIGHTERS[f.players[w].id].name),
            Phase::Over(_) if a == b => "DRAW".to_owned(),
            _ => String::new(),
        };
        if self.paused {
            c.rect([-2000., -2000., 5000., 5000.], [0, 0, 0, 150]);
            c.text([480., 150.], 44., "PAUSED", WHITE, Align::Center);
            for (i, line) in [
                "1  HIGH ATTACK          TOWARD + 1  KICK",
                "2  LOW ATTACK           3  SPECIAL",
                "4  GUARD                L1 / R1 / KEY L  JUMP",
                "UP / DOWN  STEP INTO AND OUT OF THE SCREEN",
                "ENTER  GO ON            ESC  LEAVE",
            ]
            .iter()
            .enumerate()
            {
                c.text([480., 230. + 34. * i as f32], 18., line, WHITE, Align::Center);
            }
        } else if !round.is_empty() {
            c.text([482., 182.], 56., &round, [0, 0, 0, 220], Align::Center);
            c.text([480., 180.], 56., &round, RED, Align::Center);
            if matches!(f.phase, Phase::Over(90..)) && f.winner().is_some() {
                c.footer("ENTER: AGAIN     ESC: CHOOSE FIGHTERS");
            }
        }
    }
}

/// A 960 x 540 page in the middle of the window.
struct Canvas {
    scale: f32,
    corner: [f32; 2],
    list: Vec<Draw>,
}

impl Canvas {
    fn new([w, h]: [f32; 2]) -> Self {
        let scale = (w / 960.).min(h / 540.);
        Self { scale, corner: [(w - 960. * scale) * 0.5, (h - 540. * scale) * 0.5], list: vec![] }
    }
    fn at(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let s = self.scale;
        [self.corner[0] + x * s, self.corner[1] + y * s, w * s, h * s]
    }
    fn rect(&mut self, at: [f32; 4], color: [u8; 4]) {
        self.list.push(Draw::Rect { at: self.at(at), round: 0., color });
    }
    fn image(&mut self, texture: u32, at: [f32; 4]) {
        self.list.push(Draw::Image { texture, at: self.at(at), from: [0., 0., 1., 1.], tint: [255; 4] });
    }
    fn text(&mut self, [x, y]: [f32; 2], size: f32, text: &str, color: [u8; 4], align: Align) {
        let [x, y, size, _] = self.at([x, y, size, 0.]);
        self.list.push(Draw::Text {
            text: text.to_owned(),
            at: [x, y],
            size,
            align,
            row: Row::Middle,
            mono: true,
            color,
        });
    }
    fn header(&mut self, text: &str) {
        self.rect([-2000., 0., 5000., 52.], SHADE);
        self.text([480., 26.], 24., text, WHITE, Align::Center);
    }
    fn footer(&mut self, text: &str) {
        self.rect([-2000., 502., 5000., 38.], SHADE);
        self.text([480., 521.], 14., text, WHITE, Align::Center);
    }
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
sdk::game!(App);

#[cfg(test)]
mod tests;
