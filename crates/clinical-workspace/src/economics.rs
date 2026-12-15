//! Cited GCP + Gemini (Vertex AI) and Concentrate AI unit-economics model for
//! Curie by Dabney.moe.
//!
//! Kept in `clinical-workspace` as executable, unit-tested Rust code so that
//! architectural cost assumptions, published vendor pricing charts, and
//! break-even calculations stay auditable, reproducible, and directly shared
//! with the interactive `/demo` (`/investors`) page.
//!
//! All calculations are deterministic planning models based on published list
//! prices and explicit usage assumptions, not live billing telemetry or
//! production revenue claims.

use serde::{Deserialize, Serialize};

/// Snapshot date for the cited list prices below.
pub const PRICING_SNAPSHOT_DATE: &str = "2026-11-29";

/// A published external pricing chart, compliance page, or estimation source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostCitation {
    pub id: &'static str,
    pub vendor: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    pub summary: &'static str,
}

/// Authoritative reference list of vendor pricing charts and compliance terms
/// underpinning every constant in this module.
pub const COST_CITATIONS: &[CostCitation] = &[
    CostCitation {
        id: "gcp-hipaa-baa",
        vendor: "Google Cloud",
        title: "HIPAA Compliance & Business Associate Agreement (Covered Products)",
        url: "https://cloud.google.com/security/compliance/hipaa-compliance",
        summary: "Google Cloud signs a HIPAA BAA at $0/mo covering Vertex AI (GA Gemini models), Cloud Run, Cloud Storage, Cloud SQL, Cloud KMS, and Secret Manager on standard pay-as-you-go pricing. Note: strict abuse-monitoring ZDR exemption on Vertex AI requires invoiced billing under a Google Cloud Master Agreement (CMA) and disabling search grounding / non-ZDR stateful features.",
    },
    CostCitation {
        id: "vertex-ai-pricing",
        vendor: "Google Cloud Vertex AI",
        title: "Vertex AI Generative AI Pricing (Gemini Models)",
        url: "https://cloud.google.com/vertex-ai/generative-ai/pricing",
        summary: "Published pay-as-you-go list rates per 1M tokens (global endpoint): Gemini 3.1 Flash-Lite ($0.25 in / $1.50 out), Gemini 3 Flash ($0.50 in / $3.00 out), Gemini 2.5 Flash legacy ref ($0.30 in / $2.50 out), Gemini 3.1 Pro <=200k ($2.00 in / $12.00 out incl. reasoning). Regional endpoints carry ~10% adjustment.",
    },
    CostCitation {
        id: "vertex-context-cache",
        vendor: "Google Cloud Vertex AI",
        title: "Vertex AI Context Caching Overview & Discounts",
        url: "https://cloud.google.com/vertex-ai/generative-ai/docs/context-cache/context-cache-overview",
        summary: "Gemini 2.5 and Gemini 3.x models provide a 90% discount on cached input reads (10% of standard input token price), dramatically lowering multi-turn clinical chart chat cost.",
    },
    CostCitation {
        id: "gcp-cloud-run",
        vendor: "Google Cloud Run",
        title: "Cloud Run Pricing (Request-Based Tier 1 us-central1)",
        url: "https://cloud.google.com/run/pricing",
        summary: "$0.000024/vCPU-sec, $0.0000025/GiB-sec, $0.40 per 1M requests; monthly free tier includes 180k vCPU-sec, 360k GiB-sec, and 2M requests.",
    },
    CostCitation {
        id: "gcp-cloud-storage",
        vendor: "Google Cloud Storage",
        title: "Cloud Storage Standard Regional Pricing (us-central1)",
        url: "https://cloud.google.com/storage/pricing",
        summary: "$0.020/GB-month for Standard regional object storage (5 GB/mo free tier in select US regions); client-side encrypted Health Passport & Panel Passport snapshots cost fractions of a penny per user/month.",
    },
    CostCitation {
        id: "gcp-cloud-sql",
        vendor: "Google Cloud SQL",
        title: "Cloud SQL for PostgreSQL Pricing (Enterprise Edition)",
        url: "https://cloud.google.com/sql/pricing",
        summary: "Auth/billing/metadata DB only (zero PHI): db-f1-micro zonal ~$8/mo + 10 GiB SSD ($0.17/GiB-mo) ~= $10/mo starter; db-g1-small HA regional + 20 GiB HA SSD + backups ~= $65/mo production baseline.",
    },
    CostCitation {
        id: "concentrate-hipaa-llm",
        vendor: "Concentrate AI",
        title: "Concentrate AI HIPAA-Compliant LLM API",
        url: "https://concentrate.ai/hipaa-llm-api",
        summary: "Optional turnkey multi-model HIPAA gateway at $499/mo flat org fee + $0 token markup (list provider rates), locking Zero Data Retention (ZDR) ON and request-content logging OFF across OpenAI, Anthropic, Vertex AI, and Azure.",
    },
    CostCitation {
        id: "stripe-pricing",
        vendor: "Stripe",
        title: "Stripe Standard Card Processing Pricing",
        url: "https://stripe.com/pricing",
        summary: "2.9% + $0.30 per successful domestic card transaction for recurring subscription billing.",
    },
];

