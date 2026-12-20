#![cfg(any(target_arch = "wasm32", test))]
use serde::Deserialize;
mod hair;
mod policy;
#[cfg(test)]
mod resilience;
mod rig;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neutral_preserves_defaults_and_skips_unknown_keys() {
        let f = AvatarFrame::default().mix(1., Speech::default());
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

#[cfg(target_arch = "wasm32")]
mod studio;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AvatarFrame {
    #[serde(skip)]
    time: f64,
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
    form: f32,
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
        Some(
            match id {
                "ParamAngleX" => self.yaw / 30.,
                "ParamAngleY" => self.pitch / 30.,
                "ParamAngleZ" => self.roll / 30.,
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
        if speech.active {
            self.open = speech.open;
            self.form = speech.form;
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
