"""API parity: the same requests against the Python app and the Rust engine, compared route by route (AC-04).

Run: .venv\\Scripts\\python.exe -m tests_app.api_parity [--keep] [--engine PATH] [--only TEXT]

One fixture library is made with the Python code (the saved pages of browser_server.populate, a lecture deck and a page
made by the pipeline with the semantic fixture provider, and jobs in the states the routes need). It is copied twice.
The Python app (create_app under uvicorn, keyring, AI provider and captions stubbed as in browser_server.py) serves one
copy; the Rust engine built with the `test-fixtures` feature and DISTILL_TEST_FIXTURES=1 serves the other. Neither runs a
worker, so jobs stay where the requests put them. Both get the same environment: a fake `tailscale` command first on
PATH (it reports a running tailnet whose serve path reaches the asking app), Edge or Chrome for slide export when one is
installed, and nothing that reaches the network.

Each request goes to both apps, in the same order, on a fresh connection (AdGuard appends a 502 page to reused
loopback keep-alive connections on this machine). Only volatile values are normalised: ids made during the run,
timestamps (kept as their shape), the temporary folders, the port, the CSRF token, and the accepted deltas A1-A10 of
docs/2026-11-25-distill-rust-rewrite-audit-brief.md section 15, each marked where it applies. Every other difference in
status, selected headers or body fails the run.
"""
from __future__ import annotations

import argparse
import difflib
import hashlib
import http.client
import io
import json
import os
import re
import shutil
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable
from urllib.parse import urlencode

ROOT = Path(__file__).resolve().parent.parent
HEADERS = ("content-type", "content-disposition", "content-security-policy", "x-content-type-options", "referrer-policy", "cache-control")
ADGUARD = re.compile(r'<script[^>]*local\.adguard\.org.*?</script>\s*', re.S | re.I)
ID = re.compile(r"(?<![0-9a-f])[0-9a-f]{32}(?![0-9a-f])")
STAMP = re.compile(r"\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:[+-]\d{2}:\d{2}|Z)?")
BACKUP_NAME = re.compile(r"distill-\d{8}-\d{6}-[0-9a-f]{6}\.zip")
FAKE_TAILNET = "pc.example.ts.net"


# ---------------------------------------------------------------------------------------------------------------------
# The fixture library


def build_fixture(folder: Path) -> dict:
    """Write the fixture library with the Python code and return the ids the requests use."""
    sys.path.insert(0, str(ROOT))
    from distill.config import DEFAULT_SETTINGS
    from distill.storage import Store
    from tests_app.browser_server import populate
    from tests_app.test_share import made

    store = Store(str(folder))
    populate(store)
    titles = {item["title"]: item["id"] for item in store.library()}
    ids = {"page": titles.pop("Coffee process figures")}
    ids["saved"] = next(iter(titles.values()))
    ids["deck"] = made(store, "lecture", "navy")
    ids["page2"] = made(store, "page")
    settings = DEFAULT_SETTINGS | {}
    failed = store.create_job({"kind": "youtube", "video_id": "dQw4w9WgXcQ", "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ", "preferences": settings})
    store.update_job(failed["id"], state="failed", error={"code": "no_captions", "message": "Authored fixture: no captions."}, progress={"stage": "failed", "message": "No captions."})
    waiting = store.create_job({"kind": "youtube", "video_id": "9bZkp7q19f0", "url": "https://www.youtube.com/watch?v=9bZkp7q19f0", "preferences": settings}, state="awaiting_approval")
    store.update_job(waiting["id"], approval={"provider": "groq", "free_only": True, "source": "9bZkp7q19f0", "message": "Captions are missing."},
                     progress={"stage": "awaiting_approval", "message": "Approve audio transcription."})
    ids.update({"job_failed": failed["id"], "job_waiting": waiting["id"]})
    ids["deck_job"] = store.get_generation(ids["deck"])["job_id"]
    # The deck the Python deck tests edit (test_deck_structure.plan with figure_fixture's records, look maroon):
    # labelled points, steps, a compare slide, a stats slide with stated figures, two parts.
    from distill.renderer import render_lecture
    from tests_app.figure_fixture import figure_fixture
    from tests_app.test_deck_structure import plan as structure_plan
    source, knowledge, _ = figure_fixture()
    roast = store.create_job({"kind": "import", "preferences": settings | {"output_format": "lecture", "slide_theme": "maroon"}})
    folder = store.artifact_dir(roast["id"])
    for name, record in (("source", source), ("knowledge", knowledge), ("lecture", structure_plan())):
        (folder / f"{name}.json").write_text(record.model_dump_json(indent=2), encoding="utf-8")
    page = render_lecture(source, knowledge, structure_plan(), folder / "lecture.html", theme="maroon")
    ids["roast_job"] = roast["id"]
    ids["roast"] = store.publish_generation(roast["id"], {"page_path": page, "source_id": source.source_id, "title": "Rang và chiết",
                                                          "summary": knowledge.main_conclusion, "output_format": "lecture", "slide_theme": "maroon"})["id"]
    ids["known"] = sorted({job["id"] for job in store.list_jobs()} | {item["id"] for item in store.library()} |
                          {item["source_id"] for item in store.library()})
    with sqlite3.connect(folder / "library.sqlite3") as con:
        con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    return ids


def slide_places(folder: Path, deck: str) -> list[str]:
    """The slide addresses of the fixture deck, read from its edit page drawn by the Python code."""
    from distill.deck_edits import edit_page
    from distill.storage import Store
    store = Store(str(folder))
    page = edit_page(store, store.get_generation(deck))
    return list(dict.fromkeys(re.findall(r'data-slide="(\d+\.\d+)"', page)))


def clone_library(source: Path, target: Path):
    """Copy a library to another folder and rewrite the absolute paths it keeps, as Store.relocate does."""
    from distill.storage import json_text
    shutil.copytree(source, target)
    old, new = str(source), str(target)

    def rewrite(value):
        if isinstance(value, dict):
            return {key: rewrite(item) for key, item in value.items()}
        if isinstance(value, list):
            return [rewrite(item) for item in value]
        if isinstance(value, str) and (value == old or value.startswith(old + os.sep)):
            return new + value[len(old):]
        return value

    with sqlite3.connect(target / "library.sqlite3") as con:
        for table, columns, key in (("jobs", ("input", "approval"), "id"), ("checkpoints", ("value",), "rowid"), ("generations", ("metadata",), "id")):
            for row in con.execute("SELECT " + key + "," + ",".join(columns) + " FROM " + table).fetchall():
                for index, column in enumerate(columns, 1):
                    if row[index] and old.replace("\\", "\\\\") in row[index]:
                        con.execute("UPDATE " + table + " SET " + column + "=? WHERE " + key + "=?", (json_text(rewrite(json.loads(row[index]))), row[0]))
    for file in (target / "jobs").rglob("*.json"):
        text = file.read_text(encoding="utf-8")
        if old.replace("\\", "\\\\") in text:
            file.write_text(json_text(rewrite(json.loads(text))), encoding="utf-8")


# ---------------------------------------------------------------------------------------------------------------------
# The two apps


def remove_folder(folder: Path):
    """Remove a temporary folder; SQLite handles can take a moment to close on Windows."""
    import gc
    for _ in range(20):
        gc.collect()
        shutil.rmtree(folder, ignore_errors=True)
        if not folder.exists():
            return
        time.sleep(0.5)
    print(f"could not remove {folder}", file=sys.stderr)


def free_port() -> int:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def find_browser() -> str | None:
    for base, tail in (("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"), ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
                       ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"), ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe")):
        if os.environ.get(base) and (Path(os.environ[base]) / tail).is_file():
            return str(Path(os.environ[base]) / tail)
    return None


def write_tools(folder: Path):
    """A fake `tailscale` (local, no network) and a yt-dlp launcher for the engine, as rust_browser_server.py gives it."""
    folder.mkdir(parents=True)
    (folder / "fake_tailscale.py").write_text(
        "import json, os, pathlib, sys\n"
        "port = os.environ['DISTILL_PARITY_TS_PORT']\n"
        "scenario = json.loads((pathlib.Path(__file__).parent / 'scenario.json').read_text(encoding='utf-8'))\n"
        "args = sys.argv[1:]\n"
        "if scenario.get('fail'):\n"
        "    sys.exit(1)\n"
        "if args[:1] == ['status']:\n"
        "    print(json.dumps({'BackendState': scenario['state']}))\n"
        "elif args[:2] == ['serve', 'status']:\n"
        "    print(json.dumps(scenario['serve']).replace('{port}', port))\n"
        "else:\n"
        "    sys.exit(1)\n", encoding="utf-8")
    tailscale_scenario(folder, "served")
    (folder / "tailscale.cmd").write_text(f'@"{sys.executable}" -I "{folder / "fake_tailscale.py"}" %*\r\n', encoding="utf-8", newline="")
    (folder / "yt-dlp.cmd").write_text(f'@"{sys.executable}" -I -m yt_dlp %*\r\n', encoding="utf-8", newline="")


TAILSCALE_SCENARIOS = {
    # Tailscale serve proxies /distill/share on the tailnet name to this app (another app owns the root).
    "served": {"state": "Running", "serve": {"Web": {FAKE_TAILNET + ":443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1/"},
                                                                                          "/distill/share": {"Proxy": "http://127.0.0.1:{port}/share"}}}}}},
    # test_share.py: another app's /share on the same name is not this app's; this app is served on :8443.
    "port 8443": {"state": "Running", "serve": {"Web": {FAKE_TAILNET + ":443": {"Handlers": {"/share": {"Proxy": "http://127.0.0.1:1/share"}}},
                                                        FAKE_TAILNET + ":8443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:{port}/share"}}}}}},
    "not served": {"state": "Running", "serve": {"Web": {FAKE_TAILNET + ":443": {"Handlers": {"/distill/share": {"Proxy": "http://127.0.0.1:1/share"}}}}}},
    "stopped": {"state": "Stopped", "serve": {}},
    "failing": {"fail": True},
}


