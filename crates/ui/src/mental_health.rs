//! Interactive Dabney.moe Mental Health, Self-Diagnostics & Recovery workspace (`/mental-health`).
//!
//! Strictly decoupled from continuous glucose monitoring (CGM): glucose tracking,
//! commercial CGM ingestion, alerts, and 3D/2D glucose visualization live in the
//! dedicated Diabetes Panel (`/clinical/diabetes`).

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;
use leptos_router::hooks::use_location;

#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::dashboard_layout::{load_layout_prefs, STORAGE_KEY_MENTAL_HEALTH_LAYOUT};
use crate::dashboard_layout::{
    MentalHealthLayoutCustomizer, MentalHealthLayoutPrefs, MentalHealthLayoutPreset,
    MentalHealthTab,
};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::health_bridge::{
    load_personal_vault, probe_personal_vault, save_personal_vault, wipe_personal_vault,
    PersonalVaultSaveUi,
};
use crate::health_bridge::{HealthBridgeStatusUi, PersonalVaultStatusUi};
use crate::i18n::{t, use_locale, Msg};
use crate::info_tip::{GlossaryTopic, InfoTip, PlainLanguageGlossary};
use crate::local_ai_chat::PersonalVaultBar;
use crate::mental_health_cgm::{
    glucose_axis_domain, glucose_axis_ticks, parse_timestamp, select_notable_spike_peaks_above,
    timeline_hour_span, GlucoseImportDiagnostics, MeasurementMethod, ValidationLevel,
};
use crate::mental_health_cgm_analytics::{downsample_segments_for_chart, DEFAULT_CHART_GAP_HOURS};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::mental_health_diagnostics::{
    STORAGE_KEY_MH_CADENCE, STORAGE_KEY_MH_PASSPORT_SNAPSHOT, STORAGE_KEY_MH_SCREENINGS,
};
use crate::mental_health_episodes::{
    classify_asrm, summarize_episode_cadence, EpisodeActivationSection, TopCoolDownBanner,
};
use crate::mental_health_exports::{
    load_synthetic_4platform_synthesis, synthesize_opted_in_events, PlatformConsentState,
};
use crate::mental_health_lingo::{
    build_assessment_series, classify_gad7, classify_phq9, csv_data_uri, sample_assessment_history,
    sample_lingo_6mo_checkins, AssessmentPoint, LingoReading, MentalHealthCheckIn,
};
use crate::mental_health_support::{PersonalSupportCard, SupportAndClinicianBriefSection};
use crate::patient_demo::ClinicalSuiteSwitcher;
use crate::recovery_search::{
    provide_recovery_host_config, RecoverySearchSection, SavedCareTeamFacility,
};
use crate::sections::{CrestSize, DabneyCrestBadge, Footer, NavBar};
use crate::AppShellMode;

/// `localStorage` key storing the patient's on-device mental health check-ins.
/// Read by the Diabetes Panel ONLY when the patient explicitly opts in to the
/// 3D/2D mood overlay.
pub const STORAGE_KEY_MENTAL_HEALTH_CHECKINS: &str = "dabney.mental_health.v1.checkins";

const CYAN: &str = "#22d3ee";
const EMERALD: &str = "#34d399";
const AMBER: &str = "#fbbf24";
const ROSE: &str = "#fb7185";
const VIOLET: &str = "#a78bfa";
const SLATE_LIGHT: &str = "#94a3b8";

pub(crate) fn compact_textarea_preview(raw: &str) -> String {
    if raw.len() <= 24_576 {
        return raw.to_string();
    }
    let head: String = raw.lines().take(20).collect::<Vec<_>>().join("\n");
    format!(
        "{head}\n# … preview truncated ({:.1} KB total; full file kept intact in memory)",
        raw.len() as f64 / 1024.0
    )
}

/// Extract local clock minute (`0..60`) from an ISO/space timestamp, falling back to `utc_minutes`.
fn extract_local_minute(ts: &str, utc_minutes: f64) -> u8 {
    let bytes = ts.trim().as_bytes();
    if let Some(colon_pos) = bytes.iter().position(|&b| b == b':') {
        if let Some(min_bytes) = bytes.get(colon_pos + 1..colon_pos + 3) {
            if let Ok(min_str) = std::str::from_utf8(min_bytes) {
                if let Ok(m) = min_str.parse::<u8>() {
                    if m < 60 {
                        return m;
                    }
                }
            }
        }
    }
    (utc_minutes.rem_euclid(60.0).round() as u32 % 60) as u8
}

/// The local wall-clock date and time a timestamp states, ignoring any zone offset it carries.
fn local_wall_clock(ts: &str) -> Option<chrono::NaiveDateTime> {
    let parsed = parse_timestamp(ts, None)?;
    let minute = extract_local_minute(ts, parsed.utc_minutes);
    parsed
        .local_date
        .and_hms_opt(u32::from(parsed.local_hour), u32::from(minute), 0)
}

/// Format a reading timestamp as `YYYY-MM-DDTHH:MM` for `<input type="datetime-local">`.
#[allow(dead_code)]
fn default_checkin_datetime_for_readings(readings: &[LingoReading]) -> String {
    readings
        .last()
        .and_then(|r| local_wall_clock(&r.timestamp))
        .map_or_else(
            || "2026-11-21T18:00".to_string(),
            |at| at.format("%Y-%m-%dT%H:%M").to_string(),
        )
}

/// Resolve a user-entered `YYYY-MM-DDTHH:MM` local date/time into a readable `recorded_at`
/// label and a timeline `hour_offset`.
fn resolve_checkin_datetime_offset(
    datetime_local: &str,
    readings: &[LingoReading],
    max_hour_bound: f64,
) -> Result<(String, f64), String> {
    let trimmed = datetime_local.trim();
    if trimmed.is_empty() {
        return Err("Please pick a check-in date and time.".to_string());
    }
    let parsed = parse_timestamp(trimmed, None)
        .ok_or_else(|| "Enter a valid date and time (YYYY-MM-DD HH:MM).".to_string())?;
    let local_minute = extract_local_minute(trimmed, parsed.utc_minutes);
    let recorded_at = format!(
        "{} {:02}:{:02}",
        parsed.local_date, parsed.local_hour, local_minute
    );
    let entered = local_wall_clock(trimmed);
    let first = readings
        .first()
        .and_then(|r| Some((local_wall_clock(&r.timestamp)?, r.hour_offset)));
    let hour_offset = if let Some(((first_at, first_h), entered_at)) = first.zip(entered) {
        let raw_hours = first_h + (entered_at - first_at).num_minutes() as f64 / 60.0;
        raw_hours.clamp(0.0, max_hour_bound.max(raw_hours.max(0.0)))
    } else {
        (f64::from(parsed.local_hour) + f64::from(local_minute) / 60.0).clamp(0.0, max_hour_bound)
    };
    Ok((recorded_at, hour_offset))
}

/// Validate an optional PHQ-9 (0–27) or GAD-7 (0–21) numeric text field with explicit errors.
fn parse_optional_scale_score(raw: &str, max_val: u8, name: &str) -> Result<Option<u8>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val = trimmed
        .parse::<u16>()
        .map_err(|_| format!("{name} must be a whole number between 0 and {max_val}."))?;
    if val > u16::from(max_val) {
        return Err(format!(
            "{name} score must be between 0 and {max_val} (you entered {val})."
        ));
    }
    Ok(Some(val as u8))
}

/// Export mental health check-ins to clean RFC-4180 CSV with zero glucose columns.
pub fn export_mental_health_checkins_csv(checkins: &[MentalHealthCheckIn]) -> String {
    let mut out =
        String::from("recorded_at,mood_1_10,anxiety_1_10,energy_1_10,sleep_hours,phq9,gad7,note\n");
    for c in checkins {
        let phq9 = c.phq9.map(|v| v.to_string()).unwrap_or_default();
        let gad7 = c.gad7.map(|v| v.to_string()).unwrap_or_default();
        let escaped_note = c.note.replace('"', "\"\"");
        out.push_str(&format!(
            "\"{}\",{},{},{},{:.1},{},{},\"{}\"\n",
            c.recorded_at, c.mood, c.anxiety, c.energy, c.sleep_hours, phq9, gad7, escaped_note
        ));
    }
    out
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn save_checkins_to_local_storage(checkins: &[MentalHealthCheckIn]) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if let Ok(raw) = serde_json::to_string(checkins) {
            let _ = storage.set_item(STORAGE_KEY_MENTAL_HEALTH_CHECKINS, &raw);
        }
    }
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn load_checkins_from_local_storage() -> Option<Vec<MentalHealthCheckIn>> {
    let storage = web_sys::window()?.local_storage().ok()??;
    let raw = storage
        .get_item(STORAGE_KEY_MENTAL_HEALTH_CHECKINS)
        .ok()??;
    serde_json::from_str(&raw).ok()
}

