//! Native Ayatsuri bridge for the private Linux authoring workspace.
use ayatsuri_format::{self as aom, AomPayload, model::*};
use ayatsuri_import::{self as cubism, ExportVersion};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, error::Error, fs, io::Cursor, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Shape {
    id: String,
    parent: Option<u32>,
    binding: Binding,
    positions: Vec<f32>,
    cols: u32,
    rows: u32,
    #[serde(default)]
    masks: Vec<u32>,
    #[serde(default)]
    opacities: Vec<f32>,
}

#[derive(Deserialize)]
struct Rig {
    name: String,
    canvas: Canvas,
    parameters: Vec<Parameter>,
    warp: Vec<Shape>,
    layers: Vec<Shape>,
    physics: PhysicsRig,
    expressions: Vec<aom::Expression>,
    motion: Value,
}

// Keep the paint layers and the parameter recipe independent. A Krita edit can
// change even the footprint of a layer; sample its current bounds on every rig.
fn art() -> Result<cubism::Document> {
    let (mut doc, missed) = cubism::read_document(&fs::read("art.kra")?, "kra")?;
    if missed != 0 || doc.layers.is_empty() {
        return Err(format!("Krita import skipped {missed} layers").into());
    }
    for layer in &mut doc.layers {
        let tile =
            image::RgbaImage::from_raw(layer.width, layer.height, std::mem::take(&mut layer.rgba))
                .ok_or("bad tile")?;
        let (mut x0, mut y0, mut x1, mut y1) = (layer.width, layer.height, 0, 0);
        for (x, y, p) in tile.enumerate_pixels() {
            if p[3] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return Err(format!("empty layer {}", layer.name).into());
        }
        layer.x += x0 as i32;
        layer.y += y0 as i32;
        layer.width = x1 - x0;
        layer.height = y1 - y0;
        layer.rgba = image::imageops::crop_imm(&tile, x0, y0, layer.width, layer.height)
            .to_image()
            .into_raw();
    }
    Ok(doc)
}

fn bounds() -> Result<()> {
    let doc = art()?;
    let bounds = doc
        .layers
        .iter()
        .map(|l| (l.name.clone(), json!([l.x, l.y, l.width, l.height])))
        .collect::<serde_json::Map<_, _>>();
    if bounds.len() != doc.layers.len() {
        return Err("duplicate layer name".into());
    }
    fs::write("bounds.json", serde_json::to_vec_pretty(&bounds)?)?;
    Ok(())
}

fn rig() -> Result<()> {
    let doc = art()?;
    let spec: Rig = serde_json::from_slice(&fs::read("rig.json")?)?;
    if doc.width as f32 != spec.canvas.width
        || doc.height as f32 != spec.canvas.height
        || spec.layers.len() != doc.layers.len()
    {
        return Err("Krita canvas or layers do not match rig".into());
    }
    let mut model = Model::new();
    model.canvas = spec.canvas;
    model.parameters = spec.parameters;
    model.physics = Some(spec.physics);
    for s in spec.warp {
        let count = s.binding.keyform_count();
        model.deformers.push(Deformer {
            id: s.id,
            parent_part: None,
            parent_deformer: s.parent,
            visible: true,
            enabled: true,
            binding: s.binding,
            kind: DeformerKind::Warp(WarpData {
                rows: s.rows,
                cols: s.cols,
                quad: true,
                opacities: vec![1.; count],
                positions: s.positions,
            }),
            multiply: vec![],
            screen: vec![],
            blend_shapes: vec![],
        });
    }
    // Pack paint tiles in descending height with a filtering gutter. Transparent
    // padding in the document is never a rig pivot or a place to derive depth.
    let size = if doc.width <= 512 { 1024 } else { 4096 };
    let mut atlas = image::RgbaImage::new(size, size);
    let mut tiles = std::collections::HashMap::new();
    let mut layers = doc.layers;
    layers.sort_by_key(|l| std::cmp::Reverse(l.height));
    let mut skyline = vec![8u32; (size / 8) as usize];
    for layer in layers {
        let (w, h) = (layer.width, layer.height);
        let span = (w as usize).div_ceil(8) + 2;
        let (y, start) = skyline
            .windows(span)
            .enumerate()
            .map(|(i, columns)| (columns.iter().copied().max().unwrap_or(0), i))
            .min()
            .ok_or("layer wider than texture page")?;
        if y + h + 8 > size {
            return Err("paint exceeds texture page".into());
        }
        let x = 8 + start as u32 * 8;
        skyline[start..start + span].fill(y + h + 16);
        let tile = image::RgbaImage::from_raw(w, h, layer.rgba).ok_or("bad pixel buffer")?;
        image::imageops::replace(&mut atlas, &tile, x.into(), y.into());
        tiles.insert(layer.name, (x, y, w, h));
    }
    let mut png = Vec::new();
    atlas.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    for (order, s) in spec.layers.into_iter().enumerate() {
        let (x, y, w, h) = tiles
            .remove(&s.id)
            .ok_or_else(|| format!("missing {}", s.id))?;
        let (mut uvs, mut indices) = (Vec::new(), Vec::new());
        for row in 0..=s.rows {
            for col in 0..=s.cols {
                uvs.push((x as f32 + w as f32 * col as f32 / s.cols as f32) / size as f32);
                uvs.push((y as f32 + h as f32 * row as f32 / s.rows as f32) / size as f32);
                if col < s.cols && row < s.rows {
                    let a = u16::try_from(row * (s.cols + 1) + col)?;
                    let b = a + s.cols as u16 + 1;
                    indices.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
                }
            }
        }
        let count = s.binding.keyform_count();
        model.art_meshes.push(ArtMesh {
            id: s.id,
            parent_part: None,
            parent_deformer: s.parent,
            visible: true,
            enabled: true,
            texture: 0,
            flags: flags::DOUBLE_SIDED,
            blend: Blend::NORMAL,
            vertex_count: (s.cols + 1) * (s.rows + 1),
            uvs,
            indices,
            masks: s.masks,
            clip_group: None,
            clip_inherit: false,
            binding: s.binding,
            opacities: s.opacities,
            draw_orders: vec![400. + order as f32; count],
            positions: s.positions,
            blend_shapes: vec![],
            multiply: vec![],
            screen: vec![],
            skin: None,
        });
    }
    let project = AomPayload {
        meta: aom::Meta {
            name: spec.name,
            tool: "Ayatsuri2D 0.6.5".into(),
            ..Default::default()
        },
        model,
        textures: vec![png.into()],
        expressions: spec.expressions,
        animations: vec![cubism::from_motion3(
            &serde_json::to_vec(&spec.motion)?,
            "Salute",
        )?],
        ..Default::default()
    };
    fs::write(
        "rig.aom",
        aom::write(&project).map_err(|e| format!("{e:?}"))?,
    )?;
    Ok(())
}

