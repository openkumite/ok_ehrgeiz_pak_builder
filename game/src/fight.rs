//! The match at 60 ticks a second, on the moves the disc has. How a hit is dealt follows the original's numbers.
use crate::{
    kit::{Hit, Kit, Link, Move, Throw},
    roster::{self, Ground},
    show::{self, SHOWS, Show},
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use kumite_sdk::button::*;
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    sync::Arc,
};

mod guest;
pub use guest::{Guest, Look};

pub const HEALTH: i32 = 184;
pub const GAUGE: f32 = 100.;
/// What a special takes from the gauge, which fills up again only between rounds.
const COST: f32 = 15.;
pub const READY: u16 = 129;
/// Ticks from the last strike to the next round.
const PAUSE: u16 = 131;
/// Rounds to win.
pub const GOAL: u8 = 2;
/// Two bodies are never closer than this.
const BODY: f32 = 0.7;
/// How near a limb must come to the middle of a body.
const SKIN: f32 = 0.5;
/// How much farther a weapon reaches than the hand.
const BLADE: f32 = 0.9;
const GRASP: f32 = 1.4;
/// Metres a tick, twice.
const GRAVITY: f32 = 0.0106;
/// Metres a tick of a leap while the stick is held.
const LEAP: f32 = 0.0768;
/// Metres a tick behind the guard: those clips step on the spot.
const CREEP: f32 = 0.068;
/// Metres a tick of the strides that repeat, which are on the spot too.
const PACE: f32 = 0.102;
/// Radians a tick: a runner's turn to the stick, and a strike's to its target.
const STEER: f32 = 0.123;
const AIM: f32 = 0.098;
/// And that of a head.
const NECK: f32 = 0.08;
/// From here on a fighter takes the stance and creeps instead of standing easy.
const CLOSE: f32 = 3.1;
/// Ticks for the second button of two. The strike of the first has begun by then.
const CHORD: u8 = 4;
/// Ticks until a held special is full.
pub const FULL: u16 = 90;
/// Damage in percent of a combo's first, second, ... hit.
const COMBO: [i32; 5] = [100, 85, 70, 50, 50];
const WEIGHT: [f32; 18] = [60., 65., 80., 60., 99., 280., 70., 70., 45., 43., 65., 46., 100., 80., 80., 80., 80., 80.];

/// The buttons of [`Player::pressed`]; jumping is 16.
const HIGH: u16 = 1;
const LOW: u16 = 2;
const SPECIAL: u16 = 4;
const GUARD: u16 = 8;
const HOP: u16 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Versus,
    Teams,
    Free,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Free,
    /// Any move of its own: a strike, a roll, a turn on the spot.
    Act,
    /// The first strides, the ones that repeat, and the last ones.
    Run,
    Hop,
    Hurt,
    Block,
    Down,
    Rise,
    /// Throwing that fighter, or being thrown by it.
    Throw(usize),
    Held(usize),
    Win,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Someone was hit, or guarded.
    Hit,
    Block,
    /// One of the disc's sounds.
    Sound(u16),
    /// A round begins.
    Go,
    /// Someone won the match.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Fight,
    Over(u16),
}

#[derive(Clone)]
pub struct Player {
    pub id: usize,
    pub kit: Arc<Kit>,
    /// The thrower and its moves, whose motions a thrown fighter follows.
    pub lent: Option<(usize, Arc<Kit>)>,
    pub team: usize,
    pub pos: Vec2,
    /// Of the clips without the floor.
    pub height: f32,
    pub facing: Vec2,
    pub hp: i32,
    pub gauge: f32,
    pub state: State,
    pub motion: u16,
    pub frame: u16,
    /// Ticks since the motion began: its frames can repeat.
    pub age: u16,
    /// The motion before, for the renderer to blend from.
    pub previous: (u16, u16),
    /// Hits taken in a row.
    pub combo: usize,
    /// Has the weapon in hand, from one motion to the next.
    pub armed: bool,
    /// How far the head has turned to the left and up to watch the opponent, in radians.
    pub look: Vec2,
    target: usize,
    push: Vec2,
    /// Ticks to stay lying.
    stun: u16,
    charge: u16,
    /// Bits of the fighters this move has hit, and whether one of them was open.
    struck: u8,
    landed: bool,
    drift: Vec2,
    /// Metres a tick upward, off the floor.
    rise: Option<f32>,
    /// What a fall does once it ends.
    bruise: i32,
    /// The strike after a turn on the spot.
    after: Option<usize>,
    /// The buttons that began the current strike.
    chord: u16,
    held: u16,
    stick: Vec2,
    /// Where the stick points: eighths of a turn from ahead over the left, and for how long.
    way: Option<usize>,
    /// The last three quarters the stick was in, newest first, with their ages.
    trail: [(usize, u8); 3],
    /// Buttons of the next command, and their age.
    wish: (u16, u8),
    /// Buttons pressed and let go, and quarters entered, since the move began.
    pressed: u16,
    released: u16,
    tapped: u8,
}

/// The buttons of a pad. Guard and special together jump too: an online pad has no button left for it.
fn buttons(pad: u16) -> u16 {
    let hop = pad & (SHOULDERS[0] | SHOULDERS[1] | TAG) != 0 || pad & (GUARD | SPECIAL) == GUARD | SPECIAL;
    if hop { pad & !(GUARD | SPECIAL) & 15 | HOP } else { pad & 15 }
}

