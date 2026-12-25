# Change: paper-profile, phase 1 (spec, revision 3)

Status: SPEC APPROVED by the owner, 2026-12-24 ("Duyệt cả ba": D1 = A, D2 = A, D3 = A). The build of M1 started on 2026-12-24.
Revision 3, 2026-12-24: the owner approved V1 to V6 with V5b ("Duyệt"). They are now part of sections 4 to 6.
Outside use so far: the baseline run of D3 (section 2b) and its second run after M1, R5 (section 2e). Both sent the text of the public sample paper only.
Request: owner, 2026-12-24. First: quick scanning that catches the right idea ("have to be right no making up shit"), then diving "to the smallest idea". Then: "more approachable for reader, dễ tiêu hoá hơn, đúng với tinh thần distill" and a tool to "move across section of the document". Then, on the lead's advice: "Viết spec".
Lane: LARGE initiative (`paper-profile`), delivered in milestones. This spec is the contract of phase 1, milestones M1 to M3. Each milestone is useful alone and gets its own review, owner check and PR.
Risk: MEDIUM. M1 changes how every PDF is read. D1 may keep a copy of a private file. M3 adds text that a reader will trust.
Workspace: worktree `D:\Working\distill\.claude\worktrees\reverent-kirch-4c9886`, branch `claude/reverent-kirch-4c9886`, base `ad7dec7`. `origin/master` is one merge ahead (`c5992d5`, PR 37, `ui/app.js` and tests): take it in before M1.
Evidence: `D:\Working\distill\.git\agent-workflow-state\paper-profile\` (`measure\results.txt` holds the raw output behind section 2).

## 1. Goal

A person drops a paper or a thesis into Distill and gets a page that answers first and explains after. In ten seconds the person knows what the document says. In a few minutes the person knows each part. From every statement the person can reach its place in the original. The page follows the document's own sections, and the person can always see where they are and move.

The rule behind it is the owner's rule of 2026-12-09 (`docs\changes\video-analysis.md`): a reader can notice a spelling error, not a content error. So the app carries the guarantee, by code where code can do it.

## 2. What was measured (2026-12-24)

Sample: `applsci-11-06324.pdf` (Brzezińska et al., Applied Sciences 2021, CC BY, 12 pages, SHA-256 `41DEC97F53AE97EA16848163C5D7CDD7A7E1B31A425E27651BC4FF8DD188346B`). **One paper only.** "Today" is the app's own PDF reader plus a script copy of the page rules of `pdf_text.rs`. "Prototype" is a throwaway script that uses the place and the size of each letter, which PDFium gives and the app does not use today.

| Fact | Today | Prototype |
| --- | --- | --- |
| Passages | 336 | 179 |
| Prose passages of the body that end in the middle of a sentence | 167 | 0 |
| Section headings found, each as a passage of its own | not known as headings; 4 are glued to other text | 17 of 17 |
| Running header lines left in the text | on every page from 2 | 1 (a line of the proof copy on page 9) |
| Second copy of the text on pages 5, 6 and 9 (a leftover layer of the proof) | stays | removed (2,615 characters) |
| Powers of ten | flattened: `5.63·1010` | kept: `5.63·10¹⁰` (6 of 6) |
| Text that the AI must read | 48,389 characters | 27,157 characters (abstract to conclusions) |
| Text lost by the cleaning | not measured | the letters and digits of the header lines, nothing else |

Outline of the file, read with the library the app already has (`pdfium-render` 0.8.37): 17 entries with level, page and height on the page, in 8 ms. **One of the 17 points to the wrong place** ("References" points to "Conclusions"), so an outline entry is checked against the text before it is used.

Not good yet in the prototype: rows of a table run together in one passage; formulas break into pieces; accents of some author names stand apart from their letter.

## 2b. Baseline: the sample through today's app (T0, 2026-12-24)

One run, as D3 allows: engine built from `ad7dec7`, a temporary library, Claude Code with the default model (`sonnet`), output a page in Vietnamese. Evidence: `baseline\` in the evidence folder (page, records, pictures, answer key, scripts). The lead wrote the answer key from the paper before reading the page, and corrected two points of it after (both are noted in the key).

| What was checked | Result |
| --- | --- |
| Numbers | 231 in the ideas and the headline. **None is invented:** each one stands in the text of the paper. 9 stand there but not in the passages that the idea cites. The check gave 16 more alarms that are false (the 2 of O2 and N2, "4 stages" for "four stages") |
| Main points of the key (14) | 12 right. The powers of ten are not shown at all. The method for the fatty acids (GC-FID) is missing from the methods |
| Claims of other studies | Named as such for the Indonesian coffees and the omega ratio in diets. One wrong owner: a statement of this paper is given to Rivera et al. |
| **"Not in the source", although the paper says it** | **6 facts.** On the page at once: the test conditions 120 °C and 1400 kPa, the heating rates, the method for the activation energy. After a click: the midpoint of the glass transition, the ratio 27:1, the shares of linoleic and palmitic acid |
| Contradiction | Chapter 4 gives 27:1 for the coffee fat. The idea "Chất béo..." of the same page says that 27:1 is not in the source and that the ratio is not a measurement of the sample. The app's own review found this error; the page shows the wrong text and the note about it |
| Notes for the reader | "Source scope and limitations" has 98 lines (about 17,000 characters), most of them notes of the AI to itself. Some notes on the page have broken words ("needs_visual", "(-124)", "được trích từ là hợp lệ") because a passage of a document has no time mark to put in place of its id |
| Form | The title is the file name. "Bản chép lời", "đoạn trò chuyện". No chart. The same idea often stands twice, one under the other |
| Cost | 13 min 20 s, 46 calls (30 of them reviews), 772,757 tokens in and 120,923 out. One extraction call read only the reference list |

**What this changes.** The danger in today's page is not an invented number. It is a false "the paper does not say this". Later steps do not see the paper. They see the passages that an idea cites and a fixed number of neighbours on each side: 2 when ideas are joined, 6 when they are reviewed (`engine\src\pipeline.rs:962`, `:369`, `:373`). Today a passage is often half a sentence (in the three ideas that were counted, 27 of 33 cited passages end in the middle of one), so two neighbours are about one more sentence. With whole paragraphs (M1) the same two neighbours are two paragraphs. This should make the false statements rarer; that is a hypothesis. They cannot rule it out, because a later step still does not see the whole paper. The paper card of M3 has the same weak point: "Not stated in the document" is a claim about the whole document.

**Additions that follow from it (APPROVED by the owner, 2026-12-24, "Bắt đầu M1"):**
- R1 (M3, rule of trust) **"Not stated" is checked against the whole document.** The step that fills the card reads every section. A text that says that something is missing is refused by code when the number or the term it names stands in the read text. No text for the reader speaks of "the passages provided". Criterion AC-P21: the six facts above are the test cases, and none of them is denied.
- R2 (M1, T3) **Notes of the review name a place**, "section 3.4, page 8", where a video has a time mark. Criterion AC-P22: no note on the page of a document has a gap where an id was, and none has a code word such as `needs_visual`.
- R3 (M1, T3) **The title is the title of the paper**, from the file or from the largest text of page 1; the file name only when neither is found. A title typed by the person wins. Criterion AC-P23.
- R4 (M3) **The list of limits is short for a document:** at most 8 lines for the reader; the rest stays in the records. Criterion AC-P24.
- R5 (end of M1) **The same run once more** with the clean reading, compared with this table. It uses the allowance again (about as much as this run), so it needs the owner's yes.

## 2c. Preview of the page, for the owner to judge (2026-12-24)
The owner asked for an HTML preview before the build. It was `docs/changes/paper-profile-preview.html` (preview 1, now replaced, see 2d): one file, no network, made by hand from the sample paper. The app did not make it and no AI provider was called. It shows the clean reading, the route, the digest and R1 to R4. Code checked it before it was sent: every quote was found in the text of the PDF, and every number of a claim stands in its quote with the same sign and power of ten.

Two points differ from section 4 and wait for the owner's word:
- **Short Vietnamese names on the route strip** ("3.1 Chuyển thủy tinh"). Section 4b point 3 translates only common headings, so a strip in English would be cut in the middle. The line under the strip keeps the heading of the paper. In the build this name comes from the digest step of M3; before M3 the strip shows the heading of the paper.
- **The mark for this study reads "Của bài này"**, not "measured in this study", because methods carry it too.

Not in the preview: the existing views (concept map, comparison and the others), the editor, print and export.

## 2d. Four papers, a vertical route, and slides (2026-12-24)

After preview 1 the owner asked three things: does every paper fit the same route, can a vertical timeline be the navigator (the next and previous buttons look redundant), and should slides differ from the page. Preview 1 is replaced by preview 2 in the same file, `paper-profile-preview.html`. A sample deck is in `paper-profile-slides-preview.html`. Both are made by hand. **No AI provider was called for the three new papers.**

**Measured: headings and stops on four open papers.** Code only, with the rules V3 to V5 below.

| Paper | PDF outline | Headings found | Stops | What is special |
|---|---|---|---|---|
| Applied Sciences 2021, food, 12 pages | yes | 17 of 17 | 8 | Section 3 holds more than half of the text |
| PLOS Medicine 2021, medicine, 22 pages, doi 10.1371/journal.pmed.1003830 | **none** | 23, by type style | 11 | Abstract and author summary have their own sub-headings; Results has 5 sub-sections and its own text |
| Nature Communications 2026, science, 10 pages, doi 10.1038/s41467-026-71526-5 | yes | 17 of 18 (the missing one is the title) | 7 | Results stands before Methods; no heading for the opening; Results holds more than half of the text and has **no sub-section** |
| Int. J. Concrete Struct. Mater. 2025, materials, 15 pages, doi 10.1186/s40069-025-00802-3 | yes, 3 levels | 16 of 16 | 7 | Sub-sections of sub-sections (3.2.1, 3.2.2) |

So the component is one, and the number, order and names of the stops come from each paper. Rule 4b.1 as written failed on the Nature Communications paper: it gave one stop with more than half of the text. The first reader prototype, tuned to the sample paper, also failed on the new papers (3 of 16 headings on the materials paper), so its fixed sizes must not go into M1.

**Changes to section 4 that follow (APPROVED by the owner, 2026-12-24, "Duyệt"; sections 4 to 6 now hold them, and win where the wording differs):**
- **V1. The route is one vertical line** at the left of the text. It is the only navigator. It replaces the strip (4b.2), the outline panel (4b.4) and the previous and next buttons (4b.5). The line fills while the person reads. The stop in view opens its sub-sections. The depth switch stands above it. Up and down arrow keys move one stop. Below 1100 pixels it becomes one thin bar with the name of the stop and its number (4/8); a tap opens the same line.
- **V2. The words of the paper stand inside their stop** ("Đọc nguyên văn mục 3.1"), not in a separate full text at the end. Author statements and references stay apart at the end.
- **V3. Everything before the introduction is the Overview.** An opening without a heading gets its own stop, and the page says that the paper does not name it. The own text of a split section is a stop when it holds more than 4% of the text.
- **V4. A section with more than a third of the text and no sub-section is split where each figure is first mentioned** (2 to 8 figures). The route says "Distill tự chia theo hình". No heading is invented. A methods section is not split.
- **V5. A PDF without an outline:** headings are found by their type style, compared with the body style of that same document.
- **V5b. No outline, and the type style does not tell headings apart** (owner's question, 2026-12-24). The code goes down these steps and stops at the first that works:
  1. **Words and numbers.** A line that stands alone and is a common heading (Introduction, Methods, "Mở đầu", "Kết luận", "Chương 1"), or a numbered title in an unbroken order (1, 1.1, 1.2, 2). Numbers inside the reference list do not count, and a chain of numbers counts only when one of its entries is a common heading. Measured on the four papers with outline and style switched off: every main section was found (4 of 4, 9 of 9, 2 of 2, 3 of 3). Sub-headings without a number are lost (10 in the medical paper, 8 in the science paper).
  2. **A printed table of contents,** usual in a thesis: its lines and page numbers are matched with the text. Not measured.
  3. **First mention of each figure,** as in V4.
  4. **Even parts,** cut only between paragraphs, about 7,500 characters each and at most 12, close to what the app does today. The stop is called "Phần 1, trang 1–3". From M3 the digest step may give it a short name from its content.
  
  From step 3 on the route says "Bài không có mục rõ ràng, Distill tự chia". A name that Distill gives is never shown as a heading of the paper. Quotes, page numbers and "open the original" work the same in every step, because they do not depend on headings. A person who sees a wrong split cannot correct it in phase 1.
- **V6. Slides are a different form of the same checked content.** The page follows the sections of the paper, for one person who reads. The deck follows the story, for a speaker with a group: question, short answer, method, one finding per slide with its evidence, what the paper does not answer, what to remember. Details and sources go to the notes. The depth switch becomes the length of the deck (5 or 8 slides in the sample). The route lies flat, because slides move sideways. Recommended: **a change of its own after M3**, because it needs the digest. Phase 1 keeps the non-goal "no new slide layouts"; the sample uses only layouts that exist.

**Checked on preview 2.** Quotes and numbers: 223 quotes found in the four PDFs and 214 numbers matched with their quotes by the builder; with the deck 270 and 223. Page: 136 checks at 1600, 1280, 900 and 375 pixels, light and dark, 0 failed. Deck: 22 checks, 0 failed, with one printed page per slide. The checks found two faults that the build must avoid: a short last stop was never marked, because the page had no room left to scroll; and a stop chosen near the end lost its mark at once.

**Not checked:** the meaning of the Vietnamese sentences by a second reader; printing of the page; the three new papers through a real AI step; a Word file; a thesis. The deck was not made by the app.

## 2e. The same paper after T1 to T3 (R5, 2026-12-24)

One run, same paper, provider, model (`sonnet`) and settings as 2b. Engine built from `fed081c`, a new temporary library. Evidence: `r5\` in the evidence folder. The lead read the ideas against the same answer key.

| What was checked | Before (2b) | After T1 to T3 |
| --- | --- | --- |
| Invented numbers | 0 of 231 | **0 of 550.** 8 alarms: 6 are the table values -19.81 and -19.99 rounded to one decimal place, 2 stand in the paper but not in the cited passage |
| Main points of the key (14) | 12 | **13.** GC-FID is there now. The powers of ten are right in the cited quotes, but no text of the page shows them |
| The 6 facts that were called "not in the source" | 6 denied | **0 denied**; all six are given with their values |
| Other false "not in the source" statements | not counted | **Still there.** One note in chapter 1 speaks of missing Tmax values. Some ideas that join chapters say that the kinetics or the fatty acids are "not in the passages provided". The app's own review corrects part of them beside the text. R1 (M3) is the repair |
| Wrong owner of a claim | 1 (Rivera et al.) | none found; the Indonesian coffees are named as the work of Perdana et al. |
| Contradictions inside the paper | not shown | four are pointed out, and the lead checked them in the paper: the sentence on Tg and water activity against Table 1; palmitic acid in the text against the table; "did not change" against the results; light roasted at 12.5 °C/min |
| Chapters | by length | the 8 stops of the paper, by its own headings |
| Charts | none | two (water activity; endpoint of Tg), values equal to Table 1 |
| Codes, ids or gaps on the page | yes | none |
| Lines in "Source scope and limitations" | 98 (16,879 characters) | 83 (13,163 characters): **still far too long**, R4 (M3) |
| Cost | 797 s, 46 calls, 772,757 tokens in, 120,923 out | **1,163 s, 53 calls**, 765,555 in, **199,981 out**. One extraction call instead of 3; 58 ideas instead of 35, so more reviews |

**What this says.** Clean reading did what the hypothesis said for the six known facts, and it gave more detail. It did not remove the cause: a later step still sees only some passages and says "not provided". The price is about 6 minutes more for this paper. One run each: part of the difference can be chance.

## 3. What runs today (sources)

| Fact | Source |
| --- | --- |
| A document goes through the path of a `.txt` file: one passage per paragraph, no time, no page | `engine\src\main.rs:3182` (`parse_import`), `main.rs:3461` (`document_job`) |
| A line shorter than 60% of the longest line of the page ends its paragraph | `engine\src\pdf_text.rs:136` (`paragraphs`) |
| A passage has a closed list of fields; the source has an open `metadata` | `engine\src\models.rs:185`, `:240` |
| Chapters come from length (7,500 characters each, at most 12). A YouTube video with author chapters uses those instead | `engine\src\chapters.rs:9-11`, `:145`, `:208` |
| Every passage given to the AI must belong to a section, and the piece must cover all passages | `engine\src\pipeline.rs:2460`, `engine\src\models.rs:3795` |
| A quote must stand word for word in its passage | `engine\src\models.rs:3694` (`validate_grounding`) |
| Numbers in the text of an idea are not compared with its quotes by code; only charts and number slides are | `engine\src\models.rs:1899`, `:1944` |
| The page speaks of a talk also for a document ("Original transcript", "speaker claims", "no verified timestamp") | `engine\src\renderer.rs:392`, `engine\src\pipeline.rs:2013`, `:2019` |
| The app knows the reading place while a page is open (to come back after editing). Opening the page again starts at the top | `engine\assets\reader\reader-place.js`, `ui\page-edit.js:9`, `:54` |
| The reader frame may show no outside picture and may load nothing; it can send messages to the app | `engine\src\main.rs:5427` (`READER_POLICY`) |
| A PDF that reads well is not kept, and its location is not recorded. A piece's folder is removed with the piece | `engine\src\main.rs:3461-3504`, `:1224` |
| The app can draw a PDF page as a picture in a separate process | `engine\src\pdf_text.rs:365` (`pictures_of`) |

## 4. Behaviour

### 4a. M1: clean reading, with a place for every passage (no AI)
1. **Lines and paragraphs by geometry.** A line continues into the next when it reaches the right edge of its column, the next line is not indented, and the size and the distance fit. A word cut by a hyphen at the end of a line is joined. A paragraph may go on over a page break.
2. **Header and footer** are found by their height on the page and their words; every run of digits counts as one sign, so "2 of 12" and "10 of 12" are the same line.
3. **A second text layer** is removed when its words already stand in the main layer of that page or of the page beside it.
4. **Signs.** Raised digits and signs become raised characters (`10¹⁰`, `min⁻¹`, a raised citation mark). The degree sign is one character. Letters are never changed.
5. **A table row stays one line**, with its cells apart by " | ", as for Word today. Reading a table as data is phase 2.
6. **Sections.** The app takes the first of these that works; the AI never names or moves a section of the document.
   1. The outline of the file. Each entry must meet its words in the text, else the text decides the place. Word, web page and Markdown: their heading styles.
   2. The type style of the headings, compared with the body style of that same document. No fixed size or font.
   3. Words and numbers: a line that stands alone and is a common heading in English or Vietnamese, or a numbered title in an unbroken order. Numbers in the reference list do not count. A chain of numbers counts only when one of its entries is a common heading.
   4. A printed table of contents, its lines and page numbers matched with the text.
   5. No heading at all: the first mention of each figure, when there are 2 to 8 figures.
   6. Else even parts, cut only between paragraphs, about 7,500 characters each, at most 12, named "Phần 1, trang 1–3".

   With 5 or 6 the page says "Bài không có mục rõ ràng, Distill tự chia".
7. **Place.** Every passage knows its section and its page. Word, web page and Markdown have a section and no page.
8. **Set aside, not thrown away.** Title page details, author statements and the reference list do not go to the AI. They stay readable and searchable in the full text, in their own group.
9. **Nothing lost, checked by code.** Every letter and digit of a page is in a passage, in the set-aside part, or in the list of removed lines. A page that fails this check is read with today's rule.
10. **Words for a document.** Document, passage, authors. No "transcript", "speaker" or "timestamp" on the page of a document.
11. The full text on the page is grouped by section, with the page number. From M2 the words of a section stand inside their stop ("Đọc nguyên văn mục 3.1"); only the set-aside parts stay at the end.

### 4b. M2: the route (moving across the sections)

The reasons and the measurement are in section 2d. The look and the behaviour are in `paper-profile-preview.html`.

1. **Stops.** One stop for each top section of the document, with these rules:
   - Everything before the first body section (abstract, its sub-headings, author summary) is the first stop, "Overview" / "Tổng quan". An opening without a heading is a stop of its own, and the page says that the paper does not name it.
   - A section with more than a third of the text and 2 to 6 sub-sections gives one stop for each of them. Its own text is a stop too when it holds more than 4% of the text.
   - A section with more than a third of the text and no sub-section is split at the first mention of each figure (2 to 8 figures; supplementary figures do not count). The route says "Distill tự chia theo hình".
   - A methods section is not split. Third-level sections stay inside their stop.
   - A stop is a chapter of the piece, so at most 12. Above that, neighbours join under one stop, and the stop lists all its sections.

   The four papers give 8, 11, 7 and 7 stops.
2. **The route is one vertical line** at the left of the text and stays in view. It is the only navigator: no strip, no outline panel, no previous and next buttons. It shows each stop with its page. The line fills while the person reads, and the stop in view is marked. A click goes there. A short last stop must be marked too, and a chosen stop keeps its mark until the person scrolls.
3. **Labels.** The section number and heading of the document. Common headings (Introduction, Methods, Results, Discussion, Conclusions, References) are translated by a fixed table in the code. A long heading takes two lines on the route. A name that Distill gives (a figure, a part) is never shown as a heading of the document.
4. **Sub-sections.** The stop in view opens its sub-sections with their pages; a click goes to their text. The up and down arrow keys move one stop while the route has the focus.
5. **Narrow window** (1100 pixels or less). The route becomes one thin bar at the top: the name of the stop, its number (4/8) and the progress. A tap opens the same route; Escape or a tap outside closes it.
6. **One scrolling page.** All stops are on one page, so Ctrl+F, printing and saving work. (The mockup showed one stop at a time; this differs on purpose.)
7. **Coming back.** Opening the page again offers "Continue at <stop>". It does not jump by itself.
8. **Open the original (app only, needs D1).** From a quote or a place, a panel beside the page shows the original page as a picture with the passage marked. On a narrow window it takes the full width and has a back button. A saved, exported or shared page shows the section and page as text and has no such button.
9. Every document with sections gets the route, not only a paper. YouTube, recordings and transcripts keep today's page.

### 4c. M3: the digest (answer first, then detail)
1. **Each stop is a question with an answer.** A plain question, an answer of one or two sentences, and for a yes-or-no question a short result from a closed list (Yes, No, Very little, Partly, Not stated).
2. **One switch for the whole page**, "Skim or read closely?" / "Bạn muốn đọc lướt hay đọc kỹ?":

   | Level | A stop shows |
   | --- | --- |
   | Essence / Cốt lõi | the question, the result, the answer |
   | Main points / Ý chính (opens first) | also up to three main ideas with their place, and the chart of the stop if there is one |
   | Detail / Chi tiết | every idea of the section, its conditions, what other studies said, what the document does not state |

   The time beside a level is counted from its words, not promised. The switch stands above the route, and in the opened bar on a narrow window. It replaces the one of the chapter notes on this page.
3. **Paper card** on the Overview stop, with fixed fields: what kind of study, what was asked, what was studied, how, what was found, what the authors conclude, limits. A field the document does not cover says "Not stated in the document". It is never filled from general knowledge.
4. **Whose claim.** Every idea is marked: measured or shown in this study; from another study (with its citation mark); the authors' reading of it; added by Distill. The mark is a word with an icon, not a colour alone.
5. **Plain words first, the term stays.** The first use of a technical term opens a one-line meaning. A meaning the document gives cites its place; any other says "Added by Distill, not in the document".
6. **Pictures.** The charts the app makes today (`data-charts`) stand at the stop their ideas belong to. No new chart form in phase 1.
7. The existing views (concept map, comparison, process and the others) and the idea panel stay below the stops.
8. **In the editor** the question, the answer, the card lines and the meanings can be changed, hidden and given to Ask AI, like other texts of a page. A release copy drops the notes that ask for a check, as today.

### 4d. Rules of trust (M3)
| Rule | Who checks |
| --- | --- |
| Every answer, card line and idea cites a passage, with its words | code (as today) |
| Every number in a question, answer, card line, meaning or idea stands in the cited passage with the same sign, unit and power of ten. A decimal comma equals a decimal point | code (new) |
| No calculated or rounded number in the text. "About 30" is refused when the passage says 28.9 | code (the same check) |
| A text that fails is sent back once. If it fails again it is left out, and the stop shows its checked ideas instead | code |
| A claim marked "this study" whose quote carries only a citation mark is looked at again; if it stays unclear, the page says "Not clear whose claim" | code finds it, the AI review decides |
| The words mean what the passage says | the AI review of today, extended to the new texts. **Code cannot prove this**; it is the remaining risk, and the reason why the original is one click away |

### 4e. Which document gets what (the selection map, one file in the engine)
| Document | Signals | M1 reading | Route | Paper card and claim marks |
| --- | --- | --- | --- | --- |
| Research article | at least 3 of: abstract, introduction, methods, results or discussion, reference list, DOI | yes | yes | yes |
| Review article | an abstract and a reference list, no methods or results | yes | yes | card without "how"; most claims are "another study" |
| Thesis | a reference list, and an outline of 3 levels or more or over 60 pages | yes | yes; sections above 12 stops join (4b.1) | one card for the whole; a card per chapter is phase 3 |
| Other document with headings | none of the above | yes | yes | no; stops with question and answer only |
| Document with no headings | steps 1 to 4 of 4a.6 find nothing | yes | by figures, else even parts; says so | no |

The numbers in this map are a first proposal, not a measurement. They are set again from the sample set in M1 (default, can be changed). The AI fills a fixed form from a short skill (`skills\paper-digest\`); it does not choose the layout.

### Non-goals of phase 1
Reading tables and figures as evidence, and the checks that need them, such as "the abstract says no change, Table 5 shows two small changes" (phase 2; the mockup showed two such notes). A strip of page pictures. A card per chapter of a thesis, several papers side by side (phase 3). Slides from the digest: a change of its own after M3 (V6 in 2d; sample in `paper-profile-slides-preview.html`). Correcting a split by hand. Until then a deck made from a document gets the clean text and the document's chapters only. Judging the quality of a study. Fetching a paper by link or DOI. Changing pieces that exist.

## 5. Acceptance criteria

**M1**
- AC-P1 The sample gives 17 of 17 headings, each alone, in order, with level and page; "References" has its true place. No prose passage of the body ends in the middle of a sentence.
- AC-P2 A test PDF for each defect: a header with 1 and 2 digit pages, one very long line, a second text layer, raised powers and raised citation marks, a wrong outline entry, no outline, two columns, a paragraph over a page break. Each comes out as 4a says.
- AC-P3 The loss check of 4a.9 holds on the sample and on every test PDF. With one passage taken out on purpose it fails, and the page falls back to today's rule.
- AC-P4 Table rows of the sample's five tables stay one row per line.
- AC-P5 The reference list and the author statements are in the full text and in no request to the AI.
- AC-P6 The chapters follow the sections (4b.1). A test document for each step of 4a.6: outline off, type style off, printed contents only, figures only, nothing. Each gives the split of its step, and steps 5 and 6 say so. No reference entry becomes a heading.
- AC-P7 The page of a document holds none of the words "transcript", "speaker", "timestamp" or their Vietnamese forms in the app's own text.
- AC-P8 The requests and the pages of a YouTube, recording and transcript source are byte for byte as before. The tests of `local-sources-r2` pass; a test that must change because a reading rule changed is listed with the reason. The owner's 7 PDFs give the same answer as before (a source or the picture card).

**M2**
- AC-P9 The four papers of 2d give 8, 11, 7 and 7 stops. A click and the arrow keys reach the right stop; the mark follows the scroll, also for a short last stop; the thin bar opens and closes. Checked at 1600, 1280, 900 and 375 pixels, light and dark, with no sideways overflow of the page.
- AC-P10 The route reaches every section, with its page, also above 12 stops (test document with 40 sections in 3 levels).
- AC-P11 "Open the original" shows the right page with the right passage marked, for a passage in the middle of a page, over a page break and in two columns. The original file is only read.
- AC-P12 With the original gone, the panel says so and shows the saved passage. An exported, shared or printed page has the places as text and no dead button.
- AC-P13 Opening a page again offers the last stop and does not jump.

**M3**
- AC-P14 A wrong number, a lost minus sign, another unit, a flattened power and a rounded number are each refused (one test each); a decimal comma passes.
- AC-P15 A card field with no support says "Not stated in the document". On the sample: roasting temperature and limits of the study are not filled.
- AC-P16 On the sample, the statement about Indonesian coffee is marked as another study [24], and no text gives it as a result of this study.
- AC-P17 The three levels show what 4c.2 says; nothing at a higher level is missing at a deeper one.
- AC-P18 When the digest step fails or is refused, the person gets the M2 page and one line that says why.
- AC-P19 The new texts can be edited, hidden, undone and asked about in the editor.
- AC-P20 Answer key: before the build of M3 the lead writes the true answers for the sample set (questions, main numbers, whose claim). Result per paper: every number right, no claim of another study given as this study's. **One wrong number stops the release of M3.**

Owner check for each milestone: the sample paper and two documents of the owner, in the real window.

## 6. Milestones and tasks

| ID | Outcome | AC | Needs | Evidence runs on | Risk |
| --- | --- | --- | --- | --- | --- |
| T0 | Baseline: the sample through today's app, once, page saved for comparison (DONE, section 2b). Sample set collected (open: files of the owner) | — | D3; files of the owner | Lead, temporary library | low |
| T1 | PDF reading by geometry, header, second layer, signs, loss check | P1-P4, P8 | T0 set | Rust tests with PDFs made at test time; the sample | medium |
| T2 | Sections and places for PDF, Word, web page, Markdown; set-aside parts; chapters from sections | P1, P5, P6 | T1 | Rust tests | medium |
| T3 | Page of a document: words, full text by section | P7, P8 | T2 | Rust tests, Playwright headless | low |
| M1 | Lead review, owner check, own PR | P1-P8 | T1-T3 | Lead, owner | |
| T4 | Vertical route, thin bar, original text inside its stop, coming back | P9, P10, P13 | M1 | Playwright headless | medium |
| T5 | Original kept as D1 says; panel with the marked passage; exports | P11, P12 | T4, D1 | Rust tests, Playwright headless | medium (private file) |
| M2 | Lead review, owner check, own PR | P9-P13 | T4, T5 | Lead, owner | |
| T6 | Answer key for the sample set | P20 | T0 set | Lead | low |
| T7 | Number and claim checks, digest form and skill, with a fixture provider | P14-P16, P18 | M1, T6 | Rust tests | high (trust) |
| T8 | Stops with question and answer, depth switch, card, meanings; editor and release copy | P17, P19 | T7, M2 | Playwright headless | medium |
| M3 | Live run on the sample set, compared with the answer key; owner check, own PR | P14-P20 | T8, D3 | Lead, owner | |

### Notes for the build (the builder may change them and reports why)
- Sections, pages, page rectangles and the set-aside parts belong beside the passages (the source's `metadata`, or a file of its own in the piece's folder), not in the passage record: its fields are a closed list and its hash must not move.
- The digest is one optional field of the knowledge record, as the screen additions are (`screen_additions::ADDITIONS_FIELD`): a piece without it keeps its bytes. The page editor names texts by a path (`page_edits.rs`, `slot`), which can take the new ones.
- The section list goes into the fingerprint of the analysis when it is part of a request.
- The number check must read a formula (O₂, N₂) as a word, and "four" / "bốn" as 4. Without this, 16 of the 25 alarms of the baseline were false.
- Build cache of this change: `C:\cargo-target\distill-paper-profile` (made on 2026-12-24; remove it at the end of the change).
- No new library is needed for M1: the outline and the letter geometry are in `pdfium-render`. Anything new: ask the lead first.
- `claude/summary-video-*` also changes `engine\src\main.rs`, `ui\app.js` and `ui\page-edit.js`. Whoever merges second takes the other's work in.

### Record of M1 (2026-12-24)

State: **built and reviewed by the lead; waits for the owner check.** Candidate `15799c5`, local commits only, base `4c896ff` (master `5d4e530`).

| Check | Result |
| --- | --- |
| Rust tests | 1183 unit tests passed, 0 failed, 53 ignored; all integration files passed |
| Browser tests, full suite, in three parts | 582 passed, 1 skipped, 0 failed |
| Requests and pages of the other sources against the base (AC-P8) | 153 files, all identical |
| Four papers | 8, 11, 7 and 7 stops; 28% to 33% of the text set aside |
| Real run with the AI | section 2e (engine `fed081c`, before the last two small repairs) |
| Test copy for the owner | `owner-check-15799c5\` in the evidence folder, with its own library and settings; its start, library and Create page were walked without a window |

Evidence: `m1\` and `r5\` in the evidence folder.

Known and left: a document over 20 MB that is uploaded in an ordinary browser is refused with "This transcript is too large"; a stopped job of a document still offers "Delete temporary audio".
After the record: `origin/master` `e40015f` (PR 39 to 41) was merged into the branch; one conflict in `worker.rs`, both changes kept. Rust tests on the merged state: 1201 unit tests passed, 0 failed, 52 ignored; all integration files passed. The browser suite runs again on the last candidate.

### How M2 and M3 are built side by side

| Track | Tasks | Branch and worktree | Why it can run beside the others |
| --- | --- | --- | --- |
| A | T4 route | `claude/reverent-kirch-4c9886` (this worktree) | the page of a document |
| B | T5 original and panel | `claude/paper-profile-original`, `D:\Working\distill-worktrees\paper-profile-original` | new files, the routes of the engine and the app window; meets A only in the attribute `data-place-ids` |
| C | T7 digest and checks | `claude/paper-profile-digest`, `D:\Working\distill-worktrees\paper-profile-digest` | the pipeline and new files; meets the page only in the record `document_digest` |
| D | T6 answer keys of three papers | none (evidence folder only) | reads the papers only |

Each track has its own build folder and port. The lead merges B and C into this branch after their review. T8 starts on the merged state. The gates run on the merged state, not on a track.

### Record of M2 and M3 (2026-12-25)

What was built, by track. All builders and the reviewer are Claude agents and the lead; local commits only.

| Task | What it gives | Where |
| --- | --- | --- |
| T4 | the vertical route, the thin bar, the words of a section inside its stop, "Continue at <stop>" | `engine/assets/reader/reader-route.*`, `engine/src/sections/route.rs`, `engine/src/last_stop.rs` |
| T5 | a copy of the PDF beside the piece, "Open the original" with the passage marked | `engine/src/originals*`, `ui/original.js`, `engine/assets/reader/reader-original.*` |
| T7 | the digest in two AI steps, and the checks by code: numbers, "not in the document", whose claim, limits, language, terms | `engine/src/document_digest/`, `engine/src/pipeline/digest_pass.rs`, `skills/paper-digest/SKILL.md` |
| T8 | question, result and answer at each stop, the three levels, the card, claim marks, terms, editing, "Document type" on the Create page | `engine/src/digest_page.rs`, `engine/assets/reader/reader-digest*` |

Findings of the lead's reviews and of the first live runs, all repaired and rechecked:

| Finding | What was wrong | Repair |
| --- | --- | --- |
| F6 | a sign without a name in the PDF was lost ("≥", "≤") | kept in its place, named when its shape leaves no doubt |
| F7, F8 | a paragraph joined over a column that does not fit; letters of a cut or turned page lost | stricter join; every letter that is seen is kept |
| F9 to F11 | the last stop was lost at a restart; long names cut; many quotes of one place | kept by the library; whole name in view; quotes of one place together |
| F12, F13 | a card line rested on a part of a long paper; "uncertain" without a reason | the card reads all parts; a reason is needed |
| F14, F23 | old tests of the original page; the place in a row of the full text | tests on the route; the place itself is the button |
| **F15** | true results that find nothing ("no association with haemorrhagic stroke") were removed as if they said that the paper lacks something: 63 of 120 removed sentences were true | the subject of the sentence decides. The saved ideas of the four papers read again: no true sentence removed, 4 debatable |
| **F16** | a note said that a number is not in the document, and it was: 8 false notes | the number is looked for in the whole document first: 0 false notes |
| F17 | one limit stood in two or three lines | one line for one limit |
| F18 | a sum or a direction that no passage gives | goes back to the AI once; recorded |
| F19 | numbers with another decimal sign than the document | the digest writes them as the document prints them |
| F20 to F22 | English words in a Vietnamese page; raised citation marks read as numbers | one language; marks are shown as `[46]` |
| F24, F26 | up to seven closed boxes at one stop; terms took much room | one closed box, "Đọc nguyên văn (7 phần)"; one small line |
| F25 | 15 terms had a meaning that no reader could open | a term must stand in a text that the page shows |

**Defaults set during M2 and M3, can be changed:** a place in the full text is itself the button of the original; "Document type" goes back to Automatic for each new file; the numbers of a digest have the decimal and thousands signs of the document; an unclear sum or direction is sent back once and never deleted for that reason alone; a contradiction inside the paper always keeps a line of its own.

Later findings, from the live runs and the owner's trial, all repaired and rechecked:

| Finding | What was wrong | Repair |
| --- | --- | --- |
| F27 to F39 | notes in words for a writer, a note turned round, one limit in two lines, numbers without the words of the output language | notes say the fact; the review reads notes, limits and summaries; a note or a limit can only be left out by it |
| F40, F45, F46, F42 | false notes of the number check: "15 lần lượt", "5/10/15%", "reference 62–65", a date printed in English | each form is read as it is meant; each value is still checked alone |
| F41 | a wrong title of an idea was never reviewed | the review reads the title with its summary, and the repair writes it again |
| F43, F44 (owner) | the line under a text broke in two; the page number, the section name and "Xem trang gốc" stood three times in one section | one line, "trang 14–15 · 3 trích dẫn"; the place is the button; the one box of a stop says "Đọc đoạn gốc" |
| owner | "Đọc nguyên văn", "toàn văn" were not clear | "Đọc đoạn gốc", "Xem trong tài liệu gốc", "Tìm trong tài liệu gốc" |

**Live runs and independent reading.** Four public papers (coffee kinetics, medical cohort, electrochemistry, cement) ran on the owner's Claude Code subscription, three times after M2/M3 were built. Each page was read against its paper by checkers who had not built it. In the last runs no number, unit or direction of a result was invented. After those runs the owner asked for an Opus check of the long explanations (2026-12-25): coffee, science and materials had no wrong statement; the medical page had one ("xuất huyết nội sọ" where the paper says intracerebral).

**Owner check and release (2026-12-25).** The owner used the trial copy, asked for the repairs F43, F44 and the words, and then said "làm xong release luôn". The lead takes this as the OK for this candidate, with the known limits below.

**Checks on the release candidate `a58f424` (number 0.3.0), 2026-12-25.** `cargo test` in `engine/`: 1329 passed, 59 ignored; with `test-fixtures` 10 suites, 1425 passed, 67 ignored; `cargo test` in `src-tauri/`: 10 passed; no failure. Browser suite in six parts: 647 passed, 1 skipped. Installer built and installed, run and removed by `installer\smoke.ps1`: 46 passed, 0 failed. `verify-lifecycle --mode all` and `verify-child-stdin`: passed. The first packaging run failed because the release script pointed `-Transcribe` at a folder without `transcribe-version.txt`; the default folder was right.

**Next task, named by the owner:** `docs/changes/back-and-forth-reading.md`.

**Known limits at release, for the next change:**
- The long explanations of ideas and of connections are not read by the review step. This is where the one wrong statement stood. Proposed and not decided: let the review read them too (review requests about 35 to 53% longer).
- About 3 to 8 statements per long paper can give a false idea: a comparison group left out ("thấp hơn khoảng 30%"), a lost "may", a section whose ideas are about another group than its title.
- An error of the paper itself is copied, often without a note (a percentage of the wrong total, a caffeine amount ten times too high, an element ranked against its own table).
- Number formats are mixed within one page ("HR 0.68" and "0,68") where the summaries of ideas were written before the digest.
- Some notes say only that a check had a remark. A chart can be left out when its unit stands only in the head of a table.
- The statements of the authors (competing interests, funding) are set aside and not shown.
- A month and a year without a day, and a reference mark in round brackets, can still get a false note.
- Not tried: a Vietnamese thesis, a Word file, the print of a page on paper.
- Not built: slides made from the digest (a later change).

**To continue this work** (for example in a Claude Project): this file is the record. The digest is in `engine/src/document_digest/` and `engine/src/pipeline/digest_pass.rs`, its instructions to the model in `skills/paper-digest/SKILL.md` (change `REVISION` in `digest_pass.rs` when a request changes), the page in `engine/assets/reader/reader-digest*`, `reader-document.js` and `reader-original.*`. Browser tests of documents: `tests_app/browser/document-*.spec.js` and `original-page.spec.js`. The texts of the sample papers are not in the repository.

**Known and left:** the result word ("Không.", "Một phần.") cannot be edited alone; a card line that says "not stated" can be hidden but not filled; about one second of the reading place can be lost when the window closes suddenly; a page with sideways text is split into more passages; pieces made before this change keep their page; ideas of the joining steps that no chapter leads to are shown only in the other views, not at a stop.

## 7. Decisions of the owner

**Decided 2026-12-24, all three as recommended ("Duyệt cả ba"): D1 = A, D2 = A, D3 = A.** The options are kept below for the record.

**Decided 2026-12-24 ("Chốt"): the wording of the reading switch.** Label: "Bạn muốn đọc lướt hay đọc kỹ?". Levels: Cốt lõi, Ý chính, Chi tiết. 

**Decided 2026-12-24 ("Duyệt"): V1 to V6 with V5b** (section 2d): the vertical route, the original text inside its stop, the rules for stops, the steps for a document without clear headings, and slides as a change of its own after M3.

**Decided 2026-12-24 ("Bắt đầu M1"): the build of M1 starts, and R1 to R5 are approved** (R5 = one more AI run of the sample at the end of M1).

**Asked 2026-12-24 (`/dev`: "dùng workflow run end to end", several agents side by side, Claude agents only).** The lead reads it as: build M2 and M3 now, without a stop between the milestones. It is not an owner OK of M1, and it gives no push, PR, merge or release. The owner check then covers M1 to M3 on one candidate; the test copy of M1 stays ready.

**Running on the default, can be changed** (the two points of 2c): common headings are shown in Vietnamese by the table of 4b.3; an idea of the paper itself carries the mark "Của bài này".

**Defaults set by the lead during M1, can be changed:** a start of the paper without a heading is called "Opening" / "Phần mở đầu"; stops that are joined carry "first – last" as their name; a list of abbreviations stays with the AI; when more than half of a document would be set aside, nothing is.

**Still open:** the two points of 2c (needed for M3).

| ID | Question | Options | Recommendation, now the decision |
| --- | --- | --- | --- |
| D1 | What the app keeps so that it can open the original page | **A: a copy of the PDF in the library**, removed with the piece; over 50 MB only its location. **B: only the location**; nothing is copied, but a moved or changed file cannot be opened, and a file that came through an ordinary browser never can. **C: nothing**; section and page as text only | **A.** Checking the source is the heart of trust, and it must still work next year. Cost: disk space (the sample is 1.8 MB) and a second copy of a private file inside your library. Choose B if your documents must not be copied |
| D2 | Which documents get the paper card and the claim marks | **A: automatic by the map in 4e**, with a row "Document type" on the Create page to correct it. **B: always ask.** **C: every document** | **A.** Nothing to do in the usual case. A wrong guess costs one new run |
| D3 | Use of the AI allowance | **A: allow** (1) one baseline run of the sample now, which sends the text of this public paper to the provider you name (recommended: your Claude Code subscription); (2) in M3, two more AI steps for each document with sections (write the digest, review it). **B: no baseline**, only (2). **C: no digest step**; stop after M2 | **A.** The baseline is the only way to see what really gets better. The clean reading gives the AI about 44% less text on the sample, which should pay for part of the two steps (not measured) |

Part of the approval, because the design cannot work without it: section and page numbers are shown for documents. This replaces your decision D2 = no of 2026-12-11 in `local-sources-r2`.

**What an approval covers.** The scope of phase 1, D1 to D3, and the baseline run if D3 = A. The build starts only when the owner says so, and then with M1 only: local commits on this branch, no push, PR, merge or release. M2 and M3 each wait for the owner's word after the milestone before.

Needed from the owner before T1 ends (not a decision): 5 to 10 papers and 2 theses you know well. If possible include one with two columns, one Vietnamese thesis, one PDF without an outline and one Word file.

## 8. Not verified
- Sections 2 and 2b come from one paper. Headings and stops were measured on four papers in English (2d). Vietnamese papers, old PDFs, theses and Word files were not measured, nor were steps 4 to 6 of 4a.6 for a document without headings.
- The prototype is a script with fixed values for this paper. It shows that the approach works; it is not code to copy.
- The baseline is one run of one paper with one model. Another run gives other words and perhaps other errors.
- That clean passages lower the number of false "not in the source" statements: seen in one run of one paper (2e), not proven for others.
- Very long files: in a test with 2,000 pages (debug build) 678 pages passed the time limit and were read with the old rule.
- Known limits of the reading: formulas arrive in pieces; some accents stand apart from their letter in PDFs that draw them so ("Brzezi ´nska").
- How well the AI writes the questions and answers, and how often the number check refuses a good text: known only in M3.
- Whether the backup of the library takes the kept PDF along, and how the phone copy of a deck treats places: checked in T5.
- No reader other than the lead has tried the mockup.
