//! A rough estimate of how long a page takes, shown on the start page after a link or a file is chosen.
//!
//! The estimate is `fixed part + rate x length of the source`. The fixed part is a built-in constant for the provider kind
//! and the output. The rate is the median rate of the pages this library made before with the same provider and output
//! (only runs that did not reuse cached stages, and only when there are at least `MIN_SAMPLES`); with less history, a
//! built-in rate. The numbers are rough: the page shows them rounded to 5 minutes.

use serde_json::Value;

/// History needs this many fresh runs before it replaces the built-in rate.
pub(crate) const MIN_SAMPLES: usize = 3;
/// A run on a source shorter than this says little about the rate.
const MIN_SOURCE_SECONDS: f64 = 60.0;

/// One finished run: the length of its source and the time the run took (the run did not reuse any cached stage).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sample {
    pub source_seconds: f64,
    pub run_seconds: f64,
}

/// The providers that run through a subscription tool are slower than the API providers.
fn is_subscription_tool(provider: &str) -> bool {
    matches!(provider, "codex" | "claude_code")
}

/// (fixed seconds, seconds per second of source) when there is not enough history. Built from the runs of the owner's own
/// library (a 27 minute video took about 20 minutes with Codex; a 30 second clip took 2.5 minutes with Claude Code).
fn default_parts(provider: &str, lecture: bool) -> (f64, f64) {
    let (fixed, rate) = if is_subscription_tool(provider) { (150.0, 0.6) } else { (90.0, 0.3) };
    if lecture {
        (fixed + 120.0, rate * 1.3)
    } else {
        (fixed, rate)
    }
}

/// The seconds of analysis for a source of this length, and where the rate came from ("history" or "default").
pub(crate) fn analysis_seconds(source_seconds: f64, provider: &str, lecture: bool, samples: &[Sample]) -> (f64, &'static str) {
    let (fixed, default_rate) = default_parts(provider, lecture);
    let mut rates: Vec<f64> = samples
        .iter()
        .filter(|sample| sample.source_seconds >= MIN_SOURCE_SECONDS && sample.run_seconds > fixed)
        .map(|sample| (sample.run_seconds - fixed) / sample.source_seconds)
        .collect();
    if rates.len() < MIN_SAMPLES {
        return (fixed + default_rate * source_seconds, "default");
    }
    rates.sort_by(|a, b| a.total_cmp(b));
    let middle = rates.len() / 2;
    let rate = if rates.len() % 2 == 1 { rates[middle] } else { (rates[middle - 1] + rates[middle]) / 2.0 };
    (fixed + rate * source_seconds, "history")
}

/// Extra seconds to turn a recording into text: a model on this computer is slow, a service in the cloud is fast.
pub(crate) fn transcription_seconds(service: &str, local_factor: f64, recording_seconds: f64) -> f64 {
    match service {
        "local" => recording_seconds * local_factor,
        _ => recording_seconds * 0.08 + 30.0,
    }
}

/// The length that a chosen file is worth, in seconds of speech. A recording uses its own length when known, else its size
/// at a typical bit rate; a transcript or a document uses its size at the pace of speech (about 14 characters a second;
/// a PDF or a Word file holds much more than text, so only a share of its size counts).
pub(crate) fn file_source_seconds(kind: &str, extension: &str, size: u64, seconds: Option<f64>) -> f64 {
    if let Some(seconds) = seconds.filter(|value| value.is_finite() && *value > 0.0) {
        return seconds;
    }
    let size = size as f64;
    match kind {
        "audio" => size / 16_000.0,
        "video" => size / 250_000.0,
        _ => match extension {
            "pdf" | "docx" => size * 0.15 / 14.0,
            _ => size / 14.0,
        },
    }
}

/// The length of a source that the pipeline read: the end of its last snippet.
pub(crate) fn source_seconds_of(source: &Value) -> Option<f64> {
    source
        .get("snippets")?
        .as_array()?
        .iter()
        .filter_map(|snippet| snippet.get("end").and_then(Value::as_f64))
        .filter(|end| end.is_finite() && *end > 0.0)
        .fold(None, |best: Option<f64>, end| Some(best.map_or(end, |value| value.max(end))))
}

