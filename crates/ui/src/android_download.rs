//! App distribution hub for Dabney.moe Clinical Demo (`moe.dabney.demo`) at `/android`:
//! plain-English 3-step Android phone install, live self-hosted F-Droid repository
//! (Codeberg HTTPS) with one-tap `fdroidrepos://` link & scannable QR code, collapsible
//! SHA-256 & Obtainium verification details, full web-vs-Android feature parity showcase,
//! and zero-PHI / FOSS transparency audit.

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;

use crate::sections::{open_site_or_external, Footer, NavBar};
use crate::AppShellMode;

pub const ANDROID_APP_PACKAGE: &str = "moe.dabney.demo";
pub const ANDROID_APP_VERSION: &str = "1.0.0";
pub const ANDROID_APP_VERSION_CODE: u32 = 1;
pub const FDROID_REPO_URL: &str = "https://codeberg.org/tyler274/fdroid/raw/branch/pages/repo";
pub const FDROID_REPO_FINGERPRINT: &str =
    "BBA10E130E00DC452ED1B1C33D8D6074A098A5874F5DE3AE1390171550EDA5B7";
pub const FDROID_REPO_URI: &str =
    "fdroidrepos://codeberg.org/tyler274/fdroid/raw/branch/pages/repo?fingerprint=BBA10E130E00DC452ED1B1C33D8D6074A098A5874F5DE3AE1390171550EDA5B7";
pub const DIRECT_APK_URL: &str =
    "https://codeberg.org/tyler274/fdroid/raw/branch/pages/repo/moe.dabney.demo_1.apk";
pub const APK_SHA256: &str = "f5b2b494a5873f4eda33e93efb6e44242fa9aeac9165c1d37894097477f742d6";
pub const SIGNING_CERT_SHA256: &str =
    "C2:CB:53:EE:B4:36:78:50:CF:E9:FC:14:4E:97:FF:CC:7F:8D:23:AC:41:BF:73:9F:27:0E:79:17:22:99:66:C6";
pub const CODEBERG_SOURCE_URL: &str = "https://codeberg.org/tyler274/dabney-moe-website";
pub const GITHUB_RELEASE_URL: &str =
    "https://github.com/tyler274/DabneyMoeWebsite/releases/tag/v1.0.0";
pub const IZZYONDROID_ISSUE_URL: &str = "https://codeberg.org/IzzyOnDroid/repodata/issues/966";
pub const FDROID_MR_URL: &str = "https://gitlab.com/fdroid/fdroiddata/-/merge_requests/59140";

