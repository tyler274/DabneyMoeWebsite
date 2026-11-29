//! Pure-Rust bounded agentic chat harness for the Dabney.moe clinical workspace.
//!
//! Coordinates multi-step, tool-calling clinical reasoning strictly scoped to a
//! single synthetic patient chart:
//! - Typed tool vocabulary (`AgentTool`) with explicit JSON Schemas
//! - Deterministic bounded execution loop (`RunBudget`, explicit `Stopped` & `CutOff` outcomes)
//! - Ordered event stream (`AgentEvent`) with W3C Server-Sent Events serialization
//! - Multi-turn conversation threads (`AgentThread`) with working-note checkpoints
//! - Honest zero-evidence refusal (`HarnessOutcome::NoMatchingEvidence`) whenever no tool finds matching patient data
//! - Grounded prompt builder (`build_harness_llm_prompt`) for optional on-device LLM synthesis (Android AICore / Gemini Nano)
//!
//! Compiles cleanly on `x86_64` Linux/FreeBSD (SSR) and `wasm32-unknown-unknown` (hydrate/CSR)
//! with zero unsafe code and zero external runtime dependencies.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tasks::{
    CareTask, CareTaskCategory, CareTaskPriority, CareTaskRecurrence, CareTaskStatus,
};
use crate::{
    mentions, query_terms, relevant_excerpt, same_word, term_weight, AllergyEntry, ChartRecord,
    ChatCitation, ConfidentialityClass, FollowUpStanding, PatientChart, RecordKind, Urgency,
};

/// Minimum allowed step budget for a single harness run.
pub const MIN_RUN_STEPS: usize = 1;
/// Default step budget for a single harness run.
pub const DEFAULT_RUN_STEPS: usize = 6;
/// Maximum allowed step budget for a single harness run.
pub const MAX_RUN_STEPS: usize = 10;

/// Intended audience for a clinical agentic chat run.
///
/// Controls tool availability (clinician-only reply drafts stay hidden in
/// `Patient` mode) and response framing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAudience {
    #[default]
    Physician,
    Patient,
}

impl AgentAudience {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Physician => "physician",
            Self::Patient => "patient",
        }
    }
}

/// Explicit per-turn execution limits enforced by the harness loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunBudget {
    pub max_steps: usize,
    pub max_tool_calls: usize,
    pub max_citations: usize,
}

impl Default for RunBudget {
    fn default() -> Self {
        Self {
            max_steps: DEFAULT_RUN_STEPS,
            max_tool_calls: DEFAULT_RUN_STEPS,
            max_citations: 4,
        }
    }
}

impl RunBudget {
    /// Clamps caller-supplied limits into safe bounded ranges.
    #[must_use]
    pub fn clamped(self) -> Self {
        let max_steps = self.max_steps.clamp(MIN_RUN_STEPS, MAX_RUN_STEPS);
        let max_tool_calls = self.max_tool_calls.clamp(MIN_RUN_STEPS, MAX_RUN_STEPS);
        let max_citations = self.max_citations.clamp(1, 6);
        Self {
            max_steps,
            max_tool_calls,
            max_citations,
        }
    }
}

/// Typed tool invocation planned and executed by the clinical harness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum AgentTool {
    ChartSearch {
        query: String,
        kind_filter: Option<RecordKind>,
    },
    ChartRead {
        record_ids: Vec<String>,
    },
    MedicationReview {
        query_terms: Vec<String>,
    },
    ProblemListReview {
        query_terms: Vec<String>,
    },
    FollowUpAndVisitReview {
        include_reply_draft: bool,
    },
    SaveWorkingNote {
        summary: String,
        cited_record_ids: Vec<String>,
    },
}

impl AgentTool {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::ChartSearch { .. } => "chart_search",
            Self::ChartRead { .. } => "chart_read",
            Self::MedicationReview { .. } => "medication_review",
            Self::ProblemListReview { .. } => "problem_list_review",
            Self::FollowUpAndVisitReview { .. } => "follow_up_review",
            Self::SaveWorkingNote { .. } => "working_note_save",
        }
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Self::ChartSearch { .. } => "Search patient records",
            Self::ChartRead { .. } => "Read cited chart records",
            Self::MedicationReview { .. } => "Review active medications",
            Self::ProblemListReview { .. } => "Review problem list",
            Self::FollowUpAndVisitReview { .. } => "Check follow-ups & visit schedule",
            Self::SaveWorkingNote { .. } => "Save thread working note",
        }
    }

    pub const fn is_read_only(&self) -> bool {
        !matches!(self, Self::SaveWorkingNote { .. })
    }

    pub fn arguments_summary(&self) -> String {
        match self {
            Self::ChartSearch { query, kind_filter } => match kind_filter {
                Some(kind) => format!("query=\"{query}\", kind={}", kind.label()),
                None => format!("query=\"{query}\""),
            },
            Self::ChartRead { record_ids } => format!("record_ids=[{}]", record_ids.join(", ")),
            Self::MedicationReview { query_terms } => {
                if query_terms.is_empty() {
                    "scope=all_active".to_string()
                } else {
                    format!("terms=[{}]", query_terms.join(", "))
                }
            }
            Self::ProblemListReview { query_terms } => {
                if query_terms.is_empty() {
                    "scope=all_active".to_string()
                } else {
                    format!("terms=[{}]", query_terms.join(", "))
                }
            }
            Self::FollowUpAndVisitReview {
                include_reply_draft,
            } => {
                if *include_reply_draft {
                    "scope=visit+follow_ups+reply_draft".to_string()
                } else {
                    "scope=visit+follow_ups".to_string()
                }
            }
            Self::SaveWorkingNote {
                cited_record_ids, ..
            } => format!("cited=[{}]", cited_record_ids.join(", ")),
        }
    }
}

/// Declarative tool catalog entry advertised by the harness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub label: String,
    pub description: String,
    pub read_only: bool,
    pub parameters_schema: Value,
}

/// Returns the bounded tool catalog offered to the given audience.
pub fn tool_catalog(audience: AgentAudience) -> Vec<ToolSpec> {
    let follow_up_desc = match audience {
        AgentAudience::Physician => {
            "Inspect scheduled visit slot, open clinical follow-ups, and pending patient reply drafts."
        }
        AgentAudience::Patient => {
            "Inspect upcoming demo visit slot and open care follow-up checkpoints."
        }
    };

    let task_list_schema = match audience {
        AgentAudience::Physician => json!({
            "type": "object",
            "properties": {
                "status_filter": {
                    "type": "string",
                    "enum": ["all", "pending", "completed"]
                },
                "patient_id": {
                    "type": "string",
                    "description": "Optional patient ID to filter panel tasks."
                }
            },
            "additionalProperties": false
        }),
        AgentAudience::Patient => json!({
            "type": "object",
            "properties": {
                "status_filter": {
                    "type": "string",
                    "enum": ["all", "pending", "completed"]
                }
            },
            "additionalProperties": false
        }),
    };

    let task_schedule_schema = match audience {
        AgentAudience::Physician => json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "minLength": 1 },
                "due_at": { "type": "string", "minLength": 1, "description": "YYYY-MM-DD or YYYY-MM-DD HH:MM" },
                "category": {
                    "type": "string",
                    "enum": ["appointment_prep", "lab_check", "medication_refill", "follow_up_call", "records_request", "care_action"]
                },
                "priority": { "type": "string", "enum": ["high", "normal", "low"] },
                "recurrence": { "type": "string", "enum": ["once", "daily", "weekly", "monthly"] },
                "notes": { "type": "string" },
                "patient_id": { "type": "string", "description": "Optional target patient ID in the panel (defaults to active patient)." }
            },
            "required": ["title", "due_at"],
            "additionalProperties": false
        }),
        AgentAudience::Patient => json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "minLength": 1 },
                "due_at": { "type": "string", "minLength": 1, "description": "YYYY-MM-DD or YYYY-MM-DD HH:MM" },
                "category": {
                    "type": "string",
                    "enum": ["appointment_prep", "lab_check", "medication_refill", "follow_up_call", "records_request", "care_action"]
                },
                "priority": { "type": "string", "enum": ["high", "normal", "low"] },
                "recurrence": { "type": "string", "enum": ["once", "daily", "weekly", "monthly"] },
                "notes": { "type": "string" }
            },
            "required": ["title", "due_at"],
            "additionalProperties": false
        }),
    };

    let mut catalog = vec![
        ToolSpec {
            name: "chart_search".into(),
            label: "Search patient records".into(),
            description:
                "Whole-word clinical search scoped strictly to the selected patient chart.".into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "minLength": 1 },
                    "kind_filter": {
                        "type": "string",
                        "enum": ["lab_result", "progress_note", "cgm_summary", "patient_message", "imaging"]
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "chart_read".into(),
            label: "Read cited chart records".into(),
            description:
                "Read verbatim body text and structured key values for specific record IDs.".into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "record_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1,
                        "maxItems": 6
                    }
                },
                "required": ["record_ids"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "medication_review".into(),
            label: "Review active medications".into(),
            description: "Inspect active medications, doses, schedules, and clinical indications."
                .into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "query_terms": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                },
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "problem_list_review".into(),
            label: "Review problem list".into(),
            description: "Inspect active diagnoses, ICD-10 codes, and clinical status.".into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "query_terms": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                },
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "follow_up_review".into(),
            label: "Check follow-ups & visit schedule".into(),
            description: follow_up_desc.into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "include_reply_draft": { "type": "boolean" }
                },
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "working_note_save".into(),
            label: "Save thread working note".into(),
            description:
                "Record a compact verified checkpoint carrying findings into subsequent turns."
                    .into(),
            read_only: false,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "summary": { "type": "string", "minLength": 1 },
                    "cited_record_ids": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                },
                "required": ["summary", "cited_record_ids"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "task_list".into(),
            label: "List care tasks & reminders".into(),
            description: "List scheduled care tasks and follow-up reminders with status, due dates, and priority.".into(),
            read_only: true,
            parameters_schema: task_list_schema,
        },
        ToolSpec {
            name: "task_schedule".into(),
            label: "Schedule care task".into(),
            description: "Schedule a local care task or reminder (never sends external messages or orders).".into(),
            read_only: false,
            parameters_schema: task_schedule_schema,
        },
        ToolSpec {
            name: "task_complete".into(),
            label: "Complete care task".into(),
            description: "Mark an existing local care task as completed by task_id or matching title substring.".into(),
            read_only: false,
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": { "type": "string" },
                    "title_match": { "type": "string" }
                },
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: "passport_summary".into(),
            label: "Health Passport summary".into(),
            description: "Return a compact Health Passport overview of the active patient: medications, problems, allergies, open tasks, and recent records (respects 42 CFR Part 2 filter).".into(),
            read_only: true,
            parameters_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
    ];

    match audience {
        AgentAudience::Patient => {
            catalog.push(ToolSpec {
                name: "add_visit_question".into(),
                label: "Add visit prep question".into(),
                description:
                    "Append a question to the patient's local visit prep list so they remember to ask their doctor."
                        .into(),
                read_only: false,
                parameters_schema: json!({
                    "type": "object",
                    "properties": {
                        "question": { "type": "string", "minLength": 1 }
                    },
                    "required": ["question"],
                    "additionalProperties": false
                }),
            });
        }
        AgentAudience::Physician => {
            catalog.push(ToolSpec {
                name: "panel_overview".into(),
                label: "Physician panel overview".into(),
                description:
                    "Summarize all patients across the physician's panel sorted by urgency, including visit slots, open follow-ups, pending reply drafts, and open tasks."
                        .into(),
                read_only: true,
                parameters_schema: json!({
                    "type": "object",
                    "properties": {
                        "urgency_filter": {
                            "type": "string",
                            "enum": ["all", "high", "moderate", "routine"]
                        }
                    },
                    "additionalProperties": false
                }),
            });
            catalog.push(ToolSpec {
                name: "panel_patient_lookup".into(),
                label: "Search across patient panel".into(),
                description:
                    "Search across all patients in the physician's panel by name, MRN, diagnosis, medication, or record keyword (respects 42 CFR Part 2 filter)."
                        .into(),
                read_only: true,
                parameters_schema: json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "minLength": 1 }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }),
            });
            catalog.push(ToolSpec {
                name: "draft_reply_prepare".into(),
                label: "Prepare portal reply draft".into(),
                description:
                    "Prepare or revise a physician-reviewable portal reply draft stored locally for clinician review; never auto-sends."
                        .into(),
                read_only: false,
                parameters_schema: json!({
                    "type": "object",
                    "properties": {
                        "patient_id": { "type": "string", "minLength": 1 },
                        "proposed_reply": { "type": "string", "minLength": 1 },
                        "basis": { "type": "string", "minLength": 1 }
                    },
                    "required": ["patient_id", "proposed_reply", "basis"],
                    "additionalProperties": false
                }),
            });
        }
    }

    catalog
}

/// Outcome of a single tool invocation inside the harness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolExecutionStatus {
    Succeeded,
    Empty,
    Refused { reason: String },
}

impl ToolExecutionStatus {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Succeeded => "ok",
            Self::Empty => "no match",
            Self::Refused { .. } => "refused",
        }
    }
}

/// Structured clinical value extracted from a tool-read record (`key_values`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitedValue {
    pub record_id: String,
    pub record_title: String,
    pub recorded_at: String,
    pub label: String,
    pub value: String,
}

/// Recorded execution trace entry for one tool invocation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStep {
    pub index: usize,
    pub tool_name: String,
    pub tool_label: String,
    pub arguments_summary: String,
    pub status: ToolExecutionStatus,
    pub observation_summary: String,
    pub record_ids: Vec<String>,
}

/// Compact working-note checkpoint persisted across turns in a thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingNote {
    pub turn_index: usize,
    pub summary: String,
    pub cited_record_ids: Vec<String>,
}

/// Explicit terminal outcome of a bounded agentic chat run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HarnessOutcome {
    Finished,
    NoMatchingEvidence,
    Stopped {
        completed_steps: usize,
        resumable: bool,
    },
    CutOff {
        budget_limit: usize,
    },
}

impl HarnessOutcome {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Finished => "Grounded",
            Self::NoMatchingEvidence => "No matching evidence",
            Self::Stopped { .. } => "Stopped (partial)",
            Self::CutOff { .. } => "Step budget reached",
        }
    }
}

/// Ordered event emitted during an agentic harness run and serialized over SSE.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    RunStarted {
        run_id: String,
        patient_id: String,
        audience: AgentAudience,
        max_steps: usize,
    },
    ToolCalled {
        step_index: usize,
        tool_name: String,
        tool_label: String,
        arguments_summary: String,
    },
    ToolCompleted {
        step: AgentStep,
    },
    WorkingNoteSaved {
        note: WorkingNote,
    },
    AnswerReady {
        grounded: bool,
        answer: String,
        citations: Vec<ChatCitation>,
        cited_values: Vec<CitedValue>,
    },
    RunFinished {
        outcome: HarnessOutcome,
        steps_used: usize,
        tool_calls_used: usize,
    },
}

impl AgentEvent {
    pub const fn sse_event_name(&self) -> &'static str {
        match self {
            Self::RunStarted { .. } => "run_started",
            Self::ToolCalled { .. } => "tool_called",
            Self::ToolCompleted { .. } => "tool_completed",
            Self::WorkingNoteSaved { .. } => "working_note_saved",
            Self::AnswerReady { .. } => "answer_ready",
            Self::RunFinished { .. } => "run_finished",
        }
    }
}

/// Serializes an ordered slice of [`AgentEvent`] frames into standard W3C
/// Server-Sent Events (`text/event-stream`) wire format.
#[must_use]
pub fn format_sse_events(events: &[AgentEvent]) -> String {
    let mut out = String::new();
    for (idx, event) in events.iter().enumerate() {
        let payload = serde_json::to_string(event).unwrap_or_else(|_| "{}".to_string());
        out.push_str(&format!(
            "id: {}\nevent: {}\ndata: {}\n\n",
            idx + 1,
            event.sse_event_name(),
            payload
        ));
    }
    out
}

/// Complete, inspectable result of one agentic chat turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurn {
    pub run_id: String,
    pub turn_index: usize,
    pub patient_id: String,
    pub audience: AgentAudience,
    pub question: String,
    pub outcome: HarnessOutcome,
    pub grounded: bool,
    pub answer: String,
    pub basis: String,
    pub engine_label: String,
    pub steps: Vec<AgentStep>,
    pub citations: Vec<ChatCitation>,
    pub cited_values: Vec<CitedValue>,
    pub working_note: Option<WorkingNote>,
    pub budget: RunBudget,
    pub events: Vec<AgentEvent>,
}

