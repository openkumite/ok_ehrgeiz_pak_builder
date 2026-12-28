//! The match at 60 ticks a second. The rules are this game's own: the disc's are not decoded.
use crate::roster::{FIGHTERS, Strike};
use glam::Vec2;
use kumite_sdk::button::*;

pub const HEALTH: i16 = 100;
const ROUND: u16 = 60 * 60;
const READY: u16 = 90;
/// Rounds to win.
pub const GOAL: u8 = 2;
/// Two bodies are never closer than this.
const BODY: f32 = 0.8;
/// How far a body is from its middle to where it can be hit.
const SKIN: f32 = 0.45;
const WIDTH: f32 = 0.5;
const JUMP: u16 = 41;
const HURT: u16 = 28;
/// Frames a fall and lying take, then getting up.
pub const DOWN: u16 = 70;
pub const RISE: u16 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    /// Toward the opponent, away, and to the fighter's left and right.
    Walk(Way),
    Guard,
    Jump,
    Strike(usize),
    Hurt {
        low: bool,
    },
    Down,
    Rise,
    Win,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Forward,
    Back,
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub struct Player {
    pub id: usize,
    pub pos: Vec2,
    /// Kept while a strike, a jump or a fall lasts.
    pub facing: Vec2,
    pub hp: i16,
    pub action: Action,
    pub frame: u16,
    /// What it did before, for the renderer to blend from.
    pub previous: (Action, u16),
    push: Vec2,
    drift: Vec2,
    landed: bool,
    queued: Option<(usize, u8)>,
    held: u16,
}

impl Player {
    fn new(id: usize, pos: Vec2, facing: Vec2) -> Self {
        Self {
            id,
            pos,
            facing,
            hp: HEALTH,
            action: Action::Idle,
            frame: 0,
            previous: (Action::Idle, 0),
            push: Vec2::ZERO,
            drift: Vec2::ZERO,
            landed: false,
            queued: None,
            held: 0,
        }
    }
    fn start(&mut self, action: Action) {
        self.previous = (self.action, self.frame);
        (self.action, self.frame, self.landed) = (action, 0, false);
    }
    fn keep(&mut self, action: Action) {
        if self.action != action {
            self.start(action);
        }
    }
    pub fn strike(&self) -> Option<&'static Strike> {
        if let Action::Strike(n) = self.action { Some(&FIGHTERS[self.id].strikes[n]) } else { None }
    }
    /// The clip's own hop carries the body; this only tells what passes below it.
    fn airborne(&self) -> bool {
        self.action == Action::Jump && (8..32).contains(&self.frame)
    }

    /// `right` is the screen's right, from the first fighter to the second. `side`: 1 for the first, -1 for the second.
    fn act(&mut self, pad: u16, right: Vec2, side: f32) {
        self.frame += 1;
        self.pos += self.push;
        self.push *= 0.85;
        let press = pad & !self.held;
        self.held = pad;
        self.queued = self.queued.and_then(|(s, n)| (n > 1).then(|| (s, n - 1)));
        if press & 1 != 0 {
            // Toward the opponent the high attack is the kick.
            let forward = if side > 0. { RIGHT } else { LEFT };
            self.queued = Some((usize::from(pad & forward != 0), 10));
        } else if press & 2 != 0 {
            self.queued = Some((2, 10));
        } else if press & 4 != 0 {
            self.queued = Some((3, 10));
        }
        match self.action {
            Action::Strike(n) => {
                let strike = &FIGHTERS[self.id].strikes[n];
                if self.frame <= strike.hit {
                    self.pos += self.facing * strike.travel / f32::from(strike.hit);
                }
                // A strike that landed can go straight into another one, once each.
                let chain = self.landed && self.frame > strike.hit + 6 && self.queued.is_some_and(|(q, _)| q > n);
                if self.frame < strike.hit + 24 && !chain {
                    return;
                }
            }
            Action::Jump if self.frame < JUMP => {
                if (6..32).contains(&self.frame) {
                    self.pos += self.drift;
                }
                return;
            }
            Action::Hurt { .. } if self.frame < HURT => return,
            Action::Down => {
                if self.frame >= DOWN && self.hp > 0 {
                    self.start(Action::Rise);
                }
                return;
            }
            Action::Rise if self.frame < RISE => return,
            Action::Win => return,
            _ => {}
        }
        self.facing = right * side;
        let axis = |plus, minus| f32::from(u8::from(pad & plus != 0)) - f32::from(u8::from(pad & minus != 0));
        // Up is away from the camera, which looks along the screen's right turned by a quarter.
        let go = right * axis(RIGHT, LEFT) - right.perp() * axis(UP, DOWN_KEY);
        if let Some((s, _)) = self.queued.take() {
            self.start(Action::Strike(s));
        } else if pad & 8 != 0 {
            self.keep(Action::Guard);
        } else if press & (SHOULDERS[0] | SHOULDERS[1] | TAG) != 0 {
            self.drift = go.normalize_or_zero() * 0.055;
            self.start(Action::Jump);
        } else if go == Vec2::ZERO {
            self.keep(Action::Idle);
        } else {
            let (ahead, across) = (go.dot(self.facing), go.dot(self.facing.perp()));
            let way = match (ahead.abs() >= across.abs(), ahead > 0., across > 0.) {
                (true, true, _) => Way::Forward,
                (true, false, _) => Way::Back,
                (false, _, true) => Way::Right,
                (false, _, false) => Way::Left,
            };
            self.keep(Action::Walk(way));
            self.pos += go.normalize() * if way == Way::Back { 0.032 } else { 0.041 };
        }
    }
}
const DOWN_KEY: u16 = kumite_sdk::button::DOWN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Fight,
    Over(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Hit,
    Heavy,
    Block,
    /// A round begins.
    Go,
    /// Someone won the match.
    End,
}

