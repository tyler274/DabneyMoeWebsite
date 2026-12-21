use super::{AvatarFrame, aha, cubism, live, model, render};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::prelude::*;
use wgpu::*;

#[derive(Debug)]
struct BrowserDisplay;
impl rwh::HasDisplayHandle for BrowserDisplay {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Ok(rwh::DisplayHandle::web())
    }
}

enum Avatar {
    Aha(Box<aha::Aha>),
    Cubism(Box<live::Live>),
    Vrm(Box<render::Render>),
    Glb(Box<render::Render>),
}
impl Avatar {
    fn reset(&mut self) {
        match self {
            Self::Aha(a) => a.reset(),
            Self::Cubism(l) => l.playback.reset(),
            Self::Vrm(r) | Self::Glb(r) => r.model.rig.reset(),
        }
    }
    fn info(&self) -> Value {
        match self {
            Self::Aha(_) => json!({"kind":"aha","name":"Aha 3D","profile":{}}),
            Self::Cubism(l) => l.playback.info(),
            Self::Vrm(r) | Self::Glb(r) => r.model.info(),
        }
    }
}
struct Renderer {
    gl: Option<web_sys::WebGl2RenderingContext>,
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    models: BTreeMap<String, Avatar>,
    active: String,
    last: Option<f64>,
    transparent: bool,
}
impl Renderer {
    // After context loss WebGL returns null from createBuffer. wgpu treats
    // this as an allocation failure and panics, even for a tiny buffer.
    fn check_context(&self) -> Result<(), JsValue> {
        if self.gl.as_ref().is_some_and(|gl| gl.is_context_lost()) {
            return Err(js("WebGL2 context lost. Reload the studio to reconnect."));
        }
        Ok(())
    }
    fn check_id(&self, id: &str) -> Result<(), JsValue> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(js("Invalid avatar ID"));
        }
        if self.models.len() >= 8 && !self.models.contains_key(id) && id != "aha" {
            return Err(js("Remove an imported model before adding another"));
        }
        Ok(())
    }
    fn insert(&mut self, id: &str, model: Avatar) {
        self.models.insert(id.to_owned(), model);
        if self.active == id {
            self.last = None;
        }
    }
}

