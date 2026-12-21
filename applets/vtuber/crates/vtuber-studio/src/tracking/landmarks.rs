//! MediaPipe world coordinates have +X right, +Y down and +Z away from the
//! lens. Mirror the performer: their right side drives Aha's anatomical left.
use super::{Arm, Observation};
use glam::{EulerRot, Quat, Vec3, vec3};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Score {
    pub category_name: String,
    pub score: f32,
}

#[derive(Clone, Copy, Deserialize)]
pub(super) struct Landmark {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub visibility: Option<f32>,
}

impl Landmark {
    fn point(&self) -> Option<Vec3> {
        let point = vec3(-self.x, -self.y, -self.z);
        (self.visibility.unwrap_or(1.) >= 0.5 && point.is_finite()).then_some(point)
    }
}

fn face(obs: &mut Observation, matrix: &[f32], scores: &[Score]) -> bool {
    if matrix.len() < 11 || scores.is_empty() || !matrix[..11].iter().all(|x| x.is_finite()) {
        return false;
    }
    let f = &mut obs.frame;
    f.yaw = -matrix[8].atan2(matrix[10]).to_degrees();
    f.pitch = matrix[9].clamp(-1., 1.).asin().to_degrees();
    f.roll = matrix[1].atan2(matrix[0]).to_degrees();
    for item in scores {
        let score = super::limit(item.score, 0., 1.);
        match item.category_name.as_str() {
            "eyeLookOutRight" | "eyeLookInLeft" => f.gaze_x += score,
            "eyeLookOutLeft" | "eyeLookInRight" => f.gaze_x -= score,
            "eyeLookUpLeft" | "eyeLookUpRight" => f.gaze_y += score,
            "eyeLookDownLeft" | "eyeLookDownRight" => f.gaze_y -= score,
            "eyeBlinkRight" => f.blink_l = score,
            "eyeBlinkLeft" => f.blink_r = score,
            "browOuterUpRight" => f.brow_l += score,
            "browOuterUpLeft" => f.brow_r += score,
            "browInnerUp" => {
                f.brow_l += score * 0.5;
                f.brow_r += score * 0.5;
            }
            "mouthSmileLeft" | "mouthSmileRight" => f.smile += score * 0.5,
            "jawOpen" => f.open = score,
            _ => {}
        }
    }
    true
}

fn degrees(q: Quat) -> [f32; 3] {
    q.to_scaled_axis().to_array().map(f32::to_degrees)
}

fn arm(p: &[Landmark], side: usize, torso: Quat) -> Option<(Arm, bool)> {
    let shoulder = p[11 + side].point()?;
    let elbow = p[13 + side].point()?;
    let wrist = p[15 + side].point()?;
    let sign = if side == 1 { 1. } else { -1. };
    // Aha's bind axes, expressed in avatar space. Strip each parent's
    // rotation before solving its child to avoid doubling a torso turn.
    let upper_rest = vec3(sign * 0.6996, -0.7141, -0.0325).normalize();
    let lower_rest = vec3(sign * 0.7021, -0.7120, 0.0199).normalize();
    let upper = Quat::from_rotation_arc(
        upper_rest,
        torso.conjugate() * (elbow - shoulder).try_normalize()?,
    );
    let elbow_parent = torso * upper;
    let lower = Quat::from_rotation_arc(
        lower_rest,
        elbow_parent.conjugate() * (wrist - elbow).try_normalize()?,
    );
    let hand = p[19 + side]
        .point()
        .and_then(|index| (index - wrist).try_normalize())
        .map(|v| Quat::from_rotation_arc(lower_rest, (elbow_parent * lower).conjugate() * v));
    Some((
        Arm {
            upper: degrees(upper),
            lower: degrees(lower),
            hand: hand.map_or([0.; 3], degrees),
        },
        hand.is_none(),
    ))
}

fn body(obs: &mut Observation, p: &[Landmark]) -> Option<()> {
    if p.len() < 25 {
        return None;
    }
    let left = p[12].point()?;
    let right = p[11].point()?;
    let across = (left - right).try_normalize()?;
    let up = left + right - p[23].point()? - p[24].point()?;
    let forward = across.cross(up).try_normalize()?;
    let vertical = forward.cross(across);
    let torso = Quat::from_mat3(&glam::Mat3::from_cols(across, vertical, forward)).normalize();
    let (yaw, pitch, roll) = torso.to_euler(EulerRot::YXZ);
    let f = &mut obs.frame;
    f.body_yaw = yaw.to_degrees();
    f.body_pitch = -pitch.to_degrees();
    f.body_roll = -roll.to_degrees();
    f.body_visible = 1.;
    if let Some((arm, hidden)) = arm(p, 1, torso) {
        f.arm_l = arm;
        obs.hand_l_hidden = hidden;
    } else {
        obs.arm_l_hidden = true;
    }
    if let Some((arm, hidden)) = arm(p, 0, torso) {
        f.arm_r = arm;
        obs.hand_r_hidden = hidden;
    } else {
        obs.arm_r_hidden = true;
    }
    Some(())
}

pub(super) fn unpack(matrix: &[f32], scores: &[Score], points: &[Landmark]) -> Option<Observation> {
    let mut obs = Observation::default();
    let face_on = face(&mut obs, matrix, scores);
    let body_on = body(&mut obs, points).is_some();
    obs.face_visible = if face_on { 1. } else { 0. };
    (face_on || body_on).then_some(obs)
}
