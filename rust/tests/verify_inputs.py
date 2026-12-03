"""Compare Rust source-link validation with Python on an isolated corpus."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root))
from distill.ingest import CaptionError, parse_youtube_id, _subtitle_snippets
from distill.models import Transcript

cases = ['d1X7LgYpRds', ' d1X7LgYpRds ', '-oladUKkhgo', 'https://youtu.be/d1X7LgYpRds?t=3',
         'youtube.com/watch?v=d1X7LgYpRds', 'https://www.youtube.com/watch?v=&v=d1X7LgYpRds',
         'http://music.youtube.com:443/live/d1X7LgYpRds/', 'https://m.youtube.com/embed/d1X7LgYpRds',
         'https://youtube.com.evil.test/watch?v=d1X7LgYpRds', 'https://user@youtube.com/watch?v=d1X7LgYpRds',
         'https://youtube.com:400/watch?v=d1X7LgYpRds', 'https://youtu.be/d1X7LgYpRds/extra',
         'ftp://youtube.com/watch?v=d1X7LgYpRds', 'https://www.youtube.com/shorts/d1X7LgYpRds/extra', 'not-a-video']
rows = []
for item in cases:
    try: value = parse_youtube_id(item)
    except CaptionError: value = None
    rows.append((item, value))
with tempfile.TemporaryDirectory() as temp:
    fixture = Path(temp) / 'input.json'
    fixture.write_text(json.dumps(rows, ensure_ascii=False), encoding='utf-8')
    env = os.environ.copy(); env['DISTILL_INPUT_FIXTURE'] = str(fixture)
    subprocess.run(['cargo', 'test', '--locked', '--manifest-path', 'rust/engine/Cargo.toml', 'ingest::tests::matches_python_cases', '--', '--exact', '--ignored'], cwd=root, env=env, check=True)
    subtitles = ['WEBVTT\n\nNOTE ignored\nnot a cue\n\n00:01.200 --> 00:03.400 align:start\n<v Mai>Xin &amp; chào</v>\n\n00:04.000 --> 00:05.000\n<b>Next</b> line\n',
                 '1\r\n00:00:01,500 --> 00:00:02,750\r\nTiếng Việt\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nSecond\r\n',
                 '00:61.00 --> 01:00.00\nInvalid\n', '00:00.00 --> 00:01.00\n<i></i>\n']
    rows = []
    for item in subtitles:
        try: value = _subtitle_snippets(item)
        except (ValueError, IndexError): value = None
        rows.append((item, value))
    fixture.write_text(json.dumps(rows, ensure_ascii=False), encoding='utf-8')
    env['DISTILL_SUBTITLE_FIXTURE'] = str(fixture)
    subprocess.run(['cargo', 'test', '--locked', '--manifest-path', 'rust/engine/Cargo.toml', 'ingest::tests::matches_python_subtitles', '--', '--exact', '--ignored'], cwd=root, env=env, check=True)
    validation = subtitles + ['00:02.000 --> 00:01.000\nReversed\n']
    rows = []
    for item in validation:
        try:
            Transcript(source_id='fixture', snippets=_subtitle_snippets(item))
            valid = True
        except ValueError:
            valid = False
        rows.append((item, valid))
    fixture.write_text(json.dumps(rows, ensure_ascii=False), encoding='utf-8')
    env['DISTILL_VALIDATE_FIXTURE'] = str(fixture)
    subprocess.run(['cargo', 'test', '--locked', '--manifest-path', 'rust/engine/Cargo.toml', 'ingest::tests::matches_python_subtitle_validation', '--', '--exact', '--ignored'], cwd=root, env=env, check=True)
print('Rust and Python source-link cases match')
