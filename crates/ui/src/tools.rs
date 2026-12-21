//! Client-side financial tools (portfolio CSV stays in the browser).

use leptos::prelude::*;

pub use portfolio_ui::{InvestmentAccountCalculator, IraSellCalculator, PortfolioCalculator};

use crate::i18n::Msg;
use crate::sections::{Footer, NavDropdown, NavMenuLink, OpenNavMenu};

/// Tool pages, shared by the desktop 2-column dropdown and the mobile menu.
///
/// Reflects the modern 3-part product split with uniform cohesive styling:
/// - Column 0: Patient & Personal Health (Curie Mobile, Diabetes Panel, Mental Health, Recovery, Android)
/// - Column 1: Clinicians & Platform (Curie Clinic Physician, Clinical Workspace, Product Demo)
///   and Utilities & Research (Dux Ancestry, Investment Calculator, Code Ownership)
pub const TOOLS_LINKS: &[NavMenuLink] = &[
    // Column 0: Patient & Personal Health
    NavMenuLink {
        href: "/clinical/patient",
        label: "Curie Mobile (Patient)",
        msg: Some(Msg::SuitePatient),
        subtitle: Some("Health Passport, portals, tasks & AI assistant"),
        section: Some(Msg::ToolGroupPatient),
        column: 0,
        external: false,
    },
    NavMenuLink {
        href: "/clinical/diabetes",
        label: "Diabetes Panel",
        msg: Some(Msg::SuiteDiabetes),
        subtitle: Some("Blood sugar sensor (CGM), 3D surface & HbA1c"),
        section: None,
        column: 0,
        external: false,
    },
    NavMenuLink {
        href: "/mental-health",
        label: "Mental Health",
        msg: Some(Msg::SuiteMentalHealth),
        subtitle: Some("Self-checks, cool-down plan & clinician brief"),
        section: None,
        column: 0,
        external: false,
    },
    NavMenuLink {
        href: "/tools/recovery",
        label: "Recovery Care Finder",
        msg: Some(Msg::ToolRecoveryFinder),
        subtitle: Some("Local SAMHSA treatment & support search"),
        section: None,
        column: 0,
        external: false,
    },
    NavMenuLink {
        href: "/android",
        label: "Android App (Free Download)",
        msg: Some(Msg::ToolAndroidApp),
        subtitle: Some("On-device APK & offline health companion"),
        section: None,
        column: 0,
        external: false,
    },
    // Column 1: Clinicians & Platform
    NavMenuLink {
        href: "/clinical/physician",
        label: "Curie Clinic (Physician)",
        msg: Some(Msg::SuitePhysician),
        subtitle: Some("Patient panel, shift sign-out & Panel AI"),
        section: Some(Msg::ToolGroupClinician),
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/clinical",
        label: "Clinical Workspace",
        msg: Some(Msg::ToolClinicalSuite),
        subtitle: Some("Suite overview & zero-PHI architecture"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/demo",
        label: "Product Demo & Investors",
        msg: Some(Msg::ToolProductDemo),
        subtitle: Some("Guided walkthrough across every track"),
        section: None,
        column: 1,
        external: false,
    },
    // Column 1: Utilities & Research
    NavMenuLink {
        href: "/dux/",
        label: "Dux Ancestry & Genetics",
        msg: Some(Msg::ToolDuxAncestry),
        subtitle: Some("Browser-local DNA & ancestry explorer"),
        section: Some(Msg::ToolGroupOther),
        column: 1,
        external: true,
    },
    NavMenuLink {
        href: "/vtuber",
        label: "VTuber Studio",
        msg: None,
        subtitle: Some("Preview Aha or a local model and record an avatar take"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/tools/voice-lab",
        label: "Voice Lab",
        msg: None,
        subtitle: Some("Blind listening and live conversion delays"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/hunt-os",
        label: "HuntOS (Reignbow Arbiter)",
        msg: Some(Msg::ToolHuntOs),
        subtitle: Some("Local-first Rust & Antigravity SDK job-hunt OS"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/elysian",
        label: "Elysian Realm OS Stack",
        msg: Some(Msg::ToolElysianStack),
        subtitle: Some("Elysia kernel, PhiLia093, ElyLD & ElyMalloc"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/tools/investment-account",
        label: "Investment Account Calculator",
        msg: Some(Msg::ToolPortfolio),
        subtitle: Some("Portfolio buy, sell & rebalance math"),
        section: None,
        column: 1,
        external: false,
    },
    NavMenuLink {
        href: "/ownership",
        label: "Code Ownership Report",
        msg: Some(Msg::ToolOwnership),
        subtitle: Some("Repository attribution & provenance"),
        section: None,
        column: 1,
        external: false,
    },
];

#[component]
pub fn ToolsMenu(open: RwSignal<OpenNavMenu>) -> impl IntoView {
    view! {
        <NavDropdown
            label="Tools"
            label_msg=Msg::NavTools
            menu=OpenNavMenu::Tools
            open=open
            links=TOOLS_LINKS
            width="w-[min(92vw,37rem)]"
        />
    }
}

#[component]
pub fn InvestmentAccountPage() -> impl IntoView {
    use crate::sections::{CrestSize, DabneyCrestBadge, NavBar};

    view! {
        <NavBar />
        <section class="border-b border-white/5 px-6 py-20">
            <div class="mx-auto max-w-4xl">
                <div class="mb-4 flex items-center gap-3.5">
                    <DabneyCrestBadge size=CrestSize::Md decorative=true />
                    <div>
                        <p class="text-sm font-semibold uppercase tracking-widest text-cyan-400">
                            "Tools"
                        </p>
                        <h1 class="text-3xl font-bold tracking-tight text-white sm:text-4xl">
                            "Investment Account Calculator"
                        </h1>
                    </div>
                </div>
                <p class="mb-10 max-w-2xl text-lg leading-relaxed text-slate-300">
                    "Upload a Raymond James portfolio CSV. Choose sell, buy, or quarterly rebalance-"
                    "everything runs in your browser and your file never leaves this device."
                </p>
                <PortfolioCalculator />
            </div>
        </section>
        <Footer />
    }
}

/// Backward-compatible alias for the sell-only page export.
#[component]
pub fn IraSellPage() -> impl IntoView {
    view! { <InvestmentAccountPage /> }
}
