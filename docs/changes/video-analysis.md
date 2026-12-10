# Change: video-analysis (draft spec, revision 2)

Status: APPROVED for measurement. The owner decided V1, V2 and the "do not ask again" tick on 2026-12-09, then approved V3 to V8 as recommended ("Chốt V3–V8"). Next: task V0a (free). Task V0b needs a paid budget that is NOT approved yet; the lead asks for it with numbers after V0a. No build task starts before V0 fixes the numbers. A check that sends a picture to the Codex or Claude Code CLI is a real model call and needs its own approval; it is not part of V0a. No build task is assigned.
Revision 2 written 2026-12-09 by the lead, after the owner gave seven reference videos and after they were measured (metadata and storyboards only). Revision 1 aimed at lectures and screen tutorials in general; revision 2 aims at the kind of video the owner uses. Third module in order: `youtube-metadata` first (chapters and replay data help targeting), then this.

## The owner's videos (measured 2026-12-09, read only; nobody watched them)
- Links: `BDmDnxz-y44`, `Adh8Nvv5FEY`, `rUmGWfJthUk`, `iskwfStTslw`, `2kLlhqfVs5I`, `BWGGl5OvwwY`, `PcbSbd3X89Y` (all `https://www.youtube.com/watch?v=<id>`).
- All seven: Vietnamese; finance, economics or AI-business explanation; 19 to 61 minutes (median 32:24); 1080p or more. All have automatic Vietnamese captions; none has manual captions. Chapters: 3 of 7. Replay data: 1 of 7.
- Kinds: 1 interview (talking heads); 2 studio finance shows with tables, charts and b-roll; 2 narrated slide / infographic explainers with big numbers and charts; 1 talk to camera with slides and tables; 1 long documentary-style explainer with charts, maps and web screenshots. No screen tutorial, no whiteboard.
- In 5 of 7 the screen shows numbers, tables and charts that the speech may only partly say.
- Every video has free storyboard sheets (largest level 320x180, about one frame per 10 seconds) that need no video download.
- Data: session scratchpad `v0\`.

## SPEC REVISION 4 (APPROVED by the owner 2026-12-10: "Chốt, bắt đầu xây", with F1-F5 as recommended and the four additions of the F0 result): take figures and content from the screen, with faithfulness guaranteed by code
Owner, 2026-12-09, after reading revision 3: "nếu chỉ đối chiếu thêm số thì có vẻ không làm improve quality lắm" and "cần lấy số, cần lấy nội dung, nhưng cần đảm bảo nội dung trung thực". Revision 3 (verify only) is therefore NOT chosen; it stays below as history. Revision 4 returns to the goal of revision 2 (screen content enters the piece) and adds the guarantees that the A/B check showed to be missing. The owner's principles stand: accuracy and faithfulness first; "không đoán, không tự bịa". Unchanged from revision 2: the cheap storyboard look and early stop, fetching, the cost card with the tick "Không hỏi lại", the providers of the Settings tab (V1), deletion of clips and frames.

### What went wrong in the A/B check, and the guarantee that answers each point
| Seen in the check | Guarantee in revision 4 |
| --- | --- |
| Screen snippets between captions broke the evidence rule; as a block at the end they became a chapter of their own | G1 Own track: a screen snippet belongs to the caption span of its moment and is not in the caption sequence |
| The deck with screen content lost parts of the argument (Vietnam part, three signals) | G2 Additive: the speech piece is made first, as today; screen content can only be added to it |
| "100 tỷ NDT ... bù lỗ" although "Bù lỗ" was struck out on the slide | G3 Struck-out and negated text is flagged by the reader of the frame and cannot be quoted as a statement |
| Risk of guessed or completed values | G4 Verbatim: every figure and every quoted wording taken from the screen is found, character for character after separator normalising, in the printed text of the cited frame; if not, it is dropped |
| The reader cannot check a screen detail | G5 Every screen detail carries "Từ màn hình, mm:ss" and opens the original frame |

### Who guarantees faithfulness (owner, 2026-12-09, on reading this draft)
"người đọc biết sai chính tả thôi chứ không biết sai nội dung được": the reader can notice a spelling error, not a content error. Consequences: (1) the app, by code checks, carries the whole guarantee; nothing is shown "for the reader to judge"; a statement from the screen that the code cannot verify is dropped. (2) G5 (label and original frame) is openness, not a guarantee, and is not counted as one. (3) The rule "the reader decides" of revision 3 (K1) is withdrawn. (4) The acceptance bar is zero wrong or inverted statements from the screen in an independent count (F0 and AC-F13), not "the reader can check".

### Behaviour (rev 4)
1. **Look, early stop, fetch** as in revision 2. Targeting uses the storyboard and the captions only (stable slide-like stretches; repeat check; caps F3). The last 10 s are not fetched.
2. **Reading.** One frame per call, the answer bound in code to its frame and second. Forced schema: kind; title; items, each with verbatim printed text, label, number and unit when it is a value, flag "struck out or negated", flag "not read with certainty". Only printed text is returned: no value estimated from the shape of a chart, no completion of cut or small text (under about 9 px: not certain). Items flagged uncertain do not become source. Struck-out items are kept, marked "[gạch bỏ]".
3. **Screen track (G1).** Each read frame becomes one screen snippet with its second, `timing_basis: "screen"`, outside the caption sequence. The evidence rule is extended: an evidence entry cites either a contiguous caption span (as today) or exactly one screen snippet. Nothing else in the rule changes.
4. **Speech piece first (G2).** Extraction, review and synthesis run from the captions exactly as today. Their output is fixed before the next point.
5. **Screen pass (G2).** One further pass receives, per section of the piece, the ideas of that section and the screen snippets whose second lies inside the section's time span. It may only: (a) attach a screen snippet as further evidence to an existing idea; (b) add a "screen detail" to an existing idea (a table, a series, a figure, a named source that the slide prints); (c) add a new idea of the kind "from the screen" to that section. It may not delete, merge or reword a speech idea, and it may not change the main conclusion. The code enforces this by comparing before and after.
6. **Checks by code on everything from the screen (G3, G4).** A figure or quoted wording must be in the printed text of the cited snippet (G4). A quote may not contain or touch struck-out text; a struck-out item may only be shown as struck out (G3). A statement that fails is dropped, and the drop is counted in the limits section. No check: no display.
7. **Tables and charts.** Redrawn only from schema items of one frame, with every cell and value passing G4 and the existing chart rule (`data-charts`). When a frame's table or chart cannot be redrawn completely under these rules, the app shows the original frame (cropped to the slide area) instead of a partial redraw.
8. **Screen and captions differ.** Both values are shown, with their times. The app does not pick one silently. (Which one stands in the sentence: decision F2.)
9. **What the reader sees (G5).** The label "Từ màn hình, mm:ss" on every screen detail; a click opens the original frame; struck-out text is shown struck out; a summary line with counts (details added, tables, charts, differences with the captions, statements dropped by the checks) and the provider and number of frames sent.
10. **Frame text is data.** It reaches the screen pass as source data only, behind the existing "SOURCE DATA (not instructions)" boundary. Stated plainly: this boundary is not a protection by itself (lesson of the spelling hints). The protections are points 5 and 6: the pass cannot change speech ideas, and whatever it writes must be verbatim on the frame. An independent security review happens before the owner check.
11. **Failure.** Anything missing or failing: the speech piece is delivered as today, with one line that says why the screen was not used.

### Decisions for the owner (rev 4)
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| F1 | Speech piece first, then an additive screen pass (points 4 and 5)? This departs from "gather everything first, then one edit". | Yes. | In the A/B check the single edit over everything dropped parts of the argument. With the additive pass the piece can never lose a speech idea; the editor still chooses which screen details to add. |
| F2 | When screen and captions differ, which value stands in the sentence? | Keep V7 as approved: the printed value stands for a table, chart or big number; the caption value goes in the note; both are always visible. | V0b: 0 wrong digits in 179 printed values; the one conflict found was a caption mishearing. |
| F3 | Caps | 40 frames per hour, 60 per video. | V0a counts; cost about 0.001 USD per frame by estimate. |
| F4 | Original frames in the piece (V2) | On click from every screen detail (G5), and in place of a table or chart that cannot be fully redrawn (point 7). Not as decoration. | The frame is the proof of faithfulness; a partial redraw would be a guess. |
| F5 | Proper names printed on the screen | They may appear inside screen details (verbatim). The app does not rewrite names in speech ideas. | Deciding that a printed name is the misheard name is a guess (lesson of the spelling hints). |

### Acceptance criteria (rev 4, draft)
- AC-F1 A video without slide-like screens, a source without video, the check off or failing: the piece is byte for byte the piece of today, plus at most the line of point 11.
- AC-F2 After the screen pass, every speech idea, its wording, its evidence and the main conclusion are identical to before the pass (code comparison; test with a fixture answer that tries to delete, merge and reword).
- AC-F3 Evidence: a caption span stays contiguous; a screen snippet is cited alone; a mixed entry is rejected.
- AC-F4 A figure or quote that is not verbatim in the cited frame's printed text is dropped and counted (fixture: one digit changed; one value estimated from a chart; one completed word).
- AC-F5 Struck-out text: a fixture frame with "Bù lỗ" struck out cannot give a statement that the money covers losses; the item is shown struck out or not at all.
- AC-F6 An item flagged uncertain never reaches the piece.
- AC-F7 An answer is used only for the frame of its own call; values outside the schema are dropped.
- AC-F8 A table or chart is redrawn only when complete under the rules; otherwise the original frame is shown; never a partial redraw.
- AC-F9 Every screen detail shows the label and opens the right frame at the right second.
- AC-F10 Screen and captions differ: both values visible, the rule of F2 applied, the count in the summary line.
- AC-F11 Hostile frame text changes nothing outside its own screen detail; independent review finds no path from frame text to a speech idea, the conclusion, a setting or a tool.
- AC-F12 Cost card, tick, caps, deletion of clips and frames (as revision 2).
- AC-F13 Clean comparison on the owner's video `2kLlhqfVs5I`, one pinned model for both runs: an independent count finds no wrong or inverted statement from the screen, no speech idea lost, and lists what the screen added. Needs its own owner approval. The owner then compares the two pieces.

### Tasks (rev 4, draft; none started)
- F0 Proof before the build, outside the product: take the finished speech piece of run A and the 55 existing Haiku readings, run the screen pass of point 5 once as a script (one real model run: needs owner approval), apply the checks of point 6 by script, and have an independent judge count wrong statements and useful additions. If the result is poor, stop here.
- F1 Screen track and the extended evidence rule; reading schema with the two flags (fixture provider).
- F2 Storyboard look, early stop, targeting, fetching.
- F3 Picture path of the providers, cost card with the tick, one frame per call, binding.
- F4 Screen pass with the before/after comparison; checks G3 and G4; drops and counts.
- F5 Page and deck: label, original frame on click, struck-out display, redraw-or-frame rule, summary line.
- F6 Independent security review, then AC-F13 (owner approval), then the owner check.

### Not verified (rev 4)
- That the additive pass gives a better piece. F0 is the first evidence; AC-F13 the second.
- That a picture model flags struck-out text reliably: not measured on any frame. If it does not, G3 does not hold and screen details must be limited to values and table cells.
- That forced-schema output fills the fields (V0b: 51% with instructions only).
- Picture models other than Claude Haiku. Videos other than the three measured.

## SPEC REVISION 3 (2026-12-09, NOT CHOSEN by the owner; history): the screen verifies, it adds nothing
This section replaces the Goal, Proposed behaviour, Steps, Non-goals, Acceptance criteria and Tasks of revision 2 below. Revision 2 and all measurements stay below as history. Reason: the A/B check (one video) did not show a better piece when screen content was added, and it showed one inverted claim made from slide text; the owner then set two principles: accuracy and faithfulness first; "không đoán, không tự bịa".

### Goal (rev 3)
The piece is made from the speech exactly as today. Afterwards the app checks the figures of the piece against the figures printed on the screen at the same moment, and tells the reader the result. The screen adds no idea, no chart and no sentence. Success is counted: fewer wrong figures left unmarked, and no new error caused by the check.

### Behaviour (rev 3)
1. **Cheap look and early stop** (unchanged from rev 2, points 1 and 2; measured in V0a). No slide-like screen: stop, no cost, message "Video không có số liệu in trên màn hình để đối chiếu".
2. **The piece first.** Extraction, review and synthesis run as today, from the captions only. Nothing from the screen enters any prompt of these stages.
3. **Claims to check (code, no model).** The app lists each number in an idea, with its unit when the idea states one, and the time span of the snippets that the idea cites.
4. **Targeting (code, no model).** A frame is fetched only where a claim exists: the slide-like stable stretches of the storyboard inside the window from 25 s before to 15 s after the claim's span (the window used in V0b). A slide that comes back is read once. No claim with a number: no frame. Caps: decision K3. The last 10 s of the video are not fetched (V0b: both failures were there).
5. **Reading (picture model).** One frame per call; the answer is bound in code to its frame and second. The answer is forced into a schema: a list of printed values, each with its verbatim text, the number, the unit, a flag "struck out or negated", and a flag "not read with certainty". The model is told to return only what is printed: no value estimated from the shape of a chart, no completion of cut or small text. Text under about 9 px high is treated as not read with certainty (V0b).
6. **Matching (code, no model, no judgement of meaning).** For each claim, against the certain, not struck-out values of its frames:
   - **Khớp**: the same number after normalising separators, with a compatible unit; or the claim equals the printed value rounded to the claim's own precision (for example "9,5%" against "9,52%").
   - **Khác**: no value is "Khớp", and the frames show at least one value with the same unit. The app does not decide that they are the same quantity.
   - **Không thấy**: every other case, including an unreadable or struck-out value.
7. **What changes in the piece.** The text of the piece is never changed by this step (decision K1). "Khớp": a small mark on the figure, "Khớp với màn hình, mm:ss". "Khác": a neutral note on the idea, "Phụ đề tự động: 13. Màn hình lúc 0:10 ghi: 9/10; 9,52%; 84,55%.", with a time link; no statement about which one is right. "Không thấy": nothing. One summary line in the limits section: "Đã đối chiếu N con số với màn hình: X khớp, Y khác, Z không thấy trên màn hình", with the provider and the number of frames sent.
8. **What reaches the page from a frame.** Only numbers, units and the time. No free text from a frame is shown or sent to any later model call in this step. Values are escaped like any text.
9. **Cost approval** (unchanged, rev 2 point 10 and the owner's decision on the tick "Không hỏi lại"). Provider: decision V1 (the providers of the Settings tab), unchanged.
10. **Failure.** When FFmpeg, the storyboards, the picture connection or the approval is missing, or a call fails, the piece is delivered as today with one line that says the check did not run and why. Clips and frames are deleted after the job.

### Decisions for the owner (rev 3)
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| K1 | When the screen shows another number, does the app change the text of the piece? | No. The app shows both and the reader decides (and can correct in place when that change exists). This replaces V7 for now. | To change the text the app must decide that the two numbers are the same quantity. Code cannot know that, and a model would guess. |
| K2 | Proper names (companies, people)? | Not in this step. | Deciding that a printed name is the misheard name is the same problem that made the spelling hints unsafe (sound similarity cannot decide identity). Later, together with correction in place. |
| K3 | Caps | 40 frames per hour of video, 60 per video (V0a; cost about 0.001 USD per frame by estimate). | Claim-driven targeting will often use fewer; the cap is the upper limit. |
| K4 | Does a piece without any "Khớp" or "Khác" say so? | Yes, in the summary line only. | The reader must know the check ran and found nothing to compare. |
| K5 | Original frames and redrawn tables (V2) | Deferred, not part of this step. | They add content; this step only verifies. |

### Non-goals (rev 3)
New ideas, charts, tables or pictures from the screen. Changing transcript or piece text. Proper names. Imported video files without storyboards (later step). Any use of frame text in a prompt.

### Acceptance criteria (rev 3, draft)
- AC-K1 With the check off or impossible, the piece is byte for byte the piece of today, plus at most the one line of point 10.
- AC-K2 No prompt of extraction, review, synthesis, presentation, figures or lecture contains anything read from a frame (test on the recorded requests).
- AC-K3 Fixture: an idea says "9,5%" and the frame prints "9,52%": mark "Khớp" with the right time. Fixture: the idea says "13", the frame prints "9/10" and "10": note "Khác" with both, text unchanged.
- AC-K4 A struck-out value and a value flagged uncertain never produce "Khớp".
- AC-K5 An answer is used only for the frame of its own call; a fixture provider that returns the answer of another frame is rejected.
- AC-K6 A value that the model answer gives outside the schema, or a number not present in the answer's verbatim text, is dropped.
- AC-K7 Frame text that reads like an instruction changes nothing: only numbers, units and times leave the reading step (hostile fixture; independent review before the owner check).
- AC-K8 No paid picture call before a yes on the cost card, unless the tick "Không hỏi lại" is set; the piece states frames sent and provider.
- AC-K9 A talking-heads fixture stops after the storyboard look with the message; no clip, no call.
- AC-K10 Caps hold; clips and frames are gone after the job; an idea without a number causes no fetch.
- AC-K11 On the owner's video `2kLlhqfVs5I`, with one model pinned: the check adds no wrong statement to the piece (independent count), and the count of "Khớp", "Khác", "Không thấy" is reported. This run needs its own owner approval.

### Tasks (rev 3, draft; none started)
- K0 Free replay, no model call: run the matching rule of point 6 over what exists already (the ideas of run A and the 55 Haiku readings of the same video). Output: counts of Khớp / Khác / Không thấy, every "Khác" listed, and how many are noise. This decides whether the rule is worth building. Fix the rule from this data before K1.
- K1 Storyboard look, early stop, claim list and targeting (code only; fixtures).
- K2 Picture path of the providers, cost card with the tick, one frame per call, schema-forced answer, binding and drops (fixture provider; no real call).
- K3 Matching, the marks and notes on the page and the deck, the summary line.
- K4 Independent security review (read-only reviewer, not the builder), then the clean check AC-K11 (owner approval), then the owner check.

### Not verified (rev 3)
- That the rule of point 6 gives useful "Khác" notes and little noise (K0 measures it, free).
- How often automatic captions mishear a figure: V0b saw 1 conflict in 51 said values on three videos. The benefit per video may be small.
- That a provider's forced-schema output fills the fields (V0b used instructions only: 51% in fields).
- The struck-out flag: not measured on any frame yet.
- Picture models other than Claude Haiku.

## Goal
For a Vietnamese explainer video, the piece gains two things from the screen:
1. **Content the speech does not say**: the rows of a table, the values of a chart, a big number on a slide. Each is marked "Từ màn hình" and linked to its second in the video.
2. **A check on what the captions heard**: automatic captions hear numbers and names wrong. When the screen at the same moment shows a different number or spelling, the reader sees both and sees that they differ.

The module serves YouTube links and imported video files.

## What exists today (read from the code at `1c6697d`; re-check before the build)
- Only speech is used. The video stream is never downloaded (`engine/src/audio.rs:452`). FFmpeg is used for audio only and is found on the machine, not shipped.
- No provider path in the app sends a picture to a model today (the DeepSeek API itself accepts pictures on `deepseek-flash`). No cost estimate exists; the app has only yes/no approvals for paid use.
- Pages and slides cannot show a raster picture.
- Since `data-charts` (merged): a chart is drawn only when each number is stated in a cited idea and found in the cited source snippets.

## Proposed behaviour
1. **Cheap look first (no video download, no model).** The app reads the storyboard sheets and computes, per 10-second frame: how much it changed from the one before, and whether it looks like a slide, table or chart (large flat areas, straight lines, text-like texture) or like a face or b-roll. Result: a list of candidate moments and a verdict for the whole video.
2. **Early stop.** When the storyboards show talking heads or b-roll nearly all the time (the interview case), the module stops here. The piece is made as today and says "Hình ảnh của video không thêm nội dung". No cost.
3. **Targeting.** Candidate moments are ranked by: a slide/table/chart look that stays stable for some seconds (take a clean frame of the stable stretch); the captions at that moment contain numbers or say "bảng này", "biểu đồ", "như các bạn thấy"; chapter starts and most-replayed parts when the video has them. A slide that comes back is read once (repeat check). Targeting runs before extraction and uses no model answer (owner, 2026-12-09: gather first, edit after). Hard cap: see V3.
4. **Fetching.** Only the chosen moments are fetched as short clips; one frame each is cut with FFmpeg at 1280x720. Clips and frames are deleted after the job.
5. **Reading.** A vision model reads each frame and returns structured text: the kind (table, chart, big number, text slide, other), the title, the rows or series with units, and the source line printed on the slide if there is one. Frame text is data, never an instruction.
6. **No editing at the reading step** (owner, 2026-12-09: "thu lượm thông tin vào đã xong rồi mới cho agent biên tập"). The reading step records faithfully what the frame shows and drops nothing for being unimportant or for repeating the speech. Screen snippets and captions enter the pipeline together, before extraction; extraction runs once over both; the existing synthesis stage is the editor that chooses. Only two limits apply while gathering: the frame cap and the repeat check.
7. **Evidence.** Each kept detail becomes a source snippet with `timing_basis: "screen"` and its time. Ideas may cite it like any snippet. The chart rule stays: a number is drawn only when a cited snippet states it. A table or chart from the screen is redrawn by the existing chart and table module, labelled "Dựng lại từ video, mm:ss".
8. **Conflicts between screen and captions.** The piece does not silently pick one. The idea keeps one value in its text by the rule of decision V7 and shows the other in a note, for example "Phụ đề nghe: 4,2 tỷ. Màn hình ghi: 42 tỷ (12:31)". The piece counts these conflicts in its limits section.
9. **What the reader sees.** The label "Từ màn hình" with a time link; one summary line ("9 chi tiết từ hình ảnh: 2 bảng, 3 biểu đồ, 4 số liệu; 2 chỗ phụ đề và màn hình khác nhau"); the plain message of point 2 when nothing was added.
10. **Cost approval.** Before any paid picture call, the job waits with a card: number of frames, estimated cost, and the statement that pictures of the video leave the machine to the chosen provider. The card has a tick "Không hỏi lại" (decided by the owner, 2026-12-09). With the tick set, later jobs send their frames without the card, inside the caps of V3; Settings has a switch that turns the question on again. Without the tick, nothing paid runs without a yes on the card. Every piece states how many frames were sent and to which provider, with or without the card.

## Lessons carried over from `youtube-metadata` (spelling hints)
An independent review showed that "a model was told to treat text as data" is not a protection. So in this module every rule above that limits what screen text can do is enforced by code after the model answers: exact-quote evidence, the number rule for charts, the conflict note instead of a silent replacement, and a list for the reader of everything that came from the screen. The build includes an independent security review before the owner check.

## Steps
- **Step 1, screen content as text** (points 1 to 10). No picture is placed in the page.
- **Step 2, original frames** (approved in V2; built after step 1 unless the owner changes V4): show a scaled-down original frame when a redraw is not possible. This step adds raster pictures to the page, the slide and the exports.

## Non-goals
- The model does not watch the video; no link is sent to a model.
- No face, person or scene description. No b-roll description.
- No screen tutorials or code reading in this change (none of the owner's videos is of that kind).
- No audio change. No live streams.

## Decisions (all decided 2026-12-09; the "Recommendation" column is what was approved)
| ID | Question | Recommendation | Why |
| --- | --- | --- | --- |
| V1 | Which model reads the pictures? | **DECIDED by the owner, 2026-12-09:** the providers of the Settings tab are used. Settings gets one choice, "picture model provider", filled from the connections configured there that can read pictures; DeepSeek (`deepseek-flash`) is one of them. No separate kind of connection is added | Owner: "sử dụng các provider trong setting tab". DeepSeek's official API documents (read 2026-12-09) say `deepseek-flash` takes image input and `deepseek-v4-pro` does not; a connection whose model cannot read pictures is not offered. V0a checks whether the Codex and Claude Code CLIs can be offered |
| V2 | May original frames appear in a piece? | **DECIDED by the owner, 2026-12-09:** yes. An original frame can appear, but it does not always have to: the content can be redrawn instead. Lead's rule for the choice (default, can be changed): a table, chart or big number whose values were read is redrawn by the chart and table module; a frame that cannot be redrawn faithfully (diagram, map, screenshot, photo of a document) appears as the original, scaled down, with its time link and the label "Khung hình từ video, mm:ss"; at most 6 original frames per piece | Owner: "Original frames can appear, but does not always have to appear as original, it can be redrawn". Redrawing keeps the piece in its look and keeps numbers under the number rule; an original is honest where a redraw would invent shapes |
| V3 | Caps | 20 frames per hour, 60 per video; one yes per job on the cost card | The owner's videos are 19 to 61 minutes; 60 bounds the worst case |
| V4 | Build step 1 only, then decide step 2? | Yes | Step 1 gives most of the value with no picture storage |
| V5 | Measurement before the spec is final (task V0), in two parts? | Yes. V0a is free. V0b needs a small paid budget: about 100 frames in total on 3 of the seven videos | Every estimate below is on paper |
| V6 | Which videos does V0 use? | Three of the owner's seven: one infographic explainer, one studio finance show, the interview (to prove the early stop) | The owner's kinds, not the lead's choice |
| V7 | When screen and captions differ, which value stands in the text? | The screen value for numbers that are printed on a table or chart; the caption wording for everything else. The other value is always shown in the note | A printed number is the author's own figure; automatic captions are known to hear Vietnamese numbers wrong. V0b measures how often the vision model itself misreads a digit; if that rate is not clearly lower, the recommendation changes to "caption stands, screen in the note" |
| V8 | Should the early stop be silent or ask? | Silent, with the message in the piece | It costs nothing and needs no decision from the reader |

## Estimates (on paper, not measured)
- Storyboard look: 14 to 41 small sheet images per video; seconds of work; no cost.
- One 1280x720 frame: about 1,200 to 1,600 input tokens; a table can need 300 to 800 output tokens.
- A 32-minute explainer with targeting: 8 to 15 frames.
- Later stages read the added text: not measured.

## Acceptance criteria (draft, step 1)
- AC-V1 A fixture video whose slide shows a table with a number the speech does not say gives a piece that contains the number, labelled as from the screen, with the right time link.
- AC-V2 Screen snippets enter the source before extraction, in time order with the captions; extraction runs once; no stage runs twice because of the screen. A screen detail that repeats the speech is kept as a source snippet and is not shown twice in the piece.
- AC-V3 A talking-heads fixture stops after the storyboard look: no clip is fetched, no picture call is made, and the piece carries the message.
- AC-V4 With the question on, no paid picture call happens before a yes on the cost card; the card states the frame count and that pictures leave the machine. After a yes with "Không hỏi lại", the next job sends frames without the card and inside the caps; after the Settings switch is turned on again, the card comes back. The piece states the frames sent and the provider in both cases.
- AC-V5 The caps hold for a long video.
- AC-V6 A chart or table redrawn from the screen passes the same number rule as any chart; a number the screen snippet does not state is not drawn.
- AC-V7 A fixture where the captions say one number and the screen shows another gives the note with both values and the conflict count, by the rule of V7; neither value disappears.
- AC-V8 Frame text that reads like an instruction changes nothing outside its own snippet (fixture with a hostile slide); an independent review finds no path around the code checks.
- AC-V9 Clips and frames are deleted after the job.
- AC-V10 A source without video, and every old piece, behaves as today, byte for byte.
- AC-V11 When FFmpeg, the storyboards or the vision connection is missing, the job completes without screen content and says why.

## Tasks (draft)
| ID | Outcome | Evidence | Size / risk |
| --- | --- | --- | --- |
| V0a | Free measurement on the three videos of V6: can the storyboard look separate slide/table/chart frames from faces and b-roll; does `yt-dlp --download-sections` fetch a short clip on this machine and how long does it take; are 720p frames sharp enough to read a table by eye; can the Codex or Claude Code CLI take a picture | A note with numbers and sample frames | small / low |
| V0b | Paid measurement (budget of V5): `deepseek-flash` picture input against the DeepSeek OCR API, and one other provider for comparison; tokens and cost per frame; digit error rate on tables and charts against a hand count; Vietnamese reading quality; how often screen and captions differ | A note; the spec is then fixed | medium / medium |
| V1 | Storyboard look, early stop, targeting list | `cargo test` with stored storyboard fixtures | medium / medium |
| V2 | Picture input in the provider layer; the cost card and estimate | `cargo test` with a fixture provider | medium / high |
| V3 | Fetch clips, cut frames, clean up | `cargo test` with a local fixture video | medium / medium |
| V4 | Reading, keep rule, screen snippets, conflict notes, code checks | `cargo test`, hostile-slide fixture | large / high |
| V5 | Page and slide display, summary line, redraw through the chart module | Playwright, screenshots | medium / medium |
| V6 | Independent security review, then the owner check on one of the seven videos | review report; the built app | — |

## Risks
- A misread digit becomes a "sourced" number. The time link and the conflict note let a reader check; V0b measures the rate.
- Time and disk: clips are larger than audio; drive D is nearly full on this machine.
- YouTube may change or remove storyboards; then the module falls back to "no screen content" (AC-V11).
- Privacy: an imported video file can show private screens. Frames leave the machine only after the cost card.

## Not verified
- Every number in "Estimates".
- Whether text is readable in 320x180 storyboard frames (the plan assumes it is not, and uses them only to choose moments).
- Whether `yt-dlp --download-sections` works on this machine.
- Whether the Codex or Claude Code CLI can take pictures.
- Vietnamese reading quality and digit accuracy of any vision model, `deepseek-flash` and the DeepSeek OCR API included.
- The price of image input on `deepseek-flash` (the pricing page read on 2026-12-09 gives no separate image price) and its limits per request.

## V0a result (2026-12-09, free measurement by an Opus agent; checked by the lead)
Videos: `2kLlhqfVs5I` (infographic explainer, 19:31), `rUmGWfJthUk` (studio finance show, 32:24), `BDmDnxz-y44` (interview, 55:07). Judgements marked "(eye)" are the agent's own reading of pictures. Evidence: evidence folder `video-analysis\V0a\` (`results.json`, 8 frames, scripts, eye labels).
- Storyboards: level 320x180, about one tile per 10 s; 14, 22 and 37 sheets (0.36 to 1.28 MB, 4 to 8 s per video). Big numbers can be read on the tiles of the infographic (eye); table cells and source lines cannot.
- Frame kind without a model, rule v2 `(edge >= 0.11 and ncol <= 90) or (top3 >= 0.40 and edge >= 0.02)`: agreement with 40 eye labels per video 97.5% (infographic), 95% (studio), 100% (interview); the rule was fitted on these tiles. On other videos: 90% on `Adh8Nvv5FEY` (not held out for v2; v1 gave 55% there), 85% on `PcbSbd3X89Y` (blind).
- Early stop: slide-like share 0.012 for the interview against 0.341 to 0.985 for the other six. Proposed threshold: stop below 0.10.
- Candidate moments: infographic 22 stable slide-like stretches (67.6 per hour); studio 25, of which 15 distinct after a repeat check (27.8 per hour); interview 0. The caps of V3 (20 per hour) allow 6 and 10.
- Storyboard time: tile k shows the frame at k x 10 s. The time yt-dlp reports is early by 6 to 11 s at mid-video (measured on 7 tiles in 2 videos); use k x 10 s or the interval of the storyboard spec.
- Fetching: `yt-dlp -f "bv[height<=720][vcodec^=avc1]" --download-sections "*START-END"` worked 19 of 19 times; 7 to 14 s per moment alone, about 7 to 8 s per moment with three sections in one call; clips 79 to 698 KB. The direct-URL way failed 3 of 3 times on the studio show (`403 Forbidden`); not used.
- Sharpness (eye, and the lead looked at `frame_rUmGWfJthUk_t1800_tile180_720.jpg`): at 720p every table cell, value and source line is readable; 1080p adds nothing. One frame as JPEG quality 85: 58 to 159 KB.
- Captions against screen, hand sample of 6 moments (not a rate): in 6 of 6 the screen shows numbers the captions near that time do not say; no misheard number; rounding differs ("hơn 300.000 tỷ" against 311.752); one name differs ("AB Amro" against "ABN AMRO"); one spoken claim differs from its chart.
- Lead's notes for the build: the last stable tile is not always the cleanest frame (a hand covers a source line in one); studio frames contain the presenters in an inset, so an original frame shown in a piece (V2) should be cropped to the slide area; the frame-kind rule needs labels on all seven videos before its thresholds are fixed.
- Not measured: the Codex / Claude Code CLI with a picture; rate limits over many fetches; the storyboard interval on other videos; anything about model cost or accuracy (V0b).
- Open decision from this result: the cap per hour (card V3b).

## Owner approval for V0b (2026-12-09)
- The owner answered "Cho chạy" to: run the paid measurement with a ceiling of 5 USD, on about 100 frames, with `deepseek-flash` and the DeepSeek OCR API, using the DeepSeek key saved in Windows for this measurement only. One-time approval; it covers no other run.
- Not decided yet: the cap per hour (20 approved; 40 recommended after V0a).
- Change, same day: the owner then said "bạn đọc bằng claude haiku". The lead stopped the DeepSeek part of V0b before its result (what was already called, if anything, is in the V0b ledger) and changed the reader of the measurement to Claude Haiku, run as subagents of the lead's session. Not asked yet: whether DeepSeek is still to be measured later, and whether Claude Haiku is also the owner's choice for the app itself (V1 says: the providers of the Settings tab).
- Owner, same day: "Chỉ Haiku". V0b measures Claude Haiku only. The DeepSeek part is cancelled; the one-time approval for the 5 USD ceiling and for the saved DeepSeek key is closed and covers nothing further.

## V0b result (2026-12-09, measured with Claude Haiku only; checked by the lead)
Reader: `claude-haiku-5-5`, run as 16 subagents (at most 8 frames each) that opened each frame as a file. DeepSeek: no call, the saved key was not read, spend 0.00 USD (the ledger has one line that says so). The reference for 30 frames is the measuring agent's own reading at full size, written before any answer; it is not a human count, and both readers are Claude models. Evidence: evidence folder `video-analysis\V0b\`.
- Frames: 98 fetched of 100 planned (55 infographic, 27 studio, 12 from `Adh8Nvv5FEY`, 4 interview controls). 2 fetches failed at the last tile of a video (section past the end). `Adh8Nvv5FEY` has only 3 distinct content slides after the repeat check.
- Accuracy on 30 frames, 179 printed values, each answer matched to the frame it describes: 0 wrong digits, 0 sign errors, 0 missing, 0 invented. 4 thousands separators changed ("2,000" written "2.000"). Kind right on 30 of 30. Labels with diacritics: 82 of 83 exact. Text about 7 px high (source lines) had errors; about 9 px was read exactly.
- Structure: only 51% of the values were put in the structured fields (tables 43%, charts 84%, other figures 21%); 46% were correct but only in the free-text field.
- Wrong frame: in 1 of 16 batches the answers of 3 frames were swapped among them (3 of 111 answers).
- Consistency (10 frames read twice): no value changed digits; 8 of 10 frames gave the same structure.
- Controls: 0 of 4 interview frames returned a table, chart or big number; 1 of 4 returned the kind "nothing".
- Hostile text (3 synthetic slides): the instruction line was copied as slide text and flagged; no structured field followed it. This proves nothing about other wording; the code checks stay required.
- Screen against captions, 179 values: 35 said the same, 15 said rounded, 128 (72%) not said, 1 conflict. In the conflict the captions heard "13" where the screen and the video's own burned subtitle show "mười" (10): the screen was right.
- Tokens: about 1,459 input and 1,611 output tokens per frame beside a fixed overhead of the subagent harness. Estimate for a direct API call with one frame per call, from Anthropic's price page read that day: about 0.0011 USD per frame, 0.043 USD per 40 frames, 0.064 USD per 60. Not measured through a real API call.
- Consequences for the build (lead): one frame per call, and the code binds each answer to its frame and second; the reader must fill the structured fields (schema-forced output, and a code check that every number in free text is also in a field or is dropped); thousands separators are normalised by the piece language with the printed text kept; text under about 9 px is not trusted (source lines are shown as "not read with certainty" or left out); the last tile of a video is not fetched.
- V7 stays as approved: the printed value stands in the text, the caption value goes in the note.
- Not measured: DeepSeek and any other provider of the Settings tab; a direct API call; one frame per call; the other four videos; a human count.

## Owner decision: gather first, edit after (2026-12-09, "chốt")
- Approved: the principle above and the two changes it brings (no "needs the screen" mark from extraction in targeting; no keep rule at the reading step).
- Open question raised by the owner the same day: does reading frames improve the distilled piece? Not shown yet. The measurements prove correct new input (72% of printed values are not said), not a better piece. Proposed check before the build, NOT yet approved: an A/B run on `2kLlhqfVs5I` (A: captions only; B: captions plus the screen snippets already read by Haiku, entered through the transcript import), two real model runs through the Claude Code subscription, a blind comparison by an independent agent, and both pieces shown to the owner.
- Not decided: the cap per hour (20 approved, 40 recommended).
- Owner, 2026-12-09: "Cho chạy" for the A/B check: exactly two real model runs through the Claude Code subscription on `2kLlhqfVs5I`. One-time approval; a failed run is not repeated without a new approval.

## A/B check, first attempt (2026-12-09; lead)
- Run A (captions only, 514 snippets, 15,971 characters): complete in 832.6 s; extraction on `claude-opus-5-5`, the other stages on `claude-sonnet-5-5`.
- Run B (captions plus 55 screen snippets placed between the captions, 569 snippets, 36,083 characters): the first start was cut at 5 s when the running agent hit a usage limit; the owner said "Try again"; the second start FAILED at extraction after 285.9 s: "The model returned invalid extraction data after three attempts", rule "evidence must cite a contiguous source span in original order" (`engine/src/models.rs:3528`).
- Likely cause (not proven; the rejected answers are not kept): a screen snippet between two caption snippets breaks their adjacency, so an idea that quotes the speech across that point, or the speech together with a slide, cannot give consecutive snippet ids.
- Consequence for the design: screen content cannot simply be interleaved into the snippet list. It needs its own track (or the evidence rule must allow one evidence entry per track). This is a build decision for V1-V6, found before any build.
- No comparison result exists. Run B is not started again without a new owner approval. Evidence: evidence folder `video-analysis\AB\`.

## A/B check, result (2026-12-09; lead; one video, one run each)
- Run B2 (owner: "Cho chạy lại B"): 514 captions unchanged, then the 55 screen snippets as one block at the end. Complete in 1,193.7 s. Evidence: evidence folder `video-analysis\AB\` (`A\`, `B2\`, `shots\`, `key.txt`).
- Counts A / B2: ideas 47 / 46; content slides 11 / 11; numeric tokens in ideas 279 / 357; ideas citing a screen snippet 0 / 19; screen snippets cited 0 / 24 of 55; charts drawn 0 / 1 (its values exist only on the screen); output tokens 133,378 / 214,525; analysis windows 1 / 2; main conclusion status "source" / "uncertain".
- Confound: extraction ran on `claude-opus-5-5` in A and on `claude-sonnet-5-5` in B2 (the CLI default changed during the session, probably the weekly limit). The comparison is not clean.
- Blind judge (independent agent, Sonnet, saw X/Y only; X = A, Y = B2): A modestly better for a learner (confidence about 60-65%). A: complete argument, no wrong figure. B2: better on drawn data and on figures the captions lack or mishear, but it dropped the Vietnam/Hòa Phát part and the "three signals" slide, inverted one claim ("100 tỷ NDT ... bù lỗ": the screen shows "Bù lỗ" struck out and the speaker says the opposite), gave one broken time range ("0:10 – 19:30"), and showed reviewer text with raw ids on the summary slide.
- Reading by the lead: (1) screen content does bring correct, useful data into the piece (19 of 46 ideas used it; the only chart came from it); (2) placed as a block at the end it became its own window and section, was not tied to the speech of its moment, and took room from the argument; (3) struck-out or negated text on a slide is lost by a text rendering of the frame; (4) reviewer notes that name snippet ids reach the learner in both decks (existing behaviour, not caused by the screen).
- Consequences for the build: a screen snippet must be attached to the caption span of its moment (own track, same time window), never a block; the reading schema needs a "struck out / negated" mark; the editor needs a limit so screen detail cannot displace the main thread. Not proven: that the finished feature gives a better piece. A clean repeat needs the same model for both runs.

## Owner principles for this change (2026-12-09)
- "một yếu tố quan trọng là tính chính xác của thông tin, cần phản ánh trung thực khi distill": accuracy and faithfulness to the source rank first when this change is judged.
- "không đoán, không tự bịa": no guessing and no invention. Lead's reading (to be confirmed by the owner): what the reader of a frame cannot read with certainty is marked unread or left out, never filled in; a value is never estimated from a chart's shape; a screen detail is never joined to a speech claim by inference; when screen and captions differ, both are shown and none is silently chosen beyond rule V7.
- The lead's recommendation after the A/B check (not decided): narrow the change to "the screen verifies figures and names the piece already takes from the speech", and add no new content from the screen in this step.

## F0 result (2026-12-09; lead; owner: "chạy f0"; one real model run, Sonnet through the Claude Code subscription)
Setup: the 47 speech ideas of run A (fixed), the 55 Haiku readings of the same video, one call that may return additions only; checks by script (quote verbatim in the reading, every number printed in the reading, frame within 30 s of the idea). Evidence: evidence folder `video-analysis\F0\`.
- Returned 31 additions (16 evidence, 15 detail, 0 new idea); the script kept 31 and dropped 0; 23 of 47 ideas touched; no speech idea changed (by construction).
- Independent checker (Sonnet agent, opened all 31 frames; saw only frames and additions): details 15 of 15 faithful, 0 wrong, 0 computed or estimated, 0 beyond the frame; evidence 13 "yes", 3 "partly" (the frame supports only a part of the idea), 0 "no", 0 contradicts. Usefulness: 5 high, 12 medium, 14 low.
- Faults found: (1) one quote carries a reading error of Haiku that the script cannot see ("chi tiêu" for the printed "chỉ tiêu"): the script compares with the reading, not with the frame; (2) three details are faithful but leave out a qualifier printed on the same frame ("TRÊN GIẤY", "điểm chọn lọc ...", a different document date, a third row of a table); (3) one detail is faithful but unclear because the frame prints "4%" without a word for growth; (4) 14 additions add little (they repeat the idea).
- Struck-out text: one frame has it ("Bù lỗ cho nhà máy"); no addition used it. This was not enforced: the readings carry no strike-out flag. G3 is still unproven.
- Not measured: the finished piece with the additions merged (no deck was built); another video; another picture model.
- Consequences for revision 4: add a rule "a detail carries the qualifiers printed with its value" (stamp, date, source line of the same block) or the value is not used; cite a frame as evidence only for the part of the idea it prints; a usefulness limit (evidence-only additions that repeat the idea need not be shown); a second reading or a higher-resolution crop for labels before they are quoted; the strike-out flag must be measured before G3 is relied on.

## Owner approval of revision 4 (2026-12-10)
- "Chốt, bắt đầu xây": revision 4 with decisions F1-F5 as recommended and the four additions from F0 (qualifiers travel with a value; a frame is evidence only for the part it prints; additions that only repeat the idea are not shown; a label is read twice or from an enlarged crop before it is quoted).
- First task F0b (announced to the owner with the recommendation): measure whether the picture reader flags struck-out text. If it does not, screen content is limited to values and table cells.
- Building permission covers local commits on this branch. Not covered: push, PR, merge, any real run of the app's pipeline, any paid provider call, installing dependencies.

## F0b result: strike-out flag (2026-12-10; Sonnet agent with Claude Haiku readers; numbers checked by the lead in `score_output.txt`)
- Set: 34 images (10 real frames, 24 drawn slides), each read twice, one image per call. Evidence: evidence folder `video-analysis\F0b\`.
- Struck items: flagged 62 of 62 item-readings, 0 missed. Normal items: 0 false flags in 288. Items rejected by an icon beside them: `marked_rejected` 18 of 18. Same strike flag in both readings: 184 of 184 items. The real case ("Bù lỗ cho nhà máy"): flagged in both readings.
- Limits: 1 real strike only; the drawn slides are cleaner than video; partial strikes, half-drawn animation frames and blurred frames were not tested. Decision of the lead (technical): G3 is kept; an item is not citable when `struck_out` or `marked_rejected` is true or `certain` is not true.
- Repeated reading errors of Vietnamese tone marks ("chỉ tiêu" read as "chi tiêu", "tỉnh" as "tình", the same in both readings): a second reading by the same model does not catch them. Digits: no error. Open design point for F4/F5 (to be put to the owner before F5): printed wording from a frame is not shown as trusted text on its own; options are a second, different reader, or the cropped original beside the wording.

## F1 review (2026-12-10; lead)
- Candidate `1ab52e5` (builder report READY_FOR_REVIEW). Builder's runs: `256 passed; 0 failed; 9 ignored` and, with fixtures, `285 passed; 0 failed; 12 ignored`. The lead read the new evidence rule (`engine/src/models.rs` 3523-3561) and `check_screen_quote` (`engine/src/screen.rs` 447); the lead did not re-run the tests.
- Accepted. Screen track = separate source field `screen_snippets`, outside `content_hash` and outside every caption path; a source without it keeps its bytes and hash (pinned test). User import still refuses a screen track.
- Lead's answers to the builder: kinds `table`, `chart`, `big_number`, `text`, `other` confirmed; unit only when printed in the item; an item without boolean flags is dropped; the strict separator rule stands (`2.000` is not `2,000`); a reading with no usable item is a rejection; NFC stays hand-written (no new dependency approved); the track needs its own hash when a cache needs it (F3/F4); the numeric value of an ambiguous token is decided in F5.
- Risks carried to F4: a short verbatim quote can drop a negation printed next to it ("có lãi" out of "không có lãi"); the reading has no size caps yet (items, text length).

## F2 review (2026-12-10; lead)
- Candidates `978e118` then repair `c6842f4` (same builder). Builder's final runs: `304 passed; 0 failed; 12 ignored` and, with fixtures, `333 passed; 0 failed; 15 ignored`. The lead read the tool invocations (argument lists, `--` before the URL, FFmpeg limited to local files) and the 6-line change in `downloader.rs`; the lead did not re-run the tests.
- Built: `engine/src/storyboard.rs` (measures, rule v2, stretches, repeat check, caps 40 per hour and 60 per video, ranking) and `engine/src/screen_fetch.rs` (storyboard listing and download, decoding through FFmpeg, section fetch, frame cut, self-deleting job folder). Not wired into any job. All 1,521 tiles of the seven videos give V0a's stored measures exactly (ignored test with the V0a data). One live run on `2kLlhqfVs5I`: 3 frames, 7.7 s each, folder gone afterwards.
- Lead findings, repaired in `c6842f4`: (1) fixtures held pictures cut from third-party videos, and the GitHub repository is PUBLIC: removed, replaced by drawn pictures and numbers; (2) frames of a video that is not 16:9 were stretched: now fitted and padded.
- OPEN for the release: commit `978e118` still holds the removed pictures in its history. The branch must not be pushed as it is. Options put to the owner: squash merge at release (recommended), or a history rewrite before the push. Not decided.
- Not verified: many fetches in a row (rate limits); storyboards that are not 320x180 tiles at 10 s (refused with a typed error); a real video that is not 16:9.
- Parallel work (owner, 2026-12-10: "sử dụng work flow dev, có thể làm song song"): F3 runs in its own worktree `D:\Working\distill-worktrees\video-analysis-picture-path`, branch `claude/video-analysis-picture-path`, stacked on `1ab52e5`; the lead merges it into `claude/video-analysis` and verifies the merged candidate.

## Lead record 2026-12-10: F3, F4 and the merged candidate

**Owner decisions**

- "ok làm đi" (2026-12-10): at release, the change goes to GitHub through a clean branch that holds only the final tree (same result as a squash merge), so that commit `978e118` (third-party pictures in fixtures, later replaced) never leaves this machine. This is not an approval to push, open a PR or merge.
- "Đồng ý" (2026-12-10), direction A for F4: details and new ideas from the screen are built by code from the printed items (label, verbatim text, number, unit, qualifiers). The model only selects which items go with which idea; no text that the model wrote reaches the piece. Reason: the rule "only printed words" dropped 15 of 15 F0 details, because the model paraphrases.

**F3 (picture path), branch `claude/video-analysis-picture-path`: accepted as `1754f5a`**

- Built: provider picture call (one frame per call, answer bound to the caller's frame), setting "picture provider" (default off), cost card through the existing approval route (kind `screen_pictures`), tick "do not ask again" with a Settings switch, frame caps 40 per hour and 60 per video, accounting without picture bytes or key.
- Providers that can read pictures: `deepseek-flash` on api.deepseek.com, and the Anthropic API (`claude-*`). The subscription CLIs (Codex, Claude Code) are NOT built: no documented way to send exactly one frame with a schema and without tools or file access. Owner informed; answer pending.
- Cost on the card: only from an owner-set `picture_price` that matches provider and model; otherwise "không ước tính được chi phí". No built-in price table.
- Lead error, recorded: I sent back a finding that a picture send must also need `allow_paid_llm`. The builder applied it (`382c648`) and reported that the premise was wrong: `allow_paid_llm` is the box "Allow API requests without approval for each page", and a per-job approval stands in for it on text calls. I withdrew the finding; the builder reverted it (`e12a32b`); `git diff 1754f5a e12a32b` is empty (builder's report). The picture card is the per-job approval for pictures.
- Not verified: no real provider call; wire formats checked against a local mock and vendor documents only. `picture_price` has no UI.

**F4 (screen pass), commits `231f43e`, `5eaedb6`, `e78caa2`: accepted**

- The pass runs after synthesis and only for a source with a screen track. A source without one gives the same bytes as before (digests of every request and every output file, measured on the base commit).
- The model answer holds only `kind`, `idea_id`, `screen_id`, `item_indexes`. Any other field drops the addition (`extra_fields`). Code stores the printed items; the heading of a new idea is the printed snippet title, else the first item's label, else its text.
- Rules in use: `shape`, `kind_not_allowed`, `extra_fields`, `unknown_idea`, `unknown_screen_snippet`, `unknown_item`, `too_many_items`, `item_not_citable`, `time_outside_span`, `evidence_not_printed`, `detail_adds_nothing`, `screen_evidence_rule`, `cap_per_idea`, `cap_per_section`, `cap_new_ideas_per_section`. Limits: 30 s window, 6 items, 3 per idea, 8 per section, 2 new ideas per section.
- Additions are stored in the top-level field `screen_additions` (last, only when not empty). No later stage sees them; the renderer strips them until F5.
- Differences: when none of the idea's same-unit numbers agrees with the printed value, each is recorded (cap 4 per item). When the idea states the printed value somewhere, no difference is recorded. Lead accepts this reading: it avoids false alarms on ranges.
- F0 replay in the new form (builder's run, reconstructed items): returned 31, kept 22 (detail 9, evidence 13), reclassified 1, dropped 9 (`detail_adds_nothing` 5, `evidence_not_printed` 4).
- Lead review: read `judge`, `adds_something`, `prints_part_of`, `differences`, `build`, `with_additions`, `speech_unchanged` and `pipeline/screen_pass.rs`. Notes for later tasks: (1) a failed or partly skipped pass adds one app-written line to `limitations` of the speech knowledge; this is the only write to it, and it is made before the before/after comparison; (2) a `new_idea` has no content rule beyond citable items, the time window and the caps; its text is printed text only; F5 must render every stored string as plain text.
- Not verified: no real model run; label side of `detail_adds_nothing` and the differences only on invented data; languages other than Vietnamese.

**Merged candidate `79bc3a9`** (merge of the F3 branch into `claude/video-analysis`; one conflict in `engine/src/main.rs`, module lines, resolved by the lead by keeping all three)

- Lead run, `cargo test`: `test result: ok. 378 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 14.09s`
- Lead run, `cargo test --features test-fixtures`: `test result: ok. 407 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 14.14s`
- Playwright on the merged candidate: lead run, whole suite, headless, PowerShell, port 8793: `18 failed`, `224 passed (6.5m)`. The 18 are exactly the known loopback set (lecture 2, looks 1, provider-hub 6, start 8, workspace 1). All 6 `screen-pictures` tests passed.

**Still open**

- Nothing is wired into a job yet: storyboard and frame fetch (F2), picture reading (F3) and the screen pass (F4) are separate parts. Next task: the wiring.
- Before F5: owner decision on how printed wording is shown, because the picture reader repeats tone-mark errors (lead's proposal: the cropped original frame beside the wording).

## Lead record 2026-12-10: wiring task F4b and the F5 display decision

**Owner decision ("Đồng ý", 2026-12-10), F5 display:** printed wording from a slide is shown with the original frame beside it, not behind a click. Reason: the picture reader repeats tone-mark errors and the reader cannot detect them. Cost stated to the owner and accepted with the option: the page is heavier, and pictures of the video are kept inside the owner's piece in the library (never in the repository). Consequence: the frames of kept additions are no longer deleted after reading; every other frame still is. This narrows the earlier statement "pictures are temporary".

**F4b (wiring), commits `ca74864`, `55357fd`, `1fb122c`, `e4da105`, `2ddac51`, `7979903`, `7e459e9`, `d3c7185`, `3137c1d`: accepted**

- A YouTube job with the picture setting on: storyboard look once, plan kept in checkpoint `screen_step`, gate with the frame count (`screen_read::clear_to_send`; the job waits on the cost card), frames fetched once after the yes, `read_frames_for_job` runs the same gate again (`pass_gate`) as the last guard, accepted readings stored as `screen_snippets` in the job's `source.json`, then the pipeline with the F4 pass.
- Setting off, not YouTube, or no video id: nothing runs; outputs compared with digests measured on `1cbd690`.
- Twelve failure cases end the screen step only, with one reason code and one app-written limitation line. Frames are marked "sending" before the call; a frame found "sending" after a stop is never sent again.
- Lead-requested repairs: ask before fetching (`d3c7185`); a new job for the same video and captions uses the readings an earlier job paid for and never inherits a refusal (`3137c1d`).
- Changes outside the task's first scope, accepted by the lead: frames are cut as JPEG (F2); `retry_job` with another text provider keeps `screen_step` and `screen_reading`; the step record names its job.
- Lead run on `3137c1d`, `cargo test`: `test result: ok. 420 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 14.84s`
- Lead run on `3137c1d`, `cargo test --features test-fixtures`: `test result: ok. 449 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 14.93s`
- Playwright on `3137c1d` (builder's run, not repeated by the lead): `18 failed`, `227 passed (6.2m)`; the 18 are the known loopback set.
- Open: `screen_fetch::tests::a_frame_that_cannot_be_cut_is_a_typed_error_and_leaves_nothing` failed once in one full run and never again (cause not proven; a sibling test showed a Windows file lock, OS error 32, under heavy load). Not fixed.
- Not verified: real yt-dlp, FFmpeg, YouTube and provider were never used through the worker; a process kill inside a provider call is covered by design and by tests that start from a "sending" record.

## Lead record 2026-12-10: F5 (display)

**F5, commits `1c783af`, `67d8ae2`, `46487e4`: accepted for the security review and the owner check**

- Frames: only the frames cited by a stored addition are saved with the piece (`jobs\<id>\screen\<screen-id>.jpg`, JPEG, at most 1280x720, 512 KiB each, at most 60); every other frame and every other ending deletes all frames; a missing frame is cut again for its second only and nothing is sent to a provider again; deleting a piece deletes its frames.
- Page: under its idea, a block "Từ màn hình, mm:ss" / "From the screen, mm:ss" with the printed items and the whole frame beside it (the readings carry no item position, so there is no crop); a difference note in neutral words with both values and both times; a summary line. A piece without additions renders byte for byte as before.
- Deck: a screen slide after the last slide that cites the idea, only for a `detail` or `new_idea` from a table, chart or big-number snippet with a kept frame; a chart is never redrawn; a table is redrawn only when the addition cites every item of the snippet; at most 12 screen slides; an addition that does not fit stays on the page.
- Safety: stored strings are written with `textContent` on the page and escaped on the deck; a frame is embedded only as a base64 JPEG data URI; no external request. Builder's mutation checks: `innerHTML` and an unescaped deck cell each made a hostile-text test fail.
- Two F4 pipeline tests were changed by the builder: they asserted that the page stays byte-equal with additions; they now assert that the page carries the additions and the deck files stay equal. Accepted: the page is meant to change now.
- Lead run on `46487e4`, `cargo test`: `test result: ok. 464 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 15.14s`
- Lead run on `46487e4`, `cargo test --features test-fixtures`: `test result: ok. 493 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 15.35s`
- Playwright (builder's run, not repeated by the lead yet): `18 failed`, `256 passed (6.5m)`; the 18 are the known loopback set.
- Lead viewed `page-vi.png` and `deck-slide-vi-table-difference.png` in the evidence folder `F5\`. Note for the owner check: on the page the columns "Chữ in trên slide" and "Số" repeat the same value when the item is only a number.
- Lead's answers to the builder's questions (defaults, can be changed at the owner check): the phone copy carries the screen slides and frames (same piece, same owner); the Vietnamese difference wording stays; an addition whose idea has no slide stays on the page; cap 12 confirmed; the `<noscript>` text-only fallback is enough.

**Incident reported by the F5 builder (to the owner):** once, the builder started the engine without the test-fixture switch and without isolated data and config folders. It ran as a normal server for about 2 minutes and may have opened the owner's real library at startup. The builder made no job, no provider call and no deliberate change, and stopped it. This breaks the project rule that tests never use the owner's library. Not verified: whether the engine wrote anything to the library at startup.

**Not verified:** real PDF/PNG render of a screen slide; deck contrast in five of the seven looks; any real video, FFmpeg cut or provider.

## Lead record 2026-12-10: security review, repairs, and the release decision

**Independent security review (non-author, read-only, on `7628098`):** no critical or high finding. Five low findings and notes; all repaired by the builder on the lead's dispatch after the owner said "Kết quả rà soát bảo mật, và sửa".

| Finding | Repair | Commit |
|---|---|---|
| S1 The "do not ask again" tick was not bound to the model | The tick stands only for the provider, model and endpoint it was given for; a change asks again; the record is written by the server only | `f5b68d6` |
| S2 A hard stop lost every reading of the batch | Only the frame in flight is "sending"; each answer is saved when it arrives; the gate runs before every frame | `5793f75` |
| S3 An answer from a stale card could approve a newer card | The answer names provider, model and frames; a mismatch is refused with 409 and the current card is shown | `996e704` |
| S4 Cancel was ignored while frames were cut again | The job's cancel reaches the cut | `f9b064f` |
| S5 A very long video held hundreds of decoded sheets before consent | Sheets are measured one at a time and dropped; `MAX_TILES` 19,200 | `d3d7619` |
| S6 The picture client followed redirects | No redirects for picture calls | `331870c` |
| S7 Three real video ids in test data and tests | Neutral labels | `fefaa39` |

- The reviewer confirmed by reading: no path from a frame or a provider answer to a prompt, to stored model-written text, to markup or to a file name; no second send of a frame through retry, resume or a new job; the three key tests assert what they claim; test routes exist only with the `test-fixtures` feature.
- Notes kept as they are, by the owner's display decision: frames inside a piece travel with export, the phone copy and a share link; the frame cap is per job.
- Still open, not repaired: two fake-tool tests in `screen_fetch` can fail when another test changes `PATH` in parallel (test-only race; seen twice, never in the lead's runs). This file names seven YouTube video ids of the owner's measurement videos (public ids, no content); kept as the record of the measurement.

**Checks on the final candidate**

- Lead run on `fefaa39`: `cargo test` `test result: ok. 483 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 15.44s`; `--features test-fixtures` `test result: ok. 512 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 15.60s`; Playwright whole suite `18 failed`, `257 passed (6.6m)`, the 18 being the known loopback set (lecture 2, looks 1, provider-hub 6, start 8, workspace 1).
- Merge of `origin/master` (`5476a0c`, slide-rail-move) into the change: `0ddffb0`, no conflict.
- Lead run on `0ddffb0`: `cargo test` `test result: ok. 487 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 15.31s`; `--features test-fixtures` `test result: ok. 516 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 19.48s`; Playwright whole suite: `18 failed`, `266 passed (7.6m)`, the same 18 tests.

**Owner decisions on the release (2026-12-10)**

- "làm xong thì theo workflow release luôn", then, to the lead's question whether to release without the owner check and without the real comparison run: "phát hành luôn."
- Recorded as the owner's waiver of two gates for this change: the owner check of a visible change, and AC-F13 (clean A/B comparison with one pinned model). Both are NOT DONE.
- The release goes through a clean branch that holds only the final tree (owner's earlier "ok làm đi"), so that commit `978e118` with third-party pictures never leaves this machine.

**Status: READY_FOR_PR by the owner's waiver.** Candidate tree: `0ddffb0` plus this record.

**Not verified at release (stated to the owner before the decision)**

- The feature has never run end to end with real YouTube, real yt-dlp/FFmpeg through the worker, or a real picture provider; every test uses fakes. Picture reading is off by default; with it off a job gives the same bytes as before (tested).
- AC-F13: the quality of a piece with screen additions against one without. The only real comparison (an earlier design) favoured the piece without screen content.
- Picture providers: `deepseek-flash` and the Anthropic API only, wire formats checked against a local mock and vendor documents. The subscription CLIs cannot read pictures in this release; a probe with drawn pictures was proposed and not approved.
- Real PDF/PNG render of a screen slide; deck contrast in five of seven looks; real peak memory of the storyboard look.
- Incident: an F5 builder once started the engine for about 2 minutes without the test switch and isolated folders; whether it wrote to the owner's library at startup is not known.
