use super::{callback, error, host, invoke, property, report};
use js_sys::{Array, ArrayBuffer, Object, Reflect, Uint8Array};
use leptos::prelude::*;
use serde::Deserialize;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AudioContext, AudioContextOptions, AudioWorkletNode, CanvasRenderingContext2d,
    HtmlCanvasElement, MediaStream, MediaStreamAudioSourceNode, MessageEvent, MessagePort,
};

#[derive(Clone, Deserialize)]
struct Loopback {
    id: String,
    name: String,
}

fn input() -> Option<MediaStream> {
    let stream = callback("getAudioStream", &JsValue::UNDEFINED)
        .ok()?
        .dyn_into::<MediaStream>()
        .ok()?;
    let tracks = stream.get_audio_tracks();
    let track = tracks.get(0);
    let label = property(&track, "label")
        .ok()?
        .as_string()?
        .to_ascii_lowercase();
    (tracks.length() == 1
        && !label.contains("dabney vtuber mic")
        && !label.contains("dabney.vtuber.mic")
        && property(&track, "readyState").ok()?.as_string()?.as_str() == "live")
        .then_some(stream)
}

#[derive(Clone, Copy)]
struct Controls {
    current: StoredValue<Option<Session>, LocalStorage>,
    active: RwSignal<bool>,
    status: RwSignal<String>,
    generation: RwSignal<u32>,
}

impl Controls {
    fn stop(self, message: &str) {
        self.generation
            .try_update(|generation| *generation = generation.wrapping_add(1));
        self.current.try_update_value(|current| *current = None);
        self.active.try_set(false);
        self.status.try_set(message.to_string());
    }

    fn valid(self, token: u32) -> bool {
        self.generation.try_get_untracked() == Some(token)
    }

    fn fail(self, token: u32, message: &str) {
        if self.valid(token) {
            self.stop(message);
            report(message);
        }
    }

    async fn start(self, token: u32, camera: String, mic: bool) -> Result<(), String> {
        let mut session = Session::default();
        let video = (camera != "off")
            .then(Video::new)
            .transpose()
            .map_err(error)?;
        if mic {
            let stream =
                input().ok_or("Select a live input first. The studio mic cannot feed itself.")?;
            let options = AudioContextOptions::new();
            options.set_sample_rate(48000.);
            let context = AudioContext::new_with_context_options(&options).map_err(error)?;
            session.context = Some(context.clone());
            if context.sample_rate() != 48000. {
                return Err("A 48 kHz audio context is required".into());
            }
            let resumed = context.resume().map_err(error)?;
            let module = context
                .audio_worklet()
                .map_err(error)?
                .add_module("./desktop-audio.js")
                .map_err(error)?;
            JsFuture::from(resumed).await.map_err(error)?;
            JsFuture::from(module).await.map_err(error)?;
            if !self.valid(token) {
                return Ok(());
            }
            session.source = Some(context.create_media_stream_source(&stream).map_err(error)?);
            session.tap = Some(AudioWorkletNode::new(&context, "studio-tap").map_err(error)?);
        }
        let args = Object::new();
        Reflect::set(&args, &"camera".into(), &camera.as_str().into()).map_err(error)?;
        Reflect::set(&args, &"mic".into(), &mic.into()).map_err(error)?;
        let id = invoke("studio_start", args)
            .await?
            .as_f64()
            .ok_or("Missing output session")? as u32;
        session.id = Some(id);
        if !self.valid(token) {
            return Ok(());
        }
        if let Some(video) = video {
            let pending = Rc::new(Cell::new(false));
            let last = Cell::new(0.);
            let tick = Closure::wrap(Box::new(move |now: f64| {
                if !self.valid(token) {
                    return;
                }
                if !pending.get() && now - last.get() >= 32. {
                    last.set(now);
                    let packet = match video.capture(id) {
                        Ok(data) => data,
                        Err(e) => {
                            self.fail(token, &error(e));
                            return;
                        }
                    };
                    pending.set(true);
                    let busy = pending.clone();
                    spawn_local(async move {
                        if let Err(e) = invoke("studio_video", packet.into()).await {
                            self.fail(token, &e);
                        }
                        busy.set(false);
                    });
                }
                self.current.try_update_value(|s| {
                    if let Some(s) = s {
                        s.schedule();
                    }
                });
            }) as Box<dyn FnMut(f64)>);
            session.tick = Some(tick);
            session.schedule();
        }
        if let (Some(source), Some(tap)) = (&session.source, &session.tap) {
            let port = tap.port().map_err(error)?;
            let recycle = port.clone();
            let send = Closure::wrap(Box::new(move |event: MessageEvent| {
                if !self.valid(token) {
                    return;
                }
                let Ok(packet) = event.data().dyn_into::<ArrayBuffer>() else {
                    return;
                };
                if packet.byte_length() != 4 + 960 * 4 {
                    return;
                }
                Uint8Array::new(&packet)
                    .subarray(0, 4)
                    .copy_from(&id.to_le_bytes());
                let recycle = recycle.clone();
                spawn_local(async move {
                    if let Err(e) = invoke("studio_audio", packet.clone().into()).await {
                        self.fail(token, &e);
                    } else if self.valid(token) {
                        let _ =
                            recycle.post_message_with_transferable(&packet, &Array::of1(&packet));
                    }
                });
            }) as Box<dyn FnMut(MessageEvent)>);
            port.set_onmessage(Some(send.as_ref().unchecked_ref()));
            session.port = Some(port);
            session.send = Some(send);
            // The worklet writes no speaker samples; there is no monitor path.
            source.connect_with_audio_node(tap).map_err(error)?;
            tap.connect_with_audio_node(&session.context.as_ref().unwrap().destination())
                .map_err(error)?;
        }
        self.current.set_value(Some(session));
        let mut live = vec![];
        if camera == "pipewire" {
            live.push("Dabney VTuber Camera");
        } else if camera != "off" {
            live.push(&camera);
        }
        if mic {
            live.push("Dabney VTuber Mic");
        }
        self.status.set(format!("Live: {}", live.join(" + ")));
        Ok(())
    }
}

