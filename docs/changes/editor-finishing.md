# Initiative: edit a library output until it is ready to present or distribute (editor-finishing)

- Opened: 2026-12-23 by the lead from the owner's request in chat: slide editing lacks operations such as dragging a text box ("Shift to snap to grid or something like that ... user friendly, easy to use but still achieve high aesthetic outcome"), "talk to agent để further refine, change up, edit phần được select", the same for the interactive page "để xoá đi một số phần", and the goal: besides fixing mistakes, turn an output in the library into a document ready to present or distribute after a person reviewed it.
- Lane: LARGE (four milestones). Each milestone runs as STANDARD. Risk MEDIUM: rewrites saved records of a deck or a page; every change must pass the contracts the AI's output meets.
- Worktree: `D:\Working\distill\.claude\worktrees\brave-dirac-311bbe`, branch `claude/brave-dirac-311bbe`, base `3b20ee1` (master at the start).
- Evidence root: `D:\Working\distill\.git\agent-workflow-state\editor-finishing\`.
- Approval: the owner replied "Đồng ý chốt" on 2026-12-23 to decisions D1 to D4 as recommended. The acceptance criteria of milestone M1 below are a draft until the owner confirms them.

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
| M1 | Arrange inside a slide: select, reorder, guided move, add a block, reset | ACs drafted, waiting for the owner's confirmation |
| M2 | Edit mode for the interactive page: change text, hide and show parts, clean export | not started |
| M3 | Ask AI on a selection, deck and page | not started |
| M4 | Finishing for distribution (reviewed state, clean copy); decisions to be asked then | not started |

Approval of this map is not approval to build M2 to M4; each gets its own criteria.

## M1 — arrange inside a slide

### Non-goals
- A free canvas (absolute x, y, width, height for every box). Resizing a box. Moving a block to another slide. Text emphasis (bold, highlight).
- Any AI call. Any change to the interactive page.
- A moved position on the phone copy: the phone copy keeps the layout's order and ignores offsets.

### Acceptance criteria (draft)
- AC-M1 Select: in edit mode a click on a block (title, point, entry, column, row, picture, figure) selects it: a clear outline and a small toolbar on the block (Move grip, Remove where removal is allowed today, Reset position when it was moved). A second click in a text places the caret as today. Esc or a click on the slide's background clears the selection. Keyboard reachable; light and dark; every look.
- AC-M2 Reorder: a block of a list (points, entries, columns, rows, objectives, takeaways) dragged along its list takes a new place; the other blocks make room while it moves, and a drop line or gap shows where it lands. The new order is saved in the records, so the phone copy, the export and the outline show it. Alt+Up and Alt+Down do the same from the keyboard.
- AC-M3 Guided move: a free-standing block (title, a text block, a picture, a figure, or a whole list as one unit) dragged off its place snaps to: the slide's margins and centre lines, the edges and centres of other blocks, an equal gap to its neighbour, and otherwise a grid. A guide line shows what it snapped to. Alt moves without snap; Shift keeps the move on one axis; arrow keys move one grid step. The position is saved as an offset from the block's layout place (edit-only, absent from the AI schema, written only on slides that carry one) and is undoable.
- AC-M4 Joined blocks move together (D5): in a connected layout (arrows, timelines, and every other layout the builder finds whose items are joined by a drawn arrow, line or shape) one item cannot be pulled out of the chain. Dragging an item reorders it inside the chain and the arrows and lines are drawn again for the new order; an offset moves the whole chain as one unit. A figure moves as one unit with all its edges. A test shows, for every connected layout, that after a reorder and after an offset no arrow or line is detached, doubled or left behind.
- AC-M5 Safe result: a block cannot be dropped where it covers other text or leaves the slide's safe area; the drop is refused with a short message and the block returns. The check runs at 1280x720 for every layout the fixture decks use.
- AC-M6 Reset: Reset position on a block, and Reset positions on the slide tools bar, put blocks back on their layout places. Changing a slide's layout clears that slide's offsets and the notice says so.
- AC-M7 Add a block: a list that is under its contract's maximum shows an Add control at its end (a point, an entry, a column, a row, an objective, a takeaway). The new block holds placeholder text in the deck's language, tracked like a blank slide's placeholders, and is undoable. A list at its maximum shows no control.
- AC-M8 Existing behaviour stays: text edit, block removal, title toggle, structure edits, layout change, look change, picture, add slide, undo and redo, export (HTML, PDF, PNG) and share keep working. A deck that nobody rearranged saves byte for byte as before. `cargo test` and `cargo test --features test-fixtures` in `engine/` pass; the Playwright suite fails only on the known loopback errors (E-01) of the base. DESIGN.md and APP_GUIDE.md describe the new controls.

### Tasks (draft)
| Task | Outcome | ACs | Evidence runs |
| --- | --- | --- | --- |
| T1 | Select a block, reorder inside a list (joined layouts included) | AC-M1, AC-M2, AC-M4 (reorder) | Rust tests; Playwright on the fixture decks |
| T2 | Guided move with offsets, safe-result check, reset | AC-M3, AC-M4 (offset), AC-M5, AC-M6 | Rust tests; Playwright with screenshots per layout |
| T3 | Add a block | AC-M7 | Rust tests; Playwright |
| T4 | Lead review, owner check | AC-M8 | lead; the owner |

### Not verified at planning time
The app was not run for this plan. Touch drag, offsets in every look, and the full list of connected layouts (the builder lists them from the CSS in T1) are open.