/// Multi-turn conversation state scoped to a single synthetic patient.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentThread {
    pub patient_id: String,
    pub audience: AgentAudience,
    pub turns: Vec<AgentTurn>,
    pub working_notes: Vec<WorkingNote>,
}

impl AgentThread {
    pub fn new(patient_id: impl Into<String>, audience: AgentAudience) -> Self {
        Self {
            patient_id: patient_id.into(),
            audience,
            turns: Vec::new(),
            working_notes: Vec::new(),
        }
    }

    pub fn next_turn_index(&self) -> usize {
        self.turns.len() + 1
    }

    /// Records a completed turn and appends its working note if one was saved.
    pub fn record_turn(&mut self, turn: AgentTurn) {
        if let Some(note) = turn.working_note.clone() {
            self.working_notes.push(note);
            if self.working_notes.len() > 8 {
                let drop_n = self.working_notes.len() - 8;
                self.working_notes.drain(0..drop_n);
            }
        }
        self.turns.push(turn);
        if self.turns.len() > 20 {
            let drop_n = self.turns.len() - 20;
            self.turns.drain(0..drop_n);
        }
    }

    /// Updates an existing turn by `run_id` (for example after optional on-device LLM refinement).
    pub fn replace_turn(&mut self, updated: AgentTurn) {
        if let Some(slot) = self.turns.iter_mut().find(|t| t.run_id == updated.run_id) {
            *slot = updated;
        }
    }

    pub fn clear(&mut self) {
        self.turns.clear();
        self.working_notes.clear();
    }

    pub fn latest_turn(&self) -> Option<&AgentTurn> {
        self.turns.last()
    }

    pub fn latest_cited_ids(&self) -> HashSet<String> {
        self.turns
            .last()
            .map(|t| t.citations.iter().map(|c| c.record_id.clone()).collect())
            .unwrap_or_default()
    }
}

/// Optional execution knobs for one agentic harness turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentRunOptions {
    pub budget: RunBudget,
    /// When set, stops cleanly after completing `stop_after_step` tool calls
    /// with `HarnessOutcome::Stopped { resumable: true }`.
    pub stop_after_step: Option<usize>,
}

/// HTTP request payload for `POST /clinical/api/patients/{id}/agent-chat`
/// and `/agent-chat/stream`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChatRequest {
    pub question: String,
    #[serde(default)]
    pub audience: AgentAudience,
    #[serde(default)]
    pub prior_working_notes: Vec<WorkingNote>,
    #[serde(default)]
    pub max_steps: Option<usize>,
    #[serde(default)]
    pub stop_after_step: Option<usize>,
}

/// Accumulated tool observations within a single bounded run.
#[derive(Default)]
struct RunAccumulator {
    matched_records: Vec<(u32, ChartRecord)>,
    read_records: Vec<ChartRecord>,
    citations: Vec<ChatCitation>,
    cited_values: Vec<CitedValue>,
    matched_medications: Vec<String>,
    matched_problems: Vec<String>,
    matched_follow_ups: Vec<String>,
    visit_summary: Option<String>,
    reply_draft_summary: Option<String>,
    working_note: Option<WorkingNote>,
}

/// Intent signals parsed from the user question to plan multi-step tool calls.
#[derive(Clone, Copy, Debug, Default)]
struct QuestionIntent {
    kind_filter: Option<RecordKind>,
    wants_medications: bool,
    wants_all_medications: bool,
    wants_problems: bool,
    wants_all_problems: bool,
    wants_follow_ups: bool,
    wants_recap: bool,
}

fn infer_intent(question: &str, terms: &[String]) -> QuestionIntent {
    const MED_GENERAL: &[&str] = &[
        "med",
        "meds",
        "medication",
        "medications",
        "prescription",
        "prescriptions",
        "rx",
        "drug",
        "drugs",
        "regimen",
        "taking",
        "dosing",
        "dose",
        "refill",
    ];
    const MED_SPECIFIC: &[&str] = &[
        "statin",
        "statins",
        "insulin",
        "metformin",
        "apixaban",
        "lisinopril",
        "semaglutide",
        "ozempic",
        "albuterol",
        "budesonide",
        "sertraline",
        "atorvastatin",
        "losartan",
        "amlodipine",
        "warfarin",
        "aspirin",
        "inhaler",
        "glp-1",
    ];
    const PROBLEM_GENERAL: &[&str] = &[
        "problem",
        "problems",
        "diagnosis",
        "diagnoses",
        "condition",
        "conditions",
        "icd",
        "comorbidity",
        "comorbidities",
    ];
    const PROBLEM_SPECIFIC: &[&str] = &[
        "stroke",
        "diabetes",
        "hypertension",
        "afib",
        "fibrillation",
        "asthma",
        "depression",
        "anxiety",
        "migraine",
        "ckd",
        "kidney",
        "neuropathy",
    ];
    const FOLLOW_UP_WORDS: &[&str] = &[
        "follow",
        "followup",
        "follow-up",
        "followups",
        "follow-ups",
        "visit",
        "appointment",
        "schedule",
        "scheduled",
        "due",
        "overdue",
        "next",
        "plan",
        "today",
        "draft",
        "reply",
        "pending",
        "action",
        "prepare",
        "prep",
    ];
    const RECAP_WORDS: &[&str] = &[
        "recap", "earlier", "previous", "checked", "summary", "overview",
    ];

    let has_any = |words: &[&str]| {
        terms
            .iter()
            .any(|t| words.iter().any(|w| same_word(t, w) || t == w))
            || words.iter().any(|w| mentions(question, w))
    };

    let wants_all_medications = has_any(MED_GENERAL);
    let wants_medications = wants_all_medications || has_any(MED_SPECIFIC);
    let wants_all_problems = has_any(PROBLEM_GENERAL);
    let wants_problems = wants_all_problems || has_any(PROBLEM_SPECIFIC);
    let wants_follow_ups = has_any(FOLLOW_UP_WORDS);
    let wants_recap = has_any(RECAP_WORDS);

    // Narrow to a single record kind only when the caller explicitly asks to
    // filter by one category (or queries solely by a single category word),
    // so multi-domain questions like "HbA1c and CGM TIR" search all records.
    let explicit_filter = mentions(question, "only") || mentions(question, "just");
    let mut matched_kinds = Vec::new();
    for kind in [
        RecordKind::LabResult,
        RecordKind::CgmSummary,
        RecordKind::Imaging,
        RecordKind::PatientMessage,
    ] {
        let hit = terms
            .iter()
            .any(|t| kind.query_words().iter().any(|w| same_word(t, w)));
        if hit {
            matched_kinds.push(kind);
        }
    }
    let kind_filter = if matched_kinds.len() == 1 && (explicit_filter || terms.len() == 1) {
        Some(matched_kinds[0])
    } else {
        None
    };

    QuestionIntent {
        kind_filter,
        wants_medications,
        wants_all_medications,
        wants_problems,
        wants_all_problems,
        wants_follow_ups,
        wants_recap,
    }
}

/// Executes one bounded, multi-step tool-calling agentic chat turn scoped
/// strictly to `patient`.
pub fn run_agent_turn(
    patient: &PatientChart,
    raw_question: &str,
    audience: AgentAudience,
    turn_index: usize,
    prior_notes: &[WorkingNote],
    options: AgentRunOptions,
) -> AgentTurn {
    let question = raw_question.trim();
    let budget = options.budget.clamped();
    let run_id = format!("run-{}-t{turn_index}", patient.id);
    let terms = query_terms(question);
    let intent = infer_intent(question, &terms);

    let mut events = vec![AgentEvent::RunStarted {
        run_id: run_id.clone(),
        patient_id: patient.id.clone(),
        audience,
        max_steps: budget.max_steps,
    }];
    let mut steps: Vec<AgentStep> = Vec::new();
    let mut acc = RunAccumulator::default();
    let mut tool_calls_used = 0usize;

    // Helper closure to enforce budgets, cancellation, and structured event emission.
    let exec_step = |tool: AgentTool,
                     acc: &mut RunAccumulator,
                     steps: &mut Vec<AgentStep>,
                     events: &mut Vec<AgentEvent>,
                     tool_calls_used: &mut usize|
     -> Result<ToolExecutionStatus, HarnessOutcome> {
        if let Some(stop_at) = options.stop_after_step {
            if *tool_calls_used >= stop_at {
                return Err(HarnessOutcome::Stopped {
                    completed_steps: steps.len(),
                    resumable: true,
                });
            }
        }
        if steps.len() >= budget.max_steps || *tool_calls_used >= budget.max_tool_calls {
            return Err(HarnessOutcome::CutOff {
                budget_limit: budget.max_steps.min(budget.max_tool_calls),
            });
        }

        let step_index = steps.len() + 1;
        *tool_calls_used += 1;
        let tool_name = tool.name().to_string();
        let tool_label = tool.label().to_string();
        let arguments_summary = tool.arguments_summary();

        events.push(AgentEvent::ToolCalled {
            step_index,
            tool_name: tool_name.clone(),
            tool_label: tool_label.clone(),
            arguments_summary: arguments_summary.clone(),
        });

        let (status, observation_summary, record_ids) = execute_tool(
            patient,
            &tool,
            &terms,
            intent,
            budget.max_citations,
            turn_index,
            acc,
        );

        let step = AgentStep {
            index: step_index,
            tool_name,
            tool_label,
            arguments_summary,
            status: status.clone(),
            observation_summary,
            record_ids,
        };
        events.push(AgentEvent::ToolCompleted { step: step.clone() });
        if let Some(note) = acc.working_note.clone() {
            if matches!(tool, AgentTool::SaveWorkingNote { .. }) {
                events.push(AgentEvent::WorkingNoteSaved { note });
            }
        }
        steps.push(step);
        Ok(status)
    };

    let mut early_outcome: Option<HarnessOutcome> = None;

    // Step 1: Search patient records with optional inferred kind filter.
    let search_query = if terms.is_empty() {
        question.to_string()
    } else {
        terms.join(", ")
    };
    match exec_step(
        AgentTool::ChartSearch {
            query: search_query.clone(),
            kind_filter: intent.kind_filter,
        },
        &mut acc,
        &mut steps,
        &mut events,
        &mut tool_calls_used,
    ) {
        Ok(ToolExecutionStatus::Empty) if intent.kind_filter.is_some() => {
            // Broaden search cleanly when narrow kind filter found no hits.
            if let Err(outcome) = exec_step(
                AgentTool::ChartSearch {
                    query: search_query,
                    kind_filter: None,
                },
                &mut acc,
                &mut steps,
                &mut events,
                &mut tool_calls_used,
            ) {
                early_outcome = Some(outcome);
            }
        }
        Ok(_) => {}
        Err(outcome) => early_outcome = Some(outcome),
    }

    // Step 2: Read top matched records to extract verbatim citations and clinical values.
    if early_outcome.is_none() && !acc.matched_records.is_empty() {
        let ids: Vec<String> = acc
            .matched_records
            .iter()
            .take(budget.max_citations)
            .map(|(_, r)| r.id.clone())
            .collect();
        if let Err(outcome) = exec_step(
            AgentTool::ChartRead { record_ids: ids },
            &mut acc,
            &mut steps,
            &mut events,
            &mut tool_calls_used,
        ) {
            early_outcome = Some(outcome);
        }
    }

    // Step 3+: Intent-driven structured domain tools (medications, problem list, follow-ups).
    if early_outcome.is_none() && intent.wants_medications {
        let med_terms = if intent.wants_all_medications {
            Vec::new()
        } else {
            terms.clone()
        };
        if let Err(outcome) = exec_step(
            AgentTool::MedicationReview {
                query_terms: med_terms,
            },
            &mut acc,
            &mut steps,
            &mut events,
            &mut tool_calls_used,
        ) {
            early_outcome = Some(outcome);
        }
    }

    if early_outcome.is_none() && intent.wants_problems {
        let prob_terms = if intent.wants_all_problems {
            Vec::new()
        } else {
            terms.clone()
        };
        if let Err(outcome) = exec_step(
            AgentTool::ProblemListReview {
                query_terms: prob_terms,
            },
            &mut acc,
            &mut steps,
            &mut events,
            &mut tool_calls_used,
        ) {
            early_outcome = Some(outcome);
        }
    }

    if early_outcome.is_none() && intent.wants_follow_ups {
        if let Err(outcome) = exec_step(
            AgentTool::FollowUpAndVisitReview {
                include_reply_draft: audience == AgentAudience::Physician,
            },
            &mut acc,
            &mut steps,
            &mut events,
            &mut tool_calls_used,
        ) {
            early_outcome = Some(outcome);
        }
    }

    let has_direct_evidence = !acc.citations.is_empty()
        || !acc.matched_medications.is_empty()
        || !acc.matched_problems.is_empty()
        || !acc.matched_follow_ups.is_empty()
        || acc.visit_summary.is_some()
        || acc.reply_draft_summary.is_some();
    let can_recap = intent.wants_recap && !prior_notes.is_empty();

    // Final tool step: persist a verified working note when grounded evidence was found
    // and we still have step budget remaining.
    if early_outcome.is_none() && has_direct_evidence && steps.len() < budget.max_steps {
        let note_summary = build_working_note_summary(question, &acc);
        let note_ids: Vec<String> = acc.citations.iter().map(|c| c.record_id.clone()).collect();
        let _ = exec_step(
            AgentTool::SaveWorkingNote {
                summary: note_summary,
                cited_record_ids: note_ids,
            },
            &mut acc,
            &mut steps,
            &mut events,
            &mut tool_calls_used,
        );
    }

    let (outcome, grounded, answer, basis) = synthesize_answer(
        patient,
        question,
        audience,
        &terms,
        &steps,
        &acc,
        prior_notes,
        can_recap,
        early_outcome,
    );

    events.push(AgentEvent::AnswerReady {
        grounded,
        answer: answer.clone(),
        citations: acc.citations.clone(),
        cited_values: acc.cited_values.clone(),
    });
    events.push(AgentEvent::RunFinished {
        outcome: outcome.clone(),
        steps_used: steps.len(),
        tool_calls_used,
    });

    AgentTurn {
        run_id,
        turn_index,
        patient_id: patient.id.clone(),
        audience,
        question: question.to_string(),
        outcome,
        grounded,
        answer,
        basis,
        engine_label: "Agentic Harness · Local Rust".to_string(),
        steps,
        citations: acc.citations,
        cited_values: acc.cited_values,
        working_note: acc.working_note,
        budget,
        events,
    }
}

