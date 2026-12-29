//! Reads every fighter's moves from EZ00.EXE and ALLBIN.BIN: which motion a command starts, when it hits, for how much,
//! what the hit does and which commands follow it. Only the decoded values reach the pak, as the text the game parses.
use crate::{
    motions::Track,
    roster::{ACTION_COUNT, ACTIONS, CUE, FIGHTERS, REACTIONS, STOP},
};
use anyhow::{Context, Result, ensure};
use ok_converter_common::{disc::Iso, io::DiscFile};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

const LOAD: usize = 0x8001_0000;
const ARCHIVE: usize = 0x800e_5b98;
/// Per fighter: the archive file with its action table, move scripts and motions.
const BANKS: usize = 0x800e_7de4;
/// The scripts and motions all fighters share.
const SHARED: usize = 293;
const EXTRA: usize = 312;
/// Reaction kind to motion: four sides, each open and guarding, for a standing and then for a crouching fighter.
const REACTION: usize = 0x800e_2074;
/// Size of each script command, in words.
const SIZES: usize = 0x800d_e66b;

fn u16(d: &[u8], at: usize) -> Result<u16> {
    let b = d.get(at..at + 2).context("move data ends early")?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}
fn u32(d: &[u8], at: usize) -> Result<usize> {
    Ok(usize::from(u16(d, at)?) | usize::from(u16(d, at + 2)?) << 16)
}
fn section(d: &[u8], i: usize) -> Result<&[u8]> {
    ensure!(i < u32(d, 0)?, "missing section {i}");
    d.get(u32(d, 4 + 4 * i)?..u32(d, 8 + 4 * i)?).context("bad section")
}

/// `[slot, motion, first frame, last frame]`: a command that can follow a motion.
type Link = [u16; 4];

#[derive(Clone, Default, Debug, PartialEq)]
struct Move {
    clip: String,
    frames: u8,
    /// Frames it hits from and to, and the one it can be left at; 0 for none.
    span: [u8; 3],
    next: u16,
    /// Height, damage, strength of its sound and the quarter turn it comes round from.
    hit: Option<[u8; 4]>,
    /// How the target is thrown back, and its reactions: hurt and down, then the same for a counter hit.
    blow: [u8; 17],
    links: Vec<Link>,
    /// A throw's victim has the thrower's motion, the damage and its frame.
    held: Option<(u16, [u8; 2])>,
    /// The same from the thrower's side.
    throw: Option<(u16, [u8; 2])>,
    /// The frames in which the victim can break a throw, and the thrower's motion then.
    escape: Option<([u8; 2], u16)>,
    /// The frames of a charge that repeat while the button is held.
    charge: Option<[u8; 2]>,
    weapon: bool,
    /// The frames a jump leaves the floor, is highest and lands.
    jump: Option<[u8; 3]>,
    /// Knocks the fighter down.
    falls: bool,
    /// Leaves it ducking.
    low: bool,
    /// Sixteenths of a turn to the left at its end.
    turn: i8,
    /// Frame and number of each sound, and the frames in which a foot raises dust.
    sounds: Vec<(u8, u16)>,
    dust: Vec<u8>,
    /// The frames that draw the weapon or put it away.
    draws: Vec<(u8, bool)>,
}

