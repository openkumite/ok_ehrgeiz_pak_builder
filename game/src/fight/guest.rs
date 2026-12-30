//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which the second player of the fight, a shadow, stands for.
use super::*;
use crate::model::{Bones, Clips, Faces, Pose, Shape, lift};
use anyhow::{Context, Result, ensure};
use glam::{Mat3, Mat4, Quat};
use ok_pak_common::input::{self, Pad};
use ok_pak_common::rig::{Joint, Rig};
use ok_pak_common::versus::{Attack, Contact, Grab, Impulse, Level, Phase as Stage, Sweep, View};

/// Basis points of health for one of this game's.
const POINT: f32 = 10000. / HEALTH as f32;
/// The name of what flies, among the attacks.
pub const SHOT: &str = "ehrgeiz_shot";
/// The height it flies at.
const FLIGHT: f32 = 1.1;
/// Of a blow and of what flies. With another's own body it is about as far as [`SKIN`].
const FIST: f32 = 0.25;
/// The kind of reaction to what flies.
const SHOCK: u8 = 14;
/// Who weighs neither much nor little.
const COMMON: f32 = 65.;
const LIE: usize = 0x3a;

/// A sound of this game's and how loud it is, 1 being as it was recorded.
pub type Call = (&'static str, f32);

/// An in-between joint: half way from its parent to another one, whose turn as they stand upright is `rest`.
struct Between {
    joint: usize,
    from: usize,
    to: usize,
    rest: Quat,
}

struct Data {
    shape: Shape,
    clips: Clips,
    rig: Rig,
    inverse_bind: Vec<Mat4>,
    between: Vec<Between>,
    /// Joints that others hit, and how thick the body is there.
    solid: Vec<(usize, f32)>,
    head: usize,
    /// How high the head is as they stand, and how far the soles are below the floor.
    tall: f32,
    sole: f32,
    /// How high the hips are.
    hips: f32,
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    /// The guest, and the shadow of whom they face.
    fight: Fight,
    health: i32,
    /// Of the one in a throw.
    victim: i32,
    floor: f32,
    previous: Vec<Vec3>,
    /// Ticks until a blow lets go.
    stun: u32,
    /// Which of the two victory poses.
    pose: usize,
    cpu: bool,
    calls: Vec<Call>,
}

fn flat(v: Vec3) -> Vec2 {
    v.xz()
}
fn world(v: Vec2, y: f32) -> Vec3 {
    Vec3::new(v.x, y, v.y)
}
/// Guard, high and low, in the order of the other games with three buttons. The fourth is the special.
fn read(p: Pad) -> u16 {
    [(p.up, UP), (p.down, DOWN), (p.left, LEFT), (p.right, RIGHT)]
        .into_iter()
        .chain(
            [(1, GUARD), (2, HIGH), (4, LOW), (8, SPECIAL), (input::TAG, TAG)]
                .map(|(b, own)| (p.buttons & b != 0, own)),
        )
        .fold(0, |all, (on, bit)| if on { all | bit } else { all })
}
fn turned(m: Mat4) -> Quat {
    m.to_scale_rotation_translation().1.normalize()
}

/// The disc has its fighters in a stance. This is the same person upright, looking along -Z, arms and legs hanging. A limb
/// is along its own +X.
fn upright(bones: &Bones, beast: bool) -> Vec<Mat4> {
    let axes = |x, y, z| Some(Quat::from_mat3(&Mat3::from_cols(x, y, z)));
    let hang = axes(Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X);
    let mut out = vec![Mat4::IDENTITY; bones.rest.len()];
    for &(i, parent) in &bones.order {
        let turn = match bones.names[i].split('.').next().unwrap_or_default() {
            "root" | "toe" | "blend26" | "blend27" => Some(Quat::IDENTITY),
            "pelvis" | "thigh" | "shin" | "arm" | "forearm" | "hand" => hang,
            "foot" if beast => hang,
            "foot" => axes(Vec3::NEG_Z, Vec3::Y, Vec3::X),
            "chest" => axes(Vec3::Y, Vec3::Z, Vec3::X),
            "neck" | "head" => axes(Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
            _ => None,
        };
        let on = parent.map_or(Mat4::IDENTITY, |p| out[p]);
        let half = parent.is_some_and(|p| partner(&bones.names[i], &bones.names[p]).is_some());
        let turn = turn.unwrap_or_else(|| if half { turned(on) } else { turned(on) * bones.rest[i].r });
        out[i] = Mat4::from_rotation_translation(turn, on.transform_point3(bones.rest[i].t));
    }
    out
}
/// The joint an in-between one also follows.
fn partner(name: &str, parent: &str) -> Option<&'static str> {
    Some(match (name, parent) {
        ("blend47" | "blend76", _) => "thigh.L",
        ("blend48" | "blend77", _) => "thigh.R",
        ("blend56" | "blend78", _) => "shin.L",
        ("blend57" | "blend79", _) => "shin.R",
        ("blend62" | "blend80", _) => "forearm.L",
        ("blend63" | "blend81", _) => "forearm.R",
        ("blend66" | "blend72" | "blend73", "pelvis") => "chest",
        _ => return None,
    })
}

impl Data {
    fn load(read: &dyn Fn(&str) -> Result<Vec<u8>>, id: usize, costume: usize, stance: &str) -> Result<(Self, Look)> {
        let file = roster::model(id, costume);
        let (shape, pictures, faces) = Shape::parse(&read(&file)?, &file, 1., 0.).with_context(|| file.clone())?;
        let clips = Clips::parse(read(&roster::motions(id))?)?;
        let bones = &shape.bones;
        let slot = |name: &str| bones.skin.iter().position(|(n, _)| bones.names[*n] == name);
        let must = |name: &str| slot(name).with_context(|| format!("{file} has no {name}"));
        let beast = slot("toe.L").is_some();
        let rest = upright(bones, beast);
        let bind: Vec<Mat4> = bones.skin.iter().map(|(n, _)| rest[*n]).collect();
        let above = |n: usize| bones.order.iter().find(|o| o.0 == n).and_then(|o| o.1);
        let mut parents = vec![];
        for (n, _) in &bones.skin {
            // Some joints carry no skin, and hang between two that do.
            let mut up = above(*n);
            while let Some(p) = up {
                match bones.skin.iter().position(|(s, _)| *s == p) {
                    Some(s) => {
                        parents.push(Some(s));
                        break;
                    }
                    None => up = above(p),
                }
            }
            if up.is_none() {
                parents.push(None);
            }
        }
        use Joint::*;
        let kind = |n: &(usize, Mat4)| {
            // (the L of the rigs is the right hand's side)
            Some(match bones.names[n.0].as_str() {
                "pelvis" => Hips,
                "chest" => Chest,
                "neck" => Head,
                "arm.L" => ArmR,
                "forearm.L" => ElbowR,
                "hand.L" => HandR,
                "arm.R" => ArmL,
                "forearm.R" => ElbowL,
                "hand.R" => HandL,
                "thigh.L" => ThighR,
                "shin.L" => KneeR,
                "thigh.R" => ThighL,
                "shin.R" => KneeL,
                "foot.L" if !beast => FootR,
                "foot.R" if !beast => FootL,
                "toe.L" => FootR,
                "toe.R" => FootL,
                _ => return None,
            })
        };
        let kinds = bones.skin.iter().map(kind).collect();
        let mut between = vec![];
        for (joint, (n, _)) in bones.skin.iter().enumerate() {
            let Some(from) = parents[joint] else { continue };
            if let Some(to) = partner(&bones.names[*n], &bones.names[bones.skin[from].0]).and_then(slot) {
                between.push(Between { joint, from, to, rest: turned(bind[from]).inverse() * turned(bind[to]) });
            }
        }
        // Metres, about as thick as the limbs of the models.
        const SOLID: [(&str, f32); 15] = [
            ("head", 0.14),
            ("neck", 0.14),
            ("chest", 0.2),
            ("pelvis", 0.18),
            ("arm.L", 0.1),
            ("arm.R", 0.1),
            ("forearm.L", 0.07),
            ("forearm.R", 0.07),
            ("hand.L", 0.07),
            ("hand.R", 0.07),
            ("shin.L", 0.1),
            ("shin.R", 0.1),
            ("foot.L", 0.09),
            ("foot.R", 0.09),
            ("thigh.L", 0.13),
        ];
        let mut solid: Vec<_> =
            SOLID.iter().map(|(n, r)| Ok((must(n)?, if beast { r.max(0.12) } else { *r }))).collect::<Result<_>>()?;
        solid.extend(["toe.L", "toe.R"].into_iter().filter_map(slot).map(|t| (t, 0.12)));
        let mut data = Self {
            rig: Rig::new(bind, parents, kinds, 1., None),
            inverse_bind: bones.skin.iter().map(|s| s.1).collect(),
            between,
            solid,
            head: must("head")?,
            tall: 0.,
            sole: 0.,
            hips: 0.,
            clips,
            shape,
        };
        let stands = data.shape.bones.frames((&data.clips, stance, 0.), None, [0.; 3])?;
        data.sole = data.shape.depth(&data.skinned(&stands));
        (data.tall, data.hips) = (stands[data.head].w_axis.y, stands[0].w_axis.y);
        Ok((data, Look { pictures, faces }))
    }
    fn skinned(&self, frames: &[Mat4]) -> Vec<Mat4> {
        frames.iter().zip(&self.inverse_bind).map(|(m, b)| *m * *b).collect()
    }
}

/// The pictures of a fighter and the faces of every part.
pub struct Look {
    pub pictures: Vec<image::RgbaImage>,
    pub faces: Vec<Faces>,
}

impl Guest {
    /// The guest and what to draw, from the files of this game's pak.
    pub fn load(read: &dyn Fn(&str) -> Result<Vec<u8>>, id: usize, costume: usize) -> Result<(Self, Look)> {
        let fighter = roster::FIGHTERS.get(id).context("No such fighter")?;
        ensure!(costume < fighter.costumes, "No such costume");
        let file = roster::moves(id);
        let kit = Kit::parse(std::str::from_utf8(&read(&file)?)?).with_context(|| file.clone())?;
        let kit = Arc::new(kit);
        let stance = &kit.moves[&kit.actions[roster::IDLE]].clip;
        let (data, look) = Data::load(read, id, costume, stance)?;
        ensure!(
            kit.moves.values().all(|m| data.clips.last(&m.clip).is_some()),
            "{file} names a motion that is not there"
        );
        // The other game's arena holds them.
        let ground = roster::plain([-1e6, -1e6, 1e6, 1e6]);
        let mut fight = Fight::new(Mode::Versus, &vec![(id, kit); 2], &[], ground, 1998);
        fight.phase = Phase::Fight;
        let mut guest = Self {
            data: Arc::new(data),
            fight,
            health: 10000,
            victim: 10000,
            floor: 0.,
            previous: vec![],
            stun: 0,
            pose: 0,
            cpu: false,
            calls: vec![],
        };
        guest.reset(Vec3::ZERO, Vec3::X);
        Ok((guest, look))
    }

    pub fn id(&self) -> usize {
        self.me().id
    }
    /// The model, whose parts [`Player::armed`] chooses from.
    pub fn shape(&self) -> &Shape {
        &self.data.shape
    }
    pub fn rig(&self) -> Rig {
        self.data.rig.clone()
    }
    pub fn inverse_bind(&self) -> &[Mat4] {
        &self.data.inverse_bind
    }
    pub fn me(&self) -> &Player {
        &self.fight.players[0]
    }
    pub fn position(&self) -> Vec3 {
        world(self.me().pos, self.floor)
    }
    fn forward(&self) -> Vec3 {
        world(self.me().facing, 0.)
    }
    pub fn floor(&self) -> f32 {
        self.floor
    }
    pub fn motion(&self) -> String {
        format!("ehrgeiz_{:04x}", self.me().motion)
    }
    pub fn checksum(&self) -> u64 {
        u64::from(self.fight.hash()) << 32 | self.health as u64
    }
    pub fn set_cpu(&mut self, on: bool) {
        self.cpu = on;
    }
    /// They stand and may do as they please.
    pub fn free(&self) -> bool {
        self.health > 0 && self.stun == 0 && matches!(self.me().state, State::Free | State::Run)
    }
    pub fn shift(&mut self, d: Vec3) {
        for p in &mut self.fight.players {
            p.pos += flat(d);
        }
        self.floor += d.y;
    }
    pub fn set_floor(&mut self, y: f32) {
        self.floor = y;
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3) {
        let ahead = flat(forward).normalize_or(Vec2::X);
        for (p, pos) in self.fight.players.iter_mut().zip([flat(at), flat(at) + ahead * 2.]) {
            let new = Player::new(p.id, Arc::clone(&p.kit), p.team);
            *p = Player { hp: p.hp, gauge: p.gauge, held: p.held, pos, facing: ahead, ..new };
        }
        self.fight.players[1].facing = -ahead;
        self.fight.shots.clear();
        self.floor = at.y;
        self.previous.clear();
        self.calls.clear();
        self.stun = 0;
    }
    /// How long it takes, in ticks. The disc chooses the pose by its arena, here it is by the time of the fight.
    pub fn win(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        self.fight.sparks.clear();
        self.pose = self.fight.ticks as usize % 2;
        self.fight.players[0].action(State::Win, roster::IDLE);
        self.data.clips.last(self.victory()).unwrap_or_default() as u32 + 60
    }
    fn victory(&self) -> &'static str {
        roster::FIGHTERS[self.id()].win[self.pose]
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        for p in &mut self.fight.players {
            (p.hp, p.gauge) = (HEALTH, GAUGE);
        }
        self.fight.ticks = 0;
        self.fight.sparks.clear();
        // Two of them in one match do not think alike.
        self.fight.cpus = vec![Some(Cpu::new(1998 ^ (at.x * 1000.) as i32 as u32, 8)), None];
        self.pose(at, other - at);
    }

    /// Joint frames in the world: of the guest, or of the shadow while they throw it.
    fn joints(&self, i: usize) -> Vec<Mat4> {
        let (d, p) = (&self.data, &self.fight.players[i]);
        let m = p.current();
        let frame = f32::from(p.frame);
        let pose: Pose = match p.state {
            State::Win => (&d.clips, self.victory(), frame.min(d.clips.last(self.victory()).unwrap_or_default())),
            _ => (&d.clips, &m.clip, frame),
        };
        let from = p.kit.moves.get(&p.previous.0).filter(|_| p.age < 6);
        let from = from.map(|m| ((&d.clips, m.clip.as_str(), f32::from(p.previous.1)), f32::from(p.age + 1) / 7.));
        let look = [if p.beast() { 0. } else { p.look.x * 0.5 }, p.look.x * 0.75, p.look.y * 0.4];
        // Every clip was found at load.
        let frames = d.shape.bones.frames(pose, from, look);
        let frames = frames.unwrap_or_else(|_| vec![Mat4::IDENTITY; d.inverse_bind.len()]);
        let up = lift(d.shape.depth(&d.skinned(&frames)), d.sole);
        // The converter's fighters look along -Z.
        let turn = Mat4::from_rotation_y((-p.facing.x).atan2(-p.facing.y));
        let place = Mat4::from_translation(world(p.pos, self.floor + p.height + up)) * turn;
        frames.into_iter().map(|m| place * m).collect()
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.joints(0)
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.joints(1)
    }
    /// The joints that keep knees, elbows and the waist smooth, for a pose of another game.
    pub fn smooth(&self, pose: &mut [Mat4]) {
        for b in &self.data.between {
            let (from, to) = (turned(pose[b.from]), turned(pose[b.to]) * b.rest.inverse());
            let at = pose[b.joint].w_axis;
            pose[b.joint] = Mat4::from_quat(from.slerp(to, 0.5));
            pose[b.joint].w_axis = at;
        }
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    /// What flares up, and what flies, above their floor.
    pub fn sparks(&self) -> &[Spark] {
        &self.fight.sparks
    }
    pub fn shots(&self) -> &[Shot] {
        &self.fight.shots
    }
    fn hear(&mut self, events: Vec<Event>) {
        for event in events {
            let Event::Sound(number) = event else { continue };
            let all = roster::SOUNDS.iter().filter(|s| s.0 == number);
            self.calls.extend(all.map(|&(_, file, percent)| (file, f32::from(percent) / 50.)));
        }
    }

    /// The shadow does as the other does.
    fn mirror(&mut self, other: &View) {
        let s = &mut self.fight.players[1];
        s.pos = flat(other.position);
        s.facing = flat(other.forward).normalize_or(s.facing);
        s.hp = (other.health as f32 / POINT).ceil() as i32;
        // The head looks at a head: one as tall is ahead, not above.
        s.height = other.head.map_or(0., |h| h.y - self.floor - self.data.tall);
        let near = other.windup.as_ref().map(|w| &w.0).or(other.attack.as_ref());
        // A strike of its own with that height stands for theirs.
        let strike = near.and_then(|a| {
            let level = if matches!(a.level, Level::Low | Level::SpecialLow) { 2 } else { 1 };
            let meets = |id: &u16| s.kit.moves[id].hit.as_ref().is_some_and(|h| h.level == level);
            (0xe2..0xfd).filter_map(|a| s.kit.action(a)).find(meets)
        });
        let kit = Arc::clone(&s.kit);
        let motion = |a: usize| kit.action(a).unwrap_or(kit.actions[roster::IDLE]);
        (s.state, s.motion) = match strike {
            _ if other.down => (State::Down, motion(LIE)),
            _ if other.air => (State::Hop, motion(roster::JUMP)),
            Some(strike) => (State::Act, strike),
            _ if other.attacking => (State::Act, motion(roster::IDLE)),
            _ if other.crouch => (State::Free, motion(roster::GUARD[1])),
            _ => (State::Free, motion(roster::IDLE)),
        };
        (s.frame, s.lent) = (0, None);
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Stage) {
        self.previous = self.points();
        self.calls.clear();
        self.fade();
        self.mirror(other);
        let fights = phase == Stage::Fight && self.health > 0;
        let f = &mut self.fight;
        f.right = flat(axis).normalize_or(Vec2::X);
        if fights {
            f.ticks += 1;
        } else {
            f.shots.clear();
        }
        let stunned = self.stun > 0;
        let bits = match () {
            _ if !fights || stunned => 0,
            _ if self.cpu => {
                let [me, foe, ..] = &f.players[..] else { return };
                f.cpus[0].as_mut().map_or(0, |c| c.pad(me, foe, f.right))
            }
            _ => read(pad),
        };
        let (at, height) = (f.players[1].pos, f.players[1].height);
        let foe = (other.health > 0).then_some(at);
        let p = &mut f.players[0];
        if stunned {
            // The blow of another game holds as long as that game says.
            self.stun -= 1;
            p.frame = p.frame.min(p.current().frames.saturating_sub(2));
            if self.stun == 0 {
                p.free();
            }
        }
        if let Some(power) = p.act(bits, f.right, foe) {
            f.shots.push(Shot { owner: 0, pos: p.pos + p.facing * 0.7, way: p.facing, power, age: 0 });
        }
        p.watch(foe.map(|at| (at, height)));
        let mut events = vec![];
        f.follow_up(0, &mut events);
        let speed = roster::FIGHTERS[f.players[0].id].shot.1;
        f.shots.retain_mut(|s| {
            s.age += 1;
            s.pos += s.way * speed;
            s.age < 90
        });
        self.hear(events);
    }
    fn fade(&mut self) {
        self.fight.sparks.retain_mut(|s| {
            s.age += 1;
            s.age < 24
        });
    }

    fn points(&self) -> Vec<Vec3> {
        let pose = self.matrices();
        self.data.solid.iter().map(|(j, _)| pose[*j].w_axis.truncate()).collect()
    }
    fn solid(&self) -> Vec<Sweep> {
        let now = self.points();
        let old = if self.previous.len() == now.len() { &self.previous } else { &now };
        let all = old.iter().zip(&now).zip(&self.data.solid);
        all.map(|((from, to), (_, radius))| Sweep { from: *from, to: *to, radius: *radius }).collect()
    }
    /// What others bump into. The muzzle of a beast gives way, or its short reach would find nobody.
    pub fn body(&self) -> Vec<Sweep> {
        let muzzle = if self.me().beast() { 2 } else { 0 };
        self.solid().into_iter().skip(muzzle).map(|s| Sweep { from: s.to, ..s }).collect()
    }

    /// Reaches for somebody. A beast has no throws: its strike with those buttons is one like the others.
    fn grasps(&self) -> bool {
        let p = self.me();
        p.plays(&[roster::GRAB]) && p.kit.throw(roster::THROW).is_some()
    }
    /// The limb of a strike that is out now, from the middle of the body.
    fn limb(&self) -> Option<Sweep> {
        let p = self.me();
        let m = p.current();
        let hit = m.hit.as_ref().filter(|_| matches!(p.state, State::Act | State::Hop) && p.struck == 0)?;
        let limb = hit.reach.get(usize::from(p.frame).checked_sub(m.span[0].into())?)?;
        let mut to = p.facing * limb.z + p.facing.perp() * limb.x;
        if m.weapon {
            to += to.normalize_or(p.facing) * BLADE;
        }
        let y = self.floor + limb.y.max(0.) + p.height;
        Some(Sweep { from: world(p.pos, y), to: world(p.pos + to, y), radius: FIST })
    }
    /// What a blow does to one of a common weight, by this game's own reactions.
    fn attack(&self, name: String, hit: &Hit, volumes: Vec<Sweep>) -> Attack {
        let kit = &self.me().kit;
        let points = |v: i32| (v as f32 * POINT).round() as i32;
        let more = hit.damage * 3 / 2;
        let taken = |damage: i32, [open, down]: [u8; 2], percent: u8, blocked: bool| {
            let down = if down == 0 { hit.blow[4].max(5) } else { down };
            let row = 16 * usize::from(if open == 0 { down } else { open }) + usize::from(blocked);
            let id = kit.reactions.get(row).filter(|id| kit.moves.contains_key(id)).unwrap_or(&kit.reactions[0]);
            let m = &kit.moves[id];
            let speed = push(damage, blocked, m.falls, COMMON, percent);
            // The clip takes them back too, besides the push that wears off.
            let back = m.at(u16::MAX)[1].abs();
            let frames = f32::from(m.frames);
            let way = Impulse { speed: speed + 2. * back / frames, travel: speed * 12.5 + back };
            let rise = m.falls.then(|| self.data.clips.rise(&m.clip) / self.data.hips);
            (way, rise, u32::from(m.end()))
        };
        let blow = &hit.blow;
        let (way, rise, stun) = taken(hit.damage, [blow[3], blow[4]], blow[7], false);
        let (counter, worse, longer) = taken(more, [blow[5], blow[6]], blow[8], false);
        let (guarded, _, block) = taken(hit.damage, [blow[3], blow[4]], blow[7], true);
        Attack {
            name,
            level: match hit.level {
                0 => Level::High,
                2 => Level::Low,
                _ => Level::Mid,
            },
            damage: points(hit.damage),
            native_damage: hit.damage,
            impulses: Some([way, counter, guarded]),
            turn: None,
            limb: 0,
            kick: None,
            stun,
            knockdown: rise.is_some(),
            counter_knockdown: worse.is_some(),
            rise,
            counter_stun: longer,
            guard_stun: block,
            counter_damage: points(more),
            unblockable: hit.level == 3,
            volumes,
        }
    }
    /// What flies nearest to the other.
    fn nearest(&self) -> Option<usize> {
        let (f, to) = (&self.fight, self.fight.players[1].pos);
        let far = |i: &usize| f.shots[*i].pos.distance(to);
        (0..f.shots.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    fn flies(&self) -> Option<Attack> {
        let s = &self.fight.shots[self.nearest()?];
        let at = |pos: Vec2| world(pos, self.floor + FLIGHT);
        let from = at(s.pos - s.way * roster::FIGHTERS[self.id()].shot.1);
        // No guard stops it.
        Some(self.attack(SHOT.into(), &shock(s.power), vec![Sweep { from, to: at(s.pos), radius: FIST }]))
    }

    pub fn view(&self) -> View {
        let p = self.me();
        let m = p.current();
        let own = |volumes| m.hit.as_ref().map(|hit| self.attack(self.motion(), hit, volumes));
        let strikes = p.state == State::Act && m.hit.is_some() && !self.grasps();
        let live = self.limb().filter(|_| !self.grasps());
        let next = (strikes && p.frame < m.span[0]).then(|| u32::from(m.span[0] - p.frame));
        let [low, _] = p.body();
        View {
            position: self.position(),
            forward: self.forward(),
            health: self.health,
            crouch: p.ducks() || p.state == State::Block && m.low,
            guard: matches!(p.state, State::Free | State::Block),
            down: self.health == 0 || p.state == State::Down,
            air: p.height > 0. || p.state == State::Hurt && low > 0.25,
            attacking: p.state == State::Act && p.current().hit.is_some() && p.frame <= m.span[1],
            invulnerable: matches!(p.state, State::Rise | State::Throw(_) | State::Win),
            head: Some(self.matrices()[self.data.head].w_axis.truncate()),
            hurt: self.solid(),
            attack: live.and_then(|v| own(vec![v])).or_else(|| self.flies()),
            windup: next.and_then(|ticks| Some((own(vec![])?, ticks))),
        }
    }

    pub fn connected(&mut self, h: &Contact) {
        let at = h.point - Vec3::Y * self.floor;
        let trace = if h.blocked { Trace::Guard } else { Trace::Hit };
        self.fight.sparks.push(Spark { at, trace, power: h.attack.native_damage, age: 0 });
        let flew = h.attack.name == SHOT;
        let strength = if flew { 6 } else { self.me().current().hit.as_ref().map_or(2, |h| h.sound) };
        let sound = if h.blocked { roster::GUARDED } else { roster::CONTACT[usize::from(strength.clamp(2, 7)) - 2] };
        self.hear(vec![Event::Sound(sound)]);
        if let Some(i) = self.nearest().filter(|_| flew) {
            self.fight.shots.remove(i);
        }
        let p = &mut self.fight.players[0];
        if !flew {
            p.struck |= 2;
            p.landed |= !h.blocked;
        }
    }

    pub fn hit(&mut self, h: &Contact, source: &View) {
        let from = flat(source.position);
        let p = &mut self.fight.players[0];
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
        }
        p.hp = (self.health as f32 / POINT).ceil() as i32;
        if h.attack.level == Level::Ground && p.state == State::Down {
            return;
        }
        let level = match h.attack.level {
            Level::High => 0,
            Level::Mid => 1,
            _ => 2,
        };
        let damage = ((h.attack.damage as f32 / POINT) as i32).clamp(1, 40);
        // The kinds the disc's own blows of that height have.
        let [open, down] = [[1, 5], [10, SHOCK], [29, 34]][level];
        let falls = h.attack.knockdown || self.health == 0 || p.body()[0] > 0.25;
        let kind = if falls && !h.blocked { down } else { open };
        let crouches = p.ducks() || p.state == State::Block && p.current().low;
        let row = 16 * usize::from(kind) + 2 * side(p, from) + usize::from(h.blocked) + if crouches { 8 } else { 0 };
        let kit = Arc::clone(&p.kit);
        let motion = kit.reactions.get(row).copied().filter(|id| kit.moves.contains_key(id));
        let motion = motion.filter(|id| kit.moves[id].falls == (falls && !h.blocked));
        // Not every kind has a fall for every side.
        let falling = || (kit.reactions.iter().copied()).find(|id| kit.moves.get(id).is_some_and(|m| m.falls));
        let motion = motion.or_else(|| falling().filter(|_| falls)).unwrap_or(kit.reactions[0]);
        let away = (p.pos - from).normalize_or(-p.facing);
        p.start(if h.blocked { State::Block } else { State::Hurt }, motion);
        p.push = away * push(damage, h.blocked, falls, WEIGHT[p.id], 100);
        p.bruise = 0;
        let stun = if h.blocked { h.attack.guard_stun } else { h.attack.stun };
        self.stun = if falls && !h.blocked { 0 } else { stun.clamp(3, 75) };
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.pose(v.position, v.forward);
        let p = &mut self.fight.players[0];
        p.hp = (v.health as f32 / POINT).ceil() as i32;
        if v.health <= 0 || v.down {
            p.action(State::Down, LIE);
            // Lying already, not on the way there.
            (p.frame, p.stun, p.previous) = (p.current().frames, 44, (p.motion, p.current().frames));
        }
    }

    pub fn grab(&self, other: &View) -> Option<Grab> {
        let near = self.me().pos.distance(flat(other.position)) < GRASP;
        let at = other.hurt.first()?.to;
        (self.grasps() && self.limb().is_some() && near).then(|| Grab {
            name: "ehrgeiz_throw".into(),
            low: false,
            volumes: vec![Sweep { from: at, to: at, radius: 0.3 }],
        })
    }
    pub fn begin_grab(&mut self, other: &View) {
        self.victim = other.health;
        self.fight.grab(0, 1);
    }
    /// `escape`: the other presses a button. True when it is over: the other lies, or got away.
    pub fn step_grab(&mut self, escape: bool) -> bool {
        self.calls.clear();
        self.fade();
        let f = &mut self.fight;
        let struggle = if escape { HIGH } else { 0 };
        if f.players[0].age == 0 {
            // A button held since before does not count.
            f.players[1].held = struggle;
        }
        // Count what this tick takes.
        f.players[1].hp = HEALTH;
        let mut events = vec![];
        for (i, pad) in [0, struggle].into_iter().enumerate() {
            let at = f.players[1 - i].pos;
            f.players[i].act(pad, f.right, Some(at));
            f.follow_up(i, &mut events);
        }
        f.throws(&mut events);
        let taken = HEALTH - f.players[1].hp;
        if taken > 0 {
            events.push(Event::Sound(roster::CONTACT[4]));
        }
        self.victim = (self.victim - (taken as f32 * POINT).round() as i32).max(0);
        self.hear(events);
        !matches!(self.fight.players[1].state, State::Held(_))
    }
    pub fn victim(&self) -> View {
        let p = &self.fight.players[1];
        let head = self.partner_pose()[self.data.head].w_axis.truncate();
        View {
            health: self.victim,
            position: world(p.pos, self.floor),
            forward: world(p.facing, 0.),
            down: p.state == State::Down,
            head: Some(head),
            ..View::default()
        }
    }
}

/// What a blow of a special does. No guard stops it.
pub(super) fn shock(power: i32) -> Hit {
    let mut blow = [0; 17];
    (blow[4], blow[7], blow[8], blow[9]) = (SHOCK, 45, 45, 45);
    Hit { level: 3, damage: power, sound: 6, round: 0, blow, reach: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_pak_common::versus::{body_overlap, contacts};
    use std::path::Path;

    fn step(g: &mut [Guest; 2], pads: [Pad; 2]) {
        let seen = [g[0].view(), g[1].view()];
        for i in 0..2 {
            g[i].step(pads[i], &seen[1 - i], Vec3::X, Stage::Fight);
        }
        let seen = [g[0].view(), g[1].view()];
        for h in contacts([&seen[0], &seen[1]]) {
            g[h.attacker].connected(&h);
            g[1 - h.attacker].hit(&h, &seen[h.attacker]);
        }
        let by = Vec3::X * body_overlap(&g[0].body(), &g[1].body(), Vec3::X) / 2.;
        g[0].shift(-by);
        g[1].shift(by);
    }
    fn place(g: &mut [Guest; 2], apart: f32) {
        let at = [Vec3::X * -apart / 2., Vec3::X * apart / 2.];
        (0..2).for_each(|i| g[i].reset(at[i], at[1 - i]));
    }

    /// `EHRGEIZ_ASSETS`: the assets of a built pak. Everybody stands, strikes, shoots, throws, falls and wins.
    #[test]
    fn everybody_fights_as_a_guest() {
        let Some(root) = std::env::var_os("EHRGEIZ_ASSETS") else { return };
        std::thread::scope(|scope| {
            for part in 0..6 {
                let root = Path::new(&root);
                scope.spawn(move || roster::ORDER.iter().skip(part).step_by(6).for_each(|id| fights(root, *id)));
            }
        });
    }
    fn fights(root: &Path, id: usize) {
        let read = |name: &str| std::fs::read(root.join(name)).with_context(|| name.to_owned());
        for costume in 0..roster::FIGHTERS[id].costumes {
            let who = format!("{} {costume}", roster::FIGHTERS[id].name);
            let me = Guest::load(&read, id, costume).unwrap().0;
            let mut g = [me.clone(), me];
            let rig = g[0].rig();
            let slot = |j| rig.slot(j).unwrap();
            let bone = |j| rig.bind[slot(j)].w_axis.truncate();
            let [hips, head, foot] = [Joint::Hips, Joint::Head, Joint::FootL].map(bone);
            assert!(head.y - hips.y > 0.25 && foot.y - hips.y < -0.5, "{who}: head {head}, hips {hips}, foot {foot}");
            assert!(bone(Joint::HandL).x > 0.05 && bone(Joint::HandR).x < -0.05, "{who}: hands");
            // As they stand it is the rest pose again, only bent.
            place(&mut g, 2.4);
            (0..40).for_each(|_| step(&mut g, [Pad::default(); 2]));
            let stands = g[0].matrices();
            for joint in [Joint::Hips, Joint::Chest, Joint::Head, Joint::FootL, Joint::FootR] {
                let i = slot(joint);
                let turn = turned(stands[i]) * turned(rig.bind[i]).inverse();
                let up = (turn * Vec3::Y).angle_between(Vec3::Y).to_degrees();
                let front = turn * Vec3::NEG_Z;
                eprintln!("{who}: {joint:?} is {up:.0} off, looks along {front:.2}");
                // (beasts go on all fours)
                assert!(
                    g[0].me().beast() || up < 60. && front.x > 0.,
                    "{who}: {joint:?} is {up} off, looks along {front}"
                );
            }
            let low = [Joint::FootL, Joint::FootR].map(|j| stands[slot(j)].w_axis.y);
            assert!(low.iter().all(|y| (0.0..0.35).contains(y)), "{who}: feet at {low:?}");

            // Each button alone does what it does in a fight of this game's own.
            let mut count = [0; 3];
            for (buttons, down) in [(2, false), (4, false), (2, true), (4, true)] {
                for apart in (8..24).map(|d| d as f32 / 10.) {
                    place(&mut g, apart);
                    let mut own = g[0].fight.clone();
                    own.cpus = vec![None, None];
                    own.players[1].pos = flat(g[1].position());
                    for t in 0..90 {
                        let pad = Pad { buttons: if t == 20 { buttons } else { 0 }, down, ..Pad::default() };
                        step(&mut g, [pad, Pad::default()]);
                        own.tick(&[super::read(pad), 0]);
                    }
                    let harm = ((10000 - g[1].health) as f32 / POINT).round() as i32;
                    let native = HEALTH - own.players[1].hp;
                    count[0] += 1;
                    count[1] += i32::from(harm > 0);
                    if harm != native {
                        eprintln!("{who}: {buttons} down {down} at {apart}: {harm}, natively {native}");
                        count[2] += 1;
                    }
                }
            }
            eprintln!("{who}: {count:?} tried, hit, different");
            assert!(count[1] > 8 && count[2] < 13, "{who}: {count:?}");

            // What flies reaches them far away.
            place(&mut g, 6.);
            let mut flew = false;
            for t in 0..240 {
                step(&mut g, [Pad { buttons: if t < 60 { 8 } else { 0 }, ..Pad::default() }, Pad::default()]);
                flew |= !g[0].shots().is_empty();
            }
            eprintln!("{who}: flew {flew}, a shot took {}", 10000 - g[1].health);
            assert_eq!(flew, g[1].health < 10000, "{who}");

            // A throw: the other sees it through and lies, or gets away.
            for escape in [false, true] {
                place(&mut g, 1.);
                let mut thrown = 0;
                for t in 0..600 {
                    let pad = Pad { buttons: if t % 40 == 20 { 7 } else { 1 }, ..Pad::default() };
                    if thrown == 0 {
                        step(&mut g, [pad, Pad::default()]);
                        let other = g[1].view();
                        if g[0].grab(&other).is_some_and(|grab| grab.touches(&other)) {
                            g[0].begin_grab(&other);
                            thrown = 1;
                        }
                    } else if g[0].step_grab(escape && t % 8 == 0) {
                        break;
                    } else {
                        thrown += 1;
                        assert!(g[0].partner_pose().iter().all(|m| m.is_finite()));
                    }
                }
                let v = g[0].victim();
                eprintln!("{who}: threw for {thrown} ticks, escape {escape}, took {}", 10000 - v.health);
                if g[0].me().beast() {
                    assert_eq!(thrown, 0, "{who}");
                    continue;
                }
                // (Koji's throw from the front only shoves)
                let harms = !escape && id != 14;
                assert!((1..590).contains(&thrown) && (v.health < 10000) == harms, "{who}: {thrown} {}", v.health);
                g[1].release(&v);
                let own = g[0].view();
                g[0].release(&own);
                for _ in 0..200 {
                    step(&mut g, [Pad::default(); 2]);
                }
                assert!(g.iter().all(Guest::free), "{who} does not get up");
            }
            place(&mut g, 2.4);
            let shows = g[0].win(Vec3::ZERO, Vec3::X);
            assert!((60..900).contains(&shows), "{who}: {shows}");

            // Two computers go at it, and it is all the same again.
            let ends = [0; 2].map(|_| {
                place(&mut g, 2.4);
                g.iter_mut().for_each(|g| g.set_cpu(true));
                (0..2400).for_each(|_| step(&mut g, [Pad::default(); 2]));
                g.iter_mut().for_each(|g| g.set_cpu(false));
                [g[0].checksum(), g[1].checksum()]
            });
            assert_eq!(ends[0], ends[1], "{who}");
            eprintln!("{who}: computers left {} and {}", g[0].health, g[1].health);
            assert!(g[0].health + g[1].health < 18000, "{who}: computers do not fight");
        }
    }
}
