# Change: front-summary

## Goal
A deck was built to teach a source chapter by chapter, so the answer came last. A presenter with a few minutes, or an
audience that wants the point first, had no short version. New decks now open with one, and the chapters follow as the
detail.

## Behaviour
- Order of a new deck: title, central question, front summary (3 to 5 slides: the answer, then the key ideas with their
  evidence), "The details" (the agenda, with a presenter note that a short talk may stop there), the chapters as before,
  three takeaways, limits and source. There is no objectives slide; the plan still stores the objectives.
- The front summary is the first part of the saved plan with the reserved `chapter_id` `summary`. It holds ordinary
  slides, so editing, Ask AI, pictures, moving, undo and release copies work on it with no code of their own. Only the
  first part can have that id. It has no section slide and no part number, and no figure or video frame is placed in it.
- One extra AI request writes it (`Pipeline::lecture_summary`) from the overview ideas and the key ideas of the chapters,
  under the contract of every lecture slide: cited ideas only, and figures only as the cited ideas state them. It is
  saved as its own stage, so a retried job does not ask again.
- An answer that breaks the rules three times is dropped, the progress line says so, and the deck is made without the
  short version. A sign-in, limit or cancel error stops the job as before.
- A deck with fewer than 8 slides on its chapters gets no front summary, and is drawn as before.
- The closing slide of such a deck shows only the takeaways; the conclusion moves to its presenter notes, with its
  caveats. The status badge and the line that the conclusion has caveats stay on the slide.
- The slides of a document's own overview (its abstract, chapter "Tổng quan" / "Overview") are left out of a deck with a
  front summary: both tell the whole story in short. They do not count towards the 8 slides.
- The question slide of such a deck has no "This talk answers" line: the next slide answers it.
- On the front summary a figure with a long unit ("65 triệu tấn") or a bounding word ("gần 2/3") is still drawn big, in
  the two variants with room, and the word stands with the figure, so a rounded figure is never shown as exact.
- Export (PDF and PNG) offers "The short version" when the open deck has one: the slides up to its last one, and the
  slide with the limits and the source, so the file still says where it comes from and that AI can be wrong. The page carries its last slide in
  `data-summary` on `#deck`; the deck tells the app, and the server reads it from the page it exports.
- The foot line of every slide no longer cuts the marks of Vietnamese capitals.
- Whole-deck PDF: the rule that shows one slide alone went by `:target`, and the deck's script writes the slide in view
  into the address. A browser that takes that as the target printed one page (seen with Chrome for Testing 159). The rule
  is now in the page only when one slide is exported.
- A saved deck has no such part, so its pages are drawn with the same markup as before; only the deck scripts differ.

## Evidence
Run on Linux in a throwaway copy with the Windows-only lines stubbed, and on Windows 11 in a separate worktree.

- Windows, before the last change of the size of the bounding words: `cargo test --features test-fixtures`
  `1449 passed; 0 failed; 69 ignored`; the browser specs `front-summary`, `slide-overflow`, `layouts` and `slide-editor`
  `56 passed`. One commit earlier the whole browser suite gave `698 passed`, `3 failed`, `1 skipped`: one of the three
  also fails on `master`, the other two passed when run again.
- Linux: `1327 passed; 33 failed`, the same 33 by name as on the base commit.
- Deck pages of the golden test were byte for byte the same with this renderer and the old deck scripts and styles; the
  hashes were pinned again for the changed scripts and styles.
- `the_pdf_has_a_page_for_each_slide_asked_for` (ignored by default, needs a browser): passed with Edge on Windows and
  with Chrome for Testing 159 on Linux, for the whole deck, the short version and one slide.
- `lecture_live` (ignored by default, uses a signed-in subscription) wrote real decks three times from saved pieces: a
  20-minute video in Vietnamese, 3 requests and about 75 s; a research paper, 4 requests and about 100 s. Both got a
  front summary. A short video had fewer than 8 slides and got none, as meant. In the last run every figure and
  bounding word on the summary slides was found in the cited ideas.
- A design critique of the real decks led to: terms and the basis of figures on the slide, long units and bounding words
  drawn big, the abstract left out, the limits slide in the short export, and the foot line that cut Vietnamese marks.

## Not verified
- A real talk, a real projector, a screen reader, Firefox and Safari.
- Decks written by Codex or an API provider.

## Known limits
- The status badge is for the whole slide; it does not say which line is uncertain.
- The short export shows the cover of the whole deck, with its length and number of parts.
- The AI can still leave out what a comparison is with, or the date of a figure; the editor can add it.
