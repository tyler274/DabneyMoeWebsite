//! Portable, physician-owned panel summary & shift sign-out passport
//! (`dabney.panel_passport.v1`).
//!
//! Expands the Health Passport concept to a physician's entire patient panel:
//! - Save & verify an entire clinic panel + scheduled care tasks + draft review
//!   standing + shift handoff notes into a single SHA-256-verified JSON file.
//! - Import any patient's `dabney.health_passport.v1` JSON directly into the
//!   physician's live panel (merging records/meds/allergies/problems or adding
//!   a new chart).
//! - Export a self-contained printable 1-page Shift Sign-Out / Rounding Brief
//!   (`.html`) and Markdown summary sorted by urgency.
//! - Enforces the same 42 CFR Part 2 + `§ 2.31(b)` fail-closed guard as the
//!   Patient Health Passport.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::ehr_portal::{html_escape, sha256_hex, AllergyEntry};
use crate::passport::{HealthPassport, PassportExportOptions};
use crate::tasks::{CareTask, CareTaskStatus};
use crate::{
    ChartRecord, ConfidentialityClass, FollowUp, Medication, PatientChart, Problem, ReplyDraft,
    Urgency, VisitSlot, PART2_REDISCLOSURE_NOTICE_LONG,
};

/// Canonical version identifier embedded in every Physician Panel Passport JSON file.
pub const PANEL_PASSPORT_SCHEMA: &str = "dabney.panel_passport.v1";

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_false(v: &bool) -> bool {
    !*v
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_zero(v: &usize) -> bool {
    *v == 0
}

/// One patient entry persisted inside a [`PanelPassport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelPassportPatient {
    pub patient_id: String,
    pub display_name: String,
    pub mrn: String,
    pub birth_date: String,
    pub primary_focus: String,
    pub summary: String,
    pub urgency: Urgency,
    pub visit: Option<VisitSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allergies: Vec<AllergyEntry>,
    pub problems: Vec<Problem>,
    pub medications: Vec<Medication>,
    pub records: Vec<ChartRecord>,
    pub follow_ups: Vec<FollowUp>,
    pub reply_draft: Option<ReplyDraft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_status: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub handoff_note: String,
}

impl PanelPassportPatient {
    #[must_use]
    pub fn to_patient_chart(&self) -> PatientChart {
        PatientChart {
            id: self.patient_id.clone(),
            display_name: self.display_name.clone(),
            mrn: self.mrn.clone(),
            birth_date: self.birth_date.clone(),
            primary_focus: self.primary_focus.clone(),
            summary: self.summary.clone(),
            urgency: self.urgency,
            visit: self.visit.clone(),
            problems: self.problems.clone(),
            medications: self.medications.clone(),
            records: self.records.clone(),
            follow_ups: self.follow_ups.clone(),
            reply_draft: self.reply_draft.clone(),
        }
    }
}

/// Persisted, SHA-256-verified Physician Panel Passport (`dabney.panel_passport.v1`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelPassport {
    pub schema_version: String,
    pub panel_passport_id: String,
    pub generated_at: String,
    pub clinician_label: String,
    pub practice_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shift_handoff_notes: String,
    pub is_synthetic_demo: bool,
    pub patients: Vec<PanelPassportPatient>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub care_tasks: Vec<CareTask>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub part2_sud_included: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excluded_part2_record_count: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excluded_part2_counseling_note_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part2_redisclosure_notice: Option<String>,
    pub integrity_sha256: String,
}

impl PanelPassport {
    /// Recomputes the canonical SHA-256 digest over all panel fields (excluding
    /// `integrity_sha256` itself) and returns whether it matches.
    #[must_use]
    pub fn verify_integrity(&self) -> bool {
        self.integrity_sha256 == compute_panel_passport_digest(self)
    }

    /// Reconstructs the live panel charts from this persisted passport.
    #[must_use]
    pub fn to_patient_charts(&self) -> Vec<PatientChart> {
        self.patients
            .iter()
            .map(PanelPassportPatient::to_patient_chart)
            .collect()
    }

    /// Reconstructs the per-patient allergy map from this persisted passport.
    #[must_use]
    pub fn allergies_by_patient(&self) -> HashMap<String, Vec<AllergyEntry>> {
        self.patients
            .iter()
            .map(|p| (p.patient_id.clone(), p.allergies.clone()))
            .collect()
    }
}

fn compute_panel_passport_digest(passport: &PanelPassport) -> String {
    let mut normalized = passport.clone();
    normalized.integrity_sha256.clear();
    let canonical = serde_json::to_string(&normalized).unwrap_or_default();
    sha256_hex(canonical.as_bytes())
}

