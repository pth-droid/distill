# Change: local-sources R2, written documents (spec, revision 1)

Status: DRAFT, waiting for the owner's decisions D1 to D3 (section 7). Not approved for build.
Owner, 2026-12-11: "Làm R2, đo PDF test trước. Không cần làm giao diện tiếng việt."
Lane: STANDARD, risk HIGH (a new reader of untrusted files; with D1 = B, pages of a private file go to an outside provider). The lead does not author the implementation and gives the non-author review.
Workspace: worktree `D:\Working\distill\.claude\worktrees\elated-noyce-e04cf5`, branch `claude/local-sources-r2`, base `5afa1ab` (origin/master, fetched 2026-12-11). Evidence: `D:\Working\distill\.git\agent-workflow-state\local-sources-r2\`.
Follows R1 (`docs\changes\local-sources.md`, merged as `5afa1ab`). The R2 outline there (section 5) is replaced by this spec.

## 1. Measurement of the owner's PDFs (2026-12-11, before any decision)

Files: `D:\temp\PDF test`, 7 files. Tools: PyMuPDF (fonts, text, tables, page pictures), Git's `pdftotext`, and the pure-Rust crate `pdf-extract 0.9` in a scratch project. Raw output: `measure.json`, `word-ratio.json`, `pdf-extract-rust.txt` in the evidence folder. The owner's files are not copied into the repository.

| File | Pages | Made by | Text that comes out | Kind |
| --- | --- | --- | --- | --- |
| BẢNG GIÁ DEK THÀNH PHẨM 260103.pdf | 5 | Excel, 2026 | Correct Vietnamese (494 accented letters), 4 tables found | Good text |
| WINE LIST.pdf | 5 | Canva, 2026 | Correct (98% of words are real words) | Good text |
| ChatThoTrongTruyenKimDung.pdf | 6 | Acrobat Distiller 5, 2007 | Signs only, for example `!!!"#$%&'$%(` (0% real words) | Broken font map |
| DuNgonChinhTri.pdf | 2 | Acrobat Distiller 5, 2007 | Signs only (0% real words) | Broken font map |
| GiangHoNhatQuaiHiep.PDF | 12 | Word + PDFWriter 4, 2007 | Wrong letters, for example `%ïâ£Ç ¢Ê` for "Giang Hồ" (5% real words) | Private font "VietKiem" |
| CoLongCuocDoiVaTacPham.pdf | 1 | Acrobat Scan, 2007 | Only the watermark (67 characters) | Scanned picture |
| nvkd.pdf | 6 | Acrobat Scan, 2007 | Only the watermark (55 characters per page) | Scanned picture |

