//! CPU-only Cubism loader and playback. No archive entry is extracted to disk.
use super::{AvatarFrame, DECODED, MAX_FILE, MIB, texture_budget};
use anyhow::{Context, Result, bail, ensure};
use ayagami::{
    file::{ParsedModel, Version},
    meta,
    physics::{PhysicsEngine, PhysicsOptions},
    pose::{Key, Pose},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    sync::Arc,
};

fn relative(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 1024
            && !name.contains(['\\', ':', '\0'])
            && !name.split('/').any(|s| matches!(s, "" | "." | "..")),
        "Expected relative ZIP path: {name}"
    );
    Ok(())
}

struct Archive<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    paths: Vec<String>,
    remaining: u64,
}
impl<'a> Archive<'a> {
    fn open(data: &'a [u8]) -> Result<Self> {
        ensure!(data.len() <= MAX_FILE, "ZIP exceeds 128 MiB");
        let zip = zip::ZipArchive::new(Cursor::new(data))?;
        ensure!(zip.len() <= 4096, "Too many ZIP entries");
        let mut paths = vec![];
        for name in zip.file_names() {
            relative(name.strip_suffix('/').unwrap_or(name))?;
            if name.ends_with(".model3.json") && !name.starts_with("__MACOSX/") {
                paths.push(name.to_owned());
            }
        }
        ensure!(!paths.is_empty(), "ZIP needs a .model3.json");
        paths.sort();
        Ok(Self {
            zip,
            paths,
            remaining: DECODED,
        })
    }
    fn read(&mut self, base: &str, name: &str) -> Result<Vec<u8>> {
        relative(name)?;
        let file = self
            .zip
            .by_name(&format!("{base}{name}"))
            .with_context(|| format!("Missing file: {name}"))?;
        let limit = self.remaining.min(if name.ends_with(".json") {
            8 * MIB as u64
        } else {
            64 * MIB as u64
        });
        ensure!(
            file.size() <= limit,
            "{name} exceeds unpacked resource budget"
        );
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        ensure!(
            (bytes.len() as u64) <= limit,
            "{name} exceeds unpacked resource budget"
        );
        self.remaining = crate::policy::debit(self.remaining, bytes.len() as u64)
            .context("Model exceeds 256 MiB unpacked")?;
        Ok(bytes)
    }
}

pub fn models(data: &[u8]) -> Result<Vec<String>> {
    Ok(Archive::open(data)?.paths)
}

