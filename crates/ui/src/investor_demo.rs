//! Executive & Investor Product Demonstration page (`/demo` and `/investors`).
//!
//! Designed for potential investors, clinical partners, and health-system
//! leaders to grasp Curie by Dabney.moe in 30 seconds and launch straight into
//! live zero-PHI interactive demonstrations across patient, diabetes, mental
//! health, physician, and native Android surfaces.
//!
//! Every technical, architectural, and regulatory statement on this page is
//! grounded directly in the shipped repository codebase.

use std::collections::HashSet;

use clinical_workspace::{
    calculate_monthly_economics, BaaGatewayTopology, EconomicsScenario, FixedPlatformOverhead,
    GeminiRoutingProfile, COST_CITATIONS, DEFAULT_PATIENT_PROFILE, DEFAULT_PHYSICIAN_PROFILE,
    HEALTH_PASSPORT_SCHEMA, PANEL_PASSPORT_SCHEMA, PRICING_SNAPSHOT_DATE,
};
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;

use crate::android_download::{ANDROID_APP_PACKAGE, ANDROID_APP_VERSION};
use crate::i18n::{Locale, Msg};
use crate::sections::{CrestSize, DabneyCrestBadge, Footer, NavBar, EMAIL};

/// Interactive filter category for the guided demonstration tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TrackFilter {
    #[default]
    All,
    Patient,
    Physician,
    Mobile,
}

impl TrackFilter {
    const ALL: &'static [Self] = &[Self::All, Self::Patient, Self::Physician, Self::Mobile];

