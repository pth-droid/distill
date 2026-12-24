# early-create-choice

A choice made on Create before the saved settings arrived was replaced by the saved default, without a message. Found on 2026-12-24 during the release of `editor-finishing` (`chart-review.spec.js:121` failed now and then because of it); older than that change. Lane: small behavior fix after an investigation, risk low. Branch `claude/early-create-choice`, base master `aaf936a`. The owner approved the repair on 2026-12-24, and then the whole release.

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

## Second repair: a file chosen too early (commit `c7e5fac`, approved by the owner on 2026-12-24)

A file chosen in an ordinary browser before the answer of `GET /api/formats` was refused with "This kind of file is not supported. Choose one of these: ." (an empty list). Older than this branch: the page of `aaf936a` does the same with a held answer. The Distill window does not use this path: there the engine names the kind of the file.

- AC-3. Such a file is judged when the list arrives: a supported kind is chosen, another kind is refused with the full list.

Repair: `chooseUpload` in `ui/app.js` waits for the list when it is not there yet.

| Check | Before | After |
|---|---|---|
| Two new tests for AC-3 (`local-sources.spec.js`) | 2 of 2 failed | passed |
| `chart-review.spec.js:121` | 14 of 15 passed | 60 of 60 passed, on six fresh servers |
| Whole browser suite, six parts at the same time | 467 passed, 1 skipped (`5ace926`) | 467 passed, 2 failed, 1 skipped |

The two failures, each 8 of 8 passed when repeated on a quiet computer:

- `ask-ai-deck.spec.js:44`: the deck was not made within the 20 s of the test. The page showed the job moving through its stages; six builds and servers ran at that moment.
- `release-copy.spec.js:207`: the Reviewed button lost the keyboard focus. Probable cause: the fault in the next section. The failed run itself was not traced.

`cargo test` was not run: no Rust file is changed.

## Third repair: the Library page keeps the keyboard focus (commit `d342001`, asked for by the owner on 2026-12-24)

`poll` in `ui/app.js` calls `loadLibrary` every 2.5 s when a finished job exists, and `loadLibrary` drew all cards again, also when nothing changed. A focused control on a card lost the keyboard focus each time.

- AC-4. A card that did not change stays the same element. When cards change, are added, removed or sorted, the page shows it at once and the control that had the focus keeps it.

Repair: `drawCards` in `ui/app.js` compares each card with what was drawn, replaces only the changed ones, and gives the focus back.

## Evidence for the release candidate (2026-12-24, commit `d342001`)

| Check | Result |
|---|---|
| Three new tests for AC-4 (`library-focus.spec.js`) | 3 of 3 failed before the repair, passed after |
| Whole browser suite, six parts, all builds done first | 472 passed, 0 failed, 1 skipped |
| `chart-review.spec.js:121`, `release-copy.spec.js:207` and `library-focus.spec.js`, 24 times each on six fresh servers | 120 of 120 passed |

`cargo test` was not run: no Rust file is changed.

## Found, not changed

The list on the Processing page (`refreshJobs`, `#jobs-list`) is also drawn again every 2.5 s with `innerHTML`. It probably loses the keyboard focus in the same way; this was read in the code and not tested.

Not verified: the installed desktop app (WebView2) by hand, a screen reader, and the owner's library.
