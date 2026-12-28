# Change: slide-face-notes

## Goal
In a lecture deck, the long review notes stood on the two closing slides, where the audience reads them. They are now
in the presenter notes. Moved, never deleted (PRODUCT.md principle 1: uncertainty is not hidden).

## Behaviour
- Summary slide: title, conclusion, takeaways and status badge stay. The caveats of the conclusion are all in its
  presenter notes under "Lưu ý" / "Caveats", before the source quotations. With caveats, one muted line stands under the
  conclusion: "This conclusion has caveats; see the presenter notes."
- Limits slide: every limitation (not only the first five) is in its presenter notes under "Giới hạn" / "Limitations".
  The slide shows one sentence without their number (a deck from a real run holds 121) between two rules, then the source link, the line about AI explanations
  and, when it applies, the line about added slides. With no limitations the slide reads as before.
- Print, PDF and PNG pictures have no notes. There the words that point at the notes are left out (`.to-notes`); the
  slide still says that there are caveats, or points to keep in mind. The notes are not added to those outputs, so their
  text is not in them.
- The size budget of the summary slide (`deck::RECAP_BUDGET`) counts the one line in place of the list of caveats.
- The export dialog says that other notes stay in the presenter notes, which PDF and PNG do not have.
- Stored records do not change. A release copy drops only what it dropped before.
- A saved deck is served as saved (`note_labels::redrawn` draws it again only when a review note shows an internal id),
  so an older deck changes at its next draw (a saved edit, a new slide look, a release copy). Not extended: telling an
  old page apart would need a second test on the saved HTML, and a redraw also brings every later change of the drawing.
- The cut fixture (`recap-cut`) now has a conclusion longer than the schema allows: without the caveats on the slide, a
  conclusion within the limit fits.

## Evidence
Run on Linux. The engine does not compile there as it is (Windows-only lines in `downloader.rs` and
`video/draw/live.rs`), so the runs used a throwaway copy with those lines stubbed and `ui/theme.js` in CRLF, as a
Windows checkout has it. The same copy of the base commit gives the same failures.

- `cargo test --features test-fixtures`: `1318 passed; 33 failed; 60 ignored`; base `1315 passed; 33 failed`, the same
  33 by name. `cargo test`: `1285 passed; 33 failed; 56 ignored`; base `1282 passed; 33 failed`, the same 33. In both, a
  further test binary reports `0 passed; 1 failed`, on base too.
- The new tests failed first on the old code (5), and the caveats and limitations checks of the browser specs.
- Browser suite: `646 passed`, `42 failed`, `4 skipped`, run before the last change of the recap markup. The 42 spec
  files run on base gave `42 failed`; three names differed, and a rerun of their files with the final code, with
  `review-notes.spec.js` and `slide-overflow.spec.js`, gave `51 passed`, `1 failed` (also on base), `2 skipped`.
- After the review fixes (no large count, the dialog sentence): the Rust tests of `renderer`, `deck`, `release_copy`,
  `note_labels`, `slide_export` and the lecture digest gave `139 passed; 2 failed; 5 ignored` (both failures also on
  base); `review-notes`, `slide-overflow` and `release-copy` specs gave `32 passed`, `2 skipped`.
- PDF and PNG of a 28-slide fixture deck with the app's export code and Chrome for Testing 159 (run as root, so with
  `--no-sandbox` added): one slide and the pictures are right. The PDF of the whole deck has 1 page instead of 28, on
  this branch and on base. With `history.replaceState` taken out of the deck script it has 28, so this Chrome seems to
  move `:target` on it, and the export style then shows only that slide. Not changed here.
- After the count left the limits slide: the Rust tests of `renderer`, `deck`, `release_copy`, `note_labels` and the
  lecture digest gave `134 passed; 0 failed; 1 ignored`; `review-notes` and `slide-overflow` specs gave `25 passed`,
  `1 skipped`.

## Not verified
- On Windows: the engine tests, the page hashes and the browser suite.
- PDF and PNG export through Edge or Chrome on Windows (including the 1-page PDF above), and a real browser print.
- Firefox and Safari.
- A deck from a real live run.
