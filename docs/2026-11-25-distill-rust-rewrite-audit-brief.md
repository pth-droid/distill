# Distill — Audit brief cho bản rewrite Python → Rust/Tauri

- Ngày viết: 2026-11-25
- Repo: `D:\Working\distill`
- Nhánh: `master`
- HEAD: `f6930a2 Add the slide-design skill as a project skill`
- Người viết: AI agent (OpenCode), theo yêu cầu của chủ dự án
- Mục đích: tài liệu tự chứa, đủ ngữ cảnh để một model khác audit độc lập mà không cần hỏi lại.
- Trạng thái mã hiện tại: **BUILD ĐỎ có chủ ý** — đang giữa refactor `Text`/`Edit` của deck. Xem §13 trước khi kết luận bất cứ điều gì.

> Quy ước trong tài liệu:
> - **Đã kiểm chứng**: có lệnh chạy và kết quả cụ thể, ghi ở §16.
> - **Chưa kiểm chứng**: đã viết code nhưng chưa có bằng chứng chạy, hoặc phụ thuộc môi trường bên ngoài.
> - **Đang dở**: mã chưa biên dịch hoặc chưa nối route.
> - Mọi đường dẫn là đường dẫn Windows trong repo, trừ khi ghi rõ.

---

## 0. Cách dùng brief này

1. Đọc §1 để nắm trạng thái thật và giới hạn của bằng chứng.
2. Đọc §3, §4, §5 để hiểu kiến trúc và bản đồ module.
3. Đối chiếu §6 (hợp đồng HTTP) với `distill/app.py` — đây là nguồn chân lý hành vi.
4. Đọc §11 và §13 trước khi đánh giá build đỏ; đây là refactor đang làm, không phải regressions.
5. Dùng §15 (accepted deltas) để phân biệt lỗi thật với khác biệt đã được chấp nhận.
6. Dùng §19 (checklist) làm thứ tự audit đề xuất.

Brief này **không** thay thế việc đọc code. Nó chỉ nêu nơi cần đọc và điều cần kiểm tra.

---

## 1. Tóm tắt điều hành

### 1.1 Mục tiêu của dự án

Thay backend Python/FastAPI bằng engine Rust, giữ nguyên frontend HTML/CSS/JS và hợp đồng HTTP, đóng gói thành ứng dụng desktop Tauri 2 trên Windows. Qwen3-ASR-1.7B là ASR local mặc định; provider cloud vẫn là lựa chọn cho timestamp chính xác. Bản Python (`distill/`) là bản tham chiếu hành vi và **không được sửa** trong quá trình rewrite.

### 1.2 Trạng thái theo phase

| Phase | Nội dung | Trạng thái | Bằng chứng |
|---|---|---|---|
| 0 | Spike Qwen3-ASR-1.7B Q4_K_M | Xong | Số đo trong spec, §16.2 |
| 1 | Vỏ Tauri 2 + Axum + SQLite + health | Xong | Cửa sổ native, engine `READY`, đóng không orphan |
| 2 | Hợp đồng API | Phần lớn xong | 32/41 route API; 9 route Phase 5 còn thiếu |
| 3 | Nguồn, audio, worker | Xong | yt-dlp, ffmpeg, Qwen local, Soniox, worker end-to-end |
| 4 | Pipeline phân tích | Xong | Extraction → review → synthesis → presentation |
| 5 | Trình bày, editable deck, share, export | **Đang dở** | Renderer/figures parity xong; editable deck đang refactor |
| 6 | Installer, test Windows sạch | **Chưa làm** | `bundle.active=false`; chưa có installer |

### 1.3 Trạng thái mã

- Engine: 22 module Rust, khoảng 1,023 KB source trong `engine/src`.
- Frontend: giữ nguyên 7 file trong `distill/web`, khoảng 292 KB.
- Shell: 2 file Rust trong `src-tauri/src`.
- **Build hiện tại: 20 lỗi biên dịch**, tất cả là lệch kiểu ở `renderer.rs` do refactor `deck::Text`/`deck::Edit` chưa cập nhật call site.
- Lần chạy test xanh gần nhất (trước refactor): **52 passed, 7 ignored**. Cây hiện tại có 54 thuộc tính test và 7 `#[ignore]`; chưa chạy lại được vì build đỏ.
- Toàn bộ công việc rewrite **chưa được commit**. Working tree là snapshot duy nhất. `git status` có `.gitignore` sửa và các thư mục `docs/`, `engine/`, `rust/`, `src-tauri/`, `tools/`, `tests_app/run_*.py`, `package.ps1` chưa track.

### 1.4 Điều auditor nên tập trung nhất

1. **Tính đúng của 9 route còn thiếu** và hợp đồng JSON của chúng.
2. **Parity renderer/figures**: các delta đã chấp nhận có thật sự vô hại không.
3. **Bảo mật local boundary**: Rust thiếu Host check của Python; GET miễn token. Xem §12.2.
4. **Vòng đời process**: đóng cửa sổ có thật sự dừng worker và sidecar trong mọi đường thoát.
5. **Refactor editable deck**: thiết kế `Text`/`Edit` có đủ biểu diễn mọi field và giữ đúng byte output khi `editable=false` không.
6. **Tính bền vững của worker**: lease, heartbeat, checkpoint, cancel, retry, relocation.

### 1.5 Nhật ký công việc (theo thứ tự đã làm)

1. Đọc `distill/app.py`, liệt kê toàn bộ route và middleware; đọc các module Python để lập bản đồ hành vi.
2. Dựng engine Axum: `AppState`, token, bind loopback, `READY`, phục vụ `/` và `/static`.
3. Port storage/config: SQLite schema, WAL, default settings, đường dẫn thư viện, relocation, backup.
4. Port looks: nhúng `look_details.json`, `look-assets.json`, custom look injection.
5. Port downloader: yt-dlp, caption, metadata, phân loại lỗi.
6. Port audio: ffmpeg/ffprobe, VAD, chunk, Qwen sidecar (tải model + SHA-256), Soniox, Groq.
7. Port models: contract, normalize, validate; giữ giới hạn ký tự và evidence.
8. Port providers: Codex, Claude Code, DeepSeek, API tùy chỉnh; schema strict, retry, usage.
9. Port pipeline: extraction theo cửa sổ, merge, review, corrections, synthesis, headline review, presentation, figures, lecture.
10. Port worker: lease/claim/heartbeat/checkpoint/cancel/retry.
11. Port renderer: learning page, lecture deck, escape, CSS, fonts, metrics, chapters.
12. Port figures/apparatus: process, what-if, region map, scale ladder, drawings.
13. Viết `pyjson.rs`, `credentials.rs`, `schemas.rs`, `skills.rs`.
14. Dựng Tauri shell: spawn engine, đọc `READY`, cửa sổ WebView2, Job Object, đóng sạch.
15. Viết test unit + live; chạy golden page/lecture/figures; ghi nhận các delta.
16. Viết `package.ps1`: stage exe/ui/tools, smoke test `READY` + tạo library + thoát khi đóng stdin.
17. Bắt đầu Phase 5: đọc `deck_edits.py`, `deck_structure.py`, `deck_convert.py`, `share.py`, `slide_export.py`, và các test Python tương ứng.
18. Thiết kế `deck::Text`/`Edit`/`slide_text`; sửa `deck.rs`.
19. Dừng ở `renderer.rs`: 20 lỗi kiểu do call site chưa chuyển sang `Text`. Đây là điểm bàn giao hiện tại.
20. Viết brief này để bàn giao audit.

---

## 2. Mục tiêu, phạm vi, không phải mục tiêu

### 2.1 Mục tiêu

- Cửa sổ native, không cửa sổ CMD.
- Đóng cửa sổ là dừng engine, worker, sidecar; không còn process hoặc port.
- Giữ nguyên frontend và hợp đồng HTTP để frontend cũ chạy không đổi.
- Qwen3-ASR-1.7B Q4_K_M là model local duy nhất; tải lần đầu, kiểm SHA-256, không nhét vào installer.
- Output HTML giống bản Python từng byte khi có thể; mọi sai khác phải được ghi nhận.
- Hoàn tất Phase 5: sửa slide, sửa cấu trúc, đổi layout có preview, export PDF/PNG, share điện thoại.
- Một installer Windows cho máy đích không cần Python.

### 2.2 Không phải mục tiêu

- Không viết lại frontend.
- Không chuyển nghiệp vụ sang Tauri IPC; vẫn dùng HTTP cùng origin.
- Không mobile app, không auto-update, không tray trong v1.
- Không đổi nhà cung cấp cloud trừ khi bắt buộc.
- Không giữ Python làm đường chạy chính sau khi hoàn tất.
- Không sửa `distill/` trong suốt rewrite.

### 2.3 Ràng buộc môi trường

- Windows 10/11 x64, WebView2.
- Máy phát triển: Ryzen 9 7950X, 32 GB RAM, không GPU rời.
- Rust 1.99.1, Cargo 1.99.1 (theo `rustc --version` ngày 2026-11-25).
- Node 24.15.0 có trên máy nhưng không dùng cho build engine.
- Python tham chiếu: `C:\Python314\python.exe`.
- Thư viện thật của người dùng: `D:\temp\ytb-summarize lib`.
- Docker/Kiri không liên quan đến dự án này.

---

## 3. Kiến trúc và vòng đời

### 3.1 Sơ đồ process

```
Distill.exe (Tauri 2 shell, Rust)
  ├─ spawn → distill-engine.exe --ui <ui-dir> --exit-on-stdin-close
  │            ├─ Axum HTTP server, bind 127.0.0.1:0
  │            ├─ SQLite pool (WAL, max 1 connection)
  │            ├─ worker Tokio task (nếu DISTILL_WORKER=1)
  │            └─ sidecar con: yt-dlp.exe, ffmpeg/ffprobe, transcribe-cli.exe
  ├─ đọc stdout "READY <port>" (timeout 15 s)
  ├─ mở WebView2 tại http://127.0.0.1:<port>
  └─ Windows Job Object gắn engine; kill-on-job-close
```

- Frontend không biết engine là Rust. Nó gọi `fetch` cùng origin, kèm header `x-distill`.
- `distill/web/index.html` chứa placeholder `__CSRF_TOKEN__`; engine thay token khi phục vụ `/`.
- Không có IPC nghiệp vụ. Tauri chỉ là vỏ và quản lý process.

### 3.2 Khởi động

