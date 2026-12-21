use super::{composition::Program, view, *};
use js_sys::{Array, Function, Reflect, Uint8Array};
use leptos::prelude::*;
use std::{cell::Cell, rc::Rc, time::Duration};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, Cache, File, HtmlAnchorElement, HtmlCanvasElement, HtmlElement, HtmlInputElement,
    HtmlSelectElement, Response, Url,
};

type JsResult<T> = std::result::Result<T, JsValue>;
const PRIMARY: &str = "aha.studio.project.v1";
const BACKUP: &str = "aha.studio.project.v1.previous";
fn err(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}
fn element<T: JsCast>(id: &str) -> T {
    document()
        .get_element_by_id(id)
        .expect("studio element")
        .unchecked_into()
}
fn read(key: &str) -> Option<Project> {
    let raw = window().local_storage().ok()??.get_item(key).ok()??;
    Project::parse(raw.as_bytes()).ok()
}
fn write(p: &Project) -> JsResult<()> {
    let storage = window()
        .local_storage()?
        .ok_or("Browser storage disabled")?;
    let next = serde_json::to_string(p).map_err(err)?;
    if next.len() > MAX_JSON {
        return Err(err("Project exceeds 512 KiB"));
    }
    if let Some(last) = storage.get_item(PRIMARY)? {
        if last == next {
            return Ok(());
        }
        if Project::parse(last.as_bytes()).is_ok() {
            storage.set_item(BACKUP, &last)?;
        }
    }
    storage.set_item(PRIMARY, &next)
}
fn download(blob: &Blob, name: &str) -> JsResult<()> {
    let link: HtmlAnchorElement = document().create_element("a")?.dyn_into()?;
    let url = Url::create_object_url_with_blob(blob)?;
    link.set_href(&url);
    link.set_download(name);
    link.click();
    set_timeout(
        move || {
            let _ = Url::revoke_object_url(&url);
        },
        Duration::from_secs(30),
    );
    Ok(())
}
async fn cache() -> JsResult<Cache> {
    JsFuture::from(window().caches()?.open("aha-studio-local"))
        .await?
        .dyn_into()
}
async fn bytes(blob: &Blob, limit: usize) -> JsResult<Vec<u8>> {
    if blob.size() > limit as f64 {
        return Err(err("File exceeds size limit"));
    }
    Ok(Uint8Array::new(&JsFuture::from(blob.array_buffer()).await?).to_vec())
}

