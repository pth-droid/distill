//! The sound track of a video (task T6). The signature of `track` is the contract with the video job (T3).
#![allow(dead_code)] // The video job (T3) is its caller.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::AsyncReadExt;

use super::VideoError;
use crate::providers::Cancelled;

const RATE: u64 = 48_000;
/// Far more than any video of the app (about 80 seconds); it bounds the sizes of the files made here.
const MOST_SECONDS: f64 = 3600.0;
/// The loudness of the spec, in LUFS, how far a track may be from it, and the highest true peak, in dBTP.
const TARGET: f64 = -16.0;
const TOLERANCE: f64 = 1.0;
const MOST_PEAK: f64 = -1.5;
/// Where the limiter first holds the peaks: the AAC encoder can raise them again.
const CEILING: f64 = -2.0;
const TRIES: usize = 3;
/// How far the music stands under the voice, in dB: in the pauses, and how much lower again while the voice speaks.
const MUSIC_UNDER: f64 = 9.0;
const DUCK: f64 = 11.0;
/// The seconds in which the music goes down before the voice and up after it. Pauses shorter than three of these keep
/// the music low: it must not go up and down between two scenes.
const RAMP: f64 = 0.5;
const FADE_IN: f64 = 0.8;
const FADE_OUT: f64 = 2.0;
/// Far longer than any run here takes (about a second for an 80 second track): it ends a tool that hangs.
const TIME_LIMIT: Duration = Duration::from_secs(120);
/// How much of the end of FFmpeg's messages is kept.
const MOST_MESSAGES: usize = 64 * 1024;

/// A clip and the second of the video at which it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub path: PathBuf,
    pub start: f64,
}

/// Music behind the video: an audio file of this computer that only the named reader of FFmpeg reads, and the parts of
/// the video in which the voice speaks (from, to; in seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct Music {
    pub path: PathBuf,
    pub reader: &'static str,
    pub speech: Vec<(f64, f64)>,
}

/// Writes one AAC track (`.m4a`) of `seconds` that holds every clip at its start, at the loudness of the spec. With
/// music, the file is repeated to the end of the video, fades in and out, and stands low while the voice speaks; a video
/// without clips has the music alone.
///
/// The track is 48 kHz with the same sound in two channels. The loudness of a one channel file counts 3 dB less than
/// what two speakers give when they play it; with two channels the measured number is the heard one, and each channel
/// has 3 dB more room for its peaks.
pub async fn track(
    clips: &[Placed], music: Option<&Music>, seconds: f64, out: &Path, cancelled: Option<&Cancelled>,
) -> Result<(), VideoError> {
    track_with(crate::ffmpeg::find("ffmpeg"), clips, music, seconds, out, cancelled).await
}

