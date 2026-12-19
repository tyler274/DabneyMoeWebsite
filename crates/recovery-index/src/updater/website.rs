//! Layer 3: Polite, disk-cached public facility website extractor.
//!
//! Fetches a facility's homepage plus up to 8 high-signal same-origin subpages (policies, FAQ,
//! what-to-bring, visitation, admissions, amenities, accommodations, dining, reviews/testimonials,
//! staff/team) with disk caching (TTL 14 days + ETag/Last-Modified revalidation), extracts
//! JSON-LD `schema.org` ratings/reviews before stripping scripts, and extracts:
//! - Non-care amenities (pool, hot tub, sauna, gym, yoga, spa, private/shared rooms, pets, etc.)
//! - Food situation (chef-prepared, dietitian-catered, cafeteria, self-catered) + dietary options
//! - Expanded policies (electronic devices, smoking, vaping, visitation, off-site passes, MAT,
//!   pet/service-animal rules, same-day admission, outside food/packages, blackout period length)
//! - External accreditations (The Joint Commission, CARF, LegitScript, NAATP, COA, ACHC)
//! - Structured `schema.org` AggregateRating/Review snippets and official external review profile URLs
//! - Strict staff license credentials from team/staff bios (MD vs DO, Psychiatrist vs PMHNP/NP vs PA).

use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::schema::{
    Accreditation, AdmissionPolicy, Amenity, DataSource, DietaryOption, ElectronicsPolicy,
    EnrichmentMeta, Facility, FacilityReviews, FoodSituation, MatPolicy, OffsitePassPolicy,
    OutsideItemsPolicy, PetPolicy, ReviewSourceKind, ReviewSourceRecord, ReviewTheme,
    SmokingPolicy, StaffLicense, TherapyModality, VapingPolicy, VisitationPolicy,
};
use crate::updater::cache::{today_utc_iso, CacheMode, DiskCache};