/// Builds a verified [`PanelPassport`] honoring explicit 42 CFR Part 2 +
/// `§ 2.31(b)` fail-closed filtering options.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_panel_passport_with_options(
    panel: &[PatientChart],
    allergies_by_patient: &HashMap<String, Vec<AllergyEntry>>,
    care_tasks: &[CareTask],
    draft_statuses: &HashMap<String, String>,
    clinician_label: &str,
    practice_name: &str,
    shift_handoff_notes: &str,
    generated_at: &str,
    options: PassportExportOptions,
) -> PanelPassport {
    let allow_part2 = options.include_part2_sud_records;
    let allow_counseling_notes = allow_part2 && options.include_part2_sud_counseling_notes;

    let item_permitted = |conf: ConfidentialityClass| -> bool {
        match conf {
            ConfidentialityClass::StandardHipaa => true,
            ConfidentialityClass::Part2Sud => allow_part2,
            ConfidentialityClass::Part2SudCounselingNotes => allow_counseling_notes,
        }
    };

    let mut excluded_part2_record_count = 0usize;
    let mut excluded_part2_counseling_note_count = 0usize;
    let mut part2_sud_included = false;

    let mut patients = Vec::with_capacity(panel.len());
    for chart in panel {
        let patient_allergies = allergies_by_patient
            .get(&chart.id)
            .cloned()
            .unwrap_or_default();

        for rec in &chart.records {
            if rec.confidentiality.is_part2_counseling_notes() && !allow_counseling_notes {
                excluded_part2_counseling_note_count += 1;
            }
            if rec.confidentiality.is_part2_sud() && !item_permitted(rec.confidentiality) {
                excluded_part2_record_count += 1;
            }
        }

        let records: Vec<ChartRecord> = chart
            .records
            .iter()
            .filter(|r| item_permitted(r.confidentiality))
            .cloned()
            .collect();
        let allergies: Vec<AllergyEntry> = patient_allergies
            .into_iter()
            .filter(|a| item_permitted(a.confidentiality))
            .collect();
        let problems: Vec<Problem> = chart
            .problems
            .iter()
            .filter(|p| item_permitted(p.confidentiality))
            .cloned()
            .collect();
        let medications: Vec<Medication> = chart
            .medications
            .iter()
            .filter(|m| item_permitted(m.confidentiality))
            .cloned()
            .collect();

        if records.iter().any(|r| r.confidentiality.is_part2_sud())
            || allergies.iter().any(|a| a.confidentiality.is_part2_sud())
            || problems.iter().any(|p| p.confidentiality.is_part2_sud())
            || medications.iter().any(|m| m.confidentiality.is_part2_sud())
        {
            part2_sud_included = true;
        }

        let draft_status = draft_statuses.get(&chart.id).cloned();

        patients.push(PanelPassportPatient {
            patient_id: chart.id.clone(),
            display_name: chart.display_name.clone(),
            mrn: chart.mrn.clone(),
            birth_date: chart.birth_date.clone(),
            primary_focus: chart.primary_focus.clone(),
            summary: chart.summary.clone(),
            urgency: chart.urgency,
            visit: chart.visit.clone(),
            allergies,
            problems,
            medications,
            records,
            follow_ups: chart.follow_ups.clone(),
            reply_draft: chart.reply_draft.clone(),
            draft_status,
            handoff_note: String::new(),
        });
    }

    let part2_redisclosure_notice =
        part2_sud_included.then(|| PART2_REDISCLOSURE_NOTICE_LONG.to_string());

    let mut passport = PanelPassport {
        schema_version: PANEL_PASSPORT_SCHEMA.to_string(),
        panel_passport_id: format!("pp-panel-{}pts", patients.len()),
        generated_at: generated_at.to_string(),
        clinician_label: clinician_label.trim().to_string(),
        practice_name: practice_name.trim().to_string(),
        shift_handoff_notes: shift_handoff_notes.trim().to_string(),
        is_synthetic_demo: true,
        patients,
        care_tasks: care_tasks.to_vec(),
        part2_sud_included,
        excluded_part2_record_count,
        excluded_part2_counseling_note_count,
        part2_redisclosure_notice,
        integrity_sha256: String::new(),
    };
    passport.integrity_sha256 = compute_panel_passport_digest(&passport);
    passport
}

