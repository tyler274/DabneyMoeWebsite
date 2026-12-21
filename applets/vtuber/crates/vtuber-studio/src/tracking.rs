//! Local tracking. Window capture timestamps include worker latency. No image
//! or landmark data leaves the worker: only reduced observations cross it.
use super::{Arm, AvatarFrame, limit};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

mod landmarks;
#[cfg(test)]
mod tests;
#[cfg(target_arch = "wasm32")]
mod wasm;

const STALE_MS: f64 = 250.;
const HISTORY_MS: f64 = 1500.;
const MAX_FRAMES: usize = 512;

// Old face-only callers omit faceVisible. An explicit zero indicates that
// the body was observed without a face, not a neutral face to calibrate.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Observation {
    #[serde(flatten)]
    frame: AvatarFrame,
    face_visible: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    arm_l_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    arm_r_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hand_l_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hand_r_hidden: bool,
}

impl Default for Observation {
    fn default() -> Self {
        Self {
            frame: AvatarFrame::default(),
            face_visible: 1.,
            arm_l_hidden: false,
            arm_r_hidden: false,
            hand_l_hidden: false,
            hand_r_hidden: false,
        }
    }
}

#[derive(Default)]
struct Timeline {
    history: VecDeque<(f64, Option<Observation>)>,
    baseline: AvatarFrame,
    smooth: AvatarFrame,
    previous_time: Option<f64>,
}

fn blend(previous: f32, target: f32, decay: f32) -> f32 {
    let value = target + (previous - target) * decay;
    if !value.is_finite() || value.abs() < 1e-4 {
        0.
    } else {
        value
    }
}

// Current * inverse(neutral), with a shortest-arc rotation vector in degrees.
fn relative(current: [f32; 3], baseline: [f32; 3]) -> [f32; 3] {
    let rotation = |v: [f32; 3]| Quat::from_scaled_axis(Vec3::from_array(v.map(f32::to_radians)));
    let q = rotation(current) * rotation(baseline).conjugate();
    let q = if q.w < 0. { -q } else { q };
    q.to_scaled_axis().to_array().map(f32::to_degrees)
}

fn smooth_arm(out: &mut Arm, current: Option<Arm>, base: Arm, hand_hidden: bool, decay: f32) {
    let update = |out: &mut [f32; 3], input: Option<[f32; 3]>, base| {
        let target = input.map_or([0.; 3], |v| relative(v, base));
        for (v, dest) in out.iter_mut().zip(target) {
            *v = blend(*v, dest, decay);
        }
    };
    update(&mut out.upper, current.map(|a| a.upper), base.upper);
    update(&mut out.lower, current.map(|a| a.lower), base.lower);
    update(
        &mut out.hand,
        current.filter(|_| !hand_hidden).map(|a| a.hand),
        base.hand,
    );
}

impl Timeline {
    fn push(&mut self, time: f64, pose: Option<Observation>) {
        if !time.is_finite() || self.history.back().is_some_and(|&(last, _)| time < last) {
            return;
        }
        self.history.push_back((time, pose));
        while self.history.len() > MAX_FRAMES
            || self
                .history
                .front()
                .is_some_and(|&(t, _)| time - t > HISTORY_MS)
        {
            self.history.pop_front();
        }
    }

