//! The finished file: FFmpeg copies the pictures and the sound into an MP4, and FFprobe says what came out.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::io::AsyncReadExt;

use super::{check_cancelled, storage, wrong_length, Part, MOST_BYTES};
use crate::providers::Cancelled;
use crate::video::VideoError;

const FPS: u64 = 30;
/// Far longer than a copy of 40 MB takes: it ends a tool that hangs.
const TIME_LIMIT: Duration = Duration::from_secs(120);
const MOST_PRINTED: u64 = 64 * 1024;

/// Puts the pictures and the sound track, if any, into an MP4, and checks its frames, length and size.
pub async fn mux(h264: &Path, sound: Option<&Path>, frames: u64, out: &Path, cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    let (ffmpeg, ffprobe) = (crate::ffmpeg::find("ffmpeg"), crate::ffmpeg::find("ffprobe"));
    let (Some(ffmpeg), Some(ffprobe)) = (ffmpeg, ffprobe) else { return Err(ffmpeg_missing()) };
    mux_with(&ffmpeg, &ffprobe, h264, sound, frames, out, MOST_BYTES, cancelled).await
}

#[allow(clippy::too_many_arguments)]
async fn mux_with(
    ffmpeg: &Path, ffprobe: &Path, h264: &Path, sound: Option<&Path>, frames: u64, out: &Path, most_bytes: u64, cancelled: Option<&Cancelled>,
) -> Result<(), VideoError> {
    check_cancelled(cancelled)?;
    if !h264.is_file() || sound.is_some_and(|sound| !sound.is_file()) {
        return Err(VideoError::new("storage", "The drawing or the sound of the video could not be read."));
    }
    let part = Part::new(out)?;
    run(ffmpeg, copy_arguments(h264, sound, &part.0), cancelled).await?.ok_or_else(storage)?;
    let printed = run(ffprobe, probe_arguments(&part.0), cancelled).await?.ok_or_else(wrong_length)?;
    check(&serde_json::from_slice(&printed).unwrap_or_default(), sound.is_some(), frames, most_bytes)?;
    check_cancelled(cancelled)?;
    std::fs::rename(&part.0, out).map_err(|_| storage())
}

fn copy_arguments(h264: &Path, sound: Option<&Path>, out: &Path) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = ["-nostdin", "-hide_banner", "-v", "error", "-y"].map(OsString::from).to_vec();
    // The inputs are files of this computer in one known form each, and are read as nothing else.
    arguments.extend(["-protocol_whitelist", "file", "-f", "h264", "-framerate", "30", "-i"].map(OsString::from));
    arguments.push(h264.into());
    if let Some(sound) = sound {
        arguments.extend(["-protocol_whitelist", "file", "-f", "mov", "-i"].map(OsString::from));
        arguments.push(sound.into());
    }
    arguments.extend(["-map", "0:v"].map(OsString::from));
    if sound.is_some() {
        arguments.extend(["-map", "1:a"].map(OsString::from));
    }
    // A raw stream has no times: without `setts` the last picture gets no length. No `-shortest`: it can drop the sound.
    let times = "setts=pts=N/(30*TB):dts=N/(30*TB):duration=1/(30*TB)";
    arguments.extend(["-c", "copy", "-bsf:v", times, "-video_track_timescale", "30000", "-movflags", "+faststart", "-f", "mp4"].map(OsString::from));
    arguments.push(out.into());
    arguments
}

fn probe_arguments(file: &Path) -> Vec<OsString> {
    let entries = "stream=codec_type,codec_name,width,height,r_frame_rate,avg_frame_rate,nb_frames,duration:format=size";
    let mut arguments = ["-v", "error", "-protocol_whitelist", "file", "-f", "mov", "-show_entries", entries, "-of", "json"].map(OsString::from).to_vec();
    arguments.push(file.into());
    arguments
}