#[derive(Default)]
struct Local {
    program: Option<Program>,
    bridge: JsValue,
    blobs: BTreeMap<String, Blob>,
    last_face: JsValue,
    last_time: f64,
    live_key: Option<String>,
    library: BTreeMap<String, String>,
    animation: Option<AnimationFrameRequestHandle>,
    last_rate: Option<f64>,
    frames: u32,
    restored: bool,
    restoring: bool,
    revision: u64,
    model_epoch: u64,
}
#[derive(Clone, Copy)]
pub(super) struct Ui {
    pub desk: RwSignal<Desk>,
    pub status: RwSignal<String>,
    pub saved: RwSignal<String>,
    pub linked: RwSignal<BTreeSet<String>>,
    pub ready: RwSignal<bool>,
    pub can_import: RwSignal<bool>,
    pub live: RwSignal<bool>,
    pub busy: RwSignal<bool>,
    pub active: RwSignal<String>,
    local: StoredValue<Local, LocalStorage>,
}
impl Ui {
    fn new(bridge: JsValue) -> Self {
        let current = read(PRIMARY);
        let backup = current.is_none().then(|| read(BACKUP)).flatten();
        let status = if backup.is_some() {
            "Recovered the previous complete local save."
        } else {
            ""
        };
        Self {
            desk: RwSignal::new(Desk {
                project: current.or(backup).unwrap_or_default(),
                ..Desk::default()
            }),
            status: RwSignal::new(status.into()),
            saved: RwSignal::new("Local workspace".into()),
            linked: RwSignal::new(BTreeSet::new()),
            ready: RwSignal::new(false),
            can_import: RwSignal::new(false),
            live: RwSignal::new(false),
            busy: RwSignal::new(false),
            active: RwSignal::new("aha".into()),
            local: StoredValue::new_local(Local {
                bridge,
                ..Local::default()
            }),
        }
    }
    fn call(self, key: &str, a: &JsValue, b: &JsValue) -> JsResult<JsValue> {
        let obj = self.local.with_value(|local| local.bridge.clone());
        Reflect::get(&obj, &key.into())?
            .dyn_into::<Function>()?
            .call2(&obj, a, b)
    }
    pub fn check(self, result: JsResult<()>) {
        if let Err(error) = result {
            self.status
                .try_set(error.as_string().unwrap_or_else(|| format!("{error:?}")));
        }
    }
    fn project(self) -> JsResult<Project> {
        let mut p = self.desk.with_untracked(|d| d.project.clone());
        if self.local.with_value(|s| s.restored) {
            let state = self.call("getModelState", &JsValue::NULL, &JsValue::NULL)?;
            if !state.is_null() && !state.is_undefined() {
                p.avatar.state = serde_wasm_bindgen::from_value(state).map_err(err)?;
            }
        }
        p.validate().map_err(err)?;
        Ok(p)
    }
    pub fn save(self) {
        let result = self.project().and_then(|p| write(&p));
        self.saved.set(
            if result.is_ok() {
                "Saved locally"
            } else {
                "Not saved"
            }
            .into(),
        );
        self.check(result);
    }
    pub fn edit(self, change: impl FnOnce(&mut Project, &mut usize)) {
        self.desk.update(|d| d.edit(change));
        self.save();
        self.prune();
    }
    pub fn undo(self) {
        self.desk.update(Desk::undo);
        self.save();
        self.prune();
    }
    fn prune(self) {
        let mut keep = self.desk.with_untracked(|d| {
            let mut keep = d.project.assets();
            for p in &d.history {
                keep.extend(p.assets());
            }
            keep
        });
        self.local.update_value(|s| {
            keep.extend(s.live_key.clone());
            s.blobs.retain(|key, _| keep.contains(key));
            if let Some(program) = s.program.as_mut() {
                program.images.retain(|key, bitmap| {
                    if !keep.contains(key) {
                        bitmap.close();
                        return false;
                    }
                    true
                });
            }
        });
        self.linked
            .update(|linked| linked.retain(|key| keep.contains(key)));
    }
    pub fn switch(self, index: usize) {
        let Some(kind) = self.desk.with_untracked(|d| {
            (d.project.current != index && index < d.project.scenes.len())
                .then_some(d.project.transition)
        }) else {
            return;
        };
        self.local.update_value(|s| {
            if let Some(program) = s.program.as_mut() {
                self.check(program.transition(kind));
            }
        });
        self.desk.update(|d| d.switch(index));
        self.save();
    }
    pub fn key(self, event: web_sys::KeyboardEvent) {
        if event.repeat()
            || event.default_prevented()
            || event.is_composing()
            || event.alt_key()
            || event.shift_key()
            || event
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|target| {
                    target
                        .closest("input,select,textarea,[contenteditable]")
                        .ok()
                        .flatten()
                        .is_some()
                })
        {
            return;
        }
        let key = event.key().to_ascii_lowercase();
        if event.ctrl_key() || event.meta_key() {
            if key == "z" && self.desk.with_untracked(|d| !d.history.is_empty()) {
                event.prevent_default();
                self.undo();
            }
            return;
        }
        if let Ok(index @ 1..=9) = key.parse::<usize>() {
            self.switch(index - 1);
            return;
        }
        let pose = element::<HtmlSelectElement>("pose");
        if key == "escape" {
            pose.set_value("");
        } else if key.len() == 1
            && let Some(name) = self.desk.with_untracked(|d| {
                d.project
                    .hotkeys
                    .iter()
                    .find(|(_, c)| **c as u8 == key.as_bytes()[0])
                    .map(|(name, _)| name.clone())
            })
        {
            pose.set_value(if pose.value() == name { "" } else { &name });
        }
    }
    pub fn select(self, live: bool) {
        self.check(
            self.call("select", &live.into(), &JsValue::NULL)
                .map(|_| ()),
        );
    }
    pub fn export(self) {
        self.check((|| {
            let text = serde_json::to_string_pretty(&self.project()?).map_err(err)?;
            let blob = Blob::new_with_str_sequence(&Array::of1(&JsValue::from_str(&text)))?;
            download(&blob, "project.json")
        })());
    }
    pub fn export_asset(self, key: &str) {
        if let Some(blob) = self.local.with_value(|s| s.blobs.get(key).cloned()) {
            self.check(download(&blob, &key[7..]));
        }
    }
    fn current(self, revision: u64) -> bool {
        self.local
            .try_with_value(|s| s.revision == revision)
            .unwrap_or(false)
    }
    async fn register(self, key: &str, blob: &Blob, data: &[u8], revision: u64) -> JsResult<()> {
        if !self.current(revision) {
            return Err(err("Project changed"));
        }
        if asset_ref(key, true) && !self.linked.with_untracked(|set| set.contains(key)) {
            let format = image::guess_format(data).map_err(err)?;
            let ext = key.rsplit('.').next().unwrap();
            if image::ImageFormat::from_extension(ext) != Some(format) {
                return Err(err("Image extension does not match contents"));
            }
            let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(data), format)
                .into_dimensions()
                .map_err(err)?;
            let pixels = u64::from(w) * u64::from(h);
            if w.max(h) > 8192 || pixels > 16 * 1024 * 1024 {
                return Err(err("Image exceeds 16 MP or 8192 pixels per side"));
            }
            let bitmap: web_sys::ImageBitmap =
                JsFuture::from(window().create_image_bitmap_with_blob(blob)?)
                    .await?
                    .dyn_into()?;
            if !self.current(revision) {
                bitmap.close();
                return Err(err("Project changed"));
            }
            let ok = self.local.try_update_value(|s| {
                let images = &mut s.program.as_mut().unwrap().images;
                let used = images
                    .values()
                    .map(|i| u64::from(i.width()) * u64::from(i.height()))
                    .sum::<u64>();
                if used + pixels > 48 * 1024 * 1024 {
                    bitmap.close();
                    return false;
                }
                if let Some(old) = images.insert(key.into(), bitmap) {
                    old.close();
                }
                true
            });
            if ok != Some(true) {
                return Err(err("Image budget exceeded (48 MP total)"));
            }
        }
        self.local.update_value(|s| {
            s.blobs.insert(key.into(), blob.clone());
        });
        self.linked.update(|keys| {
            keys.insert(key.into());
        });
        Ok(())
    }
    fn open_live(self, key: &str, bytes: &[u8]) -> JsResult<()> {
        let old = self
            .local
            .try_update_value(|s| s.live_key.replace(key.into()))
            .flatten();
        let result = self.call("select", &true.into(), &Uint8Array::from(bytes));
        if let Err(e) = result {
            self.local.update_value(|s| s.live_key = old);
            return Err(e);
        }
        self.live.set(true);
        Ok(())
    }
    // The library identifies a Cubism model by the ZIP bytes plus its manifest.
    // Only the digest travels with the project; never save an archive path.
    fn manifests(self, data: &[u8]) -> JsResult<BTreeMap<String, String>> {
        let raw = self.call("manifests", &Uint8Array::from(data), &JsValue::NULL)?;
        let paths: Vec<String> =
            serde_json::from_str(&raw.as_string().ok_or("No Cubism models")?).map_err(err)?;
        let base = Sha256::new().chain_update(data);
        Ok(paths
            .into_iter()
            .map(|path| {
                let hash = base.clone().chain_update(path.as_bytes()).finalize();
                (format!("avatar-{hash:x}"), path)
            })
            .collect())
    }
    fn restore(self, avatar: &Avatar, bytes: Option<&[u8]>) -> JsResult<()> {
        self.local.update_value(|s| s.restoring = true);
        let result = (|| {
            if avatar.id == "live" {
                self.open_live(
                    avatar.asset.as_ref().unwrap(),
                    bytes.ok_or("Relink the saved Live2D ZIP")?,
                )?;
            } else if avatar.id == "aha" && self.active.get_untracked() != "aha" {
                self.select(false);
            } else if let Some(key) = &avatar.asset
                && key.ends_with(".zip")
            {
                let data = bytes.ok_or("Relink the original Cubism ZIP")?;
                let path = self
                    .manifests(data)?
                    .remove(&avatar.id)
                    .ok_or("Saved Cubism model not found in this archive")?;
                let model = json!({"id":avatar.id,"path":path})
                    .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
                    .map_err(err)?;
                self.call("loadCubism", &model, &Uint8Array::from(data))?;
            } else if let Some(key) = &avatar.asset
                && (key.ends_with(".vrm") || key.ends_with(".glb"))
            {
                let Some(data) = bytes else {
                    return Err(err("Relink the original avatar file"));
                };
                let id = format!("avatar-{}", &key[7..71]);
                if id != avatar.id {
                    return Err(err("Avatar hash does not match its identifier"));
                }
                self.call("load3D", &JsValue::from_str(key), &Uint8Array::from(data))?;
            }
            if let Some(key) = &avatar.asset
                && avatar.id != "live"
            {
                self.local.update_value(|s| {
                    s.library.insert(avatar.id.clone(), key.clone());
                });
            }
            if !avatar.state.is_null() {
                let value = avatar
                    .state
                    .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
                    .map_err(err)?;
                self.call("restoreModel", &value, &JsValue::NULL)?;
            }
            if self.active.get_untracked() != avatar.id {
                return Err(err("Saved avatar unavailable. Reopen the original model."));
            }
            Ok(())
        })();
        self.local.update_value(|s| {
            s.restoring = false;
            s.restored = result.is_ok();
        });
        result
    }
    async fn hydrate(self) -> JsResult<()> {
        let (revision, epoch) = self.local.with_value(|s| (s.revision, s.model_epoch));
        let project = self.desk.with_untracked(|d| d.project.clone());
        let mut model = None;
        for key in project.assets() {
            let result = async {
                let cached = JsFuture::from(cache().await?.match_with_str(&key)).await?;
                if cached.is_undefined() {
                    return Ok(());
                }
                let response: Response = cached.dyn_into()?;
                let blob: Blob = JsFuture::from(response.blob()?).await?.dyn_into()?;
                let data = bytes(
                    &blob,
                    if asset_ref(&key, true) {
                        MAX_IMAGE
                    } else {
                        MAX_MODEL
                    },
                )
                .await?;
                if hash_file(&data, key.rsplit('.').next().unwrap()).map_err(err)? != key {
                    return Err(err("Local asset hash mismatch"));
                }
                self.register(&key, &blob, &data, revision).await?;
                if Some(&key) == project.avatar.asset.as_ref() {
                    model = Some(data);
                }
                Ok(())
            }
            .await;
            if !self.current(revision) {
                return Ok(());
            }
            self.check(result);
        }
        if self.current(revision) && self.local.with_value(|s| s.model_epoch == epoch) {
            self.restore(&project.avatar, model.as_deref())?;
        }
        Ok(())
    }
    async fn load(self, project: Project) -> JsResult<()> {
        self.local.update_value(|s| {
            s.restored = false;
            s.revision += 1;
            s.model_epoch += 1;
        });
        self.desk.set(Desk {
            project,
            ..Desk::default()
        });
        self.prune();
        element::<HtmlSelectElement>("pose").set_value("");
        self.status.set("Project opened locally.".into());
        self.save();
        self.hydrate().await
    }
    pub fn input(self, event: web_sys::Event, kind: &'static str) {
        let input = event_target::<HtmlInputElement>(&event);
        let Some(files) = input.files() else { return };
        let files: Vec<_> = (0..files.length()).filter_map(|i| files.item(i)).collect();
        if kind != "library" {
            input.set_value("");
        }
        if files.is_empty() {
            return;
        }
        let revision = self.local.with_value(|s| s.revision);
        if kind == "archive" {
            self.busy.set(true);
        }
        spawn_local(async move {
            for file in files {
                let result = self.file(file, kind, revision).await;
                if !self.current(revision) {
                    return;
                }
                if kind == "archive" {
                    self.busy.set(false);
                    if let Err(error) = result {
                        element::<HtmlElement>("state")
                            .set_text_content(Some(&format!("Cannot open ZIP: {error:?}")));
                    }
                } else {
                    self.check(result);
                }
            }
        });
    }
    async fn file(self, file: File, kind: &str, revision: u64) -> JsResult<()> {
        if kind == "project" {
            let data = bytes(&file, MAX_JSON).await?;
            if self.current(revision) {
                self.load(Project::parse(&data).map_err(err)?).await?;
            }
            return Ok(());
        }
        let name = file.name().to_ascii_lowercase();
        let ext = match name.rsplit('.').next().unwrap_or("") {
            "jpeg" => "jpg",
            s => s,
        };
        let target = self.desk.with_untracked(|d| d.project.current);
        let data = bytes(&file, if is_image(ext) { MAX_IMAGE } else { MAX_MODEL }).await?;
        let key = hash_file(&data, ext).map_err(err)?;
        if !self.current(revision) {
            return Ok(());
        }
        match kind {
            "archive" if ext == "zip" => self.open_live(&key, &data)?,
            "library" => {
                let ids = match ext {
                    "zip" => self.manifests(&data)?.into_keys().collect::<Vec<_>>(),
                    "glb" | "vrm" => vec![format!("avatar-{}", &key[7..71])],
                    _ => return Ok(()),
                };
                self.local.update_value(|s| {
                    for id in ids {
                        s.library.insert(id, key.clone());
                    }
                });
            }
            "relink"
                if self
                    .desk
                    .with_untracked(|d| d.project.assets().contains(&key)) => {}
            "relink" => return Err(err("This file does not match any project asset.")),
            "prop" | "background" if is_image(ext) => {}
            _ => return Err(err("Unsupported file type")),
        }
        let blob = file.slice()?;
        self.register(&key, &blob, &data, revision).await?;
        if !self.current(revision) {
            return Ok(());
        }
        if kind == "relink" {
            let avatar = self.desk.with_untracked(|d| d.project.avatar.clone());
            if avatar.asset.as_ref() == Some(&key) {
                self.restore(&avatar, Some(&data))?;
            }
            self.status.set("Matching asset relinked locally.".into());
        } else if kind == "library" {
            if self
                .local
                .with_value(|s| s.library.get(&self.active.get_untracked()) == Some(&key))
            {
                self.desk
                    .update(|d| d.project.avatar.asset = Some(key.clone()));
                self.save();
            }
        } else if kind != "archive" {
            if self.desk.with_untracked(|d| d.project.current != target) {
                return Err(err("Scene changed. Select the file again."));
            }
            self.edit(|p, index| {
                let scene = p.scene_mut();
                if kind == "background" {
                    scene.image = Some(key.clone());
                    scene.background = Background::Image;
                } else if scene.props.len() < MAX_LAYERS {
                    *index = scene.props.len();
                    scene.props.push(Layer::new(*index + 1, key.clone()));
                }
            });
        }
        // Cache.put stores a response locally. There is no network fallback.
        let response = Response::new_with_opt_blob(Some(&blob))?;
        JsFuture::from(cache().await?.put_with_str(&key, &response))
            .await
            .map_err(|_| err("Asset cache unavailable. Relink this file after reload."))?;
        Ok(())
    }
}

