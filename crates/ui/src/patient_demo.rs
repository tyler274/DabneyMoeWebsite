//! Interactive zero-PHI Patient Demo page (`/clinical/patient`) and shared
//! clinical demo suite switcher.
//!
//! Runs identically in native SSR and browser/Android WebAssembly with zero
//! external servers, zero telemetry, and 100% fictional synthetic records.

use std::collections::{HashMap, HashSet};

#[cfg(any(feature = "csr", feature = "hydrate"))]
use clinical_workspace::build_harness_llm_prompt;
use clinical_workspace::{
    build_doctor_share_preview, build_patient_passport_guide_turn, default_allergies_for_patient,
    default_care_tasks_for_patient, default_patient_demo_state, default_patient_questions,
    default_roi_requests_for_patient, is_passport_guide_prompt, run_agent_turn, synthetic_panel,
    AgentAudience, AgentRunOptions, AgentThread, CareTask, ChartRecord, DemoConnectionState,
    HealthPassport, LinkedPortalConnection, PassportAudience, PatientVisitNote, RecordKind,
    RoiStatus, RunBudget, ShareDeliveryStatus, SharePacketPreview,
};
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::components::A;
use leptos_router::hooks::use_location;

#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::agent_chat::load_show_ai_traces_pref;
use crate::agent_chat::{AgentToolCatalogBar, AgentTraceToggleButton, AgenticThreadView};
#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::byok_llm::{load_byok_config, run_live_agentic_loop, LiveAgenticInput};
use crate::byok_llm::{AiProviderConnectBar, CareTasksPanel, LlmProviderConfig};
use crate::chart_citations::{
    record_anchor_id, scroll_to_record_anchor, CitationAccent, CitationBadgeLink,
};
#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::dashboard_layout::{load_layout_prefs, save_layout_prefs, STORAGE_KEY_PATIENT_LAYOUT};
use crate::dashboard_layout::{
    LayoutDensity, PatientLayoutCustomizer, PatientLayoutPrefs, PatientLayoutPreset,
    PatientSectionOrder, PatientStartTab, PatientTextScale,
};
use crate::health_bridge::LocalLlmStatusUi;
#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::health_bridge::{
    generate_local_llm, load_personal_vault, prepare_local_llm, probe_local_llm,
    probe_personal_vault, save_personal_vault, PersonalVaultSaveUi,
};
use crate::i18n::{t, use_locale, Locale, Msg};
use crate::info_tip::{GlossaryTopic, InfoTip, PlainLanguageGlossary};
use crate::local_ai_chat::LocalLlmStatusBanner;
use crate::patient_ehr::{AutomatedRoiPanel, PatientEhrPortalsPanel, PortablePassportSection};
#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::sections::open_site_or_external;
use crate::sections::{Footer, NavBar, SITE_ORIGIN};
use crate::AppShellMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatientTab {
    You,
    Portals,
    Shared,
    Roi,
}

const fn record_kind_badge_class(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::LabResult => "border-violet-400/30 bg-violet-500/15 text-violet-300",
        RecordKind::ProgressNote => "border-cyan-400/30 bg-cyan-500/15 text-cyan-300",
        RecordKind::CgmSummary => "border-emerald-400/30 bg-emerald-500/15 text-emerald-300",
        RecordKind::PatientMessage => "border-amber-400/30 bg-amber-500/15 text-amber-300",
        RecordKind::Imaging => "border-sky-400/30 bg-sky-500/15 text-sky-300",
    }
}

/// Sticky clinical suite switcher shared across `/clinical`,
/// `/clinical/patient`, `/clinical/physician`, and `/mental-health`.
#[component]
pub fn ClinicalSuiteSwitcher() -> impl IntoView {
    let location = use_location();
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let locale = use_locale();

    let is_recovery_tab = move || {
        let search = location.search.get();
        search
            .trim_start_matches('?')
            .split('&')
            .any(|pair| pair == "tab=recovery")
    };

    let is_active = move |target: &'static str| {
        let path = location.pathname.get();
        let trimmed = path.trim_end_matches('/');
        let normalized = if trimmed.is_empty() { "/" } else { trimmed };
        if target == "/clinical/patient" && app_mode == AppShellMode::ClinicalDemoApp {
            normalized == "/" || normalized == "/clinical/patient"
        } else if target == "/clinical/diabetes" {
            normalized == "/clinical/diabetes" || normalized == "/diabetes"
        } else if target == "/mental-health?tab=recovery" {
            (normalized == "/mental-health" && is_recovery_tab()) || normalized == "/tools/recovery"
        } else if target == "/mental-health" {
            normalized == "/mental-health" && !is_recovery_tab()
        } else {
            normalized == target
        }
    };

    let tab_class = move |target: &'static str| {
        if is_active(target) {
            "inline-flex min-h-[38px] shrink-0 items-center rounded-full border border-emerald-400/50 bg-emerald-500/15 px-3.5 py-1.5 text-xs font-semibold text-emerald-200 transition"
        } else {
            "inline-flex min-h-[38px] shrink-0 items-center rounded-full border border-white/10 bg-slate-950/60 px-3.5 py-1.5 text-xs font-medium text-slate-300 transition hover:border-white/25 hover:text-white"
        }
    };

    let patient_href = if app_mode == AppShellMode::ClinicalDemoApp {
        "/"
    } else {
        "/clinical/patient"
    };

    let switcher_cls = if app_mode == AppShellMode::ClinicalDemoApp {
        // In the standalone mobile app, DemoAppBottomNav handles thumb navigation on phones;
        // keep the top switcher bar on tablet/desktop viewports (`md:flex`) to prevent double-nav clutter.
        "print-hide print:hidden sticky top-[61px] z-30 hidden md:flex items-center gap-2 overflow-x-auto rounded-2xl border border-white/10 bg-slate-950/85 p-2 shadow-lg shadow-slate-950/40 backdrop-blur [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
    } else {
        "print-hide print:hidden sm:sticky sm:top-[61px] z-30 flex flex-wrap sm:flex-nowrap items-center gap-1.5 sm:gap-2 sm:overflow-x-auto rounded-2xl border border-white/10 bg-slate-950/85 p-2 shadow-lg shadow-slate-950/40 backdrop-blur [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
    };

    view! {
        <nav
            aria-label=move || t(locale.get(), Msg::SuiteAriaLabel)
            class=switcher_cls
        >
            <A
                href=patient_href
                attr:class=move || tab_class("/clinical/patient")
                attr:aria-current=move || is_active("/clinical/patient").then_some("page")
            >
                {move || t(locale.get(), Msg::SuitePatient)}
            </A>
            <A
                href="/clinical/physician"
                attr:class=move || tab_class("/clinical/physician")
                attr:aria-current=move || is_active("/clinical/physician").then_some("page")
            >
                {move || t(locale.get(), Msg::SuitePhysician)}
            </A>
            <A
                href="/clinical/diabetes"
                attr:class=move || tab_class("/clinical/diabetes")
                attr:aria-current=move || is_active("/clinical/diabetes").then_some("page")
            >
                {move || t(locale.get(), Msg::SuiteDiabetes)}
            </A>
            <A
                href="/mental-health"
                attr:class=move || tab_class("/mental-health")
                attr:aria-current=move || is_active("/mental-health").then_some("page")
            >
                {move || t(locale.get(), Msg::SuiteMentalHealth)}
            </A>
            <A
                href="/mental-health?tab=recovery"
                attr:class=move || tab_class("/mental-health?tab=recovery")
                attr:aria-current=move || is_active("/mental-health?tab=recovery").then_some("page")
            >
                {move || t(locale.get(), Msg::SuiteRecoveryFinder)}
            </A>
            <A
                href="/clinical"
                attr:class=move || tab_class("/clinical")
                attr:aria-current=move || is_active("/clinical").then_some("page")
            >
                {move || t(locale.get(), Msg::SuiteOverview)}
            </A>
        </nav>
    }
}

