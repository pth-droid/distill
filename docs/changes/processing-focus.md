# processing-focus

On the Processing page a control with the keyboard focus lost it. Suspected while `early-create-choice` was released, confirmed on 2026-12-24. Lane: small behavior fix, risk low. Branch `claude/processing-focus`, base master `ad7dec7`. The owner approved the check and the repair on 2026-12-24, and then the whole release.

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

## Second repair: a fast Cancel or Edit slides (commit `c15901b`, approved by the owner on 2026-12-24)

When Cancel was pressed before the edit page of a deck had loaded, the frame showed the edit page although the app had left edit mode. A change made there could not be saved, because the save bar was gone. Older than this branch: shown with a delayed edit page on master `ad7dec7`. It made `release-copy.spec.js:207` fail once.

- AC-3. After Cancel or Edit slides, the frame shows the mode of the app, also when the button is pressed before the other page has loaded.

Probable cause: the frame still showed the address that was asked for, so the browser only moved within the page and let the earlier page finish loading. Repair: `setEditing` in `ui/app.js` gives each change of mode its own address (`?r=`), as the page editor does already.

## Evidence for the release candidate (2026-12-24, commit `c15901b`)

| Check | Result |
|---|---|
| New test for AC-3 (`edit.spec.js`) | failed before the repair, passed after |
| Whole browser suite, eight parts | 474 passed, 2 failed, 1 skipped |
| `edit.spec.js:91`, `release-copy.spec.js:207`, `jobs-focus.spec.js`, `library-focus.spec.js`, 24 times each on eight fresh servers | 192 of 192 passed |
| The two failed tests, 10 times each on a quiet computer | 30 of 30 passed (one of them has two forms) |
| Installer: install, run, uninstall | 46 of 46 passed |

The two failures:

- `illustration-services.spec.js:181`: the process that runs the tests ended by itself (code 3221226505) before the test began (0 ms). Why is not known.
- `screen-job.spec.js:131`: the test changes the question behind the card and expects a refusal. Probable cause: the regular refresh of the page came in between, so the card already showed the new question and the answer was right. This order gives the same result on master and on this branch: the answer names the 3 pictures that the card shows. The failed run itself was not traced. The test can fail again in this way.

`cargo test` was not run: no Rust file is changed.

Not verified: the installed desktop app (WebView2) by hand, and a screen reader.
