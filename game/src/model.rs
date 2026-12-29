//! The converter's GLBs in OpenKumite's scene: a fighter's vertex follows one joint, an arena stands still.
use crate::roster::Motion;
use anyhow::{Context, Result, bail, ensure};
use glam::{EulerRot, Mat4, Quat, Vec3};
use gltf::scene::Node;
use kumite_sdk::scene::{self, Filter, Surface, Vertex};
use std::{
    collections::{BTreeSet, HashMap},
    f32::consts::TAU,
};

#[derive(Clone, Copy)]
pub struct Local {
    pub t: Vec3,
    pub r: Quat,
}

/// A fighter's motions, sampled from the packed file: see the builder's `motions.rs`.
pub struct Clips {
    data: Vec<u8>,
    /// Last frame and where the channels are.
    list: HashMap<String, (u8, Vec<Channel>)>,
}

struct Channel {
    node: usize,
    rotation: bool,
    count: usize,
    at: usize,
}

impl Clips {
    pub fn load(file: &str) -> Result<Self> {
        Self::parse(crate::read(file)?).with_context(|| file.to_owned())
    }

    pub fn parse(data: Vec<u8>) -> Result<Self> {
        let mut list = HashMap::new();
        let mut at = 0;
        while at < data.len() {
            let head = data.get(at..at + 18).context("clip head")?;
            let name = std::str::from_utf8(&head[..16])?.trim_end().to_owned();
            let (last, count) = (head[16], head[17]);
            at += 18;
            let mut channels = vec![];
            for _ in 0..count {
                let &[node, rotation, keys] = data.get(at..at + 3).context("channel head")? else { bail!("channel") };
                let (rotation, keys) = (rotation != 0, usize::from(keys));
                ensure!(keys > 0, "empty channel");
                channels.push(Channel { node: node.into(), rotation, count: keys, at: at + 3 });
                at += 3 + keys + keys * if rotation { 8 } else { 12 };
            }
            ensure!(at <= data.len(), "clip data ends early");
            list.insert(name, (last, channels));
        }
        Ok(Self { data, list })
    }

    /// How far above its first place a clip lifts the body, in metres.
    pub fn rise(&self, name: &str) -> f32 {
        let body = self.list.get(name).and_then(|c| c.1.iter().find(|c| c.node == 0 && !c.rotation));
        body.map_or(0., |c| (0..c.count).map(|i| self.key(c, i).t.y).fold(0., f32::max) - self.key(c, 0).t.y)
    }

    pub fn last(&self, name: &str) -> Option<f32> {
        self.list.get(name).map(|c| f32::from(c.0))
    }

    fn key(&self, c: &Channel, i: usize) -> Local {
        if c.rotation {
            let b = &self.data[c.at + c.count + 8 * i..][..8];
            let v = |k: usize| f32::from(i16::from_le_bytes([b[2 * k], b[2 * k + 1]]));
            Local { r: Quat::from_xyzw(v(0), v(1), v(2), v(3)).normalize(), t: Vec3::ZERO }
        } else {
            let b = &self.data[c.at + c.count + 12 * i..][..12];
            let v = |k: usize| f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]);
            Local { t: Vec3::new(v(0), v(1), v(2)), r: Quat::IDENTITY }
        }
    }

    fn sample(&self, name: &str, frame: f32, local: &mut [Local]) -> Result<()> {
        let (_, channels) = self.list.get(name).with_context(|| format!("no clip {name}"))?;
        for c in channels {
            let times = &self.data[c.at..][..c.count];
            let j = times.partition_point(|&t| f32::from(t) <= frame).min(c.count - 1);
            let i = j.saturating_sub(1);
            let (from, to) = (f32::from(times[i]), f32::from(times[j]));
            let f = if i == j { 0. } else { ((frame - from) / (to - from)).clamp(0., 1.) };
            let (a, b) = (self.key(c, i), self.key(c, j));
            // A thrown fighter follows the thrower's clip, which can have joints it lacks.
            let Some(l) = local.get_mut(c.node) else { continue };
            if c.rotation {
                l.r = a.r.lerp(b.r, f);
            } else {
                l.t = a.t.lerp(b.t, f);
            }
        }
        Ok(())
    }
}

/// A clip, the frame, and whose clips they are.
pub type Pose<'a> = (&'a Clips, &'a str, f32);