def tailscale_scenario(tools: Path, name: str):
    (tools / "scenario.json").write_text(json.dumps(TAILSCALE_SCENARIOS[name]), encoding="utf-8")


def base_env(tools: Path, browser: str | None) -> dict:
    env = {key: value for key, value in os.environ.items() if not key.startswith("DISTILL_")}
    env["PATH"] = str(tools) + os.pathsep + env.get("PATH", "")
    env["PYTHONIOENCODING"] = "utf-8"
    if browser:
        env["DISTILL_BROWSER"] = browser
    return env


@dataclass
class Backend:
    name: str
    workspace: Path
    port: int
    process: subprocess.Popen | None = None
    token: str = ""
    values: dict = field(default_factory=dict)
    ids: dict = field(default_factory=dict)  # ids made during the run -> placeholder

    @property
    def library(self) -> Path:
        return self.workspace / "library"

    def start(self, command: list[str], env: dict, log: Path):
        env = env | {"DISTILL_CONFIG_DIR": str(self.workspace / "config"), "DISTILL_PARITY_TS_PORT": str(self.port)}
        self.log = log.open("wb")
        self.process = subprocess.Popen(command, cwd=ROOT, env=env, stdout=self.log, stderr=subprocess.STDOUT)
        deadline = time.time() + 120
        while time.time() < deadline:
            if self.process.poll() is not None:
                raise SystemExit(f"{self.name} stopped while starting; see {log}")
            try:
                if request(self.port, "GET", "/api/health")[0] == 200:
                    break
            except OSError:
                time.sleep(0.3)
        else:
            raise SystemExit(f"{self.name} did not start in 120 s; see {log}")
        home = request(self.port, "GET", "/")[2].decode("utf-8")
        token = re.search(r'<meta name="distill-token" content="([^"]+)">', home)
        if not token:
            raise SystemExit(f"{self.name}: no CSRF token in /")
        self.token = token[1]

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.kill()
            self.process.wait(timeout=30)
        if getattr(self, "log", None):
            self.log.close()


RETRIES: list[str] = []  # transport resets retried, reported as environment noise


def request(port: int, method: str, path: str, body: bytes | None = None, headers: dict | None = None, timeout: float = 150):
    """One request on its own connection. A GET reset before any response (seen with AdGuard on loopback) is tried
    again up to twice; a write is never repeated."""
    for attempt in range(3):
        try:
            return request_once(port, method, path, body, headers, timeout)
        except (ConnectionResetError, http.client.RemoteDisconnected):
            if method != "GET" or attempt == 2:
                raise
            RETRIES.append(f"{method} {path} on port {port}")
            time.sleep(0.5)


INJECTED: list[str] = []  # responses where AdGuard added its script; the script is removed and the body read whole


class Reader:
    """A plain HTTP/1.1 response reader on a socket, so bytes past Content-Length can be read too."""

    def __init__(self, sock):
        self.sock, self.buffer = sock, b""

    def fill(self):
        chunk = self.sock.recv(65536)
        if not chunk:
            raise http.client.RemoteDisconnected("closed")
        self.buffer += chunk

    def until(self, marker: bytes) -> bytes:
        while marker not in self.buffer:
            self.fill()
        head, _, self.buffer = self.buffer.partition(marker)
        return head

    def exactly(self, count: int) -> bytes:
        while len(self.buffer) < count:
            self.fill()
        data, self.buffer = self.buffer[:count], self.buffer[count:]
        return data


def request_once(port: int, method: str, path: str, body: bytes | None, headers: dict | None, timeout: float):
    """A new connection each time, closed after the body is read. "Connection: close" is not sent: on this machine
    AdGuard then holds large HTML responses from uvicorn until the client times out.

    AdGuard also puts a script into HTML responses on loopback, keeps the server's Content-Length and sends the extra
    bytes after it. When the script is found, as many bytes as it adds are read past Content-Length, so the body is the
    server's whole body once the script is removed."""
    sent = {"Host": f"127.0.0.1:{port}"} | (headers or {})
    if body is not None:
        sent["Content-Length"] = str(len(body))
    lines = [f"{method} {path} HTTP/1.1"] + [f"{name}: {value}" for name, value in sent.items()]
    with socket.create_connection(("127.0.0.1", port), timeout=timeout) as sock:
        sock.sendall(("\r\n".join(lines) + "\r\n\r\n").encode("latin-1") + (body or b""))
        reader = Reader(sock)
        head = reader.until(b"\r\n\r\n").decode("latin-1").split("\r\n")
        status = int(head[0].split()[1])
        received: dict[str, str] = {}
        for line in head[1:]:
            name, _, value = line.partition(":")
            received[name.strip().lower()] = (received[name.strip().lower()] + ", " if name.strip().lower() in received else "") + value.strip()
        if "chunked" in received.get("transfer-encoding", "").lower():
            data = b""
            while True:
                size = int(reader.until(b"\r\n").split(b";")[0], 16)
                if size == 0:
                    reader.until(b"\r\n")
                    break
                data += reader.exactly(size)
                reader.exactly(2)
        elif "content-length" in received:
            data = reader.exactly(int(received["content-length"]))
        elif method == "HEAD" or status in {204, 304}:
            data = b""
        else:
            data = reader.buffer
            try:
                while True:
                    reader.fill()
                    data = reader.buffer
            except (OSError, http.client.RemoteDisconnected):
                pass
        start = data.find(b"<script") if b"local.adguard.org" in data else -1
        while start >= 0 and b"local.adguard.org" not in data[start:data.find(b">", start)]:
            start = data.find(b"<script", start + 1)
        if start >= 0 and "content-length" in received:
            tag = data.find(b"</script>", start) + len(b"</script>") - start
            while len(reader.buffer) < tag:
                reader.fill()
            sock.settimeout(0.2)  # any whitespace AdGuard adds after its tag is already on its way
            try:
                while True:
                    reader.fill()
            except (OSError, http.client.RemoteDisconnected):
                pass
            extra = reader.buffer  # what AdGuard sent past Content-Length
            whole = data + extra
            added = whole[start:start + len(extra)]
            if not (added.startswith(b"<script") and added.rstrip().endswith(b"</script>")):
                raise RuntimeError(f"AdGuard changed {method} {path} in a way this reader does not undo")
            data = whole[:start] + whole[start + len(extra):]
            INJECTED.append(f"{method} {path}")
        return status, received, data


# ---------------------------------------------------------------------------------------------------------------------
# Requests


@dataclass
class Step:
    method: str
    path: str  # formatted with the backend's values
    json: object = None
    form: list | None = None  # [(name, value) | (name, filename, bytes)]
    token: bool = True
    headers: dict | None = None
    kind: str = "auto"  # auto | pdf | png | zip | backup
    capture: Callable | None = None
    accept: tuple = ()  # accepted deltas that apply here
    route: str = ""
    note: str = ""
    action: Callable | None = None  # LOCAL steps: action(backend) changes files on disk, no request is sent


def multipart(fields: list) -> tuple[bytes, str]:
    boundary = "distillparity7d1f"
    parts = []
    for item in fields:
        if len(item) == 3:
            name, filename, data = item
            head = f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"; filename="{filename}"\r\nContent-Type: application/octet-stream\r\n\r\n'
            parts.append(head.encode() + data + b"\r\n")
        else:
            name, value = item
            parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode())
    return b"".join(parts) + f"--{boundary}--\r\n".encode(), f"multipart/form-data; boundary={boundary}"


def fill(value, values: dict):
    if isinstance(value, str):
        return re.sub(r"\{(\w+)\}", lambda found: str(values[found[1]]) if found[1] in values else found[0], value)
    if isinstance(value, list):
        return [fill(item, values) for item in value]
    if isinstance(value, tuple):
        return tuple(fill(item, values) for item in value)
    if isinstance(value, dict):
        return {key: fill(item, values) for key, item in value.items()}
    return value


def send(backend: Backend, step: Step):
    if step.action:
        step.action(backend)
        return 200, {"content-type": "text/plain"}, b"local step"
    values = backend.values
    path = fill(step.path, values)
    headers = dict(fill(step.headers or {}, values | {"port": backend.port}))
    body = None
    if step.json is not None:
        body = json.dumps(fill(step.json, values)).encode("utf-8")
        headers.setdefault("Content-Type", "application/json")
    elif step.form is not None:
        body, kind = multipart([(item[0], fill(item[1], values), *item[2:]) for item in step.form])
        headers["Content-Type"] = kind
    elif step.method not in {"GET", "HEAD", "DELETE"}:
        body = b""
    if step.token and step.method not in {"GET", "HEAD", "OPTIONS"}:
        headers.setdefault("x-distill", backend.token)
    return request(backend.port, step.method, path, body, headers)


# ---------------------------------------------------------------------------------------------------------------------
# Normalising and comparing


def path_forms(path: Path) -> list[str]:
    text = str(path)
    return sorted({text, text.replace("\\", "/"), text.replace("\\", "\\\\"), Path(text).as_uri()}, key=len, reverse=True)


def normalise_text(text: str, backend: Backend, known: set[str]) -> str:
    text = ADGUARD.sub("", text)  # A9
    for form in path_forms(backend.workspace):
        text = re.sub(re.escape(form), "<ws>", text, flags=re.I)
    if backend.token:
        text = text.replace(backend.token, "<token>")
    text = text.replace(f"127.0.0.1:{backend.port}", "127.0.0.1:<port>").replace(f"localhost:{backend.port}", "localhost:<port>")

    def fresh(match):
        value = match.group(0)
        if value in known:
            return value
        return backend.ids.setdefault(value, f"<new-{len(backend.ids) + 1}>")

    text = ID.sub(fresh, text)
    text = BACKUP_NAME.sub("distill-<stamp>.zip", text)
    return STAMP.sub(lambda match: "<ts:" + re.sub(r"\d", "d", match.group(0)) + ">", text)


def walk(value, change):
    if isinstance(value, dict):
        return {change(key): walk(item, change) for key, item in value.items()}
    if isinstance(value, list):
        return [walk(item, change) for item in value]
    if isinstance(value, str):
        return change(value)
    return value


