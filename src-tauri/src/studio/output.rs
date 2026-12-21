use std::{
    ffi::{c_char, c_void, CString},
    fs,
    path::Path,
    ptr::NonNull,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{
    ipc::{InvokeBody, Request},
    State, WebviewWindow,
};

use super::authorize;

const VIDEO: usize = 1280 * 720 * 4;
const MAX_AUDIO: usize = 2048 * 4;
const TIMEOUT: Duration = Duration::from_secs(3);

unsafe extern "C" {
    fn studio_open(camera: bool, mic: bool, loopback: *const c_char) -> *mut c_void;
    fn studio_send(output: *mut c_void, audio: bool, data: *const u8, len: usize) -> bool;
    fn studio_close(output: *mut c_void);
}

struct Device(NonNull<c_void>);

// The handle is exclusively owned, accessed under the session mutex, and the
// PipeWire thread loop is locked by the C bridge for all buffer operations.
unsafe impl Send for Device {}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: this is the only owner. Close joins the loop before freeing.
        unsafe { studio_close(self.0.as_ptr()) };
    }
}

#[derive(Serialize)]
pub(super) struct Loopback {
    id: String,
    name: String,
}

fn detect(root: &Path) -> Vec<Loopback> {
    let mut devices = Vec::new();
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if id
            .strip_prefix("video")
            .is_none_or(|n| n.parse::<u32>().is_err())
            || !entry.path().join("format").is_file()
        {
            continue;
        }
        // v4l2loopback exposes a 'format' attribute in the virtual class. Its
        // device label is user-defined; never infer identity from that label.
        if let Ok(name) = fs::read_to_string(entry.path().join("name")) {
            devices.push(Loopback {
                id,
                name: name.trim().to_string(),
            });
        }
    }
    devices
}

fn loopbacks() -> Vec<Loopback> {
    detect(Path::new("/sys/devices/virtual/video4linux"))
}

#[tauri::command]
pub(super) fn studio_loopbacks(window: WebviewWindow) -> Result<Vec<Loopback>, String> {
    authorize(&window)?;
    Ok(loopbacks())
}

struct Session {
    device: Device,
    video: Option<Instant>,
    audio: Option<Instant>,
}

#[derive(Default)]
struct Publisher {
    generation: u32,
    session: Option<Session>,
}

impl Publisher {
    fn start(&mut self, camera: &str, mic: bool) -> Result<u32, String> {
        if self.session.is_some() {
            return Err("Output already active".into());
        }
        let path = match camera {
            "off" if !mic => return Err("Choose a camera or microphone first".into()),
            "off" | "pipewire" => None,
            id if loopbacks().iter().any(|d| d.id == id) => {
                Some(CString::new(format!("/dev/{id}")).map_err(|_| "Invalid device")?)
            }
            _ => return Err("Selected v4l2loopback is unavailable".into()),
        };
        // SAFETY: the optional path lives throughout this call. The C side
        // opens the descriptor synchronously and never retains the pointer.
        let raw = unsafe {
            studio_open(
                camera == "pipewire",
                mic,
                path.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            )
        };
        let device = Device(
            NonNull::new(raw)
                .ok_or("Cannot open output. Check PipeWire or the selected loopback device.")?,
        );
        self.generation = self.generation.wrapping_add(1);
        let now = Instant::now();
        self.session = Some(Session {
            device,
            video: (camera != "off").then_some(now),
            audio: mic.then_some(now),
        });
        Ok(self.generation)
    }