/// Interactive zero-PHI Patient Demo page (`/clinical/patient`, and `/` inside
/// the standalone Android/Tauri demo app).
#[component]
pub fn PatientDemoPage() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    let locale = use_locale();
    let baseline_panel = synthetic_panel();
    let patient_order = StoredValue::new(
        baseline_panel
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>(),
    );
    let baseline_charts = StoredValue::new(baseline_panel);

    let (
        initial_id,
        initial_charts_map,
        initial_states,
        initial_allergies,
        initial_rois,
        initial_care_tasks,
        initial_question,
        initial_threads,
    ) = baseline_charts.with_value(|list| {
        let mut charts_map = HashMap::new();
        let mut states = HashMap::new();
        let mut allergies = HashMap::new();
        let mut rois = HashMap::new();
        let mut all_care_tasks: Vec<CareTask> = Vec::new();
        let mut threads = HashMap::new();
        for chart in list {
            charts_map.insert(chart.id.clone(), chart.clone());
            states.insert(chart.id.clone(), default_patient_demo_state(chart));
            allergies.insert(chart.id.clone(), default_allergies_for_patient(&chart.id));
            rois.insert(chart.id.clone(), default_roi_requests_for_patient(chart));
            all_care_tasks.extend(default_care_tasks_for_patient(chart));
        }
        if let Some(first) = list.first() {
            let q = default_patient_questions(&first.id)
                .first()
                .copied()
                .unwrap_or("Summarize my recent synthetic records")
                .to_string();
            let mut thread = AgentThread::new(&first.id, AgentAudience::Patient);
            let turn = run_agent_turn(
                first,
                &q,
                AgentAudience::Patient,
                thread.next_turn_index(),
                &thread.working_notes,
                AgentRunOptions::default(),
            );
            thread.record_turn(turn);
            threads.insert(first.id.clone(), thread);
            (
                first.id.clone(),
                charts_map,
                states,
                allergies,
                rois,
                all_care_tasks,
                q,
                threads,
            )
        } else {
            (
                String::new(),
                charts_map,
                states,
                allergies,
                rois,
                all_care_tasks,
                String::new(),
                threads,
            )
        }
    });

    let selected_id = RwSignal::new(initial_id);
    let active_tab = RwSignal::new(PatientTab::You);
    let charts = RwSignal::new(initial_charts_map);
    let focused_record_id = RwSignal::new(Option::<String>::None);
    let layout_prefs = RwSignal::new(PatientLayoutPrefs::default());
    let layout_open = RwSignal::new(false);
    let layout_notice = RwSignal::new(Option::<String>::None);
    let demo_states = RwSignal::new(initial_states);
    let allergies_map = RwSignal::new(initial_allergies);
    let linked_portals = RwSignal::new(HashMap::<String, Vec<LinkedPortalConnection>>::new());
    let roi_map = RwSignal::new(initial_rois);
    let care_tasks = RwSignal::new(initial_care_tasks);
    let byok_config = RwSignal::new(LlmProviderConfig::default());
    let active_patient_id_sig = Signal::derive(move || selected_id.get());
    let active_patient_name_sig = Signal::derive(move || {
        let id = selected_id.get();
        charts.with(|map| {
            map.get(&id)
                .map(|p| p.display_name.clone())
                .unwrap_or_default()
        })
    });
    let location = use_location();
    let initial_preset = location
        .search
        .get_untracked()
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("preset="))
        .and_then(PassportAudience::from_query_slug)
        .unwrap_or(PassportAudience::DoctorOrSpecialist);
    let passport_audience = RwSignal::new(initial_preset);
    Effect::new(move |_| {
        let search = location.search.get();
        if let Some(aud) = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("preset="))
            .and_then(PassportAudience::from_query_slug)
        {
            passport_audience.set(aud);
        }
    });
    let emergency_note = RwSignal::new(String::new());
    let reset_tick = RwSignal::new(0u32);
    let ehr_sync_banner = RwSignal::new(Option::<String>::None);
    let question_input = RwSignal::new(initial_question);
    let threads = RwSignal::new(initial_threads);
    let step_budget = RwSignal::new(RunBudget::default().max_steps);
    let show_ai_traces = RwSignal::new(false);
    let new_private_note = RwSignal::new(String::new());
    let new_visit_question = RwSignal::new(String::new());
    let new_thing_to_know = RwSignal::new(String::new());
    let next_note_seq = RwSignal::new(2usize);

    // Optional on-device Gemini Nano (AICore) & encrypted note vault (`moe.dabney.personal` only).
    let llm_status = RwSignal::new(Option::<LocalLlmStatusUi>::None);
    let use_local_llm = RwSignal::new(true);
    let llm_preparing = RwSignal::new(false);
    let llm_prepare_notice = RwSignal::new(Option::<String>::None);
    let llm_thinking = RwSignal::new(false);
    let llm_error = RwSignal::new(Option::<String>::None);
    let llm_req_seq = RwSignal::new(0usize);
    let vault_enabled = RwSignal::new(false);

    Effect::new(move |_| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            byok_config.set(load_byok_config());
            show_ai_traces.set(load_show_ai_traces_pref());
            if let Some(saved) = load_layout_prefs::<PatientLayoutPrefs>(STORAGE_KEY_PATIENT_LAYOUT)
            {
                active_tab.set(match saved.start_tab {
                    PatientStartTab::You => PatientTab::You,
                    PatientStartTab::Shared => PatientTab::Shared,
                });
                layout_prefs.set(saved);
            }
            probe_local_llm(move |status| {
                llm_status.set(Some(status));
            });
            probe_personal_vault(move |status| {
                if status.enabled {
                    vault_enabled.set(true);
                    if status.note_count > 0 {
                        load_personal_vault(move |res| {
                            if let Ok(snap) = res {
                                if let Some(notes_raw) = snap.notes_json {
                                    if let Ok(restored) =
                                        serde_json::from_str::<Vec<PatientVisitNote>>(&notes_raw)
                                    {
                                        if !restored.is_empty() {
                                            let active = selected_id.get_untracked();
                                            next_note_seq.set(restored.len() + 2);
                                            demo_states.update(|map| {
                                                if let Some(st) = map.get_mut(&active) {
                                                    st.personal_notes = restored;
                                                }
                                            });
                                        }
                                    }
                                }
                            }
                        });
                    }
                }
            });
        }
    });

    let prepare_llm_now = Callback::new(move |()| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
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
                        probe_local_llm(move |status| llm_status.set(Some(status)));
                    }
                    Err(err) => llm_prepare_notice.set(Some(err)),
                }
            });
        }
    });

    let select_profile = move |patient_id: String| {
        llm_req_seq.update(|n| *n += 1);
        llm_thinking.set(false);
        llm_error.set(None);
        focused_record_id.set(None);
        ehr_sync_banner.set(None);
        selected_id.set(patient_id.clone());
        let default_q = default_patient_questions(&patient_id)
            .first()
            .copied()
            .unwrap_or("Summarize my recent synthetic records")
            .to_string();
        question_input.set(default_q.clone());
        let has_existing = threads.with_untracked(|map| {
            map.get(&patient_id)
                .is_some_and(|thread| !thread.turns.is_empty())
        });
        if !has_existing {
            let max_steps = step_budget.get_untracked();
            if let Some(seeded) = charts.with_untracked(|map| {
                map.get(&patient_id).map(|p| {
                    let mut thread = AgentThread::new(&p.id, AgentAudience::Patient);
                    let turn = run_agent_turn(
                        p,
                        &default_q,
                        AgentAudience::Patient,
                        thread.next_turn_index(),
                        &thread.working_notes,
                        AgentRunOptions {
                            budget: RunBudget {
                                max_steps,
                                max_tool_calls: max_steps,
                                max_citations: 4,
                            },
                            stop_after_step: None,
                        },
                    );
                    thread.record_turn(turn);
                    thread
                })
            }) {
                threads.update(|map| {
                    map.insert(patient_id, seeded);
                });
            }
        }
    };

    let clear_active_thread = move |_| {
        llm_req_seq.update(|n| *n += 1);
        llm_thinking.set(false);
        focused_record_id.set(None);
        let active_id = selected_id.get_untracked();
        threads.update(|map| {
            if let Some(thread) = map.get_mut(&active_id) {
                thread.clear();
            }
        });
    };

    let ask_patient_question = move |raw_q: String| {
        let trimmed = raw_q.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        focused_record_id.set(None);
        let active_id = selected_id.get();
        let max_steps = step_budget.get_untracked();
        let (turn_index, prior_notes) = threads.with_untracked(|map| {
            map.get(&active_id)
                .map(|t| (t.next_turn_index(), t.working_notes.clone()))
                .unwrap_or((1, Vec::new()))
        });
        let next_pair = charts.with_untracked(|map| {
            map.get(&active_id).map(|p| {
                let turn = if is_passport_guide_prompt(&trimmed) {
                    let pt_allergies = allergies_map
                        .with_untracked(|m| m.get(&active_id).cloned().unwrap_or_default());
                    let (pt_questions, pt_things) = demo_states.with_untracked(|m| {
                        m.get(&active_id)
                            .map(|st| (st.visit_questions.clone(), st.things_to_know.clone()))
                            .unwrap_or_default()
                    });
                    let pt_tasks: Vec<CareTask> = care_tasks.with_untracked(|all| {
                        all.iter()
                            .filter(|t| t.patient_id == active_id)
                            .cloned()
                            .collect()
                    });
                    let has_diabetes =
                        crate::diabetes_panel::load_saved_diabetes_passport_summary().is_some()
                            || p.records.iter().any(|r| r.kind == RecordKind::CgmSummary);
                    let has_mental_health =
                        crate::mental_health_diagnostics::load_saved_mental_health_passport_summary()
                            .is_some();
                    build_patient_passport_guide_turn(
                        p,
                        &pt_allergies,
                        &pt_questions,
                        &pt_things,
                        &pt_tasks,
                        has_diabetes,
                        has_mental_health,
                        &trimmed,
                        turn_index,
                    )
                } else {
                    run_agent_turn(
                        p,
                        &trimmed,
                        AgentAudience::Patient,
                        turn_index,
                        &prior_notes,
                        AgentRunOptions {
                            budget: RunBudget {
                                max_steps,
                                max_tool_calls: max_steps,
                                max_citations: 4,
                            },
                            stop_after_step: None,
                        },
                    )
                };
                (p.clone(), turn)
            })
        });
        let Some((patient_chart, turn)) = next_pair else {
            return;
        };
        threads.update(|map| {
            map.entry(active_id.clone())
                .or_insert_with(|| AgentThread::new(&active_id, AgentAudience::Patient))
                .record_turn(turn.clone());
        });
        llm_error.set(None);

        let req_id = llm_req_seq.get_untracked() + 1;
        llm_req_seq.set(req_id);

        let active_byok = byok_config.get_untracked();
        let should_run_local_llm = !active_byok.is_external_provider()
            && use_local_llm.get_untracked()
            && turn.grounded
            && llm_status
                .get_untracked()
                .is_some_and(|s| s.enabled && s.availability == "available");

        #[cfg(any(feature = "csr", feature = "hydrate"))]
        if active_byok.is_external_provider() {
            let target_pid = active_id.clone();
            let mut single_patient_allergies = HashMap::new();
            let pt_allergies = allergies_map
                .with_untracked(|map| map.get(&active_id).cloned().unwrap_or_default());
            single_patient_allergies.insert(active_id.clone(), pt_allergies);
            let pt_tasks: Vec<CareTask> = care_tasks.with_untracked(|all| {
                all.iter()
                    .filter(|t| t.patient_id == active_id)
                    .cloned()
                    .collect()
            });
            let pt_visit_questions = demo_states.with_untracked(|map| {
                map.get(&active_id)
                    .map(|st| st.visit_questions.clone())
                    .unwrap_or_default()
            });
            let live_input = LiveAgenticInput {
                config: active_byok,
                audience: AgentAudience::Patient,
                question: trimmed,
                turn_index,
                max_steps,
                active_patient: patient_chart.clone(),
                panel: vec![patient_chart],
                allergies_by_patient: single_patient_allergies,
                care_tasks: pt_tasks,
                visit_questions: pt_visit_questions,
                prepared_reply_drafts: HashMap::new(),
                prior_working_notes: prior_notes,
                panel_wide_scope: false,
                is_synthetic_demo_only: true,
            };
            llm_thinking.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                let res = run_live_agentic_loop(live_input).await;
                if llm_req_seq.get_untracked() != req_id {
                    return;
                }
                llm_thinking.set(false);
                match res {
                    Ok(live) => {
                        threads.update(|map| {
                            if let Some(thread) = map.get_mut(&target_pid) {
                                thread.replace_turn(live.turn);
                            }
                        });
                        if live.mutated_tasks {
                            care_tasks.update(|all| {
                                all.retain(|t| t.patient_id != target_pid);
                                all.extend(live.care_tasks);
                            });
                        }
                        if live.mutated_visit_questions {
                            demo_states.update(|map| {
                                if let Some(st) = map.get_mut(&target_pid) {
                                    st.visit_questions = live.visit_questions;
                                    st.delivery_status = ShareDeliveryStatus::Draft;
                                }
                            });
                        }
                    }
                    Err(err) => {
                        llm_error.set(Some(format!(
                            "External AI call failed ({err}); showing built-in record-cited summary."
                        )));
                    }
                }
            });
        } else if should_run_local_llm {
            let prompt = build_harness_llm_prompt(&patient_chart, &turn);
            let target_pid = active_id;
            llm_thinking.set(true);
            generate_local_llm(&prompt, Some(320), move |res| {
                if llm_req_seq.get_untracked() != req_id {
                    return;
                }
                llm_thinking.set(false);
                match res {
                    Ok(gen) => {
                        let mut enhanced = turn.clone();
                        enhanced.answer = gen.text;
                        enhanced.engine_label = format!(
                            "Agentic Harness + {} ({} ms)",
                            gen.model_name, gen.latency_ms
                        );
                        enhanced.basis = format!(
                            "{} (on-device · {} ms) grounded strictly in {} harness tool step(s) and {} verbatim citation(s).",
                            gen.model_name,
                            gen.latency_ms,
                            enhanced.steps.len(),
                            enhanced.citations.len(),
                        );
                        threads.update(|map| {
                            if let Some(thread) = map.get_mut(&target_pid) {
                                thread.replace_turn(enhanced);
                            }
                        });
                    }
                    Err(_) => {
                        llm_error.set(Some(
                            "On-device AI explanation was unavailable for this turn; showing record-cited summary."
                                .to_string(),
                        ));
                    }
                }
            });
        }
        #[cfg(not(any(feature = "csr", feature = "hydrate")))]
        let _ = (patient_chart, active_byok, should_run_local_llm);
    };

    let toggle_record_selection = move |record_id: String| {
        let active_id = selected_id.get();
        demo_states.update(|map| {
            if let Some(state) = map.get_mut(&active_id) {
                if let Some(pos) = state
                    .selected_record_ids
                    .iter()
                    .position(|id| id == &record_id)
                {
                    state.selected_record_ids.remove(pos);
                } else {
                    state.selected_record_ids.push(record_id);
                }
                state.delivery_status = ShareDeliveryStatus::Draft;
            }
        });
    };

    let set_connection_mode = move |next_state: DemoConnectionState| {
        let active_id = selected_id.get();
        demo_states.update(|map| {
            if let Some(state) = map.get_mut(&active_id) {
                if !next_state.allows_sharing() {
                    state.delivery_status = ShareDeliveryStatus::Draft;
                }
                state.connection = next_state;
            }
        });
    };

    let reset_active_demo = move |_| {
        let active_id = selected_id.get();
        focused_record_id.set(None);
        passport_audience.set(PassportAudience::default());
        emergency_note.set(String::new());
        new_thing_to_know.set(String::new());
        reset_tick.update(|n| *n = n.wrapping_add(1));
        let baseline =
            baseline_charts.with_value(|list| list.iter().find(|p| p.id == active_id).cloned());
        if let Some(fresh_chart) = baseline {
            let fresh_state = default_patient_demo_state(&fresh_chart);
            let fresh_allergies = default_allergies_for_patient(&active_id);
            let fresh_rois = default_roi_requests_for_patient(&fresh_chart);
            let fresh_tasks = default_care_tasks_for_patient(&fresh_chart);
            charts.update(|map| {
                map.insert(active_id.clone(), fresh_chart);
            });
            demo_states.update(|map| {
                map.insert(active_id.clone(), fresh_state);
            });
            allergies_map.update(|map| {
                map.insert(active_id.clone(), fresh_allergies);
            });
            linked_portals.update(|map| {
                map.remove(&active_id);
            });
            care_tasks.update(|list| {
                list.retain(|t| t.patient_id != active_id);
                list.extend(fresh_tasks);
            });
            roi_map.update(|map| {
                map.insert(active_id, fresh_rois);
            });
            ehr_sync_banner.set(None);
        }
    };

    let restore_from_passport = Callback::new(move |passport: HealthPassport| {
        let active_id = selected_id.get_untracked();
        let part2_protected_count = passport
            .records
            .iter()
            .filter(|rec| rec.confidentiality.is_part2_sud())
            .count();
        charts.update(|map| {
            if let Some(chart) = map.get_mut(&active_id) {
                for rec in &passport.records {
                    if !chart.records.iter().any(|r| r.id == rec.id) {
                        chart.records.insert(0, rec.clone());
                    }
                }
                for med in &passport.medications {
                    if !chart
                        .medications
                        .iter()
                        .any(|m| m.name.eq_ignore_ascii_case(&med.name))
                    {
                        chart.medications.push(med.clone());
                    }
                }
                for prob in &passport.problems {
                    if !chart
                        .problems
                        .iter()
                        .any(|p| p.label.eq_ignore_ascii_case(&prob.label))
                    {
                        chart.problems.push(prob.clone());
                    }
                }
            }
        });
        allergies_map.update(|map| {
            let list = map.entry(active_id.clone()).or_default();
            for alg in &passport.allergies {
                if !list
                    .iter()
                    .any(|a| a.substance.eq_ignore_ascii_case(&alg.substance))
                {
                    list.push(alg.clone());
                }
            }
        });
        demo_states.update(|map| {
            if let Some(st) = map.get_mut(&active_id) {
                for rec in &passport.records {
                    // Hard 42 CFR Part 2 fail-closed invariant (TYL-88):
                    // Never auto-select restored Part 2 SUD or § 2.31(b) records
                    // for clinician visit packets; keep them unselected until explicit opt-in.
                    if !rec.confidentiality.is_part2_sud()
                        && !st.selected_record_ids.contains(&rec.id)
                    {
                        st.selected_record_ids.push(rec.id.clone());
                    }
                }
                if !passport.visit_note.is_empty() {
                    st.visit_note = passport.visit_note.clone();
                }
                if !passport.visit_questions.is_empty() {
                    st.visit_questions = passport.visit_questions.clone();
                }
                for item in &passport.things_to_know {
                    if !st
                        .things_to_know
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(item))
                    {
                        st.things_to_know.push(item.clone());
                    }
                }
            }
        });
        if !passport.care_tasks.is_empty() {
            let active_name = charts.with_untracked(|map| {
                map.get(&active_id)
                    .map(|c| c.display_name.clone())
                    .unwrap_or_default()
            });
            care_tasks.update(|list| {
                for task in &passport.care_tasks {
                    if !list.iter().any(|existing| existing.id == task.id) {
                        let mut restored = task.clone();
                        restored.patient_id = active_id.clone();
                        if restored.patient_name.trim().is_empty() {
                            restored.patient_name = active_name.clone();
                        }
                        list.push(restored);
                    }
                }
            });
        }
        if !passport.emergency_note.is_empty() {
            emergency_note.set(passport.emergency_note);
        }
        let part2_msg = if part2_protected_count > 0 {
            format!(
                " {part2_protected_count} 42 CFR Part 2 record(s) remain protected (not auto-selected for clinician sharing)."
            )
        } else {
            String::new()
        };
        ehr_sync_banner.set(Some(format!(
            "Restored verified Health Passport ({} record(s), {} med(s)) into your local workspace.{part2_msg}",
            passport.records.len(),
            passport.medications.len()
        )));
    });

    let on_add_thing_to_know = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = new_thing_to_know.get().trim().to_string();
        if text.is_empty() {
            return;
        }
        let active_id = selected_id.get();
        demo_states.update(|map| {
            if let Some(state) = map.get_mut(&active_id) {
                if !state
                    .things_to_know
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(&text))
                {
                    state.things_to_know.push(text);
                }
            }
        });
        new_thing_to_know.set(String::new());
    };

    let jump_to_record = Callback::new(move |record_id: String| {
        active_tab.set(PatientTab::You);
        focused_record_id.set(Some(record_id.clone()));
        scroll_to_record_anchor(&record_anchor_id("patient-record", &record_id));
    });

    let on_submit_question = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ask_patient_question(question_input.get());
    };

    let persist_private_notes = move |patient_id: &str| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        if vault_enabled.get_untracked() {
            let notes_snapshot = demo_states
                .get_untracked()
                .get(patient_id)
                .map(|st| st.personal_notes.clone())
                .unwrap_or_default();
            if let Ok(encoded) = serde_json::to_string(&notes_snapshot) {
                save_personal_vault(
                    &PersonalVaultSaveUi {
                        notes_json: Some(encoded),
                        ..Default::default()
                    },
                    |_| {},
                );
            }
        }
        #[cfg(not(any(feature = "csr", feature = "hydrate")))]
        let _ = patient_id;
    };

    let on_add_private_note = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let body = new_private_note.get().trim().to_string();
        if body.is_empty() {
            return;
        }
        let active_id = selected_id.get();
        let seq = next_note_seq.get_untracked();
        next_note_seq.set(seq + 1);
        demo_states.update(|map| {
            if let Some(state) = map.get_mut(&active_id) {
                state.personal_notes.push(PatientVisitNote {
                    id: format!("{active_id}-priv-{seq}"),
                    body,
                    created_label: if vault_enabled.get_untracked() {
                        "Saved in encrypted vault".into()
                    } else {
                        "Added locally (demo)".into()
                    },
                });
            }
        });
        persist_private_notes(&active_id);
        new_private_note.set(String::new());
    };

    let on_add_visit_question = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let body = new_visit_question.get().trim().to_string();
        if body.is_empty() {
            return;
        }
        let active_id = selected_id.get();
        demo_states.update(|map| {
            if let Some(state) = map.get_mut(&active_id) {
                state.visit_questions.push(body);
                state.delivery_status = ShareDeliveryStatus::Draft;
            }
        });
        new_visit_question.set(String::new());
    };

    let apply_quick_layout = move |next: PatientLayoutPrefs, label: &str| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        save_layout_prefs(STORAGE_KEY_PATIENT_LAYOUT, &next);
        layout_prefs.set(next);
        let loc = locale.get_untracked();
        layout_notice.set(Some(format!(
            "{}: {label}",
            t(loc, Msg::LayoutButtonPrefix)
        )));
    };

    let open_web_demo = move |ev: leptos::ev::MouseEvent| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            if open_site_or_external("/clinical/patient") {
                ev.prevent_default();
            }
        }
        #[cfg(not(any(feature = "csr", feature = "hydrate")))]
        {
            let _ = ev;
        }
    };

    view! {
        <Title text="Curie Mobile — Patient Experience Demo (Zero PHI) | dabney.moe" />
        <Meta
            name="description"
            content="Interactive zero-PHI Curie Mobile patient health companion demo: explore fictional records, medications, record-cited questions, and explicit For My Doctor sharing controls with zero data leaving your device."
        />
        <Link rel="canonical" href="https://dabney.moe/clinical/patient" />

        <NavBar />

        <div class=move || {
            let prefs = layout_prefs.get();
            let width = if prefs.simple_mode {
                "max-w-4xl"
            } else if app_mode == AppShellMode::Website {
                "max-w-7xl"
            } else {
                prefs.density.container_width_class()
            };
            let pad = if app_mode == AppShellMode::ClinicalDemoApp {
                "px-4 pt-6 pb-28 sm:px-6 sm:pt-10"
            } else {
                "px-4 py-6 sm:px-6 sm:py-10"
            };
            format!(
                "mx-auto {width} {pad} {}",
                prefs.density.stack_gap_class()
            )
        }>
            // Top Header
            <header class="flex flex-wrap items-center justify-between gap-4 border-b border-white/10 pb-5">
                <div class="flex items-center gap-3.5">
                    <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl border border-emerald-400/40 bg-[#01081b] p-1 shadow-sm">
                        <img
                            src="/dabney-elephant.svg"
                            alt="Curie Mobile emblem"
                            class="h-full w-full object-contain"
                        />
                    </div>
                    <div>
                        <p class="text-[11px] font-semibold uppercase tracking-widest text-emerald-300">
                            {move || t(locale.get(), Msg::PatientEyebrow)}
                        </p>
                        <h1 class="text-2xl font-bold tracking-tight text-white sm:text-3xl">
                            {move || t(locale.get(), Msg::PatientTitle)}
                        </h1>
                    </div>
                </div>
                {(app_mode == AppShellMode::ClinicalDemoApp).then(|| view! {
                    <a
                        href=format!("{SITE_ORIGIN}/clinical/patient")
                        target="_blank"
                        rel="noopener noreferrer"
                        on:click=open_web_demo
                        class="inline-flex min-h-[40px] items-center rounded-full border border-cyan-400/30 bg-cyan-500/10 px-4 py-2 text-xs font-semibold text-cyan-200 transition hover:bg-cyan-500/20"
                    >
                        "Open on dabney.moe ↗"
                    </a>
                })}
                {(app_mode == AppShellMode::Website).then(|| view! {
                    <A
                        href="/android"
                        attr:class="inline-flex min-h-[40px] items-center rounded-full border border-emerald-400/35 bg-emerald-500/15 px-4 py-2 text-xs font-semibold text-emerald-200 transition hover:bg-emerald-500/25"
                    >
                        {move || t(locale.get(), Msg::ToolAndroidApp)}
                    </A>
                })}
            </header>

            // 1-Tap Reading Comfort Bar (Elder-Friendly Simple & Large Text + Power-User Layout)
            <section
                data-patient-comfort-bar="true"
                role="region"
                aria-label="Reading comfort and layout controls"
                class="rounded-2xl border border-cyan-400/30 bg-slate-900/80 px-4 py-3 flex flex-wrap items-center justify-between gap-3"
            >
                <div class="flex flex-wrap items-center gap-2">
                    <span class="text-xs font-semibold uppercase tracking-wider text-cyan-200 pe-1">
                        {move || t(locale.get(), Msg::PatientComfortBarLabel)}
                    </span>
                    <button
                        type="button"
                        aria-pressed=move || layout_prefs.get().simple_mode.to_string()
                        on:click=move |_| {
                            let loc = locale.get_untracked();
                            apply_quick_layout(
                                PatientLayoutPreset::EasyReading.build(),
                                PatientLayoutPreset::EasyReading.label_for(loc),
                            );
                        }
                        class=move || if layout_prefs.get().simple_mode {
                            "min-h-[42px] rounded-full bg-emerald-500 px-4 py-1.5 text-sm font-bold text-slate-950 shadow-sm transition"
                        } else {
                            "min-h-[42px] rounded-full border border-emerald-400/45 bg-emerald-500/10 px-4 py-1.5 text-xs font-semibold text-emerald-200 transition hover:bg-emerald-500/20"
                        }
                    >
                        {move || t(locale.get(), Msg::LayoutPresetEasyReading)}
                    </button>
                    <button
                        type="button"
                        aria-pressed=move || (!layout_prefs.get().simple_mode).to_string()
                        on:click=move |_| {
                            let loc = locale.get_untracked();
                            apply_quick_layout(
                                PatientLayoutPreset::CalmCompanion.build(),
                                PatientLayoutPreset::CalmCompanion.label_for(loc),
                            );
                        }
                        class=move || if !layout_prefs.get().simple_mode {
                            "min-h-[42px] rounded-full border border-cyan-400/50 bg-cyan-500/15 px-3.5 py-1.5 text-xs font-semibold text-cyan-100 transition"
                        } else {
                            "min-h-[42px] rounded-full border border-white/15 bg-slate-950/60 px-3.5 py-1.5 text-xs font-medium text-slate-200 transition hover:bg-white/10"
                        }
                    >
                        {move || t(locale.get(), Msg::LayoutPresetPowerUser)}
                    </button>
                </div>

                <div class="flex flex-wrap items-center gap-2">
                    <div class="inline-flex items-center gap-1 rounded-full border border-white/15 bg-slate-950/70 p-1" role="group" aria-label="Text size">
                        {PatientTextScale::ALL
                            .iter()
                            .copied()
                            .map(|scale| {
                                let is_active = move || layout_prefs.get().text_scale == scale;
                                view! {
                                    <button
                                        type="button"
                                        aria-pressed=move || is_active().to_string()
                                        aria-label=move || scale.label_for(locale.get())
                                        on:click=move |_| {
                                            let mut next = layout_prefs.get_untracked();
                                            next.preset = None;
                                            next.text_scale = scale;
                                            let loc = locale.get_untracked();
                                            apply_quick_layout(next, scale.label_for(loc));
                                        }
                                        class=move || if is_active() {
                                            "min-h-[34px] min-w-[38px] rounded-full bg-cyan-400 px-2.5 text-xs font-bold text-slate-950"
                                        } else {
                                            "min-h-[34px] min-w-[38px] rounded-full px-2.5 text-xs font-semibold text-slate-200 hover:bg-white/10"
                                        }
                                    >
                                        {scale.short_chip()}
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
                                "min-h-[40px] rounded-full border border-emerald-400/60 bg-emerald-500/20 px-3.5 py-1.5 text-xs font-semibold text-emerald-100 transition"
                            } else {
                                "min-h-[40px] rounded-full border border-white/15 bg-slate-950/60 px-3.5 py-1.5 text-xs font-medium text-slate-200 transition hover:border-emerald-400/40 hover:text-white"
                            }
                        }
                    >
                        {move || {
                            let loc = locale.get();
                            let preset_label = layout_prefs.get().active_label_for(loc);
                            format!("{}: {} ▾", t(loc, Msg::LayoutButtonPrefix), preset_label)
                        }}
                    </button>
                    <button
                        type="button"
                        on:click=reset_active_demo
                        class="min-h-[40px] rounded-full border border-white/15 px-3 py-1.5 text-xs font-medium text-slate-300 transition hover:border-white/30 hover:text-white"
                    >
                        {move || t(locale.get(), Msg::PatientResetSample)}
                    </button>
                </div>
            </section>

            <PatientLayoutCustomizer
                prefs=layout_prefs
                open=layout_open
                saved_notice=layout_notice
                on_apply_start_tab=Callback::new(move |tab: PatientStartTab| {
                    active_tab.set(match tab {
                        PatientStartTab::You => PatientTab::You,
                        PatientStartTab::Shared => PatientTab::Shared,
                    });
                })
            />

            // Prominent Zero-PHI Synthetic Demo Disclaimer (compact 1-line pill in Simple Mode)
            {move || if layout_prefs.get().simple_mode {
                view! {
                    <section
                        class="rounded-2xl border border-emerald-400/35 bg-emerald-500/10 px-4 py-2.5 flex flex-wrap items-center justify-between gap-2"
                        role="note"
                        aria-label="Zero PHI synthetic demo notice"
                    >
                        <p class=move || format!("font-semibold text-emerald-200 {}", layout_prefs.get().text_scale.detail_class())>
                            "Sample Data Only (No Real Health Records) · "
                            {move || t(locale.get(), Msg::SyntheticDemoNotice)}
                        </p>
                        <span class="rounded-full border border-emerald-400/40 bg-slate-950/70 px-3 py-0.5 text-xs font-semibold text-emerald-300">
                            {move || t(locale.get(), Msg::OnDeviceOnlyBadge)}
                        </span>
                    </section>
                }
                .into_any()
            } else {
                view! {
                    <section
                        class="rounded-2xl border border-emerald-400/35 bg-emerald-500/10 px-5 py-4"
                        role="note"
                        aria-label="Zero PHI synthetic demo notice"
                    >
                        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                            <div class="space-y-1">
                                <p class="flex flex-wrap items-center gap-1 text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                    <span>"Sample Data Only (No Real Health Records) · "</span>
                                    <span>{move || t(locale.get(), Msg::SyntheticDemoNotice)}</span>
                                    <InfoTip
                                        term="PHI (Private Health Information)"
                                        text="Protected Health Information means real personal medical details (name, birth date, labs, diagnoses). Zero PHI means this demo uses fictional sample people and never uploads real health data."
                                    />
                                </p>
                                <p class="text-xs leading-relaxed text-emerald-50/90 sm:text-sm">
                                    "Every name, lab value, medication, and message here is fictional sample data running "
                                    "locally on your device. Nothing is uploaded, stored on servers, or shared with "
                                    "third parties. Educational software demonstration only—not medical advice or a diagnostic tool."
                                </p>
                            </div>
                            <span class="shrink-0 self-start rounded-full border border-emerald-400/40 bg-slate-950/70 px-3 py-1 text-[11px] font-semibold uppercase tracking-wider text-emerald-300 sm:self-center">
                                {move || t(locale.get(), Msg::OnDeviceOnlyBadge)}
                            </span>
                        </div>
                    </section>
                }
                .into_any()
            }}

            <PlainLanguageGlossary topic=GlossaryTopic::PatientCompanion />

            // Suite navigation across all 3 interactive demos + overview (hidden in Simple Mode to reduce clutter)
            <div class=move || if layout_prefs.get().show_technical_chrome { "" } else { "hidden" }>
                <ClinicalSuiteSwitcher />
            </div>

            // Sample Fictional Patient Switcher (compact collapsible bar in Simple Mode)
            {move || if layout_prefs.get().simple_mode {
                let active_name = charts.with(|map| {
                    map.get(&selected_id.get())
                        .map(|p| p.display_name.clone())
                        .unwrap_or_else(|| "Sample Person".into())
                });
                view! {
                    <details class="rounded-2xl border border-white/10 bg-white/[0.02] px-4 py-3">
                        <summary class="flex cursor-pointer list-none flex-wrap items-center justify-between gap-2 text-base font-semibold text-white">
                            <span>{format!("Viewing: {active_name}")}</span>
                            <span class="rounded-full border border-white/20 bg-white/5 px-3 py-1 text-xs font-medium text-cyan-200">
                                {move || format!("{} ▾", t(locale.get(), Msg::PatientSwitchDemoPerson))}
                            </span>
                        </summary>
                        <div class="mt-3 grid gap-2.5 sm:grid-cols-2">
                            {patient_order.with_value(|ids| {
                                ids.iter()
                                    .filter_map(|pid| {
                                        baseline_charts.with_value(|list| {
                                            list.iter().find(|p| p.id == *pid).cloned()
                                        })
                                    })
                                    .map(|chart| {
                                        let pid_click = chart.id.clone();
                                        let pid_aria = chart.id.clone();
                                        let pid_class = chart.id.clone();
                                        let name = chart.display_name.clone();
                                        let focus = chart.primary_focus.clone();
                                        view! {
                                            <button
                                                type="button"
                                                aria-pressed=move || selected_id.get() == pid_aria
                                                on:click=move |_| select_profile(pid_click.clone())
                                                class=move || {
                                                    if selected_id.get() == pid_class {
                                                        "min-h-[54px] w-full rounded-xl border-2 border-emerald-400/70 bg-emerald-500/15 p-3.5 text-start transition"
                                                    } else {
                                                        "min-h-[54px] w-full rounded-xl border border-white/15 bg-slate-950/60 p-3.5 text-start transition hover:border-white/30"
                                                    }
                                                }
                                            >
                                                <span class="block text-base font-bold text-white">{name}</span>
                                                <span class="mt-0.5 block text-sm text-slate-300">{focus}</span>
                                            </button>
                                        }
                                    })
                                    .collect_view()
                            })}
                        </div>
                    </details>
                }
                .into_any()
            } else {
                view! {
                    <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-4 space-y-3">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <h2 class="text-xs font-semibold uppercase tracking-widest text-slate-300">
                                {move || t(locale.get(), Msg::PatientChooseProfile)}
                            </h2>
                        </div>
                        <div class="grid gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
                            {patient_order.with_value(|ids| {
                                ids.iter()
                                    .filter_map(|pid| {
                                        baseline_charts.with_value(|list| {
                                            list.iter().find(|p| p.id == *pid).cloned()
                                        })
                                    })
                                    .map(|chart| {
                                        let pid_click = chart.id.clone();
                                        let pid_aria = chart.id.clone();
                                        let pid_class = chart.id.clone();
                                        let name = chart.display_name.clone();
                                        let focus = chart.primary_focus.clone();
                                        let mrn = chart.mrn.clone();
                                        view! {
                                            <button
                                                type="button"
                                                aria-pressed=move || selected_id.get() == pid_aria
                                                on:click=move |_| select_profile(pid_click.clone())
                                                class=move || {
                                                    if selected_id.get() == pid_class {
                                                        "min-h-[44px] w-full rounded-xl border border-emerald-400/60 bg-emerald-500/15 p-3 text-start transition"
                                                    } else {
                                                        "min-h-[44px] w-full rounded-xl border border-white/10 bg-slate-950/60 p-3 text-start transition hover:border-white/25 hover:bg-white/[0.04]"
                                                    }
                                                }
                                            >
                                                <div class="flex items-center justify-between gap-2">
                                                    <span class="text-sm font-semibold text-white">{name}</span>
                                                    <span class="font-mono text-[10px] text-emerald-300">{mrn}</span>
                                                </div>
                                                <p class="mt-1 text-xs leading-snug text-slate-300">{focus}</p>
                                            </button>
                                        }
                                    })
                                    .collect_view()
                            })}
                        </div>
                    </section>
                }
                .into_any()
            }}

            // Patient Tab Bar ("Your Health", "Doctor Portals", "For My Doctor & Portable File", "Release of Info")
            // Kept outside chart/ROI data closures so mutating linked portals or ROI
            // state never unmounts/remounts interactive sub-panels and clears local logs.
            <div class="space-y-6">
                {move || ehr_sync_banner.get().map(|msg| view! {
                    <div role="status" class="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-cyan-400/35 bg-cyan-500/10 px-4 py-3 text-xs text-cyan-100">
                        <span>{msg}</span>
                        <button
                            type="button"
                            on:click=move |_| ehr_sync_banner.set(None)
                            class="rounded-full border border-white/15 px-2.5 py-0.5 text-[11px] text-slate-200 hover:bg-white/10"
                        >
                            "Dismiss"
                        </button>
                    </div>
                })}

                {move || if layout_prefs.get().simple_mode {
                    view! {
                        <section class="space-y-3" aria-label="Main patient tasks">
                            <p class=move || format!("font-bold text-white {}", layout_prefs.get().text_scale.heading_class())>
                                {move || t(locale.get(), Msg::PatientTaskWhatToDo)}
                            </p>
                            <div
                                role="tablist"
                                aria-label="Patient companion sections"
                                class="grid gap-3 md:grid-cols-3"
                            >
                                <button
                                    id="patient-tab-you"
                                    type="button"
                                    role="tab"
                                    aria-controls="patient-panel-you"
                                    aria-selected=move || (active_tab.get() == PatientTab::You).to_string()
                                    on:click=move |_| active_tab.set(PatientTab::You)
                                    class=move || if active_tab.get() == PatientTab::You {
                                        "min-h-[76px] rounded-2xl border-2 border-emerald-300 bg-emerald-500 p-4 text-start text-slate-950 shadow-md transition"
                                    } else {
                                        "min-h-[76px] rounded-2xl border border-white/15 bg-slate-900/80 p-4 text-start text-white transition hover:border-emerald-400/50"
                                    }
                                >
                                    <span class="block text-base font-bold">"1. My Health & Medicines"</span>
                                    <span class=move || if active_tab.get() == PatientTab::You { "mt-1 block text-sm text-slate-900" } else { "mt-1 block text-sm text-slate-300" }>
                                        "See your summary, medicines, allergies, and records"
                                    </span>
                                </button>
                                <button
                                    id="patient-tab-shared"
                                    type="button"
                                    role="tab"
                                    aria-controls="patient-panel-shared"
                                    aria-selected=move || (active_tab.get() == PatientTab::Shared).to_string()
                                    on:click=move |_| active_tab.set(PatientTab::Shared)
                                    class=move || if active_tab.get() == PatientTab::Shared {
                                        "min-h-[76px] rounded-2xl border-2 border-emerald-300 bg-emerald-500 p-4 text-start text-slate-950 shadow-md transition"
                                    } else {
                                        "min-h-[76px] rounded-2xl border border-white/15 bg-slate-900/80 p-4 text-start text-white transition hover:border-emerald-400/50"
                                    }
                                >
                                    <span class="block text-base font-bold">"2. Bring to My Doctor"</span>
                                    <span class=move || if active_tab.get() == PatientTab::Shared { "mt-1 block text-sm text-slate-900" } else { "mt-1 block text-sm text-slate-300" }>
                                        "Show or print a simple 1-page sheet for your visit"
                                    </span>
                                </button>
                                <button
                                    id="patient-tab-portals"
                                    type="button"
                                    role="tab"
                                    aria-controls="patient-panel-portals"
                                    aria-selected=move || (active_tab.get() == PatientTab::Portals).to_string()
                                    on:click=move |_| active_tab.set(PatientTab::Portals)
                                    class=move || if active_tab.get() == PatientTab::Portals {
                                        "min-h-[76px] rounded-2xl border-2 border-emerald-300 bg-emerald-500 p-4 text-start text-slate-950 shadow-md transition"
                                    } else {
                                        "min-h-[76px] rounded-2xl border border-white/15 bg-slate-900/80 p-4 text-start text-white transition hover:border-emerald-400/50"
                                    }
                                >
                                    <span class="block text-base font-bold">"3. Add Papers or Portals"</span>
                                    <span class=move || if active_tab.get() == PatientTab::Portals { "mt-1 block text-sm text-slate-900" } else { "mt-1 block text-sm text-slate-300" }>
                                        "Add paper sheets, emails, medicines, or a portal"
                                    </span>
                                </button>
                            </div>
                            <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
                                <button
                                    id="patient-tab-roi"
                                    type="button"
                                    on:click=move |_| active_tab.set(PatientTab::Roi)
                                    class=move || if active_tab.get() == PatientTab::Roi {
                                        "min-h-[44px] rounded-full bg-emerald-500 px-4 py-2 text-sm font-bold text-slate-950"
                                    } else {
                                        "min-h-[44px] rounded-full border border-white/15 bg-white/5 px-4 py-2 text-sm font-medium text-cyan-200 hover:bg-white/10"
                                    }
                                >
                                    "Need records from an old clinic? Request them here →"
                                </button>
                                <A
                                    href="/mental-health?tab=recovery"
                                    attr:class="inline-flex min-h-[44px] items-center gap-1 rounded-full border border-emerald-400/30 bg-emerald-500/10 px-4 py-2 text-sm font-medium text-emerald-200 hover:bg-emerald-500/20"
                                >
                                    <span>{move || t(locale.get(), Msg::PatientFindRecoveryLink)}</span>
                                    <span class="inline-block rtl:rotate-180" aria-hidden="true">"→"</span>
                                </A>
                            </div>
                        </section>
                    }
                    .into_any()
                } else {
                    view! {
                        <div
                            role="tablist"
                            aria-label="Patient companion sections"
                            class="grid grid-cols-2 gap-2 rounded-2xl border border-white/10 bg-slate-900/70 p-1.5 lg:grid-cols-4"
                        >
                            <button
                                id="patient-tab-you"
                                type="button"
                                role="tab"
                                aria-controls="patient-panel-you"
                                aria-selected=move || (active_tab.get() == PatientTab::You).to_string()
                                on:click=move |_| active_tab.set(PatientTab::You)
                                class=move || {
                                    let tap = layout_prefs.get().text_scale.tap_target_class();
                                    let txt = layout_prefs.get().text_scale.body_class();
                                    if active_tab.get() == PatientTab::You {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl bg-emerald-500 px-3.5 py-2 text-center font-semibold text-slate-950 shadow-sm transition {txt}")
                                    } else {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl px-3.5 py-2 text-center font-medium text-slate-300 transition hover:bg-white/5 hover:text-white {txt}")
                                    }
                                }
                            >
                                <span>{move || t(locale.get(), Msg::PatientTabYou)}</span>
                                <span class=move || if active_tab.get() == PatientTab::You {
                                    "mt-0.5 text-[11px] font-medium text-slate-900/80"
                                } else {
                                    "mt-0.5 text-[11px] font-normal text-slate-400"
                                }>
                                    {move || {
                                        let id = selected_id.get();
                                        let count = charts.with(|cmap| {
                                            cmap.get(&id).map(|p| p.records.len()).unwrap_or(0)
                                        });
                                        if count == 1 {
                                            "1 record on file".to_string()
                                        } else {
                                            format!("{count} records on file")
                                        }
                                    }}
                                </span>
                            </button>
                            <button
                                id="patient-tab-portals"
                                type="button"
                                role="tab"
                                aria-controls="patient-panel-portals"
                                aria-selected=move || (active_tab.get() == PatientTab::Portals).to_string()
                                on:click=move |_| active_tab.set(PatientTab::Portals)
                                class=move || {
                                    let tap = layout_prefs.get().text_scale.tap_target_class();
                                    let txt = layout_prefs.get().text_scale.body_class();
                                    if active_tab.get() == PatientTab::Portals {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl bg-emerald-500 px-3.5 py-2 text-center font-semibold text-slate-950 shadow-sm transition {txt}")
                                    } else {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl px-3.5 py-2 text-center font-medium text-slate-300 transition hover:bg-white/5 hover:text-white {txt}")
                                    }
                                }
                            >
                                <span>{move || t(locale.get(), Msg::PatientTabPortals)}</span>
                                <span class=move || if active_tab.get() == PatientTab::Portals {
                                    "mt-0.5 text-[11px] font-medium text-slate-900/80"
                                } else {
                                    "mt-0.5 text-[11px] font-normal text-slate-400"
                                }>
                                    {move || {
                                        let id = selected_id.get();
                                        let connected_portal_count = linked_portals.with(|map| {
                                            map.get(&id)
                                                .map(|list| list.iter().filter(|c| c.status.is_connected()).count())
                                                .unwrap_or(0)
                                        });
                                        match connected_portal_count {
                                            0 => "Connect or import".to_string(),
                                            1 => "1 portal linked".to_string(),
                                            n => format!("{n} portals linked"),
                                        }
                                    }}
                                </span>
                            </button>
                            <button
                                id="patient-tab-shared"
                                type="button"
                                role="tab"
                                aria-controls="patient-panel-shared"
                                aria-selected=move || (active_tab.get() == PatientTab::Shared).to_string()
                                on:click=move |_| active_tab.set(PatientTab::Shared)
                                class=move || {
                                    let tap = layout_prefs.get().text_scale.tap_target_class();
                                    let txt = layout_prefs.get().text_scale.body_class();
                                    if active_tab.get() == PatientTab::Shared {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl bg-emerald-500 px-3.5 py-2 text-center font-semibold text-slate-950 shadow-sm transition {txt}")
                                    } else {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl px-3.5 py-2 text-center font-medium text-slate-300 transition hover:bg-white/5 hover:text-white {txt}")
                                    }
                                }
                            >
                                <span>{move || t(locale.get(), Msg::PatientTabDoctor)}</span>
                                <span class=move || if active_tab.get() == PatientTab::Shared {
                                    "mt-0.5 text-[11px] font-medium text-slate-900/80"
                                } else {
                                    "mt-0.5 text-[11px] font-normal text-slate-400"
                                }>
                                    {move || {
                                        let id = selected_id.get();
                                        let (selected_count, total_records) = charts.with(|cmap| {
                                            cmap.get(&id)
                                                .map(|patient| {
                                                    let state = demo_states.with(|dmap| {
                                                        dmap.get(&patient.id)
                                                            .cloned()
                                                            .unwrap_or_else(|| default_patient_demo_state(patient))
                                                    });
                                                    let preview = build_doctor_share_preview(patient, &state);
                                                    (preview.shared_records.len(), patient.records.len())
                                                })
                                                .unwrap_or((0, 0))
                                        });
                                        format!("{selected_count} of {total_records} records to share")
                                    }}
                                </span>
                            </button>
                            <button
                                id="patient-tab-roi"
                                type="button"
                                role="tab"
                                aria-controls="patient-panel-roi"
                                aria-selected=move || (active_tab.get() == PatientTab::Roi).to_string()
                                on:click=move |_| active_tab.set(PatientTab::Roi)
                                class=move || {
                                    let tap = layout_prefs.get().text_scale.tap_target_class();
                                    let txt = layout_prefs.get().text_scale.body_class();
                                    if active_tab.get() == PatientTab::Roi {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl bg-emerald-500 px-3.5 py-2 text-center font-semibold text-slate-950 shadow-sm transition {txt}")
                                    } else {
                                        format!("{tap} flex flex-col items-center justify-center rounded-xl px-3.5 py-2 text-center font-medium text-slate-300 transition hover:bg-white/5 hover:text-white {txt}")
                                    }
                                }
                            >
                                <span>{move || t(locale.get(), Msg::PatientTabRoi)}</span>
                                <span class=move || if active_tab.get() == PatientTab::Roi {
                                    "mt-0.5 text-[11px] font-medium text-slate-900/80"
                                } else {
                                    "mt-0.5 text-[11px] font-normal text-slate-400"
                                }>
                                    {move || {
                                        let id = selected_id.get();
                                        let roi_queued_count = roi_map.with(|map| {
                                            map.get(&id)
                                                .map(|list| {
                                                    list.iter()
                                                        .filter(|r| {
                                                            matches!(
                                                                r.status,
                                                                RoiStatus::SignedReadyToSend { .. }
                                                                    | RoiStatus::Dispatched { .. }
                                                            )
                                                        })
                                                        .count()
                                                })
                                                .unwrap_or(0)
                                        });
                                        match roi_queued_count {
                                            0 => "No active requests".to_string(),
                                            1 => "1 active request".to_string(),
                                            n => format!("{n} active requests"),
                                        }
                                    }}
                                </span>
                            </button>
                        </div>
                    }
                    .into_any()
                }}

                {move || {
                    let active_id = selected_id.get();
                    match active_tab.get() {
                        PatientTab::Portals => {
                            let Some(patient) = charts.with_untracked(|map| map.get(&active_id).cloned()) else {
                                return view! {
                                    <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 text-sm text-slate-400">
                                        "Select a fictional sample profile above."
                                    </div>
                                }
                                .into_any();
                            };
                            view! {
                                <div id="patient-panel-portals" role="tabpanel" aria-labelledby="patient-tab-portals">
                                    <PatientEhrPortalsPanel
                                        patient=patient
                                        linked_portals=linked_portals
                                        charts=charts
                                        allergies_map=allergies_map
                                        demo_states=demo_states
                                        reset_tick=reset_tick
                                        simple_mode=Signal::derive(move || layout_prefs.get().simple_mode)
                                        text_scale=Signal::derive(move || layout_prefs.get().text_scale)
                                        on_records_updated=Callback::new(move |msg| {
                                            ehr_sync_banner.set(Some(msg));
                                        })
                                    />
                                </div>
                            }
                            .into_any()
                        }
                        PatientTab::Roi => {
                            let Some(patient) = charts.with_untracked(|map| map.get(&active_id).cloned()) else {
                                return view! {
                                    <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 text-sm text-slate-400">
                                        "Select a fictional sample profile above."
                                    </div>
                                }
                                .into_any();
                            };
                            view! {
                                <div id="patient-panel-roi" role="tabpanel" aria-labelledby="patient-tab-roi">
                                    <AutomatedRoiPanel
                                        patient=patient
                                        roi_map=roi_map
                                        reset_tick=reset_tick
                                    />
                                </div>
                            }
                            .into_any()
                        }
                        PatientTab::You => {
                            let active_id_you = active_id.clone();
                            view! {
                                {move || {
                                    let Some(patient) = charts.with(|map| map.get(&active_id_you).cloned()) else {
                                        return view! {
                                            <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 text-sm text-slate-400">
                                                "Select a fictional sample profile above."
                                            </div>
                                        }
                                        .into_any();
                                    };
                                    let state = demo_states.with(|map| {
                                        map.get(&patient.id)
                                            .cloned()
                                            .unwrap_or_else(|| default_patient_demo_state(&patient))
                                    });
                                    let patient_allergies = allergies_map
                                        .with(|map| map.get(&patient.id).cloned().unwrap_or_default());
                                    let active_thread = threads
                                        .get()
                                        .get(&patient.id)
                                        .filter(|t| !t.turns.is_empty())
                                        .cloned();
                                    let cited_ids: HashSet<String> = active_thread
                                        .as_ref()
                                        .map(AgentThread::latest_cited_ids)
                                        .unwrap_or_default();
                                    let selected_set: HashSet<String> =
                                        state.selected_record_ids.iter().cloned().collect();
                                    let selected_count = patient
                                        .records
                                        .iter()
                                        .filter(|r| selected_set.contains(&r.id))
                                        .count();
                                    let total_records = patient.records.len();
                                    let presets = default_patient_questions(&patient.id);
                                    let records_for_answer = patient.records.clone();
                                    let records_for_list = patient.records.clone();

                                    view! {
                                <div
                                    id="patient-panel-you"
                                    role="tabpanel"
                                    aria-labelledby="patient-tab-you"
                                    class=move || {
                                        let prefs = layout_prefs.get();
                                        let gap = match prefs.density {
                                            LayoutDensity::Compact => "gap-4",
                                            LayoutDensity::Balanced => "gap-6",
                                            LayoutDensity::Spacious => "gap-8",
                                        };
                                        if prefs.simple_mode {
                                            format!("flex flex-col {gap}")
                                        } else {
                                            format!("grid grid-cols-1 xl:grid-cols-12 items-start {gap}")
                                        }
                                    }
                                >
                                    // Quick jump pills inside Your Health (configurable via Layout)
                                    <nav
                                        aria-label="Jump to section"
                                        class=move || {
                                            let prefs = layout_prefs.get();
                                            if !prefs.show_jump_bar {
                                                "hidden"
                                            } else if prefs.simple_mode {
                                                "order-1 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-white/10 bg-slate-950/60 px-3 py-2 text-xs"
                                            } else {
                                                "xl:col-span-12 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-white/10 bg-slate-950/60 px-3 py-2 text-xs"
                                            }
                                        }
                                    >
                                        <div class="flex flex-wrap items-center gap-1.5">
                                            <span class="pe-1 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                                                {move || t(locale.get(), Msg::PhysicianJumpTo)}
                                            </span>
                                            <a href="#patient-summary" class="rounded-full border border-white/10 px-2.5 py-1 text-slate-200 transition hover:border-emerald-400/40 hover:text-white">
                                                {move || t(locale.get(), Msg::PatientJumpSummary)}
                                            </a>
                                            {move || layout_prefs.get().show_ask_section.then(|| view! {
                                                <a href="#patient-ask" class="rounded-full border border-white/10 px-2.5 py-1 text-slate-200 transition hover:border-cyan-400/40 hover:text-white">
                                                    {move || t(locale.get(), Msg::PatientJumpAsk)}
                                                </a>
                                            })}
                                            <a href="#patient-records" class="rounded-full border border-white/10 px-2.5 py-1 text-slate-200 transition hover:border-emerald-400/40 hover:text-white">
                                                {move || format!("{} ({total_records})", t(locale.get(), Msg::PatientJumpRecords))}
                                            </a>
                                            <a href="#patient-care-tasks" class="rounded-full border border-white/10 px-2.5 py-1 text-slate-200 transition hover:border-cyan-400/40 hover:text-white">
                                                "Care Tasks"
                                            </a>
                                            {move || layout_prefs.get().show_private_notes.then(|| view! {
                                                <a href="#patient-notes" class="rounded-full border border-white/10 px-2.5 py-1 text-slate-200 transition hover:border-white/30 hover:text-white">
                                                    {move || t(locale.get(), Msg::PatientJumpNotes)}
                                                </a>
                                            })}
                                        </div>
                                        <A
                                            href="/mental-health?tab=recovery"
                                            attr:class="inline-flex items-center gap-1 text-xs font-medium text-emerald-300 underline-offset-2 hover:underline"
                                        >
                                            <span>{move || t(locale.get(), Msg::PatientFindRecoveryLink)}</span>
                                            <span class="inline-block rtl:rotate-180" aria-hidden="true">"→"</span>
                                        </A>
                                    </nav>
                                    // Main Primary Column (Summary, Meds/Conditions, AI Record Assistant, Records)
                                    <div
                                        class=move || {
                                            let prefs = layout_prefs.get();
                                            let gap = match prefs.density {
                                                LayoutDensity::Compact => "gap-4",
                                                LayoutDensity::Balanced => "gap-6",
                                                LayoutDensity::Spacious => "gap-8",
                                            };
                                            if prefs.simple_mode {
                                                format!("flex flex-col {gap} min-w-0")
                                            } else {
                                                format!("xl:col-span-8 flex flex-col {gap} min-w-0")
                                            }
                                        }
                                    >
                                    // Summary & Next Visit Card
                                    <section id="patient-summary" class="order-2 scroll-mt-32 rounded-2xl border border-white/10 bg-white/[0.02] p-5 space-y-4">
                                        <div class="flex flex-wrap items-start justify-between gap-3">
                                            <div>
                                                <div class="flex flex-wrap items-center gap-2">
                                                    <h2 class="text-xl font-bold text-white">
                                                        {patient.display_name.clone()}
                                                    </h2>
                                                    <span class="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-300">
                                                        "Fictional Sample"
                                                    </span>
                                                </div>
                                                <p class="mt-1 text-xs text-slate-400">
                                                    {format!("Sample ID {} · {}", patient.mrn, patient.primary_focus)}
                                                </p>
                                            </div>
                                            {patient.visit.clone().map(|slot| view! {
                                                <div class="rounded-xl border border-cyan-400/25 bg-cyan-500/10 px-3.5 py-2 text-start sm:text-end">
                                                    <p class="font-mono text-xs font-semibold text-cyan-300">
                                                        {format!("Next Demo Visit · {} ({})", slot.starts_at, slot.modality)}
                                                    </p>
                                                    <p class="text-xs text-slate-200">{slot.reason}</p>
                                                </div>
                                            })}
                                        </div>
                                        <p class=move || format!("text-slate-100 {}", layout_prefs.get().text_scale.body_class())>
                                            <bdi dir="ltr">{patient.summary.clone()}</bdi>
                                        </p>
                                        <div class="flex flex-wrap items-center justify-between gap-3 border-t border-white/10 pt-3">
                                            <p class="text-xs text-slate-300">
                                                {format!(
                                                    "{} of {} synthetic records selected for your portable file & doctor packet.",
                                                    selected_count, total_records
                                                )}
                                            </p>
                                            <div class="flex flex-wrap gap-2">
                                                <button
                                                    type="button"
                                                    on:click=move |_| active_tab.set(PatientTab::Portals)
                                                    class="inline-flex min-h-[38px] items-center rounded-full border border-cyan-400/40 bg-cyan-500/10 px-3.5 py-1.5 text-xs font-semibold text-cyan-200 transition hover:bg-cyan-500/20"
                                                >
                                                    "Link Doctor Portals →"
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| active_tab.set(PatientTab::Shared)
                                                    class="inline-flex min-h-[38px] items-center gap-1 rounded-full border border-emerald-400/40 bg-emerald-500/15 px-3.5 py-1.5 text-xs font-semibold text-emerald-200 transition hover:bg-emerald-500/25"
                                                >
                                                    <span>{move || t(locale.get(), Msg::PatientReviewForDoctor)}</span>
                                                    <span class="inline-block rtl:rotate-180" aria-hidden="true">"→"</span>
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| active_tab.set(PatientTab::Roi)
                                                    class="inline-flex min-h-[38px] items-center rounded-full border border-white/15 bg-white/5 px-3.5 py-1.5 text-xs font-semibold text-slate-200 transition hover:border-emerald-400/40 hover:text-white"
                                                >
                                                    "Send Record Requests (ROI) →"
                                                </button>
                                            </div>
                                        </div>
                                        {(!patient_allergies.is_empty()).then(|| view! {
                                            <div class="flex flex-wrap items-center gap-2 border-t border-white/10 pt-3 text-xs">
                                                <span class="font-semibold uppercase tracking-wider text-rose-300 text-[11px]">
                                                    "Documented Allergies:"
                                                </span>
                                                {patient_allergies.iter().map(|alg| view! {
                                                    <span class="rounded-full border border-rose-400/35 bg-rose-500/10 px-2.5 py-0.5 text-[11px] text-rose-200">
                                                        {format!("{} ({})", alg.substance, alg.reaction)}
                                                    </span>
                                                }).collect_view()}
                                            </div>
                                        })}
                                    </section>

                                    // Medications & Conditions (configurable & single-column in Large/Simple mode)
                                    <div class=move || {
                                        let prefs = layout_prefs.get();
                                        if !prefs.show_meds_and_conditions {
                                            return "hidden".to_string();
                                        }
                                        if prefs.simple_mode || prefs.text_scale != PatientTextScale::Standard {
                                            "order-3 grid gap-5 grid-cols-1".to_string()
                                        } else {
                                            "order-3 grid gap-4 md:grid-cols-2".to_string()
                                        }
                                    }>
                                        <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-5">
                                            <h3 class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                                {move || t(locale.get(), Msg::PatientMedicationsHeading)}
                                            </h3>
                                            <ul class="mt-3 space-y-2.5">
                                                {patient
                                                    .medications
                                                    .iter()
                                                    .map(|med| {
                                                        view! {
                                                            <li class="rounded-xl border border-white/10 bg-slate-950/60 p-3.5">
                                                                <p class="text-sm font-semibold text-white">
                                                                    {format!("{} {}", med.name, med.dose)}
                                                                </p>
                                                                <p class="mt-0.5 text-xs text-slate-300">
                                                                    {med.schedule.clone()}
                                                                </p>
                                                                <p class="mt-1 text-[11px] text-slate-400">
                                                                    {format!("Sample purpose: {}", med.indication)}
                                                                </p>
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ul>
                                        </section>

                                        <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-5">
                                            <h3 class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                                                {move || t(locale.get(), Msg::PatientFocusAreasHeading)}
                                            </h3>
                                            <ul class="mt-3 space-y-2.5">
                                                {patient
                                                    .problems
                                                    .iter()
                                                    .map(|prob| {
                                                        let code = prob.code.clone();
                                                        view! {
                                                            <li class="rounded-xl border border-white/10 bg-slate-950/60 p-3.5">
                                                                <div class="flex flex-wrap items-start justify-between gap-2">
                                                                    <p class="text-sm font-semibold text-white">
                                                                        {prob.label.clone()}
                                                                    </p>
                                                                    <span class="shrink-0 text-[11px] text-emerald-300">
                                                                        {prob.status.clone()}
                                                                    </span>
                                                                </div>
                                                                {move || (!layout_prefs.get().simple_mode).then(|| view! {
                                                                    <p class="mt-1 font-mono text-[11px] text-slate-400">
                                                                        {format!("Chart code (ICD-10): {code}")}
                                                                    </p>
                                                                })}
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ul>
                                        </section>
                                    </div>

                                    // Ask About Your Synthetic Records (Bounded Agentic Chat Harness)
                                    <section
                                        id="patient-ask"
                                        class=move || {
                                            let prefs = layout_prefs.get();
                                            let vis = if prefs.show_ask_section { "" } else { "hidden " };
                                            let ord = match prefs.order {
                                                PatientSectionOrder::AskFirst => "order-4",
                                                PatientSectionOrder::RecordsFirst => "order-5",
                                            };
                                            format!("{vis}{ord} scroll-mt-32 rounded-2xl border border-cyan-400/25 bg-slate-900/50 p-5 space-y-4")
                                        }
                                    >
                                        <div class="flex flex-wrap items-start justify-between gap-3">
                                            <div>
                                                <p class="text-xs font-semibold uppercase tracking-widest text-cyan-300">
                                                    {move || if show_ai_traces.get() {
                                                        "Bounded Agentic Chat Harness (Patient Mode)"
                                                    } else {
                                                        "Private On-Device Helper"
                                                    }}
                                                </p>
                                                <h3 class=move || format!("mt-1 {}", layout_prefs.get().text_scale.heading_class())>
                                                    {move || t(locale.get(), Msg::PatientAskHeading)}
                                                </h3>
                                                <p class=move || format!("mt-1 text-slate-300 {}", layout_prefs.get().text_scale.detail_class())>
                                                    {move || if show_ai_traces.get() {
                                                        "Multi-step tool-calling explanation scoped strictly to this sample profile on-device. Clinician-only review drafts remain hidden and unmatched questions cite nothing."
                                                    } else {
                                                        "Ask a plain-language question about your medicines, labs, or visits. Everything stays privately on your device, and every answer points to the exact record it came from."
                                                    }}
                                                </p>
                                            </div>
                                            <div class="flex flex-wrap items-center gap-2 text-xs">
                                                {move || {
                                                    show_ai_traces.get().then(|| view! {
                                                        <label class="inline-flex items-center gap-1.5 text-slate-300">
                                                            <span class="text-[11px] text-slate-400">"Step budget"</span>
                                                            <select
                                                                aria-label="Patient agent step budget"
                                                                class="rounded-lg border border-white/15 bg-slate-950 px-2 py-1 font-mono text-[11px] text-slate-200 focus:border-emerald-400/60 focus:outline-none"
                                                                prop:value=move || step_budget.get().to_string()
                                                                on:change=move |ev| {
                                                                    if let Ok(parsed) = event_target_value(&ev).parse::<usize>() {
                                                                        step_budget.set(parsed.clamp(2, 6));
                                                                    }
                                                                }
                                                            >
                                                                <option value="2">"2 steps"</option>
                                                                <option value="4">"4 steps"</option>
                                                                <option value="6">"6 steps"</option>
                                                            </select>
                                                        </label>
                                                    })
                                                }}
                                                <AgentTraceToggleButton
                                                    show_traces=show_ai_traces
                                                    audience=AgentAudience::Patient
                                                />
                                                <button
                                                    type="button"
                                                    on:click=clear_active_thread
                                                    class="rounded-full border border-white/15 px-3 py-1 text-[11px] text-slate-300 transition hover:border-emerald-400/40 hover:text-white"
                                                >
                                                    "Clear thread"
                                                </button>
                                            </div>
                                        </div>

                                        {move || {
                                            show_ai_traces.get().then(|| view! {
                                                <AgentToolCatalogBar audience=AgentAudience::Patient />
                                            })
                                        }}

                                        {move || {
                                            llm_status.get().filter(|s| s.enabled).map(|status| {
                                                view! {
                                                    <LocalLlmStatusBanner
                                                        status=status
                                                        use_local_llm=use_local_llm
                                                        preparing=llm_preparing
                                                        prepare_notice=llm_prepare_notice
                                                        on_prepare=prepare_llm_now
                                                    />
                                                }
                                            })
                                        }}

                                        <AiProviderConnectBar
                                            config=byok_config
                                            audience=AgentAudience::Patient
                                            compact_default=true
                                        />

                                        <form on:submit=on_submit_question class="flex flex-col gap-2.5 sm:flex-row">
                                            <input
                                                type="text"
                                                aria-label="Ask a question about these synthetic sample records"
                                                placeholder=move || t(locale.get(), Msg::PatientAskPlaceholder)
                                                prop:value=move || question_input.get()
                                                on:input=move |ev| question_input.set(event_target_value(&ev))
                                                class="min-h-[44px] flex-1 rounded-xl border border-white/15 bg-slate-950 px-3.5 py-2.5 text-sm text-white placeholder:text-slate-400 focus:border-emerald-400/60 focus:outline-none focus:ring-1 focus:ring-emerald-400/50"
                                            />
                                            <button
                                                type="submit"
                                                disabled=move || llm_thinking.get()
                                                class="min-h-[44px] rounded-full bg-emerald-500 px-5 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-emerald-400 disabled:opacity-50"
                                            >
                                                {move || {
                                                    let loc = locale.get();
                                                    if llm_thinking.get() {
                                                        t(loc, Msg::PhysicianSynthesizing)
                                                    } else {
                                                        t(loc, Msg::PatientExplainButton)
                                                    }
                                                }}
                                            </button>
                                        </form>

                                        // Interactive Health Passport & Self-Diagnostics Guide quick-launch chips
                                        <div
                                            data-passport-guide-chips="true"
                                            class="rounded-xl border border-emerald-400/25 bg-emerald-500/[0.06] p-3 space-y-2"
                                        >
                                            <div class="flex flex-wrap items-center justify-between gap-2">
                                                <p class="text-[11px] font-semibold uppercase tracking-wider text-emerald-200">
                                                    "Health Passport & Self-Diagnostics Guide"
                                                </p>
                                                <div class="flex flex-wrap items-center gap-2 text-[11px]">
                                                    <button
                                                        type="button"
                                                        on:click=move |_| active_tab.set(PatientTab::Shared)
                                                        class="font-semibold text-cyan-200 underline decoration-cyan-400/50 underline-offset-2 hover:text-white"
                                                    >
                                                        "Open Health Passport →"
                                                    </button>
                                                    <A
                                                        href="/mental-health"
                                                        attr:class="font-semibold text-violet-200 underline decoration-violet-400/50 underline-offset-2 hover:text-white"
                                                    >
                                                        "Mental Health Self-Diagnostics →"
                                                    </A>
                                                    <A
                                                        href="/clinical/diabetes"
                                                        attr:class="font-semibold text-sky-200 underline decoration-sky-400/50 underline-offset-2 hover:text-white"
                                                    >
                                                        "Diabetes Panel →"
                                                    </A>
                                                </div>
                                            </div>
                                            <div class="flex flex-wrap gap-2">
                                                {[
                                                    "Guide me through setting up my Health Passport",
                                                    "What's missing before my next doctor visit?",
                                                    "Help me set up regular mental health self-diagnostics",
                                                    "Prepare my 1-page waiting-room handout",
                                                ]
                                                    .into_iter()
                                                    .map(|guide_q| {
                                                        view! {
                                                            <button
                                                                type="button"
                                                                disabled=move || llm_thinking.get()
                                                                on:click=move |_| {
                                                                    let q = guide_q.to_string();
                                                                    question_input.set(q.clone());
                                                                    ask_patient_question(q);
                                                                }
                                                                class="min-h-[36px] rounded-full border border-emerald-400/35 bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-100 transition hover:bg-emerald-500/25 disabled:cursor-not-allowed disabled:opacity-50"
                                                            >
                                                                {guide_q}
                                                            </button>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </div>
                                        </div>

                                        <div class="flex flex-wrap gap-2">
                                            {presets
                                                .iter()
                                                .copied()
                                                .chain([
                                                    "Explain my active medications and next visit",
                                                    "Schedule a refill & lab reminder for next week",
                                                    "Add a question for my next doctor visit",
                                                    "Recap earlier working notes",
                                                ])
                                                .map(|preset| {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            disabled=move || llm_thinking.get()
                                                            on:click=move |_| {
                                                                let q = preset.to_string();
                                                                question_input.set(q.clone());
                                                                ask_patient_question(q);
                                                            }
                                                            class="min-h-[36px] rounded-full border border-white/15 bg-slate-950/70 px-3 py-1.5 text-xs text-slate-200 transition hover:border-emerald-400/45 hover:text-white disabled:cursor-not-allowed disabled:opacity-50"
                                                        >
                                                            {preset}
                                                        </button>
                                                    }
                                                })
                                                .collect_view()}
                                        </div>

                                        {move || llm_thinking.get().then(|| view! {
                                            <div
                                                role="status"
                                                aria-live="polite"
                                                class="flex items-center gap-2 rounded-xl border border-emerald-400/25 bg-emerald-500/10 px-3.5 py-2.5 text-xs text-emerald-100"
                                            >
                                                <span
                                                    aria-hidden="true"
                                                    class="inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-emerald-300/30 border-t-emerald-300"
                                                />
                                                <span>
                                                    {move || {
                                                        let cfg = byok_config.get();
                                                        if cfg.is_external_provider() {
                                                            format!(
                                                                "Running client-side tool calls with {} ({})…",
                                                                cfg.provider.short_label(),
                                                                cfg.effective_model()
                                                            )
                                                        } else {
                                                            "Synthesizing record-cited explanation on-device…".to_string()
                                                        }
                                                    }}
                                                </span>
                                            </div>
                                        })}

                                        {move || llm_error.get().map(|msg| view! {
                                            <p role="status" aria-live="polite" class="text-xs text-amber-200">
                                                {msg}
                                            </p>
                                        })}

                                        <div aria-live="polite" aria-label="Patient record answer">
                                            {active_thread.map(|thread| view! {
                                                <AgenticThreadView
                                                    thread=thread
                                                    active_record=focused_record_id
                                                    show_traces=show_ai_traces
                                                    records=Some(records_for_answer)
                                                    anchor_prefix="patient-record"
                                                    on_select_record=Some(jump_to_record)
                                                />
                                            })}
                                        </div>
                                    </section>

                                    // Records Timeline with Explicit "Include for My Doctor" Toggle
                                    <section
                                        id="patient-records"
                                        class=move || {
                                            let prefs = layout_prefs.get();
                                            let vis = if prefs.show_records_section { "" } else { "hidden " };
                                            let ord = match prefs.order {
                                                PatientSectionOrder::AskFirst => "order-5",
                                                PatientSectionOrder::RecordsFirst => "order-4",
                                            };
                                            format!("{vis}{ord} scroll-mt-32 rounded-2xl border border-white/10 bg-white/[0.02] p-5 space-y-4")
                                        }
                                    >
                                        <div class="flex flex-wrap items-center justify-between gap-2">
                                            <div>
                                                <h3 class="text-lg font-semibold text-white">
                                                    {move || t(locale.get(), Msg::PatientRecordsHeading)}
                                                </h3>
                                                <p class="text-xs text-slate-300">
                                                    "Toggle any record to include or exclude it from your For My Doctor summary packet."
                                                </p>
                                            </div>
                                            <span class="rounded-full border border-white/10 bg-slate-950 px-3 py-1 font-mono text-xs text-slate-300">
                                                {format!("{selected_count}/{total_records} selected")}
                                            </span>
                                        </div>

                                        {move || {
                                            let loc = locale.get();
                                            (loc != Locale::En).then(|| view! {
                                                <p
                                                    role="note"
                                                    class="rounded-xl border border-cyan-400/25 bg-cyan-500/10 px-3.5 py-2 text-xs text-cyan-100"
                                                >
                                                    {t(loc, Msg::CitationSourceLanguageNote)}
                                                </p>
                                            })
                                        }}

                                        <div class="space-y-3">
                                            {move || {
                                                let focused_id = focused_record_id.get();
                                                records_for_list
                                                    .iter()
                                                    .cloned()
                                                    .map(|rec| {
                                                        let is_selected = selected_set.contains(&rec.id);
                                                        let is_cited = cited_ids.contains(&rec.id);
                                                        let is_focused = focused_id.as_deref() == Some(rec.id.as_str());
                                                        let rec_id_toggle = rec.id.clone();
                                                        view! {
                                                            <PatientRecordCard
                                                                record=rec
                                                                is_selected=is_selected
                                                                is_cited=is_cited
                                                                is_focused=is_focused
                                                                on_toggle=Callback::new(move |_| toggle_record_selection(rec_id_toggle.clone()))
                                                                on_clear_focus=Callback::new(move |_| focused_record_id.set(None))
                                                            />
                                                        }
                                                    })
                                                    .collect_view()
                                            }}
                                        </div>
                                    </section>
                                    </div>

                                    // Sticky Right Utility Sidebar (Care Tasks & Browser Alarms + Private Notes)
                                    <aside
                                        data-patient-utility-sidebar="true"
                                        aria-label="Care tasks and private notes"
                                        class=move || {
                                            let prefs = layout_prefs.get();
                                            let gap = match prefs.density {
                                                LayoutDensity::Compact => "space-y-4",
                                                LayoutDensity::Balanced => "space-y-6",
                                                LayoutDensity::Spacious => "space-y-8",
                                            };
                                            if prefs.simple_mode {
                                                format!("{gap} min-w-0")
                                            } else {
                                                format!(
                                                    "xl:col-span-4 xl:sticky xl:top-[128px] xl:self-start xl:max-h-[calc(100vh-9rem)] xl:overflow-y-auto {gap} min-w-0"
                                                )
                                            }
                                        }
                                    >
                                    // Personal Care Tasks & Reminders (calm collapsible details in Simple Mode)
                                    <div id="patient-care-tasks" class="scroll-mt-32">
                                        {move || if layout_prefs.get().simple_mode {
                                            view! {
                                                <details class="rounded-2xl border border-white/15 bg-slate-900/70 p-4">
                                                    <summary class="cursor-pointer select-none text-base font-semibold text-cyan-200">
                                                        "Optional: My Care Tasks & Calendar Reminders ▾"
                                                    </summary>
                                                    <div class="mt-3">
                                                        <CareTasksPanel
                                                            tasks=care_tasks
                                                            active_patient_id=active_patient_id_sig
                                                            active_patient_name=active_patient_name_sig
                                                            audience=AgentAudience::Patient
                                                        />
                                                    </div>
                                                </details>
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <CareTasksPanel
                                                    tasks=care_tasks
                                                    active_patient_id=active_patient_id_sig
                                                    active_patient_name=active_patient_name_sig
                                                    audience=AgentAudience::Patient
                                                />
                                            }
                                            .into_any()
                                        }}
                                    </div>

                                    // Device-Only Private Notes (Always Excluded From Doctor Packet)
                                    <section
                                        id="patient-notes"
                                        class=move || {
                                            if layout_prefs.get().show_private_notes {
                                                "scroll-mt-32 rounded-2xl border border-white/10 bg-white/[0.02] p-5 space-y-4"
                                            } else {
                                                "hidden"
                                            }
                                        }
                                    >
                                        <div class="flex flex-wrap items-center justify-between gap-2">
                                            <div>
                                                <h3 class="text-base font-semibold text-white">
                                                    {move || t(locale.get(), Msg::PatientPrivateNotesHeading)}
                                                </h3>
                                                <p class="text-xs text-slate-300">
                                                    {move || if vault_enabled.get() {
                                                        "Private notes are stored encrypted on this device only and are automatically excluded from doctor packets."
                                                    } else {
                                                        "Private notes stay strictly on this screen in browser demo memory and are automatically excluded from doctor packets."
                                                    }}
                                                </p>
                                            </div>
                                            <span class="rounded-full border border-slate-600/50 bg-slate-900 px-2.5 py-1 text-[11px] font-medium text-slate-300">
                                                {move || t(locale.get(), Msg::PatientAlwaysExcluded)}
                                            </span>
                                        </div>

                                        <ul class="space-y-2">
                                            {state
                                                .personal_notes
                                                .iter()
                                                .map(|note| {
                                                    let note_id = note.id.clone();
                                                    let active_pid = patient.id.clone();
                                                    view! {
                                                        <li class="flex items-start justify-between gap-3 rounded-xl border border-white/10 bg-slate-950/60 p-3.5">
                                                            <div>
                                                                <p class="text-[11px] font-medium text-slate-400">
                                                                    {note.created_label.clone()}
                                                                </p>
                                                                <p class="mt-1 text-xs leading-relaxed text-slate-200">
                                                                    {note.body.clone()}
                                                                </p>
                                                            </div>
                                                            <button
                                                                type="button"
                                                                on:click=move |_| {
                                                                    demo_states.update(|map| {
                                                                        if let Some(st) = map.get_mut(&active_pid) {
                                                                            st.personal_notes.retain(|n| n.id != note_id);
                                                                        }
                                                                    });
                                                                    persist_private_notes(&active_pid);
                                                                }
                                                                class="min-h-[36px] shrink-0 rounded-lg border border-white/15 px-3 py-1 text-[11px] text-slate-300 transition hover:border-rose-400/40 hover:text-rose-200"
                                                            >
                                                                "Remove"
                                                            </button>
                                                        </li>
                                                    }
                                                })
                                                .collect_view()}
                                        </ul>

                                        <form on:submit=on_add_private_note class="flex flex-col gap-2 sm:flex-row xl:flex-col">
                                            <input
                                                type="text"
                                                aria-label="Add a fictional private demo note"
                                                placeholder="Add a fictional private demo note (do not enter real PHI)..."
                                                prop:value=move || new_private_note.get()
                                                on:input=move |ev| new_private_note.set(event_target_value(&ev))
                                                class="min-h-[42px] min-w-0 flex-1 rounded-xl border border-white/15 bg-slate-950 px-3.5 py-2 text-xs text-white placeholder:text-slate-500 focus:border-emerald-400/50 focus:outline-none"
                                            />
                                            <button
                                                type="submit"
                                                class="min-h-[42px] shrink-0 rounded-full border border-white/20 bg-white/5 px-4 py-2 text-xs font-semibold text-slate-100 transition hover:bg-white/10"
                                            >
                                                "Add private note"
                                            </button>
                                        </form>
                                    </section>
                                    </aside>
                                </div>
                            }
                            .into_any()
                                }}
                            }
                            .into_any()
                        }
                        PatientTab::Shared => {
                            let active_id_shared = active_id.clone();
                            view! {
                                {move || {
                                    let Some(patient) = charts.with(|map| map.get(&active_id_shared).cloned()) else {
                                        return view! {
                                            <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-6 text-sm text-slate-400">
                                                "Select a fictional sample profile above."
                                            </div>
                                        }
                                        .into_any();
                                    };
                                    let state = demo_states.with(|map| {
                                        map.get(&patient.id)
                                            .cloned()
                                            .unwrap_or_else(|| default_patient_demo_state(&patient))
                                    });
                                    let patient_allergies = allergies_map
                                        .with(|map| map.get(&patient.id).cloned().unwrap_or_default());
                                    let patient_portals = linked_portals
                                        .with(|map| map.get(&patient.id).cloned().unwrap_or_default());
                                    let preview = build_doctor_share_preview(&patient, &state);
                                    let active_pid_note = patient.id.clone();
                                    let active_pid_send = patient.id.clone();
                                    let active_pid_withdraw = patient.id.clone();
                                    let active_pid_q = patient.id.clone();
                                    let default_conn = default_patient_demo_state(&patient).connection;
                                    let paused_conn = DemoConnectionState::Paused {
                                        practice_name: "Dabney.moe Synthetic Clinic".into(),
                                    };
                                    let delivery = state.delivery_status;
                                    let can_send = preview.sharing_enabled
                                        && (!preview.shared_records.is_empty()
                                            || !preview.visit_note.is_empty()
                                            || !preview.visit_questions.is_empty());
                                    let sent_records_count = preview.shared_records.len();
                                    let sent_questions_count = preview.visit_questions.len();

                                    let connection_mode_help = match &state.connection {
                                        DemoConnectionState::Connected { .. } => {
                                            "Connected: Your clinic link is active, and you choose when to prepare and send each visit packet — nothing is sent automatically."
                                        }
                                        DemoConnectionState::Paused { .. } => {
                                            "Pause sharing: Keeps your clinic link saved, but temporarily locks sending new packets until you switch back to Connected."
                                        }
                                        DemoConnectionState::Standalone => {
                                            "Standalone (no clinic): Completely unlinked from any clinic — use Curie Mobile solely for your own personal tracking."
                                        }
                                    };

                                    view! {
                                <div
                                    id="patient-panel-shared"
                                    role="tabpanel"
                                    aria-labelledby="patient-tab-shared"
                                    class="space-y-6"
                                >
                                    // Portable Shareable Health Passport File (persist & share with ANY doctor or person)
                                    <PortablePassportSection
                                        patient=patient.clone()
                                        state=state.clone()
                                        allergies=patient_allergies
                                        linked_portals=patient_portals
                                        audience=passport_audience
                                        emergency_note=emergency_note
                                        reset_tick=reset_tick
                                        simple_mode=Signal::derive(move || layout_prefs.get().simple_mode)
                                        text_scale=Signal::derive(move || layout_prefs.get().text_scale)
                                        on_restore_passport=restore_from_passport
                                    />

                                    // Things I'm Tired of Explaining (Shown Up Front in Handouts & Exports)
                                    {
                                        let active_pid_things = patient.id.clone();
                                        view! {
                                            <section class="rounded-2xl border border-cyan-400/25 bg-cyan-500/[0.04] p-5 space-y-3">
                                                <div>
                                                    <h3 class="text-base font-semibold text-white">
                                                        {move || t(locale.get(), Msg::PassportThingsHeading)}
                                                    </h3>
                                                    <p class="mt-0.5 text-xs text-slate-300">
                                                        "Add allergies, medication reactions, or care preferences you never want to re-explain at every new appointment. These appear right at the top of your 1-Page Handout and Passport."
                                                    </p>
                                                </div>
                                                {(!state.things_to_know.is_empty()).then(|| view! {
                                                    <ul class="space-y-2">
                                                        {state
                                                            .things_to_know
                                                            .iter()
                                                            .enumerate()
                                                            .map(|(idx, point)| {
                                                                let pid = active_pid_things.clone();
                                                                view! {
                                                                    <li class="flex items-center justify-between gap-3 rounded-xl border border-cyan-400/20 bg-slate-950/70 px-3.5 py-2.5 text-xs text-slate-100">
                                                                        <bdi dir="ltr">{point.clone()}</bdi>
                                                                        <button
                                                                            type="button"
                                                                            on:click=move |_| {
                                                                                demo_states.update(|map| {
                                                                                    if let Some(st) = map.get_mut(&pid) {
                                                                                        if idx < st.things_to_know.len() {
                                                                                            st.things_to_know.remove(idx);
                                                                                        }
                                                                                    }
                                                                                });
                                                                            }
                                                                            class="shrink-0 rounded-lg border border-white/15 px-2.5 py-1 text-[11px] text-slate-300 hover:border-rose-400/40 hover:text-rose-200"
                                                                        >
                                                                            "Remove"
                                                                        </button>
                                                                    </li>
                                                                }
                                                            })
                                                            .collect_view()}
                                                    </ul>
                                                })}
                                                <form on:submit=on_add_thing_to_know class="flex flex-col gap-2 sm:flex-row">
                                                    <input
                                                        type="text"
                                                        aria-label=move || t(locale.get(), Msg::PassportThingsHeading)
                                                        placeholder=move || t(locale.get(), Msg::PassportThingsPlaceholder)
                                                        prop:value=move || new_thing_to_know.get()
                                                        on:input=move |ev| new_thing_to_know.set(event_target_value(&ev))
                                                        class="min-h-[42px] flex-1 rounded-xl border border-white/15 bg-slate-950 px-3.5 py-2 text-xs text-white placeholder:text-slate-400 focus:border-cyan-400/60 focus:outline-none"
                                                    />
                                                    <button
                                                        type="submit"
                                                        class="min-h-[42px] rounded-full border border-cyan-400/40 bg-cyan-500/15 px-4 py-2 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/25"
                                                    >
                                                        {move || t(locale.get(), Msg::PassportThingsAdd)}
                                                    </button>
                                                </form>
                                            </section>
                                        }
                                    }
                                    // Practice Connection Control (collapsed into details in Simple Mode to reduce clutter)
                                    <section class=move || if layout_prefs.get().simple_mode {
                                        "hidden"
                                    } else {
                                        "rounded-2xl border border-white/10 bg-white/[0.02] p-5 space-y-4"
                                    }>
                                        <div class="flex flex-wrap items-start justify-between gap-3">
                                            <div>
                                                <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                                                    "Patient-Controlled Practice Connection (Simulated)"
                                                </p>
                                                <h2 class="mt-1 text-lg font-semibold text-white">
                                                    {state.connection.practice_label()}
                                                </h2>
                                                <p class="mt-1 text-xs text-slate-300">
                                                    "Nothing is ever shared automatically. Pause or disconnect at any time to see how sharing controls behave."
                                                </p>
                                            </div>
                                            <span class=if state.connection.allows_sharing() {
                                                "rounded-full border border-emerald-400/40 bg-emerald-500/15 px-3 py-1 text-xs font-semibold text-emerald-300"
                                            } else {
                                                "rounded-full border border-amber-400/40 bg-amber-500/15 px-3 py-1 text-xs font-semibold text-amber-200"
                                            }>
                                                {state.connection.label()}
                                            </span>
                                        </div>
                                        <div class="flex flex-wrap gap-2">
                                            <button
                                                type="button"
                                                aria-pressed=matches!(state.connection, DemoConnectionState::Connected { .. })
                                                on:click=move |_| set_connection_mode(default_conn.clone())
                                                class=if matches!(state.connection, DemoConnectionState::Connected { .. }) {
                                                    "min-h-[40px] rounded-full bg-emerald-500 px-4 py-2 text-xs font-semibold text-slate-950"
                                                } else {
                                                    "min-h-[40px] rounded-full border border-white/15 px-4 py-2 text-xs font-medium text-slate-200 hover:bg-white/5"
                                                }
                                            >
                                                "Connected (demo)"
                                            </button>
                                            <button
                                                type="button"
                                                aria-pressed=matches!(state.connection, DemoConnectionState::Paused { .. })
                                                on:click=move |_| set_connection_mode(paused_conn.clone())
                                                class=if matches!(state.connection, DemoConnectionState::Paused { .. }) {
                                                    "min-h-[40px] rounded-full bg-amber-400 px-4 py-2 text-xs font-semibold text-slate-950"
                                                } else {
                                                    "min-h-[40px] rounded-full border border-white/15 px-4 py-2 text-xs font-medium text-slate-200 hover:bg-white/5"
                                                }
                                            >
                                                "Pause sharing"
                                            </button>
                                            <button
                                                type="button"
                                                aria-pressed=matches!(state.connection, DemoConnectionState::Standalone)
                                                on:click=move |_| set_connection_mode(DemoConnectionState::Standalone)
                                                class=if matches!(state.connection, DemoConnectionState::Standalone) {
                                                    "min-h-[40px] rounded-full bg-cyan-400 px-4 py-2 text-xs font-semibold text-slate-950"
                                                } else {
                                                    "min-h-[40px] rounded-full border border-white/15 px-4 py-2 text-xs font-medium text-slate-200 hover:bg-white/5"
                                                }
                                            >
                                                "Standalone (no clinic)"
                                            </button>
                                        </div>
                                        <p
                                            role="status"
                                            aria-live="polite"
                                            class="rounded-xl border border-white/10 bg-slate-950/60 px-3.5 py-2.5 text-xs text-slate-200"
                                        >
                                            {connection_mode_help}
                                        </p>
                                    </section>

                                    // Visit Note & Questions Editor
                                    <section class="rounded-2xl border border-white/10 bg-white/[0.02] p-5 space-y-4">
                                        <div>
                                            <h3 class="text-base font-semibold text-white">
                                                "Your Note & Questions for the Demo Visit"
                                            </h3>
                                            <p class="mt-0.5 text-xs text-slate-300">
                                                "Edit the synthetic visit note or add sample questions below. Demo only—do not enter real PHI."
                                            </p>
                                        </div>
                                        <textarea
                                            rows="3"
                                            aria-label="Synthetic visit note for demo clinician"
                                            placeholder="Fictional visit note (do not enter real personal health information)..."
                                            prop:value=state.visit_note.clone()
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                let pid = active_pid_note.clone();
                                                demo_states.update(|map| {
                                                    if let Some(st) = map.get_mut(&pid) {
                                                        st.visit_note = val;
                                                        st.delivery_status = ShareDeliveryStatus::Draft;
                                                    }
                                                });
                                            }
                                            class="w-full rounded-xl border border-white/15 bg-slate-950 p-3 text-sm text-white placeholder:text-slate-500 focus:border-emerald-400/60 focus:outline-none"
                                        />

                                        <div class="space-y-2">
                                            <p class="text-xs font-semibold uppercase tracking-wider text-slate-300">
                                                "Visit Questions"
                                            </p>
                                            <ul class="space-y-2">
                                                {state
                                                    .visit_questions
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(idx, q)| {
                                                        let pid = active_pid_q.clone();
                                                        view! {
                                                            <li class="flex items-center justify-between gap-3 rounded-xl border border-white/10 bg-slate-950/60 px-3.5 py-2.5 text-xs text-slate-100">
                                                                <span>{q.clone()}</span>
                                                                <button
                                                                    type="button"
                                                                    on:click=move |_| {
                                                                        demo_states.update(|map| {
                                                                            if let Some(st) = map.get_mut(&pid) {
                                                                                if idx < st.visit_questions.len() {
                                                                                    st.visit_questions.remove(idx);
                                                                                    st.delivery_status = ShareDeliveryStatus::Draft;
                                                                                }
                                                                            }
                                                                        });
                                                                    }
                                                                    class="shrink-0 rounded-lg border border-white/15 px-2.5 py-1 text-[11px] text-slate-300 hover:border-rose-400/40 hover:text-rose-200"
                                                                >
                                                                    "Remove"
                                                                </button>
                                                            </li>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </ul>

                                            <form on:submit=on_add_visit_question class="flex flex-col gap-2 sm:flex-row">
                                                <input
                                                    type="text"
                                                    aria-label="Add a fictional question for the demo visit"
                                                    placeholder="Add a fictional demo question (no real PHI)..."
                                                    prop:value=move || new_visit_question.get()
                                                    on:input=move |ev| new_visit_question.set(event_target_value(&ev))
                                                    class="min-h-[42px] flex-1 rounded-xl border border-white/15 bg-slate-950 px-3.5 py-2 text-xs text-white placeholder:text-slate-500 focus:border-emerald-400/50 focus:outline-none"
                                                />
                                                <button
                                                    type="submit"
                                                    class="min-h-[42px] rounded-full border border-emerald-400/40 bg-emerald-500/15 px-4 py-2 text-xs font-semibold text-emerald-200 hover:bg-emerald-500/25"
                                                >
                                                    "Add question"
                                                </button>
                                            </form>
                                        </div>
                                    </section>

                                    // Exact Clinician-Visible Visit Packet Preview (tucked into expandable details in Simple Mode)
                                    {move || if layout_prefs.get().simple_mode {
                                        view! {
                                            <details class="rounded-2xl border border-white/15 bg-slate-900/70 p-4">
                                                <summary class="cursor-pointer select-none text-base font-semibold text-emerald-200">
                                                    "Optional: Inspect Full Clinic Packet & Simulated Send ▾"
                                                </summary>
                                                <div class="mt-4">
                                                    <SharePacketPreviewCard
                                                        preview=preview.clone()
                                                        delivery=delivery
                                                        can_send=can_send
                                                        on_toggle_record=Callback::new(toggle_record_selection)
                                                        on_select_record=jump_to_record
                                                        on_simulate_send=Callback::new({
                                                            let pid = active_pid_send.clone();
                                                            move |_| {
                                                                demo_states.update(|map| {
                                                                    if let Some(st) = map.get_mut(&pid) {
                                                                        st.delivery_status =
                                                                            ShareDeliveryStatus::SimulatedLocalSend {
                                                                                sent_record_count: sent_records_count,
                                                                                question_count: sent_questions_count,
                                                                            };
                                                                    }
                                                                });
                                                            }
                                                        })
                                                        on_withdraw=Callback::new({
                                                            let pid = active_pid_withdraw.clone();
                                                            move |_| {
                                                                demo_states.update(|map| {
                                                                    if let Some(st) = map.get_mut(&pid) {
                                                                        st.delivery_status =
                                                                            ShareDeliveryStatus::Withdrawn;
                                                                    }
                                                                });
                                                            }
                                                        })
                                                        on_back_to_records=Callback::new(move |_| {
                                                            active_tab.set(PatientTab::You);
                                                        })
                                                    />
                                                </div>
                                            </details>
                                        }
                                        .into_any()
                                    } else {
                                        view! {
                                            <SharePacketPreviewCard
                                                preview=preview.clone()
                                                delivery=delivery
                                                can_send=can_send
                                                on_toggle_record=Callback::new(toggle_record_selection)
                                                on_select_record=jump_to_record
                                                on_simulate_send=Callback::new({
                                                    let pid = active_pid_send.clone();
                                                    move |_| {
                                                        demo_states.update(|map| {
                                                            if let Some(st) = map.get_mut(&pid) {
                                                                st.delivery_status =
                                                                    ShareDeliveryStatus::SimulatedLocalSend {
                                                                        sent_record_count: sent_records_count,
                                                                        question_count: sent_questions_count,
                                                                    };
                                                            }
                                                        });
                                                    }
                                                })
                                                on_withdraw=Callback::new({
                                                    let pid = active_pid_withdraw.clone();
                                                    move |_| {
                                                        demo_states.update(|map| {
                                                            if let Some(st) = map.get_mut(&pid) {
                                                                st.delivery_status =
                                                                    ShareDeliveryStatus::Withdrawn;
                                                            }
                                                        });
                                                    }
                                                })
                                                on_back_to_records=Callback::new(move |_| {
                                                    active_tab.set(PatientTab::You);
                                                })
                                            />
                                        }
                                        .into_any()
                                    }}
                                </div>
                            }
                            .into_any()
                                }}
                            }
                            .into_any()
                        }
                    }
                }}
            </div>
        </div>

        <Footer />
    }
}

#[component]
fn PatientRecordCard(
    record: ChartRecord,
    is_selected: bool,
    is_cited: bool,
    is_focused: bool,
    on_toggle: Callback<()>,
    on_clear_focus: Callback<()>,
) -> impl IntoView {
    let locale = use_locale();
    let anchor_id = record_anchor_id("patient-record", &record.id);
    let kind_cls = record_kind_badge_class(record.kind);
    let container_cls = if is_focused {
        "scroll-mt-32 rounded-xl border border-emerald-300 bg-emerald-500/[0.14] p-4 ring-2 ring-emerald-400/80 shadow-lg shadow-emerald-500/10 transition"
    } else if is_selected {
        "scroll-mt-32 rounded-xl border border-emerald-400/50 bg-emerald-500/[0.07] p-4 transition"
    } else if is_cited {
        "scroll-mt-32 rounded-xl border border-cyan-400/50 bg-cyan-500/[0.06] p-4 transition"
    } else {
        "scroll-mt-32 rounded-xl border border-white/10 bg-slate-950/60 p-4 transition"
    };

    view! {
        <article id=anchor_id class=container_cls>
            <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex flex-wrap items-center gap-2">
                    <span class="rounded bg-white/10 px-2 py-0.5 font-mono text-xs font-medium text-slate-200">
                        {record.id}
                    </span>
                    <span class=format!("rounded-full border px-2.5 py-0.5 text-[11px] font-semibold {kind_cls}")>
                        {record.kind.label()}
                    </span>
                    {record.confidentiality.is_part2_sud().then(|| view! {
                        <span class="inline-flex items-center gap-0.5 rounded-full border border-amber-400/45 bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-amber-200">
                            <span>{record.confidentiality.short_badge()}</span>
                            <InfoTip
                                term="42 CFR Part 2"
                                text="Extra federal privacy lock for substance-use records. Hidden from doctor handouts, Passport exports, and AI tools unless you explicitly opt in."
                            />
                        </span>
                    })}
                    {is_cited.then(|| view! {
                        <span class="rounded-full border border-cyan-400/40 bg-cyan-500/15 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-cyan-200">
                            "Cited"
                        </span>
                    })}
                    {is_focused.then(|| view! {
                        <span class="rounded-full border border-emerald-300/60 bg-emerald-400/20 px-2.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-emerald-100">
                            {move || t(locale.get(), Msg::CitationFocusedBadge)}
                        </span>
                    })}
                </div>
                <span class="font-mono text-xs text-slate-400">
                    {format!("{} · {}", record.recorded_at, record.source_label)}
                </span>
            </div>

            {is_focused.then(|| view! {
                <div class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-emerald-300/35 bg-slate-950/70 px-3 py-1.5 text-[11px]">
                    <span class="text-emerald-100">
                        "Jumped here from a chart citation."
                    </span>
                    <div class="flex items-center gap-2">
                        <a
                            href="#patient-ask"
                            class="rounded-full border border-emerald-400/40 bg-emerald-500/15 px-2.5 py-0.5 font-semibold text-emerald-200 transition hover:bg-emerald-500/25 hover:text-white"
                        >
                            {move || t(locale.get(), Msg::PhysicianBackToQa)}
                        </a>
                        <button
                            type="button"
                            on:click=move |_| on_clear_focus.run(())
                            class="rounded-full border border-white/15 px-2.5 py-0.5 font-medium text-slate-300 transition hover:border-white/30 hover:text-white"
                        >
                            {move || t(locale.get(), Msg::PhysicianClearFocus)}
                        </button>
                    </div>
                </div>
            })}

            <h4 class="mt-2.5 text-sm font-semibold text-white"><bdi dir="ltr">{record.title}</bdi></h4>
            <p class="mt-1.5 text-xs leading-relaxed text-slate-300"><bdi dir="ltr">{record.body}</bdi></p>

            {(!record.key_values.is_empty()).then(|| view! {
                <dl class="mt-3 flex flex-wrap gap-2">
                    {record
                        .key_values
                        .into_iter()
                        .map(|(k, v)| {
                            view! {
                                <div class="rounded-lg border border-white/10 bg-slate-900/80 px-2.5 py-1 text-xs">
                                    <dt class="inline text-slate-400">{format!("{k}: ")}</dt>
                                    <dd class="inline font-semibold text-slate-100">{v}</dd>
                                </div>
                            }
                        })
                        .collect_view()}
                </dl>
            })}

            <div class="mt-3.5 flex flex-wrap items-center justify-between gap-2 border-t border-white/10 pt-3">
                <span class="text-[11px] text-slate-300">
                    {if is_selected {
                        "Marked for your For My Doctor summary packet"
                    } else {
                        "Kept private on your health timeline"
                    }}
                </span>
                <button
                    type="button"
                    aria-pressed=is_selected
                    on:click=move |_| on_toggle.run(())
                    class=if is_selected {
                        "min-h-[38px] rounded-full bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                    } else {
                        "min-h-[38px] rounded-full border border-white/20 bg-white/5 px-3.5 py-1.5 text-xs font-semibold text-slate-100 transition hover:border-emerald-400/50 hover:bg-emerald-500/15"
                    }
                >
                    {move || {
                        let loc = locale.get();
                        if is_selected {
                            format!("{} ✓", t(loc, Msg::PatientIncludedForDoctor))
                        } else {
                            format!("+ {}", t(loc, Msg::PatientIncludeForDoctor))
                        }
                    }}
                </button>
            </div>
        </article>
    }
}

#[component]
fn SharePacketPreviewCard(
    preview: SharePacketPreview,
    delivery: ShareDeliveryStatus,
    can_send: bool,
    on_toggle_record: Callback<String>,
    on_select_record: Callback<String>,
    on_simulate_send: Callback<()>,
    on_withdraw: Callback<()>,
    on_back_to_records: Callback<()>,
) -> impl IntoView {
    let status_cls = match delivery {
        ShareDeliveryStatus::Draft => "border-cyan-400/35 bg-cyan-500/10 text-cyan-200",
        ShareDeliveryStatus::SimulatedLocalSend { .. } => {
            "border-emerald-400/40 bg-emerald-500/15 text-emerald-200"
        }
        ShareDeliveryStatus::Withdrawn => "border-amber-400/40 bg-amber-500/15 text-amber-200",
    };

    view! {
        <section class="rounded-2xl border border-emerald-400/30 bg-slate-900/70 p-5 space-y-4">
            <div class="flex flex-wrap items-start justify-between gap-3 border-b border-white/10 pb-3">
                <div>
                    <p class="text-xs font-semibold uppercase tracking-widest text-emerald-300">
                        "Exact Visit Packet Preview"
                    </p>
                    <h3 class="mt-1 text-lg font-semibold text-white">
                        {format!("For {} · {}", preview.patient_display_name, preview.patient_mrn)}
                    </h3>
                    <p class="mt-0.5 text-xs text-slate-300">
                        {format!("Destination (simulated): {}", preview.practice_label)}
                    </p>
                </div>
                <span
                    aria-live="polite"
                    class=format!("rounded-full border px-3 py-1 text-xs font-semibold {status_cls}")
                >
                    {delivery.badge_label()}
                </span>
            </div>

            <div class="rounded-xl border border-emerald-400/25 bg-emerald-500/[0.06] px-3.5 py-2.5 text-xs text-emerald-100">
                {preview.synthetic_disclaimer}
            </div>

            // Privacy Boundary Summary
            <div class="grid gap-2.5 sm:grid-cols-3 text-xs">
                <div class="rounded-xl border border-white/10 bg-slate-950/60 p-3">
                    <p class="text-slate-400">"Included records"</p>
                    <p class="mt-1 text-lg font-bold text-emerald-300">
                        {preview.shared_records.len()}
                    </p>
                </div>
                <div class="rounded-xl border border-white/10 bg-slate-950/60 p-3">
                    <p class="text-slate-400">"Excluded records"</p>
                    <p class="mt-1 text-lg font-bold text-slate-200">
                        {preview.excluded_record_count}
                    </p>
                </div>
                <div class="rounded-xl border border-white/10 bg-slate-950/60 p-3">
                    <p class="text-slate-400">"Private notes excluded"</p>
                    <p class="mt-1 text-lg font-bold text-cyan-300">
                        {preview.private_note_count}
                    </p>
                </div>
            </div>

            // Selected Records List
            <div class="space-y-2">
                <div class="flex items-center justify-between gap-2">
                    <h4 class="text-xs font-semibold uppercase tracking-wider text-slate-300">
                        "Records Included in This Packet"
                    </h4>
                    <button
                        type="button"
                        on:click=move |_| on_back_to_records.run(())
                        class="text-xs font-semibold text-cyan-300 hover:text-cyan-200"
                    >
                        "Edit selections in Your Health →"
                    </button>
                </div>
                {if preview.shared_records.is_empty() {
                    view! {
                        <p class="rounded-xl border border-white/10 bg-slate-950/60 p-3.5 text-xs text-slate-400">
                            "No records are currently selected. Go to Your Health to choose synthetic records to include."
                        </p>
                    }
                    .into_any()
                } else {
                    view! {
                        <ul class="space-y-2">
                            {preview
                                .shared_records
                                .into_iter()
                                .enumerate()
                                .map(|(idx, rec)| {
                                    let rec_id = rec.id.clone();
                                    let title_and_date = format!("{} · {}", rec.title, rec.recorded_at);
                                    let body = rec.body.clone();
                                    view! {
                                        <li class="flex items-start justify-between gap-3 rounded-xl border border-white/10 bg-slate-950/60 p-3">
                                            <div class="min-w-0">
                                                <div class="flex flex-wrap items-center gap-2">
                                                    <CitationBadgeLink
                                                        record=rec
                                                        anchor_prefix="patient-record"
                                                        accent=CitationAccent::Emerald
                                                        on_select=on_select_record
                                                        occurrence=idx
                                                    />
                                                    <p class="text-xs font-semibold text-white">
                                                        {title_and_date}
                                                    </p>
                                                </div>
                                                <p class="mt-1 text-xs text-slate-300">{body}</p>
                                            </div>
                                            <button
                                                type="button"
                                                on:click=move |_| on_toggle_record.run(rec_id.clone())
                                                class="shrink-0 rounded-lg border border-white/15 px-2.5 py-1 text-[11px] text-slate-300 hover:border-rose-400/40 hover:text-rose-200"
                                            >
                                                "Exclude"
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                    .into_any()
                }}
            </div>

            // Packet Actions
            <div class="space-y-2.5 border-t border-white/10 pt-3">
                {match delivery {
                    ShareDeliveryStatus::SimulatedLocalSend {
                        sent_record_count,
                        question_count,
                    } => view! {
                        <p class="rounded-xl border border-emerald-400/35 bg-emerald-500/10 p-3 text-xs text-emerald-100">
                            {format!(
                                "Simulated local send complete ({sent_record_count} synthetic record(s), {question_count} question(s)). \
                                 Zero network requests were made and zero data left your device."
                            )}
                        </p>
                    }
                    .into_any(),
                    ShareDeliveryStatus::Withdrawn => view! {
                        <p class="rounded-xl border border-amber-400/35 bg-amber-500/10 p-3 text-xs text-amber-100">
                            "Packet withdrawn in this local demo. No clinician view holds a pending copy."
                        </p>
                    }
                    .into_any(),
                    ShareDeliveryStatus::Draft => {
                        if !preview.sharing_enabled {
                            view! {
                                <p class="text-xs text-amber-200">
                                    "Sharing is currently paused or standalone. Switch back to Connected (demo) above to test simulated local sending."
                                </p>
                            }
                            .into_any()
                        } else {
                            view! {
                                <p class="text-xs text-slate-400">
                                    "Ready to test simulated local delivery. Clicking below updates local demo state only."
                                </p>
                            }
                            .into_any()
                        }
                    }
                }}

                <div class="flex flex-wrap gap-2">
                    <button
                        type="button"
                        disabled=!can_send
                        on:click=move |_| on_simulate_send.run(())
                        class=if can_send {
                            "min-h-[42px] rounded-full bg-emerald-500 px-5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-emerald-400"
                        } else {
                            "min-h-[42px] cursor-not-allowed rounded-full bg-slate-800 px-5 py-2 text-xs font-semibold text-slate-500"
                        }
                    >
                        "Simulate local send (no network)"
                    </button>
                    {matches!(delivery, ShareDeliveryStatus::SimulatedLocalSend { .. }).then(|| view! {
                        <button
                            type="button"
                            on:click=move |_| on_withdraw.run(())
                            class="min-h-[42px] rounded-full border border-amber-400/40 bg-amber-500/10 px-4 py-2 text-xs font-semibold text-amber-200 transition hover:bg-amber-500/20"
                        >
                            "Withdraw packet"
                        </button>
                    })}
                </div>
            </div>
        </section>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use leptos_meta::provide_meta_context;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    use crate::consent::provide_consent_context;

    fn render_with_mode(path: &str, mode: AppShellMode) -> String {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_meta_context();
            provide_consent_context();
            provide_context(mode);
            provide_context(RequestUrl::new(path));
            view! {
                <Router>
                    <PatientDemoPage />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        html.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    #[test]
    fn patient_demo_page_renders_zero_phi_notice_and_synthetic_profiles() {
        let html = render_with_mode("/clinical/patient", AppShellMode::Website);
        assert!(html.contains("data-patient-comfort-bar=\"true\""));
        assert!(html.contains("Simple & Large Text"));
        assert!(html.contains("Power User (All Tools)"));
        assert!(html.contains("A++"));
        assert!(html.contains("Curie Mobile"));
        assert!(html.contains("Patient Experience Demo"));
        assert!(html.contains("100% Synthetic Demo"));
        assert!(html.contains("Zero PHI"));
        assert!(html.contains("aria-controls=\"patient-panel-you\""));
        assert!(html.contains("role=\"tabpanel\""));
        assert!(html.contains("/dabney-elephant.svg"));
        assert!(html.contains("Nadia Kulkarni"));
        assert!(html.contains("Carlos Mendez"));
        assert!(html.contains("Priya Nair"));
        assert!(html.contains("David Okafor"));
        assert!(html.contains("Sample Data Only (No Real Health Records)"));
        assert!(html.contains("data-plain-language-glossary=\"true\""));
        assert!(html.contains("data-glossary-topic=\"patient-companion\""));
        assert!(html.contains("Your Health (You)"));
        assert!(html.contains("Doctor Portals (EHR)"));
        assert!(html.contains("For My Doctor"));
        assert!(html.contains("Request Clinic Records (ROI)"));
        assert!(html.contains("Private Notes (Never Shared)"));
        assert!(html.contains("Included for doctor"));
        assert!(html.contains("Private On-Device Helper"));
        assert!(!html.contains("Bounded Agentic Chat Harness (Patient Mode)"));
        assert!(html.contains(r#"data-ai-trace-toggle="true""#));
        assert!(html.contains("Show AI traces"));
        assert!(!html.contains(r#"data-agent-trace="true""#));
        assert!(!html.contains(r#"data-agent-tool-catalog="true""#));
        assert!(!html.contains(r#"data-working-note="true""#));
        assert!(html.contains("Cited values:"));
        assert!(html.contains(r#"id="patient-record-nk-cgm-01""#));
        let legacy_brand = ["co", "da"].concat();
        assert!(
            !html.to_ascii_lowercase().contains(&legacy_brand),
            "patient demo HTML must not contain legacy brand strings"
        );
    }

    #[test]
    fn clinical_demo_app_mode_hides_website_hire_nav_and_shows_web_link() {
        let html = render_with_mode("/", AppShellMode::ClinicalDemoApp);
        assert!(html.contains("Patient Experience Demo"));
        assert!(html.contains("Open on dabney.moe"));
        assert!(!html.contains("Hire me"));
        assert!(!html.contains("Commissions"));
    }

    #[test]
    fn patient_demo_renders_scoped_citation_links_tooltips_and_record_anchors() {
        let html = render_with_mode("/clinical/patient", AppShellMode::Website);
        assert!(html.contains("id=\"patient-record-nk-cgm-01\""));
        assert!(html.contains("id=\"patient-record-nk-lab-02\""));
        assert!(html.contains("id=\"patient-record-nk-msg-03\""));
        assert!(html.contains("href=\"#patient-record-nk-cgm-01\""));
        assert!(html.contains("role=\"tooltip\""));
        assert!(html.contains("aria-describedby=\"cite-tip-"));
        assert!(!html.contains("href=\"#patient-record-cm-"));
        assert!(!html.contains("href=\"#patient-record-pn-"));
        assert!(!html.contains("href=\"#patient-record-do-"));
    }

    #[test]
    fn focused_patient_record_card_and_share_packet_render_citation_controls() {
        let panel = synthetic_panel();
        let nadia = &panel[0];
        let state = default_patient_demo_state(nadia);
        let preview = build_doctor_share_preview(nadia, &state);
        let first_record = nadia.records[0].clone();

        let owner = Owner::new();
        let html = owner.with(|| {
            view! {
                <div>
                    <PatientRecordCard
                        record=first_record
                        is_selected=true
                        is_cited=true
                        is_focused=true
                        on_toggle=Callback::new(|()| {})
                        on_clear_focus=Callback::new(|()| {})
                    />
                    <SharePacketPreviewCard
                        preview=preview
                        delivery=ShareDeliveryStatus::Draft
                        can_send=true
                        on_toggle_record=Callback::new(|_: String| {})
                        on_select_record=Callback::new(|_: String| {})
                        on_simulate_send=Callback::new(|()| {})
                        on_withdraw=Callback::new(|()| {})
                        on_back_to_records=Callback::new(|()| {})
                    />
                </div>
            }
            .to_html()
        });
        drop(owner);

        let decoded = html
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&");
        assert!(decoded.contains("id=\"patient-record-nk-cgm-01\""));
        assert!(decoded.contains("Focused from citation"));
        assert!(decoded.contains("href=\"#patient-ask\""));
        assert!(decoded.contains("Back to Q&A ↑"));
        assert!(decoded.contains("href=\"#patient-record-nk-cgm-01\""));
        assert!(decoded.contains("role=\"tooltip\""));
    }

    #[test]
    fn patient_demo_renders_byok_connect_bar_privacy_guide_and_care_tasks_ics() {
        let html = render_with_mode("/clinical/patient", AppShellMode::Website);

        // AI Provider Connect Bar + AI Training Opt-Out Privacy Guide
        assert!(html.contains(r#"data-byok-connect-bar="true""#));
        assert!(html.contains(r#"data-byok-audience="patient""#));
        assert!(html.contains("Connect Your AI / Privacy Guide"));
        assert!(html.contains("Disable AI Training & Privacy Guide"));
        assert!(html.contains("https://claude.ai/settings/data-privacy-controls"));
        assert!(html.contains("https://chatgpt.com/#settings/DataControls"));
        assert!(html.contains("https://myactivity.google.com/product/gemini"));
        assert!(html.contains("https://openrouter.ai/settings/privacy"));
        assert!(html.contains("42 CFR Part 2 Shield: ON"));
        assert!(html.contains("HIPAA Business Associate Agreement (BAA)"));

        // Patient personal healthcare AI starter chips & Passport guide
        assert!(html.contains(r#"data-passport-guide-chips="true""#));
        assert!(html.contains("Guide me through setting up my Health Passport"));
        assert!(html.contains("Help me set up regular mental health self-diagnostics"));
        assert!(html.contains(r#"data-ai-trace-toggle="true""#));
        assert!(html.contains("Schedule a refill & lab reminder for next week"));
        assert!(html.contains("Add a question for my next doctor visit"));

        // Responsive wide-screen utility sidebar (Care Tasks + Private Notes)
        assert!(html.contains(r#"data-patient-utility-sidebar="true""#));
        assert!(html.contains("xl:grid-cols-12"));
        assert!(html.contains("max-w-7xl"));

        // Care Tasks panel + RFC 5545 .ics calendar export
        assert!(html.contains(r#"id="patient-care-tasks""#));
        assert!(html.contains(r#"data-care-tasks-panel="true""#));
        assert!(html.contains(r#"data-care-tasks-audience="patient""#));
        assert!(html.contains("Care Tasks & Reminders"));
        assert!(
            html.contains("Bring Health Passport & questions to Quarterly metabolic & CGM review")
        );
        assert!(html.contains("Export to Calendar (.ics)"));
        assert!(html.contains(r#"download="curie-care-tasks.ics""#));
        assert!(html.contains("data:text/calendar;charset=utf-8,BEGIN%3AVCALENDAR"));

        // Self-explanatory patient tab subtitles (no cryptic bare fractions or dots)
        assert!(html.contains("records on file"));
        assert!(html.contains("of 3 records to share"));
        assert!(html.contains("active request"));
        assert!(!html.contains("For My Doctor (2/3)"));
        assert!(!html.contains("Release of Info (ROI) · 1"));

        // Zero legacy branding
        let lower = html.to_ascii_lowercase();
        for legacy in [
            ["ch", "ords"].concat(),
            ["du", "et"].concat(),
            ["co", "da"].concat(),
        ] {
            assert!(
                !lower.contains(&legacy),
                "unexpected legacy branding '{legacy}' in /clinical/patient HTML"
            );
        }
    }
}
