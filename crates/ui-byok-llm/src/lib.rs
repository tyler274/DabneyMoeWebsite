//! Bring-Your-Own-AI (BYOK) & Ungate client-side LLM engine, AI training opt-out
//! & HIPAA privacy guide, and Care Tasks scheduling panel for Dabney.moe Curie.
//!
//! All provider configuration, OAuth/API credentials, clinical tool execution,
//! and care tasks stay strictly in the user's browser — never transmitted to
//! any Dabney.moe server.

#![recursion_limit = "1024"]

use std::collections::{HashMap, HashSet};

#[cfg(any(feature = "csr", feature = "hydrate"))]
use clinical_workspace::{
    anthropic_tools_json, build_agent_system_prompt, execute_tool_call_json, openai_tools_json,
    AgentEvent, AgentStep, ChatCitation, CitedValue, HarnessOutcome, RunBudget,
    ToolExecutionContext, ToolExecutionStatus,
};
use clinical_workspace::{
    data_download_uri, render_care_tasks_ics, AgentAudience, AgentTurn, AllergyEntry, CareTask,
    CareTaskCategory, CareTaskPriority, CareTaskRecurrence, CareTaskStatus, PatientChart,
    WorkingNote,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
#[cfg(any(feature = "csr", feature = "hydrate"))]
use serde_json::{json, Value};

use ui_cgm::health_bridge::AppAlertStatusUi;
#[cfg(any(feature = "csr", feature = "hydrate"))]
use ui_cgm::health_bridge::{
    probe_app_alerts, request_app_alert_permission, send_app_alert_notification,
    AppAlertNotificationUi,
};
use ui_core::info_tip::InfoTip;
use ui_core::open_site_or_external;

/// Browser `localStorage` key for persisting non-secret BYOK provider settings
/// (and optional secret only when `remember_secret_locally == true`).
pub const BYOK_STORAGE_KEY: &str = "dabney.byok_llm.v1";

/// Honest HIPAA / Business Associate Agreement notice displayed across clinical
/// workspaces (prominently highlighted for clinicians).
pub const PHYSICIAN_HIPAA_BAA_NOTICE: &str = "Zero server storage: dabney.moe never receives your \
health records, prompts, or API keys — calls go straight from your browser to your chosen AI. \
For clinicians working with real patient PHI (outside this synthetic demo), sending PHI to any \
third-party cloud LLM requires an executed HIPAA Business Associate Agreement (BAA) (Anthropic \
Enterprise/API BAA, OpenAI API BAA, or Google Cloud Vertex AI BAA). Consumer ChatGPT, Claude, \
and Gemini subscriptions do NOT include a HIPAA BAA — or run 100% offline with Ollama / LM Studio.";

/// Supported AI inference backends for the client-side clinical agentic harness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmProviderKind {
    /// Deterministic pure-Rust local harness with zero network calls.
    #[default]
    DeterministicLocal,
    /// Local Ungate proxy forwarding to Claude, ChatGPT Codex, or Gemini subscriptions.
    UngateLocal,
    /// Direct browser-to-Anthropic Messages API using an Anthropic API key.
    AnthropicApi,
    /// Google Gemini OpenAI-compatible endpoint using a Gemini API key or OAuth token.
    GeminiApi,
    /// OpenAI, OpenRouter, Ollama, LM Studio, or any OpenAI-compatible chat completions endpoint.
    OpenAiCompatible,
}

impl LlmProviderKind {
    /// Full human-readable provider label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DeterministicLocal => "Built-in Local Harness — 100% Offline",
            Self::UngateLocal => "Ungate Proxy — Claude / ChatGPT Codex / Gemini Subscription",
            Self::AnthropicApi => "Anthropic Claude API Key",
            Self::GeminiApi => "Google Gemini API Key / OAuth",
            Self::OpenAiCompatible => "OpenAI / OpenRouter / Ollama / LM Studio",
        }
    }

    /// Compact label suitable for status pills and narrow headers.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::DeterministicLocal => "Built-in Offline",
            Self::UngateLocal => "Ungate Local Proxy",
            Self::AnthropicApi => "Anthropic API",
            Self::GeminiApi => "Google Gemini",
            Self::OpenAiCompatible => "OpenAI-Compatible",
        }
    }

    /// Default endpoint base URL for this provider kind.
    #[must_use]
    pub const fn default_base_url(self) -> &'static str {
        match self {
            Self::DeterministicLocal => "",
            Self::UngateLocal => "http://127.0.0.1:47821",
            Self::AnthropicApi => "https://api.anthropic.com",
            Self::GeminiApi => "https://generativelanguage.googleapis.com/v1beta/openai",
            Self::OpenAiCompatible => "https://api.openai.com/v1",
        }
    }

    /// Sensible default model identifier for this provider kind.
    #[must_use]
    pub const fn default_model(self) -> &'static str {
        match self {
            Self::DeterministicLocal => "local-deterministic",
            Self::UngateLocal => "claude-sonnet-4-5",
            Self::AnthropicApi => "claude-sonnet-4-5",
            Self::GeminiApi => "gemini-2.5-flash",
            Self::OpenAiCompatible => "gpt-5-mini",
        }
    }

    /// Quick-fill suggested model IDs displayed as clickable chips.
    #[must_use]
    pub const fn suggested_models(self) -> &'static [&'static str] {
        match self {
            Self::DeterministicLocal => &["local-deterministic"],
            Self::UngateLocal => &[
                "claude-sonnet-4-5",
                "claude-opus-4-5",
                "gpt-5-mini",
                "gpt-5",
                "gemini-2.5-flash",
                "gemini-2.5-pro",
            ],
            Self::AnthropicApi => &["claude-sonnet-4-5", "claude-haiku-4-5", "claude-opus-4-5"],
            Self::GeminiApi => &["gemini-2.5-flash", "gemini-2.5-pro"],
            Self::OpenAiCompatible => &[
                "gpt-5-mini",
                "gpt-5",
                "anthropic/claude-sonnet-4.5",
                "llama3.2",
                "qwen2.5:14b",
            ],
        }
    }
}

/// Client-side BYOK & Ungate provider configuration persisted in `localStorage`
/// under [`BYOK_STORAGE_KEY`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmProviderConfig {
    #[serde(default)]
    pub provider: LlmProviderKind,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key_or_token: String,
    #[serde(default)]
    pub model: String,
    /// Opt-in flag; when `false` (default), `save_byok_config` strips
    /// `api_key_or_token` before writing to `localStorage`.
    #[serde(default)]
    pub remember_secret_locally: bool,
    /// Hard 42 CFR Part 2 AI Shield; default `false` strips all Part 2 SUD
    /// records before any tool output reaches an AI model.
    #[serde(default)]
    pub allow_part2_in_ai: bool,
    /// User peace-of-mind acknowledgement that provider AI training opt-out
    /// settings have been checked.
    #[serde(default)]
    pub training_opt_out_confirmed: bool,
    /// Explicit clinician attestation that an executed HIPAA Business Associate
    /// Agreement (BAA) is in place for the selected enterprise cloud AI provider.
    /// Defaults to `false` (Non-BAA Safe Mode), which blocks real-PHI cloud calls
    /// while keeping offline/local workflows fully functional.
    #[serde(default)]
    pub physician_executed_baa: bool,
    /// Optional local-only non-PHI note naming the practice's BAA vendor/agreement
    /// (e.g., "Anthropic Enterprise BAA"). Never transmitted off-device.
    #[serde(default)]
    pub physician_baa_provider_label: String,
}

/// Classification of an [`LlmProviderConfig`] for Physician HIPAA BAA gating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderBaaEligibility {
    /// Built-in offline Rust harness or loopback local inference (Ollama / LM Studio).
    /// Safe for real patient PHI without a third-party cloud BAA.
    LocalOfflineSafe,
    /// Enterprise/API cloud endpoint eligible for an executed HIPAA BAA (Anthropic
    /// Enterprise/API, OpenAI API, Google Cloud Vertex AI, or enterprise gateway).
    EnterpriseBaaEligible,
    /// Consumer subscription or non-BAA aggregator (Ungate consumer Claude/ChatGPT/Gemini,
    /// consumer Gemini AI Studio, OpenRouter). Blocked for real patient PHI even if the
    /// Executed BAA toggle is enabled.
    ConsumerNonBaa,
}

/// Fail-closed gate decision for sending clinical context to an AI provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhysicianBaaGateDecision {
    /// Patient mode: patients are not HIPAA covered entities and govern their own data.
    AllowedPatientAudience,
    /// 100% local/offline inference (built-in harness or loopback Ollama/LM Studio).
    AllowedLocalOffline,
    /// Synthetic zero-PHI demo panel (no real patient records imported).
    AllowedSyntheticDemo,
    /// Physician attested an executed HIPAA BAA with a BAA-eligible enterprise endpoint.
    AllowedExecutedBaa,
    /// Real/imported panel data blocked because Executed BAA toggle is OFF.
    BlockedNoBaa { reason: String },
    /// Real/imported panel data blocked because selected backend is a consumer non-BAA service.
    BlockedConsumerNonBaa { reason: String },
}

impl PhysicianBaaGateDecision {
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        !matches!(
            self,
            Self::BlockedNoBaa { .. } | Self::BlockedConsumerNonBaa { .. }
        )
    }

    #[must_use]
    pub fn block_reason(&self) -> Option<&str> {
        match self {
            Self::BlockedNoBaa { reason } | Self::BlockedConsumerNonBaa { reason } => {
                Some(reason.as_str())
            }
            _ => None,
        }
    }
}

/// Single authoritative owner for Physician Non-BAA Safe Mode enforcement.
///
/// Called both before launching any browser `fetch()` in `run_live_agentic_loop`
/// and by UI components displaying the active compliance state so UI badges and
/// network enforcement cannot drift apart.
#[must_use]
pub fn evaluate_physician_baa_gate(
    config: &LlmProviderConfig,
    audience: AgentAudience,
    is_synthetic_demo_only: bool,
) -> PhysicianBaaGateDecision {
    if audience == AgentAudience::Patient {
        return PhysicianBaaGateDecision::AllowedPatientAudience;
    }

    match config.baa_eligibility() {
        ProviderBaaEligibility::LocalOfflineSafe => PhysicianBaaGateDecision::AllowedLocalOffline,
        ProviderBaaEligibility::ConsumerNonBaa => {
            if is_synthetic_demo_only {
                PhysicianBaaGateDecision::AllowedSyntheticDemo
            } else {
                PhysicianBaaGateDecision::BlockedConsumerNonBaa {
                    reason: format!(
                        "Non-BAA Safe Mode blocked {}: consumer subscriptions and non-BAA aggregators (Ungate consumer Claude/ChatGPT/Gemini, Gemini AI Studio, OpenRouter) cannot be used with real patient PHI even with an Executed BAA toggle enabled. Switch to 100% local Ollama / LM Studio, the built-in offline harness, or an enterprise BAA endpoint (Anthropic Enterprise API, OpenAI API BAA, or GCP Vertex AI).",
                        config.provider.short_label()
                    ),
                }
            }
        }
        ProviderBaaEligibility::EnterpriseBaaEligible => {
            if config.physician_executed_baa {
                PhysicianBaaGateDecision::AllowedExecutedBaa
            } else if is_synthetic_demo_only {
                PhysicianBaaGateDecision::AllowedSyntheticDemo
            } else {
                PhysicianBaaGateDecision::BlockedNoBaa {
                    reason: format!(
                        "Non-BAA Safe Mode blocked cloud AI send to {} on imported/real panel records. Keep using the built-in 100% offline harness, local Ollama / LM Studio, or enable the Executed HIPAA BAA Agreement toggle once your practice has an executed BAA with this provider.",
                        config.provider.short_label()
                    ),
                }
            }
        }
    }
}

impl Default for LlmProviderConfig {
    fn default() -> Self {
        Self {
            provider: LlmProviderKind::DeterministicLocal,
            base_url: String::new(),
            api_key_or_token: String::new(),
            model: String::new(),
            remember_secret_locally: false,
            allow_part2_in_ai: false,
            training_opt_out_confirmed: false,
            physician_executed_baa: false,
            physician_baa_provider_label: String::new(),
        }
    }
}

impl LlmProviderConfig {
    /// Returns `true` when an external model (cloud API, Ungate proxy, or local
    /// Ollama/LM Studio server) is selected instead of the built-in Rust harness.
    #[must_use]
    pub fn is_external_provider(&self) -> bool {
        !matches!(self.provider, LlmProviderKind::DeterministicLocal)
    }

    /// Returns the trimmed base URL (without trailing slashes), falling back to
    /// the provider's canonical default.
    #[must_use]
    pub fn effective_base_url(&self) -> String {
        let raw = self.base_url.trim();
        let chosen = if raw.is_empty() {
            self.provider.default_base_url()
        } else {
            raw
        };
        chosen.trim_end_matches('/').to_string()
    }

    /// Returns the trimmed model ID, falling back to the provider's default model.
    #[must_use]
    pub fn effective_model(&self) -> String {
        let raw = self.model.trim();
        if raw.is_empty() {
            self.provider.default_model().to_string()
        } else {
            raw.to_string()
        }
    }

    /// Returns `true` for the built-in offline harness or endpoints hosted on
    /// local loopback (`127.0.0.1`, `localhost`, or `[::1]`) such as Ollama,
    /// LM Studio, or a local Ungate proxy.
    #[must_use]
    pub fn is_local_loopback(&self) -> bool {
        matches!(self.provider, LlmProviderKind::DeterministicLocal)
            || url_is_loopback(&self.effective_base_url())
    }

    /// Classifies this provider configuration for Physician HIPAA BAA enforcement.
    #[must_use]
    pub fn baa_eligibility(&self) -> ProviderBaaEligibility {
        match self.provider {
            LlmProviderKind::DeterministicLocal => ProviderBaaEligibility::LocalOfflineSafe,
            LlmProviderKind::UngateLocal | LlmProviderKind::GeminiApi => {
                ProviderBaaEligibility::ConsumerNonBaa
            }
            LlmProviderKind::AnthropicApi => ProviderBaaEligibility::EnterpriseBaaEligible,
            LlmProviderKind::OpenAiCompatible => {
                let base = self.effective_base_url();
                if url_is_loopback(&base) {
                    ProviderBaaEligibility::LocalOfflineSafe
                } else {
                    let lower = base.to_ascii_lowercase();
                    if lower.contains("openrouter.ai")
                        || lower.contains("generativelanguage.googleapis.com")
                    {
                        ProviderBaaEligibility::ConsumerNonBaa
                    } else {
                        ProviderBaaEligibility::EnterpriseBaaEligible
                    }
                }
            }
        }
    }

    /// Returns a copy safe for `localStorage`: strips `api_key_or_token` unless
    /// `remember_secret_locally` is explicitly enabled.
    #[must_use]
    pub fn sanitized_for_storage(&self) -> Self {
        let mut copy = self.clone();
        if !copy.remember_secret_locally {
            copy.api_key_or_token.clear();
        }
        copy
    }

    /// Applies one of the quick-fill provider presets (`"local"`, `"ungate"`,
    /// `"anthropic"`, `"gemini"`, `"openai"`, `"openrouter"`, `"ollama"`,
    /// `"lmstudio"`). Clears any prior secret if the target endpoint host changes
    /// so keys cannot accidentally cross providers.
    pub fn apply_preset(&mut self, preset_id: &str) {
        let prev_host = extract_url_host(&self.effective_base_url());
        let (provider, base_url, model) = match preset_id.trim().to_ascii_lowercase().as_str() {
            "local" | "deterministic" => (LlmProviderKind::DeterministicLocal, "", ""),
            "ungate" => (
                LlmProviderKind::UngateLocal,
                "http://127.0.0.1:47821",
                "claude-sonnet-4-5",
            ),
            "anthropic" => (
                LlmProviderKind::AnthropicApi,
                "https://api.anthropic.com",
                "claude-sonnet-4-5",
            ),
            "gemini" => (
                LlmProviderKind::GeminiApi,
                "https://generativelanguage.googleapis.com/v1beta/openai",
                "gemini-2.5-flash",
            ),
            "openai" => (
                LlmProviderKind::OpenAiCompatible,
                "https://api.openai.com/v1",
                "gpt-5-mini",
            ),
            "openrouter" => (
                LlmProviderKind::OpenAiCompatible,
                "https://openrouter.ai/api/v1",
                "anthropic/claude-sonnet-4.5",
            ),
            "ollama" => (
                LlmProviderKind::OpenAiCompatible,
                "http://127.0.0.1:11434/v1",
                "llama3.2",
            ),
            "lmstudio" => (
                LlmProviderKind::OpenAiCompatible,
                "http://127.0.0.1:1234/v1",
                "local-model",
            ),
            _ => return,
        };
        let next_host = extract_url_host(base_url);
        if prev_host != next_host {
            self.api_key_or_token.clear();
        }
        self.provider = provider;
        self.base_url = base_url.to_string();
        self.model = model.to_string();
        // Switching to a consumer non-BAA backend immediately re-engages Non-BAA Safe Mode.
        if self.baa_eligibility() == ProviderBaaEligibility::ConsumerNonBaa {
            self.physician_executed_baa = false;
        }
    }
}

/// Extracts a lowercased hostname from an `http://` or `https://` URL.
fn extract_url_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        Some(host_port[..=end].to_ascii_lowercase())
    } else {
        let host = host_port.split(':').next()?;
        if host.is_empty() {
            None
        } else {
            Some(host.to_ascii_lowercase())
        }
    }
}

/// Returns `true` only when `url` explicitly addresses loopback (`127.0.0.1`,
/// `localhost`, or `[::1]`). Rejects spoofs such as `https://localhost.evil.com`.
#[must_use]
pub fn url_is_loopback(url: &str) -> bool {
    matches!(
        extract_url_host(url).as_deref(),
        Some("127.0.0.1" | "localhost" | "[::1]")
    )
}

/// Normalizes any OpenAI-compatible base URL (Ungate, Gemini OpenAI bridge,
/// OpenAI, OpenRouter, Ollama, LM Studio) to its full `/chat/completions` URL.
#[must_use]
pub fn normalize_openai_chat_completions_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "https://api.openai.com/v1/chat/completions".to_string();
    }
    if trimmed.ends_with("/chat/completions") {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v1")
        || trimmed.ends_with("/openai")
        || trimmed.ends_with("/v1beta/openai")
        || trimmed.ends_with("/api/v1")
    {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

/// Normalizes an Anthropic base URL to its `/v1/messages` endpoint.
#[must_use]
pub fn normalize_anthropic_messages_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "https://api.anthropic.com/v1/messages".to_string();
    }
    if trimmed.ends_with("/v1/messages") || trimmed.ends_with("/messages") {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/v1/messages")
    }
}

/// Normalizes an OpenAI-compatible base URL to its `/models` listing endpoint.
#[must_use]
pub fn normalize_models_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "https://api.openai.com/v1/models".to_string();
    }
    if trimmed.ends_with("/models") {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v1")
        || trimmed.ends_with("/openai")
        || trimmed.ends_with("/v1beta/openai")
        || trimmed.ends_with("/api/v1")
    {
        format!("{trimmed}/models")
    } else {
        format!("{trimmed}/v1/models")
    }
}

/// Loads saved BYOK provider settings from browser `localStorage`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
#[must_use]
pub fn load_byok_config() -> LlmProviderConfig {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return LlmProviderConfig::default();
    };
    let Ok(Some(raw)) = storage.get_item(BYOK_STORAGE_KEY) else {
        return LlmProviderConfig::default();
    };
    serde_json::from_str::<LlmProviderConfig>(&raw).unwrap_or_default()
}

/// Server-side fallback when `localStorage` does not exist.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[must_use]
pub fn load_byok_config() -> LlmProviderConfig {
    LlmProviderConfig::default()
}

/// Persists BYOK provider settings to browser `localStorage`. When
/// `config.remember_secret_locally` is `false`, `api_key_or_token` is stripped
/// before writing.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn save_byok_config(config: &LlmProviderConfig) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let sanitized = config.sanitized_for_storage();
    if let Ok(json) = serde_json::to_string(&sanitized) {
        let _ = storage.set_item(BYOK_STORAGE_KEY, &json);
    }
}

/// Server-side no-op fallback.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
pub fn save_byok_config(_config: &LlmProviderConfig) {}

// =============================================================================
// 2. AI Training Opt-Out & HIPAA Privacy Guide
// =============================================================================

/// Honest classification of a provider's default AI-training and data-egress posture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainingPrivacyTier {
    /// Zero cloud egress: inference runs entirely in-browser or on local loopback hardware.
    OfflineZeroCloud,
    /// Commercial paid API tier that does not train on API prompts by default.
    CommercialApiNoTrainByDefault,
    /// Consumer subscription or router where explicit opt-out / ZDR toggles are required.
    ConsumerSubscriptionOptOutRequired,
    /// Provider whose free tier may review or train on prompts unless upgraded to paid billing.
    FreeTierMayTrain,
}

impl TrainingPrivacyTier {
    fn badge_classes(self) -> &'static str {
        match self {
            Self::OfflineZeroCloud => "border-emerald-400/45 bg-emerald-500/15 text-emerald-200",
            Self::CommercialApiNoTrainByDefault => {
                "border-cyan-400/45 bg-cyan-500/15 text-cyan-200"
            }
            Self::ConsumerSubscriptionOptOutRequired => {
                "border-amber-400/45 bg-amber-500/15 text-amber-200"
            }
            Self::FreeTierMayTrain => "border-rose-400/45 bg-rose-500/15 text-rose-200",
        }
    }
}

/// Tailored privacy, training opt-out, and HIPAA BAA guidance for the currently
/// selected [`LlmProviderConfig`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderPrivacyGuide {
    pub tier: TrainingPrivacyTier,
    pub badge_label: &'static str,
    pub headline: &'static str,
    pub steps: &'static [&'static str],
    pub settings_url: Option<&'static str>,
    pub settings_link_label: Option<&'static str>,
    pub hipaa_baa_note: &'static str,
}

