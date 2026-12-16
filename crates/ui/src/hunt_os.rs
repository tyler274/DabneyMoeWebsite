//! Showcase page for HuntOS (Lan, the Reignbow Arbiter) at `/hunt-os`.
//!
//! Presents the local-first, cross-platform Rust + Google Antigravity SDK
//! job-hunt and B2B consulting operating system without exposing any private
//! contact details or personal records.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;

use crate::sections::{open_site_or_external, Footer, NavBar};
use crate::AppShellMode;

pub const HUNT_OS_GITHUB_URL: &str = "https://github.com/tyler274/hunt-os";
pub const HUNT_OS_CREST_SVG: &str = "/hunt-os-crest.svg";

struct ArchitecturePillar {
    eyebrow: &'static str,
    title: &'static str,
    accent: &'static str,
    summary: &'static str,
    highlights: &'static [&'static str],
}

struct WorkspaceCrate {
    path: &'static str,
    role: &'static str,
    detail: &'static str,
}

struct SafetyGuardrail {
    name: &'static str,
    scope: &'static str,
    description: &'static str,
}

const ARCHITECTURE_PILLARS: &[ArchitecturePillar] = &[
    ArchitecturePillar {
        eyebrow: "Visual Motif & Cross-Platform UI",
        title: "Lan, the Reignbow Arbiter & Cross-Platform Rust UI",
        accent: "border-cyan-400/35 text-cyan-300",
        summary: "Styled around the Reignbow Arbiter (Path of the Hunt) motif on a dark \
                  obsidian telemetry surface, one shared Leptos + Tauri v2 codebase ships \
                  consistently across every screen.",
        highlights: &[
            "Desktop native app via Tauri v2 (Linux, macOS, Windows) with local SQLite authority",
            "Static WebAssembly bundle for zero-backend browser telemetry",
            "Mobile-ready responsive layout and TV Big Picture mode for 10-foot wallboard review",
        ],
    },
    ArchitecturePillar {
        eyebrow: "Persistence & Instant Search",
        title: "Typed SeaORM 2.0 Persistence & Reusable wasm32 Hybrid Search",
        accent: "border-emerald-400/35 text-emerald-300",
        summary: "Authoritative local SQLite schemas managed with SeaORM 2.0 and \
                  sea-orm-migration, paired with a standalone zero-I/O hybrid search crate \
                  built for native servers and browser WASM.",
        highlights: &[
            "crates/hunt-search fuses Okapi BM25 lexical scoring with L2-normalized dense vector cosine similarity via RRF-60",
            "Powers the instant Cmd+K / ⌘K command palette across requisitions, companies, and SOW leads",
            "Domain-agnostic SearchDocument API reusable across other Rust/WASM directories",
        ],
    },
    ArchitecturePillar {
        eyebrow: "Multi-Agent Orchestration",
        title: "Google Antigravity SDK Orchestrator & hunt-mcp Server",
        accent: "border-amber-400/35 text-amber-300",
        summary: "A Python sidecar built on google-antigravity coordinates specialized scout, \
                  tailoring, and review agents strictly through a typed stdio MCP boundary \
                  (hunt-mcp).",
        highlights: &[
            "Supports hosted Gemini (AI Studio / Vertex AI), on-device LiteRT, and local OpenAI-compatible runtimes",
            "Deny-by-default tool contracts keep agent harnesses inside validated Rust domain invariants",
            "Enforces RecruiterLock exclusivity and rolling CompanyPolicy application caps before submission",
        ],
    },
    ArchitecturePillar {
        eyebrow: "Discovery, CRM & Resume Gate",
        title: "Multi-ATS Discovery, Watchlist Monitor & 1-Page Resume Pipeline",
        accent: "border-cyan-400/35 text-cyan-300",
        summary: "Dual-track pipeline covering W-2 FullTime engineering applications alongside \
                  Dabney.moe B2B Contracting (ContractB2B) statement-of-work CRM workflows.",
        highlights: &[
            "Typed connectors in hunt-ats for public ATS boards and scheduled company watchlist monitoring",
            "Fact-grounded resume tailoring backed by a verified FactGraph so ungrounded claims cannot ship",
            "Automated 1-page US Letter PDF compilation with clean pdftotext ATS verification",
        ],
    },
    ArchitecturePillar {
        eyebrow: "Privacy & Encrypted Publishing",
        title: "Zero-PII WebCrypto AES-256-GCM Vault & Bitwarden Workflow",
        accent: "border-emerald-400/35 text-emerald-300",
        summary: "Publish public telemetry safely to static GitHub Pages while keeping personal \
                  details, recruiter threads, and credentials strictly encrypted or local.",
        highlights: &[
            "Deterministic zero-PII validator blocks emails, phone numbers, and private notes before export",
            "Client-side WebCrypto PBKDF2-SHA256 + AES-256-GCM vault bundles unlock strictly in the browser",
            "Optional Bitwarden CLI credential workflow keeps secrets out of static builds and repositories",
        ],
    },
    ArchitecturePillar {
        eyebrow: "Comms & Memory Safety",
        title: "Closed-Loop Comms & Compiler-Checked Domain Core",
        accent: "border-amber-400/35 text-amber-300",
        summary: "Workspace-wide #![forbid(unsafe_code)] Rust crates model application state, \
                  deduplication, and approval-gated messaging directly in the type system.",
        highlights: &[
            "hunt-comms reconciles application receipts and 2FA codes locally with ReplyApprovalState gates",
            "Explicit ApplicationStatus transitions prevent duplicate submissions and stale state drift",
            "Unified Nix dev shell and tiered scripts/dev-check.sh verify host, wasm32, and Python suites",
        ],
    },
];

