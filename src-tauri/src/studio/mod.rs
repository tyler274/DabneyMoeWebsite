//! Separate Linux entry point (`dabney-app --studio`). The ordinary desktop
//! and mobile builders never register any studio command, plugin or window.
mod output;
mod sync;

use gtk::prelude::*;
use tauri::{webview::NewWindowResponse, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webkit2gtk::{
    PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, UserMediaPermissionRequestExt,
    WebViewExt,
};

const LABEL: &str = "studio";
const STUDIO: &str = "tauri://localhost/studio/index.html";

fn authorize(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == LABEL && window.url().is_ok_and(|url| url.as_str() == STUDIO) {
        Ok(())
    } else {
        Err("Only the bundled Linux studio may use this command".into())
    }
}

fn configure(view: webkit2gtk::WebView, output: output::Output, probe: bool) {
    let settings = WebViewExt::settings(&view).expect("WebKit settings unavailable");
    settings.set_enable_media_stream(true);
    settings.set_enable_webrtc(true);
    if probe {
        settings.set_enable_mock_capture_devices(true);
        settings.set_media_playback_requires_user_gesture(false);
        settings.set_enable_write_console_messages_to_stdout(true);
    }
    view.connect_web_process_terminated(move |_, _| output.shutdown());
    view.connect_permission_request(move |view, request| {
        let Some(media) = request.downcast_ref::<UserMediaPermissionRequest>() else {
            request.deny();
            return true;
        };
        let audio = media.is_for_audio_device();
        let video = media.is_for_video_device();
        if view.uri().as_deref() != Some(STUDIO) || (!audio && !video) {
            request.deny();
        } else if probe {
            if settings.enables_mock_capture_devices() {
                request.allow();
            } else {
                request.deny();
            }
        } else {
            let parent = view
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Window>().ok());
            let device = match (audio, video) {
                (true, true) => "microphone and camera",
                (true, _) => "microphone",
                _ => "camera",
            };
            let prompt = gtk::MessageDialog::new(
                parent.as_ref(),
                gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
                gtk::MessageType::Question,
                gtk::ButtonsType::YesNo,
                &format!("Allow the local VTuber Studio to use your {device}?"),
            );
            prompt.set_default_response(gtk::ResponseType::No);
            let request = request.clone();
            prompt.connect_response(move |prompt, response| {
                if response == gtk::ResponseType::Yes {
                    request.allow();
                } else {
                    request.deny();
                }
                prompt.close();
            });
            prompt.show();
        }
        true
    });
}

// Managed only for explicit debug probes. The webview cannot supply a path
// or reopen an archive. Nothing is added to the app's bundled resources.
struct Probe(std::sync::Mutex<Option<Vec<u8>>>);

#[tauri::command]
fn studio_probe(
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    probe: tauri::State<'_, Probe>,
) -> Result<tauri::ipc::Response, String> {
    use tauri::ipc::Response;
    authorize(&window)?;
    match request.body() {
        tauri::ipc::InvokeBody::Json(value) if cfg!(debug_assertions) => {
            if value.get("privateModel").and_then(|v| v.as_bool()) == Some(true) {
                let zip = probe.0.lock().map_err(|_| "Probe unavailable")?.take();
                return Ok(match zip {
                    Some(bytes) => Response::new(bytes),
                    None => Response::new("null".to_owned()),
                });
            }
            if let Some(result) = value.get("result") {
                eprintln!("DABNEY_WEBVIEW_PROBE={result}");
            } else {
                eprintln!("WebKit probe: {value}");
            }
            Ok(Response::new("0".to_owned()))
        }
        tauri::ipc::InvokeBody::Raw(data)
            if cfg!(debug_assertions)
                && data.len() == 1280 * 720 * 4
                && data.starts_with(&[131, 164, 31, 255]) =>
        {
            Ok(Response::new(data.len().to_string()))
        }
        _ => Err("Binary probe failed".into()),
    }
}

