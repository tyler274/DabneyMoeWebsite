//! Sweep-and-prune on swept bounds, then separating planes through the
//! closest features of the last accepted triangles. This is not exact CCD.
use super::{Capsule, Face, Vec3};

const MARGIN: f32 = 0.002;
const MAX_PAIRS: usize = 4096;

#[derive(Clone, Copy, Default)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
    index: usize,
}

impl Bounds {
    fn swept<const N: usize>(a: [Vec3; N], b: [Vec3; N], r: f32, index: usize) -> Self {
        let mut lo = a[0];
        let mut hi = lo;
        for p in a.into_iter().chain(b) {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Self {
            lo: lo - Vec3::splat(r),
            hi: hi + Vec3::splat(r),
            index,
        }
    }

    fn overlaps(self, other: Self) -> bool {
        self.lo.cmple(other.hi).all() && other.lo.cmple(self.hi).all()
    }
}

pub(super) fn closest_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let (d1, d2) = (ab.dot(p - a), ac.dot(p - a));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let (d3, d4) = (ab.dot(p - b), ac.dot(p - b));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let (d5, d6) = (ab.dot(p - c), ac.dot(p - c));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    a + (ab * vb + ac * vc) / (va + vb + vc)
}

// Signed vector from the second finite edge to the first. Parallel and point
// edges are valid: the arm capsule may shorten during pose interpolation.
fn edge_delta(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Vec3 {
    let u = b - a;
    let v = d - c;
    let w = a - c;
    let uu = u.length_squared().max(1e-15);
    let vv = v.length_squared().max(1e-15);
    let uv = u.dot(v);
    let uw = u.dot(w);
    let vw = v.dot(w);
    let det = uu * vv - uv * uv;
    let mut s = if det > 1e-7 * uu * vv {
        ((uv * vw - vv * uw) / det).clamp(0., 1.)
    } else {
        0.
    };
    let t = ((uv * s + vw) / vv).clamp(0., 1.);
    s = ((uv * t - uw) / uu).clamp(0., 1.);
    w + u * s - v * t
}

pub(super) fn separation<const N: usize>(a: [Vec3; 3], b: [Vec3; N]) -> Vec3 {
    let mut best = Vec3::splat(f32::INFINITY);
    let mut consider = |v: Vec3| {
        if v.length_squared() < best.length_squared() {
            best = v;
        }
    };
    for p in b {
        consider(closest_triangle(p, a) - p);
    }
    if N == 3 {
        for p in a {
            consider(p - closest_triangle(p, [b[0], b[1], b[2]]));
        }
    }
    for i in 0..3 {
        for j in 0..if N == 3 { 3 } else { 1 } {
            consider(edge_delta(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % N]));
        }
    }
    best
}

#[derive(Clone, Copy)]
struct Plane {
    a: [usize; 3],
    b: Option<[usize; 3]>,
    normal: Vec3,
    gap: f32,
}

fn low(p: &[Vec3], ids: [usize; 3], n: Vec3) -> f32 {
    let [x, y, z] = ids.map(|i| p[i].dot(n));
    x.min(y).min(z)
}

impl Plane {
    fn depth(self, positions: &[Vec3]) -> f32 {
        self.gap
            - low(positions, self.a, self.normal)
            - self.b.map_or(0., |b| low(positions, b, -self.normal))
    }

    fn project(self, p: &mut [Vec3], free: &[bool], touched: &mut [Vec3]) {
        let n = self.normal;
        let bottom = low(p, self.a, n);
        let top = self.b.map_or(0., |b| -low(p, b, -n));
        let depth = self.gap + top - bottom;
        if depth <= 0. {
            return;
        }
        // Limit only relative normal approach. A pinned point may not move,
        // so the opposite side must take the remaining correction.
        let mut split = if self.b.is_some() { 0.5 } else { 1. };
        if self
            .a
            .iter()
            .any(|&i| !free[i] && p[i].dot(n) < bottom + depth * split)
        {
            split = 0.;
        }
        if self.b.is_some_and(|b| {
            b.iter()
                .any(|&i| !free[i] && p[i].dot(n) > top - depth * (1. - split))
        }) {
            split = 1.;
        }
        let mut push = |ids: [usize; 3], dir: Vec3, limit: f32| {
            for i in ids {
                let deficit = limit - p[i].dot(dir);
                if free[i] && deficit > 0. {
                    p[i] += dir * deficit;
                    touched[i] += dir * deficit;
                }
            }
        };
        push(self.a, n, bottom + depth * split);
        if let Some(b) = self.b {
            push(b, -n, -top + depth * (1. - split));
        }
    }
}

