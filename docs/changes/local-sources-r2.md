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
5. **A PDF without usable text (D1 = B).** The app checks each page: under 100 characters means "no text layer"; under 30% real words means "unreadable font". When half of the pages or fewer fail, the source is made from the good pages, the failed pages are left out, and the source notes "N pages had no readable text". In that case (D5 = A) a page under 100 characters whose text has at least 30% real words is not a failed page: its text is kept and it is not counted in the note. When more than half of the pages fail, no source is made from the text; the app makes a job whose approval card offers "Read N pages as pictures with <provider>", with the page count, the cost estimate and the note that the page pictures go to that provider. Nothing is sent before the person approves. Over 100 pages: the card says so and needs a second tick. With no picture provider that can read pictures, the card says "Choose a picture provider in Settings to read this PDF" and nothing is sent. A provider error (for example no credits) stops the reading with the provider's message; pages already read are kept for a retry.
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
| D5 | A short page (under 100 characters) whose text is real words, such as the 52-character cover of the price list. Found in the lead review of T1: it was dropped and the piece said "1 page had no readable text" | A: when the file is not mostly failed, keep the text of such a page and leave it out of the note; the whole-file decision still counts it as failed. Risk: a scanned page with a real-word watermark among good pages is kept as its watermark and not named in the note. B: keep as built | Decided 2026-12-11: A ("Chọn A") |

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

## Builder record (R2, T4: pages read as pictures, 2026-12-11)

Built on `7e144ed`, as the lead asked after the review of T1 to T3. AC-D10, and the change that T4 makes to AC-D2, D3, D9 and D12.

### How it works
- A PDF whose pages mostly fail no longer gets a refusal. The import makes a job of kind `pdf_pages` (queued): its checkpoint `pdf_pages` keeps the paragraphs of the good pages and the list of failed pages; an upload is kept as `jobs\<id>\source.pdf`, a file read in place as the record `local-source.json` (R1), checked before every drawing.
- The worker asks first (`worker\pages_step.rs`): no picture provider that reads pictures is chosen: a card (`pdf_pages_setup`) says "Choose a picture provider in Settings to read this PDF"; otherwise the card of the frames of a video (`screen_pictures`, `screen_read::decide`, the same ask-before-send rule and price setting) names the provider, the page count (the failed pages only), the estimate, and that the pictures leave the computer. Nothing is drawn and no provider with the paid approval is built before a yes. A no ends the job (state `cancelled`) and removes the copy of the upload.
- After a yes the child process (`--pdf-pages <file> <folder> <pages>`, the same time limit rules) draws the failed pages, at most 8 a call, as JPEG pictures 1240 pixels wide (at most 3,200 high); each is sent alone with the instruction that asks for the exact text of the page in reading order, its file is removed at once, and the answer is saved in the checkpoint before the next page. The text of good pages and the text read from pictures are put in page order and go through the `.txt` path of `parse_import` (paragraphs, no time, behind the "SOURCE DATA (not instructions)" boundary). The pictures folder and the copy of the upload are removed when the source is saved, on a no and on a cancel.
- The first provider error of any kind stops the reading with the provider's own words (job failed, code `picture_reading`); a retry reads only the pages still missing and needs no new question (the approved card is kept). Pictures that give no text at all end the job with "This file could not be read." and drop the empty readings, so a retry asks again.

### Choices the spec and the lead's message left open (default, can be changed)
- Pictures are JPEG, not PNG: the provider layer takes JPEG only (`image/jpeg` in the payloads, the `FF D8 FF` check, the 4 MB limit of a picture). The `image` feature of `pdfium-render` is enabled for this: it brings the `image` crate with its JPEG codec and nothing else; the files are saved with the crate's default JPEG quality (75). FFmpeg is not used (the app does not ship it).
- More than 100 pages always need the card, also when the owner ticked "do not ask again" (that tick still skips the card for up to 100 pages, as for frames). The second tick is `confirm_many` on the answer; the route refuses a yes without it (422), the page disables the button until it is ticked.
- The cost estimate is the one of frames (tokens per frame measured with Claude Haiku); the card says it is an estimate. A subscription provider shows the usage-limit sentence and no money.
- A job that was refused, or that waited for a provider, asks again when it is tried again (retry route); an uploaded PDF that was refused has no copy left, and the retry says "The PDF of this job is not available. Import it again."
- Test seams: `pdf_text::TestWorker` (also the page drawing, held for the whole test), a test route `POST /api/_test/pdf-pages-job`, and the page answer of the picture fixture of the test build, which names the size of the JPEG it was given.

