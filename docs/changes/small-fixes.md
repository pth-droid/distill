# small-fixes

Five small items the owner asked for on 2026-12-10 ("làm số 4"), and two more (F, G) added in the third round. Branch `claude/small-fixes`, base master `5fdfefe`. Items A, B, C, D, F and G are built; E is a finding only. The owner decided A on 2026-12-10 ("ok đồng ý làm hết đi"): option 1, at display time only. Nothing is pushed, no PR.

## Items

| Item | Result | Commit |
|---|---|---|
| A. Internal review notes shown to the learner | Built (option 1). A review note shows words in place of internal ids, on the study page and the deck, for new and old pieces, with no model run. | `c3e0ada`, `8782ef6`, `23f1800` |
| B. Screen block table: number column | The "Số" / "Number" column shows only when a number or unit adds something beyond the printed text. | `56030f8` |
| C. Test race on `PATH` | Fixed in tests only. | `e6cd963` |
| D. Test build must have two isolated folders | A binary built with `test-fixtures` refuses to start without both folders and without `DISTILL_TEST_FIXTURES=1`. | `0699b38`, `52a6637` |
| E. 18 Playwright tests that always fail here | Cause found (AdGuard changes HTML on loopback). Not changed: the cause is outside the repo. The owner adds the exclusion themself. | none |
| F. `PUT /api/settings` refused the body that `GET /api/settings` returned | The key `picture_ask_given_for` is accepted with the value `null` only; `null` clears the tick and the app asks again. Every other value is still refused. | `0383a3a` |
| G. A removed id left a changed meaning ("Trong nhận định...") | A listed preposition that led a removed id and its comma goes with them; the next word opens the sentence. | `b040769` |

## A. Internal review notes shown to the learner (built: option 1, display time only)

Cause (found in the first round). The grounding reviewer is a model call. Its free-text reasons often cite the ids it was given (units `extraction_NNNN_uN`, relationships `..._rN`, snippets `sNNNNNN`) because `REVIEW_INSTRUCTION` and `HEADLINE_INSTRUCTION` (`engine/src/pipeline.rs:42`, `:48`) do not forbid ids. The app stores the sentence as written and shows it as written:

- Written: `pipeline.rs:883` pushes `Source review: {reason}` into a unit or relationship `caveats` and marks it `uncertain`; `pipeline.rs:886` pushes `{item_id}: {reason}` into `warnings`, which are merged into `knowledge.limitations`; headline review reasons go to `main_conclusion_caveats` (`pipeline.rs:2060`).
- Study page: `engine/assets/reader/reader.js` lines 22 (overview needs source review), 31 (source scope and limitations), 39, 46, 61, 68, 69, 90, 113 (unit and relationship caveats); no-script fallback in `engine/src/renderer.rs` (unit caveats, and the source snippet `id` printed in bold).
- Deck: `renderer.rs` `notes_for` (line 580, speaker notes "Caveats", up to 3 per unit), the recap slide from `main_conclusion_caveats` (line 1600), and the "Limits and source" slide from the first 5 `limitations` (lines 1716-1730).
- Real example: fixture `tests_app/fixtures/spec-pages.json`, deck `recap-run3`: `main_conclusion_caveats` holds `s000006`; `limitations` holds `extraction_0000_r2`, `s000006`, `s000008`, `extraction_0000_u4`, `s000001`, `extraction_0000_u1`.

Decision. PRODUCT.md principle 1 says uncertainty is never hidden for the sake of polish, so no note is hidden. The owner chose option 1: replace each id in a shown note by its human label, at display time only. The stored records are not changed.

What it does (`engine/src/note_labels.rs`, one place, called by the renderer).

