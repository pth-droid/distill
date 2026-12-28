# reader-design-fixes

Fixes from a design critique of the interactive page as the app shows it (score 22 of 40). The owner asked for findings 1 to 5 and the small items, for Back and reload also in slide decks, and not for finding 6 (size of the citation numbers).

## Expected behavior

- AC-1. Each screen of the app is a step of the browser history, and the address names the open piece (`#reader/<id>`). Back and Forward move between screens. A reload opens the same page or deck; a deck opens at the slide in view (kept for the tab). An address of a piece that is gone shows the Library. The unsaved-changes question stays.
- AC-2. The search of a page needs no accents. Above the page's own list it shows the hits in the page's own words (questions, answers, ideas), and the passages that the page's list misses for their accents. The page's own list, its buttons and its **Back** stay as they are.
- AC-3. In the app, the page has no second header, its title is smaller, and the long conclusion is closed when the first stop asks and answers the question. Notes and limits stay in view.
- AC-4. In a window of at most 560 px high (a zoomed or small one), an open piece has one row (back, title, **More**); the rail is hidden, and **More** also holds the light and dark switch.
- AC-5. A jump from a hit keeps the query and the list, and **Search results** goes back to the hit. After a jump from a result of the page's own list, what was typed comes back when the search field is in view again.
- AC-6. Small items: the lines of the drawing end on their boxes and a relation lights its two boxes; long text lines are at most about 72 characters; the page's own light and dark switch is gone.

Non-goals: citation number size; the language of the app (English) beside a Vietnamese page; the saved and exported file.

## How

- `ui/app.js`: `keepAddress` adds history steps, `followAddress` reads the address. A new piece gets a new frame, and the same piece drawn another way goes there with `location.replace`, because an address set on a frame is a history step of its own.
- `engine/assets/reader/reader-app.js` and `.css`, added by `renderer::for_reading` to a page when the app shows it. Pages made before get them; export and golden files do not change.
- `ui/index.html`, `ui/app.css`: the small-window layout.

## Limits

- Tested in a headless browser, not in the installed desktop window.
- The conclusion's citations are inside the closed conclusion.
- On a page with a long note at the top, the short answer is below the note; at 1280x720 one of four real papers needs a small scroll to reach it.
- A screen reached by Back is read from the Library again; the place inside a page comes from the reading-place memory that was there before.

## Evidence (commit 378c091)

- RED first: the 7 tests of `tests_app/browser/reader-app.spec.js` failed before the change, each on its own fault.
- `cargo test --features test-fixtures`: 1434 passed, 0 failed.
- Browser tests, with the PDF reader set: 669 passed, 8 failed, 1 skipped. The 8 also fail on master `38b7201` on the same computer: `document-digest.spec.js:225`, `slide-rail-move.spec.js:117` and six of `slide-move.spec.js` "a safe result at 1280x720".
- Looked at on copies of four real papers, in a headless browser: the top, the search, a jump, the drawing lines, a 640x400 window.
