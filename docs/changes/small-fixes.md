# small-fixes

Five small items the owner asked for on 2026-12-10 ("làm số 4"). Branch `claude/small-fixes`, base master `5fdfefe`. Items B, C and D are built, A and E are findings only. Nothing is pushed, no PR.

## Items

| Item | Result | Commit |
|---|---|---|
| A. Internal review notes shown to the learner | Found where they come from and where they show. Not fixed: what to show in their place is a product decision (options below). | none |
| B. Screen block table: number column | The "Số" / "Number" column shows only when a number or unit adds something beyond the printed text. | `56030f8` |
| C. Test race on `PATH` | Fixed in tests only. | `e6cd963` |
| D. Test build must have two isolated folders | A binary built with `test-fixtures` refuses to start without both folders. | `0699b38` |
| E. 18 Playwright tests that always fail here | Cause found (AdGuard changes HTML on loopback). Not changed: the cause is outside the repo. | none |

## A. Internal review notes shown to the learner (not fixed, owner decision needed)

Cause. The grounding reviewer is a model call. Its free-text reasons often cite the ids it was given (units `extraction_NNNN_uN`, relationships `..._rN`, snippets `sNNNNNN`) because `REVIEW_INSTRUCTION` and `HEADLINE_INSTRUCTION` (`engine/src/pipeline.rs:42`, `:48`) do not forbid ids. The app stores the sentence as written and shows it as written:

- Written: `pipeline.rs:883` pushes `Source review: {reason}` into a unit or relationship `caveats` and marks it `uncertain`; `pipeline.rs:886` pushes `{item_id}: {reason}` into `warnings`, which are merged into `knowledge.limitations`; headline review reasons go to `main_conclusion_caveats` (`pipeline.rs:2060`).
- Study page: `engine/assets/reader/reader.js` lines 22 (overview needs source review), 31 (source scope and limitations), 39, 46, 61, 68, 69, 90, 113 (unit and relationship caveats); no-script fallback in `engine/src/renderer.rs` (unit caveats, and the source snippet `id` printed in bold).
- Deck: `renderer.rs` `notes_for` (line 580, speaker notes "Caveats", up to 3 per unit), the recap slide from `main_conclusion_caveats` (line 1600), and the "Limits and source" slide from the first 5 `limitations` (lines 1716-1730).
- Real example: fixture `tests_app/fixtures/spec-pages.json`, deck `recap-run3`: `main_conclusion_caveats` holds `s000006`; `limitations` holds `extraction_0000_r2`, `s000006`, `s000008`, `extraction_0000_u4`, `s000001`, `extraction_0000_u1`.

Why not fixed. PRODUCT.md principle 1 says uncertainty is never hidden for the sake of polish, so the notes must stay; but a model-written sentence that names an id has no obvious plain replacement. That is the product decision the brief names.

Options (recommended: 1).

1. Replace each id inside a shown sentence by its human label: a unit or relationship id by its title, a snippet id by its time mark (mm:ss), and drop the id when it has none. Drop the app-made `{item_id}: ` prefix. Done at display time; stored records stay as they are; old pieces render right without a model run.
2. Strip ids silently. Simple, but can leave broken sentences ("see  and ").
3. Hide every note that contains an id. Breaks principle 1; not recommended.
4. Re-run the review. Not allowed (no model call), and old pieces would stay as they are.

With option 1 also decide: does the English prefix "Source review:" stay in Vietnamese pieces? And ask the review prompts to stop citing ids for new pieces (a second, separate change).

## B. Number column of the screen block table

`engine/assets/reader/screen.js`, `printed()`. A row "adds" when its number (with unit) is not empty and differs from its own printed text after spaces and case are removed. The "Số" / "Number" column shows when at least one row adds; the printed-text column always shows. The rule is equality, not "contained in": the stored `number` and `unit` are checked in `screen.rs` to be tokens of the item's own text, so a "contained in" rule would hide the column every time. A shown column keeps the stored value on every row. The no-script fallback (`renderer.rs` `screen_fallback`) and the deck screen slide (`screen_slides.rs`) never had a number column, so they are unchanged.

Tests (`tests_app/browser/screen-display.spec.js`): changed header and row assertions; new "the number column is left out when every number only repeats its printed text" and "the number column rule: a number that adds nothing beyond its text leaves the column out" (repeats, spaces and case, number only, label, no number, one row that adds, qualifiers).

