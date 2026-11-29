//! Client-side personal care tasks, follow-up reminders, and RFC 5545 `.ics`
//! calendar export for both patients and physicians.
//!
//! Tasks live strictly in local browser memory / Health Passports / Physician
//! Panel Passports — never transmitted to any Dabney.moe server.

use serde::{Deserialize, Serialize};

use crate::{FollowUpStanding, PatientChart, Urgency};

/// Clinical or personal care category for a scheduled task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CareTaskCategory {
    AppointmentPrep,
    LabCheck,
    MedicationRefill,
    FollowUpCall,
    RecordsRequest,
    #[default]
    CareAction,
}

impl CareTaskCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AppointmentPrep => "Appointment Prep",
            Self::LabCheck => "Lab / Vitals Check",
            Self::MedicationRefill => "Medication Refill",
            Self::FollowUpCall => "Follow-Up Call / Message",
            Self::RecordsRequest => "Records Request",
            Self::CareAction => "Care Action",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::AppointmentPrep => "Visit Prep",
            Self::LabCheck => "Lab Check",
            Self::MedicationRefill => "Refill",
            Self::FollowUpCall => "Follow-Up",
            Self::RecordsRequest => "Records",
            Self::CareAction => "Care",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AppointmentPrep => "appointment_prep",
            Self::LabCheck => "lab_check",
            Self::MedicationRefill => "medication_refill",
            Self::FollowUpCall => "follow_up_call",
            Self::RecordsRequest => "records_request",
            Self::CareAction => "care_action",
        }
    }

    pub const fn all() -> &'static [Self] {
        &[
            Self::AppointmentPrep,
            Self::LabCheck,
            Self::MedicationRefill,
            Self::FollowUpCall,
            Self::RecordsRequest,
            Self::CareAction,
        ]
    }

    /// Parses a model-supplied or user-supplied category string tolerantly.
    #[must_use]
    pub fn parse_loose(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        match lower.as_str() {
            "appointment_prep" | "appointment" | "visit" | "visit_prep" => Self::AppointmentPrep,
            "lab_check" | "lab" | "labs" | "vitals" | "cgm" => Self::LabCheck,
            "medication_refill" | "medication" | "med" | "meds" | "refill" | "rx" => {
                Self::MedicationRefill
            }
            "follow_up_call" | "follow_up" | "followup" | "call" | "message" => Self::FollowUpCall,
            "records_request" | "records" | "roi" | "portal" => Self::RecordsRequest,
            _ => Self::CareAction,
        }
    }
}

/// Completion standing for a scheduled care task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CareTaskStatus {
    #[default]
    Pending,
    Completed,
    Snoozed,
}

impl CareTaskStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "Open",
            Self::Completed => "Done",
            Self::Snoozed => "Snoozed",
        }
    }
}

/// Priority level for a care task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CareTaskPriority {
    High,
    #[default]
    Normal,
    Low,
}

impl CareTaskPriority {
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Normal => "Normal",
            Self::Low => "Low",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }

    #[must_use]
    pub fn parse_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high" | "urgent" | "priority" | "asap" => Self::High,
            "low" | "routine" | "minor" => Self::Low,
            _ => Self::Normal,
        }
    }
}

/// Optional recurrence cadence exported to RFC 5545 `RRULE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CareTaskRecurrence {
    #[default]
    Once,
    Daily,
    Weekly,
    Monthly,
}

impl CareTaskRecurrence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Once => "One-time",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }

    pub const fn rrule(self) -> Option<&'static str> {
        match self {
            Self::Once => None,
            Self::Daily => Some("FREQ=DAILY"),
            Self::Weekly => Some("FREQ=WEEKLY"),
            Self::Monthly => Some("FREQ=MONTHLY"),
        }
    }

    #[must_use]
    pub fn parse_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "daily" | "every_day" => Self::Daily,
            "weekly" | "every_week" => Self::Weekly,
            "monthly" | "every_month" => Self::Monthly,
            _ => Self::Once,
        }
    }
}