def accepted(value, deltas: tuple, applied: list):
    """Normalise the accepted deltas named on a step."""
    if not isinstance(value, dict):
        return value
    value = json.loads(json.dumps(value))
    if "A3" in deltas:
        for holder in (value, value.get("storage")):
            if isinstance(holder, dict) and isinstance(holder.get("size_bytes"), int):
                holder["size_bytes"] = "<size A3>"
                applied.append("A3")
    if "A4" in deltas and isinstance(value.get("tools"), dict) and "local-whisper" in value["tools"]:
        value["tools"]["local-whisper"] = "<A4>"
        applied.append("A4")
    if "A8" in deltas and isinstance(value.get("qr"), str):
        value["qr"] = "<qr A8>" if value["qr"].startswith("data:image/svg+xml") else value["qr"]
        applied.append("A8")
    return value


# Differences found by this harness that are not in A1-A10 and look harmless. They are normalised only where named,
# shown in the "deltas" column, and listed for the lead to accept or reject (docs/changes/rust-port.md, T3).
PROPOSED = {
    "P1": "Deck records: Python writes lecture.json/knowledge.json/edit-history.json in text mode (CRLF on Windows), Rust "
          "writes LF. The version (first 16 hex of SHA-256 over the raw bytes) and edit-history head therefore differ; the "
          "records are equal once line endings are ignored (checked below), and each app hashes its own files.",
    "P2": "GET /api/health: with no worker started, Python says worker 'external', Rust says 'stopped'. The UI does not read it.",
    "P3": "Static files: Starlette adds '; charset=utf-8' to text/javascript and answers a missing file with JSON "
          "{'detail': 'Not Found'}; tower-http ServeDir sends no charset and an empty 404.",
    "P4": "Local transcription: the Rust engine transcribes on this computer with Qwen3-ASR (brief section 8.1), Python with "
          "Local Whisper, so a local audio approval names a different model, quota text and progress message.",
    "P5": "A 500 from Python's ServerErrorMiddleware skips the app middleware (no nosniff/no-referrer/no-store/CSP headers); "
          "Rust's 500 keeps them (and AdGuard rewrites the CSP it sees). Both return 500 for an import of JSON with "
          "'snippets' that is not a list: a shared defect of the Python reference, ported as is.",
    "P6": "HTML line endings. Python reads its templates and index.html with universal newlines (LF in memory) and writes "
          "saved pages in text mode (all CRLF on Windows); Rust embeds the assets as checked out (CRLF here, core.autocrlf) "
          "and writes bytes as they are (CRLF from assets, LF from code). Browsers turn CRLF into LF while parsing HTML "
          "(HTML standard, preprocessing the input stream), so pages read the same; bodies are compared with LF.",
    "S1": "Refusals by the local guard (foreign Host or Origin, missing token, body too large): Python's guard answers "
          "without the security headers; Rust adds nosniff/no-referrer/no-store/CSP to them too (T2, accepted by the lead).",
}
GUARD_REFUSALS = {
    "This app accepts local requests only.",
    "Refresh the app and try again.",
    "This request came from a different site.",
}
LOCAL_ASR = {
    "Audio is saved locally. Approve transcribing it on this computer with Local Whisper.",
    "Audio is saved locally. Approve transcribing it on this computer with Qwen3-ASR.",
    "Free. Runs on this computer's processor; the audio is not uploaded. Takes roughly a third of the audio's length.",
    "Free. Runs on this computer's processor with Qwen3-ASR; the audio is not uploaded. Takes a few minutes for each hour of audio.",
}


def proposed(value, applied: list):
    """P1, P2 and P4 in a JSON value, wherever they appear."""
    if isinstance(value, dict):
        out = {}
        for key, item in value.items():
            if key in {"version", "head"} and isinstance(item, str) and re.fullmatch(r"[0-9a-f]{16}", item):
                out[key] = "<version P1>"
                applied.append("P1")
            elif key == "worker" and item in {"external", "stopped"}:
                out[key] = "<P2>"
                applied.append("P2")
            elif isinstance(item, str) and item in LOCAL_ASR:
                out[key] = "<local transcription P4>"
                applied.append("P4")
            elif key == "approval" and isinstance(item, dict) and item.get("provider") == "local" and item.get("model") in {"large-v3-turbo", "qwen3-asr-1.7b"}:
                out[key] = proposed(dict(item, model="<local model P4>"), applied)
                applied.append("P4")
            else:
                out[key] = proposed(item, applied)
        return out
    if isinstance(value, list):
        return [proposed(item, applied) for item in value]
    return value


def png_size(data: bytes):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return struct.unpack(">II", data[16:24])


def pdf_pages(data: bytes):
    counts = [int(found) for found in re.findall(rb"/Type\s*/Pages\b[^>]*?/Count\s+(\d+)", data, re.S)]
    counts += [int(found) for found in re.findall(rb"/Count\s+(\d+)[^>]*?/Type\s*/Pages\b", data, re.S)]
    return max(counts) if counts else len(re.findall(rb"/Type\s*/Page\b", data))


def summarise_binary(kind: str, data: bytes):
    if kind == "pdf":
        return {"pdf": data[:5] == b"%PDF-", "pages": pdf_pages(data)}
    if kind == "png":
        return {"png_size": png_size(data)}
    if kind in {"zip", "backup"}:
        archive = zipfile.ZipFile(io.BytesIO(data))
        names = archive.namelist()
        if kind == "backup":
            return {"entries": sorted(names)}
        return {"entries": names, "sizes": [png_size(archive.read(name)) for name in names]}
    return {"sha256": hashlib.sha256(data).hexdigest()}


def view(step: Step, backend: Backend, status: int, headers: dict, data: bytes, known: set[str], applied: list):
    """What is compared: the status, selected headers, and the body as JSON, text or a binary summary."""
    shown_headers = {}
    for name in HEADERS:
        if name in headers:
            value = headers[name]
            if name == "content-type":
                value = value.replace(" ", "").lower()
            shown_headers[name] = normalise_text(value, backend, known)
    content_type = headers.get("content-type", "")
    kind = step.kind
    if kind == "auto" and status == 200:
        kind = {"application/pdf": "pdf", "image/png": "png", "application/zip": "zip"}.get(content_type.split(";")[0].strip(), "auto")
    if kind != "auto" and status == 200:
        body = walk(summarise_binary(kind, data), lambda text: normalise_text(text, backend, known))
        if kind == "backup":
            body["entries"] = sorted(body["entries"])
    elif "json" in content_type:
        try:
            body = json.loads(data.decode("utf-8"))
        except ValueError:
            body = data.decode("utf-8", "replace")
        body = walk(body, lambda text: normalise_text(text, backend, known))
        body = proposed(accepted(body, step.accept, applied), applied)
    else:
        body = normalise_text(data.decode("utf-8", "replace"), backend, known)
        body, count = re.subn(r'(<meta name="distill-version" content=")[0-9a-f]{16}(">)', r"\1<version P1>\2", body)
        if count:
            applied.append("P1")
        if "\r\n" in body and "html" in content_type:
            body = body.replace("\r\n", "\n")
            applied.append("P6")
    if "P3" in step.accept and step.path.startswith("/static/"):
        if shown_headers.get("content-type", "").endswith(";charset=utf-8"):
            shown_headers["content-type"] = shown_headers["content-type"][:-len(";charset=utf-8")]
        if status == 404:
            body = "<missing static file P3>"
            shown_headers.pop("content-type", None)
        applied.append("P3")
    if status == 500:
        for name in ("x-content-type-options", "referrer-policy", "cache-control", "content-security-policy"):
            shown_headers.pop(name, None)
        applied.append("P5")
    if status in (403, 413) and isinstance(body, dict) and body.get("detail") in GUARD_REFUSALS:
        for name in ("x-content-type-options", "referrer-policy", "cache-control", "content-security-policy"):
            shown_headers.pop(name, None)
        applied.append("S1")
    return {"status": status, "headers": shown_headers, "body": body}


def difference(left: dict, right: dict) -> str:
    lines = []
    if left["status"] != right["status"]:
        lines.append(f"status: python {left['status']} rust {right['status']}")
    for name in sorted(set(left["headers"]) | set(right["headers"])):
        if left["headers"].get(name) != right["headers"].get(name):
            lines.append(f"header {name}: python {left['headers'].get(name)!r} rust {right['headers'].get(name)!r}")
    if left["body"] != right["body"]:
        if isinstance(left["body"], str) and isinstance(right["body"], str):
            diff = list(difflib.unified_diff(split_html(left["body"]), split_html(right["body"]), "python", "rust", n=1, lineterm=""))
            lines.extend(diff[:40] or [f"body: differs in line endings only (CR LF pairs: python {left['body'].count(chr(13) + chr(10))}, rust {right['body'].count(chr(13) + chr(10))})"])
        else:
            lines.extend(json_diff(left["body"], right["body"])[:40])
    return "\n".join(lines)


def split_html(text: str) -> list[str]:
    return re.sub(r">(?=<)", ">\n", text).splitlines()


def json_diff(left, right, at="body") -> list[str]:
    if isinstance(left, dict) and isinstance(right, dict):
        out = []
        for key in list(dict.fromkeys([*left, *right])):
            if key not in left:
                out.append(f"{at}.{key}: only in rust: {json.dumps(right[key], ensure_ascii=False)[:300]}")
            elif key not in right:
                out.append(f"{at}.{key}: only in python: {json.dumps(left[key], ensure_ascii=False)[:300]}")
            else:
                out.extend(json_diff(left[key], right[key], f"{at}.{key}"))
        return out
    if isinstance(left, list) and isinstance(right, list) and len(left) == len(right):
        out = []
        for index, (a, b) in enumerate(zip(left, right)):
            out.extend(json_diff(a, b, f"{at}[{index}]"))
        return out
    if left != right:
        return [f"{at}: python {json.dumps(left, ensure_ascii=False)[:400]} | rust {json.dumps(right, ensure_ascii=False)[:400]}"]
    return []


