//! Dedicated Dabney.moe Diabetes Panel & Commercial CGM Workspace (`/clinical/diabetes`, `/diabetes`).
//!
//! Houses continuous glucose monitoring (CGM) alongside broader diabetes care
//! tracking — lab HbA1c & metabolic labs, insulin & oral diabetes medications,
//! meal/carb/hypo notes, target-range alerts, recurring diabetes care reminders,
//! interactive 3D WebGL2 / 2D glucose visualization, and a live snapshot wired
//! into the Portable Health Passport (`dabney.health_passport.v1`).
//!
//! Separate-views / linked-tracking design: Diabetes and Mental Health live on
//! dedicated, uncluttered pages so neither screen is overloaded with info, while
//! on-device mood & anxiety check-ins remain linked with the 3D/2D glucose chart
//! by default (and can be hidden/unlinked anytime with one click; Health Passport
//! sharing remains independently controlled per clinician preset).

use clinical_workspace::{
    data_download_uri, render_care_tasks_ics, CareTask, CareTaskCategory, CareTaskPriority,
    CareTaskRecurrence, CareTaskStatus, DiabetesPassportSummary,
};
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;
use serde::{Deserialize, Serialize};

use crate::health_bridge::{
    build_cgm_agent_steps, collect_cgm_grounding_facts_with_analytics,
    synthesize_grounded_cgm_answer_with_analytics, AppAlertStatusUi, HealthBridgeStatusUi,
    LocalChatTurn, LocalLlmStatusUi, PersonalVaultStatusUi,
};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::health_bridge::{
    build_personal_cgm_chat_prompt_with_analytics, generate_local_llm, invoke_tauri_command,
    load_personal_vault, prepare_local_llm, probe_app_alerts, probe_local_llm,
    probe_personal_health_bridge, probe_personal_vault, request_app_alert_permission,
    save_personal_vault, send_app_alert_notification, wipe_personal_vault, AppAlertNotificationUi,
    HealthBridgePermissionUi, HealthBridgeReadUi, PersonalVaultSaveUi,
};
use crate::i18n::{t, use_locale, Msg};
use crate::info_tip::{GlossaryTopic, InfoTip, PlainLanguageGlossary};
use crate::local_ai_chat::{PersonalCgmAiChatSection, PersonalVaultBar};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::mental_health::STORAGE_KEY_MENTAL_HEALTH_CHECKINS;
use crate::mental_health::{
    compact_textarea_preview, HealthConnectSyncCard, ImportValidationPanel, LingoMoodTimelineChart,
    MetricCard,
};
use crate::mental_health_3d::LingoMood3DChart;
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::mental_health_cgm::{
    export_health_bridge_json_compact, monitor_hint_from_filename, parse_timestamp,
};
use crate::mental_health_cgm::{
    nominal_window_hours_for_trace, parse_commercial_glucose_input, sample_checkins_for_monitor,
    sample_csv_for_monitor, slice_checkins_window, slice_readings_window,
    summarize_commercial_glucose_with_window, AdaTimeInRangeBar, AgpPercentileChart,
    ClinicalGlucoseSummary, CommercialGlucoseImport, GlucoseMonitor, GlucoseUnit, GlucoseWindow,
    MeasurementMethod, SAMPLE_APPLE_HEALTH_XML, SAMPLE_HEALTH_BRIDGE_JSON,
};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::mental_health_cgm_alerts::{
    build_test_alert_event, dispatch_browser_notification, evaluate_latest_reading_alert,
    load_alert_config_from_storage, query_browser_notification_permission,
    request_browser_notification_permission, save_alert_config_to_storage, GlucoseAlertEvent,
};
use crate::mental_health_cgm_alerts::{
    evaluate_window_range_alerts, AlertDispatchState, BrowserNotificationPermission,
    GlucoseAlertConfig,
};
use crate::mental_health_cgm_alerts_view::GlucoseRangeAlertsCard;
use crate::mental_health_cgm_analytics::{analyze_glucose_trace, AdvancedGlucoseAnalytics};
use crate::mental_health_cgm_views::{
    CircadianBreakdownSection, DailyGlucoseAndSessionsSection, GlycemicEpisodesAndRocSection,
    PeriodComparisonCard, SensorSaturationBanner,
};
#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::mental_health_lingo::LingoReading;
use crate::mental_health_lingo::{
    correlate_glucose_and_mood, csv_data_uri, export_correlations_csv, sample_checkins,
    sample_lingo_6mo_checkins, MentalHealthCheckIn, SAMPLE_LINGO_6MO_CSV,
};
use crate::patient_demo::ClinicalSuiteSwitcher;
use crate::sections::{CrestSize, DabneyCrestBadge, Footer, NavBar};
use crate::AppShellMode;

/// `localStorage` key storing whether mental health check-ins are linked and
/// overlaid onto the Diabetes Panel 3D/2D glucose timeline (defaults to `true`).
pub const STORAGE_KEY_DIABETES_MOOD_OVERLAY: &str = "dabney.diabetes.v1.linked_mood_overlay";

/// `localStorage` key storing the patient's local Diabetes Panel profile
/// (lab HbA1c/metabolic labs, diabetes medications, carb/hypo notes, care reminders).
pub const STORAGE_KEY_DIABETES_PROFILE: &str = "dabney.diabetes.v1.profile";

/// `localStorage` key storing the latest derived [`DiabetesPassportSummary`]
/// ready to be selectively included in the Portable Health Passport.
pub const STORAGE_KEY_DIABETES_PASSPORT_SNAPSHOT: &str = "dabney.diabetes.v1.passport_snapshot";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiabetesChartMode {
    WebGl3D,
    Svg2D,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiabetesPanelTab {
    #[default]
    Overview,
    CgmImport,
    LabsMedsCare,
    AlertsAi,
    All,
}

impl DiabetesPanelTab {
    pub const ALL: &'static [Self] = &[
        Self::Overview,
        Self::CgmImport,
        Self::LabsMedsCare,
        Self::AlertsAi,
        Self::All,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview & 3D/2D Charts",
            Self::CgmImport => "CGM & Meter Import",
            Self::LabsMedsCare => "HbA1c, Meds & Care",
            Self::AlertsAi => "Alerts & Local AI",
            Self::All => "All Sections",
        }
    }
}

/// One metabolic lab measurement recorded in the Diabetes Panel (e.g., HbA1c, eGFR, uACR).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetabolicLabEntry {
    pub id: String,
    pub date: String,
    pub name: String,
    pub value: String,
    pub target: String,
}

/// One insulin or oral/injectable diabetes medication tracked in the Diabetes Panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiabetesMedicationEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub dose: String,
    pub schedule: String,
}

/// One carb, bolus, activity, or hypoglycemia event note logged on-device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiabetesEventNote {
    pub id: String,
    pub recorded_at: String,
    pub category: String,
    pub detail: String,
}

/// Device-local broader Diabetes Panel profile persisted in `localStorage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiabetesCareProfile {
    pub labs: Vec<MetabolicLabEntry>,
    pub medications: Vec<DiabetesMedicationEntry>,
    pub events: Vec<DiabetesEventNote>,
    pub care_tasks: Vec<CareTask>,
}

impl Default for DiabetesCareProfile {
    fn default() -> Self {
        Self {
            labs: vec![
                MetabolicLabEntry {
                    id: "lab-hba1c-1".into(),
                    date: "2026-10-15".into(),
                    name: "HbA1c (Lab)".into(),
                    value: "6.7%".into(),
                    target: "<7.0%".into(),
                },
                MetabolicLabEntry {
                    id: "lab-egfr-1".into(),
                    date: "2026-10-15".into(),
                    name: "eGFR".into(),
                    value: "88 mL/min/1.73m²".into(),
                    target: "≥60".into(),
                },
                MetabolicLabEntry {
                    id: "lab-uacr-1".into(),
                    date: "2026-10-15".into(),
                    name: "Urine ACR".into(),
                    value: "14 mg/g".into(),
                    target: "<30 mg/g".into(),
                },
            ],
            medications: vec![
                DiabetesMedicationEntry {
                    id: "dmed-1".into(),
                    name: "Metformin ER".into(),
                    category: "Oral".into(),
                    dose: "1000 mg".into(),
                    schedule: "Once daily with dinner".into(),
                },
                DiabetesMedicationEntry {
                    id: "dmed-2".into(),
                    name: "Basal Insulin Glargine (sample)".into(),
                    category: "Basal insulin".into(),
                    dose: "12 units".into(),
                    schedule: "Nightly at 21:00".into(),
                },
            ],
            events: vec![DiabetesEventNote {
                id: "dev-1".into(),
                recorded_at: "2026-11-21 12:45".into(),
                category: "Meal / Carbs".into(),
                detail: "45g carbs lunch + 15 min post-meal walk; peak stayed under 165 mg/dL."
                    .into(),
            }],
            care_tasks: default_diabetes_care_tasks(),
        }
    }
}

/// Default recurring diabetes preventive & device care reminders.
#[must_use]
pub fn default_diabetes_care_tasks() -> Vec<CareTask> {
    vec![
        CareTask {
            id: "dm-task-hba1c".into(),
            patient_id: "diabetes-panel".into(),
            patient_name: "Personal Diabetes Panel".into(),
            title: "Quarterly Lab HbA1c & Metabolic Panel".into(),
            notes: "Bring 14-day CGM summary and Diabetes Panel Passport handout.".into(),
            category: CareTaskCategory::LabCheck,
            status: CareTaskStatus::Pending,
            priority: CareTaskPriority::Normal,
            due_at: "2027-01-15 09:00".into(),
            recurrence: CareTaskRecurrence::Monthly,
            created_by: "Diabetes Panel".into(),
            linked_record_ids: Vec::new(),
        },
        CareTask {
            id: "dm-task-sensor".into(),
            patient_id: "diabetes-panel".into(),
            patient_name: "Personal Diabetes Panel".into(),
            title: "Replace CGM Sensor & Export Local Backup".into(),
            notes: "Rotate insertion site and export CSV/Health Connect backup on-device.".into(),
            category: CareTaskCategory::CareAction,
            status: CareTaskStatus::Pending,
            priority: CareTaskPriority::Low,
            due_at: "2026-12-06 08:30".into(),
            recurrence: CareTaskRecurrence::Weekly,
            created_by: "Diabetes Panel".into(),
            linked_record_ids: Vec::new(),
        },
        CareTask {
            id: "dm-task-eye".into(),
            patient_id: "diabetes-panel".into(),
            patient_name: "Personal Diabetes Panel".into(),
            title: "Annual Dilated Retinal Eye Exam".into(),
            notes: "Confirm ophthalmology/optometry report is added to Health Passport.".into(),
            category: CareTaskCategory::AppointmentPrep,
            status: CareTaskStatus::Pending,
            priority: CareTaskPriority::Normal,
            due_at: "2027-03-01 10:00".into(),
            recurrence: CareTaskRecurrence::Once,
            created_by: "Diabetes Panel".into(),
            linked_record_ids: Vec::new(),
        },
    ]
}

/// Builds a structured [`DiabetesPassportSummary`] from the active CGM metrics
/// and broader Diabetes Panel profile so the Portable Health Passport can
/// include it cleanly without ever coupling to mental health records.
#[must_use]
pub fn build_diabetes_passport_summary(
    summary: Option<&ClinicalGlucoseSummary>,
    analytics: &AdvancedGlucoseAnalytics,
    window_label: &str,
    profile: &DiabetesCareProfile,
) -> DiabetesPassportSummary {
    let latest_hba1c = profile
        .labs
        .iter()
        .find(|l| {
            let lower = l.name.to_ascii_lowercase();
            lower.contains("hba1c") || lower.contains("a1c")
        })
        .map(|l| format!("{} ({})", l.value, l.date));

    let metabolic_labs: Vec<String> = profile
        .labs
        .iter()
        .filter(|l| {
            let lower = l.name.to_ascii_lowercase();
            !(lower.contains("hba1c") || lower.contains("a1c"))
        })
        .map(|l| format!("{}: {} ({}, target {})", l.name, l.value, l.date, l.target))
        .collect();

    let diabetes_medications: Vec<String> = profile
        .medications
        .iter()
        .map(|m| format!("{} {} ({}) — {}", m.name, m.dose, m.category, m.schedule))
        .collect();

    let diabetes_notes: Vec<String> = profile
        .events
        .iter()
        .take(4)
        .map(|e| format!("[{} · {}] {}", e.recorded_at, e.category, e.detail))
        .collect();

    match summary {
        Some(s) => {
            let prefix = if s.ceiling_capped_readings > 0 {
                "≥"
            } else {
                ""
            };
            DiabetesPassportSummary {
                monitor_name: s.monitor.display_name().to_string(),
                window_label: window_label.to_string(),
                reading_count: s.reading_count,
                mean_mg_dl: format!("{prefix}{:.0} mg/dL", s.mean_mg_dl),
                gmi_percent: format!("{prefix}{:.1}%", s.gmi_percent),
                tir_70_180_pct: format!("{:.0}%", s.tir_70_180_pct),
                titr_70_140_pct: format!("{:.0}%", s.titr_70_140_pct),
                cv_percent: format!("{:.1}%", s.cv_percent),
                gri_score: format!("{prefix}{:.0} / 100 ({})", s.gri_score, s.gri_zone.label()),
                hypo_episode_count: analytics.episode_counts.level1_hypo_count,
                active_wear_pct: format!("{:.0}%", s.estimated_active_wear_pct),
                latest_hba1c,
                metabolic_labs,
                diabetes_medications,
                diabetes_notes,
            }
        }
        None => DiabetesPassportSummary {
            monitor_name: "Diabetes Panel (no CGM loaded)".into(),
            window_label: window_label.to_string(),
            reading_count: 0,
            mean_mg_dl: "—".into(),
            gmi_percent: "—".into(),
            tir_70_180_pct: "—".into(),
            titr_70_140_pct: "—".into(),
            cv_percent: "—".into(),
            gri_score: "—".into(),
            hypo_episode_count: 0,
            active_wear_pct: "—".into(),
            latest_hba1c,
            metabolic_labs,
            diabetes_medications,
            diabetes_notes,
        },
    }
}

