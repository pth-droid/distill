"""AC-06: closing the desktop app while a job runs leaves no engine or tool process,
and the library opens cleanly with the job recoverable.

Windows only. It starts the real release shell (distill.exe) with a test-fixtures
engine, a temporary library and config, and in-memory credentials. yt-dlp is a
stub (tests_app/lifecycle_stub.rs, built here with rustc) that starts an ffmpeg
stub and then waits, so the job has a live child and grandchild. No network use.

For each way of closing, (a) WM_CLOSE to the window and (b) TerminateProcess on
the shell, it checks that every process of this run's tree has ended (handles
are opened before the close, so a reused PID cannot pass as alive), that
PRAGMA integrity_check is ok, and that a restarted engine reclaims the job when
its lease ends and starts its tool again.

  python tests_app/verify_lifecycle.py --shell <distill.exe> --engine <distill-engine.exe>

Exit code 0 means every check passed. Only processes this script started are
stopped; the work folder is removed at the end unless --keep is given.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import http.client
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOLS = ("distill-engine.exe", "yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "transcribe-cli.exe")
VIDEO = "https://www.youtube.com/watch?v=dQw4w9WgXcQ"

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32.OpenProcess.restype = wt.HANDLE
kernel32.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
kernel32.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
kernel32.CloseHandle.argtypes = [wt.HANDLE]
kernel32.TerminateProcess.argtypes = [wt.HANDLE, wt.UINT]
kernel32.CreateToolhelp32Snapshot.restype = wt.HANDLE
kernel32.CreateJobObjectW.restype = wt.HANDLE
kernel32.AssignProcessToJobObject.argtypes = [wt.HANDLE, wt.HANDLE]
kernel32.SetInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD]
user32.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
SYNCHRONIZE_QUERY = 0x00100000 | 0x1000 | 0x0001  # SYNCHRONIZE | QUERY_LIMITED_INFORMATION | TERMINATE


class ProcessEntry(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ProcessID", wt.DWORD),
                ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wt.DWORD), ("cntThreads", wt.DWORD),
                ("th32ParentProcessID", wt.DWORD), ("pcPriClassBase", ctypes.c_long), ("dwFlags", wt.DWORD),
                ("szExeFile", ctypes.c_wchar * 260)]


def processes():
    """{pid: (parent pid, exe name)} for every process now."""
    snapshot = kernel32.CreateToolhelp32Snapshot(0x2, 0)
    entry = ProcessEntry()
    entry.dwSize = ctypes.sizeof(entry)
    table = {}
    ok = kernel32.Process32FirstW(snapshot, ctypes.byref(entry))
    while ok:
        table[entry.th32ProcessID] = (entry.th32ParentProcessID, entry.szExeFile.lower())
        ok = kernel32.Process32NextW(snapshot, ctypes.byref(entry))
    kernel32.CloseHandle(snapshot)
    return table


kernel32.GetProcessTimes.argtypes = [wt.HANDLE] + [ctypes.POINTER(wt.FILETIME)] * 4


def started(pid):
    """When the process started (100 ns ticks), or None if it cannot be read."""
    handle = kernel32.OpenProcess(0x1000, False, pid)  # QUERY_LIMITED_INFORMATION
    if not handle:
        return None
    times = [wt.FILETIME() for _ in range(4)]
    ok = kernel32.GetProcessTimes(handle, *(ctypes.byref(value) for value in times))
    kernel32.CloseHandle(handle)
    return (times[0].dwHighDateTime << 32 | times[0].dwLowDateTime) if ok else None


def tree(root_pid):
    """The live descendants of root_pid (not root itself) as {pid: exe}.

    Windows reuses process IDs, and a process keeps the ID of a parent that has ended. A process that started
    before its supposed parent therefore belongs to an earlier owner of that ID (once, a user's Discord looked
    like a child of the shell's WebView2), so it is left out."""
    table = processes()
    found, frontier = {}, [root_pid]
    while frontier:
        parent = frontier.pop()
        parent_start = started(parent)
        for pid, (ppid, exe) in table.items():
            if ppid != parent or pid in found or pid == root_pid:
                continue
            child_start = started(pid)
            if parent_start is not None and child_start is not None and child_start < parent_start:
                continue
            found[pid] = exe
            frontier.append(pid)
    return found


class Watched:
    """A handle opened while the process is known to be ours, so its end is observed
    exactly, even if Windows later reuses the PID."""

    def __init__(self, pid, exe):
        self.pid, self.exe = pid, exe
        self.handle = kernel32.OpenProcess(SYNCHRONIZE_QUERY, False, pid)

    def alive(self):
        return bool(self.handle) and kernel32.WaitForSingleObject(self.handle, 0) == 0x102  # WAIT_TIMEOUT

    def stop(self):
        if self.alive():
            kernel32.TerminateProcess(self.handle, 1)

    def close(self):
        if self.handle:
            kernel32.CloseHandle(self.handle)
            self.handle = None


def window_of(pid):
    found = []
    callback = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def visit(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        title = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, title, 256)
        if owner.value == pid and user32.IsWindowVisible(hwnd) and title.value == "Distill":
            found.append(hwnd)
        return True

    user32.EnumWindows(callback(visit), 0)
    return found[0] if found else None


def kill_on_close_job():
    """A Job Object for an engine this script starts itself (the recovery run)."""

    class Limits(ctypes.Structure):
        _fields_ = [("a", ctypes.c_int64), ("b", ctypes.c_int64), ("LimitFlags", wt.DWORD), ("c", ctypes.c_size_t),
                    ("d", ctypes.c_size_t), ("e", wt.DWORD), ("f", ctypes.c_size_t), ("g", wt.DWORD), ("h", wt.DWORD),
                    ("io", ctypes.c_uint64 * 6), ("i", ctypes.c_size_t), ("j", ctypes.c_size_t),
                    ("k", ctypes.c_size_t), ("l", ctypes.c_size_t)]

    job = kernel32.CreateJobObjectW(None, None)
    limits = Limits()
    limits.LimitFlags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    assert kernel32.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits)), ctypes.get_last_error()
    return job


