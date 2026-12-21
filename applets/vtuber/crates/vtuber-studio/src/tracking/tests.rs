use super::landmarks::{Landmark, Score, unpack};
use super::*;
use glam::{EulerRot, vec3};

fn observed(frame: AvatarFrame) -> Option<Observation> {
    Some(Observation {
        frame,
        ..Default::default()
    })
}

fn point(v: Vec3) -> Landmark {
    Landmark {
        x: -v.x,
        y: -v.y,
        z: -v.z,
        visibility: Some(1.),
    }
}

fn rest() -> [Landmark; 33] {
    let mut p = [point(Vec3::ZERO); 33];
    for (i, x) in [(0, -1.), (1, 1.)] {
        p[11 + i] = point(vec3(x * 0.18, 0.45, 0.));
        p[13 + i] = point(vec3(x * 0.28, 0.20, 0.));
        p[15 + i] = point(vec3(x * 0.32, -0.02, 0.));
        p[19 + i] = point(vec3(x * 0.34, -0.08, 0.));
        p[23 + i] = point(vec3(x * 0.10, 0., 0.));
    }
    p
}

#[test]
fn delayed_winks_gaze_and_speech_use_independent_channels() {
    let mut matrix = [0.; 16];
    matrix[0] = 1.;
    matrix[8] = -0.5;
    matrix[10] = 0.866;
    for (left, right) in [(1., 0.), (0., 1.), (1., 1.)] {
        let scores = [
            ("eyeBlinkRight", left),
            ("eyeBlinkLeft", right),
            ("eyeLookInLeft", 0.7),
            ("eyeLookUpLeft", 0.6),
            ("jawOpen", 0.8),
            ("browOuterUpRight", 0.5),
            ("mouthSmileRight", 1.),
        ]
        .map(|(key, score)| Score {
            category_name: key.into(),
            score,
        });
        let mut t = Timeline::default();
        t.push(20., unpack(&matrix, &scores, &[]));
        assert_eq!(t.sample(519., 500.).yaw, 0.);
        let f = t.sample(740., 500.);
        assert!((f.blink_l - left).abs() < 0.001 && (f.blink_r - right).abs() < 0.001);
        assert!(f.yaw > 29. && f.gaze_x > 0.68 && f.gaze_y > 0.58 && f.open > 0.78);
        assert!(f.brow_l > 0.48 && f.brow_r == 0. && f.smile > 0.48);
        assert_eq!(f.body_visible, 0.);
        assert_eq!(t.sample(2740., 500.).yaw, 0.);
        assert!(!t.calibrate(2740.));
    }
}

#[test]
fn torso_rotation_does_not_double_rotate_arms() {
    let p = rest();
    let rotation = Quat::from_euler(EulerRot::YXZ, 0.5, -0.3, 0.2);
    let rotated = p.map(|v| point(rotation * vec3(-v.x, -v.y, -v.z)));
    let mut t = Timeline::default();
    t.push(0., unpack(&[], &[], &p));
    assert!(t.calibrate(1.));
    t.sample(2., 0.);
    t.push(100., unpack(&[], &[], &rotated));
    let f = t.sample(300., 0.);
    assert!(f.body_yaw > 27. && f.body_pitch > 16. && f.body_roll < -10.);
    for arm in [f.arm_l, f.arm_r] {
        for segment in [arm.upper, arm.lower, arm.hand] {
            assert!(Vec3::from_array(segment).length() < 0.001);
        }
    }
}

