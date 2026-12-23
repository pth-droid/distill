# library-move-lost-client

A library move (and a backup) that lost its page in the middle left the library locked until the app was started again, and what was saved in between was lost. Found on 2026-12-23 while two unstable tests were examined (kept open in `editor-finishing`). The owner approved the repair in chat on 2026-12-23 ("Sửa lỗi thư viện"). Branch `claude/strange-lamarr-4fb95e`, base master `2c359b9`. Not pushed, no PR.

## The fault (proven by a run on the base)

- `PUT /api/library/location` and `POST /api/backup` hold the only pooled SQLite connection inside `BEGIN IMMEDIATE`. When the page is reloaded or closed, the server drops the request's future at its next wait: no `ROLLBACK` runs and the connection goes back to the pool with the transaction open.
- Run on a temporary library (raw HTTP `PUT`, connection closed after 5 ms): backup 503, a second move 503, a new import accepted (201) but queued for ever. After a restart the app works, but the import accepted while it was stuck is gone (it was written inside the transaction that never committed). A `.distill-copy-…` folder stays next to the target.
- An engine killed in the middle of the copy (the app was closed) starts clean; only the `.distill-copy-…` folder stays.
- `workspace.spec.js:12` met this in a full run: the library had grown to 25 MB, the move took more than the test's 5 seconds, Playwright closed the page, and the next tests of the file found the queue stopped.

## The repair

| Item | Result |
|---|---|
| Move and backup end without their page | `local_guard` (`engine/src/main.rs`) runs the two requests that run alone in a task of their own. The task holds the library gate until the work has ended, so nothing writes to the old library meanwhile. A lost page no longer cuts the work. |
| Copy folder left by an app closed in a move | The next move removes real folders named `.distill-copy-` + 16 lower-case hex digits in the parent of the chosen folder (`remove_left_copies`). Nothing else is removed. Default of the builder, can be changed. |
| `workspace.spec.js:20` | Waits 30 seconds for the move (was the default 5). |
| `cli_picture` tests | Not changed by this branch in the end. Master got its own repair of these tests while this change was built (`docs/changes/flaky-engine-tests.md`, PR 33); at the merge of master into this branch, master's version of `cli_picture/tests.rs` and `tests/illustration_calls.rs` was taken whole. The finding stays: `run_tool` checks a cancel before the time limit on every pass, so the product cannot miss a cancel; the recorded failures meant the Node stand-in needed more than 2.5 s to start on a busy machine. |

## Tests

- New, `engine/src/security_tests.rs`: `a_library_move_whose_page_goes_away_still_ends_and_leaves_the_library_usable` (RED on the base: "the move did not end after its page went away"), `a_copy_folder_left_by_a_move_that_was_cut_is_removed_by_the_next_move` (RED on the base: "the copy folder that was left is still there"). Both GREEN after the repair.
- `cargo test --features test-fixtures --bin distill-engine`: 910 passed; 0 failed; 23 ignored.
- The run on a temporary library, repeated on the repaired engine: the page left after 5 ms, the move ended, storage is the new folder, backup 200.
- Playwright `workspace.spec.js` (PowerShell, headless, port 8792): 6 passed.
- `cli_picture` tests under 96 CPU-bound processes: on the base 8 and 9 of 55 failed in two runs; after the change 55 passed in two runs.

- Full Playwright suite on the candidate `f012b51` (PowerShell, headless, port 8792): 431 passed, 4 failed, 1 skipped; all six tests of `workspace.spec.js` passed. The four: `chart-review.spec.js:121`, `slide-rail-move.spec.js:373` and `:424`, `model-badge.spec.js:45`. None uses the library move or a backup. A run of these three files alone: 42 passed, 1 failed (`model-badge.spec.js:45`). `model-badge.spec.js` alone: passed on the base engine code (1 run) and on the candidate (2 runs), so that test depends on what ran before it; it also failed in four recorded runs of `editor-finishing`. Not examined further.

## Not verified, and found on the way

- Whether F5, Ctrl+R or the menu's Reload act in the packaged WebView2 window (no code turns them off). The repair does not depend on it.
- A page lost in the middle of a backup was read in the code only; it goes through the same repaired path.
- `screen_fetch::tests` (`a_tool_that_runs_too_long…`, `a_cancelled_job…`) keep their 8 s bounds: with a longer sleep of the fake tool these tests waited for the sleep to end, so the PowerShell process behind the `.cmd` stand-in outlives the stop. Whether a real tool's child can outlive a stop there was not examined.
- With `DISTILL_DATA_DIR` set (tests, `--data-dir`), a restart after a move reports the old folder as storage while the database is the moved one (`main.rs`, start-up: the pointer row is read from the moved database, which has none). The packaged app reads `library-location.json` and is not affected. Not examined further.
- After a move that was cut by closing the app, the old folder can hold `LIBRARY_MOVED.txt` and a `library-before-move-….sqlite3` although the move did not end. Not changed.

## Merge of master before the release (2026-12-24)

Master had moved by nine commits (PR 32 and PR 33). Two files conflicted, both tests of `cli_picture`; master's version was taken for both, so this branch now differs from master only in `engine/src/main.rs`, `engine/src/security_tests.rs`, `tests_app/browser/workspace.spec.js` and this record. The checks run on the merged candidate are in the pull request.
