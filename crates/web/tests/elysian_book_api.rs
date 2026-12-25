//! Integration tests for the `/elysian/book` API contract and SSR view.
#![cfg(feature = "ssr")]
#![recursion_limit = "1024"]

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use tower::ServiceExt;

fn test_app() -> Router {
    web::mount_elysian_book_api(Router::new())
}

#[tokio::test]
async fn book_api_contract_chapters_tooltips_and_seek() {
    let app = test_app();

    // 1. Contract descriptor matches elysian.book_web_reader_api.v1.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/elysian/book/api")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = to_bytes(resp.into_body(), 1024 * 64).await.unwrap();
    let contract: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(contract["schema"], "elysian.book_web_reader_api.v1");
    assert_eq!(contract["route_base"], "/elysian/book");
    assert_eq!(contract["chapters_endpoint"], "/elysian/book/api/chapters");
    assert_eq!(contract["seek_endpoint"], "/elysian/book/api/seek");
    assert_eq!(contract["tooltips_endpoint"], "/elysian/book/api/tooltips");
    let sha = contract["bundle_sha256"].as_str().unwrap();
    assert_eq!(sha.len(), 64);
    assert!(sha
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert_eq!(sha, web::elysian_book_bundle_sha256_hex());

    // 2. Chapters endpoint.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/elysian/book/api/chapters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let chapters: Vec<serde_json::Value> =
        serde_json::from_slice(&to_bytes(resp.into_body(), 1024 * 64).await.unwrap()).unwrap();
    assert_eq!(chapters.len(), 3);
    assert_eq!(chapters[0]["id"], "ch-01");

    // 3. Tooltips endpoint returns sanitized links and role="tooltip" markup.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/elysian/book/api/tooltips")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let tooltips: Vec<serde_json::Value> =
        serde_json::from_slice(&to_bytes(resp.into_body(), 1024 * 64).await.unwrap()).unwrap();
    assert_eq!(tooltips.len(), 6);
    for tt in &tooltips {
        let href = tt["safe_href"].as_str().unwrap();
        assert!(ui::elysian_book::is_safe_href(href));
        let frag = tt["html_fragment"].as_str().unwrap();
        assert!(frag.contains("role=\"tooltip\""));
    }

    // 4. Seek hit, past-end miss, missing param, and malformed param.
    let hit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/elysian/book/api/seek?ms=35000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hit.status(), StatusCode::OK);
    let hit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(hit.into_body(), 1024 * 16).await.unwrap()).unwrap();
    assert_eq!(hit_json["query_ms"], 35000);
    assert_eq!(hit_json["anchor_id"], "cue-boot-rollback");
    assert_eq!(hit_json["start_ms"], 30000);
    assert_eq!(hit_json["end_ms"], 40000);

    let miss = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/elysian/book/api/seek?ms=99999")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(miss.status(), StatusCode::OK);
    let miss_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(miss.into_body(), 1024 * 16).await.unwrap()).unwrap();
    assert!(miss_json["anchor_id"].is_null());

    for bad_uri in ["/elysian/book/api/seek", "/elysian/book/api/seek?ms=abc"] {
        let bad = app
            .clone()
            .oneshot(Request::builder().uri(bad_uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST, "uri={bad_uri}");
    }
}

#[tokio::test]
async fn book_route_ssr_renders_accessible_reader() {
    use leptos::prelude::LeptosOptions;
    use leptos_axum::{generate_route_list, LeptosRoutes};

    let options = LeptosOptions::builder().output_name("dabney").build();
    let app = web::mount_elysian_book_api(Router::new())
        .leptos_routes(&options, generate_route_list(ui::App), {
            let options = options.clone();
            move || ui::shell(options.clone())
        })
        .with_state(options);

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/elysian/book")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let html = String::from_utf8(
        to_bytes(resp.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("data-elysian-book=\"true\""));
    assert!(html.contains("elysian.book_web_reader_api.v1"));
    assert!(html.contains("role=\"main\""));
    assert!(html.contains("aria-live=\"polite\""));
    assert!(html.contains("role=\"tooltip\""));
    assert!(html.contains("cue-arch-tcb"));
}