fn execute_tool(
    patient: &PatientChart,
    tool: &AgentTool,
    terms: &[String],
    intent: QuestionIntent,
    max_citations: usize,
    turn_index: usize,
    acc: &mut RunAccumulator,
) -> (ToolExecutionStatus, String, Vec<String>) {
    match tool {
        AgentTool::ChartSearch { kind_filter, .. } => {
            if terms.is_empty() {
                return (
                    ToolExecutionStatus::Empty,
                    "No searchable clinical terms were extracted from the question.".to_string(),
                    Vec::new(),
                );
            }
            let mut scored: Vec<(u32, &ChartRecord)> = patient
                .records
                .iter()
                .filter(|rec| kind_filter.is_none_or(|k| rec.kind == k))
                .map(|rec| (terms.iter().map(|t| term_weight(rec, t)).sum(), rec))
                .filter(|(score, _)| *score > 0)
                .collect();
            scored.sort_by(|(sa, a), (sb, b)| {
                sb.cmp(sa)
                    .then_with(|| a.kind.body_weight().cmp(&b.kind.body_weight()).reverse())
                    .then_with(|| b.recorded_at.cmp(&a.recorded_at))
                    .then_with(|| a.id.cmp(&b.id))
            });
            if scored.is_empty() {
                let scope = kind_filter
                    .map(|k| format!("{} records", k.label()))
                    .unwrap_or_else(|| format!("{} chart records", patient.records.len()));
                return (
                    ToolExecutionStatus::Empty,
                    format!("Searched {scope} for [{}]; 0 hits.", terms.join(", ")),
                    Vec::new(),
                );
            }
            let ids: Vec<String> = scored
                .iter()
                .take(max_citations)
                .map(|(_, r)| r.id.clone())
                .collect();
            let hits: Vec<String> = scored
                .iter()
                .take(max_citations)
                .map(|(s, r)| format!("{} ({}, score {s})", r.id, r.kind.label()))
                .collect();
            acc.matched_records = scored
                .into_iter()
                .take(max_citations)
                .map(|(s, r)| (s, r.clone()))
                .collect();
            (
                ToolExecutionStatus::Succeeded,
                format!("Matched {} record(s): {}", ids.len(), hits.join("; ")),
                ids,
            )
        }
        AgentTool::ChartRead { record_ids } => {
            let mut read_ids = Vec::new();
            let mut refused_ids = Vec::new();
            for id in record_ids {
                if let Some(rec) = patient.records.iter().find(|r| &r.id == id) {
                    if !acc.citations.iter().any(|c| c.record_id == rec.id) {
                        acc.citations.push(ChatCitation {
                            record_id: rec.id.clone(),
                            title: rec.title.clone(),
                            recorded_at: rec.recorded_at.clone(),
                            kind: rec.kind,
                            excerpt: rec.body.clone(),
                        });
                    }
                    if !acc.read_records.iter().any(|r| r.id == rec.id) {
                        acc.read_records.push(rec.clone());
                    }
                    collect_cited_values(rec, terms, &mut acc.cited_values);
                    read_ids.push(rec.id.clone());
                } else {
                    refused_ids.push(id.clone());
                }
            }
            if read_ids.is_empty() {
                return (
                    ToolExecutionStatus::Refused {
                        reason: format!(
                            "Record ID(s) not present in {}'s chart: {}",
                            patient.mrn,
                            refused_ids.join(", ")
                        ),
                    },
                    format!(
                        "Refused out-of-chart read for [{}].",
                        refused_ids.join(", ")
                    ),
                    Vec::new(),
                );
            }
            let obs = if refused_ids.is_empty() {
                format!(
                    "Read {} verbatim record(s) and extracted {} structured clinical value(s).",
                    read_ids.len(),
                    acc.cited_values.len()
                )
            } else {
                format!(
                    "Read {} record(s); refused {} foreign/unknown ID(s).",
                    read_ids.len(),
                    refused_ids.len()
                )
            };
            (ToolExecutionStatus::Succeeded, obs, read_ids)
        }
        AgentTool::MedicationReview { query_terms } => {
            let matches: Vec<String> = patient
                .medications
                .iter()
                .filter(|m| {
                    intent.wants_all_medications
                        || query_terms.is_empty()
                        || query_terms.iter().any(|t| {
                            mentions(&m.name, t)
                                || mentions(&m.dose, t)
                                || mentions(&m.indication, t)
                        })
                })
                .map(|m| format!("{} {} ({}; {})", m.name, m.dose, m.schedule, m.indication))
                .collect();
            if matches.is_empty() {
                (
                    ToolExecutionStatus::Empty,
                    format!(
                        "Reviewed {} active medication(s); none matched [{}].",
                        patient.medications.len(),
                        query_terms.join(", ")
                    ),
                    Vec::new(),
                )
            } else {
                let count = matches.len();
                acc.matched_medications = matches;
                (
                    ToolExecutionStatus::Succeeded,
                    format!(
                        "Found {count} active medication(s) on {}'s medication list.",
                        patient.mrn
                    ),
                    Vec::new(),
                )
            }
        }
        AgentTool::ProblemListReview { query_terms } => {
            let matches: Vec<String> = patient
                .problems
                .iter()
                .filter(|p| {
                    intent.wants_all_problems
                        || query_terms.is_empty()
                        || query_terms.iter().any(|t| {
                            mentions(&p.label, t) || mentions(&p.code, t) || mentions(&p.status, t)
                        })
                })
                .map(|p| format!("{} [{}] — {}", p.label, p.code, p.status))
                .collect();
            if matches.is_empty() {
                (
                    ToolExecutionStatus::Empty,
                    format!(
                        "Reviewed {} active problem(s); none matched [{}].",
                        patient.problems.len(),
                        query_terms.join(", ")
                    ),
                    Vec::new(),
                )
            } else {
                let count = matches.len();
                acc.matched_problems = matches;
                (
                    ToolExecutionStatus::Succeeded,
                    format!(
                        "Found {count} active problem(s) on {}'s chart.",
                        patient.mrn
                    ),
                    Vec::new(),
                )
            }
        }
        AgentTool::FollowUpAndVisitReview {
            include_reply_draft,
        } => {
            if let Some(visit) = &patient.visit {
                acc.visit_summary = Some(format!(
                    "{} ({}) — {}",
                    visit.starts_at, visit.modality, visit.reason
                ));
            }
            acc.matched_follow_ups = patient
                .follow_ups
                .iter()
                .map(|fu| {
                    let badge = match fu.standing {
                        FollowUpStanding::DueToday => "Due today",
                        FollowUpStanding::Monitoring => "Monitoring",
                        FollowUpStanding::Completed => "Completed",
                    };
                    format!("[{badge} · {}] {}", fu.next_check, fu.summary)
                })
                .collect();
            if *include_reply_draft {
                if let Some(draft) = &patient.reply_draft {
                    acc.reply_draft_summary = Some(format!(
                        "Pending clinician reply draft for [{}]: \"{}\"",
                        draft.message_record_id, draft.patient_question
                    ));
                }
            }
            if acc.matched_follow_ups.is_empty()
                && acc.visit_summary.is_none()
                && acc.reply_draft_summary.is_none()
            {
                (
                    ToolExecutionStatus::Empty,
                    "No scheduled visit or open follow-ups on this chart.".to_string(),
                    Vec::new(),
                )
            } else {
                (
                    ToolExecutionStatus::Succeeded,
                    format!(
                        "Loaded {} follow-up item(s){}{}.",
                        acc.matched_follow_ups.len(),
                        if acc.visit_summary.is_some() {
                            " + visit slot"
                        } else {
                            ""
                        },
                        if acc.reply_draft_summary.is_some() {
                            " + pending reply draft"
                        } else {
                            ""
                        }
                    ),
                    Vec::new(),
                )
            }
        }
        AgentTool::SaveWorkingNote {
            summary,
            cited_record_ids,
        } => {
            let note = WorkingNote {
                turn_index,
                summary: summary.clone(),
                cited_record_ids: cited_record_ids.clone(),
            };
            acc.working_note = Some(note);
            (
                ToolExecutionStatus::Succeeded,
                format!("Saved turn-{turn_index} working note checkpoint for follow-up turns."),
                cited_record_ids.clone(),
            )
        }
    }
}

fn collect_cited_values(rec: &ChartRecord, terms: &[String], out: &mut Vec<CitedValue>) {
    let matching: Vec<&(String, String)> = rec
        .key_values
        .iter()
        .filter(|(k, v)| terms.iter().any(|t| mentions(k, t) || mentions(v, t)))
        .collect();
    let chosen: Vec<&(String, String)> = if matching.is_empty() {
        rec.key_values.iter().take(2).collect()
    } else {
        matching
    };
    for (label, value) in chosen {
        if out.len() >= 6 {
            break;
        }
        let dup = out
            .iter()
            .any(|v| v.record_id == rec.id && v.label == *label && v.value == *value);
        if !dup {
            out.push(CitedValue {
                record_id: rec.id.clone(),
                record_title: rec.title.clone(),
                recorded_at: rec.recorded_at.clone(),
                label: label.clone(),
                value: value.clone(),
            });
        }
    }
}

fn build_working_note_summary(question: &str, acc: &RunAccumulator) -> String {
    let mut pieces = Vec::new();
    if !acc.citations.is_empty() {
        let ids: Vec<&str> = acc.citations.iter().map(|c| c.record_id.as_str()).collect();
        pieces.push(format!("cited [{}]", ids.join(", ")));
    }
    if !acc.cited_values.is_empty() {
        let vals: Vec<String> = acc
            .cited_values
            .iter()
            .take(3)
            .map(|v| format!("{}={}", v.label, v.value))
            .collect();
        pieces.push(vals.join(", "));
    }
    if !acc.matched_medications.is_empty() {
        pieces.push(format!("{} active med(s)", acc.matched_medications.len()));
    }
    if !acc.matched_problems.is_empty() {
        pieces.push(format!("{} problem(s)", acc.matched_problems.len()));
    }
    if !acc.matched_follow_ups.is_empty() {
        pieces.push(format!("{} follow-up(s)", acc.matched_follow_ups.len()));
    }
    let short_q: String = question.chars().take(64).collect();
    format!("Checked \"{short_q}\": {}", pieces.join(" · "))
}

