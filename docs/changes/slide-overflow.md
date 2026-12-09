# Change: slide-overflow

Status: decisions S1 to S5 APPROVED by the owner on 2026-12-09 ("Chốt S1-S5") as recommended below. Branch `claude/slide-overflow`, worktree `D:\Working\distill-worktrees\slide-overflow`, base `origin/master` (`07b2d2b`). Evidence root `D:\Working\distill\.git\agent-workflow-state\slide-overflow\` (real pieces in `real-pieces\`). The change `data-charts` (branch `claude/compassionate-swirles-c57f0c`) is not merged and is not needed here.
Written 2026-12-09 by the lead after the owner's report (picture of the slide "Điều cần nhớ" with text on top of the title). The owner chose a separate change ("Thay đổi riêng").

## Goal
Text on a slide never lies on top of other text. When the content of a slide is longer than the slide, the reader still gets all of it, in a readable size.

## What happens today (measured and read from the code)
- Real piece of the sixth live run, recap slide (`kind-recap layout-bullets variant-1 denser`), 1280x720: the title is at 85 to 125 px; the bold conclusion starts at 103 px, 42 px above its own content area (145 to 634 px). Real pieces of runs 3 and 5: content 706 px and 682 px high in the same 489 px area; it leaves the area at the top and at the bottom.
- Cause 1: `engine/assets/reader/slide-layouts.css:148` centres the content of this layout vertically (`justify-content:center`). Content that is higher than its area then overflows by the same amount above and below. Several other layouts centre the same way (lines 157, 163, 169; `slide-data.css:413` and more).
- Cause 2: the deck's fit step (`engine/assets/reader/lecture.js:41-62`) makes the text smaller in two levels (`dense`, `denser`) while `slide.scrollHeight > slide.clientHeight`. Overflow above the top of a box does not count in `scrollHeight`, so the step sees only half of the problem, and after `denser` it has no further answer.
- Cause 3: the recap slide puts three things on one slide: the main conclusion (the schema allows up to 1,400 characters, `engine/src/models.rs:681`), the takeaways and the caveats. A real model writes a conclusion of four lines and caveats of three lines.
- The test fixtures use a one-sentence conclusion ("The source connects its ideas."), so no automated test shows the defect.
- Not checked: whether `master` has the defect (the layout files are not changed by `data-charts`, and run 3 on this branch shows it); which other slide kinds overflow with real text.

## Proposed behaviour
1. **Never upward.** In every slide layout, content that is higher than its area starts at the top of the area and can only run downward. Content that fits keeps today's centred position, pixel for pixel.
2. **The fit step sees all overflow.** It measures the content against its area, not only the slide's scroll height.
3. **A long recap becomes two slides.** The app decides this when it builds the deck, by a size budget: slide A "Điều cần nhớ" holds the conclusion and its caveats; slide B holds the takeaways. A short recap stays one slide as today.
4. **Last resort.** If a slide still does not fit after steps 1 to 3 and the two size levels, the content is cut at the bottom edge with a visible mark ("…"), and the full text stays available in the notes panel and in the page view. No text is lost silently.

## Non-goals
- No new smaller text level below `denser` (decision S3).
- No rewrite of the model's text and no new AI call.
- No change to the page (reading) view, which scrolls.

## Decisions for the owner
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| S1 | A recap that does not fit: smaller text, cut, or two slides? | Two slides (point 3) | Smaller text fails in a room; a cut loses the conclusion or the caveats, which are the honest part of the piece |
| S2 | Fix only the recap slide or every layout that centres? | Every layout, for points 1 and 2; the split of point 3 only for the recap | The cause is shared; a long real text can reach any layout. Points 1 and 2 are small and general |
| S3 | Add a third, smaller text level? | No | `denser` is 20 px on a 720 px slide; smaller is hard to read when presented |
| S4 | Prove it with real-length text | Yes: a fixture deck built from the texts of the real runs (long conclusion, three-line caveats, long bullets) for every layout the lecture uses | Six defects in this project were found only by real runs; this makes the length of real text a permanent test |
| S5 | Order | Before `youtube-metadata` | It is a visible defect in every long piece today; it is small |

## Acceptance criteria (draft)
- AC-S1 On the recap slide of the real pieces of runs 3, 5 and 6 (saved as fixtures), no text box overlaps another text box, the title, the header or the footer, at 1280x720 and at phone deck widths 375 and 320.
- AC-S2 A recap over the budget renders as two slides; the slide count, the outline list, the notes and PDF/PNG export agree with that. A recap under the budget is one slide and renders as today.
- AC-S3 In every lecture layout, with the real-length fixture, no content starts above its content area.
- AC-S4 Every slide of the existing fixtures that fits today renders the same pixels as before (picture comparison of the existing decks).
- AC-S5 A slide that still cannot fit shows the cut mark and its full text is in the notes; a test covers it.
- AC-S6 A deck saved before this change opens and renders; a saved deck with a long recap shows the split after re-render, and the slide editor handles the two slides.

## Tasks (draft, only after the owner decides)
| ID | Outcome | Evidence | Size / risk |
| --- | --- | --- | --- |
| S0 | Check `master`; list the layouts that centre; read how the recap slide and the slide editor store slides (does a split change saved decks?) | a short note; the spec is then fixed | small / low |
| S1 | Real-length fixture deck and the overlap test (RED on today's code) | Playwright | small / low |
| S2 | Points 1 and 2: safe start at the top, fit step measures the content | Playwright, picture comparison | small / medium |
| S3 | Point 3: recap split by budget in the deck builder | `cargo test`, Playwright, export test | medium / medium |
| S4 | Point 4: cut mark as last resort | Playwright | small / low |
| S5 | Owner check on a real piece | the built app | — |

## Not verified
- The budget number for the split (S0 and S1 measure it with the real texts).
- Whether the slide editor and saved decks need a migration for the split (S0).
- Other slide kinds with real-length text.

## S0, S1, S2 result (2026-12-09, Claude Opus builder; reviewed by the lead)
- Commits `82cfc8b` (S1: real-length fixture decks from the texts of runs 3, 5 and 6, and `tests_app/browser/slide-overflow.spec.js`) and `0bc44bf` (S2).
- S0: `master` has the defect (run 6 recap: content 103 to 675 px in the area 145 to 634 px; the slide's scroll height equals its height, so the old fit step saw nothing). The app assembles the recap slide at render time (`engine/src/renderer.rs:1363-1440`) from stored fields; saves address fields by name, not by slide number. So a split at render time needs no change to stored data and no migration. Measured: the whole recap never fits, even at `denser` (706, 682, 572 px in 489 px); conclusion with caveats fits at normal size (434, 472, 376 px in 474); the takeaways fit at `dense` (463, 408, 408 px in 482).
- S2 point 1: `safe center` / `safe flex-end` rules in `lecture-layouts.css` with the library's own selectors, for every layout a lecture deck can draw. A browser without "safe" keeps today's behaviour. Point 2: `tighten` in `lecture.js` now also reacts when a box of text or a picture reaches past the foot of the content area; still two levels.
- Evidence: RED on the code before S2 `12 failed`, `6 passed` (recap "starts above its content area", "overlaps title"; the limits slide too). After: builder full browser suite `91 passed`, `18 failed` (the same 18 old loopback failures as the baseline `73 passed`, `18 failed`); engine `158 passed; 0 failed; 9 ignored` with fixtures (lead's own run, same line), `135 passed; 0 failed; 9 ignored` plain. AC-S4: `981 pictures: 981 byte-identical, 0 different` for the 30 existing decks. The lead read the diff of `lecture.js` and looked at `S2\screenshots\recap-run6-after-1280.png`: the conclusion starts under the title; the content still runs down over the footer (known case for S3).
- Known cases left in the test, each with its reason: the recap slides (overlap with the footer, cut at the slide edge) until S3 and S4.
- Not verified: Firefox and Safari ("safe" support from documentation: Firefox 63+, Safari 17.6+); the lecture print test is one of the 18 old failures and did not run.
- Lead's defaults for S3 (can be changed): split at render time only; both slides are kind recap; a deck saved before this change shows the split at its next re-render (any edit or look change), with no automatic re-render in this change.
- Open, for the owner later: re-render saved decks automatically after an app update; add "safe" to the slide-design skill's own `layouts.css` so a refresh of the library does not bring the defect back.

## S3 and S4 result (2026-12-09, Claude Opus builder; reviewed by the lead)
- Commits `2bc0762` (S3) and `e5bf897` (S4).
- S3: `deck::RECAP_BUDGET` estimates the height of the whole recap at the `dense` level from character counts (conclusion 95 characters per line, takeaway 96, caveat 120; area 482 px). Over the budget the recap renders as two slides at render time: A "Điều cần nhớ" / "What to remember" with the conclusion, status badge, caveats and evidence notes; B "Điều cần nhớ (tiếp)" / "What to remember (continued)" with the takeaways. Stored data does not change. Estimates against measured heights for runs 3, 5, 6: 856/856, 804/772, 745/713 px (errs high). Boundaries: a conclusion of 950 characters alone stays one slide, 951 splits; existing fixture recaps estimate about 250 px and do not split.
- S4: after `denser`, a slide whose content still reaches the foot line gets the class `cut`: its content area is clipped and a "…" mark is drawn at the bottom right. The stacked reading on a narrow screen never cuts.
- Evidence: lead's run `test result: ok. 167 passed; 0 failed; 9 ignored` (with fixtures); builder plain `143 passed; 0 failed; 9 ignored`; full browser suite `102 passed (6.2m)`, `18 failed`, the same 18 old loopback failures by name; `slide-overflow.spec.js` alone `29 passed`; the `KNOWN` list is empty. Existing decks: `981 pictures: 979 byte-identical, 2 different`; the 2 are animated figure slides that also differ in a before-against-before run. The lead read the budget code and looked at the pictures of recap A and B of run 6 (both fit, foot line clear) and of the cut fixture (mark shown, foot line clear).
- AC-S5 is NOT fully met: the text of a cut slide is in the stacked reading and in the DOM, but not in the notes panel. Task S4b adds it to the notes of a cut slide.
- Known and accepted: a deck saved before this change shows one recap until its next re-render; meanwhile "Edit" on the last slide (limits) opens the editor one slide early. No data risk (saves go by field name).
- Not verified: Firefox, Safari; real PDF/PNG export through Edge; the editor in the browser on a split deck (Rust tests only); the budget for English text (calibrated on Vietnamese); a cut on accent layouts.

## S4b and S6 result (2026-12-09, Claude Opus builder; reviewed by the lead)
- Commits `a86922b` (S4b) and `6afc281` (merge of `origin/master` `4728a4e`, no conflicts, no follow-up fix).
- S4b closes AC-S5: when the fit step cuts a slide, its notes begin with a block "Toàn văn của slide" / "Full text of this slide" that holds a copy of the slide's content (no pictures, controls or attributes). The "…" mark is now a button named "Slide bị cắt bớt: toàn văn ở phần ghi chú"; click or Enter opens the notes. The block and the mark go away when the slide fits again. On the phone copy, which has no notes, the mark only names the cut.
- S6: chart slides on master carry no layout class and their one centring rule is in a row that grows with its content, so the S2 defect does not apply; no CSS change. Chart decks before and after this branch's reader code: `slides: 231 pictures: 231 byte-identical, 0 different`.
- Evidence on the merged tree: lead's run `test result: ok. 228 passed; 0 failed; 11 ignored` (with fixtures); builder plain `200 passed; 0 failed; 9 ignored`; full browser suite `160 passed (6.6m)`, `18 failed` (the old loopback set: start 8, provider-hub 6, lecture 2, looks 1, workspace 1); `slide-overflow.spec.js` `30 passed`. Existing decks with notes closed: `1177 pictures: 1175 byte-identical, 2 different` (the two animated figure slides). The lead read the `cut` / `uncut` code and looked at `S4b\screenshots\cut-slide-notes-open.png`.
- Limits: in edit mode the copy in the notes follows a text edit only at the next fit; the phone copy has no full text of a cut slide.
- Not verified: Firefox, Safari; real PDF/PNG export of a cut slide; the English strings on screen; the budget for English text.
- Status: all criteria verified by test; waiting for the owner check.

## Owner check (2026-12-09)
- The owner saw the four pictures (recap A, recap B, the cut slide, the notes of the cut slide) and answered "Đồng ý, mở PR" to the question whether to open the PR and merge. Status: READY_FOR_PR at code candidate `6afc281`.
