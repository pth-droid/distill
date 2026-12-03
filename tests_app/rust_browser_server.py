"""The browser suite against the Rust engine, with the fixture library of browser_server.py.

Python only writes the temporary fixture library (test use). The engine is built with
the `test-fixtures` Cargo feature and started with DISTILL_TEST_FIXTURES=1, so it uses
the semantic fixture provider, fails caption retrieval without a network request and
keeps credentials in memory. It never touches the owner's library or Credential Manager.

Playwright stops a web server on Windows with `taskkill /T /F`, so this process cannot
clean up after itself. A detached janitor, outside the killed process tree, waits for
this server and the engine to end and then removes the temporary folder.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENGINE = ROOT / "engine"
# A separate target folder keeps the feature build apart from release builds.
TARGET = Path(os.environ.get("CARGO_TARGET_DIR") or ENGINE / "target") / "test-fixtures"
DETACHED = 0x00000008 | 0x00000200 | 0x08000000  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW


def build_library(workspace):
    """Writes the same saved pages as browser_server.py into a new library."""
    os.environ["DISTILL_CONFIG_DIR"] = str(workspace / "config")
    sys.path.insert(0, str(ROOT))
    from distill.storage import Store
    from tests_app.browser_server import populate
    data_dir = workspace / "library"
    store = Store(str(data_dir))
    populate(store)
    return data_dir


def build_engine():
    command = ["cargo", "build", "--quiet", "--features", "test-fixtures", "--target-dir", str(TARGET)]
    subprocess.run(command, cwd=ENGINE, check=True, stdout=sys.stderr)
    return TARGET / "debug" / "distill-engine.exe"


def start_janitor(workspace, pids):
    """Starts the janitor through a short-lived middle process, so the janitor has no
    living parent inside the tree that Playwright kills."""
    args = [sys.executable, "-I", str(Path(__file__).resolve()), "--spawn-janitor", str(workspace), *map(str, pids)]
    subprocess.run(args, creationflags=DETACHED, close_fds=True, check=True)


def wait_for_exit(pid):
    import ctypes
    kernel32 = ctypes.windll.kernel32
    handle = kernel32.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
    if handle:
        kernel32.WaitForSingleObject(handle, 0xFFFFFFFF)
        kernel32.CloseHandle(handle)


def janitor(workspace, pids):
    import shutil
    import time
    for pid in pids:
        wait_for_exit(pid)
    workspace = Path(workspace)
    if not workspace.name.startswith("distill-rust-browser-"):
        return
    for _ in range(60):
        shutil.rmtree(workspace, ignore_errors=True)
        if not workspace.exists():
            return
        time.sleep(1)


def main():
    port = os.environ.get("DISTILL_TEST_PORT", "8766")
    workspace = Path(tempfile.mkdtemp(prefix="distill-rust-browser-"))
    engine = None
    try:
        executable = build_engine()
        data_dir = build_library(workspace)
        env = dict(os.environ)
        # browser_server.py reports the yt-dlp package installed in this Python. Give the
        # engine the same yt-dlp through a launcher in the temporary folder, so an update
        # from the app would replace only that launcher, never the shared .venv.
        (workspace / "tools").mkdir()
        launcher = workspace / "tools" / "yt-dlp.cmd"
        launcher.write_text(f'@"{sys.executable}" -I -m yt_dlp %*\r\n', encoding="utf-8", newline="")
        env["DISTILL_YTDLP"] = str(launcher)
        env.update({
            "DISTILL_DATA_DIR": str(data_dir),
            "DISTILL_CONFIG_DIR": str(workspace / "config"),
            "DISTILL_WORKER": "1",
            "DISTILL_TEST_FIXTURES": "1",
        })
        engine = subprocess.Popen([str(executable), "--ui", str(ROOT / "distill" / "web"), "--port", port], cwd=ROOT, env=env)
        start_janitor(workspace, [os.getpid(), engine.pid])
        engine.wait()
    finally:
        if engine is not None and engine.poll() is None:
            engine.kill()
            engine.wait()
        if engine is None:
            janitor(workspace, [])


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--spawn-janitor":
        subprocess.Popen([sys.executable, "-I", str(Path(__file__).resolve()), "--janitor", *sys.argv[2:]], creationflags=DETACHED, close_fds=True)
    elif len(sys.argv) > 2 and sys.argv[1] == "--janitor":
        janitor(sys.argv[2], [int(pid) for pid in sys.argv[3:]])
    else:
        main()
