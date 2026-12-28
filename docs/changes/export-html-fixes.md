# Change: fixes for the exported HTML file

Branch `claude/export-html-fixes`, worktree `D:\Working\distill-worktrees\export-html-fixes`, base `38b7201`.
Source of approval: owner request of 2026-12-28 to fix all six findings of the design critique of the exported
HTML file.

## How

A new layer, `engine/assets/reader/saved-file.js` and `saved-file.css`, is added to a file when the engine exports
it (`renderer::for_export`). So it reaches pieces made before this change too. The saved page in the library, the
view inside the app, the PDF and picture export, and the deck golden hashes do not change.

## Acceptance

- AC1 A study page file says above its title that it is an AI summary made with Distill, and names its source. A
  video source is a link. Nothing is invented: no author or year that the piece does not hold.
- AC2 The box of caveats under the overview always has a heading. A release copy gets a neutral one ("Lưu ý khi
  đọc" / "A note on the overview"). New pieces: the AI step that reviews the overview is told to write each note about
  what the source says, never about the wording of the page. Not tried with a real AI (it costs a paid call).
- AC3 "In / PDF" offers two choices: a summary (the reading level on screen, without the appendix and the source)
  and the full print (as before).
- AC4 After a click that jumps to a source passage, the browser's Back returns to the place, and the file stays open.
- AC5 A presented deck shows its bars when the mouse is near the top or bottom edge, not on each movement. Keyboard
  focus and touch still show them.
- AC6 A deck on a phone shows a chart at full width, and a phone held sideways presents the deck.

Not in scope: small citation numbers, the dark start with a light system setting, older slide cut-off.

## Evidence (2026-12-28)

- RED: `tests_app/browser/saved-file.spec.js`, 5 of 5 failed before the fix, each for the expected reason. After the fix: 5 passed.
- Back on a long page: the first fix passed the spec but failed on a real paper (the browser restored the far position).
  Fixed by setting `scrollRestoration` before the history entries. The spec now uses a low window, so the jump is instant.
- Engine: `cargo test --features test-fixtures` and `cargo test`, with `DISTILL_PDFIUM` set: exit 0 for both.
- Browser tests, all: 669 passed, 6 failed, 1 skipped. The 6 were run again; 4 still failed
  (`document-digest.spec.js:225`, `document-return.spec.js:35`, `slide-move` "figures",
  `slide-rail-move.spec.js:117`). The same 4 fail on `38b7201`, without this change.
- Two pinned values moved because of the one new sentence in the instruction of the headline review (AC2). With the old
  sentence they came out unchanged.
- Three real exported papers, print pages (A4), summary / full: 12 / 75, 12 / 64, 8 / 27.

## Limits

- Pieces made before this change get the heading over the caveat, but keep the words of the caveat that were saved.
- The new sentence for the AI is not tried with a real AI.
- Not tried on a real phone, a projector, Safari or Firefox.
- Forward after Back keeps the place; it does not jump again.