pub struct Fight {
    pub players: [Player; 2],
    pub wins: [u8; 2],
    pub phase: Phase,
    pub time: u16,
    /// Where the last hit was, and how long ago.
    pub spark: Option<(Vec2, bool, u8)>,
    pub ticks: u32,
    /// Least and greatest x and z.
    floor: [Vec2; 2],
    freeze: u8,
    cpu: Option<Cpu>,
}

impl Fight {
    pub fn new(ids: [usize; 2], floor: [Vec2; 2], cpu: bool) -> Self {
        let mut fight = Self {
            players: [Player::new(ids[0], Vec2::ZERO, Vec2::X), Player::new(ids[1], Vec2::ZERO, -Vec2::X)],
            wins: [0; 2],
            phase: Phase::Ready(READY),
            time: ROUND,
            spark: None,
            ticks: 0,
            floor,
            freeze: 0,
            cpu: cpu.then(Cpu::default),
        };
        fight.round();
        fight
    }
    fn round(&mut self) {
        let mid = (self.floor[0] + self.floor[1]) * 0.5;
        for (p, side) in self.players.iter_mut().zip([1., -1.]) {
            *p = Player::new(p.id, mid - Vec2::X * side * 1.3, Vec2::X * side);
        }
        (self.phase, self.time, self.spark, self.freeze) = (Phase::Ready(READY), ROUND, None, 0);
    }
    pub fn right(&self) -> Vec2 {
        (self.players[1].pos - self.players[0].pos).normalize_or(Vec2::X)
    }
    /// The match's winner.
    pub fn winner(&self) -> Option<usize> {
        self.wins.iter().position(|&w| w == GOAL)
    }

    pub fn tick(&mut self, mut pads: [u16; 2]) -> Option<Event> {
        self.ticks += 1;
        self.spark = self.spark.and_then(|(at, blocked, age)| (age < 14).then_some((at, blocked, age + 1)));
        if self.freeze > 0 {
            self.freeze -= 1;
            return None;
        }
        match self.phase {
            Phase::Ready(n) => {
                self.players.iter_mut().for_each(|p| p.frame += 1);
                self.phase = if n == 0 { Phase::Fight } else { Phase::Ready(n - 1) };
                return (n == 0).then_some(Event::Go);
            }
            Phase::Over(n) => {
                let right = self.right();
                for (p, side) in self.players.iter_mut().zip([1., -1.]) {
                    p.act(0, right, side);
                    if n == 60 && p.hp > 0 && self.wins.contains(&GOAL) {
                        p.start(Action::Win);
                    }
                }
                self.space();
                self.phase = Phase::Over(n.saturating_add(1));
                if n >= 170 && self.winner().is_none() {
                    self.round();
                }
                return None;
            }
            Phase::Fight => {}
        }
        if let Some(cpu) = &mut self.cpu {
            pads[1] = cpu.pad(&self.players);
        }
        let right = self.right();
        for ((p, pad), side) in self.players.iter_mut().zip(pads).zip([1., -1.]) {
            p.act(pad, right, side);
        }
        self.space();
        let event = self.contacts();
        self.time -= 1;
        let hp = self.players.map(|p| p.hp);
        if self.time == 0 || hp.iter().any(|&h| h <= 0) {
            self.phase = Phase::Over(0);
            // A draw counts for both, but never ends the match for both at once.
            for i in 0..2 {
                if hp[i] >= hp[1 - i] && (hp[0] != hp[1] || self.wins[i] + 1 < GOAL) {
                    self.wins[i] += 1;
                }
            }
            if self.winner().is_some() {
                return Some(Event::End);
            }
        }
        event
    }

