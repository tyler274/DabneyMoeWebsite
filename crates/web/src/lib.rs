//! WASM hydration entry point and clinical API routing for the web build.
#![recursion_limit = "1024"]
//!
//! cargo-leptos compiles this crate as a `cdylib` with the `hydrate` feature
//! and ships the resulting `dabney.wasm` to the browser, where it hydrates the
//! server-rendered markup produced by `ui::shell`.

#[cfg(feature = "ssr")]
pub mod clinical_proxy;
#[cfg(feature = "ssr")]
pub mod ehr_roi_api;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(ui::App);
}

#[cfg(feature = "ssr")]
pub fn mount_removed_pages<S>(router: axum::Router<S>) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    async fn gone() -> impl axum::response::IntoResponse {
        (
            axum::http::StatusCode::GONE,
            [
                ("cache-control", "no-store"),
                ("x-robots-tag", "noindex, nofollow, noarchive"),
            ],
            "This page has been removed.",
        )
    }
    router
        .route("/koizetsu", axum::routing::get(gone))
        .route("/koizetsu/", axum::routing::get(gone))
}

/// Legacy `/coda` showcase URLs, published by earlier versions of this site
/// and by older documentation, mapped to their current homes.
#[cfg(feature = "ssr")]
pub const LEGACY_REDIRECTS: &[(&str, &str)] = &[
    ("/coda", "/clinical"),
    ("/coda/", "/clinical"),
    ("/coda/{*rest}", "/clinical"),
    ("/coda/physician", "/clinical/physician"),
    ("/coda/physician/", "/clinical/physician"),
    ("/coda/physician/{*rest}", "/clinical/physician"),
];

/// Answers each [`LEGACY_REDIRECTS`] route with `301 Moved Permanently`.
#[cfg(feature = "ssr")]
pub fn mount_legacy_redirects<S>(router: axum::Router<S>) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    LEGACY_REDIRECTS
        .iter()
        .fold(router, |router, &(path, location)| {
            router.route(
                path,
                axum::routing::get(move || async move {
                    (
                        axum::http::StatusCode::MOVED_PERMANENTLY,
                        [(axum::http::header::LOCATION, location)],
                    )
                }),
            )
        })
}

#[cfg(feature = "ssr")]
pub fn mount_ownership_json<S>(router: axum::Router<S>) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    async fn ownership_json() -> impl axum::response::IntoResponse {
        (
            axum::http::StatusCode::OK,
            [
                (
                    axum::http::header::CONTENT_TYPE,
                    "application/json; charset=utf-8",
                ),
                (axum::http::header::CACHE_CONTROL, "public, max-age=300"),
            ],
            ui::ownership::OWNERSHIP_METRICS_JSON,
        )
    }
    router.route("/ownership.json", axum::routing::get(ownership_json))
}

/// Mount the model-free Trunk viewer and the standalone recording studio
/// under separate `/vtuber/demo/` and `/vtuber/studio/` roots.
#[cfg(feature = "ssr")]
pub fn mount_vtuber_demo_static<S>(router: axum::Router<S>, site_root: &str) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    use axum::http::Method;
    use axum::middleware::{from_fn, Next};
    use axum::response::{IntoResponse, Redirect};
    use std::path::PathBuf;

    let demo_dir = PathBuf::from(site_root).join("vtuber/demo");

    let redirect_demo_root = |req: axum::extract::Request, next: Next| async move {
        if let Some(root) = [ui::vtuber::DEMO_HREF, ui::vtuber::STUDIO_HREF]
            .into_iter()
            .find(|root| {
                matches!(*req.method(), Method::GET | Method::HEAD)
                    && req.uri().path() == root.trim_end_matches('/')
            })
        {
            let target = match req.uri().query() {
                Some(q) if !q.is_empty() => format!("{root}?{q}"),
                _ => root.to_string(),
            };
            return Redirect::permanent(&target).into_response();
        }
        next.run(req).await
    };

    let demo_service = axum::Router::new()
        .fallback_service(tower_http::services::ServeDir::new(demo_dir))
        .layer(from_fn(vtuber_demo_headers))
        .layer(tower_http::compression::CompressionLayer::new());

    let studio = axum::Router::new()
        .fallback_service(tower_http::services::ServeDir::new(
            PathBuf::from(site_root).join("vtuber/studio"),
        ))
        .layer(from_fn(vtuber_demo_headers))
        .layer(tower_http::compression::CompressionLayer::new());
    router
        .nest_service(ui::vtuber::STUDIO_HREF.trim_end_matches('/'), studio)
        .nest_service(ui::vtuber::DEMO_HREF.trim_end_matches('/'), demo_service)
        .layer(from_fn(redirect_demo_root))
}

/// Trunk content-hashes the script and WebAssembly file names, so those are
/// immutable, while the page and the notices are revalidated. Nix store files
/// all carry the same 1970 mtime, so it cannot validate a cached copy.
#[cfg(feature = "ssr")]
async fn vtuber_demo_headers(
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::{header, HeaderValue};

    req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    req.headers_mut().remove(header::IF_UNMODIFIED_SINCE);
    let content_hashed = req.uri().path().starts_with("/ayagami-demo-")
        && [".js", ".wasm"]
            .iter()
            .any(|extension| req.uri().path().ends_with(extension));

    let mut resp = next.run(req).await;
    resp.headers_mut().remove(header::LAST_MODIFIED);
    if resp.status().is_success() {
        let cache_value = if content_hashed {
            HeaderValue::from_static("public, max-age=31536000, immutable")
        } else {
            HeaderValue::from_static("no-cache")
        };
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, cache_value);
    }
    resp
}

#[cfg(feature = "ssr")]
pub fn mount_dux_static<S>(router: axum::Router<S>, site_root: &str) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    use axum::http::Method;
    use axum::middleware::{from_fn, Next};
    use axum::response::{IntoResponse, Redirect};
    use std::path::PathBuf;

    let dux_dir = PathBuf::from(site_root).join("dux");

    let redirect_dux_root = |req: axum::extract::Request, next: Next| async move {
        if matches!(*req.method(), Method::GET | Method::HEAD) && req.uri().path() == "/dux" {
            let target = match req.uri().query() {
                Some(q) if !q.is_empty() => format!("/dux/?{q}"),
                _ => "/dux/".to_string(),
            };
            return Redirect::permanent(&target).into_response();
        }
        next.run(req).await
    };

    let static_router = axum::Router::new()
        .fallback_service(tower_http::services::ServeDir::new(dux_dir))
        .layer(from_fn(dux_static_cache_headers))
        .layer(tower_http::compression::CompressionLayer::new());

    router
        .nest_service("/dux", static_router)
        .layer(from_fn(redirect_dux_root))
}

#[cfg(feature = "ssr")]
async fn dux_static_cache_headers(
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::{header, HeaderValue};

    // Nix store files carry mtime = 1970-01-01 00:00:01 UTC; strip conditional
    // mtime headers so browsers with an older 1970 cache entry never get a
    // false `304 Not Modified` across deployments, and strip `Last-Modified`
    // from responses to prevent multi-year RFC 9111 heuristic freshness.
    req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    req.headers_mut().remove(header::IF_UNMODIFIED_SINCE);

    let path = req.uri().path().to_owned();
    let has_version_query = req
        .uri()
        .query()
        .is_some_and(|q| q.split('&').any(|kv| kv.starts_with("v=") && kv.len() > 2));

    let mut resp = next.run(req).await;
    resp.headers_mut().remove(header::LAST_MODIFIED);

    if resp.status().is_success() {
        let is_html = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.starts_with("text/html"));
        let immutable = !is_html && (has_version_query || path.starts_with("/assets/"));
        let cache_value = if immutable {
            HeaderValue::from_static("public, max-age=31536000, immutable")
        } else {
            HeaderValue::from_static("no-cache")
        };
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, cache_value);
    }
    resp
}