# ---------------------------------------------------------------------------------------------------------------------
# The request sequence


def change_outside(backend: Backend, job: str):
    """Change a deck's lecture.json as another program would: the same records with one more line ending."""
    path = active_library(backend) / "jobs" / job / "lecture.json"
    path.write_bytes(path.read_bytes() + bytes([10]))


def version_from_edit(_step, body: bytes, _json):
    found = re.search(rb'<meta name="distill-version" content="([0-9a-f]{16})">', body)
    return {"version": found[1].decode()} if found else {}


def version_from_structure(_step, _body, value):
    return {"version": value["version"]} if isinstance(value, dict) and "version" in value else {}


def capture_key(name, *path):
    def capture(_step, _body, value):
        for part in path:
            if not isinstance(value, (dict, list)):
                return {}
            try:
                value = value[part]
            except (KeyError, IndexError, TypeError):
                return {}
        return {name: value} if value is not None else {}
    return capture


def sequence(places: list[str], fonts: tuple[str, str], browser: bool) -> list[Step]:
    S = Step
    steps: list[Step] = []
    add = steps.append
    edit = "/api/generations/{deck}/slides/edit"
    structure = "/api/generations/{deck}/slides/structure"

    def refresh():
        add(S("GET", edit, capture=version_from_edit, route="GET /api/generations/{id}/slides/edit"))

    def op(kind, changes=(), route_note="", **values):
        add(S("POST", structure, json={"version": "{version}", "changes": list(changes), "op": {"type": kind, **values}},
              capture=version_from_structure, route="POST /api/generations/{id}/slides/structure", note=route_note or kind))
        refresh()
        add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="after " + kind))

    # Home, health, settings, looks, library, jobs, tools.
    add(S("GET", "/", accept=("P6",), route="GET /"))
    add(S("GET", "/static/app.js", accept=("P3",), route="GET /static/*"))
    add(S("GET", "/static/missing.js", accept=("P3",), route="GET /static/*"))
    add(S("GET", "/api/health", route="GET /api/health"))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings"))
    add(S("GET", "/api/looks", route="GET /api/looks"))
    for query in ("", "?q=Coffee", "?language=en", "?language=vi", "?q=nothing-matches-this", "?q=%25"):
        add(S("GET", "/api/library" + query, route="GET /api/library"))
    add(S("GET", "/api/jobs", route="GET /api/jobs"))
    add(S("GET", "/api/jobs/{job_failed}", route="GET /api/jobs/{id}"))
    add(S("GET", "/api/jobs/" + "0" * 32, route="GET /api/jobs/{id}"))
    add(S("GET", "/api/tools/yt-dlp", route="GET /api/tools/yt-dlp"))

    # Saved pages: page, details, export.
    for name in ("saved", "page", "deck", "page2"):
        add(S("GET", "/api/generations/{%s}/page" % name, route="GET /api/generations/{id}/page"))
        add(S("GET", "/api/generations/{%s}/details" % name, route="GET /api/generations/{id}/details"))
        add(S("GET", "/api/generations/{%s}/export" % name, route="GET /api/generations/{id}/export"))
    for missing in ("0" * 32, "not-an-id"):
        add(S("GET", f"/api/generations/{missing}/page", route="GET /api/generations/{id}/page"))
        add(S("GET", f"/api/generations/{missing}/details", route="GET /api/generations/{id}/details"))
        add(S("GET", f"/api/generations/{missing}/export", route="GET /api/generations/{id}/export"))

    # Look previews.
    preview = "GET /api/looks/{look}/preview/{id}"
    add(S("GET", "/api/looks/navy/preview/{deck}", route=preview))
    add(S("GET", "/api/looks/maroon/preview/{deck}?display=%s&sans=%s" % fonts, route=preview))
    add(S("GET", "/api/looks/forest/preview/{deck}?display=&sans=", route=preview))
    add(S("GET", "/api/looks/navy/preview/{page}", route=preview))
    add(S("GET", "/api/looks/nope/preview/{deck}", route=preview))
    add(S("GET", "/api/looks/navy/preview/{deck}?display=comic", route=preview))
    add(S("GET", "/api/looks/navy/preview/" + "0" * 32, route=preview))

    # Edit page, layout options and previews for every slide.
    refresh()
    add(S("GET", "/api/generations/{page}/slides/edit", route="GET /api/generations/{id}/slides/edit"))
    add(S("GET", "/api/generations/%s/slides/edit" % ("0" * 32), route="GET /api/generations/{id}/slides/edit"))
    layouts = ("points", "steps", "compare", "columns", "table", "timeline", "pyramid", "funnel", "stats", "quote")
    for place in places:
        add(S("GET", "/api/generations/{deck}/slides/layout-options?slide=" + place, route="GET /api/generations/{id}/slides/layout-options"))
        for layout in layouts:
            add(S("GET", f"/api/generations/{{deck}}/slides/layout-preview?slide={place}&layout={layout}", route="GET /api/generations/{id}/slides/layout-preview"))
    for query in ("slide=x", "slide=9.9", "slide=0.0.0", "", "slide=123.1"):
        add(S("GET", "/api/generations/{deck}/slides/layout-options?" + query, route="GET /api/generations/{id}/slides/layout-options"))
    add(S("GET", "/api/generations/{page}/slides/layout-options?slide=0.0", route="GET /api/generations/{id}/slides/layout-options"))
    for query in ("slide=9.9&layout=points", "slide=0.0&layout=bogus", "slide=0.0", "layout=points"):
        add(S("GET", "/api/generations/{deck}/slides/layout-preview?" + query, route="GET /api/generations/{id}/slides/layout-preview"))
    add(S("GET", "/api/generations/{page}/slides/layout-preview?slide=0.0&layout=points", route="GET /api/generations/{id}/slides/layout-preview"))

    # Text saves: refused without the token, on a page, stale, invalid; then saved.
    save = "PUT /api/generations/{id}/slides"
    body = {"version": "{version}", "changes": [{"field": "parts.0.slides.0.points.1", "text": "A second, different idea."}]}
    add(S("PUT", "/api/generations/{deck}/slides", json=body, token=False, route=save, note="no token"))
    add(S("PUT", "/api/generations/{page}/slides", json=body, route=save, note="not a deck"))
    add(S("PUT", "/api/generations/%s/slides" % ("0" * 32), json=body, route=save, note="missing"))
    add(S("PUT", "/api/generations/{deck}/slides", json=body, route=save, note="saved"))
    add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="after save"))
    add(S("GET", "/api/generations/{deck}/export", route="GET /api/generations/{id}/export", note="after save"))
    add(S("PUT", "/api/generations/{deck}/slides", json=body, route=save, note="stale version"))
    refresh()
    for note, changes in (
            ("empty", [{"field": "title", "text": " "}]),
            ("too long", [{"field": "parts.0.slides.0.title", "text": "x" * 141}]),
            ("not editable", [{"field": "parts.0.slides.0.unit_ids.0", "text": "x"}]),
            ("gone", [{"field": "parts.0.slides.40.title", "text": "Gone"}]),
            ("overlapping spans", [{"field": "parts.0.slides.0.points.0", "span": "0:5", "text": "a"}, {"field": "parts.0.slides.0.points.0", "span": "3:8", "text": "b"}]),
            ("span past the end", [{"field": "title", "span": "400:401", "text": "x"}]),
            ("objective too long", [{"field": "objectives.0", "text": "y" * 241}]),
            ("chapter missing", [{"field": "chapters.40.title", "text": "x"}])):
        add(S("PUT", "/api/generations/{deck}/slides", json={"version": "{version}", "changes": changes}, route=save, note=note))
    for note, raw in (("bad version", {"version": "xyz", "changes": [{"field": "title", "text": "x"}]}),
                      ("no changes", {"version": "{version}", "changes": []}),
                      ("extra key", {"version": "{version}", "changes": [{"field": "title", "text": "x"}], "extra": 1}),
                      ("bad span", {"version": "{version}", "changes": [{"field": "title", "span": "1-2", "text": "x"}]}),
                      ("text too long", {"version": "{version}", "changes": [{"field": "title", "text": "z" * 4001}]}),
                      ("field missing", {"version": "{version}", "changes": [{"text": "x"}]}),
                      ("not a list", {"version": "{version}", "changes": "title"})):
        add(S("PUT", "/api/generations/{deck}/slides", json=raw, route=save, note=note))
    add(S("PUT", "/api/generations/{deck}/slides", json={"version": "{version}", "changes": [
        {"field": "title", "text": "  Rang   và chiết  "},
        {"field": "parts.0.slides.0.title", "text": "Ba bước"},
        {"field": "parts.0.slides.0.notes", "text": "Mở đầu.\n\n  Kết thúc. "},
        {"field": "chapters.0.title", "text": "Phần một"},
        {"field": "objectives.0", "text": "Giải thích nhiệt độ."},
        {"field": "takeaways.1", "text": "Đo lường cẩn thận."}]}, route=save, note="several fields"))
    refresh()
    add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="after several"))

    # Structure edits, each followed by the edit page and the deck.
    add(S("POST", structure, json={"version": "{version}", "op": {"type": "hide", "slide": [0, 0]}}, token=False,
          route="POST /api/generations/{id}/slides/structure", note="no token"))
    add(S("POST", "/api/generations/{page}/slides/structure", json={"version": "{version}", "op": {"type": "hide", "slide": [0, 0]}},
          route="POST /api/generations/{id}/slides/structure", note="not a deck"))
    op("hide", slide=[0, 1])
    op("show", slide=[0, 1])
    op("duplicate", slide=[0, 0])
    op("delete", slide=[0, 1])
    op("move", slide=[0, 0], to=[0, 1])
    op("move", slide=[0, 1], to=[1, 0], route_note="move across parts")
    op("add", part=1, index=1)
    op("add", part=0, route_note="add at the end")
    op("layout", slide=[0, 0], layout="timeline")
    op("layout", slide=[0, 0], layout="columns")
    op("hide", changes=[{"field": "parts.0.slides.0.title", "text": "Mới"}], slide=[1, 0], route_note="hide with a text change")
    op("undo")
    op("undo")
    op("redo")
    for note, raw in (("teleport", {"type": "teleport"}),
                      ("move without to", {"type": "move", "slide": [0, 0]}),
                      ("add without part", {"type": "add"}),
                      ("layout without layout", {"type": "layout", "slide": [0, 0]}),
                      ("layout unknown", {"type": "layout", "slide": [0, 0], "layout": "spiral"}),
                      ("slide out of range", {"type": "hide", "slide": [0, 120]}),
                      ("slide of three", {"type": "hide", "slide": [0, 1, 2]}),
                      ("slide gone", {"type": "hide", "slide": [0, 40]}),
                      ("part gone", {"type": "move", "slide": [0, 0], "to": [5, 0]}),
                      ("stats unavailable", {"type": "layout", "slide": [0, 0], "layout": "stats"}),
                      ("extra key", {"type": "hide", "slide": [0, 0], "colour": "red"})):
        add(S("POST", structure, json={"version": "{version}", "op": raw}, route="POST /api/generations/{id}/slides/structure", note=note))
    add(S("POST", structure, json={"version": "0" * 16, "op": {"type": "hide", "slide": [0, 0]}}, route="POST /api/generations/{id}/slides/structure", note="stale"))
    add(S("POST", structure, json={"version": "{version}", "changes": [{"field": "title", "text": " "}], "op": {"type": "hide", "slide": [0, 0]}},
          route="POST /api/generations/{id}/slides/structure", note="bad text change"))
    for _ in range(14):
        add(S("POST", structure, json={"version": "{version}", "op": {"type": "undo"}}, capture=version_from_structure,
              route="POST /api/generations/{id}/slides/structure", note="undo until empty"))
    refresh()
    add(S("POST", structure, json={"version": "{version}", "op": {"type": "redo"}}, capture=version_from_structure,
          route="POST /api/generations/{id}/slides/structure", note="redo after undoing all"))
    refresh()
    for place in places[:3]:
        add(S("GET", "/api/generations/{deck}/slides/layout-options?slide=" + place, route="GET /api/generations/{id}/slides/layout-options", note="after edits"))

    # The deck of the Python deck tests: each behaviour test_deck_edits.py and test_deck_structure.py assert, with the
    # Python app as the oracle for the Rust answer.
    roast_edit, roast_structure = "/api/generations/{roast}/slides/edit", "/api/generations/{roast}/slides/structure"
    edit_route, structure_route = "GET /api/generations/{id}/slides/edit", "POST /api/generations/{id}/slides/structure"

    def roast_refresh(note=""):
        add(S("GET", roast_edit, capture=lambda _s, body, _v: {k.replace("version", "rversion"): v for k, v in version_from_edit(_s, body, _v).items()},
              route=edit_route, note="python-test deck " + note))

    def roast_op(kind, changes=(), note="", **values):
        add(S("POST", roast_structure, json={"version": "{rversion}", "changes": list(changes), "op": {"type": kind, **values}},
              capture=lambda _s, _b, value: {"rversion": value["version"]} if isinstance(value, dict) and "version" in value else {},
              route=structure_route, note=f"python-test deck {note or kind}"))
        roast_refresh(f"after {note or kind}")

    roast_refresh()
    add(S("GET", "/api/generations/{roast}/page", route="GET /api/generations/{id}/page", note="python-test deck"))
    for place in ("0.0", "0.1", "0.2", "1.0", "1.1"):
        add(S("GET", "/api/generations/{roast}/slides/layout-options?slide=" + place, route="GET /api/generations/{id}/slides/layout-options", note="python-test deck"))
        for layout in layouts:
            add(S("GET", f"/api/generations/{{roast}}/slides/layout-preview?slide={place}&layout={layout}", route="GET /api/generations/{id}/slides/layout-preview", note="python-test deck"))
    add(S("POST", "/api/generations/{roast}/share", accept=("A8",), route="POST /api/generations/{id}/share", note="python-test deck, before edits"))
    for note, changes in (
            ("empty point", [{"field": "parts.0.slides.0.points.0", "span": "", "text": "   "}]),
            ("title 141", [{"field": "parts.0.slides.0.title", "span": "", "text": "x" * 141}]),
            ("figure not stated", [{"field": "parts.1.slides.0.entries.0.label", "span": "0:2", "text": "40"}]),
            ("unit ids", [{"field": "parts.0.slides.0.unit_ids.0", "span": "", "text": "maillard"}]),
            ("slide gone", [{"field": "parts.0.slides.9.title", "span": "", "text": "Gone"}]),
            ("span past the end", [{"field": "title", "span": "40:41", "text": "x"}])):
        add(S("PUT", "/api/generations/{roast}/slides", json={"version": "{rversion}", "changes": changes}, route=save, note="python-test deck " + note))
    add(S("PUT", "/api/generations/{roast}/slides", json={"version": "{rversion}", "changes": [
        {"field": "parts.0.slides.1.title", "span": "", "text": "  Ba   bước  "},
        {"field": "parts.1.slides.0.entries.1.label", "span": "3:7", "text": "s"},
        {"field": "parts.0.slides.0.notes", "span": "", "text": "Mở đầu.\n\n  Kết thúc. "},
        {"field": "parts.0.slides.0.points.0", "span": "0:3", "text": "Charge"},
        {"field": "chapters.1.title", "span": "", "text": "Pha espresso"}]}, route=save, note="python-test deck, pieces and notes"))
    add(S("PUT", "/api/generations/{roast}/slides", json={"version": "{rversion}", "changes": [{"field": "title", "text": "Khác"}]}, route=save, note="python-test deck, stale"))
    roast_refresh("after save")
    add(S("PUT", "/api/generations/{roast}/slides", json={"version": "{rversion}", "changes": [{"field": "title", "span": "", "text": "Một tên khác hẳn"}]},
          route=save, note="python-test deck, renamed (layout seed, shared copy follows)"))
    add(S("GET", "/share/{roast}", route="GET /share/{id}", note="python-test deck after rename"))
    roast_refresh("after rename")
    add(S("GET", "/api/generations/{roast}/page", route="GET /api/generations/{id}/page", note="python-test deck after rename"))
    roast_op("hide", slide=[0, 1])
    roast_op("show", slide=[0, 1])
    roast_op("duplicate", slide=[0, 0])
    roast_op("delete", slide=[0, 1])
    roast_op("add", part=1, index=1)
    roast_op("delete", slide=[1, 1], note="delete the added slide")
    roast_op("hide", changes=[{"field": "parts.0.slides.0.title", "span": "", "text": "Mới"}], slide=[0, 2], note="hide with a text change")
    for note, raw in (("empty change", {"changes": [{"field": "parts.0.slides.0.title", "span": "", "text": " "}], "op": {"type": "delete", "slide": [0, 1]}}),
                      ("slide gone", {"op": {"type": "delete", "slide": [0, 9]}}),
                      ("move to part 5", {"op": {"type": "move", "slide": [0, 0], "to": [5, 0]}}),
                      ("move to place 9", {"op": {"type": "move", "slide": [0, 0], "to": [1, 9]}}),
                      ("move from part 7", {"op": {"type": "move", "slide": [7, 0], "to": [0, 0]}})):
        add(S("POST", roast_structure, json={"version": "{rversion}", **raw}, route=structure_route, note="python-test deck " + note))
    roast_op("move", slide=[0, 0], to=[0, 2])
    roast_op("move", slide=[0, 2], to=[1, 1], note="move across parts")
    roast_op("layout", slide=[0, 0], layout="timeline")
    roast_op("layout", slide=[0, 0], layout="compare")
    add(S("POST", roast_structure, json={"version": "{rversion}", "op": {"type": "layout", "slide": [1, 0], "layout": "pyramid"}}, route=structure_route, note="python-test deck stats to pyramid"))
    roast_op("layout", slide=[1, 0], layout="points", note="stats to points")
    roast_op("layout", slide=[1, 0], layout="stats", note="points back to stats")
    # A part keeps one to six slides.
    roast_op("delete", slide=[1, 0], note="part 1 down to one")
    for _ in range(3):
        roast_op("delete", slide=[1, 0], note="down to the last slide of a part, then refused")
    for _ in range(4):
        roast_op("add", part=0, note="add to part 0")
    roast_op("duplicate", slide=[0, 0], note="duplicate in a full part")
    roast_op("move", slide=[1, 0], to=[0, 0], note="move into a full part")
    # History keeps twenty steps; undo and redo restore the plan and part titles.
    for step in range(23):
        roast_op("hide" if step % 2 == 0 else "show", slide=[0, 0], note=f"toggle {step + 1}")
    for _ in range(21):
        roast_op("undo", note="undo to the limit")
    roast_op("redo")
    roast_op("hide", slide=[0, 1], note="a new step ends redo")
    roast_op("redo", note="redo after a new step")
    # test_history_keeps_twenty_steps_and_is_dropped_when_the_deck_is_made_again: records changed outside the editor.
    add(S("LOCAL", "", action=lambda backend: change_outside(backend, backend.values["roast_job"]), route="local setup",
          note="python-test deck: lecture.json changed outside the editor"))
    roast_refresh("after an outside change")
    add(S("POST", roast_structure, json={"version": "{rversion}", "op": {"type": "undo"}}, route=structure_route,
          note="python-test deck: undo after an outside change"))

    # Export, with a hidden slide left out (needs Edge or Chrome).
    op("hide", slide=[0, 1], route_note="hide before export")
    export = "GET /api/generations/{id}/slides/export"
    if browser:
        add(S("GET", "/api/generations/{deck}/slides/export?format=pdf", kind="pdf", route=export, note="pdf all"))
        add(S("GET", "/api/generations/{deck}/slides/export?format=pdf&slide=2&theme=dark", kind="pdf", route=export, note="pdf one"))
        add(S("GET", "/api/generations/{deck}/slides/export?format=png&slide=3&scale=2", kind="png", route=export, note="png one"))
        add(S("GET", "/api/generations/{deck}/slides/export?format=png&slide=all", kind="zip", route=export, note="png all"))
        add(S("GET", "/api/generations/{roast}/slides/export?format=pdf", kind="pdf", route=export, note="python-test deck pdf, hidden slide left out"))
        add(S("GET", "/api/generations/{roast}/slides/export?format=png&slide=all&scale=1", kind="zip", route=export, note="python-test deck png all, hidden slide left out"))
    for query in ("format=png&slide=99", "format=gif", "format=png&scale=4", "format=png&scale=0", "slide=1", "format=pdf&slide=x", "format=pdf&theme=blue"):
        add(S("GET", "/api/generations/{deck}/slides/export?" + query, route=export, note=query))
    add(S("GET", "/api/generations/{page}/slides/export?format=pdf", route=export, note="not a deck"))
    add(S("GET", "/api/generations/%s/slides/export?format=pdf" % ("0" * 32), route=export, note="missing"))

    # Share to a phone.
    share = "POST /api/generations/{id}/share"
    add(S("GET", "/share/{deck}", route="GET /share/{id}", note="not shared yet"))
    add(S("POST", "/api/generations/{deck}/share", token=False, route=share, note="no token"))
    add(S("POST", "/api/generations/{deck}/share", accept=("A8",), route=share))
    add(S("POST", "/api/generations/{page}/share", route=share, note="not a deck"))
    add(S("POST", "/api/generations/%s/share" % ("0" * 32), route=share, note="missing"))
    add(S("GET", "/share/{deck}", route="GET /share/{id}"))
    add(S("GET", "/share/{deck}", headers={"Host": FAKE_TAILNET}, route="GET /share/{id}", note="tailnet host"))
    add(S("GET", "/share/not-an-id", route="GET /share/{id}"))
    add(S("GET", "/share/{page}", route="GET /share/{id}"))
    add(S("GET", "/share/" + "0" * 32, route="GET /share/{id}"))
    add(S("GET", "/api/generations/{deck}/share/download", route="GET /api/generations/{id}/share/download"))
    add(S("GET", "/api/generations/{page}/share/download", route="GET /api/generations/{id}/share/download", note="not a deck"))
    for scenario in ("port 8443", "not served", "stopped", "failing", "served"):
        add(S("LOCAL", "", action=lambda backend, scenario=scenario: tailscale_scenario(backend.workspace.parent / "tools", scenario),
              route="local setup", note="tailscale: " + scenario))
        add(S("POST", "/api/generations/{deck}/share", accept=("A8",), route=share, note="tailscale " + scenario))
    for path in ("/", "/api/library", "/api/generations/{deck}/page", "/api/generations/{deck}/slides/edit"):
        add(S("GET", path, headers={"Host": FAKE_TAILNET}, route="local boundary", note="tailnet host " + path))
    op("show", slide=[0, 1], route_note="show after share")
    add(S("GET", "/share/{deck}", route="GET /share/{id}", note="phone copy follows an edit"))

    # Local boundary (owned by T2; compared here only as API behaviour).
    add(S("GET", "/api/settings", headers={"Host": FAKE_TAILNET}, route="local boundary", note="foreign host"))
    add(S("GET", "/api/generations/{deck}/share/download", headers={"Host": FAKE_TAILNET}, route="local boundary", note="foreign host download"))
    add(S("POST", "/share/{deck}", headers={"Host": FAKE_TAILNET}, route="local boundary", note="post to share"))
    add(S("PUT", "/api/settings", json={"language": "en"}, headers={"Origin": "http://evil.example"}, route="local boundary", note="foreign origin"))
    add(S("PUT", "/api/settings", json={"language": "en"}, headers={"x-distill": "wrong"}, route="local boundary", note="wrong token"))

    # Looks: save, applied to the deck, previewed and shared; reset.
    looks = "PUT /api/looks/{look}"
    add(S("PUT", "/api/looks/navy", json={"light": {"accent": "#123456", "surface": "#fafafa"}, "dark": {"accent": "#abcdef"}, "display": fonts[0], "sans": fonts[1]}, route=looks))
    add(S("GET", "/api/looks", route="GET /api/looks", note="after save"))
    add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="custom look"))
    add(S("GET", "/api/generations/{deck}/export", route="GET /api/generations/{id}/export", note="custom look"))
    add(S("GET", "/api/looks/navy/preview/{deck}", route=preview, note="custom look"))
    refresh()
    add(S("GET", "/api/generations/{deck}/slides/layout-preview?slide=0.0&layout=points", route="GET /api/generations/{id}/slides/layout-preview", note="custom look"))
    add(S("POST", "/api/generations/{deck}/share", accept=("A8",), route=share, note="custom look"))
    add(S("GET", "/share/{deck}", route="GET /share/{id}", note="custom look"))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="custom look swatches"))
    for note, raw in (("bad colour", {"light": {"accent": "blue"}}), ("unknown token", {"light": {"glow": "#123456"}}),
                      ("unknown font", {"display": "comic"}), ("extra key", {"shadow": True}), ("empty", {})):
        add(S("PUT", "/api/looks/navy", json=raw, route=looks, note=note))
    add(S("PUT", "/api/looks/nope", json={"light": {"accent": "#123456"}}, route=looks, note="unknown look"))
    add(S("DELETE", "/api/looks/navy", route="DELETE /api/looks/{look}"))
    add(S("DELETE", "/api/looks/nope", route="DELETE /api/looks/{look}"))
    add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="after reset"))

    # Settings.
    settings = "PUT /api/settings"
    for note, raw in (("language", {"language": "en"}), ("output language", {"output_language": "vi"}),
                      ("several", {"knowledge_level": "advanced", "learning_goal": "Hiểu rang.", "output_format": "lecture", "slide_theme": "slate"}),
                      ("unknown provider", {"provider": "nope"}), ("bad level", {"knowledge_level": "expert"}), ("extra key", {"bogus": 1}),
                      ("reserved connection", {"api_connections": {"groq": {"name": "x"}}}), ("bad soniox model", {"soniox_model": "whisper"}),
                      ("transcription", {"transcription_providers": {"meeting": "local"}}), ("not an object", ["language"])):
        add(S("PUT", "/api/settings", json=raw, route=settings, note=note))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="after settings"))

    # Credentials (in memory on both sides) and API connections, with fake keys.
    credentials = "PUT/DELETE /api/credentials/{provider}"
    add(S("PUT", "/api/credentials/groq", json={"key": "fake-test-key-123"}, route=credentials))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="after key"))
    add(S("DELETE", "/api/credentials/groq", route=credentials))
    add(S("DELETE", "/api/credentials/groq", route=credentials, note="again"))
    add(S("PUT", "/api/credentials/unknownx", json={"key": "fake"}, route=credentials, note="unknown"))
    add(S("PUT", "/api/credentials/groq", json={"key": ""}, route=credentials, note="empty key"))
    add(S("PUT", "/api/credentials/Bad!", json={"key": "fake"}, route=credentials, note="bad name"))
    add(S("PUT", "/api/credentials/groq", json={"key": "x", "more": 1}, route=credentials, note="extra key"))
    connections = "POST/PUT/DELETE /api/connections"
    connection = {"name": "Local test", "endpoint": "https://api.example.com/v1/", "model": "test-model", "api_key": "fake-connection-key"}
    add(S("POST", "/api/connections", json=connection, capture=capture_key("connection", "id"), route=connections))
    add(S("PUT", "/api/connections/{connection}", json=connection | {"name": "Renamed", "api_key": "", "protocol": "anthropic", "json_mode": False}, route=connections, note="edit"))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="with a connection"))
    add(S("PUT", "/api/settings", json={"provider": "{connection}"}, route=settings, note="connection as default"))
    add(S("POST", "/api/jobs", json={"url": "https://youtu.be/aaaaaaaaaaa", "preferences": {"provider": "{connection}"}}, route="POST /api/jobs", note="paid without approval"))
    add(S("PUT", "/api/credentials/{connection}", json={"key": "fake-again"}, route=credentials, note="connection key"))
    add(S("DELETE", "/api/connections/{connection}", route=connections, note="delete"))
    add(S("DELETE", "/api/connections/{connection}", route=connections, note="delete again"))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="after delete"))
    for note, raw in (("http remote", connection | {"endpoint": "http://api.example.com/v1"}), ("ftp", connection | {"endpoint": "ftp://x"}),
                      ("blank name", connection | {"name": "  "}), ("missing model", {k: v for k, v in connection.items() if k != "model"}),
                      ("bad protocol", connection | {"protocol": "grpc"}), ("extra", connection | {"colour": 1}), ("query", connection | {"endpoint": "https://a.example/v1?x=1"})):
        add(S("POST", "/api/connections", json=raw, route=connections, note=note))
    add(S("PUT", "/api/connections/api_missing", json=connection, route=connections, note="unknown"))
    add(S("PUT", "/api/connections/Bad!", json=connection, route=connections, note="bad id"))

    # Jobs.
    jobs = "POST /api/jobs"
    add(S("PUT", "/api/settings", json={"provider": "codex", "output_format": "page", "language": "vi"}, route=settings, note="back to defaults"))
    add(S("POST", "/api/jobs", json={"url": "https://www.youtube.com/watch?v=L_Guz73e6fw"}, route=jobs, note="existing"))
    add(S("POST", "/api/jobs", json={"url": "https://www.youtube.com/watch?v=L_Guz73e6fw", "regenerate": True,
                                     "preferences": {"output_format": "lecture", "slide_theme": "slate", "language": "en"}},
          capture=capture_key("job_new", "job", "id"), route=jobs, note="regenerate"))
    add(S("GET", "/api/jobs/{job_new}", route="GET /api/jobs/{id}"))
    add(S("POST", "/api/jobs", json={"url": "https://youtu.be/abcdefghijk?t=5"}, capture=capture_key("job_short", "job", "id"), route=jobs, note="short link"))
    for note, raw in (("not a url", {"url": "not a url"}), ("empty", {"url": ""}), ("other site", {"url": "https://vimeo.com/123"}),
                      ("paid provider", {"url": "https://youtu.be/bbbbbbbbbbb", "preferences": {"provider": "deepseek"}}),
                      ("unknown provider", {"url": "https://youtu.be/bbbbbbbbbbb", "preferences": {"provider": "nope"}}),
                      ("bad preferences", {"url": "https://youtu.be/bbbbbbbbbbb", "preferences": {"language": "fr"}}),
                      ("extra key", {"url": "https://youtu.be/bbbbbbbbbbb", "colour": 1})):
        add(S("POST", "/api/jobs", json=raw, route=jobs, note=note))
    add(S("POST", "/api/jobs/{job_new}/cancel", route="POST /api/jobs/{id}/cancel"))
    add(S("POST", "/api/jobs/{job_new}/cancel", route="POST /api/jobs/{id}/cancel", note="again"))
    add(S("POST", "/api/jobs/%s/cancel" % ("0" * 32), route="POST /api/jobs/{id}/cancel", note="missing"))
    add(S("POST", "/api/jobs/{job_new}/retry", json={}, route="POST /api/jobs/{id}/retry"))
    add(S("POST", "/api/jobs/{job_new}/retry", json={}, route="POST /api/jobs/{id}/retry", note="already queued"))
    add(S("POST", "/api/jobs/{job_new}/cancel", route="POST /api/jobs/{id}/cancel", note="after retry"))
    add(S("POST", "/api/jobs/{job_short}/cancel", route="POST /api/jobs/{id}/cancel", note="short link"))
    add(S("POST", "/api/jobs/{job_failed}/retry", json={"provider": "claude_code", "source_language": "en"}, route="POST /api/jobs/{id}/retry", note="new provider and language"))
    add(S("POST", "/api/jobs/{job_failed}/cancel", route="POST /api/jobs/{id}/cancel", note="failed job"))
    add(S("POST", "/api/jobs/{job_failed}/retry", json={"provider": "deepseek"}, route="POST /api/jobs/{id}/retry", note="paid without approval"))
    add(S("POST", "/api/jobs/{job_failed}/retry", json={"provider": "Bad!"}, route="POST /api/jobs/{id}/retry", note="bad provider"))
    add(S("POST", "/api/jobs/{deck_job}/retry", json={}, route="POST /api/jobs/{id}/retry", note="complete"))
    approve = "POST /api/jobs/{id}/approve"
    add(S("POST", "/api/jobs/{job_waiting}/approve", json={"approved": False}, route=approve, note="not approved"))
    add(S("POST", "/api/jobs/{job_waiting}/approve", json={"approved": True}, route=approve, note="free account not confirmed"))
    add(S("POST", "/api/jobs/{job_waiting}/approve", json={"approved": True, "free_account_confirmed": True}, route=approve))
    add(S("POST", "/api/jobs/{job_waiting}/approve", json={"approved": True, "free_account_confirmed": True}, route=approve, note="again"))
    add(S("POST", "/api/jobs/{job_waiting}/cancel", route="POST /api/jobs/{id}/cancel", note="approved job"))

    transcript = ("1\n00:00:01,000 --> 00:00:04,000\nHeat starts the roast.\n\n2\n00:00:04,500 --> 00:00:08,000\n"
                  "Then the beans dry and turn brown.\n").encode("utf-8")
    imports = "POST /api/import"
    add(S("POST", "/api/import", form=[("file", "talk.srt", transcript), ("title", "Roast talk"), ("language", "en"),
                                       ("preference_json", json.dumps({"output_format": "lecture"}))],
          capture=capture_key("job_import", "job", "id"), route=imports))
    add(S("POST", "/api/jobs/{job_import}/cancel", route="POST /api/jobs/{id}/cancel", note="import"))
    add(S("POST", "/api/import", form=[("file", "empty.txt", b"")], route=imports, note="empty file"))
    add(S("POST", "/api/import", form=[("file", "talk.srt", transcript), ("preference_json", "{not json")], route=imports, note="bad preferences"))
    add(S("POST", "/api/import", form=[("file", "talk.srt", transcript), ("url", "https://vimeo.com/1")], route=imports, note="bad url"))
    add(S("POST", "/api/import", form=[("file", "talk.json", b'{"snippets": 3}')], route=imports, note="bad json"))
    add(S("POST", "/api/import", form=[("title", "no file")], route=imports, note="no file"))
    add(S("POST", "/api/jobs/{job_import}/import", form=[("file", "again.txt", b"Plain text transcript of the roast.\nSecond line.")], route="POST /api/jobs/{id}/import"))
    add(S("POST", "/api/jobs/{job_import}/import", form=[("file", "again.txt", b"Plain text.")], route="POST /api/jobs/{id}/import", note="queued"))
    add(S("POST", "/api/jobs/{job_import}/cancel", route="POST /api/jobs/{id}/cancel", note="recovered import"))
    audio = "POST /api/audio-import"
    wave = b"RIFF$\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x00\x00\x00\x00"
    add(S("POST", "/api/audio-import", form=[("file", "meeting.wav", wave), ("title", "Standup"), ("recording_type", "meeting")],
          capture=capture_key("job_audio", "job", "id"), route=audio))
    add(S("POST", "/api/audio-import", form=[("file", "notes.txt", b"text")], route=audio, note="not audio"))
    add(S("POST", "/api/audio-import", form=[("file", "talk.mp3", wave), ("recording_type", "podcast")], route=audio, note="bad type"))
    add(S("POST", "/api/audio-import", form=[("file", "talk.mp3", b"")], route=audio, note="empty"))
    add(S("DELETE", "/api/jobs/{job_audio}/audio", route="DELETE /api/jobs/{id}/audio"))
    add(S("DELETE", "/api/jobs/%s/audio" % ("0" * 32), route="DELETE /api/jobs/{id}/audio", note="missing"))
    add(S("POST", "/api/jobs/{job_audio}/cancel", route="POST /api/jobs/{id}/cancel", note="audio"))
    add(S("GET", "/api/jobs", route="GET /api/jobs", note="after jobs"))

    # Backup, delete, library location.
    add(S("POST", "/api/backup", kind="backup", route="POST /api/backup"))
    add(S("DELETE", "/api/generations/{page2}", route="DELETE /api/generations/{id}"))
    add(S("DELETE", "/api/generations/{page2}", route="DELETE /api/generations/{id}", note="again"))
    add(S("GET", "/api/library", route="GET /api/library", note="after delete"))
    location = "PUT /api/library/location"
    for note, raw in (("relative", {"path": "relative\\folder"}), ("inside the library", {"path": "{library}\\inner"}),
                      ("empty", {"path": ""}), ("bad characters", {"path": "{workspace}\\bad|name"}), ("extra key", {"path": "{workspace}\\x", "y": 1})):
        add(S("PUT", "/api/library/location", json=raw, route=location, note=note))
    add(S("PUT", "/api/library/location", json={"path": "{workspace}\\moved"}, accept=("A3",), route=location, note="moved"))
    add(S("GET", "/api/settings", accept=("A3", "A4"), route="GET /api/settings", note="after move"))
    add(S("GET", "/api/library", route="GET /api/library", note="after move"))
    add(S("GET", "/api/generations/{deck}/page", route="GET /api/generations/{id}/page", note="after move"))
    refresh()
    add(S("PUT", "/api/generations/{deck}/slides", json={"version": "{version}", "changes": [{"field": "title", "text": "Sau khi chuyển"}]}, route=save, note="after move"))
    add(S("POST", "/api/backup", kind="backup", route="POST /api/backup", note="after move"))
    add(S("GET", "/api/health", route="GET /api/health", note="after move"))
    return steps


