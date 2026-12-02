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
| D-04 | ffmpeg/ffprobe are NOT bundled (the local full build is 222 MB each). As in the Python app, they are found on PATH and Settings reports when they are missing; only the audio fallback needs them. | Default, can be changed |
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
| T1 | Rust browser test harness + full Playwright run against Rust, fixes until green; shell enables the worker | AC-01, AC-02, AC-03 | — | Dev machine, temp library, headless Chromium | pending |
| T2 | Security and lifecycle checks with fixes | AC-05, AC-06 | T1 | Dev machine, real desktop window | pending |
| T3 | HTTP differential Rust vs Python + data compatibility | AC-04, AC-07 | T1 | Dev machine, two temp libraries | pending |
| T4 | NSIS installer and installed-app smoke | AC-08 | T1 | Dev machine, temp install folder | pending |
| T5 | Real run on a short video | AC-09 | T4 | Installed app, isolated library, Codex subscription | pending |

## Evidence log
(filled as tasks complete)
