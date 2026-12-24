# Initiative: edit a library output until it is ready to present or distribute (editor-finishing)

- Opened: 2026-12-23 by the lead from the owner's request in chat: slide editing lacks operations such as dragging a text box ("Shift to snap to grid or something like that ... user friendly, easy to use but still achieve high aesthetic outcome"), "talk to agent để further refine, change up, edit phần được select", the same for the interactive page "để xoá đi một số phần", and the goal: besides fixing mistakes, turn an output in the library into a document ready to present or distribute after a person reviewed it.
- Lane: LARGE (four milestones). Each milestone runs as STANDARD. Risk MEDIUM: rewrites saved records of a deck or a page; every change must pass the contracts the AI's output meets.
- Worktree: `D:\Working\distill\.claude\worktrees\brave-dirac-311bbe`, branch `claude/brave-dirac-311bbe`, base `3b20ee1` (master at the start).
- Evidence root: `D:\Working\distill\.git\agent-workflow-state\editor-finishing\`.
- Approval: the owner replied "Đồng ý chốt" on 2026-12-23 to decisions D1 to D4 as recommended, and on the same day gave the build order through /dev: "thực hiện xây D1-D4, có thể làm song song được thì làm song song". The criteria of M1 were shown to the owner before that order; the criteria of M2 were written by the lead from D3 and are shown at the owner check.
- Parallel plan (lead, daily-workflow section 1): M1 and M2 run at the same time, each with its own worktree, branch, builder, build folder and test port. They are different modules (deck editor / page reader). Shared touch points are `ui/app.js`, `ui/index.html`, `engine/src/main.rs`, DESIGN.md and APP_GUIDE.md: M2 keeps its logic in new files and only adds lines there; the lead merges and verifies the combined candidate. M3 needs the selection of M1 and of M2, so it starts after both. M4 waits for owner decisions.
- M2 workspace: worktree `D:\Working\distill-worktrees\page-edit`, branch `claude/page-edit`, build folder `%LOCALAPPDATA%\distill-build\page-edit`, test port 8782. M1: this worktree, build folder `%LOCALAPPDATA%\distill-build\editor-m1`, test port 8781. M2 is stacked on this branch at the commit that adds this paragraph (it holds only this record on top of master 3b20ee1).

## What master has today (read at 3b20ee1; the app was not run)
- Deck edit mode (`engine/assets/reader/lecture-edit.js`): text in place, remove a block, hide a title, slide tools (move, hide, duplicate, layout, delete, picture, add slide by template or by AI), undo and redo, drag of slides in the rail.
- No selection of a block inside a slide and no move of a block. A slide's records hold no position (`engine/src/deck.rs:136`); slides are drawn by named layouts on a 1280x720 canvas (`engine/assets/reader/lecture.css:96`). The phone copy is a scrolling list.
- No way to add one point, row or column to a slide: a save carries text changes, removals and titles only (`ui/app.js:369`).
- The AI writes new slides and draws pictures only (`/slides/add`, `/slides/picture`). It cannot change a slide or a block that exists.
- The interactive page has no edit mode: the Edit button shows for decks only (`ui/app.js:362`), and every edit route is under `/slides/` (`engine/src/main.rs:6987`). The page is served as the saved HTML file (`engine/src/main.rs:5462`), drawn from `source.json`, `knowledge.json` and `presentation.json` by `renderer::study_page`, which checks them with `models::validate_bundle` (every visual names ideas that exist; sections cover the whole source).
- Connected layouts: `layout-arrows` (4 variants) draws its chevrons and arrows as part of each list item (`engine/assets/reader/slide-layouts.css:442-485`); `layout-timeline` and `layout-timeline-v` draw a line through their entries. Figures (process, apparatus, region map, what-if, scale ladder, chart) are drawn as one picture with their own edges and hold no editable text (`engine/src/figures.rs` has no `data-field`).
- Not checked: touch screens; a hand edit of text leaves no mark on the slide (no mark was found in `deck_edits.rs` or `models.rs`).

## Decisions (owner, 2026-12-23)
| ID | Decision |
| --- | --- |
| D1 | A block on a slide moves by a guided drag: it snaps by default (slide margins, centre lines, edges of other blocks, equal gaps, else a grid); Alt moves it freely; Shift keeps it on one axis. No free canvas. |
| D2 | An AI change to a selection is shown Before / After first; it goes in only on Apply. One Apply is one undo step. |
| D3 | On the interactive page a part is hidden, not deleted: it can be shown again, and a hidden part is not in the exported or shared file at all. |
| D4 | Order: M1 arrange inside a slide; M2 edit mode for the interactive page; M3 Ask AI on a selection (deck and page); M4 finishing for distribution. |
| D5 | (Owner, 2026-12-23.) Blocks joined by arrows or connecting lines move together: a drag never leaves an arrow or a line behind or pointing at nothing. |
| D6 | (Lead default, can be changed; M3.) Ask AI opens next to the selection: the selected block shows a small toolbar; Ask AI opens a box anchored to the block with the quick requests (Shorter, Clearer, More formal, ...) and a free text line; the After text shows in place on the slide, and the box holds Before / After, Apply, Try again and Discard. On a phone the box is a sheet at the bottom. |

## Milestones
| ID | Outcome | Status |
| --- | --- | --- |
| M1 | Arrange inside a slide: select, reorder, guided move, add a block, reset | BUILDING |
| M2 | Edit mode for the interactive page: change text, hide and show parts, clean export | BUILDING (parallel with M1) |
| M3 | Ask AI on a selection, deck and page | not started |
| M4 | Finishing for distribution (reviewed state, clean copy); decisions to be asked then | not started |

Approval of this map is not approval to build M2 to M4; each gets its own criteria.

## M1 — arrange inside a slide

### Non-goals
- A free canvas (absolute x, y, width, height for every box). Resizing a box. Moving a block to another slide. Text emphasis (bold, highlight).
- Any AI call. Any change to the interactive page.
- A moved position on the phone copy: the phone copy keeps the layout's order and ignores offsets.

### Acceptance criteria
- AC-M1 Select: in edit mode a click on a block (title, point, entry, column, row, picture, figure) selects it: a clear outline and a small toolbar on the block (Move grip, Remove where removal is allowed today, Reset position when it was moved). A second click in a text places the caret as today. Esc or a click on the slide's background clears the selection. Keyboard reachable; light and dark; every look.
- AC-M2 Reorder: a block of a list (points, entries, columns, rows, objectives, takeaways) dragged along its list takes a new place; the other blocks make room while it moves, and a drop line or gap shows where it lands. The new order is saved in the records, so the phone copy, the export and the outline show it. Alt+Up and Alt+Down do the same from the keyboard.
- AC-M3 Guided move: a free-standing block (title, a text block, a picture, a figure, or a whole list as one unit) dragged off its place snaps to: the slide's margins and centre lines, the edges and centres of other blocks, an equal gap to its neighbour, and otherwise a grid. A guide line shows what it snapped to. Alt moves without snap; Shift keeps the move on one axis; arrow keys move one grid step. The position is saved as an offset from the block's layout place (edit-only, absent from the AI schema, written only on slides that carry one) and is undoable.
- AC-M4 Joined blocks move together (D5): in a connected layout (arrows, timelines, and every other layout the builder finds whose items are joined by a drawn arrow, line or shape) one item cannot be pulled out of the chain. Dragging an item reorders it inside the chain and the arrows and lines are drawn again for the new order; an offset moves the whole chain as one unit. A figure moves as one unit with all its edges. A test shows, for every connected layout, that after a reorder and after an offset no arrow or line is detached, doubled or left behind.
- AC-M5 Safe result: a block cannot be dropped where it covers other text or leaves the slide's safe area; the drop is refused with a short message and the block returns. The check runs at 1280x720 for every layout the fixture decks use.
- AC-M6 Reset: Reset position on a block, and Reset positions on the slide tools bar, put blocks back on their layout places. Changing a slide's layout clears that slide's offsets and the notice says so.
- AC-M7 Add a block: a list that is under its contract's maximum shows an Add control at its end (a point, an entry, a column, a row, an objective, a takeaway). The new block holds placeholder text in the deck's language, tracked like a blank slide's placeholders, and is undoable. A list at its maximum shows no control.
- AC-M8 Existing behaviour stays: text edit, block removal, title toggle, structure edits, layout change, look change, picture, add slide, undo and redo, export (HTML, PDF, PNG) and share keep working. A deck that nobody rearranged saves byte for byte as before. `cargo test` and `cargo test --features test-fixtures` in `engine/` pass; the Playwright suite fails only on the known loopback errors (E-01) of the base. DESIGN.md and APP_GUIDE.md describe the new controls.

### Tasks
| Task | Outcome | ACs | Evidence runs |
| --- | --- | --- | --- |
| T1 | Select a block, reorder inside a list (joined layouts included) | AC-M1, AC-M2, AC-M4 (reorder) | Rust tests; Playwright on the fixture decks |
| T2 | Guided move with offsets, safe-result check, reset | AC-M3, AC-M4 (offset), AC-M5, AC-M6 | Rust tests; Playwright with screenshots per layout |
| T3 | Add a block | AC-M7 | Rust tests; Playwright |
| T4 | Lead review, owner check | AC-M8 | lead; the owner |

### Not verified at planning time
The app was not run for this plan. Touch drag, offsets in every look, and the full list of connected layouts (the builder lists them from the CSS in T1) are open.

## M2 — edit mode for the interactive page

### Non-goals
- Any AI call. Adding or reordering ideas. Changing what a figure or a chart draws. Any change to decks.
- Rewriting the source: quotes, the transcript and source times are the source's words and numbers.

### Acceptance criteria
- AC-P1 Enter and leave: a saved interactive page shows Edit page in the reader bar. Edit mode has the same bar as a deck (status line, Save, Cancel), asks before it drops unsaved changes, and reopens the page at the place the person was reading.
- AC-P2 Text: the page title, the main question, the main conclusion, an idea's title, summary and explanation, a caveat, a view's title and the page's limitations can be changed in place. Empty text and text over the schema's limit are refused with the message a deck gives. Evidence quotes, the transcript and times cannot be changed. The page title is a presentation override: the source record keeps the source's own title.
- AC-P3 Hide and show: an idea, a view, a figure, one evidence quote, one caveat, the screen additions of an idea and the original transcript can each be hidden with a control on the part, and shown again. In edit mode a hidden part stays visible, dimmed and tagged Hidden. Hiding an idea also leaves out its connections and its node in every view; a view with nothing left to show is left out. The last visible idea and the last visible view cannot be hidden (plain message). Keyboard reachable; light and dark; 390 px.
- AC-P4 Nothing hidden leaves the app (D3): the page as read, the exported HTML file and the copy shared to a phone hold no text of a hidden part anywhere in the file: not in the page data, not in the no-script fallback, not in a figure. With the transcript hidden, the file keeps only the passages that a visible quote cites. A test hides a part that holds a unique string and proves the string is absent from each of the three outputs and present again after Show.
- AC-P5 Records: an edit is saved through a version-guarded request (a page changed elsewhere saves nothing and says so), the saved records still pass `models::validate_bundle`, and the page is drawn again from them. Hidden marks and overrides are edit-only: absent from the AI schemas (a test proves it) and written only where a person set one, so a page nobody edited is served byte for byte as before. Undo and Redo step through up to 20 saved edits, as for a deck.
- AC-P6 Existing behaviour stays: reading, the views, figures, charts, search in the transcript, print, export, share, the library and every deck feature keep working. `cargo test` and `cargo test --features test-fixtures` in `engine/` pass; the Playwright suite fails only on the known loopback errors (E-01) of the base. DESIGN.md and APP_GUIDE.md describe the page editor.

### Tasks
| Task | Outcome | ACs | Evidence runs |
| --- | --- | --- | --- |
| P1 | Edit mode with text changes, version guard, undo and redo | AC-P1, AC-P2, AC-P5 | Rust tests; Playwright on the fixture pages |
| P2 | Hide and show parts; nothing hidden in the page, the export or the phone copy | AC-P3, AC-P4 | Rust tests; Playwright |
| P3 | Lead review, owner check | AC-P6 | lead; the owner |

## M1 — Builder notes
- Joined layouts found in the CSS and in the renderer: arrows 1–4, timeline 1–3, timeline-v 1–3, funnel 1–3, pyramid 1–4, pyramid-outline 1–4, pyramid-left 1–4, icons 4, small-icons 4, four-col 4, bullets 3, two-col-head 3, and every figure. Each is one part of the slide (`slide-move.spec.js` draws every one before and after a reorder and an offset).
- A moved part is saved on its slide as `offsets`: the layout and variant it was moved on (`on`), then `[x, y]` for each part. (Builder decision.) The slide keeps that layout when the deck changes around it. If the slide can no longer have the layout, the offsets are not drawn.
- The title, objectives, question, agenda, part, summary, limits and figure slides have no record of their own. Their offsets are in one optional `offsets` map of the lecture plan, by slide name such as `recap` or `part-0`. (Builder decision.) The map is written only when a person moved something there.
- Placeholders of added objectives and takeaways are in an optional `placeholders` list of the plan. (Builder decision.) It is written only while one is left.
- An item inside a list is reordered, not moved freely, in every layout and not only in the joined ones. (Builder decision.) The whole list moves as one part, as AC-M3 names it.
- Moving needs the 1280x720 canvas, so in the stacked view (760 px and narrower) blocks can be selected, reordered and added, but not moved. (Builder decision.)
- A position is checked when the block is dropped. A longer text or another look later can still make blocks touch.
- Open for the owner: Add on a key-figures slide made from the source. The rule of today refuses a figure the source does not state, so no placeholder figure can be saved there and the slide shows no Add control.
- Found in review: the PDF export drew every deck in the phone's stacked reading, so it showed no canvas layout and no moved part. Edge measures the page width before it reads the page size. The export copy now always takes the canvas rules (`slide_export.rs`), so the PDF of every deck changes to the layouts of the screen. The saved page and the HTML file are not changed.
- Found in review: in the stacked view the moved block was not always selected again after the page loaded, and the Add control could stay at the slide seen before. Both are fixed and tested at 700 px.

## Builder notes — M2
All are builder decisions inside the criteria; the lead or the owner can change them.
- Storage: text edits change `knowledge.json` and `presentation.json`; the title override and the hidden marks stand in `presentation.json` under `page_edits` (`engine/src/page_edits.rs`). The AI normaliser still refuses that key.
- Text limits: titles 180, summaries 900 and explanations 4000 characters for an idea; 250 for other titles; 4000 for the rest.
- Outputs are drawn from filtered copies of the records (`engine/src/page_hidden.rs`). Edit mode alone draws everything.
- One quote or note with the same words in several places is one part: hiding one copy hides all.
- AC-P4 read strictly: the words of a hidden quote are also taken out of the transcript (`[…]`). A quote under 4 words is looked for only in the passages it cites. Alternative: leave the transcript as it is and hide only the quote box.
- A hidden idea's visible details move up to its place. A chapter or section with only hidden ideas goes. A figure that cites a hidden idea goes.
- With the transcript hidden, some passages stay as a time without words, because chapters, time lines and the source length are drawn from them.
- Visible text that repeats a hidden part in its own words is not found or removed; the guide says so.
- Phone copy: an interactive page has none today (sharing is for lecture slides only, and the server refuses a page). A test pins that refusal. If pages get a phone copy later, it must be made from the page file or from `page_edits::shown`.
- Page title in the library (F-M2-2): the `title` of the page's row in `generations` is the page's title, so the card, the recent list and the search need no new code. The row's metadata and `source.json` keep the source's own title, and clearing the page's title copies it back. A row is written only for a page that has, or just lost, a title of its own.
- The files are written first, then the row. If the row cannot be written, the files and the edit history go back and the save is refused. The work runs to its end when the window closes in the middle. Only a crash or power loss between the two writes can leave an old name in the library. A page with its own title is corrected by its next saved edit; a page whose title was just cleared keeps the old name until a title is set or cleared again.
- Hide control (F-M2-1): the icon is the state, the word and the label are the action.

## M4 — Owner decisions (2026-12-23)
- F1 (owner approved): a "release copy" switch at export and share. It leaves out the mark "added by the presenter" and the review notes. It keeps the limits slide and the caveats.
- F2 (owner approved): a "Reviewed" state in the library, set by the person. It is cleared automatically when the piece is edited afterwards.
- Criteria for M4 are not written yet. Before that: list the review marks of the interactive page (not checked).

## Owner decisions after the first review of M1 and M2 (2026-12-23)
- M1: a key-figures slide made from the source shows no Add control (option A, as built).
- M2: an interactive page gets no phone copy in this milestone.
- M2: the words of a hidden quote also leave the transcript (strict reading, as built).
- M2: the library card and the reader's header follow an edited page title. To build before the owner check.
- Lead default, can be changed at the owner check: an icon-only hide control shows the state (open eye = shown, crossed eye = hidden).

## Owner check of M1 and M2 (2026-12-23)
- The owner tried the candidate in a trial run with a sample library and said "OK, sang Đợt 3". M1 and M2 are accepted by the owner at commit 262423a.
- Found by the owner in the check and fixed (262423a): the edit hint was long, so the edit bar grew by 8 px and moved the page below.
- Found by the owner, kept for M4: the wordmark and the deck title in the deck's own bar are about 2 px out of line (older than this change). Lead note for M4: the reader's title is cut to one letter in a narrow window while the edit bar shows.

## M3 — Ask AI on the selection (criteria approved by the owner 2026-12-23)
Scope: the slide editor and the page editor. Decisions D2 (Before/After, Apply, one undo step) and D6 (box next to the selection) apply.
- AC-A1 Ask: with a block (deck) or an editable part (page) selected, its toolbar shows Ask AI. A box opens next to the selection (a bottom sheet at 760 px and narrower) with quick requests (Shorter, Simpler, More formal, Fix the wording) and a free-text request. The deck's slide tools bar also offers Ask AI for the whole slide (G3).
- AC-A2 What the AI may change (G1): only the texts of the selection that a person can also type over. It keeps the number of blocks, the layout and the order. Quotes, the transcript, times, a figure's numbers and a picture are never sent as text to change and never changed.
- AC-A3 Grounded: the request carries the selection's texts and the source evidence of that slide or idea. A result that holds a number or a name that is in neither the old text nor that evidence is refused with a plain message, and nothing changes.
- AC-A4 Preview and apply (D2): the After text is shown in place, the box holds Before/After, Apply, Try again and Discard. Nothing is saved before Apply. Apply is one undo step. Discard and Esc leave the records byte for byte as they were.
- AC-A5 Provider and cost (G2): the provider that made the piece does the work, as a job in the queue, with the paid-use gate that Add slides with AI has today. While the job runs the selection is read-only with progress and Stop. A failed, stopped or refused job changes nothing.
- AC-A6 Limits hold: the After text passes the same checks as typed text (empty, length, the contract of the layout, a chart's numbers on a page). A text that does not fit the slide is handled by the fit step, as for typed text.
- AC-A7 Mark for review (G4): a text applied from the AI shows a small mark "AI edit" in edit mode until a person types in it or accepts it. The mark is edit-only: not in a schema, not in the presented deck, the page, the export or the phone copy.
- AC-A8 Existing behaviour stays; tests use the fixture provider only, no paid call; both cargo suites and the Playwright suite as for M1; DESIGN.md and APP_GUIDE.md describe Ask AI. A short skill or template note is not needed: the request is one fixed prompt per quick request (lead judgement against the templates rule).

Owner decisions (2026-12-23, "Chốt cả bốn")
- G1: version 1 changes texts only. The number of blocks, the layout and the order stay.
- G2: paid use goes through the gate of today, as for Add slides with AI.
- G3: Ask AI is offered for one block and for the whole slide.
- G4: a text applied from the AI carries the edit-only mark "AI edit" until a person types in it or accepts it.

| Task | Outcome | Criteria | Evidence |
| --- | --- | --- | --- |
| A1 | Engine: the ask job, grounding check, preview record, apply as one undo step (deck and page) | AC-A2, AC-A3, AC-A5, AC-A6 | Rust tests with the fixture provider |
| A2 | Deck editor: Ask AI on a block and on the slide, box, Before/After, Apply, Try again, Discard, mark | AC-A1, AC-A4, AC-A7 | Playwright; screenshots light and dark |
| A3 | Page editor: the same on an editable part | AC-A1, AC-A4, AC-A7 | Playwright; screenshots |
| A4 | Lead review, owner check | AC-A8 | lead; the owner |

## M3 — Builder notes
All are builder decisions inside the criteria; the lead or the owner can change them.
- Where the answer waits: in the row of its job (`progress.answer`, only the texts that changed), for a kind of job of its own, `text_ask`. An ask writes no file of the piece. Apply takes the texts from the job, never from the browser.
- Apply is refused when the records are not the ones the person asked about, or when the text on the screen is not the text the AI read. Nothing is saved then.
- Typing that is not saved yet goes with the ask in memory only. Apply saves it too, as a step of its own below the step "Ask AI", so one Undo takes back the AI's texts alone.
- Evidence sent: the source's own passages and quotes that the slide or the idea cites, not the summaries the AI wrote before. For a text that belongs to no idea (the page title, objectives, takeaways) it is the evidence of the whole piece. At most 40,000 characters go.
- What a number or a name means (`engine/src/ask_grounding.rs`). A number is a run of digits with its separators, or a word that makes a number large (twenty, million, triệu). A name is a run of words with a capital that do not open a sentence, a word with two or more capitals, or a word of letters and digits (Q4). Each must be in the old text, in the labels beside it or in the evidence; a name must have its words together and in the same order.
- What this check cannot find: a new name that is a single word at the start of a sentence, or has no capital; small numbers written as words (three, ba); a number of the source put in a wrong place or with a wrong unit; a false statement with no new number or name. The guide tells the person to read the text before Apply.
- A person who asks for a new number is refused too (AC-A3 read strictly). The person can type it.
- The figures of a key-figures slide and the times of a timeline go along to be read (`kept_beside`) and are never changed. Presenter notes are not part of Ask AI.
- A refused answer goes back to the model with the reason, at most three tries in all, as for the other AI work. Then the job fails with the last reason. The approval of a paid provider says "at most three requests".
- Paid use: the approval is given in a dialog of the workspace for each ask, never in the sandboxed frame. The setting that allows API use for every piece skips it, as for Add slides.
- One ask, or one Add slides, at a time for a piece. Leaving edit mode stops a running ask. Deleting the piece removes its waiting ask.
- A failed ask is not run again from the Jobs view, because its answer would have no reader. The Jobs view lists an ask while it waits or runs and when it failed; finished and stopped ones are left out, so they do not push the pieces out of the list.
- The mark: `ai_texts` on the slide or the plan of a deck, and in `page_edits` of a page, written only while there is one. The AI's schemas do not hold it. It follows its text through a reorder, a removal, a duplicate and a change of layout. Accept writes the record only: no undo step, and the page is not drawn again.
- From the request to the choice the whole piece can be read, not changed, not only the selection: the answer stands in the page, and another edit under it would mix the two.
- The After text is shown before the fit step. The fit step runs when Apply draws the slide again, as after typed text.
- `renderer_golden.rs`: the groups `figures`, `variants` and `screen` have new hashes, because they hold edit pages. `overflow` and `presented` (no edit page) kept theirs, so no presented page changed.
- Review finding F-M3-1: the notice over the answer came from the making of the deck a few seconds earlier (a notice stays 12 seconds); an ask itself shows none. Opening the box, and each request (also Try again and a paid one), now takes such a notice away. An error notice stays.
- Review finding F-M3-2 (a defect of M1): the place of the Add control was checked against the title and the foot line only, not against the Remove buttons. Each deck gets its layout variants from a seed of its own, so a test deck met the bad place only sometimes. Add now takes the nearest free place, and a selected block's Remove button keeps its room while the toolbar stands for it. `slide-add-control.spec.js` measures every list of the fixture decks at four window sizes.
- Found while F-M3-2 was tested: on a small canvas the lines of a list can stand 14px apart, and a Remove button is 30px, so the button of one line lay over the middle of the button of the line above. Such a button now steps aside by its own width. The same test measures it.

## Owner check of M3 (2026-12-23)
- The owner approved M3 on candidate 76c4232 ("Duyệt, sang Đợt 4"), after the lead's click path on a sample deck and the builder's screenshots. The trial server ran with a temporary library and the fixture provider.
- Approved with it: Ask AI does not change presenter notes for now; one paid approval covers at most three requests to the AI.
- Kept for M4: the mark "AI sửa" of a list line lies partly over the Add control; the notice "AI text applied and saved" lies over the hint line for some seconds.
- Not verified: a real AI and the quality of its writing; the lead did not walk the page editor path, the paid approval dialog, Try again, a refused answer or the phone width (builder tests and screenshots only).

## M4 — Release copy and Reviewed state (criteria approved by the owner 2026-12-23)

### What the code has today (read at fcba6da; the app was not run for this)
- No export or share route takes a release option. HTML, PDF and PNG come from the saved presented file; the phone copy is drawn from the records at every share.
- Deck, seen by the audience today: the foot mark "Added by the presenter" on an added slide, and one sentence about added slides on the limits slide (it shows even when the only added slide is hidden); status badges (Uncertain, Inference, Added background); "AI-made illustration"; presenter notes with lines "Source review: ..." and "Read by software... check it against the frame" (in the presented deck and the exported HTML; hidden in PDF/PNG; hidden on the phone but still in its file).
- Deck, editor only already: the mark "AI edit", hidden slides, the warning style of an unfilled text of a blank slide (the unfilled text itself is presented).
- Page, seen by the reader today: status badges; the label "Overview needs source review" with the overview caveats; "Source scope and limitations"; the first caveat on a card. A "Source review:" caveat comes from the AI review step and is kept in the same list as other caveats; its reason is also copied into the limitations.
- Page export is HTML only. A page has no PDF, PNG or phone copy.
- Library: no reviewed field. The row has a `metadata` JSON text; the list route returns it whole.

### Draft criteria
- AC-R1 Export of a deck (HTML, PDF, PNG) and export of a page (HTML) each have a switch "Release copy". Share to phone is out of M4 (owner, 2026-12-23: the phone form the owner wants is the vertical video, a separate change; the share link stays as it is today, with its marks). It is off by default. Without it every output is byte-equal to today's.
- AC-R2 A release copy of a deck has no foot mark "Added by the presenter". [H1: the sentence on the limits slide]
- AC-R3 A release copy has no review notes [H2: which lines]. The limits slide, the status badges, "Source scope and limitations", the caveats that are not review notes and the label "AI-made illustration" stay.
- AC-R4 The saved piece, its records and the copy in the app do not change when a release copy is made.
- AC-R5 The library card and the reader have a control "Mark as reviewed". A reviewed piece shows "Reviewed" and the date. The person can take the state back.
- AC-R6 The state is cleared when the content of the piece changes afterwards: a saved edit, undo, redo, an added or removed slide or block, a moved part, a hidden part, an applied AI text [H4: a look change]. An attempt that changes nothing does not clear it.
- AC-R7 Making a release copy of a piece that is not reviewed [H4: warn or refuse]. An unfilled text of a blank slide is named before a release copy is made.
- AC-R8 Small repairs kept from the owner checks: the wordmark in the deck bar is in line with the title; the reader title is not cut to one letter in a narrow window; the mark "AI edit" does not lie over an Add control; the notice of an applied AI text does not lie over the hint line; the sentence about added slides does not show when every added slide is hidden.
- AC-R9 Light and dark, wide and phone width, keyboard, no console error; guide, DESIGN.md and this record updated; both cargo suites and the full browser suite pass except the known pdfium tests.

### Open decisions
- H1 The sentence about added slides on the limits slide in a release copy: keep (recommended) or leave out.
- H2 "Review notes" = the lines "Source review: ..." and "Read by software... check it against the frame" in the presenter notes of a deck, and on a page the label "Overview needs source review" with the "Source review:" caveats. Recommended: yes; the badge Uncertain and the same reasons in "Source scope and limitations" stay.
- H3 (changed) The export dialog remembers the last release choice of each piece (recommended), or the switch is off at every export.
- H4 A release copy of a piece that is not reviewed: warn and let the person go on (recommended) or refuse. A look change (colours only) does not clear Reviewed (recommended).

### Owner decisions (2026-12-23, "Chốt, xây Đợt 4")
- H1 approved: a release copy keeps the one sentence about added slides on the limits slide; the foot marks go.
- H2 approved as written above.
- H3 approved: the export dialog remembers the last release choice of each piece. The dialog always shows the state of the switch before the export.
- H4 approved: a release copy of a piece that is not reviewed gives a warning and the person can go on; a look change does not clear Reviewed.
- Share to phone is out of M4.

### Tasks
- R1 Release copy of a deck: the engine draws HTML, PDF and PNG from the records without the foot marks and the review notes (AC-R1 to AC-R4).
- R2 Release copy of a page: HTML without the review notes (AC-R1, AC-R3, AC-R4).
- R3 Reviewed state: set, shown, taken back, cleared by a content change (AC-R5, AC-R6).
- R4 Export dialog: the switch, the remembered choice, the warning for a piece that is not reviewed, the unfilled texts named (AC-R1, AC-R7).
- R5 Small repairs (AC-R8), then documents and full suites (AC-R9).

## M4 — Builder notes
All are builder decisions inside the criteria; the lead or the owner can change them.

What a reader can meet in an output, and what a release copy does with it:

| Mark, label or note | Where it shows | Release copy |
| --- | --- | --- |
| "Added by the presenter" | foot of an added slide: presented deck, HTML, PDF, PNG | goes (AC-R2) |
| The sentence about added slides | limits slide of a deck | stays (H1) in other words (H8): "Some slides were added by the presenter and were not checked against the source."; absent when every added slide is hidden (AC-R8) |
| "Source review: ..." on an idea or a connection | presenter notes of a deck (HTML); notes of a page, also in the text for a reader without scripts and in the data of the page | goes (H2) |
| "The text on this slide was read from the original frame by software ..." | presenter notes of a screen slide | goes (H2); the lines about differences with the speech stay |
| "Overview needs source review" | overview of a page | goes (H2); its notes without the prefix stay under no label |
| Reasons of the review of the overview (no prefix) | overview of a page; summary slide of a deck | stay (H5) |
| "The text was read from this picture by software and can hold mistakes: check it here." | caption of the original frame of a screen addition on a page | goes (H6); the caption keeps "The whole original frame, <time>." |
| "The original frame is not kept, so this text cannot be checked against the slide." and, without scripts, "the original frame is not kept for ..." | screen addition on a page without its picture | stay: they say that the picture is absent |
| "The speaker says ...; the slide prints ..." | screen addition on a page | stays |
| "No condition extracted; inspect source" | cell of a comparison on a page | other words (H7): "No condition stated" / "Không nêu điều kiện" |
| Status badges, "Source scope and limitations", other caveats, "AI-made illustration" | deck and page | stay (AC-R3) |
| "AI edit", placeholder marks, controls of the editors | edit mode only | never in an output |

- A release copy is drawn from the saved records at the moment of the export (`engine/src/release_copy.rs`) and is not kept. When the records cannot be read, the export is refused with a message; the app never gives the usual file in its place.
- A review note is known by the prefix that the engine writes, at the start of the note (`note_labels::is_review_note`). The Vietnamese prefix counts only on an idea that the review made uncertain, because it is stored only when a person saved a shown note again. What this can miss: a review note that a person rewrote without the prefix, and a note that the AI wrote in its own words from a review note.
- With the switch off the export is the old code path. A test compares a deck and a page, in two languages, with hashes taken on `1f1c6b6`. Two differences are wanted by AC-R8: one line of style for the wordmark, and the sentence about added slides when all are hidden. The phone copy does not have the style line. The sentence is drawn by the same code for the phone copy, so there it goes too.
- `renderer_golden.rs`: `overflow` and `presented` keep their hashes when that one style line is taken out. `figures`, `variants` and `screen` have new hashes, because they hold edit pages and `lecture-blocks.js` changed.
- The last choice of a piece (H3) is in a small table of its own, `release_choices`, made at the first use. So an export changes no record of the piece. Browser storage was not used, because the address of the desktop app can change at a start. The choice is kept when a download is made, not when the switch is moved.
- Reviewed is `metadata.reviewed.at` of the piece in the library. All content writes of a deck pass `write_deck` and all of a page pass `SavedPage::change`; both take it away only when the content is another than before. A text of the AI that is accepted, and the marks of the editor, are no content.
- `change_look` wrote back all the metadata that it had read before. It now writes the look alone, so it cannot bring back an old Reviewed state or remove a new one.
- A page now opens the export dialog too, because the switch must show before each export (H3). "Export HTML" on a page is therefore two clicks. `workspace.spec.js` was changed for this.
- The unfilled texts are named by the number of the slide in the copy. With "This slide" only the texts of that slide are named.
- In edit mode every notice of the app stands at the bottom, not only the one of an applied AI text, because each lay over the hint line.
- The mark "AI edit" gives way to the Add control, not the other way round: the Add control already has to stay clear of the Remove buttons. `editor-repairs.spec.js` puts a mark on every text of the fixture decks and measures it at three window sizes.

## M4 — Owner decisions after the first review (2026-12-23, "Chốt cả bốn")
- H5 The reasons of the overview review (on a page and on the summary slide of a deck, no prefix) stay in a release copy.
- H6 The line "read by software ... check it" under the screen additions of a page goes in a release copy, as it does in a deck.
- H7 The table cell "No condition extracted; inspect source" reads "No condition stated" in a release copy (and its Vietnamese form in the same sense).
- H8 The sentence about added slides on the limits slide reads, in a release copy: "Some slides were added by the presenter and were not checked against the source." (and its Vietnamese form in the same sense).

## M4 — Share to phone is removed (owner decision 2026-12-23, choice "C")
The owner does not use the share link and wants the phone form to be a vertical video (a separate change, not planned here). The share link was also the one way out of the app that still carried the foot marks and, hidden in the file, the presenter notes. The owner chose to remove the feature, knowing that links shared before stop working.

### Criteria
- AC-S1 The workspace has no control "Share to phone" and no share dialog. The guide and DESIGN.md do not describe it.
- AC-S2 The routes of the share (`POST .../share`, `GET .../share/download`, `GET /share/{id}`) are gone: a request gets the answer of an unknown route. Nothing in the app listens for or serves a phone copy.
- AC-S3 No write of a deck (save, structure edit, added slides, look change, AI text) makes or changes a phone copy file. The code and the assets that only the phone copy used are removed.
- AC-S4 Everything else is as before: the presented deck, the stacked reading of a deck in a narrow window, and the exports (HTML, PDF, PNG, usual and release) have the bytes of before this task.
- AC-S5 A library made by an earlier version opens as before. A phone copy file that such a version left in a piece's folder is not served, and it is not deleted (default of the lead, can be changed: the app does not delete a person's files without a word).
- AC-S6 Tests of the share are replaced by tests that the routes and the control are gone; both cargo suites and the full browser suite pass except the known pdfium tests.

## M4-S — Builder notes
All are builder decisions inside the criteria; the lead or the owner can change them.

- Removed: the three routes, the pass of `GET /share/...` through the check of the host name, the Tailscale and QR code, the crate `qrcode`, the argument `phone` of the renderer, the redraw of `lecture-phone.html` in `write_deck` and `change_look`, the button, the dialog, its styles and its two icons, and the phone pages of the test fixtures.
- The share had no listener, address, token, setting or table of its own. It was the one path that a request from another host could reach (through `tailscale serve`, which the person set up himself). Now every path refuses another host. A Tailscale rule that was set for the share stays on the computer, because it is outside the app; it now leads to a refusal. To take it away, use Tailscale itself.
- AC-S4 against AC-S3: the block "Phone copy" of `lecture.css` and the `phone` branches of `lecture.js` stay. Both files are inside every deck, edit page and HTML export, so their bytes would change without them. Nothing sets `data-mode="phone"` now, so this code does nothing. The selectors `.controls-toggle` and `.rotate-hint` in the export style of `slide_export.rs` stay with it.
- Kept, because other code uses it: `share.rs` with `deck_records`, `deck_path`, `deck_look` and `which`; the classes `share-dialog` and `share-lede`, which are the style of the other dialogs. The names were not changed, to keep this change small.
- The stacked reading at 760 px and narrower is not the phone copy and is not touched.
- Bytes: `renderer_golden.rs` was pinned on `d89b710` without the phone pages, before the first change of the code. Outside the suite, the old and the new build worked on copies of one library that the old build made and shared: page, edit page, HTML, PNG and PDF, usual and release, also after a duplicated slide, a hidden slide and another look. All were equal (the two dates inside a PDF are left out). The 168 fixture pages are equal too.
- A phone copy file of an earlier version stays in its folder with its bytes and no route gives it. It is deleted only together with its piece, as every file of the piece.
- Not covered any more: the tests of text at 375 and 320 px on the scaled canvas went with the phone copy. The canvas at 1280 px and the stacked reading at 375 and 320 px keep their tests.

## Owner check of M4 and state of the change (2026-12-23)
- The owner approved M4 ("Duyệt Đợt 4") on candidate a61a1cb: the release copy, the Reviewed state, the five repairs, decisions H5 to H8, and the removal of Share to phone.
- State: READY_FOR_PR for the whole change (M1 to M4) on `claude/brave-dirac-311bbe`. Nothing is pushed. Push, PR, merge and release need the owner's separate word.
- Checks recorded on a61a1cb: `cargo test` 880 passed, 0 failed, 16 ignored; with `test-fixtures` 911 passed, 0 failed, 20 ignored; full browser suite 453 passed, 1 skipped. The pdfium tests fail because `pdfium.dll` is not on this machine (so before the change too).

### Kept open
- Not verified: the owner's real library and pieces, a real AI (writing quality of Ask AI and of added slides), the packaged desktop app, touch drag, a screen reader, the PDF of a real deck with figures, a release PDF beyond its name and type.
- Unused phone rules stay in `lecture.css` and `lecture.js` until the next planned change of these files (removing them changes the bytes of every deck).
- The checks of the scaled canvas at 375 and 320 px went with the phone copy.
- Two `cli_picture` time-limit tests failed in 2 of 4 fixture runs and pass alone; `workspace.spec.js:12` (change library folder) failed once and took three tests with it. Builder suspects an older fault: a window closed during a library move can leave the queue stopped. Not examined; not part of this change.
- Limits from M1 to M3 stay as written in their sections (positions checked on drop only; slides from the same source do not use a page's edits; the grounding rule of Ask AI checks numbers and names, not meaning).
- Outside the app: a Tailscale rule made earlier for the share stays on the computer.

## Master merged into the branch (2026-12-24)
- Master had 20 new commits (speech engine updates, VC runtime packaging). Merged as 2b7e688 with no conflict; the candidate for the PR is the branch from that commit on.
- Checks on 2b7e688, quiet machine: `cargo test` 937 passed, 0 failed, 19 ignored; with `test-fixtures` 968 passed, 0 failed, 23 ignored; full browser suite 463 passed, 1 skipped. The pdfium tests fail because `pdfium.dll` is not on this machine.
- An earlier run on the same commit, while another session loaded the processor on purpose, was not clean: with `test-fixtures` 967 passed, 1 failed (`settings_reads_the_speech_engine_without_asking_github`, which master's own record names as unstable); browser 457 passed, 6 failed (`chart-review.spec.js:64` and `:121`, `workspace.spec.js:12`, `:87`, `:108`, `:139`). All passed when run again; `workspace.spec.js:139` failed in 1 of 4 runs of its file alone (the saved language was not there after a reload), cause not proven.
- A separate diagnosis (other session, not checked by the lead) found: the `cli_picture` time tests have a limit that is too tight under load; and a real older fault, a page that goes away during a library move leaves the database locked and the queue stopped. Neither is part of this change.

## Master merged a second time, for the release (2026-12-24)
- Master had moved (PRs 32, 33 and 35), and the PR had conflicts in two test files. Merged as 0242d3b. The test of the removed Tailscale link is not kept. The hashes of the three groups with edit pages were taken again; with the `lecture-edit.js` of 8c370a7 in the merged tree the old hashes came back, so only master's change to that file moved them.
- The merge had one real clash: this branch (c332707) and PR 32 had repaired the same fault of the model list in Settings. Master's wider repair stays and the condition of this branch is removed (4a91053).
- Checks on 0242d3b, with the pinned `pdfium.dll`: `cargo test` 941 passed, 19 ignored; with `test-fixtures` 972 passed, 23 ignored; the test programs in `engine/tests`, the pdfium ones included, 13 and 20 passed; no failure. 4a91053 changes one line of `ui/app.js` only.
- Checks on 4a91053: browser suite 464 passed, 1 failed, 1 skipped; `model-badge.spec.js` five times, 20 passed; installer built and its smoke test 46 passed, 0 failed. The process checks passed on the package of 0242d3b.
- The one failure is `chart-review.spec.js:121`. It passed in 5 of 6 runs of its file and in the run before. Cause, shown with a delayed answer: a format chosen on Create before the saved settings arrive is put back to the saved default. The interface of master 853ef98 does the same, so this change did not cause it. Not repaired here.