1. `src-tauri/src/main.rs::spawn_engine` chọn đường dẫn engine theo thứ tự: biến `DISTILL_ENGINE`, file `distill-engine.exe` cạnh `Distill.exe`, hoặc `engine/target/release/distill-engine.exe`.
2. Chọn UI theo thứ tự: `DISTILL_UI`, thư mục `ui` cạnh `Distill.exe`, hoặc `distill/web`.
3. Spawn với `CREATE_NO_WINDOW`, stdin/stdout là pipe, stderr kế thừa.
4. Gắn process vào Job Object Windows với `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
5. Đọc stdout theo dòng; dòng `READY <port>` được parse thành `u16`.
6. Nếu không có `READY` trong 15 s: kill và báo lỗi.
7. Tạo cửa sổ `main`, kích thước 1440×920, URL `http://127.0.0.1:<port>`.

### 3.3 Đóng

1. Tauri nhận `RunEvent::Exit`.
2. Lấy `RunningEngine`, drop stdin → engine thấy EOF.
3. Chờ tối đa 3 s cho engine tự thoát.
4. Nếu chưa thoát: `child.kill()` rồi `wait()`.
5. Job Object đóng khi process shell kết thúc, kill toàn bộ cây process còn lại (kể cả sidecar).

Engine, khi thấy stdin đóng, gọi `std::process::exit(0)` từ một thread riêng (`main.rs:4922-4929`). Đây là thoát cứng, không chạy destructor. Hệ quả cần audit:

- SQLite đang ở WAL; lần mở sau phải phục hồi WAL. Đã chấp nhận.
- Worker đang chạy giữa pipeline sẽ chết; checkpoint đã ghi trước đó phải đủ để retry.
- Sidecar đang chạy bị Job Object kill; file tạm có thể còn lại.

### 3.4 Worker

- Là Tokio task trong cùng process, không phải process riêng.
- Bật bằng `DISTILL_WORKER` với các giá trị `1|true|yes|on` (không phân biệt hoa thường).
- Mặc định tắt trong mã; shell hiện **chưa** set biến này khi spawn. Đây là điểm cần audit: bản desktop phải bật worker, nếu không job sẽ không chạy.
- Worker dùng lease trong SQLite:
  - `lease_owner` = `<pid>-<random hex>`.
  - `lease_until`, `heartbeat`, `cancel_requested`, `attempts`, `next_run_at`.
  - Heartbeat định kỳ; mất lease thì job có thể được process khác nhận.
  - `claim_job` chỉ nhận job ở trạng thái phù hợp và chưa bị lease.
- Checkpoint lưu theo `(job_id, name)`; pipeline đọc lại để tránh gọi AI lần nữa.

### 3.5 Sidecar

| Sidecar | Dùng cho | Tìm ở đâu |
|---|---|---|
| `yt-dlp.exe` | tải caption/audio YouTube | `tools/yt-dlp.exe`, cạnh exe, hoặc `DISTILL_YTDLP` |
| `ffmpeg.exe`, `ffprobe.exe` | tách audio, VAD, duration | PATH hoặc thư mục tools |
| `transcribe-cli.exe` | chạy Qwen3-ASR | `tools/transcribe-cli.exe`, cạnh exe, `DISTILL_TRANSCRIBE` |
| Edge/Chrome | export PDF/PNG | tìm tự động, hoặc `DISTILL_BROWSER` |

`package.ps1` stage `Distill.exe`, `distill-engine.exe`, `ui/`, `tools/yt-dlp.exe`, `tools/transcribe-cli.exe`.

### 3.6 Đường dữ liệu

| Thứ | Đường dẫn mặc định | Override |
|---|---|---|
| Thư viện | `%LOCALAPPDATA%\VisualLearning` | `DISTILL_DATA_DIR` |
| Cấu hình | `%LOCALAPPDATA%\VisualLearningConfig` | `DISTILL_CONFIG_DIR` |
| Con trỏ thư viện | `<config>\library-location.json` | — |
| Database | `<library>\library.sqlite3` | — |
| Artifact job | `<library>\jobs\<32 hex>\` | — |
| Backup | `<library>\backups\distill-<stamp>-<hex>.zip` | — |
| Model Qwen | thư mục model do `DISTILL_MODEL_DIR` hoặc mặc định | `DISTILL_MODEL_DIR` |

Thứ tự chọn thư viện khi khởi động (`main.rs:88-105`):

1. `DISTILL_DATA_DIR` nếu có.
2. `library-location.json` nếu trỏ tới thư mục có `library.sqlite3`.
3. `%LOCALAPPDATA%\VisualLearning`.

Nếu chưa có database, engine tạo thư viện mới (`create_library`).

### 3.7 Cổng và bảo vệ cục bộ

- Bind `127.0.0.1:0` — chỉ loopback, cổng ngẫu nhiên.
- Token: 32 byte ngẫu nhiên, hex 64 ký tự (`main.rs:4854`).
- Token được nhúng vào `index.html` khi phục vụ `/`.
- Middleware `local_guard`:
  - Với method khác GET/HEAD/OPTIONS: nếu có `Origin`, phải bằng `http://<Host>`; sau đó `x-distill` phải khớp token.
  - Giới hạn `Content-Length`: audio-import được `AUDIO_LIMIT + IMPORT_LIMIT`; route khác được `IMPORT_LIMIT + 1 MiB`.
  - GET/HEAD/OPTIONS **không** cần token.
- `/share/{id}` là đường duy nhất được thiết kế để truy cập từ ngoài loopback, qua Tailscale serve. Xem §12.7.

---

## 4. Cấu trúc repo

### 4.1 Cây chính

```
D:\Working\distill\
├─ distill\                     # Python reference — KHÔNG SỬA
│  ├─ app.py                    # FastAPI, 42 route, middleware, models
│  ├─ audio.py                  # tải audio, VAD, chunk, Soniox/Groq/local
│  ├─ pipeline.py               # extraction, review, synthesis, presentation, lecture, figures
│  ├─ worker.py                 # worker process Python (lease/checkpoint)
│  ├─ storage.py                # SQLite, artifact, backup, relocation
│  ├─ models.py                 # Pydantic contracts + validation
│  ├─ providers.py              # Codex, Claude Code, DeepSeek, API
│  ├─ renderer.py               # learning page + lecture deck HTML
│  ├─ deck_layouts.py           # layout library + rotation
│  ├─ deck_edits.py             # edit mode (Phase 5)
│  ├─ deck_structure.py         # structure ops (Phase 5)
│  ├─ deck_convert.py           # đổi layout (Phase 5)
│  ├─ share.py                  # phone copy + QR + Tailscale (Phase 5)
│  ├─ slide_export.py           # PDF/PNG bằng Edge/Chrome (Phase 5)
│  ├─ figures.py, apparatus.py  # figure plans, SVG/HTML
│  ├─ chapters.py, metrics.py   # chapter count, metrics
│  ├─ downloader.py, ingest.py  # YouTube, import transcript/audio
│  ├─ looks.py, config.py       # look system, paths/settings
│  ├─ model_profiles.py, provider_config.py
│  ├─ whisper_worker.py, folder_picker.py
│  └─ web\                      # frontend giữ nguyên
│     ├─ index.html
│     ├─ app.js, app.css
│     ├─ connections.js, looks.js, theme.js
│     └─ terrain.svg
├─ engine\                      # Rust engine — nguồn chân lý mới
│  ├─ Cargo.toml
│  ├─ Cargo.lock
│  └─ src\
│     ├─ main.rs                # routes, state, DB, storage, backup, import, looks
│     ├─ audio.rs               # download, VAD, Qwen, Soniox, Groq
│     ├─ pipeline.rs            # analysis pipeline
│     ├─ worker.rs              # lease/claim/heartbeat/checkpoint
│     ├─ models.rs              # contracts + validation
│     ├─ providers.rs           # Codex/Claude/DeepSeek/API
│     ├─ renderer.rs            # learning page + lecture deck
│     ├─ deck.rs                # layouts, rotation, Text/Edit (đang refactor)
│     ├─ figures.rs             # figure rendering
│     ├─ apparatus.rs           # apparatus drawings
│     ├─ chapters.rs, metrics.rs
│     ├─ downloader.rs
│     ├─ credentials.rs         # Windows Credential Manager
│     ├─ model_profiles.rs, provider_config.rs
│     ├─ pyjson.rs              # JSON giống Python
│     ├─ schemas.rs             # JSON schema cho AI contracts
│     ├─ skills.rs              # prompt skills nhúng
│     ├─ look_details.json
│     ├─ look_swatches.json
│     └─ look-assets.json
├─ src-tauri\                   # Tauri shell
│  ├─ Cargo.toml
│  ├─ tauri.conf.json
│  ├─ build.rs
│  └─ src\
│     ├─ main.rs                # spawn, READY, window, exit
│     └─ job.rs                 # Windows Job Object
├─ rust\                        # prototype cũ — tham chiếu, không build
├─ tests_app\                   # test Python + fixture generators
├─ skills\                      # prompt skills (visual-synthesis, lecture-slides, process-figures)
├─ tools\                       # yt-dlp.exe
├─ docs\                        # spec + brief này
├─ package.ps1                  # stage bản chạy + smoke test
└─ distill\web\                 # UI (không đổi)
```

### 4.2 Kích thước

| Khu vực | Kích thước |
|---|---|
| `engine/src` | ~1,023 KB |
| `distill/web` | ~292 KB |
| `distill/` Python | ~472 KB (app.py 48.6 KB, pipeline.py 65 KB, models.py 39 KB) |
| `src-tauri/src` | ~9 KB |
| `tests_app/` | 22 file |

### 4.3 Trạng thái git

```
 M .gitignore
?? %TEMP%/
?? docs/
?? engine/
?? gamma-site-build-prompt.md
?? package.ps1
?? rust/
?? src-tauri/
?? tests_app/run_figure_fixture.py
?? tests_app/run_fixture_pipeline.py
?? tools/
```

- Không có commit nào cho rewrite.
- `distill/` không bị sửa (không xuất hiện trong `git status`).
- `rust/` là prototype trước đó, có artifact `prototype-20261108-092503`; **không** nằm trong build hiện tại.

### 4.4 Vì sao có `engine/` và `src-tauri/` tách rời

- `engine/` build độc lập, chạy được bằng `cargo run --bin distill-engine`, dễ test HTTP và golden.
- `src-tauri/` chỉ là vỏ. Nó không chứa nghiệp vụ và không cần biên dịch lại khi sửa engine.
- Cách này giữ đường strangler: Python và Rust chạy song song, so output trước khi bỏ Python.

