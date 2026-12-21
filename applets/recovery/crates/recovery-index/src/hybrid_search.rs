//! Fast, 100% on-device hybrid full-text (BM25) + 128-dimensional dense semantic vector search
//! over a [`StateCatalog`], fused via Reciprocal Rank Fusion (RRF).
//!
//! Pure Rust with zero external dependencies and full `wasm32-unknown-unknown` compatibility.
//! Precomputed once per loaded state shard via [`StateSearchIndex::build`].

use std::collections::HashMap;
use std::sync::Arc;

use crate::schema::{
    AdmissionPolicy, Amenity, CareType, DietaryOption, ElectronicsPolicy, Facility, FoodSituation,
    Group, MatPolicy, NetworkProvider, OffsitePassPolicy, OutsideItemsPolicy, Payment, PetPolicy,
    ReviewTheme, Setting, SmokingPolicy, StaffLicense, StateCatalog, TherapyModality, VapingPolicy,
    VisitationPolicy,
};

/// Dimensionality of each facility and query dense semantic vector.
pub const EMBEDDING_DIM: usize = 128;

/// Number of curated clinical and lifestyle concept dimensions (`0..CONCEPT_DIM`).
const CONCEPT_DIM: usize = 64;

/// Number of signed feature-hashed character trigram / word bigram dimensions (`CONCEPT_DIM..EMBEDDING_DIM`).
const HASH_DIM: usize = EMBEDDING_DIM - CONCEPT_DIM;

/// Standard BM25 term-frequency saturation parameter.
const BM25_K1: f32 = 1.2;

/// Standard BM25 document-length normalization parameter.
const BM25_B: f32 = 0.75;

/// Reciprocal Rank Fusion constant.
const RRF_K: f32 = 60.0;

/// Subspace energy weights before final L2 normalization.
const CONCEPT_SUBSPACE_WEIGHT: f32 = 0.85;
const HASH_SUBSPACE_WEIGHT: f32 = 0.52;

/// Multi-field BM25 weights.
const WEIGHT_NAME_SITE: f32 = 4.0;
const WEIGHT_LOCATION: f32 = 3.0;
const WEIGHT_POLICY_AMENITY_STAFF: f32 = 2.5;
const WEIGHT_CARE_PAYMENT_LICENSE: f32 = 1.8;
const WEIGHT_NOTES_REVIEWS: f32 = 1.5;

/// Maximum prefix term expansions per query token.
const MAX_PREFIX_EXPANSIONS: usize = 24;

/// Maximum 1-edit Damerau-Levenshtein fuzzy expansions per query token.
const MAX_FUZZY_EXPANSIONS: usize = 12;

/// Search retrieval strategy for free-text queries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SearchMode {
    /// Weighted multi-field BM25 fused with 128-d dense vector similarity via RRF.
    #[default]
    Hybrid,
    /// Weighted multi-field BM25 inverted index with prefix and 1-edit typo tolerance.
    FullText,
    /// 128-d L2-normalized dense semantic vector cosine similarity.
    Semantic,
}

impl SearchMode {
    pub const ALL: &'static [Self] = &[Self::Hybrid, Self::FullText, Self::Semantic];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::FullText => "full-text",
            Self::Semantic => "semantic",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Hybrid => "Hybrid (Text + Vector)",
            Self::FullText => "Full-Text",
            Self::Semantic => "Vector",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Hybrid => "Hybrid",
            Self::FullText => "Full-Text",
            Self::Semantic => "Vector",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim() {
            "hybrid" => Some(Self::Hybrid),
            "full-text" => Some(Self::FullText),
            "semantic" => Some(Self::Semantic),
            _ => None,
        }
    }
}

/// Human-readable label for each curated semantic concept dimension (`0..64`).
const CONCEPT_LABELS: [&str; CONCEPT_DIM] = [
    "devices & work",               // 0
    "phone & device policy",        // 1
    "blackout & phone-free",        // 2
    "smoking & vaping",             // 3
    "smoke-free campus",            // 4
    "pool & water",                 // 5
    "spa, sauna & hot tub",         // 6
    "fitness & gym",                // 7
    "yoga & mindfulness",           // 8
    "private rooms",                // 9
    "campus living & laundry",      // 10
    "outdoors & nature",            // 11
    "equine & animal therapy",      // 12
    "art & music studio",           // 13
    "chef & gourmet dining",        // 14
    "meals & nutrition",            // 15
    "vegan & gluten-free",          // 16
    "kosher & halal",               // 17
    "pets & dogs",                  // 18
    "ESA & service animals",        // 19
    "family visitation",            // 20
    "passes & outings",             // 21
    "care packages",                // 22
    "practical support",            // 23
    "detox & withdrawal",           // 24
    "MAT & medications",            // 25
    "abstinence / 12-step",         // 26
    "addiction & substance use",    // 27
    "mental health & co-occurring", // 28
    "physicians & psychiatrists",   // 29
    "nurse practitioners & PAs",    // 30
    "psychologists",                // 31
    "therapists & counselors",      // 32
    "nursing & peer support",       // 33
    "trauma & PTSD",                // 34
    "eating disorders & specialty", // 35
    "veterans & military",          // 36
    "adolescents & youth",          // 37
    "women & maternal care",        // 38
    "men's programs",               // 39
    "seniors & older adults",       // 40
    "LGBTQ+ affirming",             // 41
    "court & justice",              // 42
    "Medicaid & public plans",      // 43
    "Medicare",                     // 44
    "sliding scale & free care",    // 45
    "private insurance",            // 46
    "Spanish & cultural support",   // 47
    "hospital inpatient",           // 48
    "same-day & crisis intake",     // 49
    "residential treatment",        // 50
    "PHP & day treatment",          // 51
    "IOP / intensive outpatient",   // 52
    "outpatient & clinic",          // 53
    "ratings & reviews",            // 54
    "CMS hospital quality",         // 55
    "accredited",                   // 56
    "state-licensed",               // 57
    "dedicated physicians",         // 58
    "shared specialist network",    // 59
    "clean & comfortable",          // 60
    "aftercare & discharge",        // 61
    "bilingual & Spanish",          // 62
    "policy & review cautions",     // 63
];

/// Scored document returned by [`StateSearchIndex`].
#[derive(Clone, Debug, PartialEq)]
pub struct ScoredDoc {
    pub doc_idx: usize,
    pub score: f32,
    pub bm25_score: f32,
    pub vector_score: f32,
    pub match_reasons: Vec<String>,
}

/// Precomputed per-state hybrid search index combining a weighted multi-field BM25 inverted index
/// and 128-dimensional L2-normalized dense semantic vectors.
///
/// Cloning is O(1) via internal `Arc`, making it cheap to store in reactive UI memos.
#[derive(Clone, Debug)]
pub struct StateSearchIndex {
    inner: Arc<StateSearchIndexInner>,
}

impl PartialEq for StateSearchIndex {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
            || (self.inner.state == other.inner.state
                && self.inner.retrieved == other.inner.retrieved
                && self.inner.doc_count == other.inner.doc_count
                && self.inner.fingerprint == other.inner.fingerprint)
    }
}

#[derive(Debug)]
struct StateSearchIndexInner {
    state: String,
    retrieved: String,
    doc_count: usize,
    fingerprint: u64,
    /// Lexicographically sorted vocabulary terms (stemmed, lowercase ASCII).
    terms: Vec<String>,
    /// Postings aligned with `terms`: each entry is `(doc_idx, weighted_tf)`.
    postings: Vec<Vec<(u32, f32)>>,
    /// Precomputed BM25 IDF aligned with `terms`.
    idf: Vec<f32>,
    /// Weighted document length per facility.
    doc_lengths: Vec<f32>,
    /// Mean weighted document length across all indexed facilities.
    avg_doc_len: f32,
    /// Per-facility 128-dimensional L2-normalized dense semantic embedding.
    vectors: Vec<[f32; EMBEDDING_DIM]>,
}