struct Video {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    packet: Uint8Array,
}

impl Video {
    fn new() -> Result<Self, JsValue> {
        let canvas = host("canvas")?.dyn_into::<HtmlCanvasElement>()?;
        let readback = document()
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        readback.set_width(1280);
        readback.set_height(720);
        let options = Object::new();
        Reflect::set(&options, &"willReadFrequently".into(), &JsValue::TRUE)?;
        let context = readback
            .get_context_with_context_options("2d", &options)?
            .ok_or("Canvas unavailable")?
            .dyn_into()?;
        Ok(Self {
            canvas,
            context,
            packet: Uint8Array::new_with_length(4 + 1280 * 720 * 4),
        })
    }

    fn capture(&self, id: u32) -> Result<ArrayBuffer, JsValue> {
        self.context.clear_rect(0., 0., 1280., 720.);
        self.context
            .draw_image_with_html_canvas_element_and_dw_and_dh(&self.canvas, 0., 0., 1280., 720.)?;
        let image = self.context.get_image_data(0., 0., 1280., 720.)?;
        // Keep the readback in JS typed-array memory, not a second WASM Vec.
        self.packet.subarray(0, 4).copy_from(&id.to_le_bytes());
        self.packet.set(&property(&image, "data")?, 4);
        Ok(self.packet.buffer())
    }
}

#[derive(Default)]
struct Session {
    id: Option<u32>,
    frame: Option<i32>,
    tick: Option<Closure<dyn FnMut(f64)>>,
    context: Option<AudioContext>,
    source: Option<MediaStreamAudioSourceNode>,
    tap: Option<AudioWorkletNode>,
    port: Option<MessagePort>,
    send: Option<Closure<dyn FnMut(MessageEvent)>>,
}

