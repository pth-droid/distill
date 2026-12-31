"""Compare local speech models on the same audio with transcribe-cli (accuracy and speed).

Standard library only. See README.md for the commands.
"""
import argparse
import csv
import json
import os
import platform
import subprocess
import sys
import tarfile
import tempfile
import time
import unicodedata
import urllib.request
import wave
from pathlib import Path

HF = "https://huggingface.co"
MODELS = {
    "qwen3": ("handy-computer/Qwen3-ASR-1.7B-gguf", "Qwen3-ASR-1.7B-Q8_0.gguf"),
    "cohere": ("handy-computer/cohere-transcribe-2.0-gguf", "cohere-transcribe-2.0-Q8_0.gguf"),
}
# The app gives no language to the engine (engine/src/audio.rs, engine_arguments), so "auto" is what the app
# would do today. "hint" tells the model the language. Qwen3 gets no hint, as in the app.
RUNS = [("qwen3", "auto"), ("cohere", "auto"), ("cohere", "hint")]
FLEURS = {"vi": "vi_vn", "en": "en_us"}


def download(url, target):
    if target.exists():
        return
    target.parent.mkdir(parents=True, exist_ok=True)
    partial = target.with_name(target.name + ".part")
    print(f"downloading {target.name}", flush=True)
    urllib.request.urlretrieve(url, partial)
    partial.replace(target)


def fetch(args):
    data = Path(args.data)
    for name, (repo, file) in MODELS.items():
        if name == "qwen3" and args.qwen3:
            continue
        download(f"{HF}/{repo}/resolve/main/{file}", data / "models" / file)
    rows = []
    for language, config in FLEURS.items():
        base = f"{HF}/datasets/google/fleurs/resolve/main/data/{config}"
        table = data / f"{config}.tsv"
        download(f"{base}/test.tsv", table)
        archive = data / f"{config}.tar.gz"
        download(f"{base}/audio/test.tar.gz", archive)
        # One clip per sentence (FLEURS has several speakers per sentence), in the order of the sentence id.
        wanted = {}
        with table.open(encoding="utf-8") as handle:
            for line in csv.reader(handle, delimiter="\t", quoting=csv.QUOTE_NONE):
                wanted.setdefault(int(line[0]), (line[1], line[2]))
        chosen = {file: text for _, (file, text) in sorted(wanted.items())[: args.clips]}
        folder = data / "audio" / language
        folder.mkdir(parents=True, exist_ok=True)
        with tarfile.open(archive) as tar:
            for member in tar:
                name = os.path.basename(member.name)
                if member.isfile() and name in chosen:
                    (folder / name).write_bytes(tar.extractfile(member).read())
        for name, text in chosen.items():
            if (folder / name).exists():
                rows.append((language, f"audio/{language}/{name}", text))
    with (data / "manifest.tsv").open("w", encoding="utf-8", newline="") as handle:
        for row in rows:
            handle.write("\t".join(row) + "\n")
    print(f"{len(rows)} clips listed in {data / 'manifest.tsv'}")


def words(text):
    """Lower case, no punctuation, tone marks kept (they change the meaning in Vietnamese)."""
    text = unicodedata.normalize("NFC", text).lower()
    kept = [c if unicodedata.category(c)[0] in "LMN" else " " for c in text.replace("'", "").replace("\u2019", "")]
    return "".join(kept).split()


def edits(reference, hypothesis):
    row = list(range(len(hypothesis) + 1))
    for i, expected in enumerate(reference, 1):
        previous, row[0] = row[0], i
        for j, got in enumerate(hypothesis, 1):
            previous, row[j] = row[j], min(row[j] + 1, row[j - 1] + 1, previous + (expected != got))
    return row[-1]


def seconds(path):
    with wave.open(str(path), "rb") as audio:
        return audio.getnframes() / audio.getframerate()


def pcm16(source, folder, ffmpeg):
    """transcribe-cli takes 16 kHz mono 16-bit WAV only; anything else goes through FFmpeg."""
    try:
        with wave.open(str(source), "rb") as audio:
            if (audio.getframerate(), audio.getnchannels(), audio.getsampwidth()) == (16000, 1, 2):
                return source
    except (wave.Error, EOFError):
        pass
    target = folder / (f"{abs(hash(str(source)))}.wav")
    subprocess.run(
        [ffmpeg, "-nostdin", "-v", "error", "-y", "-i", str(source), "-ac", "1", "-ar", "16000",
         "-c:a", "pcm_s16le", str(target)],
        check=True,
    )
    return target


def peak_memory_mb(process):
    """Wait for the process and return its largest memory use in MB (None when the system does not say)."""
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes

        class Counters(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
                (f"c{i}", ctypes.c_size_t) for i in range(8)
            ]

        process.wait()
        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        ask = ctypes.windll.kernel32.K32GetProcessMemoryInfo
        ask.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
        if ask(int(process._handle), ctypes.byref(counters), counters.cb):
            return counters.c0 / 1e6  # PeakWorkingSetSize
        return None
    _, status, usage = os.wait4(process.pid, 0)
    process.returncode = os.waitstatus_to_exitcode(status)
    return usage.ru_maxrss / 1000 if platform.system() == "Linux" else usage.ru_maxrss / 1e6


