//! Pure domain types, embedded verified snapshot, and runtime bundle pins for Voice Lab.

use serde::{Deserialize, Serialize};

/// Maximum allowed byte length for any individual staged runtime bundle file.
pub const RUNTIME_MAX_FILE_BYTES: u64 = 8_000_000;

/// Pinned five-file local Voice Lab runtime bundle: `(filename, mime_type, sha256_hex)`.
pub const RUNTIME_FILES: [(&str, &str, &str); 5] = [
    (
        "controller.wasm",
        "application/wasm",
        "9587510d1610f6eb0631bd164d089b3ecd84fbd9d8f5a7abdb0cfe778696cdc5",
    ),
    (
        "audiocpp_cli.js",
        "text/javascript",
        "f722c8feffc00553a6f5bdfbdbc0b56470ae2688d86ffc165387574e4cbf3047",
    ),
    (
        "audiocpp_cli.wasm",
        "application/wasm",
        "33053b77a2ddb4d7173792e66caa4e2892d4a71b79923b9adb88abe06c6d5ad0",
    ),
    (
        "target.wav",
        "audio/wav",
        "13d4c957156acd5f87457bc20c28edb4681cbf63c21f6fbce1c0855bd97ca01a",
    ),
    (
        "notices.txt",
        "text/plain; charset=utf-8",
        "135964b3c26b2f7568a437cec19d8f178b4e70e006a225d6c4eaffe68f8fe7c9",
    ),
];

/// Verified Voice Lab benchmark and blind-listening snapshot.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Snapshot {
    pub engines: Vec<Engine>,
    pub live: Vec<Replay>,
    pub lines: Vec<Line>,
    pub reference: Reference,
}

/// Summary metrics for a single TTS engine setup across all trial cohorts.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Engine {
    pub id: String,
    pub full: Summary,
    pub paced: Summary,
    pub cold: Summary,
}

/// Aggregate timing and quality measurements for one trial cohort.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Summary {
    pub runs: usize,
    pub min_first_s: f64,
    pub median_first_s: f64,
    pub max_first_s: f64,
    pub median_rtf: f64,
    pub median_gap_ms: usize,
    pub asr_mismatches: usize,
    pub median_similarity: Option<f64>,
}

/// Five-minute live replay delay trace for one MeanVC2 buffer configuration.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Replay {
    pub configuration: String,
    pub delays_ms: Vec<f64>,
    pub underruns: usize,
}

/// One blind-listening prompt line and its engine comparison pairs.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Line {
    pub id: String,
    pub text: String,
    pub pairs: Vec<Pair>,
}

/// Reference recording transcript and relative clip path.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Reference {
    pub text: String,
    pub clip: String,
}

/// Ordered A/B presentation pair for blind listening.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Pair {
    pub a: Take,
    pub b: Take,
}

/// Single rendered clip inside a blind-listening pair.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Take {
    pub engine: String,
    pub clip: String,
}

/// Load the committed, verified Voice Lab snapshot JSON.
pub fn snapshot() -> Snapshot {
    serde_json::from_str(include_str!(
        "../../../../../public/voice-lab/snapshot.json"
    ))
    .expect("verified Voice Lab snapshot")
}

/// Human-readable display name for an engine identifier.
pub fn engine_name(id: &str) -> &'static str {
    match id {
        "direct" => "Standalone OmniVoice",
        "omnivoice" => "Voicebox + OmniVoice",
        "chatterbox_turbo" => "Voicebox + Chatterbox Turbo",
        _ => unreachable!("unknown engine"),
    }
}

/// Human-readable display name for a live replay configuration identifier.
pub fn replay_name(id: &str) -> &'static str {
    match id {
        "timer" => "Independent timer",
        "capture380" => "380 ms capture buffer",
        "capture320" => "320 ms capture buffer",
        _ => unreachable!("unknown replay"),
    }
}

/// Linear interpolation matching numpy.percentile, including even sample counts.
pub fn percentile(values: impl Iterator<Item = f64>, fraction: f64) -> f64 {
    let mut sorted: Vec<_> = values.collect();
    sorted.sort_by(f64::total_cmp);
    let rank = (sorted.len() - 1) as f64 * fraction;
    let low = sorted[rank.floor() as usize];
    low + (sorted[rank.ceil() as usize] - low) * rank.fract()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn release_cohorts_and_blind_key_match_the_experiment() {
        let data = snapshot();
        assert_eq!(data.engines.len(), 3);
        for (e, (median, rtf, flags, similarity, paced, cold)) in data.engines.iter().zip([
            (1.174, 0.259, 0, 0.831, 1.457, 8.652),
            (1.441, 0.349, 1, 0.843, 1.749, 4.752),
            (1.622, 0.476, 2, 0.824, 1.242, 10.814),
        ]) {
            assert_eq!((e.full.runs, e.paced.runs, e.cold.runs), (20, 5, 1));
            assert_eq!(
                (
                    e.full.median_first_s,
                    e.full.median_rtf,
                    e.full.asr_mismatches,
                    e.full.median_similarity
                ),
                (median, rtf, flags, Some(similarity))
            );
            assert_eq!(
                (e.paced.median_first_s, e.cold.median_first_s),
                (paced, cold)
            );
            assert_eq!(e.full.median_gap_ms, 0);
        }
        assert_eq!(data.engines[2].paced.median_gap_ms, 86);
        assert_eq!(data.live.len(), 3);
        for (run, (late, underruns)) in data.live.iter().zip([(11, 18), (49, 0), (52, 6)]) {
            assert_eq!(run.delays_ms.len(), 97);
            assert_eq!(run.delays_ms.iter().filter(|&&v| v > 500.).count(), late);
            assert_eq!(run.underruns, underruns);
        }
        assert_eq!(data.lines.len(), 5);
        let mut clips = HashSet::new();
        for line in &data.lines {
            assert_eq!(line.pairs.len(), 6);
            for turns in line.pairs.chunks_exact(2) {
                let [one, two] = turns else { unreachable!() };
                assert_ne!(one.a.engine, one.b.engine);
                assert_eq!(one.a.clip, two.b.clip);
                assert_eq!(one.b.clip, two.a.clip);
                clips.extend([&one.a.clip, &one.b.clip]);
            }
        }
        assert_eq!(clips.len(), 15);
    }

    #[test]
    fn percentile_matches_linear_interpolation() {
        let vals = [10.0, 20.0, 30.0, 40.0];
        assert!((percentile(vals.into_iter(), 0.0) - 10.0).abs() < 1e-12);
        assert!((percentile(vals.into_iter(), 0.5) - 25.0).abs() < 1e-12);
        assert!((percentile(vals.into_iter(), 1.0) - 40.0).abs() < 1e-12);
    }

    #[test]
    fn runtime_pins_are_five_unique_sha256_digests() {
        assert_eq!(RUNTIME_FILES.len(), 5);
        let names: HashSet<_> = RUNTIME_FILES.iter().map(|f| f.0).collect();
        assert_eq!(names.len(), 5);
        for (_, mime, pin) in RUNTIME_FILES {
            assert!(!mime.is_empty());
            assert_eq!(pin.len(), 64);
            assert!(pin
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        }
    }
}
