//! Interactive Whispersync and proof-tooltip reader route at `/elysian/book`.
//!
//! Implements the `elysian.book_web_reader_api.v1` JSON contract, `O(log n)`
//! cue lookup, strict HTML/attribute escaping, fail-closed `href` validation,
//! and WCAG 2.2 AA accessible Leptos UI matching `elysian-book-web-reader`.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;
use serde::{Deserialize, Serialize};

use crate::sections::{Footer, NavBar};
use crate::AppShellMode;

/// Canonical route prefix shared with `calibre-web` and `elysian-book-web-reader`.
pub const WEB_READER_ROUTE_BASE: &str = "/elysian/book";

/// Schema identifier advertised by `/elysian/book/api`.
pub const WEB_READER_API_SCHEMA: &str = "elysian.book_web_reader_api.v1";

/// JSON API contract descriptor advertised at `/elysian/book/api`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookApiContract {
    /// Contract schema identifier (`elysian.book_web_reader_api.v1`).
    pub schema: String,
    /// Mounted base path (`/elysian/book`).
    pub route_base: String,
    /// Chapters listing endpoint (`/elysian/book/api/chapters`).
    pub chapters_endpoint: String,
    /// `O(log n)` Whispersync seek endpoint (`/elysian/book/api/seek`).
    pub seek_endpoint: String,
    /// Proof-citation tooltip endpoint (`/elysian/book/api/tooltips`).
    pub tooltips_endpoint: String,
    /// Lowercase SHA-256 hex digest of the sealed reader manifest JSON.
    pub bundle_sha256: String,
}

/// Chapter span aligned with audio playback timestamps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookChapter {
    /// Stable chapter identifier.
    pub id: String,
    /// Zero-based chapter index.
    pub index: u32,
    /// Human-readable chapter title.
    pub title: String,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive end timestamp in milliseconds.
    pub end_ms: u64,
    /// Brief chapter overview.
    pub summary: String,
}

/// Aligned Whispersync text cue mapped to a proof-citation tooltip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookAnchor {
    /// Stable anchor identifier.
    pub anchor_id: String,
    /// Owning chapter identifier.
    pub chapter_id: String,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive end timestamp in milliseconds.
    pub end_ms: u64,
    /// Plain-text excerpt highlighted when playback enters this span.
    pub excerpt: String,
    /// Referenced proof-citation tooltip identifier.
    pub tooltip_id: String,
}

/// Proof or citation tooltip attached to one or more aligned text anchors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookTooltip {
    /// Stable tooltip identifier.
    pub id: String,
    /// Short citation key displayed in labels.
    pub key: String,
    /// Verification badges (e.g. `Verus`, `Kani`, `Loom`, `Miri`).
    pub badges: Vec<String>,
    /// Concise proof or citation explanation.
    pub text: String,
    /// Crate and symbol reference.
    pub crate_symbol: String,
    /// Reference URL (validated via [`sanitize_href`] before rendering).
    pub permalink: String,
}

/// Escaped, XSS-safe tooltip representation returned by `/elysian/book/api/tooltips`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedTooltip {
    /// Escaped tooltip identifier.
    pub id: String,
    /// Citation key.
    pub key: String,
    /// Verification badges.
    pub badges: Vec<String>,
    /// Tooltip body text.
    pub text: String,
    /// Crate and symbol reference.
    pub crate_symbol: String,
    /// Sanitized link target (`"#"` if the original URL was rejected).
    pub safe_href: String,
    /// Strictly escaped `<aside role="tooltip">` HTML fragment.
    pub html_fragment: String,
}

/// Result returned by `/elysian/book/api/seek?ms=<u64>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeekResponse {
    /// Requested playback timestamp in milliseconds.
    pub query_ms: u64,
    /// Matched anchor ID when playback falls inside an aligned span.
    pub anchor_id: Option<String>,
    /// Inclusive start of matched span in milliseconds.
    pub start_ms: Option<u64>,
    /// Exclusive end of matched span in milliseconds.
    pub end_ms: Option<u64>,
}