impl Player {
    /// Ticks a special has been held.
    pub fn charging(&self) -> u16 {
        if self.plays(&[roster::CHARGE]) { self.charge } else { 0 }
    }
    fn new(id: usize, kit: Arc<Kit>, team: usize) -> Self {
        let motion = kit.actions[roster::IDLE];
        Self {
            id,
            kit,
            lent: None,
            team,
            pos: Vec2::ZERO,
            height: 0.,
            facing: Vec2::X,
            hp: HEALTH,
            gauge: GAUGE,
            state: State::Free,
            motion,
            frame: 0,
            age: 0,
            previous: (motion, 0),
            combo: 0,
            armed: false,
            look: Vec2::ZERO,
            target: 0,
            push: Vec2::ZERO,
            stun: 0,
            charge: 0,
            struck: 0,
            landed: false,
            drift: Vec2::ZERO,
            rise: None,
            bruise: 0,
            after: None,
            chord: 0,
            held: 0,
            stick: Vec2::ZERO,
            way: None,
            trail: [(0, 255); 3],
            wish: (0, 0),
            pressed: 0,
            released: 0,
            tapped: 0,
        }
    }
    pub fn current(&self) -> &Move {
        &self.lent.as_ref().map_or(&self.kit, |l| &l.1).moves[&self.motion]
    }
    fn body(&self) -> [f32; 2] {
        let [_, _, low, high] = self.current().at(self.frame);
        // A beast on its four feet is a standing target, not a ducking one.
        let high = if self.beast() { high * 2. } else { high };
        [low + self.height, high + self.height]
    }
    /// Stands on four feet.
    pub fn beast(&self) -> bool {
        let stance = &self.kit.moves[&self.kit.actions[roster::IDLE]];
        stance.at(0)[3] < 1.2
    }
    /// How much longer than a human's the body is, from its middle.
    fn girth(&self) -> f32 {
        if self.beast() { 0.35 } else { 0. }
    }
    pub fn lying(&self) -> bool {
        matches!(self.state, State::Down | State::Rise)
    }
    fn busy(&self) -> bool {
        matches!(self.state, State::Throw(_) | State::Held(_))
    }
    /// Can be struck.
    fn open(&self) -> bool {
        self.hp > 0 && !self.lying() && !self.busy() && self.state != State::Win
    }
    fn start(&mut self, state: State, motion: u16) {
        self.previous = (self.motion, self.frame);
        // A clip that turns the body leaves the fighter turned. Its last pose would be the wrong way round now.
        let (turn, half) = (self.current().turn, self.current().frames / 2);
        if turn != 0. && (self.state == State::Run || self.frame >= half) {
            self.facing = self.facing.rotate(Vec2::from_angle(-turn)).normalize_or(self.facing);
            self.previous = (motion, 0);
        }
        (self.state, self.motion, self.frame, self.age) = (state, motion, 0, 0);
        (self.lent, self.struck, self.landed, self.charge, self.after) = (None, 0, false, 0, None);
        (self.pressed, self.released, self.tapped) = (0, 0, 0);
        // Whoever is hit or done puts the weapon away at once.
        self.armed &= matches!(state, State::Act | State::Hop | State::Throw(_));
        if !matches!(state, State::Hop) {
            (self.height, self.rise) = (0., None);
        }
    }
    fn action(&mut self, state: State, action: usize) {
        let motion = self.kit.action(action).unwrap_or(self.kit.actions[roster::IDLE]);
        self.start(state, motion);
    }
    fn plays(&self, actions: &[usize]) -> bool {
        self.lent.is_none() && actions.iter().any(|&a| self.kit.action(a) == Some(self.motion))
    }
    fn free(&mut self) {
        self.combo = 0;
        self.action(State::Free, roster::IDLE);
    }
    /// Down on its knees behind its guard, where high strikes pass over.
    fn ducks(&self) -> bool {
        self.state == State::Free && self.plays(&roster::GUARD[..2])
    }
    /// How far to the left the opponent is, in radians.
    fn off(&self, foe: Vec2) -> f32 {
        let to = foe - self.pos;
        (-to.dot(self.facing.perp())).atan2(to.dot(self.facing))
    }
    /// Watches an opponent, up to one beside it.
    fn watch(&mut self, foe: Option<(Vec2, f32)>) {
        let free = matches!(self.state, State::Free | State::Run) && !self.ducks();
        let to = foe.filter(|_| free).map(|(at, height)| {
            let up = (height - self.height).atan2(at.distance(self.pos).max(0.5));
            Vec2::new(self.off(at), up)
        });
        let to = to.filter(|to| to.x.abs() < FRAC_PI_2 + 0.1).unwrap_or_default();
        self.look += (to - self.look).clamp(Vec2::splat(-NECK), Vec2::splat(NECK));
    }
    fn aim(&mut self, foe: Vec2, by: f32) {
        let to = (foe - self.pos).normalize_or(self.facing);
        self.facing = self.facing.rotate_towards(to, by).normalize_or(to);
    }
    /// The turn on the spot that brings an opponent nearest to ahead, if any does.
    fn turn(&self, foe: Vec2, turns: std::ops::Range<usize>) -> Option<usize> {
        let off = self.off(foe);
        let rest = |a: &usize| {
            let turn = self.kit.action(*a).map_or(0., |m| self.kit.moves[&m].turn);
            let rest = (off - turn).rem_euclid(TAU);
            rest.min(TAU - rest)
        };
        turns.min_by(|a, b| rest(a).total_cmp(&rest(b))).filter(|a| rest(a) + 0.2 < off.abs())
    }

    /// Reads the pad. `right` is the screen's right on the floor.
    fn listen(&mut self, pad: u16, right: Vec2) {
        let now = buttons(pad);
        let (press, gone) = (now & !self.held, self.held & !now);
        self.held = now;
        self.pressed |= press;
        self.released |= gone;
        self.wish.1 = self.wish.1.saturating_add(1);
        if self.wish.1 > 14 {
            self.wish = (0, 0);
        }
        let attack = press & (HIGH | LOW | SPECIAL | HOP);
        if attack != 0 {
            // Two buttons are rarely pressed in the same tick: the second turns the strike of the first into theirs.
            let fresh = self.state == State::Act && self.age <= CHORD.into();
            let first = if fresh { self.chord } else { self.wish.0 };
            self.wish = (first | attack, 0);
        }
        let axis = |plus, minus| f32::from(u8::from(pad & plus != 0)) - f32::from(u8::from(pad & minus != 0));
        // Up is away from the camera, which looks along the screen's right turned by a quarter.
        let stick = right * axis(RIGHT, LEFT) - right.perp() * axis(UP, DOWN);
        self.stick = stick.normalize_or_zero();
        let before = self.way;
        self.way = (stick != Vec2::ZERO).then(|| {
            let turn = (-stick.dot(self.facing.perp())).atan2(stick.dot(self.facing));
            (turn / TAU * 8. + 8.).round() as usize % 8
        });
        self.trail.iter_mut().for_each(|t| t.1 = t.1.saturating_add(1));
        if let Some(w) = self.way {
            let quarter = w.div_ceil(2) % 4;
            if before.is_none_or(|b| b.div_ceil(2) % 4 != quarter) {
                self.tapped |= 1 << quarter;
                if self.trail[0].0 != quarter {
                    self.trail = [(quarter, 0), self.trail[0], self.trail[1]];
                }
            }
        }
    }
    /// The stick went through these quarters, the last of them just now.
    fn swept(&self, quarters: &[usize]) -> bool {
        quarters.iter().rev().zip(&self.trail).all(|(&q, t)| t.0 == q && t.1 < 24)
    }

    fn advance(&mut self) {
        let kit = Arc::clone(self.lent.as_ref().map_or(&self.kit, |l| &l.1));
        let m = &kit.moves[&self.motion];
        self.age = self.age.saturating_add(1);
        self.pos += self.push;
        self.push *= 0.92;
        let from = m.at(self.frame);
        self.frame += 1;
        if let Some([up, top, _]) = m.jump
            && self.state == State::Hop
            && self.height == 0.
            && self.frame == up
        {
            self.rise = Some(GRAVITY * f32::from(top - up));
        }
        if let Some(rise) = self.rise {
            self.drift = if self.stick == Vec2::ZERO { self.drift * 0.9 } else { self.stick * LEAP };
            if self.state == State::Hop {
                self.pos += self.drift;
            }
            self.height += rise;
            self.rise = Some(rise - GRAVITY);
            if self.height <= 0. {
                (self.height, self.rise) = (0., None);
            }
        }
        let to = m.at(self.frame);
        // The clips look along -Z: their right is the facing turned by a quarter.
        self.pos += self.facing * (to[1] - from[1]) + self.facing.perp() * (to[0] - from[0]);
    }

