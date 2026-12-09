//! The parts of a YouTube video that viewers replayed most (Y4b, decision M4 of
//! `docs/changes/youtube-metadata.md`), read from the stored replay curve `metadata.heatmap`
//! (`{start, end, value}`, 100 points normalised 0 to 1).
//!
//! A pure function of the stored source: the label is decided at render time, so it follows edits
//! and re-renders and nothing is written to `lecture.json`. It measures viewer behaviour, not
//! importance.

use serde_json::Value;

/// A counted part of the video, in seconds, with its highest curve value.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub start: f64,
    pub end: f64,
    pub peak: f64,
}

/// The opening is skipped: viewers start, scrub and leave there, so its replay value says little.
/// Y0 found the first 5% higher than the rest in only 5 of 15 curves, and never a useful peak.
pub const SKIP_OPENING_SHARE: f64 = 0.05;
/// A point counts when its value is at least this many times the mean of the rest of the curve
/// (the points after the opening). Y0: 1.5 x mean marked too much; 2 x mean kept clear peaks.
pub const MEAN_FACTOR: f64 = 2.0;
/// ...and at least this value. With a low baseline (one podcast had a mean of 0.058) twice the
/// mean is small, and a factor alone marked many small bumps; 0.6 kept only clear peaks in Y0.
pub const FLOOR: f64 = 0.6;
/// Parts closer than this share of the video's length are one part: a peak with a short dip is one
/// moment for a viewer. Y0 used 2%; with it the sample had 0 to 4 parts per video (median 2).
pub const MERGE_GAP_SHARE: f64 = 0.02;
/// At most this many parts, the highest first: the label must stay rare to mean something
/// (decision M4: "at most five per video"). In Y0 the parts covered at most 7% of a video.
pub const MAX_PARTS: usize = 5;

/// The counted parts of a YouTube source, highest first, or none for imported files, sources
/// without a YouTube id and sources without a curve (old pieces, videos with few views).
///
/// The rule set from Y0: ignore the first 5%; a point counts when its value is at least
/// max(2 x mean of the rest, 0.6); neighbouring counted points form one part; parts closer than
/// 2% of the duration merge; keep at most 5, highest first. Y0's script compared with ">"; the
/// spec says "at least", which this follows (no real curve in the sample sits exactly on the bar).
pub fn counted_parts(source: &Value) -> Vec<Part> {
    if source.get("origin").and_then(Value::as_str) == Some("import")
        || !source
            .get("video_id")
            .and_then(Value::as_str)
            .is_some_and(crate::source_card::is_video_id)
    {
        return Vec::new();
    }
    let Some(metadata) = source.get("metadata") else {
        return Vec::new();
    };
    let mut points: Vec<(f64, f64, f64)> = metadata
        .get("heatmap")
        .and_then(Value::as_array)
        .map(|points| {
            points
                .iter()
                .filter_map(|point| {
                    let start = point.get("start")?.as_f64()?;
                    let end = point.get("end")?.as_f64()?;
                    let value = point.get("value")?.as_f64()?;
                    (start.is_finite() && end.is_finite() && value.is_finite() && end >= start)
                        .then_some((start, end, value))
                })
                .collect()
        })
        .unwrap_or_default();
    if points.is_empty() {
        return Vec::new();
    }
    points.sort_by(|left, right| left.0.total_cmp(&right.0));
    // A stored length must be plausible, or the source is ignored (Y6, review L5); without a
    // stored length the curve's end stands in for it.
    let duration = match metadata.get("duration") {
        None | Some(Value::Null) => points.iter().map(|point| point.1).fold(0.0, f64::max),
        Some(stored) => match crate::source_card::plausible_length(stored) {
            Some(seconds) => seconds,
            None => return Vec::new(),
        },
    };
    let rest: Vec<&(f64, f64, f64)> = points
        .iter()
        .filter(|point| point.0 >= SKIP_OPENING_SHARE * duration)
        .collect();
    if rest.is_empty() {
        return Vec::new();
    }
    let mean = rest.iter().map(|point| point.2).sum::<f64>() / rest.len() as f64;
    let bar = (MEAN_FACTOR * mean).max(FLOOR);
    // Runs of neighbouring points at or above the bar.
    let mut runs: Vec<Part> = Vec::new();
    let mut open = false;
    for (start, end, value) in rest {
        if *value >= bar {
            match runs.last_mut() {
                Some(run) if open => {
                    run.end = *end;
                    run.peak = run.peak.max(*value);
                }
                _ => runs.push(Part { start: *start, end: *end, peak: *value }),
            }
            open = true;
        } else {
            open = false;
        }
    }
    let gap = MERGE_GAP_SHARE * duration;
    let mut parts: Vec<Part> = Vec::new();
    for run in runs {
        match parts.last_mut() {
            Some(last) if run.start - last.end <= gap => {
                last.end = run.end;
                last.peak = last.peak.max(run.peak);
            }
            _ => parts.push(run),
        }
    }
    // Stable: equal peaks keep their order in the video.
    parts.sort_by(|left, right| right.peak.total_cmp(&left.peak));
    parts.truncate(MAX_PARTS);
    parts
}