/// Supported BAA LLM routing topology for the managed subscription layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaaGatewayTopology {
    /// Direct Google Cloud Vertex AI under Google Cloud's $0/mo HIPAA BAA.
    /// Lowest fixed floor (~$520–$950/mo all-in); pair with GCP invoiced CMA
    /// when clinics require formal Vertex AI abuse-monitoring ZDR exemption.
    #[default]
    GcpVertexDirect,
    /// GCP infrastructure + Concentrate AI $499/mo HIPAA organization gateway.
    /// Adds instant ZDR + prompt-logging-off + multi-model failover (Gemini,
    /// Claude, GPT) with zero token markup and no enterprise CMA lead time.
    GcpPlusConcentrate,
}

impl BaaGatewayTopology {
    pub const ALL: &'static [Self] = &[Self::GcpVertexDirect, Self::GcpPlusConcentrate];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GcpVertexDirect => "Direct GCP Vertex AI ($0/mo BAA)",
            Self::GcpPlusConcentrate => "GCP + Concentrate AI ($499/mo BAA Gateway)",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::GcpVertexDirect => "GCP Vertex Direct",
            Self::GcpPlusConcentrate => "GCP + Concentrate",
        }
    }

    /// Flat monthly BAA LLM gateway fee in USD.
    #[must_use]
    pub const fn monthly_gateway_fee_usd(self) -> f64 {
        match self {
            Self::GcpVertexDirect => 0.0,
            Self::GcpPlusConcentrate => 499.0,
        }
    }

    #[must_use]
    pub const fn citation_id(self) -> &'static str {
        match self {
            Self::GcpVertexDirect => "gcp-hipaa-baa",
            Self::GcpPlusConcentrate => "concentrate-hipaa-llm",
        }
    }
}

/// Gemini model routing tier selectable for cost modeling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeminiRoutingProfile {
    /// 100% Gemini 3.1 Flash-Lite ($0.25/1M in, $1.50/1M out).
    Gemini31FlashLite,
    /// 100% Gemini 3 Flash ($0.50/1M in, $3.00/1M out).
    Gemini3Flash,
    /// Recommended clinical split: 80% Gemini 3 Flash for routine triage &
    /// patient explanations + 20% Gemini 3.1 Pro for complex chart synthesis.
    #[default]
    RecommendedBlended80Flash20Pro,
    /// 100% Gemini 3.1 Pro <=200k ($2.00/1M in, $12.00/1M out incl. reasoning).
    Gemini31Pro,
    /// Legacy reference: Gemini 2.5 Flash ($0.30/1M in, $2.50/1M out).
    Gemini25FlashLegacy,
}

/// Published per-million-token pricing parameters for a Gemini model profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeminiModelPricing {
    pub profile: GeminiRoutingProfile,
    pub label: &'static str,
    pub input_usd_per_1m: f64,
    pub output_usd_per_1m: f64,
    /// Fraction of standard input price paid for cached input reads (0.10 = 90% discount).
    pub cached_input_multiplier: f64,
    pub notes: &'static str,
}