/// Reference card in the complete multi-provider AI training opt-out directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrainingGuideCard {
    pub id: &'static str,
    pub provider_name: &'static str,
    pub tier: TrainingPrivacyTier,
    pub badge_label: &'static str,
    pub summary: &'static str,
    pub steps: &'static [&'static str],
    pub settings_url: Option<&'static str>,
    pub settings_link_label: Option<&'static str>,
    pub baa_note: &'static str,
}

const OFFLINE_BUILT_IN_STEPS: &[&str] = &[
    "Runs 100% locally inside your browser using deterministic pure-Rust clinical tools.",
    "Zero prompts, health records, or keys ever leave your device.",
    "No AI model training or third-party cloud retention is possible in this mode.",
];

const OFFLINE_LOCAL_MODEL_STEPS: &[&str] = &[
    "Ollama (http://127.0.0.1:11434/v1) and LM Studio (http://127.0.0.1:1234/v1) execute models entirely on your own computer.",
    "Zero health data leaves your local machine; no cloud training or telemetry occurs.",
    "Ensure local server request logging is disabled if you share this computer.",
];

const UNGATE_SUBSCRIPTION_STEPS: &[&str] = &[
    "Ungate runs locally on 127.0.0.1:47821, but forwards requests to your connected Claude, ChatGPT/Codex, or Gemini subscription.",
    "Claude (Pro / Max / Claude Code): open claude.ai/settings/data-privacy-controls and turn OFF 'Help improve Claude'.",
    "ChatGPT / Codex (Plus / Pro): open chatgpt.com/#settings/DataControls and turn OFF 'Improve the model for everyone'.",
    "Google Gemini: open myactivity.google.com/product/gemini and turn OFF 'Gemini Apps Activity'.",
];

const ANTHROPIC_API_STEPS: &[&str] = &[
    "Anthropic Commercial API (api.anthropic.com) does not train on API prompts or responses by default.",
    "Your API key is sent directly from your browser to Anthropic via anthropic-dangerous-direct-browser-access — dabney.moe never proxies or logs it.",
    "If you also use consumer Claude Pro/Max, verify 'Help improve Claude' is turned OFF at claude.ai/settings/data-privacy-controls.",
];

const GEMINI_API_STEPS: &[&str] = &[
    "WARNING: Google AI Studio FREE tier prompts may be reviewed and used to improve Google products.",
    "Switch your Google AI Studio project to PAID Gemini API billing (or Google Cloud Vertex AI) for zero-training commitments.",
    "For consumer Gemini accounts, open myactivity.google.com/product/gemini and turn OFF 'Gemini Apps Activity'.",
];

const OPENROUTER_STEPS: &[&str] = &[
    "Open openrouter.ai/settings/privacy and disable prompt logging and model training.",
    "Enable 'Zero Data Retention (ZDR) endpoints only' so requests only route to zero-retention upstream hosts.",
    "Calls go directly from your browser to OpenRouter — dabney.moe never sees your key or prompts.",
];

const OPENAI_API_STEPS: &[&str] = &[
    "OpenAI API keys (api.openai.com) do not train models on API prompts by default unless your organization explicitly opts into data sharing.",
    "If you also use consumer ChatGPT Plus/Pro, turn OFF 'Improve the model for everyone' at chatgpt.com/#settings/DataControls.",
    "Note: browsers may block direct CORS requests to api.openai.com — use local Ungate, OpenRouter (with ZDR), or local Ollama/LM Studio if blocked.",
];

const ALL_TRAINING_GUIDES: &[TrainingGuideCard] = &[
    TrainingGuideCard {
        id: "claude",
        provider_name: "Claude (Pro / Max / Claude Code via Ungate & Anthropic API)",
        tier: TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired,
        badge_label: "Opt-Out Required (Sub) · No-Train (API)",
        summary: "Turn OFF 'Help improve Claude' on consumer plans; Commercial API does not train by default.",
        steps: &[
            "Open Claude Data Privacy Controls and toggle OFF 'Help improve Claude'.",
            "Anthropic Commercial API keys (api.anthropic.com) do not train on API prompts by default.",
        ],
        settings_url: Some("https://claude.ai/settings/data-privacy-controls"),
        settings_link_label: Some("Open Claude Privacy Controls"),
        baa_note: "Consumer Claude Pro/Max does NOT include a HIPAA BAA; real patient PHI requires an executed Anthropic Enterprise/API HIPAA BAA.",
    },
    TrainingGuideCard {
        id: "chatgpt",
        provider_name: "ChatGPT / Codex (Plus / Pro via Ungate & OpenAI API)",
        tier: TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired,
        badge_label: "Opt-Out Required (Sub) · No-Train (API)",
        summary: "Turn OFF 'Improve the model for everyone' on consumer plans; API keys do not train by default.",
        steps: &[
            "Open ChatGPT Data Controls and toggle OFF 'Improve the model for everyone'.",
            "OpenAI Commercial API keys do not train on API traffic by default unless your org opts into data sharing.",
        ],
        settings_url: Some("https://chatgpt.com/#settings/DataControls"),
        settings_link_label: Some("Open ChatGPT Data Controls"),
        baa_note: "Consumer ChatGPT Plus/Pro does NOT include a HIPAA BAA; real patient PHI requires an executed OpenAI API HIPAA BAA.",
    },
    TrainingGuideCard {
        id: "gemini",
        provider_name: "Google Gemini (Consumer / AI Studio / Paid API)",
        tier: TrainingPrivacyTier::FreeTierMayTrain,
        badge_label: "Free Tier May Train · Use Paid API / Vertex",
        summary: "Turn OFF Gemini Apps Activity; AI Studio free tier prompts may be used to improve Google products.",
        steps: &[
            "Open Google My Activity for Gemini and turn OFF 'Gemini Apps Activity'.",
            "Do NOT use Google AI Studio free tier for sensitive health data — enable paid Gemini API billing or Google Cloud Vertex AI for zero-training commitments.",
        ],
        settings_url: Some("https://myactivity.google.com/product/gemini"),
        settings_link_label: Some("Open Gemini Apps Activity"),
        baa_note: "Consumer Gemini and AI Studio do NOT include a HIPAA BAA; real patient PHI requires Google Cloud Vertex AI under an executed Google Cloud HIPAA BAA.",
    },
    TrainingGuideCard {
        id: "openrouter",
        provider_name: "OpenRouter",
        tier: TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired,
        badge_label: "Enable Zero Data Retention (ZDR)",
        summary: "Disable prompt logging/training and restrict routing to Zero Data Retention (ZDR) endpoints only.",
        steps: &[
            "Open OpenRouter Privacy Settings and disable prompt logging and model training.",
            "Enable 'Zero Data Retention (ZDR) endpoints only' before sending health queries.",
        ],
        settings_url: Some("https://openrouter.ai/settings/privacy"),
        settings_link_label: Some("Open OpenRouter Privacy Settings"),
        baa_note: "OpenRouter routes across third-party hosts and does not replace a direct HIPAA BAA for real patient PHI.",
    },
    TrainingGuideCard {
        id: "offline-local",
        provider_name: "Ollama / LM Studio / Built-in Harness (100% Offline)",
        tier: TrainingPrivacyTier::OfflineZeroCloud,
        badge_label: "100% Offline · Zero Cloud Egress",
        summary: "Zero data leaves your computer — no cloud servers, no training, no third-party retention.",
        steps: &[
            "Ollama: point OpenAI-compatible Base URL to http://127.0.0.1:11434/v1 (zero data leaves your computer).",
            "LM Studio: point OpenAI-compatible Base URL to http://127.0.0.1:1234/v1, or keep Built-in Offline Harness active.",
        ],
        settings_url: None,
        settings_link_label: None,
        baa_note: "Because inference runs strictly on your own hardware, no third-party cloud Business Associate receives patient data.",
    },
];

/// Returns the complete multi-provider AI training opt-out & privacy reference guide.
#[must_use]
pub const fn all_provider_training_guides() -> &'static [TrainingGuideCard] {
    ALL_TRAINING_GUIDES
}

/// Returns tailored AI training opt-out and HIPAA BAA guidance for the active
/// [`LlmProviderConfig`].
#[must_use]
pub fn provider_privacy_guide(config: &LlmProviderConfig) -> ProviderPrivacyGuide {
    match config.provider {
        LlmProviderKind::DeterministicLocal => ProviderPrivacyGuide {
            tier: TrainingPrivacyTier::OfflineZeroCloud,
            badge_label: "100% Offline · Zero Cloud Training",
            headline: "Built-in pure-Rust clinical harness — zero data leaves your browser.",
            steps: OFFLINE_BUILT_IN_STEPS,
            settings_url: None,
            settings_link_label: None,
            hipaa_baa_note: "No cloud LLM receives any chart data in Built-in Offline mode.",
        },
        LlmProviderKind::UngateLocal => ProviderPrivacyGuide {
            tier: TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired,
            badge_label: "Subscription Opt-Out Required",
            headline: "Ungate proxies locally to your Claude, ChatGPT/Codex, or Gemini subscription — disable AI training in your provider settings.",
            steps: UNGATE_SUBSCRIPTION_STEPS,
            settings_url: Some("https://claude.ai/settings/data-privacy-controls"),
            settings_link_label: Some("Open Claude Data Privacy Controls"),
            hipaa_baa_note: "Consumer Claude, ChatGPT, and Gemini subscriptions via Ungate do NOT include a HIPAA BAA. Use only for synthetic demos or personal non-covered workflows — never real covered-entity PHI.",
        },
        LlmProviderKind::AnthropicApi => ProviderPrivacyGuide {
            tier: TrainingPrivacyTier::CommercialApiNoTrainByDefault,
            badge_label: "Commercial API · No Training by Default",
            headline: "Anthropic Commercial API does not train on API prompts by default.",
            steps: ANTHROPIC_API_STEPS,
            settings_url: Some("https://claude.ai/settings/data-privacy-controls"),
            settings_link_label: Some("Verify Claude Privacy Controls"),
            hipaa_baa_note: "Real patient PHI requires an executed Anthropic Enterprise/API HIPAA BAA before sending clinical records.",
        },
        LlmProviderKind::GeminiApi => ProviderPrivacyGuide {
            tier: TrainingPrivacyTier::FreeTierMayTrain,
            badge_label: "Free Tier May Train · Check Billing",
            headline: "Google AI Studio free tier prompts may be used to improve Google products — use paid Gemini API billing or Vertex AI.",
            steps: GEMINI_API_STEPS,
            settings_url: Some("https://myactivity.google.com/product/gemini"),
            settings_link_label: Some("Open Gemini Apps Activity"),
            hipaa_baa_note: "Consumer Gemini and AI Studio do NOT include a HIPAA BAA. Real patient PHI requires Google Cloud Vertex AI with an executed Google Cloud HIPAA BAA.",
        },
        LlmProviderKind::OpenAiCompatible => {
            let base = config.effective_base_url().to_ascii_lowercase();
            if url_is_loopback(&base) {
                ProviderPrivacyGuide {
                    tier: TrainingPrivacyTier::OfflineZeroCloud,
                    badge_label: "100% Local Loopback · Zero Cloud",
                    headline: "Local Ollama / LM Studio endpoint — zero data leaves your computer.",
                    steps: OFFLINE_LOCAL_MODEL_STEPS,
                    settings_url: None,
                    settings_link_label: None,
                    hipaa_baa_note: "Inference runs 100% locally on your own hardware; no third-party cloud Business Associate receives data.",
                }
            } else if base.contains("openrouter.ai") {
                ProviderPrivacyGuide {
                    tier: TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired,
                    badge_label: "Enable OpenRouter ZDR",
                    headline: "Disable prompt logging and enable 'Zero Data Retention (ZDR) endpoints only' on OpenRouter.",
                    steps: OPENROUTER_STEPS,
                    settings_url: Some("https://openrouter.ai/settings/privacy"),
                    settings_link_label: Some("Open OpenRouter Privacy Settings"),
                    hipaa_baa_note: "OpenRouter routes across third-party hosts and does not include a HIPAA BAA for real patient PHI.",
                }
            } else {
                ProviderPrivacyGuide {
                    tier: TrainingPrivacyTier::CommercialApiNoTrainByDefault,
                    badge_label: "Commercial API · No Training by Default",
                    headline: "OpenAI API keys do not train on API prompts by default unless your org opts into data sharing.",
                    steps: OPENAI_API_STEPS,
                    settings_url: Some("https://chatgpt.com/#settings/DataControls"),
                    settings_link_label: Some("Open ChatGPT Data Controls"),
                    hipaa_baa_note: "Real patient PHI requires an executed HIPAA BAA with your API provider (e.g. OpenAI API BAA) — consumer subscriptions do not include a BAA.",
                }
            }
        }
    }
}

// =============================================================================
// 3. Browser fetch() Engine & Multi-Step Agentic Tool-Calling Loop
// =============================================================================

/// Result returned when probing a local Ungate proxy server (`GET /health`,
/// `GET /v1/models`, and `GET /auth/{claude,openai,gemini}/accounts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UngateProbeResult {
    pub reachable: bool,
    pub models: Vec<String>,
    pub connected_accounts: Vec<String>,
    pub summary: String,
}

/// Result of starting a subscription OAuth login flow via local Ungate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UngateOAuthStart {
    pub provider: String,
    pub session_id: String,
    pub auth_url: Option<String>,
    pub message: String,
}

/// Full input bundle required to run a live browser-side multi-step agentic turn.
#[derive(Clone, Debug)]
pub struct LiveAgenticInput {
    pub config: LlmProviderConfig,
    pub audience: AgentAudience,
    pub question: String,
    pub turn_index: usize,
    pub max_steps: usize,
    pub active_patient: PatientChart,
    pub panel: Vec<PatientChart>,
    pub allergies_by_patient: HashMap<String, Vec<AllergyEntry>>,
    pub care_tasks: Vec<CareTask>,
    pub visit_questions: Vec<String>,
    pub prepared_reply_drafts: HashMap<String, String>,
    pub prior_working_notes: Vec<WorkingNote>,
    pub panel_wide_scope: bool,
    /// `true` when the workspace holds only built-in synthetic zero-PHI demo
    /// patients; `false` once any real/imported Health Passport or Panel Passport
    /// has been loaded, engaging strict Physician Non-BAA Safe Mode enforcement.
    pub is_synthetic_demo_only: bool,
}

/// Output of a completed live browser-side agentic turn, including any mutated
/// care tasks, visit questions, or clinician-reviewable reply drafts.
#[derive(Clone, Debug)]
pub struct LiveAgenticResult {
    pub turn: AgentTurn,
    pub care_tasks: Vec<CareTask>,
    pub visit_questions: Vec<String>,
    pub prepared_reply_drafts: HashMap<String, String>,
    pub mutated_tasks: bool,
    pub mutated_visit_questions: bool,
    pub mutated_reply_drafts: bool,
}

/// Formats a human-readable engine label stored on [`AgentTurn::engine_label`].
#[must_use]
pub fn format_engine_label(config: &LlmProviderConfig) -> String {
    let model = config.effective_model();
    match config.provider {
        LlmProviderKind::DeterministicLocal => "Built-in Local Harness (100% offline)".to_string(),
        LlmProviderKind::UngateLocal => format!("Ungate · {model} (client-side tools)"),
        LlmProviderKind::AnthropicApi => format!("Anthropic · {model} (client-side tools)"),
        LlmProviderKind::GeminiApi => format!("Gemini · {model} (client-side tools)"),
        LlmProviderKind::OpenAiCompatible => {
            let base = config.effective_base_url().to_ascii_lowercase();
            if url_is_loopback(&base) {
                if base.contains(":11434") {
                    format!("Ollama Local · {model} (100% offline)")
                } else if base.contains(":1234") {
                    format!("LM Studio Local · {model} (100% offline)")
                } else {
                    format!("Local OpenAI Endpoint · {model} (100% offline)")
                }
            } else if base.contains("openrouter.ai") {
                format!("OpenRouter · {model} (client-side tools)")
            } else {
                format!("OpenAI-Compatible · {model} (client-side tools)")
            }
        }
    }
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
async fn browser_fetch_json(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<(u16, String), String> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

    let window = web_sys::window()
        .ok_or_else(|| "Browser window is unavailable in this runtime.".to_string())?;
    let init = RequestInit::new();
    init.set_method(method);
    init.set_mode(RequestMode::Cors);

    let req_headers = Headers::new()
        .map_err(|err| format!("Failed to construct HTTP headers: {}", js_error_text(&err)))?;
    for (k, v) in headers {
        req_headers
            .set(k, v)
            .map_err(|err| format!("Failed to set header {k}: {}", js_error_text(&err)))?;
    }
    init.set_headers(&req_headers);

    if let Some(payload) = body {
        init.set_body(&JsValue::from_str(payload));
    }

    let request = Request::new_with_str_and_init(url, &init)
        .map_err(|err| format!("Invalid request URL '{url}': {}", js_error_text(&err)))?;

    let resp_val = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|err| explain_fetch_failure(url, &js_error_text(&err)))?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|_| "Browser fetch did not return an HTTP Response.".to_string())?;
    let status = resp.status();
    let text_promise = resp
        .text()
        .map_err(|err| format!("Failed to read HTTP response body: {}", js_error_text(&err)))?;
    let text = JsFuture::from(text_promise)
        .await
        .map_err(|err| format!("Failed to decode response text: {}", js_error_text(&err)))?
        .as_string()
        .unwrap_or_default();

    Ok((status, text))
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn js_error_text(err: &wasm_bindgen::JsValue) -> String {
    err.as_string()
        .or_else(|| {
            js_sys::JSON::stringify(err)
                .ok()
                .and_then(|s| s.as_string())
        })
        .unwrap_or_else(|| format!("{err:?}"))
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn explain_fetch_failure(url: &str, raw_err: &str) -> String {
    if url_is_loopback(url) {
        format!(
            "Could not reach local server at {url} ({raw_err}). Verify Ungate (127.0.0.1:47821), Ollama (127.0.0.1:11434), or LM Studio (127.0.0.1:1234) is running locally and accepts CORS requests."
        )
    } else if url.contains("api.openai.com") {
        format!(
            "Browser blocked direct cross-origin request to {url} ({raw_err}). Direct OpenAI browser preflight is commonly restricted by CORS — use local Ungate (http://127.0.0.1:47821), OpenRouter (with ZDR enabled), Anthropic API, Gemini API, or local Ollama/LM Studio."
        )
    } else {
        format!(
            "Network or browser CORS error calling {url} ({raw_err}). If this endpoint blocks direct browser CORS requests, route through local Ungate (http://127.0.0.1:47821) or OpenRouter."
        )
    }
}

/// Probes a local Ungate server via `GET /health`, `GET /v1/models`, and
/// `GET /auth/{claude,openai,gemini}/accounts`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub async fn probe_ungate_server(base_url: &str) -> Result<UngateProbeResult, String> {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        LlmProviderKind::UngateLocal.default_base_url()
    } else {
        base
    };

    let (health_status, health_body) =
        browser_fetch_json("GET", &format!("{base}/health"), &[], None).await?;
    if !(200..300).contains(&health_status) {
        return Err(format!(
            "Ungate health check returned HTTP {health_status}: {}",
            truncate_snippet(&health_body, 160)
        ));
    }

    let mut models = Vec::new();
    if let Ok((200..=299, body)) =
        browser_fetch_json("GET", &normalize_models_url(base), &[], None).await
    {
        if let Ok(parsed) = serde_json::from_str::<Value>(&body) {
            if let Some(arr) = parsed.get("data").and_then(Value::as_array) {
                for item in arr {
                    if let Some(id) = item.get("id").and_then(Value::as_str) {
                        if !id.is_empty() && !models.iter().any(|m| m == id) {
                            models.push(id.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut connected_accounts = Vec::new();
    for (slug, display) in [
        ("claude", "Claude"),
        ("openai", "ChatGPT/Codex"),
        ("gemini", "Gemini"),
    ] {
        let accounts_url = format!("{base}/auth/{slug}/accounts");
        if let Ok((200..=299, body)) = browser_fetch_json("GET", &accounts_url, &[], None).await {
            if let Ok(parsed) = serde_json::from_str::<Value>(&body) {
                if let Some(arr) = parsed.get("accounts").and_then(Value::as_array) {
                    for acct in arr {
                        let label = acct
                            .get("email")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .or_else(|| acct.get("label").and_then(Value::as_str))
                            .unwrap_or("account");
                        let avail = acct
                            .get("availability")
                            .and_then(Value::as_str)
                            .unwrap_or("available");
                        let suffix = if avail == "needs_login" {
                            " (reconnect needed)"
                        } else if avail == "cooling_down" {
                            " (cooling down)"
                        } else {
                            ""
                        };
                        connected_accounts.push(format!("{display}: {label}{suffix}"));
                    }
                }
            }
        }
    }

    let summary = format!(
        "Ungate reachable at {base} · {} model(s) · {} connected account(s)",
        models.len(),
        connected_accounts.len()
    );
    Ok(UngateProbeResult {
        reachable: true,
        models,
        connected_accounts,
        summary,
    })
}

/// Starts an Ungate subscription OAuth flow (`POST /auth/{provider}/start`) for
/// `"claude"`, `"openai"`, or `"gemini"`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub async fn start_ungate_oauth(
    base_url: &str,
    provider: &str,
) -> Result<UngateOAuthStart, String> {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        LlmProviderKind::UngateLocal.default_base_url()
    } else {
        base
    };
    let normalized = provider.trim().to_ascii_lowercase();
    if !matches!(normalized.as_str(), "claude" | "openai" | "gemini") {
        return Err(format!(
            "Unsupported Ungate OAuth provider '{provider}'. Expected claude, openai, or gemini."
        ));
    }

    let url = format!("{base}/auth/{normalized}/start");
    let (status, body) = browser_fetch_json(
        "POST",
        &url,
        &[("content-type", "application/json")],
        Some("{}"),
    )
    .await?;

    let parsed = serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let err_msg = parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Failed to start Ungate OAuth login");
        return Err(format!("Ungate OAuth start HTTP {status}: {err_msg}"));
    }

    let session_id = parsed
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let auth_url = parsed
        .get("authUrl")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let message = if normalized == "claude" {
        "Open the Claude authorization link below, approve sign-in, then paste the returned code into the Claude completion box.".to_string()
    } else {
        "Open the authorization link below in a new tab. Ungate's local callback listener will complete sign-in automatically; then click 'Auto-Detect Local Ungate'.".to_string()
    };

    Ok(UngateOAuthStart {
        provider: normalized,
        session_id,
        auth_url,
        message,
    })
}

/// Completes a Claude OAuth login started via [`start_ungate_oauth`] by calling
/// `POST /auth/claude/complete` with `{ code, sessionId }`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub async fn complete_ungate_claude_oauth(
    base_url: &str,
    code: &str,
    session_id: &str,
) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        LlmProviderKind::UngateLocal.default_base_url()
    } else {
        base
    };
    let trimmed_code = code.trim();
    let trimmed_session = session_id.trim();
    if trimmed_code.is_empty() || trimmed_session.is_empty() {
        return Err("Both the Claude OAuth code and session ID are required.".to_string());
    }

    let payload = json!({
        "code": trimmed_code,
        "sessionId": trimmed_session,
    })
    .to_string();
    let (status, body) = browser_fetch_json(
        "POST",
        &format!("{base}/auth/claude/complete"),
        &[("content-type", "application/json")],
        Some(&payload),
    )
    .await?;

    let parsed = serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
    if !(200..300).contains(&status) || parsed.get("ok").and_then(Value::as_bool) == Some(false) {
        let err = parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Claude OAuth completion failed");
        return Err(format!("Ungate Claude sign-in failed: {err}"));
    }

    let email = parsed
        .get("email")
        .and_then(Value::as_str)
        .unwrap_or("Claude account");
    Ok(format!("Connected {email} in local Ungate!"))
}