---

## 5. Bản đồ module Python → Rust

| Python | Rust | Trạng thái | Ghi chú |
|---|---|---|---|
| `app.py` | `main.rs` | Phần lớn | 32/41 API route; thiếu 9 route Phase 5 |
| `storage.py` | `main.rs` | Xong | schema y hệt migration 1; WAL; relocation; backup |
| `config.py` | `main.rs` | Xong | đường dẫn, env, default settings |
| `folder_picker.py` | `main.rs` | Xong | dùng `rfd` |
| `looks.py` | `main.rs` | Xong | look assets nhúng, custom look injection |
| `ingest.py` | `main.rs` | Xong | import transcript/audio, SRT/VTT/JSON/TXT |
| `audio.py` | `audio.rs` | Xong | yt-dlp, ffmpeg, VAD, Qwen, Soniox, Groq |
| `whisper_worker.py` | `audio.rs` | Xong | gọi `transcribe-cli.exe` |
| `downloader.py` | `downloader.rs` | Xong | caption, metadata, lỗi yt-dlp |
| `pipeline.py` | `pipeline.rs` | Xong | extraction → review → synthesis → presentation |
| `worker.py` | `worker.rs` | Xong | lease/claim/heartbeat/checkpoint |
| `models.py` | `models.rs` | Xong | contract + normalize + validate |
| `providers.py` | `providers.rs` | Xong | Codex, Claude Code, DeepSeek, API |
| `provider_config.py` | `provider_config.rs` | Xong | endpoint validation, provider IDs |
| `model_profiles.py` | `model_profiles.rs` | Xong | profile resolution |
| `renderer.py` | `renderer.rs` | Xong (trừ refactor) | page + lecture; đang thêm editable/phone |
| `deck_layouts.py` | `deck.rs` | Xong (đang refactor) | layout choices + rotation + `Text`/`Edit` |
| `deck_edits.py` | `deck_edit.rs` (dự kiến) | **Chưa có** | Phase 5 |
| `deck_structure.py` | `deck_structure.rs` (dự kiến) | **Chưa có** | Phase 5 |
| `deck_convert.py` | `deck_convert.rs` (dự kiến) | **Chưa có** | Phase 5 |
| `share.py` | `share.rs` (dự kiến) | **Chưa có** | Phase 5 |
| `slide_export.py` | `slide_export.rs` (dự kiến) | **Chưa có** | Phase 5 |
| `figures.py` | `figures.rs` | Xong | figure plans + HTML/SVG |
| `apparatus.py` | `apparatus.rs` | Xong | apparatus drawings |
| `chapters.py` | `chapters.rs` | Xong | chapter count/depth |
| `metrics.py` | `metrics.rs` | Xong | display metrics |
| — | `pyjson.rs` | Mới | JSON/float giống Python |
| — | `credentials.rs` | Mới | Windows Credential Manager |
| — | `schemas.rs` | Mới | JSON schema cho AI |
| — | `skills.rs` | Mới | prompt skills nhúng |

---

## 6. Hợp đồng HTTP

### 6.1 Quy ước chung

- Tất cả route dưới `/api/` trả JSON, trừ các route HTML/export.
- Lỗi validation của FastAPI có shape `{"detail": "...", "fields": ["..."]}` với 422; Rust cố mô phỏng.
- Lỗi đơn giản: `{"detail": "..."}` với status tương ứng.
- Frontend gửi `x-distill` cho mọi request không phải GET.
- GET/HEAD/OPTIONS không cần token.
- Không có CORS header; frontend cùng origin.
- Saved page/deck được bọc trong CSP sandbox riêng (`READER_POLICY`).

### 6.2 Bảng 42 route

Ký hiệu: **Có** = engine đã nối và đã từng chạy; **Thiếu** = chưa có trong `main.rs`.

| # | Method | Path | Engine | Handler / ghi chú |
|---|---|---|---|---|
| 1 | GET | `/` | Có | đọc `index.html`, thay `__CSRF_TOKEN__` |
| 2 | GET | `/api/health` | Có | `{"status":"ok","worker":"stopped","storage":"..."}` |
| 3 | GET | `/api/settings` | Có | |
| 4 | PUT | `/api/settings` | Có | |
| 5 | GET | `/api/looks` | Có | |
| 6 | PUT | `/api/looks/{look}` | Có | |
| 7 | DELETE | `/api/looks/{look}` | Có | |
| 8 | GET | `/api/looks/{look}/preview/{id}` | Có | |
| 9 | GET | `/api/tools/yt-dlp` | Có | |
| 10 | POST | `/api/tools/yt-dlp/update` | Có | có cờ `ytdlp_updating` |
| 11 | POST | `/api/connections` | Có | |
| 12 | PUT | `/api/connections/{connection_id}` | Có | |
| 13 | DELETE | `/api/connections/{connection_id}` | Có | |
| 14 | PUT | `/api/credentials/{provider}` | Có | DPAPI |
| 15 | DELETE | `/api/credentials/{provider}` | Có | DPAPI |
| 16 | GET | `/api/library` | Có | filter `q`, `language` |
| 17 | POST | `/api/library/browse` | Có | `rfd`, chặn khi không phải Windows desktop |
| 18 | PUT | `/api/library/location` | Có | relocation transaction |
| 19 | GET | `/api/jobs` | Có | |
| 20 | POST | `/api/jobs` | Có | tạo job, validate URL/preferences |
| 21 | GET | `/api/jobs/{id}` | Có | |
| 22 | POST | `/api/jobs/{id}/cancel` | Có | |
| 23 | POST | `/api/jobs/{id}/retry` | Có | |
| 24 | POST | `/api/jobs/{id}/approve` | Có | audio consent |
| 25 | POST | `/api/import` | Có | multipart transcript |
| 26 | POST | `/api/jobs/{id}/import` | Có | recover import |
| 27 | POST | `/api/audio-import` | Có | multipart audio |
| 28 | DELETE | `/api/jobs/{id}/audio` | Có | |
| 29 | GET | `/api/generations/{id}/page` | Có | HTML + CSP |
| 30 | GET | `/api/generations/{id}/details` | Có | |
| 31 | GET | `/api/generations/{id}/export` | Có | attachment HTML |
| 32 | DELETE | `/api/generations/{id}` | Có | |
| 33 | POST | `/api/backup` | Có | ZIP |
| 34 | GET | `/api/generations/{id}/slides/edit` | **Thiếu** | Phase 5 |
| 35 | PUT | `/api/generations/{id}/slides` | **Thiếu** | Phase 5 |
| 36 | POST | `/api/generations/{id}/slides/structure` | **Thiếu** | Phase 5 |
| 37 | GET | `/api/generations/{id}/slides/layout-options` | **Thiếu** | Phase 5 |
| 38 | GET | `/api/generations/{id}/slides/layout-preview` | **Thiếu** | Phase 5 |
| 39 | GET | `/api/generations/{id}/slides/export` | **Thiếu** | Phase 5 |
| 40 | POST | `/api/generations/{id}/share` | **Thiếu** | Phase 5 |
| 41 | GET | `/api/generations/{id}/share/download` | **Thiếu** | Phase 5 |
| 42 | GET | `/share/{generation_id}` | **Thiếu** | Phase 5, phải truy cập được ngoài loopback |

Ghi chú: bảng trên đếm 42 route-method, gồm `/`. 41 route API. Engine hiện có 32 route API + `/` = 33. Thiếu đúng 9 route Phase 5 ở #34–#42.

### 6.3 Đặc tả chín route còn thiếu

Nguồn: `distill/app.py:712-844`, `deck_edits.py`, `deck_structure.py`, `deck_convert.py`, `share.py`, `slide_export.py`.

#### 6.3.1 `GET /api/generations/{id}/slides/edit`

- Nếu generation không phải `output_format == "lecture"`: 409 `"Only lecture slides can be edited."`
- Đọc lại `lecture.json`, `knowledge.json`, figures từ thư mục artifact.
- Trả HTML của deck ở **edit mode**: mỗi text sửa được bọc `<span data-field="..." data-limit="..."|data-span="a:b">`.
- Chèn `<meta name="distill-version" content="<16 hex>">` và `<meta name="distill-history" content="undo,redo">`.
- Bọc custom look hiện tại.
- Lỗi đọc file: 410 `"The saved slides cannot be read again, so they cannot be edited."`
- Header `Content-Security-Policy: READER_POLICY`.

#### 6.3.2 `PUT /api/generations/{id}/slides`

Body:

```json
{
  "version": "16 hex",
  "changes": [
    {"field": "parts.0.slides.1.title", "span": "", "text": "..."}
  ]
}
```

- `changes`: 1..600 phần tử.
- `span` rỗng = thay cả text; `span` dạng `"start:end"` = thay một đoạn ký tự (ví dụ nhãn `Label:` trong `Label: text`).
- `field` phải khớp regex:

```
title
|(?:objectives|takeaways)\.\d+
|chapters\.\d+\.title
|parts\.\d+\.slides\.\d+\.(?:title|notes|points\.\d+|columns\.\d+\.(?:heading|points\.\d+)|entries\.\d+\.(?:label|text))
```

- Notes giữ xuống dòng; text khác gộp một dòng.
- Nếu `version` không khớp file hiện tại: 409 `"These slides changed in another window. Reload the editor."`
- Validate bằng `LecturePlan`/`KnowledgeModel`; lỗi: 422 với thông điệp cụ thể.
- Ghi lại deck và phone copy nếu đã share; lưu history tối đa 20 bước.
- Trả `{"saved": <n>}`.

#### 6.3.3 `POST /api/generations/{id}/slides/structure`

Body:

```json
{
  "version": "16 hex",
  "changes": [],
  "op": {"type": "hide", "slide": [0, 2]}
}
```

- `op.type`: `hide|show|delete|duplicate|move|add|layout|undo|redo`.
- `slide`, `to`: `[part, index]`, mỗi phần 0..99.
- `move` cần `to`; `add` cần `part`/`index`; `layout` cần `layout`.
- `layout`: `points|steps|compare|columns|table|timeline|pyramid|funnel|stats|quote`.
- Áp các `changes` chưa lưu trước, rồi áp op, validate, ghi deck, vẽ lại.
- Trả:

```json
{
  "version": "16 hex",
  "at": [part, index] | null,
  "warnings": ["..."],
  "history": {"undo": 0, "redo": 0}
}
```

