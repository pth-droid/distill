# Change: local transcription uses Qwen3-ASR-1.7B Q8_0 (qwen-q8-model)

- Status: **APPROVED by the owner on 2026-12-13 ("Chot nhu de xuat": D1-D4 as recommended below). A builder may be dispatched.**
- Opened: 2026-12-13 by the lead from the owner's request "viet mo ta de giao nhiem vu update distill", after a measured comparison on the owner's own lecture audio (see Evidence).
- Lane: STANDARD, risk MEDIUM (it reverses a recorded decision, and the model download grows from 1.3 GB to 2.2 GB).
- Worktree / branch / base / evidence root: filled in by the lead at dispatch.

## Goal
When the person picks **Local (Qwen3-ASR)**, Distill transcribes with the Q8_0 build of Qwen3-ASR-1.7B instead of Q4_K_M, so lecture recordings with Vietnamese speech and English coffee terms come out readable. Everything else about local transcription stays as it is.

## Why this reverses a recorded decision
The rewrite spec (`docs/superpowers/specs/2026-11-08-distill-rust-rewrite-design.md`, sections 10 and 11) and decision D10 of the audit brief chose Q4_K_M as the only local model. They based it on one 190 s clean TEDx clip and one 11 s English clip. Line 96 of the spec says: "only look again if real accuracy errors appear". They have appeared:

## Evidence (owner's audio, 2026-12-13, Ryzen CPU, 32 threads, no speaker ground truth)
Three 90 s clips, cut from the recordings with `ffmpeg -ss <start> -t 90 -ac 1 -ar 16000`:
1. Turbo-shot Q&A, from `Vo Nguyen Giap 15`, start 60 s.
2. Blend design, from `Training course 3`, start 1500 s.
3. Fermentation talk, from `Vo Nguyen Giap 16`, start 1200 s.

Same engine (`dist\Distill\tools\transcribe-cli.exe`), same flags as `audio.rs` (`--batch --batch-jsonl -q`), no language hint:

| Words out (clip 1 / 2 / 3) | Q4_K_M | Q8_0 (Distill engine) | Q8_0 (MeVoice app) | Whisper large-v3-turbo |
|---|---|---|---|---|
| Words | 320 / 159 / 113 | 335 / 240 / 164 | 339 / 257 / 174 | 292 / 239 / 154 |
| Wall time, 3 clips (270 s audio) | 70 s | 104 s | 97 s | not re-run |

- On clips 2 and 3 Q4_K_M returns about a third fewer words, with looped phrases ("nguoi nong nguoi nong nguoi nong") and wrong words ("bao dieu dac biet"). Q8_0 writes "body nang", "body nhe", "burlap" in the same place.
- Clip 1: Q4_K_M "viec bat dau no muon van tai"; Q8_0 (MeVoice) "dang bi nut vao dau do" (channeling).
- Word counts are not accuracy. The lead read the texts. No transcript was checked by a native listener. Three clips are a trend, not proof.
- Q8_0 cost: about 50% more time on the same audio, weights about 2.1 GB resident instead of 1.25 GB.
- Q8_0 file facts (taken from the MeVoice download, `%LOCALAPPDATA%\hex\models`): 2,185,030,624 bytes, SHA-256 `9a0d81792dfea2d5f278b8a63deb3ea6e02139ce42c2301f32ea19c4f77526b7`. **Not yet checked against upstream.** MeVoice's catalog names the upstream as Hugging Face `handy-computer/Qwen3-ASR-1.7B-gguf`, file `Qwen3-ASR-1.7B-Q8_0.gguf`. Distill's current Q4 file comes from a different repository (`epapanita/Qwen3-ASR-1.7B-gguf`).

## Non-goals
- No integration with the MeVoice app. Distill keeps calling its own `transcribe-cli.exe`.
- No change to the installer (the model is not bundled), to Soniox or Groq, to the chunk planner (`plan_chunks`, `speech_spans_of`) or to the `transcribe-cli` binary.
- No quant picker in Settings. One local model stays the rule.
- The audit brief and the rewrite spec stay as history. This record states that it replaces D10.
- No deletion of anyone's existing Q4 file.

