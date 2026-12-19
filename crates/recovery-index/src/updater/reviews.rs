//! Cached CMS Care Compare (Hospital General Info, HCAHPS Patient Survey Star Ratings, and
//! Inpatient Psychiatric Facility Quality Reporting / IPFQR) plus local review CSV/JSON importer.
//!
//! Fetches official, unauthenticated public datasets from `data.cms.gov/provider-data/api/1/`
//! (cached on disk for 14 days), joins by 6-character CMS Certification Number (CCN), and
//! strictly matches facilities by normalized street+ZIP, phone+city/ZIP, or distinctive
//! name+city/ZIP so unrelated facilities never cross-attach ratings.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::schema::{
    DataSource, EnrichmentMeta, Facility, FacilityReviews, ReviewSourceKind, ReviewSourceRecord,
    ReviewTheme, StateCatalog,
};
use crate::updater::cache::{today_utc_iso, CacheMode, DiskCache};

const CMS_REVIEWS_NAMESPACE: &str = "cms-reviews";
const CMS_REVIEWS_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);

const CMS_HOSPITAL_GENERAL_ID: &str = "xubh-q36u";
const CMS_HCAHPS_SURVEY_ID: &str = "dgck-syfz";
const CMS_IPFQR_PSYCH_ID: &str = "q9vs-r7wp";

#[derive(Debug, thiserror::Error)]
pub enum ReviewsError {
    #[error("HTTP request failed for {url}")]
    Http {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("HTTP {status} from {url}")]
    HttpStatus { url: String, status: u16 },
    #[error("failed to parse CMS metadata JSON for {dataset_id}")]
    MetadataJson {
        dataset_id: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("CMS dataset {dataset_id} missing CSV downloadURL in metastore metadata")]
    MissingDownloadUrl { dataset_id: String },
    #[error("failed to parse CSV for {label}")]
    Csv {
        label: String,
        #[source]
        source: csv::Error,
    },
    #[error("failed to read review import file {path}")]
    ReadImport {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse JSON review import file {path}")]
    ParseImportJson {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("offline cache miss for {label} ({url})")]
    OfflineMiss { label: String, url: String },
}

/// Joined CMS Hospital General + HCAHPS Patient Survey + IPFQR Psychiatric Quality record for one CCN.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CmsFacilityQuality {
    pub ccn: String,
    pub name: String,
    pub street: String,
    pub city: String,
    pub state: String,
    pub zip5: String,
    pub phone_digits: Option<String>,
    pub overall_stars: Option<u8>,
    pub hcahps_stars: Option<u8>,
    pub hcahps_survey_count: Option<u32>,
    pub ipfqr_restraint_rate: Option<f32>,
    pub ipfqr_seclusion_rate: Option<f32>,
    pub ipfqr_followup_30d_pct: Option<u8>,
    pub has_ipfqr: bool,
}