/// Tests connectivity and credentials for the currently configured provider.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub async fn test_provider_connection(config: &LlmProviderConfig) -> Result<String, String> {
    match config.provider {
        LlmProviderKind::DeterministicLocal => Ok(
            "Built-in Local Harness is ready (100% offline pure-Rust clinical tools; zero network calls)."
                .to_string(),
        ),
        LlmProviderKind::UngateLocal => {
            let probe = probe_ungate_server(&config.effective_base_url()).await?;
            Ok(probe.summary)
        }
        LlmProviderKind::AnthropicApi => {
            let key = config.api_key_or_token.trim();
            if key.is_empty() {
                return Err("Enter your Anthropic API key first.".to_string());
            }
            let url = normalize_anthropic_messages_url(&config.effective_base_url());
            let model = config.effective_model();
            let payload = json!({
                "model": model,
                "max_tokens": 16,
                "messages": [{ "role": "user", "content": "Reply with OK." }]
            })
            .to_string();
            let (status, body) = browser_fetch_json(
                "POST",
                &url,
                &[
                    ("content-type", "application/json"),
                    ("x-api-key", key),
                    ("anthropic-version", "2023-06-01"),
                    ("anthropic-dangerous-direct-browser-access", "true"),
                ],
                Some(&payload),
            )
            .await?;
            if (200..300).contains(&status) {
                Ok(format!(
                    "Connected directly to Anthropic ({model}) from your browser."
                ))
            } else {
                Err(format!(
                    "Anthropic API returned HTTP {status}: {}",
                    extract_api_error(&body)
                ))
            }
        }
        LlmProviderKind::GeminiApi | LlmProviderKind::OpenAiCompatible => {
            let base = config.effective_base_url();
            let key = config.api_key_or_token.trim();
            if !url_is_loopback(&base) && key.is_empty() {
                return Err(format!(
                    "Enter an API key or OAuth Bearer token for {} (or use a local loopback endpoint).",
                    config.provider.short_label()
                ));
            }
            let auth_header = format!("Bearer {key}");
            let mut headers = vec![("content-type", "application/json")];
            if !key.is_empty() {
                headers.push(("authorization", auth_header.as_str()));
            }
            let models_url = normalize_models_url(&base);
            let (status, body) = browser_fetch_json("GET", &models_url, &headers, None).await?;
            if (200..300).contains(&status) {
                let count = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("data").and_then(Value::as_array).map(Vec::len))
                    .unwrap_or(0);
                let model = config.effective_model();
                Ok(format!(
                    "Connected to {base} · {count} model(s) listed · active model: {model}"
                ))
            } else {
                Err(format!(
                    "Endpoint {models_url} returned HTTP {status}: {}",
                    extract_api_error(&body)
                ))
            }
        }
    }
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn truncate_snippet(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{prefix}…")
    }
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn extract_api_error(body: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = parsed.get("error").and_then(|e| {
            e.get("message")
                .and_then(Value::as_str)
                .or_else(|| e.as_str())
        }) {
            return truncate_snippet(msg, 220);
        }
        if let Some(msg) = parsed.get("message").and_then(Value::as_str) {
            return truncate_snippet(msg, 220);
        }
    }
    truncate_snippet(body, 220)
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn extract_openai_text_content(content: &Value) -> String {
    if let Some(s) = content.as_str() {
        return s.trim().to_string();
    }
    if let Some(parts) = content.as_array() {
        let mut out = Vec::new();
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    out.push(text.trim());
                }
            }
        }
        return out.join("\n");
    }
    String::new()
}

/// Executes a real multi-step client-side agentic tool-calling loop directly
/// from the browser against Ungate, Anthropic API, Gemini API, or any
/// OpenAI-compatible endpoint (OpenAI, OpenRouter, Ollama, LM Studio).
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub async fn run_live_agentic_loop(input: LiveAgenticInput) -> Result<LiveAgenticResult, String> {
    if !input.config.is_external_provider() {
        return Err(
            "Live agentic loop requires an external provider (Ungate, Anthropic, Gemini, or OpenAI-compatible)."
                .to_string(),
        );
    }
    let baa_decision =
        evaluate_physician_baa_gate(&input.config, input.audience, input.is_synthetic_demo_only);
    if let Some(reason) = baa_decision.block_reason() {
        return Err(reason.to_string());
    }
    let question = input.question.trim().to_string();
    if question.is_empty() {
        return Err("Enter a clinical question before running the live agent.".to_string());
    }

    let base_url = input.config.effective_base_url();
    let model = input.config.effective_model();
    let api_key = input.config.api_key_or_token.trim().to_string();
    let needs_key = match input.config.provider {
        LlmProviderKind::AnthropicApi | LlmProviderKind::GeminiApi => true,
        LlmProviderKind::OpenAiCompatible => !url_is_loopback(&base_url),
        LlmProviderKind::UngateLocal | LlmProviderKind::DeterministicLocal => false,
    };
    if needs_key && api_key.is_empty() {
        return Err(format!(
            "An API key or OAuth Bearer token is required for {}.",
            input.config.provider.short_label()
        ));
    }

    let max_steps = input.max_steps.clamp(1, 10);
    let budget = RunBudget {
        max_steps,
        max_tool_calls: max_steps,
        max_citations: 6,
    }
    .clamped();

    let mut system_prompt = build_agent_system_prompt(
        input.audience,
        &input.active_patient,
        input.panel.len(),
        input.config.allow_part2_in_ai,
        input.panel_wide_scope,
    );
    if !input.prior_working_notes.is_empty() {
        system_prompt.push_str("\n\nPrior thread working notes:\n");
        let start = input.prior_working_notes.len().saturating_sub(3);
        for note in &input.prior_working_notes[start..] {
            let cited = if note.cited_record_ids.is_empty() {
                "none".to_string()
            } else {
                note.cited_record_ids.join(", ")
            };
            system_prompt.push_str(&format!(
                "- Turn {}: {} [records: {}]\n",
                note.turn_index, note.summary, cited
            ));
        }
    }

    let run_id = format!(
        "live-{}-t{}",
        input.active_patient.id,
        input.turn_index.max(1)
    );
    let mut events = vec![AgentEvent::RunStarted {
        run_id: run_id.clone(),
        patient_id: input.active_patient.id.clone(),
        audience: input.audience,
        max_steps,
    }];

    let mut care_tasks = input.care_tasks;
    let mut visit_questions = input.visit_questions;
    let mut prepared_reply_drafts = input.prepared_reply_drafts;
    let mut mutated_tasks = false;
    let mut mutated_visit_questions = false;
    let mut mutated_reply_drafts = false;

    let mut steps: Vec<AgentStep> = Vec::new();
    let mut citations: Vec<ChatCitation> = Vec::new();
    let mut seen_citation_ids: HashSet<String> = HashSet::new();
    let mut cited_values: Vec<CitedValue> = Vec::new();
    let mut seen_values: HashSet<(String, String, String)> = HashSet::new();
    let mut latest_working_note: Option<WorkingNote> = None;

    let mut final_answer = String::new();
    let mut outcome = HarnessOutcome::CutOff {
        budget_limit: max_steps,
    };

    if matches!(input.config.provider, LlmProviderKind::AnthropicApi) {
        let endpoint = normalize_anthropic_messages_url(&base_url);
        let tools = anthropic_tools_json(input.audience);
        let mut messages: Vec<Value> = vec![json!({
            "role": "user",
            "content": question
        })];

        for round in 0..max_steps {
            let req_body = json!({
                "model": model,
                "max_tokens": 1400,
                "system": system_prompt,
                "messages": messages,
                "tools": tools
            })
            .to_string();

            let (status, resp_text) = browser_fetch_json(
                "POST",
                &endpoint,
                &[
                    ("content-type", "application/json"),
                    ("x-api-key", api_key.as_str()),
                    ("anthropic-version", "2023-06-01"),
                    ("anthropic-dangerous-direct-browser-access", "true"),
                ],
                Some(&req_body),
            )
            .await?;

            if !(200..300).contains(&status) {
                return Err(format!(
                    "Anthropic API error (HTTP {status}): {}",
                    extract_api_error(&resp_text)
                ));
            }

            let parsed: Value = serde_json::from_str(&resp_text)
                .map_err(|err| format!("Malformed JSON from Anthropic API: {err}"))?;
            let content_blocks = parsed
                .get("content")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            let mut text_parts = Vec::new();
            let mut tool_uses: Vec<(String, String, Value)> = Vec::new();
            for block in &content_blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(txt) = block.get("text").and_then(Value::as_str) {
                            if !txt.trim().is_empty() {
                                text_parts.push(txt.trim().to_string());
                            }
                        }
                    }
                    Some("tool_use") => {
                        let id = block
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("toolu_missing")
                            .to_string();
                        let name = block
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        let args = block.get("input").cloned().unwrap_or_else(|| json!({}));
                        tool_uses.push((id, name, args));
                    }
                    _ => {}
                }
            }

            if !text_parts.is_empty() {
                final_answer = text_parts.join("\n\n");
            }

            if tool_uses.is_empty() {
                outcome = HarnessOutcome::Finished;
                break;
            }

            messages.push(json!({
                "role": "assistant",
                "content": content_blocks
            }));

            let mut tool_results_blocks = Vec::new();
            for (tool_use_id, tool_name, args) in tool_uses {
                let step_index = steps.len() + 1;
                let mut ctx = ToolExecutionContext {
                    audience: input.audience,
                    active_patient: &input.active_patient,
                    panel: &input.panel,
                    allergies_by_patient: &input.allergies_by_patient,
                    care_tasks: &mut care_tasks,
                    visit_questions: &mut visit_questions,
                    prepared_reply_drafts: &mut prepared_reply_drafts,
                    allow_part2_in_ai: input.config.allow_part2_in_ai,
                    panel_wide_scope: input.panel_wide_scope,
                };
                let call_outcome = execute_tool_call_json(
                    step_index,
                    input.turn_index,
                    &tool_name,
                    &args,
                    &mut ctx,
                );
                mutated_tasks |= call_outcome.mutated_tasks;
                mutated_visit_questions |= call_outcome.mutated_visit_questions;
                mutated_reply_drafts |= call_outcome.mutated_reply_drafts;

                events.push(AgentEvent::ToolCalled {
                    step_index,
                    tool_name: call_outcome.step.tool_name.clone(),
                    tool_label: call_outcome.step.tool_label.clone(),
                    arguments_summary: call_outcome.step.arguments_summary.clone(),
                });
                events.push(AgentEvent::ToolCompleted {
                    step: call_outcome.step.clone(),
                });
                let is_error = matches!(
                    call_outcome.step.status,
                    ToolExecutionStatus::Refused { .. }
                );
                steps.push(call_outcome.step);

                for c in call_outcome.citations {
                    if seen_citation_ids.insert(c.record_id.clone()) {
                        citations.push(c);
                    }
                }
                for cv in call_outcome.cited_values {
                    let key = (cv.record_id.clone(), cv.label.clone(), cv.value.clone());
                    if seen_values.insert(key) {
                        cited_values.push(cv);
                    }
                }
                if let Some(note) = call_outcome.working_note {
                    events.push(AgentEvent::WorkingNoteSaved { note: note.clone() });
                    latest_working_note = Some(note);
                }

                tool_results_blocks.push(json!({
                    "type": "tool_result",
                    "tool_use_id": tool_use_id,
                    "content": call_outcome.result_json.to_string(),
                    "is_error": is_error
                }));
            }

            messages.push(json!({
                "role": "user",
                "content": tool_results_blocks
            }));

            if round + 1 == max_steps {
                outcome = HarnessOutcome::CutOff {
                    budget_limit: max_steps,
                };
            }
        }
    } else {
        let endpoint = normalize_openai_chat_completions_url(&base_url);
        let tools = openai_tools_json(input.audience);
        let mut messages: Vec<Value> = vec![
            json!({ "role": "system", "content": system_prompt }),
            json!({ "role": "user", "content": question }),
        ];

        let auth_header = format!("Bearer {api_key}");
        let mut headers = vec![("content-type", "application/json")];
        if !api_key.is_empty() {
            headers.push(("authorization", auth_header.as_str()));
        }

        for round in 0..max_steps {
            let req_body = json!({
                "model": model,
                "messages": messages,
                "tools": tools,
                "tool_choice": "auto"
            })
            .to_string();

            let (status, resp_text) =
                browser_fetch_json("POST", &endpoint, &headers, Some(&req_body)).await?;

            if !(200..300).contains(&status) {
                return Err(format!(
                    "{} error (HTTP {status}): {}",
                    input.config.provider.short_label(),
                    extract_api_error(&resp_text)
                ));
            }

            let parsed: Value = serde_json::from_str(&resp_text)
                .map_err(|err| format!("Malformed JSON from model endpoint: {err}"))?;
            let message = parsed
                .get("choices")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("message"))
                .cloned()
                .ok_or_else(|| "Model response did not include choices[0].message.".to_string())?;

            let text = message
                .get("content")
                .map(extract_openai_text_content)
                .unwrap_or_default();
            if !text.is_empty() {
                final_answer = text;
            }

            let tool_calls = message
                .get("tool_calls")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            if tool_calls.is_empty() {
                outcome = HarnessOutcome::Finished;
                break;
            }

            messages.push(message);

            for tc in tool_calls {
                let call_id = tc
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("call_missing")
                    .to_string();
                let func = tc.get("function").unwrap_or(&Value::Null);
                let tool_name = func
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let raw_args = func.get("arguments").unwrap_or(&Value::Null);
                let args: Value = match raw_args {
                    Value::String(s) if !s.trim().is_empty() => {
                        serde_json::from_str(s).unwrap_or_else(|_| json!({}))
                    }
                    Value::Object(_) => raw_args.clone(),
                    _ => json!({}),
                };

                let step_index = steps.len() + 1;
                let mut ctx = ToolExecutionContext {
                    audience: input.audience,
                    active_patient: &input.active_patient,
                    panel: &input.panel,
                    allergies_by_patient: &input.allergies_by_patient,
                    care_tasks: &mut care_tasks,
                    visit_questions: &mut visit_questions,
                    prepared_reply_drafts: &mut prepared_reply_drafts,
                    allow_part2_in_ai: input.config.allow_part2_in_ai,
                    panel_wide_scope: input.panel_wide_scope,
                };
                let call_outcome = execute_tool_call_json(
                    step_index,
                    input.turn_index,
                    &tool_name,
                    &args,
                    &mut ctx,
                );
                mutated_tasks |= call_outcome.mutated_tasks;
                mutated_visit_questions |= call_outcome.mutated_visit_questions;
                mutated_reply_drafts |= call_outcome.mutated_reply_drafts;

                events.push(AgentEvent::ToolCalled {
                    step_index,
                    tool_name: call_outcome.step.tool_name.clone(),
                    tool_label: call_outcome.step.tool_label.clone(),
                    arguments_summary: call_outcome.step.arguments_summary.clone(),
                });
                events.push(AgentEvent::ToolCompleted {
                    step: call_outcome.step.clone(),
                });
                steps.push(call_outcome.step);

                for c in call_outcome.citations {
                    if seen_citation_ids.insert(c.record_id.clone()) {
                        citations.push(c);
                    }
                }
                for cv in call_outcome.cited_values {
                    let key = (cv.record_id.clone(), cv.label.clone(), cv.value.clone());
                    if seen_values.insert(key) {
                        cited_values.push(cv);
                    }
                }
                if let Some(note) = call_outcome.working_note {
                    events.push(AgentEvent::WorkingNoteSaved { note: note.clone() });
                    latest_working_note = Some(note);
                }

                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": call_outcome.result_json.to_string()
                }));
            }

            if round + 1 == max_steps {
                outcome = HarnessOutcome::CutOff {
                    budget_limit: max_steps,
                };
            }
        }
    }

    if final_answer.trim().is_empty() {
        if matches!(outcome, HarnessOutcome::CutOff { .. }) {
            final_answer = format!(
                "Reached the {max_steps}-step tool-calling budget after executing {} client-side tool call(s). Expand the agent trace above to inspect gathered evidence or ask a narrower follow-up.",
                steps.len()
            );
        } else {
            final_answer =
                "The model returned an empty response. Try asking a more specific chart question."
                    .to_string();
        }
    }

    let grounded = !citations.is_empty() || !steps.is_empty();
    let part2_basis = if input.config.allow_part2_in_ai {
        "42 CFR Part 2 SUD opt-in enabled; § 2.31(b) counseling notes withheld"
    } else {
        "42 CFR Part 2 AI Shield active (SUD & § 2.31(b) records stripped)"
    };
    let basis = format!(
        "Live client-side tool loop · {} tool step(s) · {} cited record(s) · {part2_basis}",
        steps.len(),
        citations.len()
    );
    let engine_label = format_engine_label(&input.config);

    events.push(AgentEvent::AnswerReady {
        grounded,
        answer: final_answer.clone(),
        citations: citations.clone(),
        cited_values: cited_values.clone(),
    });
    events.push(AgentEvent::RunFinished {
        outcome: outcome.clone(),
        steps_used: steps.len(),
        tool_calls_used: steps.len(),
    });

    let turn = AgentTurn {
        run_id,
        turn_index: input.turn_index,
        patient_id: input.active_patient.id,
        audience: input.audience,
        question,
        outcome,
        grounded,
        answer: final_answer,
        basis,
        engine_label,
        steps,
        citations,
        cited_values,
        working_note: latest_working_note,
        budget,
        events,
    };

    Ok(LiveAgenticResult {
        turn,
        care_tasks,
        visit_questions,
        prepared_reply_drafts,
        mutated_tasks,
        mutated_visit_questions,
        mutated_reply_drafts,
    })
}

// =============================================================================
// 4. Reusable Leptos Components
// =============================================================================

