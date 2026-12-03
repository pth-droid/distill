"""Read-only compatibility smoke test; run after building the debug engine."""
import hashlib
import json
import re
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import sys
import urllib.error
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from distill.storage import Store
from distill.looks import with_custom_look
from distill.app import public_job
EXE = ROOT / 'rust/engine/target/debug/distill-engine.exe'

def get(url):
    with urllib.request.urlopen(url, timeout=5) as response:
        return response.status, response.headers, response.read()

def status(url):
    try:
        return get(url)[0]
    except urllib.error.HTTPError as error:
        return error.code

with tempfile.TemporaryDirectory() as temp:
    root = Path(temp) / 'library'
    store = Store(root)
    page = root / 'jobs' / 'sample' / 'page.html'
    page.parent.mkdir(parents=True)
    page.write_text('<!doctype html><meta charset="utf-8"><h1>Trang kiểm thử</h1>', encoding='utf-8')
    outside = Path(temp) / 'outside.html'
    outside.write_text('private', encoding='utf-8')
    with store.connection() as con:
        for job, title, language, target in [('one', 'Bài học', 'vi', str(page.relative_to(root))), ('two', 'English', 'en', str(outside))]:
            con.execute("INSERT INTO jobs(id,state,input,created_at,updated_at) VALUES(?, 'complete','{}','2026','2026')", (job,))
            con.execute("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)", (job, job, job, title, 'Example', language, 'codex', '', target, '{}', '2026'))
    store.save_look('forest', {'light': {'accent': '#123456'}, 'dark': {'ink': '#abcdef'}, 'display': 'bricolage'})
    store.save_settings({'language': 'en', 'api_connections': {'selfhost': {'model': 'example'}, 'custom': {'model': 'example'}}})
    # Compare the actual Python contract and Rust's result, not a hand-written expected shape.
    expected = store.library('Bài', 'vi')
    before = hashlib.sha256((root / 'library.sqlite3').read_bytes()).digest()
    env = os.environ.copy()
    env['DISTILL_DATA_DIR'] = str(root)
    proc = subprocess.Popen([str(EXE), '--ui', str(ROOT / 'rust/ui')], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env, cwd=ROOT)
    try:
        ready = proc.stdout.readline().strip()
        assert ready.startswith('READY '), ready
        url = 'http://127.0.0.1:' + ready.split()[1]
        params = urllib.parse.urlencode({'q': 'Bài', 'language': 'vi'})
        actual = json.loads(get(url + '/api/library?' + params)[2])['generations']
        assert actual == expected, (actual, expected)
        assert json.loads(get(url + '/api/rust/preferences')[2])['preferences'] == store.settings()
        assert json.loads(get(url + '/api/jobs')[2])['jobs'] == [public_job(job) for job in store.list_jobs()]
        assert json.loads(get(url + '/api/jobs/one')[2]) == public_job(store.get_job('one'))
        assert status(url + '/api/jobs/missing') == 404
        code, headers, contents = get(url + '/api/generations/one/page')
        assert code == 200 and contents == page.read_bytes()
        assert 'sandbox allow-scripts' in headers['Content-Security-Policy']
        export_status, export_headers, exported = get(url + '/api/generations/one/export')
        assert export_status == 200 and 'attachment;' in export_headers['Content-Disposition'] and exported == contents
        assert 'learning-page-one.html' in export_headers['Content-Disposition']
        deck = '<html data-look="forest"><head></head><body>Deck</body></html>'
        page.write_text(deck, encoding='utf-8')
        with store.connection() as con:
            con.execute("UPDATE generations SET metadata=? WHERE id='one'", (json.dumps({'output_format':'lecture'}),))
        before = hashlib.sha256((root / 'library.sqlite3').read_bytes()).digest()
        assert 'lecture-slides-one.html' in get(url + '/api/generations/one/export')[1]['Content-Disposition']
        actual_deck = get(url + '/api/generations/one/page')[2].decode('utf-8')
        # Local AdGuard may inject its own script into HTML responses on this machine.
        actual_deck = re.sub(r'<script\b[^>]*src="//local\.adguard\.org\?[^" ]*"[^>]*></script>', '', actual_deck)
        expected_deck = with_custom_look(deck, store.custom_looks())
        if actual_deck != expected_deck:
            mismatch = next((i for i, pair in enumerate(zip(actual_deck, expected_deck)) if pair[0] != pair[1]), min(len(actual_deck), len(expected_deck)))
            raise AssertionError(f'Deck differs at {mismatch}: {actual_deck[mismatch:mismatch+100]!r} != {expected_deck[mismatch:mismatch+100]!r}')
        assert status(url + '/api/generations/two/page') == 403
        assert status(url + '/api/generations/two/export') == 403
        assert status(url + '/api/generations/missing/page') == 404
        page.unlink()
        assert status(url + '/api/generations/one/page') == 410
        page.write_text('<h1>Trang kiểm thử</h1>', encoding='utf-8')
        subprocess.run(['node', str(ROOT / 'rust/tests/verify_ui.cjs'), url], cwd=ROOT, check=True, timeout=30)
        proc.stdin.close()
        assert proc.wait(timeout=5) == 0
        assert hashlib.sha256((root / 'library.sqlite3').read_bytes()).digest() == before
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        proc.stdout.close()
        proc.stderr.close()
print('Python contract, read-only page access, safety, UI and shutdown: passed')