impl CmsFacilityQuality {
    pub fn has_any_metric(&self) -> bool {
        self.overall_stars.is_some()
            || self.hcahps_stars.is_some()
            || self.hcahps_survey_count.is_some()
            || self.ipfqr_restraint_rate.is_some()
            || self.ipfqr_seclusion_rate.is_some()
            || self.ipfqr_followup_30d_pct.is_some()
            || self.has_ipfqr
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReviewsSyncSummary {
    pub cms_records_loaded: usize,
    pub facilities_matched: usize,
    pub with_hcahps: usize,
    pub with_ipfqr: usize,
    pub cache_hits: usize,
    pub fetched: usize,
}

/// Fetches (from disk cache or live CMS Provider Data API) all 3 official CMS Care Compare CSVs,
/// joins them by CMS Certification Number (CCN), and groups them by uppercase 2-letter state code.
pub async fn load_cms_quality_by_state(
    client: &reqwest::Client,
    cache: &DiskCache,
) -> Result<(BTreeMap<String, Vec<CmsFacilityQuality>>, usize, usize), ReviewsError> {
    let mut cache_hits = 0usize;
    let mut fetched = 0usize;

    let (hosp_csv, h1, f1) = fetch_cms_dataset_csv(client, cache, CMS_HOSPITAL_GENERAL_ID).await?;
    cache_hits += h1;
    fetched += f1;

    let (hcahps_csv, h2, f2) = fetch_cms_dataset_csv(client, cache, CMS_HCAHPS_SURVEY_ID).await?;
    cache_hits += h2;
    fetched += f2;

    let (ipfqr_csv, h3, f3) = fetch_cms_dataset_csv(client, cache, CMS_IPFQR_PSYCH_ID).await?;
    cache_hits += h3;
    fetched += f3;

    let by_state = parse_and_join_cms_csvs(&hosp_csv, &hcahps_csv, &ipfqr_csv)?;
    Ok((by_state, cache_hits, fetched))
}

async fn fetch_cms_dataset_csv(
    client: &reqwest::Client,
    cache: &DiskCache,
    dataset_id: &str,
) -> Result<(String, usize, usize), ReviewsError> {
    let mut hits = 0usize;
    let mut fetches = 0usize;

    let meta_url = format!(
        "https://data.cms.gov/provider-data/api/1/metastore/schemas/dataset/items/{dataset_id}"
    );
    let (meta_body, from_cache) = fetch_cached_text(client, cache, &meta_url, dataset_id).await?;
    if from_cache {
        hits += 1;
    } else {
        fetches += 1;
    }

    let meta_val: Value =
        serde_json::from_str(&meta_body).map_err(|source| ReviewsError::MetadataJson {
            dataset_id: dataset_id.to_string(),
            source,
        })?;
    let download_url = meta_val
        .get("distribution")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|d| d.get("downloadURL"))
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .ok_or_else(|| ReviewsError::MissingDownloadUrl {
            dataset_id: dataset_id.to_string(),
        })?
        .to_string();

    let (csv_body, csv_cached) =
        fetch_cached_text(client, cache, &download_url, dataset_id).await?;
    if csv_cached {
        hits += 1;
    } else {
        fetches += 1;
    }

    Ok((csv_body, hits, fetches))
}

async fn fetch_cached_text(
    client: &reqwest::Client,
    cache: &DiskCache,
    url: &str,
    label: &str,
) -> Result<(String, bool), ReviewsError> {
    if let Some(hit) = cache.get::<String>(CMS_REVIEWS_NAMESPACE, url, CMS_REVIEWS_TTL) {
        return Ok((hit.value, true));
    }
    if cache.mode() == CacheMode::Offline {
        return Err(ReviewsError::OfflineMiss {
            label: label.to_string(),
            url: url.to_string(),
        });
    }

    let stale = cache.get_stale::<String>(CMS_REVIEWS_NAMESPACE, url);
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(90))
        .send()
        .await
        .map_err(|source| ReviewsError::Http {
            url: url.to_string(),
            source,
        });

    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            if !(200..300).contains(&status) {
                if let Some(prev) = stale {
                    return Ok((prev.value, true));
                }
                return Err(ReviewsError::HttpStatus {
                    url: url.to_string(),
                    status,
                });
            }
            let body = r.text().await.map_err(|source| ReviewsError::Http {
                url: url.to_string(),
                source,
            })?;
            let _ = cache.put(CMS_REVIEWS_NAMESPACE, url, &body, None, None);
            Ok((body, false))
        }
        Err(err) => {
            if let Some(prev) = stale {
                return Ok((prev.value, true));
            }
            Err(err)
        }
    }
}

