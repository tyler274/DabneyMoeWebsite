//! Aha garment solver. All distances are in GLB metres, before camera projection.
mod chains;
mod contact;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec3};
use serde::Deserialize;
use std::collections::BTreeMap;

const STEP_MS: f64 = 1000. / 120.;
const DT: f32 = 1. / 120.;

#[derive(Deserialize)]
struct Asset {
    version: u8,
    signature: u32,
    counts: Vec<usize>,
    panels: Vec<Panel>,
    bindings: Vec<(usize, usize, usize, f32, f32, f32)>,
}

#[derive(Deserialize)]
struct Panel {
    group: String,
    rest: Vec<[f32; 3]>,
    attach: Vec<String>,
    pins: Vec<usize>,
    faces: Vec<[usize; 3]>,
    thickness: f32,
    armholes: BTreeMap<usize, String>,
}

#[derive(Clone, Copy)]
struct Face {
    ids: [usize; 3],
    radius: f32,
    seams: u8,
}

struct Particle {
    rest: Vec3,
    joint: usize,
    stiffness: f32,
}

#[derive(Clone, Copy)]
struct Capsule {
    pins: [(usize, Vec3); 2],
    old: [Vec3; 2],
    now: [Vec3; 2],
    radius: f32,
    seam: u8,
}

struct Link {
    a: usize,
    b: usize,
    length: f32,
    compliance: f32,
    lambda: f32,
}

pub(crate) struct Binding {
    vertex: usize,
    face: usize,
    weights: [f32; 3],
    offset: Vec3,
    strength: f32,
}

#[derive(Clone)]
struct Pose {
    target: Vec<Vec3>,
    body: Vec<[Vec3; 2]>,
}

