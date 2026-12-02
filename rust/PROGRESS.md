# Rust rewrite progress

## 2026-11-08 — Phase 1 in progress

- Isolated the Rust engine, desktop shell, and a UI snapshot under `rust/`. Python remains in its existing paths.
- The engine locates the existing selected library and inspects the database read-only. A missing or moved library is reported unavailable; no database is created. The health response reports the page count when inspection succeeds.
- The shell starts the engine on a loopback port, waits for readiness, and requests shutdown by closing its stdin. It kills the engine if it does not exit in time or fails startup.
- Phase 1 is not complete: library pages and settings are not yet exposed, durable storage and worker are not ported, and installer/resource paths and Windows process-tree cleanup remain open. Do not use this prototype to manage the real library.
- Phase 0 ASR numbers are recorded in the design document; timestamp quality and long-source results are not yet validated.
- Verification: `cargo test` passed the isolated SQLite inspection test; `cargo check` passed for the desktop shell. A separate isolated smoke check verified health, UI asset serving, graceful engine shutdown, and port closure. The desktop window and process-tree cleanup have not been tested.

## Next checkpoint

Finish desktop resources, package paths and compatibility tests. Port worker and remaining API contracts in isolated increments. Test a real descendant sidecar and startup failure paths before processing is enabled.

## 2026-11-08 — Read-only library checkpoint

- Added a separate Rust prototype screen to search the saved library and open saved pages. The library API matches Python's record shape and search filter for the tested fixture. The page endpoint restricts files to the library and applies the Python reader's sandbox policy.
- `cargo test` passed. `rust/tests/verify_library.py` passed against an isolated library created by Python: response comparison, page contents and sandbox, missing and outside-library files, unchanged database, engine shutdown, and headless mobile browser navigation and search.
- Saved pages are served as stored. Python's dynamically applied custom slide looks are not yet implemented; appearance parity and real-library compatibility remain unverified. The test fixture is not the owner's library.

## 2026-11-08 — Preferences and slide looks checkpoint

- Added a read-only Rust preferences endpoint, with copied defaults and the same connection-default behavior as Python. The endpoint is deliberately separate from Python's full settings contract, which also reports credentials, tools, storage and look swatches.
- Saved lecture slides now receive their designed look and stored colour/font overrides. The Rust binary embeds a snapshot of look assets; no Python runtime is required. Changes to Python's design must be explicitly synchronized to Rust during migration.
- Isolated integration verification compared preferences and a custom slide page with Python output, including a bundled font, and passed. The local AdGuard service injected a script into the HTML response during testing; the comparison removes that script only. Browser appearance on actual slide decks remains unverified.

## 2026-11-08 — Windows lifecycle checkpoint

- The desktop shell places the engine in a Windows Job Object configured to terminate processes when its handle closes. If protection cannot be established, startup fails and the engine is stopped. Normal close first requests graceful shutdown.
- `cargo test --manifest-path rust/src-tauri/Cargo.toml` passed the Job Object test. `rust/tests/verify_desktop.py` launched the actual desktop window against an isolated library and confirmed that both a normal window close and forced shell termination stopped the engine.
- A future sidecar descendant and the small interval between engine spawn and assignment have not been tested. Installer, worker, and end-to-end processing remain unfinished.

## 2026-11-08 — Portable prototype checkpoint

- Added a repeatable release build script that places the shell, engine and UI together in a new output directory. The shell finds its engine and UI next to the executable, without a Python runtime or the repository as its working directory.
- Built the prototype and ran the desktop lifecycle test from a separate temporary working directory; the UI was served, and both normal and forced exit stopped the engine. This is a development prototype, not an installer or a complete application. It was tested on the development machine, not a clean Windows installation.

## 2026-11-08 — HTML export checkpoint

- Added download of the displayed saved HTML, including the stored slide-look overrides, to the read-only Rust viewer. The same library path checks apply to viewing and exporting. The current filename uses a generic learning-page prefix, including for slide decks.
- The isolated integration and headless browser checks passed for export, navigation and blocked outside-library access. The earlier portable artifact predates this checkpoint; rebuild it to include export.

