# Change: Cohere Transcribe 2.0 as a second local speech model (cohere-speech)

- Asked by the owner on 2026-12-31, after a speed and accuracy comparison: download only when needed, and keep a way to delete after download.

## Behaviour
- Two local models: Cohere Transcribe 2.0 Q8_0 and Qwen3-ASR 1.7B Q8_0.
- **Settings → Transcription → Model on this computer** picks one. Cohere is the default, also for people who already used Qwen3-ASR (can be changed there).
- A model downloads only when a transcription needs it, or on request under **Library and tools**. Each has its own Remove button.
- An approval or saved work made with Qwen3-ASR keeps using Qwen3-ASR. Saved work of one model is never reused for the other.

## Acceptance criteria
- AC-1 Cohere is named with its upstream size and SHA-256.
- AC-2 An approval may name either local model; another name is refused.
- AC-3 Having one model on disk does not make the other ready.
- AC-4 Settings lists both, and downloads and removes each separately.
- AC-5 The chosen model is saved and is the one in the approval of a new job.

## Evidence on the owner's computer (Ryzen 9 7950X, processor only, transcribe.cpp 0.6.0)
30 FLEURS clips per language, one run each.

| Model | Wrong words, English / Vietnamese | Speed, times real time, English / Vietnamese |
|---|---|---|
| Qwen3-ASR | 4.14% / 5.45% | 3.85 / 3.25 |
| Cohere | 3.86% / 3.77% | 9.88 / 8.96 |

The benchmark is `tools/asr-bench` on the branch `claude/project-thread-3sxhui`.

## Not checked
- The other 12 languages of Cohere, and mixed Vietnamese speech with English terms (the earlier Qwen3-ASR choice was made on such lectures).
- A slower computer, and the graphics card.
