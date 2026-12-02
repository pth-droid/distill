"""Windows desktop lifecycle smoke test using an isolated, empty library."""
import ctypes
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request

root = Path(__file__).resolve().parents[2]
shell = root / 'rust/src-tauri/target/debug/distill.exe'
engine = root / 'rust/engine/target/debug/distill-engine.exe'
portable = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None
if portable:
    shell = portable / 'distill.exe'
user32 = ctypes.windll.user32
user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
kernel32 = ctypes.windll.kernel32
kernel32.OpenProcess.restype = ctypes.c_void_p
kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
kernel32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_ulong]

def window_for(pid):
    result = []
    callback_type = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def visit(hwnd, _):
        owner = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        title = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(ctypes.c_void_p(hwnd), title, len(title))
        if owner.value == pid and user32.IsWindowVisible(hwnd) and title.value == 'Distill': result.append(hwnd)
        return True
    user32.EnumWindows(callback_type(visit), 0)
    return result[0] if result else None

def child_of(pid):
    query = f"Get-CimInstance Win32_Process -Filter 'ParentProcessId={pid}' | Select-Object ProcessId,Name | ConvertTo-Json -Compress"
    result = subprocess.run(['powershell', '-NoProfile', '-Command', query], capture_output=True, text=True, check=True, timeout=10)
    if not result.stdout.strip(): return None
    data = json.loads(result.stdout)
    for item in data if isinstance(data, list) else [data]:
        if item['Name'].lower() == 'distill-engine.exe': return item['ProcessId']
    return None

with tempfile.TemporaryDirectory() as folder:
    db = sqlite3.connect(Path(folder) / 'library.sqlite3')
    db.executescript('CREATE TABLE generations(id TEXT); CREATE TABLE library_location(destination TEXT);')
    db.close()
    env = os.environ.copy()
    env['DISTILL_DATA_DIR'] = folder
    if portable:
        env.pop('DISTILL_ENGINE', None)
        env.pop('DISTILL_UI', None)
    else:
        env.update(DISTILL_ENGINE=str(engine), DISTILL_UI=str(root / 'rust/ui'))
    for force in (False, True):
        process = subprocess.Popen([str(shell)], env=env, cwd=folder if portable else root)
        handle = None
        try:
            deadline = time.monotonic() + 20
            hwnd = None
            while time.monotonic() < deadline and process.poll() is None:
                hwnd = window_for(process.pid)
                if hwnd: break
                time.sleep(.1)
            assert hwnd, 'Desktop window did not open'
            pid = child_of(process.pid)
            assert pid, 'Engine child not found'
            query = f"(Get-NetTCPConnection -State Listen -OwningProcess {pid} | Select-Object -First 1 -ExpandProperty LocalPort)"
            port = subprocess.run(['powershell', '-NoProfile', '-Command', query], capture_output=True, text=True, check=True, timeout=15).stdout.strip()
            assert port.isdigit(), 'Engine port not found'
            with urllib.request.urlopen('http://127.0.0.1:' + port, timeout=5) as response:
                assert 'thư viện thử nghiệm' in response.read().decode('utf-8')
            handle = kernel32.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
            assert handle, 'Cannot observe engine process'
            if force: process.kill()
            else: user32.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE
            process.wait(timeout=10)
            assert kernel32.WaitForSingleObject(handle, 5000) == 0, 'Engine survived desktop exit'
        finally:
            if process.poll() is None: process.kill(); process.wait()
            if handle: kernel32.CloseHandle(handle)
    fake = Path(folder) / 'fake-engine.exe'
    subprocess.run(['rustc', str(root / 'rust/tests/fake_engine.rs'), '-o', str(fake)], check=True, timeout=30)
    pid_file = Path(folder) / 'fake.pid'
    env.update(DISTILL_ENGINE=str(fake), DISTILL_UI=str(root / 'rust/ui'), DISTILL_FAKE_PID=str(pid_file))
    for timeout in (False, True):
        if pid_file.exists(): pid_file.unlink()
        if timeout: env['DISTILL_FAKE_TIMEOUT'] = '1'
        process = subprocess.Popen([str(shell)], env=env, cwd=folder, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 10
            while not pid_file.exists() and time.monotonic() < deadline: time.sleep(.05)
            assert pid_file.exists(), 'Fake engine did not start'
            pid = int(pid_file.read_text())
            handle = kernel32.OpenProcess(0x00100000, False, pid)
            try:
                process.wait(timeout=25)
                if handle: assert kernel32.WaitForSingleObject(handle, 5000) == 0, 'Failed engine survived'
            finally:
                if handle: kernel32.CloseHandle(handle)
        finally:
            if process.poll() is None: process.kill(); process.wait()
print('Desktop window, shutdown, invalid readiness and startup timeout: passed')