pub struct Part {
    mesh: u32,
    /// 0 is white, then the pictures of the file.
    material: u32,
    pub points: Vec<Vertex>,
    pub joints: Vec<usize>,
    /// Shown only while the fighter uses a weapon, or only while it does not. A door is shown only while it is shut.
    pub weapon: Option<bool>,
    /// Has the legs, unlike a sword at rest.
    feet: bool,
    drive: Option<Drive>,
    /// What changes on its texture during a fight, as the disc has it: see the converter's docs. And its rows.
    change: Option<(Change, u32)>,
    /// Its points at rest, if either changes them.
    rest: Vec<Vertex>,
}
impl Part {
    /// Whether one of its faces is seen from the front.
    pub fn faces(&self, t: [u32; 3], eye: Vec3) -> bool {
        let [a, b, c] = t.map(|i| Vec3::from(self.points[i as usize].pos));
        (b - a).cross(c - a).dot(eye - a) > 0.
    }
    pub fn picture(&self) -> Option<usize> {
        self.material.checked_sub(1).map(|i| i as usize)
    }
    fn alive(&self) -> bool {
        self.drive.is_some() || self.change.is_some()
    }
}

/// What moves a part of an arena, in metres.
pub struct Drive {
    pub how: Vec<Motion>,
    /// Where its joint stands, and its middle.
    pub joint: Vec3,
    pub middle: Vec3,
}
impl Drive {
    pub fn new(how: Vec<Motion>, joint: Vec3, points: impl Iterator<Item = Vec3>) -> Self {
        let (low, high) = points.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        Self { how, joint, middle: (low + high) * 0.5 }
    }

    /// `scale`: metres in the model's unit.
    pub fn at(&self, tick: u32, scale: f32) -> Mat4 {
        let (mut shift, mut turn) = (Vec3::ZERO, Quat::IDENTITY);
        for how in &self.how {
            match *how {
                Motion::Pass(way, middle) => {
                    let way = Vec3::from(way) * scale;
                    let rest = (self.middle - Vec3::from(middle) * scale).dot(way) / way.length_squared();
                    let now = (rest + (tick % 256) as f32 / 256. + 0.5).rem_euclid(1.) - 0.5;
                    shift += way * (now - rest);
                }
                Motion::Turn(pace) => {
                    let [x, y, z] = pace.map(|v| (v * (tick % 4096) as f32).rem_euclid(4096.) / 4096. * TAU);
                    turn = Quat::from_euler(EulerRot::XYZ, x, y, z);
                }
                Motion::Sway(far) => {
                    shift.z += (((tick % 120) as f32 - 60.).abs() / 30. - 1.) * far * scale;
                }
            }
        }
        Mat4::from_translation(self.joint + shift) * Mat4::from_quat(turn) * Mat4::from_translation(-self.joint)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Scroll(u32),
    Ramp(u32),
    Pulse(u32),
    Blink(u32),
}
impl Change {
    pub fn parse(name: &str) -> Result<Self> {
        let (kind, pace) = name.split_once(' ').context("texture change")?;
        let pace: u32 = pace.parse()?;
        ensure!(pace > 0, "a texture that never changes");
        Ok(match kind {
            "scroll" => Self::Scroll(pace),
            "ramp" => Self::Ramp(pace),
            "pulse" => Self::Pulse(pace),
            "blink" => Self::Blink(pace),
            _ => bail!("unknown texture change {kind}"),
        })
    }

    /// Sixteenths of a row down for `Scroll`; brightness up to 32; or places the colours move.
    pub fn state(self, tick: u32, rows: u32) -> u32 {
        match self {
            Self::Scroll(pace) => (u64::from(tick) * u64::from(pace) % u64::from(rows * 16)) as u32,
            Self::Ramp(pace) => {
                let last = (pace % 256).max(1);
                let level = tick % (last + 1) * 32 / last;
                if pace < 256 { 32 - level } else { level }
            }
            Self::Pulse(pace) => {
                let half = pace % 256 / 2 + 1;
                let least = (pace / 256 * 2).min(32);
                least + (32 - least) * (tick % (half * 2)).abs_diff(half) / half
            }
            // Any order will do, if everyone sees the same one.
            Self::Blink(pace) => (tick / pace).wrapping_mul(0x9e37_79b9) >> 16,
        }
    }
}

/// The same picture with its colours moved on by some places.
fn blink(image: &image::RgbaImage, places: u32) -> image::RgbaImage {
    let mut out = image.clone();
    let colors: BTreeSet<[u8; 4]> = out.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).copied().collect();
    let colors: Vec<_> = colors.into_iter().collect();
    for p in out.as_chunks_mut::<4>().0 {
        if let Ok(i) = colors.binary_search(p) {
            *p = colors[(i + places as usize) % colors.len()];
        }
    }
    out
}