# ---------------------------------------------------------------------------------------------------------------------
# Files on disk after the run


def active_library(backend: Backend) -> Path:
    moved = backend.workspace / "moved"
    return moved if (moved / "library.sqlite3").is_file() else backend.library


def database_rows(folder: Path, backend: Backend, known: set[str], applied: list | None = None) -> dict:
    """Every row of a library database, with volatile values normalised."""
    tables = {}
    with sqlite3.connect(folder / "library.sqlite3") as con:
        con.row_factory = sqlite3.Row
        for table in ("jobs", "generations", "looks", "settings", "checkpoints", "migrations", "library_location"):
            rows = []
            for row in con.execute(f"SELECT * FROM {table}"):
                item = {}
                for key in row.keys():
                    value = row[key]
                    if isinstance(value, str) and value[:1] in "{[":
                        try:
                            value = json.loads(value)
                        except ValueError:
                            pass
                    item[key] = value
                if table == "jobs":
                    for key in ("lease_until", "heartbeat", "next_run_at"):
                        item[key] = None if item[key] is None else "<number>"
                if table == "migrations":
                    item["applied_at"] = "<ts>"
                rows.append(proposed(walk(item, lambda text: normalise_text(text, backend, known)), applied if applied is not None else []))
            tables[table] = sorted(rows, key=lambda item: json.dumps(item, sort_keys=True, default=str))
    return tables


