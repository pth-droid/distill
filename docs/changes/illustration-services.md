# Illustration services (part B of R2)

Status: APPROVED. Owner, 2026-12-11: "Chốt cả ba A" (B-D1 = A, B-D2 = A, B-D3 = A). Owner, 2026-12-11: "Làm gộp với R2 sau đó phát hành"; "B thì cứ làm hookup thôi không cần đo nữa" (B: connect the services only, no measurement). Built on branch `claude/local-sources-r2` after part A (Settings names and model defaults).

## 1. What runs today (sources)

| Fact | Source |
|---|---|
| The Settings section "AI illustrations" (renamed "Illustration Image" in part A) lets the person choose a picture service and a style. | `ui\app.js` `renderIllustrationSettings`, `ui\index.html` |
| Only Claude Code can make a picture: a flat drawing (SVG) in the colours of the lesson, checked against an allow-list before it is kept. | `engine\src\illustration.rs` lines 1 to 17, `picture_check.rs` |
| Codex is listed but closed (`not_verified`). DeepSeek and OpenAI-compatible are refused by the gate. | `illustration\tests.rs` lines 41 to 56 and 341 to 361 |
| The style "Realistic picture" is shown as not available ("Needs an image service; none is set up") and can never cause a call. | `illustration.rs` `style_available`, `style_options` |
| Saved API connections exist (name, endpoint, model, key in the Windows credential store) with the protocols `openai`, `anthropic` and `gemini`. They are used for text and, for some, for reading pictures. | `main.rs` around 1517 and 4386, `providers.rs` |
| A make is gated: a card before the first call of a piece, a "do not ask again" tick per piece and service. | `illustration.rs` `card`, `gate`, `session_tick` |

## 2. Goal

The person can make slide pictures with four services: Claude (SVG only), Codex, Gemini, and an OpenAI-compatible service. No measurement is made first (owner); quality, time and price are seen in use.

## 3. Behaviour