/// Textures are enlarged, or a smooth filter would blur them from near.
const FINE: u32 = 4;

/// The joints of a fighter and how they hang together.
#[derive(Default)]
pub struct Bones {
    pub rest: Vec<Local>,
    pub names: Vec<String>,
    /// Every node after its parent.
    pub order: Vec<(usize, Option<usize>)>,
    /// The nodes that carry the body, and from the body to each.
    pub skin: Vec<(usize, Mat4)>,
    /// The nodes that turn to look at something.
    chest: Option<usize>,
    neck: Option<usize>,
}

/// What is in a file, before the engine has any of it.
pub struct Shape {
    pub bones: Bones,
    pub parts: Vec<Part>,
    /// Pictures whose colours blink: the material, the picture and the places its colours have moved.
    blinking: Vec<(u32, image::RgbaImage, u32)>,
    scale: f32,
}

pub struct Model {
    pub file: String,
    /// The number of its first material.
    base: u32,
    materials: Vec<u32>,
    shape: Shape,
    /// Of an arena: each mesh's faces, and those shown last.
    faces: Vec<(Vec<u32>, Vec<u32>)>,
    /// How far below the floor its clips put the soles.
    pub sole: Option<f32>,
}

impl Drop for Model {
    fn drop(&mut self) {
        for p in &self.shape.parts {
            scene::mesh(p.mesh, 0, Surface::Scenery, false, &[], &[]);
        }
        for &id in &self.materials {
            scene::material(id, [0; 2], Filter::Sharp, &[]);
        }
    }
}

fn visit(node: &Node, parent: Option<usize>, out: &mut Vec<(usize, Option<usize>)>) {
    out.push((node.index(), parent));
    for child in node.children() {
        visit(&child, Some(node.index()), out);
    }
}

/// The faces of a part.
pub type Faces = Vec<u32>;