const WEB_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const MAX_HTML_BYTES: usize = 512 * 1024;
const MAX_SUBPAGES: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedWebPage {
    pub url: String,
    pub status: u16,
    pub text: String,
    pub candidate_links: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_rating: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_review_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_review_links: Vec<(ReviewSourceKind, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review_snippets: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebsiteSignals {
    pub amenities: Vec<Amenity>,
    pub food: Option<FoodSituation>,
    pub dietary: Vec<DietaryOption>,
    pub electronics: Option<ElectronicsPolicy>,
    pub smoking: Option<SmokingPolicy>,
    pub vaping: Option<VapingPolicy>,
    pub visitation: Option<VisitationPolicy>,
    pub offsite_passes: Option<OffsitePassPolicy>,
    pub mat_policy: Option<MatPolicy>,
    pub pet_policy: Option<PetPolicy>,
    pub admission_policy: Option<AdmissionPolicy>,
    pub outside_items: Option<OutsideItemsPolicy>,
    pub blackout_days: Option<u8>,
    pub accreditations: Vec<Accreditation>,
    pub staff_licenses: Vec<StaffLicense>,
    pub modalities: Vec<TherapyModality>,
    pub review_rating: Option<f32>,
    pub review_count: Option<u32>,
    pub review_sources: Vec<ReviewSourceRecord>,
    pub review_themes: Vec<ReviewTheme>,
    pub evidence_urls: Vec<String>,
}

impl WebsiteSignals {
    pub fn is_empty(&self) -> bool {
        self.amenities.is_empty()
            && self.food.is_none()
            && self.dietary.is_empty()
            && self.electronics.is_none()
            && self.smoking.is_none()
            && self.vaping.is_none()
            && self.visitation.is_none()
            && self.offsite_passes.is_none()
            && self.mat_policy.is_none()
            && self.pet_policy.is_none()
            && self.admission_policy.is_none()
            && self.outside_items.is_none()
            && self.blackout_days.is_none()
            && self.accreditations.is_empty()
            && self.staff_licenses.is_empty()
            && self.modalities.is_empty()
            && self.review_rating.is_none()
            && self.review_sources.is_empty()
            && self.review_themes.is_empty()
    }
}

/// Fetches (or reads from disk cache) a facility's homepage + up to 4 high-signal subpages,
/// returning `(cache_hits, net_fetches, pages)`.
pub async fn fetch_website_pages(
    client: &reqwest::Client,
    cache: &DiskCache,
    home_url: &str,
) -> (usize, usize, Vec<CachedWebPage>) {
    let mut cache_hits = 0usize;
    let mut net_fetches = 0usize;
    let mut pages = Vec::new();

    match fetch_page_cached(client, cache, home_url).await {
        PageFetch::Hit(page) => {
            cache_hits += 1;
            pages.push(page);
        }
        PageFetch::Fetched(page) => {
            net_fetches += 1;
            pages.push(page);
        }
        PageFetch::Skipped | PageFetch::Failed => {
            return (cache_hits, net_fetches, pages);
        }
    }

    let subpage_urls: Vec<String> = pages[0]
        .candidate_links
        .iter()
        .take(MAX_SUBPAGES)
        .cloned()
        .collect();

    for url in subpage_urls {
        match fetch_page_cached(client, cache, &url).await {
            PageFetch::Hit(page) => {
                cache_hits += 1;
                pages.push(page);
            }
            PageFetch::Fetched(page) => {
                net_fetches += 1;
                pages.push(page);
            }
            PageFetch::Skipped | PageFetch::Failed => {}
        }
    }

    (cache_hits, net_fetches, pages)
}

/// Fetches and extracts regex signals for a single website URL once (homepage + up to 4 high-signal
/// subpages), returning `(cache_hits, net_fetches, signals)`.
pub async fn fetch_website_signals(
    client: &reqwest::Client,
    cache: &DiskCache,
    home_url: &str,
) -> (usize, usize, WebsiteSignals) {
    let (cache_hits, net_fetches, pages) = fetch_website_pages(client, cache, home_url).await;
    let signals = extract_signals_from_pages(&pages);
    (cache_hits, net_fetches, signals)
}

/// Applies extracted [`WebsiteSignals`] onto `facility`, returning `true` if any signal was added.
pub fn apply_website_signals(facility: &mut Facility, signals: &WebsiteSignals) -> bool {
    if signals.is_empty() {
        return false;
    }

    for &a in &signals.amenities {
        if !facility.lifestyle.amenities.contains(&a) {
            facility.lifestyle.amenities.push(a);
        }
    }
    if facility.lifestyle.food.is_none() {
        facility.lifestyle.food = signals.food;
    }
    for &d in &signals.dietary {
        if !facility.lifestyle.dietary.contains(&d) {
            facility.lifestyle.dietary.push(d);
        }
    }
    if facility.lifestyle.electronics.is_none() {
        facility.lifestyle.electronics = signals.electronics;
    }
    if facility.lifestyle.smoking.is_none() {
        facility.lifestyle.smoking = signals.smoking;
    }
    if facility.lifestyle.vaping.is_none() {
        facility.lifestyle.vaping = signals.vaping;
    }
    if facility.lifestyle.visitation.is_none() {
        facility.lifestyle.visitation = signals.visitation;
    }
    if facility.lifestyle.offsite_passes.is_none() {
        facility.lifestyle.offsite_passes = signals.offsite_passes;
    }
    if facility.lifestyle.mat_policy.is_none() {
        facility.lifestyle.mat_policy = signals.mat_policy;
    }
    if facility.lifestyle.pet_policy.is_none() {
        facility.lifestyle.pet_policy = signals.pet_policy;
    }
    if facility.lifestyle.admission_policy.is_none() {
        facility.lifestyle.admission_policy = signals.admission_policy;
    }
    if facility.lifestyle.outside_items.is_none() {
        facility.lifestyle.outside_items = signals.outside_items;
    }
    if facility.lifestyle.blackout_days.is_none() {
        facility.lifestyle.blackout_days = signals.blackout_days;
    }
    for &acc in &signals.accreditations {
        if !facility.lifestyle.accreditations.contains(&acc) {
            facility.lifestyle.accreditations.push(acc);
        }
    }
    facility.lifestyle.normalize();

    for &lic in &signals.staff_licenses {
        if !facility.staff_licenses.contains(&lic) {
            facility.staff_licenses.push(lic);
        }
    }
    facility.staff_licenses.sort_unstable();
    facility.staff_licenses.dedup();

    for &modality in &signals.modalities {
        if !facility.modalities.contains(&modality) {
            facility.modalities.push(modality);
        }
    }
    facility.modalities.sort_unstable();
    facility.modalities.dedup();

    let has_review_signal = signals.review_rating.is_some()
        || !signals.review_sources.is_empty()
        || !signals.review_themes.is_empty();
    if has_review_signal {
        let rev = facility
            .reviews
            .get_or_insert_with(FacilityReviews::default);
        if rev.rating.is_none() {
            rev.rating = signals.review_rating;
        }
        if rev.review_count.is_none() {
            rev.review_count = signals.review_count;
        }
        for src in &signals.review_sources {
            rev.upsert_source(src.clone());
        }
        for &theme in &signals.review_themes {
            if !rev.themes.contains(&theme) {
                rev.themes.push(theme);
            }
        }
        rev.retrieved_at = Some(today_utc_iso());
        rev.normalize();
    }

    let meta = facility
        .enrichment
        .get_or_insert_with(EnrichmentMeta::default);
    meta.add_source(DataSource::Website);
    if has_review_signal {
        meta.add_source(DataSource::PublicReviews);
    }
    meta.website_checked = Some(today_utc_iso());
    for url in &signals.evidence_urls {
        meta.add_evidence_url(url.clone());
    }
    true
}

/// Fetches and extracts signals for a single facility, returning `(cache_hits, net_fetches, enriched)`.
pub async fn enrich_facility_from_website(
    client: &reqwest::Client,
    cache: &DiskCache,
    facility: &mut Facility,
) -> (usize, usize, bool) {
    let Some(home_url) = facility.safe_website().map(str::to_string) else {
        return (0, 0, false);
    };
    let (cache_hits, net_fetches, signals) = fetch_website_signals(client, cache, &home_url).await;
    let applied = apply_website_signals(facility, &signals);
    (cache_hits, net_fetches, applied)
}

enum PageFetch {
    Hit(CachedWebPage),
    Fetched(CachedWebPage),
    Skipped,
    Failed,
}

async fn fetch_page_cached(client: &reqwest::Client, cache: &DiskCache, url: &str) -> PageFetch {
    if let Some(hit) = cache.get::<CachedWebPage>("web", url, WEB_TTL) {
        return if hit.value.status >= 200 && hit.value.status < 400 && !hit.value.text.is_empty() {
            PageFetch::Hit(hit.value)
        } else {
            PageFetch::Skipped
        };
    }
    if cache.mode() == CacheMode::Offline {
        return PageFetch::Skipped;
    }

    let stale = cache.get_stale::<CachedWebPage>("web", url);
    let mut req = client
        .get(url)
        .timeout(Duration::from_secs(10))
        .header("Accept", "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5");

    if let Some(prev) = &stale {
        if let Some(etag) = &prev.etag {
            req = req.header("If-None-Match", etag);
        }
        if let Some(lm) = &prev.last_modified {
            req = req.header("If-Modified-Since", lm);
        }
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(_) => {
            // Cache negative fetch briefly as status 0? No, fall back to stale if available.
            if let Some(prev) = stale {
                return PageFetch::Hit(prev.value);
            }
            let failed_stub = CachedWebPage {
                url: url.to_string(),
                status: 0,
                text: String::new(),
                candidate_links: Vec::new(),
                schema_rating: None,
                schema_review_count: None,
                external_review_links: Vec::new(),
                review_snippets: Vec::new(),
            };
            let _ = cache.put("web", url, &failed_stub, None, None);
            return PageFetch::Failed;
        }
    };

    let status = resp.status().as_u16();
    if status == 304 {
        if let Some(prev) = stale {
            let _ = cache.put("web", url, &prev.value, prev.etag, prev.last_modified);
            return PageFetch::Hit(prev.value);
        }
    }

    let etag = resp
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let last_modified = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let final_url = resp.url().clone();
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if !resp.status().is_success() || (!content_type.is_empty() && !content_type.contains("html")) {
        let stub = CachedWebPage {
            url: final_url.to_string(),
            status,
            text: String::new(),
            candidate_links: Vec::new(),
            schema_rating: None,
            schema_review_count: None,
            external_review_links: Vec::new(),
            review_snippets: Vec::new(),
        };
        let _ = cache.put("web", url, &stub, etag, last_modified);
        return PageFetch::Skipped;
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(_) => return PageFetch::Failed,
    };
    let slice = &bytes[..bytes.len().min(MAX_HTML_BYTES)];
    let html = String::from_utf8_lossy(slice);
    let (schema_rating, schema_review_count, review_snippets) = extract_json_ld_reviews(&html);
    let external_review_links = extract_external_review_links(&html);
    let text = html_to_visible_text(&html);
    let candidate_links = extract_high_signal_links(&html, &final_url);

    let page = CachedWebPage {
        url: final_url.to_string(),
        status,
        text,
        candidate_links,
        schema_rating,
        schema_review_count,
        external_review_links,
        review_snippets,
    };
    let _ = cache.put("web", url, &page, etag, last_modified);
    PageFetch::Fetched(page)
}

/// Extracts all structured non-care amenities, food, expanded policies, accreditations, JSON-LD
/// reviews, and strict staff credentials from a collection of fetched facility pages.
pub fn extract_signals_from_pages(pages: &[CachedWebPage]) -> WebsiteSignals {
    let mut amenities = BTreeSet::new();
    let mut dietary = BTreeSet::new();
    let mut accreditations = BTreeSet::new();
    let mut staff = BTreeSet::new();
    let mut modalities = BTreeSet::new();
    let mut review_themes = BTreeSet::new();
    let mut food: Option<FoodSituation> = None;
    let mut electronics: Option<ElectronicsPolicy> = None;
    let mut smoking: Option<SmokingPolicy> = None;
    let mut vaping: Option<VapingPolicy> = None;
    let mut visitation: Option<VisitationPolicy> = None;
    let mut offsite_passes: Option<OffsitePassPolicy> = None;
    let mut mat_policy: Option<MatPolicy> = None;
    let mut pet_policy: Option<PetPolicy> = None;
    let mut admission_policy: Option<AdmissionPolicy> = None;
    let mut outside_items: Option<OutsideItemsPolicy> = None;
    let mut blackout_days: Option<u8> = None;
    let mut review_rating: Option<f32> = None;
    let mut review_count: Option<u32> = None;
    let mut review_sources: Vec<ReviewSourceRecord> = Vec::new();
    let mut evidence_urls = Vec::new();
    let today = today_utc_iso();

    for page in pages {
        let mut page_contributed = false;

        if let Some(r) = page.schema_rating.filter(|&v| (1.0..=5.0).contains(&v)) {
            let better = match (review_count, page.schema_review_count) {
                (None, _) => review_rating.is_none(),
                (Some(prev_c), Some(new_c)) => new_c > prev_c,
                (Some(_), None) => false,
            };
            if better || review_rating.is_none() {
                review_rating = Some((r * 10.0).round() / 10.0);
                review_count = page.schema_review_count;
            }
            if !review_sources
                .iter()
                .any(|s| s.kind == ReviewSourceKind::WebsiteSchema)
            {
                review_sources.push(ReviewSourceRecord {
                    kind: ReviewSourceKind::WebsiteSchema,
                    rating: Some((r * 10.0).round() / 10.0),
                    review_count: page.schema_review_count,
                    url: Some(page.url.clone()),
                    retrieved_at: Some(today.clone()),
                });
            }
            page_contributed = true;
        }

        for (kind, ext_url) in &page.external_review_links {
            let same_kind_count = review_sources.iter().filter(|s| s.kind == *kind).count();
            if same_kind_count < 2
                && review_sources.len() < 6
                && !review_sources
                    .iter()
                    .any(|s| s.kind == *kind && s.url.as_deref() == Some(ext_url.as_str()))
            {
                review_sources.push(ReviewSourceRecord {
                    kind: *kind,
                    rating: None,
                    review_count: None,
                    url: Some(ext_url.clone()),
                    retrieved_at: Some(today.clone()),
                });
                page_contributed = true;
            }
        }

        for snippet in &page.review_snippets {
            for theme in extract_review_themes_from_text(snippet) {
                review_themes.insert(theme);
                page_contributed = true;
            }
        }

        if !page.text.is_empty() {
            let page_sig = extract_signals_from_text(&page.text);
            if !page_sig.is_empty() {
                page_contributed = true;
            }
            amenities.extend(page_sig.amenities);
            dietary.extend(page_sig.dietary);
            accreditations.extend(page_sig.accreditations);
            staff.extend(page_sig.staff_licenses);
            modalities.extend(page_sig.modalities);

            // Prefer more specific food situation (ChefPrepared > DietitianCatered > Cafeteria > SelfCatered).
            if let Some(f) = page_sig.food {
                food = Some(match food {
                    Some(prev) => prev.min(f),
                    None => f,
                });
            }
            if electronics.is_none() {
                electronics = page_sig.electronics;
            }
            if smoking.is_none() {
                smoking = page_sig.smoking;
            }
            if vaping.is_none() {
                vaping = page_sig.vaping;
            }
            if visitation.is_none() {
                visitation = page_sig.visitation;
            }
            if offsite_passes.is_none() {
                offsite_passes = page_sig.offsite_passes;
            }
            if mat_policy.is_none() {
                mat_policy = page_sig.mat_policy;
            }
            if pet_policy.is_none() {
                pet_policy = page_sig.pet_policy;
            }
            if admission_policy.is_none() {
                admission_policy = page_sig.admission_policy;
            }
            if outside_items.is_none() {
                outside_items = page_sig.outside_items;
            }
            if blackout_days.is_none() {
                blackout_days = page_sig.blackout_days;
            }
        }

        if page_contributed && !evidence_urls.contains(&page.url) {
            evidence_urls.push(page.url.clone());
        }
    }

    WebsiteSignals {
        amenities: amenities.into_iter().collect(),
        food,
        dietary: dietary.into_iter().collect(),
        electronics,
        smoking,
        vaping,
        visitation,
        offsite_passes,
        mat_policy,
        pet_policy,
        admission_policy,
        outside_items,
        blackout_days,
        accreditations: accreditations.into_iter().collect(),
        staff_licenses: staff.into_iter().collect(),
        modalities: modalities.into_iter().collect(),
        review_rating,
        review_count,
        review_sources,
        review_themes: review_themes.into_iter().collect(),
        evidence_urls,
    }
}

/// Pure text extractor (unit-tested directly without network).
pub fn extract_signals_from_text(text: &str) -> WebsiteSignals {
    let lower = text.to_ascii_lowercase();
    let mut amenities = BTreeSet::new();
    let mut dietary = BTreeSet::new();
    let mut accreditations = BTreeSet::new();

    // Water & wellness amenities
    if re_pool().is_match(&lower) {
        amenities.insert(Amenity::Pool);
    }
    if re_hot_tub().is_match(&lower) {
        amenities.insert(Amenity::HotTub);
    }
    if re_sauna().is_match(&lower) {
        amenities.insert(Amenity::Sauna);
    }
    if re_gym().is_match(&lower) {
        amenities.insert(Amenity::Gym);
    }
    if re_yoga().is_match(&lower) {
        amenities.insert(Amenity::YogaStudio);
    }
    if re_spa().is_match(&lower) {
        amenities.insert(Amenity::SpaMassage);
    }

    // Rooms & living
    if re_private_rooms().is_match(&lower) {
        amenities.insert(Amenity::PrivateRooms);
    }
    if re_shared_rooms().is_match(&lower) {
        amenities.insert(Amenity::SharedRooms);
    }
    if re_pet_friendly().is_match(&lower) && !re_no_pets().is_match(&lower) {
        amenities.insert(Amenity::PetFriendly);
    }
    if re_laundry().is_match(&lower) {
        amenities.insert(Amenity::Laundry);
    }
    if re_wifi().is_match(&lower) {
        amenities.insert(Amenity::Wifi);
    }
    if re_workspace().is_match(&lower) {
        amenities.insert(Amenity::Workspace);
    }

    // Campus & recreation
    if re_outdoor_grounds().is_match(&lower) {
        amenities.insert(Amenity::OutdoorGrounds);
    }
    if re_rec_courts().is_match(&lower) {
        amenities.insert(Amenity::RecreationCourts);
    }
    if re_equine().is_match(&lower) {
        amenities.insert(Amenity::EquineTherapy);
    }
    if re_art_music().is_match(&lower) {
        amenities.insert(Amenity::ArtMusicStudio);
    }
    if re_lounge().is_match(&lower) {
        amenities.insert(Amenity::LoungeGameRoom);
    }
    if re_family_visitation().is_match(&lower) {
        amenities.insert(Amenity::FamilyVisitation);
    }
    if re_offsite_outings().is_match(&lower) {
        amenities.insert(Amenity::OffsiteOutings);
    }

    // Food situation
    let food = if re_chef_prepared().is_match(&lower) {
        Some(FoodSituation::ChefPrepared)
    } else if re_dietitian_catered().is_match(&lower) {
        Some(FoodSituation::DietitianCatered)
    } else if re_cafeteria().is_match(&lower) {
        Some(FoodSituation::Cafeteria)
    } else if re_self_catered().is_match(&lower) {
        Some(FoodSituation::SelfCatered)
    } else {
        None
    };

    // Dietary options
    if re_vegan_veg().is_match(&lower) {
        dietary.insert(DietaryOption::VeganVegetarian);
    }
    if re_gluten_free().is_match(&lower) {
        dietary.insert(DietaryOption::GlutenFree);
    }
    if re_kosher().is_match(&lower) {
        dietary.insert(DietaryOption::Kosher);
    }
    if re_halal().is_match(&lower) {
        dietary.insert(DietaryOption::Halal);
    }
    if re_allergy().is_match(&lower) {
        dietary.insert(DietaryOption::AllergyAccommodated);
    }
    if re_snacks().is_match(&lower) {
        dietary.insert(DietaryOption::SnacksCoffeeBar);
    }

    // Electronic device policy (order matters: check explicit restrictions/policies before unrestricted!)
    let electronics = if re_elec_prohibited().is_match(&lower) {
        Some(ElectronicsPolicy::Prohibited)
    } else if re_elec_phones_only().is_match(&lower) {
        Some(ElectronicsPolicy::PhonesOnly)
    } else if re_elec_work_approved().is_match(&lower) {
        Some(ElectronicsPolicy::WorkApproved)
    } else if re_elec_scheduled().is_match(&lower) {
        Some(ElectronicsPolicy::Scheduled)
    } else if re_elec_unrestricted().is_match(&lower) {
        Some(ElectronicsPolicy::Unrestricted)
    } else {
        None
    };

    // Smoking & vaping policy
    let smoking = if re_smoking_not_permitted().is_match(&lower) {
        Some(SmokingPolicy::NotPermitted)
    } else if re_smoking_designated().is_match(&lower) {
        Some(SmokingPolicy::DesignatedArea)
    } else if re_smoking_permitted().is_match(&lower) {
        Some(SmokingPolicy::Permitted)
    } else {
        None
    };
    let vaping = if re_vaping_not_permitted().is_match(&lower) {
        Some(VapingPolicy::NotPermitted)
    } else if re_vaping_designated().is_match(&lower) {
        Some(VapingPolicy::DesignatedArea)
    } else if re_vaping_permitted().is_match(&lower) {
        Some(VapingPolicy::Permitted)
    } else {
        None
    };

    // Visitation policy (check restricted / after-blackout / family-program before open)
    let visitation = if re_visit_restricted().is_match(&lower) {
        Some(VisitationPolicy::Restricted)
    } else if re_visit_after_blackout().is_match(&lower) {
        Some(VisitationPolicy::AfterBlackout)
    } else if re_visit_family_program().is_match(&lower) {
        Some(VisitationPolicy::FamilyProgramOnly)
    } else if re_visit_scheduled().is_match(&lower) {
        Some(VisitationPolicy::Scheduled)
    } else if re_visit_open().is_match(&lower) {
        Some(VisitationPolicy::Open)
    } else {
        None
    };

    // Off-site passes / leave policy
    let offsite_passes = if re_pass_restricted().is_match(&lower) {
        Some(OffsitePassPolicy::Restricted)
    } else if re_pass_supervised().is_match(&lower) {
        Some(OffsitePassPolicy::SupervisedOnly)
    } else if re_pass_earned().is_match(&lower) {
        Some(OffsitePassPolicy::Earned)
    } else if re_pass_allowed().is_match(&lower) {
        Some(OffsitePassPolicy::Allowed)
    } else {
        None
    };

    // MAT / medication policy
    let mat_policy = if re_mat_abstinence_only().is_match(&lower) {
        Some(MatPolicy::AbstinenceOnly)
    } else if re_mat_detox_taper().is_match(&lower) {
        Some(MatPolicy::DetoxTaperOnly)
    } else if re_mat_full().is_match(&lower) {
        Some(MatPolicy::FullMat)
    } else if re_mat_partial().is_match(&lower) {
        Some(MatPolicy::PartialMat)
    } else {
        None
    };

    // Pet & service animal policy (check service-animals-only and not-permitted before pet-friendly!)
    let pet_policy = if re_pet_service_only().is_match(&lower) {
        Some(PetPolicy::ServiceAnimalsOnly)
    } else if re_no_pets().is_match(&lower) {
        Some(PetPolicy::NotPermitted)
    } else if re_pet_esa().is_match(&lower) {
        Some(PetPolicy::EsaAllowed)
    } else if re_pet_friendly().is_match(&lower) {
        Some(PetPolicy::PetsAllowed)
    } else {
        None
    };

    // Admission / intake policy
    let admission_policy = if re_admit_referral().is_match(&lower) {
        Some(AdmissionPolicy::ReferralRequired)
    } else if re_admit_same_day().is_match(&lower) {
        Some(AdmissionPolicy::WalkInOrSameDay)
    } else if re_admit_scheduled().is_match(&lower) {
        Some(AdmissionPolicy::ScheduledIntake)
    } else {
        None
    };

    // Outside food & care package policy
    let outside_items = if re_outside_restricted().is_match(&lower) {
        Some(OutsideItemsPolicy::Restricted)
    } else if re_outside_sealed().is_match(&lower) {
        Some(OutsideItemsPolicy::AllowedSealed)
    } else {
        None
    };

    // Explicit initial communication/visitation blackout length in days (1..=60)
    let blackout_days = extract_blackout_days(&lower);

    // Accreditations & ethical certifications
    if re_acc_joint_commission().is_match(&lower) {
        accreditations.insert(Accreditation::JointCommission);
    }
    if re_acc_carf().is_match(&lower) {
        accreditations.insert(Accreditation::Carf);
    }
    if re_acc_legitscript().is_match(&lower) {
        accreditations.insert(Accreditation::LegitScript);
    }
    if re_acc_naatp().is_match(&lower) {
        accreditations.insert(Accreditation::Naatp);
    }
    if re_acc_coa().is_match(&lower) {
        accreditations.insert(Accreditation::Coa);
    }
    if re_acc_achc().is_match(&lower) {
        accreditations.insert(Accreditation::Achc);
    }

    // Staff licenses (case-sensitive suffix matching on original text to prevent "do" / "MD" state false positives!)
    let staff_licenses = extract_staff_credentials_from_text(text);

    let mut modalities = BTreeSet::new();
    if re_cbt().is_match(&lower) {
        modalities.insert(TherapyModality::Cbt);
    }
    if re_dbt().is_match(&lower) {
        modalities.insert(TherapyModality::Dbt);
    }
    if re_emdr().is_match(&lower) {
        modalities.insert(TherapyModality::Emdr);
    }
    if re_tms().is_match(&lower) {
        modalities.insert(TherapyModality::Tms);
    }
    if re_art().is_match(&lower) {
        modalities.insert(TherapyModality::Art);
    }
    if re_12step().is_match(&lower) {
        modalities.insert(TherapyModality::TwelveStep);
    }
    if re_act().is_match(&lower) {
        modalities.insert(TherapyModality::Act);
    }
    if re_prolonged_exposure().is_match(&lower) {
        modalities.insert(TherapyModality::ProlongedExposure);
    }
    if re_somatic().is_match(&lower) {
        modalities.insert(TherapyModality::SomaticExperiencing);
    }
    if re_brainspotting().is_match(&lower) {
        modalities.insert(TherapyModality::Brainspotting);
    }
    if re_neurofeedback().is_match(&lower) {
        modalities.insert(TherapyModality::Neurofeedback);
    }
    if re_biofeedback().is_match(&lower) {
        modalities.insert(TherapyModality::Biofeedback);
    }
    if re_psychodynamic().is_match(&lower) {
        modalities.insert(TherapyModality::Psychodynamic);
    }
    if re_motivational_interviewing().is_match(&lower) {
        modalities.insert(TherapyModality::MotivationalInterviewing);
    }
    if re_family_therapy().is_match(&lower) {
        modalities.insert(TherapyModality::FamilyTherapy);
    }

    WebsiteSignals {
        amenities: amenities.into_iter().collect(),
        food,
        dietary: dietary.into_iter().collect(),
        electronics,
        smoking,
        vaping,
        visitation,
        offsite_passes,
        mat_policy,
        pet_policy,
        admission_policy,
        outside_items,
        blackout_days,
        accreditations: accreditations.into_iter().collect(),
        staff_licenses,
        modalities: modalities.into_iter().collect(),
        review_rating: None,
        review_count: None,
        review_sources: Vec::new(),
        review_themes: Vec::new(),
        evidence_urls: Vec::new(),
    }
}

/// Extracts strict clinical staff license types from bio/team text without conflating MD vs DO
/// or Psychiatrist vs Nurse Practitioner / PA.
pub fn extract_staff_credentials_from_text(text: &str) -> Vec<StaffLicense> {
    let mut found = BTreeSet::new();

    // Check MD credential suffixes (e.g. "Jane Smith, M.D." or "Dr. Jane Smith, MD")
    // while ignoring Maryland postal addresses (", MD 21201") and non-clinical mentions.
    for m in re_cred_md().find_iter(text) {
        if looks_like_zip_after(text, m.end()) {
            continue;
        }
        let matched = m.as_str();
        let broad = context_window(text, m.start(), m.end(), 140).to_ascii_lowercase();
        let is_dotted = matched.contains("M.D.");
        if !is_dotted && !has_clinical_context(&broad) {
            continue;
        }
        match classify_physician_specialty(text, m.start(), m.end()) {
            PhysicianSpecialty::Psychiatry => found.insert(StaffLicense::MdPsychiatrist),
            PhysicianSpecialty::Addiction => found.insert(StaffLicense::MdAddiction),
            PhysicianSpecialty::General => found.insert(StaffLicense::MdPhysician),
        };
    }

    // Check DO credential suffixes (e.g. "John Doe, D.O." or "John Doe, DO", strictly separate from MD!)
    for m in re_cred_do().find_iter(text) {
        let matched = m.as_str();
        let broad = context_window(text, m.start(), m.end(), 140).to_ascii_lowercase();
        let is_dotted = matched.contains("D.O.");
        if !is_dotted && !has_clinical_context(&broad) {
            continue;
        }
        match classify_physician_specialty(text, m.start(), m.end()) {
            PhysicianSpecialty::Psychiatry => found.insert(StaffLicense::DoPsychiatrist),
            PhysicianSpecialty::Addiction => found.insert(StaffLicense::DoAddiction),
            PhysicianSpecialty::General => found.insert(StaffLicense::DoPhysician),
        };
    }

    if re_cred_pmhnp().is_match(text) {
        found.insert(StaffLicense::Pmhnp);
    }
    if re_cred_np().is_match(text) {
        found.insert(StaffLicense::Np);
    }
    if re_cred_pa().is_match(text) {
        found.insert(StaffLicense::Pa);
    }
    if re_cred_phd_psych().is_match(text) {
        found.insert(StaffLicense::PhdPsychologist);
    }
    if re_cred_psyd().is_match(text) {
        found.insert(StaffLicense::PsydPsychologist);
    }
    if re_cred_lcsw().is_match(text) {
        found.insert(StaffLicense::Lcsw);
    }
    if re_cred_lpc().is_match(text) {
        found.insert(StaffLicense::LpcLmhc);
    }
    if re_cred_lmft().is_match(text) {
        found.insert(StaffLicense::Lmft);
    }
    if re_cred_ladc().is_match(text) {
        found.insert(StaffLicense::AddictionCounselor);
    }
    if re_cred_rn().is_match(text) {
        found.insert(StaffLicense::Rn);
    }
    if re_cred_lpn().is_match(text) {
        found.insert(StaffLicense::Lpn);
    }
    if re_cred_peer().is_match(text) {
        found.insert(StaffLicense::PeerSupport);
    }

    found.into_iter().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicianSpecialty {
    Psychiatry,
    Addiction,
    General,
}

/// Classifies a matched MD/DO credential by looking at its own local bio phrase (preferring text
/// immediately after the credential, then immediately before it, and picking the closest specialty
/// keyword so neighboring staff bios do not bleed across clinicians).
fn classify_physician_specialty(text: &str, start: usize, end: usize) -> PhysicianSpecialty {
    let mut after_hi = (end + 80).min(text.len());
    while after_hi < text.len() && !text.is_char_boundary(after_hi) {
        after_hi += 1;
    }
    let after_raw = &text[end..after_hi];
    // Trim at the end of the current sentence if present.
    let after = after_raw
        .split(". ")
        .next()
        .unwrap_or(after_raw)
        .to_ascii_lowercase();

    let after_psych = after.find("psychiatr");
    let after_addict = after
        .find("addiction medicine")
        .or_else(|| after.find("addiction specialist"));

    match (after_psych, after_addict) {
        (Some(p), Some(a)) => {
            if p <= a {
                return PhysicianSpecialty::Psychiatry;
            }
            return PhysicianSpecialty::Addiction;
        }
        (Some(_), None) => return PhysicianSpecialty::Psychiatry,
        (None, Some(_)) => return PhysicianSpecialty::Addiction,
        (None, None) => {}
    }

    // Fallback: look immediately before the name (e.g. "Staff Psychiatrist Dr. Jane Smith, MD")
    let mut before_lo = start.saturating_sub(50);
    while before_lo > 0 && !text.is_char_boundary(before_lo) {
        before_lo -= 1;
    }
    let before = text[before_lo..start]
        .rsplit(". ")
        .next()
        .unwrap_or(&text[before_lo..start])
        .to_ascii_lowercase();

    let before_psych = before.rfind("psychiatr");
    let before_addict = before
        .rfind("addiction medicine")
        .or_else(|| before.rfind("addiction specialist"));

    match (before_psych, before_addict) {
        (Some(p), Some(a)) => {
            if p >= a {
                PhysicianSpecialty::Psychiatry
            } else {
                PhysicianSpecialty::Addiction
            }
        }
        (Some(_), None) => PhysicianSpecialty::Psychiatry,
        (None, Some(_)) => PhysicianSpecialty::Addiction,
        (None, None) => PhysicianSpecialty::General,
    }
}

fn looks_like_zip_after(text: &str, end: usize) -> bool {
    let rest = text[end..].trim_start_matches([' ', '\t', ',']);
    rest.len() >= 5 && rest.as_bytes()[..5].iter().all(u8::is_ascii_digit)
}

fn has_clinical_context(lower_window: &str) -> bool {
    [
        "dr.",
        "doctor",
        "physician",
        "psychiatr",
        "medical director",
        "chief medical",
        "board-certified",
        "board certified",
        "residency",
        "fellowship",
        "addiction medicine",
        "clinician",
        "osteopathic",
    ]
    .iter()
    .any(|kw| lower_window.contains(kw))
}

fn context_window(text: &str, start: usize, end: usize, radius: usize) -> &str {
    let mut lo = start.saturating_sub(radius);
    while lo > 0 && !text.is_char_boundary(lo) {
        lo -= 1;
    }
    let mut hi = (end + radius).min(text.len());
    while hi < text.len() && !text.is_char_boundary(hi) {
        hi += 1;
    }
    &text[lo..hi]
}

/// Strips `<script>`, `<style>`, `<noscript>`, and HTML tags to compact visible text.
pub fn html_to_visible_text(html: &str) -> String {
    let without_scripts = re_strip_blocks().replace_all(html, " ");
    let without_tags = re_strip_tags().replace_all(&without_scripts, " ");
    let decoded = without_tags
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Finds up to `MAX_SUBPAGES * 2` high-signal same-origin links (amenities, dining, FAQ, staff/team).
pub fn extract_high_signal_links(html: &str, base: &Url) -> Vec<String> {
    let Some(base_host) = base.host_str() else {
        return Vec::new();
    };
    let mut scored: Vec<(u8, String)> = Vec::new();
    let mut seen = BTreeSet::new();
    seen.insert(base.as_str().trim_end_matches('/').to_string());

    for cap in re_href().captures_iter(html) {
        let Some(raw_href) = cap.get(1).map(|m| m.as_str().trim()) else {
            continue;
        };
        let href = raw_href.replace("&amp;", "&");
        if href.is_empty()
            || href.starts_with('#')
            || href.starts_with("mailto:")
            || href.starts_with("tel:")
            || href.starts_with("javascript:")
        {
            continue;
        }
        let Ok(mut joined) = base.join(&href) else {
            continue;
        };
        joined.set_fragment(None);
        if joined.host_str() != Some(base_host) {
            continue;
        }
        let path_lower = joined.path().to_ascii_lowercase();
        if path_lower.ends_with(".pdf")
            || path_lower.ends_with(".jpg")
            || path_lower.ends_with(".jpeg")
            || path_lower.ends_with(".png")
            || path_lower.ends_with(".svg")
            || path_lower.ends_with(".css")
            || path_lower.ends_with(".js")
            || path_lower.ends_with(".xml")
            || path_lower.contains("privacy")
            || path_lower.contains("cookie")
            || path_lower.contains("hipaa")
            || path_lower.contains("terms")
            || path_lower.contains("legal")
            || path_lower.contains("accessibility")
            || path_lower.contains("nondiscrimination")
            || path_lower.contains("non-discrimination")
            || path_lower.contains("good-faith-estimate")
            || path_lower.contains("no-surprises")
            || path_lower.contains("disclaimer")
            || path_lower.contains("careers")
            || path_lower.contains("jobs")
            || path_lower.contains("donate")
            || path_lower.contains("login")
            || path_lower.contains("portal")
            || path_lower.contains("wp-json")
            || path_lower.contains("/feed")
            || path_lower.contains("sitemap")
        {
            continue;
        }
        let priority = if path_lower.contains("what-to-bring")
            || path_lower.contains("what-to-expect")
            || path_lower.contains("packing")
            || path_lower.contains("policy")
            || path_lower.contains("policies")
            || path_lower.contains("rules")
            || path_lower.contains("handbook")
            || path_lower.contains("visitation")
            || path_lower.contains("visiting")
            || path_lower.contains("family-program")
            || path_lower.contains("faq")
            || path_lower.contains("phone-policy")
            || path_lower.contains("electronics")
            || path_lower.contains("blackout")
        {
            4
        } else if path_lower.contains("amenit")
            || path_lower.contains("accommodat")
            || path_lower.contains("dining")
            || path_lower.contains("campus")
            || path_lower.contains("facility")
            || path_lower.contains("facilities")
            || path_lower.contains("housing")
            || path_lower.contains("review")
            || path_lower.contains("testimonial")
            || path_lower.contains("family-program")
            || path_lower.contains("pet")
        {
            3
        } else if path_lower.contains("staff")
            || path_lower.contains("team")
            || path_lower.contains("provider")
            || path_lower.contains("clinician")
            || path_lower.contains("leadership")
            || path_lower.contains("doctor")
            || path_lower.contains("psychiatr")
            || path_lower.contains("admission")
            || path_lower.contains("intake")
            || path_lower.contains("expect")
            || path_lower.contains("typical-day")
            || path_lower.contains("schedule")
            || path_lower.contains("medication-assisted")
            || path_lower.contains("/mat")
            || path_lower.contains("detox")
        {
            2
        } else if path_lower.contains("about")
            || path_lower.contains("accredit")
            || path_lower.contains("residential")
            || path_lower.contains("inpatient")
            || path_lower.contains("rooms")
        {
            1
        } else {
            0
        };
        if priority == 0 {
            continue;
        }
        let normalized = joined.as_str().trim_end_matches('/').to_string();
        if seen.insert(normalized) {
            scored.push((priority, joined.to_string()));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_SUBPAGES * 2)
        .map(|(_, u)| u)
        .collect()
}

macro_rules! cached_regex {
    ($fn_name:ident, $pattern:literal) => {
        fn $fn_name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new($pattern).expect("valid static regex"))
        }
    };
}

cached_regex!(
    re_strip_blocks,
    r"(?is)<(script|style|noscript|svg|head)\b[^>]*>.*?</(script|style|noscript|svg|head)>"
);
cached_regex!(re_strip_tags, r"(?s)<[^>]+>");
cached_regex!(re_href, r#"(?i)\bhref\s*=\s*["']([^"']+)["']"#);

// Amenities
cached_regex!(
    re_pool,
    r"\b(swimming pool|heated pool|outdoor pool|indoor pool|lap pool|poolside|resort-style pool|saltwater pool|resort pool|plunge pool|pool area)\b"
);
cached_regex!(
    re_hot_tub,
    r"\b(hot tubs?|hot-tubs?|jacuzzis?|whirlpool tub|hydrotherapy tub|spa tub|cold plunge)\b"
);
cached_regex!(re_sauna, r"\b(sauna|infrared sauna|steam room)\b");
cached_regex!(
    re_gym,
    r"\b(fitness center|on-site gym|onsite gym|weight room|cardio room|workout room|fitness room|exercise room|gymnasium)\b"
);
cached_regex!(
    re_yoga,
    r"\b(yoga studio|yoga classes|meditation room|meditation studio|mindfulness studio)\b"
);
cached_regex!(
    re_spa,
    r"\b(massage therapy|on-site spa|spa services|acupuncture and massage)\b"
);
cached_regex!(
    re_private_rooms,
    r"\b(private rooms?|private bedrooms?|private suites?|single-occupancy rooms?)\b"
);
cached_regex!(
    re_shared_rooms,
    r"\b(semi-private rooms?|shared rooms?|shared bedrooms?|double-occupancy rooms?)\b"
);
cached_regex!(
    re_pet_friendly,
    r"\b(pet-friendly|pet friendly|bring your pet|pets are welcome|pets allowed|dog-friendly)\b"
);
cached_regex!(
    re_no_pets,
    r"\b(no pets|pets are not allowed|pets are not permitted|cannot accommodate pets)\b"
);
cached_regex!(
    re_laundry,
    r"\b(on-site laundry|onsite laundry|laundry facilities|washer and dryer|washers and dryers|laundry room)\b"
);
cached_regex!(
    re_wifi,
    r"\b(wi-fi|wifi|high-speed internet|wireless internet)\b"
);
cached_regex!(
    re_workspace,
    r"\b(executive program|private workspace|business center|workstations?|work from rehab|dedicated desk)\b"
);
cached_regex!(
    re_outdoor_grounds,
    r"\b(hiking trails?|walking trails?|nature trails?|courtyard|outdoor grounds|scenic campus|mountain views|garden grounds)\b"
);
cached_regex!(
    re_rec_courts,
    r"\b(basketball court|volleyball court|tennis court|pickleball court|sports court|recreation court)\b"
);
cached_regex!(
    re_equine,
    r"\b(equine therapy|equine-assisted|horseback riding|animal-assisted therapy)\b"
);
cached_regex!(
    re_art_music,
    r"\b(art studio|music room|music studio|recording studio|creative arts studio)\b"
);
cached_regex!(
    re_lounge,
    r"\b(game room|recreation room|billiards|pool table|ping pong|community lounge|tv lounge)\b"
);
cached_regex!(
    re_family_visitation,
    r"\b(family visitation|visiting hours|family weekend|family visiting)\b"
);
cached_regex!(
    re_offsite_outings,
    r"\b(off-site outings|offsite outings|weekend outings|recreational outings|adventure outings|day passes)\b"
);

// Food & dietary
cached_regex!(
    re_chef_prepared,
    r"\b(private chef|executive chef|gourmet meals?|chef-prepared|chef prepared|chef-crafted|in-house chef|culinary team|restaurant-style dining|freshly prepared meals?)\b"
);
cached_regex!(
    re_dietitian_catered,
    r"\b(registered dietitian|dietitian-planned|nutritionist-planned|nutritious meals prepared|three nutritious meals|daily nutritious meals|chef and dietitian|catered meals?)\b"
);
cached_regex!(
    re_cafeteria,
    r"\b(cafeteria|dining hall|communal dining room|three meals a day)\b"
);
cached_regex!(
    re_self_catered,
    r"\b(resident kitchen|communal kitchen|prepare your own meals|cook your own meals|self-cater)\b"
);
cached_regex!(re_vegan_veg, r"\b(vegan|vegetarian|plant-based)\b");
cached_regex!(re_gluten_free, r"\b(gluten-free|gluten free|celiac)\b");
cached_regex!(re_kosher, r"\b(kosher)\b");
cached_regex!(re_halal, r"\b(halal)\b");
cached_regex!(
    re_allergy,
    r"\b(food allergies|dietary restrictions|dietary accommodations|special dietary needs)\b"
);
cached_regex!(
    re_snacks,
    r"\b(snacks? available|coffee bar|espresso bar|stocked kitchen|24/7 snacks|healthy snacks)\b"
);

// Electronic device policies
cached_regex!(
    re_elec_prohibited,
    r"\b(no cell phones?|no personal cell phones?|cell phones? are (not allowed|not permitted|prohibited|collected|locked|stored)|phones? and laptops? are not (allowed|permitted)|electronics are (not allowed|not permitted|prohibited)|no personal electronics|phone-free environment|device-free|digital detox|electronics? prohibited)\b"
);
cached_regex!(
    re_elec_phones_only,
    r"\b(cell phones? (are )?(allowed|permitted)[^.]{0,60}(no laptops|without laptops|laptops are not)|laptops? are not (allowed|permitted)|phones only)\b"
);
cached_regex!(
    re_elec_work_approved,
    r"\b(laptops? and (cell )?phones? (for|to) (continue )?work|executive rehab[^.]{0,80}(laptop|phone)|stay connected (to|with) work|work-approved (devices?|laptops?)|laptops? (are )?(allowed|permitted) for work|remote work)\b"
);
cached_regex!(
    re_elec_scheduled,
    r"\b((cell )?phones? (are )?(allowed|permitted) (during|after|on|at) (designated|scheduled|certain|specific|evening|weekend)|blackout period|limited (cell )?phone (access|use|time)|designated phone (hours|times)|scheduled phone (hours|times|access)|phone privileges|phone use (is )?(limited|restricted))\b"
);
cached_regex!(
    re_elec_unrestricted,
    r"\b(keep your (cell )?phone|keep (your )?(phone|laptop)s? with you|unrestricted (phone|electronics|device)|phones? and laptops? (are )?(welcome|allowed|permitted)|bring your (cell )?phone|laptops? (are )?(allowed|permitted|welcome))\b"
);

// Strict case-sensitive staff credential suffixes (never match generic English "do" or state "MD")
cached_regex!(
    re_cred_md,
    r"(?:[A-Z][a-z]{1,24},\s*(?:M\.D\.|MD)|\bM\.D\.)(?:\b|[,\s;])"
);
cached_regex!(
    re_cred_do,
    r"(?:[A-Z][a-z]{1,24},\s*(?:D\.O\.|DO)|\bD\.O\.)(?:\b|[,\s;])"
);
cached_regex!(
    re_cred_pmhnp,
    r"\b(PMHNP(?:-BC)?|Psychiatric[- ]Mental Health Nurse Practitioner|Psychiatric Nurse Practitioner)\b"
);
cached_regex!(
    re_cred_np,
    r"(?:,\s*|\b)(?:FNP(?:-BC|-C)?|AGNP(?:-BC|-C)?|APRN|ARNP|CRNP|Family Nurse Practitioner|Adult[- ]Gerontology Nurse Practitioner|Primary Care Nurse Practitioner)\b|[A-Z][a-z]{1,24},\s*NP(?:-C|-BC)?\b"
);
cached_regex!(re_cred_pa, r"(?:,\s*|\b)(?:PA-C|Physician Assistant)\b");
cached_regex!(
    re_cred_phd_psych,
    r"(?i)(?:Ph\.?D\.?[^.\n]{0,40}psychologist|psychologist[^.\n]{0,40}Ph\.?D\.?)"
);
cached_regex!(re_cred_psyd, r"\bPsy\.?D\.?\b");
cached_regex!(re_cred_lcsw, r"\b(LCSW(?:-C|-R)?|LICSW|LISW(?:-CP|-S)?)\b");
cached_regex!(re_cred_lpc, r"\b(LPC(?:-S|-MHSP)?|LPCC|LMHC|LCPC|LCMHC)\b");
cached_regex!(re_cred_lmft, r"\bLMFT\b");
cached_regex!(
    re_cred_ladc,
    r"\b(LADC|CADC|LCDC|CASAC|LAC|CAC\s*(?:II|III))\b"
);
cached_regex!(
    re_cred_rn,
    r"(?:,\s*|\b)(?:RN(?:-BC)?|BSN,\s*RN|Registered Nurse)\b"
);
cached_regex!(re_cred_lpn, r"\b(LPN|LVN|Licensed Practical Nurse)\b");
cached_regex!(
    re_cred_peer,
    r"\b(Certified Peer Support|Peer Support Specialist|CPRS|CPSS)\b"
);

// Smoking & vaping policies on websites
cached_regex!(
    re_smoking_not_permitted,
    r"\b(smoke-free (campus|facility|environment)|tobacco-free (campus|facility|environment)|smoking is (not allowed|not permitted|prohibited)|no smoking (allowed|permitted|on campus|anywhere))\b"
);
cached_regex!(
    re_smoking_designated,
    r"\b(designated smoking area|designated outdoor smoking|smoking (is )?(allowed|permitted) in designated|smoking breaks?)\b"
);
cached_regex!(
    re_smoking_permitted,
    r"\b(smoking (is )?(allowed|permitted) outdoors|cigarettes? (are )?(allowed|permitted)|sealed packs? of cigarettes?)\b"
);
cached_regex!(
    re_vaping_not_permitted,
    r"\b(vaping (is )?(not allowed|not permitted|prohibited)|no vaping|e-cigarettes? (are )?(not allowed|not permitted|prohibited)|vape-free)\b"
);
cached_regex!(
    re_vaping_designated,
    r"\b(vaping (is )?(allowed|permitted) in designated|designated (smoking and )?vaping area)\b"
);
cached_regex!(
    re_vaping_permitted,
    r"\b(vaping (is )?(allowed|permitted)|unopened (disposable )?vapes?|sealed vapes? (are )?(allowed|permitted)|e-cigarettes? (are )?(allowed|permitted))\b"
);

// Visitation policies
cached_regex!(
    re_visit_restricted,
    r"\b(no visitors? (are )?(allowed|permitted)|visitation is (not allowed|not permitted|prohibited|restricted)|closed to visitors)\b"
);
cached_regex!(
    re_visit_after_blackout,
    r"\b(visitation (begins|starts|is allowed|is permitted) after|visits? after (the )?(initial )?(blackout|first \d+ days|first week|first two weeks)|no visitors during (the )?(first|blackout|detox))\b"
);
cached_regex!(
    re_visit_family_program,
    r"\b(family weekend|family program (visits?|visitation)|visitation (is )?limited to family (day|weekend|program))\b"
);
cached_regex!(
    re_visit_scheduled,
    r"\b(scheduled visiting hours|designated visiting hours|visiting hours (are|include|on|:) (saturdays?|sundays?|weekends?|daily|\d)|scheduled family visits?|family visitation (hours|days|is available|is held)|approved visitors? only|pre-approved visitors?)\b"
);
cached_regex!(
    re_visit_open,
    r"\b(open visitation|flexible visiting hours|family and friends are welcome to visit)\b"
);

// Off-site passes / campus leave policies
cached_regex!(
    re_pass_restricted,
    r"\b(closed campus|no off-site passes|off-site passes are not (allowed|permitted)|may not leave (the )?(campus|facility) unattended|locked unit|secure unit)\b"
);
cached_regex!(
    re_pass_supervised,
    r"\b(supervised (group )?outings|staff-accompanied outings|escorted outings|guided weekend outings)\b"
);
cached_regex!(
    re_pass_earned,
    r"\b(earned (day |weekend )?passes|phase[- ]based (passes|privileges)|passes? (are )?earned after|therapeutic passes? (upon|after) approval)\b"
);
cached_regex!(
    re_pass_allowed,
    r"\b(weekend passes? (are )?(allowed|available|permitted)|day passes? (are )?(allowed|available|permitted)|off-campus passes?)\b"
);

// Medication-Assisted Treatment (MAT) policies
cached_regex!(
    re_mat_abstinence_only,
    r"\b(abstinence-only|abstinence based only|medication-free (recovery|program)|we do not (offer|prescribe|allow) (mat|suboxone|methadone)|non-mat (program|facility))\b"
);
cached_regex!(
    re_mat_detox_taper,
    r"\b(suboxone (is )?(used )?(for|during) detox only|short-term (suboxone|buprenorphine) taper only|mat (is )?(used )?for detox only)\b"
);
cached_regex!(
    re_mat_full,
    r"\b(all (three |3 )?fda-approved medications?|methadone[^.\n]{0,50}(buprenorphine|suboxone)[^.\n]{0,50}(naltrexone|vivitrol)|medication-assisted treatment \(mat\)[^.\n]{0,80}(methadone|suboxone|vivitrol))\b"
);
cached_regex!(
    re_mat_partial,
    r"\b(medication-assisted treatment|\bmat\b program|suboxone maintenance|vivitrol|sublocade|buprenorphine maintenance|naltrexone therapy)\b"
);

// Pet & service animal policies
cached_regex!(
    re_pet_service_only,
    r"\b(ada service animals? only|only (ada )?service (dogs?|animals?) (are )?(allowed|permitted)|service animals? only[,;.]? no pets)\b"
);
cached_regex!(
    re_pet_esa,
    r"\b(emotional support animals? (are )?(allowed|welcome|permitted)|esa (dogs?|animals?) (are )?(allowed|welcome|permitted)|service and emotional support animals?)\b"
);

// Admission & intake policies
cached_regex!(
    re_admit_referral,
    r"\b(physician referral required|medical referral required|court[- ]ordered referral required|by referral only)\b"
);
cached_regex!(
    re_admit_same_day,
    r"\b(same-day admission|same day admission|same-day or next-day (appointments?|admissions?|intake)|24/7 admissions?|walk-in (assessment|intake|admissions?|center|clinic|today)|immediate admission|admit today)\b"
);
cached_regex!(
    re_admit_scheduled,
    r"\b(scheduled intake|by appointment only|pre-admission assessment required|schedule an intake assessment)\b"
);

// Outside food & care package policies
cached_regex!(
    re_outside_restricted,
    r"\b(no outside food|outside food (and drink )?(is )?(not allowed|not permitted|prohibited)|no care packages|packages are not (allowed|accepted|permitted))\b"
);
cached_regex!(
    re_outside_sealed,
    r"\b(factory-sealed (snacks?|food|items)|unopened[, ]+factory-sealed|sealed care packages|sealed snacks? (are )?(allowed|permitted))\b"
);

// Explicit blackout period length (days)
cached_regex!(
    re_blackout_days,
    r"\b(\d{1,2})\s*(?:-|\s)?day(?:s)?\s+(?:communication\s+|phone\s+|visitation\s+)?blackout(?:\s+period)?|\bblackout\s+period\s+of\s+(\d{1,2})\s+days?\b|\bfirst\s+(\d{1,2})\s+days?\s+(?:without|no)\s+(?:phone|cell\s+phone|visitors?|contact)\b"
);

// External accreditations
cached_regex!(
    re_acc_joint_commission,
    r"\b(the joint commission|joint commission accredited|gold seal of approval|jcaho)\b"
);
cached_regex!(
    re_acc_carf,
    r"\b(carf accredited|carf international|accredited by carf|commission on accreditation of rehabilitation facilities)\b"
);
cached_regex!(re_acc_legitscript, r"\blegitscript\b");
cached_regex!(
    re_acc_naatp,
    r"\b(naatp|national association of addiction treatment providers)\b"
);
cached_regex!(re_acc_coa, r"\b(council on accreditation|coa accredited)\b");
cached_regex!(
    re_acc_achc,
    r"\b(achc accredited|accreditation commission for health care)\b"
);

// Therapy modalities (explicit wording only; never infer from generic "therapy")
cached_regex!(
    re_cbt,
    r"\b(cbt|cognitive[ -]behaviou?ral therapy|cognitive[ -]behaviou?ral treatment)\b"
);
cached_regex!(
    re_dbt,
    r"\b(dbt|dialectical[ -]behaviou?r(?:al)? therapy)\b"
);
cached_regex!(
    re_emdr,
    r"\b(emdr|eye movement desensitization(?: and reprocessing)?)\b"
);
cached_regex!(re_tms, r"\b(tms|transcranial magnetic stimulation)\b");
cached_regex!(re_art, r"\b(accelerated resolution therapy)\b");
cached_regex!(
    re_12step,
    r"\b(12[ -]step|twelve[ -]step|12[ -]step facilitation)\b"
);
cached_regex!(re_act, r"\b(acceptance and commitment therapy)\b");
cached_regex!(
    re_prolonged_exposure,
    r"\b(prolonged exposure(?: therapy)?)\b"
);
cached_regex!(re_somatic, r"\b(somatic experiencing)\b");
cached_regex!(re_brainspotting, r"\bbrainspotting\b");
cached_regex!(re_neurofeedback, r"\bneurofeedback\b");
cached_regex!(re_biofeedback, r"\bbiofeedback\b");
cached_regex!(
    re_psychodynamic,
    r"\b(psychodynamic(?: therapy| psychotherapy)?)\b"
);
cached_regex!(
    re_motivational_interviewing,
    r"\bmotivational interviewing\b"
);
cached_regex!(
    re_family_therapy,
    r"\b(family therapy|couples therapy|marriage and family therapy|family counseling|couples counseling)\b"
);

// JSON-LD script blocks
cached_regex!(
    re_json_ld,
    r#"(?is)<script\b[^>]*type\s*=\s*["']application/ld\+json["'][^>]*>(.*?)</script>"#
);

fn extract_blackout_days(lower: &str) -> Option<u8> {
    let caps = re_blackout_days().captures(lower)?;
    for idx in [1, 2, 3] {
        if let Some(m) = caps.get(idx) {
            if let Ok(days) = m.as_str().parse::<u8>() {
                if (1..=60).contains(&days) {
                    return Some(days);
                }
            }
        }
    }
    None
}

/// Extracts `schema.org` `AggregateRating` and short `Review` snippets from `<script type="application/ld+json">`
/// blocks BEFORE visible-text script stripping.
pub fn extract_json_ld_reviews(html: &str) -> (Option<f32>, Option<u32>, Vec<String>) {
    let mut best_rating: Option<f32> = None;
    let mut best_count: Option<u32> = None;
    let mut snippets: Vec<String> = Vec::new();

    for cap in re_json_ld().captures_iter(html) {
        let Some(raw) = cap.get(1).map(|m| m.as_str().trim()) else {
            continue;
        };
        if raw.is_empty() || raw.len() > 200_000 {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        collect_json_ld_node(&val, &mut best_rating, &mut best_count, &mut snippets);
    }

    (best_rating, best_count, snippets)
}

fn collect_json_ld_node(
    node: &Value,
    best_rating: &mut Option<f32>,
    best_count: &mut Option<u32>,
    snippets: &mut Vec<String>,
) {
    match node {
        Value::Array(arr) => {
            for item in arr {
                collect_json_ld_node(item, best_rating, best_count, snippets);
            }
        }
        Value::Object(map) => {
            if let Some(agg) = map.get("aggregateRating").and_then(Value::as_object) {
                parse_aggregate_rating_obj(agg, best_rating, best_count);
            }
            if map
                .get("@type")
                .and_then(Value::as_str)
                .is_some_and(|t| t.eq_ignore_ascii_case("AggregateRating"))
            {
                parse_aggregate_rating_obj(map, best_rating, best_count);
            }
            if let Some(body) = map.get("reviewBody").and_then(Value::as_str) {
                let cleaned = body.split_whitespace().collect::<Vec<_>>().join(" ");
                if cleaned.len() >= 20 && snippets.len() < 6 && !snippets.contains(&cleaned) {
                    let truncated = truncate_utf8_local(&cleaned, 400).to_string();
                    snippets.push(truncated);
                }
            }
            for (k, v) in map {
                if k == "aggregateRating" || k == "reviewBody" {
                    continue;
                }
                if matches!(v, Value::Object(_) | Value::Array(_)) {
                    collect_json_ld_node(v, best_rating, best_count, snippets);
                }
            }
        }
        _ => {}
    }
}

fn parse_aggregate_rating_obj(
    map: &serde_json::Map<String, Value>,
    best_rating: &mut Option<f32>,
    best_count: &mut Option<u32>,
) {
    let raw_val = map.get("ratingValue").and_then(json_as_f32);
    let best_scale = map.get("bestRating").and_then(json_as_f32).unwrap_or(5.0);
    let count = map
        .get("reviewCount")
        .or_else(|| map.get("ratingCount"))
        .and_then(json_as_u32);

    let Some(val) = raw_val else {
        return;
    };
    if !val.is_finite() || val <= 0.0 || !best_scale.is_finite() || best_scale <= 0.0 {
        return;
    }
    let normalized = if (best_scale - 5.0).abs() < 0.01 {
        val
    } else if best_scale > 5.0 && best_scale <= 100.0 {
        (val / best_scale) * 5.0
    } else {
        return;
    };
    if !(1.0..=5.0).contains(&normalized) {
        return;
    }
    // Require at least 1 review/rating count when count is specified; reject fake 0-review schemas.
    if count == Some(0) {
        return;
    }
    let is_better = match (*best_count, count) {
        (None, _) => best_rating.is_none() || count.is_some(),
        (Some(prev_c), Some(new_c)) => new_c > prev_c,
        (Some(_), None) => false,
    };
    if is_better {
        *best_rating = Some((normalized * 10.0).round() / 10.0);
        *best_count = count;
    }
}

fn json_as_f32(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().map(|f| f as f32),
        Value::String(s) => s.trim().parse::<f32>().ok(),
        _ => None,
    }
}

fn json_as_u32(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| u32::try_from(u).ok()),
        Value::String(s) => s.trim().replace(',', "").parse::<u32>().ok(),
        _ => None,
    }
}

fn truncate_utf8_local(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// Extracts official external public review profile links (Google Maps, Yelp, Healthgrades, Recovery.com)
/// that the facility itself links from its public pages.
pub fn extract_external_review_links(html: &str) -> Vec<(ReviewSourceKind, String)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    for cap in re_href().captures_iter(html) {
        let Some(raw) = cap.get(1).map(|m| m.as_str().trim()) else {
            continue;
        };
        let href = raw.replace("&#038;", "&").replace("&amp;", "&");
        if !(href.starts_with("https://") || href.starts_with("http://")) {
            continue;
        }
        let Ok(parsed) = Url::parse(&href) else {
            continue;
        };
        let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
            continue;
        };
        let path_lower = parsed.path().to_ascii_lowercase();
        if path_lower.ends_with(".css")
            || path_lower.ends_with(".js")
            || path_lower.ends_with(".svg")
            || path_lower.ends_with(".png")
            || path_lower.ends_with(".jpg")
            || path_lower.ends_with(".ico")
            || path_lower.contains("/wp-json/")
            || path_lower.contains("/feed")
        {
            continue;
        }
        let kind = if host_matches_domain(&host, "yelp.com") && path_lower.starts_with("/biz/") {
            Some(ReviewSourceKind::Yelp)
        } else if (host == "g.page" && path_lower.len() > 2)
            || (host == "maps.app.goo.gl" && path_lower.len() > 2)
            || (host_matches_domain(&host, "google.com")
                && ((path_lower.starts_with("/maps/place/")
                    && path_lower.len() > "/maps/place/".len())
                    || (path_lower.contains("/maps/reviews") && path_lower.len() > 15)))
        {
            Some(ReviewSourceKind::GoogleMaps)
        } else if (host_matches_domain(&host, "healthgrades.com")
            || host_matches_domain(&host, "recovery.com")
            || host_matches_domain(&host, "psychologytoday.com")
            || host_matches_domain(&host, "rehab.com"))
            && path_lower.len() > 1
        {
            Some(ReviewSourceKind::PublicDirectory)
        } else {
            None
        };

        if let Some(k) = kind {
            let clean = parsed.as_str().to_string();
            let same_kind_count = out.iter().filter(|(ek, _)| *ek == k).count();
            if same_kind_count < 2 && seen.insert(clean.clone()) && out.len() < 4 {
                out.push((k, clean));
            }
        }
    }
    out
}

/// Extracts recurring patient-reported review themes from genuine review snippets (NOT marketing copy).
pub fn extract_review_themes_from_text(review_text: &str) -> Vec<ReviewTheme> {
    let lower = review_text.to_ascii_lowercase();
    let mut themes = BTreeSet::new();

    if lower.contains("great food")
        || lower.contains("amazing food")
        || lower.contains("delicious food")
        || lower.contains("food was great")
        || lower.contains("food was amazing")
        || lower.contains("chef") && lower.contains("great")
    {
        themes.insert(ReviewTheme::FoodPraised);
    }
    if lower.contains("terrible food")
        || lower.contains("horrible food")
        || lower.contains("food was awful")
        || lower.contains("food was bad")
        || lower.contains("inedible")
    {
        themes.insert(ReviewTheme::FoodConcerns);
    }
    if lower.contains("caring staff")
        || lower.contains("compassionate staff")
        || lower.contains("amazing staff")
        || lower.contains("supportive staff")
        || lower.contains("staff truly care")
    {
        themes.insert(ReviewTheme::StaffPraised);
    }
    if lower.contains("understaffed")
        || lower.contains("rude staff")
        || lower.contains("staff didn't care")
        || lower.contains("staff did not care")
        || lower.contains("high turnover")
    {
        themes.insert(ReviewTheme::StaffConcerns);
    }
    if lower.contains("very clean")
        || lower.contains("spotless")
        || lower.contains("clean facility")
    {
        themes.insert(ReviewTheme::CleanlinessPraised);
    }
    if lower.contains("dirty")
        || lower.contains("filthy")
        || lower.contains("unsanitary")
        || lower.contains("roaches")
        || lower.contains("mold")
    {
        themes.insert(ReviewTheme::CleanlinessConcerns);
    }
    if lower.contains("took my phone")
        || lower.contains("took away phones")
        || lower.contains("phone policy was strict")
        || lower.contains("no phone access")
    {
        themes.insert(ReviewTheme::StrictPhoneEnforcement);
    }
    if lower.contains("no visitors")
        || lower.contains("strict visitation")
        || lower.contains("couldn't see my family")
    {
        themes.insert(ReviewTheme::StrictVisitation);
    }
    if lower.contains("billing")
        && (lower.contains("nightmare")
            || lower.contains("surprise")
            || lower.contains("scam")
            || lower.contains("overcharged"))
    {
        themes.insert(ReviewTheme::BillingConcerns);
    }
    if lower.contains("felt unsafe")
        || lower.contains("safety concern")
        || lower.contains("not safe")
    {
        themes.insert(ReviewTheme::SafetyConcerns);
    }
    if lower.contains("saved my life")
        || lower.contains("life-changing")
        || lower.contains("excellent clinical")
        || lower.contains("great therapists")
    {
        themes.insert(ReviewTheme::StrongClinicalCare);
    }
    if lower.contains("aftercare plan")
        || lower.contains("discharge planning") && lower.contains("great")
        || lower.contains("alumni support")
    {
        themes.insert(ReviewTheme::DischargeSupportPraised);
    }

    themes.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_review_links_require_exact_domain_and_skip_assets() {
        let html = r#"
            <a href="https://achievewholerecovery.com/">Own site</a>
            <a href="https://www.avenuesrecovery.com/hubfs/Favicon.svg">Favicon</a>
            <a href="https://google.com/maps/place/">Bare maps</a>
            <a href="https://recovery.com/providers/example-center">Recovery.com</a>
            <a href="https://www.yelp.com/biz/example-rehab-denver">Yelp</a>
            <a href="https://g.page/r/CbdkEMV_A_OQEBM/review">Google</a>
        "#;
        let links = extract_external_review_links(html);
        assert_eq!(links.len(), 3);
        assert!(links
            .iter()
            .any(|(k, u)| *k == ReviewSourceKind::PublicDirectory
                && u.contains("recovery.com/providers")));
        assert!(links
            .iter()
            .any(|(k, u)| *k == ReviewSourceKind::Yelp && u.contains("yelp.com/biz")));
        assert!(links
            .iter()
            .any(|(k, u)| *k == ReviewSourceKind::GoogleMaps && u.contains("g.page/r/")));
    }

    #[test]
    fn high_signal_links_skip_privacy_and_legal_policies() {
        let base = Url::parse("https://example-rehab.org/").unwrap();
        let html = r#"
            <a href="/privacy-policy/">Privacy Policy</a>
            <a href="/hipaa-policy/">HIPAA</a>
            <a href="/cookie-policy/">Cookies</a>
            <a href="/what-to-bring/">What to Bring</a>
            <a href="/visiting-hours/">Visiting Hours</a>
        "#;
        let links = extract_high_signal_links(html, &base);
        assert_eq!(links.len(), 2);
        assert!(links.iter().any(|u| u.contains("/what-to-bring")));
        assert!(links.iter().any(|u| u.contains("/visiting-hours")));
    }

    #[test]
    fn website_text_extracts_explicit_therapy_modalities() {
        let signals = extract_signals_from_text(
            "We offer CBT, dialectical behavior therapy, EMDR, TMS, and 12-step facilitation. \
             Family therapy is available on request. Accelerated resolution therapy is offered \
             for trauma. Generic talk therapy is also available.",
        );
        assert!(signals.modalities.contains(&TherapyModality::Cbt));
        assert!(signals.modalities.contains(&TherapyModality::Dbt));
        assert!(signals.modalities.contains(&TherapyModality::Emdr));
        assert!(signals.modalities.contains(&TherapyModality::Tms));
        assert!(signals.modalities.contains(&TherapyModality::TwelveStep));
        assert!(signals.modalities.contains(&TherapyModality::FamilyTherapy));
        assert!(signals.modalities.contains(&TherapyModality::Art));
        assert!(!signals.modalities.contains(&TherapyModality::Act));
    }
}
