//! Desktop-only view and the small boundary to the Tauri host. The renderer
//! also ships in the browser, where this entry point is never mounted.
mod output;
mod sync;

use js_sys::{Function, Object, Promise, Reflect};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlElement;

thread_local! {
    static HOST: std::cell::RefCell<Option<JsValue>> = const { std::cell::RefCell::new(None) };
}

fn error(e: JsValue) -> String {
    e.as_string()
        .or_else(|| Reflect::get(&e, &"message".into()).ok()?.as_string())
        .unwrap_or_else(|| "Desktop operation unavailable".into())
}

fn property(target: &JsValue, key: &str) -> Result<JsValue, String> {
    Reflect::get(target, &key.into()).map_err(error)
}

fn host(key: &str) -> Result<JsValue, String> {
    let host = HOST
        .with(|host| host.borrow().clone())
        .ok_or("Studio closed")?;
    property(&host, key)
}

fn callback(key: &str, arg: &JsValue) -> Result<JsValue, String> {
    let f = host(key)?.dyn_into::<Function>().map_err(error)?;
    f.call1(&JsValue::UNDEFINED, arg).map_err(error)
}

async fn invoke(name: &str, args: Object) -> Result<JsValue, String> {
    let api = property(&window(), "__TAURI__")?;
    let core = property(&api, "core")?;
    let f = property(&core, "invoke")?
        .dyn_into::<Function>()
        .map_err(error)?;
    let response = f.call2(&core, &name.into(), &args).map_err(error)?;
    JsFuture::from(Promise::resolve(&response))
        .await
        .map_err(error)
}

fn get_project() -> Result<JsValue, String> {
    callback("getProject", &JsValue::UNDEFINED)
}

async fn load_project(project: JsValue) -> Result<(), String> {
    let result = callback("loadProject", &project)?;
    JsFuture::from(Promise::resolve(&result))
        .await
        .map_err(error)?;
    Ok(())
}

fn report(message: &str) {
    let _ = callback("report", &message.into());
}

#[wasm_bindgen]
pub struct Desktop {
    unmount: Option<Box<dyn FnOnce()>>,
}

#[wasm_bindgen]
impl Desktop {
    pub fn destroy(&mut self) {
        if let Some(unmount) = self.unmount.take() {
            unmount();
            HOST.with(|host| host.take());
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.destroy()
    }
}

#[wasm_bindgen(js_name = mountDesktop)]
pub fn mount_desktop(root: HtmlElement, options: JsValue) -> Result<Desktop, JsValue> {
    if window().location().href()? != "tauri://localhost/studio/index.html"
        || property(&window(), "__TAURI__")?.is_undefined()
        || HOST.with(|host| host.borrow().is_some())
    {
        return Err("Requires a dedicated Linux studio window".into());
    }
    HOST.with(|host| host.replace(Some(options)));
    let handle = leptos::mount::mount_to(root, || {
        view! {
            <output::Broadcast/>
            <sync::SyncPanel/>
        }
    });
    Ok(Desktop {
        unmount: Some(Box::new(move || drop(handle))),
    })
}