- Undo/redo lấy snapshot từ `edit-history.json`; nếu history không khớp version hiện tại thì bỏ.
- History tối đa 20 bước.
- Lỗi: 409 khi version cũ/không có gì để undo; 422 khi op không hợp lệ; 410 khi không đọc lại được file.

#### 6.3.4 `GET /api/generations/{id}/slides/layout-options?slide=0.2`

- Query `slide` khớp `^\d{1,2}\.\d{1,2}$`.
- Trả:

```json
{
  "slide": "0.2",
  "options": [
    {
      "layout": "points",
      "name": "Points",
      "hint": "...",
      "current": false,
      "available": true,
      "reason": "",
      "warnings": []
    }
  ]
}
```

- `available=false` kèm `reason` khi layout không biểu diễn được nội dung.
- `warnings` nêu text sẽ bị cắt nếu đổi layout.

#### 6.3.5 `GET /api/generations/{id}/slides/layout-preview?slide=0.2&layout=table`

- Trả HTML của **một slide** đã convert sang layout mới, trong look hiện tại.
- Header `Content-Security-Policy: READER_POLICY`.
- Lỗi convert: 422; lỗi đọc file: 410.

#### 6.3.6 `GET /api/generations/{id}/slides/export`

Query:

- `format`: `pdf|png` (bắt buộc).
- `slide`: `all|\d{1,3}` (mặc định `all`).
- `scale`: 1..3 (mặc định 1).
- `theme`: `light|dark` (mặc định `light`).

Hành vi:

- Chỉ deck lecture; nếu không: 409.
- Đếm số slide đang hiện; nếu `slide` ngoài phạm vi: 422 `"This deck has N slides shown; slide X is not one of them."`
- Tên file lấy từ title, chỉ giữ `\w-`, lowercase, tối đa 40 ký tự; fallback `slides`.
- PDF: một launch Edge/Chrome, mỗi slide một trang 1280×720.
- PNG: một launch mỗi slide; một ảnh thì trả `image/png`; nhiều ảnh thì ZIP.
- Không có browser: 500 với thông điệp `NO_BROWSER`, gợi ý `DISTILL_BROWSER`.
- Hidden slides bị loại, giống lúc present.

#### 6.3.7 `POST /api/generations/{id}/share`

- Chỉ deck lecture; nếu không: 409.
- Render phone copy `lecture-phone.html` từ records đã lưu.
- Tìm Tailscale: `tailscale serve` đang chạy? trả link dạng `https://<tailnet>/distill/share`.
- Trả:

```json
{
  "url": "https://.../distill/share/<id>" | null,
  "qr": "data:image/svg+xml;..." | null,
  "download": "/api/generations/<id>/share/download",
  "tailscale": {"available": true, "url": "...", "detail": "..."}
}
```

- QR dùng thư viện `qrcode` (Rust dự kiến `qrcode 0.15`, feature `svg`). Byte QR có thể khác segno; đã chấp nhận.

#### 6.3.8 `GET /api/generations/{id}/share/download`

- Render lại phone copy và trả file HTML.
- `Content-Disposition: attachment; filename="lecture-slides-phone-<8 hex>.html"`.
- Lỗi đọc file: 410.

#### 6.3.9 `GET /share/{generation_id}`

- Chỉ nhận id 32 hex.
- Nếu generation không tồn tại hoặc chưa share: 404 `"These slides are not shared. Share them again from Distill."`
- Trả `lecture-phone.html` với `Content-Security-Policy: READER_POLICY`.
- **Đây là route duy nhất phải hoạt động khi Host không phải loopback** (qua Tailscale). Mọi route khác phải từ chối hoặc không lộ dữ liệu.

### 6.4 Khác biệt hợp đồng đã biết

| Khác biệt | Ảnh hưởng | Trạng thái |
|---|---|---|
| Rust thiếu Host check của Python | DNS rebinding có thể đọc GET | **Cần quyết định**, §12.2 |
| Rust thiếu security headers mặc định | `nosniff`, `Referrer-Policy`, `Cache-Control`, CSP mặc định | **Cần bổ sung** |
| Rust không có `library_gate` toàn cục | relocation có thể chạy song song với đọc/ghi khác | **Cần kiểm tra** |
| `worker` mặc định tắt | Desktop phải set `DISTILL_WORKER=1` | **Cần kiểm tra** |
| JSON float formatting | một số number có thể khác chuỗi | Đã có `pyjson`, xem §15 |
| `tools.local-whisper` | chỉ true khi model size khớp | Đã chấp nhận |
| QR bytes | khác segno | Đã chấp nhận |
| DB `size_bytes`/page layout | khác Python | Đã chấp nhận |

---

## 7. SQLite và lưu trữ

### 7.1 Schema

Rust tạo schema y hệt Python migration 1 (`distill/storage.py:86-111`):

```sql
migrations(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL)
settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)
library_location(destination TEXT NOT NULL)
jobs(
  id TEXT PRIMARY KEY, state TEXT NOT NULL, input TEXT NOT NULL,
  progress TEXT NOT NULL DEFAULT '{}', error TEXT, approval TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
  lease_owner TEXT, lease_until REAL, heartbeat REAL,
  cancel_requested INTEGER NOT NULL DEFAULT 0,
  attempts INTEGER NOT NULL DEFAULT 0, next_run_at REAL NOT NULL DEFAULT 0,
  generation_id TEXT
)
checkpoints(
  job_id TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
  name TEXT NOT NULL, value TEXT NOT NULL, updated_at TEXT NOT NULL,
  PRIMARY KEY(job_id,name)
)
generations(
  id TEXT PRIMARY KEY, job_id TEXT NOT NULL UNIQUE REFERENCES jobs(id),
  source_id TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL,
  language TEXT NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL,
  page_path TEXT NOT NULL, metadata TEXT NOT NULL, created_at TEXT NOT NULL
)
looks(id TEXT PRIMARY KEY, changes TEXT NOT NULL, updated_at TEXT NOT NULL)
```

Index: `jobs_queue(state,next_run_at,created_at)`, `generations_source(source_id,created_at)`.

- `PRAGMA foreign_keys = ON`.
- `migrations` được ghi version 1.
- Default settings được insert nếu thiếu.
- `open_pool` không chạy migration mới; nó mở database hiện có. Vì Python hiện chỉ có migration 1, điều này khớp. Nếu sau này Python thêm migration, Rust phải bổ sung.

### 7.2 WAL và pool

- Mọi pool: WAL, `max_connections(1)`, `busy_timeout(15s)`.
- Một connection duy nhất làm giảm tranh chấp nhưng cũng có nghĩa mọi request DB xếp hàng.
- Khi relocation: mở connection riêng với `journal_mode=DELETE`, `BEGIN IMMEDIATE`, copy, kiểm tra integrity, ghi con trỏ, rồi mới swap state.

### 7.3 Di chuyển thư viện

`PUT /api/library/location`:

1. Validate đích: tồn tại, ghi được, không nằm trong thư mục nguồn.
2. Chặn nếu có job `queued` hoặc đang ở `ACTIVE_STATES` (`retrieving`, `transcribing`, `analyzing`, `selecting_visuals`, `validating`, `rendering`).
3. `BEGIN IMMEDIATE` để chặn writer khác.
4. Copy database + `jobs/` + `backups/` sang đích.
5. Kiểm tra `PRAGMA integrity_check`.
6. Ghi `library_location.destination` và `library-location.json`.
7. Đóng pool cũ, mở pool mới, swap `AppState`.
8. Giữ bản gốc làm backup.

Điểm cần audit:

- Copy có thể lâu; `BEGIN IMMEDIATE` giữ writer gate nhưng reader vẫn có thể thấy dữ liệu cũ.
- Nếu process chết giữa copy, trạng thái con trỏ và dữ liệu phải nhất quán.
- Python dùng `asyncio.Lock` toàn cục để mọi thao tác API không chồng lên relocation. Rust không có lock tương đương.

### 7.4 Backup

`POST /api/backup`:

- Tạo snapshot SQLite bằng `VACUUM INTO` (hoặc backup API) vào file tạm.
- Zip snapshot + `jobs/` (trừ file tạm/không cần).
- Trả file ZIP với tên `distill-<stamp>-<hex>.zip`.
- Ghi chú `RESTORE.txt` hướng dẫn dừng app trước khi restore.
- Không backup model Qwen.

### 7.5 Artifact layout

```
<library>/jobs/<32 hex>/
  source.json
  transcript.json
  knowledge.json
  presentation.json
  figures.json
  lecture.json
  page.html            # learning page
  lecture.html         # lecture deck
  lecture-phone.html   # phone copy (Phase 5)
  edit-history.json    # Phase 5
  provider/            # request/response của AI
  audio/               # audio tạm
  figures/             # asset nếu có
```

- ID job/generation là 32 hex.
- `artifact_dir` chỉ chấp nhận đúng 32 hex chữ thường.

---

## 8. ASR và provider

### 8.1 Qwen local

- Model: `Qwen3-ASR-1.7B-Q4_K_M.gguf`.
- Nguồn: `https://huggingface.co/epapanita/Qwen3-ASR-1.7B-gguf/resolve/main/Qwen3-ASR-1.7B-Q4_K_M.gguf`.
- Kích thước: 1,319,830,496 byte.
- SHA-256: `b7afe3674f653fa84f712ed2440353c6e7cf7f93697fef76b05a26538b24844e`.
- Tải lần đầu, ghi tạm, kiểm SHA-256, rồi đổi tên; không đóng gói trong installer.
- Runtime: `transcribe-cli.exe` (transcribe.cpp). Fallback được nêu trong spec là llama.cpp `llama-mtmd-cli`, nhưng mã hiện tại chỉ dùng `transcribe-cli`.
- Ngôn ngữ: auto-detect; người dùng vẫn đặt được ngôn ngữ nguồn.
- Chống lặp: giới hạn token theo giây audio, `no_repeat_ngram`, bỏ khoảng lặng bằng VAD, retry khi decoder lặp.
- Nếu thiếu model/tool: job dừng với lỗi rõ ràng, không crash engine.

### 8.2 VAD và timestamp

- Audio được chia theo VAD thành đoạn khoảng 20–40 giây, ưu tiên cắt ở khoảng lặng.
- Start/end của đoạn trở thành timestamp của snippet.
- Đây là timestamp **gần đúng**; UI đánh dấu `≈` và tooltip "gần đúng".
- YouTube có caption: giữ timestamp chính xác từ caption.
- Không dùng Qwen3-ForcedAligner vì không hỗ trợ tiếng Việt.
- Muốn timestamp chính xác hoặc phân biệt người nói: chọn Soniox/Groq.