/// The finished file as FFprobe reads it: what AC-V06 asks for, and nothing else in it.
fn check(probe: &Value, sound: bool, frames: u64, most_bytes: u64) -> Result<(), VideoError> {
    let number = |value: &Value| value.as_str().and_then(|text| text.parse::<f64>().ok()).unwrap_or(f64::NAN);
    let seconds = frames as f64 / FPS as f64;
    let mut streams = probe["streams"].as_array().map(Vec::as_slice).unwrap_or_default().iter();
    let formats = crate::video::map::catalogue()["formats"].as_object().expect("video formats");
    let picture = streams.next().is_some_and(|stream| {
        stream["codec_name"] == "h264"
            && formats.values().any(|format| format["width"] == stream["width"] && format["height"] == stream["height"])
            && stream["r_frame_rate"] == "30/1"
            && stream["avg_frame_rate"] == "30/1"
            && stream["nb_frames"].as_str() == Some(&frames.to_string())
            && (number(&stream["duration"]) - seconds).abs() < 1e-5
    });
    // The header of the file counts the sound in milliseconds.
    let track = !sound || streams.next().is_some_and(|stream| stream["codec_name"] == "aac" && number(&stream["duration"]) <= seconds + 1e-3);
    if !picture || !track || streams.next().is_some() {
        return Err(wrong_length());
    }
    if number(&probe["format"]["size"]) <= most_bytes as f64 {
        return Ok(());
    }
    Err(VideoError::new("too_large", "The finished video is larger than the limit of 40 MB, so it was not saved."))
}

fn ffmpeg_missing() -> VideoError {
    VideoError::new("ffmpeg_missing", "FFmpeg is needed to save the video, and it could not be started.")
}

