"""Compare isolated Rust queue operations against Python on identical libraries."""
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from unittest.mock import patch

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root))
from distill.storage import Store

def prepare(path):
    store = Store(path)
    with store.connection() as con:
        for ident, created in [('first', '1'), ('second', '2')]:
            con.execute("INSERT INTO jobs(id,state,input,created_at,updated_at) VALUES(?,'queued','{}',?,'stamp')", (ident, created))
    return store

def snapshot(path):
    db = sqlite3.connect(path / 'library.sqlite3')
    try:
        return (db.execute('SELECT id,state,lease_owner,lease_until,heartbeat,cancel_requested,attempts,updated_at FROM jobs ORDER BY id').fetchall(),
                db.execute('SELECT job_id,name,value,updated_at FROM checkpoints ORDER BY job_id,name').fetchall())
    finally:
        db.close()

with tempfile.TemporaryDirectory() as temporary:
    base = Path(temporary)
    python_store = prepare(base / 'python')
    prepare(base / 'rust')
    with patch('distill.storage.utcnow', return_value='stamp'), patch('distill.storage.time.time', return_value=100.0):
        assert python_store.claim_job('fixture-owner', 60)['id'] == 'first'
    with patch('distill.storage.utcnow', return_value='stamp'), patch('distill.storage.time.time', return_value=110.0):
        assert python_store.heartbeat('first', 'fixture-owner', 60)
        python_store.checkpoint('first', 'source', {'ok': True}, expected_owner='fixture-owner')
        python_store.cancel('first')
        python_store.release('first', 'fixture-owner')
    with patch('distill.storage.utcnow', return_value='stamp'), patch('distill.storage.time.time', return_value=200.0):
        assert python_store.claim_job('next-owner', 60)['id'] == 'second'
    env = os.environ.copy()
    env['DISTILL_QUEUE_FIXTURE'] = str(base / 'rust/library.sqlite3')
    subprocess.run(['cargo', 'test', '--locked', '--manifest-path', 'rust/engine/Cargo.toml', 'queue::tests::python_fixture_claim', '--', '--exact', '--ignored'], cwd=root, env=env, check=True)
    assert snapshot(base / 'rust') == snapshot(base / 'python')
print('Rust and Python queue fixture results match')
