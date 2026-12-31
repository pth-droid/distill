use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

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
    let error = track(&[], None, 10.0, &folder.file("sound.m4a"), None).await.unwrap_err();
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
        let error = track(&clips, None, seconds, &out, None).await.unwrap_err();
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
    let error = track(&clips, None, 10.0, &folder.file("sound.m4a"), Some(&cancelled)).await.unwrap_err();
    assert_eq!(error, VideoError::cancelled());
    assert_eq!(folder.names(), ["clip.wav"]);
}

#[tokio::test]
async fn a_missing_ffmpeg_or_clip_has_its_own_code_and_no_path_in_the_message() {
    let folder = Folder::new("missing");
    let out = folder.file("sound.m4a");
    let clips = [placed(&folder, "clip.wav", 0.0)];
    for ffmpeg in [None, Some(folder.file("no-ffmpeg.exe"))] {
        let error = track_with(ffmpeg, &clips, None, 10.0, &out, None).await.unwrap_err();
        assert_eq!(error.code, "ffmpeg_missing", "{error:?}");
        assert!(!error.message.contains('\\'), "{error:?}");
    }
    let gone = [Placed { path: folder.file("gone.wav"), start: 0.0 }];
    let error = track_with(Some(folder.file("no-ffmpeg.exe")), &gone, None, 10.0, &out, None).await.unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("storage", "A voice clip of the video could not be read."));
    let nowhere = folder.file("no folder").join("sound.m4a");
    let error = track_with(Some(folder.file("no-ffmpeg.exe")), &clips, None, 10.0, &nowhere, None).await.unwrap_err();
    assert_eq!(error.code, "storage", "{error:?}");
    assert_eq!(folder.names(), ["clip.wav"]);
}

/// What FFmpeg 9 prints at the end of a measurement with `ebur128`.
fn printed(integrated: &str, peak: &str) -> String {
    format!(
        "Input #0, mov, from 'C:\\a I: 3 Summary:\\part':\n  Duration: 00:01:20.03, start: 0.000000, bitrate: 128 kb/s\n\
         [Parsed_ebur128_0 @ 000001] Summary:\n\n  Integrated loudness:\n    I:         {integrated} LUFS\n    Threshold: -33.0 LUFS\n\n  \
         Loudness range:\n    LRA:         0.0 LU\n    Threshold: -43.0 LUFS\n    LRA low:   -23.0 LUFS\n    LRA high:  -23.0 LUFS\n\n  \
         True peak:\n    Peak:      {peak} dBFS\n[out#0/null @ 000002] video:0KiB audio:2175KiB\n"
    )
}

#[test]
fn the_reading_of_a_measurement_and_of_the_length() {
    assert_eq!(reading(&printed("-23.4", "-1.2")), Some(Loudness { integrated: -23.4, peak: -1.2 }));
    // Silence: nothing above the gate.
    assert_eq!(reading(&printed("-70.0", "-inf")), Some(Loudness { integrated: -70.0, peak: f64::NEG_INFINITY }));
    // The last summary counts; one that is cut, or has no number, is no reading.
    let two = printed("-30.0", "-9.0") + &printed("-16.1", "-2.0");
    assert_eq!(reading(&two), Some(Loudness { integrated: -16.1, peak: -2.0 }));
    let whole = printed("-23.4", "-1.2");
    for bad in ["", "Summary:", &whole[..whole.find("Peak:").unwrap()], &printed("loud", "-1.0"), &printed("nan", "-1.0")] {
        assert_eq!(reading(bad), None, "{bad}");
    }
    assert_eq!(printed_seconds(&whole), Some(80.03));
    assert_eq!(printed_seconds("  Duration: N/A, start: 0.000000"), None);
}

/// -16 LUFS within 1 and a true peak of at most -1.5 dBTP. FFmpeg prints to a tenth, so a tenth is kept free.
#[test]
fn the_target_is_the_one_of_the_spec() {
    let good = |integrated, peak| Loudness { integrated, peak }.in_target();
    assert!(good(-16.0, -1.6) && good(-16.9, -3.0) && good(-15.1, -9.0));
    assert!(!good(-17.0, -3.0) && !good(-15.0, -3.0) && !good(-16.0, -1.5) && !good(f64::NEG_INFINITY, -3.0));
}

