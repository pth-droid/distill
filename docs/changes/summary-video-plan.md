# Implementation plan: summary-video, round R1

Written 2026-12-23 by the build lead. The spec is `docs/changes/summary-video.md`; when this plan and the spec differ, the spec wins, apart from the departures of section 5. The map file `engine\src\video\video_map.json` and the module skeleton `engine\src\video\` are in the same commit as this plan, so that T0, T1 and T5 start from fixed contracts.

## 1. Open questions of the spec, now settled

Evidence folder: `D:\Working\distill\.git\agent-workflow-state\summary-video\probes-2026-12-23\`.

| Question | Result | Evidence |
| --- | --- | --- |
| Gemini voice: model, request, sound | Model `gemini-3.8-flash-tts` (released 2026-09-22, no shutdown date; the 2.5 and 3.1 preview voices shut down from 2027-01-30). `POST https://generativelanguage.googleapis.com/v1beta/interactions`, header `x-goog-api-key`. Body: `model`, `input: [{type:"user_input", content:[{type:"text", text}]}]`, `response_format: {type:"audio"}`, `generation_config: {speech_config:[{voice}]}`, `store: false`. Answer: `steps[]` of type `model_output`, `content[]` of type `audio`, base64 in `data`, `mime_type` `audio/wav` (RIFF, 24 kHz, mono, 16 bit). `status` must be `completed`. Usage in `usage.total_input_tokens` and `total_output_tokens` | `aistudio.google.com/docs/speech-generation`, `/docs/models/gemini-3.8-flash-tts`, `/docs/deprecations`, `/api-reference/interactions-api` (the `ai.google.dev` pages now redirect there), read 2026-12-23 by a sub-agent. No call was made |
| Gemini voice: language | Vietnamese and English are supported. The service finds the language itself; the request has no language field, so the app sends none | Same pages |
| Gemini voice: limits | 8,192 input tokens, 16,384 output tokens, 25 audio tokens for each second. 30 words are far below both | Model page |
| Gemini voice: price | Paid use: 0.50 USD for 1M input tokens and 9.00 USD for 1M audio tokens until 2026-12-31; 1.00 and 18.00 from 2027-01-01. An 80 second video is 2,000 audio tokens: about 0.02 USD now, 0.04 USD from 2027. A free tier exists; Google uses its content to improve products. Paid use: it does not | Model page; the arithmetic is the lead's |
| Gemini voice: errors | 401 `authentication`, 403 `permission_denied`, 429 `rate_limit_exceeded`, `quota_exceeded` or `too_many_requests`, 500 `api_error`, 503 `service_unavailable`; body `{"error":{"code","message"}}`. A refused country: not in the documentation | `/docs/api-errors`, `/docs/troubleshooting` |
| Soniox voice (added 2026-12-23, AC-V35) | Model `tts-rt-v2`. `POST https://tts-rt.soniox.com/tts`, header `Authorization: Bearer`, fields `model`, `language`, `voice` (`Adrian`), `text`, `audio_format` `pcm_s16le`, `sample_rate` 24000. The answer is bare samples, and the app writes the WAV header. Two minutes of sound at most for one request. A failure after the sound began only closes the connection. Not stated: if a failed request is charged, and if the service keeps the text. No real call was made | https://docs.soniox.com/api-reference/tts/generate_tts , https://docs.soniox.com/tts/rest-api/generate-speech , https://docs.soniox.com/tts/rest-api/limits-and-quotas , https://docs.soniox.com/api-reference/errors |
| Pinned FFmpeg "essentials" has AAC and `loudnorm` | Yes, run on 2026-12-23 with the owner's yes to the download (the pinned address, 119,467,219 bytes, SHA-256 as in `ffmpeg.rs`). It has `aac`, `loudnorm`, `adelay`, `amix`, `apad` and `ebur128`. The method of T6 in small (two clips on their times, two loudness passes, AAC, the video stream copied) gave 300 video packets, one AAC track and -16.2 LUFS. Take care: from a raw H.264 stream the last frame gets no length, so the picture read 9.933 s beside 10.000 s of sound; T2 must give every frame its length | `ffmpeg-essentials-9.1.txt` |
| `<video>` with sound in the app window | Works. In the real shell (WebView2 159.0.4402.72), under the unchanged app policy, a video with an AAC track played, was not muted, decoded sound, and moved to second 4; no policy violation | `webview2-video.cjs`, `.txt` |
| Playwright's browser has HTML-in-Canvas | No: its Chromium is 153.0.8010.12. The installed Edge 159.0.4402.72, started by Playwright with `channel: 'msedge'`, has it | `html-in-canvas.cjs`, `.txt` |
| `existing-result` | For a YouTube link that is already in the library, `POST /api/jobs` returns `{"existing":[...], "job":null}` and starts nothing. The page then offers "Open saved" and "Create a new version" (`regenerate`). Imports have no such case | `engine\src\main.rs:2156-2167`, `ui\app.js:129` |
| A text import with no times | Its snippets have `start: null` and `timing_basis` "unknown". "Source mm:ss" shows when the first evidence snippet has a `start` | `engine\src\models.rs:189-240` |
| The backup | It adds the folder of every job (`jobs\<job id>`), so files in the piece's folder are in it | `engine\src\main.rs:1320-1365` |