/// True when the passage from `start` to `end` (seconds) shares time with a counted part. Touching
/// ends do not count; a passage with no length counts when it lies inside a part.
pub fn overlaps(parts: &[Part], start: f64, end: f64) -> bool {
    let end = end.max(start);
    parts.iter().any(|part| {
        if end == start {
            part.start <= start && start < part.end
        } else {
            start < part.end && end > part.start
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn youtube(metadata: Value) -> Value {
        json!({"video_id": "0jspaMLxBig", "origin": "generated_captions", "metadata": metadata})
    }

    /// Trimmed from the Y0 data (`y0-data/data/<id>.json`, read only): duration and heatmap as Y1 stores them.
    fn trimmed(video_id: &str) -> Value {
        let all: Value = serde_json::from_str(include_str!("testdata/heatmaps.json")).unwrap();
        youtube(all[video_id].clone())
    }

    fn spans(parts: &[Part]) -> Vec<(f64, f64)> {
        parts.iter().map(|part| ((part.start * 100.0).round() / 100.0, (part.end * 100.0).round() / 100.0)).collect()
    }

    /// The real curves reproduce the Y0 counts of the rule max(2 x mean, 0.6): 0jspaMLxBig 4,
    /// TG9OI67kqRE 3, XG1W44qfbYY 2, Q7SDQtcqGiA 2, TjPFZaMe2yw 0; a video without a curve has none.
    #[test]
    fn real_curves_give_the_y0_counts() {
        let info: Value = serde_json::from_str(include_str!("testdata/youtube_info.json")).unwrap();
        let lex = youtube(Value::Object(crate::downloader::video_metadata(&info["0jspaMLxBig"])));
        assert_eq!(
            spans(&counted_parts(&lex)),
            [(4226.5, 4280.0), (3531.0, 3584.5), (1765.5, 1819.0), (2728.5, 2782.0)],
            "highest first"
        );
        assert_eq!(spans(&counted_parts(&trimmed("TG9OI67kqRE"))), [(2754.29, 2790.06), (3255.07, 3326.61), (643.86, 679.63)]);
        assert_eq!(spans(&counted_parts(&trimmed("XG1W44qfbYY"))), [(499.68, 513.56), (451.1, 464.98)]);
        assert_eq!(spans(&counted_parts(&trimmed("Q7SDQtcqGiA"))), [(509.6, 529.2), (1234.8, 1254.4)]);
        assert_eq!(counted_parts(&trimmed("TjPFZaMe2yw")), [], "a short talk with an even curve");
        assert_eq!(counted_parts(&trimmed("A_bM9IkzSGY")), [], "no curve");
        assert_eq!(counted_parts(&youtube(json!({"author": "Channel"}))), [], "an old piece");
    }

    #[test]
    fn imported_files_and_other_ids_have_no_parts() {
        let mut imported = trimmed("TG9OI67kqRE");
        imported["origin"] = json!("import");
        assert_eq!(counted_parts(&imported), []);
        let mut no_id = trimmed("TG9OI67kqRE");
        no_id["video_id"] = Value::Null;
        assert_eq!(counted_parts(&no_id), []);
    }

    fn curve(values: &[f64]) -> Value {
        let points: Vec<Value> = values
            .iter()
            .enumerate()
            .map(|(index, value)| json!({"start": index as f64 * 10.0, "end": index as f64 * 10.0 + 10.0, "value": value}))
            .collect();
        youtube(json!({"duration": values.len() as f64 * 10.0, "heatmap": points}))
    }

    /// Y6 (review L5): a stored length that is not a finite number of seconds from 1 s to
    /// 24 hours makes the rule ignore the source; a missing length still uses the curve's end.
    #[test]
    fn an_absurd_length_gives_no_parts() {
        let mut values = vec![0.1; 100];
        values[50] = 1.0;
        let good = curve(&values);
        assert_eq!(counted_parts(&good).len(), 1);
        for duration in [json!(1e300), json!(0), json!(-5), json!(0.5), json!(86_401), json!("480"), json!("NaN")] {
            let mut source = good.clone();
            source["metadata"]["duration"] = duration.clone();
            assert_eq!(counted_parts(&source), [], "{duration}");
        }
        let mut missing = good.clone();
        missing["metadata"].as_object_mut().unwrap().remove("duration");
        assert_eq!(counted_parts(&missing).len(), 1, "no stored length");
        missing["metadata"]["duration"] = Value::Null;
        assert_eq!(counted_parts(&missing).len(), 1, "a null length");
    }

    #[test]
    fn applies_each_number_of_the_rule() {
        // The opening 5% (here the first 5 points) is ignored, however high.
        let mut values = vec![0.1; 100];
        values[0] = 1.0;
        values[3] = 1.0;
        assert_eq!(counted_parts(&curve(&values)), []);
        // A low baseline does not make small bumps count: the floor is 0.6.
        values[50] = 0.5;
        assert_eq!(counted_parts(&curve(&values)), []);
        values[50] = 0.6;
        assert_eq!(spans(&counted_parts(&curve(&values))), [(500.0, 510.0)], "at least the floor counts");
        // A high baseline needs twice its mean.
        let mut busy = vec![0.4; 100];
        busy[60] = 0.75;
        assert_eq!(counted_parts(&curve(&busy)), [], "0.75 < 2 x mean");
        busy[60] = 0.95;
        assert_eq!(spans(&counted_parts(&curve(&busy))), [(600.0, 610.0)]);
        // Neighbouring points join; parts closer than 2% of the length (20 s here) merge, the peak is the highest.
        let mut close = vec![0.1; 100];
        close[20] = 0.7;
        close[21] = 0.9;
        close[23] = 0.8;
        close[40] = 0.7;
        let parts = counted_parts(&curve(&close));
        assert_eq!(spans(&parts), [(200.0, 240.0), (400.0, 410.0)]);
        assert_eq!(parts[0].peak, 0.9);
        // At most five, the highest first.
        let mut many = vec![0.1; 100];
        for (index, value) in [(10, 0.61), (20, 0.9), (30, 0.7), (40, 0.95), (50, 0.8), (60, 0.65), (70, 1.0)] {
            many[index] = value;
        }
        let parts = counted_parts(&curve(&many));
        assert_eq!(parts.iter().map(|part| part.peak).collect::<Vec<_>>(), [1.0, 0.95, 0.9, 0.8, 0.7]);
    }

    #[test]
    fn a_passage_overlaps_a_part_when_they_share_time() {
        let parts = [Part { start: 100.0, end: 120.0, peak: 1.0 }];
        assert!(overlaps(&parts, 90.0, 101.0));
        assert!(overlaps(&parts, 110.0, 130.0));
        assert!(overlaps(&parts, 105.0, 105.0), "a passage with no length inside the part");
        assert!(!overlaps(&parts, 80.0, 100.0), "ends where the part starts");
        assert!(!overlaps(&parts, 120.0, 130.0), "starts where the part ends");
        assert!(!overlaps(&[], 0.0, 1000.0));
    }
}