/// Parses and joins Hospital General Information, HCAHPS Patient Survey, and IPFQR CSVs by CCN.
pub fn parse_and_join_cms_csvs(
    hosp_csv: &str,
    hcahps_csv: &str,
    ipfqr_csv: &str,
) -> Result<BTreeMap<String, Vec<CmsFacilityQuality>>, ReviewsError> {
    let mut by_ccn: HashMap<String, CmsFacilityQuality> = HashMap::new();

    // 1. Hospital General Information (overall star rating + canonical address/phone)
    {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(hosp_csv.as_bytes());
        let headers = reader
            .headers()
            .map_err(|source| ReviewsError::Csv {
                label: "CMS Hospital General Information".to_string(),
                source,
            })?
            .clone();
        let idx = csv_header_map(&headers);
        for rec in reader.records() {
            let Ok(row) = rec else { continue };
            let ccn = csv_field(&row, &idx, "Facility ID");
            let state = csv_field(&row, &idx, "State").to_ascii_uppercase();
            if ccn.is_empty() || state.len() != 2 {
                continue;
            }
            let entry = by_ccn
                .entry(ccn.clone())
                .or_insert_with(|| CmsFacilityQuality {
                    ccn: ccn.clone(),
                    ..CmsFacilityQuality::default()
                });
            entry.name = csv_field(&row, &idx, "Facility Name");
            entry.street = csv_field(&row, &idx, "Address");
            entry.city = csv_field(&row, &idx, "City/Town");
            entry.state = state;
            entry.zip5 = normalize_zip5(&csv_field(&row, &idx, "ZIP Code")).unwrap_or_default();
            entry.phone_digits = normalize_phone_digits(&csv_field(&row, &idx, "Telephone Number"));
            entry.overall_stars =
                parse_cms_stars(&csv_field(&row, &idx, "Hospital overall rating"));
        }
    }

    // 2. HCAHPS Patient Survey Star Rating (`H_STAR_RATING` summary rows)
    {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(hcahps_csv.as_bytes());
        let headers = reader
            .headers()
            .map_err(|source| ReviewsError::Csv {
                label: "CMS HCAHPS Patient Survey".to_string(),
                source,
            })?
            .clone();
        let idx = csv_header_map(&headers);
        for rec in reader.records() {
            let Ok(row) = rec else { continue };
            let measure_id = csv_field(&row, &idx, "HCAHPS Measure ID");
            if !measure_id.eq_ignore_ascii_case("H_STAR_RATING") {
                continue;
            }
            let ccn = csv_field(&row, &idx, "Facility ID");
            let state = csv_field(&row, &idx, "State").to_ascii_uppercase();
            if ccn.is_empty() || state.len() != 2 {
                continue;
            }
            let entry = by_ccn
                .entry(ccn.clone())
                .or_insert_with(|| CmsFacilityQuality {
                    ccn: ccn.clone(),
                    name: csv_field(&row, &idx, "Facility Name"),
                    street: csv_field(&row, &idx, "Address"),
                    city: csv_field(&row, &idx, "City/Town"),
                    state,
                    zip5: normalize_zip5(&csv_field(&row, &idx, "ZIP Code")).unwrap_or_default(),
                    phone_digits: normalize_phone_digits(&csv_field(
                        &row,
                        &idx,
                        "Telephone Number",
                    )),
                    ..CmsFacilityQuality::default()
                });
            if let Some(stars) =
                parse_cms_stars(&csv_field(&row, &idx, "Patient Survey Star Rating"))
            {
                entry.hcahps_stars = Some(stars);
            }
            if let Some(cnt) = parse_cms_u32(&csv_field(&row, &idx, "Number of Completed Surveys"))
            {
                if cnt > 0 {
                    entry.hcahps_survey_count = Some(cnt);
                }
            }
        }
    }

    // 3. Inpatient Psychiatric Facility Quality Reporting (IPFQR)
    {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(ipfqr_csv.as_bytes());
        let headers = reader
            .headers()
            .map_err(|source| ReviewsError::Csv {
                label: "CMS IPFQR Psychiatric Quality".to_string(),
                source,
            })?
            .clone();
        let idx = csv_header_map(&headers);
        for rec in reader.records() {
            let Ok(row) = rec else { continue };
            let ccn = csv_field(&row, &idx, "Facility ID");
            let state = csv_field(&row, &idx, "State").to_ascii_uppercase();
            if ccn.is_empty() || state.len() != 2 {
                continue;
            }
            let entry = by_ccn
                .entry(ccn.clone())
                .or_insert_with(|| CmsFacilityQuality {
                    ccn: ccn.clone(),
                    name: csv_field(&row, &idx, "Facility Name"),
                    street: csv_field(&row, &idx, "Address"),
                    city: csv_field(&row, &idx, "City/Town"),
                    state,
                    zip5: normalize_zip5(&csv_field(&row, &idx, "ZIP Code")).unwrap_or_default(),
                    phone_digits: None,
                    ..CmsFacilityQuality::default()
                });
            entry.has_ipfqr = true;
            if let Some(r) = parse_cms_f32(&csv_field(&row, &idx, "HBIPS-2 Overall Rate Per 1000"))
            {
                entry.ipfqr_restraint_rate = Some((r * 100.0).round() / 100.0);
            }
            if let Some(r) = parse_cms_f32(&csv_field(&row, &idx, "HBIPS-3 Overall Rate Per 1000"))
            {
                entry.ipfqr_seclusion_rate = Some((r * 100.0).round() / 100.0);
            }
            if let Some(pct) = parse_cms_pct(&csv_field(&row, &idx, "FAPH-30 %")) {
                entry.ipfqr_followup_30d_pct = Some(pct);
            }
        }
    }

    let mut by_state: BTreeMap<String, Vec<CmsFacilityQuality>> = BTreeMap::new();
    for item in by_ccn.into_values() {
        if item.state.len() == 2 && item.has_any_metric() {
            by_state.entry(item.state.clone()).or_default().push(item);
        }
    }
    Ok(by_state)
}