#[component]
pub fn MentalHealthPage() -> impl IntoView {
    let locale = use_locale();
    let checkins = RwSignal::new(sample_lingo_6mo_checkins());
    let user_added_checkins = RwSignal::new(false);
    let confirm_reset_hero = RwSignal::new(false);

    // Hardware-backed encrypted local personal vault (`moe.dabney.personal` only).
    let vault_status = RwSignal::new(Option::<PersonalVaultStatusUi>::None);
    let vault_busy = RwSignal::new(false);
    let vault_notice = RwSignal::new(Option::<String>::None);
    let vault_wipe_epoch = RwSignal::new(0u32);
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);

    let asrm_score = RwSignal::new(Some(7u8));
    let platform_consent = RwSignal::new(PlatformConsentState::default());
    let activity_events = RwSignal::new(load_synthetic_4platform_synthesis());
    let synthesized_events = Memo::new(move |_| {
        activity_events.with(|ev| synthesize_opted_in_events(ev, &platform_consent.get()))
    });

    // Customizable dashboard layout, focused section tabs, and shared Stanley-Brown support card.
    let location = use_location();
    let initial_url_tab = MentalHealthTab::from_query_search(&location.search.get_untracked());
    let layout_prefs = RwSignal::new(MentalHealthLayoutPrefs::default());
    let active_tab = RwSignal::new(initial_url_tab.unwrap_or(MentalHealthTab::Overview));
    let layout_open = RwSignal::new(false);
    let layout_notice = RwSignal::new(Option::<String>::None);
    let support_card = RwSignal::new(PersonalSupportCard::default());

    provide_recovery_host_config();
    let on_save_care_team = Callback::new(move |fac: SavedCareTeamFacility| {
        support_card.update(|c| {
            c.clinician_name = fac.name.clone();
            if !fac.phone.is_empty() {
                c.clinician_contact = fac.phone.clone();
            }
            c.urgent_clinic_note = if fac.phone.is_empty() {
                format!("{} - {}", fac.name, fac.address)
            } else {
                format!("{} ({}) - {}", fac.name, fac.phone, fac.address)
            };
        });
    });

    // Sync active tab when navigating via URL query (e.g. `/mental-health?tab=recovery`).
    Effect::new(move |_| {
        let search = location.search.get();
        if let Some(tab) = MentalHealthTab::from_query_search(&search) {
            active_tab.set(tab);
        }
    });

    // Hydrate saved layout preferences, local check-ins, and personal vault on client mount.
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    Effect::new(move |_| {
        if let Some(saved) =
            load_layout_prefs::<MentalHealthLayoutPrefs>(STORAGE_KEY_MENTAL_HEALTH_LAYOUT)
        {
            let url_override = MentalHealthTab::from_query_search(&location.search.get_untracked());
            if url_override.is_none() {
                active_tab.set(saved.default_tab);
            }
            layout_prefs.set(saved);
        }
        if let Some(saved_checkins) = load_checkins_from_local_storage() {
            if !saved_checkins.is_empty() {
                user_added_checkins.set(true);
                checkins.set(saved_checkins);
            }
        }
        probe_personal_vault(move |status| {
            let has_checkins = status.checkin_count > 0;
            vault_status.set(Some(status));
            if has_checkins {
                load_personal_vault(move |res| {
                    if let Ok(snap) = res {
                        if snap.found {
                            if let Some(checkins_raw) = snap.checkins_json {
                                if let Ok(restored) =
                                    serde_json::from_str::<Vec<MentalHealthCheckIn>>(&checkins_raw)
                                {
                                    if !restored.is_empty() {
                                        user_added_checkins.set(true);
                                        checkins.set(restored);
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
    });

    let recovery_search_active = Signal::derive(move || {
        let prefs = layout_prefs.get();
        prefs.show_recovery_search
            && matches!(
                active_tab.get(),
                MentalHealthTab::Recovery | MentalHealthTab::All
            )
    });

    // Form state for adding a new mental health check-in.
    let mood_input = RwSignal::new(6u8);
    let anxiety_input = RwSignal::new(5u8);
    let energy_input = RwSignal::new(6u8);
    let sleep_input = RwSignal::new("7.0".to_string());
    let parsed_sleep_hours = Memo::new(move |_| {
        sleep_input
            .get()
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && (0.0..=24.0).contains(v))
            .unwrap_or(7.0)
    });
    let phq9_input = RwSignal::new(String::new());
    let gad7_input = RwSignal::new(String::new());
    let note_input = RwSignal::new(String::new());
    let checkin_datetime = RwSignal::new("2026-11-29T09:00".to_string());
    let form_status = RwSignal::new(Option::<String>::None);
    let form_error = RwSignal::new(Option::<String>::None);

    let reset_sample = move |_| {
        confirm_reset_hero.set(false);
        user_added_checkins.set(false);
        checkins.set(sample_lingo_6mo_checkins());
        asrm_score.set(Some(7));
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.remove_item(STORAGE_KEY_MENTAL_HEALTH_CHECKINS);
        }
        form_status.set(None);
        form_error.set(None);
    };

    let wipe_vault_now = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            vault_busy.set(true);
            wipe_personal_vault(move |res| {
                vault_busy.set(false);
                match res {
                    Ok(empty_status) => {
                        vault_status.set(Some(empty_status));
                        user_added_checkins.set(false);
                        checkins.set(sample_lingo_6mo_checkins());
                        asrm_score.set(Some(7));
                        if let Some(storage) =
                            web_sys::window().and_then(|w| w.local_storage().ok().flatten())
                        {
                            let _ = storage.remove_item(STORAGE_KEY_MENTAL_HEALTH_CHECKINS);
                            let _ = storage.remove_item(STORAGE_KEY_MH_SCREENINGS);
                            let _ = storage.remove_item(STORAGE_KEY_MH_CADENCE);
                            let _ = storage.remove_item(STORAGE_KEY_MH_PASSPORT_SNAPSHOT);
                        }
                        vault_wipe_epoch.update(|n| *n = n.saturating_add(1));
                        form_status.set(None);
                        vault_notice.set(Some(
                            "Encrypted vault wiped and Android Keystore master key destroyed."
                                .to_string(),
                        ));
                    }
                    Err(err) => {
                        vault_notice.set(Some(format!("Vault wipe failed: {err}")));
                    }
                }
            });
        }
    });

    let submit_checkin = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        form_error.set(None);
        form_status.set(None);

        let sleep_raw = sleep_input.get();
        let sleep_hours = match sleep_raw.trim().parse::<f32>() {
            Ok(v) if v.is_finite() && (0.0..=24.0).contains(&v) => v,
            _ => {
                form_error.set(Some(
                    "Sleep hours must be a number between 0 and 24.".to_string(),
                ));
                return;
            }
        };
        let phq9 = match parse_optional_scale_score(&phq9_input.get(), 27, "PHQ-9") {
            Ok(v) => v,
            Err(err) => {
                form_error.set(Some(err));
                return;
            }
        };
        let gad7 = match parse_optional_scale_score(&gad7_input.get(), 21, "GAD-7") {
            Ok(v) => v,
            Err(err) => {
                form_error.set(Some(err));
                return;
            }
        };
        let (recorded_at, hour_offset) =
            match resolve_checkin_datetime_offset(&checkin_datetime.get(), &[], 24.0) {
                Ok(pair) => pair,
                Err(err) => {
                    form_error.set(Some(err));
                    return;
                }
            };

        let note_text = note_input.get().trim().to_string();
        let note = if note_text.is_empty() {
            "Logged check-in".to_string()
        } else {
            note_text
        };

        let entry = MentalHealthCheckIn {
            recorded_at,
            hour_offset,
            mood: mood_input.get().clamp(1, 10),
            anxiety: anxiety_input.get().clamp(1, 10),
            energy: energy_input.get().clamp(1, 10),
            sleep_hours,
            phq9,
            gad7,
            note,
        };
        user_added_checkins.set(true);
        checkins.update(|list| {
            list.push(entry);
            list.sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
        });
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            let snapshot = checkins.get_untracked();
            save_checkins_to_local_storage(&snapshot);
            if vault_status.get_untracked().is_some_and(|v| v.enabled) {
                if let Ok(encoded) = serde_json::to_string(&snapshot) {
                    save_personal_vault(
                        &PersonalVaultSaveUi {
                            checkins_json: Some(encoded),
                            ..Default::default()
                        },
                        move |res| {
                            if let Ok(updated) = res {
                                vault_status.set(Some(updated));
                                vault_notice.set(Some(
                                    "Saved encrypted mood check-in to local vault.".to_string(),
                                ));
                            }
                        },
                    );
                }
            }
        }
        note_input.set(String::new());
        form_status.set(Some(
            "Check-in saved privately on your device and synced with your Diabetes Panel mood overlay.".to_string(),
        ));
    };

    let cooldown_highlighted = RwSignal::new(false);
    Effect::new(move |_| {
        if !matches!(
            active_tab.get(),
            MentalHealthTab::CareBrief | MentalHealthTab::All
        ) {
            cooldown_highlighted.set(false);
        }
    });
    let open_cooldown_plan = Callback::new(move |()| {
        if !matches!(
            active_tab.get_untracked(),
            MentalHealthTab::CareBrief | MentalHealthTab::All
        ) {
            active_tab.set(MentalHealthTab::CareBrief);
        }
        cooldown_highlighted.set(true);
        crate::chart_citations::scroll_to_record_anchor("cooldown-plan");
    });

    // Visible tabs for the decoupled Mental Health page (CGM Alerts & AI moved to Diabetes Panel).
    let mh_tabs: &'static [MentalHealthTab] = &[
        MentalHealthTab::Overview,
        MentalHealthTab::LogImport,
        MentalHealthTab::CareBrief,
        MentalHealthTab::Recovery,
        MentalHealthTab::All,
    ];

    view! {
        <Title text="Curie Mobile - Mental Health, Self-Diagnostics & Recovery | dabney.moe" />
        <Meta
            name="description"
            content="Local-first mental health self-diagnostics and recovery workspace with PHQ-9, GAD-7, ASRM, sleep & mood check-ins, episode cadence cool-down rules, 6-part Stanley-Brown crisis safety plan, printable clinician visit brief, and SAMHSA recovery care finder."
        />
        <Link rel="canonical" href="https://dabney.moe/mental-health" />

        <NavBar />

        <div
            data-mental-health-decoupled="true"
            class=move || {
                let pad = if app_mode == AppShellMode::ClinicalDemoApp {
                    "px-4 pt-6 pb-28 sm:px-6 sm:pt-10"
                } else {
                    "px-6 py-12"
                };
                format!(
                    "print-brief-page mx-auto {} {pad}",
                    layout_prefs.get().density.container_width_class()
                )
            }
        >
            // Hero
            <div class="print-hide print:hidden mb-10 flex flex-col gap-6 border-b border-white/10 pb-8 md:flex-row md:items-end md:justify-between">
                <div class="flex max-w-2xl items-start gap-4">
                    <DabneyCrestBadge size=CrestSize::Lg decorative=false />
                    <div>
                        <p class="mb-2 text-xs font-semibold uppercase tracking-widest text-violet-300">
                            {move || t(locale.get(), Msg::MhEyebrow)}
                        </p>
                        <h1 class="text-3xl font-bold tracking-tight text-white sm:text-4xl">
                            {move || t(locale.get(), Msg::MhTitle)}
                        </h1>
                        <p class="mt-3 text-base leading-relaxed text-slate-300">
                            "Check in on your mood & depression (PHQ-9), anxiety (GAD-7), elevated energy (ASRM), and sleep (ISI), spot early high-energy patterns, keep a personal crisis safety plan, and find local recovery care, all in a calm, uncluttered space on your device whose check-ins stay linked by default with your Diabetes & Blood Sugar Panel (unlink anytime on the Diabetes Panel)."
                        </p>
                    </div>
                </div>
                <div class="flex flex-wrap items-center gap-3">
                    <A
                        href="/clinical/patient?preset=psychiatrist"
                        attr:class="inline-flex items-center gap-2 rounded-full bg-emerald-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400"
                    >
                        {move || t(locale.get(), Msg::MhOpenMobile)}
                    </A>
                    <A
                        href="/clinical/diabetes"
                        attr:class="inline-flex items-center gap-2 rounded-full border border-cyan-400/35 bg-cyan-500/10 px-4 py-2.5 text-sm font-semibold text-cyan-200 transition hover:bg-cyan-500/20"
                    >
                        {move || t(locale.get(), Msg::SuiteDiabetes)}
                    </A>
                    {move || if confirm_reset_hero.get() {
                        view! {
                            <div class="flex flex-wrap items-center gap-1.5 rounded-full border border-rose-400/40 bg-rose-950/60 px-3 py-1">
                                <span class="text-xs text-rose-100">"Reset to sample?"</span>
                                <button
                                    type="button"
                                    on:click=reset_sample
                                    class="min-h-[34px] rounded-full bg-rose-500 px-3 py-1 text-xs font-semibold text-white transition hover:bg-rose-400"
                                >
                                    "Confirm wipe"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| confirm_reset_hero.set(false)
                                    class="min-h-[34px] rounded-full border border-white/20 px-3 py-1 text-xs text-slate-200 transition hover:bg-white/10"
                                >
                                    "Cancel"
                                </button>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button
                                type="button"
                                on:click=move |_| confirm_reset_hero.set(true)
                                class="min-h-[40px] rounded-full border border-white/15 px-4 py-2 text-sm font-medium text-slate-200 transition hover:bg-white/5"
                            >
                                {move || t(locale.get(), Msg::MhResetSample)}
                            </button>
                        }.into_any()
                    }}
                </div>
            </div>

            <div class="print-hide print:hidden mb-4">
                <ClinicalSuiteSwitcher />
            </div>

            // Focused section navigation + saved layout switcher
            <div
                role="navigation"
                aria-label="Mental health dashboard sections"
                class="print-hide print:hidden mb-6 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-white/10 bg-slate-900/75 px-3 py-2.5"
            >
                <div class="flex flex-wrap items-center gap-1.5" role="tablist" aria-label="Dashboard sections">
                    {mh_tabs
                        .iter()
                        .copied()
                        .map(|tab| {
                            let is_active = move || active_tab.get() == tab;
                            let tab_label = move || match tab {
                                MentalHealthTab::LogImport => "Check-In & Log",
                                MentalHealthTab::Overview => t(locale.get(), Msg::MhTabOverview),
                                MentalHealthTab::CareBrief => t(locale.get(), Msg::MhTabCareBrief),
                                MentalHealthTab::Recovery => t(locale.get(), Msg::MhTabRecovery),
                                MentalHealthTab::All => t(locale.get(), Msg::MhTabAll),
                                MentalHealthTab::AlertsAi => t(locale.get(), Msg::MhTabAlertsAi),
                            };
                            view! {
                                <button
                                    type="button"
                                    role="tab"
                                    aria-selected=move || is_active().to_string()
                                    on:click=move |_| active_tab.set(tab)
                                    class=move || {
                                        if is_active() {
                                            match tab {
                                                MentalHealthTab::Recovery => {
                                                    "min-h-[38px] rounded-full bg-violet-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition"
                                                }
                                                _ => {
                                                    "min-h-[38px] rounded-full bg-emerald-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition"
                                                }
                                            }
                                        } else {
                                            "min-h-[38px] rounded-full border border-white/10 bg-white/[0.03] px-3.5 py-1.5 text-xs font-medium text-slate-200 transition hover:border-white/25 hover:bg-white/[0.08] hover:text-white"
                                        }
                                    }
                                >
                                    {tab_label}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <button
                    type="button"
                    aria-expanded=move || layout_open.get().to_string()
                    on:click=move |_| layout_open.update(|v| *v = !*v)
                    class=move || {
                        if layout_open.get() {
                            "min-h-[38px] shrink-0 rounded-full border border-cyan-400/60 bg-cyan-500/20 px-3.5 py-1.5 text-xs font-semibold text-cyan-100 transition"
                        } else {
                            "min-h-[38px] shrink-0 rounded-full border border-white/15 bg-slate-950/60 px-3.5 py-1.5 text-xs font-medium text-slate-200 transition hover:border-cyan-400/40 hover:text-white"
                        }
                    }
                >
                    {move || {
                        let loc = locale.get();
                        let preset_label = match layout_prefs.get().preset {
                            Some(MentalHealthLayoutPreset::GuidedTabs) => {
                                t(loc, Msg::LayoutPresetGuidedTabs)
                            }
                            Some(MentalHealthLayoutPreset::DailyCheckInAndRecovery) => {
                                t(loc, Msg::LayoutPresetDailyCheckIn)
                            }
                            Some(MentalHealthLayoutPreset::FullAnalyticsWall) => {
                                t(loc, Msg::LayoutPresetFullAnalyticsWall)
                            }
                            None => t(loc, Msg::LayoutCustomLabel),
                        };
                        format!("{}: {} ▾", t(loc, Msg::LayoutButtonPrefix), preset_label)
                    }}
                </button>
            </div>

            <MentalHealthLayoutCustomizer
                prefs=layout_prefs
                active_tab=active_tab
                open=layout_open
                saved_notice=layout_notice
            />

            // Hardware-backed encrypted local personal vault (`moe.dabney.personal` only)
            {move || {
                vault_status.get().filter(|v| v.enabled).map(|status| {
                    view! {
                        <PersonalVaultBar
                            status=status
                            busy=vault_busy
                            notice=vault_notice
                            on_wipe=wipe_vault_now
                        />
                    }
                })
            }}

            // Top-of-page calm Cool-Down banner when activation signals stack up
            <div class="print-hide print:hidden">
                <TopCoolDownBanner
                    events=synthesized_events.into()
                    asrm_score=asrm_score.into()
                    sleep_hours=parsed_sleep_hours.into()
                    on_open=open_cooldown_plan
                />
            </div>

            <div class="print-hide print:hidden mb-6">
                <PlainLanguageGlossary topic=GlossaryTopic::MentalHealth />
            </div>

            // Mental Health KPI Strip (purely mental health; zero CGM / glucose metrics)
            <div
                class="print-hide print:hidden"
                class:hidden=move || {
                    !(layout_prefs.get().show_kpi_strip
                        && matches!(
                            active_tab.get(),
                            MentalHealthTab::Overview | MentalHealthTab::All
                        ))
                }
            >
                {move || {
                    let current_checkins = checkins.get();
                    let latest = current_checkins.last();
                    let latest_phq9 = current_checkins.iter().rev().find_map(|c| c.phq9);
                    let latest_gad7 = current_checkins.iter().rev().find_map(|c| c.gad7);
                    let current_asrm = asrm_score.get();
                    let sleep_h = parsed_sleep_hours.get();

                    view! {
                        <div class="mb-8 grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
                            <MetricCard
                                label="Mood & Depression (PHQ-9)"
                                value=latest_phq9.map(|v| format!("{v} / 27")).unwrap_or_else(|| "-".into())
                                detail=latest_phq9.map(|v| classify_phq9(v).label().to_string()).unwrap_or_else(|| "Unscored".into())
                                accent="text-violet-300"
                                tip_term="PHQ-9 (Mood & Depression)"
                                tip_text="9-question mood & depression self-check (0–27): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–19 Moderately Severe · 20–27 Severe."
                            />
                            <MetricCard
                                label="Anxiety Check (GAD-7)"
                                value=latest_gad7.map(|v| format!("{v} / 21")).unwrap_or_else(|| "-".into())
                                detail=latest_gad7.map(|v| classify_gad7(v).label().to_string()).unwrap_or_else(|| "Unscored".into())
                                accent="text-rose-300"
                                tip_term="GAD-7 (Anxiety)"
                                tip_text="7-question anxiety self-check (0–21): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–21 Severe."
                            />
                            <MetricCard
                                label="Elevated Energy (ASRM)"
                                value=current_asrm.map(|v| format!("{v} / 20")).unwrap_or_else(|| "-".into())
                                detail=current_asrm.map(|v| classify_asrm(v).label().to_string()).unwrap_or_else(|| "Unscored".into())
                                accent="text-amber-300"
                                tip_term="ASRM (Elevated Energy & Mood)"
                                tip_text="Altman Self-Rating Mania Scale (0–20): scores of 6 or higher suggest elevated energy or racing thoughts worth discussing with your care team."
                            />
                            <MetricCard
                                label="Mood · Anxiety · Energy"
                                value=latest.map(|c| format!("{} · {} · {}", c.mood, c.anxiety, c.energy)).unwrap_or_else(|| "-".into())
                                detail=latest.map(|c| format!("Logged {}", c.recorded_at)).unwrap_or_else(|| "No check-ins yet".into())
                                accent="text-emerald-300"
                                tip_term="Daily Check-In"
                                tip_text="Self-rated 1–10 mood, anxiety, and energy snapshot from your latest on-device check-in."
                            />
                            <MetricCard
                                label="Sleep & Check-Ins"
                                value=format!("{sleep_h:.1} h")
                                detail=format!("{} check-in(s) stored locally", current_checkins.len())
                                accent="text-cyan-300"
                                tip_term="Sleep & Check-In History"
                                tip_text="Recent sleep hours paired with total on-device check-ins ready for your visit summary."
                            />
                        </div>
                    }
                }}
            </div>

            // Overview tab: Guided Self-Diagnostics + PHQ-9 & GAD-7 Trajectory + Calm Diabetes pointer
            <div
                class="print-hide print:hidden"
                class:hidden=move || {
                    !matches!(
                        active_tab.get(),
                        MentalHealthTab::Overview | MentalHealthTab::All
                    )
                }
            >
                <div class="mb-8">
                    <crate::mental_health_diagnostics::GuidedSelfDiagnosticsSection
                        checkins=checkins
                        asrm_score=asrm_score
                        cadence_summary=Signal::derive(move || {
                            summarize_episode_cadence(
                                &synthesized_events.get(),
                                asrm_score.get(),
                                parsed_sleep_hours.get(),
                            )
                        })
                        support_card=support_card
                        on_open_safety_plan=Callback::new(move |()| {
                            active_tab.set(MentalHealthTab::CareBrief);
                        })
                        vault_status=vault_status
                        vault_notice=vault_notice
                        vault_wipe_epoch=vault_wipe_epoch
                    />
                </div>

                <section class="mb-8 rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                    <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
                        <div>
                            <h2 class="flex items-center text-lg font-semibold text-white">
                                <span>"Mood & Anxiety Score History Over Time (PHQ-9 & GAD-7)"</span>
                                <InfoTip
                                    term="PHQ-9 & GAD-7"
                                    text="Trusted symptom self-check scores over time: 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–19 Moderately Severe (PHQ-9) · 20–27 / 15–21 Severe."
                                />
                            </h2>
                            <p class="text-sm text-slate-400">
                                "Multi-week mood & depression (PHQ-9, 0–27) and anxiety (GAD-7, 0–21) scores. Lower scores mean milder symptoms; dashed lines mark Mild (5) and Moderate (10) levels."
                            </p>
                        </div>
                        <div class="flex flex-wrap gap-4 text-xs text-slate-300">
                            <span class="flex items-center gap-1.5">
                                <span class="inline-block h-2.5 w-2.5 rounded-full bg-violet-400"></span>
                                "PHQ-9 (0–27)"
                            </span>
                            <span class="flex items-center gap-1.5">
                                <span class="inline-block h-2.5 w-2.5 rounded-full bg-rose-400"></span>
                                "GAD-7 (0–21)"
                            </span>
                        </div>
                    </div>
                    {move || {
                        let is_personal = user_added_checkins.get();
                        let current_checkins = checkins.get();
                        let has_longitudinal_checkins = current_checkins
                            .iter()
                            .filter(|c| c.phq9.is_some() || c.gad7.is_some())
                            .count()
                            >= 2;
                        let baseline = if is_personal || has_longitudinal_checkins {
                            Vec::new()
                        } else {
                            sample_assessment_history()
                        };
                        let series = build_assessment_series(&baseline, &current_checkins);
                        if series.is_empty() {
                            view! {
                                <p class="rounded-xl border border-white/10 bg-slate-950/60 p-4 text-xs text-slate-300">
                                    "No personal PHQ-9 or GAD-7 scores logged yet. Log a check-in with an optional PHQ-9 (0–27) or GAD-7 (0–21) score to start your trend."
                                </p>
                            }.into_any()
                        } else {
                            view! { <Phq9Gad7TrendChart series=series /> }.into_any()
                        }
                    }}
                </section>

                // Calm pointer confirming uncluttered separate pages with default-linked on-device tracking
                <section class="mb-8 flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-cyan-400/20 bg-cyan-500/[0.04] px-5 py-4">
                    <div class="max-w-2xl space-y-1">
                        <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                            "Uncluttered Views · Linked On-Device Tracking"
                        </p>
                        <p class="text-xs leading-relaxed text-slate-300">
                            "Mental Health and Diabetes live on separate pages so neither screen feels overloaded, while your on-device mood, anxiety, and sleep check-ins stay linked by default with your Diabetes & Blood Sugar Panel for combined 3D/2D trends (unlink anytime, and Health Passport sharing stays independently controlled per clinician)."
                        </p>
                    </div>
                    <A
                        href="/clinical/diabetes"
                        attr:class="inline-flex min-h-[38px] shrink-0 items-center rounded-full border border-cyan-400/35 bg-cyan-500/15 px-4 py-1.5 text-xs font-semibold text-cyan-100 transition hover:bg-cyan-500/25"
                    >
                        "View Combined Glucose + Mood →"
                    </A>
                </section>
            </div>

            // Check-In Logger & Pure Mental Health Check-In Log
            <div
                class="print-hide print:hidden"
                class:hidden=move || {
                    !matches!(
                        active_tab.get(),
                        MentalHealthTab::LogImport | MentalHealthTab::All
                    )
                }
            >
                <div class="mb-8 grid gap-6 lg:grid-cols-2">
                    <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                        <h2 class="mb-1 text-lg font-semibold text-white">
                            {move || t(locale.get(), Msg::MhLogCheckInHeading)}
                        </h2>
                        <p class="mb-4 text-sm text-slate-400">
                            "Log mood, anxiety, energy, sleep, and optional PHQ-9 / GAD-7 scores privately on your device."
                        </p>
                        <form on:submit=submit_checkin class="space-y-4">
                            <div class="grid grid-cols-3 gap-3">
                                <label class="block text-xs text-slate-300">
                                    {move || format!("Mood: {}/10", mood_input.get())}
                                    <input
                                        type="range"
                                        min="1"
                                        max="10"
                                        prop:value=move || mood_input.get().to_string()
                                        on:input=move |ev| {
                                            if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                mood_input.set(v);
                                            }
                                        }
                                        class="mt-1 w-full accent-emerald-400"
                                    />
                                </label>
                                <label class="block text-xs text-slate-300">
                                    {move || format!("Anxiety: {}/10", anxiety_input.get())}
                                    <input
                                        type="range"
                                        min="1"
                                        max="10"
                                        prop:value=move || anxiety_input.get().to_string()
                                        on:input=move |ev| {
                                            if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                anxiety_input.set(v);
                                            }
                                        }
                                        class="mt-1 w-full accent-rose-400"
                                    />
                                </label>
                                <label class="block text-xs text-slate-300">
                                    {move || format!("Energy: {}/10", energy_input.get())}
                                    <input
                                        type="range"
                                        min="1"
                                        max="10"
                                        prop:value=move || energy_input.get().to_string()
                                        on:input=move |ev| {
                                            if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                energy_input.set(v);
                                            }
                                        }
                                        class="mt-1 w-full accent-cyan-400"
                                    />
                                </label>
                            </div>
                            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                <label class="block text-xs text-slate-300">
                                    "Check-in date & time (local)"
                                    <input
                                        type="datetime-local"
                                        prop:value=move || checkin_datetime.get()
                                        on:input=move |ev| checkin_datetime.set(event_target_value(&ev))
                                        class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-sm text-white"
                                    />
                                </label>
                                <label class="block text-xs text-slate-300">
                                    "Sleep (hrs, 0–24)"
                                    <input
                                        type="number"
                                        step="0.5"
                                        min="0"
                                        max="24"
                                        prop:value=move || sleep_input.get()
                                        on:input=move |ev| sleep_input.set(event_target_value(&ev))
                                        class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-sm text-white"
                                    />
                                </label>
                                <label class="block text-xs text-slate-300">
                                    <span class="inline-flex items-center">
                                        "Mood & Depression: PHQ-9 (0–27, optional)"
                                        <InfoTip
                                            term="PHQ-9"
                                            text="9-question mood & depression self-check (0–27): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–19 Moderately Severe · 20–27 Severe."
                                        />
                                    </span>
                                    <input
                                        type="number"
                                        min="0"
                                        max="27"
                                        placeholder="0–27 (optional)"
                                        prop:value=move || phq9_input.get()
                                        on:input=move |ev| phq9_input.set(event_target_value(&ev))
                                        class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-sm text-white"
                                    />
                                </label>
                                <label class="block text-xs text-slate-300">
                                    <span class="inline-flex items-center">
                                        "Anxiety: GAD-7 (0–21, optional)"
                                        <InfoTip
                                            term="GAD-7"
                                            text="7-question anxiety self-check (0–21): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–21 Severe."
                                        />
                                    </span>
                                    <input
                                        type="number"
                                        min="0"
                                        max="21"
                                        placeholder="0–21 (optional)"
                                        prop:value=move || gad7_input.get()
                                        on:input=move |ev| gad7_input.set(event_target_value(&ev))
                                        class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-sm text-white"
                                    />
                                </label>
                            </div>
                            <label class="block text-xs text-slate-300">
                                "Context note (stressor, sleep disruption, walk, therapy, medication)"
                                <input
                                    type="text"
                                    placeholder="e.g., Restless sleep after busy week; felt calmer after evening walk"
                                    prop:value=move || note_input.get()
                                    on:input=move |ev| note_input.set(event_target_value(&ev))
                                    class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-3 py-2 text-sm text-white placeholder:text-slate-500"
                                />
                            </label>
                            {move || form_error.get().map(|err| view! {
                                <p role="alert" class="rounded-lg border border-rose-400/35 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
                                    {err}
                                </p>
                            })}
                            <div class="flex flex-wrap items-center justify-between gap-3">
                                <button
                                    type="submit"
                                    class="min-h-[40px] rounded-full bg-emerald-500 px-4 py-2 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400"
                                >
                                    {move || t(locale.get(), Msg::MhAddCheckIn)}
                                </button>
                                {move || form_status.get().map(|msg| view! {
                                    <span role="status" aria-live="polite" class="text-xs text-emerald-300">
                                        {msg}
                                    </span>
                                })}
                            </div>
                        </form>
                    </section>

                    // Mental Health Check-In Log (pure mental health; zero glucose columns)
                    <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                        <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
                            <div>
                                <h2 class="mb-1 text-lg font-semibold text-white">
                                    "Mental Health Check-In History"
                                </h2>
                                <p class="text-sm text-slate-400">
                                    "Stored locally on your device for your psychiatrist or therapist visit brief."
                                </p>
                            </div>
                            {move || {
                                let list = checkins.get();
                                let href = csv_data_uri(&export_mental_health_checkins_csv(&list));
                                view! {
                                    <a
                                        href=href
                                        download="curie-mental-health-checkins.csv"
                                        class="inline-flex items-center gap-1.5 rounded-full border border-white/15 px-4 py-2 text-xs font-medium text-slate-200 transition hover:bg-white/5"
                                    >
                                        {move || t(locale.get(), Msg::MhDownloadCsv)}
                                    </a>
                                }
                            }}
                        </div>
                        <div class="overflow-x-auto">
                            <table class="w-full min-w-[480px] border-collapse text-start text-sm">
                                <thead>
                                    <tr class="border-b border-white/10 text-xs uppercase tracking-wider text-slate-400">
                                        <th class="py-2 pe-3">"Time"</th>
                                        <th class="py-2 pe-3">"Mood · Anx · Eng"</th>
                                        <th class="py-2 pe-3">"Sleep"</th>
                                        <th class="py-2 pe-3">"PHQ-9 / GAD-7"</th>
                                        <th class="py-2">"Context"</th>
                                    </tr>
                                </thead>
                                <tbody class="divide-y divide-white/5 text-slate-200">
                                    {move || {
                                        let list = checkins.get();
                                        if list.is_empty() {
                                            return view! {
                                                <tr>
                                                    <td colspan="5" class="py-4 text-xs text-slate-400">
                                                        "No mental health check-ins logged yet."
                                                    </td>
                                                </tr>
                                            }.into_any();
                                        }
                                        list.into_iter().rev().take(12).map(|row| {
                                            let scores = format!(
                                                "{} / {}",
                                                row.phq9.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                                                row.gad7.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                                            );
                                            view! {
                                                <tr>
                                                    <td class="py-2.5 pe-3 whitespace-nowrap font-mono text-xs text-slate-300">{row.recorded_at}</td>
                                                    <td class="py-2.5 pe-3 whitespace-nowrap text-xs">{format!("{}/10 · {}/10 · {}/10", row.mood, row.anxiety, row.energy)}</td>
                                                    <td class="py-2.5 pe-3 whitespace-nowrap font-mono text-xs text-cyan-300">{format!("{:.1}h", row.sleep_hours)}</td>
                                                    <td class="py-2.5 pe-3 whitespace-nowrap font-mono text-xs text-violet-300">{scores}</td>
                                                    <td class="py-2.5 text-xs text-slate-300">{row.note}</td>
                                                </tr>
                                            }
                                        }).collect_view().into_any()
                                    }}
                                </tbody>
                            </table>
                        </div>
                    </section>
                </div>
            </div>

            // Local-first Opt-In Multi-Platform Synthesizer, Actogram & Cool-Down Plan (Care & Brief tab)
            <div
                class="print-hide print:hidden"
                class:hidden=move || {
                    !matches!(
                        active_tab.get(),
                        MentalHealthTab::CareBrief | MentalHealthTab::All
                    )
                }
            >
                <EpisodeActivationSection
                    events=activity_events
                    consent=platform_consent
                    asrm_score=asrm_score
                    sleep_hours=parsed_sleep_hours.into()
                    highlight_cooldown=cooldown_highlighted
                />
            </div>

            // On-Device Personal Crisis & Support Card + 1-Page Printable Mental Health Visit Brief
            // Passes `None` for CGM summary/analytics so CGM is never automatically bundled here.
            <div class=move || {
                if layout_prefs.get().show_support_brief
                    && matches!(
                        active_tab.get(),
                        MentalHealthTab::CareBrief | MentalHealthTab::All
                    )
                {
                    "block"
                } else {
                    "hidden print:block"
                }
            }>
                <SupportAndClinicianBriefSection
                    glucose_summary=Signal::derive(|| None)
                    analytics=Signal::derive(|| None)
                    checkins=checkins.into()
                    cadence_summary=Signal::derive(move || {
                        summarize_episode_cadence(
                            &synthesized_events.get(),
                            asrm_score.get(),
                            parsed_sleep_hours.get(),
                        )
                    })
                    asrm_score=asrm_score.into()
                    sleep_hours=parsed_sleep_hours.into()
                    external_card=support_card
                />
            </div>

            // SAMHSA Recovery & Mental Health Facility Finder (Find Recovery Care tab)
            <div
                class="print-hide print:hidden"
                class:hidden=move || {
                    !(layout_prefs.get().show_recovery_search
                        && matches!(
                            active_tab.get(),
                            MentalHealthTab::Recovery | MentalHealthTab::All
                        ))
                }
            >
                <RecoverySearchSection
                    on_save_care_team=on_save_care_team
                    active=recovery_search_active
                    initial_search=location.search.get_untracked()
                />
            </div>

            {move || {
                let prefs = layout_prefs.get();
                (active_tab.get() == MentalHealthTab::Recovery && !prefs.show_recovery_search)
                    .then(|| {
                        view! {
                            <div class="print-hide print:hidden mb-8 rounded-2xl border border-white/10 bg-slate-900/70 p-5 text-xs text-slate-300 flex flex-wrap items-center justify-between gap-3">
                                <span>"Recovery Care Finder is hidden in your saved layout."</span>
                                <button
                                    type="button"
                                    on:click=move |_| layout_open.set(true)
                                    class="min-h-[36px] rounded-full border border-violet-400/40 bg-violet-500/15 px-3.5 py-1 font-semibold text-violet-200 hover:bg-violet-500/25"
                                >
                                    "Customize Layout"
                                </button>
                            </div>
                        }
                    })
            }}
        </div>

        <Footer />
    }
}

#[component]
pub(crate) fn MetricCard(
    label: &'static str,
    value: String,
    detail: String,
    accent: &'static str,
    tip_term: &'static str,
    tip_text: &'static str,
) -> impl IntoView {
    view! {
        <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-4">
            <p class="flex items-center text-xs font-medium text-slate-400">
                <span>{label}</span>
                <InfoTip term=tip_term text=tip_text />
            </p>
            <p class=format!("mt-1 text-2xl font-bold tracking-tight {accent}")>{value}</p>
            <p class="mt-1 text-xs text-slate-400">{detail}</p>
        </div>
    }
}

#[component]
pub(crate) fn ImportValidationPanel(diagnostics: GlucoseImportDiagnostics) -> impl IntoView {
    let format_label = diagnostics.format.label();
    let span_text = if diagnostics.span_hours >= 48.0 {
        format!("{:.1}d", diagnostics.span_hours / 24.0)
    } else {
        format!("{:.1}h", diagnostics.span_hours)
    };
    let cadence_text = diagnostics
        .median_interval_minutes
        .map(|m| format!("{m:.1} min"))
        .unwrap_or_else(|| "-".to_string());
    let range_text = match (&diagnostics.first_timestamp, &diagnostics.last_timestamp) {
        (Some(first), Some(last)) => format!("{first} → {last}"),
        _ => "-".to_string(),
    };
    let sources_text = if diagnostics.detected_sources.is_empty() {
        None
    } else {
        Some(diagnostics.detected_sources.join(", "))
    };
    let warnings = diagnostics.sample_warnings;
    let checks = diagnostics.checks;

    view! {
        <div class="mt-4 rounded-xl border border-white/10 bg-slate-950/70 p-3.5 space-y-2.5 text-xs">
            <div class="flex flex-wrap items-center justify-between gap-2">
                <span class="font-semibold text-white">"Import Validation Report"</span>
                <span class="rounded-full border border-cyan-400/25 bg-cyan-500/10 px-2 py-0.5 text-[10px] font-medium text-cyan-200">
                    {format_label}
                </span>
            </div>
            <div class="grid grid-cols-2 gap-2 text-[11px] sm:grid-cols-4">
                <div class="rounded-lg border border-white/5 bg-slate-900/70 px-2.5 py-1.5">
                    <p class="text-slate-400">"Parsed"</p>
                    <p class="font-mono font-semibold text-white">{diagnostics.parsed_readings}</p>
                </div>
                <div class="rounded-lg border border-white/5 bg-slate-900/70 px-2.5 py-1.5">
                    <p class="text-slate-400">"Span"</p>
                    <p class="font-mono font-semibold text-cyan-200">{span_text}</p>
                </div>
                <div class="rounded-lg border border-white/5 bg-slate-900/70 px-2.5 py-1.5">
                    <p class="text-slate-400">"Cadence"</p>
                    <p class="font-mono font-semibold text-emerald-200">{cadence_text}</p>
                </div>
                <div class="rounded-lg border border-white/5 bg-slate-900/70 px-2.5 py-1.5">
                    <p class="text-slate-400">"Capped / OOR / Skipped"</p>
                    <p class="font-mono font-semibold text-amber-200">
                        {format!(
                            "{} / {} / {}",
                            diagnostics.bounded_sentinels,
                            diagnostics.out_of_range_rows,
                            diagnostics.skipped_invalid_rows
                        )}
                    </p>
                </div>
            </div>
            <p class="font-mono text-[10px] text-slate-400 break-all">{range_text}</p>
            {sources_text.map(|s| view! {
                <p class="text-[11px] text-slate-300">
                    <span class="text-slate-400">"Detected source(s): "</span>
                    <span class="font-mono text-cyan-200">{s}</span>
                </p>
            })}
            <ul class="space-y-1.5">
                {checks.into_iter().map(|chk| {
                    let (badge_cls, badge_txt) = match chk.level {
                        ValidationLevel::Pass => (
                            "bg-emerald-500/15 text-emerald-300 border-emerald-400/25",
                            "PASS",
                        ),
                        ValidationLevel::Warn => (
                            "bg-amber-500/15 text-amber-300 border-amber-400/25",
                            "WARN",
                        ),
                        ValidationLevel::Info => (
                            "bg-cyan-500/15 text-cyan-200 border-cyan-400/25",
                            "INFO",
                        ),
                    };
                    view! {
                        <li class="flex items-start gap-2 text-[11px] text-slate-300">
                            <span class=format!("mt-0.5 shrink-0 rounded border px-1.5 py-0.5 font-mono text-[9px] font-semibold {badge_cls}")>
                                {badge_txt}
                            </span>
                            <span>
                                <strong class="text-slate-100">{chk.name}": "</strong>
                                {chk.detail}
                            </span>
                        </li>
                    }
                }).collect_view()}
            </ul>
            {(!warnings.is_empty()).then(|| view! {
                <div class="rounded-lg border border-amber-400/25 bg-amber-500/10 p-2 text-[11px] text-amber-200 space-y-0.5">
                    <p class="font-semibold">"Sample row notices:"</p>
                    {warnings.into_iter().map(|w| view! { <p class="font-mono text-[10px]">{w}</p> }).collect_view()}
                </div>
            })}
        </div>
    }
}

fn select_svg_floor_cap_markers(
    readings: &[LingoReading],
    max_markers: usize,
) -> Vec<LingoReading> {
    if readings.is_empty() || max_markers == 0 {
        return Vec::new();
    }
    const GAP_BREAK_HOURS: f64 = 1.5;
    let mut reps: Vec<usize> = Vec::new();
    let mut active_start: Option<usize> = None;
    let mut prev_idx: usize = 0;

    for (idx, r) in readings.iter().enumerate() {
        if r.bound.is_floor_capped() {
            match active_start {
                None => {
                    active_start = Some(idx);
                    prev_idx = idx;
                }
                Some(start) => {
                    if (r.hour_offset - readings[prev_idx].hour_offset).abs() > GAP_BREAK_HOURS {
                        reps.push(start + (prev_idx - start) / 2);
                        active_start = Some(idx);
                    }
                    prev_idx = idx;
                }
            }
        } else if let Some(start) = active_start.take() {
            reps.push(start + (prev_idx - start) / 2);
        }
    }
    if let Some(start) = active_start {
        reps.push(start + (prev_idx - start) / 2);
    }

    if reps.len() > max_markers {
        let step = reps.len() as f64 / max_markers as f64;
        reps = (0..max_markers)
            .map(|i| reps[((i as f64 * step).floor() as usize).min(reps.len() - 1)])
            .collect();
    }

    reps.into_iter().map(|i| readings[i].clone()).collect()
}

/// The timeline's x-axis words at its start, middle and end (`0`, `max_hour / 2`, `max_hour`), each
/// saying the time at that very point: the local date across two days or more, the local date and
/// clock time across less, or the elapsed time when the first reading's timestamp doesn't parse.
fn timeline_x_axis_labels(readings: &[LingoReading], max_hour: f64) -> [String; 3] {
    let start = readings.first().and_then(|r| {
        let parsed = parse_timestamp(&r.timestamp, None)?;
        let minute = extract_local_minute(&r.timestamp, parsed.utc_minutes);
        let local =
            parsed
                .local_date
                .and_hms_opt(u32::from(parsed.local_hour), u32::from(minute), 0)?;
        Some(local - chrono::TimeDelta::minutes((r.hour_offset * 60.0).round() as i64))
    });
    [0.0, 0.5, 1.0].map(|share| {
        let hour = share * max_hour;
        match start {
            Some(start) => {
                let at = start + chrono::TimeDelta::minutes((hour * 60.0).round() as i64);
                if max_hour >= 48.0 {
                    at.date().to_string()
                } else {
                    at.format("%m-%d %H:%M").to_string()
                }
            }
            None if max_hour >= 72.0 => format!("{:.1}d", hour / 24.0),
            None => format!("{hour:.0}h"),
        }
    })
}

fn svg_glucose_point_color(r: &LingoReading, target_low: f64, target_high: f64) -> &'static str {
    if r.bound.is_floor_capped() {
        "#f43f5e"
    } else if r.bound.is_ceiling_capped() {
        "#f97316"
    } else if r.glucose_mg_dl < target_low {
        ROSE
    } else if r.glucose_mg_dl > target_high {
        AMBER
    } else {
        CYAN
    }
}

fn svg_glucose_pair_color(
    a: &LingoReading,
    b: &LingoReading,
    target_low: f64,
    target_high: f64,
) -> &'static str {
    if a.bound.is_floor_capped() || b.bound.is_floor_capped() {
        "#f43f5e"
    } else if a.bound.is_ceiling_capped() || b.bound.is_ceiling_capped() {
        "#f97316"
    } else if a.glucose_mg_dl < target_low || b.glucose_mg_dl < target_low {
        ROSE
    } else if a.glucose_mg_dl > target_high || b.glucose_mg_dl > target_high {
        AMBER
    } else {
        CYAN
    }
}