impl GeminiRoutingProfile {
    pub const ALL: &'static [Self] = &[
        Self::Gemini31FlashLite,
        Self::Gemini3Flash,
        Self::RecommendedBlended80Flash20Pro,
        Self::Gemini31Pro,
        Self::Gemini25FlashLegacy,
    ];

    /// Published pay-as-you-go Vertex AI global-endpoint list rates.
    #[must_use]
    pub const fn pricing(self) -> GeminiModelPricing {
        match self {
            Self::Gemini31FlashLite => GeminiModelPricing {
                profile: self,
                label: "Gemini 3.1 Flash-Lite",
                input_usd_per_1m: 0.25,
                output_usd_per_1m: 1.50,
                cached_input_multiplier: 0.10,
                notes: "Lowest-cost Vertex AI Gemini 3.x tier for everyday patient Q&A and triage.",
            },
            Self::Gemini3Flash => GeminiModelPricing {
                profile: self,
                label: "Gemini 3 Flash",
                input_usd_per_1m: 0.50,
                output_usd_per_1m: 3.00,
                cached_input_multiplier: 0.10,
                notes: "Balanced high-speed Vertex AI workhorse for patient & clinician turns.",
            },
            Self::RecommendedBlended80Flash20Pro => GeminiModelPricing {
                profile: self,
                label: "Blended 80% Flash / 20% Pro",
                // 0.80 * 0.50 + 0.20 * 2.00 = 0.80
                input_usd_per_1m: 0.80,
                // 0.80 * 3.00 + 0.20 * 12.00 = 4.80
                output_usd_per_1m: 4.80,
                cached_input_multiplier: 0.10,
                notes: "Recommended clinical routing: 80% Gemini 3 Flash (routine Q&A, drafts) + 20% Gemini 3.1 Pro (complex multi-chart synthesis).",
            },
            Self::Gemini31Pro => GeminiModelPricing {
                profile: self,
                label: "Gemini 3.1 Pro (<=200k)",
                input_usd_per_1m: 2.00,
                output_usd_per_1m: 12.00,
                cached_input_multiplier: 0.10,
                notes: "Frontier reasoning model (output rate includes internal thinking tokens).",
            },
            Self::Gemini25FlashLegacy => GeminiModelPricing {
                profile: self,
                label: "Gemini 2.5 Flash (Legacy Ref)",
                input_usd_per_1m: 0.30,
                output_usd_per_1m: 2.50,
                cached_input_multiplier: 0.10,
                notes: "Reference baseline from Gemini 2.5 generation; prefer Gemini 3.x for new deployments.",
            },
        }
    }
}

/// Published GCP infrastructure unit prices (`us-central1` Tier 1 defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GcpUnitRates {
    pub cloud_run_vcpu_sec_usd: f64,
    pub cloud_run_gib_sec_usd: f64,
    pub cloud_run_per_million_requests_usd: f64,
    pub cloud_storage_standard_gb_month_usd: f64,
    pub regional_vertex_surcharge_multiplier: f64,
    pub stripe_percent_fee: f64,
    pub stripe_fixed_fee_usd: f64,
}

pub const GCP_US_CENTRAL1_RATES: GcpUnitRates = GcpUnitRates {
    cloud_run_vcpu_sec_usd: 0.000_024,
    cloud_run_gib_sec_usd: 0.000_002_5,
    cloud_run_per_million_requests_usd: 0.40,
    cloud_storage_standard_gb_month_usd: 0.020,
    regional_vertex_surcharge_multiplier: 1.10,
    stripe_percent_fee: 0.029,
    stripe_fixed_fee_usd: 0.30,
};

/// Monthly fixed non-gateway GCP & compliance line items (USD/month).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FixedPlatformOverhead {
    /// Cloud Run stateless Rust relay + encrypted backup API (1–2 warm instances).
    pub cloud_run_usd: f64,
    /// Cloud SQL for PostgreSQL (HA regional `db-g1-small` + SSD + backups, zero PHI).
    pub cloud_sql_metadata_usd: f64,
    /// Cloud Storage base bucket, Cloud KMS CMEK key rings, Secret Manager, Artifact Registry.
    pub gcs_kms_secrets_base_usd: f64,
    /// Cloud Logging (non-PHI audit metadata), Monitoring, Cloud Armor / DNS / transactional email.
    pub observability_dns_email_usd: f64,
    /// Cyber / E&O liability insurance & BAA/privacy legal upkeep amortization.
    pub insurance_legal_buffer_usd: f64,
}

