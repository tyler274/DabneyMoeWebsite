//! Clean-room Dabney.moe clinical workspace: typed patient charts, grounded
//! citation search, and an optional Axum HTTP API (`ssr` feature).
//!
//! All patient records in this crate are fictional synthetic examples authored
//! from scratch for demonstration purposes and contain zero real patient data.

use serde::{Deserialize, Serialize};

pub mod ccda;
pub mod economics;
pub mod ehr_portal;
pub mod harness;
pub mod hl7v2;
pub mod kipu;
pub mod panel_passport;
pub mod passport;
pub mod roi;
pub mod tasks;

pub use ccda::{ingest_ccda_xml, sandbox_ccda_xml_for_patient};
pub use economics::{
    calculate_monthly_economics, compute_per_seat_economics, monthly_llm_token_cost_usd,
    BaaGatewayTopology, CostCitation, EconomicsScenario, FixedPlatformOverhead, GcpUnitRates,
    GeminiModelPricing, GeminiRoutingProfile, MonthlyEconomicsReport, PerSeatUnitEconomics,
    SubscriberUsageProfile, COST_CITATIONS, DEFAULT_PATIENT_PROFILE, DEFAULT_PHYSICIAN_PROFILE,
    GCP_US_CENTRAL1_RATES, PRICING_SNAPSHOT_DATE,
};
pub use ehr_portal::{
    base64_encode_standard, base64url_decode_strict, build_shlink_manifest_request_body,
    build_shlink_uri, build_smart_authorize_url, data_download_uri, default_allergies_for_patient,
    find_portal_organization, html_escape, ingest_clinical_document, ingest_fhir_r4_bundle,
    merge_fhir_import_into_chart, parse_smart_health_link, percent_encode, pkce_s256_challenge,
    portal_directory, sandbox_fhir_bundle_for_org, sandbox_smart_health_link_uri,
    search_portal_directory, sha256_hex, smart_scopes_are_read_only, validate_public_https_url,
    validate_smart_endpoint_url, AllergyEntry, ClinicalDocumentFormat, ClinicalDocumentIngest,
    EhrTransportProfile, FhirImportResult, FhirResourceWarning, IntegrationCapability,
    LinkedPortalConnection, MergeCounts, PortalConnectionMode, PortalConnectionStatus,
    PortalOrganization, PortalVendor, SmartHealthLinkFlag, SmartHealthLinkPayload,
    SmartPkceSession, SmartScopeVersion, MEDICARE_BLUE_BUTTON_SCOPES, SMART_READ_ONLY_SCOPES,
    SMART_V1_READ_ONLY_SCOPES,
};
pub use harness::{
    anthropic_tools_json, build_agent_system_prompt, build_harness_llm_prompt,
    build_patient_passport_guide_turn, execute_tool_call_json, format_sse_events,
    is_passport_guide_prompt, openai_tools_json, run_agent_turn, tool_catalog, AgentAudience,
    AgentChatRequest, AgentEvent, AgentRunOptions, AgentStep, AgentThread, AgentTool, AgentTurn,
    CitedValue, HarnessOutcome, RunBudget, ToolCallOutcome, ToolExecutionContext,
    ToolExecutionStatus, ToolSpec, WorkingNote,
};
pub use hl7v2::{ingest_hl7v2_message, sandbox_hl7v2_message_for_patient};
pub use kipu::{
    content_md5_base64, hmac_sha1, hmac_sha256, ingest_kipu_payload, md5_bytes,
    sandbox_kipu_payload_for_patient, sha1_bytes, sign_kipu_request, KipuAuthScheme, KipuEndpoint,
    KipuSignedRequest, KIPU_API_V3_ACCEPT, KIPU_API_V4_ACCEPT, KIPU_DEFAULT_BASE_URL,
};
pub use panel_passport::{
    build_panel_passport_with_options, merge_patient_passport_into_panel,
    parse_panel_passport_json, render_panel_passport_html, render_panel_passport_markdown,
    PanelImportSummary, PanelPassport, PanelPassportPatient, PANEL_PASSPORT_SCHEMA,
};
pub use passport::{
    build_health_passport, build_health_passport_with_options, build_paper_attachment_record,
    parse_health_passport_json, parse_pasted_email_or_summary, render_passport_fhir_ips_bundle,
    render_passport_html, render_passport_markdown, render_passport_one_page_html,
    DiabetesPassportSummary, HealthPassport, MentalHealthPassportSummary, PassportAudience,
    PassportExportOptions, PassportPortalSummary, HEALTH_PASSPORT_SCHEMA,
};
pub use roi::{
    build_roi_mailto_uri, default_roi_requests_for_patient, dispatch_roi_batch,
    dispatch_roi_request, render_roi_cover_text, render_roi_followup_letter, render_roi_form_html,
    revoke_roi_request, roi_draft_for_portal_org, sign_roi_request, validate_roi_request,
    RoiAuthorizationKind, RoiBatchDispatchReport, RoiDateRange, RoiDeliveryChannel,
    RoiDispatchItemOutcome, RoiElectronicFormat, RoiLegalBasis, RoiRecipient, RoiRecordCategory,
    RoiRequest, RoiStatus,
};
pub use tasks::{
    default_care_tasks_for_panel, default_care_tasks_for_patient, ics_escape,
    render_care_tasks_ics, CareTask, CareTaskCategory, CareTaskPriority, CareTaskRecurrence,
    CareTaskStatus,
};

/// Verbatim 42 CFR § 2.32(a)(1) Prohibition on Redisclosure statutory notice
/// (2024 Final Rule, 89 FR 12626) that must accompany every disclosure of
/// Substance Use Disorder (SUD) records made with written patient consent.
pub const PART2_REDISCLOSURE_NOTICE_LONG: &str = "This record which has been disclosed to you is \
protected by Federal confidentiality rules (42 CFR part 2). These rules prohibit you from using or \
disclosing this record, or testimony that describes the information contained in this record, in \
any civil, criminal, administrative, or legislative proceedings by any Federal, State, or local \
authority, against the patient, unless authorized by the consent of the patient, except as \
provided at 42 CFR 2.12(c)(5) or as authorized by a court in accordance with 42 CFR 2.64 or 2.65. \
In addition, the Federal rules prohibit you from making any other use or disclosure of this record \
unless at least one of the following applies: (i) Further use or disclosure is expressly permitted \
by the written consent of the individual whose information is being disclosed in this record or as \
otherwise permitted by 42 CFR part 2. (ii) You are a covered entity or business associate and have \
received the record for treatment, payment, or health care operations, or. (iii) You have received \
the record from a covered entity or business associate as permitted by 45 CFR part 164, subparts A \
and E. A general authorization for the release of medical or other information is NOT sufficient \
to meet the required elements of written consent to further use or redisclose the record (see 42 \
CFR 2.31).";

/// Verbatim 42 CFR § 2.32(a)(2) short-form Prohibition on Redisclosure notice.
pub const PART2_REDISCLOSURE_NOTICE_SHORT: &str =
    "42 CFR part 2 prohibits unauthorized use or disclosure of these records.";

/// Statutory confidentiality class attached to a clinical record, medication,
/// problem, or allergy.
///
/// Defaults to [`ConfidentialityClass::StandardHipaa`] so existing serialized
/// charts, vaults, and passports remain 100% backward-compatible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidentialityClass {
    /// Standard HIPAA-protected record (45 CFR Part 164).
    #[default]
    StandardHipaa,
    /// Substance Use Disorder (SUD) program record protected by 42 CFR Part 2.
    Part2Sud,
    /// Separately maintained SUD counseling notes requiring separate written
    /// consent under 42 CFR § 2.31(b) (never disclosed under general TPO or
    /// general Part 2 opt-in).
    Part2SudCounselingNotes,
}

impl ConfidentialityClass {
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub const fn is_standard(&self) -> bool {
        matches!(self, Self::StandardHipaa)
    }

    pub const fn is_part2_sud(self) -> bool {
        matches!(self, Self::Part2Sud | Self::Part2SudCounselingNotes)
    }

    pub const fn is_part2_counseling_notes(self) -> bool {
        matches!(self, Self::Part2SudCounselingNotes)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::StandardHipaa => "Standard HIPAA (45 CFR Part 164)",
            Self::Part2Sud => "42 CFR Part 2 (SUD Protected)",
            Self::Part2SudCounselingNotes => "42 CFR § 2.31(b) SUD Counseling Notes",
        }
    }

    pub const fn short_badge(self) -> &'static str {
        match self {
            Self::StandardHipaa => "HIPAA",
            Self::Part2Sud => "42 CFR Part 2",
            Self::Part2SudCounselingNotes => "42 CFR § 2.31(b) Counseling",
        }
    }
}

/// Category of an individual record inside a synthetic patient chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    LabResult,
    ProgressNote,
    CgmSummary,
    PatientMessage,
    Imaging,
}

impl RecordKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LabResult => "Lab result",
            Self::ProgressNote => "Progress note",
            Self::CgmSummary => "CGM summary",
            Self::PatientMessage => "Patient message",
            Self::Imaging => "Imaging",
        }
    }
}

/// Priority classification for a physician queue item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    High,
    Moderate,
    Routine,
}

impl Urgency {
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "Priority",
            Self::Moderate => "Follow-up",
            Self::Routine => "Routine",
        }
    }
}

/// Current standing of a clinical follow-up commitment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpStanding {
    DueToday,
    Monitoring,
    Completed,
}

impl FollowUpStanding {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DueToday => "Due today",
            Self::Monitoring => "Monitoring",
            Self::Completed => "Completed",
        }
    }
}

/// Active medication entry on a synthetic chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Medication {
    pub name: String,
    pub dose: String,
    pub schedule: String,
    pub indication: String,
    #[serde(default, skip_serializing_if = "ConfidentialityClass::is_standard")]
    pub confidentiality: ConfidentialityClass,
}