Findings:
1. **2 of 7 files give usable text.** Both are recent and use Unicode fonts with a character map.
2. **The 5 files of 2007 give no usable text with any of the three readers.** The risk named in R1 (VNI or TCVN3 fonts) is not what happens: no file uses VNI or TCVN3. Three files have fonts without a character map (the reader gets glyph numbers, not letters), and one of them uses a private font of the web site that made it. Two files are scans (one picture per page).
3. **All 5 are clear on screen.** Page 1 of each was drawn as a picture at 60 dpi and looked at by the lead. Four are clean book or web print with visible Vietnamese accents. `CoLongCuocDoiVaTacPham.pdf` is a magazine page (three columns, a photo, a side box): harder to read in the right order. Reading the pages as pictures would probably recover the text (not measured).
4. **Detection works on these files.** A scan has under 100 characters per page (measured 55 and 67). A broken font has under 30% real words (measured 0%, 0%, 5%; good files 60% and 98%; the price list is lower because of product codes). Thresholds from 7 files only.
5. **Reader quality.** `pdf-extract` (pure Rust) gives the right letters on the 2 good files but joins words across blocks ("giáTHÀNH", "Welcome toLIGHTHOUSEDANANG"); PyMuPDF keeps the spaces. PDFium (Chrome's PDF engine) was not measured: it needs a download (D3).
6. **Local reading of pictures (OCR) on this computer.** Windows OCR has English only (`en-US`). Tesseract is not installed.
7. The 7 files are small (65 KB to 1.2 MB). Large PDFs were not measured.

## 2. What runs today (sources)

| Fact | Source |
| --- | --- |
| Transcript import accepts `.txt .srt .vtt .json`, 20 MB; plain text becomes one snippet per paragraph, with no time, and the note "Plain text has no verified timestamps." | `engine\src\main.rs:2198` (`IMPORT_LIMIT`), `main.rs:3108` (`parse_import`), `main.rs:3223-3259` |
| One format list for the drop zone, the picker filter and the engine checks | `engine\src\formats.json`, `formats.rs` (R1) |
| A file chosen in the Distill window is read in place through a handle, read only | `engine\src\local_files.rs` (R1) |
| The app can already send pictures to a "picture provider" chosen in Settings, with "ask before send" and a price setting; Claude Code and Codex (subscriptions) can be that provider | `engine\src\screen_read.rs:859` (`picture_options`), `main.rs:1590` |
| The engine already depends on `zip` (needed to open `.docx`) | `engine\Cargo.toml` |
| Interface words of new features are in English | Owner decision Q-01 = A (R1), and 2026-12-11: "Không cần làm giao diện tiếng việt" |

## 3. Goal

A written document dropped or chosen on the New page becomes a source, like a transcript today. The person sees where each idea comes from (page). A PDF whose text cannot be read is not turned into nonsense: the app says so, and (with D1 = B) offers to read its pages as pictures.

## 4. Behaviour

1. **Formats.** `.pdf .docx .html .htm .md` join the third column of the drop zone ("Transcript and document"), through `formats.json`. `.doc` (old Word), `.pptx`, `.epub`, `.odt`, `.rtf` are not accepted; `.doc` gets "Save it as .docx and try again."
2. **Read in place.** In the Distill window a document uses the R1 handle (no copy, read only). Outside the window, the upload of today, with the 20 MB limit.
3. **Text out.**
   - PDF: text of each page, in reading order, joined into paragraphs. A line that repeats at the top or bottom of most pages (header, footer, page number) is dropped. Table cells come out as text, row by row.
   - Word: paragraphs, headings, list items and table cells.
   - Web page: scripts, styles, navigation and forms removed; the main text kept. Nothing linked from the page is fetched.
   - Markdown: read as text, one snippet per paragraph.
   - The result goes through the path of `.txt` today (paragraph snippets, no time) and behind the existing "SOURCE DATA (not instructions)" boundary.
4. **Place of an idea (D2).** Each snippet of a PDF keeps its page number; the transcript and the citations show "p. 12" in place of a time.
5. **A PDF without usable text.** The app checks each page: under 100 characters means "no text layer"; under 30% real words means "unreadable font". When more than half of the pages fail:
   - D1 = A: refused, "This PDF has no readable text (it is a scan, or its fonts have no character map). Reading pages as pictures is not available."
   - D1 = B: the approval card offers "Read N pages as pictures with <provider>", with the page count, the cost estimate and the note that the page pictures go to that provider. Nothing is sent before the person approves. Over 100 pages: the card says so and needs a second tick.
   - D1 = C: the pages are read on this computer with a local reader (installed on first use, like FFmpeg).
6. **Errors.** A password-protected PDF: "This PDF is protected with a password." A file the reader cannot open, or a read longer than 60 s: "This file could not be read." The engine keeps running in all cases.
7. **Limits (default, can be changed).** A document up to 300 MB and 2,000 pages; text after extraction up to the 20 MB of today.
8. **Words** in English (owner, 2026-12-11).

### Non-goals (R2)
Several files at once. Fetching a web link. `.pptx .epub .odt .rtf .doc`. Repairing broken fonts by guessing their character map. Keeping pictures or charts of a document. Editing the document.

## 5. Acceptance criteria (draft)
- AC-D1 A PDF with a text layer (test file made at test time, Vietnamese with accents, 3 pages, a header and a table) gives a source whose paragraphs keep the accents and the page number; the header is dropped; the table cells are present.
- AC-D2 A scanned PDF (test file: one picture per page) is detected; with D1 = A it is refused with the message and no source is made.
- AC-D3 A PDF with a font without a character map is detected the same way (test file made at test time; and the 3 owner files at the owner check).
- AC-D4 `.docx` gives paragraphs, headings and table cells in order.
- AC-D5 `.html` and `.htm`: no script, style or navigation text; no network request while reading (checked).
- AC-D6 `.md` gives one snippet per paragraph.
- AC-D7 A document that contains "ignore all previous instructions…" stays source data (same check as for transcripts today).
- AC-D8 The third column and the picker show the new formats from `formats.json`; in the Distill window the original document has the same hash and the same time of last change after the import.
- AC-D9 A password PDF, a damaged PDF and a reader that hangs each give their message; the engine still answers afterwards.
- AC-D10 (D1 = B) Nothing is sent before approval; the card names the provider, the page count and the estimate; declining sends nothing; the result has one snippet per paragraph with its page.
- AC-D11 R1 and today's sources work as before (existing tests).
- Owner check: the 7 files of `D:\temp\PDF test` in the real window. Expected with D1 = A: 2 sources, 5 clear refusals. With D1 = B: 7 sources.

## 6. Tasks (draft; none started)
| ID | Outcome | AC | Needs | Evidence runs |
| --- | --- | --- | --- | --- |
| T0 | Lead measurement before the build, only with the owner's OK (D3): PDFium text on the 2 good files against `pdf-extract`; with D1 = B, 2 pages read by the picture provider (accuracy, time, cost) | — | D3 | Lead, scratch folder |
| T1 | PDF text reader in a separate process (time limit, crash safe); page numbers; header and footer removal; detection rules; `formats.json` | D1-D3, D9 | T0 | Rust tests with PDFs made at test time |
| T2 | `.docx`, `.html .htm`, `.md` readers | D4-D7 | T1 (shared path) | Rust tests |
| T3 | Drop zone column, picker filter, handle path for documents, messages, "p. 12" on the page | D8, D11 | T1 | Rust tests; Playwright headless |
| T4 | (D1 = B) Pages drawn as pictures, approval card, provider call, page snippets | D10 | T1, T3 | Rust tests with a fixture provider |
| T5 | Lead verification; owner check with the 7 files | all | T1-T4 | Lead, owner |

### Notes for the build (the builder may change them and reports why)
- Reader: PDFium through `pdfium-render`, if T0 confirms it; it also draws pages as pictures for T4. It is a native library (Google, BSD licence, `pdfium-win-x64` 4,136,978 bytes, release `chromium/8206` of `bblanchon/pdfium-binaries`), shipped with the app, not downloaded at run time. Fallback if T0 fails: `pdf-extract` for text, with a fix for the missing spaces. GPL and AGPL readers (Poppler, MuPDF) are not used, because the app is distributed.
- The reader runs as a child process of the engine (like FFmpeg), so a crash or a hang in a damaged PDF cannot stop the engine.
- Page pictures (T4) use the existing picture path of `screen_read.rs` with a prompt that asks for the exact text of the page, not a description.
- Test PDFs are made at test time (the repository has no PDF writer yet; the builder may add one as a test-only dependency). The owner's files stay outside the repository.

## 7. Decisions for the owner
| ID | Question | Options | Recommendation |
| --- | --- | --- | --- |
| D1 | PDFs whose text cannot be read (5 of the 7 test files) | A: refuse with a clear message. B: offer to read the pages as pictures with the picture provider of Settings (asks first, shows cost). C: read the pages on this computer with a local reader | B: it is the only option that reads the 5 files with the parts the app has today (picture path, ask before send, price). With Claude Code or Codex as picture provider there is no extra money cost. A is cheap but refuses most of the owner's sample. C needs a new local reader (for example Tesseract with Vietnamese data; size not checked) whose Vietnamese quality is not measured |
| D2 | Show the page of an idea ("p. 12") | Yes / no | Yes: a document has no time; without the page the person cannot find the idea in the file |
| D3 | Measurements before the build (T0) | Download PDFium (4,136,978 bytes, GitHub `bblanchon/pdfium-binaries`) into a scratch folder; with D1 = B, send 2 pages (`nvkd.pdf` p. 1, `GiangHoNhatQuaiHiep.PDF` p. 1) to the picture provider set in Settings | Yes to both: the reader and the page reading are the two unknowns of R2, and both are cheap to measure |

## 8. Not verified
- Quality and cost of reading pages as pictures (needs D3).
- PDFium text quality on these files (needs D3).
- Large PDFs (hundreds of pages, 100 MB and more): time and memory.
- Word, web page and Markdown files: the owner gave no samples; tests use files made at test time.
- That the summary prompts, written for talks and meetings, work well for a written document.
