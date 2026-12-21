use super::*;

fn model() -> gltf::Gltf {
    gltf::Gltf::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../public/vtuber/studio/aha/aha.glb"
    ))
    .unwrap()
}

type Joint<'a> = (usize, &'a str, Option<usize>, Mat4);

fn skeleton(glb: &gltf::Gltf) -> Vec<Joint<'_>> {
    let skin = glb.skins().next().unwrap();
    let data = glb.blob.as_deref().unwrap();
    let mut parents = vec![None; glb.nodes().len()];
    for (i, node) in skin.joints().enumerate() {
        for child in node.children() {
            parents[child.index()] = Some(i);
        }
    }
    let bind = skin
        .reader(|_| Some(data))
        .read_inverse_bind_matrices()
        .unwrap();
    skin.joints()
        .zip(bind)
        .enumerate()
        .map(|(i, (node, m))| {
            (
                i,
                node.name().unwrap(),
                parents[node.index()],
                Mat4::from_cols_array_2d(&m).inverse(),
            )
        })
        .collect()
}

fn aha() -> Hair {
    let glb = model();
    let data = glb.blob.as_deref().unwrap();
    let hair = Hair::new(
        &glb,
        skeleton(&glb)
            .into_iter()
            .map(|(i, name, parent, m)| (i, name, parent, m.w_axis.truncate())),
    );
    let mut weighted = [false; 400];
    for primitive in glb.meshes().flat_map(|mesh| mesh.primitives()) {
        let r = primitive.reader(|_| Some(data));
        for (indices, influences) in r
            .read_joints(0)
            .unwrap()
            .into_u16()
            .zip(r.read_weights(0).unwrap().into_f32())
        {
            for (joint, weight) in indices.into_iter().zip(influences) {
                weighted[joint as usize] |= weight > 0.;
            }
        }
    }
    assert!(hair.strands.iter().all(|s| weighted[s.joint]));
    assert_eq!(hair.strands.len(), 71);
    assert_eq!(
        hair.strands.iter().filter(|s| s.parent.is_none()).count(),
        11
    );
    hair
}

fn frame(hair: &mut Hair, time: f64, head: Quat) -> [Mat4; 400] {
    // Head_M pivot in the exported inverse bind matrices. Only the head
    // and attached hair move in the stationary coat regressions.
    let origin = Vec3::new(1.7410812e-8, 1.4428067, 0.000432303);
    let base = Mat4::from_rotation_translation(head, origin - head * origin);
    let mut matrices = [Mat4::IDENTITY; 400];
    matrices[123] = base;
    for strand in &hair.strands {
        matrices[strand.joint] = base;
    }
    hair.apply(time, head, &mut matrices);
    matrices
}

fn attached(hair: &Hair, matrices: &[Mat4; 400]) {
    for s in &hair.strands {
        let m = matrices[s.joint];
        let parent = s
            .parent
            .map_or(matrices[123], |p| matrices[hair.strands[p].joint]);
        assert!(m.is_finite());
        assert!(
            m.transform_point3(s.root)
                .distance(parent.transform_point3(s.root))
                < 1e-6
        );
        assert!((m.transform_vector3(s.axis * s.length).length() - s.length).abs() < 1e-6);
    }
}

#[test]
fn seeded_attachment_with_irregular_frame_times() {
    let (mut next, cases) = crate::resilience::campaign();
    let mut hair = aha();
    let mut time = 0.;
    for _ in 0..cases {
        time += [0., 7., 16., 33., 64., 501.][next() as usize % 6];
        let mut angle = || (next() as f32 / u32::MAX as f32 - 0.5) * 1.2;
        let head = Quat::from_euler(glam::EulerRot::YXZ, angle(), angle(), angle());
        let matrices = frame(&mut hair, time, head);
        attached(&hair, &matrices);
    }
}