def listening_port(pid, deadline):
    query = f"(Get-NetTCPConnection -State Listen -OwningProcess {pid} -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty LocalPort)"
    while time.monotonic() < deadline:
        out = subprocess.run(["powershell", "-NoProfile", "-Command", query], capture_output=True, text=True, timeout=30).stdout.strip()
        if out.isdigit():
            return int(out)
        time.sleep(0.5)
    raise AssertionError(f"engine {pid} has no listening port")


class Api:
    def __init__(self, port):
        self.port = port
        page = self.call("GET", "/", raw=True)
        self.token = re.search(r'name="distill-token" content="([0-9a-f]{64})"', page).group(1)

    def call(self, method, path, body=None, raw=False):
        # AdGuard on the development machine has reset loopback connections; a reset
        # before any reply is retried (a job POST is matched to its URL, so no duplicate).
        for attempt in range(3):
            try:
                return self.once(method, path, body, raw)
            except ConnectionResetError:
                print(f"  note: connection reset on {method} {path} (attempt {attempt + 1}); retrying")
                if method == "POST" and path == "/api/jobs":
                    found = [job for job in self.once("GET", "/api/jobs", None, False).get("jobs", []) if job.get("input", {}).get("url") == body.get("url")]
                    if found:
                        return {"job": found[0]}
                time.sleep(1)
        return self.once(method, path, body, raw)

    def once(self, method, path, body, raw):
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=30)
        headers = {"Connection": "close"}
        data = None
        if method != "GET":
            headers["x-distill"] = self.token
        if body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        connection.request(method, path, body=data, headers=headers)
        response = connection.getresponse()
        text = response.read().decode("utf-8", "replace")
        connection.close()
        if raw:
            return text
        assert response.status < 300, f"{method} {path} -> {response.status} {text[:300]}"
        return json.loads(text)