impl Shape {
    /// With its pictures, and the faces of every part. `scale` is for arenas, which the disc keeps in a smaller unit than
    /// the fighters, and `level` the height of their floor in metres. A fighter ignores them.
    pub fn parse(
        bytes: &[u8],
        file: &str,
        scale: f32,
        level: f32,
    ) -> Result<(Self, Vec<image::RgbaImage>, Vec<Faces>)> {
        let glb = gltf::Gltf::from_slice(bytes)?;
        let blob = glb.blob.as_deref().context("missing GLB buffer")?;
        let buffer = |b: gltf::Buffer| (b.index() == 0).then_some(blob);
        let mut model = Bones::default();
        let mut blinking: Vec<(u32, image::RgbaImage, u32)> = vec![];
        let mut pictures = vec![];
        for im in glb.images() {
            let gltf::image::Source::View { view, .. } = im.source() else { bail!("external image") };
            let png = blob.get(view.offset()..).and_then(|b| b.get(..view.length())).context("texture range")?;
            let png = crate::png(png)?;
            // Smooth from afar, or fine patterns sparkle.
            let png = image::imageops::resize(&png, png.width() * FINE, png.height() * FINE, image::imageops::Nearest);
            pictures.push(png);
        }
        if let Some(skin) = glb.skins().next() {
            let binds = skin.reader(buffer).read_inverse_bind_matrices().context("missing bind matrices")?;
            model.skin = skin.joints().zip(binds).map(|(n, m)| (n.index(), Mat4::from_cols_array_2d(&m))).collect();
        }
        for node in glb.nodes() {
            let (t, r, _) = node.transform().decomposed();
            match node.name() {
                Some("chest") => model.chest = Some(node.index()),
                Some("neck") => model.neck = Some(node.index()),
                _ => {}
            }
            model.names.push(node.name().unwrap_or_default().to_owned());
            model.rest.push(Local { t: t.into(), r: Quat::from_array(r) });
        }
        for node in glb.scenes().next().context("no scene")?.nodes() {
            visit(&node, None, &mut model.order);
        }
        // The second scene holds what the original swaps in: simpler bodies, and the weapon in use.
        let fighter = crate::roster::FIGHTERS.iter().find(|f| file.contains(f.file));
        let (drawn, rests) = fighter.map(|f| f.drawn).unwrap_or_default();
        let sword = |n: &Node| n.name() == Some(drawn) && !model.order.iter().any(|o| o.0 == n.index());
        let sword = glb.nodes().find(sword).map(|n| n.index());
        let arena = crate::roster::ARENAS.iter().position(|a| file.contains(a.file));
        let moves = arena.map_or(&[][..], |a| crate::roster::ARENAS[a].moves);
        let doors = arena.map_or(&[][..], |a| crate::show::SHOWS[a].doors);
        let scenery = model.skin.is_empty();
        let mut meshes = vec![];
        for i in model.order.iter().map(|o| o.0).chain(sword).collect::<Vec<_>>() {
            let node = glb.nodes().nth(i).context("node")?;
            let Some(mesh) = node.mesh() else { continue };
            let rest = sword.is_some() && node.name().is_some_and(|n| rests.contains(&n));
            let weapon = if sword == Some(i) { Some(true) } else { rest.then_some(false) };
            for prim in mesh.primitives() {
                let read = prim.reader(buffer);
                let texture =
                    prim.material().pbr_metallic_roughness().base_color_texture().map(|v| v.texture().source().index());
                let positions = read.read_positions().context("no positions")?;
                let mut colors = read.read_colors(0).map(|c| c.into_rgba_f32());
                let mut uv = read.read_tex_coords(0).map(|u| u.into_f32());
                let actor = !model.skin.is_empty();
                let place = model.rest[i];
                let mut points: Vec<Vertex> = positions
                    .map(|pos| {
                        let mut color = colors.as_mut().and_then(Iterator::next).unwrap_or([1.; 4]);
                        for c in &mut color[..3] {
                            *c = c.powf(1. / 2.2);
                        }
                        Vertex {
                            pos: if actor {
                                pos
                            } else {
                                ((place.r * Vec3::from(pos) + place.t) * scale - Vec3::Y * level).into()
                            },
                            uv: uv.as_mut().and_then(Iterator::next).unwrap_or_default(),
                            color,
                            normal: [0., 1., 0., 0.],
                            material: if scenery { [0.; 4] } else { [0., 1., 0., 1.] },
                        }
                    })
                    .collect();
                let indices: Vec<u32> = read.read_indices().context("no indices")?.into_u32().collect();
                ensure!(indices.iter().all(|&i| (i as usize) < points.len()), "index range");
                let mut joints = vec![];
                if actor {
                    let ids = read.read_joints(0).context("no joints")?.into_u16();
                    joints = ids.map(|x| usize::from(x[0])).collect();
                    ensure!(joints.len() == points.len() && joints.iter().all(|&j| j < model.skin.len()), "bad skin");
                    smooth(&mut points, &indices);
                }
                let foot = |j: &usize| {
                    let name = glb.nodes().nth(model.skin[*j].0).and_then(|n| n.name());
                    name.is_some_and(|n| n.starts_with("foot"))
                };
                let feet = joints.iter().any(foot);
                let material = texture.map_or(0, |t| t as u32 + 1);
                let joint = node.name().and_then(|n| n.rsplit_once('.')?.1.parse::<u8>().ok());
                let weapon = if joint.is_some_and(|j| doors.contains(&j)) { Some(false) } else { weapon };
                let how = moves.iter().filter(|m| joint.is_some_and(|j| (m.0..=m.1).contains(&j)));
                let how: Vec<Motion> = how.map(|m| m.2).collect();
                let middles = points.iter().map(|v| v.pos.into());
                let drive = (!how.is_empty()).then(|| Drive::new(how, place.t * scale - Vec3::Y * level, middles));
                let mut change = None;
                if let (true, Some(i), Some(name)) = (scenery, texture, prim.material().name()) {
                    let how = Change::parse(name)?;
                    change = Some((how, pictures[i].height() / FINE));
                    if matches!(how, Change::Blink(_)) && !blinking.iter().any(|b| b.0 == material) {
                        blinking.push((material, pictures[i].clone(), 0));
                    }
                }
                let part = Part { mesh: 0, material, points, joints, weapon, feet, drive, change, rest: vec![] };
                meshes.push((indices, part));
            }
        }
        if scenery {
            layer(&mut meshes);
        }
        ensure!(!meshes.is_empty(), "empty model");
        let (faces, mut parts): (Vec<Faces>, Vec<Part>) = meshes.into_iter().unzip();
        for part in parts.iter_mut().filter(|p| p.alive()) {
            part.rest.clone_from(&part.points);
        }
        Ok((Self { bones: model, parts, blinking, scale }, pictures, faces))
    }