#[test]
fn turn_and_settle() {
    let mut reference = None;
    for fps in [30, 60, 90, 120, 144] {
        let mut hair = aha();
        for i in 0..=fps * 3 {
            let t = i as f64 / fps as f64;
            let angle = (0.5 - (t * 3. - 0.5).abs()).max(0.) as f32;
            let head = Quat::from_rotation_y(angle);
            let matrices = frame(&mut hair, t * 1000., head);
            attached(&hair, &matrices);
            for s in &hair.strands {
                let m = matrices[s.joint];
                if matches!(s.support, Support::Chest | Support::Back) {
                    assert!(m.transform_vector3(s.axis).y < 0.);
                } else {
                    assert!(
                        m.transform_vector3(s.axis).angle_between(head * s.axis)
                            <= s.max_swing + 1e-5
                    );
                }
                if i == 0 || i == fps * 3 {
                    assert!(m.abs_diff_eq(Mat4::IDENTITY, 1e-5), "joint {}", s.joint);
                }
            }
            if i * 6 == fps {
                let tip = &hair.strands[9];
                let point = matrices[tip.joint].transform_point3(tip.root);
                assert!(point.distance(matrices[123].transform_point3(tip.root)) > 0.01);
                assert!(point.distance(*reference.get_or_insert(point)) < 0.0005);
            }
        }
        frame(&mut hair, 3010., Quat::from_rotation_z(0.3));
        assert!(
            frame(&mut hair, 3300., Quat::IDENTITY)
                .iter()
                .all(|m| m.abs_diff_eq(Mat4::IDENTITY, 1e-5))
        );
        hair.reset();
        assert!(
            frame(&mut hair, 3310., Quat::IDENTITY)
                .iter()
                .all(|m| m.abs_diff_eq(Mat4::IDENTITY, 1e-5))
        );
    }
}

#[test]
fn back_drape() {
    let mut hair = aha();
    for (yaw, pitch, roll) in [
        (0.52, 0.31, 0.4),
        (-0.52, 0.31, -0.4),
        (0., 0., 0.47),
        (0., 0., -0.47),
        (0., -0.35, 0.),
    ] {
        let head = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll);
        hair.reset();
        let settled = frame(&mut hair, 0., head);
        attached(&hair, &settled);
        let mut lower = 0;
        for s in hair
            .strands
            .iter()
            .filter(|s| s.support == Support::Back && s.root.y < 1.32)
        {
            lower += 1;
            let m = settled[s.joint];
            let axis = m.transform_vector3(s.axis);
            assert!(
                axis.y < -0.4 && axis.angle_between(s.axis) < 0.15,
                "{}: {axis:?}",
                s.joint
            );
            assert!(
                m.transform_point3(s.root).z < 0.,
                "{} crossed the torso",
                s.joint
            );
        }
        assert!(lower > 30);
        let mut swing = 0f32;
        hair.reset();
        for i in 0..=150 {
            let m = frame(
                &mut hair,
                i as f64 * 1000. / 60.,
                Quat::IDENTITY.slerp(head, (i as f32 / 12.).min(1.)),
            );
            attached(&hair, &m);
            for s in hair
                .strands
                .iter()
                .filter(|s| s.support == Support::Back && s.root.y < 0.7)
            {
                let d = m[s.joint]
                    .transform_point3(s.root)
                    .distance(settled[s.joint].transform_point3(s.root));
                if i >= 12 {
                    swing = swing.max(d);
                }
                if i == 150 {
                    assert!(d < 0.001);
                }
            }
        }
        assert!(swing > 0.01, "no follow-through");
    }
}

#[test]
fn slow_roll_over_shoulders() {
    let mut hair = aha();
    let mut previous = None;
    let mut jump = 0f32;
    for i in 0..=240 {
        let roll = 0.47 * (std::f32::consts::TAU * i as f32 / 240.).sin();
        let m = frame(
            &mut hair,
            i as f64 * 1000. / 60.,
            Quat::from_rotation_z(roll),
        );
        if let Some(ref last) = previous {
            let last: &[Mat4; 400] = last;
            for s in hair.strands.iter().filter(|s| s.support == Support::Back) {
                let tip = s.root + s.axis * s.length;
                let d = m[s.joint]
                    .transform_point3(tip)
                    .distance(last[s.joint].transform_point3(tip));
                jump = jump.max(d);
            }
        }
        previous = Some(m);
    }
    assert!(jump < 0.010, "rear lock jumped {jump} m in one frame");
}

