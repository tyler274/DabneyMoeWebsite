//! Aha's tip-only springs for narrow trim and the low quality preset.
use glam::{Mat4, Quat, Vec3};

const STEP_MS: f64 = 1000. / 120.;
const DT: f32 = 1. / 120.;

struct Link {
    joint: usize,
    attach: usize,
    root: Vec3,
    tip_bind: Vec3,
    axis: Vec3,
    length: f32,
    frequency: f32,
    max_swing: f32,
    clearance: f32,
    pos: Vec3,
    vel: Vec3,
}

struct Capsule {
    a: usize,
    b: usize,
    a_bind: Vec3,
    b_bind: Vec3,
    radius: f32,
}

type PosedCapsule = (Vec3, Vec3, f32);

impl Capsule {
    fn posed(&self, palette: &[Mat4]) -> PosedCapsule {
        (
            palette[self.a].transform_point3(self.a_bind),
            palette[self.b].transform_point3(self.b_bind),
            self.radius,
        )
    }
}

// Only the rigid attachment and collider joints need pose history.
struct Driver {
    joint: usize,
    bind: Vec3,
    previous: Mat4,
    current: Mat4,
}

impl Driver {
    fn at(&self, t: f32) -> Mat4 {
        if t >= 1. || self.previous == self.current {
            return self.current;
        }
        let rotation = Quat::from_mat4(&self.previous)
            .normalize()
            .slerp(Quat::from_mat4(&self.current).normalize(), t);
        // Interpolate the posed joint origin, not the matrix's offset from world zero.
        let pivot = self
            .previous
            .transform_point3(self.bind)
            .lerp(self.current.transform_point3(self.bind), t);
        Mat4::from_rotation_translation(rotation, pivot - rotation * self.bind)
    }
}

#[derive(Default)]
pub(super) struct Chains {
    links: Vec<Link>,
    tails: Vec<(usize, usize)>,
    capsules: Vec<Capsule>,
    posed: Vec<PosedCapsule>,
    drivers: Vec<Driver>,
    last: Option<f64>,
    remainder: f64,
}

fn cloth_name(name: &str) -> bool {
    name.starts_with("RibbonL_")
        || name.starts_with("RibbonR_")
        || name.starts_with("ShoulderRibbon")
        || name.starts_with("ShoulerRibbon")
        || name.starts_with("NeckRibbon")
        || name.starts_with("NecRibbon")
        || (name.starts_with("Skirt") && name != "Skirt_JNT")
}

fn closest(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let denom = ab.length_squared();
    if denom < 1e-10 {
        a
    } else {
        a + ab * ((p - a).dot(ab) / denom).clamp(0., 1.)
    }
}

impl Link {
    fn collide(&self, mut tip: Vec3, capsules: &[PosedCapsule]) -> Vec3 {
        for &(a, b, radius) in capsules {
            let c = closest(tip, a, b);
            let delta = tip - c;
            let dist = delta.length();
            let need = radius.min(self.clearance);
            if dist < need {
                let normal = if dist > 1e-5 { delta / dist } else { Vec3::Z };
                tip = c + normal * need;
            }
        }
        tip
    }

    fn advance(&mut self, parent: Mat4, capsules: &[PosedCapsule]) {
        let pivot = parent.transform_point3(self.root);
        let rest = parent.transform_point3(self.tip_bind);
        let follow = (rest - pivot).normalize_or(self.axis);
        let w = self.frequency;
        self.vel += ((rest - self.pos) * (w * w) - self.vel * (1.8 * w)) * DT;
        self.pos += self.vel * DT;
        let mut dir = (self.pos - pivot).normalize_or(follow);
        let swing = Quat::from_rotation_arc(follow, dir).to_scaled_axis();
        if swing.length() > self.max_swing {
            dir = Quat::from_scaled_axis(swing.clamp_length_max(self.max_swing)) * follow;
        }
        let tip = self.collide(pivot + dir * self.length, capsules);
        dir = (tip - pivot).normalize_or(follow);
        self.pos = self.collide(pivot + dir * self.length, capsules);
        self.vel *= 0.92;
    }