/// Strictly matches CMS Care Compare / HCAHPS / IPFQR records onto a state's facilities.
pub fn apply_cms_quality_to_catalog(
    catalog: &mut StateCatalog,
    cms_records: &[CmsFacilityQuality],
    retrieved_at: &str,
) -> ReviewsSyncSummary {
    let mut summary = ReviewsSyncSummary {
        cms_records_loaded: cms_records.len(),
        ..ReviewsSyncSummary::default()
    };
    if cms_records.is_empty() {
        return summary;
    }

    let fac_keys: Vec<FacilityMatchKey> = catalog
        .facilities
        .iter()
        .map(FacilityMatchKey::from_facility)
        .collect();

    let mut by_street_zip: HashMap<(String, String), Vec<usize>> = HashMap::new();
    let mut by_phone: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_city_zip: HashMap<(String, String), Vec<usize>> = HashMap::new();

    for (idx, k) in fac_keys.iter().enumerate() {
        if !k.street_norm.is_empty() && !k.zip5.is_empty() {
            by_street_zip
                .entry((k.street_norm.clone(), k.zip5.clone()))
                .or_default()
                .push(idx);
        }
        if let Some(p) = &k.phone_digits {
            by_phone.entry(p.clone()).or_default().push(idx);
        }
        if !k.city_norm.is_empty() && !k.zip5.is_empty() {
            by_city_zip
                .entry((k.city_norm.clone(), k.zip5.clone()))
                .or_default()
                .push(idx);
        }
    }

    let mut matched_indices = std::collections::BTreeSet::new();

    for rec in cms_records {
        let rec_street = normalize_street(&rec.street);
        let rec_city = normalize_text(&rec.city);

        let mut target_indices: Vec<usize> = Vec::new();

        // 1. Exact normalized street + 5-digit ZIP
        if !rec_street.is_empty() && !rec.zip5.is_empty() {
            if let Some(idxs) = by_street_zip.get(&(rec_street.clone(), rec.zip5.clone())) {
                target_indices.extend(idxs.iter().copied());
            }
        }

        // 2. Phone match with location verification (reject conflicting ZIP/city)
        if target_indices.is_empty() {
            if let Some(phone) = &rec.phone_digits {
                if let Some(idxs) = by_phone.get(phone) {
                    for &idx in idxs {
                        let fk = &fac_keys[idx];
                        let zip_ok =
                            rec.zip5.is_empty() || fk.zip5.is_empty() || fk.zip5 == rec.zip5;
                        let city_ok = rec_city.is_empty()
                            || fk.city_norm.is_empty()
                            || fk.city_norm == rec_city;
                        if zip_ok && city_ok {
                            target_indices.push(idx);
                        }
                    }
                }
            }
        }

        // 3. Same city + 5-digit ZIP + strong distinctive name overlap (hospital-like facilities only,
        //    never overriding a conflicting physical street number).
        let rec_street_num = leading_street_number(&rec_street);
        let rec_tokens_no_city = significant_name_tokens_excluding(&rec.name, &rec_city);
        if target_indices.is_empty()
            && !rec_city.is_empty()
            && !rec.zip5.is_empty()
            && rec_tokens_no_city.len() >= 2
        {
            if let Some(idxs) = by_city_zip.get(&(rec_city.clone(), rec.zip5.clone())) {
                for &idx in idxs {
                    let fk = &fac_keys[idx];
                    if !fk.is_hospital_like {
                        continue;
                    }
                    if let (Some(rn), Some(fn_)) = (&rec_street_num, &fk.street_num) {
                        if rn != fn_ {
                            continue;
                        }
                    }
                    if name_tokens_overlap(&rec_tokens_no_city, &fk.name_tokens_no_city) {
                        target_indices.push(idx);
                    }
                }
            }
        }

        target_indices.sort_unstable();
        target_indices.dedup();

        let care_compare_url = format!(
            "https://www.medicare.gov/care-compare/details/hospital/{}",
            rec.ccn
        );

        for idx in target_indices {
            let fac = &mut catalog.facilities[idx];
            let rev = fac.reviews.get_or_insert_with(FacilityReviews::default);
            rev.cms_facility_id = Some(rec.ccn.clone());
            if let Some(stars) = rec.overall_stars {
                rev.cms_overall_stars = Some(stars);
            }
            if let Some(stars) = rec.hcahps_stars {
                rev.cms_patient_survey_stars = Some(stars);
            }
            if let Some(cnt) = rec.hcahps_survey_count {
                rev.cms_survey_count = Some(cnt);
            }
            if let Some(r) = rec.ipfqr_restraint_rate {
                rev.ipfqr_restraint_rate = Some(r);
            }
            if let Some(r) = rec.ipfqr_seclusion_rate {
                rev.ipfqr_seclusion_rate = Some(r);
            }
            if let Some(pct) = rec.ipfqr_followup_30d_pct {
                rev.ipfqr_followup_30d_pct = Some(pct);
            }
            if rec.overall_stars.is_some() || rec.hcahps_stars.is_some() {
                rev.upsert_source(ReviewSourceRecord {
                    kind: ReviewSourceKind::CmsCareCompare,
                    rating: rec.hcahps_stars.or(rec.overall_stars).map(f32::from),
                    review_count: rec.hcahps_survey_count,
                    url: Some(care_compare_url.clone()),
                    retrieved_at: Some(retrieved_at.to_string()),
                });
            }
            if rec.has_ipfqr {
                rev.upsert_source(ReviewSourceRecord {
                    kind: ReviewSourceKind::CmsIpfqr,
                    rating: None,
                    review_count: None,
                    url: Some(care_compare_url.clone()),
                    retrieved_at: Some(retrieved_at.to_string()),
                });
            }
            rev.retrieved_at = Some(retrieved_at.to_string());
            rev.normalize();

            let meta = fac.enrichment.get_or_insert_with(EnrichmentMeta::default);
            meta.add_source(DataSource::CmsCareCompare);
            meta.add_evidence_url(care_compare_url.clone());

            if matched_indices.insert(idx) {
                summary.facilities_matched += 1;
                if rec.hcahps_stars.is_some() {
                    summary.with_hcahps += 1;
                }
                if rec.has_ipfqr {
                    summary.with_ipfqr += 1;
                }
            }
        }
    }

    summary
}