const WORKSPACE_CRATES: &[WorkspaceCrate] = &[
    WorkspaceCrate {
        path: "crates/hunt-domain",
        role: "Typed Policy & Dual-Engine Core",
        detail: "WASM-safe domain types, RecruiterLock, rolling CompanyPolicy caps, FactGraph claims, and W-2 + ContractB2B SOW pipelines.",
    },
    WorkspaceCrate {
        path: "crates/hunt-search",
        role: "Reusable wasm32 Hybrid Search",
        detail: "Zero-I/O Okapi BM25 + L2-normalized dense vector search fused with RRF-60 for native servers and browser ⌘K palettes.",
    },
    WorkspaceCrate {
        path: "crates/hunt-store",
        role: "SeaORM 2.0 SQLite & Crypto Vault",
        detail: "Typed SeaORM 2.0 + sea-orm-migration persistence, zero-PII export gate, and WebCrypto AES-256-GCM encrypted vault bundles.",
    },
    WorkspaceCrate {
        path: "crates/hunt-ats",
        role: "Multi-ATS & 1-Page PDF Gate",
        detail: "Typed public ATS connectors, company watchlist monitor, and automated 1-page US Letter resume verification.",
    },
    WorkspaceCrate {
        path: "crates/hunt-comms",
        role: "Closed-Loop Communications",
        detail: "Local email receipt reconciliation and approval-gated outbound recruiter messaging (ReplyApprovalState).",
    },
    WorkspaceCrate {
        path: "crates/hunt-mcp",
        role: "Typed Stdio MCP Server",
        detail: "Validated tool boundary exposing domain, store, search, comms, and ATS workflows to AI agent harnesses.",
    },
    WorkspaceCrate {
        path: "crates/hunt-cli",
        role: "CLI, Local Server & Publisher",
        detail: "Interactive local demo launcher, GitHub Pages zero-PII static publisher, and encrypted vault tooling.",
    },
    WorkspaceCrate {
        path: "apps/ui + apps/tauri",
        role: "Cross-Platform Leptos + Tauri v2",
        detail: "Single Reignbow Arbiter interface targeting Desktop, Web/WASM, Mobile-ready layouts, and TV Big Picture UI.",
    },
    WorkspaceCrate {
        path: "orchestrator/",
        role: "Google Antigravity SDK Sidecar",
        detail: "Python multi-agent workflow runner supporting hosted Gemini, on-device LiteRT, and local OpenAI-compatible models.",
    },
];

