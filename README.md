# Distill

Paste a YouTube link, or import a transcript or an audio file, to create a saved, source-grounded interactive learning page or a set of lecture slides. Distill is a Windows desktop app: a Tauri window around a local Rust engine. It needs no Python.

Read the [app guide](APP_GUIDE.md) to use it. [PROVIDER_CONNECTIONS.md](PROVIDER_CONNECTIONS.md) explains AI connections and [MODEL_PROFILES.md](MODEL_PROFILES.md) the model profiles. [MASTER_PLAN.md](MASTER_PLAN.md), [BUILD_STATUS.md](BUILD_STATUS.md), [FEASIBILITY.md](FEASIBILITY.md) and [EVALUATION.md](EVALUATION.md) are the product plan and its history; they describe the earlier Python version.

## Install

Run `Distill-Setup-<release>-<build>.exe`. **Settings → Library and tools → This copy of Distill** shows the release number and the build of the copy that runs. It installs for the current user in `%LOCALAPPDATA%\Programs\Distill` with a Start menu shortcut. Uninstalling removes the program files and keeps your library. WebView2 (part of Windows 11) is required. The Visual C++ runtime files that the app needs are included.

## Repository layout

| Folder | Contents |
| --- | --- |
| `engine/` | The Rust engine: HTTP server, SQLite library, job worker, AI connectors, page and slide renderer. `engine/assets/reader/` holds the page and slide CSS and scripts the engine embeds. |
| `src-tauri/` | The desktop shell: starts the engine, opens the window, stops the engine on close, saves downloads. |
| `ui/` | The web interface the engine serves. |
| `skills/` | The analysis method the engine embeds. |
| `installer/` | NSIS installer script and the installed-app smoke test. |
| `tests_app/` | Browser tests (Playwright), the browser fixture library and the process checks. |
| `docs/` | Design specs and change records. |

## Build

Requirements: Rust (stable, MSVC toolchain), Node.js for the browser tests, and NSIS for the installer (the copy Tauri installs under `%LOCALAPPDATA%\tauri\NSIS` works).

Build the local speech engine once, before the first package. It needs Git and the C++ tools of Visual Studio 2022 Build Tools:

```powershell
.\tools\transcribe\build.ps1
```

```powershell
.\package.ps1
```

The script builds the engine and the shell in release mode, stages the app in `dist\Distill` with yt-dlp (downloaded, or `-YtDlp <path>`) and the local speech engine (`C:\bv\bdl`, or `-Transcribe <path>` or `DISTILL_TRANSCRIBE`), checks that the engine starts, and writes `dist\Distill-Setup-<release>-<build>.exe`. `-SkipInstaller` stages only; `-OutDir` stages elsewhere. Set `CARGO_TARGET_DIR` to build on another drive.

The release number is in three files, which must carry the same one: `engine\Cargo.toml`, `src-tauri\Cargo.toml` and `src-tauri\tauri.conf.json`. For a release, raise it in all three: the middle number for a new feature, the last number for fixes only. The script stops when the files differ, or when a staged program is another release. The build is the commit that the script built, with `-changed` when a tracked file differed from it; a build that the script did not make is `dev`.

## Test

```powershell
cd engine; cargo test; cargo test --features test-fixtures
```

```powershell
cd src-tauri; cargo test
```

```powershell
npx playwright test
```

The browser suite builds the engine with the `test-fixtures` feature, writes a temporary library from `tests_app/fixtures/browser-library.json` and uses an authored fixture AI provider. It sends no AI or network requests and never touches your library or saved keys. `DISTILL_TEST_PORT` moves its server when port 8766 is in use. The installed-app smoke test is `installer\smoke.ps1`; the process checks are described in the [app guide](APP_GUIDE.md#developer-verification).

## License

This repository started as a fork of the youtube-transcript-api library. [LICENSE](LICENSE) is that library's MIT license; the library itself is no longer part of the repository.
