# timing-faults

Two old timing faults that reach the user and made browser tests fail at random. Found on 2026-12-23 while `summary-video` was tested; both are older than that change. Lane: small behavior fix after an investigation, risk low. Branch `claude/loving-lumiere-f61eec` (worktree `.claude/worktrees/loving-lumiere-f61eec`), base master `2c359b9`. Nothing is pushed, no PR.

## Expected behavior

- AC-1. After a structure edit of a deck, the new edit page opens at the slide of the edit. After undo and redo it opens at the slide that was in view. This holds each time.
- AC-2. A change in Settings that is made before the first answer of `GET /api/settings` stays on the screen, and the save bar shows it.

Non-goal: a change made while Settings loads again later (after a save, for example) is not covered.

## Fault 1: the page opened at slide 1

Cause, measured in the page (order of events in a wrong case):

1. The new frame starts. Its width is already 1316 px, but the media query `min-width: 761px` still answers "no".
2. `lecture.js` shows slide 1. The narrow reading does not change the address, so it stays `#at-0.3`.
3. `lecture-edit.js` finds the slide and sets the address to `#slide-7`. The browser reports a new address later, as an event of its own.
4. The media query changes to "yes" first. Its listener in `lecture.js` runs `show(current)`. The current slide is still 1, so the address goes back to `#slide-1`. The recorded caller is `show` from `MediaQueryList.<anonymous>`, the line `wide.addEventListener('change', ...)`.
5. The report of the new address arrives. The address now says slide 1, so nothing happens. The jump is lost.

Why the media query answers late in a new frame was not studied: the page must be right in both orders.

Repair: `jump` in `lecture-edit.js` still sets the address, and then tells the deck at once (`dispatchEvent(new Event('hashchange'))`). The slide is current before any other event can run. `lecture.js` is not changed, so presented, exported and phone decks keep their bytes. Three golden groups that hold edit pages are re-pinned; `overflow`, which holds none, kept its hash.

## Fault 2: an early change in Settings was replaced

Cause: `loadSettings` fills every control from the first answer, also a control that was changed before it.

Repair in `ui/app.js`: such a change is noted (`noteEarlyChange`) and put back over the first answer (`keepEarlyChanges`, called from `settingsChanged`). Only controls that wait for a button are covered (the preferences and the library folder); the others act at once. The line of `loadSettings` is not changed, so `claude/summary-video-d1ca85` merges without a conflict (checked with `git merge-tree`).

## Evidence (2026-12-23, commits `6ad2107` and `ec8e44a`)

| Check | Before | After |
|---|---|---|
| Reproduction with tracing on: opened at slide 1 | 21 of 120 | 0 of 192 |
| New test for fault 1 (`slide-rail-move.spec.js`) | 3 of 3 failed | 3 of 3 passed |
| New test for fault 2 (`model-badge.spec.js`) | 3 of 3 failed | 3 of 3 passed |
| `slide-rail-move.spec.js:424`, `:492`, `model-badge.spec.js:45`, 20 times each | not run here | 60 of 60 passed |
| Whole browser suite | not run here | 437 passed, 1 skipped (it only takes screenshots on request) |
| `cargo test` / `cargo test --features test-fixtures` | not run here | all passed (877 and 908 unit tests, and the tests in `engine/tests`) |

Raw output, the recorder and the scripts: `D:\Working\distill\.git\agent-workflow-state\timing-faults\`.

## Found, not changed

- Four engine tests failed in some earlier full runs (the first three while two test sets ran at the same time, the last one while its set ran alone). They passed 5 of 5 by themselves and in the last full run: `a_file_over_six_hours_is_refused_at_import`, `the_chosen_audio_track_is_the_one_every_conversion_uses`, `a_codex_event_of_a_type_the_app_does_not_know_is_refused_and_the_known_ones_are_allowed`, `what_a_tool_started_is_stopped_with_it_at_the_time_limit_and_at_a_cancel`. This change touches no Rust code but the golden hashes.
- Two browser test servers that start at the same moment in one worktree can fail, because both write `.feasibility/`. Start them one after the other.

Not verified: the installed desktop app (WebView2); the checks ran in headless Chromium.