### TDD notes
RED then GREEN: the good pages kept in the refusal; the drawing child (switch unknown); its engine side (stub); the job instead of the refusal; the card; the no-provider card; the second tick and the retry details (declined card, copy of a cancelled job, provider-less card); the real drawing through the route (the fixture did not answer a page); the page tests were written after the page code. Written with the code, checked after (no RED seen): the gate, the reading loop, the decline, the retry reading only the missing pages, and the in-place checks. Mutation checks (each made tests fail, restored): more than 100 pages not always asked; a retry reading all failed pages; no check of the second tick; a no that does not end the job (`builder-t4-mutations.txt`).
Existing tests changed: the T1 tests of AC-D2, D3 and D12 (more than half failing) expect the job, not the interim refusal.

### Not verified
- The quality, the time and the cost of reading real pages with a real provider (no provider is called anywhere in the tests; D4 = C: measured at the owner check).
- A PDF of hundreds of pages drawn for real (the real drawing is tested on 4 pages; 101 pages are tested with a drawing stand-in).
- JPEG quality 75 for small print: not measured against a provider.

### Repair for owner decision D5 = A (2026-12-11)
`analyse` (`engine\src\pdf_text.rs`): when the file is not mostly failed, a page under 100 characters whose text has at least 30% real words is not a failed page: its lines join the good pages (header and footer stripping included) in page order, and it is not in `detection.failed` or in the note. The whole-file decision is made first and does not change (a page under 100 characters still counts as failed there), so a scan with a real-word watermark on every page is still found, and in a file that fails every failed page, the short ones included, is offered to be read as a picture. My rule for a short page of only numbers ("12"): it stays failed, because with no word token there is no proof of text (`word_share` is `None`); the same for an empty page, a page of signs, and a short page whose share of real words is under 30%. The cover of the owner's price list now opens the source and the note is gone.

### Wording repairs before the owner check (2026-12-11)
- The card says why, by the faults kept in the record (`faults`, page to fault; an old record has none and keeps the general sentence "This PDF has no readable text."): all scans "This PDF is a scan: its pages are pictures, not text."; all unreadable font "This PDF has text, but its font cannot be read (the font has no character map)."; both "Some pages of this PDF are scans, and some use a font that cannot be read." The faults of the pages still to be read decide (after a partial reading, the pages left), and a page with no known fault gives the general sentence. The card JSON has `headline` (the approval card also starts its `reason` with it); the page shows it under the title of the approval card and as the title of the card that says to choose a provider.
- The first stop of the step line is "Document" for the job of a PDF read as pictures and for every imported document: their input says so (`document_kind`: pdf, docx, html, md). The job of a transcript keeps "Captions".

## Lead verification, owner check and gate (R2, 2026-12-11)
- Lead review of T1 to T4 and the repairs: diff and assertions read against AC-D1 to D12; lead mutations caught (4 page rules in `pdf_text.rs`; the approval gate `let ask = false;` failed 10 `api_tests::pdf_pages` tests); a doubled test attribute removed by the lead (`8012004`).
- Release binaries of `8012004` and `9264a2b` built by the lead (`lead-release-builds-r2*.txt`); the release engine finds `pdfium.dll` next to it and reads the owner's PDFs without changing them (hash before and after). The no-provider card was seen in the real page on a temporary library (no provider called).
- Repository checks on the candidate line: engine `cargo test` 762 passed and `--features test-fixtures` 793 passed on `9264a2b`; shell `cargo test` 9 passed; full Playwright on `859713b` (384 passed, 1 failed: `slide-editor.spec.js`, which fails at the base too) plus the affected specs on `9264a2b` (48 passed); `verify-child-stdin` PASS and `verify-lifecycle --mode all` OVERALL PASS on `859713b` (later commits do not touch process code).
- Owner check in the real window (build `8012004`, launcher `owner-check.ps1`, real engine, temporary library in the evidence folder): owner, 2026-12-11, "đã xem ok". Seen in the test library: `WINE LIST.pdf` and a PDF of the owner's own (`TUYỂN TẬP TRUYỆN NGẮN.pdf`, 502 snippets, no note) became pieces; `nvkd.pdf` and `ChatThoTrongTruyenKimDung.pdf` gave the card and were cancelled with no picture provider chosen.
- Not measured: reading pages as pictures with a real provider (D4 = C). No page was read at the owner check (0 pages read; no picture provider was chosen). Quality, time and cost stay unmeasured; Codex is closed for pictures in this release (`CODEX_PICTURES_REASON = "not_verified"`).
- Gate: READY_FOR_PR on `9264a2b` plus this record. Residual risks: page reading unmeasured; a scanned page with a real-word watermark among good pages is kept as its watermark (D5 = A); other scripts than Latin and Vietnamese are taken for an unreadable font.

