"""Data compatibility (AC-07): a library made by Python, written by the Rust engine, read back by Python.

Run: .venv\\Scripts\\python.exe -m tests_app.data_compat [--keep] [--engine PATH]

1. The Python code writes the fixture library of api_parity.py into a temporary folder.
2. The Rust engine (test-fixtures build, DISTILL_TEST_FIXTURES=1, worker on, fixture AI provider) opens it and writes:
   a new job processed by its worker into a new lecture deck, a text edit and a structure edit on the Python-made deck,
   a text edit on its own deck, a share (phone copy), and a look change.
3. Python's Store opens the library and reads each of those records back, through the Store, the deck modules and the
   Python app's routes; then Python itself edits both decks.
4. The Rust engine makes a backup and moves the library to a new folder; Python opens the moved library (through the
   pointer the move leaves in the old one) and reads every page from it; the backup ZIP is opened and checked.
5. An empty folder opened first by the Rust engine is opened by Python.

Nothing reaches the network; credentials stay in memory; every folder is temporary.
"""
from __future__ import annotations

import argparse
import io
import json
import os
import re
import shutil
import sqlite3
import sys
import tempfile
import time
import zipfile
from pathlib import Path

from tests_app.api_parity import ROOT, Backend, base_env, build_fixture, find_browser, free_port, multipart, remove_folder, request, write_tools

CHECKS: list[tuple[str, bool, str]] = []


def check(name: str, ok: bool, detail: str = ""):
    CHECKS.append((name, bool(ok), detail))
    print(("PASS " if ok else "FAIL ") + name + (f" - {detail}" if detail and not ok else ""), flush=True)
    return ok


def call(backend: Backend, method: str, path: str, payload=None, form=None):
    headers, body = {}, None
    if payload is not None:
        body, headers["Content-Type"] = json.dumps(payload).encode("utf-8"), "application/json"
    elif form is not None:
        body, headers["Content-Type"] = multipart(form)
    elif method not in {"GET", "DELETE"}:
        body = b""
    if method != "GET":
        headers["x-distill"] = backend.token
    status, response_headers, data = request(backend.port, method, path, body, headers)
    value = None
    if "json" in response_headers.get("content-type", ""):
        value = json.loads(data)
    return status, value if value is not None else data


def start_rust(backend: Backend, engine: Path, env: dict, log: Path, data_dir: Path, worker: bool):
    rust_env = env | {"DISTILL_DATA_DIR": str(data_dir), "DISTILL_TEST_FIXTURES": "1", "DISTILL_YTDLP": str(Path(env["PATH"].split(os.pathsep)[0]) / "yt-dlp.cmd")}
    if worker:
        rust_env["DISTILL_WORKER"] = "1"
    backend.start([str(engine), "--ui", str(ROOT / "distill" / "web"), "--port", str(backend.port)], rust_env, log)


def version_of(backend: Backend, generation: str) -> str:
    status, page = call(backend, "GET", f"/api/generations/{generation}/slides/edit")
    found = re.search(rb'<meta name="distill-version" content="([0-9a-f]{16})">', page) if status == 200 else None
    return found[1].decode() if found else ""


def python_store(folder: Path):
    from distill.storage import Store
    return Store(str(folder))


def python_client(folder: Path):
    """The Python app on a folder, with credentials in memory."""
    import keyring
    keys = {}
    keyring.get_password = lambda service, name: keys.get((service, name))
    keyring.set_password = lambda service, name, value: keys.__setitem__((service, name), value)
    keyring.delete_password = lambda service, name: keys.pop((service, name), None)
    from fastapi.testclient import TestClient
    from distill.app import create_app
    app = create_app(folder)
    client = TestClient(app, base_url="http://127.0.0.1")
    client.headers["x-distill"] = app.state.csrf_token
    return client


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--engine")
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")
    workspace = Path(tempfile.mkdtemp(prefix="distill-compat-"))
    try:
        run(workspace, args)
    finally:
        # After run() returns, its stores and clients are gone, so SQLite has closed the files.
        if args.keep:
            print("kept", workspace)
        else:
            remove_folder(workspace)
    failed = [name for name, ok, _ in CHECKS if not ok]
    print(f"\nRESULT: {len(CHECKS)} checks, {len(CHECKS) - len(failed)} passed, {len(failed)} failed")
    return 1 if failed else 0


