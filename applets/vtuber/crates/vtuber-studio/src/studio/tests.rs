use super::*;
use ayagami::pose::Key;
use serde_json::json;
use std::io::Write;

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for &(name, data) in entries {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn archive_selection_traversal_versions_and_texture_budget() {
    let data = archive(&[
        ("z.model3.json", br#"{"Version":77}"#),
        (
            "a/m.model3.json",
            br#"{"Version":3,"FileReferences":{"Moc":"../x.moc3","Textures":["a.png"]}}"#,
        ),
    ]);
    assert_eq!(
        cubism::models(&data).unwrap(),
        ["a/m.model3.json", "z.model3.json"]
    );
    let error = |p| {
        cubism::Bundle::load(&data, p, 4096)
            .err()
            .unwrap()
            .to_string()
    };
    assert!(error("").contains("relative ZIP"));
    assert!(error("z.model3.json").contains("Unsupported"));
    assert!(error("missing").contains("Unknown"));
    for path in [
        "/test.model3.json",
        "../x.model3.json",
        "C:/x.model3.json",
        "test\\a.model3.json",
    ] {
        assert!(cubism::models(&archive(&[(path, b"{}")])).is_err());
    }
    let mut buffer = Cursor::new(vec![]);
    image::RgbaImage::new(10, 10)
        .write_to(&mut buffer, image::ImageFormat::Png)
        .unwrap();
    let mut remaining = 800;
    texture_budget(buffer.get_ref(), &mut remaining, 10).unwrap();
    texture_budget(buffer.get_ref(), &mut remaining, 10).unwrap();
    assert_eq!(remaining, 0);
    assert!(texture_budget(buffer.get_ref(), &mut remaining, 10).is_err());
    assert!(texture_budget(buffer.get_ref(), &mut 1024, 9).is_err());
}

#[test]
fn real_cubism_export() {
    let Ok(path) = std::env::var("STUDIO_HARU_ZIP") else {
        return;
    };
    let mut bundle = cubism::Bundle::load(&std::fs::read(path).unwrap(), "", 8192).unwrap();
    assert_eq!(bundle.textures.len(), 2);
    assert!(std::sync::Arc::strong_count(&bundle.model) > 0);
    let player = &mut bundle.playback;
    let info = player.info();
    assert_eq!(info["hasPhysics"], true);
    let mut profile = info["profile"].clone();
    profile["channels"]["ParamAngleX"] = json!("ParamAngleY");
    player.configure(&profile.to_string()).unwrap();
    let pose = AvatarFrame {
        pitch: 30.,
        blink_l: 1.,
        ..Default::default()
    };
    player.update(&pose, 1. / 60.);
    let value = |p: &cubism::Playback, name: &str| p.pose.get_flattened(&Key::param(name)).unwrap();
    assert!(value(player, "ParamAngleX") > 5.);
    assert!(value(player, "ParamEyeLOpen") < value(player, "ParamEyeROpen"));
    profile["expression"] = json!("F01");
    player.configure(&profile.to_string()).unwrap();
    player.play("Idle 1").unwrap();
    for _ in 0..60 {
        player.update(&pose, 1. / 60.);
    }
    assert!(value(player, "ParamAngleX") < 29.9);
    assert!(player.play("unknown").is_err());
    player.reset();
    player.update(&pose, 0.);
    assert!(value(player, "ParamAngleX").is_finite());
}

#[test]
fn real_vrm_export() {
    let Ok(path) = std::env::var("STUDIO_SEED_VRM") else {
        return;
    };
    let mut m = model::Model::load(&std::fs::read(path).unwrap(), true, 8192).unwrap();
    assert_eq!(m.info()["meta"]["name"], "Seed-san");
    assert!(m.vrm && !m.images.is_empty() && !m.skins.is_empty());
    let profile = m.info()["profile"].clone();
    m.configure(&profile.to_string()).unwrap();
    assert!(!m.rig.profile.springs.is_empty());
    let head = m.rig.profile.bones["head"];
    let start = m.rig.world[head];
    m.update(&AvatarFrame::default(), 0.);
    m.update(
        &AvatarFrame {
            yaw: 30.,
            open: 1.,
            blink_l: 1.,
            gaze_y: 1.,
            ..Default::default()
        },
        1. / 60.,
    );
    assert_ne!(start, m.rig.world[head]);
    assert!(m.primitives.iter().any(|p| p.changed));
    assert!(m.rig.world.iter().all(|m| m.is_finite()));
    assert!(m.projection(1.).is_finite());
    assert!(
        m.primitives
            .iter()
            .all(|p| p.skin < m.skins.len() && !p.indices.is_empty())
    );
    assert!(m.materials.iter().any(|p| p.toon
        && p.shade_texture.is_some()
        && p.texture.is_some()
        && p.toony > 0.
        && p.shift.is_finite()
        && p.cutoff.is_finite()
        && p.depth_write));
}

#[test]
fn map_real_glb_and_keep_valid_pose_on_error() {
    let data = include_bytes!("../../../../../../public/vtuber/studio/aha/aha.glb");
    assert!(model::Model::load(data, true, 8192).is_err());
    assert!(model::Model::load(&data[..100], false, 8192).is_err());
    let mut m = model::Model::load(data, false, 8192).unwrap();
    assert!(!m.vrm);
    let info = m.info();
    let head = info["skeleton"]
        .as_array()
        .unwrap()
        .iter()
        .position(|node| node["name"] == "Head_M")
        .unwrap();
    let mut p = info["profile"].clone();
    p["bones"]["head"] = json!(head);
    m.configure(&p.to_string()).unwrap();
    let m0 = m.rig.world[head];
    m.update(
        &AvatarFrame {
            yaw: 30.,
            ..Default::default()
        },
        0.01,
    );
    assert_ne!(m.rig.world[head], m0);
    p["bones"]["head"] = json!(999999);
    assert!(m.configure(&p.to_string()).is_err());
    assert_eq!(m.rig.profile.bones["head"], head);
    p["bones"]["head"] = json!(head);
    p["colliders"] = json!([{"node":0,"radius":-1}]);
    assert!(m.configure(&p.to_string()).is_err());
    p["colliders"] = json!([{"node":0,"radius":1}]);
    m.configure(&p.to_string()).unwrap();
    assert_eq!(m.rig.profile.colliders.len(), 1);
    p["springs"] = json!([{"joints":[{"node":head},{"node":head}]}]);
    assert!(m.configure(&p.to_string()).is_err());
}