/// Read a previously saved [`DiabetesPassportSummary`] from `localStorage` on
/// client builds (`hydrate` / `csr`). Returns `None` on SSR or when absent.
#[must_use]
pub fn load_saved_diabetes_passport_summary() -> Option<DiabetesPassportSummary> {
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    {
        let storage = web_sys::window()?.local_storage().ok()??;
        let raw = storage
            .get_item(STORAGE_KEY_DIABETES_PASSPORT_SNAPSHOT)
            .ok()??;
        serde_json::from_str(&raw).ok()
    }
    #[cfg(not(any(feature = "hydrate", feature = "csr")))]
    {
        None
    }
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn save_json_to_storage<T: Serialize>(key: &str, value: &T) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if let Ok(raw) = serde_json::to_string(value) {
            let _ = storage.set_item(key, &raw);
        }
    }
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn load_json_from_storage<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    let storage = web_sys::window()?.local_storage().ok()??;
    let raw = storage.get_item(key).ok()??;
    serde_json::from_str(&raw).ok()
}

/// Interactive Diabetes Panel & Commercial CGM Workspace (`/clinical/diabetes`).
#[component]
pub fn DiabetesPanelPage() -> impl IntoView {
    let locale = use_locale();
    let initial_import = parse_commercial_glucose_input(SAMPLE_LINGO_6MO_CSV, None).ok();
    let csv_input = RwSignal::new(compact_textarea_preview(SAMPLE_LINGO_6MO_CSV));
    let sample_full_payload = RwSignal::new(Some(SAMPLE_LINGO_6MO_CSV));
    let monitor_hint = RwSignal::new(Option::<GlucoseMonitor>::None);
    let detected_monitor = RwSignal::new(
        initial_import
            .as_ref()
            .map(|i| i.monitor)
            .unwrap_or(GlucoseMonitor::AbbottLingo),
    );
    let source_unit = RwSignal::new(
        initial_import
            .as_ref()
            .map(|i| i.source_unit)
            .unwrap_or(GlucoseUnit::MgDl),
    );
    let measurement_method = RwSignal::new(
        initial_import
            .as_ref()
            .map(|i| i.method)
            .unwrap_or(MeasurementMethod::InterstitialCgm),
    );
    let import_diagnostics = RwSignal::new(initial_import.as_ref().map(|i| i.diagnostics.clone()));
    let initial_readings = initial_import.map(|i| i.readings).unwrap_or_default();
    let window = RwSignal::new(GlucoseWindow::default_for_trace(&initial_readings));
    let readings = RwSignal::new(initial_readings);
    let loaded_file_label = RwSignal::new(Option::<String>::None);
    let uploaded_full_payload = RwSignal::new(Option::<(String, String)>::None);
    let parsing_file = RwSignal::new(false);
    let csv_error = RwSignal::new(Option::<String>::None);
    let confirm_reset_hero = RwSignal::new(false);
    let confirm_reset_banner = RwSignal::new(false);

    let active_tab = RwSignal::new(DiabetesPanelTab::Overview);
    let chart_mode = RwSignal::new(DiabetesChartMode::WebGl3D);

    // Linked on-device tracking: mental health check-ins stay linked and overlaid
    // on the 3D/2D glucose chart by default so patients see mood + glucose patterns
    // without overloading either page, and can unlink anytime with one click.
    let opt_in_mood_overlay = RwSignal::new(true);
    let opt_in_checkins_source = RwSignal::new(sample_lingo_6mo_checkins());
    let has_personal_checkins = RwSignal::new(false);

    // Broader Diabetes Panel state (HbA1c/labs, medications/insulin, meal/hypo notes, care reminders).
    let diabetes_profile = RwSignal::new(DiabetesCareProfile::default());
    let new_lab_name = RwSignal::new("HbA1c (Lab)".to_string());
    let new_lab_value = RwSignal::new(String::new());
    let new_lab_date = RwSignal::new("2026-11-29".to_string());
    let new_lab_target = RwSignal::new("<7.0%".to_string());

    let new_med_name = RwSignal::new(String::new());
    let new_med_category = RwSignal::new("Insulin / Oral".to_string());
    let new_med_dose = RwSignal::new(String::new());
    let new_med_schedule = RwSignal::new(String::new());

    let new_event_category = RwSignal::new("Meal / Carbs".to_string());
    let new_event_detail = RwSignal::new(String::new());
    let profile_notice = RwSignal::new(Option::<String>::None);

    // Native mobile health bridge & encrypted personal vault (`moe.dabney.personal` only).
    let hc_status = RwSignal::new(Option::<HealthBridgeStatusUi>::None);
    let hc_busy = RwSignal::new(false);
    let hc_message = RwSignal::new(Option::<String>::None);
    let hc_error = RwSignal::new(Option::<String>::None);

    let vault_status = RwSignal::new(Option::<PersonalVaultStatusUi>::None);
    let vault_busy = RwSignal::new(false);
    let vault_notice = RwSignal::new(Option::<String>::None);

    // Configurable automated target-range glucose alerts.
    let alert_config = RwSignal::new(GlucoseAlertConfig::default());
    let alert_dispatch_state = RwSignal::new(AlertDispatchState::default());
    let browser_notif_perm = RwSignal::new(BrowserNotificationPermission::Unsupported);
    let app_alert_status = RwSignal::new(Option::<AppAlertStatusUi>::None);
    let alert_feedback = RwSignal::new(Option::<String>::None);

    // On-device LLM (Android AICore / Gemini Nano) + grounded Rust CGM reflection chat.
    let llm_status = RwSignal::new(Option::<LocalLlmStatusUi>::None);
    let use_local_llm = RwSignal::new(true);
    let llm_preparing = RwSignal::new(false);
    let llm_prepare_notice = RwSignal::new(Option::<String>::None);
    let chat_input = RwSignal::new(String::new());
    let chat_turns = RwSignal::new(Vec::<LocalChatTurn>::new());
    let chat_busy = RwSignal::new(false);
    let chat_error = RwSignal::new(Option::<String>::None);
    let next_chat_seq = RwSignal::new(1usize);

    let windowed_readings =
        Memo::new(move |_| readings.with(|r| slice_readings_window(r, window.get())));
    let range_alert_summary = Memo::new(move |_| {
        windowed_readings.with(|sliced| {
            alert_config.with(|cfg| {
                alert_dispatch_state.with(|st| evaluate_window_range_alerts(sliced, cfg, st))
            })
        })
    });
    let target_range_signal = Signal::derive(move || {
        let cfg = alert_config.get().sanitized();
        (cfg.low_mg_dl, cfg.high_mg_dl)
    });
    let health_connect_ready = Signal::derive(move || {
        hc_status
            .get()
            .is_some_and(|s| s.enabled && s.has_glucose_permission)
    });
    let personal_data_loaded = Signal::derive(move || loaded_file_label.get().is_some());
    let glucose_summary = Memo::new(move |_| {
        let nominal_h = readings.with(|full| nominal_window_hours_for_trace(full, window.get()));
        windowed_readings.with(|sliced| {
            summarize_commercial_glucose_with_window(
                sliced,
                detected_monitor.get(),
                source_unit.get(),
                measurement_method.get(),
                nominal_h,
            )
        })
    });
    let glucose_analytics = Memo::new(move |_| {
        windowed_readings.with(|sliced| {
            readings.with(|full| {
                analyze_glucose_trace(
                    sliced,
                    detected_monitor.get(),
                    measurement_method.get(),
                    Some(full),
                )
            })
        })
    });

    // Only surface mood check-ins to the 3D/2D chart, correlation log, or CGM chat
    // when the patient has explicitly enabled `opt_in_mood_overlay`.
    let active_overlay_checkins = Memo::new(move |_| {
        if !opt_in_mood_overlay.get() {
            return Vec::new();
        }
        readings
            .with(|r| opt_in_checkins_source.with(|c| slice_checkins_window(c, r, window.get())))
    });
    let correlations = Memo::new(move |_| {
        if !opt_in_mood_overlay.get() {
            return Vec::new();
        }
        windowed_readings
            .with(|r| active_overlay_checkins.with(|c| correlate_glucose_and_mood(r, c)))
    });

    let passport_summary = Memo::new(move |_| {
        let gs = glucose_summary.get();
        let ga = glucose_analytics.get();
        let w = window.get().label();
        let prof = diabetes_profile.get();
        build_diabetes_passport_summary(gs.as_ref(), &ga, w, &prof)
    });

    // Persist live DiabetesPassportSummary to localStorage on client updates so
    // `/clinical/patient` can immediately offer it inside the Portable Health Passport.
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    Effect::new(move |_| {
        let snap = passport_summary.get();
        save_json_to_storage(STORAGE_KEY_DIABETES_PASSPORT_SNAPSHOT, &snap);
    });

    let apply_parsed_glucose = move |parsed: CommercialGlucoseImport,
                                     source_label: Option<String>| {
        let is_personal_import = source_label.is_some();
        detected_monitor.set(parsed.monitor);
        source_unit.set(parsed.source_unit);
        measurement_method.set(parsed.method);
        import_diagnostics.set(Some(parsed.diagnostics));
        window.set(GlucoseWindow::default_for_trace(&parsed.readings));
        readings.set(parsed.readings);
        loaded_file_label.set(source_label);
        if is_personal_import && !has_personal_checkins.get_untracked() {
            opt_in_checkins_source.set(Vec::new());
        }
        csv_error.set(None);
    };

    let apply_glucose_text =
        move |raw: &str, hint: Option<GlucoseMonitor>, source_label: Option<String>| {
            match parse_commercial_glucose_input(raw, hint) {
                Ok(parsed) => apply_parsed_glucose(parsed, source_label),
                Err(err) => {
                    csv_error.set(Some(err));
                }
            }
        };

    let apply_csv = move |_| {
        if let Some((full_raw, label)) = uploaded_full_payload.get_untracked() {
            apply_glucose_text(&full_raw, monitor_hint.get(), Some(label));
        } else if let Some(sample) = sample_full_payload.get_untracked() {
            apply_glucose_text(sample, monitor_hint.get(), None);
        } else {
            let raw = csv_input.get();
            apply_glucose_text(&raw, monitor_hint.get(), None);
        }
    };

    let on_cgm_file_change = move |ev: leptos::ev::Event| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            use wasm_bindgen::closure::Closure;
            use wasm_bindgen::JsCast;

            let Some(target) = ev.target() else { return };
            let Ok(input_el) = target.dyn_into::<web_sys::HtmlInputElement>() else {
                return;
            };
            let Some(files) = input_el.files() else {
                return;
            };
            let Some(file) = files.get(0) else { return };
            let file_name = file.name();
            let file_kb = file.size() / 1024.0;
            let inferred_hint = monitor_hint
                .get()
                .or_else(|| monitor_hint_from_filename(&file_name));
            let Ok(reader) = web_sys::FileReader::new() else {
                csv_error.set(Some("Could not initialize browser FileReader.".into()));
                return;
            };
            parsing_file.set(true);
            csv_error.set(None);
            let onload = Closure::<dyn FnMut(web_sys::ProgressEvent)>::new(
                move |pe: web_sys::ProgressEvent| {
                    parsing_file.set(false);
                    let Some(t) = pe.target() else { return };
                    let Ok(r) = t.dyn_into::<web_sys::FileReader>() else {
                        return;
                    };
                    if let Ok(val) = r.result() {
                        if let Some(text) = val.as_string() {
                            let label = format!("{file_name} ({file_kb:.1} KB · on-device)");
                            uploaded_full_payload.set(Some((text.clone(), label.clone())));
                            sample_full_payload.set(None);
                            csv_input.set(compact_textarea_preview(&text));
                            match parse_commercial_glucose_input(&text, inferred_hint) {
                                Ok(parsed) => {
                                    if vault_status.get_untracked().is_some_and(|v| v.enabled) {
                                        let count = parsed.readings.len();
                                        let bridge_json = export_health_bridge_json_compact(
                                            &parsed,
                                            "local_file",
                                        );
                                        let save_label = label.clone();
                                        save_personal_vault(
                                            &PersonalVaultSaveUi {
                                                cgm_bridge_json: Some(bridge_json),
                                                cgm_source_label: Some(save_label),
                                                cgm_reading_count: Some(count),
                                                ..Default::default()
                                            },
                                            move |res| {
                                                if let Ok(updated) = res {
                                                    vault_status.set(Some(updated));
                                                    vault_notice.set(Some(
                                                        "Encrypted & cached imported glucose file in local vault."
                                                            .to_string(),
                                                    ));
                                                }
                                            },
                                        );
                                    }
                                    apply_parsed_glucose(parsed, Some(label));
                                }
                                Err(err) => {
                                    csv_error.set(Some(err));
                                }
                            }
                        }
                    }
                },
            );
            reader.set_onload(Some(onload.as_ref().unchecked_ref()));
            onload.forget();
            if reader.read_as_text(&file).is_err() {
                parsing_file.set(false);
                csv_error.set(Some("Could not read selected glucose file.".into()));
            }
        }
        #[cfg(not(any(feature = "hydrate", feature = "csr")))]
        let _ = ev;
    };

    let load_sample = move |sample: &'static str, sample_overlay: Vec<MentalHealthCheckIn>| {
        uploaded_full_payload.set(None);
        sample_full_payload.set(Some(sample));
        monitor_hint.set(None);
        csv_input.set(compact_textarea_preview(sample));
        match parse_commercial_glucose_input(sample, None) {
            Ok(parsed) => {
                if !has_personal_checkins.get_untracked() {
                    let trace_max_h = parsed.readings.last().map(|r| r.hour_offset).unwrap_or(0.0);
                    let bounded: Vec<MentalHealthCheckIn> = sample_overlay
                        .into_iter()
                        .filter(|c| c.hour_offset <= trace_max_h + 0.25)
                        .collect();
                    opt_in_checkins_source.set(bounded);
                }
                apply_parsed_glucose(parsed, None);
            }
            Err(err) => {
                csv_error.set(Some(err));
            }
        }
    };
    let load_monitor_preset = move |monitor: GlucoseMonitor| {
        load_sample(
            sample_csv_for_monitor(monitor),
            sample_checkins_for_monitor(monitor),
        );
    };
    let load_raw_preset = move |sample: &'static str| load_sample(sample, sample_checkins());

    let reset_sample = move |_| {
        confirm_reset_hero.set(false);
        confirm_reset_banner.set(false);
        opt_in_mood_overlay.set(true);
        diabetes_profile.set(DiabetesCareProfile::default());
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            let default_profile = DiabetesCareProfile::default();
            save_json_to_storage(STORAGE_KEY_DIABETES_MOOD_OVERLAY, &true);
            save_json_to_storage(STORAGE_KEY_DIABETES_PROFILE, &default_profile);
            if vault_status.get_untracked().is_some_and(|v| v.enabled) {
                if let Ok(encoded) = serde_json::to_string(&default_profile) {
                    save_personal_vault(
                        &PersonalVaultSaveUi {
                            diabetes_profile_json: Some(encoded),
                            ..Default::default()
                        },
                        move |res| {
                            if let Ok(updated) = res {
                                vault_status.set(Some(updated));
                            }
                        },
                    );
                }
            }
        }
        load_monitor_preset(GlucoseMonitor::AbbottLingo);
        hc_message.set(None);
        hc_error.set(None);
        alert_dispatch_state.set(AlertDispatchState::default());
        alert_feedback.set(None);
        profile_notice.set(Some("Reset Diabetes Panel to sample defaults.".into()));
    };

    let toggle_mood_overlay = move |_| {
        let next = !opt_in_mood_overlay.get_untracked();
        opt_in_mood_overlay.set(next);
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            save_json_to_storage(STORAGE_KEY_DIABETES_MOOD_OVERLAY, &next);
            if next {
                if let Some(saved_mh) = load_json_from_storage::<Vec<MentalHealthCheckIn>>(
                    STORAGE_KEY_MENTAL_HEALTH_CHECKINS,
                ) {
                    if !saved_mh.is_empty() {
                        has_personal_checkins.set(true);
                        opt_in_checkins_source.set(saved_mh);
                    }
                }
            }
        }
    };

    let refresh_health_connect_status = move || {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            probe_personal_health_bridge(move |status| {
                hc_status.set(Some(status));
            });
        }
    };

    let refresh_local_llm_status = move || {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            probe_local_llm(move |status| {
                llm_status.set(Some(status));
            });
        }
    };

    let refresh_app_alert_status = move || {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            probe_app_alerts(move |status| {
                app_alert_status.set(Some(status));
            });
        }
    };

    #[cfg(any(feature = "hydrate", feature = "csr"))]
    let dispatch_alert_to_os =
        move |event: &GlucoseAlertEvent, cfg: &GlucoseAlertConfig, is_test: bool| -> bool {
            let native_status = app_alert_status.get_untracked().filter(|s| s.enabled);
            if let Some(status) = native_status {
                if status.permission_granted && (is_test || cfg.app_notifications_enabled) {
                    let payload = AppAlertNotificationUi {
                        title: event.os_title.clone(),
                        body: event.os_body.clone(),
                        severity: if event.severity.is_urgent() {
                            "urgent".to_string()
                        } else {
                            "standard".to_string()
                        },
                        tag: event.tag.clone(),
                    };
                    send_app_alert_notification(&payload, move |res| match res {
                        Ok(outcome) if outcome.delivered => {
                            alert_feedback.set(Some(format!(
                                "Dispatched {}native alert notification ({}).",
                                if is_test { "test " } else { "" },
                                outcome.detail
                            )));
                        }
                        Ok(outcome) => {
                            alert_feedback.set(Some(format!(
                                "Native alert notification not delivered: {}",
                                outcome.detail
                            )));
                        }
                        Err(err) => {
                            alert_feedback
                                .set(Some(format!("Native alert notification error: {err}")));
                        }
                    });
                    return true;
                }
                if is_test {
                    alert_feedback.set(Some(
                        "Grant notification access first using \"Enable App Notifications\"."
                            .to_string(),
                    ));
                }
                return false;
            }

            let perm = query_browser_notification_permission();
            browser_notif_perm.set(perm);
            if perm == BrowserNotificationPermission::Granted
                && (is_test || cfg.browser_notifications_enabled)
            {
                match dispatch_browser_notification(event) {
                    Ok(()) => {
                        alert_feedback.set(Some(if is_test {
                            "Dispatched test browser notification.".to_string()
                        } else {
                            "Dispatched browser notification.".to_string()
                        }));
                        return true;
                    }
                    Err(err) => {
                        alert_feedback.set(Some(err));
                        return false;
                    }
                }
            }
            if is_test {
                let note = match perm {
                    BrowserNotificationPermission::Default => {
                        "Click \"Enable Browser Notifications\" first to allow test alerts."
                    }
                    BrowserNotificationPermission::Denied => {
                        "Browser notifications are blocked in browser site settings."
                    }
                    BrowserNotificationPermission::Unsupported => {
                        "Browser Notifications API is not supported in this browser."
                    }
                    BrowserNotificationPermission::Granted => {
                        "Browser notification permission is granted; enable notifications to test."
                    }
                };
                alert_feedback.set(Some(note.to_string()));
            }
            false
        };

    #[cfg(any(feature = "hydrate", feature = "csr"))]
    let persist_vault_update = move |payload: PersonalVaultSaveUi, saved_note: &'static str| {
        if vault_status.get_untracked().is_some_and(|v| v.enabled) {
            save_personal_vault(&payload, move |res| match res {
                Ok(updated) => {
                    vault_status.set(Some(updated));
                    vault_notice.set(Some(saved_note.to_string()));
                }
                Err(err) => {
                    vault_notice.set(Some(format!("Local vault save warning: {err}")));
                }
            });
        }
    };

    #[cfg(any(feature = "hydrate", feature = "csr"))]
    let persist_diabetes_profile =
        move |profile: &DiabetesCareProfile, saved_note: &'static str| {
            save_json_to_storage(STORAGE_KEY_DIABETES_PROFILE, profile);
            if let Ok(encoded) = serde_json::to_string(profile) {
                persist_vault_update(
                    PersonalVaultSaveUi {
                        diabetes_profile_json: Some(encoded),
                        ..Default::default()
                    },
                    saved_note,
                );
            }
        };

    // Hydrate saved Diabetes Panel state & opt-in preferences on client mount.
    Effect::new(move |_| {
        refresh_health_connect_status();
        refresh_local_llm_status();
        refresh_app_alert_status();
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            alert_config.set(load_alert_config_from_storage());
            browser_notif_perm.set(query_browser_notification_permission());
            if let Some(saved_opt_in) =
                load_json_from_storage::<bool>(STORAGE_KEY_DIABETES_MOOD_OVERLAY)
            {
                opt_in_mood_overlay.set(saved_opt_in);
            }
            if let Some(saved_prof) =
                load_json_from_storage::<DiabetesCareProfile>(STORAGE_KEY_DIABETES_PROFILE)
            {
                diabetes_profile.set(saved_prof);
            }
            if let Some(saved_mh) = load_json_from_storage::<Vec<MentalHealthCheckIn>>(
                STORAGE_KEY_MENTAL_HEALTH_CHECKINS,
            ) {
                if !saved_mh.is_empty() {
                    has_personal_checkins.set(true);
                    opt_in_checkins_source.set(saved_mh);
                }
            }
            probe_personal_vault(move |status| {
                let has_saved_data = status.has_cgm_snapshot
                    || status.chat_turn_count > 0
                    || status.has_diabetes_profile;
                vault_status.set(Some(status));
                if has_saved_data {
                    load_personal_vault(move |res| {
                        if let Ok(snap) = res {
                            if !snap.found {
                                return;
                            }
                            if let Some(cgm_json) = snap.cgm_bridge_json {
                                let label = snap
                                    .cgm_source_label
                                    .unwrap_or_else(|| "Encrypted Local Vault".to_string());
                                let restored_label = format!("{label} · restored from local vault");
                                uploaded_full_payload
                                    .set(Some((cgm_json.clone(), restored_label.clone())));
                                sample_full_payload.set(None);
                                csv_input.set(compact_textarea_preview(&cgm_json));
                                apply_glucose_text(&cgm_json, None, Some(restored_label));
                            }
                            if let Some(prof_raw) = snap.diabetes_profile_json {
                                if let Ok(restored_prof) =
                                    serde_json::from_str::<DiabetesCareProfile>(&prof_raw)
                                {
                                    save_json_to_storage(
                                        STORAGE_KEY_DIABETES_PROFILE,
                                        &restored_prof,
                                    );
                                    diabetes_profile.set(restored_prof);
                                }
                            }
                            if let Some(chat_raw) = snap.chat_history_json {
                                if let Ok(restored) =
                                    serde_json::from_str::<Vec<LocalChatTurn>>(&chat_raw)
                                {
                                    next_chat_seq.set(restored.len() + 1);
                                    chat_turns.set(restored);
                                }
                            }
                            vault_notice.set(Some(
                                "Restored encrypted personal Diabetes & CGM data from local vault."
                                    .to_string(),
                            ));
                        }
                    });
                }
            });
        }
    });

    // Automated OS/browser alert dispatch strictly gated on personal loaded data.
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    Effect::new(move |_| {
        let is_personal = loaded_file_label.with(|l| l.is_some());
        let cfg = alert_config.get().sanitized();
        let native_status = app_alert_status.get();
        let browser_perm = browser_notif_perm.get();
        if !is_personal || !cfg.enabled {
            return;
        }
        let native_enabled = native_status.as_ref().is_some_and(|s| s.enabled);
        let can_dispatch_channel = if native_enabled {
            native_status.as_ref().is_some_and(|s| s.permission_granted)
                && cfg.app_notifications_enabled
        } else {
            browser_perm == BrowserNotificationPermission::Granted
                && cfg.browser_notifications_enabled
        };
        if !can_dispatch_channel {
            return;
        }
        let prev_state = alert_dispatch_state.get_untracked();
        let check = readings.with(|r| evaluate_latest_reading_alert(r, &cfg, &prev_state));
        if check.should_dispatch_os {
            if let Some(event) = check.active_alert.as_ref() {
                if dispatch_alert_to_os(event, &cfg, false) {
                    alert_dispatch_state.set(check.next_dispatch_state);
                }
            }
        }
    });

    // Periodic foreground Health Connect sync (`moe.dabney.personal` only).
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    {
        use std::cell::RefCell;
        use wasm_bindgen::closure::Closure;
        use wasm_bindgen::JsCast;

        let auto_poll_interval_id = RwSignal::new(Option::<i32>::None);
        let auto_poll_closure =
            StoredValue::new_local(RefCell::new(Option::<Closure<dyn FnMut()>>::None));

        let clear_auto_poll_interval = move || {
            if let Some(id) = auto_poll_interval_id.get_untracked() {
                if let Some(win) = web_sys::window() {
                    win.clear_interval_with_handle(id);
                }
                auto_poll_interval_id.set(None);
            }
            auto_poll_closure.with_value(|slot| {
                slot.borrow_mut().take();
            });
        };

        on_cleanup(move || {
            clear_auto_poll_interval();
        });

        let auto_poll_schedule = Memo::new(move |_| {
            let ready = health_connect_ready.get();
            let cfg = alert_config.get().sanitized();
            (ready, cfg.enabled, cfg.auto_poll_minutes)
        });

        Effect::new(move |_| {
            let (ready, enabled, poll_minutes) = auto_poll_schedule.get();
            clear_auto_poll_interval();
            if !(ready && enabled && poll_minutes > 0) {
                return;
            }
            let Some(win) = web_sys::window() else {
                return;
            };
            let interval_ms = (poll_minutes as i32).saturating_mul(60_000);
            let callback = Closure::<dyn FnMut()>::new(move || {
                if hc_busy.get_untracked() {
                    return;
                }
                let platform_kind = hc_status
                    .get_untracked()
                    .map(|s| s.platform_kind())
                    .unwrap_or(crate::health_bridge::HealthBridgePlatform::AndroidHealthConnect);
                let platform_name = platform_kind.display_name();

                let args = js_sys::Object::new();
                let _ = js_sys::Reflect::set(
                    &args,
                    &wasm_bindgen::JsValue::from_str("days"),
                    &wasm_bindgen::JsValue::from_f64(1.0),
                );
                hc_busy.set(true);
                invoke_tauri_command::<HealthBridgeReadUi, _>(
                    "health_connect_read_glucose",
                    Some(args),
                    move |res| {
                        hc_busy.set(false);
                        if let Ok(resp) = res {
                            if resp.record_count == 0 {
                                return;
                            }
                            if let Ok(parsed) =
                                parse_commercial_glucose_input(&resp.bridge_json, None)
                            {
                                let already_personal = loaded_file_label.get_untracked().is_some();
                                let existing_span_h =
                                    readings.with_untracked(|r| match (r.first(), r.last()) {
                                        (Some(a), Some(b)) => {
                                            (b.hour_offset - a.hour_offset).max(0.0)
                                        }
                                        _ => 0.0,
                                    });
                                if !already_personal || existing_span_h <= 30.0 {
                                    let sources_label = if resp.sources.is_empty() {
                                        platform_name.to_string()
                                    } else {
                                        resp.sources.join(", ")
                                    };
                                    let banner_label = format!(
                                        "{platform_name} ({} readings · {} · auto-check 24h · on-device)",
                                        resp.record_count, sources_label
                                    );
                                    apply_parsed_glucose(parsed, Some(banner_label));
                                } else {
                                    let existing_bounds = readings.with_untracked(|r| {
                                        let first_utc = r
                                            .first()
                                            .and_then(|x| parse_timestamp(&x.timestamp, None))
                                            .map(|p| p.utc_minutes);
                                        let last_utc = r
                                            .last()
                                            .and_then(|x| parse_timestamp(&x.timestamp, None))
                                            .map(|p| p.utc_minutes);
                                        (first_utc, last_utc)
                                    });
                                    if let (Some(first_utc), Some(last_utc)) = existing_bounds {
                                        let newer: Vec<LingoReading> = parsed
                                            .readings
                                            .into_iter()
                                            .filter_map(|mut rd| {
                                                let utc = parse_timestamp(&rd.timestamp, None)?
                                                    .utc_minutes;
                                                if utc > last_utc + 1e-6 {
                                                    rd.hour_offset = (utc - first_utc) / 60.0;
                                                    Some(rd)
                                                } else {
                                                    None
                                                }
                                            })
                                            .collect();
                                        if !newer.is_empty() {
                                            readings.update(|list| list.extend(newer));
                                        }
                                    }
                                }
                            }
                        }
                    },
                );
            });

            if let Ok(id) = win.set_interval_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                interval_ms,
            ) {
                auto_poll_interval_id.set(Some(id));
                auto_poll_closure.with_value(|slot| {
                    *slot.borrow_mut() = Some(callback);
                });
            }
        });
    }

    let request_browser_alerts_permission = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            request_browser_notification_permission(move |perm| {
                browser_notif_perm.set(perm);
                match perm {
                    BrowserNotificationPermission::Granted => {
                        let mut next = alert_config.get_untracked();
                        next.browser_notifications_enabled = true;
                        let sanitized = next.sanitized();
                        alert_config.set(sanitized.clone());
                        save_alert_config_to_storage(&sanitized);
                        alert_feedback.set(Some(
                            "Browser notifications enabled for personal glucose range alerts."
                                .to_string(),
                        ));
                    }
                    BrowserNotificationPermission::Denied => {
                        alert_feedback.set(Some(
                            "Browser notifications are blocked in site settings.".to_string(),
                        ));
                    }
                    BrowserNotificationPermission::Default => {
                        alert_feedback.set(Some(
                            "Browser notification permission request was dismissed.".to_string(),
                        ));
                    }
                    BrowserNotificationPermission::Unsupported => {
                        alert_feedback.set(Some(
                            "Browser Notifications API is unsupported in this browser.".to_string(),
                        ));
                    }
                }
            });
        }
    });

    let request_native_app_alerts_permission = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            request_app_alert_permission(move |res| match res {
                Ok(outcome) => {
                    if outcome.granted {
                        let mut next = alert_config.get_untracked();
                        next.app_notifications_enabled = true;
                        let sanitized = next.sanitized();
                        alert_config.set(sanitized.clone());
                        save_alert_config_to_storage(&sanitized);
                        alert_feedback.set(Some(
                            "Native app notifications enabled for personal glucose alerts."
                                .to_string(),
                        ));
                    } else {
                        alert_feedback.set(Some(format!(
                            "Native app notification permission not granted ({}).",
                            outcome.status
                        )));
                    }
                    refresh_app_alert_status();
                }
                Err(err) => {
                    alert_feedback.set(Some(format!(
                        "Could not request app notification permission: {err}"
                    )));
                }
            });
        }
    });

    let send_test_glucose_alert = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            let cfg = alert_config.get_untracked().sanitized();
            let event = build_test_alert_event(&cfg);
            let _ = dispatch_alert_to_os(&event, &cfg, true);
        }
    });

    let wipe_vault_now = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            vault_busy.set(true);
            wipe_personal_vault(move |res| {
                vault_busy.set(false);
                match res {
                    Ok(empty_status) => {
                        vault_status.set(Some(empty_status));
                        opt_in_mood_overlay.set(true);
                        diabetes_profile.set(DiabetesCareProfile::default());
                        if let Some(storage) =
                            web_sys::window().and_then(|w| w.local_storage().ok().flatten())
                        {
                            let _ = storage.remove_item(STORAGE_KEY_DIABETES_PROFILE);
                            let _ = storage.remove_item(STORAGE_KEY_DIABETES_PASSPORT_SNAPSHOT);
                            let _ = storage.remove_item(STORAGE_KEY_DIABETES_MOOD_OVERLAY);
                        }
                        load_monitor_preset(GlucoseMonitor::AbbottLingo);
                        chat_turns.set(Vec::new());
                        hc_message.set(None);
                        hc_error.set(None);
                        alert_dispatch_state.set(AlertDispatchState::default());
                        alert_feedback.set(None);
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

    let prepare_local_llm_now = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            llm_preparing.set(true);
            llm_prepare_notice.set(Some(
                "Requesting Gemini Nano download via Android AICore…".to_string(),
            ));
            prepare_local_llm(move |res| {
                llm_preparing.set(false);
                match res {
                    Ok(outcome) => {
                        llm_prepare_notice.set(Some(outcome.detail));
                        refresh_local_llm_status();
                    }
                    Err(err) => {
                        llm_prepare_notice.set(Some(err));
                    }
                }
            });
        }
    });

    let send_cgm_chat = Callback::new(move |question: String| {
        let trimmed = question.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        chat_error.set(None);

        let current_monitor = detected_monitor.get_untracked();
        let current_diag = import_diagnostics.get_untracked();
        // Respect the opt-in decoupling rule: only pass mood check-ins to CGM AI chat
        // if the patient explicitly enabled `opt_in_mood_overlay`.
        let current_checkins = active_overlay_checkins.get_untracked();
        let summary = glucose_summary.get_untracked();
        let analytics = glucose_analytics.get_untracked();
        let facts = collect_cgm_grounding_facts_with_analytics(
            current_monitor,
            summary.as_ref(),
            current_diag.as_ref(),
            Some(&analytics),
            &current_checkins,
        );
        let fallback_answer = synthesize_grounded_cgm_answer_with_analytics(
            &trimmed,
            current_monitor,
            summary.as_ref(),
            current_diag.as_ref(),
            Some(&analytics),
            &current_checkins,
        );
        let fallback_steps = build_cgm_agent_steps(
            &trimmed,
            current_monitor,
            summary.as_ref(),
            current_diag.as_ref(),
            &current_checkins,
            false,
        );

        let turn_id = format!("cgm-chat-{}", next_chat_seq.get_untracked());
        next_chat_seq.update(|n| *n += 1);

        let try_aicore = use_local_llm.get_untracked()
            && llm_status
                .get_untracked()
                .is_some_and(|s| s.enabled && s.availability == "available");

        #[cfg(any(feature = "hydrate", feature = "csr"))]
        if try_aicore {
            let recent = chat_turns.get_untracked();
            let aicore_steps = build_cgm_agent_steps(
                &trimmed,
                current_monitor,
                summary.as_ref(),
                current_diag.as_ref(),
                &current_checkins,
                true,
            );
            let prompt = build_personal_cgm_chat_prompt_with_analytics(
                &trimmed,
                current_monitor,
                summary.as_ref(),
                current_diag.as_ref(),
                Some(&analytics),
                &current_checkins,
                &recent,
            );
            chat_busy.set(true);
            generate_local_llm(&prompt, Some(420), move |res| {
                chat_busy.set(false);
                let turn = match res {
                    Ok(gen) => LocalChatTurn {
                        id: turn_id,
                        question: trimmed,
                        answer: gen.text,
                        engine_label: format!("{} · On-Device", gen.model_name),
                        latency_ms: Some(gen.latency_ms),
                        grounding_facts: facts,
                        tool_steps: aicore_steps,
                    },
                    Err(err) => {
                        chat_error.set(Some(format!(
                            "Gemini Nano unavailable for this turn ({err}); answered via grounded local Rust."
                        )));
                        LocalChatTurn {
                            id: turn_id,
                            question: trimmed,
                            answer: fallback_answer,
                            engine_label: "Grounded Rust (AICore fallback)".to_string(),
                            latency_ms: None,
                            grounding_facts: facts,
                            tool_steps: fallback_steps,
                        }
                    }
                };
                chat_turns.update(|list| {
                    list.push(turn);
                    if list.len() > 24 {
                        let excess = list.len() - 24;
                        list.drain(0..excess);
                    }
                });
                if let Ok(encoded) = serde_json::to_string(&chat_turns.get_untracked()) {
                    persist_vault_update(
                        PersonalVaultSaveUi {
                            chat_history_json: Some(encoded),
                            ..Default::default()
                        },
                        "Saved encrypted chat turn to local vault.",
                    );
                }
            });
            return;
        }

        let _ = try_aicore;
        let turn = LocalChatTurn {
            id: turn_id,
            question: trimmed,
            answer: fallback_answer,
            engine_label: "Grounded Rust · On-Device".to_string(),
            latency_ms: None,
            grounding_facts: facts,
            tool_steps: fallback_steps,
        };
        chat_turns.update(|list| {
            list.push(turn);
            if list.len() > 24 {
                let excess = list.len() - 24;
                list.drain(0..excess);
            }
        });
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        if let Ok(encoded) = serde_json::to_string(&chat_turns.get_untracked()) {
            persist_vault_update(
                PersonalVaultSaveUi {
                    chat_history_json: Some(encoded),
                    ..Default::default()
                },
                "Saved encrypted chat turn to local vault.",
            );
        }
    });

    let clear_cgm_chat = Callback::new(move |()| {
        chat_turns.set(Vec::new());
        chat_error.set(None);
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        persist_vault_update(
            PersonalVaultSaveUi {
                chat_history_json: Some("[]".to_string()),
                ..Default::default()
            },
            "Cleared chat thread in encrypted local vault.",
        );
    });

    let request_health_connect_permission = Callback::new(move |()| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            let platform_name = hc_status
                .get()
                .map(|s| s.platform_kind().display_name())
                .unwrap_or("Health Connect");
            hc_busy.set(true);
            hc_error.set(None);
            hc_message.set(None);
            invoke_tauri_command::<HealthBridgePermissionUi, _>(
                "health_connect_request_permission",
                None,
                move |res| {
                    hc_busy.set(false);
                    match res {
                        Ok(outcome) => {
                            if outcome.granted {
                                hc_message.set(Some(format!(
                                    "{platform_name} blood glucose access granted ({} permission{} active).",
                                    outcome.granted_permissions.len(),
                                    if outcome.granted_permissions.len() == 1 {
                                        ""
                                    } else {
                                        "s"
                                    }
                                )));
                            } else {
                                hc_error.set(Some(format!(
                                    "Blood glucose read access was not granted in {platform_name}."
                                )));
                            }
                            refresh_health_connect_status();
                        }
                        Err(err) => {
                            hc_error.set(Some(err));
                        }
                    }
                },
            );
        }
    });

    let sync_health_connect_days = Callback::new(move |days: u32| {
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            use js_sys::{Object, Reflect};
            use wasm_bindgen::JsValue;

            let platform_kind = hc_status
                .get()
                .map(|s| s.platform_kind())
                .unwrap_or(crate::health_bridge::HealthBridgePlatform::AndroidHealthConnect);
            let platform_name = platform_kind.display_name();

            hc_busy.set(true);
            hc_error.set(None);
            hc_message.set(None);

            let args = Object::new();
            let _ = Reflect::set(
                &args,
                &JsValue::from_str("days"),
                &JsValue::from_f64(f64::from(days)),
            );

            invoke_tauri_command::<HealthBridgeReadUi, _>(
                "health_connect_read_glucose",
                Some(args),
                move |res| {
                    hc_busy.set(false);
                    match res {
                        Ok(resp) => {
                            if resp.record_count == 0 {
                                hc_message.set(Some(platform_kind.empty_sync_hint(days)));
                                return;
                            }
                            let sources_label = if resp.sources.is_empty() {
                                platform_name.to_string()
                            } else {
                                resp.sources.join(", ")
                            };
                            let banner_label = format!(
                                "{platform_name} ({} readings · {} · last {days}d · on-device)",
                                resp.record_count, sources_label
                            );
                            uploaded_full_payload
                                .set(Some((resp.bridge_json.clone(), banner_label.clone())));
                            sample_full_payload.set(None);
                            csv_input.set(compact_textarea_preview(&resp.bridge_json));
                            apply_glucose_text(&resp.bridge_json, None, Some(banner_label.clone()));
                            persist_vault_update(
                                PersonalVaultSaveUi {
                                    cgm_bridge_json: Some(resp.bridge_json.clone()),
                                    cgm_source_label: Some(banner_label),
                                    cgm_reading_count: Some(resp.record_count),
                                    ..Default::default()
                                },
                                "Encrypted & cached synced CGM snapshot in local vault.",
                            );
                            hc_message.set(Some(format!(
                                "Synced {} blood glucose readings locally from {sources_label} (last {days} days).",
                                resp.record_count
                            )));
                        }
                        Err(err) => {
                            hc_error.set(Some(err));
                        }
                    }
                },
            );
        }
        #[cfg(not(any(feature = "hydrate", feature = "csr")))]
        let _ = days;
    });

    // Broader Diabetes Panel form handlers (labs, meds, carb/hypo events, care reminders).
    let add_lab = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let name = new_lab_name.get().trim().to_string();
        let val = new_lab_value.get().trim().to_string();
        if name.is_empty() || val.is_empty() {
            return;
        }
        let date = new_lab_date.get().trim().to_string();
        let target = new_lab_target.get().trim().to_string();
        diabetes_profile.update(|p| {
            let idx = p.labs.len() + 1;
            p.labs.insert(
                0,
                MetabolicLabEntry {
                    id: format!("lab-{idx}"),
                    date: if date.is_empty() {
                        "2026-11-29".into()
                    } else {
                        date
                    },
                    name,
                    value: val,
                    target: if target.is_empty() {
                        "—".into()
                    } else {
                        target
                    },
                },
            );
            #[cfg(any(feature = "hydrate", feature = "csr"))]
            persist_diabetes_profile(p, "Saved encrypted diabetes lab to local vault.");
        });
        new_lab_value.set(String::new());
        profile_notice.set(Some(
            "Saved metabolic lab locally and updated Health Passport snapshot.".into(),
        ));
    };

    let add_med = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let name = new_med_name.get().trim().to_string();
        let dose = new_med_dose.get().trim().to_string();
        if name.is_empty() || dose.is_empty() {
            return;
        }
        let category = new_med_category.get().trim().to_string();
        let schedule = new_med_schedule.get().trim().to_string();
        diabetes_profile.update(|p| {
            let idx = p.medications.len() + 1;
            p.medications.push(DiabetesMedicationEntry {
                id: format!("dmed-{idx}"),
                name,
                category: if category.is_empty() {
                    "Diabetes Med".into()
                } else {
                    category
                },
                dose,
                schedule: if schedule.is_empty() {
                    "As directed".into()
                } else {
                    schedule
                },
            });
            #[cfg(any(feature = "hydrate", feature = "csr"))]
            persist_diabetes_profile(p, "Saved encrypted diabetes medication to local vault.");
        });
        new_med_name.set(String::new());
        new_med_dose.set(String::new());
        new_med_schedule.set(String::new());
        profile_notice.set(Some(
            "Saved diabetes medication locally and updated Health Passport snapshot.".into(),
        ));
    };

    let add_event = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let detail = new_event_detail.get().trim().to_string();
        if detail.is_empty() {
            return;
        }
        let category = new_event_category.get().trim().to_string();
        diabetes_profile.update(|p| {
            let idx = p.events.len() + 1;
            p.events.insert(
                0,
                DiabetesEventNote {
                    id: format!("dev-{idx}"),
                    recorded_at: "2026-11-29 09:00".into(),
                    category,
                    detail,
                },
            );
            #[cfg(any(feature = "hydrate", feature = "csr"))]
            persist_diabetes_profile(p, "Saved encrypted diabetes note to local vault.");
        });
        new_event_detail.set(String::new());
        profile_notice.set(Some("Logged diabetes care note on-device.".into()));
    };

    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let page_container_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        "mx-auto max-w-6xl overflow-x-clip px-4 pt-6 pb-28 sm:px-6 sm:pt-10"
    } else {
        "mx-auto max-w-6xl overflow-x-clip px-4 py-8 sm:px-6 sm:py-12"
    };

    view! {
        <Title text="Curie Mobile — Diabetes Panel & Continuous Glucose Tracking | dabney.moe" />
        <Meta
            name="description"
            content="Dedicated local-first Diabetes Panel combining commercial CGM analytics (Abbott Lingo, FreeStyle Libre, Dexcom Clarity/Stelo, Medtronic, Eversense, Tandem, Glooko/Tidepool), ADA 5-band TIR, 24h AGP, GMI, GRI, interactive 3D/2D glucose visualization, lab HbA1c, insulin & medications, alerts, and Health Passport export."
        />
        <Link rel="canonical" href="https://dabney.moe/clinical/diabetes" />

        <NavBar />

        <div data-diabetes-panel-page="true" class=page_container_cls>
            // Hero
            <div class="mb-8 flex flex-col gap-6 border-b border-white/10 pb-8 md:flex-row md:items-end md:justify-between">
                <div class="flex max-w-2xl items-start gap-4">
                    <DabneyCrestBadge size=CrestSize::Lg decorative=false />
                    <div>
                        <p class="mb-2 text-xs font-semibold uppercase tracking-widest text-cyan-400">
                            {move || t(locale.get(), Msg::DiabetesEyebrow)}
                        </p>
                        <h1 class="text-3xl font-bold tracking-tight text-white sm:text-4xl">
                            {move || t(locale.get(), Msg::DiabetesTitle)}
                        </h1>
                        <p class="mt-3 text-base leading-relaxed text-slate-300">
                            "Understand your wearable blood sugar sensor (CGM) or meter exports (Abbott Lingo, FreeStyle Libre, Dexcom G6/G7/Stelo, Medtronic, Eversense, Tandem, Glooko/Tidepool, Apple Health, Health Connect) alongside your 3-month average blood sugar lab (HbA1c), insulin & diabetes medications, target-range alerts, and interactive 3D/2D glucose views—kept strictly on your device in an uncluttered workspace that stays linked with your on-device mood & anxiety check-ins by default (unlink anytime)."
                        </p>
                    </div>
                </div>
                <div class="flex flex-wrap items-center gap-3">
                    <A
                        href="/clinical/patient?preset=endocrinology"
                        attr:class="inline-flex items-center gap-2 rounded-full bg-emerald-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400"
                    >
                        "Share in Health Passport →"
                    </A>
                    <A
                        href="/clinical/physician"
                        attr:class="inline-flex items-center gap-2 rounded-full bg-cyan-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400"
                    >
                        {move || t(locale.get(), Msg::MhOpenClinic)}
                    </A>
                    {move || if confirm_reset_hero.get() {
                        view! {
                            <div class="flex flex-wrap items-center gap-1.5 rounded-full border border-rose-400/40 bg-rose-950/60 px-3 py-1">
                                <span class="text-xs text-rose-100">"Reset Diabetes Panel?"</span>
                                <button
                                    type="button"
                                    on:click=reset_sample
                                    class="min-h-[34px] rounded-full bg-rose-500 px-3 py-1 text-xs font-semibold text-white transition hover:bg-rose-400"
                                >
                                    "Confirm reset"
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

            <div class="mb-4">
                <ClinicalSuiteSwitcher />
            </div>

            // Diabetes Panel section tabs
            <div
                role="navigation"
                aria-label="Diabetes panel sections"
                class="mb-6 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-white/10 bg-slate-900/75 px-3 py-2.5"
            >
                <div class="flex flex-wrap items-center gap-1.5" role="tablist" aria-label="Diabetes sections">
                    {DiabetesPanelTab::ALL.iter().copied().map(|tab| {
                        let is_active = move || active_tab.get() == tab;
                        view! {
                            <button
                                type="button"
                                role="tab"
                                aria-selected=move || is_active().to_string()
                                on:click=move |_| active_tab.set(tab)
                                class=move || {
                                    if is_active() {
                                        "min-h-[38px] rounded-full bg-cyan-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition"
                                    } else {
                                        "min-h-[38px] rounded-full border border-white/10 bg-white/[0.03] px-3.5 py-1.5 text-xs font-medium text-slate-200 transition hover:border-white/25 hover:bg-white/[0.08] hover:text-white"
                                    }
                                }
                            >
                                {tab.label()}
                            </button>
                        }
                    }).collect_view()}
                </div>
                <span class="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-3 py-1 text-[11px] font-medium text-emerald-200">
                    "Passport snapshot synced locally"
                </span>
            </div>

            // Optional native mobile health bridge & local encrypted vault (`moe.dabney.personal` only)
            {move || {
                hc_status.get().filter(|s| s.enabled).map(|status| {
                    view! {
                        <HealthConnectSyncCard
                            status=status
                            busy=hc_busy
                            message=hc_message
                            error=hc_error
                            on_request_permission=request_health_connect_permission
                            on_sync_days=sync_health_connect_days
                        />
                    }
                })
            }}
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

            // Sample vs personal CGM trace banner
            {move || {
                if let Some(label) = loaded_file_label.get() {
                    view! {
                        <div class="mb-6 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-3 text-xs text-emerald-100">
                            <div class="flex items-center gap-2">
                                <span class="inline-block h-2 w-2 rounded-full bg-emerald-400"></span>
                                <span>
                                    <strong>"Local personal CGM trace loaded: "</strong>
                                    {label}
                                    " — stays strictly on this device."
                                </span>
                            </div>
                            {move || if confirm_reset_banner.get() {
                                view! {
                                    <div class="flex flex-wrap items-center gap-1.5 rounded-full border border-rose-400/40 bg-rose-950/60 px-2.5 py-1">
                                        <span class="text-[11px] text-rose-100">"Clear personal trace?"</span>
                                        <button
                                            type="button"
                                            on:click=reset_sample
                                            class="min-h-[34px] rounded-full bg-rose-500 px-3 py-1 text-xs font-semibold text-white transition hover:bg-rose-400"
                                        >
                                            "Confirm wipe"
                                        </button>
                                        <button
                                            type="button"
                                            on:click=move |_| confirm_reset_banner.set(false)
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
                                        on:click=move |_| confirm_reset_banner.set(true)
                                        class="min-h-[36px] rounded-full border border-emerald-300/40 bg-slate-950/60 px-3 py-1 font-semibold text-emerald-200 transition hover:bg-emerald-500/20"
                                    >
                                        "Wipe & restore synthetic sample"
                                    </button>
                                }.into_any()
                            }}
                        </div>
                    }.into_any()
                } else {
                    let monitor_name = detected_monitor.get().display_name();
                    view! {
                        <div
                            data-sample-mode-banner="true"
                            role="status"
                            class="mb-6 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cyan-400/30 bg-cyan-500/10 px-4 py-3.5 text-xs text-cyan-100"
                        >
                            <div class="space-y-1">
                                <p class="font-semibold text-white">
                                    {format!("Viewing sample {monitor_name} Diabetes Panel — Upload your wearable sensor (CGM) file ↓")}
                                </p>
                                <p class="text-[11px] text-cyan-100/85">
                                    "1. Import blood sugar sensor (CGM) or meter data · 2. Log 3-month lab HbA1c, insulin & medications · 3. Share an Endocrinology-ready Health Passport."
                                </p>
                            </div>
                            <button
                                type="button"
                                on:click=move |_| {
                                    if !matches!(
                                        active_tab.get_untracked(),
                                        DiabetesPanelTab::CgmImport | DiabetesPanelTab::All
                                    ) {
                                        active_tab.set(DiabetesPanelTab::CgmImport);
                                    }
                                    crate::chart_citations::scroll_to_record_anchor("cgm-import");
                                }
                                class="inline-flex min-h-[38px] shrink-0 cursor-pointer items-center rounded-full bg-cyan-400 px-4 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-cyan-300"
                            >
                                {move || t(locale.get(), Msg::MhUploadCgmCta)}
                            </button>
                        </div>
                    }.into_any()
                }
            }}

            <div class="mb-6">
                <PlainLanguageGlossary topic=GlossaryTopic::Diabetes />
            </div>

            // 5-Card Diabetes KPI Strip (strictly Diabetes & Metabolic metrics — no mental health KPI mixed in)
            <div class:hidden=move || {
                !matches!(
                    active_tab.get(),
                    DiabetesPanelTab::Overview | DiabetesPanelTab::All
                )
            }>
                {move || {
                    let summary = glucose_summary.get();
                    let analytics = glucose_analytics.get();
                    let prof = diabetes_profile.get();
                    let ep = &analytics.episode_counts;

                    let mean_value = summary
                        .as_ref()
                        .map(|s| {
                            let prefix = if s.ceiling_capped_readings > 0 { "≥" } else { "" };
                            format!("{prefix}{:.0} mg/dL · {prefix}{:.1}%", s.mean_mg_dl, s.gmi_percent)
                        })
                        .unwrap_or_else(|| "—".to_string());
                    let mean_detail = summary
                        .as_ref()
                        .map(|s| {
                            if s.ceiling_capped_readings > 0 {
                                format!("Median {:.0} · (≥ clipped · {:.0}% at cap)", s.median_mg_dl, s.ceiling_capped_pct)
                            } else {
                                format!("Median {:.0} · Range {:.0}–{:.0}", s.median_mg_dl, s.min_mg_dl, s.max_mg_dl)
                            }
                        })
                        .unwrap_or_default();

                    let cv_detail = summary
                        .as_ref()
                        .map(|s| {
                            if s.ceiling_capped_readings > 0 {
                                format!("Spread (SD) {:.1} · clipped by cap (<36% goal)", s.std_dev_mg_dl)
                            } else {
                                format!("Spread (SD) {:.1} mg/dL (goal <36%)", s.std_dev_mg_dl)
                            }
                        })
                        .unwrap_or_default();

                    let gri_value = summary
                        .as_ref()
                        .map(|s| {
                            let prefix = if s.ceiling_capped_readings > 0 { "≥" } else { "" };
                            format!("{prefix}{:.0} / 100", s.gri_score)
                        })
                        .unwrap_or_else(|| "—".to_string());
                    let gri_detail = summary
                        .as_ref()
                        .map(|s| {
                            format!(
                                "{} · {} low(s) · {} >140 spike(s)",
                                s.gri_zone.label(),
                                ep.level1_hypo_count,
                                ep.lingo_excursion_gt_140_count
                            )
                        })
                        .unwrap_or_default();

                    let hba1c_entry = prof.labs.iter().find(|l| {
                        let lower = l.name.to_ascii_lowercase();
                        lower.contains("hba1c") || lower.contains("a1c")
                    });
                    let hba1c_val = hba1c_entry
                        .map(|l| l.value.clone())
                        .unwrap_or_else(|| "—".into());
                    let hba1c_detail = format!(
                        "{} · {} active med(s)",
                        hba1c_entry.map(|l| l.date.as_str()).unwrap_or("No lab logged"),
                        prof.medications.len()
                    );

                    view! {
                        <div class="mb-8 grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
                            <MetricCard
                                label="Avg. Blood Sugar & Est. A1c (GMI)"
                                value=mean_value
                                detail=mean_detail
                                accent="text-cyan-300"
                                tip_term="GMI (Estimated A1c)"
                                tip_text="Glucose Management Indicator (GMI) turns your average sensor blood sugar into an estimated 3-month A1c number. Most non-pregnant adults aim for under 7.0%."
                            />
                            <MetricCard
                                label="Time in Healthy Range (TIR / Tight)"
                                value=summary.as_ref().map(|s| format!("{:.0}% / {:.0}%", s.tir_70_180_pct, s.titr_70_140_pct)).unwrap_or_else(|| "—".to_string())
                                detail=summary.as_ref().map(|s| format!("Wear {:.0}% · {} readings", s.estimated_active_wear_pct, s.reading_count)).unwrap_or_default()
                                accent="text-emerald-300"
                                tip_term="TIR & TITR"
                                tip_text="% of time your blood sugar stayed in the healthy 70–180 mg/dL zone (Time in Range, usual goal ≥70%) and the narrower 70–140 mg/dL stability band (Time in Tight Range)."
                            />
                            <MetricCard
                                label="How Steady Readings Stay (CV% / MAGE)"
                                value=summary.as_ref().map(|s| format!("{:.1}% · {:.0}", s.cv_percent, s.mage_mg_dl)).unwrap_or_else(|| "—".to_string())
                                detail=cv_detail
                                accent="text-amber-300"
                                tip_term="CV%, SD & MAGE"
                                tip_text="Measures how big your blood sugar ups and downs are. Coefficient of Variation (CV%) under 36% usually means steady, calmer readings; MAGE tracks typical swing size."
                            />
                            <MetricCard
                                label="Low / High Risk Score (GRI)"
                                value=gri_value
                                detail=gri_detail
                                accent="text-rose-300"
                                tip_term="GRI (Glycemia Risk Index)"
                                tip_text="A 0–100 overall score combining both low and high blood sugar exposure. Lower scores mean calmer, lower-risk days."
                            />
                            <MetricCard
                                label="3-Month Blood Sugar Lab (HbA1c)"
                                value=hba1c_val
                                detail=hba1c_detail
                                accent="text-sky-300"
                                tip_term="Lab HbA1c"
                                tip_text="Your 3-month average blood sugar blood test from a doctor's lab, shown alongside your active diabetes medications and insulin."
                            />
                        </div>
                    }
                }}

                // Sensor saturation caveat banner
                {move || {
                    glucose_summary.get().map(|summary| view! {
                        <SensorSaturationBanner summary=summary diagnostics=import_diagnostics.get() />
                    })
                }}

                // Interactive 3D WebGL2 & 2D Glucose Timeline (with explicit opt-in Mood Overlay!)
                <section
                    data-diabetes-3d-section="true"
                    class="mb-8 rounded-2xl border border-white/10 bg-white/[0.02] p-6"
                >
                    <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
                        <div>
                            <h2 class="text-lg font-semibold text-white">
                                {move || {
                                    let mon = detected_monitor.get().display_name();
                                    if opt_in_mood_overlay.get() {
                                        format!("{mon} — 3D/2D Glucose Timeline + Linked Mood & Anxiety")
                                    } else {
                                        format!("{mon} — Interactive 3D / 2D Glucose Timeline")
                                    }
                                }}
                            </h2>
                            <p class="text-sm text-slate-400">
                                {move || {
                                    let (low, high) = target_range_signal.get();
                                    if opt_in_mood_overlay.get() {
                                        format!(
                                            "Exploring your {low:.0}–{high:.0} mg/dL target zone with linked on-device mood (emerald) and anxiety (rose) check-ins overlaid. Unlink anytime for glucose-only."
                                        )
                                    } else {
                                        format!(
                                            "Explore your {low:.0}–{high:.0} mg/dL target zone in interactive 3D or 2D view. Re-link mood & anxiety check-ins anytime."
                                        )
                                    }
                                }}
                            </p>
                        </div>
                        <div class="flex flex-wrap items-center gap-2.5 text-xs text-slate-300">
                            <div class="inline-flex rounded-full border border-white/15 bg-slate-900/80 p-0.5" role="group" aria-label="Time window">
                                {GlucoseWindow::ALL.into_iter().map(|w| {
                                    let is_selected = move || window.get() == w;
                                    view! {
                                        <button
                                            type="button"
                                            aria-pressed=move || if is_selected() { "true" } else { "false" }
                                            on:click=move |_| window.set(w)
                                            class="rounded-full px-2.5 py-1 transition"
                                            class:bg-emerald-400=is_selected
                                            class:font-semibold=is_selected
                                            class:text-slate-950=is_selected
                                            class:font-medium=move || !is_selected()
                                            class:text-slate-300=move || !is_selected()
                                            class:hover:text-white=move || !is_selected()
                                        >
                                            {w.label()}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                            <div class="inline-flex rounded-full border border-white/15 bg-slate-900/80 p-0.5" role="group" aria-label="Chart view mode">
                                <button
                                    type="button"
                                    aria-pressed=move || (chart_mode.get() == DiabetesChartMode::WebGl3D).to_string()
                                    on:click=move |_| chart_mode.set(DiabetesChartMode::WebGl3D)
                                    class="rounded-full px-3 py-1 transition"
                                    class:bg-cyan-500=move || chart_mode.get() == DiabetesChartMode::WebGl3D
                                    class:font-semibold=move || chart_mode.get() == DiabetesChartMode::WebGl3D
                                    class:text-slate-950=move || chart_mode.get() == DiabetesChartMode::WebGl3D
                                    class:font-medium=move || chart_mode.get() != DiabetesChartMode::WebGl3D
                                    class:text-slate-300=move || chart_mode.get() != DiabetesChartMode::WebGl3D
                                >
                                    "3D View"
                                </button>
                                <button
                                    type="button"
                                    aria-pressed=move || (chart_mode.get() == DiabetesChartMode::Svg2D).to_string()
                                    on:click=move |_| chart_mode.set(DiabetesChartMode::Svg2D)
                                    class="rounded-full px-3 py-1 transition"
                                    class:bg-cyan-500=move || chart_mode.get() == DiabetesChartMode::Svg2D
                                    class:font-semibold=move || chart_mode.get() == DiabetesChartMode::Svg2D
                                    class:text-slate-950=move || chart_mode.get() == DiabetesChartMode::Svg2D
                                    class:font-medium=move || chart_mode.get() != DiabetesChartMode::Svg2D
                                    class:text-slate-300=move || chart_mode.get() != DiabetesChartMode::Svg2D
                                >
                                    "2D View"
                                </button>
                            </div>
                            <button
                                type="button"
                                data-diabetes-mood-overlay-toggle="true"
                                aria-pressed=move || opt_in_mood_overlay.get().to_string()
                                on:click=toggle_mood_overlay
                                class=move || {
                                    if opt_in_mood_overlay.get() {
                                        "min-h-[34px] rounded-full border border-violet-400/60 bg-violet-500/20 px-3 py-1 text-xs font-semibold text-violet-100 transition"
                                    } else {
                                        "min-h-[34px] rounded-full border border-white/15 bg-slate-950/60 px-3 py-1 text-xs font-medium text-slate-300 transition hover:border-violet-400/40 hover:text-white"
                                    }
                                }
                            >
                                {move || if opt_in_mood_overlay.get() {
                                    "Mood tracking: Linked (click to hide)"
                                } else {
                                    "Link Mood & Anxiety Overlay"
                                }}
                            </button>
                        </div>
                    </div>

                    <div class="mb-3 flex flex-wrap items-center gap-4 text-xs text-slate-300">
                        <span class="flex items-center gap-1.5">
                            <span class="inline-block h-2.5 w-2.5 rounded-full bg-cyan-400"></span>
                            {move || format!("{} (mg/dL)", detected_monitor.get().display_name())}
                        </span>
                        {move || opt_in_mood_overlay.get().then(|| view! {
                            <>
                                <span class="flex items-center gap-1.5">
                                    <span class="inline-block h-2.5 w-2.5 rounded-full bg-emerald-400"></span>
                                    "Mood (1–10 · linked)"
                                </span>
                                <span class="flex items-center gap-1.5">
                                    <span class="inline-block h-2.5 w-2.5 rounded-full bg-rose-400"></span>
                                    "Anxiety (1–10 · linked)"
                                </span>
                            </>
                        })}
                    </div>

                    {move || match chart_mode.get() {
                        DiabetesChartMode::WebGl3D => view! {
                            <LingoMood3DChart
                                readings=windowed_readings.into()
                                checkins=active_overlay_checkins.into()
                                target_range=target_range_signal
                                monitor_name=Signal::derive(move || detected_monitor.get().display_name().to_string())
                                on_switch_to_2d=Callback::new(move |()| chart_mode.set(DiabetesChartMode::Svg2D))
                                visible=Signal::derive(move || {
                                    matches!(
                                        active_tab.get(),
                                        DiabetesPanelTab::Overview | DiabetesPanelTab::All
                                    )
                                })
                            />
                        }.into_any(),
                        DiabetesChartMode::Svg2D => {
                            let (target_low, target_high) = target_range_signal.get();
                            let mon_name = detected_monitor.get().display_name().to_string();
                            let method = measurement_method.get();
                            view! {
                                <LingoMoodTimelineChart
                                    readings=windowed_readings.get()
                                    checkins=active_overlay_checkins.get()
                                    target_low_mg_dl=target_low
                                    target_high_mg_dl=target_high
                                    monitor_name=mon_name
                                    measurement_method=method
                                />
                            }.into_any()
                        }
                    }}

                    // Optional Glucose–Mood Correlation Log shown ONLY when explicitly opted in.
                    {move || opt_in_mood_overlay.get().then(|| {
                        let corr = correlations.get();
                        let (target_low, target_high) = target_range_signal.get();
                        let href = csv_data_uri(&export_correlations_csv(&corr));
                        view! {
                            <div class="mt-5 rounded-xl border border-violet-400/25 bg-violet-500/[0.04] p-4">
                                <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
                                    <div>
                                        <h3 class="text-sm font-semibold text-white">
                                            "Linked Glucose & Mood Correlation Log"
                                        </h3>
                                        <p class="text-xs text-slate-400">
                                            "Automatically linked on-device with your Mental Health check-ins. Toggle Mood tracking off above anytime for a glucose-only view."
                                        </p>
                                    </div>
                                    <a
                                        href=href
                                        download="curie-diabetes-optin-mood-correlation.csv"
                                        class="inline-flex items-center gap-1.5 rounded-full border border-white/15 px-3 py-1.5 text-xs font-medium text-slate-200 transition hover:bg-white/5"
                                    >
                                        {move || t(locale.get(), Msg::MhDownloadCsv)}
                                    </a>
                                </div>
                                <div class="overflow-x-auto">
                                    <table class="w-full min-w-[540px] border-collapse text-start text-xs">
                                        <thead>
                                            <tr class="border-b border-white/10 uppercase tracking-wider text-slate-400">
                                                <th class="py-2 pe-3">"Time"</th>
                                                <th class="py-2 pe-3">"Glucose / 2h Peak"</th>
                                                <th class="py-2 pe-3">"Mood · Anx · Eng"</th>
                                                <th class="py-2 pe-3">"Band"</th>
                                                <th class="py-2">"Context"</th>
                                            </tr>
                                        </thead>
                                        <tbody class="divide-y divide-white/5 text-slate-200">
                                            {if corr.is_empty() {
                                                view! {
                                                    <tr>
                                                        <td colspan="5" class="py-3 text-slate-400">
                                                            "No mental health check-ins fall in this glucose window. Log check-ins on /mental-health whenever you wish."
                                                        </td>
                                                    </tr>
                                                }.into_any()
                                            } else {
                                                corr.into_iter().map(|row| {
                                                    let band = if row.nearest_glucose_mg_dl < target_low {
                                                        format!("Below target (<{target_low:.0})")
                                                    } else if row.peak_prior_2h_mg_dl > target_high || row.nearest_glucose_mg_dl > target_high {
                                                        format!("Post-spike (>{target_high:.0})")
                                                    } else {
                                                        format!("In target ({target_low:.0}–{target_high:.0})")
                                                    };
                                                    view! {
                                                        <tr>
                                                            <td class="py-2 pe-3 font-mono text-slate-300">{row.recorded_at}</td>
                                                            <td class="py-2 pe-3 font-mono text-cyan-300">{format!("{:.0} / {:.0} mg/dL", row.nearest_glucose_mg_dl, row.peak_prior_2h_mg_dl)}</td>
                                                            <td class="py-2 pe-3">{format!("{}/10 · {}/10 · {}/10", row.mood, row.anxiety, row.energy)}</td>
                                                            <td class="py-2 pe-3 text-slate-300">{band}</td>
                                                            <td class="py-2 text-slate-300">{row.note}</td>
                                                        </tr>
                                                    }
                                                }).collect_view().into_any()
                                            }}
                                        </tbody>
                                    </table>
                                </div>
                            </div>
                        }
                    })}
                </section>

                // ADA 5-Band TIR + 24-Hour AGP
                {move || {
                    glucose_summary.get().map(|summary| {
                        let bins = summary.agp_hourly.clone();
                        let agp_sensor_ceiling = (summary.ceiling_capped_readings > 0).then(|| {
                            if summary.monitor == GlucoseMonitor::AbbottLingo {
                                200.0
                            } else {
                                summary.max_mg_dl
                            }
                        });
                        let device_badge = format!(
                            "{} · {} · {} · window {}",
                            summary.monitor.display_name(),
                            summary.method.label(),
                            summary.source_unit.label(),
                            window.get().label(),
                        );
                        view! {
                            <section class="mb-8 rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-5">
                                <div class="flex flex-wrap items-center justify-between gap-3">
                                    <div>
                                        <h2 class="flex flex-wrap items-center gap-1 text-lg font-semibold text-white">
                                            <span>"Blood Sugar Range Breakdown & Typical 24-Hour Day (ADA 5-Band TIR & AGP)"</span>
                                            <InfoTip
                                                term="ADA 5-Band TIR"
                                                text="Splits your readings into 5 standard medical zones: Very Low (<54), Low (54–69), Healthy In-Range (70–180, usual goal ≥70%), High (181–250), and Very High (>250 mg/dL)."
                                            />
                                            <InfoTip
                                                term="AGP"
                                                text="Ambulatory Glucose Profile stacks every day in your selected window onto one 24-hour clock so you can see your typical daily curve and ups/downs by hour."
                                            />
                                        </h2>
                                        <p class="text-sm text-slate-400">
                                            "How much of your day stayed in a healthy blood sugar zone (Low <70, Healthy Range 70–180, Tight 70–140, High >180 mg/dL) paired with a 24-hour typical-day curve."
                                        </p>
                                    </div>
                                    <span class="inline-flex rounded-full border border-cyan-400/30 bg-cyan-500/10 px-3 py-1 text-xs font-medium text-cyan-300">
                                        {device_badge}
                                    </span>
                                </div>
                                <AdaTimeInRangeBar summary=summary />
                                <div class="rounded-xl border border-white/10 bg-slate-950/60 p-4">
                                    <div class="mb-2 flex flex-wrap items-center justify-between gap-2 text-xs text-slate-400">
                                        <span class="inline-flex items-center font-medium text-slate-200">
                                            <span>"24-Hour Typical Day Curve (AGP · Median, Usual Range & Outer Spread)"</span>
                                        </span>
                                        <span>"Local clock hour (00:00–23:00)"</span>
                                    </div>
                                    {match agp_sensor_ceiling {
                                        Some(ceil) => view! { <AgpPercentileChart bins=bins sensor_ceiling_mg_dl=ceil /> }.into_any(),
                                        None => view! { <AgpPercentileChart bins=bins /> }.into_any(),
                                    }}
                                </div>
                            </section>
                        }
                    })
                }}

                // Longitudinal CGM Analytics
                {move || {
                    glucose_analytics.get().period_comparison.map(|comparison| view! {
                        <PeriodComparisonCard comparison=comparison />
                    })
                }}
                {move || {
                    let analytics = glucose_analytics.get();
                    view! {
                        <CircadianBreakdownSection periods=analytics.circadian />
                        <GlycemicEpisodesAndRocSection
                            episodes=analytics.episodes
                            counts=analytics.episode_counts
                            roc=analytics.rate_of_change
                        />
                        <DailyGlucoseAndSessionsSection
                            days=analytics.daily
                            sessions=analytics.sessions
                            gaps=analytics.gaps
                        />
                    }
                }}
            </div>

            // CGM & Commercial Glucose Meter Import Section
            <div class:hidden=move || {
                !matches!(
                    active_tab.get(),
                    DiabetesPanelTab::CgmImport | DiabetesPanelTab::All
                )
            }>
                <section id="cgm-import" class="scroll-mt-32 mb-8 rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                    <div class="mb-1 flex flex-wrap items-center justify-between gap-2">
                        <h2 class="text-lg font-semibold text-white">
                            {move || t(locale.get(), Msg::MhCgmImportHeading)}
                        </h2>
                        <span class="rounded-full border border-white/10 bg-slate-900 px-2.5 py-0.5 text-[11px] text-cyan-300">
                            {move || format!("{} ({})", detected_monitor.get().display_name(), source_unit.get().label())}
                        </span>
                    </div>
                    <p class="mb-3 text-sm text-slate-400">
                        "Load personal exports privately on your device (never uploaded): Abbott Lingo CSV, Apple Health export.xml, Health Connect JSON, FreeStyle LibreView, Dexcom Clarity/Stelo, Medtronic CareLink, Eversense, Tandem, Glooko/Tidepool, or fingerstick meter CSV."
                    </p>
                    <div class="mb-3 flex flex-wrap gap-1.5">
                        <button type="button" on:click=move |_| load_monitor_preset(GlucoseMonitor::AbbottLingo) class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 transition hover:bg-white/10">"Abbott Lingo"</button>
                        <button type="button" on:click=move |_| load_raw_preset(SAMPLE_HEALTH_BRIDGE_JSON) class="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2.5 py-1 text-[11px] text-emerald-200 transition hover:bg-emerald-500/20">"Health Connect JSON"</button>
                        <button type="button" on:click=move |_| load_raw_preset(SAMPLE_APPLE_HEALTH_XML) class="rounded-full border border-cyan-400/30 bg-cyan-500/10 px-2.5 py-1 text-[11px] text-cyan-200 transition hover:bg-cyan-500/20">"Apple Health XML"</button>
                        <button type="button" on:click=move |_| load_monitor_preset(GlucoseMonitor::DexcomClarity) class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 transition hover:bg-white/10">"Dexcom G7 Clarity"</button>
                        <button type="button" on:click=move |_| load_monitor_preset(GlucoseMonitor::AbbottFreeStyleLibre) class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 transition hover:bg-white/10">"Libre 3 (mmol/L)"</button>
                        <button type="button" on:click=move |_| load_monitor_preset(GlucoseMonitor::MedtronicCareLink) class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 transition hover:bg-white/10">"Medtronic CareLink"</button>
                        <button type="button" on:click=move |_| load_monitor_preset(GlucoseMonitor::FingerstickBgm) class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 transition hover:bg-white/10">"Fingerstick BGM"</button>
                    </div>
                    <div class="mb-3 grid gap-2 sm:grid-cols-2">
                        <label class="block text-[11px] text-slate-300">
                            "Monitor format"
                            <select
                                on:change=move |ev| {
                                    let val = event_target_value(&ev);
                                    let next_hint = GlucoseMonitor::from_slug(&val);
                                    monitor_hint.set(next_hint);
                                    if let Some((full_raw, label)) = uploaded_full_payload.get_untracked() {
                                        apply_glucose_text(&full_raw, next_hint, Some(label));
                                    }
                                }
                                class="mt-1 w-full rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-xs text-white"
                            >
                                <option value="auto">"Auto-detect (all 10 monitors)"</option>
                                {GlucoseMonitor::ALL.into_iter().map(|m| view! {
                                    <option value=m.slug()>{m.display_name()}</option>
                                }).collect_view()}
                            </select>
                        </label>
                        <label class="block text-[11px] text-slate-300">
                            "Select file (.csv, .xml, .json — stays on device)"
                            <input
                                type="file"
                                accept=".csv,.txt,.json,.xml,text/csv,application/json,application/xml,text/xml"
                                on:change=on_cgm_file_change
                                class="mt-1 block w-full text-xs text-slate-300 file:me-2 file:rounded-full file:border-0 file:bg-cyan-500 file:px-3 file:py-1 file:text-xs file:font-semibold file:text-slate-950 hover:file:bg-cyan-400"
                            />
                        </label>
                    </div>
                    {move || parsing_file.get().then(|| view! {
                        <p role="status" aria-live="polite" class="mb-2 flex items-center gap-2 rounded-lg border border-cyan-400/25 bg-cyan-500/10 px-3 py-2 text-xs text-cyan-100">
                            <span>"Reading & validating glucose file locally…"</span>
                        </p>
                    })}
                    <textarea
                        rows="5"
                        aria-label="Paste glucose export data (CSV, XML, or JSON)"
                        prop:value=move || csv_input.get()
                        on:input=move |ev| {
                            uploaded_full_payload.set(None);
                            sample_full_payload.set(None);
                            csv_input.set(event_target_value(&ev));
                        }
                        class="w-full rounded-xl border border-white/10 bg-slate-950 p-3 font-mono text-xs text-slate-200"
                    />
                    <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
                        <button
                            type="button"
                            disabled=move || parsing_file.get()
                            on:click=apply_csv
                            class="min-h-[40px] rounded-full bg-cyan-500 px-4 py-2 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400 disabled:opacity-50"
                        >
                            {move || t(locale.get(), Msg::MhParseValidateExport)}
                        </button>
                        {move || csv_error.get().map(|err| view! {
                            <span role="alert" class="text-xs text-rose-400">{err}</span>
                        })}
                    </div>
                    {move || import_diagnostics.get().map(|diag| view! {
                        <ImportValidationPanel diagnostics=diag />
                    })}
                </section>
            </div>

            // Broader Diabetes Management: Lab HbA1c & Metabolic Labs, Insulin & Medications, Meal/Hypo Notes & Care Reminders
            <div class:hidden=move || {
                !matches!(
                    active_tab.get(),
                    DiabetesPanelTab::LabsMedsCare | DiabetesPanelTab::All
                )
            }>
                {move || profile_notice.get().map(|msg| view! {
                    <p role="status" class="mb-4 rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-100">
                        {msg}
                    </p>
                })}

                <div class="mb-8 grid gap-6 lg:grid-cols-2">
                    // Lab HbA1c & Metabolic Labs
                    <section data-diabetes-labs="true" class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-4">
                        <div>
                            <h2 class="flex flex-wrap items-center gap-1 text-lg font-semibold text-white">
                                <span>"Lab HbA1c & Metabolic Labs"</span>
                                <InfoTip
                                    term="HbA1c"
                                    text="A routine blood test showing your average blood sugar over the past 2–3 months."
                                />
                                <InfoTip
                                    term="eGFR"
                                    text="Estimated Glomerular Filtration Rate — a routine blood test showing how well your kidneys filter waste."
                                />
                                <InfoTip
                                    term="uACR"
                                    text="Urine Albumin-to-Creatinine Ratio — a routine urine check for tiny amounts of protein to monitor kidney health."
                                />
                            </h2>
                            <p class="text-xs text-slate-400">
                                "Track your 3-month average blood sugar lab (HbA1c), fasting blood sugar, kidney function (eGFR), and urine protein check (uACR) alongside your wearable sensor estimate (GMI)."
                            </p>
                        </div>
                        <ul class="divide-y divide-white/10 rounded-xl border border-white/10 bg-slate-950/60 px-3 text-xs">
                            {move || diabetes_profile.get().labs.into_iter().map(|lab| {
                                view! {
                                    <li class="flex flex-wrap items-center justify-between gap-2 py-2.5">
                                        <div>
                                            <span class="font-semibold text-white">{lab.name}</span>
                                            <span class="ms-2 font-mono text-cyan-300">{lab.value}</span>
                                        </div>
                                        <span class="text-slate-400">{format!("{} · target {}", lab.date, lab.target)}</span>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <form on:submit=add_lab class="grid gap-2 sm:grid-cols-2">
                            <input
                                type="text"
                                placeholder="Lab (e.g., HbA1c, eGFR)"
                                prop:value=move || new_lab_name.get()
                                on:input=move |ev| new_lab_name.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <input
                                type="text"
                                placeholder="Value (e.g., 6.5%)"
                                prop:value=move || new_lab_value.get()
                                on:input=move |ev| new_lab_value.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <input
                                type="text"
                                placeholder="Date (YYYY-MM-DD)"
                                prop:value=move || new_lab_date.get()
                                on:input=move |ev| new_lab_date.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <div class="flex gap-2">
                                <input
                                    type="text"
                                    placeholder="Target (e.g., <7.0%)"
                                    prop:value=move || new_lab_target.get()
                                    on:input=move |ev| new_lab_target.set(event_target_value(&ev))
                                    class="w-full rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                                />
                                <button
                                    type="submit"
                                    class="shrink-0 rounded-full bg-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
                                >
                                    "Add lab"
                                </button>
                            </div>
                        </form>
                    </section>

                    // Insulin & Diabetes Medications
                    <section data-diabetes-meds="true" class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-4">
                        <div>
                            <h2 class="text-lg font-semibold text-white">"Insulin & Diabetes Medications"</h2>
                            <p class="text-xs text-slate-400">
                                "Keep your background (basal) and mealtime (bolus) insulin doses, metformin, GLP-1, or SGLT2 medicines ready for Endocrinology and Primary Care visits."
                            </p>
                        </div>
                        <ul class="divide-y divide-white/10 rounded-xl border border-white/10 bg-slate-950/60 px-3 text-xs">
                            {move || diabetes_profile.get().medications.into_iter().map(|med| {
                                let med_id = med.id.clone();
                                view! {
                                    <li class="flex flex-wrap items-center justify-between gap-2 py-2.5">
                                        <div>
                                            <span class="font-semibold text-white">{med.name}</span>
                                            <span class="ms-2 text-emerald-300">{med.dose}</span>
                                            <span class="ms-2 rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[10px] text-slate-300">{med.category}</span>
                                            <p class="text-[11px] text-slate-400">{med.schedule}</p>
                                        </div>
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                diabetes_profile.update(|p| {
                                                    p.medications.retain(|m| m.id != med_id);
                                                    #[cfg(any(feature = "hydrate", feature = "csr"))]
                                                    persist_diabetes_profile(
                                                        p,
                                                        "Updated encrypted diabetes medications in local vault.",
                                                    );
                                                });
                                            }
                                            class="rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-300 hover:bg-white/10"
                                        >
                                            "Remove"
                                        </button>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <form on:submit=add_med class="grid gap-2 sm:grid-cols-2">
                            <input
                                type="text"
                                placeholder="Medication (e.g., Humalog, Metformin)"
                                prop:value=move || new_med_name.get()
                                on:input=move |ev| new_med_name.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <input
                                type="text"
                                placeholder="Dose (e.g., 10 units, 500 mg)"
                                prop:value=move || new_med_dose.get()
                                on:input=move |ev| new_med_dose.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <input
                                type="text"
                                placeholder="Category (Basal, Bolus, Oral, GLP-1)"
                                prop:value=move || new_med_category.get()
                                on:input=move |ev| new_med_category.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <div class="flex gap-2">
                                <input
                                    type="text"
                                    placeholder="Schedule (e.g., Before meals)"
                                    prop:value=move || new_med_schedule.get()
                                    on:input=move |ev| new_med_schedule.set(event_target_value(&ev))
                                    class="w-full rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                                />
                                <button
                                    type="submit"
                                    class="shrink-0 rounded-full bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
                                >
                                    "Add med"
                                </button>
                            </div>
                        </form>
                    </section>
                </div>

                // Meal / Carb / Hypo Log & Diabetes Care Reminders
                <div class="mb-8 grid gap-6 lg:grid-cols-2">
                    <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-4">
                        <div>
                            <h2 class="text-lg font-semibold text-white">"Meals, Activity & Low Blood Sugar (Hypoglycemia) Notes"</h2>
                            <p class="text-xs text-slate-400">
                                "Capture carb estimates, mealtime insulin doses (boluses), workouts, or low-blood-sugar symptoms to discuss with your diabetes care team."
                            </p>
                        </div>
                        <ul class="space-y-2 text-xs">
                            {move || diabetes_profile.get().events.into_iter().map(|ev| view! {
                                <li class="rounded-xl border border-white/10 bg-slate-950/60 p-3">
                                    <div class="flex items-center justify-between gap-2 text-[11px] text-slate-400">
                                        <span class="font-semibold text-cyan-300">{ev.category}</span>
                                        <span class="font-mono">{ev.recorded_at}</span>
                                    </div>
                                    <p class="mt-1 text-slate-200">{ev.detail}</p>
                                </li>
                            }).collect_view()}
                        </ul>
                        <form on:submit=add_event class="flex flex-wrap gap-2">
                            <select
                                on:change=move |ev| new_event_category.set(event_target_value(&ev))
                                class="rounded-lg border border-white/10 bg-slate-900 px-2.5 py-1.5 text-xs text-white"
                            >
                                <option value="Meal / Carbs">"Meal / Carbs"</option>
                                <option value="Insulin Bolus">"Insulin Bolus"</option>
                                <option value="Hypoglycemia">"Hypoglycemia"</option>
                                <option value="Exercise">"Exercise"</option>
                            </select>
                            <input
                                type="text"
                                placeholder="e.g., 15g glucose tabs for 64 mg/dL low after jog"
                                prop:value=move || new_event_detail.get()
                                on:input=move |ev| new_event_detail.set(event_target_value(&ev))
                                class="min-w-[200px] flex-1 rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 text-xs text-white"
                            />
                            <button
                                type="submit"
                                class="rounded-full bg-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
                            >
                                "Log note"
                            </button>
                        </form>
                    </section>

                    <section data-diabetes-reminders="true" class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 space-y-4">
                        <div class="flex flex-wrap items-start justify-between gap-2">
                            <div>
                                <h2 class="text-lg font-semibold text-white">"Diabetes Care Reminders"</h2>
                                <p class="text-xs text-slate-400">
                                    "Track 3-month average blood sugar labs (HbA1c), retinal eye exams, foot checks, and wearable sensor (CGM) changes."
                                </p>
                            </div>
                            {move || {
                                let ics = render_care_tasks_ics(
                                    &diabetes_profile.get().care_tasks,
                                    "Dabney.moe Diabetes Care Reminders",
                                );
                                let href = data_download_uri("text/calendar;charset=utf-8", &ics);
                                view! {
                                    <a
                                        href=href
                                        download="curie-diabetes-care-reminders.ics"
                                        class="rounded-full border border-cyan-400/35 bg-cyan-500/10 px-3 py-1.5 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/20"
                                    >
                                        "Add to Calendar (.ics)"
                                    </a>
                                }
                            }}
                        </div>
                        <ul class="space-y-2 text-xs">
                            {move || diabetes_profile.get().care_tasks.into_iter().map(|task| {
                                let task_id = task.id.clone();
                                let done = task.status == CareTaskStatus::Completed;
                                view! {
                                    <li class="flex items-start justify-between gap-3 rounded-xl border border-white/10 bg-slate-950/60 p-3">
                                        <div>
                                            <p class=if done { "font-semibold text-slate-400 line-through" } else { "font-semibold text-white" }>
                                                {task.title}
                                            </p>
                                            <p class="mt-0.5 text-[11px] text-slate-400">
                                                {format!("Due {} · {} — {}", task.due_at, task.recurrence.label(), task.notes)}
                                            </p>
                                        </div>
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                diabetes_profile.update(|p| {
                                                    if let Some(item) = p.care_tasks.iter_mut().find(|t| t.id == task_id) {
                                                        item.status = if item.status == CareTaskStatus::Completed {
                                                            CareTaskStatus::Pending
                                                        } else {
                                                            CareTaskStatus::Completed
                                                        };
                                                    }
                                                    #[cfg(any(feature = "hydrate", feature = "csr"))]
                                                    persist_diabetes_profile(
                                                        p,
                                                        "Updated encrypted diabetes care reminder in local vault.",
                                                    );
                                                });
                                            }
                                            class="shrink-0 rounded-full border border-white/15 px-2.5 py-1 text-[11px] text-slate-200 hover:bg-white/10"
                                        >
                                            {if done { "Reopen" } else { "Mark done" }}
                                        </button>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                </div>
            </div>

            // Alerts & On-Device CGM Reflection AI
            <div class:hidden=move || {
                !matches!(
                    active_tab.get(),
                    DiabetesPanelTab::AlertsAi | DiabetesPanelTab::All
                )
            }>
                <GlucoseRangeAlertsCard
                    config=alert_config
                    summary=range_alert_summary.into()
                    browser_permission=browser_notif_perm.into()
                    app_alert_status=app_alert_status.into()
                    health_connect_ready=health_connect_ready
                    personal_data_loaded=personal_data_loaded
                    alert_feedback=alert_feedback.into()
                    on_request_browser_permission=request_browser_alerts_permission
                    on_request_app_permission=request_native_app_alerts_permission
                    on_send_test_alert=send_test_glucose_alert
                />

                <PersonalCgmAiChatSection
                    llm_status=llm_status
                    use_local_llm=use_local_llm
                    llm_preparing=llm_preparing
                    llm_prepare_notice=llm_prepare_notice
                    chat_input=chat_input
                    chat_turns=chat_turns
                    chat_busy=chat_busy
                    chat_error=chat_error
                    on_prepare_llm=prepare_local_llm_now
                    on_send_question=send_cgm_chat
                    on_clear_chat=clear_cgm_chat
                />
            </div>

            // Health Passport Bridge Card
            <section class="rounded-2xl border border-emerald-400/30 bg-emerald-500/[0.06] p-5 flex flex-wrap items-center justify-between gap-4">
                <div class="max-w-2xl space-y-1">
                    <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                        "Portable Health Passport Bridge"
                    </p>
                    <h2 class="text-base font-bold text-white">
                        "Ready to share your Diabetes Panel at your next Endocrinology or Primary Care visit?"
                    </h2>
                    <p class="text-xs text-slate-300">
                        {move || {
                            let snap = passport_summary.get();
                            format!(
                                "Current snapshot: {} ({} · TIR {} · GMI {} · {} active med(s)). Mental health and 42 CFR Part 2 records remain completely separate.",
                                snap.monitor_name,
                                snap.window_label,
                                snap.tir_70_180_pct,
                                snap.gmi_percent,
                                snap.diabetes_medications.len()
                            )
                        }}
                    </p>
                </div>
                <A
                    href="/clinical/patient?preset=endocrinology"
                    attr:class="inline-flex min-h-[42px] shrink-0 items-center rounded-full bg-emerald-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                >
                    "Open Health Passport (Endocrinology Preset) →"
                </A>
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

    fn render_diabetes_page() -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_meta_context();
            crate::consent::provide_consent_context();
            crate::i18n::provide_i18n_context();
            provide_context(crate::AppShellMode::Website);
            provide_context(RequestUrl::new("/clinical/diabetes"));
            view! {
                <Router>
                    <DiabetesPanelPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        html
    }

    #[test]
    fn diabetes_panel_renders_cgm_3d_labs_meds_and_links_mood_overlay_by_default() {
        let html = render_diabetes_page();
        assert!(html.contains("data-diabetes-panel-page=\"true\""));
        assert!(html.contains("data-diabetes-3d-section=\"true\""));
        assert!(html.contains("data-plain-language-glossary=\"true\""));
        assert!(html.contains("data-glossary-topic=\"diabetes\""));
        assert!(html.contains("Time in Healthy Range (TIR / Tight)"));
        assert!(html.contains("Avg. Blood Sugar &amp; Est. A1c (GMI)"));
        assert!(html.contains("How Steady Readings Stay (CV% / MAGE)"));
        assert!(html.contains("Low / High Risk Score (GRI)"));
        assert!(html.contains("3-Month Blood Sugar Lab (HbA1c)"));
        assert!(html.contains("3D View"));
        assert!(html.contains("Mood tracking: Linked (click to hide)"));
        // Mood tracking stays linked by default while pages stay uncluttered.
        assert!(html.contains("Linked Glucose &amp; Mood Correlation Log"));
        assert!(html.contains("Lab HbA1c &amp; Metabolic Labs"));
        assert!(html.contains("Insulin &amp; Diabetes Medications"));
        assert!(html.contains("Diabetes Care Reminders"));
        assert!(html.contains("/clinical/patient?preset=endocrinology"));
    }

    #[test]
    fn diabetes_passport_summary_captures_cgm_hba1c_and_meds() {
        let import = parse_commercial_glucose_input(SAMPLE_LINGO_6MO_CSV, None).unwrap();
        let summary = summarize_commercial_glucose_with_window(
            &import.readings,
            import.monitor,
            import.source_unit,
            import.method,
            None,
        );
        let analytics = analyze_glucose_trace(
            &import.readings,
            import.monitor,
            import.method,
            Some(&import.readings),
        );
        let profile = DiabetesCareProfile::default();
        let snap = build_diabetes_passport_summary(summary.as_ref(), &analytics, "14d", &profile);
        assert!(snap.monitor_name.contains("Lingo"));
        assert!(snap
            .latest_hba1c
            .as_deref()
            .is_some_and(|v| v.contains("6.7%")));
        assert!(!snap.diabetes_medications.is_empty());
        assert!(!snap.metabolic_labs.is_empty());
    }
}
