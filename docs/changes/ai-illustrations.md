# Change: ai-illustrations (spec, revision 4: APPROVED 2026-12-10; "Ảnh minh họa" is built first)

Status: decisions I1 to I8 were APPROVED by the owner on 2026-12-09 ("Chốt I1-I8"). Revision 3 (2026-12-10) is written after `video-analysis` was released (`5fdfefe`) and after the slide editor was read. It adds decisions I9 to I14. Nothing is built. The owner asked for this spec on 2026-12-10 ("viết spec số 6 tôi duyệt").

## Goal
A user can add pictures made by an image model to a lecture deck. The user decides: off or on when the piece is created, and later, in the slide editor, one slide or one object at a time. Pictures drawn from checked data (figures, charts, screen frames) stay as they are.

## What exists today (read from the code at `5fdfefe`)
- **No image generation anywhere**: no call, no provider setting, no price. Provider connections are text only (`openai`, `anthropic`, `gemini` protocols); picture INPUT exists for reading frames, not picture output.
- **A deck can now show a raster picture**: `video-analysis` stores JPEG frames with a piece (`jobs\<job>\screen\<id>.jpg`, at most 1280x720, 512 KiB each) and embeds them as `data:image/jpeg;base64` in the page and deck. Export HTML, PDF/PNG export, the phone copy and the share link carry them with no extra work, and deleting a piece deletes its folder. The page policy allows `img-src data:` only.
- **The engine has no image decoder and no resizer.** It checks a JPEG by its markers. A PNG or WebP from an image model is refused by today's checks.
- **The slide editor edits text only.** An editable thing is a text field with a path (`parts.P.slides.S.title`, `…points.N`, `…columns.C.heading`, `…entries.N.text`). There is no picture object, no picture field and no picture operation.
- **The saved slide format refuses any new key.** `lecture.json` slides hold `layout, title, points, columns, entries, unit_ids, notes, hidden, title_hidden`; a new key is rejected on every read. A picture reference needs a format change.
- **No slide layout holds a picture.** The ten layouts are `points, steps, compare, columns, table, timeline, pyramid, funnel, stats, quote`. CSS for picture layouts exists in the look library (`layout-image-text` and others) but nothing produces it. The screen slide of `video-analysis` is a working "text beside a 16:9 picture" pattern.
- **Undo history keeps 20 whole copies of the deck plan.** A picture must be a reference in the plan, not bytes in it.
- **Cost approval exists for two cases** (audio, screen pictures) through one approval route; the screen card is bound to job, provider, model and count, and "do not ask again" is bound to provider, model and address. Per-piece options are frozen in the job when it starts.
- **A look gives colours and a short hint** ("Teaching and explainers"); no function returns one look's resolved colours as data for a request.

## Shape: one separate tool, three callers (unchanged from revision 2)
- Input: what the picture is for (cover, slide, object), the text it must fit, the look (colours and hint), the size and shape, an optional instruction from the user.
- Output: one picture file, with a record of the request, provider, model, time and cost.
- Callers: (1) creation, when the piece's configuration has illustrations on; (2) the slide editor for one slide; (3) the slide editor for one object.
- In the editor the user can read and change the instruction before the call, make the picture again, go back to the picture before, and remove the picture.

## Rules that keep a piece honest
1. Every AI picture carries the visible label "Minh họa do AI tạo" / "AI-made illustration" in page, deck, PDF, PNG and the phone copy.
2. An AI picture never replaces a figure, a chart or a screen frame, and the app never calls the tool in place of one.
3. The request tells the model: no text, no numbers, no recognisable people, no brand marks. The editor tells the user that an image model writes wrong text.
4. No paid call without the user's yes, bound to what the user saw (provider, model, count, price). The rules of the screen-picture card are reused, not copied into a second system.
5. A failed or refused call never breaks a piece: creation completes without the picture; the editor keeps the slide as it was and shows a plain reason.
6. Text from the piece goes to the image provider. Settings says so where the user turns the tool on.
7. The instruction that goes to the image model is built by code from the slide's own text and the look. Text of the source video is data inside it, never an instruction. The answer is a picture only: nothing in the answer is read as text.

