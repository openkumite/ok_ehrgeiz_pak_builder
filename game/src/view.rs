//! The 3D picture: one arena and up to four fighters are loaded at a time.
use crate::{
    fight::{Fight, Mode, Phase, Player, READY, State, Trace},
    model::{Clips, Model, Pose},
    roster::{self, ARENAS},
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3, Vec4};
use kumite_sdk::scene::{self, Filter, Light, Scene, Shadow, Surface, Vertex};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    f32::consts::TAU,
};

/// Metres in an arena's unit: its fence then reaches a fighter's head.
const ARENA_SCALE: f32 = 4.096;
const FOV: f32 = 0.64;

#[derive(Default)]
pub struct View {
    /// The arena, then the fighters.
    models: [Option<Model>; 5],
    /// The file of what surrounds the arena.
    sky: &'static str,
    clips: BTreeMap<usize, Clips>,
    eased: Option<Eased>,
}

/// What the camera looks at and its distance, on their way to where they should be.
#[derive(Clone, Copy)]
pub struct Eased {
    pub at: Vec4,
    speed: Vec4,
    tick: u32,
}
impl Eased {
    pub fn new(at: Vec4, tick: u32) -> Self {
        Self { at, speed: Vec4::ZERO, tick }
    }
    /// As fast as the original's camera moves and gathers speed in a tick, in metres.
    pub fn follow(mut self, to: Vec4, tick: u32) -> Self {
        const SPEED: Vec4 = Vec4::new(0.075, 0.075, 0.075, 0.38);
        const GAIN: Vec4 = Vec4::new(0.018, 0.018, 0.018, 0.14);
        let Some(ticks @ 0..=30) = tick.checked_sub(self.tick) else { return Self::new(to, tick) };
        for _ in 0..ticks {
            let wish = ((to - self.at) * 0.12).clamp(-SPEED, SPEED);
            self.speed += (wish - self.speed).clamp(-GAIN, GAIN);
            self.at += self.speed;
        }
        Self { tick, ..self }
    }
}

/// Where the camera is and what it looks at.
#[derive(Clone, Copy)]
pub struct Camera {
    eye: Vec3,
    aim: Vec3,
}
impl Camera {
    /// The place of a point in a picture of that size, and how many pixels a metre there takes.
    pub fn project(&self, at: Vec3, [w, h]: [f32; 2]) -> Option<([f32; 2], f32)> {
        let forward = (self.aim - self.eye).normalize_or(Vec3::NEG_Z);
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let spot = at - self.eye;
        let depth = spot.dot(forward);
        let metre = h / (2. * depth * (FOV * 0.5).tan());
        let up = right.cross(forward);
        (depth > 0.2).then(|| ([w * 0.5 + spot.dot(right) * metre, h * 0.5 - spot.dot(up) * metre], metre))
    }
}

impl View {
    fn load(&mut self, slot: usize, file: &str, level: f32) -> Result<()> {
        let entry = &mut self.models[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            // The old meshes go first: the new ones have the same numbers.
            *entry = None;
            let surface = if slot == 0 { Surface::Scenery } else { Surface::Actor };
            *entry = Some(Model::load(file, slot as u32, ARENA_SCALE, level, surface)?);
        }
        Ok(())
    }

