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