## Decisions (all four decided by the owner on 2026-12-13: each as recommended in the right-hand column)
| ID | Question | Recommendation |
| --- | --- | --- |
| D1 | Replace Q4_K_M, or offer both? | Replace. One local model keeps Settings and support simple; the evidence says Q4 is the worse one on real lectures. |
| D2 | Keep the id `qwen3-asr-1.7b` or use a new id (for example `qwen3-asr-1.7b-q8`)? | New id. The checkpoint signature and the saved chunk answers are keyed on the id; with the same id a resumed job would silently mix Q4 and Q8 text. |
| D3 | Language hint: `-l vi` when the person picks Vietnamese, or automatic detection? | Decide from AC-Q7. MeVoice documents that a forced `vi` can translate English speech into Vietnamese; Q4 showed no visible difference on the three clips, Q8 is untested. |
| D4 | What happens to a Q4 file already on disk? | Leave it, show the model as not ready until Q8 is downloaded, and say in the download message and APP_GUIDE that the old file can be deleted. |

## Acceptance criteria
- AC-Q1 `audio.rs` names the Q8_0 file, its exact size and its SHA-256, and the SHA-256 and size were checked against the upstream file page before commit. If upstream differs from the values above, return BLOCKED with both values.
- AC-Q2 On an empty models folder the first local job downloads the Q8_0 file, checks size and hash, and runs; a wrong-size or wrong-hash file is rejected and removed (the existing behaviour). The download message and the 3600 s request limit still fit 2.2 GB.
- AC-Q3 Per D2: an approval, a checkpoint or a saved chunk answer made under the old model id is refused or restarted with a clear message, never reused. A test proves it.
- AC-Q4 Every text that states the size or the model matches Q8_0 (about 2.2 GB): engine messages, `ui/app.js`, `ui/index.html`, `APP_GUIDE.md`, `docs/handoff-media-status.md`. `model_ready()` is true only for the Q8_0 file; an existing Q4 file is never reported ready and is left untouched (D4).
- AC-Q5 The three reference clips run through Distill's own local path with Q8_0. The three outputs are saved as evidence. Each has at least 80% of the word count of the MeVoice Q8_0 result above (272 / 206 / 140 words or more), and no phrase repeats three times in a row.
- AC-Q6 Time and peak memory are recorded for one real lecture of at least 10 minutes, Q8_0 against Q4_K_M, on this machine. The job deadline in `transcribe_sections` is not exceeded. A slower, weaker machine cannot be tested here: say so in the return.
- AC-Q7 One clip with English coffee terms is run with and without the language hint on Q8_0. The two outputs are saved and the difference is described. D3 is settled from this.
- AC-Q8 `cargo test` and `cargo test --features test-fixtures` in `engine`, `cargo test` in `src-tauri`, and the Playwright suite pass as they did before the change. New tests cover the constants (file name, size, hash and URL agree), the model id check (AC-Q3) and `model_ready()` with only a Q4 file present.

## Safe checks
Use the test fixtures and isolated library folders as in APP_GUIDE "Developer verification". For the real-audio checks use `DISTILL_MODEL_DIR` and `DISTILL_CONFIG_DIR` pointing to temporary folders, never the person's library at `%LOCALAPPDATA%\VisualLearning`. The two reference clips and the original recordings are read-only inputs.

## Worker brief (paste into the assignment; the lead fills the bracketed fields)
Task QW1. Outcome: the Goal above. Approved spec: this file, revision [filled at approval]. The full text of AC-Q1 to AC-Q8 is in this file; restate them in your first step and answer with one line per AC (met / not met / not checked, with the evidence pointer).

Context you need: Distill calls `transcribe-cli.exe --batch <list> --batch-jsonl -q [-l xx] -m <model.gguf>` (`engine/src/audio.rs`, `transcribe_sections`). The model constants are at the top of `audio.rs` (`LOCAL_MODEL`, `MODEL_FILE`, `MODEL_SIZE`, `MODEL_SHA256`, `MODEL_URL`). The checkpoint signature uses `LOCAL_MODEL` (`transcribe_local`). Settings reads `model_ready()` (`main.rs`).

Owned scope: `engine/src/audio.rs`, the tests it needs, the UI strings that carry the model size or name, `APP_GUIDE.md`, `docs/handoff-media-status.md`, this change record. Not in scope: everything under Non-goals.

Decisions D1-D4 (owner, 2026-12-13): D1 replace Q4_K_M with Q8_0, no second model; D2 new model id; D3 decided from the AC-Q7 comparison (report the numbers and your pick; keep the hint behaviour that does not translate English into Vietnamese); D4 leave an existing Q4 file untouched and report the model as not ready until Q8_0 is downloaded.

Worktree, branch, base, skill path, ledger path, model and effort: [filled by the lead]. Commit each finished task on the assigned branch with exact files staged; no commit on main, no push, no amend of a reviewed commit.

Return: READY_FOR_REVIEW or BLOCKED; candidate commit SHA; changed files; one line per AC; exact commands and results; evidence file paths (the three clip outputs, the timing table, the language-hint comparison); limitations; the next useful question. On any point this spec does not settle, send the lead a short message (context, question, options, your recommendation) and work only on parts that do not depend on the answer.

