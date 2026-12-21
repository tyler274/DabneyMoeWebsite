//! Aha's front locks slide over the coat and the cascade stays behind it.
//! In that chest-local layering, the depth difference of two triangles is
//! affine over their projected overlap. Its minimum is at a corner of the
//! overlap, including edge crossings where neither mesh has a vertex.
use super::{Contact, Sample, Strand};
use glam::{Mat4, Vec3};

const CLEARANCE: f32 = 0.0006;
const COLUMNS: usize = 32;
const ROWS: usize = 64;
const CELL: f32 = 0.025;

#[derive(Default)]
pub(super) struct Locks {
    pub(super) samples: Vec<Sample>,
    pub(super) guides: Vec<usize>,
    pub(super) faces: Vec<[usize; 3]>,
}

#[derive(Clone, Copy)]
struct Bounds {
    low: Vec3,
    high: Vec3,
}

impl Bounds {
    fn new([a, b, c]: [Vec3; 3]) -> Self {
        Self {
            low: a.min(b).min(c),
            high: a.max(b).max(c),
        }
    }

    // Clamp both ends: hair swinging outside the normal work area still
    // tests every overlapping pair in the corresponding boundary cell.
    fn cells(self) -> impl Iterator<Item = usize> {
        let x = |p: Vec3| ((p.x / CELL + COLUMNS as f32 * 0.5) as usize).min(COLUMNS - 1);
        let y = |p: Vec3| ((p.y / CELL) as usize).min(ROWS - 1);
        let columns = x(self.low)..=x(self.high);
        (y(self.low)..=y(self.high))
            .flat_map(move |row| columns.clone().map(move |col| row * COLUMNS + col))
    }
}

struct Patch {
    points: [Vec3; 3],
    bounds: Bounds,
    visited: usize,
}

#[derive(Default)]
pub(super) struct Fabric {
    bins: Vec<Vec<usize>>,
    patches: Vec<Patch>,
    posed: Vec<Vec3>,
}

impl Fabric {
    fn prepare(&mut self, inverse: Mat4, fabric: &[[Vec3; 3]]) {
        self.bins.resize_with(COLUMNS * ROWS, Vec::new);
        for bin in &mut self.bins {
            bin.clear();
        }
        self.patches.clear();
        for tri in fabric {
            let points = tri.map(|p| inverse.transform_point3(p));
            let [a, b, c] = points;
            if !points.iter().all(|p| p.is_finite())
                || (b - a).cross(c - a).length_squared() < 1e-20
            {
                continue;
            }
            let bounds = Bounds::new(points);
            for cell in bounds.cells() {
                self.bins[cell].push(self.patches.len());
            }
            self.patches.push(Patch {
                points,
                bounds,
                visited: 0,
            });
        }
    }

    fn solve(
        &mut self,
        locks: &Locks,
        strands: &[Strand],
        palette: &mut [Mat4],
        corrections: &mut [f32],
        side: f32,
    ) {
        for patch in &mut self.patches {
            patch.visited = 0;
        }
        let mut query = 0;
        for _ in 0..8 {
            self.posed.clear();
            self.posed
                .extend(locks.samples.iter().map(|s| s.skinned(palette)));
            corrections.fill(0.);
            for &face in &locks.faces {
                let points = face.map(|i| self.posed[i]);
                let bounds = Bounds::new(points);
                let mut hit = Hit::default();
                query += 1;
                for cell in bounds.cells() {
                    for &index in &self.bins[cell] {
                        let patch = &mut self.patches[index];
                        if patch.visited == query {
                            continue;
                        }
                        patch.visited = query;
                        let b = patch.bounds;
                        if bounds.low.x > b.high.x
                            || bounds.high.x < b.low.x
                            || bounds.low.y > b.high.y
                            || bounds.high.y < b.low.y
                            || (if side > 0. {
                                bounds.low.z - b.high.z
                            } else {
                                b.low.z - bounds.high.z
                            }) >= hit.gap
                        {
                            continue;
                        }
                        hit.test(points, patch.points, side);
                    }
                }
                if hit.gap < CLEARANCE {
                    hit.constrain(
                        face.map(|i| &locks.samples[i]),
                        strands,
                        palette,
                        corrections,
                        side,
                    );
                }
            }
            if !corrections.iter().any(|d| d.abs() > 1e-5) {
                break;
            }
            // Rotate around the parent-transformed attachment, never translate
            // individual vertices. Refresh every fork in parent-first order.
            for (i, s) in strands.iter().enumerate() {
                let m = palette[s.joint];
                let parent = s.parent.map_or(m, |j| palette[strands[j].joint]);
                let pivot = parent.transform_point3(s.root);
                let mut rotated = Mat4::from_rotation_x(corrections[i].clamp(-0.16, 0.16)) * m;
                rotated.w_axis = (pivot - rotated.transform_vector3(s.root)).extend(1.);
                palette[s.joint] = rotated;
            }
        }
    }
}

