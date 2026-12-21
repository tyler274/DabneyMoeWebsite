//! Leptos CSR controls share the renderer instance. Asset bytes are only held
//! while a user is choosing a manifest. Project state contains mappings, not files.
use super::{MAX_FILE, Studio, cubism, runtime::js};
use js_sys::{Function, Uint8Array};
use leptos::{mount::mount_to, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{CustomEvent, HtmlElement, HtmlInputElement};

const CHANGE: &str = "studio-avatar-change";
const CHANNELS: &[&str] = &[
    "ParamAngleX",
    "ParamAngleY",
    "ParamAngleZ",
    "ParamBodyAngleX",
    "ParamBodyAngleY",
    "ParamBodyAngleZ",
    "ParamArmL",
    "ParamArmR",
    "ParamElbowL",
    "ParamElbowR",
    "ParamEyeBallX",
    "ParamEyeBallY",
    "ParamEyeLOpen",
    "ParamEyeROpen",
    "ParamBrowLY",
    "ParamBrowRY",
    "ParamMouthOpenY",
    "ParamMouthForm",
    "ParamEyeLSmile",
    "ParamEyeRSmile",
];

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
struct State {
    id: String,
    profiles: BTreeMap<String, Value>,
}
struct Pending {
    bytes: Vec<u8>,
    paths: Vec<String>,
}
struct Library {
    studio: Studio,
    report: Function,
    state: RefCell<State>,
    pending: RefCell<Option<Pending>>,
    generation: Cell<u32>,
    closed: Cell<bool>,
    notifying: Cell<bool>,
    version: RwSignal<u32>,
}
#[derive(Copy, Clone)]
struct Ui(StoredValue<Rc<Library>, LocalStorage>);
impl Ui {
    fn library(self) -> Rc<Library> {
        self.0.get_value()
    }
    fn run(self, f: impl FnOnce(&Library) -> Result<(), JsValue>) {
        let library = self.library();
        if let Err(e) = f(&library) {
            library.error(e);
            library.refresh();
        }
    }
    fn edit(self, redraw: bool, edit: impl FnOnce(&mut Value)) {
        self.run(|l| {
            let id = l.studio.active();
            let mut p = l.studio.info(&id)?["profile"].take();
            edit(&mut p);
            l.studio.set_profile(&id, &p.to_string())?;
            l.capture()?;
            if redraw {
                l.refresh();
            }
            l.emit()
        })
    }
}
impl Library {
    fn error(&self, error: JsValue) {
        self.report(&format!(
            "Avatar: {}",
            error.as_string().unwrap_or_else(|| format!("{error:?}"))
        ));
    }
    fn report(&self, text: &str) {
        let _ = self.report.call1(&JsValue::NULL, &js(text));
    }
    fn refresh(&self) {
        if !self.closed.get() {
            self.version.update(|v| *v = v.wrapping_add(1));
        }
    }
    fn capture(&self) -> Result<(), JsValue> {
        let id = self.studio.active();
        let mut state = self.state.borrow_mut();
        if id != "aha" {
            state
                .profiles
                .insert(id.clone(), self.studio.info(&id)?["profile"].take());
        }
        state.id = id;
        Ok(())
    }
    fn emit(&self) -> Result<(), JsValue> {
        let id = self.studio.active();
        let kind = self.studio.info(&id)?["kind"].take();
        let detail = json!({"id":id,"kind":kind})
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())?;
        let event = CustomEvent::new(CHANGE)?;
        event.init_custom_event_with_can_bubble_and_cancelable_and_detail(
            CHANGE, false, false, &detail,
        );
        self.notifying.set(true);
        let result = document().dispatch_event(&event);
        self.notifying.set(false);
        result.map(|_| ())
    }
    fn select(&self, id: &str) -> Result<(), JsValue> {
        self.studio.select_avatar(id)?;
        self.cancel_pending();
        self.capture()?;
        self.refresh();
        self.emit()
    }
    fn open(&self, bytes: &[u8], path: &str, extension: &str) -> Result<(), JsValue> {
        let mut hash = Sha256::new();
        hash.update(bytes);
        hash.update(path.as_bytes());
        let id = format!("avatar-{:x}", hash.finalize());
        if !matches!(extension, "zip" | "glb" | "vrm") {
            return Err(js("Choose a .vrm, .glb or .zip file"));
        }
        let cached = self.studio.info(&id).ok();
        if let Some(info) = &cached {
            // The content hash is independent of the file extension. A cached
            // manual GLB does not satisfy the stricter VRM import contract.
            if extension == "vrm" && info["kind"] != "vrm" {
                return Err(js("Expected VRM 1.0"));
            }
        } else if extension == "zip" {
            self.studio.load_live_model(&id, bytes, path)?;
        } else {
            self.studio.load_3d(&id, bytes, extension == "vrm")?;
        }
        if let Some(p) = self.state.borrow().profiles.get(&id)
            && let Err(error) = self.studio.set_profile(&id, &p.to_string())
        {
            if cached.is_none() {
                self.studio.remove_avatar(&id)?;
            }
            return Err(error);
        }
        self.select(&id)?;
        self.report("Local avatar ready");
        Ok(())
    }
    fn cancel_pending(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.pending.borrow_mut().take();
    }
    fn choose(self: &Rc<Self>, input: HtmlInputElement) {
        let Some(file) = input.files().and_then(|f| f.item(0)) else {
            return;
        };
        input.set_value("");
        self.cancel_pending();
        let ticket = self.generation.get();
        let me = self.clone();
        self.refresh();
        if file.size() == 0. || file.size() > MAX_FILE as f64 {
            self.error(js("Model must be between 1 byte and 128 MiB"));
            return;
        }
        let ext = file
            .name()
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        self.report("Opening local avatar...");
        spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer()).await;
            if me.closed.get() || me.generation.get() != ticket {
                return;
            }
            let result = bytes.and_then(|data| {
                let bytes = Uint8Array::new(&data).to_vec();
                if ext == "zip" {
                    let paths = cubism::models(&bytes).map_err(js)?;
                    if paths.len() > 1 {
                        *me.pending.borrow_mut() = Some(Pending { bytes, paths });
                        me.refresh();
                        me.report("Choose a Cubism model in the archive");
                        return Ok(());
                    }
                    me.open(&bytes, &paths[0], &ext)
                } else {
                    me.open(&bytes, "", &ext)
                }
            });
            if let Err(e) = result {
                me.error(e);
            }
        });
    }
}