/// One scheduled care task or reminder attached to a patient or physician panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CareTask {
    pub id: String,
    pub patient_id: String,
    pub patient_name: String,
    pub title: String,
    /// ISO date (`YYYY-MM-DD`), ISO date+time (`YYYY-MM-DD HH:MM`), or readable label.
    pub due_at: String,
    #[serde(default)]
    pub category: CareTaskCategory,
    #[serde(default)]
    pub priority: CareTaskPriority,
    #[serde(default)]
    pub status: CareTaskStatus,
    #[serde(default)]
    pub recurrence: CareTaskRecurrence,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Origin label (`"patient"`, `"physician"`, `"ai_assistant"`, `"chart_sync"`).
    #[serde(default)]
    pub created_by: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_record_ids: Vec<String>,
}

/// Generates realistic default synthetic tasks for a single patient chart.
#[must_use]
pub fn default_care_tasks_for_patient(patient: &PatientChart) -> Vec<CareTask> {
    let mut out = Vec::new();
    if let Some(visit) = &patient.visit {
        out.push(CareTask {
            id: format!("task-{}-visit-prep", patient.id),
            patient_id: patient.id.clone(),
            patient_name: patient.display_name.clone(),
            title: format!("Bring Health Passport & questions to {}", visit.reason),
            due_at: format!("2026-11-29 {}", visit.starts_at),
            category: CareTaskCategory::AppointmentPrep,
            priority: match patient.urgency {
                Urgency::High => CareTaskPriority::High,
                Urgency::Moderate => CareTaskPriority::Normal,
                Urgency::Routine => CareTaskPriority::Low,
            },
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Once,
            notes: format!(
                "{} · review current meds ({}) before check-in.",
                visit.modality,
                patient.medications.len()
            ),
            created_by: "chart_sync".into(),
            linked_record_ids: patient
                .records
                .iter()
                .filter(|r| !r.confidentiality.is_part2_sud())
                .take(2)
                .map(|r| r.id.clone())
                .collect(),
        });
    }

    for (idx, fu) in patient.follow_ups.iter().enumerate() {
        out.push(CareTask {
            id: format!("task-{}-fu-{}", patient.id, idx + 1),
            patient_id: patient.id.clone(),
            patient_name: patient.display_name.clone(),
            title: fu.summary.clone(),
            due_at: normalize_demo_due_label(&fu.next_check),
            category: CareTaskCategory::FollowUpCall,
            priority: match fu.standing {
                FollowUpStanding::DueToday => CareTaskPriority::High,
                FollowUpStanding::Monitoring => CareTaskPriority::Normal,
                FollowUpStanding::Completed => CareTaskPriority::Low,
            },
            status: match fu.standing {
                FollowUpStanding::Completed => CareTaskStatus::Completed,
                FollowUpStanding::DueToday | FollowUpStanding::Monitoring => {
                    CareTaskStatus::Pending
                }
            },
            recurrence: CareTaskRecurrence::Once,
            notes: format!("Chart follow-up ({})", fu.next_check),
            created_by: "chart_sync".into(),
            linked_record_ids: Vec::new(),
        });
    }

    if let Some(first_med) = patient
        .medications
        .iter()
        .find(|m| !m.confidentiality.is_part2_sud())
    {
        out.push(CareTask {
            id: format!("task-{}-refill-1", patient.id),
            patient_id: patient.id.clone(),
            patient_name: patient.display_name.clone(),
            title: format!(
                "Confirm {} {} refill supply",
                first_med.name, first_med.dose
            ),
            due_at: "2026-12-05".into(),
            category: CareTaskCategory::MedicationRefill,
            priority: CareTaskPriority::Normal,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Monthly,
            notes: format!("Schedule: {}", first_med.schedule),
            created_by: "chart_sync".into(),
            linked_record_ids: Vec::new(),
        });
    }

    out
}

