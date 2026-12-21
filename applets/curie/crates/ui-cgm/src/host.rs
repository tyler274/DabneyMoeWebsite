//! Host integration hooks so `ui-cgm` and `ui-byok-llm` compile cleanly inside the
//! standalone `applets/curie` workspace with zero dependency on `ui-core`, while
//! letting `crates/ui` inject native external-link handling (for example Tauri).

use leptos::prelude::*;

/// Optional host hooks injected via Leptos context (`provide_context`).
#[derive(Clone, Copy, Default)]
pub struct CurieHostConfig {
    /// Optional native external-link opener (for example Tauri shell plugin).
    /// Returns `true` when the host handled the URL and default navigation should be prevented.
    pub open_external: Option<Callback<String, bool>>,
}

/// Dispatch an internal route or external URL to the host opener when configured.
///
/// Returns `false` when no host config is provided or when running in a plain browser.
#[must_use]
pub fn open_site_or_external(path_or_url: &str) -> bool {
    let Some(cfg) = use_context::<CurieHostConfig>() else {
        return false;
    };
    let Some(handler) = cfg.open_external else {
        return false;
    };
    handler.run(path_or_url.to_string())
}
