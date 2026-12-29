//! Online rooms. Every computer sends its pad, waits for the others' and plays the same tick, so the
//! menus and matches that follow need no network code of their own.
use crate::{Course, Ehrgeiz, Page, cycle, fight::Mode};
use kumite_sdk::{self as sdk, Input, Key, Room, button::*};

const SAVE: &str = "online";
pub const MODES: [Mode; 3] = [Mode::Versus, Mode::Teams, Mode::Free];
pub const ROWS: usize = 6;

pub struct Online {
    pub row: usize,
    /// Index into `MODES`. The host's choice counts.
    pub mode: usize,
    players: usize,
    pub host: bool,
    pub code: [u8; 5],
    pub digit: usize,
    pub server: String,
    pub editing: bool,
    pub note: String,
    /// In a room, and how many are there.
    pub open: bool,
    pub connected: u8,
    /// This computer's player once the game runs.
    pub seat: Option<usize>,
    /// Ticks spent waiting for somebody's pad.
    pub stalled: u32,
    last: [u16; 4],
}

impl Online {
    pub fn load() -> Self {
        let saved = sdk::saved(SAVE).and_then(|s| String::from_utf8(s).ok()).filter(|s| !s.is_empty());
        Self {
            row: 0,
            mode: 0,
            players: 4,
            host: true,
            code: [0; 5],
            digit: 0,
            server: saved.unwrap_or_else(|| sdk::preferences().server),
            editing: false,
            note: String::new(),
            open: false,
            connected: 0,
            seat: None,
            stalled: 0,
            last: [0; 4],
        }
    }
    pub fn players(&self) -> usize {
        if self.mode == 0 { 2 } else { self.players }
    }
    pub fn leave(&mut self) {
        if std::mem::take(&mut self.open) {
            sdk::room_leave();
        }
        self.stalled = 0;
        self.seat = None;
    }
    fn edit(&mut self, on: bool) {
        if self.editing != on {
            self.editing = on;
            sdk::typing(on);
            if !on {
                sdk::save(SAVE, self.server.as_bytes());
            }
        }
    }
}

/// A room carries nine bits of each pad: the stick, start and four buttons. Jumping goes as guard and special.
pub fn pack(pad: u16) -> u16 {
    let hop = pad & (SHOULDERS[0] | SHOULDERS[1] | TAG) != 0;
    pad & (UP | DOWN | LEFT | RIGHT | START | 15) | if hop { 12 } else { 0 }
}

impl Ehrgeiz {
    pub fn online_text(&mut self, text: &str) {
        for c in text.chars().filter(|_| self.online.editing) {
            if c == '\u{8}' {
                self.online.server.pop();
            } else if c.is_ascii_graphic() && self.online.server.len() < 192 {
                self.online.server.push(c);
            }
        }
    }
    pub fn online_key(&mut self, key: Key) {
        let o = &mut self.online;
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        if o.open {
            // Only Back does anything while the room fills. `sync` sees to it.
            return;
        }
        if o.editing {
            if matches!(key, Key::Start | Key::Back) {
                o.edit(false);
            }
            return;
        }
        let by = match key {
            Key::Left => -1,
            Key::Right => 1,
            _ => 0,
        };
        match key {
            Key::Back => return self.go(Page::Title),
            Key::Up => o.row = cycle(o.row, -1, ROWS),
            Key::Down => o.row = cycle(o.row, 1, ROWS),
            _ => {}
        }
        match o.row {
            0 => o.mode = cycle(o.mode, by, MODES.len()),
            1 if o.mode > 0 => o.players = 2 + cycle(o.players - 2, by, 3),
            2 if by != 0 => o.host = !o.host,
            3 => {
                o.digit = cycle(o.digit, by, o.code.len());
                let turn = match key {
                    Key::Button(0) => 1,
                    Key::Button(1) => -1,
                    _ => 0,
                };
                let digit = &mut o.code[o.digit];
                *digit = cycle(usize::from(*digit), turn, 10) as u8;
            }
            4 if confirm => o.edit(true),
            5 if confirm => {
                let code: String = o.code.iter().map(|n| char::from(b'0' + n)).collect();
                o.note.clear();
                o.connected = 0;
                o.stalled = 0;
                o.last = [0; 4];
                let players = o.players() as u8;
                if sdk::room_open(o.host, &code, Some(&o.server), players, &o.mode.to_string()) {
                    o.open = true;
                } else {
                    o.note = "ONLINE PLAY IS NOT POSSIBLE HERE".into();
                }
            }
            _ => {}
        }
    }
    fn part_ways(&mut self, why: &str) {
        self.go(Page::Online);
        self.online.note = why.into();
    }
    /// What every player did this tick, the same on all computers. None while it is still on its way.
    pub fn sync(&mut self, input: &Input) -> Option<Input> {
        if input.keys.iter().any(|k| k.1 == Key::Back) {
            self.part_ways("");
            return None;
        }
        let setup = match sdk::room() {
            Room::Failed(why) => {
                self.part_ways(&why);
                return None;
            }
            Room::Waiting { connected } => {
                self.online.connected = connected;
                return None;
            }
            Room::Playing { seat, setup } => {
                self.online.seat = Some(usize::from(seat));
                setup
            }
        };
        if self.page == Page::Online {
            let Some(&item) = setup.parse().ok().and_then(|n: usize| MODES.get(n)) else {
                self.part_ways("THE HOST HAS ANOTHER VERSION");
                return None;
            };
            self.begin(item, self.online.players(), Course::Match);
        }
        let state = self.picks.iter().fold(self.fight.hash(), |h, p| h.wrapping_mul(31) ^ (p.0 * 3 + p.1) as u32);
        let Some(pads) = sdk::room_advance(pack(input.pads[0]), state) else {
            self.online.stalled += 1;
            return None;
        };
        self.online.stalled = 0;
        let mut keys = vec![];
        for (i, (now, last)) in pads.into_iter().zip(self.online.last).enumerate() {
            // Everyone chooses their own fighter, and the first player the arena.
            let turn = self.page != Page::Stage || i == 0;
            let menu = [
                (UP, Key::Up),
                (DOWN, Key::Down),
                (LEFT, Key::Left),
                (RIGHT, Key::Right),
                (START, Key::Start),
                (1, Key::Button(0)),
                (2, Key::Button(1)),
                (4, Key::Button(2)),
                (8, Key::Button(3)),
            ];
            keys.extend(menu.iter().filter(|(b, _)| turn && now & !last & b != 0).map(|&(_, k)| (i as u8, k)));
        }
        self.online.last = pads;
        Some(Input { pads, keys, ..Default::default() })
    }
}
