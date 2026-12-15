//! Lightweight, accessible `<InfoTip>` popover component for explaining clinical
//! acronyms, thresholds, and chart terms on hover, keyboard focus, and mobile tap.

use leptos::prelude::*;

/// Deterministic FNV-1a ID so SSR and client hydration always emit the exact same `id`.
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

/// Accessible inline clinical tooltip trigger (`?`).
///
/// Opens on mouse hover, keyboard focus, or tap/click; dismisses on mouse leave
/// (when not pinned by click/tap), blur, second tap, or `Escape`.
#[component]
pub fn InfoTip(
    /// Short term name used in `aria-label` (e.g., `"GMI"`, `"TIR"`, `"PHQ-9"`).
    term: &'static str,
    /// Plain-language explanation & threshold guidance shown inside the tooltip.
    text: &'static str,
) -> impl IntoView {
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

/// Audience-tailored term collections for [`PlainLanguageGlossary`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlossaryTopic {
    /// Patient Health Passport, portals, ROI, privacy locks, and optional AI.
    PatientCompanion,
    /// Blood sugar sensors (CGM), range percentages, risk index, and metabolic labs.
    Diabetes,
    /// Mood, anxiety, energy, sleep check-ins, safety planning, and privacy locks.
    MentalHealth,
    /// High-level overview terms for `/clinical`.
    ClinicalOverview,
}

/// One plain-language glossary entry pairing a clinical/technical term with
/// an everyday label and short explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlossaryEntry {
    pub term: &'static str,
    pub plain_label: &'static str,
    pub explanation: &'static str,
}