    /// What moves and changes in an arena, as of a tick. The materials that have another picture now.
    pub fn play(&mut self, tick: u32) -> Vec<(u32, image::RgbaImage)> {
        let mut changed = vec![];
        for p in self.parts.iter_mut().filter(|p| p.alive()) {
            let at = p.drive.as_ref().map_or(Mat4::IDENTITY, |d| d.at(tick, self.scale));
            let (mut down, mut light) = (0., 1.);
            if let Some((change, rows)) = p.change {
                let state = change.state(tick, rows);
                match change {
                    Change::Scroll(_) => down = state as f32 / (rows * 16) as f32,
                    Change::Ramp(_) | Change::Pulse(_) => light = state as f32 / 32.,
                    Change::Blink(_) => {
                        for (id, picture, places) in self.blinking.iter_mut().filter(|b| b.0 == p.material) {
                            if *places != state {
                                changed.push((*id, blink(picture, state)));
                                *places = state;
                            }
                        }
                    }
                }
            }
            for (v, rest) in p.points.iter_mut().zip(&p.rest) {
                v.pos = at.transform_point3(rest.pos.into()).into();
                v.uv[1] = rest.uv[1] - down;
                let [r, g, b, a] = rest.color;
                v.color = [r * light, g * light, b * light, a];
            }
        }
        changed
    }
}

impl Model {
    /// See [`Shape::parse`]. `surface`: how it is lit.
    pub fn load(file: &str, slot: u32, scale: f32, level: f32, surface: Surface) -> Result<Self> {
        Self::upload(&crate::read(file)?, file, slot, scale, level, surface).with_context(|| file.to_owned())
    }

    fn upload(bytes: &[u8], file: &str, slot: u32, scale: f32, level: f32, surface: Surface) -> Result<Self> {
        let (shape, pictures, faces) = Shape::parse(bytes, file, scale, level)?;
        // Each model has a range of 128 meshes and materials.
        let base = slot * 128;
        ensure!(pictures.len() < 127, "too many textures");
        ensure!(shape.parts.len() < 128, "too many meshes");
        let mut model = Self { file: file.to_owned(), base, materials: vec![base], shape, faces: vec![], sole: None };
        ensure!(scene::material(base, [1, 1], Filter::Sharp, &[255; 4]), "white texture");
        for (id, png) in (base + 1..).zip(&pictures) {
            ensure!(scene::material(id, [png.width(), png.height()], Filter::Smooth, png), "texture rejected");
            model.materials.push(id);
        }
        for ((id, part), faces) in (base..).zip(&mut model.shape.parts).zip(faces) {
            part.mesh = id;
            let moves = !part.joints.is_empty() || part.alive();
            ensure!(scene::mesh(id, base + part.material, surface, moves, &part.points, &faces), "mesh rejected");
            if surface == Surface::Scenery {
                model.faces.push((faces.clone(), faces));
            }
        }
        Ok(model)
    }