- An idea id (`extraction_NNNN_<local>`, and `sLLgGGGG_<local>` for an idea made by the synthesis) becomes the idea title in quotation marks. A relationship id becomes the relationship as the page names it, in quotation marks: `"from → label → to"` (`"from → to"` when it has no label; the label alone if an end is missing). A passage id (`sNNNNNN`, `sNNNNNN.pNNN` for a part of a long caption, `screen-NNNNNN`) becomes its time mark `m:ss` or `h:mm:ss`, as plain text.
- An id that names nothing in the piece is removed with the punctuation that would hang: `(id)`, a list `(a, id)`, `Trong id, nhận` (the comma that set it off; since item G the leading word goes too), `ở id.` (the space before the stop), `id: reason` (the colon). A note that was only ids is not shown. No label is invented. When a note opened with an id that went, the next word is capitalised.
- The app's prefix `<id>: ` in a limitation is replaced the same way (the id there may also be an old bare shape such as `u1`, but only when it is exactly the id of an idea or relationship of the piece and stands at the very start of the note). The prefix `Source review: ` becomes `Kiểm tra nguồn: ` in a Vietnamese piece; an English piece keeps it.
- Id shapes are exact and anchored on both sides (the character before and after must not be a letter, digit or `_`; digit counts are the app's own), so ordinary words and numbers are never touched (`s1`, `s12345`, `extraction`, `screen-1`, `4,2`, `12:30` stay). No new dependency: a hand-written scanner.
- Everything shown is data: the page and the deck escape each note as text (the label is a title that may hold markup; it stays text).

Where it lives. `engine/src/note_labels.rs:317` `labelled(source, knowledge)` returns a copy of the knowledge model with the notes changed, or `None` when no note changes (nothing is copied and the notes are drawn exactly as saved). The renderer calls it once, after it has checked the records as saved: `engine/src/renderer.rs:164` (`study_page`, new: `render_page` now writes what `study_page` returns) and `engine/src/renderer.rs:1033` (`lecture_page`). So `reader.js` receives clean text (page lines 22, 31, 39, 46, 61, 68, 69, 90, 113 are unchanged), and the no-script text, the speaker notes "Caveats" (`notes_for`), the summary slide and the "Limits and source" slide all read from it. The editor and a newly shared phone copy are drawn from the records through `lecture_page`, so they follow. The raw snippet id printed in bold in the no-script source text is now the time mark of the passage in bold (`renderer.rs:203`; a passage with no time has no mark).

Old pieces, with no model run. The saved page file is served as saved, so a renderer change alone would not reach it. `engine/src/main.rs:4730` (`saved_page`, used by the page, the export and the look preview) and `main.rs:5812` (`export_slides`) call `note_labels::redrawn` (`note_labels.rs:382`): it reads the records beside the saved file, and only when a note needs words it draws the piece again (`share::deck_records` and `deck_look` for a deck; the same normalisations for a study page) and serves that. A page whose notes hold no id, and a page whose records cannot be read, are served as saved, byte for byte. A view writes nothing.

Tests. `note_labels.rs` (15 for A; G adds 2, see G): `an_idea_id_becomes_its_title_in_quotation_marks`, `a_relationship_id_becomes_the_relationship_as_the_page_names_it`, `a_passage_id_becomes_its_time_mark`, `an_id_that_names_nothing_goes_with_its_punctuation_and_nothing_is_invented` (unknown id leaves a clean sentence), `the_app_made_prefixes_are_replaced_in_the_same_way`, `ordinary_words_and_numbers_are_never_touched` (a note without ids is unchanged), `labelling_copies_nothing_when_no_note_changes_and_changes_only_the_notes`, `the_english_prefix_alone_changes_a_vietnamese_piece_and_not_an_english_one`, `a_hostile_title_is_only_text_and_carries_no_id_into_the_note`, `a_study_page_shows_no_internal_id_in_a_note_and_each_note_says_the_same_in_words`, `a_deck_shows_no_internal_id_in_its_notes_summary_and_limits` (deck, phone copy, editor), `a_piece_without_such_notes_is_drawn_with_its_notes_as_saved`, `the_notes_of_a_real_run_say_the_same_with_their_labels_in_place` (the `recap-run3` text with the ids of its piece), `a_hostile_title_used_as_a_label_stays_inert_in_the_page_and_the_deck`, `a_saved_page_is_drawn_again_from_its_records_only_when_a_note_needs_words`. `api_tests.rs`: `a_saved_deck_is_viewed_with_its_review_notes_in_words_and_not_rewritten` (the page route and the export route; a stale saved file; the saved file and the record are not changed). `test_pages.rs`: `no_fixture_page_or_deck_shows_an_internal_id_in_its_text` (the real-run decks `recap-run3`, `-run5`, `-run6`, `-cut` and their phone copies, and the new review-notes pages). `test_notes.rs` (3) holds the test piece: the coffee piece of the browser specs renamed to the app's own ids, with notes written the way the model writes them.

Browser check (`tests_app/browser/review-notes.spec.js`, 6 tests): the page (overview notes, limits list, detail of an idea and of a relationship), the page without scripts (notes and time marks), the deck (speaker notes, summary slide, limits slide), the phone copy and the editor, a title that is markup, and a test that keeps screenshots when `SF_SHOTS` is set.

Evidence. Red first: with `labelled` switched off, 9 of the new tests fail (the page, deck, redraw, route, real-run and fixture tests; the pure scanner tests call the scanner directly and stay green); with it on they pass. In that run the two digest tests named below failed too, for the reason given there. The `recap-run3` deck of the fixture names ids that its own piece does not hold, so there the ids go and the sentences stay (for example "nguồn (s000006) chỉ so sánh" becomes "nguồn chỉ so sánh"). Screenshots, looked at, in `D:\Working\distill\.git\agent-workflow-state\small-fixes\`: `before-a\` (an engine built from `52a6637` with only the fixture writer added) and `after-a\`: `page-overview-and-limits.png`, `deck-limits-slide.png`, `deck-speaker-notes.png` (before and after), `deck-summary-slide.png` and `page-idea-detail.png` (after).

A change in bytes that the brief did not expect. The no-script source text of every study page printed the passage id in bold; it prints the time now. So a study page without any such note is not byte for byte the same as before: only that bold mark differs (with the old mark the old digests come out again). Two tests pin the saved page of a fixture run and were measured again once, with a comment: `BASELINE_DIGEST_PAGE` in `pipeline.rs` and the `page.html` lines of `api_tests/screen_wiring_base.txt`. A deck, and a page whose notes hold no id, otherwise render as before.

Follow-ups, not in this change.

- The review prompts (`REVIEW_INSTRUCTION`, `HEADLINE_INSTRUCTION`, `engine/src/pipeline.rs:42`, `:48`) still let the model cite ids, so new pieces keep storing them; this change only draws them in words. A second change should ask the model to name ideas by title.
- The lecture plan (`lecture.json`: notes, objectives, takeaways) is written by a model that was shown the caveats, so it may echo an id; that text is model-written slide text that a presenter can edit, and it is not changed here.
- A phone copy that was shared before this change is a saved snapshot and is served as saved; sharing again draws it with the words.
- A time mark is plain text, not a link. The page links times in its citations (`[3:30]`), but a note is shown as plain text by `reader.js` and by the deck, and a link would need markup in notes.
- A bare old shape (`u1`, `s1`) inside a sentence is not read, only the app's own shapes and an exact idea id at the start of a limitation.

## B. Number column of the screen block table

`engine/assets/reader/screen.js`, `printed()`. A row "adds" when its number (with unit) is not empty and differs from its own printed text after spaces and case are removed. The "Số" / "Number" column shows when at least one row adds; the printed-text column always shows. The rule is equality, not "contained in": the stored `number` and `unit` are checked in `screen.rs` to be tokens of the item's own text, so a "contained in" rule would hide the column every time. A shown column keeps the stored value on every row. The no-script fallback (`renderer.rs` `screen_fallback`) and the deck screen slide (`screen_slides.rs`) never had a number column, so they are unchanged.

Tests (`tests_app/browser/screen-display.spec.js`): changed header and row assertions; new "the number column is left out when every number only repeats its printed text" and "the number column rule: a number that adds nothing beyond its text leaves the column out" (repeats, spaces and case, number only, label, no number, one row that adds, qualifiers).

Evidence: before the change 29 passed; with the new tests and the old code 4 failed for the right reasons; after the change `31 passed (54.2s)`. Screenshots looked at: `D:\Working\distill\.git\agent-workflow-state\small-fixes\before\page-vi.png` (columns "Chữ in trên slide" and "Số" repeat "210°C | 210 °C"), `...\after\page-vi.png` (only the label and the printed text), `...\after\page-vi-number-column.png` (the evidence block keeps "Số" with "90 °C").

## C. Race on `PATH` in tests

`api_tests::without_tailscale_the_share_offers_the_serve_command` changes `PATH` under `ENV_LOCK` while the fake-tool tests in `screen_fetch.rs` (`.cmd` launchers that call `powershell` by name) ran without the lock. Result: "'powershell' is not recognized", and `remove_dir_all` error 32 on a folder a killed tool still held.

Fix, tests only. `ENV_LOCK` is now an `RwLock` (`engine/src/api_tests.rs`): `env_changes()` for a test that changes the environment, `env_as_it_is()` for a test that needs it stable. Readers run together, so the fake-tool tests are not made to wait for each other. The 14 fake-tool tests in `screen_fetch.rs` take `env_as_it_is()`; the two `slide_export.rs` tests use the right guard. A `remove_folder` helper retries `remove_dir_all` (50 times, 100 ms) and then leaves the folder. New test `a_tool_started_while_another_test_changes_path_still_runs`. No production code changed.

Evidence: red with the old mutex: deterministic "'powershell' is not recognized". Green: five `cargo test` runs in a row each `test result: ok. 488 passed; 0 failed; 13 ignored` (18.23s, 17.15s, 18.19s, 19.12s, 20.84s); two at once `488 passed` (17.48s, 17.81s); four at once `488 passed` four times (28.73s, 29.59s, 23.17s, 28.16s).

## D. A test build refuses to start without its two folders (and the switch)

`engine/src/test_guard.rs`: `refusal()` is a pure function of the values and a "is an existing folder" test; `enforce()` applies it to the process and exits with code 2 and a message on stderr. It is the first call in `main()` (`engine/src/main.rs`), before the options are read and before any folder or database is opened. It is compiled only with the `test-fixtures` feature (and in unit tests); a release build contains no call of it. An empty value counts as not set. The message names which variable is missing or is not a folder, and the path.

Scripts. `tests_app/browser-server.js` already set both variables, but to folders that did not exist yet: with the guard the server failed ("writing the spec pages failed (exit 2)"), so it now makes both folders first. `tests_app/verify/src/bin/verify_lifecycle.rs` (`apply_env`) the same. `verify_child_stdin.rs`, `installer/smoke.ps1` and `package.ps1` use the release engine and are unchanged. `APP_GUIDE.md` has one paragraph in "Developer verification".

Tests. 5 unit tests in `test_guard.rs`. 4 process-level tests in `engine/tests/test_build_guard.rs` (`[[test]]` with `required-features = ["test-fixtures"]`, so a plain `cargo test` does not build it): they start the real binary and check no start, no folder made, the message, and that a start with both folders works. Each start sets `DISTILL_TEST_FIXTURES=1`, and `LOCALAPPDATA` points into a fresh scratch folder, so a broken guard could only fall back inside the scratch folder, never to the owner's library. Deliberate difference from the "always set all three" rule: the refusal cases leave out or break the two folder variables, because that is what they test.

Evidence: before the guard 3 of the 4 process-level tests failed (the engine kept running until killed after 20 s); after: `test result: ok. 4 passed; 0 failed ... finished in 0.67s`. Playwright server with the guard but the old script: failed to start (exit 2); with the fixed script: the number-column specs `2 passed (13.2s)`. `verify-lifecycle.exe` mode alone on a `test-fixtures` engine: `RESULT alone: PASS`. A build without the feature, started with folders that did not exist, still started and made its library (READY printed). `cargo test`: `493 passed; 0 failed; 13 ignored`. `cargo test --features test-fixtures`: `522 passed; 0 failed; 16 ignored` and the process-level binary `4 passed`.

Addition (`52a6637`, the lead's answer to the open question of the first round): the guard also requires `DISTILL_TEST_FIXTURES=1`, so a feature build can never reach the real credential store. `refusal()` takes the switch as a third value and names `DISTILL_TEST_FIXTURES is not 1.` when it is not exactly `1`; the footer tells how to start. `test_guard.rs` now has 6 unit tests (new: `without_the_switch_the_build_is_refused_even_with_both_folders`; one of them also checks the guard reads the same name as `test_hooks::SWITCH`). `engine/tests/test_build_guard.rs` now has 5 tests (new: `without_the_test_switch_a_test_build_does_not_start_even_with_both_folders`, for the switch unset, `0` and empty, with both folders present; nothing is made in the library, the config or `LOCALAPPDATA`; `with_both_folders_...` is renamed `with_the_switch_and_both_folders_the_test_build_starts_on_them`). Scripts: `tests_app/browser-server.js` and `verify_lifecycle.rs` already set the switch; the other scripts use the release engine. `APP_GUIDE.md` names the switch. Evidence: with the new check turned off, the new process test failed (the engine kept running, in scratch folders only); with it on, `test_guard` `6 passed` and `test_build_guard` `5 passed; 0 failed ... finished in 0.84s`; the number-column specs `2 passed (30.1s)` and `verify-lifecycle.exe --mode alone` `RESULT alone: PASS` still hold on the rebuilt test engine.

## E. The 18 Playwright tests that always fail on this machine (not changed)

Error: `apiRequestContext.get: Parse Error: Expected HTTP/, RTSP/ or ICE/`.

Common point. Each of the 18 tests calls the Playwright `request` fixture (Node's own HTTP client) for a route that returns HTML: `request.get('/')` in the auto fixtures of `start.spec.js` (8 tests) and `provider-hub.spec.js` (6 tests), the export or phone download in `lecture.spec.js` (:5, :100), the deck `/page` in `looks.spec.js` (:39) and the export in `workspace.spec.js` (:12). Those six call sites are the only HTML-returning `request.get` calls in the suite. JSON calls through the same fixture, and pages opened in the browser, pass (about 266 tests).

Cause. AdGuard (service `Adguard Service`, running) changes HTML on loopback. Raw-socket read of the test engine on `127.0.0.1`: the engine sends `Content-Length: 55452` and 55452 bytes (its page file has no "adguard" text); the bytes received are 55745, 293 more. AdGuard put `<script ... src="//local.adguard.org?...&app=powershell.exe ...">` into the page head and did not change the length. The last 293 bytes of the page come after the declared length and are read as the start of the next response, so Node's strict parser fails. JSON responses are not touched. It is the same thing as E-01 in `docs/changes/rust-port.md`. Other clients: Node `fetch` (undici) reads the page without error; `http.get` fails on `/` (also with `Connection: close` and with `--insecure-http-parser`); it is not tied to one port (tried 8795, 8796, 28796).

Test of a test-side change (not kept). In `start.spec.js` only, reading `/` with Node `fetch` instead of `request.get` made all 8 tests in that file pass (`8 passed (25.3s)`). Reverted.

Why not changed. The cause is the owner's security software, and the repo already records owner decision OD-01 (add a loopback exclusion). Nothing in the engine or the test server is wrong. Nothing was changed in AdGuard or any system setting. Round two: the owner adds the exclusion themself (option 1), so there is no code change for E.

Options (recommended: 1).
1. Owner adds the loopback exclusion for 127.0.0.1 in AdGuard (OD-01). The tests then use the real HTTP path; no code change.
2. Replace the six HTML calls by a small test helper that reads with Node `fetch`. It would pass here, but it hides the machine problem, and the body that AdGuard changed is cut at the declared length (the last 293 bytes of a page are lost), so a check on the end of a page could be wrong.
3. Leave as is and keep the 18 in the known-failure list (`docs/agent-workflow/project-setup.md`).

## F. A settings save accepts the `null` record of the "do not ask again" tick

Cause. `GET /api/settings` returns every stored setting, and a library whose tick was cleared stores `"picture_ask_given_for": null` (the reset path of `engine/src/main.rs` and `screen_read::settle_tick` both write it). `PUT /api/settings` refused the key with `422 {"fields":["body.picture_ask_given_for"]}`, because a client must never write the record itself. So a client that sent back what it had just read failed. This is what the `restorePreferences` fixture of `tests_app/browser/start.spec.js` does after each test, and it caused the 9 Playwright failures of the second round.

Fix (engine only, `settings_put` in `engine/src/main.rs`, with a small helper `take_the_null_tick`). Before the body is validated, a `null` under that key is taken out of it and remembered. That is the only value accepted. When it was there, the save writes `picture_ask_before_send = true`, and `screen_read::settle_tick` then drops the record (`null`): exactly what the reset path writes, so the app asks again. Any other value (object, string, number, array, boolean) stays in the body and is refused by the same validation as before, with the same field error; the existing refusal in `api_tests/picture_card.rs` is unchanged. A refused body saves nothing, also not the clearing. The preferences of a job (`preferences_value`) are not changed: there the key is still an unknown field, also as `null`.

Two consequences, both on the safe side.

- A `null` clears the tick also when the same body says `picture_ask_before_send: false`: the null wins and the app asks again. So no body can leave a tick standing by naming the key.
- The state "switch off while no picture provider is chosen" stores `false` next to a `null` record. The round trip of that body is accepted and turns the question on. It would come back at the next choice of a provider anyway (`settle_tick`), so nothing is lost.

The round trip holds for the null tick only. When a tick IS stored, `GET` returns the object, and a `PUT` of that same body is still refused (a client cannot set the record). That is by design and is pinned by a test.

Tests (`engine/src/api_tests/picture_card.rs`, 5 new; the helper reads `load_settings`, which is what `settings_get` returns as `preferences`, because the route also asks the credential store):
- `get_then_put_of_the_same_body_succeeds_when_the_stored_tick_is_null_the_round_trip_is_for_null_only` (a stored null with no provider and with a provider; a library with no key at all; the settings are the same after);
- `get_then_put_of_the_same_body_is_refused_when_a_tick_is_stored_the_round_trip_is_for_null_only` (the object tick: 422 on the field, nothing saved);
- `the_tick_key_takes_null_only_every_other_value_is_refused_and_saves_nothing` (`{}`, an object, strings, `0`, `1`, `true`, `false`, `[]`, `[null]`; a `null` next to a refused field: the refusal wins and the tick stays);
- `a_null_tick_clears_the_tick_and_the_app_asks_again` (alone; next to `picture_ask_before_send: false`; the provider-off state; next to another value, which is saved too);
- `the_tick_key_is_still_not_a_preference_of_a_job`.

Evidence. Red first: 3 of the 5 failed with the old code (the round trip, the clearing, and the `null` that was refused together with a field); the two guard tests (object tick refused, job preferences) were already green, as they should be. After: `11 passed` in `api_tests::picture_card`. The Playwright fixtures were not changed: `start.spec.js` (8 tests) and `workspace.spec.js:137` pass in the full run.

## G. A removed id takes the preposition that led it, and its comma

Cause. A note such as `Trong s00g0000_p1, nhận định này chỉ là lời người nói.` names an id that is not in the piece. The id goes with the comma that set it off, and the note was shown as `Trong nhận định này chỉ là lời người nói.`: a sentence that says something else.

Fix (`engine/src/note_labels.rs`, in `tidy`, with `leading_word_start`). When an id goes and the words after it start with a comma, the leading word that stood before it goes too, and the next word opens the sentence (capitalised when the word that went was capitalised; a note that opens anew was capitalised already). The rule is narrow:
- the words are listed by the language of the piece: Vietnamese `Trong, Ở, Tại, Theo, Với`; English `In, At, Per, According to, For`. Case is not compared. A title used as a label has no list (`clean_label`);
- the word must be a whole word at the start of the note or of a clause (after `.`, `!`, `?`, `…`, `;`, `:` or `,`), with a space and the removed id after it, and a comma straight after the id;
- left as they were: a word in a real phrase (`Theo dõi`, `Trong khi`, `In addition`, `According to the speaker`), a word glued to a number (`04Trong`), another word in front (`nằm trong`, `Within`), an id that names something (it becomes its label and the word stays), an id with no comma after it (`Trong s000099 nhận định` stays `Trong nhận định`), and the words of the other language;
- no word is added.

Expectations that named the old wording now read `Nhận định này chỉ là lời người nói.`: `test_notes::LIMITATIONS_SHOWN[4]`, the case in `an_id_that_names_nothing_goes_with_its_punctuation_and_nothing_is_invented`, and `LIMITS[4]` in `tests_app/browser/review-notes.spec.js`. The `recap-run3` deck of the fixture now shows `Nhận định thời gian chờ giảm kéo theo ...` for its note, and its twin note `04Trong ...` stays; `test_pages.rs` pins both.

Tests (`note_labels.rs`, 2 new): `a_listed_preposition_that_led_a_removed_id_and_its_comma_goes_with_them` (every listed word in both languages, capital and small, with each id shape, in a note, after a stop, a semicolon and a comma, two ids in a row, after the app's prefix) and `a_preposition_that_is_part_of_a_real_phrase_or_not_followed_by_a_removed_id_and_a_comma_stays` (the cases above, and that a note shown goes through again unchanged).

Evidence. Red first: with the rule not yet written, 4 tests failed: the new listed-word test, the changed case of `an_id_that_names_nothing_goes_with_its_punctuation_and_nothing_is_invented`, and the page and the deck tests that name the shown limit; the "stays" test was already green, as it should be. (My first listed-word case used `s00g0000_p1`, which the unit-test piece does hold, so it showed a label; I changed it to `s01g0000_p9`, which it does not.) After: `note_labels` `17 passed`, and `no_fixture_page_or_deck_shows_an_internal_id_in_its_text` (fixtures build) passes with its new lines.

Not covered by this rule (left as before, not asked): `Trong id nhận định` with no comma, `Ở trong id, ...` (two prepositions), and a note where two removed ids in a row stand mid-note after a capitalised word (the word after them is not capitalised then).

## Whole-suite results

First round (head `0699b38`), from PowerShell, with a private `CARGO_TARGET_DIR` and `DISTILL_TEST_PORT=8795`:

| Suite | Base `5fdfefe` | Branch |
|---|---|---|
| `cargo test` | 487 passed, 13 ignored | `493 passed; 0 failed; 13 ignored` |
| `cargo test --features test-fixtures` | 516 passed, 16 ignored | `522 passed; 0 failed; 16 ignored`, and `test_build_guard` `4 passed; 0 failed` |
| `npx playwright test` (headless) | 18 failed, 266 passed | `18 failed`, `268 passed (8.8m)` |

The 18 failures were the same 18 names as the base, all `apiRequestContext.get: Parse Error: Expected HTTP/, RTSP/ or ICE/` (see E).

Second round (code head `23f1800`; this record is the commit after it), same way:

| Suite | Result |
|---|---|
| `cargo test`, run 1 and run 2 | `test result: ok. 513 passed; 0 failed; 13 ignored` (18.33s) and `513 passed; 0 failed; 13 ignored` (22.74s) |
| `cargo test --features test-fixtures` | `test result: ok. 543 passed; 0 failed; 16 ignored` (22.15s), and `test_build_guard` `5 passed; 0 failed` |
| `npx playwright test` (headless), run 1 and run 2 | `9 failed`, `1 skipped`, `282 passed (9.3m)` and the same `9 failed, 1 skipped, 282 passed (8.4m)` |

The counts: `cargo test` 513 = 493 + 1 (guard) + 15 (`note_labels.rs`) + 1 (`api_tests.rs`) + 3 (`test_notes.rs`); the fixtures run adds the same 20 and the test of `test_pages.rs` (522 + 20 + 1 = 543). `1 skipped` is the screenshot test of the new spec, which runs only when `SF_SHOTS` is set.

The Playwright failures are not the 18 of the first round. The 10 tests of E that failed on `Parse Error` (lecture :5 and :100, looks :39, provider-hub ×6, workspace :12) pass now: the HTML reads that AdGuard broke work, so the exclusion appears to be in place (inferred from the result, not checked in AdGuard). That let the suite go further, and 9 tests fail for another reason, one cause:

- `start.spec.js` :18 :52 :77 :94 :102 :118 :132 :157 (8 tests): the auto fixture `restorePreferences` saves the settings with `PUT /api/settings` after each test and expects `ok`. In the full run the PUT answers `422 {"fields":["body.picture_ask_given_for"]}`: the settings read back by `GET /api/settings` hold `"picture_ask_given_for": null`, and the validation of the PUT does not accept `null` for that field. Some earlier spec leaves it so (which one was not traced; one code path that writes `null` there is the removal of a connection that was the picture provider, `engine/src/main.rs:4045`). Each of these tests passes when `start.spec.js` runs alone, or after `provider-hub.spec.js` only (14 passed).
- `workspace.spec.js` :137: follows from the above. The failed restores leave the language on `en`, so `selectOption('en')` changes nothing and the "Save preferences" button does not appear. `start.spec.js` and `workspace.spec.js` run together alone: `14 passed (39.6s)`.

This is not from the changes of this branch (settings code and the specs are untouched; a probe printed the 422 and the saved settings). It was hidden in the first round because those fixtures failed earlier on `request.get('/')`. It was not run on the base commit. Fixed in the third round by item F (the engine accepts `null` for `picture_ask_given_for`); the fixtures were not changed.

Third round (code head `b040769`; this record is the commit after it), same way (`CARGO_TARGET_DIR` private, `DISTILL_TEST_PORT=8795`, engine runs with `DISTILL_TEST_FIXTURES=1` and two fresh temporary folders):

| Suite | Result |
|---|---|
| `cargo test`, run 1 and run 2 | `test result: ok. 520 passed; 0 failed; 13 ignored` (19.37s) and `520 passed; 0 failed; 13 ignored` (18.67s) |
| `cargo test --features test-fixtures` | `test result: ok. 550 passed; 0 failed; 16 ignored` (20.76s), and `test_build_guard` `5 passed; 0 failed` (0.81s) |
| `npx playwright test` (headless), run 1 | `2 failed`, `1 skipped`, `289 passed (9.0m)`: `slide-rail-move.spec.js:373` (a 45 s timeout waiting for the slide frame of the editor to show its heading) and `:424` (the next test, right after it) |
| the same spec alone | `9 passed (1.2m)` |
| `npx playwright test` (headless), run 2 | `1 skipped`, `291 passed (8.1m)`, no failed test, exit code 0 |

The counts: `cargo test` 520 = 513 + 5 (item F, `picture_card.rs`) + 2 (item G, `note_labels.rs`); the fixtures run adds the same 7 (543 + 7 = 550). Playwright: run 2 has 292 tests, as run 1 (289 + 2 + 1); `1 skipped` is the screenshot test of the new spec. The 9 failures of the second round (`start.spec.js` ×8 and `workspace.spec.js:137`) are gone in both runs, with no fixture change.

The two failures of run 1 are in an editor spec that nothing in F or G touches (settings validation, and the text of a review note). Its test passed alone and in run 2, and in run 2 the first of them took 10.1 s against 7.1 s alone, so I read it as a timing flake of the editor frame under load, not as a result of this branch. That is a reading, not a proof: the spec was not run many times and not on the base commit.

## Not verified

- A: checked on invented pieces (the coffee piece with notes written in the shape the model writes them) and on the real-run text of `recap-run3`; no live model run and no real library piece was looked at, so the wording of real notes is not seen (a sentence whose subject was an id that names nothing reads short, for example "Mối quan hệ chỉ là suy luận: nêu Sơn Trà chưa có chỗ đỗ xe"). The view-time redraw is tested on the page and export routes with a deck piece, and for a study page only through `redrawn` on a folder of records, not through a route on a seeded library piece. `export_slides` (PDF and pictures) calls the same function but was not run. Chromium only. The speaker-notes panel, the summary slide and the limits slide were seen in screenshots; the phone copy and the editor were checked by text, not by eye. The lecture-plan text and an already shared phone copy are not changed (see the follow-ups).
- B: the rule was checked on the fixture pages and the edge-case page in Chromium only; a real piece with a number that adds something was not looked at.
- C: Windows only (`#[cfg(windows)]`). The race was shown deterministically; it was not seen to fail by chance on the old code in the repeated runs.
- D: a hand run of the real desktop shell (`distill.exe`) was not done; `verify-lifecycle` alone mode ran on a `test-fixtures` engine only. The installer smoke test was not run.
- E: AdGuard was not changed by this work, and its settings were not read. That the exclusion is in place is inferred from the 10 tests that now pass in the full run.
- The 9 failures of the second Playwright run: the cause was found by a probe on the failing request, and item F removes them (both third-round runs have no failure in `start.spec.js` or `workspace.spec.js`). The same run was not made on the base commit.
- F: the new tests call the handlers on a temporary library, not the HTTP route, and read `load_settings` for the body that `GET` returns, so the route that asks the credential store was not run. The round trip through the real routes is seen only in the Playwright fixture (`restorePreferences`). Only the value `null` was reasoned about for clients other than the app's own pages: no other client of `PUT /api/settings` was searched for. A null next to `picture_ask_before_send: false` turns the question on (a choice made in the engine, see F).
- G: the lists of words are the ones the coordinator gave; no real model-written note was looked at, so how often a real note opens with such a word and a removed id is not known. A note in Vietnamese that holds a decomposed (NFD) capital such as `Ở` is not matched. The rule is not applied to a title used as a label, and it keeps the cases listed under G as they were.
- The 2 failures of the first third-round Playwright run (`slide-rail-move.spec.js:373` and `:424`): read as a flake (see above), not proven.


## Lead record and release decision (2026-12-10)
- Owner: "ok đồng ý làm hết đi" (item A option 1, D addition, E by the owner's AdGuard exclusion), then "resume, xong thì phát hành luôn" (release now). The owner check is waived by that instruction, as for video-analysis.
- Lead review: B, C, D accepted after round one; A and the D addition after round two (lead viewed before/after `deck-limits-slide.png`); F and G after round three. F decision accepted: a `null` tick in a settings save always clears the tick and turns the question on (safe direction).
- Lead checks on candidate `a9dcf3f`: `cargo test`: "test result: ok. 520 passed; 0 failed; 13 ignored"; `cargo test --features test-fixtures`: "test result: ok. 550 passed; 0 failed; 16 ignored" and test_build_guard "5 passed; 0 failed". Playwright was run by the builder only (run 2: 291 passed, 0 failed; run 1: 2 failed in `slide-rail-move.spec.js`, passed alone, read as a timing flake, not proven).
- No binary file in the change. No deploy, no migration (desktop app).
- Not verified: notes of a real library piece; PDF export through `export_slides` with relabelled notes; the AdGuard exclusion itself (inferred from test results).
- Status: READY_FOR_PR by the owner's instruction.