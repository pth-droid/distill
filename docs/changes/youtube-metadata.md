# Change: youtube-metadata (draft spec)

Status: M1, M2 and M3 APPROVED by the owner on 2026-12-09 as recommended below. M4 APPROVED the same day with a different answer than the first recommendation: show a label in the slide footer ("M4. ok hiển thị nhãn ở chân slide"). All decisions are closed. No build task is assigned yet: this change starts after `data-charts`.
Written 2026-12-09 by the lead from the code at `1c6697d`. First of three later modules; order proposed: youtube-metadata, video-analysis, ai-illustrations.

## Goal
For a YouTube source, use the data that `yt-dlp -J` already returns and that the app drops today. The piece gets better section boundaries, correct names and terms, and a clear source card. No AI call is added and no video is downloaded.

## What exists today (read from the code)
- `downloader::video_info` runs `yt-dlp -J --skip-download` once per link (`engine/src/downloader.rs:105`).
- From that JSON the app reads only: `subtitles`, `automatic_captions`, `title`, `language`, `channel`/`uploader` (stored as `author`), `thumbnail` (stored as `thumbnail_url`).
- Not read: `description`, `chapters`, `duration`, `upload_date`, `heatmap`, `tags`.
- `author` and `thumbnail_url` are stored in `source.json` but no stage and no screen reads them.
- Chapters of a piece are computed from the text (`engine/src/chapters.rs`: 8 minutes or 7,500 characters per chapter, 12 at most).
- The model sees only `id`, `text`, `speaker` of each snippet (`models.rs`, `semantic_snippet`).
- The reader page blocks remote pictures (`img-src data:`). `PRODUCT.md:52` says no thumbnails are stored and cover art must be made in the app.

## Proposed behaviour
1. Store in `source.json` `metadata`: `duration`, `upload_date`, `author`, `author_chapters` (start, end, title), `description` (length capped), `most_replayed` (the top parts of the heatmap). The content hash covers snippets only, so saved work for old pieces stays valid.
2. Author chapters: when the video has at least three author chapters that cover the video, the piece uses them as its chapters (titles and boundaries). Otherwise the piece keeps today's computed chapters.
3. Spelling hints: names and terms from the title, the chapter titles and the description go to the extraction stage as "possible spellings". They can correct a mis-heard word. They cannot add a fact: every idea must still quote the transcript.
4. Source card on the page and the first slide: channel, upload date, length, a link to the video. Text only.
5. Most-replayed label (M4): a slide already shows its source time in the footer. When the time range of a slide overlaps one of the most-replayed parts of the video, the footer adds the short label "Được xem lại nhiều" (English pieces: "Often replayed"). The parts that count are the highest peaks of the heatmap, at most five per video and only peaks clearly above the video's average; Y0 fixes the numbers. The label states viewer behaviour, not importance. A video without the data, and every imported source, shows no label. `most_replayed` is also stored for the video-analysis module.

## Non-goals
- No thumbnail or cover picture (keeps the rule in `PRODUCT.md`).
- No comments, no channel data, no playlist data.
- No fact taken from the description into the piece.
- No change for imported text, audio or video files.

## Decisions for the owner
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| M1 | Author chapters replace computed chapters when present? | Yes, with the rule in point 2 | The author knows the structure; the fallback keeps today's result |
| M2 | May the description reach the model? | Yes, only as spelling hints, capped at 2,000 characters, links and promotion lines removed | Descriptions carry correct names; they also carry adverts and can carry text written to steer a model, so they are data, never instructions and never evidence |
| M3 | Show the thumbnail as a cover? | No | Keeps `PRODUCT.md:52`; a remote picture cannot load in the page, and storing it adds a copyright question |
| M4 | Show "most replayed" marks to the reader? | Owner decision: yes, as a label in the slide footer (point 5). A "video map" slide and silent use were not chosen | Uses the place the slide already has for its time; no new layout; slides without data do not change |

