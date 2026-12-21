//! A tiny original rig keeps VRM behavior covered even without external samples.
use super::{AvatarFrame, model::Model};
use serde_json::{Value, json};

fn sample(vrm: bool, edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut nodes = vec![json!({"mesh":0,"skin":0})];
    let bones = [
        "hips",
        "spine",
        "head",
        "leftUpperArm",
        "leftLowerArm",
        "leftHand",
        "rightUpperArm",
        "rightLowerArm",
        "rightHand",
        "leftUpperLeg",
        "leftLowerLeg",
        "leftFoot",
        "rightUpperLeg",
        "rightLowerLeg",
        "rightFoot",
    ];
    let parents = [0, 1, 2, 2, 4, 5, 2, 7, 8, 1, 10, 11, 1, 13, 14];
    for (i, name) in bones.iter().enumerate() {
        nodes.push(json!({"name":name,"translation":[0.,0.1,0.]}));
        let p = parents[i];
        if p != 0 {
            if nodes[p]["children"].is_null() {
                nodes[p]["children"] = json!([]);
            }
            nodes[p]["children"]
                .as_array_mut()
                .unwrap()
                .push(json!(i + 1));
        }
    }
    let mut doc = json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1]}],"nodes":nodes,
        "skins":[{"joints":[3]}],"meshes":[{"extras":{"targetNames":["Lid"]},"primitives":[{
            "attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"targets":[{"POSITION":3}],"material":0
        }]}],
        "materials":[{"extensions":{"VRMC_materials_mtoon":{"specVersion":"1.0","shadeColorFactor":[0.1,0.2,0.3]}}}],
        "buffers":[{"byteLength":132}],"bufferViews":[{"buffer":0,"byteLength":36},
            {"buffer":0,"byteOffset":36,"byteLength":12},{"buffer":0,"byteOffset":48,"byteLength":48},
            {"buffer":0,"byteOffset":96,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.,0.,0.],"max":[1.,1.,0.]},
            {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
            {"bufferView":3,"componentType":5126,"count":3,"type":"VEC3"}]
    });
    if vrm {
        let human: serde_json::Map<_, _> = bones
            .iter()
            .enumerate()
            .map(|(i, &name)| (name.to_string(), json!({"node":i+1})))
            .collect();
        doc["extensions"] = json!({
            "VRMC_vrm":{"specVersion":"1.0","meta":{"name":"Synthetic rig","authors":["Fixture"],"licenseUrl":"https://vrm.dev/licenses/1.0/"},
                "humanoid":{"humanBones":human},"expressions":{"preset":{
                    "blinkLeft":{"morphTargetBinds":[{"node":0,"index":0,"weight":1.}]},
                    "happy":{"isBinary":true,"overrideBlink":"block","materialColorBinds":[{"material":0,"type":"color","targetValue":[1.,0.,0.,1.]}]}
                }}},
            "VRMC_springBone":{"specVersion":"1.0","colliders":[{"node":1,"shape":{"sphere":{"offset":[0.,0.,0.],"radius":0.1}}}],
                "colliderGroups":[{"colliders":[0]}],"springs":[{"joints":[{"node":10,"gravityDir":[1.,0.,0.],"gravityPower":1.},{"node":11}],"colliderGroups":[0]}]}
        });
        doc["nodes"][12]["extensions"] = json!({"VRMC_node_constraint":{"specVersion":"1.0","constraint":{"rotation":{"source":3,"weight":1.}}}});
    }
    edit(&mut doc);
    let mut bytes = serde_json::to_vec(&doc).unwrap();
    while !bytes.len().is_multiple_of(4) {
        bytes.push(b' ');
    }
    let mut bin = vec![0; 132];
    for offset in [12, 28, 48, 64, 80, 96] {
        bin[offset..offset + 4].copy_from_slice(&1f32.to_le_bytes());
    }
    let mut out = vec![];
    for word in [
        0x46546c67,
        2,
        (bytes.len() + bin.len() + 28) as u32,
        bytes.len() as u32,
        0x4e4f534a,
    ] {
        out.extend(word.to_le_bytes());
    }
    out.extend(bytes);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004e4942u32.to_le_bytes());
    out.extend(bin);
    out
}