impl FixedPlatformOverhead {
    /// Lean production GCP baseline (all BAA-covered GCP services + insurance buffer).
    /// Total non-gateway fixed overhead: $520/mo.
    /// - With Direct GCP Vertex AI ($0/mo BAA): $520/mo total fixed floor.
    /// - With Concentrate AI ($499/mo BAA): $1,019/mo total fixed floor.
    pub const LEAN_PRODUCTION: Self = Self {
        cloud_run_usd: 45.0,
        cloud_sql_metadata_usd: 65.0,
        gcs_kms_secrets_base_usd: 20.0,
        observability_dns_email_usd: 90.0,
        insurance_legal_buffer_usd: 300.0,
    };

    /// Conservative high-headroom GCP baseline (~$1,000–$1,500/mo ceiling).
    /// Total non-gateway fixed overhead: $1,020/mo.
    /// - With Direct GCP Vertex AI ($0/mo BAA): $1,020/mo total fixed floor.
    /// - With Concentrate AI ($499/mo BAA): $1,519/mo total fixed floor.
    pub const CONSERVATIVE_HEADROOM: Self = Self {
        cloud_run_usd: 150.0,
        cloud_sql_metadata_usd: 140.0,
        gcs_kms_secrets_base_usd: 50.0,
        observability_dns_email_usd: 180.0,
        insurance_legal_buffer_usd: 500.0,
    };

    #[must_use]
    pub fn total_usd(self) -> f64 {
        self.cloud_run_usd
            + self.cloud_sql_metadata_usd
            + self.gcs_kms_secrets_base_usd
            + self.observability_dns_email_usd
            + self.insurance_legal_buffer_usd
    }
}

/// Explicit monthly usage assumptions for a subscriber archetype.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubscriberUsageProfile {
    pub name: &'static str,
    pub monthly_price_usd: f64,
    pub ai_turns_per_month: u32,
    pub avg_input_tokens_per_turn: u32,
    pub avg_output_tokens_per_turn: u32,
    /// Fraction of input tokens served from Vertex AI context cache (0.0..=1.0).
    pub context_cache_hit_ratio: f64,
    /// Encrypted versioned backup footprint stored in Cloud Storage (MiB).
    pub encrypted_backup_mib: f64,
    /// Monthly encrypted backup sync + relay API requests.
    pub api_requests_per_month: u32,
}

/// Default everyday Patient Plus subscriber profile ($15/mo).
/// 45 AI turns/mo (~1.5/day across Passport Guide, Diabetes, Mental Health),
/// 6k input / 700 output tokens per turn, 50% context cache hit, 5 MiB encrypted
/// Passport snapshots (30-day rolling versions).
pub const DEFAULT_PATIENT_PROFILE: SubscriberUsageProfile = SubscriberUsageProfile {
    name: "Patient Plus",
    monthly_price_usd: 15.0,
    ai_turns_per_month: 45,
    avg_input_tokens_per_turn: 6_000,
    avg_output_tokens_per_turn: 700,
    context_cache_hit_ratio: 0.50,
    encrypted_backup_mib: 5.0,
    api_requests_per_month: 120,
};

/// Default practicing Physician Pro seat profile ($79/mo).
/// 300 AI turns/mo (~15 turns/workday across 20 clinic days for panel triage,
/// cited chart search, and reply drafts), 16k input / 1k output tokens per turn,
/// 50% context cache hit, 25 MiB encrypted Panel Passport versions.
pub const DEFAULT_PHYSICIAN_PROFILE: SubscriberUsageProfile = SubscriberUsageProfile {
    name: "Physician Pro",
    monthly_price_usd: 79.0,
    ai_turns_per_month: 300,
    avg_input_tokens_per_turn: 16_000,
    avg_output_tokens_per_turn: 1_000,
    context_cache_hit_ratio: 0.50,
    encrypted_backup_mib: 25.0,
    api_requests_per_month: 600,
};