#[allow(clippy::too_many_arguments)]
fn synthesize_answer(
    patient: &PatientChart,
    question: &str,
    audience: AgentAudience,
    terms: &[String],
    steps: &[AgentStep],
    acc: &RunAccumulator,
    prior_notes: &[WorkingNote],
    can_recap: bool,
    early_outcome: Option<HarnessOutcome>,
) -> (HarnessOutcome, bool, String, String) {
    let mut sections: Vec<String> = Vec::new();

    if !acc.read_records.is_empty() {
        let findings: Vec<String> = acc
            .read_records
            .iter()
            .map(|r| {
                format!(
                    "- {} [{}], {}, {}: {}",
                    r.title,
                    r.id,
                    r.kind.label(),
                    r.recorded_at,
                    relevant_excerpt(r, terms)
                )
            })
            .collect();
        let header = match audience {
            AgentAudience::Physician => format!(
                "{} matching record(s) in {}'s chart ({}):",
                acc.read_records.len(),
                patient.display_name,
                patient.mrn
            ),
            AgentAudience::Patient => format!(
                "From {}'s synthetic sample records (demo only, not medical advice):",
                patient.display_name
            ),
        };
        sections.push(format!("{header}\n{}", findings.join("\n")));
    }

    if !acc.matched_medications.is_empty() {
        sections.push(format!(
            "Active medications:\n{}",
            acc.matched_medications
                .iter()
                .map(|m| format!("- {m}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    if !acc.matched_problems.is_empty() {
        sections.push(format!(
            "Problem list:\n{}",
            acc.matched_problems
                .iter()
                .map(|p| format!("- {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    if acc.visit_summary.is_some()
        || !acc.matched_follow_ups.is_empty()
        || acc.reply_draft_summary.is_some()
    {
        let mut lines = Vec::new();
        if let Some(visit) = &acc.visit_summary {
            lines.push(format!("- Scheduled visit: {visit}"));
        }
        for fu in &acc.matched_follow_ups {
            lines.push(format!("- {fu}"));
        }
        if let Some(draft) = &acc.reply_draft_summary {
            lines.push(format!("- {draft}"));
        }
        sections.push(format!("Visit & follow-up status:\n{}", lines.join("\n")));
    }

    if sections.is_empty() && can_recap {
        let recap_lines: Vec<String> = prior_notes
            .iter()
            .map(|n| format!("- Turn {}: {}", n.turn_index, n.summary))
            .collect();
        sections.push(format!(
            "Verified working notes from earlier turns in this thread ({}):\n{}",
            patient.mrn,
            recap_lines.join("\n")
        ));
    }

    let checked_tools: Vec<&str> = steps.iter().map(|s| s.tool_name.as_str()).collect();
    let tools_list = if checked_tools.is_empty() {
        "none".to_string()
    } else {
        checked_tools.join(" -> ")
    };

    if let Some(early) = early_outcome {
        let grounded = !sections.is_empty();
        let prefix = match &early {
            HarnessOutcome::Stopped {
                completed_steps, ..
            } => format!(
                "Stopped after {completed_steps} step(s). Partial verified output kept below (resumable)."
            ),
            HarnessOutcome::CutOff { budget_limit } => format!(
                "Reached step budget ({budget_limit} steps). Returning verified findings gathered so far."
            ),
            HarnessOutcome::Finished | HarnessOutcome::NoMatchingEvidence => String::new(),
        };
        let body = if sections.is_empty() {
            format!("{prefix} No matching chart records were read before stopping.")
        } else {
            format!("{prefix}\n\n{}", sections.join("\n\n"))
        };
        let basis = format!(
            "Bounded agentic harness ({}) on {} [{}]; {} step(s).",
            early.label(),
            patient.mrn,
            tools_list,
            steps.len()
        );
        return (early, grounded, body, basis);
    }

    if sections.is_empty() {
        let reason = if terms.is_empty() {
            "The question has no searchable clinical terms.".to_string()
        } else {
            format!(
                "None of {}'s {} records or checked clinical lists mention: {}.",
                patient.display_name,
                patient.records.len(),
                terms.join(", ")
            )
        };
        let answer = format!(
            "No matching records in this chart for {} ({}). {reason} \
             Nothing is cited, and absence from these records is not evidence either way. \
             Try asking about a lab value, CGM metric, active medication, problem, follow-up, or message on this chart.",
            patient.display_name, patient.mrn
        );
        let basis = format!(
            "Agentic harness checked [{tools_list}] on {}; no record or clinical entry matched \"{question}\".",
            patient.mrn
        );
        return (HarnessOutcome::NoMatchingEvidence, false, answer, basis);
    }

    let cited_ids: Vec<&str> = acc.citations.iter().map(|c| c.record_id.as_str()).collect();
    let cite_note = if cited_ids.is_empty() {
        "structured chart lists".to_string()
    } else {
        format!("cited: {}", cited_ids.join(", "))
    };
    let basis = format!(
        "Agentic harness ({} step(s): {tools_list}) scoped strictly to {} ({cite_note}).",
        steps.len(),
        patient.mrn
    );
    (HarnessOutcome::Finished, true, sections.join("\n\n"), basis)
}

/// Builds a strictly tool-grounded prompt for optional on-device LLM synthesis
/// (e.g. Android AICore / Gemini Nano) from an executed [`AgentTurn`].
#[must_use]
pub fn build_harness_llm_prompt(patient: &PatientChart, turn: &AgentTurn) -> String {
    let mut prompt = String::with_capacity(2400);
    prompt.push_str(&format!(
        "You are a careful, concise on-device clinical demo assistant speaking to a {}.\n\
         Rules:\n\
         - Synthesize ONLY from the verified tool observations and verbatim excerpts below for {} ({}).\n\
         - Keep it to 3-5 clear sentences, cite record IDs/dates accurately, never invent values, and state gaps honestly.\n\n",
        turn.audience.label(),
        patient.display_name,
        patient.mrn
    ));
    prompt.push_str("Executed agent tool steps:\n");
    for step in &turn.steps {
        prompt.push_str(&format!(
            "- Step {} [{} | {}]: {}\n",
            step.index,
            step.tool_name,
            step.status.label(),
            step.observation_summary
        ));
    }
    if !turn.cited_values.is_empty() {
        prompt.push_str("\nExtracted clinical values:\n");
        for val in &turn.cited_values {
            prompt.push_str(&format!(
                "- {} ({}, {}): {} = {}\n",
                val.record_title, val.record_id, val.recorded_at, val.label, val.value
            ));
        }
    }
    if !turn.citations.is_empty() {
        prompt.push_str("\nVerbatim cited excerpts:\n");
        for cite in &turn.citations {
            prompt.push_str(&format!(
                "- [{} | {} | {}] {}\n",
                cite.record_id, cite.title, cite.recorded_at, cite.excerpt
            ));
        }
    }
    prompt.push_str(&format!(
        "\nBaseline verified answer:\n{}\n\nQuestion: {}\nGrounded answer:",
        turn.answer, turn.question
    ));
    prompt
}

// ---------------------------------------------------------------------------
// Live JSON Tool-Calling Interface (Ungate / BYOK OpenAI & Anthropic Engines)
// ---------------------------------------------------------------------------

/// Mutable execution context passed to [`execute_tool_call_json`] for live
/// client-side tool-calling loops (Ungate, OpenAI, Anthropic, Gemini, Ollama).
pub struct ToolExecutionContext<'a> {
    pub audience: AgentAudience,
    pub active_patient: &'a PatientChart,
    pub panel: &'a [PatientChart],
    pub allergies_by_patient: &'a HashMap<String, Vec<AllergyEntry>>,
    pub care_tasks: &'a mut Vec<CareTask>,
    pub visit_questions: &'a mut Vec<String>,
    pub prepared_reply_drafts: &'a mut HashMap<String, String>,
    pub allow_part2_in_ai: bool,
    pub panel_wide_scope: bool,
}

/// Complete outcome of executing one JSON tool call against local workspace state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallOutcome {
    pub step: AgentStep,
    pub result_json: Value,
    pub citations: Vec<ChatCitation>,
    pub cited_values: Vec<CitedValue>,
    pub working_note: Option<WorkingNote>,
    pub mutated_tasks: bool,
    pub mutated_visit_questions: bool,
    pub mutated_reply_drafts: bool,
}

/// Hard 42 CFR Part 2 fail-closed gate for AI tool outputs.
///
/// - `StandardHipaa` is always permitted.
/// - `Part2Sud` is permitted ONLY when `allow_part2_in_ai == true`.
/// - `Part2SudCounselingNotes` (42 CFR § 2.31(b)) remains withheld from AI
///   tools even when general `allow_part2_in_ai == true`.
const fn confidentiality_permitted_for_ai(
    conf: ConfidentialityClass,
    allow_part2_in_ai: bool,
) -> bool {
    match conf {
        ConfidentialityClass::StandardHipaa => true,
        ConfidentialityClass::Part2Sud => allow_part2_in_ai,
        ConfidentialityClass::Part2SudCounselingNotes => false,
    }
}

const fn urgency_rank(urgency: Urgency) -> u8 {
    match urgency {
        Urgency::High => 0,
        Urgency::Moderate => 1,
        Urgency::Routine => 2,
    }
}

fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let needle = needle.trim();
    if needle.is_empty() {
        return false;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn parse_record_kind(raw: &str) -> Option<RecordKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "lab_result" | "lab" => Some(RecordKind::LabResult),
        "progress_note" | "note" => Some(RecordKind::ProgressNote),
        "cgm_summary" | "cgm" => Some(RecordKind::CgmSummary),
        "patient_message" | "message" => Some(RecordKind::PatientMessage),
        "imaging" => Some(RecordKind::Imaging),
        _ => None,
    }
}

fn refused_outcome(
    step_index: usize,
    tool_name: &str,
    tool_label: &str,
    arguments_summary: String,
    reason: String,
    part2_withheld: usize,
) -> ToolCallOutcome {
    let mut payload = json!({
        "status": "refused",
        "error": reason,
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }
    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: tool_name.to_string(),
            tool_label: tool_label.to_string(),
            arguments_summary,
            status: ToolExecutionStatus::Refused {
                reason: reason.clone(),
            },
            observation_summary: format!("Refused: {reason}"),
            record_ids: Vec::new(),
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn panel_slice<'a>(ctx: &'a ToolExecutionContext<'a>) -> &'a [PatientChart] {
    if ctx.panel.is_empty() {
        std::slice::from_ref(ctx.active_patient)
    } else {
        ctx.panel
    }
}

fn resolve_panel_patient<'a>(
    ctx: &'a ToolExecutionContext<'a>,
    patient_id: &str,
) -> Option<&'a PatientChart> {
    let trimmed = patient_id.trim();
    if trimmed.is_empty() || ctx.active_patient.id.eq_ignore_ascii_case(trimmed) {
        return Some(ctx.active_patient);
    }
    panel_slice(ctx).iter().find(|p| {
        p.id.eq_ignore_ascii_case(trimmed)
            || p.mrn.eq_ignore_ascii_case(trimmed)
            || p.display_name.eq_ignore_ascii_case(trimmed)
    })
}

/// Returns the audience-scoped tool catalog formatted for OpenAI / OpenRouter /
/// Ungate Chat Completions (`tools` array).
#[must_use]
pub fn openai_tools_json(audience: AgentAudience) -> Value {
    let items: Vec<Value> = tool_catalog(audience)
        .into_iter()
        .map(|spec| {
            json!({
                "type": "function",
                "function": {
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.parameters_schema,
                }
            })
        })
        .collect();
    Value::Array(items)
}

/// Returns the audience-scoped tool catalog formatted for the Anthropic Messages
/// API (`tools` array with `input_schema`).
#[must_use]
pub fn anthropic_tools_json(audience: AgentAudience) -> Value {
    let items: Vec<Value> = tool_catalog(audience)
        .into_iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "input_schema": spec.parameters_schema,
            })
        })
        .collect();
    Value::Array(items)
}

/// Builds a concise, safety-grounded system prompt for BYOK / Ungate agentic
/// tool-calling sessions.
#[must_use]
pub fn build_agent_system_prompt(
    audience: AgentAudience,
    active_patient: &PatientChart,
    panel_len: usize,
    allow_part2_in_ai: bool,
    panel_wide_scope: bool,
) -> String {
    let part2_rule = if allow_part2_in_ai {
        "42 CFR Part 2 status: general SUD records are opted in for this session, while separately maintained 42 CFR § 2.31(b) SUD counseling notes remain withheld from AI tools."
    } else {
        "42 CFR Part 2 status: SUD records and § 2.31(b) counseling notes are withheld by default. If a tool reports `part2_records_withheld`, note neutrally that protected records were withheld and never guess their contents."
    };

    match audience {
        AgentAudience::Patient => format!(
            "You are Curie, a warm, plain-language personal health & Health Passport guide inside a local-only workspace for {} (MRN {}).\n\
             Your job is to guide the patient coherently through assembling their Portable Health Passport, keeping medications/allergies/questions up to date, encouraging regular mental health self-diagnostics on `/mental-health` (PHQ-9, GAD-7, ASRM, ISI, safety plan) when helpful, keeping Diabetes & CGM tracking cleanly in `/clinical/diabetes`, and preparing a tailored 1-page Visit Handout for their next clinician.\n\
             Hard rules:\n\
             - Always call the provided local tools (including `passport_summary`, `medication_review`, `problem_list_review`, `task_list`, `task_schedule`, `add_visit_question`) before answering, and ground every statement strictly in tool outputs.\n\
             - Cite exact record IDs in brackets such as `[nk-cgm-01]` whenever you reference a chart record, lab, or note.\n\
             - Never invent clinical values, dates, diagnoses, or medications. If no matching evidence exists in the chart, state that honestly and suggest how to add it to the Health Passport.\n\
             - Never claim to send messages, prescriptions, referrals, or clinical orders automatically. Scheduling a care task (`task_schedule`) or adding a visit question (`add_visit_question`) saves only to the patient's local workspace.\n\
             - Keep answers clear, supportive, and informational (not medical advice); encourage confirming medication or care changes with their clinician.\n\
             - You are strictly scoped to {}'s chart only.\n\
             - {part2_rule}",
            active_patient.display_name, active_patient.mrn, active_patient.display_name
        ),
        AgentAudience::Physician => {
            let scope_note = if panel_wide_scope {
                format!(
                    "Scope: Active patient is {} (MRN {}), with panel-wide scope enabled across {} patient(s). You may use `panel_overview`, `panel_patient_lookup`, `draft_reply_prepare`, and task tools across the panel as needed.",
                    active_patient.display_name, active_patient.mrn, panel_len
                )
            } else {
                format!(
                    "Scope: Active patient is {} (MRN {}) within a {} patient panel. Focus on the active chart unless the clinician asks a panel-wide question (`panel_overview`, `panel_patient_lookup`).",
                    active_patient.display_name, active_patient.mrn, panel_len
                )
            };
            format!(
                "You are Curie, a concise, high-signal clinical workspace assistant speaking to a physician.\n\
                 {scope_note}\n\
                 Hard rules:\n\
                 - Call the provided local tools to inspect charts, medications, problems, follow-ups, tasks, or the panel before answering, and ground every clinical claim strictly in tool outputs.\n\
                 - Cite exact record IDs in brackets such as `[nk-cgm-01]` when referencing labs, notes, CGM summaries, imaging, or patient messages.\n\
                 - Never invent lab values, medications, diagnoses, dates, or patient facts. Report missing data explicitly.\n\
                 - Never claim to send patient messages, orders, prescriptions, or referrals automatically. Portal replies created with `draft_reply_prepare` are saved locally as clinician-reviewable drafts only (`sent: false`). Care tasks created with `task_schedule` are local reminders only.\n\
                 - {part2_rule}"
            )
        }
    }
}

/// Executes a single JSON tool call requested by an LLM against the local
/// patient/panel context, enforcing strict audience gating and 42 CFR Part 2
/// fail-closed filtering.
pub fn execute_tool_call_json(
    step_index: usize,
    turn_index: usize,
    tool_name: &str,
    arguments: &Value,
    ctx: &mut ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    match tool_name.trim() {
        "chart_search" => exec_json_chart_search(step_index, arguments, ctx),
        "chart_read" => exec_json_chart_read(step_index, arguments, ctx),
        "medication_review" => exec_json_medication_review(step_index, arguments, ctx),
        "problem_list_review" => exec_json_problem_list_review(step_index, arguments, ctx),
        "follow_up_review" => exec_json_follow_up_review(step_index, arguments, ctx),
        "working_note_save" => exec_json_working_note_save(step_index, turn_index, arguments),
        "task_list" => exec_json_task_list(step_index, arguments, ctx),
        "task_schedule" => exec_json_task_schedule(step_index, arguments, ctx),
        "task_complete" => exec_json_task_complete(step_index, arguments, ctx),
        "passport_summary" => exec_json_passport_summary(step_index, ctx),
        "add_visit_question" => exec_json_add_visit_question(step_index, arguments, ctx),
        "panel_overview" => exec_json_panel_overview(step_index, arguments, ctx),
        "panel_patient_lookup" => exec_json_panel_patient_lookup(step_index, arguments, ctx),
        "draft_reply_prepare" => exec_json_draft_reply_prepare(step_index, arguments, ctx),
        other => refused_outcome(
            step_index,
            other,
            "Unknown tool",
            arguments.to_string(),
            format!("Tool `{other}` is not in the clinical harness catalog."),
            0,
        ),
    }
}

fn exec_json_chart_search(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let kind_filter = arguments
        .get("kind_filter")
        .and_then(Value::as_str)
        .and_then(parse_record_kind);
    let args_summary = match kind_filter {
        Some(k) => format!("query=\"{query}\", kind={}", k.label()),
        None => format!("query=\"{query}\""),
    };

    let part2_withheld = ctx
        .active_patient
        .records
        .iter()
        .filter(|r| !confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
        .count();

    let mut terms = query_terms(query);
    if terms.is_empty() && !query.is_empty() {
        terms.push(query.to_ascii_lowercase());
    }

    if terms.is_empty() {
        let mut payload = json!({
            "patient_id": ctx.active_patient.id,
            "query": query,
            "matches": [],
            "total_matches": 0
        });
        if part2_withheld > 0 {
            payload["part2_records_withheld"] = json!(part2_withheld);
        }
        return ToolCallOutcome {
            step: AgentStep {
                index: step_index,
                tool_name: "chart_search".into(),
                tool_label: "Search patient records".into(),
                arguments_summary: args_summary,
                status: ToolExecutionStatus::Empty,
                observation_summary: "No searchable clinical terms provided.".into(),
                record_ids: Vec::new(),
            },
            result_json: payload,
            citations: Vec::new(),
            cited_values: Vec::new(),
            working_note: None,
            mutated_tasks: false,
            mutated_visit_questions: false,
            mutated_reply_drafts: false,
        };
    }

    let mut scored: Vec<(u32, &ChartRecord)> = ctx
        .active_patient
        .records
        .iter()
        .filter(|rec| confidentiality_permitted_for_ai(rec.confidentiality, ctx.allow_part2_in_ai))
        .filter(|rec| kind_filter.is_none_or(|k| rec.kind == k))
        .map(|rec| {
            let mut score: u32 = terms.iter().map(|t| term_weight(rec, t)).sum();
            if rec.id.eq_ignore_ascii_case(query) {
                score += 10;
            }
            (score, rec)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.kind.body_weight().cmp(&b.kind.body_weight()).reverse())
            .then_with(|| b.recorded_at.cmp(&a.recorded_at))
            .then_with(|| a.id.cmp(&b.id))
    });

    let top: Vec<(u32, &ChartRecord)> = scored.into_iter().take(6).collect();
    let record_ids: Vec<String> = top.iter().map(|(_, r)| r.id.clone()).collect();
    let citations: Vec<ChatCitation> = top
        .iter()
        .take(4)
        .map(|(_, r)| ChatCitation {
            record_id: r.id.clone(),
            title: r.title.clone(),
            recorded_at: r.recorded_at.clone(),
            kind: r.kind,
            excerpt: r.body.clone(),
        })
        .collect();
    let matches_json: Vec<Value> = top
        .iter()
        .map(|(score, r)| {
            json!({
                "record_id": r.id,
                "title": r.title,
                "kind": r.kind,
                "recorded_at": r.recorded_at,
                "source_label": r.source_label,
                "score": score,
                "excerpt": relevant_excerpt(r, &terms),
                "key_values": r.key_values,
            })
        })
        .collect();

    let mut payload = json!({
        "patient_id": ctx.active_patient.id,
        "patient_name": ctx.active_patient.display_name,
        "query": query,
        "total_matches": matches_json.len(),
        "matches": matches_json,
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let (status, obs) = if record_ids.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!("Searched chart for \"{query}\"; 0 permitted hits."),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Matched {} record(s): {}",
                record_ids.len(),
                record_ids.join(", ")
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "chart_search".into(),
            tool_label: "Search patient records".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids,
        },
        result_json: payload,
        citations,
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_chart_read(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let mut requested: Vec<String> = arguments
        .get("record_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    if requested.is_empty() {
        if let Some(single) = arguments
            .get("record_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            requested.push(single.to_string());
        }
    }
    let args_summary = format!("record_ids=[{}]", requested.join(", "));
    if requested.is_empty() {
        return refused_outcome(
            step_index,
            "chart_read",
            "Read cited chart records",
            args_summary,
            "Provide at least one record_id in record_ids.".into(),
            0,
        );
    }

    let allow_panel_read = ctx.audience == AgentAudience::Physician && ctx.panel_wide_scope;

    let mut read_records: Vec<Value> = Vec::new();
    let mut read_ids: Vec<String> = Vec::new();
    let mut refused_ids: Vec<String> = Vec::new();
    let mut part2_withheld = 0usize;
    let mut citations: Vec<ChatCitation> = Vec::new();
    let mut cited_values: Vec<CitedValue> = Vec::new();

    for req_id in &requested {
        let found: Option<(&PatientChart, &ChartRecord)> = ctx
            .active_patient
            .records
            .iter()
            .find(|r| r.id == *req_id)
            .map(|r| (ctx.active_patient, r))
            .or_else(|| {
                if allow_panel_read {
                    panel_slice(ctx)
                        .iter()
                        .find_map(|p| p.records.iter().find(|r| r.id == *req_id).map(|r| (p, r)))
                } else {
                    None
                }
            });

        match found {
            Some((owner, rec)) => {
                if !confidentiality_permitted_for_ai(rec.confidentiality, ctx.allow_part2_in_ai) {
                    part2_withheld += 1;
                    refused_ids.push(req_id.clone());
                    continue;
                }
                if !read_ids.contains(&rec.id) {
                    read_ids.push(rec.id.clone());
                    citations.push(ChatCitation {
                        record_id: rec.id.clone(),
                        title: rec.title.clone(),
                        recorded_at: rec.recorded_at.clone(),
                        kind: rec.kind,
                        excerpt: rec.body.clone(),
                    });
                    for (label, value) in &rec.key_values {
                        if cited_values.len() >= 12 {
                            break;
                        }
                        cited_values.push(CitedValue {
                            record_id: rec.id.clone(),
                            record_title: rec.title.clone(),
                            recorded_at: rec.recorded_at.clone(),
                            label: label.clone(),
                            value: value.clone(),
                        });
                    }
                    read_records.push(json!({
                        "record_id": rec.id,
                        "patient_id": owner.id,
                        "patient_name": owner.display_name,
                        "title": rec.title,
                        "kind": rec.kind,
                        "recorded_at": rec.recorded_at,
                        "source_label": rec.source_label,
                        "body": rec.body,
                        "key_values": rec.key_values,
                    }));
                }
            }
            None => refused_ids.push(req_id.clone()),
        }
    }

    if read_ids.is_empty() {
        let reason = if part2_withheld > 0 {
            format!(
                "Requested record(s) [{}] are protected under 42 CFR Part 2 and withheld from AI tools.",
                refused_ids.join(", ")
            )
        } else {
            format!(
                "Record ID(s) not present in permitted chart scope: {}",
                refused_ids.join(", ")
            )
        };
        return refused_outcome(
            step_index,
            "chart_read",
            "Read cited chart records",
            args_summary,
            reason,
            part2_withheld,
        );
    }

    let mut payload = json!({
        "records": read_records,
        "count": read_ids.len(),
    });
    if !refused_ids.is_empty() {
        payload["refused_ids"] = json!(refused_ids);
    }
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let obs = if refused_ids.is_empty() {
        format!(
            "Read {} verbatim record(s) and extracted {} structured value(s).",
            read_ids.len(),
            cited_values.len()
        )
    } else {
        format!(
            "Read {} record(s); withheld/refused {} ID(s).",
            read_ids.len(),
            refused_ids.len()
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "chart_read".into(),
            tool_label: "Read cited chart records".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: obs,
            record_ids: read_ids,
        },
        result_json: payload,
        citations,
        cited_values,
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_medication_review(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let filter_terms: Vec<String> = arguments
        .get("query_terms")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let args_summary = if filter_terms.is_empty() {
        "scope=all_active".to_string()
    } else {
        format!("terms=[{}]", filter_terms.join(", "))
    };

    let part2_withheld = ctx
        .active_patient
        .medications
        .iter()
        .filter(|m| !confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
        .count();

    let meds: Vec<Value> = ctx
        .active_patient
        .medications
        .iter()
        .filter(|m| confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
        .filter(|m| {
            filter_terms.is_empty()
                || filter_terms.iter().any(|t| {
                    mentions(&m.name, t)
                        || mentions(&m.dose, t)
                        || mentions(&m.indication, t)
                        || contains_ascii_ci(&m.name, t)
                        || contains_ascii_ci(&m.indication, t)
                })
        })
        .map(|m| {
            json!({
                "name": m.name,
                "dose": m.dose,
                "schedule": m.schedule,
                "indication": m.indication,
            })
        })
        .collect();

    let mut payload = json!({
        "patient_id": ctx.active_patient.id,
        "patient_name": ctx.active_patient.display_name,
        "medications": meds,
        "count": meds.len(),
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let (status, obs) = if meds.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!(
                "No permitted active medications matched on {}'s chart.",
                ctx.active_patient.mrn
            ),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Returned {} active medication(s) for {}.",
                meds.len(),
                ctx.active_patient.mrn
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "medication_review".into(),
            tool_label: "Review active medications".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids: Vec::new(),
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_problem_list_review(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let filter_terms: Vec<String> = arguments
        .get("query_terms")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let args_summary = if filter_terms.is_empty() {
        "scope=all_active".to_string()
    } else {
        format!("terms=[{}]", filter_terms.join(", "))
    };

    let part2_withheld = ctx
        .active_patient
        .problems
        .iter()
        .filter(|p| !confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
        .count();

    let problems: Vec<Value> = ctx
        .active_patient
        .problems
        .iter()
        .filter(|p| confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
        .filter(|p| {
            filter_terms.is_empty()
                || filter_terms.iter().any(|t| {
                    mentions(&p.label, t)
                        || mentions(&p.code, t)
                        || mentions(&p.status, t)
                        || contains_ascii_ci(&p.label, t)
                        || contains_ascii_ci(&p.code, t)
                })
        })
        .map(|p| {
            json!({
                "code": p.code,
                "label": p.label,
                "status": p.status,
            })
        })
        .collect();

    let mut payload = json!({
        "patient_id": ctx.active_patient.id,
        "patient_name": ctx.active_patient.display_name,
        "problems": problems,
        "count": problems.len(),
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let (status, obs) = if problems.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!(
                "No permitted active problems matched on {}'s chart.",
                ctx.active_patient.mrn
            ),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Returned {} active problem(s) for {}.",
                problems.len(),
                ctx.active_patient.mrn
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "problem_list_review".into(),
            tool_label: "Review problem list".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids: Vec::new(),
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_follow_up_review(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let requested_draft = arguments
        .get("include_reply_draft")
        .and_then(Value::as_bool)
        .unwrap_or(ctx.audience == AgentAudience::Physician);
    // Hard audience invariant: patient mode NEVER exposes clinician reply drafts.
    let include_reply_draft = ctx.audience == AgentAudience::Physician && requested_draft;
    let args_summary = if include_reply_draft {
        "scope=visit+follow_ups+reply_draft".to_string()
    } else {
        "scope=visit+follow_ups".to_string()
    };

    let visit_json = ctx.active_patient.visit.as_ref().map(|v| {
        json!({
            "starts_at": v.starts_at,
            "reason": v.reason,
            "modality": v.modality,
        })
    });
    let follow_ups_json: Vec<Value> = ctx
        .active_patient
        .follow_ups
        .iter()
        .map(|f| {
            json!({
                "id": f.id,
                "summary": f.summary,
                "standing": f.standing,
                "standing_label": f.standing.label(),
                "next_check": f.next_check,
            })
        })
        .collect();
    let reply_draft_json = if include_reply_draft {
        ctx.prepared_reply_drafts
            .get(&ctx.active_patient.id)
            .map(|prepared| {
                json!({
                    "source": "prepared_draft",
                    "proposed_reply": prepared,
                    "sent": false,
                })
            })
            .or_else(|| {
                ctx.active_patient.reply_draft.as_ref().map(|d| {
                    json!({
                        "source": "chart_draft",
                        "message_record_id": d.message_record_id,
                        "patient_question": d.patient_question,
                        "proposed_reply": d.proposed_reply,
                        "basis": d.basis,
                        "sent": false,
                    })
                })
            })
    } else {
        None
    };

    let is_empty = visit_json.is_none() && follow_ups_json.is_empty() && reply_draft_json.is_none();
    let payload = json!({
        "patient_id": ctx.active_patient.id,
        "visit": visit_json,
        "follow_ups": follow_ups_json,
        "reply_draft": reply_draft_json,
    });

    let (status, obs) = if is_empty {
        (
            ToolExecutionStatus::Empty,
            "No scheduled visit or follow-up checkpoints on this chart.".into(),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Loaded {} follow-up item(s){}{}.",
                ctx.active_patient.follow_ups.len(),
                if ctx.active_patient.visit.is_some() {
                    " + visit slot"
                } else {
                    ""
                },
                if reply_draft_json.is_some() {
                    " + pending reply draft"
                } else {
                    ""
                }
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "follow_up_review".into(),
            tool_label: "Check follow-ups & visit schedule".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids: Vec::new(),
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_working_note_save(
    step_index: usize,
    turn_index: usize,
    arguments: &Value,
) -> ToolCallOutcome {
    let summary = arguments
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let cited_record_ids: Vec<String> = arguments
        .get("cited_record_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let args_summary = format!("cited=[{}]", cited_record_ids.join(", "));
    if summary.is_empty() {
        return refused_outcome(
            step_index,
            "working_note_save",
            "Save thread working note",
            args_summary,
            "Working note summary must be non-empty.".into(),
            0,
        );
    }

    let note = WorkingNote {
        turn_index,
        summary: summary.clone(),
        cited_record_ids: cited_record_ids.clone(),
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "working_note_save".into(),
            tool_label: "Save thread working note".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!("Saved turn-{turn_index} working note checkpoint."),
            record_ids: cited_record_ids,
        },
        result_json: json!({
            "saved": true,
            "turn_index": turn_index,
            "summary": summary,
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: Some(note),
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_task_list(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let status_filter = arguments
        .get("status_filter")
        .and_then(Value::as_str)
        .unwrap_or("all")
        .trim()
        .to_ascii_lowercase();
    let requested_patient_id = arguments
        .get("patient_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let args_summary = match requested_patient_id {
        Some(pid) if ctx.audience == AgentAudience::Physician => {
            format!("status={status_filter}, patient_id={pid}")
        }
        _ => format!("status={status_filter}"),
    };

    // Enforce strict patient scoping: patient mode NEVER sees another patient's tasks.
    let scoped_tasks: Vec<&CareTask> = ctx
        .care_tasks
        .iter()
        .filter(|t| match ctx.audience {
            AgentAudience::Patient => t.patient_id == ctx.active_patient.id,
            AgentAudience::Physician => {
                if let Some(pid) = requested_patient_id {
                    t.patient_id.eq_ignore_ascii_case(pid)
                } else if ctx.panel_wide_scope {
                    true
                } else {
                    t.patient_id == ctx.active_patient.id
                }
            }
        })
        .collect();

    let open_count = scoped_tasks
        .iter()
        .filter(|t| !matches!(t.status, CareTaskStatus::Completed))
        .count();
    let completed_count = scoped_tasks
        .iter()
        .filter(|t| matches!(t.status, CareTaskStatus::Completed))
        .count();

    let filtered: Vec<Value> = scoped_tasks
        .into_iter()
        .filter(|t| match status_filter.as_str() {
            "pending" | "open" => !matches!(t.status, CareTaskStatus::Completed),
            "completed" | "done" => matches!(t.status, CareTaskStatus::Completed),
            _ => true,
        })
        .map(|t| {
            json!({
                "id": t.id,
                "patient_id": t.patient_id,
                "patient_name": t.patient_name,
                "title": t.title,
                "due_at": t.due_at,
                "category": t.category.as_str(),
                "priority": t.priority.as_str(),
                "status": t.status,
                "recurrence": t.recurrence.as_str(),
                "notes": t.notes,
                "created_by": t.created_by,
            })
        })
        .collect();

    let (status, obs) = if filtered.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!("Listed 0 care tasks matching status={status_filter}."),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Listed {} care task(s) ({open_count} open, {completed_count} completed).",
                filtered.len()
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "task_list".into(),
            tool_label: "List care tasks & reminders".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids: Vec::new(),
        },
        result_json: json!({
            "status_filter": status_filter,
            "total": filtered.len(),
            "open_count": open_count,
            "completed_count": completed_count,
            "tasks": filtered,
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_task_schedule(
    step_index: usize,
    arguments: &Value,
    ctx: &mut ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let title = arguments
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let due_at = arguments
        .get("due_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let category = arguments
        .get("category")
        .and_then(Value::as_str)
        .map(CareTaskCategory::parse_loose)
        .unwrap_or(CareTaskCategory::CareAction);
    let priority = arguments
        .get("priority")
        .and_then(Value::as_str)
        .map(CareTaskPriority::parse_loose)
        .unwrap_or(CareTaskPriority::Normal);
    let recurrence = arguments
        .get("recurrence")
        .and_then(Value::as_str)
        .map(CareTaskRecurrence::parse_loose)
        .unwrap_or(CareTaskRecurrence::Once);
    let notes = arguments
        .get("notes")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let requested_patient_id = arguments
        .get("patient_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let args_summary = format!("title=\"{title}\", due_at=\"{due_at}\"");
    if title.is_empty() {
        return refused_outcome(
            step_index,
            "task_schedule",
            "Schedule care task",
            args_summary,
            "Task `title` must be non-empty.".into(),
            0,
        );
    }
    if due_at.is_empty() {
        return refused_outcome(
            step_index,
            "task_schedule",
            "Schedule care task",
            args_summary,
            "Task `due_at` is required (e.g. YYYY-MM-DD or YYYY-MM-DD HH:MM).".into(),
            0,
        );
    }

    let (target_id, target_name) = match ctx.audience {
        AgentAudience::Patient => {
            if let Some(pid) = requested_patient_id {
                if !pid.eq_ignore_ascii_case(&ctx.active_patient.id) {
                    return refused_outcome(
                        step_index,
                        "task_schedule",
                        "Schedule care task",
                        args_summary,
                        "Patient mode cannot schedule tasks for another patient.".into(),
                        0,
                    );
                }
            }
            (
                ctx.active_patient.id.clone(),
                ctx.active_patient.display_name.clone(),
            )
        }
        AgentAudience::Physician => {
            if let Some(pid) = requested_patient_id {
                match resolve_panel_patient(ctx, pid) {
                    Some(pt) => (pt.id.clone(), pt.display_name.clone()),
                    None => {
                        return refused_outcome(
                            step_index,
                            "task_schedule",
                            "Schedule care task",
                            args_summary,
                            format!("Unknown patient_id `{pid}` in physician panel."),
                            0,
                        );
                    }
                }
            } else {
                (
                    ctx.active_patient.id.clone(),
                    ctx.active_patient.display_name.clone(),
                )
            }
        }
    };

    let mut next_num = ctx.care_tasks.len() + 1;
    let mut task_id = format!("ai-task-{target_id}-{next_num}");
    while ctx.care_tasks.iter().any(|t| t.id == task_id) {
        next_num += 1;
        task_id = format!("ai-task-{target_id}-{next_num}");
    }

    let task = CareTask {
        id: task_id.clone(),
        patient_id: target_id,
        patient_name: target_name.clone(),
        title: title.clone(),
        due_at: due_at.clone(),
        category,
        priority,
        status: CareTaskStatus::Pending,
        recurrence,
        notes,
        created_by: "ai_assistant".into(),
        linked_record_ids: Vec::new(),
    };
    let task_json = serde_json::to_value(&task).unwrap_or_else(|_| json!({ "id": task_id }));
    ctx.care_tasks.push(task);

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "task_schedule".into(),
            tool_label: "Schedule care task".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!(
                "Scheduled local care task `{task_id}` for {target_name} (due {due_at})."
            ),
            record_ids: Vec::new(),
        },
        result_json: json!({
            "scheduled": true,
            "local_only": true,
            "task": task_json,
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: true,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_task_complete(
    step_index: usize,
    arguments: &Value,
    ctx: &mut ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let task_id = arguments
        .get("task_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title_match = arguments
        .get("title_match")
        .or_else(|| arguments.get("title"))
        .or_else(|| arguments.get("query"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let args_summary = match (task_id, title_match) {
        (Some(id), _) => format!("task_id=\"{id}\""),
        (None, Some(tm)) => format!("title_match=\"{tm}\""),
        (None, None) => "empty".to_string(),
    };

    if task_id.is_none() && title_match.is_none() {
        return refused_outcome(
            step_index,
            "task_complete",
            "Complete care task",
            args_summary,
            "Provide either `task_id` or `title_match` to complete a care task.".into(),
            0,
        );
    }

    let audience = ctx.audience;
    let active_patient_id = ctx.active_patient.id.clone();

    let permitted_index = |t: &CareTask| -> bool {
        match audience {
            AgentAudience::Patient => t.patient_id == active_patient_id,
            AgentAudience::Physician => true,
        }
    };

    let found_idx = if let Some(id) = task_id {
        ctx.care_tasks
            .iter()
            .position(|t| permitted_index(t) && t.id.eq_ignore_ascii_case(id))
    } else if let Some(sub) = title_match {
        // Prefer pending tasks before already-completed ones.
        ctx.care_tasks
            .iter()
            .position(|t| {
                permitted_index(t)
                    && !matches!(t.status, CareTaskStatus::Completed)
                    && contains_ascii_ci(&t.title, sub)
            })
            .or_else(|| {
                ctx.care_tasks
                    .iter()
                    .position(|t| permitted_index(t) && contains_ascii_ci(&t.title, sub))
            })
    } else {
        None
    };

    let Some(idx) = found_idx else {
        return ToolCallOutcome {
            step: AgentStep {
                index: step_index,
                tool_name: "task_complete".into(),
                tool_label: "Complete care task".into(),
                arguments_summary: args_summary,
                status: ToolExecutionStatus::Empty,
                observation_summary: "No matching care task found in permitted scope.".into(),
                record_ids: Vec::new(),
            },
            result_json: json!({
                "completed": false,
                "message": "No matching care task found."
            }),
            citations: Vec::new(),
            cited_values: Vec::new(),
            working_note: None,
            mutated_tasks: false,
            mutated_visit_questions: false,
            mutated_reply_drafts: false,
        };
    };

    let task = &mut ctx.care_tasks[idx];
    let already_completed = matches!(task.status, CareTaskStatus::Completed);
    task.status = CareTaskStatus::Completed;
    let completed_id = task.id.clone();
    let completed_title = task.title.clone();
    let task_json = serde_json::to_value(&*task).unwrap_or_else(|_| json!({ "id": completed_id }));

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "task_complete".into(),
            tool_label: "Complete care task".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!(
                "Marked care task `{completed_id}` (\"{completed_title}\") completed."
            ),
            record_ids: Vec::new(),
        },
        result_json: json!({
            "completed": true,
            "already_completed": already_completed,
            "task": task_json,
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: !already_completed,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_passport_summary(
    step_index: usize,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let pt = ctx.active_patient;
    let raw_allergies = ctx
        .allergies_by_patient
        .get(&pt.id)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let withheld_records = pt
        .records
        .iter()
        .filter(|r| !confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
        .count();
    let withheld_meds = pt
        .medications
        .iter()
        .filter(|m| !confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
        .count();
    let withheld_problems = pt
        .problems
        .iter()
        .filter(|p| !confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
        .count();
    let withheld_allergies = raw_allergies
        .iter()
        .filter(|a| !confidentiality_permitted_for_ai(a.confidentiality, ctx.allow_part2_in_ai))
        .count();
    let part2_withheld = withheld_records + withheld_meds + withheld_problems + withheld_allergies;

    let medications: Vec<Value> = pt
        .medications
        .iter()
        .filter(|m| confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
        .map(|m| {
            json!({
                "name": m.name,
                "dose": m.dose,
                "schedule": m.schedule,
                "indication": m.indication,
            })
        })
        .collect();
    let problems: Vec<Value> = pt
        .problems
        .iter()
        .filter(|p| confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
        .map(|p| {
            json!({
                "code": p.code,
                "label": p.label,
                "status": p.status,
            })
        })
        .collect();
    let allergies: Vec<Value> = raw_allergies
        .iter()
        .filter(|a| confidentiality_permitted_for_ai(a.confidentiality, ctx.allow_part2_in_ai))
        .map(|a| {
            json!({
                "substance": a.substance,
                "reaction": a.reaction,
                "criticality": a.criticality,
            })
        })
        .collect();

    let permitted_records: Vec<&ChartRecord> = pt
        .records
        .iter()
        .filter(|r| confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
        .take(6)
        .collect();
    let record_ids: Vec<String> = permitted_records.iter().map(|r| r.id.clone()).collect();
    let recent_records: Vec<Value> = permitted_records
        .iter()
        .map(|r| {
            json!({
                "record_id": r.id,
                "title": r.title,
                "kind": r.kind,
                "recorded_at": r.recorded_at,
                "source_label": r.source_label,
                "key_values": r.key_values,
            })
        })
        .collect();

    let open_tasks: Vec<Value> = ctx
        .care_tasks
        .iter()
        .filter(|t| t.patient_id == pt.id && !matches!(t.status, CareTaskStatus::Completed))
        .map(|t| {
            json!({
                "id": t.id,
                "title": t.title,
                "due_at": t.due_at,
                "priority": t.priority.as_str(),
                "category": t.category.as_str(),
            })
        })
        .collect();

    let mut readiness_gaps: Vec<&str> = Vec::new();
    if allergies.is_empty() {
        readiness_gaps.push("Document any drug/food allergies (or confirm NKDA).");
    }
    if medications.is_empty() {
        readiness_gaps.push("Add current medications or supplements to your Health Passport.");
    }
    if ctx.audience == AgentAudience::Patient && ctx.visit_questions.is_empty() {
        readiness_gaps.push("Add 1–3 visit questions you want to cover at your next appointment.");
    }
    if open_tasks.is_empty() {
        readiness_gaps
            .push("Schedule a recurring mental health self-diagnostic or follow-up reminder.");
    }

    let mut payload = json!({
        "patient_id": pt.id,
        "display_name": pt.display_name,
        "mrn": pt.mrn,
        "birth_date": pt.birth_date,
        "primary_focus": pt.primary_focus,
        "summary": pt.summary,
        "urgency": pt.urgency,
        "medications": medications,
        "problems": problems,
        "allergies": allergies,
        "open_tasks": open_tasks,
        "recent_records": recent_records,
        "passport_readiness": {
            "has_medications": !medications.is_empty(),
            "has_allergies": !allergies.is_empty(),
            "has_records": !recent_records.is_empty(),
            "has_open_tasks": !open_tasks.is_empty(),
            "suggested_next_steps": readiness_gaps,
        },
    });
    if ctx.audience == AgentAudience::Patient {
        payload["visit_questions"] = json!(ctx.visit_questions);
    }
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "passport_summary".into(),
            tool_label: "Health Passport summary".into(),
            arguments_summary: format!("patient={}", pt.mrn),
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!(
                "Compiled Health Passport summary for {} ({} meds, {} problems, {} allergies, {} open task(s), {} record(s)).",
                pt.display_name,
                medications.len(),
                problems.len(),
                allergies.len(),
                open_tasks.len(),
                recent_records.len()
            ),
            record_ids,
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_add_visit_question(
    step_index: usize,
    arguments: &Value,
    ctx: &mut ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let question = arguments
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let args_summary = format!("question=\"{question}\"");

    if ctx.audience != AgentAudience::Patient {
        return refused_outcome(
            step_index,
            "add_visit_question",
            "Add visit prep question",
            args_summary,
            "add_visit_question is only available in patient mode.".into(),
            0,
        );
    }
    if question.is_empty() {
        return refused_outcome(
            step_index,
            "add_visit_question",
            "Add visit prep question",
            args_summary,
            "Visit question must be non-empty.".into(),
            0,
        );
    }

    let already_present = ctx
        .visit_questions
        .iter()
        .any(|q| q.trim().eq_ignore_ascii_case(&question));
    if !already_present {
        ctx.visit_questions.push(question.clone());
    }

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "add_visit_question".into(),
            tool_label: "Add visit prep question".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: if already_present {
                "Question is already on the patient's visit prep list.".into()
            } else {
                format!(
                    "Added question to visit prep list ({} total).",
                    ctx.visit_questions.len()
                )
            },
            record_ids: Vec::new(),
        },
        result_json: json!({
            "added": !already_present,
            "already_present": already_present,
            "question": question,
            "total_questions": ctx.visit_questions.len(),
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: !already_present,
        mutated_reply_drafts: false,
    }
}

fn exec_json_panel_overview(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let urgency_filter = arguments
        .get("urgency_filter")
        .and_then(Value::as_str)
        .unwrap_or("all")
        .trim()
        .to_ascii_lowercase();
    let args_summary = format!("urgency_filter={urgency_filter}");

    if ctx.audience != AgentAudience::Physician {
        return refused_outcome(
            step_index,
            "panel_overview",
            "Physician panel overview",
            args_summary,
            "panel_overview is restricted to physician mode and cannot be accessed in patient mode."
                .into(),
            0,
        );
    }

    let mut patients: Vec<&PatientChart> = panel_slice(ctx).iter().collect();
    patients.sort_by(|a, b| {
        urgency_rank(a.urgency)
            .cmp(&urgency_rank(b.urgency))
            .then_with(|| {
                let va = a.visit.as_ref().map_or("99:99", |v| v.starts_at.as_str());
                let vb = b.visit.as_ref().map_or("99:99", |v| v.starts_at.as_str());
                va.cmp(vb)
            })
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let mut part2_withheld = 0usize;
    let mut rows: Vec<Value> = Vec::new();
    for pt in patients {
        let matches_urgency = match urgency_filter.as_str() {
            "high" | "priority" => pt.urgency == Urgency::High,
            "moderate" | "follow_up" => pt.urgency == Urgency::Moderate,
            "routine" => pt.urgency == Urgency::Routine,
            _ => true,
        };
        if !matches_urgency {
            continue;
        }
        let permitted_rec_count = pt
            .records
            .iter()
            .filter(|r| confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
            .count();
        part2_withheld += pt.records.len().saturating_sub(permitted_rec_count);

        let open_follow_ups: Vec<Value> = pt
            .follow_ups
            .iter()
            .filter(|f| f.standing != FollowUpStanding::Completed)
            .map(|f| {
                json!({
                    "id": f.id,
                    "summary": f.summary,
                    "standing": f.standing,
                    "next_check": f.next_check,
                })
            })
            .collect();
        let open_tasks_count = ctx
            .care_tasks
            .iter()
            .filter(|t| t.patient_id == pt.id && !matches!(t.status, CareTaskStatus::Completed))
            .count();
        let has_pending_reply_draft =
            pt.reply_draft.is_some() || ctx.prepared_reply_drafts.contains_key(&pt.id);

        rows.push(json!({
            "patient_id": pt.id,
            "display_name": pt.display_name,
            "mrn": pt.mrn,
            "urgency": pt.urgency,
            "urgency_label": pt.urgency.label(),
            "primary_focus": pt.primary_focus,
            "summary": pt.summary,
            "visit": pt.visit.as_ref().map(|v| json!({
                "starts_at": v.starts_at,
                "modality": v.modality,
                "reason": v.reason,
            })),
            "open_follow_ups": open_follow_ups,
            "has_pending_reply_draft": has_pending_reply_draft,
            "open_tasks_count": open_tasks_count,
            "record_count": permitted_rec_count,
        }));
    }

    let mut payload = json!({
        "urgency_filter": urgency_filter,
        "patient_count": rows.len(),
        "patients": rows,
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let (status, obs) = if rows.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!("No panel patients matched urgency_filter={urgency_filter}."),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Summarized {} patient(s) across physician panel (urgency={urgency_filter}).",
                rows.len()
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "panel_overview".into(),
            tool_label: "Physician panel overview".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids: Vec::new(),
        },
        result_json: payload,
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_panel_patient_lookup(
    step_index: usize,
    arguments: &Value,
    ctx: &ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let args_summary = format!("query=\"{query}\"");

    if ctx.audience != AgentAudience::Physician {
        return refused_outcome(
            step_index,
            "panel_patient_lookup",
            "Search across patient panel",
            args_summary,
            "panel_patient_lookup is restricted to physician mode and cannot be accessed in patient mode."
                .into(),
            0,
        );
    }

    let mut terms = query_terms(query);
    if terms.is_empty() && !query.is_empty() {
        terms.push(query.to_ascii_lowercase());
    }

    if query.is_empty() || terms.is_empty() {
        return ToolCallOutcome {
            step: AgentStep {
                index: step_index,
                tool_name: "panel_patient_lookup".into(),
                tool_label: "Search across patient panel".into(),
                arguments_summary: args_summary,
                status: ToolExecutionStatus::Empty,
                observation_summary: "Empty panel lookup query.".into(),
                record_ids: Vec::new(),
            },
            result_json: json!({
                "query": query,
                "matches": [],
                "total_matches": 0
            }),
            citations: Vec::new(),
            cited_values: Vec::new(),
            working_note: None,
            mutated_tasks: false,
            mutated_visit_questions: false,
            mutated_reply_drafts: false,
        };
    }

    let mut part2_withheld = 0usize;
    let mut matched_patients: Vec<Value> = Vec::new();
    let mut record_ids: Vec<String> = Vec::new();
    let mut citations: Vec<ChatCitation> = Vec::new();

    for pt in panel_slice(ctx) {
        let raw_allergies = ctx
            .allergies_by_patient
            .get(&pt.id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        part2_withheld += pt
            .records
            .iter()
            .filter(|r| !confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
            .count();
        part2_withheld += pt
            .medications
            .iter()
            .filter(|m| !confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
            .count();
        part2_withheld += pt
            .problems
            .iter()
            .filter(|p| !confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
            .count();
        part2_withheld += raw_allergies
            .iter()
            .filter(|a| !confidentiality_permitted_for_ai(a.confidentiality, ctx.allow_part2_in_ai))
            .count();

        let mut matched_reasons: Vec<String> = Vec::new();
        if contains_ascii_ci(&pt.display_name, query)
            || contains_ascii_ci(&pt.mrn, query)
            || contains_ascii_ci(&pt.id, query)
            || terms
                .iter()
                .any(|t| mentions(&pt.display_name, t) || mentions(&pt.mrn, t))
        {
            matched_reasons.push("demographics".into());
        }
        if contains_ascii_ci(&pt.primary_focus, query)
            || terms
                .iter()
                .any(|t| mentions(&pt.primary_focus, t) || mentions(&pt.summary, t))
        {
            matched_reasons.push("clinical_summary".into());
        }

        let matched_problems: Vec<String> = pt
            .problems
            .iter()
            .filter(|p| confidentiality_permitted_for_ai(p.confidentiality, ctx.allow_part2_in_ai))
            .filter(|p| {
                contains_ascii_ci(&p.label, query)
                    || contains_ascii_ci(&p.code, query)
                    || terms
                        .iter()
                        .any(|t| mentions(&p.label, t) || mentions(&p.code, t))
            })
            .map(|p| format!("{} [{}]", p.label, p.code))
            .collect();
        if !matched_problems.is_empty() {
            matched_reasons.push("problem_list".into());
        }

        let matched_meds: Vec<String> = pt
            .medications
            .iter()
            .filter(|m| confidentiality_permitted_for_ai(m.confidentiality, ctx.allow_part2_in_ai))
            .filter(|m| {
                contains_ascii_ci(&m.name, query)
                    || contains_ascii_ci(&m.indication, query)
                    || terms
                        .iter()
                        .any(|t| mentions(&m.name, t) || mentions(&m.indication, t))
            })
            .map(|m| format!("{} {}", m.name, m.dose))
            .collect();
        if !matched_meds.is_empty() {
            matched_reasons.push("medications".into());
        }

        let matched_allergies: Vec<String> = raw_allergies
            .iter()
            .filter(|a| confidentiality_permitted_for_ai(a.confidentiality, ctx.allow_part2_in_ai))
            .filter(|a| {
                contains_ascii_ci(&a.substance, query)
                    || contains_ascii_ci(&a.reaction, query)
                    || terms
                        .iter()
                        .any(|t| mentions(&a.substance, t) || mentions(&a.reaction, t))
            })
            .map(|a| format!("{} ({})", a.substance, a.reaction))
            .collect();
        if !matched_allergies.is_empty() {
            matched_reasons.push("allergies".into());
        }

        let matched_records: Vec<&ChartRecord> = pt
            .records
            .iter()
            .filter(|r| confidentiality_permitted_for_ai(r.confidentiality, ctx.allow_part2_in_ai))
            .filter(|r| {
                r.id.eq_ignore_ascii_case(query)
                    || terms.iter().any(|t| term_weight(r, t) > 0)
                    || contains_ascii_ci(&r.title, query)
            })
            .take(4)
            .collect();
        if !matched_records.is_empty() {
            matched_reasons.push("records".into());
        }

        if matched_reasons.is_empty() {
            continue;
        }

        let matched_records_json: Vec<Value> = matched_records
            .iter()
            .map(|r| {
                if !record_ids.contains(&r.id) && record_ids.len() < 8 {
                    record_ids.push(r.id.clone());
                }
                if !citations.iter().any(|c| c.record_id == r.id) && citations.len() < 6 {
                    citations.push(ChatCitation {
                        record_id: r.id.clone(),
                        title: r.title.clone(),
                        recorded_at: r.recorded_at.clone(),
                        kind: r.kind,
                        excerpt: r.body.clone(),
                    });
                }
                json!({
                    "record_id": r.id,
                    "title": r.title,
                    "kind": r.kind,
                    "recorded_at": r.recorded_at,
                    "excerpt": relevant_excerpt(r, &terms),
                })
            })
            .collect();

        matched_patients.push(json!({
            "patient_id": pt.id,
            "display_name": pt.display_name,
            "mrn": pt.mrn,
            "urgency": pt.urgency,
            "primary_focus": pt.primary_focus,
            "matched_reasons": matched_reasons,
            "matched_problems": matched_problems,
            "matched_medications": matched_meds,
            "matched_allergies": matched_allergies,
            "matched_records": matched_records_json,
        }));
    }

    let mut payload = json!({
        "query": query,
        "total_matches": matched_patients.len(),
        "matches": matched_patients,
    });
    if part2_withheld > 0 {
        payload["part2_records_withheld"] = json!(part2_withheld);
    }

    let (status, obs) = if matched_patients.is_empty() {
        (
            ToolExecutionStatus::Empty,
            format!("Searched physician panel for \"{query}\"; 0 permitted matches."),
        )
    } else {
        (
            ToolExecutionStatus::Succeeded,
            format!(
                "Found {} matching patient(s) across physician panel for \"{query}\".",
                matched_patients.len()
            ),
        )
    };

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "panel_patient_lookup".into(),
            tool_label: "Search across patient panel".into(),
            arguments_summary: args_summary,
            status,
            observation_summary: obs,
            record_ids,
        },
        result_json: payload,
        citations,
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: false,
    }
}

fn exec_json_draft_reply_prepare(
    step_index: usize,
    arguments: &Value,
    ctx: &mut ToolExecutionContext<'_>,
) -> ToolCallOutcome {
    let raw_patient_id = arguments
        .get("patient_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let proposed_reply = arguments
        .get("proposed_reply")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let basis = arguments
        .get("basis")
        .and_then(Value::as_str)
        .unwrap_or("Grounded in reviewed chart records.")
        .trim()
        .to_string();
    let args_summary = format!(
        "patient_id=\"{}\"",
        if raw_patient_id.is_empty() {
            ctx.active_patient.id.as_str()
        } else {
            raw_patient_id
        }
    );

    if ctx.audience != AgentAudience::Physician {
        return refused_outcome(
            step_index,
            "draft_reply_prepare",
            "Prepare portal reply draft",
            args_summary,
            "draft_reply_prepare is restricted to physician mode and cannot be accessed in patient mode."
                .into(),
            0,
        );
    }

    if proposed_reply.is_empty() {
        return refused_outcome(
            step_index,
            "draft_reply_prepare",
            "Prepare portal reply draft",
            args_summary,
            "proposed_reply must be non-empty.".into(),
            0,
        );
    }

    let Some(target) = resolve_panel_patient(ctx, raw_patient_id) else {
        return refused_outcome(
            step_index,
            "draft_reply_prepare",
            "Prepare portal reply draft",
            args_summary,
            format!("Unknown patient_id `{raw_patient_id}` in physician panel."),
            0,
        );
    };
    let target_id = target.id.clone();
    let target_name = target.display_name.clone();
    let target_mrn = target.mrn.clone();

    ctx.prepared_reply_drafts
        .insert(target_id.clone(), proposed_reply.clone());

    ToolCallOutcome {
        step: AgentStep {
            index: step_index,
            tool_name: "draft_reply_prepare".into(),
            tool_label: "Prepare portal reply draft".into(),
            arguments_summary: args_summary,
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!(
                "Prepared local clinician-reviewable reply draft for {target_name} ({target_mrn}); not sent."
            ),
            record_ids: Vec::new(),
        },
        result_json: json!({
            "status": "saved_for_clinician_review",
            "sent": false,
            "requires_clinician_review": true,
            "patient_id": target_id,
            "patient_name": target_name,
            "mrn": target_mrn,
            "proposed_reply": proposed_reply,
            "basis": basis,
            "notice": "Draft saved locally for clinician review. Nothing was sent to the patient.",
        }),
        citations: Vec::new(),
        cited_values: Vec::new(),
        working_note: None,
        mutated_tasks: false,
        mutated_visit_questions: false,
        mutated_reply_drafts: true,
    }
}

/// Returns `true` when a patient prompt asks the chat harness to guide them
/// through building, auditing, or exporting their Portable Health Passport or
/// setting up regular mental health self-diagnostics.
#[must_use]
pub fn is_passport_guide_prompt(question: &str) -> bool {
    let lower = question.trim().to_ascii_lowercase();
    [
        "passport",
        "handout",
        "what's missing",
        "whats missing",
        "guide me",
        "self-diagnostic",
        "self diagnostic",
        "check-in cadence",
        "mental health check",
        "prepare for my visit",
        "prepare a handout",
        "ready for my visit",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

/// Builds a grounded, step-by-step Health Passport guidance [`AgentTurn`] in
/// 100% offline deterministic mode so patients always receive an interactive
/// readiness audit, concrete missing-item checklist, visit-preset advice, and
/// self-diagnostic cadence guidance even without connecting a cloud LLM.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_patient_passport_guide_turn(
    patient: &PatientChart,
    allergies: &[AllergyEntry],
    visit_questions: &[String],
    things_to_know: &[String],
    care_tasks: &[CareTask],
    has_diabetes_summary: bool,
    has_mental_health_summary: bool,
    question: &str,
    turn_index: usize,
) -> AgentTurn {
    let med_count = patient
        .medications
        .iter()
        .filter(|m| !m.confidentiality.is_part2_sud())
        .count();
    let problem_count = patient
        .problems
        .iter()
        .filter(|p| !p.confidentiality.is_part2_sud())
        .count();
    let allergy_count = allergies
        .iter()
        .filter(|a| !a.confidentiality.is_part2_sud())
        .count();
    let record_count = patient
        .records
        .iter()
        .filter(|r| !r.confidentiality.is_part2_sud())
        .count();
    let open_tasks = care_tasks
        .iter()
        .filter(|t| t.patient_id == patient.id && !matches!(t.status, CareTaskStatus::Completed))
        .count();

    let checklist = [
        format!("- Medications & conditions: {med_count} active medication(s), {problem_count} focus area(s), {allergy_count} documented allergy/intolerance(s)."),
        format!("- Selected records ready to share: {record_count} standard chart record(s) (Private Notes and extra-protected substance-use records stay hidden by default)."),
        format!(
            "- Visit questions & key context: {} visit question(s), {} \"Things to Know Up Front\" bullet(s).",
            visit_questions.len(),
            things_to_know.len()
        ),
        format!(
            "- Optional specialized panels (kept separate unless you choose to include them): Diabetes Panel {}, Mental Health Self-Diagnostics {}.",
            if has_diabetes_summary { "ready to attach" } else { "not attached yet (/clinical/diabetes)" },
            if has_mental_health_summary { "ready to attach" } else { "not attached yet (/mental-health)" }
        ),
        format!("- Care reminders: {open_tasks} open reminder(s) tracked locally."),
    ];

    let mut next_steps: Vec<&str> = Vec::new();
    if visit_questions.is_empty() {
        next_steps.push("Add 1–3 questions you want to ask at your upcoming visit.");
    }
    if things_to_know.is_empty() {
        next_steps.push("Add a \"Things I'm tired of explaining\" note so your next clinician sees key context immediately.");
    }
    if !has_mental_health_summary {
        next_steps.push("Take a quick mood, anxiety, energy, or sleep check-in (PHQ-9, GAD-7, ASRM, or ISI) on /mental-health and turn on gentle reminders if you track mental health.");
    }
    if !has_diabetes_summary {
        next_steps.push("If you wear a blood sugar sensor (CGM) or track your 3-month lab average (HbA1c) / insulin, open /clinical/diabetes to attach a Diabetes Panel summary for Endocrinology or Primary Care.");
    }
    next_steps.push("Choose your clinician preset below (New Primary Care, Endocrinology, Psychiatrist, Therapist, or Emergency Card) and print or download your 1-page Waiting-Room Handout.");

    let mut answer = format!(
        "Here is your live Health Passport readiness guide for {}:\n\n{}\n\nSuggested next steps:\n",
        patient.display_name,
        checklist.join("\n")
    );
    for (i, step) in next_steps.iter().enumerate() {
        answer.push_str(&format!("{}. {step}\n", i + 1));
    }

    let citations: Vec<ChatCitation> = patient
        .records
        .iter()
        .filter(|r| !r.confidentiality.is_part2_sud())
        .take(2)
        .map(|r| ChatCitation {
            record_id: r.id.clone(),
            title: r.title.clone(),
            recorded_at: r.recorded_at.clone(),
            kind: r.kind,
            excerpt: r.body.clone(),
        })
        .collect();
    let cited_ids: Vec<String> = citations.iter().map(|c| c.record_id.clone()).collect();

    AgentTurn {
        run_id: format!("passport-guide-{}-t{}", patient.id, turn_index.max(1)),
        turn_index,
        patient_id: patient.id.clone(),
        audience: AgentAudience::Patient,
        question: question.trim().to_string(),
        outcome: HarnessOutcome::Finished,
        grounded: true,
        answer: answer.trim().to_string(),
        basis: "Grounded offline Health Passport readiness guide (zero network calls; Private Notes & 42 CFR Part 2 excluded).".into(),
        engine_label: "Built-in Offline Passport Guide".into(),
        citations,
        cited_values: Vec::new(),
        steps: vec![AgentStep {
            index: 1,
            tool_name: "passport_summary".into(),
            tool_label: "Health Passport readiness audit".into(),
            arguments_summary: format!("patient={}", patient.mrn),
            status: ToolExecutionStatus::Succeeded,
            observation_summary: format!(
                "Audited Passport readiness: {med_count} meds, {allergy_count} allergies, {record_count} records, {} questions, {open_tasks} open task(s).",
                visit_questions.len()
            ),
            record_ids: cited_ids.clone(),
        }],
        working_note: Some(WorkingNote {
            turn_index,
            summary: format!(
                "Reviewed Health Passport readiness ({med_count} meds, {record_count} records, {} next steps).",
                next_steps.len()
            ),
            cited_record_ids: cited_ids,
        }),
        budget: RunBudget::default(),
        events: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_patient;

    #[test]
    fn physician_run_executes_multi_step_tools_and_extracts_cited_values() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let turn = run_agent_turn(
            &nadia,
            "What is her latest HbA1c, CGM TIR, and active medications?",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions::default(),
        );
        assert_eq!(turn.outcome, HarnessOutcome::Finished);
        assert!(turn.grounded);
        assert!(turn.steps.len() >= 3, "expected search + read + med review");
        assert!(turn.steps.iter().any(|s| s.tool_name == "chart_search"));
        assert!(turn.steps.iter().any(|s| s.tool_name == "chart_read"));
        assert!(turn
            .steps
            .iter()
            .any(|s| s.tool_name == "medication_review"));
        assert!(turn
            .steps
            .iter()
            .any(|s| s.tool_name == "working_note_save"));
        assert!(!turn.citations.is_empty());
        assert!(!turn.cited_values.is_empty());
        assert!(turn.working_note.is_some());
        assert!(turn.answer.contains("6.7%"));
        assert!(turn.answer.contains("Active medications:"));
        // Verify all citations remain strictly within Nadia's chart.
        for cite in &turn.citations {
            assert!(nadia.records.iter().any(|r| r.id == cite.record_id));
        }
    }

    #[test]
    fn absent_medication_and_gibberish_return_honest_no_matching_evidence() {
        let carlos = find_patient("pt-carlos-mendez").expect("carlos");
        let statin = run_agent_turn(
            &carlos,
            "Is he on a statin?",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions::default(),
        );
        assert_eq!(statin.outcome, HarnessOutcome::NoMatchingEvidence);
        assert!(!statin.grounded);
        assert!(statin.citations.is_empty());
        assert!(statin
            .steps
            .iter()
            .any(|s| s.tool_name == "medication_review" && s.status == ToolExecutionStatus::Empty));

        let david = find_patient("pt-david-okafor").expect("david");
        let stroke = run_agent_turn(
            &david,
            "Any history of stroke?",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions::default(),
        );
        assert_eq!(stroke.outcome, HarnessOutcome::NoMatchingEvidence);
        assert!(!stroke.grounded);
        assert!(stroke.citations.is_empty());
        assert!(stroke.steps.iter().any(
            |s| s.tool_name == "problem_list_review" && s.status == ToolExecutionStatus::Empty
        ));
    }

    #[test]
    fn step_budget_cutoff_and_stop_after_step_preserve_partial_work() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");

        let stopped = run_agent_turn(
            &nadia,
            "Check HbA1c, medications, and follow-ups",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions {
                budget: RunBudget::default(),
                stop_after_step: Some(2),
            },
        );
        assert_eq!(
            stopped.outcome,
            HarnessOutcome::Stopped {
                completed_steps: 2,
                resumable: true
            }
        );
        assert_eq!(stopped.steps.len(), 2);
        assert!(stopped.grounded);
        assert!(!stopped.citations.is_empty());

        let cutoff = run_agent_turn(
            &nadia,
            "Check HbA1c, medications, and follow-ups",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions {
                budget: RunBudget {
                    max_steps: 2,
                    max_tool_calls: 2,
                    max_citations: 2,
                },
                stop_after_step: None,
            },
        );
        assert_eq!(cutoff.outcome, HarnessOutcome::CutOff { budget_limit: 2 });
        assert_eq!(cutoff.steps.len(), 2);
        assert!(cutoff.answer.contains("Reached step budget"));
    }

    #[test]
    fn patient_audience_hides_clinician_reply_drafts_and_supports_thread_recap() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let mut thread = AgentThread::new(&nadia.id, AgentAudience::Patient);

        let t1 = run_agent_turn(
            &nadia,
            "What is my upcoming visit and follow-up plan?",
            AgentAudience::Patient,
            thread.next_turn_index(),
            &thread.working_notes,
            AgentRunOptions::default(),
        );
        assert_eq!(t1.outcome, HarnessOutcome::Finished);
        assert!(!t1.answer.contains("Pending clinician reply draft"));
        assert!(t1.working_note.is_some());
        thread.record_turn(t1);

        let t2 = run_agent_turn(
            &nadia,
            "Recap what we checked earlier",
            AgentAudience::Patient,
            thread.next_turn_index(),
            &thread.working_notes,
            AgentRunOptions::default(),
        );
        assert_eq!(t2.outcome, HarnessOutcome::Finished);
        assert!(t2.grounded);
        assert!(t2.answer.contains("Verified working notes"));
    }

    #[test]
    fn sse_event_formatting_preserves_order_and_json_frames() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let turn = run_agent_turn(
            &nadia,
            "What is her potassium?",
            AgentAudience::Physician,
            1,
            &[],
            AgentRunOptions::default(),
        );
        let sse = format_sse_events(&turn.events);
        assert!(sse.contains("event: run_started\n"));
        assert!(sse.contains("event: tool_called\n"));
        assert!(sse.contains("event: tool_completed\n"));
        assert!(sse.contains("event: answer_ready\n"));
        assert!(sse.contains("event: run_finished\n"));

        let prompt = build_harness_llm_prompt(&nadia, &turn);
        assert!(prompt.contains("chart_search"));
        assert!(prompt.contains("nk-lab-02"));
    }

    #[test]
    fn tool_catalog_and_wire_schemas_are_valid_for_both_audiences() {
        let physician_catalog = tool_catalog(AgentAudience::Physician);
        let patient_catalog = tool_catalog(AgentAudience::Patient);
        assert_eq!(physician_catalog.len(), 13);
        assert_eq!(patient_catalog.len(), 11);

        for spec in physician_catalog.iter().chain(patient_catalog.iter()) {
            assert_eq!(spec.parameters_schema["type"], "object");
            assert!(spec.parameters_schema["properties"].is_object());
        }

        // Patient catalog must include add_visit_question and exclude physician-only tools.
        assert!(patient_catalog
            .iter()
            .any(|t| t.name == "add_visit_question"));
        for phys_only in [
            "panel_overview",
            "panel_patient_lookup",
            "draft_reply_prepare",
        ] {
            assert!(physician_catalog.iter().any(|t| t.name == phys_only));
            assert!(!patient_catalog.iter().any(|t| t.name == phys_only));
        }
        assert!(!physician_catalog
            .iter()
            .any(|t| t.name == "add_visit_question"));

        // Verify OpenAI and Anthropic wire formats.
        let openai_phys = openai_tools_json(AgentAudience::Physician);
        let openai_arr = openai_phys.as_array().expect("openai tools array");
        assert_eq!(openai_arr.len(), 13);
        for item in openai_arr {
            assert_eq!(item["type"], "function");
            assert!(item["function"]["name"].is_string());
            assert!(item["function"]["description"].is_string());
            assert_eq!(item["function"]["parameters"]["type"], "object");
        }

        let anthropic_pt = anthropic_tools_json(AgentAudience::Patient);
        let anthropic_arr = anthropic_pt.as_array().expect("anthropic tools array");
        assert_eq!(anthropic_arr.len(), 11);
        for item in anthropic_arr {
            assert!(item["name"].is_string());
            assert!(item["description"].is_string());
            assert_eq!(item["input_schema"]["type"], "object");
        }
    }

    #[test]
    fn execute_tool_call_json_covers_all_core_and_expanded_tools() {
        let panel = crate::synthetic_panel();
        let active = panel[0].clone();
        let mut allergies_by_patient = HashMap::new();
        for p in &panel {
            allergies_by_patient.insert(p.id.clone(), crate::default_allergies_for_patient(&p.id));
        }
        let mut care_tasks = crate::default_care_tasks_for_panel(&panel);
        let mut visit_questions = vec!["Should I bring my CGM sensor?".to_string()];
        let mut prepared_reply_drafts = HashMap::new();

        // Physician context exercising core + panel + task + reply draft tools.
        {
            let mut ctx = ToolExecutionContext {
                audience: AgentAudience::Physician,
                active_patient: &active,
                panel: &panel,
                allergies_by_patient: &allergies_by_patient,
                care_tasks: &mut care_tasks,
                visit_questions: &mut visit_questions,
                prepared_reply_drafts: &mut prepared_reply_drafts,
                allow_part2_in_ai: false,
                panel_wide_scope: true,
            };

            let search = execute_tool_call_json(
                1,
                1,
                "chart_search",
                &json!({ "query": "HbA1c" }),
                &mut ctx,
            );
            assert_eq!(search.step.status, ToolExecutionStatus::Succeeded);
            assert!(search.step.record_ids.contains(&"nk-lab-02".to_string()));

            let read = execute_tool_call_json(
                2,
                1,
                "chart_read",
                &json!({ "record_ids": ["nk-lab-02", "nk-cgm-01"] }),
                &mut ctx,
            );
            assert_eq!(read.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(read.citations.len(), 2);
            assert!(!read.cited_values.is_empty());

            let meds = execute_tool_call_json(
                3,
                1,
                "medication_review",
                &json!({ "query_terms": ["metformin"] }),
                &mut ctx,
            );
            assert_eq!(meds.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(meds.result_json["count"], 1);

            let probs = execute_tool_call_json(4, 1, "problem_list_review", &json!({}), &mut ctx);
            assert_eq!(probs.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(probs.result_json["count"], 2);

            let fu = execute_tool_call_json(
                5,
                1,
                "follow_up_review",
                &json!({ "include_reply_draft": true }),
                &mut ctx,
            );
            assert_eq!(fu.step.status, ToolExecutionStatus::Succeeded);
            assert!(fu.result_json["reply_draft"].is_object());

            let note = execute_tool_call_json(
                6,
                1,
                "working_note_save",
                &json!({ "summary": "HbA1c 6.7%, TIR 78%", "cited_record_ids": ["nk-lab-02", "nk-cgm-01"] }),
                &mut ctx,
            );
            assert_eq!(note.step.status, ToolExecutionStatus::Succeeded);
            assert!(note.working_note.is_some());

            let listed = execute_tool_call_json(
                7,
                1,
                "task_list",
                &json!({ "status_filter": "pending" }),
                &mut ctx,
            );
            assert_eq!(listed.step.status, ToolExecutionStatus::Succeeded);
            assert!(listed.result_json["total"].as_u64().unwrap_or(0) >= 2);

            let scheduled = execute_tool_call_json(
                8,
                1,
                "task_schedule",
                &json!({
                    "title": "Order fasting lipid panel",
                    "due_at": "2026-12-08",
                    "category": "lab_check",
                    "priority": "high",
                    "recurrence": "once",
                    "notes": "Confirm fasting 12h",
                    "patient_id": "pt-carlos-mendez"
                }),
                &mut ctx,
            );
            assert_eq!(scheduled.step.status, ToolExecutionStatus::Succeeded);
            assert!(scheduled.mutated_tasks);
            assert_eq!(
                scheduled.result_json["task"]["patient_id"],
                "pt-carlos-mendez"
            );
            let new_task_id = scheduled.result_json["task"]["id"]
                .as_str()
                .expect("task id")
                .to_string();

            let completed = execute_tool_call_json(
                9,
                1,
                "task_complete",
                &json!({ "task_id": new_task_id }),
                &mut ctx,
            );
            assert_eq!(completed.step.status, ToolExecutionStatus::Succeeded);
            assert!(completed.mutated_tasks);
            assert_eq!(completed.result_json["completed"], true);

            let passport = execute_tool_call_json(10, 1, "passport_summary", &json!({}), &mut ctx);
            assert_eq!(passport.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(passport.result_json["mrn"], "DM-1042");
            assert!(!passport.result_json["medications"]
                .as_array()
                .unwrap()
                .is_empty());

            let overview = execute_tool_call_json(
                11,
                1,
                "panel_overview",
                &json!({ "urgency_filter": "all" }),
                &mut ctx,
            );
            assert_eq!(overview.step.status, ToolExecutionStatus::Succeeded);
            let pts = overview.result_json["patients"].as_array().unwrap();
            assert_eq!(pts.len(), panel.len());
            assert_eq!(pts[0]["urgency"], "high");

            let lookup = execute_tool_call_json(
                12,
                1,
                "panel_patient_lookup",
                &json!({ "query": "apixaban" }),
                &mut ctx,
            );
            assert_eq!(lookup.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(
                lookup.result_json["matches"][0]["patient_id"],
                "pt-david-okafor"
            );

            let draft = execute_tool_call_json(
                13,
                1,
                "draft_reply_prepare",
                &json!({
                    "patient_id": "pt-nadia-kulkarni",
                    "proposed_reply": "Please keep metformin ER 1000 mg with dinner until our 9:30 visit.",
                    "basis": "Grounded in [nk-cgm-01] and [nk-lab-02]."
                }),
                &mut ctx,
            );
            assert_eq!(draft.step.status, ToolExecutionStatus::Succeeded);
            assert!(draft.mutated_reply_drafts);
            assert_eq!(draft.result_json["sent"], false);
            assert!(ctx.prepared_reply_drafts.contains_key("pt-nadia-kulkarni"));
        }

        // Patient context exercising add_visit_question + task_complete by title substring.
        {
            let mut pt_tasks = crate::default_care_tasks_for_patient(&active);
            let mut ctx = ToolExecutionContext {
                audience: AgentAudience::Patient,
                active_patient: &active,
                panel: &panel,
                allergies_by_patient: &allergies_by_patient,
                care_tasks: &mut pt_tasks,
                visit_questions: &mut visit_questions,
                prepared_reply_drafts: &mut prepared_reply_drafts,
                allow_part2_in_ai: false,
                panel_wide_scope: false,
            };

            let added_q = execute_tool_call_json(
                1,
                1,
                "add_visit_question",
                &json!({ "question": "Could walking after dinner lower my morning fasting glucose?" }),
                &mut ctx,
            );
            assert_eq!(added_q.step.status, ToolExecutionStatus::Succeeded);
            assert!(added_q.mutated_visit_questions);
            assert_eq!(ctx.visit_questions.len(), 2);

            let complete_by_title = execute_tool_call_json(
                2,
                1,
                "task_complete",
                &json!({ "title_match": "refill supply" }),
                &mut ctx,
            );
            assert_eq!(
                complete_by_title.step.status,
                ToolExecutionStatus::Succeeded
            );
            assert!(complete_by_title.mutated_tasks);

            // Patient follow_up_review must never expose clinician reply draft even if requested.
            let pt_fu = execute_tool_call_json(
                3,
                1,
                "follow_up_review",
                &json!({ "include_reply_draft": true }),
                &mut ctx,
            );
            assert_eq!(pt_fu.step.status, ToolExecutionStatus::Succeeded);
            assert!(pt_fu.result_json["reply_draft"].is_null());
        }
    }

    #[test]
    fn patient_mode_strictly_refuses_physician_only_tools_with_zero_panel_leak() {
        let panel = crate::synthetic_panel();
        let active = panel[0].clone();
        let allergies = HashMap::new();
        let mut tasks = crate::default_care_tasks_for_panel(&panel);
        let mut questions = Vec::new();
        let mut drafts = HashMap::new();

        let mut ctx = ToolExecutionContext {
            audience: AgentAudience::Patient,
            active_patient: &active,
            panel: &panel,
            allergies_by_patient: &allergies,
            care_tasks: &mut tasks,
            visit_questions: &mut questions,
            prepared_reply_drafts: &mut drafts,
            allow_part2_in_ai: false,
            panel_wide_scope: true, // Even if misconfigured true, Patient mode must still refuse!
        };

        for (tool_name, args) in [
            ("panel_overview", json!({ "urgency_filter": "all" })),
            ("panel_patient_lookup", json!({ "query": "Carlos" })),
            (
                "draft_reply_prepare",
                json!({
                    "patient_id": "pt-carlos-mendez",
                    "proposed_reply": "Hello",
                    "basis": "test"
                }),
            ),
        ] {
            let outcome = execute_tool_call_json(1, 1, tool_name, &args, &mut ctx);
            assert!(
                matches!(outcome.step.status, ToolExecutionStatus::Refused { .. }),
                "expected {tool_name} to be refused in Patient mode"
            );
            assert!(!outcome.mutated_reply_drafts);
            let serialized = serde_json::to_string(&outcome.result_json).unwrap();
            assert!(!serialized.contains("Carlos Mendez"));
            assert!(!serialized.contains("DM-1089"));
            assert!(!serialized.contains("David Okafor"));
        }

        // Patient mode must also refuse scheduling a task for another patient.
        let cross_task = execute_tool_call_json(
            2,
            1,
            "task_schedule",
            &json!({
                "title": "Injected task",
                "due_at": "2026-12-01",
                "patient_id": "pt-carlos-mendez"
            }),
            &mut ctx,
        );
        assert!(matches!(
            cross_task.step.status,
            ToolExecutionStatus::Refused { .. }
        ));
        assert!(!cross_task.mutated_tasks);

        // Patient task_list must only return active patient's tasks.
        let pt_task_list = execute_tool_call_json(3, 1, "task_list", &json!({}), &mut ctx);
        let serialized_tasks = serde_json::to_string(&pt_task_list.result_json).unwrap();
        assert!(!serialized_tasks.contains("pt-carlos-mendez"));
        assert!(!serialized_tasks.contains("pt-david-okafor"));
    }

    #[test]
    fn part2_fail_closed_filtering_strips_sud_and_counseling_notes_across_all_tools() {
        let mut panel = crate::synthetic_panel();
        let mut allergies_by_patient = HashMap::new();
        for p in &panel {
            allergies_by_patient.insert(p.id.clone(), crate::default_allergies_for_patient(&p.id));
        }

        // Inject Part 2 SUD record, § 2.31(b) counseling note, medication, problem, and allergy.
        panel[0].records.push(ChartRecord {
            id: "nk-part2-01".into(),
            kind: RecordKind::ProgressNote,
            title: "Outpatient SUD Recovery Intake".into(),
            recorded_at: "2026-11-19".into(),
            source_label: "Harborview Part 2 Program".into(),
            body: "Confidential naltrexone recovery intake.".into(),
            key_values: vec![("Program".into(), "SUD IOP".into())],
            confidentiality: ConfidentialityClass::Part2Sud,
        });
        panel[0].records.push(ChartRecord {
            id: "nk-part2-counsel-01".into(),
            kind: RecordKind::ProgressNote,
            title: "Separate SUD Counseling Session Reflection".into(),
            recorded_at: "2026-11-20".into(),
            source_label: "SUD Counselor".into(),
            body: "Protected 42 CFR 2.31(b) private counseling note.".into(),
            key_values: Vec::new(),
            confidentiality: ConfidentialityClass::Part2SudCounselingNotes,
        });
        panel[0].medications.push(crate::Medication {
            name: "Naltrexone".into(),
            dose: "50 mg".into(),
            schedule: "Once daily".into(),
            indication: "Alcohol use disorder".into(),
            confidentiality: ConfidentialityClass::Part2Sud,
        });
        panel[0].problems.push(crate::Problem {
            code: "F10.21".into(),
            label: "Alcohol use disorder, in remission".into(),
            status: "Active · Part 2".into(),
            confidentiality: ConfidentialityClass::Part2Sud,
        });
        allergies_by_patient
            .entry(panel[0].id.clone())
            .or_default()
            .push(AllergyEntry {
                id: "alg-part2-1".into(),
                substance: "Disulfiram".into(),
                reaction: "Severe flushing".into(),
                criticality: "High".into(),
                recorded_at: "2026-11-19".into(),
                source_label: "Part 2 Program".into(),
                confidentiality: ConfidentialityClass::Part2Sud,
            });

        let active = panel[0].clone();
        let mut tasks = Vec::new();
        let mut questions = Vec::new();
        let mut drafts = HashMap::new();

        // 1. Default fail-closed (`allow_part2_in_ai = false`): strip EVERYTHING Part 2.
        {
            let mut ctx = ToolExecutionContext {
                audience: AgentAudience::Physician,
                active_patient: &active,
                panel: &panel,
                allergies_by_patient: &allergies_by_patient,
                care_tasks: &mut tasks,
                visit_questions: &mut questions,
                prepared_reply_drafts: &mut drafts,
                allow_part2_in_ai: false,
                panel_wide_scope: true,
            };

            let search = execute_tool_call_json(
                1,
                1,
                "chart_search",
                &json!({ "query": "naltrexone counseling SUD" }),
                &mut ctx,
            );
            assert_eq!(search.step.status, ToolExecutionStatus::Empty);
            assert_eq!(search.result_json["part2_records_withheld"], 2);
            assert!(!serde_json::to_string(&search.result_json)
                .unwrap()
                .contains("nk-part2-01"));

            let read = execute_tool_call_json(
                2,
                1,
                "chart_read",
                &json!({ "record_ids": ["nk-part2-01", "nk-part2-counsel-01"] }),
                &mut ctx,
            );
            assert!(matches!(
                read.step.status,
                ToolExecutionStatus::Refused { .. }
            ));
            assert_eq!(read.result_json["part2_records_withheld"], 2);
            assert!(!serde_json::to_string(&read.result_json)
                .unwrap()
                .contains("Confidential naltrexone"));

            let meds = execute_tool_call_json(3, 1, "medication_review", &json!({}), &mut ctx);
            assert_eq!(meds.result_json["part2_records_withheld"], 1);
            assert!(!serde_json::to_string(&meds.result_json)
                .unwrap()
                .contains("Naltrexone"));

            let probs = execute_tool_call_json(4, 1, "problem_list_review", &json!({}), &mut ctx);
            assert_eq!(probs.result_json["part2_records_withheld"], 1);
            assert!(!serde_json::to_string(&probs.result_json)
                .unwrap()
                .contains("F10.21"));

            let passport = execute_tool_call_json(5, 1, "passport_summary", &json!({}), &mut ctx);
            assert_eq!(passport.result_json["part2_records_withheld"], 5);
            let passport_str = serde_json::to_string(&passport.result_json).unwrap();
            assert!(!passport_str.contains("Naltrexone"));
            assert!(!passport_str.contains("F10.21"));
            assert!(!passport_str.contains("Disulfiram"));
            assert!(!passport_str.contains("nk-part2-01"));
            assert!(!passport_str.contains("nk-part2-counsel-01"));

            let lookup = execute_tool_call_json(
                6,
                1,
                "panel_patient_lookup",
                &json!({ "query": "Naltrexone" }),
                &mut ctx,
            );
            assert_eq!(lookup.step.status, ToolExecutionStatus::Empty);
            assert_eq!(lookup.result_json["part2_records_withheld"], 5);
        }

        // 2. General Part 2 opt-in (`allow_part2_in_ai = true`): general Part 2 allowed,
        //    but 42 CFR § 2.31(b) counseling notes MUST STILL remain withheld!
        {
            let mut ctx = ToolExecutionContext {
                audience: AgentAudience::Physician,
                active_patient: &active,
                panel: &panel,
                allergies_by_patient: &allergies_by_patient,
                care_tasks: &mut tasks,
                visit_questions: &mut questions,
                prepared_reply_drafts: &mut drafts,
                allow_part2_in_ai: true,
                panel_wide_scope: true,
            };

            let read_mixed = execute_tool_call_json(
                1,
                1,
                "chart_read",
                &json!({ "record_ids": ["nk-part2-01", "nk-part2-counsel-01"] }),
                &mut ctx,
            );
            assert_eq!(read_mixed.step.status, ToolExecutionStatus::Succeeded);
            assert_eq!(read_mixed.step.record_ids, vec!["nk-part2-01"]);
            assert_eq!(read_mixed.result_json["part2_records_withheld"], 1);
            let read_str = serde_json::to_string(&read_mixed.result_json).unwrap();
            assert!(read_str.contains("nk-part2-01"));
            assert!(!read_str.contains("Protected 42 CFR 2.31(b) private counseling note"));

            let passport = execute_tool_call_json(2, 1, "passport_summary", &json!({}), &mut ctx);
            assert_eq!(passport.result_json["part2_records_withheld"], 1);
            let passport_str = serde_json::to_string(&passport.result_json).unwrap();
            assert!(passport_str.contains("Naltrexone"));
            assert!(!passport_str.contains("nk-part2-counsel-01"));
        }
    }

    #[test]
    fn build_agent_system_prompt_grounds_framing_and_safety_rules() {
        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let pt_prompt = build_agent_system_prompt(AgentAudience::Patient, &nadia, 1, false, false);
        assert!(pt_prompt.contains("Nadia Kulkarni"));
        assert!(pt_prompt.contains("[nk-cgm-01]"));
        assert!(pt_prompt.contains("not medical advice"));
        assert!(pt_prompt.contains("42 CFR Part 2"));

        let doc_prompt = build_agent_system_prompt(AgentAudience::Physician, &nadia, 4, true, true);
        assert!(doc_prompt.contains("panel-wide scope"));
        assert!(doc_prompt.contains("draft_reply_prepare"));
        assert!(doc_prompt.contains("2.31(b)"));
    }

    #[test]
    fn passport_guide_prompt_and_offline_turn_cover_readiness_and_self_diagnostics() {
        assert!(is_passport_guide_prompt(
            "Guide me through setting up my Health Passport"
        ));
        assert!(is_passport_guide_prompt(
            "Help me set up regular mental health self-diagnostics"
        ));
        assert!(is_passport_guide_prompt(
            "What is missing before my visit handout?"
        ));
        assert!(!is_passport_guide_prompt("What is my latest HbA1c?"));

        let nadia = find_patient("pt-nadia-kulkarni").expect("nadia");
        let turn = build_patient_passport_guide_turn(
            &nadia,
            &[],
            &[],
            &[],
            &[],
            false,
            false,
            "Guide me through my Health Passport",
            1,
        );
        assert_eq!(turn.outcome, HarnessOutcome::Finished);
        assert!(turn.grounded);
        assert!(turn.answer.contains("Health Passport readiness guide"));
        assert!(turn.answer.contains("/mental-health"));
        assert!(turn.answer.contains("/clinical/diabetes"));
        assert!(turn.answer.contains("Private Notes"));
        assert!(!turn.citations.is_empty());
        assert_eq!(turn.steps[0].tool_name, "passport_summary");
    }
}
