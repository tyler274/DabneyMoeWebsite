use super::{Strand, Support};
use glam::{Mat4, Quat, Vec3};

// The bind-space grids guide the drape in the moving Chest_M frame.
// The deformed surface, not the grid, gets the final contact pass.
mod fabric;
use fabric::{Fabric, Locks};

use crate::policy::{COLUMNS, HEIGHT, ROWS, WIDTH, bilinear, cell, tile};
const CELL: f32 = 0.001;
const BOTTOM: f32 = 1.10;
const EDGE_SLOPE: f32 = 1.5;
const TILE: usize = 10;
const _: () = assert!(COLUMNS == WIDTH.div_ceil(TILE) && ROWS == HEIGHT.div_ceil(TILE));

#[derive(Default)]
struct Garment(Vec<f32>);

impl Garment {
    fn grid(p: Vec3) -> (f32, f32) {
        (p.x / CELL + (WIDTH / 2) as f32, (p.y - BOTTOM) / CELL)
    }

    fn add(&mut self, [a, b, c]: [Vec3; 3]) {
        let (x0, y0) = Self::grid(a.min(b).min(c));
        let (x1, y1) = Self::grid(a.max(b).max(c));
        let u = b - a;
        let v = c - a;
        let det = u.cross(v).z;
        if det.abs() < 1e-12 {
            return;
        }
        for y in y0.ceil() as usize..=(y1 as usize).min(HEIGHT - 1) {
            for x in x0.ceil() as usize..=(x1 as usize).min(WIDTH - 1) {
                let w = Vec3::new(
                    (x as f32 - (WIDTH / 2) as f32) * CELL,
                    BOTTOM + y as f32 * CELL,
                    0.,
                ) - a;
                let s = w.cross(v).z / det;
                let t = u.cross(w).z / det;
                if s >= 0. && t >= 0. && s + t <= 1. {
                    let d = &mut self.0[cell(x, y)];
                    *d = d.max(a.z + s * u.z + t * v.z);
                }
            }
        }
    }

    fn finish(&mut self) {
        // Extend the closest valid shoulder sample into missing cells. Do not
        // interpolate a front lock through a hole toward the back of the coat.
        let mut queue = std::collections::VecDeque::new();
        for (i, d) in self.0.iter_mut().enumerate() {
            if *d >= 0. {
                queue.push_back(i);
            } else {
                *d = -1.;
            }
        }
        while let Some(i) = queue.pop_front() {
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(WIDTH), i + WIDTH] {
                if j < self.0.len() && (j % WIDTH).abs_diff(i % WIDTH) <= 1 && self.0[j] < 0. {
                    self.0[j] = self.0[i];
                    queue.push_back(j);
                }
            }
        }
    }

    // Taper the back surface past the shoulder edge instead of switching
    // collision on abruptly when a vertex first overlaps a triangle. Two
    // sweeps bound depth changes to 1.5 mm per mm along either grid axis.
    fn soften_edges(&mut self) {
        let drop = EDGE_SLOPE * CELL;
        for row in self.0.chunks_exact_mut(WIDTH) {
            for x in 1..WIDTH {
                row[x] = row[x].max(row[x - 1] - drop);
            }
            for x in (0..WIDTH - 1).rev() {
                row[x] = row[x].max(row[x + 1] - drop);
            }
        }
        for i in WIDTH..self.0.len() {
            self.0[i] = self.0[i].max(self.0[i - WIDTH] - drop);
        }
        for i in (0..self.0.len() - WIDTH).rev() {
            self.0[i] = self.0[i].max(self.0[i + WIDTH] - drop);
        }
    }

    fn depth(&self, p: Vec3) -> f32 {
        let (x, y) = Self::grid(p);
        let x = x.clamp(0., (WIDTH - 2) as f32);
        let y = y.clamp(0., (HEIGHT - 2) as f32);
        let i = bilinear(x as usize, y as usize);
        let row = |j| self.0[j] + x.fract() * (self.0[j + 1] - self.0[j]);
        row(i) + y.fract() * (row(i + WIDTH) - row(i))
    }
}

struct Sample {
    pos: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
    // Rotating an ancestor translates the descendant's pivot. Its lever
    // ends at the next fork, not at the skinned vertex.
    levers: Vec<(usize, Vec3)>,
}

impl Sample {
    fn skinned(&self, palette: &[Mat4]) -> Vec3 {
        let mut p = Vec3::ZERO;
        for (&j, &w) in self.joints.iter().zip(&self.weights) {
            if w > 0. {
                p += palette[j as usize].transform_point3(self.pos) * w;
            }
        }
        p
    }
}