/// Generates realistic default panel-wide rounding & follow-up tasks for a physician panel.
#[must_use]
pub fn default_care_tasks_for_panel(panel: &[PatientChart]) -> Vec<CareTask> {
    let mut tasks = Vec::new();
    for patient in panel {
        if let Some(draft) = &patient.reply_draft {
            tasks.push(CareTask {
                id: format!("panel-task-reply-{}", patient.id),
                patient_id: patient.id.clone(),
                patient_name: patient.display_name.clone(),
                title: format!(
                    "Review & send patient portal reply ({})",
                    patient.display_name
                ),
                due_at: "2026-11-29 10:00".into(),
                category: CareTaskCategory::FollowUpCall,
                priority: match patient.urgency {
                    Urgency::High => CareTaskPriority::High,
                    Urgency::Moderate => CareTaskPriority::Normal,
                    Urgency::Routine => CareTaskPriority::Low,
                },
                status: CareTaskStatus::Pending,
                recurrence: CareTaskRecurrence::Once,
                notes: format!("Question: {}", draft.patient_question),
                created_by: "chart_sync".into(),
                linked_record_ids: vec![draft.message_record_id.clone()],
            });
        }
        for (idx, fu) in patient.follow_ups.iter().enumerate() {
            if matches!(fu.standing, FollowUpStanding::Completed) {
                continue;
            }
            tasks.push(CareTask {
                id: format!("panel-task-fu-{}-{}", patient.id, idx + 1),
                patient_id: patient.id.clone(),
                patient_name: patient.display_name.clone(),
                title: format!("{}: {}", patient.display_name, fu.summary),
                due_at: normalize_demo_due_label(&fu.next_check),
                category: CareTaskCategory::AppointmentPrep,
                priority: match fu.standing {
                    FollowUpStanding::DueToday => CareTaskPriority::High,
                    FollowUpStanding::Monitoring => CareTaskPriority::Normal,
                    FollowUpStanding::Completed => CareTaskPriority::Low,
                },
                status: CareTaskStatus::Pending,
                recurrence: CareTaskRecurrence::Once,
                notes: format!("MRN {} · {}", patient.mrn, fu.next_check),
                created_by: "chart_sync".into(),
                linked_record_ids: Vec::new(),
            });
        }
    }
    tasks
}

fn normalize_demo_due_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("Today ") {
        format!("2026-11-29 {}", rest.trim())
    } else if trimmed.eq_ignore_ascii_case("Today") {
        "2026-11-29".into()
    } else if trimmed.len() >= 10 && trimmed.as_bytes()[4] == b'-' && trimmed.as_bytes()[7] == b'-'
    {
        trimmed.to_string()
    } else {
        format!("2026-12-01 ({trimmed})")
    }
}

/// Escapes text values per RFC 5545 Section 3.3.11 (`\`, `,`, `;`, newlines).
#[must_use]
pub fn ics_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

/// Parses a due string starting with `YYYY-MM-DD` (and optional `HH:MM`) into
/// an RFC 5545 `DTSTART` property line. Falls back to `20261201` all-day date
/// so generated `.ics` files are always valid across Apple/Google/Outlook Calendar.
fn format_ics_dtstart(due_at: &str) -> String {
    let bytes = due_at.as_bytes();
    if bytes.len() >= 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        let date_part = format!("{}{}{}", &due_at[0..4], &due_at[5..7], &due_at[8..10]);
        // Check for optional HH:MM starting at index 11 (after space or 'T')
        if bytes.len() >= 16
            && (bytes[10] == b' ' || bytes[10] == b'T')
            && bytes[11..13].iter().all(u8::is_ascii_digit)
            && bytes[13] == b':'
            && bytes[14..16].iter().all(u8::is_ascii_digit)
        {
            let hour = &due_at[11..13];
            let min = &due_at[14..16];
            return format!("DTSTART:{date_part}T{hour}{min}00");
        }
        return format!("DTSTART;VALUE=DATE:{date_part}");
    }
    "DTSTART;VALUE=DATE:20261201".to_string()
}

