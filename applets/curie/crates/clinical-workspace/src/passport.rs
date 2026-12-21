//! Portable, patient-owned shareable medical summary file ("Health Passport").
//!
//! Lets a patient persist a single verified file (`dabney.health_passport.v1`)
//! to their device, cloud drive, or encrypted vault and share it with any
//! doctor, specialist, ER, caregiver, or person of their choosing, without
//! needing a shared EHR account and without ever repeating their medical story.
//!
//! Exports four complementary formats from one typed source of truth:
//! 1. Canonical re-importable JSON (`dabney.health_passport.v1`) with SHA-256 integrity hash
//! 2. Standards-compliant HL7 FHIR R4 International Patient Summary (IPS) Bundle JSON
//! 3. Self-contained offline printable HTML Health Brief (print-to-PDF ready)
//! 4. Quick-paste Markdown summary (portal messages, email, Web Share)
//!
//! Hard privacy invariant: private device-only notes (`personal_notes`) are
//! never copied into an exported Health Passport.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ehr_portal::{
    html_escape, sha256_hex, AllergyEntry, LinkedPortalConnection, PortalVendor,
};
use crate::{
    ChartRecord, Medication, PatientChart, PatientDemoState, Problem,
    PART2_REDISCLOSURE_NOTICE_LONG,
};

/// Canonical version identifier embedded in every persisted Health Passport JSON file.
pub const HEALTH_PASSPORT_SCHEMA: &str = "dabney.health_passport.v1";

/// Explicit export options governing sensitive record inclusion in a Portable
/// Health Passport.
///
/// Hard statutory invariants:
/// - `include_part2_sud_records` defaults to `false` so 42 CFR Part 2 SUD
///   records NEVER leak into general Portable Health Passport exports without
///   explicit patient opt-in.
/// - `include_part2_sud_counseling_notes` defaults to `false` so separately
///   maintained SUD counseling notes (42 CFR § 2.31(b)) remain withheld EVEN
///   when `include_part2_sud_records` is `true`, unless separately opted in!
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassportExportOptions {
    #[serde(default)]
    pub include_part2_sud_records: bool,
    #[serde(default)]
    pub include_part2_sud_counseling_notes: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_false(v: &bool) -> bool {
    !*v
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_zero(v: &usize) -> bool {
    *v == 0
}

/// Recipient-tailored view mode for a persisted or shared Health Passport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassportAudience {
    /// First visit or transfer to a new Primary Care doctor (PCP).
    NewPrimaryCare,
    /// Structured clinical visit brief for a medical specialist (cardiologist, nephrologist, etc.).
    #[default]
    DoctorOrSpecialist,
    /// Focused diabetes & metabolic care brief (CGM ATTD metrics, HbA1c, insulin/medications, lows).
    Endocrinology,
    /// Medication history, behavioral context, and questions for a psychiatrist.
    Psychiatrist,
    /// Care goals, visit note, and key context for a therapist or counselor.
    Therapist,
    /// Concise high-contrast 1-page card for ER / urgent care / paramedics.
    EmergencyCard,
    /// Plain-language overview for a family member, caregiver, or anyone else.
    CaregiverOrAnyone,
    /// Complete portable backup including all chart records (still excludes private notes).
    FullPortableBackup,
}

impl PassportAudience {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NewPrimaryCare => "New Primary Care Doctor Brief",
            Self::DoctorOrSpecialist => "Medical Specialist Visit Brief",
            Self::Endocrinology => "Endocrinology / Diabetes Care Brief",
            Self::Psychiatrist => "Psychiatrist / Medication Review Brief",
            Self::Therapist => "Therapist / Counselor Summary",
            Self::EmergencyCard => "Emergency / Urgent Care Card",
            Self::CaregiverOrAnyone => "Caregiver / Family Summary",
            Self::FullPortableBackup => "Full Portable Record Backup",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::NewPrimaryCare => "New Primary Care",
            Self::DoctorOrSpecialist => "Medical Specialist",
            Self::Endocrinology => "Endocrinology / Diabetes",
            Self::Psychiatrist => "Psychiatrist",
            Self::Therapist => "Therapist",
            Self::EmergencyCard => "Emergency Card",
            Self::CaregiverOrAnyone => "Family / Caregiver",
            Self::FullPortableBackup => "Full Backup",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::NewPrimaryCare => {
                "Complete first-visit handoff: active meds, allergies, conditions, key labs, Diabetes Panel summary, and things you don't want to repeat."
            }
            Self::DoctorOrSpecialist => {
                "Focused specialist brief: selected records, medications, allergies, conditions, visit note, and questions."
            }
            Self::Endocrinology => {
                "Diabetes & CGM brief: ATTD time-in-range, GMI, CV%, HbA1c labs, insulin/medications, and hypoglycemia history (omits mental health & Part 2 by default)."
            }
            Self::Psychiatrist => {
                "Medication history, sleep/mood context, labs, and questions (keeps 42 CFR Part 2 SUD records hidden unless you opt in)."
            }
            Self::Therapist => {
                "Plain-language care goals, key context, and selected notes (keeps separate counseling & SUD records hidden by default)."
            }
            Self::EmergencyCard => {
                "High-priority medications, allergies, active conditions, and latest key readings for urgent care."
            }
            Self::CaregiverOrAnyone => {
                "Plain-language health summary so a caregiver, friend, or new provider understands your care quickly."
            }
            Self::FullPortableBackup => {
                "All connected portal and chart records packaged into one portable file you can re-open on any device."
            }
        }
    }

    /// Returns `true` for behavioral-health recipient presets where reminding
    /// the patient about optional 42 CFR Part 2 controls is helpful (never auto-enabling).
    pub const fn suggests_part2_review(self) -> bool {
        matches!(self, Self::Psychiatrist | Self::Therapist)
    }

    /// Returns `true` for visit presets where including the Diabetes & CGM Panel
    /// summary makes clinical sense by default. Mental health presets (`Psychiatrist`,
    /// `Therapist`) omit diabetes/CGM by default so the two domains are never
    /// automatically conflated without explicit patient selection.
    pub const fn includes_diabetes_by_default(self) -> bool {
        matches!(
            self,
            Self::Endocrinology
                | Self::NewPrimaryCare
                | Self::DoctorOrSpecialist
                | Self::EmergencyCard
                | Self::FullPortableBackup
        )
    }

    /// Returns `true` for behavioral-health visit presets where including the
    /// patient's Mental Health Self-Diagnostics summary makes clinical sense by
    /// default. Endocrinology, Medical Specialist, and Primary Care keep it
    /// opt-in so mental health and physical/metabolic domains stay cleanly
    /// separated unless the patient chooses to share both.
    pub const fn includes_mental_health_by_default(self) -> bool {
        matches!(self, Self::Psychiatrist | Self::Therapist)
    }

    /// Parse a URL query slug (e.g. `?preset=endocrinology`) into a [`PassportAudience`].
    #[must_use]
    pub fn from_query_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "primary-care" | "primary" | "pcp" => Some(Self::NewPrimaryCare),
            "specialist" | "doctor" => Some(Self::DoctorOrSpecialist),
            "endocrinology" | "diabetes" | "endo" => Some(Self::Endocrinology),
            "psychiatrist" | "psych" => Some(Self::Psychiatrist),
            "therapist" | "counselor" => Some(Self::Therapist),
            "emergency" | "er" => Some(Self::EmergencyCard),
            "caregiver" | "family" => Some(Self::CaregiverOrAnyone),
            "backup" | "full" => Some(Self::FullPortableBackup),
            _ => None,
        }
    }

    pub const fn all() -> &'static [Self] {
        &[
            Self::NewPrimaryCare,
            Self::DoctorOrSpecialist,
            Self::Endocrinology,
            Self::Psychiatrist,
            Self::Therapist,
            Self::EmergencyCard,
            Self::CaregiverOrAnyone,
            Self::FullPortableBackup,
        ]
    }
}

/// Structured, independently toggleable Diabetes & CGM Panel summary exported
/// inside a Portable Health Passport (`dabney.health_passport.v1`).
///
/// Kept completely separate from mental health self-diagnostics and 42 CFR Part 2
/// records so patients choose exactly what each clinician receives.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiabetesPassportSummary {
    pub monitor_name: String,
    pub window_label: String,
    pub reading_count: usize,
    pub mean_mg_dl: String,
    pub gmi_percent: String,
    pub tir_70_180_pct: String,
    pub titr_70_140_pct: String,
    pub cv_percent: String,
    pub gri_score: String,
    pub hypo_episode_count: usize,
    pub active_wear_pct: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_hba1c: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metabolic_labs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diabetes_medications: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diabetes_notes: Vec<String>,
}

/// Structured, independently toggleable Mental Health Self-Diagnostics summary
/// exported inside a Portable Health Passport (`dabney.health_passport.v1`).
///
/// Contains only non-diagnostic self-screening totals, longitudinal trend deltas,
/// and optional opted-in safety-plan highlights. Private therapy/journal notes
/// (`§ 2.31(b)`) and 42 CFR Part 2 SUD records are NEVER placed here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MentalHealthPassportSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_phq9: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_gad7: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_asrm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_isi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkin_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_plan_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed_screenings: Vec<String>,
}