    /// Whether the command of a link is given.
    fn commands(&self, link: &Link) -> bool {
        let near = |quarter: usize| {
            self.way.is_some_and(|w| [(quarter * 2 + 7) % 8, quarter * 2, quarter * 2 + 1].contains(&w))
        };
        let pressed = |b: u16| self.pressed & b == b;
        let held = |b: u16| self.held & b != 0;
        // The slots count toward, right, away, left; quarters toward, left, away, right.
        let quarter = |slot: u16, first: u16| [0, 3, 2, 1][usize::from(slot - first)];
        let button = |slot: u16, first: u16| [HIGH, SPECIAL, LOW][usize::from(slot - first)];
        match u16::from(link.slot) {
            s @ 0..=2 => pressed(button(s, 0)) && !held(GUARD),
            0x1a => true,
            s @ 0x1b..=0x1e => self.tapped & 1 << quarter(s, 0x1b) != 0,
            0x37 => pressed(GUARD),
            s @ 0x38..=0x3a => pressed(button(s, 0x38)) && held(GUARD),
            s @ 0x3d..=0x3f => self.released & button(s, 0x3d) != 0,
            s @ 0x46..=0x48 => held(button(s, 0x46)),
            s @ 0x50..=0x53 => near(quarter(s, 0x50)),
            0x54 => !held(GUARD),
            s @ 0x55..=0x57 => !held(button(s, 0x55)),
            s @ 0x58..=0x5b => !near(quarter(s, 0x58)),
            0x6e => held(GUARD),
            0x9a => pressed(HIGH | LOW),
            s @ 0x9c..=0x9f => near(quarter(s, 0x9c)) && !held(GUARD),
            s @ 0xa0..=0xa2 => pressed([HIGH, LOW, SPECIAL][usize::from(s - 0xa0)]),
            s @ 0xa3..=0xa5 => pressed([HIGH, LOW, SPECIAL][usize::from(s - 0xa3)]),
            s @ 0xa6..=0xa9 => near(quarter(s, 0xa6)) && held(GUARD),
            roster::STOP => self.stick == Vec2::ZERO,
            _ => false,
        }
    }
    /// The move that follows the current one now.
    fn follow(&self, m: &Move) -> Option<u16> {
        let now = |l: &&Link| (l.from..=l.until.max(l.from)).contains(&self.frame);
        let strikes = |id: u16| self.kit.moves.get(&id).is_some_and(|m| m.hit.is_some());
        // A strike goes into the next one by itself only when it met somebody.
        let earned = |l: &&Link| l.slot != 0x1a || m.hit.is_none() || self.landed || !strikes(l.to);
        m.links.iter().filter(now).filter(earned).find(|l| self.commands(l)).map(|l| l.to)
    }

    /// The action of the buttons pressed, if any.
    fn command(&mut self) -> Option<usize> {
        let wish = std::mem::take(&mut self.wish).0;
        self.chord = wish & 7;
        let has = |b| wish & b == b;
        let guard = self.held & GUARD != 0;
        let action = match () {
            _ if wish == 0 => return None,
            _ if wish & HOP != 0 => roster::JUMP,
            _ if has(HIGH | LOW | SPECIAL) => 0xfc,
            _ if has(SPECIAL | HIGH) => 0xe7,
            _ if has(SPECIAL | LOW) => 0xe8,
            _ if has(HIGH | LOW) && guard => roster::GRAB,
            _ if has(HIGH | LOW) => 0xe6,
            // Without power left it is only a gesture.
            _ if has(SPECIAL) && self.gauge < COST => 0x15f,
            _ if has(SPECIAL) => roster::CHARGE,
            _ if self.ducks() && self.age > 6 => 0xf7 + usize::from(has(LOW)),
            _ if guard => 0xe3 + 2 * usize::from(has(LOW)),
            _ if self.swept(&[2, 1, 0]) || self.swept(&[2, 3, 0]) => 0x122 + 2 * usize::from(has(LOW)),
            _ if self.swept(&[1, 0]) || self.swept(&[3, 0]) => 0x12e + 2 * usize::from(has(LOW)),
            _ if self.state == State::Run => 0x118 + 2 * usize::from(has(LOW)),
            _ => 0xe2 + 2 * usize::from(has(LOW)),
        };
        if action == roster::CHARGE {
            self.gauge -= COST;
        }
        Some(if self.kit.action(action).is_some() { action } else { 0xe2 })
    }
    /// Starts a strike or a jump, after a turn towards an opponent behind.
    fn strike(&mut self, action: usize, foe: Option<Vec2>) {
        if action == roster::JUMP {
            self.drift = Vec2::ZERO;
            return self.action(State::Hop, action);
        }
        match foe.and_then(|foe| self.turn(foe, roster::TURN)) {
            Some(turn) => {
                self.action(State::Act, turn);
                self.after = Some(action);
            }
            None => self.action(State::Act, action),
        }
    }