    /// A wall far around the arena, with a picture that repeats.
    fn surround(&mut self, arena: usize) -> Result<()> {
        const NUMBER: u32 = 9 * 128;
        const FAR: f32 = 30.;
        const STEPS: u32 = 96;
        let Some((files, round)) = ARENAS[arena].sky else { return Ok(()) };
        if self.sky == files[0] {
            return Ok(());
        }
        let parts = files.iter().map(|f| crate::png(&crate::read(f)?)).collect::<Result<Vec<_>>>()?;
        let (wide, high) = (parts.iter().map(|p| p.width()).sum(), parts[0].height());
        let mut all = image::RgbaImage::new(wide, high);
        let mut x = 0;
        for part in &parts {
            image::imageops::replace(&mut all, part, x, 0);
            x += i64::from(part.width());
        }
        ensure!(scene::material(NUMBER, [wide, high], Filter::Smooth, &all), "sky texture");
        let around = TAU * FAR / f32::from(round);
        let tall = around * high as f32 / wide as f32;
        let mid = ARENAS[arena].ground.middle();
        let vertex = |i: u32| {
            let part = (i / 2) as f32 / STEPS as f32;
            let at = mid + Vec2::from_angle(part * TAU) * FAR;
            let top = i % 2 == 1;
            Vertex {
                pos: [at.x, if top { tall - 7. } else { -7. }, at.y],
                uv: [part * f32::from(round), if top { 0.01 } else { 0.99 }],
                color: [1.; 4],
                material: [0.; 4],
                normal: [0., 1., 0., 0.],
            }
        };
        let vertices: Vec<_> = (0..STEPS * 2 + 2).map(vertex).collect();
        // Seen from inside whichever way that is round.
        let faces = |i: u32| [0, 1, 2, 2, 1, 3, 0, 2, 1, 1, 2, 3].map(|k| i * 2 + k);
        let indices: Vec<u32> = (0..STEPS).flat_map(faces).collect();
        ensure!(scene::mesh(NUMBER, NUMBER, Surface::Scenery, false, &vertices, &indices), "sky mesh");
        self.sky = files[0];
        Ok(())
    }

    fn fighter(&self, slot: usize, p: &Player, arena: usize) -> Result<()> {
        let m = self.models[slot].as_ref().context("no model")?;
        let own = &self.clips[&p.id];
        let current = p.current();
        let frame = f32::from(p.frame);
        let win = roster::win(p.id, arena);
        let pose: Pose = match &p.lent {
            _ if p.state == State::Win => (own, win, frame.min(own.last(win).unwrap_or_default())),
            Some((id, _)) => (&self.clips[id], &current.clip, frame),
            _ => (own, &current.clip, frame),
        };
        // A thrower's clip is not among the fighter's own.
        let from = p.kit.moves.get(&p.previous.0).filter(|_| p.age < 6);
        let from = from.map(|m| ((own, m.clip.as_str(), f32::from(p.previous.1)), f32::from(p.age + 1) / 7.));
        // The converter's fighters look along -Z.
        let turn = Mat4::from_rotation_y((-p.facing.x).atan2(-p.facing.y));
        let place = Mat4::from_translation(Vec3::new(p.pos.x, p.height, p.pos.y)) * turn;
        // The chest takes half of the turn, the head a quarter more. A beast stands on what its chest carries.
        let look = [if p.beast() { 0. } else { p.look.x * 0.5 }, p.look.x * 0.75, p.look.y * 0.4];
        m.pose(place, pose, from, look)
    }

    fn show(&self, camera: Camera, arena: usize, players: &[Player], there: usize, open: bool, tick: u32) -> Scene {
        let mut s = Scene::new(camera.eye.into(), camera.aim.into(), FOV);
        s.background = Some([0, 0, 0]);
        s.tick = tick;
        s.ambient = [0.8; 3];
        let toward = [0.3, 0.85, 0.42];
        s.lights[0] = Light { toward, color: [0.40, 0.38, 0.36] };
        s.lights[1] = Light { toward: [-0.6, 0.4, -0.65], color: [0.16, 0.18, 0.24] };
        if let [first, .., last] = players {
            // The shadow covers what lies around the two farthest corners.
            let start = [first.pos, last.pos];
            let [low, high] = players.iter().fold(start, |[l, h], p| [l.min(p.pos), h.max(p.pos)]);
            let around = [low, high].map(|p| [p.x, 0., p.y]);
            s.shadow = Some(Shadow { toward, floor: 0., alpha: 0.55, around });
        }
        if ARENAS[arena].sky.is_some() {
            s.meshes.push(9 * 128);
        }
        s.meshes.extend(self.models[0].iter().flat_map(|m| m.meshes(open)));
        for (m, p) in self.models[1..5].iter().zip(players).take(there) {
            s.meshes.extend(m.iter().flat_map(|m| m.meshes(p.armed)));
        }
        s
    }

