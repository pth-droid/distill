# Change: local-sources (spec, revision 2)

Status: APPROVED, revision 2. Owner, 2026-12-11: "Làm R1" (L1: R1 only), "L3 ok" (L3 as recommended), then "Chốt B, xây R1" (L2 = B, read the original file in place, read only, section 4a). Build of R1 started 2026-12-11. R2 and R3 are not approved for build.
Lane: STANDARD, risk HIGH (a new path by which the engine reads a local file named outside the page; the read-only promise on the owner's files). The lead does not author the implementation and gives the non-author review.
Workspace: worktree `D:\Working\distill\.claude\worktrees\elated-noyce-e04cf5`, branch `claude/elated-noyce-e04cf5`, base `54fdb05` (origin/master, fetched 2026-12-11). Evidence and resource ledger: `D:\Working\distill\.git\agent-workflow-state\local-sources\`. Cargo build folder: `C:\Users\phant\AppData\Local\distill-build\local-sources`. Playwright port: 8797.
Written 2026-12-11 by the lead from the code at master `54fdb05` and from `docs\handoff-media-status.md`. Every sentence about today's behaviour names its source or says "not checked".
PDF files for the R2 measurement (owner, 2026-12-11): `D:\temp\PDF test` (7 files: two price lists with tables, five Vietnamese texts dated 2007). Not opened yet. Risk to measure in R2: Vietnamese PDFs of that time often use old non-Unicode fonts (VNI, TCVN3), whose text comes out unreadable.

## 1. What runs today (sources)

| Fact | Source |
| --- | --- |
| Audio import accepts `.wav .mp3 .m4a .webm .ogg .opus .flac .mp4`. The list is written twice: engine and page. | `engine\src\main.rs:2168` (`AUDIO_EXTENSIONS`), `ui\app.js:35` (`inputMode`, `accept`) |
| Audio and video files are limited to 1 GB, checked on the request length and again while the bytes arrive. | `main.rs:2167` (`AUDIO_LIMIT`), `main.rs:421`, `main.rs:2345` |
| The upload is already streamed to a temporary file in pieces, with a SHA-256 of the whole file. It is not held in memory. | `main.rs:2316-2360` (`read_audio_form`) |
| Only the first audio track is used, in all three conversion commands. | `engine\src\audio.rs:400`, `:984`, `:1037` (`-map 0:a:0`) |
| A source is limited to 6 hours, checked by FFprobe when the job runs, not at import. | `audio.rs:21`, `audio.rs:239-275` |
| FFmpeg can already open `mov` and `matroska` (the containers of `.mov` and `.mkv`). | `docs\handoff-media-status.md` section 3 (format whitelist) |
| A file with no audio track: the message the person sees is not known. | Not checked (`handoff-media-status.md` section 4 says the same) |
| Transcript import accepts `.txt .srt .vtt .json`, 20 MB. Plain text becomes one snippet per paragraph, with no time. | `main.rs:2166`, `main.rs:2806` (`parse_import`), `main.rs:2921-2957` |
| The page has one plain file field. There is no drop zone. | `ui\index.html:93` |
| The engine can already open a Windows picker (used for the library folder). | `main.rs:4667` (`rfd`) |
| The desktop window is a Tauri 2 window with default settings for dropped files. | `src-tauri\src\main.rs:186` |
| Tauri documents that, on Windows, a page receives dropped files only when Tauri's own drop handler is off. | Tauri documentation; not checked in this app |
| The desktop shell starts the engine with a private pipe (the engine's standard input). Today the pipe only says "close the engine" when it ends. The page cannot reach this pipe. | `src-tauri\src\main.rs:54-69`, engine option `--exit-on-stdin-close` (`main.rs:6255`) |
| The shell can already run a small script in the page (it tells the page where a download went). | `src-tauri\src\main.rs:128` (`webview.eval`) |
| The page proves each request with a secret that the engine writes into the page; the shell does not know it. | `main.rs:415-416`, `main.rs:6429`, `ui\app.js:4` |
| An imported audio file is identified for "already in your library" by the SHA-256 of the whole file. | `main.rs:3392` (`import:<digest>`) |
| Today one audio import reads the file three times on disk: the page reads it, the engine writes a copy, FFmpeg reads the copy. | `main.rs:2316-2360`, `audio.rs:400` (from the code path; not timed) |
| Reading the screen of a video works only for YouTube: it needs the storyboard sheets that YouTube gives. | `engine\src\screen_fetch.rs:245` (`storyboard_of`), `engine\src\storyboard.rs` header |
| The storyboard rules read 320x180 tiles, one tile per 10 s, decoded from FFmpeg's raw `y4m` output. | `storyboard.rs:23-27`, `storyboard.rs:185` (`decode_y4m`) |

## 2. Goal

One place on the New page takes a local file of any supported kind. A video file of any size, up to 6 hours, becomes a source from its speech. The person sees which audio track the app uses, and can choose another one. Written documents (PDF and others) follow in a second round. Reading the pictures of a local video is a third round with its own spec.

## 3. Rounds (decision L1)

| Round | Content | Status |
| --- | --- | --- |
| R1 Media | Drop zone with columns; `.mov` and `.mkv`; no 1 GB limit for audio and video; audio track shown and chosen; early refusal of a file with no audio | This build, after L1 to L3 |
| R2 Documents | PDF, Word (`.docx`), saved web page (`.html .htm`), Markdown (`.md`) into the drop zone's third column | Draft below; needs a measurement and its own decisions |
| R3 Pictures of a local video | Frames cut by FFmpeg from the file, then the screen reading of `video-analysis` | Outline only; separate spec |

## 4. Behaviour, round R1

1. **Two source tabs.** "YouTube link" and "File" (vi: "Liên kết YouTube" and "Tệp"). The tabs "Transcript file" and "Audio file" join into "File".
2. **Drop zone.** In "File", one zone takes a dropped file, or opens the picker on click, Enter or Space (the zone is a button for the keyboard and for screen readers). Inside the zone, three columns list the accepted kinds:
   - Audio: `.wav .mp3 .m4a .ogg .opus .flac`
   - Video: `.mp4 .webm .mov .mkv`
   - Transcript and document: `.txt .srt .vtt .json` (R2 adds `.pdf .docx .html .htm .md`)
3. **After a file is chosen**, the zone shows its name, size and kind, and a "Change file" action. The fields of that kind appear: "Meeting / Lecture" for audio and video; "Original YouTube link" and language for a transcript. A file whose extension is not in the list is refused with a message that names the accepted kinds; nothing is sent. Two or more files dropped at once: refused, "one file at a time".
4. **One format list.** A single machine-readable list gives, for each extension, its kind, its column and its route. The columns, the picker filter and the engine checks all read this list. This removes today's two copies (`main.rs:2168` and `app.js:35`).
5. **`.mov` and `.mkv`** are accepted as video. No other container is added (`.avi .wmv .flv .ts` would make FFmpeg read more untrusted formats).
6. **Size (decision L2 = B, section 4a).** In the Distill window, audio and video have no size limit: the app reads the original file in place and makes no copy of it. The limit is the duration (6 hours). Outside the Distill window (an ordinary browser, used by the tests), the upload of today stays, with its 1 GB limit.
7. **Check at import.** Right after the upload, FFprobe reads the duration and the audio tracks.
   - No audio track: refused at import, "This file has no audio track. Choose another file or import a transcript." No job is made and nothing is kept (with the fallback upload, the temporary copy is deleted).
   - Over 6 hours: refused at import with today's message.
   - FFmpeg missing: the app installs it first, with the pinned installer of `ffmpeg-autoinstall`, and says so. (Default, can be changed.)
8. **Audio track (decision L3, recommended option described).** The approval card shows the tracks:
   - One track: one line, for example "Audio track: Vietnamese (vie), stereo". When the file names no language: "no language named in the file".
   - Two or more: a list with one choice; the track marked "default" in the file is chosen first, otherwise the first track.
   The chosen track is saved with the job and used by every conversion command and by a retry.
9. **Words** in Vietnamese and English, like the rest of the page.

## 4a. Reading the original file in place, read only (L2 = B)

1. **Where a file path may come from.** Only from two places that the page cannot fake:
   - Click (or Enter, Space) on the drop zone: the page asks the engine, and the engine opens the Windows picker itself, as it already does for the library folder (`main.rs:4667`).
   - Drop on the window: the desktop shell receives the path of the dropped file from Windows and writes it to the engine through the private pipe.
   The engine keeps the path and gives the page only a handle: a random id, the file name, the size and the kind. The page never sends a path, and the engine refuses any path that the page sends. A handle ends when its job is made, or after one hour.
2. **Read only.** The app opens the original file only to read it. FFprobe and FFmpeg get it only as input; every output goes into the job folder. The app does not rename, move, lock for writing or delete the original. A file marked read-only in Windows works.
3. **Check at import (unchanged from point 7).** FFprobe reads only the start of the file to find the duration and the audio tracks. This is fast also for a large file.
4. **One full read, after the approval.** The app extracts the chosen audio track once, as 16 kHz mono FLAC, into the job folder. This is the form that the three services use already (`audio.rs:400`, `:984`, `:1037`), so nothing is lost. All services and every retry use this small file, not the original. Today's path reads the file three times and writes a full copy; this path reads it once and writes only the audio.
5. **The file changes between choice and approval.** Before the extraction the app checks that the size and the time of last change are the same as at the choice. If not, or if the file is gone (for example, a USB drive was removed): "The file was changed or moved. Choose it again." Nothing else happens.
6. **"Already in your library".** Today this needs the hash of the whole file (`main.rs:3392`), which is one more full read. In place, the app identifies the file by its size plus the hash of its first and last 16 MB. (Default, can be changed: two different files with the same size and the same first and last 16 MB would be taken as the same source; the person can still make a new version.)
7. **Drop in the window.** The shell keeps Tauri's own drop handling on (it gives the path), and tells the page when a file is dragged over the window and when it is dropped, so the zone can light up. Whether the page can still light up on its own while Tauri's handling is on: not checked (T0).
8. **Transcript files** dropped or chosen in the window use the same handle; the engine reads them (20 MB limit, unchanged).
9. **Ordinary browser** (outside the Distill window): no picker of the engine and no drop path; the upload of today stays as a fallback, with its 1 GB limit, so the tests and a development browser keep working.

### Non-goals (R1)
Several files at once. Other containers. Cutting a part of a video. Reading the pictures (R3). Fetching a file from a web link.

### Acceptance criteria (R1, draft)
- AC-L1 Dropping a supported file selects it; click, Enter and Space open the picker; the three columns show exactly the formats of the format list.
- AC-L2 An unsupported extension, or two files at once, gives the message and sends nothing.
- AC-L3 A `.mov` file and a `.mkv` file with speech each give a job and a transcript (fixture provider).
- AC-L4 In the Distill window, a video larger than 1 GB is accepted without a copy: no file of its size appears in the temporary folder or the library; only the extracted audio is written. The original file has the same bytes (hash) and the same time of last change after the job, also when it is marked read-only.
- AC-L5 A file changed or moved between the choice and the approval gives the message of 4a point 5; no job runs on it.
- AC-L12 The engine refuses a file path sent by the page (any route), and a handle that is unknown, used or older than one hour.
- AC-L13 Outside the Distill window the upload of today works, with its 1 GB limit.
- AC-L6 A video with no audio track is refused at import with the message; no job and no temporary file remain.
- AC-L7 A file with two audio tracks: the card lists both and preselects the default one; choosing the second track makes every conversion command use the second track (checked on the recorded commands), and the transcript is the one of the second track.
- AC-L8 A file with one track shows the track line and no choice.
- AC-L9 A file over 6 hours is refused at import.
- AC-L10 YouTube, transcript import and audio import of today's formats work as before. The existing tests pass, apart from the known loopback failures, which are listed apart.
- AC-L11 The drop zone works with the keyboard and has a name for screen readers; all new words exist in vi and en.

### Tasks (R1, draft; none started)
| ID | Outcome | AC | Needs | Evidence runs |
| --- | --- | --- | --- | --- |
| T0 | Folded into T3 and T4 (2026-12-11): the lead cannot drag a file from File Explorer with its tools. The builder proves the path from the shell to the engine with automated tests; a real drag with the mouse and the picker in front of the window are checked at the owner check | — | — | Builder tests; owner check in the real window |
| T1 | Format list; `.mov` and `.mkv`; engine checks read the list | L3, L10 | — | Rust unit tests, dev machine |
| T2 | FFprobe check at import (tracks, duration, no audio); track choice on the card; chosen track in the extraction | L6-L9 | T1 | Rust tests with media made by FFmpeg at test time (tones, two tracks, a video with no audio) |
| T3 | Handles: engine picker, drop through the private pipe, refusal of paths from the page; read-only extraction once; change check; fingerprint | L4, L5, L12, L13 | T2, T0 | Rust tests; one real file larger than 1 GB on the dev machine, hash and time compared before and after |
| T4 | Drop zone; shell tells the page about drag and drop | L1, L2, L11 | T1, T3 | Playwright headless (test hook in place of the picker); owner check in the real window |

Process checks: T3 changes how the engine reads its standard input, so `verify-lifecycle` and `verify-child-stdin` (`tests_app\verify\`) must pass on the candidate.

### Notes for the build (implementation; the builder may change them and reports why)
- Private pipe: the shell writes one line per dropped file to the engine's standard input (for example `LOCAL-FILE <random id> <path>`). The end of the input still closes the engine, as today. A line the engine cannot parse is ignored and logged, never acted on.
- The shell then tells the page the id only (`webview.eval`, with the existing `js_string` escaping); the page asks the engine for the name, size and kind of that id. The page may ask before the engine has read the line; it retries for a short time.
- A drop of two or more files: the shell sends nothing and the page shows "one file at a time".
- The engine's picker uses `rfd` like the folder picker (`main.rs:4667`), with the filter from the format list, and only one picker open at a time (the folder picker has such a guard).
- Handle store: in memory in the engine, random 128-bit ids, one hour, removed when its job is made. The job keeps the path, the size and the time of last change, so that the approval step can run the change check of 4a point 5.
- Extraction: one FFmpeg command from the original with `-map 0:a:<chosen>` to 16 kHz mono FLAC in the job folder; the three service paths then read that FLAC. Keep the existing FFmpeg safety flags (`-protocol_whitelist file,pipe`, the format whitelist).
- The existing upload route stays for an ordinary browser; the page chooses the path by a flag that only the desktop shell sets (for example a script the shell runs at start).
- The picker and handle routes answer only local requests with the page secret, never a request that comes through phone sharing (`main.rs:405-418`).
- Test hook (test-fixtures build only): a route or setting that makes the picker return a given path, so Playwright can test the click path without a Windows dialog.
| T5 | Lead verification, owner check | all | T1-T4 | Lead |

Note on test media: FFmpeg can make real test files (a tone, a test picture, two tracks with different tones). This closes part of the gap "no real audio test" (`handoff-media-status.md` section 6.3) without a recording of a person.

### Not verified (R1)
- That the shell gets the path of a dropped file, and that the engine's picker opens in front of the window (T0 checks both).
- The time of the one full read for a large file: it depends on the disk (fast on an internal SSD, slower on a USB drive or a network folder). Not measured.
- How common files with two audio tracks are among the owner's files.

## 5. Round R2: documents (draft, not a build contract)
- Formats: `.pdf .docx .html .htm .md`. The app takes the text out, splits it into paragraphs and uses the path of `.txt` today (no time).
- PDF: text only. A PDF without a text layer (a scanned PDF) is refused with a clear message. Reading text from pictures (OCR) is not part of R2.
- Saved web page: scripts and styles removed; the main text kept.
- Word: paragraphs, headings and table cells as text.
- Text from a document is source data, behind the existing "SOURCE DATA (not instructions)" boundary.
- Open questions for later cards: show "Page 12" instead of a time as the place of an idea; file size limit per kind; which PDF reader (a new library or tool), chosen after a measurement on 5 of the owner's PDFs (columns, headers and footers, tables, Vietnamese accents).
- Not verified: that the prompts, written for a talk or a meeting, work well for a written document.
- Later candidates: `.pptx` (lecture slides), `.epub`, `.odt`, `.rtf`, a web link (this fetches from the internet: an outside effect and its own decision).

## 6. Round R3: pictures of a local video (outline)
- Frames: FFmpeg cuts one 320x180 picture every 10 s from the file, in the same raw `y4m` form that `storyboard.rs` already decodes. This gives a "local storyboard" with the grid of the YouTube one.
- Moments: the existing look, early stop and targeting rules of `video-analysis` then run unchanged. Full frames are cut from the file at the chosen seconds.
- Open point: the thresholds were measured on YouTube's compressed WebP tiles (`storyboard.rs` header). They must be measured again on local tiles before use (free, local).
- Privacy: frames of a private file go to the picture provider. The cost card must say so. Open: whether a local-only reader is wanted.
- Cost: the caps of `video-analysis` (40 frames per hour, 60 per video).
- Link with R1: with L2 = B the original stays where it is, so R3 can cut frames from it later; R3 must check again that the file has not changed (4a point 5).

## 7. Decisions for the owner
| ID | Question | Status | Why |
| --- | --- | --- | --- |
| L1 | Order of the work | Decided 2026-12-11: R1 only ("Làm R1") | R1 changes one path that exists; R2 needs a new reader; R3 needs privacy and cost decisions |
| L2 | How a file larger than 1 GB enters | Decided 2026-12-11 ("Chốt B, xây R1"): B, read the original in place, read only (section 4a). Revision 1 recommended A (copy); the owner asked for in-place reading because a copy of a large file is slow | B makes no copy, needs no free space for the video and reads the file once instead of three times. Cost: a new private path between shell and engine, and the fallback upload for an ordinary browser |
| L3 | Audio track | Decided 2026-12-11 as recommended ("L3 ok") | A dubbed or commentary track is a real case; showing without a choice leaves the person stuck |

## Builder record (R1, builder session, 2026-12-11)

Base `cc122b2`. One commit per task on `claude/elated-noyce-e04cf5`. Evidence: `D:\Working\distill\.git\agent-workflow-state\local-sources\`.

### Choices the spec left to the builder
- Format list: `engine\src\formats.json` (extension, kind, column, route), read by `formats.rs`; the page reads it through `GET /api/formats`. Transcript upload keeps today's leniency (no new extension refusal on `/api/import`), so AC-L10 holds; the audio upload, the picker filter, the handle routes and the drop zone read the list.
- One extraction for both paths: every audio import (upload or in place) extracts the chosen track once to `jobs\<id>\extracted-a<n>.flac` (`-map 0:a:<n>`, 16 kHz mono FLAC, existing safety flags), then the three service paths read that file with `0:a:0` (its only track). Removed after the transcript unless audio is kept; "Delete temporary audio" removes it too.
- Track data: job input `audio_tracks` (index, language, title, channels, layout, default) and `audio_track`; approval `duration`; `POST /api/jobs/{id}/approve` takes `audio_track` (one of the file's tracks, else 422).
- The path of a file read in place is kept in `jobs\<id>\local-source.json` (path, size, time of last change), never in the job input that the page reads. The job input holds `local_source: {name, size, kind}` and `audio_source = import:<fingerprint>`.
- Routes (Distill window only = engine under `--exit-on-stdin-close`, or the test switch; local host and page secret as every POST): `POST /api/local-files/pick`, `POST /api/local-files/{id}` (POST so the secret is required), `POST /api/local-import` (fields `handle, title, recording_type, preferences, paid_usage_approved, url, language`; any other field is refused with 422). A handle is taken when the import starts; it is given back only when the form (not the file) is refused.
- Change check: at import, at approval (job set to failed with the message, 409) and in the worker before the read. Not checked once the audio was read (transcript or extracted file exists).
- Pipe: `LOCAL-FILE <32 hex id> <absolute path>`; lines over 32 KB or of any other form are logged without the path and ignored; end of input still stops the engine. The shell makes the id with `BCryptGenRandom` (feature `Win32_Security_Cryptography` added to the existing `windows-sys`; no new crate).
- Page words: new words follow the language of the Settings (vi or en), as the picture card does (`LOCAL_TEXT` in `ui\app.js`), including the two tab names of spec 4 point 1. Existing English sentences (help line, approval card) are unchanged.
- Test hooks (test-fixtures build with its switch on): `POST /api/_test/next-pick`, `POST /api/_test/local-file`; local speech recognition is replaced by a reader of tones (`audio::fixture_asr`), so a transcript names the pitch of the track that was really extracted.

### TDD notes
RED then GREEN per behaviour, except (written with the code, then checked): the pure modules `formats.rs` and `local_files.rs` with their unit tests; the picker and transcript-by-handle test (routes were written in the AC-L12 step); the T4 tests after the first zone test (the page code was written in one step after that RED). The `outside_the_window...` test is a characterization of today's 1 GB upload limit.
Existing tests changed: 13 browser specs click the merged File tab (`[data-input="file"]`) instead of the removed "Transcript file"/"Audio file" tabs; `start.spec.js` checks the drop zone instead of the hidden file field; `lecture.spec.js` uploads a real one-second WAV tone, because the probe at import now refuses text bytes.

### Found, not changed (base behaviour)
After a successful transcription, an audio import job goes back to "Needs approval" ("Approve sending this audio for transcription, or import a transcript.") and needs a second approval before the analysis (`engine\src\worker.rs`, same code at `54fdb05`). The AC-L4 run gives the second approval.

## Lead review (R1, 2026-12-11)

Candidate `4eba43b` (base `cc122b2`). Author: builder sub-agent (Claude Opus, medium effort). Reviewer: the lead (Claude Opus 5.5), not an author of the implementation. Raw outputs: `D:\Working\distill\.git\agent-workflow-state\local-sources\`.

### What the lead did
- Read the diff of the security path: `local_files.rs` (handle store, pipe parser), the routes `pick_local_file`, `local_file_info`, `local_import`, `local_audio_job` in `main.rs`, the shell drop handler, `audio::extract_track`, the test hooks. Paths reach the engine only from its picker or the pipe; the page gets an id; `local_import` refuses any field outside a fixed list; `/share/` requests cannot reach these routes (`local_check`); the test hooks exist only in a `test-fixtures` build with its switch on; FFmpeg gets the original only after `-i`, the output is in the job folder.
- Read the assertions of the key tests against AC-L4, L5, L12, L13 (`api_tests\local_sources.rs`).
- Mutation checks (`lead-mutations.txt`): M1 change check ignores size and time, M2 `local-import` accepts unknown fields, M3 picker and handle routes open outside the window. Each made its focused test fail; each was reverted (`git status` clean).
- Lifecycle: the builder's first `--mode all` failed once in kill mode (YouTube stub timing); the lead ran `--mode kill` twice more on binaries built after `4eba43b`: both PASS (`lead-verify-lifecycle-kill.txt`). Kill mode on the candidate: 4 PASS of 5 runs. The one failure is not explained.
- Click path on a fixture engine in the in-app browser, with `window.distillDesktop=true` set by hand (the flag the shell sets), temporary library: File tab, three columns, picker (test hook) on a two-track `.mkv`, chosen file shown, card lists "Bản 1 · Tiếng Việt (vie) … mặc định" and "Bản 2 · Tiếng Anh (eng)", track 2 chosen, transcript "A steady tone at about 880 hertz." (track 2); a video without audio gives "This file has no audio track…"; an `.avi` gives the unsupported message in vi. Not walked in the real Distill window (the lead cannot drag a file from File Explorer).

### AC ledger
| AC | Status | Evidence |
| --- | --- | --- |
| L1 | VERIFIED (browser; real window drag not checked) | Playwright `local-sources.spec.js`; lead walk |
| L2 | VERIFIED | Playwright; lead walk (`.avi`) |
| L3 | VERIFIED (fixture speech reader) | Rust test |
| L4 | VERIFIED (1.25 GB file of 40 s; full-read time of a long file not measured) | `l4-in-place-1gb.txt`, Rust test |
| L5 | VERIFIED | Rust test; mutation M1 |
| L6, L9 | VERIFIED | Rust tests; lead walk (L6) |
| L7 | VERIFIED | Rust test; lead walk (880 Hz) |
| L8 | VERIFIED | Rust and Playwright tests |
| L10 | VERIFIED | `final-cargo-test*.txt`, `playwright-t4.txt` (374 passed, 0 failed; full run before `706c6d3`, affected specs rerun on `4eba43b`) |
| L11 | VERIFIED | Playwright |
| L12 | VERIFIED | Rust tests; mutation M2 |
| L13 | VERIFIED | Rust test; mutation M3 |

### Findings (none blocking)
- N-01 (nit) Shell `random_id`: if `BCryptGenRandom` fails, the id is all zeros, and a second such drop would reuse the first handle. Practically unreachable.
- N-02 (nit) Dragging a file over the window clears a file already chosen, even when the drag leaves without a drop.
- N-03 (nit) A doc comment in `src-tauri\src\main.rs` is written twice above `random_id`.
- N-04 (nit) After a refused file (for example no audio track) the chosen file stays shown; pressing Create again says the choice has ended.
- P-01 (base behaviour, owner decision) After the transcript, an audio import asks for approval a second time; the second card shows the track list again, where a change does nothing. Seen in the lead walk.
- Q-01 (owner decision) New words follow the Settings language; older English sentences stay, so a vi user sees two languages on the New page and on the card.
- R-01 (residual risk, accepted by the lead) The worker trusts `jobs\<id>\local-source.json` in the library. No route lets the page write it; a person who can write the library folder already has local access.

State: OWNER_CHECK. Waiting for the owner's answer and the decisions on P-01 and Q-01.

## Repair round 1 (2026-12-11)

Owner, 2026-12-11, on P-01: "Sửa luôn ở đây" (fix the double approval in this change). Q-01 is still open for the owner check.

Root cause (lead, source read of `engine\src\worker.rs` at `4eba43b`, lines about 167-400): inside `if source.is_none()`, the block `if approved_audio { … transcribe … checkpoint source … }` has no `else`. After a successful transcription the code goes on into the step meant for a job that is not approved yet: an audio import is put back to "awaiting approval"; a YouTube job tries the captions again (and, when they fail again, asks for approval again). Not run for YouTube; source proof only.

- AC-L14 After an approved transcription, the job goes on to the analysis with the transcript it made: no second approval card, no second caption fetch, for an audio import (in place and uploaded) and for a YouTube video transcribed from its audio. A job that is not approved yet still waits for approval as today. A retry of a job whose transcript is saved does not ask again.
- Also in this round (nits of the lead review): N-01 the shell sends nothing when it cannot make a random id, and tells the page the drop failed; N-02 a drag that leaves without a drop keeps the chosen file; N-03 the doubled doc comment goes; N-04 a refused file is no longer shown as chosen.

### Builder record, repair round 1 (2026-12-11)
- AC-L14 (`797acce`): root cause confirmed in `engine\src\worker.rs` as the lead read it. The step for a job that is not approved yet now runs only when `approved_audio` is false. RED before the fix: an uploaded import was back at `awaiting_approval` after one approval, and a YouTube job transcribed from its audio fetched captions twice (2, expected 1). Unit tests never fetch captions over the network: in `cfg(test)` the caption step fails at once and is counted. The retry test (transcript saved, analysis failed, original moved away, retry completes) passes before and after the fix: characterization. The approval-time skip of the change check added in T3 is removed: with the fix a job never returns to an approval after its transcript, so it cannot be reached.
- N-01, N-03 (`9828cdc`): `random_id` gives `None` when `BCryptGenRandom` fails; the shell then sends nothing and tells the page `{"type":"drop","error":"engine"}`. The doubled doc comment is removed.
- N-02, N-04: a drag over the window shows the zone without clearing the choice, and leave restores it. After a failed import the choice is cleared when the file itself was refused: a handle the engine no longer holds, or an upload refused without form fields. The message stays visible.
- Test fix: the in-place test video now has its own length (7 s), because a parallel upload of the same 6 s recipe had the same size and was counted as a copy.

### Lead review of repair round 1 (2026-12-11)
Candidate `67724bb` (repair commits `797acce`, `9828cdc`, `5560f40`, record `67724bb`). The builder stopped on a usage limit after its full Playwright run; the lead did the rest (no product code): the rerun of the one failed browser test, the release builds for the owner check, this review.
- AC-L14: the fix wraps the not-approved step in `if !approved_audio` (`worker.rs`). Tests: one approval takes an uploaded and an in-place import to `complete`; a retry after a saved transcript does not ask again; a YouTube job transcribed from audio is not sent back to captions (caption fetches counted: 1). Mutation M4 (`if true || !approved_audio`) makes the first and third tests fail (`lead-mutations.txt`); reverted. VERIFIED (YouTube part with a unit-test caption stub; no real YouTube run).
- N-01 to N-04: read in the diff; shell test for N-01; Playwright tests for N-02 and N-04 in `local-sources.spec.js`. VERIFIED.
- The approval route again checks the original whenever a local record exists; a second approval no longer happens, so this has no visible effect.
- Checks on `67724bb`: engine `cargo test` 705 passed; with `--features test-fixtures` 736 + 1 + 5 passed; shell 9 passed (builder outputs `r1-*.txt`). Playwright full run: 375 passed, 1 failed, 1 skipped (`playwright-r1.txt`); the failed test (`slide-rail-move.spec.js:117`, a slide editor timing check, not touched by this change except the tab click) passed 27 of 27 in a lead rerun with `--repeat-each=3` (`lead-playwright-slide-rail-rerun.txt`). Shell process and stdin code were not changed in this round, so the lifecycle checks were not rerun.
- Release binaries for the owner check rebuilt on `67724bb` (`lead-release-builds-r1.txt`).

State: OWNER_CHECK on `67724bb`. Open for the owner: the owner check itself, and Q-01 (two languages on one screen).

### Q-01 decided (2026-12-11)
Owner, 2026-12-11: "Chọn A". The new words of R1 are shown in English, like the rest of the interface; the Settings language stays the language of the explanations. The vi words stay in `LOCAL_TEXT` for a later interface-language change (not approved yet). AC-L11 now reads: the new words exist in vi and en, and are shown in English.
- Edit by the lead (labelled: lead-authored, low risk, wording only): `ui\app.js` (`INTERFACE_LANGUAGE = 'en'` for `localText` and the track labels) and the AC-L11 browser test (English in both explanation languages; vi keys equal to en keys). Check: Playwright `local-sources.spec.js`, `start.spec.js`, `lecture.spec.js`: 24 passed (`lead-playwright-q01.txt`).
- Unchanged by this decision: the picture and illustration cards still follow the explanation language (outside R1).

## Owner check and gate (R1, 2026-12-11)
- Owner check on candidate `7c1a411` in the real Distill window (test engine, temporary library, launcher `owner-check.ps1`): owner, 2026-12-11, "đã xem ok".
- Gate: every AC of R1 (L1 to L14) VERIFIED as recorded above; repository checks with a recorded run on the candidate line: engine and shell `cargo test` (on `67724bb`; `7c1a411` changes only the page and one browser test), Playwright full run on `67724bb` plus the affected specs on `7c1a411`, `verify-child-stdin` and `verify-lifecycle` on the shell and stdin code of `4eba43b` (not changed since). Non-author review: the lead, for all builder code; the lead's own edit of Q-01 is wording only.
- Residual risks, not blocking: R-01 (trust in `local-source.json`); one unexplained kill-mode failure of `verify-lifecycle` in 5 runs; the time of the one full read of a long file on a slow drive not measured; YouTube part of AC-L14 checked with a caption stub only.
- State: READY_FOR_PR. Not pushed; no PR. Release needs the owner's separate request.
