use super::*;
use crate::{Arm, AvatarFrame, body};

struct Joint {
    name: String,
    parent: Option<usize>,
    bind: Mat4,
}
struct Model {
    joints: Vec<Joint>,
    order: Vec<usize>,
    glb: gltf::Gltf,
}
impl Model {
    fn new() -> Self {
        let glb = gltf::Gltf::open(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../public/vtuber/studio/aha/aha.glb"
        ))
        .unwrap();
        let skin = glb.skins().next().unwrap();
        let mut parents = vec![None; glb.nodes().len()];
        for (i, node) in skin.joints().enumerate() {
            for child in node.children() {
                parents[child.index()] = Some(i);
            }
        }
        let joints: Vec<_> = skin
            .joints()
            .zip(
                skin.reader(|_| glb.blob.as_deref())
                    .read_inverse_bind_matrices()
                    .unwrap(),
            )
            .map(|(node, m)| Joint {
                name: node.name().unwrap().to_owned(),
                parent: parents[node.index()],
                bind: Mat4::from_cols_array_2d(&m).inverse(),
            })
            .collect();
        let mut order: Vec<_> = (0..joints.len()).collect();
        order.sort_by_key(|&i| {
            std::iter::successors(joints[i].parent, |&p| joints[p].parent).count()
        });
        Self { glb, joints, order }
    }
    fn cloth(&self) -> Cloth {
        Cloth::new(
            &self.glb,
            self.order.iter().map(|&i| {
                let j = &self.joints[i];
                (i, j.name.as_str(), j.parent, j.bind.w_axis.truncate())
            }),
        )
        .unwrap()
    }
    fn rigid(&self, f: &AvatarFrame) -> Vec<Mat4> {
        let mut m = vec![Mat4::IDENTITY; self.joints.len()];
        for &i in &self.order {
            let j = &self.joints[i];
            let parent = j.parent.map_or(Mat4::IDENTITY, |p| m[p]);
            m[i] = body::local_rotation(&j.name, f, parent)
                .map_or(parent, |r| body::pivot(parent, j.bind, r));
        }
        m
    }
}

// Independent segment-triangle ray test, not the solver's closest features.
fn crosses(a: Vec3, b: Vec3, [p, q, r]: [Vec3; 3]) -> bool {
    let ray = b - a;
    let h = ray.cross(r - p);
    let det = (q - p).dot(h);
    if det.abs() < 1e-10 {
        return false;
    }
    let s = a - p;
    let u = s.dot(h) / det;
    let d = s.cross(q - p);
    let v = ray.dot(d) / det;
    let t = (r - p).dot(d) / det;
    u >= 0. && v >= 0. && u + v <= 1. && (0.0..=1.).contains(&t)
}

fn check(c: &Cloth, previous: &[[Vec3; 3]]) {
    let normal = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
    let bounds: Vec<_> = c
        .fabric
        .iter()
        .map(|&[a, b, c]| (a.min(b).min(c), a.max(b).max(c)))
        .collect();
    for (i, &a) in c.fabric.iter().enumerate() {
        assert!(normal(a).dot(normal(previous[i])) > 0., "inversion: {i}");
        for (j, &b) in c.fabric[..i].iter().enumerate() {
            if bounds[i].0.cmpgt(bounds[j].1).any()
                || bounds[j].0.cmpgt(bounds[i].1).any()
                || c.faces[i].ids.iter().any(|k| c.faces[j].ids.contains(k))
            {
                continue;
            }
            assert!(
                !(0..3)
                    .any(|k| crosses(a[k], a[(k + 1) % 3], b) || crosses(b[k], b[(k + 1) % 3], a)),
                "crossing: {i} {j}"
            );
        }
    }
}

