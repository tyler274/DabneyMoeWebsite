use super::{Timeline, landmarks};
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn js(value: &impl Serialize) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(Into::into)
}

#[wasm_bindgen]
pub fn tracking_unpack(
    matrix: &[f32],
    categories: JsValue,
    landmarks: JsValue,
) -> Result<JsValue, JsValue> {
    // Treat invalid detector results independently, so one cannot suppress the other.
    let scores: Vec<landmarks::Score> =
        serde_wasm_bindgen::from_value(categories).unwrap_or_default();
    let points: Vec<landmarks::Landmark> =
        serde_wasm_bindgen::from_value(landmarks).unwrap_or_default();
    js(&landmarks::unpack(matrix, &scores, &points))
}

#[wasm_bindgen]
#[derive(Default)]
pub struct TrackingTimeline(Timeline);

#[wasm_bindgen]
impl TrackingTimeline {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, time: f64, pose: JsValue) -> Result<(), JsValue> {
        self.0.push(time, serde_wasm_bindgen::from_value(pose)?);
        Ok(())
    }

    pub fn calibrate(&mut self, now: f64) -> bool {
        self.0.calibrate(now)
    }

    pub fn sample(&mut self, now: f64, delay: f64) -> Result<JsValue, JsValue> {
        js(&self.0.sample(now, delay))
    }
}
