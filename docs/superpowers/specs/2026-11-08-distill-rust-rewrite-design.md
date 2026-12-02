# Distill Rust Rewrite — Design

Ngày: 2026-11-08
Trạng thái: chờ duyệt

## 1. Mục tiêu

- Thay backend Python bằng Rust, giữ nguyên frontend HTML/CSS/JS.
- Dùng Tauri 2 làm vỏ desktop: cửa sổ native, không CMD, đóng là dừng toàn bộ.
- Dùng Qwen3-ASR-1.7B làm ASR local mặc định.
- Phát hành một installer Windows; máy đích không cần Python.
- Giữ dữ liệu và thư viện hiện tại.

## 2. Không phải mục tiêu

- Không viết lại frontend.
- Không chuyển nghiệp vụ sang Tauri IPC; giữ HTTP API hiện tại.
- Không làm mobile, auto-update, tray trong v1.
- Không đổi cloud provider (Soniox, Groq, Codex, Claude, DeepSeek) trừ khi cần.
- Không giữ Python làm đường chạy chính sau khi hoàn tất.

## 3. Ràng buộc

- Windows 10/11 x64, WebView2.
- Máy phát triển: Ryzen 9 7950X, 32 GB RAM, không GPU rời.
- Dữ liệu hiện tại: `%LOCALAPPDATA%\VisualLearning`; thư viện đang ở `D:\temp\ytb-summarize lib`.
- Hợp đồng HTTP hiện tại: 38 endpoint; frontend gọi `fetch` cùng origin.
- Python vẫn chạy được trong suốt quá trình chuyển để làm bản tham chiếu.

## 4. Kiến trúc

- Tauri 2 shell (Rust) + WebView2.
- `distill-engine.exe` (Rust, Axum) chạy `127.0.0.1:<port>`; phục vụ static UI và API.
- SQLite qua `sqlx`; worker là Tokio task trong cùng process, dùng lease trong SQLite.
- Sidecar:
  - `transcribe-cli.exe` (transcribe.cpp) + Qwen3-ASR-1.7B GGUF.
  - `ffmpeg.exe`, `ffprobe.exe`, `yt-dlp.exe`.
- Tauri spawn engine, đọc `READY <port>`, rồi navigate.
- Đóng cửa sổ: gửi tín hiệu shutdown, chờ engine dừng, fallback kill cây process bằng Windows Job Object.
- Frontend không đổi; API cùng origin.

## 5. ASR

- Model: Qwen3-ASR-1.7B GGUF, **chốt Q4_K_M (1,23 GB)** — model duy nhất cho v1. Q8_0 bỏ khỏi phạm vi (spike cho thấy chậm hơn, nặng gấp đôi, không có lợi ích đo được).
- Runtime: transcribe.cpp CLI sidecar. Nếu build Windows khó, dùng llama.cpp `llama-mtmd-cli`.
- Timestamp:
  - YouTube có caption: giữ timestamp chính xác như hiện tại.
  - Đường Qwen: chia audio bằng VAD thành đoạn 20–40 giây; start/end của đoạn thành timestamp của snippet. Đây là timestamp gần đúng; UI đánh dấu `≈`.
  - Không dùng Qwen3-ForcedAligner vì không hỗ trợ tiếng Việt.
  - Khi cần timestamp chính xác hoặc phân biệt người nói, người dùng chọn provider online (Soniox, Groq) trong settings — kênh này giữ nguyên, không đổi.
- Ngôn ngữ: auto-detect; người dùng vẫn đặt được ngôn ngữ nguồn. Nếu transcribe.cpp không nhận hint, chấp nhận auto-detect.
- Chống lỗi: giới hạn token theo giây audio, `no_repeat_ngram`, VAD bỏ khoảng lặng, retry khi decoder lặp.

## 6. Chuyển đổi

Chiến lược strangler: Rust và Python chạy song song; port từng module; so sánh output trước khi xóa Python.

- **Phase 0 — Spike Qwen.** Chạy Qwen3-ASR-1.7B trên 2–3 file audio thật; đo RTF, RAM, chất lượng tiếng Việt, timestamp theo đoạn. Dừng nếu CPU quá chậm.
- **Phase 1 — Vỏ.** Tauri 2 + Axum + SQLite + config/storage + health/ready; frontend load được.
- **Phase 2 — Hợp đồng API.** Models và 38 endpoint; golden test với Python.
- **Phase 3 — Nguồn và audio.** Downloader, ffmpeg, Qwen sidecar, worker.
- **Phase 4 — Pipeline.** Providers, prompt, extraction, review.
- **Phase 5 — Trình bày.** Renderer, figures, deck layouts, share.
- **Phase 6 — Đóng gói.** Installer, icon, WebView2 bootstrapper, test trên Windows sạch, cắt Python.

