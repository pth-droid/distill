# Distill: status of audio, video and image handling

Written 2026-12-05 from the code at master 147f29f. Updated the same day on branch `claude/ffmpeg-autoinstall`: gaps 1 and 2 are fixed (see `docs\changes\ffmpeg-autoinstall.md`). This is a status note for the next developer. Everything below was read from the code unless it says "run" or "not verified". Code lines are approximate.

## 1. Summary

- **Audio in** works through three services (Soniox, Groq, local Qwen3-ASR) behind an approval step. It needs FFmpeg and FFprobe. The app does not ship them; it installs them once by itself when they are missing (section 6).
- **Video in** is only partly supported: `.mp4` and `.webm` pass as "audio files"; the picture is ignored. There is no video-specific handling.
- **Images in** do not exist. The app reads no image files (no OCR, no pictures from PDFs or slides).
- **Images out** are generated diagrams (SVG, drawn by the engine), the QR code for phone sharing, the app icon, and slide export to PNG and PDF through Edge or Chrome.
- No real audio file was run through any service in the Rust app. Tests use fake bytes or a mock server.

## 2. Inputs the app accepts

The "Source" tabs in `ui\index.html` offer three kinds:

| Source | Accepted | Where in code |
|---|---|---|
| YouTube link | Captions first through yt-dlp; audio download only when there are no captions | `engine\src\downloader.rs`, `audio.rs` (`transcribe_youtube`) |
| Transcript file | `.txt .srt .vtt .json`, 20 MB limit (`IMPORT_LIMIT`) | `main.rs` (`import_transcript`) |
| Audio file | `.wav .mp3 .m4a .webm .ogg .opus .flac .mp4`, 1 GB limit (`AUDIO_LIMIT`) | `main.rs` (`AUDIO_EXTENSIONS`, `audio_import`), accept list in `ui\app.js` (`inputMode`) |

There is no tab for images, PDFs, Word files or web pages.

## 3. Audio pipeline

1. `POST /api/audio-import` (body limit off, size checked by hand) checks the extension, the 1 GB limit, empty file, and "meeting" or "lecture". It moves the file into the job folder as `imported-audio.<ext>` and creates a job in state `awaiting_approval`.
2. The person approves the card. The approval names the service. Paid services need an explicit paid approval (`paid_approved`). Groq free needs "I confirmed this is a free account".
3. The worker (`worker.rs`) calls `audio::transcribe_file`. Services (`audio.rs`, `transcribe_audio`):
   - **Soniox** (default for meeting, lecture and YouTube-without-captions): one upload of 16 kHz mono FLAC, async job, speaker labels. Limits: 300 minutes, 500 MB upload. The uploaded file and transcript are deleted at Soniox after success. A saved request id lets a retry resume without a second upload.
   - **Groq Whisper** (`whisper-large-v3-turbo`, `whisper-large-v3`): chunks of 600 s with 3 s overlap, each at most 24 MB, merged by text similarity. No speaker labels. Free quota can pause the job (`waiting_for_quota`).
   - **Local Qwen3-ASR** (`transcribe-cli.exe` plus a 2.2 GB model, the Q8_0 build `Qwen3-ASR-1.7B-Q8_0.gguf`, downloaded on first use to `%LOCALAPPDATA%\VisualLearningConfig\models`, hash checked): chunks of 20 to 40 s cut at silences. No speaker labels. Free, nothing leaves the computer.
4. The result becomes `source.json` (snippets with timing), then the normal pipeline makes the page or slides.
5. After success the audio copy is deleted unless `retain_audio` is on. After failure or cancel, `source-audio.*` temp files become eligible for cleanup after 24 hours (`cleanup_temporary_audio`).

Preparation commands (`audio.rs`): `ffprobe` reads the duration (6 hour limit, `MAX_AUDIO_DURATION_SECONDS`), `ffmpeg` converts with `-map 0:a:0 -ac 1 -ar 16000` and these safety flags: `-protocol_whitelist file,pipe -format_whitelist wav,mp3,mov,ogg,matroska,webm,flac,aac`.

## 4. Video: what happens today