    pub fn fight(&mut self, f: &Fight, arena: usize, costumes: &[usize], arcade: bool, aspect: f32) -> Result<Camera> {
        self.load(0, &roster::arena_file(arena, arcade), ARENAS[arena].level)?;
        self.surround(arena)?;
        let players = &f.players;
        self.clips.retain(|id, _| players.iter().any(|p| p.id == *id));
        for (i, p) in players.iter().enumerate() {
            let file = roster::model(p.id, costumes[i]);
            self.load(i + 1, &file, 0.)?;
            if let Entry::Vacant(new) = self.clips.entry(p.id) {
                new.insert(Clips::load(&roster::motions(p.id))?);
            }
            let stance = &p.kit.moves[&p.kit.actions[roster::IDLE]].clip;
            if let Some(m) = self.models[i + 1].as_mut().filter(|m| m.sole.is_none()) {
                m.stand((&self.clips[&p.id], stance, 0.))?;
            }
        }
        for (i, p) in players.iter().enumerate() {
            self.fighter(i + 1, p, arena)?;
        }
        // Whoever is out no longer holds the camera, unless nobody is left.
        let alive = players.iter().filter(|p| p.hp > 0 || f.mode == Mode::Versus);
        let alive: Vec<Vec2> = alive.map(|p| p.pos).collect();
        let at = if alive.is_empty() { players.iter().map(|p| p.pos).collect() } else { alive };
        let span = |axis: Vec2| {
            let along = at.iter().map(|p| p.dot(axis));
            (along.clone().fold(f32::MAX, f32::min), along.fold(f32::MIN, f32::max))
        };
        let right = f.right;
        let ((left, end), (far, near)) = (span(right), span(right.perp()));
        let mid = right * (left + end) * 0.5 + right.perp() * (far + near) * 0.5;
        // Only before the first round it comes from afar.
        let intro = match f.phase {
            Phase::Ready(n) if f.wins.iter().all(|w| *w == 0) => (f32::from(n) / f32::from(READY)).powi(2),
            _ => 0.,
        };
        let top = players.iter().map(|p| p.height).fold(0., f32::max);
        // It stays clear of the nearest.
        let depth = (near - far) * 0.5;
        // As measured on the original, which shows at least 4.5 metres across.
        let wide = 2. * (FOV * 0.5).tan() * aspect.min(4. / 3.);
        let distance = depth + ((end - left + 2.74) / wide).max(5.) + intro * 7. + top * 0.8;
        let to = Vec3::new(mid.x, 1.2 + top * 0.4, mid.y).extend(distance);
        let eased = match self.eased {
            Some(last) if !matches!(f.phase, Phase::Ready(_)) => last.follow(to, f.ticks),
            _ => Eased::new(to, f.ticks),
        };
        self.eased = Some(eased);
        let (aim, distance) = (eased.at.truncate(), eased.at.w);
        let down = ARENAS[arena].tilt;
        let back = Vec2::from_angle(intro * 0.5).rotate(right.perp()) * distance * (1. - down * down).sqrt();
        let camera = match f.showing() {
            Some((show, tick)) => {
                let [eye, aim] = show.camera(tick);
                Camera { eye, aim }
            }
            None => Camera { eye: aim + Vec3::new(back.x, distance * down, back.y), aim },
        };
        if let Some(m) = &mut self.models[0] {
            m.play(f.ticks)?;
            m.face(camera.eye)?;
        }
        // The winner is alone, and gone in the end.
        let there = match f.showing() {
            Some((show, tick)) => usize::from(show.place(tick).is_some()),
            None => players.len(),
        };
        let mut scene = self.show(camera, arena, players, there, f.showing().is_some(), f.ticks);
        scene.clip = [0.3, 80.];
        let light = |color: [f32; 3], age: f32| (Vec3::from(color) * (1. - age / 10.).max(0.).powi(2) * 2.).into();
        if let Some(s) = f.sparks.iter().rev().find(|s| matches!(s.trace, Trace::Hit | Trace::Guard) && s.age < 10) {
            let color = if s.trace == Trace::Guard { [0.3, 0.6, 1.] } else { [1., 0.6, 0.2] };
            scene.flash = Some((light(color, s.age.into()), s.at.into()));
            scene.flash_radius = 1.2;
        } else if let Some(s) = f.shots.first() {
            scene.flash = Some((light([0.4, 0.7, 1.], 2.), [s.pos.x, 1.1, s.pos.y]));
            scene.flash_radius = 1.6;
        }
        scene::show(Some(scene));
        Ok(camera)
    }

    /// Nothing behind the menus.
    pub fn rest(&self) {
        scene::show(None);
    }
}