    fn write(&self, palette: &mut [Mat4]) {
        let parent = palette[self.attach];
        let pivot = parent.transform_point3(self.root);
        let dir = (self.pos - pivot).normalize_or(self.axis);
        let parent_rot = Quat::from_mat4(&parent).normalize();
        let local = parent_rot.inverse() * dir;
        let rotation =
            parent_rot * Quat::from_rotation_arc(self.axis, local.normalize_or(self.axis));
        palette[self.joint] =
            Mat4::from_rotation_translation(rotation, pivot - rotation * self.root);
    }
}

impl Chains {
    pub(super) fn new<'a>(
        glb: &gltf::Gltf,
        bones: impl Iterator<Item = (usize, &'a str, Option<usize>, Vec3)>,
    ) -> Self {
        let mut bones: Vec<_> = bones.collect();
        let count = bones.iter().map(|b| b.0).max().map_or(0, |i| i + 1);
        let mut parents = vec![None; count];
        for &(joint, _, parent, _) in &bones {
            parents[joint] = parent;
        }
        bones.sort_by_cached_key(|&(joint, _, parent, _)| {
            let depth = std::iter::successors(parent, |&p| parents.get(p).copied().flatten())
                .take(count)
                .count();
            (depth, joint)
        });
        let mut weighted = vec![false; count];
        for primitive in glb.meshes().flat_map(|mesh| mesh.primitives()) {
            let reader = primitive.reader(|_| glb.blob.as_deref());
            let (Some(joints), Some(weights)) = (reader.read_joints(0), reader.read_weights(0))
            else {
                continue;
            };
            for (ids, ws) in joints.into_u16().zip(weights.into_f32()) {
                for (id, weight) in ids.into_iter().zip(ws) {
                    if weight > 0. && (id as usize) < count {
                        weighted[id as usize] = true;
                    }
                }
            }
        }
        // A helper joint may carry no weights itself but still drive a weighted descendant.
        for &(joint, name, parent, _) in bones.iter().rev() {
            if cloth_name(name)
                && weighted[joint]
                && let Some(p) = parent
            {
                weighted[p] = true;
            }
        }
        let mut cloth = Self::default();
        let mut add_capsule = |a: &str, b: &str, radius| {
            let find = |name: &str| bones.iter().find(|bone| bone.1 == name);
            if let (Some(&(a, _, _, a_bind)), Some(&(b, _, _, b_bind))) = (find(a), find(b)) {
                cloth.capsules.push(Capsule {
                    a,
                    b,
                    a_bind,
                    b_bind,
                    radius,
                });
            }
        };
        add_capsule("Chest_M", "Skirt_JNT", 0.11);
        add_capsule("Skirt_JNT", "Skirt_JNT", 0.13);
        for (shoulder, elbow, wrist) in [
            ("Shoulder_L", "Elbow_L", "Wrist_L"),
            ("Shoulder_R", "Elbow_R", "Wrist_R"),
        ] {
            add_capsule(shoulder, elbow, 0.042);
            add_capsule(elbow, wrist, 0.036);
        }
        cloth.posed.reserve(cloth.capsules.len());
        let mut drivers = vec![false; count];
        for c in &cloth.capsules {
            drivers[c.a] = true;
            drivers[c.b] = true;
        }
        let mut simulated = vec![false; count];
        for &(joint, name, parent, root) in &bones {
            if !cloth_name(name) {
                continue;
            }
            let attach = parent.unwrap_or(joint);
            if !weighted[joint] {
                cloth.tails.push((joint, attach));
                continue;
            }
            if !simulated[attach] && attach != joint {
                drivers[attach] = true;
            }
            simulated[joint] = true;
            let child = bones.iter().find(|b| b.2 == Some(joint) && cloth_name(b.1));
            let tip_bind = child.map_or_else(
                || {
                    let parent_root = bones.iter().find(|b| b.0 == attach).map_or(root, |b| b.3);
                    root + (root - parent_root).normalize_or(Vec3::NEG_Y) * 0.04
                },
                |c| c.3,
            );
            let delta = tip_bind - root;
            let length = delta.length();
            let skirt = name.starts_with("Skirt");
            // Preserve the old spring's bind-pose clearance limit, computed once per tip.
            let clearance = cloth
                .capsules
                .iter()
                .map(|c| {
                    c.radius
                        .min(tip_bind.distance(closest(tip_bind, c.a_bind, c.b_bind)))
                })
                .fold(f32::INFINITY, f32::min);
            cloth.links.push(Link {
                joint,
                attach,
                root,
                tip_bind,
                axis: if length > 0. {
                    delta / length
                } else {
                    Vec3::NEG_Y
                },
                length: length.max(0.001),
                frequency: if skirt { 16. } else { 22. },
                max_swing: if skirt { 0.7 } else { 1.05 },
                clearance,
                pos: tip_bind,
                vel: Vec3::ZERO,
            });
        }
        for &(joint, _, _, bind) in &bones {
            if drivers[joint] {
                cloth.drivers.push(Driver {
                    joint,
                    bind,
                    previous: Mat4::IDENTITY,
                    current: Mat4::IDENTITY,
                });
            }
        }
        cloth
    }