def run(workspace: Path, args):
    rust = Backend("rust", workspace / "rs", free_port())
    try:
        if args.engine:
            engine = Path(args.engine)
        else:
            from tests_app.rust_browser_server import build_engine
            engine = build_engine()
        os.environ["DISTILL_CONFIG_DIR"] = str(workspace / "python-config")
        library = rust.library
        ids = build_fixture(library)
        (rust.workspace / "config").mkdir(parents=True)
        tools = workspace / "tools"
        write_tools(tools)
        env = base_env(tools, find_browser())

        # 2. The Rust engine writes into the Python-made library.
        start_rust(rust, engine, env, workspace / "rust-1.log", library, worker=True)
        transcript = ("1\n00:00:01,000 --> 00:00:05,000\nHeat starts the roast and the beans begin to dry.\n\n"
                      "2\n00:00:05,500 --> 00:00:10,000\nThen the beans turn brown as the Maillard reaction begins.\n\n"
                      "3\n00:00:10,500 --> 00:00:15,000\nFinally the roaster stops the roast at the chosen colour.\n").encode("utf-8")
        status, made = call(rust, "POST", "/api/import", form=[("file", "roast.srt", transcript), ("title", "Rust roast talk"), ("language", "en"),
                                                                ("preference_json", json.dumps({"output_format": "lecture", "slide_theme": "slate", "language": "en"}))])
        check("rust: import a transcript as a new job", status == 201, f"{status} {made}")
        job = made["job"]["id"] if status == 201 else ""
        deadline, state = time.time() + 300, None
        while time.time() < deadline:
            status, current = call(rust, "GET", f"/api/jobs/{job}")
            state = current.get("state") if isinstance(current, dict) else None
            if state in {"complete", "failed", "cancelled"}:
                break
            time.sleep(1)
        check("rust: its worker makes the deck from the new job", state == "complete", f"state {state}: {current.get('error') if isinstance(current, dict) else current}")
        rust_deck = current.get("generation_id") if isinstance(current, dict) else None
        deck = ids["deck"]
        status, saved = call(rust, "PUT", f"/api/generations/{deck}/slides", {"version": version_of(rust, deck), "changes": [
            {"field": "title", "text": "Edited by Rust"}, {"field": "parts.0.slides.0.notes", "text": "Rust note one.\nRust note two."}]})
        check("rust: text edit on the Python-made deck", status == 200 and saved == {"saved": 2}, f"{status} {saved}")
        status, moved = call(rust, "POST", f"/api/generations/{deck}/slides/structure", {"version": version_of(rust, deck), "op": {"type": "duplicate", "slide": [0, 0]}})
        check("rust: structure edit (duplicate) on the Python-made deck", status == 200, f"{status} {moved}")
        status, hidden = call(rust, "POST", f"/api/generations/{deck}/slides/structure", {"version": version_of(rust, deck), "op": {"type": "hide", "slide": [0, 1]}})
        check("rust: structure edit (hide) on the Python-made deck", status == 200, f"{status} {hidden}")
        if rust_deck:
            status, saved = call(rust, "PUT", f"/api/generations/{rust_deck}/slides", {"version": version_of(rust, rust_deck), "changes": [{"field": "title", "text": "Rust deck, edited"}]})
            check("rust: text edit on its own deck", status == 200, f"{status} {saved}")
        status, shared = call(rust, "POST", f"/api/generations/{deck}/share")
        check("rust: share copy of the Python-made deck", status == 200 and isinstance(shared, dict) and shared.get("download"), f"{status} {shared}")
        status, look = call(rust, "PUT", "/api/looks/navy", {"light": {"accent": "#123456"}, "dark": {"accent": "#abcdef"}, "display": "sitka"})
        check("rust: look change", status == 200, f"{status}")
        status, settings = call(rust, "PUT", "/api/settings", {"language": "en", "knowledge_level": "advanced"})
        check("rust: settings change", status == 200, f"{status} {settings}")
        rust.stop()

        # 3. Python reads all of it back.
        from distill.deck_edits import edit_page, load_history, records_version, save_edits
        from distill.share import deck_records, phone_page
        store = python_store(library)
        with sqlite3.connect(library / "library.sqlite3") as con:
            check("python: database integrity after Rust writes", con.execute("PRAGMA integrity_check").fetchone()[0] == "ok")
        rust_job = store.get_job(job)
        check("python: reads the Rust job", rust_job and rust_job["state"] == "complete" and rust_job["generation_id"] == rust_deck, str(rust_job and rust_job["state"]))
        made_deck = store.get_generation(rust_deck) if rust_deck else None
        check("python: reads the Rust generation", bool(made_deck) and made_deck["metadata"].get("output_format") == "lecture", str(made_deck and made_deck["metadata"]))
        if made_deck:
            folder = store.managed_path(made_deck["page_path"]).parent
            try:
                records = deck_records(folder)
                page = edit_page(store, made_deck)
                check("python: validates and draws the Rust-made deck's records", "Rust deck, edited" in page and records[2].title == "Rust deck, edited")
            except Exception as error:  # noqa: BLE001 - a failure here is the finding
                check("python: validates and draws the Rust-made deck's records", False, repr(error)[:400])
            for name in ("source.json", "knowledge.json", "lecture.json", "lecture.html"):
                check(f"python: Rust deck has {name}", (folder / name).is_file())
            checkpoints = [store.load_checkpoint(job, name) for name in ("source",)]
            check("python: reads the Rust job's source checkpoint", bool(checkpoints[0]) and checkpoints[0].get("title") == "Rust roast talk", str(checkpoints[0])[:200])
        generation = store.get_generation(deck)
        folder = store.managed_path(generation["page_path"]).parent
        try:
            source, knowledge, lecture, _ = deck_records(folder)
            check("python: reads Rust's text edit", lecture.title == "Edited by Rust" and lecture.parts[0].slides[0].notes == "Rust note one.\nRust note two.", lecture.title)
            check("python: reads Rust's structure edits", lecture.parts[0].slides[1].hidden is True and lecture.parts[0].slides[0].title == lecture.parts[0].slides[1].title)
        except Exception as error:  # noqa: BLE001
            check("python: reads Rust's edits", False, repr(error)[:400])
        history = load_history(folder)
        check("python: reads Rust's edit history (3 undo steps)", len(history.get("undo", [])) == 3, json.dumps({k: len(v) if isinstance(v, list) else v for k, v in history.items()}))
        phone = phone_page(store, generation)
        check("python: reads Rust's phone copy", phone.is_file() and 'data-mode="phone"' in phone.read_text(encoding="utf-8") and "Edited by Rust" in phone.read_text(encoding="utf-8"))
        looks = store.custom_looks()
        check("python: reads Rust's look change", looks.get("navy", {}).get("light", {}).get("accent") == "#123456", json.dumps(looks)[:300])
        settings = store.settings()
        check("python: reads Rust's settings change", settings["language"] == "en" and settings["knowledge_level"] == "advanced" and settings["output_language"] == "en")
        client = python_client(library)
        with client:
            for path in ("/api/library", "/api/jobs", "/api/settings", f"/api/generations/{deck}/page", f"/api/generations/{deck}/slides/edit",
                         f"/api/generations/{deck}/slides/layout-options?slide=0.0", f"/share/{deck}", f"/api/generations/{deck}/details") + \
                        ((f"/api/generations/{rust_deck}/page", f"/api/generations/{rust_deck}/details", f"/api/generations/{rust_deck}/slides/edit") if rust_deck else ()):
                response = client.get(path)
                check(f"python app: GET {path.replace(deck, '<py-deck>').replace(rust_deck or '-', '<rust-deck>')}", response.status_code == 200, str(response.status_code))
            page = client.get(f"/api/generations/{deck}/page").text
            check("python app: the deck shows Rust's look change", "#123456" in page)
            # Rust recorded three steps (text edit, duplicate, hide); Python undoes the hide, then edits the title.
            undone = client.post(f"/api/generations/{deck}/slides/structure", json={"version": records_version(folder), "op": {"type": "undo"}})
            check("python app: undoes a step Rust recorded", undone.status_code == 200 and undone.json()["history"] == {"undo": 2, "redo": 1}, undone.text[:200])
            done = client.put(f"/api/generations/{deck}/slides", json={"version": records_version(folder), "changes": [{"field": "title", "text": "Edited by Python after Rust"}]})
            check("python app: edits the deck after Rust", done.status_code == 200, done.text[:200])
            if rust_deck:
                rust_folder = store.managed_path(made_deck["page_path"]).parent
                done = client.post(f"/api/generations/{rust_deck}/slides/structure", json={"version": records_version(rust_folder), "op": {"type": "hide", "slide": [0, 0]}})
                check("python app: structure edit on the Rust-made deck", done.status_code == 200, done.text[:200])

        # 4. Rust makes a backup and moves the library; Python opens the moved library.
        rust.port = free_port()
        start_rust(rust, engine, env, workspace / "rust-2.log", library, worker=False)
        status, deck_page = call(rust, "GET", f"/api/generations/{deck}/page")
        check("rust: reads Python's later edit", status == 200 and b"Edited by Python after Rust" in deck_page)
        status, _ = call(rust, "GET", f"/api/generations/{deck}/slides/edit")
        check("rust: edit page after Python's undo", status == 200)
        status, backup = call(rust, "POST", "/api/backup")
        if check("rust: backup", status == 200 and isinstance(backup, bytes) and backup[:2] == b"PK", f"{status} {backup[:200] if isinstance(backup, bytes) else backup}"):
            archive = zipfile.ZipFile(io.BytesIO(backup))
            names = archive.namelist()
            check("backup: has the database and every deck file", "library.sqlite3" in names and f"jobs/{ids['deck_job']}/lecture.json" in names, str(names[:10]))
            restored = workspace / "restored"
            restored.mkdir()
            archive.extractall(restored)
            with sqlite3.connect(restored / "library.sqlite3") as con:
                check("backup: database snapshot passes integrity check", con.execute("PRAGMA integrity_check").fetchone()[0] == "ok")
            restored_store = python_store(restored)
            check("backup: Python opens the restored copy", restored_store.get_generation(deck) is not None and len(restored_store.library()) == len(store.library()))
        target = workspace / "moved"
        status, moved = call(rust, "PUT", "/api/library/location", {"path": str(target)})
        check("rust: library relocation", status == 200 and isinstance(moved, dict), f"{status} {moved}")
        status, info = call(rust, "GET", "/api/settings")
        check("rust: uses the moved library", status == 200 and Path(info["storage"]["path"]).resolve() == target.resolve(), str(info.get("storage") if isinstance(info, dict) else info))
        status, saved = call(rust, "PUT", f"/api/generations/{deck}/slides", {"version": version_of(rust, deck), "changes": [{"field": "title", "text": "Edited by Rust after the move"}]})
        check("rust: edits in the moved library", status == 200, f"{status} {saved}")
        rust.stop()
        old_db = sqlite3.connect(library / "library.sqlite3")
        pointer = old_db.execute("SELECT destination FROM library_location").fetchall()
        old_db.close()
        check("the old library points to the new folder", pointer and Path(pointer[0][0]).resolve() == target.resolve(), str(pointer))
        moved_store = python_store(library)  # follows the pointer, as the Python app does at start
        check("python: opening the old folder follows the move", moved_store.root == target.resolve(), str(moved_store.root))
        with sqlite3.connect(target / "library.sqlite3") as con:
            check("python: moved database integrity", con.execute("PRAGMA integrity_check").fetchone()[0] == "ok")
            leftovers = [row for table, column in (("jobs", "input"), ("generations", "metadata"), ("checkpoints", "value"))
                         for row in con.execute(f"SELECT {column} FROM {table}") if row[0] and str(library).replace("\\", "\\\\") in row[0]]
            check("python: no record in the moved database names the old folder", not leftovers, str(leftovers[:2])[:300])
        stale_json = [str(path) for path in (target / "jobs").rglob("*.json") if str(library).replace("\\", "\\\\") in path.read_text(encoding="utf-8")]
        check("python: no saved JSON record names the old folder", not stale_json, str(stale_json[:3]))
        for item in moved_store.library():
            page_file = moved_store.managed_path(item["page_path"])
            check(f"python: moved page readable ({item['title'][:30]})", page_file.is_file() and page_file.stat().st_size > 0)
        moved_generation = moved_store.get_generation(deck)
        _, _, lecture, _ = deck_records(moved_store.managed_path(moved_generation["page_path"]).parent)
        check("python: reads Rust's edit made after the move", lecture.title == "Edited by Rust after the move", lecture.title)
        client = python_client(target)
        with client:
            for path in ("/api/library", f"/api/generations/{deck}/page", f"/api/generations/{deck}/slides/edit", f"/api/generations/{deck}/details"):
                response = client.get(path)
                check(f"python app on the moved library: GET {path.replace(deck, '<py-deck>')}", response.status_code == 200, str(response.status_code))
            details = client.get(f"/api/generations/{deck}/details").json()
            check("python app on the moved library: details read the generation record", details.get("usage_records", 0) >= 0 and details["provider"])

        # 5. A library made first by the Rust engine opens in Python.
        fresh = Backend("rust-fresh", workspace / "fresh", free_port())
        (fresh.workspace / "config").mkdir(parents=True)
        start_rust(fresh, engine, env, workspace / "rust-3.log", fresh.library, worker=False)
        status, _ = call(fresh, "PUT", "/api/settings", {"language": "en"})
        fresh.stop()
        check("rust: creates a new library", status == 200 and (fresh.library / "library.sqlite3").is_file())
        try:
            fresh_store = python_store(fresh.library)
            check("python: opens a library Rust created", fresh_store.settings()["language"] == "en" and fresh_store.list_jobs() == [])
            job = fresh_store.create_job({"kind": "import", "preferences": fresh_store.settings()})
            check("python: writes to a library Rust created", fresh_store.get_job(job["id"])["state"] == "queued")
        except Exception as error:  # noqa: BLE001
            check("python: opens a library Rust created", False, repr(error)[:300])
    finally:
        rust.stop()


if __name__ == "__main__":
    sys.exit(main())