/// Imported public review row from a local CSV or JSON file (`--import-file`).
#[derive(Clone, Debug, serde::Deserialize)]
pub struct ImportedReviewRow {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub zip: String,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub review_count: Option<u32>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub themes: Vec<String>,
}

/// Imports public review rows from a local CSV or JSON file and merges them onto `catalog`.
pub fn import_reviews_file_into_catalog(
    catalog: &mut StateCatalog,
    path: &Path,
) -> Result<usize, ReviewsError> {
    let raw = fs::read_to_string(path).map_err(|source| ReviewsError::ReadImport {
        path: path.display().to_string(),
        source,
    })?;
    let trimmed = raw.trim_start();
    let rows: Vec<ImportedReviewRow> = if trimmed.starts_with('[') || trimmed.starts_with('{') {
        if trimmed.starts_with('[') {
            serde_json::from_str(trimmed).map_err(|source| ReviewsError::ParseImportJson {
                path: path.display().to_string(),
                source,
            })?
        } else {
            vec![
                serde_json::from_str(trimmed).map_err(|source| ReviewsError::ParseImportJson {
                    path: path.display().to_string(),
                    source,
                })?,
            ]
        }
    } else {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(raw.as_bytes());
        let headers = reader
            .headers()
            .map_err(|source| ReviewsError::Csv {
                label: path.display().to_string(),
                source,
            })?
            .clone();
        let idx = csv_header_map(&headers);
        let mut out = Vec::new();
        for rec in reader.records() {
            let Ok(row) = rec else { continue };
            let themes_raw = csv_field(&row, &idx, "themes");
            let themes = themes_raw
                .split([';', '|', ','])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            out.push(ImportedReviewRow {
                id: opt_non_empty(csv_field(&row, &idx, "id")),
                name: csv_field(&row, &idx, "name"),
                city: csv_field(&row, &idx, "city"),
                zip: csv_field(&row, &idx, "zip"),
                rating: csv_field(&row, &idx, "rating").parse::<f32>().ok(),
                review_count: parse_cms_u32(&csv_field(&row, &idx, "review_count")),
                source: opt_non_empty(csv_field(&row, &idx, "source")),
                url: opt_non_empty(csv_field(&row, &idx, "url")),
                summary: opt_non_empty(csv_field(&row, &idx, "summary")),
                themes,
            });
        }
        out
    };

    let today = today_utc_iso();
    let mut matched = 0usize;

    for row in rows {
        let target_idx = if let Some(fid) = row.id.as_deref() {
            catalog.facilities.iter().position(|f| f.stable_id() == fid)
        } else {
            let want_city = normalize_text(&row.city);
            let want_tokens = significant_name_tokens_excluding(&row.name, &want_city);
            let want_zip = normalize_zip5(&row.zip).unwrap_or_default();
            catalog.facilities.iter().position(|f| {
                let fk = FacilityMatchKey::from_facility(f);
                let loc_ok = (!want_zip.is_empty() && fk.zip5 == want_zip)
                    || (!want_city.is_empty() && fk.city_norm == want_city);
                loc_ok && name_tokens_overlap(&want_tokens, &fk.name_tokens_no_city)
            })
        };

        let Some(idx) = target_idx else { continue };
        let fac = &mut catalog.facilities[idx];
        let rev = fac.reviews.get_or_insert_with(FacilityReviews::default);
        let valid_rating = row
            .rating
            .filter(|r| r.is_finite() && (1.0..=5.0).contains(r))
            .map(|r| (r * 10.0).round() / 10.0);
        if let Some(r) = valid_rating {
            rev.rating = Some(r);
        }
        if let Some(c) = row.review_count.filter(|&c| c > 0) {
            rev.review_count = Some(c);
        }
        let kind = parse_review_source_kind(row.source.as_deref().unwrap_or(""));
        rev.upsert_source(ReviewSourceRecord {
            kind,
            rating: valid_rating,
            review_count: row.review_count,
            url: row.url.clone(),
            retrieved_at: Some(today.clone()),
        });
        for code in &row.themes {
            if let Some(theme) = ReviewTheme::from_code(code) {
                if !rev.themes.contains(&theme) {
                    rev.themes.push(theme);
                }
            }
        }
        if let Some(s) = row
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            rev.summary = Some(s.to_string());
        }
        rev.retrieved_at = Some(today.clone());
        rev.normalize();

        let meta = fac.enrichment.get_or_insert_with(EnrichmentMeta::default);
        meta.add_source(DataSource::PublicReviews);
        if let Some(u) = row.url {
            meta.add_evidence_url(u);
        }
        matched += 1;
    }

    Ok(matched)
}

