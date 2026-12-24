# processing-focus

On the Processing page a control with the keyboard focus lost it. Suspected while `early-create-choice` was released, confirmed on 2026-12-24. Lane: small behavior fix, risk low. Branch `claude/processing-focus`, base master `ad7dec7`. The owner approved the check and the repair on 2026-12-24. Push, PR and merge are not approved.

## Expected behavior

- AC-1. A focused job in the list keeps the focus while the jobs are read again (every 2.5 s), also when that job changes or moves. A job that did not change stays the same element.
- AC-2. A focused button, link or fold in the details of the chosen job keeps the focus when the progress changes, as long as that control is still there. An open fold stays open.

## Cause and repair

`refreshJobs` drew the whole list again at each reading, and `renderJob` draws the details again at each change of the job. Both replaced the focused element.

In `ui/app.js`, `drawCards` of the Library became `drawList`, and the list of jobs uses it too: only changed items are replaced, and the focus is given back. `renderJob` finds the focused control again by its kind, id and words.

## Evidence (2026-12-24)

Code commit `bbd5e6d`.

| Check | Result |
|---|---|
| Three new tests (`jobs-focus.spec.js`) | 3 of 3 failed before the repair, passed after |
| Whole browser suite, six parts, all builds done first | 475 passed, 0 failed, 1 skipped |
| `jobs-focus.spec.js` and `library-focus.spec.js`, 24 times each on six fresh servers | 144 of 144 passed |
| `release-copy.spec.js:207` | failed once in a run before the commit (see below), passed in the whole suite |

`cargo test` was not run: no Rust file is changed.

## Found, not changed

When Cancel is pressed before the edit page of a deck has loaded, the frame shows the edit page although the app has left edit mode. Shown with a delayed edit page on master `ad7dec7` and on this branch, after one normal visit to edit mode. Probable cause: the frame still shows the address that Cancel asks for, so the browser only moves within the page and lets the edit page finish loading. A change made there cannot be saved, because the save bar is gone. It made `release-copy.spec.js:207` fail once.

Not verified: the installed desktop app (WebView2) by hand, and a screen reader.