def compare_files(python: Backend, rust: Backend, known: set[str], deck_job: str) -> list[tuple[str, str]]:
    """After the apps stop: the deck's records as each app left them, and the rows of each database."""
    out = []
    for name in ("lecture.json", "knowledge.json", "edit-history.json", "lecture.html", "lecture-phone.html"):
        raws = []
        for backend in (python, rust):
            path = active_library(backend) / "jobs" / deck_job / name
            raws.append(path.read_bytes() if path.is_file() else None)
        # Bytes as written, line endings included: read_text would hide P1.
        a, b = (normalise_text(raw.decode("utf-8"), backend, known) if raw is not None else None for raw, backend in zip(raws, (python, rust)))
        deltas = []
        if a is not None and b is not None and name.endswith(".json"):
            left, right = json.loads(a), json.loads(b)
            if name == "edit-history.json":
                left, right = proposed(left, deltas), proposed(right, deltas)
            detail = "\n".join(json_diff(left, right)[:20])
            if not detail and a != b:
                if a.replace("\r\n", "\n") == b.replace("\r\n", "\n"):
                    deltas.append("P1")  # equal records, only the line endings differ
                elif name != "edit-history.json":
                    detail = "same JSON values, different bytes beyond line endings"
        else:
            if a is not None and b is not None and a != b and a.replace("\r\n", "\n") == b.replace("\r\n", "\n"):
                a = b
                deltas.append("P6")
            detail = "" if a == b else "\n".join(list(difflib.unified_diff(split_html(a or ""), split_html(b or ""), "python", "rust", n=1, lineterm=""))[:30]) or "differs in line endings only"
        out.append((f"file jobs/<deck>/{name}", detail, sorted(set(deltas))))
    for label, pick in (("active", active_library), ("original", lambda backend: backend.library)):
        applied: list = []
        rows = [database_rows(pick(backend), backend, known, applied) for backend in (python, rust)]
        out.append((f"database rows ({label} library)", "\n".join(json_diff(rows[0], rows[1])[:40]), sorted(set(applied))))
    return out