#[wasm_bindgen]
pub struct AvatarControls {
    library: Rc<Library>,
    listener: Closure<dyn FnMut(CustomEvent)>,
    unmount: Option<Box<dyn FnOnce()>>,
}
#[wasm_bindgen]
impl AvatarControls {
    #[wasm_bindgen(js_name=getState)]
    pub fn get_state(&self) -> Result<JsValue, JsValue> {
        self.library.capture()?;
        Ok(self
            .library
            .state
            .borrow()
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())?)
    }
    pub fn restore(&self, raw: JsValue) -> Result<(), JsValue> {
        if raw.is_null() || raw.is_undefined() {
            return Ok(());
        }
        let state: State = serde_wasm_bindgen::from_value(raw)?;
        if state.profiles.len() > 8 || serde_json::to_vec(&state).map_err(js)?.len() > 384 * 1024 {
            return Err(js("Avatar state exceeds project limits"));
        }
        let l = &self.library;
        for id in state.profiles.keys().chain(std::iter::once(&state.id)) {
            let imported = id.strip_prefix("avatar-").is_some_and(|hash| {
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
            });
            if !matches!(id.as_str(), "live" | "aha") && !imported {
                return Err(js("Invalid saved avatar reference"));
            }
        }
        // Relink by content hash, never by a locally identifying file name.
        let selected = state.id.clone();
        // Check the shape even of profiles awaiting relink. Never preserve arbitrary
        // data in a project, and roll back earlier edits if any loaded rig rejects it.
        for (id, profile) in &state.profiles {
            if id == "aha" || !profile.is_object() {
                return Err(js("Invalid avatar profile"));
            }
            if id == "live" || profile.get("channels").is_some() {
                serde_json::from_value::<cubism::Profile>(profile.clone()).map_err(js)?;
            } else {
                serde_json::from_value::<super::skeleton::Profile>(profile.clone()).map_err(js)?;
            }
        }
        let mut previous = Vec::<(&str, String)>::new();
        for (id, profile) in &state.profiles {
            if let Ok(info) = l.studio.info(id) {
                if let Err(error) = l.studio.set_profile(id, &profile.to_string()) {
                    for (key, old) in previous {
                        l.studio.set_profile(key, &old)?;
                    }
                    return Err(error);
                }
                previous.push((id, info["profile"].to_string()));
            }
        }
        l.cancel_pending();
        *l.state.borrow_mut() = state;
        if l.studio.info(&selected).is_ok() {
            l.select(&selected)
        } else {
            l.report("Reopen the matching avatar file to restore its profile");
            l.refresh();
            Ok(())
        }
    }
    pub fn destroy(self) {}
}
impl Drop for AvatarControls {
    fn drop(&mut self) {
        self.library.closed.set(true);
        self.library.pending.borrow_mut().take();
        let _ = document()
            .remove_event_listener_with_callback(CHANGE, self.listener.as_ref().unchecked_ref());
        if let Some(unmount) = self.unmount.take() {
            unmount();
        }
    }
}
#[wasm_bindgen(js_name=mountAvatars)]
pub fn mount_avatars(
    root: HtmlElement,
    renderer: &Studio,
    report: Function,
) -> Result<AvatarControls, JsValue> {
    let library = Rc::new(Library {
        studio: renderer.clone(),
        report,
        state: RefCell::new(State::default()),
        pending: RefCell::new(None),
        generation: Cell::new(0),
        closed: Cell::new(false),
        notifying: Cell::new(false),
        version: RwSignal::new(0),
    });
    library.capture()?;
    let l = library.clone();
    let listener = Closure::new(move |event: CustomEvent| {
        if l.closed.get() || l.notifying.get() {
            return;
        }
        if let Ok(id) = js_sys::Reflect::get(&event.detail(), &js("id"))
            && let Some(id) = id.as_string()
        {
            if let Err(e) = l.studio.select_avatar(&id).and_then(|_| l.capture()) {
                l.error(e);
            } else {
                l.cancel_pending();
            }
            l.refresh();
        }
    });
    document().add_event_listener_with_callback(CHANGE, listener.as_ref().unchecked_ref())?;
    let l = library.clone();
    let root_id = if root.id() == "avatar-tools" {
        "avatar-inspector"
    } else {
        "avatar-tools"
    };
    let mounted = mount_to(root, move || {
        let ui = Ui(StoredValue::new_local(l));
        view! {
            <div id=root_id>
                <label class="file wide">"+ Add VRM, GLB or Cubism"
                    <input id="avatar-file" type="file" accept=".vrm,.glb,.zip"
                        on:change=move |ev| ui.library().choose(event_target(&ev)) />
                </label>
                {move || {
                    let library = ui.library();
                    library.version.track();
                    panel(ui, &library)
                }}
            </div>
        }
    });
    Ok(AvatarControls {
        library,
        listener,
        unmount: Some(Box::new(move || drop(mounted))),
    })
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}
fn list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(text).collect()
}
fn panel(ui: Ui, l: &Library) -> impl IntoView + use<> {
    let id = l.studio.active();
    let entries = l.studio.entries();
    let info = l.studio.info(&id).unwrap_or_default();
    let paths = l
        .pending
        .borrow()
        .as_ref()
        .map(|p| p.paths.clone())
        .unwrap_or_default();
    let options = paths
        .into_iter()
        .map(|path| {
            let label = path.clone();
            let choose = move |_| {
                ui.run(|l| {
                    let pending = l
                        .pending
                        .borrow_mut()
                        .take()
                        .ok_or_else(|| js("Archive was closed"))?;
                    l.refresh();
                    l.open(&pending.bytes, &path, "zip")
                })
            };
            view! { <button type="button" on:click=choose>{label}</button> }
        })
        .collect_view();
    let buttons = entries
        .into_iter()
        .filter(|(id, _)| !matches!(id.as_str(), "aha" | "live"))
        .map(|(key, kind)| {
            let active = key == id;
            let meta = l.studio.info(&key).unwrap_or_default();
            let label = meta["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("{kind} {}", &key[..key.len().min(14)]));
            let remove = key.clone();
            let forget = move |_| {
                ui.run(|l| {
                    l.studio.remove_avatar(&remove)?;
                    l.state.borrow_mut().profiles.remove(&remove);
                    l.refresh();
                    l.emit()
                })
            };
            view! {
                <div>
                    <button type="button" aria-pressed=active.to_string()
                        on:click=move |_| ui.run(|l| l.select(&key))>{label}</button>
                    <button type="button" disabled=active on:click=forget>"Remove"</button>
                </div>
            }
        })
        .collect_view();
    let warnings = list(&info["warnings"])
        .into_iter()
        .map(|message| view! {<p>{message}</p>})
        .collect_view();
    let inspector = (id != "aha").then(|| {
        let p = &info["profile"];
        let expressions = list(&info["expressions"]);
        let live = info["kind"] == "cubism";
        let expression = (!expressions.is_empty()).then(|| {
            select("Expression", options_for(expressions), text(&p["expression"]), move |name| {
                ui.edit(false, |p| p["expression"] = json!(name))
            })
        });
        let tuning = (!live || info["hasPhysics"] == true).then(|| {
            let speed = number("Simulation speed", &p["speed"], 0.1, 3., move |v| {
                ui.edit(false, |p| p["speed"] = json!(v))
            });
            let boost = live.then(|| number("Rotation boost", &p["boost"], 0., 1., move |v| {
                ui.edit(false, |p| p["boost"] = json!(v))
            }));
            let toggle = move |ev| ui.edit(false, |p| p["physics"] = json!(event_target_checked(&ev)));
            view! {
                <details>
                    <summary>"Physics"</summary>
                    <label><input type="checkbox" checked=p["physics"]==true on:change=toggle />"Enabled"</label>
                    {speed}{boost}
                </details>
            }
        });
        let controls = if live { live_controls(ui, &info).into_any() } else { rig_controls(ui, &info).into_any() };
        view! { <div class="avatar-controls">{warnings}{expression}{tuning}{controls}</div> }
    });
    view! {<div class="avatars">{options}{buttons}</div>{inspector}}
}
fn options_for(items: Vec<String>) -> Vec<(String, String)> {
    items.into_iter().map(|s| (s.clone(), s)).collect()
}
fn select<F: Fn(String) + 'static>(
    label: &str,
    items: Vec<(String, String)>,
    current: String,
    set: F,
) -> impl IntoView + use<F> {
    let choices = items
        .into_iter()
        .map(|(value, label)| {
            let selected = value == current;
            view! {<option value=value selected=selected>{label}</option>}
        })
        .collect_view();
    view! {<label>{label.to_owned()}<select on:change=move|ev|set(event_target_value(&ev))><option value="" selected=current.is_empty()>"None"</option>{choices}</select></label>}
}
fn number<F: Fn(f64) + 'static>(
    label: &str,
    value: &Value,
    min: f64,
    max: f64,
    set: F,
) -> impl IntoView + use<F> {
    view! {<label>{label.to_owned()}<input type="number" min=min max=max step="any" value=value.as_f64().unwrap_or_default() on:change=move|ev|{let n=event_target::<HtmlInputElement>(&ev).value_as_number();if n.is_finite(){set(n);}}/></label>}
}
fn map_key(ui: Ui, section: &'static str, key: &str, value: Value) {
    ui.edit(true, |p| {
        if value.is_null() || value == "" {
            if let Some(obj) = p[section].as_object_mut() {
                obj.remove(key);
            }
        } else {
            p[section][key] = value;
        }
    });
}
fn live_controls(ui: Ui, info: &Value) -> impl IntoView + use<> {
    let p = &info["profile"];
    let motions = list(&info["motions"]);
    let motion = (!motions.is_empty()).then(|| {
        select(
            "Play motion",
            options_for(motions),
            String::new(),
            move |name| ui.run(|l| l.studio.play_motion(&l.studio.active(), &name)),
        )
    });
    let unmapped = CHANNELS
        .iter()
        .filter(|&&channel| {
            !p["channels"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .any(|name| name == channel)
        })
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let fields=info["parameters"].as_array().into_iter().flatten().map(|item|{
        let id=text(&item["id"]);let key=id.clone();let reset=id.clone();
        let name=format!("{} {id}",text(&item["name"]));
        let mapping=select("Tracking",options_for(CHANNELS.iter().map(|s|s.to_string()).collect()),text(&p["channels"][&id]),move|channel|map_key(ui,"channels",&key,json!(channel)));
        let key=id.clone();let v=&p["values"][&id];let value=number("Override",if v.is_null(){&item["default"]}else{v},item["min"].as_f64().unwrap_or_default(),item["max"].as_f64().unwrap_or_default(),move|x|map_key(ui,"values",&key,json!(x)));
        view!{<details><summary>{name}</summary>{mapping}{value}<button type="button" on:click=move |_|map_key(ui,"values",&reset,Value::Null)>"Release override"</button></details>}
    }).collect_view();
    view! {{motion}<details><summary>"Parameters and remapping"</summary><p>"Unmapped: "{unmapped}</p>{fields}</details>}
}

fn triple<F: Fn(usize, f64) + 'static>(
    label: &str,
    v: &Value,
    limit: f64,
    set: F,
) -> impl IntoView + use<F> {
    let set = Rc::new(set);
    let axes = ["X", "Y", "Z"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let set = set.clone();
            number(name, &v[i], -limit, limit, move |x| set(i, x))
        })
        .collect_view();
    view! {<fieldset><legend>{label.to_owned()}</legend>{axes}</fieldset>}
}
fn rig_controls(ui: Ui, info: &Value) -> impl IntoView + use<> {
    let p = &info["profile"];
    let nodes: Vec<_> = info["skeleton"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, node)| {
            (
                i.to_string(),
                format!("{i}: {} (parent {})", text(&node["name"]), node["parent"]),
            )
        })
        .collect();
    let missing = list(&info["bones"])
        .into_iter()
        .filter(|bone| p["bones"][bone].is_null())
        .collect::<Vec<_>>()
        .join(", ");
    let bones = list(&info["bones"])
        .into_iter()
        .map(|bone| {
            let name = bone.clone();
            select(
                &bone,
                nodes.clone(),
                p["bones"][&bone]
                    .as_u64()
                    .map(|i| i.to_string())
                    .unwrap_or_default(),
                move |i| map_key(ui, "bones", &name, json!(i.parse::<usize>().ok())),
            )
        })
        .collect_view();
    let orientation = triple("Facing (degrees)", &p["orientation"], 360., move |i, v| {
        ui.edit(false, |p| p["orientation"][i] = json!(v))
    });
    let axes=["Pitch","Yaw","Roll"].into_iter().enumerate().map(|(i,label)|view!{<label><input type="checkbox" checked=p["axes"][i].as_f64()==Some(-1.) on:change=move|ev|ui.edit(false,|p|p["axes"][i]=json!(if event_target_checked(&ev){-1}else{1}))/>"Invert "{label}</label>}).collect_view();
    let joints = nodes
        .iter()
        .enumerate()
        .map(|(i, (key, name))| {
            let rotation = triple(
                "Rest rotation (degrees)",
                &p["rest"][key],
                360.,
                move |axis, v| {
                    ui.edit(false, |p| {
                        let key = i.to_string();
                        if p["rest"][&key].is_null() {
                            p["rest"][&key] = json!([0, 0, 0]);
                        }
                        p["rest"][&key][axis] = json!(v);
                    })
                },
            );
            let trs = &info["skeleton"][i];
            let label = format!(
                "Translation {} · Quaternion {} · Scale {}",
                trs["translation"], trs["rotation"], trs["scale"]
            );
            view! {<details><summary>{name.clone()}</summary><p>{label}</p>{rotation}</details>}
        })
        .collect_view();
    let channels = list(&info["channels"]);
    let unmapped = channels
        .iter()
        .filter(|name| {
            !p["morphs"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .any(|c| c == *name)
                && !list(&info["expressions"]).contains(name)
        })
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let morphs=info["morphs"].as_object().into_iter().flatten().map(|(key,name)|{
        let id=key.clone();let mapping=select("Tracking",options_for(channels.clone()),text(&p["morphs"][key]),move|channel|map_key(ui,"morphs",&id,json!(channel)));
        let id=key.clone();let value=number("Preview weight",&p["values"][key],0.,1.,move|v|map_key(ui,"values",&id,json!(v)));
        let id=key.clone();view!{<details><summary>{text(name)}</summary>{mapping}{value}<button type="button" on:click=move |_|map_key(ui,"values",&id,Value::Null)>"Release override"</button></details>}
    }).collect_view();
    let metadata = info["meta"].as_object().map(|map| {
        let fields = map
            .iter()
            .map(|(key, value)| view! {<dt>{key.clone()}</dt><dd>{value.to_string()}</dd>})
            .collect_view();
        view! {<details><summary>"VRM authors and usage"</summary><dl>{fields}</dl></details>}
    });
    let springs = physics_controls(ui, p, &nodes);
    view! {{metadata}<details><summary>"Bone mappings"</summary><p>"Unmapped: "{missing}</p>{bones}</details><details><summary>"Skeleton and calibration"</summary>{orientation}{axes}{joints}</details><details><summary>"Morph mappings"</summary><p>"Unmapped: "{unmapped}</p>{morphs}</details>{springs}}
}
fn physics_controls(ui: Ui, p: &Value, nodes: &[(String, String)]) -> impl IntoView + use<> {
    let colliders=p["colliders"].as_array().into_iter().flatten().enumerate().map(|(i,c)|{
        let node=select("Attach to",nodes.to_vec(),c["node"].to_string(),move|key|ui.edit(false,|p|p["colliders"][i]["node"]=json!(key.parse::<usize>().ok())));
        let radius=number("Radius (m)",&c["radius"],0.,10.,move|v|ui.edit(false,|p|p["colliders"][i]["radius"]=json!(v)));
        let offset=triple("Offset (m)",&c["offset"],100.,move|axis,v|ui.edit(false,|p|p["colliders"][i]["offset"][axis]=json!(v)));
        let tail=c["tail"].is_array().then(||triple("Capsule end (m)",&c["tail"],100.,move|axis,v|ui.edit(false,|p|p["colliders"][i]["tail"][axis]=json!(v))));
        let remove=move |_|ui.edit(true,|p|{p["colliders"].as_array_mut().unwrap().remove(i);for spring in p["springs"].as_array_mut().unwrap(){let ids=spring["colliders"].as_array_mut().unwrap();ids.retain(|id|*id!=i);for id in ids{if let Some(n)=id.as_u64() && n>i as u64{*id=json!(n-1);}}}});
        view!{<details><summary>{format!("Collider {i}")}</summary>{node}{radius}{offset}{tail}<button type="button" on:click=remove>"Delete collider"</button></details>}
    }).collect_view();
    let springs=p["springs"].as_array().into_iter().flatten().enumerate().map(|(i,s)|{
        let groups=p["colliders"].as_array().into_iter().flatten().enumerate().map(|(j,_)|{
            let selected=s["colliders"].as_array().is_some_and(|g|g.contains(&json!(j)));
            view!{<label><input type="checkbox" checked=selected on:change=move|ev|ui.edit(false,|p|{let ids=p["springs"][i]["colliders"].as_array_mut().unwrap();ids.retain(|id|*id!=j);if event_target_checked(&ev){ids.push(json!(j));}})/>{format!("Collider {j}")}</label>}
        }).collect_view();
        let joints=s["joints"].as_array().into_iter().flatten().enumerate().map(|(j,joint)|{
            let node=select("Joint",nodes.to_vec(),joint["node"].to_string(),move|id|ui.edit(false,|p|p["springs"][i]["joints"][j]["node"]=json!(id.parse::<usize>().ok())));
            let values=[("stiffness",100.),("dragForce",1.),("gravityPower",100.),("hitRadius",10.)].into_iter().map(|(key,max)|number(key,&joint[key],0.,max,move|v|ui.edit(false,|p|p["springs"][i]["joints"][j][key]=json!(v)))).collect_view();
            view!{<fieldset>{node}{values}</fieldset>}
        }).collect_view();
        view!{<details><summary>{format!("Spring {i}: {}",text(&s["name"]))}</summary>{groups}{joints}<button type="button" on:click=move |_|ui.edit(true,|p|{p["springs"].as_array_mut().unwrap().remove(i);})>"Delete spring"</button></details>}
    }).collect_view();
    let add = move |capsule: bool| {
        ui.edit(true,|p|{p["colliders"].as_array_mut().unwrap().push(json!({"node":0,"offset":[0,0,0],"radius":0.05,"tail":capsule.then_some([0.,0.15,0.])}));})
    };
    let first = RwSignal::new(String::new());
    let second = RwSignal::new(String::new());
    let root = select("Spring root", nodes.to_vec(), String::new(), move |v| {
        first.set(v)
    });
    let tip = select("Child", nodes.to_vec(), String::new(), move |v| {
        second.set(v)
    });
    let create = move |_| {
        ui.edit(true, |p| {
            let a = first.get_untracked().parse::<usize>().ok();
            let b = second.get_untracked().parse::<usize>().ok();
            p["springs"]
                .as_array_mut()
                .unwrap()
                .push(json!({"joints":[{"node":a},{"node":b}],"colliders":[]}));
        })
    };
    view! {<details><summary>"Springs and collisions"</summary>{colliders}<button type="button" on:click=move |_|add(false)>"Add sphere"</button><button type="button" on:click=move |_|add(true)>"Add capsule"</button>{springs}{root}{tip}<button type="button" on:click=create>"Add spring"</button></details>}
}