#[derive(Clone)]
#[wasm_bindgen]
pub struct Studio(Rc<RefCell<Renderer>>);
pub(super) fn js(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}
impl Studio {
    pub(super) fn active(&self) -> String {
        self.0.borrow().active.clone()
    }
    pub(super) fn entries(&self) -> Vec<(String, String)> {
        self.0
            .borrow()
            .models
            .iter()
            .map(|(id, m)| {
                let name = match m {
                    Avatar::Aha(_) => "Aha 3D",
                    Avatar::Cubism(_) => "Cubism",
                    Avatar::Vrm(_) => "VRM",
                    Avatar::Glb(_) => "GLB",
                };
                (id.clone(), name.to_string())
            })
            .collect()
    }
    pub(super) fn info(&self, id: &str) -> Result<Value, JsValue> {
        self.0
            .borrow()
            .models
            .get(id)
            .map(Avatar::info)
            .ok_or_else(|| js("Avatar is not loaded"))
    }
}
#[wasm_bindgen]
impl Studio {
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<Studio, JsValue> {
        let instance = util::new_instance_with_webgpu_detection(
            InstanceDescriptor::new_with_display_handle(Box::new(BrowserDisplay)),
        )
        .await;
        let surface = instance
            .create_surface(SurfaceTarget::Canvas(canvas.clone()))
            .map_err(js)?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(js)?;
        let gl = if adapter.get_info().backend == Backend::Gl {
            Some(
                canvas
                    .get_context("webgl2")?
                    .ok_or_else(|| js("WebGL2 unavailable"))?
                    .dyn_into::<web_sys::WebGl2RenderingContext>()?,
            )
        } else {
            None
        };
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
        let caps = surface.get_capabilities(&adapter);
        config.format = caps
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
            .unwrap_or(config.format);
        // wgpu 29's browser WebGPU backend accepts premultiplied canvas alpha
        // but reports only Opaque. WebGL2 must keep its advertised mode.
        if adapter.get_info().backend == Backend::BrowserWebGpu
            || caps
                .alpha_modes
                .contains(&CompositeAlphaMode::PreMultiplied)
        {
            config.alpha_mode = CompositeAlphaMode::PreMultiplied;
        }
        surface.configure(&device, &config);
        Ok(Self(Rc::new(RefCell::new(Renderer {
            gl,
            surface,
            device,
            queue,
            config,
            models: BTreeMap::new(),
            active: "aha".into(),
            last: None,
            transparent: false,
        }))))
    }
    pub fn set_transparent(&self, enabled: bool) {
        self.0.borrow_mut().transparent = enabled;
    }
    pub fn load_aha(&self, data: &[u8]) -> Result<(), JsValue> {
        let mut r = self.0.borrow_mut();
        r.check_context()?;
        let aha = aha::Aha::new(&r.device, &r.queue, r.config.format, data).map_err(js)?;
        r.insert("aha", Avatar::Aha(Box::new(aha)));
        Ok(())
    }
    pub fn live_models(&self, bytes: &[u8]) -> Result<String, JsValue> {
        serde_json::to_string(&cubism::models(bytes).map_err(js)?).map_err(js)
    }
    pub fn load_live(&self, data: &[u8]) -> Result<(), JsValue> {
        self.load_live_model("live", data, "")
    }
    pub fn load_live_model(&self, id: &str, data: &[u8], path: &str) -> Result<(), JsValue> {
        let mut r = self.0.borrow_mut();
        r.check_context()?;
        r.check_id(id)?;
        if id == "aha" {
            return Err(js("Reserved avatar ID"));
        }
        let mut model = live::Live::new(&r.device, &r.queue, data, path).map_err(js)?;
        let mut encoder = r.device.create_command_encoder(&Default::default());
        model.prepare(&AvatarFrame::default(), 0., 1., &mut encoder);
        r.queue.submit([encoder.finish()]);
        r.insert(id, Avatar::Cubism(Box::new(model)));
        Ok(())
    }
    pub fn load_3d(&self, id: &str, data: &[u8], require_vrm: bool) -> Result<(), JsValue> {
        let mut r = self.0.borrow_mut();
        r.check_context()?;
        r.check_id(id)?;
        if matches!(id, "aha" | "live") {
            return Err(js("Reserved avatar ID"));
        }
        let model = model::Model::load(
            data,
            require_vrm,
            r.device.limits().max_texture_dimension_2d,
        )
        .map_err(js)?;
        let mut render = Box::new(render::Render::new(
            &r.device,
            &r.queue,
            r.config.format,
            model,
        ));
        render.prepare(&AvatarFrame::default(), 0., 1., &r.queue);
        r.insert(
            id,
            if render.model.vrm {
                Avatar::Vrm(render)
            } else {
                Avatar::Glb(render)
            },
        );
        Ok(())
    }
    pub fn avatar_info(&self, id: &str) -> Result<String, JsValue> {
        Ok(self.info(id)?.to_string())
    }
    pub fn set_profile(&self, id: &str, profile: &str) -> Result<(), JsValue> {
        if profile.len() > 256 * 1024 {
            return Err(js("Avatar profile exceeds 256 KiB"));
        }
        match self.0.borrow_mut().models.get_mut(id) {
            Some(Avatar::Cubism(l)) => l.playback.configure(profile).map_err(js),
            Some(Avatar::Glb(r) | Avatar::Vrm(r)) => r.model.configure(profile).map_err(js),
            _ => Err(js("No configurable avatar loaded")),
        }
    }
    pub fn play_motion(&self, id: &str, motion: &str) -> Result<(), JsValue> {
        match self.0.borrow_mut().models.get_mut(id) {
            Some(Avatar::Cubism(l)) => l.playback.play(motion).map_err(js),
            _ => Err(js("No Cubism model loaded")),
        }
    }
    pub fn select(&self, live: bool) {
        let _ = self.select_avatar(if live { "live" } else { "aha" });
    }
    pub fn select_avatar(&self, id: &str) -> Result<(), JsValue> {
        let mut r = self.0.borrow_mut();
        if !r.models.contains_key(id) {
            return Err(js("Avatar not loaded"));
        }
        if r.active != id {
            if let Some(model) = r.models.get_mut(id) {
                model.reset();
            }
            r.active = id.to_owned();
            r.last = None;
        }
        Ok(())
    }
    pub fn remove_avatar(&self, id: &str) -> Result<(), JsValue> {
        let mut r = self.0.borrow_mut();
        if id == r.active || matches!(id, "aha" | "live") {
            return Err(js("Cannot remove active or compatibility avatar"));
        }
        r.models.remove(id);
        Ok(())
    }
    pub fn frame(
        &self,
        now: f64,
        face: JsValue,
        speech: JsValue,
        zoom: f32,
    ) -> Result<bool, JsValue> {
        if !now.is_finite() || !zoom.is_finite() || zoom <= 0. {
            return Err(js("Invalid frame timing or zoom"));
        }
        let pose = serde_wasm_bindgen::from_value::<AvatarFrame>(face)
            .map_err(js)?
            .mix(now, serde_wasm_bindgen::from_value(speech).map_err(js)?);
        let mut r = self.0.borrow_mut();
        r.check_context()?;
        let Renderer {
            gl: _,
            surface,
            device,
            queue,
            config,
            models,
            active,
            last,
            transparent,
        } = &mut *r;
        let Some(model) = models.get_mut(active) else {
            return Ok(false);
        };
        let frame = match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            CurrentSurfaceTexture::Lost | CurrentSurfaceTexture::Outdated => {
                surface.configure(device, config);
                return Ok(false);
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(false),
            _ => return Err(js("GPU surface unavailable")),
        };
        let dt = match last.replace(now).map(|prev| now - prev) {
            Some(delta) if (0.0..=250.).contains(&delta) => (delta * 0.001) as f32,
            Some(_) => {
                model.reset();
                0.
            }
            None => 0.,
        };
        let target = frame.texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let depth = match model {
            Avatar::Aha(a) => {
                a.prepare(&pose, zoom, queue);
                Some(&a.depth)
            }
            Avatar::Cubism(l) => {
                l.prepare(&pose, dt, zoom, &mut encoder);
                None
            }
            Avatar::Vrm(r) | Avatar::Glb(r) => {
                r.prepare(&pose, dt, zoom, queue);
                Some(&r.depth)
            }
        };
        let clear = if *transparent {
            Color::TRANSPARENT
        } else {
            Color {
                r: 0.10,
                g: 0.13,
                b: 0.21,
                a: 1.,
            }
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(clear),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: depth.map(|view| RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        match model {
            Avatar::Aha(a) => a.draw(&mut pass),
            Avatar::Cubism(l) => l.renderer.render(&mut pass, config.format),
            Avatar::Vrm(r) | Avatar::Glb(r) => r.draw(&mut pass),
        }
        drop(pass);
        queue.submit([encoder.finish()]);
        frame.present();
        Ok(true)
    }
}