/// Compact provenance summary of one linked doctor portal included in a passport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassportPortalSummary {
    pub organization_id: String,
    pub organization_name: String,
    pub vendor: PortalVendor,
    pub last_synced_at: String,
    pub imported_record_count: usize,
}

/// Persisted, shareable, integrity-checked patient health file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthPassport {
    pub schema_version: String,
    pub passport_id: String,
    pub generated_at: String,
    pub audience: PassportAudience,
    pub is_synthetic_demo: bool,
    pub owner_name: String,
    pub birth_date: String,
    pub identifier: String,
    pub primary_focus: String,
    pub summary_headline: String,
    pub allergies: Vec<AllergyEntry>,
    pub problems: Vec<Problem>,
    pub medications: Vec<Medication>,
    pub linked_portals: Vec<PassportPortalSummary>,
    pub records: Vec<ChartRecord>,
    pub visit_note: String,
    pub visit_questions: Vec<String>,
    /// Plain-language points the patient is tired of repeating at every new visit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub things_to_know: Vec<String>,
    pub emergency_note: String,
    pub excluded_record_count: usize,
    pub excluded_private_note_count: usize,
    /// Whether any 42 CFR Part 2 SUD records were explicitly included in this export.
    #[serde(default, skip_serializing_if = "is_false")]
    pub part2_sud_included: bool,
    /// Count of 42 CFR Part 2 SUD records withheld because explicit opt-in was not enabled.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excluded_part2_record_count: usize,
    /// Count of 42 CFR § 2.31(b) SUD counseling notes withheld because separate
    /// written opt-in (`include_part2_sud_counseling_notes`) was not enabled.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excluded_part2_counseling_note_count: usize,
    /// Verbatim 42 CFR § 2.32(a) Prohibition on Redisclosure notice embedded whenever
    /// `part2_sud_included` is `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part2_redisclosure_notice: Option<String>,
    /// Scheduled care tasks & follow-up reminders persisted alongside the passport.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub care_tasks: Vec<crate::tasks::CareTask>,
    /// Optional Diabetes & CGM Panel summary included only when selected by the patient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diabetes_summary: Option<DiabetesPassportSummary>,
    /// Optional Mental Health Self-Diagnostics summary included only when selected by the patient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mental_health_summary: Option<MentalHealthPassportSummary>,
    pub integrity_sha256: String,
}

impl HealthPassport {
    /// Attaches or clears the optional Diabetes & CGM Panel summary and recomputes
    /// the canonical SHA-256 tamper-verification digest.
    #[must_use]
    pub fn with_diabetes_summary(mut self, summary: Option<DiabetesPassportSummary>) -> Self {
        self.diabetes_summary = summary;
        self.integrity_sha256 = compute_passport_digest(&self);
        self
    }

    /// Attaches or clears the optional Mental Health Self-Diagnostics summary and
    /// recomputes the canonical SHA-256 tamper-verification digest.
    #[must_use]
    pub fn with_mental_health_summary(
        mut self,
        summary: Option<MentalHealthPassportSummary>,
    ) -> Self {
        self.mental_health_summary = summary;
        self.integrity_sha256 = compute_passport_digest(&self);
        self
    }

    /// Recomputes the canonical SHA-256 digest over all clinical & provenance
    /// fields (excluding `integrity_sha256` itself) and returns whether it
    /// matches the stored digest.
    #[must_use]
    pub fn verify_integrity(&self) -> bool {
        let expected = compute_passport_digest(self);
        self.integrity_sha256 == expected
    }

    /// Safe filename slug derived from the owner's display label.
    #[must_use]
    pub fn file_slug(&self) -> String {
        let mut slug = String::new();
        let mut prev_dash = false;
        for ch in self.owner_name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash && !slug.is_empty() {
                slug.push('-');
                prev_dash = true;
            }
        }
        let clean = slug.trim_end_matches('-');
        if clean.is_empty() {
            "patient".into()
        } else {
            clean.chars().take(32).collect()
        }
    }
}

fn compute_passport_digest(passport: &HealthPassport) -> String {
    let mut normalized = passport.clone();
    normalized.integrity_sha256.clear();
    let canonical = serde_json::to_string(&normalized).unwrap_or_default();
    sha256_hex(canonical.as_bytes())
}

/// Builds a verified [`HealthPassport`] strictly from the patient's chart,
/// explicit record selections, allergies, and linked portal provenance using
/// default export options (`include_part2_sud_records = false`).
///
/// Guarantees:
/// - `state.personal_notes` are NEVER included in the output passport.
/// - 42 CFR Part 2 SUD records, medications, problems, and allergies are NEVER
///   included unless explicitly opted in via [`build_health_passport_with_options`].
/// - For non-backup presets, only records explicitly selected in
///   `state.selected_record_ids` appear in `records`.
#[must_use]
pub fn build_health_passport(
    patient: &PatientChart,
    state: &PatientDemoState,
    allergies: &[AllergyEntry],
    linked_portals: &[LinkedPortalConnection],
    audience: PassportAudience,
    emergency_note: &str,
    generated_at: &str,
) -> HealthPassport {
    build_health_passport_with_options(
        patient,
        state,
        allergies,
        linked_portals,
        audience,
        emergency_note,
        generated_at,
        PassportExportOptions::default(),
    )
}

/// Builds a verified [`HealthPassport`] honoring explicit [`PassportExportOptions`].
///
/// When `options.include_part2_sud_records` is `false` (default), every record,
/// medication, problem, and allergy tagged [`crate::ConfidentialityClass::Part2Sud`]
/// is excluded, even in [`PassportAudience::FullPortableBackup`].
/// When `options.include_part2_sud_records` is `true` and any Part 2 item is
/// included, the verbatim 42 CFR § 2.32 Prohibition on Redisclosure notice is
/// embedded in the passport and covered by its SHA-256 integrity hash.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_health_passport_with_options(
    patient: &PatientChart,
    state: &PatientDemoState,
    allergies: &[AllergyEntry],
    linked_portals: &[LinkedPortalConnection],
    audience: PassportAudience,
    emergency_note: &str,
    generated_at: &str,
    options: PassportExportOptions,
) -> HealthPassport {
    let allow_part2 = options.include_part2_sud_records;
    // Hard statutory invariant (42 CFR § 2.31(b)): separate counseling notes can
    // NEVER be exported unless BOTH general Part 2 opt-in AND separate § 2.31(b)
    // opt-in are explicitly enabled.
    let allow_counseling_notes = allow_part2 && options.include_part2_sud_counseling_notes;

    let item_permitted = |conf: crate::ConfidentialityClass| -> bool {
        match conf {
            crate::ConfidentialityClass::StandardHipaa => true,
            crate::ConfidentialityClass::Part2Sud => allow_part2,
            crate::ConfidentialityClass::Part2SudCounselingNotes => allow_counseling_notes,
        }
    };

    let excluded_part2_counseling_note_count = if allow_counseling_notes {
        0
    } else {
        patient
            .records
            .iter()
            .filter(|rec| rec.confidentiality.is_part2_counseling_notes())
            .count()
    };

    let excluded_part2_record_count = patient
        .records
        .iter()
        .filter(|rec| rec.confidentiality.is_part2_sud() && !item_permitted(rec.confidentiality))
        .count();

    let records: Vec<ChartRecord> = match audience {
        PassportAudience::FullPortableBackup => patient
            .records
            .iter()
            .filter(|rec| item_permitted(rec.confidentiality))
            .cloned()
            .collect(),
        PassportAudience::EmergencyCard => {
            // Prioritize explicitly selected records, capped to concise urgent set (up to 4).
            patient
                .records
                .iter()
                .filter(|rec| item_permitted(rec.confidentiality))
                .filter(|rec| state.selected_record_ids.iter().any(|id| id == &rec.id))
                .take(4)
                .cloned()
                .collect()
        }
        PassportAudience::NewPrimaryCare
        | PassportAudience::DoctorOrSpecialist
        | PassportAudience::Endocrinology
        | PassportAudience::Psychiatrist
        | PassportAudience::Therapist
        | PassportAudience::CaregiverOrAnyone => patient
            .records
            .iter()
            .filter(|rec| item_permitted(rec.confidentiality))
            .filter(|rec| state.selected_record_ids.iter().any(|id| id == &rec.id))
            .cloned()
            .collect(),
    };

    let filtered_allergies: Vec<AllergyEntry> = allergies
        .iter()
        .filter(|a| item_permitted(a.confidentiality))
        .cloned()
        .collect();
    let filtered_problems: Vec<Problem> = patient
        .problems
        .iter()
        .filter(|p| item_permitted(p.confidentiality))
        .cloned()
        .collect();
    let filtered_medications: Vec<Medication> = patient
        .medications
        .iter()
        .filter(|m| item_permitted(m.confidentiality))
        .cloned()
        .collect();

    let part2_sud_included = records.iter().any(|r| r.confidentiality.is_part2_sud())
        || filtered_allergies
            .iter()
            .any(|a| a.confidentiality.is_part2_sud())
        || filtered_problems
            .iter()
            .any(|p| p.confidentiality.is_part2_sud())
        || filtered_medications
            .iter()
            .any(|m| m.confidentiality.is_part2_sud());

    let part2_redisclosure_notice =
        part2_sud_included.then(|| PART2_REDISCLOSURE_NOTICE_LONG.to_string());

    let excluded_record_count = patient.records.len().saturating_sub(records.len());
    let portal_summaries: Vec<PassportPortalSummary> = linked_portals
        .iter()
        .filter_map(|conn| match &conn.status {
            crate::ehr_portal::PortalConnectionStatus::Connected {
                last_synced_at,
                imported_record_count,
                ..
            } => {
                if !allow_part2 && conn.vendor.is_part2_sensitive() {
                    return None;
                }
                Some(PassportPortalSummary {
                    organization_id: conn.organization_id.clone(),
                    organization_name: conn.organization_name.clone(),
                    vendor: conn.vendor,
                    last_synced_at: last_synced_at.clone(),
                    imported_record_count: *imported_record_count,
                })
            }
            _ => None,
        })
        .collect();

    let mut passport = HealthPassport {
        schema_version: HEALTH_PASSPORT_SCHEMA.to_string(),
        passport_id: format!("hp-{}-{}", patient.id, audience_slug(audience)),
        generated_at: generated_at.to_string(),
        audience,
        is_synthetic_demo: true,
        owner_name: patient.display_name.clone(),
        birth_date: patient.birth_date.clone(),
        identifier: patient.mrn.clone(),
        primary_focus: patient.primary_focus.clone(),
        summary_headline: patient.summary.clone(),
        allergies: filtered_allergies,
        problems: filtered_problems,
        medications: filtered_medications,
        linked_portals: portal_summaries,
        records,
        visit_note: state.visit_note.trim().to_string(),
        visit_questions: state
            .visit_questions
            .iter()
            .map(|q| q.trim().to_string())
            .filter(|q| !q.is_empty())
            .collect(),
        things_to_know: state
            .things_to_know
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        emergency_note: emergency_note.trim().to_string(),
        excluded_record_count,
        excluded_private_note_count: state.personal_notes.len(),
        part2_sud_included,
        excluded_part2_record_count,
        excluded_part2_counseling_note_count,
        part2_redisclosure_notice,
        care_tasks: Vec::new(),
        diabetes_summary: None,
        mental_health_summary: None,
        integrity_sha256: String::new(),
    };
    passport.integrity_sha256 = compute_passport_digest(&passport);
    passport
}