/// Reusable BYOK & Ungate AI Provider Connect Bar with built-in AI Training
/// Opt-Out guide, 42 CFR Part 2 AI Shield, and honest HIPAA/BAA notice.
#[component]
pub fn AiProviderConnectBar(
    config: RwSignal<LlmProviderConfig>,
    audience: AgentAudience,
    #[prop(optional)] compact_default: bool,
    #[prop(optional)] is_synthetic_demo_only: Option<Signal<bool>>,
    /// Render the BAA opt-in checkbox inside the expanded drawer (`true` by
    /// default). Set to `false` when the parent page already displays an
    /// always-visible BAA toggle directly adjacent.
    #[prop(default = true)]
    show_baa_checkbox: bool,
) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let show_all_guides = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let status_notice = RwSignal::new(Option::<String>::None);
    let error_notice = RwSignal::new(Option::<String>::None);
    let detected_models = RwSignal::new(Vec::<String>::new());
    let connected_accounts = RwSignal::new(Vec::<String>::new());
    let pending_oauth = RwSignal::new(Option::<UngateOAuthStart>::None);
    let claude_code_input = RwSignal::new(String::new());

    let is_physician = audience == AgentAudience::Physician;
    let synthetic_only = move || is_synthetic_demo_only.map(|s| s.get()).unwrap_or(true);
    let active_provider = Memo::new(move |_| config.get().provider);
    let active_guide = Memo::new(move |_| provider_privacy_guide(&config.get()));
    let baa_gate =
        Memo::new(move |_| evaluate_physician_baa_gate(&config.get(), audience, synthetic_only()));

    let apply_preset_click = move |preset: &'static str| {
        error_notice.set(None);
        status_notice.set(None);
        config.update(|cfg| {
            cfg.apply_preset(preset);
            save_byok_config(cfg);
        });
    };

    let on_probe_ungate = move |_| {
        error_notice.set(None);
        status_notice.set(None);
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            let base = config.get_untracked().effective_base_url();
            busy.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match probe_ungate_server(&base).await {
                    Ok(res) => {
                        if let Some(first_model) = res.models.first() {
                            config.update(|cfg| {
                                if cfg.model.trim().is_empty() {
                                    cfg.model = first_model.clone();
                                    save_byok_config(cfg);
                                }
                            });
                        }
                        detected_models.set(res.models);
                        connected_accounts.set(res.connected_accounts);
                        status_notice.set(Some(res.summary));
                    }
                    Err(err) => error_notice.set(Some(err)),
                }
                busy.set(false);
            });
        }
    };

    let trigger_ungate_oauth = move |provider_slug: &'static str| {
        error_notice.set(None);
        status_notice.set(None);
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            let base = config.get_untracked().effective_base_url();
            busy.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match start_ungate_oauth(&base, provider_slug).await {
                    Ok(started) => {
                        status_notice.set(Some(started.message.clone()));
                        pending_oauth.set(Some(started));
                    }
                    Err(err) => error_notice.set(Some(err)),
                }
                busy.set(false);
            });
        }
        #[cfg(not(any(feature = "csr", feature = "hydrate")))]
        {
            let _ = provider_slug;
        }
    };

    let on_complete_claude_oauth = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        error_notice.set(None);
        status_notice.set(None);
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            let base = config.get_untracked().effective_base_url();
            let code = claude_code_input.get_untracked();
            let session_id = pending_oauth
                .get_untracked()
                .map(|s| s.session_id)
                .unwrap_or_default();
            busy.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match complete_ungate_claude_oauth(&base, &code, &session_id).await {
                    Ok(msg) => {
                        claude_code_input.set(String::new());
                        pending_oauth.set(None);
                        status_notice.set(Some(msg));
                        if let Ok(probe) = probe_ungate_server(&base).await {
                            detected_models.set(probe.models);
                            connected_accounts.set(probe.connected_accounts);
                        }
                    }
                    Err(err) => error_notice.set(Some(err)),
                }
                busy.set(false);
            });
        }
    };

    let on_test_connection = move |_| {
        error_notice.set(None);
        status_notice.set(None);
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            let snapshot = config.get_untracked();
            busy.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match test_provider_connection(&snapshot).await {
                    Ok(msg) => status_notice.set(Some(msg)),
                    Err(err) => error_notice.set(Some(err)),
                }
                busy.set(false);
            });
        }
    };

    let container_cls = if compact_default {
        "rounded-xl border border-white/10 bg-slate-950/65 px-3.5 py-2.5 text-xs text-slate-200"
    } else {
        "rounded-2xl border border-white/15 bg-slate-950/80 p-3.5 text-xs text-slate-200"
    };

    view! {
        <section
            data-byok-connect-bar="true"
            data-byok-audience=audience.label()
            data-byok-compact=compact_default.to_string()
            class=container_cls
        >
            // Compact 1-line status pill & toggle bar
            <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex flex-wrap items-center gap-2">
                    <span class="inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-slate-900 px-2.5 py-0.5 text-[11px] font-semibold text-white">
                        <span class=move || {
                            if config.get().is_external_provider() {
                                "h-1.5 w-1.5 rounded-full bg-cyan-400"
                            } else {
                                "h-1.5 w-1.5 rounded-full bg-emerald-400"
                            }
                        }></span>
                        {move || {
                            let cfg = config.get();
                            if cfg.is_external_provider() {
                                format!("{} · {}", cfg.provider.short_label(), cfg.effective_model())
                            } else {
                                cfg.provider.short_label().to_string()
                            }
                        }}
                    </span>
                    {move || {
                        let guide = active_guide.get();
                        let cls = guide.tier.badge_classes();
                        view! {
                            <span class=format!("rounded-full border px-2.5 py-0.5 text-[10px] font-semibold {cls}")>
                                {guide.badge_label}
                            </span>
                        }
                    }}
                    <span class=move || {
                        if config.get().allow_part2_in_ai {
                            "inline-flex items-center gap-0.5 rounded-full border border-amber-400/45 bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-200"
                        } else {
                            "inline-flex items-center gap-0.5 rounded-full border border-emerald-400/35 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-medium text-emerald-200"
                        }
                    }>
                        <span>
                            {move || {
                                if config.get().allow_part2_in_ai {
                                    "Part 2 SUD Opt-In Active (§ 2.31(b) withheld)"
                                } else {
                                    "42 CFR Part 2 Shield: ON"
                                }
                            }}
                        </span>
                        {(!is_physician).then(|| view! {
                            <InfoTip
                                term="42 CFR Part 2 Shield"
                                text="Extra federal privacy lock: substance-use treatment records and counseling notes are stripped out before any AI helper reads your chart."
                            />
                        })}
                    </span>
                    {is_physician.then(|| view! {
                        <span
                            data-physician-baa-status="true"
                            class=move || {
                                let cfg = config.get();
                                if cfg.physician_executed_baa
                                    && cfg.baa_eligibility() == ProviderBaaEligibility::EnterpriseBaaEligible
                                {
                                    "rounded-full border border-emerald-400/50 bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-200"
                                } else if !baa_gate.get().is_allowed() {
                                    "rounded-full border border-rose-400/50 bg-rose-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-rose-200"
                                } else {
                                    "rounded-full border border-amber-400/45 bg-amber-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-amber-200"
                                }
                            }
                        >
                            {move || {
                                let cfg = config.get();
                                if cfg.physician_executed_baa
                                    && cfg.baa_eligibility() == ProviderBaaEligibility::EnterpriseBaaEligible
                                {
                                    "Executed BAA Mode · Full Panel Harness"
                                } else if synthetic_only() {
                                    "Non-BAA Safe Mode (Synthetic Demo)"
                                } else if cfg.baa_eligibility() == ProviderBaaEligibility::LocalOfflineSafe {
                                    "Non-BAA Safe Mode · 100% Local/Offline"
                                } else {
                                    "Non-BAA Safe Mode · Cloud Blocked"
                                }
                            }}
                        </span>
                    })}
                </div>

                <button
                    type="button"
                    aria-expanded=move || expanded.get().to_string()
                    on:click=move |_| expanded.update(|v| *v = !*v)
                    class="min-h-[32px] rounded-full border border-cyan-400/40 bg-cyan-500/10 px-3 py-1 text-[11px] font-semibold text-cyan-200 transition hover:bg-cyan-500/20"
                >
                    {move || if expanded.get() {
                        "Hide AI Connection ▴"
                    } else {
                        "Connect Your AI / Privacy Guide ▾"
                    }}
                </button>
            </div>

            // Expandable BYOK drawer (kept in DOM with CSS `hidden` when collapsed so
            // SSR output and screen-reader semantics stay clean while compact_default stays calm)
            <div class=move || {
                if expanded.get() {
                    "mt-3.5 space-y-3.5 border-t border-white/10 pt-3.5"
                } else {
                    "hidden"
                }
            }>
                // Zero-server reassurance strip
                <p class="rounded-lg border border-emerald-400/25 bg-emerald-500/10 px-3 py-2 text-[11px] leading-relaxed text-emerald-100">
                    "Zero server storage: dabney.moe never receives your health records, prompts, or API keys — calls go straight from your browser to your chosen AI."
                </p>

                // Provider quick-preset buttons
                <div class="space-y-1.5">
                    <p class="flex flex-wrap items-center gap-1 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                        <span>
                            {if is_physician {
                                "Choose AI Backend (Client-Side Tool Execution)"
                            } else {
                                "Optional: Connect Your Own AI (BYOK) — Free Built-In Offline Helper Active by Default"
                            }}
                        </span>
                        {(!is_physician).then(|| view! {
                            <InfoTip
                                term="BYOK (Connect Your Own AI)"
                                text="You don't need an account — Built-in Offline runs right in your browser. Optional: connect a local AI app on your computer (Ollama, LM Studio, or Ungate) or your own Claude/ChatGPT/Gemini API key."
                            />
                        })}
                    </p>
                    {(!is_physician).then(|| view! {
                        <p class="text-[11px] leading-relaxed text-slate-300">
                            "Stay on Built-in Offline for zero accounts and zero internet calls, or pick a local AI app (Ollama, LM Studio, or Ungate) or your own cloud AI key (OpenRouter ZDR = Zero Data Retention)."
                        </p>
                    })}
                    <div class="flex flex-wrap gap-1.5">
                        {[
                            ("local", "Built-in Offline"),
                            ("ungate", "Ungate (Claude / Codex / Gemini Sub)"),
                            ("anthropic", "Anthropic API"),
                            ("gemini", "Gemini API"),
                            ("openai", "OpenAI API"),
                            ("openrouter", "OpenRouter (ZDR)"),
                            ("ollama", "Ollama (100% Local)"),
                            ("lmstudio", "LM Studio (100% Local)"),
                        ]
                        .into_iter()
                        .map(|(preset_id, label)| {
                            let is_active = move || {
                                let cfg = config.get();
                                let base = cfg.effective_base_url().to_ascii_lowercase();
                                match preset_id {
                                    "local" => cfg.provider == LlmProviderKind::DeterministicLocal,
                                    "ungate" => cfg.provider == LlmProviderKind::UngateLocal,
                                    "anthropic" => cfg.provider == LlmProviderKind::AnthropicApi,
                                    "gemini" => cfg.provider == LlmProviderKind::GeminiApi,
                                    "openrouter" => {
                                        cfg.provider == LlmProviderKind::OpenAiCompatible
                                            && base.contains("openrouter.ai")
                                    }
                                    "ollama" => {
                                        cfg.provider == LlmProviderKind::OpenAiCompatible
                                            && base.contains(":11434")
                                    }
                                    "lmstudio" => {
                                        cfg.provider == LlmProviderKind::OpenAiCompatible
                                            && base.contains(":1234")
                                    }
                                    "openai" => {
                                        cfg.provider == LlmProviderKind::OpenAiCompatible
                                            && !base.contains("openrouter.ai")
                                            && !base.contains(":11434")
                                            && !base.contains(":1234")
                                    }
                                    _ => false,
                                }
                            };
                            view! {
                                <button
                                    type="button"
                                    on:click=move |_| apply_preset_click(preset_id)
                                    class=move || {
                                        if is_active() {
                                            "rounded-lg border border-cyan-400/60 bg-cyan-500/20 px-2.5 py-1.5 text-[11px] font-semibold text-white"
                                        } else {
                                            "rounded-lg border border-white/10 bg-slate-900/75 px-2.5 py-1.5 text-[11px] font-medium text-slate-300 transition hover:border-white/25 hover:text-white"
                                        }
                                    }
                                >
                                    {label}
                                </button>
                            }
                        })
                        .collect_view()}
                    </div>
                </div>

                // Ungate Local Proxy controls & 1-click Subscription OAuth
                {move || (active_provider.get() == LlmProviderKind::UngateLocal).then(|| view! {
                    <div class="space-y-3 rounded-xl border border-cyan-400/25 bg-slate-900/75 p-3">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <div>
                                <p class="text-xs font-semibold text-white">
                                    "Local Ungate Proxy (Use Existing Claude / ChatGPT Codex / Gemini Subscriptions)"
                                </p>
                                <p class="text-[11px] text-slate-400">
                                    "Connects directly from your browser to Ungate on 127.0.0.1:47821."
                                </p>
                            </div>
                            <button
                                type="button"
                                disabled=move || busy.get()
                                on:click=on_probe_ungate
                                class="min-h-[34px] rounded-lg border border-cyan-400/50 bg-cyan-500/15 px-3 py-1.5 text-[11px] font-semibold text-cyan-100 transition hover:bg-cyan-500/25 disabled:opacity-50"
                            >
                                {move || if busy.get() { "Checking Ungate…" } else { "Auto-Detect Local Ungate" }}
                            </button>
                        </div>

                        <div class="grid gap-2.5 sm:grid-cols-2">
                            <label class="space-y-1">
                                <span class="block text-[11px] font-medium text-slate-300">
                                    "Ungate Endpoint URL"
                                </span>
                                <input
                                    type="url"
                                    placeholder="http://127.0.0.1:47821"
                                    prop:value=move || config.get().base_url
                                    on:input=move |ev| {
                                        let val = event_target_value(&ev);
                                        config.update(|cfg| {
                                            cfg.base_url = val;
                                            save_byok_config(cfg);
                                        });
                                    }
                                    class="w-full rounded-lg border border-white/15 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                />
                            </label>
                            <label class="space-y-1">
                                <span class="block text-[11px] font-medium text-slate-300">
                                    "Model ID"
                                </span>
                                <input
                                    type="text"
                                    placeholder="claude-sonnet-4-5"
                                    prop:value=move || config.get().model
                                    on:input=move |ev| {
                                        let val = event_target_value(&ev);
                                        config.update(|cfg| {
                                            cfg.model = val;
                                            save_byok_config(cfg);
                                        });
                                    }
                                    class="w-full rounded-lg border border-white/15 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                />
                            </label>
                        </div>

                        // Detected or suggested model chips
                        <div class="flex flex-wrap items-center gap-1.5">
                            <span class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                "Models:"
                            </span>
                            {move || {
                                let detected = detected_models.get();
                                let list: Vec<String> = if detected.is_empty() {
                                    LlmProviderKind::UngateLocal
                                        .suggested_models()
                                        .iter()
                                        .map(|m| (*m).to_string())
                                        .collect()
                                } else {
                                    detected.into_iter().take(12).collect()
                                };
                                list.into_iter()
                                    .map(|m| {
                                        let m_click = m.clone();
                                        view! {
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    let chosen = m_click.clone();
                                                    config.update(|cfg| {
                                                        cfg.model = chosen;
                                                        save_byok_config(cfg);
                                                    });
                                                }
                                                class="rounded-full border border-white/15 bg-slate-950 px-2 py-0.5 font-mono text-[10px] text-cyan-200 transition hover:border-cyan-400/50 hover:bg-cyan-500/15"
                                            >
                                                {m}
                                            </button>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </div>

                        // Connected accounts list from probe
                        {move || {
                            let accts = connected_accounts.get();
                            (!accts.is_empty()).then(|| view! {
                                <div class="flex flex-wrap items-center gap-1.5">
                                    <span class="text-[10px] font-semibold uppercase tracking-wider text-emerald-300">
                                        "Connected:"
                                    </span>
                                    {accts
                                        .into_iter()
                                        .map(|a| view! {
                                            <span class="rounded-full border border-emerald-400/35 bg-emerald-500/10 px-2 py-0.5 text-[10px] text-emerald-200">
                                                {a}
                                            </span>
                                        })
                                        .collect_view()}
                                </div>
                            })
                        }}

                        // 1-click Subscription OAuth triggers via local Ungate
                        <div class="space-y-2 border-t border-white/10 pt-2.5">
                            <p class="text-[11px] font-semibold text-slate-300">
                                "Sign in with Subscription via Local Ungate:"
                            </p>
                            <div class="flex flex-wrap gap-1.5">
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| trigger_ungate_oauth("claude")
                                    class="rounded-lg border border-amber-400/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-semibold text-amber-100 transition hover:bg-amber-500/20 disabled:opacity-50"
                                >
                                    "Sign in with Claude (Ungate)"
                                </button>
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| trigger_ungate_oauth("openai")
                                    class="rounded-lg border border-emerald-400/40 bg-emerald-500/10 px-2.5 py-1 text-[11px] font-semibold text-emerald-100 transition hover:bg-emerald-500/20 disabled:opacity-50"
                                >
                                    "Sign in with ChatGPT / Codex (Ungate)"
                                </button>
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=move |_| trigger_ungate_oauth("gemini")
                                    class="rounded-lg border border-sky-400/40 bg-sky-500/10 px-2.5 py-1 text-[11px] font-semibold text-sky-100 transition hover:bg-sky-500/20 disabled:opacity-50"
                                >
                                    "Sign in with Gemini (Ungate)"
                                </button>
                            </div>

                            // Active OAuth handoff link + Claude code-paste completion form
                            {move || pending_oauth.get().map(|oauth| {
                                let is_claude = oauth.provider == "claude";
                                view! {
                                    <div class="space-y-2 rounded-lg border border-cyan-400/35 bg-slate-950/90 p-2.5 text-[11px]">
                                        <p class="text-slate-200">{oauth.message}</p>
                                        {oauth.auth_url.map(|url| {
                                            let click_url = url.clone();
                                            view! {
                                                <a
                                                    href=url
                                                    target="_blank"
                                                    rel="noopener noreferrer"
                                                    on:click=move |ev| {
                                                        if open_site_or_external(&click_url) {
                                                            ev.prevent_default();
                                                        }
                                                    }
                                                    class="inline-flex items-center gap-1 rounded-md border border-cyan-400/50 bg-cyan-500/15 px-2.5 py-1 font-semibold text-cyan-100 hover:bg-cyan-500/25"
                                                >
                                                    "Open Provider Sign-In Window ↗"
                                                </a>
                                            }
                                        })}
                                        {is_claude.then(|| view! {
                                            <form on:submit=on_complete_claude_oauth class="flex flex-wrap items-center gap-2 pt-1">
                                                <input
                                                    type="text"
                                                    placeholder="Paste Claude authorization code here…"
                                                    prop:value=move || claude_code_input.get()
                                                    on:input=move |ev| claude_code_input.set(event_target_value(&ev))
                                                    class="min-w-[200px] flex-1 rounded-lg border border-white/15 bg-slate-900 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                                />
                                                <button
                                                    type="submit"
                                                    disabled=move || busy.get()
                                                    class="rounded-lg bg-cyan-500 px-3 py-1.5 text-[11px] font-semibold text-slate-950 transition hover:bg-cyan-400 disabled:opacity-50"
                                                >
                                                    "Complete Claude Sign-In"
                                                </button>
                                            </form>
                                        })}
                                    </div>
                                }
                            })}
                        </div>
                    </div>
                })}

                // Direct API / OAuth / Local OpenAI-Compatible configuration
                {move || {
                    let kind = active_provider.get();
                    matches!(
                        kind,
                        LlmProviderKind::AnthropicApi
                            | LlmProviderKind::GeminiApi
                            | LlmProviderKind::OpenAiCompatible
                    )
                    .then(|| view! {
                        <div class="space-y-3 rounded-xl border border-white/10 bg-slate-900/75 p-3">
                            <div class="grid gap-2.5 sm:grid-cols-2">
                                <label class="space-y-1">
                                    <span class="block text-[11px] font-medium text-slate-300">
                                        "API Base URL"
                                    </span>
                                    <input
                                        type="url"
                                        placeholder=kind.default_base_url()
                                        prop:value=move || config.get().base_url
                                        on:input=move |ev| {
                                            let val = event_target_value(&ev);
                                            config.update(|cfg| {
                                                cfg.base_url = val;
                                                if cfg.baa_eligibility()
                                                    == ProviderBaaEligibility::ConsumerNonBaa
                                                {
                                                    cfg.physician_executed_baa = false;
                                                }
                                                save_byok_config(cfg);
                                            });
                                        }
                                        class="w-full rounded-lg border border-white/15 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                    />
                                </label>
                                <label class="space-y-1">
                                    <span class="block text-[11px] font-medium text-slate-300">
                                        "Model ID"
                                    </span>
                                    <input
                                        type="text"
                                        placeholder=kind.default_model()
                                        prop:value=move || config.get().model
                                        on:input=move |ev| {
                                            let val = event_target_value(&ev);
                                            config.update(|cfg| {
                                                cfg.model = val;
                                                save_byok_config(cfg);
                                            });
                                        }
                                        class="w-full rounded-lg border border-white/15 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                    />
                                </label>
                            </div>

                            // Suggested model chips
                            <div class="flex flex-wrap items-center gap-1.5">
                                <span class="text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                                    "Suggested:"
                                </span>
                                {kind
                                    .suggested_models()
                                    .iter()
                                    .map(|m| {
                                        let m_str = *m;
                                        view! {
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    config.update(|cfg| {
                                                        cfg.model = m_str.to_string();
                                                        save_byok_config(cfg);
                                                    });
                                                }
                                                class="rounded-full border border-white/15 bg-slate-950 px-2 py-0.5 font-mono text-[10px] text-cyan-200 transition hover:border-cyan-400/50 hover:bg-cyan-500/15"
                                            >
                                                {m_str}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>

                            <label class="block space-y-1">
                                <span class="block text-[11px] font-medium text-slate-300">
                                    {move || {
                                        if config.get().is_local_loopback() {
                                            "API Key / OAuth Bearer Token (optional for local Ollama / LM Studio)"
                                        } else {
                                            "API Key / OAuth Bearer Token (browser memory only by default)"
                                        }
                                    }}
                                </span>
                                <input
                                    type="password"
                                    autocomplete="off"
                                    placeholder="sk-... / AIza... / OAuth token"
                                    prop:value=move || config.get().api_key_or_token
                                    on:input=move |ev| {
                                        let val = event_target_value(&ev);
                                        config.update(|cfg| {
                                            cfg.api_key_or_token = val;
                                            save_byok_config(cfg);
                                        });
                                    }
                                    class="w-full rounded-lg border border-white/15 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                                />
                            </label>

                            <div class="flex flex-wrap items-center justify-between gap-2">
                                <label class="inline-flex cursor-pointer items-center gap-2 text-[11px] text-slate-300">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || config.get().remember_secret_locally
                                        on:change=move |ev| {
                                            let checked = event_target_checked(&ev);
                                            config.update(|cfg| {
                                                cfg.remember_secret_locally = checked;
                                                save_byok_config(cfg);
                                            });
                                        }
                                        class="h-3.5 w-3.5 rounded border-white/25 bg-slate-950 text-cyan-500"
                                    />
                                    <span>
                                        "Remember key in this browser only (OFF by default — stored in localStorage only if checked)"
                                    </span>
                                </label>
                                <button
                                    type="button"
                                    disabled=move || busy.get()
                                    on:click=on_test_connection
                                    class="min-h-[34px] rounded-lg border border-cyan-400/50 bg-cyan-500/15 px-3 py-1.5 text-[11px] font-semibold text-cyan-100 transition hover:bg-cyan-500/25 disabled:opacity-50"
                                >
                                    {move || if busy.get() { "Testing…" } else { "Test Connection" }}
                                </button>
                            </div>
                        </div>
                    })
                }}

                // Inline test / probe / OAuth status messages
                {move || status_notice.get().map(|msg| view! {
                    <p role="status" aria-live="polite" class="rounded-lg border border-emerald-400/35 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-100">
                        {msg}
                    </p>
                })}
                {move || error_notice.get().map(|err| view! {
                    <p role="alert" class="rounded-lg border border-rose-400/40 bg-rose-500/10 px-3 py-2 text-[11px] text-rose-100">
                        {err}
                    </p>
                })}

                // Physician Executed HIPAA BAA Agreement Toggle (Non-BAA Safe Mode by default)
                {is_physician.then(|| view! {
                    <div
                        data-physician-baa-card="true"
                        class="rounded-xl border border-cyan-400/35 bg-slate-900/90 p-3.5 space-y-2.5"
                    >
                        <div class="flex flex-wrap items-start justify-between gap-2">
                            <div>
                                <p class="text-xs font-semibold text-white">
                                    "HIPAA Business Associate Agreement (BAA) Mode"
                                </p>
                                <p class="mt-0.5 text-[11px] leading-relaxed text-slate-300">
                                    "Non-BAA Safe Mode is ON by default: without an executed BAA, real/imported panel records stay strictly local (offline Rust harness, local Ollama/LM Studio, Health Passport import, Care Tasks .ics, draft replies, and Shift Sign-Out exports)."
                                </p>
                            </div>
                        </div>

                        {show_baa_checkbox.then(|| view! {
                        <label class=move || {
                            let is_consumer = config.get().baa_eligibility()
                                == ProviderBaaEligibility::ConsumerNonBaa;
                            if is_consumer {
                                "flex cursor-not-allowed items-start gap-2.5 rounded-lg border border-rose-400/35 bg-rose-500/10 p-2.5 text-[11px] text-rose-100 opacity-90"
                            } else if config.get().physician_executed_baa {
                                "flex cursor-pointer items-start gap-2.5 rounded-lg border border-emerald-400/45 bg-emerald-500/10 p-2.5 text-[11px] text-emerald-100"
                            } else {
                                "flex cursor-pointer items-start gap-2.5 rounded-lg border border-white/15 bg-slate-950/75 p-2.5 text-[11px] text-slate-200"
                            }
                        }>
                            <input
                                type="checkbox"
                                data-physician-baa-toggle="true"
                                disabled=move || {
                                    config.get().baa_eligibility()
                                        == ProviderBaaEligibility::ConsumerNonBaa
                                }
                                prop:checked=move || {
                                    config.get().physician_executed_baa
                                        && config.get().baa_eligibility()
                                            != ProviderBaaEligibility::ConsumerNonBaa
                                }
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    config.update(|cfg| {
                                        if cfg.baa_eligibility()
                                            == ProviderBaaEligibility::ConsumerNonBaa
                                        {
                                            cfg.physician_executed_baa = false;
                                        } else {
                                            cfg.physician_executed_baa = checked;
                                        }
                                        save_byok_config(cfg);
                                    });
                                }
                                class="mt-0.5 h-3.5 w-3.5 rounded border-cyan-400/50 bg-slate-950 text-emerald-400"
                            />
                            <span class="space-y-1">
                                <strong class="block font-semibold text-white">
                                    "I have an executed HIPAA BAA with the selected cloud AI provider — unlock full panel-wide agentic chat harness"
                                </strong>
                                <span class="block text-[11px] leading-relaxed">
                                    {move || match config.get().baa_eligibility() {
                                        ProviderBaaEligibility::ConsumerNonBaa => {
                                            "Blocked for consumer non-BAA backends (Ungate consumer Claude/ChatGPT/Gemini, Gemini AI Studio, OpenRouter). Select Anthropic Enterprise API, OpenAI API (under BAA), GCP Vertex AI, or 100% local Ollama / LM Studio."
                                        }
                                        ProviderBaaEligibility::LocalOfflineSafe => {
                                            "Current backend runs 100% locally on your machine — no cloud BAA is required. Check this box when switching to an enterprise BAA cloud endpoint (Anthropic API / OpenAI API / Vertex AI) for full panel-wide cloud tool calling."
                                        }
                                        ProviderBaaEligibility::EnterpriseBaaEligible => {
                                            if config.get().physician_executed_baa {
                                                "Executed BAA Mode active: full panel-wide agentic chat harness unlocked (panel_overview, panel_patient_lookup, draft_reply_prepare, task_schedule). 42 CFR Part 2 fail-closed gating and draft-only clinician approval still apply."
                                            } else {
                                                "Leave unchecked to stay in Non-BAA Safe Mode (cloud sends blocked on real/imported panel records; synthetic demo evaluation still works)."
                                            }
                                        }
                                    }}
                                </span>
                            </span>
                        </label>
                        })}
                        {(!show_baa_checkbox).then(|| view! {
                            <p class="rounded-lg border border-white/10 bg-slate-950/75 px-2.5 py-2 text-[11px] leading-relaxed text-slate-200">
                                {move || match config.get().baa_eligibility() {
                                    ProviderBaaEligibility::ConsumerNonBaa => {
                                        "Blocked for consumer non-BAA backends (Ungate consumer Claude/ChatGPT/Gemini, Gemini AI Studio, OpenRouter). Select Anthropic Enterprise API, OpenAI API (under BAA), GCP Vertex AI, or 100% local Ollama / LM Studio."
                                    }
                                    ProviderBaaEligibility::LocalOfflineSafe => {
                                        if config.get().physician_executed_baa {
                                            "Executed BAA attested via the toggle directly below. Current backend runs 100% locally (zero cloud PHI); switch to Anthropic Enterprise API, OpenAI API (under BAA), or GCP Vertex AI above to run panel-wide cloud tool calls."
                                        } else {
                                            "Current backend runs 100% locally — no cloud BAA is required. Use the Executed BAA Agreement toggle below when switching to an enterprise BAA cloud endpoint."
                                        }
                                    }
                                    ProviderBaaEligibility::EnterpriseBaaEligible => {
                                        if config.get().physician_executed_baa {
                                            "Executed BAA Mode active via the toggle below: full panel-wide cloud agentic harness unlocked. 42 CFR Part 2 fail-closed gating and draft-only clinician approval remain enforced."
                                        } else {
                                            "Non-BAA Safe Mode active: use the Executed BAA Agreement toggle below if your practice has an executed BAA with this provider."
                                        }
                                    }
                                }}
                            </p>
                        })}

                        {move || (config.get().physician_executed_baa
                            && config.get().baa_eligibility() != ProviderBaaEligibility::ConsumerNonBaa)
                            .then(|| view! {
                                <label class="block space-y-1">
                                    <span class="block text-[11px] font-medium text-emerald-200">
                                        "Optional local-only BAA reference label (stored only in this browser, zero PHI)"
                                    </span>
                                    <input
                                        type="text"
                                        data-physician-baa-label="true"
                                        placeholder="e.g., Anthropic Enterprise BAA — Clinic Legal 2026"
                                        prop:value=move || config.get().physician_baa_provider_label
                                        on:input=move |ev| {
                                            let val = event_target_value(&ev);
                                            config.update(|cfg| {
                                                cfg.physician_baa_provider_label = val;
                                                save_byok_config(cfg);
                                            });
                                        }
                                        class="w-full rounded-lg border border-emerald-400/35 bg-slate-950 px-2.5 py-1.5 text-[11px] text-white placeholder:text-slate-400 focus:border-emerald-400 focus:outline-none"
                                    />
                                </label>
                            })}

                        {move || baa_gate.get().block_reason().map(|reason| view! {
                            <p
                                role="alert"
                                data-physician-baa-blocked="true"
                                class="rounded-lg border border-rose-400/45 bg-rose-500/15 px-3 py-2 text-[11px] leading-relaxed text-rose-100"
                            >
                                {reason.to_string()}
                            </p>
                        })}
                    </div>
                })}

                // Hard 42 CFR Part 2 AI Shield toggle
                <div class="rounded-xl border border-amber-400/30 bg-amber-500/5 p-3 space-y-1.5">
                    <label class="flex cursor-pointer items-start gap-2.5 text-[11px] text-slate-200">
                        <input
                            type="checkbox"
                            prop:checked=move || config.get().allow_part2_in_ai
                            on:change=move |ev| {
                                let checked = event_target_checked(&ev);
                                config.update(|cfg| {
                                    cfg.allow_part2_in_ai = checked;
                                    save_byok_config(cfg);
                                });
                            }
                            class="mt-0.5 h-3.5 w-3.5 rounded border-amber-400/50 bg-slate-950 text-amber-400"
                        />
                        <span>
                            <strong class="font-semibold text-amber-200">
                                "Hard 42 CFR Part 2 AI Shield (Default: Protected): "
                            </strong>
                            "42 CFR Part 2 SUD records & § 2.31(b) counseling notes are stripped before ANY tool result reaches an AI model. Check only to explicitly allow general Part 2 SUD records (§ 2.31(b) counseling notes always stay withheld)."
                        </span>
                    </label>
                </div>

                // Prominent Disable AI Training & Privacy Guide section
                <div
                    data-ai-training-privacy-guide="true"
                    class="rounded-xl border border-cyan-400/25 bg-slate-900/80 p-3.5 space-y-3"
                >
                    <div class="flex flex-wrap items-start justify-between gap-2">
                        <div class="space-y-1">
                            <p class="text-xs font-semibold text-white">
                                "Disable AI Training & Privacy Guide"
                            </p>
                            {move || {
                                let guide = active_guide.get();
                                view! {
                                    <p class="text-[11px] leading-relaxed text-slate-300">
                                        {guide.headline}
                                    </p>
                                }
                            }}
                        </div>
                        {move || {
                            let guide = active_guide.get();
                            let cls = guide.tier.badge_classes();
                            view! {
                                <span class=format!("rounded-full border px-2.5 py-0.5 text-[10px] font-semibold {cls}")>
                                    {guide.badge_label}
                                </span>
                            }
                        }}
                    </div>

                    // Active provider tailored steps + direct settings link
                    {move || {
                        let guide = active_guide.get();
                        view! {
                            <div class="space-y-2 rounded-lg border border-white/10 bg-slate-950/75 p-2.5">
                                <ul class="list-disc space-y-1 pl-4 text-[11px] leading-relaxed text-slate-200">
                                    {guide
                                        .steps
                                        .iter()
                                        .map(|step| view! { <li>{*step}</li> })
                                        .collect_view()}
                                </ul>
                                {guide.settings_url.map(|url| {
                                    let link_label = guide
                                        .settings_link_label
                                        .unwrap_or("Open Provider Privacy Settings");
                                    view! {
                                        <a
                                            href=url
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            on:click=move |ev| {
                                                if open_site_or_external(url) {
                                                    ev.prevent_default();
                                                }
                                            }
                                            class="inline-flex items-center gap-1 text-[11px] font-semibold text-cyan-300 underline decoration-cyan-400/40 underline-offset-2 hover:text-cyan-200"
                                        >
                                            {format!("{link_label} ↗")}
                                        </a>
                                    }
                                })}
                                <p class="text-[11px] text-amber-200/90">{guide.hipaa_baa_note}</p>
                            </div>
                        }
                    }}

                    // Honest HIPAA / BAA Notice (extra prominent for Physician audience)
                    <div
                        data-hipaa-baa-notice="true"
                        class=if is_physician {
                            "rounded-lg border border-amber-400/45 bg-amber-500/15 p-3 text-[11px] leading-relaxed text-amber-100"
                        } else {
                            "rounded-lg border border-white/10 bg-slate-950/65 p-2.5 text-[11px] leading-relaxed text-slate-300"
                        }
                    >
                        <p class="font-semibold text-white">
                            {if is_physician {
                                "Physician HIPAA & Business Associate Agreement (BAA) Notice"
                            } else {
                                "Privacy, Zero-Server Storage & HIPAA / BAA Notice"
                            }}
                        </p>
                        <p class="mt-1">{PHYSICIAN_HIPAA_BAA_NOTICE}</p>
                    </div>

                    // User opt-out confirmation checkbox
                    <label class="flex cursor-pointer items-center gap-2 text-[11px] text-slate-200">
                        <input
                            type="checkbox"
                            prop:checked=move || config.get().training_opt_out_confirmed
                            on:change=move |ev| {
                                let checked = event_target_checked(&ev);
                                config.update(|cfg| {
                                    cfg.training_opt_out_confirmed = checked;
                                    save_byok_config(cfg);
                                });
                            }
                            class="h-3.5 w-3.5 rounded border-white/25 bg-slate-950 text-emerald-400"
                        />
                        <span>"I confirmed my provider's AI training opt-out / privacy setting"</span>
                    </label>

                    // Complete all-provider training opt-out guide directory
                    <div class="border-t border-white/10 pt-2.5">
                        <button
                            type="button"
                            on:click=move |_| show_all_guides.update(|v| *v = !*v)
                            class="text-[11px] font-semibold text-cyan-300 hover:text-cyan-200"
                        >
                            {move || if show_all_guides.get() {
                                "Hide all provider opt-out links (Claude, ChatGPT, Gemini, OpenRouter, Ollama) ▴"
                            } else {
                                "Show all provider AI training opt-out links (Claude, ChatGPT, Gemini, OpenRouter, Ollama) ▾"
                            }}
                        </button>
                        <div class=move || {
                            if show_all_guides.get() {
                                "mt-2.5 grid gap-2.5 sm:grid-cols-2"
                            } else {
                                "hidden"
                            }
                        }>
                            {all_provider_training_guides()
                                .iter()
                                .map(|card| {
                                    let badge_cls = card.tier.badge_classes();
                                    view! {
                                        <div
                                            data-training-guide-card=card.id
                                            class="rounded-lg border border-white/10 bg-slate-950/80 p-2.5 space-y-1.5"
                                        >
                                            <div class="flex flex-wrap items-center justify-between gap-1.5">
                                                <p class="text-[11px] font-semibold text-white">
                                                    {card.provider_name}
                                                </p>
                                                <span class=format!("rounded-full border px-2 py-0.5 text-[9px] font-semibold {badge_cls}")>
                                                    {card.badge_label}
                                                </span>
                                            </div>
                                            <p class="text-[11px] text-slate-300">{card.summary}</p>
                                            <ul class="list-disc space-y-0.5 pl-4 text-[10px] text-slate-300">
                                                {card
                                                    .steps
                                                    .iter()
                                                    .map(|s| view! { <li>{*s}</li> })
                                                    .collect_view()}
                                            </ul>
                                            {card.settings_url.map(|url| {
                                                let lbl = card
                                                    .settings_link_label
                                                    .unwrap_or("Open Privacy Settings");
                                                view! {
                                                    <a
                                                        href=url
                                                        target="_blank"
                                                        rel="noopener noreferrer"
                                                        on:click=move |ev| {
                                                            if open_site_or_external(url) {
                                                                ev.prevent_default();
                                                            }
                                                        }
                                                        class="inline-flex items-center gap-1 text-[10px] font-semibold text-cyan-300 underline decoration-cyan-400/40 underline-offset-2 hover:text-cyan-200"
                                                    >
                                                        {format!("{lbl} ↗")}
                                                    </a>
                                                }
                                            })}
                                            <p class="text-[10px] text-slate-400">{card.baa_note}</p>
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    </div>
                </div>
            </div>
        </section>
    }
}

// =============================================================================
// 4b. Browser Notifications & Scheduled Care Task Alarms
// =============================================================================

/// Browser `localStorage` key for persisting local Care Task alarm preferences.
pub const STORAGE_KEY_BROWSER_ALARMS: &str = "dabney.ui.browser_alarms.v1";

/// Browser Web Notifications API permission state (works identically on SSR & WASM).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationPermissionState {
    #[default]
    Default,
    Granted,
    Denied,
    Unsupported,
}

impl NotificationPermissionState {
    /// Parses a `Notification.permission` string returned by the browser.
    #[must_use]
    pub fn from_permission_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "granted" => Self::Granted,
            "denied" => Self::Denied,
            "default" => Self::Default,
            _ => Self::Unsupported,
        }
    }

    /// Compact human-readable permission label for status pills.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Permission Not Requested",
            Self::Granted => "OS Notifications Allowed",
            Self::Denied => "OS Notifications Blocked",
            Self::Unsupported => "In-Page Alerts Only",
        }
    }

    /// Tailwind badge utility classes matching the permission state.
    #[must_use]
    pub const fn badge_classes(self) -> &'static str {
        match self {
            Self::Granted => "border-emerald-400/45 bg-emerald-500/15 text-emerald-200",
            Self::Default => "border-cyan-400/40 bg-cyan-500/10 text-cyan-200",
            Self::Denied => "border-amber-400/45 bg-amber-500/15 text-amber-200",
            Self::Unsupported => "border-slate-500/40 bg-slate-800/80 text-slate-300",
        }
    }
}

/// User preferences for local browser-side Care Task alarms and gentle chime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserAlarmPrefs {
    #[serde(default)]
    pub alarms_enabled: bool,
    #[serde(default = "default_chime_enabled")]
    pub chime_enabled: bool,
}

const fn default_chime_enabled() -> bool {
    true
}

impl Default for BrowserAlarmPrefs {
    fn default() -> Self {
        Self {
            alarms_enabled: false,
            chime_enabled: true,
        }
    }
}

/// Loads saved browser alarm preferences from `localStorage`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
#[must_use]
pub fn load_browser_alarm_prefs() -> BrowserAlarmPrefs {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return BrowserAlarmPrefs::default();
    };
    let Ok(Some(raw)) = storage.get_item(STORAGE_KEY_BROWSER_ALARMS) else {
        return BrowserAlarmPrefs::default();
    };
    serde_json::from_str::<BrowserAlarmPrefs>(&raw).unwrap_or_default()
}

/// Server-side fallback when `localStorage` does not exist.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[must_use]
pub fn load_browser_alarm_prefs() -> BrowserAlarmPrefs {
    BrowserAlarmPrefs::default()
}

/// Persists browser alarm preferences to `localStorage`.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn save_browser_alarm_prefs(prefs: &BrowserAlarmPrefs) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    if let Ok(json) = serde_json::to_string(prefs) {
        let _ = storage.set_item(STORAGE_KEY_BROWSER_ALARMS, &json);
    }
}