## M2 safeguards (text written by a stranger must not steer the model)
The description, the title and the chapter titles are written by the video's author. They are data. Five layers, each checked by code, not by trust in the model:
1. **Narrow channel.** The model never receives the description as text. Code takes candidate terms from it: short phrases (at most 40 characters each, at most 40 terms), no sentences, no links, no hashtags, no e-mail addresses. A long instruction does not fit through this channel.
2. **Marked as data.** The terms go into the request as a data field named for its use ("possible spellings from the video's author"), apart from the app's own instructions. The app's instruction says they are spellings only.
3. **Similarity gate, after the model answers.** A term from the description may appear in the piece only if the transcript has a word or phrase that is close to it (same sound or a small spelling difference) in the passage the idea cites. A term with no close match in the speech is removed, and the idea keeps the transcript's wording.
4. **Evidence stays the transcript.** Every idea must still quote its source passage exactly (existing rule). A hint is never a quote, so a "fact" that exists only in the description has no evidence and is rejected by the existing checks.
5. **Audit and switch.** The piece records each corrected term (transcript wording, corrected wording, "from the video description") and shows the count to the reader. A setting turns the hints off.
What already limits the damage: the model has no tools in this pipeline and can return only data in a fixed shape; the page loads nothing from outside.
Remaining risk: an author can suggest a wrong spelling that is close to a spoken word. The effect is limited to the spelling of that word, and the audit list shows it.

## Y0 result (2026-12-09, measurement agent, read only; data in the session scratchpad `y0\`)
22 public videos (vi and en; lecture, tutorial, talk, podcast; 5 min to 8 h), fetched anonymously with the app's bundled yt-dlp 2026.12.06 and the engine's own arguments (`--no-playlist -J --skip-download --no-warnings`). No error, rate limit or bot check. One IP, one day: a sample, not a rule.
- Today the engine reads only `language`, captions, `channel`/`uploader`, `thumbnail`, `title` (`engine/src/downloader.rs:105-155`, `:165`, `:495-516`). It discards `description`, `chapters`, `duration`, `upload_date`, `heatmap`.
- Always present (22/22): title, duration, upload_date, channel, view_count. Description 21/22. Chapters 15/22. Heatmap 15/22; none of the 7 videos with 43,692 views or fewer had one. `language` was null for one Vietnamese video and "en-US" for some.
- **M1.** All 15 chapter lists have at least 4 chapters and start at 0, so "covers the video" filters nothing. In 5 of 15 lists no start time appears in the description: probably chapters made by YouTube, not by the author (inference). Shortest chapters 3 s, 14 s, 15 s. One 8-hour video has 44 chapters (today's cap is 12). Some chapters are promotion or filler ("Intro", "Outro", "Coming Up", an advert for the author's courses).
- **M2.** Description 0 to 3,517 characters, median about 1,344; 8 of 22 over 2,000. A rough extractor found 0 to 52 candidate terms per video (one video over 40, from a supporter name list); about half useful (estimate). Lines to remove first: links, e-mail, `@handle`, hashtag-only, timestamps, credit and supporter blocks. A keyword filter can remove good text ("course" matched "Coursera"): filter by line shape, not by promotion words.
- **M4.** The heatmap always has 100 points, normalised 0 to 1. The opening 5% is higher than the rest in only 5 of 15 videos. A rule of "k × mean" alone marks too much when the baseline is low (one podcast: mean 0.058).

Numbers the lead sets from Y0 (defaults, can be changed):
- M1: use the chapters only when there are at least 3, the first starts at 0, and every start time is a timestamp in the description (proof that the author wrote them). Otherwise the computed chapters.
- M2: caps stay (2,000 characters, 40 terms, 40 characters each). Line-shape filter as above; drop single-syllable Vietnamese words and generic headings.
- M4: ignore the first 5%; a part counts when its value is at least max(2 × mean of the rest, 0.6); merge parts closer than 2% of the duration; keep at most 5, highest first. In the sample this marks 0 to 4 parts per video (median 2) and at most 7% of the video.
- `language`: treat a null value as unknown and "en-US" as "en".

M5 and M6 APPROVED by the owner on 2026-12-09 as recommended ("M5 có", "M6 ok"):
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| M5 | Author chapters shorter than 60 s, and lists longer than today's cap of 12 | Merge a chapter under 60 s into the next one; when more than 12 remain, merge neighbours until 12 remain, keeping the author's titles of the first chapter of each group | Keeps the cap that the rest of the pipeline was built for; 60 s is not tested |
| M6 | Filler and promotion chapters ("Intro", "Outro", adverts) | Keep them as chapters; do not try to detect them | Detection by title words is fragile; a wrong removal loses content |