### 8.3 Cloud ASR

| Provider | Dùng cho | Timestamp | Ghi chú |
|---|---|---|---|
| Soniox | video/meeting/lecture | chính xác, speaker turns | đã chạy live |
| Groq | fallback | chính xác | chưa chạy live vì không có API key |
| Local Qwen | mặc định | theo đoạn | đã chạy live |

- Soniox: chunk theo giới hạn API, overlap chống mất chữ; gộp speaker turns; retry khi lỗi.
- Groq: cùng interface cloud; chưa có bằng chứng chạy thật.
- `transcription_providers` trong settings cho phép chọn theo loại nguồn.

### 8.4 Provider LLM

| Provider | Kind | Xác thực | Ghi chú |
|---|---|---|---|
| Codex | `Codex` | subscription, chạy CLI | mặc định |
| Claude Code | `ClaudeCode` | subscription, chạy CLI | |
| DeepSeek | `DeepSeek` | API key, có cờ paid | |
| API tùy chỉnh | `Api` | endpoint + key | OpenAI hoặc Anthropic protocol |
| Fixture | `Fixture` | chỉ `#[cfg(test)]` | không có trong bản release |

- `providers.rs` dựng provider từ settings/connections.
- `complete_json` ép schema, retry tối đa 3 lần, validate, trả usage.
- `model_profiles.rs` quyết định `max_input_chars`, reasoning effort, token parameter.
- DeepSeek extraction có thêm "FINAL JSON CHECK" để giảm lỗi schema.
- Lỗi provider được map sang thông điệp người dùng; không lộ API key.

---

## 9. Pipeline phân tích

### 9.1 Các stage

Thứ tự khái quát trong `pipeline.rs`:

1. **Chuẩn bị source**: transcript snippets, sections, chapters.
2. **Extraction**: chia cửa sổ snippet, gọi AI cho từng cửa sổ, merge unit/relationship/section; unit ID được namespace theo cửa sổ.
3. **Grounding review**: so từng unit/relationship với original passages; báo unsupported/overstated/contradicted/missing caveat.
4. **Corrections**: chỉ sửa các lỗi được liệt kê; giữ ID và evidence.
5. **Synthesis**: gom unit thành parent idea; mọi unit phải được giữ trong `child_ids`.
6. **Headline review**: kiểm tra main conclusion với evidence.
7. **Presentation**: chọn 2–3 visual form từ knowledge structure.
8. **Figures**: chọn 0–4 figure từ template; validate slot/path.
9. **Lecture** (nếu `output_format=lecture`): sinh part/slide theo chapter; frame (title/objectives/takeaways).
10. **Render**: page hoặc lecture HTML.

Mỗi stage gọi `notify(stage, message)` để cập nhật job progress. Mapping stage → job state:

| Stage | Job state |
|---|---|
| retrieving | `retrieving` |
| transcribing | `transcribing` |
| extraction/review/synthesis/headline | `analyzing` |
| presentation/figures | `selecting_visuals` |
| validation | `validating` |
| lecture/render | `rendering` |

### 9.2 Checkpoint và cache

- Mỗi stage ghi checkpoint vào SQLite qua callback `save_checkpoint`.
- Khi retry, `load_checkpoint` trả giá trị cũ; stage được validate lại trước khi dùng.
- `cached_stages` được ghi vào `generation.json`.
- `usage` chỉ tính lần gọi hiện tại; usage của stage cache không được cộng.
- Fingerprint phân tích phụ thuộc skill version/digest, pipeline revision, provider/model, preferences — không phụ thuộc output format hay slide look.
- Đổi output format hoặc look không được làm mất cache phân tích.

### 9.3 Worker lease

- `LEASE_SECONDS` do worker quy định; heartbeat làm mới `lease_until`.
- `owner_state` kiểm tra `cancel_requested` và owner hiện tại; nếu khác thì dừng.
- Job bị mất lease có thể được nhận lại; checkpoint phải đủ để tiếp tục.
- Job `queued`, `next_run_at`, `attempts` điều khiển thứ tự và retry.

### 9.4 Huỷ và retry

- `POST /cancel`: set `cancel_requested=1`; worker dừng ở checkpoint kế tiếp.
- `POST /retry`: chỉ cho job lỗi; có thể đổi provider, approval, source language.
- Xoá audio: chỉ cho job không ở trạng thái active/queued.
- Xoá generation: xoá row + artifact; không xoá source/transcript dùng chung.

### 9.5 Điểm cần audit

- Ranh giới giữa "stage cache hợp lệ" và "dữ liệu đã đổi" có đủ chặt không.
- Nếu AI trả JSON thiếu field, validator có từ chối và retry đúng không.
- Nếu process chết sau khi ghi checkpoint nhưng trước khi ghi generation, retry có tạo bản trùng không.
- `next_run_at`/quota wait có bị kẹt không.

---

## 10. Renderer, deck, figures

### 10.1 Chiến lược parity

- Python là chuẩn. Rust cố tạo HTML giống từng byte.
- Các điểm dễ lệch:
  - Thứ tự key JSON (`serde_json` mặc định dùng BTreeMap; đã bật `preserve_order`).
  - Cách viết float (`1.0` vs `1`, `1e-7` vs `0.0000001`).
  - Escape HTML/JS.
  - Thứ tự unit/section khi merge.
  - Dấu thời gian và ID sinh ngẫu nhiên.
- `pyjson.rs` xử lý:
  - Separator `(",", ":")`.
  - `ensure_ascii` cho hash.
  - Float formatting giống Python.
  - Sort key khi cần.
- `renderer::escape` mô phỏng `html.escape`; có test chống script breakout.

### 10.2 Deck layout

`deck.rs` là port của `deck_layouts.py`:

- `VARIANTS = [1,2,3,4]`, `ROOM = 1.25`.
- `Slide`, `Column`, `Entry`, `Choice`.
- `point_choices`, `step_choices`, `timeline_choices`, `column_choices`, `table_choices`, `level_choices`, `stat_choices`.
- `arrange` xoay layout/variant để không lặp frame liền nhau.
- `fits`, `items`, `small_icons`, `timeline`, `trim`, `labelled`, `pairs_of`, `figure`, `number`, `format_g`, `dedupe`.

Refactor hiện tại thêm:

```rust
pub struct Edit {
    pub field: String,
    pub limit: usize,
    pub start: usize,
    pub whole: bool,
}

pub struct Text {
    pub value: String,
    pub edit: Option<Edit>,
}
```

- `Text::plain` cho output bình thường.
- `Text::editable(value, field, limit)` cho edit mode.
- `Text::cut(start, end)` giữ span ký tự trong text gốc.
- `slide_text` render `<span data-field data-limit>` hoặc `<span data-field data-span="a:b">`.
- `items`, `timeline`, `point_choices`... nhận `&[Text]`.
- Mục tiêu: cùng một hàm layout render cả hai mode; khi `edit=None` output phải giống hệt bản cũ.

### 10.3 Figures

- `figures.rs` port `figures.py` + `apparatus.py`.
- `figure_sections(knowledge, plan)` chèn section vào page.
- `figure_slides` tạo slide phụ cho lecture.
- `check_page_figures` validate figure IDs/slots.
- `what_if`, `region_map`, `scale_ladder`, `process`, `apparatus` tạo HTML/SVG.
- `what_if` có thứ tự node không xác định trong Python; Rust đã chọn thứ tự ổn định. Đã chấp nhận.

### 10.4 Golden fixtures

- `tests_app/run_fixture_pipeline.py`: sinh output Python từ fixture source + preferences.
- `tests_app/run_figure_fixture.py`: sinh output figure.
- Rust đọc cùng fixture, so HTML.
- So sánh bỏ qua:
  - `generation.json`: `duration_seconds`, `usage`.
  - Script AdGuard chèn vào HTML (`//local.adguard.org`).
  - `figures.json` rỗng phải chuẩn hoá thành `{"figures": [], "schema_version": "1.1"}`.
- Kết quả đã từng đạt: page và lecture HTML giống byte-for-byte sau khi loại các phần trên.

---

## 11. Phase 5 — thiết kế editable deck

### 11.1 Mục tiêu

- Người dùng sửa text ngay trên deck, lưu lại, không gọi AI.
- Sửa cấu trúc: ẩn/hiện/xoá/nhân bản/di chuyển/thêm slide, đổi layout.
- Undo/redo tối đa 20 bước.
- Preview layout trước khi đổi.
- Export PDF/PNG.
- Share bản điện thoại qua Tailscale hoặc tải file.

### 11.2 Field paths và giới hạn

Regex field:

```
title
objectives.N
takeaways.N
chapters.N.title
parts.N.slides.M.title
parts.N.slides.M.notes
parts.N.slides.M.points.N
parts.N.slides.M.columns.N.heading
parts.N.slides.M.columns.N.points.N
parts.N.slides.M.entries.N.label
parts.N.slides.M.entries.N.text
```

Giới hạn ký tự (theo `models.rs`):

| Field | Giới hạn |
|---|---|
| Lecture title | 160 |
| Objective | 240 |
| Takeaway | 260 |
| Slide title | 140 |
| Slide text (point/entry/column point) | 260 |
| Notes | 1600 |
| Chapter title | 250 |

- Notes được phép xuống dòng; field khác một dòng.
- `span` cho phép sửa một phần text, ví dụ nhãn `Label:` trong `Label: text`; span tính theo ký tự Unicode, không phải byte.

### 11.3 Edit page

- Render lại deck từ `lecture.json` + `knowledge.json` + figures.
- `editable=true` bật marker.
- Marker phải khớp `lecture-edit.js` (frontend Phase 5, chưa port):
  - `data-field`
  - `data-limit`
  - `data-span`
  - `.notes-text` với `data-lines`
- Hidden slides vẫn hiện mờ trong edit mode để có thể bấm hiện lại.
- Phone mode: cùng renderer nhưng bố cục dọc, không edit marker.

### 11.4 Version và history

- Version = 16 hex đầu của SHA-256 trên raw bytes của `lecture.json` + `knowledge.json`.
- `edit-history.json`:

```json
{
  "head": "<version>",
  "undo": [{"label": "...", "lecture": {...}, "chapters": {"id": "title"}}],
  "redo": []
}
```

- Mỗi bước lưu toàn bộ lecture + chapter titles (không lưu knowledge đầy đủ).
- History không khớp `head` thì bỏ, tránh undo làm sống lại slide đã mất.
- Tối đa 20 bước.