fn parse_review_source_kind(raw: &str) -> ReviewSourceKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "google" | "google-maps" | "google_maps" => ReviewSourceKind::GoogleMaps,
        "yelp" => ReviewSourceKind::Yelp,
        "cms" | "cms-care-compare" => ReviewSourceKind::CmsCareCompare,
        "ipfqr" | "cms-ipfqr" => ReviewSourceKind::CmsIpfqr,
        "website" | "website-schema" => ReviewSourceKind::WebsiteSchema,
        "verified" | "verified-override" => ReviewSourceKind::VerifiedOverride,
        _ => ReviewSourceKind::PublicDirectory,
    }
}

fn opt_non_empty(s: String) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

struct FacilityMatchKey {
    street_norm: String,
    street_num: Option<String>,
    city_norm: String,
    zip5: String,
    phone_digits: Option<String>,
    name_tokens_no_city: Vec<String>,
    is_hospital_like: bool,
}

impl FacilityMatchKey {
    fn from_facility(f: &Facility) -> Self {
        let combined = match f.site_name.as_deref() {
            Some(s) if !s.trim().is_empty() => format!("{} {s}", f.name),
            _ => f.name.clone(),
        };
        let street_norm = normalize_street(f.address.street.as_deref().unwrap_or(""));
        let city_norm = normalize_text(&f.address.city);
        let lower_name = combined.to_ascii_lowercase();
        let is_hospital_like = f
            .settings
            .contains(&crate::schema::Setting::HospitalInpatient)
            || lower_name.contains("hospital")
            || lower_name.contains("medical center")
            || lower_name.contains("psychiatric");
        Self {
            street_num: leading_street_number(&street_norm),
            street_norm,
            name_tokens_no_city: significant_name_tokens_excluding(&combined, &city_norm),
            city_norm,
            zip5: normalize_zip5(&f.address.zip).unwrap_or_default(),
            phone_digits: f.phone.as_deref().and_then(normalize_phone_digits),
            is_hospital_like,
        }
    }
}

fn leading_street_number(street_norm: &str) -> Option<String> {
    let first = street_norm.split_whitespace().next()?;
    if first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() {
        Some(first.to_string())
    } else {
        None
    }
}

fn csv_header_map(headers: &csv::StringRecord) -> HashMap<String, usize> {
    headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            (
                h.trim().trim_start_matches('\u{feff}').to_ascii_lowercase(),
                i,
            )
        })
        .collect()
}

