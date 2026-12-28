//! The converter's GLBs in OpenKumite's scene: a fighter's vertex follows one joint, an arena stands still.
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::{animation::util::ReadOutputs, scene::Node};
use kumite_sdk::scene::{self, Filter, Surface, Vertex};

#[derive(Clone, Copy)]
struct Local {
    t: Vec3,
    r: Quat,
}

enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
}

struct Channel {
    node: usize,
    times: Vec<f32>,
    keys: Keys,
}

pub struct Clip {
    pub name: String,
    pub seconds: f32,
    channels: Vec<Channel>,
}

impl Clip {
    fn read(a: gltf::Animation, blob: &[u8]) -> Result<Self> {
        let mut clip = Self { name: a.name().unwrap_or_default().to_owned(), seconds: 0., channels: vec![] };
        for c in a.channels() {
            let read = c.reader(|_| Some(blob));
            let times: Vec<f32> = read.read_inputs().context("missing times")?.collect();
            clip.seconds = clip.seconds.max(*times.last().context("empty channel")?);
            let keys = match read.read_outputs().context("missing keys")? {
                ReadOutputs::Translations(v) => Keys::Translation(v.map(Vec3::from).collect()),
                ReadOutputs::Rotations(v) => {
                    Keys::Rotation(v.into_f32().map(|r| Quat::from_array(r).normalize()).collect())
                }
                _ => bail!("unsupported channel"),
            };
            let n = match &keys {
                Keys::Translation(v) => v.len(),
                Keys::Rotation(v) => v.len(),
            };
            ensure!(n == times.len(), "key count");
            clip.channels.push(Channel { node: c.target().node().index(), times, keys });
        }
        Ok(clip)
    }

    fn sample(&self, time: f32, local: &mut [Local]) {
        for Channel { node, times, keys } in &self.channels {
            let j = times.partition_point(|t| *t <= time).min(times.len() - 1);
            let i = j.saturating_sub(1);
            let f = if i == j { 0. } else { ((time - times[i]) / (times[j] - times[i])).clamp(0., 1.) };
            match keys {
                Keys::Translation(t) => local[*node].t = t[i].lerp(t[j], f),
                Keys::Rotation(q) => local[*node].r = q[i].lerp(q[j], f),
            }
        }
    }
}

struct Part {
    mesh: u32,
    points: Vec<Vertex>,
    joints: Vec<usize>,
}

pub struct Model {
    pub file: String,
    pub clips: Vec<Clip>,
    rest: Vec<Local>,
    /// Every node after its parent.
    order: Vec<(usize, Option<usize>)>,
    skin: Vec<(usize, Mat4)>,
    materials: Vec<u32>,
    parts: Vec<Part>,
}