# ---------------------------------------------------------------------------------------------------------------------


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keep", action="store_true", help="keep the temporary folder")
    parser.add_argument("--engine", help="a built distill-engine.exe with the test-fixtures feature")
    parser.add_argument("--report", help="write the per-step results as JSON here")
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")

    workspace = Path(tempfile.mkdtemp(prefix="distill-parity-"))
    python = Backend("python", workspace / "py", free_port())
    rust = Backend("rust", workspace / "rs", free_port())
    try:
        if args.engine:
            engine = Path(args.engine)
        else:
            from tests_app.rust_browser_server import build_engine
            engine = build_engine()
        base = workspace / "base"
        os.environ["DISTILL_CONFIG_DIR"] = str(base / "config")
        ids = build_fixture(base / "library")
        places = slide_places(base / "library", ids["deck"])
        from distill.looks import BODY_FONTS, DISPLAY_FONTS
        fonts = (list(DISPLAY_FONTS)[1], list(BODY_FONTS)[2])
        for backend in (python, rust):
            clone_library(base / "library", backend.library)
            (backend.workspace / "config").mkdir()
            backend.values = {key: value for key, value in ids.items() if isinstance(value, str)}
            backend.values.update({"workspace": str(backend.workspace), "library": str(backend.library)})
        known = set(ids["known"])
        tools = workspace / "tools"
        write_tools(tools)
        browser = find_browser()
        env = base_env(tools, browser)
        python.start([sys.executable, "-m", "tests_app.api_parity", "--serve-python", str(python.library), str(python.port)], env, workspace / "python.log")
        rust_env = env | {"DISTILL_DATA_DIR": str(rust.library), "DISTILL_TEST_FIXTURES": "1", "DISTILL_YTDLP": str(tools / "yt-dlp.cmd")}
        rust.start([str(engine), "--ui", str(ROOT / "distill" / "web"), "--port", str(rust.port)], rust_env, workspace / "rust.log")
        print(f"python app on {python.port}, rust engine on {rust.port}, browser: {browser or 'none (export routes skipped)'}", flush=True)

        results = run_steps(sequence(places, fonts, bool(browser)), python, rust, known)
        results.extend(variants(python, rust, engine, env, rust_env, workspace, known, browser, max(item["number"] for item in results)))
        python.stop()
        rust.stop()
        for name, detail, deltas in compare_files(python, rust, known, ids["deck_job"]):
            results.append({"number": max(item["number"] for item in results) + 1, "route": name, "request": name, "note": "", "status": [None, None],
                            "same": not detail, "deltas": deltas, "detail": detail})
        return report(results, args.report)
    finally:
        python.stop()
        rust.stop()
        if args.keep:
            print("kept", workspace)
        else:
            remove_folder(workspace)


