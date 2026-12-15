//! Loading an n64-character `.glb`: skeleton, clips, frame events.
//! Rendering data (vertices, materials, textures) is left to your existing
//! glTF loader; this module only reads what animation needs.

use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;

/// One gameplay event baked into a clip (`extras.events` in the .glb).
#[derive(Clone, Debug)]
pub struct Event {
    pub t: f32,
    pub name: String,
    /// Optional payload, e.g. `{"bone": "hand_r", "reach_m": 0.45}` on a `hit`.
    pub data: serde_json::Value,
}

/// Keyframe track for one joint property. Times are seconds, LINEAR interpolation.
#[derive(Clone, Debug)]
pub struct Track<T> {
    pub times: Vec<f32>,
    pub values: Vec<T>,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    pub duration: f32,
    pub looping: bool,
    /// True when the `root` joint travels (e.g. `walk`); the `_inplace` copy has it false.
    pub root_motion: bool,
    pub events: Vec<Event>,
    /// Indexed by joint index (skin order). `None` = joint not animated, use rest pose.
    pub rotation: Vec<Option<Track<Quat>>>,
    pub translation: Vec<Option<Track<Vec3>>>,
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    /// Joint names in skin order (the same 16 names and order for every character).
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub rest_translation: Vec<Vec3>,
    pub rest_rotation: Vec<Quat>,
    pub rest_scale: Vec<Vec3>,
    pub inverse_bind: Vec<Mat4>,
    /// Joint indices sorted so parents come before children.
    pub order: Vec<usize>,
}

impl Skeleton {
    pub fn joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
}

/// Local (parent-relative) transform of every joint.
#[derive(Clone, Debug)]
pub struct Pose {
    pub translation: Vec<Vec3>,
    pub rotation: Vec<Quat>,
}

impl Pose {
    pub fn rest(s: &Skeleton) -> Self {
        Pose { translation: s.rest_translation.clone(), rotation: s.rest_rotation.clone() }
    }

    /// Blend towards `other` by `w` (0 = self, 1 = other). Shortest-path rotation.
    pub fn blend(&mut self, other: &Pose, w: f32) {
        for i in 0..self.rotation.len() {
            self.translation[i] = self.translation[i].lerp(other.translation[i], w);
            let mut b = other.rotation[i];
            if self.rotation[i].dot(b) < 0.0 {
                b = -b;
            }
            self.rotation[i] = self.rotation[i].lerp(b, w).normalize();
        }
    }

    /// World (model-space) matrix of every joint.
    pub fn globals(&self, s: &Skeleton) -> Vec<Mat4> {
        let mut g = vec![Mat4::IDENTITY; s.names.len()];
        for &j in &s.order {
            let local = Mat4::from_scale_rotation_translation(s.rest_scale[j], self.rotation[j], self.translation[j]);
            g[j] = match s.parents[j] {
                Some(p) => g[p] * local,
                None => local,
            };
        }
        g
    }

    /// Skinning matrices to upload to the vertex shader (`joint[i] = global * inverse_bind`).
    pub fn joint_matrices(&self, s: &Skeleton) -> Vec<Mat4> {
        self.globals(s).iter().zip(&s.inverse_bind).map(|(g, ib)| *g * *ib).collect()
    }
}

fn sample_vec3(tr: &Track<Vec3>, t: f32) -> Vec3 {
    let (i, u) = locate(&tr.times, t);
    if i + 1 >= tr.values.len() {
        return tr.values[i];
    }
    tr.values[i].lerp(tr.values[i + 1], u)
}

fn sample_quat(tr: &Track<Quat>, t: f32) -> Quat {
    let (i, u) = locate(&tr.times, t);
    if i + 1 >= tr.values.len() {
        return tr.values[i];
    }
    let a = tr.values[i];
    let mut b = tr.values[i + 1];
    if a.dot(b) < 0.0 {
        b = -b;
    }
    a.slerp(b, u)
}

/// Index of the key at or before `t` and the blend factor to the next key.
fn locate(times: &[f32], t: f32) -> (usize, f32) {
    if t <= times[0] {
        return (0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, 0.0);
    }
    let i = times.partition_point(|&x| x <= t) - 1;
    let span = times[i + 1] - times[i];
    (i, if span > 0.0 { (t - times[i]) / span } else { 0.0 })
}

impl Clip {
    /// Sample the clip at time `t` (seconds, already wrapped/clamped by the caller).
    pub fn sample(&self, s: &Skeleton, t: f32, out: &mut Pose) {
        for j in 0..s.names.len() {
            out.rotation[j] = match &self.rotation[j] {
                Some(tr) => sample_quat(tr, t),
                None => s.rest_rotation[j],
            };
            out.translation[j] = match &self.translation[j] {
                Some(tr) => sample_vec3(tr, t),
                None => s.rest_translation[j],
            };
        }
    }

