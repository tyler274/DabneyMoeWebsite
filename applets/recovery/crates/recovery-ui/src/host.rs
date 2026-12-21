//! Host integration hooks so `recovery-ui` compiles standalone with zero dependency
//! on `ui-core` or `ui-cgm`, while allowing `crates/ui` to inject reactive locale
//! translations, crisis resources, and native external-link openers.

use leptos::prelude::*;

/// Free, confidential, non-police 24/7 crisis & mental health support resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrisisResource {
    pub name: &'static str,
    pub contact: &'static str,
    pub detail: &'static str,
    pub call_href: Option<&'static str>,
    pub call_label: Option<&'static str>,
    pub sms_href: Option<&'static str>,
    pub sms_label: Option<&'static str>,
}

/// Default crisis support strip used when the host app does not override resources.
pub const DEFAULT_CRISIS_RESOURCES: &[CrisisResource] = &[
    CrisisResource {
        name: "988 Suicide & Crisis Lifeline (US / Canada)",
        contact: "Call or text 988",
        detail: "Free, confidential, 24/7 behavioral health crisis counselors; you can also ask about local non-police mobile crisis response.",
        call_href: Some("tel:988"),
        call_label: Some("Call 988"),
        sms_href: Some("sms:988"),
        sms_label: Some("Text 988"),
    },
    CrisisResource {
        name: "Crisis Text Line",
        contact: "Text HOME to 741741",
        detail: "Free, 24/7 text-based support with a trained crisis counselor.",
        call_href: None,
        call_label: None,
        sms_href: Some("sms:741741?&body=HOME"),
        sms_label: Some("Text HOME to 741741"),
    },
    CrisisResource {
        name: "SAMHSA National Helpline",
        contact: "1-800-662-4357",
        detail: "Free, confidential, 24/7 treatment referral and mental health support information.",
        call_href: Some("tel:18006624357"),
        call_label: Some("Call 1-800-662-4357"),
        sms_href: None,
        sms_label: None,
    },
];

/// Every UI text key rendered by `recovery-ui`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryLabel {
    OnDeviceOnlyBadge,
    Eyebrow,
    Title,
    CrisisBannerTitle,
    Crisis988Detail,
    CrisisLanguageNote,
    StateLabel,
    SearchPlaceholder,
    UseLocation,
    Locating,
    ClearFilters,
    MoreFilters,
    CareFocus,
    SortName,
    SortDistance,
    SaveCareTeam,
    SavedCareTeam,
    CallNow,
    Directions,
    Website,
    PrevPage,
    NextPage,
}

impl RecoveryLabel {
    /// Default English string matching `ui-core::i18n` verbatim.
    #[must_use]
    pub const fn default_en(self) -> &'static str {
        match self {
            Self::OnDeviceOnlyBadge => "On-Device Only",
            Self::Eyebrow => "100% On-Device Search · SAMHSA + Public Directories",
            Self::Title => "Find Mental Health & Recovery Care Near You",
            Self::CrisisBannerTitle => "Need immediate help? Call or text 988",
            Self::Crisis988Detail => {
                "Free, confidential, 24/7 crisis support across the United States."
            }
            Self::CrisisLanguageNote => {
                "988 offers direct Spanish support (press 2 or text AYUDA) and interpretation in 240+ languages."
            }
            Self::StateLabel => "State or Territory",
            Self::SearchPlaceholder => "Search city, program, specialty, or zip…",
            Self::UseLocation => "Use my location",
            Self::Locating => "Locating…",
            Self::ClearFilters => "Clear filters",
            Self::MoreFilters => "More filters",
            Self::CareFocus => "Care Focus",
            Self::SortName => "Sort: Name",
            Self::SortDistance => "Sort: Distance",
            Self::SaveCareTeam => "+ Care Team",
            Self::SavedCareTeam => "Saved to Care Team",
            Self::CallNow => "Call",
            Self::Directions => "Directions ↗",
            Self::Website => "Website ↗",
            Self::PrevPage => "← Previous",
            Self::NextPage => "Next →",
        }
    }
}