#[component]
pub(crate) fn LingoMoodTimelineChart(
    readings: Vec<LingoReading>,
    checkins: Vec<MentalHealthCheckIn>,
    #[prop(default = 70.0)] target_low_mg_dl: f64,
    #[prop(default = 140.0)] target_high_mg_dl: f64,
    #[prop(optional)] monitor_name: Option<String>,
    #[prop(default = MeasurementMethod::InterstitialCgm)] measurement_method: MeasurementMethod,
) -> impl IntoView {
    let mut target_low = if target_low_mg_dl.is_finite() {
        target_low_mg_dl
    } else {
        70.0
    };
    let mut target_high = if target_high_mg_dl.is_finite() {
        target_high_mg_dl
    } else {
        140.0
    };
    if target_low > target_high {
        std::mem::swap(&mut target_low, &mut target_high);
    }
    target_low = target_low.clamp(45.0, 340.0);
    target_high = target_high.clamp(55.0, 350.0);
    if target_high - target_low < 10.0 {
        target_high = (target_low + 10.0).min(350.0);
        target_low = target_low.min(target_high - 10.0);
    }

    let width = 760.0_f64;
    let height = 240.0_f64;
    let pad_l = 48.0_f64;
    let pad_r = 24.0_f64;
    let pad_t = 18.0_f64;
    let pad_b = 30.0_f64;
    let plot_w = width - pad_l - pad_r;
    let plot_h = height - pad_t - pad_b;

    let max_hour = timeline_hour_span(&readings, &checkins);
    let (min_g, max_g) = glucose_axis_domain(readings.iter().map(|r| r.glucose_mg_dl).chain([
        target_low,
        target_high,
        180.0,
    ]));

    let x_for = |h: f64| pad_l + (h / max_hour) * plot_w;
    let y_for_g = |g: f64| {
        let clamped = g.clamp(min_g, max_g);
        pad_t + plot_h - ((clamped - min_g) / (max_g - min_g)) * plot_h
    };
    let y_for_score = |score: u8| {
        let norm = (f64::from(score.clamp(1, 10)) - 1.0) / 9.0;
        pad_t + plot_h - norm * plot_h
    };

    const MIN_Y_LABEL_GAP: f64 = 13.0;
    let band_top = y_for_g(target_high);
    let band_bottom = y_for_g(target_low);
    let band_mid = (band_top + band_bottom) * 0.5;
    let band_h = (band_bottom - band_top).max(1.0);
    let y_180 = y_for_g(180.0);
    let show_180_ref = (target_high - 180.0).abs() > 0.5;
    let show_low_label = (band_bottom - band_top).abs() >= MIN_Y_LABEL_GAP;
    let mut labelled: Vec<f64> = if show_low_label {
        vec![band_top, band_bottom]
    } else {
        vec![band_mid]
    };
    let show_180_label = show_180_ref
        && labelled
            .iter()
            .all(|&l| (y_180 - l).abs() >= MIN_Y_LABEL_GAP);
    if show_180_label {
        labelled.push(y_180);
    }
    let grid_ticks: Vec<(f64, f64)> = glucose_axis_ticks((min_g, max_g))
        .into_iter()
        .map(|g| (g, y_for_g(g)))
        .filter(|&(_, y)| labelled.iter().all(|&l| (y - l).abs() >= MIN_Y_LABEL_GAP))
        .collect();

    let segments = downsample_segments_for_chart(&readings, 360, DEFAULT_CHART_GAP_HOURS);
    let spike_peaks = select_notable_spike_peaks_above(&readings, target_high, 36);
    let floor_caps = select_svg_floor_cap_markers(&readings, 24);
    let [x_left, x_mid, x_right] = timeline_x_axis_labels(&readings, max_hour);

    // Sample up to 48 time-distributed points from the rendered segments (never biased by dense
    // raw-array clusters) so sparse post-gap sections remain inspectable via hover/focus/tap.
    let rendered_flat: Vec<LingoReading> = segments.iter().flatten().cloned().collect();
    let inspect_points: Vec<LingoReading> = if rendered_flat.len() <= 48 {
        rendered_flat
    } else {
        let step = (rendered_flat.len() - 1) as f64 / 47.0;
        (0..48)
            .map(|i| {
                rendered_flat[((i as f64 * step).round() as usize).min(rendered_flat.len() - 1)]
                    .clone()
            })
            .collect()
    };

    // Split each continuous segment into contiguous state-colored polylines (matching 3D view).
    let mut colored_polylines: Vec<(&'static str, String)> = Vec::new();
    for seg in segments.iter().filter(|s| s.len() >= 2) {
        let mut run_color: Option<&'static str> = None;
        let mut run_pts: Vec<String> = Vec::new();
        for pair in seg.windows(2) {
            let color = svg_glucose_pair_color(&pair[0], &pair[1], target_low, target_high);
            let p0 = format!(
                "{:.1},{:.1}",
                x_for(pair[0].hour_offset),
                y_for_g(pair[0].glucose_mg_dl)
            );
            let p1 = format!(
                "{:.1},{:.1}",
                x_for(pair[1].hour_offset),
                y_for_g(pair[1].glucose_mg_dl)
            );
            if run_color == Some(color) {
                run_pts.push(p1);
            } else {
                if let Some(prev_col) = run_color.replace(color) {
                    if run_pts.len() >= 2 {
                        colored_polylines.push((prev_col, run_pts.join(" ")));
                    }
                }
                run_pts = vec![p0, p1];
            }
        }
        if let Some(col) = run_color {
            if run_pts.len() >= 2 {
                colored_polylines.push((col, run_pts.join(" ")));
            }
        }
    }

    let is_bgm = measurement_method == MeasurementMethod::CapillaryBgm;
    let bgm_guide_points: Option<String> =
        (is_bgm && segments.iter().map(Vec::len).sum::<usize>() >= 2).then(|| {
            segments
                .iter()
                .flatten()
                .map(|r| {
                    format!(
                        "{:.1},{:.1}",
                        x_for(r.hour_offset),
                        y_for_g(r.glucose_mg_dl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        });
    let isolated_radius = if is_bgm { 4.0 } else { 3.0 };
    let isolated_points: Vec<(f64, f64, &'static str)> = segments
        .iter()
        .filter(|seg| seg.len() == 1)
        .map(|seg| {
            let r = &seg[0];
            (
                x_for(r.hour_offset),
                y_for_g(r.glucose_mg_dl),
                svg_glucose_point_color(r, target_low, target_high),
            )
        })
        .collect();

    let selected_point = RwSignal::new(Option::<(f64, f64, String)>::None);
    let chart_aria_label = format!(
        "{} continuous glucose monitoring and mental health check-in timeline",
        monitor_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Continuous glucose")
    );

    view! {
        <div class="space-y-2.5">
            <svg
                viewBox="0 0 760 240"
                class="w-full"
                role="img"
                aria-label=chart_aria_label
            >
                // Round value gridlines, labelled where they clear the target and 180 labels
                {grid_ticks.into_iter().map(|(g, y)| view! {
                    <line x1=pad_l y1=y x2=width - pad_r y2=y stroke="rgba(148, 163, 184, 0.12)" />
                    <text x="8" y=y + 4.0 fill=SLATE_LIGHT font-size="10">{format!("{g:.0}")}</text>
                }).collect_view()}
                // Configurable target-range shaded metabolic zone
                <rect
                    x=pad_l
                    y=band_top
                    width=plot_w
                    height=band_h
                    fill="rgba(52, 211, 153, 0.10)"
                />
                // Clinical 180 mg/dL hyperglycemia reference line (shown whenever target_high != 180)
                {show_180_ref.then(|| view! {
                    <line x1=pad_l y1=y_180 x2=width - pad_r y2=y_180 stroke="rgba(251, 191, 36, 0.45)" stroke-dasharray="4 4" />
                })}
                <line x1=pad_l y1=band_top x2=width - pad_r y2=band_top stroke="rgba(52, 211, 153, 0.35)" stroke-dasharray="4 4" />
                <line x1=pad_l y1=band_bottom x2=width - pad_r y2=band_bottom stroke="rgba(52, 211, 153, 0.35)" stroke-dasharray="4 4" />

                // Y-axis labels
                {show_180_label.then(|| view! {
                    <text x="8" y=y_180 + 4.0 fill=AMBER font-size="10">"180"</text>
                })}
                {if show_low_label {
                    view! {
                        <>
                            <text x="8" y=band_top + 4.0 fill=SLATE_LIGHT font-size="10">{format!("{target_high:.0}")}</text>
                            <text x="8" y=band_bottom + 4.0 fill=SLATE_LIGHT font-size="10">{format!("{target_low:.0}")}</text>
                        </>
                    }.into_any()
                } else {
                    view! {
                        <text x="4" y=band_mid + 4.0 fill=SLATE_LIGHT font-size="9">{format!("{target_low:.0}–{target_high:.0}")}</text>
                    }.into_any()
                }}

                // Subtle dashed guide for discrete capillary fingerstick BGM readings
                {bgm_guide_points.map(|pts| view! {
                    <polyline
                        fill="none"
                        stroke="rgba(34, 211, 238, 0.35)"
                        stroke-width="1.5"
                        stroke-dasharray="3 4"
                        points=pts
                    />
                })}

                // Gap-aware, state-colored glucose segments (never bridged across >2h sensor gaps)
                {colored_polylines.into_iter().map(|(color, pts)| view! {
                    <polyline
                        fill="none"
                        stroke=color
                        stroke-width="2.5"
                        stroke-linejoin="round"
                        stroke-linecap="round"
                        points=pts
                    />
                }).collect_view()}
                {isolated_points.into_iter().map(|(cx, cy, color)| view! {
                    <circle cx=cx cy=cy r=isolated_radius fill=color stroke="#0f172a" stroke-width="1.0" />
                }).collect_view()}

                // Visual hover/focus/tap crosshair & highlight ring
                {move || selected_point.get().map(|(sx, sy, _)| view! {
                    <g data-timeline-crosshair="true" pointer-events="none">
                        <line
                            x1=sx
                            y1=pad_t
                            x2=sx
                            y2=height - pad_b
                            stroke="rgba(34, 211, 238, 0.50)"
                            stroke-width="1.2"
                            stroke-dasharray="3 3"
                        />
                        <circle
                            cx=sx
                            cy=sy
                            r="6.5"
                            fill="none"
                            stroke=CYAN
                            stroke-width="2"
                        />
                    </g>
                })}

                // Sampled invisible hit targets along the glucose trace for hover/tap/keyboard inspection
                {inspect_points.into_iter().map(|r| {
                    let cx = x_for(r.hour_offset);
                    let cy = y_for_g(r.glucose_mg_dl);
                    let val_label = if r.bound.is_ceiling_capped() {
                        format!("≥{:.0} mg/dL (sensor ceiling)", r.glucose_mg_dl)
                    } else if r.bound.is_floor_capped() {
                        format!("≤{:.0} mg/dL (sensor floor)", r.glucose_mg_dl)
                    } else {
                        format!("{:.0} mg/dL", r.glucose_mg_dl)
                    };
                    let tip = format!("{} · Glucose: {val_label}", r.timestamp);
                    let t1 = tip.clone();
                    let t2 = tip.clone();
                    let t3 = tip.clone();
                    view! {
                        <g
                            tabindex="0"
                            role="button"
                            aria-label=tip.clone()
                            class="cursor-pointer focus:outline-none"
                            on:mouseenter=move |_| selected_point.set(Some((cx, cy, t1.clone())))
                            on:focus=move |_| selected_point.set(Some((cx, cy, t2.clone())))
                            on:click=move |_| selected_point.set(Some((cx, cy, t3.clone())))
                        >
                            <title>{tip.clone()}</title>
                            <circle cx=cx cy=cy r="9" fill="transparent" />
                        </g>
                    }
                }).collect_view()}

                // Spike markers (> target_high local peaks; ceiling-capped readings styled distinctly in orange-red)
                {spike_peaks.into_iter().map(|r| {
                    let cx = x_for(r.hour_offset);
                    let cy = y_for_g(r.glucose_mg_dl);
                    let tip = if r.bound.is_ceiling_capped() {
                        format!("{} · Ceiling-capped peak ≥{:.0} mg/dL", r.timestamp, r.glucose_mg_dl)
                    } else {
                        format!("{} · Spike peak {:.0} mg/dL", r.timestamp, r.glucose_mg_dl)
                    };
                    let t1 = tip.clone();
                    let t2 = tip.clone();
                    let t3 = tip.clone();
                    if r.bound.is_ceiling_capped() {
                        view! {
                            <g
                                tabindex="0"
                                role="button"
                                aria-label=tip.clone()
                                class="cursor-pointer focus:outline-none"
                                on:mouseenter=move |_| selected_point.set(Some((cx, cy, t1.clone())))
                                on:focus=move |_| selected_point.set(Some((cx, cy, t2.clone())))
                                on:click=move |_| selected_point.set(Some((cx, cy, t3.clone())))
                            >
                                <title>{tip.clone()}</title>
                                <circle cx=cx cy=cy r="5.0" fill="#f97316" stroke="#fff7ed" stroke-width="1.5" />
                            </g>
                        }.into_any()
                    } else {
                        view! {
                            <g
                                tabindex="0"
                                role="button"
                                aria-label=tip.clone()
                                class="cursor-pointer focus:outline-none"
                                on:mouseenter=move |_| selected_point.set(Some((cx, cy, t1.clone())))
                                on:focus=move |_| selected_point.set(Some((cx, cy, t2.clone())))
                                on:click=move |_| selected_point.set(Some((cx, cy, t3.clone())))
                            >
                                <title>{tip.clone()}</title>
                                <circle cx=cx cy=cy r="4.5" fill=AMBER stroke="#0f172a" stroke-width="1.5" />
                            </g>
                        }.into_any()
                    }
                }).collect_view()}

                // Floor-capped markers (<55 / ≤54 mg/dL dips in crimson)
                {floor_caps.into_iter().map(|r| {
                    let cx = x_for(r.hour_offset);
                    let cy = y_for_g(r.glucose_mg_dl);
                    let tip = format!("{} · Floor-capped low ≤{:.0} mg/dL", r.timestamp, r.glucose_mg_dl);
                    let t1 = tip.clone();
                    let t2 = tip.clone();
                    let t3 = tip.clone();
                    view! {
                        <g
                            tabindex="0"
                            role="button"
                            aria-label=tip.clone()
                            class="cursor-pointer focus:outline-none"
                            on:mouseenter=move |_| selected_point.set(Some((cx, cy, t1.clone())))
                            on:focus=move |_| selected_point.set(Some((cx, cy, t2.clone())))
                            on:click=move |_| selected_point.set(Some((cx, cy, t3.clone())))
                        >
                            <title>{tip.clone()}</title>
                            <circle cx=cx cy=cy r="4.5" fill="#f43f5e" stroke="#fff1f2" stroke-width="1.5" />
                        </g>
                    }
                }).collect_view()}

                // Mood & Anxiety markers
                {checkins.into_iter().map(|c| {
                    let cx = x_for(c.hour_offset);
                    let my = y_for_score(c.mood);
                    let ay = y_for_score(c.anxiety);
                    let tip = format!(
                        "{} · Mood {}/10 · Anxiety {}/10 · Energy {}/10 · Sleep {:.1}h: {}",
                        c.recorded_at, c.mood, c.anxiety, c.energy, c.sleep_hours, c.note
                    );
                    let t1 = tip.clone();
                    let t2 = tip.clone();
                    let t3 = tip.clone();
                    view! {
                        <g
                            tabindex="0"
                            role="button"
                            aria-label=tip.clone()
                            class="cursor-pointer focus:outline-none"
                            on:mouseenter=move |_| selected_point.set(Some((cx, my, t1.clone())))
                            on:focus=move |_| selected_point.set(Some((cx, my, t2.clone())))
                            on:click=move |_| selected_point.set(Some((cx, my, t3.clone())))
                        >
                            <title>{tip.clone()}</title>
                            <line x1=cx y1=pad_t x2=cx y2=height - pad_b stroke="rgba(148,163,184,0.18)" stroke-dasharray="2 3" />
                            <circle cx=cx cy=my r="4.5" fill=EMERALD stroke="#0f172a" stroke-width="1.5" />
                            <circle cx=cx cy=ay r="4.5" fill=ROSE stroke="#0f172a" stroke-width="1.5" />
                        </g>
                    }
                }).collect_view()}

                // X-axis labels (real YYYY-MM-DD calendar dates when span >= 24h)
                <text x=pad_l y=height - 8.0 fill=SLATE_LIGHT font-size="10">{x_left}</text>
                <text x=pad_l + plot_w / 2.0 y=height - 8.0 text-anchor="middle" fill=SLATE_LIGHT font-size="10">
                    {x_mid}
                </text>
                <text x=width - pad_r y=height - 8.0 text-anchor="end" fill=SLATE_LIGHT font-size="10">
                    {x_right}
                </text>
            </svg>
            <div class="flex flex-wrap items-center justify-between gap-2 border-t border-white/5 pt-2 text-[11px]">
                <p role="status" aria-live="polite" class="font-mono text-cyan-200">
                    {move || {
                        selected_point
                            .get()
                            .map(|(_, _, detail)| detail)
                            .unwrap_or_else(|| {
                                "Hover, focus, or tap any glucose point, peak, dip, or check-in marker for exact values."
                                    .to_string()
                            })
                    }}
                </p>
                <div class="flex flex-wrap items-center gap-3 text-[10px] text-slate-400">
                    <span class="inline-flex items-center gap-1">
                        <span class="inline-block h-2 w-2 rounded-full bg-amber-400"></span>
                        "Spike peak"
                    </span>
                    <span class="inline-flex items-center gap-1">
                        <span class="inline-block h-2 w-2 rounded-full bg-orange-500"></span>
                        "Ceiling cap"
                    </span>
                    <span class="inline-flex items-center gap-1">
                        <span class="inline-block h-2 w-2 rounded-full bg-rose-500"></span>
                        "Floor cap"
                        <InfoTip
                            term="Sensor Caps"
                            text="Orange markers show readings pinned at the sensor's upper limit (e.g., >200 mg/dL on Lingo); crimson markers show readings pinned at the lower limit (<55 mg/dL)."
                        />
                    </span>
                </div>
            </div>
        </div>
    }
}

fn format_assessment_axis_date(date: &str) -> String {
    let trimmed = date.trim();
    if let Some(prefix) = trimmed.get(..10) {
        if prefix.is_ascii()
            && prefix.as_bytes().get(4) == Some(&b'-')
            && prefix.as_bytes().get(7) == Some(&b'-')
        {
            return prefix.to_string();
        }
    }
    trimmed.to_string()
}

/// Select non-overlapping X-axis tick indices across `n` evenly spaced points within `plot_w`,
/// always preserving the first and last point when `n >= 2` and skipping interior labels that
/// would sit closer than `min_spacing` SVG units.
fn select_non_overlapping_x_tick_indices(n: usize, plot_w: f64, min_spacing: f64) -> Vec<bool> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![true];
    }
    let step_px = plot_w / (n - 1) as f64;
    let mut show = vec![false; n];
    show[0] = true;
    show[n - 1] = true;
    let last_x = (n - 1) as f64 * step_px;
    let mut prev_x = 0.0;
    for (i, slot) in show.iter_mut().enumerate().take(n - 1).skip(1) {
        let x = i as f64 * step_px;
        if x - prev_x >= min_spacing && last_x - x >= min_spacing {
            *slot = true;
            prev_x = x;
        }
    }
    show
}

#[component]
fn Phq9Gad7TrendChart(series: Vec<AssessmentPoint>) -> impl IntoView {
    let width = 760.0_f64;
    let height = 190.0_f64;
    let pad_l = 44.0_f64;
    let pad_r = 28.0_f64;
    let pad_t = 16.0_f64;
    let pad_b = 28.0_f64;
    let plot_w = width - pad_l - pad_r;
    let plot_h = height - pad_t - pad_b;
    let plot_right = width - pad_r;
    let max_score = 27.0_f64;

    let series_len = series.len();
    let count = series_len.max(2);
    let x_for = |idx: usize| pad_l + (idx as f64 / (count - 1) as f64) * plot_w;
    let y_for = |score: u8| pad_t + plot_h - (f64::from(score).min(max_score) / max_score) * plot_h;
    let show_date_label = select_non_overlapping_x_tick_indices(series_len, plot_w, 88.0);
    let half_step = if series_len >= 2 {
        (plot_w / (series_len - 1) as f64) * 0.5
    } else {
        18.0
    };

    let phq9_points: String = series
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.phq9.map(|v| format!("{:.1},{:.1}", x_for(i), y_for(v))))
        .collect::<Vec<_>>()
        .join(" ");
    let gad7_points: String = series
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.gad7.map(|v| format!("{:.1},{:.1}", x_for(i), y_for(v))))
        .collect::<Vec<_>>()
        .join(" ");

    let y_mild = y_for(5);
    let y_mod = y_for(10);
    let selected_point = RwSignal::new(Option::<(f64, String)>::None);

    view! {
        <div class="space-y-2.5">
            <svg
                viewBox="0 0 760 190"
                class="w-full"
                role="img"
                aria-label="PHQ-9 and GAD-7 longitudinal score trajectory"
            >
                <line x1=pad_l y1=y_mod x2=plot_right y2=y_mod stroke="rgba(251, 191, 36, 0.35)" stroke-dasharray="4 4" />
                <line x1=pad_l y1=y_mild x2=plot_right y2=y_mild stroke="rgba(52, 211, 153, 0.30)" stroke-dasharray="4 4" />

                <text x="6" y=y_mod + 4.0 fill=AMBER font-size="10">"10"</text>
                <text x="6" y=y_mild + 4.0 fill=EMERALD font-size="10">"5"</text>
                <text x="6" y=pad_t + 6.0 fill=SLATE_LIGHT font-size="10">"27"</text>

                <polyline fill="none" stroke=VIOLET stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" points=phq9_points />
                <polyline fill="none" stroke=ROSE stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" points=gad7_points />

                {move || selected_point.get().map(|(sx, _)| view! {
                    <line
                        x1=sx
                        y1=pad_t
                        x2=sx
                        y2=pad_t + plot_h
                        stroke="rgba(167, 139, 250, 0.55)"
                        stroke-width="1.2"
                        stroke-dasharray="3 3"
                        pointer-events="none"
                    />
                })}

                {series.into_iter().enumerate().map(|(i, p)| {
                    let cx = x_for(i);
                    let phq_txt = p
                        .phq9
                        .map(|v| format!("PHQ-9 {v}/27 ({})", classify_phq9(v).label()))
                        .unwrap_or_else(|| "PHQ-9 -".to_string());
                    let gad_txt = p
                        .gad7
                        .map(|v| format!("GAD-7 {v}/21 ({})", classify_gad7(v).label()))
                        .unwrap_or_else(|| "GAD-7 -".to_string());
                    let tip = format!("{} · {phq_txt} · {gad_txt}: {}", p.date, p.label);
                    let t1 = tip.clone();
                    let t2 = tip.clone();
                    let t3 = tip.clone();
                    let phq_circle = p.phq9.map(|v| view! {
                        <circle cx=cx cy=y_for(v) r="4.5" fill=VIOLET stroke="#0f172a" stroke-width="1.5" />
                    });
                    let gad_circle = p.gad7.map(|v| view! {
                        <circle cx=cx cy=y_for(v) r="4.5" fill=ROSE stroke="#0f172a" stroke-width="1.5" />
                    });
                    let left = (cx - half_step.min(18.0)).max(pad_l);
                    let right = (cx + half_step.min(18.0)).min(plot_right);
                    let hit_w = (right - left).max(8.0);
                    let axis_label = show_date_label
                        .get(i)
                        .copied()
                        .unwrap_or(false)
                        .then(|| {
                            let anchor = if i == 0 {
                                "start"
                            } else if i + 1 == series_len {
                                "end"
                            } else {
                                "middle"
                            };
                            let label_txt = format_assessment_axis_date(&p.date);
                            view! {
                                <text x=cx y=height - 8.0 text-anchor=anchor fill=SLATE_LIGHT font-size="10">
                                    {label_txt}
                                </text>
                            }
                        });
                    view! {
                        <g
                            tabindex="0"
                            role="button"
                            aria-label=tip.clone()
                            class="cursor-pointer focus:outline-none"
                            on:mouseenter=move |_| selected_point.set(Some((cx, t1.clone())))
                            on:focus=move |_| selected_point.set(Some((cx, t2.clone())))
                            on:click=move |_| selected_point.set(Some((cx, t3.clone())))
                        >
                            <title>{tip.clone()}</title>
                            <rect
                                x=left
                                y=pad_t
                                width=hit_w
                                height=plot_h
                                fill="transparent"
                            />
                            {phq_circle}
                            {gad_circle}
                            {axis_label}
                        </g>
                    }
                }).collect_view()}
            </svg>
            <p role="status" aria-live="polite" class="border-t border-white/5 pt-2 font-mono text-[11px] text-violet-200">
                {move || {
                    selected_point
                        .get()
                        .map(|(_, detail)| detail)
                        .unwrap_or_else(|| {
                            "Hover, focus, or tap any date to inspect PHQ-9 & GAD-7 scores and clinical severity."
                                .to_string()
                        })
                }}
            </p>
        </div>
    }
}

#[component]
pub(crate) fn HealthConnectSyncCard(
    status: HealthBridgeStatusUi,
    busy: RwSignal<bool>,
    message: RwSignal<Option<String>>,
    error: RwSignal<Option<String>>,
    on_request_permission: Callback<()>,
    on_sync_days: Callback<u32>,
) -> impl IntoView {
    let platform_kind = status.platform_kind();
    let platform_name = platform_kind.display_name();
    let permission_summary = platform_kind.permission_summary();
    let sdk_available = status.sdk_status == "available";
    let (badge_label, badge_class) = if !sdk_available {
        if status.sdk_status == "update_required" {
            (
                "Update Health Connect",
                "border-amber-400/35 bg-amber-500/15 text-amber-200",
            )
        } else {
            (
                "SDK Unavailable",
                "border-rose-400/35 bg-rose-500/15 text-rose-200",
            )
        }
    } else if status.has_glucose_permission {
        (
            "Connected · Read-only",
            "border-emerald-400/35 bg-emerald-500/15 text-emerald-200",
        )
    } else {
        (
            "Permission required",
            "border-amber-400/35 bg-amber-500/15 text-amber-200",
        )
    };

    let has_permission = status.has_glucose_permission;

    view! {
        <div
            data-health-connect-card="true"
            class="print-hide print:hidden mb-6 rounded-2xl border border-emerald-400/30 bg-emerald-500/10 p-4 text-xs text-slate-200"
        >
            <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
                <div>
                    <p class="text-[11px] font-semibold uppercase tracking-wider text-emerald-300">
                        {format!("{platform_name} · Live On-Device Sync")}
                    </p>
                    <p class="mt-0.5 text-[11px] text-slate-300">
                        {permission_summary}
                    </p>
                </div>
                <span class=format!("rounded-full border px-2.5 py-0.5 text-[11px] font-semibold {badge_class}")>
                    {badge_label}
                </span>
            </div>

            {if !sdk_available {
                view! {
                    <p class="text-[11px] leading-relaxed text-amber-200">
                        {if status.sdk_status == "update_required" {
                            "Health Connect requires an update on this Android device. Update Health Connect in Google Play or Android System Settings, then reopen Curie Mobile."
                        } else {
                            platform_kind.unavailable_hint()
                        }}
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <div class="flex flex-wrap items-center gap-2">
                        {if !has_permission {
                            view! {
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| on_request_permission.run(())
                                    class="inline-flex min-h-[38px] items-center gap-2 rounded-full bg-emerald-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-emerald-300 disabled:opacity-50"
                                >
                                    {move || busy.get().then(|| view! {
                                        <span
                                            aria-hidden="true"
                                            class="inline-block h-3 w-3 animate-spin rounded-full border-2 border-slate-950/30 border-t-slate-950"
                                        />
                                    })}
                                    <span>
                                        {move || if busy.get() {
                                            format!("Opening {platform_name}…")
                                        } else {
                                            "Grant Blood Glucose Access".to_string()
                                        }}
                                    </span>
                                </button>
                            }
                            .into_any()
                        } else {
                            view! {
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| on_sync_days.run(14)
                                    class="inline-flex min-h-[38px] items-center gap-2 rounded-full bg-emerald-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-emerald-300 disabled:opacity-50"
                                >
                                    {move || busy.get().then(|| view! {
                                        <span
                                            aria-hidden="true"
                                            class="inline-block h-3 w-3 animate-spin rounded-full border-2 border-slate-950/30 border-t-slate-950"
                                        />
                                    })}
                                    <span>
                                        {move || if busy.get() { "Syncing…" } else { "Sync Last 14 Days" }}
                                    </span>
                                </button>
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| on_sync_days.run(90)
                                    class="min-h-[38px] rounded-full border border-emerald-300/40 bg-slate-950/60 px-3.5 py-1.5 text-xs font-semibold text-emerald-200 transition hover:bg-emerald-500/20 disabled:opacity-50"
                                >
                                    "Sync Last 90 Days"
                                </button>
                            }
                            .into_any()
                        }}
                    </div>
                }
                .into_any()
            }}

            {move || message.get().map(|msg| view! {
                <p role="status" aria-live="polite" class="mt-2 text-[11px] text-emerald-200">{msg}</p>
            })}
            {move || error.get().map(|err| view! {
                <p role="alert" class="mt-2 text-[11px] text-rose-300">{err}</p>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health_bridge::{HealthBridgePermissionUi, HealthBridgeReadUi};
    use crate::mental_health_cgm::{parse_commercial_glucose_input, GlucoseMonitor};
    use crate::mental_health_lingo::{sample_checkins, SAMPLE_LINGO_6MO_CSV, SAMPLE_LINGO_CSV};
    use leptos::prelude::RenderHtml;

    #[test]
    fn health_connect_bridge_payloads_and_card_render_cleanly() {
        let status: HealthBridgeStatusUi = serde_json::from_str(
            r#"{
                "enabled": true,
                "platform": "android_health_connect",
                "sdk_status": "available",
                "has_glucose_permission": false,
                "package_id": "moe.dabney.personal"
            }"#,
        )
        .unwrap();
        assert!(status.enabled);
        assert!(!status.has_glucose_permission);

        let perm: HealthBridgePermissionUi = serde_json::from_str(
            r#"{
                "granted": true,
                "granted_permissions": ["android.permission.health.READ_BLOOD_GLUCOSE"]
            }"#,
        )
        .unwrap();
        assert!(perm.granted);
        assert_eq!(perm.granted_permissions.len(), 1);

        let read: HealthBridgeReadUi = serde_json::from_str(
            r#"{
                "bridge_json": "{\"schema\":\"dabney.health_bridge.v1\",\"records\":[]}",
                "record_count": 2,
                "sources": ["com.abbott.lingo"]
            }"#,
        )
        .unwrap();
        assert_eq!(read.record_count, 2);
        assert_eq!(read.sources, vec!["com.abbott.lingo"]);

        let busy = RwSignal::new(false);
        let msg = RwSignal::new(None);
        let err = RwSignal::new(None);
        let req = Callback::new(|()| {});
        let sync = Callback::new(|_: u32| {});

        let needs_perm_html = view! {
            <HealthConnectSyncCard
                status=status.clone()
                busy=busy
                message=msg
                error=err
                on_request_permission=req
                on_sync_days=sync
            />
        }
        .to_html();
        assert!(needs_perm_html.contains("Android Health Connect"));
        assert!(needs_perm_html.contains("Grant Blood Glucose Access"));
        assert!(needs_perm_html.contains("stored encrypted on this device only"));

        let connected_status = HealthBridgeStatusUi {
            has_glucose_permission: true,
            ..status
        };
        let connected_html = view! {
            <HealthConnectSyncCard
                status=connected_status
                busy=busy
                message=msg
                error=err
                on_request_permission=req
                on_sync_days=sync
            />
        }
        .to_html();
        assert!(connected_html.contains("Sync Last 14 Days"));
        assert!(connected_html.contains("Sync Last 90 Days"));

        let ios_status = HealthBridgeStatusUi {
            enabled: true,
            platform: "ios_healthkit".to_string(),
            sdk_status: "available".to_string(),
            has_glucose_permission: true,
            package_id: "moe.dabney.personal".to_string(),
        };
        let ios_html = view! {
            <HealthConnectSyncCard
                status=ios_status
                busy=busy
                message=msg
                error=err
                on_request_permission=req
                on_sync_days=sync
            />
        }
        .to_html();
        assert!(ios_html.contains("Apple HealthKit"));
        assert!(ios_html.contains("stored encrypted on this device only"));
        assert!(ios_html.contains("Sync Last 14 Days"));
    }

    #[test]
    fn mental_health_chart_and_metrics_render_cleanly() {
        let import = parse_commercial_glucose_input(SAMPLE_LINGO_CSV, None).unwrap();
        let readings = import.readings;
        let checkins = sample_checkins();
        let html = view! {
            <LingoMoodTimelineChart
                readings=readings
                checkins=checkins
                monitor_name="Dexcom G7".to_string()
            />
        }
        .to_html();
        assert!(html.contains("Dexcom G7 continuous glucose monitoring"));
        assert!(html.contains("<polyline"));
        assert!(html.contains("<title>"));
        assert!(html.contains("140"));
        assert!(html.contains("70"));

        let diag_html = view! {
            <ImportValidationPanel diagnostics=import.diagnostics />
        }
        .to_html();
        assert!(diag_html.contains("Import Validation Report"));
        assert!(diag_html.contains("Timestamps &amp; Chronology"));

        let trend_html = view! {
            <Phq9Gad7TrendChart series=sample_assessment_history() />
        }
        .to_html();
        assert!(trend_html.contains("PHQ-9 and GAD-7 longitudinal score trajectory"));
        assert!(trend_html.contains("<title>"));
        assert!(trend_html.contains("2026-10-31"));
    }

    #[test]
    fn checkin_datetime_and_scale_validation_work_cleanly() {
        let import = parse_commercial_glucose_input(SAMPLE_LINGO_CSV, None).unwrap();
        let default_dt = default_checkin_datetime_for_readings(&import.readings);
        assert!(default_dt.contains('T'));

        let (label, offset) =
            resolve_checkin_datetime_offset(&default_dt, &import.readings, 48.0).unwrap();
        assert!(!label.contains('T'));
        assert!(offset >= 0.0);
        assert!(resolve_checkin_datetime_offset("", &import.readings, 48.0).is_err());

        // The form's local time is the wall clock of the export's own zone, so a check-in at the
        // last reading's local time lands on that reading.
        let lingo = parse_commercial_glucose_input(SAMPLE_LINGO_6MO_CSV, None).unwrap();
        let last = lingo.readings.last().unwrap();
        let (_, offset) = resolve_checkin_datetime_offset(
            &default_checkin_datetime_for_readings(&lingo.readings),
            &lingo.readings,
            48.0,
        )
        .unwrap();
        assert!(
            (offset - last.hour_offset).abs() < 1e-6,
            "{offset} vs {}",
            last.hour_offset
        );

        assert_eq!(parse_optional_scale_score("", 27, "PHQ-9").unwrap(), None);
        assert_eq!(
            parse_optional_scale_score("14", 27, "PHQ-9").unwrap(),
            Some(14)
        );
        assert!(parse_optional_scale_score("28", 27, "PHQ-9").is_err());
        assert!(parse_optional_scale_score("22", 21, "GAD-7").is_err());
    }

    #[test]
    fn timeline_svg_breaks_sensor_gaps_renders_dates_and_styles_saturation() {
        use crate::mental_health_lingo::GlucoseReadingBound;

        let readings = vec![
            LingoReading {
                timestamp: "2026-07-01T08:00-07:00".to_string(),
                hour_offset: 0.0,
                glucose_mg_dl: 54.0,
                lingo_count: None,
                tag: None,
                bound: GlucoseReadingBound::BelowSensorFloor,
            },
            LingoReading {
                timestamp: "2026-07-01T09:00-07:00".to_string(),
                hour_offset: 1.0,
                glucose_mg_dl: 108.0,
                lingo_count: None,
                tag: None,
                bound: GlucoseReadingBound::Measured,
            },
            // 48-hour sensor-off gap -> must render as a separate <polyline>
            LingoReading {
                timestamp: "2026-07-03T09:00-07:00".to_string(),
                hour_offset: 49.0,
                glucose_mg_dl: 201.0,
                lingo_count: None,
                tag: None,
                bound: GlucoseReadingBound::AboveSensorCeiling,
            },
            LingoReading {
                timestamp: "2026-07-03T10:00-07:00".to_string(),
                hour_offset: 50.0,
                glucose_mg_dl: 155.0,
                lingo_count: None,
                tag: None,
                bound: GlucoseReadingBound::Measured,
            },
        ];

        let html = view! {
            <LingoMoodTimelineChart readings=readings checkins=Vec::new() />
        }
        .to_html();

        assert_eq!(html.matches("<polyline").count(), 2);
        assert!(html.contains(">180</text>"));
        assert!(html.contains("2026-07-01"));
        assert!(html.contains("2026-07-02"));
        assert!(html.contains("2026-07-03"));
        assert!(html.contains("#f97316"), "ceiling-capped spike marker");
        assert!(html.contains("#f43f5e"), "floor-capped dip marker");
    }

    #[test]
    fn timeline_x_labels_say_the_time_at_their_place() {
        let reading = |timestamp: &str, hour_offset: f64| LingoReading {
            timestamp: timestamp.to_string(),
            hour_offset,
            glucose_mg_dl: 100.0,
            lingo_count: None,
            tag: None,
            bound: crate::mental_health_lingo::GlucoseReadingBound::Measured,
        };
        // A 6h trace: start, 3h in, and the end, each with its clock time.
        let short = [
            reading("2026-07-01T22:00-07:00", 0.0),
            reading("2026-07-02T04:00-07:00", 6.0),
        ];
        assert_eq!(
            timeline_x_axis_labels(&short, 6.0),
            ["07-01 22:00", "07-02 01:00", "07-02 04:00"].map(String::from)
        );
        // Four days: the middle label is the date halfway along the axis.
        let long = [
            reading("2026-07-01T00:00-07:00", 0.0),
            reading("2026-07-05T00:00-07:00", 96.0),
        ];
        assert_eq!(
            timeline_x_axis_labels(&long, 96.0),
            ["2026-07-01", "2026-07-03", "2026-07-05"].map(String::from)
        );
        // Unparseable timestamps fall back to elapsed time.
        let bare = [reading("t0", 0.0), reading("t1", 6.0)];
        assert_eq!(
            timeline_x_axis_labels(&bare, 6.0),
            ["0h", "3h", "6h"].map(String::from)
        );
    }

    #[test]
    fn import_validation_panel_surfaces_out_of_range_rows() {
        let mut import = parse_commercial_glucose_input(SAMPLE_LINGO_CSV, None).unwrap();
        import.diagnostics.out_of_range_rows = 12;
        import.diagnostics.skipped_invalid_rows = 1;
        let html = view! {
            <ImportValidationPanel diagnostics=import.diagnostics />
        }
        .to_html();
        assert!(html.contains("Capped / OOR / Skipped"));
        assert!(html.contains("0 / 12 / 1"));
    }

    #[test]
    fn timeline_svg_tracks_custom_target_band_and_180_reference_line() {
        let import = parse_commercial_glucose_input(SAMPLE_LINGO_CSV, None).unwrap();

        let ada_html = view! {
            <LingoMoodTimelineChart
                readings=import.readings.clone()
                checkins=Vec::new()
                target_low_mg_dl=70.0
                target_high_mg_dl=180.0
            />
        }
        .to_html();
        assert!(ada_html.contains(">180</text>"));
        assert!(ada_html.contains(">70</text>"));
        assert!(
            !ada_html.contains(">140</text>"),
            "ADA 70-180 target band should replace 140 band label"
        );
        assert!(
            !ada_html.contains("rgba(251, 191, 36, 0.45)"),
            "ADA 180 target top should not duplicate the 180 amber reference line"
        );

        let custom_html = view! {
            <LingoMoodTimelineChart
                readings=import.readings
                checkins=Vec::new()
                target_low_mg_dl=80.0
                target_high_mg_dl=150.0
            />
        }
        .to_html();
        assert!(custom_html.contains(">150</text>"));
        assert!(custom_html.contains(">80</text>"));
        assert!(
            custom_html.contains("rgba(251, 191, 36, 0.45)"),
            "custom target_high != 180 should keep the 180 mg/dL reference line"
        );
        assert!(custom_html.contains(">180</text>"));
    }

    #[test]
    fn phq9_chart_thins_dense_axis_labels_and_keeps_endpoints_in_date_format() {
        let six_mo = sample_lingo_6mo_checkins();
        let series = build_assessment_series(&[], &six_mo);
        assert!(series.len() >= 10);
        let html = view! { <Phq9Gad7TrendChart series=series.clone() /> }.to_html();
        let first_day = &series.first().unwrap().date[..10];
        let last_day = &series.last().unwrap().date[..10];
        assert!(html.contains(first_day));
        assert!(html.contains(last_day));
        // Rendered <text> count: 3 Y-axis labels (10, 5, 27) + <= 8 thinned X-axis date labels.
        let text_count = html.matches("<text").count();
        assert!(
            text_count <= 11,
            "expected thinned X-axis labels (<= 11 total <text>), got {text_count}"
        );
    }

    #[test]
    fn timeline_svg_handles_narrow_range_labels_and_bgm_guide() {
        let bgm = parse_commercial_glucose_input(
            crate::mental_health_cgm::sample_csv_for_monitor(GlucoseMonitor::FingerstickBgm),
            None,
        )
        .unwrap();
        let bgm_html = view! {
            <LingoMoodTimelineChart
                readings=bgm.readings
                checkins=Vec::new()
                target_low_mg_dl=95.0
                target_high_mg_dl=105.0
                measurement_method=MeasurementMethod::CapillaryBgm
            />
        }
        .to_html();
        // Dashed BGM connecting guide + larger r="4" dots.
        assert!(bgm_html.contains("stroke-dasharray=\"3 4\""));
        assert!(bgm_html.contains("r=\"4\""));
        // 10 mg/dL narrow band on 40..200 axis is 12 SVG units (< 13px), so it collapses into a
        // single combined non-overlapping label instead of colliding 95 and 105, and suppresses
        // the nearby 100 grid tick against `band_mid`.
        assert!(bgm_html.contains("95–105"));
        assert!(!bgm_html.contains(">100</text>"));

        // Non-ASCII date string must never panic on byte-index slicing.
        assert_eq!(format_assessment_axis_date("abcd-ef-gé"), "abcd-ef-gé");
        assert_eq!(
            format_assessment_axis_date("2026-11-19 12:13"),
            "2026-11-19"
        );
    }

    #[test]
    fn mental_health_page_is_decoupled_from_cgm_by_default() {
        use leptos_meta::provide_meta_context;
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;

        let owner = Owner::new();
        let html = owner.with(|| {
            provide_meta_context();
            crate::consent::provide_consent_context();
            crate::i18n::provide_i18n_context();
            provide_context(crate::AppShellMode::Website);
            provide_context(RequestUrl::new("/mental-health"));
            view! {
                <Router>
                    <MentalHealthPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);

        assert!(html.contains("data-mental-health-decoupled=\"true\""));
        assert!(html.contains("data-guided-self-diagnostics=\"true\""));
        assert!(html.contains("data-plain-language-glossary=\"true\""));
        assert!(html.contains("data-glossary-topic=\"mental-health\""));
        assert!(html.contains("Mood &amp; Depression Check (PHQ-9)"));
        assert!(html.contains("Anxiety Check (GAD-7)"));
        assert!(html.contains("Elevated Energy &amp; Mood Check (ASRM)"));
        assert!(html.contains("Sleep &amp; Insomnia Check (ISI)"));
        assert!(html.contains("/clinical/patient?preset=psychiatrist"));
        assert!(html.contains("Mood &amp; Anxiety Score History Over Time (PHQ-9 &amp; GAD-7)"));
        assert!(html.contains("Add to Calendar (.ics)"));
        assert!(html.contains("Mental Health Check-In History"));
        assert!(html.contains("/clinical/diabetes"));
        // CGM uploader, 3D glucose chart, and CGM range alerts must NOT appear on /mental-health!
        assert!(!html.contains("id=\"cgm-import\""));
        assert!(!html.contains("3D View"));
        assert!(!html.contains("ADA 5-Band Time-in-Range"));

        let csv = export_mental_health_checkins_csv(&sample_checkins());
        let header = csv.lines().next().unwrap_or("");
        assert_eq!(
            header,
            "recorded_at,mood_1_10,anxiety_1_10,energy_1_10,sleep_hours,phq9,gad7,note"
        );
        assert!(!header.contains("glucose"));
    }
}
