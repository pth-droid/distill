# Change: data charts in pages and slides (data-charts)

- Opened: 2026-12-09 from the owner's request "Viết đặc tả" for the chart module, after the owner pointed to the month-end report skill in LH-ERP (`bao-cao-thang`) as the model to follow.
- State: **APPROVED (scope and decisions), 2026-12-09.** The owner answered "Duyệt tất cả" to the question "Bạn có duyệt đặc tả với các khuyến nghị D1, D2, D3 và D8 không". No code written. Build start is not yet authorized: the approval covers the spec, not the start of work.
- Build authorized 2026-12-09: owner `/dev` request "bắt đầu chia việc trên làm. work autonomously". Local commits on this branch only; no push, PR, merge or release.
- Lane: STANDARD, uncertainty bounded (C0 measures). One writer in the worktree at a time; tasks run in order.
- Builders: named per task in the task table. Owner instruction 2026-12-09: "nếu codex hết credit giữa chừng thì giao claude agent làm tiếp" (approved fallback from a Codex builder to a Claude agent).
- Resource ledger: `D:\Working\distill\.git\agent-workflow-state\data-charts\resource-ledger.md`. Cargo build folder: `C:\Users\phant\AppData\Local\distill-build\data-charts` (`CARGO_TARGET_DIR`). Playwright port: `DISTILL_TEST_PORT=8771`.
- Risk: MEDIUM. A new third-party library goes into every page that has a chart; one pipeline stage runs for more sources (cost).
- Worktree: `D:\Working\distill\.claude\worktrees\compassionate-swirles-c57f0c`, branch `claude/compassionate-swirles-c57f0c`, base `147f29f` (master, PR #14). Working tree clean before this file.
- Evidence root (proposed, same convention as earlier changes): `D:\Working\distill\.git\agent-workflow-state\data-charts\`.

## Goal
When a source states numbers that compare, rank or change, the learning page and the lecture slides show them as a chart. The chart is drawn from a checked description, never from free model output. One description gives two results: a live chart on the page (hover or tap shows the value) and a still chart on the 1280x720 slide.

The module is a service for later callers. The video-analysis module (a later change) will send it the same description when it finds a useful chart on screen.

## What exists today (read from the code at 147f29f)
- A figure stage already exists. The model fills fixed forms and the app draws them. Forms: `process`, `apparatus`, `region_map`, `what_if`, `scale_ladder` (`engine/src/models.rs:1729`). Guidance: `skills/process-figures/SKILL.md`, at most four figures.
- The stage runs only when the knowledge model has two or more `mechanism` or `step` ideas (`engine/src/pipeline.rs:1178-1190`). Other sources get no figure.
- Every figure number has an origin: `source`, `background` or `illustrative` (`skills/process-figures/SKILL.md:24-30`).
- A page is one self-contained HTML file. CSS and scripts are put inside it (`engine/src/renderer.rs:16-30`, `:118-146`). The reader policy allows inline script only and no outside address (`engine/src/main.rs:4424`).
- Drawing code is the app's own SVG code (`engine/assets/reader/figures.js`, 37 006 bytes). Colours are theme tokens `--fig-1` to `--fig-5`, already checked for colour-vision separation on light and dark (`engine/assets/reader/figures.css:1-11`).
- Lecture slides already have `table` and `stats` layouts for stated figures (`skills/lecture-slides/SKILL.md:21-24`). The copied slide library holds CSS for `chart-bar`, `chart-column`, `chart-line`, `chart-donut`, `chart-pie` (`engine/assets/reader/slide-data.css`), but its chart script is not in the app and no code uses those layouts.
- Slide export prints with headless Edge or Chrome: one launch for the PDF, one per PNG (`engine/src/slide_export.rs:5-6`, `:170-216`).
- Not checked: how the phone-share route serves a page; whether the slide editor can edit a figure slide; what happens to an old piece when the figure revision changes.

## What is taken from LH-ERP `bao-cao-thang`
Read at `D:\Working\LH-ERP-wt\spec-bao-cao-theo-gio` (`.claude/skills/bao-cao-thang`, `scripts/bao-cao-thang/chart-defs.mjs`, `charts.mjs`). The pattern is reused; the code is not copied, because it is tied to Lighthouse accounting data.
1. One definition per chart, a function of (colours, width). Two outputs: live and still.
2. The still or plain form is always there first. Script only improves it.
3. Each chart has one finding sentence with its number, and a "show the numbers" table.
4. A narrow chart is a different layout (short labels, fewer labels), not a smaller copy.
5. Colour belongs to the thing shown, not to its rank. Dark has its own colour steps.
6. Code computes, rules select, the model only writes words and fills a checked form.
7. A page check runs each size and theme and looks for overflow; a person then looks at the screenshots.

## Non-goals
- Video or image analysis. Later change; it will call this module.
- AI image generation (raster pictures).
- Chart forms outside the list in AC-C2. Second group, for a later change: sankey, heat table and calendar, radar, treemap, gauge. Not planned: map, 3D. (Funnel and pyramid already exist as slide layouts.)
- A screen where the person picks or changes a chart form or sees the recommendation. This change stores the map and the reason for each choice; showing them is a later change (D8).
- Changing the five existing figure forms or their drawing code.
- Editing a chart's numbers in the slide editor.

## Decisions
| ID | Decision | Status |
| --- | --- | --- |
| D1 | How charts are drawn. A: ECharts (Apache-2.0, version 6.1.0 on npm), a reduced build with only the needed forms, put inside a page only when the page has a chart. B: extend the app's own SVG code. C: full ECharts. | **A approved 2026-12-09.** Task C0 measures first; if the measured size is a problem, return to the owner with the number before C1. |
| D2 | When the figure stage runs. A: also when three or more ideas hold numbers (in addition to today's rule). B: for every source. C: no change. | **A approved 2026-12-09.** Effect: one more model call for those sources. |
| D3 | Which numbers a chart may show. A: only numbers the source states (`source`); a shape-only line stays allowed with its numbers hidden (`illustrative`); reference values (`background`) are not allowed in charts. B: allow all three as in process figures. | **A approved 2026-12-09.** |
| D4 | The chart is a new figure form `chart` inside the existing figure stage. It uses the existing origin labels, idea citations, theme tokens and the limit of four figures per piece. | Default, can be changed. |
| D5 | The model never writes library options. It fills a closed description; the app maps it to drawing options. | Default, can be changed. |
| D7 | Owner request 2026-12-09: a feature with many forms and looks ships with a selection map: for each form, the signals that say when it fits, when to avoid it and what to use instead; for each look, a chart style and its preferences. One file is the single source for the model, the validator, the app's default choice and future agents. | Approved in principle by the owner's request; the content of the map is "default, can be changed" and is shown at the owner check. |
| D8 | Showing the recommendation to the person (for example a "recommended" mark in a picker). A: later change; now only store the map and the reason. B: in this change. | **A approved 2026-12-09.** |
| D6 | Without script the page shows the numbers table and the finding sentence. A still SVG copy without script is not made (it would need Node or a browser run at build time). | Default, can be changed. Depends on D1 = A. |

### D2 traced one layer downstream
More sources reach the figure stage. The stage output goes to: validation (`models::validate_figures`), the page (`figures::figure_sections`), the deck (`figures::figure_slides`, `renderer.rs:1062-1124`), slide export, and phone share. Validation, page and deck must accept the new form (tasks C1, C2). Export must wait for the chart to finish drawing (C2). Phone share and the stage cache for old pieces are **not checked** and are checked in C1 and C4 before the gate is loosened.

## Chart description (the contract for all callers)
`type`, `finding` (one sentence, the number in it), `reader_question`, `caption`, `unit`, `categories` (3 to 12), `series` (1 to 4; each value has `value`, optional `text` as the source wrote it, `origin`, and the idea IDs that state it), optional `highlight` (one category or series), `note`. All values of one chart have one unit.

## Selection map (D7)
One catalogue file in the engine. It has two parts.

**Part 1: data to form.** The form follows the data, not the look. Each form has: the question it answers, its signals, its limits, when to avoid it, and the form to use instead.

| Form | Answers | Signals | Avoid when | Use instead |
| --- | --- | --- | --- | --- |
| Ranked bar | Which is biggest? | 3 to 12 named things, one measure | values are over time | line or column |
| Grouped column | How do a few groups compare across periods or categories? | 2 to 4 series, 3 to 8 categories | more than 4 series | line |
| Stacked column | How does a total and its parts change? | parts add to a meaningful total, 2 to 5 parts | parts do not add up | grouped column |
| Line | How does it change over time? | ordered time axis, 4 or more points | fewer than 4 points; unordered categories | column or bar |
| Area | How does one amount (or a running total) grow over time? | one series, time axis, the amount itself matters | 2 or more crossing series | line |
| Before and after | What changed between two moments? | 2 moments, 3 to 10 things | more than 2 moments | line |
| Waterfall | How do we get from a start to a result? | a start, signed steps, a result that the steps explain | steps do not add to the result | ranked bar |
| Pie | What share does each part have? | 2 to 5 parts of one stated whole, one part clearly larger | more than 5 parts; parts within a few points of each other; negative values | ranked bar |
| Donut | Same as pie, with one headline number in the centre | as pie, and one number is the message | as pie | share bar |
| Share bar | What share does each part have (compact, or several wholes side by side)? | 2 to 6 parts; 1 to 4 wholes to compare | more than 6 parts | ranked bar |
| Scatter (bubble) | Do two measures move together? Where does each thing sit? | 2 measures per thing (optional third as size), 6 or more things | fewer than 6 things | grouped column |

Rules that apply to every form: five data colours per look (`data-1` to `data-5`), so a sixth part becomes "Other" in the muted colour; one unit per axis; the highlighted item uses the look's accent.

**Part 2: look to chart style.** Each of the seven looks (`engine/src/look_details.json`; each already has a `hint` and five data colours for light and dark) gets a chart style and a preference used only to break a tie between forms that fit the data equally. Proposed content, to be confirmed at the owner check:

| Look (its hint) | Chart style | Tie-break preference |
| --- | --- | --- |
| Forest (teaching and explainers) | soft grid, rounded marks, direct labels | line, before and after |
| Maroon (Lighthouse brand, hospitality) | warm, few marks, accent on one item, no grid | ranked bar, donut |
| Navy (business reviews and pitches) | clean axis, square marks, percent labels | waterfall, grouped column |
| High contrast (bright rooms, weak projectors) | thick lines, large labels, solid fills, patterns on series, no pale tints | ranked bar, column; avoid area and thin donut rings |
| Editorial (essays, books, culture) | no legend, labels on the marks, thin lines, much white space | line, share bar |
| Slate (engineering, data, code) | full grid, small marks, axis titles, dense data allowed | scatter, line |
| Workshop (workshops and trainings) | big simple shapes, few categories, bold number | pie, donut, ranked bar |

**How the map is used.**
1. The model receives part 1 with the figure request, as it receives the apparatus catalogue today (`engine/src/pipeline.rs:1338`).
2. The validator checks the limits. When a description breaks a form's signals (for example a pie with nine parts) the app does not drop the chart: it switches to the "use instead" form and records why.
3. The renderer applies the look's chart style.
4. Each chart in the stored figure plan carries a short reason ("ranked bar: 7 named things, one measure"). A later screen can show it to the person; a later agent reads the same file.

## Acceptance criteria
- AC-C1 A source whose ideas state three or more comparable numbers with one unit gives a piece with at least one chart on the learning page and on the lecture slides. A source with no such numbers gives none, and the piece is otherwise unchanged.
- AC-C2 Eleven forms draw correctly from the description: ranked bar, grouped column, stacked column, line, area, before and after (dumbbell), waterfall, pie, donut, share bar, scatter (bubble).
- AC-C3 Every plotted number is stated by an idea the chart cites. A description with a number that no cited idea states, with mixed units, with fewer than three values (two for before-and-after), or with an unknown form is rejected; the piece is still made without that chart.
- AC-C4 Page: hover (mouse) or tap (touch) shows the exact value and its label. The chart redraws to the column width. Below 500 px it uses the narrow layout. Nothing overflows sideways from 320 px to 1280 px.
- AC-C5 Each chart has a finding sentence above it and a "show the numbers" table with every value. With script blocked, the sentence and the table are still shown.
- AC-C6 Colours come from the piece's theme tokens. Light, dark and every look give readable charts; switching the theme redraws the chart. Series differ by label or pattern, not by colour alone.
- AC-C7 Slide: the chart fits the 1280x720 canvas with values written on the marks, no need for hover, text at least 18 px on the canvas. The finding is the slide title; the table is in the speaker notes.
- AC-C8 Export: the PDF and the PNG files contain the finished chart (not an empty box, not a half-drawn frame).
- AC-C9 A number with origin `illustrative` is drawn without its value. Under D3 = A a `background` number in a chart is rejected.
- AC-C10 A page with no chart is byte-for-byte free of the chart library. The size added to a page with a chart is recorded.
- AC-C12 The selection map is one file. Every chart form and every look has an entry; a form or look without an entry fails a test. The text the model receives and the limits the validator uses are both made from this file.
- AC-C13 A description that breaks its form's signals is redrawn in the "use instead" form, and the stored plan records the first form, the final form and the reason. A description that fits no form is rejected as in AC-C3.
- AC-C14 Each look draws charts in its own chart style; the same description under two looks differs in style but not in numbers, order or form (except a recorded tie-break).
- AC-C15 Every chart in the stored figure plan has a one-line reason for its form.
- AC-C11 Existing figure forms and existing pieces render as before (the current figure, layout and reader tests stay green).

## Test coverage proposal
- Engine unit tests: normalisation and validation of the description (AC-C3, C9), the stage gate (AC-C1), server HTML with table and finding (AC-C5), library left out when no chart (AC-C10).
- Engine unit tests for the map: every form and look has an entry (AC-C12); each "avoid when" case switches form and records the reason (AC-C13, C15).
- Browser tests (Playwright, headless): eleven forms x {1280 px, 375 px} x {light, dark} draw with the token colours and no overflow (AC-C2, C4, C6); tooltip value; script blocked (AC-C5); slide canvas (AC-C7).
- Export test: one deck with a chart to PDF and PNG; the image is not blank in the chart area (AC-C8).
- One live run on a real source with the owner's provider, after approval of the cost (AC-C1). Limits: the choice of form by the model is judged by a person, not by a test; real phones and Safari are not covered.

## Tasks
| Task | Outcome | ACs | Blockers | Evidence runs on | Complexity / risk | Status |
| --- | --- | --- | --- | --- | --- | --- |
| C0 | Measure before D1: size of the reduced ECharts build; one chart through PDF and PNG export; page size with and without. A short note with the numbers, for the owner's D1 decision. Throwaway code. | — | — | dev machine, Node, headless Edge | low / low | done 2026-12-09 by the lead (single-agent, throwaway). Result below. |
| C1 | One form (ranked bar) end to end on the learning page from a fixture: description, validation, table and finding, live chart, theme tokens, library inside the page only when needed. Check phone share. | C3, C4, C5, C6, C10 | D1, D3 | `cargo test` in `engine`; Playwright headless | medium / medium | reviewed 2026-12-09, commit `c89c7db` |
| C2 | The same chart on a lecture slide and through export. | C7, C8 | C1 | Playwright; export test with headless Edge | medium / medium | reviewed 2026-12-09, commit `c5c8e6f` |
| C3 | The other ten forms, page and slide, with the selection map (part 1), the automatic "use instead" switch and the stored reason. | C2, C12, C13, C15 | C2 | `cargo test`; Playwright | high / medium | reviewed 2026-12-09, commit `f99c7da` |
| C3b | Chart style for each of the seven looks (part 2 of the map). | C6, C14 | C3 | Playwright, screenshots per look | medium / low | reviewed 2026-12-09, commit `9600d78` |
| C4 | The model fills the form: skill text, schema, stage gate, fixture provider; old pieces and the stage cache checked. | C1, C9, C11 | C1, D2 | `cargo test`; one approved live run | medium / medium | reviewed 2026-12-09, commit `81ac1e7`; the live run is not done (needs the owner's cost approval) |
| C5 | Page checks across sizes, themes and looks; screenshots for a person to read. | C4, C6 | C3 | Playwright, screenshots in the evidence root | low / low | reviewed 2026-12-09, commit `d3ec5ed` plus the lead's table repair |
| C6 | Owner check: one real piece on PC and phone, light and dark, and its slide export. | all | C4, C5 | the built app on the owner's machine | — | waiting for the owner |

## C1 and C2 review (2026-12-09, lead)
Candidate `c5c8e6f` (base `f81b25a`). Evidence: `D:\Working\distill\.git\agent-workflow-state\data-charts\C1`, `C2` (builder), `review-C1-C2.md` (lead).
- Read: the whole diff, the browser assertions, the exported PNG (four labelled bars, the illustrative bar without a number).
- Mutation checks: with the cited-number rule switched off, `an_invalid_chart_is_left_out_of_the_learning_page` fails; with the library always included, `chart_page_has_a_readable_fallback_and_only_chart_pages_ship_the_library` fails. Both rules are held by a test.
- Full browser suite on port 8781: 68 passed, 18 failed. All 18 fail with `apiRequestContext.get: Parse Error` (14 on `GET /`). The same error shows on the code before this change (`start.spec.js`: 8 failed on `f81b25a`). Old failure of this machine, not of this change. The server-based test `figures work inside the app reader` passed, so AC-C11 is met.
- Measured: library file 633421 bytes (with its licence text); a page with a chart is 697595 bytes larger than the same page without.
- Limits kept visible: (1) a number counts as stated only when its unit is written next to it; a source that names the unit once for a list gets no chart, or a chart with an empty unit. Decide in C4 with real text. (2) In a range such as "10-20 kg" the second number is read as negative; repair in C3. (3) The slide editor's thumbnail of a chart slide can be blank (seen in code only); check in C5. (4) Phone share and the slide editor were checked in code only.
## C3 and C3b review (2026-12-09, lead)
Candidate `9600d78` (base `18d4878`). Evidence: `D:\Working\distill\.git\agent-workflow-state\data-charts\C3`, `C3b` (builder: 33 form screenshots, 7 look screenshots, export check).
- Read: the map file `engine/src/chart_map.json`, the selection code `engine/src/chart_map.rs`, the validator changes, the switch tests (one per rule, each checks first form, final form, reason, and that categories and series did not change). Looked at the screenshots of pie, waterfall, scatter (375 px), before and after, share bar and the High contrast look.
- Mutation check: with the "two largest parts too close" rule switched off, `chart_tied_pie` and `chart_tied_donut` fail.
- Builder output lines read: engine `153 passed; 0 failed; 10 ignored`; browser `83 passed`, `18 failed` (the old HTTP parse failures); bundle 633421 bytes (217216 gzip), rebuilt identical; a chart adds 714834 to 716139 bytes to a page.
- Additions to the description made in C3: `axis` (`names`, `time`, `steps`); a `unit` per series for scatter only; before and after uses two series (the moments) and 1 to 10 categories. The app writes `first_form` and `form_reason`; a model that supplies them loses the chart.
- Limits kept visible: (1) the look's tie-break list is in the map but no switch needs it yet, so the look never changes a form. (2) Pie needs 3 to 5 parts (a chart needs three values), not 2 to 5 as the table above says. (3) Scatter axis shows odd end labels (for example 25.28 next to 24); repair in C4. (4) Long labels near the limits and real devices are not checked.
## C4 review (2026-12-09, lead)
Candidate `81ac1e7` (base `598e3e7`). Evidence: `D:\Working\distill\.git\agent-workflow-state\data-charts\C4`. The builder's last turn ended with a service error after the commit and the report were written; the worktree was clean and the report complete.
- Read: the gate and request changes in `engine/src/pipeline.rs`, the skill text, the pipeline tests, the builder's raw result lines (engine `164 passed; 0 failed; 10 ignored`; browser `85 passed`, `18 failed`, all 18 the old HTTP parse error).
- Mutation check: with the number gate switched off, three pipeline tests fail (chart on page and deck, number ideas in the request, cache).
- Behaviour now: the figure stage runs when 2 or more mechanism or step ideas exist, or when 3 or more ideas state a number. A plain source makes no figure request and its page is byte-equal to a render without figures. An old stored piece opens and re-renders with no model call. A re-run of a source with numbers uses a new cache name (`figures_r2`) and makes one new figure request; process-only sources keep `figures_r1`.
- Cost to know: more sources now make the figure request (one more model request per piece with numbers), and that request is 4851 characters longer on the fixture (30059 to 34910, schema included).
- Unit rule, measured on Vietnamese text: "24 phần trăm" is accepted with unit "phần trăm" and dropped with unit "%"; "16,5 tỷ đồng" is accepted with "tỷ đồng" and dropped with "đồng"; "tăng từ 12% lên 18%" accepts both; "tăng từ 12 lên 18%" drops the 12. Owner decision D9 (open): keep the strict rule, or accept equivalent spellings and a unit written once for a range.
- Not verified: what a real model writes (form choice, unit spelling). One live run, after the owner approves its cost.
## C5 review (2026-12-09, lead)
Candidate `d3ec5ed` plus one repair by the lead. Evidence: `D:\Working\distill\.git\agent-workflow-state\data-charts\C5` (73 pictures, `screenshots\index.md`; `lead-recheck` for the repair).
- Builder change: Codex stopped in the middle of C5 ("workspace is out of credits"). By the owner's instruction a Claude agent (Opus) finished the task from the uncommitted work, in the same worktree.
- Builder output lines read: engine `164 passed; 0 failed; 10 ignored`; browser `115 passed`, `18 failed` (the old HTTP parse error, 18 lines counted).
- Pictures looked at: grouped column, pie and line at the limits (slide and 320 px), the slide editor rail.
- Repair by the lead (3 CSS lines in `engine/assets/reader/charts.css`): at 320 px the numbers table stacked long headings letter by letter. Now words wrap, numbers stay on one line and the table scrolls in its own box. Recheck: `chart-review`, `data-charts` and `figures` specs, `57 passed`.
- At the limits a slide cannot write every value on the marks. It then shows reference numbers (1 to 12, A to D) and a side table with every value at 18 px. This differs from the letter of AC-C7 ("values written on the marks"); owner decision D10 (open): accept the side table, or lower the limits for slides.
- Large numbers are drawn as `1250000 đồng`. A source that writes `1.250.000` is not matched by the number rule today, so such a chart is dropped. This goes with decision D9.
- Slide editor: the chart slide and its thumbnail show the chart; the chart slide is read-only. Phone copy: the file-based route draws the chart; the server route hits the old parse error. Print: checked with emulated print media only.
- Not verified: real phones, Safari, a print on paper, what a real model writes.
## C5b, C5c and the live run (2026-12-09, lead)
Branch and worktree of this change: `claude/compassionate-swirles-c57f0c` at `D:\Working\distill\.claude\worktrees\compassionate-swirles-c57f0c` (made by the desktop app).

Owner decisions (2026-12-09): D9 approved as controlled loosening; D10 approved (side table of values on a slide at the limits); highlight by weight approved; one paid live run approved, with the saved provider key read-only on a temporary library; the owner adds the AdGuard loopback exclusion (OD-01) for the 18 old browser failures; project-setup now allows app-made worktrees and names PowerShell for the evidence root.

C5b, commit `fb2d0f3` (Claude Opus agent), reviewed:
- Defect found by the lead after the owner asked about colours: a highlighted mark was filled with `--accent`. Measured over the seven looks: accent equals series colour 1 in maroon light (`#a21c21`), is almost equal in workshop and editorial light, close in navy, slate and contrast light. A highlighted category in a multi-series chart painted every bar of that category in one colour, against the key. The C3b and C5 reviews missed this.
- Repair: a mark always keeps its series colour. Highlight is an ink outline (3 px slide, 2 px page), a 1.6x line for a highlighted series, a bold value label. Key swatches use the series colour.
- Evidence: builder lines `60 passed (3.6m)` (data-charts, chart-review, figures) and engine `164 passed; 0 failed; 10 ignored` on the candidate; the lead read the diff and three pictures (grouped column maroon light, line navy dark, donut workshop light) in `C5b\screenshots`.
- Limits: on a line chart a highlighted category is only an outlined point and a bold label. The lead's simulation estimates weak colour-blind separation for some series pairs (orange/gold, blue/violet); not verified; direct labels and the numbers table remain.

C5c (D9), commit `1c6697d` (Claude Opus agent), reviewed:
- Unit spellings from a closed list (`CHART_UNIT_SPELLINGS`: %, phần trăm, percent, per cent; kg, kilogram, kilograms, ki-lô-gam). One unit for a range through a closed list of connectors. Grouped thousands, read by the knowledge language (vi: "." groups; en: "," groups; other: both readings). Evidence quotes accept both readings.
- Still dropped: "16,5 tỷ đồng" with unit "đồng"; a range with other words between; a number inside a word.
- Stricter than before (default, can be changed): a number followed by a scale word ("12 triệu", "$12 million") no longer matches the bare number.
- Evidence: builder lines `168 passed; 0 failed; 10 ignored` (with fixtures) and `142 passed; 0 failed; 8 ignored` on the candidate; the lead read the rule and the test tables.
- Limit: a display `text` such as "1.250.000 đồng" for 1250000 is still rejected by the text check.

Live run (the one approved paid run): FAILED before the figure stage, so AC-C1 is still not verified on a real model.
- Setup: debug engine built from `1c6697d`, temporary `DISTILL_DATA_DIR` and `DISTILL_CONFIG_DIR`, provider DeepSeek `deepseek-flash`, a lead-written Vietnamese text (about 3,500 bytes: numbers by quarter, shares, before/after, three branches).
- Result line: `"error":{"code":"processing_failed","message":"The model returned invalid extraction data after three attempts. Saved progress can be retried.","diagnostics":{"stage":"extraction","stage_attempts":3,"validation":{"type":"ValueError","rule":"other_validation_error"}}}`.
- This change does not edit the extraction stage (diff of `pipeline.rs` and `models.rs` against `147f29f` read). The exact validation message is not stored, so the cause is not known.
- Second run, approved by the owner ("Chạy qua Claude"), provider `claude_code`: stopped twice at the first request with `"code":"authentication","message":"Your Claude Code sign-in has expired. Run claude, then /login, then retry."` and `"input_tokens":0,"output_tokens":0`. The second try removed this session's `CLAUDE*` and `ANTHROPIC*` variables from the engine's environment; the result was the same. The Claude CLI on this machine needs the owner's sign-in. No model output was produced, so AC-C1 is still not verified on a real model.

Third run (after the owner signed in to the Claude CLI), provider `claude_code` (`claude-opus-5-5`), engine built from `1c6697d`: COMPLETE, but AC-C1 is NOT MET.
- Result lines: `03:36:10 complete | {"stage":"complete","message":"Your lecture slides are ready."}`; `duration_seconds` 183.126; 14 requests; the figure request was 40,807 characters and the model wrote 1,896 output tokens for it.
- `figures.json` and the checkpoint `figures_r2.json` hold `"figures":[]`. The deck has no chart and does not carry the chart library. The source states four quarter revenues, four shares, three branch counts and a before/after pair.
- The answer of the model is not stored and no reason is recorded, so what it wrote is not known.
- Free check by the lead (a temporary ignored test on the `knowledge.json` of this run, removed afterwards; no model call): a correct chart is kept or dropped by the idea it cites.
  - Quarter revenues, unit "tỷ đồng": citing the synthesised idea `s00g0000_p1` ("4,2; 4,8; 5,9 và 7,1 tỷ đồng") is dropped with `A chart value must be a number its cited ideas state in its unit: 4.2 tỷ đồng`; citing the extraction idea `extraction_0000_u1` (its quote repeats the unit for each number) is kept.
  - Branch counts, unit "lượt khách": citing `s00g0000_p4` ("41.200 lượt khách, Nguyễn Văn Linh 33.500 và Sơn Trà 18.900") is dropped at 33500; citing `extraction_0000_u5` is kept.
  - Shares, unit "%", citing `s00g0000_p2` ("46%, ... 27%, ... 18%, ... 9%"): kept.
- Finding: a real model writes a list of numbers with the unit once. The rule after D9 covers a range of two numbers, not a list. Synthesised ideas, which are the ideas a piece is built on, are written this way. The shares chart would have passed, so at least one more cause exists and is not known.
- Not delivered: a chart on a real piece. Open for the owner: a rule based on the source passages that an idea cites, and a stored reason for each dropped chart.

C5d (owner decisions D11 and D12, "Chốt cả hai", 2026-12-09), commit `af12035` (Claude Opus agent), reviewed:
- D11: a chart value is accepted by the old rule on the cited ideas, or when a source snippet that a cited idea cites (`evidence[].snippet_ids`) states the number in the chart unit, by the same matching function. No list rule; the matching function is not changed. Snippet numbers follow the source language. A missing snippet id or an idea without evidence gives no proof. Numeric runs now use `figures_r3`.
- D12: each dropped chart is recorded with a closed reason code (`form`, `unit_ids`, `value_not_in_source`, `value_text`, `duplicate_id`, `other`), the figure id and form, and for `value_not_in_source` the number and unit. Stored under `dropped` in `figures.json` and the checkpoint, and as `dropped_charts` in `generation.json`. One limitation line tells the reader how many charts were left out. No source text is stored.
- Evidence: builder lines on the candidate `175 passed; 0 failed; 10 ignored` (with fixtures), `149 passed; 0 failed; 8 ignored`, browser `60 passed (3.2m)`; RED shown on the real run's text (4.2 tỷ đồng and 33500 lượt khách dropped), GREEN after; two mutation checks by the builder; page and lecture hashes of the chart fixture equal to the build of `7847442`. The lead read the diff of the proof and the reason mapping.
- Limits: the limitation line is English and says "numbers" for every reason; drops at a later re-render of an old piece are not recorded; no real model run yet on this candidate.

Fourth run (owner approval "Cho chạy"), provider `claude_code`, engine built from `551884c` (contains `af12035`): COMPLETE in 185.578 s, AC-C1 still NOT MET.
- The new record works. Result line: `figures 0 dropped [{"figure_id":"revenue_q","form":"line","reason":"form"},{"figure_id":"revenue_mix","form":"donut","reason":"form"},{"figure_id":"wait_time","form":"before_and_after","reason":"form"},{"figure_id":"branches","form":"ranked_bar","reason":"form"}]`. The limitation line was written: `4 charts were left out because their numbers could not be matched to the source.`
- The model chose four fitting forms for the four data sets of the source. All four were dropped while their shape was checked (`form`), before the number rule ran. This is the second cause that the third run could not show.
- The code `form` covers every shape rule, so the exact rule is not known. The model's answer is not stored. One mismatch found by reading: the schema offers `unit` on every series ("for scatter only"), and the shape check rejects a series `unit` on any other form.
- The limitation line names the wrong cause for these drops (limit already noted for C5d).
- Open for the owner: record the name of the shape rule for `form` drops; accept a series unit that is empty or equal to the chart unit; then one more real run.

C5e (owner: "Chốt và chạy lại"), commit `a82a7fd` (Claude Opus agent; its commit trailer names Opus 5.5), reviewed by the lead:
- A drop with reason `form` or `other` now stores `rule`, one of 32 closed codes named at the call site of each shape check. The limitation line has two sentences by cause (numbers / description). On a non-scatter form a series `unit` that is empty or equal to the chart unit is accepted and removed; a different one drops the chart (`series_unit_differs`).
- Lead's run on the candidate: `test result: ok. 181 passed; 0 failed; 10 ignored` (with fixtures). The first run showed `180 passed; 1 failed` on `security_tests::a_change_during_a_library_move_is_kept` (code not touched by this change); it then passed three times alone and in the full re-run. Recorded as an unstable old test. Builder: plain `155 passed; 0 failed; 8 ignored`; mutation check on the unit removal fails two tests. Browser tests not run (no asset changed).
- The builder's table of places where the schema allows what the shape check rejects is in `C5e\report.md` in the evidence folder; not acted on.

Fifth run (same owner approval), provider `claude_code`, engine built from `a82a7fd`: COMPLETE in 157.751 s. **AC-C1 MET for three charts** made by a real model.
- Kept: `doanh_thu_quy` (line, 4,2 / 4,8 / 5,9 / 7,1 tỷ đồng, highlight Quý 4), `co_cau_san_pham` (pie, 46 / 27 / 18 / 9 %), `thoi_gian_cho` (before_and_after, 6,5 and 3,8 phút). All values `source`, citing extraction ideas. Pictures of the three slides: evidence folder `live5\that-1.png` to `that-3.png`; no page error.
- Dropped: `{"figure_id":"luot_khach_chi_nhanh","form":"ranked_bar","reason":"value_text"}`; the reader line is `1 chart was left out because its numbers could not be matched to the source.` Cause by reading the code (the model's text is not stored): `chart_value_text` reads "41.200" as 41.2 because it changes "," to "." and parses; it does not know grouped thousands. D9 gave the idea texts that reading, not the value text.
- Seen in the pictures: axis ticks use "4.5" while labels use "4,5" (Vietnamese piece); the single category of before_and_after is cut to "Thời gian ch…".
- D11 (proof by source snippets) was not exercised: the model cited extraction ideas this time.

C5f (lead's default under D9 after the owner's "work autonomously", 2026-12-09; can be changed), commits `c12dc79` and `f1bbadb` (Claude Opus agent), reviewed by the lead:
- Value text: one helper `chart_value_text_matches` reads a text that is exactly one number with the C5c reading. The shape check accepts either style (it has no language); `check_chart` checks again with the piece language and drops with reason `value_text`. In a `vi` piece "41.200 lượt khách" = 41200 passes; "41.200" for 41.2 and "41,200" for 41200 fail. "4,2 tỷ" with unit "tỷ đồng" still fails (not changed).
- Display: in a `vi` piece axis ticks and values without text use the Vietnamese number form ("4,5", "41.200"); other languages unchanged. The category name of `before_and_after` gets the width it needs and wraps before it is cut.
- Evidence: lead's run on `f1bbadb` `test result: ok. 185 passed; 0 failed; 10 ignored` (with fixtures); builder plain `159 passed; 0 failed; 8 ignored`, browser `63 passed (1.3m)`; RED shown for each behaviour; two mutation checks. The lead read the helper and its table test and looked at `C5f\screenshots\live-vi-ranked_bar-slide.png` (41.200 / 33.500 / 18.900 lượt khách, bar lengths right) and `live-vi-before_and_after-slide.png` (full name, ticks 3,5 to 6,5).
- Limits: stricter for an old stored chart whose text is valid only in the other language's reading (thought unlikely; real libraries not searched); a long name is still cut when a before_and_after chart has 6 to 10 rows; chart pages get a changed `charts.js`. Not verified: a real model run on this candidate, PDF/PNG export of the Vietnamese charts, real phones, Safari.

Sixth run (owner approval "Cho chạy"), provider `claude_code`, engine built from `f1bbadb`: COMPLETE in 158.263 s. Result line: `figures 3 dropped []`; no chart limitation line.
- Kept: `doanh_thu_quy` (line, ticks "4,5" in Vietnamese form), `co_cau_doanh_thu` (donut, 46 / 27 / 18 / 9 %), `luot_khach_chi_nhanh` (ranked_bar, texts "41.200", "33.500", "18.900", shown with the unit; this chart was dropped in the fifth run). The model made no wait-time chart this time (its choice; nothing was dropped). Pictures: evidence folder `live6\that-1.png` to `that-3.png`; no page error.
- New defect seen in `that-3.png`: the bold label of the highlighted longest bar ("41.200 lượt khách") is cut at the right edge of the slide. Task C5g.
- D11 was again not exercised by a real model (all values cite extraction ideas).

C5g, commit `e30650b` (Claude Opus agent), reviewed by the lead:
- Cause: `rankedBars` measured the room for value labels with the normal weight; the highlighted bar's label is bold (C5b). Fix: each label is measured with the weight it is drawn with. A chart without highlight gets the same room as before.
- Accepted exception (lead): on a slide too narrow for one line (seen at a 320 px viewport, where labels were already cut before C5g, with or without highlight) the value label breaks after the number when the row has room for two lines.
- Evidence: lead's run `test result: ok. 185 passed; 0 failed; 10 ignored` (with fixtures); builder browser `64 passed (1.4m)`, RED line `past the chart right edge: 1293.49755859375 > 1288.1103057861328`. The lead read the diff and looked at `C5g\screenshots\live-vi-ranked_bar-highlight-slide.png` (bold label complete) and `-deck-320.png` (two-line labels, nothing cut). The builder's first engine run failed once on the known unstable test `security_tests::a_change_during_a_library_move_is_kept` ("Access is denied. (os error 5)").
- Limits: a value text without a space cannot break; the same measuring weakness in column, waterfall and share_bar can only cause overlap, not a cut, and was not changed; a highlighted before_and_after or line chart at narrow widths has no fixture.

Owner check and final checks (2026-12-09):
- The owner looked at the real piece of the sixth run and the pictures and answered "Được" (charts accepted). The piece was built before C5g; the C5g picture was sent before the answer.
- Lead's runs on code candidate `e30650b` (HEAD at the time `1d21908`, record commits only after it): `cargo test --features test-fixtures` `185 passed; 0 failed; 10 ignored`; `cargo test` `159 passed; 0 failed; 8 ignored`; full `npx playwright test` on port 8781 `122 passed (5.0m)`, `18 failed`. The 18 are in `start.spec.js` (8), `provider-hub.spec.js` (6), `lecture.spec.js` (2), `looks.spec.js` (1), `workspace.spec.js` (1); none in the chart or figure specs. Same count and files as the old E-01 failures (AdGuard on loopback, present on `f81b25a` before this change); the error text was not read again in this run.
- Not run: process checks (`verify-lifecycle`), package and installer smoke (the shell and installer are not changed).
- Not verified: D11 with a real model; real phones, Safari, paper print, PDF/PNG export of Vietnamese charts; the server phone-share route.
- Found by the owner after the check, outside this change: on the recap slide ("Điều cần nhớ", `kind-recap layout-bullets`) a long conclusion overlaps the title (title 85 to 125 px, conclusion from 103 px at 1280x720). Present in the real pieces of runs 3, 5 and 6; the slide layout files are not changed by this change. Waiting for the owner's choice: separate change or this branch.
- Status: READY_FOR_PR for candidate `e30650b`, with the 18 old browser failures as a known environment limit. Push, PR and merge are not authorized.

Release preflight (2026-12-09, owner: "data chart mở PR và merge luôn đi"):
- origin/master had moved 17 commits (to 07b2d2b) since the branch point 147f29f. Merged origin/master into the branch (commit 2618a4f, no rebase). One conflict, engine/src/models.rs, resolved by the lead: stats_against keeps the presenter-stated set from master and this branch reading of idea texts; FIGURE_TYPES keeps chart; without_stats comes from master.
- Lead runs on 2618a4f: cargo test --features test-fixtures "218 passed; 0 failed; 11 ignored"; cargo test "192 passed; 0 failed; 9 ignored"; full npx playwright test "130 passed (9.5m)", "18 failed", all 18 with Parse Error in start (8), provider-hub (6), lecture (2), looks (1), workspace (1): the old loopback set.
- Not done on the merged candidate: a real model run; a new owner look (the merge brought no chart change).

## C0 result (2026-12-09)
Evidence: `D:\Working\distill\.git\agent-workflow-state\data-charts\C0\C0-result.md` (raw output line, script, PNG, PDF).
- Reduced ECharts 6.1.0 build (bar, line, pie, scatter; grid, tooltip, legend, mark line, aria, label layout; SVG renderer), minified: 617514 bytes (211877 gzip). Full build: 1140428 bytes (382896 gzip).
- A lecture page inlines 259186 bytes of CSS and script today, plus a 98284-byte font. A page with a chart therefore grows by about 0.6 MB. A page without a chart does not grow (AC-C10).
- The reader policy (inline script only) and the theme tokens work with the library. Headless Edge with the export flags of `slide_export.rs` made a 2-page PDF and a PNG; the PNG shows the finished chart with Vietnamese labels.
- Baseline before any product change: `cargo test --features test-fixtures` in `engine`: 124 passed, 0 failed, 8 ignored (`baseline-engine.txt` in the evidence root).
- D1 stays on A (approved). Running on the approved choice, can be changed: the owner sees the 0.6 MB figure in the status report and can still choose B before C3.
- Not checked: the PDF pages as pictures; dark theme; a phone.
- Build tool: esbuild 0.28.2 makes the reduced file. It is a build-time tool only (not shipped), pinned in the rebuild script's own package file. Default, can be changed.

Notes for the builder:
- Browser tests are started from PowerShell with `DISTILL_TEST_PORT` set; from the Bash tool headless Edge exits at once (`__COMPAT_LAYER`). Recheck this before the first run.
- The stats slides already have a rule that a figure must be written in the cited ideas (`engine/src/models.rs`, near line 1580). Reuse it for AC-C3 after reading it.
- A new library file is a product asset: commit the built file and the script that rebuilds it, with the version pinned.
- If an assumption here is false and business behaviour, stored data or a blocking rule would change, stop and report.

## Not verified
- The size of an ECharts build (C0).
- ECharts output in Edge print-to-PDF (C0).
- Phone share, slide editor on figure slides, stage cache for old pieces (C1, C4).
- No baseline test run was made for this draft.