/// Input parameters for a monthly unit-economics simulation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EconomicsScenario {
    pub topology: BaaGatewayTopology,
    pub patient_model: GeminiRoutingProfile,
    pub physician_model: GeminiRoutingProfile,
    /// If true, applies the ~10% Vertex AI regional endpoint surcharge (e.g., pinning
    /// strictly to `us-central1` instead of Vertex AI global routing).
    pub pin_us_regional_endpoint: bool,
    pub patient_subscribers: u32,
    pub physician_seats: u32,
    pub patient_price_usd: f64,
    pub physician_price_usd: f64,
    pub fixed_overhead: FixedPlatformOverhead,
    /// Optional monthly engineering & product development labor budget (USD).
    pub monthly_labor_usd: f64,
}

impl Default for EconomicsScenario {
    fn default() -> Self {
        Self {
            topology: BaaGatewayTopology::GcpVertexDirect,
            patient_model: GeminiRoutingProfile::Gemini3Flash,
            physician_model: GeminiRoutingProfile::RecommendedBlended80Flash20Pro,
            pin_us_regional_endpoint: false,
            patient_subscribers: 100,
            physician_seats: 25,
            patient_price_usd: DEFAULT_PATIENT_PROFILE.monthly_price_usd,
            physician_price_usd: DEFAULT_PHYSICIAN_PROFILE.monthly_price_usd,
            fixed_overhead: FixedPlatformOverhead::LEAN_PRODUCTION,
            monthly_labor_usd: 0.0,
        }
    }
}

/// Per-subscriber variable monthly cost breakdown (USD).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerSeatUnitEconomics {
    pub monthly_price_usd: f64,
    pub llm_token_cost_usd: f64,
    pub backup_storage_cost_usd: f64,
    pub relay_compute_cost_usd: f64,
    pub stripe_fee_usd: f64,
    pub total_variable_cost_usd: f64,
    pub net_contribution_usd: f64,
    pub gross_margin_pct: f64,
}

/// Full monthly P&L and break-even projection for an [`EconomicsScenario`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonthlyEconomicsReport {
    pub patient_unit: PerSeatUnitEconomics,
    pub physician_unit: PerSeatUnitEconomics,
    pub gross_mrr_usd: f64,
    pub baa_gateway_fixed_usd: f64,
    pub gcp_infra_and_compliance_fixed_usd: f64,
    pub total_fixed_infra_usd: f64,
    pub total_llm_token_cost_usd: f64,
    pub total_backup_storage_cost_usd: f64,
    pub total_relay_compute_cost_usd: f64,
    pub total_stripe_fees_usd: f64,
    pub total_variable_cost_usd: f64,
    pub monthly_labor_usd: f64,
    pub total_monthly_cost_usd: f64,
    pub net_operating_profit_usd: f64,
    pub gross_margin_pct: f64,
    /// Physician-only seats needed to cover `total_fixed_infra_usd` (excluding labor).
    pub infra_breakeven_physician_seats: u32,
    /// Patient-only subscribers needed to cover `total_fixed_infra_usd` (excluding labor).
    pub infra_breakeven_patient_subs: u32,
    /// Physician-only seats needed to cover `total_fixed_infra_usd + monthly_labor_usd`.
    pub full_breakeven_physician_seats: u32,
    /// Patient-only subscribers needed to cover `total_fixed_infra_usd + monthly_labor_usd`.
    pub full_breakeven_patient_subs: u32,
}