- `.mp4` and `.webm` are accepted. `-map 0:a:0` takes only the **first audio track** and drops the picture. The user cannot choose another track (for example a dubbed one).
- `.mov` and `.mkv` are **not** in the extension lists, although their decoders (`mov`, `matroska`) are already in the FFmpeg whitelist. Adding them is a small change in two places: `ui\app.js` (accept list in `inputMode`) and `main.rs` (`AUDIO_EXTENSIONS` and the error text, which now says "MP4 audio file"). `.avi .wmv .flv .mpg .ts` would also need the whitelist widened, which lets FFmpeg parse more untrusted formats; not recommended without a need.
- The 1 GB limit applies to the whole video file. Long videos exceed it even when their audio is small. The upload is also copied into the library folder first, so it uses disk.
- A video with no audio track passes the `ffprobe` duration check and should fail in `ffmpeg`; the exact message the person sees was **not verified**.
- `audio.rs` has a second, shorter extension list (`webm m4a mp3 ogg opus wav`, line ~28). It only finds the file that yt-dlp downloaded for a YouTube job (`source-audio.*`). It does not affect imports, so leave it alone.

## 5. Images

- No image input anywhere (UI, engine routes, pipeline). No OCR, no picture extraction, no vision model call.
- "Figures" in the code (`figures.rs`, `figures.js`) are **generated diagrams**: process flows, apparatus drawings and region maps as escaped HTML or SVG, built from the lecture knowledge model. They are not user pictures.
- Slide export (`slide_export.rs`): PDF (one 1280x720 page per slide) and PNG at 1x, 2x, 3x (a ZIP for many slides). Edge or Chrome draws them headless; one launch for the PDF and one per PNG, three at once.
- Other pictures: the phone-share QR code (`share.rs`, `#share-qr`) and the app icon (`src-tauri\icons\icon.ico`, `docs\brand`).

## 6. Known gaps and risks (most important first)

1. **FFmpeg and FFprobe: fixed on branch `claude/ffmpeg-autoinstall` (not released yet).** Before, the app shipped neither, and a computer without them failed every audio job late, after upload and approval. Now the job installs a pinned, hash-checked FFmpeg 9.1 into `%LOCALAPPDATA%\VisualLearningConfig\tools\ffmpeg` before any audio work. Checked with an engine whose PATH had no FFmpeg: the job downloaded and installed it in about 8 seconds. Open points: no update path for a newer pin; the 119 MB download needs the internet on first use.
2. **Settings warning: fixed** in the same change. Settings, Library and tools, FFmpeg shows ready, installed by Distill, or missing, with an Install button. The old claim in `docs\changes\rust-port.md` (D-04) is corrected.
3. **No real audio test.** Rust tests use mock servers and fake bytes (`talk.wav` is `AUTHORED TEST NOT REAL AUDIO`). Soniox, Groq and the local model were never run with a real recording in the Rust app. The local model is not downloaded on the owner's computer. Python-era notes (`BUILD_STATUS.md`) also record Groq and bilingual quality as unverified.
4. **Video limits** in section 4: 1 GB on the container, one audio track, `.mov` and `.mkv` missing.
5. Slide export needs Edge or Chrome. If `__COMPAT_LAYER` is set in the environment, Edge exits at once and the export reports "The browser did not draw the slides." This hit the test run from the Bash tool (not the app); a hardening change was proposed and not made.

## 7. Suggested next work

1. FFmpeg delivery is done (download on first use). Remaining choice: keep the pinned release current, or bundle a build for offline use.
2. Run one real short recording through each service the owner has keys for (Soniox, Groq) and through the local model, and record the result.
3. If video is wanted: add `.mov` and `.mkv`, rename the "Audio file" tab to "Audio or video file", raise or bypass the 1 GB limit for video (extract audio first), show which audio track is used, and test a file with no audio and a file with two tracks.
4. If images are wanted: this is new work. Decide the goal first (OCR of slides, pictures in pages, vision model) because it changes the pipeline, the privacy text and the cost approval.

## 8. Where to look

- `engine\src\ffmpeg.rs` (find, install, tests), `engine\src\audio.rs` (pipeline, services, tools), `engine\src\main.rs` (`audio_import`, `AUDIO_EXTENSIONS`, `tool_status`), `engine\src\worker.rs` (job flow, cleanup after success), `engine\src\downloader.rs` (yt-dlp).
- `ui\index.html` (Source tabs) and `ui\app.js` (accept lists, approval card, Settings).
- `APP_GUIDE.md` (audio section for users), `docs\changes\rust-port.md` (decisions D-04, D10).
- Tests: `tests_app\browser\lecture.spec.js` (audio tab flow with a fake file), unit tests at the end of `audio.rs`.