/// Active clinical problem entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub code: String,
    pub label: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "ConfidentialityClass::is_standard")]
    pub confidentiality: ConfidentialityClass,
}

/// Individual longitudinal source record with stable ID for verbatim citation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartRecord {
    pub id: String,
    pub kind: RecordKind,
    pub title: String,
    pub recorded_at: String,
    pub source_label: String,
    pub body: String,
    pub key_values: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "ConfidentialityClass::is_standard")]
    pub confidentiality: ConfidentialityClass,
}

/// Scheduled appointment slot for the synthetic clinic day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisitSlot {
    pub starts_at: String,
    pub reason: String,
    pub modality: String,
}

/// Clinical follow-up item tracked on the chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUp {
    pub id: String,
    pub summary: String,
    pub standing: FollowUpStanding,
    pub next_check: String,
}

/// Optional physician-reviewable reply draft for an inbound patient message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyDraft {
    pub message_record_id: String,
    pub patient_question: String,
    pub proposed_reply: String,
    pub basis: String,
}

/// Complete synthetic patient chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatientChart {
    pub id: String,
    pub display_name: String,
    pub mrn: String,
    pub birth_date: String,
    pub primary_focus: String,
    pub summary: String,
    pub urgency: Urgency,
    pub visit: Option<VisitSlot>,
    pub problems: Vec<Problem>,
    pub medications: Vec<Medication>,
    pub records: Vec<ChartRecord>,
    pub follow_ups: Vec<FollowUp>,
    pub reply_draft: Option<ReplyDraft>,
}

/// Compact patient directory row returned by `/patients` and `/today`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatientSummary {
    pub id: String,
    pub display_name: String,
    pub mrn: String,
    pub birth_date: String,
    pub primary_focus: String,
    pub urgency: Urgency,
    pub visit_time: Option<String>,
    pub record_count: usize,
    pub open_follow_ups: usize,
}

/// Clinic-day overview returned by `GET /today`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayOverview {
    pub practice_name: String,
    pub clinic_date: String,
    pub synthetic_notice: String,
    pub patients: Vec<PatientSummary>,
}

/// Exact citation tying an answer back to a single record on the same patient's chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCitation {
    pub record_id: String,
    pub title: String,
    pub recorded_at: String,
    pub kind: RecordKind,
    pub excerpt: String,
}

/// Request payload for `POST /patients/{id}/chat`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub question: String,
}

/// Structured, chart-grounded response returned for a physician question.
///
/// `grounded` is `true` exactly when `citations` is non-empty: an answer is
/// only grounded when at least one of the patient's own records matched the
/// question. Construct answers through [`answer_chart_question`], which keeps
/// the two in step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAnswer {
    pub patient_id: String,
    pub question: String,
    pub grounded: bool,
    pub answer: String,
    pub citations: Vec<ChatCitation>,
    pub basis: String,
}

/// Health payload returned by `GET /health`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
    pub synthetic_data: bool,
    pub patient_count: usize,
}

/// Demo session payload returned by `POST /auth/demo-session`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemoSessionResponse {
    pub session_id: String,
    pub clinician_label: String,
    pub mode: String,
    pub synthetic_data: bool,
}