    fn send(&mut self, audio: bool, bytes: &[u8]) -> Result<(), String> {
        let (header, data) = bytes.split_at_checked(4).ok_or("Missing session")?;
        if header != self.generation.to_le_bytes() {
            return Err("Expired output session".into());
        }
        let session = self.session.as_mut().ok_or("Output stopped")?;
        let valid = if audio {
            session.audio.is_some()
                && !data.is_empty()
                && data.len() <= MAX_AUDIO
                && data.len().is_multiple_of(4)
        } else {
            session.video.is_some() && data.len() == VIDEO
        };
        if !valid {
            return Err("Invalid output format or disabled route".into());
        }
        // SAFETY: size checked above. studio_send copies into preallocated
        // storage and never retains pointers to the incoming IPC payload.
        if !unsafe { studio_send(session.device.0.as_ptr(), audio, data.as_ptr(), data.len()) } {
            self.session = None;
            return Err("Output device lost".into());
        }
        let clock = if audio {
            &mut session.audio
        } else {
            &mut session.video
        };
        *clock = Some(Instant::now());
        Ok(())
    }

    fn expire(&mut self, now: Instant) {
        if let Some(session) = &self.session {
            if [session.video, session.audio]
                .into_iter()
                .flatten()
                .any(|t| now.duration_since(t) >= TIMEOUT)
            {
                self.session = None;
            }
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Output(Arc<Mutex<Publisher>>);

impl Output {
    pub fn shutdown(&self) {
        if let Ok(mut publisher) = self.0.lock() {
            publisher.session = None;
        }
    }

    fn start(self, camera: &str, mic: bool) -> Result<u32, String> {
        let generation = self
            .0
            .lock()
            .map_err(|_| "Output unavailable")?
            .start(camera, mic)?;
        // A dead renderer cannot fire pagehide. Revoke both devices on loss
        // of either stream even when the parent window is still alive.
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Ok(mut publisher) = self.0.lock() else {
                break;
            };
            if publisher.generation != generation || publisher.session.is_none() {
                break;
            }
            publisher.expire(Instant::now());
        });
        Ok(generation)
    }

    fn send(&self, audio: bool, request: Request<'_>) -> Result<(), String> {
        let InvokeBody::Raw(data) = request.body() else {
            return Err("Binary payload required".into());
        };
        self.0
            .lock()
            .map_err(|_| "Output unavailable")?
            .send(audio, data)
    }
}

#[tauri::command]
pub(super) async fn studio_start(
    window: WebviewWindow,
    output: State<'_, Output>,
    camera: String,
    mic: bool,
) -> Result<u32, String> {
    authorize(&window)?;
    let output = output.inner().clone();
    tauri::async_runtime::spawn_blocking(move || output.start(&camera, mic))
        .await
        .map_err(|_| "Output startup failed")?
}

#[tauri::command]
pub(super) fn studio_stop(
    window: WebviewWindow,
    output: State<'_, Output>,
    session: u32,
) -> Result<(), String> {
    authorize(&window)?;
    let mut publisher = output.0.lock().map_err(|_| "Output unavailable")?;
    if publisher.generation == session {
        publisher.session = None;
    }
    Ok(())
}

#[tauri::command]
pub(super) fn studio_video(
    window: WebviewWindow,
    output: State<'_, Output>,
    request: Request<'_>,
) -> Result<(), String> {
    authorize(&window)?;
    output.send(false, request)
}

#[tauri::command]
pub(super) fn studio_audio(
    window: WebviewWindow,
    output: State<'_, Output>,
    request: Request<'_>,
) -> Result<(), String> {
    authorize(&window)?;
    output.send(true, request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_detection_ignores_labels_and_non_loopback_paths() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["video123", "video1", "video3foo", "audio4"] {
            let dev = dir.path().join(name);
            fs::create_dir(&dev).unwrap();
            fs::write(dev.join("name"), "Personal label\n").unwrap();
            if name != "video1" {
                fs::write(dev.join("format"), "").unwrap();
            }
        }
        let devices = detect(dir.path());
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "video123");
        assert_eq!(devices[0].name, "Personal label");
        let mut p = Publisher::default();
        assert!(p.start("/dev/video1", false).is_err());
        assert!(p.start("off", false).is_err());
        assert!(p.send(true, &[0; 3]).is_err());
    }
}
