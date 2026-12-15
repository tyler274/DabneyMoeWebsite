//! Core shared UI primitives, i18n, consent, analytics, citations, dashboard layout,
//! and static site data for `dabney.moe`.
#![recursion_limit = "512"]

pub mod agent_chat;
pub mod analytics;
pub mod chart_citations;
pub mod commissions_data;
pub mod consent;
pub mod dashboard_layout;
pub mod data;
pub mod i18n;
pub mod info_tip;

/// Presentation mode shared between the full dabney.moe website and the
/// standalone zero-PHI mobile/desktop clinical demo app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppShellMode {
    /// Full dabney.moe web experience (resume homepage at `/`, optional web consent/analytics).
    Website,
    /// Standalone Dabney.moe Clinical & Patient Demo app: lands directly on the
    /// synthetic zero-PHI Patient Demo, uses mobile-first clinical suite chrome,
    /// and disables cookies/analytics/telemetry completely.
    ClinicalDemoApp,
}

pub const EMAIL: &str = "tp@dabney.moe";
pub const GITHUB: &str = "https://github.com/tyler274";
pub const LINKEDIN: &str = "https://linkedin.com/in/tyler-port-9a795455";

/// Public, externally-resolvable site origin and resume URL. Used when handing downloads
/// off to the system browser from the Tauri app, since bundled assets live at
/// the internal `tauri.localhost` origin that an external browser cannot reach.
pub const SITE_ORIGIN: &str = "https://dabney.moe";
pub const RESUME_PUBLIC_URL: &str = "https://dabney.moe/resume.pdf";

/// On WASM builds, attempt to open `url` via the Tauri opener plugin, exposed
/// on `window.__TAURI__` (requires `app.withGlobalTauri = true`). Returns `true`
/// if the call was dispatched (so the caller can `prevent_default` on the
/// originating DOM event), `false` otherwise (e.g. running in a plain browser;
/// let the standard `href` behaviour take over).
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn try_tauri_open(url: &str) -> bool {
    use js_sys::{Function, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    let win = match web_sys::window() {
        Some(w) => w,
        None => return false,
    };
    let tauri =
        Reflect::get(win.as_ref(), &JsValue::from_str("__TAURI__")).unwrap_or(JsValue::UNDEFINED);
    if tauri.is_undefined() || tauri.is_null() {
        return false;
    }

    // Preferred path: the opener plugin's guest JS, `opener.openUrl(url)`.
    let opener = Reflect::get(&tauri, &JsValue::from_str("opener")).unwrap_or(JsValue::UNDEFINED);
    if !opener.is_undefined() && !opener.is_null() {
        let open_url =
            Reflect::get(&opener, &JsValue::from_str("openUrl")).unwrap_or(JsValue::UNDEFINED);
        if let Some(f) = open_url.dyn_ref::<Function>() {
            if f.call1(&opener, &JsValue::from_str(url)).is_ok() {
                return true;
            }
        }
    }

    // Fallback: the core IPC bridge, invoking the plugin command directly.
    let core = Reflect::get(&tauri, &JsValue::from_str("core")).unwrap_or(JsValue::UNDEFINED);
    if core.is_undefined() || core.is_null() {
        return false;
    }
    let invoke = Reflect::get(&core, &JsValue::from_str("invoke")).unwrap_or(JsValue::UNDEFINED);
    let invoke = match invoke.dyn_ref::<Function>() {
        Some(f) => f,
        None => return false,
    };
    let args = Object::new();
    let _ = Reflect::set(&args, &JsValue::from_str("path"), &JsValue::from_str(url));
    invoke
        .call2(
            &core,
            &JsValue::from_str("plugin:opener|open_url"),
            args.as_ref(),
        )
        .is_ok()
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn open_site_or_external(path_or_url: &str) -> bool {
    let target = if path_or_url.starts_with('/') {
        format!("{SITE_ORIGIN}{path_or_url}")
    } else {
        path_or_url.to_string()
    };
    try_tauri_open(&target)
}

#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[allow(dead_code)]
pub fn open_site_or_external(_path_or_url: &str) -> bool {
    false
}