async fn track_with(
    ffmpeg: Option<PathBuf>, clips: &[Placed], music: Option<&Music>, seconds: f64, out: &Path, cancelled: Option<&Cancelled>,
) -> Result<(), VideoError> {
    check_cancelled(cancelled)?;
    let (samples, delays) = places(clips, music.is_some(), seconds)?;
    let ffmpeg = ffmpeg.ok_or_else(ffmpeg_missing)?;
    if clips.iter().any(|clip| !clip.path.is_file()) {
        return Err(VideoError::new("storage", "A voice clip of the video could not be read."));
    }
    if music.is_some_and(|music| !music.path.is_file()) {
        return Err(VideoError::new("storage", "The music of the video could not be read."));
    }
    let part = Part::new(out, UNFINISHED[0])?;
    let mix = Part::new(out, UNFINISHED[1])?;
    let bed = Part::new(out, UNFINISHED[2])?;
    let bad = |message: &str| VideoError::new("sound_bad", message);
    let made = || bad("The sound of the video could not be made from the voice clips.");

    if !clips.is_empty() {
        run(&ffmpeg, mix_arguments(clips, &delays, &mix.0), cancelled, TIME_LIMIT).await?.ok_or_else(made)?;
        let mixed = std::fs::metadata(&mix.0).map_err(|_| storage())?.len() / 4;
        if mixed > (seconds * RATE as f64 - 1e-6).ceil() as u64 {
            return Err(bad("A voice clip ends after the video."));
        }
    }

    // Two equal channels, filled with silence or cut to the exact length.
    let length = format!("apad=whole_len={samples},atrim=end_sample={samples}");
    let voice_shape = format!("pan=stereo|c0=c0|c1=c0,{length}");
    // The gate of EBU R128 leaves the silence between the scenes out of the loudness.
    let measure = "ebur128=peak=true:framelog=verbose";
    let raw = |path: &Path, channels: &str| {
        let mut arguments: Vec<OsString> = ["-f", "f32le", "-ar", "48000", "-ac", channels, "-i"].map(OsString::from).to_vec();
        arguments.push(path.as_os_str().to_owned());
        arguments
    };
    // How loud a source is, after a filter.
    let heard = |mut arguments: Vec<OsString>, filter: &str| {
        arguments.extend(["-af", &format!("{filter},{measure}"), "-f", "null", "-"].map(OsString::from));
        arguments
    };

    let voice = if clips.is_empty() {
        None
    } else {
        let printed = run(&ffmpeg, heard(raw(&mix.0, "1"), &voice_shape), cancelled, TIME_LIMIT).await?.ok_or_else(made)?;
        let voice = reading(&printed).ok_or_else(made)?;
        // What the meter prints when nothing passes its gate.
        if voice.integrated <= -70.0 {
            return Err(bad("The voice clips are silent."));
        }
        Some(voice)
    };

    // What is brought to its loudness: the voice alone as before, or one stereo file of the music and the voice.
    let (source, channels, shape, before) = match (music, voice) {
        (None, Some(voice)) => (&mix.0, "1", voice_shape.clone(), voice),
        (None, None) => return Err(made()),
        (Some(music), voice) => {
            let unusable = || VideoError::new("music_bad", "This music file cannot be used. Choose other music.");
            // Stereo at the rate of the track, repeated to the end of the video.
            let stereo = format!("aresample={RATE},aformat=sample_fmts=flt:channel_layouts=stereo,atrim=end_sample={samples}");
            let printed = run(&ffmpeg, heard(music_input(music, seconds), &stereo), cancelled, TIME_LIMIT).await?.ok_or_else(unusable)?;
            let music_before = reading(&printed).ok_or_else(unusable)?;
            if music_before.integrated <= -70.0 {
                return Err(unusable());
            }
            let arguments = bed_arguments(music, voice.map(|voice| voice.integrated), music_before.integrated, seconds, &stereo, &voice_shape, &mix.0, &bed.0);
            run(&ffmpeg, arguments, cancelled, TIME_LIMIT).await?.ok_or_else(unusable)?;
            let printed = run(&ffmpeg, heard(raw(&bed.0, "2"), &length), cancelled, TIME_LIMIT).await?.ok_or_else(made)?;
            let before = reading(&printed).ok_or_else(made)?;
            if before.integrated <= -70.0 {
                return Err(unusable());
            }
            (&bed.0, "2", length.clone(), before)
        }
    };

    let (mut gain, mut ceiling) = (TARGET - before.integrated, CEILING);
    for _ in 0..TRIES {
        let mut arguments = raw(source, channels);
        arguments.push("-af".into());
        let chain = format!("{},{shape}", gain_chain(gain, before.peak, ceiling));
        arguments.extend([chain.as_str(), "-c:a", "aac", "-b:a", "128k", "-f", "ipod"].map(OsString::from));
        arguments.push(part.0.clone().into_os_string());
        run(&ffmpeg, arguments, cancelled, TIME_LIMIT).await?.ok_or_else(made)?;

        // The finished file is measured again: the encoder changes the peaks, and the limiter the loudness.
        let mut arguments: Vec<OsString> = vec!["-i".into(), part.0.clone().into_os_string()];
        arguments.extend(["-af", measure, "-f", "null", "-"].map(OsString::from));
        let printed = run(&ffmpeg, arguments, cancelled, TIME_LIMIT).await?.ok_or_else(made)?;
        let after = reading(&printed).ok_or_else(made)?;
        if after.in_target() {
            // FFmpeg prints the length to a hundredth of a second.
            if printed_seconds(&printed).map_or(true, |length| length > seconds + 0.006) {
                return Err(bad("The sound of the video is longer than its picture."));
            }
            check_cancelled(cancelled)?;
            return std::fs::rename(&part.0, out).map_err(|_| storage());
        }
        if after.integrated <= -70.0 {
            break;
        }
        (gain, ceiling) = corrected(gain, ceiling, after);
    }
    Err(bad("The sound of the video could not be brought to the right loudness."))
}

