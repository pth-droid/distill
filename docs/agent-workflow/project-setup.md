# Project Setup — Distill

Filled 2026-12-03 by the lead (Claude Code, claude-opus-5-5) from repository evidence.
Template: `D:\Working\Dev system\workflow\project-setup.md`. Machine facts: default
`D:\Working\Dev system\local\machine-setup.md`.

## Project and records
Machine setup file: default (Dev System `local/machine-setup.md`).
Repo/root and supported shell/OS: `D:\Working\distill` (origin github.com/pth-droid/Youtube-Summarize); Windows 11, PowerShell 5.1 and Git Bash.
Repo instructions and their scope: none in the repo (no AGENTS.md / CLAUDE.md); owner's global instructions apply.
Installed dev-guardrails path: `D:\Working\Dev system\dev-guardrails\SKILL.md`.
Spec/decision source(s) and authority: `MASTER_PLAN.md` (Python V1); Rust rewrite: `docs/superpowers/specs/2026-11-08-distill-rust-rewrite-design.md` and `docs/2026-11-25-distill-rust-rewrite-audit-brief.md` (owner-requested). Python app under `distill/` is the behavior reference.
Active change record or index: `docs/changes/<change-id>.md` (first: `docs/changes/rust-port.md`).
Allowed evidence/scratch directory and retention: `D:\Working\distill\.git\agent-workflow-state\<change-id>\` (outside worktrees; kept until release housekeeping).
Approved test environment / isolated data; production endpoints to avoid: temporary libraries created per test run (`DISTILL_DATA_DIR`, `DISTILL_CONFIG_DIR` in a temp folder). Never use the owner's real library (`D:\temp\ytb-summarize lib`, selected through `%LOCALAPPDATA%\VisualLearningConfig`) or the owner's Windows Credential Manager entries in tests. No paid provider (DeepSeek, Groq, custom API) calls without owner approval.

## Existing check commands (inspect scripts for effects)

| Purpose | Exact command + working directory | Environment/data effects | Required stage | Evidence source |
| --- | --- | --- | --- | --- |
| Focused test (Rust engine) | `cargo test --bin distill-engine` in `engine/` | Temp dirs only; `#[ignore]` tests are live (network/AI) | During TDD | `engine/src/*.rs` tests |
| Focused test (Rust shell) | `cargo test` in `src-tauri/` | Creates Windows Job Objects for test children | During TDD | `src-tauri/src/job.rs` |
| Python reference tests | `.venv\Scripts\python.exe -m pytest app_tests tests_app -q` in repo root | Temp libraries; stubs for keyring/providers | Before PR when Python or shared assets change | `tests_app/`, `app_tests/` |
| Build | `cargo build --release` in `engine/` and `src-tauri/` | Writes `target/` | Before packaging | Cargo manifests |
| Browser / UI (Python server) | `npx playwright test` in repo root | Starts `tests_app.browser_server` on port 8766 (`DISTILL_TEST_PORT`) with a temp library | Before PR for UI changes | `playwright.config.js`, `tests_app/browser/` |
| Package smoke | `.\package.ps1` in repo root | Builds, stages `dist\Distill`, starts engine on a temp library | Before release | `package.ps1` |
| Full checks / CI | UNKNOWN: no CI workflow runs the app tests (`.github/` holds only issue templates) | — | Local only | `.github/` |

## Authorization (actual source required)

| Action | Allowed scope / denied / unknown | Source of authorization |
| --- | --- | --- |
| Read repo / write local records | Allowed | Owner /dev request 2026-12-03 |
| Edit approved product/tests | Allowed within the active change's scope | Owner /dev request 2026-12-03 ("finish the Rust port plan") |
| Run isolated tests / start local services | Allowed on loopback with temp data | Owner /dev request 2026-12-03 |
| Create branch/worktree / local commits | Allowed (sibling `D:\Working\distill-worktrees\<change-id>`) | Owner /dev request; owner asked on 2026-12-03 to save the Rust work on branch `claude/rust-rewrite` |
| Install dependencies / change environment | Not granted beyond the repo's existing manifests and tools already on the machine | Owner global instructions |
| Push / create PR / update remote issues | Not granted | Separate owner approval |
| Merge / deploy / live migrations | Not granted by this workflow | Separate owner approval |

## Worktree-first setup
Primary checkout / actual main worktree / common Git directory identity: `D:\Working\distill` on `master`; common dir `D:\Working\distill\.git`. The primary checkout holds untracked copies of `engine/`, `src-tauri/`, `rust/`, `docs/` (the pre-branch originals); do not edit them.
Verified origin identity / base branch (expected main) / fetch policy: origin `https://github.com/pth-droid/Youtube-Summarize`, default branch `master`; fetch before a new change.
Approved sibling worktree parent / branch naming convention: `D:\Working\distill-worktrees\<change-id>`; branches `claude/<change-id>` (existing repo convention).
Durable runtime state/evidence root OUTSIDE retiring worktrees: `D:\Working\distill\.git\agent-workflow-state\<change-id>\`.
How installed skills/workflow are available in fresh worktrees: read-only from `D:\Working\Dev system` (absolute path).
Existing unmerged installation / bootstrap copy or stable read path, if any: none.
Isolation strategy for ports, test database, secrets and Docker resources: random loopback port (engine binds `127.0.0.1:0`) or `DISTILL_TEST_PORT`; temp library per run; credential access stubbed or pointed at a test-only target. No Docker use.
Ownership / one-writer-per-worktree and parallel-change policy / worktree creation permission source: one writer per worktree (daily-workflow.md section 1); owner /dev request.
Resource ledger template: `D:\Working\Dev system\workflow\resource-ledger.md`.
Release facts: not filled (no release-setup.md yet); release is out of scope until the owner asks.

## /dev entry and proportional scope (version 4)
Actual installed command/adapter and host discovery evidence: Claude Code `/dev` command (invoked 2026-12-03).
Actual invocation: `/dev`.
Existing command/skill name conflicts and resolution: none found.
Workflow router path and canonical dev skill path: `D:\Working\Dev system\workflow\dev-router.md`; `D:\Working\Dev system\dev-guardrails\SKILL.md`.
Policy for clear direct repair requests / authorized local edits and worktrees: as in dev-router.md.
Active initiative/change/milestone index: `docs/changes/`.
Test-environment lifecycle/data cleanup/retention: temp libraries are removed by the test that made them.