#[wasm_bindgen]
pub struct Workspace {
    ui: Ui,
    _mount: Box<dyn std::any::Any>,
}
#[wasm_bindgen]
pub fn mount_workspace(root: HtmlElement, bridge: JsValue) -> JsResult<Workspace> {
    let slot = Rc::new(Cell::new(None));
    let out = slot.clone();
    let mount = leptos::mount::mount_to(root, move || {
        let ui = Ui::new(bridge);
        out.set(Some(ui));
        view::studio(ui)
    });
    let ui = slot.get().unwrap();
    let program = Program::new(element("program"))?;
    ui.local.update_value(|s| s.program = Some(program));
    Ok(Workspace {
        ui,
        _mount: Box::new(mount),
    })
}
#[wasm_bindgen]
impl Workspace {
    pub fn avatar_surface(&self) -> HtmlCanvasElement {
        self.ui
            .local
            .with_value(|s| s.program.as_ref().unwrap().avatar.clone())
    }
    pub fn start(&self, aha_loaded: bool) {
        self.ui.can_import.set(true);
        self.ui.ready.set(aha_loaded);
        self.ui.request_frame();
    }
    pub async fn hydrate(&self) -> JsResult<()> {
        self.ui.hydrate().await
    }
    pub fn save(&self) {
        self.ui.save();
    }
    pub fn get_project(&self) -> JsResult<JsValue> {
        self.ui
            .project()?
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(err)
    }
    pub async fn load_project(&self, value: JsValue) -> JsResult<()> {
        let json = js_sys::JSON::stringify(&value)?
            .as_string()
            .ok_or("Invalid project")?;
        self.ui
            .load(Project::parse(json.as_bytes()).map_err(err)?)
            .await
    }
    pub fn model_changed(&self, id: String, kind: String) {
        let ui = self.ui;
        ui.active.set(id.clone());
        if ui.local.with_value(|s| s.restoring) {
            return;
        }
        let asset = if id == "live" {
            ui.local.with_value(|s| s.live_key.clone())
        } else {
            ui.local.with_value(|s| s.library.get(&id).cloned())
        };
        ui.local.update_value(|s| {
            s.restored = true;
            s.model_epoch += 1;
        });
        ui.desk.update(|d| {
            d.project.avatar = Avatar {
                id,
                kind,
                asset,
                state: Value::Null,
            }
        });
        ui.save();
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        self.ui.local.update_value(|s| {
            if let Some(handle) = s.animation.take() {
                handle.cancel();
            }
        });
    }
}
impl Ui {
    fn request_frame(self) {
        let handle = request_animation_frame_with_handle(move || {
            if let Err(error) = self.draw() {
                let _ = self.call("failed", &error, &JsValue::NULL);
            } else if self.local.try_with_value(|_| ()).is_some() {
                self.request_frame();
            }
        });
        match handle {
            Ok(handle) => self.local.update_value(|s| s.animation = Some(handle)),
            Err(error) => {
                let _ = self.call("failed", &error, &JsValue::NULL);
            }
        }
    }
    fn draw(self) -> JsResult<()> {
        let now = window().performance().ok_or("No frame clock")?.now();
        let time = JsValue::from_f64(now);
        let face = self.call("sample", &"tracking".into(), &time)?;
        let speech = self.call("sample", &"media".into(), &time)?;
        let rendered = self.frame(now, face, speech)?;
        let first = self.local.try_update_value(|s| {
            let first = s.last_rate.is_none() && rendered;
            if rendered {
                s.frames += 1;
            }
            if first {
                s.last_rate = Some(now);
            }
            if let Some(start) = s.last_rate
                && now - start >= 1000.
            {
                let fps = (f64::from(s.frames) * 1000. / (now - start)).round();
                element::<HtmlElement>("rate").set_text_content(Some(&format!("720p · {fps} fps")));
                s.frames = 0;
                s.last_rate = Some(now);
            }
            first
        });
        // Mount inputs only after the first successfully composited program frame.
        if first == Some(true) {
            self.call("attachInputs", &JsValue::NULL, &JsValue::NULL)?;
        }
        Ok(())
    }
    fn frame(self, now: f64, face: JsValue, speech: JsValue) -> JsResult<bool> {
        let ui = self;
        let smoothing = ui.desk.with_untracked(|d| d.project.smoothing);
        let pose = element::<HtmlSelectElement>("pose").value();
        let face = if let Some(value) = preview(&pose) {
            value
                .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
                .map_err(err)?
        } else if smoothing > 0. {
            let copy = js_sys::Object::assign(&js_sys::Object::new(), &js_sys::Object::from(face));
            ui.local.update_value(|s| {
                let delta = now - s.last_time;
                if !s.last_face.is_undefined() && (0.0..500.).contains(&delta) {
                    let weight = 1. - (-delta / smoothing).exp();
                    for name in [
                        "yaw",
                        "pitch",
                        "roll",
                        "bodyPitch",
                        "bodyRoll",
                        "bodyYaw",
                        "gazeX",
                        "gazeY",
                    ] {
                        let key = JsValue::from_str(name);
                        let field =
                            |obj: &JsValue| Reflect::get(obj, &key).ok().and_then(|v| v.as_f64());
                        if let (Some(a), Some(b)) = (field(&s.last_face), field(&copy)) {
                            let _ = Reflect::set(&copy, &key, &(a + (b - a) * weight).into());
                        }
                    }
                }
                s.last_time = now;
                s.last_face = copy.clone().into();
            });
            copy.into()
        } else {
            face
        };
        let zoom = element::<HtmlInputElement>("zoom").value_as_number();
        let bridge = ui.local.with_value(|s| s.bridge.clone());
        let frame = Reflect::get(&bridge, &"frame".into())?.dyn_into::<Function>()?;
        let rendered = frame
            .call4(&bridge, &now.into(), &face, &speech, &zoom.into())?
            .is_truthy();
        if rendered {
            ui.desk
                .with_untracked(|d| {
                    ui.local.try_update_value(|s| {
                        s.program.as_mut().unwrap().paint(d.project.scene(), now)
                    })
                })
                .unwrap()?;
        }
        Ok(rendered)
    }
}
