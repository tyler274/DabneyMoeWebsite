//! Guided Mental Health Self-Diagnostics, Recurring Cadence Scheduler & Health
//! Passport Snapshot (`TYL-112`, `TYL-116`, `TYL-120`, `TYL-124`).
//!
//! Turns our validated screening instruments (`PHQ-9`, `GAD-7`, `ASRM`, `ISI`)
//! into calm, step-by-step guided self-diagnostic flows with:
//! - Immediate, non-collapsible 988 & Personal Safety Plan crisis escalation
//!   whenever PHQ-9 item 9 > 0 or severe distress is endorsed.
//! - Recurring self-diagnostic cadence schedules backed by `CareTask` + `.ics`
//!   calendar export and privacy-safe browser Web Notifications reminders.
//! - Longitudinal score deltas across repeated screenings.
//! - A device-local [`MentalHealthPassportSummary`] snapshot ready for the
//!   Portable Health Passport (`Psychiatrist` / `Therapist` presets by default,
//!   strictly excluding private journal notes and 42 CFR Part 2 records).

use clinical_workspace::{
    data_download_uri, render_care_tasks_ics, CareTask, CareTaskCategory, CareTaskPriority,
    CareTaskRecurrence, CareTaskStatus, MentalHealthPassportSummary,
};
use leptos::prelude::*;
use leptos_router::components::A;
use serde::{Deserialize, Serialize};

#[cfg(any(feature = "hydrate", feature = "csr"))]
use crate::health_bridge::{
    load_personal_vault, probe_app_alerts, probe_personal_vault, request_app_alert_permission,
    save_personal_vault, send_app_alert_notification, AppAlertNotificationUi, PersonalVaultSaveUi,
};
use crate::health_bridge::{AppAlertStatusUi, PersonalVaultStatusUi};
use crate::info_tip::InfoTip;
use crate::mental_health_episodes::{classify_asrm, EpisodeCadenceSummary};
use crate::mental_health_lingo::{classify_gad7, classify_phq9, MentalHealthCheckIn};
use crate::mental_health_support::PersonalSupportCard;

/// `localStorage` key storing completed guided mental health screenings on-device.
pub const STORAGE_KEY_MH_SCREENINGS: &str = "dabney.mental_health.v1.screenings";

/// `localStorage` key storing the patient's opt-in recurring self-diagnostic cadence.
pub const STORAGE_KEY_MH_CADENCE: &str = "dabney.mental_health.v1.cadence";

/// `localStorage` key storing the latest derived [`MentalHealthPassportSummary`]
/// ready to be selectively included in the Portable Health Passport.
pub const STORAGE_KEY_MH_PASSPORT_SNAPSHOT: &str = "dabney.mental_health.v1.passport_snapshot";

/// Supported guided mental health self-diagnostic instruments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelfDiagnosticInstrument {
    #[default]
    Phq9,
    Gad7,
    Asrm,
    Isi,
}

impl SelfDiagnosticInstrument {
    pub const ALL: &'static [Self] = &[Self::Phq9, Self::Gad7, Self::Asrm, Self::Isi];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Phq9 => "PHQ-9",
            Self::Gad7 => "GAD-7",
            Self::Asrm => "ASRM",
            Self::Isi => "ISI",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Phq9 => "Mood & Depression Check (PHQ-9)",
            Self::Gad7 => "Anxiety Check (GAD-7)",
            Self::Asrm => "Elevated Energy & Mood Check (ASRM)",
            Self::Isi => "Sleep & Insomnia Check (ISI)",
        }
    }

    pub const fn plain_subtitle(self) -> &'static str {
        match self {
            Self::Phq9 => "Mood, energy & interest over the past 2 weeks",
            Self::Gad7 => "Worry, tension & restlessness over the past 2 weeks",
            Self::Asrm => "Unusually high energy, fast thoughts, or less need for sleep",
            Self::Isi => "Trouble falling asleep, staying asleep, or waking early",
        }
    }

    pub const fn info_tip_text(self) -> &'static str {
        match self {
            Self::Phq9 => "Patient Health Questionnaire (9 questions, 0–27): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–19 Moderately Severe · 20–27 Severe. Personal self-check only — not a diagnosis.",
            Self::Gad7 => "Generalized Anxiety Disorder screener (7 questions, 0–21): 0–4 Minimal · 5–9 Mild · 10–14 Moderate · 15–21 Severe.",
            Self::Asrm => "Altman Self-Rating Mania Scale (5 questions, 0–20): scores of 6 or higher suggest elevated energy/mood worth discussing with your care team.",
            Self::Isi => "Insomnia Severity Index (7 questions, 0–28): 0–7 No significant insomnia · 8–14 Mild · 15–21 Moderate · 22–28 Severe.",
        }
    }

    pub const fn timeframe_prompt(self) -> &'static str {
        match self {
            Self::Phq9 | Self::Gad7 => {
                "Over the last 2 weeks, how often have you been bothered by each of the following?"
            }
            Self::Asrm => {
                "Over the past week, pick the level that best matches how you have felt (0 = normal baseline, 4 = strongly elevated)."
            }
            Self::Isi => {
                "Over the last 2 weeks, rate the severity of your sleep difficulties (0 = none/very satisfied, 4 = very severe/very dissatisfied)."
            }
        }
    }

    pub const fn max_item_score(self) -> u8 {
        match self {
            Self::Phq9 | Self::Gad7 => 3,
            Self::Asrm | Self::Isi => 4,
        }
    }

    pub const fn max_total(self) -> u8 {
        match self {
            Self::Phq9 => 27,
            Self::Gad7 => 21,
            Self::Asrm => 20,
            Self::Isi => 28,
        }
    }

    pub const fn items(self) -> &'static [&'static str] {
        match self {
            Self::Phq9 => &[
                "Little interest or pleasure in doing things",
                "Feeling down, depressed, or hopeless",
                "Trouble falling or staying asleep, or sleeping too much",
                "Feeling tired or having little energy",
                "Poor appetite or overeating",
                "Feeling bad about yourself — or that you are a failure or have let yourself or your family down",
                "Trouble concentrating on things, such as reading or watching TV",
                "Moving or speaking so slowly that others could have noticed — or being fidgety and restless",
                "Thoughts that you would be better off dead, or of hurting yourself in some way",
            ],
            Self::Gad7 => &[
                "Feeling nervous, anxious, or on edge",
                "Not being able to stop or control worrying",
                "Worrying too much about different things",
                "Trouble relaxing",
                "Being so restless that it is hard to sit still",
                "Becoming easily annoyed or irritable",
                "Feeling afraid, as if something awful might happen",
            ],
            Self::Asrm => &[
                "Feeling happier or more cheerful than usual",
                "Feeling more self-confident than usual",
                "Needing much less sleep than usual and still feeling energized",
                "Talking much more or faster than usual",
                "Being much more active or taking on more projects than usual",
            ],
            Self::Isi => &[
                "Difficulty falling asleep",
                "Difficulty staying asleep",
                "Problems waking up too early",
                "How dissatisfied are you with your current sleep pattern?",
                "How noticeable to others do you think your sleep problem is in impairing quality of life?",
                "How worried or distressed are you about your current sleep problem?",
                "To what extent do you consider your sleep problem to interfere with daily functioning?",
            ],
        }
    }

    pub const fn choice_labels(self) -> &'static [(u8, &'static str)] {
        match self {
            Self::Phq9 | Self::Gad7 => &[
                (0, "0 · Not at all"),
                (1, "1 · Several days"),
                (2, "2 · More than half the days"),
                (3, "3 · Nearly every day"),
            ],
            Self::Asrm => &[
                (0, "0 · Usual baseline"),
                (1, "1 · Slightly more than usual"),
                (2, "2 · Noticeably more than usual"),
                (3, "3 · Much more than usual"),
                (4, "4 · Markedly elevated most of the time"),
            ],
            Self::Isi => &[
                (0, "0 · None"),
                (1, "1 · Mild"),
                (2, "2 · Moderate"),
                (3, "3 · Severe"),
                (4, "4 · Very severe"),
            ],
        }
    }

    #[must_use]
    pub fn band_label(self, score: u8) -> &'static str {
        match self {
            Self::Phq9 => classify_phq9(score).label(),
            Self::Gad7 => classify_gad7(score).label(),
            Self::Asrm => classify_asrm(score).label(),
            Self::Isi => classify_isi(score),
        }
    }
}