## Non-goals
- No automatic picture of data, a process, a device, a map or a formula.
- No redraw of a video frame.
- No editing of a picture by brush or mask. Only: make, make again, go back, remove.
- No pictures on the study page in this change (deck only).

## Decisions already approved (2026-12-09)
| ID | Decision |
| --- | --- |
| I1 | Build after `youtube-metadata`; does not wait for `video-analysis` (now released) |
| I2 | First the tool and the slide editor; creation-time pictures second |
| I3 | Provider not chosen; task I0 compares providers on about ten pictures |
| I4 | Creation makes one cover picture and one per chapter opener; hard cap per piece (default 6) |
| I5 | Objects that can take a picture: the slide's picture place (a new picture layout), a column of `columns`, a side of `compare`. Not: table cells, chart, figure or screen objects, `stats` numbers |
| I6 | Editor: each command shows the estimated cost and needs one click; "do not ask again in this editing session" |
| I7 | Pictures are stored with the piece, scaled to slide size, embedded at render and export; size cap per picture and per piece |
| I8 | A cover made by the app without AI as the default when the tool is off: a small separate change |

## New decisions for the owner (revision 3)
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| I9 | Which image services does the trial I0 compare, and with what budget? | The owner names the accounts they have or accept to open. Budget cap 3 USD in all, about ten pictures per service. I0 first checks, without cost, whether a subscription the owner already has (Codex, Claude Code) can make pictures through its command-line tool | The lead does not know current prices or quality of any image service; choosing now would be a guess. A subscription path, if it exists, costs nothing extra |
| I10 | Picture format and size | Stored as JPEG, 1280x720 or smaller, at most 512 KiB (the limits already used for screen frames). When a service returns PNG or another size, the app converts with FFmpeg, which it already ships | No new dependency; every export path already carries such a JPEG; the page stays small |
| I11 | How much of I5 in the first build? | Step 1: only the slide's picture place (one new layout "picture beside text"). Step 2: a column of `columns` and a side of `compare` | Step 1 needs one new layout and one new slide key. Step 2 changes three existing layouts and their overflow rules; it is a separate risk |
| I12 | How is a picture kept in the deck's saved form? | A slide key `picture` that holds only an id; the file is `jobs\<job>\pictures\<id>.jpg`; a small record beside it (instruction, provider, model, cost, time). The undo history keeps ids, and a picture file is deleted only when no step of the history uses it | The saved format refuses unknown keys today, and the history holds 20 whole copies of the plan: bytes in the plan would multiply the size |
| I13 | Where does the price come from? | An owner-set price per picture for the chosen service and model; without it the card says "không ước tính được chi phí". No built-in price table | Same rule as the screen-picture card; an invented price is worse than none |
| I14 | Per-piece cap on spending in the editor | A cap of pictures made per piece (default 20, counting "make again"), shown in the editor; above it the editor asks again even with "do not ask again" | "Make again" is one click; a cap keeps a session from spending without limit |

## Revision 4 (2026-12-10): two picture styles, the user chooses
Owner, 2026-12-10: "ok đồng ý làm hết đi" (I9 to I14 as recommended), then "tôi nghĩ nên cho 2 phong cách ảnh, user có thể lựa chọn real image hay SVG (cần tìm term low tech friendly hơn)".