#[test]
fn vrm_expressions_constraints_springs_and_reset() {
    let mut m = Model::load(&sample(true, |_| {}), true, 4096).unwrap();
    let neutral = m.rig.world.clone();
    let mut face = AvatarFrame {
        blink_l: 1.,
        yaw: 30.,
        ..Default::default()
    };
    m.update(&face, 1. / 60.);
    assert_eq!(m.primitives[0].vertices[0].pos[0], 1.);
    for i in [3, 10, 12] {
        assert_ne!(m.rig.world[i], neutral[i]);
    }
    face.smile = 0.9;
    m.update(&face, 1. / 60.);
    assert_eq!(m.primitives[0].vertices[0].pos[0], 0.);
    assert_eq!(m.materials[0].paint.color, [1., 0., 0., 1.]);
    m.rig.reset();
    m.update(&AvatarFrame::default(), 0.);
    assert!(m.rig.world[10].abs_diff_eq(neutral[10], 1e-5));
}
#[test]
fn manual_glb_morphs_and_axes_are_transactional() {
    let mut m = Model::load(&sample(false, |_| {}), false, 4096).unwrap();
    let original = m.rig.world[3];
    let f = AvatarFrame {
        yaw: 30.,
        open: 0.75,
        ..Default::default()
    };
    m.update(&f, 0.);
    assert_eq!(m.rig.world[3], original);
    m.configure(r#"{"bones":{"head":3},"morphs":{"0:0":"aa"},"axes":[1,-1,1]}"#)
        .unwrap();
    m.update(&f, 0.);
    assert!(m.rig.world[3].z_axis.x < 0.);
    assert_eq!(m.primitives[0].vertices[0].pos[0], 0.75);
    let accepted = m.info()["profile"].clone();
    for bad in [
        json!({"bones":{"head":500}}),
        json!({"morphs":{"3:9":"aa"}}),
        json!({"colliders":[{"node":0,"radius":-1.}]}),
        json!({"rest":{"3":[0.,400.,0.]}}),
        json!({"axes":[0.,0.,0.]}),
    ] {
        assert!(m.configure(&bad.to_string()).is_err());
        assert_eq!(m.info()["profile"], accepted);
    }
}
#[test]
fn invalid_vrm_and_glb_resources_fail_closed() {
    for (path, value) in [
        ("/extensions/VRMC_vrm/specVersion", json!("0.0")),
        (
            "/extensions/VRMC_vrm/humanoid/humanBones/head/node",
            json!(999),
        ),
        (
            "/extensions/VRMC_springBone/colliderGroups/0/colliders/0",
            json!(88),
        ),
        ("/nodes/1/children", json!([1])),
        ("/accessors/0/count", json!(999999999)),
        ("/bufferViews/1/byteLength", json!(u32::MAX)),
        ("/accessors/1/componentType", json!(5126)),
    ] {
        let b = sample(true, |doc| *doc.pointer_mut(path).unwrap() = value);
        assert!(Model::load(&b, true, 4096).is_err(), "{path}");
    }
    assert!(Model::load(&sample(false, |_| {}), true, 4096).is_err());
}

#[test]
fn incomplete_or_external_images_are_rejected_before_decoding() {
    for image in [
        json!({"bufferView": 0}),
        json!({}),
        json!({"bufferView": 0, "mimeType": "image/png", "uri": "texture.png"}),
        json!({"uri": "texture.png"}),
    ] {
        let bytes = sample(false, |doc| doc["images"] = json!([image]));
        assert!(Model::load(&bytes, false, 4096).is_err());
    }
}