/// Parses and SHA-256-verifies a persisted `dabney.panel_passport.v1` JSON file.
pub fn parse_panel_passport_json(raw: &str) -> Result<PanelPassport, String> {
    let passport: PanelPassport = serde_json::from_str(raw)
        .map_err(|err| format!("Could not parse Dabney Panel Passport JSON: {err}"))?;
    if passport.schema_version != PANEL_PASSPORT_SCHEMA {
        return Err(format!(
            "Unsupported Panel Passport schema `{}` (expected `{PANEL_PASSPORT_SCHEMA}`).",
            passport.schema_version
        ));
    }
    if !passport.verify_integrity() {
        return Err(
            "Panel Passport SHA-256 integrity check failed: file was modified or truncated.".into(),
        );
    }
    Ok(passport)
}

/// Outcome summary when importing a patient's `dabney.health_passport.v1` JSON
/// into a physician's live patient panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelImportSummary {
    pub patient_id: String,
    pub display_name: String,
    pub created_new: bool,
    pub added_records: usize,
    pub added_medications: usize,
    pub added_problems: usize,
    pub added_allergies: usize,
    pub imported_tasks: usize,
}

/// Converts optional Diabetes Panel and Mental Health Self-Diagnostics summaries
/// carried inside an imported patient [`HealthPassport`] into structured, cited
/// [`ChartRecord`] entries so physicians see them immediately in the chart view.
fn synthesized_summary_records(patient_passport: &HealthPassport) -> Vec<ChartRecord> {
    let mut out = Vec::new();
    let slug = patient_passport.file_slug();
    if let Some(ds) = &patient_passport.diabetes_summary {
        let mut kvs = vec![
            ("Monitor".into(), ds.monitor_name.clone()),
            ("Window".into(), ds.window_label.clone()),
            ("Mean".into(), ds.mean_mg_dl.clone()),
            ("GMI".into(), ds.gmi_percent.clone()),
            ("TIR 70-180".into(), ds.tir_70_180_pct.clone()),
            ("CV%".into(), ds.cv_percent.clone()),
        ];
        if let Some(a1c) = &ds.latest_hba1c {
            kvs.push(("Lab HbA1c".into(), a1c.clone()));
        }
        out.push(ChartRecord {
            id: format!("hp-{slug}-diabetes-summary"),
            kind: crate::RecordKind::CgmSummary,
            title: format!("Imported Diabetes & CGM Panel Summary ({})", ds.monitor_name),
            recorded_at: patient_passport.generated_at.clone(),
            source_label: "Patient Health Passport · Diabetes Panel".into(),
            body: format!(
                "{} ({} window, {} readings, wear {}): Mean {}, GMI {}, TIR 70–180 {}, Tight 70–140 {}, CV {}, GRI {}, {} hypo episode(s).{}",
                ds.monitor_name,
                ds.window_label,
                ds.reading_count,
                ds.active_wear_pct,
                ds.mean_mg_dl,
                ds.gmi_percent,
                ds.tir_70_180_pct,
                ds.titr_70_140_pct,
                ds.cv_percent,
                ds.gri_score,
                ds.hypo_episode_count,
                if ds.diabetes_medications.is_empty() {
                    String::new()
                } else {
                    format!(" Regimen: {}.", ds.diabetes_medications.join("; "))
                }
            ),
            key_values: kvs,
            confidentiality: crate::ConfidentialityClass::StandardHipaa,
        });
    }
    if let Some(mh) = &patient_passport.mental_health_summary {
        let mut kvs = Vec::new();
        let mut parts = Vec::new();
        if let Some(v) = &mh.latest_phq9 {
            kvs.push(("PHQ-9".into(), v.clone()));
            parts.push(format!("PHQ-9 {v}"));
        }
        if let Some(v) = &mh.latest_gad7 {
            kvs.push(("GAD-7".into(), v.clone()));
            parts.push(format!("GAD-7 {v}"));
        }
        if let Some(v) = &mh.latest_asrm {
            kvs.push(("ASRM".into(), v.clone()));
            parts.push(format!("ASRM {v}"));
        }
        if let Some(v) = &mh.latest_isi {
            kvs.push(("ISI".into(), v.clone()));
            parts.push(format!("ISI {v}"));
        }
        if let Some(c) = &mh.checkin_summary {
            parts.push(c.clone());
        }
        if let Some(cad) = &mh.cadence_status {
            parts.push(format!("Cadence: {cad}"));
        }
        out.push(ChartRecord {
            id: format!("hp-{slug}-mental-health-summary"),
            kind: crate::RecordKind::ProgressNote,
            title: "Imported Mental Health Self-Diagnostics Summary (Non-Diagnostic)".into(),
            recorded_at: patient_passport.generated_at.clone(),
            source_label: "Patient Health Passport · Mental Health".into(),
            body: if parts.is_empty() {
                "Patient-shared mental health self-diagnostic summary.".into()
            } else {
                parts.join(" · ")
            },
            key_values: kvs,
            confidentiality: crate::ConfidentialityClass::StandardHipaa,
        });
    }
    out
}

