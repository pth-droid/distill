# Change: a release number that tells one copy from the next (app-version)

- Opened: 2026-12-24. Lane: SMALL. Risk: low (no data, no network, no paid service).
- Worktree: `D:\Working\distill\.claude\worktrees\vigorous-grothendieck-3f4044`, branch `claude/app-version`, base 5d4e530.
- Approval: the owner asked for a version number to tell an upgrade from the copy before it ("nên cho một số phiên bản app để phân biệt upgrade") and approved the proposal ("Chốt, làm đi", 2026-12-24): three numbers, 0.2.0 for the release with the summary video, shown in the app, one source, a build mark. Not approved: push, PR, merge, a new installer for the owner.

## Problem
The window, the engine and the installer carried 0.1.0 since the first build. The app showed no number. On 2026-12-24 the folder `dist` held five installers named 0.1.0; the copy of 23 December and the copy of 24 December (with the summary video) could not be told apart: `Distill.exe` had the same version text and the same size in both.

## Behaviour
| ID | Criterion |
| --- | --- |
| AC-01 | The release number is 0.2.0 in `engine\Cargo.toml`, `src-tauri\Cargo.toml` and `src-tauri\tauri.conf.json`. A test of the engine fails when the three differ. |
| AC-02 | `GET /api/health` has `app`: `version`, `build`, `built`, and `shell` (the release number of the window that started the engine, or null). What the answer had before stays. A window number that is not a plain number is dropped. |
| AC-03 | `distill-engine --version` prints `<release> <build> <build day>` on one line and ends, before a folder or a database is touched. |
| AC-04 | Settings → Library and tools → "This copy of Distill" shows `Distill <release> · build <build> · <day>`; a build that `package.ps1` did not make shows `development build`. |
| AC-05 | When the window and the engine are different releases, Settings says so and tells the person to install again. When the engine gives no facts, Settings says that the version could not be read. |
| AC-06 | `package.ps1` stops when the three files differ, or when a staged program is another release (possible with `-SkipBuild`). It gives the build mark to the build: the commit, with `-changed` when a tracked file differs from it. |
| AC-07 | The installer is named `Distill-Setup-<release>-<build>.exe`, with the build mark that the staged engine reports. |

## Decisions
- The number rule (owner, 2026-12-24): a new feature raises the middle number, fixes only raise the last number.
- The window title stays "Distill": the process checks in `tests_app\verify` find the window by that exact title.
- `distill-engine.exe` gets no Windows version resource: that needs a new build dependency, which this change does not have permission for. The engine says its number with `--version` and in the health answer.
- Who raises the number, and when, in a release is a step of the release workflow (Dev System). This change does not add that step; it is reported to the owner.

## Evidence
Folder: `D:\Working\distill\.git\agent-workflow-state\app-version\`.

| Check | Result | File |
| --- | --- | --- |
| Tests first, engine | 2 failed as expected (files differed; no `app` in the answer); the 4 tests of the small helpers passed at their first run | `red-engine.txt` |
| Tests first, window | 1 failed as expected (no variable) | `red-shell.txt` |
| Tests first, browser | 5 failed as expected (no `app`; no line in Settings) | `red-ui.txt` |
| Engine, version tests | 23 passed, 0 failed | `green-engine-focused.txt` |
| Window (`cargo test` in `src-tauri`) | 10 passed, 0 failed | `green-shell.txt` |
| Engine, all (`cargo test`) | 1113 + 7 + 6 passed, 0 failed, 49 ignored | `engine-all.txt` |
| Engine, all (`--features test-fixtures`) | 1145 + 1 + 7 + 1 + 6 + 5 + 6 passed, 0 failed, 53 ignored | `engine-all-fixtures.txt` |
| Browser, the new file and three Settings files | 18 passed | `green-ui-focused.txt` |
| Browser, all | 578 passed, 1 skipped, 0 failed (33.1 min) | `ui-all.txt` |
| `package.ps1` at 09e2834, to a temporary folder | `Distill-Setup-0.2.0-09e2834.exe` (36.1 MB); the staged engine answers `0.2.0 09e2834 2026-12-24`; `Distill.exe` and the installer carry 0.2.0 | `package.txt` |
| `package.ps1` refuses | exit 1 when `engine\Cargo.toml` has 0.2.1; exit 1 with `-SkipBuild` and the programs of 23 December | `package-refusals.txt` |
| `installer\smoke.ps1` on that installer | 46 passed, 0 failed; the health answer of the installed engine has `app` with 0.2.0 | `installer-smoke.txt` |
| The packaged window on a temporary library | Settings shows `Distill 0.2.0 · build 09e2834 · 2026-12-24`; the engine got `shell` 0.2.0 from the window; no warning | `window-0.2.0.json`, `window-0.2.0.png` |
| Process checks (`tests_app\verify`) | lifecycle OVERALL PASS (close, kill, alone); child-stdin PASS | `verify-lifecycle.txt`, `verify-child-stdin.txt` |

The engine tests of PDF files need `DISTILL_PDFIUM`; the first full run had it unset and those 7 tests stopped there. The run in the table has it set.

The full engine and browser runs were made on the program code of bd0e269. The commit after it adds this record only.

## Limits
- A window from before 0.2.0 gives no number, so that window with a newer engine shows no warning.
- A 0.2.0 window with an engine from before 0.2.0 shows "The version of this copy could not be read." and not the warning (seen with the engine of 23 December, `window-old-engine.json`).
- The owner's copy in `dist\Distill` and the installers in `dist` are not changed by this change; they still say 0.1.0 until the owner asks for a new package.
- Not checked: an installer run over an installed older copy (this computer has no installed copy).

## Resources to remove at release housekeeping
Build folders on drive C, made by this change: `C:\ct\app-version`, `C:\ct\app-version-shell`, `C:\ct\app-version-rel`, `C:\ct\app-version-verify`, `C:\ct\app-version-pkg` (the packaged copy for the owner's check), `C:\ct\app-version-neg`, `C:\ct\app-version-old`.

## Merge and release, 2026-12-24

Authority: the owner's words in chat "hãy duyệt pr and merge". Merged with master `8e5ad88` on `claude/app-version-release` (`b690f36`, no conflicts). Checks on `b690f36`: four builds; engine 1132 and 1177 (test-fixtures) passed, window 10 passed, 0 failed; both process checks exit 0; Playwright 578 passed, 1 skipped, 0 failed. The packaging and installer test were not run again on the merged tree.