/// Standard Insomnia Severity Index (ISI, 0–28) severity bands.
#[must_use]
pub const fn classify_isi(score: u8) -> &'static str {
    match score {
        0..=7 => "No clinically significant insomnia",
        8..=14 => "Subthreshold insomnia",
        15..=21 => "Moderate insomnia",
        _ => "Severe insomnia",
    }
}

/// One completed guided self-diagnostic entry stored locally on-device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletedScreeningEntry {
    pub id: String,
    pub instrument: SelfDiagnosticInstrument,
    pub recorded_at: String,
    pub total_score: u8,
    pub band: String,
    /// Explicitly records PHQ-9 item 9 endorsement so acute safety context is never lost.
    #[serde(default)]
    pub phq9_item9_endorsed: bool,
}

/// Patient-configurable recurring self-diagnostic reminder cadence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SelfDiagnosticCadenceConfig {
    pub phq9_biweekly: bool,
    pub gad7_biweekly: bool,
    pub asrm_weekly: bool,
    pub isi_weekly: bool,
    pub daily_brief_checkin: bool,
    /// Privacy-safe lock-screen default (`true`): browser notifications never display
    /// screening names or scores on locked screens.
    pub privacy_safe_notifications: bool,
}

impl Default for SelfDiagnosticCadenceConfig {
    fn default() -> Self {
        Self {
            phq9_biweekly: true,
            gad7_biweekly: true,
            asrm_weekly: false,
            isi_weekly: false,
            daily_brief_checkin: true,
            privacy_safe_notifications: true,
        }
    }
}

/// Converts the active cadence settings into typed [`CareTask`] reminders ready
/// for the Care Tasks list and RFC 5545 `.ics` export.
#[must_use]
pub fn cadence_to_care_tasks(cfg: &SelfDiagnosticCadenceConfig) -> Vec<CareTask> {
    let mut tasks = Vec::new();
    if cfg.daily_brief_checkin {
        tasks.push(CareTask {
            id: "mh-cadence-daily".into(),
            patient_id: "mental-health".into(),
            patient_name: "Personal Mental Health".into(),
            title: "Daily Mood, Anxiety & Sleep Check-In (1 min)".into(),
            due_at: "2026-11-30 20:00".into(),
            category: CareTaskCategory::CareAction,
            priority: CareTaskPriority::Normal,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Daily,
            notes: "Quick local check-in on /mental-health (stays strictly on-device).".into(),
            created_by: "Self-Diagnostics Cadence".into(),
            linked_record_ids: Vec::new(),
        });
    }
    if cfg.phq9_biweekly {
        tasks.push(CareTask {
            id: "mh-cadence-phq9".into(),
            patient_id: "mental-health".into(),
            patient_name: "Personal Mental Health".into(),
            title: "Biweekly Guided PHQ-9 Self-Check".into(),
            due_at: "2026-12-13 10:00".into(),
            category: CareTaskCategory::CareAction,
            priority: CareTaskPriority::Normal,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Weekly,
            notes: "Standard 2-week depression self-screening for longitudinal trend tracking."
                .into(),
            created_by: "Self-Diagnostics Cadence".into(),
            linked_record_ids: Vec::new(),
        });
    }
    if cfg.gad7_biweekly {
        tasks.push(CareTask {
            id: "mh-cadence-gad7".into(),
            patient_id: "mental-health".into(),
            patient_name: "Personal Mental Health".into(),
            title: "Biweekly Guided GAD-7 Self-Check".into(),
            due_at: "2026-12-13 10:15".into(),
            category: CareTaskCategory::CareAction,
            priority: CareTaskPriority::Normal,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Weekly,
            notes: "Standard 2-week anxiety self-screening for clinician visit preparation.".into(),
            created_by: "Self-Diagnostics Cadence".into(),
            linked_record_ids: Vec::new(),
        });
    }
    if cfg.asrm_weekly {
        tasks.push(CareTask {
            id: "mh-cadence-asrm".into(),
            patient_id: "mental-health".into(),
            patient_name: "Personal Mental Health".into(),
            title: "Weekly Guided ASRM Activation Check".into(),
            due_at: "2026-12-06 10:00".into(),
            category: CareTaskCategory::CareAction,
            priority: CareTaskPriority::Low,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Weekly,
            notes: "Weekly sleep/energy activation check on /mental-health.".into(),
            created_by: "Self-Diagnostics Cadence".into(),
            linked_record_ids: Vec::new(),
        });
    }
    if cfg.isi_weekly {
        tasks.push(CareTask {
            id: "mh-cadence-isi".into(),
            patient_id: "mental-health".into(),
            patient_name: "Personal Mental Health".into(),
            title: "Weekly Guided ISI Sleep Check".into(),
            due_at: "2026-12-06 10:15".into(),
            category: CareTaskCategory::CareAction,
            priority: CareTaskPriority::Low,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Weekly,
            notes: "Track insomnia severity trend locally on /mental-health.".into(),
            created_by: "Self-Diagnostics Cadence".into(),
            linked_record_ids: Vec::new(),
        });
    }
    tasks
}

