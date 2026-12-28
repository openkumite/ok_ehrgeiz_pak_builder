//! The 3D picture: one arena and two fighters are loaded at a time.
use crate::{
    fight::{Action, Fight, Phase, Player, Way},
    model::Model,
    roster::{self, ARENAS, FIGHTERS},
};
use anyhow::{Context, Result};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::scene::{self, Light, Scene, Shadow};

/// Metres in an arena's unit: its fence then reaches a fighter's head.
pub const ARENA_SCALE: f32 = 4.;

#[derive(Default)]
pub struct View([Option<Model>; 3]);

/// The clip an action shows, and its time in it.
fn clip(p: &Player, action: Action, frame: u16) -> (&'static str, f32, bool) {
    let f = &FIGHTERS[p.id];
    let m = f.moves;
    let (name, looped) = match action {
        Action::Idle => (m.idle, true),
        Action::Walk(Way::Forward) => (m.forward, true),
        Action::Walk(Way::Back) => (m.back, true),
        Action::Walk(Way::Left) => (m.left, true),
        Action::Walk(Way::Right) => (m.right, true),
        Action::Guard => (m.guard, false),
        Action::Jump => (m.jump, false),
        Action::Strike(n) => (f.strikes[n].clip, false),
        Action::Hurt { low: false } => (m.hurt, false),
        Action::Hurt { low: true } => (m.gut, false),
        Action::Down => (m.fall, false),
        Action::Rise => (m.rise, false),
        Action::Win => (f.win.unwrap_or(m.idle), f.win.is_none()),
    };
    (name, f32::from(frame) / 60., looped)
}

impl View {
    fn load(&mut self, slot: usize, file: &str) -> Result<&Model> {
        let entry = &mut self.0[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            // The old meshes go first: the new ones have the same numbers.
            *entry = None;
            *entry = Some(Model::load(file, slot as u32, ARENA_SCALE)?);
        }
        entry.as_ref().context("no model")
    }

    fn fighter(&mut self, slot: usize, costume: usize, p: &Player) -> Result<()> {
        let m = self.load(slot, &roster::model(p.id, costume))?;
        let find = |(name, time, looped): (&str, f32, bool)| -> Result<(usize, f32)> {
            let i = m.clip(name)?;
            let length = m.clips[i].seconds.max(1. / 60.);
            Ok((i, if looped { time % length } else { time.min(length) }))
        };
        let from = if p.frame < 6 {
            let (i, time) = find(clip(p, p.previous.0, p.previous.1))?;
            Some((i, time, f32::from(p.frame + 1) / 7.))
        } else {
            None
        };
        // The converter's fighters look along -Z.
        let turn = Mat4::from_rotation_y((-p.facing.x).atan2(-p.facing.y));
        let place = Mat4::from_translation(Vec3::new(p.pos.x, 0., p.pos.y)) * turn;
        m.pose(place, find(clip(p, p.action, p.frame))?, from)
    }

    fn show(&self, eye: Vec3, aim: Vec3, around: Option<[Vec2; 2]>, tick: u32) -> Scene {
        let mut s = Scene::new(eye.into(), aim.into(), 0.64);
        s.background = Some([6, 7, 12]);
        s.tick = tick;
        s.ambient = [0.72; 3];
        let toward = [0.3, 0.85, 0.42];
        s.lights[0] = Light { toward, color: [0.42, 0.40, 0.37] };
        s.lights[1] = Light { toward: [-0.6, 0.4, -0.65], color: [0.16, 0.18, 0.24] };
        s.shadow = around.map(|at| Shadow { toward, floor: 0., alpha: 0.55, around: at.map(|p| [p.x, 0., p.y]) });
        for m in self.0.iter().take(if around.is_some() { 3 } else { 1 }).flatten() {
            s.meshes.extend(m.meshes());
        }
        s
    }

    /// `front`: both fighters turn to the camera, for the selection.
    pub fn fight(&mut self, f: &Fight, arena: usize, costumes: [usize; 2], aspect: f32, front: bool) -> Result<()> {
        self.load(0, ARENAS[arena].file)?;
        let right = f.right();
        let mut players = f.players;
        if front {
            for p in &mut players {
                p.facing = right.perp();
            }
        }
        for (i, p) in players.iter().enumerate() {
            self.fighter(i + 1, costumes[i], p)?;
        }
        let at = players.map(|p| p.pos);
        let mid = (at[0] + at[1]) * 0.5;
        let gap = at[0].distance(at[1]);
        let intro = if let Phase::Ready(n) = f.phase { (f32::from(n) / 90.).powi(2) } else { 0. };
        let distance = ((gap + 2.) / (aspect * 0.66)).max(3.6) + intro * 1.5;
        let to_eye = Vec2::from_angle(intro * 0.6).rotate(right.perp());
        let eye = mid + to_eye * distance;
        let mut scene =
            self.show(Vec3::new(eye.x, 1.35 + intro, eye.y), Vec3::new(mid.x, 0.88, mid.y), Some(at), f.ticks);
        // Not the railing in front of the fighters. The floor in the picture begins farther than 2.8 m.
        scene.clip[0] = (distance - 0.9).min(2.8);
        if let Some((p, blocked, age)) = f.spark {
            let light = Vec3::from(if blocked { [0.3, 0.6, 1.] } else { [1., 0.6, 0.2] });
            let fade = (1. - f32::from(age) / 10.).max(0.);
            scene.flash = Some(((light * fade * fade * 2.).into(), [p.x, 1.1, p.y]));
            scene.flash_radius = 1.2;
        }
        scene::show(Some(scene));
        Ok(())
    }

    /// The arena alone, from a camera that goes round it.
    pub fn arena(&mut self, arena: usize, tick: u32) -> Result<()> {
        self.load(0, ARENAS[arena].file)?;
        let [low, high] = crate::floor(arena);
        let (mid, half) = ((low + high) * 0.5, (high - low) * 0.5);
        // From inside, as some arenas have walls all around.
        let way = Vec2::from_angle(tick as f32 * 0.004 + 1.) * half * 0.9;
        let (eye, aim) = (mid + way, mid - way);
        let scene = self.show(Vec3::new(eye.x, 2., eye.y), Vec3::new(aim.x, 0.7, aim.y), None, tick);
        scene::show(Some(scene));
        Ok(())
    }
}