// Independent frontmost ray/triangle intersection, not the solver depth field.
#[derive(Default)]
struct Surface(std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>);
impl Surface {
    fn cell(v: Vec3) -> (i32, i32) {
        ((v.x * 100.).floor() as i32, (v.y * 100.).floor() as i32)
    }
    fn add(&mut self, tri: [Vec3; 3]) {
        let [a, b, c] = tri;
        let (x0, y0) = Self::cell(a.min(b).min(c));
        let (x1, y1) = Self::cell(a.max(b).max(c));
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.0.entry((x, y)).or_default().push(tri);
            }
        }
    }
    fn gap(&self, p: Vec3) -> Option<f32> {
        self.0
            .get(&Self::cell(p))?
            .iter()
            .filter_map(|&[a, b, c]| {
                let [u, v, w] = [b - a, c - a, p - a];
                let d = u.cross(v).z;
                let s = w.cross(v).z / d;
                let t = u.cross(w).z / d;
                (s >= 0. && t >= 0. && s + t <= 1.).then_some(w.z - s * u.z - t * v.z)
            })
            .min_by(f32::total_cmp)
    }
}

#[test]
fn drape() {
    let glb = model();
    let mut rear = Surface::default();
    let mut back_locks = vec![];
    let mut body = Surface::default();
    let mut face = Surface::default();
    let mut locks = vec![];
    for mesh in glb.meshes() {
        for p in mesh.primitives() {
            let r = p.reader(|_| glb.blob.as_deref());
            let points: Vec<_> = r.read_positions().unwrap().map(Vec3::from).collect();
            match mesh.name().unwrap() {
                "Hair" => {
                    let skin = r
                        .read_joints(0)
                        .unwrap()
                        .into_u16()
                        .zip(r.read_weights(0).unwrap().into_f32());
                    for (v, (j, w)) in points.into_iter().zip(skin) {
                        let i = (0..4).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap();
                        if (126..=167).contains(&j[i]) && v.y >= 1. && v.y < 1.48 {
                            back_locks.push((v, j, w, j[i]));
                        }
                        if (168..=196).contains(&j[i]) {
                            locks.push((v, j, w, j[i]));
                        }
                    }
                }
                "Body" | "Face" => {
                    let skin: Vec<_> = r
                        .read_joints(0)
                        .unwrap()
                        .into_u16()
                        .zip(r.read_weights(0).unwrap().into_f32())
                        .collect();
                    for idx in r
                        .read_indices()
                        .unwrap()
                        .into_u32()
                        .collect::<Vec<_>>()
                        .chunks_exact(3)
                    {
                        let t = [idx[0], idx[1], idx[2]].map(|i| points[i as usize]);
                        if mesh.name() == Some("Face") {
                            face.add(t)
                        } else if t
                            .iter()
                            .any(|v| v.y > 1.1 && v.y < 1.416 && v.x.abs() < 0.25)
                        {
                            if idx.iter().all(|&i| {
                                let (j, w) = skin[i as usize];
                                !j.into_iter()
                                    .zip(w)
                                    .any(|(id, weight)| (126..=167).contains(&id) && weight > 0.)
                            }) {
                                rear.add(t.map(|p| Vec3::new(p.x, p.y, -p.z)));
                            }
                            body.add(t)
                        }
                    }
                }
                _ => (),
            }
        }
    }
    let mut worst = 0f32;
    for fps in [15, 60] {
        let mut hair = aha();
        let mut previous = Quat::IDENTITY;
        let mut tick = 0;
        for (yaw, pitch, roll) in [
            (0_f32, 0_f32, 0_f32),
            (0., 0., 27.),
            (0., 0., -27.),
            (0., -25., 0.),
            (30., -18., 23.),
            (-30., -18., -23.),
            (0., 20., 0.),
            (40., -40., 40.),
            (-40., -40., -40.),
            (40., -30., -30.),
            (-40., -30., 30.),
            (27., -18., 23.),
            (33., -18., 23.),
            (-27., -18., -23.),
            (-33., -18., -23.),
            (0., 0., 0.),
        ] {
            let head = Quat::from_euler(
                glam::EulerRot::YXZ,
                yaw.to_radians(),
                -pitch.to_radians(),
                -roll.to_radians(),
            );
            for step in 1..=fps {
                tick += 1;
                let m = frame(
                    &mut hair,
                    tick as f64 * 1000. / fps as f64,
                    previous.slerp(head, (step as f32 * 5. / fps as f32).min(1.)),
                );
                attached(&hair, &m);
                let mut nearest = [1_f32; 4];
                let inverse = m[123].inverse();
                let mut back = [(1f32, 0u16, Vec3::ZERO, Vec3::ZERO); 2];
                for &(v, j, w, id) in &back_locks {
                    let p: Vec3 = (0..4)
                        .map(|k| m[j[k] as usize].transform_point3(v) * w[k])
                        .sum();
                    if (1.1..1.405).contains(&p.y)
                        && p.x.abs() < 0.2
                        && let Some(d) = rear.gap(Vec3::new(p.x, p.y, -p.z))
                    {
                        let side = usize::from(v.x < 0.);
                        if d < back[side].0 {
                            back[side] = (d, id, v, p);
                        }
                    }
                }
                for (gap, id, v, p) in back {
                    assert!(gap < 1., "No rear coverage {fps} {yaw} {step}");
                    if gap < worst {
                        worst = gap;
                        println!(
                            "rear {fps} {yaw}/{pitch}/{roll} step {step} {id} {v:.4?} -> {p:.4?} {gap:.5}"
                        );
                    }
                }
                let mut bands = [1_f32; 6];
                for &(v, j, w, id) in &locks {
                    let p: Vec3 = (0..4)
                        .map(|k| m[j[k] as usize].transform_point3(v) * w[k])
                        .sum();
                    if let Some(d) = face.gap(inverse.transform_point3(p)) {
                        nearest[3] = nearest[3].min(d);
                        assert!(d >= 0., "face {id} {d}");
                    }
                    if p.y < 1.405
                        && let Some(d) = body.gap(p)
                    {
                        if d < worst {
                            worst = d;
                            println!(
                                "clipping {fps} {yaw} {step} joint {id} {v:.4?} -> {p:.4?}, {:.3}mm",
                                d * 1000.
                            );
                        }
                        let k = if p.y > 1.32 {
                            2
                        } else if v.x > 0. {
                            0
                        } else {
                            1
                        };
                        nearest[k] = nearest[k].min(d);
                        let band = match id {
                            177 => 0,
                            178 | 179 => 1,
                            182 => 2,
                            188 => 3,
                            189 => 4,
                            190 => 5,
                            _ => continue,
                        };
                        bands[band] = bands[band].min(d);
                    }
                }
                assert!(
                    nearest.iter().all(|&d| d < 1.),
                    "missing coverage {nearest:?}"
                );
                if step == fps {
                    assert!(
                        nearest[0] < 0.019 && nearest[1] < 0.019,
                        "{yaw} {pitch} {roll} gaps {nearest:?}"
                    );
                    if pitch == -18. {
                        // The raised short split ends above the collar, where the
                        // browser checks its coverage instead of casting chest rays.
                        let limits = if yaw > 0. {
                            [0.010, 0.010, 0.010, 0.010, 0.010, 0.010]
                        } else {
                            [0.010, 0.019, 0., 0.030, 0.036, 0.012]
                        };
                        for (gap, limit) in bands.into_iter().zip(limits) {
                            if limit > 0. {
                                assert!(gap < limit, "{yaw} missing or detached section {bands:?}");
                            }
                        }
                    }
                }
            }
            previous = head;
        }
    }
    assert!(worst >= 0., "penetration {worst}");
}

