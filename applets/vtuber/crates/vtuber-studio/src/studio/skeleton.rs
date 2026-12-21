//! GLB bind-pose retargeting and VRM 1.0 node, look-at and spring extensions.
use super::AvatarFrame;
use anyhow::{Context, Result, bail, ensure};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const BONES: &[&str] = &[
    "hips",
    "spine",
    "chest",
    "upperChest",
    "neck",
    "head",
    "leftEye",
    "rightEye",
    "leftUpperArm",
    "leftLowerArm",
    "leftHand",
    "rightUpperArm",
    "rightLowerArm",
    "rightHand",
];
pub const CHANNELS: &[&str] = &[
    "blinkLeft",
    "blinkRight",
    "blink",
    "aa",
    "ih",
    "ou",
    "ee",
    "oh",
    "happy",
    "lookLeft",
    "lookRight",
    "lookUp",
    "lookDown",
    "browLeft",
    "browRight",
];
const REQUIRED: &[(&str, &str)] = &[
    ("hips", ""),
    ("spine", "hips"),
    ("head", "spine"),
    ("leftUpperArm", "spine"),
    ("rightUpperArm", "spine"),
    ("leftLowerArm", "leftUpperArm"),
    ("rightLowerArm", "rightUpperArm"),
    ("leftHand", "leftLowerArm"),
    ("rightHand", "rightLowerArm"),
    ("leftUpperLeg", "hips"),
    ("rightUpperLeg", "hips"),
    ("leftLowerLeg", "leftUpperLeg"),
    ("rightLowerLeg", "rightUpperLeg"),
    ("leftFoot", "leftLowerLeg"),
    ("rightFoot", "rightLowerLeg"),
];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub bones: BTreeMap<String, usize>,
    pub morphs: BTreeMap<String, String>,
    pub values: BTreeMap<String, f32>,
    pub expression: String,
    pub rest: BTreeMap<usize, [f32; 3]>,
    pub orientation: [f32; 3],
    pub axes: [f32; 3],
    pub physics: bool,
    pub speed: f32,
    pub colliders: Vec<Collider>,
    pub springs: Vec<Spring>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            bones: BTreeMap::new(),
            morphs: BTreeMap::new(),
            values: BTreeMap::new(),
            expression: String::new(),
            rest: BTreeMap::new(),
            orientation: [0.; 3],
            axes: [1.; 3],
            physics: true,
            speed: 1.,
            colliders: vec![],
            springs: vec![],
        }
    }
}
fn one() -> f32 {
    1.
}
fn drag() -> f32 {
    0.4
}
fn down() -> [f32; 3] {
    [0., -1., 0.]
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Collider {
    node: usize,
    #[serde(default)]
    offset: [f32; 3],
    tail: Option<[f32; 3]>,
    radius: f32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spring {
    #[serde(default)]
    name: String,
    center: Option<usize>,
    joints: Vec<Joint>,
    #[serde(default)]
    colliders: Vec<usize>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Joint {
    node: usize,
    #[serde(default)]
    hit_radius: f32,
    #[serde(default = "one")]
    stiffness: f32,
    #[serde(default = "drag")]
    drag_force: f32,
    #[serde(default = "down")]
    gravity_dir: [f32; 3],
    #[serde(default)]
    gravity_power: f32,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct LookAt {
    #[serde(rename = "type")]
    kind: String,
    range_map_horizontal_inner: Option<Range>,
    range_map_horizontal_outer: Option<Range>,
    range_map_vertical_up: Option<Range>,
    range_map_vertical_down: Option<Range>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Range {
    input_max_value: f32,
    output_scale: f32,
}
impl LookAt {
    fn gaze(&self, f: &AvatarFrame, left: bool) -> [f32; 2] {
        let h = if (f.gaze_x > 0.) == left {
            &self.range_map_horizontal_outer
        } else {
            &self.range_map_horizontal_inner
        };
        let v = if f.gaze_y > 0. {
            &self.range_map_vertical_up
        } else {
            &self.range_map_vertical_down
        };
        let apply = |x: f32, map: &Option<Range>| {
            map.as_ref()
                .map_or(x * if self.kind == "expression" { 1. } else { 15. }, |r| {
                    (x * 90. / r.input_max_value.max(0.001)).clamp(-1., 1.) * r.output_scale
                })
        };
        [apply(f.gaze_x, h), apply(f.gaze_y, v)]
    }
    pub fn channels(&self, f: &AvatarFrame) -> [f32; 15] {
        let [x, y] = match self.kind.as_str() {
            "bone" => [0.; 2],
            "expression" => self.gaze(f, f.gaze_x > 0.),
            _ => [f.gaze_x, f.gaze_y],
        };
        let round = (-f.form).max(0.);
        let wide = f.form.max(0.);
        [
            f.blink_l,
            f.blink_r,
            f.blink_l.max(f.blink_r),
            f.open * (1. - round - wide),
            f.open * wide * (1. - f.open),
            f.open * round * (1. - f.open),
            f.open * wide * f.open,
            f.open * round * f.open,
            f.smile,
            x,
            -x,
            y,
            -y,
            f.brow_l,
            f.brow_r,
        ]
        .map(|v| v.clamp(0., 1.))
    }
}

#[derive(Serialize)]
pub struct Node {
    name: String,
    parent: Option<usize>,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    #[serde(skip)]
    constraint: Option<Constraint>,
}
struct Constraint {
    source: usize,
    weight: f32,
    kind: Kind,
}
enum Kind {
    Rotation,
    Roll(Vec3),
    Aim(Vec3),
}
fn constraint(ext: &Value) -> Result<Option<Constraint>> {
    if ext.is_null() {
        return Ok(None);
    }
    ensure!(
        ext["specVersion"] == "1.0",
        "Unsupported VRMC_node_constraint version"
    );
    let map = ext["constraint"]
        .as_object()
        .context("Missing node constraint")?;
    ensure!(map.len() == 1, "Expected one constraint per node");
    let (name, c) = map.iter().next().unwrap();
    let source = c["source"]
        .as_u64()
        .context("Missing constraint source")?
        .try_into()?;
    let weight = c["weight"].as_f64().unwrap_or(1.) as f32;
    ensure!((0.0..=1.).contains(&weight), "Invalid constraint weight");
    let axis = |k: &str| -> Result<Vec3> {
        Ok(match c[k].as_str() {
            Some("X" | "PositiveX") => Vec3::X,
            Some("Y" | "PositiveY") => Vec3::Y,
            Some("Z" | "PositiveZ") => Vec3::Z,
            Some("NegativeX") => -Vec3::X,
            Some("NegativeY") => -Vec3::Y,
            Some("NegativeZ") => -Vec3::Z,
            _ => bail!("Unsupported constraint axis"),
        })
    };
    let kind = match name.as_str() {
        "rotation" => Kind::Rotation,
        "roll" => Kind::Roll(axis("rollAxis")?),
        "aim" => Kind::Aim(axis("aimAxis")?),
        _ => bail!("Unsupported constraint: {name}"),
    };
    Ok(Some(Constraint {
        source,
        weight,
        kind,
    }))
}

fn radians(degrees: [f32; 3]) -> Quat {
    let [x, y, z] = degrees.map(f32::to_radians);
    Quat::from_euler(EulerRot::YXZ, y, x, z)
}
fn rotation(m: Mat4) -> Quat {
    m.to_scale_rotation_translation().1.normalize()
}
fn origin(m: Mat4) -> Vec3 {
    m.w_axis.truncate()
}
fn within(v: [f32; 3], limit: f32) -> bool {
    v.iter().all(|v| v.abs() <= limit)
}

pub struct Skeleton {
    pub nodes: Vec<Node>,
    order: Vec<usize>,
    pub world: Vec<Mat4>,
    pub profile: Profile,
    pub look: LookAt,
    deltas: Vec<Quat>,
    bind: Vec<Quat>,
    particles: Vec<Option<(Vec3, Vec3)>>,
}
impl Skeleton {
    pub fn load(doc: &gltf::Document, json: &Value, vrm: &Value) -> Result<Self> {
        let count = doc.nodes().len();
        ensure!(
            (1..=2048).contains(&count),
            "Expected 1-2048 skeleton nodes"
        );
        let mut parents = vec![None; count];
        for n in doc.nodes() {
            for child in n.children() {
                ensure!(
                    parents[child.index()].replace(n.index()).is_none(),
                    "Node has multiple parents"
                );
            }
        }
        let mut nodes = vec![];
        let mut edges = vec![vec![]; count];
        let mut dependencies = vec![0; count];
        for n in doc.nodes() {
            let i = n.index();
            let parent = parents[i];
            let (translation, rotation, scale) = n.transform().decomposed();
            ensure!(
                within(translation, 1e5)
                    && scale.iter().all(|x| (1e-6..=1e5).contains(&x.abs()))
                    && (Quat::from_array(rotation).length_squared() - 1.).abs() < 0.01,
                "Invalid rest pose for node {i}"
            );
            let constraint = constraint(&json["nodes"][i]["extensions"]["VRMC_node_constraint"])?;
            for p in [parent, constraint.as_ref().map(|c| c.source)]
                .into_iter()
                .flatten()
            {
                ensure!(p < count, "Invalid constraint source");
                edges[p].push(i);
                dependencies[i] += 1;
            }
            nodes.push(Node {
                name: n.name().unwrap_or("Unnamed").to_owned(),
                parent,
                translation,
                rotation,
                scale,
                constraint,
            });
        }
        let mut order = vec![];
        let mut queue: VecDeque<_> = (0..count).filter(|&i| dependencies[i] == 0).collect();
        while let Some(i) = queue.pop_front() {
            order.push(i);
            for &child in &edges[i] {
                dependencies[child] -= 1;
                if dependencies[child] == 0 {
                    queue.push_back(child)
                }
            }
        }
        ensure!(order.len() == count, "Cyclic skeleton or constraint");
        let mut profile = Profile::default();
        // A mapped GLB has no VRM lookAt method. Allow both calibrated eye
        // bones and manually mapped directional morphs in that case.
        let mut look = LookAt::default();
        if !vrm.is_null() {
            let human = vrm["humanoid"]["humanBones"]
                .as_object()
                .context("Missing VRM humanoid bones")?;
            let mut used = BTreeSet::new();
            for (name, entry) in human {
                let index =
                    usize::try_from(entry["node"].as_u64().context("Missing human bone index")?)?;
                ensure!(
                    index < count && used.insert(index),
                    "Invalid VRM bone: {name}"
                );
                if BONES.contains(&name.as_str()) {
                    profile.bones.insert(name.clone(), index);
                }
            }
            for &(name, parent) in REQUIRED {
                let node = human
                    .get(name)
                    .with_context(|| format!("Missing VRM bone: {name}"))?["node"]
                    .as_u64()
                    .unwrap() as usize;
                if !parent.is_empty() {
                    let ancestor = human[parent]["node"].as_u64().unwrap() as usize;
                    ensure!(
                        std::iter::successors(parents[node], |&i| parents[i])
                            .any(|i| i == ancestor),
                        "Invalid VRM hierarchy: {name}"
                    );
                }
            }
            look = if vrm["lookAt"].is_null() {
                LookAt::default()
            } else {
                serde_json::from_value(vrm["lookAt"].clone())?
            };
            ensure!(
                matches!(look.kind.as_str(), "" | "bone" | "expression"),
                "Unsupported lookAt type"
            );
        }
        let ext = &json["extensions"]["VRMC_springBone"];
        if !ext.is_null() {
            ensure!(
                ext["specVersion"] == "1.0",
                "Unsupported VRMC_springBone version"
            );
            for c in ext["colliders"].as_array().into_iter().flatten() {
                let shape = &c["shape"];
                let capsule = !shape["capsule"].is_null();
                let mut entry = shape[if capsule { "capsule" } else { "sphere" }].clone();
                ensure!(
                    entry.is_object() && (!capsule || entry["tail"].is_array()),
                    "Unsupported collider shape"
                );
                entry["node"] = c["node"].clone();
                profile.colliders.push(serde_json::from_value(entry)?);
            }
            let groups: Vec<Vec<usize>> = ext["colliderGroups"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|g| serde_json::from_value(g["colliders"].clone()))
                .collect::<Result<_, _>>()?;
            ensure!(
                groups
                    .iter()
                    .flatten()
                    .all(|&i| i < profile.colliders.len()),
                "Invalid collider group"
            );
            for s in ext["springs"].as_array().into_iter().flatten() {
                let mut colliders = BTreeSet::new();
                for group in s["colliderGroups"].as_array().into_iter().flatten() {
                    let i =
                        usize::try_from(group.as_u64().context("Invalid collider group index")?)?;
                    colliders.extend(groups.get(i).context("Unknown collider group")?);
                }
                profile.springs.push(Spring {
                    name: s["name"].as_str().unwrap_or("Spring").to_string(),
                    center: serde_json::from_value(s["center"].clone())?,
                    joints: serde_json::from_value(s["joints"].clone())?,
                    colliders: colliders.into_iter().collect(),
                });
            }
        }
        let mut rig = Self {
            nodes,
            order,
            world: vec![Mat4::IDENTITY; count],
            bind: vec![Quat::IDENTITY; count],
            deltas: vec![Quat::IDENTITY; count],
            particles: vec![None; count],
            look,
            profile: Profile::default(),
        };
        rig.configure(profile)?;
        Ok(rig)
    }
    pub fn configure(&mut self, profile: Profile) -> Result<()> {
        let n = self.nodes.len();
        let mut used = BTreeSet::new();
        for (key, &i) in &profile.bones {
            ensure!(
                BONES.contains(&key.as_str()) && i < n && used.insert(i),
                "Invalid or duplicate bone mapping: {key}"
            );
        }
        ensure!(
            within(profile.orientation, 360.)
                && profile.axes.iter().all(|x| x.abs() == 1.)
                && (0.1..=3.).contains(&profile.speed),
            "Invalid axis or speed calibration"
        );
        for (&i, &angle) in &profile.rest {
            ensure!(i < n && within(angle, 360.), "Invalid rest rotation");
        }
        ensure!(
            profile.colliders.len() <= 256 && profile.springs.len() <= 256,
            "Spring/collider budget exceeded"
        );
        for c in &profile.colliders {
            ensure!(
                c.node < n
                    && within(c.offset, 100.)
                    && c.tail.is_none_or(|v| within(v, 100.))
                    && (0.0..=10.).contains(&c.radius),
                "Invalid sphere or capsule"
            );
        }
        let mut simulated = BTreeSet::new();
        let mut pairs = 0usize;
        for s in &profile.springs {
            ensure!(
                s.center.is_none_or(|i| i < n)
                    && (2..=256).contains(&s.joints.len())
                    && s.colliders.len() <= 256
                    && s.colliders.iter().all(|&i| i < profile.colliders.len()),
                "Invalid spring center, joints or collider group"
            );
            pairs += s.joints.len() * s.colliders.len();
            ensure!(pairs <= 32768, "Spring contact budget exceeded");
            for j in &s.joints {
                ensure!(
                    j.node < n
                        && (0.0..=100.).contains(&j.stiffness)
                        && (0.0..=1.).contains(&j.drag_force)
                        && (0.0..=10.).contains(&j.hit_radius)
                        && (0.0..=100.).contains(&j.gravity_power)
                        && within(j.gravity_dir, 1.),
                    "Invalid spring joint"
                );
            }
            for pair in s.joints.windows(2) {
                ensure!(
                    self.nodes[pair[1].node].parent == Some(pair[0].node)
                        && simulated.insert(pair[0].node),
                    "Springs must use distinct parent-child chains"
                );
            }
        }
        let mut bind = vec![Quat::IDENTITY; n];
        let mut world = vec![Mat4::IDENTITY; n];
        for &i in &self.order {
            let node = &self.nodes[i];
            let local = Self::local(node, i, &profile);
            world[i] = node.parent.map_or(Mat4::IDENTITY, |p| world[p]) * local;
            ensure!(
                world[i].is_finite()
                    && world[i].inverse().is_finite()
                    && world[i].determinant() != 0.,
                "Singular rest transform"
            );
            bind[i] = rotation(world[i]);
        }
        self.bind = bind;
        self.world = world;
        self.profile = profile;
        self.reset();
        Ok(())
    }
    fn local(node: &Node, i: usize, p: &Profile) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            node.scale.into(),
            Quat::from_array(node.rotation).normalize()
                * p.rest.get(&i).copied().map_or(Quat::IDENTITY, radians),
            node.translation.into(),
        )
    }
    pub fn reset(&mut self) {
        self.particles.fill(None);
    }
    pub fn update(&mut self, f: &AvatarFrame, dt: f32) {
        self.deltas.fill(Quat::IDENTITY);
        let p = &self.profile;
        let adjust = radians(p.orientation);
        let axes = Vec3::from_array(p.axes);
        let mut apply = |name: &str, q: Quat| {
            if let Some(&i) = p.bones.get(name) {
                let basis = adjust * self.bind[i];
                self.deltas[i] =
                    basis.inverse() * Quat::from_scaled_axis(q.to_scaled_axis() * axes) * basis;
            }
        };
        let torso = radians([-f.body_pitch, f.body_yaw, -f.body_roll]);
        let trunk = ["spine", "chest", "upperChest"];
        let count = trunk
            .iter()
            .filter(|&&name| p.bones.contains_key(name))
            .count();
        for name in trunk {
            apply(name, Quat::IDENTITY.slerp(torso, 1. / count.max(1) as f32));
        }
        let head = if count > 0 {
            torso.inverse()
        } else {
            Quat::IDENTITY
        } * crate::body::head_rotation(f);
        let neck = if p.bones.contains_key("neck") {
            Quat::IDENTITY.slerp(head, 0.4)
        } else {
            Quat::IDENTITY
        };
        apply("neck", neck);
        apply("head", neck.inverse() * head);
        for (arm, names) in [
            (&f.arm_l, ["leftUpperArm", "leftLowerArm", "leftHand"]),
            (&f.arm_r, ["rightUpperArm", "rightLowerArm", "rightHand"]),
        ] {
            for (name, v) in names.into_iter().zip([arm.upper, arm.lower, arm.hand]) {
                apply(
                    name,
                    Quat::from_scaled_axis(Vec3::from_array(v.map(f32::to_radians))),
                );
            }
        }
        if self.look.kind != "expression" {
            for (name, left) in [("leftEye", true), ("rightEye", false)] {
                let [x, y] = self.look.gaze(f, left);
                apply(name, radians([-y, x, 0.]));
            }
        }
        for &i in &self.order {
            let node = &self.nodes[i];
            let parent = node.parent.map_or(Mat4::IDENTITY, |j| self.world[j]);
            let rest = parent * Self::local(node, i, p);
            if let Some(c) = &node.constraint {
                let q = self.deltas[c.source];
                let target = match c.kind {
                    Kind::Rotation => q,
                    Kind::Aim(axis) => {
                        let dir = rotation(rest).inverse()
                            * (origin(self.world[c.source]) - origin(rest));
                        dir.try_normalize()
                            .map_or(Quat::IDENTITY, |v| Quat::from_rotation_arc(axis, v))
                    }
                    Kind::Roll(axis) => {
                        let basis = self.bind[i].inverse() * self.bind[c.source];
                        let local = basis * q * basis.inverse();
                        let r = Quat::from_xyzw(local.x, local.y, local.z, local.w);
                        let v = axis * Vec3::new(r.x, r.y, r.z).dot(axis);
                        let twist = Quat::from_xyzw(v.x, v.y, v.z, r.w);
                        if twist.length_squared() > 1e-8 {
                            twist.normalize()
                        } else {
                            Quat::IDENTITY
                        }
                    }
                };
                self.deltas[i] = self.deltas[i].slerp(target, c.weight);
            }
            self.world[i] = rest * Mat4::from_quat(self.deltas[i]);
        }
        if !p.physics || p.springs.is_empty() {
            return;
        }
        let steps = (dt * p.speed * 60.).ceil().clamp(1., 18.) as usize;
        let h = dt * p.speed / steps as f32;
        for _ in 0..steps {
            for spring in &p.springs {
                let center = spring.center.map_or(Mat4::IDENTITY, |i| self.world[i]);
                let inverse = center.inverse();
                for pair in spring.joints.windows(2) {
                    let joint = &pair[0];
                    let i = joint.node;
                    let child = pair[1].node;
                    let parent = self.nodes[i]
                        .parent
                        .map_or(Mat4::IDENTITY, |p| self.world[p]);
                    let rest = parent * Self::local(&self.nodes[i], i, p);
                    let start = origin(rest);
                    let tail = rest.transform_point3(self.nodes[child].translation.into());
                    let len = tail.distance(start);
                    if len < 1e-6 {
                        continue;
                    }
                    let neutral = (tail - start) / len;
                    let current = inverse.transform_point3(tail);
                    let (last, now) = self.particles[i].unwrap_or((current, current));
                    let mut point = center.transform_point3(now);
                    if h > 0. {
                        point += center.transform_vector3(now - last)
                            * (1. - joint.drag_force).powf(h * 60.)
                            + h * (neutral * joint.stiffness
                                + Vec3::from_array(joint.gravity_dir) * joint.gravity_power);
                        point = start + (point - start).try_normalize().unwrap_or(neutral) * len;
                        for &index in &spring.colliders {
                            let c = &p.colliders[index];
                            let m = self.world[c.node];
                            let a = m.transform_point3(c.offset.into());
                            let ab = m.transform_point3(c.tail.unwrap_or(c.offset).into()) - a;
                            let closest = a + ab
                                * ((point - a).dot(ab) / ab.length_squared().max(1e-10))
                                    .clamp(0., 1.);
                            let radius = joint.hit_radius
                                + c.radius
                                    * m.to_scale_rotation_translation().0.abs().max_element();
                            if point.distance_squared(closest) < radius * radius {
                                let pushed = closest
                                    + (point - closest).try_normalize().unwrap_or(neutral) * radius;
                                point = start
                                    + (pushed - start).try_normalize().unwrap_or(neutral) * len;
                            }
                        }
                        self.particles[i] = Some((now, inverse.transform_point3(point)));
                    }
                    let delta = Quat::from_rotation_arc(
                        neutral,
                        (point - start).try_normalize().unwrap_or(neutral),
                    );
                    let rot = rotation(rest);
                    self.deltas[i] = rot.inverse() * delta * rot;
                    self.world[i] = rest * Mat4::from_quat(self.deltas[i]);
                }
            }
        }
        for &i in &self.order {
            let node = &self.nodes[i];
            self.world[i] = node.parent.map_or(Mat4::IDENTITY, |j| self.world[j])
                * Self::local(node, i, p)
                * Mat4::from_quat(self.deltas[i]);
        }
    }
}