Measured on 2026-12-10 (evidence: `.git\agent-workflow-state\ai-illustrations\claude-svg-probe\`):
- Claude Code on the subscription, no tool allowed, drew 3 of 3 illustrations as SVG in 13.5 s, 59.7 s and 20.6 s; 3 to 7 KB each; exact look colours; no text, script, image or outside reference in any of them. One had decoration that looks like placeholder text lines.
- Codex lists an image generation feature, but the one real call failed: "Your workspace is out of credits." No raster picture was made.

| ID | Decision | State |
| --- | --- | --- |
| I15 | Two styles. The user chooses the style in Settings (default), when creating a piece, and for each command in the slide editor | Owner decision |
| I16 | (APPROVED by the owner 2026-12-10: "Dùng Ảnh minh hoạ và Ảnh tả thực") Names shown to the user (no "SVG", no "raster"): **"Ảnh minh họa"** / "Illustration", with the hint "Hình phẳng, đúng màu của bài. Dùng gói thuê bao, không tốn thêm tiền." and **"Ảnh tả thực"** / "Realistic picture", with the hint "Giống ảnh chụp hoặc tranh. Cần một dịch vụ tạo ảnh, có thể tốn tiền." | Approved 2026-12-10 |
| I17 | Build order: the style "Ảnh minh họa" first (services: Claude Code, later Codex, through the subscription tools with the lock-down flags). "Ảnh tả thực" second; until a service is set up, the choice is shown as not available with the reason | Approved 2026-12-10 |
| I9 (changed) | The paid trial is needed only for "Ảnh tả thực". It waits for the owner to name a service or for Codex credits | — |
| I10 (changed) | "Ảnh minh họa" is stored as SVG that passed a strict allow-list in code (shapes, paths, gradients, groups only; no text, script, `foreignObject`, `image`, link, outside reference, style import or event attribute; size cap 256 KiB; fixed `viewBox`) and is shown only through an `img` element as data, never put into the page as markup. "Ảnh tả thực" stays JPEG as in I10 | — |

Added rules:
- A drawing that fails the allow-list is refused whole; the app does not repair it. One automatic second try is allowed, then a plain reason.
- The label "Minh họa do AI tạo" applies to both styles.
- The approval card for "Ảnh minh họa" shows no money and says that the calls count against the subscription's usage limit; a usage-limit answer ends the run cleanly (same rule as subscription picture reading).

Added acceptance criteria:
- AC-I13 The user can choose the style in the three places of I15; the words "SVG", "raster" and "vector" do not appear in the user interface.
- AC-I14 A drawing with any element or attribute outside the allow-list is never stored or shown; a hostile drawing (script, outside link, text) stays inert in page, deck, PDF, PNG and phone copy.
- AC-I15 With no image service set up, "Ảnh tả thực" cannot be chosen and no call is made.

Added to "Not verified": drawings for abstract subjects and for the other five looks; "make again" with a user instruction; whether the page policy needs a change to show an SVG through `img` (today `img-src data:` is allowed).

## Acceptance criteria
- AC-I1 With the tool off, a piece is the same as today, byte for byte, and the tool is not called.
- AC-I2 With the tool on at creation, the piece gets at most the configured number of pictures, only in the places of I4.
- AC-I3 In the slide editor a user makes a picture for one slide (step 1) and for one allowed object (step 2), sees it in the slide and the thumbnail, and it is in the exported deck, PDF, PNG and phone copy.
- AC-I4 The user can change the instruction, make the picture again, go back to the picture before, and remove it. Undo and redo of the editor restore the picture that the step had. The saved deck matches what the editor shows.
- AC-I5 No paid image call happens before the user's yes; the approval names the service, the model, the count and the price, and an answer for a card that changed is refused.
- AC-I6 Every AI picture shows its label in page, deck, PDF, PNG and phone copy.
- AC-I7 A figure, chart or screen object offers no "replace with AI picture" command.
- AC-I8 A failed or refused call leaves a complete piece and an unchanged slide, with a plain reason. A cancel stops the call.
- AC-I9 The deck stays self-contained and under the size caps; a piece made before this change opens and renders unchanged; a slide with a picture passes the existing overflow checks.
- AC-I10 A picture file exists only while the deck or its undo history uses it; deleting the piece deletes every picture.
- AC-I11 Nothing from the answer of the image service except the picture bytes is stored or shown; a picture that is not a valid image of the allowed size after conversion is refused.
- AC-I12 No key and no picture bytes in logs or records.

## Tasks (only after the owner approves revision 3)
| ID | Outcome | Evidence | Size / risk |
| --- | --- | --- | --- |
| I0 | Trial: the services of I9, about ten pictures each from real slide texts of a test deck; cost per picture, time, match with two looks, text and number errors, output format. Read the vendor documents for the request shape. Needs the budget of I9 | A note with the pictures and the numbers; the owner picks the service | small / medium (paid) |
| I1 | Picture support in the deck: slide key `picture`, storage and records (I12), the "picture beside text" layout, label, overflow rules, all export paths, undo history | `cargo test`, Playwright, export tests | medium / medium |
| I2 | The illustration tool: contract, the chosen service connection, conversion (I10), price and approval card (I13), fixture service for tests | `cargo test` with a local mock | medium / high |
| I3 | Slide editor, one slide: instruction, make, make again, go back, remove, cost approval, the cap of I14 | Playwright, screenshots | large / medium |
| I4 | Slide editor, one object (step 2 of I11) | Playwright, screenshots | medium / medium |
| I5 | Creation-time pictures by configuration, with the approval card (I4) | `cargo test`, Playwright | medium / medium |
| I6 | Independent security review, then the owner check on the built app | review record; the built app | — |

Order: I0 first (it fixes the service). I1 and I2 can then run in parallel (separate files); I3 after both; I4 and I5 after I3.

## Not verified
- Price, speed, quality and output format of any image service. The lead's knowledge of these services is not current; I0 reads the vendor documents.
- Whether a subscription command-line tool can make a picture.
- Page and deck size with several embedded pictures; the per-piece byte cap of I7 is fixed after I0.
- FFmpeg conversion quality for a generated picture.

## Record of I1 (2026-12-10, builder Claude Sonnet 5.5)
Task I1 is built on branch `claude/ai-illustrations` (base `5fdfefe`). No model call, no generation, no new dependency, no UI to make a picture. Every engine start used `DISTILL_TEST_FIXTURES=1` and fresh temporary `DISTILL_DATA_DIR` and `DISTILL_CONFIG_DIR`. Pictures in the repository are the three probe drawings (`engine/src/testdata/pictures/`) and JPEGs drawn by code.

**What was built**
- Saved form (I12): optional slide key `picture` (an id only, last key of the slide), layout `picture` if and only if the key is present, 1 to 4 points, no columns or entries (`models.rs`). Files: `jobs/<job>/pictures/<id>.svg` or `<id>.jpg` and the record `<id>.json` (`pictures.rs`). A piece without the key saves the same bytes as before (`renderer_golden.rs`: SHA-256 of 92 pages equal to the base build).
- Checks before storing (`picture_check.rs`): strict SVG allow-list, no `style`, `class`, `href`, `xlink:href` or event attribute, no XML declaration, DOCTYPE, entity, CDATA, processing instruction or text; `viewBox` must be `0 0 1280 720`; caps 256 KiB, 2000 elements, depth 16, 200 references; `url(#id)` only to a gradient, clip path or mask of the same drawing. JPEG: shared reader with `screen_frames` (512 KiB, at most 1280x720).
- Render (`picture_slides.rs`, `picture-slide.css`, `renderer.rs`): an `img` with a `data:` URI, never inline markup; label "Minh họa do AI tạo" or "AI-made illustration" under the picture; the style is added only to a deck that has a picture slide. `READER_POLICY` is not changed. A slide whose file is missing or fails the check is drawn as a plain slide of points.
- Editor (`deck_structure.rs`, `deck_convert.rs`, `deck_edits.rs`, `main.rs`): operations `picture_set` and `picture_clear` through the existing structure route with the same version check; the layout `picture` is in the conversion options, the preview list and the allowed list of `slide_op`; no slide changes into it without a picture; a layout change off a picture slide drops the picture; `write_deck` re-attaches the pictures of the edited plan and prunes the files that neither the plan nor the undo and redo history names (grace 10 minutes for a fresh file).
- Model side: a model answer with the key `picture` or the layout `picture` is refused; no prompt or schema offers it.
- Fixtures: `test_picture_deck.rs`, `test_pages.rs` (`.feasibility/picture-display/`), route `POST /api/_test/picture-piece` (only with `DISTILL_TEST_FIXTURES=1`).

**Evidence (exact lines)**
- `cargo test`: `test result: ok. 551 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 16.31s` (base: 487 passed, 13 ignored).
- `cargo test --features test-fixtures`: `test result: ok. 581 passed; 0 failed; 17 ignored; 0 measured; 0 filtered out; finished in 22.05s` (base: 516 passed, 16 ignored; the new ignored test is the export test).
- Export test (PowerShell, `DISTILL_PICTURE_EXPORT_DIR`): `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 597 filtered out; finished in 4.00s`; the deck PDF has 34 pages; the three picture slides as PNG were viewed, light and dark.
- Playwright `picture-slide.spec.js`: `52 passed (1.5m)`. It covers 7 looks, light and dark, phone copies at 375 and 320, the edit page, the fallback to a plain slide, print, the overflow checks in 7 looks x 5 views x light and dark, the app reader under its sandbox policy, the editor rail and the layout dialog with apply and undo.
- Whole Playwright suite: `9 failed`, `327 passed (11.2m)`. The 9 failures are 8 in `start.spec.js` and 1 in `workspace.spec.js`, the files of the known machine problem (base: 18 failed, 266 passed). The same two files alone: `14 passed (46.8s)`; with the picture spec in front of them: `66 passed (1.5m)`.
- One deliberate change of an old test: the layout dialog lists 11 layouts (was 10) in `slide-editor.spec.js`.

**Decisions taken by the builder**
- Picture slide holds at most 4 points; `picture_set` works only on a slide of points, steps, quote or picture; a figure, chart or screen slide is refused (honesty rule 2).
- A picture file that no plan and no history names is removed at the next save once it is older than 10 minutes.
- No attach of a picture at creation time: a model cannot name one.
- A "remove picture" control was not built; the operation `picture_clear` exists and changing the layout also removes the picture. I3 adds the control.
- A narrow container (up to 640 px) stacks the picture under the points, also for the variant with the picture on the left. A phone copy keeps the two columns, scaled.
- `Fault::code`, `StoreError::code` and `pictures::remove_all` are not used yet; the compiler warns until I2.

**Not verified**
- The PDF pages were not viewed (no PDF renderer on this machine); only the page count and that the deck prints 34 pages.
- Only headless Chromium; no Firefox or Safari.
- Only the three probe drawings and synthetic JPEGs; no drawing made by a real model for other subjects or looks.
- A reference cycle among gradients or masks of one drawing is not detected by the check; the browser handles it inside an `img`.
- The label exists only in Vietnamese and English.

## Record of I2 (2026-12-10, builder Claude Sonnet 5.5)
Task I2 is built on branch `claude/ai-illustrations`, after the lead merged `origin/master` `089b57c` (`e73a3ed`). Style "Ảnh minh họa" only, provider Claude Code only. Codex stays closed (`not_verified`). There is no HTTP route and no editor screen: both are I3. Every engine start used `DISTILL_TEST_FIXTURES=1` and fresh temporary `DISTILL_DATA_DIR` and `DISTILL_CONFIG_DIR`. Nothing third-party is committed; no real drawing is committed.

**Owner points carried from the lead's answers**
- Q1: the "remove picture" control goes to I3 (the operation `picture_clear` exists).
- Q2 (open owner point): a picture slide shows all its points at once. A plain slide of points reveals them one by one. The owner has not decided whether the picture slide should do the same.
- Q3: the 9 Playwright failures of I1 were the settings `null` bug; master fixed it. They do not appear any more.
- Golden re-pin (`a4af8ab`): the `overflow` digest of `renderer_golden.rs` is the one that `origin/master` `089b57c` itself draws (small-fixes shows review notes in words). The merged branch and a copy of master with no picture code gave the same four digests.

**What was built**
- Settings (`main.rs`, `illustration.rs`): `illustration_style` (`illustration` default, `realistic`) and `illustration_provider` (`off` default, or a provider id). Shape is checked first (422); then a choice that cannot work is refused (409): `realistic` while no image service exists, any provider but Claude Code. `GET /api/settings` lists `illustration_styles` (realistic: not available, reason `no_image_service`) and `illustration_providers` (Claude Code when its tool is found or chosen; Codex always, closed, `not_verified`).
- Look colours (`illustration::look_colours`, `colours_of_look`): 12 light tokens from `look_details.json`, replaced by the owner's changes of that look from the `looks` table. Only `#rgb` or `#rrggbb` is taken from either place. `Request::check` refuses any other colour (`bad_colour`), so no words ride in on a colour.
- The words for the model (`illustration::SYSTEM_PROMPT`, `user_message`): one fixed system prompt (one JSON object with one field `svg`; `viewBox 0 0 1280 720`; the element allow-list; the colours of the look only; no text, numbers, people, brand marks, scripts or outside references; text and wish are data). The text of the slide (cut at 1500 characters) and the owner's wish (at most 300, else refused) are put in the user message as JSON strings on lines of their own, so neither can start a new line or change the prompt.
- The call (`providers/cli_picture/illustration.rs`, `cli_picture.rs`): `Provider::cli_illustration_call` is a child of `cli_picture` and uses its process code: the same `CLAUDE_LOCKDOWN` flags, init check, tool-use check, fail-closed on a line that is not JSON, bounded process with its tree stopped, temp folder removed. One text message, no image. Answer: one JSON object (`--json-schema`, one string field), at most 320 KiB, time limit 180 s. `claude_picture_args` and `claude_picture_blocking` now call two shared functions (`claude_stream_args`, `claude_stream_blocking`); their old tests still pass.
- The make (`illustration::illustrate`): checks the request, builds only Claude Code, asks the gate, calls, checks the drawing with `check_svg`, stores with `pictures::store` and a record (`style`, `provider`, `model` as the tool reports it, wish or text, `made_at`, `cost` null). A drawing that the check refuses gets ONE second try with a fixed sentence (chosen by the fault; a `<text>` element gets the sentence about text), then `drawing_refused` with the fault code and a plain reason. Nothing is repaired or stored. A spent limit (`subscription_limit`), sign-in (`authentication`), `timeout`, `cancelled`, `lockdown_failed`, `invalid_output` (not the JSON object) and `answer_too_large` end the make at once, with no second call.
- The gate (`illustration::gate`, pure): `realistic` and any provider but Claude Code are refused whatever else is given (no call). The card shows no money (`estimate: {known: false}`), says the call counts against the usage limits of the subscription, and names the piece, provider, model, address and number of pictures made. A yes counts for that piece, that target and that count, so any make makes the yes old. The tick of the editing session (I6, `session_tick`) counts for one piece and one target and only below the cap. At 20 pictures made (I14) every picture asks again, tick or not, with a card that says so.
- The count of pictures made is in `illustrations-made.json` in the piece folder, not in the folder of the pictures that `prune` cleans. A count that cannot be read counts as the cap.

**Evidence (exact lines)**
- `cargo test`: `test result: ok. 672 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 20.92s`.
- `cargo test --features test-fixtures`: `test result: ok. 703 passed; 0 failed; 20 ignored; 0 measured; 0 filtered out; finished in 25.83s` and `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.70s`.
- New tests: 23 in `illustration/tests.rs` (settings, colours, prompt, gate), 1 in `api_tests.rs` (settings saving), and 14 with stand-in tools plus 1 ignored real check in `providers/cli_picture/tests/illustration_calls.rs`. Each group was shown failing first: assertion failures against a stub for the settings and colours; a compile error for the missing items of the prompt, gate, call and colour check.
- Whole Playwright suite, two runs on the final code: run 1 `2 failed, 1 skipped, 343 passed (9.9m)`; the two failures were in `slide-rail-move.spec.js` (a master spec; a 45 s timeout on a click and a rail item not found); the same spec alone: `9 passed (1.1m)`. Run 2: `1 skipped, 345 passed (8.3m)`. I2 changes no page, style or script, so the two failures of run 1 are taken as timing under load; not proven on master.
- Real check, 2026-12-10, through the built function (`illustrate`) with invented text, model `sonnet`, started through a wrapper that allows two starts and refused the third: two real starts. Cover (forest look, wish "warm beans, steam, a small drum"): made on the first try in 10.9 s, 2678 bytes, model `claude-sonnet-5-5`. Chapter opener (navy look): made on the first try in 9.8 s, 2362 bytes. Nothing was left in the temp folder. The two drawings were rendered in headless Edge and viewed: a roasting drum with beans and steam beside a bean, and ships, a port, a warehouse and a broken link; no text, no numbers, no people. They use shades of the look's colours beyond the palette (the check does not limit colours). They are model output and are not committed.

**Decisions taken by the builder**
- At the cap the editor asks again with a card (the spec says "asks again"). A hard stop is the alternative.
- The cap counts pictures made, as the spec says. A second try is a second call that is not counted, so a make costs one or two calls.
- The tick of the editing session is held by the caller (I3) and given to the gate as the record that `session_tick` builds. The tool cannot be started without the gate.
- Light colours only. A piece shown in the dark scheme gets the same drawing, which has its own background.
- The model is the `claude_code_model` setting of the library (shared with the text call); `CLI default` when empty.

**Not verified**
- Two simultaneous makes for one piece can lose one count. I3 must run one make at a time per piece.
- Only two real drawings, both with English text and Claude Sonnet; no Vietnamese text, no other look, no long text, no retry with a real model.
- `GET /api/settings` was not read over HTTP; the lists are tested as functions and the saving as `PUT`.
- A Windows `.cmd` launcher of Claude Code is refused (same as the picture call); not tried with a real launcher.
- The two `slide-rail-move` failures of run 1 were not run on master.

## Record of I3 (2026-12-11, builder Claude Sonnet 5.5)
Task I3 is built on branch `claude/ai-illustrations`: the Settings section, the routes and the slide editor for a picture on one slide. Style "Ảnh minh họa" only, provider Claude Code only. Every engine start used `DISTILL_TEST_FIXTURES=1` and fresh temporary `DISTILL_DATA_DIR` and `DISTILL_CONFIG_DIR`. Nothing third-party and no real drawing is committed. **Not in scope:** pictures at creation time (I5), pictures of one object (I4), the realistic style (no image service exists).

**What was built**
- Routes (`slide_picture.rs`, `main.rs`): `GET /api/generations/{id}/slides/picture` (the make that runs or the last one that ended, pictures made, the cap, whether Settings allow it), `POST` the same path (make one picture for slide `[part, place]`, with an optional wish of at most 300 characters, the answer to a card, the session tick, and the text changes not saved yet) and `POST .../picture/cancel`. Answers: 200 `ask` with the card; 200 `declined`; 202 `running`; 409 `busy`, `stale`, `gone`, `card_changed` (with the new card) and the refusals of the gate; 422 `does_not_fit` (more than 4 points, or a layout that takes no picture, refused before any call, no point cut). One make at a time for a deck. A make runs on its own task. When it ends well, the slide becomes the picture layout through the existing `picture_set` operation at the version the make started from, so Undo is the existing undo; if the deck changed meanwhile the make ends as `deck_changed` and changes nothing. Cancel stops the tool and removes its folder.
- The gate is still the only door (`illustration.rs`): `prepare` is the gate without the call and `Ready::run` is the call; `illustrate` is `prepare` and `run`. Text changes not saved yet are saved with the request only after the gate said send.
- Editor page (`deck_structure.rs`, `deck_edits.rs`): `picture_offers` lists the slides that take a picture (points, steps, quote, picture) in the new block `distill-picture`; `picture_fit` and `picture_text` are the same checks and text that the route uses.
- Settings (`ui/index.html`, `ui/app.js`): section "Ảnh minh họa do AI tạo" / "AI illustrations" in the language of the Settings: the style (Illustration; Realistic picture shown but off, with its reason), the service (Off, or Claude Code when found; Codex not listed), and one sentence that the slide text goes to the service. No file-format word in the screens.
- Editor (`engine/assets/reader/lecture-edit.js`, `ui/app.js`, `ui/index.html`): the tools "Thêm ảnh minh họa" / "Add illustration" (or "Tạo lại ảnh" / "Make the picture again") and "Xóa ảnh" / "Remove picture" on a slide that takes a picture, and none on any other slide. The dialog has the wish (empty, with an example), the card (service and model, usage limits of the subscription, no money figure, pictures made of 20), the progress with Stop, and plain errors. At the cap the card asks again and offers no tick. A make that is already running is followed when the dialog opens.
- Tests: `api_tests/picture_make.rs` (12), `tests_app/fixtures/fake-claude.js` (a stand-in for Claude Code that draws by code), `illustration-settings.spec.js` (3), `illustration-editor.spec.js` (17, vi and en). In a test build with fixtures the engine takes the stand-in from `DISTILL_TEST_CLAUDE_TOOL` only when `DISTILL_TEST_FIXTURES=1`; a release build has no such door.

**Evidence (exact lines)**
- `cargo test`: `test result: ok. 684 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 60.85s` (I2: 672; 12 new).
- `cargo test --features test-fixtures`: `test result: ok. 715 passed; 0 failed; 20 ignored; 0 measured; 0 filtered out; finished in 73.64s` and `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.70s`.
- Whole Playwright suite on the final code: `1 skipped`, `365 passed (10.6m)`. The first whole run had 2 failures that the new screens caused (the picture card had the class of the audio card; `looks.spec.js` lists the links of the Settings); both are fixed in `9485a05`.
- RED first: the route tests failed against a stub (`11 failed, 1 passed`); the settings spec failed against the old `ui/` (the section was not there); the editor spec failed against the old `ui/` and editor script (`4 failed` before it stopped).
- Real check: one make through the built route (fixture build, no stand-in, the real Claude Code tool, fresh data and config folders, invented Vietnamese slide text of the test piece, slide "Từ lúc nạp hạt đến điểm chuyển", no wish): card, yes, done after 22 s, 4192 bytes, `made` 1. The drawing was rendered and viewed: a roasting drum with beans and flames, and a curve with a low point and a rise; no text, no numbers. It is model output and is not committed. The route does not report how many calls a make took, so the count is one, or two if the first drawing was refused.
- Two old tests were changed on purpose: `renderer_golden.rs` (`figures`, `variants` and `screen` hold edit pages and changed because the editing script changed; `overflow` holds none and is the same) and `looks.spec.js` (six links in the Settings).

**Decisions taken by the builder**
- The tick "do not ask again in this editing session" is held in the memory of the page only (`state.illustrationTick`, sent as `session_tick` with each request). Leaving the editor or reloading the page forgets it; nothing is in storage, a cookie or the engine. The engine accepts it only for the same piece and the same service, and below the cap of 20.
- The state of a make is in memory in the engine, one per deck. A restart of the engine ends it, and the page says the result is not known. The page asks for the status every 0.8 s.
- Text changes not saved yet are saved with the request that the gate lets through, as one step, and the editor opens again after the make, whatever its end. A No on the card saves nothing.
- Escape does not close the dialog while a picture is made; Stop does, so the tool is really stopped.
- The two picture tools take the language of the deck (the other tools of the bar are English only).
- The make again counts as a make for the cap, as the spec says; the second try of one make does not.

**Not verified**
- Only headless Chromium, and only a window of 1280 px; the dialog was not looked at on a phone.
- The cap card and the "tool missing" error are shown by the page from an answer given to it (the engine's own cap and its own missing-tool error are tested in Rust, not through the page).
- Only one real drawing, with Claude Sonnet; no other look, and no real run of the errors (spent limit, no sign-in).
- A page that is reloaded during a make shows the progress only when the editor form is opened again.
- Open for the owner: Q2 (picture slides show all points at once).


## Lead record and release decision (2026-12-11)
- Owner: spec approved with the names "Ảnh minh họa" and "Ảnh tả thực" (2026-12-10); "chờ công cụ tạo ảnh minh hoạ rồi build bản đầy đủ luôn" (full build with the tool); then "Phát hành" (release) after the owner was offered the installer built from this branch. The owner try-out of the installer is not recorded: release is by the owner's word, not by a recorded try-out.
- Scope released: I1 (deck picture support), I2 (the illustration tool, Claude Code only), I3 (Settings section and slide-editor commands). NOT released and still open: I4 (object pictures), I5 (creation-time pictures), style "Ảnh tả thực" (no image service), Codex as a provider (closed, `not_verified`), AC-I1..AC-I15 are met only for the parts built; the owner points Q2 (picture slides show all points at once) and the mixed language of the two new editor tools.
- Lead checks on `47ff270` (`origin/master` `089b57c` already merged; no conflict): `cargo test`: "test result: ok. 684 passed; 0 failed; 16 ignored"; `cargo test --features test-fixtures`: "test result: ok. 715 passed; 0 failed; 20 ignored" and test_build_guard "5 passed; 0 failed"; whole Playwright suite headless: "1 skipped", "365 passed (9.6m)", no failure.
- Real calls (owner-approved probes): 2 in I2 and 1 in I3 through the built code with invented text, plus the earlier drawing probe; all drawings viewed, none committed. No third-party text or picture in the change; no binary file.
- No independent security review of I1 to I3 was run (the picture check and the lock-down are the ones reviewed for subscription-pictures; the SVG allow-list and the routes were reviewed by the lead only). This is a gap and a follow-up.
- Not verified: owner try-out on the installed app; dialog on a phone; usage-limit and sign-in errors through a real tool; PDF pages seen by eye; a real library piece.
- No deploy, no migration (desktop app).