/// Merges a verified patient [`HealthPassport`] directly into a physician's
/// live panel (updating an existing patient matched by MRN or display name, or
/// adding a new patient chart to the panel).
pub fn merge_patient_passport_into_panel(
    panel: &mut Vec<PatientChart>,
    allergies_by_patient: &mut HashMap<String, Vec<AllergyEntry>>,
    patient_passport: &HealthPassport,
) -> PanelImportSummary {
    let extra_summary_records = synthesized_summary_records(patient_passport);
    let existing_idx = panel.iter().position(|chart| {
        (!patient_passport.identifier.trim().is_empty()
            && chart.mrn.eq_ignore_ascii_case(&patient_passport.identifier))
            || chart
                .display_name
                .eq_ignore_ascii_case(&patient_passport.owner_name)
    });

    if let Some(idx) = existing_idx {
        let chart = &mut panel[idx];
        let mut added_records = 0usize;
        for rec in patient_passport
            .records
            .iter()
            .chain(extra_summary_records.iter())
        {
            if !chart.records.iter().any(|r| r.id == rec.id) {
                chart.records.insert(0, rec.clone());
                added_records += 1;
            }
        }
        let mut added_medications = 0usize;
        for med in &patient_passport.medications {
            if !chart
                .medications
                .iter()
                .any(|m| m.name.eq_ignore_ascii_case(&med.name))
            {
                chart.medications.push(med.clone());
                added_medications += 1;
            }
        }
        let mut added_problems = 0usize;
        for prob in &patient_passport.problems {
            if !chart
                .problems
                .iter()
                .any(|p| p.label.eq_ignore_ascii_case(&prob.label))
            {
                chart.problems.push(prob.clone());
                added_problems += 1;
            }
        }
        let patient_id = chart.id.clone();
        let display_name = chart.display_name.clone();
        let allergy_list = allergies_by_patient.entry(patient_id.clone()).or_default();
        let mut added_allergies = 0usize;
        for alg in &patient_passport.allergies {
            if !allergy_list
                .iter()
                .any(|a| a.substance.eq_ignore_ascii_case(&alg.substance))
            {
                allergy_list.push(alg.clone());
                added_allergies += 1;
            }
        }
        PanelImportSummary {
            patient_id,
            display_name,
            created_new: false,
            added_records,
            added_medications,
            added_problems,
            added_allergies,
            imported_tasks: patient_passport.care_tasks.len(),
        }
    } else {
        let slug = patient_passport.file_slug();
        let mut candidate_id = format!("pt-import-{slug}");
        let mut suffix = 2usize;
        while panel.iter().any(|p| p.id == candidate_id) {
            candidate_id = format!("pt-import-{slug}-{suffix}");
            suffix += 1;
        }
        let follow_ups: Vec<FollowUp> = patient_passport
            .visit_questions
            .iter()
            .enumerate()
            .map(|(i, q)| FollowUp {
                id: format!("{candidate_id}-q-{}", i + 1),
                summary: format!("Patient question: {q}"),
                standing: crate::FollowUpStanding::DueToday,
                next_check: "Next visit".into(),
            })
            .collect();
        let summary = if !patient_passport.summary_headline.trim().is_empty() {
            patient_passport.summary_headline.clone()
        } else if !patient_passport.visit_note.trim().is_empty() {
            patient_passport.visit_note.clone()
        } else {
            format!(
                "Imported from Patient Health Passport ({} record(s), {} med(s)).",
                patient_passport.records.len(),
                patient_passport.medications.len()
            )
        };
        let chart = PatientChart {
            id: candidate_id.clone(),
            display_name: patient_passport.owner_name.clone(),
            mrn: if patient_passport.identifier.trim().is_empty() {
                format!("HP-{}", panel.len() + 1)
            } else {
                patient_passport.identifier.clone()
            },
            birth_date: patient_passport.birth_date.clone(),
            primary_focus: if patient_passport.primary_focus.trim().is_empty() {
                "Imported Patient Health Passport".into()
            } else {
                patient_passport.primary_focus.clone()
            },
            summary,
            urgency: Urgency::Moderate,
            visit: Some(VisitSlot {
                starts_at: "Intake".into(),
                reason: "Imported Health Passport review".into(),
                modality: "New intake".into(),
            }),
            problems: patient_passport.problems.clone(),
            medications: patient_passport.medications.clone(),
            records: {
                let mut recs = extra_summary_records;
                recs.extend(patient_passport.records.iter().cloned());
                recs
            },
            follow_ups,
            reply_draft: None,
        };
        let added_records = chart.records.len();
        let added_medications = chart.medications.len();
        let added_problems = chart.problems.len();
        let added_allergies = patient_passport.allergies.len();
        let display_name = chart.display_name.clone();
        panel.push(chart);
        allergies_by_patient.insert(candidate_id.clone(), patient_passport.allergies.clone());
        PanelImportSummary {
            patient_id: candidate_id,
            display_name,
            created_new: true,
            added_records,
            added_medications,
            added_problems,
            added_allergies,
            imported_tasks: patient_passport.care_tasks.len(),
        }
    }
}