/// Server-side no-op fallback.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
pub fn save_browser_alarm_prefs(_prefs: &BrowserAlarmPrefs) {}

/// Parsed local wall-clock timestamp extracted from a Care Task's `due_at` string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedAlarmTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// Parses a Care Task `due_at` timestamp into local wall-clock fields.
///
/// Accepts `YYYY-MM-DD HH:MM`, `YYYY-MM-DDTHH:MM` (with optional `:SS` suffix),
/// or date-only `YYYY-MM-DD` (including trailing human labels such as
/// `"2026-12-01 (Next week)"`, which default to `09:00` local time).
/// Validates month (`1..=12`), day (`1..=31`), hour (`0..=23`), and minute
/// (`0..=59`), returning `None` cleanly for unparseable or out-of-range inputs.
#[must_use]
pub fn parse_alarm_time(due_at: &str) -> Option<ParsedAlarmTime> {
    let trimmed = due_at.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes[0..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }

    let year: i32 = trimmed[0..4].parse().ok()?;
    let month: u32 = trimmed[5..7].parse().ok()?;
    let day: u32 = trimmed[8..10].parse().ok()?;
    if year < 1 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let rest = &trimmed[10..];
    if rest.is_empty() {
        return Some(ParsedAlarmTime {
            year,
            month,
            day,
            hour: 9,
            minute: 0,
        });
    }

    let first = rest.as_bytes()[0];
    if first == b'T' || first == b't' {
        let (hour, minute) = parse_hh_mm_prefix(&rest[1..])?;
        return Some(ParsedAlarmTime {
            year,
            month,
            day,
            hour,
            minute,
        });
    }

    if first.is_ascii_whitespace() {
        let after_ws = rest.trim_start();
        if after_ws.is_empty() {
            return Some(ParsedAlarmTime {
                year,
                month,
                day,
                hour: 9,
                minute: 0,
            });
        }
        if after_ws.as_bytes()[0].is_ascii_digit() {
            let (hour, minute) = parse_hh_mm_prefix(after_ws)?;
            return Some(ParsedAlarmTime {
                year,
                month,
                day,
                hour,
                minute,
            });
        }
        return Some(ParsedAlarmTime {
            year,
            month,
            day,
            hour: 9,
            minute: 0,
        });
    }

    None
}

fn parse_hh_mm_prefix(raw: &str) -> Option<(u32, u32)> {
    let bytes = raw.as_bytes();
    if bytes.len() < 5 || bytes[2] != b':' {
        return None;
    }
    if !bytes[0..2].iter().all(u8::is_ascii_digit) || !bytes[3..5].iter().all(u8::is_ascii_digit) {
        return None;
    }
    if bytes.len() > 5 && bytes[5].is_ascii_digit() {
        return None;
    }
    let hour: u32 = raw[0..2].parse().ok()?;
    let minute: u32 = raw[3..5].parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

/// Returns `true` when `due_ms` is at or before `now_ms` and within the last
/// 5 minutes (`5 * 60 * 1000` ms). Prevents spamming historical demo dates on
/// page load while reliably catching scheduled alarms on the 15-second tick.
#[must_use]
pub fn alarm_is_newly_due(due_ms: f64, now_ms: f64) -> bool {
    if !due_ms.is_finite() || !now_ms.is_finite() {
        return false;
    }
    due_ms <= now_ms && (now_ms - due_ms) <= 5.0 * 60.0 * 1000.0
}

/// Returns `true` when `due_ms` is strictly earlier than `now_ms`.
#[must_use]
pub fn alarm_is_overdue(due_ms: f64, now_ms: f64) -> bool {
    due_ms.is_finite() && now_ms.is_finite() && due_ms < now_ms
}

/// Active in-page alarm alert rendered in the Care Tasks ringing banner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueAlarmAlert {
    pub task_id: String,
    pub title: String,
    pub patient_name: String,
    pub due_at: String,
    pub category_label: String,
    pub is_test: bool,
}