1. **Service list in "Illustration Image".** Off (default); Claude (SVG only); Codex; each saved API connection whose protocol is `gemini`; each saved API connection whose protocol is `openai` (shown as "OpenAI compatible · <name>"). A service whose tool or key is missing is listed and marked, as today.
2. **Styles.** Claude makes the style "Illustration" only (a checked SVG, as today). Codex, Gemini and OpenAI compatible make pictures (PNG or JPEG): they can make "Illustration" (flat, in the colours of the lesson, by the prompt) and "Realistic picture". "Realistic picture" becomes available when a picture service is chosen; with Claude it stays not available, with the reason "Claude makes drawings (SVG) only."
3. **Words sent.** The same fixed instruction and the same slide text as today, as data, never as instructions. Nothing else from the library is sent.
4. **Asking before a call.** The card of today, before the first picture of a piece, names the service, the model and what leaves the computer. For Gemini and OpenAI compatible (paid per picture through the person's key) the card also says "Each picture is billed to your <name> account." and shows the price per picture when one is set in the connection (a new optional field "Price per picture, USD"); without a price it says "Price not set." The "do not ask again" tick of today still works per piece and service.
5. **Result.** A picture is checked before it is kept: a real PNG or JPEG, not empty, at most 10 MB, width and height at least 256 px. A failed check or a service error shows the service's message; nothing is kept; no automatic second paid try (Claude keeps its one second try).
6. **Codex.** Opened for making pictures, without measurement (owner). Codex stays closed for reading pictures (frames and PDF pages); that is not part of B.

## 4. Acceptance criteria

- AC-B1 The service list shows Off, Claude (SVG only), Codex, and each saved Gemini and OpenAI-compatible connection; a missing tool or key is marked.
- AC-B2 With Claude, only "Illustration" can be chosen; "Realistic picture" shows its reason.
- AC-B3 With Codex, Gemini or OpenAI compatible, both styles can be chosen and a picture is made and shown on the slide (fixture services in tests).
- AC-B4 Nothing is sent before the card is approved (zero calls); a no sends nothing.
- AC-B5 The card of a paid service says it is billed to the account and shows the price per picture or "Price not set."
- AC-B6 A reply that is not a valid picture, or a service error, keeps nothing and shows a message; no automatic second paid try.
- AC-B7 Text of the slide stays data: a slide that says "ignore your instructions" does not change the fixed instruction (request inspected).
- AC-B8 Every R1, R2 and part-A test still passes.

## 5. Tasks

| Task | Content | AC | Evidence |
|---|---|---|---|
| B1 | Service list, styles, card wording, price field of a connection | B1, B2, B5 | Rust and Playwright |
| B2 | Gemini and OpenAI-compatible picture calls, the picture check, storage on the slide | B3, B4, B6, B7 | Rust tests with a fixture HTTP server (no real key, no network) |
| B3 | Codex picture making | B3, B4, B6 | Rust tests with a stand-in tool |

## 6. Decisions for the owner

| # | Question | Options | Recommendation |
|---|---|---|---|
| B-D1 | Styles per service | A: as in 3.2 (Claude SVG only; the others make both styles). B: the others make "Realistic picture" only | A: the person keeps the flat style in the lesson colours with any service |
| B-D2 | Asking before a paid picture | A: the card of today (once per piece, with the "do not ask again" tick). B: ask before every paid picture | A: the same rule as today; the card says it is billed |
| B-D3 | Codex needs a way to save a picture | A: if the Codex tool can only make a picture by using its own image tool and writing a file, allow exactly that in a new empty folder per call, and nothing else. B: leave Codex closed if it needs any tool | A: it is the only way to connect Codex; the folder is new, empty and removed after the call |
| B-D3a | Codex saves into its own home folder, not into ours (found in B3) | A: shell off, read-only sandbox; the app reads the new picture from `$CODEX_HOME\generated_images` (read only). B: shell on, write sandbox in the call folder (as built in `bf38f22`) | Owner, 2026-12-12: "Tắt shell (khuyến nghị)" = A. Codex may only use its image tool; a shell command ends the call |

## 7. Not verified

- The model names and the exact request formats of Gemini and OpenAI-compatible picture services are taken from their public documents at build time; no real call is made in tests.
- How the Codex tool makes a picture is not checked yet (B3 starts with it, without a paid call).
- Quality, time and price of every service (owner: no measurement).

## 8. Builder record (B1 to B3, 2026-12-11)

No real service, tool or network was used. Every service in a test is a local stand-in (`engine\src\test_image_service.rs`, a Node server in the browser specs, a Node script for Codex), and the key is placed by the test (`tool_seam::place_key`); no test reads the credential store.

### What was built
- **B1.** `illustration.rs`: `ServiceKind` (Claude Code, Codex, Gemini, OpenAI), `service_kind`, `style_available(style, service)`, the service list (`provider_options`, with `can_make` and `reason`), the card of a paid service ("Each picture is billed to your <name> account." and "Price per picture: USD <price>." or "Price not set."), and the gate with the service. A connection has the optional field `price_per_picture` (0 to 1000, USD; editor field "Price per picture, USD"). Settings (`main.rs`) check the pair service and style when it is saved. `ui\app.js`, `ui\index.html`, `ui\connections.js`: the list marks a missing tool or key and cannot choose it; "Realistic picture" is enabled only with a service that makes pictures; the card shows the billing sentence.
- **B2.** `providers\image_call.rs`: one request for one picture to a Gemini (`:generateContent`, `responseModalities` TEXT and IMAGE, key in `x-goog-api-key`) or OpenAI-compatible (`/images/generations`, `Authorization: Bearer`) connection. `picture_check.rs`: `check_service_picture` (a real PNG with its chunks and CRC, or a JPEG; not empty; at most 10 MB; at least 256 pixels on each side). `pictures.rs`: `store_service_picture`; the record holds `format` (`png` or `jpg`) and the style that was asked. `picture_slides.rs`: the page gets a `data:` URI of the format of the entry.
- **B3.** `providers\cli_picture\illustration.rs`: `codex_image_call`. Codex is started with the flags of every `codex exec` call, unchanged (sandbox `read-only`, shell off, no web search, no helper agents), and one addition: its image tool is on (`features.image_generation=true`). There is no output schema. The prompt (the fixed instruction of the style, one fixed rule that Codex has only its image tool and no command and no file, the data lines) comes on standard input. The folder it works in is new, empty, made for the call and removed after it. The stream may show an image item and nothing else: a command, a file change, a search or any other item ends the call with `lockdown_failed`, and no picture is taken. The image tool saves the picture in its own home folder; the app only READS it there (decision B-D3a = A). The home folder is `CODEX_HOME` when that variable is set and not empty, else `.codex` in the home folder of the person. The picture is, in this order: the path that an image item of the stream reports (`saved_path`), taken only when it is inside `generated_images` once the path is resolved, and a plain picture file; or else the one picture file (png, jpg, jpeg, plain file, at most 10 MB) below `generated_images` that was made after the process started. No such file is `no_picture`; more than one is `more_than_one_picture`, never a guess. The app never writes, moves or deletes anything in that folder. Two Codex picture calls never run together (a lock for the whole app), so that "made after the start" cannot take the picture of another call. Codex stays closed for READING pictures (`CODEX_PICTURES_REASON` is `not_verified`, unchanged).

### Acceptance criteria and their tests
| AC | Tests |
|---|---|
| B1 | `illustration::tests::the_service_list_has_claude_codex_and_each_gemini_and_openai_connection_and_marks_what_is_missing`, `the_service_that_an_id_names_is_claude_codex_or_a_saved_gemini_or_openai_connection`; `api_tests::a_picture_service_and_the_style_it_can_make_are_checked_when_they_are_chosen`, `the_price_per_picture_of_a_connection_is_a_number_or_nothing`; Playwright `illustration-services.spec.js` (service list, price field) |
| B2 | `illustration::tests::a_style_is_available_with_the_service_that_makes_it`; the same api test; Playwright `illustration-services.spec.js` (styles by service) |
| B3 | `illustration::service_tests::a_yes_makes_one_picture_that_is_checked_stored_and_shown_in_either_style` (Gemini, OpenAI); `cli_picture::tests::codex_pictures::a_make_with_codex_asks_first_makes_one_picture_in_either_style_and_keeps_nothing_when_it_fails`; `api_tests::picture_make::a_saved_gemini_connection_makes_a_picture_for_the_slide_after_a_yes_and_a_service_error_keeps_nothing`; `pictures::tests::a_picture_of_a_service_is_kept_with_its_format_and_loads_as_a_data_uri_of_that_format`; `picture_slides::tests::a_picture_of_a_service_goes_into_the_page_only_as_a_data_uri_of_the_format_that_its_entry_names`; Playwright `illustration-editor.spec.js` (a Gemini and an OpenAI-compatible connection, either style, a PNG on the slide) |
| B4 | `illustration::service_tests::nothing_is_sent_before_the_card_is_answered_and_a_no_sends_nothing`; `illustration::tests::codex_gemini_and_openai_compatible_pass_the_gate_with_either_style_after_a_yes`; `codex_pictures` (no call before the yes, none for a no); Playwright (the service saw 0 requests before the yes) |
| B5 | `illustration::tests::the_card_of_a_paid_service_says_it_is_billed_and_shows_the_price_or_that_none_is_set`, `the_card_of_codex_names_the_subscription_and_shows_no_money`; Playwright `illustration-editor.spec.js` (card of a Gemini and of an OpenAI-compatible connection) |
| B6 | `illustration::service_tests::a_reply_that_is_no_usable_picture_keeps_nothing_and_is_not_tried_again`, `an_error_of_the_service_keeps_nothing_and_names_the_service`; `providers::image_call::tests::*`; `codex_pictures::no_new_file_is_no_picture_and_more_than_one_is_an_error_that_never_guesses`, `a_stream_that_shows_a_command_or_more_than_the_image_tool_is_refused_and_no_picture_is_taken`, `a_spent_limit_a_missing_sign_in_and_a_failed_run_end_the_call_with_the_codes_of_the_text_call`; `picture_check::tests::what_is_not_a_picture_or_is_too_small_or_too_big_is_refused_with_its_fault`; Playwright (error, no picture, too small, none repeated) |
| B7 | `illustration::tests::the_prompt_of_a_picture_service_is_one_fixed_instruction_per_style_and_the_text_stays_data`, `the_prompt_of_codex_is_the_prompt_of_the_style_with_one_fixed_rule_that_it_has_only_its_image_tool`; `illustration::service_tests::the_text_of_the_slide_and_the_wish_stay_data_in_what_the_service_receives` (the request that the service received is inspected) |
| B8 | The full suites (see the evidence files). Tests that were changed: see below. |

### Choices the spec left open (default, can be changed)
- Gemini: one user message that holds the whole prompt (no `systemInstruction`, because some image models refuse it); `responseModalities` TEXT and IMAGE. A picture in `inlineData` or `inline_data` is read.
- OpenAI compatible: `{endpoint}/images/generations` (a `/chat/completions` or `/images/generations` tail of the address is replaced); the body is `model`, `prompt`, `n: 1`, with no `size`; `response_format: b64_json` only for a model whose name starts with `dall-e` (the newer models send the picture itself and refuse the field). A reply with a link and no picture is an error: a link is never fetched.
- The messages of a failure are written by the app and name the service ("My Gemini: ..."); no word of what the service answered is shown. The page shows the message as it is, in English, whatever the language of the deck, for a service that is not Claude Code.
- The picture check also refuses a side of more than 16,384 pixels, and a PNG whose CRC does not fit. A JPEG is read by its markers, as the picture of a screen frame is.
- A yes on the card counts for the price that it showed: a connection whose price changed asks again.
- A service whose key is missing is listed, marked and not offered; the engine lets it be saved (the call says what is missing, before anything is sent).
- The Illustration section's rule "no file-format word" (`illustration-settings.spec.js`) now allows the two phrases of the spec: "(SVG only)" and "Claude makes drawings (SVG) only."
- The failure code of a limit of a paid account is the code of the service (`quota`); a limit of a subscription (Codex) is `subscription_limit`.
- The Codex call: B-D3 = A of the owner allowed its image tool and a file written in a new empty folder. B3 was first built that way (`bf38f22`: write sandbox and shell, to copy the picture into the folder), and then found that the image tool of Codex saves into its own home folder. The owner chose B-D3a = A on 2026-12-12 ("Tắt shell"): the shell stays off, the sandbox stays read-only, and the app reads the picture from `$CODEX_HOME\generated_images`. What holds the call to "nothing else" is now: no shell and no write (the flags of the text call), the list of item kinds of the stream (the image item only), the folder of the call that is new and empty, and a reading that takes one picture file of this call and writes nothing.

### Repair after the click path of the lead (B4, 2026-12-12)
- The words of Settings, section Illustration Image (tab, heading, lede, style names and hints, service label and hints, the notes about the subscription and about billing) are English whatever the language of the Settings, like the other tabs (owner: "Ảnh minh họa -> Illustration Image", and no Vietnamese interface for the new work). The Vietnamese table of this section is gone (`ILLUSTRATION_TEXT` in `ui\app.js` is one English table). Nothing was translated into Vietnamese.
- The words of the slide editor still follow the language of the deck (`ILLUSTRATION_EDITOR`), except that the editor message that names the Settings section names it "Illustration Image" in both languages.
- The hint under the service list follows the service that is chosen, at once and before anything is saved: Off, Claude Code, Codex, a paid connection (Gemini, OpenAI compatible), and a saved choice that cannot make pictures now each have their own sentence (`paintIllustrationChoice`).

### Hint rows for Gemini and OpenAI compatible (B5, owner 2026-12-12: "Có, thêm gợi ý")
- The Picture service list always shows Gemini and OpenAI compatible. When no connection of a protocol is saved, one disabled row stands in its place: "Gemini – add a connection in AI Analyzer" and "OpenAI compatible – add a connection in AI Analyzer" (English in both languages). With one or more saved connections of that protocol the hint row is not shown and the connections are listed, as "Gemini · <name> · <model>" and "OpenAI compatible · <name> · <model>". The order is Off, Claude Code, Codex, the Gemini rows, the OpenAI-compatible rows, whatever the order in which the connections were saved.
- A hint row has the value `hint:gemini` or `hint:openai`, which is no connection id: it cannot be clicked, a choice that a script forces on it is put back to the saved choice at once, and the engine refuses such a value, and the bare names `gemini` and `openai`, if they are posted (422 and 409). A hint row is no ready service: the hint "No picture service is ready…" is still said when the two tools are missing.
- A connection that is saved or removed in AI Analyzer is in the list, or gone from it with its hint row back, at once, without a reload of the page (`loadSettings` draws the list again after each save and each removal); a test follows it through the tabs.
- Order of the Settings menu (owner, 2026-12-12: "đặt tab Illustration Image xuống dưới tab AI"): Defaults, Slide looks, AI Analyzer, Illustration Image, Transcription, Library and tools. The panels in `ui\index.html` are in the same order as the links, so that the order of the keyboard (Tab) and of the page is the order of the menu.

### Not verified (no real call was made)
- Any real request: the names of the models, the exact request and reply of Gemini and of an OpenAI-compatible image API are taken from their documents as the spec says; nothing was sent.
- Codex: that its image tool, in `exec` mode with these flags (read-only sandbox, shell off, `features.image_generation=true`), makes a picture when it is asked in the prompt, and saves it below `$CODEX_HOME\generated_images`; that the stream reports its work as an item of the type `image_generation`, and with which field the file path (the code reads `saved_path`; the types and fields come from the strings of the installed binary, version 0.172.0; a stream with another item type ends the call safely as `lockdown_failed`, and a stream with no path falls back to the one file made after the start); that `--ephemeral` and `--ignore-user-config` do not stop the image tool or its saving; that a file shows its creation time to the app (the rule "made after the start" uses it, and the time of the last change when the system gives none). The first real call will show each of these.
- Quality, time and price of every service (owner: no measurement).
