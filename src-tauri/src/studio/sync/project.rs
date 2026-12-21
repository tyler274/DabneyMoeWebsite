//! Mirror the portable v1 workspace contract at the native trust boundary.
//! A pull must be safe before anything is written, not just after loading in WASM.
use super::Result;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MANIFEST: &str = "project.json";
pub(super) const MAX_JSON: usize = 512 * 1024;
pub(super) const MAX_TREE: usize = 256 * 1024 * 1024;
const INVALID: &str = "Invalid or private project data. Use a portable studio v1 project without device, tracking, recording or secret fields.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    current: usize,
    transition: String,
    smoothing: f64,
    scenes: Vec<Scene>,
    avatar: Avatar,
    hotkeys: BTreeMap<String, char>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    name: String,
    background: String,
    color: String,
    image: Option<String>,
    x: f64,
    y: f64,
    zoom: f64,
    props: Vec<Layer>,
}
#[derive(Deserialize)]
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Avatar {
    id: String,
    kind: String,
    asset: Option<String>,
    state: Value,
}

fn text(s: &str, n: usize) -> bool {
    !s.is_empty()
        && s.chars().count() <= n
        && !s.chars().any(char::is_control)
        && ![
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "-----BEGIN ",
            "Bearer ",
        ]
        .iter()
        .any(|marker| s.contains(marker))
        && !s.split_whitespace().any(|word| word.starts_with("sk-"))
}

fn identifier(s: &str, n: usize) -> bool {
    text(s, n)
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}

// Only 3D profile morph maps use `node:target` keys (see studio/model.rs).
// Do not permit colons in arbitrary keys or string values.
fn morph_key(key: &str) -> bool {
    key.split_once(':').is_some_and(|(node, target)| {
        [node, target]
            .iter()
            .all(|s| s.parse::<u32>().is_ok_and(|index| index.to_string() == *s))
    })
}

fn settings(value: &Value, depth: usize, morph_map: bool) -> bool {
    if depth > 12 {
        return false;
    }
    match value {
        Value::Object(map) => map.iter().all(|(key, v)| {
            let lower = key.to_ascii_lowercase().replace(['-', '_'], "");
            text(key, 128)
                && !key.contains(['/', '\\'])
                && (!key.contains(':') || (morph_map && morph_key(key)))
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
                    "proto",
                    "constructor",
                    "apikey",
                    "privatekey",
                    "authorization",
                    "rawframe",
                    "audiostream",
                    "webcam",
                ]
                .iter()
                .any(|blocked| lower.contains(blocked))
                && settings(v, depth + 1, matches!(key.as_str(), "morphs" | "values"))
        }),
        Value::Array(items) => items.iter().all(|v| settings(v, depth + 1, false)),
        Value::String(s) if s.starts_with("assets/") => model(s),
        Value::String(s) => {
            (s.is_empty() || text(s, 512))
                && !s.starts_with('/')
                && !s.contains(['\\', ':'])
                && !s.split('/').any(|part| part == "..")
        }
        _ => true,
    }
}

// Mirror AvatarControls::restore, including profiles awaiting a local relink.
// Model-specific checks (e.g. node existence) still belong to the renderer.
fn avatar_state(state: &Value) -> bool {
    if state.is_null() {
        return true;
    }
    let Some(object) = state.as_object() else {
        return false;
    };
    let Some(id) = state["id"].as_str() else {
        return false;
    };
    let valid_id = |id: &str| {
        matches!(id, "aha" | "live")
            || id
                .strip_prefix("avatar-")
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    if !valid_id(id)
        || !settings(state, 0, false)
        || !object
            .keys()
            .all(|k| matches!(k.as_str(), "id" | "profiles"))
        || state.to_string().len() > 384 * 1024
    {
        return false;
    }
    let Some(profiles) = object.get("profiles") else {
        return true;
    };
    profiles.as_object().is_some_and(|profiles| {
        profiles.len() <= 8
            && profiles.iter().all(|(key, profile)| {
                key != "aha"
                    && valid_id(key)
                    && profile.is_object()
                    && profile_shape(profile, key == "live" || profile.get("channels").is_some())
            })
    })
}

fn profile_shape(profile: &Value, cubism: bool) -> bool {
    profile.as_object().is_some_and(|fields| {
        fields.iter().all(|(field, v)| match field.as_str() {
            "physics" => v.is_boolean(),
            "expression" => v.is_string(),
            "speed" => range(v, 0.1, 3.),
            "boost" if cubism => range(v, 0., 1.),
            "channels" if cubism => v
                .as_object()
                .is_some_and(|m| m.values().all(Value::is_string)),
            "values" if cubism => v.as_object().is_some_and(|m| {
                m.iter()
                    .all(|(k, v)| !k.contains(':') && range(v, f32::MIN, f32::MAX))
            }),
            _ if cubism => false,
            "bones" => v.as_object().is_some_and(|m| m.values().all(index)),
            "morphs" => v
                .as_object()
                .is_some_and(|m| m.iter().all(|(k, v)| morph_key(k) && v.is_string())),
            "values" => v
                .as_object()
                .is_some_and(|m| m.iter().all(|(k, v)| morph_key(k) && range(v, 0., 1.))),
            "rest" => v.as_object().is_some_and(|m| {
                m.iter()
                    .all(|(k, v)| k.parse::<u32>().is_ok() && vector(v, 360.))
            }),
            "orientation" => vector(v, 360.),
            "axes" => {
                vector(v, 1.)
                    && v.as_array().is_some_and(|a| {
                        a.iter().all(|n| n.as_f64().is_some_and(|x| x.abs() == 1.))
                    })
            }
            "colliders" => v
                .as_array()
                .is_some_and(|a| a.len() <= 256 && a.iter().all(collider)),
            "springs" => v
                .as_array()
                .is_some_and(|a| a.len() <= 256 && a.iter().all(spring)),
            _ => false,
        })
    })
}

fn range(v: &Value, min: f32, max: f32) -> bool {
    v.as_f64()
        .is_some_and(|n| (min..=max).contains(&(n as f32)))
}
fn index(v: &Value) -> bool {
    v.as_u64().is_some_and(|n| u32::try_from(n).is_ok())
}
fn vector(v: &Value, max: f32) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() == 3 && a.iter().all(|n| range(n, -max, max)))
}
fn collider(item: &Value) -> bool {
    index(&item["node"])
        && range(&item["radius"], 0., 10.)
        && item.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| match k.as_str() {
                "node" | "radius" => true,
                "offset" => vector(v, 100.),
                "tail" => v.is_null() || vector(v, 100.),
                _ => false,
            })
        })
}
fn spring(item: &Value) -> bool {
    item.get("joints").is_some()
        && item.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| match k.as_str() {
                "name" => v.is_string(),
                "center" => v.is_null() || index(v),
                "colliders" => v
                    .as_array()
                    .is_some_and(|a| a.len() <= 256 && a.iter().all(index)),
                "joints" => v
                    .as_array()
                    .is_some_and(|a| (2..=256).contains(&a.len()) && a.iter().all(joint)),
                _ => false,
            })
        })
}
fn joint(item: &Value) -> bool {
    index(&item["node"])
        && item.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| match k.as_str() {
                "node" => true,
                "gravityDir" => vector(v, 1.),
                "hitRadius" => range(v, 0., 10.),
                "dragForce" => range(v, 0., 1.),
                "stiffness" | "gravityPower" => range(v, 0., 100.),
                _ => false,
            })
        })
}

