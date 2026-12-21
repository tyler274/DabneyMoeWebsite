//! Local input controls. Neither devices, permission grants nor audio samples
//! are part of the project. The codec owns the verified recording lifecycle.
#[cfg(target_arch = "wasm32")]
use {leptos::prelude::*, std::cell::RefCell, wasm_bindgen::prelude::*};

fn permitted(id: &str, label: &str, call: bool) -> bool {
    if matches!(id, "" | "default" | "communications") || label.trim().is_empty() {
        return false;
    }
    if call {
        let label = label.trim().to_ascii_lowercase();
        !label.starts_with("nihilux_") && !label.contains("dabney vtuber mic")
    } else {
        label
            .strip_prefix("nihilux_")
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
    }
}

#[derive(Default, serde::Serialize)]
struct Mouth {
    active: bool,
    open: f64,
    form: f64,
    #[serde(skip)]
    last: f64,
}
impl Mouth {
    fn sample(&mut self, now: f64, wave: &[f32], hz: f64, spectrum: impl FnOnce() -> [f32; 512]) {
        let rms =
            (wave.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / wave.len() as f64).sqrt();
        // Keep quiet consonants while ignoring the noise floor of a virtual mic.
        let target = ((rms - 0.008) * 10.).clamp(0., 1.).sqrt();
        let (mut low, mut high) = (0., 0.);
        if target > 0. {
            for (i, db) in spectrum().into_iter().enumerate() {
                let frequency = i as f64 * hz;
                if (200.0..3500.).contains(&frequency) {
                    let power = 10f64.powf(f64::from(db) / 10.);
                    if frequency < 900. {
                        low += power;
                    } else {
                        high += power;
                    }
                }
            }
        }
        let shape = (high - low) / (high + low + 1e-10);
        let dt = (now - self.last).max(0.);
        self.last = now;
        let tau = if target > self.open { 15. } else { 60. };
        self.open += (target - self.open) * (1. - (-dt / tau).exp());
        self.form += (shape - self.form) * (1. - (-dt / 45.).exp());
        self.active = self.open >= 0.01;
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub enum AudioPhase {
    Idle,
    Pending,
    Live,
    Starting,
    Recording,
    Finishing,
    Replay,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
struct Panel {
    call: RwSignal<bool>,
    consent: RwSignal<bool>,
    phase: RwSignal<AudioPhase>,
    selected: RwSignal<bool>,
    take: RwSignal<bool>,
    action: StoredValue<js_sys::Function, LocalStorage>,
}
#[cfg(target_arch = "wasm32")]
impl Panel {
    fn send(self, action: &str) {
        let _ = self
            .action
            .get_value()
            .call1(&JsValue::NULL, &action.into());
    }
    fn route(self, call: bool) {
        if self.phase.get_untracked() == AudioPhase::Idle {
            self.call.set(call);
            self.selected.set(false);
            self.consent.set(false);
            self.send("route");
        }
    }
    fn can_record(self) -> bool {
        self.phase.get() == AudioPhase::Live && (!self.call.get() || self.consent.get())
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct AudioControls {
    _mount: Box<dyn std::any::Any>,
    panel: Panel,
    analyser: RefCell<Option<(web_sys::AnalyserNode, Mouth)>>,
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl AudioControls {
    pub fn permits(&self, id: &str, label: &str) -> bool {
        permitted(id, label, self.panel.call.get_untracked())
    }
    pub fn is_call(&self) -> bool {
        self.panel.call.get_untracked()
    }
    pub fn can_record(&self) -> bool {
        untrack(|| self.panel.can_record())
    }
    pub fn update(&self, phase: AudioPhase, take: bool, selected: bool) {
        if phase != AudioPhase::Live {
            self.panel.consent.set(false);
        }
        self.panel.phase.set(phase);
        self.panel.take.set(take);
        self.panel.selected.set(selected);
    }
    pub fn listen(&self, source: &web_sys::AudioNode) -> Result<(), JsValue> {
        let analyser = source.context().create_analyser()?;
        analyser.set_fft_size(1024);
        analyser.set_smoothing_time_constant(0.);
        source.connect_with_audio_node(&analyser)?;
        self.analyser.replace(Some((analyser, Mouth::default())));
        Ok(())
    }
    pub fn silence(&self) {
        self.analyser.take();
    }
    pub fn sample(&self, now: f64) -> Result<JsValue, JsValue> {
        let mut state = self.analyser.borrow_mut();
        let Some((analyser, mouth)) = state.as_mut() else {
            return Ok(JsValue::NULL);
        };
        let mut wave = [0.; 1024];
        analyser.get_float_time_domain_data(&mut wave);
        mouth.sample(
            now,
            &wave,
            f64::from(analyser.context().sample_rate()) / 1024.,
            || {
                let mut bins = [0.; 512];
                analyser.get_float_frequency_data(&mut bins);
                bins
            },
        );
        if mouth.active {
            Ok(serde_wasm_bindgen::to_value(mouth)?)
        } else {
            Ok(JsValue::NULL)
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn mount_audio(
    root: web_sys::HtmlElement,
    action: js_sys::Function,
    devices: bool,
) -> AudioControls {
    use AudioPhase::*;
    root.set_text_content(None);
    let slot = std::rc::Rc::new(std::cell::Cell::new(None));
    let out = slot.clone();
    let mount = leptos::mount::mount_to(root, move || {
        let call = RwSignal::new(false);
        let phase = RwSignal::new(Idle);
        let consent = RwSignal::new(false);
        let panel = Panel {
            call,
            phase,
            consent,
            selected: RwSignal::new(false),
            take: RwSignal::new(false),
            action: StoredValue::new_local(action),
        };
        out.set(Some(panel));
        let busy = move || phase.get() != Idle;
        let no_mic = move || !matches!(phase.get(), Live | Starting | Recording);
        let no_devices = move || !devices || busy();
        view! {
            <div class="row"><h2>"Audio input"</h2><meter id="input-level" aria-label="Speech level" min="0" max="1" value="0"></meter></div>
            <div class="pair" role="group" aria-label="Audio route">
              <button id="converted-route" disabled=busy on:click=move |_|panel.route(false) aria-pressed=move ||(!call.get()).to_string()>"Converted"</button>
              <button id="call-route" disabled=busy on:click=move |_|panel.route(true) aria-pressed=move ||call.get().to_string()>"Call Audio"</button>
            </div>
            <details id="voice-help" hidden=call><summary>"Connect Voice Lab"</summary>
              <p>"In the local MeanVC2 helper, keep your authorized reference at "<code>"private/target.wav"</code>". Run "<code>"./lab sources"</code>", then "<code>"./lab mic SOURCE"</code>". Stopping input does not stop the helper."</p>
              <p>"Only a selected nihilux source can drive this route. Mouth shape estimates spectral balance, not phonemes."</p>
            </details>
            <p id="call-note" hidden=move ||!call.get()>"Unconverted microphone. Its audio drives the avatar, monitoring and any enabled output."</p>
            <button type="button" id="list-mics" disabled=no_devices on:click=move |_|panel.send("list")>"List microphones"</button>
            <button type="button" id="allow-labels" hidden disabled=no_devices on:click=move |_|panel.send("allow")>"Briefly open default mic to reveal names"</button>
            <label><span id="mic-label">{move ||if call.get(){"Call microphone"}else{"Converted microphone"}}</span>
              <select id="converted-mic" disabled=busy on:change=move |e|panel.selected.set(!event_target_value(&e).is_empty())></select></label>
            <div class="pair"><button type="button" id="connect-mic" disabled=move ||busy()||!panel.selected.get() on:click=move |_|panel.send("connect")>"Connect mic"</button>
            <button type="button" id="disconnect-mic" disabled=no_mic on:click=move |_|panel.send("disconnect")>"Stop mic"</button></div>
            <label><input type="checkbox" id="monitor-mic" disabled=no_mic on:change=move |_|panel.send("monitor")/>" Monitor with headphones"</label>
            <div class="row"><h2>"Local take"</h2><output id="take-state">{move ||match phase.get(){
                Starting=>"Starting", Recording=>"Recording", Finishing=>"Finishing", Replay=>"Replay", _ if panel.take.get()=>"Take ready", _=>"Idle"
            }}</output></div>
            <label id="consent-row" hidden=move ||!call.get()><input type="checkbox" autocomplete="off" id="record-consent" disabled=move ||phase.get()!=Live
               prop:checked=consent on:change=move |e|consent.set(phase.get_untracked()==Live && event_target_checked(&e))/>" Record my unconverted voice in this video and FLAC"</label>
            <div class="pair"><button type="button" id="record-take" disabled=move ||!panel.can_record()
              on:click=move |_|if untrack(||panel.can_record()){panel.send("record")}>"Record + FLAC"</button>
            <button type="button" id="finish-take" disabled=move ||phase.get()!=Recording on:click=move |_|panel.send("finish")>"Stop recording"</button></div>
            <div id="take" hidden=move ||!panel.take.get()>
              <a download="aha.flac">"Download FLAC"</a><a download="aha.webm">"Download video"</a>
              <button type="button" id="replay-take" disabled=busy on:click=move |_|panel.send("replay")>"Replay voice on avatar"</button>
              <button type="button" id="stop-replay" disabled=move ||phase.get()!=Replay on:click=move |_|panel.send("stop")>"Stop replay"</button>
              <video controls playsinline preload="metadata" hidden=busy></video>
            </div>
        }
    });
    AudioControls {
        _mount: Box::new(mount),
        panel: slot.get().unwrap(),
        analyser: RefCell::new(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{Mouth, permitted};
    #[test]
    fn routes_never_overlap_or_accept_implicit_devices() {
        for id in ["", "default", "communications"] {
            assert!(!permitted(id, "nihilux_123", false));
            assert!(!permitted(id, "Synthetic mic", true));
        }
        for label in [
            "nihilux_",
            "nihilux_42x",
            "NIHILUX_13",
            "nihilux_3\n",
            "Dabney VTuber Mic",
            "Monitor of Dabney VTuber Mic",
            "",
        ] {
            assert!(!permitted("chosen", label, false));
            assert!(!permitted("chosen", label, true));
        }
        assert!(permitted("chosen", "nihilux_123", false));
        assert!(!permitted("chosen", "nihilux_123", true));
        assert!(!permitted("chosen", "Synthetic mic", false));
        assert!(permitted("chosen", "Synthetic mic", true));
    }
    #[test]
    fn speech_uses_spectral_balance_and_decays_to_silence() {
        let mut mouth = Mouth::default();
        let bins = |index| {
            let mut db = [f32::NEG_INFINITY; 512];
            db[index] = -8.;
            db
        };
        mouth.sample(100., &[0.18; 1024], 48., || bins(10));
        assert!(mouth.active && mouth.open > 0.9 && mouth.form < -0.7);
        mouth.sample(250., &[0.18; 1024], 48., || bins(40));
        assert!(mouth.form > 0.7);
        mouth.sample(600., &[0.005; 1024], 48., || unreachable!());
        assert!(!mouth.active);
    }
}
