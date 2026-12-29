//! A fighter's moves, from the text the builder writes: its commands, what each strike does and what can follow it.
use crate::roster::{ACTION_COUNT, REACTIONS};
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use std::{collections::BTreeMap, f32::consts::TAU, str::SplitWhitespace};

#[derive(Clone)]
pub struct Hit {
    /// 0 passes over a crouching fighter, 1 hits everyone, 2 must be guarded crouching.
    pub level: u8,
    pub damage: i32,
    /// Which of the contact sounds, 2 to 7.
    pub sound: u8,
    /// Quarters of a turn it comes round from: a sweep hits the side of whoever stands ahead.
    pub round: usize,
    /// [0] throws up, in percent. Reaction kinds: [3] hurt and [4] down, [5] and [6] the same for a counter hit.
    /// Percent of push: [7] guarded or hurt, [8] counter, [9] in the air, [16] standing.
    pub blow: [u8; 17],
    /// For every striking frame the limb farthest ahead, in metres from the body: right, up, ahead.
    pub reach: Vec<Vec3>,
}

#[derive(Clone, Copy)]
pub struct Throw {
    /// The victim's motion, which runs along with the thrower's.
    pub victim: u16,
    /// The thrower's motion when the victim breaks it, in the frames `escape`.
    pub broken: u16,
    pub damage: i32,
    pub frame: u16,
    pub escape: [u16; 2],
}

/// A command that turns one move into another between two of its frames.
#[derive(Clone, Copy)]
pub struct Link {
    pub slot: u8,
    pub to: u16,
    pub from: u16,
    pub until: u16,
}

#[derive(Clone, Default)]
pub struct Move {
    pub clip: String,
    pub frames: u16,
    /// Frames it strikes from and to, and the one it can be left at; 0 for none.
    pub span: [u16; 3],
    pub next: u16,
    /// For every frame, in metres: the way to the right and ahead, the lowest and the highest point of the body.
    pub path: Vec<[f32; 4]>,
    pub hit: Option<Hit>,
    pub throw: Option<Throw>,
    /// Of a victim's motion, the thrower's.
    pub by: Option<u16>,
    /// The frames that repeat while a shot is charged.
    pub charge: Option<[u16; 2]>,
    /// Strikes with a weapon, which reaches farther.
    pub weapon: bool,
    /// Radians to the left at its end.
    pub turn: f32,
    /// Frame and number.
    pub sounds: Vec<(u16, u16)>,
    pub dust: Vec<u16>,
    /// The frames that draw the weapon or put it away.
    pub draws: Vec<(u16, bool)>,
    pub links: Vec<Link>,
    /// Frames that leave the floor, are highest and land; the last is 0 for a strike in the air.
    pub jump: Option<[u16; 3]>,
    /// Ends on the floor.
    pub falls: bool,
    /// Ends ducking.
    pub low: bool,
}

impl Move {
    pub fn at(&self, frame: u16) -> [f32; 4] {
        self.path.get(usize::from(frame)).or(self.path.last()).copied().unwrap_or_default()
    }
    /// Ends on the ground.
    pub fn falls(&self) -> bool {
        self.at(u16::MAX)[3] < 0.7
    }
    /// The frame that frees the fighter.
    pub fn end(&self) -> u16 {
        if self.span[2] == 0 { self.frames } else { self.span[2].min(self.frames) }
    }
}

pub struct Kit {
    pub actions: Vec<u16>,
    pub reactions: Vec<u16>,
    pub moves: BTreeMap<u16, Move>,
}

fn number<T: TryFrom<i64>>(words: &mut SplitWhitespace, radix: u32) -> Result<T> {
    let word = words.next().context("a move line ends early")?;
    T::try_from(i64::from_str_radix(word, radix)?).ok().context("number out of range")
}
fn numbers<T: TryFrom<i64>, const N: usize>(words: &mut SplitWhitespace) -> Result<[T; N]> {
    let list = (0..N).map(|_| number(words, 10)).collect::<Result<Vec<T>>>()?;
    list.try_into().ok().context("number count")
}
fn metres(words: SplitWhitespace) -> Result<Vec<f32>> {
    words.map(|w| Ok(w.parse::<f32>()? / 100.)).collect()
}