/// Formats privacy-safe reminder copy for OS/browser notifications so raw
/// scores and clinical instrument names never leak onto locked screens by default.
#[must_use]
pub fn format_self_diagnostic_notification(
    instrument: SelfDiagnosticInstrument,
    privacy_safe: bool,
) -> (String, String) {
    if privacy_safe {
        (
            "Curie Personal Check-In Reminder".into(),
            "Time for your scheduled on-device wellness check-in.".into(),
        )
    } else {
        (
            format!("Curie {} Self-Check Reminder", instrument.code()),
            format!(
                "Open /mental-health to complete your scheduled {} check-in.",
                instrument.code()
            ),
        )
    }
}

/// Computes the latest score and optional delta vs prior completed screening
/// for one instrument (e.g. `"7 / 27 (Mild · -2 vs prior)"`).
#[must_use]
pub fn format_instrument_score_with_delta(
    instrument: SelfDiagnosticInstrument,
    screenings: &[CompletedScreeningEntry],
) -> Option<String> {
    let matching: Vec<&CompletedScreeningEntry> = screenings
        .iter()
        .filter(|e| e.instrument == instrument)
        .collect();
    let latest = *matching.last()?;
    let delta_suffix = if matching.len() >= 2 {
        let prev = matching[matching.len() - 2];
        let diff = i16::from(latest.total_score) - i16::from(prev.total_score);
        if diff == 0 {
            " · unchanged vs prior".to_string()
        } else {
            format!(" · {diff:+} vs prior")
        }
    } else {
        String::new()
    };
    Some(format!(
        "{} / {} ({}{delta_suffix}) on {}",
        latest.total_score,
        instrument.max_total(),
        latest.band,
        latest.recorded_at
    ))
}

/// Builds a structured [`MentalHealthPassportSummary`] from completed guided
/// screenings, check-ins, cadence summary, and optional safety-plan highlight.
///
/// Hard privacy invariant: private journal/therapy notes (`§ 2.31(b)`) and
/// 42 CFR Part 2 records are NEVER included here.
#[must_use]
pub fn build_mental_health_passport_summary(
    screenings: &[CompletedScreeningEntry],
    checkins: &[MentalHealthCheckIn],
    cadence: &EpisodeCadenceSummary,
    asrm_fallback: Option<u8>,
    support_card: Option<&PersonalSupportCard>,
) -> MentalHealthPassportSummary {
    let latest_phq9 =
        format_instrument_score_with_delta(SelfDiagnosticInstrument::Phq9, screenings).or_else(
            || {
                checkins.iter().rev().find_map(|c| {
                    c.phq9.map(|v| {
                        format!(
                            "{v} / 27 ({}) on {}",
                            classify_phq9(v).label(),
                            c.recorded_at
                        )
                    })
                })
            },
        );
    let latest_gad7 =
        format_instrument_score_with_delta(SelfDiagnosticInstrument::Gad7, screenings).or_else(
            || {
                checkins.iter().rev().find_map(|c| {
                    c.gad7.map(|v| {
                        format!(
                            "{v} / 21 ({}) on {}",
                            classify_gad7(v).label(),
                            c.recorded_at
                        )
                    })
                })
            },
        );
    let latest_asrm =
        format_instrument_score_with_delta(SelfDiagnosticInstrument::Asrm, screenings)
            .or_else(|| asrm_fallback.map(|v| format!("{v} / 20 ({})", classify_asrm(v).label())));
    let latest_isi = format_instrument_score_with_delta(SelfDiagnosticInstrument::Isi, screenings);

    let checkin_summary = if checkins.is_empty() {
        None
    } else {
        let n = checkins.len() as f64;
        let avg_mood = checkins.iter().map(|c| f64::from(c.mood)).sum::<f64>() / n;
        let avg_anx = checkins.iter().map(|c| f64::from(c.anxiety)).sum::<f64>() / n;
        let avg_sleep = checkins
            .iter()
            .map(|c| f64::from(c.sleep_hours))
            .sum::<f64>()
            / n;
        Some(format!(
            "{} on-device check-in(s) · avg mood {avg_mood:.1}/10, anxiety {avg_anx:.1}/10, sleep {avg_sleep:.1}h",
            checkins.len()
        ))
    };

    let safety_plan_summary = support_card.and_then(|card| {
        let parts: Vec<String> = [
            (!card.trusted_person_name.trim().is_empty()).then(|| {
                format!(
                    "Trusted contact: {} ({})",
                    card.trusted_person_name.trim(),
                    card.trusted_person_contact.trim()
                )
            }),
            (!card.clinician_name.trim().is_empty())
                .then(|| format!("Care team: {}", card.clinician_name.trim())),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" · "))
        }
    });

    let completed_screenings: Vec<String> = screenings
        .iter()
        .rev()
        .take(6)
        .map(|s| {
            let item9 = if s.phq9_item9_endorsed {
                " [item 9 endorsed — discuss safety plan]"
            } else {
                ""
            };
            format!(
                "{}: {} = {}/{} ({}){item9}",
                s.recorded_at,
                s.instrument.code(),
                s.total_score,
                s.instrument.max_total(),
                s.band
            )
        })
        .collect();

    MentalHealthPassportSummary {
        latest_phq9,
        latest_gad7,
        latest_asrm,
        latest_isi,
        checkin_summary,
        cadence_status: Some(cadence.activation.label().to_string()),
        safety_plan_summary,
        completed_screenings,
    }
}

/// Reads the latest saved [`MentalHealthPassportSummary`] from `localStorage` on
/// client builds (`hydrate` / `csr`). Returns `None` on SSR or when absent.
#[must_use]
pub fn load_saved_mental_health_passport_summary() -> Option<MentalHealthPassportSummary> {
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    {
        let storage = web_sys::window()?.local_storage().ok()??;
        let raw = storage.get_item(STORAGE_KEY_MH_PASSPORT_SNAPSHOT).ok()??;
        serde_json::from_str(&raw).ok()
    }
    #[cfg(not(any(feature = "hydrate", feature = "csr")))]
    {
        None
    }
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn save_mh_json<T: Serialize>(key: &str, value: &T) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if let Ok(raw) = serde_json::to_string(value) {
            let _ = storage.set_item(key, &raw);
        }
    }
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
fn load_mh_json<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    let storage = web_sys::window()?.local_storage().ok()??;
    let raw = storage.get_item(key).ok()??;
    serde_json::from_str(&raw).ok()
}

fn default_sample_screenings() -> Vec<CompletedScreeningEntry> {
    vec![
        CompletedScreeningEntry {
            id: "scr-sample-phq9-1".into(),
            instrument: SelfDiagnosticInstrument::Phq9,
            recorded_at: "2026-11-15".into(),
            total_score: 9,
            band: classify_phq9(9).label().to_string(),
            phq9_item9_endorsed: false,
        },
        CompletedScreeningEntry {
            id: "scr-sample-gad7-1".into(),
            instrument: SelfDiagnosticInstrument::Gad7,
            recorded_at: "2026-11-15".into(),
            total_score: 8,
            band: classify_gad7(8).label().to_string(),
            phq9_item9_endorsed: false,
        },
    ]
}

