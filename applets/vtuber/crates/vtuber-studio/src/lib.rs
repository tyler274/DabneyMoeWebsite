#![cfg(any(target_arch = "wasm32", test))]
use serde::Deserialize;
mod body;
mod cloth;
#[cfg(target_arch = "wasm32")]
mod desktop;
mod hair;
mod policy;
#[cfg(test)]
mod resilience;
mod rig;
mod tracking;
mod workspace;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neutral_preserves_defaults_and_skips_unknown_keys() {
        let f = AvatarFrame::default().mix(1., Speech::default());
        assert!(!f.cloth_low);
        assert_eq!(f.view_yaw, 0.);
        assert_eq!(f.control("ParamAngleX"), Some(0.));
        assert_eq!(f.control("ParamEyeLOpen"), Some(0.));
        assert_eq!(f.control("ParamCustom"), None);
    }
    #[test]
    fn smile_survives_silent_audio_and_jaw_returns_to_face_on_disconnect() {
        let face = || AvatarFrame {
            open: 0.8,
            smile: 0.5,
            ..Default::default()
        };
        let f = face().mix(
            25.,
            Speech {
                active: true,
                open: 0.,
                form: -0.2,
            },
        );
        assert_eq!(f.open, 0.);
        assert_eq!(f.smile, 0.5);
        assert_eq!(f.control("ParamMouthForm"), Some(0.3));
        assert_eq!(face().mix(26., Speech::default()).open, 0.8);
    }
    #[test]
    fn tracked_body_controls_are_independent_and_bounded() {
        let frame: AvatarFrame = serde_json::from_str(
            r#"{
            "clothLow": true, "viewYaw": -180,
            "yaw": 15, "bodyYaw": -45, "bodyPitch": 15, "bodyRoll": 90,
            "bodyVisible": 0.5, "armL": {"upper": [0, 0, 80]},
            "armR": {"hand": [120, 120, 120]}
        }"#,
        )
        .unwrap();
        let f = frame.mix(10., Speech::default());
        assert!(f.cloth_low);
        assert_eq!(f.view_yaw, -180.);
        assert_eq!(f.control("ParamAngleX"), Some(0.5));
        assert_eq!(f.control("ParamBodyAngleX"), Some(-0.75));
        assert_eq!(f.control("ParamBodyAngleY"), Some(0.25));
        assert_eq!(f.control("ParamBodyAngleZ"), Some(27.5 / 30.));
        assert_eq!(f.arm_l.upper, [0., 0., 40.]);
        assert!((glam::Vec3::from_array(f.arm_r.hand).length() - 40.).abs() < 1e-4);
    }
    #[test]
    fn cubism_arm_keyforms_use_signed_local_z_and_apply_confidence_once() {
        let controls = |upper: f32, lower: f32, visibility| {
            let arm = |sign: f32| Arm {
                upper: [10., -20., sign * upper],
                lower: [-12., 15., sign * lower],
                ..Default::default()
            };
            let frame = AvatarFrame {
                body_visible: visibility,
                arm_l: arm(1.),
                arm_r: arm(-1.),
                ..Default::default()
            }
            .mix(0., Speech::default());
            ["ParamArmL", "ParamArmR", "ParamElbowL", "ParamElbowR"]
                .map(|id| frame.control(id).unwrap())
        };
        for (upper, lower, value) in [
            (-30., -92., -1.),
            (-15., -46., -0.5),
            (0., 0., 0.),
            (41., 46., 0.5),
            (82., 92., 1.),
        ] {
            assert_eq!(controls(upper, lower, 1.), [value; 4]);
        }
        assert_eq!(controls(120., -120., 1.), [1., 1., -1., -1.]);
        assert_eq!(controls(-120., 120., 1.), [-1., -1., 1., 1.]);
        assert_eq!(controls(82., -46., 0.5), [0.5, 0.5, -0.25, -0.25]);
        assert_eq!(controls(-30., 92., 0.), [0.; 4]);
    }
    #[test]
    fn blink_and_turn_are_independent_and_bounded() {
        let f = AvatarFrame {
            yaw: 50.,
            blink_l: 2.,
            gaze_x: f32::NAN,
            ..Default::default()
        }
        .mix(5., Speech::default());
        assert_eq!(f.gaze_x, 0.);
        assert_eq!(f.control("ParamAngleX"), Some(1.));
        assert_eq!(f.control("ParamEyeLOpen"), Some(-1.));
        assert_eq!(f.control("ParamEyeROpen"), Some(0.));
    }
}