    pub(super) fn reset(&mut self) {
        self.last = None;
        self.remainder = 0.;
        for link in &mut self.links {
            link.pos = link.tip_bind;
            link.vel = Vec3::ZERO;
        }
    }

    fn pose_capsules(&mut self, palette: &[Mat4]) {
        self.posed.clear();
        self.posed
            .extend(self.capsules.iter().map(|c| c.posed(palette)));
    }

    pub(super) fn apply(&mut self, now: f64, palette: &mut [Mat4]) {
        let elapsed = self.last.map_or(f64::INFINITY, |last| now - last);
        let restart = !(0.0..=100.).contains(&elapsed);
        if restart {
            self.reset();
        }
        self.last = now.is_finite().then_some(now);
        for driver in &mut self.drivers {
            driver.previous = driver.current;
            driver.current = palette[driver.joint];
        }
        if restart {
            for link in &mut self.links {
                link.pos = palette[link.attach].transform_point3(link.tip_bind);
                link.write(palette);
            }
        } else {
            // Bound catch-up at 12 ticks by resetting on gaps over 100 ms. A tiny
            // tolerance avoids losing a tick to the inexact representation of 1/120.
            self.remainder += elapsed;
            let mut stepped = false;
            while self.remainder + 1e-8 >= STEP_MS {
                self.remainder = (self.remainder - STEP_MS).max(0.);
                let t = (1. - self.remainder / elapsed) as f32;
                for driver in &self.drivers {
                    palette[driver.joint] = driver.at(t);
                }
                self.pose_capsules(palette);
                for link in &mut self.links {
                    link.advance(palette[link.attach], &self.posed);
                    link.write(palette);
                }
                stepped = true;
            }
            // Each render starts from a fresh rigid palette, including duplicate
            // timestamps. Reattach to the current frame without integrating again.
            for driver in &self.drivers {
                palette[driver.joint] = driver.current;
            }
            if !stepped || self.remainder > 0. {
                for link in &self.links {
                    link.write(palette);
                }
            }
        }
        for &(joint, parent) in &self.tails {
            palette[joint] = palette[parent];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body;
    use crate::{Arm, AvatarFrame, Speech};

    struct Joint {
        name: String,
        parent: Option<usize>,
        bind: Mat4,
    }

    fn model() -> (gltf::Gltf, Vec<Joint>, Vec<usize>) {
        let glb = gltf::Gltf::open(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../public/vtuber/studio/aha/aha.glb"
        ))
        .unwrap();
        let skin = glb.skins().next().unwrap();
        let data = glb.blob.as_deref().unwrap();
        let mut parents = vec![None; glb.nodes().len()];
        for (i, node) in skin.joints().enumerate() {
            for child in node.children() {
                parents[child.index()] = Some(i);
            }
        }
        let inverse = skin
            .reader(|_| Some(data))
            .read_inverse_bind_matrices()
            .unwrap();
        let joints: Vec<_> = skin
            .joints()
            .zip(inverse)
            .map(|(node, m)| Joint {
                name: node.name().unwrap_or_default().to_owned(),
                parent: parents[node.index()],
                bind: Mat4::from_cols_array_2d(&m).inverse(),
            })
            .collect();
        let mut order: Vec<_> = (0..joints.len()).collect();
        order.sort_by_key(|&i| {
            std::iter::successors(joints[i].parent, |&p| joints[p].parent).count()
        });
        (glb, joints, order)
    }

    fn cloth_of(glb: &gltf::Gltf, joints: &[Joint]) -> Chains {
        Chains::new(
            glb,
            joints
                .iter()
                .enumerate()
                .map(|(i, j)| (i, j.name.as_str(), j.parent, j.bind.w_axis.truncate())),
        )
    }

    fn rigid(joints: &[Joint], order: &[usize], f: &AvatarFrame) -> Vec<Mat4> {
        let mut matrices = vec![Mat4::IDENTITY; joints.len()];
        for &i in order {
            let joint = &joints[i];
            let parent = joint.parent.map_or(Mat4::IDENTITY, |p| matrices[p]);
            matrices[i] = if let Some(local) = body::local_rotation(&joint.name, f, parent) {
                body::pivot(parent, joint.bind, local)
            } else {
                parent
            };
        }
        matrices
    }

    fn index(joints: &[Joint], name: &str) -> usize {
        joints.iter().position(|j| j.name == name).unwrap()
    }

    fn point(matrices: &[Mat4], joints: &[Joint], name: &str) -> Vec3 {
        let i = index(joints, name);
        matrices[i].transform_point3(joints[i].bind.w_axis.truncate())
    }

    #[test]
    fn bind_pose_holds_ribbon_tips() {
        let (glb, joints, order) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let mut matrices = rigid(&joints, &order, &AvatarFrame::default());
        cloth.apply(0., &mut matrices);
        cloth.apply(16., &mut matrices);
        for i in cloth
            .links
            .iter()
            .map(|l| l.joint)
            .chain(cloth.tails.iter().map(|t| t.0))
        {
            let bind = joints[i].bind.w_axis.truncate();
            let posed = matrices[i].transform_point3(bind);
            assert!(
                posed.distance(bind) < 0.001,
                "{} moved {} m",
                joints[i].name,
                posed.distance(bind)
            );
        }
    }

    #[test]
    fn left_shoulder_turn_lags_then_settles() {
        let (glb, joints, order) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let rest = AvatarFrame::default();
        let turned = AvatarFrame {
            body_visible: 1.,
            arm_l: Arm {
                upper: [0., 0., 55.],
                ..Default::default()
            },
            ..Default::default()
        };
        let mut matrices = rigid(&joints, &order, &rest);
        cloth.apply(0., &mut matrices);
        let right_rest = point(&matrices, &joints, "RibbonR_04_JNT");
        let lower_rest = point(&matrices, &joints, "RibbonL_06_JNT");
        matrices = rigid(&joints, &order, &turned);
        cloth.apply(16., &mut matrices);
        let root = point(&matrices, &joints, "RibbonL_01_JNT");
        let root_rigid = point(&rigid(&joints, &order, &turned), &joints, "RibbonL_01_JNT");
        assert!(
            root.distance(root_rigid) < 0.03,
            "RibbonL_01 left the shoulder by {}",
            root.distance(root_rigid)
        );
        let lower_early = point(&matrices, &joints, "RibbonL_06_JNT");
        let lower_rigid = point(&rigid(&joints, &order, &turned), &joints, "RibbonL_06_JNT");
        assert!(
            lower_early.distance(lower_rigid) > 0.01,
            "lower link followed the shoulder rigidly"
        );
        assert!(
            lower_early.distance(lower_rest) < lower_rigid.distance(lower_rest),
            "lower link did not lag the shoulder"
        );
        for step in 1..=120 {
            matrices = rigid(&joints, &order, &turned);
            cloth.apply(16. + step as f64 * 1000. / 60., &mut matrices);
        }
        let settled = point(&matrices, &joints, "RibbonL_06_JNT");
        matrices = rigid(&joints, &order, &turned);
        cloth.apply(16. + 126. * 1000. / 60., &mut matrices);
        let later = point(&matrices, &joints, "RibbonL_06_JNT");
        assert!(
            settled.distance(later) < 0.001,
            "lower link still moving {} m after 2 s",
            settled.distance(later)
        );
        assert!(
            settled.distance(lower_early) > 0.01,
            "lower link never left the lagged pose"
        );
        let right = point(&matrices, &joints, "RibbonR_04_JNT");
        assert!(
            right.distance(right_rest) < 0.002,
            "right ribbon moved with the left shoulder"
        );
    }

    #[test]
    fn ribbon_tip_leaves_a_capsule() {
        let (glb, joints, order) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let mut matrices = rigid(&joints, &order, &AvatarFrame::default());
        cloth.apply(0., &mut matrices);
        let link = cloth
            .links
            .iter()
            .position(|l| joints[l.joint].name == "RibbonL_04_JNT")
            .unwrap();
        let inside = point(&matrices, &joints, "Chest_M");
        cloth.links[link].pos = inside;
        cloth.links[link].vel = Vec3::ZERO;
        cloth.apply(16., &mut matrices);
        let tip = cloth.links[link].pos;
        for &(a, b, radius) in &cloth.posed {
            let need = radius.min(cloth.links[link].clearance);
            let dist = tip.distance(closest(tip, a, b));
            assert!(
                dist + 1e-4 >= need,
                "tip stayed inside a capsule: {dist} < {need}"
            );
        }
        assert!(
            tip.distance(inside) > 0.02,
            "tip was not pushed out of the chest"
        );
    }

    #[test]
    fn skirt_ribbon_stays_on_its_skirt_parent() {
        let (glb, joints, order) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let turned = AvatarFrame {
            body_visible: 1.,
            body_yaw: 25.,
            ..Default::default()
        };
        let mut matrices = rigid(&joints, &order, &turned);
        cloth.apply(0., &mut matrices);
        cloth.apply(16., &mut matrices);
        let parent = index(&joints, "Skirt_JNT");
        let ribbon = index(&joints, "SkirtRibbonB_a_00_JNT");
        let bind = joints[ribbon].bind.w_axis.truncate();
        let attached = matrices[parent].transform_point3(bind);
        let posed = matrices[ribbon].transform_point3(bind);
        assert!(
            posed.distance(attached) < 0.002,
            "skirt ribbon left Skirt_JNT"
        );
    }

    #[test]
    fn weighted_trim_is_not_pruned_with_the_unweighted_tails() {
        let (glb, joints, _) = model();
        let cloth = cloth_of(&glb, &joints);
        // RibbonL_09 has only secondary weights. Dominant-weight filtering loses it.
        for name in [
            "RibbonL_09_JNT",
            "ShoulerRibbonR_b_06_JNT",
            "NecRibbon_b_02_JNT",
            "SkirtOrigRibbonL_b_03_JNT",
        ] {
            assert!(
                cloth.links.iter().any(|l| joints[l.joint].name == name),
                "lost {name}"
            );
        }
        assert!(
            cloth
                .tails
                .iter()
                .any(|&(j, _)| joints[j].name == "RibbonL_10_JNT")
        );
    }

    #[test]
    fn repeated_and_subtick_frames_repose_without_advancing() {
        let (glb, joints, _) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let mut palette = vec![Mat4::IDENTITY; joints.len()];
        cloth.apply(0., &mut palette);
        let moved = Mat4::from_translation(Vec3::X * 0.03);
        palette.fill(moved);
        cloth.apply(10., &mut palette);
        let expected = palette.clone();
        assert_ne!(expected[index(&joints, "RibbonL_02_JNT")], moved);
        let state: Vec<_> = cloth.links.iter().map(|l| (l.pos, l.vel)).collect();
        for time in [10., 10., 16.] {
            palette.fill(moved);
            cloth.apply(time, &mut palette);
            assert_eq!(palette, expected);
            assert!(
                cloth
                    .links
                    .iter()
                    .map(|l| (l.pos, l.vel))
                    .eq(state.iter().copied())
            );
        }
        assert!((cloth.remainder - (16. - STEP_MS)).abs() < 1e-8);
        cloth.apply(2. * STEP_MS, &mut palette);
        assert!(cloth.remainder < 1e-8);
        assert_ne!(palette, expected);
    }

    #[test]
    fn equal_linear_motion_uses_the_same_ticks_at_different_frame_rates() {
        let (glb, joints, _) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let mut replay = |hz: usize| {
            cloth.reset();
            let mut palette = vec![Mat4::IDENTITY; joints.len()];
            // 200 ms of constant-velocity translation with an exact final sample.
            for frame in 0..=hz.div_ceil(5) {
                let now = (frame as f64 * 1000. / hz as f64).min(200.);
                let pose = Mat4::from_translation(Vec3::X * (now as f32 * 0.0005));
                palette.fill(pose);
                cloth.apply(now, &mut palette);
                assert_eq!(palette[index(&joints, "Elbow_L")], pose);
            }
            assert!(
                cloth.remainder < 1e-8,
                "{hz} Hz retained {} ms",
                cloth.remainder
            );
            cloth.links.iter().map(|l| l.pos).collect::<Vec<_>>()
        };
        let reference = replay(120);
        for hz in [10, 15, 30, 60, 144] {
            let error = replay(hz)
                .iter()
                .zip(&reference)
                .map(|(a, b)| a.distance(*b))
                .fold(0., f32::max);
            assert!(error < 0.0001, "{hz} Hz deviated by {error} m");
        }
    }

    #[test]
    fn reset_and_clock_discontinuities_restart_at_the_current_pose() {
        let (glb, joints, _) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let mut palette = vec![Mat4::IDENTITY; joints.len()];
        for now in [20., -1., 111., f64::NAN] {
            cloth.reset();
            cloth.apply(0., &mut palette);
            palette.fill(Mat4::from_translation(Vec3::Y * 0.02));
            cloth.apply(10., &mut palette);
            if now == 20. {
                cloth.reset();
                assert_eq!(cloth.last, None);
            }
            palette.fill(Mat4::IDENTITY);
            cloth.apply(now, &mut palette);
            assert_eq!(cloth.last, now.is_finite().then_some(now));
            assert_eq!(cloth.remainder, 0.);
            assert!(
                cloth
                    .links
                    .iter()
                    .all(|l| l.vel == Vec3::ZERO && l.pos.distance(l.tip_bind) < 1e-4)
            );
        }
    }

    // Zero-based primitive and triangle in the shipped Aha GLB. Check the weights
    // too, so a re-export can't silently substitute some other garment or rigid mesh.
    fn ribbon_triangle(glb: &gltf::Gltf, joints: &[Joint], palette: &[Mat4]) -> [Vec3; 3] {
        let primitive = glb.meshes().flat_map(|m| m.primitives()).nth(1).unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let mut ids = reader.read_indices().unwrap().into_u32().skip(3375 * 3);
        std::array::from_fn(|_| {
            let i = ids.next().unwrap() as usize;
            let pos = Vec3::from_array(reader.read_positions().unwrap().nth(i).unwrap());
            let indices = reader.read_joints(0).unwrap().into_u16().nth(i).unwrap();
            let weights = reader.read_weights(0).unwrap().into_f32().nth(i).unwrap();
            assert!((weights.iter().sum::<f32>() - 1.).abs() < 1e-4);
            assert_eq!(joints[indices[0] as usize].name, "RibbonL_02_JNT");
            indices
                .into_iter()
                .zip(weights)
                .filter(|&(_, w)| w > 0.)
                .map(|(id, w)| {
                    let j = id as usize;
                    assert!(joints[j].name.starts_with("RibbonL_"));
                    palette[j].transform_point3(pos) * w
                })
                .sum()
        })
    }

    // Two-sided segment/triangle test independent of the spring's point projection.
    fn crossing(start: Vec3, end: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
        let dir = end - start;
        let h = dir.cross(c - a);
        let det = (b - a).dot(h);
        assert!(det.abs() > 1e-10);
        let p = start - a;
        let q = p.cross(b - a);
        let u = p.dot(h) / det;
        let v = dir.dot(q) / det;
        let t = (c - a).dot(q) / det;
        assert!(u > 0. && v > 0. && u + v < 1. && (0.0..=1.).contains(&t));
        start.lerp(end, t)
    }

    #[test]
    fn prior_springs_miss_weighted_ribbon_midspan_with_both_tips_clear() {
        let (glb, joints, order) = model();
        let mut cloth = cloth_of(&glb, &joints);
        let forearm = cloth
            .capsules
            .iter()
            .position(|c| joints[c.a].name == "Elbow_L" && joints[c.b].name == "Wrist_L")
            .unwrap();
        let mut palette = Vec::new();
        for frame in 0..=36 {
            let t = frame as f32 / 36.;
            let now = frame as f64 * 1000. / 120.;
            let pose = AvatarFrame {
                body_visible: 1.,
                arm_l: Arm {
                    upper: [20., 10., 0.],
                    lower: [0., -40. * t, -100. * t],
                    ..Default::default()
                },
                ..Default::default()
            }
            .mix(now, Speech::default());
            palette = rigid(&joints, &order, &pose);
            if frame == 0 {
                cloth.apply(now, &mut palette);
                let (a, b, r) = cloth.capsules[forearm].posed(&palette);
                // Entire starting triangle is on the clear side of a separating plane.
                assert!(
                    ribbon_triangle(&glb, &joints, &palette)
                        .iter()
                        .all(|p| p.x < a.x.min(b.x) - r)
                );
                continue;
            }
            // Reproduce the pre-fix single tick at 120 Hz: all springs read the
            // fresh rigid palette, then write their results in a separate pass.
            cloth.pose_capsules(&palette);
            for link in &mut cloth.links {
                link.advance(palette[link.attach], &cloth.posed);
            }
            for link in &cloth.links {
                link.write(&mut palette);
            }
        }
        let (elbow, wrist, radius) = cloth.capsules[forearm].posed(&palette);
        let gap_mm = |p: Vec3| (p.distance(closest(p, elbow, wrist)) - radius) * 1000.;
        let [root, tip] =
            ["RibbonL_02_JNT", "RibbonL_03_JNT"].map(|name| point(&palette, &joints, name));
        let ends = [root, tip].map(gap_mm);
        let springs = ["RibbonL_01_JNT", "RibbonL_02_JNT"].map(|name| {
            let link = cloth
                .links
                .iter()
                .find(|l| joints[l.joint].name == name)
                .unwrap();
            gap_mm(link.pos)
        });
        let tri = ribbon_triangle(&glb, &joints, &palette);
        let contact = crossing(elbow, wrist, tri);
        let fraction = (contact - root).dot(tip - root) / root.distance_squared(tip);
        let gaps = tri.map(gap_mm);
        println!(
            "legacy at 300 ms: spring tips {springs:?} mm, rendered ends {ends:?} mm, triangle 1:3375 gaps {gaps:?} mm, crossing {fraction:.5} at {contact:?}, gap {:.3} mm",
            gap_mm(contact)
        );
        assert!((0.49..0.51).contains(&fraction));
        assert!((gap_mm(contact) + 36.).abs() < 0.01);
        for (actual, measured) in springs
            .into_iter()
            .chain(ends)
            .chain(gaps)
            .zip([32.325, 37.460, 32.448, 37.346, -33.734, -17.369, -27.671])
        {
            assert!(
                (actual - measured).abs() < 0.1,
                "gap {actual} vs {measured} mm"
            );
        }
    }
}
