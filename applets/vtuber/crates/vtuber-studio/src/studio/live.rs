use super::{
    AvatarFrame,
    cubism::{Bundle, Playback},
};
use anyhow::Result;
use ayagami::file::ParsedModel;
use ayagami_render::{ModelRenderer, RenderColorspace, RenderOptions};
use glam::{Affine2, uvec2, vec2};
use std::sync::Arc;

pub struct Live {
    pub renderer: ModelRenderer<ParsedModel, Arc<ParsedModel>>,
    pub playback: Playback,
}
impl Live {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[u8],
        path: &str,
    ) -> Result<Self> {
        let Bundle {
            model,
            textures,
            playback,
        } = Bundle::load(data, path, device.limits().max_texture_dimension_2d)?;
        let mut renderer = ModelRenderer::new(device.clone(), queue.clone())?;
        renderer.load_model(
            model,
            &textures.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        )?;
        renderer.driver().apply_pose(&playback.pose);
        Ok(Self { renderer, playback })
    }
    pub fn prepare(
        &mut self,
        f: &AvatarFrame,
        dt: f32,
        zoom: f32,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        self.playback.update(f, dt);
        self.renderer.driver().set_pose(&self.playback.pose);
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