/// Renders scheduled care tasks as a standards-compliant RFC 5545 `.ics`
/// calendar file importable into Apple Calendar, Google Calendar, or Outlook.
#[must_use]
pub fn render_care_tasks_ics(tasks: &[CareTask], calendar_name: &str) -> String {
    let mut out = String::new();
    out.push_str("BEGIN:VCALENDAR\r\n");
    out.push_str("VERSION:2.0\r\n");
    out.push_str("PRODID:-//Dabney.moe//Curie Personal Health AI//EN\r\n");
    out.push_str("CALSCALE:GREGORIAN\r\n");
    out.push_str(&format!("X-WR-CALNAME:{}\r\n", ics_escape(calendar_name)));

    let open_tasks: Vec<&CareTask> = tasks
        .iter()
        .filter(|t| !matches!(t.status, CareTaskStatus::Completed))
        .collect();
    let export_slice: Vec<&CareTask> = if open_tasks.is_empty() {
        tasks.iter().collect()
    } else {
        open_tasks
    };

    for task in export_slice {
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{}@dabney.moe\r\n", ics_escape(&task.id)));
        out.push_str("DTSTAMP:20261129T000000Z\r\n");
        out.push_str(&format!("{}\r\n", format_ics_dtstart(&task.due_at)));
        out.push_str(&format!(
            "SUMMARY:[{}] {}\r\n",
            ics_escape(task.category.short_label()),
            ics_escape(&task.title)
        ));
        let mut desc_parts = vec![
            format!("Patient: {}", task.patient_name),
            format!("Priority: {}", task.priority.label()),
            format!("Due: {}", task.due_at),
        ];
        if !task.notes.trim().is_empty() {
            desc_parts.push(format!("Notes: {}", task.notes.trim()));
        }
        if !task.linked_record_ids.is_empty() {
            desc_parts.push(format!("Records: {}", task.linked_record_ids.join(", ")));
        }
        out.push_str(&format!(
            "DESCRIPTION:{}\r\n",
            ics_escape(&desc_parts.join("\n"))
        ));
        out.push_str(&format!(
            "CATEGORIES:{}\r\n",
            ics_escape(task.category.label())
        ));
        if let Some(rrule) = task.recurrence.rrule() {
            out.push_str(&format!("RRULE:{rrule}\r\n"));
        }
        if matches!(task.status, CareTaskStatus::Completed) {
            out.push_str("STATUS:COMPLETED\r\n");
        } else {
            out.push_str("STATUS:CONFIRMED\r\n");
        }
        out.push_str("END:VEVENT\r\n");
    }

    out.push_str("END:VCALENDAR\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic_panel;

    #[test]
    fn default_patient_and_panel_tasks_populate_cleanly() {
        let panel = synthetic_panel();
        let first = &panel[0];
        let pt_tasks = default_care_tasks_for_patient(first);
        assert!(pt_tasks.len() >= 2);
        assert!(pt_tasks.iter().all(|t| t.patient_id == first.id));

        let panel_tasks = default_care_tasks_for_panel(&panel);
        assert!(panel_tasks.len() >= panel.len());
    }

    #[test]
    fn ics_export_escapes_special_chars_and_handles_datetime_and_recurrence() {
        let task = CareTask {
            id: "task-1".into(),
            patient_id: "pt-1".into(),
            patient_name: "Nadia, Kulkarni".into(),
            title: "Lab check; fasting, A1c".into(),
            due_at: "2026-12-03 08:30".into(),
            category: CareTaskCategory::LabCheck,
            priority: CareTaskPriority::High,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Monthly,
            notes: "Line 1\nLine 2\\path".into(),
            created_by: "ai_assistant".into(),
            linked_record_ids: vec!["nk-lab-02".into()],
        };
        let ics = render_care_tasks_ics(&[task], "Curie Care Tasks");
        assert!(ics.contains("BEGIN:VCALENDAR"));
        assert!(ics.contains("END:VCALENDAR"));
        assert!(ics.contains("DTSTART:20261203T083000"));
        assert!(ics.contains("RRULE:FREQ=MONTHLY"));
        assert!(ics.contains("SUMMARY:[Lab Check] Lab check\\; fasting\\, A1c"));
        assert!(ics.contains("Line 1\\nLine 2\\\\path"));
    }

    #[test]
    fn ics_export_falls_back_to_all_day_date_when_only_date_given() {
        let task = CareTask {
            id: "task-2".into(),
            patient_id: "pt-1".into(),
            patient_name: "Nadia".into(),
            title: "Refill metformin".into(),
            due_at: "2026-12-10".into(),
            category: CareTaskCategory::MedicationRefill,
            priority: CareTaskPriority::Normal,
            status: CareTaskStatus::Pending,
            recurrence: CareTaskRecurrence::Once,
            notes: String::new(),
            created_by: "patient".into(),
            linked_record_ids: Vec::new(),
        };
        let ics = render_care_tasks_ics(&[task], "My Care");
        assert!(ics.contains("DTSTART;VALUE=DATE:20261210"));
        assert!(!ics.contains("RRULE:"));
    }
}