const fn audience_slug(audience: PassportAudience) -> &'static str {
    match audience {
        PassportAudience::NewPrimaryCare => "primary-care",
        PassportAudience::DoctorOrSpecialist => "specialist",
        PassportAudience::Endocrinology => "endocrinology",
        PassportAudience::Psychiatrist => "psychiatrist",
        PassportAudience::Therapist => "therapist",
        PassportAudience::EmergencyCard => "emergency",
        PassportAudience::CaregiverOrAnyone => "caregiver",
        PassportAudience::FullPortableBackup => "backup",
    }
}

/// Converts a pasted email, portal message, discharge summary, or paper note
/// into a structured local [`ChartRecord`] so a patient can gather scattered
/// information into one place without waiting on EHR integrations.
pub fn parse_pasted_email_or_summary(
    source_label: &str,
    raw_text: &str,
    recorded_at: &str,
) -> Result<ChartRecord, String> {
    let cleaned = raw_text.trim();
    if cleaned.is_empty() {
        return Err("Paste an email, visit summary, lab note, or paper record text first.".into());
    }
    let mut title = String::new();
    let mut key_values: Vec<(String, String)> = Vec::new();
    let mut body_lines: Vec<String> = Vec::new();

    for line in cleaned.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("subject") && title.is_empty() && !val.is_empty() {
                title = val.chars().take(96).collect();
                continue;
            }
            if !key.is_empty()
                && !val.is_empty()
                && key.len() <= 24
                && val.len() <= 72
                && key_values.len() < 4
                && matches!(
                    key.to_ascii_lowercase().as_str(),
                    "from"
                        | "clinic"
                        | "doctor"
                        | "provider"
                        | "date"
                        | "bp"
                        | "a1c"
                        | "hba1c"
                        | "weight"
                        | "medication"
                        | "dose"
                        | "allergy"
                )
            {
                key_values.push((key.to_string(), val.to_string()));
            }
        }
        if title.is_empty() {
            title = trimmed.chars().take(96).collect();
        }
        body_lines.push(trimmed.to_string());
    }

    if title.is_empty() {
        title = "Patient-added visit note or email".into();
    }
    let body = body_lines.join(" ");
    let digest = sha256_hex(cleaned.as_bytes());
    let short_id: String = digest.chars().take(8).collect();
    let src = if source_label.trim().is_empty() {
        "Pasted Email / Note (Patient-Added)"
    } else {
        source_label.trim()
    };

    Ok(ChartRecord {
        id: format!("pt-note-{short_id}"),
        kind: crate::RecordKind::PatientMessage,
        title,
        recorded_at: if recorded_at.trim().is_empty() {
            "2026-11-26".into()
        } else {
            recorded_at.trim().to_string()
        },
        source_label: src.to_string(),
        body,
        key_values,
        confidentiality: crate::ConfidentialityClass::StandardHipaa,
    })
}

/// Builds a local-only reference [`ChartRecord`] for a scanned paper document,
/// PDF lab report, or clinic handout photo selected on the patient's device
/// (never uploaded off-device).
#[must_use]
pub fn build_paper_attachment_record(
    filename: &str,
    file_kind: &str,
    size_bytes: u64,
    summary_note: &str,
    recorded_at: &str,
) -> ChartRecord {
    let clean_name = filename.trim();
    let display_name = if clean_name.is_empty() {
        "Paper record scan".to_string()
    } else {
        clean_name.to_string()
    };
    let clean_kind = if file_kind.trim().is_empty() {
        "Document / Photo"
    } else {
        file_kind.trim()
    };
    let size_label = if size_bytes >= 1_048_576 {
        format!("{:.1} MB", size_bytes as f64 / 1_048_576.0)
    } else if size_bytes >= 1024 {
        format!("{} KB", size_bytes / 1024)
    } else {
        format!("{size_bytes} B")
    };
    let digest = sha256_hex(format!("{display_name}|{size_bytes}|{summary_note}").as_bytes());
    let short_id: String = digest.chars().take(8).collect();
    let body = if summary_note.trim().is_empty() {
        format!(
            "Local paper/PDF record reference ({display_name}, {size_label}) kept on your device for visit prep. \
             Bring the file or printout to your appointment."
        )
    } else {
        summary_note.trim().to_string()
    };

    ChartRecord {
        id: format!("pt-doc-{short_id}"),
        kind: crate::RecordKind::ProgressNote,
        title: format!("Paper / PDF Record: {display_name}"),
        recorded_at: if recorded_at.trim().is_empty() {
            "2026-11-26".into()
        } else {
            recorded_at.trim().to_string()
        },
        source_label: "Paper / PDF / Photo (Local Only)".into(),
        body,
        key_values: vec![
            ("File".into(), display_name),
            ("Type".into(), clean_kind.to_string()),
            ("Size".into(), size_label),
        ],
        confidentiality: crate::ConfidentialityClass::StandardHipaa,
    }
}

/// Parses and integrity-checks a persisted `dabney.health_passport.v1` JSON file.
pub fn parse_health_passport_json(raw: &str) -> Result<HealthPassport, String> {
    let passport: HealthPassport = serde_json::from_str(raw)
        .map_err(|err| format!("Could not parse Dabney Health Passport JSON: {err}"))?;
    if passport.schema_version != HEALTH_PASSPORT_SCHEMA {
        return Err(format!(
            "Unsupported Health Passport schema `{}` (expected `{HEALTH_PASSPORT_SCHEMA}`).",
            passport.schema_version
        ));
    }
    if !passport.verify_integrity() {
        return Err(
            "Health Passport SHA-256 integrity check failed: file was modified or truncated."
                .into(),
        );
    }
    Ok(passport)
}

