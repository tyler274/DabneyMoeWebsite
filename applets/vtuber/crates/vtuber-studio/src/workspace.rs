//! Portable studio project. Media bytes, device handles, camera samples and
//! recording permissions are deliberately absent from this representation.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod audio;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
mod composition;
#[cfg(target_arch = "wasm32")]
mod view;

const MAX_JSON: usize = 512 * 1024;
const MAX_SCENES: usize = 12;
const MAX_LAYERS: usize = 16;
const MAX_IMAGE: usize = 16 * 1024 * 1024;
const MAX_MODEL: usize = 128 * 1024 * 1024;
const POSES: [(&str, &str); 11] = [
    ("turn", "Head turn"),
    ("gaze", "Look right"),
    ("wink", "Left wink"),
    ("winkRight", "Right wink"),
    ("blink", "Blink"),
    ("brow", "Raise brows"),
    ("smile", "Smile"),
    ("open", "Open mouth"),
    ("torso", "Torso turn"),
    ("armL", "Left arm lift"),
    ("armR", "Right arm lift"),
];

fn preview(pose: &str) -> Option<Value> {
    Some(match pose {
        "turn" => json!({"yaw":25}),
        "gaze" => json!({"gazeX":1}),
        "wink" => json!({"blinkL":1}),
        "winkRight" => json!({"blinkR":1}),
        "blink" => json!({"blinkL":1,"blinkR":1}),
        "brow" => json!({"browL":1,"browR":1}),
        "smile" => json!({"smile":1}),
        "open" => json!({"open":1}),
        "torso" => json!({"bodyVisible":1,"bodyYaw":32,"bodyRoll":10}),
        "armL" | "armR" => {
            let sign = if pose == "armL" { 1 } else { -1 };
            json!({"bodyVisible":1,(pose):{"upper":[0,0,75*sign],"lower":[0,0,45*sign],"hand":[0,0,-10*sign]}})
        }
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Background {
    Studio,
    Solid,
    Chroma,
    Transparent,
    Image,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Transition {
    Fade,
    Cut,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    name: String,
    asset: String,
    x: f64,
    y: f64,
    scale: f64,
    rotation: f64,
    opacity: f64,
    behind: bool,
    visible: bool,
}
impl Layer {
    fn new(number: usize, asset: String) -> Self {
        Self {
            name: format!("Layer {number}"),
            asset,
            x: 0.,
            y: 0.,
            scale: 0.3,
            rotation: 0.,
            opacity: 1.,
            behind: false,
            visible: true,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    name: String,
    background: Background,
    color: String,
    image: Option<String>,
    x: f64,
    y: f64,
    zoom: f64,
    props: Vec<Layer>,
}
impl Scene {
    fn new(name: &str, background: Background) -> Self {
        Self {
            name: name.into(),
            background,
            color: "#303451".into(),
            image: None,
            x: 0.,
            y: 0.,
            zoom: 1.,
            props: Vec::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Avatar {
    id: String,
    kind: String,
    asset: Option<String>,
    state: Value,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    current: usize,
    transition: Transition,
    smoothing: f64,
    scenes: Vec<Scene>,
    avatar: Avatar,
    hotkeys: BTreeMap<String, char>,
}
impl Default for Project {
    fn default() -> Self {
        let mut close = Scene::new("Close-up", Background::Solid);
        close.zoom = 1.65;
        Self {
            version: 1,
            current: 0,
            transition: Transition::Fade,
            smoothing: 0.,
            scenes: vec![
                Scene::new("Moonrise", Background::Studio),
                close,
                Scene::new("Green screen", Background::Chroma),
            ],
            avatar: Avatar {
                id: "aha".into(),
                kind: "aha".into(),
                asset: None,
                state: Value::Null,
            },
            hotkeys: [
                ("smile", 's'),
                ("wink", 'w'),
                ("winkRight", 'e'),
                ("blink", 'b'),
                ("turn", 't'),
                ("gaze", 'g'),
                ("open", 'o'),
                ("brow", 'r'),
            ]
            .into_iter()
            .map(|(name, key)| (name.into(), key))
            .collect(),
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn project_assets(bytes: &[u8]) -> Result<BTreeSet<String>> {
    Ok(Project::parse(bytes)?.assets())
}

fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "webp")
}
fn asset_ref(key: &str, image: bool) -> bool {
    let Some((digest, ext)) = key.strip_prefix("assets/").and_then(|s| s.split_once('.')) else {
        return false;
    };
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && if image {
            is_image(ext)
        } else {
            matches!(ext, "glb" | "vrm" | "zip")
        }
}
fn hash_file(data: &[u8], ext: &str) -> Result<String> {
    ensure!(
        !data.is_empty() && data.len() <= if is_image(ext) { MAX_IMAGE } else { MAX_MODEL },
        "Invalid asset size"
    );
    let key = format!("assets/{:x}.{ext}", Sha256::digest(data));
    ensure!(asset_ref(&key, is_image(ext)), "Unsupported asset type");
    Ok(key)
}
fn text(value: &str, limit: usize) -> bool {
    !value.is_empty() && value.chars().count() <= limit && !value.chars().any(char::is_control)
}
fn model_settings(value: &Value, depth: usize) -> bool {
    if depth > 12 {
        return false;
    }
    match value {
        Value::Object(map) => map.iter().all(|(key, value)| {
            let lower = key.to_ascii_lowercase();
            text(key, 128)
                && ![
                    "device",
                    "token",
                    "secret",
                    "credential",
                    "password",
                    "recording",
                    "microphone",
                    "tracking",
                    "cameraid",
                    "__proto__",
                    "constructor",
                    "prototype",
                ]
                .iter()
                .any(|blocked| lower.contains(blocked))
                && model_settings(value, depth + 1)
        }),
        Value::Array(values) => values.iter().all(|v| model_settings(v, depth + 1)),
        Value::String(s) if s.starts_with("assets/") => asset_ref(s, false),
        Value::String(s) => {
            (s.is_empty() || text(s, 512))
                && !s.starts_with('/')
                && !s.contains(['\\', ':'])
                && !s.split('/').any(|part| part == "..")
        }
        _ => true,
    }
}
impl Project {
    fn scene(&self) -> &Scene {
        &self.scenes[self.current]
    }
    fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scenes[self.current]
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX_JSON, "Project exceeds 512 KiB");
        let project: Self = serde_json::from_slice(bytes)?;
        project.validate()?;
        Ok(project)
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && self.current < self.scenes.len()
                && self.scenes.len() <= MAX_SCENES,
            "Invalid project version or scenes"
        );
        ensure!((0.0..=250.).contains(&self.smoothing), "Invalid smoothing");
        let avatar = &self.avatar;
        ensure!(
            [(&avatar.id, 128), (&avatar.kind, 32)]
                .into_iter()
                .all(|(field, max)| text(field, max)
                    && field
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))),
            "Invalid avatar identifier"
        );
        ensure!(
            avatar.asset.as_deref().is_none_or(|a| asset_ref(a, false))
                && (avatar.id != "live"
                    || avatar.asset.as_ref().is_some_and(|a| a.ends_with(".zip")))
                && model_settings(&avatar.state, 0),
            "Invalid avatar settings"
        );
        let mut keys = BTreeSet::new();
        for (pose, key) in &self.hotkeys {
            ensure!(
                POSES.iter().any(|(id, _)| id == pose)
                    && key.is_ascii_lowercase()
                    && keys.insert(*key),
                "Invalid shortcut"
            );
        }
        for scene in &self.scenes {
            ensure!(
                text(&scene.name, 40) && scene.props.len() <= MAX_LAYERS,
                "Invalid scene"
            );
            ensure!(
                scene.color.len() == 7
                    && scene.color.starts_with('#')
                    && scene.color.as_bytes()[1..]
                        .iter()
                        .all(u8::is_ascii_hexdigit)
                    && scene.image.as_deref().is_none_or(|a| asset_ref(a, true)),
                "Invalid background"
            );
            ensure!(
                (0.35..=2.25).contains(&scene.zoom)
                    && scene.x.abs() <= 100.
                    && scene.y.abs() <= 100.,
                "Invalid framing"
            );
            for layer in &scene.props {
                ensure!(
                    text(&layer.name, 50)
                        && asset_ref(&layer.asset, true)
                        && layer.x.abs() <= 100.
                        && layer.y.abs() <= 100.
                        && (0.05..=2.).contains(&layer.scale)
                        && layer.rotation.abs() <= 180.
                        && (0.0..=1.).contains(&layer.opacity),
                    "Invalid image layer"
                );
            }
        }
        Ok(())
    }
    fn assets(&self) -> BTreeSet<String> {
        self.scenes
            .iter()
            .flat_map(|s| s.image.iter().chain(s.props.iter().map(|p| &p.asset)))
            .chain(self.avatar.asset.iter())
            .cloned()
            .collect()
    }
}

#[derive(Default)]
struct Desk {
    project: Project,
    history: VecDeque<Project>,
    layer: usize,
    drag: Option<&'static str>,
}
impl Desk {
    fn checkpoint(&mut self) {
        if self.history.len() == 30 {
            self.history.pop_front();
        }
        self.history.push_back(self.project.clone());
    }
    fn edit(&mut self, change: impl FnOnce(&mut Project, &mut usize)) {
        self.drag = None;
        self.checkpoint();
        change(&mut self.project, &mut self.layer);
        self.layer = self
            .layer
            .min(self.project.scene().props.len().saturating_sub(1));
    }
    fn undo(&mut self) {
        if let Some(mut previous) = self.history.pop_back() {
            previous.avatar = self.project.avatar.clone();
            self.project = previous;
            self.layer = 0;
            self.drag = None;
        }
    }
    fn switch(&mut self, index: usize) {
        if index < self.project.scenes.len() {
            self.project.current = index;
            self.layer = 0;
            self.drag = None;
        }
    }
    fn shortcut(&mut self, pose: &str, key: Option<char>) -> Result<()> {
        if let Some(key) = key {
            ensure!(
                key.is_ascii_lowercase()
                    && !self
                        .project
                        .hotkeys
                        .iter()
                        .any(|(name, k)| name != pose && *k == key),
                "Choose a unique letter"
            );
        }
        self.edit(|p, _| {
            p.hotkeys.remove(pose);
            if let Some(key) = key {
                p.hotkeys.insert(pose.into(), key);
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