    /// `weapon`: it is in use, or the doors are open.
    pub fn meshes(&self, weapon: bool) -> impl Iterator<Item = u32> + '_ {
        self.shape.parts.iter().filter(move |p| p.weapon.is_none_or(|w| w == weapon)).map(|p| p.mesh)
    }

    /// A wall seen from behind is not there, as on the original: the camera often stands outside.
    pub fn face(&mut self, eye: Vec3) -> Result<()> {
        for (p, (all, shown)) in self.shape.parts.iter().zip(&mut self.faces) {
            let front: Vec<u32> =
                all.as_chunks::<3>().0.iter().filter(|t| p.faces(**t, eye)).flatten().copied().collect();
            let moves = p.alive();
            if front != *shown {
                scene::mesh(p.mesh, self.base + p.material, Surface::Scenery, moves, &p.points, &front);
                *shown = front;
            } else if moves && !front.is_empty() {
                ensure!(scene::mesh_move(p.mesh, &p.points), "cannot move {}", self.file);
            }
        }
        Ok(())
    }

    /// What moves and changes in an arena, as of a tick. `face` then shows it.
    pub fn play(&mut self, tick: u32) -> Result<()> {
        for (id, picture) in self.shape.play(tick) {
            let size = [picture.width(), picture.height()];
            ensure!(scene::material(self.base + id, size, Filter::Smooth, &picture), "texture");
            // A mesh keeps the picture it was made with.
            for (_, faces) in self.shape.parts.iter().zip(&mut self.faces).filter(|(p, _)| p.material == id) {
                faces.1.clear();
            }
        }
        Ok(())
    }
}

impl Bones {
    /// Where the joints of the skin are in a pose, reached from another one by `mix`. The body stays above the origin: the simulation
    /// moves the fighter, so the clip must not. `look`: how far the chest and the head turn to the left, and the head up.
    pub fn frames(&self, pose: Pose, from: Option<(Pose, f32)>, look: [f32; 3]) -> Result<Vec<Mat4>> {
        let sample = |(clips, name, frame): Pose| {
            let mut local = self.rest.clone();
            clips.sample(name, frame, &mut local).map(|()| local)
        };
        let mut local = sample(pose)?;
        if let Some((old, mix)) = from {
            // In local space, so that the limbs keep their length.
            for (a, b) in local.iter_mut().zip(sample(old)?) {
                a.r = b.r.slerp(a.r, mix);
                a.t = b.t.lerp(a.t, mix);
            }
        }
        let mut world = vec![Mat4::IDENTITY; local.len()];
        for &(i, parent) in &self.order {
            let mut n = local[i];
            if i == self.skin[0].0 {
                (n.t.x, n.t.z) = (0., 0.);
            }
            world[i] = parent.map_or(Mat4::IDENTITY, |p| world[p]) * Mat4::from_rotation_translation(n.r, n.t);
            let [chest, head, up] = look;
            let turn = match Some(i) {
                i if i == self.chest => Quat::from_rotation_y(chest),
                i if i == self.neck => {
                    let right = Quat::from_rotation_y(head) * Vec3::X;
                    Quat::from_axis_angle(right, up) * Quat::from_rotation_y(head - chest)
                }
                _ => continue,
            };
            let at = world[i].w_axis;
            world[i] = Mat4::from_quat(turn) * world[i];
            world[i].w_axis = at;
        }
        Ok(self.skin.iter().map(|(i, _)| world[*i]).collect())
    }
}

impl Shape {
    /// What moves the points of the parts in a pose. See [`Bones::frames`].
    pub fn joints(&self, pose: Pose, from: Option<(Pose, f32)>, look: [f32; 3]) -> Result<Vec<Mat4>> {
        let bones = &self.bones;
        Ok(bones.frames(pose, from, look)?.into_iter().zip(&bones.skin).map(|(m, (_, bind))| m * *bind).collect())
    }

    /// How far a body reaches below the floor, `joints` being where its skin is. Without what is only in a hand.
    pub fn depth(&self, joints: &[Mat4]) -> f32 {
        let body = self.parts.iter().filter(|p| p.weapon.is_none() || p.feet && p.weapon == Some(false));
        let low = |(v, &j): (&Vertex, &usize)| -joints[j].transform_point3(v.pos.into()).y;
        body.flat_map(|p| p.points.iter().zip(&p.joints).map(low)).fold(0., f32::max)
    }
}

impl Model {
    /// The clips keep the ankles at the floor, not the soles. `pose` is how the fighter stands.
    pub fn stand(&mut self, pose: Pose) -> Result<()> {
        self.sole = Some(self.shape.depth(&self.shape.joints(pose, None, [0.; 3])?));
        Ok(())
    }

