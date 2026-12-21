use super::{AvatarFrame, Speech, policy, rig::Rig};
use std::io::{Cursor, Read, Write};

pub fn campaign() -> (impl FnMut() -> u32, usize) {
    let mut seed = std::env::var("VT_SEED")
        .unwrap_or_else(|_| "513".into())
        .parse::<u32>()
        .unwrap();
    let cases = std::env::var("VT_CASES")
        .unwrap_or_else(|_| "256".into())
        .parse()
        .unwrap();
    assert!((1..=100_000).contains(&cases));
    eprintln!("Replay: VT_SEED={seed} VT_CASES={cases}");
    (
        move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        },
        cases,
    )
}

#[test]
fn pose_controls_and_budget() {
    let (mut next, cases) = campaign();
    for _ in 0..cases {
        let frame = AvatarFrame {
            yaw: f32::from_bits(next()),
            blink_l: f32::from_bits(next()),
            smile: f32::from_bits(next()),
            ..Default::default()
        }
        .mix(
            0.,
            Speech {
                active: true,
                open: f32::from_bits(next()),
                form: f32::from_bits(next()),
            },
        );
        for id in [
            "ParamAngleX",
            "ParamEyeLOpen",
            "ParamMouthOpenY",
            "ParamMouthForm",
        ] {
            assert!((-1.0..=1.0).contains(&frame.control(id).unwrap()));
        }
        let budget = u64::from(next());
        for size in [0, budget, budget + 1, u64::from(next()), u64::MAX] {
            assert_eq!(policy::debit(budget, size), budget.checked_sub(size));
        }
    }
}

// Use the production parsers but never allocate from a declared input length
// or hand malformed assets to the graphics driver.
fn parse(bytes: &[u8]) {
    let _ = serde_json::from_slice::<Rig>(bytes);
    let _ = gltf::Gltf::from_slice(bytes);
    if let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes))
        && let Ok(file) = archive.by_name("test.model3.json")
    {
        let mut out = Vec::new();
        if file.take(4097).read_to_end(&mut out).is_ok()
            && policy::debit(4096, out.len() as u64).is_some()
        {
            let _ = serde_json::from_slice::<serde_json::Value>(&out);
        }
    }
}

#[test]
fn bounded_model_and_rig_mutations() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("test.model3.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(br#"{"Version":3,"FileReferences":{"Moc":"test.moc3","Textures":[]}}"#)
        .unwrap();
    let archive = zip.finish().unwrap().into_inner();
    let corpus: [&[u8]; 3] = [
        &archive,
        include_bytes!("../../../../../public/vtuber/studio/aha/rig.json"),
        br#"{"asset":{"version":"2.0"},"scenes":[{"nodes":[0]}],"nodes":[{}]}"#,
    ];
    let (mut next, cases) = campaign();
    for data in corpus {
        assert!(data.len() <= 16384);
        for i in 0..cases {
            let mut input = data.to_vec();
            for _ in 0..1 + next() % 6 {
                let pos = next() as usize % input.len();
                input[pos] ^= (next() >> 24) as u8;
            }
            if i % 4 == 0 {
                input.truncate(next() as usize % input.len());
            }
            if std::panic::catch_unwind(|| parse(&input)).is_err() {
                let mut chunk = input.len() / 2;
                while chunk > 0 {
                    let mut pos = 0;
                    while pos + chunk <= input.len() {
                        let mut smaller = input.clone();
                        smaller.drain(pos..pos + chunk);
                        if std::panic::catch_unwind(|| parse(&smaller)).is_err() {
                            input = smaller;
                        } else {
                            pos += chunk;
                        }
                    }
                    chunk /= 2;
                }
                std::fs::create_dir_all("target/failures").unwrap();
                std::fs::write("target/failures/model.bin", input).unwrap();
                panic!("parser panic in case {i}, minimized input saved");
            }
        }
    }
}