### 11.5 Structure ops

| Op | Ý nghĩa | Field bắt buộc |
|---|---|---|
| `hide` | ẩn slide | `slide` |
| `show` | hiện slide | `slide` |
| `delete` | xoá slide | `slide` |
| `duplicate` | nhân bản slide | `slide` |
| `move` | di chuyển slide | `slide`, `to` |
| `add` | thêm slide mới | `part`, `index` |
| `layout` | đổi layout | `slide`, `layout` |
| `undo` | hoàn tác | — |
| `redo` | làm lại | — |

- Slide mới lấy nội dung từ slide kế bên và ngôn ngữ của deck.
- Nếu deck chưa có `layout_seed`, đặt bằng title sau khi đổi title.
- Nếu op làm hỏng contract, không ghi gì cả.

### 11.6 Convert layout

`deck_convert.rs` (dự kiến) port:

- `blocks_of(slide)`: tách nội dung thành block.
- `as_points`, `as_entries`, `as_columns`.
- `candidate`/`convert`: thử layout, trả warnings khi phải cắt text.
- `options`: mọi layout kèm `current`, `available`, `reason`, `warnings`.
- `shorten` cắt text theo giới hạn và ghi warning.
- `plural` cho thông điệp.

Layout hỗ trợ: `points`, `steps`, `compare`, `columns`, `table`, `timeline`, `pyramid`, `funnel`, `stats`, `quote`.

### 11.7 Share

`share.rs` (dự kiến) port:

- `phone_page`: `<artifact>/lecture-phone.html`.
- `deck_look`: lấy look từ metadata hoặc `<html>` tag của deck cũ.
- `deck_records`: đọc transcript/knowledge/lecture/figures.
- `render_phone`: render lại phone copy.
- `qr_image`: SVG data URL.
- `tailscale_command`: tìm `tailscale`.
- `tailscale_link(port)`: chạy `tailscale serve status`/`tailscale status --json`, tìm URL tailnet + path `/distill/share`.
- Nếu Tailscale không có: `url=null`, `qr=null`, `tailscale.available=false`, vẫn cho download.

### 11.8 Export

`slide_export.rs` (dự kiến) port:

- Tìm Edge/Chrome: `DISTILL_BROWSER`, registry/paths chuẩn.
- Chuẩn bị page: bỏ controls/motion, mọi slide 1280×720, build steps hiện hết.
- PDF: một launch, `--headless --print-to-pdf`, mỗi slide một trang.
- PNG: một launch mỗi slide, `--headless --screenshot`, scale 1–3.
- Giới hạn 3 launch song song.
- Timeout 90 s mỗi launch; virtual time 5000 ms.
- Zip nhiều ảnh.
- Không gửi dữ liệu ra ngoài.

### 11.9 Trạng thái code hiện tại

| Hạng mục | Trạng thái |
|---|---|
| `deck::Text`/`Edit`/`slide_text` | Xong, `deck.rs` compile |
| Call site renderer | **20 lỗi**, xem §13 |
| `lecture_page(source, knowledge, lecture, figures, theme, phone, editable)` | Chưa tách; hiện có `render_lecture(... output path ...)` |
| Edit marker trong renderer | Chưa nối |
| Phone mode | Chưa |
| `lecture-edit.css`/JS | Chưa |
| `deck_edit.rs` | Chưa |
| `deck_structure.rs` | Chưa |
| `deck_convert.rs` | Chưa |
| `share.rs` | Chưa |
| `slide_export.rs` | Chưa |
| 9 route | Chưa nối |

---

## 12. Bảo mật

### 12.1 Token và Origin

- Token 32 byte, hex 64 ký tự.
- Chỉ yêu cầu cho method khác GET/HEAD/OPTIONS.
- Nếu request có `Origin`, phải khớp `http://<Host>`.
- So sánh token bằng `!=` chuỗi thường, **không** constant-time. Token là bí mật cục bộ; rủi ro timing thấp nhưng khác Python (`secrets.compare_digest`). Cân nhắc sửa.
- Token được nhúng vào HTML; bất kỳ ai đọc được HTML đều có token. Đây là mô hình bảo vệ chống CSRF, không chống người dùng cục bộ.

### 12.2 Host check — khác biệt quan trọng

Python (`distill/app.py:200-207`):

- Lấy `request.url.hostname`.
- Nếu không phải `127.0.0.1`, `localhost`, `::1` và không phải `/share/` GET/HEAD → 403.
- Điều này chặn DNS rebinding: kẻ tấn công trỏ domain của mình về 127.0.0.1, trình duyệt gửi `Host: evil.example`; Python từ chối.

Rust (`engine/src/main.rs:295-322`):

- Không kiểm tra `Host`.
- GET/HEAD/OPTIONS không cần token.
- Vì server bind loopback, máy khác không kết nối trực tiếp được, nhưng trình duyệt trên chính máy có thể bị DNS rebinding.
- Hệ quả lý thuyết: trang web độc hại có thể đọc `GET /api/library`, `/api/settings`, `/api/jobs`, `/api/generations/{id}/page` nếu dựng được origin trùng domain và resolve về 127.0.0.1. CORS không bảo vệ vì trình duyệt coi là same-origin sau rebinding.

Đây là **khác biệt hành vi so với Python**, chưa được ghi trong quyết định. Cần auditor xác nhận và đề xuất:

- Thêm Host allowlist cho mọi route trừ `/share/{id}`; hoặc
- Yêu cầu token cho GET (nhưng frontend hiện không gửi token cho GET — sẽ phải sửa frontend, trái mục tiêu); hoặc
- Kiểm tra `Sec-Fetch-Site`/`Origin` cho GET.

Khuyến nghị: Host allowlist, miễn `/share/` đúng như Python. Đây là thay đổi nhỏ, không ảnh hưởng frontend.

### 12.3 Security headers

Python set cho mọi response:

- `X-Content-Type-Options: nosniff`
- `Referrer-Policy: no-referrer`
- `Cache-Control: no-store`
- CSP mặc định nếu response chưa có:

```
default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:;
frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none';
frame-ancestors 'none'; form-action 'self'
```

Rust hiện **không** set các header này (grep không thấy trong `main.rs`). Đây là thiếu sót cần bổ sung. Đặc biệt `Cache-Control: no-store` quan trọng vì HTML chứa token.

### 12.4 Global API gate

Python dùng `asyncio.Lock` cho mọi request `/api/` trừ `/slides/export`, để relocation không chồng với thao tác khác. Rust không có gate tương đương. Cần kiểm tra:

- Relocation có thể chạy khi request khác đang đọc/ghi không.
- Hai request relocation đồng thời có thể cùng copy và swap.
- Backup đang chạy có thể giữ writer gate; request khác có bị timeout 15 s không.

### 12.5 Credentials

- Windows Credential Manager, service `visual-learning`.
- Layout giống Python keyring:
  - Nếu `UserName == provider`: target `visual-learning`.
  - Nếu khác: target `{provider}@visual-learning`.
  - Blob UTF-16LE.
- `set` chuyển credential service khi cần.
- `delete` xoá cả hai target.
- `CRED_PERSIST_ENTERPRISE`.
- Không ghi key ra file/log.
- Cần audit: Unicode, target length, lỗi khi credential đã tồn tại, hành vi khi user đổi tên connection.

### 12.6 CSP và sandbox

- Saved page/deck dùng `READER_POLICY`:

```
sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox;
default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline';
img-src data:; font-src data:; object-src 'none'; base-uri 'none'
```

- Trang app (`/`) không có CSP riêng trong Rust; Python có CSP mặc định. Thiếu này làm giảm lớp bảo vệ nếu HTML bị chèn.
- Export page dùng CSP riêng của slide_export (Phase 5).

### 12.7 Share path

- `/share/{id}` phải truy cập được qua Tailscale serve.
- Chỉ id 32 hex; không liệt kê, không đoán được.
- Phone copy là HTML tĩnh, không có API.
- Tailscale serve chỉ proxy path `/distill/share`; phần còn lại của app vẫn local.
- Cần audit: phone copy có chứa dữ liệu nhạy cảm ngoài slide không; có link ngược về API không; có token nào bị nhúng không.

---

## 13. Trạng thái build đỏ hiện tại

### 13.1 Kết quả

```
cargo build --release --bin distill-engine
→ error: could not compile `distill-engine` (bin "distill-engine") due to 20 previous errors; 1 warning emitted
```

20 lỗi, tất cả `E0308` hoặc "arguments to this function are incorrect", tất cả ở `renderer.rs`. Vị trí chính:

`435, 587, 592, 601, 606, 847, 1015, 1017, 1018, 1022, 1029, 1046, 1112, 1113, 1144, 1192, 1206, 1210, 1217, 1271`

Nhóm lỗi:

1. `deck::items(&[Text], ...)` nhận `&Vec<String>`.
2. `deck::Column { heading: Text, points: Vec<Text> }` nhận `String`/`Vec<String>`.
3. `deck::Entry { label: Text, text: Text }` nhận `String`.
4. `deck::point_choices(&Text, &[Text], bool)` nhận `""`/`&Vec<String>`.
5. `deck::fits(&[Text], f64)` nhận `&Vec<String>`.
6. `deck::small_icons(&[Text])` nhận `&[String]`.
7. `deck::timeline(&[(Text, Option<Text>, Option<Text>)])` nhận tuple `String`.
8. `deck::step_choices(&[Text], bool)` nhận `&Vec<String>`.
9. `deck::timeline_choices(&[Entry], bool)` nhận entry cũ.

### 13.2 Vì sao đây là refactor đang làm, không phải regression

- `deck.rs` đã có `Text`/`Edit` và compile.
- `renderer.rs` chưa được cập nhật theo kiểu mới.
- Không có thay đổi nào ở Python reference.
- Trước refactor, cùng codebase đã build xanh và test xanh (52 passed, 7 ignored).
- Mục tiêu của refactor là để một hàm layout render được cả output thường và output có marker chỉnh sửa, tránh nhân đôi toàn bộ renderer.

### 13.3 Cách xác nhận

```powershell
cd D:\Working\distill\engine
cargo build --release --bin distill-engine
cargo test --release --bin distill-engine
```

Sau khi sửa xong call site, kỳ vọng:

- Build xanh.
- Test hiện có vẫn xanh.
- HTML golden của page/lecture không đổi khi `editable=false`.

