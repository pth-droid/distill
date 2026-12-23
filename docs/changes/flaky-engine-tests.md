# flaky-engine-tests

Four engine tests failed at random in full runs (found on 2026-12-23 during `timing-faults`). Ten full runs of both test sets at once showed more. Every cause that was found is repaired; one of them was a small fault of the product. Lane: small behavior fix after an investigation, risk low. Branch `claude/flaky-engine-tests` (worktree `D:\Working\distill-worktrees\flaky-engine-tests`), base master `2c359b9`. Nothing is pushed, no PR.

## Expected behavior

- AC-1. `cargo test` and `cargo test --features test-fixtures` pass each time, also when both run at the same time on one computer.
- AC-2. No repaired test checks less than before.
- AC-3. A new speech engine folder is kept also when another program has a file in it open for a moment. When that lasts longer than 5 s, the change ends with the same message as before.

## The four tests

| Test | Cause | Repair |
|---|---|---|
| `a_file_over_six_hours_is_refused_at_import` | It counted upload copies in the shared temporary folder by size, so it also counted the copy of a second test program. | Each made file holds a random comment, and the bytes are compared. |
| `the_chosen_audio_track_is_the_one_every_conversion_uses` | It compared two paths as text. In a temporary folder that Windows redirects, one file has two paths. This is not random: it fails each time in such a folder. | The places that the paths lead to are compared. |
| `a_codex_event_of_a_type_the_app_does_not_know_is_refused_and_the_known_ones_are_allowed` | "The tool was stopped at once" was a limit of 5 s for the whole call. On a busy computer the start of the tool and of `taskkill` use that time. | The proof is now that the tool came to work, does not run, and never reached the end of its work (`assert_stopped_at_work`). |
| `what_a_tool_started_is_stopped_with_it_at_the_time_limit_and_at_a_cancel` | The limit of 2.5 s of the time-limit case was also used for the cancel and the breach. A slow start met the limit first. | Only the time-limit case has a short limit. It is made again with a longer limit when the tool was not at work yet. |

Eight other tests in `cli_picture/tests.rs` and `cli_picture/tests/illustration_calls.rs` had the same clock and use the same proof.

## Found in the full runs

| What failed | Cause | Repair |
|---|---|---|
| `a_job_in_a_language_the_speech_model_does_not_know_stops_and_says_so` ("FFmpeg is needed") | Three tests emptied PATH for the whole process. A lock protected only the tests that take it; the tests that need FFmpeg do not. | These three tests run in a process of their own (`alone` in `api_tests.rs`). `EnvChange` refuses PATH in the shared process. The lock stays for other variables. |
| `after_a_go_back_the_card_is_checked_for_that_version_and_nothing_is_downloaded`, `an_update_with_the_option_on_checks_the_card_from_one_download` | **Product.** Windows refuses to rename a folder while a program has a file in it open. The engine gave up at the first refusal and threw the checked package away. | `move_folder` in `speech/install.rs` tries again for up to 5 s. |
| `settings_reads_the_speech_engine_without_asking_github` | Four tests share the one speech state of the process and ran at the same time. | They take turns. |
| `slow_oversized_and_malformed_answers_are_typed_errors` | The limit of 150 ms was used for every answer, not only for the slow one. | Only the slow answer has it. |

Which program had the folder open is not known (a virus scanner is likely). Measured once without a stand-in: Windows error 5, over after 2 ms.

## Evidence (2026-12-23)

| Check | Before | After |
|---|---|---|
| Six-hour test in two programs at the same moment | 5 of 16 failed | 0 of 16 failed |
| Audio-track test in a redirected temporary folder | 3 of 3 failed | passed, with the 12 other tests of its file |
| Codex-event test with a tool that starts 5.2 s late | failed | passed |
| Test of what a tool started, with a tool that starts late (2.4 s before, 5.2 s after) | failed ("timeout" for a cancel) | passed |
| The 10 tests with the new proof, when the call stops the tool 9 s too late (a fault put in for this check) | not run | 10 of 10 failed, as they must |
| FFmpeg tests beside a test that empties PATH for 1 s | 12 of 15 failed | 17 of 17 passed |
| New test: a file of the new engine folder is open for 1.5 s after the check | failed | passed |
| The four Settings tests, repeated | 18 of 424 runs failed | 0 of 200 runs failed |
| Both sets at the same time, 10 rounds, after the repair of the four tests only | - | 19 of 20 runs passed (one run of the second set failed: the first two rows of the second table) |
| Both sets at the same time, 10 rounds, final code | 1 of 2 rounds had failures | 20 of 20 runs passed (892 and 930 tests a run) |
| Each set by itself, 10 times, final code | not run | 20 of 20 runs passed (892 and 930 tests a run) |

Raw output and scripts: `D:\Working\distill\.git\agent-workflow-state\flaky-engine-tests\` (`final.ps1` makes the last rows).

## Not explained, not changed

- `a_stream_that_shows_a_command_or_more_than_the_image_tool_is_refused_and_no_picture_is_taken` failed once, only under a much heavier load (two whole sets and two loops of the speech tests at once): the stand-in ended with an error before it said anything. It did not come back in a second run of the same load. Its failure text now names the error.
- `Reaper` in `cli_picture/tests.rs` ends a process by its number after that process is gone. Windows can give the number to another program. In 50 measured cases it never ended a wrong one.
- After a tool was ended through its job, the product also starts `taskkill`. It does no harm and its time is limited; it only makes the end slower on a busy computer.