## State
Accepted by owner with one known risk (AC-Q5 repeat), not merged, not pushed. Built on branch `claude/determined-archimedes-333d6a` (task QW1). The changed files are `engine/src/audio.rs`, `engine/src/main.rs` (one approval text), `ui/app.js` (one size), `APP_GUIDE.md`, `docs/handoff-media-status.md` and this record.

Checked 2026-12-13 on the owner's machine (Ryzen, 32 threads); the evidence is outside the repository, in `qw1-evidence` of the shared notes folder:
- AC-Q1: upstream Hugging Face `handy-computer/Qwen3-ASR-1.7B-gguf` gives size 2,185,030,624 and SHA-256 `9a0d8179...26b7` for `Qwen3-ASR-1.7B-Q8_0.gguf`, the same as the values above; a fresh download in Distill hashed to the same value.
- D2: the model id is `qwen3-asr-1.7b-q8`. An approval, a saved checkpoint or a finished transcript under the id `qwen3-asr-1.7b` is refused with a message that names the old model (a test proves it). The new model folder is `models\qwen3-asr-1.7b-q8`, so an old Q4 file in `models\qwen3-asr-1.7b` is never read as the model and never touched.
- D4: `model_ready()` is true only for the Q8_0 file at its exact size. The download message names an existing Q4_K_M file and says it can be deleted; APP_GUIDE says the same.
- AC-Q5: word counts 341 / 254 / 166 (needed 272 / 206 / 140; Q4_K_M gave 344 / 131 / 101 on the same path). The "no phrase three times in a row" rule is **not met** on clips 2 and 3 ("cái cái cái"; "đây là" four times). The first is probably in the speech; the second may be a decoder loop. Nobody listened. **Owner accepted the repeat on clips 2 and 3 as a known limit (decided 2026-12-13).** Reason: Q8_0 still has far more words than Q4_K_M on the hard clips (341 / 254 / 166 against 344 / 131 / 101), and the clip 3 repeat also shows with the language hint, so the change does not cause it. Nobody listened to the audio.
- AC-Q6: lecture of 24.7 min: Q8_0 606 s and 2.80 GB peak working set against Q4_K_M 419 s and 1.94 GB. The deadline for that file is 5936 s. Slower machines were not tested.
- AC-Q7 and D3: with a forced `vi` hint Q8_0 turned a 30 s English clip (synthetic speech) into Vietnamese and changed the two Vietnamese clips by 2 words each. Decision applied: the local engine gets no language hint, whatever the caption language says.
- The approval text now says about 25 minutes per audio hour on a fast computer (it said "a few minutes").
- AC-Q8: `cargo test` in `engine` 818 unit tests and the integration tests pass; with `--features test-fixtures` 849 unit tests and the integration tests pass (the PDF tests need `DISTILL_PDFIUM` pointing to a `pdfium.dll`, which this worktree does not have); `cargo test` in `src-tauri` 9 passed; Playwright 414 passed, 1 skipped.
Not verified: a run through the app window; quality on more than three clips and one lecture; a machine slower than this one.

## Merge with master `8e5ad88`, 2026-12-24

Authority: the owner's words in chat "hãy duyệt pr and merge". Two conflicts (`audio.rs`, `ui/app.js`). Master had gained the shared model download, the engine update and the graphics card option since this change was built:

- The download of the model is now `speech/model.rs`; it says the message of this change (size, and the earlier Q4_K_M file when it is there).
- The run names the processor as master does, and still names no language (D3). The language error of `speech-language-hint` was removed, on the owner's answer "Không gửi".
- Settings shows the model size in decimal units, so that it reads 2.2 GB like every other text (it would have read 2.0 GB).

Checks on `a35b6e1`, logs in `.git\agent-workflow-state\two-merges-2026-12-24\qwen\`:

- Four builds exit 0. `cargo test` 1138 passed, with `test-fixtures` 1183 passed, `src-tauri` 10 passed, 0 failed. Both process checks exit 0.
- Playwright: 577 passed, 1 skipped, 1 failed: the model row test still gave the size of the old file. Fixed in `2476cd2` (test only); that file and the engine settings tests again: 10 passed.
- Real run through `transcribe_file` with the Q8_0 file and the engine of the installer (0.6.0), two synthetic clips: the English clip stayed English with the caption language set to `vi` (180 words, 32 s); the Vietnamese clip came out Vietnamese (183 words, 29 s). Nobody compared them word for word with the audio.
- Not run: a job through the app window, a first download of the model, the installer test.