fn seed_screenings_from_state(
    checkins: &[MentalHealthCheckIn],
    asrm: Option<u8>,
) -> Vec<CompletedScreeningEntry> {
    let mut list = Vec::new();
    for (idx, c) in checkins.iter().enumerate() {
        let day = c
            .recorded_at
            .get(..10)
            .unwrap_or(&c.recorded_at)
            .to_string();
        if let Some(score) = c.phq9 {
            list.push(CompletedScreeningEntry {
                id: format!("scr-seed-phq9-{idx}"),
                instrument: SelfDiagnosticInstrument::Phq9,
                recorded_at: day.clone(),
                total_score: score,
                band: classify_phq9(score).label().to_string(),
                phq9_item9_endorsed: false,
            });
        }
        if let Some(score) = c.gad7 {
            list.push(CompletedScreeningEntry {
                id: format!("scr-seed-gad7-{idx}"),
                instrument: SelfDiagnosticInstrument::Gad7,
                recorded_at: day,
                total_score: score,
                band: classify_gad7(score).label().to_string(),
                phq9_item9_endorsed: false,
            });
        }
    }
    if let Some(score) = asrm {
        let latest_day = checkins
            .last()
            .map(|c| {
                c.recorded_at
                    .get(..10)
                    .unwrap_or(&c.recorded_at)
                    .to_string()
            })
            .unwrap_or_else(|| "2026-11-21".to_string());
        list.push(CompletedScreeningEntry {
            id: "scr-seed-asrm-1".into(),
            instrument: SelfDiagnosticInstrument::Asrm,
            recorded_at: latest_day,
            total_score: score,
            band: classify_asrm(score).label().to_string(),
            phq9_item9_endorsed: false,
        });
    }
    if list.is_empty() {
        default_sample_screenings()
    } else {
        list
    }
}