/// Reads `window.Notification.permission` via `js_sys::Reflect`, returning
/// [`NotificationPermissionState::Unsupported`] when the API is absent.
#[cfg(any(feature = "csr", feature = "hydrate"))]
#[must_use]
pub fn browser_notification_permission() -> NotificationPermissionState {
    use js_sys::Reflect;
    use wasm_bindgen::JsValue;

    let Some(window) = web_sys::window() else {
        return NotificationPermissionState::Unsupported;
    };
    let Ok(notif) = Reflect::get(window.as_ref(), &JsValue::from_str("Notification")) else {
        return NotificationPermissionState::Unsupported;
    };
    if notif.is_undefined() || notif.is_null() {
        return NotificationPermissionState::Unsupported;
    }
    let Ok(perm) = Reflect::get(&notif, &JsValue::from_str("permission")) else {
        return NotificationPermissionState::Unsupported;
    };
    perm.as_string()
        .map(|s| NotificationPermissionState::from_permission_str(&s))
        .unwrap_or(NotificationPermissionState::Unsupported)
}

/// Server-side fallback when `window.Notification` does not exist.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[must_use]
pub fn browser_notification_permission() -> NotificationPermissionState {
    NotificationPermissionState::Unsupported
}

/// Requests browser Web Notification permission via `Notification.requestPermission()`,
/// awaiting the returned Promise with `JsFuture` inside `spawn_local` and invoking
/// `on_done` with the resulting [`NotificationPermissionState`].
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn request_browser_notification_permission(
    on_done: impl FnOnce(NotificationPermissionState) + 'static,
) {
    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{spawn_local, JsFuture};

    let Some(window) = web_sys::window() else {
        on_done(NotificationPermissionState::Unsupported);
        return;
    };
    let Ok(notif) = Reflect::get(window.as_ref(), &JsValue::from_str("Notification")) else {
        on_done(NotificationPermissionState::Unsupported);
        return;
    };
    if notif.is_undefined() || notif.is_null() {
        on_done(NotificationPermissionState::Unsupported);
        return;
    }
    let Ok(req_val) = Reflect::get(&notif, &JsValue::from_str("requestPermission")) else {
        on_done(NotificationPermissionState::Unsupported);
        return;
    };
    let Some(req_fn) = req_val.dyn_ref::<Function>() else {
        on_done(NotificationPermissionState::Unsupported);
        return;
    };

    let Ok(result) = req_fn.call0(&notif) else {
        on_done(browser_notification_permission());
        return;
    };

    if let Some(direct) = result.as_string() {
        on_done(NotificationPermissionState::from_permission_str(&direct));
        return;
    }

    if let Ok(promise) = result.dyn_into::<Promise>() {
        spawn_local(async move {
            let state = match JsFuture::from(promise).await {
                Ok(val) => val
                    .as_string()
                    .map(|s| NotificationPermissionState::from_permission_str(&s))
                    .unwrap_or_else(browser_notification_permission),
                Err(_) => browser_notification_permission(),
            };
            on_done(state);
        });
    } else {
        on_done(browser_notification_permission());
    }
}

/// Server-side fallback when `window.Notification` does not exist.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
pub fn request_browser_notification_permission(
    on_done: impl FnOnce(NotificationPermissionState) + 'static,
) {
    on_done(NotificationPermissionState::Unsupported);
}

/// Displays a native browser Web Notification (`new Notification(title, { body, tag, icon })`)
/// when permission is [`NotificationPermissionState::Granted`]. Returns `true` if constructed.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn send_browser_notification(title: &str, body: &str, tag: &str) -> bool {
    use js_sys::{Array, Function, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    if browser_notification_permission() != NotificationPermissionState::Granted {
        return false;
    }
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(notif_val) = Reflect::get(window.as_ref(), &JsValue::from_str("Notification")) else {
        return false;
    };
    let Ok(notif_ctor) = notif_val.dyn_into::<Function>() else {
        return false;
    };

    let options = Object::new();
    let _ = Reflect::set(
        &options,
        &JsValue::from_str("body"),
        &JsValue::from_str(body),
    );
    let _ = Reflect::set(&options, &JsValue::from_str("tag"), &JsValue::from_str(tag));
    let _ = Reflect::set(
        &options,
        &JsValue::from_str("icon"),
        &JsValue::from_str("/favicon.png"),
    );

    let args = Array::new();
    args.push(&JsValue::from_str(title));
    args.push(&options);

    Reflect::construct(&notif_ctor, &args).is_ok()
}

/// Server-side no-op fallback.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
pub fn send_browser_notification(_title: &str, _body: &str, _tag: &str) -> bool {
    false
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn swallow_js_promise(val: wasm_bindgen::JsValue) {
    use wasm_bindgen::JsCast;

    if let Ok(promise) = val.dyn_into::<js_sys::Promise>() {
        wasm_bindgen_futures::spawn_local(async move {
            let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
        });
    }
}

/// Plays a soft two-tone sine chime (`523.25 Hz -> 659.25 Hz`, `0.18s` each,
/// exponential gain ramp `0.08 -> 0.0001`) using `window.AudioContext || window.webkitAudioContext`.
/// Never panics or throws if Web Audio is unavailable or autoplay is blocked.
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub fn play_gentle_alarm_chime() -> bool {
    use js_sys::{Array, Function, Reflect};
    use wasm_bindgen::{closure::Closure, JsCast, JsValue};

    let Some(window) = web_sys::window() else {
        return false;
    };
    let ctor_val = Reflect::get(window.as_ref(), &JsValue::from_str("AudioContext"))
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())
        .or_else(|| {
            Reflect::get(window.as_ref(), &JsValue::from_str("webkitAudioContext"))
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
        });
    let Some(ctor) = ctor_val.and_then(|v| v.dyn_into::<Function>().ok()) else {
        return false;
    };
    let Ok(ctx) = Reflect::construct(&ctor, &Array::new()) else {
        return false;
    };

    if Reflect::get(&ctx, &JsValue::from_str("state"))
        .ok()
        .and_then(|v| v.as_string())
        .as_deref()
        == Some("suspended")
    {
        if let Ok(resume_val) = Reflect::get(&ctx, &JsValue::from_str("resume")) {
            if let Some(resume_fn) = resume_val.dyn_ref::<Function>() {
                if let Ok(promise_val) = resume_fn.call0(&ctx) {
                    swallow_js_promise(promise_val);
                }
            }
        }
    }

    let now = Reflect::get(&ctx, &JsValue::from_str("currentTime"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let Ok(destination) = Reflect::get(&ctx, &JsValue::from_str("destination")) else {
        return false;
    };

    let schedule_tone = |freq_hz: f64, start_sec: f64, duration_sec: f64| -> bool {
        let Ok(create_osc_val) = Reflect::get(&ctx, &JsValue::from_str("createOscillator")) else {
            return false;
        };
        let Some(create_osc) = create_osc_val.dyn_ref::<Function>() else {
            return false;
        };
        let Ok(osc) = create_osc.call0(&ctx) else {
            return false;
        };

        let Ok(create_gain_val) = Reflect::get(&ctx, &JsValue::from_str("createGain")) else {
            return false;
        };
        let Some(create_gain) = create_gain_val.dyn_ref::<Function>() else {
            return false;
        };
        let Ok(gain_node) = create_gain.call0(&ctx) else {
            return false;
        };

        let _ = Reflect::set(&osc, &JsValue::from_str("type"), &JsValue::from_str("sine"));

        let Ok(freq_param) = Reflect::get(&osc, &JsValue::from_str("frequency")) else {
            return false;
        };
        let Ok(set_freq_val) = Reflect::get(&freq_param, &JsValue::from_str("setValueAtTime"))
        else {
            return false;
        };
        let Some(set_freq) = set_freq_val.dyn_ref::<Function>() else {
            return false;
        };
        if set_freq
            .call2(
                &freq_param,
                &JsValue::from_f64(freq_hz),
                &JsValue::from_f64(start_sec),
            )
            .is_err()
        {
            return false;
        }

        let Ok(gain_param) = Reflect::get(&gain_node, &JsValue::from_str("gain")) else {
            return false;
        };
        let Ok(set_gain_val) = Reflect::get(&gain_param, &JsValue::from_str("setValueAtTime"))
        else {
            return false;
        };
        let Some(set_gain) = set_gain_val.dyn_ref::<Function>() else {
            return false;
        };
        if set_gain
            .call2(
                &gain_param,
                &JsValue::from_f64(0.08),
                &JsValue::from_f64(start_sec),
            )
            .is_err()
        {
            return false;
        }

        let Ok(ramp_val) = Reflect::get(
            &gain_param,
            &JsValue::from_str("exponentialRampToValueAtTime"),
        ) else {
            return false;
        };
        let Some(ramp_fn) = ramp_val.dyn_ref::<Function>() else {
            return false;
        };
        let _ = ramp_fn.call2(
            &gain_param,
            &JsValue::from_f64(0.0001),
            &JsValue::from_f64(start_sec + duration_sec),
        );

        let Ok(osc_connect_val) = Reflect::get(&osc, &JsValue::from_str("connect")) else {
            return false;
        };
        let Some(osc_connect) = osc_connect_val.dyn_ref::<Function>() else {
            return false;
        };
        if osc_connect.call1(&osc, &gain_node).is_err() {
            return false;
        }

        let Ok(gain_connect_val) = Reflect::get(&gain_node, &JsValue::from_str("connect")) else {
            return false;
        };
        let Some(gain_connect) = gain_connect_val.dyn_ref::<Function>() else {
            return false;
        };
        if gain_connect.call1(&gain_node, &destination).is_err() {
            return false;
        }

        let Ok(start_val) = Reflect::get(&osc, &JsValue::from_str("start")) else {
            return false;
        };
        let Some(start_fn) = start_val.dyn_ref::<Function>() else {
            return false;
        };
        if start_fn.call1(&osc, &JsValue::from_f64(start_sec)).is_err() {
            return false;
        }

        let Ok(stop_val) = Reflect::get(&osc, &JsValue::from_str("stop")) else {
            return false;
        };
        let Some(stop_fn) = stop_val.dyn_ref::<Function>() else {
            return false;
        };
        stop_fn
            .call1(&osc, &JsValue::from_f64(start_sec + duration_sec + 0.02))
            .is_ok()
    };

    let first_ok = schedule_tone(523.25, now, 0.18);
    let second_ok = schedule_tone(659.25, now + 0.18, 0.18);

    let close_cb = Closure::once_into_js(move || {
        if let Ok(close_val) = Reflect::get(&ctx, &JsValue::from_str("close")) {
            if let Some(close_fn) = close_val.dyn_ref::<Function>() {
                if let Ok(promise_val) = close_fn.call0(&ctx) {
                    swallow_js_promise(promise_val);
                }
            }
        }
    });
    if let Some(close_fn) = close_cb.dyn_ref::<Function>() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(close_fn, 700);
    }

    first_ok && second_ok
}

/// Server-side no-op fallback.
#[cfg(not(any(feature = "csr", feature = "hydrate")))]
pub fn play_gentle_alarm_chime() -> bool {
    false
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn parsed_alarm_to_local_epoch_ms(t: ParsedAlarmTime) -> f64 {
    js_sys::Date::new_with_year_month_day_hr_min_sec(
        t.year.max(0) as u32,
        t.month.saturating_sub(1) as i32,
        t.day as i32,
        t.hour as i32,
        t.minute as i32,
        0,
    )
    .get_time()
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn format_js_date_local_ymd_hm(dt: &js_sys::Date) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        dt.get_full_year(),
        dt.get_month() + 1,
        dt.get_date(),
        dt.get_hours(),
        dt.get_minutes(),
    )
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn format_future_local_due_at(offset_minutes: i64) -> String {
    let target_ms = js_sys::Date::now() + (offset_minutes as f64) * 60_000.0;
    let dt = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(target_ms));
    format_js_date_local_ymd_hm(&dt)
}

#[cfg(not(any(feature = "csr", feature = "hydrate")))]
fn format_future_local_due_at(offset_minutes: i64) -> String {
    let _ = offset_minutes;
    "2026-12-01 09:00".to_string()
}

#[cfg(any(feature = "csr", feature = "hydrate"))]
fn format_tomorrow_morning_due_at() -> String {
    let now = js_sys::Date::new_0();
    let tomorrow = js_sys::Date::new_with_year_month_day_hr_min_sec(
        now.get_full_year(),
        now.get_month() as i32,
        (now.get_date() as i32) + 1,
        9,
        0,
        0,
    );
    format_js_date_local_ymd_hm(&tomorrow)
}

#[cfg(not(any(feature = "csr", feature = "hydrate")))]
fn format_tomorrow_morning_due_at() -> String {
    "2026-12-02 09:00".to_string()
}

fn priority_badge_class(priority: CareTaskPriority) -> &'static str {
    match priority {
        CareTaskPriority::High => "border-rose-400/45 bg-rose-500/15 text-rose-200",
        CareTaskPriority::Normal => "border-cyan-400/35 bg-cyan-500/10 text-cyan-200",
        CareTaskPriority::Low => "border-slate-500/40 bg-slate-800/80 text-slate-300",
    }
}

