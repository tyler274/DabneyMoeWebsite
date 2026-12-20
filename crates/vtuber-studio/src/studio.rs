use super::*;
use wasm_bindgen::prelude::*;
use wgpu::*;
mod aha;
mod live;

#[derive(Debug)]
struct BrowserDisplay;
impl rwh::HasDisplayHandle for BrowserDisplay {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Ok(rwh::DisplayHandle::web())
    }
}

#[wasm_bindgen]
pub struct Studio {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    aha: Option<aha::Aha>,
    live: Option<live::Live>,
    use_live: bool,
    last: f64,
}
fn js(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

#[wasm_bindgen]
impl Studio {
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<Studio, JsValue> {
        let instance = util::new_instance_with_webgpu_detection(
            InstanceDescriptor::new_with_display_handle(Box::new(BrowserDisplay)),
        )
        .await;
        let surface = instance
            .create_surface(SurfaceTarget::Canvas(canvas))
            .map_err(js)?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(js)?;
        let mut limits = Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        limits.max_uniform_buffer_binding_size = 25600;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(js)?;
        let mut config = surface
            .get_default_config(&adapter, 1280, 720)
            .ok_or_else(|| js("No compatible GPU surface"))?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
            .unwrap_or(config.format);
        surface.configure(&device, &config);
        Ok(Self {
            surface,
            device,
            queue,
            config,
            aha: None,
            live: None,
            use_live: false,
            last: 0.,
        })
    }
    pub fn load_aha(&mut self, data: &[u8]) -> Result<(), JsValue> {
        self.aha =
            Some(aha::Aha::new(&self.device, &self.queue, self.config.format, data).map_err(js)?);
        Ok(())
    }
    pub fn load_live(&mut self, data: &[u8]) -> Result<(), JsValue> {
        self.live = Some(live::Live::new(&self.device, &self.queue, data).map_err(js)?);
        Ok(())
    }
    pub fn select(&mut self, live: bool) {
        if self.use_live != live
            && let Some(aha) = &mut self.aha
        {
            aha.hair.reset();
        }
        self.use_live = live;
    }
    pub fn frame(
        &mut self,
        now: f64,
        face: JsValue,
        speech: JsValue,
        zoom: f32,
    ) -> Result<bool, JsValue> {
        let pose = serde_wasm_bindgen::from_value::<AvatarFrame>(face)
            .map_err(js)?
            .mix(now, serde_wasm_bindgen::from_value(speech).map_err(js)?);
        let dt = ((pose.time - self.last) * 0.001).clamp(0., 0.1) as f32;
        self.last = pose.time;
        if (self.use_live && self.live.is_none()) || (!self.use_live && self.aha.is_none()) {
            return Ok(false);
        }
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            CurrentSurfaceTexture::Lost | CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(false),
            _ => return Err(js("GPU surface unavailable")),
        };
        let target = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let depth = if self.use_live {
            self.live
                .as_mut()
                .unwrap()
                .prepare(&pose, dt, zoom, &mut encoder);
            None
        } else {
            let aha = self.aha.as_mut().unwrap();
            aha.prepare(&pose, zoom, &self.queue);
            Some(RenderPassDepthStencilAttachment {
                view: &aha.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            })
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color {
                        r: 0.10,
                        g: 0.13,
                        b: 0.21,
                        a: 1.,
                    }),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: depth,
            ..Default::default()
        });
        if self.use_live {
            self.live
                .as_ref()
                .unwrap()
                .renderer
                .render(&mut pass, self.config.format);
        } else {
            self.aha.as_ref().unwrap().draw(&mut pass);
        }
        drop(pass);
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(true)
    }
}