## 2. Files and tasks

| Task | Owns (nobody else edits these while it runs) | Touches |
| --- | --- | --- |
| T0 kit | `engine\build.rs`, `engine\assets\video\` (`templates\*.html`, `stage.css`, `stage.js`), `engine\src\video\kit.rs`, `.claude\skills\video-design\`, the design keys of `video_map.json` (`formats`, `sizes`, `motion`) | `engine\Cargo.toml` (`[build-dependencies] serde_json`, a crate that is already in the lock file) |
| T1 script | `skills\summary-video\SKILL.md`, `engine\src\video\script.rs`, `timing.rs` | `engine\src\fixture_provider.rs` (one answer) |
| T5 voice | `engine\src\video\voice.rs`, a fixture voice service in `engine\src\test_voice_service.rs` | `engine\src\main.rs` (key id and settings only) |
| T2 drawing | `engine\src\video\draw.rs`, `engine\assets\video\draw.js`, the draw route | `engine\src\main.rs` (router, `local_check`), `slide_export.rs` (share `find_browser`), `windows-sys` feature for the file version |
| T3 job and API | `engine\src\video\job.rs`, `routes.rs` | `engine\src\worker.rs`, `main.rs` (job creation, retry, delete, import refusal, routes), `test_seed.rs` |
| T6 sound | `engine\src\video\sound.rs` | `job.rs` only through the lead's merge |
| T4 screen | `ui\*`, `tests_app\browser\summary-video*.spec.js` | nothing in the engine |

Order: (T0, T1, T5 together) -> owner check of the gallery -> T2 -> T4. T3 and T6 start before T2 (changed 2026-12-23, while the owner check ran): the contracts of section 3.8 and the skeletons are enough for them, and the lead joins the parts. T2 runs in two parts (changed 2026-12-23, when the owner asked for a fourth round of the templates): part A, the browser, the key, the encoder, the guards and the MP4, uses a small test kit of its own and builds on no template; part B joins the real templates after the owner check of round 4 (AC-V22). T4 needs T3 -> integrated checks -> owner check of the feature. Each task that runs beside another has its own worktree `D:\Working\distill-worktrees\summary-video-<task>` and branch `claude/summary-video-<task>`, cut from the change branch; the lead merges it into the change branch after the review. Build folder: `C:\Users\phant\AppData\Local\distill-build\summary-video\<task>`. Playwright ports: resource ledger.

## 3. Contracts

### 3.1 Map
`video::map::catalogue()` is the map. Every function that reads it takes `map: &Value`, so a test can give a changed copy. `map::for_the_ai(map)` is part B as the AI gets it. The keys `template`, `motion`, `sizes` and `formats` never go to the AI. A size is `[largest, smallest]` in stage pixels: the stage starts at the largest, goes down to the smallest until the text fits, and reports a problem when it does not fit at the smallest.

### 3.2 Script
The AI answers `{"scenes":[{"kind","unit_ids":[...],"texts":{slot: text or [text]},"say"}]}`: 6 to 10 scenes, without the end card. After the check the app saves `script.json`:
```json
{"version":1,"language":"vi","provider":"","model":"","made_at":"",
 "scenes":[{"id":"s01","kind":"hook","unit_ids":[],"texts":{"line":"..."},"say":"...","status":null,"second":null}]}
