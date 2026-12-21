use glam::{Mat4, Quat, Vec3};

#[cfg(test)]
#[path = "hair_tests.rs"]
mod tests;

const STEP_MS: f64 = 1000. / 120.;
const DT: f32 = 1. / 120.;

#[derive(PartialEq)]
enum Support {
    Head,
    Back,
    Temple,
    Chest,
}

struct Strand {
    joint: usize,
    parent: Option<usize>,
    root: Vec3,
    axis: Vec3,
    length: f32,
    frequency: f32,
    inertia: f32,
    max_swing: f32,
    support: Support,
    offset: Vec3,
    velocity: Vec3,
}

mod contact;
use contact::Contact;

#[derive(Default)]
pub struct Hair {
    contact: Contact,
    strands: Vec<Strand>,
    chest: Option<usize>,
    local: Vec<Mat4>,
    last: Option<(f64, Quat)>,
    remainder: f64,
    simulated: Quat,
    angular_velocity: Vec3,
}

impl Hair {
    // Input is in parent-first order. A fork shares its parent's rigid transform,
    // including the lateral offsets of Aha's accessory and split locks.
    pub fn new<'a>(
        glb: &gltf::Gltf,
        bones: impl Iterator<Item = (usize, &'a str, Option<usize>, Vec3)>,
    ) -> Self {
        let mut hair = Self::default();
        let bones: Vec<_> = bones
            .inspect(|&(joint, name, ..)| {
                if name == "Chest_M" {
                    hair.chest = Some(joint);
                }
            })
            .filter(|(_, name, ..)| name.starts_with("Hair"))
            .collect();
        for &(joint, name, parent, root) in &bones {
            let parent = hair.strands.iter().position(|s| Some(s.joint) == parent);
            let (frequency, inertia, max_swing, tip) = if name.starts_with("HairF") {
                (36., 0.15, 0.14, 0.033)
            } else if name.starts_with("HairB") || name.starts_with("HairAss") {
                // Each link inherits its parent's displacement. Limit the local
                // impulse so it doesn't compound down the metre-long cascade.
                (12. + (root.y - 0.6).max(0.) * 8., 0.32, 0.36, 0.15)
            } else {
                (23., 0.40, 0.26, 0.066)
            };
            // The continuing link drops furthest at a fork. Weighted leaves have
            // no exported end node, so extend the incoming tangent at the tip.
            let link = bones
                .iter()
                .filter(|b| b.2 == Some(joint))
                .map(|b| b.3 - root)
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| parent.map_or(Vec3::NEG_Y, |p| hair.strands[p].axis) * tip);
            hair.strands.push(Strand {
                joint,
                parent,
                root,
                axis: link.normalize_or(Vec3::NEG_Y),
                length: link.length().max(0.001),
                frequency,
                inertia,
                max_swing,
                support: if name.starts_with("HairL_") || name.starts_with("HairR_") {
                    if parent.is_some() {
                        Support::Chest
                    } else {
                        Support::Temple
                    }
                } else if name.starts_with("HairB") || name.starts_with("HairAss") {
                    Support::Back
                } else {
                    Support::Head
                },
                offset: Vec3::ZERO,
                velocity: Vec3::ZERO,
            });
        }
        hair.contact = Contact::new(glb, &hair.strands);
        hair
    }

    pub fn reset(&mut self) {
        self.last = None;
    }

    fn advance(&mut self, now: f64, head: Quat) {
        let previous = self.last.replace((now, head));
        let (then, from) = previous.unwrap_or((now, head));
        let elapsed = now - then;
        if previous.is_none() || !(0.0..=100.).contains(&elapsed) || from.dot(head).abs() < 0.92 {
            self.simulated = head;
            self.angular_velocity = Vec3::ZERO;
            self.remainder = 0.;
            for s in &mut self.strands {
                s.offset = Vec3::ZERO;
                s.velocity = Vec3::ZERO;
            }
            return;
        }
        self.remainder += elapsed;
        while self.remainder + 1e-8 >= STEP_MS {
            self.remainder -= STEP_MS;
            let pose = from.slerp(head, (1. - self.remainder / elapsed) as f32);
            let omega = (self.simulated.inverse() * pose).to_scaled_axis() / DT;
            let impulse = (self.angular_velocity - omega).clamp_length_max(10.);
            self.angular_velocity = omega;
            self.simulated = pose;
            for s in &mut self.strands {
                let w = s.frequency;
                s.velocity += impulse * s.inertia - (s.offset * w + s.velocity * 1.25) * (w * DT);
                s.offset = (s.offset + s.velocity * DT).clamp_length_max(s.max_swing);
                if s.offset.length_squared() + s.velocity.length_squared() * DT * DT < 1e-12
                    && s.velocity.length_squared() < 1e-10
                {
                    s.velocity = Vec3::ZERO;
                    s.offset = Vec3::ZERO;
                }
            }
        }
    }

    #[cfg(test)]
    pub fn apply(&mut self, now: f64, head: Quat, palette: &mut [Mat4]) {
        self.apply_with_fabric(now, head, palette, &[]);
    }

    /// `fabric` is the final world-space garment surface, before camera projection.
    pub fn apply_with_fabric(
        &mut self,
        now: f64,
        head: Quat,
        palette: &mut [Mat4],
        fabric: &[[Vec3; 3]],
    ) {
        self.advance(now, head);
        // The authored drape, neckline and shoulder guides turn with Chest_M.
        let chest = self.chest.map_or(Mat4::IDENTITY, |i| palette[i]);
        let inverse = chest.inverse();
        let head_local = Quat::from_mat4(&chest).normalize().inverse() * head;
        for s in &self.strands {
            let base = palette[s.joint];
            let parent = s.parent.map_or(base, |p| palette[self.strands[p].joint]);
            let pivot = parent.transform_point3(s.root);
            // The nape follows the skull. Below the shoulders, gravity keeps the
            // authored drape in world space while the tips carry the spring lag.
            let follow = if s.support == Support::Back {
                let scalp = ((s.root.y - 1.32) / 0.20).clamp(0., 1.);
                Quat::IDENTITY.slerp(head, 0.04 + 0.68 * scalp * scalp)
            } else {
                head
            };
            let rest = follow * s.axis;
            let lever = (s.root - Vec3::new(0., 1.443, 0.)) / s.length;
            let lag = s.offset.cross(s.axis + lever.clamp_length_max(2.5) * 0.65);
            let mut direction = follow * (s.axis + lag).normalize_or(s.axis);
            if s.support == Support::Back && s.parent.is_some() {
                // Let the upper lengths slide back behind the shoulders rather
                // than carrying the scalp's forward displacement down the chain.
                let drift = (s.root.z - inverse.transform_point3(pivot).z).min(0.);
                direction += chest.z_axis.truncate() * (drift / s.length).max(-0.32);
                direction = direction.normalize();
            }
            if s.support == Support::Chest {
                let local_pivot = inverse.transform_point3(pivot);
                let mut delta =
                    chest.transform_point3(self.contact.target(s, local_pivot, head_local)) - pivot;
                delta.y = -((s.length * s.length - delta.x * delta.x - delta.z * delta.z).max(0.))
                    .sqrt()
                    .max(0.45 * s.length);
                let axis = (delta + lag * s.length * 0.15).normalize_or(s.axis);
                let rotation = Quat::from_rotation_arc(s.axis, axis);
                palette[s.joint] =
                    Mat4::from_rotation_translation(rotation, pivot - rotation * s.root);
                continue;
            }
            if s.support == Support::Temple {
                // Flare the roots around the cheek on deep turns before the
                // lower links bend back toward the neckline.
                let bend = (head.to_scaled_axis().length() - 0.45).clamp(0., 1.);
                direction = head
                    * (s.axis + lag * 0.25 + Vec3::new(s.root.x.signum(), 0., 0.6) * (bend * 0.15))
                        .normalize();
                let end = inverse.transform_point3(pivot + direction * s.length);
                direction += chest.z_axis.truncate() * ((1.42 - end.y).max(0.) * 0.75 / s.length);
                direction = direction.normalize();
            }
            let end = pivot + direction * s.length;
            let local_end = inverse.transform_point3(end);
            // Aha bind-space metres. The skull follows the head, while the neck
            // and shoulder capsules stay with the torso. Never push authored
            // neutral points outward if a lock starts inside a proxy.
            if local_end.y > 1.22 {
                let bind_end = s.root + s.axis * s.length;
                let skull = Vec3::new(0., 1.507, 0.005);
                let neck = |v: Vec3| Vec3::new(0., v.y.clamp(1.34, 1.445), -0.009);
                let shoulder = |v: Vec3| Vec3::new(v.x.clamp(-0.115, 0.115), 1.321, -0.01);
                for (center, bind_center, radius) in [
                    (base.transform_point3(skull), skull, 0.087_f32),
                    (
                        chest.transform_point3(neck(local_end)),
                        neck(bind_end),
                        0.056,
                    ),
                    (
                        chest.transform_point3(shoulder(local_end)),
                        shoulder(bind_end),
                        0.071,
                    ),
                ] {
                    let separation = pivot + direction * s.length - center;
                    let clearance = radius.min(bind_end.distance(bind_center));
                    if separation.length_squared() < clearance * clearance {
                        direction = (center + separation.normalize_or(rest) * clearance - pivot)
                            .normalize_or(rest);
                    }
                }
            }
            let swing = Quat::from_rotation_arc(rest, direction)
                .to_scaled_axis()
                .clamp_length_max(s.max_swing);
            let rotation = Quat::from_scaled_axis(swing) * follow;
            palette[s.joint] = Mat4::from_rotation_translation(rotation, pivot - rotation * s.root);
        }
        // Sample blended vertices in chest space without round-tripping any
        // skinning matrices owned by the body, face or cloth solvers.
        self.local.clear();
        self.local.extend(palette.iter().map(|m| inverse * *m));
        self.contact
            .solve(&self.strands, &mut self.local, head_local);
        if !fabric.is_empty() {
            self.contact
                .solve_fabric(&self.strands, &mut self.local, inverse, fabric);
        }
        for s in &self.strands {
            palette[s.joint] = chest * self.local[s.joint];
        }
    }
}
