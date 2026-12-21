use super::{Background, Layer, Scene, Transition};
use std::collections::BTreeMap;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d as Context, HtmlCanvasElement as Canvas, ImageBitmap};

pub(super) fn surface() -> Result<Canvas, JsValue> {
    let canvas: Canvas = leptos::prelude::document()
        .create_element("canvas")?
        .dyn_into()?;
    canvas.set_width(1280);
    canvas.set_height(720);
    Ok(canvas)
}
fn context(canvas: &Canvas) -> Result<Context, JsValue> {
    Ok(canvas
        .get_context("2d")?
        .ok_or("Canvas 2D unavailable")?
        .dyn_into()?)
}
fn sky() -> Result<Canvas, JsValue> {
    let canvas = surface()?;
    let ctx = context(&canvas)?;
    let gradient = ctx.create_linear_gradient(0., 0., 0., 720.);
    gradient.add_color_stop(0., "#282850")?;
    gradient.add_color_stop(0.54, "#655180")?;
    gradient.add_color_stop(1., "#ec918a")?;
    ctx.set_fill_style_canvas_gradient(&gradient);
    ctx.fill_rect(0., 0., 1280., 720.);
    let glow = ctx.create_radial_gradient(987., 228., 36., 987., 228., 350.)?;
    glow.add_color_stop(0., "#ffd8ba40")?;
    glow.add_color_stop(1., "#ffd8ba00")?;
    ctx.set_fill_style_canvas_gradient(&glow);
    ctx.fill_rect(0., 0., 1280., 720.);
    ctx.set_fill_style_str("#ffe4c6");
    ctx.begin_path();
    ctx.arc(996., 204., 86., -0.25, 4.35)?;
    ctx.arc_with_anticlockwise(1030., 166., 83., 3.67, 0.2, true)?;
    ctx.fill();
    let mut seed = 177_u64;
    let mut rand = || {
        seed = seed * 16807 % 2147483647;
        seed as f64 / 2147483647.
    };
    for i in 0..160 {
        let (x, y) = (rand() * 1280., rand() * 480.);
        let r = if i % 13 == 0 {
            5. + rand() * 6.
        } else {
            rand() * 2.5
        };
        ctx.set_global_alpha(0.4 + rand() * 0.6);
        ctx.begin_path();
        ctx.move_to(x, y - r);
        for (a, b) in [(0.72, 0.), (0., 1.), (-0.72, 0.), (0., -1.)] {
            ctx.quadratic_curve_to(x, y, x + r * a, y + r * b);
        }
        ctx.fill();
    }
    ctx.set_global_alpha(1.);
    for (base, color) in [
        (555., "#78557977"),
        (612., "#593f6777"),
        (688., "#372e55aa"),
    ] {
        ctx.set_fill_style_str(color);
        ctx.begin_path();
        ctx.move_to(0., 720.);
        for x in 0..=14 {
            ctx.line_to(x as f64 * 100., base - rand() * 100.);
        }
        ctx.line_to(1280., 720.);
        ctx.fill();
    }
    Ok(canvas)
}

// Neither device video nor UI elements can become program sources.
pub(super) struct Program {
    pub avatar: Canvas,
    stage: Canvas,
    ctx: Context,
    sky: Canvas,
    snapshot: Canvas,
    transition: Option<f64>,
    pub images: BTreeMap<String, ImageBitmap>,
}
impl Program {
    pub fn new(stage: Canvas) -> Result<Self, JsValue> {
        Ok(Self {
            avatar: surface()?,
            ctx: context(&stage)?,
            stage,
            sky: sky()?,
            snapshot: surface()?,
            transition: None,
            images: BTreeMap::new(),
        })
    }
    pub fn transition(&mut self, kind: Transition) -> Result<(), JsValue> {
        self.transition = None;
        if kind == Transition::Fade {
            let snapshot = context(&self.snapshot)?;
            snapshot.set_global_composite_operation("copy")?;
            snapshot.draw_image_with_html_canvas_element(&self.stage, 0., 0.)?;
            self.transition = leptos::prelude::window()
                .performance()
                .map(|perf| perf.now());
        }
        Ok(())
    }
    fn layer(&self, layer: &Layer) -> Result<(), JsValue> {
        let Some(image) = self.images.get(&layer.asset).filter(|_| layer.visible) else {
            return Ok(());
        };
        let (w, h) = (image.width() as f64, image.height() as f64);
        let size = layer.scale * (1280. / w).min(720. / h);
        let ctx = &self.ctx;
        ctx.save();
        ctx.translate(640. + 12.8 * layer.x, 360. + 7.2 * layer.y)?;
        ctx.rotate(layer.rotation.to_radians())?;
        ctx.scale(size, size)?;
        ctx.set_global_alpha(layer.opacity);
        ctx.draw_image_with_image_bitmap(image, -w / 2., -h / 2.)?;
        ctx.restore();
        Ok(())
    }
    pub fn paint(&mut self, scene: &Scene, now: f64) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.clear_rect(0., 0., 1280., 720.);
        match scene.background {
            Background::Studio => ctx.draw_image_with_html_canvas_element(&self.sky, 0., 0.)?,
            Background::Transparent => (),
            Background::Image
                if scene
                    .image
                    .as_ref()
                    .is_some_and(|key| self.images.contains_key(key)) =>
            {
                let image = &self.images[scene.image.as_ref().unwrap()];
                let (w, h) = (image.width() as f64, image.height() as f64);
                let size = (1280. / w).max(720. / h);
                ctx.draw_image_with_image_bitmap_and_dw_and_dh(
                    image,
                    (1280. - w * size) / 2.,
                    (720. - h * size) / 2.,
                    w * size,
                    h * size,
                )?;
            }
            _ => {
                ctx.set_fill_style_str(if scene.background == Background::Chroma {
                    "#00ff00"
                } else {
                    &scene.color
                });
                ctx.fill_rect(0., 0., 1280., 720.);
            }
        }
        for layer in scene.props.iter().filter(|p| p.behind) {
            self.layer(layer)?;
        }
        ctx.draw_image_with_html_canvas_element(
            &self.avatar,
            (12.8 * scene.x).round(),
            (7.2 * scene.y).round(),
        )?;
        for layer in scene.props.iter().filter(|p| !p.behind) {
            self.layer(layer)?;
        }
        if let Some(since) = self.transition {
            let progress = ((now - since) / 400.).clamp(0., 1.);
            if progress >= 1. {
                self.transition = None;
            } else {
                // Premultiplied crossfade also works when either side has alpha.
                ctx.save();
                ctx.set_global_composite_operation("destination-in")?;
                ctx.set_global_alpha(progress);
                ctx.set_fill_style_str("#fff");
                ctx.fill_rect(0., 0., 1280., 720.);
                ctx.set_global_composite_operation("lighter")?;
                ctx.set_global_alpha(1. - progress);
                ctx.draw_image_with_html_canvas_element(&self.snapshot, 0., 0.)?;
                ctx.restore();
            }
        }
        Ok(())
    }
}
impl Drop for Program {
    fn drop(&mut self) {
        for image in self.images.values() {
            image.close();
        }
    }
}
