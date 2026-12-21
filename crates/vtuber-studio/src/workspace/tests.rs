use super::*;

#[test]
fn portable_project_round_trip_and_strict_boundaries() {
    let key = hash_file(b"fixture", "png").unwrap();
    let mut p = Project::default();
    p.scene_mut().props.push(Layer::new(1, key.clone()));
    p.scene_mut().image = Some(key.clone());
    assert_eq!(p.assets(), BTreeSet::from([key]));
    let json = serde_json::to_vec(&p).unwrap();
    assert_eq!(Project::parse(&json).unwrap(), p);
    assert!(Project::parse(&vec![0; MAX_JSON + 1]).is_err());
    let mut bad = serde_json::to_value(&p).unwrap();
    bad["deviceId"] = json!("private");
    assert!(Project::parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    for invalid in [
        "../outside.png",
        "/secret.png",
        "assets/bad.png",
        "http://test/img.jpg",
        "blob:data",
    ] {
        p.scene_mut().image = Some(invalid.into());
        assert!(p.validate().is_err());
    }
    p.scene_mut().image = None;
    p.scene_mut().zoom = 10.;
    assert!(p.validate().is_err());
    p.scene_mut().zoom = 1.;
    p.scene_mut().props[0].opacity = f64::NAN;
    assert!(p.validate().is_err());
    p.scene_mut().props.clear();
    for bad in [
        json!({"deviceId":"x"}),
        json!({"nested":{"token":"x"}}),
        json!({"uri":"data:image/png;base64,x"}),
        json!({"path":"/etc/test"}),
    ] {
        p.avatar.state = bad;
        assert!(p.validate().is_err());
    }
}
#[test]
fn undo_and_scenes_preserve_selected_avatar_and_profiles() {
    let mut desk = Desk::default();
    desk.edit(|p, _| p.scene_mut().zoom = 1.75);
    desk.project.avatar = Avatar {
        id: "live".into(),
        kind: "cubism".into(),
        asset: Some(hash_file(b"zip", "zip").unwrap()),
        state: json!({"mappings":{"Smile":"ParamSmile"},"physics":"balanced"}),
    };
    let saved = desk.project.avatar.clone();
    desk.switch(2);
    assert_eq!(desk.project.avatar, saved);
    desk.undo();
    assert_eq!(desk.project.scene().zoom, 1.);
    assert_eq!(desk.project.avatar, saved);
    assert!(desk.project.validate().is_ok());
    assert!(desk.shortcut("open", Some('w')).is_err());
    desk.shortcut("open", Some('x')).unwrap();
    assert_eq!(desk.project.hotkeys["open"], 'x');
    for i in 0..40 {
        desk.edit(|p, _| p.scene_mut().x = i as f64);
    }
    assert_eq!(desk.history.len(), 30);
    assert_eq!(desk.drag, None);
}
#[test]
fn preview_winks_and_body_are_independent() {
    assert_eq!(preview("winkRight"), Some(json!({"blinkR":1})));
    assert_eq!(preview("wink"), Some(json!({"blinkL":1})));
    for (name, _) in POSES {
        assert!(preview(name).is_some());
    }
    assert_eq!(preview("armR").unwrap()["armR"]["upper"][2], -75);
    assert!(preview("").is_none());
}