/// Exports a [`HealthPassport`] as a standards-compliant HL7 FHIR R4
/// International Patient Summary (IPS) document `Bundle` (`LOINC 60591-5`).
#[must_use]
pub fn render_passport_fhir_ips_bundle(passport: &HealthPassport) -> Value {
    let patient_ref = format!("Patient/{}", passport.passport_id);
    let mut entries = Vec::new();
    let mut section_entries = Vec::new();

    entries.push(json!({
        "fullUrl": format!("urn:uuid:{}", passport.passport_id),
        "resource": {
            "resourceType": "Patient",
            "id": passport.passport_id,
            "name": [{ "text": passport.owner_name }],
            "birthDate": passport.birth_date,
            "identifier": [{ "value": passport.identifier }]
        }
    }));

    let part2_security_meta = |conf: crate::ConfidentialityClass| -> Option<Value> {
        if !conf.is_part2_sud() {
            return None;
        }
        let mut codings = vec![json!({
            "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
            "code": "ETHUD",
            "display": "substance use disorder information sensitivity (42 CFR Part 2)"
        })];
        if conf.is_part2_counseling_notes() {
            codings.push(json!({
                "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
                "code": "42CFR2.31b",
                "display": "SUD counseling notes (separate written consent required)"
            }));
        }
        Some(json!({ "security": codings }))
    };

    for (idx, alg) in passport.allergies.iter().enumerate() {
        let id = format!("allergy-{idx}");
        section_entries.push(json!({ "reference": format!("AllergyIntolerance/{id}") }));
        let mut res = json!({
            "resourceType": "AllergyIntolerance",
            "id": id,
            "patient": { "reference": patient_ref },
            "criticality": alg.criticality.to_ascii_lowercase(),
            "recordedDate": alg.recorded_at,
            "code": { "text": alg.substance },
            "reaction": [{ "manifestation": [{ "text": alg.reaction }] }]
        });
        if let Some(meta) = part2_security_meta(alg.confidentiality) {
            res["meta"] = meta;
        }
        entries.push(json!({ "resource": res }));
    }

    for (idx, prob) in passport.problems.iter().enumerate() {
        let id = format!("condition-{idx}");
        section_entries.push(json!({ "reference": format!("Condition/{id}") }));
        let mut res = json!({
            "resourceType": "Condition",
            "id": id,
            "subject": { "reference": patient_ref },
            "clinicalStatus": { "text": prob.status },
            "code": {
                "coding": [{ "code": prob.code, "display": prob.label }],
                "text": prob.label
            }
        });
        if let Some(meta) = part2_security_meta(prob.confidentiality) {
            res["meta"] = meta;
        }
        entries.push(json!({ "resource": res }));
    }

    for (idx, med) in passport.medications.iter().enumerate() {
        let id = format!("med-{idx}");
        section_entries.push(json!({ "reference": format!("MedicationStatement/{id}") }));
        let mut res = json!({
            "resourceType": "MedicationStatement",
            "id": id,
            "status": "active",
            "subject": { "reference": patient_ref },
            "medicationCodeableConcept": { "text": med.name },
            "dosage": [{ "text": format!("{} ({})", med.dose, med.schedule) }],
            "reasonCode": [{ "text": med.indication }]
        });
        if let Some(meta) = part2_security_meta(med.confidentiality) {
            res["meta"] = meta;
        }
        entries.push(json!({ "resource": res }));
    }

    for rec in &passport.records {
        let id = rec.id.clone();
        section_entries.push(json!({ "reference": format!("Observation/{id}") }));
        let value_text = if rec.key_values.is_empty() {
            rec.body.clone()
        } else {
            let kv = rec
                .key_values
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{kv}: {}", rec.body)
        };
        let mut obs = json!({
            "resourceType": "Observation",
            "id": id,
            "status": "final",
            "subject": { "reference": patient_ref },
            "code": { "text": rec.title },
            "effectiveDateTime": rec.recorded_at,
            "valueString": value_text
        });
        if let Some(meta) = part2_security_meta(rec.confidentiality) {
            obs["meta"] = meta;
        }
        entries.push(json!({ "resource": obs }));
    }

    if let Some(ds) = &passport.diabetes_summary {
        let id = "obs-diabetes-panel-summary".to_string();
        section_entries.push(json!({ "reference": format!("Observation/{id}") }));
        let mut parts = vec![
            format!("Monitor: {}", ds.monitor_name),
            format!(
                "Window: {} ({} readings)",
                ds.window_label, ds.reading_count
            ),
            format!("Mean: {}", ds.mean_mg_dl),
            format!("GMI: {}", ds.gmi_percent),
            format!("TIR 70-180: {}", ds.tir_70_180_pct),
            format!("TITR 70-140: {}", ds.titr_70_140_pct),
            format!("CV%: {}", ds.cv_percent),
            format!("GRI: {}", ds.gri_score),
            format!("Hypo episodes: {}", ds.hypo_episode_count),
        ];
        if let Some(a1c) = &ds.latest_hba1c {
            parts.push(format!("Lab HbA1c: {a1c}"));
        }
        entries.push(json!({
            "resource": {
                "resourceType": "Observation",
                "id": id,
                "status": "final",
                "subject": { "reference": patient_ref },
                "code": { "text": "Diabetes & CGM Panel Summary" },
                "effectiveDateTime": passport.generated_at,
                "valueString": parts.join(" | ")
            }
        }));
    }

    if let Some(mh) = &passport.mental_health_summary {
        let id = "obs-mental-health-self-diagnostics".to_string();
        section_entries.push(json!({ "reference": format!("Observation/{id}") }));
        let mut parts = Vec::new();
        if let Some(v) = &mh.latest_phq9 {
            parts.push(format!("PHQ-9: {v}"));
        }
        if let Some(v) = &mh.latest_gad7 {
            parts.push(format!("GAD-7: {v}"));
        }
        if let Some(v) = &mh.latest_asrm {
            parts.push(format!("ASRM: {v}"));
        }
        if let Some(v) = &mh.latest_isi {
            parts.push(format!("ISI: {v}"));
        }
        if let Some(v) = &mh.checkin_summary {
            parts.push(format!("Check-ins: {v}"));
        }
        if let Some(v) = &mh.cadence_status {
            parts.push(format!("Cadence: {v}"));
        }
        entries.push(json!({
            "resource": {
                "resourceType": "Observation",
                "id": id,
                "status": "final",
                "subject": { "reference": patient_ref },
                "code": { "text": "Mental Health Self-Diagnostics Summary (Non-Diagnostic)" },
                "effectiveDateTime": passport.generated_at,
                "valueString": parts.join(" | ")
            }
        }));
    }

    // Prepend the IPS Composition document header (LOINC 60591-5).
    let mut comp_resource = json!({
        "resourceType": "Composition",
        "id": format!("comp-{}", passport.passport_id),
        "status": "final",
        "type": {
            "coding": [{
                "system": "http://loinc.org",
                "code": "60591-5",
                "display": "Patient summary Document"
            }],
            "text": format!("Dabney.moe Portable Health Passport ({})", passport.audience.label())
        },
        "subject": { "reference": patient_ref },
        "date": passport.generated_at,
        "title": format!("Portable Health Passport - {}", passport.owner_name),
        "section": [{
            "title": "Patient-Selected Clinical Summary",
            "entry": section_entries
        }]
    });
    if passport.part2_sud_included {
        let notice = passport
            .part2_redisclosure_notice
            .as_deref()
            .unwrap_or(PART2_REDISCLOSURE_NOTICE_LONG);
        comp_resource["confidentiality"] = json!("R");
        comp_resource["meta"] = json!({
            "security": [
                {
                    "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
                    "code": "ETHUD",
                    "display": "substance use disorder information sensitivity"
                },
                {
                    "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
                    "code": "42CFRPart2",
                    "display": notice
                }
            ]
        });
    }
    let composition = json!({ "resource": comp_resource });
    entries.insert(0, composition);

    let mut bundle_meta = json!({
        "profile": ["http://hl7.org/fhir/uv/ips/StructureDefinition/Bundle-uv-ips"]
    });
    if passport.part2_sud_included {
        let notice = passport
            .part2_redisclosure_notice
            .as_deref()
            .unwrap_or(PART2_REDISCLOSURE_NOTICE_LONG);
        bundle_meta["security"] = json!([
            {
                "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
                "code": "ETHUD",
                "display": "substance use disorder information sensitivity"
            },
            {
                "system": "http://terminology.hl7.org/CodeSystem/v3-ActCode",
                "code": "42CFRPart2",
                "display": notice
            }
        ]);
    }

    json!({
        "resourceType": "Bundle",
        "id": passport.passport_id,
        "type": "document",
        "timestamp": passport.generated_at,
        "meta": bundle_meta,
        "entry": entries
    })
}

