//! Shared Leptos UI for dabney.moe.
#![recursion_limit = "1024"]
//!
//! The same components render in three configurations selected by feature:
//! - `ssr`     : server-side rendering on the Axum web server.
//! - `hydrate` : browser hydration of the server-rendered HTML.
//! - `csr`     : pure client-side rendering for the Tauri (Trunk) build.

pub use ui_byok_llm as byok_llm;
pub use ui_cgm::{
    health_bridge, local_ai_chat, mental_health_3d, mental_health_cgm, mental_health_cgm_alerts,
    mental_health_cgm_alerts_view, mental_health_cgm_analytics, mental_health_cgm_views,
    mental_health_diagnostics, mental_health_episodes, mental_health_exports, mental_health_lingo,
    mental_health_support,
};
pub use ui_core::{
    agent_chat, analytics, chart_citations, commissions_data, consent, dashboard_layout, data,
    i18n, info_tip, AppShellMode,
};

pub mod android_download;
pub mod clinical;
pub mod commissions;
pub mod community_policy;
pub mod diabetes_panel;
pub mod elysian;
pub mod elysian_book;
pub mod hunt_os;
pub mod investor_demo;
pub mod mental_health;
pub mod ownership;
pub mod patient_demo;
pub mod patient_ehr;
pub use portfolio_core as portfolio;
pub use portfolio_ui::chart as portfolio_chart;
pub mod privacy;
pub mod recovery_search;
pub mod sections;
pub mod tools;
mod voice_lab;
pub mod vtuber;

use leptos::prelude::*;
use leptos_meta::{provide_meta_context, HashedStylesheet, Link, Meta, MetaTags, Title};
use leptos_router::components::{Route, Router, Routes, A};
use leptos_router::hooks::use_location;
use leptos_router::StaticSegment;

use analytics::{AnalyticsHead, AnalyticsRuntime};
use commissions::{ArtworkPage, LapidaryPage, SongsPage};
use community_policy::CommunityPolicyPage;
use consent::{provide_consent_context, ConsentBanner};
use privacy::PrivacyPage;
use tools::InvestmentAccountPage;

use sections::{
    About, Contact, CrestSize, DabneyCrestBadge, Experience, Expertise, Footer, Hero, NavBar,
    Projects, Services, Skills,
};

/// Server-rendered HTML document shell. Used only by the SSR build; the Tauri
/// CSR build supplies its own `index.html`.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en" class="scroll-smooth">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <AutoReload options=options.clone() />
                <HashedStylesheet options=options.clone() id="leptos" />
                <HydrationScripts options />
                <MetaTags />
                <AnalyticsHead />
            </head>
            <body class="bg-slate-950 font-sans text-slate-200 antialiased">
                <App />
            </body>
        </html>
    }
}

#[derive(Clone, Copy, Default)]
pub struct VoiceRuntimeAvailable(pub bool);

/// Root application component for the dabney.moe web server and browser hydration.
#[component]
pub fn App() -> impl IntoView {
    view! { <AppWithMode mode=AppShellMode::Website /> }
}

