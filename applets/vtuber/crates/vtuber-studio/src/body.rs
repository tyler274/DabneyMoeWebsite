use super::AvatarFrame;
use glam::{Mat4, Quat, Vec3};

const SPINE1: f32 = 0.25;
const SPINE2: f32 = 0.35;
const CHEST: f32 = 0.40;
const NECK: f32 = 0.40;
const SKIRT: f32 = 0.45;
const SCAPULA: f32 = 0.22;

pub fn head_rotation(f: &AvatarFrame) -> Quat {
    Quat::from_euler(
        glam::EulerRot::YXZ,
        f.yaw.to_radians(),
        -f.pitch.to_radians(),
        -f.roll.to_radians(),
    )
}

fn body_rotation(f: &AvatarFrame) -> Quat {
    Quat::from_euler(
        glam::EulerRot::YXZ,
        f.body_yaw.to_radians(),
        -f.body_pitch.to_radians(),
        -f.body_roll.to_radians(),
    )
}

fn share(q: Quat, amount: f32) -> Quat {
    Quat::IDENTITY.slerp(q, amount)
}

fn arm_rotation(v: [f32; 3]) -> Quat {
    Quat::from_scaled_axis(Vec3::from_array(v) * std::f32::consts::PI / 180.)
}

// Local rotation at the joint bind pivot. Neck and head are relative to the
// already posed chest, so the face keeps the tracked orientation.
pub fn local_rotation(name: &str, f: &AvatarFrame, parent: Mat4) -> Option<Quat> {
    let relative = || Quat::from_mat4(&parent).normalize().inverse() * head_rotation(f);
    Some(match name {
        "Spine1_M" => share(body_rotation(f), SPINE1),
        "Spine2_M" => share(body_rotation(f), SPINE2),
        "Chest_M" => share(body_rotation(f), CHEST),
        "Neck_M" => share(relative(), NECK),
        "Head_M" => relative(),
        "Skirt_JNT" => Quat::from_euler(
            glam::EulerRot::YXZ,
            (f.body_yaw * SKIRT).to_radians(),
            (-f.body_pitch * SKIRT).to_radians(),
            0.,
        ),
        "Scapula_L" => share(arm_rotation(f.arm_l.upper), SCAPULA),
        "Scapula_R" => share(arm_rotation(f.arm_r.upper), SCAPULA),
        "Shoulder_L" => share(arm_rotation(f.arm_l.upper), 1. - SCAPULA),
        "Shoulder_R" => share(arm_rotation(f.arm_r.upper), 1. - SCAPULA),
        "Elbow_L" => arm_rotation(f.arm_l.lower),
        "Elbow_R" => arm_rotation(f.arm_r.lower),
        "Wrist_L" => arm_rotation(f.arm_l.hand),
        "Wrist_R" => arm_rotation(f.arm_r.hand),
        _ => return None,
    })
}

pub fn pivot(parent: Mat4, bind: Mat4, local: Quat) -> Mat4 {
    let origin = bind.transform_point3(Vec3::ZERO);
    parent
        * Mat4::from_translation(origin)
        * Mat4::from_quat(local)
        * Mat4::from_translation(-origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Arm, Speech};
    use std::sync::LazyLock;

    struct Joint {
        name: String,
        parent: Option<usize>,
        bind: Mat4,
    }

    static SKIN: LazyLock<(Vec<Joint>, Vec<usize>)> = LazyLock::new(|| {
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
        (joints, order)
    });

    fn palette(f: &AvatarFrame) -> Vec<Mat4> {
        let (joints, order) = &*SKIN;
        let mut matrices = vec![Mat4::IDENTITY; joints.len()];
        for &i in order {
            let joint = &joints[i];
            let parent = joint.parent.map_or(Mat4::IDENTITY, |p| matrices[p]);
            matrices[i] = if let Some(local) = local_rotation(&joint.name, f, parent) {
                pivot(parent, joint.bind, local)
            } else {
                parent
            };
        }
        matrices
    }

    fn index(name: &str) -> usize {
        SKIN.0.iter().position(|j| j.name == name).unwrap()
    }

    fn origin(matrices: &[Mat4], name: &str) -> Vec3 {
        let i = index(name);
        matrices[i].transform_point3(SKIN.0[i].bind.transform_point3(Vec3::ZERO))
    }

    #[test]
    fn mirrored_arm_lifts_move_only_the_tracked_side() {
        let rest = palette(&AvatarFrame::default());
        for (side, other, rotation) in [("L", "R", 70.), ("R", "L", -70.)] {
            let mut frame = AvatarFrame {
                body_visible: 1.,
                ..Default::default()
            };
            let arm = if side == "L" {
                &mut frame.arm_l
            } else {
                &mut frame.arm_r
            };
            arm.upper = [0., 0., rotation];
            let raised = palette(&frame.mix(0., Speech::default()));
            let shoulder = index(&format!("Shoulder_{side}"));
            let other_shoulder = index(&format!("Shoulder_{other}"));
            let wrist = format!("Wrist_{side}");
            let other_wrist = format!("Wrist_{other}");
            assert!(rest[shoulder].abs_diff_eq(Mat4::IDENTITY, 1e-4));
            assert!(raised[other_shoulder].abs_diff_eq(rest[other_shoulder], 1e-5));
            assert!(origin(&raised, &wrist).y > origin(&rest, &wrist).y + 0.08);
            assert!(origin(&raised, &other_wrist).distance(origin(&rest, &other_wrist)) < 1e-5);
            assert!(
                raised[shoulder]
                    .transform_vector3(Vec3::Y)
                    .distance(Vec3::Y)
                    > 0.2
            );
        }
    }

    #[test]
    fn torso_turn_moves_the_chest_and_keeps_the_tracked_head() {
        let rest = palette(&AvatarFrame::default());
        let turned = palette(&AvatarFrame {
            body_visible: 1.,
            body_yaw: 30.,
            yaw: 20.,
            ..Default::default()
        });
        let face_only = palette(&AvatarFrame {
            yaw: 20.,
            ..Default::default()
        });
        assert!(
            turned[index("Chest_M")]
                .transform_vector3(Vec3::Z)
                .distance(Vec3::Z)
                > 0.05
        );
        let head = turned[index("Head_M")].transform_vector3(Vec3::Z);
        let tracked = face_only[index("Head_M")].transform_vector3(Vec3::Z);
        assert!(
            head.distance(tracked) < 1e-3,
            "head {head:?} tracked {tracked:?}"
        );
        assert!(origin(&turned, "Skirt_JNT").distance(origin(&rest, "Skirt_JNT")) < 1e-4);
        assert!(
            turned[index("Skirt_JNT")]
                .transform_vector3(Vec3::Z)
                .distance(Vec3::Z)
                > 0.02
        );
        assert!(
            turned[index("Neck_M")]
                .transform_vector3(Vec3::Z)
                .distance(turned[index("Chest_M")].transform_vector3(Vec3::Z))
                > 0.01
        );
    }

    #[test]
    fn hidden_body_returns_to_bind_pose() {
        let hidden = AvatarFrame {
            body_visible: 0.,
            body_yaw: 40.,
            arm_l: Arm {
                upper: [0., 0., 80.],
                ..Default::default()
            },
            ..Default::default()
        }
        .mix(0., Speech::default());
        let matrices = palette(&hidden);
        assert!(matrices[index("Shoulder_L")].abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!(matrices[index("Chest_M")].abs_diff_eq(Mat4::IDENTITY, 1e-5));
    }
}
