//! Route shell for `/tools/recovery`; all search, shard caching, filtering, and side-by-side
//! comparison UI live in the dedicated `ui-recovery` workspace crate for fast parallel builds.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;
use leptos_router::hooks::use_location;

pub use ui_recovery::*;

use crate::i18n::{t, use_locale, Locale, Msg};
use crate::patient_demo::ClinicalSuiteSwitcher;
use crate::sections::{Footer, NavBar};
use crate::AppShellMode;

/// Dedicated standalone page for Recovery Search under `dabney.moe` Tools (`/tools/recovery`),
/// replacing the separate `dei.dabney.moe` site.
#[component]
pub fn RecoveryToolPage() -> impl IntoView {
    let location = use_location();
    let locale = use_locale();
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let initial_state = state_from_query(&location.search.get_untracked());
    let section_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "border-b border-white/5 px-4 pt-6 pb-28 sm:px-6 sm:pt-10"
    } else {
        "border-b border-white/5 px-4 py-12 sm:px-6 sm:py-16"
    };

    view! {
        <Title text="Recovery & Mental Health Facility Finder | Tools | dabney.moe" />
        <Meta
            name="description"
            content="Search U.S. mental health and addiction recovery facilities privately on your device by care setting, insurance, amenities (pools, hot tubs, food, electronics policy), and exact staff license types (MD vs DO, Psychiatrist vs PMHNP/NP)."
        />
        <Link rel="canonical" href="https://dabney.moe/tools/recovery" />
        <NavBar />
        <section data-recovery-tool-page="true" class=section_cls>
            <div class="mx-auto max-w-6xl space-y-6">
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <p class="text-xs font-semibold uppercase tracking-widest text-cyan-400">
                            {move || t(locale.get(), Msg::RecoveryEyebrow)}
                        </p>
                        <h1 class="mt-1 text-2xl font-bold tracking-tight text-white sm:text-4xl">
                            {move || {
                                let loc = locale.get();
                                if loc == Locale::En {
                                    "Recovery & Mental Health Facility Finder"
                                } else {
                                    t(loc, Msg::ToolRecoveryFinder)
                                }
                            }}
                        </h1>
                        <p class="mt-2 max-w-3xl text-sm leading-relaxed text-slate-300">
                            "Compare U.S. treatment facilities privately on your device, including everything aside from the care (pools, hot tubs, rooms, food situation, electronic device rules, smoking/vaping) and exact clinical staff licensure (MD vs DO, Psychiatrist vs Nurse Practitioner)."
                        </p>
                    </div>
                    <div class="flex flex-wrap items-center gap-2 text-xs">
                        <A href="/mental-health">
                            <span class="inline-flex min-h-[38px] items-center gap-1 rounded-full border border-white/15 bg-white/[0.04] px-3.5 py-1.5 font-medium text-slate-200 transition hover:border-cyan-400/40 hover:text-white">
                                <span>{move || t(locale.get(), Msg::SuiteMentalHealth)}</span>
                                <span class="inline-block rtl:rotate-180" aria-hidden="true">"→"</span>
                            </span>
                        </A>
                    </div>
                </div>

                <div class="print-hide print:hidden">
                    <ClinicalSuiteSwitcher />
                </div>

                <RecoverySearchSection
                    initial_state=initial_state.unwrap_or_else(|| "CO".to_string())
                    initial_search=location.search.get_untracked()
                />

                <div class="rounded-xl border border-white/10 bg-slate-900/50 p-4 text-xs leading-relaxed text-slate-400">
                    <p class="font-semibold text-slate-200">"Data Sources, Caching & Provenance"</p>
                    <p class="mt-1">
                        "Base directory listings come from SAMHSA FindTreatment.gov. Staff license distinctions (MD vs DO, Psychiatrist vs PMHNP/NP vs PA, PhD vs PsyD, LCSW, LPC, LMFT) are enriched via the CMS NPPES NPI Registry, state licensing boards, and facility team pages. Policies (phones/laptops, visitation, off-site passes, MAT, pets, intake, blackout periods, accreditations) and non-care amenities come from facility websites and curated overrides, while quality ratings and psychiatric safety metrics come from CMS Care Compare / HCAHPS / IPFQR and public review profiles ("
                        <code class="rounded bg-white/5 px-1.5 py-0.5 text-slate-200">"cargo run -p recovery-index --features cli"</code>
                        "). State shards are SHA-256 versioned and cached in your browser's Cache Storage for instant repeat loads and offline resilience. Always confirm current policies directly with the facility before admission."
                    </p>
                </div>
            </div>
        </section>
        <Footer />
    }
}