## Acceptance criteria (draft)
- AC-M1 A YouTube source with author chapters gives a piece whose chapters have the author's titles and start times.
- AC-M2 A YouTube source without author chapters gives the same chapters as today.
- AC-M3 A name that the captions spell wrongly and the description spells correctly appears correctly in the piece; no idea cites the description as evidence.
- AC-M4 A description that contains an instruction to the model does not change the piece (fixture with such a text).
- AC-M5 The page and the first slide show channel, date and length. An imported source shows no such card.
- AC-M6 A piece made before this change opens and re-renders unchanged.
- AC-M7 For a video with heatmap data, the slides whose time range overlaps a counted peak show the label in the footer, in the deck, in the slide editor thumbnail and in PDF and PNG export; no other slide shows it. For a video without the data and for an imported source, no slide shows it.

## Tasks (draft)
| ID | Outcome | Evidence | Size / risk |
| --- | --- | --- | --- |
| Y0 | Measure: the yt-dlp JSON of 3 to 5 real videos (which fields exist, their size, chapters and heatmap coverage). Free; calls YouTube only | A short note with the numbers | small / low |
| Y1 | Metadata stored in `source.json`; old pieces unchanged | `cargo test` | small / low |
| Y2 | Author chapters used with the fallback | `cargo test`, Playwright | medium / medium |
| Y3 | Spelling hints in extraction, with the injection fixture | `cargo test` | medium / medium |
| Y4 | Source card on page and slide | Playwright, screenshots | small / low |
| Y4b | Most-replayed label in the slide footer, with the peak rule from Y0 | `cargo test`, Playwright, export test, screenshots | small / low |
| Y5 | Owner check on one real video | the built app | — |

## Cost and risk
- AI cost: no new call. The extraction request grows by the hints (at most about 2,000 characters per window).
- Risk: chapter titles written as jokes or adverts. The rule "at least three chapters that cover the video" reduces this; Y0 measures it.

## Not verified
- How often real videos carry `chapters` and `heatmap` (Y0).
- Whether one real extraction run completes on this machine: the live run of 2026-12-09 failed at extraction with DeepSeek (`docs/changes/data-charts.md`).

## Build start (2026-12-09)
All decisions M1 to M6 are approved by the owner; the numbers set from Y0 are the lead's defaults. The owner asked the lead to continue dispatching and to work autonomously. Branch `claude/youtube-metadata`, worktree in the approved sibling folder `distill-worktrees/youtube-metadata`, base `origin/master` at `4728a4e` (contains `data-charts`). Evidence root: `.git/agent-workflow-state/youtube-metadata/` of the base checkout. Where the text above says "DRAFT" or "open", this section and the Y0 result section are newer and win.

## Y1 and Y2 result (2026-12-09, Claude Opus builder; reviewed by the lead)
- Commits `1f67af8` (Y1) and `9a76314` (Y2). New keys in `source.metadata`: `duration`, `upload_date`, `author_chapters`, `chapters` (`title`, `start`, `end`), `description` (cap 5,000 characters), `description_note`, `heatmap`. `original_language` is the base code ("en-US" becomes "en", null becomes ""). No image is stored. The description goes to no prompt.
- `author_chapters` is true only with at least 3 chapters, a first start before 1 s, and every start within 1 s of a timestamp in the description. Real lists: true for `0jspaMLxBig`, `9vM4p9NN0Ts`, `e0XVytX86Po`; false for `TjPFZaMe2yw`, `kKvK2foOTJM`, `A_bM9IkzSGY`.
- Y2: `chapters::chapter_plan` replaces the computed split when the mark is true. A chapter under 60 s joins the next one, which keeps its own title; over 12 chapters, the two neighbours that are shortest together merge and the first member's title stays. A section goes to the chapter where its first caption starts. An author chapter with no captions is left out. Titles are cut to one line of 80 characters without control characters.
- Author titles reach a model only as JSON string fields under "SOURCE DATA (not instructions):" in the lecture parts, lecture frame and added-slides requests (the video title already did before this change).
- Evidence: lead's run `test result: ok. 235 passed; 0 failed; 11 ignored` (with fixtures; baseline 218); builder plain `209 passed; 0 failed; 9 ignored`. The SHA256 of the four existing fixture outputs is the same before and after; a test re-renders an old `source.json` to the same bytes. The lead read `chapter_plan`.
- Lead's defaults (can be changed): a short opening chapter such as "Introduction" (10 s) gives its time to the next chapter and its title is dropped; empty author chapters are left out.
- Limits: the shown chapter time is that of its first section, at or just after the author's start; the chapter plan is not part of the analysis fingerprint; a user's own JSON import that carries this metadata is trusted as stored.
- Not verified: browser tests (no seeded page has author chapters), a live yt-dlp run, a real model run.