fn ordered(glb: &gltf::Gltf) -> Vec<Joint<'_>> {
    let mut joints = skeleton(glb);
    let parents: Vec<_> = joints.iter().map(|j| j.2).collect();
    joints.sort_by_key(|j| std::iter::successors(j.2, |&p| parents[p]).count());
    joints
}

fn posed(joints: &[Joint<'_>], f: &crate::AvatarFrame) -> ([Mat4; 400], Quat) {
    let mut matrices = [Mat4::IDENTITY; 400];
    for &(i, name, parent, bind) in joints {
        let parent = parent.map_or(Mat4::IDENTITY, |p| matrices[p]);
        matrices[i] = if let Some(local) = crate::body::local_rotation(name, f, parent) {
            crate::body::pivot(parent, bind, local)
        } else {
            parent
        };
    }
    (matrices, crate::body::head_rotation(f))
}

#[derive(Clone, Copy)]
struct Vertex {
    pos: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
}

impl Vertex {
    fn skin(&self, palette: &[Mat4]) -> Vec3 {
        self.joints
            .into_iter()
            .zip(self.weights)
            .map(|(i, w)| palette[i as usize].transform_point3(self.pos) * w)
            .sum()
    }
    fn strongest(&self) -> u16 {
        self.joints[(0..4)
            .max_by(|&a, &b| self.weights[a].total_cmp(&self.weights[b]))
            .unwrap()]
    }
}

#[derive(Default)]
struct Surfaces {
    hair: Vec<Vertex>,
    left_lock: Vec<[Vertex; 3]>,
    coat: Vec<[Vertex; 3]>,
}

fn surfaces(glb: &gltf::Gltf) -> Surfaces {
    let names: Vec<_> = skeleton(glb).into_iter().map(|j| j.1).collect();
    let mut out = Surfaces::default();
    for mesh in glb
        .meshes()
        .filter(|mesh| matches!(mesh.name(), Some("Body" | "Hair")))
    {
        let hair = mesh.name() == Some("Hair");
        for primitive in mesh.primitives() {
            let r = primitive.reader(|_| glb.blob.as_deref());
            let points: Vec<_> = r
                .read_positions()
                .unwrap()
                .zip(r.read_joints(0).unwrap().into_u16())
                .zip(r.read_weights(0).unwrap().into_f32())
                .map(|((pos, joints), weights)| Vertex {
                    pos: pos.into(),
                    joints,
                    weights,
                })
                .collect();
            for tri in r
                .read_indices()
                .unwrap()
                .into_u32()
                .collect::<Vec<_>>()
                .chunks_exact(3)
            {
                let corners = [tri[0], tri[1], tri[2]].map(|i| points[i as usize]);
                if hair {
                    if corners
                        .iter()
                        .all(|v| names[v.strongest() as usize].starts_with("HairL_"))
                    {
                        out.left_lock.push(corners);
                    }
                } else if corners
                    .iter()
                    .any(|v| v.pos.y > 1.1 && v.pos.y < 1.416 && v.pos.x.abs() < 0.25)
                {
                    out.coat.push(corners);
                }
            }
            if hair {
                out.hair.extend(points);
            }
        }
    }
    out
}

#[test]
fn torso_turn_keeps_front_locks_on_the_moved_coat() {
    let Surfaces {
        hair: locks, coat, ..
    } = surfaces(&model());
    assert!(locks.len() > 20 && coat.len() > 20);
    let mut hair = aha();
    let (pose, head) = posed(
        &ordered(&model()),
        &crate::AvatarFrame {
            body_visible: 1.,
            body_yaw: 30.,
            ..Default::default()
        },
    );
    let chest = pose[117];
    assert!(chest.transform_vector3(Vec3::Z).distance(Vec3::Z) > 0.05);
    let mut matrices = pose;
    for step in 0..=60 {
        matrices = pose;
        hair.apply(step as f64 * 1000. / 60., head, &mut matrices);
    }
    attached(&hair, &matrices);
    let inverse = chest.inverse();
    let mut surface = Surface::default();
    for corners in coat {
        surface.add(corners.map(|v| inverse.transform_point3(v.skin(&matrices))));
    }
    let mut nearest = 1_f32;
    let mut covered = 0;
    for v in locks {
        if !(168..=196).contains(&v.strongest()) || v.pos.y >= 1.405 {
            continue;
        }
        let local = inverse.transform_point3(v.skin(&matrices));
        if local.y < 1.405
            && local.x.abs() <= 0.2
            && let Some(gap) = surface.gap(local)
        {
            covered += 1;
            nearest = nearest.min(gap);
        }
    }
    assert!(covered > 10, "no front locks over the moved coat");
    assert!(
        nearest >= -0.001,
        "front lock entered the moved coat by {nearest}"
    );
    assert!(
        nearest < 0.03,
        "front locks left the moved coat, nearest {nearest}"
    );
}

#[test]
fn moving_fabric_clears_visible_locks_and_releases_them() {
    let locks = surfaces(&model()).hair;
    let mut hair = aha();
    let (pose, head) = posed(
        &ordered(&model()),
        &crate::AvatarFrame {
            body_visible: 1.,
            body_yaw: 18.,
            yaw: 18.,
            ..Default::default()
        },
    );
    let chest = pose[hair.chest.unwrap()];
    let inverse = chest.inverse();
    let mut free = pose;
    hair.apply(0., head, &mut free);
    // Choose actual skinned vertices rather than a chain endpoint. Exercise
    // the front coat, rear shoulder and a ribbon below the old grid.
    for (side, y) in [(1., 1.29), (-1., 1.32), (-1., 0.87)] {
        let points: Vec<_> = locks
            .iter()
            .filter(|v| {
                if side > 0. {
                    (168..=196).contains(&v.strongest())
                } else {
                    (126..=167).contains(&v.strongest())
                }
            })
            .collect();
        let center = points
            .iter()
            .map(|v| inverse.transform_point3(v.skin(&free)))
            .filter(|p| p.x > 0.03 && (p.y - y).abs() < 0.03)
            .min_by(|p, q| (side * p.z).total_cmp(&(side * q.z)))
            .expect("visible lock");
        for depth in [-0.004, 0.002, 0.006, 0.003, -0.004] {
            let mut matrices = pose;
            let corner = |x, y| chest.transform_point3(center + Vec3::new(x, y, side * depth));
            let [a, b, c, d] = [
                corner(-0.012, -0.012),
                corner(0.012, -0.012),
                corner(0.012, 0.012),
                corner(-0.012, 0.012),
            ];
            let fabric = [[a, b, c], [a, c, d]];
            hair.apply_with_fabric(0., head, &mut matrices, &fabric);
            attached(&hair, &matrices);
            for (i, m) in matrices.iter().enumerate() {
                if !hair.strands.iter().any(|s| s.joint == i) {
                    assert_eq!(*m, pose[i]);
                }
            }
            let mut surface = Surface::default();
            let local = |p| inverse.transform_point3(p) * Vec3::new(1., 1., side);
            for tri in fabric {
                surface.add(tri.map(local));
            }
            let gap = points
                .iter()
                .filter_map(|v| surface.gap(local(v.skin(&matrices))))
                .min_by(f32::total_cmp)
                .expect("lock still overlaps the garment");
            assert!(
                (0.0..0.012).contains(&gap),
                "{side} {y} {depth}: visible gap {gap}"
            );
        }
        // Sliding the same flat surface sideways must not tow the lock.
        let slide = |hair: &mut Hair, dx: f32| {
            let mut moved = pose;
            let patch = [[(-0.08, -0.04), (0.08, -0.04), (0., 0.08)]
                .map(|(x, y)| chest.transform_point3(center + Vec3::new(x + dx, y, side * 0.006)))];
            hair.apply_with_fabric(0., head, &mut moved, &patch);
            moved
        };
        let before = slide(&mut hair, -0.002);
        let after = slide(&mut hair, 0.002);
        for v in points {
            let p = inverse.transform_point3(v.skin(&before));
            let q = inverse.transform_point3(v.skin(&after));
            assert!((q.x - p.x).abs() < 1e-5, "lateral drag: {p:?} -> {q:?}");
        }
        let mut released = pose;
        hair.apply_with_fabric(
            0.,
            head,
            &mut released,
            &[[Vec3::ZERO, Vec3::X, Vec3::NEG_Y]],
        );
        assert_eq!(released, free);
    }
}

#[test]
fn front_gap_with_cloth() {
    let glb = model();
    let joints = ordered(&glb);
    let bones = || {
        joints
            .iter()
            .map(|&(i, name, parent, bind)| (i, name, parent, bind.w_axis.truncate()))
    };
    let mut hair = Hair::new(&glb, bones());
    let cloth = crate::cloth::Cloth::new(&glb, bones()).unwrap();
    let Surfaces {
        left_lock: locks,
        coat,
        ..
    } = surfaces(&glb);
    for yaw in [30., 27., 33., -30., -27., -33.] {
        let (mut pose, head) = posed(
            &joints,
            &crate::AvatarFrame {
                yaw,
                pitch: -18.,
                roll: 23. * yaw.signum(),
                ..Default::default()
            },
        );
        hair.reset();
        hair.apply_with_fabric(0., head, &mut pose, &cloth.fabric);
        attached(&hair, &pose);
        // Project the far lock and torso at the same oblique angle as the
        // browser, including the narrow split and every chest scanline.
        let mut shoulder = [0_f32; 110];
        let mut hairline = [f32::INFINITY; 110];
        for (tris, body) in [(&coat, true), (&locks, false)] {
            for tri in tris {
                let tri = tri.map(|v| {
                    let p = v.skin(&pose);
                    Vec3::new(
                        (p.x * 0.95_f32.cos() + p.z * 0.95_f32.sin()) * 1125.,
                        (1.362 - p.y) * 1125.,
                        0.,
                    )
                });
                for i in 0..3 {
                    let a = tri[i];
                    let b = tri[(i + 1) % 3];
                    let first = (a.y.min(b.y) - 0.5).ceil() as usize;
                    let last = ((a.y.max(b.y) - 0.5).ceil() as usize).min(110);
                    for j in first..last {
                        let t = (0.5 + j as f32 - a.y) / (b.y - a.y);
                        let x = (a.x + (b.x - a.x) * t - 0.5).ceil();
                        if body {
                            shoulder[j] = shoulder[j].max(x);
                        } else {
                            hairline[j] = hairline[j].min(x);
                        }
                    }
                }
            }
        }
        let gaps: Vec<_> = hairline
            .into_iter()
            .zip(shoulder)
            .map(|(lock, coat)| lock - coat)
            .collect();
        let longest = gaps
            .split(|&gap| gap <= 3.)
            .map(|r| r.len())
            .max()
            .unwrap_or(0);
        assert!(hairline.iter().all(|v| v.is_finite()));
        assert!(
            longest < 10,
            "yaw {yaw}: detached lock across {longest} rows"
        );
    }
}

#[test]
fn simulated_coat_shoulders_and_ribbons_clear_the_skinned_locks() {
    let glb = model();
    let joints = ordered(&glb);
    let bones = || {
        joints
            .iter()
            .map(|&(i, name, parent, bind)| (i, name, parent, bind.w_axis.truncate()))
    };
    let mut hair = Hair::new(&glb, bones());
    let mut free_hair = Hair::new(&glb, bones());
    let mut cloth = crate::cloth::Cloth::new(&glb, bones()).unwrap();
    let locks = surfaces(&glb).hair;
    let mut costs = Vec::new();
    for hz in [15, 30, 60, 144] {
        hair.reset();
        free_hair.reset();
        cloth.reset();
        let mut worst = [1.0_f32; 2];
        let mut covered = [0; 2];
        let mut max_change = [0.0_f32; 2];
        for frame in 0..=16 {
            let t = (frame as f32 * std::f32::consts::TAU / 16.).sin();
            let f = crate::AvatarFrame {
                body_visible: 1.,
                body_yaw: t * 18.,
                body_roll: 4. * t,
                yaw: -t * 20.,
                roll: -t * 12.,
                arm_l: crate::Arm {
                    upper: [-12. * t, 0., 24. * t],
                    ..Default::default()
                },
                ..Default::default()
            };
            let (mut palette, head) = posed(&joints, &f);
            let time = (frame + i32::from(frame > 8)) as f64 * 1000. / hz as f64;
            cloth.apply(time, &mut palette, false);
            let mut reference = palette;
            free_hair.apply(time, head, &mut reference);
            let start = std::time::Instant::now();
            hair.apply_with_fabric(time, head, &mut palette, &cloth.fabric);
            costs.push(start.elapsed());
            attached(&hair, &palette);
            let inverse = palette[hair.chest.unwrap()].inverse();
            let mut surfaces = [Surface::default(), Surface::default()];
            for (k, surface) in surfaces.iter_mut().enumerate() {
                let reflect = Vec3::new(1., 1., if k == 0 { 1. } else { -1. });
                for &tri in &cloth.fabric {
                    surface.add(tri.map(|p| inverse.transform_point3(p) * reflect));
                }
            }
            for v in &locks {
                let k = match v.strongest() {
                    126..=167 => 1,
                    168..=196 => 0,
                    _ => continue,
                };
                let world = v.skin(&palette);
                let mut p = inverse.transform_point3(world);
                if k == 1 {
                    p.z = -p.z;
                }
                if let Some(gap) = surfaces[k].gap(p) {
                    worst[k] = worst[k].min(gap);
                    max_change[k] = max_change[k].max(world.distance(v.skin(&reference)));
                    covered[k] += 1;
                }
            }
        }
        println!(
            "{hz} Hz clearance {worst:?} m, contacts {covered:?}, correction {max_change:?} m"
        );
        assert!(covered.into_iter().all(|n| n > 100));
        assert!(worst.into_iter().all(|d| d >= 0.));
        assert!(
            max_change.into_iter().all(|d| d > 0.001),
            "no moving garment response"
        );
    }
    costs.sort();
    println!("Hair contact p95 {:?}", costs[costs.len() * 95 / 100]);
}

#[test]
#[ignore = "run with --release --ignored --nocapture"]
fn cost() {
    let mut hair = aha();
    for run in 0..5 {
        let start = std::time::Instant::now();
        for i in 0..1000 {
            let head = Quat::from_rotation_y(0.4 * (i as f32 * 0.1).sin());
            std::hint::black_box(frame(
                &mut hair,
                (run * 1000 + i) as f64 * 1000. / 30.,
                head,
            ));
        }
        println!("{:?} per 30Hz update", start.elapsed() / 1000);
    }
}