impl Drop for Model {
    fn drop(&mut self) {
        for p in &self.parts {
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

impl Model {
    /// `scale` is for arenas, which the disc keeps in a smaller unit than the fighters. A fighter ignores it.
    pub fn load(file: &str, slot: u32, scale: f32) -> Result<Self> {
        Self::parse(&crate::read(file)?, file, slot, scale).with_context(|| file.to_owned())
    }

    fn parse(bytes: &[u8], file: &str, slot: u32, scale: f32) -> Result<Self> {
        let glb = gltf::Gltf::from_slice(bytes)?;
        let blob = glb.blob.as_deref().context("missing GLB buffer")?;
        let buffer = |b: gltf::Buffer| (b.index() == 0).then_some(blob);
        let mut model = Self {
            file: file.to_owned(),
            clips: vec![],
            rest: vec![],
            order: vec![],
            skin: vec![],
            materials: vec![],
            parts: vec![],
        };
        // Each model has a range of 128 meshes and materials.
        let base = slot * 128;
        ensure!(glb.images().len() < 127, "too many textures");
        ensure!(scene::material(base, [1, 1], Filter::Sharp, &[255; 4]), "white texture");
        model.materials.push(base);
        for im in glb.images() {
            let gltf::image::Source::View { view, .. } = im.source() else { bail!("external image") };
            let png = blob.get(view.offset()..).and_then(|b| b.get(..view.length())).context("texture range")?;
            let png = crate::png(png)?;
            let id = base + 1 + im.index() as u32;
            ensure!(scene::material(id, [png.width(), png.height()], Filter::Sharp, &png), "texture rejected");
            model.materials.push(id);
        }
        if let Some(skin) = glb.skins().next() {
            let binds = skin.reader(buffer).read_inverse_bind_matrices().context("missing bind matrices")?;
            model.skin = skin.joints().zip(binds).map(|(n, m)| (n.index(), Mat4::from_cols_array_2d(&m))).collect();
        }
        for node in glb.nodes() {
            let (t, r, _) = node.transform().decomposed();
            model.rest.push(Local { t: t.into(), r: Quat::from_array(r) });
        }
        // Only the first scene: the second holds the hands and props that the game swaps in during some moves.
        for node in glb.scenes().next().context("no scene")?.nodes() {
            visit(&node, None, &mut model.order);
        }
        for (i, _) in model.order.clone() {
            let node = glb.nodes().nth(i).context("node")?;
            let Some(mesh) = node.mesh() else { continue };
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
                            pos: if actor { pos } else { ((place.r * Vec3::from(pos) + place.t) * scale).into() },
                            uv: uv.as_mut().and_then(Iterator::next).unwrap_or_default(),
                            color,
                            normal: [0., 1., 0., 0.],
                            material: if actor { [0., 1., 0., 1.] } else { [0.; 4] },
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
                let id = base + model.parts.len() as u32;
                ensure!(model.parts.len() < 128, "too many meshes");
                let surface = if actor { Surface::Actor } else { Surface::Scenery };
                let material = model.materials[texture.map_or(0, |t| t + 1)];
                ensure!(scene::mesh(id, material, surface, actor, &points, &indices), "mesh rejected");
                model.parts.push(Part { mesh: id, points, joints });
            }
        }
        ensure!(!model.parts.is_empty(), "empty model");
        model.clips = glb.animations().map(|a| Clip::read(a, blob)).collect::<Result<_>>()?;
        Ok(model)
    }

    pub fn meshes(&self) -> impl Iterator<Item = u32> + '_ {
        self.parts.iter().map(|p| p.mesh)
    }

    pub fn clip(&self, name: &str) -> Result<usize> {
        self.clips.iter().position(|c| c.name == name).with_context(|| format!("no {name} in {}", self.file))
    }

    /// Joint matrices of a clip, from another one's pose by `mix`. The body stays above the origin: the simulation
    /// moves the fighter, so the clip must not.
    fn joints(&self, clip: (usize, f32), from: Option<(usize, f32, f32)>) -> Vec<Mat4> {
        let sample = |(clip, time): (usize, f32)| {
            let mut local = self.rest.clone();
            self.clips[clip].sample(time, &mut local);
            local
        };
        let mut local = sample(clip);
        if let Some((old, time, mix)) = from {
            // In local space, so that the limbs keep their length.
            for (a, b) in local.iter_mut().zip(sample((old, time))) {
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
        }
        self.skin.iter().map(|(i, bind)| world[*i] * *bind).collect()
    }

    pub fn pose(&self, place: Mat4, clip: (usize, f32), from: Option<(usize, f32, f32)>) -> Result<()> {
        let joints: Vec<Mat4> = self.joints(clip, from).into_iter().map(|m| place * m).collect();
        for p in &self.parts {
            let moved: Vec<Vertex> = p
                .points
                .iter()
                .zip(&p.joints)
                .map(|(v, &j)| {
                    let [x, y, z, _] = v.normal;
                    Vertex {
                        pos: joints[j].transform_point3(v.pos.into()).into(),
                        normal: joints[j].transform_vector3(Vec3::new(x, y, z)).extend(0.).into(),
                        ..*v
                    }
                })
                .collect();
            ensure!(scene::mesh_move(p.mesh, &moved), "cannot pose {}", self.file);
        }
        Ok(())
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