/// Optional host hooks injected via Leptos context (`provide_context`).
#[derive(Clone, Copy)]
pub struct RecoveryHostConfig {
    /// Reactive translator for [`RecoveryLabel`] keys (defaults to English).
    pub translate: Option<Callback<RecoveryLabel, &'static str>>,
    /// Override crisis resource cards (defaults to [`DEFAULT_CRISIS_RESOURCES`]).
    pub crisis_resources: &'static [CrisisResource],
    /// Optional native external-link opener (e.g. Tauri shell plugin).
    /// Returns `true` when the host handled the URL and the default click should be prevented.
    pub open_external: Option<Callback<String, bool>>,
}

impl Default for RecoveryHostConfig {
    fn default() -> Self {
        Self {
            translate: None,
            crisis_resources: DEFAULT_CRISIS_RESOURCES,
            open_external: None,
        }
    }
}

impl RecoveryHostConfig {
    /// Resolve a UI label using the host translator if provided, otherwise English default.
    #[must_use]
    pub fn label(&self, key: RecoveryLabel) -> &'static str {
        match self.translate {
            Some(cb) => cb.run(key),
            None => key.default_en(),
        }
    }

    /// Delegate an external URL click to the host opener when installed.
    #[must_use]
    pub fn open_site_or_external(&self, url: &str) -> bool {
        match self.open_external {
            Some(cb) => cb.run(url.to_string()),
            None => false,
        }
    }
}

/// Fetch the host configuration from context, falling back to standalone defaults.
#[must_use]
pub fn use_recovery_host() -> RecoveryHostConfig {
    use_context::<RecoveryHostConfig>().unwrap_or_default()
}

/// Deterministic FNV-1a ID so SSR and client hydration emit the same tooltip `id`.
fn deterministic_tip_id(term: &str, text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in term
        .bytes()
        .chain(std::iter::once(b':'))
        .chain(text.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("infotip-{hash:016x}")
}

/// Self-contained accessible inline tooltip trigger (`?`).
#[component]
pub(crate) fn InfoTip(term: &'static str, text: &'static str) -> impl IntoView {
    let open = RwSignal::new(false);
    let pinned = RwSignal::new(false);
    let tip_id = deterministic_tip_id(term, text);
    let describedby_id = tip_id.clone();

    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        if ev.key() == "Escape" {
            open.set(false);
            pinned.set(false);
        }
    };

    view! {
        <span class="relative inline-flex items-center align-middle">
            <button
                type="button"
                aria-label=format!("Explain {term}")
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-describedby=move || open.get().then(|| describedby_id.clone())
                on:mouseenter=move |_| open.set(true)
                on:mouseleave=move |_| {
                    if !pinned.get_untracked() {
                        open.set(false);
                    }
                }
                on:focus=move |_| open.set(true)
                on:blur=move |_| {
                    open.set(false);
                    pinned.set(false);
                }
                on:click=move |_| {
                    let next = !pinned.get_untracked();
                    pinned.set(next);
                    open.set(next);
                }
                on:keydown=on_keydown
                class="ml-1 inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full border border-white/20 bg-slate-900/90 text-[10px] font-bold leading-none text-slate-300 transition hover:border-cyan-400/60 hover:text-cyan-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cyan-400"
            >
                "?"
            </button>
            <span
                id=tip_id
                role="tooltip"
                data-infotip-term=term
                class=move || {
                    if open.get() {
                        "pointer-events-auto absolute bottom-full left-1/2 z-40 mb-2 w-64 max-w-[calc(100vw-2rem)] -translate-x-1/2 rounded-xl border border-cyan-400/35 bg-slate-950/95 p-3 text-left text-[11px] font-normal normal-case tracking-normal leading-relaxed text-slate-100 shadow-xl backdrop-blur"
                    } else {
                        "hidden"
                    }
                }
            >
                <strong class="mb-0.5 block font-semibold text-cyan-200">{term}</strong>
                <span>{text}</span>
            </span>
        </span>
    }
}
