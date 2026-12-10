"""Draws the synthetic storyboard fixtures of `storyboard.rs` and `screen_fetch.rs`.

Every picture here is drawn by this script: no picture comes from a video.
Needs Python with Pillow and numpy, and FFmpeg on PATH. Run it from this folder:
    python make_synthetic.py
It writes:
    synthetic_sheet.webp      one 960x540 WebP sheet of 3x3 tiles (320x180 each)
    synthetic_samples.zip     sheet.y4m (the sheet as FFmpeg decodes it to raw 4:2:0) and
                              small.bin (Pillow's 80x36 grey picture of each tile, 9 x 2880 bytes)
    synthetic_expected.json   what Pillow and numpy give for the sheet, with the method of the
                              V0a measurement (features.py, rule.py, summarise.py): the SHA-256 of
                              the RGB pixels, the measures of each tile, stretches, candidates and
                              the repeat check
The tiles, in order: slide A, A with a small change, table B, B with a small change, a
photo-like picture, slide A again, A again with a small change, slide C, C with a small change.
"""
import hashlib
import io
import json
import math
import subprocess
import zipfile

import numpy as np
from PIL import Image, ImageDraw

W, H = 320, 180


def slide_a(mark):
    im = Image.new("RGB", (W, H), (18, 22, 40))
    d = ImageDraw.Draw(im)
    d.rectangle((16, 12, 200, 24), fill=(240, 240, 240))
    for row in range(6):
        y = 40 + row * 14
        for word in range(7):
            x = 16 + word * 22
            d.rectangle((x, y, x + 15 + (word * 3 + row) % 5, y + 5), fill=(200, 205, 215))
    for bar, height in enumerate((30, 55, 42, 70, 24)):
        d.rectangle((200 + bar * 22, 130 - height, 214 + bar * 22, 130), fill=(255, 150, 40))
    d.line((196, 131, 312, 131), fill=(240, 240, 240))
    if mark:
        d.rectangle((16 + mark * 6, 128, 30 + mark * 6, 134), fill=(255, 80, 80))
    return im


def table_b(mark):
    im = Image.new("RGB", (W, H), (245, 245, 240))
    d = ImageDraw.Draw(im)
    d.rectangle((10, 8, 180, 20), fill=(30, 30, 30))
    for row in range(8):
        y = 30 + row * 14
        d.line((10, y, 310, y), fill=(60, 60, 60))
        for column in range(5):
            x = 14 + column * 60
            d.rectangle((x, y + 4, x + 30 + (row * 7 + column * 5) % 20, y + 9), fill=(40, 40, 40))
    for column in range(6):
        d.line((10 + column * 60, 30, 10 + column * 60, 128), fill=(60, 60, 60))
    if mark:
        d.rectangle((72, 60, 126, 71), fill=(250, 220, 90))
    return im


def slide_c(mark):
    im = Image.new("RGB", (W, H), (10, 60, 50))
    d = ImageDraw.Draw(im)
    for digit in range(4):
        x = 40 + digit * 60
        d.rectangle((x, 40, x + 44, 110), outline=(255, 255, 255), width=6)
        d.line((x, 75, x + 44, 75), fill=(255, 255, 255), width=6)
    for word in range(9):
        d.rectangle((40 + word * 26, 130, 60 + word * 26, 137), fill=(180, 230, 210))
    if mark:
        d.rectangle((280, 20, 300, 30), fill=(255, 200, 0))
    return im


def photo():
    a = np.zeros((H, W, 3), np.float64)
    y, x = np.mgrid[0:H, 0:W]
    a[..., 0] = 128 + 90 * np.sin(x / 37.0) * np.cos(y / 29.0)
    a[..., 1] = 110 + 80 * np.sin((x + y) / 53.0)
    a[..., 2] = 90 + 70 * np.cos(x / 61.0 - y / 43.0)
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8))


TILES = [slide_a(0), slide_a(1), table_b(0), table_b(1), photo(), slide_a(2), slide_a(3), slide_c(0), slide_c(1)]


