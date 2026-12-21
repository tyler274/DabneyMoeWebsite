//! Deterministic synthetic six-month Abbott Lingo CGM trace and check-in generator.
//!
//! 1:1 port of the legacy Python generator `scripts/gen-sample-lingo.py`, using the
//! same SplitMix64 seed, constants, sensor gap schedule, meal response curves, and
//! check-in scoring so generated CSVs match byte for byte.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

const SEED: u64 = 0x004C_494E_474F;
const DAYS: i64 = 183;
const STEP_MIN: i64 = 5;
const TZ_OFFSET_SECS: i32 = -7 * 3600;
pub const TRACE_FILE: &str = "sample-lingo-6mo.csv";
pub const CHECKINS_FILE: &str = "sample-lingo-6mo-checkins.csv";
const HEADER: &str =
    "Time of Glucose Reading [T=(local time) +/- (time zone offset)], Measurement(mg/dL)";
const CHECKINS_HEADER: &str = "recorded_at,mood,anxiety,energy,sleep_hours,phq9,gad7,note";

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn unit(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    fn normal(&mut self) -> f64 {
        let u = self.unit().max(1e-12);
        let v = self.unit();
        (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()
    }
}

/// Match Python's banker's rounding (`round(x)` ties-to-even).
fn py_round_i64(x: f64) -> i64 {
    x.round_ties_even() as i64
}

fn tz_offset() -> FixedOffset {
    FixedOffset::east_opt(TZ_OFFSET_SECS).expect("valid -07:00 offset")
}

fn end_timestamp() -> DateTime<FixedOffset> {
    let dt = NaiveDate::from_ymd_opt(2026, 11, 20)
        .expect("valid date")
        .and_hms_opt(3, 48, 0)
        .expect("valid time");
    dt.and_local_timezone(tz_offset())
        .single()
        .expect("fixed offset is unambiguous")
}

fn sensor_gaps(rng: &mut SplitMix64) -> Vec<(i64, i64)> {
    let mut gaps = Vec::new();
    let max_change = (DAYS - 2) / 14;
    for change in 1..=max_change {
        let start = change * 14 * 1440 + (rng.between(8.0, 20.0) * 60.0) as i64;
        let len = (rng.between(11.0, 19.0) * 60.0) as i64;
        gaps.push((start, len));
    }
    gaps.push((118 * 1440 + 20 * 60, 282 * 60 + 50));
    for _ in 0..6 {
        let start = (rng.between(1.0, (DAYS - 2) as f64) * 1440.0) as i64;
        let len = rng.between(35.0, 110.0) as i64;
        gaps.push((start, len));
    }
    gaps
}

fn meal_rise(minutes_after: f64, size: f64) -> f64 {
    if minutes_after <= 0.0 {
        return 0.0;
    }
    let x = minutes_after / 60.0;
    size * x * (1.0 - x).exp()
}

fn meals(rng: &mut SplitMix64, start: DateTime<FixedOffset>) -> Vec<(DateTime<FixedOffset>, f64)> {
    let offset = tz_offset();
    let mut out = Vec::new();
    for day in -1..=DAYS {
        let midnight_date = start.date_naive() + Duration::days(day);
        let midnight = NaiveDateTime::new(
            midnight_date,
            NaiveTime::from_hms_opt(0, 0, 0).expect("midnight"),
        )
        .and_local_timezone(offset)
        .single()
        .expect("fixed offset is unambiguous");
        for (hour, spread, lo, hi) in [
            (8.0, 0.7, 60.0, 110.0),
            (13.0, 0.8, 80.0, 150.0),
            (19.0, 1.0, 90.0, 160.0),
        ] {
            let offset_hours = hour + rng.between(-spread, spread);
            let offset_us = (offset_hours * 3_600_000_000.0).round_ties_even() as i64;
            let when = midnight + Duration::microseconds(offset_us);
            out.push((when, rng.between(lo, hi)));
        }
        if rng.unit() < 0.5 {
            let offset_hours = 22.5 + rng.between(-0.6, 0.6);
            let offset_us = (offset_hours * 3_600_000_000.0).round_ties_even() as i64;
            let when = midnight + Duration::microseconds(offset_us);
            out.push((when, rng.between(50.0, 100.0)));
        }
    }
    out
}

fn trace(
    rng: &mut SplitMix64,
    start: DateTime<FixedOffset>,
    gaps: &[(i64, i64)],
) -> Vec<(DateTime<FixedOffset>, i64)> {
    let eaten = meals(rng, start);
    let baseline: Vec<f64> = (0..(DAYS + 2))
        .map(|d| rng.between(150.0, 185.0) + 12.0 - 20.0 * (d as f64) / (DAYS as f64))
        .collect();
    let mut noise = 0.0;
    let mut drift = 0.0;
    let mut rows = Vec::new();
    let mut meal_idx = 0usize;
    let total_steps = (DAYS * 1440) / STEP_MIN;

    for i in 0..total_steps {
        let elapsed = i * STEP_MIN;
        let at = start + Duration::minutes(elapsed);
        noise = 0.85 * noise + 2.2 * rng.normal();
        drift = 0.99 * drift + 4.0 * rng.normal();
        if gaps
            .iter()
            .any(|&(s, length)| s <= elapsed && elapsed < s + length)
        {
            continue;
        }
        let clock = (at.hour() * 60 + at.minute()) as f64;
        let day = (elapsed as f64) / 1440.0;
        let mut g = baseline[day as usize] + 12.0 * (day * 0.9).sin();
        g += 22.0 * (-((clock - 330.0) / 75.0).powi(2)).exp();
        while meal_idx < eaten.len()
            && (at - eaten[meal_idx].0).num_seconds() as f64 / 60.0 >= 420.0
        {
            meal_idx += 1;
        }
        let slice_end = (meal_idx + 6).min(eaten.len());
        for &(when, size) in &eaten[meal_idx..slice_end] {
            let after = (at - when).num_microseconds().unwrap_or(0) as f64 / 60_000_000.0;
            if after > -10.0 && after < 420.0 {
                g += meal_rise(after, size);
                if size > 130.0 {
                    g -= 0.9 * size * (-((after - 210.0) / 55.0).powi(2)).exp();
                }
            }
        }
        rows.push((at, py_round_i64(g + drift + noise)));
    }
    rows
}

fn lingo_cells(
    rows: &[(DateTime<FixedOffset>, i64)],
    rng: &mut SplitMix64,
) -> Vec<(DateTime<FixedOffset>, String)> {
    let mut out = Vec::with_capacity(rows.len());
    let mut out_of_range_left = 0i64;
    for (idx, &(at, g)) in rows.iter().enumerate() {
        if g > 200 {
            if idx > 0 && out_of_range_left == 0 && rng.unit() < 0.012 {
                out_of_range_left = 1 + (rng.unit() * 6.0) as i64;
            }
            if out_of_range_left > 0 {
                out_of_range_left -= 1;
                out.push((at, "Out of range".to_string()));
            } else {
                out.push((at, "201".to_string()));
            }
        } else {
            out_of_range_left = 0;
            let cell = if g < 55 {
                "54".to_string()
            } else {
                g.to_string()
            };
            out.push((at, cell));
        }
    }
    out
}

fn clamp_score(value: f64, lo: i64, hi: i64) -> i64 {
    py_round_i64(value).clamp(lo, hi)
}

fn checkins(
    rows: &[(DateTime<FixedOffset>, i64)],
    rng: &mut SplitMix64,
    start: DateTime<FixedOffset>,
    end: DateTime<FixedOffset>,
) -> Vec<String> {
    let by_time: HashMap<DateTime<FixedOffset>, i64> = rows.iter().copied().collect();
    let mut out = Vec::new();
    let mut day = 0.4f64;
    let mut next_scales = 0.0f64;
    let offset = tz_offset();

    while day < (DAYS as f64) - 0.1 {
        let day_us = (day * 86_400_000_000.0).round_ties_even() as i64;
        let base_at = start + Duration::microseconds(day_us);
        let hour = rng.between(7.0, 23.0) as u32;
        let minute = (start.minute() + 5 * (rng.between(0.0, 11.0) as u32)) % 60;
        let at = NaiveDateTime::new(
            base_at.date_naive(),
            NaiveTime::from_hms_opt(hour, minute, 0).expect("valid check-in time"),
        )
        .and_local_timezone(offset)
        .single()
        .expect("fixed offset is unambiguous");

        day += rng.between(1.0, 4.0);
        if at >= end {
            break;
        }
        let progress = (at - start).num_seconds() as f64 / ((DAYS * 86_400) as f64);
        let mut recent = Vec::new();
        for m in (0..125).step_by(5) {
            if let Some(&val) = by_time.get(&(at - Duration::minutes(m))) {
                recent.push(val);
            }
        }
        let now = recent.first().copied();
        let mut mood = 4.6 + 2.4 * progress + 0.8 * rng.normal();
        let mut anxiety = 6.4 - 2.6 * progress + 0.8 * rng.normal();
        let mut energy = 4.8 + 1.8 * progress + 0.8 * rng.normal();
        let note = match now {
            None => "Between sensors so no glucose to compare.",
            Some(g) if g < 70 => {
                mood -= 2.0;
                anxiety += 3.0;
                energy -= 1.5;
                "Shaky and on edge as glucose dropped toward the sensor floor."
            }
            Some(g) if g <= 140 => {
                mood += 1.0;
                anxiety -= 1.0;
                energy += 1.0;
                "Steady and clear-headed while in range."
            }
            Some(_) => {
                let min_r = recent.iter().copied().min().unwrap_or(0);
                let max_r = recent.iter().copied().max().unwrap_or(0);
                if max_r - min_r > 100 {
                    mood -= 1.0;
                    anxiety += 1.5;
                    "Irritable through a sharp swing after eating."
                } else if recent.iter().all(|&g| g > 200) {
                    mood -= 1.0;
                    anxiety += 1.0;
                    energy -= 2.0;
                    "Foggy and flat after hours pinned at the sensor ceiling."
                } else {
                    "Running high but holding steady."
                }
            }
        };
        let (phq9_str, gad7_str) = if day >= next_scales {
            next_scales = day + 14.0;
            let phq9 = clamp_score(13.0 - 7.0 * progress + 1.5 * rng.normal(), 0, 27);
            let gad7 = clamp_score(12.0 - 6.0 * progress + 1.5 * rng.normal(), 0, 21);
            (phq9.to_string(), gad7.to_string())
        } else {
            (String::new(), String::new())
        };
        let sleep = py_round_i64(rng.between(5.5, 8.5) * 2.0) as f64 / 2.0;
        out.push(format!(
            "{},{},{},{},{:.1},{},{},{}",
            at.format("%Y-%m-%d %H:%M"),
            clamp_score(mood, 1, 10),
            clamp_score(anxiety, 1, 10),
            clamp_score(energy, 1, 10),
            sleep,
            phq9_str,
            gad7_str,
            note
        ));
    }
    out
}

/// Generate both synthetic CSV payloads in memory without writing to disk.
#[must_use]
pub fn generate_sample_lingo() -> (String, String) {
    let mut rng = SplitMix64::new(SEED);
    let end = end_timestamp();
    let start = end - Duration::days(DAYS) + Duration::minutes(STEP_MIN);
    let gaps = sensor_gaps(&mut rng);
    let rows = trace(&mut rng, start, &gaps);
    let cells = lingo_cells(&rows, &mut rng);

    let mut trace_lines = Vec::with_capacity(cells.len() + 1);
    trace_lines.push(HEADER.to_string());
    for (at, cell) in cells.iter().rev() {
        trace_lines.push(format!("{}-07:00,{cell}", at.format("%Y-%m-%dT%H:%M")));
    }
    let trace_csv = format!("{}\n", trace_lines.join("\n"));

    let mut checkin_lines = vec![CHECKINS_HEADER.to_string()];
    checkin_lines.extend(checkins(&rows, &mut rng, start, end));
    let checkins_csv = format!("{}\n", checkin_lines.join("\n"));

    (trace_csv, checkins_csv)
}

/// Write `sample-lingo-6mo.csv` and `sample-lingo-6mo-checkins.csv` to `out_dir`.
pub fn write_sample_lingo(out_dir: &Path) -> std::io::Result<(usize, usize)> {
    fs::create_dir_all(out_dir)?;
    let (trace_csv, checkins_csv) = generate_sample_lingo();
    fs::write(out_dir.join(TRACE_FILE), &trace_csv)?;
    fs::write(out_dir.join(CHECKINS_FILE), &checkins_csv)?;
    Ok((
        trace_csv.lines().count().saturating_sub(1),
        checkins_csv.lines().count().saturating_sub(1),
    ))
}