const SAFETY_GUARDRAILS: &[SafetyGuardrail] = &[
    SafetyGuardrail {
        name: "RecruiterLock Exclusivity",
        scope: "hunt-domain",
        description: "Prevents conflicting direct and agency submissions for the same requisition or company track.",
    },
    SafetyGuardrail {
        name: "Rolling Company Caps",
        scope: "hunt-domain",
        description: "Enforces per-company rolling application windows so high-velocity pipelines never turn into spray-and-pray.",
    },
    SafetyGuardrail {
        name: "FactGraph Verification",
        scope: "hunt-ats",
        description: "Grounds tailored 1-page resumes strictly in verified source facts with clean pdftotext extraction checks.",
    },
    SafetyGuardrail {
        name: "Zero-PII Static Gate & Vault",
        scope: "hunt-store",
        description: "Validates public GitHub Pages telemetry against private identifiers and encrypts private snapshots with AES-256-GCM.",
    },
];

#[component]
pub fn HuntOsPage() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let container_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "mx-auto max-w-5xl px-4 pt-6 pb-28 sm:px-6 sm:pt-10 space-y-10"
    } else {
        "mx-auto max-w-5xl px-4 py-8 sm:px-6 sm:py-12 space-y-10"
    };

    view! {
        <Title text="HuntOS (Reignbow Arbiter) - Local-First Rust & Antigravity SDK OS | dabney.moe" />
        <Meta
            name="description"
            content="HuntOS (Lan, the Reignbow Arbiter) is a local-first, cross-platform Rust and Google Antigravity SDK operating system for technical job hunts and B2B consulting: SeaORM 2.0 SQLite, wasm32 hybrid BM25 + vector RRF search, hunt-mcp safety guardrails, multi-ATS discovery, and zero-PII WebCrypto AES-256-GCM publishing."
        />
        <Link rel="canonical" href="https://dabney.moe/hunt-os" />

        <NavBar />

        <div data-hunt-os-page="true" class=container_cls>
            // Hero Banner
            <section class="relative overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/95 via-slate-950 to-[#050814] p-7 sm:p-10">
                <div
                    aria-hidden="true"
                    class="pointer-events-none absolute inset-x-0 top-0 h-1 bg-gradient-to-r from-cyan-400 via-indigo-400 via-fuchsia-400 to-amber-300 opacity-85"
                ></div>
                <div
                    aria-hidden="true"
                    class="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(60%_55%_at_85%_0%,rgba(56,232,255,0.14),transparent),radial-gradient(45%_45%_at_15%_100%,rgba(245,196,81,0.10),transparent)]"
                ></div>

                <div class="flex flex-col gap-6 lg:flex-row lg:items-center lg:justify-between">
                    <div class="max-w-3xl space-y-4">
                        <div class="flex items-center gap-4">
                            <div class="flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl border border-amber-300/35 bg-[#01081b] p-2 shadow-lg shadow-cyan-500/10">
                                <img
                                    src=HUNT_OS_CREST_SVG
                                    alt="HuntOS Reignbow Arbiter celestial bow and lux-arrow crest"
                                    class="h-full w-full object-contain"
                                />
                            </div>
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-widest text-amber-300">
                                    "Lan, the Reignbow Arbiter · Local-First Rust + Antigravity SDK"
                                </p>
                                <h1 class="mt-1 text-2xl font-bold tracking-tight text-white sm:text-4xl">
                                    "HuntOS"
                                </h1>
                            </div>
                        </div>

                        <p class="text-base font-medium text-cyan-200">
                            "Precision targeting. Zero spray-and-pray. Celestial clarity."
                        </p>

                        <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                            "HuntOS is a local-first, cross-platform operating system for high-velocity "
                            "technical job hunts and independent Dabney.moe B2B engineering contracting. "
                            "Built in "
                            <code class="rounded bg-white/10 px-1.5 py-0.5 text-xs text-cyan-200">
                                "#![forbid(unsafe_code)]"
                            </code>
                            " Rust with a Google Antigravity SDK multi-agent sidecar, typed MCP tool "
                            "boundaries, reusable WebAssembly hybrid search, and zero-PII encrypted "
                            "static publishing."
                        </p>

                        <div class="flex flex-wrap gap-2 text-[11px] font-semibold">
                            <span class="rounded-full border border-cyan-400/35 bg-cyan-500/10 px-3 py-1 text-cyan-200">
                                "Tauri v2 Desktop & Mobile-Ready"
                            </span>
                            <span class="rounded-full border border-emerald-400/35 bg-emerald-500/10 px-3 py-1 text-emerald-200">
                                "Web / WASM + TV Big Picture UI"
                            </span>
                            <span class="rounded-full border border-amber-300/35 bg-amber-400/10 px-3 py-1 text-amber-200">
                                "SeaORM 2.0 + wasm32 Hybrid RRF Search"
                            </span>
                            <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 text-slate-200">
                                "Zero-PII WebCrypto AES-256-GCM Vault"
                            </span>
                        </div>

                        <div class="flex flex-wrap gap-3 pt-2">
                            <a
                                href=HUNT_OS_GITHUB_URL
                                target="_blank"
                                rel="noopener noreferrer"
                                on:click=move |ev| {
                                    if open_site_or_external(HUNT_OS_GITHUB_URL) {
                                        ev.prevent_default();
                                    }
                                }
                                class="inline-flex min-h-[44px] items-center rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                            >
                                "Explore on GitHub ↗"
                            </a>
                            <A
                                href="/#projects"
                                attr:class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-5 py-2.5 text-sm font-semibold text-white transition hover:border-white/35 hover:bg-white/5"
                            >
                                "All Flagship Projects"
                            </A>
                        </div>
                    </div>
                </div>
            </section>

            // Core Architecture Pillars
            <section aria-labelledby="huntos-pillars-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-400">
                        "System Architecture"
                    </p>
                    <h2
                        id="huntos-pillars-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Six pillars of the Reignbow Arbiter stack"
                    </h2>
                </div>

                <div class="grid gap-5 md:grid-cols-2">
                    {ARCHITECTURE_PILLARS
                        .iter()
                        .map(|pillar| {
                            view! {
                                <article class="flex flex-col rounded-2xl border border-white/10 bg-slate-900/55 p-6 transition hover:border-cyan-400/35">
                                    <p class=format!(
                                        "mb-2 inline-flex w-fit rounded-full border bg-white/[0.03] px-2.5 py-0.5 text-[11px] font-semibold uppercase tracking-wider {}",
                                        pillar.accent
                                    )>
                                        {pillar.eyebrow}
                                    </p>
                                    <h3 class="text-lg font-semibold text-white">{pillar.title}</h3>
                                    <p class="mt-2 text-sm leading-relaxed text-slate-300">
                                        {pillar.summary}
                                    </p>
                                    <ul class="mt-4 space-y-2 border-t border-white/10 pt-4">
                                        {pillar
                                            .highlights
                                            .iter()
                                            .map(|item| {
                                                view! {
                                                    <li class="flex gap-2.5 text-xs leading-relaxed text-slate-300">
                                                        <span
                                                            aria-hidden="true"
                                                            class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"
                                                        ></span>
                                                        <span>{*item}</span>
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                    </ul>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Safety & Privacy Guardrails
            <section
                aria-labelledby="huntos-guardrails-heading"
                class="rounded-3xl border border-emerald-400/25 bg-gradient-to-br from-emerald-500/[0.06] via-slate-950 to-slate-950 p-6 sm:p-8 space-y-5"
            >
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                        "Safety & Privacy Invariants"
                    </p>
                    <h2
                        id="huntos-guardrails-heading"
                        class="text-2xl font-bold tracking-tight text-white"
                    >
                        "Compiler-checked guardrails for autonomous agent workflows"
                    </h2>
                    <p class="max-w-3xl text-sm leading-relaxed text-slate-300">
                        "Agents never mutate state by editing raw files or bypassing policy checks. "
                        "Every tool call crosses hunt-mcp and validates against Rust domain rules, "
                        "zero-PII export checks, and optional Bitwarden CLI credential mediation."
                    </p>
                </div>

                <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    {SAFETY_GUARDRAILS
                        .iter()
                        .map(|guard| {
                            view! {
                                <div class="rounded-2xl border border-white/10 bg-slate-950/70 p-4">
                                    <p class="text-[11px] font-semibold uppercase tracking-wider text-emerald-300">
                                        {guard.scope}
                                    </p>
                                    <h3 class="mt-1 text-sm font-semibold text-white">
                                        {guard.name}
                                    </h3>
                                    <p class="mt-2 text-xs leading-relaxed text-slate-400">
                                        {guard.description}
                                    </p>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Workspace Crate Map
            <section aria-labelledby="huntos-workspace-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-amber-300">
                        "Workspace Layout"
                    </p>
                    <h2
                        id="huntos-workspace-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Modular Rust crates and Antigravity SDK sidecar"
                    </h2>
                </div>

                <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    {WORKSPACE_CRATES
                        .iter()
                        .map(|krate| {
                            view! {
                                <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-5">
                                    <code class="text-xs font-semibold text-cyan-300">
                                        {krate.path}
                                    </code>
                                    <h3 class="mt-1.5 text-sm font-semibold text-white">
                                        {krate.role}
                                    </h3>
                                    <p class="mt-1.5 text-xs leading-relaxed text-slate-400">
                                        {krate.detail}
                                    </p>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Footer CTA
            <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 sm:p-8 flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
                <div class="space-y-1">
                    <h2 class="text-lg font-semibold text-white">
                        "Inspect the source or run the local demo"
                    </h2>
                    <p class="text-sm text-slate-400">
                        "MIT-licensed Rust workspace with reproducible Nix dev shell, offline unit "
                        "tests, and zero-PII static publishing."
                    </p>
                </div>
                <div class="flex flex-wrap gap-3 shrink-0">
                    <a
                        href=HUNT_OS_GITHUB_URL
                        target="_blank"
                        rel="noopener noreferrer"
                        on:click=move |ev| {
                            if open_site_or_external(HUNT_OS_GITHUB_URL) {
                                ev.prevent_default();
                            }
                        }
                        class="inline-flex min-h-[44px] items-center rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                    >
                        "github.com/tyler274/hunt-os ↗"
                    </a>
                    <A
                        href="/#contact"
                        attr:class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-5 py-2.5 text-sm font-semibold text-white transition hover:border-white/35 hover:bg-white/5"
                    >
                        "Contracting Inquiries"
                    </A>
                </div>
            </section>
        </div>

        <Footer />
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    fn render_hunt_os_page() -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            crate::consent::provide_consent_context();
            crate::i18n::provide_i18n_context();
            provide_context(RequestUrl::new("/hunt-os"));
            view! {
                <Router>
                    <HuntOsPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        html
    }

    #[test]
    fn hunt_os_showcase_renders_all_core_pillars_and_links() {
        let html = render_hunt_os_page();

        assert!(html.contains(r#"data-hunt-os-page="true""#));
        assert!(html.contains("Lan, the Reignbow Arbiter"));
        assert!(html.contains("SeaORM 2.0"));
        assert!(html.contains("sea-orm-migration"));
        assert!(html.contains("crates/hunt-search"));
        assert!(html.contains("RRF-60"));
        assert!(html.contains("Google Antigravity SDK"));
        assert!(html.contains("hunt-mcp"));
        assert!(html.contains("RecruiterLock"));
        assert!(html.contains("CompanyPolicy"));
        assert!(html.contains("FactGraph"));
        assert!(html.contains("ContractB2B"));
        assert!(html.contains("AES-256-GCM"));
        assert!(html.contains("Bitwarden"));
        assert!(html.contains("Tauri v2"));
        assert!(html.contains("TV Big Picture"));
        assert!(html.contains(HUNT_OS_GITHUB_URL));
        assert!(html.contains(HUNT_OS_CREST_SVG));

        for crate_item in WORKSPACE_CRATES {
            assert!(
                html.contains(crate_item.path),
                "missing crate entry: {}",
                crate_item.path
            );
        }
    }

    #[test]
    fn hunt_os_showcase_contains_zero_em_dashes_and_no_private_pii() {
        let html = render_hunt_os_page();

        assert!(
            !html.contains('\u{2014}'),
            "HuntOS page must never contain Unicode em dashes (U+2014)"
        );
        // Ensure no personal phone numbers or private email addresses appear on the showcase page.
        assert!(!html.contains("516-776"), "phone number must not appear");
        assert!(!html.contains("776-7470"), "phone number must not appear");
        assert!(
            !html.contains("@gmail.com"),
            "private gmail address must not appear"
        );
    }
}