/// One script: its header, then commands up to one that is 0 or has the top bit.
fn script(d: &[u8], headed: bool, sizes: &[u8], actions: &[u16]) -> Result<Move> {
    let mut m = Move::default();
    // Some falls have a turn before the header.
    let mut rest = d;
    if let (true, [3, 0, 0, turn, tail @ ..]) = (headed, d) {
        (m.turn, rest) = (*turn as i8, tail);
    }
    if headed {
        let d = rest;
        let Some((head, body)) = d.split_at_checked(8) else { return Ok(m) };
        m.falls = head[0] & 0xb == 0xb && head[1] == 1;
        m.low = head[0] & 8 != 0 && !m.falls;
        m.span = [head[4], head[5], head[6]].map(|v| if v == 0xff { 0 } else { v });
        rest = body;
    }
    while let Some(&op @ 1..0x80) = rest.first() {
        let n = 4 * usize::from(sizes[usize::from(op)]);
        // The last script of a file can end without a terminator.
        let Some(c) = rest.get(..n).filter(|_| n > 0) else { break };
        match op {
            0x02 => m.next = u16(c, 2)?,
            0x05 => m.throw = Some((u16(c, 2)?, [c[1], c[4]])),
            0x0d => m.escape = Some(([c[2], c[3]], u16(c, 4)?)),
            0x1c => m.charge = Some([c[5], c[6]]).filter(|c| c[1] > 1),
            0x03 => m.turn = c[3] as i8,
            0x43 => m.weapon = true,
            0x0b => m.jump = Some([c[1], c[2], c[3]]),
            // A turn can be left early.
            0x39 if c[1] > 0 && m.span[2] > c[1] => m.span[2] = c[1],
            0x04 => {
                // An angle of 4096 parts.
                let quarter = (u16(c, 4)? + 512) / 1024 % 4;
                m.hit = Some([c[1], c[2], c[3], quarter as u8]);
            }
            0x20 => m.blow.copy_from_slice(&c[1..18]),
            0x09 | 0x3b => m.links.push([c[1].into(), u16(c, 2)?, c[4].into(), c[5].into()]),
            // The motion is given by its action.
            0x37 => {
                if let Some(&to) = actions.get(usize::from(u16(c, 2)?)) {
                    m.links.push([c[1].into(), to, c[4].into(), c[5].into()]);
                }
            }
            _ => {}
        }
        rest = &rest[n..];
    }
    // Events of whole words follow: the kind, a value, the frame and a mark.
    let words = rest.as_chunks::<4>().0;
    for (i, w) in words.iter().enumerate() {
        match (w[0], w[3], words.get(i + 1)) {
            (0x80, 0xc0, Some(&[low, high, 0, 0])) => m.sounds.push((w[2], u16::from_le_bytes([low, high]))),
            (0x88, 0x40, _) => m.sounds.push((w[2], CUE + u16::from(w[1]))),
            (0xc4, 0xc0, _) => m.dust.push(w[2]),
            (0xc1, 0x80, _) => m.draws.push((w[2], w[1] != 0)),
            // Where a run ends when the stick is let go: the last one counts, from its frame on.
            (0xc0, 0, Some(&[low, high, 0, 0])) => {
                m.links.retain(|l| l[0] != STOP);
                m.links.push([STOP, u16::from_le_bytes([low, high]), w[2].into(), 255]);
            }
            _ => {}
        }
    }
    Ok(m)
}

fn bank(file: &[u8], name: &str, sizes: &[u8], actions: &[u16], out: &mut BTreeMap<u16, Move>) -> Result<()> {
    let (scripts, motions) = (section(file, 1)?, section(file, 2)?);
    let (first, last) = (u16(scripts, 0)?, u16(scripts, 2)?);
    ensure!(first <= last, "bad motion numbers");
    let count = u32(motions, 0)?;
    for i in 0..usize::from(last - first).min(count) {
        let motion = motions.get(u32(motions, 4 + 4 * i)?..).context("bad motion offset")?;
        // An empty entry has the offset of the one after it, and no motion of its own.
        let end = if i + 1 == count { motions.len() } else { u32(motions, 8 + 4 * i)? };
        if end <= u32(motions, 4 + 4 * i)? || !motion.starts_with(&[0, 4]) {
            continue;
        }
        let at = usize::from(u16(scripts, 4 + 4 * i)?);
        // Throws and the like begin with the commands: their kind stands for the header.
        let headed = !matches!(scripts.get(6 + 4 * i), Some(1..=0x18));
        let to = usize::from(u16(scripts, 8 + 4 * i)?);
        let mut m = script(scripts.get(at..to.max(at)).unwrap_or_default(), headed, sizes, actions)?;
        (m.clip, m.frames) = (format!("{name} {i:03}"), motion[2]);
        // Motions count from 1.
        out.insert(first + 1 + i as u16, m);
    }
    Ok(())
}

pub struct Fighter {
    head: String,
    moves: BTreeMap<u16, Move>,
}