    /// One tick on its own. `foe` is where it looks, if anyone is left.
    fn act(&mut self, pad: u16, right: Vec2, foe: Option<Vec2>) -> Option<i32> {
        self.listen(pad, right);
        self.advance();
        let kit = Arc::clone(self.lent.as_ref().map_or(&self.kit, |l| &l.1));
        let m = &kit.moves[&self.motion];
        let over = self.frame >= m.frames;
        match self.state {
            State::Act => {
                if self.age <= CHORD.into() && self.wish.0.count_ones() > 1 && self.wish.1 == 0 {
                    if self.plays(&[roster::CHARGE]) {
                        self.gauge += COST;
                    }
                    if let Some(action) = self.command() {
                        self.strike(action, foe);
                    }
                    return None;
                }
                if let Some(foe) = foe.filter(|_| self.frame < m.span[0].max(8) && m.turn == 0.) {
                    self.aim(foe, AIM);
                }
                if let Some(to) = self.follow(m).filter(|to| kit.moves.contains_key(to)) {
                    self.start(State::Act, to);
                    return None;
                }
                if let (Some([a, b]), true) = (m.charge, self.plays(&[roster::CHARGE])) {
                    self.charge += 1;
                    let next = match () {
                        _ if self.charge > FULL => Some(roster::CHARGE + 2),
                        _ if self.frame >= a && self.held & SPECIAL == 0 => Some(roster::CHARGE + 1),
                        _ => None,
                    };
                    // Swordsmen have nothing to let go: they stand ready with the blade.
                    let has = |n: &usize| self.kit.action(*n).is_some();
                    if let Some(next) = next.filter(has).or(next.map(|_| roster::CHARGE + 1).filter(has)) {
                        let charge = self.charge;
                        self.action(State::Act, next);
                        self.charge = charge;
                        return None;
                    }
                    if self.frame >= b && next.is_none() {
                        // Often its last frame, which must not end it.
                        self.frame = a;
                        return None;
                    }
                }
                // A special without a strike of its own lets something fly.
                let special = self.plays(&[roster::CHARGE + 1, roster::CHARGE + 2]);
                if special
                    && m.hit.is_none()
                    && m.span[1] > 0
                    && self.frame == m.span[1].max(roster::FIGHTERS[self.id].shot.0)
                {
                    return Some(20 + i32::from(self.charge.saturating_sub(20)) * 2 / 3);
                }
                // Its last frames can be cut short, but only by doing something.
                let asks =
                    self.after.is_some() || self.wish.0 != 0 || self.stick != Vec2::ZERO || self.held & GUARD != 0;
                if !over && !(self.frame >= m.end() && (asks || m.low)) {
                    return None;
                }
                if let Some(action) = self.after.take() {
                    self.action(State::Act, action);
                    return None;
                }
                if m.next != self.motion && kit.moves.contains_key(&m.next) {
                    self.start(State::Act, m.next);
                    return None;
                }
                if m.low {
                    self.action(State::Free, roster::GUARD[2]);
                }
            }
            State::Hop => {
                let leaps = self.plays(&[roster::JUMP]) && self.frame == 8 && self.stick != Vec2::ZERO;
                if leaps && self.kit.action(roster::JUMP + 1).is_some() {
                    self.action(State::Hop, roster::JUMP + 1);
                    self.drift = self.stick * LEAP;
                    return None;
                }
                if self.rise.is_some() {
                    if let Some(foe) = foe {
                        self.aim(foe, AIM);
                    }
                    let strikes = self.plays(&[roster::AIR, roster::AIR + 1]);
                    if self.wish.0 & HIGH != 0 && !strikes && self.kit.action(roster::AIR).is_some() {
                        self.wish = (0, 0);
                        self.action(State::Hop, roster::AIR + usize::from(self.drift.length() > 0.02));
                    }
                    // The last pose of a short clip waits for the floor.
                    self.frame = self.frame.min(m.frames - 1);
                    // A strike asked for up here follows the landing.
                    self.wish.1 = self.wish.1.min(8);
                    return None;
                }
                // Whoever lands is free at once for a strike, but not for a run.
                let down = m.jump.is_some_and(|j| j[2] > 0 && self.frame > j[2]);
                if !over && !(down && self.wish.0 != 0) {
                    return None;
                }
            }
            State::Hurt if m.falls => {
                if over {
                    self.hp = (self.hp - self.bruise).max(0);
                    if m.at(u16::MAX)[3] < 0.7 {
                        (self.state, self.frame) = (State::Down, m.frames);
                    } else {
                        self.action(State::Down, 0x3a);
                    }
                    self.stun = 45;
                }
                return None;
            }
            State::Hurt | State::Block if !over => return None,
            State::Hurt | State::Block if m.low => self.action(State::Free, roster::GUARD[2]),
            State::Down => {
                self.frame = self.frame.min(m.frames);
                self.stun = self.stun.saturating_sub(1);
                // A button gets up earlier, a direction with a roll.
                if self.hp > 0 && (self.stun == 0 || self.stun < 33 && self.wish.0 != 0) {
                    let roll = match self.way.map(|w| w.div_ceil(2) % 4) {
                        Some(0) => 3,
                        Some(2) => 5,
                        Some(_) => 6,
                        None => 0,
                    };
                    self.wish = (0, 0);
                    self.combo = 0;
                    self.action(State::Rise, roster::RISE + roll);
                }
                return None;
            }
            State::Rise | State::Throw(_) if self.frame < m.end() => return None,
            State::Held(_) if !over => return None,
            State::Held(_) if m.falls() || self.hp <= 0 => {
                (self.state, self.frame, self.stun) = (State::Down, m.frames, 45);
                return None;
            }
            State::Win => {
                self.frame = self.frame.min(600);
                return None;
            }
            _ => {}
        }
        if !matches!(self.state, State::Free | State::Run) {
            self.free();
        }
        if let Some(action) = self.command() {
            self.strike(action, foe);
            return None;
        }
        self.walk(foe, over);
        None
    }

    /// Before a round: only the stance goes on.
    fn walk_in(&mut self) {
        self.frame = (self.frame + 1) % self.current().frames.max(1);
        self.age = self.age.saturating_add(1);
    }

    /// Standing, ducking, creeping and running.
    fn walk(&mut self, foe: Option<Vec2>, over: bool) {
        let kit = Arc::clone(&self.kit);
        let m = &kit.moves[&self.motion];
        let [down, held, up] = roster::GUARD;
        let guard = self.held & GUARD != 0;
        if guard {
            let creeps = |p: &Self, first: usize| (0..8).any(|w| p.plays(&[first + w]));
            if let Some(w) = self.way {
                if let Some(foe) = foe {
                    self.aim(foe, AIM);
                }
                self.pos += self.stick * CREEP;
                let again = creeps(self, roster::CREEP + 8) || creeps(self, roster::CREEP) && over;
                let first = roster::CREEP + if again { 8 } else { 0 };
                let first = if kit.action(first + w).is_some() { first } else { roster::CREEP };
                let step = if creeps(self, roster::CREEP) || again { self.frame } else { 0 };
                if !self.plays(&[first + w]) && kit.action(first + w).is_some() {
                    self.action(State::Free, first + w);
                    self.frame = if over { 0 } else { step.min(self.current().frames - 1) };
                } else if over {
                    self.frame = 0;
                }
            } else if self.ducks() {
                if over {
                    self.action(State::Free, held);
                }
            } else if roster::GUARD_TURN.clone().any(|a| self.plays(&[a])) && self.frame < 12.min(m.frames) {
            } else if let Some(turn) = foe.and_then(|foe| self.turn(foe, roster::GUARD_TURN)) {
                self.action(State::Free, turn);
            } else {
                self.action(State::Free, down);
            }
            return;
        }
        if self.ducks() {
            return self.action(State::Free, up);
        }
        if self.state == State::Run {
            let first = m.links.iter().find(|l| u16::from(l.slot) == roster::STOP);
            if let Some(stop) = first.filter(|l| self.frame >= l.from && self.stick == Vec2::ZERO) {
                return self.start(State::Run, stop.to);
            }
            let strides = [roster::STRIDE, roster::STRIDE + 1];
            let strides_now = self.plays(&strides);
            // A beast has one clip for the first strides of all eight ways, so it has to steer from the start.
            let steers = strides_now || kit.action(roster::RUN) == kit.action(roster::RUN + 4);
            if strides_now {
                self.pos += self.facing * PACE;
            }
            if steers && self.stick != Vec2::ZERO {
                self.facing = self.facing.rotate_towards(self.stick, STEER).normalize_or(self.stick);
            }
            // Its gallop has no last stride, and is too long to finish.
            let halts = strides_now && self.stick == Vec2::ZERO && !kit.moves.contains_key(&m.next);
            if !over && !halts {
                return;
            }
            if (first.is_some() || steers) && self.stick != Vec2::ZERO {
                let next = usize::from(self.plays(&strides[..1]));
                return self.action(State::Run, strides[next]);
            }
            if strides_now && kit.moves.contains_key(&m.next) {
                return self.start(State::Run, m.next);
            }
            self.free();
        }
        if let Some(w) = self.way.filter(|w| kit.action(roster::RUN + w).is_some()) {
            return self.action(State::Run, roster::RUN + w);
        }
        let stands = [roster::STANCE, roster::IDLE];
        if self.plays(&[up]) && !over {
            return;
        }
        if self.plays(&stands) {
            if !over && self.frame > 0 {
                return;
            }
            self.frame = 0;
        }
        let near = foe.is_some_and(|foe| foe.distance(self.pos) < CLOSE && self.off(foe).abs() < 0.9);
        let stand = stands[usize::from(!near)];
        if !self.plays(&[stand]) {
            self.action(State::Free, stand);
        }
    }
}

