//! Embedded-only glTF loader. Validate byte ranges before using gltf's typed iterators;
//! accessors (especially sparse morphs) may expand far beyond the size of the GLB.
use super::{
    AvatarFrame, DECODED, MAX_FILE, MIB,
    skeleton::{BONES, CHANNELS, Profile, Skeleton},
    texture_budget,
};
use anyhow::{Context, Result, bail, ensure};
use glam::{EulerRot, Mat4, Quat, Vec3};
use gltf::{
    Document, Semantic,
    accessor::{DataType as T, Dimensions as D},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn check_view(
    view: gltf::buffer::View<'_>,
    offset: usize,
    count: usize,
    item: usize,
) -> Result<()> {
    let stride = view.stride().unwrap_or(item);
    ensure!(
        (item..=252).contains(&stride)
            && (1..=4_000_000).contains(&count)
            && offset <= view.length()
            && (count - 1) * stride + item <= view.length() - offset,
        "Accessor exceeds its buffer view"
    );
    Ok(())
}
fn validate(doc: &Document, data: &[u8]) -> Result<()> {
    let buffer = doc.buffers().next().context("Missing GLB buffer")?;
    ensure!(
        doc.buffers().len() == 1
            && matches!(buffer.source(), gltf::buffer::Source::Bin)
            && buffer.length() <= data.len(),
        "Only an embedded GLB buffer is supported"
    );
    ensure!(
        doc.images().len() <= 128
            && doc.materials().len() <= 512
            && doc.accessors().len() <= 32768
            && doc.skins().len() <= 128,
        "GLB resource count exceeded"
    );
    for v in doc.views() {
        ensure!(
            v.offset() <= buffer.length() && v.length() <= buffer.length() - v.offset(),
            "View outside embedded buffer"
        );
    }
    for a in doc.accessors() {
        ensure!(
            (1..=4_000_000).contains(&a.count()),
            "Accessor count exceeds resource limit"
        );
        if let Some(v) = a.view() {
            check_view(v, a.offset(), a.count(), a.size())?;
        }
        if let Some(s) = a.sparse() {
            ensure!(s.count() <= a.count(), "Too many sparse entries");
            let indices = s.indices();
            let values = s.values();
            check_view(
                indices.view(),
                indices.offset(),
                s.count(),
                indices.index_type().size(),
            )?;
            check_view(values.view(), values.offset(), s.count(), a.size())?;
        }
    }
    Ok(())
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    uv: [f32; 2],
    joints: [u16; 4],
    weights: [f32; 4],
}
pub struct Skin {
    pub joints: Vec<(usize, Mat4)>,
}
struct Morph {
    key: String,
    deltas: Vec<(usize, Vec3, Vec3)>,
    base: f32,
    last: f32,
}
pub struct Primitive {
    pub skin: usize,
    pub material: usize,
    pub indices: Vec<u32>,
    pub vertices: Vec<Vertex>,
    base: Vec<Vertex>,
    morphs: Vec<Morph>,
    pub changed: bool,
}
#[derive(Default, Clone, Copy)]
pub struct Paint {
    pub color: [f32; 4],
    pub shade: [f32; 3],
    pub emission: [f32; 3],
    pub uv: [f32; 4],
}
pub struct Material {
    pub texture: Option<usize>,
    pub shade_texture: Option<usize>,
    pub blend: bool,
    pub depth_write: bool,
    pub cutoff: f32,
    pub toon: bool,
    pub shift: f32,
    pub toony: f32,
    pub base: Paint,
    pub paint: Paint,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expression {
    #[serde(default)]
    morph_target_binds: Vec<MorphBind>,
    #[serde(default)]
    material_color_binds: Vec<ColorBind>,
    #[serde(default)]
    texture_transform_binds: Vec<TextureBind>,
    #[serde(default)]
    is_binary: bool,
    override_blink: Option<String>,
    override_look_at: Option<String>,
    override_mouth: Option<String>,
}
#[derive(Deserialize)]
struct MorphBind {
    node: usize,
    index: usize,
    weight: f32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColorBind {
    material: usize,
    #[serde(rename = "type")]
    kind: String,
    target_value: [f32; 4],
}
#[derive(Deserialize)]
struct TextureBind {
    material: usize,
    scale: [f32; 2],
    offset: [f32; 2],
}

pub struct Model {
    pub rig: Skeleton,
    pub skins: Vec<Skin>,
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    pub images: Vec<image::RgbaImage>,
    pub vrm: bool,
    meta: Value,
    warnings: Vec<String>,
    morphs: BTreeMap<String, String>,
    expressions: BTreeMap<String, Expression>,
    pub center: Vec3,
    pub size: f32,
}
impl Model {
    pub fn load(bytes: &[u8], require_vrm: bool, max_dim: u32) -> Result<Self> {
        ensure!(bytes.len() <= MAX_FILE, "GLB exceeds 128 MiB");
        let glb = gltf::binary::Glb::from_slice(bytes)?;
        ensure!(
            glb.header.version == 2
                && glb.header.length as usize == bytes.len()
                && glb.json.len() <= 16 * MIB,
            "Expected bounded GLB version 2"
        );
        let data = glb.bin.as_deref().context("Missing GLB binary chunk")?;
        let json: Value = serde_json::from_slice(&glb.json)?;
        ensure!(
            json["asset"]["version"] == "2.0",
            "Unsupported glTF version"
        );
        let vrm = &json["extensions"]["VRMC_vrm"];
        ensure!(
            json["extensions"]["VRM"].is_null()
                && (!require_vrm || !vrm.is_null())
                && (vrm.is_null() || vrm["specVersion"] == "1.0"),
            "Expected VRM 1.0. VRM 0.x and draft versions are unsupported"
        );
        let mut root: gltf::json::Root = serde_json::from_slice(&glb.json)?;
        // gltf-rs assumes these mutually dependent fields exist in Image::source.
        // Its document validator accepts a buffer view without a MIME type.
        for image in &root.images {
            ensure!(
                image.buffer_view.is_some() && image.mime_type.is_some() && image.uri.is_none(),
                "Expected an embedded image with a MIME type and no external URI"
            );
        }
        let mut warnings = vec![];
        let supported = |s: &str| {
            matches!(
                s,
                "VRMC_vrm"
                    | "VRMC_node_constraint"
                    | "VRMC_springBone"
                    | "VRMC_materials_mtoon"
                    | "KHR_materials_unlit"
                    | "KHR_texture_transform"
                    | "KHR_materials_emissive_strength"
            )
        };
        for name in &root.extensions_required {
            ensure!(supported(name), "Unsupported required extension: {name}");
        }
        for name in &root.extensions_used {
            if !supported(name) {
                warnings.push(format!("Unsupported extension: {name}"));
            }
        }
        // gltf-rs does not know VRMC extensions. Only remove requirements after
        // explicitly checking them, retaining gltf-rs validation of all core fields.
        root.extensions_required.clear();
        let doc = Document::from_json(root)?;
        validate(&doc, data)?;
        let rig = Skeleton::load(&doc, &json, vrm)?;
        let mut images = vec![];
        let mut remaining = DECODED;
        for image in doc.images() {
            let gltf::image::Source::View { view, .. } = image.source() else {
                bail!("External textures are not supported")
            };
            let bytes = &data[view.offset()..view.offset() + view.length()];
            texture_budget(bytes, &mut remaining, max_dim)?;
            images.push(image::load_from_memory(bytes)?.into_rgba8());
        }
        let mut materials = vec![];
        for m in doc.materials() {
            let raw = &json["materials"][materials.len()];
            let toon = &raw["extensions"]["VRMC_materials_mtoon"];
            let pbr = m.pbr_metallic_roughness();
            let texture = pbr
                .base_color_texture()
                .map(|v| v.texture().source().index());
            let transform = &raw["pbrMetallicRoughness"]["baseColorTexture"]["extensions"]["KHR_texture_transform"];
            let scale: [f32; 2] =
                serde_json::from_value(transform["scale"].clone()).unwrap_or([1.; 2]);
            let offset: [f32; 2] =
                serde_json::from_value(transform["offset"].clone()).unwrap_or([0.; 2]);
            if transform["rotation"].as_f64().unwrap_or(0.) != 0.
                || pbr.base_color_texture().is_some_and(|t| t.tex_coord() != 0)
            {
                warnings.push("Only TEXCOORD_0, scale and offset are supported".into());
            }
            let blend = m.alpha_mode() == gltf::material::AlphaMode::Blend;
            let cutoff = match m.alpha_mode() {
                gltf::material::AlphaMode::Mask => m.alpha_cutoff().unwrap_or(0.5),
                gltf::material::AlphaMode::Opaque => -1.,
                _ => 0.,
            };
            let mut shade_texture = None;
            if !toon.is_null() {
                ensure!(toon["specVersion"] == "1.0", "Unsupported MToon version");
                if let Some(i) = toon["shadeMultiplyTexture"]["index"].as_u64() {
                    shade_texture = Some(
                        doc.textures()
                            .nth(i.try_into()?)
                            .context("Invalid MToon shade texture")?
                            .source()
                            .index(),
                    );
                }
                if toon["outlineWidthFactor"].as_f64().unwrap_or(0.) > 0.
                    || !toon["matcapTexture"].is_null()
                    || !toon["rimMultiplyTexture"].is_null()
                    || !toon["uvAnimationMaskTexture"].is_null()
                {
                    warnings.push(
                        "MToon outlines, matcap, rim textures and UV animation are not rendered"
                            .into(),
                    );
                }
            }
            if m.normal_texture().is_some()
                || m.emissive_texture().is_some()
                || pbr.metallic_roughness_texture().is_some()
            {
                warnings.push(
                    "Normal, emission and metallic-roughness textures are not rendered".into(),
                );
            }
            let strength = raw["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]
                .as_f64()
                .unwrap_or(1.) as f32;
            let base = Paint {
                color: pbr.base_color_factor(),
                shade: serde_json::from_value(toon["shadeColorFactor"].clone()).unwrap_or([1.; 3]),
                emission: m.emissive_factor().map(|v| v * strength),
                uv: [scale[0], scale[1], offset[0], offset[1]],
            };
            materials.push(Material {
                texture,
                shade_texture,
                blend,
                depth_write: !blend || toon["transparentWithZWrite"] == true,
                cutoff,
                toon: !toon.is_null(),
                shift: toon["shadingShiftFactor"].as_f64().unwrap_or(0.) as f32,
                toony: toon["shadingToonyFactor"].as_f64().unwrap_or(0.9) as f32,
                base,
                paint: base,
            });
        }
        let default = materials.len();
        let white = Paint {
            color: [1.; 4],
            shade: [1.; 3],
            emission: [0.; 3],
            uv: [1., 1., 0., 0.],
        };
        materials.push(Material {
            texture: None,
            shade_texture: None,
            blend: false,
            depth_write: true,
            cutoff: -1.,
            toon: false,
            shift: 0.,
            toony: 0.,
            base: white,
            paint: white,
        });
        let mut skins = vec![];
        for skin in doc.skins() {
            let count = skin.joints().len();
            ensure!((1..=400).contains(&count), "Expected 1-400 joints per skin");
            if let Some(a) = skin.inverse_bind_matrices() {
                ensure!(
                    a.count() == count && a.data_type() == T::F32 && a.dimensions() == D::Mat4,
                    "Invalid inverse bind matrices"
                );
            }
            let inverse = skin
                .reader(|_| Some(data))
                .read_inverse_bind_matrices()
                .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect::<Vec<_>>())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; count]);
            ensure!(
                inverse.len() == count
                    && inverse
                        .iter()
                        .all(|m| m.is_finite() && m.inverse().is_finite()),
                "Singular inverse bind matrix"
            );
            skins.push(Skin {
                joints: skin.joints().map(|n| n.index()).zip(inverse).collect(),
            });
        }
        ensure!(!skins.is_empty(), "A rigged GLB with a skin is required");
        let mut primitives = vec![];
        let mut morphs = BTreeMap::new();
        let mut vertices_left = 600_000usize;
        let mut indices_left = 3_600_000usize;
        let mut morph_left = 6_000_000usize;
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        let mut has_rig = false;
        for node in doc.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            let skin = if let Some(s) = node.skin() {
                has_rig = true;
                s.index()
            } else {
                skins.push(Skin {
                    joints: vec![(node.index(), Mat4::IDENTITY)],
                });
                skins.len() - 1
            };
            let joints = &skins[skin].joints;
            for p in mesh.primitives() {
                ensure!(
                    primitives.len() < 512 && p.mode() == gltf::mesh::Mode::Triangles,
                    "Only up to 512 triangle primitives are supported"
                );
                let count = p
                    .get(&Semantic::Positions)
                    .context("Missing vertex positions")?
                    .count();
                vertices_left = vertices_left
                    .checked_sub(count)
                    .context("Vertex budget exceeded")?;
                let index_count = p.indices().map_or(count, |a| a.count());
                indices_left = indices_left
                    .checked_sub(index_count)
                    .context("Index budget exceeded")?;
                ensure!(
                    index_count.is_multiple_of(3)
                        && p.indices()
                            .is_none_or(|a| matches!(a.data_type(), T::U8 | T::U16 | T::U32)
                                && a.dimensions() == D::Scalar),
                    "Invalid triangle indices"
                );
                for (key, a) in p.attributes() {
                    let t = a.data_type();
                    let d = a.dimensions();
                    let valid = match key {
                        Semantic::Positions | Semantic::Normals => t == T::F32 && d == D::Vec3,
                        Semantic::Joints(0) => matches!(t, T::U8 | T::U16) && d == D::Vec4,
                        Semantic::Weights(0) => {
                            matches!(t, T::U8 | T::U16 | T::F32) && d == D::Vec4
                        }
                        Semantic::TexCoords(0) => {
                            matches!(t, T::U8 | T::U16 | T::F32) && d == D::Vec2
                        }
                        Semantic::Joints(_) | Semantic::Weights(_) => {
                            bail!("More than four influences per vertex are unsupported")
                        }
                        _ => true,
                    };
                    ensure!(
                        valid && a.count() == count,
                        "Invalid or mismatched vertex attributes"
                    );
                }
                let reader = p.reader(|_| Some(data));
                let mut uv = reader.read_tex_coords(0).map(|a| a.into_f32());
                let mut normals = reader.read_normals();
                let mut joint_ids = reader.read_joints(0).map(|j| j.into_u16());
                let mut weights = reader.read_weights(0).map(|w| w.into_f32());
                ensure!(
                    node.skin().is_none() || (joint_ids.is_some() && weights.is_some()),
                    "Skin requires JOINTS_0 and WEIGHTS_0"
                );
                let mut vertices = Vec::with_capacity(count);
                for pos in reader.read_positions().context("Missing GLB positions")? {
                    let uv = uv.as_mut().and_then(Iterator::next).unwrap_or_default();
                    let normal = normals
                        .as_mut()
                        .and_then(Iterator::next)
                        .unwrap_or([0., 0., 1.]);
                    let ids = joint_ids
                        .as_mut()
                        .and_then(Iterator::next)
                        .unwrap_or_default();
                    let w = weights
                        .as_mut()
                        .and_then(Iterator::next)
                        .unwrap_or([1., 0., 0., 0.]);
                    let sum = w.iter().sum::<f32>();
                    ensure!(
                        ids.iter().all(|&i| usize::from(i) < joints.len())
                            && w.iter().all(|&v| v >= 0.)
                            && sum.is_finite()
                            && sum > 0.,
                        "Invalid skin weights or joint index"
                    );
                    let weights = w.map(|v| v / sum);
                    ensure!(
                        pos.iter().chain(&uv).chain(&normal).all(|v| v.is_finite()),
                        "Invalid mesh coordinates"
                    );
                    let mut world = Vec3::ZERO;
                    for (&id, &weight) in ids.iter().zip(&weights) {
                        let (bone, inv) = joints[usize::from(id)];
                        world += (rig.world[bone] * inv).transform_point3(pos.into()) * weight;
                    }
                    ensure!(world.is_finite(), "Invalid vertex transform");
                    min = min.min(world);
                    max = max.max(world);
                    vertices.push(Vertex {
                        pos,
                        normal,
                        uv,
                        joints: ids,
                        weights,
                    });
                }
                let indices: Vec<_> = reader
                    .read_indices()
                    .map_or_else(|| (0..count as u32).collect(), |it| it.into_u32().collect());
                ensure!(
                    vertices.len() == count
                        && indices.len() == index_count
                        && indices.iter().all(|&i| (i as usize) < count),
                    "Invalid triangle data"
                );
                let mut targets = vec![];
                for (index, target) in p.morph_targets().enumerate() {
                    ensure!(index < 256, "Too many morph targets");
                    morph_left = morph_left
                        .checked_sub(count)
                        .context("Decoded morph budget exceeded")?;
                    for a in [target.positions(), target.normals()].into_iter().flatten() {
                        ensure!(
                            a.data_type() == T::F32
                                && a.dimensions() == D::Vec3
                                && a.count() == count,
                            "Invalid morph accessor"
                        );
                    }
                    let delta = |a: Option<gltf::Accessor<'_>>| {
                        a.and_then(|v| gltf::accessor::Iter::<[f32; 3]>::new(v, |_| Some(data)))
                    };
                    let mut pos = delta(target.positions());
                    let mut normals = delta(target.normals());
                    let mut deltas = vec![];
                    for i in 0..count {
                        let p =
                            Vec3::from(pos.as_mut().and_then(Iterator::next).unwrap_or_default());
                        let n = Vec3::from(
                            normals
                                .as_mut()
                                .and_then(Iterator::next)
                                .unwrap_or_default(),
                        );
                        ensure!(p.is_finite() && n.is_finite(), "Invalid morph displacement");
                        if p != Vec3::ZERO || n != Vec3::ZERO {
                            deltas.push((i, p, n));
                        }
                    }
                    let key = format!("{}:{index}", node.index());
                    let name = json["meshes"][mesh.index()]["extras"]["targetNames"][index]
                        .as_str()
                        .unwrap_or("Morph");
                    morphs.insert(key.clone(), format!("{name} ({key})"));
                    let base = node
                        .weights()
                        .or_else(|| mesh.weights())
                        .and_then(|w| w.get(index))
                        .copied()
                        .unwrap_or(0.);
                    ensure!(base.is_finite(), "Invalid morph weight");
                    targets.push(Morph {
                        key,
                        deltas,
                        base,
                        last: f32::NAN,
                    });
                }
                let base = if targets.is_empty() {
                    vec![]
                } else {
                    vertices.clone()
                };
                primitives.push(Primitive {
                    skin,
                    material: p.material().index().unwrap_or(default),
                    indices,
                    vertices,
                    base,
                    morphs: targets,
                    changed: false,
                });
            }
        }
        ensure!(
            has_rig && !primitives.is_empty() && (max - min).max_element() > 1e-6,
            "No renderable skinned triangles"
        );
        primitives.sort_by_key(|p| materials[p.material].blend);
        let mut expressions = BTreeMap::new();
        for group in ["preset", "custom"] {
            for (name, expr) in vrm["expressions"][group].as_object().into_iter().flatten() {
                let e: Expression = serde_json::from_value(expr.clone())?;
                for bind in &e.morph_target_binds {
                    ensure!(
                        morphs.contains_key(&format!("{}:{}", bind.node, bind.index))
                            && (0.0..=1.).contains(&bind.weight),
                        "Invalid VRM morph binding: {name}"
                    );
                }
                for bind in &e.material_color_binds {
                    ensure!(bind.material < default, "Unknown expression material");
                    if !matches!(bind.kind.as_str(), "color" | "shadeColor" | "emissionColor") {
                        warnings.push(format!("Unsupported material expression: {}", bind.kind));
                    }
                }
                for bind in &e.texture_transform_binds {
                    ensure!(bind.material < default, "Unknown expression texture");
                }
                ensure!(
                    expressions.insert(name.clone(), e).is_none(),
                    "Duplicate expression {name}"
                );
            }
        }
        if doc.animations().len() > 0 {
            warnings.push("Embedded glTF animations are not played".into());
        }
        warnings.sort();
        warnings.dedup();
        let meta = vrm["meta"].clone();
        if !vrm.is_null() {
            ensure!(
                meta["name"].is_string()
                    && meta["authors"].as_array().is_some_and(|v| !v.is_empty())
                    && meta["licenseUrl"].is_string(),
                "Missing VRM name, authors or license"
            );
        }
        Ok(Self {
            rig,
            images,
            skins,
            materials,
            primitives,
            meta,
            vrm: !vrm.is_null(),
            warnings,
            morphs,
            expressions,
            center: (min + max) * 0.5,
            size: (max - min).max_element() * 1.08,
        })
    }
    pub fn info(&self) -> Value {
        json!({"kind":if self.vrm{"vrm"}else{"glb"},"name":self.meta["name"],"meta":self.meta,"skeleton":self.rig.nodes,"bones":BONES,"channels":CHANNELS,"morphs":self.morphs,"expressions":self.expressions.keys().collect::<Vec<_>>(),"warnings":self.warnings,"profile":self.rig.profile})
    }
    pub fn configure(&mut self, raw: &str) -> Result<()> {
        let profile: Profile = serde_json::from_str(raw)?;
        ensure!(
            profile.expression.is_empty() || self.expressions.contains_key(&profile.expression),
            "Unknown 3D expression"
        );
        for (key, name) in &profile.morphs {
            ensure!(
                self.morphs.contains_key(key) && CHANNELS.contains(&name.as_str()),
                "Invalid morph mapping"
            );
        }
        for (key, v) in &profile.values {
            ensure!(
                self.morphs.contains_key(key) && (0.0..=1.).contains(v),
                "Invalid morph value"
            );
        }
        self.rig.configure(profile)
    }
    pub fn projection(&self, zoom: f32) -> Mat4 {
        let [x, y, z] = self.rig.profile.orientation.map(f32::to_radians);
        let size = self.size / zoom;
        glam::camera::rh::proj::directx::orthographic(
            -size * 8. / 9.,
            size * 8. / 9.,
            -size / 2.,
            size / 2.,
            -self.size * 3.,
            self.size * 3.,
        ) * Mat4::from_quat(Quat::from_euler(EulerRot::YXZ, y, x, z))
            * Mat4::from_translation(-self.center)
    }
    pub fn update(&mut self, f: &AvatarFrame, dt: f32) {
        self.rig.update(f, dt);
        let profile = &self.rig.profile;
        let mut channels = self.rig.look.channels(f);
        if self.expressions.contains_key("blinkLeft") || self.expressions.contains_key("blinkRight")
        {
            channels[2] = 0.;
        }
        let mut weights = BTreeMap::<String, f32>::new();
        for m in &mut self.materials {
            m.paint = m.base;
        }
        let value = |name: &str, e: &Expression| {
            let v = if name == profile.expression {
                1.
            } else {
                CHANNELS
                    .iter()
                    .position(|&n| n == name)
                    .map_or(0., |i| channels[i])
            };
            if e.is_binary {
                if v > 0.5 { 1. } else { 0. }
            } else {
                v
            }
        };
        let mut overrides = [1f32; 3];
        for (name, e) in &self.expressions {
            let strength = value(name, e);
            if strength > 0. {
                for (out, mode) in overrides.iter_mut().zip([
                    &e.override_blink,
                    &e.override_mouth,
                    &e.override_look_at,
                ]) {
                    match mode.as_deref() {
                        Some("block") => *out = 0.,
                        Some("blend") => *out = (*out - strength).max(0.),
                        _ => {}
                    }
                }
            }
        }
        for (name, e) in &self.expressions {
            let mut v = value(name, e)
                * match name.as_str() {
                    "blink" | "blinkLeft" | "blinkRight" => overrides[0],
                    "aa" | "ih" | "ou" | "ee" | "oh" => overrides[1],
                    "lookLeft" | "lookRight" | "lookUp" | "lookDown" => overrides[2],
                    _ => 1.,
                };
            if e.is_binary && v < 1. {
                v = 0.;
            }
            if v <= 0. {
                continue;
            }
            for b in &e.morph_target_binds {
                *weights
                    .entry(format!("{}:{}", b.node, b.index))
                    .or_default() += b.weight * v;
            }
            for b in &e.material_color_binds {
                let m = &mut self.materials[b.material];
                let blend = |dest: &mut [f32], base: &[f32]| {
                    for (i, d) in dest.iter_mut().enumerate() {
                        *d += (b.target_value[i] - base[i]) * v;
                    }
                };
                match b.kind.as_str() {
                    "color" => blend(&mut m.paint.color, &m.base.color),
                    "shadeColor" => blend(&mut m.paint.shade, &m.base.shade),
                    "emissionColor" => blend(&mut m.paint.emission, &m.base.emission),
                    _ => {}
                }
            }
            for b in &e.texture_transform_binds {
                let m = &mut self.materials[b.material];
                for (i, target) in b.scale.into_iter().chain(b.offset).enumerate() {
                    m.paint.uv[i] += (target - m.base.uv[i]) * v;
                }
            }
        }
        for (key, channel) in &profile.morphs {
            if let Some(index) = CHANNELS.iter().position(|&c| c == channel) {
                weights.insert(key.clone(), channels[index]);
            }
        }
        for batch in &mut self.primitives {
            batch.changed = false;
            for m in &mut batch.morphs {
                let v = profile.values.get(&m.key).copied().unwrap_or_else(|| {
                    (m.base + weights.get(&m.key).copied().unwrap_or_default()).clamp(0., 1.)
                });
                if v != m.last {
                    m.last = v;
                    batch.changed = true;
                }
            }
            if batch.changed {
                batch.vertices.clone_from(&batch.base);
                for m in &batch.morphs {
                    if m.last != 0. {
                        for &(i, dp, dn) in &m.deltas {
                            let vert = &mut batch.vertices[i];
                            vert.pos = (Vec3::from(vert.pos) + dp * m.last).into();
                            vert.normal = (Vec3::from(vert.normal) + dn * m.last).into();
                        }
                    }
                }
            }
        }
    }
}