/// The samples of the `run` objects that the worker saved with each page (see `worker::run_summary`), for one provider and
/// one output format. A run that reused cached stages is left out: it took less time than a whole run.
pub(crate) fn samples_of(metadata_texts: &[String], provider: &str, lecture: bool) -> Vec<Sample> {
    metadata_texts
        .iter()
        .filter_map(|text| serde_json::from_str::<Value>(text).ok())
        .filter_map(|metadata| {
            let run = metadata.get("run")?;
            let same_output = (metadata.get("output_format").and_then(Value::as_str) == Some("lecture")) == lecture;
            let same_provider = run.get("provider").and_then(Value::as_str) == Some(provider);
            let fresh = run.get("fresh").and_then(Value::as_bool) == Some(true);
            if !(same_output && same_provider && fresh) {
                return None;
            }
            Some(Sample {
                source_seconds: run.get("source_seconds")?.as_f64()?,
                run_seconds: run.get("seconds")?.as_f64()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn without_enough_history_the_built_in_rate_is_used() {
        let samples = [Sample { source_seconds: 1600.0, run_seconds: 1200.0 }];
        let (seconds, basis) = analysis_seconds(1620.0, "codex", false, &samples);
        assert_eq!(basis, "default");
        assert!((seconds - (150.0 + 0.6 * 1620.0)).abs() < 1e-9);
        let (lecture, _) = analysis_seconds(1620.0, "codex", true, &[]);
        assert!(lecture > seconds, "a lecture takes longer than a page");
        let (api, _) = analysis_seconds(1620.0, "deepseek", false, &[]);
        assert!(api < seconds, "an API provider is faster than a subscription tool");
    }

    #[test]
    fn three_runs_set_the_rate_by_their_median() {
        let samples: Vec<Sample> = [0.2, 1.0, 0.4]
            .iter()
            .map(|rate| Sample { source_seconds: 1000.0, run_seconds: 150.0 + rate * 1000.0 })
            .collect();
        let (seconds, basis) = analysis_seconds(2000.0, "codex", false, &samples);
        assert_eq!(basis, "history");
        assert!((seconds - (150.0 + 0.4 * 2000.0)).abs() < 1e-6);
    }

    #[test]
    fn short_sources_and_runs_below_the_fixed_part_are_not_counted() {
        let samples = [
            Sample { source_seconds: 30.0, run_seconds: 500.0 },
            Sample { source_seconds: 1000.0, run_seconds: 100.0 },
            Sample { source_seconds: 1000.0, run_seconds: 700.0 },
        ];
        assert_eq!(analysis_seconds(1000.0, "codex", false, &samples).1, "default");
    }

    #[test]
    fn a_file_is_worth_its_own_length_or_a_size_based_guess() {
        assert_eq!(file_source_seconds("audio", "mp3", 1, Some(600.0)), 600.0);
        assert_eq!(file_source_seconds("audio", "mp3", 16_000_000, None), 1000.0);
        assert_eq!(file_source_seconds("video", "mp4", 250_000_000, None), 1000.0);
        assert_eq!(file_source_seconds("transcript", "txt", 14_000, None), 1000.0);
        assert!(file_source_seconds("document", "pdf", 14_000_000, None) < file_source_seconds("document", "md", 14_000_000, None));
    }

    #[test]
    fn the_length_of_a_source_is_the_end_of_its_last_snippet() {
        let source = json!({"snippets": [{"end": 10.5}, {"end": 96.04}, {"text": "no time"}]});
        assert_eq!(source_seconds_of(&source), Some(96.04));
        assert_eq!(source_seconds_of(&json!({"snippets": []})), None);
    }

    #[test]
    fn samples_come_only_from_fresh_runs_of_the_same_provider_and_output() {
        let run = |provider: &str, fresh: bool, format: &str| {
            json!({"output_format": format, "run": {"provider": provider, "fresh": fresh, "seconds": 900.0, "source_seconds": 1500.0}}).to_string()
        };
        let texts = vec![
            run("codex", true, "page"),
            run("codex", false, "page"),
            run("claude_code", true, "page"),
            run("codex", true, "lecture"),
            "not json".to_string(),
            json!({"output_format": "page"}).to_string(),
        ];
        assert_eq!(samples_of(&texts, "codex", false), vec![Sample { source_seconds: 1500.0, run_seconds: 900.0 }]);
    }
}