/// Static chapters published in the interactive Elysian Realm reader sample.
pub fn sample_chapters() -> Vec<BookChapter> {
    vec![
        BookChapter {
            id: "ch-01".to_string(),
            index: 0,
            title: "Chapter 1: Pure-Safe OS Architecture".to_string(),
            start_ms: 0,
            end_ms: 20_000,
            summary: "Separating `#![forbid(unsafe_code)]` kernel and userspace crates from a narrow hardware TCB.".to_string(),
        },
        BookChapter {
            id: "ch-02".to_string(),
            index: 1,
            title: "Chapter 2: Boot, UEFI, and Transactional Rollback".to_string(),
            start_ms: 20_000,
            end_ms: 40_000,
            summary: "Fail-closed PhiLia093 handoff, measured boot PCR bindings, and pre-deploy ZFS snapshots.".to_string(),
        },
        BookChapter {
            id: "ch-03".to_string(),
            index: 2,
            title: "Chapter 3: 4-Tool Formal Verification Pipeline".to_string(),
            start_ms: 40_000,
            end_ms: 60_000,
            summary: "Combining Verus, Loom DPOR, Kani, and Miri Tree Borrows across lock-free state machines.".to_string(),
        },
    ]
}

/// Static sorted, non-overlapping Whispersync text cues for the reader sample.
pub fn sample_anchors() -> Vec<BookAnchor> {
    vec![
        BookAnchor {
            anchor_id: "cue-arch-tcb".to_string(),
            chapter_id: "ch-01".to_string(),
            start_ms: 0,
            end_ms: 10_000,
            excerpt: "Pure-safe crates enforce `#![forbid(unsafe_code)]` while isolating hardware intrinsics behind audited boundaries.".to_string(),
            tooltip_id: "tt-tcb-boundary".to_string(),
        },
        BookAnchor {
            anchor_id: "cue-arch-ownership".to_string(),
            chapter_id: "ch-01".to_string(),
            start_ms: 10_000,
            end_ms: 20_000,
            excerpt: "Every crate is classified into its owning repository with automated drift checks guarding proof manifests.".to_string(),
            tooltip_id: "tt-proof-drift".to_string(),
        },
        BookAnchor {
            anchor_id: "cue-boot-zfs".to_string(),
            chapter_id: "ch-02".to_string(),
            start_ms: 20_000,
            end_ms: 30_000,
            excerpt: "Transactional deployments capture a non-zero pre-action ZFS snapshot before mutating system state.".to_string(),
            tooltip_id: "tt-zfs-tx".to_string(),
        },
        BookAnchor {
            anchor_id: "cue-boot-rollback".to_string(),
            chapter_id: "ch-02".to_string(),
            start_ms: 30_000,
            end_ms: 40_000,
            excerpt: "Health-check failures block commit and restore the exact pinned snapshot ID automatically.".to_string(),
            tooltip_id: "tt-latch-fault".to_string(),
        },
        BookAnchor {
            anchor_id: "cue-formal-loom".to_string(),
            chapter_id: "ch-03".to_string(),
            start_ms: 40_000,
            end_ms: 50_000,
            excerpt: "Loom DPOR explores thread interleavings across atomic latches under release optimization.".to_string(),
            tooltip_id: "tt-loom-dpor".to_string(),
        },
        BookAnchor {
            anchor_id: "cue-formal-kani".to_string(),
            chapter_id: "ch-03".to_string(),
            start_ms: 50_000,
            end_ms: 60_000,
            excerpt: "Zero-assumption Kani proofs and Miri Tree Borrows verify bounds, escaping, and strict provenance.".to_string(),
            tooltip_id: "tt-kani-escape".to_string(),
        },
    ]
}

