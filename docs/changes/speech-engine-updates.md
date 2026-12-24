# Change: speech engine updates, graphics card option, downloadable parts (speech-engine-updates)

- Opened: 2026-12-23. Lane: LARGE, built as three milestones on one branch. Risk: medium (the app downloads and runs program files).
- Worktree: `D:\Working\distill\.claude\worktrees\quirky-bhaskara-49c4e1`, branch `claude/quirky-bhaskara-49c4e1`, base 443be3e (not pushed). Made by the Claude desktop app (allowed, project-setup.md).
- Approval: the owner chose "check for updates to the newest version, with an option to go back to the old version", then "download straight from the author, like yt-dlp", and approved all three milestones on 2026-12-23 ("work autonomous all part till end"). Not approved: push, PR, merge, release.

## Goal
In Settings a person can update the local speech engine from its author's releases, go back to the version before, turn on a dedicated graphics card, and manage the other large downloads (FFmpeg, the speech model) in one place. A bad download or a bad version must never stop local transcription.

## Measured facts (2026-12-23, Ryzen 9 7950X, no dedicated card)
- The author (github.com/handy-computer/transcribe.cpp) publishes `transcribe-native-<version>-windows-x86_64-cpu-vulkan.tar.gz` (0.6.0: 18,044,508 bytes, SHA-256 d30604227513b5b6545544940806379b5d4e2349efd47265d4db6611cdab453f). It holds one top folder with `transcribe.dll`, `ggml.dll`, `ggml-base.dll`, nine `ggml-cpu-*.dll`, `ggml-vulkan.dll`, `contract.json` (`version`, `header_hash`, `backends`) and `licenses/`. It has no `transcribe-cli.exe`.
- Distill's own `transcribe-cli.exe` (0.4.2) runs with the official 0.6.0 libraries: exit 0, same text as a 0.6.0 program, same speed (22.5 s against 22.6 s for 100 s of audio).
- `GET https://api.github.com/repos/handy-computer/transcribe.cpp/releases/latest` gives `tag_name` and, for each asset, `name`, `size`, `browser_download_url` and `digest` (`sha256:<hex>`).
- The program loads every `ggml-*.dll` in its own folder. With `ggml-vulkan.dll` there, automatic choice takes the weak built-in graphics (47 s against 22 s). So the device must always be named.
- `--list-devices -q` prints, for each device, `  [0] AMD Radeon(TM) Graphics` and then a line `name=Vulkan0  kind=vulkan  type=igpu ...`. A dedicated card has `type=gpu`. `--backend vulkan --device 0` picks device 0; a wrong index exits 1.
- The author says the library interface may break between 0.x versions.

## Behaviour contract

### Milestone 1: update and go back
| ID | Criterion |
| --- | --- |
| AC-01 | Settings shows the version of the speech engine in use and whether it came with Distill or was downloaded. "Check for update" asks GitHub only when the person clicks, and then shows the newest version. |
| AC-02 | "Update" downloads the newest official package, checks its size and SHA-256 against the GitHub release data, and unpacks only the expected files. A release with no digest, a wrong hash, a missing file or an unexpected path installs nothing, and the version in use stays. |
| AC-03 | A new version becomes active only after it starts and lists a CPU device, and, when the speech model is on this computer, after it transcribes a short built-in clip correctly on the CPU. If a check fails, the version in use stays and Settings says which version did not work. |
| AC-04 | "Use the previous version" switches back at once with no download. The version that came with Distill always stays available and is never changed or deleted. At most two downloaded versions are kept (in use and previous). |
| AC-05 | When local transcription fails with the active version, the job runs again with the previous version, then with the version that came with Distill, and says so in its progress. When a fallback succeeds, it becomes the active version and Settings says why. When every version fails, the choice does not change and the job reports the error. Cancel, a time-out and an unsupported language do not start a fallback. |
| AC-06 | Update, go back and removal are refused with a clear message while a local transcription runs or another change of these files runs. A job that starts while files change waits or uses the version in use; it never sees a half-made folder. |
| AC-07 | A Distill release with a newer built-in engine than the downloaded one uses the built-in one. A damaged or missing downloaded folder or state file falls back to the built-in engine. |
| AC-08 | The engine that ships with Distill is transcribe.cpp 0.6.0 (tag v0.6.0, commit fcdf11ce393741db1bf7a84c9d3b6d74c6684866), built by `tools/transcribe/build.ps1`. Its licence texts ship in the installer. |