/// Renders a crisp plain-text / Markdown health summary suitable for copying
/// into a portal message, email, text, or Web Share sheet.
#[must_use]
pub fn render_passport_markdown(passport: &HealthPassport) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(&format!(
        "# Dabney.moe Portable Health Passport - {}\n",
        passport.owner_name
    ));
    out.push_str(&format!(
        "- **Format:** {} (`{}`)\n",
        passport.audience.label(),
        passport.schema_version
    ));
    out.push_str(&format!(
        "- **DOB:** {} | **ID:** {} | **Generated:** {}\n",
        passport.birth_date, passport.identifier, passport.generated_at
    ));
    if passport.is_synthetic_demo {
        out.push_str("- **Notice:** SYNTHETIC DEMO FILE (Zero PHI).\n");
    }
    if passport.part2_sud_included {
        let notice = passport
            .part2_redisclosure_notice
            .as_deref()
            .unwrap_or(PART2_REDISCLOSURE_NOTICE_LONG);
        out.push_str(&format!(
            "\n## 42 CFR Part 2 Prohibition on Redisclosure Notice\n> {notice}\n"
        ));
    }
    out.push_str(&format!("\n## Summary\n{}\n", passport.summary_headline));

    if !passport.things_to_know.is_empty() {
        out.push_str("\n## Things to Know Up Front (Don't Make Me Repeat)\n");
        for item in &passport.things_to_know {
            out.push_str(&format!("- {item}\n"));
        }
    }

    if !passport.emergency_note.is_empty() {
        out.push_str(&format!(
            "\n## Emergency / Key Instructions\n{}\n",
            passport.emergency_note
        ));
    }

    out.push_str("\n## Allergies & Intolerances\n");
    if passport.allergies.is_empty() {
        out.push_str("- None documented in this file.\n");
    } else {
        for a in &passport.allergies {
            out.push_str(&format!(
                "- **{}** ({}): {} - *{} ({})*\n",
                a.substance, a.criticality, a.reaction, a.source_label, a.recorded_at
            ));
        }
    }

    out.push_str("\n## Active Medications\n");
    if passport.medications.is_empty() {
        out.push_str("- None listed.\n");
    } else {
        for m in &passport.medications {
            out.push_str(&format!(
                "- **{} {}**: {} ({})\n",
                m.name, m.dose, m.schedule, m.indication
            ));
        }
    }

    out.push_str("\n## Active Conditions & Focus Areas\n");
    for p in &passport.problems {
        out.push_str(&format!("- [{}] {} ({})\n", p.code, p.label, p.status));
    }

    if let Some(ds) = &passport.diabetes_summary {
        out.push_str("\n## Diabetes & CGM Panel Summary\n");
        out.push_str(&format!(
            "- **Monitor & Window:** {} · {} ({} readings, wear {})\n",
            ds.monitor_name, ds.window_label, ds.reading_count, ds.active_wear_pct
        ));
        out.push_str(&format!(
            "- **Glycemic Metrics:** Mean {} · GMI {} · TIR 70–180 {} · Tight 70–140 {} · CV {} · GRI {} · Hypo episodes: {}\n",
            ds.mean_mg_dl,
            ds.gmi_percent,
            ds.tir_70_180_pct,
            ds.titr_70_140_pct,
            ds.cv_percent,
            ds.gri_score,
            ds.hypo_episode_count
        ));
        if let Some(a1c) = &ds.latest_hba1c {
            out.push_str(&format!("- **Latest Lab HbA1c:** {a1c}\n"));
        }
        for lab in &ds.metabolic_labs {
            out.push_str(&format!("- **Metabolic Lab:** {lab}\n"));
        }
        for med in &ds.diabetes_medications {
            out.push_str(&format!("- **Diabetes Regimen:** {med}\n"));
        }
        for note in &ds.diabetes_notes {
            out.push_str(&format!("- **Care Note:** {note}\n"));
        }
    }

    if let Some(mh) = &passport.mental_health_summary {
        out.push_str("\n## Mental Health Self-Diagnostics Summary (Patient Self-Screening)\n");
        if let Some(v) = &mh.latest_phq9 {
            out.push_str(&format!("- **PHQ-9:** {v}\n"));
        }
        if let Some(v) = &mh.latest_gad7 {
            out.push_str(&format!("- **GAD-7:** {v}\n"));
        }
        if let Some(v) = &mh.latest_asrm {
            out.push_str(&format!("- **ASRM:** {v}\n"));
        }
        if let Some(v) = &mh.latest_isi {
            out.push_str(&format!("- **ISI (Insomnia):** {v}\n"));
        }
        if let Some(v) = &mh.checkin_summary {
            out.push_str(&format!("- **Check-Ins:** {v}\n"));
        }
        if let Some(v) = &mh.cadence_status {
            out.push_str(&format!("- **Activation / Cadence:** {v}\n"));
        }
        if let Some(v) = &mh.safety_plan_summary {
            out.push_str(&format!("- **Safety Plan Summary (Opt-In):** {v}\n"));
        }
        for s in &mh.completed_screenings {
            out.push_str(&format!("- **Screening Log:** {s}\n"));
        }
    }

    if !passport.visit_note.is_empty() || !passport.visit_questions.is_empty() {
        out.push_str("\n## Patient Note & Visit Questions\n");
        if !passport.visit_note.is_empty() {
            out.push_str(&format!("{}\n\n", passport.visit_note));
        }
        for (i, q) in passport.visit_questions.iter().enumerate() {
            out.push_str(&format!("{}. {q}\n", i + 1));
        }
    }

    out.push_str(&format!(
        "\n## Selected Clinical Records ({} included, {} excluded, {} private notes omitted)\n",
        passport.records.len(),
        passport.excluded_record_count,
        passport.excluded_private_note_count
    ));
    for r in &passport.records {
        let part2_tag = if r.confidentiality.is_part2_sud() {
            " [42 CFR Part 2]"
        } else {
            ""
        };
        out.push_str(&format!(
            "- **[{} · {} · {}{part2_tag}]** {}: {}\n",
            r.recorded_at,
            r.kind.label(),
            r.source_label,
            r.title,
            r.body
        ));
    }

    if !passport.linked_portals.is_empty() {
        out.push_str("\n## Connected Doctor Portals (Provenance)\n");
        for lp in &passport.linked_portals {
            out.push_str(&format!(
                "- {} ({}) · synced {} · {} record(s)\n",
                lp.organization_name,
                lp.vendor.label(),
                lp.last_synced_at,
                lp.imported_record_count
            ));
        }
    }

    out.push_str(&format!(
        "\n---\nSHA-256 Integrity: `{}`\nGenerated locally by Dabney.moe (not medical advice; patient-owned portable summary).\n",
        passport.integrity_sha256
    ));
    out
}

/// Renders a standalone, offline, print-to-PDF-ready HTML Health Passport Brief
/// that any doctor, ER clinician, caregiver, or recipient can open in any
/// browser without creating an account.
#[must_use]
pub fn render_passport_html(passport: &HealthPassport) -> String {
    render_passport_html_inner(passport, false)
}

/// Renders a compact, 1-page waiting-room handout optimized to hand directly
/// to a receptionist, nurse, primary care doctor, specialist, psychiatrist, or
/// therapist without scrolling or extra pages.
#[must_use]
pub fn render_passport_one_page_html(passport: &HealthPassport) -> String {
    render_passport_html_inner(passport, true)
}

