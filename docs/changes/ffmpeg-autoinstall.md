# Change: FFmpeg installs itself when missing (ffmpeg-autoinstall)

- Opened: 2026-12-05 from the owner's request "xử lý 2 cái vấn đề liên quan đến FFmpeg đi. nếu detect không có thì tự cài", after the media status note (`docs/handoff-media-status.md`, gaps 1 and 2).
- Branch: `claude/ffmpeg-autoinstall`, from master 147f29f. The icon work on `claude/app-icon` is not part of it.

## Problems
1. FFmpeg and FFprobe are not shipped. On a computer without them every audio job failed late, after upload and approval, with "Install ffmpeg to prepare audio transcription."
2. Settings did not show FFmpeg. The engine reported `tools.ffmpeg` but the page never used it, and the check looked only at PATH (not FFprobe, not `DISTILL_FFMPEG`, not the app's `tools` folder).

## Behaviour now
- Lookup order for each of `ffmpeg` and `ffprobe` (`engine/src/ffmpeg.rs`, `find`): `DISTILL_FFMPEG` / `DISTILL_FFPROBE`, `tools` beside the app, PATH, then `%LOCALAPPDATA%\VisualLearningConfig\tools\ffmpeg`. "Ready" means both are found.
- An audio job (import and YouTube audio) calls `ensure` right after the approval is checked, before any audio work. If a program is missing it installs both, and the job shows the progress lines "FFmpeg was not found. Downloading it once", "Downloading FFmpeg: N%", "Unpacking FFmpeg", "FFmpeg is ready".
- The install: Gyan's 9.1 "essentials" Windows zip from the GyanD/codexffmpeg GitHub release (same source as `winget install Gyan.FFmpeg`), pinned by URL and SHA-256. A wrong hash installs nothing. Only `bin/ffmpeg.exe` and `bin/ffprobe.exe` are read out of the zip, to `.new` files first. Three attempts with a pause when the connection drops. Both programs must start (`-version`) or they are removed. Two callers at once install once.
- Settings, Library and tools, new FFmpeg row: shows "ready", "installed by Distill" or "not installed (about 119 MB)", with an Install FFmpeg button when missing. Routes: `GET /api/tools/ffmpeg`, `POST /api/tools/ffmpeg/install`.
- Browser-test builds (`test-fixtures`) never download; they report FFmpeg as missing.

## Decisions
| ID | Decision | Why |
| --- | --- | --- |
| F-D1 | Install at the start of the job, not at upload or app start. | The person has asked for audio work; nothing is downloaded otherwise. Same pattern as the Qwen model. |
| F-D2 | Install into the config folder, not the app folder. | Always writable, survives a reinstall or moving the portable folder. |
| F-D3 | Pin one release and its SHA-256 instead of "latest". | A download that runs as a program must be checked. Updating the pin is a code change. |
| F-D4 | Essentials build, not full or shared. | 119 MB zip against 264 MB; it has every decoder the app needs. Licence note: the build is GPL; the app downloads it on request and does not redistribute it. |

## Checks
- Unit tests (`engine/src/ffmpeg.rs`): install from a fake archive, replace an older copy, wrong hash, archive without FFprobe, wrong-folder and path-climbing entries ignored, cancel cleans up, retry then give up, missing server.
- Browser tests (`tests_app/browser/ffmpeg-settings.spec.js`, answers stubbed): install from Settings, failed install, already ready.
- Real downloads: the ignored test `installs_the_real_release` passed twice (hash matches, both programs start); an engine with FFmpeg removed from PATH installed it by itself during an approved audio job (see the final report of this change).

## Not done
- No FFmpeg update path: a newer pin needs a code change.
- A video file with no audio track still fails inside FFmpeg; its message was not checked.