### Milestone 2: graphics card (experimental)
| ID | Criterion |
| --- | --- |
| AC-09 | "Use the graphics card" is off by default. Turning it on downloads the official package of the engine version in use when that is not on this computer yet, under the same checks as AC-02. |
| AC-10 | It turns on only when the engine lists a dedicated card (`kind=vulkan type=gpu`) and, when the model is present, the card transcribes the built-in clip correctly. Otherwise it stays off and Settings says why (for example only built-in graphics found). |
| AC-11 | Every local transcription names its device: `--backend cpu`, or `--backend vulkan --device N` with N read from `--list-devices` for that job. The Vulkan library is never in the folder that the CPU runs use. |
| AC-12 | When a run on the card fails, the job runs again on the CPU with the same version (then AC-05), the option turns off, and Settings says why. |
| AC-13 | After an update or a go-back with the option on, the card is checked again for that version. If it fails, the engine change stays and the option turns off with a reason. |

### Milestone 3: downloadable parts in one group
| ID | Criterion |
| --- | --- |
| AC-14 | Settings, Library and tools, has one group for downloadable parts: YouTube downloader, FFmpeg, speech engine (with the graphics card option) and speech model. The FFmpeg and YouTube downloader behaviour does not change. |
| AC-15 | The speech model row shows whether the model is on this computer and its size, downloads it on request with progress, and removes it after a confirmation. Removal deletes only the app's model file and its partial download. A job and Settings never download it twice at the same time. Removal is refused while a local transcription runs. |

## Non-goals
Automatic updates or checks without a click; CUDA; better time estimates; a removal button for FFmpeg; choosing any older version from a list.

## Technical decisions (defaults, can be changed)
| ID | Decision | Why |
| --- | --- | --- |
| D1 | Downloads live in `<app config dir>\tools\speech\<version>\cpu` and `...\gpu`. Each is a complete folder: a copy of Distill's `transcribe-cli.exe` and the libraries. Only `gpu` has `ggml-vulkan.dll`. | The program loads modules from its own folder only, and CPU runs must not load a graphics driver. |
| D2 | `<app config dir>\tools\speech\state.json`, written to a temporary file and renamed: version in use, previous version, graphics option, last problem. | A crash cannot leave half a state. |
| D3 | Unpack to a new folder beside the target, check it there, then rename. | A folder with its final name is always complete. |
| D4 | Read the tar format with a small strict reader over `flate2` (already in Cargo.lock through `zip`). Accept only regular files with expected names under one top folder. | No new download of a dependency, and no path can leave the folder. |
| D5 | `DISTILL_TRANSCRIBE` still wins over everything (no fallback, no graphics card). | Tests and manual override. |
| D6 | Test builds (`test-fixtures`) never download, as for FFmpeg. | Project rule. |
| D7 | The SHA-256 comes from GitHub's release data, not from a list in the app. It protects against a damaged or swapped download, not against a takeover of the author's GitHub account. The owner accepted downloads from the author, as with yt-dlp. | "Newest version" cannot be pinned in advance. |

## Tasks
| Task | Outcome | AC | Evidence runs |
| --- | --- | --- | --- |
| T1 | Built-in engine 0.6.0 with licences | AC-08 | `build.ps1`, `package.ps1`, `installer\smoke.ps1` on this computer |
| T2 | Update and go back, engine and Settings | AC-01 to AC-07 | `cargo test`; Playwright with stubbed answers; one ignored live test against GitHub |
| T3 | Graphics card option | AC-09 to AC-13 | `cargo test` with a stub program; Playwright. A real dedicated card: not available |
| T4 | Speech model row and the group | AC-14, AC-15 | `cargo test`; Playwright |

## Found, not in this change
- A language hint that the speech model does not support (tested: `uk`, `no`) makes the engine fail with "unsupported language" in 0.4.2 and 0.6.0. Confirmed in the app and handled in `speech-language-hint.md`.

## Implementation notes
- Code: `engine/src/speech.rs` and `engine/src/speech/`.
- AC-06, "removal" is read as the removal of the speech model (AC-15). No button removes a downloaded engine; older ones are deleted automatically.
- AC-04: "Use previous version" swaps the version in use and the previous one.
- AC-13: a go-back to a version whose graphics card files are not on this computer switches at once, turns the option off and says why. It downloads nothing.
- AC-12: a card run that times out counts as a failure of the card: the job runs again on the CPU and the option turns off. A time-out on the CPU starts no fallback (AC-05).
- Turning the graphics card off works at any time, also during a transcription.
- Test builds do not download the speech model, so the ignored live audio tests need the model on the computer (`DISTILL_MODEL_DIR`).
- Checked by hand on the computer of the measured facts: install of the official package from GitHub, refusal of built-in graphics, go-back, and one local job with engine 0.6.0 and the real model. Not checked: a dedicated graphics card.