    pub fn pose(&self, place: Mat4, pose: Pose, from: Option<(Pose, f32)>, look: [f32; 3]) -> Result<()> {
        let joints: Vec<Mat4> = self.shape.joints(pose, from, look)?.into_iter().map(|m| place * m).collect();
        // One who leaves can go below the floor of the fight.
        let floor = place.w_axis.y.min(0.);
        let up = lift(self.shape.depth(&joints) + floor, self.sole.unwrap_or_default());
        for p in &self.shape.parts {
            let vertex = |(v, &j): (&Vertex, &usize)| {
                let [x, y, z, _] = v.normal;
                let mut pos = joints[j].transform_point3(v.pos.into());
                pos.y = (pos.y + up).max(floor + ABOVE);
                let normal = joints[j].transform_vector3(Vec3::new(x, y, z)).extend(0.).into();
                Vertex { pos: pos.into(), normal, ..*v }
            };
            let points: Vec<_> = p.points.iter().zip(&p.joints).map(vertex).collect();
            ensure!(scene::mesh_move(p.mesh, &points), "cannot pose {}", self.file);
        }
        Ok(())
    }
}

/// The soles stay clear of the markings on the floor.
const ABOVE: f32 = 0.004;

/// How far to raise a body that reaches `depth` below the floor: onto its soles. A toe that dips deeper is held at the
/// floor, or the other foot would hover; only a body that is far too deep rises as a whole.
pub fn lift(depth: f32, sole: f32) -> f32 {
    depth.min(sole) + (depth - sole - 0.25).max(0.)
}

/// The original paints one face over another in the same plane: a small one over a large one, else the first in the
/// file. Here the upper one needs some height, or the two flicker.
fn layer(meshes: &mut [(Faces, Part)]) {
    const HEIGHT: f32 = 0.002;
    struct Tri {
        mesh: usize,
        ids: [u32; 3],
        at: [Vec3; 3],
        normal: Vec3,
        area: f32,
    }
    let mut all = vec![];
    for (mesh, (indices, part)) in meshes.iter().enumerate() {
        for ids in indices.as_chunks::<3>().0 {
            let at = ids.map(|i| Vec3::from(part.points[i as usize].pos));
            let cross = (at[1] - at[0]).cross(at[2] - at[0]);
            if cross.length() > 1e-6 {
                all.push(Tri { mesh, ids: *ids, at, normal: cross.normalize(), area: cross.length() });
            }
        }
    }
    let over = |i: usize, j: usize| {
        let (a, b) = (&all[i], &all[j]);
        let above = if a.area.max(b.area) > a.area.min(b.area) * 1.5 { a.area < b.area } else { i < j };
        let plane = a.normal.dot(b.normal) > 0.999 && a.at.iter().all(|p| (*p - b.at[0]).dot(b.normal).abs() < 0.005);
        let mid = (a.at[0] + a.at[1] + a.at[2]) / 3.;
        let inside = |p: Vec3| (0..3).all(|k| (b.at[(k + 1) % 3] - b.at[k]).cross(p - b.at[k]).dot(b.normal) > 0.);
        above && plane && (inside(mid) || a.at.iter().any(|p| inside(p.lerp(mid, 0.3))))
    };
    let below: Vec<Vec<usize>> =
        (0..all.len()).map(|i| (0..all.len()).filter(|&j| i != j && over(i, j)).collect()).collect();
    let mut layers = vec![0u8; all.len()];
    // Markings lie on markings, but not many deep.
    for _ in 0..4 {
        for i in 0..all.len() {
            layers[i] = below[i].iter().map(|&j| layers[j] + 1).max().unwrap_or(0).min(4);
        }
    }
    for (t, layer) in all.iter().zip(layers).filter(|(_, layer)| *layer > 0) {
        for (id, at) in t.ids.iter().zip(t.at) {
            meshes[t.mesh].1.points[*id as usize].pos = (at + t.normal * HEIGHT * f32::from(layer)).into();
        }
    }
}

/// The disc has no normals: a vertex gets the mean direction of its faces.
fn smooth(points: &mut [Vertex], indices: &[u32]) {
    let mut sums = vec![Vec3::ZERO; points.len()];
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| Vec3::from(points[i as usize].pos));
        for &i in t {
            sums[i as usize] += (b - a).cross(c - a);
        }
    }
    for (p, n) in points.iter_mut().zip(sums) {
        p.normal = n.normalize_or(Vec3::Y).extend(0.).into();
    }
}