fn image(path: &str) -> bool {
    matches!(asset(path), Some((_, "png" | "jpg" | "webp")))
}
fn model(path: &str) -> bool {
    matches!(asset(path), Some((_, "zip" | "glb" | "vrm")))
}

pub(super) fn references(bytes: &[u8]) -> Result<BTreeSet<String>> {
    if bytes.len() > MAX_JSON {
        return Err("Project exceeds 512 KiB.".into());
    }
    let p: Project = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let a = &p.avatar;
    let mut keys = BTreeSet::new();
    let poses = [
        "turn",
        "gaze",
        "wink",
        "winkRight",
        "blink",
        "brow",
        "smile",
        "open",
        "torso",
        "armL",
        "armR",
    ];
    if p.version != 1
        || p.current >= p.scenes.len()
        || p.scenes.len() > 12
        || !matches!(p.transition.as_str(), "fade" | "cut")
        || !(0.0..=250.0).contains(&p.smoothing)
        || !identifier(&a.id, 128)
        || !identifier(&a.kind, 32)
        || !avatar_state(&a.state)
        || !a.asset.as_deref().is_none_or(model)
        || (a.id == "live" && !a.asset.as_ref().is_some_and(|s| s.ends_with(".zip")))
        || !p.hotkeys.iter().all(|(name, key)| {
            poses.contains(&name.as_str()) && key.is_ascii_lowercase() && keys.insert(key)
        })
    {
        return Err(INVALID.into());
    }
    let mut refs = BTreeSet::new();
    refs.extend(p.avatar.asset);
    for s in p.scenes {
        if !text(&s.name, 40)
            || !matches!(
                s.background.as_str(),
                "studio" | "solid" | "chroma" | "transparent" | "image"
            )
            || s.color.len() != 7
            || !s.color.starts_with('#')
            || !s.color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            || !s.image.as_deref().is_none_or(image)
            || s.x.abs() > 100.
            || s.y.abs() > 100.
            || !(0.35..=2.25).contains(&s.zoom)
            || s.props.len() > 16
        {
            return Err(INVALID.into());
        }
        refs.extend(s.image);
        for layer in s.props {
            let _flags = (layer.behind, layer.visible);
            if !text(&layer.name, 50)
                || !image(&layer.asset)
                || layer.x.abs() > 100.
                || layer.y.abs() > 100.
                || !(0.05..=2.0).contains(&layer.scale)
                || layer.rotation.abs() > 180.
                || !(0.0..=1.0).contains(&layer.opacity)
            {
                return Err(INVALID.into());
            }
            refs.insert(layer.asset);
        }
    }
    Ok(refs)
}

fn asset(path: &str) -> Option<(&str, &str)> {
    let (hash, ext) = path.strip_prefix("assets/")?.split_once('.')?;
    (hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && matches!(ext, "png" | "jpg" | "webp" | "glb" | "vrm" | "zip"))
    .then_some((hash, ext))
}

pub(super) fn limit(path: &str) -> Result<usize> {
    if path == MANIFEST {
        Ok(MAX_JSON)
    } else if image(path) {
        Ok(16 * 1024 * 1024)
    } else if model(path) {
        Ok(100 * 1024 * 1024)
    } else {
        Err("Only project.json and content-addressed project assets are allowed in this repository.".into())
    }
}

pub(super) fn verify(path: &str, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > limit(path)? {
        return Err("Invalid file size. GitHub assets are limited to 16 MiB per image and 100 MiB per model.".into());
    }
    if path == MANIFEST {
        return references(bytes).map(drop);
    }
    let (hash, ext) = asset(path).ok_or(INVALID)?;
    let signature = match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "zip" => bytes.starts_with(b"PK\x03\x04"),
        "glb" | "vrm" => bytes.starts_with(b"glTF\x02\0\0\0"),
        _ => false,
    };
    if !signature || format!("{:x}", Sha256::digest(bytes)) != hash {
        return Err("Asset hash or file type mismatch. Relink the original asset.".into());
    }
    Ok(())
}
