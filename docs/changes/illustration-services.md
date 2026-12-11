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

## 7. Not verified

- The model names and the exact request formats of Gemini and OpenAI-compatible picture services are taken from their public documents at build time; no real call is made in tests.
- How the Codex tool makes a picture is not checked yet (B3 starts with it, without a paid call).
- Quality, time and price of every service (owner: no measurement).
