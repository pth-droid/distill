# Change: remove the Python app (remove-python)

- Opened: 2026-12-03 by the lead from the owner's request "nếu app rust chạy ổn thì tiến hành create PR release và loại bỏ app python đi", after the Rust app was released (PR #13, merge 13f46f8). Owner decision: remove Python completely, test tools included.
- Lane: STANDARD, risk MEDIUM (test infrastructure is rebuilt; the behaviour reference goes away). Uncertainty: bounded; the Rust app already does everything without Python.
- Worktree: `D:\Working\distill-worktrees\rust-port`, branch `claude/remove-python`, base `13f46f8`.
- Evidence root: `D:\Working\distill\.git\agent-workflow-state\remove-python\`.

## Goal
The repository holds only the Rust desktop app: no Python source, no Python package files and no Python needed to build, test or run it. Node stays as the browser-test tool (Playwright).

## Non-goals
- Rewriting engine comments that name the Python module a Rust module was ported from.
- `engine/src/pyjson.rs` stays: it keeps content hashes compatible with libraries the Python app wrote.
- Historical plans and reports (MASTER_PLAN, FEASIBILITY, EVALUATION, BUILD_STATUS, docs/superpowers, the audit brief) stay as history.
- LICENSE stays as it is.

## Decisions
| ID | Decision |
| --- | --- |
| R-D1 | The web UI moves from `distill/web` to `ui/`; the page and slide assets the engine embeds move from `distill/reader_assets` to `engine/assets/reader/`. |
| R-D2 | The browser fixture library is described once as JSON (`tests_app/fixtures/browser-library.json`, dumped from the Python fixtures before their removal). The engine, in `test-fixtures` builds only, builds that library itself with the Rust store and renderer. |
| R-D3 | The Playwright web server is a Node script; there is one Playwright config, for the Rust engine. |
| R-D4 | The lifecycle and child-stdin checks become Rust programs; their tool stubs are native or `.cmd`, not Python. |
| R-D5 | Tests that compare Rust with Python (api_parity, data_compat) and the Python app's own tests are removed with the Python app. |

## Acceptance criteria
- AC-R1 No `*.py`, `requirements*.txt`, `pyproject.toml`, `poetry.lock`, Python launch/setup scripts, `youtube_transcript_api/`, the old `rust/` prototype or the upstream library's `.github/` files remain.
- AC-R2 Engine, shell, package script, installer and tests use `ui/` and `engine/assets/reader/`; the installed app smoke passes (27/27).
- AC-R3 `npx playwright test` runs the browser suite against the Rust engine with no Python installed or used; result equal to the last Rust run (65 passed; only the 18 known AdGuard parse errors, E-01, fail).
- AC-R4 The lifecycle check (close, kill, alone) and the child-stdin check run without Python and pass on the current build; each still fails on the defect it guards (RED proof).
- AC-R5 The UI no longer tells the person to use Python (pip, the app's Python, the Python Package Index) and names local transcription as it works in Rust (Qwen3-ASR).
- AC-R6 README, APP_GUIDE and `docs/agent-workflow/project-setup.md` describe building, running and testing the Rust app.

## Tasks
| Task | Outcome | ACs | Owner | Status |
| --- | --- | --- | --- | --- |
| R1 | Change record, fixture JSON dump | — | lead | in progress |
| R2 | Move UI and reader assets, update every path | AC-R2 | lead | done (4d13061) |
| R3 | Engine fixture seeding + Node web server + single Playwright config | AC-R3 | builder (Sonnet) | done (c5c3c4b, 0cf426b; merged 4f54d46) |
| R3b | Spec pages without Python: figures, layouts, reader-grammars built their pages with Python in `beforeAll` (43 tests, missed by the lead's first mapping, found by the builder) | AC-R3 | builder (Sonnet) | done (0cf426b) |
| R4 | Lifecycle and child-stdin checks in Rust | AC-R4 | builder (Sonnet) | done (5620366; merged c390d5d) |
| R5 | Delete Python app, tests, tools; UI wording; docs | AC-R1, AC-R5, AC-R6 | lead | done (6a02525, 8cbfd3c) |
| R6 | Full verification | all | lead | done (gate on 8cbfd3c, Python removed from PATH) |

## Builder results and review
- R3: `--seed-test-library <json>` and `--write-test-pages <json> <dir>` (`engine/src/test_seed.rs`, `test_pages.rs`) exist only with the `test-fixtures` feature and act only with `DISTILL_TEST_FIXTURES=1`; 17 new engine tests, RED then GREEN. `tests_app/browser-server.js` builds, writes, seeds, serves and leaves a detached janitor; yt-dlp is a `.cmd` stub answering `--version` (only lecture.spec :241 reads it). Builder run with Python hidden from PATH: 65 passed, the 18 AdGuard failures. Lead review: spec diffs remove only the Python `beforeAll` blocks; every assertion unchanged.
- R4: crate `tests_app/verify/` (verify-lifecycle, verify-child-stdin, lifecycle-stub, stdin-stub). The stdin stub makes the call Python's start-up makes (`SetFilePointerEx` on stdin), which blocks on a synchronous pipe with a pending read. RED: child-stdin FAIL without `take_stdin`; lifecycle `alone` FAIL without `contain_children`, `close` FAIL without `close_library`; close/kill have no RED from the containment revert because the shell's own job object covers them. GREEN: lifecycle all modes 3 runs (one without Python), child-stdin 5 runs. Lead review: PID-reuse guard kept (`procs.rs`). New test-tool dependency `rusqlite` 0.32 (bundled SQLite, from the local offline cache) for the integrity check; it is not part of the app.

## State
READY_FOR_PR (2026-12-03): gate on 8cbfd3c with Python removed from PATH: engine 102 passed (124 with test-fixtures), shell 5, package + installer 29.4 MB, smoke 27/27, lifecycle close/kill/alone PASS, child-stdin PASS, Playwright 65 passed + the 18 AdGuard parse errors (E-01), no *.py file left. Evidence: `D:Workingdistill.gitgent-workflow-stateemove-pythoninalsummary.txt`. Not verified: a clean-machine install; the 18 AdGuard-blocked tests.