impl Pose {
    fn between(&self, next: &Self, t: f32) -> Self {
        Self {
            target: self
                .target
                .iter()
                .zip(&next.target)
                .map(|(x, y)| x.lerp(*y, t))
                .collect(),
            body: self
                .body
                .iter()
                .zip(&next.body)
                .map(|(x, y)| [x[0].lerp(y[0], t), x[1].lerp(y[1], t)])
                .collect(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Metrics {
    pub steps: u64,
    pub subdivisions: u64,
    pub fallbacks: u64,
    pub resets: u64,
}

pub(crate) struct Cloth {
    chains: chains::Chains,
    surface_joints: Vec<usize>,
    particles: Vec<Particle>,
    free: Vec<bool>,
    faces: Vec<Face>,
    links: Vec<Link>,
    capsules: Vec<Capsule>,
    contacts: contact::Contacts,
    positions: Vec<Vec3>,
    velocities: Vec<Vec3>,
    previous: Option<(f64, Pose)>,
    simulated: Pose,
    remainder: f64,
    last_valid: Vec<Mat4>,
    low: bool,
    pub metrics: Metrics,
    pub fabric: Vec<[Vec3; 3]>,
    pub bindings: Vec<Vec<Binding>>,
}

fn barycentric(triangle: [Vec3; 3], w: [f32; 3]) -> Vec3 {
    triangle[0] * w[0] + triangle[1] * w[1] + triangle[2] * w[2]
}

impl Cloth {
    pub fn new<'a>(
        glb: &gltf::Gltf,
        bones: impl Iterator<Item = (usize, &'a str, Option<usize>, Vec3)>,
    ) -> Result<Self> {
        let bones: Vec<_> = bones.collect();
        let asset: Asset = serde_json::from_slice(include_bytes!(
            "../../../../../public/vtuber/studio/aha/cloth.json"
        ))?;
        let mut signature = 2166136261u32;
        let mut batches = Vec::new();
        for primitive in glb.meshes().flat_map(|m| m.primitives()) {
            let reader = primitive.reader(|_| glb.blob.as_deref());
            let positions: Vec<_> = reader
                .read_positions()
                .context("Aha positions")?
                .map(Vec3::from_array)
                .collect();
            for p in &positions {
                for word in p.to_array() {
                    signature = (signature ^ word.to_bits()).wrapping_mul(16777619);
                }
            }
            batches.push(positions);
        }
        ensure!(
            asset.version == 1
                && signature == asset.signature
                && batches.iter().map(Vec::len).eq(asset.counts),
            "Aha cloth bindings do not match this mesh"
        );
        let bone = |name: &str| {
            bones
                .iter()
                .find(|b| b.1 == name)
                .map(|b| (b.0, b.3))
                .context("Missing Aha attachment joint")
        };
        let mut faces = vec![];
        let mut links = vec![];
        let mut particles = vec![];
        let mut free = vec![];
        for panel in asset.panels {
            let start = particles.len();
            let (stiffness, stretch, shear, bend) = match panel.group.as_str() {
                "skirt" => (28., 0.000002, 0.000008, 0.00018),
                "coat" => (58., 0.000003, 0.00001, 0.000065),
                _ => (19., 0.000001, 0.000006, 0.00032),
            };
            for (i, (&point, name)) in panel.rest.iter().zip(panel.attach.iter()).enumerate() {
                let joint = bone(name)?.0;
                particles.push(Particle {
                    rest: point.into(),
                    joint,
                    stiffness,
                });
                free.push(!panel.pins.contains(&i));
            }
            let mut opposite = BTreeMap::new();
            let mut link = |a: usize, b: usize, compliance| {
                let length = particles[start + a]
                    .rest
                    .distance(particles[start + b].rest);
                links.push(Link {
                    a: start + a,
                    b: start + b,
                    length,
                    compliance,
                    lambda: 0.,
                });
            };
            for (i, ids) in panel.faces.iter().enumerate() {
                let seams = match panel.armholes.get(&i).map(String::as_str) {
                    Some("L") => 1,
                    Some("R") => 2,
                    _ => 0,
                };
                faces.push(Face {
                    ids: ids.map(|j| start + j),
                    radius: panel.thickness,
                    seams,
                });
                for j in 0..3 {
                    let (a, b, c) = (ids[j], ids[(j + 1) % 3], ids[(j + 2) % 3]);
                    if let Some(other) = opposite.insert((a.min(b), a.max(b)), c) {
                        link(c, other, bend);
                    } else {
                        let diagonal = a.abs_diff(b) > 1
                            && panel.rest[a][1] != panel.rest[b][1]
                            && a.abs_diff(b) != panel.pins.len();
                        link(a, b, if diagonal { shear } else { stretch });
                    }
                }
            }
        }
        let mut bindings: Vec<Vec<Binding>> = (0..batches.len()).map(|_| vec![]).collect();
        for (batch, vertex, face, u, v, strength) in asset.bindings {
            let weights = [u, v, 1. - u - v];
            let rest = barycentric(faces[face].ids.map(|j| particles[j].rest), weights);
            bindings[batch].push(Binding {
                vertex,
                face,
                weights,
                offset: batches[batch][vertex] - rest,
                strength,
            });
        }
        let mut capsules = vec![];
        let mut capsule = |a: &str, b: &str, radius, seam| -> Result<()> {
            let pins = [bone(a)?, bone(b)?];
            let now = pins.map(|pin| pin.1);
            capsules.push(Capsule {
                pins,
                old: now,
                now,
                radius,
                seam,
            });
            Ok(())
        };
        capsule("Shoulder_L", "Elbow_L", 0.039, 1)?;
        capsule("Shoulder_R", "Elbow_R", 0.039, 2)?;
        capsule("Elbow_L", "Wrist_L", 0.036, 0)?;
        capsule("Elbow_R", "Wrist_R", 0.036, 0)?;
        capsule("Spine1_M", "Chest_M", 0.050, 0)?;
        capsule("Hip_L", "HipPart1_L", 0.053, 0)?;
        capsule("Hip_R", "HipPart1_R", 0.053, 0)?;
        let positions: Vec<_> = particles.iter().map(|p| p.rest).collect();
        let simulated = Pose {
            target: positions.clone(),
            body: capsules.iter().map(|c| c.now).collect(),
        };
        let fabric = faces.iter().map(|f| f.ids.map(|i| positions[i])).collect();
        let surface_joints = bones
            .iter()
            .filter(|b| {
                b.1.starts_with("RibbonL_")
                    || b.1.starts_with("RibbonR_")
                    || (b.1.starts_with("Skirt") && !b.1.contains("Ribbon"))
            })
            .map(|b| b.0)
            .collect();
        Ok(Self {
            chains: chains::Chains::new(glb, bones.into_iter()),
            surface_joints,
            particles,
            faces,
            links,
            free,
            capsules,
            contacts: Default::default(),
            velocities: vec![Vec3::ZERO; positions.len()],
            positions,
            simulated,
            previous: None,
            remainder: 0.,
            last_valid: vec![],
            low: false,
            metrics: Default::default(),
            fabric,
            bindings,
        })
    }

    pub fn reset(&mut self) {
        self.chains.reset();
        self.previous = None;
        self.remainder = 0.;
        self.velocities.fill(Vec3::ZERO);
    }

    fn pose(&self, m: &[Mat4]) -> Pose {
        Pose {
            target: self
                .particles
                .iter()
                .map(|p| m[p.joint].transform_point3(p.rest))
                .collect(),
            body: self
                .capsules
                .iter()
                .map(|c| c.pins.map(|(i, p)| m[i].transform_point3(p)))
                .collect(),
        }
    }

    fn material(&mut self, next: &Pose, dt: f32) -> Vec<Vec3> {
        let mut proposal = self.positions.clone();
        for (i, p) in proposal.iter_mut().enumerate() {
            if self.free[i] {
                let w = self.particles[i].stiffness;
                let compliance = 1. / (w * w * dt * dt);
                *p += self.velocities[i] * (dt / (1. + dt * w * 1.3));
                *p += (next.target[i] - *p) / (1. + compliance);
            } else {
                *p = next.target[i];
            }
        }
        for l in &mut self.links {
            l.lambda = 0.;
        }
        for _ in 0..5 {
            for l in &mut self.links {
                let d = proposal[l.b] - proposal[l.a];
                let s = d.length();
                let w = usize::from(self.free[l.a]) + usize::from(self.free[l.b]);
                if s < 1e-7 || w == 0 {
                    continue;
                }
                let alpha = l.compliance / (dt * dt);
                let lambda = (l.length - s - alpha * l.lambda) / (w as f32 + alpha);
                l.lambda += lambda;
                let delta = d * (lambda / s);
                if self.free[l.a] {
                    proposal[l.a] -= delta;
                }
                if self.free[l.b] {
                    proposal[l.b] += delta;
                }
            }
        }
        // Protect short collar edges at the transition from a pinned shoulder
        // to a free panel. Preserve the compliant response below 7% strain.
        for _ in 0..3 {
            for link in &self.links {
                let d = proposal[link.b] - proposal[link.a];
                let limit = link.length * 1.07;
                if d.length_squared() <= limit * limit {
                    continue;
                }
                let correction = d * (1. - limit / d.length());
                match (self.free[link.a], self.free[link.b]) {
                    (true, true) => {
                        proposal[link.a] += 0.5 * correction;
                        proposal[link.b] -= 0.5 * correction;
                    }
                    (true, false) => proposal[link.a] += correction,
                    (false, true) => proposal[link.b] -= correction,
                    (false, false) => (),
                }
            }
        }
        proposal
    }

    fn project(&mut self, next: &Pose, proposal: &mut [Vec3]) -> Result<&[Vec3], ()> {
        for (i, cap) in self.capsules.iter_mut().enumerate() {
            cap.old = self.simulated.body[i];
            cap.now = next.body[i];
            if cap
                .now
                .iter()
                .zip(cap.old)
                .any(|(a, b)| a.distance_squared(b) > 0.035 * 0.035)
            {
                return Err(());
            }
        }
        let touched = self.contacts.solve(
            &self.faces,
            &self.free,
            &self.positions,
            proposal,
            &self.capsules,
        )?;
        for f in &self.faces {
            let normal = |p: &[Vec3]| {
                let [a, b, c] = f.ids.map(|i| p[i]);
                (b - a).cross(c - a)
            };
            if normal(proposal).dot(normal(&self.positions)) <= 0.
                || normal(proposal).length_squared() < 1e-12
            {
                return Err(());
            }
        }
        if proposal.iter().any(|p| !p.is_finite()) {
            return Err(());
        }
        Ok(touched)
    }

    fn step(&mut self, next: Pose, dt: f32, depth: u8) -> Result<(), ()> {
        let mut p = self.material(&next, dt);
        let Ok(touched) = self.project(&next, &mut p) else {
            if depth >= 3 {
                return Err(());
            }
            self.metrics.subdivisions += 1;
            self.step(self.simulated.between(&next, 0.5), dt / 2., depth + 1)?;
            return self.step(next, dt / 2., depth + 1);
        };
        // Coulomb-style tangential drag is separate from normal projection.
        let normals = touched.to_vec();
        for (i, velocity) in self.velocities.iter_mut().enumerate() {
            let mut delta = p[i] - self.positions[i];
            if let Some(n) = normals[i].try_normalize() {
                let tangent = delta - n * delta.dot(n);
                delta -= tangent.clamp_length_max(0.18 * normals[i].length());
            }
            *velocity = (delta / dt).clamp_length_max(2.5);
        }
        self.positions = p;
        self.simulated = next;
        Ok(())
    }

    fn advance(&mut self, now: f64, input: Pose) -> Result<Vec<Vec3>, ()> {
        // Reject even a bad sub-tick sample: accepting it would poison the next
        // interpolated pose or make swept body bounds silently vanish.
        if !now.is_finite()
            || input
                .target
                .iter()
                .chain(input.body.iter().flatten())
                .any(|p| !p.is_finite())
        {
            return Err(());
        }
        let elapsed = self.previous.as_ref().map_or(-1., |(t, _)| now - t);
        if !(0.0..=100.).contains(&elapsed) {
            if self.previous.is_some() {
                self.metrics.resets += 1;
            }
            self.reset();
            // Replay from the validated rest drape, not an arbitrary intersecting
            // pose. Sweep even the first input when resuming a raised arm.
            self.simulated.target = self.particles.iter().map(|p| p.rest).collect();
            self.simulated.body = self.capsules.iter().map(|c| c.pins.map(|p| p.1)).collect();
            self.positions.clone_from(&self.simulated.target);
            let rest = self.simulated.clone();
            let distance = rest
                .body
                .iter()
                .flatten()
                .zip(input.body.iter().flatten())
                .map(|(a, b)| a.distance(*b))
                .fold(0., f32::max);
            let count = ((distance / 0.024).ceil() as u32).clamp(1, 48);
            for i in 1..=count {
                let next = rest.between(&input, i as f32 / count as f32);
                let mut p = next.target.clone();
                self.project(&next, &mut p)?;
                self.positions = p;
                self.simulated = next;
            }
        } else {
            self.remainder += elapsed;
            while self.remainder + 1e-8 >= STEP_MS {
                self.remainder = (self.remainder - STEP_MS).max(0.);
                let t = (1. - self.remainder / elapsed) as f32;
                let next = self.previous.as_ref().unwrap().1.between(&input, t);
                self.step(next, DT, 0)?;
                self.metrics.steps += 1;
            }
        }
        // Transport the render pose to the exact input time. Never feed a
        // fractional prediction back into the 120 Hz state.
        let mut display = self.positions.clone();
        if self.remainder > 1e-8 || elapsed == 0. {
            for (i, p) in display.iter_mut().enumerate() {
                if !self.free[i] {
                    *p = input.target[i];
                }
            }
            self.project(&input, &mut display)?;
        }
        self.previous = Some((now, input));
        Ok(display)
    }

    pub fn apply(&mut self, now: f64, palette: &mut [Mat4], low: bool) {
        if low != self.low {
            self.reset();
            self.low = low;
        }
        if low {
            self.chains.apply(now, palette);
            self.fabric.clear();
            // The previous surface no longer exists. If high quality resumes
            // with invalid data, fall back to the matching *rest* palette.
            self.last_valid.clear();
            return;
        }
        if self.last_valid.is_empty() {
            self.last_valid = vec![Mat4::IDENTITY; palette.len()];
        }
        match self.advance(now, self.pose(palette)) {
            Ok(display) => {
                self.fabric.clear();
                self.fabric
                    .extend(self.faces.iter().map(|f| f.ids.map(|i| display[i])));
                self.last_valid.copy_from_slice(palette);
            }
            Err(()) => {
                self.metrics.fallbacks += 1;
                self.reset();
                palette.copy_from_slice(&self.last_valid);
                if self.fabric.is_empty() {
                    self.fabric.extend(
                        self.faces
                            .iter()
                            .map(|f| f.ids.map(|i| self.particles[i].rest)),
                    );
                }
            }
        }
        self.chains.apply(now, palette);
        for &i in &self.surface_joints {
            palette[i] = self.last_valid[i];
        }
    }

    pub fn deform(
        &self,
        batch: usize,
        palette: &[Mat4],
        projection: Mat4,
        output: &mut [[f32; 4]],
    ) {
        for b in &self.bindings[batch] {
            if self.low {
                output[b.vertex] = [0.; 4];
                continue;
            }
            let base = barycentric(self.fabric[b.face], b.weights);
            let joint = self.particles[self.faces[b.face].ids[0]].joint;
            let pos = base + palette[joint].transform_vector3(b.offset);
            output[b.vertex] = projection
                .transform_point3(pos)
                .extend(b.strength)
                .to_array();
        }
    }
}