Đây là tiêu chí nghiệm thu tối thiểu cho refactor.

---

## 14. Quyết định thiết kế (decision log)

| ID | Quyết định | Lý do | Phương án bị loại |
|---|---|---|---|
| D1 | Path B: rewrite đầy đủ bằng Rust, strangler | Giữ Python làm chuẩn, port từng phần, so output | Giữ Python, chỉ bọc Tauri; lai Python/Rust |
| D2 | `engine/` là canonical, `src-tauri/` là shell | Build/test độc lập, dễ golden | Nhét business logic vào Tauri |
| D3 | Giữ HTTP API, không dùng IPC | Frontend không đổi; dễ so với Python | Chuyển sang Tauri commands |
| D4 | Token `x-distill` cho non-GET | Chống CSRF; frontend đã gửi header | Cookie/session |
| D5 | Bind `127.0.0.1:0` | Không lộ cổng cố định; tránh đụng cổng | Cổng cố định 8000 |
| D6 | Worker là Tokio task trong process | Đơn giản, không cần process phụ; lease SQLite đủ | Worker process riêng như Python |
| D7 | `DISTILL_WORKER` để bật worker | Cho phép test engine không chạy job | Luôn bật |
| D8 | WAL + max 1 connection | Ít tranh chấp, phù hợp SQLite | Pool nhiều connection |
| D9 | Relocation dùng `BEGIN IMMEDIATE` + `journal_mode=DELETE` | Copy an toàn, không writer chen | Copy nóng không khoá |
| D10 | Qwen Q4_K_M là model local duy nhất | Spike cho thấy nhanh/nhỏ/nhất quán hơn Q8 và Whisper | Q8_0, Whisper turbo |
| D11 | Timestamp local theo VAD chunk | Qwen không xuất timestamp; chấp nhận `≈` | ForcedAligner (không hỗ trợ vi) |
| D12 | Cloud giữ nguyên cho timestamp chính xác | Không đánh đổi chất lượng | Bỏ cloud |
| D13 | `serde_json` preserve_order | Giữ thứ tự key như Python | BTreeMap mặc định |
| D14 | `pyjson.rs` viết JSON/float giống Python | Byte parity | Dùng serde mặc định |
| D15 | Editable deck dùng `Text`/`Edit` + span | Một renderer cho cả hai mode; sửa một phần text | Renderer riêng cho edit mode |
| D16 | Version = SHA-256 16 hex của lecture+knowledge | Phát hiện sửa đồng thời | Timestamp |
| D17 | History tối đa 20 bước | Giới hạn bộ nhớ/file | Không giới hạn |
| D18 | QR dùng `qrcode` crate | Thuần Rust, không cần segno | Gọi Python |
| D19 | Export dùng Edge/Chrome có sẵn | Không cần engine PDF; đúng pixel | Thư viện PDF/SVG |
| D20 | Credentials dùng DPAPI layout Python | Tương thích keyring cũ | Lưu file |

---

## 15. Accepted deltas

Các khác biệt sau đã được chấp nhận. Auditor cần xác nhận chúng **thật sự** vô hại và không che lỗi.

| ID | Delta | Lý do | Cách kiểm tra |
|---|---|---|---|
| A1 | `generation.json` bỏ `duration_seconds`, `usage` khi so golden | Thời gian/usage phụ thuộc lần chạy | So phần còn lại; xác nhận field vẫn có trong output thật |
| A2 | Float trong JSON có thể viết khác | `pyjson` cố giống nhưng không hứa tuyệt đối | So textual; kiểm tra số âm, 0, rất nhỏ, rất lớn |
| A3 | DB page layout/`size_bytes` khác | Không ảnh hưởng nội dung | So schema + dữ liệu nghiệp vụ |
| A4 | `tools.local-whisper` chỉ true khi model size khớp | Tránh báo có tool khi thiếu model | Kiểm tra settings response |
| A5 | yt-dlp caption metadata/language có thể khác | Phiên bản yt-dlp và track chọn | So snippet text/timestamp; ghi nhận metadata |
| A6 | `what_if` node ordering | Python không deterministic | So tập node/edge, không so thứ tự |
| A7 | Cloud overlap dùng LCS > 0.88 thay `SequenceMatcher` | Không có port tương đương | So số chunk/ghép text trên fixture |
| A8 | QR bytes khác segno | Thư viện khác | Quét thử QR; so URL |
| A9 | AdGuard script bị loại khi so HTML | Môi trường người dùng chèn script | Xác nhận script không có trong output engine |
| A10 | `figures.json` rỗng chuẩn hoá `{"figures":[],"schema_version":"1.1"}` | Python có thể bỏ field | Xác nhận renderer không phụ thuộc field thiếu |

---

## 16. Bằng chứng kiểm thử

### 16.1 Rust unit tests

54 thuộc tính test trong cây hiện tại:

| File | Số test | Nội dung chính |
|---|---|---|
| `audio.rs` | 10 | VAD, chunk, Soniox, language, live |
| `downloader.rs` | 5 | lỗi yt-dlp, URL, caption, JSON3 |
| `models.rs` | 5 | default, evidence, grounding, presentation |
| `pipeline.rs` | 4 | snippet split, window, fixture |
| `chapters.rs` | 4 | round, count, depth, notes |
| `deck.rs` | 3 | figure, format_g, rotation |
| `figures.rs` | 3 | number, clock, bean path |
| `metrics.rs` | 3 | spacing, quarters, bundle |
| `model_profiles.rs` | 3 | defaults, overrides, order |
| `providers.rs` | 3 | settings, schema, retry-after |
| `provider_config.rs` | 3 | IDs, endpoint, labels |
| `pyjson.rs` | 3 | separator, sort, non-ASCII |
| `apparatus.rs` | 2 | drawings, catalogue |
| `renderer.rs` | 2 | escape, script breakout |
| `worker.rs` | 1 | publish generation |

7 test `#[ignore]` (live):

- `audio.rs`: `local_audio_live`, `soniox_live`, `local_youtube_live`.
- `downloader.rs`: `fetch_live_youtube`.
- `pipeline.rs`: `pipeline_fixture_live`, `figure_render_fixture_live`.
- `worker.rs`: `worker_once_live`.

Lần chạy xanh gần nhất: **52 passed, 7 ignored**. Cây hiện tại có 54 test; chênh lệch cần được thiết lập lại sau khi build xanh.

### 16.2 Live tests đã chạy

| Test | Kết quả | Ghi chú |
|---|---|---|
| Qwen local trên audio thật | Đạt | Tiếng Việt + tiếng Anh; timestamp theo đoạn |
| Soniox trên audio thật | Đạt | Speaker turns, timestamp chính xác |
| yt-dlp lấy caption | Đạt | Video có caption |
| Worker end-to-end | Đạt | Tạo job → tải → transcribe → pipeline → publish |
| Đóng cửa sổ | Đạt | Không còn engine/worker/sidecar |
| Groq live | **Chưa** | Không có API key |

### 16.3 Golden comparisons

- Page HTML: giống Python sau khi loại A1, A9, A10.
- Lecture HTML: giống Python sau khi loại A1, A9, A10.
- Figures: giống sau khi loại A6/A10.
- API golden: đã từng chạy cho các nhóm route trước Phase 5. **Hiện không tìm thấy script golden API trong repo/temp**, nên không thể chạy lại. Đây là lỗ hổng bằng chứng cần auditor biết.
- Golden generator còn lại: `tests_app/run_fixture_pipeline.py`, `tests_app/run_figure_fixture.py`.

### 16.4 Python tests làm spec

Các file sau mô tả hành vi cần port:

- `tests_app/test_deck_edits.py`
- `tests_app/test_deck_structure.py`
- `tests_app/test_share.py`
- `tests_app/test_slide_export.py`
- `tests_app/test_lecture.py`
- `tests_app/test_learning.py`
- `tests_app/test_figures.py`
- `tests_app/test_chapters.py`
- `tests_app/test_core.py`
- `tests_app/test_library_location.py`
- `tests_app/test_looks.py`
- `tests_app/test_metrics.py`
- `tests_app/test_local_whisper.py`
- `tests_app/test_provider_hub.py`

Auditor nên đọc các test này trước khi đánh giá route/Phase 5, vì chúng là đặc tả chính xác hơn brief.

### 16.5 Điều chưa được kiểm chứng

- Build xanh sau refactor.
- 9 route Phase 5.
- Installer trên Windows sạch.
- WebView2 trên máy đích.
- Groq.
- Share qua Tailscale thật.
- Export PDF/PNG trên máy không có Edge/Chrome.
- Hành vi khi thư viện nằm trên ổ mạng hoặc đường dẫn Unicode.
- Backup/restore toàn bộ.
- Credential Manager với key dài/Unicode.
- Đóng app khi worker đang chạy giữa pipeline.
- DNS rebinding (xem §12.2).

---

## 17. Lệnh build, test, golden

### 17.1 Build engine

```powershell
cd D:\Working\distill\engine
cargo build --release --bin distill-engine
```

### 17.2 Test engine

```powershell
cd D:\Working\distill\engine
cargo test --release --bin distill-engine
```

Lưu ý: PowerShell có thể trả exit code 1 sau dòng "Finished" do warning; kiểm tra phần `test result:`.

### 17.3 Live test

```powershell
$env:DISTILL_AUDIO = "D:\path\audio.wav"
$env:DISTILL_AUDIO_WORK = "D:\path\work"
$env:DISTILL_MODEL_DIR = "D:\path\models"
cargo test --release --bin distill-engine local_audio_live -- --ignored --nocapture
```

Các biến khác: `DISTILL_VIDEO`, `DISTILL_TRANSCRIBE`, `DISTILL_YTDLP`, `DISTILL_BROWSER`, `DISTILL_WORKER`, `DISTILL_ENGINE`, `DISTILL_UI`, `DISTILL_DATA_DIR`, `DISTILL_CONFIG_DIR`, `DISTILL_FIXTURE_SOURCE`, `DISTILL_FIXTURE_OUT`, `DISTILL_FIXTURE_PREFERENCES`, `DISTILL_FIGURE_FIXTURE`.

### 17.4 Golden fixture

```powershell
cd D:\Working\distill
$env:DISTILL_FIXTURE_SOURCE = "D:\Working\distill\tests_app\..."
$env:DISTILL_FIXTURE_OUT = "D:\temp\distill-fixture-python"
$env:DISTILL_FIXTURE_PREFERENCES = "..."
C:\Python314\python.exe tests_app\run_fixture_pipeline.py
```

