use std::path::PathBuf;
use std::sync::Arc;

use super::*;

/// A folder of its own for one test, gone when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let mut bytes = [0u8; 6];
        getrandom::getrandom(&mut bytes).unwrap();
        let random: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        // A space, Vietnamese letters, a quote and a percent sign: every path of these tests holds them.
        let folder = std::env::temp_dir().join(format!("distill sound 'Tiếng Việt' 100% %d {name} {random}"));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn placed(folder: &Folder, name: &str, start: f64) -> Placed {
    let path = folder.file(name);
    std::fs::write(&path, b"not read before the check").unwrap();
    Placed { path, start }
}

#[tokio::test]
async fn no_clips_is_sound_bad_and_leaves_nothing() {
    let folder = Folder::new("none");
    let error = track(&[], 10.0, &folder.file("sound.m4a"), None).await.unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("sound_bad", "There is no voice clip for the sound track."));
    assert_eq!(folder.names(), Vec::<String>::new());
}

#[tokio::test]
async fn a_start_or_a_length_that_cannot_be_is_sound_bad() {
    let folder = Folder::new("times");
    let out = folder.file("sound.m4a");
    for (start, seconds) in [
        (10.0, 10.0), (12.0, 10.0), (-0.1, 10.0), (f64::NAN, 10.0), (f64::INFINITY, 10.0),
        (0.0, 0.0), (0.0, -1.0), (0.0, f64::NAN), (0.0, f64::INFINITY), (0.0, 1e9),
    ] {
        let clips = [placed(&folder, "clip.wav", start)];
        let error = track(&clips, seconds, &out, None).await.unwrap_err();
        assert_eq!(error.code, "sound_bad", "{start} {seconds}: {error:?}");
        assert!(error.message.starts_with("A voice clip starts") || error.message.starts_with("The video has"), "{error:?}");
    }
    assert_eq!(folder.names(), ["clip.wav"]);
}

#[tokio::test]
async fn a_cancelled_job_is_told_so_before_anything_is_written() {
    let folder = Folder::new("early");
    let clips = [placed(&folder, "clip.wav", 0.0)];
    let cancelled: Cancelled = Arc::new(|| true);
    let error = track(&clips, 10.0, &folder.file("sound.m4a"), Some(&cancelled)).await.unwrap_err();
    assert_eq!(error, VideoError::cancelled());
    assert_eq!(folder.names(), ["clip.wav"]);
}

#[tokio::test]
async fn a_missing_ffmpeg_or_clip_has_its_own_code_and_no_path_in_the_message() {
    let folder = Folder::new("missing");
    let out = folder.file("sound.m4a");
    let clips = [placed(&folder, "clip.wav", 0.0)];
    for ffmpeg in [None, Some(folder.file("no-ffmpeg.exe"))] {
        let error = track_with(ffmpeg, &clips, 10.0, &out, None).await.unwrap_err();
        assert_eq!(error.code, "ffmpeg_missing", "{error:?}");
        assert!(!error.message.contains('\\'), "{error:?}");
    }
    let gone = [Placed { path: folder.file("gone.wav"), start: 0.0 }];
    let error = track_with(Some(folder.file("no-ffmpeg.exe")), &gone, 10.0, &out, None).await.unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("storage", "A voice clip of the video could not be read."));
    let nowhere = folder.file("no folder").join("sound.m4a");
    let error = track_with(Some(folder.file("no-ffmpeg.exe")), &clips, 10.0, &nowhere, None).await.unwrap_err();
    assert_eq!(error.code, "storage", "{error:?}");
    assert_eq!(folder.names(), ["clip.wav"]);
}

/// What FFmpeg 9 prints at the end of a measurement with `loudnorm`.
fn printed(integrated: &str, peak: &str) -> String {
    format!(
        "Input #0, mov, from 'C:\\a {{b}}\\part':\n  Duration: 00:01:20.03, start: 0.000000, bitrate: 128 kb/s\n\
         [Parsed_loudnorm_3 @ 000001] \n{{\n\t\"input_i\" : \"{integrated}\",\n\t\"input_tp\" : \"{peak}\",\n\t\"input_lra\" : \"0.00\",\n\
         \t\"input_thresh\" : \"-33.00\",\n\t\"output_i\" : \"-16.01\",\n\t\"normalization_type\" : \"dynamic\",\n\t\"target_offset\" : \"0.01\"\n}}\n"
    )
}