impl GlossaryTopic {
    /// Stable DOM attribute slug for SSR tests and analytics-free inspection.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PatientCompanion => "patient-companion",
            Self::Diabetes => "diabetes",
            Self::MentalHealth => "mental-health",
            Self::ClinicalOverview => "clinical-overview",
        }
    }

    /// Short contextual subtitle shown in the collapsed summary bar.
    #[must_use]
    pub const fn summary_hint(self) -> &'static str {
        match self {
            Self::PatientCompanion => {
                "PHI, EHR, ROI, 42 CFR Part 2, FHIR, SHL, PKCE, SHA-256 & AI terms"
            }
            Self::Diabetes => "CGM, TIR, TITR, GMI, CV%, MAGE, GRI, AGP, ATTD, HbA1c, eGFR & uACR",
            Self::MentalHealth => "PHQ-9, GAD-7, ASRM, ISI, 42 CFR Part 2, § 2.31(b) & SAMHSA",
            Self::ClinicalOverview => {
                "Zero PHI, On-Device / WASM, CGM, PHQ-9 / GAD-7 & Health Passport"
            }
        }
    }

    /// Ordered plain-English term definitions for this page.
    #[must_use]
    pub const fn entries(self) -> &'static [GlossaryEntry] {
        match self {
            Self::PatientCompanion => &[
                GlossaryEntry {
                    term: "PHI / Zero PHI",
                    plain_label: "Private Health Information",
                    explanation: "Real personal medical details (name, birth date, labs, diagnoses). Zero PHI means this demo uses fictional sample people and never uploads your real records to any server.",
                },
                GlossaryEntry {
                    term: "EHR / Doctor Portal",
                    plain_label: "Electronic Health Record",
                    explanation: "The digital chart your clinic or hospital keeps (like Epic MyChart, VA, or Medicare). Linking a portal here is read-only — this app never edits your clinic's chart.",
                },
                GlossaryEntry {
                    term: "ROI & HIM",
                    plain_label: "Request Records From a Clinic",
                    explanation: "Release of Information (ROI) is the form you send to a hospital's medical records office (Health Information Management, or HIM) to get a copy of your chart under federal law (HIPAA Right of Access, 30-day rule).",
                },
                GlossaryEntry {
                    term: "42 CFR Part 2",
                    plain_label: "Extra Privacy Lock for Substance-Use Records",
                    explanation: "A stricter U.S. federal privacy rule for substance-use treatment records. These records stay hidden from doctor handouts, Passport exports, and AI tools unless you explicitly turn them on.",
                },
                GlossaryEntry {
                    term: "42 CFR § 2.31(b)",
                    plain_label: "Extra Lock for Substance-Use Counseling Notes",
                    explanation: "Separate therapy/counseling notes from a substance-use program. Even if you share general recovery records, these notes stay hidden unless you check a second separate box.",
                },
                GlossaryEntry {
                    term: "FHIR R4 IPS · C-CDA · HL7v2",
                    plain_label: "Standard Hospital Record Files",
                    explanation: "Universal file formats hospitals and labs use when you download your records. FHIR R4 IPS is an International Patient Summary file any modern clinic system can import.",
                },
                GlossaryEntry {
                    term: "SMART on FHIR & PKCE",
                    plain_label: "Secure Read-Only Portal Sign-In",
                    explanation: "The industry-standard way to sign into your hospital portal directly on your device using a one-time security code (PKCE) — you never give your portal password to this site.",
                },
                GlossaryEntry {
                    term: "SHL (shlink:/)",
                    plain_label: "SMART Health Link",
                    explanation: "A shareable QR code or link some clinics, labs, and pharmacies provide for vaccine cards or health summaries.",
                },
                GlossaryEntry {
                    term: "SHA-256",
                    plain_label: "Tamper-Check Digital Fingerprint",
                    explanation: "A unique checksum embedded in your saved Health Passport file so reopening it automatically confirms nothing was corrupted or altered.",
                },
                GlossaryEntry {
                    term: "BYOK · Ollama · LM Studio · Ungate",
                    plain_label: "Connect Your Own AI (Optional)",
                    explanation: "Bring Your Own Key: use the free built-in offline helper with no account, or optionally connect a local AI app on your computer (Ollama, LM Studio, or Ungate) or your own AI account directly from your browser.",
                },
                GlossaryEntry {
                    term: "HIPAA BAA",
                    plain_label: "Clinic Privacy Contract for Cloud AI",
                    explanation: "Business Associate Agreement — a legal contract clinics sign with a cloud AI vendor before sending real patient data. Regular personal demos and built-in offline tools need no BAA.",
                },
                GlossaryEntry {
                    term: "On-Device / WASM",
                    plain_label: "Runs Inside Your Browser",
                    explanation: "WebAssembly (WASM) lets the health logic run privately on your own phone or computer instead of sending your notes to a remote server.",
                },
            ],
            Self::Diabetes => &[
                GlossaryEntry {
                    term: "CGM",
                    plain_label: "Wearable Blood Sugar Sensor",
                    explanation: "Continuous Glucose Monitor — a small patch sensor (such as Abbott Lingo, FreeStyle Libre, or Dexcom) that checks your blood sugar every few minutes.",
                },
                GlossaryEntry {
                    term: "TIR & TITR",
                    plain_label: "% of Time in Healthy Blood Sugar Range",
                    explanation: "Time in Range (TIR) is the percent of readings between 70–180 mg/dL (typical goal ≥70%). Time in Tight Range (TITR) tracks the narrower 70–140 mg/dL stability band.",
                },
                GlossaryEntry {
                    term: "TBR & TAR",
                    plain_label: "Time Below or Above Range",
                    explanation: "Time Below Range (TBR, under 70 mg/dL; goal under 4%) tracks low blood sugar, and Time Above Range (TAR, over 180 mg/dL) tracks high blood sugar.",
                },
                GlossaryEntry {
                    term: "GMI (est. A1c)",
                    plain_label: "Estimated Average Blood Sugar / A1c",
                    explanation: "Glucose Management Indicator estimates what a lab HbA1c test might look like based on your average sensor readings over the selected window.",
                },
                GlossaryEntry {
                    term: "HbA1c",
                    plain_label: "3-Month Average Blood Sugar Lab",
                    explanation: "A routine blood test from your doctor's lab that reflects your average blood sugar over the past 2–3 months.",
                },
                GlossaryEntry {
                    term: "CV% & MAGE",
                    plain_label: "How Steady Your Readings Stay",
                    explanation: "Coefficient of Variation (CV%, goal under 36%) and Mean Amplitude of Glycemic Excursions (MAGE) measure how big your blood sugar swings are — lower numbers mean steadier days.",
                },
                GlossaryEntry {
                    term: "GRI",
                    plain_label: "Overall Low/High Risk Score (0–100)",
                    explanation: "Glycemia Risk Index combines your low and high blood sugar exposure into one 0–100 score. Lower numbers mean calmer, lower-risk blood sugar.",
                },
                GlossaryEntry {
                    term: "AGP",
                    plain_label: "Your Typical 24-Hour Day Curve",
                    explanation: "Ambulatory Glucose Profile stacks every day onto a single midnight-to-midnight clock so you can spot repeating daily rises or dips.",
                },
                GlossaryEntry {
                    term: "ATTD & RoC",
                    plain_label: "Sustained Episodes & Speed of Change",
                    explanation: "ATTD is the clinical standard that counts a low or high episode when blood sugar stays out of range for at least 15 minutes. Rate of Change (RoC) shows how fast readings rise or drop per minute.",
                },
                GlossaryEntry {
                    term: "eGFR & uACR",
                    plain_label: "Routine Kidney Health Labs",
                    explanation: "eGFR estimates how well your kidneys filter blood, and uACR checks for small amounts of protein in urine — two standard labs doctors pair with HbA1c.",
                },
                GlossaryEntry {
                    term: "Hypoglycemia / Hyperglycemia",
                    plain_label: "Low / High Blood Sugar",
                    explanation: "Hypoglycemia means low blood sugar (under 70 mg/dL; under 54 mg/dL is urgent). Hyperglycemia means high blood sugar (over 180 mg/dL).",
                },
            ],
            Self::MentalHealth => &[
                GlossaryEntry {
                    term: "PHQ-9",
                    plain_label: "Mood & Depression Check (0–27)",
                    explanation: "A widely used 9-question check-in about mood, energy, sleep, and interest over the past 2 weeks (0–4 Minimal, 5–9 Mild, 10–14 Moderate, 15+ More Intense). Personal tracking only — not a diagnosis.",
                },
                GlossaryEntry {
                    term: "GAD-7",
                    plain_label: "Anxiety Check (0–21)",
                    explanation: "A 7-question check-in about worry, tension, and restlessness over the past 2 weeks (0–4 Minimal, 5–9 Mild, 10–14 Moderate, 15–21 Severe).",
                },
                GlossaryEntry {
                    term: "ASRM",
                    plain_label: "Elevated Energy & Mood Check (0–20)",
                    explanation: "Altman Self-Rating Mania Scale — 5 quick questions checking for unusually high energy, racing thoughts, or needing much less sleep (scores of 6 or higher are worth flagging with your care team).",
                },
                GlossaryEntry {
                    term: "ISI",
                    plain_label: "Sleep & Insomnia Check (0–28)",
                    explanation: "Insomnia Severity Index — 7 questions rating trouble falling asleep, staying asleep, or waking too early over the last 2 weeks.",
                },
                GlossaryEntry {
                    term: "42 CFR Part 2 & § 2.31(b)",
                    plain_label: "Extra Privacy Lock for Substance-Use & Counseling Notes",
                    explanation: "Stricter U.S. federal privacy rules protecting substance-use records and separate counseling notes. They stay hidden from your doctor handout unless you explicitly check their opt-in boxes.",
                },
                GlossaryEntry {
                    term: "Stanley-Brown Safety Plan",
                    plain_label: "Personal Crisis Coping Card",
                    explanation: "A simple 6-step written plan (warning signs, calming activities, trusted people, and 988 crisis contacts) you prepare while calm so it's ready during tough moments.",
                },
                GlossaryEntry {
                    term: "SAMHSA",
                    plain_label: "Public Mental Health & Recovery Directory",
                    explanation: "The U.S. Substance Abuse and Mental Health Services Administration — the public federal directory used to search local therapists, clinics, and recovery programs on-device.",
                },
                GlossaryEntry {
                    term: "CGM (Dedicated Diabetes Panel)",
                    plain_label: "Wearable Blood Sugar Sensor",
                    explanation: "Continuous Glucose Monitor. Blood sugar charts and alerts live on their own uncluttered Diabetes Panel, while your on-device mood check-ins stay linked by default so you can view combined 3D/2D trends (and unlink anytime).",
                },
            ],
            Self::ClinicalOverview => &[
                GlossaryEntry {
                    term: "Zero PHI",
                    plain_label: "No Real Personal Health Information",
                    explanation: "PHI is Protected Health Information. Every demo patient here is 100% fictional, and nothing you type is uploaded to dabney.moe servers.",
                },
                GlossaryEntry {
                    term: "On-Device / WebAssembly (WASM)",
                    plain_label: "Runs Privately in Your Browser",
                    explanation: "Chart search, summaries, and calculators execute directly on your phone or computer — no cloud account required.",
                },
                GlossaryEntry {
                    term: "CGM & HbA1c",
                    plain_label: "Wearable Blood Sugar Sensor & 3-Month Lab",
                    explanation: "A CGM is a wearable glucose sensor (like Libre or Dexcom), and HbA1c is the standard 3-month average blood sugar lab test.",
                },
                GlossaryEntry {
                    term: "PHQ-9 · GAD-7 · ASRM · ISI",
                    plain_label: "Mood, Anxiety, Energy & Sleep Check-Ins",
                    explanation: "Short, standard self-check questionnaires you can complete privately on-device and bring to a doctor or therapist.",
                },
                GlossaryEntry {
                    term: "Health Passport & FHIR",
                    plain_label: "Your Portable Visit Handout & Clinic File",
                    explanation: "A single file and 1-page waiting-room handout you own and can hand to any doctor, plus optional hospital-standard FHIR export.",
                },
            ],
        }
    }
}

