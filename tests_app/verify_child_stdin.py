"""Tools the engine starts must not share the engine's stdin (T5 regression check).

With --exit-on-stdin-close the engine keeps a blocking read on its stdin pipe. On Windows a
child that inherits that same pipe as its stdin can block in its own start-up until the read
ends, so yt-dlp (a Python program) never answered and every YouTube job failed after the 90 s
timeout. This check starts a release engine the way the desktop shell does (stdin pipe held
open, worker on), points DISTILL_YTDLP at a small Python stub that prints an empty video
description, submits a YouTube job and measures how long the job stays in "retrieving".
No network request is made: the stub answers locally. PASS: the job leaves "retrieving"
within 20 s. FAIL: it is still retrieving after 20 s.

Run: .venv\\Scripts\\python.exe -m tests_app.verify_child_stdin --engine <release distill-engine.exe>
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def call(base, path, method="GET", body=None, token=None):
    request = urllib.request.Request(base + path, method=method, data=None if body is None else json.dumps(body).encode())
    request.add_header("Connection", "close")
    if body is not None:
        request.add_header("Content-Type", "application/json")
    if token:
        request.add_header("x-distill", token)
    with urllib.request.urlopen(request, timeout=30) as response:
        return response.status, response.read()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", required=True)
    parser.add_argument("--limit", type=float, default=20.0)
    args = parser.parse_args()
    work = Path(tempfile.mkdtemp(prefix="distill-child-stdin-"))
    stub = work / "yt-dlp.cmd"
    # The stub is a Python start-up, like the real yt-dlp: it is what blocked.
    stub.write_text(f'@"{sys.executable}" -I -c "import sys; sys.stdout.write(\'{{}}\')"\r\n', encoding="ascii")
    env = dict(os.environ, DISTILL_DATA_DIR=str(work / "library"), DISTILL_CONFIG_DIR=str(work / "config"),
               DISTILL_WORKER="1", DISTILL_YTDLP=str(stub))
    engine = subprocess.Popen([args.engine, "--ui", str(ROOT / "distill" / "web"), "--exit-on-stdin-close"],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, text=True)
    passed = False
    try:
        port = int(engine.stdout.readline().split()[1])
        base = f"http://127.0.0.1:{port}"
        token = re.search(rb'name="distill-token" content="([0-9a-f]+)"', call(base, "/")[1]).group(1).decode()
        preferences = json.loads(call(base, "/api/settings")[1])
        preferences = preferences.get("preferences", preferences)
        job = json.loads(call(base, "/api/jobs", "POST", {"url": "https://www.youtube.com/watch?v=0qqW3vxOC-g",
                                                          "preferences": preferences}, token)[1])["job"]
        start = time.time()
        state = "queued"
        while time.time() - start < args.limit:
            current = json.loads(call(base, f"/api/jobs/{job['id']}")[1])
            state = current.get("job", current)["state"]
            if state not in ("queued", "retrieving"):
                break
            time.sleep(0.5)
        elapsed = time.time() - start
        error = (current.get("job", current).get("error") or {}).get("code")
        # The stub must have run: a tool that cannot start also leaves "retrieving" at once.
        passed = state not in ("queued", "retrieving") and error != "missing_dependency"
        print(f"job state after {elapsed:.1f}s: {state} (error code: {error})")
    finally:
        engine.stdin.close()
        try:
            engine.wait(timeout=20)
        except subprocess.TimeoutExpired:
            engine.kill()
        shutil.rmtree(work, ignore_errors=True)
    print("RESULT:", "PASS" if passed else "FAIL (a tool started by the engine waited on the engine's stdin)")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
