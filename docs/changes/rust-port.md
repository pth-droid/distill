# Change: finish the Rust/Tauri port (rust-port)

- Opened: 2026-12-03 by the lead from the owner's /dev request: "finish the plan to port to Rust, work autonomously until complete, then test throughout again and fix errors so the app runs completely."
- Lane: LARGE (several milestones: verification harness, parity, packaging). Risk: MEDIUM-HIGH (local security boundary, process lifecycle, shared library database written by both apps). Uncertainty: bounded investigation; architecture already decided in the design spec.
- Session scope: the owner explicitly scoped this session to the whole remaining plan (M1-M4 below). No push, PR, merge or release.
- Worktree: `D:\Working\distill-worktrees\rust-port`, branch `claude/rust-rewrite`, base `ff89ca5` (contains origin/master `6a87dc9` + local master `f6930a2`).
- Parent plan: `docs/superpowers/specs/2026-11-08-distill-rust-rewrite-design.md`; status brief `docs/2026-11-25-distill-rust-rewrite-audit-brief.md` (partly stale: work dated 2026-11-27 added the phase-5 routes, Host check and security headers after it was written).
- Evidence root: `D:\Working\distill\.git\agent-workflow-state\rust-port\`.

## Goal
The Rust desktop app (Tauri shell + Rust engine, no Python) does everything the Python app does for the owner, passes the existing UI test suite, is safe on the local machine, and installs from one Windows installer.

## Non-goals
- Rewriting the frontend (`distill/web`) beyond fixes needed for parity.
- Removing the Python source from the repository (it stays as the behavior reference).
- Live Groq, DeepSeek or custom paid API calls; a real Tailscale share to the tailnet.
- Code signing, auto-update, tray icon, mobile app.

## Decisions
| ID | Decision | Status |
| --- | --- | --- |
| D-01 | Tests use temporary libraries and stubbed credentials only; the owner's real library and Credential Manager entries are never touched by tests. | Default, from project-setup |
| D-02 | Test hooks (fixture AI provider, no-network captions) are compiled only behind a Cargo feature that release builds do not enable. | Default, can be changed |
| D-03 | Installer: NSIS, per-user install, unsigned, built with the NSIS already on this machine (`%LOCALAPPDATA%\tauri\NSIS`), no new package dependency. WebView2 is present on Windows 11; the installer checks for it. | Default, can be changed |
| D-04 | ffmpeg/ffprobe are NOT bundled (the local full build is 222 MB each). They are found beside the app, on PATH, or in the app's own config folder. When missing, an audio job installs them once (pinned release, SHA-256 checked) before it starts; Settings shows the state and offers the same install (change ffmpeg-autoinstall, 2026-12-05). The first version of this row said Settings reported them; it did not until then. | Default, can be changed |
| D-05 | One real end-to-end run on a short YouTube video with the default Codex subscription connector (captions path), to prove the app works with real data. It uses a small part of the owner's subscription allowance. | Default under the owner's "test throughout" instruction, can be changed |

## Acceptance criteria
- AC-01 Build: `cargo build --release` succeeds for `engine/` and `src-tauri/`; `cargo test` passes in both (counts recorded).
- AC-02 Jobs run in the desktop app: the shell starts the engine with the worker enabled; a job submitted through the UI reaches a published page.
- AC-03 UI parity: the existing Playwright suite in `tests_app/browser/` runs against the Rust engine (same fixture data and fixture AI provider as `tests_app/browser_server.py`) and passes. Any test that cannot apply is listed with its reason; none is silently skipped.
- AC-04 API parity: for the same fixture library and requests, Rust and Python return the same status codes and equivalent JSON/HTML for the library, settings, jobs, generation page/details/export, slides edit/save/structure/layout-options/layout-preview/export, share and share/download routes, except the accepted deltas A1-A10 in the brief. The behaviors in `tests_app/test_deck_edits.py`, `test_deck_structure.py`, `test_share.py`, `test_slide_export.py` hold in Rust.
- AC-05 Local security: a request with a foreign `Host` gets 403 (except GET/HEAD `/share/{id}`); non-GET without the token or with a foreign `Origin` is refused; the token compare is constant-time; responses carry nosniff, no-referrer, no-store and the default CSP; saved pages keep the reader sandbox policy.
- AC-06 Lifecycle: closing the window, normally or by killing the shell, while a job is running leaves no `distill-engine.exe`, `yt-dlp.exe`, `ffmpeg.exe` or `transcribe-cli.exe` child alive, and the library database opens cleanly afterwards with the job recoverable.
- AC-07 Data compatibility: Rust opens a library made by Python and keeps it readable by Python after Rust writes (new job, slide edit, share copy, look change); library relocation and backup work in Rust on isolated data.
- AC-08 Installer: one installer puts Distill, the engine, the UI, yt-dlp and transcribe-cli in a per-user folder with a Start menu shortcut; the installed app starts and serves the UI with Python hidden from PATH; uninstall removes the program files and keeps the library. A clean-machine test is not possible here (no Windows Sandbox) and stays UNVERIFIED.
- AC-09 Real run: one short real YouTube video produces a learning page in the installed Rust app with the Codex subscription connector.

## Milestones and tasks
| Task | Outcome | ACs | Blocked by | Evidence runs | Status |
| --- | --- | --- | --- | --- | --- |
| T1 | Rust browser test harness + full Playwright run against Rust, fixes until green; shell enables the worker | AC-01, AC-02, AC-03 | — | Dev machine, temp library, headless Chromium | done |
| T2 | Security and lifecycle checks with fixes | AC-05, AC-06 | T1 | Dev machine, real desktop window | done |
| T3 | HTTP differential Rust vs Python + data compatibility | AC-04, AC-07 | T1 | Dev machine, two temp libraries | done |
| T4 | NSIS installer and installed-app smoke | AC-08 | T1 | Dev machine, temp install folder | done |
| T5 | Real run on a short video | AC-09 | T4 | Installed app, isolated library, Codex subscription | done |

## Environment findings (2026-12-03)
- E-01 AdGuard (AdguardSvc) filters loopback HTTP on this machine: it inserts a `local.adguard.org` script into HTML and sends the extra bytes after the unchanged Content-Length, so a client that reuses the connection reads garbage as the next response. 18 Playwright tests fail with "Parse Error: Expected HTTP/" on BOTH the Python and the Rust backend (start.spec x8, provider-hub.spec x6, lecture.spec :5 :100, looks.spec :39, workspace.spec :12). Not changed by agents (owner's security software). Owner decision OD-01: add a loopback exclusion so these tests can count as passed.
- E-02 Drive D: was 100% full; build output moved to `C:\Users\phant\AppData\Local\distill-build\` (`CARGO_TARGET_DIR`).

## Differences from Python accepted by the lead (low-risk, can be changed)
- P1 deck records (lecture.json, knowledge.json, edit-history.json) are LF in Rust, CRLF in Python; content equal; each app hashes its own files; cross-editing works (data_compat).
- P2 fixed instead: /api/health now says "running"/"external" like Python.
- P3 static files: no charset on text/javascript and an empty 404 body.
- P4 local transcription is Qwen3-ASR in Rust (design decision D10), Local Whisper in Python.
- P5 a malformed transcript import answers 500 in both apps (shared Python defect: CaptionError not caught); Rust's 500 keeps the security headers. Separate fix proposed.
- P6 HTML line endings mix CRLF/LF in Rust; browsers parse them the same.
- Security deltas (T2): a missing Host gets 403 in Rust; HEAD /share/{id} is answered like GET; refused requests carry the security headers.

## Evidence log
| Task | Candidate | Result | Evidence |
| --- | --- | --- | --- |
| T1 | dbec72d | Rust and Python Playwright both 59 passed / 18 failed (same 18, E-01); the 18 pass on Rust through a fresh-connection evidence route (27/27); engine tests 78 (83 with fixtures); shell 3; desktop shell enables the worker (unit test + real shell run with a transcript import reaching a page). Root causes fixed: worker never enabled; Settings started yt-dlp on every load. | `agent-workflow-state/rust-port/T1/` |
| T4 | 7e89050 | Installer 29.3 MB; installed-app smoke 27 passed, 0 failed (Python hidden from PATH; uninstall keeps the library). | `.../T4/smoke-run1.log` |
| T2 | 873b5bc | AC-05 all clauses met (10 HTTP-level tests; constant-time token; headers on refusals; library-move race reproduced and fixed with a gate). AC-06 close/kill/alone: no survivors, integrity ok, job reclaimed after the lease. Fixed: engine children outliving an engine outside the shell's job; WAL left unchecked-pointed on exit. | `.../T2/` |
| T3 | 898b584 | API parity 576 checks, 576 same, 46 routes (real headless Edge exports); data compatibility 68/68. Fixed: settings validation, job/look timestamp format, objective/takeaway length messages, look validation shape. | `.../T3/` |
| Lead | fb7321d / 73628f1 | Merges of T4 and T2; micro-fixes: timed-out yt-dlp killed, health worker wording, packaging honours CARGO_TARGET_DIR. Integrated run: engine 96 (101 with fixtures), shell 3, installer smoke 27/27, data compat 68/68, lifecycle PASS, pytest 232, Playwright Rust = Python (59 passed, same 18 AdGuard failures). Parity 564/576 until the T2 refusal-header delta was named S1, then 576/576. | `.../final/` |
| T5 | 128b0f2, 0906828, 8dec174 | Real run (installed-build engine, isolated library, Codex subscription, 9-minute Vietnamese video). Run 1 FAILED: yt-dlp timed out 3 times (tools inherited the engine's watched stdin pipe and blocked at start-up) → fixed 128b0f2, RED/GREEN by `tests_app/verify_child_stdin.py` (20.1 s stuck → 1.0 s). Run 2 FAILED: "Transcript content hash does not match" (serde_json read 11.440000000000001 as 11.44) → fixed 0906828 with float_roundtrip, RED/GREEN unit test. Run 3 PASSED: page ready in 751 s, 17 AI calls, 560,173 input / 32,048 output tokens; the saved page renders with 5 sections, a visual and no JS errors. Non-author review of 128b0f2: APPROVE; hardening F-01..F-03 applied in 8dec174. | `.../T5/`, `.../T5-run3.log` |
| Final | 8dec174 | Full rerun on the final candidate: engine 97 passed (102 with fixtures), shell 3, installer 29.4 MB + smoke 27/27, API parity 576/576 across 46 routes, data compatibility 68/68, lifecycle close/kill/alone PASS, child-stdin PASS, pytest 232 passed, Playwright Rust 59 passed = Python 59 passed (same 18 AdGuard parse errors, E-01). | `.../final2/summary.txt` |
| Final3 | 0edb2ef (+ lifecycle tool fix) | Release gate after OC-1..OC-4 and Gemini: engine 102 passed (107 with fixtures), shell 5, package + installer 29.4 MB, smoke 27/27, API parity 576/576 across 46 routes, data compatibility 68/68, child-stdin PASS, pytest 232, Playwright Rust 65 passed / Python 64 passed (+1 Rust-only skip), same 18 AdGuard parse errors (E-01). Lifecycle "kill" first reported Discord processes as survivors: PID reuse made them look like children of the shell's WebView2; `verify_lifecycle.py` now leaves out a "child" older than its parent; rerun close/kill/alone PASS. | `.../final3/summary.txt`, `.../final3/09-lifecycle-rerun.log` |

## Owner check feedback (2026-12-03)
| ID | Owner report | Cause | Fix | Evidence |
| --- | --- | --- | --- | --- |
| OC-1 | Presenting: hide the top and bottom bars after 5 s and give the slide the whole window. | Bars took fixed rows; the slide kept a 16 px frame. | `lecture.js`/`lecture.css`: while presenting on a wide screen (not edit mode, notes or the phone copy) the bars float over the slide, fade out after 5 s without pointer movement and return on a pointer move, Tab or a touch; the slide fills the window. | `tests_app/browser/deck-chrome.spec.js` (RED on the old assets, GREEN after) |
| OC-2 | Slide editor: thumbnails overflow the card border. | The thumbnail was a fixed 166 px in a column that a scroll bar or a wide number makes narrower. | `lecture-edit.css`/`lecture-edit.js`: the thumbnail takes the column width and the slide is scaled to it. | same spec; headless check with a real 15 px scroll bar |
| OC-3 | Processing screen: "Export HTML" does nothing. | In the desktop shell WebView2 saved the file to Downloads silently (no handler, no visible panel). Reproduced in the real window through CDP. | `src-tauri`: an `on_download` handler saves to Downloads under a free name, tells the page "Saved to …" and opens File Explorer on the file. | shell unit tests (RED/GREEN); raw-CDP run in the real window: old build silent, new build shows the message and the file |
| OC-4 | Settings > AI providers: "No API connections yet" shows next to an "Existing DeepSeek connection"; hide the section when nothing is saved; title the DeepSeek entry "DeepSeek". | The empty message counted only the new API connections, not the older DeepSeek one. | `index.html`/`connections.js`/`app.css`: "Your connections" is one block, hidden when there is no API connection and no DeepSeek connection; the empty message is gone; the entry is titled "DeepSeek". | `tests_app/browser/connections-section.spec.js` (RED, then GREEN on both backends); `provider-hub.spec.js` updated |

## Added scope: connection kinds and native Google Gemini (owner, 2026-12-03)
Owner request: "in AI providers add the options OpenAI-compatible API endpoint and key, and Google Gemini API keys". Owner decisions: native Gemini API (not Gemini's OpenAI-compatible endpoint); Rust app only, the Python app gets no new features.
- AC-G1 "Add a connection" starts with a choice of kind: OpenAI-compatible, Google Gemini, Anthropic. Google Gemini fills in the name, the endpoint `https://generativelanguage.googleapis.com/v1beta` and the format; the person enters the API key and the model.
- AC-G2 Rust saves a connection with `protocol: "gemini"` (settings and connection routes accept openai, anthropic, gemini; anything else is 422).
- AC-G3 Rust sends `POST {endpoint}/models/{model}:generateContent` with the key in the `x-goog-api-key` header, never in the URL; system instruction, user text, `maxOutputTokens` 8192 and JSON output (`responseMimeType`) when JSON mode is on. A model ID with characters outside letters, digits, `.`, `-`, `_` is refused before any request.
- AC-G4 Rust reads the reply: text parts (thought parts skipped), usage as input/output/total tokens, `MAX_TOKENS` as the output-limit error the other formats give, a blocked prompt or a safety stop as a clear invalid-output error; HTTP errors as for the other formats.
- Accepted delta G-P1: the Python app refuses `protocol: "gemini"` (422).
- Not verified here: a live call to Google (needs the owner's key) → owner check.

## State
READY_FOR_PR (2026-12-03): owner asked to release when the Rust app runs well; release gate Final3 green. Earlier: OWNER_CHECK, every AC met on candidate 8dec174 except the items marked UNVERIFIED in the owner report (AC-03: 18 tests blocked by AdGuard on both backends; AC-08: clean-machine install). Not pushed, no PR, nothing released.