#[test]
fn mirrored_landmarks_drive_independent_cubism_joints_in_local_degrees() {
    // Build planar segments from joint angles, then turn the entire performer.
    // MediaPipe's right shoulder (12) drives avatar-left, with no second swap.
    let pose = |turn: Quat, lifts: [f32; 2], bends: [f32; 2]| {
        let mut p = rest();
        for (i, sign) in [(0, 1.), (1, -1.)] {
            let segment = |angle: f32| {
                Quat::from_rotation_z((sign * angle).to_radians()) * vec3(sign, -1., 0.) * 0.16
            };
            let elbow = vec3(sign * 0.18, 0.45, 0.) + segment(lifts[i]);
            p[14 - i] = point(elbow);
            p[16 - i] = point(elbow + segment(lifts[i] + bends[i]));
        }
        let world = p.map(|v| point(turn * vec3(-v.x, -v.y, -v.z)));
        unpack(&[], &[], &world)
    };
    let mut t = Timeline::default();
    t.push(0., pose(Quat::IDENTITY, [0.; 2], [0.; 2]));
    assert!(t.calibrate(1.));
    t.sample(2., 0.);
    let turn = Quat::from_euler(EulerRot::YXZ, 0.4, -0.2, 0.15);
    let raised = pose(turn, [41., -15.], [-23., 69.]);
    t.push(1000., raised);
    let controls = |sample: AvatarFrame| {
        let f = sample.mix(0., crate::Speech::default());
        ["ParamArmL", "ParamArmR", "ParamElbowL", "ParamElbowR"].map(|id| f.control(id).unwrap())
    };
    let frame = t.sample(1000., 0.);
    for (segment, degrees) in [
        (frame.arm_l.upper, 41.),
        (frame.arm_r.upper, 15.),
        (frame.arm_l.lower, -23.),
        (frame.arm_r.lower, -69.),
    ] {
        assert!(
            (segment[2] - degrees).abs() < 0.2,
            "{segment:?} vs {degrees}"
        );
    }
    let active = controls(frame);
    for (value, expected) in active.into_iter().zip([0.5, -0.5, -0.25, 0.75]) {
        assert!((value - expected).abs() < 0.005);
    }
    t.push(1001., None);
    for (v, previous) in controls(t.sample(1050., 0.)).into_iter().zip(active) {
        assert!((0.0..1.0).contains(&(v / previous)) && v != 0.);
    }
    assert_eq!(controls(t.sample(2300., 0.)), [0.; 4]);
    t.push(3300., raised);
    assert_eq!(controls(t.sample(3300., 0.)), active);
    assert!(t.calibrate(3301.));
    assert_eq!(controls(t.sample(3302., 0.)), [0.; 4]);
}

#[test]
fn calibration_and_dropout_are_independent() {
    let mut t = Timeline::default();
    t.push(
        0.,
        observed(AvatarFrame {
            blink_l: 0.2,
            yaw: 10.,
            ..Default::default()
        }),
    );
    assert!(t.calibrate(1.));
    let mut p = rest();
    t.push(5., unpack(&[], &[], &p));
    assert!(t.calibrate(6.));
    t.sample(7., 0.);
    p[14] = point(vec3(0.42, 0.45, 0.));
    p[16] = point(vec3(0.62, 0.45, 0.));
    t.push(100., unpack(&[], &[], &p));
    let lift = t.sample(300., 0.);
    assert!(lift.arm_l.upper[2] > 40. && lift.arm_r.upper == [0.; 3]);
    assert_eq!(lift.yaw, 0.);
    p[16].visibility = Some(0.1);
    t.push(800., unpack(&[], &[], &p));
    let lost = t.sample(900., 0.);
    assert!(lost.body_visible > 0.99 && lost.arm_l.upper[2].abs() < 0.01);
    p[11].visibility = Some(0.);
    assert!(unpack(&[], &[], &p).is_none());
    t.push(
        1400.,
        observed(AvatarFrame {
            blink_l: 0.6,
            yaw: 10.,
            ..Default::default()
        }),
    );
    let f = t.sample(1600., 0.);
    assert!(f.body_visible < 0.001 && f.yaw == 0. && (f.blink_l - 0.5).abs() < 0.001);
    t.push(2000., unpack(&[], &[], &rest()));
    let back = t.sample(2100., 0.);
    assert!(back.body_visible > 0.99 && back.blink_l < 0.01);
}

#[test]
fn worker_wire_format_is_flat_and_legacy_poses_still_work() {
    let encoded = serde_json::to_value(unpack(&[], &[], &rest()).unwrap()).unwrap();
    assert_eq!(encoded["faceVisible"], 0.);
    assert_eq!(encoded["bodyVisible"], 1.);
    assert!(encoded["armL"]["upper"].is_array());
    let obs: Observation = serde_json::from_str(r#"{"yaw":12,"blinkL":1}"#).unwrap();
    assert_eq!(obs.face_visible, 1.);
    assert_eq!(obs.frame.yaw, 12.);
    assert_eq!(obs.frame.blink_l, 1.);
    assert_eq!(obs.frame.body_visible, 0.);
}