const fn urgency_sort_rank(urgency: Urgency) -> u8 {
    match urgency {
        Urgency::High => 0,
        Urgency::Moderate => 1,
        Urgency::Routine => 2,
    }
}

/// Renders a self-contained printable 1-page Shift Sign-Out / Rounding Sheet
/// HTML document sorted by clinical urgency (`High` → `Moderate` → `Routine`).
#[must_use]
pub fn render_panel_passport_html(passport: &PanelPassport) -> String {
    let mut sorted: Vec<&PanelPassportPatient> = passport.patients.iter().collect();
    sorted.sort_by_key(|p| urgency_sort_rank(p.urgency));

    let open_tasks: Vec<&CareTask> = passport
        .care_tasks
        .iter()
        .filter(|t| !matches!(t.status, CareTaskStatus::Completed))
        .collect();

    let mut rows_html = String::new();
    for pt in &sorted {
        let badge_style = match pt.urgency {
            Urgency::High => "background:#fee2e2;color:#991b1b;border:1px solid #fca5a5;",
            Urgency::Moderate => "background:#fef3c7;color:#92400e;border:1px solid #fcd34d;",
            Urgency::Routine => "background:#dcfce7;color:#166534;border:1px solid #86efac;",
        };
        let visit_str = pt
            .visit
            .as_ref()
            .map(|v| format!("{} ({}) — {}", v.starts_at, v.modality, v.reason))
            .unwrap_or_else(|| "No scheduled slot".into());
        let meds_str = if pt.medications.is_empty() {
            "None listed".to_string()
        } else {
            pt.medications
                .iter()
                .map(|m| format!("{} {}", m.name, m.dose))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let allergies_str = if pt.allergies.is_empty() {
            "None listed".to_string()
        } else {
            pt.allergies
                .iter()
                .map(|a| format!("{} ({})", a.substance, a.reaction))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let draft_badge = match pt.draft_status.as_deref() {
            Some("approved") => "Reply approved",
            Some("dismissed") => "Reply dismissed",
            _ if pt.reply_draft.is_some() => "Pending reply draft",
            _ => "No pending draft",
        };
        rows_html.push_str(&format!(
            "<section class=\"pt-card\">\
                <div class=\"pt-head\">\
                    <div><strong>{}</strong> <span class=\"meta\">MRN {} · DOB {}</span></div>\
                    <span class=\"badge\" style=\"{}\">{}</span>\
                </div>\
                <p class=\"focus\">{}</p>\
                <p class=\"summary\">{}</p>\
                <div class=\"grid\">\
                    <div><strong>Visit:</strong> {}</div>\
                    <div><strong>Inbox:</strong> {}</div>\
                    <div><strong>Meds:</strong> {}</div>\
                    <div><strong>Allergies:</strong> {}</div>\
                </div>\
            </section>",
            html_escape(&pt.display_name),
            html_escape(&pt.mrn),
            html_escape(&pt.birth_date),
            badge_style,
            html_escape(pt.urgency.label()),
            html_escape(&pt.primary_focus),
            html_escape(&pt.summary),
            html_escape(&visit_str),
            html_escape(draft_badge),
            html_escape(&meds_str),
            html_escape(&allergies_str),
        ));
    }

    let tasks_html = if open_tasks.is_empty() {
        "<p class=\"meta\">No open panel care tasks.</p>".to_string()
    } else {
        let mut items = String::from("<ul>");
        for t in open_tasks {
            items.push_str(&format!(
                "<li><strong>[{}]</strong> {} — <em>{}</em> ({})</li>",
                html_escape(t.priority.label()),
                html_escape(&t.title),
                html_escape(&t.due_at),
                html_escape(t.category.short_label()),
            ));
        }
        items.push_str("</ul>");
        items
    };

    let part2_banner = if let Some(notice) = &passport.part2_redisclosure_notice {
        format!(
            "<div class=\"part2\"><strong>42 CFR § 2.32 Prohibition on Redisclosure:</strong> {}</div>",
            html_escape(notice)
        )
    } else {
        String::new()
    };

    let handoff_html = if passport.shift_handoff_notes.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<section class=\"handoff\"><h2>Shift Handoff Notes</h2><p>{}</p></section>",
            html_escape(&passport.shift_handoff_notes)
        )
    };

    let short_hash: String = passport.integrity_sha256.chars().take(16).collect();
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"/>\
        <title>Shift Sign-Out — {}</title>\
        <style>\
            body{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;color:#0f172a;margin:24px;line-height:1.45;font-size:13px;}}\
            header{{border-bottom:2px solid #0f172a;padding-bottom:10px;margin-bottom:14px;display:flex;justify-content:space-between;align-items:flex-end;gap:12px;}}\
            h1{{margin:0;font-size:20px;}} h2{{font-size:14px;margin:14px 0 6px;text-transform:uppercase;letter-spacing:.05em;color:#334155;}}\
            .meta{{color:#475569;font-size:12px;}} .pt-card{{border:1px solid #cbd5e1;border-radius:8px;padding:10px 12px;margin-bottom:10px;page-break-inside:avoid;}}\
            .pt-head{{display:flex;justify-content:space-between;align-items:center;gap:8px;}} .badge{{font-size:11px;font-weight:700;padding:2px 8px;border-radius:999px;}}\
            .focus{{margin:4px 0 2px;font-weight:600;color:#0f766e;}} .summary{{margin:2px 0 8px;}}\
            .grid{{display:grid;grid-template-columns:1fr 1fr;gap:4px 14px;font-size:12px;}}\
            .handoff{{border:1px solid #94a3b8;background:#f8fafc;border-radius:8px;padding:10px 12px;margin-bottom:12px;}}\
            .part2{{border:2px solid #b45309;background:#fffbeb;padding:10px 12px;border-radius:8px;margin-bottom:12px;font-size:11px;}}\
            footer{{margin-top:16px;border-top:1px solid #cbd5e1;padding-top:8px;font-size:11px;color:#64748b;}}\
            @media print{{body{{margin:12px;}}}}\
        </style></head><body>\
        <header>\
            <div><h1>{} — Shift Sign-Out &amp; Rounding Sheet</h1>\
            <div class=\"meta\">Clinician: {} · {} patient(s) · Generated {}</div></div>\
            <div class=\"meta\">Schema: {}<br/>SHA-256: {}…</div>\
        </header>\
        {}{}\
        <h2>Patient Panel (Sorted by Urgency)</h2>{}\
        <h2>Open Care Tasks &amp; Follow-Ups</h2>{}\
        <footer>Generated locally in browser by Dabney.moe Curie Workspace (zero server storage). Synthetic demo: {}.</footer>\
        </body></html>",
        html_escape(&passport.practice_name),
        html_escape(&passport.practice_name),
        html_escape(&passport.clinician_label),
        passport.patients.len(),
        html_escape(&passport.generated_at),
        html_escape(&passport.schema_version),
        html_escape(&short_hash),
        part2_banner,
        handoff_html,
        rows_html,
        tasks_html,
        passport.is_synthetic_demo,
    )
}