/// Builds the built-in panel of four original fictional synthetic patients.
pub fn synthetic_panel() -> Vec<PatientChart> {
    vec![
        PatientChart {
            id: "pt-nadia-kulkarni".into(),
            display_name: "Nadia Kulkarni".into(),
            mrn: "DM-1042".into(),
            birth_date: "1988-04-14".into(),
            primary_focus: "Type 2 diabetes & 14-day CGM review".into(),
            summary: "HbA1c improved from 7.4% to 6.7% on metformin XR 1000 mg daily; \
                      14-day CGM shows 78% time-in-range with mild morning fasting rise."
                .into(),
            urgency: Urgency::High,
            visit: Some(VisitSlot {
                starts_at: "09:30".into(),
                reason: "Quarterly metabolic & CGM review".into(),
                modality: "Video visit".into(),
            }),
            problems: vec![
                Problem {
                    code: "E11.9".into(),
                    label: "Type 2 diabetes mellitus without complications".into(),
                    status: "Active · improving".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                Problem {
                    code: "E78.5".into(),
                    label: "Hyperlipidemia".into(),
                    status: "Active · stable on diet".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            medications: vec![Medication {
                name: "Metformin ER".into(),
                dose: "1000 mg".into(),
                schedule: "Once daily with dinner".into(),
                indication: "Glycemic control".into(),
                confidentiality: ConfidentialityClass::StandardHipaa,
            }],
            records: vec![
                ChartRecord {
                    id: "nk-cgm-01".into(),
                    kind: RecordKind::CgmSummary,
                    title: "14-Day Continuous Glucose Summary".into(),
                    recorded_at: "2026-11-20".into(),
                    source_label: "Home CGM Export".into(),
                    body: "14-day sensor wear 96%. Mean glucose 136 mg/dL, GMI 6.6%, CV 23.4%. \
                           Time in range (TIR, 70-180 mg/dL) 78%, above 180 mg/dL 21%, below 70 mg/dL 1%. \
                           Fasting glucose climbs from ~114 mg/dL at 04:00 to ~146 mg/dL by 07:30."
                        .into(),
                    key_values: vec![
                        ("Time in range".into(), "78%".into()),
                        ("Mean glucose".into(), "136 mg/dL".into()),
                        ("GMI".into(), "6.6%".into()),
                        ("CV".into(), "23.4%".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                ChartRecord {
                    id: "nk-lab-02".into(),
                    kind: RecordKind::LabResult,
                    title: "HbA1c & Comprehensive Metabolic Panel".into(),
                    recorded_at: "2026-11-18".into(),
                    source_label: "Regional Reference Lab".into(),
                    body: "HbA1c 6.7% (prior 7.4% six months ago). Fasting glucose 134 mg/dL. \
                           Creatinine 0.78 mg/dL, eGFR >90 mL/min/1.73m2, ALT 21 U/L, potassium 4.1 mEq/L."
                        .into(),
                    key_values: vec![
                        ("HbA1c".into(), "6.7%".into()),
                        ("Fasting glucose".into(), "134 mg/dL".into()),
                        ("eGFR".into(), ">90".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                ChartRecord {
                    id: "nk-msg-03".into(),
                    kind: RecordKind::PatientMessage,
                    title: "Morning glucose drift question".into(),
                    recorded_at: "2026-11-23".into(),
                    source_label: "Patient Portal".into(),
                    body: "Hi Dr. Patel, my numbers stay flat overnight until around 5 AM when they \
                           rise to the 140s before breakfast even when I skip late snacks. Should I \
                           shift when I take metformin or wait for our visit?"
                        .into(),
                    key_values: vec![("Reported fasting peak".into(), "~145 mg/dL".into())],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            follow_ups: vec![FollowUp {
                id: "nk-fu-1".into(),
                summary: "Review dawn-phenomenon CGM curve and evening metformin timing at 09:30 visit".into(),
                standing: FollowUpStanding::DueToday,
                next_check: "Today 09:30".into(),
            }],
            reply_draft: Some(ReplyDraft {
                message_record_id: "nk-msg-03".into(),
                patient_question: "Should I shift metformin timing before our visit?".into(),
                proposed_reply: "Thanks for sharing your CGM trend — your 14-day time-in-range is 78% \
                                 and your HbA1c dropped to 6.7%. Please keep metformin ER 1000 mg with \
                                 dinner as prescribed for now; we will review the early-morning rise \
                                 together during your 9:30 visit and decide whether a timing or dose \
                                 adjustment makes sense."
                    .into(),
                basis: "Grounded in nk-cgm-01 (TIR 78%, 04:00-07:30 fasting drift) and nk-lab-02 (HbA1c 6.7%, eGFR >90).".into(),
            }),
        },
        PatientChart {
            id: "pt-carlos-mendez".into(),
            display_name: "Carlos Mendez".into(),
            mrn: "DM-1089".into(),
            birth_date: "1971-09-22".into(),
            primary_focus: "Resistant hypertension & renal monitoring".into(),
            summary: "Two-week home BP log averages 138/84 mmHg on lisinopril 20 mg and \
                      amlodipine 5 mg; stable mild CKD stage 2 with normal potassium."
                .into(),
            urgency: Urgency::Moderate,
            visit: Some(VisitSlot {
                starts_at: "11:00".into(),
                reason: "Blood pressure titration check".into(),
                modality: "In clinic".into(),
            }),
            problems: vec![
                Problem {
                    code: "I10".into(),
                    label: "Essential hypertension".into(),
                    status: "Active · above target (<130/80)".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                Problem {
                    code: "N18.2".into(),
                    label: "Chronic kidney disease, stage 2".into(),
                    status: "Active · stable".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            medications: vec![
                Medication {
                    name: "Lisinopril".into(),
                    dose: "20 mg".into(),
                    schedule: "Once daily in morning".into(),
                    indication: "Hypertension & renal protection".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                Medication {
                    name: "Amlodipine".into(),
                    dose: "5 mg".into(),
                    schedule: "Once daily in morning".into(),
                    indication: "Hypertension".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            records: vec![
                ChartRecord {
                    id: "cm-note-01".into(),
                    kind: RecordKind::ProgressNote,
                    title: "Home Blood Pressure Log Review".into(),
                    recorded_at: "2026-11-21".into(),
                    source_label: "Home Cuff Sync".into(),
                    body: "24 seated morning and evening readings over 14 days: average 138/84 mmHg \
                           (range 130/78 to 146/90). No headaches, chest pain, dyspnea, or ankle edema \
                           on amlodipine 5 mg."
                        .into(),
                    key_values: vec![
                        ("14-day mean BP".into(), "138/84 mmHg".into()),
                        ("Ankle edema".into(), "None".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                ChartRecord {
                    id: "cm-lab-02".into(),
                    kind: RecordKind::LabResult,
                    title: "Basic Metabolic Panel & Urine ACR".into(),
                    recorded_at: "2026-11-17".into(),
                    source_label: "Regional Reference Lab".into(),
                    body: "Creatinine 1.09 mg/dL (baseline 1.06), eGFR 74 mL/min/1.73m2, potassium \
                           4.3 mEq/L, sodium 140 mEq/L. Urine albumin-to-creatinine ratio 22 mg/g."
                        .into(),
                    key_values: vec![
                        ("eGFR".into(), "74".into()),
                        ("Potassium".into(), "4.3 mEq/L".into()),
                        ("Urine ACR".into(), "22 mg/g".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            follow_ups: vec![FollowUp {
                id: "cm-fu-1".into(),
                summary: "Evaluate increasing amlodipine to 10 mg or adding low-dose thiazide".into(),
                standing: FollowUpStanding::DueToday,
                next_check: "Today 11:00".into(),
            }],
            reply_draft: None,
        },
        PatientChart {
            id: "pt-priya-nair".into(),
            display_name: "Priya Nair".into(),
            mrn: "DM-1105".into(),
            birth_date: "1994-11-03".into(),
            primary_focus: "Metabolic psychiatry & sleep-mood-CGM tracking".into(),
            summary: "PHQ-9 improved from 14 to 7 and GAD-7 is 6 after sleep-anchor stabilization; \
                      home CGM shows reduced late-afternoon glycemic swings."
                .into(),
            urgency: Urgency::Moderate,
            visit: Some(VisitSlot {
                starts_at: "14:15".into(),
                reason: "Mood & glycemic variability follow-up".into(),
                modality: "Video visit".into(),
            }),
            problems: vec![Problem {
                code: "F32.1".into(),
                label: "Major depressive episode, improving".into(),
                status: "Active · responding".into(),
                confidentiality: ConfidentialityClass::StandardHipaa,
            }],
            medications: vec![Medication {
                name: "Sertraline".into(),
                dose: "50 mg".into(),
                schedule: "Once daily in morning".into(),
                indication: "Mood & anxiety".into(),
                confidentiality: ConfidentialityClass::StandardHipaa,
            }],
            records: vec![
                ChartRecord {
                    id: "pn-note-01".into(),
                    kind: RecordKind::ProgressNote,
                    title: "Validated Mood & Sleep Cadence Summary".into(),
                    recorded_at: "2026-11-22".into(),
                    source_label: "Local Check-In Export".into(),
                    body: "PHQ-9 declined from 14 (Oct) to 7 (Nov); GAD-7 6; ASRM 3 (below activation \
                           threshold). Sleep duration averaged 7.4 hours with consistent 23:15 lights-out."
                        .into(),
                    key_values: vec![
                        ("PHQ-9".into(), "7 (prior 14)".into()),
                        ("GAD-7".into(), "6".into()),
                        ("ASRM".into(), "3".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                ChartRecord {
                    id: "pn-cgm-02".into(),
                    kind: RecordKind::CgmSummary,
                    title: "14-Day Glycemic Stability & Mood Correlation".into(),
                    recorded_at: "2026-11-22".into(),
                    source_label: "Home CGM Export".into(),
                    body: "Mean glucose 104 mg/dL, CV 19.2%, TIR (70-180 mg/dL) 96%. Post-lunch spikes \
                           above 155 mg/dL dropped from 6 days/week to 1 day/week after higher-protein \
                           midday meals; afternoon anxiety dips resolved in parallel."
                        .into(),
                    key_values: vec![
                        ("Time in range".into(), "96%".into()),
                        ("CV".into(), "19.2%".into()),
                        ("Mean glucose".into(), "104 mg/dL".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            follow_ups: vec![FollowUp {
                id: "pn-fu-1".into(),
                summary: "Continue current sertraline 50 mg and recheck PHQ-9/GAD-7 in 4 weeks".into(),
                standing: FollowUpStanding::Monitoring,
                next_check: "2026-12-20".into(),
            }],
            reply_draft: None,
        },
        PatientChart {
            id: "pt-david-okafor".into(),
            display_name: "David Okafor".into(),
            mrn: "DM-1138".into(),
            birth_date: "1963-02-19".into(),
            primary_focus: "Paroxysmal atrial fibrillation & anticoagulation".into(),
            summary: "Rate-controlled paroxysmal AF on apixaban 5 mg BID; normal CBC and renal \
                      function; recent transthoracic echocardiogram shows preserved LVEF 60%."
                .into(),
            urgency: Urgency::Routine,
            visit: None,
            problems: vec![Problem {
                code: "I48.0".into(),
                label: "Paroxysmal atrial fibrillation".into(),
                status: "Active · rate controlled".into(),
                confidentiality: ConfidentialityClass::StandardHipaa,
            }],
            medications: vec![
                Medication {
                    name: "Apixaban".into(),
                    dose: "5 mg".into(),
                    schedule: "Twice daily".into(),
                    indication: "Stroke prophylaxis".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                Medication {
                    name: "Metoprolol succinate".into(),
                    dose: "25 mg".into(),
                    schedule: "Once daily".into(),
                    indication: "Rate control".into(),
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            records: vec![
                ChartRecord {
                    id: "do-img-01".into(),
                    kind: RecordKind::Imaging,
                    title: "Transthoracic Echocardiogram".into(),
                    recorded_at: "2026-11-12".into(),
                    source_label: "Cardiology Imaging".into(),
                    body: "Left ventricular ejection fraction 60% with normal wall motion. Mild left \
                           atrial enlargement (LAVI 36 mL/m2). No hemodynamically significant valvular \
                           stenosis or regurgitation."
                        .into(),
                    key_values: vec![
                        ("LVEF".into(), "60%".into()),
                        ("LAVI".into(), "36 mL/m2".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
                ChartRecord {
                    id: "do-lab-02".into(),
                    kind: RecordKind::LabResult,
                    title: "CBC & Renal Panel".into(),
                    recorded_at: "2026-11-14".into(),
                    source_label: "Regional Reference Lab".into(),
                    body: "Hemoglobin 14.2 g/dL, platelets 228 K/uL, creatinine 0.94 mg/dL, \
                           eGFR 86 mL/min/1.73m2. No bleeding signs; standard apixaban dosing remains appropriate."
                        .into(),
                    key_values: vec![
                        ("Hemoglobin".into(), "14.2 g/dL".into()),
                        ("eGFR".into(), "86".into()),
                    ],
                    confidentiality: ConfidentialityClass::StandardHipaa,
                },
            ],
            follow_ups: vec![FollowUp {
                id: "do-fu-1".into(),
                summary: "Routine 6-month anticoagulation and renal check".into(),
                standing: FollowUpStanding::Completed,
                next_check: "2027-05-15".into(),
            }],
            reply_draft: None,
        },
    ]
}

/// Returns the compact clinic-day overview for `GET /today`.
pub fn today_overview() -> TodayOverview {
    let patients = synthetic_panel()
        .into_iter()
        .map(|p| PatientSummary {
            id: p.id,
            display_name: p.display_name,
            mrn: p.mrn,
            birth_date: p.birth_date,
            primary_focus: p.primary_focus,
            urgency: p.urgency,
            visit_time: p.visit.map(|v| v.starts_at),
            record_count: p.records.len(),
            open_follow_ups: p
                .follow_ups
                .iter()
                .filter(|f| f.standing != FollowUpStanding::Completed)
                .count(),
        })
        .collect();

    TodayOverview {
        practice_name: "Dabney.moe Synthetic Clinic".into(),
        clinic_date: "2026-11-25".into(),
        synthetic_notice:
            "All charts, names, MRNs, and lab values are fictional synthetic examples.".into(),
        patients,
    }
}

/// Finds a single synthetic patient chart by exact ID.
pub fn find_patient(id: &str) -> Option<PatientChart> {
    synthetic_panel().into_iter().find(|p| p.id == id)
}

/// Most records a single answer cites.
const MAX_CITATIONS: usize = 3;

/// How much one query term counts, by the part of a record it appears in.
/// Titles, structured key names/values and the record kind say what a record
/// is *about*; body text and source labels only *mention* things, and a
/// patient's own message mentioning a lab name counts least of all.
mod weight {
    pub const TITLE: u32 = 4;
    pub const KEY_VALUE: u32 = 4;
    pub const KIND: u32 = 3;
    pub const CLINICAL_BODY: u32 = 2;
    pub const MESSAGE_BODY: u32 = 1;
    pub const SOURCE_LABEL: u32 = 1;
}

/// Words that carry no clinical meaning in a question. They never select a
/// record on their own.
const STOP_WORDS: &[&str] = &[
    "a",
    "about",
    "after",
    "all",
    "an",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "been",
    "before",
    "by",
    "can",
    "could",
    "did",
    "do",
    "does",
    "for",
    "from",
    "give",
    "had",
    "has",
    "have",
    "he",
    "her",
    "hers",
    "him",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "me",
    "my",
    "no",
    "not",
    "of",
    "on",
    "or",
    "our",
    "please",
    "patient",
    "patients",
    "recent",
    "review",
    "she",
    "should",
    "show",
    "summarize",
    "tell",
    "that",
    "the",
    "their",
    "them",
    "there",
    "they",
    "this",
    "to",
    "was",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "who",
    "why",
    "will",
    "with",
    "would",
    "you",
    "your",
];

impl RecordKind {
    /// Words a physician uses to ask for this kind of record.
    pub(crate) const fn query_words(self) -> &'static [&'static str] {
        match self {
            Self::LabResult => &["lab", "labs", "panel", "result", "results", "bloodwork"],
            Self::ProgressNote => &["note", "notes", "progress", "visit"],
            Self::CgmSummary => &["cgm", "sensor", "glucose"],
            Self::PatientMessage => &["message", "messages", "ask", "asked", "portal", "wrote"],
            Self::Imaging => &["imaging", "image", "scan", "echo", "echocardiogram"],
        }
    }

    /// Body text weight: clinical documentation outranks a patient's own words.
    pub(crate) const fn body_weight(self) -> u32 {
        match self {
            Self::PatientMessage => weight::MESSAGE_BODY,
            Self::LabResult | Self::ProgressNote | Self::CgmSummary | Self::Imaging => {
                weight::CLINICAL_BODY
            }
        }
    }
}

/// Splits text into lowercase whole words. Hyphens, slashes and punctuation
/// separate words, so `PHQ-9` yields `phq` and `9`, and `is` never matches
/// inside `this`.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Clinical shorthand pairs treated as equivalent whole words during retrieval.
const CLINICAL_SYNONYMS: &[(&str, &str)] = &[("a1c", "hba1c")];

/// Whether a query term names the same word as `word`, allowing plurals and
/// recognized clinical shorthand pairs (such as `A1c` ↔ `HbA1c`).
pub(crate) fn same_word(term: &str, word: &str) -> bool {
    word == term
        || word.strip_suffix('s') == Some(term)
        || term.strip_suffix('s') == Some(word)
        || word.strip_suffix("es") == Some(term)
        || CLINICAL_SYNONYMS
            .iter()
            .any(|&(a, b)| (term == a && word == b) || (term == b && word == a))
}

pub(crate) fn mentions(text: &str, term: &str) -> bool {
    words(text).any(|w| same_word(term, &w))
}

/// The meaningful search terms of a question: whole words, minus stop words
/// and bare numbers, without duplicates.
pub(crate) fn query_terms(question: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in words(question) {
        let meaningful = word.len() >= 2
            && !word.chars().all(|c| c.is_ascii_digit())
            && !STOP_WORDS.contains(&word.as_str());
        if meaningful && !out.contains(&word) {
            out.push(word);
        }
    }
    out
}

/// Weight of the strongest place `term` appears in `rec`, or 0 when absent.
pub(crate) fn term_weight(rec: &ChartRecord, term: &str) -> u32 {
    let in_kind = rec.kind.query_words().iter().any(|w| same_word(term, w))
        || mentions(rec.kind.label(), term);
    [
        (mentions(&rec.title, term), weight::TITLE),
        (
            rec.key_values
                .iter()
                .any(|(k, v)| mentions(k, term) || mentions(v, term)),
            weight::KEY_VALUE,
        ),
        (in_kind, weight::KIND),
        (mentions(&rec.body, term), rec.kind.body_weight()),
        (mentions(&rec.source_label, term), weight::SOURCE_LABEL),
    ]
    .into_iter()
    .filter_map(|(hit, w)| hit.then_some(w))
    .max()
    .unwrap_or(0)
}

/// Honorifics and abbreviations whose trailing `.` does not end a sentence.
const NON_TERMINAL_ABBREVS: &[&str] = &[
    "dr", "mr", "mrs", "ms", "prof", "sr", "jr", "vs", "approx", "eg", "ie",
];

fn ends_with_abbreviation(prefix: &str) -> bool {
    let word = prefix
        .rsplit(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or("");
    !word.is_empty()
        && NON_TERMINAL_ABBREVS
            .iter()
            .any(|abbr| abbr.eq_ignore_ascii_case(word))
}

/// Splits a record body into sentences at `.`, `?` or `!` followed by
/// whitespace, keeping decimals (`6.7%`) and honorifics (`Dr. Patel`) intact.
fn sentences(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = body.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let is_abbrev_dot = c == '.' && ends_with_abbreviation(&body[start..i]);
        let at_boundary = matches!(c, '.' | '?' | '!')
            && !is_abbrev_dot
            && chars.peek().is_none_or(|(_, next)| next.is_whitespace());
        if at_boundary {
            let end = i + c.len_utf8();
            let sentence = body[start..end].trim();
            if !sentence.is_empty() {
                out.push(sentence);
            }
            start = end;
        }
    }
    let tail = body[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// The parts of a matched record that answer the question: body sentences
/// and key values naming a query term, falling back to the opening sentence
/// when the record matched only by its title or kind.
pub(crate) fn relevant_excerpt(rec: &ChartRecord, terms: &[String]) -> String {
    let hits = |text: &str| terms.iter().any(|t| mentions(text, t));
    let body_sentences = sentences(&rec.body);
    let mut parts: Vec<String> = body_sentences
        .iter()
        .filter(|s| hits(s))
        .map(|s| (*s).to_string())
        .collect();
    if parts.is_empty() {
        parts.extend(body_sentences.first().map(|s| (*s).to_string()));
    }
    let key_values: Vec<String> = rec
        .key_values
        .iter()
        .filter(|(k, v)| hits(k) || hits(v))
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    if !key_values.is_empty() {
        parts.push(format!("({})", key_values.join("; ")));
    }
    parts.join(" ")
}

/// Answers a physician question strictly from the selected patient's own records,
/// returning verbatim excerpts and record citations without crossing patient boundaries.
///
/// Records are matched on whole words, weighted by where the word appears
/// (see [`weight`]). When no record matches, the answer says so and cites
/// nothing rather than presenting unrelated records as evidence.
pub fn answer_chart_question(patient: &PatientChart, raw_question: &str) -> ChatAnswer {
    let question = raw_question.trim();
    let terms = query_terms(question);

    let mut scored: Vec<(u32, &ChartRecord)> = patient
        .records
        .iter()
        .map(|rec| (terms.iter().map(|t| term_weight(rec, t)).sum(), rec))
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.kind.body_weight().cmp(&b.kind.body_weight()).reverse())
            .then_with(|| b.recorded_at.cmp(&a.recorded_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    let matched: Vec<&ChartRecord> = scored
        .into_iter()
        .take(MAX_CITATIONS)
        .map(|(_, r)| r)
        .collect();

    if matched.is_empty() {
        return no_match_answer(patient, question, &terms);
    }

    let citations: Vec<ChatCitation> = matched
        .iter()
        .map(|r| ChatCitation {
            record_id: r.id.clone(),
            title: r.title.clone(),
            recorded_at: r.recorded_at.clone(),
            kind: r.kind,
            excerpt: r.body.clone(),
        })
        .collect();

    let findings = matched
        .iter()
        .map(|r| {
            format!(
                "- {} [{}], {}, {}: {}",
                r.title,
                r.id,
                r.kind.label(),
                r.recorded_at,
                relevant_excerpt(r, &terms)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let noun = if matched.len() == 1 {
        "record"
    } else {
        "records"
    };
    let answer = format!(
        "{} matching {noun} in {}'s chart ({}):\n{findings}",
        matched.len(),
        patient.display_name,
        patient.mrn
    );
    let cited_ids = citations
        .iter()
        .map(|c| c.record_id.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    ChatAnswer {
        patient_id: patient.id.clone(),
        question: question.to_string(),
        grounded: true,
        answer,
        citations,
        basis: format!(
            "Local deterministic whole-word chart retrieval scoped exclusively to {} (cited: {cited_ids}).",
            patient.mrn
        ),
    }
}

fn no_match_answer(patient: &PatientChart, question: &str, terms: &[String]) -> ChatAnswer {
    let reason = if terms.is_empty() {
        "The question has no searchable clinical terms.".to_string()
    } else {
        format!(
            "None of the {} source records mention: {}.",
            patient.records.len(),
            terms.join(", ")
        )
    };
    ChatAnswer {
        patient_id: patient.id.clone(),
        question: question.to_string(),
        grounded: false,
        answer: format!(
            "No matching records in this chart for {} ({}). {reason} \
             Nothing is cited, and absence from these records is not evidence either way. \
             Try asking about a lab value, symptom, medication or message that appears in the records below.",
            patient.display_name, patient.mrn
        ),
        citations: Vec::new(),
        basis: format!(
            "Local deterministic whole-word chart retrieval scoped exclusively to {}; no record matched.",
            patient.mrn
        ),
    }
}

/// Simulated practice-connection state for the zero-PHI patient demo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DemoConnectionState {
    Connected {
        practice_name: String,
        clinician_name: String,
        next_visit: String,
    },
    Paused {
        practice_name: String,
    },
    Standalone,
}

impl DemoConnectionState {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Connected { .. } => "Connected (demo clinic)",
            Self::Paused { .. } => "Sharing paused",
            Self::Standalone => "Standalone (no practice)",
        }
    }

    pub const fn allows_sharing(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }

    pub fn practice_label(&self) -> String {
        match self {
            Self::Connected {
                practice_name,
                clinician_name,
                ..
            } => format!("{practice_name} · {clinician_name}"),
            Self::Paused { practice_name } => format!("{practice_name} (sharing paused)"),
            Self::Standalone => "No practice connected (standalone demo)".into(),
        }
    }
}

/// Private note kept exclusively on-device in the patient demo (never included
/// in doctor sharing packets).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatientVisitNote {
    pub id: String,
    pub body: String,
    pub created_label: String,
}

/// Local-only delivery status for the simulated "For My Doctor" share packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ShareDeliveryStatus {
    Draft,
    SimulatedLocalSend {
        sent_record_count: usize,
        question_count: usize,
    },
    Withdrawn,
}

impl ShareDeliveryStatus {
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Draft => "Draft · not shared",
            Self::SimulatedLocalSend { .. } => "Simulated send (local only)",
            Self::Withdrawn => "Withdrawn locally",
        }
    }
}

/// Complete interactive state for a single synthetic patient's demo session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatientDemoState {
    pub patient_id: String,
    pub connection: DemoConnectionState,
    pub selected_record_ids: Vec<String>,
    pub visit_questions: Vec<String>,
    pub visit_note: String,
    /// Plain-language points the patient is tired of repeating at every new visit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub things_to_know: Vec<String>,
    pub personal_notes: Vec<PatientVisitNote>,
    pub delivery_status: ShareDeliveryStatus,
}

/// Deterministic preview of the exact visit summary packet that would be shared
/// with a connected clinic—strictly limited to explicitly selected records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharePacketPreview {
    pub patient_id: String,
    pub patient_display_name: String,
    pub patient_mrn: String,
    pub practice_label: String,
    pub sharing_enabled: bool,
    pub shared_records: Vec<ChartRecord>,
    pub excluded_record_count: usize,
    pub private_note_count: usize,
    pub visit_note: String,
    pub visit_questions: Vec<String>,
    pub synthetic_disclaimer: String,
}

/// Combined payload returned by `GET /clinical/api/patient-demo/{id}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatientDemoSnapshot {
    pub patient: PatientChart,
    pub state: PatientDemoState,
    pub preview: SharePacketPreview,
}

/// Patient-friendly sample questions scoped to a synthetic patient profile.
pub fn default_patient_questions(patient_id: &str) -> &'static [&'static str] {
    match patient_id {
        "pt-nadia-kulkarni" => &[
            "Why do my morning glucose readings climb before breakfast?",
            "What was my latest HbA1c and kidney lab result?",
            "What did I ask Dr. Patel about metformin timing?",
        ],
        "pt-carlos-mendez" => &[
            "What was my 14-day home blood pressure average?",
            "How do my potassium and kidney labs look?",
            "Did my home log note any ankle swelling or side effects?",
        ],
        "pt-priya-nair" => &[
            "How did my PHQ-9 and GAD-7 scores change recently?",
            "How did my CGM time in range and post-lunch glucose look?",
        ],
        "pt-david-okafor" => &[
            "What did my echocardiogram report say about ejection fraction?",
            "Are my hemoglobin and renal labs normal for apixaban?",
        ],
        _ => &["Summarize my recent synthetic records"],
    }
}

/// Builds the default fictional patient demo state for a synthetic chart.
///
/// Pre-selects a subset of records (leaving at least one unselected when a
/// chart has multiple records) and seeds one private device-only note so
/// patients can immediately inspect inclusion vs. exclusion boundaries.
pub fn default_patient_demo_state(patient: &PatientChart) -> PatientDemoState {
    let non_part2_records: Vec<&ChartRecord> = patient
        .records
        .iter()
        .filter(|r| !r.confidentiality.is_part2_sud())
        .collect();
    let selected_record_ids: Vec<String> = if non_part2_records.len() > 2 {
        non_part2_records
            .iter()
            .take(2)
            .map(|r| r.id.clone())
            .collect()
    } else {
        non_part2_records
            .iter()
            .take(1)
            .map(|r| r.id.clone())
            .collect()
    };

    let (clinician_name, visit_note, visit_questions, things_to_know, private_note_body) =
        match patient.id.as_str() {
            "pt-nadia-kulkarni" => (
                "Dr. Maya Patel (Demo)",
                "Overnight glucose stays steady until ~5 AM and rises into the 140s before breakfast. \
                 Hoping to review whether keeping metformin ER 1000 mg with dinner is still best."
                    .to_string(),
                vec![
                    "Should I keep taking metformin ER with dinner or adjust timing?".to_string(),
                    "Is my 78% 14-day CGM time-in-range on track for our next check?".to_string(),
                ],
                vec![
                    "Standard immediate-release metformin caused GI upset in the past; extended-release with dinner works much better.".to_string(),
                    "Morning fasting rises happen around 5 AM even with no late snacks (dawn pattern visible on CGM).".to_string(),
                ],
                "Private reminder (device-only demo): Bring list of breakfast options I tested last week."
                    .to_string(),
            ),
            "pt-carlos-mendez" => (
                "Dr. Maya Patel (Demo)",
                "Logged 24 seated home blood pressure readings over two weeks averaging 138/84 mmHg \
                 with no headaches, dizziness, or ankle swelling."
                    .to_string(),
                vec![
                    "Does 138/84 mmHg mean we should adjust amlodipine or wait another month?"
                        .to_string(),
                    "Are my eGFR (74) and potassium (4.3) stable on lisinopril?".to_string(),
                ],
                vec![
                    "Office BP readings run higher than calm seated home cuff readings; please review the 14-day home average.".to_string(),
                ],
                "Private reminder (device-only demo): Ask pharmacy about 90-day refill alignment."
                    .to_string(),
            ),
            "pt-priya-nair" => (
                "Dr. Hannah Brooks (Demo)",
                "Consistent 23:15 sleep schedule and higher-protein lunches seemed to steady both \
                 afternoon glucose swings and afternoon anxiety over the last two weeks."
                    .to_string(),
                vec![
                    "My PHQ-9 dropped from 14 to 7—what cadence should we use for next month's check-in?"
                        .to_string(),
                    "Should I keep tracking post-lunch CGM trends alongside mood scores?".to_string(),
                ],
                vec![
                    "Afternoon blood sugar dips worsen anxiety symptoms — helpful to look at metabolic and mood patterns together.".to_string(),
                ],
                "Private reminder (device-only demo): Note which workdays felt most stressful."
                    .to_string(),
            ),
            "pt-david-okafor" => (
                "Dr. Samuel Cho (Demo)",
                "Feeling steady with no palpitations, bruising, or bleeding episodes since my last \
                 echocardiogram and blood work."
                    .to_string(),
                vec![
                    "Do my hemoglobin (14.2) and eGFR (86) confirm standard apixaban dosing?"
                        .to_string(),
                    "When should I schedule my next routine 6-month lab check?".to_string(),
                ],
                vec![
                    "On apixaban 5 mg twice daily — always confirm anticoagulation plan before dental or procedural work.".to_string(),
                ],
                "Private reminder (device-only demo): Confirm travel dates before booking May follow-up."
                    .to_string(),
            ),
            _ => (
                "Demo Clinician",
                "Synthetic sample visit note for demonstration purposes.".to_string(),
                vec!["Review my selected synthetic records at the next visit.".to_string()],
                Vec::new(),
                "Private demo note kept strictly on this device.".to_string(),
            ),
        };

    let next_visit = patient
        .visit
        .as_ref()
        .map(|v| format!("Today {} · {}", v.starts_at, v.modality))
        .unwrap_or_else(|| "Asynchronous panel review".to_string());

    PatientDemoState {
        patient_id: patient.id.clone(),
        connection: DemoConnectionState::Connected {
            practice_name: "Dabney.moe Synthetic Clinic".into(),
            clinician_name: clinician_name.into(),
            next_visit,
        },
        selected_record_ids,
        visit_questions,
        visit_note,
        things_to_know,
        personal_notes: vec![PatientVisitNote {
            id: format!("{}-priv-1", patient.id),
            body: private_note_body,
            created_label: "Sample private note".into(),
        }],
        delivery_status: ShareDeliveryStatus::Draft,
    }
}

/// Projects the exact clinician-visible packet from a synthetic patient's chart
/// and explicit sharing selections.
///
/// Guarantees:
/// - Only records belonging to `patient` AND present in `state.selected_record_ids`
///   appear in `shared_records` (foreign/unknown IDs are ignored).
/// - `personal_notes` are never copied into the packet (`private_note_count` is
///   surfaced only to reassure the patient they remain excluded).
pub fn build_doctor_share_preview(
    patient: &PatientChart,
    state: &PatientDemoState,
) -> SharePacketPreview {
    let shared_records: Vec<ChartRecord> = patient
        .records
        .iter()
        .filter(|rec| state.selected_record_ids.iter().any(|id| id == &rec.id))
        .cloned()
        .collect();
    let excluded_record_count = patient.records.len().saturating_sub(shared_records.len());

    SharePacketPreview {
        patient_id: patient.id.clone(),
        patient_display_name: patient.display_name.clone(),
        patient_mrn: patient.mrn.clone(),
        practice_label: state.connection.practice_label(),
        sharing_enabled: state.connection.allows_sharing(),
        shared_records,
        excluded_record_count,
        private_note_count: state.personal_notes.len(),
        visit_note: state.visit_note.trim().to_string(),
        visit_questions: state
            .visit_questions
            .iter()
            .map(|q| q.trim().to_string())
            .filter(|q| !q.is_empty())
            .collect(),
        synthetic_disclaimer: "SYNTHETIC DEMO PACKET — ZERO PHI. Fictional sample data only; nothing is transmitted off this device.".into(),
    }
}

/// Answers a patient-demo question strictly from the selected synthetic patient's
/// own records using whole-word matching. Unlike fallback summaries, unmatched
/// queries return zero citations and an explicit no-match notice.
pub fn answer_patient_question(patient: &PatientChart, raw_question: &str) -> ChatAnswer {
    let question = raw_question.trim();
    let terms = query_terms(question);

    let mut scored: Vec<(usize, &ChartRecord)> = patient
        .records
        .iter()
        .map(|rec| {
            let haystack = format!(
                "{} {} {} {}",
                rec.title,
                rec.source_label,
                rec.body,
                rec.key_values
                    .iter()
                    .map(|(k, v)| format!("{k} {v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            let words: Vec<String> = haystack
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '/')
                .filter(|w| !w.is_empty())
                .map(|w| w.to_ascii_lowercase())
                .collect();
            let score = terms
                .iter()
                .filter(|term| {
                    words.iter().any(|word| {
                        word == term.as_str()
                            || (term.len() >= 4 && word.starts_with(term.as_str()))
                    })
                })
                .count();
            (score, rec)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.recorded_at.cmp(&a.1.recorded_at))
    });

    let matched: Vec<&ChartRecord> = scored
        .into_iter()
        .filter(|(score, _)| *score > 0)
        .take(3)
        .map(|(_, rec)| rec)
        .collect();

    if matched.is_empty() {
        return ChatAnswer {
            patient_id: patient.id.clone(),
            question: question.to_string(),
            grounded: false,
            answer: format!(
                "No matching records were found in {}'s synthetic sample chart for that question. \
                 Try asking about labs, CGM trends, medications, or recent notes listed on this profile.",
                patient.display_name
            ),
            citations: Vec::new(),
            basis: format!(
                "Local deterministic retrieval scoped exclusively to {} (0 matching records).",
                patient.mrn
            ),
        };
    }

    let citations: Vec<ChatCitation> = matched
        .iter()
        .map(|r| ChatCitation {
            record_id: r.id.clone(),
            title: r.title.clone(),
            recorded_at: r.recorded_at.clone(),
            kind: r.kind,
            excerpt: r.body.clone(),
        })
        .collect();

    let findings = citations
        .iter()
        .map(|c| {
            format!(
                "- [{}] {} ({}): {}",
                c.record_id, c.title, c.recorded_at, c.excerpt
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let cited_ids = citations
        .iter()
        .map(|c| c.record_id.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    ChatAnswer {
        patient_id: patient.id.clone(),
        question: question.to_string(),
        grounded: true,
        answer: format!(
            "From {}'s synthetic sample records (demo only, not medical advice):\n{}",
            patient.display_name, findings
        ),
        citations,
        basis: format!(
            "Local deterministic retrieval scoped exclusively to {} (cited: {}).",
            patient.mrn, cited_ids
        ),
    }
}

#[cfg(feature = "ssr")]
pub mod api {
    //! Embedded Axum HTTP API for `/clinical/api/*`.

    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use axum::extract::{Path, Query, State};
    use axum::http::{header, HeaderValue, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde::Deserialize;
    use tower_http::limit::RequestBodyLimitLayer;

    use crate::{
        answer_chart_question, build_doctor_share_preview, build_health_passport_with_options,
        build_roi_mailto_uri, build_smart_authorize_url, default_allergies_for_patient,
        default_patient_demo_state, dispatch_roi_batch, find_patient, find_portal_organization,
        format_sse_events, ingest_clinical_document, ingest_fhir_r4_bundle,
        render_passport_fhir_ips_bundle, render_passport_html, render_passport_markdown,
        render_roi_cover_text, render_roi_form_html, run_agent_turn, search_portal_directory,
        synthetic_panel, today_overview, tool_catalog, validate_roi_request, AgentAudience,
        AgentChatRequest, AgentRunOptions, ChatRequest, DemoSessionResponse, HealthResponse,
        PassportAudience, PassportExportOptions, PatientDemoSnapshot, PortalOrganization,
        PortalVendor, RoiRequest, RunBudget,
    };

    const CHAT_BODY_LIMIT: usize = 64 * 1024;
    const FHIR_BODY_LIMIT: usize = 512 * 1024;

    #[derive(Default)]
    struct ApiState {
        session_counter: AtomicU64,
    }

    #[derive(Deserialize)]
    struct PortalDirectoryQuery {
        #[serde(default)]
        q: String,
        #[serde(default)]
        vendor: Option<PortalVendor>,
    }

    #[derive(Deserialize)]
    struct SmartLaunchRequest {
        #[serde(default)]
        organization_id: Option<String>,
        #[serde(default)]
        custom_organization: Option<PortalOrganization>,
        client_id: String,
        redirect_uri: String,
        #[serde(default)]
        scopes: Option<String>,
        state: String,
        code_verifier: String,
    }

    #[derive(Deserialize)]
    struct FhirIngestRequest {
        source_label: String,
        portal_id: String,
        bundle_json: String,
    }

    #[derive(Deserialize)]
    struct ClinicalDocumentIngestRequest {
        source_label: String,
        portal_id: String,
        document: String,
    }

    #[derive(Deserialize)]
    struct PassportExportRequest {
        patient_id: String,
        #[serde(default)]
        audience: PassportAudience,
        #[serde(default)]
        emergency_note: String,
        #[serde(default)]
        selected_record_ids: Option<Vec<String>>,
        #[serde(default)]
        include_part2_sud_records: bool,
        #[serde(default)]
        include_part2_sud_counseling_notes: bool,
    }

    #[derive(Deserialize)]
    struct RoiDispatchBatchRequest {
        requests: Vec<RoiRequest>,
        #[serde(default)]
        dispatched_at: Option<String>,
        #[serde(default)]
        due_by_30d: Option<String>,
    }

    /// Builds the clean-room clinical workspace API router mounted at `/clinical/api`.
    pub fn router() -> Router {
        let state = Arc::new(ApiState::default());
        let standard = Router::new()
            .route("/health", get(health))
            .route("/tools", get(agent_tools))
            .route("/auth/demo-session", post(demo_session))
            .route("/today", get(today))
            .route("/patients", get(patients))
            .route("/patients/{id}", get(patient_detail))
            .route("/patients/{id}/chat", post(patient_chat))
            .route("/patients/{id}/agent-chat", post(patient_agent_chat))
            .route(
                "/patients/{id}/agent-chat/stream",
                post(patient_agent_chat_stream),
            )
            .route("/patient-demo/{id}", get(patient_demo_snapshot))
            .route("/portals/directory", get(portal_directory_handler))
            .route("/portals/smart-launch", post(portal_smart_launch))
            .route("/passport/export", post(passport_export))
            .route("/roi/render", post(roi_render))
            .route("/roi/dispatch", post(roi_dispatch))
            .layer(RequestBodyLimitLayer::new(CHAT_BODY_LIMIT));

        let fhir_ingest = Router::new()
            .route("/portals/ingest-fhir", post(portal_ingest_fhir))
            .route("/portals/ingest-document", post(portal_ingest_document))
            .layer(RequestBodyLimitLayer::new(FHIR_BODY_LIMIT));

        standard.merge(fhir_ingest).with_state(state)
    }

    fn json_no_store<T: serde::Serialize>(status: StatusCode, body: &T) -> Response {
        let mut resp = (status, Json(body)).into_response();
        resp.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store, max-age=0"),
        );
        resp
    }

    async fn health() -> Response {
        let payload = HealthResponse {
            status: "ok".into(),
            service: "dabney-clinical-workspace".into(),
            synthetic_data: true,
            patient_count: synthetic_panel().len(),
        };
        json_no_store(StatusCode::OK, &payload)
    }

    async fn demo_session(State(state): State<Arc<ApiState>>) -> Response {
        let seq = state.session_counter.fetch_add(1, Ordering::Relaxed) + 1;
        let payload = DemoSessionResponse {
            session_id: format!("demo-session-{seq}"),
            clinician_label: "Demo Clinician".into(),
            mode: "embedded_synthetic".into(),
            synthetic_data: true,
        };
        json_no_store(StatusCode::OK, &payload)
    }

    async fn today() -> Response {
        json_no_store(StatusCode::OK, &today_overview())
    }

    async fn patients() -> Response {
        json_no_store(StatusCode::OK, &today_overview().patients)
    }

    async fn patient_detail(Path(id): Path<String>) -> Response {
        match find_patient(&id) {
            Some(chart) => json_no_store(StatusCode::OK, &chart),
            None => (
                StatusCode::NOT_FOUND,
                [(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, no-store, max-age=0"),
                )],
                Json(serde_json::json!({ "error": "patient not found" })),
            )
                .into_response(),
        }
    }

    async fn patient_chat(Path(id): Path<String>, Json(req): Json<ChatRequest>) -> Response {
        if req.question.trim().is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                [(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, no-store, max-age=0"),
                )],
                Json(serde_json::json!({ "error": "question must not be empty" })),
            )
                .into_response();
        }
        match find_patient(&id) {
            Some(chart) => {
                let answer = answer_chart_question(&chart, &req.question);
                json_no_store(StatusCode::OK, &answer)
            }
            None => (
                StatusCode::NOT_FOUND,
                [(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, no-store, max-age=0"),
                )],
                Json(serde_json::json!({ "error": "patient not found" })),
            )
                .into_response(),
        }
    }

    async fn agent_tools() -> Response {
        json_no_store(
            StatusCode::OK,
            &serde_json::json!({
                "physician": tool_catalog(AgentAudience::Physician),
                "patient": tool_catalog(AgentAudience::Patient),
            }),
        )
    }

    fn execute_agent_request(
        id: &str,
        req: &AgentChatRequest,
    ) -> Result<crate::AgentTurn, (StatusCode, &'static str)> {
        if req.question.trim().is_empty() {
            return Err((StatusCode::BAD_REQUEST, "question must not be empty"));
        }
        let Some(chart) = find_patient(id) else {
            return Err((StatusCode::NOT_FOUND, "patient not found"));
        };
        let mut budget = RunBudget::default();
        if let Some(max_steps) = req.max_steps {
            budget.max_steps = max_steps;
            budget.max_tool_calls = max_steps;
        }
        let turn_index = req.prior_working_notes.len() + 1;
        Ok(run_agent_turn(
            &chart,
            &req.question,
            req.audience,
            turn_index,
            &req.prior_working_notes,
            AgentRunOptions {
                budget,
                stop_after_step: req.stop_after_step,
            },
        ))
    }

    fn error_no_store((status, message): (StatusCode, &'static str)) -> Response {
        (
            status,
            [(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store, max-age=0"),
            )],
            Json(serde_json::json!({ "error": message })),
        )
            .into_response()
    }

    async fn patient_agent_chat(
        Path(id): Path<String>,
        Json(req): Json<AgentChatRequest>,
    ) -> Response {
        match execute_agent_request(&id, &req) {
            Ok(turn) => json_no_store(StatusCode::OK, &turn),
            Err(err) => error_no_store(err),
        }
    }

    async fn patient_agent_chat_stream(
        Path(id): Path<String>,
        Json(req): Json<AgentChatRequest>,
    ) -> Response {
        let turn = match execute_agent_request(&id, &req) {
            Ok(turn) => turn,
            Err(err) => return error_no_store(err),
        };
        let body = format_sse_events(&turn.events);
        (
            StatusCode::OK,
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/event-stream; charset=utf-8"),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, no-store, max-age=0"),
                ),
                (
                    header::HeaderName::from_static("x-accel-buffering"),
                    HeaderValue::from_static("no"),
                ),
                (header::VARY, HeaderValue::from_static("*")),
            ],
            body,
        )
            .into_response()
    }

    async fn patient_demo_snapshot(Path(id): Path<String>) -> Response {
        match find_patient(&id) {
            Some(patient) => {
                let state = default_patient_demo_state(&patient);
                let preview = build_doctor_share_preview(&patient, &state);
                json_no_store(
                    StatusCode::OK,
                    &PatientDemoSnapshot {
                        patient,
                        state,
                        preview,
                    },
                )
            }
            None => (
                StatusCode::NOT_FOUND,
                [(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, no-store, max-age=0"),
                )],
                Json(serde_json::json!({ "error": "patient not found" })),
            )
                .into_response(),
        }
    }

    async fn portal_directory_handler(Query(query): Query<PortalDirectoryQuery>) -> Response {
        let orgs = search_portal_directory(&query.q, query.vendor);
        json_no_store(
            StatusCode::OK,
            &serde_json::json!({
                "organizations": orgs,
                "read_only_scopes": crate::SMART_READ_ONLY_SCOPES,
            }),
        )
    }

    async fn portal_smart_launch(Json(req): Json<SmartLaunchRequest>) -> Response {
        let org = match (req.custom_organization, req.organization_id.as_deref()) {
            (Some(custom), _) => custom,
            (None, Some(id)) => match find_portal_organization(id) {
                Some(found) => found,
                None => {
                    return error_no_store((StatusCode::NOT_FOUND, "portal organization not found"))
                }
            },
            (None, None) => {
                return error_no_store((
                    StatusCode::BAD_REQUEST,
                    "provide organization_id or custom_organization",
                ));
            }
        };

        match build_smart_authorize_url(
            &org,
            &req.client_id,
            &req.redirect_uri,
            req.scopes.as_deref(),
            &req.state,
            &req.code_verifier,
        ) {
            Ok(session) => json_no_store(StatusCode::OK, &session),
            Err(err) => json_no_store(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": err }),
            ),
        }
    }

    async fn portal_ingest_fhir(Json(req): Json<FhirIngestRequest>) -> Response {
        match ingest_fhir_r4_bundle(&req.source_label, &req.portal_id, &req.bundle_json) {
            Ok(imported) => json_no_store(StatusCode::OK, &imported),
            Err(err) => json_no_store(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": err }),
            ),
        }
    }

    async fn portal_ingest_document(Json(req): Json<ClinicalDocumentIngestRequest>) -> Response {
        match ingest_clinical_document(&req.source_label, &req.portal_id, &req.document) {
            Ok(ingested) => {
                // Never echo raw 32-byte SHLink AES-256 decryption keys over HTTP.
                let sanitized_shl = ingested.smart_health_link.map(|shl| {
                    serde_json::json!({
                        "valid": true,
                        "version": shl.v,
                        "manifest_host": shl.host(),
                        "manifest_url": shl.url,
                        "key_bytes": 32,
                        "key_valid": true,
                        "exp": shl.exp,
                        "flag": shl.flag,
                        "flags": shl.flags,
                        "label": shl.label,
                        "viewer_origin": shl.viewer_origin,
                        "passcode_required": shl.requires_passcode(),
                        "direct_file_url": shl.is_direct_file_url(),
                        "long_term": shl.is_long_term(),
                    })
                });
                json_no_store(
                    StatusCode::OK,
                    &serde_json::json!({
                        "format": ingested.format,
                        "import": ingested.import,
                        "smart_health_link": sanitized_shl,
                    }),
                )
            }
            Err(err) => json_no_store(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": err }),
            ),
        }
    }

    async fn passport_export(Json(req): Json<PassportExportRequest>) -> Response {
        let Some(patient) = find_patient(&req.patient_id) else {
            return error_no_store((StatusCode::NOT_FOUND, "patient not found"));
        };
        let mut state = default_patient_demo_state(&patient);
        if let Some(ids) = req.selected_record_ids {
            state.selected_record_ids = ids;
        }
        let allergies = default_allergies_for_patient(&patient.id);
        let passport = build_health_passport_with_options(
            &patient,
            &state,
            &allergies,
            &[],
            req.audience,
            &req.emergency_note,
            "2026-11-26T04:30:00Z",
            PassportExportOptions {
                include_part2_sud_records: req.include_part2_sud_records,
                include_part2_sud_counseling_notes: req.include_part2_sud_counseling_notes,
            },
        );
        let fhir_ips = render_passport_fhir_ips_bundle(&passport);
        let html = render_passport_html(&passport);
        let markdown = render_passport_markdown(&passport);
        json_no_store(
            StatusCode::OK,
            &serde_json::json!({
                "passport": passport,
                "fhir_ips_bundle": fhir_ips,
                "html": html,
                "markdown": markdown,
            }),
        )
    }

    async fn roi_render(Json(req): Json<RoiRequest>) -> Response {
        if let Err(err) = validate_roi_request(&req) {
            return json_no_store(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": err }),
            );
        }
        json_no_store(
            StatusCode::OK,
            &serde_json::json!({
                "request_id": req.id,
                "html": render_roi_form_html(&req),
                "cover_text": render_roi_cover_text(&req),
                "mailto_uri": build_roi_mailto_uri(&req),
            }),
        )
    }

    async fn roi_dispatch(Json(mut req): Json<RoiDispatchBatchRequest>) -> Response {
        let dispatched_at = req
            .dispatched_at
            .as_deref()
            .unwrap_or("2026-11-26T04:30:00Z");
        let due_by_30d = req.due_by_30d.as_deref().unwrap_or("2026-12-26");
        let report = dispatch_roi_batch(
            &mut req.requests,
            dispatched_at,
            due_by_30d,
            "Embedded local sandbox dispatch (zero external PHI egress)",
        );
        json_no_store(
            StatusCode::OK,
            &serde_json::json!({
                "mode": "local_sandbox",
                "report": report,
                "requests": req.requests,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_has_unique_ids_and_mrns() {
        let panel = synthetic_panel();
        assert!(panel.len() >= 4);
        let mut ids = std::collections::HashSet::new();
        let mut mrns = std::collections::HashSet::new();
        for patient in &panel {
            assert!(
                ids.insert(patient.id.clone()),
                "duplicate id {}",
                patient.id
            );
            assert!(
                mrns.insert(patient.mrn.clone()),
                "duplicate mrn {}",
                patient.mrn
            );
            assert!(!patient.records.is_empty());
        }
    }

    #[test]
    fn chat_citations_stay_strictly_within_selected_patient() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let answer = answer_chart_question(&nadia, "What is her latest HbA1c and CGM TIR?");
        assert_eq!(answer.patient_id, "pt-nadia-kulkarni");
        assert!(!answer.citations.is_empty());
        for cite in &answer.citations {
            assert!(
                nadia.records.iter().any(|r| r.id == cite.record_id),
                "citation {} escaped patient chart",
                cite.record_id
            );
        }
        assert!(answer.answer.contains("6.7%"));
        assert!(answer.grounded);
    }

    fn assert_no_match(patient_id: &str, question: &str) {
        let chart = find_patient(patient_id).expect("patient");
        let answer = answer_chart_question(&chart, question);
        assert!(
            answer.citations.is_empty(),
            "{question:?} on {patient_id} cited {:?}",
            answer
                .citations
                .iter()
                .map(|c| &c.record_id)
                .collect::<Vec<_>>()
        );
        assert!(!answer.grounded, "{question:?} must not claim grounding");
        assert!(
            answer
                .answer
                .starts_with("No matching records in this chart"),
            "{question:?}: {}",
            answer.answer
        );
        assert!(answer.basis.contains("no record matched"));
    }

    #[test]
    fn gibberish_question_cites_nothing() {
        assert_no_match("pt-priya-nair", "zzzz");
    }

    #[test]
    fn absent_statin_is_reported_honestly() {
        assert_no_match("pt-carlos-mendez", "Is he on a statin?");
    }

    #[test]
    fn absent_stroke_history_is_reported_honestly() {
        assert_no_match("pt-david-okafor", "Any history of stroke?");
    }

    #[test]
    fn stop_word_only_question_cites_nothing() {
        assert_no_match("pt-nadia-kulkarni", "What is this?");
    }

    #[test]
    fn terms_match_whole_words_not_substrings() {
        // "age" appears only inside "average" and "dosage"-like words.
        assert_no_match("pt-carlos-mendez", "age");
        assert!(!mentions("Basic Metabolic Panel & Urine ACR", "is"));
        assert!(mentions("Potassium 4.3 mEq/L", "potassium"));
        assert!(mentions("Mild left atrial enlargement", "enlargements"));
    }

    #[test]
    fn potassium_question_ranks_the_lab_first() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let answer = answer_chart_question(&nadia, "What is her potassium?");
        assert!(answer.grounded);
        assert_eq!(answer.citations[0].record_id, "nk-lab-02");
        assert!(answer.answer.contains("potassium 4.1 mEq/L"));
    }

    #[test]
    fn clinical_record_outranks_a_message_mentioning_the_same_word() {
        let mut chart = find_patient("pt-carlos-mendez").expect("carlos");
        chart.records.push(ChartRecord {
            id: "cm-msg-99".into(),
            kind: RecordKind::PatientMessage,
            title: "Diet question".into(),
            recorded_at: "2026-11-24".into(),
            source_label: "Patient Portal".into(),
            body: "Should I eat bananas for potassium before my visit?".into(),
            key_values: vec![],
            confidentiality: ConfidentialityClass::StandardHipaa,
        });
        let answer = answer_chart_question(&chart, "What is his potassium?");
        let ids: Vec<_> = answer
            .citations
            .iter()
            .map(|c| c.record_id.as_str())
            .collect();
        assert_eq!(ids, ["cm-lab-02", "cm-msg-99"]);
    }

    #[test]
    fn answer_body_is_built_from_the_matched_excerpts() {
        let carlos = find_patient("pt-carlos-mendez").expect("carlos");
        let edema = answer_chart_question(&carlos, "Any ankle edema on amlodipine?");
        let labs = answer_chart_question(&carlos, "Review eGFR, potassium, and urine ACR labs");
        assert_eq!(edema.citations[0].record_id, "cm-note-01");
        assert_eq!(labs.citations[0].record_id, "cm-lab-02");
        assert!(edema.answer.contains("ankle edema"));
        assert!(!edema.answer.contains("Urine albumin"));
        assert!(labs.answer.contains("eGFR 74"));
        assert_ne!(edema.answer, labs.answer);
        // The fixed summary + medication template is gone.
        assert!(!edema.answer.contains(&carlos.summary));
        assert!(!edema.answer.contains("Active medications"));
    }

    #[test]
    fn suggested_questions_stay_grounded_and_patient_scoped() {
        let cases = [
            (
                "pt-nadia-kulkarni",
                "What does the 14-day CGM show about morning fasting glucose?",
                "nk-cgm-01",
            ),
            (
                "pt-nadia-kulkarni",
                "Summarize HbA1c, eGFR, and metformin regimen",
                "nk-lab-02",
            ),
            (
                "pt-nadia-kulkarni",
                "What did the patient ask about metformin timing?",
                "nk-msg-03",
            ),
            (
                "pt-carlos-mendez",
                "What is the 14-day home blood pressure average?",
                "cm-note-01",
            ),
            (
                "pt-priya-nair",
                "How did PHQ-9, GAD-7, and ASRM scores change?",
                "pn-note-01",
            ),
            (
                "pt-priya-nair",
                "Summarize CGM time in range and post-lunch spikes",
                "pn-cgm-02",
            ),
            (
                "pt-david-okafor",
                "What did the transthoracic echocardiogram show?",
                "do-img-01",
            ),
            (
                "pt-david-okafor",
                "Review hemoglobin, renal panel, and apixaban dosing",
                "do-lab-02",
            ),
        ];
        for (patient_id, question, expected_first) in cases {
            let chart = find_patient(patient_id).expect("patient");
            let answer = answer_chart_question(&chart, question);
            assert!(answer.grounded, "{question:?}");
            assert_eq!(
                answer.citations[0].record_id, expected_first,
                "{question:?}"
            );
            assert!(answer.citations.len() <= MAX_CITATIONS);
            for cite in &answer.citations {
                assert!(
                    chart.records.iter().any(|r| r.id == cite.record_id),
                    "{question:?}: citation {} escaped {patient_id}",
                    cite.record_id
                );
            }
        }
    }

    #[test]
    fn sentences_keep_decimals_together() {
        assert_eq!(
            sentences("HbA1c 6.7% (prior 7.4%). Fasting glucose 134 mg/dL."),
            ["HbA1c 6.7% (prior 7.4%).", "Fasting glucose 134 mg/dL."]
        );
    }

    #[test]
    fn negative_phrasing_without_matching_facts_cites_nothing() {
        assert_no_match("pt-david-okafor", "No stroke history?");
        assert_no_match("pt-carlos-mendez", "Does he have no statin?");
        assert_no_match("pt-carlos-mendez", "Is he not on a statin?");
    }

    #[test]
    fn sentences_do_not_split_on_honorifics_or_abbreviations() {
        assert_eq!(
            sentences("Hi Dr. Patel, my numbers stay flat overnight. Should I shift metformin?"),
            [
                "Hi Dr. Patel, my numbers stay flat overnight.",
                "Should I shift metformin?",
            ]
        );
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let answer = answer_chart_question(&nadia, "Show patient portal messages");
        assert!(answer.grounded);
        assert_eq!(answer.citations[0].record_id, "nk-msg-03");
        assert!(
            answer
                .answer
                .contains("Hi Dr. Patel, my numbers stay flat overnight"),
            "honorific must not truncate message excerpt: {}",
            answer.answer
        );
        assert!(!answer.answer.trim_end().ends_with("Hi Dr."));
    }

    #[test]
    fn clinical_shorthand_a1c_and_tir_match_nadia_records() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let a1c = answer_chart_question(&nadia, "What is her A1c?");
        assert!(a1c.grounded);
        assert_eq!(a1c.citations[0].record_id, "nk-lab-02");
        assert!(a1c.answer.contains("6.7%"), "{}", a1c.answer);

        let tir = answer_chart_question(&nadia, "What is her TIR?");
        assert!(tir.grounded);
        assert_eq!(tir.citations[0].record_id, "nk-cgm-01");
        assert!(tir.answer.contains("78%"), "{}", tir.answer);
    }

    #[test]
    fn patient_demo_share_preview_enforces_selection_and_excludes_private_notes() {
        for patient in synthetic_panel() {
            let mut state = default_patient_demo_state(&patient);
            // Inject a foreign record ID from another patient to prove boundary enforcement.
            state.selected_record_ids.push("foreign-record-99".into());
            let preview = build_doctor_share_preview(&patient, &state);
            assert_eq!(preview.patient_id, patient.id);
            assert!(preview.sharing_enabled);
            assert!(!preview.shared_records.is_empty());
            assert!(preview
                .shared_records
                .iter()
                .all(|rec| patient.records.iter().any(|own| own.id == rec.id)));
            assert_eq!(
                preview.shared_records.len() + preview.excluded_record_count,
                patient.records.len()
            );
            assert_eq!(preview.private_note_count, state.personal_notes.len());
            assert!(preview.synthetic_disclaimer.contains("ZERO PHI"));

            // Pausing sharing disables packet sharing without mutating selections.
            state.connection = DemoConnectionState::Paused {
                practice_name: "Dabney.moe Synthetic Clinic".into(),
            };
            let paused = build_doctor_share_preview(&patient, &state);
            assert!(!paused.sharing_enabled);
        }
    }

    #[test]
    fn patient_question_retrieval_returns_zero_citations_on_unmatched_query() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let matched = answer_patient_question(&nadia, "What was my latest HbA1c?");
        assert!(!matched.citations.is_empty());
        assert!(matched.citations.iter().any(|c| c.record_id == "nk-lab-02"));

        let unmatched = answer_patient_question(&nadia, "zzzz nonexistent statin");
        assert!(unmatched.citations.is_empty());
        assert!(unmatched.answer.contains("No matching records"));
    }

    #[cfg(feature = "ssr")]
    #[tokio::test]
    async fn api_serves_health_today_patients_and_chat() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Method, Request, StatusCode};
        use tower::ServiceExt;

        let app = api::router();

        let health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        assert_eq!(
            health.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );

        let session = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/auth/demo-session")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(session.status(), StatusCode::OK);

        let today = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/today")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(today.status(), StatusCode::OK);

        let chat = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/patients/pt-carlos-mendez/chat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"What is his eGFR and blood pressure?"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(chat.status(), StatusCode::OK);
        let body = to_bytes(chat.into_body(), 64 * 1024).await.unwrap();
        let parsed: ChatAnswer = serde_json::from_slice(&body).unwrap();
        assert_eq!(parsed.patient_id, "pt-carlos-mendez");
        assert!(parsed.citations.iter().any(|c| c.record_id == "cm-lab-02"));

        let demo = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/patient-demo/pt-nadia-kulkarni")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(demo.status(), StatusCode::OK);
        assert_eq!(
            demo.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let demo_body = to_bytes(demo.into_body(), 64 * 1024).await.unwrap();
        let snapshot: PatientDemoSnapshot = serde_json::from_slice(&demo_body).unwrap();
        assert_eq!(snapshot.patient.id, "pt-nadia-kulkarni");
        assert!(snapshot.preview.sharing_enabled);
        assert!(!snapshot.preview.shared_records.is_empty());

        let missing = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/patient-demo/pt-nonexistent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let tools = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/tools")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tools.status(), StatusCode::OK);
        let tools_body = to_bytes(tools.into_body(), 64 * 1024).await.unwrap();
        let tools_json: serde_json::Value = serde_json::from_slice(&tools_body).unwrap();
        assert_eq!(tools_json["physician"].as_array().unwrap().len(), 13);
        assert_eq!(tools_json["patient"].as_array().unwrap().len(), 11);

        let agent_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/patients/pt-nadia-kulkarni/agent-chat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"What is her HbA1c, TIR, and active medications?","audience":"physician"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(agent_resp.status(), StatusCode::OK);
        assert_eq!(
            agent_resp.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        let agent_body = to_bytes(agent_resp.into_body(), 128 * 1024).await.unwrap();
        let turn: AgentTurn = serde_json::from_slice(&agent_body).unwrap();
        assert_eq!(turn.outcome, HarnessOutcome::Finished);
        assert!(turn.grounded);
        assert!(turn.steps.len() >= 3);
        assert!(!turn.cited_values.is_empty());

        let sse_resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/patients/pt-nadia-kulkarni/agent-chat/stream")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"question":"What is her potassium?","audience":"physician"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sse_resp.status(), StatusCode::OK);
        assert_eq!(
            sse_resp.headers()[header::CONTENT_TYPE],
            "text/event-stream; charset=utf-8"
        );
        let sse_body = to_bytes(sse_resp.into_body(), 128 * 1024).await.unwrap();
        let sse_text = String::from_utf8(sse_body.to_vec()).unwrap();
        assert!(sse_text.contains("event: run_started\n"));
        assert!(sse_text.contains("event: tool_called\n"));
        assert!(sse_text.contains("event: tool_completed\n"));
        assert!(sse_text.contains("event: run_finished\n"));
    }
}