## 2026-11-08 — Read-only job history checkpoint

- Added `GET /api/jobs`, returning the latest 100 jobs without worker lease fields. An isolated fixture comparison against Python's public job records passed. No job can be created, resumed, cancelled, or processed by Rust yet.
- Rebuilt the portable prototype after the HTML export checkpoint and repeated the separate-working-directory desktop lifecycle check. That build predates the job-history endpoint.

## 2026-11-08 — Queue primitives checkpoint

- Implemented isolated Rust primitives for claiming a job and renewing its lease. They follow the existing single-active-job gate, reclaim expired work, skip cancelled work, and reject a moved library. These primitives are not connected to the application or the real library.
- Rust tests passed for lease ownership, expiry, cancellation, moved-library rejection, and two simultaneous claimers against one isolated SQLite database. A checkpoint primitive also checks its name, owner and cancellation state. These primitives need full compatibility and relocation-race tests; job transitions, sidecars and the processing pipeline remain to be ported before a Rust worker is enabled.

## 2026-11-08 — Queue compatibility checkpoint

- Added guarded heartbeat, checkpoint, cancellation and lease-release primitives. Writes take a SQLite write transaction and reject a library marked as moved; the server still does not call these functions.
- `rust/tests/verify_queue.py` created two isolated libraries and compared the resulting job and checkpoint records after equivalent Rust and Python operations, including cancellation and recovery. The results matched. This is one controlled sequence, not proof of full worker compatibility or restart behavior.
- Queue tests also cover quota delays and the exact lease-expiry boundary. A Windows Job Object test now confirms that a descendant process is terminated along with its parent. The startup interval before assignment remains untested.

## 2026-11-08 — Source input checkpoint

- Added a Rust YouTube link parser, isolated from the application until source ingestion is ready. A small corpus of accepted and rejected links matched Python, including host spoofing, credentials, port restrictions, shared links and mobile links.
- This does not retrieve captions or process video. Subtitle import, provider connections, processing and long-source verification remain outstanding.

## 2026-11-08 — Subtitle parsing checkpoint

- Added isolated SRT/VTT cue parsing with timestamps, speaker labels, markup removal and entity decoding. A small Vietnamese/English corpus, including malformed timing, matched the Python parser. This parser is not wired to imports or the worker, and broader caption compatibility remains unverified.
- Added plain-text paragraph splitting with unknown timing; it does not invent timestamps. Rust unit tests passed for the tested paragraph cases.
- Updated the queue compatibility and Windows process-tree tests: guarded queue operations matched Python for the tested sequence, and closing the Job Object terminated a spawned descendant. None of these tests used the owner's library.
- Added read-only individual job lookup, including a missing-job response. The isolated library integration test compared its response with Python and passed.
- Extended the real desktop smoke test with a fake engine that reports invalid readiness and remains alive. The shell exited and the test found no surviving fake engine. A readiness timeout and failures before process assignment still need separate coverage.

## 2026-11-08 — Subtitle validation checkpoint

- Added validation for empty or duplicate cues and invalid or reversed timestamps. Fixture comparisons against Python's transcript model passed for the tested valid and invalid subtitle cases. These functions remain disconnected from the runtime while the complete source contract, content hash, and worker are being ported.

## 2026-11-08 — Export naming checkpoint

- Exported lecture decks now use the same filename prefix as Python; other learning pages retain their own prefix. The isolated integration check passed for both formats, page safety, read-only database behavior, and browser navigation. The previously built portable artifact does not include this change.

## 2026-11-08 — Startup timeout checkpoint

- Extended the Windows desktop smoke test with an engine that never reports readiness. The shell stopped it after the startup timeout; normal exit, forced exit, and invalid readiness also passed. Process failure before assignment to the Windows Job Object remains unverified.