impl Session {
    fn schedule(&mut self) {
        if let Some(tick) = &self.tick {
            self.frame = window()
                .request_animation_frame(tick.as_ref().unchecked_ref())
                .ok();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(frame) = self.frame {
            let _ = window().cancel_animation_frame(frame);
        }
        if let Some(port) = &self.port {
            port.set_onmessage(None);
            port.close();
        }
        if let Some(source) = &self.source {
            let _ = source.disconnect();
        }
        if let Some(tap) = &self.tap {
            let _ = tap.disconnect();
        }
        if let Some(context) = &self.context {
            let _ = context.close();
        }
        if let Some(id) = self.id {
            spawn_local(async move {
                let args = Object::new();
                let _ = Reflect::set(&args, &"session".into(), &id.into());
                let _ = invoke("studio_stop", args).await;
            });
        }
    }
}

#[component]
pub(super) fn Broadcast() -> impl IntoView {
    let camera = RwSignal::new(String::from("pipewire"));
    let devices = RwSignal::new(Vec::<Loopback>::new());
    let mic = RwSignal::new(false);
    let available = RwSignal::new(input().is_some());
    let controls = Controls {
        current: StoredValue::new_local(None),
        active: RwSignal::new(false),
        status: RwSignal::new(String::from("Output off")),
        generation: RwSignal::new(0),
    };
    let active = controls.active;
    let listener = Closure::wrap(Box::new(move || {
        if mic.get_untracked() && active.get_untracked() {
            controls.stop("Audio route changed. Start output again.");
        }
        mic.set(false);
        available.set(input().is_some());
    }) as Box<dyn FnMut()>);
    let _ = document()
        .add_event_listener_with_callback("studio-audio-change", listener.as_ref().unchecked_ref());
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        listener.try_with_value(|listener| {
            let _ = document().remove_event_listener_with_callback(
                "studio-audio-change",
                listener.as_ref().unchecked_ref(),
            );
        });
    });
    let refresh = move || {
        spawn_local(async move {
            match invoke("studio_loopbacks", Object::new())
                .await
                .and_then(|v| {
                    serde_wasm_bindgen::from_value::<Vec<Loopback>>(v).map_err(|e| e.to_string())
                }) {
                Ok(items) => {
                    devices.try_set(items);
                }
                Err(e) => {
                    controls.status.try_set(e);
                }
            }
        })
    };
    refresh();
    let start = move |_| {
        if active.get_untracked() {
            return;
        }
        let token = controls.generation.get_untracked();
        let route = camera.get_untracked();
        let audio = mic.get_untracked();
        active.set(true);
        controls.status.set("Starting output...".into());
        spawn_local(async move {
            if let Err(message) = controls.start(token, route, audio).await {
                controls.fail(token, &message);
            }
        });
    };
    view! {
        <section>
            <h2>"Linux output"</h2>
            <label>"Program camera"
                <select id="studio-camera" disabled=move || active.get() on:change=move |ev| camera.set(event_target_value(&ev))>
                    <option value="pipewire">"Dabney VTuber Camera (PipeWire)"</option>
                    <option value="off">"Off"</option>
                    {move || devices.get().into_iter().map(|device| view! {
                        <option value=device.id.clone()>{format!("{} (/dev/{})", device.name, device.id)}</option>
                    }).collect_view()}
                </select>
            </label>
            <button type="button" disabled=move || active.get() on:click=move |_| { camera.set("pipewire".into()); refresh(); }>"Refresh loopbacks"</button>
            <label><input id="studio-mic" type="checkbox" prop:checked=move || mic.get()
                disabled=move || active.get() || !available.get() on:change=move |ev| mic.set(event_target_checked(&ev)) />
                " Publish selected audio as Dabney VTuber Mic"
            </label>
            <div class="pair">
                <button type="button" id="studio-start" on:click=start disabled=move || active.get() || (camera.get() == "off" && !mic.get())>"Start output"</button>
                <button type="button" id="studio-stop" disabled=move || !active.get() on:click=move |_| controls.stop("Output off")>"Stop output"</button>
            </div>
            <p id="studio-output-status" role="status">{move || controls.status.get()}</p>
        </section>
    }
}
