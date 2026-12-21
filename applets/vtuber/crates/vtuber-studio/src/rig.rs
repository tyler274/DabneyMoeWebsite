use super::AvatarFrame;
use glam::{Vec3, vec3};
use serde::Deserialize;
use std::collections::HashMap;

type Offsets = HashMap<String, [f32; 3]>;
#[derive(Deserialize)]
pub struct Rig {
    #[serde(rename = "bindWorldTranslationMm")]
    poses: HashMap<String, Offsets>,
}
impl Rig {
    pub fn load() -> Self {
        serde_json::from_str(include_str!(
            "../../../../../public/vtuber/studio/aha/rig.json"
        ))
        .expect("validated Aha rig")
    }
    pub fn joint(&self, name: &str) -> JointMotion {
        let pose =
            |key: &str| Vec3::from_array(self.poses[key].get(name).copied().unwrap_or_default());
        JointMotion {
            left: name.ends_with("_L"),
            eye: matches!(name, "eye_L" | "eye_R"),
            mouth: pose("mouth"),
            smile: pose("smile"),
            brow: pose("brow"),
            blink: pose("blink"),
        }
    }
}
pub struct JointMotion {
    left: bool,
    eye: bool,
    mouth: Vec3,
    smile: Vec3,
    brow: Vec3,
    blink: Vec3,
}
impl JointMotion {
    pub fn meters(&self, f: &AvatarFrame) -> Vec3 {
        let (blink, brow) = if self.left {
            (f.blink_l, f.brow_l)
        } else {
            (f.blink_r, f.brow_r)
        };
        let gaze = if self.eye {
            vec3(4. * f.gaze_x, 3. * f.gaze_y, 0.)
        } else {
            Vec3::ZERO
        };
        (self.mouth * f.open
            + self.smile * f.smile
            + Vec3::X * self.smile.x * f.form * 0.7
            + self.brow * brow
            + self.blink * blink
            + gaze)
            * 0.001
    }
}
#[test]
fn mirror_wink_and_translate_in_meters() {
    let rig = Rig::load();
    let f = AvatarFrame {
        open: 1.,
        blink_l: 1.,
        smile: 1.,
        ..Default::default()
    };
    assert!(
        rig.joint("lipLower_M")
            .meters(&f)
            .abs_diff_eq(vec3(0., -0.011, 0.), 1e-7)
    );
    assert!(
        rig.joint("eyeup_M_L")
            .meters(&f)
            .abs_diff_eq(vec3(0., -0.014, 0.001), 1e-7)
    );
    assert_eq!(rig.joint("eyeup_M_R").meters(&f), Vec3::ZERO);
    let right = AvatarFrame {
        blink_r: 1.,
        ..Default::default()
    };
    assert_eq!(rig.joint("eyeup_M_L").meters(&right), Vec3::ZERO);
    assert!(rig.joint("eyeup_M_R").meters(&right).y < -0.01);
    assert!(
        rig.joint("lipConner_R")
            .meters(&f)
            .abs_diff_eq(vec3(-0.005, 0.006, 0.), 1e-7)
    );
}