/// Renders a concise Markdown Shift Sign-Out summary of a [`PanelPassport`].
#[must_use]
pub fn render_panel_passport_markdown(passport: &PanelPassport) -> String {
    let mut sorted: Vec<&PanelPassportPatient> = passport.patients.iter().collect();
    sorted.sort_by_key(|p| urgency_sort_rank(p.urgency));

    let mut md = String::new();
    md.push_str(&format!(
        "# {} — Shift Sign-Out ({})\n\n",
        passport.practice_name, passport.generated_at
    ));
    md.push_str(&format!(
        "- **Clinician:** {}\n- **Patients:** {}\n- **SHA-256:** `{}`\n\n",
        passport.clinician_label,
        passport.patients.len(),
        passport.integrity_sha256
    ));
    if let Some(notice) = &passport.part2_redisclosure_notice {
        md.push_str(&format!(
            "> **42 CFR § 2.32 Prohibition on Redisclosure:** {notice}\n\n"
        ));
    }
    if !passport.shift_handoff_notes.trim().is_empty() {
        md.push_str("## Shift Handoff Notes\n\n");
        md.push_str(&passport.shift_handoff_notes);
        md.push_str("\n\n");
    }
    md.push_str("## Patient Panel\n\n");
    for pt in sorted {
        md.push_str(&format!(
            "### [{}] {} (MRN {} · DOB {})\n- **Focus:** {}\n- **Summary:** {}\n- **Records:** {} · **Meds:** {} · **Open Follow-Ups:** {}\n\n",
            pt.urgency.label(),
            pt.display_name,
            pt.mrn,
            pt.birth_date,
            pt.primary_focus,
            pt.summary,
            pt.records.len(),
            pt.medications.len(),
            pt.follow_ups.len(),
        ));
    }
    if !passport.care_tasks.is_empty() {
        md.push_str("## Scheduled Care Tasks\n\n");
        for t in &passport.care_tasks {
            let check = if matches!(t.status, CareTaskStatus::Completed) {
                "x"
            } else {
                " "
            };
            md.push_str(&format!(
                "- [{check}] **{}** ({}) — {} [{}]\n",
                t.title,
                t.due_at,
                t.patient_name,
                t.priority.label()
            ));
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        build_health_passport, default_allergies_for_patient, default_care_tasks_for_panel,
        default_patient_demo_state, synthetic_panel, PassportAudience,
    };

    #[test]
    fn panel_passport_roundtrip_and_tamper_detection() {
        let panel = synthetic_panel();
        let mut allergies = HashMap::new();
        for p in &panel {
            allergies.insert(p.id.clone(), default_allergies_for_patient(&p.id));
        }
        let tasks = default_care_tasks_for_panel(&panel);
        let passport = build_panel_passport_with_options(
            &panel,
            &allergies,
            &tasks,
            &HashMap::new(),
            "Dr. Patel (Demo)",
            "Curie Primary Care",
            "Watch Nadia's morning CGM trend at 09:30.",
            "2026-11-29T08:00:00Z",
            PassportExportOptions::default(),
        );
        assert!(passport.verify_integrity());
        let json = serde_json::to_string_pretty(&passport).unwrap();
        let parsed = parse_panel_passport_json(&json).unwrap();
        assert_eq!(parsed.patients.len(), panel.len());
        assert_eq!(parsed.care_tasks.len(), tasks.len());

        let tampered = json.replace("Curie Primary Care", "Tampered Clinic");
        assert!(parse_panel_passport_json(&tampered).is_err());
    }

    #[test]
    fn panel_passport_strips_part2_and_counseling_notes_by_default() {
        let mut panel = synthetic_panel();
        panel[0].records.push(ChartRecord {
            id: "sud-1".into(),
            kind: crate::RecordKind::ProgressNote,
            title: "SUD Program Intake".into(),
            recorded_at: "2026-11-20".into(),
            source_label: "Part 2 Program".into(),
            body: "Confidential SUD intake".into(),
            key_values: Vec::new(),
            confidentiality: ConfidentialityClass::Part2Sud,
        });
        panel[0].records.push(ChartRecord {
            id: "sud-counsel-1".into(),
            kind: crate::RecordKind::ProgressNote,
            title: "Separate SUD Counseling Note".into(),
            recorded_at: "2026-11-21".into(),
            source_label: "Counselor".into(),
            body: "Confidential § 2.31(b) counseling note".into(),
            key_values: Vec::new(),
            confidentiality: ConfidentialityClass::Part2SudCounselingNotes,
        });

        let default_pp = build_panel_passport_with_options(
            &panel,
            &HashMap::new(),
            &[],
            &HashMap::new(),
            "Dr. Patel",
            "Curie",
            "",
            "2026-11-29",
            PassportExportOptions::default(),
        );
        assert!(!default_pp.part2_sud_included);
        assert_eq!(default_pp.excluded_part2_record_count, 2);
        assert_eq!(default_pp.excluded_part2_counseling_note_count, 1);
        assert!(default_pp.part2_redisclosure_notice.is_none());
        assert!(!default_pp.patients[0]
            .records
            .iter()
            .any(|r| r.id == "sud-1" || r.id == "sud-counsel-1"));

        let general_only = build_panel_passport_with_options(
            &panel,
            &HashMap::new(),
            &[],
            &HashMap::new(),
            "Dr. Patel",
            "Curie",
            "",
            "2026-11-29",
            PassportExportOptions {
                include_part2_sud_records: true,
                include_part2_sud_counseling_notes: false,
            },
        );
        assert!(general_only.part2_sud_included);
        assert!(general_only.part2_redisclosure_notice.is_some());
        assert!(general_only.patients[0]
            .records
            .iter()
            .any(|r| r.id == "sud-1"));
        assert!(!general_only.patients[0]
            .records
            .iter()
            .any(|r| r.id == "sud-counsel-1"));
    }

    #[test]
    fn merge_patient_passport_updates_existing_or_adds_new_patient() {
        let mut panel = synthetic_panel();
        let mut allergies = HashMap::new();
        let mut incoming = panel[0].clone();
        incoming.records.push(ChartRecord {
            id: "ext-cardio-99".into(),
            kind: crate::RecordKind::ProgressNote,
            title: "Cardiology Consult".into(),
            recorded_at: "2026-11-25".into(),
            source_label: "External Cardiology".into(),
            body: "Normal echocardiogram".into(),
            key_values: Vec::new(),
            confidentiality: ConfidentialityClass::StandardHipaa,
        });
        let state = default_patient_demo_state(&incoming);
        let hp = build_health_passport(
            &incoming,
            &state,
            &[],
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-29",
        );
        let summary = merge_patient_passport_into_panel(&mut panel, &mut allergies, &hp);
        assert!(!summary.created_new);
        assert_eq!(summary.added_records, 1);

        let mut brand_new_hp = hp.clone();
        brand_new_hp.owner_name = "Evelyn Cho".into();
        brand_new_hp.identifier = "DM-9999".into();
        let summary_new =
            merge_patient_passport_into_panel(&mut panel, &mut allergies, &brand_new_hp);
        assert!(summary_new.created_new);
        assert!(panel.iter().any(|p| p.display_name == "Evelyn Cho"));
    }

    #[test]
    fn shift_signout_html_escapes_script_injection_and_sorts_urgency() {
        let panel = synthetic_panel();
        let pp = build_panel_passport_with_options(
            &panel,
            &HashMap::new(),
            &[],
            &HashMap::new(),
            "Dr. <script>alert(1)</script>",
            "Curie Clinic",
            "Check <img src=x onerror=alert(1)>",
            "2026-11-29",
            PassportExportOptions::default(),
        );
        let html = render_panel_passport_html(&pp);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("&lt;script&gt;"));
        let md = render_panel_passport_markdown(&pp);
        assert!(md.contains("Shift Sign-Out"));
    }

    #[test]
    fn merge_patient_passport_imports_diabetes_and_mental_health_summaries() {
        let mut panel = synthetic_panel();
        let mut allergies = HashMap::new();
        let incoming = panel[0].clone();
        let state = default_patient_demo_state(&incoming);
        let hp = build_health_passport(
            &incoming,
            &state,
            &[],
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-29",
        )
        .with_diabetes_summary(Some(crate::DiabetesPassportSummary {
            monitor_name: "Dexcom Clarity".into(),
            window_label: "Last 14 days".into(),
            reading_count: 1400,
            mean_mg_dl: "138 mg/dL".into(),
            gmi_percent: "6.6%".into(),
            tir_70_180_pct: "76%".into(),
            titr_70_140_pct: "54%".into(),
            cv_percent: "31%".into(),
            gri_score: "24".into(),
            hypo_episode_count: 1,
            active_wear_pct: "96%".into(),
            latest_hba1c: Some("6.7% (2026-10-12)".into()),
            metabolic_labs: vec!["eGFR 92".into()],
            diabetes_medications: vec!["Basal glargine 14u QHS".into()],
            diabetes_notes: vec!["Post-breakfast spike improved".into()],
        }))
        .with_mental_health_summary(Some(crate::MentalHealthPassportSummary {
            latest_phq9: Some("8/27 (Mild, -3 vs prior)".into()),
            latest_gad7: Some("7/21 (Mild, -2 vs prior)".into()),
            latest_asrm: Some("2/20 (Baseline)".into()),
            latest_isi: Some("11/28 (Subthreshold)".into()),
            checkin_summary: Some("14 check-ins logged".into()),
            cadence_status: Some("Biweekly PHQ-9 + GAD-7".into()),
            safety_plan_summary: Some("Safety plan saved on device".into()),
            completed_screenings: vec!["2026-11-29: PHQ-9 8/27".into()],
        }));

        let result = merge_patient_passport_into_panel(&mut panel, &mut allergies, &hp);
        assert!(!result.created_new);
        assert_eq!(result.added_records, 2);
        let merged = &panel[0];
        assert!(merged
            .records
            .iter()
            .any(|r| r.id.ends_with("-diabetes-summary") && r.body.contains("76%")));
        assert!(merged
            .records
            .iter()
            .any(|r| r.id.ends_with("-mental-health-summary") && r.body.contains("PHQ-9 8/27")));
    }
}
