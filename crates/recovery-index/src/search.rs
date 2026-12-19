//! Pure, deterministic filtering, hybrid full-text + vector relevance ranking, distance sorting,
//! facet discovery, and pagination over a [`StateCatalog`].

use crate::hybrid_search::{SearchMode, StateSearchIndex};
use crate::schema::{
    Accreditation, AdmissionPolicy, Amenity, CareType, Coordinates, DietaryOption,
    ElectronicsPolicy, Facility, FoodSituation, MatPolicy, OffsitePassPolicy, OutsideItemsPolicy,
    Payment, PetPolicy, Setting, SmokingPolicy, StaffLicense, StateCatalog, TherapyModality,
    VapingPolicy, VisitationPolicy,
};

/// Number of facility cards shown per page.
pub const PAGE_SIZE: usize = 12;

/// Minimum and maximum search radii in kilometres.
pub const MIN_RADIUS_KM: u16 = 1;
pub const MAX_RADIUS_KM: u16 = 500;
pub const DEFAULT_RADIUS_KM: u16 = 80; // ~50 miles

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecoverySort {
    #[default]
    Name,
    Relevance,
    Distance,
    HighestRated,
}

impl RecoverySort {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Relevance => "relevance",
            Self::Distance => "distance",
            Self::HighestRated => "rating",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim() {
            "name" => Some(Self::Name),
            "relevance" => Some(Self::Relevance),
            "distance" => Some(Self::Distance),
            "rating" => Some(Self::HighestRated),
            _ => None,
        }
    }
}

/// How multi-select license filters combine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StaffMatchMode {
    /// Facility has at least one of the chosen licenses (e.g. MD Psychiatrist OR DO Psychiatrist).
    #[default]
    Any,
    /// Facility has every chosen license (e.g. MD Psychiatrist AND LCSW).
    All,
}