#[cfg(feature = "ssr")]
pub fn mount_clinical_api_routes<S>(
    router: axum::Router<S>,
    api_proxy: Option<clinical_proxy::ClinicalApiProxyConfig>,
) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    match api_proxy {
        Some(cfg) => router.merge(clinical_proxy::clinical_api_proxy_router(cfg)),
        None => {
            let roi_webhook =
                ehr_roi_api::RoiWebhookConfig::from_env(|key| std::env::var(key).ok())
                    .unwrap_or_else(|err| {
                        tracing::warn!(error = %err, "ignoring invalid ROI_DISPATCH_WEBHOOK_URL");
                        None
                    });
            let is_prod = std::env::var("K_SERVICE").is_ok()
                || std::env::var("LEPTOS_ENV")
                    .ok()
                    .as_deref()
                    .is_some_and(|v| v.eq_ignore_ascii_case("PROD"));
            let combined =
                clinical_workspace::api::router().merge(ehr_roi_api::router(roi_webhook, !is_prod));
            router.nest_service(clinical_proxy::CLINICAL_API_PREFIX, combined)
        }
    }
}

/// Computes and caches the lowercase SHA-256 hex digest of the canonical
/// `/elysian/book` reader manifest JSON.
#[cfg(feature = "ssr")]
pub fn elysian_book_bundle_sha256_hex() -> &'static str {
    use sha2::{Digest, Sha256};
    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let payload = ui::elysian_book::canonical_manifest_json();
        let hash = Sha256::digest(payload.as_bytes());
        let mut hex = String::with_capacity(64);
        for b in hash {
            hex.push_str(&format!("{b:02x}"));
        }
        hex
    })
}

/// Mounts the `elysian.book_web_reader_api.v1` JSON endpoints under `/elysian/book/api`.
#[cfg(feature = "ssr")]
pub fn mount_elysian_book_api<S>(router: axum::Router<S>) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    use axum::extract::Query;
    use axum::http::StatusCode;
    use axum::response::{IntoResponse, Json};
    use std::collections::BTreeMap;

    async fn api_contract() -> impl IntoResponse {
        let contract = ui::elysian_book::build_api_contract(
            ui::elysian_book::WEB_READER_ROUTE_BASE,
            elysian_book_bundle_sha256_hex().to_string(),
        );
        (StatusCode::OK, Json(contract))
    }

    async fn api_chapters() -> impl IntoResponse {
        (StatusCode::OK, Json(ui::elysian_book::sample_chapters()))
    }

    async fn api_tooltips() -> impl IntoResponse {
        let rendered: Vec<ui::elysian_book::RenderedTooltip> = ui::elysian_book::sample_tooltips()
            .iter()
            .map(ui::elysian_book::render_tooltip_html)
            .collect();
        (StatusCode::OK, Json(rendered))
    }

    async fn api_seek(Query(params): Query<BTreeMap<String, String>>) -> impl IntoResponse {
        let Some(raw_ms) = params.get("ms") else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "missing required query parameter 'ms'"})),
            );
        };
        let Ok(ms) = raw_ms.parse::<u64>() else {
            return (
                StatusCode::BAD_REQUEST,
                Json(
                    serde_json::json!({"error": "query parameter 'ms' must be an unsigned integer"}),
                ),
            );
        };
        let resp = ui::elysian_book::seek_anchor_ms(&ui::elysian_book::sample_anchors(), ms);
        (StatusCode::OK, Json(serde_json::to_value(resp).unwrap()))
    }

    router
        .route("/elysian/book/api", axum::routing::get(api_contract))
        .route(
            "/elysian/book/api/chapters",
            axum::routing::get(api_chapters),
        )
        .route(
            "/elysian/book/api/tooltips",
            axum::routing::get(api_tooltips),
        )
        .route("/elysian/book/api/seek", axum::routing::get(api_seek))
}

