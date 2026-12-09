# Change: no flash on slide edits, and a grip to reorder in the slide rail (slide-rail-move)

Base: master 91a916e. Lane: STANDARD, risk LOW to MEDIUM (reader frame loading, edit mode only).
Authority: the owner asked for both items in chat on 2026-12-09.

## Goal
1. Move up, Move down, Undo and Redo (and the other structure edits that share the same path) must not flash the whole page. Today `editReload()` in `ui/app.js` sets `#reader-frame` to a new `src`, so the old page is dropped, a blank frame shows, then the new page loads and draws its rail.
2. Each content slide in the slide rail (thumbnails) shows a grip. The owner presses on the grip and drags the slide to a new place in the rail to re-order it.

## Non-goals
- No change to the server, the records, the edit history or the structure ops. `move` already exists and already enforces the 1 to 12 slides per part rule.
- No touch drag (HTML5 drag and drop does not fire from touch). The Move up and Move down buttons stay the touch way. Say this in the record; do not build a touch drag.
- No change to the Look change, the AI add job follow, or the export flows, except where they share the loading path and must keep working.

## Decisions (defaults, owner can change)
- RM-D1: the fix keeps the old page visible until the new page is ready and then swaps. It does not patch the page in place. The builder chooses the exact mechanism (for example a second frame loaded off screen, swapped when the new page reports it is ready) and records it. It must work with the strict CSP and the sandboxed frame, and every place that reads `#reader-frame` (message source check, focus, full screen, tests) must keep working through the swap.
- RM-D2: a slide in the rail can be dragged only by its grip. Pressing the thumbnail itself still opens that slide and never starts a drag. The grip is a real control: keyboard focusable, named for screen readers ("Drag to move slide N"), with Alt+Up and Alt+Down on the focused grip as the keyboard way to move it (same `move` op as the buttons). The grip shows on hover and focus on desktop and is always visible on a narrow window where the rail is shown. Learning Atlas look (DESIGN.md), light and dark.
- RM-D3: the drop rules stay as they are now (upper or lower half of another slide, or a part divider makes it the part's first slide, same place does nothing, the server refuses an invalid move and the owner sees its message).
- RM-D4: after a move the new page opens at the moved slide (`#at-P.S` as today) and the rail shows it as the current slide.
- RM-D5 (builder, T1): the swap mechanism. `editReload()` calls `swapFrame()` in `ui/app.js`: it clones the reader frame (same sandbox, allow and referrer attributes), gives the clone the new address and puts it just after the old frame. The old frame loses the `reader-frame` id and takes the `frame-leaving` class, which lays it over the new frame (`.frame-wrap` is now `position:relative`, and the frame rules moved from `#reader-frame` to `.frame-wrap iframe`). When the new frame fires `load` (the edit page builds its rail and opens at `#at-P.S` before that), `frameLoaded()` removes every frame that is not `#reader-frame`, focuses the new one and sends it the adding state. The id moves at once, so every reader of `#reader-frame` (the message source check in `app.js` and `theme.js`, focus, full screen, `tellFrame`, tests) sees only the new frame, and the old page, still on screen, cannot change the edit state. A second edit before the swap ends reloads the new frame and keeps the old one on screen. The old frame is not made `inert`: inert would also take it out of hit testing, and it is gone a moment later; anything typed there in that moment is dropped. Entering and leaving edit mode, Look change and opening a page still set the frame address directly (not in this change's goal).
- RM-D6 (builder, T2): the grip. A `button.rail-grip` sits in each content slide's rail item, after the thumbnail button (buttons do not nest), under the slide number. Only the grip is `draggable`; `dragstart` from anything else in the rail is cancelled, so pressing or dragging the thumbnail never moves a slide. The drag image is the whole rail item. "Always visible on a narrow window" is read as a rail (the frame's own width) of at most 1024px, or a screen with no hover; the rail itself hides at 760px and below. Alt+Up and Alt+Down use the same `moveBy()` as Move up and Move down, do nothing at the deck's first and last place, and do nothing while the AI adds slides. After a keyboard move the new page opens at the moved slide (RM-D4) and keyboard focus goes to the reader frame, not back to the grip.
- Touch drag is not built (non-goal): HTML5 drag and drop does not fire from touch, so on a touch screen Move up and Move down are the way to move a slide. DESIGN.md says so.

## Acceptance criteria
- AC-R1 No flash: for Move up, Move down, Undo and Redo, a test proves the page the owner sees is never a blank or loading page between the old deck and the new deck (for example the old frame stays attached and visible until the new one reports ready, and only one visible frame exists at the end). The slide order and the current slide after the edit are correct. A failed edit (server refuses) leaves the old page in place and shows the error as today.
- AC-R2 No stale frame: after any number of swaps there is exactly one reader frame; an old frame cannot post a message that changes the state; fullscreen, focus, Look change, entering and leaving edit mode, and the AI add job follow keep working.
- AC-R3 Grip: each content slide's rail item has a grip control as RM-D2 describes; the title, divider and summary-type frames have none. Dragging from the grip onto another slide or a part divider moves the slide (test with the real drag events in the browser test). Clicking or dragging the thumbnail body does not start a drag.
- AC-R4 Keyboard: Alt+Up and Alt+Down on the grip move the slide; at the first and last place nothing happens and no error shows.
- AC-R5 Existing behaviour stays: all structure edits, the slide editor and the Jobs view keep working. `cargo test` and `cargo test --features test-fixtures` in `engine/` pass, and the Playwright suite fails only on the 18 known loopback errors (E-01) recorded for the base, plus nothing new. DESIGN.md describes the grip.

## Tasks
| Task | Outcome | ACs | Owner | Status |
| --- | --- | --- | --- | --- |
| T1 | Swap without a flash (RM-D1) | AC-R1, AC-R2 | builder | open |
| T2 | Rail grip, drag and keyboard move (RM-D2 to RM-D4) | AC-R3, AC-R4 | same builder | open |
| T3 | Lead review, owner check, release | AC-R5 | lead | open |