def transcribe(args, model, language, files, work):
    listing = work / "batch.txt"
    listing.write_text("".join(f"{file}\n" for file in files), encoding="utf-8")
    command = [args.cli, "-m", str(model), "--batch", str(listing), "--batch-jsonl", "-q",
               "--backend", args.backend]
    if args.threads:
        command += ["--threads", str(args.threads)]
    if language:
        command += ["-l", language]
    output = work / "out.jsonl"
    started = time.monotonic()
    with output.open("wb") as handle:
        process = subprocess.Popen(command, stdout=handle)
        memory = peak_memory_mb(process)
    wall = time.monotonic() - started
    if process.returncode != 0:
        sys.exit(f"transcribe-cli failed with code {process.returncode}: {' '.join(command)}")
    lines = [json.loads(line) for line in output.read_text(encoding="utf-8").splitlines() if line.startswith("{")]
    return {line["file"]: line for line in lines if "file" in line}, lines, wall, memory


def run(args):
    manifest = Path(args.manifest)
    rows = []
    for line in manifest.read_text(encoding="utf-8-sig").splitlines():
        if line.strip():
            language, file, reference = line.split("\t", 2)
            rows.append((language, (manifest.parent / file).resolve(), reference))
    paths = {"qwen3": args.qwen3, "cohere": args.cohere}
    for name, (_, file) in MODELS.items():
        paths[name] = Path(paths[name] or Path(args.data) / "models" / file).resolve()
        if not paths[name].exists():
            sys.exit(f"Model file not found: {paths[name]}")
    results, details = [], []
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        ready = {file: pcm16(file, work, args.ffmpeg) for _, file, _ in rows}
        for name, mode in RUNS:
            for language in sorted({row[0] for row in rows}):
                group = [row for row in rows if row[0] == language]
                files = [ready[file] for _, file, _ in group]
                answers, lines, wall, memory = transcribe(
                    args, paths[name], language if mode == "hint" else None, files, work)
                wrong = total = failed = 0
                compute = 0.0
                for (_, file, reference), prepared in zip(group, files):
                    answer = answers.get(str(prepared), {})
                    text = answer.get("text")
                    failed += text is None or bool(answer.get("error"))
                    expected = words(reference)
                    count = edits(expected, words(text or ""))
                    wrong += count
                    total += len(expected)
                    compute += sum(answer.get(key, 0) for key in ("mel_ms", "encode_ms", "decode_ms")) / 1000
                    details.append({"model": name, "mode": mode, "language": language, "file": file.name,
                                    "reference": reference, "text": text, "errors": count,
                                    "words": len(expected)})
                audio = sum(seconds(prepared) for prepared in files)
                load = next((line["load_ms"] for line in lines if line.get("type") == "batch_header"), 0) / 1000
                results.append({"model": name, "mode": mode, "language": language, "clips": len(group),
                                "audio_s": round(audio, 1), "wer_percent": round(100 * wrong / total, 2),
                                "speed_x_realtime": round(audio / compute, 2) if compute else None,
                                "load_s": round(load, 1), "wall_s": round(wall, 1),
                                "peak_memory_mb": round(memory) if memory else None, "failed_clips": failed})
                print(results[-1], flush=True)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    (out / "transcripts.json").write_text(json.dumps(details, indent=2, ensure_ascii=False), encoding="utf-8")
    table = ["| Model | Language hint | Audio | Clips | Words wrong (WER) | Speed (x real time) | Peak memory (MB) |",
             "| --- | --- | --- | ---: | ---: | ---: | ---: |"]
    for r in results:
        table.append(f"| {r['model']} | {'yes' if r['mode'] == 'hint' else 'no'} | {r['language']} | {r['clips']} "
                     f"| {r['wer_percent']}% | {r['speed_x_realtime']} | {r['peak_memory_mb']} |")
    (out / "results.md").write_text("\n".join(table) + "\n", encoding="utf-8")
    print("\n".join(table))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("fetch", help="download the models and FLEURS test clips")
    one.add_argument("--data", default="bench-data")
    one.add_argument("--clips", type=int, default=100, help="clips for each language")
    one.add_argument("--qwen3", help="path of a Qwen3 Q8_0 file you already have (not downloaded again)")
    two = commands.add_parser("run", help="transcribe and score")
    two.add_argument("--cli", required=True, help="path of transcribe-cli")
    two.add_argument("--data", default="bench-data")
    two.add_argument("--manifest", help="TSV: language, audio path, correct text (default: DATA/manifest.tsv)")
    two.add_argument("--qwen3")
    two.add_argument("--cohere")
    two.add_argument("--backend", default="cpu", choices=["cpu", "vulkan", "auto"])
    two.add_argument("--threads", type=int)
    two.add_argument("--ffmpeg", default="ffmpeg")
    two.add_argument("--out", default="bench-results")
    args = parser.parse_args()
    if args.command == "fetch":
        fetch(args)
    else:
        args.manifest = args.manifest or str(Path(args.data) / "manifest.tsv")
        run(args)


if __name__ == "__main__":
    main()