    const fn label(self) -> &'static str {
        match self {
            Self::All => "All Live Tracks (5)",
            Self::Patient => "Patient & Consumer",
            Self::Physician => "Physician & Clinic",
            Self::Mobile => "Android & On-Device",
        }
    }

    const fn matches(self, category: TrackCategory) -> bool {
        match self {
            Self::All => true,
            Self::Patient => matches!(category, TrackCategory::Patient),
            Self::Physician => matches!(category, TrackCategory::Physician),
            Self::Mobile => matches!(category, TrackCategory::Mobile),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackCategory {
    Patient,
    Physician,
    Mobile,
}

struct ProblemSolution {
    number: &'static str,
    problem_title: &'static str,
    problem_detail: &'static str,
    solution_title: &'static str,
    solution_detail: &'static str,
}

struct GuidedDemoTrack {
    id: &'static str,
    step_num: &'static str,
    audience_badge: &'static str,
    category: TrackCategory,
    title: &'static str,
    summary: &'static str,
    href: &'static str,
    cta_label: &'static str,
    checklist: &'static [&'static str],
}

const PROBLEM_SOLUTIONS: &[ProblemSolution] = &[
    ProblemSolution {
        number: "01",
        problem_title: "Fragmented patient charts across siloed portals",
        problem_detail: "Patients bounce between primary care, specialists, labs, and urgent care, repeating medications, allergies, and history from memory at every intake desk.",
        solution_title: "Tamper-verified Portable Health Passports",
        solution_detail: "Patients assemble EHR portals, PDFs, emails, and paper notes into one SHA-256-verified dabney.health_passport.v1 file plus a 1-page waiting-room handout tailored to the clinician they are seeing, exported alongside HL7 FHIR R4 IPS, C-CDA, and HL7v2.",
    },
    ProblemSolution {
        number: "02",
        problem_title: "Portal fatigue & unexplained medical jargon",
        problem_detail: "Consumer patient portals dump raw clinical tables and acronyms onto stressed families without plain-language explanations, readable typography, or language access.",
        solution_title: "Plain-language companion built for real humans",
        solution_detail: "Curie pairs everyday language, an Easy Reading / Large Text comfort mode, 9 compile-time localized languages (including Semitic RTL), and device-only private notes that are guaranteed excluded from every export.",
    },
    ProblemSolution {
        number: "03",
        problem_title: "HIPAA / BAA deadlock stalling physician AI",
        problem_detail: "Clinicians want fast chart synthesis and reply drafting, but cannot paste real patient PHI into consumer AI tools, and lengthy enterprise procurement blocks adoption.",
        solution_title: "Non-BAA Safe Mode + Executed HIPAA BAA gate",
        solution_detail: "Physicians run local offline Rust chart search and loopback Ollama / LM Studio immediately with zero cloud PHI exposure. Fail-closed gating blocks third-party cloud LLMs on imported real data unless an Executed HIPAA BAA is attested for an eligible enterprise endpoint.",
    },
    ProblemSolution {
        number: "04",
        problem_title: "Privacy distrust & behavioral-health stigma",
        problem_detail: "Patients hesitate to track mood, sleep, glucose, or recovery history when cloud apps harvest health telemetry or commingle sensitive behavioral records.",
        solution_title: "Zero server PHI & 42 CFR Part 2 fail-closed isolation",
        solution_detail: "The web server stores zero PHI. Substance Use Disorder (SUD) records and separately maintained 42 CFR § 2.31(b) counseling notes are withheld by default from exports and AI context, while Diabetes & Mental Health stay on separate uncluttered panels with default-linked on-device tracking and independent per-clinician Passport sharing.",
    },
];

const GUIDED_DEMO_TRACKS: &[GuidedDemoTrack] = &[
    GuidedDemoTrack {
        id: "patient",
        step_num: "01",
        audience_badge: "Everyday Patient & Caregiver",
        category: TrackCategory::Patient,
        title: "Patient Experience & Portable Health Passport",
        summary: "Walk through how an everyday person turns fragmented records into a calm summary, asks cited questions, and prints a 1-page handout for their next visit.",
        href: "/clinical/patient",
        cta_label: "Launch Patient Demo →",
        checklist: &[
            "Toggle Easy Reading (Simple & Large Text) and switch between the 4 fictional patient profiles.",
            "Ask the Passport Guide a question and click an inline citation chip to jump straight to the verbatim source record.",
            "Choose who you are seeing (Primary Care, Endocrinology, Psychiatry, or ER) to preview a 1-page Waiting-Room Handout and SHA-256 dabney.health_passport.v1 / FHIR R4 IPS export.",
        ],
    },
    GuidedDemoTrack {
        id: "diabetes",
        step_num: "02",
        audience_badge: "Metabolic & Endocrinology",
        category: TrackCategory::Patient,
        title: "Diabetes Panel & Commercial CGM Analytics",
        summary: "Inspect client-side continuous glucose monitoring analytics, HbA1c & insulin logs, and opt-in endocrinology handoffs running entirely in WebAssembly.",
        href: "/clinical/diabetes",
        cta_label: "Launch Diabetes Panel →",
        checklist: &[
            "Review the pre-loaded synthetic 14-day CGM curve (2D & 3D views) alongside Time-in-Range, GMI, CV, and risk summaries.",
            "Test local commercial CGM CSV/JSON import validation and sample HbA1c / insulin logging with zero server upload.",
            "Preview how a Diabetes summary attaches to the Endocrinology Health Passport only when the patient opts in.",
        ],
    },
    GuidedDemoTrack {
        id: "mental-health",
        step_num: "03",
        audience_badge: "Behavioral Health & Recovery",
        category: TrackCategory::Patient,
        title: "Mental Health & Self-Diagnostics",
        summary: "Private on-device mood, anxiety, elevated-energy, and sleep check-ins paired with a personal safety plan and nationwide care finder.",
        href: "/mental-health",
        cta_label: "Launch Mental Health Suite →",
        checklist: &[
            "Log a sample check-in across PHQ-9, GAD-7, ASRM, or ISI scales and inspect longitudinal local trends.",
            "Open the Safety Plan and the integrated Recovery & Mental Health Finder (/tools/recovery) with 988 crisis access.",
            "Verify the strict isolation boundary: behavioral health and 42 CFR Part 2 records stay private unless explicitly opted in.",
        ],
    },
    GuidedDemoTrack {
        id: "physician",
        step_num: "04",
        audience_badge: "Practicing Physician & Care Team",
        category: TrackCategory::Physician,
        title: "Physician Workspace & BAA-Safe Agentic Harness",
        summary: "See how clinicians triage a 4-patient panel, inspect exact per-patient record citations, review draft replies, and enforce HIPAA BAA safety gates.",
        href: "/clinical/physician",
        cta_label: "Launch Physician Workspace →",
        checklist: &[
            "Filter the 4-patient synthetic panel by urgency (High / Moderate / Routine / Has Draft) and click any verbatim chart citation.",
            "Review a pending portal reply draft (Approve locally or Hold for visit) and inspect Non-BAA Safe Mode vs. the Executed HIPAA BAA toggle in the AI Provider bar.",
            "Export a 1-page Shift Sign-Out Brief or tamper-verified dabney.panel_passport.v1 bundle for cross-shift handoff.",
        ],
    },
    GuidedDemoTrack {
        id: "android",
        step_num: "05",
        audience_badge: "Mobile & On-Device Privacy Stack",
        category: TrackCategory::Mobile,
        title: "Native Android App (APK, F-Droid & Personal Vault Architecture)",
        summary: "Inspect the live signed universal Android release compiled from the same Rust core, plus the native Health Connect, Keystore Vault, and Gemini Nano bridges.",
        href: "/android",
        cta_label: "Open Android Hub →",
        checklist: &[
            "Verify the live cryptographically signed F-Droid repository (fdroidrepos:// one-tap link + scannable QR code) and Obtainium auto-update JSON.",
            "Inspect the direct signed universal APK (arm64-v8a + x86_64, 16 KB page-size aligned) with published SHA-256 checksums and signing certificate fingerprint.",
            "Compare the zero-PHI public demo package (moe.dabney.demo) with the opt-in personal build architecture (Health Connect, Android Keystore Encrypted Vault, Gemini Nano AICore).",
        ],
    },
];

/// Flagship Investor & Partner Product Demonstration page (`/demo` and `/investors`).
#[component]
pub fn InvestorDemoPage() -> impl IntoView {
    let active_filter = RwSignal::new(TrackFilter::All);
    let checked_steps = RwSignal::new(HashSet::<(&'static str, usize)>::new());

    // Live GCP + Gemini / Concentrate AI unit-economics simulator state.
    let econ_topology = RwSignal::new(BaaGatewayTopology::GcpVertexDirect);
    let econ_physician_model = RwSignal::new(GeminiRoutingProfile::RecommendedBlended80Flash20Pro);
    let econ_high_headroom = RwSignal::new(false);
    let econ_regional_pin = RwSignal::new(false);
    let econ_patients = RwSignal::new(100_u32);
    let econ_physicians = RwSignal::new(25_u32);
    let econ_labor_usd = RwSignal::new(0_u32);

    let econ_report = Signal::derive(move || {
        let fixed_overhead = if econ_high_headroom.get() {
            FixedPlatformOverhead::CONSERVATIVE_HEADROOM
        } else {
            FixedPlatformOverhead::LEAN_PRODUCTION
        };
        calculate_monthly_economics(EconomicsScenario {
            topology: econ_topology.get(),
            patient_model: GeminiRoutingProfile::Gemini3Flash,
            physician_model: econ_physician_model.get(),
            pin_us_regional_endpoint: econ_regional_pin.get(),
            patient_subscribers: econ_patients.get(),
            physician_seats: econ_physicians.get(),
            patient_price_usd: DEFAULT_PATIENT_PROFILE.monthly_price_usd,
            physician_price_usd: DEFAULT_PHYSICIAN_PROFILE.monthly_price_usd,
            fixed_overhead,
            monthly_labor_usd: f64::from(econ_labor_usd.get()),
        })
    });

    let total_steps: usize = GUIDED_DEMO_TRACKS.iter().map(|t| t.checklist.len()).sum();
    let completed_count = move || checked_steps.get().len();
    let locale_count = Locale::ALL.len();

    let toggle_step = move |track_id: &'static str, step_idx: usize| {
        checked_steps.update(|set| {
            let key = (track_id, step_idx);
            if !set.remove(&key) {
                set.insert(key);
            }
        });
    };

    let clear_checklist = move |_| {
        checked_steps.set(HashSet::new());
    };

    let mailto = format!("mailto:{EMAIL}?subject=Dabney.moe%20Curie%20Product%20Demo");

    view! {
        <Title text="Product Demonstration & Investor Overview - Curie by Dabney.moe" />
        <Meta
            name="description"
            content="Executive product demonstration of Curie by Dabney.moe: single pure-Rust + WebAssembly clinical platform shipping Web, Android, and Desktop with zero server PHI storage, Portable Health Passports, 42 CFR Part 2 isolation, and Physician Non-BAA Safe Mode."
        />
        <Link rel="canonical" href="https://dabney.moe/demo" />

        <NavBar />

        <div class="mx-auto max-w-5xl px-4 py-10 sm:px-6 sm:py-14 space-y-14">
            // 1. Executive Hero
            <section class="relative overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/95 via-slate-950 to-slate-950 p-7 sm:p-11">
                <div class="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(65%_55%_at_85%_0%,rgba(34,211,238,0.16),transparent),radial-gradient(45%_40%_at_15%_95%,rgba(16,185,129,0.12),transparent)]"></div>
                <div class="flex flex-col gap-8 lg:flex-row lg:items-start lg:justify-between">
                    <div class="max-w-2xl space-y-5">
                        <div class="inline-flex items-center gap-3">
                            <DabneyCrestBadge size=CrestSize::Md decorative=true />
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-widest text-cyan-400">
                                    "Curie by Dabney.moe · Product Demonstration"
                                </p>
                                <p class="text-xs text-slate-400">
                                    "For Investors, Clinical Leaders & Health-System Partners"
                                </p>
                            </div>
                        </div>

                        <h1 class="text-3xl font-bold leading-tight tracking-tight text-white sm:text-5xl">
                            "Private clinical intelligence & portable health records, with zero server PHI."
                        </h1>

                        <p class="text-base leading-relaxed text-slate-300 sm:text-lg">
                            "Curie runs directly on the user's device, never storing patient medical records on our servers. "
                            "Everyday patients turn scattered charts into a tamper-verified Portable Health Passport and 1-page waiting-room handout. "
                            "Practicing physicians triage panels with verbatim chart citations and fail-closed HIPAA BAA controls, without waiting on cloud data lakes."
                        </p>

                        <div class="flex flex-wrap gap-3 pt-1">
                            <a
                                href="#guided-tracks"
                                class="inline-flex min-h-[44px] items-center rounded-full bg-cyan-500 px-6 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                            >
                                "Start 30-Second Guided Demos ↓"
                            </a>
                            <A
                                href="/clinical/patient"
                                attr:class="inline-flex min-h-[44px] items-center rounded-full bg-emerald-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400"
                            >
                                "Try Patient Demo →"
                            </A>
                            <A
                                href="/clinical/physician"
                                attr:class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-5 py-2.5 text-sm font-semibold text-slate-100 transition hover:border-white/35 hover:bg-white/5"
                            >
                                "Try Physician Workspace →"
                            </A>
                            <a
                                href="#business-model"
                                class="inline-flex min-h-[44px] items-center rounded-full border border-amber-400/30 bg-amber-500/10 px-5 py-2.5 text-sm font-semibold text-amber-200 transition hover:border-amber-300/50 hover:bg-amber-500/20"
                            >
                                "Business Model & Unit Economics ↓"
                            </a>
                        </div>
                    </div>

                    // 30-Second Executive Snapshot Card
                    <aside class="w-full shrink-0 rounded-2xl border border-white/10 bg-slate-950/80 p-5 lg:w-72 space-y-4">
                        <div class="flex items-center justify-between gap-2">
                            <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                "30-Second Snapshot"
                            </p>
                            <span class="rounded-full border border-emerald-400/35 bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-emerald-200">
                                "Zero-PHI Live"
                            </span>
                        </div>
                        <dl class="space-y-3 text-xs">
                            <div class="border-b border-white/5 pb-2.5">
                                <dt class="font-semibold text-white">"Single Rust + WASM Core"</dt>
                                <dd class="mt-0.5 text-slate-400">
                                    "Ships Web (SSR + WASM), Android (APK & F-Droid), and Desktop (Tauri) from one workspace."
                                </dd>
                            </div>
                            <div class="border-b border-white/5 pb-2.5">
                                <dt class="font-semibold text-white">"Zero Server PHI Storage"</dt>
                                <dd class="mt-0.5 text-slate-400">
                                    "Live web & demo APK run 100% synthetic charts locally; real user files and keys never touch our servers."
                                </dd>
                            </div>
                            <div class="border-b border-white/5 pb-2.5">
                                <dt class="font-semibold text-white">
                                    {format!("{locale_count} Languages + Semitic RTL")}
                                </dt>
                                <dd class="mt-0.5 text-slate-400">
                                    "Compile-time exhaustive i18n plus Easy Reading / Large Text comfort mode."
                                </dd>
                            </div>
                            <div>
                                <dt class="font-semibold text-white">"Fail-Closed Privacy Gates"</dt>
                                <dd class="mt-0.5 text-slate-400">
                                    "42 CFR Part 2 & § 2.31(b) isolation plus Physician Non-BAA Safe Mode."
                                </dd>
                            </div>
                        </dl>
                    </aside>
                </div>
            </section>

            // 2. Problem / Solution Narrative
            <section id="problem-solution" class="scroll-mt-24 space-y-6">
                <div class="max-w-3xl space-y-2">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-400">
                        "Why Now · Plain-Language Narrative"
                    </p>
                    <h2 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                        "Four structural bottlenecks and how a local-first architecture solves them"
                    </h2>
                    <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                        "Healthcare software usually forces an impossible trade-off: send sensitive records into yet another cloud vault, or leave patients and clinicians stuck with static PDFs. Curie eliminates that trade-off by moving clinical intelligence and portable records to the edge."
                    </p>
                </div>

                <div class="grid gap-5 md:grid-cols-2">
                    {PROBLEM_SOLUTIONS
                        .iter()
                        .map(|item| {
                            view! {
                                <article class="flex flex-col justify-between rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-4">
                                    <div class="space-y-2">
                                        <p class="font-mono text-xs font-semibold uppercase tracking-widest text-rose-300">
                                            {format!("{} · The Bottleneck", item.number)}
                                        </p>
                                        <h3 class="text-base font-semibold text-white">
                                            {item.problem_title}
                                        </h3>
                                        <p class="text-sm leading-relaxed text-slate-400">
                                            {item.problem_detail}
                                        </p>
                                    </div>
                                    <div class="rounded-xl border border-emerald-400/20 bg-emerald-500/[0.06] p-4 space-y-1.5">
                                        <p class="text-[11px] font-semibold uppercase tracking-widest text-emerald-300">
                                            "Curie Solution"
                                        </p>
                                        <p class="text-sm font-semibold text-white">
                                            {item.solution_title}
                                        </p>
                                        <p class="text-xs leading-relaxed text-slate-300">
                                            {item.solution_detail}
                                        </p>
                                    </div>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // 3. Interactive Live Guided Demo Tracks
            <section id="guided-tracks" class="scroll-mt-24 space-y-6">
                <div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
                    <div class="max-w-2xl space-y-2">
                        <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                            "Interactive Product Walkthrough · Zero Sign-Up Required"
                        </p>
                        <h2 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                            "Live Guided Demo Tracks"
                        </h2>
                        <p class="text-sm leading-relaxed text-slate-300">
                            "Every button below launches the real, running zero-PHI WebAssembly product. Follow the 30-second \"what to click\" checklist on any track and check off steps as you explore."
                        </p>
                    </div>

                    // Interactive progress counter
                    <div class="flex items-center gap-3 self-start rounded-2xl border border-white/10 bg-slate-900/70 px-4 py-2.5 sm:self-auto">
                        <div>
                            <p class="text-[10px] font-semibold uppercase tracking-widest text-slate-400">
                                "Demo Progress"
                            </p>
                            <p class="text-sm font-semibold text-white">
                                {move || format!("{} / {} steps checked", completed_count(), total_steps)}
                            </p>
                        </div>
                        <Show when=move || completed_count() != 0>
                            <button
                                type="button"
                                class="rounded-full border border-white/15 px-3 py-1 text-xs font-medium text-slate-300 transition hover:bg-white/5 hover:text-white"
                                on:click=clear_checklist
                            >
                                "Reset"
                            </button>
                        </Show>
                    </div>
                </div>

                // Audience Filter Pills
                <div class="flex flex-wrap gap-2" role="group" aria-label="Filter guided demo tracks">
                    {TrackFilter::ALL
                        .iter()
                        .copied()
                        .map(|filter| {
                            let is_active = move || active_filter.get() == filter;
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=move || is_active().to_string()
                                    class=move || {
                                        if is_active() {
                                            "rounded-full bg-cyan-500 px-4 py-1.5 text-xs font-semibold text-slate-950 transition"
                                        } else {
                                            "rounded-full border border-white/15 bg-slate-950/60 px-4 py-1.5 text-xs font-medium text-slate-200 transition hover:border-white/35 hover:text-white"
                                        }
                                    }
                                    on:click=move |_| active_filter.set(filter)
                                >
                                    {filter.label()}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>

                // Guided Track Cards
                <div class="space-y-4">
                    {GUIDED_DEMO_TRACKS
                        .iter()
                        .map(|track| {
                            let track_id = track.id;
                            let category = track.category;
                            let href = track.href;
                            let cta_label = track.cta_label;
                            let visible = move || active_filter.get().matches(category);
                            view! {
                                <Show when=visible>
                                    <article
                                        data-demo-track=track_id
                                        class="rounded-2xl border border-white/10 bg-slate-900/50 p-6 transition hover:border-cyan-400/35"
                                    >
                                        <div class="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
                                            <div class="space-y-1.5">
                                                <div class="flex flex-wrap items-center gap-2">
                                                    <span class="font-mono text-xs font-semibold text-cyan-300">
                                                        {format!("Track {}", track.step_num)}
                                                    </span>
                                                    <span class="rounded-full border border-white/10 bg-white/5 px-2.5 py-0.5 text-[11px] font-medium text-slate-300">
                                                        {track.audience_badge}
                                                    </span>
                                                    <span class="text-[11px] text-slate-400">
                                                        "~30 sec"
                                                    </span>
                                                </div>
                                                <h3 class="text-xl font-bold text-white">
                                                    {track.title}
                                                </h3>
                                                <p class="max-w-2xl text-sm leading-relaxed text-slate-300">
                                                    {track.summary}
                                                </p>
                                            </div>
                                            <A
                                                href=href
                                                attr:class="inline-flex min-h-[42px] shrink-0 items-center justify-center rounded-full bg-cyan-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400"
                                            >
                                                {cta_label}
                                            </A>
                                        </div>

                                        <div class="mt-5 rounded-xl border border-white/10 bg-slate-950/70 p-4 space-y-2.5">
                                            <p class="text-[11px] font-semibold uppercase tracking-widest text-slate-400">
                                                "30-Second What to Click Checklist"
                                            </p>
                                            <ol class="space-y-2">
                                                {track
                                                    .checklist
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(step_idx, step_text)| {
                                                        let checked = move || {
                                                            checked_steps.get().contains(&(track_id, step_idx))
                                                        };
                                                        view! {
                                                            <li>
                                                                <label class="flex cursor-pointer items-start gap-3 text-sm text-slate-200">
                                                                    <input
                                                                        type="checkbox"
                                                                        class="mt-1 h-4 w-4 shrink-0 rounded border-white/25 bg-slate-900 accent-emerald-400"
                                                                        prop:checked=checked
                                                                        on:change=move |_| toggle_step(track_id, step_idx)
                                                                    />
                                                                    <span class=move || {
                                                                        if checked() {
                                                                            "leading-relaxed text-slate-400 line-through"
                                                                        } else {
                                                                            "leading-relaxed text-slate-200"
                                                                        }
                                                                    }>
                                                                        {format!("{}. {}", step_idx + 1, step_text)}
                                                                    </span>
                                                                </label>
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ol>
                                        </div>
                                    </article>
                                </Show>
                            }
                        })
                        .collect_view()}
                </div>
            </section>

            // 4. Visual Platform & Architecture Moat
            <section id="architecture-moat" class="scroll-mt-24 space-y-6">
                <div class="max-w-3xl space-y-2">
                    <p class="text-xs font-semibold uppercase tracking-widest text-cyan-400">
                        "Platform & Architecture Moat"
                    </p>
                    <h2 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                        "One pure-Rust + WebAssembly codebase across Web, Android, and Desktop"
                    </h2>
                    <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                        "Instead of maintaining three diverging apps and a centralized PHI database, Curie compiles the same typed clinical engine, citation verifier, and privacy boundaries into every target."
                    </p>
                </div>

                // Visual 3-Layer Stack Diagram
                <div class="rounded-3xl border border-white/10 bg-slate-900/40 p-6 sm:p-8 space-y-5">
                    // Layer 1: Shipping Surfaces
                    <div class="space-y-3">
                        <p class="text-[11px] font-semibold uppercase tracking-widest text-cyan-300">
                            "Layer 1 · Multi-Platform Distribution Surfaces"
                        </p>
                        <div class="grid gap-4 md:grid-cols-3">
                            <div class="rounded-2xl border border-cyan-400/25 bg-slate-950/80 p-4 space-y-2">
                                <p class="text-sm font-semibold text-white">"Web (SSR + WASM)"</p>
                                <p class="text-xs leading-relaxed text-slate-300">
                                    "Axum server-side rendering for instant first paint, hydrated by Leptos WebAssembly. Chart search, CGM parsing, and passport exports run strictly in the browser with zero server PHI storage."
                                </p>
                            </div>
                            <div class="rounded-2xl border border-emerald-400/25 bg-slate-950/80 p-4 space-y-2">
                                <p class="text-sm font-semibold text-white">
                                    {format!("Android (APK & F-Droid · v{ANDROID_APP_VERSION})")}
                                </p>
                                <p class="text-xs leading-relaxed text-slate-300">
                                    {format!(
                                        "Signed universal release ({ANDROID_APP_PACKAGE}) live via F-Droid repo & direct APK. Opt-in personal build architecture integrates Google Health Connect, Android Keystore Encrypted Vault (allowBackup=false), and on-device Gemini Nano via Android AICore."
                                    )}
                                </p>
                            </div>
                            <div class="rounded-2xl border border-violet-400/25 bg-slate-950/80 p-4 space-y-2">
                                <p class="text-sm font-semibold text-white">"Desktop (Tauri v2)"</p>
                                <p class="text-xs leading-relaxed text-slate-300">
                                    "Lightweight native desktop wrapper compiling the identical Rust UI crate for offline clinician and patient workstations, with loopback Ollama and LM Studio support."
                                </p>
                            </div>
                        </div>
                    </div>

                    // Visual connector
                    <div class="flex items-center justify-center" aria-hidden="true">
                        <div class="flex items-center gap-3 text-xs font-mono text-slate-500">
                            <span class="h-px w-12 bg-white/15"></span>
                            <span>"Compiled Once · Shared Typed Core"</span>
                            <span class="h-px w-12 bg-white/15"></span>
                        </div>
                    </div>

                    // Layer 2: Interoperability & Tamper-Verified Portability
                    <div class="grid gap-4 md:grid-cols-2">
                        <div class="rounded-2xl border border-white/10 bg-slate-950/80 p-5 space-y-3">
                            <p class="text-[11px] font-semibold uppercase tracking-widest text-emerald-300">
                                "Layer 2 · Tamper-Verified Passports & Open Standards"
                            </p>
                            <h3 class="text-base font-semibold text-white">
                                "Portable schemas built for real clinical interoperability"
                            </h3>
                            <ul class="space-y-2 text-xs leading-relaxed text-slate-300">
                                <li>
                                    <code class="rounded bg-white/5 px-1.5 py-0.5 font-mono text-emerald-200">
                                        {HEALTH_PASSPORT_SCHEMA}
                                    </code>
                                    ": Patient-owned JSON with SHA-256 integrity hash, 1-page printable HTML brief, and quick-paste Markdown."
                                </li>
                                <li>
                                    <code class="rounded bg-white/5 px-1.5 py-0.5 font-mono text-cyan-200">
                                        {PANEL_PASSPORT_SCHEMA}
                                    </code>
                                    ": Clinician shift sign-out & multi-patient panel handoff bundle with draft review statuses."
                                </li>
                                <li>
                                    <strong class="text-white">"Standards-native: "</strong>
                                    "HL7 FHIR R4 IPS Bundle export & ingestion, C-CDA XML, HL7v2 messages, SMART on FHIR (PKCE) portal discovery, SMART Health Links, and Release of Information (ROI) workflows."
                                </li>
                            </ul>
                        </div>

                        <div class="rounded-2xl border border-white/10 bg-slate-950/80 p-5 space-y-3">
                            <p class="text-[11px] font-semibold uppercase tracking-widest text-amber-300">
                                "Layer 3 · Fail-Closed Privacy & Regulatory Boundaries"
                            </p>
                            <h3 class="text-base font-semibold text-white">
                                "Compliance enforced in code, not policy PDFs"
                            </h3>
                            <ul class="space-y-2 text-xs leading-relaxed text-slate-300">
                                <li>
                                    <strong class="text-white">"42 CFR Part 2 & § 2.31(b) Isolation: "</strong>
                                    "Substance Use Disorder records and separately maintained § 2.31(b) SUD counseling notes are excluded by default from exports and AI prompts, paired with statutory § 2.32 redisclosure notices."
                                </li>
                                <li>
                                    <strong class="text-white">"Physician Non-BAA Safe Mode + Executed HIPAA BAA Toggle: "</strong>
                                    "Offline Rust search and local Ollama / LM Studio always work without cloud PHI. Real imported panel data blocks third-party cloud LLMs unless an Executed HIPAA BAA is attested for an enterprise BAA-eligible provider; consumer non-BAA subscriptions stay blocked for real PHI."
                                </li>
                                <li>
                                    <strong class="text-white">"Per-Patient Citation Sandbox: "</strong>
                                    "Deterministic whole-word search and tool execution return exact record IDs and verbatim excerpts scoped strictly to the active patient."
                                </li>
                            </ul>
                        </div>
                    </div>
                </div>
            </section>

            // 5. Dual-Audience Showcase
            <section id="dual-audience" class="scroll-mt-24 space-y-6">
                <div class="max-w-3xl space-y-2">
                    <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                        "Dual-Audience Product Fit"
                    </p>
                    <h2 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                        "Built to delight everyday people AND practicing physicians"
                    </h2>
                    <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                        "Consumer health apps often frustrate clinicians with unstructured notes; EHR tools alienate patients with dense jargon. Curie adapts the presentation layer to each reader while preserving one verified source of truth."
                    </p>
                </div>

                <div class="grid gap-6 md:grid-cols-2">
                    // Everyday People Card
                    <article class="rounded-2xl border border-emerald-400/30 bg-emerald-500/[0.04] p-6 space-y-4">
                        <div class="flex items-center justify-between gap-3">
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                    "Curie Mobile · Consumer & Patient"
                                </p>
                                <h3 class="mt-1 text-xl font-bold text-white">
                                    "For Everyday People & Caregivers"
                                </h3>
                            </div>
                        </div>
                        <ul class="space-y-2.5 text-sm leading-relaxed text-slate-200">
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"></span>
                                <span>
                                    <strong class="text-white">"Plain language & Easy Reading mode: "</strong>
                                    "Simple & Large Text comfort bar with calm spacing and jargon-free summaries."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"></span>
                                <span>
                                    <strong class="text-white">
                                        {format!("{locale_count} Locales + Native Semitic RTL: ")}
                                    </strong>
                                    "English, Español, Français, Português, Deutsch, 简体中文, 日本語, 한국어, and العربية."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"></span>
                                <span>
                                    <strong class="text-white">"Tailored 1-page visit handouts: "</strong>
                                    "Put \"things I'm tired of repeating\" at the top, customized for PCP, Endocrinology, Psychiatry, Therapy, ER, or Caregiver."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"></span>
                                <span>
                                    <strong class="text-white">"Strict personal boundaries: "</strong>
                                    "Private device-only notes never export, and Diabetes & Mental Health panels stay independent unless opted in."
                                </span>
                            </li>
                        </ul>
                        <div class="pt-2">
                            <A
                                href="/clinical/patient"
                                attr:class="inline-flex items-center rounded-full bg-emerald-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                            >
                                "Experience Patient Mode →"
                            </A>
                        </div>
                    </article>

                    // Practicing Physicians Card
                    <article class="rounded-2xl border border-cyan-400/30 bg-cyan-500/[0.04] p-6 space-y-4">
                        <div class="flex items-center justify-between gap-3">
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                                    "Curie Clinic · Clinician Workspace"
                                </p>
                                <h3 class="mt-1 text-xl font-bold text-white">
                                    "For Practicing Physicians & Care Teams"
                                </h3>
                            </div>
                        </div>
                        <ul class="space-y-2.5 text-sm leading-relaxed text-slate-200">
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"></span>
                                <span>
                                    <strong class="text-white">"High-signal panel triage: "</strong>
                                    "Filter by urgency and pending portal drafts with customizable layout density and quick section jumps."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"></span>
                                <span>
                                    <strong class="text-white">"Cited clinical charts: "</strong>
                                    "Every answer links directly to exact record IDs and verbatim excerpts with zero cross-patient leakage."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"></span>
                                <span>
                                    <strong class="text-white">"Non-BAA Safe Mode + BAA panel harness: "</strong>
                                    "Run offline Rust or local Ollama / LM Studio immediately, or attest an Executed HIPAA BAA for enterprise cloud providers."
                                </span>
                            </li>
                            <li class="flex gap-2.5">
                                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"></span>
                                <span>
                                    <strong class="text-white">"Reviewable reply drafts & shift sign-out: "</strong>
                                    "Approve or hold drafts per patient and export a 1-page Shift Sign-Out Brief or dabney.panel_passport.v1."
                                </span>
                            </li>
                        </ul>
                        <div class="pt-2">
                            <A
                                href="/clinical/physician"
                                attr:class="inline-flex items-center rounded-full bg-cyan-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400"
                            >
                                "Experience Physician Mode →"
                            </A>
                        </div>
                    </article>
                </div>
            </section>

            // 6. Business Model & Capital Efficiency (Planned Subscription Layer)
            <section id="business-model" class="scroll-mt-24 space-y-6">
                <div class="max-w-3xl space-y-2">
                    <div class="flex flex-wrap items-center gap-2.5">
                        <p class="text-xs font-semibold uppercase tracking-widest text-amber-300">
                            "Business Model & Capital Efficiency"
                        </p>
                        <span class="rounded-full border border-amber-400/30 bg-amber-500/10 px-2.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-amber-200">
                            "Planned Paid Subscription Layer"
                        </span>
                    </div>
                    <h2 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                        "~$1,000–$2,000/mo fixed cloud floor, monetizing 1-click BAA chat & zero-knowledge backup"
                    </h2>
                    <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                        "Traditional health-tech platforms burn $15k–$40k/mo on managed PHI data lakes, separate mobile/web teams, and enterprise AI minimums. "
                        "Because Curie runs clinical parsing, CGM analytics, and screening tools on the user's device, our commercialization layer charges a clean subscription fee for two high-margin conveniences: zero-setup BAA-covered AI chat and automated end-to-end encrypted Passport & Panel backups."
                    </p>
                </div>

                // Three architectural economics pillars
                <div class="grid gap-5 lg:grid-cols-3">
                    <article class="rounded-2xl border border-cyan-400/25 bg-slate-950/80 p-5 space-y-3">
                        <p class="text-[11px] font-semibold uppercase tracking-widest text-cyan-300">
                            "01 · Pooled BAA LLM Gateway"
                        </p>
                        <h3 class="text-base font-semibold text-white">
                            "One $499/mo Concentrate AI HIPAA org amortized across subscribers"
                        </h3>
                        <p class="text-xs leading-relaxed text-slate-300">
                            "Rather than asking solo clinicians or patients to sign individual $500/mo+ vendor contracts and juggle API keys, Curie pairs a thin, stateless, zero-persistence Rust relay (on a BAA-covered cloud host) with "
                            <a
                                href="https://concentrate.ai/hipaa-llm-api"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="text-cyan-300 underline decoration-cyan-400/40 underline-offset-4 hover:text-cyan-200"
                            >
                                "Concentrate AI's HIPAA LLM API"
                            </a>
                            ": one flat $499/mo BAA spanning frontier models (OpenAI, Anthropic, Google Vertex, Azure) with Zero Data Retention (ZDR) locked on, prompt/response logging off, and zero token markup."
                        </p>
                    </article>

                    <article class="rounded-2xl border border-emerald-400/25 bg-slate-950/80 p-5 space-y-3">
                        <p class="text-[11px] font-semibold uppercase tracking-widest text-emerald-300">
                            "02 · Zero-Knowledge Encrypted Backup"
                        </p>
                        <h3 class="text-base font-semibold text-white">
                            "Automated Passport & Panel sync for pennies per user"
                        </h3>
                        <p class="text-xs leading-relaxed text-slate-300">
                            "Paid accounts eliminate the #1 risk of local-only health apps (losing a phone or clearing browser storage) by syncing versioned "
                            <code class="rounded bg-white/5 px-1 py-0.5 font-mono text-emerald-200">
                                {HEALTH_PASSPORT_SCHEMA}
                            </code>
                            " and "
                            <code class="rounded bg-white/5 px-1 py-0.5 font-mono text-cyan-200">
                                {PANEL_PASSPORT_SCHEMA}
                            </code>
                            " snapshots across Web, Android, and Desktop. Client-side AEAD encryption runs before upload, so commodity object storage holds only opaque ciphertext + SHA-256 hashes, preserving Curie's \"we cannot read your chart\" promise."
                        </p>
                    </article>

                    <article class="rounded-2xl border border-amber-400/25 bg-slate-950/80 p-5 space-y-3">
                        <p class="text-[11px] font-semibold uppercase tracking-widest text-amber-300">
                            "03 · Ultra-Lean Fixed Overhead"
                        </p>
                        <h3 class="text-base font-semibold text-white">
                            "$1,000–$2,000/mo infra ceiling + single-codebase R&D"
                        </h3>
                        <p class="text-xs leading-relaxed text-slate-300">
                            "All-in fixed platform costs sit around ~$1,000/mo ($2,000/mo tops): $499/mo Concentrate HIPAA org, ~$100–$350/mo BAA'd stateless relay & encrypted object storage, ~$100–$350/mo auth/billing/non-PHI monitoring, and ~$300–$800/mo cyber/E&O & legal buffer, plus engineering labor multiplied by shipping Web, Android, and Desktop from one Rust workspace."
                        </p>
                    </article>
                </div>

                // Subscription Tiers & Break-Even Strip
                <div class="rounded-3xl border border-white/10 bg-slate-900/40 p-6 sm:p-7 space-y-5">
                    <div class="flex flex-col gap-1 sm:flex-row sm:items-baseline sm:justify-between">
                        <h3 class="text-base font-semibold text-white">
                            "Illustrative Packaging & Infrastructure Break-Even"
                        </h3>
                        <p class="text-xs text-slate-400">
                            "Variable LLM tokens billed at provider list rates (zero gateway markup), bounded by monthly fair-use allowances"
                        </p>
                    </div>

                    <div class="grid gap-4 md:grid-cols-3">
                        <div class="rounded-2xl border border-white/10 bg-slate-950/75 p-4 space-y-2">
                            <div class="flex items-baseline justify-between gap-2">
                                <p class="text-sm font-semibold text-white">"Local-Only Core"</p>
                                <span class="font-mono text-xs font-semibold text-slate-300">"$0 · Shipped"</span>
                            </div>
                            <p class="text-xs leading-relaxed text-slate-400">
                                "Offline Rust harness, full Diabetes & Mental Health panels, manual Health & Panel Passport exports, and BYOK / local Ollama."
                            </p>
                        </div>

                        <div class="rounded-2xl border border-emerald-400/25 bg-emerald-500/[0.04] p-4 space-y-2">
                            <div class="flex items-baseline justify-between gap-2">
                                <p class="text-sm font-semibold text-white">"Patient Plus"</p>
                                <span class="font-mono text-xs font-semibold text-emerald-300">"~$9–$19/mo"</span>
                            </div>
                            <p class="text-xs leading-relaxed text-slate-300">
                                "1-click ZDR private AI chat (no API keys or setup) plus automated end-to-end encrypted Health Passport, CGM & mental health backup across Web & Android."
                            </p>
                        </div>

                        <div class="rounded-2xl border border-cyan-400/25 bg-cyan-500/[0.04] p-4 space-y-2">
                            <div class="flex items-baseline justify-between gap-2">
                                <p class="text-sm font-semibold text-white">"Physician / Small Clinic"</p>
                                <span class="font-mono text-xs font-semibold text-cyan-300">"~$49–$99/mo seat"</span>
                            </div>
                            <p class="text-xs leading-relaxed text-slate-300">
                                "Executed Curie BAA (backed by Concentrate's BAA chain), 1-click multi-model BAA agentic harness, and automated encrypted Panel Passport & shift sign-out backups."
                            </p>
                        </div>
                    </div>

                    <div class="rounded-2xl border border-white/10 bg-slate-950/70 p-4 text-xs leading-relaxed text-slate-300 space-y-1.5">
                        <p>
                            <strong class="text-white">"Capital-efficient break-even: "</strong>
                            "With "
                            <strong class="text-emerald-200">"Direct GCP Vertex AI ($0/mo BAA)"</strong>
                            " and Gemini 3 Flash / Pro, fixed infrastructure drops to ~$520–$1,020/mo ("
                            <strong class="text-cyan-200">"8–15 physician seats"</strong>
                            " to break even). Adding Concentrate AI ($499/mo) for instant multi-model ZDR keeps fixed infra at ~$1,019–$1,519/mo ("
                            <strong class="text-cyan-200">"14–21 physician seats"</strong>
                            "), funding ongoing engineering labor and future enterprise certifications (such as SOC 2 Type II) directly from early revenue."
                        </p>
                        <p class="text-[11px] text-slate-400">
                            "Compliance guardrails on planned paid tiers: Direct GCP Vertex AI requires an accepted GCP HIPAA BAA plus a Google Cloud Master Agreement (invoiced billing) if formal abuse-monitoring ZDR exemption is required; Concentrate AI requires written confirmation of multi-tenant subcontractor BAA flow-down prior to onboarding covered-entity clinics; and fail-closed 42 CFR Part 2 client-side isolation stays ON by default (a HIPAA BAA never waives Part 2 consent)."
                        </p>
                    </div>

                    // Live Interactive GCP + Gemini Cost Model (powered by clinical_workspace::economics)
                    <div class="rounded-2xl border border-cyan-400/20 bg-slate-950/90 p-5 space-y-5">
                        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                            <div>
                                <p class="text-[11px] font-semibold uppercase tracking-widest text-cyan-300">
                                    "Interactive Unit-Economics Simulator · GCP + Gemini"
                                </p>
                                <p class="text-xs text-slate-400">
                                    {format!(
                                        "Backed by typed Rust model (clinical_workspace::economics) · Published list-rate snapshot {PRICING_SNAPSHOT_DATE}"
                                    )}
                                </p>
                            </div>
                            <div class="flex flex-wrap gap-1.5">
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        econ_patients.set(30);
                                        econ_physicians.set(15);
                                        econ_labor_usd.set(0);
                                    }
                                    class="rounded-full border border-white/15 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-slate-200 transition hover:bg-white/10"
                                >
                                    "Early Pilot (30p / 15d)"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        econ_patients.set(100);
                                        econ_physicians.set(25);
                                        econ_labor_usd.set(0);
                                    }
                                    class="rounded-full border border-white/15 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-slate-200 transition hover:bg-white/10"
                                >
                                    "Lean Scale (100p / 25d)"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        econ_patients.set(600);
                                        econ_physicians.set(150);
                                        econ_labor_usd.set(15_000);
                                    }
                                    class="rounded-full border border-white/15 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-slate-200 transition hover:bg-white/10"
                                >
                                    "Team Funded (+$15k labor)"
                                </button>
                            </div>
                        </div>

                        // Topology & Model Controls
                        <div class="grid gap-4 lg:grid-cols-2">
                            <div class="space-y-2">
                                <p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                                    "BAA LLM Topology"
                                </p>
                                <div class="flex flex-wrap gap-2">
                                    {BaaGatewayTopology::ALL
                                        .iter()
                                        .copied()
                                        .map(|topo| {
                                            view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| econ_topology.set(topo)
                                                    class=move || {
                                                        if econ_topology.get() == topo {
                                                            "rounded-full bg-cyan-400 px-3 py-1.5 text-xs font-semibold text-slate-950 transition"
                                                        } else {
                                                            "rounded-full border border-white/15 bg-white/[0.03] px-3 py-1.5 text-xs font-medium text-slate-300 transition hover:bg-white/10"
                                                        }
                                                    }
                                                >
                                                    {topo.label()}
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            </div>

                            <div class="space-y-2">
                                <p class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Physician Gemini Model Tier (Patients: Gemini 3 Flash)"
                                </p>
                                <div class="flex flex-wrap gap-1.5">
                                    {[
                                        GeminiRoutingProfile::Gemini31FlashLite,
                                        GeminiRoutingProfile::Gemini3Flash,
                                        GeminiRoutingProfile::RecommendedBlended80Flash20Pro,
                                        GeminiRoutingProfile::Gemini31Pro,
                                    ]
                                        .into_iter()
                                        .map(|model| {
                                            let p = model.pricing();
                                            view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| econ_physician_model.set(model)
                                                    class=move || {
                                                        if econ_physician_model.get() == model {
                                                            "rounded-full bg-emerald-400 px-3 py-1.5 text-xs font-semibold text-slate-950 transition"
                                                        } else {
                                                            "rounded-full border border-white/15 bg-white/[0.03] px-3 py-1.5 text-xs font-medium text-slate-300 transition hover:bg-white/10"
                                                        }
                                                    }
                                                >
                                                    {p.label}
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            </div>
                        </div>

                        // Sliders & Infrastructure Flags
                        <div class="grid gap-4 sm:grid-cols-3">
                            <label class="space-y-1.5 text-xs text-slate-300">
                                <div class="flex justify-between">
                                    <span>"Patient Plus ($15/mo)"</span>
                                    <span class="font-mono font-semibold text-emerald-300">
                                        {move || format!("{} users", econ_patients.get())}
                                    </span>
                                </div>
                                <input
                                    type="range"
                                    min="0"
                                    max="2000"
                                    step="10"
                                    prop:value=move || econ_patients.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            econ_patients.set(v);
                                        }
                                    }
                                    class="w-full accent-emerald-400"
                                />
                            </label>

                            <label class="space-y-1.5 text-xs text-slate-300">
                                <div class="flex justify-between">
                                    <span>"Physician Pro ($79/mo)"</span>
                                    <span class="font-mono font-semibold text-cyan-300">
                                        {move || format!("{} seats", econ_physicians.get())}
                                    </span>
                                </div>
                                <input
                                    type="range"
                                    min="0"
                                    max="500"
                                    step="5"
                                    prop:value=move || econ_physicians.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            econ_physicians.set(v);
                                        }
                                    }
                                    class="w-full accent-cyan-400"
                                />
                            </label>

                            <label class="space-y-1.5 text-xs text-slate-300">
                                <div class="flex justify-between">
                                    <span>"Monthly Dev Labor"</span>
                                    <span class="font-mono font-semibold text-amber-300">
                                        {move || format!("${}/mo", econ_labor_usd.get())}
                                    </span>
                                </div>
                                <input
                                    type="range"
                                    min="0"
                                    max="30000"
                                    step="1000"
                                    prop:value=move || econ_labor_usd.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            econ_labor_usd.set(v);
                                        }
                                    }
                                    class="w-full accent-amber-400"
                                />
                            </label>
                        </div>

                        <div class="flex flex-wrap gap-4 text-xs text-slate-300">
                            <label class="inline-flex cursor-pointer items-center gap-2">
                                <input
                                    type="checkbox"
                                    prop:checked=move || econ_high_headroom.get()
                                    on:change=move |ev| econ_high_headroom.set(event_target_checked(&ev))
                                    class="h-3.5 w-3.5 rounded border-white/25 bg-slate-900 text-cyan-400"
                                />
                                <span>"High-headroom GCP infra ($1,020/mo vs. $520/mo lean)"</span>
                            </label>
                            <label class="inline-flex cursor-pointer items-center gap-2">
                                <input
                                    type="checkbox"
                                    prop:checked=move || econ_regional_pin.get()
                                    on:change=move |ev| econ_regional_pin.set(event_target_checked(&ev))
                                    class="h-3.5 w-3.5 rounded border-white/25 bg-slate-900 text-cyan-400"
                                />
                                <span>"Pin US regional Vertex endpoint (+10% token rate)"</span>
                            </label>
                        </div>

                        // Live Computed Output Cards
                        <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                            <div class="rounded-xl border border-white/10 bg-slate-900/70 p-3.5 space-y-1">
                                <p class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Gross Monthly Revenue"
                                </p>
                                <p class="font-mono text-lg font-bold text-white">
                                    {move || format!("${:.0}", econ_report.get().gross_mrr_usd)}
                                </p>
                                <p class="text-[11px] text-emerald-300">
                                    {move || format!("{:.1}% gross margin", econ_report.get().gross_margin_pct)}
                                </p>
                            </div>

                            <div class="rounded-xl border border-white/10 bg-slate-900/70 p-3.5 space-y-1">
                                <p class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Fixed Infra + BAA Floor"
                                </p>
                                <p class="font-mono text-lg font-bold text-cyan-200">
                                    {move || format!("${:.0}/mo", econ_report.get().total_fixed_infra_usd)}
                                </p>
                                <p class="text-[11px] text-slate-400">
                                    {move || {
                                        let r = econ_report.get();
                                        format!(
                                            "BAA ${:.0} + GCP/ops ${:.0}",
                                            r.baa_gateway_fixed_usd,
                                            r.gcp_infra_and_compliance_fixed_usd
                                        )
                                    }}
                                </p>
                            </div>

                            <div class="rounded-xl border border-white/10 bg-slate-900/70 p-3.5 space-y-1">
                                <p class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Variable COGS (AI + Backup + Stripe)"
                                </p>
                                <p class="font-mono text-lg font-bold text-amber-200">
                                    {move || format!("${:.2}/mo", econ_report.get().total_variable_cost_usd)}
                                </p>
                                <p class="text-[11px] text-slate-400">
                                    {move || {
                                        let r = econ_report.get();
                                        format!(
                                            "Gemini ${:.2} · GCS ${:.2} · Stripe ${:.2}",
                                            r.total_llm_token_cost_usd,
                                            r.total_backup_storage_cost_usd,
                                            r.total_stripe_fees_usd
                                        )
                                    }}
                                </p>
                            </div>

                            <div class="rounded-xl border border-white/10 bg-slate-900/70 p-3.5 space-y-1">
                                <p class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Net Operating Profit & Break-Even"
                                </p>
                                <p class=move || {
                                    if econ_report.get().net_operating_profit_usd >= 0.0 {
                                        "font-mono text-lg font-bold text-emerald-300"
                                    } else {
                                        "font-mono text-lg font-bold text-rose-300"
                                    }
                                }>
                                    {move || {
                                        let net = econ_report.get().net_operating_profit_usd;
                                        if net >= 0.0 {
                                            format!("+${net:.0}/mo")
                                        } else {
                                            format!("-${:.0}/mo", net.abs())
                                        }
                                    }}
                                </p>
                                <p class="text-[11px] text-slate-400">
                                    {move || {
                                        let r = econ_report.get();
                                        format!(
                                            "Infra BE: {} docs or {} pts",
                                            r.infra_breakeven_physician_seats,
                                            r.infra_breakeven_patient_subs
                                        )
                                    }}
                                </p>
                            </div>
                        </div>

                        // Per-Seat Unit Economics Summary Line
                        <div class="flex flex-wrap gap-x-6 gap-y-1 border-t border-white/10 pt-3 text-[11px] text-slate-400">
                            <span>
                                {move || {
                                    let u = econ_report.get().patient_unit;
                                    format!(
                                        "Per Patient Plus ($15): Gemini ${:.2} + GCS ${:.4} + Stripe ${:.2} -> ${:.2} net ({:.1}%)",
                                        u.llm_token_cost_usd,
                                        u.backup_storage_cost_usd,
                                        u.stripe_fee_usd,
                                        u.net_contribution_usd,
                                        u.gross_margin_pct
                                    )
                                }}
                            </span>
                            <span>
                                {move || {
                                    let u = econ_report.get().physician_unit;
                                    format!(
                                        "Per Physician Pro ($79): Gemini ${:.2} + GCS ${:.4} + Stripe ${:.2} -> ${:.2} net ({:.1}%)",
                                        u.llm_token_cost_usd,
                                        u.backup_storage_cost_usd,
                                        u.stripe_fee_usd,
                                        u.net_contribution_usd,
                                        u.gross_margin_pct
                                    )
                                }}
                            </span>
                        </div>

                        // Cited Vendor Cost Charts & Assumptions
                        <details class="rounded-xl border border-white/10 bg-slate-900/50 p-3.5 text-xs">
                            <summary class="cursor-pointer font-semibold text-cyan-200 hover:text-cyan-100">
                                {format!(
                                    "View All {} Cited Cost Charts & Usage Assumptions ({PRICING_SNAPSHOT_DATE})",
                                    COST_CITATIONS.len()
                                )}
                            </summary>
                            <div class="mt-3 space-y-3">
                                <p class="text-[11px] leading-relaxed text-slate-400">
                                    {format!(
                                        "Usage model defaults: Patient Plus = {} AI turns/mo ({} in / {} out tokens, {:.0}% context-cache hit, {:.0} MiB encrypted Passport versions); Physician Pro = {} AI turns/mo ({} in / {} out tokens, {:.0}% context-cache hit, {:.0} MiB encrypted Panel Passport versions). All figures are transparent planning estimates.",
                                        DEFAULT_PATIENT_PROFILE.ai_turns_per_month,
                                        DEFAULT_PATIENT_PROFILE.avg_input_tokens_per_turn,
                                        DEFAULT_PATIENT_PROFILE.avg_output_tokens_per_turn,
                                        DEFAULT_PATIENT_PROFILE.context_cache_hit_ratio * 100.0,
                                        DEFAULT_PATIENT_PROFILE.encrypted_backup_mib,
                                        DEFAULT_PHYSICIAN_PROFILE.ai_turns_per_month,
                                        DEFAULT_PHYSICIAN_PROFILE.avg_input_tokens_per_turn,
                                        DEFAULT_PHYSICIAN_PROFILE.avg_output_tokens_per_turn,
                                        DEFAULT_PHYSICIAN_PROFILE.context_cache_hit_ratio * 100.0,
                                        DEFAULT_PHYSICIAN_PROFILE.encrypted_backup_mib,
                                    )}
                                </p>
                                <ul class="grid gap-2.5 md:grid-cols-2">
                                    {COST_CITATIONS
                                        .iter()
                                        .map(|citation| {
                                            view! {
                                                <li class="rounded-lg border border-white/10 bg-slate-950/70 p-3 space-y-1">
                                                    <div class="flex items-baseline justify-between gap-2">
                                                        <span class="font-semibold text-white">
                                                            {citation.vendor}
                                                        </span>
                                                        <a
                                                            href=citation.url
                                                            target="_blank"
                                                            rel="noopener noreferrer"
                                                            class="text-[11px] text-cyan-300 underline decoration-cyan-400/40 underline-offset-2 hover:text-cyan-200"
                                                        >
                                                            "Official Chart ↗"
                                                        </a>
                                                    </div>
                                                    <p class="text-[11px] font-medium text-slate-200">
                                                        {citation.title}
                                                    </p>
                                                    <p class="text-[11px] leading-relaxed text-slate-400">
                                                        {citation.summary}
                                                    </p>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </div>
                        </details>
                    </div>
                </div>
            </section>

            // 7. Honest Scope, Engineering Transparency & Partner CTA
            <section
                id="transparency"
                class="rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/90 to-slate-950 p-6 sm:p-8 space-y-6"
            >
                <div class="grid gap-6 lg:grid-cols-[1.3fr_1fr] lg:items-center">
                    <div class="space-y-3">
                        <p class="text-xs font-semibold uppercase tracking-widest text-amber-300">
                            "Honest Scope & Verification"
                        </p>
                        <h2 class="text-xl font-bold text-white sm:text-2xl">
                            "Built in the open, grounded strictly in working software"
                        </h2>
                        <p class="text-sm leading-relaxed text-slate-300">
                            "Everything linked from this page is live, inspectable Rust and WebAssembly software running directly in your browser or on Android. "
                            "All built-in charts use 100% fictional synthetic patient profiles with zero real PHI. "
                            "Curie is an independent clean-room engineering demonstration. It is not FDA-cleared medical software, is not a substitute for clinical judgment or emergency care, and does not claim production hospital deployments, active patient counts, or revenue."
                        </p>
                        <div class="flex flex-wrap gap-4 pt-1 text-xs font-medium">
                            <A
                                href="/ownership"
                                attr:class="text-cyan-300 underline decoration-cyan-400/40 underline-offset-4 hover:text-cyan-200"
                            >
                                "Read Code Ownership & Clean-Room Report →"
                            </A>
                            <A
                                href="/privacy"
                                attr:class="text-cyan-300 underline decoration-cyan-400/40 underline-offset-4 hover:text-cyan-200"
                            >
                                "Zero-PHI Privacy Policy →"
                            </A>
                            <A
                                href="/clinical"
                                attr:class="text-cyan-300 underline decoration-cyan-400/40 underline-offset-4 hover:text-cyan-200"
                            >
                                {move || format!("{} →", crate::i18n::t(crate::i18n::use_locale().get(), Msg::ToolClinicalSuite))}
                            </A>
                        </div>
                    </div>

                    <div class="rounded-2xl border border-cyan-400/25 bg-slate-950/80 p-5 space-y-3">
                        <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                            "Partner & Investor Walkthroughs"
                        </p>
                        <p class="text-sm leading-relaxed text-slate-300">
                            "Interested in piloting local-first patient passports, BAA-safe clinical workspaces, or on-device Android health integrations? Reach out directly for a live architecture walkthrough."
                        </p>
                        <div class="flex flex-wrap gap-2.5 pt-1">
                            <a
                                href=mailto
                                class="inline-flex min-h-[40px] items-center rounded-full bg-cyan-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400"
                            >
                                {format!("Contact {EMAIL}")}
                            </a>
                            <A
                                href="/android"
                                attr:class="inline-flex min-h-[40px] items-center rounded-full border border-white/15 px-4 py-2 text-xs font-semibold text-slate-200 transition hover:bg-white/5"
                            >
                                "Install Android Demo"
                            </A>
                        </div>
                    </div>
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

    fn render_at(path: &str) -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            crate::consent::provide_consent_context();
            provide_context(RequestUrl::new(path));
            view! {
                <Router>
                    <InvestorDemoPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        html.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    #[test]
    fn investor_demo_page_renders_all_guided_tracks_and_moat_details() {
        let html = render_at("/demo");

        // All 5 live guided demo routes must be directly launchable.
        for expected_route in [
            r#"href="/clinical/patient""#,
            r#"href="/clinical/diabetes""#,
            r#"href="/mental-health""#,
            r#"href="/clinical/physician""#,
            r#"href="/android""#,
        ] {
            assert!(
                html.contains(expected_route),
                "investor demo missing guided track link: {expected_route}"
            );
        }

        // Core platform & regulatory moat facts grounded in the codebase.
        for expected_fact in [
            "dabney.health_passport.v1",
            "dabney.panel_passport.v1",
            "FHIR R4 IPS",
            "C-CDA",
            "HL7v2",
            "SMART on FHIR",
            "42 CFR Part 2",
            "§ 2.31(b)",
            "Non-BAA Safe Mode",
            "Executed HIPAA BAA",
            "Health Connect",
            "Android Keystore Encrypted Vault",
            "Gemini Nano",
            "Easy Reading",
            "9 Languages + Semitic RTL",
            "https://concentrate.ai/hipaa-llm-api",
            "https://cloud.google.com/vertex-ai/generative-ai/pricing",
            "https://cloud.google.com/security/compliance/hipaa-compliance",
            "https://cloud.google.com/run/pricing",
            "https://cloud.google.com/storage/pricing",
            "Interactive Unit-Economics Simulator",
            "$499/mo",
            "$1,000–$2,000/mo",
            "Zero-Knowledge Encrypted Backup",
            "Planned Paid Subscription Layer",
            "not FDA-cleared medical software",
        ] {
            assert!(
                html.contains(expected_fact),
                "investor demo missing architecture/compliance detail: {expected_fact}"
            );
        }

        // Zero legacy branding anywhere in the investor demo page.
        let lower = html.to_ascii_lowercase();
        for forbidden in [
            ["co", "da"].concat(),
            ["du", "et"].concat(),
            ["cho", "rds"].concat(),
        ] {
            assert!(
                !lower.contains(&forbidden),
                "investor demo must not contain legacy brand term: {forbidden}"
            );
        }
    }

    #[test]
    fn demo_and_investors_routes_render_investor_demo_page() {
        for route in ["/demo", "/investors"] {
            let owner = Owner::new();
            let html = owner.with(|| {
                provide_context(RequestUrl::new(route));
                view! { <crate::App /> }.to_html()
            });
            drop(owner);
            assert!(
                html.contains("Live Guided Demo Tracks"),
                "route {route} did not render InvestorDemoPage"
            );
            assert!(
                html.contains("dabney.health_passport.v1"),
                "route {route} missing passport schema detail"
            );
            assert!(
                !html.contains("Page not found"),
                "route {route} unexpectedly rendered 404 NotFoundPage"
            );
            assert!(
                !html.contains('\u{2014}'),
                "route {route} must not render Unicode em dashes"
            );
        }
    }
}
