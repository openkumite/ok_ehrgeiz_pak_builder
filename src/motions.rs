//! A fighter's clips take most of a model file, the same ones for every costume. The pak keeps them once, packed, and the
//! models without them.
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::{animation::util::ReadOutputs, binary};
use std::{borrow::Cow, collections::BTreeMap};

/// What the rules need of a clip, in centimetres. A fighter looks along -Z.
#[derive(Default)]
pub struct Track {
    /// For every frame: where the body is (x, z), and its lowest and highest joint.
    pub path: Vec<[i32; 4]>,
    /// The hand, foot or head farthest ahead in every frame, relative to the body: x, y, z.
    pub reach: Vec<[i32; 3]>,
}

/// By clip.
pub type Tracks = BTreeMap<String, Track>;

enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
}

/// Removes the clips from a model. The first costume's are returned, packed: name, frames, channels; each channel a node,
/// its kind, the number of keys, their frames and values.
pub fn split(glb: &[u8], keep: bool) -> Result<(Vec<u8>, Vec<u8>, Tracks)> {
    let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(glb)?;
    let blob = blob.context("missing GLB buffer")?;
    let (mut packed, mut tracks) = (vec![], BTreeMap::new());
    if keep {
        let mut parents = vec![None; document.nodes().len()];
        for node in document.nodes() {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let rest: Vec<(Vec3, Quat)> = document
            .nodes()
            .map(|n| n.transform().decomposed())
            .map(|(t, r, _)| (t.into(), Quat::from_array(r)))
            .collect();
        let find =
            |name: &str| document.nodes().position(|n| n.name() == Some(name)).with_context(|| format!("no {name}"));
        let ends = [find("head")?, find("hand.L")?, find("hand.R")?, find("foot.L")?, find("foot.R")?];
        for a in document.animations() {
            let name = a.name().context("clip without a name")?;
            let mut channels = vec![];
            for c in a.channels() {
                let read = c.reader(|_| Some(&blob));
                let frames = read.read_inputs().context("missing times")?.map(|t| (t * 60.).round() as u8);
                let keys = match read.read_outputs().context("missing keys")? {
                    ReadOutputs::Translations(v) => Keys::Translation(v.map(Vec3::from).collect()),
                    ReadOutputs::Rotations(v) => Keys::Rotation(v.into_f32().map(Quat::from_array).collect()),
                    _ => bail!("unsupported channel"),
                };
                channels.push((c.target().node().index(), frames.collect::<Vec<u8>>(), keys));
            }
            let last = channels.iter().filter_map(|c| c.1.last()).max().copied().context("empty clip")?;
            ensure!(name.len() < 16 && channels.len() < 256, "clip {name} is too large");
            packed.extend(format!("{name:16}").bytes());
            packed.extend([last, channels.len() as u8]);
            for (node, frames, keys) in &channels {
                let rotation = matches!(keys, Keys::Rotation(_));
                packed.extend([*node as u8, rotation.into(), frames.len() as u8]);
                packed.extend(frames);
                match keys {
                    Keys::Translation(v) => {
                        packed.extend(v.iter().flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes))
                    }
                    Keys::Rotation(v) => packed.extend(
                        v.iter().flat_map(|q| q.to_array()).flat_map(|v| ((v * 32767.).round() as i16).to_le_bytes()),
                    ),
                }
            }
            let mut track = Track::default();
            for frame in 0..=last {
                let mut local = rest.clone();
                for (node, frames, keys) in &channels {
                    let j = frames.partition_point(|t| *t <= frame).min(frames.len() - 1);
                    let i = j.saturating_sub(1);
                    let span = f32::from(frames[j] - frames[i]).max(1.);
                    let f = (f32::from(frame.saturating_sub(frames[i])) / span).min(1.);
                    match keys {
                        Keys::Translation(v) => local[*node].0 = v[i].lerp(v[j], f),
                        Keys::Rotation(v) => local[*node].1 = v[i].lerp(v[j], f),
                    }
                }
                let place = |mut node: usize| {
                    let mut m = Mat4::IDENTITY;
                    loop {
                        m = Mat4::from_rotation_translation(local[node].1, local[node].0) * m;
                        let Some(p) = parents[node] else { return m.w_axis.truncate() * 100. };
                        node = p;
                    }
                };
                let root = local[0].0 * 100.;
                let ends = ends.map(place);
                let low = ends.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                track.path.push([root.x, root.z, low, ends[0].y + 15.].map(|v| v as i32));
                let far = ends.into_iter().min_by(|a, b| a.z.total_cmp(&b.z)).unwrap_or_default();
                track.reach.push((far - Vec3::new(root.x, 0., root.z)).to_array().map(|v| v as i32));
            }
            tracks.insert(name.to_owned(), track);
        }
    }

    // The converter writes the clips after everything else, so the rest is what comes before the first of them.
    let mut root = document.into_json();
    let samplers = || root.animations.iter().flat_map(|a| &a.samplers);
    if let Some(first) = samplers().map(|s| s.input.value().min(s.output.value())).min() {
        root.accessors.truncate(first);
        let views =
            root.accessors.iter().filter_map(|a| a.buffer_view).chain(root.images.iter().filter_map(|i| i.buffer_view));
        let views = views.map(|v| v.value() + 1).max().context("empty model")?;
        root.buffer_views.truncate(views);
        root.animations.clear();
    }
    let end = root.buffer_views.iter().map(|v| v.byte_offset.map_or(0, |o| o.0) + v.byte_length.0).max();
    let mut blob = blob;
    blob.truncate(end.context("empty model")? as usize);
    root.buffers[0].byte_length = blob.len().into();
    let json = gltf::json::serialize::to_vec(&root)?;
    let header = binary::Header { magic: *b"glTF", version: 2, length: 0 };
    let model = binary::Glb { header, json: Cow::Owned(json), bin: Some(Cow::Owned(blob)) }.to_vec()?;
    gltf::Gltf::from_slice(&model).context("a model needs its clips' data")?;
    Ok((model, packed, tracks))
}