pub fn read(disc: &dyn DiscFile) -> Result<Vec<Fighter>> {
    let mut iso = Iso::open(disc)?;
    let mut file = |name: &str| -> Result<Vec<u8>> {
        let (lba, size) = iso
            .find(name)
            .with_context(|| format!("{name} is not on this disc: only Ehrgeiz, USA (SLUS-00809), is supported"))?;
        iso.read_file(lba, size)
    };
    let exe = file("EZ00.EXE")?;
    ensure!(exe.starts_with(b"PS-X EXE") && exe.len() > 0xe_0000, "unexpected executable");
    let exe = |at: usize| exe.get(at - LOAD + 2048..).context("table past the executable");
    let all = file("ALLBIN.BIN")?;
    let entry = |i: usize| -> Result<&[u8]> {
        let t = exe(ARCHIVE + 8 * i)?;
        let at = (u32(t, 0)? >> 8) * 2048;
        all.get(at..at + u32(t, 4)?).context("archive entry is out of range")
    };
    let sizes = &exe(SIZES)?[..128];
    let table = exe(REACTION)?;
    let reactions = (0..16 * REACTIONS).map(|i| u16(table, 2 * i)).collect::<Result<Vec<_>>>()?;
    let list = |ids: &[u16]| ids.iter().map(|v| format!(" {v:x}")).collect::<String>();
    let mut out = vec![];
    for c in 0..FIGHTERS.len() {
        let own = entry(usize::from(u16(exe(BANKS + 4 * c)?, 2)? & 0x3fff))?;
        let head = section(own, 0)?;
        let actions = (0..ACTION_COUNT).map(|i| u16(head, 2 * i)).collect::<Result<Vec<_>>>()?;
        let mut moves = BTreeMap::new();
        for (file, name) in [(entry(SHARED)?, "Shared"), (own, "Move"), (entry(EXTRA + c)?, "Extra")] {
            bank(file, name, sizes, &actions, &mut moves).with_context(|| format!("{} of fighter {c}", name))?;
        }
        let held: Vec<_> = moves.iter().filter_map(|(&id, m)| m.throw.map(|(to, hit)| (id, to, hit))).collect();
        for (id, to, hit) in held {
            if let Some(m) = moves.get_mut(&to) {
                m.held = Some((id, hit));
            }
        }
        // Everything the game's actions and the reactions lead to.
        let used = ACTIONS.iter().flat_map(|r| &actions[r.clone()]);
        let mut open: Vec<u16> = used.chain(&reactions).copied().collect();
        let mut kept = BTreeSet::new();
        while let Some(id) = open.pop() {
            if let Some(m) = moves.get(&id)
                && kept.insert(id)
            {
                open.extend(
                    m.links
                        .iter()
                        .map(|l| l[1])
                        .chain([m.next])
                        .chain(m.throw.map(|t| t.0))
                        .chain(m.held.map(|t| t.0))
                        .chain(m.escape.map(|g| g.1)),
                );
            }
        }
        out.push(Fighter {
            head: format!("a{}\nr{}\n", list(&actions), list(&reactions)),
            moves: moves.into_iter().filter(|(id, _)| kept.contains(id)).collect(),
        });
    }
    Ok(out)
}

impl Fighter {
    pub fn has(&self, clip: &str) -> bool {
        self.moves.values().any(|m| m.clip == clip)
    }
    /// The text for the game. `tracks` has what the motions themselves say.
    pub fn text(&self, tracks: &BTreeMap<String, Track>) -> Result<String> {
        let mut text = self.head.clone();
        for (id, m) in &self.moves {
            let track = tracks.get(&m.clip).with_context(|| format!("the models have no {}", m.clip))?;
            writeln!(text, "m {id:x} {} {} {:?} {:x}", m.clip, m.frames, m.span, m.next)?;
            writeln!(text, "p {:?}", track.path)?;
            if let Some(hit) = m.hit {
                writeln!(text, "h {hit:?} {:?}", m.blow)?;
                let last = usize::from(m.span[1].max(m.span[0])).min(track.reach.len() - 1);
                writeln!(text, "s {:?}", &track.reach[usize::from(m.span[0]).min(last)..=last])?;
            }
            if let Some((to, hit)) = m.throw {
                let (at, broken) = m.escape.unwrap_or_default();
                writeln!(text, "t {to:x} {broken:x} {hit:?} {at:?}")?;
            }
            if let Some((by, _)) = m.held {
                writeln!(text, "v {by:x}")?;
            }
            if let Some(at) = m.charge {
                writeln!(text, "c {at:?}")?;
            }
            if m.falls {
                writeln!(text, "f")?;
            }
            if m.low {
                writeln!(text, "k")?;
            }
            if let Some(at) = m.jump {
                writeln!(text, "j {at:?}")?;
            }
            if m.turn != 0 {
                writeln!(text, "o {}", m.turn)?;
            }
            for (frame, sound) in &m.sounds {
                writeln!(text, "e {frame} {sound:x}")?;
            }
            for frame in &m.dust {
                writeln!(text, "d {frame}")?;
            }
            for &(frame, out) in &m.draws {
                writeln!(text, "g {frame} {}", u8::from(out))?;
            }
            if m.weapon {
                writeln!(text, "w")?;
            }
            for [slot, to, from, until] in m.links.iter().filter(|l| self.moves.contains_key(&l[1])) {
                writeln!(text, "l {slot:x} {to:x} {from} {until}")?;
            }
        }
        Ok(text.replace([',', '[', ']'], ""))
    }
}