fn csv_field(row: &csv::StringRecord, map: &HashMap<String, usize>, name: &str) -> String {
    let Some(&idx) = map.get(&name.to_ascii_lowercase()) else {
        return String::new();
    };
    row.get(idx).map(str::trim).unwrap_or("").to_string()
}

fn parse_cms_stars(raw: &str) -> Option<u8> {
    let v = raw.trim().parse::<u8>().ok()?;
    (1..=5).contains(&v).then_some(v)
}

fn parse_cms_u32(raw: &str) -> Option<u32> {
    raw.trim().replace(',', "").parse::<u32>().ok()
}

fn parse_cms_f32(raw: &str) -> Option<f32> {
    let v = raw.trim().parse::<f32>().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

fn parse_cms_pct(raw: &str) -> Option<u8> {
    let cleaned = raw.trim().trim_end_matches('%');
    let v = cleaned.parse::<f32>().ok()?;
    if !v.is_finite() || !(0.0..=100.0).contains(&v) {
        return None;
    }
    Some(v.round() as u8)
}

fn normalize_zip5(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).take(5).collect();
    (digits.len() == 5).then_some(digits)
}

fn normalize_phone_digits(raw: &str) -> Option<String> {
    let main = raw.split(['x', 'X']).next().unwrap_or(raw);
    let mut digits: String = main.chars().filter(char::is_ascii_digit).collect();
    if digits.len() == 11 && digits.starts_with('1') {
        digits.remove(0);
    }
    (digits.len() == 10).then_some(digits)
}