/// Computes exact monthly LLM token cost (USD) for one subscriber profile.
#[must_use]
pub fn monthly_llm_token_cost_usd(
    profile: SubscriberUsageProfile,
    model: GeminiRoutingProfile,
    pin_us_regional_endpoint: bool,
) -> f64 {
    let pricing = model.pricing();
    let region_mult = if pin_us_regional_endpoint {
        GCP_US_CENTRAL1_RATES.regional_vertex_surcharge_multiplier
    } else {
        1.0
    };
    let cache_ratio = profile.context_cache_hit_ratio.clamp(0.0, 1.0);

    let total_input_tokens =
        f64::from(profile.ai_turns_per_month) * f64::from(profile.avg_input_tokens_per_turn);
    let total_output_tokens =
        f64::from(profile.ai_turns_per_month) * f64::from(profile.avg_output_tokens_per_turn);

    let uncached_input = total_input_tokens * (1.0 - cache_ratio);
    let cached_input = total_input_tokens * cache_ratio;

    let input_cost = ((uncached_input * pricing.input_usd_per_1m)
        + (cached_input * pricing.input_usd_per_1m * pricing.cached_input_multiplier))
        / 1_000_000.0;
    let output_cost = (total_output_tokens * pricing.output_usd_per_1m) / 1_000_000.0;

    (input_cost + output_cost) * region_mult
}

/// Computes per-subscriber unit economics (LLM tokens, GCS encrypted backup
/// storage, incremental Cloud Run request/CPU compute, and Stripe processing).
#[must_use]
pub fn compute_per_seat_economics(
    profile: SubscriberUsageProfile,
    monthly_price_usd: f64,
    model: GeminiRoutingProfile,
    pin_us_regional_endpoint: bool,
) -> PerSeatUnitEconomics {
    let llm_token_cost_usd = monthly_llm_token_cost_usd(profile, model, pin_us_regional_endpoint);

    // Encrypted Passport/Panel blobs in GCS Standard regional ($0.020/GB-month).
    let backup_gb = profile.encrypted_backup_mib / 1024.0;
    let backup_storage_cost_usd =
        backup_gb * GCP_US_CENTRAL1_RATES.cloud_storage_standard_gb_month_usd;

    // Marginal Cloud Run request + thin Rust proxy compute (~0.25 vCPU-sec & 0.125 GiB-sec per request).
    let reqs = f64::from(profile.api_requests_per_month);
    let relay_compute_cost_usd = (reqs / 1_000_000.0)
        * GCP_US_CENTRAL1_RATES.cloud_run_per_million_requests_usd
        + reqs * 0.25 * GCP_US_CENTRAL1_RATES.cloud_run_vcpu_sec_usd
        + reqs * 0.125 * GCP_US_CENTRAL1_RATES.cloud_run_gib_sec_usd;

    let stripe_fee_usd = if monthly_price_usd > 0.0 {
        monthly_price_usd * GCP_US_CENTRAL1_RATES.stripe_percent_fee
            + GCP_US_CENTRAL1_RATES.stripe_fixed_fee_usd
    } else {
        0.0
    };

    let total_variable_cost_usd =
        llm_token_cost_usd + backup_storage_cost_usd + relay_compute_cost_usd + stripe_fee_usd;
    let net_contribution_usd = monthly_price_usd - total_variable_cost_usd;
    let gross_margin_pct = if monthly_price_usd > 0.0 {
        (net_contribution_usd / monthly_price_usd) * 100.0
    } else {
        0.0
    };

    PerSeatUnitEconomics {
        monthly_price_usd,
        llm_token_cost_usd,
        backup_storage_cost_usd,
        relay_compute_cost_usd,
        stripe_fee_usd,
        total_variable_cost_usd,
        net_contribution_usd,
        gross_margin_pct,
    }
}

fn breakeven_count(fixed_cost_usd: f64, net_contribution_per_seat_usd: f64) -> u32 {
    if fixed_cost_usd <= 0.0 {
        return 0;
    }
    if net_contribution_per_seat_usd <= 0.0 {
        return u32::MAX;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        (fixed_cost_usd / net_contribution_per_seat_usd).ceil() as u32
    }
}