def run_steps(steps: list[Step], python: Backend, rust: Backend, known: set[str], start: int = 0) -> list[dict]:
    results = []
    for number, step in enumerate(steps, start + 1):
        print(f"[{number}] {step.method} {step.path} {step.note}", file=sys.stderr, flush=True)
        if step.action:
            for backend in ((python,) if step.route == "local setup" and "tailscale" in step.note else (python, rust)):
                step.action(backend)
            continue
        views = []
        applied: list[str] = []
        for backend in (python, rust):
            try:
                status, headers, data = send(backend, step)
            except OSError as error:  # a transport failure is a result too
                views.append({"status": f"no response: {type(error).__name__}", "headers": {}, "body": None})
                continue
            value = None
            if "json" in headers.get("content-type", ""):
                try:
                    value = json.loads(data)
                except ValueError:
                    pass
            if step.capture and status < 300:
                backend.values.update(step.capture(step, data, value))
            views.append(view(step, backend, status, headers, data, known, applied))
        detail = difference(*views)
        results.append({"number": number, "route": step.route or f"{step.method} {step.path}", "request": f"{step.method} {step.path}",
                        "note": step.note, "status": [views[0]["status"], views[1]["status"]], "same": not detail,
                        "deltas": sorted(set(applied)), "detail": detail,
                        "summary": views[0]["body"] if step.kind != "auto" else None})
    return results


def variants(python: Backend, rust: Backend, engine: Path, env: dict, rust_env: dict, workspace: Path, known: set[str],
             browser: str | None, start: int) -> list[dict]:
    """Both apps started again with another environment, for what the environment decides (test_slide_export.py):
    the browser named but missing, named but not a browser, named in quotes.

    "No browser anywhere" and "Tailscale not installed" are not run here: Windows sets ProgramFiles again for every new
    64-bit process, so a child cannot be started without the installed Edge, Chrome and Tailscale in view. The Rust unit
    tests slide_export::the_browser_is_found_from_the_environment_then_the_usual_folders_then_the_path and
    api_tests::without_tailscale_the_share_offers_the_serve_command change the variables inside the test process instead."""
    export = "GET /api/generations/{id}/slides/export"
    cases = [("DISTILL_BROWSER names a missing file", {"DISTILL_BROWSER": str(workspace / "gone.exe")}, [
        Step("GET", "/api/generations/{deck}/slides/export?format=pdf", route=export, note="browser named but missing")]),
        ("DISTILL_BROWSER names a program that draws nothing", {"DISTILL_BROWSER": sys.executable}, [
            Step("GET", "/api/generations/{deck}/slides/export?format=pdf", route=export, note="the browser draws nothing")])]
    if browser:
        cases.append(("DISTILL_BROWSER in quotes", {"DISTILL_BROWSER": f'"{browser}"'}, [
            Step("GET", "/api/generations/{deck}/slides/export?format=png&slide=1", kind="png", route=export, note="quoted browser path")]))
    results = []
    for name, changes, steps in cases:
        print(f"[variant] {name}", file=sys.stderr, flush=True)
        python.stop()
        rust.stop()

        def changed(base):
            # Windows environment names ignore case, and os.environ keeps them upper case.
            out = {key: value for key, value in base.items() if key.upper() not in {name.upper() for name in changes}}
            out.update({key: value for key, value in changes.items() if value is not None})
            return out

        for backend in (python, rust):
            backend.port = free_port()
        python.start([sys.executable, "-m", "tests_app.api_parity", "--serve-python", str(python.library), str(python.port)], changed(env),
                     workspace / f"python-{len(results)}.log")
        rust.start([str(engine), "--ui", str(ROOT / "distill" / "web"), "--port", str(rust.port)], changed(rust_env), workspace / f"rust-{len(results)}.log")
        for step in steps:
            step.note = f"{step.note} ({name})"
        results.extend(run_steps(steps, python, rust, known, start + len(results)))
    return results


def report(results: list[dict], path: str | None) -> int:
    routes: dict[str, list[dict]] = {}
    for item in results:
        routes.setdefault(item["route"], []).append(item)
    width = max(len(name) for name in routes)
    print()
    print(f"{'route'.ljust(width)}  requests  same  differ  deltas")
    for name, items in routes.items():
        differ = sum(not item["same"] for item in items)
        deltas = ",".join(sorted({delta for item in items for delta in item["deltas"]}))
        print(f"{name.ljust(width)}  {len(items):8}  {len(items) - differ:4}  {differ:6}  {deltas}")
    failures = [item for item in results if not item["same"]]
    for item in failures:
        print(f"\n--- #{item['number']} {item['request']} ({item['note']}) status python/rust {item['status']}")
        print(item["detail"])
    if path:
        Path(path).write_text(json.dumps(results, ensure_ascii=False, indent=1), encoding="utf-8")
    if INJECTED:
        print(f"\nEnvironment noise: AdGuard put its script into {len(INJECTED)} response(s); each was read whole and the script removed (A9).")
    if RETRIES:
        print(f"\nEnvironment noise: {len(RETRIES)} GET request(s) reset before a response and sent again: " + "; ".join(RETRIES))
    used = sorted({delta for item in results for delta in item["deltas"] if delta.startswith("P")})
    if used:
        print("\nProposed deltas, normalised only where marked, waiting for the lead's decision:")
        for delta in used:
            print(f"  {delta}: {PROPOSED[delta]}")
    print(f"\nRESULT: {len(results)} checks, {len(results) - len(failures)} same, {len(failures)} different across {len(routes)} routes")
    return 1 if failures else 0


def serve_python(library: str, port: int):
    """The Python app with the stubs of browser_server.py, and no worker: jobs stay where the requests put them."""
    import uvicorn
    import keyring
    test_keys = {}
    keyring.get_password = lambda service, name: test_keys.get((service, name))
    keyring.set_password = lambda service, name, value: test_keys.__setitem__((service, name), value)
    keyring.delete_password = lambda service, name: test_keys.pop((service, name), None)
    from distill.app import create_app
    import distill.ingest as ingest
    import distill.providers as providers
    from tests_app.browser_server import no_captions
    from tests_app.test_learning import SemanticFixtureProvider
    providers.make_provider = lambda *_a, **_k: SemanticFixtureProvider()
    ingest.fetch_youtube = no_captions
    uvicorn.run(create_app(library), host="127.0.0.1", port=port, access_log=False, loop="distill.__main__:event_loop")


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--serve-python":
        serve_python(sys.argv[2], int(sys.argv[3]))
    else:
        sys.exit(main())