/// Static proof-citation tooltips for the interactive reader sample.
pub fn sample_tooltips() -> Vec<BookTooltip> {
    vec![
        BookTooltip {
            id: "tt-tcb-boundary".to_string(),
            key: "ARCH-TCB".to_string(),
            badges: vec!["Pure-Safe".to_string(), "TCB-Audit".to_string()],
            text: "Hardware-facing unsafe code stays confined to audited leaf crates with explicit SAFETY contracts.".to_string(),
            crate_symbol: "elysian-realm::tcb_boundary".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm".to_string(),
        },
        BookTooltip {
            id: "tt-proof-drift".to_string(),
            key: "PROOF-DRIFT".to_string(),
            badges: vec!["CI-Guard".to_string(), "Manifest".to_string()],
            text: "Drop-in proof manifests bind every Verus module to target source symbols and mirrored constants with zero unbound proofs.".to_string(),
            crate_symbol: "scripts/check-proof-drift.py".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm/blob/main/scripts/check-proof-drift.py".to_string(),
        },
        BookTooltip {
            id: "tt-zfs-tx".to_string(),
            key: "ZFS-TX".to_string(),
            badges: vec!["Verus".to_string(), "Kani".to_string()],
            text: "ZfsTxMachine forbids apply() without a non-zero pre-deploy snapshot ID and guarantees commit follows passing health checks.".to_string(),
            crate_symbol: "elysian_agent_guardrails::zfs_tx::ZfsTxMachine".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm/blob/main/crates/elysian-agent-guardrails/src/zfs_tx.rs".to_string(),
        },
        BookTooltip {
            id: "tt-latch-fault".to_string(),
            key: "LATCH-RB".to_string(),
            badges: vec!["Verus".to_string(), "Loom".to_string(), "Kani".to_string()],
            text: "SnapshotRollbackLatch packs phase, snapshot ID, fault bit, and absorbing seal bit into a single AtomicU64 word.".to_string(),
            crate_symbol: "elysian_e2e_deploy_oracle::latch::SnapshotRollbackLatch".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm/blob/main/crates/elysian-e2e-deploy-oracle/src/latch.rs".to_string(),
        },
        BookTooltip {
            id: "tt-loom-dpor".to_string(),
            key: "LOOM-DPOR".to_string(),
            badges: vec!["Loom".to_string()],
            text: "Dynamic partial-order reduction checks concurrent fault-vs-commit and absorbing seal interleavings.".to_string(),
            crate_symbol: "elysian_e2e_deploy_oracle::loom_tests".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm/blob/main/crates/elysian-e2e-deploy-oracle/src/loom_tests.rs".to_string(),
        },
        BookTooltip {
            id: "tt-kani-escape".to_string(),
            key: "XSS-ESC".to_string(),
            badges: vec!["Kani".to_string(), "Miri".to_string()],
            text: "Strict HTML/attribute escaping and fail-closed href validation neutralize breakout bytes and dangerous URI schemes.".to_string(),
            crate_symbol: "elysian_book_web_reader::escape::is_safe_href".to_string(),
            permalink: "https://github.com/tyler274/elysian-realm/blob/main/crates/elysian-book-web-reader/src/escape.rs".to_string(),
        },
    ]
}

/// Canonical JSON bytes hashed for `BookApiContract::bundle_sha256`.
pub fn canonical_manifest_json() -> String {
    #[derive(Serialize)]
    struct Manifest<'a> {
        schema: &'static str,
        chapters: &'a [BookChapter],
        anchors: &'a [BookAnchor],
        tooltips: &'a [BookTooltip],
    }
    let chapters = sample_chapters();
    let anchors = sample_anchors();
    let tooltips = sample_tooltips();
    let manifest = Manifest {
        schema: WEB_READER_API_SCHEMA,
        chapters: &chapters,
        anchors: &anchors,
        tooltips: &tooltips,
    };
    serde_json::to_string(&manifest).expect("static manifest serializes cleanly")
}

