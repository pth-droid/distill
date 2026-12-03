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
| R2 | Move UI and reader assets, update every path | AC-R2 | lead | pending |
| R3 | Engine fixture seeding + Node web server + single Playwright config | AC-R3 | builder | pending |
| R4 | Lifecycle and child-stdin checks in Rust | AC-R4 | builder | pending |
| R5 | Delete Python app, tests, tools; UI wording; docs | AC-R1, AC-R5, AC-R6 | lead | pending |
| R6 | Full verification | all | lead | pending |

## State
IN_PROGRESS