// Ayagami allocates arrays from counts before reading their data. Check the MOC
// header and count section first, including the alignment padding before Canvas.
fn parse_moc(bytes: &[u8]) -> Result<ParsedModel> {
    let word = |i| -> Result<u32> {
        Ok(u32::from_le_bytes(
            bytes
                .get(i..i + 4)
                .context("Truncated MOC3 header")?
                .try_into()?,
        ))
    };
    ensure!(bytes.starts_with(b"MOC3"), "Invalid MOC3 header");
    let version = word(4)?;
    ensure!(
        Version::from_repr(version as usize).is_some(),
        "Unsupported MOC3 version {version}"
    );
    let counts = word(64)? as usize;
    let canvas = word(68)? as usize;
    ensure!(
        counts >= 72
            && (4..=1024).contains(&canvas.saturating_sub(counts))
            && canvas <= bytes.len(),
        "Invalid MOC3 counts"
    );
    let mut items = 0u64;
    for o in (counts..canvas).step_by(4) {
        items += u64::from(word(o)?);
    }
    ensure!(
        items <= (bytes.len() as u64).min(16 * MIB as u64),
        "MOC3 object budget exceeded"
    );
    for offset in [0, 12, 16] {
        let v = f32::from_bits(word(canvas + offset)?);
        ensure!(v.is_finite() && v > 0., "Invalid MOC3 canvas");
    }
    Ok(ParsedModel::load(&mut Cursor::new(bytes))?)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Extras {
    #[serde(default)]
    expressions: Vec<File>,
    #[serde(default)]
    motions: BTreeMap<String, Vec<File>>,
    pose: Option<String>,
    user_data: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    file: String,
    name: Option<String>,
    sound: Option<String>,
    fade_in_time: Option<f32>,
    fade_out_time: Option<f32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Expression {
    parameters: Vec<Parameter>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Parameter {
    id: String,
    value: f32,
    #[serde(default)]
    blend: Blend,
}
#[derive(Deserialize, Default)]
enum Blend {
    #[default]
    Add,
    Multiply,
    Overwrite,
}

struct Motion {
    duration: f32,
    repeat: bool,
    curves: Vec<Curve>,
    fade_in: f32,
    fade_out: f32,
}
struct Curve {
    key: Key<'static>,
    start: [f32; 2],
    segments: Vec<Segment>,
}
struct Segment {
    end: [f32; 2],
    kind: Interpolation,
}
enum Interpolation {
    Linear,
    Hold,
    Inverse,
    Bezier([f32; 2], [f32; 2]),
}

impl Curve {
    fn parse(key: Key<'static>, data: &[f32]) -> Result<Self> {
        ensure!(
            data.len() >= 2 && data.iter().all(|v| v.is_finite() && v.abs() <= 1e7),
            "Invalid motion curve"
        );
        let start = [data[0], data[1]];
        let mut segments = vec![];
        let mut time = start[0];
        let mut rest = &data[2..];
        while !rest.is_empty() {
            let (kind, end, next) = match rest {
                [0., x, y, tail @ ..] => (Interpolation::Linear, [*x, *y], tail),
                [1., a, b, c, d, x, y, tail @ ..] => {
                    (Interpolation::Bezier([*a, *b], [*c, *d]), [*x, *y], tail)
                }
                [2., x, y, tail @ ..] => (Interpolation::Hold, [*x, *y], tail),
                [3., x, y, tail @ ..] => (Interpolation::Inverse, [*x, *y], tail),
                _ => bail!("Invalid Cubism motion segment"),
            };
            ensure!(end[0] >= time, "Motion times must be ordered");
            time = end[0];
            segments.push(Segment { kind, end });
            rest = next;
        }
        Ok(Self {
            key,
            start,
            segments,
        })
    }
    fn sample(&self, t: f32) -> f32 {
        if t < self.start[0] {
            return self.start[1];
        }
        let index = self.segments.partition_point(|s| s.end[0] <= t);
        let from = if index == 0 {
            self.start
        } else {
            self.segments[index - 1].end
        };
        let Some(s) = self.segments.get(index) else {
            return from[1];
        };
        let to = s.end;
        match s.kind {
            Interpolation::Linear => {
                from[1] + (to[1] - from[1]) * (t - from[0]) / (to[0] - from[0])
            }
            Interpolation::Hold => from[1],
            Interpolation::Inverse => to[1],
            Interpolation::Bezier(a, b) => {
                let bez = |i: usize, u: f32| {
                    let v = 1. - u;
                    v * v * v * from[i]
                        + 3. * v * v * u * a[i]
                        + 3. * v * u * u * b[i]
                        + u * u * u * to[i]
                };
                let (mut l, mut r) = (0., 1.);
                for _ in 0..16 {
                    let mid = (l + r) * 0.5;
                    if bez(0, mid) < t { l = mid } else { r = mid }
                }
                bez(1, (l + r) * 0.5)
            }
        }
    }
}
impl Motion {
    fn parse(bytes: &[u8], file: &File, warnings: &mut Vec<String>) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Document {
            version: u32,
            meta: Meta,
            curves: Vec<Track>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Meta {
            duration: f32,
            #[serde(rename = "Loop", default)]
            repeat: bool,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Track {
            target: String,
            id: String,
            segments: Vec<f32>,
        }
        let doc: Document = serde_json::from_slice(bytes)?;
        ensure!(
            doc.version == 3,
            "Unsupported motion version {}",
            doc.version
        );
        let duration = doc.meta.duration;
        ensure!(
            (0.001..=3600.).contains(&duration) && doc.curves.len() <= 4096,
            "Motion exceeds playback limits"
        );
        let mut curves = Vec::new();
        for track in doc.curves {
            let key = match track.target.as_str() {
                "Parameter" => Key::from_param(track.id),
                "PartOpacity" => Key::from_part(track.id),
                _ => {
                    warnings.push("Model-level motion curves are not applied".into());
                    continue;
                }
            };
            curves.push(Curve::parse(key, &track.segments)?);
        }
        Ok(Self {
            duration,
            repeat: doc.meta.repeat,
            curves,
            fade_in: file.fade_in_time.unwrap_or(0.),
            fade_out: file.fade_out_time.unwrap_or(0.),
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    channels: BTreeMap<String, String>,
    values: BTreeMap<String, f32>,
    expression: String,
    physics: bool,
    speed: f32,
    boost: f32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            channels: BTreeMap::new(),
            values: BTreeMap::new(),
            expression: String::new(),
            physics: true,
            speed: 1.,
            boost: 0.2,
        }
    }
}

pub struct Bundle {
    pub model: Arc<ParsedModel>,
    pub textures: Vec<Vec<u8>>,
    pub playback: Playback,
}
pub struct Playback {
    pub pose: Pose,
    neutral: Pose,
    source: Option<meta::Physics3>,
    physics: Option<PhysicsEngine>,
    expressions: BTreeMap<String, Expression>,
    motions: BTreeMap<String, Motion>,
    playing: Option<(String, f32)>,
    profile: Profile,
    parameters: Vec<Value>,
    warnings: Vec<String>,
    path: String,
}
impl Bundle {
    pub fn load(bytes: &[u8], selected: &str, max_dim: u32) -> Result<Self> {
        let mut archive = Archive::open(bytes)?;
        let path = if selected.is_empty() {
            archive.paths[0].clone()
        } else {
            ensure!(
                archive.paths.iter().any(|p| p == selected),
                "Unknown Cubism manifest"
            );
            selected.to_owned()
        };
        let base = path
            .rsplit_once('/')
            .map_or("", |(dir, _)| &path[..dir.len() + 1]);
        let doc: Value = serde_json::from_slice(&archive.read("", &path)?)?;
        ensure!(
            doc["Version"] == 3,
            "Unsupported model3.json version {}",
            doc["Version"]
        );
        let extra: Extras = serde_json::from_value(doc["FileReferences"].clone())?;
        let refs = serde_json::from_value::<meta::Model3>(doc)?.file_references;
        let mut warnings = Vec::new();
        for file in [&extra.pose, &extra.user_data].into_iter().flatten() {
            relative(file)?;
        }
        if extra.pose.is_some() {
            warnings.push("Automatic part pose groups are not applied".into());
        }
        ensure!(
            (1..=32).contains(&refs.textures.len()),
            "Expected 1-32 Cubism textures"
        );
        let mut read = |name: &str| archive.read(base, name);
        let model = Arc::new(parse_moc(&read(&refs.moc)?)?);
        let mut remaining = DECODED;
        let mut textures = vec![];
        for name in refs.textures {
            let bytes = read(&name)?;
            texture_budget(&bytes, &mut remaining, max_dim)?;
            textures.push(bytes);
        }
        let source = if let Some(file) = refs.physics {
            let cfg: meta::Physics3 = serde_json::from_slice(&read(&file)?)
                .context("Unsupported physics3.json (Ayagami supports X and Angle inputs)")?;
            ensure!(
                cfg.version == 3,
                "Unsupported physics version {}",
                cfg.version
            );
            ensure!(
                cfg.physics_settings.len() <= 512
                    && cfg.meta.fps.is_none_or(|v| (1.0..=240.).contains(&v)),
                "Invalid physics settings or FPS"
            );
            for s in &cfg.physics_settings {
                ensure!(
                    s.vertices.len() <= 256
                        && s.vertices
                            .iter()
                            .skip(1)
                            .all(|v| (0.001..=10.).contains(&v.delay)
                                && v.radius > 0.
                                && v.radius.is_finite())
                        && s.output
                            .iter()
                            .all(|o| (1..s.vertices.len()).contains(&(o.vertex_index as usize))),
                    "Invalid pendulum: {}",
                    s.id
                );
            }
            Some(cfg)
        } else {
            None
        };
        let mut labels = BTreeMap::new();
        if let Some(file) = refs.display_info {
            let display: Value = serde_json::from_slice(&read(&file)?)?;
            for param in display["Parameters"].as_array().into_iter().flatten() {
                if let (Some(id), Some(name)) = (param["Id"].as_str(), param["Name"].as_str()) {
                    labels.insert(id.to_owned(), name.to_owned());
                }
            }
        }
        let mut expressions = BTreeMap::new();
        let mut motions = BTreeMap::new();
        ensure!(
            extra.expressions.len() <= 256
                && extra.motions.values().map(Vec::len).sum::<usize>() <= 256,
            "Too many Cubism presets"
        );
        for f in extra.expressions {
            let expression: Expression = serde_json::from_slice(&read(&f.file)?)?;
            ensure!(
                expression.parameters.iter().all(|p| p.value.is_finite()),
                "Invalid expression value"
            );
            expressions.insert(f.name.unwrap_or(f.file), expression);
        }
        for (group, files) in extra.motions {
            for (i, f) in files.iter().enumerate() {
                if let Some(sound) = &f.sound {
                    relative(sound)?;
                    warnings.push("Motion audio is not played".into());
                }
                motions.insert(
                    format!("{group} {}", i + 1),
                    Motion::parse(&read(&f.file)?, f, &mut warnings)?,
                );
            }
        }
        let pose = Pose::new(&*model);
        let mut parameters = vec![];
        let mut profile = Profile::default();
        for desc in pose.map().descriptors() {
            let Key::Param(id) = &desc.key else { continue };
            let id = id.as_ref();
            ensure!(
                desc.min.is_finite()
                    && desc.max.is_finite()
                    && (desc.min..=desc.max).contains(&desc.default),
                "Invalid parameter bounds: {id}"
            );
            if AvatarFrame::default().control(id).is_some() {
                profile.channels.insert(id.to_owned(), id.to_owned());
            }
            parameters.push(json!({"id":id,"name":labels.get(id),"min":desc.min,"max":desc.max,"default":desc.default}));
        }
        warnings.sort();
        warnings.dedup();
        let mut playback = Playback {
            neutral: pose.clone(),
            pose,
            source,
            physics: None,
            expressions,
            motions,
            playing: None,
            profile,
            parameters,
            warnings,
            path,
        };
        playback.reset();
        Ok(Self {
            model,
            textures,
            playback,
        })
    }
}
impl Playback {
    pub fn info(&self) -> Value {
        json!({"kind":"cubism","name":self.path,"parameters":self.parameters,"expressions":self.expressions.keys().collect::<Vec<_>>(),"motions":self.motions.keys().collect::<Vec<_>>(),"hasPhysics":self.source.is_some(),"warnings":self.warnings,"profile":self.profile})
    }
    pub fn configure(&mut self, json: &str) -> Result<()> {
        let profile: Profile = serde_json::from_str(json)?;
        ensure!(
            (0.1..=3.).contains(&profile.speed) && (0.0..=1.).contains(&profile.boost),
            "Invalid physics settings"
        );
        ensure!(
            profile.expression.is_empty() || self.expressions.contains_key(&profile.expression),
            "Unknown expression"
        );
        for (param, channel) in &profile.channels {
            ensure!(
                self.pose.map().has_key(&Key::param(param))
                    && AvatarFrame::default().control(channel).is_some(),
                "Invalid Cubism mapping: {param} / {channel}"
            );
        }
        for (param, value) in &profile.values {
            let (_, d) = self
                .pose
                .map()
                .get(&Key::param(param))
                .context("Unknown parameter")?;
            ensure!(
                (d.min..=d.max).contains(value),
                "Value out of range: {param}"
            );
        }
        let reset = (profile.physics, profile.boost, profile.speed)
            != (self.profile.physics, self.profile.boost, self.profile.speed);
        self.profile = profile;
        if reset {
            self.reset();
        }
        Ok(())
    }
    pub fn reset(&mut self) {
        self.playing = None;
        self.pose.clone_from(&self.neutral);
        self.physics = self
            .source
            .as_ref()
            .filter(|_| self.profile.physics)
            .map(|s| {
                let mut opts = PhysicsOptions::compatible(None);
                opts.rotation_boost = self.profile.boost;
                PhysicsEngine::new(s.clone(), opts)
            });
    }
    pub fn play(&mut self, name: &str) -> Result<()> {
        ensure!(
            name.is_empty() || self.motions.contains_key(name),
            "Unknown motion"
        );
        self.playing = (!name.is_empty()).then(|| (name.to_owned(), 0.));
        Ok(())
    }
    pub fn update(&mut self, f: &AvatarFrame, dt: f32) {
        self.pose.clone_from(&self.neutral);
        for (id, control) in &self.profile.channels {
            let key = Key::param(id);
            if let (Some(v), Some((_, d))) = (f.control(control), self.pose.map().get(&key)) {
                let value = d.default
                    + v * if v < 0. {
                        d.default - d.min
                    } else {
                        d.max - d.default
                    };
                self.pose.set(&key, value.clamp(d.min, d.max));
            }
        }
        if let Some((name, t)) = &mut self.playing {
            let m = &self.motions[name];
            let fade = |x: f32, d: f32| if d > 0. { (x / d).clamp(0., 1.) } else { 1. };
            let weight = fade(*t, m.fade_in)
                * if m.repeat {
                    1.
                } else {
                    fade(m.duration - *t, m.fade_out)
                };
            for curve in &m.curves {
                let key = &curve.key;
                if let Some((_, d)) = self.pose.map().get(key) {
                    let v = self.pose.get_flattened(key).unwrap_or(d.default);
                    self.pose.set(
                        key,
                        (v + (curve.sample(*t) - v) * weight).clamp(d.min, d.max),
                    );
                }
            }
            *t += dt;
            if m.repeat {
                *t %= m.duration;
            } else if *t > m.duration {
                self.playing = None;
            }
        }
        if let Some(expr) = self.expressions.get(&self.profile.expression) {
            for p in &expr.parameters {
                let key = Key::param(&p.id);
                if let Some((_, d)) = self.pose.map().get(&key) {
                    let v = self.pose.get_flattened(&key).unwrap_or(d.default);
                    let result = match p.blend {
                        Blend::Add => v + p.value,
                        Blend::Multiply => v * p.value,
                        Blend::Overwrite => p.value,
                    };
                    self.pose.set(&key, result.clamp(d.min, d.max));
                }
            }
        }
        for (id, v) in &self.profile.values {
            self.pose.set(&Key::param(id), *v);
        }
        if let Some(p) = &mut self.physics {
            p.update(&mut self.pose, dt * self.profile.speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cubic_motion_timing_steps_and_bounds() {
        let c = Curve::parse(
            Key::param("x"),
            &[0., 0., 1., 0., 0., 1., 1., 1., 1., 2., 2., 3., 3., 3., 7.],
        )
        .unwrap();
        assert!((c.sample(0.5) - 0.5).abs() < 0.001);
        assert_eq!(c.sample(1.5), 1.);
        assert_eq!(c.sample(2.5), 7.);
        assert!(Curve::parse(Key::param("x"), &[0., 0., 1., 4.]).is_err());
        assert!(Curve::parse(Key::param("x"), &[0., 0., 0., -1., 0.]).is_err());
    }
}