fn normalize_text(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_street(raw: &str) -> String {
    let tokens: Vec<String> = normalize_text(raw)
        .split_whitespace()
        .map(|t| match t {
            "street" => "st",
            "avenue" => "ave",
            "boulevard" => "blvd",
            "road" => "rd",
            "drive" => "dr",
            "lane" => "ln",
            "court" => "ct",
            "parkway" => "pkwy",
            "highway" => "hwy",
            "north" => "n",
            "south" => "s",
            "east" => "e",
            "west" => "w",
            other => other,
        })
        .map(str::to_string)
        .collect();
    tokens.into_iter().take(4).collect::<Vec<_>>().join(" ")
}

fn significant_name_tokens_excluding(raw: &str, city_norm: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the",
        "of",
        "and",
        "for",
        "at",
        "in",
        "inc",
        "llc",
        "corp",
        "group",
        "authority",
        "hospital",
        "medical",
        "center",
        "health",
        "healthcare",
        "behavioral",
        "mental",
        "psychiatric",
        "psychotherapist",
        "psychotherapists",
        "counseling",
        "therapy",
        "treatment",
        "recovery",
        "services",
        "clinic",
        "system",
        "network",
        "regional",
        "community",
        "memorial",
        "county",
        "valley",
        "mountain",
        "north",
        "south",
        "east",
        "west",
        "central",
    ];
    let city_tokens: Vec<&str> = city_norm.split_whitespace().collect();
    let mut out: Vec<String> = normalize_text(raw)
        .split_whitespace()
        .filter(|t| t.len() >= 3 && !STOP.contains(t) && !city_tokens.contains(t))
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

fn name_tokens_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let shared = a.iter().filter(|t| b.contains(t)).count();
    let min_len = a.len().min(b.len());
    (min_len >= 2 && shared >= 2) || (min_len == 1 && shared == 1 && a[0].len() >= 6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Address;

    #[test]
    fn parses_joins_and_matches_cms_hospital_hcahps_and_ipfqr() {
        let hosp_csv = "\
Facility ID,Facility Name,Address,City/Town,State,ZIP Code,Telephone Number,Hospital overall rating
060001,DENVER BEHAVIORAL HOSPITAL,1000 MAIN STREET,DENVER,CO,80202,(303) 555-0199,4
";
        let hcahps_csv = "\
Facility ID,Facility Name,Address,City/Town,State,ZIP Code,Telephone Number,HCAHPS Measure ID,Patient Survey Star Rating,Number of Completed Surveys
060001,DENVER BEHAVIORAL HOSPITAL,1000 MAIN STREET,DENVER,CO,80202,(303) 555-0199,H_STAR_RATING,3,412
060001,DENVER BEHAVIORAL HOSPITAL,1000 MAIN STREET,DENVER,CO,80202,(303) 555-0199,H_CLEAN_STAR_RATING,4,412
";
        let ipfqr_csv = "\
Facility ID,Facility Name,Address,City/Town,State,ZIP Code,HBIPS-2 Overall Rate Per 1000,HBIPS-3 Overall Rate Per 1000,FAPH-30 %
060001,DENVER BEHAVIORAL HOSPITAL,1000 MAIN STREET,DENVER,CO,80202,0.42,0.15,74
";
        let by_state = parse_and_join_cms_csvs(hosp_csv, hcahps_csv, ipfqr_csv).expect("cms join");
        let co = by_state.get("CO").expect("CO rows");
        assert_eq!(co.len(), 1);
        assert_eq!(co[0].overall_stars, Some(4));
        assert_eq!(co[0].hcahps_stars, Some(3));
        assert_eq!(co[0].hcahps_survey_count, Some(412));
        assert_eq!(co[0].ipfqr_restraint_rate, Some(0.42));
        assert_eq!(co[0].ipfqr_seclusion_rate, Some(0.15));
        assert_eq!(co[0].ipfqr_followup_30d_pct, Some(74));

        let mut catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![Facility {
                id: Some("co-80202-denver-behavioral".to_string()),
                name: "Denver Behavioral Hospital".to_string(),
                site_name: None,
                address: Address {
                    street: Some("1000 Main St".to_string()),
                    street2: None,
                    city: "Denver".to_string(),
                    state: "CO".to_string(),
                    zip: "80202".to_string(),
                },
                phone: Some("303-555-0199".to_string()),
                website: None,
                location: None,
                care: Vec::new(),
                settings: Vec::new(),
                payments: Vec::new(),
                groups: Vec::new(),
                lifestyle: Default::default(),
                staff_licenses: Vec::new(),
                modalities: Vec::new(),
                staffing_profile: None,
                state_licenses: Vec::new(),
                reviews: None,
                enrichment: None,
            }],
            staff_network: Vec::new(),
        };

        let summary = apply_cms_quality_to_catalog(&mut catalog, co, "2026-12-14");
        assert_eq!(summary.facilities_matched, 1);
        assert_eq!(summary.with_hcahps, 1);
        assert_eq!(summary.with_ipfqr, 1);
        let rev = catalog.facilities[0]
            .reviews
            .as_ref()
            .expect("reviews attached");
        assert_eq!(rev.cms_overall_stars, Some(4));
        assert_eq!(rev.cms_patient_survey_stars, Some(3));
        assert_eq!(rev.cms_survey_count, Some(412));
        assert_eq!(rev.ipfqr_followup_30d_pct, Some(74));
        assert_eq!(
            rev.medicare_care_compare_url().as_deref(),
            Some("https://www.medicare.gov/care-compare/details/hospital/060001")
        );
    }

    #[test]
    fn cms_matcher_rejects_unrelated_outpatient_office_in_same_zip() {
        let cms = vec![CmsFacilityQuality {
            ccn: "060049".to_string(),
            name: "UCHEALTH YAMPA VALLEY MEDICAL CENTER".to_string(),
            street: "1024 CENTRAL PARK DR".to_string(),
            city: "STEAMBOAT SPRINGS".to_string(),
            state: "CO".to_string(),
            zip5: "80487".to_string(),
            phone_digits: Some("9708791322".to_string()),
            overall_stars: Some(4),
            hcahps_stars: Some(4),
            hcahps_survey_count: Some(170),
            ipfqr_restraint_rate: None,
            ipfqr_seclusion_rate: None,
            ipfqr_followup_30d_pct: None,
            has_ipfqr: false,
        }];
        let mut catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![Facility {
                id: Some("co-80487-yampa-psych".to_string()),
                name: "Yampa Valley Psychotherapist LLC".to_string(),
                site_name: None,
                address: Address {
                    street: Some("810 Lincoln Avenue".to_string()),
                    street2: None,
                    city: "Steamboat Springs".to_string(),
                    state: "CO".to_string(),
                    zip: "80487".to_string(),
                },
                phone: Some("970-877-7089".to_string()),
                website: None,
                location: None,
                care: Vec::new(),
                settings: vec![crate::schema::Setting::Outpatient],
                payments: Vec::new(),
                groups: Vec::new(),
                lifestyle: Default::default(),
                staff_licenses: Vec::new(),
                modalities: Vec::new(),
                staffing_profile: None,
                state_licenses: Vec::new(),
                reviews: None,
                enrichment: None,
            }],
            staff_network: Vec::new(),
        };
        let summary = apply_cms_quality_to_catalog(&mut catalog, &cms, "2026-12-14");
        assert_eq!(summary.facilities_matched, 0);
        assert!(catalog.facilities[0].reviews.is_none());
    }
}
