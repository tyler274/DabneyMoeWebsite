use super::AvatarFrame;
use anyhow::{Context, Result, ensure};
use ayagami::{
    file::ParsedModel,
    meta,
    physics::{PhysicsEngine, PhysicsOptions},
    pose::{Key, Pose},
};
use ayagami_render::{ModelRenderer, RenderColorspace, RenderOptions};
use glam::{Affine2, uvec2, vec2};
use std::{
    io::{Cursor, Read},
    path::PathBuf,
    sync::Arc,
};

pub struct Live {
    pub renderer: ModelRenderer<ParsedModel, Arc<ParsedModel>>,
    pose: Pose,
    physics: Option<PhysicsEngine>,
    controls: Vec<(String, f32, f32, f32)>,
}
impl Live {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, data: &[u8]) -> Result<Self> {
        let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
        let path = PathBuf::from(
            archive
                .file_names()
                .find(|p| p.ends_with(".model3.json") && !p.starts_with("__MACOSX/"))
                .context("ZIP needs a .model3.json")?,
        );
        let base = path.parent().context("Invalid model path")?;
        let mut budget = 256 * 1024 * 1024u64;
        let mut read = |path: PathBuf| -> Result<Vec<u8>> {
            let file = archive.by_path(path)?;
            let mut bytes = Vec::new();
            file.take(budget + 1).read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() as u64 <= budget,
                "Model exceeds 256 MiB unpacked"
            );
            budget -= bytes.len() as u64;
            Ok(bytes)
        };
        let info: meta::Model3 = serde_json::from_slice(&read(path.clone())?)?;
        let refs = info.file_references;
        let model = Arc::new(ParsedModel::load(&mut Cursor::new(read(
            base.join(refs.moc),
        )?))?);
        let mut textures = Vec::new();
        for texture in refs.textures {
            textures.push(read(base.join(texture))?);
        }
        let physics = if let Some(name) = refs.physics {
            Some(PhysicsEngine::new(
                serde_json::from_slice(&read(base.join(name))?)?,
                PhysicsOptions::compatible(None),
            ))
        } else {
            None
        };
        let pose = Pose::new(&*model);
        let mut renderer = ModelRenderer::new(device.clone(), queue.clone())?;
        renderer.load_model(
            model,
            &textures.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        )?;
        renderer.driver().apply_pose(&pose);
        let controls = renderer
            .params()
            .into_iter()
            .filter(|p| AvatarFrame::default().control(&p.id).is_some())
            .map(|p| (p.id, p.min, p.default, p.max))
            .collect();
        Ok(Self {
            renderer,
            pose,
            physics,
            controls,
        })
    }
    pub fn prepare(
        &mut self,
        f: &AvatarFrame,
        dt: f32,
        zoom: f32,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        for (id, min, default, max) in &self.controls {
            let v = f.control(id).unwrap();
            let value = default
                + if v < 0. {
                    v * (default - min)
                } else {
                    v * (max - default)
                };
            self.pose.set(&Key::param(id), value.clamp(*min, *max));
        }
        if let Some(p) = &mut self.physics {
            p.update(&mut self.pose, dt);
        }
        self.renderer.driver().set_pose(&self.pose);
        self.renderer.prepare(
            encoder,
            &RenderOptions {
                transform: Affine2::from_scale(vec2(9. / 16., 1.) * 1.2 * zoom),
                mask_dimensions: uvec2(1280, 720),
                colorspace: RenderColorspace::SRgb,
            },
        );
    }
}
