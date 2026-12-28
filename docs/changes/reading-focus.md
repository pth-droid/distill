# reading-focus: reading a piece without distraction

Approved by the owner: notes of a text move to the margin, shown on pointing or kept shown; the words of the original look
different from the words Distill wrote; fewer repeated labels; designed for a computer screen first.

## Behavior

- AC1: where a text stands and its quote button wait in the margin. They show when the pointer is on the text, when the
  keyboard is in it, and while its quotes are open.
- AC2: a choice at the top of the notes column (under the reading level in a narrow window) keeps them shown. The app keeps the choice for the next piece.
- AC3: the words of the original (quotes, context, source passages) have their own colour and letter. A line says which is
  which, so colour is not the only sign.
- AC4: a claim of the study itself carries no label. A claim of another kind keeps its label, always shown.
- AC5: a narrow window puts the notes under the text. A touch screen and a printed page show them.
- AC7: the quotes of one text open in the right column in the place of the notes, and nothing else moves. The cross, Escape
  or reading on closes them and the notes come back. A narrow window opens them under the text.
- AC8: with a right column, the main column holds only what Distill wrote. The original text of a section opens in the right
  column from a button beside the title of the section, from a citation and from a quote. The text being read stays in place.
- AC6: the exported file reads the same way. The saved page does not change.

## How

`engine/assets/reader/reader-focus.js` and `.css`, added by the engine when a page is shown in the app or exported
(`renderer::for_reading`, `renderer::for_export`). `ui/app.js` keeps the choice. Pieces made before get it too.

## Limits

- Ideas that repeat each other come from how a piece is made. This change does not remove them.
- The small citation numbers are unchanged.
- Decks are unchanged.

## Evidence

Of the first version; the runs for the right column are in its pull request.

- The new tests in `tests_app/browser/reading-focus.spec.js` failed before the change (6 of 7) and pass with it (8 of 8).
- Engine tests: 1437 passed, 0 failed.
- Whole browser suite: 682 passed, 8 failed, 1 skipped. Seven of the failures also happen on the main branch
  (`document-digest.spec.js:225`, `slide-rail-move.spec.js:117`, five cases of `slide-move.spec.js` at 1280x720). The
  eighth (`summary-video-piece.spec.js:299`) passed 3 of 3 when run alone.
- Four science papers at 900 to 1920 px wide, notes kept shown: no note outside the window, no sideways scroll, no note on
  another after the three-line cut.
- Not checked: the window of the installed app, a touch screen, Safari.