    /// Root joint (index 0) translation at `t`, for root-motion extraction.
    pub fn root_translation(&self, s: &Skeleton, t: f32) -> Vec3 {
        match &self.translation[0] {
            Some(tr) => sample_vec3(tr, t),
            None => s.rest_translation[0],
        }
    }
}

pub struct Character {
    pub skeleton: Skeleton,
    pub clips: Vec<Clip>,
    by_name: HashMap<String, usize>,
}

impl Character {
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    /// Load skeleton and animations from a `.glb` produced by the n64-character pipeline.
    pub fn load_glb(bytes: &[u8]) -> Result<Character, String> {
        let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
        let blob = gltf.blob.clone().ok_or("no binary chunk")?;
        let buffers = |b: gltf::Buffer| if b.index() == 0 { Some(&blob[..]) } else { None };
        let doc = &gltf.document;
        let skin = doc.skins().next().ok_or("no skin in file")?;
        let joints: Vec<gltf::Node> = skin.joints().collect();
        let node_to_joint: HashMap<usize, usize> =
            joints.iter().enumerate().map(|(i, n)| (n.index(), i)).collect();

        let mut parents = vec![None; joints.len()];
        for (pi, n) in joints.iter().enumerate() {
            for c in n.children() {
                if let Some(&ci) = node_to_joint.get(&c.index()) {
                    parents[ci] = Some(pi);
                }
            }
        }
        let (mut rt, mut rr, mut rs) = (vec![], vec![], vec![]);
        for n in &joints {
            let (t, r, s) = n.transform().decomposed();
            rt.push(Vec3::from(t));
            rr.push(Quat::from_array(r));
            rs.push(Vec3::from(s));
        }
        let inverse_bind: Vec<Mat4> = match skin.reader(buffers).read_inverse_bind_matrices() {
            Some(it) => it.map(|m| Mat4::from_cols_array_2d(&m)).collect(),
            None => vec![Mat4::IDENTITY; joints.len()],
        };
        // parents-first order
        let depth = |mut j: usize| {
            let mut d = 0;
            while let Some(p) = parents[j] {
                j = p;
                d += 1;
            }
            d
        };
        let mut order: Vec<usize> = (0..joints.len()).collect();
        order.sort_by_key(|&j| depth(j));
        let skeleton = Skeleton {
            names: joints.iter().map(|n| n.name().unwrap_or("").to_string()).collect(),
            parents,
            rest_translation: rt,
            rest_rotation: rr,
            rest_scale: rs,
            inverse_bind,
            order,
        };

        let mut clips = vec![];
        for anim in doc.animations() {
            let nj = skeleton.names.len();
            let mut clip = Clip {
                name: anim.name().unwrap_or("").to_string(),
                duration: 0.0,
                looping: true,
                root_motion: false,
                events: vec![],
                rotation: vec![None; nj],
                translation: vec![None; nj],
            };
            for ch in anim.channels() {
                let Some(&j) = node_to_joint.get(&ch.target().node().index()) else { continue };
                let r = ch.reader(buffers);
                let times: Vec<f32> = r.read_inputs().ok_or("channel without times")?.collect();
                clip.duration = clip.duration.max(*times.last().unwrap_or(&0.0));
                use gltf::animation::util::ReadOutputs;
                match r.read_outputs().ok_or("channel without values")? {
                    ReadOutputs::Rotations(v) => {
                        let values = v.into_f32().map(Quat::from_array).collect();
                        clip.rotation[j] = Some(Track { times, values });
                    }
                    ReadOutputs::Translations(v) => {
                        let values = v.map(Vec3::from).collect();
                        clip.translation[j] = Some(Track { times, values });
                    }
                    _ => {}
                }
            }
            if let Some(raw) = anim.extras() {
                let ex: serde_json::Value = serde_json::from_str(raw.get()).map_err(|e| e.to_string())?;
                clip.looping = ex["loop"].as_bool().unwrap_or(true);
                clip.root_motion = ex["root_motion"].as_bool().unwrap_or(false);
                if let Some(d) = ex["duration"].as_f64() {
                    clip.duration = d as f32;
                }
                if let Some(evs) = ex["events"].as_array() {
                    for e in evs {
                        clip.events.push(Event {
                            t: e["t"].as_f64().unwrap_or(0.0) as f32,
                            name: e["name"].as_str().unwrap_or("").to_string(),
                            data: e.get("data").cloned().unwrap_or(serde_json::Value::Null),
                        });
                    }
                }
            }
            clips.push(clip);
        }
        let by_name = clips.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
        Ok(Character { skeleton, clips, by_name })
    }
}