    fn calibrate(&mut self, now: f64) -> bool {
        let Some(&(time, Some(observation))) = self.history.back() else {
            return false;
        };
        if !(0.0..=STALE_MS).contains(&(now - time)) {
            return false;
        }
        let f = observation.frame;
        let base = &mut self.baseline;
        if observation.face_visible > 0. {
            base.yaw = f.yaw;
            base.pitch = f.pitch;
            base.roll = f.roll;
            base.gaze_x = f.gaze_x;
            base.gaze_y = f.gaze_y;
            base.blink_l = f.blink_l;
            base.blink_r = f.blink_r;
            base.brow_l = f.brow_l;
            base.brow_r = f.brow_r;
            base.smile = f.smile;
            base.open = f.open;
        }
        if f.body_visible > 0. {
            base.body_yaw = f.body_yaw;
            base.body_pitch = f.body_pitch;
            base.body_roll = f.body_roll;
            for (arm, input, hidden, hand_hidden) in [
                (
                    &mut base.arm_l,
                    f.arm_l,
                    observation.arm_l_hidden,
                    observation.hand_l_hidden,
                ),
                (
                    &mut base.arm_r,
                    f.arm_r,
                    observation.arm_r_hidden,
                    observation.hand_r_hidden,
                ),
            ] {
                if !hidden {
                    arm.upper = input.upper;
                    arm.lower = input.lower;
                    if !hand_hidden {
                        arm.hand = input.hand;
                    }
                }
            }
        }
        self.history.clear();
        self.smooth = AvatarFrame::default();
        true
    }

    fn sample(&mut self, now: f64, delay: f64) -> AvatarFrame {
        let at = now - delay;
        let pose = self
            .history
            .iter()
            .rev()
            .find(|(t, _)| *t <= at)
            .filter(|(t, _)| at - t < STALE_MS)
            .and_then(|(_, p)| *p);
        let dt = self
            .previous_time
            .replace(now)
            .map_or(16., |t| (now - t).max(0.)) as f32;
        let face = pose.is_some_and(|p| p.face_visible > 0.);
        let obs = pose.unwrap_or_default();
        let f = obs.frame;
        let body = f.body_visible > 0.;
        let base = self.baseline;
        let s = &mut self.smooth;
        let settle = (-dt / 100.).exp();
        let follow = (-dt / 55.).exp();
        let blink = if face { (-dt / 20.).exp() } else { settle };
        let face_decay = if face { follow } else { settle };
        let body_decay = if body { follow } else { settle };
        for (out, value, neutral, range) in [
            (&mut s.yaw, f.yaw, base.yaw, 60.),
            (&mut s.pitch, f.pitch, base.pitch, 60.),
            (&mut s.roll, f.roll, base.roll, 60.),
            (&mut s.gaze_x, f.gaze_x, base.gaze_x, 1.),
            (&mut s.gaze_y, f.gaze_y, base.gaze_y, 1.),
        ] {
            let target = if face {
                limit(value - neutral, -range, range)
            } else {
                0.
            };
            *out = blend(*out, target, face_decay);
        }
        for (out, value, neutral, decay) in [
            (&mut s.blink_l, f.blink_l, base.blink_l, blink),
            (&mut s.blink_r, f.blink_r, base.blink_r, blink),
            (&mut s.brow_l, f.brow_l, base.brow_l, face_decay),
            (&mut s.brow_r, f.brow_r, base.brow_r, face_decay),
            (&mut s.smile, f.smile, base.smile, face_decay),
            (&mut s.open, f.open, base.open, face_decay),
        ] {
            let target = if face {
                limit((value - neutral) / (1. - neutral).max(0.2), 0., 1.)
            } else {
                0.
            };
            *out = blend(*out, target, decay);
        }
        s.body_visible = blend(s.body_visible, limit(f.body_visible, 0., 1.), body_decay);
        for (out, value, neutral) in [
            (&mut s.body_yaw, f.body_yaw, base.body_yaw),
            (&mut s.body_pitch, f.body_pitch, base.body_pitch),
            (&mut s.body_roll, f.body_roll, base.body_roll),
        ] {
            let target = if body {
                limit(value - neutral, -60., 60.)
            } else {
                0.
            };
            *out = blend(*out, target, body_decay);
        }
        smooth_arm(
            &mut s.arm_l,
            (body && !obs.arm_l_hidden).then_some(f.arm_l),
            base.arm_l,
            obs.hand_l_hidden,
            body_decay,
        );
        smooth_arm(
            &mut s.arm_r,
            (body && !obs.arm_r_hidden).then_some(f.arm_r),
            base.arm_r,
            obs.hand_r_hidden,
            body_decay,
        );
        *s
    }
}