impl StaffMatchMode {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::All => "all",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim() {
            "any" => Some(Self::Any),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecoveryQuery {
    pub text: String,
    pub search_mode: SearchMode,
    pub care: Vec<CareType>,
    pub settings: Vec<Setting>,
    pub payments: Vec<Payment>,
    /// Non-care amenities required (AND semantics: facility must have all selected amenities).
    pub amenities: Vec<Amenity>,
    /// Accepted food situations (OR semantics: facility matches any selected).
    pub food: Vec<FoodSituation>,
    /// Required dietary accommodations (AND semantics: facility must offer all selected).
    pub dietary: Vec<DietaryOption>,
    /// Accepted electronic device policies (OR semantics: facility matches any selected).
    pub electronics: Vec<ElectronicsPolicy>,
    /// Accepted smoking policies (OR semantics).
    pub smoking: Vec<SmokingPolicy>,
    /// Accepted vaping policies (OR semantics).
    pub vaping: Vec<VapingPolicy>,
    /// Accepted visitation policies (OR semantics).
    pub visitation: Vec<VisitationPolicy>,
    /// Accepted off-site pass / leave policies (OR semantics).
    pub offsite_passes: Vec<OffsitePassPolicy>,
    /// Accepted MAT / medication policies (OR semantics).
    pub mat_policy: Vec<MatPolicy>,
    /// Accepted pet / service animal policies (OR semantics).
    pub pet_policy: Vec<PetPolicy>,
    /// Accepted admission / intake policies (OR semantics).
    pub admission_policy: Vec<AdmissionPolicy>,
    /// Accepted outside food / care package policies (OR semantics).
    pub outside_items: Vec<OutsideItemsPolicy>,
    /// Required external accreditations (AND semantics).
    pub accreditations: Vec<Accreditation>,
    /// Desired clinical staff license types (strictly distinct: MD != DO, Psychiatrist != NP).
    pub staff_licenses: Vec<StaffLicense>,
    /// Required therapy modalities (AND semantics: facility must offer all selected).
    pub modalities: Vec<TherapyModality>,
    /// Whether `staff_licenses` requires any match or all matches.
    pub staff_match_mode: StaffMatchMode,
    /// When true, require at least one dedicated (single-site, non-shared) MD/DO physician.
    pub only_dedicated_physician: bool,
    /// When true, restrict to facilities linked into the shared/visiting staff network.
    pub only_shared_network: bool,
    /// Optional provider ID from `StateCatalog::staff_network`: show all facilities served by that provider.
    pub provider_id: Option<String>,
    /// When true, restrict results to facilities matched to an official state licensing record.
    pub only_state_licensed: bool,
    /// When true, restrict results to facilities with CMS Care Compare ratings or public reviews.
    pub only_with_reviews: bool,
    /// When true, restrict results to facilities with enriched amenities or staff license data.
    pub only_enriched: bool,
    pub origin: Option<Coordinates>,
    pub radius_km: u16,
    pub sort: RecoverySort,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecoveryHit {
    pub facility: Facility,
    pub distance_km: Option<f64>,
    pub relevance_score: Option<f32>,
    pub match_reasons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecoveryResults {
    pub hits: Vec<RecoveryHit>,
    pub total: usize,
    pub page: usize,
    pub page_count: usize,
}

/// Distinct filter facets actually present in a loaded [`StateCatalog`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferedFacets {
    pub settings: Vec<Setting>,
    pub payments: Vec<Payment>,
    pub amenities: Vec<Amenity>,
    pub food: Vec<FoodSituation>,
    pub dietary: Vec<DietaryOption>,
    pub electronics: Vec<ElectronicsPolicy>,
    pub smoking: Vec<SmokingPolicy>,
    pub vaping: Vec<VapingPolicy>,
    pub visitation: Vec<VisitationPolicy>,
    pub offsite_passes: Vec<OffsitePassPolicy>,
    pub mat_policy: Vec<MatPolicy>,
    pub pet_policy: Vec<PetPolicy>,
    pub admission_policy: Vec<AdmissionPolicy>,
    pub outside_items: Vec<OutsideItemsPolicy>,
    pub accreditations: Vec<Accreditation>,
    pub staff_licenses: Vec<StaffLicense>,
    pub modalities: Vec<TherapyModality>,
    pub enriched_count: usize,
    pub dedicated_physician_count: usize,
    pub shared_network_facility_count: usize,
    pub network_provider_count: usize,
    pub state_licensed_count: usize,
    pub reviews_count: usize,
}

impl OfferedFacets {
    pub fn from_catalog(catalog: &StateCatalog) -> Self {
        let mut out = Self {
            network_provider_count: catalog.staff_network.len(),
            ..Self::default()
        };
        for f in &catalog.facilities {
            if f.is_enriched() {
                out.enriched_count += 1;
            }
            if !f.state_licenses.is_empty() {
                out.state_licensed_count += 1;
            }
            if f.reviews.as_ref().is_some_and(|r| !r.is_empty()) {
                out.reviews_count += 1;
            }
            if let Some(profile) = &f.staffing_profile {
                if profile.dedicated_physicians > 0 {
                    out.dedicated_physician_count += 1;
                }
                if !profile.network_provider_ids.is_empty() || profile.shared_with_facilities > 0 {
                    out.shared_network_facility_count += 1;
                }
            }
            for &s in &f.settings {
                insert_sorted_unique(&mut out.settings, s);
            }
            for &p in &f.payments {
                insert_sorted_unique(&mut out.payments, p);
            }
            for &a in &f.lifestyle.amenities {
                insert_sorted_unique(&mut out.amenities, a);
            }
            if let Some(food) = f.lifestyle.food {
                insert_sorted_unique(&mut out.food, food);
            }
            for &d in &f.lifestyle.dietary {
                insert_sorted_unique(&mut out.dietary, d);
            }
            if let Some(elec) = f.lifestyle.electronics {
                insert_sorted_unique(&mut out.electronics, elec);
            }
            if let Some(smoking) = f.lifestyle.smoking {
                insert_sorted_unique(&mut out.smoking, smoking);
            }
            if let Some(vaping) = f.lifestyle.vaping {
                insert_sorted_unique(&mut out.vaping, vaping);
            }
            if let Some(v) = f.lifestyle.visitation {
                insert_sorted_unique(&mut out.visitation, v);
            }
            if let Some(v) = f.lifestyle.offsite_passes {
                insert_sorted_unique(&mut out.offsite_passes, v);
            }
            if let Some(v) = f.lifestyle.mat_policy {
                insert_sorted_unique(&mut out.mat_policy, v);
            }
            if let Some(v) = f.lifestyle.pet_policy {
                insert_sorted_unique(&mut out.pet_policy, v);
            }
            if let Some(v) = f.lifestyle.admission_policy {
                insert_sorted_unique(&mut out.admission_policy, v);
            }
            if let Some(v) = f.lifestyle.outside_items {
                insert_sorted_unique(&mut out.outside_items, v);
            }
            for &acc in &f.lifestyle.accreditations {
                insert_sorted_unique(&mut out.accreditations, acc);
            }
            for &lic in &f.staff_licenses {
                insert_sorted_unique(&mut out.staff_licenses, lic);
            }
            for &modality in &f.modalities {
                insert_sorted_unique(&mut out.modalities, modality);
            }
        }
        out
    }
}

fn insert_sorted_unique<T: Ord>(list: &mut Vec<T>, val: T) {
    if let Err(pos) = list.binary_search(&val) {
        list.insert(pos, val);
    }
}

/// Parses `"lat, lng"` or `"lat lng"` typed by a user.
pub fn parse_coordinates(input: &str) -> Result<Coordinates, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter latitude and longitude, e.g. 39.7392, -104.9903".to_string());
    }
    let parts: Vec<&str> = trimmed
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 2 {
        return Err("Use two numbers separated by a comma, e.g. 39.7392, -104.9903".to_string());
    }
    let lat: f64 = parts[0]
        .parse()
        .map_err(|_| "Latitude must be a number between -90 and 90".to_string())?;
    let lng: f64 = parts[1]
        .parse()
        .map_err(|_| "Longitude must be a number between -180 and 180".to_string())?;
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err("Latitude must be between -90 and 90".to_string());
    }
    if !lng.is_finite() || !(-180.0..=180.0).contains(&lng) {
        return Err("Longitude must be between -180 and 180".to_string());
    }
    Ok(Coordinates { lat, lng })
}