/// Runs FFmpeg with no window and no input, and gives the end of what it printed, or `None` when it failed. It is
/// ended when the job is cancelled or after `limit`; the job object of the engine ends it with the engine.
async fn run(
    ffmpeg: &Path, arguments: Vec<OsString>, cancelled: Option<&Cancelled>, limit: Duration,
) -> Result<Option<String>, VideoError> {
    check_cancelled(cancelled)?;
    let mut command = tokio::process::Command::new(ffmpeg);
    command.args(["-nostdin", "-hide_banner", "-nostats", "-y"]).args(arguments);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(|_| ffmpeg_missing())?;
    let mut pipe = child.stderr.take().ok_or_else(ffmpeg_missing)?;
    let ended = {
        let work = async {
            let (mut kept, mut some) = (Vec::new(), [0_u8; 4096]);
            while let Ok(count @ 1..) = pipe.read(&mut some).await {
                kept.extend_from_slice(&some[..count]);
                kept.drain(..kept.len().saturating_sub(MOST_MESSAGES));
            }
            (child.wait().await, String::from_utf8_lossy(&kept).into_owned())
        };
        tokio::pin!(work);
        let started = Instant::now();
        loop {
            tokio::select! {
                ended = &mut work => break Ok(ended),
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    if let Err(error) = check_cancelled(cancelled) {
                        break Err(error);
                    }
                    if started.elapsed() > limit {
                        break Err(VideoError::new("sound_bad", "Making the sound of the video took too long."));
                    }
                }
            }
        }
    };
    let (status, printed) = match ended {
        Ok(ended) => ended,
        Err(error) => {
            // Waits for the end, so that the files are free to be removed.
            let _ = child.kill().await;
            return Err(error);
        }
    };
    check_cancelled(cancelled)?;
    if status.is_ok_and(|status| status.success()) {
        Ok(Some(printed))
    } else if printed.contains("No space left on device") {
        Err(storage())
    } else {
        Ok(None)
    }
}

fn check_cancelled(cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    match cancelled {
        Some(cancelled) if cancelled() => Err(VideoError::cancelled()),
        _ => Ok(()),
    }
}

fn ffmpeg_missing() -> VideoError {
    VideoError::new("ffmpeg_missing", "FFmpeg is needed to make the sound of the video, and it could not be started.")
}

fn storage() -> VideoError {
    VideoError::new("storage", "The sound of the video could not be saved. Check the free space on the disk.")
}

/// The length of the track in samples, and the sample at which each clip starts.
fn places(clips: &[Placed], music: bool, seconds: f64) -> Result<(u64, Vec<u64>), VideoError> {
    let fault = |message: &str| Err(VideoError::new("sound_bad", message));
    if clips.is_empty() && !music {
        return fault("There is no voice clip for the sound track.");
    }
    if !(seconds > 0.0 && seconds <= MOST_SECONDS) {
        return fault("The video has no usable length for its sound.");
    }
    if clips.iter().any(|clip| !(clip.start >= 0.0 && clip.start < seconds)) {
        return fault("A voice clip starts outside the video.");
    }
    // A whole number of milliseconds, rounded down: the MP4 header counts in milliseconds and rounds up, so any
    // other length could read as longer than the picture. The tolerance keeps 70.0 from becoming 69.999.
    let samples = (seconds * 1000.0 + 1e-6).floor() as u64 * (RATE / 1000);
    let delays = clips.iter().map(|clip| (clip.start * RATE as f64).round() as u64).collect();
    Ok((samples, delays))
}