Evidence: before the change 29 passed; with the new tests and the old code 4 failed for the right reasons; after the change `31 passed (54.2s)`. Screenshots looked at: `D:\Working\distill\.git\agent-workflow-state\small-fixes\before\page-vi.png` (columns "Chữ in trên slide" and "Số" repeat "210°C | 210 °C"), `...\after\page-vi.png` (only the label and the printed text), `...\after\page-vi-number-column.png` (the evidence block keeps "Số" with "90 °C").

## C. Race on `PATH` in tests

`api_tests::without_tailscale_the_share_offers_the_serve_command` changes `PATH` under `ENV_LOCK` while the fake-tool tests in `screen_fetch.rs` (`.cmd` launchers that call `powershell` by name) ran without the lock. Result: "'powershell' is not recognized", and `remove_dir_all` error 32 on a folder a killed tool still held.

Fix, tests only. `ENV_LOCK` is now an `RwLock` (`engine/src/api_tests.rs`): `env_changes()` for a test that changes the environment, `env_as_it_is()` for a test that needs it stable. Readers run together, so the fake-tool tests are not made to wait for each other. The 14 fake-tool tests in `screen_fetch.rs` take `env_as_it_is()`; the two `slide_export.rs` tests use the right guard. A `remove_folder` helper retries `remove_dir_all` (50 times, 100 ms) and then leaves the folder. New test `a_tool_started_while_another_test_changes_path_still_runs`. No production code changed.

Evidence: red with the old mutex: deterministic "'powershell' is not recognized". Green: five `cargo test` runs in a row each `test result: ok. 488 passed; 0 failed; 13 ignored` (18.23s, 17.15s, 18.19s, 19.12s, 20.84s); two at once `488 passed` (17.48s, 17.81s); four at once `488 passed` four times (28.73s, 29.59s, 23.17s, 28.16s).

## D. A test build refuses to start without its two folders

`engine/src/test_guard.rs`: `refusal()` is a pure function of the two values and a "is an existing folder" test; `enforce()` applies it to the process and exits with code 2 and a message on stderr. It is the first call in `main()` (`engine/src/main.rs`), before the options are read and before any folder or database is opened. It is compiled only with the `test-fixtures` feature (and in unit tests); a release build contains no call of it. An empty value counts as not set. The message names which variable is missing or is not a folder, and the path.

Scripts. `tests_app/browser-server.js` already set both variables, but to folders that did not exist yet: with the guard the server failed ("writing the spec pages failed (exit 2)"), so it now makes both folders first. `tests_app/verify/src/bin/verify_lifecycle.rs` (`apply_env`) the same. `verify_child_stdin.rs`, `installer/smoke.ps1` and `package.ps1` use the release engine and are unchanged. `APP_GUIDE.md` has one paragraph in "Developer verification".

Tests. 5 unit tests in `test_guard.rs`. 4 process-level tests in `engine/tests/test_build_guard.rs` (`[[test]]` with `required-features = ["test-fixtures"]`, so a plain `cargo test` does not build it): they start the real binary and check no start, no folder made, the message, and that a start with both folders works. Each start sets `DISTILL_TEST_FIXTURES=1`, and `LOCALAPPDATA` points into a fresh scratch folder, so a broken guard could only fall back inside the scratch folder, never to the owner's library. Deliberate difference from the "always set all three" rule: the refusal cases leave out or break the two folder variables, because that is what they test.

Evidence: before the guard 3 of the 4 process-level tests failed (the engine kept running until killed after 20 s); after: `test result: ok. 4 passed; 0 failed ... finished in 0.67s`. Playwright server with the guard but the old script: failed to start (exit 2); with the fixed script: the number-column specs `2 passed (13.2s)`. `verify-lifecycle.exe` mode alone on a `test-fixtures` engine: `RESULT alone: PASS`. A build without the feature, started with folders that did not exist, still started and made its library (READY printed). `cargo test`: `493 passed; 0 failed; 13 ignored`. `cargo test --features test-fixtures`: `522 passed; 0 failed; 16 ignored` and the process-level binary `4 passed`.

Open question for the owner: the guard does not also require `DISTILL_TEST_FIXTURES=1`. A feature build started without the switch would use the real credential store but still the isolated folders.