/// Formats distance cleanly in miles and kilometres.
pub fn format_distance(km: f64) -> String {
    let miles = km * 0.621_371;
    if miles < 1.0 {
        format!("< 1 mi ({km:.1} km)")
    } else if miles < 10.0 {
        format!("{miles:.1} mi ({km:.1} km)")
    } else {
        format!("{miles:.0} mi ({km:.0} km)")
    }
}

/// Pure, deterministic filter + hybrid full-text/vector ranking + optional Haversine distance +
/// sort + pagination over one state using a precomputed [`StateSearchIndex`].
pub fn search_catalog_indexed(
    catalog: &StateCatalog,
    index: &StateSearchIndex,
    query: &RecoveryQuery,
) -> RecoveryResults {
    let radius = f64::from(query.radius_km.clamp(MIN_RADIUS_KM, MAX_RADIUS_KM));
    let n = catalog.facilities.len();
    let mut allowed_mask = vec![false; n];
    let mut distances = vec![None; n];

    for (idx, facility) in catalog.facilities.iter().enumerate() {
        if !matches_structured_filters(facility, query) {
            continue;
        }
        match query.origin {
            None => {
                allowed_mask[idx] = true;
            }
            Some(origin) => {
                if let Some(loc) = facility.location {
                    let d = loc.distance_km(origin);
                    if d <= radius {
                        allowed_mask[idx] = true;
                        distances[idx] = Some(d);
                    }
                }
            }
        }
    }

    struct MatchedRow<'a> {
        facility: &'a Facility,
        distance_km: Option<f64>,
        relevance_score: Option<f32>,
        match_reasons: Vec<String>,
    }

    let trimmed_text = query.text.trim();
    let mut matched: Vec<MatchedRow<'_>> = if trimmed_text.is_empty() {
        catalog
            .facilities
            .iter()
            .enumerate()
            .filter_map(|(idx, facility)| {
                allowed_mask[idx].then_some(MatchedRow {
                    facility,
                    distance_km: distances[idx],
                    relevance_score: None,
                    match_reasons: Vec::new(),
                })
            })
            .collect()
    } else {
        let fallback_index;
        let active_index = if index.facility_count() == n {
            index
        } else {
            fallback_index = StateSearchIndex::build(catalog);
            &fallback_index
        };
        active_index
            .score_filtered(trimmed_text, query.search_mode, &allowed_mask)
            .into_iter()
            .map(|scored| MatchedRow {
                facility: &catalog.facilities[scored.doc_idx],
                distance_km: distances[scored.doc_idx],
                relevance_score: Some(scored.score),
                match_reasons: scored.match_reasons,
            })
            .collect()
    };

    let by_name = |a: &MatchedRow<'_>, b: &MatchedRow<'_>| {
        a.facility
            .name
            .to_lowercase()
            .cmp(&b.facility.name.to_lowercase())
            .then_with(|| {
                a.facility
                    .site_name
                    .as_deref()
                    .map(str::to_lowercase)
                    .cmp(&b.facility.site_name.as_deref().map(str::to_lowercase))
            })
    };

    let by_rating_then_name = |a: &MatchedRow<'_>, b: &MatchedRow<'_>| {
        let ra = a
            .facility
            .reviews
            .as_ref()
            .and_then(|r| r.effective_rating());
        let rb = b
            .facility
            .reviews
            .as_ref()
            .and_then(|r| r.effective_rating());
        match (ra, rb) {
            (Some(x), Some(y)) => y.total_cmp(&x).then_with(|| {
                let ca = a
                    .facility
                    .reviews
                    .as_ref()
                    .and_then(|r| r.review_count.or(r.cms_survey_count))
                    .unwrap_or(0);
                let cb = b
                    .facility
                    .reviews
                    .as_ref()
                    .and_then(|r| r.review_count.or(r.cms_survey_count))
                    .unwrap_or(0);
                cb.cmp(&ca).then_with(|| by_name(a, b))
            }),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => by_name(a, b),
        }
    };

    match query.sort {
        RecoverySort::Relevance => {
            matched.sort_by(|a, b| match (a.relevance_score, b.relevance_score) {
                (Some(sa), Some(sb)) => sb.total_cmp(&sa).then_with(|| by_rating_then_name(a, b)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => by_rating_then_name(a, b),
            });
        }
        RecoverySort::Distance if query.origin.is_some() => {
            matched.sort_by(|a, b| match (a.distance_km, b.distance_km) {
                (Some(da), Some(db)) => da.total_cmp(&db).then_with(|| by_name(a, b)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => by_name(a, b),
            });
        }
        RecoverySort::HighestRated => {
            matched.sort_by(by_rating_then_name);
        }
        RecoverySort::Name | RecoverySort::Distance => matched.sort_by(by_name),
    }

    let total = matched.len();
    let page_count = total.div_ceil(PAGE_SIZE);
    let page = if page_count == 0 {
        0
    } else {
        query.page.min(page_count.saturating_sub(1))
    };
    let start = page.saturating_mul(PAGE_SIZE);
    let hits = matched
        .into_iter()
        .skip(start)
        .take(PAGE_SIZE)
        .map(|row| RecoveryHit {
            facility: row.facility.clone(),
            distance_km: row.distance_km,
            relevance_score: row.relevance_score,
            match_reasons: row.match_reasons,
        })
        .collect();

    RecoveryResults {
        hits,
        total,
        page,
        page_count,
    }
}

/// Pure, deterministic filter + optional Haversine distance + sort + pagination over one state.
///
/// Builds a fresh [`StateSearchIndex`] on demand; interactive UI callers should memoize
/// [`StateSearchIndex::build`] once per loaded shard and call [`search_catalog_indexed`].
pub fn search_catalog(catalog: &StateCatalog, query: &RecoveryQuery) -> RecoveryResults {
    if query.text.trim().is_empty() {
        // Avoid building the inverted + vector index when no text query is supplied.
        let empty = StateCatalog {
            state: catalog.state.clone(),
            retrieved: catalog.retrieved.clone(),
            facilities: Vec::new(),
            staff_network: Vec::new(),
        };
        let empty_index = StateSearchIndex::build(&empty);
        return search_catalog_indexed(catalog, &empty_index, query);
    }
    let index = StateSearchIndex::build(catalog);
    search_catalog_indexed(catalog, &index, query)
}

fn matches_structured_filters(f: &Facility, query: &RecoveryQuery) -> bool {
    if query.only_enriched && !f.is_enriched() {
        return false;
    }
    if query.only_state_licensed && f.state_licenses.is_empty() {
        return false;
    }
    if query.only_with_reviews && f.reviews.as_ref().is_none_or(|r| r.is_empty()) {
        return false;
    }
    if !query.care.is_empty() && !query.care.iter().any(|c| f.care.contains(c)) {
        return false;
    }
    if !query.settings.is_empty() && !query.settings.iter().any(|s| f.settings.contains(s)) {
        return false;
    }
    if !query.payments.is_empty() && !query.payments.iter().any(|p| f.payments.contains(p)) {
        return false;
    }
    if !query
        .amenities
        .iter()
        .all(|a| f.lifestyle.amenities.contains(a))
    {
        return false;
    }
    if !query.food.is_empty()
        && !f
            .lifestyle
            .food
            .is_some_and(|food| query.food.contains(&food))
    {
        return false;
    }
    if !query
        .dietary
        .iter()
        .all(|d| f.lifestyle.dietary.contains(d))
    {
        return false;
    }
    if !query.electronics.is_empty()
        && !f
            .lifestyle
            .electronics
            .is_some_and(|pol| query.electronics.contains(&pol))
    {
        return false;
    }
    if !query.smoking.is_empty()
        && !f
            .lifestyle
            .smoking
            .is_some_and(|pol| query.smoking.contains(&pol))
    {
        return false;
    }
    if !query.vaping.is_empty()
        && !f
            .lifestyle
            .vaping
            .is_some_and(|pol| query.vaping.contains(&pol))
    {
        return false;
    }
    if !query.visitation.is_empty()
        && !f
            .lifestyle
            .visitation
            .is_some_and(|pol| query.visitation.contains(&pol))
    {
        return false;
    }
    if !query.offsite_passes.is_empty()
        && !f
            .lifestyle
            .offsite_passes
            .is_some_and(|pol| query.offsite_passes.contains(&pol))
    {
        return false;
    }
    if !query.mat_policy.is_empty()
        && !f
            .lifestyle
            .mat_policy
            .is_some_and(|pol| query.mat_policy.contains(&pol))
    {
        return false;
    }
    if !query.pet_policy.is_empty()
        && !f
            .lifestyle
            .pet_policy
            .is_some_and(|pol| query.pet_policy.contains(&pol))
    {
        return false;
    }
    if !query.admission_policy.is_empty()
        && !f
            .lifestyle
            .admission_policy
            .is_some_and(|pol| query.admission_policy.contains(&pol))
    {
        return false;
    }
    if !query.outside_items.is_empty()
        && !f
            .lifestyle
            .outside_items
            .is_some_and(|pol| query.outside_items.contains(&pol))
    {
        return false;
    }
    if !query
        .accreditations
        .iter()
        .all(|a| f.lifestyle.accreditations.contains(a))
    {
        return false;
    }
    if !matches_staff_licenses(f, &query.staff_licenses, query.staff_match_mode) {
        return false;
    }
    if !query.modalities.iter().all(|m| f.modalities.contains(m)) {
        return false;
    }
    if query.only_dedicated_physician
        && f.staffing_profile
            .as_ref()
            .is_none_or(|p| p.dedicated_physicians == 0)
    {
        return false;
    }
    if query.only_shared_network
        && f.staffing_profile
            .as_ref()
            .is_none_or(|p| p.network_provider_ids.is_empty() && p.shared_with_facilities == 0)
    {
        return false;
    }
    if let Some(pid) = query.provider_id.as_deref() {
        if !f
            .staffing_profile
            .as_ref()
            .is_some_and(|p| p.network_provider_ids.iter().any(|id| id == pid))
        {
            return false;
        }
    }
    true
}

fn matches_staff_licenses(
    facility: &Facility,
    wanted: &[StaffLicense],
    mode: StaffMatchMode,
) -> bool {
    if wanted.is_empty() {
        return true;
    }
    match mode {
        StaffMatchMode::Any => wanted
            .iter()
            .any(|lic| facility.staff_licenses.contains(lic)),
        StaffMatchMode::All => wanted
            .iter()
            .all(|lic| facility.staff_licenses.contains(lic)),
    }
}