impl Kit {
    pub fn parse(text: &str) -> Result<Self> {
        let mut kit = Self { actions: vec![], reactions: vec![], moves: BTreeMap::new() };
        let mut last = 0;
        for (n, line) in text.lines().enumerate() {
            kit.line(line, &mut last).with_context(|| format!("line {}", n + 1))?;
        }
        ensure!(kit.actions.len() == ACTION_COUNT && kit.reactions.len() == 16 * REACTIONS, "table sizes");
        ensure!(kit.moves.contains_key(&kit.actions[0]), "no idle motion");
        ensure!(kit.moves.values().all(|m| m.frames > 0 && !m.path.is_empty()), "an empty motion");
        Ok(kit)
    }

    fn line(&mut self, line: &str, last: &mut u16) -> Result<()> {
        let mut words = line.split_whitespace();
        let w = &mut words;
        let kind = w.next().context("empty line")?;
        let table = |w: &mut SplitWhitespace| w.map(|v| Ok(u16::from_str_radix(v, 16)?)).collect::<Result<Vec<_>>>();
        match kind {
            "a" => self.actions = table(w)?,
            "r" => self.reactions = table(w)?,
            "m" => {
                *last = number(w, 16)?;
                let clip = format!("{} {}", w.next().context("clip")?, w.next().context("clip")?);
                let (frames, span, next) = (number(w, 10)?, numbers(w)?, number(w, 16)?);
                self.moves.insert(*last, Move { clip, frames, span, next, ..Default::default() });
            }
            _ => {
                let m = self.moves.get_mut(last).context("no motion yet")?;
                match kind {
                    "p" => {
                        let path = metres(words)?;
                        m.path = path.as_chunks().0.iter().map(|&[x, z, low, high]| [x, -z, low, high]).collect();
                    }
                    "h" => {
                        let (level, damage, sound) = (number(w, 10)?, number(w, 10)?, number(w, 10)?);
                        let (round, blow) = (number(w, 10)?, numbers(w)?);
                        m.hit = Some(Hit { level, damage, sound, round, blow, reach: vec![] });
                    }
                    "s" => {
                        let points = metres(words)?;
                        let points = points.as_chunks().0.iter().map(|&[x, y, z]| Vec3::new(x, y, -z));
                        m.hit.as_mut().context("no hit")?.reach = points.collect();
                    }
                    "t" => {
                        let (victim, broken) = (number(w, 16)?, number(w, 16)?);
                        let ([damage, frame], escape) = (numbers::<u16, 2>(w)?, numbers(w)?);
                        m.throw = Some(Throw { victim, broken, damage: damage.into(), frame, escape });
                    }
                    "v" => m.by = Some(number(w, 16)?),
                    "c" => m.charge = Some(numbers(w)?),
                    "w" => m.weapon = true,
                    "f" => m.falls = true,
                    "k" => m.low = true,
                    "j" => m.jump = Some(numbers(w)?),
                    "o" => m.turn = f32::from(number::<i8>(w, 10)?) * TAU / 16.,
                    "e" => m.sounds.push((number(w, 10)?, number(w, 16)?)),
                    "d" => m.dust.push(number(w, 10)?),
                    "g" => m.draws.push((number(w, 10)?, number::<u8>(w, 10)? != 0)),
                    "l" => {
                        let (slot, to, [from, until]) = (number(w, 16)?, number(w, 16)?, numbers(w)?);
                        m.links.push(Link { slot, to, from, until });
                    }
                    _ => anyhow::bail!("unknown line {kind}"),
                }
            }
        }
        Ok(())
    }

    /// The motion of an action, if the fighter has one.
    pub fn action(&self, i: usize) -> Option<u16> {
        self.actions.get(i).copied().filter(|id| self.moves.contains_key(id))
    }
    /// The motion of a throw. The table has the victim's, whose script names the thrower's.
    pub fn throw(&self, i: usize) -> Option<u16> {
        let id = self.action(i)?;
        [Some(id), self.moves[&id].by]
            .into_iter()
            .flatten()
            .find(|id| self.moves.get(id).is_some_and(|m| m.throw.is_some()))
    }
}