## E. The 18 Playwright tests that always fail on this machine (not changed)

Error: `apiRequestContext.get: Parse Error: Expected HTTP/, RTSP/ or ICE/`.

Common point. Each of the 18 tests calls the Playwright `request` fixture (Node's own HTTP client) for a route that returns HTML: `request.get('/')` in the auto fixtures of `start.spec.js` (8 tests) and `provider-hub.spec.js` (6 tests), the export or phone download in `lecture.spec.js` (:5, :100), the deck `/page` in `looks.spec.js` (:39) and the export in `workspace.spec.js` (:12). Those six call sites are the only HTML-returning `request.get` calls in the suite. JSON calls through the same fixture, and pages opened in the browser, pass (about 266 tests).

Cause. AdGuard (service `Adguard Service`, running) changes HTML on loopback. Raw-socket read of the test engine on `127.0.0.1`: the engine sends `Content-Length: 55452` and 55452 bytes (its page file has no "adguard" text); the bytes received are 55745, 293 more. AdGuard put `<script ... src="//local.adguard.org?...&app=powershell.exe ...">` into the page head and did not change the length. The last 293 bytes of the page come after the declared length and are read as the start of the next response, so Node's strict parser fails. JSON responses are not touched. It is the same thing as E-01 in `docs/changes/rust-port.md`. Other clients: Node `fetch` (undici) reads the page without error; `http.get` fails on `/` (also with `Connection: close` and with `--insecure-http-parser`); it is not tied to one port (tried 8795, 8796, 28796).

Test of a test-side change (not kept). In `start.spec.js` only, reading `/` with Node `fetch` instead of `request.get` made all 8 tests in that file pass (`8 passed (25.3s)`). Reverted.

Why not changed. The cause is the owner's security software, and the repo already records owner decision OD-01 (add a loopback exclusion). Nothing in the engine or the test server is wrong. Nothing was changed in AdGuard or any system setting.

Options (recommended: 1).
1. Owner adds the loopback exclusion for 127.0.0.1 in AdGuard (OD-01). The tests then use the real HTTP path; no code change.
2. Replace the six HTML calls by a small test helper that reads with Node `fetch`. It would pass here, but it hides the machine problem, and the body that AdGuard changed is cut at the declared length (the last 293 bytes of a page are lost), so a check on the end of a page could be wrong.
3. Leave as is and keep the 18 in the known-failure list (`docs/agent-workflow/project-setup.md`).

## Whole-suite results

Run on the branch before this record was added (head `0699b38`), from PowerShell, with a private `CARGO_TARGET_DIR` and `DISTILL_TEST_PORT=8795`:

| Suite | Base `5fdfefe` | Branch |
|---|---|---|
| `cargo test` | 487 passed, 13 ignored | `493 passed; 0 failed; 13 ignored` |
| `cargo test --features test-fixtures` | 516 passed, 16 ignored | `522 passed; 0 failed; 16 ignored`, and `test_build_guard` `4 passed; 0 failed` |
| `npx playwright test` (headless) | 18 failed, 266 passed | `18 failed`, `268 passed (8.8m)` |

The 18 failures are the same 18 names as the base (lecture :5 and :100, looks :39, provider-hub :36 :49 :76 :98 :116 :128, start :18 :52 :77 :94 :102 :118 :132 :157, workspace :12), all `apiRequestContext.get: Parse Error: Expected HTTP/, RTSP/ or ICE/` (18 of 18; see E). The 2 extra passed tests are the two new number-column tests from B. The `cargo test` run counts include the 5 unit tests of D (and 1 test of C: 487 + 1 + 5 = 493); the fixtures run adds the same 6 tests (516 + 6 = 522).

## Not verified

- A: no fix, so nothing to verify. No piece was rendered to count ids in the output.
- B: the rule was checked on the fixture pages and the edge-case page in Chromium only; a real piece with a number that adds something was not looked at.
- C: Windows only (`#[cfg(windows)]`). The race was shown deterministically; it was not seen to fail by chance on the old code in the repeated runs.
- D: a hand run of the real desktop shell (`distill.exe`) was not done; `verify-lifecycle` alone mode ran on a `test-fixtures` engine only. The installer smoke test was not run.
- E: AdGuard was not changed, so it is not shown that the exclusion makes the 18 pass.