def wait_for(what, check, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(0.25)
    raise AssertionError(f"timed out: {what}")


def stub_pids(folder, name):
    return {int(path.stem.rsplit("-", 1)[1]) for path in folder.glob(f"{name}-*.pid")}


def build_stubs(work):
    stubs = work / "stubs"
    stubs.mkdir()
    built = stubs / "yt-dlp.exe"
    subprocess.run(["rustc", "-O", "--edition", "2021", str(ROOT / "tests_app" / "lifecycle_stub.rs"), "-o", str(built)],
                   check=True, cwd=stubs, capture_output=True)
    shutil.copyfile(built, stubs / "ffmpeg.exe")
    return stubs


def environment(args, work, stubs, pids, library):
    env = os.environ.copy()
    for name in ("DISTILL_WORKER", "DISTILL_TRANSCRIBE", "DISTILL_FFPROBE", "DISTILL_MODEL_DIR"):
        env.pop(name, None)
    env.update({
        "DISTILL_ENGINE": str(args.engine),
        "DISTILL_UI": str(ROOT / "distill" / "web"),
        "DISTILL_DATA_DIR": str(library),
        "DISTILL_CONFIG_DIR": str(work / "config"),
        "DISTILL_TEST_FIXTURES": "1",  # in-memory credentials, fixture AI, captions fail without network
        "DISTILL_YTDLP": str(stubs / "yt-dlp.exe"),
        "DISTILL_FFMPEG": str(stubs / "ffmpeg.exe"),
        "DISTILL_STUB_PIDS": str(pids),
        "DISTILL_STUB_CHILD_OF_YT_DLP": str(stubs / "ffmpeg.exe"),
    })
    return env


def start_job(api, pids):
    """A YouTube job: fixture captions fail, the owner approves audio, and the worker
    starts yt-dlp (the stub), which starts ffmpeg (the stub)."""
    api.call("PUT", "/api/credentials/soniox", {"key": "lifecycle-test-key"})
    job = api.call("POST", "/api/jobs", {"url": VIDEO})
    job_id = job.get("id") or job.get("job", {}).get("id")
    waiting = wait_for("job waits for audio approval",
                       lambda: (lambda row: row if row["state"] == "awaiting_approval" else None)(api.call("GET", f"/api/jobs/{job_id}")), 60)
    print(f"  job {job_id}: awaiting_approval, provider {waiting['approval'].get('provider')}")
    api.call("POST", f"/api/jobs/{job_id}/approve", {"approved": True, "free_account_confirmed": True, "paid_usage_approved": True})
    wait_for("yt-dlp and ffmpeg stubs run", lambda: stub_pids(pids, "yt-dlp") and stub_pids(pids, "ffmpeg"), 60)
    row = api.call("GET", f"/api/jobs/{job_id}")
    print(f"  job {job_id}: {row['state']}, attempts {row['attempts']}, stage {row['progress'].get('stage')}")
    return job_id


def library_check(library, job_id):
    database = library / "library.sqlite3"
    wal = Path(str(database) + "-wal")
    wal_size = wal.stat().st_size if wal.exists() else None
    connection = sqlite3.connect(database)
    integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
    state, attempts, lease, approval = connection.execute(
        "SELECT state, attempts, lease_until, approval FROM jobs WHERE id=?", (job_id,)).fetchone()
    connection.close()
    print(f"  library: integrity_check={integrity}, wal bytes before open={wal_size}, job state={state}, attempts={attempts}, lease_until={'set' if lease else 'none'}, approved={json.loads(approval or '{}').get('approved')}")
    return integrity == "ok", attempts, wal_size


def recover(args, env, pids, job_id, attempts_before):
    """Restart the engine with its worker, as the shell would, and wait for the
    interrupted job to be claimed again when its 90-second lease ends."""
    before = stub_pids(pids, "yt-dlp")
    env = dict(env, DISTILL_WORKER="1")
    job_object = kill_on_close_job()
    engine = subprocess.Popen([str(args.engine), "--ui", env["DISTILL_UI"], "--exit-on-stdin-close"], env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, creationflags=0x08000000)
    assert kernel32.AssignProcessToJobObject(job_object, int(engine._handle)), ctypes.get_last_error()
    watched = []
    try:
        line = engine.stdout.readline().decode().strip()
        assert line.startswith("READY "), line
        api = Api(int(line.split()[1]))
        api.call("PUT", "/api/credentials/soniox", {"key": "lifecycle-test-key"})  # memory only, lost at exit
        started = time.monotonic()
        row = wait_for("the restarted worker reclaims the job",
                       lambda: (lambda r: r if r["attempts"] > attempts_before and r["state"] in ("retrieving", "transcribing") else None)(api.call("GET", f"/api/jobs/{job_id}")),
                       args.lease_wait)
        again = wait_for("the reclaimed job starts yt-dlp again", lambda: stub_pids(pids, "yt-dlp") - before, 30)
        print(f"  recovered after {time.monotonic() - started:.0f}s: state={row['state']}, attempts={row['attempts']}, new yt-dlp pid(s)={sorted(again)}")
        watched = [Watched(pid, exe) for pid, exe in tree(engine.pid).items()]
        ok = True
    finally:
        engine.stdin.close()
        try:
            engine.wait(10)
        except subprocess.TimeoutExpired:
            engine.kill()
        kernel32.CloseHandle(job_object)  # ends the stubs the engine left behind
        time.sleep(1)
        for process in watched:
            if process.alive():
                print(f"  recovery cleanup: {process.exe} {process.pid} still running; stopping it")
                process.stop()
            process.close()
    return ok


def run(args, work, stubs, mode):
    print(f"[{mode}] {'WM_CLOSE to the window' if mode == 'close' else 'TerminateProcess on the shell'}")
    library = work / f"library-{mode}"
    pids = work / f"pids-{mode}"
    pids.mkdir()
    env = environment(args, work, stubs, pids, library)
    shell = subprocess.Popen([str(args.shell)], env=env, cwd=work)
    watched = []
    try:
        hwnd = wait_for("the Distill window opens", lambda: window_of(shell.pid), 30)
        engine = wait_for("the engine starts", lambda: next((pid for pid, exe in tree(shell.pid).items() if exe == "distill-engine.exe"), None), 15)
        api = Api(listening_port(engine, time.monotonic() + 20))
        job_id = start_job(api, pids)
        time.sleep(1)
        ours = tree(shell.pid)
        watched = [Watched(pid, exe) for pid, exe in ours.items()]
        shell_handle = Watched(shell.pid, "distill.exe")
        named = sorted(f"{exe}:{pid}" for pid, exe in ours.items() if exe in TOOLS)
        print(f"  live before close: {named} (+{len(ours) - len(named)} webview/other descendants)")
        assert any(exe == "yt-dlp.exe" for exe in ours.values()) and any(exe == "ffmpeg.exe" for exe in ours.values())
        if mode == "close":
            user32.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE
        else:
            shell.kill()  # TerminateProcess: no cleanup code in the shell runs
        shell.wait(30)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and any(process.alive() for process in watched):
            time.sleep(0.2)
        survivors = [f"{process.exe}:{process.pid}" for process in watched if process.alive()]
        tool_survivors = [name for name in survivors if name.split(":")[0] in TOOLS]
        print(f"  shell exit code {shell.returncode}; shell alive={shell_handle.alive()}; survivors={survivors or 'none'}")
        shell_handle.close()
        clean, attempts, wal_size = library_check(library, job_id)
        # Brief risk 20.5: a normal close lets the engine close its database, so the
        # write-ahead log is folded into library.sqlite3 (a copy of that file alone is current).
        checkpointed = not wal_size if mode == "close" else None
        recovered = recover(args, env, pids, job_id, attempts) if args.lease_wait > 0 else None
        passed = not survivors and clean and recovered is not False and checkpointed is not False
        print(f"  RESULT {mode}: {'PASS' if passed else 'FAIL'} (no {'/'.join(TOOLS)} child left: {not tool_survivors}; all descendants ended: {not survivors}; integrity ok: {clean}; checkpointed on close: {checkpointed}; job recovered: {recovered})")
        return passed
    finally:
        if shell.poll() is None:
            shell.kill()
        for process in watched:
            if process.alive():
                process.stop()
            process.close()


def run_alone(args, work, stubs, mode):
    """Brief risk 20.4: an engine outside the shell's Job Object (the shell failed
    before attaching it, or the engine runs on its own). When its stdin closes it
    exits; its tools must end with it."""
    print("[alone] engine without the shell's Job Object; its stdin is closed")
    library = work / "library-alone"
    pids = work / "pids-alone"
    pids.mkdir()
    env = dict(environment(args, work, stubs, pids, library), DISTILL_WORKER="1")
    engine = subprocess.Popen([str(args.engine), "--ui", env["DISTILL_UI"], "--exit-on-stdin-close"], env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, creationflags=0x08000000)
    watched = []
    try:
        line = engine.stdout.readline().decode().strip()
        assert line.startswith("READY "), line
        api = Api(int(line.split()[1]))
        job_id = start_job(api, pids)
        time.sleep(1)
        ours = tree(engine.pid)
        watched = [Watched(pid, exe) for pid, exe in ours.items()]
        print(f"  live before close: {sorted(f'{exe}:{pid}' for pid, exe in ours.items())}")
        engine.stdin.close()
        engine.wait(10)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and any(process.alive() for process in watched):
            time.sleep(0.2)
        survivors = [f"{process.exe}:{process.pid}" for process in watched if process.alive()]
        print(f"  engine exit code {engine.returncode}; survivors={survivors or 'none'}")
        clean, _, _ = library_check(library, job_id)
        passed = not survivors and clean
        print(f"  RESULT alone: {'PASS' if passed else 'FAIL'} (tools ended with the engine: {not survivors}; integrity ok: {clean})")
        return passed
    finally:
        if engine.poll() is None:
            engine.kill()
        for process in watched:
            if process.alive():
                process.stop()
            process.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--shell", type=Path, required=True)
    parser.add_argument("--engine", type=Path, required=True, help="engine built with --features test-fixtures")
    parser.add_argument("--mode", choices=("close", "kill", "alone", "all"), default="all")
    parser.add_argument("--lease-wait", type=int, default=150, help="seconds to wait for the reclaim; 0 skips recovery")
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    assert sys.platform == "win32", "Windows only"
    work = Path(tempfile.mkdtemp(prefix="distill-lifecycle-"))
    print(f"work folder {work}")
    try:
        stubs = build_stubs(work)
        modes = ("close", "kill", "alone") if args.mode == "all" else (args.mode,)
        results = {mode: (run_alone if mode == "alone" else run)(args, work, stubs, mode) for mode in modes}
    finally:
        if not args.keep:
            shutil.rmtree(work, ignore_errors=True)
    print("OVERALL", "PASS" if all(results.values()) else "FAIL", results)
    return 0 if all(results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