/// Clean, collapsible 1-tap **"Plain-Language Terms Guide"** for everyday users.
///
/// Collapsed by default so the screen stays calm and uncluttered, while giving
/// anyone with zero medical or technical background instant plain-English
/// definitions for every acronym on the page.
#[component]
pub fn PlainLanguageGlossary(topic: GlossaryTopic) -> impl IntoView {
    let entries = topic.entries();
    let summary_hint = topic.summary_hint();

    view! {
        <details
            data-plain-language-glossary="true"
            data-glossary-topic=topic.slug()
            class="print-hide print:hidden rounded-2xl border border-cyan-400/25 bg-slate-900/65 px-4 py-3 text-slate-200 transition open:border-cyan-400/45 open:bg-slate-900/85"
        >
            <summary class="flex cursor-pointer list-none flex-wrap items-center justify-between gap-2 select-none">
                <div class="flex flex-wrap items-center gap-2">
                    <span
                        aria-hidden="true"
                        class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-cyan-400/40 bg-cyan-500/15 text-xs font-bold text-cyan-200"
                    >
                        "?"
                    </span>
                    <span class="text-sm font-semibold text-white">
                        "Plain-Language Terms Guide"
                    </span>
                    <span class="text-xs text-slate-300">
                        {format!("— {summary_hint}")}
                    </span>
                </div>
                <span class="rounded-full border border-cyan-400/35 bg-cyan-500/10 px-2.5 py-0.5 text-[11px] font-semibold text-cyan-200">
                    "Tap to expand ▾"
                </span>
            </summary>

            <div class="mt-3.5 border-t border-white/10 pt-3.5 space-y-3">
                <p class="text-xs leading-relaxed text-slate-300">
                    "New to medical or privacy acronyms? Every term below is translated into everyday language — and you can also hover or tap any "
                    <span class="inline-flex h-4 w-4 items-center justify-center rounded-full border border-white/25 bg-slate-950 text-[10px] font-bold text-cyan-200">"?"</span>
                    " icon on the page for quick help."
                </p>
                <dl class="grid gap-2.5 sm:grid-cols-2">
                    {entries
                        .iter()
                        .map(|entry| {
                            view! {
                                <div class="rounded-xl border border-white/10 bg-slate-950/70 p-3 space-y-1">
                                    <dt class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                                        <span class="font-mono text-xs font-bold text-cyan-300">
                                            {entry.term}
                                        </span>
                                        <span class="text-xs font-semibold text-white">
                                            {format!("· {}", entry.plain_label)}
                                        </span>
                                    </dt>
                                    <dd class="text-xs leading-relaxed text-slate-300">
                                        {entry.explanation}
                                    </dd>
                                </div>
                            }
                        })
                        .collect_view()}
                </dl>
            </div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::prelude::RenderHtml;

    #[test]
    fn infotip_renders_accessible_trigger_and_tooltip_role() {
        let html = view! {
            <InfoTip
                term="GMI"
                text="Glucose Management Indicator estimates lab A1C from average sensor glucose."
            />
        }
        .to_html();
        assert!(html.contains("aria-label=\"Explain GMI\""));
        assert!(html.contains("role=\"tooltip\""));
        assert!(html.contains("data-infotip-term=\"GMI\""));
        assert!(html.contains("Glucose Management Indicator"));
    }

    #[test]
    fn plain_language_glossary_renders_collapsible_guide_for_each_topic() {
        for (topic, expected_term, expected_plain) in [
            (
                GlossaryTopic::PatientCompanion,
                "42 CFR Part 2",
                "Extra Privacy Lock for Substance-Use Records",
            ),
            (
                GlossaryTopic::Diabetes,
                "CGM",
                "Wearable Blood Sugar Sensor",
            ),
            (
                GlossaryTopic::MentalHealth,
                "PHQ-9",
                "Mood &amp; Depression Check",
            ),
            (
                GlossaryTopic::ClinicalOverview,
                "Zero PHI",
                "No Real Personal Health Information",
            ),
        ] {
            let html = view! { <PlainLanguageGlossary topic=topic /> }.to_html();
            assert!(html.contains("data-plain-language-glossary=\"true\""));
            assert!(html.contains(&format!("data-glossary-topic=\"{}\"", topic.slug())));
            assert!(html.contains("Plain-Language Terms Guide"));
            assert!(html.contains(expected_term));
            assert!(html.contains(expected_plain));
            assert!(!html.contains("text-slate-500"));
        }
    }
}