/// Interactive Care Tasks & Follow-Up Schedule panel with local browser alarm
/// notifications, gentle Web Audio chime, snooze/done banner, quick-schedule
/// chips, completion checkboxes, panel/patient filtering, and 1-click RFC 5545
/// `.ics` calendar export.
#[component]
pub fn CareTasksPanel(
    tasks: RwSignal<Vec<CareTask>>,
    active_patient_id: Signal<String>,
    active_patient_name: Signal<String>,
    audience: AgentAudience,
    #[prop(optional)] show_all_panel_tasks: bool,
) -> impl IntoView {
    let show_all = RwSignal::new(show_all_panel_tasks);
    let new_title = RwSignal::new(String::new());
    let new_due = RwSignal::new("2026-12-01".to_string());
    let new_category = RwSignal::new(CareTaskCategory::CareAction);
    let new_priority = RwSignal::new(CareTaskPriority::Normal);
    let new_recurrence = RwSignal::new(CareTaskRecurrence::Once);
    let next_seq = RwSignal::new(1_u32);

    // Hydration-safe browser + native mobile alarm signals (SSR & initial hydration share
    // identical defaults; real localStorage prefs, Notification.permission, and native
    // mobile alert status hydrate in Effect::new).
    let alarm_prefs = RwSignal::new(BrowserAlarmPrefs::default());
    let notif_perm = RwSignal::new(NotificationPermissionState::Default);
    let native_alert_status = RwSignal::new(Option::<AppAlertStatusUi>::None);
    let active_alarms = RwSignal::new(Vec::<DueAlarmAlert>::new());
    let fired_ids = RwSignal::new(HashSet::<String>::new());
    let alarm_status_note = RwSignal::new(Option::<String>::None);
    let test_alarm_seq = RwSignal::new(1_u32);

    #[cfg(not(any(feature = "csr", feature = "hydrate")))]
    let _ = native_alert_status;

    #[cfg(any(feature = "csr", feature = "hydrate"))]
    {
        use std::cell::RefCell;
        use wasm_bindgen::closure::Closure;
        use wasm_bindgen::JsCast;

        const ALARM_TICK_MS: i32 = 15_000;

        let interval_id_slot = StoredValue::new_local(RefCell::new(Option::<i32>::None));
        let interval_closure_slot =
            StoredValue::new_local(RefCell::new(Option::<Closure<dyn FnMut()>>::None));

        on_cleanup(move || {
            let handle = interval_id_slot.with_value(|slot| slot.borrow_mut().take());
            if let Some(id) = handle {
                if let Some(window) = web_sys::window() {
                    window.clear_interval_with_handle(id);
                }
            }
            interval_closure_slot.with_value(|slot| {
                slot.borrow_mut().take();
            });
        });

        Effect::new(move |_| {
            alarm_prefs.set(load_browser_alarm_prefs());
            notif_perm.set(browser_notification_permission());
            probe_app_alerts(move |status| {
                let mapped_perm = if status.permission_granted {
                    NotificationPermissionState::Granted
                } else if status.permission_status == "denied"
                    || status.permission_status == "disabled_in_settings"
                {
                    NotificationPermissionState::Denied
                } else {
                    NotificationPermissionState::Default
                };
                notif_perm.set(mapped_perm);
                native_alert_status.set(Some(status));
            });

            let already_started = interval_id_slot.with_value(|slot| slot.borrow().is_some());
            if already_started {
                return;
            }
            let Some(window) = web_sys::window() else {
                return;
            };

            let callback = Closure::<dyn FnMut()>::new(move || {
                let prefs = alarm_prefs.get_untracked();
                if !prefs.alarms_enabled {
                    return;
                }
                let now_ms = js_sys::Date::now();
                let all_mode = show_all_panel_tasks && show_all.get_untracked();
                let pid = active_patient_id.get_untracked();
                let current_tasks = tasks.get_untracked();

                let mut newly_fired: Vec<DueAlarmAlert> = Vec::new();
                for task in current_tasks {
                    if !all_mode && task.patient_id != pid {
                        continue;
                    }
                    if !matches!(
                        task.status,
                        CareTaskStatus::Pending | CareTaskStatus::Snoozed
                    ) {
                        continue;
                    }
                    let Some(parsed) = parse_alarm_time(&task.due_at) else {
                        continue;
                    };
                    let due_ms = parsed_alarm_to_local_epoch_ms(parsed);
                    if !alarm_is_newly_due(due_ms, now_ms) {
                        continue;
                    }
                    let already_fired = fired_ids.with_untracked(|set| set.contains(&task.id));
                    if already_fired {
                        continue;
                    }

                    fired_ids.update(|set| {
                        set.insert(task.id.clone());
                    });

                    if native_alert_status
                        .get_untracked()
                        .is_some_and(|s| s.enabled && s.permission_granted)
                    {
                        // Privacy-safe default notification text on mobile lock screens:
                        // never include patient names or sensitive clinical details.
                        let payload = AppAlertNotificationUi {
                            title: "Curie Care Reminder".to_string(),
                            body: "You have a scheduled care reminder ready inside Curie."
                                .to_string(),
                            severity: "reminder".to_string(),
                            tag: format!("curie-care-task-{}", task.id),
                        };
                        send_app_alert_notification(&payload, |_| {});
                    } else {
                        let body = format!(
                            "{} ({} · Due {})",
                            task.title, task.patient_name, task.due_at
                        );
                        let _ = send_browser_notification("Curie Care Reminder", &body, &task.id);
                    }

                    newly_fired.push(DueAlarmAlert {
                        task_id: task.id,
                        title: task.title,
                        patient_name: task.patient_name,
                        due_at: task.due_at,
                        category_label: task.category.short_label().to_string(),
                        is_test: false,
                    });
                }

                if !newly_fired.is_empty() {
                    active_alarms.update(|list| {
                        for alert in newly_fired {
                            if !list
                                .iter()
                                .any(|existing| existing.task_id == alert.task_id)
                            {
                                list.push(alert);
                            }
                        }
                    });
                    if prefs.chime_enabled {
                        let _ = play_gentle_alarm_chime();
                    }
                }
            });

            if let Ok(id) = window.set_interval_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                ALARM_TICK_MS,
            ) {
                interval_id_slot.with_value(|slot| {
                    *slot.borrow_mut() = Some(id);
                });
                interval_closure_slot.with_value(|slot| {
                    *slot.borrow_mut() = Some(callback);
                });
            }
        });
    }

    let filtered_tasks = Memo::new(move |_| {
        let pid = active_patient_id.get();
        let all_mode = show_all_panel_tasks && show_all.get();
        tasks
            .get()
            .into_iter()
            .filter(|t| all_mode || t.patient_id == pid)
            .collect::<Vec<_>>()
    });

    let calendar_name = match audience {
        AgentAudience::Physician => "Curie Physician Panel Tasks",
        AgentAudience::Patient => "Curie Personal Care Tasks",
    };

    let ics_href = move || {
        let visible = filtered_tasks.get();
        let ics = render_care_tasks_ics(&visible, calendar_name);
        data_download_uri("text/calendar", &ics)
    };

    let on_toggle_alarms = move |_| {
        let currently_armed = alarm_prefs.get_untracked().alarms_enabled;
        if currently_armed {
            alarm_prefs.update(|prefs| {
                prefs.alarms_enabled = false;
                save_browser_alarm_prefs(prefs);
            });
            alarm_status_note.set(Some(
                "Browser alarms paused. Click \"Enable Browser Alarms\" to resume.".to_string(),
            ));
        } else {
            alarm_prefs.update(|prefs| {
                prefs.alarms_enabled = true;
                save_browser_alarm_prefs(prefs);
            });
            alarm_status_note.set(Some(
                "Care alarms armed — checking scheduled care tasks every 15 seconds.".to_string(),
            ));
            #[cfg(any(feature = "csr", feature = "hydrate"))]
            if native_alert_status
                .get_untracked()
                .is_some_and(|s| s.enabled)
            {
                request_app_alert_permission(move |res| match res {
                    Ok(outcome) if outcome.granted => {
                        notif_perm.set(NotificationPermissionState::Granted);
                        probe_app_alerts(move |updated| native_alert_status.set(Some(updated)));
                        alarm_status_note.set(Some(
                            "Native app notifications allowed — scheduled care reminders will trigger privacy-safe Android notifications and in-page banners.".to_string(),
                        ));
                    }
                    Ok(outcome) => {
                        let mapped = if outcome.status == "denied"
                            || outcome.status == "disabled_in_settings"
                        {
                            NotificationPermissionState::Denied
                        } else {
                            NotificationPermissionState::Default
                        };
                        notif_perm.set(mapped);
                        alarm_status_note.set(Some(format!(
                            "App notifications not granted ({}) — in-page alarm banners and chime remain armed.",
                            outcome.status
                        )));
                    }
                    Err(err) => {
                        alarm_status_note.set(Some(format!(
                            "Could not request app notifications ({err}) — in-page banners remain armed."
                        )));
                    }
                });
                return;
            }
            request_browser_notification_permission(move |next_perm| {
                notif_perm.set(next_perm);
                let msg = match next_perm {
                    NotificationPermissionState::Granted => {
                        "Browser notifications allowed — scheduled care tasks will trigger OS notifications and in-page banners."
                    }
                    NotificationPermissionState::Denied => {
                        "OS notifications are blocked in browser settings — in-page alarm banners and chime remain armed while this tab is open."
                    }
                    NotificationPermissionState::Default => {
                        "Browser alarm monitor armed for in-page alerts while this tab is open."
                    }
                    NotificationPermissionState::Unsupported => {
                        "Browser OS notifications are unavailable here — in-page alarm banners and chime remain armed."
                    }
                };
                alarm_status_note.set(Some(msg.to_string()));
            });
        }
    };

    let on_toggle_chime = move |_| {
        alarm_prefs.update(|prefs| {
            prefs.chime_enabled = !prefs.chime_enabled;
            save_browser_alarm_prefs(prefs);
        });
    };

    let on_test_alarm = move |_| {
        let seq = test_alarm_seq.get_untracked();
        test_alarm_seq.set(seq.saturating_add(1));
        let pname = active_patient_name.get_untracked();
        let due_now = format_future_local_due_at(0);
        let alert = DueAlarmAlert {
            task_id: format!("test-alarm-{seq}"),
            title: "Test Care Reminder — Alarms Active".to_string(),
            patient_name: pname.clone(),
            due_at: due_now.clone(),
            category_label: "Test Reminder".to_string(),
            is_test: true,
        };
        active_alarms.update(|list| {
            list.retain(|existing| !existing.is_test);
            list.insert(0, alert);
        });

        if alarm_prefs.get_untracked().chime_enabled {
            let _ = play_gentle_alarm_chime();
        }
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        if native_alert_status
            .get_untracked()
            .is_some_and(|s| s.enabled)
        {
            let payload = AppAlertNotificationUi {
                title: "Curie Care Reminder".to_string(),
                body: "Test care reminder — your privacy-safe reminders are active.".to_string(),
                severity: "reminder".to_string(),
                tag: "curie-care-test-alarm".to_string(),
            };
            send_app_alert_notification(&payload, move |res| match res {
                Ok(dispatch) if dispatch.delivered => {
                    alarm_status_note.set(Some(
                        "Test reminder fired via privacy-safe native Android notification and in-page alert banner.".to_string(),
                    ));
                }
                Ok(dispatch) => {
                    alarm_status_note.set(Some(format!(
                        "Test reminder displayed in-page ({}).",
                        dispatch.detail
                    )));
                }
                Err(err) => {
                    alarm_status_note.set(Some(format!(
                        "Test reminder displayed in-page (native alert error: {err})."
                    )));
                }
            });
            return;
        }
        let sent_os = send_browser_notification(
            "Curie Care Reminder",
            &format!("Test Care Reminder ({pname} · Due {due_now})"),
            "curie-care-test-alarm",
        );
        let note = if sent_os {
            "Test reminder fired via browser OS notification and in-page alert banner."
        } else {
            "Test reminder displayed in-page (click \"Enable Browser Alarms\" to also allow OS notifications)."
        };
        alarm_status_note.set(Some(note.to_string()));
    };

    let apply_quick_alarm_time = move |due_str: String, chip_label: &'static str| {
        new_due.set(due_str.clone());
        let mut newly_armed = false;
        alarm_prefs.update(|prefs| {
            if !prefs.alarms_enabled {
                prefs.alarms_enabled = true;
                save_browser_alarm_prefs(prefs);
                newly_armed = true;
            }
        });
        if newly_armed {
            alarm_status_note.set(Some(format!(
                "Due time set to {due_str} ({chip_label}) and browser alarms armed."
            )));
        }
    };

    let on_add_task = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let title = new_title.get_untracked().trim().to_string();
        if title.is_empty() {
            return;
        }
        let due_raw = new_due.get_untracked().trim().to_string();
        let due_at = if due_raw.is_empty() {
            "2026-12-01".to_string()
        } else {
            due_raw
        };
        let pid = active_patient_id.get_untracked();
        let pname = active_patient_name.get_untracked();
        let seq = next_seq.get_untracked();
        next_seq.set(seq.saturating_add(1));

        let task = CareTask {
            id: format!("task-manual-{pid}-{seq}"),
            patient_id: pid,
            patient_name: pname,
            title,
            due_at,
            category: new_category.get_untracked(),
            priority: new_priority.get_untracked(),
            status: CareTaskStatus::Pending,
            recurrence: new_recurrence.get_untracked(),
            notes: String::new(),
            created_by: audience.label().to_string(),
            linked_record_ids: Vec::new(),
        };
        tasks.update(|list| list.insert(0, task));
        new_title.set(String::new());
    };

    let heading = match audience {
        AgentAudience::Physician => "Care Tasks & Panel Follow-Ups",
        AgentAudience::Patient => "Care Tasks & Reminders",
    };

    view! {
        <section
            data-care-tasks-panel="true"
            data-care-tasks-audience=audience.label()
            class="rounded-2xl border border-white/10 bg-slate-950/75 p-4 text-xs text-slate-200 space-y-3"
        >
            // Header row with counts, optional panel filter, and .ics calendar export
            <div class="flex flex-wrap items-center justify-between gap-2 border-b border-white/10 pb-2.5">
                <div class="flex flex-wrap items-center gap-2">
                    <h3 class="text-sm font-semibold text-white">{heading}</h3>
                    {move || {
                        let list = filtered_tasks.get();
                        let completed = list
                            .iter()
                            .filter(|t| matches!(t.status, CareTaskStatus::Completed))
                            .count();
                        let open = list.len().saturating_sub(completed);
                        view! {
                            <span class="rounded-full border border-emerald-400/35 bg-emerald-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-200">
                                {format!("{open} open · {completed} done")}
                            </span>
                        }
                    }}
                </div>

                <div class="flex flex-wrap items-center gap-2">
                    {show_all_panel_tasks.then(|| view! {
                        <button
                            type="button"
                            on:click=move |_| show_all.update(|v| *v = !*v)
                            class="min-h-[30px] rounded-full border border-white/15 bg-slate-900 px-2.5 py-1 text-[11px] font-medium text-slate-200 transition hover:border-cyan-400/50 hover:text-white"
                        >
                            {move || if show_all.get() {
                                "Showing: Entire Panel"
                            } else {
                                "Showing: Selected Patient"
                            }}
                        </button>
                    })}
                    <a
                        href=ics_href
                        download="curie-care-tasks.ics"
                        data-ics-export="true"
                        class="inline-flex min-h-[30px] items-center gap-1 rounded-full border border-cyan-400/45 bg-cyan-500/15 px-3 py-1 text-[11px] font-semibold text-cyan-100 transition hover:bg-cyan-500/25"
                    >
                        "Export to Calendar (.ics)"
                    </a>
                </div>
            </div>

            // Browser Alarms Control Strip
            <div
                data-browser-alarms-bar="true"
                class="rounded-xl border border-white/10 bg-slate-900/70 p-3 space-y-2"
            >
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex flex-wrap items-center gap-1.5">
                        {move || {
                            let prefs = alarm_prefs.get();
                            let perm = notif_perm.get();
                            let (status_label, status_cls) = if perm == NotificationPermissionState::Denied {
                                (
                                    "Notifications Blocked — In-Page Alerts Only",
                                    "border-amber-400/45 bg-amber-500/15 text-amber-200",
                                )
                            } else if prefs.alarms_enabled {
                                (
                                    "Browser Alarms: Armed",
                                    "border-emerald-400/45 bg-emerald-500/15 text-emerald-200",
                                )
                            } else {
                                (
                                    "Browser Alarms: Off",
                                    "border-slate-500/40 bg-slate-800/80 text-slate-300",
                                )
                            };
                            let perm_cls = perm.badge_classes();
                            view! {
                                <span class=format!("inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold {status_cls}")>
                                    <span class=if prefs.alarms_enabled {
                                        "h-1.5 w-1.5 rounded-full bg-emerald-400"
                                    } else {
                                        "h-1.5 w-1.5 rounded-full bg-slate-400"
                                    }></span>
                                    {status_label}
                                </span>
                                <span class=format!("rounded-full border px-2 py-0.5 text-[10px] font-medium {perm_cls}")>
                                    {perm.label()}
                                </span>
                            }
                        }}
                    </div>

                    <div class="flex flex-wrap items-center gap-1.5">
                        <button
                            type="button"
                            on:click=on_toggle_alarms
                            class=move || {
                                if alarm_prefs.get().alarms_enabled {
                                    "min-h-[30px] rounded-full border border-amber-400/45 bg-amber-500/15 px-3 py-1 text-[11px] font-semibold text-amber-100 transition hover:bg-amber-500/25"
                                } else {
                                    "min-h-[30px] rounded-full border border-emerald-400/45 bg-emerald-500/15 px-3 py-1 text-[11px] font-semibold text-emerald-100 transition hover:bg-emerald-500/25"
                                }
                            }
                        >
                            {move || if alarm_prefs.get().alarms_enabled {
                                "Pause Alarms"
                            } else {
                                "Enable Browser Alarms"
                            }}
                        </button>
                        <button
                            type="button"
                            aria-pressed=move || alarm_prefs.get().chime_enabled.to_string()
                            on:click=on_toggle_chime
                            class=move || {
                                if alarm_prefs.get().chime_enabled {
                                    "min-h-[30px] rounded-full border border-cyan-400/40 bg-cyan-500/10 px-2.5 py-1 text-[11px] font-medium text-cyan-100 transition hover:bg-cyan-500/20"
                                } else {
                                    "min-h-[30px] rounded-full border border-white/15 bg-slate-950 px-2.5 py-1 text-[11px] font-medium text-slate-400 transition hover:text-slate-200"
                                }
                            }
                        >
                            {move || if alarm_prefs.get().chime_enabled {
                                "Chime: On"
                            } else {
                                "Chime: Off"
                            }}
                        </button>
                        <button
                            type="button"
                            data-test-alarm-btn="true"
                            on:click=on_test_alarm
                            class="min-h-[30px] rounded-full border border-white/15 bg-slate-950 px-2.5 py-1 text-[11px] font-semibold text-slate-200 transition hover:border-cyan-400/45 hover:text-white"
                        >
                            "Test Reminder"
                        </button>
                    </div>
                </div>

                {move || alarm_status_note.get().map(|note| view! {
                    <p role="status" aria-live="polite" class="text-[11px] text-cyan-200/90">
                        {note}
                    </p>
                })}

                <p class="text-[10px] leading-relaxed text-slate-400">
                    "Alarms run 100% locally in your browser while this tab is open (zero server push). Export .ics above for OS Calendar alarms when this tab is closed."
                </p>
            </div>

            // Interactive Ringing / Due Alarm Banner
            {move || {
                let ringing = active_alarms.get();
                (!ringing.is_empty()).then(|| view! {
                    <div
                        role="alert"
                        aria-live="assertive"
                        data-due-alarm-banner="true"
                        class="space-y-2 rounded-xl border border-amber-400/50 bg-amber-500/15 p-3 text-xs text-amber-50"
                    >
                        <p class="text-[11px] font-semibold uppercase tracking-wider text-amber-200">
                            {if ringing.len() == 1 {
                                "Care Reminder Due Now".to_string()
                            } else {
                                format!("{} Care Reminders Due Now", ringing.len())
                            }}
                        </p>
                        <ul class="space-y-2">
                            {ringing
                                .into_iter()
                                .map(|alert| {
                                    let done_id = alert.task_id.clone();
                                    let snooze15_id = alert.task_id.clone();
                                    let snooze15_title = alert.title.clone();
                                    let snooze60_id = alert.task_id.clone();
                                    let snooze60_title = alert.title.clone();
                                    let dismiss_id = alert.task_id.clone();
                                    let is_test = alert.is_test;
                                    view! {
                                        <li class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-300/30 bg-slate-950/75 px-3 py-2">
                                            <div class="space-y-0.5">
                                                <div class="flex flex-wrap items-center gap-1.5">
                                                    <p class="text-xs font-semibold text-white">{alert.title}</p>
                                                    {is_test.then(|| view! {
                                                        <span class="rounded-full border border-cyan-400/40 bg-cyan-500/15 px-2 py-0.5 text-[10px] font-semibold text-cyan-200">
                                                            "Test"
                                                        </span>
                                                    })}
                                                </div>
                                                <p class="text-[11px] text-amber-100/90">
                                                    {format!(
                                                        "{} · {} · Due {}",
                                                        alert.patient_name,
                                                        alert.category_label,
                                                        alert.due_at
                                                    )}
                                                </p>
                                            </div>
                                            <div class="flex flex-wrap items-center gap-1.5">
                                                {(!is_test).then(|| view! {
                                                    <button
                                                        type="button"
                                                        on:click=move |_| {
                                                            let id = done_id.clone();
                                                            tasks.update(|all| {
                                                                if let Some(item) = all.iter_mut().find(|t| t.id == id) {
                                                                    item.status = CareTaskStatus::Completed;
                                                                }
                                                            });
                                                            active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                        }
                                                        class="min-h-[28px] rounded-md border border-emerald-400/50 bg-emerald-500/20 px-2.5 py-1 text-[11px] font-semibold text-emerald-100 transition hover:bg-emerald-500/30"
                                                    >
                                                        "Mark Done"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        on:click=move |_| {
                                                            let id = snooze15_id.clone();
                                                            let title = snooze15_title.clone();
                                                            let next_due = format_future_local_due_at(15);
                                                            tasks.update(|all| {
                                                                if let Some(item) = all.iter_mut().find(|t| t.id == id) {
                                                                    item.due_at = next_due.clone();
                                                                    item.status = CareTaskStatus::Snoozed;
                                                                }
                                                            });
                                                            fired_ids.update(|set| {
                                                                set.remove(&id);
                                                            });
                                                            active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                            alarm_status_note.set(Some(format!(
                                                                "Snoozed \"{title}\" for 15m (next alarm: {next_due})."
                                                            )));
                                                        }
                                                        class="min-h-[28px] rounded-md border border-cyan-400/45 bg-cyan-500/15 px-2.5 py-1 text-[11px] font-semibold text-cyan-100 transition hover:bg-cyan-500/25"
                                                    >
                                                        "Snooze 15m"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        on:click=move |_| {
                                                            let id = snooze60_id.clone();
                                                            let title = snooze60_title.clone();
                                                            let next_due = format_future_local_due_at(60);
                                                            tasks.update(|all| {
                                                                if let Some(item) = all.iter_mut().find(|t| t.id == id) {
                                                                    item.due_at = next_due.clone();
                                                                    item.status = CareTaskStatus::Snoozed;
                                                                }
                                                            });
                                                            fired_ids.update(|set| {
                                                                set.remove(&id);
                                                            });
                                                            active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                            alarm_status_note.set(Some(format!(
                                                                "Snoozed \"{title}\" for 1h (next alarm: {next_due})."
                                                            )));
                                                        }
                                                        class="min-h-[28px] rounded-md border border-cyan-400/45 bg-cyan-500/15 px-2.5 py-1 text-[11px] font-semibold text-cyan-100 transition hover:bg-cyan-500/25"
                                                    >
                                                        "Snooze 1h"
                                                    </button>
                                                })}
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        let id = dismiss_id.clone();
                                                        active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                    }
                                                    class="min-h-[28px] rounded-md border border-white/15 bg-slate-900 px-2.5 py-1 text-[11px] font-medium text-slate-200 transition hover:border-white/30 hover:text-white"
                                                >
                                                    "Dismiss"
                                                </button>
                                            </div>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </div>
                })
            }}

            // Task list
            {move || {
                let list = filtered_tasks.get();
                if list.is_empty() {
                    view! {
                        <p class="rounded-xl border border-white/10 bg-slate-900/60 px-3 py-2.5 text-[11px] text-slate-400">
                            "No scheduled care tasks yet. Add one below or ask the AI assistant to schedule a follow-up."
                        </p>
                    }
                    .into_any()
                } else {
                    let showing_panel = show_all_panel_tasks && show_all.get();
                    view! {
                        <ul class="space-y-2">
                            {list
                                .into_iter()
                                .map(|task| {
                                    let is_done = matches!(task.status, CareTaskStatus::Completed);
                                    let is_snoozed = matches!(task.status, CareTaskStatus::Snoozed);
                                    let is_ai = task.created_by == "ai_assistant";
                                    let toggle_id = task.id.clone();
                                    let delete_id = task.id.clone();
                                    let prio_cls = priority_badge_class(task.priority);
                                    let row_cls = if is_done {
                                        "rounded-xl border border-white/5 bg-slate-900/40 p-2.5 opacity-75"
                                    } else {
                                        "rounded-xl border border-white/10 bg-slate-900/75 p-2.5"
                                    };
                                    let title_cls = if is_done {
                                        "text-xs font-medium text-slate-400 line-through"
                                    } else {
                                        "text-xs font-medium text-white"
                                    };
                                    view! {
                                        <li data-care-task-id=task.id.clone() class=row_cls>
                                            <div class="flex items-start justify-between gap-2">
                                                <label class="flex cursor-pointer items-start gap-2.5">
                                                    <input
                                                        type="checkbox"
                                                        prop:checked=is_done
                                                        on:change=move |_| {
                                                            let id = toggle_id.clone();
                                                            let mut now_completed = false;
                                                            tasks.update(|all| {
                                                                if let Some(item) = all.iter_mut().find(|t| t.id == id) {
                                                                    item.status = match item.status {
                                                                        CareTaskStatus::Completed => CareTaskStatus::Pending,
                                                                        CareTaskStatus::Pending | CareTaskStatus::Snoozed => {
                                                                            now_completed = true;
                                                                            CareTaskStatus::Completed
                                                                        }
                                                                    };
                                                                }
                                                            });
                                                            if now_completed {
                                                                active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                            } else {
                                                                fired_ids.update(|set| {
                                                                    set.remove(&id);
                                                                });
                                                            }
                                                        }
                                                        class="mt-0.5 h-4 w-4 rounded border-white/25 bg-slate-950 text-emerald-400"
                                                    />
                                                    <div class="space-y-1">
                                                        <p class=title_cls>{task.title}</p>
                                                        <div class="flex flex-wrap items-center gap-1.5 text-[10px]">
                                                            <span class=format!("rounded-full border px-2 py-0.5 font-semibold {prio_cls}")>
                                                                {task.priority.label()}
                                                            </span>
                                                            <span class="rounded-full border border-white/15 bg-slate-950 px-2 py-0.5 text-slate-300">
                                                                {task.category.short_label()}
                                                            </span>
                                                            <span class="font-mono text-slate-400">
                                                                {format!("Due: {}", task.due_at)}
                                                            </span>
                                                            {is_snoozed.then(|| view! {
                                                                <span class="rounded-full border border-amber-400/35 bg-amber-500/10 px-2 py-0.5 font-medium text-amber-200">
                                                                    "Snoozed"
                                                                </span>
                                                            })}
                                                            {(!matches!(task.recurrence, CareTaskRecurrence::Once)).then(|| view! {
                                                                <span class="rounded-full border border-violet-400/35 bg-violet-500/10 px-2 py-0.5 text-violet-200">
                                                                    {task.recurrence.label()}
                                                                </span>
                                                            })}
                                                            {showing_panel.then(|| view! {
                                                                <span class="rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-slate-300">
                                                                    {task.patient_name.clone()}
                                                                </span>
                                                            })}
                                                            {is_ai.then(|| view! {
                                                                <span class="rounded-full border border-cyan-400/40 bg-cyan-500/15 px-2 py-0.5 font-semibold text-cyan-200">
                                                                    "AI-created"
                                                                </span>
                                                            })}
                                                        </div>
                                                        {(!task.notes.trim().is_empty()).then(|| view! {
                                                            <p class="text-[11px] text-slate-400">{task.notes}</p>
                                                        })}
                                                    </div>
                                                </label>
                                                <button
                                                    type="button"
                                                    aria-label="Remove task"
                                                    on:click=move |_| {
                                                        let id = delete_id.clone();
                                                        tasks.update(|all| all.retain(|t| t.id != id));
                                                        active_alarms.update(|list| list.retain(|a| a.task_id != id));
                                                        fired_ids.update(|set| {
                                                            set.remove(&id);
                                                        });
                                                    }
                                                    class="rounded-md border border-white/10 px-2 py-1 text-[10px] text-slate-400 transition hover:border-rose-400/40 hover:bg-rose-500/10 hover:text-rose-200"
                                                >
                                                    "Remove"
                                                </button>
                                            </div>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                    .into_any()
                }
            }}

            // Compact Quick-Add Task form + Quick Alarm Time Chips
            <div class="space-y-2 border-t border-white/10 pt-3">
                <form
                    on:submit=on_add_task
                    class="space-y-2"
                >
                    <input
                        type="text"
                        placeholder="Add a care task or follow-up reminder…"
                        prop:value=move || new_title.get()
                        on:input=move |ev| new_title.set(event_target_value(&ev))
                        class="w-full rounded-lg border border-white/15 bg-slate-900 px-2.5 py-1.5 text-[11px] text-white placeholder:text-slate-400 focus:border-cyan-400 focus:outline-none"
                    />
                    <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                        <input
                            type="text"
                            placeholder="YYYY-MM-DD HH:MM"
                            aria-label="Due date and time"
                            prop:value=move || new_due.get()
                            on:input=move |ev| new_due.set(event_target_value(&ev))
                            class="min-w-0 w-full rounded-lg border border-white/15 bg-slate-900 px-2.5 py-1.5 font-mono text-[11px] text-white focus:border-cyan-400 focus:outline-none"
                        />
                        <select
                            aria-label="Task category"
                            on:change=move |ev| {
                                new_category.set(CareTaskCategory::parse_loose(&event_target_value(&ev)));
                            }
                            class="min-w-0 w-full rounded-lg border border-white/15 bg-slate-900 px-2 py-1.5 text-[11px] text-slate-200 focus:border-cyan-400 focus:outline-none"
                        >
                            {CareTaskCategory::all()
                                .iter()
                                .map(|cat| {
                                    let selected = *cat == CareTaskCategory::CareAction;
                                    view! {
                                        <option value=cat.as_str() selected=selected>
                                            {cat.short_label()}
                                        </option>
                                    }
                                })
                                .collect_view()}
                        </select>
                    </div>
                    <div class="grid grid-cols-3 gap-2">
                        <select
                            aria-label="Task priority"
                            on:change=move |ev| {
                                new_priority.set(CareTaskPriority::parse_loose(&event_target_value(&ev)));
                            }
                            class="min-w-0 w-full rounded-lg border border-white/15 bg-slate-900 px-2 py-1.5 text-[11px] text-slate-200 focus:border-cyan-400 focus:outline-none"
                        >
                            <option value="normal" selected=true>"Normal"</option>
                            <option value="high">"High"</option>
                            <option value="low">"Low"</option>
                        </select>
                        <select
                            aria-label="Task recurrence"
                            on:change=move |ev| {
                                new_recurrence.set(CareTaskRecurrence::parse_loose(&event_target_value(&ev)));
                            }
                            class="min-w-0 w-full rounded-lg border border-white/15 bg-slate-900 px-2 py-1.5 text-[11px] text-slate-200 focus:border-cyan-400 focus:outline-none"
                        >
                            <option value="once" selected=true>"Once"</option>
                            <option value="daily">"Daily"</option>
                            <option value="weekly">"Weekly"</option>
                            <option value="monthly">"Monthly"</option>
                        </select>
                        <button
                            type="submit"
                            class="min-h-[32px] w-full rounded-lg bg-cyan-500 px-3 py-1.5 text-[11px] font-semibold text-slate-950 transition hover:bg-cyan-400"
                        >
                            "Add"
                        </button>
                    </div>
                </form>

                <div
                    data-quick-alarm-chips="true"
                    class="flex flex-wrap items-center gap-1.5 text-[10px]"
                >
                    <span class="font-semibold uppercase tracking-wider text-slate-400">
                        "Quick alarm:"
                    </span>
                    <button
                        type="button"
                        on:click=move |_| {
                            apply_quick_alarm_time(format_future_local_due_at(1), "+1 min (demo)");
                        }
                        class="rounded-full border border-emerald-400/35 bg-emerald-500/10 px-2.5 py-0.5 font-medium text-emerald-200 transition hover:border-emerald-400/60 hover:bg-emerald-500/20"
                    >
                        "+1 min (demo)"
                    </button>
                    <button
                        type="button"
                        on:click=move |_| {
                            apply_quick_alarm_time(format_future_local_due_at(15), "+15 min");
                        }
                        class="rounded-full border border-white/15 bg-slate-900 px-2.5 py-0.5 font-medium text-slate-200 transition hover:border-cyan-400/50 hover:text-white"
                    >
                        "+15 min"
                    </button>
                    <button
                        type="button"
                        on:click=move |_| {
                            apply_quick_alarm_time(format_future_local_due_at(60), "+1 hour");
                        }
                        class="rounded-full border border-white/15 bg-slate-900 px-2.5 py-0.5 font-medium text-slate-200 transition hover:border-cyan-400/50 hover:text-white"
                    >
                        "+1 hour"
                    </button>
                    <button
                        type="button"
                        on:click=move |_| {
                            apply_quick_alarm_time(
                                format_tomorrow_morning_due_at(),
                                "Tomorrow 09:00",
                            );
                        }
                        class="rounded-full border border-white/15 bg-slate-900 px-2.5 py-0.5 font-medium text-slate-200 transition hover:border-cyan-400/50 hover:text-white"
                    >
                        "Tomorrow 09:00"
                    </button>
                </div>
            </div>
        </section>
    }
}

// =============================================================================
// 5. Unit & SSR Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_offline_and_fail_closed() {
        let cfg = LlmProviderConfig::default();
        assert_eq!(cfg.provider, LlmProviderKind::DeterministicLocal);
        assert!(!cfg.is_external_provider());
        assert!(cfg.is_local_loopback());
        assert!(!cfg.allow_part2_in_ai);
        assert!(!cfg.remember_secret_locally);
        assert!(!cfg.training_opt_out_confirmed);

        let mut with_secret = cfg;
        with_secret.apply_preset("anthropic");
        with_secret.api_key_or_token = "sk-ant-test-secret".into();
        let stripped = with_secret.sanitized_for_storage();
        assert!(stripped.api_key_or_token.is_empty());

        with_secret.remember_secret_locally = true;
        let retained = with_secret.sanitized_for_storage();
        assert_eq!(retained.api_key_or_token, "sk-ant-test-secret");
    }

    #[test]
    fn provider_privacy_guide_covers_every_provider_and_loopback_distinction() {
        let local = LlmProviderConfig::default();
        assert_eq!(
            provider_privacy_guide(&local).tier,
            TrainingPrivacyTier::OfflineZeroCloud
        );

        let mut ungate = LlmProviderConfig::default();
        ungate.apply_preset("ungate");
        assert!(ungate.is_local_loopback());
        assert_eq!(
            provider_privacy_guide(&ungate).tier,
            TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired
        );

        let mut anthropic = LlmProviderConfig::default();
        anthropic.apply_preset("anthropic");
        assert!(!anthropic.is_local_loopback());
        assert_eq!(
            provider_privacy_guide(&anthropic).tier,
            TrainingPrivacyTier::CommercialApiNoTrainByDefault
        );

        let mut gemini = LlmProviderConfig::default();
        gemini.apply_preset("gemini");
        assert_eq!(
            provider_privacy_guide(&gemini).tier,
            TrainingPrivacyTier::FreeTierMayTrain
        );

        let mut openai = LlmProviderConfig::default();
        openai.apply_preset("openai");
        assert!(!openai.is_local_loopback());
        assert_eq!(
            provider_privacy_guide(&openai).tier,
            TrainingPrivacyTier::CommercialApiNoTrainByDefault
        );

        let mut openrouter = LlmProviderConfig::default();
        openrouter.apply_preset("openrouter");
        assert_eq!(
            provider_privacy_guide(&openrouter).tier,
            TrainingPrivacyTier::ConsumerSubscriptionOptOutRequired
        );

        let mut ollama = LlmProviderConfig::default();
        ollama.apply_preset("ollama");
        assert!(ollama.is_local_loopback());
        assert_eq!(
            provider_privacy_guide(&ollama).tier,
            TrainingPrivacyTier::OfflineZeroCloud
        );

        let mut lmstudio = LlmProviderConfig::default();
        lmstudio.apply_preset("lmstudio");
        assert!(lmstudio.is_local_loopback());
        assert_eq!(
            provider_privacy_guide(&lmstudio).tier,
            TrainingPrivacyTier::OfflineZeroCloud
        );
    }

    #[test]
    fn all_provider_training_guides_include_exact_opt_out_urls() {
        let guides = all_provider_training_guides();
        assert_eq!(guides.len(), 5);
        let urls: Vec<&str> = guides.iter().filter_map(|g| g.settings_url).collect();
        assert!(urls.contains(&"https://claude.ai/settings/data-privacy-controls"));
        assert!(urls.contains(&"https://chatgpt.com/#settings/DataControls"));
        assert!(urls.contains(&"https://myactivity.google.com/product/gemini"));
        assert!(urls.contains(&"https://openrouter.ai/settings/privacy"));
        assert!(guides
            .iter()
            .any(|g| g.tier == TrainingPrivacyTier::OfflineZeroCloud));
    }

    #[test]
    fn url_normalization_and_loopback_detection_handle_all_providers() {
        assert_eq!(
            normalize_openai_chat_completions_url("http://127.0.0.1:47821"),
            "http://127.0.0.1:47821/v1/chat/completions"
        );
        assert_eq!(
            normalize_openai_chat_completions_url("http://127.0.0.1:47821/"),
            "http://127.0.0.1:47821/v1/chat/completions"
        );
        assert_eq!(
            normalize_openai_chat_completions_url(
                "https://generativelanguage.googleapis.com/v1beta/openai"
            ),
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        );
        assert_eq!(
            normalize_openai_chat_completions_url("http://127.0.0.1:11434/v1"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        assert_eq!(
            normalize_openai_chat_completions_url("https://openrouter.ai/api/v1"),
            "https://openrouter.ai/api/v1/chat/completions"
        );
        assert_eq!(
            normalize_openai_chat_completions_url("https://api.openai.com/v1/chat/completions"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            normalize_anthropic_messages_url("https://api.anthropic.com"),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            normalize_models_url("http://127.0.0.1:47821"),
            "http://127.0.0.1:47821/v1/models"
        );

        assert!(url_is_loopback("http://127.0.0.1:11434/v1"));
        assert!(url_is_loopback("http://localhost:1234/v1"));
        assert!(url_is_loopback("http://[::1]:47821"));
        assert!(!url_is_loopback("https://localhost.evil.com/v1"));
        assert!(!url_is_loopback("https://api.openai.com/v1"));
    }

    #[test]
    fn parse_alarm_time_handles_datetimes_dates_labels_and_rejects_invalid_inputs() {
        assert_eq!(
            parse_alarm_time("2026-12-03 08:30"),
            Some(ParsedAlarmTime {
                year: 2026,
                month: 12,
                day: 3,
                hour: 8,
                minute: 30,
            })
        );
        assert_eq!(
            parse_alarm_time("2026-12-03T14:45"),
            Some(ParsedAlarmTime {
                year: 2026,
                month: 12,
                day: 3,
                hour: 14,
                minute: 45,
            })
        );
        assert_eq!(
            parse_alarm_time("2026-12-03T23:59:00"),
            Some(ParsedAlarmTime {
                year: 2026,
                month: 12,
                day: 3,
                hour: 23,
                minute: 59,
            })
        );
        assert_eq!(
            parse_alarm_time("2026-12-01"),
            Some(ParsedAlarmTime {
                year: 2026,
                month: 12,
                day: 1,
                hour: 9,
                minute: 0,
            })
        );
        assert_eq!(
            parse_alarm_time("2026-12-01 (Next week)"),
            Some(ParsedAlarmTime {
                year: 2026,
                month: 12,
                day: 1,
                hour: 9,
                minute: 0,
            })
        );

        // Out-of-range month, day, hour, minute, or unparseable strings rejected cleanly.
        assert_eq!(parse_alarm_time("2026-00-10"), None);
        assert_eq!(parse_alarm_time("2026-13-10"), None);
        assert_eq!(parse_alarm_time("2026-12-00"), None);
        assert_eq!(parse_alarm_time("2026-12-32"), None);
        assert_eq!(parse_alarm_time("2026-12-01 24:00"), None);
        assert_eq!(parse_alarm_time("2026-12-01 12:60"), None);
        assert_eq!(parse_alarm_time("2026-12-01T25:15"), None);
        assert_eq!(parse_alarm_time("2026-12-01T08:99"), None);
        assert_eq!(parse_alarm_time("2026-12-019"), None);
        assert_eq!(parse_alarm_time("Tomorrow morning"), None);
        assert_eq!(parse_alarm_time(""), None);
    }

    #[test]
    fn alarm_due_window_and_default_prefs_behave_safely() {
        let now_ms = 1_800_000_000_000.0;
        let one_min = 60.0 * 1000.0;

        // Due right now and within the 5-minute window -> true.
        assert!(alarm_is_newly_due(now_ms, now_ms));
        assert!(alarm_is_newly_due(now_ms - 2.0 * one_min, now_ms));
        assert!(alarm_is_newly_due(now_ms - 5.0 * one_min, now_ms));

        // Future timestamps and stale (> 5 min old) historical dates -> false.
        assert!(!alarm_is_newly_due(now_ms + one_min, now_ms));
        assert!(!alarm_is_newly_due(now_ms - 10.0 * one_min, now_ms));
        assert!(!alarm_is_newly_due(f64::NAN, now_ms));

        assert!(alarm_is_overdue(now_ms - 1.0, now_ms));
        assert!(!alarm_is_overdue(now_ms, now_ms));
        assert!(!alarm_is_overdue(now_ms + 1.0, now_ms));
        assert!(!alarm_is_overdue(f64::NAN, now_ms));

        let defaults = BrowserAlarmPrefs::default();
        assert!(!defaults.alarms_enabled);
        assert!(defaults.chime_enabled);
        assert_eq!(STORAGE_KEY_BROWSER_ALARMS, "dabney.ui.browser_alarms.v1");

        let from_empty: BrowserAlarmPrefs = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, defaults);

        assert_eq!(
            NotificationPermissionState::from_permission_str("granted"),
            NotificationPermissionState::Granted
        );
        assert_eq!(
            NotificationPermissionState::from_permission_str("denied"),
            NotificationPermissionState::Denied
        );
        assert_eq!(
            NotificationPermissionState::from_permission_str("default"),
            NotificationPermissionState::Default
        );
        assert_eq!(
            NotificationPermissionState::from_permission_str("unknown"),
            NotificationPermissionState::Unsupported
        );
        for state in [
            NotificationPermissionState::Default,
            NotificationPermissionState::Granted,
            NotificationPermissionState::Denied,
            NotificationPermissionState::Unsupported,
        ] {
            assert!(!state.label().is_empty());
            assert!(!state.badge_classes().is_empty());
        }
    }

    #[test]
    fn physician_non_baa_safe_mode_and_executed_baa_toggle_enforce_fail_closed_rules() {
        // 1. Built-in offline & local Ollama/LM Studio are ALWAYS allowed without a BAA
        let local = LlmProviderConfig::default();
        assert_eq!(
            local.baa_eligibility(),
            ProviderBaaEligibility::LocalOfflineSafe
        );
        assert_eq!(
            evaluate_physician_baa_gate(&local, AgentAudience::Physician, false),
            PhysicianBaaGateDecision::AllowedLocalOffline
        );

        let mut ollama = LlmProviderConfig::default();
        ollama.apply_preset("ollama");
        assert_eq!(
            ollama.baa_eligibility(),
            ProviderBaaEligibility::LocalOfflineSafe
        );
        assert_eq!(
            evaluate_physician_baa_gate(&ollama, AgentAudience::Physician, false),
            PhysicianBaaGateDecision::AllowedLocalOffline
        );

        // 2. Enterprise cloud API (Anthropic / OpenAI) is BLOCKED on real/imported panel
        //    data when physician_executed_baa == false (default Non-BAA Safe Mode)
        let mut anthropic = LlmProviderConfig::default();
        anthropic.apply_preset("anthropic");
        assert!(!anthropic.physician_executed_baa);
        assert_eq!(
            anthropic.baa_eligibility(),
            ProviderBaaEligibility::EnterpriseBaaEligible
        );
        let blocked = evaluate_physician_baa_gate(&anthropic, AgentAudience::Physician, false);
        assert!(!blocked.is_allowed());
        assert!(matches!(
            blocked,
            PhysicianBaaGateDecision::BlockedNoBaa { .. }
        ));
        assert!(blocked
            .block_reason()
            .unwrap()
            .contains("Non-BAA Safe Mode blocked"));

        // Synthetic zero-PHI demo evaluation is still allowed with explicit badge
        assert_eq!(
            evaluate_physician_baa_gate(&anthropic, AgentAudience::Physician, true),
            PhysicianBaaGateDecision::AllowedSyntheticDemo
        );

        // 3. Toggling Executed BAA ON unlocks enterprise BAA-eligible provider on real PHI
        anthropic.physician_executed_baa = true;
        assert_eq!(
            evaluate_physician_baa_gate(&anthropic, AgentAudience::Physician, false),
            PhysicianBaaGateDecision::AllowedExecutedBaa
        );

        // 4. Switching to a consumer non-BAA preset automatically re-locks Executed BAA,
        //    AND even if manually forced true, ConsumerNonBaa stays strictly blocked on real PHI!
        anthropic.apply_preset("ungate");
        assert!(!anthropic.physician_executed_baa);
        assert_eq!(
            anthropic.baa_eligibility(),
            ProviderBaaEligibility::ConsumerNonBaa
        );
        anthropic.physician_executed_baa = true; // simulate tampered/forced flag
        let consumer_blocked =
            evaluate_physician_baa_gate(&anthropic, AgentAudience::Physician, false);
        assert!(!consumer_blocked.is_allowed());
        assert!(matches!(
            consumer_blocked,
            PhysicianBaaGateDecision::BlockedConsumerNonBaa { .. }
        ));

        for consumer_preset in ["gemini", "openrouter"] {
            let mut cfg = LlmProviderConfig {
                physician_executed_baa: true,
                ..Default::default()
            };
            cfg.apply_preset(consumer_preset);
            assert!(
                !cfg.physician_executed_baa,
                "{consumer_preset} must auto-reset physician_executed_baa"
            );
            cfg.physician_executed_baa = true;
            assert!(
                !evaluate_physician_baa_gate(&cfg, AgentAudience::Physician, false).is_allowed(),
                "{consumer_preset} must remain blocked on real PHI even if toggle forced true"
            );
        }

        // 5. Patient audience is unaffected (patients are not HIPAA covered entities)
        let mut pt_cfg = LlmProviderConfig::default();
        pt_cfg.apply_preset("ungate");
        assert_eq!(
            evaluate_physician_baa_gate(&pt_cfg, AgentAudience::Patient, false),
            PhysicianBaaGateDecision::AllowedPatientAudience
        );
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn ssr_connect_bar_and_care_tasks_panel_render_privacy_baa_and_ics_without_legacy_brands() {
        use leptos::prelude::RenderHtml;

        let owner = Owner::new();
        owner.with(|| {
            let patient_cfg = RwSignal::new(LlmProviderConfig::default());
            let patient_html = view! {
                <AiProviderConnectBar
                    config=patient_cfg
                    audience=AgentAudience::Patient
                    compact_default=true
                />
            }
            .to_html();

            let physician_cfg = RwSignal::new(LlmProviderConfig::default());
            let physician_html = view! {
                <AiProviderConnectBar
                    config=physician_cfg
                    audience=AgentAudience::Physician
                />
            }
            .to_html();

            assert!(physician_html.contains(r#"data-physician-baa-status="true""#));
            assert!(physician_html.contains(r#"data-physician-baa-card="true""#));
            assert!(physician_html.contains(r#"data-physician-baa-toggle="true""#));
            assert!(!patient_html.contains(r#"data-physician-baa-toggle="true""#));

            for html in [&patient_html, &physician_html] {
                assert!(html.contains("Disable AI Training"));
                assert!(html.contains("https://claude.ai/settings/data-privacy-controls"));
                assert!(html.contains("https://chatgpt.com/#settings/DataControls"));
                assert!(html.contains("https://myactivity.google.com/product/gemini"));
                assert!(html.contains("https://openrouter.ai/settings/privacy"));
                assert!(html.contains("HIPAA Business Associate Agreement (BAA)"));
                assert!(html.contains("42 CFR Part 2"));
                assert!(html.contains("dabney.moe never receives your health records"));
                for legacy in ["Chords", "Duet", "Coda"] {
                    assert!(
                        !html.contains(legacy),
                        "unexpected legacy branding '{legacy}' in AiProviderConnectBar HTML"
                    );
                }
            }

            let sample_tasks = RwSignal::new(vec![CareTask {
                id: "task-1".into(),
                patient_id: "pt-nadia-kulkarni".into(),
                patient_name: "Nadia Kulkarni".into(),
                title: "Confirm fasting HbA1c lab appointment".into(),
                due_at: "2026-12-03 08:30".into(),
                category: CareTaskCategory::LabCheck,
                priority: CareTaskPriority::High,
                status: CareTaskStatus::Pending,
                recurrence: CareTaskRecurrence::Monthly,
                notes: "Bring updated Health Passport.".into(),
                created_by: "ai_assistant".into(),
                linked_record_ids: vec!["nk-lab-02".into()],
            }]);
            let pid = Signal::derive(|| "pt-nadia-kulkarni".to_string());
            let pname = Signal::derive(|| "Nadia Kulkarni".to_string());
            let tasks_html = view! {
                <CareTasksPanel
                    tasks=sample_tasks
                    active_patient_id=pid
                    active_patient_name=pname
                    audience=AgentAudience::Physician
                    show_all_panel_tasks=true
                />
            }
            .to_html();

            assert!(tasks_html.contains("Confirm fasting HbA1c lab appointment"));
            assert!(tasks_html.contains("AI-created"));
            assert!(tasks_html.contains("Export to Calendar (.ics)"));
            assert!(tasks_html.contains(r#"download="curie-care-tasks.ics""#));
            assert!(tasks_html.contains("data:text/calendar;charset=utf-8,BEGIN%3AVCALENDAR"));
            assert!(tasks_html.contains(r#"data-browser-alarms-bar="true""#));
            assert!(tasks_html.contains("Enable Browser Alarms"));
            assert!(tasks_html.contains("Test Reminder"));
            assert!(tasks_html.contains(r#"data-test-alarm-btn="true""#));
            assert!(tasks_html.contains("Chime: On"));
            assert!(tasks_html.contains(r#"placeholder="YYYY-MM-DD HH:MM""#));
            assert!(tasks_html.contains("+1 min (demo)"));
            assert!(tasks_html.contains("+15 min"));
            assert!(tasks_html.contains("+1 hour"));
            assert!(tasks_html.contains("Tomorrow 09:00"));
            for legacy in ["Chords", "Duet", "Coda"] {
                assert!(
                    !tasks_html.contains(legacy),
                    "unexpected legacy branding '{legacy}' in CareTasksPanel HTML"
                );
            }
        });
    }
}
