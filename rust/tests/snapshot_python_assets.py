"""Refresh migration snapshots from Python; Rust runtime does not invoke this."""
import json
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root))
from distill.config import DEFAULT_SETTINGS
from distill.looks import BODY_FONTS, DISPLAY_FONTS, designed_looks, font_face, font_stack, look_blocks

engine = root / 'rust/engine'
assets = {
    'blocks': look_blocks(),
    'designed': designed_looks(),
    'fonts': {
        'display': {name: font_stack('display', name) for name in DISPLAY_FONTS},
        'sans': {name: font_stack('sans', name) for name in BODY_FONTS},
    },
    'embedded': {'Bricolage Grotesque': font_face('Bricolage Grotesque')},
}
(engine / 'look-assets.json').write_text(json.dumps(assets, ensure_ascii=False, separators=(',', ':')), encoding='utf-8')
(engine / 'default-settings.json').write_text(json.dumps(DEFAULT_SETTINGS, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
