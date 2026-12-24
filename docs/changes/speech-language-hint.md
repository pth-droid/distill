# Change: a language that the local speech model does not support (speech-language-hint)

- Opened: 2026-12-23. Lane: SMALL. Risk: low.
- Worktree: `D:\Working\distill\.claude\worktrees\laughing-feynman-c6a202`, branch `claude/laughing-feynman-c6a202`, base 1a5c8e1.
- Approval: the owner chose "Dừng và báo rõ" (stop with a clear error) on 2026-12-23, not a second run without the language. Not approved: push, PR, merge.

## Problem
"Source caption language" is also given to the local speech engine (`-l <code>`). With a code that the model does not support (`uk`, `no`, `la`) the engine exits with "unsupported language", and the job failed with only "Local transcription stopped before finishing". A retry keeps the language, and the language of an audio import cannot be changed, so the same job can never succeed.

## Behaviour
| ID | Criterion |
| --- | --- |
| AC-01 | The job stops after one run. Its error names the language as typed and says what to do: add the source again with another language or with the field empty, or choose a cloud service in Settings first. |
| AC-02 | No second run without the language, and no switch of the engine version (AC-05 of `speech-engine-updates.md` does not change). |

## Evidence
- `engine/src/api_tests/speech_language.rs`: a whole job (import, approval, worker) with the stub engine, in a process of its own.
- Not checked: the message in the app window with the real engine.
- `cargo test`: all pass. `cargo test --features test-fixtures`: every integration test passes; the main test program passed completely in 4 of 7 repeated runs, and the failures are the unstable tests below. `DISTILL_PDFIUM` must name the pinned `pdfium.dll`.

## Found, not in this change
- Under load, tests in `engine/src/providers/cli_picture/tests.rs` that measure time ("stopped within 5 seconds") fail now and then. They also fail without the test of this change (2 of 12 runs).
- `settings_reads_the_speech_engine_without_asking_github` failed once: `changing` was true. Probable cause, not proven: another test of the same file changed the engine choice at that moment.

## Replaced, 2026-12-24

The merge of change `qwen-q8-model` gives the local speech engine no language (its decision D3), so this error cannot happen any more. The owner was asked on 2026-12-24 and chose "Không gửi". The error message of AC-01 and its test `speech_language.rs` were removed. The engine still tells an unsupported language apart and does not fall back to another version.