mod studio;

#[derive(Clone, Copy, Default, Deserialize, serde::Serialize)]
#[serde(default, rename_all = "camelCase")]
struct AvatarFrame {
    #[serde(skip)]
    time: f64,
    #[serde(skip_serializing)]
    cloth_low: bool,
    #[serde(skip_serializing)]
    view_yaw: f32,
    yaw: f32,
    pitch: f32,
    roll: f32,
    gaze_x: f32,
    gaze_y: f32,
    blink_l: f32,
    blink_r: f32,
    brow_l: f32,
    brow_r: f32,
    smile: f32,
    open: f32,
    #[serde(skip_serializing)]
    form: f32,
    body_yaw: f32,
    body_pitch: f32,
    body_roll: f32,
    body_visible: f32,
    arm_l: Arm,
    arm_r: Arm,
}

// Parent-relative rotation vectors, in avatar-space degrees.
#[derive(Clone, Copy, Default, Deserialize, serde::Serialize)]
#[serde(default)]
struct Arm {
    upper: [f32; 3],
    lower: [f32; 3],
    hand: [f32; 3],
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Speech {
    active: bool,
    open: f32,
    form: f32,
}

impl AvatarFrame {
    fn control(&self, id: &str) -> Option<f32> {
        // Tracking already mirrors sides and mix applies confidence. Positive lift
        // is +Z on avatar-left (viewer-right), -Z on avatar-right.
        let shoulder = |lift: f32| lift / if lift >= 0. { 82. } else { 30. };
        Some(
            match id {
                "ParamAngleX" => self.yaw / 30.,
                "ParamAngleY" => self.pitch / 30.,
                "ParamAngleZ" => self.roll / 30.,
                "ParamBodyAngleX" => self.body_yaw / 30.,
                "ParamBodyAngleY" => self.body_pitch / 30.,
                "ParamBodyAngleZ" => self.body_roll / 30.,
                "ParamArmL" => shoulder(self.arm_l.upper[2]),
                "ParamArmR" => shoulder(-self.arm_r.upper[2]),
                "ParamElbowL" => self.arm_l.lower[2] / 92.,
                "ParamElbowR" => -self.arm_r.lower[2] / 92.,
                "ParamEyeBallX" => self.gaze_x,
                "ParamEyeBallY" => self.gaze_y,
                "ParamEyeLOpen" => -self.blink_l,
                "ParamEyeROpen" => -self.blink_r,
                "ParamBrowLY" => self.brow_l,
                "ParamBrowRY" => self.brow_r,
                "ParamMouthOpenY" => self.open,
                "ParamMouthForm" => self.smile + self.form,
                "ParamEyeLSmile" | "ParamEyeRSmile" => self.smile,
                _ => return None,
            }
            .clamp(-1., 1.),
        )
    }
    fn mix(mut self, time: f64, speech: Speech) -> Self {
        self.time = time;
        self.view_yaw = limit(self.view_yaw, -360., 360.);
        if speech.active {
            self.open = speech.open;
            self.form = speech.form;
        }
        self.body_visible = limit(self.body_visible, 0., 1.);
        for angle in [
            &mut self.body_yaw,
            &mut self.body_pitch,
            &mut self.body_roll,
        ] {
            *angle = limit(*angle, -55., 55.) * self.body_visible;
        }
        for arm in [&mut self.arm_l, &mut self.arm_r] {
            for (segment, max) in [
                (&mut arm.upper, 155.),
                (&mut arm.lower, 155.),
                (&mut arm.hand, 80.),
            ] {
                let v = glam::Vec3::from_array(segment.map(|x| limit(x, -180., 180.)));
                *segment = (v.clamp_length_max(max) * self.body_visible).to_array();
            }
        }
        for v in [&mut self.yaw, &mut self.pitch, &mut self.roll] {
            *v = limit(*v, -40., 40.);
        }
        for v in [&mut self.gaze_x, &mut self.gaze_y, &mut self.form] {
            *v = limit(*v, -1., 1.);
        }
        for v in [
            &mut self.blink_l,
            &mut self.blink_r,
            &mut self.brow_l,
            &mut self.brow_r,
            &mut self.smile,
            &mut self.open,
        ] {
            *v = limit(*v, 0., 1.);
        }
        self
    }
}
fn limit(v: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() { v.clamp(min, max) } else { 0. }
}