```
`status` is `inference`, `uncertain` or `null` (for `takeaway`: the status of the main conclusion). `second` is the start of the first evidence snippet, or `null`. The app adds the last scene itself: kind `source`, `texts` `{"title","source"}`, `say` "".
API: `script::request(map, knowledge, source) -> Value`, `script::schema(map) -> Value`, `script::check(map, &answer, knowledge) -> Result<(), Vec<Fault>>` (a fault names the scene number, from 1), `script::write(provider, map, knowledge, source, title, cancelled, work_dir) -> Result<Value, ScriptError>` (one request, at most one correction). A piece with fewer than 4 usable units fails before any request.

### 3.3 Timeline
`timing::timeline(map, script, clips: &BTreeMap<String, f64>) -> Value`: `{"fps":30,"frames":N,"scenes":[{"id","start":first frame,"frames":n}]}`. Seconds go up to a whole frame. A scene id without a clip has only its reading time. Letters are the characters of all texts on screen that are not spaces.

### 3.4 Show (what the stage draws)
```json
{"format":"upright","width":1080,"height":1920,"fps":30,"frames":2100,"look":"forest","colours":{},"language":"vi",
 "safe":{}, "kinds":{"hook":{"motion":"rise","sizes":{"line":[112,72]}}},
 "scenes":[{"id":"s01","kind":"hook","start":0,"frames":150,"texts":{},"label":"Suy luận","source":"Nguồn 12:34"}]}