/// Validates that a reader route prefix starts with a single `'/'`, contains
/// no traversal (`..`), and carries no control/quote/whitespace characters.
#[must_use]
pub fn is_valid_route_base(route: &str) -> bool {
    let b = route.as_bytes();
    if b.is_empty() || b[0] != b'/' || (b.len() >= 2 && b[1] == b'/') {
        return false;
    }
    let mut i = 0usize;
    while i < b.len() {
        let ch = b[i];
        if ch <= 0x20 || ch == 0x7F || matches!(ch, b'"' | b'\'' | b'<' | b'>' | b'\\' | b'`') {
            return false;
        }
        if i + 1 < b.len() && ch == b'.' && b[i + 1] == b'.' {
            return false;
        }
        i += 1;
    }
    true
}

/// Escapes `input` for safe embedding in HTML text nodes and quoted
/// attributes (neutralizing `&`, `<`, `>`, `"`, `'`, backticks, and control bytes).
#[must_use]
pub fn escape_html_strict(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '`' => out.push_str("&#96;"),
            c if c.is_ascii_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn starts_with_ignore_ascii_case(bytes: &[u8], prefix: &[u8]) -> bool {
    if bytes.len() < prefix.len() {
        return false;
    }
    bytes[..prefix.len()]
        .iter()
        .zip(prefix)
        .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Validates a hyperlink target against a strict fail-closed allowlist.
///
/// Permits only `#...`, single-slash `/...` (rejecting protocol-relative `//...`),
/// `https://...`, and `http://...`.
#[must_use]
pub fn is_safe_href(url: &str) -> bool {
    let bytes = url.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if bytes
        .iter()
        .any(|&b| b <= 0x20 || b == 0x7F || matches!(b, b'"' | b'\'' | b'<' | b'>' | b'\\' | b'`'))
    {
        return false;
    }
    if bytes[0] == b'#' {
        return true;
    }
    if bytes[0] == b'/' {
        return bytes.len() == 1 || bytes[1] != b'/';
    }
    starts_with_ignore_ascii_case(bytes, b"https://")
        || starts_with_ignore_ascii_case(bytes, b"http://")
}

/// Sanitizes an arbitrary URL for an `href` attribute, falling back to `"#"`.
#[must_use]
pub fn sanitize_href(url: &str) -> String {
    if is_safe_href(url) {
        escape_html_strict(url)
    } else {
        "#".to_owned()
    }
}

/// Builds the API contract descriptor for `route_base` and a SHA-256 hex digest.
#[must_use]
pub fn build_api_contract(route_base: &str, bundle_sha256_hex: String) -> BookApiContract {
    let trimmed = route_base.trim_end_matches('/');
    BookApiContract {
        schema: WEB_READER_API_SCHEMA.to_string(),
        route_base: route_base.to_string(),
        chapters_endpoint: format!("{trimmed}/api/chapters"),
        seek_endpoint: format!("{trimmed}/api/seek"),
        tooltips_endpoint: format!("{trimmed}/api/tooltips"),
        bundle_sha256: bundle_sha256_hex,
    }
}

/// Performs an `O(log n)` Whispersync seek over sorted non-overlapping anchors.
#[must_use]
pub fn seek_anchor_ms(anchors: &[BookAnchor], query_ms: u64) -> SeekResponse {
    let idx = anchors.partition_point(|a| a.start_ms <= query_ms);
    if idx > 0 {
        let candidate = &anchors[idx - 1];
        if query_ms >= candidate.start_ms && query_ms < candidate.end_ms {
            return SeekResponse {
                query_ms,
                anchor_id: Some(candidate.anchor_id.clone()),
                start_ms: Some(candidate.start_ms),
                end_ms: Some(candidate.end_ms),
            };
        }
    }
    SeekResponse {
        query_ms,
        anchor_id: None,
        start_ms: None,
        end_ms: None,
    }
}

/// Finds the chapter enclosing `query_ms` using binary search.
#[must_use]
pub fn find_chapter_by_ms(chapters: &[BookChapter], query_ms: u64) -> Option<&BookChapter> {
    let idx = chapters.partition_point(|c| c.start_ms <= query_ms);
    if idx > 0 {
        let candidate = &chapters[idx - 1];
        if query_ms >= candidate.start_ms && query_ms < candidate.end_ms {
            return Some(candidate);
        }
    }
    None
}

/// Looks up a proof-citation tooltip by identifier.
#[must_use]
pub fn find_tooltip_by_id<'a>(tooltips: &'a [BookTooltip], id: &str) -> Option<&'a BookTooltip> {
    tooltips.iter().find(|tt| tt.id == id)
}