def feats(tile):
    """edge, ncol, top3 as V0a's features.py computes them."""
    a = np.asarray(tile).astype(np.int16)
    g = np.asarray(tile.convert("L")).astype(np.float32)
    edge = float(((np.abs(np.diff(g, axis=1)) > 40).sum() + (np.abs(np.diff(g, axis=0)) > 40).sum()) / g.size)
    q = a >> 4
    codes = (q[..., 0] * 256 + q[..., 1] * 16 + q[..., 2]).ravel()
    cnt = np.bincount(codes, minlength=4096)
    ncol = int((cnt >= 0.002 * codes.size).sum())
    top3 = float(np.sort(cnt)[-3:].sum() / codes.size)
    return round(edge, 4), ncol, round(top3, 3)


def small(tile):
    return np.asarray(tile.convert("L").crop((0, 0, 320, 144)).resize((80, 36), Image.BILINEAR)).astype(np.float32)


def main():
    sheet = Image.new("RGB", (3 * W, 3 * H))
    for index, tile in enumerate(TILES):
        sheet.paste(tile, ((index % 3) * W, (index // 3) * H))
    data = io.BytesIO()
    sheet.save(data, "WEBP", quality=70, method=4)
    open("synthetic_sheet.webp", "wb").write(data.getvalue())
    # From here on everything is measured on the decoded WebP, as the app sees it.
    decoded = Image.open("synthetic_sheet.webp").convert("RGB")
    y4m = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-f", "webp_pipe", "-i", "synthetic_sheet.webp",
         "-frames:v", "1", "-f", "yuv4mpegpipe", "-pix_fmt", "yuv420p", "pipe:1"],
        capture_output=True, check=True).stdout
    tiles, smalls, previous = [], [], None
    for index in range(9):
        box = ((index % 3) * W, (index // 3) * H, (index % 3) * W + W, (index // 3) * H + H)
        tile = decoded.crop(box)
        edge, ncol, top3 = feats(tile)
        s = small(tile)
        diff = None if previous is None else round(float(np.abs(s - previous).mean()), 2)
        previous = s
        smalls.append(s)
        tiles.append([edge, ncol, top3, diff])
    slide = [(t[0] >= 0.11 and t[1] <= 90) or (t[2] >= 0.40 and t[0] >= 0.02) for t in tiles]
    stretches, current = [], None
    for k, t in enumerate(tiles):
        if slide[k] and current is not None and t[3] is not None and t[3] < 6.0:
            current.append(k)
        else:
            if current:
                stretches.append(current)
            current = [k] if slide[k] else None
    if current:
        stretches.append(current)
    candidates = [s[-1] for s in stretches if len(s) >= 2]
    seen, kept = [], []
    for c in candidates:
        if all(float(np.abs(smalls[c] - smalls[b]).mean()) >= 6 for b in seen):
            kept.append(c)
        seen.append(c)
    assert slide == [True, True, True, True, False, True, True, True, True], (slide, tiles)
    assert candidates == [1, 3, 6, 8] and kept == [1, 3, 8], (stretches, candidates, kept, tiles)
    expected = {
        "source": "drawn by make_synthetic.py; measured with Pillow %s and numpy as V0a did" % Image.__version__,
        "width": decoded.width, "height": decoded.height,
        "rgb_sha256": hashlib.sha256(decoded.tobytes()).hexdigest(),
        "tile_fields": ["edge", "ncol", "top3", "diff"], "tiles": tiles, "slide_like": slide,
        "stretches": stretches, "candidate_tiles": candidates, "after_repeat_check": kept,
    }
    json.dump(expected, open("synthetic_expected.json", "w"), indent=1)
    with zipfile.ZipFile("synthetic_samples.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        z.writestr("sheet.y4m", y4m)
        z.writestr("small.bin", b"".join(s.astype(np.uint8).tobytes() for s in smalls))
    print(json.dumps(expected))


main()