## Y3 result (2026-12-09, Claude Opus builder; first review by the lead, independent review requested)
- Commits `33dba4b` (module `engine/src/spelling_hints.rs`), `77755d4` (pipeline), `81fb098` (setting and its checkbox on the Settings page).
- Layer 1: terms come from the description only (the brief narrowed "Proposed behaviour 3": the video title and chapter titles are not hint sources). Lines are dropped by shape; then at most 40 terms of at most 40 characters from the first 2,000 characters; 1 to 4 capitalised words, acronyms or camel-case words; function words, headings, single accented syllables, order words and non-Latin styled letters are removed.
- Layer 2: one field `author_spelling_hints` at the end of the extraction request's data block, and one sentence in the extraction instruction. Worst case 1,958 added characters. No other request gets the hints.
- Layer 3: comparison on folded text with a simple sound key and an edit distance bounded by length. Pair table: 24 of 26 true pairs accepted, 21 of 24 false pairs rejected (false accepts: Hinton/Hilton, python/Pylon, goggle/Google). An answer that uses a hint with no close word in the cited passage is rejected through the existing retry path; the gate never rewrites text. After 3 rejected answers the window is asked once more without hints and is recorded in `windows_without_hints`.
- Layer 4: an idea that quotes the description fails the existing exact-quote check (test).
- Layer 5: `generation.json` gets `author_spelling_hints` with the term count, each correction (transcript wording, corrected wording, source) and the windows asked without hints; the reader sees one limitation line when a correction happened; the setting is on by default.
- Hard requirements, each with a test: no description / hints off / imported file / old source give identical prompts and outputs; a canary word in the description reaches no prompt; a hostile description (instructions in two languages, fake system block, 500 names) completes with exactly 40 terms sent and nothing from the description stored. Hints are part of the analysis fingerprint only when present.
- Evidence: lead's run `test result: ok. 251 passed; 0 failed; 11 ignored` (with fixtures; baseline 235); builder plain `225 passed; 0 failed; 9 ignored`; the four fixture hashes unchanged; `settings-cards.spec.js` 5 of 5.
- Cost effect to show the owner: a window whose answers fail the gate costs up to 3 extra extraction calls before the fallback.
- Residual risks: a wrong spelling close to a spoken word passes (shown in the audit list); Vietnamese tone marks are folded in the comparison; hint fragments still reach the model and can influence what it leaves out; an accepted spelling can be reused by later stages.
- Not verified: a real model run; a live yt-dlp run.

## Y4 and Y4b result (2026-12-09, Claude Opus builder; reviewed by the lead)
- Commits `a52aebd` (Y4) and `6920f8d` (Y4b).
- Y4: a text-only source card (channel, upload date, length, link built from the stored video id) on the page after the source line, and inside the details list of the first slide, where the exact length replaces the rounded minutes. Shown only for a non-imported source with a valid video id and a stored length or date.
- Y4b: `engine/src/most_replayed.rs` holds the M4 rule as named constants. Counts equal Y0: `0jspaMLxBig` 4, `TG9OI67kqRE` 3, `XG1W44qfbYY` 2, `Q7SDQtcqGiA` 2, `TjPFZaMe2yw` 0. A slide's range runs from the first start to the last end of the passages its ideas cite; the label "Được xem lại nhiều" / "Often replayed" stands before the times in the footer, with a tooltip that says it shows viewer behaviour, not importance. App-written slides never show it. The page's timeline view marks the matching sections. Nothing is written to `lecture.json`.
- Evidence: lead's run `test result: ok. 263 passed; 0 failed; 12 ignored` (with fixtures); builder plain `236 passed; 0 failed; 9 ignored`; `youtube-metadata.spec.js` `56 passed (53.1s)`; full browser suite `187 passed`, `18 failed` (the old loopback set). The 86 existing test pages are byte-identical before and after. The lead looked at `label-forest-dark.png` and `card-page-1280-dark.png`.
- Lead's finding F1: the page shows two lengths (the old line "Thời lượng nguồn" from the captions and the card's "Thời lượng" from YouTube) that can differ by seconds. To repair: one length on the page when the card shows.
- Limits: a slide that cites two far-apart passages has one wide range and can catch a peak between them (default kept, can be changed); the builder's test total is 205 against an expected 204, one test not explained.
- Not verified: a live yt-dlp run; a real model run; export through the app's dialog; real screen readers.