#[test]
fn the_reading_of_a_measurement_and_of_the_length() {
    assert_eq!(reading(&printed("-23.45", "-1.20")), Some(Loudness { integrated: -23.45, peak: -1.2 }));
    // Nothing above the gate: FFmpeg prints -inf.
    assert_eq!(reading(&printed("-inf", "-inf")), Some(Loudness { integrated: f64::NEG_INFINITY, peak: f64::NEG_INFINITY }));
    // The last block counts, and a block that is cut or has another content is no reading.
    let two = printed("-30.00", "-9.00") + &printed("-16.10", "-2.00");
    assert_eq!(reading(&two), Some(Loudness { integrated: -16.1, peak: -2.0 }));
    let whole = printed("-23.45", "-1.20");
    for bad in ["", "{}", "\"input_i\" : \"-23\"", &whole[..whole.len() / 2], &printed("loud", "-1.0")] {
        assert_eq!(reading(bad), None, "{bad}");
    }
    assert_eq!(printed_seconds(&whole), Some(80.03));
    assert_eq!(printed_seconds("  Duration: N/A, start: 0.000000"), None);
}

#[test]
fn the_target_is_the_one_of_the_spec() {
    let good = |integrated, peak| Loudness { integrated, peak }.in_target();
    assert!(good(-16.0, -1.5) && good(-17.0, -3.0) && good(-15.0, -9.0));
    assert!(!good(-17.01, -3.0) && !good(-14.99, -3.0) && !good(-16.0, -1.49) && !good(f64::NEG_INFINITY, -3.0));
}

#[test]
fn a_path_is_one_argument_and_never_part_of_the_filter_text() {
    let odd = |name: &str| Placed { path: PathBuf::from(format!("D:\\Lãi 'kép' 100%d [a];,\\{name}.wav")), start: 0.0 };
    let clips = [odd("one"), odd("two")];
    let arguments = mix_arguments(&clips, &[0, 1_234_567], Path::new("D:\\out 100%\\mix"));
    let arguments: Vec<&str> = arguments.iter().map(|argument| argument.to_str().unwrap()).collect();
    for clip in &clips {
        let at = arguments.iter().position(|argument| *argument == clip.path.to_str().unwrap()).unwrap();
        assert_eq!(arguments[at - 1], "-i");
    }
    let filter = arguments[arguments.iter().position(|argument| *argument == "-filter_complex").unwrap() + 1];
    assert!(!filter.contains("Lãi") && !filter.contains(".wav"), "{filter}");
    // Delays in samples, so no rounding to a millisecond, and a mix that does not lower the clips.
    assert!(filter.contains("adelay=0S:all=1") && filter.contains("adelay=1234567S:all=1"), "{filter}");
    assert!(filter.contains("amix=inputs=2:normalize=0"), "{filter}");
    assert_eq!(arguments.last(), Some(&"D:\\out 100%\\mix"));
}

#[test]
fn a_start_is_placed_to_the_sample_and_the_length_never_passes_the_picture() {
    let at = |start| Placed { path: PathBuf::new(), start };
    // Scene starts are whole frames: 1/30 s is 1600 samples.
    let (samples, delays) = places(&[at(0.0), at(91.0 / 30.0), at(1.0001)], 2401.0 / 30.0).unwrap();
    assert_eq!(delays, [0, 145_600, 48_005]);
    // 80.0333.. s: whole milliseconds, rounded down.
    assert_eq!(samples, 80_033 * 48);
    for frames in 1..=3000_u32 {
        let seconds = f64::from(frames) / 30.0;
        let (samples, _) = places(&[at(0.0)], seconds).unwrap();
        let track = samples as f64 / 48_000.0;
        assert!(track <= seconds + 1e-9 && seconds - track < 0.001, "{frames}: {track} {seconds}");
    }
}

#[test]
fn a_peak_that_would_pass_the_limit_is_limited_and_otherwise_only_the_gain_changes() {
    // Room for the gain: one number, nothing else touches the voice.
    assert_eq!(gain_chain(6.5, -12.0, -2.0), "volume=6.5000dB");
    let limited = gain_chain(20.0, -12.0, -2.0);
    assert!(limited.starts_with("volume=20.0000dB,aresample=192000,alimiter=limit=0.794328:level=false:"), "{limited}");
    assert!(limited.contains(":latency=true") && limited.ends_with(",aresample=48000"), "{limited}");
}