/// A file in work beside the result. It is removed when dropped, unless it was renamed to the result.
struct Part(PathBuf);

/// The endings of the files in work. The job removes what a killed engine left of them (`job::files::clear`).
pub(crate) const UNFINISHED: [&str; 3] = [".part", ".mix.part", ".bed.part"];

impl Part {
    fn new(out: &Path, ending: &str) -> Result<Self, VideoError> {
        let mut path = out.as_os_str().to_owned();
        path.push(ending);
        let path = PathBuf::from(path);
        std::fs::File::create(&path).map_err(|_| storage())?;
        Ok(Self(path))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Mixes the clips, each delayed to its sample, into raw 48 kHz mono samples (32 bit floats). No `apad` here: the
/// length of the result says where the last clip ends.
fn mix_arguments(clips: &[Placed], delays: &[u64], out: &Path) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = Vec::new();
    let mut filter = String::new();
    for (index, (clip, delay)) in clips.iter().zip(delays).enumerate() {
        // The clips are WAV files of this computer and are read as nothing else.
        arguments.extend(["-protocol_whitelist", "file", "-f", "wav", "-i"].map(OsString::from));
        arguments.push(clip.path.clone().into_os_string());
        filter.push_str(&format!("[{index}:a]aresample={RATE},adelay={delay}S:all=1[c{index}];"));
    }
    for index in 0..clips.len() {
        filter.push_str(&format!("[c{index}]"));
    }
    // Without normalize=0, amix divides every clip by the number of clips.
    filter.push_str(&format!("amix=inputs={}:normalize=0[mix]", clips.len()));
    arguments.push("-filter_complex".into());
    arguments.push(filter.into());
    arguments.extend(["-map", "[mix]", "-ac", "1", "-f", "f32le"].map(OsString::from));
    arguments.push(out.as_os_str().to_owned());
    arguments
}

/// The music file as an input, repeated without end and read no longer than the video (and a second, for the cut).
fn music_input(music: &Music, seconds: f64) -> Vec<OsString> {
    let most = format!("{:.3}", seconds + 1.0);
    let mut arguments: Vec<OsString> =
        ["-protocol_whitelist", "file", "-stream_loop", "-1", "-t", most.as_str(), "-f", music.reader, "-i"].map(OsString::from).to_vec();
    arguments.push(music.path.clone().into_os_string());
    arguments
}

/// Writes the music, with the voice over it when there is one, into raw 48 kHz stereo samples. `voice` and `level` are
/// the loudness of the voice and of the music as they are.
#[allow(clippy::too_many_arguments)]
fn bed_arguments(
    music: &Music, voice: Option<f64>, level: f64, seconds: f64, stereo: &str, voice_shape: &str, mix: &Path, out: &Path,
) -> Vec<OsString> {
    let fade_out = FADE_OUT.min(seconds / 2.0);
    let fades = format!("afade=t=in:d={FADE_IN},afade=t=out:st={:.3}:d={fade_out:.3}", seconds - fade_out);
    let mut arguments = music_input(music, seconds);
    let filter = match voice {
        None => format!("[0:a]{stereo},volume={:.4}dB,{fades}[out]", TARGET - level),
        Some(voice) => {
            // Small frames, so that the volume follows its curve closely.
            let quiet = envelope(&music.speech).map_or(String::new(), |curve| format!("asetnsamples=n=1024,volume=eval=frame:volume='{curve}',"));
            arguments.extend(["-f", "f32le", "-ar", "48000", "-ac", "1", "-i"].map(OsString::from));
            arguments.push(mix.as_os_str().to_owned());
            format!(
                "[0:a]{stereo},volume={:.4}dB,{quiet}{fades}[music];[1:a]{voice_shape}[voice];\
                 [voice][music]amix=inputs=2:duration=first:normalize=0[out]",
                voice - MUSIC_UNDER - level
            )
        }
    };
    arguments.push("-filter_complex".into());
    arguments.push(filter.into());
    arguments.extend(["-map", "[out]", "-ac", "2", "-f", "f32le"].map(OsString::from));
    arguments.push(out.as_os_str().to_owned());
    arguments
}

/// The volume of the music over the time of the video: 1 in the pauses, `DUCK` dB lower while the voice speaks, with a
/// ramp before and after. An expression of the `volume` filter of FFmpeg. `None`: nobody speaks.
fn envelope(speech: &[(f64, f64)]) -> Option<String> {
    let mut parts: Vec<(f64, f64)> = Vec::new();
    let mut ordered = speech.to_vec();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (from, to) in ordered {
        match parts.last_mut() {
            Some(last) if from - last.1 < 3.0 * RAMP => last.1 = last.1.max(to),
            _ => parts.push((from, to)),
        }
    }
    if parts.is_empty() {
        return None;
    }
    // The parts are far enough apart that their ramps do not meet, so their sum is never more than one.
    let low: Vec<String> = parts
        .iter()
        .map(|(from, to)| format!("clip(min(t-{:.3},{:.3}-t)/{RAMP},0,1)", from - RAMP, to + RAMP))
        .collect();
    Some(format!("pow({:.6},{})", 10f64.powf(-DUCK / 20.0), low.join("+")))
}

/// The level change for the whole track. `peak` is the true peak before it. While the peaks have room, it is one plain
/// gain: what the linear mode of `loudnorm` does. When they have not, a limiter holds the peaks alone under `ceiling`,
/// at four times the sample rate so that it sees the peaks between the samples.
///
/// `loudnorm` itself is not used. It goes to its dynamic mode without a word, which changes the level of whole
/// sentences, and on recorded speech it reads 0.6 LU below the meter of `ebur128` and of the standard.
fn gain_chain(gain: f64, peak: f64, ceiling: f64) -> String {
    let volume = format!("volume={gain:.4}dB");
    if peak + gain <= ceiling {
        return volume;
    }
    let limit = 10f64.powf(ceiling / 20.0);
    format!(
        "{volume},aresample=192000,alimiter=limit={limit:.6}:level=false:attack=5:release=50:latency=true,aresample={RATE}"
    )
}

/// The loudness (LUFS) and the true peak (dBTP) of a sound, as `ebur128` prints them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loudness {
    integrated: f64,
    peak: f64,
}