fn export() -> Result<()> {
    // A separate process reopens the editable file, not the generated rig recipe.
    let project = aom::read(&fs::read("rig.aom")?).map_err(|e| format!("{e:?}"))?;
    let model = project.model;
    let version = ExportVersion::V5_00;
    for warning in cubism::export_warnings(&model, version) {
        if !warning.starts_with("physics is written beside") {
            return Err(warning.into());
        }
    }
    let bytes = cubism::to_moc3(&model, version)?;
    let check = cubism::from_moc3(&bytes)?;
    if !bytes.starts_with(b"MOC3\x05")
        || check.parameters.len() != model.parameters.len()
        || check.art_meshes.len() != model.art_meshes.len()
        || check.deformers.len() != model.deformers.len()
        || check
            .art_meshes
            .iter()
            .zip(&model.art_meshes)
            .any(|(a, b)| {
                a.masks != b.masks
                    || a.positions != b.positions
                    || a.uvs != b.uvs
                    || a.opacities != b.opacities
            })
    {
        return Err("MOC3 round trip changed the rig".into());
    }
    let out = Path::new("runtime");
    fs::create_dir(out)?;
    fs::write(out.join("model.moc3"), bytes)?;
    let mut textures = vec![];
    for (i, texture) in project.textures.iter().enumerate() {
        let name = format!("texture{i}.png");
        fs::write(out.join(&name), texture)?;
        textures.push(name);
    }
    let physics = model.physics.ok_or("missing physics")?;
    fs::write(
        out.join("model.physics3.json"),
        cubism::to_physics3(&physics),
    )?;
    let mut expressions = vec![];
    for (i, e) in project.expressions.iter().enumerate() {
        let file = format!("expression{i}.exp3.json");
        fs::write(out.join(&file), cubism::to_exp3(e))?;
        expressions.push(json!({"Name":e.name,"File":file}));
    }
    let mut motions = vec![];
    for (i, anim) in project.animations.iter().enumerate() {
        let file = format!("motion{i}.motion3.json");
        fs::write(out.join(&file), cubism::to_motion3(anim))?;
        motions.push(json!({"File":file}));
    }
    let mut groups = vec![];
    for (name, ids) in [
        ("EyeBlink", &["ParamEyeLOpen", "ParamEyeROpen"][..]),
        ("LipSync", &["ParamMouthOpenY"][..]),
    ] {
        let ids: Vec<_> = ids
            .iter()
            .filter(|&&id| model.parameters.iter().any(|p| p.id == id))
            .collect();
        if !ids.is_empty() {
            groups.push(json!({"Name":name,"Target":"Parameter","Ids":ids}));
        }
    }
    let manifest = json!({"Version":3,"FileReferences":{"Moc":"model.moc3","Textures":textures,
        "Physics":"model.physics3.json","Expressions":expressions,"Motions":{"Salute":motions}},
        "Groups":groups,"HitAreas":[]});
    fs::write(
        out.join("model.model3.json"),
        cubism::cubism_json(&manifest),
    )?;
    println!(
        "{}: {} meshes, {} warps, {} parameters, {} clips, {} pendulums, MOC3 5.0 reimported",
        project.meta.name,
        check.art_meshes.len(),
        check.deformers.len(),
        check.parameters.len(),
        check
            .art_meshes
            .iter()
            .filter(|m| !m.masks.is_empty())
            .count(),
        physics.groups.len()
    );
    Ok(())
}

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("bounds") => bounds(),
        Some("rig") => rig(),
        Some("export") => export(),
        _ => Err("choose rig or export".into()),
    }
}
