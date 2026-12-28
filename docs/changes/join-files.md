# Change: join-files (first version)

Status: built on PR 47 (several files at once); not released. Written 2026-12-27.
Owner decisions (project thread, 2026-12-27): one long source with one chapter per file, order set in the list before Start, no separate pages beside it in this version.

## What the person sees
- Two to twelve recordings, videos or transcripts with times are chosen: a box "Join into one page (one chapter for each file)" appears, off by default. Off, nothing changes: one page for each file.
- On: the list is sorted by name (numbers in names count as numbers, "Buoi 2" before "Buoi 10"), with ↑ ↓ to move a file. The text says whether the order comes from numbers in every name, or that the names do not say it and the list is only sorted by name; in both cases the person is asked to check it.
- Start is the only approval. No step after the files are read.
- The Jobs list shows one file as the page and the others as "Joined into one page"; a file whose text is ready before the others shows "Waiting for the other files".

## How it works
- Each file is a normal job with `input.join = {group, index, total, part, title}`, written by `create_job_row` from the header `x-distill-join` of the import request.
- When a file's text is ready (`worker/join_step.rs`): if every file of the group has its text, this job joins them (`join::combine`), keeps the joined source as its own, marks the others `joined`, and goes on with the analysis as the job of the page. Otherwise it waits (`joined_wait`); the file that is ready last does the joining.
- `join::combine`: the passages are named `f1_…`, `f2_…`; times of file n move after the end of file n−1; metadata lists the files. `join::stops` gives one stop per file to the pipeline, which already cuts the AI's sections at stops (`cut_at_stops`), so no section runs over two files.
- A stopped or cancelled file stops the page with a plain message. A retry of the joined job does not join twice (`join::is_joined`).

## Limits of this version
- No separate page for each file beside the joined one. To add: keep each member's own analysis (run it as today), then a second stage that reads the checked results of all members. It is a new stage with its own checks and about N+1 runs of the AI.
- No PDF, Word, web page, Markdown or plain text: they have no times, and the page of a document is built from the document's own sections and pages. To add: a second kind of join that joins the records of sections, pages and stops of each document.
- Times on the page run along one line (the second file starts where the first ends), so a passage shows 1:14:35, not "Session 2, 14:35"; the chapter names the file.
- At most 12 files (the most chapters a page shows) and 6 hours in all (the limit of one recording).
- A file already in the library as a page of its own is not joined; the person is told to remove it from the list.
- Cost: the AI reads the joined text in windows, so the work grows in step with the length; three one-hour sessions need about the same windows as one three-hour recording (measured with a model of 30,000 / 60,000 / 120,000 characters: 10 / 5 / 3 windows, against 4 / 2 / 1 for one hour).

## Checks
`cargo test --bin distill-engine join` (unit tests of `join` and 3 tests with the worker: three files one page, waiting for the last file, a stopped file) and the Playwright tests "join (…)" in `tests_app/browser/local-sources.spec.js` (the second one runs the real engine to the end).

## Fix, 2026-12-28: recordings were not joined
- Fault: with the box ticked, recordings and videos each became a page of their own. An audio import writes the job's input a second time when the audio is known (`finish_audio_job`), and that second input did not carry `join`. Transcripts were joined, because their import writes the input once.
- Found by a run in the test app with three recordings (fixture speech recognition): three jobs, none with a group.
- Fix: `finish_audio_job` writes the group of the request again. It covers both ways in, the upload (`/api/audio-import`) and the file read in place in the window (`/api/local-import`).
- Test: `api_tests::join_files::two_recordings_sent_as_one_group_make_one_page` sends two recordings through the real router by each way, approves them and runs the worker: one page with a chapter for each file, the other file "joined". It fails without the fix.
- Run on Linux, on a throwaway copy with the Windows-only calls stubbed out: `cargo test --bin distill-engine join` 15 passed; Playwright `local-sources` batch and join tests 8 passed (before the fix, which does not change the page); in the test app three recordings ended as one page "Buoi 1 – Buoi 3". `api_tests::local_sources`: 11 passed, 2 failed with and without the fix (the tone read from a made file is 680 or 690 hertz here, not 660).
- Not run: Windows, a real speech service, a real AI provider.