impl Loudness {
    /// The numbers are printed to a tenth, so a tenth of each limit is kept free.
    fn in_target(self) -> bool {
        (self.integrated - TARGET).abs() <= TOLERANCE - 0.1 + 1e-9 && self.peak <= MOST_PEAK - 0.1 + 1e-9
    }
}

/// The gain and the ceiling of the next try, from what the finished file of this one gave.
fn corrected(gain: f64, ceiling: f64, after: Loudness) -> (f64, f64) {
    let over = after.peak - (MOST_PEAK - 0.1);
    let ceiling = if over > 1e-9 { ceiling - over - 0.3 } else { ceiling };
    (gain + TARGET - after.integrated, ceiling)
}

/// The last summary that `ebur128` printed.
fn reading(printed: &str) -> Option<Loudness> {
    let summary = &printed[printed.rfind("Summary:")?..];
    let number = |label: &str| {
        let text = summary.split_once(label)?.1.split_whitespace().next()?;
        text.parse::<f64>().ok().filter(|number| !number.is_nan())
    };
    Some(Loudness { integrated: number(" I:")?, peak: number(" Peak:")? })
}

/// The length of the first input, as FFmpeg prints it (to a hundredth of a second).
fn printed_seconds(printed: &str) -> Option<f64> {
    let rest = printed.split_once("Duration: ")?.1;
    let mut parts = rest.split(',').next()?.trim().split(':');
    let mut next = || parts.next()?.parse::<f64>().ok();
    Some(next()? * 3600.0 + next()? * 60.0 + next()?)
}

#[cfg(test)]
mod tests;