    fn space(&mut self) {
        let right = self.right();
        let [a, b] = &mut self.players;
        let lying = |p: &Player| matches!(p.action, Action::Down | Action::Rise);
        let push = (BODY - a.pos.distance(b.pos)).max(0.) * 0.5;
        if !lying(a) && !lying(b) {
            a.pos -= right * push;
            b.pos += right * push;
        }
        for p in [a, b] {
            p.pos = p.pos.clamp(self.floor[0], self.floor[1]);
        }
    }

    /// Both strikes are judged on the same state, so that two can hit each other.
    fn contacts(&mut self) -> Option<Event> {
        let before = self.players;
        let mut event = None;
        for i in 0..2 {
            let (a, b) = (&before[i], &before[1 - i]);
            let (Some(strike), Action::Strike(n)) = (a.strike(), a.action) else { continue };
            let gap = b.pos - a.pos;
            let near =
                gap.length() <= strike.reach + SKIN && gap.dot(a.facing) > 0. && a.facing.perp_dot(gap).abs() < WIDTH;
            if a.landed
                || !(strike.hit..strike.hit + 4).contains(&a.frame)
                || !near
                || (n == 2 && b.airborne())
                || matches!(b.action, Action::Down | Action::Rise | Action::Win)
            {
                continue;
            }
            let special = n == 3;
            let blocked = b.action == Action::Guard;
            let damage = [7, 10, 8, 17][n];
            self.players[i].landed = true;
            let b = &mut self.players[1 - i];
            // A guard cannot be worn to a knockout.
            b.hp = if blocked { (b.hp - damage / 6).max(1) } else { (b.hp - damage).max(0) };
            b.push = a.facing * if special { 0.11 } else { 0.045 };
            if !blocked {
                let down = special || b.hp == 0 || b.airborne();
                b.start(if down { Action::Down } else { Action::Hurt { low: n == 2 } });
                b.queued = None;
            }
            self.freeze = if special { 7 } else { 4 };
            self.spark = Some((b.pos - a.facing * 0.3, blocked, 0));
            event = Some(match (blocked, special) {
                (true, _) => Event::Block,
                (_, true) => Event::Heavy,
                _ => Event::Hit,
            });
        }
        event
    }
}

/// Holds each choice for some ticks. Its own numbers, so that a match replays the same.
struct Cpu {
    seed: u32,
    wait: u8,
    pad: u16,
}
impl Default for Cpu {
    fn default() -> Self {
        Self { seed: 1998, wait: 0, pad: 0 }
    }
}
impl Cpu {
    fn pad(&mut self, players: &[Player; 2]) -> u16 {
        if self.wait > 0 {
            self.wait -= 1;
            return self.pad;
        }
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let r = (self.seed >> 16) % 100;
        let [you, me] = players;
        let gap = you.pos.distance(me.pos);
        let danger = you.strike().is_some_and(|s| you.frame < s.hit && gap < s.reach + s.travel + 1.);
        (self.pad, self.wait) = match () {
            _ if danger && r < 45 => (8, 20),
            _ if matches!(you.action, Action::Down | Action::Rise) => (if r < 50 { RIGHT } else { UP }, 12),
            _ if gap > 2.4 => (if r < 12 { LEFT | 4 } else { LEFT }, 8),
            _ if gap > 1.35 => ([LEFT, LEFT, UP, DOWN_KEY, LEFT | 1, 2, 4][r as usize % 7], 9),
            _ => ([1, 1, LEFT | 1, 2, 4, 8, RIGHT, 0][r as usize % 8], 11),
        };
        // Strikes are read at the press, so the next choice must find the button up.
        if self.pad & 7 != 0 {
            let pressed = self.pad;
            self.pad &= !7;
            return pressed;
        }
        self.pad
    }
}