#[test]
fn the_next_try_makes_up_the_loudness_and_takes_a_high_peak_down() {
    let next = |integrated, peak| corrected(10.0, -2.0, Loudness { integrated, peak });
    let near = |(gain, ceiling): (f64, f64), wanted: (f64, f64)| (gain - wanted.0).abs() < 1e-9 && (ceiling - wanted.1).abs() < 1e-9;
    assert!(near(next(-19.0, -2.0), (13.0, -2.0)), "{:?}", next(-19.0, -2.0));
    assert!(near(next(-15.0, -9.0), (9.0, -2.0)), "{:?}", next(-15.0, -9.0));
    // -1.5 as printed may be above the limit: it is taken down too, and 0.3 more than it was over -1.6.
    assert!(near(next(-16.0, -1.5), (10.0, -2.4)), "{:?}", next(-16.0, -1.5));
    assert!(near(next(-16.0, -0.6), (10.0, -3.3)), "{:?}", next(-16.0, -0.6));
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
    let (samples, delays) = places(&[at(0.0), at(91.0 / 30.0), at(1.0001)], false, 2401.0 / 30.0).unwrap();
    assert_eq!(delays, [0, 145_600, 48_005]);
    // 80.0333.. s: whole milliseconds, rounded down.
    assert_eq!(samples, 80_033 * 48);
    for frames in 1..=3000_u32 {
        let seconds = f64::from(frames) / 30.0;
        let (samples, _) = places(&[at(0.0)], false, seconds).unwrap();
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

// ---- Live tests: they run FFmpeg (`DISTILL_FFMPEG` chooses which one). ----

fn tool(name: &str) -> PathBuf {
    crate::ffmpeg::find(name).expect("FFmpeg is needed for this check")
}

/// Runs a program of FFmpeg for a test and gives its output and its messages.
fn output(name: &str, arguments: &[&std::ffi::OsStr]) -> (Vec<u8>, String) {
    let ran = std::process::Command::new(tool(name)).args(arguments).stdin(std::process::Stdio::null()).output().unwrap();
    let messages = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{messages}");
    (ran.stdout, messages)
}

fn words(text: &str) -> Vec<&std::ffi::OsStr> {
    text.split_whitespace().map(std::ffi::OsStr::new).collect()
}

/// A clip as the voice service gives it: WAV, 24 kHz, one channel, 16 bit.
fn write_clip(path: &Path, samples: &[f64]) {
    let data: Vec<u8> = samples.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()).collect();
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend([16u32.to_le_bytes().as_slice(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &24_000u32.to_le_bytes()].concat());
    file.extend([48_000u32.to_le_bytes().as_slice(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data"].concat());
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    std::fs::write(path, file).unwrap();
}

/// A tone that is at its full level from its first sample, so that its start can be found to the sample.
fn tone(seconds: f64, level: f64) -> Vec<f64> {
    (0..(seconds * 24_000.0).round() as usize).map(|at| (at as f64 / 24_000.0 * 300.0 * std::f64::consts::TAU).cos() * level).collect()
}

/// The recorded speech of the repository (11 seconds) at the rate of the voice service.
fn speech() -> Vec<f64> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/speech-check/jfk.wav");
    let mut arguments = words("-v error -i");
    arguments.push(source.as_os_str());
    arguments.extend(words("-ac 1 -ar 24000 -f f32le -"));
    floats(&output("ffmpeg", &arguments).0).into_iter().map(f64::from).collect()
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|four| f32::from_le_bytes(four.try_into().unwrap())).collect()
}

/// The samples of a finished file, as a player hears them: 48 kHz, one channel.
fn decode(path: &Path) -> Vec<f32> {
    let mut arguments = words("-v error -i");
    arguments.push(path.as_os_str());
    // One channel as it is: `-ac 1` would add the two and count 3 dB more.
    arguments.extend(words("-vn -af pan=mono|c0=c0 -ar 48000 -f f32le -"));
    floats(&output("ffmpeg", &arguments).0)
}

/// The loudness and the true peak of a finished file by `ebur128`, which is not the filter that `track` uses.
fn heard(path: &Path) -> Loudness {
    let mut arguments = words("-hide_banner -nostats -i");
    arguments.push(path.as_os_str());
    arguments.extend(words("-vn -af ebur128=peak=true -f null -"));
    let messages = output("ffmpeg", &arguments).1;
    let summary = &messages[messages.rfind("Summary:").unwrap()..];
    let after = |label: &str| summary.split(label).nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap();
    Loudness { integrated: after("I:"), peak: after("Peak:") }
}

/// What the container says of a file: its length and, for each stream, the codec, rate, channels and length.
fn probe(path: &Path) -> Value {
    let mut arguments = words("-v error -show_entries format=duration:stream=codec_name,sample_rate,channels,duration -of json");
    arguments.push(path.as_os_str());
    serde_json::from_slice(&output("ffprobe", &arguments).0).unwrap()
}

fn seconds_of(value: &Value) -> f64 {
    value["duration"].as_str().unwrap().parse().unwrap()
}

/// The first sample from `from` that is louder than half of the loudest sample of the file.
fn first_loud(samples: &[f32], from: usize) -> usize {
    let level = samples.iter().fold(0.0_f32, |most, sample| most.max(sample.abs())) / 2.0;
    from + samples[from..].iter().position(|sample| sample.abs() >= level).unwrap()
}

/// By how many samples the clip lies late at `start`: the shift, within 50 ms, at which the file matches the clip best.
/// What is compared is a quarter of a second of the clip from where it is first heard, with 50 ms of silence before it,
/// so that a sound that repeats, such as a tone, still has one place.
fn lateness(samples: &[f32], clip: &[f32], start: usize) -> i64 {
    let from = first_loud(clip, 0);
    let part: Vec<f64> =
        std::iter::repeat_n(0.0, 2400).chain(clip[from..(from + 12_000).min(clip.len())].iter().map(|sample| f64::from(*sample))).collect();
    let part_energy: f64 = part.iter().map(|sample| sample * sample).sum();
    let heard = |at: i64| usize::try_from(at).ok().and_then(|at| samples.get(at)).map_or(0.0, |sample| f64::from(*sample));
    (-2400_i64..=2400)
        .map(|shift| {
            let at = start as i64 + from as i64 + shift - 2400;
            let (mut product, mut energy) = (0.0_f64, 1e-12_f64);
            for (offset, said) in part.iter().enumerate() {
                let sample = heard(at + offset as i64);
                product += sample * said;
                energy += sample * sample;
            }
            (product / (energy * part_energy).sqrt(), shift)
        })
        .fold((f64::MIN, 0), |best, next| if next.0 > best.0 { next } else { best })
        .1
}

/// The level of a stretch of a file, in dB below full scale.
fn level(samples: &[f32], from: f64, to: f64) -> f64 {
    let part = &samples[(from * 48_000.0) as usize..(to * 48_000.0) as usize];
    10.0 * (part.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / part.len() as f64).log10()
}

/// Writes the clips, runs `track` and checks what every good track has: one AAC stream, 48 kHz, two channels, not
/// longer than the picture, at the loudness of the spec, every clip on its start, and no other file beside it.
async fn checked(folder: &Folder, name: &str, clips: &[(Vec<f64>, f64)], seconds: f64) -> Vec<f32> {
    let placed: Vec<Placed> = clips
        .iter()
        .enumerate()
        .map(|(index, (samples, start))| {
            let path = folder.file(&format!("clip {index} 'ô' 100%.wav"));
            write_clip(&path, samples);
            Placed { path, start: *start }
        })
        .collect();
    let out = folder.file("sound 'đ' 100%.m4a");
    let began = std::time::Instant::now();
    track(&placed, None, seconds, &out, None).await.unwrap();
    let took = began.elapsed();
    assert_eq!(folder.names().len(), clips.len() + 1, "{:?}", folder.names());

    let facts = probe(&out);
    let streams = facts["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 1, "{facts}");
    assert_eq!(
        (streams[0]["codec_name"].as_str(), streams[0]["sample_rate"].as_str(), streams[0]["channels"].as_u64()),
        (Some("aac"), Some("48000"), Some(2))
    );
    let (container, stream) = (seconds_of(&facts["format"]), seconds_of(&streams[0]));
    assert!(container <= seconds + 1e-6 && stream <= seconds + 1e-6 && seconds - container < 0.002, "{facts} for {seconds}");

    let loudness = heard(&out);
    assert!((loudness.integrated + 16.0).abs() <= 1.0 && loudness.peak <= -1.5, "{loudness:?}");
    let decoded = decode(&out);
    let mut worst = 0_i64;
    for placed in &placed {
        let clip = decode(&placed.path);
        let late = lateness(&decoded, &clip, (placed.start * 48_000.0).round() as usize);
        worst = if late.abs() > worst.abs() { late } else { worst };
    }
    println!(
        "MEASURE {name}: {:.1} LUFS, {:.1} dBTP, worst start error {:.3} ms, container {container:.6} s, stream {stream:.6} s, picture {seconds:.6} s, track() {} ms",
        loudness.integrated, loudness.peak, worst as f64 / 48.0, took.as_millis()
    );
    // One frame is 33 ms; the placing is to the sample.
    assert!(worst.abs() <= 2, "a clip is {worst} samples late");
    decoded
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn every_clip_starts_at_its_start_at_the_loudness_of_the_spec_live() {
    let folder = Folder::new("starts");
    // Starts on whole frames and between them.
    let starts = [0.0, 93.0 / 30.0, 7.123_456, 361.0 / 30.0];
    let clips: Vec<(Vec<f64>, f64)> = starts.iter().map(|start| (tone(2.0, 0.2), *start)).collect();
    let decoded = checked(&folder, "four tones", &clips, 451.0 / 30.0).await;
    let mut from = 0;
    for start in starts {
        let onset = first_loud(&decoded, from);
        let wanted = (start * 48_000.0).round() as i64;
        assert!((onset as i64 - wanted).abs() <= 48, "the sound of {start} starts at sample {onset}");
        from = onset + 96_000 + 4800;
    }
    // Equal clips stay equal: nothing in the mix lowers one more than another.
    let levels: Vec<f64> = starts.iter().map(|start| level(&decoded, start + 0.2, start + 1.8)).collect();
    assert!(levels.iter().all(|level| (level - levels[0]).abs() < 0.3), "{levels:?}");
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn one_clip_and_real_speech_live() {
    let folder = Folder::new("speech");
    checked(&folder, "one tone", &[(tone(3.0, 0.5), 1.5)], 5.0).await;
    let folder = Folder::new("speech2");
    checked(&folder, "recorded speech", &[(speech(), 0.0), (speech(), 11.6)], 23.2).await;
}

/// The boundary of "a clip ends after the video": to the end is good, 10 ms more is not.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn a_clip_may_last_to_the_end_of_the_video_and_not_past_it_live() {
    let folder = Folder::new("end");
    checked(&folder, "a clip to the last sample", &[(tone(3.0, 0.2), 1.0)], 4.0).await;
    let folder = Folder::new("past");
    let path = folder.file("clip.wav");
    write_clip(&path, &tone(3.01, 0.2));
    let error = track(&[Placed { path, start: 1.0 }], None, 4.0, &folder.file("sound.m4a"), None).await.unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("sound_bad", "A voice clip ends after the video."));
    assert_eq!(folder.names(), ["clip.wav"]);
}

/// The gate of the measurement leaves the silence between the scenes out: the voice itself is at the target.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn long_pauses_do_not_raise_the_voice_live() {
    let folder = Folder::new("pauses");
    let decoded = checked(&folder, "long pauses", &[(tone(3.0, 0.1), 0.5), (tone(3.0, 0.1), 40.0), (tone(3.0, 0.1), 76.0)], 80.0).await;
    for start in [0.5, 40.0, 76.0] {
        let voice = level(&decoded, start + 0.2, start + 2.8);
        // A 300 Hz tone in two channels: -16 LUFS is a level of about -18.6 dB in each, -19.6 to -17.6 in the target.
        assert!((-20.0..-17.0).contains(&voice), "{voice}");
    }
    // And the pauses stay silent: nothing raised them.
    assert!(level(&decoded, 5.0, 39.0) < -60.0 && level(&decoded, 45.0, 75.0) < -60.0);
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn very_quiet_clips_are_raised_to_the_target_live() {
    let folder = Folder::new("quiet");
    let quiet: Vec<f64> = speech().iter().map(|sample| sample * 0.02).collect();
    checked(&folder, "speech 34 dB down", &[(quiet, 0.0)], 11.6).await;
    let folder = Folder::new("quiet2");
    checked(&folder, "tone at -50 dB", &[(tone(3.0, 0.003), 1.0), (tone(3.0, 0.003), 5.0)], 9.0).await;
}

/// A quiet voice with one loud peak: a plain gain to -16 LUFS would pass the peak limit many times over. The limiter
/// takes some loudness with the peak, so the first file is too quiet, and it is measured and set again.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn a_quiet_voice_with_a_loud_peak_keeps_its_times_and_both_limits_live() {
    let folder = Folder::new("peak");
    let mut voice: Vec<f64> = speech().iter().map(|sample| sample * 0.1).collect();
    for at in 0..48 {
        voice[120_000 + at] = if at / 12 % 2 == 0 { 0.99 } else { -0.99 };
    }
    let decoded = checked(&folder, "quiet speech with a loud peak", &[(voice.clone(), 0.0), (voice, 12.0)], 24.0).await;
    // The voice away from the peak is only raised: the same stretch of both clips, and of a track without the peak.
    let (first, second) = (level(&decoded, 1.0, 4.0), level(&decoded, 13.0, 16.0));
    assert!((first - second).abs() < 0.3, "{first} {second}");
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn a_track_that_cannot_meet_the_limits_or_be_made_leaves_no_file_live() {
    let folder = Folder::new("bad");
    let out = folder.file("sound.m4a");
    let clip = |name: &str, samples: &[f64]| {
        let path = folder.file(name);
        write_clip(&path, samples);
        Placed { path, start: 0.0 }
    };
    // Single loud samples in silence: no gain and limiter make them -16 LUFS under the peak limit.
    let mut clicks = vec![0.0; 120_000];
    clicks.iter_mut().step_by(12_000).for_each(|sample| *sample = 0.99);
    let clicks = clip("clicks.wav", &clicks);
    // Nothing above the gate of the measurement.
    let nothing = clip("nothing.wav", &tone(3.0, 0.0001));
    let long = clip("long.wav", &tone(6.5, 0.2));
    let broken = folder.file("broken.wav");
    std::fs::write(&broken, b"RIFF and then no sound at all").unwrap();
    let broken = Placed { path: broken, start: 0.0 };
    let names = folder.names();
    for (clip, message) in [
        (&clicks, "The sound of the video could not be brought to the right loudness."),
        (&nothing, "The voice clips are silent."),
        (&long, "A voice clip ends after the video."),
        (&broken, "The sound of the video could not be made from the voice clips."),
    ] {
        let error = track(std::slice::from_ref(clip), None, 6.0, &out, None).await.unwrap_err();
        assert_eq!((error.code, error.message.as_str()), ("sound_bad", message), "{:?}", clip.path);
        assert_eq!(folder.names(), names);
    }
    // The result cannot take the place of a folder: a storage fault, and no part file stays.
    let good = clip("good.wav", &tone(3.0, 0.2));
    std::fs::create_dir(&out).unwrap();
    let names = folder.names();
    assert_eq!(track(std::slice::from_ref(&good), None, 6.0, &out, None).await.unwrap_err().code, "storage");
    assert_eq!(folder.names(), names);
}

/// Cancelled at any of the moments at which the job is asked: the code is `cancelled` and no file stays.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn a_cancel_at_any_moment_leaves_nothing_live() {
    let folder = Folder::new("cancel");
    let path = folder.file("clip.wav");
    write_clip(&path, &tone(3.0, 0.2));
    let clips = [Placed { path, start: 0.0 }];
    let out = folder.file("sound.m4a");
    let mut moments = 0;
    loop {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let after = moments;
        let cancelled: Cancelled = Arc::new(move || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= after);
        match track(&clips, None, 4.0, &out, Some(&cancelled)).await {
            Ok(()) => break,
            Err(error) => assert_eq!(error, VideoError::cancelled(), "moment {moments}"),
        }
        assert_eq!(folder.names(), ["clip.wav"], "moment {moments}");
        moments += 1;
        assert!(moments < 200, "the job is never done");
    }
    // Before each run of FFmpeg, after it, and once before the result takes its name.
    assert!(moments >= 7, "{moments}");
}

/// AC-V27: the scene times of `timing` for a script of about 80 seconds, the clips on them, and the finished track
/// copied into an MP4 beside a video stream.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn the_scenes_of_an_80_second_video_start_their_sound_on_time_also_in_the_mp4_live() {
    let folder = Folder::new("video");
    let spoken = speech();
    // Nine scenes with words and the end card without.
    let lengths = [6.2, 7.9, 8.4, 6.9, 9.3, 7.1, 8.0, 7.6, 9.9];
    let sounds: Vec<Vec<f64>> = lengths
        .iter()
        .enumerate()
        .map(|(index, seconds)| {
            let count = (seconds * 24_000.0_f64).round() as usize;
            if index % 2 == 0 {
                tone(*seconds, 0.15 + 0.02 * index as f64)
            } else {
                spoken.iter().copied().cycle().skip(index * 5000).take(count).collect()
            }
        })
        .collect();
    let scenes: Vec<Value> = (1..=10).map(|index| serde_json::json!({"id": format!("s{index:02}"), "texts": {"line": "Short line"}})).collect();
    let measured: std::collections::BTreeMap<String, f64> =
        lengths.iter().enumerate().map(|(index, seconds)| (format!("s{:02}", index + 1), *seconds)).collect();
    let timeline = crate::video::timing::timeline(crate::video::map::catalogue(), &serde_json::json!({ "scenes": scenes }), &measured);
    let fps = timeline["fps"].as_f64().unwrap();
    let frames = timeline["frames"].as_u64().unwrap();
    let seconds = frames as f64 / fps;
    assert!((70.0..90.0).contains(&seconds), "{seconds}");
    let timed: Vec<(f64, f64)> = timeline["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scene| (scene["start"].as_u64().unwrap() as f64 / fps, scene["frames"].as_u64().unwrap() as f64 / fps))
        .collect();
    for (length, (_, scene)) in lengths.iter().zip(&timed) {
        assert!(*scene >= length + 0.6 - 1e-9, "{scene} {length}");
    }
    let clips: Vec<(Vec<f64>, f64)> = sounds.iter().cloned().zip(timed.iter().map(|(start, _)| *start)).collect();
    let decoded = checked(&folder, "80 s video, nine clips", &clips, seconds).await;

    // The same track copied into an MP4 beside a raw H.264 stream of the length of the video, as the drawing does it.
    let pictures = folder.file("pictures.h264");
    let mut arguments = words("-v error -f lavfi -i color=c=black:s=64x64:r=30 -frames:v");
    let count = frames.to_string();
    arguments.push(count.as_ref());
    arguments.extend(words("-c:v libx264 -bf 0 -f h264"));
    arguments.push(pictures.as_os_str());
    output("ffmpeg", &arguments);
    let (sound, video) = (folder.file("sound 'đ' 100%.m4a"), folder.file("video.mp4"));
    let mut arguments = words("-v error -framerate 30 -i");
    arguments.push(pictures.as_os_str());
    arguments.push("-i".as_ref());
    arguments.push(sound.as_os_str());
    arguments.extend(words("-map 0:v -map 1:a -c copy"));
    arguments.push(video.as_os_str());
    output("ffmpeg", &arguments);
    let facts = probe(&video);
    let audio = &facts["streams"][1];
    assert_eq!(audio["codec_name"], "aac");
    assert!(seconds_of(audio) <= seconds + 1e-6 && seconds_of(&facts["format"]) <= seconds + 1e-6, "{facts} for {seconds}");
    let copied = decode(&video);
    let mut worst = 0_i64;
    for (samples, start) in &clips {
        let path = folder.file("one.wav");
        write_clip(&path, samples);
        let late = lateness(&copied, &decode(&path), (start * 48_000.0).round() as usize);
        worst = if late.abs() > worst.abs() { late } else { worst };
    }
    let loudness = heard(&video);
    println!(
        "MEASURE the MP4: {:.1} LUFS, {:.1} dBTP, worst start error {:.3} ms, sound {:.6} s, file {:.6} s, picture {seconds:.6} s ({frames} frames)",
        loudness.integrated, loudness.peak, worst as f64 / 48.0, seconds_of(audio), seconds_of(&facts["format"])
    );
    assert!(worst.abs() <= 2 && (loudness.integrated + 16.0).abs() <= 1.0 && loudness.peak <= -1.5, "{worst} {loudness:?}");
    assert!(decoded.len() >= copied.len().saturating_sub(2048));
}

/// A tool that runs on is ended by a cancel and by the time limit, soon: the file it writes is free again at once.
#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn a_running_ffmpeg_is_ended_by_a_cancel_and_by_the_time_limit_live() {
    let folder = Folder::new("ends");
    let out = folder.file("slow.wav");
    // A minute of sound at the speed of a player.
    let slow = || {
        let mut arguments: Vec<std::ffi::OsString> = words("-re -f lavfi -i anullsrc -t 60").into_iter().map(Into::into).collect();
        arguments.push(out.clone().into_os_string());
        arguments
    };
    let began = std::time::Instant::now();
    let cancelled: Cancelled = Arc::new(move || began.elapsed().as_millis() > 500);
    let error = run(&tool("ffmpeg"), slow(), Some(&cancelled), TIME_LIMIT).await.unwrap_err();
    assert_eq!(error, VideoError::cancelled());
    assert!(began.elapsed().as_secs_f64() < 3.0, "{:?}", began.elapsed());
    std::fs::remove_file(&out).unwrap();
    let began = std::time::Instant::now();
    let error = run(&tool("ffmpeg"), slow(), None, std::time::Duration::from_millis(700)).await.unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("sound_bad", "Making the sound of the video took too long."));
    assert!(began.elapsed().as_secs_f64() < 3.0, "{:?}", began.elapsed());
    std::fs::remove_file(&out).unwrap();
}

// ---- Music behind the video. ----

/// A music file of a single tone, far above the recorded speech of the tests, so that a high-pass filter leaves it alone.
fn whistle(folder: &Folder, seconds: f64, level: f64) -> Music {
    let path = folder.file("music 'ổ' 100%.wav");
    let samples: Vec<f64> = (0..(seconds * 24_000.0).round() as usize)
        .map(|at| (at as f64 / 24_000.0 * 10_000.0 * std::f64::consts::TAU).cos() * level)
        .collect();
    write_clip(&path, &samples);
    Music { path, reader: "wav", speech: Vec::new() }
}

/// The samples of a finished file above 9 kHz: the whistle of the music without the voice.
fn music_of(path: &Path) -> Vec<f32> {
    let mut arguments = words("-v error -i");
    arguments.push(path.as_os_str());
    arguments.extend(words("-vn -af pan=mono|c0=c0,highpass=f=9000:p=2,highpass=f=9000:p=2,highpass=f=9000:p=2 -ar 48000 -f f32le -"));
    floats(&output("ffmpeg", &arguments).0)
}

#[test]
fn the_music_goes_down_for_the_voice_and_stays_down_over_a_short_pause() {
    assert_eq!(envelope(&[]), None);
    let one = envelope(&[(2.0, 4.0)]).unwrap();
    assert_eq!(one, "pow(0.281838,clip(min(t-1.500,4.500-t)/0.5,0,1))");
    // Two parts with a pause of one second are one; a longer pause parts them. The order does not matter.
    let joined = envelope(&[(5.0, 6.0), (2.0, 4.0)]).unwrap();
    assert_eq!(joined, "pow(0.281838,clip(min(t-1.500,6.500-t)/0.5,0,1))");
    let parted = envelope(&[(2.0, 4.0), (5.5, 6.0)]).unwrap();
    assert_eq!(parted.matches("clip(").count(), 2, "{parted}");
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn music_alone_is_repeated_to_the_end_at_the_loudness_of_the_spec_and_fades() {
    let folder = Folder::new("alone");
    // Four seconds of music for a video of eleven.
    let music = whistle(&folder, 4.0, 0.3);
    let out = folder.file("sound.m4a");
    track(&[], Some(&music), 11.0, &out, None).await.unwrap();
    assert_eq!(folder.names(), ["music 'ổ' 100%.wav", "sound.m4a"]);
    let facts = probe(&out);
    assert_eq!(facts["streams"][0]["channels"].as_u64(), Some(2), "{facts}");
    assert!(seconds_of(&facts["format"]) <= 11.0 + 1e-6, "{facts}");
    assert!(heard(&out).in_target(), "{:?}", heard(&out));
    let samples = decode(&out);
    let full = level(&samples, 2.0, 3.0);
    // Still there after the file has ended twice, quiet at the first and the last tenth of a second.
    assert!((level(&samples, 8.0, 8.9) - full).abs() < 1.0, "{} {full}", level(&samples, 8.0, 8.9));
    assert!(level(&samples, 0.0, 0.1) < full - 12.0, "{}", level(&samples, 0.0, 0.1));
    assert!(level(&samples, 10.85, 10.95) < full - 12.0, "{}", level(&samples, 10.85, 10.95));
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn under_the_voice_the_music_is_low_and_higher_in_the_pauses() {
    let folder = Folder::new("under");
    let clip = folder.file("clip.wav");
    let said = speech();
    let length = said.len() as f64 / 24_000.0;
    write_clip(&clip, &said);
    let mut music = whistle(&folder, 6.0, 0.3);
    let start = 3.0;
    let seconds = start + length + 4.0;
    music.speech = vec![(start, start + length)];
    let out = folder.file("sound.m4a");
    track(&[Placed { path: clip, start }], Some(&music), seconds, &out, None).await.unwrap();
    assert!(heard(&out).in_target(), "{:?}", heard(&out));
    let alone = music_of(&out);
    let pause = level(&alone, 1.2, 2.2);
    let under = level(&alone, start + 1.0, start + length - 1.0);
    // The limiter can move both a little; the difference is the duck.
    assert!((pause - under - DUCK).abs() < 2.0, "pause {pause:.1} dB, under the voice {under:.1} dB");
    let after = level(&alone, start + length + 1.2, start + length + 1.9);
    assert!((after - pause).abs() < 2.0, "pause {pause:.1} dB, after the voice {after:.1} dB");
    // The voice is where it belongs.
    let all = decode(&out);
    assert!(level(&all, start + 0.5, start + 2.5) > level(&all, 1.2, 2.2) + 5.0);
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn music_that_cannot_be_used_is_said_and_leaves_nothing() {
    let folder = Folder::new("unusable");
    let out = folder.file("sound.m4a");
    let words_only = folder.file("words.mp3");
    std::fs::write(&words_only, b"ID3 these are words and not a sound").unwrap();
    let silent = folder.file("silent.wav");
    write_clip(&silent, &vec![0.0; 48_000]);
    for (path, reader) in [(words_only, "mp3"), (silent, "wav")] {
        let music = Music { path, reader, speech: Vec::new() };
        let error = track(&[], Some(&music), 6.0, &out, None).await.unwrap_err();
        assert_eq!(error.code, "music_bad", "{error:?}");
    }
    let gone = Music { path: folder.file("gone.mp3"), reader: "mp3", speech: Vec::new() };
    assert_eq!(track(&[], Some(&gone), 6.0, &out, None).await.unwrap_err().code, "storage");
    assert_eq!(folder.names(), ["silent.wav", "words.mp3"]);
}

#[tokio::test]
#[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
async fn every_track_of_the_app_makes_a_sound_track() {
    let folder = Folder::new("tracks");
    let list = crate::video::music::list();
    for track_of_the_app in list["tracks"].as_array().unwrap() {
        let chosen = crate::video::music::chosen(track_of_the_app["id"].as_str().unwrap()).unwrap();
        let (path, reader) = chosen.file(&folder.0).unwrap();
        let out = folder.file("sound.m4a");
        track(&[], Some(&Music { path, reader, speech: Vec::new() }), 75.0, &out, None).await.unwrap();
        assert!(heard(&out).in_target(), "{}: {:?}", chosen.id, heard(&out));
    }
}