#[derive(Default)]
pub(super) struct Contact {
    surface: Garment,
    back: Garment,
    front: Locks,
    rear: Locks,
    fabric: Fabric,
    rear_links: Vec<usize>,
    links: Vec<usize>,
    corrections: Vec<f32>,
    triangles: Vec<Vec<[Vec3; 3]>>,
}

impl Contact {
    pub(super) fn new(glb: &gltf::Gltf, strands: &[Strand]) -> Self {
        let mut surface = Garment(vec![-1.; WIDTH * HEIGHT]);
        let mut back = Garment(vec![-1.; WIDTH * HEIGHT]);
        let mut front = Locks::default();
        let mut rear = Locks::default();
        let rear_links: Vec<_> = strands
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (s.support == Support::Back).then_some(i))
            .collect();
        let mut triangles = vec![Vec::new(); COLUMNS * ROWS];
        let links: Vec<_> = strands
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (s.support == Support::Chest).then_some(i))
            .collect();
        for mesh in glb.meshes() {
            for primitive in mesh.primitives() {
                let r = primitive.reader(|_| glb.blob.as_deref());
                let Some(positions) = r.read_positions() else {
                    continue;
                };
                match mesh.name() {
                    Some("Body") => {
                        let points: Vec<_> = positions.map(Vec3::from).collect();
                        // Aha's Body also contains ornaments bound to hair chains.
                        // They move with the locks, not with the stationary coat.
                        let mut movable = vec![false; points.len()];
                        if let (Some(joints), Some(weights)) = (r.read_joints(0), r.read_weights(0))
                        {
                            for (flag, (j, w)) in movable
                                .iter_mut()
                                .zip(joints.into_u16().zip(weights.into_f32()))
                            {
                                *flag = j.into_iter().zip(w).any(|(id, weight)| {
                                    weight > 0.
                                        && rear_links
                                            .iter()
                                            .any(|&i| strands[i].joint == id as usize)
                                });
                            }
                        }
                        if let Some(indices) = r.read_indices() {
                            for tri in indices.into_u32().collect::<Vec<_>>().chunks_exact(3) {
                                if tri.iter().any(|&i| movable[i as usize]) {
                                    continue;
                                }
                                let t = [tri[0], tri[1], tri[2]].map(|i| points[i as usize]);
                                surface.add(t);
                                back.add(t.map(|p| Vec3::new(p.x, p.y, -p.z)));
                                let [a, b, c] = t;
                                let (x0, y0) = Garment::grid(a.min(b).min(c));
                                let (x1, y1) = Garment::grid(a.max(b).max(c));
                                if x1 < 0. || y1 < 0. {
                                    continue;
                                }
                                for y in y0 as usize / TILE..=(y1 as usize / TILE).min(ROWS - 1) {
                                    for x in
                                        x0 as usize / TILE..=(x1 as usize / TILE).min(COLUMNS - 1)
                                    {
                                        triangles[tile(x, y)].push(t);
                                    }
                                }
                            }
                        }
                    }
                    Some("Hair") => {
                        let (Some(joints), Some(weights)) = (r.read_joints(0), r.read_weights(0))
                        else {
                            continue;
                        };
                        let mut vertices = vec![None; positions.len()];
                        for (vertex, ((pos, joints), weights)) in vertices
                            .iter_mut()
                            .zip(positions.zip(joints.into_u16()).zip(weights.into_f32()))
                        {
                            let pos = Vec3::from(pos);
                            let back = joints.into_iter().zip(weights).any(|(id, w)| {
                                w > 0.
                                    && rear_links.iter().any(|&i| strands[i].joint == id as usize)
                            });
                            if !back && pos.y > 1.45 {
                                continue;
                            }
                            let chain = if back { &rear_links } else { &links };
                            let mut levers: Vec<(usize, Vec3)> = Vec::new();
                            for (joint, w) in joints.into_iter().zip(weights) {
                                if w == 0. {
                                    continue;
                                }
                                let mut end = pos;
                                let mut link = chain
                                    .iter()
                                    .copied()
                                    .find(|&i| strands[i].joint == joint as usize);
                                while let Some(i) = link {
                                    let s = &strands[i];
                                    if !matches!(s.support, Support::Chest | Support::Back) {
                                        break;
                                    }
                                    let lever = w * (end - s.root);
                                    if let Some((_, v)) = levers.iter_mut().find(|(k, _)| *k == i) {
                                        *v += lever;
                                    } else {
                                        levers.push((i, lever));
                                    }
                                    end = s.root;
                                    link = s.parent;
                                }
                            }
                            if !levers.is_empty() {
                                let collection = if back { &mut rear } else { &mut front };
                                let id = collection.samples.len();
                                *vertex = Some((back, id));
                                if (1.0..1.48).contains(&pos.y) {
                                    collection.guides.push(id);
                                }
                                collection.samples.push(Sample {
                                    pos,
                                    joints,
                                    weights,
                                    levers,
                                });
                            }
                        }
                        if let Some(indices) = r.read_indices() {
                            for tri in indices.into_u32().collect::<Vec<_>>().chunks_exact(3) {
                                let [Some((back, a)), Some((b_side, b)), Some((c_side, c))] =
                                    [tri[0], tri[1], tri[2]].map(|i| vertices[i as usize])
                                else {
                                    continue;
                                };
                                if back == b_side && back == c_side {
                                    let locks = if back { &mut rear } else { &mut front };
                                    locks.faces.push([a, b, c]);
                                }
                            }
                        }
                    }
                    _ => (),
                }
            }
        }
        surface.finish();
        back.soften_edges();
        Self {
            surface,
            back,
            front,
            rear,
            fabric: Fabric::default(),
            rear_links,
            links,
            corrections: vec![0.; strands.len()],
            triangles,
        }
    }

    // At seams and the silhouette, interpolation may cross an abrupt depth
    // change. Resolve residual penetrations against the actual local faces.
    fn exact_gap(&self, p: Vec3) -> Option<f32> {
        let (x, y) = Garment::grid(p);
        if !(0.0..WIDTH as f32).contains(&x) || !(0.0..HEIGHT as f32).contains(&y) {
            return None;
        }
        self.triangles[tile(x as usize / TILE, y as usize / TILE)]
            .iter()
            .filter_map(|&[a, b, c]| {
                let (u, v, w) = (b - a, c - a, p - a);
                let det = u.cross(v).z;
                let s = w.cross(v).z / det;
                let t = u.cross(w).z / det;
                (s >= 0. && t >= 0. && s + t <= 1.).then_some(w.z - s * u.z - t * v.z)
            })
            .min_by(f32::total_cmp)
    }

    pub(super) fn target(&self, s: &Strand, pivot: Vec3, head: Quat) -> Vec3 {
        let bind = s.root + s.axis * s.length;
        let load = (head.to_scaled_axis().length() / 0.65).min(1.);
        let mut goal = bind;
        goal.x += 0.1 * (pivot.x - s.root.x);
        // The lowered lock slides inwards across the sloping shoulder.
        let tilt = (head * Vec3::X).y;
        let slide = (-tilt * bind.x.signum() / 0.38).clamp(0., 1.);
        let reach = ((pivot.y - 1.395) / 0.025).clamp(0., 1.);
        let inward = slide * 0.048 * reach;
        goal.x -= bind.x.signum() * inward.min((bind.x.abs() - 0.045).max(0.));
        // Preserve the neck opening at the roots. Below it, the high side
        // slides toward the sternum while the low side fans over the coat.
        if s.root.y > 1.44 {
            goal.x = goal.x.abs().max(bind.x.abs().min(0.0562)) * bind.x.signum();
        }
        let raised = (tilt * bind.x.signum() / 0.38).clamp(0., 1.);
        if s.root.y < 1.44 && bind.x.abs() < 0.10 {
            goal.x *= 1. - raised * 0.79 + slide * 0.17;
        }
        if bind.y < 1.28 {
            goal.x *= 1. - 0.707 * load;
        }
        // Keep enough length available to drop on a high shoulder.
        goal.x = pivot.x + (goal.x - pivot.x).clamp(-s.length * 0.64, s.length * 0.64);
        let radius = (s.length * s.length - (goal.x - pivot.x).powi(2))
            .max(0.)
            .sqrt();
        let mut low = pivot.z - radius * 0.65;
        let mut high = pivot.z + radius * 0.94;
        for _ in 0..8 {
            let z = (low + high) * 0.5;
            let y = pivot.y - (radius * radius - (z - pivot.z).powi(2)).max(0.).sqrt();
            let depth = self.surface.depth(Vec3::new(goal.x, y, z));
            if z < depth + 0.011 {
                low = z;
            } else {
                high = z;
            }
        }
        let follow = if s.root.y > 1.44 { 0.586 } else { 1. };
        goal.z += (high - goal.z) * load * follow;
        goal
    }

    // Rear locks may lift freely. Only push out of the shoulder, never pull
    // the rest of the cascade onto the back. A pitch correction changes the
    // signed rear clearance by -arm.y per radian, including at shared forks.
    fn solve_back(&mut self, strands: &[Strand], palette: &mut [Mat4]) {
        for _ in 0..8 {
            self.corrections.fill(0.);
            let mut touched = false;
            for &id in &self.rear.guides {
                let sample = &self.rear.samples[id];
                let p = sample.skinned(palette);
                let (x, y) = Garment::grid(p);
                let outside = (-x).max(x - (WIDTH - 1) as f32).max(0.)
                    + (-y).max(y - (HEIGHT - 1) as f32).max(0.);
                // Continue the taper outside the sampled rectangle. Above the
                // collar the skull, not the coat, supports the hair roots.
                let gap = -p.z - self.back.depth(p)
                    + outside * CELL * EDGE_SLOPE
                    + (p.y - 1.405).max(0.) * 5.;
                if gap >= 0.003 {
                    continue;
                }
                let mut error = 0.003 - gap;
                let mut norm = 0.0001;
                for &(i, v) in &sample.levers {
                    let d = -palette[strands[i].joint].transform_vector3(v).y;
                    norm += d * d;
                    error -= d * self.corrections[i];
                }
                if error <= 0. {
                    continue;
                }
                touched = true;
                for &(i, v) in &sample.levers {
                    let d = -palette[strands[i].joint].transform_vector3(v).y;
                    self.corrections[i] += 0.8 * error * d / norm;
                }
            }
            if !touched {
                break;
            }
            for &i in &self.rear_links {
                let s = &strands[i];
                let m = palette[s.joint];
                let parent = s.parent.map_or(m, |j| palette[strands[j].joint]);
                let pivot = parent.transform_point3(s.root);
                let turn = Mat4::from_rotation_x(self.corrections[i].clamp(-0.2, 0.2));
                let mut rotated = turn * m;
                rotated.w_axis = (pivot - rotated.transform_vector3(s.root)).extend(1.);
                palette[s.joint] = rotated;
            }
        }
    }

    pub(super) fn solve(&mut self, strands: &[Strand], palette: &mut [Mat4], head: Quat) {
        self.solve_back(strands, palette);
        let engagement = (head.to_scaled_axis().length() / 0.45).min(1.);
        if engagement == 0. {
            return;
        }
        for pass in 0..24 {
            let verify = pass >= 16;
            let mut touched = false;
            self.corrections.fill(0.);
            for &id in &self.front.guides {
                let sample = &self.front.samples[id];
                let p = sample.skinned(palette);
                if p.y > 1.405 || (!verify && sample.pos.y > 1.41) {
                    continue;
                }
                let pull = ((1.38 - p.y) / 0.035).clamp(0., 1.);
                let gap = if verify {
                    let Some(gap) = self.exact_gap(p) else {
                        continue;
                    };
                    if gap > 0.0005 {
                        continue;
                    }
                    gap
                } else {
                    p.z - self.surface.depth(p)
                };
                let slope = ((self.surface.depth(p + Vec3::Y * 0.004)
                    - self.surface.depth(p - Vec3::Y * 0.004))
                    / 0.008)
                    .clamp(-1.6, 1.6);
                let derivative = |(i, v): (usize, Vec3)| {
                    let arm = palette[strands[i].joint].transform_vector3(v);
                    arm.y + slope.min(0.) * arm.z.max(0.)
                };
                let mut change = 0.;
                let mut norm = 0.0001;
                for &lever in &sample.levers {
                    let d = derivative(lever);
                    norm += d * d;
                    change += d * self.corrections[lever.0];
                }
                let clearance = if verify { 0.001 } else { 0.003 };
                let error = clearance - gap - change;
                let rate = if error > 0. {
                    0.75
                } else if pass < 6 {
                    0.0255 * engagement * pull
                } else {
                    continue;
                };
                touched = true;
                for &lever in &sample.levers {
                    self.corrections[lever.0] += rate * error * derivative(lever) / norm;
                }
            }
            if verify && !touched {
                break;
            }
            for &i in &self.links {
                let s = &strands[i];
                let pivot = palette[strands[s.parent.unwrap()].joint].transform_point3(s.root);
                let axis = palette[s.joint].transform_vector3(s.axis);
                let mut axis = Quat::from_rotation_x(self.corrections[i].clamp(-0.3, 0.3)) * axis;
                axis.y = axis.y.min(-0.2);
                let rotation = Quat::from_rotation_arc(s.axis, axis.normalize());
                palette[s.joint] =
                    Mat4::from_rotation_translation(rotation, pivot - rotation * s.root);
            }
        }
    }
}
