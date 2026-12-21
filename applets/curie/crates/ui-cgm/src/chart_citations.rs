//! Minimal anchor-scrolling helper kept local to `ui-cgm` so the standalone
//! `applets/curie` workspace has zero dependency on `ui-core`.

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn scroll_element_into_view(dom_id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(dom_id))
    {
        el.scroll_into_view();
    }
}

/// Smoothly scroll the element with `dom_id` into view in browser builds.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn scroll_to_record_anchor(dom_id: &str) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let id = dom_id.trim_start_matches('#').to_string();
    if id.is_empty() {
        return;
    }

    if let Some(window) = web_sys::window() {
        let id_for_raf = id.clone();
        let closure = Closure::once(Box::new(move || {
            scroll_element_into_view(&id_for_raf);
        }) as Box<dyn FnMut()>);

        if window
            .request_animation_frame(closure.as_ref().unchecked_ref())
            .is_ok()
        {
            closure.forget();
            return;
        }
    }

    scroll_element_into_view(&id);
}

#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[allow(dead_code)]
pub fn scroll_to_record_anchor(_dom_id: &str) {}
