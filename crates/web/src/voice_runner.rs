//! Separate document and worker policy. Never wrap the Leptos router in these headers.
use axum::{body::Bytes, middleware, response::Html, routing::get, Router};
use http::{header::CONTENT_TYPE, HeaderValue};
use sha2::{Digest, Sha256};
use std::{net::SocketAddr, path::Path};

const CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self' blob:; connect-src 'self'; media-src blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const FILES: [(&str, &str, &str); 5] = [
    (
        "controller.wasm",
        "application/wasm",
        "9587510d1610f6eb0631bd164d089b3ecd84fbd9d8f5a7abdb0cfe778696cdc5",
    ),
    (
        "audiocpp_cli.js",
        "text/javascript",
        "f722c8feffc00553a6f5bdfbdbc0b56470ae2688d86ffc165387574e4cbf3047",
    ),
    (
        "audiocpp_cli.wasm",
        "application/wasm",
        "33053b77a2ddb4d7173792e66caa4e2892d4a71b79923b9adb88abe06c6d5ad0",
    ),
    (
        "target.wav",
        "audio/wav",
        "13d4c957156acd5f87457bc20c28edb4681cbf63c21f6fbce1c0855bd97ca01a",
    ),
    (
        "notices.txt",
        "text/plain; charset=utf-8",
        "398f679eae8c0c1f77092347206e06b2a061dc4f189dbdd1c4979a8bf0300c97",
    ),
];

type Runtime = Vec<(&'static str, &'static str, Bytes)>;

// Read once at startup: substitutions after verification must not change served bytes.
fn verified(dir: &Path) -> Option<Runtime> {
    FILES
        .iter()
        .map(|&(name, mime, pin)| {
            let path = dir.join(name);
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 8_000_000 {
                return None;
            }
            let data = std::fs::read(path).ok()?;
            (format!("{:x}", Sha256::digest(&data)) == pin).then(|| (name, mime, Bytes::from(data)))
        })
        .collect()
}

pub fn runtime(addr: SocketAddr) -> Option<Runtime> {
    let dir = std::env::var_os("VOICE_RUNTIME_DIR")?;
    // For local proof only. No runtime is provisioned in the public image.
    if addr.ip().is_loopback() {
        if let Some(bundle) = verified(Path::new(&dir)) {
            return Some(bundle);
        }
    }
    tracing::warn!("Voice generation requires a loopback listener and verified runtime");
    None
}

pub fn routes(runtime: Option<Runtime>) -> Router {
    let document = if runtime.is_some() {
        include_str!("../runner/index.html")
    } else {
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>Voice Lab</title><p>Local generation is not installed. <a href="/tools/voice-lab#listen">Listen to recorded comparisons</a></p></html>"#
    };
    let mut router = Router::new().route(
        "/tools/voice-lab/local",
        get(move || async move { Html(document) }),
    );
    if let Some(mut files) = runtime {
        files.extend([
            (
                "page.js",
                "text/javascript",
                Bytes::from_static(include_bytes!("../runner/page.js")),
            ),
            (
                "worker.js",
                "text/javascript",
                Bytes::from_static(include_bytes!("../runner/worker.js")),
            ),
            (
                "style.css",
                "text/css",
                Bytes::from_static(include_bytes!("../runner/style.css")),
            ),
        ]);
        for (name, mime, data) in files {
            router = router.route(
                &format!("/tools/voice-lab/{name}"),
                get(move || async move { ([(CONTENT_TYPE, mime)], data) }),
            );
        }
    }
    router.layer(middleware::map_response(
        |mut response: axum::response::Response| async move {
            for (key, value) in [
                ("cross-origin-opener-policy", "same-origin"),
                ("cross-origin-embedder-policy", "require-corp"),
                ("cross-origin-resource-policy", "same-origin"),
                ("content-security-policy", CSP),
                ("referrer-policy", "no-referrer"),
                ("x-content-type-options", "nosniff"),
                ("cache-control", "no-store"),
            ] {
                response
                    .headers_mut()
                    .insert(key, HeaderValue::from_static(value));
            }
            response
        },
    ))
}

// Exercise the same transition function in the ordinary web test gate and in
// the standalone WASM build. Formal correspondence can import this file too.
#[cfg(test)]
#[path = "../runner/generation.rs"]
mod generation;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn disabled_runner_exposes_no_runtime_or_worker() {
        let router = routes(None);
        for name in FILES
            .iter()
            .map(|f| f.0)
            .chain(["page.js", "worker.js", "model.gguf"])
        {
            let req = Request::get(format!("/tools/voice-lab/{name}"))
                .body(Body::empty())
                .unwrap();
            assert_eq!(router.clone().oneshot(req).await.unwrap().status(), 404);
        }
    }

    #[test]
    fn nonempty_files_are_not_provenance() {
        let dir = std::env::temp_dir().join(format!("voice-bad-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (name, _, _) in FILES {
            std::fs::write(dir.join(name), b"unverified").unwrap();
        }
        assert!(verified(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