```
`label` and `source` are ready words or `null`. `stage.js` defines `VideoStage` with `build(show, root) -> Promise` (resolves when the fonts are ready and the text is fitted), `seek(frame)` (the picture depends on the frame number alone) and `problems() -> [{"scene","slot","reason"}]`. The page holds one `<template data-kind="NAME">` for each template file. Text goes in with `textContent` only. The gallery, the check script and the drawing page all use this same file.

### 3.5 Clips
Folder `<piece folder>\video\voice\`. Name: `<sha256 of words, voice and language, and for Soniox the id of the service, each with its length>.wav`, beside `<same>.json` with `{"service","model","voice","language","seconds","usage","made_at"}`. Just before a request the app writes `<same>.sent`; it removes it when the service refused, when the clip is saved, or when `<same>.bad` is written (the service answered, and the answer cannot be used). A job that finds a `.sent` with no clip (the app ended during a paid call, or the person cancelled it) stops with `voice_unknown`; one that finds a `.bad`, or a damaged or lost clip, stops with `voice_bad_clip`. Only a person's "Try again" passes these marks. Each press has a new id, saved in the input of the job (T3): a job that goes on after a restart holds the same id, and does not pay again. `voice::clips(&service, &Reading{piece, script, paid_use, ask, cancelled}) -> Result<BTreeMap<scene id, Clip{path, seconds}>, VideoError>` asks only for the missing clips, one after the other. `voice::Service` is `Gemini` or `Soniox`: `of_settings` for a new request, `of_job` for a job (a job without the field is Gemini). `voice::paid_use(service, yes, standing)` gives a yes for that service only. Test builds know only a stand-in on this computer, steered over `/api/_test/voice`. The browser tests start the engine without `GEMINI_VOICE_API_KEY` (T4). Key id: `gemini_voice`, in the store of the other service keys, environment variable `GEMINI_VOICE_API_KEY`; without that and without a saved key, `GEMINI_API_KEY` (AC-V36). Soniox uses the key of the transcription, `soniox`.

### 3.6 Error codes
`cancelled`, `too_few_ideas`, `script_refused`, `voice_not_set_up`, `voice_key_refused`, `voice_not_allowed`, `voice_limit`, `voice_limit_short`, `voice_limit_day`, `voice_no_credit`, `voice_failed`, `voice_unknown`, `voice_bad_clip`, `paid_approval`, `browser_missing`, `browser_old`, `browser_lacks_feature`, `text_does_not_fit`, `drawing_stopped`, `drawing_still`, `drawing_wrong_length`, `too_large`, `ffmpeg_missing`, `sound_bad`, `storage`. None of them is one of the codes that the worker tries again by itself (`quota`, `rate_limit`, `temporary`, `timeout`): a paid call is never repeated by the app. When a voice service refuses, `error.diagnostics` of the job holds `{"service","status","code"}`; `code` is the service's own short name for the reason (letters, digits and `_`, at most 64) and is left out when there is none. Nothing else of the answer is kept.

### 3.7 Piece folder and API
`<piece folder>\video\`: `script.json`, `voice\`, `upright.mp4`, `wide.mp4`, `videos.json` (`{format: {"voice","seconds","bytes","made_at","look"}}`). Everything unfinished is in the job's own folder and moves over at the end by rename.

| Route | Body or answer |
| --- | --- |
| `GET /api/video` | `{"available","reason":code or null,"browser":version or null,"voice":{"ready","service":"Gemini" or "Soniox","id":"gemini" or "soniox"}}`, for the service of the settings |
| `GET /api/generations/{id}/video` | The same, and `"script":bool,"videos":{format:{...,"url"}},"job":{"id","state","progress","error","format","voice","voice_service"} or null` (the newest video job of the piece) |
| `POST /api/generations/{id}/video` | `{"format","voice","voice_service"?,"paid_usage_approved","rewrite":false,"again":false}` -> 201 `{"job"}`; 409 with `detail` while one runs, without the yes, or when not available |
| `GET /api/generations/{id}/video/{format}` | The MP4, with byte ranges; `?download=1` as an attachment with the title as its name |

At Create, `/api/jobs` and `/api/local-import` take `"video":{"format","voice","voice_service"?}`; `/api/import` and `/api/audio-import` take the form field `video_json`. It is saved as `input.video`, never in `preferences`, because the analysis fingerprint covers every preference. With Off there is no key at all, so the job is byte for byte as today. The video job is queued in the same database step that publishes the piece. Its input: `{"kind":"video","generation_id","title","format","voice","voice_service","rewrite","voice_approved","preferences"}`. `voice_service` is the service that the yes named: a job never reads it from the settings again, and a retry with another service needs its own yes. Its state is one of the six active states of today; the step is `progress.step`: `script`, `check`, `voice`, `draw`, `save`.

### 3.8 Drawing route
`GET /video-draw/{key}` gives the page once; `/video-draw/{key}/kit/{name}` gives the kit files; `POST /video-draw/{key}/part?n=`, `/alive?frame=`, `/done` and `/failed` take the result. The key is random (32 hex digits), belongs to one job, and ends with the drawing. `local_check` lets these POST requests through without the app secret, and the route refuses all without a live key, the app secret included. Each part and the whole have a fixed limit. The page has its own policy: `default-src 'none'`, script, font and connect from the app only.

The signatures are in the skeletons `draw.rs` and `sound.rs`: `draw::browser`, `draw::show`, `draw::draw` (writes the H.264 stream), `draw::mux` (writes the MP4 and counts its frames) and `sound::track` (writes the AAC track). T3 calls them through one small set of steps, so that its tests bring stand-ins. Bit rate: the smaller of 6 Mbit/s and what keeps the file under 36 MB (the measured 8 Mbit/s would give about 80 MB for 90 seconds, twice the limit of AC-V06).

## 4. Evidence for each task

| Task | Runs where |
| --- | --- |
| T0 | `node .claude\skills\video-design\check.mjs` in headless Edge, from PowerShell; sheets in the evidence folder under `T0\` |
| T1, T5 | `cargo test` in `engine\`, with and without `--features test-fixtures`; no network, no key store |
| T2, T6 | The same, and live tests marked `#[ignore]` (Edge and FFmpeg of this computer), run from PowerShell |
| T3 | `cargo test`, API tests with the fixture provider and the fixture voice |
| T4 | Playwright headless, own port, `channel: 'msedge'` only where a video is drawn |
| Lead | On the merged candidate: both `cargo test` runs, shell tests, the whole Playwright suite, `verify-lifecycle --mode all`, the time measurement of AC-V16, the walk in the real window |

## 5. Departures from the build notes, and defaults of the lead

- The script skill (part A) moves from T0 to T1: only T1 can measure whether it works in the request.
- Point 19 names "the language" as something the app sends. The service has no such field, so the app sends the words and the voice name only.
- `takeaway` shows the label of the main conclusion when its status is inference or uncertain. Point 9 speaks of units only; without this a doubtful conclusion would look certain.
- Section 6 says "two `idea` scenes" for a long concept and also "no two scenes from the same unit". The stricter rule holds: the second scene uses another unit, such as a child.
- A piece with fewer than 4 usable units cannot give 6 scenes under those rules, so the job stops before any AI call and says so.
- `existing-result` with a video format chosen: the box also offers "Make summary video" for the saved piece, with the format and voice of the row. "Create a new version" carries the choice too.
- Voice: "Charon" for Vietnamese and for English.
- The drawing page may take 120 seconds until its first sign (browser start, fonts, fitting of texts). After that the limit is 30 seconds, as in the spec.
- `POST /video-draw/{key}/alive?frame=` is new: a slow computer can need more than 30 seconds for one part of the stream. Only a higher picture number counts as a sign.
- A stream over the limit of the size gets one more try at half the bit rate before the job fails with `too_large`.