struct Hit {
    gap: f32,
    weights: Vec3,
}

impl Default for Hit {
    fn default() -> Self {
        Self {
            gap: CLEARANCE,
            weights: Vec3::ZERO,
        }
    }
}

fn barycentric(p: Vec3, [a, b, c]: [Vec3; 3]) -> Option<Vec3> {
    let (u, v, w) = (b - a, c - a, p - a);
    let det = u.cross(v).z;
    if det.abs() < 1e-12 {
        return None;
    }
    let s = w.cross(v).z / det;
    let t = u.cross(w).z / det;
    let weights = Vec3::new(1. - s - t, s, t);
    (weights.min_element() >= -1e-5).then_some(weights)
}

impl Hit {
    fn test(&mut self, hair: [Vec3; 3], cloth: [Vec3; 3], side: f32) {
        let mut record = |weights: Vec3, depth: f32| {
            let gap = side * (weights.dot(Vec3::from_array(hair.map(|p| p.z))) - depth);
            if gap < self.gap {
                *self = Hit { gap, weights };
            }
        };
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for i in 0..3 {
            if let Some(w) = barycentric(hair[i], cloth) {
                record(axes[i], w.dot(Vec3::from_array(cloth.map(|p| p.z))));
            }
            if let Some(w) = barycentric(cloth[i], hair) {
                record(w, cloth[i].z);
            }
            let next = (i + 1) % 3;
            let u = hair[next] - hair[i];
            for j in 0..3 {
                let v = cloth[(j + 1) % 3] - cloth[j];
                let w = cloth[j] - hair[i];
                let det = u.cross(v).z;
                if det.abs() < 1e-12 {
                    continue;
                }
                let s = w.cross(v).z / det;
                let t = w.cross(u).z / det;
                if (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t) {
                    record(axes[i].lerp(axes[next], s), cloth[j].z + t * v.z);
                }
            }
        }
    }

    // A one-sided normal correction only. No fabric vertex is used as an
    // anchor: moving a flat piece tangentially does not tow a lock with it.
    fn constrain(
        &self,
        samples: [&Sample; 3],
        strands: &[Strand],
        palette: &[Mat4],
        corrections: &mut [f32],
        side: f32,
    ) {
        let mut error = CLEARANCE - self.gap;
        let mut norm = 0.00001;
        let pitch = |i: usize, v| side * palette[strands[i].joint].transform_vector3(v).y;
        // The convex combination of squared derivatives bounds the squared
        // derivative of the blended point, even with shared fork ancestors.
        for (sample, w) in samples.into_iter().zip(self.weights.to_array()) {
            for &(i, lever) in &sample.levers {
                let d = pitch(i, lever);
                norm += w * d * d;
                error -= w * d * corrections[i];
            }
        }
        if error > 0. {
            for (sample, w) in samples.into_iter().zip(self.weights.to_array()) {
                for &(i, lever) in &sample.levers {
                    corrections[i] += 0.85 * error * w * pitch(i, lever) / norm;
                }
            }
        }
    }
}

impl Contact {
    pub(in crate::hair) fn solve_fabric(
        &mut self,
        strands: &[Strand],
        palette: &mut [Mat4],
        inverse: Mat4,
        fabric: &[[Vec3; 3]],
    ) {
        self.fabric.prepare(inverse, fabric);
        self.fabric
            .solve(&self.front, strands, palette, &mut self.corrections, 1.);
        self.fabric
            .solve(&self.rear, strands, palette, &mut self.corrections, -1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_ribbon_crossing_only_edges_is_not_missed() {
        let hair = [
            Vec3::new(-0.02, 0., 0.),
            Vec3::new(0.02, 0., 0.),
            Vec3::new(0., 0.004, 0.),
        ];
        let ribbon = [
            Vec3::new(0.006, -0.02, 0.003),
            Vec3::new(0.010, -0.02, 0.003),
            Vec3::new(0.008, 0.02, 0.003),
        ];
        assert!(hair.iter().all(|&p| barycentric(p, ribbon).is_none()));
        assert!(ribbon.iter().all(|&p| barycentric(p, hair).is_none()));
        let mut hit = Hit::default();
        hit.test(hair, ribbon, 1.);
        assert!((hit.gap + 0.003).abs() < 1e-6);
        assert!((hit.weights.element_sum() - 1.).abs() < 1e-6);
    }
}