/// Evaluates the full monthly P&L, variable COGS, gross margin, and break-even
/// seat counts for an [`EconomicsScenario`].
#[must_use]
pub fn calculate_monthly_economics(scenario: EconomicsScenario) -> MonthlyEconomicsReport {
    let patient_unit = compute_per_seat_economics(
        DEFAULT_PATIENT_PROFILE,
        scenario.patient_price_usd,
        scenario.patient_model,
        scenario.pin_us_regional_endpoint,
    );
    let physician_unit = compute_per_seat_economics(
        DEFAULT_PHYSICIAN_PROFILE,
        scenario.physician_price_usd,
        scenario.physician_model,
        scenario.pin_us_regional_endpoint,
    );

    let patients = f64::from(scenario.patient_subscribers);
    let physicians = f64::from(scenario.physician_seats);

    let gross_mrr_usd =
        patients * patient_unit.monthly_price_usd + physicians * physician_unit.monthly_price_usd;

    let baa_gateway_fixed_usd = scenario.topology.monthly_gateway_fee_usd();
    let gcp_infra_and_compliance_fixed_usd = scenario.fixed_overhead.total_usd();
    let total_fixed_infra_usd = baa_gateway_fixed_usd + gcp_infra_and_compliance_fixed_usd;

    let total_llm_token_cost_usd =
        patients * patient_unit.llm_token_cost_usd + physicians * physician_unit.llm_token_cost_usd;
    let total_backup_storage_cost_usd = patients * patient_unit.backup_storage_cost_usd
        + physicians * physician_unit.backup_storage_cost_usd;
    let total_relay_compute_cost_usd = patients * patient_unit.relay_compute_cost_usd
        + physicians * physician_unit.relay_compute_cost_usd;
    let total_stripe_fees_usd =
        patients * patient_unit.stripe_fee_usd + physicians * physician_unit.stripe_fee_usd;
    let total_variable_cost_usd = total_llm_token_cost_usd
        + total_backup_storage_cost_usd
        + total_relay_compute_cost_usd
        + total_stripe_fees_usd;

    let total_monthly_cost_usd =
        total_fixed_infra_usd + total_variable_cost_usd + scenario.monthly_labor_usd;
    let net_operating_profit_usd = gross_mrr_usd - total_monthly_cost_usd;
    let gross_margin_pct = if gross_mrr_usd > 0.0 {
        ((gross_mrr_usd - total_variable_cost_usd) / gross_mrr_usd) * 100.0
    } else {
        0.0
    };

    let infra_breakeven_physician_seats =
        breakeven_count(total_fixed_infra_usd, physician_unit.net_contribution_usd);
    let infra_breakeven_patient_subs =
        breakeven_count(total_fixed_infra_usd, patient_unit.net_contribution_usd);
    let full_breakeven_physician_seats = breakeven_count(
        total_fixed_infra_usd + scenario.monthly_labor_usd,
        physician_unit.net_contribution_usd,
    );
    let full_breakeven_patient_subs = breakeven_count(
        total_fixed_infra_usd + scenario.monthly_labor_usd,
        patient_unit.net_contribution_usd,
    );

    MonthlyEconomicsReport {
        patient_unit,
        physician_unit,
        gross_mrr_usd,
        baa_gateway_fixed_usd,
        gcp_infra_and_compliance_fixed_usd,
        total_fixed_infra_usd,
        total_llm_token_cost_usd,
        total_backup_storage_cost_usd,
        total_relay_compute_cost_usd,
        total_stripe_fees_usd,
        total_variable_cost_usd,
        monthly_labor_usd: scenario.monthly_labor_usd,
        total_monthly_cost_usd,
        net_operating_profit_usd,
        gross_margin_pct,
        infra_breakeven_physician_seats,
        infra_breakeven_patient_subs,
        full_breakeven_physician_seats,
        full_breakeven_patient_subs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64, eps: f64) {
        assert!(
            (a - b).abs() <= eps,
            "expected {a:.6} to be within {eps} of {b:.6}"
        );
    }

    #[test]
    fn patient_gemini_3_flash_token_cost_matches_published_rates() {
        // 45 turns * 6,000 input = 270,000 input tokens (50% cached @ $0.05/1M, 50% uncached @ $0.50/1M)
        // Input: (135,000 * 0.50 + 135,000 * 0.05) / 1,000,000 = $0.07425
        // Output: 45 * 700 = 31,500 output tokens @ $3.00/1M = $0.09450
        // Total = $0.16875/patient/month
        let cost = monthly_llm_token_cost_usd(
            DEFAULT_PATIENT_PROFILE,
            GeminiRoutingProfile::Gemini3Flash,
            false,
        );
        approx_eq(cost, 0.168_75, 1e-6);

        // Regional endpoint adds 10%
        let regional = monthly_llm_token_cost_usd(
            DEFAULT_PATIENT_PROFILE,
            GeminiRoutingProfile::Gemini3Flash,
            true,
        );
        approx_eq(regional, 0.168_75 * 1.10, 1e-6);
    }

    #[test]
    fn physician_blended_80_flash_20_pro_matches_published_rates() {
        // 300 turns * 16,000 input = 4,800,000 input tokens (50% cached)
        // Blended input rate: 0.80*$0.50 + 0.20*$2.00 = $0.80/1M (cached $0.08/1M)
        // Input: (2.4M * 0.80 + 2.4M * 0.08) / 1M = $1.92 + $0.192 = $2.112
        // Output: 300 * 1,000 = 300,000 output tokens @ $4.80/1M = $1.440
        // Total = $3.552/physician/month
        let cost = monthly_llm_token_cost_usd(
            DEFAULT_PHYSICIAN_PROFILE,
            GeminiRoutingProfile::RecommendedBlended80Flash20Pro,
            false,
        );
        approx_eq(cost, 3.552, 1e-6);
    }

    #[test]
    fn gcp_direct_vs_concentrate_fixed_floor_and_breakeven() {
        let gcp_direct = calculate_monthly_economics(EconomicsScenario {
            topology: BaaGatewayTopology::GcpVertexDirect,
            patient_subscribers: 100,
            physician_seats: 25,
            fixed_overhead: FixedPlatformOverhead::LEAN_PRODUCTION,
            monthly_labor_usd: 15_000.0,
            ..EconomicsScenario::default()
        });

        // Direct GCP Vertex AI has $0/mo BAA gateway fee -> $520/mo fixed floor.
        approx_eq(gcp_direct.baa_gateway_fixed_usd, 0.0, 1e-6);
        approx_eq(gcp_direct.total_fixed_infra_usd, 520.0, 1e-6);
        // Just 8 physician seats at $79/mo (or 37 patients at $15/mo) cover the $520/mo infra floor.
        assert_eq!(gcp_direct.infra_breakeven_physician_seats, 8);
        assert_eq!(gcp_direct.infra_breakeven_patient_subs, 37);
        // Gross margin across this cohort is well over 90%.
        assert!(gcp_direct.gross_margin_pct > 90.0);

        let concentrate = calculate_monthly_economics(EconomicsScenario {
            topology: BaaGatewayTopology::GcpPlusConcentrate,
            patient_subscribers: 100,
            physician_seats: 25,
            fixed_overhead: FixedPlatformOverhead::LEAN_PRODUCTION,
            monthly_labor_usd: 15_000.0,
            ..EconomicsScenario::default()
        });

        // Adding Concentrate AI adds exactly $499/mo fixed -> $1,019/mo total fixed floor.
        approx_eq(concentrate.baa_gateway_fixed_usd, 499.0, 1e-6);
        approx_eq(concentrate.total_fixed_infra_usd, 1_019.0, 1e-6);
        // At $79/mo - $3.552 Gemini - $2.591 Stripe - ~$0.004 compute/storage = ~$72.85 net/seat,
        // $1,019 / $72.85 = 13.99 -> 14 physician seats cover the full infra + Concentrate BAA floor.
        assert_eq!(concentrate.infra_breakeven_physician_seats, 14);
        assert_eq!(concentrate.infra_breakeven_patient_subs, 73);
        // Encrypted backup storage for 100 patients (5 MiB) + 25 physicians (25 MiB) ~= 1.1 GiB -> ~$0.02/mo!
        assert!(concentrate.total_backup_storage_cost_usd < 0.05);
    }

    #[test]
    fn every_cost_citation_has_https_url_and_unique_id() {
        let mut seen = std::collections::HashSet::new();
        for c in COST_CITATIONS {
            assert!(seen.insert(c.id), "duplicate cost citation id: {}", c.id);
            assert!(
                c.url.starts_with("https://"),
                "citation {} must use https URL: {}",
                c.id,
                c.url
            );
            assert!(!c.summary.is_empty());
        }
        for topo in BaaGatewayTopology::ALL {
            assert!(seen.contains(topo.citation_id()));
        }
    }
}
