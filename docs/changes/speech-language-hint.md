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
