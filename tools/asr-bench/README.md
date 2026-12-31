# Speech model benchmark

Compares Qwen3-ASR 1.7B Q8_0 (the model the app uses) with Cohere Transcribe 2.0 Q8_0 on English and
Vietnamese: the share of wrong words (WER), the speed and the peak memory. It runs the same
`transcribe-cli` (transcribe.cpp 0.6.0) as the app. Needs Python 3.9 or later.

```
python bench.py fetch --data D:\asr-bench --qwen3 <path of Qwen3-ASR-1.7B-Q8_0.gguf>
python bench.py run --data D:\asr-bench --qwen3 <same path> --cli <path of transcribe-cli.exe> --out D:\asr-bench\results
```

`fetch` downloads Cohere (2.35 GB), Qwen3 (2.19 GB, skipped with `--qwen3`) and the FLEURS test clips
(google/fleurs, CC-BY-4.0). Add `--backend vulkan` to `run` for a graphics card.

Your own recordings: write a tab separated file with one line per clip, `vi<TAB>clip.mp3<TAB>the correct text`,
and pass it with `--manifest`. Formats other than 16 kHz mono WAV need FFmpeg.

WER here ignores capital letters and punctuation and keeps Vietnamese tone marks. Numbers written as digits
on one side and as words on the other count as errors for both models.
