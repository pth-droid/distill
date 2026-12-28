# Change: back-and-forth reading (task brief, not a spec)

Status: STEP 1 BUILT, NOT YET RUN (2026-12-25). The owner asked to build it and to test everything once at the end.
Everything under "Proposed" is still a proposal, except step 1 below.

## Step 1 as built (2026-12-25)

Shortcuts, all changeable in Settings > Keyboard (defaults): Alt+Backspace back to the place; Alt+Down / Alt+Up next / previous section (the heading takes the focus; no place is kept); Alt+F go to the search of the full text. Not done: change of reading level (needs the place kept first), open/close the original page.


One small button, "← Quay lại" / "← Back" ; the key (Alt+Backspace by default) shows beside it only when the mouse is over the button or it has the keyboard focus, never on a phone, fixed at the bottom of the
window. Owner's decision (2026-12-26): it shows only after a link in the text that jumps away from the sentence being read ("Xem trong tài liệu gốc",
a hit of the search of the full text), not after moving along the route (its links, the arrow keys, Alt+Down/Up, Alt+F). Before such a jump the page
keeps the thing at the reading line (a node) and its height on the screen. The last 5 places are kept. The button brings the same thing to the same height, opens the boxes around it, and puts the
focus there. It goes away when the person scrolls back by hand. Hotkey Alt+Backspace (the owner chose it; Alt+Left is the browser's "leave the page", and a single letter would act while typing): heard in the page, and forwarded by `ui/keys.js` when the focus is in the app window. The owner can change it in Settings > Keyboard (`ui/keys.js`; kept in the browser of the app with `localStorage`, told to the page by `postMessage`; it needs Alt, Ctrl or the Windows key, or an F key, and a short list of keys of Windows and the browser is refused). A saved file outside the app keeps Alt+Backspace. The button stays for touch and for people who do not know the key. No history across closing the piece, and not yet: change of
level, the panel of an idea (it has its own "← Về"), "Xem trang gốc". Code: `reader-route.js` ("Back to the place"), `reader-document.js`
(`jumpSource`), `reader-route.css`. Test: `tests_app/browser/document-back.spec.js`. Only new or redrawn pages get it.
Not run: the engine builds on Windows only, so the browser test must run on the owner's machine.

## Request (owner, 2026-12-25, verbatim)

"Công việc tiếp theo sẽ là nghiên cứu cơ chế back and forth reading vì khi navigate giữa các đoạn chi tiết lẫn đoạn đọc skimming thì cần phải nhớ các vị trí người đang đọc để trải nghiệm đọc được liền mạch, không bị đứt dòng suy nghĩ. Có lẽ thậm chí cần hotkey."

In plain words: a person leaves the place they are reading, to go deeper, to check the author's words or to look at another section. They must be able to come back to exactly that place, without searching and without losing the thought. Hotkeys may be needed.

## What exists today

Read from the code on 2026-12-25 (after `paper-profile`). Not measured in a running app.

| Move that leaves a place | Way back today | Source (`engine/assets/reader/` unless said) |
| --- | --- | --- |
| Change the level (skim, main points, detail) | the stop being read stays; if it becomes too short, its top is shown. The sentence is not kept | `reader-digest.js`, `setLevel` |
| Another stop: route, thin bar, arrow keys in the route | none | `reader-route.js`, `go`, `openText` |
| An idea opened in the panel below | "← Về <stop>" returns to the button that opened it | `reader-document.js`, `openPanel`, `resetFocus` |
| A mark of a chart to its idea | "← Về hình" | `reader-digest.js`, `openInStop` |
| A passage in the full text ("jump to source") | no return control found | `reader-document.js`, `jumpSource` |
| "Xem trang gốc" (the PDF page in a panel beside) | Close or Escape returns the focus to the button. Whether the scroll place holds when the reading column gets narrower: not checked | `reader-original.js`, `ui/original.js` |
| Close the piece and open it again | "Đọc tiếp ở <stop>" and the level; the stop only, about one second can be lost on a sudden close | `reader-route.js`, `offer`; `engine/src/last_stop.rs`; `ui/page-edit.js` |

Keys today, for reading pages: Escape closes the narrow route menu, a term and the original panel; arrow up and down move between stops only when the focus is in the route. `ui/app.js` uses `f` for slide decks. No key goes back to a reading place.

## Limits the design must respect

- In the app the page runs in a sandbox and can keep nothing. It talks to the app by `postMessage`; the app keeps `last_stop` and `reading_level` with the piece. A saved HTML file uses the browser's storage.
- A saved page holds the CSS and JavaScript of the day it was made. A change to `reader-*.js` reaches only new pages (or pages drawn again). `reader-original.*` is the exception: the engine adds it when it serves the page.
- Keys pressed in the app window and keys pressed inside the page are heard by different documents. A hotkey needs both.
- Phones and narrow screens have no keyboard: each hotkey needs a visible control.
- While a person edits the page, single-letter keys must not act.
- Screen readers: today each return moves the focus to the place. Keep that.

## Questions the next agent answers, then asks the owner to decide

1. Which pages: only documents with stops, or every reading page? Slides and video pieces are out of scope unless the owner says otherwise.
2. One step back, or a short history like a browser? Proposed: a short history, with one visible control "← Về chỗ đang đọc".
3. What is "the place"? Proposed: the stop, the item inside it and its height on the screen, not a pixel number (the page changes height when boxes open).
4. Which keys? Check first what the app window and the Windows web view already use (for example Alt+Left can mean "leave the page").
5. Must the return place survive closing the piece?

## Proposed way to work

1. Look at how readers of long texts solve this (return after a footnote, "back to where you were" in e-readers).
2. Walk the moves in the table in a real browser and note where the place is lost.
3. Write a short spec with one recommendation and an HTML preview. The owner prefers to see the advice first and to say "chốt" before the build.
4. Build with tests in `tests_app/browser/document-*.spec.js` and `original-page.spec.js`.

Acceptance, proposed and not approved: after any move in the table, one action brings the same sentence back to the same height on the screen, with the same boxes open, by mouse, touch and keyboard; the saved piece does not change.

Background: `docs/changes/paper-profile.md` (the digest page and its record).

## Golden hashes, 2026-12-26

Four engine tests were red on master after the transcript panel (commit 784be4f, `reader.js` and `reader.css`). The cause is the same for all four: the reader script and style are part of every study page, and that commit changed them. With the two files of the commit before it, all four tests pass, so nothing else moved. The change is intended (the transcript panel is part of the page), so the golden values were measured again; the back-and-forth reading files (`reader-route.js`, `reader-route.css`, `reader-document.js`) are only part of document pages and were not the cause.

- `release_copy_tests`: "a page and a deck that are not a release copy have the bytes of before". The study-page hash of both languages moved; the deck hashes did not. New values taken from the test.
- `screen_wiring`: "a job without the screen step leaves what it left before the wiring". Only the `page.html` line of `screen_wiring_base.txt` moved, in both sections. Every other line of the path is the same.
- `pipeline`: "a source without a screen track runs exactly as before". Only the `page.html` line of the digest moved, so `BASELINE_DIGEST_PAGE` was measured again. The lecture digest did not change.
- `pipeline`: "a document has the words of a document everywhere". The transcript code in `reader.js` groups fragments by `speaker` (`cur.speaker`, `g.speaker`, `start:s.start,speaker:s.speaker`). It is program text of a script that a document page also carries and never shows. It joins `s.speaker` and the other names that the test already leaves out.

## Shortcuts on transcript pages and old pages (2026-12-28)

The owner reported that the shortcuts did not work (on a page joined from subtitle files). Cause: only pages made from a document had them
(`reader-route.js`), and a saved page keeps the script of the day it was made. Now the app's reader adds `reader-keys.js` and
`reader-keys.css` when it shows a page that has no shortcuts of its own (`renderer::for_reading`): pages from subtitles, video, audio,
joined files, and every page saved before the shortcuts. The saved file does not change and nothing is made again (no AI use). On these
pages: Alt+Down/Up go to the next or previous section (overview, views, chapters, transcript); Alt+F goes to the search of the transcript;
a link or button that lands on a passage (a time mark, "Show in transcript") shows "Back", also on Alt+Backspace. A saved HTML file opened
outside the app does not get them. Also: Alt+Up/Down now work from a text box.

## History of places, back and forward (2026-12-28)

The owner asked for an audit of the Alt and arrow keys after several presses, and for a real back and forth, not one step only.
Found on master (548e534), in a browser:
- Alt+Down / Alt+Up, Alt+F and the route kept no place, so "Back" could only undo a jump by a link; there was no way forward.
- On a transcript page, Alt+Down after scrolling by the keyboard started from the section of the last key press, not from the page.
- On a document page the first Alt+Down from the top passed over the first stop.
- A citation that keeps the text in place left an empty step: the first "Back" did nothing.

Now `reader-keys.js` is added to every reading page the app shows (`renderer::with_reading_keys`), pages saved before included, and
takes the keys before a page's own script does. Every jump (a click that moves the page, Alt+Down/Up, Alt+F) keeps the place it
left, up to 50. Alt+Left or Alt+Backspace goes back one step, Alt+Right goes forward again, a new jump drops the way forward.
A place where the person already stands is passed over, so no press does nothing while there are steps left. Alt+Left and Alt+Right
never leave the piece while it is read (before, they were the browser's back and forward). Jumps by key are instant, so each press
is one step. The buttons "← Back" and "Forward →" still come only with a jump by a link in the text (the owner's choice of
2026-12-26). A saved HTML file opened outside the app is unchanged. Test: `tests_app/browser/reading-history.spec.js`.