## Y3 independent review (2026-12-09): NEEDS_WORK
- A read-only reviewer found H1 (the gate accepts another real name or a reversed meaning), M1 (claims pass the term filter), M2 (the gate sees a hint in one written form only), M3 (cost up to about 4 times per window, no cap; a hint can still fail a piece), M4 (later edits not checked again; audit incomplete), L1 to L3. Full text: evidence folder `Y3\independent-review.md`. Repair task Y3r follows; until a second independent review passes, the setting's default is off (lead's temporary default; the owner approved "on" in M2 and decides again after the repair).

## Y3r repair result (2026-12-09, Claude Opus builder; first review by the lead, second independent review requested)
- Commits `70584e3` (H1), `fae1755` (M1), `39f0dc1` (M2, L3), `9ceee62` (M3), `7f4f8a0` (M4), `6ac5a22` (L1, L2), `763cf6d` (default off), `6be66ef` (F1).
- H1: word-by-word comparison; only mishearing-type differences; Vietnamese marks must agree when both words carry them. Reject list: 45 pairs, 0 false accepts. Keep list: 12 of 26 accepted; lost: Tengyu Ma, Gini Impurity, Andrew Ng, Geoffrey Hinton, JSON, Feinberg, Gradient Descent, Andrej Karpathy, Yoshua Bengio, Hugging Face, Python, Nguyễn Quốc Tuấn, Bách Khoa Hà Nội, Coursera. The reader sees each correction (up to 8, then "and N more").
- M1: only name shapes; folded list checks; a term is sent only when the transcript has a close word. The 15 review claims give no term.
- M2: the gate sees plural, split, hyphenated, joined, zero-width, full-width and Cyrillic/Greek look-alike forms.
- M3: the first gate failure of a window stops the hinted request; one request without hints follows; after 2 fallback windows the run sends no more hints. Worst case from the code, as reported: about 8 extra calls per run.
- M4: the corrections and synthesis steps get the same check through their own retry paths (at most 2 rejections per run); the audit lists every use as matched or unmatched; the reader gets a second line for unmatched uses.
- L1: a missing key counts as off; retry reads the current setting. L2: hints only for a job of kind "youtube" whose `source_downloaded` marker fits the saved source. L3: exemption computed once per hint per window.
- Default: off in the stored setting, new-job preferences and the checkbox. F1: one length on a page that shows the card.
- Evidence: lead's run of `cargo test --features test-fixtures` (line below in the commit message of this record); builder plain `255 passed; 0 failed; 9 ignored`; full browser suite `188 passed`, `18 failed` (the old loopback set); four fixture hashes unchanged.
- Product effect for the owner: the strict gate now corrects fewer than half of the real mishearings in the table.
- Not verified: a real model run; the real downloader writing the marker.

## Merge of master (2026-12-09, by the lead)
- Commit `94c589a` merges `origin/master` `6008770` (data-charts and slide-overflow). One conflict, `engine/src/renderer.rs`: both sides added tests at the same place; both groups are kept.
- Lead's runs on the merged tree: `cargo test --features test-fixtures` gives `test result: ok. 292 passed; 0 failed; 12 ignored`; `cargo test` gives `test result: ok. 263 passed; 0 failed; 9 ignored`; full browser suite `218 passed (6.6m)`, `18 failed` (lecture 2, looks 1, provider-hub 6, start 8, workspace 1; 18 `Parse Error` lines; the old loopback set).