/// Root application component parameterized by [`AppShellMode`].
#[component]
pub fn AppWithMode(mode: AppShellMode) -> impl IntoView {
    provide_meta_context();
    provide_consent_context();
    i18n::provide_i18n_context();
    provide_context(ui_cgm::host::CurieHostConfig {
        open_external: Some(Callback::new(|url: String| {
            ui_core::open_site_or_external(&url)
        })),
    });
    provide_context(mode);
    // Serialize just the availability bit at the root so client-side navigation agrees with SSR.
    let available =
        SharedValue::new(|| use_context::<VoiceRuntimeAvailable>().unwrap_or_default().0);
    provide_context(VoiceRuntimeAvailable(*available));

    let is_demo_app = mode == AppShellMode::ClinicalDemoApp;

    view! {
        <Link rel="icon" href="/favicon.svg" type_="image/svg+xml" />
        <Link rel="icon" href="/favicon.png" type_="image/png" />
        <Link rel="apple-touch-icon" href="/favicon.png" />
        <Meta name="theme-color" content="#01081b" />

        {(!is_demo_app).then(|| view! { <ConsentBanner /> })}

        <Router>
            {(!is_demo_app).then(|| view! {
                <OwnerMetadata />
                <AnalyticsRuntime />
            })}
            <main>
                <Routes fallback=move || {
                    if is_demo_app {
                        view! { <patient_demo::PatientDemoPage /> }.into_any()
                    } else {
                        view! { <NotFoundPage /> }.into_any()
                    }
                }>
                    <Route
                        path=StaticSegment("")
                        view=move || {
                            if is_demo_app {
                                view! { <patient_demo::PatientDemoPage /> }.into_any()
                            } else {
                                view! { <HomePage /> }.into_any()
                            }
                        }
                    />
                    <Route path=StaticSegment("privacy") view=PrivacyPage />
                    <Route path=StaticSegment("demo") view=investor_demo::InvestorDemoPage />
                    <Route path=StaticSegment("investors") view=investor_demo::InvestorDemoPage />
                    <Route path=StaticSegment("hunt-os") view=hunt_os::HuntOsPage />
                    <Route path=StaticSegment("elysian") view=elysian::ElysianStackPage />
                    <Route
                        path=(StaticSegment("elysian"), StaticSegment("book"))
                        view=elysian_book::ElysianBookPage
                    />
                    <Route path=StaticSegment("android") view=android_download::AndroidDownloadPage />
                    <Route path=StaticSegment("clinical") view=clinical::ClinicalOverviewPage />
                    <Route
                        path=(StaticSegment("clinical"), StaticSegment("patient"))
                        view=patient_demo::PatientDemoPage
                    />
                    <Route
                        path=(StaticSegment("clinical"), StaticSegment("physician"))
                        view=clinical::PhysicianWorkspacePage
                    />
                    <Route
                        path=(StaticSegment("clinical"), StaticSegment("diabetes"))
                        view=diabetes_panel::DiabetesPanelPage
                    />
                    <Route path=StaticSegment("diabetes") view=diabetes_panel::DiabetesPanelPage />
                    <Route path=StaticSegment("mental-health") view=mental_health::MentalHealthPage />
                    <Route path=StaticSegment("ownership") view=ownership::OwnershipReportPage />
                    <Route path=StaticSegment("community-policy") view=CommunityPolicyPage />
                    <Route path=StaticSegment("vtuber") view=vtuber::VtuberPage />
                    <Route
                        path=(StaticSegment("tools"), StaticSegment("voice-lab"))
                        view=voice_lab::VoiceLabPage
                    />
                    <Route
                        path=(StaticSegment("tools"), StaticSegment("recovery"))
                        view=recovery_search::RecoveryToolPage
                    />
                    <Route
                        path=(StaticSegment("tools"), StaticSegment("investment-account"))
                        view=InvestmentAccountPage
                    />
                    <Route
                        path=(StaticSegment("tools"), StaticSegment("investment-account-sell"))
                        view=InvestmentAccountPage
                    />
                    <Route
                        path=(StaticSegment("commissions"), StaticSegment("lapidary"))
                        view=LapidaryPage
                    />
                    <Route
                        path=(StaticSegment("commissions"), StaticSegment("artwork"))
                        view=ArtworkPage
                    />
                    <Route
                        path=(StaticSegment("commissions"), StaticSegment("songs"))
                        view=SongsPage
                    />
                </Routes>
            </main>
        </Router>
    }
}

#[component]
fn OwnerMetadata() -> impl IntoView {
    view! {
        <Title text="Tyler Port - Freelance Software Engineer" />
        <Meta
            name="description"
            content="Tyler Port is a Caltech-trained software engineer and creator of the Elysian Realm OS stack (Elysia kernel, PhiLia093, ElyLD, ElyMalloc), specializing in Rust, GPU computing, and high-performance systems."
        />
        <Meta name="author" content="Tyler Alamo Port" />
        <Link rel="canonical" href="https://dabney.moe/" />
        <Meta property="og:type" content="website" />
        <Meta property="og:title" content="Tyler Port - Freelance Software Engineer" />
        <Meta
            property="og:description"
            content="Former Founding Senior Software Engineer at Coda Health (built platform to MVP). Rust, GPU computing, and high-performance systems. Available for freelance and contract work."
        />
        <Meta property="og:url" content="https://dabney.moe/" />
        <Meta property="og:site_name" content="dabney.moe" />
        <Meta property="og:image" content="https://dabney.moe/photos/tyler-dunes.jpg" />
        <Meta name="twitter:card" content="summary_large_image" />
        <Meta name="twitter:image" content="https://dabney.moe/photos/tyler-dunes.jpg" />
        <Meta name="twitter:title" content="Tyler Port - Freelance Software Engineer" />
        <Meta
            name="twitter:description"
            content="Former Founding Senior Software Engineer at Coda Health (built platform to MVP). Rust, GPU computing, and high-performance systems. Available for freelance and contract work."
        />
    }
}