## 7. Kiểm thử

- Golden output: cùng transcript → cùng HTML sau khi chuẩn hóa ID và timestamp.
- API contract test: Rust trả cùng shape như Python.
- Lifecycle test: mở, chạy job, đóng; không còn process hoặc port.
- Installer test trên Windows sạch, không Python.
- ASR test: 2–3 bài giảng tiếng Việt và tiếng Anh; so WER mẫu và tốc độ.

## 8. Rủi ro

- Qwen 1.7B trên CPU có thể chậm hơn Whisper turbo đáng kể. Nếu RTF > 2 (chậm hơn 2× thời gian thực), dùng Q4_K_M, 0.6B, hoặc cloud.
- Không có timestamp tiếng Việt chính xác; chỉ có timestamp theo đoạn.
- Qwen có thể lặp trên audio nhiễu; cần guardrail.
- transcribe.cpp build Windows có thể vướng CMake/OpenBLAS; llama.cpp là phương án dự phòng.
- Model 1,2–2,2 GB; nên tải lần đầu với SHA-256 thay vì nhét vào installer.
- Renderer/figures là phần port lớn nhất; dễ lệch output.

## 9. Tiêu chí chấp nhận

- Mở bằng cửa sổ native, không CMD.
- Thư viện cũ mở được; trang cũ render giống bản Python.
- YouTube có caption chạy như cũ.
- Video không caption / audio import tiếng Việt chạy bằng Qwen; chapter count đúng; timestamp gần đúng.
- Đóng cửa sổ: engine, worker, sidecar đều dừng; không còn process.
- Installer chạy trên Windows sạch có WebView2.

## 10. Quyết định đã chốt

- Model tải lần đầu (SHA-256), không nhét vào installer: chỉ Q4_K_M.
- Chạy trên CPU; nếu máy có GPU rời (Vulkan) thì tự dùng.
- Q4_K_M là mặc định duy nhất; không có lựa chọn quant trong settings v1. Chỉ xem lại nếu gặp lỗi độ chính xác thực tế.
- transcribe.cpp là runtime chính; llama.cpp prebuilt là dự phòng.
- Worker là Tokio task trong cùng process; giữ cơ chế lease/checkpoint trong SQLite.
- UI hiển thị `≈ mm:ss`, gạch dưới nét đứt, tooltip “gần đúng”, vẫn bấm được. YouTube có caption giữ link chính xác.
- Timestamp chính xác hoặc diarization: chọn provider online (Soniox/Groq) như hiện tại.

## 11. Kết quả Phase 0 — spike (2026-11-08, Ryzen 9 7950X CPU)

Audio kiểm tra: `jfk.wav` (11 s, tiếng Anh), `vi-16k.wav` (190 s, tiếng Việt, TEDx Hoang Nam Tien, gồm cả nhạc dạo đầu).

| Chỉ số | Qwen3-ASR-1.7B Q4_K_M | Qwen3-ASR-1.7B Q8_0 | faster-whisper large-v3-turbo |
|---|---|---|---|
| 190 s tiếng Việt (wall) | **69,4 s (≈2,7× thời gian thực)** | 84,6 s (≈2,2×) | 81,3 s (≈2,3×) |
| 11 s tiếng Anh (wall) | 2,3 s (≈4,8×) | 4,8 s (≈2,3×) | — |
| RAM (weights) | ~1,25 GB | ~2,08 GB | ~1,6 GB (float32) |
| Chất lượng tiếng Việt | Tốt, có dấu câu | Tốt, không dấu câu | Lặp hallucination 5 lần trên nhạc dạo |
| Timestamp từ model | Không (unsupported granularity) | Không | Có (word) |

Kết luận:
- **Chốt Q4_K_M là model duy nhất** — nhanh hơn Q8_0 và faster-whisper trên cùng audio, nhỏ hơn một nửa, có dấu câu tự nhiên. Q8_0 bỏ khỏi phạm vi.
- Model không tự xuất timestamp nào cả; timestamp từ VAD (đúng như thiết kế mục 5).
- Nhóm decode chiếm ~90% thời gian; nếu sau này cần nhanh hơn, thử OpenBLAS build (tài liệu ghi 10–15× cho host decoder).
- Thang dự phóng cho bài giảng 1 giờ: ~20–25 phút với Q4_K_M trên máy này (RTF ≈ 0,36–0,43).