#[test]
fn rate_reversal_and_recovery() {
    let model = Model::new();
    for hz in [15, 30, 60, 144] {
        let mut cloth = model.cloth();
        let mut lag = 0f32;
        let mut pin = 0f32;
        let mut settled = Vec::new();
        let mut peaks = 0f32;
        let mut worst = (0, 0, 0);
        let mut timings = vec![];
        for frame in 0..=hz * 5 {
            if frame == hz / 2 && hz > 15 {
                continue;
            }
            let time = frame as f64 * 1000. / hz as f64;
            let t = (time * 0.001) as f32;
            let swing = (t.min(2.) * std::f32::consts::PI).sin();
            let roll = (t.min(2.) * std::f32::consts::TAU).sin();
            let lift = (1. - (t.min(2.) * std::f32::consts::TAU).cos()) * 0.5;
            let f = AvatarFrame {
                body_visible: 1.,
                body_yaw: 22. * swing,
                body_roll: 6. * roll,
                body_pitch: 4. * swing,
                arm_l: Arm {
                    upper: [-20. * lift, -12. * lift, 38. * lift],
                    lower: [-35. * lift, -15. * lift, -85. * lift],
                    ..Default::default()
                },
                arm_r: Arm {
                    upper: [-20. * lift, 12. * lift, -38. * lift],
                    lower: [-35. * lift, 15. * lift, 85. * lift],
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut m = model.rigid(&f);
            let target = cloth.pose(&m);
            let previous = cloth.fabric.clone();
            let start = std::time::Instant::now();
            cloth.apply(time, &mut m, false);
            timings.push(start.elapsed().as_secs_f64() * 1000.);
            check(&cloth, &previous);
            for (face, tri) in cloth.faces.iter().zip(&cloth.fabric) {
                for (i, p) in face.ids.iter().zip(tri) {
                    let d = p.distance(target.target[*i]);
                    if cloth.free[*i] {
                        lag = lag.max(d);
                    } else {
                        pin = pin.max(d);
                    }
                }
                for id in 0..3 {
                    let a = face.ids[id];
                    let b = face.ids[(id + 1) % 3];
                    let rest = cloth.particles[a].rest.distance(cloth.particles[b].rest);
                    let ratio = tri[id].distance(tri[(id + 1) % 3]) / rest - 1.;
                    if ratio > peaks {
                        worst = (a, b, frame);
                        peaks = ratio;
                    }
                }
            }
            if frame == hz * 4 {
                settled = cloth.fabric.clone();
            }
        }
        let jitter = settled
            .iter()
            .flatten()
            .zip(cloth.fabric.iter().flatten())
            .map(|(a, b)| a.distance(*b))
            .fold(0., f32::max);
        timings.sort_by(f64::total_cmp);
        println!(
            "{hz}Hz: {} steps, {} subdivisions, {} fallbacks, pin {:.4}mm lag {:.2}mm jitter {:.4}mm, max stretch {:.1}%, p95 {:.3}ms",
            cloth.metrics.steps,
            cloth.metrics.subdivisions,
            cloth.metrics.fallbacks,
            pin * 1000.,
            lag * 1000.,
            jitter * 1000.,
            peaks * 100.,
            timings[timings.len() * 95 / 100]
        );
        assert_eq!(cloth.metrics.fallbacks, 0);
        assert_eq!(cloth.metrics.steps, 600);
        assert!(lag > 0.005 && pin < 0.001 && jitter < 0.001);
        assert!(peaks < 0.10, "excessive stretch: {peaks} on {worst:?}");
    }
}

#[test]
fn forearm_sweep_clears_visible_midspan() {
    let model = Model::new();
    let mut cloth = model.cloth();
    let mut ribbons = vec![];
    for (batch, primitive) in model.glb.meshes().flat_map(|m| m.primitives()).enumerate() {
        let reader = primitive.reader(|_| model.glb.blob.as_deref());
        let ids: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
        let vertices: Vec<_> = reader
            .read_joints(0)
            .unwrap()
            .into_u16()
            .zip(reader.read_weights(0).unwrap().into_f32())
            .map(|(ids, weights)| {
                ids.iter()
                    .zip(weights)
                    .filter(|(_, w)| *w > 0.)
                    .all(|(i, _)| model.joints[*i as usize].name.starts_with("RibbonL_"))
            })
            .collect();
        let tris: Vec<_> = ids
            .chunks_exact(3)
            .filter(|t| t.iter().all(|&i| vertices[i as usize]))
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        if !tris.is_empty() {
            ribbons.push((batch, tris, vec![[0.; 4]; vertices.len()]));
        }
    }
    let total: usize = ribbons.iter().map(|(_, tris, _)| tris.len()).sum();
    assert!(total > 300);
    let mut min = f32::INFINITY;
    for frame in 0..=36 {
        let t = frame as f32 / 36.;
        let pose = AvatarFrame {
            body_visible: 1.,
            arm_l: Arm {
                upper: [20., 10., 0.],
                lower: [0., -40. * t, -100. * t],
                ..Default::default()
            },
            ..Default::default()
        };
        let mut palette = model.rigid(&pose);
        let [a, b] = cloth.pose(&palette).body[2];
        let prev = cloth.fabric.clone();
        cloth.apply(frame as f64 * STEP_MS, &mut palette, false);
        check(&cloth, &prev);
        for (batch, tris, output) in &mut ribbons {
            cloth.deform(*batch, &palette, Mat4::IDENTITY, output);
            for ids in tris {
                let tri = ids.map(|i| {
                    let v = output[i as usize];
                    assert_eq!(v[3], 1.);
                    Vec3::from_slice(&v[..3])
                });
                assert!(!crosses(a, b, tri), "arm through triangle at frame {frame}");
                for u in 0..=8 {
                    for v in 0..=8 - u {
                        let p = barycentric(
                            tri,
                            [u as f32 / 8., v as f32 / 8., (8 - u - v) as f32 / 8.],
                        );
                        let q = a.lerp(
                            b,
                            ((p - a).dot(b - a) / a.distance_squared(b)).clamp(0., 1.),
                        );
                        min = min.min(p.distance(q) - 0.036);
                    }
                }
            }
        }
    }
    println!(
        "{total} left-ribbon triangles: worst visible clearance {:.3} mm, {} subdivisions, {} fallbacks",
        min * 1000.,
        cloth.metrics.subdivisions,
        cloth.metrics.fallbacks
    );
    assert_eq!(cloth.metrics.fallbacks, 0);
    assert!(min >= 0.);
}

#[test]
fn repeated_timestamps_and_discontinuities() {
    let model = Model::new();
    let mut cloth = model.cloth();
    for t in [0., 0., 1., 7., 8., 9., 9., 12., 18., 19., 20.] {
        cloth.apply(t, &mut model.rigid(&AvatarFrame::default()), false);
    }
    assert_eq!(cloth.metrics.steps, 2);
    assert_eq!(cloth.metrics.fallbacks, 0);
    for t in [500., 200.] {
        cloth.apply(t, &mut model.rigid(&AvatarFrame::default()), false);
    }
    assert_eq!(cloth.metrics.resets, 2);
    let valid = cloth.fabric.clone();
    let mut bad = model.rigid(&AvatarFrame::default());
    bad[cloth.particles[0].joint] = Mat4::NAN;
    cloth.apply(215., &mut bad, false);
    assert_eq!(cloth.metrics.fallbacks, 1);
    assert_eq!(valid, cloth.fabric);
    cloth.apply(220., &mut model.rigid(&AvatarFrame::default()), true);
    assert!(cloth.fabric.is_empty());
    let wrist = cloth.capsules[2].pins[1].0;
    bad[wrist] = Mat4::NAN;
    cloth.apply(225., &mut bad, false);
    assert!(bad.iter().all(|m| m.is_finite()));
    assert_eq!(cloth.metrics.fallbacks, 2);
    assert_eq!(valid, cloth.fabric);
    cloth.apply(230., &mut model.rigid(&AvatarFrame::default()), false);
    let mut jump = model.rigid(&AvatarFrame::default());
    jump[wrist] = Mat4::from_translation(Vec3::X);
    cloth.apply(230. + STEP_MS, &mut jump, false);
    assert_eq!(cloth.metrics.subdivisions, 3);
    assert_eq!(cloth.metrics.fallbacks, 3);
    assert_eq!(valid, cloth.fabric);
    cloth.apply(250., &mut model.rigid(&AvatarFrame::default()), false);
    assert_eq!(cloth.metrics.fallbacks, 3);
    assert_eq!(cloth.previous.as_ref().unwrap().0, 250.);
}

#[test]
fn crossed_arms_and_rapid_release() {
    let model = Model::new();
    let mut cloth = model.cloth();
    let rest = cloth.pose(&model.rigid(&AvatarFrame::default()));
    let arm = |side: usize, height: f32| {
        let sign = if side == 0 { 1. } else { -1. };
        let rotation = |i: usize, goal: Vec3| {
            let [a, b] = rest.body[i];
            glam::Quat::from_rotation_arc((b - a).normalize(), goal.normalize())
        };
        let upper = rotation(side, Vec3::new(-0.02 * sign, height, 0.20));
        let lower = rotation(side + 2, Vec3::new(-0.18 * sign, 0.03, 0.05));
        (upper, upper.inverse() * lower)
    };
    let left = arm(0, -0.085);
    let right = arm(1, -0.21);
    for frame in 0..=90 {
        let t = match frame {
            0..=48 => frame as f32 / 48.,
            49..=60 => 1.,
            _ => (90 - frame) as f32 / 30.,
        };
        let scaled = |q: glam::Quat| (q.to_scaled_axis() * t).to_array().map(f32::to_degrees);
        let f = AvatarFrame {
            body_visible: 1.,
            arm_l: Arm {
                upper: scaled(left.0),
                lower: scaled(left.1),
                ..Default::default()
            },
            arm_r: Arm {
                upper: scaled(right.0),
                lower: scaled(right.1),
                ..Default::default()
            },
            ..Default::default()
        }
        .mix(frame as f64 * STEP_MS, crate::Speech::default());
        let mut m = model.rigid(&f);
        let target = cloth.pose(&m);
        if frame == 48 {
            let [l, r] = [2, 3].map(|i| target.body[i][1]);
            assert!(
                l.x < 0. && r.x > 0. && l.y - r.y > 0.07,
                "wrists: {l:?} {r:?}"
            );
        }
        let prev = cloth.fabric.clone();
        cloth.apply(f.time, &mut m, false);
        assert_eq!(cloth.metrics.fallbacks, 0, "frame {frame}");
        check(&cloth, &prev);
        for [elbow, wrist] in &target.body[2..4] {
            assert!(!cloth.fabric.iter().any(|&tri| crosses(*elbow, *wrist, tri)));
        }
    }
}

#[test]
fn overlapping_panels_slide_without_swapping_layers() {
    // Two nonadjacent skirt patches move through one another between frames.
    // Their projected edges overlap but neither triangle contains a vertex of
    // the other. The material proposal must lose only its normal component.
    let mut contacts = contact::Contacts::default();
    let faces = [[0, 1, 2], [3, 4, 5]].map(|ids| Face {
        ids,
        radius: 0.0025,
        seams: 0,
    });
    let old = [
        Vec3::new(-0.1, -0.05, 0.01),
        Vec3::new(0.1, -0.05, 0.01),
        Vec3::new(0., 0.1, 0.01),
        Vec3::new(-0.1, 0.05, -0.01),
        Vec3::new(0.1, 0.05, -0.01),
        Vec3::new(0., -0.1, -0.01),
    ];
    let mut proposed = old.map(|p| Vec3::new(p.x + p.z, p.y, -p.z));
    contacts
        .solve(&faces, &[true; 6], &old, &mut proposed, &[])
        .unwrap();
    for (p, rest) in proposed.iter().zip(old) {
        assert!((p.x - rest.x - rest.z).abs() < 1e-6);
        assert!((p.y - rest.y).abs() < 1e-6);
        assert!((p.z - rest.z.signum() * 0.0025).abs() < 1e-5);
    }
    let mut impossible = old.map(|p| p * Vec3::new(1., 1., -1.));
    assert!(
        contacts
            .solve(&faces, &[false; 6], &old, &mut impossible, &[])
            .is_err()
    );
}