pub(super) fn run() {
    let probe = cfg!(debug_assertions)
        && std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("--probe"));
    let context = tauri::generate_context!("studio/tauri.conf.json");
    assert!(
        context.config().build.dev_url.is_none(),
        "Studio cannot use a development server"
    );
    tauri::Builder::default()
        .manage(output::Output::default())
        .manage(sync::SyncState::default())
        .invoke_handler(tauri::generate_handler![
            sync::studio_sync,
            output::studio_loopbacks,
            output::studio_start,
            output::studio_stop,
            output::studio_video,
            output::studio_audio,
            studio_probe,
        ])
        .setup(move |app| {
            let builder =
                WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("studio/index.html".into()))
                    .title("Dabney VTuber Studio")
                    .inner_size(1360.0, 900.0)
                    .min_inner_size(700.0, 540.0)
                    .disable_drag_drop_handler()
                    .on_navigation(|url| url.as_str() == STUDIO)
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .on_page_load(|view, payload| {
                        if payload.event() == tauri::webview::PageLoadEvent::Started {
                            view.state::<output::Output>().shutdown();
                        }
                    });
            let builder = if probe {
                use std::{io::Read, os::unix::fs::PermissionsExt, path::Path};
                let mode = std::env::args_os().nth(3);
                let fixture = mode.as_deref() == Some(std::ffi::OsStr::new("--output-fixture"));
                let model = match mode.as_deref().and_then(|s| s.to_str()) {
                    Some("--private-zip-stdin") => Some(("zip", 8, b"PK\x03\x04")),
                    Some("--private-vrm-stdin") => Some(("vrm", 16, b"glTF")),
                    Some("--manual-glb") => Some(("glb", 0, b"glTF")),
                    _ => None,
                };
                if fixture || model.is_some() {
                    // Neither automatic publishing nor private imports belong in a login session.
                    let root = std::env::var("PIPEWIRE_RUNTIME_DIR")?;
                    let dir = Path::new(&root);
                    assert!(
                        root == std::env::var("HOME")?
                            && root == std::env::var("XDG_RUNTIME_DIR")?
                            && dir.canonicalize()? == dir
                            && dir.file_name().is_some_and(|s| s
                                .as_encoded_bytes()
                                .starts_with(b"studio-private-"))
                            && dir.metadata()?.permissions().mode() & 0o077 == 0
                            && std::env::var("PIPEWIRE_REMOTE")? == "pipewire-0"
                    );
                }
                let archive = if let Some((_, mib, magic)) = model.filter(|(_, mib, _)| *mib > 0) {
                    let limit = mib * 1024 * 1024;
                    let mut bytes = Vec::new();
                    std::io::stdin()
                        .take(limit as u64 + 1)
                        .read_to_end(&mut bytes)?;
                    if bytes.len() > limit || !bytes.starts_with(magic) {
                        return Err("Invalid or oversized private probe model".into());
                    }
                    Some(bytes)
                } else {
                    None
                };
                app.manage(Probe(std::sync::Mutex::new(archive)));
                let builder = if fixture {
                    // Replace only the boot controller so the fixture can mount
                    // the real WASM panel once, with synthetic program and audio.
                    builder.on_web_resource_request(|request, response| {
                        if request.uri().path() == "/studio/studio.js" {
                            *response.body_mut() =
                                std::borrow::Cow::Borrowed(include_bytes!("output-probe.js"));
                        }
                    })
                } else {
                    let kind = model.map_or("", |(kind, _, _)| kind);
                    builder.initialization_script(format!(
                        "(() => {{ const modelKind = '{kind}'; {} }})();",
                        include_str!("probe.js")
                    ))
                };
                builder.incognito(true)
            } else {
                builder
            };
            let window = builder.build()?;
            let output = app.state::<output::Output>().inner().clone();
            window.with_webview(move |webview| configure(webview.inner(), output, probe))?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<output::Output>().shutdown();
            }
        })
        .run(context)
        .expect("error running the Linux VTuber Studio");
}