/// Renders one [`BookTooltip`] into a strictly escaped `<aside role="tooltip">` payload.
#[must_use]
pub fn render_tooltip_html(tt: &BookTooltip) -> RenderedTooltip {
    let id = escape_html_strict(&tt.id);
    let key = escape_html_strict(&tt.key);
    let text = escape_html_strict(&tt.text);
    let crate_sym = escape_html_strict(&tt.crate_symbol);
    let safe_href = sanitize_href(&tt.permalink);

    let mut badges_html = String::new();
    for badge in &tt.badges {
        badges_html.push_str(&format!(
            r#"<span class="badge">{}</span> "#,
            escape_html_strict(badge)
        ));
    }

    let html_fragment = format!(
        r#"<aside id="{id}" role="tooltip" tabindex="0" aria-label="Tooltip {key}"><p class="badges">{badges_html}</p><p>{text}</p><p class="source">{crate_sym} <a href="{safe_href}">source</a></p></aside>"#
    );

    RenderedTooltip {
        id,
        key,
        badges: tt.badges.clone(),
        text: tt.text.clone(),
        crate_symbol: tt.crate_symbol.clone(),
        safe_href,
        html_fragment,
    }
}

fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

/// Interactive Whispersync and proof-tooltip reader page mounted at `/elysian/book`.
#[component]
pub fn ElysianBookPage() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let container_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "mx-auto max-w-5xl px-4 pt-6 pb-28 sm:px-6 sm:pt-10 space-y-8"
    } else {
        "mx-auto max-w-5xl px-4 py-8 sm:px-6 sm:py-12 space-y-8"
    };

    let chapters = sample_chapters();
    let anchors = sample_anchors();
    let tooltips = sample_tooltips();

    let (active_ms, set_active_ms) = signal(0u64);
    let (active_tooltip_id, set_active_tooltip_id) = signal("tt-tcb-boundary".to_string());

    let anchors_for_seek = anchors.clone();
    let active_seek = Memo::new(move |_| seek_anchor_ms(&anchors_for_seek, active_ms.get()));

    let chapters_for_lookup = chapters.clone();
    let active_chapter_title = Memo::new(move |_| {
        find_chapter_by_ms(&chapters_for_lookup, active_ms.get())
            .map(|c| c.title.clone())
            .unwrap_or_else(|| "Outside aligned audio range".to_string())
    });

    let tooltips_for_panel = tooltips.clone();
    let selected_tooltip = Memo::new(move |_| {
        let id = active_tooltip_id.get();
        find_tooltip_by_id(&tooltips_for_panel, &id)
            .cloned()
            .unwrap_or_else(|| tooltips_for_panel[0].clone())
    });

    view! {
        <Title text="Elysian Realm Interactive Book Reader | dabney.moe" />
        <Meta
            name="description"
            content="Interactive Whispersync and proof-citation tooltip reader following the elysian.book_web_reader_api.v1 contract."
        />
        <Link rel="canonical" href="https://dabney.moe/elysian/book" />

        <NavBar />

        <main
            role="main"
            aria-label="Elysian Realm Interactive Book Reader"
            data-elysian-book="true"
            data-schema=WEB_READER_API_SCHEMA
            data-seek-endpoint="/elysian/book/api/seek"
            class=container_cls
        >
            <header class="rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/95 via-slate-950 to-[#0d0714] p-7 sm:p-9 space-y-4">
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <span class="inline-flex items-center rounded-full border border-cyan-400/30 bg-cyan-500/10 px-3 py-1 text-xs font-medium text-cyan-200">
                        "Whispersync Reader · " {WEB_READER_API_SCHEMA}
                    </span>
                    <A
                        href="/elysian"
                        attr:class="text-xs font-medium text-slate-300 underline decoration-white/30 underline-offset-4 hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                    >
                        "Back to Elysian Realm"
                    </A>
                </div>
                <h1 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                    "Elysian Realm: Interactive Book & Proof Reader"
                </h1>
                <p class="max-w-3xl text-sm leading-relaxed text-slate-300">
                    "Browse aligned chapters, jump directly to playback timestamps with O(log n) binary-search seeking, and inspect proof-citation tooltips rendered with strict HTML escaping and fail-closed link validation."
                </p>
                <p
                    id="whispersync-status"
                    aria-live="polite"
                    class="rounded-xl border border-white/10 bg-slate-900/70 px-4 py-2 text-xs font-mono text-cyan-200"
                >
                    {move || {
                        let seek = active_seek.get();
                        let ch_title = active_chapter_title.get();
                        match seek.anchor_id {
                            Some(id) => format!(
                                "Seek {} ({}ms) · {} · cue {}",
                                format_ms(seek.query_ms),
                                seek.query_ms,
                                ch_title,
                                id
                            ),
                            None => format!(
                                "Seek {} ({}ms) · no aligned cue",
                                format_ms(seek.query_ms),
                                seek.query_ms
                            ),
                        }
                    }}
                </p>
            </header>

            <div class="grid gap-6 lg:grid-cols-3">
                <section aria-label="Chapters" class="rounded-2xl border border-white/10 bg-slate-950/70 p-5 space-y-3">
                    <h2 class="text-sm font-semibold uppercase tracking-wider text-slate-300">
                        "Chapters"
                    </h2>
                    <ol class="space-y-2">
                        {chapters.into_iter().map(|ch| {
                            let start = ch.start_ms;
                            let end = ch.end_ms;
                            let label = format!("{} - {}", format_ms(start), format_ms(end));
                            view! {
                                <li>
                                    <button
                                        type="button"
                                        data-start-ms=start.to_string()
                                        data-end-ms=end.to_string()
                                        on:click=move |_| set_active_ms.set(start)
                                        class="w-full rounded-xl border border-white/10 bg-slate-900/60 p-3 text-left transition hover:border-cyan-400/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                                    >
                                        <div class="text-sm font-medium text-white">{ch.title}</div>
                                        <div class="mt-1 text-xs text-slate-400">{label}</div>
                                        <p class="mt-1 text-xs text-slate-300">{ch.summary}</p>
                                    </button>
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                </section>

                <section aria-label="Aligned Text Anchors" class="rounded-2xl border border-white/10 bg-slate-950/70 p-5 space-y-4">
                    <div class="flex items-center justify-between gap-2">
                        <h2 class="text-sm font-semibold uppercase tracking-wider text-slate-300">
                            "Aligned Cues"
                        </h2>
                        <label class="flex items-center gap-2 text-xs text-slate-300">
                            <span>"Seek ms"</span>
                            <input
                                type="number"
                                min="0"
                                max="65000"
                                step="1000"
                                prop:value=move || active_ms.get().to_string()
                                on:input=move |ev| {
                                    if let Ok(ms) = event_target_value(&ev).parse::<u64>() {
                                        set_active_ms.set(ms);
                                    }
                                }
                                class="w-24 rounded-lg border border-white/15 bg-slate-900 px-2 py-1 text-xs font-mono text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                            />
                        </label>
                    </div>
                    <div class="space-y-2.5">
                        {anchors.into_iter().map(|anchor| {
                            let aid = anchor.anchor_id.clone();
                            let aid_for_cls = aid.clone();
                            let tt_id = anchor.tooltip_id.clone();
                            let tt_id_desc = tt_id.clone();
                            let start = anchor.start_ms;
                            let end = anchor.end_ms;
                            let span_label = format!("{} -> {}", format_ms(start), format_ms(end));
                            view! {
                                <button
                                    type="button"
                                    tabindex="0"
                                    data-anchor-id=aid
                                    data-start-ms=start.to_string()
                                    data-end-ms=end.to_string()
                                    aria-describedby=tt_id_desc
                                    on:click=move |_| {
                                        set_active_ms.set(start);
                                        set_active_tooltip_id.set(tt_id.clone());
                                    }
                                    class=move || {
                                        let selected = active_seek.get().anchor_id.as_deref() == Some(aid_for_cls.as_str());
                                        if selected {
                                            "w-full rounded-xl border border-cyan-400/70 bg-cyan-500/10 p-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                                        } else {
                                            "w-full rounded-xl border border-white/10 bg-slate-900/50 p-3 text-left hover:border-white/25 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                                        }
                                    }
                                >
                                    <div class="flex items-center justify-between text-[11px] font-mono text-cyan-300">
                                        <span>{anchor.anchor_id}</span>
                                        <span>{span_label}</span>
                                    </div>
                                    <p class="mt-1.5 text-xs leading-relaxed text-slate-200">
                                        {anchor.excerpt}
                                    </p>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                </section>

                <section aria-label="Proof and Citation Tooltips" class="rounded-2xl border border-white/10 bg-slate-950/70 p-5 space-y-4">
                    <h2 class="text-sm font-semibold uppercase tracking-wider text-slate-300">
                        "Proof Tooltip"
                    </h2>
                    {move || {
                        let tt = selected_tooltip.get();
                        let safe_url = sanitize_href(&tt.permalink);
                        let aria_label = format!("Tooltip {}", tt.key);
                        view! {
                            <aside
                                id=tt.id.clone()
                                role="tooltip"
                                tabindex="0"
                                aria-label=aria_label
                                class="rounded-2xl border border-cyan-400/30 bg-slate-900/80 p-4 space-y-3"
                            >
                                <div class="flex flex-wrap items-center gap-2">
                                    <span class="font-mono text-xs font-semibold text-white">
                                        {tt.key}
                                    </span>
                                    {tt.badges.into_iter().map(|badge| view! {
                                        <span class="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2 py-0.5 text-[11px] font-medium text-emerald-200">
                                            {badge}
                                        </span>
                                    }).collect_view()}
                                </div>
                                <p class="text-xs leading-relaxed text-slate-200">{tt.text}</p>
                                <div class="text-[11px] font-mono text-slate-400 break-all">
                                    {tt.crate_symbol}
                                </div>
                                <a
                                    href=safe_url
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    class="inline-flex text-xs font-medium text-cyan-300 underline underline-offset-4 hover:text-cyan-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
                                >
                                    "Inspect source"
                                </a>
                            </aside>
                        }
                    }}
                    <div class="rounded-xl border border-white/10 bg-slate-900/40 p-3 text-[11px] font-mono text-slate-400 space-y-1">
                        <div>"GET /elysian/book/api"</div>
                        <div>"GET /elysian/book/api/chapters"</div>
                        <div>"GET /elysian/book/api/seek?ms=15000"</div>
                        <div>"GET /elysian/book/api/tooltips"</div>
                    </div>
                </section>
            </div>
        </main>

        <Footer />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_html_strict_neutralizes_breakout_and_controls() {
        let escaped = escape_html_strict("<script>\"'`&\x01\x7f</script>\n\t");
        assert_eq!(
            escaped,
            "&lt;script&gt;&quot;&#39;&#96;&amp;&lt;/script&gt;\n\t"
        );
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
        assert!(!escaped.contains('`'));
    }

    #[test]
    fn is_safe_href_fails_closed_on_dangerous_schemes() {
        assert!(is_safe_href("#cue-1"));
        assert!(is_safe_href("/elysian/book"));
        assert!(is_safe_href("https://github.com/tyler274/elysian-realm"));
        assert!(is_safe_href("http://localhost:3039/elysian/book"));

        for bad in [
            "",
            "//evil.example/x",
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<script>",
            "vbscript:msgbox(1)",
            "https://ok.example/\"onclick=1",
            "https://ok.example/\nfoo",
            "https://ok.example/a b",
            "https://ok.example/a`b",
        ] {
            assert!(!is_safe_href(bad), "expected rejection for {bad:?}");
            assert_eq!(sanitize_href(bad), "#");
        }
    }

    #[test]
    fn route_base_validator_rejects_traversal_and_controls() {
        assert!(is_valid_route_base(WEB_READER_ROUTE_BASE));
        assert!(!is_valid_route_base(""));
        assert!(!is_valid_route_base("//evil"));
        assert!(!is_valid_route_base("/elysian/../admin"));
        assert!(!is_valid_route_base("elysian/book"));
        assert!(!is_valid_route_base("/elysian/book\x00"));
    }

    #[test]
    fn seek_anchor_ms_binary_searches_sorted_spans() {
        let anchors = sample_anchors();
        let hit0 = seek_anchor_ms(&anchors, 0);
        assert_eq!(hit0.anchor_id.as_deref(), Some("cue-arch-tcb"));
        assert_eq!((hit0.start_ms, hit0.end_ms), (Some(0), Some(10_000)));

        let hit_mid = seek_anchor_ms(&anchors, 35_000);
        assert_eq!(hit_mid.anchor_id.as_deref(), Some("cue-boot-rollback"));

        let boundary = seek_anchor_ms(&anchors, 20_000);
        assert_eq!(boundary.anchor_id.as_deref(), Some("cue-boot-zfs"));

        let past_end = seek_anchor_ms(&anchors, 60_000);
        assert_eq!(past_end.anchor_id, None);
        assert_eq!((past_end.start_ms, past_end.end_ms), (None, None));
    }

    #[test]
    fn sample_bundle_invariants_and_tooltip_xss_safety() {
        let chapters = sample_chapters();
        let anchors = sample_anchors();
        let tooltips = sample_tooltips();

        for pair in chapters.windows(2) {
            assert!(pair[0].end_ms <= pair[1].start_ms);
        }
        for pair in anchors.windows(2) {
            assert!(pair[0].end_ms <= pair[1].start_ms);
        }
        for anchor in &anchors {
            assert!(
                find_tooltip_by_id(&tooltips, &anchor.tooltip_id).is_some(),
                "missing tooltip {}",
                anchor.tooltip_id
            );
            assert!(find_chapter_by_ms(&chapters, anchor.start_ms).is_some());
        }

        let hostile = BookTooltip {
            id: "bad\"id".to_string(),
            key: "<key>".to_string(),
            badges: vec!["<badge>".to_string()],
            text: "<img src=x onerror=alert(1)>".to_string(),
            crate_symbol: "evil`sym".to_string(),
            permalink: "javascript:alert(1)".to_string(),
        };
        let rendered = render_tooltip_html(&hostile);
        assert_eq!(rendered.safe_href, "#");
        assert!(!rendered.html_fragment.contains("<img"));
        assert!(!rendered.html_fragment.contains("javascript:"));
        assert!(rendered.html_fragment.contains("role=\"tooltip\""));
    }

    #[test]
    fn api_contract_matches_web_reader_v1_schema() {
        let contract = build_api_contract(WEB_READER_ROUTE_BASE, "a".repeat(64));
        assert_eq!(contract.schema, "elysian.book_web_reader_api.v1");
        assert_eq!(contract.route_base, "/elysian/book");
        assert_eq!(contract.chapters_endpoint, "/elysian/book/api/chapters");
        assert_eq!(contract.seek_endpoint, "/elysian/book/api/seek");
        assert_eq!(contract.tooltips_endpoint, "/elysian/book/api/tooltips");
        let json = serde_json::to_string(&contract).unwrap();
        assert!(json.contains("\"schema\":\"elysian.book_web_reader_api.v1\""));
    }
}