#[derive(Clone)]
pub struct Shot {
    pub owner: usize,
    pub pos: Vec2,
    pub way: Vec2,
    pub power: i32,
    pub age: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trace {
    Hit,
    Guard,
    /// A foot, and a whole body that meets the floor.
    Dust,
    Thump,
}
/// Something that flares up and goes, for the picture. `power`: the damage.
#[derive(Clone, Copy)]
pub struct Spark {
    pub at: Vec3,
    pub trace: Trace,
    pub power: i32,
    pub age: u8,
}

/// What the options of a match decide.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Rounds to win.
    pub goal: u8,
    /// Of a round; 0: without end.
    pub seconds: u16,
    /// What each fighter begins a round with.
    pub hp: [i32; 4],
}
impl Default for Rules {
    fn default() -> Self {
        Self { goal: GOAL, seconds: 60, hp: [HEALTH; 4] }
    }
}

#[derive(Clone)]
pub struct Fight {
    pub rules: Rules,
    pub mode: Mode,
    pub players: Vec<Player>,
    /// By team.
    pub wins: Vec<u8>,
    pub phase: Phase,
    pub time: u16,
    pub sparks: Vec<Spark>,
    pub shots: Vec<Shot>,
    pub ticks: u32,
    /// The screen's right on the floor.
    pub right: Vec2,
    ground: Ground,
    /// The arena whose way out the winner of an arcade match takes.
    pub show: Option<usize>,
    cpus: Vec<Option<Cpu>>,
}

impl Ground {
    pub fn middle(&self) -> Vec2 {
        let [x0, z0, x1, z1] = self.floor;
        Vec2::new(x0 + x1, z0 + z1) * 0.5
    }
    /// The screen's right.
    pub fn right(&self) -> Vec2 {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        Vec2::new(-cos, sin)
    }
    /// The nearest place one can stand at, so that a fighter slides along a wall.
    // shortcut: one level, so nobody falls to the lower parts; heights here, if ledges matter.
    pub fn hold(&self, at: Vec2) -> Vec2 {
        let [x0, z0, x1, z1] = self.floor;
        let mut p = at.clamp(Vec2::new(x0, z0), Vec2::new(x1, z1));
        for (i, cut) in self.cuts.into_iter().enumerate() {
            let (x, z) = ([x0, x1][i % 2], [z0, z1][i / 2]);
            let out = Vec2::new([-1., 1.][i % 2], [-1., 1.][i / 2]);
            p -= out * (cut - (Vec2::new(x, z) - p).dot(out)).max(0.) * 0.5;
        }
        for &[x0, z0, x1, z1] in self.blocks {
            let ways = [Vec2::X * (x0 - p.x), Vec2::X * (x1 - p.x), Vec2::Y * (z0 - p.y), Vec2::Y * (z1 - p.y)];
            if p.x > x0 && p.x < x1 && p.y > z0 && p.y < z1 {
                p += ways.into_iter().min_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or_default();
            }
        }
        p
    }
}

