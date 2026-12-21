//! Mount the shipped Leptos panel in an ephemeral WebKit view. There is no
//! native IPC handler, so even a failing test cannot start Git or a publisher.
#![cfg(target_os = "linux")]

use gtk::{gio, glib, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Duration};
use webkit2gtk::{SecurityManagerExt, URISchemeRequestExt, WebContextExt, WebViewExt};

#[test]
#[ignore = "requires a private Xvfb display and built Studio WASM"]
fn sync_panel() {
    gtk::init().unwrap();
    let context = webkit2gtk::WebContext::new_ephemeral();
    let security = context.security_manager().unwrap();
    security.register_uri_scheme_as_secure("tauri");
    security.register_uri_scheme_as_cors_enabled("tauri");
    context.register_uri_scheme("tauri", |req| {
        let (body, mime): (&[u8], _) = match req.path().as_deref() {
            Some("/studio/index.html") => (
                b"<!doctype html><main></main><script type=module src='./sync.mjs'></script>",
                "text/html",
            ),
            Some("/studio/sync.mjs") => (
                include_bytes!("../../scripts/test-vtuber-desktop-sync.mjs"),
                "text/javascript",
            ),
            Some("/studio/renderer.js") => (
                include_bytes!("../../public/vtuber/studio/renderer.js"),
                "text/javascript",
            ),
            Some("/studio/renderer_bg.wasm") => (
                include_bytes!("../../public/vtuber/studio/renderer_bg.wasm"),
                "application/wasm",
            ),
            _ => (b"", "text/plain"),
        };
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(body));
        req.finish(&stream, body.len() as i64, Some(mime));
    });
    let view = webkit2gtk::WebView::with_context(&context);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.add(&view);
    window.show_all();
    let result = Rc::new(RefCell::new(String::from("Timed out")));
    let outcome = result.clone();
    view.connect_notify_local(Some("title"), move |view, _| {
        if let Some(title) = view.title().filter(|title| !title.is_empty()) {
            outcome.replace(title.to_string());
            gtk::main_quit();
        }
    });
    glib::timeout_add_local_once(Duration::from_secs(20), gtk::main_quit);
    view.load_uri("tauri://localhost/studio/index.html");
    gtk::main();
    assert_eq!(&*result.borrow(), "PASS");
}