/// Shown for any path no route owns. The server answers these with HTTP 404
/// (see the web crate's fallback handler); this view says so plainly instead
/// of rendering the home page at a wrong address.
#[component]
fn NotFoundPage() -> impl IntoView {
    view! {
        <Title text="Page not found | dabney.moe" />
        <Meta name="robots" content="noindex" />
        <NavBar />
        <section class="border-b border-white/5 px-6 py-24">
            <div class="mx-auto max-w-2xl text-center">
                <div class="mb-5 flex justify-center">
                    <DabneyCrestBadge size=CrestSize::Lg decorative=false />
                </div>
                <p class="text-sm font-semibold uppercase tracking-widest text-cyan-400">"404"</p>
                <h1 class="mt-2 text-3xl font-bold tracking-tight text-white sm:text-4xl">
                    "Page not found"
                </h1>
                <p class="mt-4 text-lg leading-relaxed text-slate-300">
                    "There is no page at this address. It may have moved, or the link may be mistyped."
                </p>
                <div class="mt-8 flex flex-wrap justify-center gap-3">
                    <A
                        href="/"
                        attr:class="rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                    >
                        "Go to the home page"
                    </A>
                    <A
                        href="/clinical"
                        attr:class="rounded-full border border-white/15 px-5 py-2.5 text-sm font-semibold text-white transition hover:bg-white/5"
                    >
                        "Clinical workspace"
                    </A>
                </div>
            </div>
        </section>
        <Footer />
    }
}

#[component]
fn HomePage() -> impl IntoView {
    view! {
        <HomeHashScroll />
        <NavBar />
        <Hero />
        <About />
        <Expertise />
        <Services />
        <Projects />
        <Experience />
        <Skills />
        <Contact />
        <Footer />
    }
}

/// When navigating from another route to `/#section`, the browser tries to
/// scroll before home sections exist. Re-scroll after the home page mounts.
#[component]
#[allow(clippy::unused_unit)]
fn HomeHashScroll() -> impl IntoView {
    let location = use_location();

    #[cfg(any(feature = "csr", feature = "hydrate"))]
    Effect::new(move |_| {
        let hash = location.hash.get();
        if hash.len() > 1 {
            schedule_scroll_to_hash(&hash);
        }
    });

    #[cfg(not(any(feature = "csr", feature = "hydrate")))]
    let _ = location;

    view! {}
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn schedule_scroll_to_hash(hash: &str) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let id = hash.trim_start_matches('#').to_string();

    let scroll = move || {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(&id))
            .map(|element| element.scroll_into_view())
            .is_some()
    };

    if scroll() {
        return;
    }

    let closure = Closure::once(Box::new(move || {
        scroll();
    }) as Box<dyn FnMut()>);

    if let Some(window) = web_sys::window() {
        let _ = window.request_animation_frame(closure.as_ref().unchecked_ref());
    }
    closure.forget();
}

#[cfg(all(test, feature = "ssr"))]
mod app_parity_ssr_tests {
    use super::*;
    use leptos_router::location::RequestUrl;

    fn render_clinical_demo_route(path: &str) -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_context(RequestUrl::new(path));
            view! { <AppWithMode mode=AppShellMode::ClinicalDemoApp /> }.to_html()
        });
        drop(owner);
        html
    }

    #[test]
    fn clinical_demo_app_renders_bottom_nav_safe_area_and_clearance_across_all_routes() {
        for (route, expected_marker) in [
            ("/", r#"data-patient-comfort-bar="true""#),
            ("/clinical/diabetes", r#"data-diabetes-panel-page="true""#),
            ("/mental-health", r#"data-mental-health-decoupled="true""#),
            (
                "/mental-health?tab=recovery",
                r#"data-mental-health-decoupled="true""#,
            ),
            ("/clinical/physician", "Physician"),
            ("/tools/recovery", r#"data-recovery-tool-page="true""#),
            ("/android", r#"data-android-download-page="true""#),
        ] {
            let html = render_clinical_demo_route(route);
            assert!(
                html.contains(expected_marker),
                "route {route} missing expected marker {expected_marker}"
            );
            assert!(
                html.contains(r#"data-demo-app-bottom-nav="true""#),
                "route {route} missing DemoAppBottomNav"
            );
            assert!(
                html.contains("env(safe-area-inset-bottom)"),
                "route {route} missing safe-area bottom inset"
            );
            assert!(
                html.contains("pb-28"),
                "route {route} missing pb-28 bottom nav clearance"
            );
            assert!(
                html.contains(r#"href="/clinical/diabetes""#),
                "route {route} missing Diabetes Panel tab"
            );
            assert!(
                html.contains(r#"href="/mental-health""#),
                "route {route} missing Mental Health tab"
            );
            assert!(
                html.contains(r#"href="/mental-health?tab=recovery""#),
                "route {route} missing Recovery Finder tab"
            );
            assert!(
                html.contains(r#"href="/clinical/physician""#),
                "route {route} missing Physician Panel tab"
            );
            assert!(
                html.contains(r#"href="/clinical""#),
                "route {route} missing Suite Overview tab"
            );
            assert!(
                !html.contains("Hire me"),
                "route {route} leaked website Hire me button in ClinicalDemoApp mode"
            );
        }

        // Guided self-diagnostics must render inside ClinicalDemoApp `/mental-health`.
        let mh_html = render_clinical_demo_route("/mental-health");
        assert!(mh_html.contains(r#"data-guided-self-diagnostics="true""#));
    }
}
