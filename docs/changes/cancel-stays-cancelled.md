# cancel-stays-cancelled

A job that a person cancels stays cancelled, whatever the worker writes afterwards. Branch `claude/cancel-stays-cancelled`, base master `853ef98`, repair `5606fa2`. Merged with master `5d4e530` (summary video) on `claude/cancel-stays-cancelled-release`; see the end of this record.

## Fault

Seen once under load: `tests_app/browser/start.spec.js:18` found "Needs approval" where "Cancelled" was expected. There were two gaps, and engine tests that fix the order of the two sides prove both.

1. The worker looked for a cancel and then wrote the next state, in two steps (`update_job` asked only for the lease). A cancel in between was written over.
2. The cancel route read the state and then wrote, in two steps. When the worker wrote its state in between, the route only set the flag `cancel_requested` and the job kept the state of the worker.

A third case came from gap 1: the picture card (`screen_read::hold_for_card`) did refuse to write after a cancel, but then nobody ended the job. It stayed "retrieving", and could be neither cancelled nor tried again.

## Repair

- `worker.rs` `update_job`: after a cancel only an end is written (`cancelled` or `complete`).
- `worker.rs` `run_once`: when the run ends and the job was cancelled without an end, the worker ends it on the usual cancel path (which also removes the copy of a PDF).
- `main.rs` `cancel_job`: one SQL statement looks at the state and writes.

## What is right for each state after a cancel

| The worker is about to write | Before | Now |
|---|---|---|
| `awaiting_approval` (captions, audio file, picture card) | "Needs approval", or "retrieving" for ever (card) | cancelled |
| `waiting_for_quota` (try again later) | waiting | cancelled, no new try |
| `failed` | failed | cancelled, no error shown |
| `queued` (the app closes) | queued | cancelled |
| a stage at work (`analyzing`, ...) | the stage, until the next check | not written; cancelled when the run ends |
| `complete`, a new page | the publish step refuses it in its own transaction | the same (not changed) |
| `complete`, slides added to a deck | complete | the same: the slides are in the deck already, so "cancelled" would be false |

A cancel that comes just after a piece was saved now gets the answer of a finished piece (409, "A saved page cannot be cancelled..."). Before, it got 200 and nothing happened.

## Tests

`engine/src/api_tests/job_cancel.rs` (5) and one in `api_tests/pdf_pages.rs`. They use the real cancel route and the real worker. `worker::at_moment` (unit tests only) runs the cancel at the exact moment before the write; no test waits for time.

- Before the repair 4 of the 6 fail, for the reasons above. The other two (slides already in the deck; try again after a cancel) hold behaviour that must not change.
- After the repair all 6 pass.

## Evidence

Logs: `D:\Working\distill\.git\agent-workflow-state\cancel-stays-cancelled\` (`red.log`, `green-focused.log`, and the suites). All on `5606fa2`.

- `cargo test`: 887 + 7 + 6 passed, 0 failed.
- `cargo test --features test-fixtures`: 918 passed in the engine; the integration tests 1 + 7 + 1 + 6 + 5 passed.
- The PDF tests need `pdfium.dll`, which git does not hold. The first run had no `DISTILL_PDFIUM`, so 7 of them failed at once; with the pinned file they pass.
- Playwright: the whole suite, 436 passed, 1 failed, 1 skipped. `start.spec.js:18` (the test that showed the fault) passed. The failure is `chart-review.spec.js:121`: it waited for the button "Create lecture slides" and stopped before a job existed, so no cancel is involved; it is also in the record `library-move-lost-client.md` as a test that failed in a full run and passed alone. Both files again, three times each: 126 passed, 0 failed (`playwright-rerun.log`). Why that test fails in a full run was not looked into.

## For the merge with `claude/summary-video-d1ca85`

Git reports two conflicts. In both, keep the two sides.

- `main.rs` `cancel_job`: put the block of the video job (`video::job::forget`) after the block of `pdf_pages`, before the last line `Json(job)`. Drop the old `let result = if immediate`.
- `api_tests/pdf_pages.rs`: both branches add a test at the end of the file.

## Found, not repaired

A cancel followed by the end of the app before the worker could stop: at the next start the job shows "retrieving" and can be neither cancelled nor tried again, until another job is queued. Cause: `claim_job` clears such jobs, but takes this back (`ROLLBACK`) when no job is waiting. Shown with a temporary test (`followup-claim-rollback.txt`); older than this change.

## Merge and release, 2026-12-24

Authority: the owner's words in chat "ghép lại kiểm tra, sau đó gộp".

Merge commit on the branch: `675d9fe`. The two conflicts were settled as written above, both sides kept. A cancelled video job still removes its draft files: at rest in `cancel_job`, at work in `video/job.rs` `run`.

Checks on `675d9fe`, logs in `.git\agent-workflow-state\cancel-stays-cancelled\merge\`:

- Four builds: exit 0.
- `cargo test`: 1126 passed, 0 failed, 49 ignored. With `test-fixtures`: 1171 passed, 0 failed, 53 ignored. Window (`src-tauri`): 9 passed.
- `verify-child-stdin` and `verify-lifecycle`: exit 0.
- Playwright, all four shards: 573 passed, 1 skipped, 0 failed.
- Not run: the live picture, sound and timed video tests (this change does not touch drawing or sound) and the installer test.