impl Fight {
    /// `seed`: another one lets the computer fight differently. `skill`: per fighter, how well the computer plays it, 0 to 10; none for a person.
    pub fn new(mode: Mode, fighters: &[(usize, Arc<Kit>)], skill: &[Option<u32>], ground: Ground, seed: u32) -> Self {
        let team = |i: usize| if mode == Mode::Teams { i / 2 } else { i };
        let players = fighters.iter().enumerate();
        let players: Vec<_> = players.map(|(i, (id, kit))| Player::new(*id, Arc::clone(kit), team(i))).collect();
        let cpus = (0..players.len())
            .map(|i| skill.get(i).copied().flatten().map(|skill| Cpu::new(seed.wrapping_add(7919 * i as u32), skill)));
        let mut fight = Self {
            rules: Rules::default(),
            mode,
            wins: vec![0; players.last().map_or(0, |p| p.team + 1)],
            cpus: cpus.collect(),
            players,
            phase: Phase::Ready(READY),
            time: 0,
            sparks: vec![],
            shots: vec![],
            ticks: 0,
            right: ground.right(),
            ground,
            show: None,
        };
        fight.round();
        fight
    }
    pub fn ruled(mut self, rules: Rules) -> Self {
        self.rules = rules;
        self.round();
        self
    }
    fn round(&mut self) {
        let (mid, right) = (Vec2::from(self.ground.start), self.right);
        let count = self.players.len();
        for (i, p) in self.players.iter_mut().enumerate() {
            let place = match self.mode {
                Mode::Versus => Vec2::X * [-1.1, 1.1][i % 2],
                Mode::Teams => Vec2::new([-1.5, 1.5][i / 2 % 2], [0.7, -0.7][i % 2]),
                Mode::Free => Vec2::from_angle(TAU * (0.5 + i as f32 / count as f32) + 0.4) * 1.7,
            };
            let place = right * place.x + right.perp() * place.y;
            *p = Player::new(p.id, Arc::clone(&p.kit), p.team);
            (p.pos, p.facing) = (mid + place, -place.normalize_or(Vec2::X));
            p.hp = self.rules.hp[i % 4];
        }
        self.confine();
        self.shots.clear();
        self.sparks.clear();
        self.phase = Phase::Ready(READY);
        // Four fighters need longer.
        let seconds = self.rules.seconds * if self.mode == Mode::Versus { 60 } else { 90 };
        self.time = seconds;
    }
    /// The team that won the match.
    pub fn winner(&self) -> Option<usize> {
        self.wins.iter().position(|&w| w >= self.rules.goal)
    }
    /// The same on all computers of an online match, or it has gone apart.
    pub fn hash(&self) -> u32 {
        self.players.iter().fold(self.ticks, |h, p| {
            let state = [p.pos.x.to_bits(), p.pos.y.to_bits(), p.hp as u32, u32::from(p.motion), u32::from(p.frame)];
            state.into_iter().fold(h, |h, v| (h ^ v).wrapping_mul(0x0100_0193))
        })
    }
    /// Keeps the opponent at hand unless another one is clearly nearer.
    fn target(&self, i: usize) -> Option<usize> {
        let p = &self.players[i];
        let far = |j: &usize| {
            let own = if *j == p.target { 0.7 } else { 0. };
            self.players[*j].pos.distance(p.pos) - own
        };
        let foes = (0..self.players.len()).filter(|&j| self.players[j].team != p.team && self.players[j].hp > 0);
        foes.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    pub fn tick(&mut self, pads: &[u16]) -> Vec<Event> {
        self.ticks += 1;
        self.sparks.retain_mut(|s| {
            s.age += 1;
            s.age < 24
        });
        let mut events = vec![];
        if let Phase::Ready(n) = self.phase {
            if n == READY {
                events.push(Event::Sound(roster::ANNOUNCE));
            }
            for p in &mut self.players {
                p.walk_in();
            }
            self.phase = if n == 0 { Phase::Fight } else { Phase::Ready(n - 1) };
            if n == 0 {
                events.extend([Event::Go, Event::Sound(roster::BELL)]);
            }
            return events;
        }
        if let Some((show, tick)) = self.showing() {
            self.phase = Phase::Over(show::WAIT + tick + 1);
            self.leave(show, tick, &mut events);
            return events;
        }
        let fighting = self.phase == Phase::Fight;
        for i in 0..self.players.len() {
            let target = self.target(i);
            let mut pad = pads.get(i).copied().unwrap_or_default();
            if let (Some(cpu), Some(j)) = (&mut self.cpus[i], target) {
                pad = cpu.pad(&self.players[i], &self.players[j], self.right);
            }
            let at = target.map(|j| self.players[j].pos);
            let p = &mut self.players[i];
            if let Some(j) = target {
                p.target = j;
            }
            if let Some(power) = p.act(if fighting { pad } else { 0 }, self.right, at) {
                self.shots.push(Shot { owner: i, pos: p.pos + p.facing * 0.7, way: p.facing, power, age: 0 });
            }
            self.follow_up(i, &mut events);
        }
        for i in 0..self.players.len() {
            let foe = self.target(i).map(|j| (self.players[j].pos, self.players[j].height));
            self.players[i].watch(foe);
        }
        self.throws(&mut events);
        self.space();
        if fighting {
            self.contacts(&mut events);
            self.fly(&mut events);
            // A throw takes its victim along, even out of a corner.
            self.confine();
            self.time = self.time.saturating_sub(1);
            self.judge(&mut events);
        } else if let Phase::Over(n) = self.phase {
            self.phase = Phase::Over(n.saturating_add(1));
            if n >= 60
                && let Some(w) = self.winner()
            {
                let poses = self.show.is_none();
                for p in self.players.iter_mut().filter(|p| poses && p.team == w && p.hp > 0 && p.state == State::Free)
                {
                    p.action(State::Win, roster::IDLE);
                }
            } else if n >= PAUSE {
                self.round();
            }
        }
        events
    }

    /// How the person's victory in the arcade is shown now, and for how long.
    pub fn showing(&self) -> Option<(&'static Show, u16)> {
        let Phase::Over(n) = self.phase else { return None };
        let show = &SHOWS[self.show.filter(|_| self.winner() == Some(0))?];
        Some((show, n.checked_sub(show::WAIT)?))
    }
    /// The winner poses and leaves.
    fn leave(&mut self, show: &Show, tick: u16, events: &mut Vec<Event>) {
        self.sparks.retain(|_| tick > 0);
        let Some(at) = show.place(tick) else { return };
        let [eye, _] = show.camera(200);
        // Nobody else is there any more.
        for p in &mut self.players {
            (p.pos, p.height, p.look) = (at.xz(), at.y, Vec2::ZERO);
        }
        let p = &mut self.players[0];
        if tick == 0 {
            p.action(State::Win, roster::IDLE);
        }
        (p.frame, p.age) = (p.frame + 1, p.age.saturating_add(1));
        if show.leaves(tick) {
            let next = show.place(tick + 1).unwrap_or(at) - at;
            p.facing = p.facing.rotate_towards(next.xz().normalize_or(p.facing), 0.2).normalize_or(p.facing);
            let strides = [roster::STRIDE, roster::STRIDE + 1];
            if next.y.abs() > 0.02 {
                if !p.plays(&[roster::JUMP]) {
                    p.action(State::Run, roster::JUMP);
                }
                // In the air until it lands.
                p.frame = p.frame.min(p.current().frames / 2);
            } else if !p.plays(&strides) || p.frame >= p.current().frames {
                let second = usize::from(p.plays(&strides[..1]));
                p.action(State::Run, strides[second]);
            }
        } else {
            p.facing = (eye - at).xz().normalize_or(p.facing);
        }
        // A new motion would begin on the floor.
        p.height = at.y;
        self.follow_up(0, events);
    }

    /// The sounds and the dust of a motion's frame.
    fn follow_up(&mut self, i: usize, events: &mut Vec<Event>) {
        let p = &mut self.players[i];
        if p.lent.is_none()
            && let Some(draw) = p.kit.moves[&p.motion].draws.iter().find(|d| d.0 == p.frame)
        {
            p.armed = draw.1;
        }
        let m = p.current();
        events.extend(m.sounds.iter().filter(|s| s.0 == p.frame).map(|s| Event::Sound(s.1)));
        let at = Vec3::new(p.pos.x, 0.05, p.pos.y);
        if m.dust.contains(&p.frame) && p.height == 0. {
            self.sparks.push(Spark { at, trace: Trace::Dust, power: 0, age: 0 });
        }
        if p.state == State::Down && p.age == 0 || p.state == State::Down && p.stun == 45 {
            events.push(Event::Sound(roster::THUMP));
            self.sparks.push(Spark { at, trace: Trace::Thump, power: 0, age: 0 });
        }
    }

    fn judge(&mut self, events: &mut Vec<Event>) {
        let life: Vec<i32> = (0..self.wins.len())
            .map(|t| self.players.iter().filter(|p| p.team == t).map(|p| p.hp.max(0)).sum())
            .collect();
        if (self.time > 0 || self.rules.seconds == 0) && life.iter().filter(|&&l| l > 0).count() > 1 {
            return;
        }
        self.phase = Phase::Over(0);
        self.shots.clear();
        let best = life.iter().copied().max().unwrap_or_default();
        let draw = life.iter().filter(|&&l| l == best).count() > 1;
        for (w, l) in self.wins.iter_mut().zip(&life) {
            // A draw counts for both, but never ends the match for both at once.
            if *l == best && (!draw || *w + 1 < self.rules.goal) {
                *w += 1;
            }
        }
        if self.winner().is_some() {
            events.push(Event::End);
        }
    }

    fn confine(&mut self) {
        for p in &mut self.players {
            p.pos = self.ground.hold(p.pos);
        }
    }
    fn space(&mut self) {
        self.confine();
        // One at a wall cannot give way, so what is left goes to the other.
        for _ in 0..4 {
            for i in 0..self.players.len() {
                for j in 0..i {
                    self.part(i, j);
                }
            }
            self.confine();
        }
    }
    fn part(&mut self, i: usize, j: usize) {
        let [a, b] = [&self.players[i], &self.players[j]];
        if [a, b].iter().any(|p| p.lying() || p.busy() || p.hp <= 0) || (a.height - b.height).abs() > 1.2 {
            return;
        }
        let gap = b.pos - a.pos;
        let push = gap.normalize_or(self.right) * (BODY + a.girth() + b.girth() - gap.length()).max(0.) * 0.5;
        self.players[i].pos -= push;
        self.players[j].pos += push;
    }

    /// Takes hold of somebody. The throw follows unless the grip is broken.
    fn grab(&mut self, i: usize, j: usize) {
        let (Some(hold), Some(held)) = (self.players[i].kit.action(0x16d), self.players[j].kit.action(0x16d)) else {
            return self.hurl(i, j);
        };
        let to = (self.players[j].pos - self.players[i].pos).normalize_or(self.players[i].facing);
        let victim = self.players[i].kit.moves[&hold].throw.map_or(held, |t| t.victim);
        let p = &mut self.players[i];
        p.facing = to;
        p.start(State::Throw(j), hold);
        let at = p.pos;
        let v = &mut self.players[j];
        let victim = if v.kit.moves.contains_key(&victim) { victim } else { v.motion };
        v.start(State::Held(i), victim);
        (v.push, v.pos) = (Vec2::ZERO, at + to * 0.85);
    }
    /// The throw for the side it comes from.
    fn hurl(&mut self, i: usize, j: usize) {
        let side = side(&self.players[j], self.players[i].pos);
        let kit = Arc::clone(&self.players[i].kit);
        let Some(id) = kit.throw(roster::THROWS[side]).or_else(|| kit.throw(roster::THROW)) else {
            self.players[i].free();
            return self.players[j].free();
        };
        let Some(Throw { victim, .. }) = kit.moves[&id].throw else { return };
        let to = (self.players[j].pos - self.players[i].pos).normalize_or(self.players[i].facing);
        let p = &mut self.players[i];
        p.facing = to;
        p.start(State::Throw(j), id);
        let (at, lender) = (p.pos, p.id);
        let v = &mut self.players[j];
        v.start(State::Held(i), v.motion);
        if kit.moves.contains_key(&victim) {
            v.lent = Some((lender, kit));
            v.motion = victim;
        }
        (v.facing, v.push) = (if side == 2 { to } else { -to }, Vec2::ZERO);
        v.pos = at + to * 0.85;
    }
    fn throws(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.players.len() {
            let State::Throw(j) = self.players[i].state else { continue };
            let p = &self.players[i];
            if p.plays(&[0x16d]) {
                let broken = self.players[j].pressed & (HIGH | LOW) != 0 && p.frame < 20;
                if broken {
                    for k in [i, j] {
                        self.players[k].free();
                        self.players[k].push = -self.players[k].facing * 0.04;
                    }
                    events.extend([Event::Block, Event::Sound(roster::GUARDED)]);
                } else if p.frame + 1 >= p.current().frames {
                    self.hurl(i, j);
                }
                continue;
            }
            let Some(t) = p.current().throw else { continue };
            let v = &mut self.players[j];
            if v.state != State::Held(i) {
                continue;
            }
            // Some name a frame past the end of the clip.
            let frame = t.frame.min(v.current().frames - 1);
            if (t.escape[0]..=t.escape[1]).contains(&v.frame) && v.pressed & (HIGH | LOW) != 0 && v.frame < frame {
                v.free();
                v.push = -v.facing * 0.04;
                let p = &mut self.players[i];
                let broken = if p.kit.moves.contains_key(&t.broken) { t.broken } else { p.kit.actions[roster::IDLE] };
                p.start(State::Act, broken);
                p.push = -p.facing * 0.04;
                events.extend([Event::Block, Event::Sound(roster::GUARDED)]);
            } else if v.frame == frame {
                v.hp = (v.hp - t.damage).max(0);
                let at = Vec3::new(v.pos.x, 0.5, v.pos.y);
                self.sparks.push(Spark { at, trace: Trace::Hit, power: t.damage, age: 0 });
                events.push(Event::Hit);
            }
        }
    }

    /// All strikes are judged on the same state, so that two can hit each other.
    fn contacts(&mut self, events: &mut Vec<Event>) {
        let mut met = vec![];
        for (i, a) in self.players.iter().enumerate() {
            let m = a.current();
            let Some(hit) = m.hit.as_ref().filter(|_| matches!(a.state, State::Act | State::Hop)) else { continue };
            let n = usize::from(a.frame).wrapping_sub(m.span[0].into());
            let Some(limb) = hit.reach.get(n) else { continue };
            let mut to = a.facing * limb.z + a.facing.perp() * limb.x;
            if m.weapon {
                to += to.normalize_or(a.facing) * BLADE;
            }
            // The long legs of a beast's clips sink into the floor.
            let height = limb.y.max(0.) + a.height;
            for (j, b) in self.players.iter().enumerate() {
                if b.team == a.team || !b.open() || a.struck & 1 << j != 0 {
                    continue;
                }
                let gap = b.pos - a.pos;
                // The nearest the limb is to the body on its whole length.
                let along = (gap.dot(to) / to.length_squared().max(0.01)).clamp(0., 1.);
                let [low, high] = b.body();
                let ducks = hit.level == 0 && (b.ducks() || high < 1.);
                let jumps = hit.level == 2 && low > 0.25;
                let near = gap.distance(to * along) < SKIN + b.girth();
                if near && height > low - 0.25 && height < high + 0.25 && !ducks && !jumps {
                    let at = a.pos + to * along;
                    met.push((i, j, hit.clone(), Vec3::new(at.x, height, at.y)));
                }
            }
        }
        for (i, j, hit, at) in met {
            let from = self.players[i].pos;
            if self.players[i].plays(&[roster::GRAB]) {
                self.players[i].struck |= 1 << j;
                let b = &self.players[j];
                if b.height == 0. && !b.ducks() && b.state != State::Hurt && from.distance(b.pos) < GRASP {
                    self.grab(i, j);
                }
                continue;
            }
            let blocked = self.deal(j, &hit, from, at, events);
            let a = &mut self.players[i];
            a.struck |= 1 << j;
            a.landed |= !blocked;
        }
    }

    /// Whether it was guarded.
    fn deal(&mut self, j: usize, hit: &Hit, from: Vec2, at: Vec3, events: &mut Vec<Event>) -> bool {
        let b = &mut self.players[j];
        let [low, high] = b.body();
        let crouches = b.ducks() || b.state == State::Block && high < 1.3;
        let side = side(b, from);
        // Standing or stepping back stops high and middle strikes by itself, ducking stops low ones.
        let ready = matches!(b.state, State::Free | State::Block) && side == 0;
        let blocked = ready && if crouches { hit.level == 2 } else { hit.level < 2 };
        let counter = b.state == State::Act && b.current().hit.is_some() && b.frame <= b.current().span[1];
        let power = hit.damage * COMBO[b.combo.min(COMBO.len() - 1)] / 100;
        let power = (if counter { power * 3 / 2 } else { power }).max(1);
        let [open, down] = if counter { [hit.blow[5], hit.blow[6]] } else { [hit.blow[3], hit.blow[4]] };
        let down = if down == 0 { hit.blow[4].max(5) } else { down };
        let kind = if open == 0 || !blocked && (b.hp <= power || low > 0.25) { down } else { open };
        // A sweep comes round to the side.
        let side = (side + hit.round) % 4;
        let row = 16 * usize::from(kind) + 2 * side + usize::from(blocked) + if crouches { 8 } else { 0 };
        let reactions = &b.kit.reactions;
        let motion = reactions.get(row).copied().filter(|id| b.kit.moves.contains_key(id)).unwrap_or(reactions[0]);
        let falls = b.kit.moves[&motion].falls;
        let percent = match () {
            _ if blocked => hit.blow[7],
            _ if low > 0.25 => hit.blow[9],
            _ if counter => hit.blow[8],
            _ => hit.blow[7],
        };
        let speed = push(power, blocked, falls, WEIGHT[b.id], percent);
        let away = (b.pos - from).normalize_or(-b.facing);
        b.start(if blocked { State::Block } else { State::Hurt }, motion);
        b.push = away * speed;
        if blocked {
            events.extend([Event::Block, Event::Sound(roster::GUARDED)]);
        } else {
            b.hp = (b.hp - power).max(0);
            b.combo += 1;
            // shortcut: the original has its own number for each fall, about this much
            b.bruise = match () {
                _ if !falls => 0,
                _ if hit.level == 3 => 5,
                _ => power * 2 / 5,
            };
            let sound = roster::CONTACT[usize::from(hit.sound.clamp(2, 7)) - 2];
            events.extend([Event::Hit, Event::Sound(sound)]);
        }
        let trace = if blocked { Trace::Guard } else { Trace::Hit };
        self.sparks.push(Spark { at, trace, power, age: 0 });
        blocked
    }

    fn fly(&mut self, events: &mut Vec<Event>) {
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|s| {
            s.age += 1;
            s.pos += s.way * roster::FIGHTERS[self.players[s.owner].id].shot.1;
            let team = self.players[s.owner].team;
            // It flies at the height of the chest: under a hop, over a roll.
            let meets = |p: &Player| {
                let [low, high] = p.body();
                p.team != team && p.open() && p.pos.distance(s.pos) < SKIN + p.girth() && low < 0.8 && high > 0.7
            };
            if let Some(j) = self.players.iter().position(meets) {
                self.deal(j, &guest::shock(s.power), s.pos - s.way, Vec3::new(s.pos.x, 1.1, s.pos.y), events);
                return false;
            }
            s.age < 90 && self.ground.hold(s.pos).distance(s.pos) < 0.01
        });
        self.shots = shots;
    }
}