/// Runs a tool with no window and no input, and gives what it printed, or `None` when it failed. It is ended when the job
/// is cancelled or after the time limit; the job object of the engine ends it with the engine.
async fn run(program: &Path, arguments: Vec<OsString>, cancelled: Option<&Cancelled>) -> Result<Option<Vec<u8>>, VideoError> {
    let mut command = tokio::process::Command::new(program);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(|_| ffmpeg_missing())?;
    let pipe = child.stdout.take().ok_or_else(ffmpeg_missing)?;
    let ended = {
        let work = async {
            let mut printed = Vec::new();
            let _ = pipe.take(MOST_PRINTED).read_to_end(&mut printed).await;
            (child.wait().await, printed)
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
                    if started.elapsed() > TIME_LIMIT {
                        break Err(storage());
                    }
                }
            }
        }
    };
    match ended {
        Ok((status, printed)) => Ok(status.is_ok_and(|status| status.success()).then_some(printed)),
        Err(error) => {
            // Waits for the end, so that the files are free to be removed.
            let _ = child.kill().await;
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn good(sound: bool) -> Value {
        let picture = json!({
            "codec_type": "video", "codec_name": "h264", "width": 1080, "height": 1920, "r_frame_rate": "30/1", "avg_frame_rate": "30/1",
            "nb_frames": "300", "duration": "10.000000",
        });
        let mut streams = vec![picture];
        if sound {
            streams.push(json!({"codec_type": "audio", "codec_name": "aac", "r_frame_rate": "0/0", "avg_frame_rate": "0/0", "nb_frames": "470", "duration": "10.000000"}));
        }
        json!({"streams": streams, "format": {"size": "40000000"}})
    }

    // AC-V06, one value at a time.
    #[test]
    fn a_file_that_is_not_the_planned_video_is_refused() {
        assert_eq!(check(&good(false), false, 300, MOST_BYTES), Ok(()));
        assert_eq!(check(&good(true), true, 300, MOST_BYTES), Ok(()));
        let code = |probe: &Value, sound| check(probe, sound, 300, MOST_BYTES).unwrap_err().code;
        assert_eq!(code(&good(true), false), "drawing_wrong_length", "a sound track with the voice off");
        assert_eq!(code(&good(false), true), "drawing_wrong_length", "no sound track with the voice on");
        for (key, value) in [
            ("nb_frames", json!("299")), ("nb_frames", json!("301")), ("nb_frames", Value::Null), ("duration", json!("9.999900")), ("duration", json!("10.033333")),
            ("avg_frame_rate", json!("1000000/33333")), ("r_frame_rate", json!("60/1")), ("codec_name", json!("hevc")), ("width", json!(1920)), ("height", json!(1088)),
        ] {
            let mut probe = good(true);
            probe["streams"][0][key] = value.clone();
            assert_eq!(code(&probe, true), "drawing_wrong_length", "{key} {value}");
        }
        for (key, value) in [("codec_name", json!("mp3")), ("duration", json!("10.002")), ("duration", Value::Null)] {
            let mut probe = good(true);
            probe["streams"][1][key] = value.clone();
            assert_eq!(code(&probe, true), "drawing_wrong_length", "sound {key} {value}");
        }
        let mut large = good(true);
        large["format"]["size"] = json!("40000001");
        assert_eq!(code(&large, true), "too_large");
        for broken in [Value::Null, json!({}), json!({"streams": []})] {
            assert_eq!(code(&broken, false), "drawing_wrong_length");
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("distill mux 'Tiếng Việt' 100% %d {}", crate::random_hex(6)));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn a_missing_tool_or_input_and_a_cancel_leave_nothing() {
        let folder = Folder::new();
        let (stream, out, tool) = (folder.0.join("p.h264"), folder.0.join("v.mp4"), folder.0.join("no-ffmpeg.exe"));
        let error = mux_with(&tool, &tool, &stream, None, 3, &out, 100, None).await.unwrap_err();
        assert_eq!(error.code, "storage");
        std::fs::write(&stream, b"x").unwrap();
        let error = mux_with(&tool, &tool, &stream, None, 3, &out, 100, None).await.unwrap_err();
        assert!(error.code == "ffmpeg_missing" && !error.message.contains('\\'), "{error:?}");
        assert_eq!(mux_with(&tool, &tool, &stream, Some(&folder.0.join("gone.m4a")), 3, &out, 100, None).await.unwrap_err().code, "storage");
        let cancelled: Cancelled = Arc::new(|| true);
        assert_eq!(mux_with(&tool, &tool, &stream, None, 3, &out, 100, Some(&cancelled)).await.unwrap_err(), VideoError::cancelled());
        assert_eq!(folder.names(), ["p.h264"]);
    }

    /// Streams that FFmpeg itself makes: the right one is saved, and one picture too few, a file over the limit, a stream
    /// that is none, and a longer sound are not. Nothing is left of those.
    #[tokio::test]
    #[ignore = "runs FFmpeg; DISTILL_FFMPEG and DISTILL_FFPROBE choose the build"]
    async fn only_the_planned_video_is_saved_live() {
        let folder = Folder::new();
        let (ffmpeg, ffprobe) = (crate::ffmpeg::find("ffmpeg").unwrap(), crate::ffmpeg::find("ffprobe").unwrap());
        let make = |arguments: &str, file: &Path| {
            let status = std::process::Command::new(&ffmpeg).args(["-v", "error", "-y"]).args(arguments.split(' ')).arg(file).status().unwrap();
            assert!(status.success());
        };
        let (stream, sound, long, other, bad) = (folder.0.join("p.h264"), folder.0.join("s.m4a"), folder.0.join("l.m4a"), folder.0.join("o.h264"), folder.0.join("b.h264"));
        make("-f lavfi -i testsrc2=s=1080x1920:r=30:d=2 -c:v libx264 -preset ultrafast -bf 0 -pix_fmt yuv420p -f h264", &stream);
        make("-f lavfi -i testsrc2=s=640x360:r=30:d=2 -c:v libx264 -preset ultrafast -bf 0 -pix_fmt yuv420p -f h264", &other);
        make("-f lavfi -i sine=r=48000:d=2 -c:a aac -f ipod", &sound);
        make("-f lavfi -i sine=r=48000:d=3 -c:a aac -f ipod", &long);
        std::fs::write(&bad, vec![9_u8; 5000]).unwrap();
        let inputs = folder.names();
        let out = folder.0.join("v.mp4");
        for (h264, sound, frames, most, code) in [
            (&stream, None, 59, MOST_BYTES, "drawing_wrong_length"), (&stream, None, 61, MOST_BYTES, "drawing_wrong_length"),
            (&stream, None, 60, 1000, "too_large"), (&stream, Some(&long), 60, MOST_BYTES, "drawing_wrong_length"), (&other, None, 60, MOST_BYTES, "drawing_wrong_length"),
        ] {
            let error = mux_with(&ffmpeg, &ffprobe, h264, sound.map(PathBuf::as_path), frames, &out, most, None).await.unwrap_err();
            assert_eq!((error.code, folder.names()), (code, inputs.clone()), "{frames} {most}");
        }
        assert!(mux_with(&ffmpeg, &ffprobe, &bad, None, 60, &out, MOST_BYTES, None).await.is_err());
        assert_eq!(folder.names(), inputs);
        for sound in [None, Some(sound.as_path())] {
            mux_with(&ffmpeg, &ffprobe, &stream, sound, 60, &out, MOST_BYTES, None).await.unwrap();
            assert!(out.is_file() && folder.names().len() == inputs.len() + 1);
        }
    }
}