/// Computes the Leptos Axum route list once per test process.
///
/// `leptos_axum::generate_route_list` constructs `leptos_server::SuppressResourceLoad`,
/// which toggles a process-global `AtomicBool` (`IS_SUPPRESSING_RESOURCE_LOAD`) while
/// walking routes. Calling `generate_route_list` concurrently from parallel tests races
/// with SSR `<Suspense>`/`Resource` loads on other threads and can stall them forever.
#[cfg(all(test, feature = "ssr"))]
pub(crate) fn test_route_list() -> Vec<leptos_axum::AxumRouteListing> {
    static ROUTES: std::sync::OnceLock<Vec<leptos_axum::AxumRouteListing>> =
        std::sync::OnceLock::new();
    ROUTES
        .get_or_init(|| leptos_axum::generate_route_list(ui::App))
        .clone()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use axum::body::{to_bytes, Body};
    use axum::extract::Request as AxumRequest;
    use axum::http::{header, Method, Request, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use futures_util::stream;
    use std::convert::Infallible;
    use tower::ServiceExt;

    use super::clinical_proxy::ClinicalApiProxyConfig;
    use super::mount_clinical_api_routes;

    #[test]
    fn app_exposes_at_least_one_route() {
        let routes = crate::test_route_list();
        assert!(
            !routes.is_empty(),
            "expected the router to expose at least one route"
        );
    }

    #[tokio::test]
    async fn legacy_coda_urls_redirect_permanently_to_clinical() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = super::mount_legacy_redirects(Router::new())
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        for (path, location) in [
            ("/coda", "/clinical"),
            ("/coda/", "/clinical"),
            ("/coda/invite", "/clinical"),
            ("/coda/some/deep/path", "/clinical"),
            ("/coda?source=old-link", "/clinical"),
            ("/coda/physician", "/clinical/physician"),
            ("/coda/physician/", "/clinical/physician"),
            ("/coda/physician/api/health", "/clinical/physician"),
        ] {
            for method in [Method::GET, Method::HEAD] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method.clone())
                            .uri(path)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status(),
                    StatusCode::MOVED_PERMANENTLY,
                    "{method} {path}"
                );
                assert_eq!(
                    response.headers()[header::LOCATION],
                    location,
                    "{method} {path}"
                );
            }
        }

        // Valid routes are untouched.
        for path in ["/", "/clinical", "/clinical/physician"] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
        }
    }

    #[tokio::test]
    async fn unknown_routes_render_not_found_with_404() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder()
            .output_name("dabney")
            .site_root("target/site-test-does-not-exist")
            .build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .fallback(leptos_axum::file_and_error_handler(ui::shell))
            .with_state(options);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/definitely-not-a-route")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("Page not found"));
        assert!(html.contains("<title>Page not found | dabney.moe</title>"));
        assert!(html.contains(r#"name="robots" content="noindex""#));
        // The home page's sections are not rendered at the wrong address.
        assert!(!html.contains(r#"id="about""#));
        assert!(!html.contains(r#"id="contact""#));
    }

    #[tokio::test]
    async fn footer_links_clinical_and_nav_menus_expose_menuitem_links() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);
        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        let footer = html.split("<footer").nth(1).expect("shared footer");
        assert!(footer.contains(r#"href="/clinical""#));
        assert!(footer.contains(r#"href="/ownership""#));
        // "Built with" sits on its own line, not after a dangling middot.
        let links = footer.split("Built with").next().unwrap();
        assert!(links.ends_with(r#"<p class="text-xs text-slate-400">"#));
        // Both dropdown buttons start closed and are announced as menus.
        assert_eq!(html.matches(r#"aria-haspopup="menu""#).count(), 2);
        assert_eq!(html.matches(r#"aria-expanded="false""#).count(), 3);
        assert!(!html.contains(r#"role="menuitem""#), "menus start closed");
    }

    #[tokio::test]
    async fn removed_creator_page_is_gone_without_content_or_navigation() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = super::mount_removed_pages(Router::new())
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);
        for path in ["/koizetsu", "/koizetsu/", "/koizetsu?source=old-link"] {
            for method in [Method::GET, Method::HEAD] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method.clone())
                            .uri(path)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::GONE);
                assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
                assert_eq!(
                    response.headers()["x-robots-tag"],
                    "noindex, nofollow, noarchive"
                );
                let body = to_bytes(response.into_body(), 1024).await.unwrap();
                if method == Method::HEAD {
                    assert!(body.is_empty());
                } else {
                    assert_eq!(body.as_ref(), b"This page has been removed.");
                }
            }
        }
        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        assert!(!String::from_utf8(body.to_vec())
            .unwrap()
            .to_lowercase()
            .contains("koizetsu"));
    }

    #[tokio::test]
    async fn removed_community_pages_return_404_without_home_links() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder()
            .output_name("dabney")
            .site_root("target/nonexistent-removed-pages-root")
            .build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .fallback(leptos_axum::file_and_error_handler(ui::shell))
            .with_state(options);

        for path in [
            "/creators",
            "/creators/",
            "/creators?source=footer",
            "/community-activity",
            "/community-activity/",
            "/community-activity?source=footer",
        ] {
            for method in [Method::GET, Method::HEAD] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method.clone())
                            .uri(path)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
                let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
                if method == Method::GET {
                    let html = String::from_utf8(body.to_vec()).unwrap();
                    assert!(html.contains("Page not found"), "{path}");
                    assert!(!html.contains("mnnaz05"), "{path}");
                    assert!(!html.contains("Creators | dabney.moe"), "{path}");
                } else {
                    assert!(body.is_empty(), "HEAD {path}");
                }
            }
        }

        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(!html.contains("/creators"));
        assert!(!html.contains("/community-activity"));
        assert!(html.contains("href=\"/community-policy\""));
        let head = html.split("</head>").next().expect("document head");
        assert!(head.contains("Tyler Port - Freelance Software Engineer"));
        assert!(head.contains("https://dabney.moe/photos/tyler-dunes.jpg"));
        assert!(!head.contains("mnnaz05"));
    }

    #[tokio::test]
    async fn community_policy_is_server_rendered_and_linked_from_home() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        for path in ["/community-policy", "/"] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
            let html = String::from_utf8(body.to_vec()).unwrap();
            assert!(html.contains("href=\"/community-policy\""), "{path}");
            assert!(html.contains("Community policy"), "{path}");
            if path == "/community-policy" {
                for text in [
                    "Community Data and Sharing Policy",
                    "outside Discord",
                    "any previous AI use are not yet documented",
                    "not a complete data-handling disclosure",
                    "AI model training or fine-tuning",
                    "AI retrieval or reference, human training, and memorial preservation",
                    "intended purposes, not a claim",
                    "consent controls are implemented",
                    "Accepting the server rules is permission to archive and publicly publish",
                    "Remaining in the server without accepting the rules is not consent",
                    "is not permission to use them for AI",
                    "impersonate a participant with AI",
                    "each require separate, affirmative permission",
                    "Public sharing by accepting the server rules",
                    "Since November 22, 2026",
                    "Your Discord display name and user ID",
                    "which search engines may also index",
                    "Only messages from authors who have accepted the rules are published",
                    "consent to publication is not consent to an AI or training use",
                    "covers messages you posted before accepting",
                    "Until a member accepts, their earlier messages are not covered",
                    "continued membership, or silence is not acceptance",
                    "Public posting rests on acceptance of the server rules",
                    "private health, legal, or contact",
                    "Contact server moderators",
                    "Deletion capabilities and timelines",
                    "does not promise deletion from every copy",
                    "model unlearning",
                    "We cannot guarantee removal",
                    "new uses require renewed permission",
                    "Silence is not agreement",
                    "all server messages are logged",
                    "logging alone is not permission for public posting or AI uses",
                    "Community activity dashboard",
                    "Public dashboard snapshots will not include any of that material",
                    "Server message logging and the separately tracked searchable archive are not part",
                    "planned community activity dashboard",
                    "does not establish that a listener is active",
                    "message bodies, attachments, searchable conversation archives, tokens",
                    "private consent records, or backup material",
                    "separately tracked searchable archive",
                    "does not authorize posting chats",
                    "Contributing to aggregate activity statistics",
                    "Publishing identified message counts",
                    "Collecting Discord-reported presence",
                    "Publishing identified presence history",
                    "Agreement to one scope does not authorize another",
                    "Participation in the community does not require opting in",
                    "Public-sharing permission must explicitly cover persistent historical downloads",
                    "earlier, narrower explanation does not by itself authorize this expanded scope",
                    "Publication delay and dashboard visibility",
                    "at least one hour after that observation",
                    "delay applies before public snapshot uploads to Git LFS",
                    "rolling seven-day window",
                    "not a promise to delete previously published data after seven days",
                    "Presence describes what Discord reported",
                    "unknown, not as inferred inactivity",
                    "not reconstruct historical presence from message timestamps",
                    "suppress aggregates that could expose nonparticipants or unsafe small groups",
                    "Public snapshots and published history",
                    "LFS pointers, and LFS objects may remain accessible",
                    "does not reliably erase the underlying published objects",
                    "(noindex) do not control historical downloads or prevent copying",
                    "no automatic seven-day purge of published history",
                    "do not guarantee that published history will remain available forever",
                    "Activity withdrawal and removal",
                    "withdraw any activity scope independently through its announced controls",
                    "contacting server moderators privately",
                    "Withdrawal stops the affected collection",
                    "excludes the affected data from future published snapshots",
                    "remove affected individual information from the current dashboard",
                    "invalidate its current serving caches",
                    "must not reinstate withdrawn permission",
                    "Withdrawal does not reliably erase snapshots already published",
                    "Those copies may remain accessible after withdrawal",
                    "does not authorize AI training, AI retrieval, impersonation, public conversations",
                    "Material expansions require renewed affirmative permission",
                    "href=\"https://github.com/tyler274/DabneyMoeWebsite\"",
                ] {
                    assert!(html.contains(text), "missing policy text: {text}");
                }
            }
        }
    }

    #[test]
    fn clinical_api_proxy_config_validates_origins_and_env() {
        assert_eq!(ClinicalApiProxyConfig::from_env(|_| None).unwrap(), None);
        assert_eq!(
            ClinicalApiProxyConfig::from_env(|key| {
                (key == "CLINICAL_API_URL").then(|| "   ".to_string())
            })
            .unwrap(),
            None
        );

        // Local development accepts loopback HTTP and leaves expected_origin unset by default.
        for local_url in [
            "http://127.0.0.1:8080",
            "http://localhost:8080/",
            "http://[::1]:8080",
        ] {
            let cfg = ClinicalApiProxyConfig::new(local_url, None, false).unwrap();
            assert_eq!(cfg.expected_origin(), None);
        }

        // Non-loopback HTTP, paths, query strings, fragments, credentials, and whitespace fail.
        for invalid in [
            "http://api.example.com",
            "https://user:pass@api.example.com",
            "https://api.example.com/v1",
            "https://api.example.com/?a=1",
            "https://api.example.com/#frag",
            " https://api.example.com",
            "ftp://api.example.com",
        ] {
            assert!(
                ClinicalApiProxyConfig::new(invalid, None, false).is_err(),
                "expected {invalid:?} to fail validation"
            );
        }

        // Deployed mode rejects loopback HTTP and defaults expected_origin to https://dabney.moe.
        assert!(ClinicalApiProxyConfig::new("http://127.0.0.1:8080", None, true).is_err());
        let deployed_cfg = ClinicalApiProxyConfig::from_env(|key| match key {
            "CLINICAL_API_URL" => Some("https://clinical-api.example.com".to_string()),
            "K_SERVICE" => Some("dabney-web".to_string()),
            _ => None,
        })
        .unwrap()
        .expect("deployed proxy config");
        assert_eq!(deployed_cfg.expected_origin(), Some("https://dabney.moe"));
        assert_eq!(
            deployed_cfg.upstream().as_str(),
            "https://clinical-api.example.com/"
        );

        let custom_origin = ClinicalApiProxyConfig::from_env(|key| match key {
            "CLINICAL_API_URL" => Some("https://clinical-api.example.com".to_string()),
            "CLINICAL_PUBLIC_ORIGIN" => Some("https://staging.dabney.moe/".to_string()),
            "LEPTOS_ENV" => Some("PROD".to_string()),
            _ => None,
        })
        .unwrap()
        .expect("custom origin proxy config");
        assert_eq!(
            custom_origin.expected_origin(),
            Some("https://staging.dabney.moe")
        );
    }

    #[tokio::test]
    async fn embedded_clinical_api_serves_health_session_today_and_grounded_chat() {
        let app = mount_clinical_api_routes(Router::<()>::new(), None);

        let health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        assert_eq!(
            health.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let health_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(health.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(health_json["status"], "ok");
        assert_eq!(health_json["synthetic_data"], true);

        let session_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/auth/demo-session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(session_resp.status(), StatusCode::OK);
        assert_eq!(
            session_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let session_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(session_resp.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert!(session_json["session_id"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));

        let today = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/today")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(today.status(), StatusCode::OK);
        assert_eq!(
            today.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let today_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(today.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert!(today_json["patients"]
            .as_array()
            .is_some_and(|pts| pts.iter().any(|p| p["id"] == "pt-nadia-kulkarni")));

        let chat = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/patients/pt-nadia-kulkarni/chat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"What is her latest HbA1c and CGM time in range?"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(chat.status(), StatusCode::OK);
        assert_eq!(
            chat.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let chat_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(chat.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(chat_json["patient_id"], "pt-nadia-kulkarni");
        assert!(chat_json["answer"]
            .as_str()
            .is_some_and(|ans| ans.contains("6.7%")));
        assert!(chat_json["citations"]
            .as_array()
            .is_some_and(|cites| !cites.is_empty()));

        let missing = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/patients/pt-unknown")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            missing.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );

        let tools = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/tools")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tools.status(), StatusCode::OK);
        let tools_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(tools.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert!(tools_json["physician"]
            .as_array()
            .is_some_and(|list| list.len() >= 5));
        assert!(tools_json["patient"]
            .as_array()
            .is_some_and(|list| list.len() >= 5));

        let agent_json_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/patients/pt-nadia-kulkarni/agent-chat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"Summarize her latest HbA1c, CGM time in range, and medications","audience":"physician","max_steps":6}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(agent_json_resp.status(), StatusCode::OK);
        assert_eq!(
            agent_json_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let agent_json: serde_json::Value = serde_json::from_slice(
            &to_bytes(agent_json_resp.into_body(), 128 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(agent_json["patient_id"], "pt-nadia-kulkarni");
        assert_eq!(agent_json["outcome"]["state"], "finished");
        assert!(agent_json["steps"]
            .as_array()
            .is_some_and(|steps| steps.len() >= 3));

        let agent_sse_resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/patients/pt-nadia-kulkarni/agent-chat/stream")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"What does my CGM show?","audience":"patient","max_steps":4}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(agent_sse_resp.status(), StatusCode::OK);
        assert_eq!(
            agent_sse_resp.headers()[header::CONTENT_TYPE],
            "text/event-stream; charset=utf-8"
        );
        assert_eq!(
            agent_sse_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let sse_text = String::from_utf8(
            to_bytes(agent_sse_resp.into_body(), 128 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(sse_text.contains("event: run_started"));
        assert!(sse_text.contains("event: tool_called"));
        assert!(sse_text.contains("event: tool_completed"));
        assert!(sse_text.contains("event: answer_ready"));
        assert!(sse_text.contains("event: run_finished"));
    }

    #[tokio::test]
    async fn clinical_api_proxy_streams_sse_enforces_origin_and_strips_cookies() {
        let upstream_app = Router::new()
            .route(
                "/auth/demo-session",
                post(|req: AxumRequest| async move {
                    assert!(req.headers().get(header::COOKIE).is_none());
                    assert!(req.headers().get("x-goog-iap-jwt-assertion").is_none());
                    (
                        StatusCode::OK,
                        [(header::SET_COOKIE, "leak=1")],
                        r#"{"session_id":"demo-tok","clinician_label":"Demo Clinician","mode":"remote_proxy","synthetic_data":true}"#,
                    )
                }),
            )
            .route(
                "/events",
                get(|req: AxumRequest| async move {
                    assert_eq!(req.uri().query(), Some("after=0"));
                    assert_eq!(
                        req.headers()
                            .get(header::AUTHORIZATION)
                            .and_then(|v| v.to_str().ok()),
                        Some("Bearer demo-tok")
                    );
                    let chunks = stream::iter(vec![
                        Ok::<_, Infallible>("event: chart_updated\n".to_string()),
                        Ok::<_, Infallible>(
                            "data: {\"patient_id\":\"pt-nadia-kulkarni\"}\n\n".to_string(),
                        ),
                    ]);
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "text/event-stream")],
                        Body::from_stream(chunks),
                    )
                        .into_response()
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, upstream_app).await.unwrap();
        });

        let cfg = ClinicalApiProxyConfig::new(
            &format!("http://127.0.0.1:{}/", addr.port()),
            Some("https://dabney.moe"),
            false,
        )
        .unwrap();
        let app = mount_clinical_api_routes(Router::<()>::new(), Some(cfg));

        // Cross-origin POST is rejected 403 before reaching upstream.
        let bad_origin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/auth/demo-session")
                    .header(header::ORIGIN, "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_origin.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            bad_origin.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(bad_origin.headers()[header::VARY], "*");

        // Missing Origin and Sec-Fetch-Site: cross-site are rejected 403.
        let missing_origin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/auth/demo-session")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing_origin.status(), StatusCode::FORBIDDEN);

        let cross_site = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/auth/demo-session")
                    .header(header::ORIGIN, "https://dabney.moe")
                    .header("sec-fetch-site", "cross-site")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);

        // Path traversal is rejected 400.
        let traversal = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/%2e%2e/secret")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(traversal.status(), StatusCode::BAD_REQUEST);

        // TRACE is rejected 405.
        let trace = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::TRACE)
                    .uri("/clinical/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(trace.status(), StatusCode::METHOD_NOT_ALLOWED);

        // Valid same-origin POST succeeds, strips cookies & Set-Cookie, and forces no-store.
        let session_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/auth/demo-session")
                    .header(header::ORIGIN, "https://dabney.moe")
                    .header(header::COOKIE, "victim=secret")
                    .header("x-goog-iap-jwt-assertion", "spoofed")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(session_resp.status(), StatusCode::OK);
        assert!(session_resp.headers().get(header::SET_COOKIE).is_none());
        assert_eq!(
            session_resp
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("private, no-store, max-age=0")
        );
        assert_eq!(
            session_resp
                .headers()
                .get(header::VARY)
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );

        // SSE stream passes query + Bearer header and streams event frames unbuffered.
        let sse_resp = app
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/events?after=0")
                    .header(header::AUTHORIZATION, "Bearer demo-tok")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sse_resp.status(), StatusCode::OK);
        assert_eq!(
            sse_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(sse_resp.headers()[header::VARY], "*");
        let sse_bytes = to_bytes(sse_resp.into_body(), 64 * 1024).await.unwrap();
        let sse_text = String::from_utf8_lossy(&sse_bytes);
        assert!(sse_text.contains("event: chart_updated"));
        assert!(sse_text.contains("\"patient_id\":\"pt-nadia-kulkarni\""));
    }

    #[tokio::test]
    async fn patient_demo_and_privacy_pages_render_zero_phi_disclosures() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = mount_clinical_api_routes(Router::new(), None)
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let patient_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/patient")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patient_resp.status(), StatusCode::OK);
        let patient_html = String::from_utf8(
            to_bytes(patient_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(patient_html.contains("Patient Experience Demo"));
        assert!(patient_html.contains("Zero PHI"));
        assert!(patient_html.contains("Nadia Kulkarni"));

        let privacy_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/privacy")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(privacy_resp.status(), StatusCode::OK);
        let privacy_html = String::from_utf8(
            to_bytes(privacy_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(privacy_html.contains("moe.dabney.demo"));
        assert!(privacy_html.contains("Zero PHI"));

        let api_resp = app
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/patient-demo/pt-nadia-kulkarni")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(api_resp.status(), StatusCode::OK);
        let api_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(api_resp.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(api_json["patient"]["id"], "pt-nadia-kulkarni");
        assert_eq!(api_json["preview"]["private_note_count"], 1);
    }

    #[tokio::test]
    async fn ownership_json_endpoint_serves_valid_metrics_json() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = super::mount_ownership_json(Router::new())
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ownership.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/json; charset=utf-8"
        );
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=300"
        );
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let raw = String::from_utf8(body.to_vec()).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["schema_version"], 1);
        assert_eq!(parsed["website"]["repo"], "DabneyMoeWebsite");
        assert_eq!(parsed["website"]["tyler_pct"], 100.0);
        assert_eq!(parsed["website"]["external_lines"], 0);
        assert_eq!(parsed["upstream"]["name"], "dabney-moe");
        assert!(parsed["generated_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.ends_with('Z')));
        assert!(parsed["rea_evidence"]
            .as_array()
            .is_some_and(|items| !items.is_empty()));
        let legacy_brand = ["co", "da"].concat();
        assert!(!raw.to_ascii_lowercase().contains(&legacy_brand));

        let head = app
            .oneshot(
                Request::builder()
                    .method(Method::HEAD)
                    .uri("/ownership.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(head.status(), StatusCode::OK);
        assert_eq!(
            head.headers()[header::CONTENT_TYPE],
            "application/json; charset=utf-8"
        );
        assert_eq!(head.headers()[header::CACHE_CONTROL], "public, max-age=300");
    }

    #[tokio::test]
    async fn ehr_portals_passport_and_roi_endpoints_work_end_to_end() {
        let app = mount_clinical_api_routes(Router::<()>::new(), None);

        // 1. Searchable EHR portal directory
        let dir = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/portals/directory?q=stanford")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dir.status(), StatusCode::OK);
        assert_eq!(
            dir.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let dir_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(dir.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(dir_json["organizations"].as_array().unwrap().len(), 1);
        assert!(dir_json["organizations"][0]["name"]
            .as_str()
            .unwrap()
            .contains("Stanford"));

        // 2. SMART on FHIR R4 PKCE S256 launch URL generation
        let launch = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/portals/smart-launch")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{
                            "organization_id": "org-epic-sandbox",
                            "client_id": "dabney-patient-demo",
                            "redirect_uri": "https://dabney.moe/clinical/patient",
                            "state": "state-abcdef12",
                            "code_verifier": "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
                        }"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(launch.status(), StatusCode::OK);
        let launch_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(launch.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(launch_json["code_challenge_method"], "S256");
        assert_eq!(
            launch_json["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );

        // 3. FHIR R4 Bundle ingestion
        let nadia = clinical_workspace::find_patient("pt-nadia-kulkarni").unwrap();
        let bundle = clinical_workspace::sandbox_fhir_bundle_for_org("org-epic-sandbox", &nadia);
        let ingest = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/portals/ingest-fhir")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "source_label": "Epic MyChart Sandbox",
                            "portal_id": "org-epic-sandbox",
                            "bundle_json": bundle,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ingest.status(), StatusCode::OK);
        let ingest_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(ingest.into_body(), 128 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(ingest_json["records"].as_array().unwrap().len(), 4);
        assert_eq!(ingest_json["medications"].as_array().unwrap().len(), 1);

        // 4. Portable Health Passport export (JSON + FHIR IPS + HTML + Markdown)
        let export = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/passport/export")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"patient_id":"pt-nadia-kulkarni","audience":"emergency_card","emergency_note":"Sulfa rash"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(export.status(), StatusCode::OK);
        let export_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(export.into_body(), 256 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(
            export_json["passport"]["schema_version"],
            clinical_workspace::HEALTH_PASSPORT_SCHEMA
        );
        assert_eq!(export_json["fhir_ips_bundle"]["resourceType"], "Bundle");
        assert!(export_json["html"]
            .as_str()
            .unwrap()
            .contains("Emergency / Urgent Care Card"));

        // 5. Automated ROI batch dispatch (dispatches signed req, keeps draft unsigned)
        let reqs = clinical_workspace::default_roi_requests_for_patient(&nadia);
        let roi_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/roi/dispatch-live")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "requests": reqs }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(roi_resp.status(), StatusCode::OK);
        let roi_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(roi_resp.into_body(), 128 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(roi_json["mode"], "local_sandbox");
        assert_eq!(roi_json["report"]["dispatched_count"], 1);

        // 6. SMART discovery SSRF guard rejects private metadata hosts and plain HTTP
        let ssrf = app
            .oneshot(
                Request::builder()
                    .uri("/clinical/api/portals/smart-discover?iss=http://169.254.169.254/latest")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ssrf.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn smart_discover_and_roi_webhook_relay_preserve_errors_and_deliver_signed_packets() {
        let mock_server = Router::new()
            .route(
                "/fhir/.well-known/smart-configuration",
                get(|| async {
                    Json(serde_json::json!({
                        "authorization_endpoint": "https://portal.example.org/oauth2/authorize",
                        "token_endpoint": "https://portal.example.org/oauth2/token",
                        "capabilities": ["launch-standalone", "client-public", "permission-patient"]
                    }))
                }),
            )
            .route(
                "/roi-hook",
                post(|req: AxumRequest| async move {
                    assert_eq!(
                        req.headers()
                            .get(header::AUTHORIZATION)
                            .and_then(|v| v.to_str().ok()),
                        Some("Bearer roi-secret-tok")
                    );
                    (StatusCode::ACCEPTED, Json(serde_json::json!({"ok": true})))
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock_server).await.unwrap();
        });

        let webhook = super::ehr_roi_api::RoiWebhookConfig::from_env(|key| match key {
            "ROI_DISPATCH_WEBHOOK_URL" => {
                Some(format!("http://127.0.0.1:{}/roi-hook", addr.port()))
            }
            "ROI_DISPATCH_BEARER_TOKEN" => Some("roi-secret-tok".to_string()),
            _ => None,
        })
        .unwrap();
        let router = super::ehr_roi_api::router(webhook, true);

        let disc = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/portals/smart-discover?iss=http%3A%2F%2F127.0.0.1%3A{}%2Ffhir",
                        addr.port()
                    ))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(disc.status(), StatusCode::OK);
        let disc_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(disc.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(
            disc_json["authorization_endpoint"],
            "https://portal.example.org/oauth2/authorize"
        );

        let nadia = clinical_workspace::find_patient("pt-nadia-kulkarni").unwrap();
        let reqs = clinical_workspace::default_roi_requests_for_patient(&nadia);
        let dispatch = router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/roi/dispatch-live")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "requests": reqs }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dispatch.status(), StatusCode::OK);
        let dispatch_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(dispatch.into_body(), 128 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(dispatch_json["mode"], "webhook_gateway");
        assert_eq!(dispatch_json["report"]["dispatched_count"], 1);
        assert_eq!(
            dispatch_json["requests"][0]["status"]["state"],
            "dispatched"
        );
        assert_eq!(dispatch_json["requests"][1]["status"]["state"], "draft");
    }

    #[tokio::test]
    async fn shlink_inspect_kipu_verify_and_multi_format_ingest_enforce_ssrf_and_part2() {
        let app = mount_clinical_api_routes(Router::<()>::new(), None);
        let nadia = clinical_workspace::find_patient("pt-nadia-kulkarni").unwrap();

        // 1. Valid SMART Health Link inspection (offline, never echoes raw decryption key)
        let shl_uri = clinical_workspace::sandbox_smart_health_link_uri(&nadia);
        let shl_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/ehr/shlink/inspect")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "uri": shl_uri }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(shl_resp.status(), StatusCode::OK);
        assert_eq!(
            shl_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(shl_resp.headers()[header::VARY], "*");
        let shl_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(shl_resp.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(shl_json["valid"], true);
        assert_eq!(shl_json["key_bytes"], 32);
        assert_eq!(shl_json["passcode_required"], true);
        assert!(shl_json.get("key").is_none());

        // 2. SHLink SSRF guard rejects cloud metadata IP inside payload
        let valid_key = clinical_workspace::parse_smart_health_link(&shl_uri, None)
            .unwrap()
            .key;
        let ssrf_payload = serde_json::json!({
            "url": "https://169.254.169.254/latest/meta-data",
            "key": valid_key,
            "v": 1
        })
        .to_string();
        let bad_shl = format!(
            "shlink:/{}",
            clinical_workspace::ehr_portal::base64url_encode(ssrf_payload.as_bytes())
        );
        let ssrf_shl_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/ehr/shlink/inspect")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "uri": bad_shl }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ssrf_shl_resp.status(), StatusCode::BAD_REQUEST);

        // 3. Kipu API v3 zero-PHI sandbox envelope verification (redacted auth)
        let kipu_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/ehr/kipu/verify")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "method": "GET",
                            "path": "/api/patients/census?app_id=demo&phi_level=low",
                            "auth_scheme": "api_auth_hmac_sha1"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(kipu_resp.status(), StatusCode::OK);
        assert_eq!(
            kipu_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(kipu_resp.headers()[header::VARY], "*");
        let kipu_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(kipu_resp.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(kipu_json["mode"], "sandbox_envelope");
        assert_eq!(kipu_json["accept"], clinical_workspace::KIPU_API_V3_ACCEPT);
        assert_eq!(kipu_json["part2_protected"], true);
        assert!(kipu_json["authorization_redacted"]
            .as_str()
            .unwrap()
            .ends_with(":[REDACTED]"));

        // 4. Kipu verify fails closed on loopback/private hosts, non-Kipu live_probe hosts,
        // non-443 ports, and non-read-only verbs on live_probe!
        let prod_router = super::ehr_roi_api::router(None, false);
        for bad_kipu in [
            serde_json::json!({
                "base_url": "http://127.0.0.1:9999",
                "path": "/api/patients/census"
            }),
            serde_json::json!({
                "base_url": "https://example.com",
                "path": "/api/patients/census",
                "access_id": "a",
                "secret_key": "s",
                "live_probe": true
            }),
            serde_json::json!({
                "base_url": "https://api.kipuworks.com:8443",
                "path": "/api/patients/census",
                "access_id": "a",
                "secret_key": "s",
                "live_probe": true
            }),
            serde_json::json!({
                "base_url": "https://api.kipuworks.com",
                "method": "POST",
                "path": "/api/v3/vital_signs",
                "access_id": "a",
                "secret_key": "s",
                "body": "{}",
                "live_probe": true
            }),
        ] {
            let resp = prod_router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/ehr/kipu/verify")
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(bad_kipu.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{bad_kipu}");
        }

        // 5. Kipu live probe against local mock server verifies real HMAC header + Accept v3
        let mock_kipu = Router::new().route(
            "/api/patients/census",
            get(|req: AxumRequest| async move {
                assert_eq!(
                    req.headers()
                        .get(header::ACCEPT)
                        .and_then(|v| v.to_str().ok()),
                    Some(clinical_workspace::KIPU_API_V3_ACCEPT)
                );
                let auth = req
                    .headers()
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert!(auth.starts_with("APIAuth test-access:"));
                (StatusCode::OK, Json(serde_json::json!({ "patients": [] })))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock_kipu).await.unwrap();
        });
        let dev_router = super::ehr_roi_api::router(None, true);
        let live_kipu = dev_router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/ehr/kipu/verify")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "base_url": format!("http://127.0.0.1:{}", addr.port()),
                            "path": "/api/patients/census",
                            "access_id": "test-access",
                            "secret_key": "test-secret",
                            "live_probe": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(live_kipu.status(), StatusCode::OK);
        let live_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(live_kipu.into_body(), 64 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(live_json["mode"], "live_probe");
        assert_eq!(live_json["probe_status"], 200);
        assert_eq!(live_json["probe_ok"], true);

        // 6. Unified multi-format ingest endpoint handles C-CDA R2.1 XML & redacts SHLink keys!
        let ccda_xml = clinical_workspace::sandbox_ccda_xml_for_patient(&nadia);
        let doc_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/portals/ingest-document")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "source_label": "SimplePractice C-CDA",
                            "portal_id": "org-simplepractice-clinic",
                            "document": ccda_xml
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(doc_resp.status(), StatusCode::OK);
        let doc_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(doc_resp.into_body(), 128 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(doc_json["format"], "ccda_r21_xml");
        assert!(doc_json["import"]["records"]
            .as_array()
            .is_some_and(|r| !r.is_empty()));

        // Ingesting a shlink:/ URI via `/portals/ingest-document` MUST NOT echo the raw AES key.
        let shl_doc_resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/clinical/api/portals/ingest-document")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "source_label": "SHLink Paste",
                            "portal_id": "shlink",
                            "document": shl_uri
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(shl_doc_resp.status(), StatusCode::OK);
        let shl_doc_bytes = to_bytes(shl_doc_resp.into_body(), 64 * 1024).await.unwrap();
        let shl_doc_text = String::from_utf8(shl_doc_bytes.to_vec()).unwrap();
        assert!(!shl_doc_text.contains(&valid_key));
        let shl_doc_json: serde_json::Value = serde_json::from_str(&shl_doc_text).unwrap();
        assert_eq!(shl_doc_json["format"], "smart_health_link_uri");
        assert_eq!(shl_doc_json["smart_health_link"]["key_bytes"], 32);
        assert!(shl_doc_json["smart_health_link"].get("key").is_none());
    }

    #[tokio::test]
    async fn android_distribution_page_is_server_rendered_with_verified_metadata() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/android")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        for expected in [
            ui::android_download::ANDROID_APP_PACKAGE,
            ui::android_download::FDROID_REPO_URL,
            ui::android_download::FDROID_REPO_FINGERPRINT,
            ui::android_download::APK_SHA256,
            ui::android_download::SIGNING_CERT_SHA256,
            "/fdroid-repo-qr.svg",
            "/obtainium-dabney-demo.json",
            "Zero PHI",
            "https://dabney.moe/android",
        ] {
            assert!(html.contains(expected), "missing from /android: {expected}");
        }

        // Clinical overview links to /android in Website mode.
        let clinical_resp = app
            .oneshot(
                Request::builder()
                    .uri("/clinical")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(clinical_resp.status(), StatusCode::OK);
        let clinical_html = String::from_utf8(
            to_bytes(clinical_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(clinical_html.contains("href=\"/android\""));
    }

    #[tokio::test]
    async fn tools_recovery_page_is_server_rendered_under_tools() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/tools/recovery")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let html = String::from_utf8(
            to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        for expected in [
            "Recovery &amp; Mental Health Facility Finder",
            "https://dabney.moe/tools/recovery",
            "Amenities, Food, Devices &amp; Policies",
            "Staff Licenses",
            "tel:988",
            "Colorado",
            "100% On-Device Search",
        ] {
            assert!(
                html.contains(expected),
                "missing from /tools/recovery: {expected}"
            );
        }
    }

    #[tokio::test]
    async fn dux_static_redirects_bare_path_and_serves_bundle_with_nix_safe_cache_headers() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let site_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../public")
            .canonicalize()
            .expect("public dir exists");
        let options = LeptosOptions::builder()
            .output_name("dabney")
            .site_root(site_root.to_string_lossy().into_owned())
            .build();
        let site_routes = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .fallback(leptos_axum::file_and_error_handler(ui::shell))
            .with_state(options.clone());
        let app = super::mount_dux_static(Router::new(), &options.site_root).merge(site_routes);

        // 1. Bare /dux redirects permanently to /dux/ (preserving query string)
        for (uri, expected_location) in [("/dux", "/dux/"), ("/dux?v=abc123", "/dux/?v=abc123")] {
            for method in [Method::GET, Method::HEAD] {
                let resp = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method)
                            .uri(uri)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT, "{uri}");
                assert_eq!(
                    resp.headers().get(header::LOCATION).unwrap(),
                    expected_location
                );
            }
        }

        // 2. /dux/ serves index.html with no-cache and strips Last-Modified / If-Modified-Since
        let index_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/dux/")
                    .header(header::IF_MODIFIED_SINCE, "Thu, 01 Jan 1970 00:00:01 GMT")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(index_resp.status(), StatusCode::OK);
        assert_eq!(
            index_resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        assert!(index_resp.headers().get(header::LAST_MODIFIED).is_none());
        let index_html = String::from_utf8(
            to_bytes(index_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(index_html.contains("./boot.js?v="));
        assert!(index_html.contains("Ancestry tools"));

        // 3. Version-stamped JS and WASM get immutable cache headers and proper MIME types
        let boot_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/dux/boot.js?v=teststamp")
                    .header(header::IF_MODIFIED_SINCE, "Thu, 01 Jan 1970 00:00:01 GMT")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(boot_resp.status(), StatusCode::OK);
        assert_eq!(
            boot_resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=31536000, immutable"
        );
        assert!(boot_resp.headers().get(header::LAST_MODIFIED).is_none());

        let wasm_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/dux/ancestry-app_bg.wasm?v=teststamp")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wasm_resp.status(), StatusCode::OK);
        assert_eq!(
            wasm_resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/wasm"
        );
        assert_eq!(
            wasm_resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=31536000, immutable"
        );

        // 4. Homepage SSR links to /dux/
        let home_resp = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(home_resp.status(), StatusCode::OK);
        let home_html = String::from_utf8(
            to_bytes(home_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(home_html.contains("href=\"/dux/\""));
        assert!(home_html.contains("Dux Ancestry &amp; Genetics Workbench"));
    }

    #[test]
    fn vtuber_is_a_registered_route() {
        let routes = crate::test_route_list();
        assert!(
            routes.iter().any(|route| route.path() == "/vtuber"),
            "expected /vtuber among the registered routes"
        );
    }

    #[tokio::test]
    async fn vtuber_studio_landing_links_both_apps_without_loading_them() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/vtuber")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let html = String::from_utf8(body.to_vec())
            .unwrap()
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&");
        for text in [
            "VTuber Studio",
            "href=\"/vtuber/studio/\"",
            "href=\"/tools/voice-lab\"",
            "https://github.com/tyler274/DabneyMoeWebsite/blob/main/docs/vtuber-hair.md",
            "The viewer ships with no model and no character.",
            "href=\"/vtuber/demo/\"",
            "href=\"https://github.com/AyagamiDev/ayagami\"",
            "The Ayagami Project Contributors",
            "MIT or Apache-2.0",
            "compatible with the Live2D model format",
            "not affiliated with or endorsed by Live2D Inc.",
        ] {
            assert!(html.contains(text), "missing demo text: {text}");
        }
        for banned in [
            "Debut card",
            "VTuber-style",
            "Lore",
            "no separate character",
            "Download résumé",
        ] {
            assert!(
                !html.contains(banned),
                "character or résumé copy leaked onto the demo page: {banned}"
            );
        }
        for asset in ["studio.js", "renderer_bg.wasm", "aha.glb", "ayagami-demo-"] {
            assert!(!html.contains(asset), "eagerly loaded {asset}");
        }
        let article = html
            .split("<article")
            .nth(1)
            .and_then(|rest| rest.split("</article>").next())
            .expect("demo page renders an article");
        assert!(
            !article.contains("<img"),
            "the demo article carries no avatar art"
        );

        // Closed navbar dropdowns are not in the homepage HTML. The tools
        // menu is the navigation entry for this demo.
        let link = ui::tools::TOOLS_LINKS
            .iter()
            .find(|link| link.href == "/vtuber")
            .expect("tools menu links to the studio landing page");
        assert_eq!(link.label, "VTuber Studio");
    }

    #[tokio::test]
    async fn vtuber_demo_subpath_serves_the_viewer_its_notices_and_no_model() {
        let public_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../public");
        let app =
            super::mount_vtuber_demo_static(Router::<()>::new(), public_root.to_str().unwrap());

        let redirect = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/vtuber/demo")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(redirect.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(redirect.headers()[header::LOCATION], "/vtuber/demo/");
        let head = app
            .clone()
            .oneshot(
                Request::head("/vtuber/demo?lang=en")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(head.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(head.headers()[header::LOCATION], "/vtuber/demo/?lang=en");

        let fetch = |uri: String| {
            let app = app.clone();
            async move {
                let resp = app
                    .oneshot(
                        Request::builder()
                            .uri(&uri)
                            .header(header::ACCEPT_ENCODING, "gzip")
                            .header(header::IF_MODIFIED_SINCE, "Thu, 01 Jan 1970 00:00:01 GMT")
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(resp.status(), StatusCode::OK, "expected 200 OK for {uri}");
                assert!(resp.headers().get(header::LAST_MODIFIED).is_none(), "{uri}");
                resp
            }
        };

        let redirect = app
            .clone()
            .oneshot(
                Request::head("/vtuber/studio?test=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(redirect.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            redirect.headers()[header::LOCATION],
            "/vtuber/studio/?test=1"
        );
        for name in [
            "",
            "studio.js",
            "studio.css",
            "renderer.js",
            "renderer_bg.wasm",
            "aha/aha.glb",
            "aha/rig.json",
            "aha/credits.txt",
            "aha/SHA256SUMS",
            "tracking/tracking.js",
            "tracking/pose.js",
            "tracking/worker.js",
            "tracking/vendor/vision_bundle.mjs",
            "tracking/vendor/vision_wasm_module_internal.js",
            "tracking/vendor/vision_wasm_module_internal.wasm",
            "tracking/vendor/face_landmarker.task",
            "tracking/vendor/NOTICE.txt",
            "tracking/vendor/LICENSE.txt",
            "media/media.js",
            "media/capture.js",
            "media/flac-worker.js",
            "media/libflac.min.wasm.js",
            "media/libflac.min.wasm.wasm",
            "media/codec-licenses.txt",
        ] {
            let asset = fetch(format!("/vtuber/studio/{name}")).await;
            assert_eq!(asset.headers()[header::CACHE_CONTROL], "no-cache");
            if name.ends_with(".wasm") {
                assert_eq!(asset.headers()[header::CONTENT_TYPE], "application/wasm");
            } else if name.ends_with(".js") || name.ends_with(".mjs") {
                assert!(
                    asset.headers()[header::CONTENT_TYPE]
                        .to_str()
                        .unwrap()
                        .contains("javascript"),
                    "{name}"
                );
            }
        }
        let index = fetch("/vtuber/demo/".to_owned()).await;
        assert_eq!(
            index
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );
        let demo_dir = public_root.join("vtuber/demo");
        let index_html = std::fs::read_to_string(demo_dir.join("index.html")).unwrap();
        assert!(index_html.contains("<base href=\"/vtuber/demo/\""));
        let mut assets = Vec::new();
        for quoted in index_html.split(['\'', '"']) {
            if let Some(name) = quoted.strip_prefix("/vtuber/demo/") {
                if !name.is_empty() && !assets.contains(&name.to_string()) {
                    assets.push(name.to_string());
                }
            }
        }
        assert!(
            assets.iter().any(|name| name.ends_with(".js"))
                && assets.iter().any(|name| name.ends_with(".wasm")),
            "expected the page to load its script and WebAssembly: {assets:?}"
        );
        for name in assets {
            let asset = fetch(format!("/vtuber/demo/{name}")).await;
            if name.ends_with(".wasm") {
                assert_eq!(asset.headers()[header::CONTENT_TYPE], "application/wasm");
            }
            assert_eq!(
                asset
                    .headers()
                    .get(header::CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok()),
                Some("public, max-age=31536000, immutable"),
                "{name}"
            );
            assert_eq!(
                asset
                    .headers()
                    .get(header::CONTENT_ENCODING)
                    .and_then(|v| v.to_str().ok()),
                Some("gzip"),
                "{name}"
            );
        }

        for notice in [
            "NOTICE.txt",
            "COPYRIGHT.txt",
            "LICENSE-MIT.txt",
            "LICENSE-APACHE.txt",
        ] {
            let response = fetch(format!("/vtuber/demo/{notice}")).await;
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache");
        }
        let notice = std::fs::read_to_string(demo_dir.join("NOTICE.txt")).unwrap();
        for text in [
            "https://github.com/AyagamiDev/ayagami",
            "The Ayagami Project Contributors",
            "not affiliated with",
            "No model files are included",
        ] {
            assert!(notice.contains(text), "missing notice text: {text}");
        }

        for entry in std::fs::read_dir(&demo_dir).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                name == "index.html"
                    || name.ends_with(".txt")
                    || (name.starts_with("ayagami-demo-")
                        && (name.ends_with(".js") || name.ends_with(".wasm"))),
                "unexpected file in the published demo: {name}"
            );
        }
    }

    #[tokio::test]
    async fn hunt_os_showcase_route_and_homepage_links_render_ok() {
        use leptos::prelude::LeptosOptions;
        use leptos_axum::LeptosRoutes;

        let options = LeptosOptions::builder().output_name("dabney").build();
        let app = Router::new()
            .leptos_routes(&options, crate::test_route_list(), {
                let options = options.clone();
                move || ui::shell(options.clone())
            })
            .with_state(options);

        let home_resp = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(home_resp.status(), StatusCode::OK);
        let home_html = String::from_utf8(
            to_bytes(home_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(home_html.contains("HuntOS (Reignbow Arbiter)"));
        assert!(home_html.contains("href=\"/hunt-os\""));
        assert!(home_html.contains("https://github.com/tyler274/hunt-os"));

        let page_resp = app
            .oneshot(
                Request::builder()
                    .uri("/hunt-os")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(page_resp.status(), StatusCode::OK);
        let page_html = String::from_utf8(
            to_bytes(page_resp.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(page_html.contains(r#"data-hunt-os-page="true""#));
        assert!(page_html.contains("Lan, the Reignbow Arbiter"));
        assert!(page_html.contains("crates/hunt-search"));
        assert!(page_html.contains("hunt-mcp"));
        assert!(page_html.contains("AES-256-GCM"));
        assert!(!page_html.contains('\u{2014}'));
    }
}