#[derive(Default)]
pub(super) struct Contacts {
    bounds: Vec<Bounds>,
    planes: Vec<Plane>,
    touched: Vec<Vec3>,
}

impl Contacts {
    fn insert(&mut self, plane: Plane) -> Result<(), ()> {
        if self.planes.len() >= MAX_PAIRS || !plane.normal.is_finite() {
            return Err(());
        }
        self.planes.push(plane);
        Ok(())
    }

    fn candidates(
        &mut self,
        faces: &[Face],
        old: &[Vec3],
        p: &[Vec3],
        body: &[Capsule],
    ) -> Result<(), ()> {
        self.bounds.clear();
        self.planes.clear();
        for (i, f) in faces.iter().enumerate() {
            self.bounds.push(Bounds::swept(
                f.ids.map(|j| old[j]),
                f.ids.map(|j| p[j]),
                f.radius + MARGIN,
                i,
            ));
        }
        self.bounds
            .sort_unstable_by(|a, b| a.lo.y.total_cmp(&b.lo.y).then(a.index.cmp(&b.index)));
        for (index, cap) in body.iter().enumerate() {
            let bounds = Bounds::swept(cap.old, cap.now, cap.radius + MARGIN, index);
            for i in 0..self.bounds.len() {
                let bound = self.bounds[i];
                if !bound.overlaps(bounds) {
                    continue;
                }
                let f = faces[bound.index];
                if f.seams & cap.seam != 0 {
                    continue;
                }
                let a = f.ids.map(|j| old[j]);
                let delta = separation(a, cap.old);
                let n = delta.try_normalize().ok_or(())?;
                let gap = cap.radius + f.radius + cap.now[0].dot(n).max(cap.now[1].dot(n));
                self.insert(Plane {
                    a: f.ids,
                    b: None,
                    normal: n,
                    gap,
                })?;
            }
        }
        for i in 0..self.bounds.len() {
            let x = self.bounds[i];
            let a = faces[x.index];
            for j in i + 1..self.bounds.len() {
                let y = self.bounds[j];
                if y.lo.y > x.hi.y {
                    break;
                }
                if !x.overlaps(y) {
                    continue;
                }
                let b = faces[y.index];
                if a.ids.iter().any(|i| b.ids.contains(i)) {
                    continue;
                }
                let delta = separation(a.ids.map(|i| old[i]), b.ids.map(|i| old[i]));
                let normal = delta.try_normalize().ok_or(())?;
                self.insert(Plane {
                    a: a.ids,
                    b: Some(b.ids),
                    normal,
                    gap: a.radius + b.radius,
                })?;
            }
        }
        Ok(())
    }

    pub(super) fn solve(
        &mut self,
        faces: &[Face],
        free: &[bool],
        old: &[Vec3],
        p: &mut [Vec3],
        body: &[Capsule],
    ) -> Result<&[Vec3], ()> {
        self.touched.resize(p.len(), Vec3::ZERO);
        self.touched.fill(Vec3::ZERO);
        for _ in 0..5 {
            // Regenerate even on the validation pass. A projection can push
            // another face beyond the previous search margin.
            self.candidates(faces, old, p, body)?;
            if self.planes.iter().all(|plane| plane.depth(p) < 0.00005) {
                return Ok(&self.touched);
            }
            for _ in 0..4 {
                for plane in &self.planes {
                    plane.project(p, free, &mut self.touched);
                }
            }
        }
        Err(())
    }
}