impl StateSearchIndex {
    /// Builds the inverted BM25 index and 128-d dense semantic vector index once for a state shard.
    pub fn build(catalog: &StateCatalog) -> Self {
        let doc_count = catalog.facilities.len();
        let mut provider_by_id: HashMap<&str, &NetworkProvider> =
            HashMap::with_capacity(catalog.staff_network.len());
        let mut providers_by_facility: HashMap<&str, Vec<&NetworkProvider>> = HashMap::new();

        for prov in &catalog.staff_network {
            provider_by_id.insert(prov.id.as_str(), prov);
            for fid in &prov.facility_ids {
                providers_by_facility
                    .entry(fid.as_str())
                    .or_default()
                    .push(prov);
            }
        }

        let mut term_postings: HashMap<String, Vec<(u32, f32)>> = HashMap::new();
        let mut doc_lengths = Vec::with_capacity(doc_count);
        let mut vectors = Vec::with_capacity(doc_count);
        let mut fingerprint: u64 = 0xcbf2_9ce4_8422_2325;

        let mut doc_tf: HashMap<String, f32> = HashMap::new();
        let mut hash_tokens: Vec<String> = Vec::new();

        for (idx, facility) in catalog.facilities.iter().enumerate() {
            doc_tf.clear();
            hash_tokens.clear();
            let mut weighted_len = 0.0f32;

            fingerprint = fnv1a_step(fingerprint, facility.name.as_bytes());
            fingerprint = fnv1a_step(fingerprint, facility.address.zip.as_bytes());

            // 1. Name and site (weight 4.0)
            index_field(
                &facility.name,
                WEIGHT_NAME_SITE,
                &mut doc_tf,
                &mut hash_tokens,
                &mut weighted_len,
            );
            if let Some(site) = &facility.site_name {
                index_field(
                    site,
                    WEIGHT_NAME_SITE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }

            // 2. City, ZIP, street (weight 3.0)
            index_field(
                &facility.address.city,
                WEIGHT_LOCATION,
                &mut doc_tf,
                &mut hash_tokens,
                &mut weighted_len,
            );
            index_field(
                &facility.address.zip,
                WEIGHT_LOCATION,
                &mut doc_tf,
                &mut hash_tokens,
                &mut weighted_len,
            );
            if let Some(street) = &facility.address.street {
                index_field(
                    street,
                    WEIGHT_LOCATION,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(street2) = &facility.address.street2 {
                index_field(
                    street2,
                    WEIGHT_LOCATION,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }

            // 3. Policies, amenities, food, dietary, accreditations, staff, shared providers (weight 2.5)
            for amenity in &facility.lifestyle.amenities {
                index_field(
                    amenity.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(food) = facility.lifestyle.food {
                index_field(
                    food.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for diet in &facility.lifestyle.dietary {
                index_field(
                    diet.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(elec) = facility.lifestyle.electronics {
                index_field(
                    elec.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(smoking) = facility.lifestyle.smoking {
                index_field(
                    smoking.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(vaping) = facility.lifestyle.vaping {
                index_field(
                    vaping.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(vis) = facility.lifestyle.visitation {
                index_field(
                    vis.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(passes) = facility.lifestyle.offsite_passes {
                index_field(
                    passes.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(mat) = facility.lifestyle.mat_policy {
                index_field(
                    mat.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(pet) = facility.lifestyle.pet_policy {
                index_field(
                    pet.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(adm) = facility.lifestyle.admission_policy {
                index_field(
                    adm.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(outside) = facility.lifestyle.outside_items {
                index_field(
                    outside.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(days) = facility.lifestyle.blackout_days {
                let text = format!("blackout {days} day");
                index_field(
                    &text,
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for acc in &facility.lifestyle.accreditations {
                index_field(
                    acc.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for lang in &facility.lifestyle.languages {
                index_field(
                    lang,
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for lic in &facility.staff_licenses {
                index_field(
                    lic.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for modality in &facility.modalities {
                index_field(
                    modality.label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
                index_field(
                    modality.short_label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }

            // Shared/visiting providers linked via staffing_profile or facility_ids
            let mut linked_providers: Vec<&NetworkProvider> = Vec::new();
            if let Some(prof) = &facility.staffing_profile {
                for pid in &prof.network_provider_ids {
                    if let Some(&prov) = provider_by_id.get(pid.as_str()) {
                        linked_providers.push(prov);
                    }
                }
            }
            if linked_providers.is_empty() {
                if let Some(fid) = facility.id.as_deref() {
                    if let Some(provs) = providers_by_facility.get(fid) {
                        linked_providers.extend(provs.iter().copied());
                    }
                }
            }
            for prov in &linked_providers {
                index_field(
                    &prov.name,
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
                if let Some(org) = &prov.organization {
                    index_field(
                        org,
                        WEIGHT_POLICY_AMENITY_STAFF,
                        &mut doc_tf,
                        &mut hash_tokens,
                        &mut weighted_len,
                    );
                }
                index_field(
                    prov.role.short_label(),
                    WEIGHT_POLICY_AMENITY_STAFF,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }

            // 4. Care, settings, groups, payments, state licenses (weight 1.8)
            for care in &facility.care {
                index_field(
                    care.label(),
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for setting in &facility.settings {
                index_field(
                    setting.label(),
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for group in &facility.groups {
                index_field(
                    group.label(),
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for payment in &facility.payments {
                index_field(
                    payment.label(),
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            for slic in &facility.state_licenses {
                index_field(
                    &slic.agency,
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
                index_field(
                    &slic.license_type,
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
                index_field(
                    &slic.license_number,
                    WEIGHT_CARE_PAYMENT_LICENSE,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }

            // 5. Lifestyle notes & review summary/themes (weight 1.5)
            if let Some(notes) = &facility.lifestyle.notes {
                index_field(
                    notes,
                    WEIGHT_NOTES_REVIEWS,
                    &mut doc_tf,
                    &mut hash_tokens,
                    &mut weighted_len,
                );
            }
            if let Some(rev) = &facility.reviews {
                if let Some(summary) = &rev.summary {
                    index_field(
                        summary,
                        WEIGHT_NOTES_REVIEWS,
                        &mut doc_tf,
                        &mut hash_tokens,
                        &mut weighted_len,
                    );
                }
                for theme in &rev.themes {
                    index_field(
                        theme.label(),
                        WEIGHT_NOTES_REVIEWS,
                        &mut doc_tf,
                        &mut hash_tokens,
                        &mut weighted_len,
                    );
                }
                for src in &rev.sources {
                    index_field(
                        src.kind.label(),
                        WEIGHT_NOTES_REVIEWS,
                        &mut doc_tf,
                        &mut hash_tokens,
                        &mut weighted_len,
                    );
                }
                if rev.cms_overall_stars.is_some()
                    || rev.cms_patient_survey_stars.is_some()
                    || rev.cms_facility_id.is_some()
                {
                    index_field(
                        "cms care compare hcahps ipfqr",
                        WEIGHT_NOTES_REVIEWS,
                        &mut doc_tf,
                        &mut hash_tokens,
                        &mut weighted_len,
                    );
                }
            }

            let doc_id = idx as u32;
            for (term, wtf) in doc_tf.drain() {
                term_postings.entry(term).or_default().push((doc_id, wtf));
            }
            doc_lengths.push(weighted_len.max(1.0));
            vectors.push(embed_facility(facility, &linked_providers, &hash_tokens));
        }

        let avg_doc_len = if doc_count == 0 {
            1.0
        } else {
            let total: f32 = doc_lengths.iter().sum();
            (total / doc_count as f32).max(1.0)
        };

        let mut entries: Vec<(String, Vec<(u32, f32)>)> = term_postings.into_iter().collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        let n = doc_count as f32;
        let mut terms = Vec::with_capacity(entries.len());
        let mut postings = Vec::with_capacity(entries.len());
        let mut idf = Vec::with_capacity(entries.len());

        for (term, post) in entries {
            let df = post.len() as f32;
            let term_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.05);
            terms.push(term);
            postings.push(post);
            idf.push(term_idf);
        }

        Self {
            inner: Arc::new(StateSearchIndexInner {
                state: catalog.state.clone(),
                retrieved: catalog.retrieved.clone(),
                doc_count,
                fingerprint,
                terms,
                postings,
                idf,
                doc_lengths,
                avg_doc_len,
                vectors,
            }),
        }
    }

    /// Number of indexed facilities in this shard.
    pub fn facility_count(&self) -> usize {
        self.inner.doc_count
    }

    /// Number of distinct stemmed terms in the BM25 inverted index.
    pub fn vocabulary_size(&self) -> usize {
        self.inner.terms.len()
    }

    /// Returns the precomputed 128-d L2-normalized semantic vector for a facility index.
    pub fn facility_vector(&self, idx: usize) -> Option<&[f32; EMBEDDING_DIM]> {
        self.inner.vectors.get(idx)
    }

    /// Embeds a free-text query into the same 128-d L2-normalized semantic space.
    pub fn embed_query(&self, text: &str) -> [f32; EMBEDDING_DIM] {
        embed_query_internal(text).0
    }

    /// Executes full-text BM25, 128-d vector cosine, or RRF hybrid retrieval over facilities
    /// permitted by `allowed_mask`.
    pub fn score_filtered(
        &self,
        query_text: &str,
        mode: SearchMode,
        allowed_mask: &[bool],
    ) -> Vec<ScoredDoc> {
        let inner = &self.inner;
        let doc_count = inner.doc_count;
        if doc_count == 0 || allowed_mask.len() != doc_count {
            return Vec::new();
        }

        let query_tokens = tokenize_query(query_text);
        if query_tokens.is_empty() {
            return Vec::new();
        }

        let run_bm25 = matches!(mode, SearchMode::Hybrid | SearchMode::FullText);
        let run_vec = matches!(mode, SearchMode::Hybrid | SearchMode::Semantic);

        // 1. Weighted Multi-Field BM25 retrieval
        let mut bm25_scores = vec![0.0f32; doc_count];
        let mut bm25_matched_count = vec![0u16; doc_count];
        let mut bm25_exact_terms: Vec<Vec<String>> = if run_bm25 {
            vec![Vec::new(); doc_count]
        } else {
            Vec::new()
        };
        let mut bm25_typo_terms: Vec<Vec<String>> = if run_bm25 {
            vec![Vec::new(); doc_count]
        } else {
            Vec::new()
        };

        if run_bm25 {
            let mut per_token_best: HashMap<u32, (f32, Option<&str>)> = HashMap::new();
            for qt in &query_tokens {
                per_token_best.clear();

                // Exact lookup in sorted vocabulary
                let mut exact_df = 0usize;
                if let Ok(term_idx) = inner.terms.binary_search(&qt.stemmed) {
                    let post = &inner.postings[term_idx];
                    exact_df = post.len();
                    let term_idf = inner.idf[term_idx];
                    for &(doc_id, wtf) in post {
                        if !allowed_mask[doc_id as usize] {
                            continue;
                        }
                        let s = bm25_term_score(
                            wtf,
                            term_idf,
                            inner.doc_lengths[doc_id as usize],
                            inner.avg_doc_len,
                        );
                        per_token_best.insert(doc_id, (s, None));
                    }
                }

                // Prefix expansion for tokens of length >= 3
                if qt.stemmed.len() >= 3 {
                    let start = inner
                        .terms
                        .partition_point(|t| t.as_str() < qt.stemmed.as_str());
                    let mut expanded = 0usize;
                    for term_idx in start..inner.terms.len() {
                        let candidate = &inner.terms[term_idx];
                        if !candidate.starts_with(qt.stemmed.as_str()) {
                            break;
                        }
                        if candidate == &qt.stemmed {
                            continue;
                        }
                        if expanded >= MAX_PREFIX_EXPANSIONS {
                            break;
                        }
                        expanded += 1;
                        let term_idf = inner.idf[term_idx];
                        for &(doc_id, wtf) in &inner.postings[term_idx] {
                            if !allowed_mask[doc_id as usize] {
                                continue;
                            }
                            let s = bm25_term_score(
                                wtf,
                                term_idf,
                                inner.doc_lengths[doc_id as usize],
                                inner.avg_doc_len,
                            ) * 0.75;
                            per_token_best
                                .entry(doc_id)
                                .and_modify(|e| {
                                    if s > e.0 {
                                        *e = (s, None);
                                    }
                                })
                                .or_insert((s, None));
                        }
                    }
                }

                // Bounded 1-edit Damerau-Levenshtein typo tolerance for tokens of length >= 5
                if qt.stemmed.len() >= 5 && exact_df <= 2 {
                    let mut fuzzy_matches = 0usize;
                    for (term_idx, candidate) in inner.terms.iter().enumerate() {
                        if candidate == &qt.stemmed {
                            continue;
                        }
                        if !is_damerau_levenshtein_1(&qt.stemmed, candidate) {
                            continue;
                        }
                        if fuzzy_matches >= MAX_FUZZY_EXPANSIONS {
                            break;
                        }
                        fuzzy_matches += 1;
                        let term_idf = inner.idf[term_idx];
                        for &(doc_id, wtf) in &inner.postings[term_idx] {
                            if !allowed_mask[doc_id as usize] {
                                continue;
                            }
                            let s = bm25_term_score(
                                wtf,
                                term_idf,
                                inner.doc_lengths[doc_id as usize],
                                inner.avg_doc_len,
                            ) * 0.65;
                            per_token_best
                                .entry(doc_id)
                                .and_modify(|e| {
                                    if s > e.0 {
                                        *e = (s, Some(candidate.as_str()));
                                    }
                                })
                                .or_insert((s, Some(candidate.as_str())));
                        }
                    }
                }

                for (&doc_id, &(score, typo_target)) in &per_token_best {
                    let di = doc_id as usize;
                    bm25_scores[di] += score;
                    bm25_matched_count[di] = bm25_matched_count[di].saturating_add(1);
                    if let Some(matched_vocab) = typo_target {
                        let list = &mut bm25_typo_terms[di];
                        if list.len() < 4 && !list.iter().any(|x| x == matched_vocab) {
                            list.push(matched_vocab.to_string());
                        }
                    } else {
                        let list = &mut bm25_exact_terms[di];
                        if list.len() < 4 && !list.iter().any(|x| x == &qt.display) {
                            list.push(qt.display.clone());
                        }
                    }
                }
            }

            // Apply multi-term coordination boost so docs matching more query terms rank above
            // docs repeating a single term.
            let total_q = query_tokens.len() as f32;
            for di in 0..doc_count {
                if bm25_scores[di] > 0.0 {
                    let coverage = f32::from(bm25_matched_count[di]) / total_q;
                    bm25_scores[di] *= 1.0 + 0.30 * coverage;
                }
            }
        }

        // 2. 128-d L2-normalized Dense Semantic Vector retrieval
        let (query_vec, query_has_concepts) = if run_vec {
            embed_query_internal(query_text)
        } else {
            ([0.0f32; EMBEDDING_DIM], false)
        };

        let mut vec_scores = vec![0.0f32; doc_count];
        let mut vec_candidates: Vec<(usize, f32)> = Vec::new();
        if run_vec {
            // Thresholds tuned so gibberish strings with zero concept activations return 0 hits,
            // while natural-language semantic queries retrieve conceptually matching facilities
            // even when a facility carries many other enriched clinical/lifestyle concepts.
            let (min_cosine, min_concept_dot) = match (mode, query_has_concepts) {
                (_, true) => (0.10f32, 0.07f32),
                (SearchMode::Semantic, false) => (0.38f32, 0.0f32),
                (SearchMode::Hybrid, false) => (0.44f32, 0.0f32),
                (SearchMode::FullText, false) => (1.0f32, 1.0f32),
            };

            for (di, &allowed) in allowed_mask.iter().enumerate() {
                if !allowed {
                    continue;
                }
                let dv = &inner.vectors[di];
                let cosine = dot_full(dv, &query_vec);
                if cosine < min_cosine {
                    continue;
                }
                if query_has_concepts {
                    let concept_dot = dot_concepts(dv, &query_vec);
                    if concept_dot < min_concept_dot && cosine < 0.42 {
                        continue;
                    }
                }
                vec_scores[di] = cosine;
                vec_candidates.push((di, cosine));
            }
            vec_candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        }

        // 3. Mode-specific ranking & Reciprocal Rank Fusion
        let mut results: Vec<ScoredDoc> = Vec::new();
        match mode {
            SearchMode::FullText => {
                for (di, &score) in bm25_scores.iter().enumerate() {
                    if score > 0.0 {
                        let reasons = build_match_reasons(
                            &bm25_exact_terms[di],
                            &bm25_typo_terms[di],
                            None,
                            0.0,
                        );
                        results.push(ScoredDoc {
                            doc_idx: di,
                            score,
                            bm25_score: score,
                            vector_score: 0.0,
                            match_reasons: reasons,
                        });
                    }
                }
                results.sort_by(|a, b| {
                    b.score
                        .total_cmp(&a.score)
                        .then_with(|| a.doc_idx.cmp(&b.doc_idx))
                });
            }
            SearchMode::Semantic => {
                for (di, cosine) in vec_candidates {
                    let reasons = build_match_reasons(
                        &[],
                        &[],
                        Some((&inner.vectors[di], &query_vec)),
                        cosine,
                    );
                    results.push(ScoredDoc {
                        doc_idx: di,
                        score: cosine,
                        bm25_score: 0.0,
                        vector_score: cosine,
                        match_reasons: reasons,
                    });
                }
            }
            SearchMode::Hybrid => {
                let mut bm25_ranked: Vec<(usize, f32)> = bm25_scores
                    .iter()
                    .enumerate()
                    .filter_map(|(di, &s)| (s > 0.0).then_some((di, s)))
                    .collect();
                bm25_ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

                let mut rrf_scores: HashMap<usize, f32> =
                    HashMap::with_capacity(bm25_ranked.len() + vec_candidates.len());

                for (rank, &(di, _)) in bm25_ranked.iter().enumerate() {
                    let contrib = 1.0 / (RRF_K + (rank + 1) as f32);
                    *rrf_scores.entry(di).or_insert(0.0) += contrib;
                }
                for (rank, &(di, _)) in vec_candidates.iter().enumerate() {
                    let contrib = 1.0 / (RRF_K + (rank + 1) as f32);
                    *rrf_scores.entry(di).or_insert(0.0) += contrib;
                }

                results.reserve(rrf_scores.len());
                for (di, rrf) in rrf_scores {
                    let bm = bm25_scores[di];
                    let vs = vec_scores[di];
                    // Add a tiny tie-breaker from raw BM25 + cosine so equal-RRF docs keep natural order.
                    let fused = rrf + 1e-4 * vs + 1e-5 * bm.min(50.0);
                    let vec_pair = if vs > 0.0 {
                        Some((&inner.vectors[di], &query_vec))
                    } else {
                        None
                    };
                    let reasons = build_match_reasons(
                        &bm25_exact_terms[di],
                        &bm25_typo_terms[di],
                        vec_pair,
                        vs,
                    );
                    results.push(ScoredDoc {
                        doc_idx: di,
                        score: fused,
                        bm25_score: bm,
                        vector_score: vs,
                        match_reasons: reasons,
                    });
                }
                results.sort_by(|a, b| {
                    b.score
                        .total_cmp(&a.score)
                        .then_with(|| a.doc_idx.cmp(&b.doc_idx))
                });
            }
        }

        results
    }
}

fn build_match_reasons(
    exact_terms: &[String],
    typo_terms: &[String],
    vec_pair: Option<(&[f32; EMBEDDING_DIM], &[f32; EMBEDDING_DIM])>,
    cosine: f32,
) -> Vec<String> {
    let mut reasons = Vec::with_capacity(3);

    if !exact_terms.is_empty() {
        reasons.push(format!("Matched: {}", exact_terms.join(", ")));
    }
    if !typo_terms.is_empty() && reasons.len() < 3 {
        reasons.push(format!("Close match: {}", typo_terms.join(", ")));
    }
    if let Some((doc_vec, query_vec)) = vec_pair {
        let mut concept_contribs: Vec<(usize, f32)> = (0..CONCEPT_DIM)
            .filter_map(|i| {
                let prod = doc_vec[i] * query_vec[i];
                (prod >= 0.025).then_some((i, prod))
            })
            .collect();
        concept_contribs.sort_by(|a, b| b.1.total_cmp(&a.1));

        let mut labels: Vec<&'static str> = Vec::with_capacity(3);
        for (dim, _) in concept_contribs {
            let label = CONCEPT_LABELS[dim];
            if !labels.contains(&label) {
                labels.push(label);
                if labels.len() == 3 {
                    break;
                }
            }
        }

        if !labels.is_empty() && reasons.len() < 3 {
            reasons.push(format!("Semantic: {}", labels.join(", ")));
        } else if reasons.is_empty() && cosine > 0.0 {
            let pct = (cosine.clamp(0.0, 1.0) * 100.0).round() as u32;
            reasons.push(format!("Vector match: {pct}%"));
        }
    }

    reasons.truncate(3);
    reasons
}

#[inline]
fn bm25_term_score(wtf: f32, idf: f32, doc_len: f32, avg_doc_len: f32) -> f32 {
    let denom = wtf + BM25_K1 * (1.0 - BM25_B + BM25_B * (doc_len / avg_doc_len));
    if denom <= 0.0 {
        0.0
    } else {
        idf * ((wtf * (BM25_K1 + 1.0)) / denom)
    }
}

#[inline]
fn dot_full(a: &[f32; EMBEDDING_DIM], b: &[f32; EMBEDDING_DIM]) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..EMBEDDING_DIM {
        sum += a[i] * b[i];
    }
    sum
}

#[inline]
fn dot_concepts(a: &[f32; EMBEDDING_DIM], b: &[f32; EMBEDDING_DIM]) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..CONCEPT_DIM {
        sum += a[i] * b[i];
    }
    sum
}

fn index_field(
    text: &str,
    weight: f32,
    doc_tf: &mut HashMap<String, f32>,
    hash_tokens: &mut Vec<String>,
    weighted_len: &mut f32,
) {
    for raw in split_ascii_tokens(text) {
        if raw.len() < 2 || is_stopword(&raw) {
            continue;
        }
        let stemmed = stem_ascii(&raw);
        if stemmed.len() < 2 {
            continue;
        }
        *doc_tf.entry(stemmed).or_insert(0.0) += weight;
        *weighted_len += weight;
        hash_tokens.push(raw);
    }
}

struct QueryToken {
    display: String,
    stemmed: String,
}

fn tokenize_query(text: &str) -> Vec<QueryToken> {
    let raw_tokens = split_ascii_tokens(text);
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for raw in &raw_tokens {
        if raw.len() < 2 || is_stopword(raw) {
            continue;
        }
        let stemmed = stem_ascii(raw);
        if stemmed.len() < 2 {
            continue;
        }
        if !seen.contains(&stemmed) {
            seen.push(stemmed.clone());
            out.push(QueryToken {
                display: raw.clone(),
                stemmed,
            });
        }
    }

    // Fallback when a query consists solely of short/stopword terms (e.g. a 2-letter code).
    if out.is_empty() {
        for raw in raw_tokens {
            if raw.len() >= 2 && !seen.contains(&raw) {
                seen.push(raw.clone());
                out.push(QueryToken {
                    display: raw.clone(),
                    stemmed: raw,
                });
            }
        }
    }

    out
}

/// Splits input into lowercase ASCII alphanumeric tokens (preserving apostrophe-stripped words).
fn split_ascii_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if ch == '\'' || ch == '\u{2019}' {
            // Strip possessive apostrophes without splitting contractions/possessives into junk.
            continue;
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Common English glue words excluded from BM25 indexing.
/// Deliberately excludes `"do"`, `"md"`, `"np"`, `"pa"`, `"rn"`, `"va"`, `"co"`, `"mh"`, `"su"`.
fn is_stopword(token: &str) -> bool {
    matches!(
        token,
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "but"
            | "if"
            | "of"
            | "to"
            | "in"
            | "on"
            | "at"
            | "by"
            | "for"
            | "with"
            | "from"
            | "as"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "am"
            | "can"
            | "could"
            | "would"
            | "should"
            | "will"
            | "may"
            | "might"
            | "must"
            | "have"
            | "has"
            | "had"
            | "my"
            | "me"
            | "we"
            | "us"
            | "our"
            | "you"
            | "your"
            | "it"
            | "its"
            | "this"
            | "that"
            | "these"
            | "those"
            | "they"
            | "them"
            | "their"
            | "there"
            | "here"
            | "where"
            | "when"
            | "what"
            | "which"
            | "who"
            | "how"
            | "about"
            | "into"
            | "also"
            | "just"
            | "very"
            | "so"
            | "than"
            | "then"
            | "some"
            | "any"
            | "all"
            | "does"
            | "did"
            | "get"
            | "got"
            | "take"
            | "use"
    )
}

/// Lightweight deterministic ASCII suffix stemmer that preserves short clinical/city codes.
fn stem_ascii(token: &str) -> String {
    let len = token.len();
    if len < 4 || token.bytes().all(|b| b.is_ascii_digit()) {
        return token.to_string();
    }

    if len >= 6 && token.ends_with("ation") {
        return token[..len - 5].to_string();
    }
    if len >= 5 && token.ends_with("ies") {
        let mut s = token[..len - 3].to_string();
        s.push('y');
        return s;
    }
    if len >= 6 && token.ends_with("ing") {
        let stem = &token[..len - 3];
        return strip_double_consonant(stem);
    }
    if len >= 6 && token.ends_with("ed") {
        let stem = &token[..len - 2];
        return strip_double_consonant(stem);
    }
    if len >= 5
        && (token.ends_with("ches")
            || token.ends_with("shes")
            || token.ends_with("sses")
            || token.ends_with("xes")
            || token.ends_with("zes"))
    {
        return token[..len - 2].to_string();
    }
    if len >= 4
        && token.ends_with('s')
        && !token.ends_with("ss")
        && !token.ends_with("us")
        && !token.ends_with("is")
    {
        return token[..len - 1].to_string();
    }

    token.to_string()
}

fn strip_double_consonant(stem: &str) -> String {
    let bytes = stem.as_bytes();
    if bytes.len() >= 4 {
        let last = bytes[bytes.len() - 1];
        let prev = bytes[bytes.len() - 2];
        if last == prev && matches!(last, b'b' | b'd' | b'g' | b'm' | b'n' | b'p' | b'r' | b't') {
            return stem[..bytes.len() - 1].to_string();
        }
    }
    stem.to_string()
}

/// Zero-allocation exact check for Damerau-Levenshtein (optimal string alignment) distance == 1:
/// 1 substitution, 1 insertion, 1 deletion, or 1 adjacent transposition.
pub(crate) fn is_damerau_levenshtein_1(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let la = ab.len();
    let lb = bb.len();

    if la.abs_diff(lb) > 1 || ab == bb {
        return false;
    }

    if la == lb {
        let mut i = 0;
        while i < la && ab[i] == bb[i] {
            i += 1;
        }
        // Substitution at i
        if ab[i + 1..] == bb[i + 1..] {
            return true;
        }
        // Adjacent transposition at i, i + 1
        if i + 1 < la && ab[i] == bb[i + 1] && ab[i + 1] == bb[i] && ab[i + 2..] == bb[i + 2..] {
            return true;
        }
        return false;
    }

    let (short, long) = if la < lb { (ab, bb) } else { (bb, ab) };
    let mut i = 0;
    while i < short.len() && short[i] == long[i] {
        i += 1;
    }
    short[i..] == long[i + 1..]
}

fn embed_facility(
    facility: &Facility,
    linked_providers: &[&NetworkProvider],
    hash_tokens: &[String],
) -> [f32; EMBEDDING_DIM] {
    let mut vec = [0.0f32; EMBEDDING_DIM];

    // 1. Structured clinical, lifestyle, policy, staff, and quality signals -> dims 0..64
    for care in &facility.care {
        match care {
            CareType::MentalHealth => vec[28] += 1.6,
            CareType::SubstanceUse => vec[27] += 1.6,
        }
    }

    for setting in &facility.settings {
        match setting {
            Setting::Outpatient => vec[53] += 2.0,
            Setting::RegularOutpatient => vec[53] += 2.2,
            Setting::IntensiveOutpatient => vec[52] += 2.5,
            Setting::OutpatientDayTreatment => vec[51] += 2.2,
            Setting::OutpatientDetox => {
                vec[24] += 2.0;
                vec[53] += 1.2;
            }
            Setting::OutpatientMedication => {
                vec[25] += 2.2;
                vec[53] += 1.0;
            }
            Setting::PartialHospitalization => vec[51] += 2.4,
            Setting::Residential => vec[50] += 2.2,
            Setting::ShortTermResidential => vec[50] += 2.2,
            Setting::LongTermResidential => vec[50] += 2.2,
            Setting::ResidentialDetox => {
                vec[24] += 2.4;
                vec[50] += 1.6;
            }
            Setting::HospitalInpatient => vec[48] += 2.2,
            Setting::HospitalInpatientTreatment => vec[48] += 2.2,
            Setting::HospitalInpatientDetox => {
                vec[24] += 2.4;
                vec[48] += 2.0;
            }
        }
    }

    for payment in &facility.payments {
        match payment {
            Payment::Medicaid => vec[43] += 2.4,
            Payment::Medicare => {
                vec[44] += 2.4;
                vec[40] += 0.7;
            }
            Payment::PrivateInsurance => vec[46] += 2.2,
            Payment::SelfPay => vec[46] += 1.0,
            Payment::SlidingFee => vec[45] += 2.2,
            Payment::PaymentAssistance => vec[45] += 2.0,
            Payment::NoPayment => vec[45] += 2.5,
            Payment::MilitaryInsurance | Payment::VaFunds => vec[36] += 1.8,
            Payment::TribalFunds => vec[47] += 2.0,
            Payment::StateHealthInsurance
            | Payment::StateMentalHealthFunds
            | Payment::SamhsaFunding
            | Payment::FederalSubstanceUseFunding => vec[43] += 1.4,
            Payment::FederalGrants
            | Payment::MentalHealthBlockGrants
            | Payment::ServiceBlockGrants
            | Payment::FoundationFunds => vec[45] += 1.3,
            Payment::StateCorrectionsFunds => vec[42] += 1.6,
            Payment::StateWelfareFunds
            | Payment::StateEducationFunds
            | Payment::OtherStateFunds
            | Payment::LocalFunds => vec[43] += 0.8,
        }
    }

    for group in &facility.groups {
        match group {
            Group::Adolescents | Group::SeriousEmotionalDisturbance => vec[37] += 2.4,
            Group::YoungAdults => vec[37] += 2.0,
            Group::AdultMen => vec[39] += 2.2,
            Group::AdultWomen => vec[38] += 2.2,
            Group::PregnantPostpartum => vec[38] += 2.5,
            Group::Seniors => vec[40] += 2.4,
            Group::Veterans | Group::ActiveDutyMilitary | Group::MilitaryFamilies => {
                vec[36] += 2.3;
            }
            Group::CriminalJustice => vec[42] += 2.2,
            Group::CoOccurring => {
                vec[28] += 1.8;
                vec[27] += 1.2;
            }
            Group::CoOccurringPain | Group::HivAids | Group::TraumaticBrainInjury => {
                vec[35] += 1.8;
            }
            Group::Trauma | Group::Ptsd | Group::SexualAbuse | Group::IntimatePartnerViolence => {
                vec[34] += 2.2;
            }
            Group::SeriousMentalIllness | Group::FirstEpisodePsychosis => vec[28] += 1.8,
            Group::Dementia => {
                vec[35] += 2.0;
                vec[40] += 1.6;
            }
            Group::EatingDisorders => vec[35] += 2.5,
        }
    }

    let life = &facility.lifestyle;
    for amenity in &life.amenities {
        match amenity {
            Amenity::Pool => vec[5] += 2.5,
            Amenity::HotTub => vec[6] += 2.2,
            Amenity::Sauna => vec[6] += 2.2,
            Amenity::SpaMassage => vec[6] += 2.3,
            Amenity::Gym => vec[7] += 2.3,
            Amenity::RecreationCourts => vec[7] += 1.7,
            Amenity::YogaStudio => vec[8] += 2.3,
            Amenity::PrivateRooms => {
                vec[9] += 2.5;
                vec[60] += 0.9;
            }
            Amenity::SharedRooms => vec[10] += 1.6,
            Amenity::PetFriendly => vec[18] += 2.5,
            Amenity::Laundry => {
                vec[10] += 1.5;
                vec[60] += 0.6;
            }
            Amenity::Wifi => vec[0] += 1.4,
            Amenity::Workspace => vec[0] += 2.0,
            Amenity::OutdoorGrounds => vec[11] += 2.3,
            Amenity::EquineTherapy => vec[12] += 2.5,
            Amenity::ArtMusicStudio => vec[13] += 2.3,
            Amenity::LoungeGameRoom => vec[10] += 1.5,
            Amenity::FamilyVisitation => vec[20] += 2.1,
            Amenity::OffsiteOutings => vec[21] += 2.1,
            Amenity::Transportation | Amenity::HousingAssistance | Amenity::Childcare => {
                vec[23] += 2.1;
                if matches!(amenity, Amenity::HousingAssistance) {
                    vec[61] += 1.2;
                }
            }
        }
    }

    if let Some(food) = life.food {
        match food {
            FoodSituation::ChefPrepared => {
                vec[14] += 2.6;
                vec[15] += 1.0;
            }
            FoodSituation::DietitianCatered => vec[15] += 2.2,
            FoodSituation::Cafeteria => vec[15] += 1.4,
            FoodSituation::SelfCatered => vec[15] += 1.7,
        }
    }

    for diet in &life.dietary {
        match diet {
            DietaryOption::VeganVegetarian => vec[16] += 2.3,
            DietaryOption::GlutenFree => vec[16] += 2.1,
            DietaryOption::AllergyAccommodated => vec[16] += 1.6,
            DietaryOption::Kosher | DietaryOption::Halal => vec[17] += 2.5,
            DietaryOption::SnacksCoffeeBar => vec[15] += 1.4,
        }
    }

    if let Some(elec) = life.electronics {
        match elec {
            ElectronicsPolicy::WorkApproved => {
                vec[0] += 2.6;
                vec[1] += 1.4;
            }
            ElectronicsPolicy::Unrestricted => {
                vec[0] += 2.4;
                vec[1] += 2.0;
            }
            ElectronicsPolicy::Scheduled => {
                vec[1] += 1.8;
                vec[2] += 0.6;
            }
            ElectronicsPolicy::PhonesOnly => vec[1] += 1.9,
            ElectronicsPolicy::Prohibited => vec[2] += 2.4,
        }
    }

    if let Some(smoking) = life.smoking {
        match smoking {
            SmokingPolicy::Permitted => vec[3] += 2.0,
            SmokingPolicy::DesignatedArea => vec[3] += 1.6,
            SmokingPolicy::NotPermitted => vec[4] += 1.8,
        }
    }

    if let Some(vaping) = life.vaping {
        match vaping {
            VapingPolicy::Permitted => vec[3] += 1.8,
            VapingPolicy::DesignatedArea => vec[3] += 1.4,
            VapingPolicy::NotPermitted => vec[4] += 1.5,
        }
    }

    if let Some(vis) = life.visitation {
        match vis {
            VisitationPolicy::Open => vec[20] += 2.4,
            VisitationPolicy::Scheduled => vec[20] += 2.0,
            VisitationPolicy::FamilyProgramOnly => vec[20] += 1.8,
            VisitationPolicy::AfterBlackout => {
                vec[20] += 1.3;
                vec[2] += 1.2;
            }
            VisitationPolicy::Restricted => vec[63] += 1.4,
        }
    }

    if let Some(passes) = life.offsite_passes {
        match passes {
            OffsitePassPolicy::Allowed => vec[21] += 2.4,
            OffsitePassPolicy::Earned => vec[21] += 2.0,
            OffsitePassPolicy::SupervisedOnly => vec[21] += 1.5,
            OffsitePassPolicy::Restricted => vec[63] += 1.0,
        }
    }

    if let Some(mat) = life.mat_policy {
        match mat {
            MatPolicy::FullMat => {
                vec[25] += 2.6;
                vec[24] += 1.2;
            }
            MatPolicy::PartialMat => {
                vec[25] += 2.2;
                vec[24] += 0.9;
            }
            MatPolicy::DetoxTaperOnly => {
                vec[24] += 1.8;
                vec[25] += 1.0;
            }
            MatPolicy::AbstinenceOnly => vec[26] += 2.4,
        }
    }

    if let Some(pet) = life.pet_policy {
        match pet {
            PetPolicy::PetsAllowed => {
                vec[18] += 2.7;
                vec[19] += 1.0;
            }
            PetPolicy::EsaAllowed => {
                vec[18] += 1.7;
                vec[19] += 2.4;
            }
            PetPolicy::ServiceAnimalsOnly => vec[19] += 2.2,
            PetPolicy::NotPermitted => {}
        }
    }

    if let Some(adm) = life.admission_policy {
        match adm {
            AdmissionPolicy::WalkInOrSameDay => vec[49] += 2.6,
            AdmissionPolicy::ScheduledIntake => {}
            AdmissionPolicy::ReferralRequired => vec[42] += 0.9,
        }
    }

    if let Some(OutsideItemsPolicy::AllowedSealed) = life.outside_items {
        vec[22] += 2.3;
    }

    if life.blackout_days.is_some() {
        vec[2] += 1.6;
    }

    if !life.accreditations.is_empty() {
        vec[56] += 2.2 + (life.accreditations.len().min(3) as f32) * 0.3;
    }

    if !life.languages.is_empty() {
        vec[47] += 1.6;
        if life
            .languages
            .iter()
            .any(|l| l.to_ascii_lowercase().contains("spanish"))
        {
            vec[62] += 2.2;
        }
    }

    for lic in &facility.staff_licenses {
        match lic {
            StaffLicense::MdPsychiatrist | StaffLicense::DoPsychiatrist => vec[29] += 2.4,
            StaffLicense::MdAddiction | StaffLicense::DoAddiction => {
                vec[29] += 2.0;
                vec[27] += 1.2;
            }
            StaffLicense::MdPhysician | StaffLicense::DoPhysician => vec[29] += 1.8,
            StaffLicense::Pmhnp | StaffLicense::Np | StaffLicense::Pa => vec[30] += 2.2,
            StaffLicense::PhdPsychologist | StaffLicense::PsydPsychologist => vec[31] += 2.3,
            StaffLicense::Lcsw | StaffLicense::LpcLmhc | StaffLicense::Lmft => vec[32] += 2.0,
            StaffLicense::AddictionCounselor => {
                vec[32] += 1.6;
                vec[27] += 1.2;
            }
            StaffLicense::Rn | StaffLicense::Lpn | StaffLicense::PeerSupport => vec[33] += 2.0,
        }
    }

    for modality in &facility.modalities {
        match modality {
            TherapyModality::TwelveStep => vec[26] += 2.4,
            TherapyModality::Tms
            | TherapyModality::Neurofeedback
            | TherapyModality::Biofeedback => {
                vec[28] += 2.2;
            }
            TherapyModality::Cbt
            | TherapyModality::Dbt
            | TherapyModality::Act
            | TherapyModality::Psychodynamic
            | TherapyModality::MotivationalInterviewing
            | TherapyModality::FamilyTherapy => {
                vec[32] += 2.2;
            }
            TherapyModality::Emdr
            | TherapyModality::SomaticExperiencing
            | TherapyModality::Art
            | TherapyModality::ProlongedExposure
            | TherapyModality::Brainspotting => {
                vec[34] += 2.4;
            }
        }
        if matches!(modality, TherapyModality::Dbt) {
            vec[34] += 1.2;
        }
    }

    if let Some(prof) = &facility.staffing_profile {
        if prof.dedicated_physicians > 0 {
            vec[58] += 2.4;
            vec[29] += 1.0;
        }
        if !prof.network_provider_ids.is_empty()
            || prof.shared_with_facilities > 0
            || prof.visiting_specialists > 0
        {
            vec[59] += 2.0;
        }
    }

    if !facility.state_licenses.is_empty() {
        vec[57] += 2.3;
    }

    if let Some(rev) = &facility.reviews {
        if let Some(eff) = rev.effective_rating() {
            if eff >= 4.0 {
                vec[54] += 2.2;
            } else {
                vec[54] += 1.0;
            }
        }
        if rev.cms_overall_stars.is_some()
            || rev.cms_patient_survey_stars.is_some()
            || rev.cms_facility_id.is_some()
        {
            vec[55] += 2.4;
        }
        for theme in &rev.themes {
            match theme {
                ReviewTheme::FoodPraised => vec[14] += 1.5,
                ReviewTheme::StaffPraised | ReviewTheme::StrongClinicalCare => vec[54] += 1.5,
                ReviewTheme::CleanlinessPraised => {
                    vec[60] += 2.0;
                    vec[54] += 1.0;
                }
                ReviewTheme::DischargeSupportPraised => {
                    vec[61] += 2.2;
                    vec[54] += 1.0;
                }
                ReviewTheme::StrictPhoneEnforcement => {
                    vec[2] += 1.5;
                    vec[63] += 1.2;
                }
                ReviewTheme::StrictVisitation
                | ReviewTheme::FoodConcerns
                | ReviewTheme::StaffConcerns
                | ReviewTheme::CleanlinessConcerns
                | ReviewTheme::BillingConcerns
                | ReviewTheme::SafetyConcerns => vec[63] += 1.6,
            }
        }
    }

    // 2. Positive free-text concept extraction from name, site, notes, review summary, and providers
    add_text_concepts(&facility.name, 0.9, &mut vec);
    if let Some(site) = &facility.site_name {
        add_text_concepts(site, 0.9, &mut vec);
    }
    if let Some(notes) = &life.notes {
        add_text_concepts(notes, 0.85, &mut vec);
    }
    if let Some(rev) = &facility.reviews {
        if let Some(summary) = &rev.summary {
            add_text_concepts(summary, 0.75, &mut vec);
        }
    }
    for prov in linked_providers {
        add_text_concepts(prov.role.short_label(), 0.9, &mut vec);
        if let Some(notes) = &prov.notes {
            add_text_concepts(notes, 0.7, &mut vec);
        }
    }

    // 3. Signed feature-hashed character trigrams & word bigrams -> dims 64..128
    add_hashed_features(hash_tokens, &mut vec);

    normalize_dual_subspace(&mut vec);
    vec
}

fn embed_query_internal(query_text: &str) -> ([f32; EMBEDDING_DIM], bool) {
    let mut vec = [0.0f32; EMBEDDING_DIM];
    add_text_concepts(query_text, 1.0, &mut vec);

    let has_concepts = vec[..CONCEPT_DIM].iter().any(|&v| v > 0.0);

    let hash_tokens: Vec<String> = split_ascii_tokens(query_text)
        .into_iter()
        .filter(|t| t.len() >= 2 && !is_stopword(t))
        .collect();
    add_hashed_features(&hash_tokens, &mut vec);

    normalize_dual_subspace(&mut vec);
    (vec, has_concepts)
}

/// Normalizes the curated concept subspace (`0..64`) and hashed lexical subspace (`64..128`)
/// with balanced weights, then L2-normalizes the full 128-d vector.
fn normalize_dual_subspace(vec: &mut [f32; EMBEDDING_DIM]) {
    let concept_norm = vec[..CONCEPT_DIM].iter().map(|v| v * v).sum::<f32>().sqrt();
    if concept_norm > 1e-6 {
        let scale = CONCEPT_SUBSPACE_WEIGHT / concept_norm;
        for v in &mut vec[..CONCEPT_DIM] {
            *v *= scale;
        }
    }

    let hash_norm = vec[CONCEPT_DIM..].iter().map(|v| v * v).sum::<f32>().sqrt();
    if hash_norm > 1e-6 {
        let scale = HASH_SUBSPACE_WEIGHT / hash_norm;
        for v in &mut vec[CONCEPT_DIM..] {
            *v *= scale;
        }
    }

    let total_norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if total_norm > 1e-6 {
        let inv = 1.0 / total_norm;
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

/// Projects character trigrams and word bigrams into `64..128` via signed feature hashing.
fn add_hashed_features(tokens: &[String], vec: &mut [f32; EMBEDDING_DIM]) {
    for token in tokens {
        let bytes = token.as_bytes();
        if bytes.len() >= 3 {
            // Cap per-token trigram count so long URLs or IDs never dominate the vector.
            let limit = bytes.len().saturating_sub(2).min(12);
            for i in 0..limit {
                let h = fnv1a_64_seed(0x9e37_79b9_7f4a_7c15, &bytes[i..i + 3]);
                let bucket = CONCEPT_DIM + (h as usize % HASH_DIM);
                let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
                vec[bucket] += sign * 0.25;
            }
        }
    }

    for pair in tokens.windows(2) {
        let mut h = fnv1a_64_seed(0x517c_c1b7_2722_0a95, pair[0].as_bytes());
        h = fnv1a_step(h, b"|");
        h = fnv1a_step(h, pair[1].as_bytes());
        let bucket = CONCEPT_DIM + (h as usize % HASH_DIM);
        let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
        vec[bucket] += sign * 0.65;
    }
}

/// Extracts curated clinical and lifestyle concept activations from free text with simple
/// negation awareness and multi-word phrase disambiguation.
fn add_text_concepts(text: &str, scale: f32, vec: &mut [f32; EMBEDDING_DIM]) {
    let tokens = split_ascii_tokens(text);
    if tokens.is_empty() {
        return;
    }

    let mut consumed = vec![false; tokens.len()];

    // Pass 1: high-precision two-word phrases
    for i in 0..tokens.len().saturating_sub(1) {
        let a = tokens[i].as_str();
        let b = tokens[i + 1].as_str();
        let negated = is_negated(&tokens, i);

        match (a, b) {
            ("remote", "work") | ("work", "remotely") | ("executive", "desk") => {
                if !negated {
                    vec[0] += 2.6 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("phone", "free")
            | ("no", "phone")
            | ("no", "phones")
            | ("no", "laptop")
            | ("no", "laptops")
            | ("digital", "detox") => {
                vec[2] += 2.4 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("smoke", "free") | ("vape", "free") | ("no", "smoking") | ("no", "vaping") => {
                vec[4] += 2.0 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("hot", "tub") | ("cold", "plunge") | ("steam", "room") => {
                if !negated {
                    vec[6] += 2.4 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("private", "room") | ("private", "rooms") | ("single", "room") => {
                if !negated {
                    vec[9] += 2.5 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("private", "chef")
            | ("gourmet", "meals")
            | ("chef", "prepared")
            | ("fine", "dining") => {
                if !negated {
                    vec[14] += 2.7 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("gluten", "free") | ("plant", "based") | ("dairy", "free") => {
                if !negated {
                    vec[16] += 2.3 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("no", "pet") | ("no", "pets") | ("no", "dogs") => {
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("pet", "friendly") | ("pets", "allowed") | ("bring", "dog") | ("bring", "pet") => {
                if !negated {
                    vec[18] += 2.6 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("service", "animal")
            | ("service", "animals")
            | ("service", "dog")
            | ("emotional", "support") => {
                if !negated {
                    vec[19] += 2.5 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("family", "visit")
            | ("family", "visitation")
            | ("visiting", "hours")
            | ("family", "weekend") => {
                if !negated {
                    vec[20] += 2.3 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("weekend", "pass")
            | ("weekend", "passes")
            | ("day", "pass")
            | ("day", "passes")
            | ("offsite", "pass")
            | ("off", "site") => {
                if !negated {
                    vec[21] += 2.3 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("care", "package") | ("care", "packages") | ("outside", "food") => {
                if !negated {
                    vec[22] += 2.2 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("sober", "living") | ("housing", "assistance") => {
                if !negated {
                    vec[23] += 2.2 * scale;
                    vec[61] += 1.2 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("medication", "assisted") | ("opioid", "withdrawal") => {
                if !negated {
                    vec[24] += 2.2 * scale;
                    vec[25] += 2.2 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("mental", "health") | ("behavioral", "health") => {
                vec[28] += 1.8 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("substance", "use") | ("substance", "abuse") | ("drug", "rehab") => {
                vec[27] += 1.8 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("dual", "diagnosis") | ("co", "occurring") => {
                vec[28] += 1.9 * scale;
                vec[27] += 1.5 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("nurse", "practitioner") | ("physician", "assistant") => {
                vec[30] += 2.3 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("social", "worker") => {
                vec[32] += 2.1 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("peer", "support") | ("recovery", "coach") => {
                vec[33] += 2.1 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("eating", "disorder") | ("eating", "disorders") => {
                vec[35] += 2.5 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("young", "adult") | ("young", "adults") => {
                vec[37] += 2.1 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("older", "adult") | ("older", "adults") => {
                vec[40] += 2.2 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("sliding", "scale")
            | ("sliding", "fee")
            | ("no", "cost")
            | ("payment", "assistance") => {
                vec[45] += 2.4 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("private", "insurance") | ("self", "pay") | ("in", "network") => {
                vec[46] += 2.3 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("same", "day") | ("walk", "in") => {
                if !negated {
                    vec[49] += 2.6 * scale;
                }
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("partial", "hospitalization") | ("day", "treatment") | ("day", "program") => {
                vec[51] += 2.4 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("intensive", "outpatient") => {
                vec[52] += 2.5 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("joint", "commission") | ("gold", "seal") => {
                vec[56] += 2.5 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("care", "compare") => {
                vec[55] += 2.4 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            ("top", "rated") | ("highly", "rated") | ("best", "rated") => {
                vec[54] += 2.2 * scale;
                consumed[i] = true;
                consumed[i + 1] = true;
            }
            _ => {}
        }
    }

    // Pass 2: single-token curated semantic concepts
    for (i, tok) in tokens.iter().enumerate() {
        if consumed[i] {
            continue;
        }
        let negated = is_negated(&tokens, i);
        let stem = stem_ascii(tok);
        map_single_token_concept(tok.as_str(), stem.as_str(), negated, scale, vec);
    }
}

fn is_negated(tokens: &[String], idx: usize) -> bool {
    let start = idx.saturating_sub(2);
    tokens[start..idx].iter().any(|t| {
        matches!(
            t.as_str(),
            "no" | "not" | "without" | "never" | "prohibited" | "banned" | "non" | "none"
        )
    })
}

fn map_single_token_concept(
    tok: &str,
    stem: &str,
    negated: bool,
    scale: f32,
    vec: &mut [f32; EMBEDDING_DIM],
) {
    match (tok, stem) {
        // Devices & work
        (
            "laptop" | "laptops" | "computer" | "computers" | "macbook" | "ipad" | "tablet"
            | "workspace" | "wifi" | "internet" | "executive" | "zoom" | "email" | "remote"
            | "unrestricted",
            _,
        )
        | (_, "laptop" | "comput" | "workspac" | "execut") => {
            if negated {
                vec[2] += 2.0 * scale;
            } else {
                vec[0] += 2.3 * scale;
            }
        }
        ("work" | "working" | "desk", _) => {
            if !negated {
                vec[0] += 1.6 * scale;
            }
        }
        (
            "phone" | "phones" | "cellphone" | "cellphones" | "smartphone" | "iphone" | "device"
            | "devices" | "electronics" | "electronic" | "cell",
            _,
        ) => {
            if negated {
                vec[2] += 2.2 * scale;
            } else {
                vec[1] += 2.0 * scale;
                vec[0] += 0.9 * scale;
            }
        }
        ("blackout" | "phonefree" | "unplugged" | "confiscated" | "prohibited", _) => {
            vec[2] += 2.3 * scale;
        }
        // Smoking / vaping
        (
            "smoking" | "smoke" | "cigarette" | "cigarettes" | "tobacco" | "vape" | "vaping"
            | "nicotine" | "ecig",
            _,
        ) => {
            if negated {
                vec[4] += 1.8 * scale;
            } else {
                vec[3] += 2.0 * scale;
            }
        }
        ("smokefree" | "vapefree" | "nonsmoking", _) => vec[4] += 2.0 * scale,

        // Water, spa, fitness, yoga, rooms, outdoors, equine, art
        ("pool" | "pools" | "swim" | "swimming" | "aquatic", _) => {
            if !negated {
                vec[5] += 2.4 * scale;
            }
        }
        (
            "hottub" | "jacuzzi" | "sauna" | "saunas" | "spa" | "massage" | "acupuncture"
            | "wellness" | "luxury" | "resort" | "upscale" | "boutique",
            _,
        ) => {
            if !negated {
                vec[6] += 2.2 * scale;
            }
        }
        (
            "gym" | "fitness" | "workout" | "exercise" | "weights" | "trainer" | "basketball"
            | "tennis" | "pickleball" | "volleyball" | "courts",
            _,
        ) => {
            if !negated {
                vec[7] += 2.2 * scale;
            }
        }
        (
            "yoga" | "meditation" | "mindfulness" | "breathwork" | "holistic" | "pilates"
            | "spiritual" | "chaplain",
            _,
        ) => {
            if !negated {
                vec[8] += 2.2 * scale;
            }
        }
        ("suite" | "suites" | "bedroom" | "solo", _) => {
            if !negated {
                vec[9] += 2.0 * scale;
            }
        }
        ("laundry" | "washer" | "dryer" | "lounge" | "billiards" | "roommate", _) => {
            vec[10] += 1.8 * scale;
        }
        (
            "outdoor" | "outdoors" | "nature" | "trail" | "trails" | "hiking" | "mountain"
            | "mountains" | "beach" | "ocean" | "garden" | "wilderness" | "ranch" | "scenic"
            | "courtyard" | "adventure",
            _,
        ) => {
            vec[11] += 2.1 * scale;
        }
        ("equine" | "horse" | "horses" | "riding" | "barn", _) => {
            vec[12] += 2.4 * scale;
        }
        ("art" | "music" | "painting" | "studio" | "guitar" | "pottery" | "expressive", _) => {
            vec[13] += 2.1 * scale;
        }

        // Food & dietary
        ("chef" | "chefs" | "gourmet" | "culinary" | "organic" | "delicious", _) => {
            if !negated {
                vec[14] += 2.5 * scale;
            }
        }
        (
            "food" | "meal" | "meals" | "dining" | "kitchen" | "dietitian" | "nutrition"
            | "nutritionist" | "catered" | "cafeteria" | "snacks" | "coffee" | "cooking",
            _,
        ) => {
            vec[15] += 1.8 * scale;
            if matches!(tok, "food" | "meals" | "dining") {
                vec[14] += 0.9 * scale;
            }
        }
        (
            "vegan" | "vegetarian" | "plantbased" | "gluten" | "glutenfree" | "celiac" | "allergy"
            | "allergies" | "dietary",
            _,
        ) => {
            vec[16] += 2.3 * scale;
        }
        ("kosher" | "halal" | "glatt", _) => {
            vec[17] += 2.5 * scale;
        }

        // Pets & service animals
        (
            "pet" | "pets" | "dog" | "dogs" | "puppy" | "cat" | "cats" | "kitten" | "animal"
            | "animals" | "petfriendly",
            _,
        ) => {
            if !negated {
                vec[18] += 2.6 * scale;
                vec[19] += 0.8 * scale;
            }
        }
        ("esa" | "ada", _) => {
            if !negated {
                vec[19] += 2.3 * scale;
            }
        }

        // Family, visits, passes, care packages, support
        (
            "family" | "families" | "visit" | "visits" | "visitation" | "visitor" | "visitors"
            | "spouse" | "partner" | "couples" | "guests",
            _,
        ) => {
            if !negated {
                vec[20] += 2.1 * scale;
            }
        }
        ("pass" | "passes" | "offsite" | "outing" | "outings" | "excursion" | "furlough", _) => {
            if !negated {
                vec[21] += 2.1 * scale;
            }
        }
        ("package" | "packages" | "sealed" | "mail" | "delivery", _) => {
            if !negated {
                vec[22] += 2.0 * scale;
            }
        }
        (
            "transportation" | "transport" | "shuttle" | "housing" | "homeless" | "shelter"
            | "childcare" | "daycare",
            _,
        ) => {
            vec[23] += 2.1 * scale;
        }

        // Detox, MAT, abstinence, addiction, mental health
        (
            "detox" | "detoxification" | "withdrawal" | "taper" | "benzo" | "benzodiazepine"
            | "stabilization",
            _,
        ) => {
            vec[24] += 2.4 * scale;
        }
        ("opioid" | "opioids" | "opiate" | "opiates" | "heroin" | "fentanyl", _) => {
            vec[24] += 1.9 * scale;
            vec[25] += 2.1 * scale;
            vec[27] += 1.2 * scale;
        }
        (
            "mat" | "suboxone" | "buprenorphine" | "subutex" | "sublocade" | "methadone"
            | "vivitrol" | "naltrexone" | "naloxone" | "narcan" | "moud",
            _,
        ) => {
            vec[25] += 2.6 * scale;
        }
        ("medication" | "medications" | "meds", _) => {
            vec[25] += 2.0 * scale;
            vec[29] += 0.8 * scale;
        }
        ("abstinence" | "12step" | "aa" | "na" | "drugfree" | "nonmat", _) => {
            vec[26] += 2.3 * scale;
        }
        (
            "addiction" | "alcohol" | "alcoholism" | "rehab" | "recovery" | "substance" | "cocaine"
            | "meth" | "methamphetamine" | "stimulant" | "cannabis" | "sobriety",
            _,
        ) => {
            vec[27] += 1.9 * scale;
        }
        (
            "depression" | "anxiety" | "bipolar" | "schizophrenia" | "psychosis" | "ocd"
            | "borderline" | "bpd" | "cooccurring" | "psychiatric" | "mood" | "panic" | "mental",
            _,
        ) => {
            vec[28] += 2.0 * scale;
        }

        // Clinical staff & modalities
        (
            "psychiatrist" | "psychiatrists" | "psychiatry" | "doctor" | "doctors" | "physician"
            | "physicians" | "md" | "do" | "attending" | "prescriber",
            _,
        ) => {
            vec[29] += 2.3 * scale;
        }
        ("pmhnp" | "np" | "aprn" | "pa" | "pac", _) => {
            vec[30] += 2.3 * scale;
        }
        ("psychologist" | "psychologists" | "psychology" | "phd" | "psyd" | "neuropsych", _) => {
            vec[31] += 2.3 * scale;
        }
        (
            "therapist" | "therapists" | "therapy" | "counselor" | "counselors" | "counseling"
            | "lcsw" | "lpc" | "lmhc" | "lmft" | "psychotherapy" | "cbt" | "dbt" | "act" | "ladc"
            | "cadc",
            _,
        ) => {
            vec[32] += 2.1 * scale;
            if matches!(tok, "dbt" | "cbt") {
                vec[34] += 1.0 * scale;
            }
        }
        ("nurse" | "nurses" | "nursing" | "rn" | "lpn" | "lvn" | "peer", _) => {
            vec[33] += 2.0 * scale;
        }
        ("trauma" | "ptsd" | "cptsd" | "emdr" | "somatic" | "abuse" | "ipv" | "survivor", _) => {
            vec[34] += 2.4 * scale;
        }
        (
            "anorexia" | "bulimia" | "binge" | "arfid" | "dementia" | "alzheimer" | "alzheimers"
            | "tbi" | "hiv" | "aids",
            _,
        ) => {
            vec[35] += 2.3 * scale;
        }

        // Populations
        (
            "veteran" | "veterans" | "va" | "military" | "tricare" | "army" | "navy" | "marines"
            | "combat",
            _,
        ) => {
            vec[36] += 2.4 * scale;
        }
        (
            "adolescent" | "adolescents" | "teen" | "teens" | "teenager" | "teenagers" | "youth"
            | "child" | "children" | "pediatric" | "kids" | "college" | "juvenile",
            _,
        ) => {
            vec[37] += 2.3 * scale;
        }
        (
            "women" | "woman" | "female" | "pregnant" | "pregnancy" | "postpartum" | "maternal"
            | "perinatal" | "mother" | "mothers" | "mom",
            _,
        ) => {
            vec[38] += 2.3 * scale;
        }
        ("men" | "mens" | "male" | "fathers", _) => {
            vec[39] += 2.2 * scale;
        }
        ("senior" | "seniors" | "elderly" | "geriatric" | "aging" | "retiree", _) => {
            vec[40] += 2.3 * scale;
        }
        (
            "lgbt" | "lgbtq" | "lgbtqia" | "queer" | "transgender" | "trans" | "nonbinary" | "gay"
            | "lesbian" | "bisexual" | "pride" | "affirming",
            _,
        ) => {
            vec[41] += 2.5 * scale;
        }
        (
            "court" | "justice" | "forensic" | "probation" | "parole" | "dui" | "dwi" | "mandated"
            | "diversion" | "criminal",
            _,
        ) => {
            vec[42] += 2.2 * scale;
        }

        // Payments
        ("medicaid" | "medical" | "ahcccs" | "lowincome", _) => {
            vec[43] += 2.4 * scale;
        }
        ("medicare", _) => {
            vec[44] += 2.4 * scale;
        }
        (
            "sliding" | "free" | "affordable" | "cheap" | "scholarship" | "grant" | "grants"
            | "charity" | "indigent" | "uninsured" | "assistance",
            _,
        ) => {
            vec[45] += 2.2 * scale;
        }
        (
            "insurance" | "ppo" | "hmo" | "aetna" | "cigna" | "bcbs" | "anthem" | "kaiser"
            | "commercial" | "selfpay" | "cash",
            _,
        ) => {
            vec[46] += 2.1 * scale;
        }
        (
            "tribal" | "ihs" | "indigenous" | "native" | "navajo" | "bilingual" | "multilingual"
            | "interpreter" | "asl",
            _,
        ) => {
            vec[47] += 2.2 * scale;
        }
        ("spanish" | "espanol" | "latino" | "hispanic", _) => {
            vec[47] += 1.6 * scale;
            vec[62] += 2.3 * scale;
        }

        // Care levels & intake
        ("hospital" | "inpatient" | "acute" | "emergency" | "locked", _) => {
            vec[48] += 2.2 * scale;
        }
        (
            "crisis" | "urgent" | "immediate" | "today" | "tonight" | "walkin" | "sameday" | "247"
            | "rapid",
            _,
        ) => {
            vec[49] += 2.4 * scale;
        }
        (
            "residential" | "livein" | "inhouse" | "retreat" | "lodge" | "campus" | "30day"
            | "60day" | "90day",
            _,
        ) => {
            vec[50] += 2.2 * scale;
        }
        ("php" | "partial", _) => {
            vec[51] += 2.3 * scale;
        }
        ("iop" | "intensive", _) => {
            vec[52] += 2.3 * scale;
        }
        ("outpatient" | "clinic" | "telehealth" | "telemedicine" | "virtual" | "online", _) => {
            vec[53] += 2.1 * scale;
        }

        // Quality, CMS, accreditations, licensing, staffing model
        (
            "review" | "reviews" | "rated" | "rating" | "ratings" | "stars" | "reputable"
            | "trusted" | "quality",
            _,
        ) => {
            vec[54] += 2.1 * scale;
        }
        ("cms" | "hcahps" | "ipfqr" | "survey" | "restraint" | "seclusion", _) => {
            vec[55] += 2.4 * scale;
        }
        (
            "accredited" | "accreditation" | "jcaho" | "carf" | "legitscript" | "naatp" | "coa"
            | "achc" | "certified" | "verified",
            _,
        )
        | (_, "accredit") => {
            vec[56] += 2.3 * scale;
        }
        (
            "licensed" | "license" | "licensing" | "dhcs" | "cdph" | "cdphe" | "azdhs" | "oasas"
            | "dshs" | "hhsc" | "inspected" | "beds",
            _,
        ) => {
            vec[57] += 2.2 * scale;
        }
        ("dedicated" | "onsite" | "fulltime", _) => {
            vec[58] += 2.2 * scale;
        }
        ("shared" | "visiting" | "rotating" | "network" | "contracted", _) => {
            vec[59] += 2.0 * scale;
        }
        (
            "clean" | "cleanliness" | "hygiene" | "modern" | "comfortable" | "cozy" | "quiet"
            | "peaceful",
            _,
        ) => {
            vec[60] += 2.0 * scale;
        }
        ("aftercare" | "discharge" | "alumni" | "transition" | "followup", _) => {
            vec[61] += 2.2 * scale;
        }
        ("billing" | "caution" | "strict" | "concern" | "concerns" | "complaints", _) => {
            vec[63] += 1.9 * scale;
        }
        _ => {}
    }
}

#[inline]
fn fnv1a_64_seed(seed: u64, bytes: &[u8]) -> u64 {
    fnv1a_step(seed, bytes)
}

#[inline]
fn fnv1a_step(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Address, Coordinates, FacilityLifestyle, FacilityReviews};
    use crate::search::{search_catalog_indexed, RecoveryQuery, RecoverySort, DEFAULT_RADIUS_KM};

    fn make_facility(name: &str, city: &str, zip: &str) -> Facility {
        Facility {
            id: None,
            name: name.to_string(),
            site_name: None,
            address: Address {
                street: Some("100 Main St".to_string()),
                street2: None,
                city: city.to_string(),
                state: "CO".to_string(),
                zip: zip.to_string(),
            },
            phone: None,
            website: None,
            location: Some(Coordinates {
                lat: 39.7392,
                lng: -104.9903,
            }),
            care: vec![CareType::MentalHealth, CareType::SubstanceUse],
            settings: vec![Setting::Residential],
            payments: vec![Payment::PrivateInsurance],
            groups: Vec::new(),
            lifestyle: FacilityLifestyle::default(),
            staff_licenses: Vec::new(),
            modalities: Vec::new(),
            staffing_profile: None,
            state_licenses: Vec::new(),
            reviews: None,
            enrichment: None,
        }
    }

    #[test]
    fn bm25_field_weights_rank_name_above_city_and_notes() {
        let mut name_match = make_facility("Alpine Creek Recovery", "Denver", "80202");
        name_match.lifestyle.notes = Some("Standard residential care".to_string());

        let mut city_match = make_facility("Sunrise Lodge", "Alpine", "80203");
        city_match.lifestyle.notes = Some("Standard residential care".to_string());

        let mut notes_match = make_facility("Valley Behavioral Center", "Denver", "80204");
        notes_match.lifestyle.notes = Some("Offers alpine views from the courtyard".to_string());

        let catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![notes_match, city_match, name_match],
            staff_network: Vec::new(),
        };
        let index = StateSearchIndex::build(&catalog);

        let res = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "alpine".to_string(),
                search_mode: SearchMode::FullText,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(res.total, 3);
        assert_eq!(res.hits[0].facility.name, "Alpine Creek Recovery");
        assert_eq!(res.hits[1].facility.name, "Sunrise Lodge");
        assert_eq!(res.hits[2].facility.name, "Valley Behavioral Center");
        assert!(res.hits[0].relevance_score.unwrap() > res.hits[1].relevance_score.unwrap());
        assert!(res.hits[1].relevance_score.unwrap() > res.hits[2].relevance_score.unwrap());
        assert!(res.hits[0]
            .match_reasons
            .iter()
            .any(|r| r.contains("Matched:") && r.contains("alpine")));
    }

    #[test]
    fn typo_tolerance_handles_damerau_levenshtein_1_edits() {
        assert!(is_damerau_levenshtein_1("pyschiatrist", "psychiatrist"));
        assert!(is_damerau_levenshtein_1("denvr", "denver"));
        assert!(is_damerau_levenshtein_1("scotsdale", "scottsdale"));
        assert!(!is_damerau_levenshtein_1("denver", "boulder"));

        let mut psych_fac = make_facility("Front Range Behavioral", "Denver", "80202");
        psych_fac.staff_licenses = vec![StaffLicense::MdPsychiatrist];

        let mut az_fac = make_facility("Desert Serenity House", "Scottsdale", "85251");
        az_fac.staff_licenses = vec![StaffLicense::Lcsw];

        let catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![psych_fac, az_fac],
            staff_network: Vec::new(),
        };
        let index = StateSearchIndex::build(&catalog);

        let typo_psych = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "pyschiatrist".to_string(),
                search_mode: SearchMode::FullText,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(typo_psych.total, 1);
        assert_eq!(typo_psych.hits[0].facility.name, "Front Range Behavioral");
        assert!(typo_psych.hits[0]
            .match_reasons
            .iter()
            .any(|r| r.starts_with("Close match:")));

        let typo_city = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "denvr".to_string(),
                search_mode: SearchMode::FullText,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(typo_city.total, 1);
        assert_eq!(typo_city.hits[0].facility.name, "Front Range Behavioral");

        let typo_scottsdale = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "scotsdale".to_string(),
                search_mode: SearchMode::Hybrid,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(typo_scottsdale.total, 1);
        assert_eq!(
            typo_scottsdale.hits[0].facility.name,
            "Desert Serenity House"
        );
    }

    #[test]
    fn natural_language_semantic_vector_queries_match_conceptually() {
        // Note: intentionally omit literal words "laptop", "remote", "dog" from Facility A
        // and omit "opioid", "withdrawal", "medication" from Facility B's name/notes to prove
        // conceptual semantic matching through the 128-d vector space.
        let mut exec_pet_fac = make_facility("Summit Executive Retreat", "Boulder", "80302");
        exec_pet_fac.lifestyle.electronics = Some(ElectronicsPolicy::WorkApproved);
        exec_pet_fac.lifestyle.pet_policy = Some(PetPolicy::PetsAllowed);
        exec_pet_fac.lifestyle.amenities = vec![
            Amenity::Workspace,
            Amenity::Wifi,
            Amenity::PetFriendly,
            Amenity::PrivateRooms,
        ];

        let mut detox_chef_fac = make_facility("Pacific Coast Wellness", "Malibu", "90265");
        detox_chef_fac.settings = vec![Setting::ResidentialDetox, Setting::Residential];
        detox_chef_fac.lifestyle.mat_policy = Some(MatPolicy::FullMat);
        detox_chef_fac.lifestyle.food = Some(FoodSituation::ChefPrepared);
        detox_chef_fac.lifestyle.electronics = Some(ElectronicsPolicy::Prohibited);
        detox_chef_fac.lifestyle.pet_policy = Some(PetPolicy::NotPermitted);

        let mut basic_clinic = make_facility("Metro Outpatient Clinic", "Denver", "80205");
        basic_clinic.settings = vec![Setting::Outpatient];
        basic_clinic.lifestyle.electronics = Some(ElectronicsPolicy::Prohibited);
        basic_clinic.lifestyle.pet_policy = Some(PetPolicy::NotPermitted);

        let catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![basic_clinic, detox_chef_fac, exec_pet_fac],
            staff_network: Vec::new(),
        };
        let index = StateSearchIndex::build(&catalog);

        // Verify all 128-d vectors are L2-normalized.
        for i in 0..catalog.facilities.len() {
            let v = index.facility_vector(i).expect("vector exists");
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((norm - 1.0).abs() < 1e-4, "expected unit norm, got {norm}");
        }

        let laptop_dog = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "can I keep my laptop for remote work and bring my dog".to_string(),
                search_mode: SearchMode::Semantic,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert!(laptop_dog.total >= 1);
        assert_eq!(laptop_dog.hits[0].facility.name, "Summit Executive Retreat");
        assert!(laptop_dog.hits[0]
            .match_reasons
            .iter()
            .any(|r| r.starts_with("Semantic:")));

        let opioid_chef = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "opioid withdrawal medication with private chef".to_string(),
                search_mode: SearchMode::Semantic,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert!(opioid_chef.total >= 1);
        assert_eq!(opioid_chef.hits[0].facility.name, "Pacific Coast Wellness");
        assert!(opioid_chef.hits[0]
            .match_reasons
            .iter()
            .any(|r| r.starts_with("Semantic:")));
    }

    #[test]
    fn hybrid_rrf_gibberish_guard_and_structured_filters_compose() {
        let mut fac_both = make_facility("Suboxone Detox Resort", "Boulder", "80302");
        fac_both.settings = vec![Setting::ResidentialDetox];
        fac_both.payments = vec![Payment::Medicaid, Payment::PrivateInsurance];
        fac_both.lifestyle.mat_policy = Some(MatPolicy::FullMat);
        fac_both.lifestyle.food = Some(FoodSituation::ChefPrepared);
        fac_both.reviews = Some(FacilityReviews {
            rating: Some(4.9),
            review_count: Some(90),
            ..FacilityReviews::default()
        });

        let mut fac_text_only = make_facility("Suboxone Clinic", "Denver", "80202");
        fac_text_only.settings = vec![Setting::Outpatient];
        fac_text_only.payments = vec![Payment::SelfPay];
        fac_text_only.reviews = Some(FacilityReviews {
            rating: Some(4.1),
            review_count: Some(15),
            ..FacilityReviews::default()
        });

        let catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![fac_text_only, fac_both],
            staff_network: Vec::new(),
        };
        let index = StateSearchIndex::build(&catalog);

        // Hybrid RRF ranks the facility matching both BM25 + semantic concepts first.
        let hybrid = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "suboxone opioid detox with chef".to_string(),
                search_mode: SearchMode::Hybrid,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(hybrid.total, 2);
        assert_eq!(hybrid.hits[0].facility.name, "Suboxone Detox Resort");
        assert!(hybrid.hits[0].match_reasons.len() <= 3);

        // Structured filter (Medicaid + FullMat) narrows results cleanly.
        let filtered = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "suboxone".to_string(),
                search_mode: SearchMode::Hybrid,
                payments: vec![Payment::Medicaid],
                mat_policy: vec![MatPolicy::FullMat],
                only_with_reviews: true,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.hits[0].facility.name, "Suboxone Detox Resort");

        // Gibberish queries must return 0 hits across all modes (no cosine noise).
        for gibberish in ["zxqvbnm plmokn", "qqqwwwzzxx", "xkcdjfghpq"] {
            for mode in SearchMode::ALL {
                let res = search_catalog_indexed(
                    &catalog,
                    &index,
                    &RecoveryQuery {
                        text: gibberish.to_string(),
                        search_mode: *mode,
                        sort: RecoverySort::Relevance,
                        ..RecoveryQuery::default()
                    },
                );
                assert_eq!(
                    res.total, 0,
                    "expected 0 hits for gibberish '{gibberish}' in mode {mode:?}, got {}",
                    res.total
                );
            }
        }
    }

    #[test]
    fn real_california_shard_builds_and_searches_fast_with_zero_gibberish_noise() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../public/recovery/CA.json");
        let raw = std::fs::read_to_string(&path).expect("read CA.json shard");
        let catalog: StateCatalog = serde_json::from_str(&raw).expect("parse CA.json shard");
        assert!(
            catalog.facilities.len() >= 1500,
            "expected large CA shard, got {}",
            catalog.facilities.len()
        );

        let t_build = std::time::Instant::now();
        let index = StateSearchIndex::build(&catalog);
        let build_ms = t_build.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(index.facility_count(), catalog.facilities.len());
        assert!(index.vocabulary_size() > 1000);

        let t_query = std::time::Instant::now();
        let nl = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "can I keep my laptop for remote work and bring my dog".to_string(),
                search_mode: SearchMode::Hybrid,
                sort: RecoverySort::Relevance,
                radius_km: DEFAULT_RADIUS_KM,
                ..RecoveryQuery::default()
            },
        );
        let query_ms = t_query.elapsed().as_secs_f64() * 1000.0;
        assert!(
            nl.total > 0,
            "natural-language query should find CA matches"
        );
        assert!(!nl.hits[0].match_reasons.is_empty());

        let opioid_chef = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "opioid withdrawal medication with private chef".to_string(),
                search_mode: SearchMode::Hybrid,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert!(opioid_chef.total > 0);

        let typo = search_catalog_indexed(
            &catalog,
            &index,
            &RecoveryQuery {
                text: "pyschiatrist".to_string(),
                search_mode: SearchMode::FullText,
                sort: RecoverySort::Relevance,
                ..RecoveryQuery::default()
            },
        );
        assert!(
            typo.total > 0,
            "typo 'pyschiatrist' should match CA facilities"
        );

        // Gibberish must return 0 hits even across 1,698 facilities!
        for gibberish in ["zxqvbnm plmokn", "qqqwwwzzxx", "vbnmkljhgp"] {
            for mode in SearchMode::ALL {
                let res = search_catalog_indexed(
                    &catalog,
                    &index,
                    &RecoveryQuery {
                        text: gibberish.to_string(),
                        search_mode: *mode,
                        sort: RecoverySort::Relevance,
                        ..RecoveryQuery::default()
                    },
                );
                assert_eq!(
                    res.total, 0,
                    "CA gibberish '{gibberish}' in {mode:?} returned {} hits",
                    res.total
                );
            }
        }

        // Keep timing generous for debug/CI runners while confirming sub-second responsiveness.
        assert!(
            build_ms < 2000.0,
            "CA.json index build too slow: {build_ms:.1} ms"
        );
        assert!(
            query_ms < 250.0,
            "CA.json hybrid query too slow: {query_ms:.1} ms"
        );
        eprintln!(
            "CA.json ({} facilities, {} vocab terms): build={build_ms:.2}ms, hybrid_query={query_ms:.2}ms, nl_hits={}, top='{}'",
            catalog.facilities.len(),
            index.vocabulary_size(),
            nl.total,
            nl.hits[0].facility.name
        );
    }
}
