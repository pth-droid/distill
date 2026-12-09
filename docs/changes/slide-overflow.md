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
