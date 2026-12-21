//! Showcase page for the Elysian Realm OS stack at `/elysian`.
//!
//! Presents the full open-source operating-system ecosystem, domain-grouped
//! kernel workspace, 3-device reference hardware matrix, 3-tier verification
//! and AAG/ATG bounds, publications, and governance without any private PII,
//! em dashes (U+2014), or references to unrelated clinical products.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;

use crate::data::elysian::{
    ELYSIAN_REALM_EMBLEM, ELYSIAN_REALM_GITHUB_URL, ELYSIAN_ROADMAP_URL, GOVERNANCE_ITEMS,
    HARDWARE_TARGETS, PUBLICATIONS, STACK_REPOS, VERIFICATION_TIERS, WORKSPACE_LAYERS,
};
use crate::sections::{open_site_or_external, Footer, NavBar};
use crate::AppShellMode;

#[component]
pub fn ElysianStackPage() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let container_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "mx-auto max-w-5xl px-4 pt-6 pb-28 sm:px-6 sm:pt-10 space-y-12"
    } else {
        "mx-auto max-w-5xl px-4 py-8 sm:px-6 sm:py-12 space-y-12"
    };

    view! {
        <Title text="Elysian Realm OS Stack - Rust Kernel, UEFI, Linker & Allocator | dabney.moe" />
        <Meta
            name="description"
            content="The Elysian Realm OS stack built in safe Rust: Elysia Linux-compatible kernel, PhiLia093 UEFI bootloader, ElyLD incremental ELF linker, ElyMalloc unified allocator, multi-device reference profiles, formal proofs, 17-chapter book, and white papers P1-P8."
        />
        <Link rel="canonical" href="https://dabney.moe/elysian" />

        <NavBar />

        <div data-elysian-page="true" class=container_cls>
            // Hero Banner
            <section class="relative overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/95 via-slate-950 to-[#0d0714] p-7 sm:p-10">
                <div
                    aria-hidden="true"
                    class="pointer-events-none absolute inset-x-0 top-0 h-1 bg-gradient-to-r from-rose-300 via-cyan-300 to-fuchsia-300 opacity-85"
                ></div>
                <div
                    aria-hidden="true"
                    class="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(60%_55%_at_85%_0%,rgba(244,184,208,0.14),transparent),radial-gradient(45%_45%_at_15%_100%,rgba(56,232,255,0.11),transparent)]"
                ></div>

                <div class="max-w-3xl space-y-4">
                    <div class="flex items-center gap-4">
                        <div class="flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl border border-rose-200/35 bg-[#120c1a] p-1.5 shadow-lg shadow-rose-300/10">
                            <img
                                src=ELYSIAN_REALM_EMBLEM
                                alt="Elysian Realm crystalline emblem"
                                class="h-full w-full rounded-xl object-contain"
                            />
                        </div>
                        <div>
                            <p class="text-xs font-semibold uppercase tracking-widest text-rose-200">
                                "Open-Source Rust Operating System Stack"
                            </p>
                            <h1 class="mt-1 text-2xl font-bold tracking-tight text-white sm:text-4xl">
                                "Elysian Realm OS Stack"
                            </h1>
                        </div>
                    </div>

                    <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                        "A modular, formally verified systems stack written in modern Rust: "
                        "the Elysia Linux-compatible kernel, PhiLia093 UEFI bootloader, ElyLD "
                        "incremental ELF linker, ElyMalloc unified allocator, reproducible NixOS "
                        "workstation profiles, headless hardware oracles, a 17-chapter book, and "
                        "eight arXiv-safe companion papers."
                    </p>

                    <div class="flex flex-wrap gap-2 text-[11px] font-semibold">
                        <span class="rounded-full border border-rose-200/35 bg-rose-300/10 px-3 py-1 text-rose-100">
                            "x86_64 & aarch64"
                        </span>
                        <span class="rounded-full border border-cyan-300/35 bg-cyan-400/10 px-3 py-1 text-cyan-200">
                            "Native Encrypted ZFS"
                        </span>
                        <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 text-slate-200">
                            "Verus, Kani, Loom, Miri & Lean 4"
                        </span>
                        <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 text-slate-200">
                            "DCO 1.1 & SemVer 2.0.0"
                        </span>
                    </div>

                    <div class="flex flex-wrap gap-3 pt-2">
                        <a
                            href=ELYSIAN_REALM_GITHUB_URL
                            target="_blank"
                            rel="noopener noreferrer"
                            on:click=move |ev| {
                                if open_site_or_external(ELYSIAN_REALM_GITHUB_URL) {
                                    ev.prevent_default();
                                }
                            }
                            class="inline-flex min-h-[44px] items-center rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                        >
                            "Explore Elysian Realm ↗"
                        </a>
                        <a
                            href=ELYSIAN_ROADMAP_URL
                            target="_blank"
                            rel="noopener noreferrer"
                            on:click=move |ev| {
                                if open_site_or_external(ELYSIAN_ROADMAP_URL) {
                                    ev.prevent_default();
                                }
                            }
                            class="inline-flex min-h-[44px] items-center rounded-full border border-rose-200/35 px-5 py-2.5 text-sm font-semibold text-rose-100 transition hover:border-rose-200/60 hover:bg-rose-200/10"
                        >
                            "Public Roadmap ↗"
                        </a>
                        <A
                            href="/#projects"
                            attr:class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-5 py-2.5 text-sm font-semibold text-white transition hover:border-white/35 hover:bg-white/5"
                        >
                            "All Projects"
                        </A>
                    </div>
                </div>
            </section>

            // Repositories
            <section id="repositories" aria-labelledby="elysian-repos-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-rose-200">
                        "Ecosystem Repositories"
                    </p>
                    <h2
                        id="elysian-repos-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Six coordinated repositories"
                    </h2>
                </div>

                <div class="grid gap-4 md:grid-cols-2">
                    {STACK_REPOS
                        .iter()
                        .map(|repo| {
                            view! {
                                <article class="flex flex-col rounded-2xl border border-white/10 bg-slate-900/55 p-6 transition hover:border-cyan-400/35">
                                    <div class="flex items-center gap-3">
                                        {repo.icon.map(|src| view! {
                                            <img
                                                src=src
                                                alt=format!("{} emblem", repo.name)
                                                class="h-11 w-11 shrink-0 rounded-xl border border-white/10 bg-[#120c1a] object-contain p-0.5"
                                            />
                                        })}
                                        <div class="min-w-0">
                                            <h3 class="text-lg font-semibold text-white">
                                                {repo.name}
                                            </h3>
                                            <p class="text-xs font-mono text-cyan-300">
                                                {repo.slug}
                                            </p>
                                        </div>
                                    </div>
                                    <p class="mt-3 flex-1 text-sm leading-relaxed text-slate-300">
                                        {repo.role}
                                    </p>
                                    <p class="mt-3 text-xs text-slate-400">{repo.attribution}</p>
                                    <div class="mt-3 pt-2 border-t border-white/10">
                                        <a
                                            href=repo.url
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            on:click=move |ev| {
                                                if open_site_or_external(repo.url) {
                                                    ev.prevent_default();
                                                }
                                            }
                                            class="inline-flex min-h-[44px] items-center gap-1 text-sm font-semibold text-cyan-300 hover:text-cyan-200"
                                        >
                                            "Open repository"
                                            <span aria-hidden="true">"↗"</span>
                                        </a>
                                    </div>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Domain-Grouped Kernel Workspace
            <section id="kernel" aria-labelledby="elysian-kernel-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                        "Phase 3 Kernel Architecture"
                    </p>
                    <h2
                        id="elysian-kernel-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Domain-grouped Elysia workspace layout"
                    </h2>
                    <p class="max-w-3xl text-sm leading-relaxed text-slate-300">
                        "Hosted in the standalone tyler274/Elysia virtual workspace (master 06461b07; "
                        "tyler274/moss-kernel retained read-only as the archived predecessor): "
                        "117 modular crates across 8 domain groups, 417 Verus proofs (65 files), "
                        "726 Kani harnesses, 57 Loom tests, 1,513 Miri tests (+24 doctests), and "
                        "94.0% forbid(unsafe_code) crate share (110/117, 72.1% LOC)."
                    </p>
                </div>

                <div class="grid gap-4 sm:grid-cols-2">
                    {WORKSPACE_LAYERS
                        .iter()
                        .map(|layer| {
                            view! {
                                <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-5">
                                    <code class="text-xs font-semibold text-rose-200">
                                        {layer.path}
                                    </code>
                                    <h3 class="mt-1.5 text-sm font-semibold text-white">
                                        {layer.role}
                                    </h3>
                                    <p class="mt-1.5 text-xs leading-relaxed text-slate-400">
                                        {layer.detail}
                                    </p>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // 3-Device Reference Hardware Matrix
            <section id="hardware" aria-labelledby="elysian-hw-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-rose-200">
                        "Reference Hardware Matrix"
                    </p>
                    <h2
                        id="elysian-hw-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Three target workstation classes"
                    </h2>
                </div>

                <div class="grid gap-4 lg:grid-cols-3">
                    {HARDWARE_TARGETS
                        .iter()
                        .map(|hw| {
                            view! {
                                <article class="flex flex-col rounded-2xl border border-white/10 bg-slate-900/55 p-5">
                                    <div class="flex items-center justify-between gap-2">
                                        <h3 class="text-base font-semibold text-white">
                                            {hw.codename}
                                        </h3>
                                        <span class="rounded-full border border-cyan-300/35 bg-cyan-400/10 px-2.5 py-0.5 text-[11px] font-semibold text-cyan-200">
                                            {hw.arch}
                                        </span>
                                    </div>
                                    <p class="mt-1 text-xs font-medium text-rose-200">{hw.model}</p>
                                    <dl class="mt-4 space-y-2 text-xs text-slate-300">
                                        <div>
                                            <dt class="font-semibold text-slate-400">"CPU / SoC"</dt>
                                            <dd>{hw.cpu}</dd>
                                        </div>
                                        <div>
                                            <dt class="font-semibold text-slate-400">"Graphics"</dt>
                                            <dd>{hw.gpu}</dd>
                                        </div>
                                        <div>
                                            <dt class="font-semibold text-slate-400">"Memory & Storage"</dt>
                                            <dd>{hw.memory_storage}</dd>
                                        </div>
                                        <div>
                                            <dt class="font-semibold text-slate-400">"I/O & Wireless"</dt>
                                            <dd>{hw.io_wireless}</dd>
                                        </div>
                                    </dl>
                                    <p class="mt-4 border-t border-white/10 pt-3 text-[11px] text-slate-400">
                                        {hw.status}
                                    </p>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Verification Tiers & AAG/ATG Bounds
            <section
                id="verification"
                aria-labelledby="elysian-verify-heading"
                class="rounded-3xl border border-cyan-400/25 bg-gradient-to-br from-cyan-500/[0.05] via-slate-950 to-slate-950 p-6 sm:p-8 space-y-5"
            >
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                        "Verification & Formal Bounds"
                    </p>
                    <h2
                        id="elysian-verify-heading"
                        class="text-2xl font-bold tracking-tight text-white"
                    >
                        "Three-tier assurance pipeline and AAG/ATG complexity bounds"
                    </h2>
                </div>

                <div class="grid gap-4 md:grid-cols-3">
                    {VERIFICATION_TIERS
                        .iter()
                        .map(|tier| {
                            view! {
                                <div class="rounded-2xl border border-white/10 bg-slate-950/70 p-4">
                                    <p class="text-[11px] font-semibold uppercase tracking-wider text-rose-200">
                                        {tier.tier}
                                    </p>
                                    <h3 class="mt-1 text-sm font-semibold text-white">
                                        {tier.title}
                                    </h3>
                                    <p class="mt-1 font-mono text-[11px] text-cyan-300">
                                        {tier.tools}
                                    </p>
                                    <p class="mt-2 text-xs leading-relaxed text-slate-400">
                                        {tier.detail}
                                    </p>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Publications
            <section id="publications" aria-labelledby="elysian-pub-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-rose-200">
                        "Publications"
                    </p>
                    <h2
                        id="elysian-pub-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Book and companion technical papers"
                    </h2>
                </div>

                <div class="grid gap-4 md:grid-cols-2">
                    {PUBLICATIONS
                        .iter()
                        .map(|pub_item| {
                            view! {
                                <article class="rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                                    <p class="text-[11px] font-semibold uppercase tracking-wider text-cyan-300">
                                        {pub_item.label}
                                    </p>
                                    <h3 class="mt-1.5 text-base font-semibold text-white">
                                        {pub_item.title}
                                    </h3>
                                    <p class="mt-2 text-sm leading-relaxed text-slate-400">
                                        {pub_item.detail}
                                    </p>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // Governance & Release Engineering
            <section id="governance" aria-labelledby="elysian-gov-heading" class="space-y-5">
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                        "Open Governance & Release Engineering"
                    </p>
                    <h2
                        id="elysian-gov-heading"
                        class="text-2xl font-bold tracking-tight text-white sm:text-3xl"
                    >
                        "Transparent roadmap, DCO 1.1, and reproducible publishing"
                    </h2>
                </div>

                <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    {GOVERNANCE_ITEMS
                        .iter()
                        .map(|item| {
                            view! {
                                <div class="rounded-2xl border border-white/10 bg-slate-900/45 p-4">
                                    <h3 class="text-sm font-semibold text-white">{item.name}</h3>
                                    <p class="mt-2 text-xs leading-relaxed text-slate-400">
                                        {item.detail}
                                    </p>
                                </div>
                            }
                        })
                        .collect_view()}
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

    fn render_elysian_page() -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            crate::consent::provide_consent_context();
            crate::i18n::provide_i18n_context();
            provide_context(RequestUrl::new("/elysian"));
            view! {
                <Router>
                    <ElysianStackPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        html
    }

    #[test]
    fn elysian_showcase_renders_repos_hardware_and_governance() {
        let html = render_elysian_page();

        assert!(html.contains(r#"data-elysian-page="true""#));
        for url in [
            "https://github.com/tyler274/elysian-realm",
            "https://github.com/tyler274/PhiLia093",
            "https://github.com/tyler274/ElyLD",
            "https://github.com/tyler274/ElyMalloc",
            "https://github.com/tyler274/Elysia",
            "https://github.com/tyler274/nixos",
            "https://github.com/users/tyler274/projects/1",
        ] {
            assert!(html.contains(url), "missing repo URL: {url}");
        }
        for hw in ["Cyrene", "21FA002TUS", "X1E80100"] {
            assert!(html.contains(hw), "missing hardware target: {hw}");
        }
        for metric in [
            "117 modular crates",
            "417 Verus",
            "726 Kani",
            "57 Loom",
            "1,513 Miri",
            "94.0%",
            "110/117",
            "72.1% LOC",
        ] {
            assert!(html.contains(metric), "missing Elysia metric: {metric}");
        }
        for anchor in [
            r#"id="repositories""#,
            r#"id="kernel""#,
            r#"id="hardware""#,
            r#"id="verification""#,
            r#"id="publications""#,
            r#"id="governance""#,
        ] {
            assert!(html.contains(anchor), "missing section anchor: {anchor}");
        }
        for icon in [
            "/elysian/elysian-realm-emblem.png",
            "/elysian/elysia-kernel-emblem.png",
            "/elysian/philia093-emblem.png",
            "/elysian/elyld-emblem.png",
            "/elysian/elymalloc-emblem.png",
        ] {
            assert!(html.contains(icon), "missing emblem path: {icon}");
        }
    }

    #[test]
    fn elysian_showcase_has_zero_em_dashes_pii_or_curie_refs() {
        let html = render_elysian_page();
        assert!(
            !html.contains('\u{2014}'),
            "/elysian page must never contain Unicode em dashes (U+2014)"
        );
        // Strip the shared NavBar/Footer region when checking for unrelated clinical labels.
        let start = html
            .find(r#"data-elysian-page="true""#)
            .expect("elysian container missing");
        let end = html[start..]
            .find("<footer")
            .map(|offset| start + offset)
            .unwrap_or(html.len());
        let body = &html[start..end];
        assert!(
            !body.to_ascii_lowercase().contains("curie"),
            "/elysian page content must not reference Curie"
        );
        assert!(!html.contains("516-776"), "phone number must not appear");
        assert!(!html.contains("776-7470"), "phone number must not appear");
        assert!(
            !html.contains("@gmail.com"),
            "private gmail address must not appear"
        );
    }
}