/// Interactive Guided Mental Health Self-Diagnostics Wizard, Recurring Cadence
/// Scheduler, and Health Passport Bridge component embedded on `/mental-health`.
#[component]
pub fn GuidedSelfDiagnosticsSection(
    checkins: RwSignal<Vec<MentalHealthCheckIn>>,
    asrm_score: RwSignal<Option<u8>>,
    cadence_summary: Signal<EpisodeCadenceSummary>,
    support_card: RwSignal<PersonalSupportCard>,
    on_open_safety_plan: Callback<()>,
    #[prop(optional)] vault_status: Option<RwSignal<Option<PersonalVaultStatusUi>>>,
    #[prop(optional)] vault_notice: Option<RwSignal<Option<String>>>,
    #[prop(optional)] vault_wipe_epoch: Option<RwSignal<u32>>,
) -> impl IntoView {
    let active_instrument = RwSignal::new(SelfDiagnosticInstrument::Phq9);
    let step_idx = RwSignal::new(0usize);
    let answers = RwSignal::new(vec![0u8; 9]);
    let wizard_started = RwSignal::new(false);
    let completed_banner = RwSignal::new(Option::<String>::None);
    let include_safety_plan_in_passport = RwSignal::new(false);
    let alarm_notice = RwSignal::new(Option::<String>::None);
    let app_alert_status = RwSignal::new(Option::<AppAlertStatusUi>::None);
    let local_vault_enabled = RwSignal::new(false);

    // Seed initial screening history directly from the loaded check-ins & ASRM signal so
    // the Guided Self-Check cards always match the Top KPI Strip (zero score mismatch).
    let screenings = RwSignal::new(seed_screenings_from_state(
        &checkins.get_untracked(),
        asrm_score.get_untracked(),
    ));
    let cadence_cfg = RwSignal::new(SelfDiagnosticCadenceConfig::default());

    if let Some(wipe_sig) = vault_wipe_epoch {
        Effect::new(move |_| {
            if wipe_sig.get() > 0 {
                screenings.set(default_sample_screenings());
                cadence_cfg.set(SelfDiagnosticCadenceConfig::default());
                completed_banner.set(None);
                alarm_notice.set(None);
            }
        });
    }

    #[cfg(not(any(feature = "hydrate", feature = "csr")))]
    let _ = (vault_status, vault_notice, local_vault_enabled);

    #[cfg(any(feature = "hydrate", feature = "csr"))]
    let persist_diagnostics_to_vault =
        move |payload: PersonalVaultSaveUi, saved_note: &'static str| {
            let enabled = local_vault_enabled.get_untracked()
                || vault_status.is_some_and(|sig| sig.get_untracked().is_some_and(|v| v.enabled));
            if enabled {
                save_personal_vault(&payload, move |res| {
                    if let Ok(updated) = res {
                        if let Some(sig) = vault_status {
                            sig.set(Some(updated));
                        }
                        if let Some(note_sig) = vault_notice {
                            note_sig.set(Some(saved_note.to_string()));
                        }
                    }
                });
            }
        };

    #[cfg(any(feature = "hydrate", feature = "csr"))]
    Effect::new(move |_| {
        if let Some(saved) = load_mh_json::<Vec<CompletedScreeningEntry>>(STORAGE_KEY_MH_SCREENINGS)
        {
            if !saved.is_empty() {
                screenings.set(saved);
            }
        }
        if let Some(saved_cad) = load_mh_json::<SelfDiagnosticCadenceConfig>(STORAGE_KEY_MH_CADENCE)
        {
            cadence_cfg.set(saved_cad);
        }
        probe_app_alerts(move |status| {
            app_alert_status.set(Some(status));
        });
        probe_personal_vault(move |status| {
            let should_load = status.screening_count > 0 || status.total_bytes > 0;
            local_vault_enabled.set(status.enabled);
            if let Some(sig) = vault_status {
                sig.set(Some(status));
            }
            if should_load {
                load_personal_vault(move |res| {
                    if let Ok(snap) = res {
                        if !snap.found {
                            return;
                        }
                        if let Some(raw_screenings) = snap.mh_screenings_json {
                            if let Ok(restored) = serde_json::from_str::<Vec<CompletedScreeningEntry>>(
                                &raw_screenings,
                            ) {
                                if !restored.is_empty() {
                                    save_mh_json(STORAGE_KEY_MH_SCREENINGS, &restored);
                                    screenings.set(restored);
                                }
                            }
                        }
                        if let Some(raw_cadence) = snap.mh_cadence_json {
                            if let Ok(restored_cad) =
                                serde_json::from_str::<SelfDiagnosticCadenceConfig>(&raw_cadence)
                            {
                                save_mh_json(STORAGE_KEY_MH_CADENCE, &restored_cad);
                                cadence_cfg.set(restored_cad);
                            }
                        }
                    }
                });
            }
        });
    });

    // Live MentalHealthPassportSummary mirrored to localStorage for `/clinical/patient`.
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    {
        let passport_snapshot = Memo::new(move |_| {
            let sc = screenings.get();
            let ch = checkins.get();
            let cad = cadence_summary.get();
            let asrm = asrm_score.get();
            let card = include_safety_plan_in_passport
                .get()
                .then(|| support_card.get());
            build_mental_health_passport_summary(&sc, &ch, &cad, asrm, card.as_ref())
        });

        Effect::new(move |_| {
            let snap = passport_snapshot.get();
            save_mh_json(STORAGE_KEY_MH_PASSPORT_SNAPSHOT, &snap);
        });
    }
    #[cfg(not(any(feature = "hydrate", feature = "csr")))]
    let _ = (cadence_summary, support_card);

    // Immediate acute crisis trigger: PHQ-9 item 9 > 0 (either mid-wizard or in latest saved PHQ-9)
    // OR severe total PHQ-9 (>= 20).
    let crisis_escalation_active = Memo::new(move |_| {
        let live_item9 = active_instrument.get() == SelfDiagnosticInstrument::Phq9
            && wizard_started.get()
            && answers.with(|a| a.get(8).copied().unwrap_or(0) > 0);
        let latest_phq9_crisis = screenings.with(|list| {
            list.iter()
                .rev()
                .find(|e| e.instrument == SelfDiagnosticInstrument::Phq9)
                .is_some_and(|e| e.phq9_item9_endorsed || e.total_score >= 20)
        });
        live_item9 || latest_phq9_crisis
    });

    let select_instrument = move |inst: SelfDiagnosticInstrument| {
        active_instrument.set(inst);
        step_idx.set(0);
        answers.set(vec![0u8; inst.items().len()]);
        wizard_started.set(true);
        completed_banner.set(None);
    };

    let finish_screening = move |_| {
        let inst = active_instrument.get_untracked();
        let ans = answers.get_untracked();
        let total: u8 = ans
            .iter()
            .take(inst.items().len())
            .copied()
            .fold(0u8, |acc, v| acc.saturating_add(v));
        let band = inst.band_label(total).to_string();
        let item9_endorsed =
            inst == SelfDiagnosticInstrument::Phq9 && ans.get(8).copied().unwrap_or(0) > 0;

        let entry = CompletedScreeningEntry {
            id: format!(
                "scr-{}-{}",
                inst.code().to_ascii_lowercase(),
                screenings.with_untracked(Vec::len) + 1
            ),
            instrument: inst,
            recorded_at: "2026-11-29".into(),
            total_score: total,
            band: band.clone(),
            phq9_item9_endorsed: item9_endorsed,
        };
        screenings.update(|list| {
            list.push(entry);
            #[cfg(any(feature = "hydrate", feature = "csr"))]
            {
                save_mh_json(STORAGE_KEY_MH_SCREENINGS, list);
                if let Ok(encoded) = serde_json::to_string(list) {
                    persist_diagnostics_to_vault(
                        PersonalVaultSaveUi {
                            mh_screenings_json: Some(encoded),
                            ..Default::default()
                        },
                        "Saved encrypted guided self-screening to local vault.",
                    );
                }
            }
        });

        // Also record into check-ins / ASRM state so trends and clinician brief stay in sync.
        match inst {
            SelfDiagnosticInstrument::Phq9 => {
                checkins.update(|list| {
                    list.push(MentalHealthCheckIn {
                        recorded_at: "2026-11-29 09:00".into(),
                        hour_offset: 0.0,
                        mood: 6,
                        anxiety: 5,
                        energy: 6,
                        sleep_hours: 7.0,
                        phq9: Some(total),
                        gad7: None,
                        note: format!("Guided PHQ-9 self-check: {total}/27 ({band})"),
                    });
                    #[cfg(any(feature = "hydrate", feature = "csr"))]
                    if let Ok(encoded) = serde_json::to_string(list) {
                        persist_diagnostics_to_vault(
                            PersonalVaultSaveUi {
                                checkins_json: Some(encoded),
                                ..Default::default()
                            },
                            "Saved encrypted PHQ-9 check-in to local vault.",
                        );
                    }
                });
            }
            SelfDiagnosticInstrument::Gad7 => {
                checkins.update(|list| {
                    list.push(MentalHealthCheckIn {
                        recorded_at: "2026-11-29 09:05".into(),
                        hour_offset: 0.0,
                        mood: 6,
                        anxiety: 5,
                        energy: 6,
                        sleep_hours: 7.0,
                        phq9: None,
                        gad7: Some(total),
                        note: format!("Guided GAD-7 self-check: {total}/21 ({band})"),
                    });
                    #[cfg(any(feature = "hydrate", feature = "csr"))]
                    if let Ok(encoded) = serde_json::to_string(list) {
                        persist_diagnostics_to_vault(
                            PersonalVaultSaveUi {
                                checkins_json: Some(encoded),
                                ..Default::default()
                            },
                            "Saved encrypted GAD-7 check-in to local vault.",
                        );
                    }
                });
            }
            SelfDiagnosticInstrument::Asrm => {
                asrm_score.set(Some(total));
            }
            SelfDiagnosticInstrument::Isi => {}
        }

        wizard_started.set(false);
        completed_banner.set(Some(format!(
            "Saved {} self-screening: {total}/{} ({band}). Personal self-screening record for clinician discussion — not a clinical diagnosis.",
            inst.code(),
            inst.max_total()
        )));
    };

    let test_privacy_safe_reminder = move |_| {
        let cfg = cadence_cfg.get_untracked();
        let (title, body) = format_self_diagnostic_notification(
            active_instrument.get_untracked(),
            cfg.privacy_safe_notifications,
        );
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        {
            if let Some(native_status) = app_alert_status.get_untracked().filter(|s| s.enabled) {
                let payload = AppAlertNotificationUi {
                    title: title.clone(),
                    body: body.clone(),
                    severity: "reminder".to_string(),
                    tag: "curie-mh-self-diagnostic-reminder".to_string(),
                };
                if native_status.permission_granted {
                    send_app_alert_notification(&payload, move |res| match res {
                        Ok(dispatch) if dispatch.delivered => {
                            alarm_notice.set(Some(format!(
                                "Sent native app reminder: \"{title} — {body}\""
                            )));
                        }
                        Ok(dispatch) => {
                            alarm_notice.set(Some(format!(
                                "App reminder not delivered ({}). Preview: \"{title} — {body}\"",
                                dispatch.detail
                            )));
                        }
                        Err(err) => {
                            alarm_notice.set(Some(format!(
                                "App reminder error ({err}). Preview: \"{title} — {body}\""
                            )));
                        }
                    });
                    return;
                }
                request_app_alert_permission(move |res| match res {
                    Ok(outcome) if outcome.granted => {
                        probe_app_alerts(move |updated| app_alert_status.set(Some(updated)));
                        send_app_alert_notification(
                            &payload,
                            move |dispatch_res| match dispatch_res {
                                Ok(dispatch) if dispatch.delivered => {
                                    alarm_notice.set(Some(format!(
                                    "Notification permission granted. Sent native app reminder: \"{title} — {body}\""
                                )));
                                }
                                Ok(dispatch) => {
                                    alarm_notice.set(Some(format!(
                                        "Permission granted, reminder status: {}",
                                        dispatch.detail
                                    )));
                                }
                                Err(err) => {
                                    alarm_notice.set(Some(format!("App reminder error: {err}")));
                                }
                            },
                        );
                    }
                    Ok(outcome) => {
                        alarm_notice.set(Some(format!(
                            "App notification permission not granted ({}). Preview: \"{title} — {body}\"",
                            outcome.status
                        )));
                    }
                    Err(err) => {
                        alarm_notice.set(Some(format!(
                            "Could not request app notification permission ({err}). Preview: \"{title} — {body}\""
                        )));
                    }
                });
                return;
            }

            use js_sys::{Array, Function, Object, Reflect};
            use wasm_bindgen::{JsCast, JsValue};
            if let Some(win) = web_sys::window() {
                if let Ok(notif_ctor) =
                    Reflect::get(win.as_ref(), &JsValue::from_str("Notification"))
                {
                    let perm = Reflect::get(&notif_ctor, &JsValue::from_str("permission"))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    if perm == "granted" {
                        let opts = Object::new();
                        let _ = Reflect::set(
                            &opts,
                            &JsValue::from_str("body"),
                            &JsValue::from_str(&body),
                        );
                        let args = Array::of2(&JsValue::from_str(&title), &opts.into());
                        if let Some(ctor_fn) = notif_ctor.dyn_ref::<Function>() {
                            let _ = Reflect::construct(ctor_fn, &args);
                        }
                        alarm_notice
                            .set(Some(format!("Sent browser reminder: \"{title} — {body}\"")));
                        return;
                    } else if perm == "default" {
                        if let Ok(req_fn) =
                            Reflect::get(&notif_ctor, &JsValue::from_str("requestPermission"))
                        {
                            if let Some(func) = req_fn.dyn_ref::<Function>() {
                                let _ = func.call0(&notif_ctor);
                            }
                        }
                        alarm_notice.set(Some(
                            "Requested browser notification permission. Once allowed, click again to test your reminder.".into(),
                        ));
                        return;
                    }
                }
            }
        }
        alarm_notice.set(Some(format!(
            "Preview reminder (on-device): \"{title} — {body}\""
        )));
    };

    view! {
        <section
            data-guided-self-diagnostics="true"
            class="print-hide print:hidden scroll-mt-32 mb-8 rounded-2xl border border-violet-400/30 bg-gradient-to-br from-violet-950/30 via-slate-950/90 to-slate-950 p-6 space-y-5"
        >
            <div class="flex flex-wrap items-start justify-between gap-3 border-b border-white/10 pb-4">
                <div class="max-w-2xl">
                    <p class="text-xs font-semibold uppercase tracking-widest text-violet-300">
                        "Guided Regular Check-Ins · 100% On-Device"
                    </p>
                    <h2 class="mt-1 text-xl font-bold text-white">
                        "Step-by-Step Mood, Anxiety, Energy & Sleep Checks (PHQ-9, GAD-7, ASRM, ISI)"
                    </h2>
                    <p class="mt-1 text-xs leading-relaxed text-slate-300">
                        "Answer short, widely trusted check-in questions at your own pace, see how your scores shift over time, set gentle reminders, and bring a clear summary into your Portable Health Passport. Personal self-check only — never a medical diagnosis."
                    </p>
                </div>
                <A
                    href="/clinical/patient?preset=psychiatrist"
                    attr:class="inline-flex min-h-[40px] shrink-0 items-center rounded-full bg-emerald-500 px-4 py-2 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                >
                    "Share in Health Passport →"
                </A>
            </div>

            // Immediate, non-collapsible crisis escalation banner whenever PHQ-9 item 9 > 0 or severe score
            {move || crisis_escalation_active.get().then(|| view! {
                <div
                    role="alert"
                    data-crisis-escalation-banner="true"
                    class="scroll-mt-32 rounded-2xl border-2 border-rose-400/80 bg-rose-950/80 p-4 space-y-2.5 text-rose-50 shadow-lg"
                >
                    <p class="text-xs font-bold uppercase tracking-widest text-rose-200">
                        "Immediate Support Available — You Do Not Have to Carry This Alone"
                    </p>
                    <p class="text-sm leading-relaxed">
                        "Because you endorsed thoughts of self-harm or severe distress, please reach out for live support right now: Call or text "
                        <strong class="underline">"988"</strong>
                        " (Suicide & Crisis Lifeline, free & confidential, 24/7 in the US/Canada), text "
                        <strong>"HOME to 741741"</strong>
                        " (Crisis Text Line), or call 911 / go to the nearest emergency department if in immediate danger."
                    </p>
                    <div class="flex flex-wrap gap-2">
                        <a
                            href="tel:988"
                            class="inline-flex min-h-[38px] items-center rounded-full bg-rose-500 px-4 py-1.5 text-xs font-bold text-white hover:bg-rose-400"
                        >
                            "Call or Text 988 Now"
                        </a>
                        <button
                            type="button"
                            on:click=move |_| on_open_safety_plan.run(())
                            class="inline-flex min-h-[38px] items-center rounded-full border border-rose-200/50 bg-slate-950/60 px-4 py-1.5 text-xs font-semibold text-rose-100 hover:bg-rose-500/20"
                        >
                            "Open My Personal Safety Plan →"
                        </button>
                    </div>
                </div>
            })}

            // Instrument launcher cards with latest score + delta vs prior
            <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                {SelfDiagnosticInstrument::ALL.iter().copied().map(|inst| {
                    let is_current = move || wizard_started.get() && active_instrument.get() == inst;
                    view! {
                        <button
                            type="button"
                            on:click=move |_| select_instrument(inst)
                            class=move || {
                                if is_current() {
                                    "rounded-xl border-2 border-violet-400 bg-violet-500/15 p-3.5 text-start transition"
                                } else {
                                    "rounded-xl border border-white/10 bg-slate-950/60 p-3.5 text-start transition hover:border-violet-400/45 hover:bg-white/[0.04]"
                                }
                            }
                        >
                            <div class="flex items-start justify-between gap-2">
                                <span class="text-sm font-bold leading-snug text-white">{inst.title()}</span>
                                <span class="shrink-0 rounded-full border border-violet-400/35 bg-violet-500/10 px-2 py-0.5 text-[10px] font-semibold text-violet-200">
                                    {format!("{} Qs", inst.items().len())}
                                </span>
                            </div>
                            <p class="mt-1 text-xs text-slate-300">{inst.plain_subtitle()}</p>
                            <p class="mt-2 font-mono text-[11px] text-cyan-300">
                                {move || {
                                    format_instrument_score_with_delta(inst, &screenings.get())
                                        .unwrap_or_else(|| "Not completed yet — tap to start".into())
                                }}
                            </p>
                        </button>
                    }
                }).collect_view()}
            </div>

            {move || completed_banner.get().map(|msg| view! {
                <p role="status" class="rounded-xl border border-emerald-400/35 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-100">
                    {msg}
                </p>
            })}

            // Active Step-by-Step Guided Wizard
            {move || wizard_started.get().then(|| {
                let inst = active_instrument.get();
                let items = inst.items();
                let total_steps = items.len();
                let idx = step_idx.get().min(total_steps.saturating_sub(1));
                let question_text = items.get(idx).copied().unwrap_or_default();
                let current_val = answers.with(|a| a.get(idx).copied().unwrap_or(0));
                let is_last = idx + 1 >= total_steps;

                view! {
                    <div
                        data-guided-wizard-active="true"
                        class="rounded-2xl border border-violet-400/40 bg-slate-900/85 p-5 space-y-4"
                    >
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <div>
                                <p class="flex flex-wrap items-center gap-1 text-xs font-semibold uppercase tracking-wider text-violet-300">
                                    <span>{format!("{} · Question {} of {}", inst.title(), idx + 1, total_steps)}</span>
                                    <InfoTip term=inst.code() text=inst.info_tip_text() />
                                </p>
                                <p class="mt-0.5 text-xs text-slate-400">{inst.timeframe_prompt()}</p>
                            </div>
                            <button
                                type="button"
                                on:click=move |_| wizard_started.set(false)
                                class="rounded-full border border-white/15 px-3 py-1 text-xs text-slate-300 hover:bg-white/10"
                            >
                                "Close"
                            </button>
                        </div>

                        <p class="text-base font-semibold leading-snug text-white">
                            {format!("{}. {question_text}", idx + 1)}
                        </p>

                        <div class="grid gap-2 sm:grid-cols-2">
                            {inst.choice_labels().iter().copied().map(|(val, lbl)| {
                                let selected = current_val == val;
                                view! {
                                    <button
                                        type="button"
                                        aria-pressed=selected.to_string()
                                        on:click=move |_| {
                                            answers.update(|a| {
                                                if idx < a.len() {
                                                    a[idx] = val;
                                                }
                                            });
                                        }
                                        class=if selected {
                                            "min-h-[42px] rounded-xl border-2 border-violet-400 bg-violet-500/20 px-3.5 py-2 text-start text-xs font-semibold text-white transition"
                                        } else {
                                            "min-h-[42px] rounded-xl border border-white/15 bg-slate-950/70 px-3.5 py-2 text-start text-xs text-slate-200 transition hover:border-white/30"
                                        }
                                    >
                                        {lbl}
                                    </button>
                                }
                            }).collect_view()}
                        </div>

                        <div class="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-white/10">
                            <button
                                type="button"
                                disabled=idx == 0
                                on:click=move |_| step_idx.update(|i| *i = i.saturating_sub(1))
                                class="min-h-[38px] rounded-full border border-white/15 px-4 py-1.5 text-xs font-medium text-slate-200 disabled:opacity-40 hover:bg-white/10"
                            >
                                "← Back"
                            </button>
                            {if is_last {
                                view! {
                                    <button
                                        type="button"
                                        on:click=finish_screening
                                        class="min-h-[38px] rounded-full bg-emerald-500 px-5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
                                    >
                                        {format!("Complete & Save {}", inst.code())}
                                    </button>
                                }.into_any()
                            } else {
                                view! {
                                    <button
                                        type="button"
                                        on:click=move |_| step_idx.update(|i| *i = (*i + 1).min(total_steps.saturating_sub(1)))
                                        class="min-h-[38px] rounded-full bg-violet-400 px-5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-violet-300"
                                    >
                                        "Next →"
                                    </button>
                                }.into_any()
                            }}
                        </div>
                    </div>
                }
            })}

            // Recurring Cadence Scheduler + Privacy-Safe Browser Reminders + Passport Opt-In
            <div class="grid gap-4 lg:grid-cols-2">
                <div data-self-diagnostic-cadence="true" class="rounded-xl border border-white/10 bg-slate-950/60 p-4 space-y-3">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <div>
                            <h3 class="text-sm font-semibold text-white">
                                "Regular Self-Diagnostic Cadence & Reminders"
                            </h3>
                            <p class="text-[11px] text-slate-400">
                                "Build a gentle routine backed by local reminders & calendar export (privacy-safe lock-screen copy by default)."
                            </p>
                        </div>
                        {move || {
                            let tasks = cadence_to_care_tasks(&cadence_cfg.get());
                            let ics = render_care_tasks_ics(&tasks, "Curie Mental Health Check-In Cadence");
                            let href = data_download_uri("text/calendar;charset=utf-8", &ics);
                            view! {
                                <a
                                    href=href
                                    download="curie-mental-health-cadence.ics"
                                    class="rounded-full border border-violet-400/40 bg-violet-500/10 px-3 py-1 text-[11px] font-semibold text-violet-200 hover:bg-violet-500/20"
                                >
                                    "Add to Calendar (.ics)"
                                </a>
                            }
                        }}
                    </div>

                    <div class="grid gap-2 sm:grid-cols-2 text-xs text-slate-200">
                        <label class="flex items-center gap-2">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().daily_brief_checkin
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.daily_brief_checkin = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-violet-400"
                            />
                            "Daily brief mood & sleep check-in"
                        </label>
                        <label class="flex items-center gap-2">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().phq9_biweekly
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.phq9_biweekly = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-violet-400"
                            />
                            "Every 2 weeks: Mood & Depression (PHQ-9)"
                        </label>
                        <label class="flex items-center gap-2">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().gad7_biweekly
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.gad7_biweekly = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-violet-400"
                            />
                            "Every 2 weeks: Anxiety (GAD-7)"
                        </label>
                        <label class="flex items-center gap-2">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().asrm_weekly
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.asrm_weekly = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-violet-400"
                            />
                            "Weekly: Elevated Energy & Mood (ASRM)"
                        </label>
                        <label class="flex items-center gap-2">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().isi_weekly
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.isi_weekly = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-violet-400"
                            />
                            "Weekly: Sleep & Insomnia (ISI)"
                        </label>
                        <label class="flex items-center gap-2 text-emerald-200">
                            <input
                                type="checkbox"
                                prop:checked=move || cadence_cfg.get().privacy_safe_notifications
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    cadence_cfg.update(|c| {
                                        c.privacy_safe_notifications = v;
                                        #[cfg(any(feature = "hydrate", feature = "csr"))]
                                        {
                                            save_mh_json(STORAGE_KEY_MH_CADENCE, c);
                                            if let Ok(encoded) = serde_json::to_string(c) {
                                                persist_diagnostics_to_vault(
                                                    PersonalVaultSaveUi {
                                                        mh_cadence_json: Some(encoded),
                                                        ..Default::default()
                                                    },
                                                    "Saved encrypted reminder cadence to local vault.",
                                                );
                                            }
                                        }
                                    });
                                }
                                class="accent-emerald-400"
                            />
                            "Privacy-safe lock-screen reminder text"
                        </label>
                    </div>

                    <div class="flex flex-wrap items-center gap-2 pt-1">
                        <button
                            type="button"
                            on:click=test_privacy_safe_reminder
                            class="min-h-[34px] rounded-full border border-white/15 bg-white/5 px-3 py-1 text-xs font-medium text-slate-200 hover:bg-white/10"
                        >
                            {move || if app_alert_status.get().is_some_and(|s| s.enabled) {
                                "Test App Reminder"
                            } else {
                                "Test Browser Reminder"
                            }}
                        </button>
                        {move || alarm_notice.get().map(|n| view! {
                            <span role="status" class="text-[11px] text-emerald-300">{n}</span>
                        })}
                    </div>
                </div>

                // Health Passport Bridge Card (Psychiatrist / Therapist preset)
                <div class="rounded-xl border border-emerald-400/25 bg-emerald-500/[0.05] p-4 flex flex-col justify-between gap-3">
                    <div class="space-y-1.5">
                        <p class="flex flex-wrap items-center gap-1 text-[11px] font-semibold uppercase tracking-widest text-emerald-300">
                            <span>"Health Passport Sync · Private by Default (Extra Privacy Lock)"</span>
                            <InfoTip
                                term="42 CFR Part 2 & § 2.31(b)"
                                text="Extra U.S. federal privacy rules for substance-use records and separate therapy/counseling notes. They stay hidden from your doctor handout unless you separately check their opt-in boxes."
                            />
                        </p>
                        <h3 class="text-sm font-bold text-white">
                            "Your Check-Ins Sync Locally to Your Portable Health Passport"
                        </h3>
                        <p class="text-xs leading-relaxed text-slate-300">
                            "Included automatically only when you pick the Psychiatrist or Therapist visit preset (unchecked by default for Endocrinology and regular Medical visits). Private journal/therapy notes (§ 2.31(b)) and extra-protected substance-use records (42 CFR Part 2) stay hidden unless you separately opt in."
                        </p>
                        <label class="flex items-center gap-2 pt-1 text-xs text-slate-200">
                            <input
                                type="checkbox"
                                prop:checked=move || include_safety_plan_in_passport.get()
                                on:change=move |ev| include_safety_plan_in_passport.set(event_target_checked(&ev))
                                class="accent-emerald-400"
                            />
                            "Opt-in: Include Personal Safety Plan contact highlight in Passport summary"
                        </label>
                    </div>
                    <div class="flex flex-wrap items-center gap-2">
                        <A
                            href="/clinical/patient?preset=psychiatrist"
                            attr:class="inline-flex min-h-[38px] items-center rounded-full bg-emerald-500 px-4 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400"
                        >
                            "Open Health Passport (Psychiatrist) →"
                        </A>
                        <A
                            href="/clinical/patient?preset=therapist"
                            attr:class="inline-flex min-h-[38px] items-center rounded-full border border-emerald-400/35 bg-slate-950/60 px-3.5 py-1.5 text-xs font-semibold text-emerald-200 hover:bg-emerald-500/15"
                        >
                            "Therapist Preset →"
                        </A>
                    </div>
                </div>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mental_health_episodes::summarize_episode_cadence;

    #[test]
    fn guided_instruments_cover_validated_item_counts_and_bands() {
        assert_eq!(SelfDiagnosticInstrument::Phq9.items().len(), 9);
        assert_eq!(SelfDiagnosticInstrument::Gad7.items().len(), 7);
        assert_eq!(SelfDiagnosticInstrument::Asrm.items().len(), 5);
        assert_eq!(SelfDiagnosticInstrument::Isi.items().len(), 7);
        assert_eq!(classify_isi(5), "No clinically significant insomnia");
        assert_eq!(classify_isi(12), "Subthreshold insomnia");
        assert_eq!(classify_isi(18), "Moderate insomnia");
        assert_eq!(classify_isi(24), "Severe insomnia");
    }

    #[test]
    fn privacy_safe_notifications_never_leak_clinical_terms_or_scores() {
        let (title, body) =
            format_self_diagnostic_notification(SelfDiagnosticInstrument::Phq9, true);
        assert!(!title.contains("PHQ-9"));
        assert!(!body.contains("PHQ-9"));
        assert!(!body.to_ascii_lowercase().contains("depression"));
    }

    #[test]
    fn score_deltas_and_passport_summary_compute_cleanly() {
        let list = vec![
            CompletedScreeningEntry {
                id: "1".into(),
                instrument: SelfDiagnosticInstrument::Phq9,
                recorded_at: "2026-11-15".into(),
                total_score: 11,
                band: "Moderate".into(),
                phq9_item9_endorsed: false,
            },
            CompletedScreeningEntry {
                id: "2".into(),
                instrument: SelfDiagnosticInstrument::Phq9,
                recorded_at: "2026-11-29".into(),
                total_score: 8,
                band: "Mild".into(),
                phq9_item9_endorsed: false,
            },
        ];
        let formatted =
            format_instrument_score_with_delta(SelfDiagnosticInstrument::Phq9, &list).unwrap();
        assert!(formatted.contains("8 / 27"));
        assert!(formatted.contains("-3 vs prior"));

        let cadence = summarize_episode_cadence(&[], Some(4), 7.5);
        let snap = build_mental_health_passport_summary(&list, &[], &cadence, Some(4), None);
        assert!(snap
            .latest_phq9
            .as_deref()
            .is_some_and(|v| v.contains("-3 vs prior")));
        assert!(snap.safety_plan_summary.is_none());

        let tasks = cadence_to_care_tasks(&SelfDiagnosticCadenceConfig::default());
        assert!(tasks.len() >= 3);
        let ics = render_care_tasks_ics(&tasks, "Check-Ins");
        assert!(ics.contains("BEGIN:VCALENDAR"));
        assert!(ics.contains("PHQ-9"));
    }
}