#[component]
pub fn AndroidDownloadPage() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let container_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "mx-auto max-w-5xl px-4 pt-6 pb-28 sm:px-6 sm:pt-10 space-y-8"
    } else {
        "mx-auto max-w-5xl px-4 py-8 sm:px-6 sm:py-12 space-y-8"
    };

    view! {
        <Title text="Download Android App (Free & Offline) - Dabney.moe Clinical Suite" />
        <Meta
            name="description"
            content="Install the free Dabney.moe Clinical Suite on Android with full web feature parity: Portable Health Passport, standalone Diabetes & CGM Panel, Guided Mental Health Self-Diagnostics, Physician Panel (Non-BAA Safe Mode + BAA Toggle), and Recovery Care Finder."
        />
        <Link rel="canonical" href="https://dabney.moe/android" />

        <NavBar />

        <div data-android-download-page="true" class=container_cls>
            // Hero
            <section class="relative overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-slate-900/90 via-slate-950 to-slate-950 p-7 sm:p-10">
                <div class="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(60%_50%_at_80%_0%,rgba(16,185,129,0.16),transparent)]"></div>
                <div class="flex flex-col gap-6 sm:flex-row sm:items-start sm:justify-between">
                    <div class="max-w-3xl space-y-4">
                        <div class="inline-flex items-center gap-3">
                            <div class="flex h-14 w-14 shrink-0 items-center justify-center rounded-2xl border border-emerald-400/40 bg-[#01081b] p-1 shadow-sm">
                                <img
                                    src="/dabney-elephant.svg"
                                    alt="Dabney.moe minimalist crest icon"
                                    class="h-full w-full object-contain"
                                />
                            </div>
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                    {format!("Free Android App · Version {ANDROID_APP_VERSION} · Full Web Feature Parity")}
                                </p>
                                <h1 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                                    "Dabney.moe Clinical Suite for Android"
                                </h1>
                            </div>
                        </div>
                        <p class="text-sm leading-relaxed text-slate-300 sm:text-base">
                            "Use the complete clinical suite privately offline on your Android phone, including the "
                            <strong class="text-white">"Portable Health Passport & Agent Guide"</strong>
                            ", standalone "
                            <strong class="text-white">"Diabetes Panel & Commercial CGM"</strong>
                            ", "
                            <strong class="text-white">"Guided Mental Health Self-Diagnostics & Crisis Safety Plan"</strong>
                            ", "
                            <strong class="text-white">"Physician Panel"</strong>
                            ", and "
                            <strong class="text-white">"Recovery Care Finder"</strong>
                            ". Built from the exact same open-source Rust codebase powering "
                            <A href="/clinical" attr:class="text-cyan-400 underline hover:text-cyan-300">
                                "dabney.moe/clinical"
                            </A>
                            "."
                        </p>
                        <div class="flex flex-wrap gap-2 text-[11px] font-semibold">
                            <span class="rounded-full border border-emerald-400/40 bg-emerald-500/15 px-3 py-1 text-emerald-200">
                                "Sample Data Only · Zero PHI (No Real Medical Records)"
                            </span>
                            <span class="rounded-full border border-cyan-400/35 bg-cyan-500/10 px-3 py-1 text-cyan-200">
                                "100% Free & Open Source · No Account or Trackers"
                            </span>
                            <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 text-slate-200">
                                "Works Offline · Android 8.0+"
                            </span>
                        </div>
                    </div>
                </div>
            </section>

            // Primary Install Grid: Plain-English Direct Download + F-Droid Auto-Updates
            <div class="grid gap-6 lg:grid-cols-2">
                // Card 1: Plain-English Direct Download (Easiest for Everyday Users)
                <section
                    data-android-quick-install="true"
                    class="rounded-2xl border border-cyan-400/35 bg-slate-900/60 p-6 space-y-5"
                >
                    <div class="space-y-3">
                        <div class="flex items-center justify-between gap-2">
                            <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                                "Easiest Option · Direct Phone Download"
                            </p>
                            <span class="rounded-full border border-cyan-400/30 bg-cyan-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-cyan-200">
                                "24 MB · Android 8+"
                            </span>
                        </div>
                        <h2 class="text-xl font-bold text-white">
                            "Download for Android Phone"
                        </h2>
                        <p class="text-sm text-slate-300">
                            "Downloads a standard Android app installer file (called an "
                            <strong class="text-white">"APK"</strong>
                            ", just like an installer on a computer). No app store account needed."
                        </p>
                        <div class="flex flex-wrap gap-3">
                            <a
                                href=DIRECT_APK_URL
                                on:click=move |ev| {
                                    if open_site_or_external(DIRECT_APK_URL) {
                                        ev.prevent_default();
                                    }
                                }
                                class="inline-flex min-h-[44px] items-center rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                            >
                                "Download Android Installer (.apk) ↓"
                            </a>
                            <a
                                href=GITHUB_RELEASE_URL
                                target="_blank"
                                rel="noopener noreferrer"
                                on:click=move |ev| {
                                    if open_site_or_external(GITHUB_RELEASE_URL) {
                                        ev.prevent_default();
                                    }
                                }
                                class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-4 py-2 text-xs font-semibold text-slate-200 transition hover:bg-white/5"
                            >
                                "Backup Download (GitHub) ↗"
                            </a>
                        </div>
                    </div>

                    <div class="rounded-xl border border-white/10 bg-slate-950/70 p-4 space-y-2 text-xs text-slate-300">
                        <p class="font-semibold text-white">
                            "How to install in 3 easy steps:"
                        </p>
                        <ol class="list-decimal space-y-1.5 pl-4">
                            <li>
                                <strong class="text-slate-100">"Download: "</strong>
                                "Tap the blue button above on your Android phone."
                            </li>
                            <li>
                                <strong class="text-slate-100">"Open the file: "</strong>
                                "Tap the finished download notification (or open your phone's "
                                <strong class="text-slate-100">"Downloads"</strong>
                                " folder)."
                            </li>
                            <li>
                                <strong class="text-slate-100">"Allow & install: "</strong>
                                "If Android asks for permission to install from your browser, tap "
                                <strong class="text-slate-100">"Settings → Allow from this source"</strong>
                                ", then go back and tap "
                                <strong class="text-slate-100">"Install"</strong>
                                "."
                            </li>
                        </ol>
                    </div>
                </section>

                // Card 2: Automatic Updates via F-Droid (Free Open-Source App Store)
                <section class="rounded-2xl border border-emerald-400/35 bg-slate-900/60 p-6 space-y-4">
                    <div class="flex items-center justify-between gap-2">
                        <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                            "Best for Automatic Updates"
                        </p>
                        <span class="rounded-full border border-emerald-400/40 bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold uppercase text-emerald-200">
                            "F-Droid App Store"
                        </span>
                    </div>
                    <h2 class="text-xl font-bold text-white">
                        "Install via F-Droid (Free Open-Source Store)"
                    </h2>
                    <p class="text-sm text-slate-300">
                        <strong class="text-white">"What is F-Droid? "</strong>
                        "A free, privacy-friendly app store for open-source Android apps (works alongside or without Google Play). Adding our store link verifies updates automatically."
                    </p>
                    <div class="flex flex-wrap items-center gap-3">
                        <a
                            href=FDROID_REPO_URI
                            on:click=move |ev| {
                                if open_site_or_external(FDROID_REPO_URI) {
                                    ev.prevent_default();
                                }
                            }
                            class="inline-flex min-h-[44px] items-center rounded-full bg-emerald-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400"
                        >
                            "Add to F-Droid App ↗"
                        </a>
                        <a
                            href=FDROID_REPO_URL
                            target="_blank"
                            rel="noopener noreferrer"
                            on:click=move |ev| {
                                if open_site_or_external(FDROID_REPO_URL) {
                                    ev.prevent_default();
                                }
                            }
                            class="inline-flex min-h-[44px] items-center rounded-full border border-white/15 px-4 py-2 text-xs font-semibold text-slate-200 transition hover:bg-white/5"
                        >
                            "Browse Store Index ↗"
                        </a>
                    </div>
                    <div class="flex flex-col items-start gap-4 pt-2 sm:flex-row sm:items-center">
                        <img
                            src="/fdroid-repo-qr.svg"
                            alt="QR code to add the Dabney.moe F-Droid repository"
                            class="h-36 w-36 shrink-0 rounded-xl bg-white p-1.5 shadow-md"
                        />
                        <div class="space-y-2 text-xs text-slate-300 min-w-0">
                            <p class="font-semibold text-white">"Viewing on a computer? Scan with your phone"</p>
                            <p>
                                "In the F-Droid app (or Droid-ify / Neo Store), open "
                                <strong class="text-white">"Settings → Repositories → +"</strong>
                                " and scan this QR code to add Dabney.moe."
                            </p>
                        </div>
                    </div>
                </section>
            </div>

            // Full Feature Parity Showcase: Web + Android + On-Device Native Capabilities
            <section
                data-android-feature-parity="true"
                class="rounded-2xl border border-white/10 bg-slate-900/40 p-6 space-y-5"
            >
                <div class="space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                        "Full Feature Parity With Web + Mobile-First Navigation"
                    </p>
                    <h2 class="text-lg font-bold text-white">
                        "Everything Included in the Android App"
                    </h2>
                    <p class="text-xs leading-relaxed text-slate-300">
                        "Thumb-friendly bottom navigation connects every module in one tap, with zero stripped-down screens and zero cloud accounts required."
                    </p>
                </div>

                <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 text-xs">
                    <div class="rounded-xl border border-emerald-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-emerald-300">"1. Portable Health Passport & Agent Guide"</p>
                        <p class="text-slate-300">
                            "Explore sample charts, ask record-cited questions, keep device-only private notes excluded from doctor sharing, and print a 1-page waiting-room handout."
                        </p>
                    </div>
                    <div class="rounded-xl border border-sky-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-sky-300">"2. Standalone Diabetes Panel & Commercial CGM"</p>
                        <p class="text-slate-300">
                            "Track blood sugar sensors (Abbott Lingo, FreeStyle Libre, Dexcom, Medtronic, Eversense, Tandem, Glooko/Tidepool), 3D/2D trends, HbA1c labs, insulin & meds, kept separate from mental health by default."
                        </p>
                    </div>
                    <div class="rounded-xl border border-violet-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-violet-300">"3. Guided Mental Health Self-Diagnostics"</p>
                        <p class="text-slate-300">
                            "Step-by-step Mood (PHQ-9), Anxiety (GAD-7), Elevated Energy (ASRM), and Sleep (ISI) self-checks, privacy-safe reminders, and a 6-part Crisis Safety Plan with 988 quick links."
                        </p>
                    </div>
                    <div class="rounded-xl border border-cyan-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-cyan-300">"4. Physician Panel (Non-BAA Safe Mode + BAA Toggle)"</p>
                        <p class="text-slate-300">
                            "4-patient clinic queue, verbatim record citations, editable reply drafts, 1-page Shift Sign-Out Brief, and explicit Non-BAA Safe Mode vs. Executed HIPAA BAA controls."
                        </p>
                    </div>
                    <div class="rounded-xl border border-amber-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-amber-300">"5. Recovery Care Finder"</p>
                        <p class="text-slate-300">
                            "Privately compare U.S. mental health and recovery facilities on your phone by care setting, insurance, amenities, and exact clinical staff licensure (MD vs. DO, Psychiatrist vs. NP)."
                        </p>
                    </div>
                    <div class="rounded-xl border border-teal-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-teal-300">"6. Personal Android Companion Capabilities"</p>
                        <p class="text-slate-300">
                            "Our separate opt-in personal build ("
                            <code class="text-teal-200">"moe.dabney.personal"</code>
                            ") adds read-only Google Health Connect sync, Android Keystore Encrypted Local Vault, Gemini Nano (Android AICore) on-device AI, and privacy-safe Android notifications."
                        </p>
                    </div>
                </div>
            </section>

            // Privacy & Plain-English Transparency Matrix
            <section class="rounded-2xl border border-white/10 bg-slate-900/40 p-6 space-y-4">
                <h2 class="text-lg font-semibold text-white">"Privacy Guarantee & Store Status"</h2>
                <div class="grid gap-4 sm:grid-cols-3 text-xs">
                    <div class="rounded-xl border border-white/10 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-slate-100">"Zero-PHI & Permission Guarantee"</p>
                        <p class="text-slate-300">
                            "The public demo app ("
                            <code class="text-emerald-200">{ANDROID_APP_PACKAGE}</code>
                            ") uses 100% fictional sample records with no real Protected Health Information (Zero PHI). Zero Health Connect, camera, microphone, location, or contacts permissions. Zero ads or trackers. "
                            <A href="/privacy" attr:class="text-cyan-400 underline">"Read privacy policy"</A>
                            "."
                        </p>
                    </div>
                    <div class="rounded-xl border border-emerald-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-emerald-300">"Live Dabney.moe F-Droid Store"</p>
                        <p class="text-slate-300">
                            "Live now on Codeberg HTTPS with signed updates, screenshots, and automatic integrity checks."
                        </p>
                    </div>
                    <div class="rounded-xl border border-cyan-400/25 bg-slate-950/70 p-4 space-y-1.5">
                        <p class="font-semibold text-cyan-300">"IzzyOnDroid & Official F-Droid"</p>
                        <p class="text-slate-300">
                            "IzzyOnDroid inclusion requested ("
                            <a
                                href=IZZYONDROID_ISSUE_URL
                                target="_blank"
                                rel="noopener noreferrer"
                                on:click=move |ev| {
                                    if open_site_or_external(IZZYONDROID_ISSUE_URL) {
                                        ev.prevent_default();
                                    }
                                }
                                class="text-cyan-400 underline"
                            >
                                "#966"
                            </a>
                            "). Official F-Droid build passed 9/9 checks ("
                            <a
                                href=FDROID_MR_URL
                                target="_blank"
                                rel="noopener noreferrer"
                                on:click=move |ev| {
                                    if open_site_or_external(FDROID_MR_URL) {
                                        ev.prevent_default();
                                    }
                                }
                                class="text-cyan-400 underline"
                            >
                                "!59140"
                            </a>
                            ") and is in F-Droid's 3-month maturity queue."
                        </p>
                    </div>
                </div>
            </section>

            // Collapsible Technical & Security Verification Details (for power users & auditors)
            <details
                data-android-technical-details="true"
                class="rounded-2xl border border-white/10 bg-slate-900/40 p-5 text-xs text-slate-300"
            >
                <summary class="cursor-pointer font-semibold text-white hover:text-cyan-200">
                    "Advanced & Security Verification (SHA-256 Fingerprints, F-Droid URL, Obtainium, Technical Specs)"
                </summary>
                <div class="mt-4 space-y-4 border-t border-white/10 pt-4">
                    <p class="leading-relaxed text-slate-300">
                        <strong class="text-white">"What is SHA-256? "</strong>
                        "A unique digital fingerprint generated from the app file. Everyday users do not need to check it manually (F-Droid checks it automatically), while security auditors can compare these hashes to confirm the APK has not been altered."
                    </p>
                    <div class="flex flex-wrap gap-2 text-[11px]">
                        <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 font-mono text-slate-200">
                            {format!("{ANDROID_APP_PACKAGE} · v{ANDROID_APP_VERSION} (Build {ANDROID_APP_VERSION_CODE})")}
                        </span>
                        <span class="rounded-full border border-white/15 bg-white/5 px-3 py-1 font-mono text-slate-200">
                            "arm64-v8a + x86_64 · 16 KB ELF Aligned · API 26+"
                        </span>
                    </div>
                    <div class="grid gap-3 sm:grid-cols-2">
                        <div class="space-y-1">
                            <p class="text-[11px] uppercase tracking-wider text-slate-400">"F-Droid Repository URL"</p>
                            <code class="block break-all rounded-lg border border-white/10 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-cyan-200">
                                {FDROID_REPO_URL}
                            </code>
                        </div>
                        <div class="space-y-1">
                            <p class="text-[11px] uppercase tracking-wider text-slate-400">"F-Droid Repository Signing Fingerprint (SHA-256)"</p>
                            <code class="block break-all rounded-lg border border-white/10 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-emerald-200">
                                {FDROID_REPO_FINGERPRINT}
                            </code>
                        </div>
                        <div class="space-y-1">
                            <p class="text-[11px] uppercase tracking-wider text-slate-400">"APK SHA-256 Checksum"</p>
                            <code class="block break-all rounded-lg border border-white/10 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-slate-200">
                                {APK_SHA256}
                            </code>
                        </div>
                        <div class="space-y-1">
                            <p class="text-[11px] uppercase tracking-wider text-slate-400">"APK Signing Certificate SHA-256"</p>
                            <code class="block break-all rounded-lg border border-white/10 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-slate-300">
                                {SIGNING_CERT_SHA256}
                            </code>
                        </div>
                    </div>
                    <div class="border-t border-white/10 pt-3 flex flex-wrap items-center justify-between gap-3">
                        <p class="text-xs text-slate-300">
                            <strong class="text-purple-200">"Obtainium Auto-Updates: "</strong>
                            "Import our pre-configured JSON profile inside Obtainium → Add App."
                        </p>
                        <a
                            href="/obtainium-dabney-demo.json"
                            download="obtainium-dabney-demo.json"
                            on:click=move |ev| {
                                if open_site_or_external("/obtainium-dabney-demo.json") {
                                    ev.prevent_default();
                                }
                            }
                            class="inline-flex min-h-[38px] items-center rounded-full border border-purple-400/35 bg-purple-500/15 px-4 py-1.5 text-xs font-semibold text-purple-200 transition hover:bg-purple-500/25"
                        >
                            "Download Obtainium Config (.json)"
                        </a>
                    </div>
                </div>
            </details>

            // Try In-Browser Instead
            <section class="rounded-2xl border border-white/10 bg-slate-900/40 p-6 flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
                <div>
                    <h2 class="text-base font-semibold text-white">"Want to try right now without installing?"</h2>
                    <p class="mt-1 text-xs text-slate-400">
                        "Every screen in the Android app runs identically right here in your browser."
                    </p>
                </div>
                <div class="flex flex-wrap gap-2.5">
                    <A
                        href="/clinical/patient"
                        attr:class="inline-flex items-center rounded-full bg-emerald-500 px-4 py-2 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                    >
                        "Health Passport →"
                    </A>
                    <A
                        href="/clinical/diabetes"
                        attr:class="inline-flex items-center rounded-full border border-sky-400/35 bg-sky-500/15 px-4 py-2 text-xs font-semibold text-sky-200 transition hover:bg-sky-500/25"
                    >
                        "Diabetes Panel →"
                    </A>
                    <A
                        href="/mental-health"
                        attr:class="inline-flex items-center rounded-full border border-violet-400/35 bg-violet-500/15 px-4 py-2 text-xs font-semibold text-violet-200 transition hover:bg-violet-500/25"
                    >
                        "Mental Health →"
                    </A>
                    <A
                        href="/clinical/physician"
                        attr:class="inline-flex items-center rounded-full bg-cyan-500 px-4 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400"
                    >
                        "Physician Panel →"
                    </A>
                    <a
                        href=CODEBERG_SOURCE_URL
                        target="_blank"
                        rel="noopener noreferrer"
                        on:click=move |ev| {
                            if open_site_or_external(CODEBERG_SOURCE_URL) {
                                ev.prevent_default();
                            }
                        }
                        class="inline-flex items-center rounded-full border border-white/15 px-4 py-2 text-xs font-semibold text-slate-200 transition hover:bg-white/5"
                    >
                        "Source Code (Codeberg) ↗"
                    </a>
                </div>
            </section>
        </div>

        <Footer />
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use leptos_meta::provide_meta_context;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    use crate::consent::provide_consent_context;

    #[test]
    fn android_download_page_renders_fdroid_fingerprint_and_apk_sha256() {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_meta_context();
            provide_consent_context();
            provide_context(RequestUrl::new("/android"));
            view! {
                <Router>
                    <AndroidDownloadPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        assert!(html.contains(ANDROID_APP_PACKAGE));
        assert!(html.contains(FDROID_REPO_URL));
        assert!(html.contains(FDROID_REPO_FINGERPRINT));
        assert!(html.contains(APK_SHA256));
        assert!(html.contains(SIGNING_CERT_SHA256));
        assert!(html.contains("/fdroid-repo-qr.svg"));
        assert!(html.contains("/obtainium-dabney-demo.json"));
        assert!(html.contains("Zero PHI"));
    }

    #[test]
    fn android_download_page_highlights_full_feature_parity_and_plain_english_steps() {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_meta_context();
            provide_consent_context();
            provide_context(RequestUrl::new("/android"));
            view! {
                <Router>
                    <AndroidDownloadPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        assert!(!html.contains("Mental Health &amp; Commercial CGM analytics"));
        assert!(!html.contains("Mental Health & Commercial CGM analytics"));
        assert!(html.contains("Portable Health Passport"));
        assert!(html.contains("Standalone Diabetes Panel"));
        assert!(html.contains("Guided Mental Health Self-Diagnostics"));
        assert!(html.contains("Non-BAA Safe Mode"));
        assert!(html.contains("Recovery Care Finder"));
        assert!(html.contains("Google Health Connect"));
        assert!(html.contains("Encrypted Local Vault"));
        assert!(html.contains("Gemini Nano"));
        assert!(html.contains("How to install in 3 easy steps"));
        assert!(html.contains("What is F-Droid?"));
        assert!(html.contains("What is SHA-256?"));
        assert!(html.contains(r#"data-android-technical-details="true""#));
    }
}
