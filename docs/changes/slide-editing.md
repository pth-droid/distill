# Change: slide editing — titles, blocks, deck look, inserted slides (slide-editing)

- Opened: 2026-12-09 by the lead from the owner's requests: "hiện nay có cho phép edit slide: xoá single title, remove block tự arrange các block còn lại, change theme, add 1 more slide in between with AI generated?" and "Yes, port to Rust. làm xong thì làm quy trình release".
- Lane: STANDARD, risk MEDIUM (rewrites a deck's saved records; every change passes the contracts the AI's slides meet). Uncertainty: low; the owner settled the product decisions below.
- Worktree: `D:\Working\distill-worktrees\slide-editing-rust`, branch `claude/slide-editing-rust`, base `147f29f` (origin/master at the start).
- Evidence root: `D:\Working\distill\.git\agent-workflow-state\slide-editing-rust\`.
- Behaviour reference (not a base): the Python version of these features, committed on branch `claude/slide-editing` (commit c2b42db; checkout `D:\Working\distill\.claude\worktrees\slide-editing`). Read it for the rules and the UI; do not copy Python structure into Rust.

## What master already has (do not rebuild)
`engine/src/deck_structure.rs` (hide/show, delete, duplicate, move, add a blank points slide, change layout, undo/redo through `edit-history.json`), `engine/src/deck_convert.rs` (a slide is read as blocks and written in another layout), and the edit UI in `ui/app.js` (`structureOp`) and `engine/assets/reader/lecture-edit.js`. A structure edit carries the unsaved text changes in the same request. New work extends these; it does not add a second edit path.

## Goal
In a lecture deck's edit mode a person can: remove one slide's title; remove one block and see the remaining blocks re-arranged; give one finished deck another look; and insert a slide at any valid place, either a blank slide from a template that they fill by hand, or slides an AI writes from content they type.

## Non-goals
- Dragging slides, a thumbnail strip, a live re-flow preview before saving.
- Changing what the AI is asked to produce when it first writes a deck (its schema stays; new edit-only fields are kept out of it).
- Quote as a blank template (a quote slide needs an original passage that only a cited idea has).
- Real-model quality tuning of the added-slides prompt (tested with the fixture provider; real-model use is reported as not verified).

## Decisions (owner, 2026-12-08/09)
| ID | Decision |
| --- | --- |
| SE-D1 | Insert points are bars on a slide's top and bottom edge (not a thumbnail strip). One slide at a time stays in edit mode. |
| SE-D2 | A bar opens a chooser: a blank slide from a template (no AI, inserted at once), or "Write with AI". |
| SE-D3 | AI input: the person types the content; the AI decides how many slides (1, 2, 3, …) and their layouts; they go in at the bar's place. |
| SE-D4 | The AI job commits directly; undo is the existing undo/redo (`edit-history.json`). No preview step. |
| SE-D5 | After editing, a part may hold more than 6 slides, up to 12. The AI's first draft of a deck stays at 6. |
| SE-D6 | Later slides' layouts may shift when a slide is inserted or removed (no layout pinning). |
| SE-D7 | The AI uses the deck's original provider and settings, through the app's existing paid-use approval; the job waits in the queue like any other. |
| SE-D8 | Removing a title keeps the title text in the records (outline, aria-label); only the visible heading goes. |
| SE-D9 | A removal that would break a slide's contract is blocked with a plain message; the slide's layout kind is never changed silently. |
| SE-D10 | (Lead decision, 2026-12-09; default, can be changed.) The title control is a "Remove title" / "Show title" toggle (aria-pressed) in master's existing edit-tools toolbar, in English like its neighbours; no second row of slide controls. The round block-remove controls keep deck-language labels, as in the Python reference. |
| SE-D11 | (Lead decision, 2026-12-09.) The toolbar "Add slide" opens the same chooser as an insert bar, for the bottom edge of the slide in view; it is off where no bar would be (a slide of no part, a full part). |
| SE-D12 | (Lead decision.) A blank slide is the existing `add` structure edit with a template `layout` and an explicit part and index; it carries the unsaved work in the same request, applied in the order text changes, titles, removals, then the insertion. Removals never take a whole slide, so the place the page showed is still the plan's. The AI path is a new route, `POST /api/generations/{id}/slides/add`. |
| SE-D13 | (Builder decision; master's legacy blank slide copied its neighbour's idea IDs.) A template slide is marked `added` and cites no idea, as in the Python reference: its texts are the presenter's, so copied idea IDs would show source times and status badges for text the source never said, and its placeholder figure "0%" would fail the stats check against cited ideas. The legacy `add` without a layout is unchanged and no longer used by the UI. |
| SE-D14 | (Builder decision.) The edit page carries the insert places as data (`distill-insert`, read from the frames as drawn) and the placeholder places (`distill-placeholders`). The server re-checks a place against the plan: any index 0..len of a part with room. Every part keeps a content slide, which offers the places before and after it, so this is exactly the set the bars offer. |
| SE-D15 | (Builder decision; the brief allows adding while changes are unsaved.) Write with AI sends the unsaved work with the request; the route saves it as one edit step after every check passes, then queues the job on the new version, so the job never fails on the person's own unsaved edits. While a deck's job runs, its edit page is read-only (texts, bars, remove toggles, slide tools, Save), shows the stage and Stop adding, and reopens at the first new slide when done. One running `slide_add` job per deck. |
| SE-D16 | (Builder decision.) The edit-only marks `added` and `placeholders` are written only on slides that carry them, so a deck nobody added to saves byte for byte as before. Figures on an added stats slide are checked against the typed content and cited ideas when the AI's slides go in; the saved-deck check skips them, so a presenter may type their own figures later (AC-S5). |
| SE-D17 | (Builder decision, as the Python reference.) Deleting a deck deletes its `slide_add` jobs that no worker holds; a running one finds the deck gone and fails with "These slides were deleted, so nothing was added." A finished job points at the deck it added to, publishes no library page, and the Jobs view shows no export, details or transcript recovery for it. |
| SE-D18 | (Builder fix of the T1 limitation.) On phones the slide tools are one sticky row that scrolls sideways instead of three rows over the slide. |

## Acceptance criteria
- AC-S1 Title: each slide in edit mode has a control to remove or show its title. The saved deck omits the heading and the slide's body uses the space; the title text stays in the records and still names the slide in navigation and aria. The flag is edit-only, absent from the AI schema (a test proves it), saved through the version-guarded save, and undoable.
- AC-S2 Block removal: a point, entry, column, point inside a column, table row, objective or takeaway can be removed with a round control on its corner (hover/focus on desktop, always visible on touch); a removed block stays faded and struck through until saved, and the same control or Esc puts it back. Saving applies text changes first, then removals from the highest index down, and draws the deck again so the rest re-arranges. A removal that would break a contract is not offered or is refused with a short message: a compare slide keeps both columns; columns/table at least 2 columns; table at least 1 row; a column at least 1 point; timeline 2 entries; pyramid and funnel 3; stats 2; points, steps and quote at least 1 point; objectives and takeaways at least 2 (the builder checks each minimum against the Rust contracts and records any difference). Whole-slide removal is the existing delete.
- AC-S3 Deck look: the reader has a Look control for a deck (hidden while editing). It opens a dialog with the same swatches as the create form, custom looks included, the deck's actual look pressed (also for decks whose metadata has no look; use the same fallback the engine already uses). Saving writes the deck's look, draws the deck and its phone copy again in it, and reloads at the same slide. Unknown look, non-deck page and unreadable records give plain errors.
- AC-S4 Insert bars: in edit mode each slide that has valid places shows a bar on its top and bottom edge with a centred "Insert a slide here" button (Vietnamese decks: "Chèn slide ở đây"). Valid places come from the server: a content slide gets both bars; a part's opening slide only a bottom bar (start of its part); title, objectives, question, agenda, figure, summary and limits slides get none; a part at 12 slides offers none. The server re-checks every request against these places and the records version. Visible on hover/focus, always on touch; keyboard reachable; works at 390 px; light and dark.
- AC-S5 Blank from a template: the chooser offers templates for points, steps, compare, columns, table, timeline, pyramid, funnel and stats (re-use `deck_convert` layouts; each tile has a small schematic, CSP-safe). Choosing one inserts a slide at once (version-guarded, phone copy redrawn, undoable) with placeholder text in the deck's language that satisfies the contracts. Placeholder texts are tracked (edit-only, not in the AI schema) until typed over, shown with a distinct treatment in edit mode, counted in the status ("N placeholder texts left on added slides"), and not marked in the presented deck. Figures typed later on an added stats slide are accepted.
- AC-S6 AI insertion: "Write with AI" opens a dialog (content textarea up to 4000 characters with a live count, where the slides go, the provider that wrote the deck, the paid-use checkbox when it applies, Cancel / Add slides). It queues a `slide_add` job in the existing worker queue (progress, cancel, approval). The job inserts the slides it wrote, version-guarded (a changed deck inserts nothing and fails with a clear message), redraws the deck and phone copy, writes an `edit-history.json` step so undo works, and does not publish a library page. The edit page reloads at the first new slide. The content reaches the model as data, never as instructions. Grounding: slides may cite only ideas of that part's chapter; added slides may cite none; a quote slide needs cited evidence; figures on a stats slide must come from the typed content or cited ideas; the AI's result passes the app's contracts; added slides carry an "added by the presenter" mark and the limits slide says that content was not checked against the source. The part cap is 12 after editing; the AI's first draft of a deck stays at 6.
- AC-S7 Existing behaviour stays: hide/show, delete, duplicate, move, layout change, text edit, undo/redo, share, export and the Jobs view keep working. `cargo test` and `cargo test --features test-fixtures` in `engine/` pass; the Playwright suite fails only on the 18 known loopback errors (E-01) recorded at the base commit, plus nothing new. DESIGN.md describes the new controls.

## Tasks
| Task | Outcome | ACs | Owner | Status |
| --- | --- | --- | --- | --- |
| T1 | Title removal, block removal, deck look | AC-S1, AC-S2, AC-S3 | builder (Opus, Tier 2) | done (accepted by the lead at b922d3f) |
| T2 | Insert bars, blank templates, AI insertion job | AC-S4, AC-S5, AC-S6 | same builder | done (accepted by the lead at 18a7744) |
| T3 | Lead review, owner check, release | AC-S7 | lead | done; owner OK recorded 2026-12-09 |

## Verification summary (reviewed candidate 18a7744c6e20f4b40ccf98d16309bb0f51002b3d)
Base: 147f29f (master). Author: builder (Opus). Reviewer: the lead (a separate session from the builder). The release commit that adds this section changes documentation only; the code is the reviewed candidate.

| Check | Result |
| --- | --- |
| `cargo test` in `engine/` | 125 passed (base: 102) |
| `cargo test --features test-fixtures` in `engine/` | 147 passed (base: 124) |
| Playwright suite | 70 passed, 18 failed. The 18 failures have the same names as the base run (E-01, AdGuard blocks loopback); none is new. Base: 65 passed. |
| Installer package | built, 29.5 MB |
| Installer smoke | 27 passed, 0 failed |
| `verify-child-stdin` | PASS |
| `verify-lifecycle` | close PASS, kill PASS, alone PASS, overall PASS; no process left behind |
| Mutation spot check | removing the place rule in `check_point` made 4 tests fail; reverted, tree clean |
| Owner check | five screenshots and a click path walked by the lead; the owner replied "OK, release" on 2026-12-09 |

Not verified: slides written by a real Codex or Claude model (every test uses the fixture provider), real touch devices, the Look dialog with customised looks, and the placeholder colour in every look (only the default looks were inspected).

Owner notes: placeholder text uses the look's warning colours and can look brown or orange in some looks. The notice toast covers the edit status line for about 12 seconds. On narrow windows the Stop button of a running add job sits in the page header. Every saved `lecture.json` now writes `"title_hidden": false` on each slide. The slide toolbar is now one sideways-scrolling row on phone width, which also affects master's older buttons there.

Deployment: none. Distill is a desktop app and the installer is built locally and not published. Migration: none (no database schema change).
