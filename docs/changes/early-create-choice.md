# early-create-choice

A choice made on Create before the saved settings arrived was replaced by the saved default, without a message. Found on 2026-12-24 during the release of `editor-finishing` (`chart-review.spec.js:121` failed now and then because of it); older than that change. Lane: small behavior fix after an investigation, risk low. Branch `claude/early-create-choice`, base master `aaf936a`. The owner approved the repair on 2026-12-24. Push, PR and merge are not approved.

## Expected behavior

- AC-1. The format, language, level, learning goal and caption language chosen on Create before the first answer of `GET /api/settings` stay on the screen and are the ones sent. A control that was not touched takes its saved value.
- AC-2. "Use saved defaults" pressed before that answer drops the early choices. Pressed later, it works as before.

The look and the AI provider are not covered: their choices arrive with the settings answer, so they cannot be changed before it.

## Cause

`loadSettings` calls `applyDefaults`, which fills every control of Create. The repair of `timing-faults` (fault 2) covered only the two forms of Settings. The Create button is disabled until the answer arrives, so a wrong page was never sent before the screen showed the replaced choice.

The time in which a choice can be lost grows with the library, because the settings answer includes the size of the whole library folder. Measured on temporary libraries with an older debug engine and the UI of `aaf936a`, median from first paint to the settings applied:

| Files in the library | Time |
|---|---|
| nearly empty | 139 ms |
| 2,000 | 260 ms |
| 20,000 | 838 ms |

The size walk itself is not changed here.

## Repair

In `ui/app.js`, the early choices are noted (`earlyPage`) and `applyDefaults` puts them over the first answer once. The line of `loadSettings` is not changed.

## Evidence (2026-12-24, commit `5ace926`)

| Check | Before | After |
|---|---|---|
| New test for AC-1 (`start.spec.js`) | failed: the format went back to the default | passed |
| New test for AC-2 (`start.spec.js`) | passed (it guards the reset) | passed |
| "Lecture slides" clicked 0, 200, 500 and 1000 ms after first paint, 10 times each, library of 20,000 files | lost 10, 10, 10 and 6 of 10 | lost 0 of 10 each time |
| The same click, nearly empty library and 2,000 files | lost 10, 0, 0, 0 and 10, 8, 0, 0 of 10 | lost 0 of 10 each time |
| Whole browser suite, four parts in separate copies | not run here | 467 passed, 0 failed, 1 skipped |
| `chart-review.spec.js:121`, 15 times | not run here | 14 passed, 1 failed (next section) |

`cargo test` was not run: no Rust file is changed.

## Found, not changed

A file chosen in an ordinary browser before the answer of `GET /api/formats` is refused with "This kind of file is not supported. Choose one of these: ." (an empty list). In the one failed run above the format stayed "Lecture slides", but the file was gone ("Choose a source file."). The page does the same with a held answer on `aaf936a` and on this branch, so it is older than this repair; that this is what happened in the failed run is inferred, not traced. The Distill window does not use this path: there the engine names the kind of the file. `chart-review.spec.js:121` can still fail now and then because of it.

Not verified: the installed desktop app (WebView2) and the owner's library.
