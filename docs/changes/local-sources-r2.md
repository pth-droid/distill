# Change: local-sources R2, written documents (spec, revision 3)

Status: APPROVED for build, revision 3. Owner, 2026-12-11: "Làm R2, đo PDF test trước. Không cần làm giao diện tiếng việt."; "D1 B, D2 không, D3 ok"; then "D4 C: bỏ đo, xây". The approval covers the new libraries named in section 6a.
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

## 1a. T0 measurements (2026-12-11, after D3 = ok)

**Part 1, PDFium (done).** `pdfium-win-x64.tgz` of `bblanchon/pdfium-binaries` release `chromium/8206`: 4,136,978 bytes, SHA-256 `6B24B1D1247E2471EF90042546EC8500BFFC3D6948B03C367BC148E87DD45489`; `pdfium.dll` unpacked is 8,073,216 bytes. Read through `pdfium-render 0.8` in a scratch project (`pdfr`, kept in the lead's scratch folder).
- The 2 good files: right letters and accents, and the spaces between blocks are kept ("Bảng giá THÀNH PHẨM", "Welcome to LIGHTHOUSE"), where `pdf-extract` joins them. Text of a whole file in 13 ms or less.
- The 3 broken-font files: the same signs as the other readers. The 2 scans: 0 characters (the watermark is not in the text layer for PDFium).
- Drawing page 1 as a picture 1240 pixels wide (about 150 dpi on A4): 14 to 44 ms per page; PNG of 0.15 to 1.7 MB.
- Detection numbers per page with PDFium: price list `[55, 1571, 1585, 2855, 178]`, wine list `[107, 201, 1206, 1288, 1349]`. One cover page of each good file is short, so the rule must count the whole file ("more than half of the pages"), not one page.
- Result: PDFium is the reader of R2 (text and page pictures).

**Part 2, reading 2 pages as pictures (blocked).** The library at `D:\temp\ytb-summarize lib` has no picture provider chosen; its text provider is Codex. The 2 pages (`nvkd.pdf` p. 1, `GiangHoNhatQuaiHiep.PDF` p. 1, drawn by PDFium) were given to `codex exec` with the flags of the app's picture call. Both calls failed in 5 s with "Your workspace is out of credits. Ask your workspace owner to refill in order to continue." Nothing was read. Accuracy, time and cost of reading pages: not measured.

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

A written document dropped or chosen on the New page becomes a source, like a transcript today. A PDF whose text cannot be read is not turned into nonsense: the app says so, and (with D1 = B) offers to read its pages as pictures.

## 4. Behaviour

1. **Formats.** `.pdf .docx .html .htm .md` join the third column of the drop zone ("Transcript and document"), through `formats.json`. `.doc` (old Word), `.pptx`, `.epub`, `.odt`, `.rtf` are not accepted; `.doc` gets "Save it as .docx and try again."
2. **Read in place.** In the Distill window a document uses the R1 handle (no copy, read only). Outside the window, the upload of today, with the 20 MB limit.
3. **Text out.**
   - PDF: text of each page, in reading order, joined into paragraphs. A line that repeats at the top or bottom of most pages (header, footer, page number) is dropped. Table cells come out as text, row by row.
   - Word: paragraphs, headings, list items and table cells.
   - Web page: scripts, styles, navigation and forms removed; the main text kept. Nothing linked from the page is fetched.
   - Markdown: read as text, one snippet per paragraph.
   - The result goes through the path of `.txt` today (paragraph snippets, no time) and behind the existing "SOURCE DATA (not instructions)" boundary.
4. **Place of an idea (D2 = no).** No page number is shown. Snippets have no time, as for `.txt` today.
5. **A PDF without usable text (D1 = B).** The app checks each page: under 100 characters means "no text layer"; under 30% real words means "unreadable font". When half of the pages or fewer fail, the source is made from the good pages, the failed pages are left out, and the source notes "N pages had no readable text". When more than half of the pages fail, no source is made from the text; the app makes a job whose approval card offers "Read N pages as pictures with <provider>", with the page count, the cost estimate and the note that the page pictures go to that provider. Nothing is sent before the person approves. Over 100 pages: the card says so and needs a second tick. With no picture provider that can read pictures, the card says "Choose a picture provider in Settings to read this PDF" and nothing is sent. A provider error (for example no credits) stops the reading with the provider's message; pages already read are kept for a retry.
6. **Errors.** A password-protected PDF: "This PDF is protected with a password." A file the reader cannot open, or a read longer than 60 s: "This file could not be read." PDFium missing next to the app: "The PDF reader is missing. Reinstall Distill." The engine keeps running in all cases.
7. **Limits (default, can be changed).** A document up to 300 MB and 2,000 pages; text after extraction up to the 20 MB of today.
8. **Words** in English (owner, 2026-12-11).

### Non-goals (R2)
Several files at once. Fetching a web link. `.pptx .epub .odt .rtf .doc`. Repairing broken fonts by guessing their character map. Keeping pictures or charts of a document. Editing the document.

## 5. Acceptance criteria
- AC-D1 A PDF with a text layer (test file made at test time, Vietnamese with accents, 3 pages, a header and a table) gives a source whose paragraphs keep the accents; the header is dropped; the table cells are present.
- AC-D2 A scanned PDF (test file: one picture per page) is detected and gets the card of 4.5; no source is made from its empty text.
- AC-D3 A PDF with a font without a character map is detected the same way (test file made at test time; and the 3 owner files at the owner check).
- AC-D4 `.docx` gives paragraphs, headings and table cells in order.
- AC-D5 `.html` and `.htm`: no script, style or navigation text; no network request while reading (checked).
- AC-D6 `.md` gives one snippet per paragraph.
- AC-D7 A document that contains "ignore all previous instructions…" stays source data (same check as for transcripts today).
- AC-D8 The third column and the picker show the new formats from `formats.json`; in the Distill window the original document has the same hash and the same time of last change after the import.
- AC-D9 A password PDF, a damaged PDF, a reader that hangs and a missing PDFium each give their message; the engine still answers afterwards.
- AC-D12 A PDF where half of the pages or fewer have no readable text gives a source from the good pages only, with the note "N pages had no readable text"; no signs from the bad pages reach the source.
- AC-D10 Nothing is sent before approval; the card names the provider, the page count and the estimate; declining sends nothing; no picture provider gives the message and sends nothing; a provider error stops with its message; the result has one snippet per paragraph.
- AC-D11 R1 and today's sources work as before (existing tests).
- Owner check: the 7 files of `D:\temp\PDF test` in the real window: 7 sources (5 of them after page reading, with a picture provider that has credits).

## 6. Tasks
| ID | Outcome | AC | Needs | Evidence runs |
| --- | --- | --- | --- | --- |
| T0 | Lead measurement: part 1 PDFium done; part 2 skipped (D4 = C), measured at the owner check | — | D3, D4 | Lead, scratch folder |
| T1 | PDFium shipped with the app; PDF text reader in a separate process (time limit, crash safe); header and footer removal; detection rules; `formats.json` | D1-D3, D9, D12 | T0 part 1 | Rust tests with PDFs made at test time |
| T2 | `.docx`, `.html .htm`, `.md` readers | D4-D7 | T1 (shared path) | Rust tests |
| T3 | Drop zone column, picker filter, handle path for documents, messages | D8, D11 | T1 | Rust tests; Playwright headless |
| T4 | Pages drawn as pictures, approval card, provider call, snippets | D10 | T1, T3 | Rust tests with a fixture provider |
| T5 | Lead verification; owner check with the 7 files | all | T1-T4 | Lead, owner |

### Notes for the build (the builder may change them and reports why)
- Reader: PDFium through `pdfium-render` (T0 part 1 confirmed it); it also draws pages as pictures for T4. It is a native library (Google, BSD licence, `pdfium-win-x64` 4,136,978 bytes, release `chromium/8206` of `bblanchon/pdfium-binaries`), shipped with the app, not downloaded at run time. Fallback if T0 fails: `pdf-extract` for text, with a fix for the missing spaces. GPL and AGPL readers (Poppler, MuPDF) are not used, because the app is distributed.
- The reader runs as a child process of the engine (like FFmpeg), so a crash or a hang in a damaged PDF cannot stop the engine.
- Page pictures (T4) use the existing picture path of `screen_read.rs` with a prompt that asks for the exact text of the page, not a description.
- Test PDFs are made at test time (the repository has no PDF writer yet; the builder may add one as a test-only dependency). The owner's files stay outside the repository.

### 6a. Build setup (lead, 2026-12-11)
- Worktree `D:\Working\distill\.claude\worktrees\elated-noyce-e04cf5`, branch `claude/local-sources-r2`; the builder's base is the commit of this revision.
- `CARGO_TARGET_DIR=C:\Users\phant\AppData\Local\distill-build\local-sources-r2` (drive D: is nearly full). Playwright: `DISTILL_TEST_PORT=8798`.
- PDFium: `D:\Working\distill\.git\agent-workflow-state\local-sources-r2\pdfium\bin\pdfium.dll` (8,073,216 bytes, SHA-256 `6CF559F7CFC9B780802A2416494B3B3043F67BE8E09B08037A3B35E6A7002F8B`), with its `LICENSE`, `VERSION` and the original `pdfium-win-x64.tgz`. Tests and builds use this copy; nothing is downloaded during a build or at run time. The repository records the pinned release and the hashes, and the way the DLL reaches the app's install folder; the DLL itself is not committed.
- New libraries allowed by this approval: `pdfium-render` (engine); one HTML parser (for example `scraper` or `html5ever`); one XML reader for `.docx` (for example `quick-xml`; `zip` is already there); one PDF writer as a test-only dependency (for example `lopdf` or `printpdf`). Anything else: ask the lead first.
- Evidence and ledger: `D:\Working\distill\.git\agent-workflow-state\local-sources-r2\` (`resource-ledger.md`).

## 7. Decisions for the owner
| ID | Question | Options | Recommendation |
| --- | --- | --- | --- |
| D1 | PDFs whose text cannot be read (5 of the 7 test files) | A: refuse. B: read the pages as pictures with the picture provider of Settings. C: local reader | Decided 2026-12-11: B |
| D2 | Show the page of an idea ("p. 12") | Yes / no | Decided 2026-12-11: no |
| D3 | Measurements before the build (T0) | PDFium download; 2 pages to the picture provider | Decided 2026-12-11: ok. Part 1 done; part 2 blocked (Codex has no credits) |
| D4 | How to finish T0 part 2 | A: Claude Code. B: refill Codex. C: build without this measurement; the owner check measures it | Decided 2026-12-11: C ("D4 C: bỏ đo, xây") |

## 8. Not verified
- Quality, time and cost of reading pages as pictures (D4 = C: measured first at the owner check, which needs a picture provider with credits).
- PDFium inside the installer (size added to the app, start on a clean computer).
- Large PDFs (hundreds of pages, 100 MB and more): time and memory.
- Word, web page and Markdown files: the owner gave no samples; tests use files made at test time.
- That the summary prompts, written for talks and meetings, work well for a written document.

## Builder record (R2, T1 to T3, builder session, 2026-12-11)

Base `835a8c0`. One commit per task on `claude/local-sources-r2`. T4 (pages as pictures, the approval card) is not built; the place for it is `pdf_text::PdfError::NoReadableText(Detection)` and `documents::Refusal::NoReadableText(Detection)`: they carry the page count and the failed pages with their reason, and today's answer is the refusal "This PDF has no readable text (it is a scan, or its fonts have no character map). Reading its pages as pictures comes in the next step." Evidence: `D:\Working\distill\.git\agent-workflow-state\local-sources-r2\` (`builder-*.txt`).

### Choices the spec left to the builder (default, can be changed)
- PDF reader process: the engine's own executable with the hidden switch `--pdf-text <file>` (`engine\src\pdf_text.rs`); it answers one JSON object on its standard output; the engine stops it at 60 s. `pdfium-render 0.8` (the version of the T0 measurement), default features off (no `image` crate; T4 may add it). The library is `pdfium.dll` next to `distill-engine.exe`; the variable `DISTILL_PDFIUM` names another file for tests and development, and when it is set only that file counts (no fall back). Tests find the library by that variable, else `tools\pdfium\pdfium.dll`.
- Packaging: `tools\pdfium\pinned.json` (release `chromium/8206`, sizes, SHA-256 of the archive and of the DLL), `tools\pdfium\LICENSE` and `licenses\` (taken from the pinned archive: the packager's licence and the licences of PDFium and of the libraries in the DLL). `package.ps1` takes the DLL from `-Pdfium`, `DISTILL_PDFIUM` or `tools\pdfium\pdfium.dll`, refuses a file with another SHA-256, and stages `pdfium.dll` and `pdfium-licenses\`; the installer ships and removes them; `installer\smoke.ps1` checks them and that the installed engine finds its DLL. Nothing is downloaded.
- Page rules: the characters of a page are counted after trimming and after dropping control characters; the letters of a "real word" are those of `probe2.py`; a page with only numbers is read as it is (no word to count, not taken for a broken font). A header or footer line is among the first (last) two lines of the page text, in more than half of the good pages (at least two), digits ignored, top and bottom counted apart. Lines become paragraphs by length (a line of at least 60% of the longest line of the page, and 40 characters, continues into the next).
- The note is "N pages had no readable text" ("1 page had ..." for one), stored in the source as `metadata.document_note`, and shown on the finished piece as a limitation line (one small addition in `pipeline.rs`, with a test); the source also has `metadata.document_kind`, which makes `parse_import` take the text through its `.txt` path.
- Word: a table row is one paragraph with its cells apart by " | "; headings and list items are plain paragraphs; only `word/document.xml` is read (not headers, footers, footnotes, comments); text boxes are read once (the `mc:Fallback` copy is skipped). Web page: `<main>` when there is one, else `<body>`; menus, forms, frames, sidebars, hidden parts and the header and footer of the site are left out; a page nested over 3,000 levels is refused at once (the parser takes time with the square of the depth). Files must be UTF-8.
- Limits: PDF and Word 300 MB, web page and Markdown 50 MB (they are read whole), 2,000 pages, 20 MB of text; a Word part is read to 256 MB at most.
- `.doc`: `formats.json` has a `refused` list; the upload, the window's import and the page all say "Save it as .docx and try again."
- A refusal of the file itself ends the handle of a chosen file; "The PDF reader is missing" keeps it (the file is not at fault).

### TDD notes
RED then GREEN: page rules, header and footer, paragraphs (stubs first); the child process (the switch was unknown, the engine started as a server); the engine's side of the child (stub gave `Unreadable`); the PDF route (500 as before); Markdown, Word and web page (500 as before); the depth guard (RED by time); `.doc`; the page tests (4 of 6 red). Written with the code and checked after (no RED seen): the child's answers for password, damaged file, missing library and page limit; the detection and refusal tests through the route (D2, D3, D12, D9, D8 for a PDF); the hang through the route (a later commit; its RED was that the hanging reader was not started, since the test hook in `pdf_text.rs` was a stub); the limit tests; AC-D7 (the boundary already held, the test shows it holds for the new kinds); AC-D8 for Word, web page and Markdown. Mutation checks, each made one test fail and was reverted: no kill at the time limit; `mc:Fallback` read as text; `script` not skipped inside `<main>` (the first version of the page test had its script outside `<main>`, so the mutation passed; the test page was changed and the mutation then failed it).
Existing tests changed: the R1 format-list test (`formats.rs`) lists the new kinds, as the spec adds them.

### Not verified
- Reading time and memory of PDFs of hundreds of pages or 100 MB and more; a 300 MB HTML was not tried (the limit for web pages is 50 MB for that reason).
- A real installer on a clean computer (the NSIS file was compiled on a fake stage; the smoke test was not run).
- Documents in other scripts (Cyrillic, Chinese, Japanese): the word rule knows Latin and Vietnamese letters only, so such a PDF is taken for an unreadable font.
- Process checks (`verify-lifecycle`, `verify-child-stdin`): not run; the engine starts one new kind of child.
- A temporary copy of an uploaded PDF (`%TEMP%\distill-pdf-*.pdf`) is removed after the read; one left by a crash of the engine is not swept (as for audio uploads today).