/// How fast a blow moves whom it meets, in metres a tick.
fn push(power: i32, blocked: bool, falls: bool, weight: f32, percent: u8) -> f32 {
    let strength = match () {
        _ if blocked => 786.,
        _ if falls => 1638.,
        _ => 983.,
    };
    ((2. * power as f32 * strength / weight).sqrt() / 1000. * f32::from(percent) / 30.).min(0.12)
}

/// From which side of a fighter something comes: ahead, right, behind, left.
fn side(p: &Player, from: Vec2) -> usize {
    let to = from - p.pos;
    let (ahead, right) = (to.dot(p.facing), to.dot(p.facing.perp()));
    match () {
        _ if ahead.abs() >= right.abs() => {
            if ahead >= 0. {
                0
            } else {
                2
            }
        }
        _ if right > 0. => 1,
        _ => 3,
    }
}

/// Holds each choice for some ticks. Its own numbers, so that a match replays the same.
#[derive(Clone)]
struct Cpu {
    seed: u32,
    skill: u32,
    wait: u8,
    pad: u16,
}
impl Cpu {
    fn new(seed: u32, skill: u32) -> Self {
        Self { seed, skill, wait: 0, pad: 0 }
    }
    fn chance(&mut self, of: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 16) % of
    }
    fn pad(&mut self, me: &Player, foe: &Player, right: Vec2) -> u16 {
        if self.wait > 0 {
            self.wait -= 1;
            return self.pad;
        }
        // The stick that points along the floor.
        let stick = |way: Vec2| {
            let [x, y] = [way.dot(right), -way.dot(right.perp())];
            let axis = |v: f32, plus, minus| {
                if v > 0.38 {
                    plus
                } else if v < -0.38 {
                    minus
                } else {
                    0
                }
            };
            axis(x, RIGHT, LEFT) | axis(y, UP, DOWN)
        };
        let gap = me.pos.distance(foe.pos);
        let ahead = (foe.pos - me.pos).normalize_or(me.facing);
        let aside = if self.seed & 64 == 0 { ahead.perp() } else { -ahead.perp() };
        let r = self.chance(100);
        let sharp = self.chance(12) < self.skill + 1;
        let m = me.current();
        let threat = foe
            .current()
            .hit
            .as_ref()
            .filter(|_| foe.state == State::Act && foe.frame <= foe.current().span[1] && gap < 2.2);
        // Buttons are read at the press, so they are let go before the next choice.
        let released = self.pad & 31 == 0;
        (self.pad, self.wait) = match () {
            _ if !released => (0, 1),
            _ if matches!(me.state, State::Held(_)) => (if sharp && r < 12 { HIGH | LOW } else { 0 }, 3),
            _ if me.state == State::Act => {
                // Goes on with what the move leads to.
                let next = m.links.iter().filter(|l| l.until >= me.frame && matches!(l.slot, 0..=2 | 0x38..=0x3a));
                let next = next
                    .map(|l| [HIGH, SPECIAL, LOW][usize::from(l.slot % 0x38 % 3)] | if l.slot > 2 { GUARD } else { 0 });
                let next: Vec<u16> = next.collect();
                let pick = self.chance(next.len().max(1) as u32) as usize;
                // A shot is held for a while.
                let hold = if m.charge.is_some() && r < 60 { SPECIAL } else { 0 };
                match next.get(pick) {
                    Some(&b) if sharp && (me.landed || r < 25) => (b, 2),
                    _ => (hold, 5),
                }
            }
            _ if threat.is_some() && sharp => {
                // Ducking stops the low ones, standing still the others.
                let low = threat.is_some_and(|h| h.level == 2);
                (if low { GUARD } else { 0 }, 14)
            }
            _ if foe.lying() => (stick(if gap < 1.6 { -ahead } else { aside }), 12),
            _ if gap > 2.6 => match r {
                0..5 => (SPECIAL, 14),
                8..14 => (stick(ahead) | TAG, 3),
                14..30 => (stick(ahead + aside), 12),
                _ => (stick(ahead), 10),
            },
            _ if gap > 1.4 => match r {
                0..12 => (stick(ahead) | HIGH, 3),
                12..20 => (stick(ahead) | LOW, 3),
                20..26 => (SPECIAL | HIGH, 3),
                26..32 => (stick(aside) | GUARD, 12),
                32..40 => (stick(aside), 10),
                40..46 => (stick(-ahead), 10),
                46..50 => (stick(ahead) | TAG, 14),
                _ => (stick(ahead), 7),
            },
            _ => match r {
                0..18 => (HIGH, 3),
                18..38 => (LOW, 3),
                38..46 => (GUARD | HIGH, 3),
                46..52 => (GUARD | LOW, 3),
                52..56 => (HIGH | LOW, 3),
                56..60 => (GUARD | HIGH | LOW, 3),
                60..67 => (SPECIAL | HIGH, 3),
                67..73 => (SPECIAL | LOW, 3),
                73..82 => (GUARD, 16),
                82..90 => (stick(aside), 10),
                90..95 => (stick(-ahead), 10),
                _ => (0, 8),
            },
        };
        // The easy ones hesitate.
        if self.pad & 31 != 0 && self.chance(14) + 1 > self.skill + 6 {
            (self.pad, self.wait) = (0, 10);
        }
        self.pad
    }
}
