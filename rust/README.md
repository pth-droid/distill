# Distill Rust prototype

This directory is the separate Rust implementation. The Python application remains at the repository root and is the working application. `ui/` is a snapshot owned by Rust; it does not depend on the Python UI at runtime. Changes to either copy do not automatically appear in the other.

The prototype is not a replacement for Python. It provides a separate read-only library screen with search, saved-page viewing, and HTML download. It cannot create, edit, delete, or process pages. Saved lecture looks are applied from Rust's own snapshot of the design and saved overrides; visual parity on real decks is not yet verified.

From the repository root, build the engine with `cargo build --release --manifest-path rust/engine/Cargo.toml`, then build or run the shell with `cargo run --manifest-path rust/src-tauri/Cargo.toml`. The shell currently assumes the repository root as its working directory. `DISTILL_ENGINE` and `DISTILL_UI` can override the executable and UI paths. This is a development workflow, not an installer.

The engine respects `DISTILL_DATA_DIR`, then the existing `DISTILL_CONFIG_DIR/library-location.json` (or the Windows default config directory), then the existing default library location. It opens SQLite read-only, refuses an explicitly moved library, and does not create a missing database. This is inspection only: migration, writable compatibility, and simultaneous operation are not validated.

To verify against an isolated Python-created library, build the debug engine with `cargo build --manifest-path rust/engine/Cargo.toml`, then run `.venv\Scripts\python.exe rust\tests\verify_library.py` from the repository root. This test requires the existing Python and Playwright development dependencies; the Rust application itself does not depend on Python.

During migration, `.venv\Scripts\python.exe rust\tests\snapshot_python_assets.py` refreshes Rust's copied default settings and slide-look assets from Python. Review the resulting changes and rerun the compatibility test. This helper is not part of the runtime or a future Python-free release.

`rust\build-portable.ps1` builds a read-only Windows prototype into a new `rust\artifacts` directory. It requires WebView2 on the target computer. This is not an installer and has not been checked on a clean machine.

See [PROGRESS.md](PROGRESS.md) for the checkpoint and outstanding work.