## Y3r second independent review (2026-12-09): safe when off, NEEDS_WORK when on
- Verdict of the reviewer at `6be66ef`: safe to ship with the setting off by default (by reading: hints are never sent, the gate does not run, no audit line, the fingerprint does not change). Not safe to turn the default on.
- High: H1 the deck shows only the first 5 limitations and the hint lines come last, so a deck reader does not see them; H2 the closeness measure accepted 112 of 170 adversarial pairs (Vietnamese level-tone syllables match any tone; English sound classes join real words); H3 the gate rejects answers that copy the transcript ("can only" for hint "Canon"), which forces the fallbacks.
- Medium: M1 and M2 a hint can still make a piece fail (quote rewritten; attempt order in synthesis); M3 a stale mark hides a hinted window from the audit; M4 the audit records the hint, not the written form; M5 detection gaps and no check of presentation, figures, lecture, added slides, edits; M6 the term filter is a word list.
- Low: L1 bidi characters in the reader line; L2 a JSON import with a caption origin gets a source card and replay labels (provenance only); L3 reader lines in English only; L4, L5.
- Sound: the setting and the download marker; the term channel; escaping of the source card and replay label in every rendering path; no panic.
- Note outside M2: the video title (existing) and author chapter titles (Y2) reach prompts as data without a code check after the model; the reviewer names this a wider channel than the hints.
- Full text: evidence folder `Y3\independent-review-2.md`.
- Lead's reading: two repair rounds did not make the closeness idea safe; the measure is too loose for names and too strict for real mishearings at the same time. Decision M2 goes back to the owner (card H): ship without a way to turn hints on, or one more repair round, or remove the code.

## Owner decision H (2026-12-09)
- The owner agreed to release this version with the automatic spelling hints off and no way to turn them on ("đồng ý với cái việc là phát hành tạm thời phiên bản này đi và tiếp tục triển khai"). This replaces "default on" of M2 for this release. The hint code stays in the engine, unreachable from the app; the open findings of the second review stay open and are recorded in the evidence folder.
- Direction for a later, separate change (owner's words, not yet a spec): the reader corrects a wrong word in place while reading the slide or the page; a correction applies to that piece only; no word list is asked for before a run and no list is carried from one piece to the next, because a word that is right in one piece can be wrong in another.
- Task Y6 (last repair): remove the checkbox; the settings API and new-job preferences never store "on"; a JSON import always gets `origin: "import"` (review L2); an absurd duration shows no length (review L5).

## Y6 result and scope change (2026-12-09)
- The owner then decided that code which is not needed must not go to the app's main branch. So the hint code is not shipped behind a switch: it is removed from this branch and kept on the local branch `claude/spelling-hints-parked` (`0d5c884`, not pushed).
- Commits: `fffe990` (removal: a combined revert of the ten Y3 and Y3r commits; `engine/src/worker.rs`, `ui/app.js` and `ui/index.html` are again identical to master), `ce23afc` (a JSON import always gets `origin: "import"`; test that the extraction request equals master's and that the stored description reaches no request), `11646a7` (a length outside 1 s to 24 h shows no length and gives no replay parts), `581deef` (browser test: Settings offers no spelling control).
- What this release contains: Y1 (stored metadata), Y2 (author chapters), Y4 (source card), Y4b (replay label), F1 (one length on the page). Sections above about Y3 and Y3r describe work that is not in the release.
- Lead's runs at `581deef`: `cargo test --features test-fixtures` gives `test result: ok. 263 passed; 0 failed; 12 ignored`; `cargo test` gives `test result: ok. 234 passed; 0 failed; 9 ignored`; the search for hint identifiers in `engine`, `ui`, `tests_app` finds one comment line in a test. Builder: full browser suite `218 passed (5.2m)`, `18 failed` (the old loopback set).
- Correction: the two fixture hash prefixes `b1c0524f` and `1004dd49` quoted in earlier sections came from a builder's report and are not printed by any test; the four values the tests print are the same before Y6, after Y6 and on master.
- Limits kept open: a JSON import that carries `author_chapters: true` with chapters still follows those chapters (the M1 proof is computed at download, not re-checked at import); author chapter titles reach lecture prompts as data without a code check after the model.
- Not verified: a live yt-dlp run; a real model run; export through the app's dialog.
- Status: READY_FOR_PR at `581deef` by the owner's "phát hành tạm thời phiên bản này đi" (2026-12-09).