fn render_passport_html_inner(passport: &HealthPassport, compact_one_page: bool) -> String {
    let accent = match passport.audience {
        PassportAudience::EmergencyCard => "#b91c1c",
        PassportAudience::NewPrimaryCare => "#047857",
        PassportAudience::DoctorOrSpecialist => "#0f766e",
        PassportAudience::Endocrinology => "#0284c7",
        PassportAudience::Psychiatrist => "#4338ca",
        PassportAudience::Therapist => "#6d28d9",
        PassportAudience::CaregiverOrAnyone => "#0369a1",
        PassportAudience::FullPortableBackup => "#166534",
    };
    let banner_bg = match passport.audience {
        PassportAudience::EmergencyCard => "#fef2f2",
        PassportAudience::Endocrinology => "#f0f9ff",
        PassportAudience::Psychiatrist | PassportAudience::Therapist => "#f5f3ff",
        _ => "#f0fdfa",
    };

    let mut allergies_html = String::new();
    if passport.allergies.is_empty() {
        allergies_html.push_str("<li>None documented in this portable summary.</li>");
    } else {
        for a in &passport.allergies {
            allergies_html.push_str(&format!(
                "<li><strong>{}</strong> <span class=\"pill\">{}</span>: {} <span class=\"muted\">({} · {})</span></li>",
                html_escape(&a.substance),
                html_escape(&a.criticality),
                html_escape(&a.reaction),
                html_escape(&a.source_label),
                html_escape(&a.recorded_at),
            ));
        }
    }

    let mut meds_html = String::new();
    for m in &passport.medications {
        meds_html.push_str(&format!(
            "<tr><td><strong>{}</strong></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            html_escape(&m.name),
            html_escape(&m.dose),
            html_escape(&m.schedule),
            html_escape(&m.indication),
        ));
    }

    let mut probs_html = String::new();
    for p in &passport.problems {
        probs_html.push_str(&format!(
            "<li><code>{}</code> <strong>{}</strong> <span class=\"muted\">({})</span></li>",
            html_escape(&p.code),
            html_escape(&p.label),
            html_escape(&p.status),
        ));
    }

    let mut records_html = String::new();
    for r in &passport.records {
        let mut kvs = String::new();
        for (k, v) in &r.key_values {
            kvs.push_str(&format!(
                "<span class=\"kv\"><strong>{}:</strong> {}</span> ",
                html_escape(k),
                html_escape(v),
            ));
        }
        let part2_pill = if r.confidentiality.is_part2_sud() {
            " <span class=\"pill\">42 CFR Part 2</span>"
        } else {
            ""
        };
        records_html.push_str(&format!(
            "<article class=\"rec\"><div class=\"rec-head\"><strong>{}{}</strong><span class=\"muted\">{} · {} · {}</span></div><p>{}</p>{}</article>",
            html_escape(&r.title),
            part2_pill,
            html_escape(r.kind.label()),
            html_escape(&r.recorded_at),
            html_escape(&r.source_label),
            html_escape(&r.body),
            if kvs.is_empty() {
                String::new()
            } else {
                format!("<div class=\"kvs\">{kvs}</div>")
            }
        ));
    }

    let mut questions_html = String::new();
    for q in &passport.visit_questions {
        questions_html.push_str(&format!("<li>{}</li>", html_escape(q)));
    }

    let mut things_html = String::new();
    for item in &passport.things_to_know {
        things_html.push_str(&format!("<li>{}</li>", html_escape(item)));
    }
    let things_block = if things_html.is_empty() {
        String::new()
    } else {
        format!(
            "<section class=\"box highlight\"><h2>Key Context: Things to Know Up Front</h2><ul>{things_html}</ul></section>"
        )
    };

    let emergency_block = if passport.emergency_note.is_empty() {
        String::new()
    } else {
        format!(
            "<section class=\"box warn\"><h2>Emergency &amp; Care Instructions</h2><p>{}</p></section>",
            html_escape(&passport.emergency_note)
        )
    };

    let diabetes_block = if let Some(ds) = &passport.diabetes_summary {
        let mut extra = String::new();
        if let Some(a1c) = &ds.latest_hba1c {
            extra.push_str(&format!(
                "<span class=\"kv\"><strong>Lab HbA1c:</strong> {}</span> ",
                html_escape(a1c)
            ));
        }
        let mut details = String::new();
        for lab in &ds.metabolic_labs {
            details.push_str(&format!(
                "<li><strong>Lab:</strong> {}</li>",
                html_escape(lab)
            ));
        }
        for med in &ds.diabetes_medications {
            details.push_str(&format!(
                "<li><strong>Regimen:</strong> {}</li>",
                html_escape(med)
            ));
        }
        for note in &ds.diabetes_notes {
            details.push_str(&format!(
                "<li><strong>Note:</strong> {}</li>",
                html_escape(note)
            ));
        }
        let details_ul = if details.is_empty() {
            String::new()
        } else {
            format!("<ul style=\"margin-top:8px;\">{details}</ul>")
        };
        format!(
            "<section class=\"box\"><h2>Diabetes &amp; CGM Panel Summary ({} · {})</h2><div class=\"kvs\"><span class=\"kv\"><strong>Mean:</strong> {}</span> <span class=\"kv\"><strong>GMI:</strong> {}</span> <span class=\"kv\"><strong>TIR 70–180:</strong> {}</span> <span class=\"kv\"><strong>Tight 70–140:</strong> {}</span> <span class=\"kv\"><strong>CV%:</strong> {}</span> <span class=\"kv\"><strong>GRI:</strong> {}</span> <span class=\"kv\"><strong>Hypo episodes:</strong> {}</span> <span class=\"kv\"><strong>Wear:</strong> {}</span> {extra}</div>{details_ul}</section>",
            html_escape(&ds.monitor_name),
            html_escape(&ds.window_label),
            html_escape(&ds.mean_mg_dl),
            html_escape(&ds.gmi_percent),
            html_escape(&ds.tir_70_180_pct),
            html_escape(&ds.titr_70_140_pct),
            html_escape(&ds.cv_percent),
            html_escape(&ds.gri_score),
            ds.hypo_episode_count,
            html_escape(&ds.active_wear_pct),
        )
    } else {
        String::new()
    };

    let mental_health_block = if let Some(mh) = &passport.mental_health_summary {
        let mut pills = String::new();
        for (lbl, opt) in [
            ("PHQ-9", &mh.latest_phq9),
            ("GAD-7", &mh.latest_gad7),
            ("ASRM", &mh.latest_asrm),
            ("ISI", &mh.latest_isi),
            ("Cadence", &mh.cadence_status),
        ] {
            if let Some(val) = opt {
                pills.push_str(&format!(
                    "<span class=\"kv\"><strong>{lbl}:</strong> {}</span> ",
                    html_escape(val)
                ));
            }
        }
        let mut items = String::new();
        if let Some(c) = &mh.checkin_summary {
            items.push_str(&format!(
                "<li><strong>Check-Ins:</strong> {}</li>",
                html_escape(c)
            ));
        }
        if let Some(sp) = &mh.safety_plan_summary {
            items.push_str(&format!(
                "<li><strong>Safety Plan (Opt-In):</strong> {}</li>",
                html_escape(sp)
            ));
        }
        for sc in &mh.completed_screenings {
            items.push_str(&format!("<li>{}</li>", html_escape(sc)));
        }
        let list_html = if items.is_empty() {
            String::new()
        } else {
            format!("<ul style=\"margin-top:8px;\">{items}</ul>")
        };
        format!(
            "<section class=\"box\"><h2>Mental Health Self-Diagnostics Summary (Non-Diagnostic)</h2><div class=\"kvs\">{pills}</div>{list_html}</section>"
        )
    } else {
        String::new()
    };

    let page_padding = if compact_one_page { "12px" } else { "24px" };
    let box_padding = if compact_one_page {
        "10px 12px"
    } else {
        "14px 16px"
    };
    let box_margin = if compact_one_page { "9px" } else { "14px" };
    let title_prefix = if compact_one_page {
        "1-Page Waiting-Room Handout"
    } else {
        "Portable Health Passport"
    };

    let demo_notice = if passport.is_synthetic_demo {
        "<div class=\"demo-banner\">SYNTHETIC DEMO PASSPORT (ZERO REAL PHI) · Fictional sample data for demonstration only.</div>"
    } else {
        ""
    };

    let part2_banner = if passport.part2_sud_included {
        let notice = passport
            .part2_redisclosure_notice
            .as_deref()
            .unwrap_or(PART2_REDISCLOSURE_NOTICE_LONG);
        format!(
            "<section class=\"box warn\"><h2>42 CFR § 2.32 Prohibition on Redisclosure (SUD Records Included by Patient Opt-In)</h2><p style=\"margin:0;font-size:12px;\">{}</p></section>",
            html_escape(notice)
        )
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title_prefix} - {name}</title>
<style>
:root {{ --accent: {accent}; --bg: {banner_bg}; }}
@page {{ margin: 0.45in; }}
* {{ box-sizing: border-box; }}
body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; color: #0f172a; background: #fff; margin: 0; padding: {page_padding}; line-height: 1.45; }}
.wrap {{ max-width: 860px; margin: 0 auto; }}
header {{ border-bottom: 3px solid var(--accent); padding-bottom: 12px; margin-bottom: 14px; display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; }}
h1 {{ margin: 0; font-size: 22px; color: #01081b; }}
h2 {{ font-size: 13px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); margin: 0 0 6px 0; }}
.eyebrow {{ font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); margin: 0 0 4px 0; }}
.meta {{ font-size: 12px; color: #475569; }}
.demo-banner {{ background: #ecfdf5; border: 1px solid #10b981; color: #065f46; padding: 7px 12px; border-radius: 8px; font-size: 12px; font-weight: 600; margin-bottom: 12px; }}
.box {{ border: 1px solid #cbd5e1; border-radius: 10px; padding: {box_padding}; margin-bottom: {box_margin}; }}
.box.highlight {{ background: var(--bg); border-color: var(--accent); }}
.box.warn {{ background: #fff7ed; border-color: #ea580c; }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: 12px; }}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ text-align: left; padding: 5px 8px; border-bottom: 1px solid #e2e8f0; vertical-align: top; }}
th {{ font-size: 11px; text-transform: uppercase; color: #475569; }}
ul, ol {{ margin: 0; padding-left: 20px; font-size: 13px; }}
li {{ margin-bottom: 3px; }}
.pill {{ display: inline-block; padding: 1px 7px; border-radius: 99px; font-size: 11px; font-weight: 600; background: #fee2e2; color: #991b1b; }}
.muted {{ color: #64748b; font-size: 12px; }}
.rec {{ border-top: 1px solid #e2e8f0; padding-top: 8px; margin-top: 8px; }}
.rec:first-of-type {{ border-top: 0; padding-top: 0; margin-top: 0; }}
.rec-head {{ display: flex; justify-content: space-between; gap: 8px; flex-wrap: wrap; font-size: 13px; }}
.rec p {{ margin: 4px 0 0 0; font-size: 13px; color: #1e293b; }}
.kvs {{ margin-top: 6px; display: flex; flex-wrap: wrap; gap: 6px; }}
.kv {{ background: #f1f5f9; border: 1px solid #cbd5e1; border-radius: 6px; padding: 2px 8px; font-size: 12px; }}
footer {{ margin-top: 16px; padding-top: 10px; border-top: 1px solid #cbd5e1; font-size: 11px; color: #64748b; font-family: ui-monospace, SFMono-Regular, monospace; }}
@media print {{ body {{ padding: 0; }} .box {{ break-inside: avoid; }} }}
</style>
</head>
<body>
<div class="wrap">
{demo_notice}
{part2_banner}
<header>
  <div>
    <p class="eyebrow">Dabney.moe {title_prefix} · {audience}</p>
    <h1>{name}</h1>
    <p class="meta">DOB: {dob} · ID: {ident} · Focus: {focus}</p>
  </div>
  <div class="meta" style="text-align:right;">
    <div><strong>Generated:</strong> {generated}</div>
    <div>{included} selected record(s) · {excluded} omitted · {priv_omitted} private note(s) excluded</div>
  </div>
</header>

<section class="box highlight">
  <h2>At-a-Glance Clinical Summary</h2>
  <p style="margin:0;font-size:14px;">{summary}</p>
</section>

{things_block}
{emergency_block}
{diabetes_block}
{mental_health_block}

<div class="grid">
  <section class="box">
    <h2>Allergies &amp; Intolerances</h2>
    <ul>{allergies_html}</ul>
  </section>
  <section class="box">
    <h2>Active Conditions</h2>
    <ul>{probs_html}</ul>
  </section>
</div>

<section class="box">
  <h2>Active Medications</h2>
  <table>
    <thead><tr><th>Medication</th><th>Dose</th><th>Schedule</th><th>Indication</th></tr></thead>
    <tbody>{meds_html}</tbody>
  </table>
</section>

<section class="box">
  <h2>Patient Note &amp; Questions</h2>
  <p style="margin:0 0 8px 0;font-size:13px;">{visit_note}</p>
  <ol>{questions_html}</ol>
</section>

<section class="box">
  <h2>Selected Longitudinal Records ({included})</h2>
  {records_html}
</section>

<footer>
  Schema: {schema} · Integrity SHA-256: {sha} · Patient-controlled portable file (no cloud account required to view or print). Not medical advice.
</footer>
</div>
</body>
</html>"#,
        title_prefix = title_prefix,
        page_padding = page_padding,
        box_padding = box_padding,
        box_margin = box_margin,
        accent = accent,
        banner_bg = banner_bg,
        demo_notice = demo_notice,
        part2_banner = part2_banner,
        audience = html_escape(passport.audience.label()),
        name = html_escape(&passport.owner_name),
        dob = html_escape(&passport.birth_date),
        ident = html_escape(&passport.identifier),
        focus = html_escape(&passport.primary_focus),
        generated = html_escape(&passport.generated_at),
        included = passport.records.len(),
        excluded = passport.excluded_record_count,
        priv_omitted = passport.excluded_private_note_count,
        summary = html_escape(&passport.summary_headline),
        things_block = things_block,
        emergency_block = emergency_block,
        diabetes_block = diabetes_block,
        mental_health_block = mental_health_block,
        allergies_html = allergies_html,
        probs_html = probs_html,
        meds_html = meds_html,
        visit_note = html_escape(&passport.visit_note),
        questions_html = questions_html,
        records_html = records_html,
        schema = html_escape(&passport.schema_version),
        sha = html_escape(&passport.integrity_sha256),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ehr_portal::{default_allergies_for_patient, ingest_fhir_r4_bundle};
    use crate::{default_patient_demo_state, find_patient};

    #[test]
    fn passport_roundtrips_json_verifies_sha256_and_never_leaks_private_notes() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let mut state = default_patient_demo_state(&nadia);
        state.personal_notes[0].body = "SUPER-SECRET-PRIVATE-DIARY-ENTRY".into();
        let allergies = default_allergies_for_patient(&nadia.id);

        let passport = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::DoctorOrSpecialist,
            "Call partner Alex at 555-0199 in emergency.",
            "2026-11-26T04:20:00Z",
        );

        assert!(passport.verify_integrity());
        assert_eq!(passport.excluded_private_note_count, 1);

        let json_str = serde_json::to_string_pretty(&passport).unwrap();
        assert!(!json_str.contains("SUPER-SECRET-PRIVATE-DIARY-ENTRY"));

        let restored = parse_health_passport_json(&json_str).expect("valid passport");
        assert_eq!(restored, passport);

        // Tampering with the serialized JSON breaks the SHA-256 check.
        let tampered = json_str.replace("Nadia Kulkarni", "Tampered Name");
        assert!(parse_health_passport_json(&tampered).is_err());
    }

    #[test]
    fn passport_exports_valid_fhir_ips_and_escaped_html() {
        let mut nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let mut state = default_patient_demo_state(&nadia);
        state.visit_note = "<script>alert('xss')</script> Check fasting trend".into();
        nadia.display_name = "Nadia <Kulkarni>".into();
        let allergies = default_allergies_for_patient(&nadia.id);

        let passport = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::EmergencyCard,
            "Allergic to sulfa",
            "2026-11-26T04:20:00Z",
        );

        let html = render_passport_html(&passport);
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;alert"));
        assert!(html.contains("Emergency / Urgent Care Card"));

        let ips = render_passport_fhir_ips_bundle(&passport);
        assert_eq!(ips["resourceType"], "Bundle");
        assert_eq!(ips["type"], "document");
        let ips_str = serde_json::to_string(&ips).unwrap();
        let reimported = ingest_fhir_r4_bundle("IPS Passport", "ips", &ips_str).unwrap();
        assert!(!reimported.records.is_empty());
        assert!(!reimported.medications.is_empty());
        assert!(!reimported.problems.is_empty());
        assert!(!reimported.allergies.is_empty());
    }

    #[test]
    fn passport_excludes_part2_sud_records_by_default_and_embeds_232_notice_when_opted_in() {
        let mut nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let mut allergies = default_allergies_for_patient(&nadia.id);
        let kipu_raw = crate::kipu::sandbox_kipu_payload_for_patient(&nadia);
        let kipu_import =
            crate::kipu::ingest_kipu_payload("Harborview KipuEMR", "org-kipu-sandbox", &kipu_raw)
                .unwrap();
        crate::ehr_portal::merge_fhir_import_into_chart(&mut nadia, &mut allergies, &kipu_import);

        let mut state = default_patient_demo_state(&nadia);
        // Even if every record ID is selected and FullPortableBackup is requested,
        // default PassportExportOptions MUST withhold all 42 CFR Part 2 records/meds/problems/allergies!
        state.selected_record_ids = nadia.records.iter().map(|r| r.id.clone()).collect();

        let default_passport = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-26T04:30:00Z",
        );
        assert!(!default_passport.part2_sud_included);
        assert!(default_passport.part2_redisclosure_notice.is_none());
        assert_eq!(
            default_passport.excluded_part2_record_count,
            kipu_import.records.len()
        );
        assert!(default_passport
            .records
            .iter()
            .all(|r| !r.confidentiality.is_part2_sud()));
        assert!(default_passport
            .medications
            .iter()
            .all(|m| !m.confidentiality.is_part2_sud()));
        assert!(default_passport
            .problems
            .iter()
            .all(|p| !p.confidentiality.is_part2_sud()));
        assert!(default_passport
            .allergies
            .iter()
            .all(|a| !a.confidentiality.is_part2_sud()));
        let default_json = serde_json::to_string(&default_passport).unwrap();
        assert!(!default_json.contains("Naltrexone"));
        assert!(!default_json.contains("F10.21"));

        // General Part 2 opt-in includes standard Part 2 SUD records and embeds the
        // verbatim 42 CFR § 2.32 notice, while STILL withholding 42 CFR § 2.31(b)
        // separately maintained SUD counseling notes until separately opted in!
        let opted_in = build_health_passport_with_options(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-26T04:30:00Z",
            PassportExportOptions {
                include_part2_sud_records: true,
                include_part2_sud_counseling_notes: false,
            },
        );
        assert!(opted_in.part2_sud_included);
        assert_eq!(opted_in.excluded_part2_counseling_note_count, 1);
        assert_eq!(opted_in.excluded_part2_record_count, 1);
        assert!(opted_in
            .records
            .iter()
            .all(|r| !r.confidentiality.is_part2_counseling_notes()));
        assert!(opted_in
            .part2_redisclosure_notice
            .as_deref()
            .is_some_and(|n| n.contains("42 CFR part 2")));
        assert!(opted_in.verify_integrity());

        let json_out = serde_json::to_string_pretty(&opted_in).unwrap();
        assert!(json_out.contains("42 CFR part 2"));
        assert!(!json_out.contains("Individual SUD Counseling Session Reflection"));
        assert!(parse_health_passport_json(&json_out).is_ok());

        let md_out = render_passport_markdown(&opted_in);
        assert!(md_out.contains("42 CFR Part 2 Prohibition on Redisclosure Notice"));
        assert!(md_out.contains("42 CFR part 2"));

        let html_out = render_passport_html(&opted_in);
        assert!(html_out.contains("42 CFR § 2.32 Prohibition on Redisclosure"));
        assert!(html_out.contains("42 CFR part 2"));

        let ips = render_passport_fhir_ips_bundle(&opted_in);
        let ips_str = serde_json::to_string(&ips).unwrap();
        assert!(ips_str.contains("42CFRPart2"));
        assert!(ips_str.contains("ETHUD"));
        assert_eq!(ips["entry"][0]["resource"]["confidentiality"], "R");
        // Verify Part 2 AllergyIntolerance, Condition, and MedicationStatement carry meta.security!
        let entries_arr = ips["entry"].as_array().unwrap();
        assert!(entries_arr.iter().any(|e| {
            e["resource"]["resourceType"] == "MedicationStatement"
                && e["resource"]["meta"]["security"].is_array()
        }));
        assert!(entries_arr.iter().any(|e| {
            e["resource"]["resourceType"] == "Condition"
                && e["resource"]["meta"]["security"].is_array()
        }));
        assert!(entries_arr.iter().any(|e| {
            e["resource"]["resourceType"] == "AllergyIntolerance"
                && e["resource"]["meta"]["security"].is_array()
        }));

        // P0 Regression (TYL-88): Setting `include_part2_sud_counseling_notes = true`
        // while general `include_part2_sud_records = false` MUST NEVER leak § 2.31(b)
        // counseling notes or any Part 2 record!
        let counseling_without_general = build_health_passport_with_options(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-26T04:30:00Z",
            PassportExportOptions {
                include_part2_sud_records: false,
                include_part2_sud_counseling_notes: true,
            },
        );
        assert!(!counseling_without_general.part2_sud_included);
        assert!(counseling_without_general
            .part2_redisclosure_notice
            .is_none());
        assert_eq!(
            counseling_without_general.excluded_part2_record_count,
            kipu_import.records.len()
        );
        assert_eq!(
            counseling_without_general.excluded_part2_counseling_note_count,
            1
        );
        assert!(counseling_without_general
            .records
            .iter()
            .all(|r| !r.confidentiality.is_part2_sud()));

        // Separate 42 CFR § 2.31(b) opt-in (WITH general Part 2 opt-in) includes the
        // counseling note with `42CFR2.31b` tag.
        let with_counseling = build_health_passport_with_options(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::FullPortableBackup,
            "",
            "2026-11-26T04:30:00Z",
            PassportExportOptions {
                include_part2_sud_records: true,
                include_part2_sud_counseling_notes: true,
            },
        );
        assert_eq!(with_counseling.excluded_part2_counseling_note_count, 0);
        assert_eq!(with_counseling.excluded_part2_record_count, 0);
        assert!(with_counseling
            .records
            .iter()
            .any(|r| r.confidentiality.is_part2_counseling_notes()));
        let ips_with_cn = render_passport_fhir_ips_bundle(&with_counseling);
        assert!(serde_json::to_string(&ips_with_cn)
            .unwrap()
            .contains("42CFR2.31b"));
    }

    #[test]
    fn universal_intake_and_visit_presets_and_one_page_handout_work() {
        let email_rec = parse_pasted_email_or_summary(
            "MyChart Email",
            "Subject: Lab Follow-Up\nProvider: Dr. Lin\nA1c: 6.7%\nEverything trending nicely, keep current dose.",
            "2026-11-26",
        )
        .expect("parsed email");
        assert_eq!(email_rec.title, "Lab Follow-Up");
        assert!(email_rec
            .key_values
            .iter()
            .any(|(k, v)| k == "A1c" && v == "6.7%"));
        assert!(!email_rec.confidentiality.is_part2_sud());

        let paper_rec = build_paper_attachment_record(
            "discharge-summary-2025.pdf",
            "application/pdf",
            245_760,
            "ER discharge paperwork noting sulfa allergy.",
            "2026-11-26",
        );
        assert!(paper_rec.title.contains("discharge-summary-2025.pdf"));
        assert!(paper_rec.key_values.iter().any(|(_, v)| v == "240 KB"));

        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let state = default_patient_demo_state(&nadia);
        let allergies = default_allergies_for_patient(&nadia.id);
        for &aud in PassportAudience::all() {
            let p = build_health_passport(
                &nadia,
                &state,
                &allergies,
                &[],
                aud,
                "Emergency contact: Alex 555-0199",
                "2026-11-26T04:30:00Z",
            );
            assert!(p.verify_integrity());
            assert!(!p.things_to_know.is_empty());
            let one_page = render_passport_one_page_html(&p);
            assert!(one_page.contains("1-Page Waiting-Room Handout"));
            assert!(one_page.contains("Things to Know Up Front"));
            assert!(one_page.contains("@page"));
        }
        assert!(PassportAudience::Psychiatrist.suggests_part2_review());
        assert!(PassportAudience::Therapist.suggests_part2_review());
        assert!(!PassportAudience::NewPrimaryCare.suggests_part2_review());
        assert!(!PassportAudience::Endocrinology.suggests_part2_review());
    }

    #[test]
    fn diabetes_summary_and_endocrinology_preset_roundtrip_and_backwards_compat() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let state = default_patient_demo_state(&nadia);
        let allergies = default_allergies_for_patient(&nadia.id);

        assert!(PassportAudience::Endocrinology.includes_diabetes_by_default());
        assert!(PassportAudience::NewPrimaryCare.includes_diabetes_by_default());
        assert!(!PassportAudience::Psychiatrist.includes_diabetes_by_default());
        assert!(!PassportAudience::Therapist.includes_diabetes_by_default());
        assert_eq!(
            PassportAudience::from_query_slug("endocrinology"),
            Some(PassportAudience::Endocrinology)
        );
        assert_eq!(
            PassportAudience::from_query_slug("diabetes"),
            Some(PassportAudience::Endocrinology)
        );

        let ds = DiabetesPassportSummary {
            monitor_name: "Dexcom G7".into(),
            window_label: "14d".into(),
            reading_count: 3920,
            mean_mg_dl: "128 mg/dL".into(),
            gmi_percent: "6.4%".into(),
            tir_70_180_pct: "84%".into(),
            titr_70_140_pct: "66%".into(),
            cv_percent: "27.4%".into(),
            gri_score: "18 / 100".into(),
            hypo_episode_count: 1,
            active_wear_pct: "97%".into(),
            latest_hba1c: Some("6.6% (2026-10-15)".into()),
            metabolic_labs: vec!["eGFR 88 mL/min/1.73m²".into()],
            diabetes_medications: vec!["Metformin ER 1000 mg with dinner".into()],
            diabetes_notes: vec!["<script>safe</script> Dawn phenomenon 05:00–07:00".into()],
        };

        let passport = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::Endocrinology,
            "",
            "2026-11-29T12:00:00Z",
        )
        .with_diabetes_summary(Some(ds.clone()));

        assert!(passport.verify_integrity());
        assert_eq!(passport.diabetes_summary, Some(ds));

        let json_out = serde_json::to_string_pretty(&passport).unwrap();
        let restored = parse_health_passport_json(&json_out).expect("roundtrip valid");
        assert_eq!(restored, passport);

        let md = render_passport_markdown(&passport);
        assert!(md.contains("Diabetes & CGM Panel Summary"));
        assert!(md.contains("Dexcom G7"));
        assert!(md.contains("6.6% (2026-10-15)"));

        let html = render_passport_one_page_html(&passport);
        assert!(html.contains("Diabetes &amp; CGM Panel Summary"));
        assert!(!html.contains("<script>safe"));
        assert!(html.contains("&lt;script&gt;safe"));

        let ips = render_passport_fhir_ips_bundle(&passport);
        let ips_str = serde_json::to_string(&ips).unwrap();
        assert!(ips_str.contains("obs-diabetes-panel-summary"));
        assert!(ips_str.contains("TIR 70-180: 84%"));

        // Legacy JSON without `diabetes_summary` field still restores and verifies.
        let legacy = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::NewPrimaryCare,
            "",
            "2026-11-29T12:00:00Z",
        );
        let legacy_json = serde_json::to_string(&legacy).unwrap();
        assert!(!legacy_json.contains("diabetes_summary"));
        let restored_legacy = parse_health_passport_json(&legacy_json).expect("legacy restores");
        assert!(restored_legacy.diabetes_summary.is_none());
        assert!(restored_legacy.mental_health_summary.is_none());
    }

    #[test]
    fn mental_health_summary_preset_isolation_and_roundtrip() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let state = default_patient_demo_state(&nadia);
        let allergies = default_allergies_for_patient(&nadia.id);

        assert!(PassportAudience::Psychiatrist.includes_mental_health_by_default());
        assert!(PassportAudience::Therapist.includes_mental_health_by_default());
        assert!(!PassportAudience::Endocrinology.includes_mental_health_by_default());
        assert!(!PassportAudience::NewPrimaryCare.includes_mental_health_by_default());

        let mh = MentalHealthPassportSummary {
            latest_phq9: Some("7 / 27 (Mild · -2 vs prior)".into()),
            latest_gad7: Some("6 / 21 (Mild · -1 vs prior)".into()),
            latest_asrm: Some("4 / 20 (Low activation)".into()),
            latest_isi: Some("9 / 28 (Subthreshold insomnia)".into()),
            checkin_summary: Some("5 check-ins · avg mood 6.8/10 · sleep 7.2h".into()),
            cadence_status: Some("Steady circadian baseline".into()),
            safety_plan_summary: Some("<script>safe</script> Primary support: Alex".into()),
            completed_screenings: vec!["2026-11-29: Guided PHQ-9 = 7/27 (item 9 = 0)".into()],
        };

        let passport = build_health_passport(
            &nadia,
            &state,
            &allergies,
            &[],
            PassportAudience::Psychiatrist,
            "",
            "2026-11-29T12:00:00Z",
        )
        .with_mental_health_summary(Some(mh.clone()));

        assert!(passport.verify_integrity());
        assert!(passport.diabetes_summary.is_none());
        assert_eq!(passport.mental_health_summary, Some(mh));

        let json_out = serde_json::to_string_pretty(&passport).unwrap();
        let restored = parse_health_passport_json(&json_out).expect("roundtrip valid");
        assert_eq!(restored, passport);

        let md = render_passport_markdown(&passport);
        assert!(md.contains("Mental Health Self-Diagnostics Summary"));
        assert!(md.contains("PHQ-9:** 7 / 27"));

        let html = render_passport_one_page_html(&passport);
        assert!(html.contains("Mental Health Self-Diagnostics Summary (Non-Diagnostic)"));
        assert!(!html.contains("<script>safe"));
        assert!(html.contains("&lt;script&gt;safe"));

        let ips = render_passport_fhir_ips_bundle(&passport);
        let ips_str = serde_json::to_string(&ips).unwrap();
        assert!(ips_str.contains("obs-mental-health-self-diagnostics"));
        assert!(ips_str.contains("PHQ-9: 7 / 27"));
    }
}