Rồi chạy test Rust tương ứng và so file.

### 17.5 Stage bản chạy

```powershell
cd D:\Working\distill
.\package.ps1
```

Script stage vào `dist\Distill`, chạy smoke test:

- Engine khởi động, in `READY`.
- Tạo `library.sqlite3`.
- Đóng stdin, engine thoát trong 10 s.

Chưa tạo installer; `tauri.conf.json` có `bundle.active=false`.

---

## 18. Việc còn lại

### 18.1 Phase 5

1. Sửa 20 lỗi renderer; build xanh; test xanh.
2. Tách `lecture_page(source, knowledge, lecture, figures, theme, phone, editable) -> String`.
3. Thêm marker editable cho:
   - deck title
   - objectives
   - takeaways
   - `chapters.N.title`
   - slide title/notes/points
   - columns heading/points
   - entries label/text
4. Hidden slides mờ trong edit mode.
5. Phone mode + CSS.
6. `deck_edit.rs`: edit page, save, history, version.
7. `deck_structure.rs`: 9 op, undo/redo, layout, add/duplicate/move.
8. `deck_convert.rs`: convert + options + warnings.
9. `share.rs`: phone render, Tailscale, QR.
10. `slide_export.rs`: Edge/Chrome PDF/PNG, ZIP, CSP.
11. Nối 9 route với validation FastAPI-compatible.
12. Test Rust cho từng route; chạy lại golden.

### 18.2 Phase 6

1. Bật `bundle.active`.
2. Icon, metadata, WebView2 bootstrapper.
3. Stage `ui/`, tools, model downloader.
4. Installer NSIS/MSI.
5. Test trên Windows sạch không Python.
6. Kiểm tra đường dẫn Unicode, ổ mạng, quyền ghi.
7. Cắt Python khỏi bản phát hành.

### 18.3 Lỗ hổng đã biết

- Không có test trong `main.rs` (route/handler).
- Không có API golden script trong repo.
- Không có test tích hợp Tauri (chỉ chạy tay).
- Không có test relocation đồng thời.
- Không có test backup/restore.
- Không có test share/export.
- `%TEMP%/` nằm trong repo root, chưa track; cần dọn trước khi commit.

---

## 19. Checklist audit ưu tiên

### P0 — Chặn phát hành

1. **Build và test**: sửa 20 lỗi; xác nhận `cargo test` xanh; ghi lại số test thật.
2. **Host check**: thêm hoặc biện luận §12.2; kiểm tra `/share` vẫn hoạt động.
3. **Worker bật**: xác nhận shell set `DISTILL_WORKER=1`; nếu không, job desktop sẽ không chạy.
4. **Vòng đời**: đóng cửa sổ khi worker đang chạy; kiểm tra không còn `distill-engine.exe`, `transcribe-cli.exe`, `ffmpeg.exe`, `yt-dlp.exe`.
5. **9 route**: hợp đồng JSON/status/HTML đúng `app.py`; validation không lộ key.
6. **Parity**: chạy lại golden page/lecture/figures; xác nhận không có delta mới.

### P1 — Đúng nghiệp vụ

7. **Edit mode**: marker đủ field; span Unicode; notes giữ paragraph; version/history đúng.
8. **Structure**: 9 op; undo/redo; add/duplicate/move; hidden slide; layout conversion warnings.
9. **Convert**: `available/reason/warnings`; không cắt text âm thầm.
10. **Share**: phone copy không lộ API/token; Tailscale path đúng; QR URL đúng.
11. **Export**: hidden slides bị loại; scale; theme; ZIP; lỗi không có browser.
12. **DB**: schema khớp Python; relocation transaction; backup; WAL sau kill.
13. **Pipeline**: cache/fingerprint; checkpoint; cancel; retry; quota.
14. **Providers**: Codex/Claude/DeepSeek/API; lỗi auth; retry-after; schema strict.

### P2 — Chất lượng và bền vững

15. **Security headers**: nosniff, referrer, cache-control, CSP mặc định.
16. **Constant-time token**.
17. **Global API gate** hoặc chứng minh không cần.
18. **Logging**: không lộ key/nội dung nhạy cảm.
19. **Unicode paths**.
20. **Installer** trên máy sạch.
21. **Tài liệu**: spec cũ nói 38 route; brief này nói 42. Cập nhật spec.
22. **Git**: commit rewrite theo lát cắt; dọn log/temp.

---

## 20. Rủi ro và câu hỏi mở

1. **Parity renderer**: refactor `Text` có thể làm đổi output ở các nhánh `trim`, `labelled`, `figure` nếu span/limit sai. Cần golden chặt.
2. **Python route count**: spec ghi 38, thực tế 42. Có route nào bị bỏ sót ngoài 9 route Phase 5 không?
3. **Worker mặc định tắt**: nếu shell không bật, mọi job treo ở `queued`. Đây là lỗi nghiêm trọng nếu có.
4. **Job Object**: nếu Tauri crash trước khi attach, engine có thể sống sót. Cần kiểm tra thứ tự attach.
5. **`std::process::exit(0)`**: không đóng DB pool; WAL recovery có thể mất dữ liệu nếu ổ đĩa lỗi. Cân nhắc shutdown mềm.
6. **Relocation**: không có gate toàn cục; có thể race với request khác.
7. **Host check**: xem §12.2. Đây là lỗ hổng bảo mật tiềm năng, không chỉ là khác biệt.
8. **Token trên GET**: nếu thêm Host check, có cần token cho GET không? Khuyến nghị không, để giữ frontend.
9. **Tailscale**: `tailscale_link` phụ thuộc CLI và output; cần test thật.
10. **Export**: Edge/Chrome headless có thể khác phiên bản; cần test trên máy sạch.
11. **Qwen**: chất lượng trên audio nhiễu, nhạc dạo, nhiều người nói chưa được đánh giá đầy đủ.
12. **Groq**: chưa có bằng chứng.
13. **Uncommitted work**: rủi ro mất toàn bộ nếu ổ hỏng. Cần commit sớm.

---

## 21. Phụ lục

### 21.1 Biến môi trường

| Biến | Dùng cho |
|---|---|
| `DISTILL_DATA_DIR` | thư viện |
| `DISTILL_CONFIG_DIR` | cấu hình |
| `DISTILL_MODEL_DIR` | model Qwen |
| `DISTILL_TRANSCRIBE` | đường dẫn `transcribe-cli.exe` |
| `DISTILL_YTDLP` | đường dẫn `yt-dlp.exe` |
| `DISTILL_BROWSER` | đường dẫn Edge/Chrome |
| `DISTILL_WORKER` | bật worker |
| `DISTILL_ENGINE` | đường dẫn engine cho shell |
| `DISTILL_UI` | thư mục UI |
| `DISTILL_AUDIO` | audio cho live test |
| `DISTILL_AUDIO_WORK` | thư mục work cho live test |
| `DISTILL_VIDEO` | video ID cho live test |
| `DISTILL_FIXTURE_SOURCE` | fixture source |
| `DISTILL_FIXTURE_OUT` | output fixture |
| `DISTILL_FIXTURE_PREFERENCES` | preferences fixture |
| `DISTILL_FIGURE_FIXTURE` | figure fixture |
| `DISTILL_SELFHOST_API_KEY` | test API key |
| `DISTILL_TEST_PORT` | cổng test |

### 21.2 Giới hạn

| Giới hạn | Giá trị |
|---|---|
| Audio import | 1 GiB (`AUDIO_LIMIT`) |
| Transcript import | 20 MiB (`IMPORT_LIMIT`) |
| Body route khác | 21 MiB (`IMPORT_LIMIT + 1 MiB`) |
| Lecture title | 160 ký tự |
| Objective | 240 |
| Takeaway | 260 |
| Slide title | 140 |
| Slide text | 260 |
| Notes | 1600 |
| Chapter title | 250 |
| Slide edits | 1..600 |
| History | 20 bước |
| Export scale | 1..3 |
| Export timeout | 90 s/launch |
| Export parallel | 3 |
| Worker lease | `LEASE_SECONDS` trong `worker.rs` |

### 21.3 ID và định dạng

- Job ID: 32 hex.
- Generation ID: 32 hex.
- Edit version: 16 hex (SHA-256 rút gọn).
- `span`: `"start:end"` theo ký tự.
- Slide address: `[part, index]` hoặc `"part.index"`.
- Phone page: `lecture-phone.html`.
- History: `edit-history.json`.

### 21.4 Thuật ngữ

| Thuật ngữ | Nghĩa |
|---|---|
| Source | transcript gốc + snippet + metadata |
| Knowledge | unit, relationship, section, chapter, limitation |
| Presentation | visual form được chọn |
| Figures | hình giải thích sinh từ knowledge |
| Lecture | part/slide cho deck |
| Generation | một lần publish page/deck |
| Checkpoint | dữ liệu stage lưu trong SQLite |
| Lease | quyền xử lý job có thời hạn |
| Look | theme/CSS cho page/deck |
| Reader policy | CSP sandbox cho page/deck |

### 21.5 Liên kết

- Spec gốc: `docs/superpowers/specs/2026-11-08-distill-rust-rewrite-design.md`
- Python reference: `distill/app.py`
- Rust engine: `engine/src/main.rs`
- Tauri shell: `src-tauri/src/main.rs`
- Packaging: `package.ps1`
- Golden generators: `tests_app/run_fixture_pipeline.py`, `tests_app/run_figure_fixture.py`
- Python behavior specs: `tests_app/test_deck_edits.py`, `test_deck_structure.py`, `test_share.py`, `test_slide_export.py`

---

## 22. Kết luận ngắn cho auditor

Đây là bản rewrite đang đi đúng hướng nhưng **chưa hoàn tất và chưa được chứng minh lại**. Phần lõi (audio, worker, pipeline, renderer, figures) đã từng chạy và có bằng chứng; Phase 5 đang dở; build hiện đỏ vì refactor có chủ ý; bảo mật local boundary thiếu một lớp so với Python.

Ưu tiên audit:

1. Làm build xanh và chạy lại test — đừng tin số liệu cũ.
2. Kiểm tra Host check và worker bật.
3. Chạy lại golden page/lecture/figures.
4. Đọc `tests_app/test_deck_*.py`, `test_share.py`, `test_slide_export.py` trước khi đánh giá 9 route.
5. Kiểm tra vòng đời process khi worker đang chạy.

Mọi kết luận nên kèm lệnh và output thực tế, không dựa vào brief này.