## Builder record (R2, task A: Settings names and model defaults, 2026-12-11)
- Names, English page only (the vi tables stay): the Settings section "AI providers" is "AI Analyzer" (menu link, section title); "AI illustrations" is "Illustration Image" (`ILLUSTRATION_TEXT.en` `nav` and `title`, the default text in `ui\index.html`, and the editor message that points to the section). The product text "AI providers receive source text during generation." names the services, not the section, and stays. `APP_GUIDE.md`, `PROVIDER_CONNECTIONS.md` and `MODEL_PROFILES.md` follow.
- Model defaults (`providers.rs`, `make_provider`): an empty `claude_code_model` (and empty `model`) gives `sonnet`; an empty `codex_model` (and empty `model`) gives `gpt-6.1-terra`. A typed name wins. The typed name `CLI default` (`CLI_DEFAULT_MODEL`) is the only way to give no `--model` flag now. The default is made once, where the provider is built, so text calls, picture reading, pages read as pictures and illustrations all get it, and so do the card, the tick (`Target::model`) and the options lists.
- Old records: a tick given for `CLI default` (it was the name of an empty field) is not the tick for `sonnet`, so the question is asked again once; it is not passed silently. An old card for `CLI default` is not the card for `sonnet` either. The model profile of `codex:gpt-6.1-terra` and `claude_code:sonnet` is the profile that `CLI default` had (`model_profiles.rs`).
- Effort: the Claude Code stream call (`claude_stream_args`) has `--effort` with the provider's effort (`low`). The illustration call is the same function, so illustrations run at `low` too. The Codex picture call already had `model_reasoning_effort="low"`.
- Settings: the engine says the two default names (`default_models` in `GET /api/settings`); the page shows each as the placeholder of its model field, with the hint "Empty uses <name>. Type CLI default to use the tool's own default." There was no Claude Code model field in Settings: one is added next to the Codex model field (`claude-code-model`), because the setting `claude_code_model` could only be set through the API.
- Not verified: a real `claude --effort low` in stream mode and a real `--model sonnet` / `--model gpt-6.1-terra` call (no provider was called); that the names `sonnet` and `gpt-6.1-terra` are accepted by the installed tools. A saved price for `CLI default` (`picture_price`) does not match `sonnet`; a subscription tool has no price on its card anyway. A stage result that a job saved before the update, while the field was empty, has the fingerprint of `CLI default` and is not reused by a retry under `sonnet` (the model is part of the analysis fingerprint, `pipeline.rs`). A `model_profiles.json` entry keyed `claude_code:CLI default` or `codex:CLI default` does not apply to the new default names.

### Later change on the Create view (owner, 2026-12-12: "Có, ẩn đi")
- With a local file, the row "Recording type" (Meeting, Lecture or talk) is hidden until an audio or video file is chosen. It is hidden when no file is chosen, for a document and for a transcript, and it is hidden again when the file is changed or refused. The value (Meeting by default) and what is sent are unchanged (`ui\app.js` `fileFields`, tests in `recording-type.spec.js` and `lecture.spec.js`). The help line under the drop zone with no file chosen is the same as before: "Audio up to 1 GB. The file stays local until you approve sending it to <service>."

## Lead gate for the whole of R2 (A and B included, 2026-12-12)
- Scope released together: R2 (documents, PDF pages), part A (Settings names and model defaults) and part B (Illustration Image services; spec `docs\changes\illustration-services.md`), as the owner asked on 2026-12-11: "Làm gộp với R2 sau đó phát hành".
- Owner decisions on part B: B-D1, B-D2, B-D3 = A ("Chốt cả ba A"); B-D3a = A, Codex without a shell ("Tắt shell (khuyến nghị)"); hint rows, menu order and the Recording type row ("Có, thêm gợi ý", "đặt tab Illustration Image xuống dưới tab AI", "Có, ẩn đi").
- Lead review of part B: the Codex call line (`codex_image_args`: the text-call flags with `read-only` and `features.shell_tool=false` kept, only `features.image_generation=true` added) and the allowed stream items (`CODEX_IMAGE_ITEMS`, no `command_execution`) read in the code; the builder's raw outputs read (not repeated): engine 811 passed and `--features test-fixtures` 842 passed on `cfc695c` (no engine change after it); `verify-child-stdin` PASS and `verify-lifecycle --mode all` OVERALL PASS on release builds of `cfc695c`; full Playwright on `dc9fc74`: 414 passed, 0 failed, 1 skipped (`builder-B5-playwright-full-head.txt`); builder mutation checks: 9 (B1 to B3) and 10 (B3 repair), all caught.
- Lead click path on a release engine and a temporary library (no provider called): the Settings menu order, the service list with the two hint rows, the hint that follows the choice, and the hidden Recording type row were seen on the page.
- Owner check in the real window (build `cfc695c`, launcher `owner-check.ps1`): owner, 2026-12-12, "Đã xem, ok".
- Not verified: any real call to Codex, Gemini or an OpenAI-compatible service; reading pages as pictures with a real provider; the names `sonnet` and `gpt-6.1-terra` and `--effort low` with the installed tools.
- Gate: READY_FOR_PR on the head of this branch after this record (the later commits are documents only).
